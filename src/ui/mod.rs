//! The window: the settings, or during a run what is happening. It only draws and edits. What has
//! to be done outside the window is returned as `Act`s.

mod running;
mod settings;
pub mod theme;
mod widgets;

use crate::{
    model::{Problem, Setup, fits_hotkey, parse_number},
    platform::{key_name, on_screen},
    runner::{State, Status},
    store::Settings,
};
use eframe::egui::{Align, Frame, Layout, Margin, ScrollArea, Ui};

pub const WIDTH: f32 = 440.0;
pub const PANEL_WIDTH: f32 = 400.0;
const MARGIN: i8 = 20;
const PANEL_MARGIN: i8 = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Start,
    Stop,
    Choose(Choosing),
    CancelChoosing,
    RestartAsAdmin,
}

/// What the user is choosing outside the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choosing {
    Key,
    Hotkey,
    Spot,
}

/// Numbers as they were typed, which may not be numbers yet.
struct Fields {
    interval: String,
    press: String,
    times: String,
    time: String,
    countdown: String,
}

pub struct View {
    pub settings: Settings,
    pub status: Status,
    pub choosing: Option<Choosing>,
    /// Something that went wrong, until it is closed.
    pub notice: Option<String>,
    /// How high the window has to be to show everything.
    pub height: f32,
    /// The same for the small panel during a run.
    pub panel_height: f32,
    hotkey_refused: bool,
    fields: Fields,
}

impl View {
    pub fn new(settings: Settings) -> Self {
        let setup = &settings.setup;
        let text = |number: u32| if number == 0 { String::new() } else { number.to_string() };
        let fields = Fields {
            interval: text(setup.interval_ms),
            press: text(setup.press_ms),
            times: text(setup.times),
            time: text(setup.time_ms),
            countdown: settings.countdown.to_string(),
        };
        let status = Status { state: State::Idle, count: 0, end: None };
        Self {
            settings,
            status,
            choosing: None,
            notice: None,
            height: 0.0,
            panel_height: 0.0,
            hotkey_refused: false,
            fields,
        }
    }

    /// The setup, if nothing keeps it from running.
    pub fn ready(&self) -> Option<&Setup> {
        let setup = &self.settings.setup;
        (setup.problems(self.settings.hotkey).is_empty() && !self.spot_is_gone()).then_some(setup)
    }

    /// Returns whether the key can be used.
    pub fn choose_hotkey(&mut self, key: crate::model::Key) -> bool {
        self.hotkey_refused = !fits_hotkey(key);
        if !self.hotkey_refused {
            self.settings.hotkey = key;
        }
        !self.hotkey_refused
    }

    pub fn show(&mut self, ui: &mut Ui) -> Vec<Act> {
        let mut acts = vec![];
        let area = ui.max_rect();
        if self.status.state == State::Idle {
            ui.painter().rect_filled(area, 0, theme::palette(ui).back);
            let output = ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                Frame::new().inner_margin(Margin::same(MARGIN)).show(ui, |ui| {
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        self.show_settings(ui, &mut acts);
                    });
                });
            });
            self.height = output.content_size.y;
        } else {
            ui.painter().rect_filled(area, 0, theme::RUNNING);
            let output = Frame::new().inner_margin(Margin::same(PANEL_MARGIN)).show(ui, |ui| {
                self.show_running(ui, &mut acts);
            });
            self.panel_height = output.response.rect.height();
        }
        acts
    }

    fn spot_is_gone(&self) -> bool {
        self.settings.setup.place().is_some_and(|spot| !on_screen(spot))
    }

    fn has(&self, problem: Problem) -> bool {
        self.settings.setup.problems(self.settings.hotkey).contains(&problem)
    }

    fn hotkey(&self) -> String {
        key_name(self.settings.hotkey)
    }

    fn read_fields(&mut self) {
        let setup = &mut self.settings.setup;
        let number = |text: &str| parse_number(text).unwrap_or(0);
        setup.interval_ms = number(&self.fields.interval);
        setup.press_ms = number(&self.fields.press);
        setup.times = number(&self.fields.times);
        setup.time_ms = number(&self.fields.time);
        // Empty or 0 means no countdown.
        self.settings.countdown = number(&self.fields.countdown).min(60);
    }
}
