//! The window: a single step, a list of steps, or during a run what is happening. It only draws and
//! edits. What has to be done outside the window is returned as `Act`s.

mod editor;
mod fonts;
mod list;
mod running;
mod settings;
mod setups;
pub mod theme;
mod update;
mod widgets;

use crate::{
    edit::History,
    library::Named,
    model::{Combo, Input, Kind, Problem, Setup, Source, Step, Trigger, fits_hotkey},
    platform::{key_name, on_screen},
    runner::{End, State, Status},
    store::Settings,
    words::parse_number,
};
use eframe::egui::{Align, Frame, Id, Key, Layout, Margin, Modifiers, ScrollArea, Ui, vec2};
use std::collections::HashMap;
pub use update::Update;

/// How wide the window is with one step, and with a list of steps.
pub const WIDTH: f32 = 440.0;
pub const LIST_WIDTH: f32 = 864.0;
pub const PANEL_WIDTH: f32 = 480.0;
const COLUMN: f32 = 400.0;
const MARGIN: i8 = 20;
const PANEL_MARGIN: i8 = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Start,
    /// Runs the steps in order once.
    TryOnce,
    Stop,
    Pause(bool),
    Choose(Choosing),
    CancelChoosing,
    RestartAsAdmin,
    Import,
    Export {
        all: bool,
    },
    OpenLog,
    CheckForUpdate,
    GetUpdate,
    CancelUpdate,
    /// Into the version that is ready.
    Restart,
}

/// What the user is choosing outside the window. All but the hotkey are for the selected step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choosing {
    Key,
    Hotkey,
    Spot,
    BeginTrigger,
    EndTrigger,
}

/// Numbers as they were typed, which may not be numbers yet.
#[derive(Clone, PartialEq)]
struct Fields {
    interval: String,
    press: String,
    times: String,
    time: String,
    repeats: String,
    x: String,
    y: String,
    rounds: String,
    total_time: String,
    countdown: String,
}

impl Fields {
    fn new(settings: &Settings, step: &Step) -> Self {
        let text = |number: u32| if number == 0 { String::new() } else { number.to_string() };
        Self {
            interval: text(step.interval_ms),
            press: text(step.press_ms),
            times: text(step.times),
            time: text(step.time_ms),
            repeats: text(step.repeats),
            x: step.spot.map_or(String::new(), |spot| spot.0.to_string()),
            y: step.spot.map_or(String::new(), |spot| spot.1.to_string()),
            rounds: text(settings.setup.rounds),
            total_time: text(settings.setup.time_ms),
            countdown: settings.countdown.to_string(),
        }
    }
}

/// The number in a field, or 0 if there is none. That is refused where it is used.
fn typed(text: &str) -> u32 {
    parse_number(text).unwrap_or(0)
}

pub struct View {
    pub settings: Settings,
    pub status: Status,
    pub choosing: Option<Choosing>,
    /// Something that went wrong, until it is closed.
    pub notice: Option<String>,
    /// Something that went well, until it is closed.
    pub news: Option<String>,
    pub update: Update,
    /// The run is a single round, shown in the list instead of in the panel.
    pub trying: bool,
    /// How high the window has to be to show everything.
    pub height: f32,
    /// The same for the small panel during a run.
    pub panel_height: f32,
    hotkey_refused: bool,
    /// The list is shown, not the simple window.
    list: bool,
    /// The field that was typed in last.
    typing: Option<Id>,
    /// The step that is being edited.
    selected: u32,
    /// The numbers in the fields belong to this step.
    fields: Fields,
    history: History,
    naming: Option<setups::Naming>,
    /// They can be brought back until Clickwork closes.
    deleted: Vec<Named>,
    problems: Vec<(Option<u32>, Problem)>,
    /// How the last run went, until another setup is opened.
    result: Option<String>,
    /// The end and the number of presses that `result` is about.
    ended: (Option<End>, u64),
    /// The key of a trigger that is a mouse button now, or the other way around.
    spare: HashMap<(u32, Choosing), Input>,
    fonts: fonts::Extra,
}

impl View {
    pub fn new(settings: Settings) -> Self {
        let first = settings.setup.steps().next().map(|(step, _)| step.clone()).unwrap_or_default();
        Self {
            fields: Fields::new(&settings, &first),
            selected: first.id,
            history: History::new(settings.setup.clone()),
            list: settings.setup.simple().is_none(),
            typing: None,
            settings,
            status: Status::default(),
            choosing: None,
            notice: None,
            news: None,
            update: Update::None,
            naming: None,
            deleted: vec![],
            trying: false,
            height: 0.0,
            panel_height: 0.0,
            hotkey_refused: false,
            problems: vec![],
            result: None,
            ended: (None, 0),
            spare: HashMap::new(),
            fonts: fonts::Extra::default(),
        }
    }

