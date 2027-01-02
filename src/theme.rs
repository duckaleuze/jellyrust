//! Colors, text sizes and egui style.

use crate::config::Config;
use crate::presets::{PRESETS, Preset};
use egui::{
    self, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, FontInsert, FontProvider,
    Margin, Shadow, Stroke, SystemTheme, TextStyle, ViewportCommand, Visuals, epaint::FontColorTransferFunction, vec2,
};
use egui_system_font_provider::SystemFontProvider;
use std::cell::Cell;
use std::sync::{Arc, OnceLock};

/// Text and icons drawn over video and pictures, whatever the theme.
pub const ON_DARK: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEE);

/// The colors of the current theme.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    /// Around the page: the sidebar.
    pub chrome: Color32,
    /// Slightly raised: cards, and where images go.
    pub surface: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    /// Thin lines between things, and stronger ones around them.
    pub line: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// Text on top of `accent`.
    pub on_accent: Color32,
    /// Headings and links: the accent color, easier to read.
    pub section: Color32,
    /// Behind what's selected or pointed at, on the page and in the sidebar.
    pub select: Color32,
    pub select_chrome: Color32,
    pub error: Color32,
    pub warning: Color32,
    square: bool,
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

/// "#e86a33"
pub fn parse_color(hex: &str) -> Option<Color32> {
    let digits = hex.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    u32::from_str_radix(digits, 16).ok().map(rgb)
}

pub fn color_to_hex(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

impl Palette {
    fn new(preset: &Preset, accent: Option<Color32>, square: bool) -> Self {
        let (bg, chrome, text) = (rgb(preset.bg), rgb(preset.chrome), rgb(preset.text));
        let accent = accent.unwrap_or(rgb(preset.accent));
        let mix = |amount| bg.lerp_to_gamma(text, amount);
        let (ink, paper) = (rgb(0x1A0C05), Color32::WHITE);
        let button = mix(0.08);
        let section = if preset.dark { text } else { Color32::BLACK };
        Self {
            dark: preset.dark,
            bg,
            chrome,
            surface: mix(0.05),
            button,
            button_hover: button.lerp_to_gamma(accent, 0.18),
            line: mix(0.10),
            border: mix(0.16),
            text,
            muted: legible(mix(0.58), text, bg, 4.5),
            accent,
            on_accent: if contrast(accent, ink) > contrast(accent, paper) { ink } else { paper },
            section: legible(accent.lerp_to_gamma(section, 0.25), text, bg, 4.0),
            select: bg.lerp_to_gamma(accent, if preset.dark { 0.24 } else { 0.17 }),
            select_chrome: chrome.lerp_to_gamma(accent, 0.20),
            error: legible(rgb(preset.red), text, bg, 4.5),
            warning: legible(rgb(preset.yellow), text, bg, 3.0),
            square,
        }
    }

    /// A corner radius, or none if corners are square.
    pub fn radius(&self, radius: f32) -> CornerRadius {
        CornerRadius::from(if self.square { 0.0 } else { radius })
    }
}

thread_local! {
    // Only the UI thread draws.
    static CURRENT: Cell<Palette> = Cell::new(Palette::new(&PRESETS[0], None, false));
    /// The one for the player, which is always dark.
    static PLAYER: Cell<Palette> = Cell::new(Palette::new(&PRESETS[0], None, false));
}

pub fn get() -> Palette {
    CURRENT.get()
}

/// The colors for everything on top of video.
pub fn player() -> Palette {
    PLAYER.get()
}

pub fn radius(radius: f32) -> CornerRadius {
    get().radius(radius)
}

/// The theme with this ID, or the default one.
pub fn find(id: &str) -> &'static Preset {
    PRESETS.iter().find(|preset| preset.id == id).unwrap_or(&PRESETS[0])
}

/// Between the edge of the page and what's on it.
pub const MARGIN: f32 = 20.0;

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Noto Sans, with the characters of European languages. `SystemFonts` finds the rest.
pub fn install_font(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let data = FontData::from_static(include_bytes!("../assets/fonts/NotoSans.ttf"));
    fonts.font_data.insert("Noto Sans".into(), Arc::new(data));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["Noto Sans".into()]);
    }
    ctx.set_fonts(fonts);
}

