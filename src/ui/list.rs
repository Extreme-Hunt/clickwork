//! The list of steps, and what holds for the whole run.

use super::{
    Act, GAP, View, input_name, spot_is_gone,
    theme::{ON_ACTION, RUNNING, bold, focus_ring, palette},
    title,
    widgets::{button, menu},
};
use crate::{
    model::{Begin, End, Kind, Problem, Source, Step, Trigger},
    runner::State,
    words::{grouped, time},
};
use eframe::egui::{
    Align, Align2, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

const INDENT: f32 = 24.0;
const HEIGHT: f32 = 46.0;

impl View {
    pub(super) fn show_list(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        ui.add_enabled_ui(!self.trying, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("In order").font(bold(20.0)));
                if let Some(ms) = self.round_ms().filter(|ms| *ms > 0) {
                    ui.label(format!("{} per round", time(ms)));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let can = self.history.can_redo();
                    if ui.add_enabled_ui(can, |ui| button(ui, "Redo")).inner.clicked() {
                        self.go_to(crate::edit::History::redo);
                    }
                    let can = self.history.can_undo();
                    if ui.add_enabled_ui(can, |ui| button(ui, "Undo")).inner.clicked() {
                        self.go_to(crate::edit::History::undo);
                    }
                });
            });
        });
        let rows: Vec<(Step, bool, bool)> = {
            let top: Vec<u32> = self.settings.setup.order.iter().map(|step| step.id).collect();
            let steps = self.settings.setup.steps();
            steps.map(|(s, beside)| (s.clone(), beside, !beside && !top.contains(&s.id))).collect()
        };
        let round = self.round_ms();
        for (i, (step, _, in_group)) in rows.iter().enumerate().filter(|(_, row)| !row.1) {
            self.show_step(ui, i + 1, step, *in_group, round, acts);
            // Below the last step of a group.
            let more = rows.get(i + 1).is_some_and(|next| next.2);
            let group = if step.kind == Kind::Group { Some(step.id) } else { None };
            let group = group.or_else(|| in_group.then(|| self.group_before(&rows, i)).flatten());
            if let Some(group) = group.filter(|_| !more) {
                ui.horizontal(|ui| {
                    ui.add_space(INDENT);
                    ui.push_id(group, |ui| self.show_add_to_group(ui, group, acts));
                });
            }
        }
        ui.add_enabled_ui(!self.trying, |ui| self.show_add_step(ui, acts));
        ui.add_space(GAP);
        ui.label(RichText::new("At the same time").font(bold(20.0)));
        for (i, (step, ..)) in rows.iter().enumerate().filter(|(_, row)| row.1) {
            self.show_step(ui, i + 1, step, false, None, acts);
        }
        ui.add_enabled_ui(!self.trying, |ui| {
            menu(ui, "Add step at the same time", |ui| {
                for (name, kind) in &KINDS[..2] {
                    if ui.button(*name).clicked() {
                        let id = self.settings.setup.add_beside(new_step(*kind));
                        self.select(id, acts);
                    }
                }
            });
        });
        ui.add_space(GAP);
        ui.separator();
        ui.add_space(GAP);
        ui.add_enabled_ui(!self.trying, |ui| {
            ui.push_id("run", |ui| self.show_stop(ui, None));
        });
        if self.has(false, Problem::NoSteps) {
            ui.label(RichText::new(Problem::NoSteps.text()).color(palette(ui).error));
        }
        ui.add_space(GAP);
        self.show_start(ui, acts);
        ui.add_space(GAP);
        ui.add_enabled_ui(!self.trying, |ui| {
            self.show_options(ui, acts);
            let can = self.ready().is_some_and(|setup| !setup.order.is_empty());
            ui.add_space(GAP);
            if ui.add_enabled_ui(can, |ui| button(ui, "Try one round")).inner.clicked() {
                acts.push(Act::TryOnce);
            }
        });
    }

    /// How long a round takes, if that doesn't depend on a trigger.
    pub(super) fn round_ms(&self) -> Option<u64> {
        self.settings
            .setup
            .order
            .iter()
            .try_fold(0, |sum: u64, step| Some(sum.saturating_add(step.length_ms()?)))
    }

    fn group_before(&self, rows: &[(Step, bool, bool)], at: usize) -> Option<u32> {
        rows[..at].iter().rev().find(|row| row.0.kind == Kind::Group).map(|row| row.0.id)
    }

    /// One step. The bar at the bottom shows how much of a round it takes.
    fn show_step(
        &mut self,
        ui: &mut Ui,
        number: usize,
        step: &Step,
        in_group: bool,
        round: Option<u64>,
        acts: &mut Vec<Act>,
    ) {
        let colors = palette(ui);
        let indent = if in_group { INDENT } else { 0.0 };
        let sense = if self.trying { Sense::hover() } else { Sense::click() };
        let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), sense);
        let area = Rect::from_min_max(pos2(area.left() + indent, area.top()), area.max);
        let selected = self.selected == step.id && !self.trying;
        let progress = &self.status.progress;
        let runs = self.trying
            && self.status.state != State::Idle
            && (progress.step == Some(step.id)
                || progress.beside.iter().any(|(id, _)| *id == step.id));
        let wrong = self.problems.iter().any(|(id, _)| *id == Some(step.id)) || spot_is_gone(step);
        let beside = self.settings.setup.is_beside(step.id);
        let detail = if wrong { "Needs fixing".to_owned() } else { detail(step, beside) };
        let name = title(step);
        response.widget_info(|| {
            let label = format!("Step {number}: {name}, {detail}");
            WidgetInfo::selected(Role::RadioButton, true, selected || runs, label)
        });
        if response.clicked() && !selected {
            self.select(step.id, acts);
        }
        let (face, edge, ink) = if runs {
            (RUNNING, RUNNING, ON_ACTION)
        } else if selected {
            (colors.action, colors.action, ON_ACTION)
        } else {
            (
                if response.hovered() { colors.track } else { colors.control },
                colors.line,
                colors.text,
            )
        };
        let painter = ui.painter();
        painter.rect_filled(area, 8, face);
        painter.rect_stroke(area, 8, Stroke::new(1.5, edge), StrokeKind::Inside);
        let y = area.center().y - 2.0;
        let left = |x: f32| pos2(area.left() + x, y);
        painter.text(left(12.0), Align2::LEFT_CENTER, number, FontId::proportional(16.0), ink);
        let ink_right = if wrong && !selected { colors.error } else { ink };
        let font = FontId::proportional(16.0);
        let detail = painter.layout_no_wrap(detail, font, ink_right);
        let from = area.right() - 12.0 - detail.size().x;
        let height = detail.size().y;
        painter.galley(pos2(from, y - height / 2.0), detail, ink_right);
        let room = Rect::from_min_max(area.min, pos2(from - 10.0, area.max.y));
        painter.with_clip_rect(room).text(left(38.0), Align2::LEFT_CENTER, name, bold(16.0), ink);
        if let (Some(length), Some(round)) = (step.length_ms(), round.filter(|ms| *ms > 0)) {
            // A step in a group is done several times, so its share isn't the whole story.
            if !in_group {
                let part = (length as f64 / round as f64) as f32;
                let bar = Rect::from_min_size(
                    pos2(area.left() + 12.0, area.bottom() - 7.0),
                    vec2(((area.width() - 24.0) * part).max(3.0), 3.0),
                );
                let color = if selected || runs { ON_ACTION } else { colors.accent };
                painter.rect_filled(bar, 1, color);
            }
        }
        if response.has_focus() {
            focus_ring(ui, area, colors.accent, 8);
        }
    }

    /// The button that adds a step in order, and in the simple window also one at the same time.
    pub(super) fn show_add_step(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let simple = !self.list;
        menu(ui, "Add step", |ui| {
            if simple {
                ui.label("After this one");
            }
            for (name, kind) in KINDS {
                if ui.button(name).clicked() {
                    let id = self.settings.setup.add(new_step(kind), self.selected);
                    self.select(id, acts);
                }
            }
            if simple {
                ui.separator();
                ui.label("At the same time");
                ui.push_id("beside", |ui| {
                    for (name, kind) in &KINDS[..2] {
                        if ui.button(format!("{name}, alongside")).clicked() {
                            let setup = &mut self.settings.setup;
                            // In order, the hold would last for a time only.
                            if setup.simple().is_some_and(|step| step.holds()) {
                                setup.set_beside(self.selected, true);
                            }
                            let id = setup.add_beside(new_step(*kind));
                            self.select(id, acts);
                        }
                    }
                });
            }
        });
    }

    fn show_add_to_group(&mut self, ui: &mut Ui, group: u32, acts: &mut Vec<Act>) {
        ui.add_enabled_ui(!self.trying, |ui| {
            menu(ui, "Add to group", |ui| {
                for (name, kind) in &KINDS[..3] {
                    if ui.button(*name).clicked()
                        && let Some(id) = self.settings.setup.add_to_group(new_step(*kind), group)
                    {
                        self.select(id, acts);
                    }
                }
            });
        });
    }
}

const KINDS: [(&str, Kind); 4] = [
    ("Click", Kind::Mouse),
    ("Key press", Kind::Key),
    ("Wait", Kind::Wait),
    ("Group", Kind::Group),
];

fn new_step(kind: Kind) -> Step {
    Step { kind, ..Step::default() }
}

/// How long or how often, in a few words.
fn detail(step: &Step, beside: bool) -> String {
    let when = |trigger: &Trigger| match (trigger.source, trigger.input) {
        (Source::Me | Source::Sequence, Some(input)) => input_name(input),
        (Source::StepStart | Source::StepEnd, _) => "a step".into(),
        (_, None) => "a trigger".into(),
    };
    if beside {
        return match step.begin {
            Begin::Run => "with the run".into(),
            Begin::Round => "each round".into(),
            Begin::Trigger => format!("on {}", when(&step.begin_on)),
        };
    }
    if step.kind == Kind::Group {
        return format!("{} times", grouped(step.repeats.into()));
    }
    match step.ends() {
        End::Times if step.times == 1 => "once".into(),
        End::Times => format!("{} times", grouped(step.times.into())),
        End::Time => time(step.time_ms.into()),
        End::Trigger => format!("until {}", when(&step.end_on)),
    }
}