    /// The setup, if nothing keeps it from running.
    pub fn ready(&self) -> Option<&Setup> {
        let setup = &self.settings.setup;
        let gone = setup.steps().any(|(step, _)| spot_is_gone(step));
        (!gone && setup.problems(self.settings.hotkey).is_empty()).then_some(setup)
    }

    /// How wide the window has to be.
    pub fn width(&self) -> f32 {
        if self.list { LIST_WIDTH } else { WIDTH }
    }

    /// Returns whether the key can be used.
    pub fn choose_hotkey(&mut self, key: crate::model::Key) -> bool {
        self.hotkey_refused = !fits_hotkey(key);
        if !self.hotkey_refused {
            self.settings.hotkey = key;
        }
        !self.hotkey_refused
    }

    /// The user pressed the key they were asked for.
    pub fn choose_key(&mut self, what: Choosing, combo: Combo) {
        let Some(step) = self.settings.setup.step_mut(self.selected) else { return };
        match what {
            Choosing::Key => step.combo = combo,
            Choosing::BeginTrigger => step.begin_on.input = Some(Input::Key(combo.key)),
            Choosing::EndTrigger => step.end_on.input = Some(Input::Key(combo.key)),
            Choosing::Hotkey | Choosing::Spot => {}
        }
    }

    pub fn choose_spot(&mut self, spot: (i32, i32)) {
        if let Some(step) = self.settings.setup.step_mut(self.selected) {
            step.spot = Some(spot);
        }
        self.refresh_fields();
    }

    /// Adds something that went wrong to what is there already.
    pub fn warn(&mut self, text: String) {
        match &mut self.notice {
            Some(notice) if !notice.contains(&text) => *notice = format!("{notice}\n{text}"),
            Some(_) => {}
            None => self.notice = Some(text),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Vec<Act> {
        let mut acts = vec![];
        self.cover_names(ui);
        // The words are about the setup that ran, not about how it is changed afterwards.
        let ended = (self.status.end, self.status.progress.total);
        if self.ended != ended {
            self.ended = ended;
            self.result = self.status.end.map(|end| self.result(end));
        }
        let area = ui.max_rect();
        if self.status.state != State::Idle && !self.trying {
            ui.painter().rect_filled(area, 0, theme::RUNNING);
            let output = Frame::new().inner_margin(Margin::same(PANEL_MARGIN)).show(ui, |ui| {
                self.show_running(ui, &mut acts);
            });
            self.panel_height = output.response.rect.height();
            return acts;
        }
        self.use_shortcuts(ui);
        let first = self.settings.setup.steps().next().map(|(step, _)| step.id);
        if self.settings.setup.step(self.selected).is_none()
            && let Some(first) = first
        {
            self.select(first, &mut acts);
        }
        // Not halfway through typing: the "1" of "15 rounds" would close the list.
        let is_typing =
            ui.memory(|memory| memory.focused()).is_some_and(|id| self.typing == Some(id));
        self.list = self.settings.setup.simple().is_none() || self.list && is_typing;
        self.problems = self.settings.setup.problems(self.settings.hotkey);
        let fields = self.fields.clone();
        ui.painter().rect_filled(area, 0, theme::palette(ui).back);
        let output = ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            Frame::new().inner_margin(Margin::same(MARGIN)).show(ui, |ui| {
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    self.show_notice(ui);
                    ui.add_enabled_ui(!self.trying, |ui| self.show_update(ui, &mut acts));
                    ui.add_enabled_ui(!self.trying, |ui| self.show_header(ui, &mut acts));
                    ui.add_space(GAP);
                    if self.list {
                        self.show_list_and_editor(ui, &mut acts);
                    } else {
                        self.show_simple(ui, &mut acts);
                    }
                });
            });
        });
        self.height = output.content_size.y;
        // What is typed in one field is undone in one go.
        let typed = fields != self.fields;
        let field = ui.memory(|memory| memory.focused()).filter(|_| typed);
        self.typing = field.or(self.typing);
        // The fields of all steps are the same ones.
        let field = field.map(|id| id.with(self.selected).value());
        self.history.note(&self.settings.setup, field);
        if self.choosing.is_some_and(|what| !self.can_choose(what)) {
            acts.push(Act::CancelChoosing);
        }
        acts
    }

    /// Finds fonts for what people named, and for the keys of their keyboard.
    fn cover_names(&mut self, ui: &Ui) {
        let names = self.settings.library.setups.iter().map(|named| named.name.as_str());
        let naming = self.naming.as_ref().map(|naming| naming.text.as_str());
        let messages = [self.notice.as_deref(), self.news.as_deref(), naming];
        self.fonts.cover(ui.ctx(), names.chain(messages.into_iter().flatten()));
        let keys: Vec<_> =
            self.settings.setup.steps().map(|(step, _)| combo_name(&step.combo)).collect();
        self.fonts.cover(ui.ctx(), keys.iter().map(String::as_str));
    }

    /// One step: everything about it below each other.
    fn show_simple(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        self.show_editor(ui, acts);
        ui.add_space(GAP);
        self.show_start(ui, acts);
        ui.add_space(GAP);
        self.show_options(ui, acts);
        ui.add_space(GAP);
        self.show_add_step(ui, acts);
    }

    /// The list on the left, and the selected step on the right.
    fn show_list_and_editor(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = LIST_WIDTH - 2.0 * COLUMN - 2.0 * f32::from(MARGIN);
            for right in [false, true] {
                let layout = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(vec2(COLUMN, 0.0), layout, |ui| {
                    ui.set_width(COLUMN);
                    ui.spacing_mut().item_spacing.x = GAP;
                    if right {
                        ui.add_enabled_ui(!self.trying, |ui| self.show_editor(ui, acts));
                    } else {
                        self.show_list(ui, acts);
                    }
                });
            }
        });
    }

    /// Whether the button for it is still there.
    fn can_choose(&self, what: Choosing) -> bool {
        let Some(step) = self.settings.setup.step(self.selected) else {
            return what == Choosing::Hotkey;
        };
        let beside = self.settings.setup.is_beside(step.id);
        let is_key = |trigger: &Trigger| {
            step.triggers(beside).into_iter().any(|used| std::ptr::eq(used, trigger))
                && matches!(trigger.source, Source::Me | Source::Sequence)
                && !matches!(trigger.input, Some(Input::Button(_)))
        };
        match what {
            Choosing::Hotkey => true,
            Choosing::Key => step.kind == Kind::Key,
            Choosing::Spot => step.kind == Kind::Mouse && step.fixed_spot,
            Choosing::BeginTrigger => is_key(&step.begin_on),
            Choosing::EndTrigger => is_key(&step.end_on),
        }
    }

    fn select(&mut self, id: u32, acts: &mut Vec<Act>) {
        if id != self.selected && self.choosing.is_some() {
            acts.push(Act::CancelChoosing);
        }
        self.selected = id;
        self.refresh_fields();
    }

    /// Shows the numbers of the setup again.
    fn refresh_fields(&mut self) {
        let step = self.settings.setup.step(self.selected).cloned().unwrap_or_default();
        self.fields = Fields::new(&self.settings, &step);
    }

    fn use_shortcuts(&mut self, ui: &Ui) {
        if self.trying || self.choosing.is_some() || self.naming.is_some() {
            return;
        }
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        // The one with Shift first, as the other one would match it as well.
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.go_to(History::redo);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.go_to(History::undo);
        } else if pressed(Modifiers::COMMAND, Key::S) {
            self.save();
        }
    }

    fn go_to(&mut self, version: impl FnOnce(&mut History) -> Option<Setup>) {
        if let Some(setup) = version(&mut self.history) {
            self.settings.setup = setup;
            self.refresh_fields();
        }
    }

    /// Whether something is wrong with the selected step, or with the run if `step` is false.
    fn has(&self, step: bool, problem: Problem) -> bool {
        self.problems.contains(&(step.then_some(self.selected), problem))
    }

    fn hotkey(&self) -> String {
        key_name(self.settings.hotkey)
    }
}

