//! Home, libraries, search and detail pages.

use super::icons::{self, Icon};
use super::widgets::{
    CardShape, card, horizontal_gradient, image, progress_bar, text_line, vertical_gradient, watched_badge,
};
use super::{clock, duration, icon_button};
use crate::api::{ImageRef, Item, Sort};
use crate::app::{Action, PAGE_SIZE, Route, Store};
use crate::images::Images;
use crate::theme::{self, MARGIN};
use eframe::egui::{
    self, Align2, Button, Color32, CursorIcon, Id, Margin, Rect, RichText, Role, ScrollArea, Sense, Spinner, Ui,
    WidgetInfo, epaint::RectShape, pos2, vec2,
};

const GAP: f32 = 18.0;
const POSTER_WIDTH: f32 = 158.0;
const WIDE_WIDTH: f32 = 276.0;
/// egui loses precision in very tall areas.
const MAX_ROWS: usize = 20_000;

pub struct Page<'a> {
    pub store: &'a Store,
    pub images: &'a mut Images,
    pub actions: &'a mut Vec<Action>,
}

impl Page<'_> {
    /// Shown instead of a page that has nothing to display yet.
    fn placeholder(&mut self, ui: &mut Ui, error: Option<&str>) {
        let center = ui.max_rect().center();
        let Some(error) = error else {
            let rect = Rect::from_center_size(center, vec2(32.0, 32.0));
            Spinner::new().color(theme::get().muted).paint_at(ui, rect);
            return;
        };
        ui.painter().text(center - vec2(0.0, 30.0), Align2::CENTER_CENTER, error, theme::font(16.0), theme::get().text);
        let button = Rect::from_center_size(center + vec2(0.0, 14.0), vec2(120.0, 38.0));
        if ui.put(button, Button::new("Try again")).clicked() {
            self.actions.push(Action::Refresh);
        }
    }

    // ---------------------------------------------------------------- home

    pub fn home(&mut self, ui: &mut Ui) {
        let store = self.store;
        let Some(views) = &store.views else {
            return self.placeholder(ui, store.error.as_deref());
        };
        ScrollArea::vertical().id_salt("home").auto_shrink(false).show(ui, |ui| {
            ui.add_space(8.0);
            self.row(ui, "Continue watching", &store.resume, CardShape::Wide);
            self.row(ui, "Next up", &store.next_up, CardShape::Wide);
            for view in views {
                if let Some(items) = store.latest.get(&view.id) {
                    self.row(ui, &format!("New in {}", view.name), items, CardShape::Poster);
                }
            }
            ui.add_space(MARGIN);
        });
    }

    /// A titled row that scrolls sideways.
    fn row(&mut self, ui: &mut Ui, title: &str, items: &[Item], shape: CardShape) {
        if items.is_empty() {
            return;
        }
        let width = if shape == CardShape::Wide { WIDE_WIDTH } else { POSTER_WIDTH };
        let content = items.len() as f32 * (width + GAP) - GAP + MARGIN * 2.0;
        let overflows = content > ui.available_width();
        let mut scroll = 0.0;
        ui.horizontal(|ui| {
            ui.add_space(MARGIN);
            ui.label(RichText::new(title).heading());
            if overflows {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(MARGIN);
                    let step = (ui.clip_rect().width() - MARGIN * 2.0).max(width);
                    if icon_button(ui, Icon::Right, 14.0, "Scroll right").clicked() {
                        scroll = -step;
                    }
                    if icon_button(ui, Icon::Left, 14.0, "Scroll left").clicked() {
                        scroll = step;
                    }
                });
            }
        });
        ScrollArea::horizontal()
            .id_salt(title)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                if scroll != 0.0 {
                    ui.scroll_with_delta(vec2(scroll, 0.0));
                }
                let (area, _) = ui.allocate_exact_size(vec2(content, shape.height(width) + 6.0), Sense::hover());
                for (i, item) in items.iter().enumerate() {
                    let min = area.min + vec2(MARGIN + i as f32 * (width + GAP), 4.0);
                    let rect = Rect::from_min_size(min, vec2(width, shape.height(width)));
                    if ui.is_rect_visible(rect) {
                        card(ui, self.images, self.actions, item, rect, shape, Id::unique((title, i)));
                    }
                }
            });
        ui.add_space(14.0);
    }

    // ---------------------------------------------------------------- grids

    pub fn library(&mut self, ui: &mut Ui, id: &str) {
        let store = self.store;
        let Some(library) = store.libraries.get(id) else {
            return self.placeholder(ui, store.error.as_deref());
        };
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(MARGIN);
            ui.label(RichText::new(&library.item.name).heading());
            if let Some(total) = library.total {
                ui.label(RichText::new(total.to_string()).color(theme::get().muted));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(MARGIN);
                let mut sort = library.sort;
                let combo = egui::ComboBox::from_id_salt("sort").selected_text(sort.label()).show_ui(ui, |ui| {
                    for option in Sort::ALL {
                        ui.selectable_value(&mut sort, option, option.label());
                    }
                });
                combo.response.on_hover_cursor(CursorIcon::PointingHand);
                if sort != library.sort {
                    self.actions.push(Action::SetSort { id: id.to_owned(), sort });
                }
            });
        });
        ui.add_space(4.0);

        if let Some(error) = &library.error {
            return self.placeholder(ui, Some(error));
        }
        match library.total {
            None => {
                self.actions.push(Action::LoadPage { id: id.to_owned(), page: 0 });
                self.placeholder(ui, None);
            }
            Some(0) => message(ui, "Nothing here yet."),
            Some(total) => {
                // The sort is part of the ID so that changing it goes to the top.
                let scroll_id = (id, library.sort);
                self.grid(
                    ui,
                    scroll_id,
                    total,
                    |index| library.pages.get(&(index / PAGE_SIZE)).and_then(|page| page.get(index % PAGE_SIZE)),
                    |actions, index| {
                        let page = index / PAGE_SIZE;
                        if !library.pages.contains_key(&page) {
                            actions.push(Action::LoadPage { id: id.to_owned(), page });
                        }
                    },
                );
            }
        }
    }

    pub fn search(&mut self, ui: &mut Ui, term: &str) {
        let store = self.store;
        if term.trim().is_empty() {
            return message(ui, "Search for movies, shows and episodes.");
        }
        match &store.results {
            _ if store.error.is_some() => self.placeholder(ui, store.error.as_deref()),
            None => self.placeholder(ui, None),
            Some((found, items)) if items.is_empty() => message(ui, &format!("No results for “{found}”.")),
            Some((found, items)) => {
                self.grid(ui, ("search", found), items.len(), |i| items.get(i), |_, _| {});
            }
        }
    }

    /// A poster grid that only lays out the rows on screen.
    fn grid<'i>(
        &mut self,
        ui: &mut Ui,
        id: impl std::hash::Hash + std::fmt::Debug,
        total: usize,
        item: impl Fn(usize) -> Option<&'i Item>,
        missing: impl Fn(&mut Vec<Action>, usize),
    ) {
        ScrollArea::vertical().id_salt(id).auto_shrink(false).show_viewport(ui, |ui, viewport| {
            let available = ui.available_width() - MARGIN * 2.0;
            let columns = (((available + GAP) / (POSTER_WIDTH + GAP)) as usize).max(1);
            let width = (available - GAP * (columns - 1) as f32) / columns as f32;
            let height = CardShape::Poster.height(width) + GAP;
            let rows = total.div_ceil(columns).min(MAX_ROWS);
            ui.set_height(rows as f32 * height + MARGIN);

            let origin = ui.min_rect().min + vec2(MARGIN, 4.0);
            let first = (viewport.top() / height).max(0.0) as usize;
            let last = ((viewport.bottom() / height).max(0.0) as usize + 1).min(rows);
            for index in first * columns..(last * columns).min(total) {
                let (row, column) = (index / columns, index % columns);
                let min = origin + vec2(column as f32 * (width + GAP), row as f32 * height);
                let rect = Rect::from_min_size(min, vec2(width, height - GAP));
                if let Some(item) = item(index) {
                    card(ui, self.images, self.actions, item, rect, CardShape::Poster, Id::unique(("grid", index)));
                } else {
                    let image = Rect::from_min_size(min, vec2(width, width * 1.5));
                    ui.painter().rect_filled(image, theme::RADIUS, theme::get().surface);
                    missing(self.actions, index);
                }
            }
        });
    }

    // -------------------------------------------------------------- details

    pub fn item(&mut self, ui: &mut Ui, id: &str) {
        let store = self.store;
        let Some(item) = store.items.get(id) else {
            return self.placeholder(ui, store.error.as_deref());
        };
        ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
            self.hero(ui, item, Some(item));
            ui.add_space(MARGIN);
        });
    }

    pub fn series(&mut self, ui: &mut Ui, id: &str, season: Option<&str>) {
        let store = self.store;
        let Some(series) = store.items.get(id) else {
            return self.placeholder(ui, store.error.as_deref());
        };
        let episodes = season.and_then(|season| store.episodes.get(season));
        let next = store.series_next.get(id).or_else(|| episodes.and_then(|e| e.first()));
        ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
            self.hero(ui, series, next);
            ui.add_space(10.0);
            if let Some(seasons) = store.seasons.get(id).filter(|s| s.len() > 1) {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(MARGIN);
                    for option in seasons {
                        let selected = season == Some(&option.id);
                        let color = if selected { theme::get().text } else { theme::get().muted };
                        let text = RichText::new(&option.name).color(color);
                        if ui.add(Button::new(text).frame_when_inactive(selected)).clicked() && !selected {
                            let season = Some(option.id.clone());
                            self.actions.push(Action::Go(Route::Series { id: id.to_owned(), season }));
                        }
                    }
                });
                ui.add_space(6.0);
            }
            match episodes {
                Some(episodes) => {
                    for episode in episodes {
                        self.episode(ui, episode);
                    }
                }
                None if store.error.is_some() => {
                    message(ui, store.error.as_deref().unwrap_or_default());
                }
                None => {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
                    Spinner::new()
                        .color(theme::get().muted)
                        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(28.0, 28.0)));
                }
            }
            ui.add_space(MARGIN);
        });
    }

    /// Backdrop, poster, description and buttons. `play` is what the main
    /// button starts.
    fn hero(&mut self, ui: &mut Ui, item: &Item, play: Option<&Item>) {
        let top = ui.cursor().min;
        let full_width = ui.available_width();
        if let Some(backdrop) = ImageRef::backdrop(item) {
            // Fades into the page on the left and at the bottom.
            let width = (full_width * 0.66).min(1400.0);
            let size = vec2(width, width * 9.0 / 16.0);
            let rect = Rect::from_min_size(pos2(top.x + full_width - width, top.y), size);
            if let Some((texture, _, opacity)) = self.images.get(ui, &backdrop, width.min(1280.0)) {
                let painter = ui.painter();
                // Dimmed towards the page, to keep text on top of it readable.
                let tint = Color32::from_gray(if theme::get().dark { 165 } else { 255 }).gamma_multiply(opacity);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.add(RectShape::filled(rect, 0, tint).with_texture(texture, uv));
                if !theme::get().dark {
                    painter.rect_filled(rect, 0, theme::get().bg.gamma_multiply(0.5));
                }
                let clear = Color32::TRANSPARENT;
                let left = rect.with_max_x(rect.left() + width * 0.8);
                horizontal_gradient(painter, left.expand2(vec2(1.0, 0.0)), theme::get().bg, clear);
                let bottom = rect.with_min_y(rect.top() + size.y * 0.35);
                vertical_gradient(painter, bottom.expand2(vec2(1.0, 1.0)), clear, theme::get().bg);
            }
        }

        let narrow = full_width < 720.0;
        egui::Frame::new().inner_margin(Margin::symmetric(MARGIN as i8, 24)).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                if !narrow {
                    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 330.0), Sense::hover());
                    let poster = ImageRef::poster(item);
                    image(ui, self.images, poster.as_ref(), rect, theme::RADIUS, &item.name);
                    ui.add_space(20.0);
                }
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width().min(660.0));
                    self.description(ui, item, play);
                });
            });
        });
    }

    fn description(&mut self, ui: &mut Ui, item: &Item, play: Option<&Item>) {
        ui.add_space(8.0);
        ui.label(RichText::new(&item.name).size(34.0).strong());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            let facts = [
                item.production_year.map(|year| year.to_string()),
                item.run_time_ticks.filter(|_| item.is_playable()).map(duration),
                item.official_rating.clone(),
            ];
            for fact in facts.into_iter().flatten() {
                ui.label(RichText::new(fact).color(theme::get().muted));
            }
            if let Some(rating) = item.community_rating {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                    icons::paint(ui.painter(), Icon::Star, rect.center(), 15.0, theme::get().warning);
                    ui.label(RichText::new(format!("{rating:.1}")).color(theme::get().muted));
                });
            }
        });
        if !item.genres.is_empty() {
            ui.label(RichText::new(item.genres.join(", ")).color(theme::get().muted));
        }
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            if let Some(play) = play {
                let resume = play.progress().is_some();
                let verb = if resume { "Resume" } else { "Play" };
                let label = match play.episode_code() {
                    Some(code) if play.id != item.id => format!("{verb} {code}"),
                    _ if resume => format!("Resume from {}", clock(play.resume_seconds())),
                    _ => verb.to_owned(),
                };
                if play_button(ui, &label).clicked() {
                    self.actions.push(Action::Play { item: play.clone(), from_start: false });
                }
                if resume && ui.add(Button::new("Start over").min_size(vec2(0.0, 42.0))).clicked() {
                    self.actions.push(Action::Play { item: play.clone(), from_start: true });
                }
            }
            let data = &item.user_data;
            let label = if data.played { "Mark as unwatched" } else { "Mark as watched" };
            if toggle(ui, Icon::Check, data.played, label).clicked() {
                self.actions.push(Action::SetPlayed(item.id.clone(), !data.played));
            }
            let label = if data.is_favorite { "Remove from favorites" } else { "Add to favorites" };
            if toggle(ui, Icon::Heart, data.is_favorite, label).clicked() {
                self.actions.push(Action::SetFavorite(item.id.clone(), !data.is_favorite));
            }
        });
        if let Some(overview) = &item.overview {
            ui.add_space(10.0);
            ui.label(RichText::new(overview).size(15.5).line_height(Some(23.0)));
        }
    }

    fn episode(&mut self, ui: &mut Ui, episode: &Item) {
        const HEIGHT: f32 = 118.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        if !ui.is_rect_visible(row) {
            return;
        }
        let row = row.shrink2(vec2(MARGIN - 10.0, 0.0));
        let response = ui.interact(row, Id::unique(("episode", &episode.id)), Sense::click());
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Play {}", episode.name)));
        // Sits on top of the row, so it has to be added after it.
        let check = Rect::from_center_size(pos2(row.right() - 30.0, row.center().y), vec2(40.0, 40.0));
        let check_response = ui.interact(check, response.id.with("played"), Sense::click());
        let check_response = check_response.on_hover_cursor(CursorIcon::PointingHand);

        let painter = ui.painter().clone();
        let hovered = response.hovered() || check_response.hovered() || response.has_focus();
        if hovered {
            painter.rect_filled(row, theme::RADIUS, theme::get().surface);
        }
        if response.has_focus() {
            icons::focus_ring(&painter, row, f32::from(theme::RADIUS));
        }

        let still = Rect::from_min_size(row.min + vec2(10.0, 10.0), vec2(174.0, 98.0));
        image(ui, self.images, ImageRef::wide(episode).as_ref(), still, 6, "");
        if let Some(progress) = episode.progress() {
            progress_bar(&painter, still, progress);
        }
        if hovered {
            painter.circle_filled(still.center(), 20.0, Color32::from_black_alpha(190));
            icons::paint(&painter, Icon::Play, still.center() + vec2(1.0, 0.0), 18.0, theme::ON_DARK);
        } else {
            watched_badge(&painter, still, episode);
        }

        let text = still.right_top() + vec2(18.0, 2.0);
        let width = check.left() - text.x - 12.0;
        let title = match episode.index_number {
            Some(number) => format!("{number}. {}", episode.name),
            None => episode.name.clone(),
        };
        text_line(&painter, text, &title, 16.0, theme::get().text, width);
        if let Some(ticks) = episode.run_time_ticks {
            text_line(&painter, text + vec2(0.0, 22.0), &duration(ticks), 13.0, theme::get().muted, width);
        }
        if let Some(overview) = &episode.overview {
            let mut job = egui::text::LayoutJob::simple(
                overview.clone(),
                theme::font(13.5),
                theme::get().muted,
                width.min(760.0),
            );
            job.wrap.max_rows = 3;
            painter.galley(text + vec2(0.0, 43.0), painter.layout_job(job), theme::get().muted);
        }

        let played = episode.user_data.played;
        let label = if played { "Mark as unwatched" } else { "Mark as watched" };
        check_response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        if hovered || played || check_response.has_focus() {
            if check_response.hovered() || check_response.has_focus() {
                painter.circle_filled(check.center(), 18.0, theme::get().surface_hover);
            }
            let color = if played { theme::get().accent } else { theme::get().muted };
            icons::paint(&painter, Icon::Check, check.center(), 18.0, color);
        }
        if check_response.on_hover_text(label).clicked() {
            self.actions.push(Action::SetPlayed(episode.id.clone(), !played));
        } else if response.clicked() {
            self.actions.push(Action::Play { item: episode.clone(), from_start: false });
        }
    }
}

