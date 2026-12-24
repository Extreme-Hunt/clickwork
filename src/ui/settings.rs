//! What to press, how often, where, and when to stop.

use super::{
    Act, Choosing, View,
    theme::{ON_ACTION, bold, focus_ring, key_cap, palette},
    widgets::{ROW, button, choices, fit_text, key_button, number, option, problem, row, wide_row},
};
use crate::{
    model::{Action, Button, Combo, Device, Problem, StopRule, rate, time},
    platform::key_name,
    runner::End,
};
use eframe::egui::{
    Align, Align2, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

const GAP: f32 = 8.0;

pub fn combo_name(combo: &Combo) -> String {
    combo.keys().into_iter().map(key_name).collect::<Vec<_>>().join(" + ")
}

impl View {
    pub(super) fn show_settings(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        if let Some(notice) = self.notice.clone() {
            ui.horizontal_top(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if button(ui, "Close").clicked() {
                        self.notice = None;
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.label(RichText::new(notice).color(palette(ui).error));
                    });
                });
            });
        }
        let devices = [(Device::Mouse, "Mouse"), (Device::Key, "Key")];
        choices(ui, &mut self.settings.setup.device, &devices);
        ui.add_space(GAP);
        match self.settings.setup.device {
            Device::Mouse => self.show_buttons(ui),
            Device::Key => self.show_key(ui, acts),
        }
        ui.add_space(GAP);
        self.show_rows(ui, acts);
        self.read_fields();
        ui.add_space(GAP);
        self.show_start(ui, acts);
        ui.add_space(GAP);
        self.show_options(ui, acts);
    }

    fn show_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(124.0, 136.0), Sense::hover());
            draw_mouse(ui, area, self.settings.setup.button);
            ui.vertical(|ui| {
                for (button, name) in [
                    (Button::Left, "Left button"),
                    (Button::Middle, "Middle button"),
                    (Button::Right, "Right button"),
                ] {
                    if option(ui, name, self.settings.setup.button == button).clicked() {
                        self.settings.setup.button = button;
                    }
                }
            });
        });
    }

    fn show_key(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let listening = self.choosing == Some(Choosing::Key);
        ui.horizontal(|ui| {
            let name = combo_name(&self.settings.setup.combo);
            let (face, label) = if listening {
                ("Press a key".to_owned(), "Press a key now, or click to cancel".to_owned())
            } else {
                (name.clone(), format!("Key: {name}. Click to choose another"))
            };
            if key_button(ui, vec2(150.0, 136.0), &face, &label, listening).clicked() {
                acts.push(choose(Choosing::Key, listening));
            }
            ui.add_space(GAP);
            ui.vertical(|ui| {
                ui.add_space(34.0);
                ui.label(if listening {
                    "Press the key, or a combination such as Ctrl + C. Click the key again to cancel."
                } else {
                    "Click the key to choose another one or a combination."
                });
            });
        });
        if self.has(Problem::HotkeyInUse) {
            ui.label(RichText::new(Problem::HotkeyInUse.text()).color(palette(ui).error));
        }
    }

    fn show_rows(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let is_mouse = self.settings.setup.device == Device::Mouse;
        let repeats = self.settings.setup.action == Action::Repeat;
        row(ui, "Action", |ui| {
            let repeat = if is_mouse { "Click repeatedly" } else { "Press repeatedly" };
            let actions = [(Action::Repeat, repeat), (Action::Hold, "Hold down")];
            choices(ui, &mut self.settings.setup.action, &actions);
        });
        if repeats {
            if is_mouse {
                row(ui, "Clicks", |ui| {
                    let clicks = [(1, "Single"), (2, "Double"), (3, "Triple")];
                    choices(ui, &mut self.settings.setup.clicks, &clicks);
                });
            }
            let wrong = self.has(Problem::Interval);
            row(ui, "Every", |ui| {
                number(ui, &mut self.fields.interval, "Every, in milliseconds", 96.0, wrong);
                ui.label("ms");
                if !wrong {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(rate(self.settings.setup.interval_ms));
                    });
                }
            });
            if wrong {
                problem(ui, Problem::Interval.text());
            }
            let wrong = self.has(Problem::PressLength);
            row(ui, "Held for", |ui| {
                number(ui, &mut self.fields.press, "Held for, in milliseconds", 96.0, wrong);
                ui.label("ms");
                let setup = &self.settings.setup;
                let length = setup.press_length();
                if !wrong && setup.interval_ms > 0 && length.as_millis() < setup.press_ms.into() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ms = length.as_secs_f64() * 1000.0;
                        ui.label(format!("shortened to {} ms", (ms * 10.0).round() / 10.0));
                    });
                }
            });
            if wrong {
                problem(ui, Problem::PressLength.text());
            }
        }
        if is_mouse {
            self.show_where(ui, acts);
        }
        row(ui, "Stop", |ui| {
            let hotkey = format!("With {}", self.hotkey());
            let rules = [
                (StopRule::Hotkey, hotkey.as_str()),
                (StopRule::Times, "After times"),
                (StopRule::Time, "After time"),
            ];
            choices(ui, &mut self.settings.setup.stop, &rules);
        });
        let found = [Problem::HoldTimes, Problem::Times, Problem::Time];
        let found = found.into_iter().find(|p| self.has(*p));
        match self.settings.setup.stop {
            StopRule::Times if repeats => row(ui, "", |ui| {
                let wrong = found.is_some();
                number(ui, &mut self.fields.times, "Number of times", 96.0, wrong);
                ui.label("times");
            }),
            StopRule::Time => row(ui, "", |ui| {
                let wrong = found.is_some();
                number(ui, &mut self.fields.time, "Time, in milliseconds", 120.0, wrong);
                ui.label("ms");
                if !wrong && self.settings.setup.time_ms >= 1000 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(time(self.settings.setup.time_ms.into()));
                    });
                }
            }),
            _ => {}
        }
        if let Some(found) = found {
            problem(ui, found.text());
        }
    }

    fn show_where(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let was_fixed = self.settings.setup.fixed_spot;
        row(ui, "Where", |ui| {
            let places = [(false, "At the cursor"), (true, "Fixed spot")];
            choices(ui, &mut self.settings.setup.fixed_spot, &places);
        });
        let setup = &self.settings.setup;
        // There is no spot yet the first time.
        if setup.fixed_spot && !was_fixed && setup.spot.is_none() {
            acts.push(Act::Choose(Choosing::Spot));
        }
        if !setup.fixed_spot {
            return;
        }
        let picking = self.choosing == Some(Choosing::Spot);
        let spot = setup.spot;
        row(ui, "", |ui| {
            let name = if picking { "Cancel" } else { "Pick on screen" };
            if button(ui, name).clicked() {
                acts.push(choose(Choosing::Spot, picking));
            }
            if picking {
                ui.label("Click the spot, or press Esc.");
            } else if let Some((x, y)) = spot {
                ui.label(format!("x {x}, y {y}"));
            }
        });
        if self.has(Problem::NoSpot) && !picking {
            problem(ui, Problem::NoSpot.text());
        }
        if self.spot_is_gone() && !picking {
            problem(ui, "This spot isn't on any screen. Pick another one.");
        }
    }

    fn show_start(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let colors = palette(ui);
        if let Some(end) = self.status.end {
            let count = crate::model::grouped(self.status.count);
            ui.label(match end {
                End::Finished | End::Stopped if self.settings.setup.action == Action::Hold => {
                    "Stopped. Everything was released.".to_owned()
                }
                End::Finished => format!("Finished. Pressed {count} times."),
                End::Stopped => format!("Stopped. Pressed {count} times."),
                End::Left => format!(
                    "Stopped, because Windows was locked or went to sleep. Pressed {count} times."
                ),
                End::Crashed => {
                    "Stopped by an error in Clickwork. Everything was released.".to_owned()
                }
            });
        }
        let ready = self.ready().is_some();
        let sense = if ready { Sense::click() } else { Sense::hover() };
        let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ready, "Start"));
        if response.clicked() {
            acts.push(Act::Start);
        }
        let (fill, ink) =
            if ready { (colors.action, ON_ACTION) } else { (colors.track, colors.quiet) };
        ui.painter().rect_filled(area, 12, fill);
        if response.hovered() && ready {
            let edge = Stroke::new(3.0, colors.cap_line);
            ui.painter().rect_stroke(area, 12, edge, StrokeKind::Inside);
        }
        let left = area.left() + 20.0;
        let text = |y: f32, text: &str, font: FontId| {
            ui.painter().text(pos2(left, area.top() + y), Align2::LEFT_CENTER, text, font, ink);
        };
        text(27.0, "Start", bold(25.0));
        let line = if ready { self.summary() } else { "First fix what is marked above".to_owned() };
        text(52.0, &line, FontId::proportional(16.0));
        let name = self.hotkey();
        let width = 40.0_f32.max(16.0 + 10.0 * name.chars().count() as f32).min(110.0);
        let cap = Rect::from_center_size(
            pos2(area.right() - 20.0 - width / 2.0, area.center().y),
            vec2(width, 38.0),
        );
        key_cap(ui, cap, fill, ink, 4.0, 7);
        fit_text(ui, cap.translate(vec2(0.0, -2.0)), &name, 16.0, ink);
        if response.has_focus() {
            focus_ring(ui, area, colors.accent, 12);
        }
    }

    /// What Start is going to do.
    fn summary(&self) -> String {
        let setup = &self.settings.setup;
        let verb = if setup.action == Action::Hold { "Holds" } else { "Runs" };
        match setup.stop {
            StopRule::Hotkey => format!("{verb} until you press {}", self.hotkey()),
            StopRule::Times => {
                let length = u64::from(setup.times) * u64::from(setup.interval_ms);
                let times = crate::model::grouped(setup.times.into());
                format!("{verb} {times} times, about {}", time(length))
            }
            StopRule::Time => format!("{verb} for {}", time(setup.time_ms.into())),
        }
    }

    fn show_options(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let listening = self.choosing == Some(Choosing::Hotkey);
        wide_row(ui, "Start and stop key", 128.0, |ui| {
            let name = self.hotkey();
            let (face, label) = if listening {
                ("Press a key".to_owned(), "Press a key now, or click to cancel".to_owned())
            } else {
                (name.clone(), format!("Start and stop key: {name}. Click to choose another"))
            };
            if key_button(ui, vec2(96.0, ROW), &face, &label, listening).clicked() {
                acts.push(choose(Choosing::Hotkey, listening));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label("s");
                let name = "Countdown after clicking Start, in seconds";
                number(ui, &mut self.fields.countdown, name, 44.0, false);
                ui.label("Countdown");
            });
        });
        if self.hotkey_refused {
            let text = "That key is needed for typing. Choose F1 to F24, Pause or Scroll Lock.";
            ui.label(RichText::new(text).color(palette(ui).error));
        }
    }
}

fn choose(what: Choosing, already: bool) -> Act {
    if already { Act::CancelChoosing } else { Act::Choose(what) }
}

/// A computer mouse with the chosen button filled in.
fn draw_mouse(ui: &Ui, area: Rect, button: Button) {
    let colors = palette(ui);
    let body = Rect::from_center_size(area.center(), vec2(88.0, 130.0)).translate(vec2(0.0, -2.0));
    let line = Stroke::new(2.0, colors.cap_line);
    let painter = ui.painter();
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
        Button::Middle => {}
    }
    painter.rect_stroke(body, 44, line, StrokeKind::Inside);
    painter.hline(body.x_range(), split, line);
    painter.vline(body.center().x, body.top()..=split, line);
    let wheel = Rect::from_center_size(pos2(body.center().x, body.top() + 32.0), vec2(16.0, 30.0));
    let face = if button == Button::Middle { colors.action } else { colors.control };
    painter.rect_filled(wheel, 8, face);
    painter.rect_stroke(wheel, 8, line, StrokeKind::Middle);
}
