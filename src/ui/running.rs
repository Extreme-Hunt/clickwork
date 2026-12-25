//! What is shown during a run: in the small panel what is being pressed, and a way to stop.

use super::{
    Act, View, combo_name, input_name,
    theme::{INK, ON_ACTION, bold, key_cap},
    title,
    widgets::{fit_text, light_button},
};
use crate::{
    model::{Button, End, Kind, Step, StopRule},
    platform::Blocked,
    runner::State,
    words::{grouped, time, times},
};
use eframe::egui::{Align, Color32, Label, Layout, RichText, Sense, Ui, vec2};
use std::time::Instant;

impl View {
    pub(super) fn show_running(&self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let state = self.status.state;
        ui.visuals_mut().override_text_color = Some(ON_ACTION);
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(76.0, 60.0), Sense::hover());
            key_cap(ui, area, Color32::WHITE, INK, 6.0, 10);
            let cap = self.busy_step().map_or("...".into(), |(step, _)| cap(step));
            fit_text(ui, area.translate(vec2(0.0, -3.0)), &cap, 22.0, INK);
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let counting = matches!(state, State::Countdown(_));
                let stop = if counting { "Cancel" } else { "Stop" };
                if light_button(ui, &format!("{stop} ({})", self.hotkey()), 48.0).clicked() {
                    acts.push(Act::Stop);
                }
                let paused = state == State::Paused;
                let name = if paused { "Continue" } else { "Pause" };
                if !counting && light_button(ui, name, 48.0).clicked() {
                    acts.push(Act::Pause(!paused));
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(6.0);
                    let title = RichText::new(self.state_title()).font(bold(20.0));
                    ui.add(Label::new(title).truncate());
                    ui.add(Label::new(self.progress_line()).truncate());
                });
            });
        });
        let beside = self.beside_line();
        if !beside.is_empty() {
            ui.add(Label::new(beside).truncate());
        }
        if let State::Waiting(blocked) = state {
            self.show_reason(ui, blocked, acts);
        }
    }

    pub(super) fn show_reason(&self, ui: &mut Ui, blocked: Blocked, acts: &mut Vec<Act>) {
        ui.add(Label::new(reason(blocked)).wrap());
        if blocked == Blocked::Admin && light_button(ui, "Restart as administrator", 40.0).clicked()
        {
            acts.push(Act::RestartAsAdmin);
        }
    }

    /// The step that is shown, and how often it has pressed: the one in order, or else the first
    /// one at the same time.
    fn busy_step(&self) -> Option<(&Step, u64)> {
        let setup = &self.settings.setup;
        let progress = &self.status.progress;
        if let Some(id) = progress.step {
            return Some((setup.step(id)?, progress.count));
        }
        if let Some((id, count)) = progress.beside.first() {
            return Some((setup.step(*id)?, *count));
        }
        // Not started yet.
        setup.order.first().map(|step| (step.steps.first().unwrap_or(step), 0))
    }

    pub(super) fn state_title(&self) -> String {
        match self.status.state {
            State::Countdown(start) => {
                let left = start.saturating_duration_since(Instant::now()).as_secs_f32();
                format!("Starts in {}", left.ceil().max(1.0))
            }
            // Not "Paused", because Pause is still there to press.
            State::Waiting(_) => "Waiting".into(),
            State::Paused => "Paused".into(),
            State::Running | State::Idle => match self.busy_step() {
                Some((step, _)) => match self.settings.setup.simple() {
                    Some(_) => verb(step).into(),
                    None => {
                        let number = self.settings.setup.number(step.id).unwrap_or_default();
                        format!("{number}. {}", title(step))
                    }
                },
                None => "Waiting for a trigger".into(),
            },
        }
    }

    fn progress_line(&self) -> String {
        let setup = &self.settings.setup;
        let Some((step, count)) = self.busy_step() else { return String::new() };
        if matches!(self.status.state, State::Countdown(_)) {
            return title(step);
        }
        let how_far = match step.ends() {
            _ if step.kind == Kind::Wait || step.holds() => match step.ends() {
                _ if setup.is_endless() || setup.is_beside(step.id) => String::new(),
                End::Time => time(step.time_ms.into()),
                _ => {
                    step.end_on.input.map_or(String::new(), |i| format!("until {}", input_name(i)))
                }
            },
            End::Times if !setup.is_endless() && !setup.is_beside(step.id) => {
                let all = step.times.into();
                format!("{} of {} {}", grouped(count), grouped(all), times(all))
            }
            _ => format!("{} {}", grouped(count), times(count)),
        };
        if setup.simple().is_some() || setup.order.is_empty() {
            return how_far;
        }
        let round = grouped(self.status.progress.round);
        let of = match setup.stop {
            StopRule::Rounds => format!(" of {}", grouped(setup.rounds.into())),
            _ => String::new(),
        };
        let comma = if how_far.is_empty() { "" } else { ", " };
        format!("Round {round}{of}{comma}{how_far}")
    }

    /// Which steps at the same time are busy now.
    fn beside_line(&self) -> String {
        let setup = &self.settings.setup;
        // Without steps in order, the first of them is shown above already.
        let shown = usize::from(setup.order.is_empty());
        let busy = self.status.progress.beside.iter().skip(shown);
        let names: Vec<String> = busy.filter_map(|(id, _)| setup.step(*id)).map(title).collect();
        if names.is_empty() { String::new() } else { format!("Also: {}", names.join(", ")) }
    }
}

/// What is on the key in the panel.
fn cap(step: &Step) -> String {
    match step.kind {
        Kind::Key => combo_name(&step.combo),
        Kind::Wait => "Wait".into(),
        Kind::Group => "Group".into(),
        Kind::Mouse => match step.button {
            Button::Left => "Left",
            Button::Middle => "Middle",
            Button::Right => "Right",
            Button::Back => "Back",
            Button::Forward => "Forward",
        }
        .into(),
    }
}

fn verb(step: &Step) -> &'static str {
    match step.kind {
        _ if step.holds() => "Holding",
        Kind::Mouse => "Clicking",
        Kind::Key => "Pressing",
        Kind::Wait | Kind::Group => "Waiting",
    }
}

fn reason(blocked: Blocked) -> &'static str {
    match blocked {
        Blocked::OwnWindow => {
            "The click would land on Clickwork itself. It continues when the mouse is somewhere else."
        }
        Blocked::OwnFocus => "Click the window that should get the keys. Then it continues.",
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
