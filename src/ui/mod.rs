//! All screens except the player.

pub mod icons;
mod login;
mod pages;
mod settings;
mod widgets;

pub use login::login;
pub use pages::Page;
pub use settings::{Settings, Tab, settings};
pub use widgets::{icon_button_with, text_line};

use crate::api::{Item, Sort};
use crate::app::{Action, Route};
use crate::theme::{self, MARGIN};
use egui::{
    self, Align, Align2, Area, CentralPanel, CursorIcon, Frame, Id, Key, Layout, Margin, Modifiers, Order, Panel, Rect,
    Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, WidgetInfo, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use icons::Icon;
use widgets::icon_button;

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

/// What's left of the page: icons whose names show when they're pointed at.
pub struct Sidebar<'a> {
    /// The page that's open, or the one that led to it.
    pub section: Option<&'a Route>,
    pub views: &'a [Item],
    pub settings: Option<Tab>,
    /// Whether there's a newer version to tell about.
    pub update: bool,
}

pub fn sidebar(ui: &mut Ui, bar: &Sidebar<'_>, actions: &mut Vec<Action>) {
    const FOOT: f32 = 2.0 * NAV.y + 3.0;
    let frame = Frame::new().fill(theme::get().chrome).inner_margin(8);
    let panel = Panel::left("sidebar").exact_size(56.0).resizable(false).show_separator_line(false);
    panel.frame(frame).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
        let (top, _) = ui.allocate_exact_size(vec2(NAV.x, 49.0), Sense::hover());
        icons::logo(ui, Rect::from_center_size(top.center() - vec2(0.0, 1.5), vec2(36.0, 36.0)));

        let foot = ui.max_rect().with_min_y(ui.max_rect().bottom() - FOOT);
        ScrollArea::vertical()
            .max_height(foot.top() - ui.cursor().top() - 8.0)
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let home = bar.section == Some(&Route::Home);
                if nav(ui, Mark::Icon(Icon::Home), "Home", home, false) {
                    actions.push(Action::Go(Route::Home));
                }
                for view in bar.views {
                    let selected = matches!(bar.section, Some(Route::Library(id)) if *id == view.id);
                    if nav(ui, Mark::of(view, bar.views), &view.name, selected, false) {
                        actions.push(Action::Open(view.clone()));
                    }
                }
            });
        ui.scope_builder(UiBuilder::new().max_rect(foot), |ui| {
            if nav(ui, Mark::Icon(Icon::Person), "Account", bar.settings == Some(Tab::Account), false) {
                actions.push(Action::ShowSettings(Tab::Account));
            }
            let selected = bar.settings.is_some_and(|tab| tab != Tab::Account);
            let label = if bar.update { "Settings (there's a new version)" } else { "Settings" };
            if nav(ui, Mark::Icon(Icon::Settings), label, selected, bar.update) {
                actions.push(Action::ShowSettings(if bar.update { Tab::About } else { Tab::Playback }));
            }
        });
    });
}

/// How a library is shown in the sidebar.
#[derive(PartialEq, Debug)]
enum Mark {
    Icon(Icon),
    Letter(String),
}

impl Mark {
    /// An icon for its type, or its first letter if there's another one of that type.
    fn of(view: &Item, all: &[Item]) -> Self {
        let icon = |view: &Item| match view.collection_type.as_deref() {
            Some("movies") => Icon::Movies,
            Some("tvshows") => Icon::Shows,
            Some("boxsets") => Icon::Collections,
            Some("homevideos") => Icon::Videos,
            Some("musicvideos") => Icon::Music,
            _ => Icon::Folder,
        };
        let is_only = all.iter().filter(|other| icon(other) == icon(view)).count() < 2;
        match view.name.trim().chars().next() {
            Some(first) if !is_only => Self::Letter(first.to_uppercase().collect()),
            _ => Self::Icon(icon(view)),
        }
    }
}

const NAV: egui::Vec2 = vec2(40.0, 34.0);

