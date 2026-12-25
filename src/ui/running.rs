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
    Align, Color32, Label, Layout, Response, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    accesskit::Role, vec2,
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
        ui.visuals_mut().override_text_color = Some(ON_ACTION);
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(76.0, 60.0), Sense::hover());
            key_cap(ui, area, Color32::WHITE, INK, 6.0, 10);
            fit_text(ui, area.translate(vec2(0.0, -3.0)), &cap, 22.0, INK);
            ui.add_space(4.0);
            let (title, line) = match self.status.state {
                State::Countdown(start) => {
                    let left = start.saturating_duration_since(Instant::now()).as_secs_f32();
                    (format!("Starts in {}", left.ceil().max(1.0)), format!("{verb} {cap}"))
                }
                State::Waiting(_) => {
                    ("Paused".into(), format!("{} times", grouped(self.status.count)))
                }
                State::Running | State::Idle if setup.action == Action::Hold => {
                    (verb.into(), String::new())
                }
                State::Running | State::Idle => {
                    let of = match setup.stop {
                        StopRule::Times => format!("of {} times", grouped(setup.times.into())),
                        _ => "times".into(),
                    };
                    (verb.into(), format!("{} {of}", grouped(self.status.count)))
                }
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let stop = match self.status.state {
                    State::Countdown(_) => "Cancel",
                    _ => "Stop",
                };
                let name = format!("{stop} ({})", self.hotkey());
                if light_button(ui, &name, 48.0).clicked() {
                    acts.push(Act::Stop);
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(6.0);
                    ui.label(RichText::new(title).font(bold(20.0)));
                    ui.label(line);
                });
            });
        });
        if let State::Waiting(blocked) = self.status.state {
            ui.add(Label::new(reason(blocked, is_mouse)).wrap());
            if blocked == Blocked::Admin
                && light_button(ui, "Restart as administrator", 40.0).clicked()
            {
                acts.push(Act::RestartAsAdmin);
            }
        }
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

/// A white button on the running color.
fn light_button(ui: &mut Ui, name: &str, height: f32) -> Response {
    let text = ui.painter().layout_no_wrap(name.into(), bold(17.0), INK);
    let size = vec2(text.size().x + 28.0, height);
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    ui.painter().rect_filled(area, 9, Color32::WHITE);
    if response.hovered() || response.has_focus() {
        let edge = Stroke::new(3.0, INK);
        ui.painter().rect_stroke(area.shrink(3.0), 7, edge, StrokeKind::Inside);
    }
    ui.painter().galley(area.center() - text.size() / 2.0, text, INK);
    response
}
