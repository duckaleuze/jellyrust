//! The settings window. Every change takes effect at once.

use super::BITRATES;
use super::icons::{self, Icon};
use super::widgets::{link, main_button, segments, switch};
use crate::app::{Action, UpdateCheck};
use crate::config::Config;
use crate::presets::PRESETS;
use crate::{report, theme};
use egui::{
    self, Button, CursorIcon, Frame, Id, Margin, Modal, Rect, Response, RichText, Role, ScrollArea, Sense, Spinner,
    Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use std::time::{Duration, SystemTime};

const REPOSITORY: &str = "https://github.com/duckaleuze/jellyrust";
const NEWEST_RELEASE: &str = "https://github.com/duckaleuze/jellyrust/releases/latest";
const CHANGELOG: &str = "https://github.com/duckaleuze/jellyrust/blob/main/CHANGELOG.md";
const ISSUES: &str = "https://github.com/duckaleuze/jellyrust/issues";
const DEVELOPER: &str = "https://github.com/duckaleuze";

/// Of the column with the names of the settings.
const LABEL_WIDTH: f32 = 132.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Playback,
    Appearance,
    Account,
    About,
}

impl Tab {
    const ALL: [(Self, &str); 4] = [
        (Self::Playback, "Playback"),
        (Self::Appearance, "Appearance"),
        (Self::Account, "Account"),
        (Self::About, "About"),
    ];
}

pub struct Settings<'a> {
    pub tab: Tab,
    pub config: &'a Config,
    pub check: UpdateCheck,
}

pub fn settings(ctx: &egui::Context, settings: &Settings<'_>, actions: &mut Vec<Action>) {
    let c = theme::get();
    let frame = Frame::new()
        .fill(c.bg)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(c.radius(12.0))
        .inner_margin(Margin::symmetric(20, 18));
    let modal = Modal::new(Id::unique("settings")).frame(frame).backdrop_color(egui::Color32::from_black_alpha(128));
    let space = ctx.content_rect().size() - vec2(64.0, 60.0);
    let response = modal.show(ctx, |ui| {
        let (area, _) = ui.allocate_exact_size(vec2(600.0, 464.0).min(space), Sense::hover());
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.label(RichText::new("Settings").size(18.0));
            ui.add_space(4.0);
            let current = Tab::ALL.iter().position(|(tab, _)| *tab == settings.tab).unwrap_or(0);
            if let Some(i) = segments(ui, &Tab::ALL.map(|(_, name)| name), current) {
                actions.push(Action::ShowSettings(Tab::ALL[i].0));
            }
            ui.add_space(12.0);

            let content = Rect::from_min_max(ui.cursor().min, area.max - vec2(0.0, 44.0));
            ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
                ScrollArea::vertical().id_salt(current).auto_shrink(false).show(ui, |ui| match settings.tab {
                    Tab::Playback => playback(ui, settings.config, actions),
                    Tab::Appearance => appearance(ui, settings.config, actions),
                    Tab::Account => account(ui, settings.config, actions),
                    Tab::About => about(ui, settings, actions),
                });
            });
        });
        let button = vec2(84.0, 32.0);
        if ui.put(Rect::from_min_max(area.max - button, area.max), Button::new("Close")).clicked() {
            actions.push(Action::CloseSettings);
        }
        if settings.tab == Tab::About {
            let corner = area.left_bottom();
            let rect = Rect::from_min_max(corner - vec2(0.0, 32.0), corner + vec2(110.0, 0.0));
            let hint = "Saves a text file about memory use, video and problems, to send to whoever helps you. \
                        It has no titles, names or addresses, and is never sent by itself.";
            if ui.put(rect, Button::new("Save report")).on_hover_text(hint).clicked() {
                actions.push(Action::SaveReport);
            }
        }
    });
    if response.should_close() {
        actions.push(Action::CloseSettings);
    }
}

/// A setting with its name on the left.
fn row(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (rect, _) =
            ui.allocate_exact_size(vec2(LABEL_WIDTH.min(ui.available_width() * 0.35), 30.0), Sense::hover());
        let text = ui.painter().layout_no_wrap(label.to_owned(), theme::font(13.5), theme::get().text);
        ui.painter().galley(pos2(rect.left(), rect.center().y - text.size().y / 2.0), text, theme::get().text);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 7.0);
            content(ui);
        });
    });
    ui.add_space(8.0);
}

/// Text next to the name of a setting.
fn value(ui: &mut Ui, text: &str) {
    ui.add_space(5.0);
    ui.label(text);
}

fn hint(ui: &mut Ui, text: &str) {
    ui.set_max_width(ui.available_width().min(430.0));
    ui.label(RichText::new(text).color(theme::get().muted));
}