fn message(ui: &Ui, text: &str) {
    ui.painter().text(ui.max_rect().center(), Align2::CENTER_CENTER, text, theme::font(16.0), theme::get().muted);
}

fn play_button(ui: &mut Ui, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::font(16.0), theme::get().on_accent);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 64.0, 42.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let fill =
        if response.hovered() { theme::get().accent.lerp_to_gamma(Color32::WHITE, 0.15) } else { theme::get().accent };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS, fill);
    if response.has_focus() {
        icons::focus_ring(painter, rect.expand(2.0), f32::from(theme::RADIUS));
    }
    icons::paint(painter, Icon::Play, rect.left_center() + vec2(25.0, 0.0), 17.0, theme::get().on_accent);
    painter.galley(pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0), galley, theme::get().on_accent);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn toggle(ui: &mut Ui, icon: Icon, on: bool, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, label));
    let fill = if response.hovered() { theme::get().surface_hover } else { theme::get().surface };
    ui.painter().rect_filled(rect, theme::RADIUS, fill);
    if response.has_focus() {
        icons::focus_ring(ui.painter(), rect, f32::from(theme::RADIUS));
    }
    icons::paint(ui.painter(), icon, rect.center(), 19.0, if on { theme::get().accent } else { theme::get().text });
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label)
}
