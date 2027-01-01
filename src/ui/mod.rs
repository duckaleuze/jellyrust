//! All screens except the player.

pub mod icons;
mod login;
mod pages;
mod widgets;

pub use login::login;
pub use pages::Page;
pub use widgets::{icon_button, text_line, vertical_gradient};

use crate::api::Item;
use crate::app::{Action, Route};
use crate::presets::PRESETS;
use crate::theme;
use eframe::egui::{
    self, Align, Atom, Button, CursorIcon, Frame, Key, Layout, Margin, Modifiers, Panel, PopupCloseBehavior, RichText,
    TextEdit,
    containers::menu::{MenuConfig, SubMenuButton},
    vec2,
};
use icons::Icon;

/// Streaming limits offered to the user, in bits per second.
pub const BITRATES: [(u64, &str); 7] = [
    (0, "Original"),
    (20_000_000, "20 Mbps"),
    (12_000_000, "12 Mbps"),
    (8_000_000, "8 Mbps"),
    (4_000_000, "4 Mbps"),
    (2_000_000, "2 Mbps"),
    (1_000_000, "1 Mbps"),
];

pub struct TopBar<'a> {
    pub route: &'a Route,
    pub can_go_back: bool,
    pub views: &'a [Item],
    pub user: &'a str,
    pub server: &'a str,
    pub bitrate: u64,
    pub autoplay: bool,
    pub theme: &'a str,
    /// A newer version.
    pub update: Option<&'a str>,
    pub check_updates: bool,
}

pub fn top_bar(ui: &mut egui::Ui, bar: &TopBar<'_>, search: &mut String, actions: &mut Vec<Action>) {
    let frame = Frame::new().fill(theme::get().bg).inner_margin(Margin::symmetric(theme::MARGIN as i8 - 8, 10));
    Panel::top("top").frame(frame).show_separator_line(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            if bar.can_go_back && icon_button(ui, Icon::Back, 18.0, "Back").clicked() {
                actions.push(Action::Back);
            }
            let tab = |ui: &mut egui::Ui, label: &str, selected: bool| {
                let color = if selected { theme::get().text } else { theme::get().muted };
                let text = RichText::new(label).color(color);
                ui.add(Button::new(text).frame_when_inactive(selected)).clicked()
            };
            if tab(ui, "Home", *bar.route == Route::Home) {
                actions.push(Action::Go(Route::Home));
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                account_menu(ui, bar, actions);
                if let Some(version) = bar.update {
                    update_menu(ui, version, actions);
                }
                let width = (ui.available_width() * 0.4).clamp(120.0, 260.0);
                let response = ui.add(
                    TextEdit::singleline(search)
                        .hint_text("Search")
                        .desired_width(width)
                        .margin(Margin::symmetric(12, 8)),
                );
                if response.changed() {
                    actions.push(Action::Search(search.clone()));
                }
                let typing = ui.ctx().egui_wants_keyboard_input();
                let shortcut = ui.input_mut(|i| {
                    i.consume_key(Modifiers::COMMAND, Key::F) || (!typing && i.consume_key(Modifiers::NONE, Key::Slash))
                });
                if shortcut {
                    response.request_focus();
                }
                // Libraries get whatever space is left.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    egui::ScrollArea::horizontal()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            for view in bar.views {
                                let selected = matches!(bar.route, Route::Library(id) if *id == view.id);
                                if tab(ui, &view.name, selected) {
                                    actions.push(Action::Open(view.clone()));
                                }
                            }
                        });
                });
            });
        });
    });
}