fn playback(ui: &mut Ui, config: &Config, actions: &mut Vec<Action>) {
    row(ui, "Streaming quality:", |ui| {
        let label = BITRATES.iter().find(|b| b.0 == config.max_bitrate).map_or("Custom", |b| b.1);
        let combo = egui::ComboBox::from_id_salt("quality").width(160.0).selected_text(label).show_ui(ui, |ui| {
            for (bitrate, label) in BITRATES {
                if ui.selectable_label(config.max_bitrate == bitrate, label).clicked() {
                    actions.push(Action::SetBitrate(bitrate));
                }
            }
        });
        combo.response.on_hover_cursor(CursorIcon::PointingHand);
        hint(ui, "Original plays the file as it is. Choose a lower one if your connection is slow.");
    });
    row(ui, "", |ui| {
        ui.add_space(5.0);
        if switch(ui, config.autoplay_next, "Play next episode automatically") {
            actions.push(Action::ToggleAutoplay);
        }
    });
}

fn appearance(ui: &mut Ui, config: &Config, actions: &mut Vec<Action>) {
    row(ui, "Theme:", |ui| {
        let current = theme::find(&config.theme).id;
        // Cuts a row in half, so it's clear that there are more.
        ScrollArea::vertical().id_salt("themes").max_height(198.0).show(ui, |ui| {
            let width = (ui.available_width() - 20.0) / 2.0;
            egui::Grid::new("themes").num_columns(2).spacing(vec2(8.0, 8.0)).show(ui, |ui| {
                for (i, preset) in PRESETS.iter().enumerate() {
                    if theme_button(ui, preset, width, preset.id == current).clicked() {
                        actions.push(Action::SetTheme(preset.id));
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        });
    });
    row(ui, "Accent color:", |ui| {
        ui.horizontal(|ui| {
            let mut color = theme::get().accent;
            let picker = egui::color_picker::color_edit_button_srgba(ui, &mut color, egui::color_picker::Alpha::Opaque);
            if picker.on_hover_cursor(CursorIcon::PointingHand).changed() {
                actions.push(Action::SetAccent(theme::color_to_hex(color)));
            }
            if theme::parse_color(&config.accent).is_none() {
                ui.label(RichText::new("From the theme").color(theme::get().muted));
            } else if ui.button("Use the theme's color").clicked() {
                actions.push(Action::SetAccent(String::new()));
            }
        });
    });
    row(ui, "", |ui| {
        ui.add_space(2.0);
        if switch(ui, config.rounded_corners, "Rounded corners") {
            actions.push(Action::ToggleCorners);
        }
    });
}

fn theme_button(ui: &mut Ui, preset: &crate::presets::Preset, width: f32, selected: bool) -> Response {
    let c = theme::get();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, preset.name));
    let fill = if selected {
        c.select
    } else if response.hovered() {
        c.button_hover
    } else {
        c.button
    };
    ui.painter().rect_filled(rect, c.radius(7.0), fill);
    if response.has_focus() {
        icons::focus_ring(ui.painter(), rect.shrink(2.0), c.radius(5.0));
    }
    let swatch = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(20.0, 20.0));
    theme::swatch(ui.painter(), swatch, preset);
    let at = pos2(swatch.right() + 10.0, rect.center().y - 9.0);
    super::text_line(ui.painter(), at, preset.name, 13.5, c.text, rect.right() - at.x - 6.0);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn account(ui: &mut Ui, config: &Config, actions: &mut Vec<Action>) {
    let (user, server) = config.session.as_ref().map_or(("", ""), |s| (&s.user_name, &s.server));
    row(ui, "Signed in as:", |ui| value(ui, user));
    row(ui, "Server:", |ui| value(ui, server));
    row(ui, "", |ui| {
        let c = theme::get();
        let text = RichText::new("Sign out").color(c.error);
        if ui.add(Button::new(text).fill(c.bg.lerp_to_gamma(c.error, 0.16))).clicked() {
            actions.push(Action::SignOut);
        }
    });
}

fn about(ui: &mut Ui, settings: &Settings<'_>, actions: &mut Vec<Action>) {
    let (c, config) = (theme::get(), settings.config);
    let newer = config.newer_version();

    let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    icons::logo(ui, Rect::from_min_size(top.min - vec2(6.0, 6.0), vec2(76.0, 76.0)));
    let at = top.min + vec2(80.0, 9.0);
    super::text_line(ui.painter(), at, "Jellyrust", 21.0, c.text, 200.0);
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    super::text_line(ui.painter(), at + vec2(0.0, 28.0), version, 13.5, c.muted, 200.0);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.scope_builder(UiBuilder::new().max_rect(top).layout(layout), |ui| match newer {
        Some(version) => {
            if main_button(ui, None, &format!("Get version {version}")).clicked() {
                actions.push(Action::Visit(NEWEST_RELEASE));
            }
        }
        None => {
            let button = ui.add_enabled(settings.check != UpdateCheck::Checking, Button::new("Check for updates"));
            if button.clicked() {
                actions.push(Action::CheckForUpdate);
            }
        }
    });
    ui.add_space(6.0);

    let fill = if newer.is_some() { c.bg.lerp_to_gamma(c.accent, 0.17) } else { c.surface };
    let (status, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    ui.painter().rect_filled(status, c.radius(8.0), fill);
    let inner = status.shrink2(vec2(12.0, 0.0));
    let left = egui::Layout::left_to_right(egui::Align::Center);
    ui.scope_builder(UiBuilder::new().max_rect(inner).layout(left), |ui| {
        let mut right = None;
        match (newer, settings.check) {
            (Some(version), _) => {
                ui.label(format!("Version {version} is out."));
            }
            (None, UpdateCheck::Checking) => {
                ui.add(Spinner::new().size(16.0).color(c.muted));
                ui.label("Asking GitHub…");
            }
            (None, UpdateCheck::Failed) => {
                ui.label(RichText::new("Couldn't reach GitHub. Try again in a while.").color(c.error));
            }
            (None, UpdateCheck::Idle) if config.updates_checked == 0 => {
                ui.label(RichText::new("Not checked yet.").color(c.muted));
            }
            (None, UpdateCheck::Idle) => {
                let (tick, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons::paint(ui.painter(), Icon::Check, tick.center(), 16.0, c.accent);
                ui.label("You have the newest version.");
                let at = SystemTime::UNIX_EPOCH + Duration::from_secs(config.updates_checked);
                right = Some(format!("Checked {}", ago(at.elapsed().unwrap_or_default())));
            }
        }
        ui.with_layout(layout, |ui| {
            if let Some(text) = right {
                ui.label(RichText::new(text).color(c.muted));
            }
            if newer.is_some() {
                ui.spacing_mut().item_spacing.x = 16.0;
                if config.skipped_version == config.latest_version {
                    ui.label(RichText::new("Skipped").color(c.muted));
                } else if link(ui, "Skip this version", c.muted) {
                    actions.push(Action::SkipUpdate);
                }
                if link(ui, "What's new", c.section) {
                    actions.push(Action::Visit(NEWEST_RELEASE));
                }
            }
        });
    });
    ui.add_space(8.0);

    if switch(ui, config.check_updates, "Tell me about new versions") {
        actions.push(Action::ToggleUpdates);
    }
    // Rows of text, which are lower than rows of buttons.
    ui.spacing_mut().interact_size.y = 18.0;
    ui.horizontal(|ui| {
        ui.add_space(42.0);
        let text = "Asks GitHub once a day. Nothing about you or your server is sent.";
        ui.add(egui::Label::new(RichText::new(text).color(c.muted)).wrap());
    });
    ui.add_space(8.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line, 0.0, c.line);
    ui.add_space(8.0);

    let fact = |ui: &mut Ui, name: &str, content: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(LABEL_WIDTH - 8.0, 18.0), Sense::hover());
            super::text_line(ui.painter(), rect.min, name, 13.5, c.muted, rect.width());
            content(ui);
        });
    };
    fact(ui, "Developed by:", &mut |ui| {
        if link(ui, "duckaleuze", c.section) {
            actions.push(Action::Visit(DEVELOPER));
        }
    });
    fact(ui, "License:", &mut |ui| _ = ui.label("GPL-3.0 or later"));
    // Only known once something was played. Asking before that would load all of mpv.
    let mpv = report::get_version("mpv").map(|v| v.trim_start_matches("mpv ").trim_start_matches('v').to_owned());
    fact(ui, "Video player:", &mut |ui| _ = ui.label(format!("mpv {}", mpv.as_deref().unwrap_or_default())));
    fact(ui, "Links:", &mut |ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (name, page) in [("Source code", REPOSITORY), ("What's new", CHANGELOG), ("Report a problem", ISSUES)] {
            if link(ui, name, c.section) {
                actions.push(Action::Visit(page));
            }
        }
    });
}

/// "5 minutes ago"
fn ago(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    let (count, unit) = match minutes {
        0 => return "just now".into(),
        1..60 => (minutes, "minute"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_how_long_ago() {
        let ago = |seconds| super::ago(Duration::from_secs(seconds));
        assert_eq!(
            [ago(59), ago(60), ago(7200), ago(90_000)],
            ["just now", "1 minute ago", "2 hours ago", "1 day ago"]
        );
    }
}
