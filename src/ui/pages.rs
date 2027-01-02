//! Home, libraries, search and detail pages.

use super::icons::{self, Icon};
use super::widgets::{
    CardShape, card, cover, gradient, icon_button_with, image, main_button, progress_bar, segments, text_line,
};
use super::{clock, duration};
use crate::api::{ImageRef, Item};
use crate::app::{Action, PAGE_SIZE, Route, Store};
use crate::images::Images;
use crate::theme::{self, MARGIN};
use egui::{
    self, Align2, Button, Color32, CornerRadius, CursorIcon, Id, Rect, RichText, Role, ScrollArea, Sense, Shape,
    Spinner, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, epaint::RectShape, pos2, vec2,
};

const GAP: f32 = 16.0;
const POSTER_WIDTH: f32 = 154.0;
/// At least, in a grid, where they grow to fill the width.
const GRID_POSTER_WIDTH: f32 = 132.0;
const GRID_GAP: f32 = 14.0;
const WIDE_WIDTH: f32 = 242.0;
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
        let button = Rect::from_center_size(center + vec2(0.0, 14.0), vec2(110.0, 32.0));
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
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let line = line.shrink2(vec2(MARGIN, 0.0));
        let at = pos2(line.left(), line.center().y - 8.0);
        text_line(ui.painter(), at, title, 15.0, theme::get().section, line.width() - 80.0);
        if overflows {
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(line).layout(layout), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let step = (ui.clip_rect().width() - MARGIN * 2.0).max(width);
                let colors = [theme::get().muted, theme::get().text];
                let mut arrow = |icon, label| {
                    icon_button_with(ui, icon, vec2(26.0, 24.0), label, colors, Color32::TRANSPARENT).clicked()
                };
                if arrow(Icon::Right, "Scroll right") {
                    scroll = -step;
                }
                if arrow(Icon::Left, "Scroll left") {
                    scroll = step;
                }
            });
        }
        ScrollArea::horizontal()
            .id_salt(title)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                if scroll != 0.0 {
                    ui.scroll_with_delta(vec2(scroll, 0.0));
                }
                let (area, _) = ui.allocate_exact_size(vec2(content, shape.height(width) + 8.0), Sense::hover());
                for (i, item) in items.iter().enumerate() {
                    let min = area.min + vec2(MARGIN + i as f32 * (width + GAP), 5.0);
                    let rect = Rect::from_min_size(min, vec2(width, shape.height(width)));
                    if ui.is_rect_visible(rect) {
                        card(ui, self.images, self.actions, item, rect, shape, Id::unique((title, i)));
                    }
                }
            });
        ui.add_space(4.0);
    }

    // ---------------------------------------------------------------- grids

    pub fn library(&mut self, ui: &mut Ui, id: &str) {
        let store = self.store;
        let Some(library) = store.libraries.get(id) else {
            return self.placeholder(ui, store.error.as_deref());
        };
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
            let columns = (((available + GRID_GAP) / (GRID_POSTER_WIDTH + GRID_GAP)) as usize).max(1);
            let width = (available - GRID_GAP * (columns - 1) as f32) / columns as f32;
            let height = CardShape::Poster.height(width) + GAP;
            let rows = total.div_ceil(columns).min(MAX_ROWS);
            ui.set_height(rows as f32 * height + MARGIN);

            let origin = ui.min_rect().min + vec2(MARGIN, 6.0);
            let first = (viewport.top() / height).max(0.0) as usize;
            let last = ((viewport.bottom() / height).max(0.0) as usize + 1).min(rows);
            for index in first * columns..(last * columns).min(total) {
                let (row, column) = (index / columns, index % columns);
                let min = origin + vec2(column as f32 * (width + GRID_GAP), row as f32 * height);
                let rect = Rect::from_min_size(min, vec2(width, height - GAP));
                if let Some(item) = item(index) {
                    card(ui, self.images, self.actions, item, rect, CardShape::Poster, Id::unique(("grid", index)));
                } else {
                    let image = Rect::from_min_size(min, vec2(width, width * 1.5));
                    ui.painter().rect_filled(image, theme::radius(8.0), theme::get().surface);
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
            let seasons = store.seasons.get(id).map(Vec::as_slice).unwrap_or_default();
            if !seasons.is_empty() {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(MARGIN);
                    self.seasons(ui, id, seasons, season, episodes.map(Vec::len));
                    ui.add_space(MARGIN);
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
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.0), Sense::hover());
                    Spinner::new()
                        .color(theme::get().muted)
                        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(28.0, 28.0)));
                }
            }
            ui.add_space(MARGIN);
        });
    }

    /// The name of the season, or a choice if there are several.
    fn seasons(&mut self, ui: &mut Ui, series: &str, seasons: &[Item], current: Option<&str>, episodes: Option<usize>) {
        if let [only] = seasons {
            let count = episodes.map(|count| format!(" ({count})")).unwrap_or_default();
            let text = RichText::new(format!("{}{count}", only.name)).size(15.0);
            ui.label(text.color(theme::get().section));
            return;
        }
        let names: Vec<&str> = seasons.iter().map(|season| season.name.as_str()).collect();
        let selected = seasons.iter().position(|season| current == Some(&season.id)).unwrap_or(usize::MAX);
        if let Some(i) = segments(ui, &names, selected) {
            let season = Some(seasons[i].id.clone());
            self.actions.push(Action::Go(Route::Series { id: series.to_owned(), season }));
        }
    }

    /// Backdrop, poster, description and buttons. `play` is what the main
    /// button starts.
    fn hero(&mut self, ui: &mut Ui, item: &Item, play: Option<&Item>) {
        const PADDING: f32 = 16.0;
        const POSTER: egui::Vec2 = vec2(175.0, 262.0);
        let c = theme::get();
        let min = ui.cursor().min + vec2(MARGIN, 2.0);
        let width = ui.available_width() - MARGIN * 2.0;
        // Drawn once the text on top of it has been laid out, because it's as tall as that.
        let background = ui.painter().add(Shape::Noop);

        let wide = width > 620.0;
        let left = if wide { POSTER.x + 22.0 } else { 0.0 };
        let text = Rect::from_min_size(
            min + vec2(PADDING + left, PADDING),
            vec2((width - PADDING * 2.0 - left).min(600.0), f32::INFINITY),
        );
        let text = ui.scope_builder(UiBuilder::new().max_rect(text), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
            self.description(ui, item, play);
        });
        let least = if wide { POSTER.y } else { 0.0 };
        let height = text.response.rect.height().max(least) + PADDING * 2.0;
        let panel = Rect::from_min_size(min, vec2(width, height));

        let radius = c.radius(10.0);
        let mut shapes = vec![RectShape::filled(panel, radius, c.surface).into()];
        if let Some(backdrop) = ImageRef::backdrop(item)
            && let Some((texture, size, opacity)) = self.images.get(ui, &backdrop, (width * 0.62).min(1280.0))
        {
            // On the right, fading into the panel on the left.
            let rect = panel.with_min_x(panel.right() - width * 0.62);
            let right = CornerRadius { nw: 0, sw: 0, ..radius };
            let tint = Color32::WHITE.gamma_multiply(opacity * 0.5);
            shapes.push(RectShape::filled(rect, right, tint).with_texture(texture, cover(size, rect.size())).into());
            let fade = rect.with_max_x(rect.left() + rect.width() * 0.75);
            let clear = c.surface.gamma_multiply(0.0);
            shapes.push(gradient(fade.expand2(vec2(1.0, 0.0)), [c.surface, clear, clear, c.surface]));
        }
        shapes.push(Shape::rect_stroke(panel, radius, Stroke::new(1.0, c.line), StrokeKind::Inside));
        ui.painter().set(background, Shape::Vec(shapes));
        if wide {
            let poster = ImageRef::poster(item);
            let rect = Rect::from_min_size(min + vec2(PADDING, PADDING), POSTER);
            image(ui, self.images, poster.as_ref(), rect, 8.0, &item.name);
        }
        ui.advance_cursor_after_rect(panel);
    }

    fn description(&mut self, ui: &mut Ui, item: &Item, play: Option<&Item>) {
        let c = theme::get();
        ui.label(RichText::new(&item.name).size(26.0));
        let button_height = std::mem::replace(&mut ui.spacing_mut().interact_size.y, 18.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let facts = [
                item.production_year.map(|year| year.to_string()),
                item.run_time_ticks.filter(|_| item.is_playable()).map(duration),
                item.official_rating.clone(),
            ];
            for fact in facts.into_iter().flatten() {
                ui.label(RichText::new(fact).color(c.muted));
            }
            if let Some(rating) = item.community_rating {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    icons::paint(ui.painter(), Icon::Star, rect.center(), 15.0, c.warning);
                    ui.label(RichText::new(format!("{rating:.1}")).color(c.muted));
                });
            }
        });
        if !item.genres.is_empty() {
            ui.label(RichText::new(item.genres.join(", ")).color(c.muted));
        }
        ui.add_space(12.0);

        ui.spacing_mut().interact_size.y = button_height;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if let Some(play) = play {
                let resume = play.progress().is_some();
                let verb = if resume { "Resume" } else { "Play" };
                let label = match play.episode_code() {
                    Some(code) if play.id != item.id => format!("{verb} {code}"),
                    _ if resume => format!("Resume from {}", clock(play.resume_seconds())),
                    _ => verb.to_owned(),
                };
                if main_button(ui, Some(Icon::Play), &label).clicked() {
                    self.actions.push(Action::Play { item: play.clone(), from_start: false });
                }
                if resume && ui.button("Start over").clicked() {
                    self.actions.push(Action::Play { item: play.clone(), from_start: true });
                }
            }
            let data = &item.user_data;
            let label = if data.played { "Mark as unwatched" } else { "Mark as watched" };
            if toggle(ui, Icon::Check, data.played, label).clicked() {
                self.actions.push(Action::SetPlayed(item.id.clone(), !data.played));
            }
            let label = if data.is_favorite { "Remove from favorites" } else { "Add to favorites" };
            if toggle(ui, Icon::Heart(data.is_favorite), data.is_favorite, label).clicked() {
                self.actions.push(Action::SetFavorite(item.id.clone(), !data.is_favorite));
            }
        });
        if let Some(overview) = &item.overview {
            ui.add_space(12.0);
            ui.label(RichText::new(overview).line_height(Some(19.0)));
        }
    }

    fn episode(&mut self, ui: &mut Ui, episode: &Item) {
        const HEIGHT: f32 = 100.0;
        let c = theme::get();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT + 4.0), Sense::hover());
        if !ui.is_rect_visible(row) {
            return;
        }
        let row =
            Rect::from_min_size(row.min + vec2(MARGIN - 8.0, 0.0), vec2(row.width() - MARGIN * 2.0 + 16.0, HEIGHT));
        let response = ui.interact(row, Id::unique(("episode", &episode.id)), Sense::click());
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Play {}", episode.name)));
        // Sits on top of the row, so it has to be added after it.
        let check = Rect::from_center_size(pos2(row.right() - 27.0, row.center().y), vec2(36.0, 36.0));
        let check_response = ui.interact(check, response.id.with("played"), Sense::click());
        let check_response = check_response.on_hover_cursor(CursorIcon::PointingHand);

        let painter = ui.painter().clone();
        let hovered = response.hovered() || check_response.hovered() || response.has_focus();
        if hovered {
            painter.rect_filled(row, c.radius(10.0), c.bg.lerp_to_gamma(c.accent, 0.17));
        }
        if response.has_focus() {
            icons::focus_ring(&painter, row.shrink(2.0), c.radius(8.0));
        }

        let still = Rect::from_min_size(row.min + vec2(8.0, 8.0), vec2(150.0, 84.0));
        image(ui, self.images, ImageRef::wide(episode).as_ref(), still, 7.0, "");
        if let Some(progress) = episode.progress() {
            progress_bar(&painter, still, progress);
        }
        if hovered {
            painter.circle_filled(still.center(), 18.0, Color32::from_black_alpha(190));
            icons::paint(&painter, Icon::Play, still.center() + vec2(1.0, 0.0), 16.0, theme::ON_DARK);
        }

        // The text is centered as a whole.
        let left = still.right() + 16.0;
        let width = check.left() - left - 12.0;
        let overview = episode.overview.as_ref().map(|overview| {
            let width = width.clamp(0.0, 760.0);
            let mut job = egui::text::LayoutJob::simple(overview.clone(), theme::font(13.5), c.muted, width);
            job.wrap.max_rows = 2;
            painter.layout_job(job)
        });
        let minutes = episode.run_time_ticks.map(duration);
        let height = 21.0
            + if minutes.is_some() { 20.0 } else { 0.0 }
            + overview.as_ref().map_or(0.0, |overview| overview.size().y + 3.0);
        let mut at = pos2(left, row.center().y - height / 2.0);
        let title = match episode.index_number {
            Some(number) => format!("{number}. {}", episode.name),
            None => episode.name.clone(),
        };
        text_line(&painter, at, &title, 15.0, c.text, width);
        at.y += 21.0;
        if let Some(minutes) = minutes {
            text_line(&painter, at, &minutes, 13.5, c.muted, width);
            at.y += 20.0;
        }
        if let Some(overview) = overview {
            painter.galley(at + vec2(0.0, 1.0), overview, c.muted);
        }

        let played = episode.user_data.played;
        let label = if played { "Mark as unwatched" } else { "Mark as watched" };
        check_response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        if check_response.hovered() || check_response.has_focus() {
            painter.rect_filled(check, c.radius(8.0), c.text.gamma_multiply(0.1));
        }
        icons::paint(&painter, Icon::Check, check.center(), 18.0, if played { c.accent } else { c.muted });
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

fn toggle(ui: &mut Ui, icon: Icon, on: bool, label: &str) -> egui::Response {
    let c = theme::get();
    let color = if on { c.accent } else { c.text };
    icon_button_with(ui, icon, vec2(32.0, 32.0), label, [color, color], c.button)
}
