//! The settings of one step: what to press, how often, where, and when it starts and ends.

use super::{
    Act, Choosing, GAP, View, combo_name, input_name, spot_is_gone,
    theme::palette,
    title, typed,
    widgets::{ROW, button, choices, key_button, number, option, problem, row},
};
use crate::{
    model::{
        Action, Begin, Button, Edge, End, Input, Kind, Problem, Source, Step, StopRule, Trigger,
    },
    platform::key_name,
    words::{parse_position, rate, time},
};
use eframe::egui::{
    Align, ComboBox, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

const NARROW: f32 = 96.0;
const WIDE: f32 = 120.0;

impl View {
    /// Edits the selected step. In the simple window that includes when the run stops.
    pub(super) fn show_editor(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let Some(mut step) = self.settings.setup.step(self.selected).cloned() else {
            ui.label("There are no steps. Add one on the left.");
            return;
        };
        let simple = !self.list;
        let beside = self.settings.setup.is_beside(step.id);
        if !simple && !self.show_tools(ui, &step, beside, acts) {
            return;
        }
        if self.has(true, Problem::Misplaced) {
            ui.label(RichText::new(Problem::Misplaced.text()).color(palette(ui).error));
        }
        match step.kind {
            Kind::Mouse | Kind::Key => {
                choices(
                    ui,
                    "Press with",
                    &mut step.kind,
                    &[(Kind::Mouse, "Mouse"), (Kind::Key, "Key")],
                );
                ui.add_space(GAP);
                if step.kind == Kind::Mouse {
                    show_buttons(ui, &mut step);
                } else {
                    self.show_key(ui, &step, acts);
                }
                ui.add_space(GAP);
                self.show_presses(ui, &mut step);
                if step.kind == Kind::Mouse {
                    self.show_where(ui, &mut step, acts);
                }
                if beside {
                    self.show_begin(ui, &mut step, acts);
                    self.show_end_beside(ui, &mut step, acts);
                } else if !simple {
                    self.show_end(ui, &mut step, acts);
                }
                if simple {
                    self.show_stop(ui, Some(&mut step));
                } else {
                    self.show_warnings(ui, &step);
                }
            }
            Kind::Wait => self.show_end(ui, &mut step, acts),
            Kind::Group => {
                let wrong = self.has(true, Problem::Repeats);
                row(ui, "Repeat", |ui| {
                    number(ui, &mut self.fields.repeats, "Repeat the group", NARROW, wrong);
                    ui.label("times");
                });
                if wrong {
                    problem(ui, Problem::Repeats.text());
                }
                if self.has(true, Problem::EmptyGroup) {
                    problem(ui, Problem::EmptyGroup.text());
                }
                ui.add_space(GAP);
                ui.label(
                    "Does the steps in it one after another, and then again. Move up and Move down \
                     also take steps into a group and out of it.",
                );
            }
        }
        step.interval_ms = typed(&self.fields.interval);
        step.press_ms = typed(&self.fields.press);
        step.times = typed(&self.fields.times);
        step.time_ms = typed(&self.fields.time);
        step.repeats = typed(&self.fields.repeats);
        if let Some(edited) = self.settings.setup.step_mut(step.id) {
            *edited = step;
        }
    }

    /// Moving, copying and removing. Returns false if the step was changed that way.
    fn show_tools(&mut self, ui: &mut Ui, step: &Step, beside: bool, acts: &mut Vec<Act>) -> bool {
        let id = step.id;
        let mut same = true;
        ui.label(
            RichText::new(match self.settings.setup.number(id) {
                Some(number) => format!("{number}. {}", title(step)),
                None => title(step),
            })
            .font(super::theme::bold(20.0)),
        );
        ui.horizontal(|ui| {
            for (name, up) in [("Move up", true), ("Move down", false)] {
                let can = self.settings.setup.clone().shift(id, up);
                if ui.add_enabled_ui(can, |ui| button(ui, name)).inner.clicked() {
                    self.settings.setup.shift(id, up);
                    same = false;
                }
            }
            if button(ui, "Duplicate").clicked()
                && let Some(copy) = self.settings.setup.duplicate(id)
            {
                self.select(copy, acts);
                same = false;
            }
            if button(ui, "Remove").clicked() {
                let number = self.settings.setup.number(id).unwrap_or(1);
                self.settings.setup.remove(id);
                let next = self.settings.setup.steps().take(number).last().map(|(s, _)| s.id);
                self.select(next.unwrap_or(0), acts);
                same = false;
            }
        });
        ui.add_space(GAP);
        if same && step.presses() {
            let mut now = beside;
            row(ui, "Runs", |ui| {
                choices(ui, "Runs", &mut now, &[(false, "In order"), (true, "At the same time")]);
            });
            if now != beside {
                self.settings.setup.set_beside(id, now);
                same = false;
            }
        }
        same
    }

    fn show_key(&mut self, ui: &mut Ui, step: &Step, acts: &mut Vec<Act>) {
        let listening = self.choosing == Some(Choosing::Key);
        ui.horizontal(|ui| {
            let name = combo_name(&step.combo);
            let size = vec2(150.0, 136.0);
            show_key_choice(ui, acts, Choosing::Key, listening, size, "Key", Some(name));
            ui.add_space(GAP);
            ui.vertical(|ui| {
                ui.add_space(34.0);
                ui.label(if listening {
                    "Press the key, or a combination such as Ctrl + C. To cancel, click the key again \
                     or wait 10 seconds."
                } else {
                    "Click the key to choose another one or a combination."
                });
            });
        });
        if self.has(true, Problem::HotkeyInUse) {
            ui.label(RichText::new(Problem::HotkeyInUse.text()).color(palette(ui).error));
        }
    }

    fn show_presses(&mut self, ui: &mut Ui, step: &mut Step) {
        let is_mouse = step.kind == Kind::Mouse;
        row(ui, "Action", |ui| {
            let repeat = if is_mouse { "Click repeatedly" } else { "Press repeatedly" };
            choices(
                ui,
                "Action",
                &mut step.action,
                &[(Action::Repeat, repeat), (Action::Hold, "Hold down")],
            );
        });
        if step.holds() {
            return;
        }
        if is_mouse {
            row(ui, "Clicks", |ui| {
                choices(
                    ui,
                    "Clicks",
                    &mut step.clicks,
                    &[(1, "Single"), (2, "Double"), (3, "Triple")],
                );
            });
        }
        let wrong = self.has(true, Problem::Interval);
        row(ui, "Every", |ui| {
            number(ui, &mut self.fields.interval, "Every, in milliseconds", NARROW, wrong);
            ui.label("ms");
            if !wrong {
                right(ui, &rate(step.interval_ms));
            }
        });
        if wrong {
            problem(ui, Problem::Interval.text());
        }
        let wrong = self.has(true, Problem::PressLength);
        row(ui, "Held for", |ui| {
            number(ui, &mut self.fields.press, "Held for, in milliseconds", NARROW, wrong);
            ui.label("ms");
            let length = step.press_length();
            if !wrong && step.interval_ms > 0 && length.as_millis() < step.press_ms.into() {
                let ms = length.as_secs_f64() * 1000.0;
                right(ui, &format!("shortened to {} ms", (ms * 10.0).round() / 10.0));
            }
        });
        if wrong {
            problem(ui, Problem::PressLength.text());
        }
    }

    fn show_where(&mut self, ui: &mut Ui, step: &mut Step, acts: &mut Vec<Act>) {
        let was_fixed = step.fixed_spot;
        row(ui, "Where", |ui| {
            choices(
                ui,
                "Where",
                &mut step.fixed_spot,
                &[(false, "At the cursor"), (true, "Fixed spot")],
            );
        });
        // There is no spot yet the first time.
        if step.fixed_spot && !was_fixed && step.spot.is_none() {
            acts.push(Act::Choose(Choosing::Spot));
        }
        if !step.fixed_spot {
            return;
        }
        let picking = self.choosing == Some(Choosing::Spot);
        row(ui, "", |ui| {
            let name = if picking { "Cancel" } else { "Pick on screen" };
            if button(ui, name).clicked() {
                acts.push(choose(Choosing::Spot, picking));
            }
            if picking {
                ui.label("Click the spot, or press Esc.");
            }
        });
        if !picking {
            let wrong = self.has(true, Problem::NoSpot);
            row(ui, "", |ui| {
                ui.label("x");
                number(ui, &mut self.fields.x, "Spot, x in pixels", NARROW, wrong);
                ui.label("y");
                number(ui, &mut self.fields.y, "Spot, y in pixels", NARROW, wrong);
            });
            let (x, y) = (parse_position(&self.fields.x), parse_position(&self.fields.y));
            step.spot = x.zip(y);
        }
        if self.has(true, Problem::NoSpot) && !picking {
            problem(ui, Problem::NoSpot.text());
        }
        if spot_is_gone(step) && !picking {
            problem(ui, "This spot isn't on any screen. Pick another one.");
        }
    }

    /// When a step in order ends.
    fn show_end(&mut self, ui: &mut Ui, step: &mut Step, acts: &mut Vec<Act>) {
        let ends = step.ends();
        let mut end = ends;
        let waits = step.kind == Kind::Wait;
        let name = if waits { "Until" } else { "Ends" };
        row(ui, name, |ui| {
            let all = [
                (End::Times, "After times"),
                (End::Time, "After time"),
                (End::Trigger, "On a trigger"),
            ];
            // Waiting and holding can't be counted.
            let counts = !waits && !step.holds();
            choices(ui, name, &mut end, if counts { &all } else { &all[1..] });
        });
        if end != ends {
            step.end = end;
        }
        match end {
            End::Times => {
                let wrong = self.has(true, Problem::Times);
                row(ui, "", |ui| {
                    number(ui, &mut self.fields.times, "Number of times", NARROW, wrong);
                    ui.label("times");
                    if let Some(length) = step.length_ms().filter(|_| !wrong) {
                        right(ui, &time(length));
                    }
                });
                if wrong {
                    problem(ui, Problem::Times.text());
                }
            }
            End::Time => {
                let wrong = self.has(true, Problem::Time);
                show_time(ui, &mut self.fields.time, "Time, in milliseconds", step.time_ms, wrong);
                if wrong {
                    problem(ui, Problem::Time.text());
                }
            }
            End::Trigger => {
                self.show_trigger(ui, &mut step.end_on, Choosing::EndTrigger, false, acts);
            }
        }
    }

    fn show_begin(&mut self, ui: &mut Ui, step: &mut Step, acts: &mut Vec<Act>) {
        ui.push_id("begin", |ui| {
            row(ui, "Starts", |ui| {
                let begins = [
                    (Begin::Run, "With the run"),
                    (Begin::Round, "Each round"),
                    (Begin::Trigger, "On a trigger"),
                ];
                choices(ui, "Starts", &mut step.begin, &begins);
            });
            if step.begin == Begin::Trigger {
                self.show_trigger(ui, &mut step.begin_on, Choosing::BeginTrigger, true, acts);
            }
            if self.has(true, Problem::NoRounds) {
                problem(ui, Problem::NoRounds.text());
            }
        });
    }

    fn show_end_beside(&mut self, ui: &mut Ui, step: &mut Step, acts: &mut Vec<Act>) {
        ui.push_id("end", |ui| {
            row(ui, "Ends", |ui| {
                let ends = [(false, "With the run"), (true, "On a trigger")];
                choices(ui, "Ends", &mut step.until_trigger, &ends);
            });
            if step.until_trigger {
                self.show_trigger(ui, &mut step.end_on, Choosing::EndTrigger, true, acts);
            }
        });
    }

    /// What starts or ends a step. Only the user can end a step in order.
    fn show_trigger(
        &mut self,
        ui: &mut Ui,
        trigger: &mut Trigger,
        which: Choosing,
        beside: bool,
        acts: &mut Vec<Act>,
    ) {
        // Both can be there at once, so each says which one it is.
        let group = if which == Choosing::BeginTrigger { "Starts" } else { "Ends" };
        if beside {
            row(ui, "When", |ui| {
                let sources = [
                    (Source::Me, "By me"),
                    (Source::Sequence, "By steps"),
                    (Source::StepStart, "Step start"),
                    (Source::StepEnd, "Step end"),
                ];
                choices(ui, group, &mut trigger.source, &sources);
            });
        }
        if matches!(trigger.source, Source::StepStart | Source::StepEnd) {
            row(ui, "", |ui| {
                ui.spacing_mut().interact_size.y = ROW;
                self.show_step_choice(ui, trigger, which);
            });
        } else {
            let mut is_key = !matches!(trigger.input, Some(Input::Button(_)));
            let was_key = is_key;
            row(ui, if beside { "" } else { "When" }, |ui| {
                choices(ui, group, &mut is_key, &[(true, "A key"), (false, "A mouse button")]);
            });
            if is_key != was_key {
                // The one from before, if there was one.
                let fits = |input: &Input| matches!(input, Input::Key(_)) == is_key;
                let place = (self.selected, which);
                let spare = self.spare.remove(&place).filter(fits);
                self.spare.extend(trigger.input.map(|input| (place, input)));
                trigger.input = spare.or_else(|| (!is_key).then_some(Input::Button(Button::Right)));
            }
            if let Some(Input::Button(button)) = &mut trigger.input {
                row(ui, "", |ui| {
                    let buttons = [
                        (Button::Left, "Left"),
                        (Button::Middle, "Middle"),
                        (Button::Right, "Right"),
                        (Button::Back, "Back"),
                        (Button::Forward, "Forward"),
                    ];
                    choices(ui, group, button, &buttons);
                });
            }
            row(ui, "", |ui| {
                if is_key {
                    let name = match trigger.input {
                        Some(Input::Key(key)) => Some(key_name(key)),
                        _ => None,
                    };
                    let listening = self.choosing == Some(which);
                    let size = vec2(NARROW, ROW);
                    show_key_choice(
                        ui,
                        acts,
                        which,
                        listening,
                        size,
                        &format!("{group}: trigger key"),
                        name,
                    );
                }
                let edges = [(Edge::Press, "Pressed"), (Edge::Release, "Released")];
                choices(ui, group, &mut trigger.edge, &edges);
            });
        }
        let found = if which == Choosing::BeginTrigger {
            [Problem::BeginTrigger, Problem::BeginTriggerIsHotkey, Problem::BeginStep]
        } else {
            [Problem::EndTrigger, Problem::EndTriggerIsHotkey, Problem::EndStep]
        };
        if let Some(found) = found.into_iter().find(|p| self.has(true, *p)) {
            problem(ui, found.text());
        }
    }

    fn show_step_choice(&self, ui: &mut Ui, trigger: &mut Trigger, which: Choosing) {
        let steps: Vec<(u32, String)> = self
            .settings
            .setup
            .steps()
            .enumerate()
            .filter(|(_, (step, beside))| !beside && step.kind != Kind::Group)
            .map(|(i, (step, _))| (step.id, format!("{}. {}", i + 1, title(step))))
            .collect();
        let chosen = steps.iter().find(|(id, _)| Some(*id) == trigger.step);
        let text = chosen.map_or("Choose a step", |(_, name)| name);
        let list = ComboBox::from_id_salt(which as u8).width(ui.available_width());
        let list = list.selected_text(text).show_ui(ui, |ui| {
            for (id, name) in &steps {
                ui.selectable_value(&mut trigger.step, Some(*id), name);
            }
        });
        let begins = which == Choosing::BeginTrigger;
        let name = if begins { "Starts with which step" } else { "Ends with which step" };
        ui.ctx().accesskit_node_builder(list.response.id, |node| node.set_label(name));
    }

    /// Things that work, but maybe not as expected.
    fn show_warnings(&self, ui: &mut Ui, step: &Step) {
        let setup = &self.settings.setup;
        let mut warn = |text: &str| {
            ui.add_space(GAP);
            ui.label(RichText::new(text).color(palette(ui).quiet));
        };
        if setup.is_held_elsewhere(step) {
            let name = input_name(step.input());
            warn(&format!("While another step holds {name}, these presses do nothing."));
        }
        if setup.waits_for_a_button(step) {
            warn("Clicks at a spot wait while another step holds a mouse button.");
        }
    }

    /// When the run stops. In the simple window the number of times belongs to its only step.
    pub(super) fn show_stop(&mut self, ui: &mut Ui, only: Option<&mut Step>) {
        let simple = only.is_some();
        let holds = only.as_ref().is_some_and(|step| step.holds());
        let was = self.settings.setup.stop;
        row(ui, "Stop", |ui| {
            let hotkey = format!("With {}", self.hotkey());
            let rules = [
                (StopRule::Hotkey, hotkey.as_str()),
                (StopRule::Rounds, if simple { "After times" } else { "After rounds" }),
                (StopRule::Time, "After time"),
            ];
            choices(ui, "Stop", &mut self.settings.setup.stop, &rules);
        });
        if let Some(step) = only
            && self.settings.setup.stop == StopRule::Rounds
            && was != StopRule::Rounds
        {
            // Left from when there were more steps. The simple window doesn't show these two.
            step.end = End::Times;
            self.settings.setup.rounds = 1;
            self.fields.rounds = "1".into();
        }
        match self.settings.setup.stop {
            StopRule::Rounds if simple => {
                let wrong = self.has(true, Problem::Times);
                if !holds {
                    row(ui, "", |ui| {
                        number(ui, &mut self.fields.times, "Number of times", NARROW, wrong);
                        ui.label("times");
                    });
                }
                if wrong {
                    problem(ui, Problem::Times.text());
                } else if self.has(true, Problem::HoldTimes) {
                    problem(ui, Problem::HoldTimes.text());
                }
            }
            StopRule::Rounds => {
                let wrong = self.has(false, Problem::Rounds);
                row(ui, "", |ui| {
                    number(ui, &mut self.fields.rounds, "Number of rounds", NARROW, wrong);
                    ui.label("rounds");
                });
                if wrong {
                    problem(ui, Problem::Rounds.text());
                } else if self.has(false, Problem::NoRounds) {
                    problem(ui, Problem::NoRounds.text());
                }
            }
            StopRule::Time => {
                let wrong = self.has(false, Problem::TotalTime);
                let ms = self.settings.setup.time_ms;
                show_time(
                    ui,
                    &mut self.fields.total_time,
                    "Total time, in milliseconds",
                    ms,
                    wrong,
                );
                if wrong {
                    problem(ui, Problem::TotalTime.text());
                }
            }
            StopRule::Hotkey => {}
        }
        self.settings.setup.rounds = typed(&self.fields.rounds);
        self.settings.setup.time_ms = typed(&self.fields.total_time);
    }
}

/// A key to click on, to choose another one by pressing it.
pub fn show_key_choice(
    ui: &mut Ui,
    acts: &mut Vec<Act>,
    which: Choosing,
    listening: bool,
    size: eframe::egui::Vec2,
    what: &str,
    name: Option<String>,
) {
    let (face, label) = if listening {
        ("Press a key".to_owned(), "Press a key now, or click to cancel".to_owned())
    } else {
        match name {
            Some(name) => (name.clone(), format!("{what}: {name}. Click to choose another")),
            None => ("Choose".to_owned(), format!("{what}: none. Click to choose one")),
        }
    };
    if key_button(ui, size, &face, &label, listening).clicked() {
        acts.push(choose(which, listening));
    }
}

fn choose(what: Choosing, already: bool) -> Act {
    if already { Act::CancelChoosing } else { Act::Choose(what) }
}

/// Text at the right end of a row.
fn right(ui: &mut Ui, text: &str) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(text));
}