fn account_menu(ui: &mut egui::Ui, bar: &TopBar<'_>, actions: &mut Vec<Action>) {
    let button = icon_button(ui, Icon::Settings, 20.0, "Settings and account");
    egui::Popup::menu(&button).align(egui::RectAlign::BOTTOM_END).gap(4.0).show(|ui| {
        ui.set_min_width(240.0);
        ui.label(bar.user);
        ui.label(RichText::new(bar.server).small().color(theme::get().muted));
        ui.separator();
        ui.menu_button("Streaming quality", |ui| {
            for (bitrate, label) in BITRATES {
                if ui.selectable_label(bar.bitrate == bitrate, label).clicked() {
                    actions.push(Action::SetBitrate(bitrate));
                    ui.close();
                }
            }
        });
        // Stays open, so several themes can be tried in a row.
        let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        SubMenuButton::new("Theme").config(config).ui(ui, |ui| {
            ui.set_width(220.0);
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for preset in PRESETS {
                    let selected = theme::find(bar.theme).id == preset.id;
                    let swatch = egui::IdSalt::new("swatch");
                    let button = Button::selectable(selected, (Atom::custom(swatch, vec2(18.0, 18.0)), preset.name));
                    let button = button.min_size(vec2(ui.available_width(), 0.0)).atom_ui(ui);
                    if let Some(rect) = button.rect(swatch) {
                        theme::swatch(ui.painter(), rect, preset);
                    }
                    if button.response.clicked() {
                        actions.push(Action::SetTheme(preset.id));
                    }
                }
            });
        });
        let mut autoplay = bar.autoplay;
        let checkbox = ui.checkbox(&mut autoplay, "Play next episode automatically");
        if checkbox.on_hover_cursor(CursorIcon::PointingHand).changed() {
            actions.push(Action::ToggleAutoplay);
        }
        let mut check = bar.check_updates;
        let checkbox = ui.checkbox(&mut check, "Tell me about new versions");
        let hint = "Asks GitHub once a day. Nothing about you or your server is sent.";
        if checkbox.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(hint).changed() {
            actions.push(Action::ToggleUpdates);
        }
        ui.separator();
        let hint = "Saves a text file about memory use, video and problems, to send to whoever helps you. \
                    It has no titles, names or addresses, and is never sent by itself.";
        if ui.button("Save report").on_hover_text(hint).clicked() {
            actions.push(Action::SaveReport);
            ui.close();
        }
        if ui.button("Refresh").clicked() {
            actions.push(Action::Refresh);
            ui.close();
        }
        if ui.button("Sign out").clicked() {
            actions.push(Action::SignOut);
            ui.close();
        }
    });
}

fn update_menu(ui: &mut egui::Ui, version: &str, actions: &mut Vec<Action>) {
    let c = theme::get();
    let button = ui.add(Button::new(RichText::new("Update").color(c.on_accent)).fill(c.accent));
    egui::Popup::menu(&button).align(egui::RectAlign::BOTTOM_END).gap(4.0).show(|ui| {
        ui.set_min_width(220.0);
        ui.label(format!("Jellyrust {version} is out"));
        ui.label(RichText::new(concat!("You have ", env!("CARGO_PKG_VERSION"))).small().color(c.muted));
        ui.separator();
        if ui.button("See what's new and get it").clicked() {
            actions.push(Action::ShowUpdate);
        }
        if ui.button("Skip this version").clicked() {
            actions.push(Action::SkipUpdate);
        }
    });
}

pub fn toast(ctx: &egui::Context, text: &str) {
    egui::Area::new(egui::Id::unique("toast"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -32.0))
        .interactable(false)
        .show(ctx, |ui| {
            Frame::popup(ui.style()).inner_margin(Margin::symmetric(18, 12)).show(ui, |ui| ui.label(text));
        });
}

/// "1h 52m"
pub fn duration(ticks: i64) -> String {
    let minutes = (ticks as f64 / crate::api::TICKS_PER_SECOND / 60.0).round().max(1.0) as i64;
    if minutes >= 60 { format!("{}h {}m", minutes / 60, minutes % 60) } else { format!("{minutes}m") }
}

/// "1:52:03"
pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_times() {
        assert_eq!(duration(89_317_540_000), "2h 29m");
        assert_eq!(duration(13_522_510_000), "23m");
        assert_eq!(clock(6723.9), "1:52:03");
        assert_eq!(clock(-1.0), "0:00");
        assert_eq!(clock(f64::NAN), "0:00");
    }
}
