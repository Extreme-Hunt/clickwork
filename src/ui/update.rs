//! What there is to say about a new version.

use super::{
    Act, View,
    theme::{bold, palette},
    widgets::button,
};
use crate::update::Release;
use eframe::egui::{Frame, Margin, RichText, ScrollArea, Ui};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    #[default]
    None,
    /// The user asked for it.
    Checking,
    Found(Release),
    /// How much of it is there, from 0 to 1.
    Loading(Release, f32),
    /// Until the download notices.
    Cancelling(Release),
    /// It only has to be started.
    Ready(Release),
}

impl View {
    /// Whether nothing would be lost by closing now.
    pub fn can_close(&self) -> bool {
        self.choosing.is_none() && self.naming.is_none() && self.deleted.is_empty()
    }

    pub(super) fn show_update(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let update = self.update.clone();
        let (title, notes) = match &update {
            Update::None => return,
            Update::Checking => {
                ui.label("Looking for a new version…");
                return;
            }
            Update::Found(new) => (format!("Clickwork {} is available", new.version), &new.notes),
            Update::Loading(new, part) => {
                let percent = (part * 100.0) as u32;
                (format!("Getting Clickwork {}: {percent} %", new.version), &new.notes)
            }
            Update::Cancelling(new) => ("Cancelling…".into(), &new.notes),
            Update::Ready(new) => (format!("Clickwork {} is ready", new.version), &new.notes),
        };
        Frame::new().fill(palette(ui).track).corner_radius(10).inner_margin(Margin::same(12)).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).font(bold(18.0)));
                if !notes.trim().is_empty() {
                    ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(notes.trim());
                    });
                }
                ui.horizontal(|ui| match &update {
                    Update::Found(_) => {
                        if button(ui, "Update and restart").clicked() {
                            acts.push(Act::GetUpdate);
                        }
                        if button(ui, "Later").clicked() {
                            self.update = Update::None;
                        }
                    }
                    Update::Loading(..) => {
                        if button(ui, "Cancel").clicked() {
                            acts.push(Act::CancelUpdate);
                        }
                    }
                    Update::Ready(_) => {
                        if button(ui, "Restart now").clicked() {
                            acts.push(Act::Restart);
                        }
                    }
                    Update::None | Update::Checking | Update::Cancelling(_) => {}
                });
            },
        );
    }
}
