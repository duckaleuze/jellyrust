//! Colors, text sizes and egui style.

use eframe::egui::{self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Stroke, TextStyle, Visuals, vec2};

pub const BG: Color32 = Color32::from_rgb(0x10, 0x11, 0x14);
pub const SURFACE: Color32 = Color32::from_rgb(0x1B, 0x1D, 0x22);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x28, 0x2B, 0x32);
pub const BORDER: Color32 = Color32::from_rgb(0x2E, 0x31, 0x39);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEE);
pub const MUTED: Color32 = Color32::from_rgb(0xA0, 0xA3, 0xAD);
pub const ACCENT: Color32 = Color32::from_rgb(0xE8, 0x6A, 0x33);
/// Text on top of `ACCENT`.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x1A, 0x0C, 0x05);
pub const ERROR: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x80);
pub const WARNING: Color32 = Color32::from_rgb(0xF2, 0xC1, 0x4E);

pub const RADIUS: u8 = 8;
pub const MARGIN: f32 = 28.0;

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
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
        let mut v = Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.extreme_bg_color = SURFACE;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.5, ACCENT);
        v.hyperlink_color = ACCENT;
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
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.inactive.weak_bg_fill = SURFACE;
        v.widgets.inactive.bg_fill = SURFACE;
        v.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
        v.widgets.hovered.bg_fill = SURFACE_HOVER;
        v.widgets.active.weak_bg_fill = BORDER;
        v.widgets.active.bg_fill = BORDER;
        v.widgets.open.weak_bg_fill = SURFACE_HOVER;
        v.widgets.open.bg_fill = SURFACE_HOVER;
        style.visuals = v;
    });
}

/// A play triangle on a rounded tile, drawn in code to avoid shipping a file.
pub fn icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0; SIZE * SIZE * 4];
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % SIZE) as f32 + 0.5, (i / SIZE) as f32 + 0.5);
        // Distance outside a 64px square with 14px corners.
        let (dx, dy) = ((x - 32.0).abs() - 18.0, (y - 32.0).abs() - 18.0);
        let corner = dx.max(0.0).hypot(dy.max(0.0)) - 14.0;
        let alpha = (0.5 - corner).clamp(0.0, 1.0);
        let in_triangle = x > 24.0 && (y - 32.0).abs() < (46.0 - x) * 0.62;
        let color = if in_triangle { ON_ACCENT } else { ACCENT };
        *pixel = [color.r(), color.g(), color.b(), (alpha * 255.0) as u8];
    }
    egui::IconData { rgba, width: SIZE as u32, height: SIZE as u32 }
}