fn show_time(ui: &mut Ui, field: &mut String, name: &str, ms: u32, wrong: bool) {
    row(ui, "", |ui| {
        number(ui, field, name, WIDE, wrong);
        ui.label("ms");
        if !wrong && ms >= 1000 {
            right(ui, &time(ms.into()));
        }
    });
}

fn show_buttons(ui: &mut Ui, step: &mut Step) {
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(124.0, 136.0), Sense::hover());
        draw_mouse(ui, area, step.button);
        let columns: [&[_]; 2] = [
            &[
                (Button::Left, "Left button"),
                (Button::Middle, "Middle button"),
                (Button::Right, "Right button"),
            ],
            // The ones at the side.
            &[(Button::Back, "Back button"), (Button::Forward, "Forward button")],
        ];
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        for column in columns {
            ui.vertical(|ui| {
                ui.set_width(width);
                for (button, name) in column {
                    if option(ui, name, step.button == *button).clicked() {
                        step.button = *button;
                    }
                }
            });
        }
    });
}

/// A computer mouse with the chosen button filled in.
fn draw_mouse(ui: &Ui, area: Rect, button: Button) {
    let colors = palette(ui);
    let body = Rect::from_center_size(area.center(), vec2(88.0, 130.0)).translate(vec2(0.0, -2.0));
    let line = Stroke::new(2.0, colors.cap_line);
    let painter = ui.painter();
    for (side, y) in [(Button::Forward, 62.0), (Button::Back, 86.0)] {
        let place = pos2(body.left() - 7.0, body.top() + y);
        let shape = Rect::from_min_size(place, vec2(14.0, 21.0));
        let face = if button == side { colors.action } else { colors.control };
        painter.rect_filled(shape, 4, face);
        painter.rect_stroke(shape, 4, line, StrokeKind::Inside);
    }
    painter.rect_filled(body.translate(vec2(0.0, 5.0)), 44, colors.line);
    painter.rect_filled(body, 44, colors.control);
    let split = body.top() + 56.0;
    let fill = |from: f32, to: f32| {
        let clip = Rect::from_min_max(pos2(from, body.top()), pos2(to, split));
        painter.with_clip_rect(clip).rect_filled(body, 44, colors.action);
    };
    match button {
        Button::Left => fill(body.left(), body.center().x),
        Button::Right => fill(body.center().x, body.right()),
        Button::Middle | Button::Back | Button::Forward => {}
    }
    painter.rect_stroke(body, 44, line, StrokeKind::Inside);
    painter.hline(body.x_range(), split, line);
    painter.vline(body.center().x, body.top()..=split, line);
    let wheel = Rect::from_center_size(pos2(body.center().x, body.top() + 32.0), vec2(16.0, 30.0));
    let face = if button == Button::Middle { colors.action } else { colors.control };
    painter.rect_filled(wheel, 8, face);
    painter.rect_stroke(wheel, 8, line, StrokeKind::Middle);
}
