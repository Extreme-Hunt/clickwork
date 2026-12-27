//! The list of steps, and what holds for the whole run.

use super::{
    Act, GAP, View, input_name, spot_is_gone,
    theme::{ON_ACTION, RUNNING, bold, chosen, focus_ring, palette},
    title,
    widgets::{entry, menu},
};
use crate::{
    model::{Begin, End, Kind, Source, Step, Trigger},
    runner::State,
    words::{grouped, time},
};
use eframe::egui::{
    Align, Align2, FontId, Id, Key, Layout, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};

const INDENT: f32 = 24.0;
const HEIGHT: f32 = 42.0;
/// How wide the part of a step is that removes it.
const CROSS: f32 = 36.0;
/// Between the steps, which belong together.
const CLOSE: f32 = 5.0;

/// The part of a round that a step takes, in milliseconds.
struct Part {
    from: u64,
    length: u64,
    round: u64,
}

impl View {
    pub(super) fn show_list(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing.y = CLOSE;
        if !self.trying {
            self.followed = None;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("In order").font(bold(20.0)));
            if let Some(ms) = self.round_ms().filter(|ms| *ms > 0) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(format!("{} per round", time(ms)));
                });
            }
        });
        let rows: Vec<(Step, bool, bool)> = {
            let top: Vec<u32> = self.settings.setup.order.iter().map(|step| step.id).collect();
            let steps = self.settings.setup.steps();
            steps.map(|(s, beside)| (s.clone(), beside, !beside && !top.contains(&s.id))).collect()
        };
        let round = self.round_ms();
        // Where in the round the step begins.
        let mut from = 0;
        for (i, (step, _, in_group)) in rows.iter().enumerate().filter(|(_, row)| !row.1) {
            let part = round.filter(|ms| *ms > 0 && !in_group).zip(step.length_ms());
            let part = part.map(|(round, length)| Part { from, length, round });
            from += part.as_ref().map_or(0, |part| part.length);
            self.show_step(ui, i + 1, step, *in_group, part, acts);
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
        ui.add_space(3.0 * GAP);
        ui.label(RichText::new("At the same time").font(bold(20.0)));
        if self.settings.setup.beside.is_empty() {
            let text = "Runs during the steps above, such as a held key.";
            ui.label(RichText::new(text).color(palette(ui).quiet));
        }
        for (i, (step, ..)) in rows.iter().enumerate().filter(|(_, row)| row.1) {
            self.show_step(ui, i + 1, step, false, None, acts);
        }
        ui.add_enabled_ui(!self.trying, |ui| {
            menu(ui, "Add step at the same time", |ui| {
                for (name, kind) in &KINDS[..2] {
                    if entry(ui, *name) {
                        let id = self.settings.setup.add_beside(new_step(*kind));
                        self.select(id, acts);
                    }
                }
            });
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

    /// One step. The line at the bottom is the whole round, with the part that this step takes.
    fn show_step(
        &mut self,
        ui: &mut Ui,
        number: usize,
        step: &Step,
        in_group: bool,
        part: Option<Part>,
        acts: &mut Vec<Act>,
    ) {
        let colors = palette(ui);
        let indent = if in_group { INDENT } else { 0.0 };
        let sense = if self.trying { Sense::hover() } else { Sense::click() };
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), HEIGHT));
        // Its own name, so that the keyboard focus moves along with it.
        let mut response = ui.interact(area, Id::unique(("step", step.id)), sense);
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
        // The keyboard has Delete for it, so it isn't one more stop for Tab.
        let cross = area.with_min_x(area.right() - CROSS);
        let remove = (!self.trying).then(|| {
            let remove = ui.interact(cross, response.id.with("remove"), Sense::CLICK);
            let label = format!("Remove step {number}: {name}");
            remove.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
            remove.on_hover_text("Remove (Delete)")
        });
        // Once for each step that begins, so that the user can scroll in the meantime.
        let begins = runs
            && self.status.progress.step == Some(step.id)
            && self.followed.replace(step.id) != Some(step.id);
        if begins || (selected && std::mem::take(&mut self.reveal)) {
            // With the heading, if it is the first one.
            let above = if number == 1 { HEIGHT } else { GAP };
            let shown = area.with_min_y(area.top() - above).with_max_y(area.bottom() + GAP);
            ui.scroll_to_rect(shown, None);
        }
        // After a click on it, nothing has the focus.
        let focused = ui.memory(|memory| memory.focused());
        let is_free = focused.is_none() && self.choosing.is_none() && self.naming.is_none();
        if !self.trying && (response.has_focus() || (selected && is_free)) {
            self.use_step_keys(ui, step.id, acts);
        }
        let ink = if runs { ON_ACTION } else { colors.text };
        if selected && !runs {
            chosen(ui, area, 8);
        } else {
            let (face, edge) = if runs {
                (RUNNING, RUNNING)
            } else {
                (if response.hovered() { colors.track } else { colors.control }, colors.line)
            };
            ui.painter().rect(area, 8, face, Stroke::new(1.5, edge), StrokeKind::Inside);
        }
        let painter = ui.painter();
        let y = area.center().y - 2.0;
        let left = |x: f32| pos2(area.left() + x, y);
        painter.text(left(12.0), Align2::LEFT_CENTER, number, FontId::proportional(16.0), ink);
        let ink_right = if wrong && !runs { colors.error } else { ink };
        let font = FontId::proportional(16.0);
        let detail = painter.layout_no_wrap(detail, font, ink_right);
        let right = if remove.is_some() { cross.left() } else { area.right() - 12.0 };
        let from = right - detail.size().x;
        let height = detail.size().y;
        painter.galley(pos2(from, y - height / 2.0), detail, ink_right);
        let room = Rect::from_min_max(area.min, pos2(from - 10.0, area.max.y));
        painter.with_clip_rect(room).text(left(38.0), Align2::LEFT_CENTER, name, bold(16.0), ink);
        if let Some(remove) = &remove {
            let color = if remove.hovered() { colors.error } else { colors.quiet };
            let (middle, line) = (pos2(cross.center().x, y), Stroke::new(2.0, color));
            for x in [-4.5, 4.5] {
                painter.line_segment([middle - vec2(x, 4.5), middle + vec2(x, 4.5)], line);
            }
        }
        if let Some(Part { from, length, round }) = part {
            let line = Rect::from_min_max(
                pos2(area.left() + 12.0, area.bottom() - 8.0),
                pos2(area.right() - 12.0, area.bottom() - 5.0),
            );
            let at = |ms: u64| line.left() + line.width() * (ms as f64 / round as f64) as f32;
            // Always wide enough to see, and never past the end.
            let left = at(from).min(line.right() - 3.0);
            let bar = line.with_min_x(left).with_max_x(at(from + length).max(left + 3.0));
            let (behind, color) = if runs {
                (ON_ACTION.gamma_multiply(0.35), ON_ACTION)
            } else {
                (colors.track, colors.accent)
            };
            painter.rect_filled(line, 1, behind);
            painter.rect_filled(bar, 1, color);
            let text = format!("Takes {} of the {} in a round", time(length), time(round));
            response = response.on_hover_text(text);
        }
        if response.has_focus() {
            focus_ring(ui, area, colors.accent, 8);
        }
        if remove.is_some_and(|remove| remove.clicked()) {
            self.remove_step(step.id, acts);
        }
    }

    /// What the keyboard can do with the step that has the focus.
    fn use_step_keys(&mut self, ui: &Ui, id: u32, acts: &mut Vec<Act>) {
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        for (key, up) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
            if pressed(Modifiers::ALT, key) && self.settings.setup.shift(id, up) {
                self.select(id, acts);
            }
        }
        if pressed(Modifiers::NONE, Key::Delete) {
            self.remove_step(id, acts);
            if self.settings.setup.steps().next().is_none()
                || self.settings.setup.simple().is_some()
            {
                self.focus_add = true;
            } else {
                let next = Id::unique(("step", self.selected));
                ui.memory_mut(|memory| memory.request_focus(next));
            }
        }
    }

    /// The button that adds a step in order, and in the simple window also one at the same time.
    pub(super) fn show_add_step(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let simple = !self.list;
        // The list is gone in the next frame, if one step is left.
        let is_shown = simple == self.settings.setup.simple().is_some();
        let focus = is_shown && std::mem::take(&mut self.focus_add);
        let button = menu(ui, "Add step", |ui| {
            if simple {
                ui.label("After this one");
            }
            for (name, kind) in KINDS {
                if entry(ui, name) {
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
        if focus {
            button.request_focus();
        }
    }

    fn show_add_to_group(&mut self, ui: &mut Ui, group: u32, acts: &mut Vec<Act>) {
        ui.add_enabled_ui(!self.trying, |ui| {
            menu(ui, "Add to group", |ui| {
                for (name, kind) in &KINDS[..3] {
                    if entry(ui, *name)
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
