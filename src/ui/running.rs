//! What the window shows during a run: everything in one color, a count and a way to stop.

use super::{
    Act, View,
    settings::combo_name,
    theme::{INK, ON_ACTION, bold, key_cap},
    widgets::fit_text,
};
use crate::{
    model::{Action, Button, Device, StopRule, grouped},
    platform::Blocked,
    runner::State,
};
use eframe::egui::{
    Align, Align2, Color32, Label, Layout, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, accesskit::Role, vec2,
};
use std::time::Instant;

impl View {
    pub(super) fn show_running(&self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let setup = &self.settings.setup;
        let is_mouse = setup.device == Device::Mouse;
        let cap = match (setup.device, setup.button) {
            (Device::Key, _) => combo_name(&setup.combo),
            (_, Button::Left) => "Left".into(),
            (_, Button::Middle) => "Middle".into(),
            (_, Button::Right) => "Right".into(),
        };
        let verb = match (setup.action, is_mouse) {
            (Action::Hold, _) => "Holding",
            (_, true) => "Clicking",
            (_, false) => "Pressing",
        };
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.visuals_mut().override_text_color = Some(ON_ACTION);
            ui.add_space(8.0);
            let (area, _) = ui.allocate_exact_size(vec2(150.0, 100.0), Sense::hover());
            key_cap(ui, area, Color32::WHITE, INK, 8.0, 14);
            fit_text(ui, area.translate(vec2(0.0, -4.0)), &cap, 32.0, INK);
            ui.add_space(8.0);
            let title = |ui: &mut Ui, text: &str| {
                ui.label(RichText::new(text).font(bold(24.0)));
            };
            match self.status.state {
                State::Countdown(start) => {
                    title(ui, "Starts in");
                    let left = start.saturating_duration_since(Instant::now()).as_secs_f32();
                    big(ui, &format!("{}", left.ceil().max(1.0)));
                }
                State::Waiting(blocked) => {
                    title(ui, "Paused");
                    ui.add_space(4.0);
                    wrapped(ui, reason(blocked, is_mouse));
                    if blocked == Blocked::Admin {
                        ui.add_space(8.0);
                        if light_button(ui, "Restart as administrator", 44.0, 18.0).clicked() {
                            acts.push(Act::RestartAsAdmin);
                        }
                    }
                }
                State::Running | State::Idle => {
                    title(ui, verb);
                    if setup.action == Action::Repeat {
                        big(ui, &grouped(self.status.count));
                        ui.label(match setup.stop {
                            StopRule::Times => format!("of {}", grouped(setup.times.into())),
                            _ if self.status.count == 1 => "time".into(),
                            _ => "times".into(),
                        });
                    }
                }
            }
            ui.add_space(16.0);
            let stop = match self.status.state {
                State::Countdown(_) => "Cancel",
                _ => "Stop",
            };
            let name = format!("{stop} ({})", self.hotkey());
            if light_button(ui, &name, 60.0, 22.0).clicked() {
                acts.push(Act::Stop);
            }
        });
    }
}

fn reason(blocked: Blocked, is_mouse: bool) -> &'static str {
    match blocked {
        Blocked::OwnWindow if is_mouse => {
            "The click would land on Clickwork itself. It continues when the mouse is somewhere else."
        }
        Blocked::OwnWindow => "Click the window that should get the keys. Then it continues.",
        Blocked::Admin => {
            "This program runs as administrator. Windows keeps clicks and keys away from it, and the \
             stop key away from Clickwork. It continues in another program, or after a restart as \
             administrator."
        }
        Blocked::NoScreen => "The spot isn't on any screen. It continues when that screen is back.",
        Blocked::InUse => "You are holding this one yourself. It continues when you let go.",
        Blocked::Refused => "Windows doesn't accept input right now. It continues by itself.",
    }
}

fn big(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(64.0)));
}

fn wrapped(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).size(18.0)).wrap().halign(Align::Center));
}

/// A white button on the running color.
fn light_button(ui: &mut Ui, name: &str, height: f32, size: f32) -> Response {
    let width = ui.available_width().min(280.0);
    let (area, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    ui.painter().rect_filled(area, 10, Color32::WHITE);
    if response.hovered() || response.has_focus() {
        let edge = Stroke::new(3.0, INK);
        ui.painter().rect_stroke(area.shrink(4.0), 7, edge, StrokeKind::Inside);
    }
    ui.painter().text(area.center(), Align2::CENTER_CENTER, name, bold(size), INK);
    response
}
