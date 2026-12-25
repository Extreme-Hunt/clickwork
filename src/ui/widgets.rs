//! Controls that look like keys, and the rows they are in.

use super::theme::{self, INK, ON_ACTION, bold, focus_ring, key_cap, palette};
use eframe::egui::{
    Align, Align2, Atom, Button, Color32, ComboBox, FontFamily, FontId, Id, IdSalt, Layout, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, TextEdit, TextWrapMode, Ui, UiBuilder,
    Vec2, ViewportCommand, WidgetInfo, accesskit::Role, containers::menu::MenuButton, pos2, vec2,
};

pub const ROW: f32 = 36.0;
const LABEL: f32 = 78.0;

/// A label with its controls beside it. The controls of all rows start at the same place.
pub fn row<T>(ui: &mut Ui, label: &str, controls: impl FnOnce(&mut Ui) -> T) -> T {
    wide_row(ui, label, LABEL, controls)
}

pub fn wide_row<T>(ui: &mut Ui, label: &str, width: f32, controls: impl FnOnce(&mut Ui) -> T) -> T {
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
        let layout = Layout::left_to_right(Align::Center);
        ui.new_child(UiBuilder::new().max_rect(area).layout(layout)).label(label);
        controls(ui)
    })
    .inner
}

/// What is wrong with the row above.
pub fn problem(ui: &mut Ui, text: &str) {
    ui.horizontal_top(|ui| {
        ui.add_space(LABEL + ui.spacing().item_spacing.x);
        ui.vertical(|ui| ui.label(RichText::new(text).color(palette(ui).error)));
    });
}

/// Options beside each other, one of which is chosen. `group` is what a screen reader says before each.
pub fn choices<T: PartialEq + Copy>(
    ui: &mut Ui,
    group: &str,
    current: &mut T,
    options: &[(T, &str)],
) {
    let colors = palette(ui);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    ui.painter().rect_filled(area, 9, colors.track);
    // All the same width, unless one of them needs more.
    let even = area.width() / options.len() as f32;
    let needs = options.iter().map(|(_, name)| {
        ui.painter().layout_no_wrap((*name).into(), bold(16.0), colors.text).size().x + 16.0
    });
    let needs: Vec<f32> = needs.collect();
    let spare = (area.width() - needs.iter().sum::<f32>()) / options.len() as f32;
    let uneven = needs.iter().any(|need| *need > even) && spare > 0.0;
    let mut left = area.left();
    for ((value, name), need) in options.iter().zip(needs) {
        let width = if uneven { need + spare } else { even };
        let cell = Rect::from_min_size(pos2(left, area.top()), vec2(width, ROW)).shrink(3.0);
        let response = ui.interact(cell, ui.scope_id().with(name), Sense::click());
        left += width;
        let selected = *current == *value;
        response.widget_info(|| {
            WidgetInfo::selected(Role::RadioButton, true, selected, format!("{group}: {name}"))
        });
        if response.clicked() {
            *current = *value;
        }
        let ink = if selected {
            theme::chosen(ui, cell, 7);
            colors.text
        } else {
            if response.hovered() {
                ui.painter().rect_filled(cell, 7, colors.control);
            }
            colors.text
        };
        let family = if selected { theme::strong() } else { FontFamily::Proportional };
        fit_line(ui, cell.shrink2(vec2(2.0, 0.0)), name, FontId::new(16.0, family), ink);
        if response.has_focus() {
            focus_ring(ui, cell, colors.accent, 7);
        }
    }
}

/// One option in a list below each other.
pub fn option(ui: &mut Ui, name: &str, selected: bool) -> Response {
    let colors = palette(ui);
    let (area, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW + 4.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
    if selected {
        theme::chosen(ui, area, 8);
    } else {
        let face = if response.hovered() { colors.track } else { colors.control };
        let line = Stroke::new(1.5, colors.line);
        ui.painter().rect(area, 8, face, line, StrokeKind::Inside);
    }
    let font = if selected { bold(16.0) } else { FontId::proportional(16.0) };
    let place = pos2(area.left() + 12.0, area.center().y);
    ui.painter().text(place, Align2::LEFT_CENTER, name, font, colors.text);
    if response.has_focus() {
        focus_ring(ui, area, colors.accent, 8);
    }
    response
}

/// A field for a number. `name` is what a screen reader says.
pub fn number(ui: &mut Ui, text: &mut String, name: &str, width: f32, wrong: bool) {
    let colors = palette(ui);
    let field = TextEdit::singleline(text)
        .margin(vec2(10.0, 8.0))
        .id(Id::unique(name))
        .align(Align2::LEFT_CENTER)
        .min_size(vec2(width, ROW));
    let response = ui.add_sized([width, ROW], field);
    // Its value is announced by the field itself. This adds what it is for.
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name));
    if wrong {
        let edge = Stroke::new(2.0, colors.error);
        ui.painter().rect_stroke(response.rect, 8, edge, StrokeKind::Inside);
    }
    if response.has_focus() {
        focus_ring(ui, response.rect, colors.accent, 8);
    }
    response.context_menu(|ui| {
        for (name, command) in [
            ("Cut", ViewportCommand::RequestCut),
            ("Copy", ViewportCommand::RequestCopy),
            ("Paste", ViewportCommand::RequestPaste),
        ] {
            if ui.button(name).clicked() {
                // Only the field with the keyboard focus takes part.
                response.request_focus();
                ui.ctx().send_viewport_cmd(command);
                ui.close();
            }
        }
    });
}

