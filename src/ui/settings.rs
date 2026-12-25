//! Starting, and what holds for every setup: the hotkey and the countdown.

use super::{
    Act, Choosing, View,
    editor::show_key_choice,
    spot_is_gone,
    theme::{ON_ACTION, RUNNING, bold, focus_ring, key_cap, palette},
    typed,
    widgets::{ROW, button, fit_text, light_button, number, wide_row},
};
use crate::{
    model::StopRule,
    runner::{End, State},
    words::{grouped, time},
};
use eframe::egui::{
    Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};

fn show_message(ui: &mut Ui, message: &mut Option<String>, color: Color32) {
    let Some(text) = message.clone() else { return };
    ui.horizontal_top(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if button(ui, "Close").clicked() {
                *message = None;
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.label(RichText::new(text).color(color));
            });
        });
    });
}

impl View {
    pub(super) fn show_notice(&mut self, ui: &mut Ui) {
        let error = palette(ui).error;
        show_message(ui, &mut self.notice, error);
        let text = palette(ui).text;
        show_message(ui, &mut self.news, text);
    }

    pub(super) fn show_start(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let colors = palette(ui);
        if self.trying && self.status.state != State::Idle {
            self.show_trying(ui, acts);
            return;
        }
        if let Some(result) = &self.result {
            ui.label(result);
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
        let line = if ready { self.summary() } else { self.what_to_fix() };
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

    /// In place of Start while one round is tried.
    fn show_trying(&self, ui: &mut Ui, acts: &mut Vec<Act>) {
        Frame::new().fill(RUNNING).corner_radius(12).inner_margin(Margin::same(12)).show(
            ui,
            |ui| {
                ui.visuals_mut().override_text_color = Some(ON_ACTION);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if light_button(ui, &format!("Stop ({})", self.hotkey()), 48.0).clicked() {
                            acts.push(Act::Stop);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.label(RichText::new(self.state_title()).font(bold(20.0)));
                        });
                    });
                });
                if let State::Waiting(blocked) = self.status.state {
                    self.show_reason(ui, blocked, acts);
                }
            },
        );
    }

    /// How the last run went.
    pub(super) fn result(&self, end: End) -> String {
        let setup = &self.settings.setup;
        let done = if setup.simple().is_some_and(|step| step.holds()) {
            "Everything was released.".to_owned()
        } else {
            format!("Pressed {} times.", grouped(self.status.progress.total))
        };
        match end {
            End::Finished => format!("Finished. {done}"),
            End::Stopped if setup.simple().is_none() && self.status.progress.round > 0 => {
                format!("Stopped in round {}. {done}", grouped(self.status.progress.round))
            }
            End::Stopped => format!("Stopped. {done}"),
            End::Left => {
                format!("Stopped, because Windows was locked or went to sleep. {done}")
            }
            End::Crashed => "Stopped by an error in Clickwork. Everything was released.".to_owned(),
        }
    }

    /// The user pressed the start key while nothing could start.
    pub fn explain_hotkey(&mut self) {
        if self.choosing.is_none() {
            let what = self.what_to_fix();
            self.warn(format!("{} didn't start anything. {what}.", self.hotkey()));
        }
    }

    /// Why Start doesn't work.
    fn what_to_fix(&self) -> String {
        let setup = &self.settings.setup;
        if !self.list {
            return "First fix what is marked".into();
        }
        let wrong = |id| self.problems.iter().any(|(of, _)| *of == Some(id));
        let step = setup.steps().map(|(step, _)| step).find(|s| wrong(s.id) || spot_is_gone(s));
        match step.and_then(|step| setup.number(step.id)) {
            Some(number) => format!("First fix step {number}"),
            None => "First fix what is marked".into(),
        }
    }

    /// What Start is going to do.
    fn summary(&self) -> String {
        let setup = &self.settings.setup;
        let simple = setup.simple();
        let verb = if simple.is_some_and(|step| step.holds()) { "Holds" } else { "Runs" };
        match (setup.stop, simple) {
            (StopRule::Hotkey, None) if !setup.order.is_empty() => {
                format!("Repeats until you press {}", self.hotkey())
            }
            (StopRule::Hotkey, _) => format!("{verb} until you press {}", self.hotkey()),
            (StopRule::Rounds, Some(step)) => {
                let length = step.length_ms().unwrap_or_default();
                format!("{verb} {} times, about {}", grouped(step.times.into()), time(length))
            }
            (StopRule::Rounds, None) => {
                let rounds = match setup.rounds {
                    1 => "1 round".to_owned(),
                    rounds => format!("{} rounds", grouped(rounds.into())),
                };
                match self.round_ms() {
                    Some(ms) => {
                        let length = ms.saturating_mul(setup.rounds.into());
                        format!("{verb} {rounds}, about {}", time(length))
                    }
                    None => format!("{verb} {rounds}"),
                }
            }
            (StopRule::Time, _) => format!("{verb} for {}", time(setup.time_ms.into())),
        }
    }

    pub(super) fn show_options(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let listening = self.choosing == Some(Choosing::Hotkey);
        wide_row(ui, "Start and stop key", 128.0, |ui| {
            let name = Some(self.hotkey());
            let size = vec2(96.0, ROW);
            let what = "Start and stop key";
            show_key_choice(ui, acts, Choosing::Hotkey, listening, size, what, name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label("s");
                let name = "Countdown after clicking Start, in seconds";
                number(ui, &mut self.fields.countdown, name, 44.0, false);
                ui.label("Countdown");
            });
        });
        let text = format!("{} starts the setup that is open here, in any app.", self.hotkey());
        ui.label(RichText::new(text).color(palette(ui).quiet));
        // Empty or 0 means no countdown.
        self.settings.countdown = typed(&self.fields.countdown).min(60);
        if self.hotkey_refused {
            let text = "That key is needed for typing. Choose F1 to F24, Pause or Scroll Lock.";
            ui.label(RichText::new(text).color(palette(ui).error));
        }
    }
}