/// Switches to the theme, accent color and corners that the user chose.
pub fn apply(ctx: &egui::Context, config: &Config) {
    let preset = find(&config.theme);
    let accent = parse_color(&config.accent);
    let c = Palette::new(preset, accent, !config.rounded_corners);
    CURRENT.set(c);
    PLAYER.set(if c.dark {
        c
    } else {
        // Dark accent colors of light themes are hard to see there.
        let accent = legible(c.accent, Color32::WHITE, rgb(PRESETS[0].bg), 4.0);
        Palette::new(&PRESETS[0], Some(accent), c.square)
    });
    ctx.set_theme(if c.dark { egui::Theme::Dark } else { egui::Theme::Light });
    // The title bar, where the system lets programs choose.
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(if c.dark { SystemTheme::Dark } else { SystemTheme::Light }));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, font(12.5)),
            (TextStyle::Body, font(13.5)),
            (TextStyle::Button, font(13.5)),
            (TextStyle::Heading, font(19.0)),
            (TextStyle::Monospace, font(13.5)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 7.0);
        spacing.button_padding = vec2(14.0, 6.0);
        spacing.interact_size.y = 32.0;
        spacing.menu_margin = Margin::same(5);
        spacing.menu_spacing = 2.0;
        spacing.icon_width = 14.0;
        spacing.combo_height = 320.0;
        spacing.scroll.fade.strength = 0.0;
        style.interaction.selectable_labels = false;
        style.animation_time = 0.12;
        style.visuals = c.visuals();
    });
}

impl Palette {
    pub fn visuals(&self) -> Visuals {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        // egui thickens light text on dark. The font should look the same in both.
        v.text_options.color_transfer_function = FontColorTransferFunction::Off;
        v.override_text_color = Some(self.text);
        v.panel_fill = self.bg;
        v.window_fill = self.bg;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.window_corner_radius = self.radius(12.0);
        v.menu_corner_radius = self.radius(9.0);
        v.window_shadow = Shadow::NONE;
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(if self.dark { 90 } else { 40 }),
        };
        v.extreme_bg_color = self.button;
        v.selection.bg_fill = self.select;
        v.selection.stroke = Stroke::new(1.0, self.accent);
        v.hyperlink_color = self.section;
        v.interact_cursor = Some(CursorIcon::PointingHand);
        for (widget, fill) in [
            (&mut v.widgets.noninteractive, self.bg),
            (&mut v.widgets.inactive, self.button),
            (&mut v.widgets.hovered, self.button_hover),
            (&mut v.widgets.active, self.button.lerp_to_gamma(self.accent, 0.4)),
            (&mut v.widgets.open, self.button_hover),
        ] {
            widget.corner_radius = self.radius(7.0);
            widget.expansion = 0.0;
            widget.bg_stroke = Stroke::NONE;
            widget.fg_stroke = Stroke::new(1.0, self.text);
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.line);
        v
    }
}

/// A small sample of a theme: its background and accent color.
pub fn swatch(painter: &egui::Painter, rect: egui::Rect, preset: &Preset) {
    let radius = rect.width() / 2.0;
    painter.circle(rect.center(), radius, rgb(preset.bg), Stroke::new(1.0, get().muted.gamma_multiply(0.6)));
    painter.circle_filled(rect.center(), radius * 0.45, rgb(preset.accent));
}

/// Finds fonts for characters that our own font doesn't have, like Japanese. Listing the
/// installed fonts takes memory, so this waits until one is needed.
#[derive(Default)]
pub struct SystemFonts(OnceLock<SystemFontProvider>);

impl FontProvider for SystemFonts {
    fn font_for(&self, request: &egui::FallbackRequest<'_>) -> Option<FontInsert> {
        self.0.get_or_init(SystemFontProvider::new).font_for(request)
    }
}

/// The window icon, made from `assets/jellyrust.svg`.
#[cfg(not(windows))]
pub fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_are_readable() {
        for (i, preset) in PRESETS.iter().enumerate() {
            let c = Palette::new(preset, None, false);
            let name = preset.name;
            assert!(PRESETS[..i].iter().all(|other| other.id != preset.id), "{name}: duplicate ID");
            assert_eq!(contrast(c.bg, Color32::BLACK) < contrast(c.bg, Color32::WHITE), preset.dark, "{name}");
            assert!(contrast(c.text, c.bg) >= 4.0, "{name}: text");
            assert!(contrast(c.muted, c.bg) >= 4.0, "{name}: muted");
            assert!(contrast(c.on_accent, c.accent) >= 3.0, "{name}: on accent");
            assert!(contrast(c.section, c.bg) >= 4.0, "{name}: section");
        }
        assert_eq!(find("no such theme").id, "dark");
    }

    #[test]
    fn colors_are_stored_as_text() {
        assert_eq!(parse_color("#e86a33").map(color_to_hex).as_deref(), Some("#e86a33"));
        assert!(["", "e86a33", "#e86a3", "#ggffff", "#é6a33"].iter().all(|text| parse_color(text).is_none()));
    }

    #[cfg(not(windows))]
    #[test]
    fn icon_loads() {
        assert_eq!(super::icon().width, 128);
    }
}
