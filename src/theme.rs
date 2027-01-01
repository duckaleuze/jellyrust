//! Colors, text sizes and egui style.

use crate::presets::{PRESETS, Preset};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Stroke, SystemTheme, TextStyle, ViewportCommand,
    Visuals, vec2,
};
use std::cell::Cell;

/// Text and icons drawn over video and pictures, whatever the theme.
pub const ON_DARK: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEE);
pub const ON_DARK_MUTED: Color32 = Color32::from_rgb(0xA0, 0xA3, 0xAD);

/// The colors of the current theme.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// Text on top of `accent`.
    pub on_accent: Color32,
    /// The accent color where the background is always dark.
    pub accent_on_dark: Color32,
    pub error: Color32,
    pub warning: Color32,
}

fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// WCAG contrast between two colors, from 1 to 21.
fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color: Color32| {
        let [r, g, b, _] = egui::Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (luminance(a), luminance(b));
    (a / b).max(b / a)
}

/// Moves `color` towards `text` until it stands out enough from `bg`.
fn legible(color: Color32, text: Color32, bg: Color32, least: f32) -> Color32 {
    let steps = (0..=8_u8).map(|i| color.lerp_to_gamma(text, f32::from(i) / 8.0));
    steps.into_iter().find(|step| contrast(*step, bg) >= least).unwrap_or(text)
}

impl Palette {
    fn new(preset: &Preset) -> Self {
        let (bg, text, accent) = (rgb(preset.bg), rgb(preset.text), rgb(preset.accent));
        let mix = |amount| bg.lerp_to_gamma(text, amount);
        let (ink, paper) = (rgb(0x1A0C05), Color32::WHITE);
        Self {
            dark: preset.dark,
            bg,
            surface: mix(0.055),
            surface_hover: mix(0.11),
            border: mix(0.14),
            text,
            muted: legible(mix(0.66), text, bg, 4.5),
            accent,
            on_accent: if contrast(accent, ink) > contrast(accent, paper) { ink } else { paper },
            accent_on_dark: legible(accent, Color32::WHITE, Color32::from_gray(0x20), 4.0),
            error: legible(rgb(preset.red), text, bg, 4.5),
            warning: legible(rgb(preset.yellow), text, bg, 3.0),
        }
    }
}

thread_local! {
    // Only the UI thread draws.
    static CURRENT: Cell<Palette> = Cell::new(Palette::new(&PRESETS[0]));
}

pub fn get() -> Palette {
    CURRENT.get()
}

/// The theme with this ID, or the default one.
pub fn find(id: &str) -> &'static Preset {
    PRESETS.iter().find(|preset| preset.id == id).unwrap_or(&PRESETS[0])
}

pub const RADIUS: u8 = 8;
pub const MARGIN: f32 = 28.0;

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Switches to the theme with this ID.
pub fn apply(ctx: &egui::Context, id: &str) {
    let c = Palette::new(find(id));
    CURRENT.set(c);
    ctx.set_theme(if c.dark { egui::Theme::Dark } else { egui::Theme::Light });
    // The title bar, where the system lets programs choose.
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(if c.dark { SystemTheme::Dark } else { SystemTheme::Light }));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, font(12.0)),
            (TextStyle::Body, font(15.0)),
            (TextStyle::Button, font(15.0)),
            (TextStyle::Heading, font(21.0)),
            (TextStyle::Monospace, FontId::monospace(14.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 8.0);
        style.spacing.interact_size.y = 34.0;
        style.interaction.selectable_labels = false;
        style.animation_time = 0.12;

        let radius = CornerRadius::same(RADIUS);
        let mut v = if c.dark { Visuals::dark() } else { Visuals::light() };
        v.override_text_color = Some(c.text);
        v.panel_fill = c.bg;
        v.window_fill = c.surface;
        v.window_stroke = Stroke::new(1.0, c.border);
        v.extreme_bg_color = c.surface;
        v.selection.bg_fill = c.accent.gamma_multiply(if c.dark { 0.45 } else { 0.28 });
        v.selection.stroke = Stroke::new(1.5, c.accent);
        v.hyperlink_color = c.accent;
        v.menu_corner_radius = radius;
        v.window_corner_radius = radius;
        v.interact_cursor = Some(CursorIcon::PointingHand);
        for widget in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            widget.corner_radius = radius;
            widget.expansion = 0.0;
            widget.bg_stroke = Stroke::NONE;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.border);
        v.widgets.inactive.weak_bg_fill = c.surface;
        v.widgets.inactive.bg_fill = c.surface;
        v.widgets.hovered.weak_bg_fill = c.surface_hover;
        v.widgets.hovered.bg_fill = c.surface_hover;
        v.widgets.active.weak_bg_fill = c.border;
        v.widgets.active.bg_fill = c.border;
        v.widgets.open.weak_bg_fill = c.surface_hover;
        v.widgets.open.bg_fill = c.surface_hover;
        style.visuals = v;
    });
}

/// A small sample of a theme: its background and accent color.
pub fn swatch(painter: &egui::Painter, rect: egui::Rect, preset: &Preset) {
    let radius = rect.width() / 2.0;
    painter.circle(rect.center(), radius, rgb(preset.bg), Stroke::new(1.0, get().muted.gamma_multiply(0.6)));
    painter.circle_filled(rect.center(), radius * 0.45, rgb(preset.accent));
}

/// The window icon, made from `assets/jellyrust.svg`.
pub fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_are_readable() {
        for (i, preset) in PRESETS.iter().enumerate() {
            let c = Palette::new(preset);
            let name = preset.name;
            assert!(PRESETS[..i].iter().all(|other| other.id != preset.id), "{name}: duplicate ID");
            assert_eq!(contrast(c.bg, Color32::BLACK) < contrast(c.bg, Color32::WHITE), preset.dark, "{name}");
            assert!(contrast(c.text, c.bg) >= 4.0, "{name}: text");
            assert!(contrast(c.muted, c.bg) >= 4.0, "{name}: muted");
            assert!(contrast(c.on_accent, c.accent) >= 3.0, "{name}: on accent");
        }
        assert_eq!(find("no such theme").id, "dark");
    }

    #[test]
    fn icon_loads() {
        assert_eq!(super::icon().width, 128);
    }
}