/// An entry of the sidebar. Returns whether it was clicked.
fn nav(ui: &mut Ui, mark: Mark, label: &str, selected: bool, dot: bool) -> bool {
    let c = theme::get();
    let (rect, response) = ui.allocate_exact_size(NAV, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, label));
    let painter = ui.painter();
    let hovered = response.hovered();
    if selected {
        painter.rect_filled(rect, c.radius(8.0), c.select_chrome);
        let bar = Rect::from_min_max(rect.min + vec2(0.0, 9.0), pos2(rect.left() + 3.0, rect.bottom() - 9.0));
        painter.rect_filled(bar, c.radius(2.0), c.accent);
    } else if hovered {
        painter.rect_filled(rect, c.radius(8.0), c.chrome.lerp_to_gamma(c.text, 0.08));
    }
    if response.has_focus() {
        painter.rect_stroke(rect, c.radius(8.0), Stroke::new(2.0, c.accent), StrokeKind::Inside);
    }
    let color = if selected {
        c.section
    } else if hovered {
        c.text
    } else {
        c.muted
    };
    match mark {
        Mark::Icon(icon) => icons::paint(painter, icon, rect.center(), 18.0, color),
        Mark::Letter(letter) => {
            painter.text(rect.center(), Align2::CENTER_CENTER, letter, theme::font(17.0), color);
        }
    }
    if dot {
        painter.circle(rect.center() + vec2(9.0, -8.0), 4.5, c.accent, Stroke::new(1.5, c.chrome));
    }
    if hovered {
        let tip = Area::new(Id::unique(("name", label))).order(Order::Tooltip).interactable(false);
        tip.fixed_pos(rect.right_top() + vec2(8.0, 2.0)).show(ui.ctx(), |ui| {
            let frame = Frame::new().fill(c.bg.lerp_to_gamma(c.text, 0.12)).stroke(Stroke::new(1.0, c.border));
            frame.corner_radius(c.radius(7.0)).inner_margin(Margin::symmetric(11, 5)).show(ui, |ui| {
                ui.add(egui::Label::new(label).extend());
            });
        });
    }
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// The raised area that everything but the sidebar is on.
pub fn page(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let c = theme::get();
    let frame = Frame::new().fill(c.chrome).inner_margin(Margin { left: 0, right: 8, top: 8, bottom: 8 });
    CentralPanel::default().frame(frame).show(ui, |ui| {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, c.radius(12.0), c.bg);
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui);
        });
        // What scrolls can only be cut off in straight lines, so this covers what's
        // left of it in the round corners.
        let edge = Stroke::new(8.0, c.chrome);
        ui.painter().rect_stroke(rect, c.radius(12.0), edge, StrokeKind::Outside);
    });
}

/// The top of the page.
pub struct Header<'a> {
    pub title: &'a str,
    pub count: Option<usize>,
    pub can_go_back: bool,
    /// The library, and how it's sorted.
    pub sort: Option<(&'a str, Sort)>,
}

pub fn header(ui: &mut Ui, header: &Header<'_>, search: &mut String, actions: &mut Vec<Action>) {
    let c = theme::get();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let inner = rect.shrink2(vec2(MARGIN, 0.0));
    let layout = Layout::right_to_left(Align::Center);
    ui.scope_builder(UiBuilder::new().max_rect(inner).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if icon_button(ui, Icon::Refresh, "Refresh").clicked() {
            actions.push(Action::Refresh);
        }
        search_field(ui, (inner.width() * 0.4).clamp(120.0, 260.0), search, actions);
        if let Some((id, current)) = header.sort {
            let mut sort = current;
            let combo = egui::ComboBox::from_id_salt("sort").selected_text(sort.label()).show_ui(ui, |ui| {
                for option in Sort::ALL {
                    ui.selectable_value(&mut sort, option, option.label());
                }
            });
            combo.response.on_hover_cursor(CursorIcon::PointingHand);
            if sort != current {
                actions.push(Action::SetSort { id: id.to_owned(), sort });
            }
        }
        // The title gets whatever space is left.
        let right = ui.cursor().right();
        let mut left = inner.left();
        if header.can_go_back {
            let button = Rect::from_center_size(pos2(left + 7.0, inner.center().y), vec2(30.0, 30.0));
            ui.scope_builder(UiBuilder::new().max_rect(button), |ui| {
                if icon_button(ui, Icon::Left, "Back").clicked() {
                    actions.push(Action::Back);
                }
            });
            left = button.right() + 12.0;
        }
        let at = pos2(left, inner.center().y - 13.0);
        let title = text_line(ui.painter(), at, header.title, 19.0, c.text, (right - left).max(0.0));
        if let Some(count) = header.count {
            let at = pos2(title.right() + 10.0, inner.center().y - 8.0);
            text_line(ui.painter(), at, &count.to_string(), 13.5, c.muted, (right - at.x).max(0.0));
        }
    });
}

fn search_field(ui: &mut Ui, width: f32, search: &mut String, actions: &mut Vec<Action>) {
    let c = theme::get();
    let hint = egui::RichText::new("Search").color(c.muted);
    let margin = Margin { left: 34, right: 10, top: 6, bottom: 6 };
    let edit = TextEdit::singleline(search).hint_text(hint).desired_width(width).margin(margin);
    let response = ui.add(edit);
    icons::paint(ui.painter(), Icon::Search, response.rect.left_center() + vec2(18.0, 0.0), 16.0, c.muted);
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
}

/// A short message at the bottom.
pub fn toast(ctx: &egui::Context, text: &str) {
    egui::Area::new(egui::Id::unique("toast"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -32.0))
        .interactable(false)
        .show(ctx, |ui| {
            Frame::popup(ui.style()).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| ui.label(text));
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

    #[test]
    fn similar_libraries_get_letters() {
        let view = |name: &str, kind: Option<&str>| Item {
            name: name.into(),
            collection_type: kind.map(Into::into),
            ..Default::default()
        };
        let views = [view("Movies", Some("movies")), view("anime", Some("tvshows")), view("Shows", Some("tvshows"))];
        let marks = views.each_ref().map(|v| Mark::of(v, &views));
        assert_eq!(marks, [Mark::Icon(Icon::Movies), Mark::Letter("A".into()), Mark::Letter("S".into())]);
        let unknown = [view("", None), view("", None)];
        assert_eq!(Mark::of(&unknown[0], &unknown), Mark::Icon(Icon::Folder));
    }
}