const GAP: f32 = 8.0;

fn spot_is_gone(step: &Step) -> bool {
    step.place().is_some_and(|spot| !on_screen(spot))
}

/// What a step does, in a few words.
fn title(step: &Step) -> String {
    use crate::model::{Action, Button};
    let button = match step.button {
        Button::Left => "Left",
        Button::Middle => "Middle",
        Button::Right => "Right",
        Button::Back => "Back",
        Button::Forward => "Forward",
    };
    let hold = step.action == Action::Hold;
    match step.kind {
        Kind::Mouse if hold => format!("Hold {} button", button.to_lowercase()),
        Kind::Mouse => match step.clicks {
            2 => format!("{button} double click"),
            3 => format!("{button} triple click"),
            _ => format!("{button} click"),
        },
        Kind::Key if hold => format!("Hold {}", combo_name(&step.combo)),
        Kind::Key => format!("Press {}", combo_name(&step.combo)),
        Kind::Wait => "Wait".into(),
        Kind::Group => "Group".into(),
    }
}

fn combo_name(combo: &Combo) -> String {
    combo.keys().into_iter().map(key_name).collect::<Vec<_>>().join(" + ")
}

fn input_name(input: Input) -> String {
    use crate::model::Button;
    match input {
        Input::Key(key) => key_name(key),
        Input::Button(Button::Left) => "left button".into(),
        Input::Button(Button::Middle) => "middle button".into(),
        Input::Button(Button::Right) => "right button".into(),
        Input::Button(Button::Back) => "back button".into(),
        Input::Button(Button::Forward) => "forward button".into(),
    }
}
