//! The row at the top: which setup is open, and what can be done with it.

use super::{
    Act, Update, View,
    theme::{focus_ring, palette},
    widgets::{ENTRY_MARGIN, ROW, button, entry, menu, wide_row},
};
use crate::{
    edit::History,
    library::{LONGEST_NAME, Named, clean},
    model::Setup,
};
use eframe::egui::{
    Align, Button, Color32, Id, Key, Layout, RichText, ScrollArea, TextEdit, TextStyle, Ui, vec2,
};

/// The user is typing a name.
pub(super) struct Naming {
    pub(super) text: String,
    /// A new name for the open setup, instead of saving it as another one.
    rename: bool,
    /// The field still has to get the keyboard focus.
    fresh: bool,
}

impl View {
    pub(super) fn show_header(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        if self.naming.is_some() {
            self.show_naming(ui);
            return;
        }
        ui.horizontal(|ui| {
            self.show_setup_menu(ui, acts);
            let changed = self.settings.library.is_changed(&self.settings.setup);
            // Nothing is lost either way, so without a name there is nothing to say.
            if changed && self.settings.library.open.is_some() {
                ui.label(RichText::new("Changed").color(palette(ui).quiet));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.show_more_menu(ui, acts);
                if ui.add_enabled_ui(changed, |ui| button(ui, "Save")).inner.clicked() {
                    self.save();
                }
                // The simple window has no room for them, and has them in the menu.
                if self.list {
                    let can = self.history.can_redo();
                    if ui.add_enabled_ui(can, |ui| button(ui, "Redo")).inner.clicked() {
                        self.go_to(History::redo);
                    }
                    let can = self.history.can_undo();
                    if ui.add_enabled_ui(can, |ui| button(ui, "Undo")).inner.clicked() {
                        self.go_to(History::undo);
                    }
                }
            });
        });
    }

    fn show_setup_menu(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let library = &self.settings.library;
        let name = library.current().map(|named| named.name.clone());
        // The simple window has less room beside the buttons.
        let room = if self.list { 300.0 } else { 160.0 };
        let shown = name
            .as_deref()
            .map_or("Unnamed setup".into(), |name| fitting(ui, &format!("Setup: {name}"), room));
        // Behind the names in the menu, so that nothing changes while it is drawn.
        let mut open = None;
        let entries: Vec<(usize, String, bool)> = library
            .setups
            .iter()
            .enumerate()
            .map(|(i, named)| {
                let is_open = library.open == Some(i);
                let changed = if is_open {
                    library.is_changed(&self.settings.setup)
                } else {
                    named.draft.is_some()
                };
                let end = if changed { ", changed" } else { "" };
                (i, short(&named.name, 40) + end, is_open)
            })
            .collect();
        menu(ui, &shown, |ui| {
            if !entries.is_empty() {
                ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for (i, name, is_open) in &entries {
                        if ui.add(Button::selectable(*is_open, name)).clicked() {
                            open = Some(*i);
                            ui.close();
                        }
                    }
                });
                ui.separator();
            }
            if entry(ui, "New") {
                self.change_setup(acts, |view| {
                    view.settings.library.open_new(&mut view.settings.setup);
                });
            }
            if entry(ui, "Save as…") {
                self.ask_name(false);
            }
            if name.is_some() {
                if entry(ui, "Rename…") {
                    self.ask_name(true);
                }
                if entry(ui, "Duplicate") {
                    self.settings.library.duplicate(&self.settings.setup);
                }
                let changed = self.settings.library.is_changed(&self.settings.setup);
                if changed && entry(ui, "Go back to how it was saved") {
                    // This one can be undone, as it is the same setup.
                    self.settings.library.revert(&mut self.settings.setup);
                    self.refresh_fields();
                }
                if entry(ui, "Delete") {
                    self.change_setup(acts, |view| {
                        let deleted = view.settings.library.delete(&mut view.settings.setup);
                        view.deleted.extend(deleted);
                    });
                }
            }
            if let Some(last) = self.deleted.last()
                && entry(ui, format!("Bring back “{}”", short(&last.name, 30)))
            {
                let last = self.deleted.pop();
                self.insert(last.into_iter().collect(), acts);
            }
        });
        if let Some(at) = open.filter(|at| self.settings.library.open != Some(*at)) {
            self.change_setup(acts, |view| {
                view.settings.library.open(at, &mut view.settings.setup);
            });
        }
    }

    fn show_more_menu(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        menu(ui, "More", |ui| {
            // The list has buttons for these.
            if !self.list {
                ui.add_enabled_ui(self.history.can_undo(), |ui| {
                    if entry(ui, "Undo (Ctrl+Z)") {
                        self.go_to(History::undo);
                    }
                });
                ui.add_enabled_ui(self.history.can_redo(), |ui| {
                    if entry(ui, "Redo (Ctrl+Y)") {
                        self.go_to(History::redo);
                    }
                });
                ui.separator();
            }
            for (name, act) in [
                ("Import…", Act::Import),
                ("Export this setup…", Act::Export { all: false }),
                ("Export all setups…", Act::Export { all: true }),
            ] {
                let can =
                    act != Act::Export { all: true } || !self.settings.library.setups.is_empty();
                if ui.add_enabled(can, Button::new(name)).clicked() {
                    ui.close();
                    acts.push(act);
                }
            }
            ui.separator();
            if crate::update::is_possible() {
                let can = matches!(self.update, Update::None | Update::Found(_));
                ui.add_enabled_ui(can, |ui| {
                    if entry(ui, "Check for updates") {
                        acts.push(Act::CheckForUpdate);
                    }
                });
                let daily = &mut self.settings.look_for_updates;
                ui.checkbox(daily, "Check once a day");
                ui.separator();
            }
            if entry(ui, "Open the log") {
                acts.push(Act::OpenLog);
            }
            let version = concat!("Clickwork ", env!("CARGO_PKG_VERSION"));
            ui.horizontal(|ui| {
                // Below the text of the entries.
                ui.add_space(ENTRY_MARGIN);
                ui.label(RichText::new(version).color(palette(ui).quiet));
            });
        });
    }

    fn show_naming(&mut self, ui: &mut Ui) {
        let Some(naming) = &mut self.naming else { return };
        let label = "Name of the setup";
        let name = clean(&naming.text);
        let taken = self.settings.library.is_taken(&name, naming.rename);
        let good = !taken && !naming.text.trim().is_empty();
        let (mut done, mut cancel) = (false, false);
        wide_row(ui, "Name", 44.0, |ui| {
            // What the two buttons after it need.
            let width = (ui.available_width() - 170.0).min(400.0);
            let field = TextEdit::singleline(&mut naming.text)
                .id(Id::unique(label))
                .char_limit(LONGEST_NAME)
                .margin(vec2(10.0, 8.0))
                .min_size(vec2(width, ROW));
            let response = ui.add_sized([width, ROW], field);
            ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(label));
            if std::mem::take(&mut naming.fresh) {
                response.request_focus();
            }
            if response.has_focus() {
                focus_ring(ui, response.rect, palette(ui).accent, 8);
            }
            if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                done |= good;
                if !good {
                    response.request_focus();
                }
            }
            cancel |= ui.input(|input| input.key_pressed(Key::Escape));
            let verb = if naming.rename { "Rename" } else { "Save" };
            done |= ui.add_enabled_ui(good, |ui| button(ui, verb)).inner.clicked();
            cancel |= button(ui, "Cancel").clicked();
        });
        if taken {
            let text = "There is already a setup with this name.";
            ui.label(RichText::new(text).color(palette(ui).error));
        }
        if done {
            if naming.rename {
                self.settings.library.rename(&name);
            } else {
                self.settings.library.save_as(&name, &self.settings.setup);
            }
        }
        if done || cancel {
            self.naming = None;
            // Not the name field anymore, which would keep the shortcuts off.
            ui.memory_mut(|memory| memory.surrender_focus(Id::unique(label)));
        }
    }

    /// Saves under the name that it has, or asks for one.
    pub(super) fn save(&mut self) {
        if !self.settings.library.save(&self.settings.setup) {
            self.ask_name(false);
        }
    }

    fn ask_name(&mut self, rename: bool) {
        let library = &self.settings.library;
        let text = match library.current() {
            Some(named) if rename => named.name.clone(),
            Some(named) => library.free_name(&named.name),
            None => String::new(),
        };
        self.naming = Some(Naming { text, rename, fresh: true });
    }

    /// For what puts another setup in the window.
    fn change_setup(&mut self, acts: &mut Vec<Act>, change: impl FnOnce(&mut Self)) {
        change(self);
        // The name was for the setup before.
        self.naming = None;
        self.result = None;
        self.spare.clear();
        if self.choosing.is_some() {
            acts.push(Act::CancelChoosing);
        }
        self.history = History::new(self.settings.setup.clone());
        self.selected =
            self.settings.setup.steps().next().map(|(step, _)| step.id).unwrap_or_default();
        (self.reveal, self.to_top) = (true, true);
        self.refresh_fields();
    }

    /// Adds setups from a file and opens the first one, or says why not.
    pub fn import(&mut self, setups: Vec<Named>, acts: &mut Vec<Act>) -> Result<(), String> {
        self.settings.library.check_room(&setups)?;
        self.insert(setups, acts);
        Ok(())
    }

    fn insert(&mut self, setups: Vec<Named>, acts: &mut Vec<Act>) {
        self.change_setup(acts, |view| {
            view.settings.library.insert(setups, &mut view.settings.setup);
        });
    }

    /// What goes into an exported file: everything as it looks when it is opened.
    pub fn exported(&self, all: bool) -> Vec<(String, Setup)> {
        let library = &self.settings.library;
        if all {
            let latest = |(i, named): (usize, &Named)| {
                let is_open = library.open == Some(i);
                let setup = if is_open { &self.settings.setup } else { named.latest() };
                (named.name.clone(), setup.clone())
            };
            return library.setups.iter().enumerate().map(latest).collect();
        }
        let name = library.current().map_or("Setup", |named| &named.name);
        vec![(name.into(), self.settings.setup.clone())]
    }
}

/// The name, or as much of it as is not wider than `room`.
fn fitting(ui: &Ui, name: &str, room: f32) -> String {
    let font = TextStyle::Button.resolve(ui.style());
    let width = |text: &str| {
        ui.painter().layout_no_wrap(text.into(), font.clone(), Color32::WHITE).size().x
    };
    let mut shown = name.to_owned();
    for length in (2..=name.chars().count()).rev() {
        if width(&shown) <= room {
            break;
        }
        shown = short(name, length - 1);
    }
    shown
}

fn short(name: &str, longest: usize) -> String {
    if name.chars().count() <= longest {
        return name.into();
    }
    let start: String = name.chars().take(longest - 1).collect();
    format!("{}…", start.trim_end())
}