/// A plain button.
pub fn button(ui: &mut Ui, name: &str) -> Response {
    let colors = palette(ui);
    let response = ui.add(
        Button::new(name)
            .fill(colors.control)
            .min_size(vec2(0.0, ROW))
            .wrap_mode(TextWrapMode::Extend),
    );
    if response.has_focus() {
        focus_ring(ui, response.rect, colors.accent, 8);
    }
    response
}

/// Left and right of the text in a menu.
pub const ENTRY_MARGIN: f32 = 12.0;

/// A plain button that opens a list of things to choose from.
pub fn menu(ui: &mut Ui, name: &str, entries: impl FnOnce(&mut Ui)) -> Response {
    let colors = palette(ui);
    // Room for the arrow, which tells it from a button that does something at once.
    let arrow = Atom::custom(IdSalt::new("arrow"), vec2(10.0, 6.0));
    let face = Button::new((name, arrow))
        .fill(colors.control)
        .min_size(vec2(0.0, ROW))
        .wrap_mode(TextWrapMode::Extend);
    let (response, _) = MenuButton::from_button(face).ui(ui, |ui| {
        ui.spacing_mut().button_padding = vec2(ENTRY_MARGIN, 6.0);
        entries(ui);
    });
    let color = if ui.is_enabled() { colors.text } else { colors.line };
    let middle = pos2(response.rect.right() - 14.0, response.rect.center().y);
    let corner = |x: f32, y: f32| middle + vec2(x, y);
    let arrow = vec![corner(-4.5, -2.5), corner(4.5, -2.5), corner(0.0, 3.0)];
    ui.painter().add(Shape::convex_polygon(arrow, color, Stroke::NONE));
    if response.has_focus() {
        focus_ring(ui, response.rect, colors.accent, 8);
    }
    response
}

/// Shows what is chosen, and opens a list to choose another. `name` is what a screen reader says.
pub fn pick<T: PartialEq + Copy>(
    ui: &mut Ui,
    name: &str,
    chosen: &mut T,
    all: &[(T, String)],
    otherwise: &str,
) {
    ui.spacing_mut().interact_size.y = ROW;
    let text = all.iter().find(|(of, _)| of == chosen).map_or(otherwise, |(_, text)| text);
    let list = ComboBox::from_id_salt(name).width(ui.available_width()).height(400.0);
    let list = list.selected_text(text).show_ui(ui, |ui| {
        for (value, text) in all {
            if ui.selectable_label(value == chosen, text).clicked() {
                *chosen = *value;
                ui.close();
            }
        }
    });
    let id = list.response.id;
    ui.ctx().accesskit_node_builder(id, |node| node.set_label(name));
    // When the keyboard closes the list, the focus goes back to where it was.
    let is_open = list.inner.is_some();
    let clicked = ui.input(|input| input.pointer.any_released());
    let was_open = ui.data_mut(|data| {
        let last: &mut bool = data.get_temp_mut_or_default(id.with("open by keyboard"));
        std::mem::replace(last, is_open && !clicked)
    });
    if was_open && !is_open && !clicked {
        list.response.request_focus();
    }
    if list.response.has_focus() {
        focus_ring(ui, list.response.rect, palette(ui).accent, 8);
    }
}

/// One of the things in a menu. Closes the menu, also when it is chosen without the mouse.
pub fn entry(ui: &mut Ui, name: impl Into<String>) -> bool {
    let chosen = ui.button(name.into()).clicked();
    if chosen {
        ui.close();
    }
    chosen
}

/// A key to click on, to choose another one. `label` is what a screen reader says.
pub fn key_button(ui: &mut Ui, size: Vec2, name: &str, label: &str, listening: bool) -> Response {
    let colors = palette(ui);
    let large = size.y > 80.0;
    let radius = if large { 16 } else { 8 };
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let (face, edge, ink) = if listening {
        (colors.action, colors.accent, ON_ACTION)
    } else if response.hovered() {
        (colors.track, colors.cap_line, colors.text)
    } else {
        (colors.control, colors.cap_line, colors.text)
    };
    let height = if large { 9.0 } else { 3.5 };
    key_cap(ui, area, face, edge, height, radius);
    fit_text(
        ui,
        area.translate(vec2(0.0, -height / 2.0)),
        name,
        if large { 40.0 } else { 16.0 },
        ink,
    );
    if response.has_focus() {
        focus_ring(ui, area, colors.accent, radius);
    }
    response
}

/// Centers bold text on a key, and makes it smaller if it doesn't fit.
pub fn fit_text(ui: &Ui, area: Rect, text: &str, size: f32, color: Color32) {
    fit_line(ui, area.shrink2(vec2(8.0, 0.0)), text, bold(size), color);
}

fn fit_line(ui: &Ui, area: Rect, text: &str, font: FontId, color: Color32) {
    let layout = |size| {
        let font = FontId::new(size, font.family.clone());
        ui.painter().layout_no_wrap(text.into(), font, color)
    };
    let mut galley = layout(font.size);
    if galley.size().x > area.width() {
        galley = layout((font.size * area.width() / galley.size().x).max(9.0));
    }
    ui.painter().galley(area.center() - galley.size() / 2.0, galley, color);
}

/// A white button on the running color.
pub fn light_button(ui: &mut Ui, name: &str, height: f32) -> Response {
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
