//! Building blocks shared by the pages and the player.

use super::icons::{self, Icon};
use crate::api::{ImageRef, Item};
use crate::app::Action;
use crate::images::Images;
use crate::theme;
use egui::{
    self, Align2, Color32, CursorIcon, Id, Mesh, Painter, Pos2, Rect, Response, Role, Sense, Shape, Ui, Vec2,
    WidgetInfo, epaint::RectShape, pos2, text::LayoutJob, vec2,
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

/// Colors go clockwise from the top left.
pub fn gradient(rect: Rect, colors: [Color32; 4]) -> Shape {
    let mut mesh = Mesh::default();
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    for (corner, color) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Shape::mesh(mesh)
}

/// For the page. Quiet until it's pointed at.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let c = theme::get();
    icon_button_with(ui, icon, vec2(30.0, 30.0), label, [c.muted, c.text], Color32::TRANSPARENT)
}

/// `colors` are the normal one and the one while it's pointed at.
pub fn icon_button_with(
    ui: &mut Ui,
    icon: Icon,
    size: Vec2,
    label: &str,
    colors: [Color32; 2],
    fill: Color32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let hot = response.hovered() || response.has_focus();
    let radius = theme::radius(7.0);
    ui.painter().rect_filled(rect, radius, fill);
    if hot {
        ui.painter().rect_filled(rect, radius, colors[1].gamma_multiply(0.1));
    }
    if response.has_focus() {
        icons::focus_ring(ui.painter(), rect.shrink(1.0), radius);
    }
    let icon_size = if size.y < 26.0 { 14.0 } else { 18.0 };
    icons::paint(ui.painter(), icon, rect.center(), icon_size, colors[usize::from(hot)]);
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label)
}

/// A button in the accent color, for the main thing to do.
pub fn main_button(ui: &mut Ui, icon: Option<Icon>, label: &str) -> Response {
    let c = theme::get();
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::font(13.5), c.on_accent);
    let space = if icon.is_some() { 22.0 } else { 0.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + space + 28.0, 32.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let fill = if response.hovered() { c.accent.lerp_to_gamma(Color32::WHITE, 0.15) } else { c.accent };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::radius(7.0), fill);
    if response.has_focus() {
        icons::focus_ring(painter, rect.expand(2.0), theme::radius(9.0));
    }
    if let Some(icon) = icon {
        icons::paint(painter, icon, rect.left_center() + vec2(21.0, 0.0), 14.0, c.on_accent);
    }
    let text = pos2(rect.left() + 14.0 + space, rect.center().y - galley.size().y / 2.0);
    painter.galley(text, galley, c.on_accent);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A row of options of which one is chosen. Returns the one that was clicked.
pub fn segments(ui: &mut Ui, labels: &[&str], current: usize) -> Option<usize> {
    let c = theme::get();
    let mut clicked = None;
    egui::Frame::new().fill(c.button).corner_radius(c.radius(8.0)).inner_margin(3.0).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            for (i, label) in labels.iter().enumerate() {
                let color = if i == current { c.text } else { c.muted };
                let galley = ui.painter().layout_no_wrap((*label).to_owned(), theme::font(13.5), color);
                let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 22.0, 26.0), Sense::click());
                response.widget_info(|| WidgetInfo::selected(Role::Tab, true, i == current, *label));
                if i == current {
                    let fill = c.bg.lerp_to_gamma(c.accent, 0.34);
                    ui.painter().rect_filled(rect, c.radius(6.0), fill);
                } else if response.hovered() {
                    ui.painter().rect_filled(rect, c.radius(6.0), c.text.gamma_multiply(0.06));
                }
                if response.has_focus() {
                    icons::focus_ring(ui.painter(), rect.shrink(1.0), c.radius(6.0));
                }
                ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
        });
    });
    clicked.filter(|i| *i != current)
}

