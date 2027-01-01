//! Building blocks shared by the pages and the player.

use super::icons::{self, Icon};
use crate::api::{ImageRef, Item};
use crate::app::Action;
use crate::images::Images;
use crate::theme;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Mesh, Painter, Pos2, Rect, Response, Role, Sense, Shape, Ui, WidgetInfo,
    epaint::RectShape, pos2, text::LayoutJob, vec2,
};

/// Draws one line of text, cut off with "…" at `max_width`.
pub fn text_line(painter: &Painter, pos: Pos2, text: &str, size: f32, color: Color32, max_width: f32) -> Rect {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), theme::font(size), color);
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    let rect = Rect::from_min_size(pos, galley.size());
    painter.galley(pos, galley, color);
    rect
}

pub fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    gradient(painter, rect, [top, top, bottom, bottom]);
}

pub fn horizontal_gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    gradient(painter, rect, [left, right, right, left]);
}

/// Colors go clockwise from the top left.
fn gradient(painter: &Painter, rect: Rect, colors: [Color32; 4]) {
    let mut mesh = Mesh::default();
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    for (corner, color) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size + 18.0, size + 18.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let hot = response.hovered() || response.has_focus();
    if hot {
        ui.painter().rect_filled(rect, theme::RADIUS, ui.visuals().text_color().gamma_multiply(0.1));
    }
    if response.has_focus() {
        icons::focus_ring(ui.painter(), rect.shrink(1.0), f32::from(theme::RADIUS));
    }
    let color = ui.visuals().text_color().gamma_multiply(if ui.is_enabled() { 1.0 } else { 0.4 });
    icons::paint(ui.painter(), icon, rect.center(), size, color);
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label)
}

/// Draws an image cropped to fill `rect`, over a placeholder that shows until
/// it has loaded.
pub fn image(ui: &Ui, images: &mut Images, image: Option<&ImageRef>, rect: Rect, radius: u8, fallback: &str) {
    let painter = ui.painter();
    let loaded = image.and_then(|image| images.get(ui, image, rect.width()));
    if loaded.is_none_or(|(_, _, opacity)| opacity < 1.0) {
        painter.rect_filled(rect, radius, theme::get().surface);
    }
    match loaded {
        Some((texture, size, opacity)) => {
            let tint = Color32::WHITE.gamma_multiply(opacity);
            painter.add(RectShape::filled(rect, radius, tint).with_texture(texture, cover(size, rect.size())));
        }
        None if image.is_none() => {
            let font = theme::font(14.0);
            let galley = painter.layout(fallback.to_owned(), font, theme::get().muted, rect.width() - 16.0);
            let pos = rect.center() - galley.size() / 2.0;
            painter.with_clip_rect(rect).galley(pos, galley, theme::get().muted);
        }
        None => {}
    }
}

/// Texture coordinates that fill `target` without distorting the image.
fn cover(image: egui::Vec2, target: egui::Vec2) -> Rect {
    let scale = (target.x / image.x).max(target.y / image.y);
    let visible = target / (image * scale);
    Rect::from_center_size(pos2(0.5, 0.5), visible)
}

pub fn progress_bar(painter: &Painter, image: Rect, progress: f32) {
    let bar = Rect::from_min_max(
        pos2(image.left() + 8.0, image.bottom() - 12.0),
        pos2(image.right() - 8.0, image.bottom() - 8.0),
    );
    painter.rect_filled(bar, 2.0, Color32::from_black_alpha(170));
    let mut filled = bar;
    filled.set_width(bar.width() * progress.clamp(0.0, 1.0));
    painter.rect_filled(filled, 2.0, theme::get().accent_on_dark);
}

/// A tick if watched, or the number of episodes left.
pub fn watched_badge(painter: &Painter, image: Rect, item: &Item) {
    let corner = image.right_top() + vec2(-18.0, 18.0);
    if item.user_data.played {
        painter.circle_filled(corner, 11.0, Color32::from_black_alpha(190));
        icons::paint(painter, Icon::Check, corner, 13.0, theme::get().accent_on_dark);
    } else if let Some(count) = item.user_data.unplayed_item_count.filter(|n| *n > 0) {
        let galley = painter.layout_no_wrap(count.to_string(), theme::font(12.0), theme::ON_DARK);
        let size = vec2(galley.size().x + 12.0, 21.0).max(vec2(21.0, 21.0));
        let pill = Align2::RIGHT_TOP.anchor_size(image.right_top() + vec2(-7.0, 7.0), size);
        painter.rect_filled(pill, 10.5, Color32::from_black_alpha(190));
        painter.galley(pill.center() - galley.size() / 2.0, galley, theme::ON_DARK);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum CardShape {
    Poster,
    Wide,
}

impl CardShape {
    /// Height of the whole card, including its two lines of text.
    pub fn height(self, width: f32) -> f32 {
        self.image_height(width) + 46.0
    }

    fn image_height(self, width: f32) -> f32 {
        match self {
            Self::Poster => width * 1.5,
            Self::Wide => width * 9.0 / 16.0,
        }
    }
}

fn subtitle(item: &Item) -> String {
    match item.kind.as_str() {
        "Episode" => match item.episode_code() {
            Some(code) => format!("{code} · {}", item.name),
            None => item.name.clone(),
        },
        "Season" => item.name.clone(),
        _ => item.production_year.map(|year| year.to_string()).unwrap_or_default(),
    }
}

pub fn card(
    ui: &Ui,
    images: &mut Images,
    actions: &mut Vec<Action>,
    item: &Item,
    rect: Rect,
    shape: CardShape,
    id: Id,
) {
    let response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let title = item.series_name.as_deref().unwrap_or(&item.name);
    let subtitle = subtitle(item);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{title} {subtitle}")));

    let image_rect = Rect::from_min_size(rect.min, vec2(rect.width(), shape.image_height(rect.width())));
    let source = match shape {
        CardShape::Poster => ImageRef::poster(item),
        CardShape::Wide => ImageRef::wide(item),
    };
    image(ui, images, source.as_ref(), image_rect, theme::RADIUS, title);

    let painter = ui.painter();
    if let Some(progress) = item.progress() {
        progress_bar(painter, image_rect, progress);
    }
    watched_badge(painter, image_rect, item);

    let mut play = false;
    if response.hovered() || response.has_focus() {
        painter.rect_filled(image_rect, theme::RADIUS, Color32::from_black_alpha(70));
        icons::focus_ring(painter, image_rect, f32::from(theme::RADIUS));
        if item.is_playable() {
            let center = image_rect.center();
            let over = response.hover_pos().is_some_and(|p| p.distance(center) < 26.0);
            let fill = if over { theme::get().accent } else { Color32::from_black_alpha(190) };
            painter.circle_filled(center, 24.0, fill);
            let color = if over { theme::get().on_accent } else { theme::ON_DARK };
            icons::paint(painter, Icon::Play, center + vec2(1.0, 0.0), 22.0, color);
            play = over;
        }
    }
    let text = image_rect.left_bottom() + vec2(1.0, 7.0);
    text_line(painter, text, title, 14.0, theme::get().text, rect.width() - 2.0);
    text_line(painter, text + vec2(0.0, 18.0), &subtitle, 12.5, theme::get().muted, rect.width() - 2.0);

    if response.clicked() {
        actions.push(if play {
            Action::Play { item: item.clone(), from_start: false }
        } else {
            Action::Open(item.clone())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_crops_the_longer_side() {
        // A wide image in a square shows its full height and half its width.
        let uv = cover(vec2(200.0, 100.0), vec2(50.0, 50.0));
        assert_eq!(uv, Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0)));
    }
}
