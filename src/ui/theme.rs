//! Colors, fonts and the shapes that make a control look like a key.

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Rect,
    Stroke, StrokeKind, TextStyle, Theme, Ui, Visuals, vec2,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub back: Color32,
    /// Behind a row of choices.
    pub track: Color32,
    pub control: Color32,
    pub line: Color32,
    pub cap_line: Color32,
    pub text: Color32,
    pub quiet: Color32,
    pub error: Color32,
    /// Start, and what is being pressed. Nothing else is filled with it, so that Start stands out.
    pub action: Color32,
    /// The action color for lines and text on the background.
    pub accent: Color32,
    /// Behind what is chosen, inside a line of the accent color.
    pub chosen: Color32,
}

pub const ON_ACTION: Color32 = Color32::WHITE;
pub const RUNNING: Color32 = Color32::from_rgb(0xB9, 0x3A, 0x08);
pub const INK: Color32 = Color32::from_rgb(0x17, 0x19, 0x1C);

pub const LIGHT: Palette = Palette {
    back: Color32::from_rgb(0xEC, 0xEE, 0xEA),
    track: Color32::from_rgb(0xD3, 0xD6, 0xD0),
    control: Color32::WHITE,
    line: Color32::from_rgb(0x74, 0x7A, 0x80),
    cap_line: Color32::from_rgb(0x4A, 0x4F, 0x55),
    text: INK,
    quiet: Color32::from_rgb(0x4A, 0x4F, 0x55),
    error: Color32::from_rgb(0xA3, 0x16, 0x0B),
    action: Color32::from_rgb(0x1F, 0x3F, 0xD6),
    accent: Color32::from_rgb(0x1F, 0x3F, 0xD6),
    chosen: Color32::from_rgb(0xE3, 0xE8, 0xFF),
};

pub const DARK: Palette = Palette {
    back: Color32::from_rgb(0x1E, 0x21, 0x24),
    track: Color32::from_rgb(0x2C, 0x30, 0x34),
    control: Color32::from_rgb(0x36, 0x3B, 0x40),
    line: Color32::from_rgb(0x8D, 0x94, 0x9B),
    cap_line: Color32::from_rgb(0xA3, 0xA9, 0xAF),
    text: Color32::from_rgb(0xF0, 0xF1, 0xEE),
    quiet: Color32::from_rgb(0xC3, 0xC8, 0xCC),
    error: Color32::from_rgb(0xFF, 0xA3, 0x94),
    action: Color32::from_rgb(0x3A, 0x57, 0xE0),
    accent: Color32::from_rgb(0xA9, 0xB8, 0xFF),
    chosen: Color32::from_rgb(0x2F, 0x39, 0x66),
};

pub fn palette(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, strong())
}

pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let files: [(_, &str, &'static [u8]); 2] = [
        (
            FontFamily::Proportional,
            "medium",
            include_bytes!("../../assets/fonts/Barlow-Medium.ttf"),
        ),
        (strong(), "bold", include_bytes!("../../assets/fonts/Barlow-Bold.ttf")),
    ];
    for (family, name, data) in files {
        fonts.font_data.insert(name.into(), FontData::from_static(data).into());
        let names = [name.to_owned()].into_iter().chain(fallback.iter().cloned()).collect();
        fonts.families.insert(family, names);
    }
    fonts
}

pub fn set_up(ctx: &Context) {
    ctx.set_fonts(fonts());
    for (theme, palette, visuals) in
        [(Theme::Light, LIGHT, Visuals::light()), (Theme::Dark, DARK, Visuals::dark())]
    {
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals;
            let v = &mut style.visuals;
            v.override_text_color = Some(palette.text);
            v.panel_fill = palette.back;
            v.text_edit_bg_color = Some(palette.control);
            v.selection.bg_fill = palette.accent.gamma_multiply(0.35);
            v.selection.stroke = Stroke::new(2.0, palette.accent);
            for widget in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                widget.corner_radius = CornerRadius::same(8);
                widget.bg_stroke = Stroke::new(1.5, palette.line);
                widget.expansion = 0.0;
            }
            // Lists to choose from look like the other buttons.
            v.widgets.inactive.weak_bg_fill = palette.control;
            v.widgets.hovered.weak_bg_fill = palette.track;
            v.widgets.active.weak_bg_fill = palette.track;
            // Always in sight, as a sign that there is more.
            style.spacing.scroll.dormant_handle_opacity = 0.6;
            style.spacing.item_spacing = vec2(8.0, 8.0);
            style.text_styles.insert(TextStyle::Body, FontId::proportional(16.0));
            style.text_styles.insert(TextStyle::Button, FontId::proportional(16.0));
        });
    }
}

/// A key seen from the front: a thick lower edge makes it stand up.
pub fn key_cap(ui: &Ui, area: Rect, face: Color32, edge: Color32, height: f32, radius: u8) {
    let painter = ui.painter();
    painter.rect_filled(area, radius, edge);
    let mut top = area.shrink(1.5);
    top.max.y -= height;
    painter.rect_filled(top, radius.saturating_sub(1), face);
}

/// Something that is chosen: a light face in a line of the accent color.
pub fn chosen(ui: &Ui, area: Rect, radius: u8) {
    let colors = palette(ui);
    let line = Stroke::new(2.0, colors.accent);
    ui.painter().rect(area, radius, colors.chosen, line, StrokeKind::Inside);
}

/// Shows which control has the keyboard focus, and brings it in sight when it gets it.
pub fn focus_ring(ui: &Ui, area: Rect, color: Color32, radius: u8) {
    let now = ui.memory(|memory| memory.focused());
    let before = ui.data_mut(|data| {
        let last: &mut Option<Id> = data.get_temp_mut_or_default(Id::unique("last focus"));
        std::mem::replace(last, now)
    });
    if before != now {
        ui.scroll_to_rect(area.expand(6.0), None);
    }
    ui.painter().rect_stroke(
        area.expand(3.0),
        radius + 3,
        Stroke::new(2.5, color),
        StrokeKind::Middle,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |color: Color32| {
            let part = |value: u8| {
                let value = f32::from(value) / 255.0;
                if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(color.r()) + 0.7152 * part(color.g()) + 0.0722 * part(color.b())
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_and_edges_stand_out() {
        for p in [LIGHT, DARK] {
            let text = [
                (p.text, p.back),
                (p.text, p.track),
                (p.text, p.control),
                (p.quiet, p.back),
                (p.quiet, p.control),
                (p.error, p.back),
                (p.accent, p.back),
                (p.accent, p.control),
                (ON_ACTION, p.action),
                (p.text, p.chosen),
                (p.error, p.chosen),
                (p.error, p.control),
                (ON_ACTION, RUNNING),
                (INK, Color32::WHITE),
            ];
            for (a, b) in text {
                assert!(contrast(a, b) >= 4.5, "{a:?} on {b:?}: {}", contrast(a, b));
            }
            for (a, b) in
                [(p.line, p.control), (p.line, p.back), (p.cap_line, p.back), (p.accent, p.track)]
            {
                assert!(contrast(a, b) >= 3.0, "{a:?} on {b:?}: {}", contrast(a, b));
            }
        }
    }
}