/// Returns whether it was switched.
pub fn switch(ui: &mut Ui, on: bool, label: &str) -> bool {
    let c = theme::get();
    let galley = ui.painter().layout(label.to_owned(), theme::font(13.5), c.text, ui.available_width() - 42.0);
    let size = vec2(42.0 + galley.size().x, galley.size().y.max(20.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, label));
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - 9.0), vec2(32.0, 18.0));
    let (fill, knob, x) =
        if on { (c.accent, c.on_accent, track.right() - 9.0) } else { (c.border, c.muted, track.left() + 9.0) };
    ui.painter().rect_filled(track, c.radius(9.0), fill);
    if response.has_focus() {
        icons::focus_ring(ui.painter(), track, c.radius(9.0));
    }
    let knob_rect = Rect::from_center_size(pos2(x, track.center().y), vec2(12.0, 12.0));
    ui.painter().rect_filled(knob_rect, c.radius(6.0), knob);
    ui.painter().galley(pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0), galley, c.text);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Text that opens something when it's clicked.
pub fn link(ui: &mut Ui, label: &str, color: Color32) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::font(13.5), color);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));
    ui.painter().galley(rect.min, galley, color);
    if response.hovered() || response.has_focus() {
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, egui::Stroke::new(1.0, color));
    }
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Draws an image cropped to fill `rect`, over a placeholder that shows until
/// it has loaded.
pub fn image(ui: &Ui, images: &mut Images, image: Option<&ImageRef>, rect: Rect, radius: f32, fallback: &str) {
    let (painter, radius) = (ui.painter(), theme::radius(radius));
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
pub fn cover(image: egui::Vec2, target: egui::Vec2) -> Rect {
    let scale = (target.x / image.x).max(target.y / image.y);
    let visible = target / (image * scale);
    Rect::from_center_size(pos2(0.5, 0.5), visible)
}

pub fn progress_bar(painter: &Painter, image: Rect, progress: f32) {
    let bar = Rect::from_min_max(image.left_bottom() + vec2(8.0, -12.0), image.right_bottom() - vec2(8.0, 8.0));
    let radius = theme::radius(2.0);
    painter.rect_filled(bar, radius, Color32::from_black_alpha(170));
    let filled = bar.with_max_x(bar.left() + bar.width() * progress.clamp(0.0, 1.0));
    painter.rect_filled(filled, radius, theme::player().accent);
}

/// A tick if watched, or the number of episodes left.
pub fn watched_badge(painter: &Painter, image: Rect, item: &Item) {
    let c = theme::player();
    let count = item.user_data.unplayed_item_count.filter(|n| *n > 0 && !item.user_data.played);
    if !item.user_data.played && count.is_none() {
        return;
    }
    let text = count.map_or_else(String::new, |count| count.to_string());
    let galley = painter.layout_no_wrap(text, theme::font(12.0), c.accent);
    let size = vec2((galley.size().x + 12.0).max(24.0), 24.0);
    let pill = Align2::RIGHT_TOP.anchor_size(image.right_top() + vec2(-5.0, 5.0), size);
    painter.rect_filled(pill, c.radius(12.0), c.bg.lerp_to_gamma(c.text, 0.04));
    if count.is_some() {
        painter.galley(pill.center() - galley.size() / 2.0, galley, c.accent);
    } else {
        icons::paint(painter, Icon::Check, pill.center(), 14.0, c.accent);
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
        self.image_height(width) + 43.0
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
    image(ui, images, source.as_ref(), image_rect, 8.0, title);

    let painter = ui.painter();
    if let Some(progress) = item.progress() {
        progress_bar(painter, image_rect, progress);
    }
    watched_badge(painter, image_rect, item);

    let c = theme::get();
    let mut play = false;
    if response.hovered() || response.has_focus() {
        painter.rect_filled(image_rect, c.radius(8.0), Color32::from_black_alpha(70));
        icons::focus_ring(painter, image_rect.expand(2.0), c.radius(10.0));
        if item.is_playable() {
            let center = image_rect.center();
            let over = response.hover_pos().is_some_and(|p| p.distance(center) < 24.0);
            let fill = if over { c.accent } else { Color32::from_black_alpha(190) };
            painter.circle_filled(center, 22.0, fill);
            let color = if over { c.on_accent } else { theme::ON_DARK };
            icons::paint(painter, Icon::Play, center + vec2(1.0, 0.0), 18.0, color);
            play = over;
        }
    }
    let text = image_rect.left_bottom() + vec2(0.0, 6.0);
    text_line(painter, text, title, 13.5, c.text, rect.width());
    text_line(painter, text + vec2(0.0, 18.0), &subtitle, 12.5, c.muted, rect.width());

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
