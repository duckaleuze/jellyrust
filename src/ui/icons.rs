//! Icons drawn as shapes, so they stay sharp at any scale.

use crate::theme;
use egui::epaint::CubicBezierShape;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Home,
    Movies,
    Shows,
    Collections,
    Videos,
    Music,
    Folder,
    Person,
    Settings,
    Search,
    Refresh,
    Play,
    Pause,
    Previous,
    Next,
    Volume(f32),
    Fullscreen,
    ExitFullscreen,
    Left,
    Right,
    Check,
    /// Filled in or not.
    Heart(bool),
    Star,
    Subtitles,
    Audio,
}

/// Draws on a grid of 20x20.
struct Pen<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
    stroke: Stroke,
}

impl Pen<'_> {
    fn at(&self, (x, y): (f32, f32)) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn points(&self, points: &[(f32, f32)]) -> Vec<Pos2> {
        points.iter().map(|p| self.at(*p)).collect()
    }

    /// With round ends.
    fn path(&self, points: Vec<Pos2>) {
        for end in [points.first(), points.last()].into_iter().flatten() {
            self.painter.circle_filled(*end, self.stroke.width / 2.0, self.stroke.color);
        }
        self.painter.add(Shape::line(points, self.stroke));
    }

    fn line(&self, points: &[(f32, f32)]) {
        self.path(self.points(points));
    }

    fn outline(&self, points: &[(f32, f32)]) {
        self.painter.add(Shape::closed_line(self.points(points), self.stroke));
    }

    fn fill(&self, points: &[(f32, f32)]) {
        self.painter.add(Shape::convex_polygon(self.points(points), self.stroke.color, Stroke::NONE));
    }

    fn circle(&self, center: (f32, f32), radius: f32) {
        self.painter.circle_stroke(self.at(center), radius * self.scale, self.stroke);
    }

    fn dot(&self, center: (f32, f32), radius: f32) {
        self.painter.circle_filled(self.at(center), radius * self.scale, self.stroke.color);
    }

    fn rect(&self, min: (f32, f32), max: (f32, f32)) {
        let rect = Rect::from_min_max(self.at(min), self.at(max));
        self.painter.rect_stroke(rect, 2.0 * self.scale, self.stroke, StrokeKind::Middle);
    }

    /// Angles in degrees, clockwise from the right.
    fn arc(&self, center: (f32, f32), radius: f32, from: f32, to: f32) {
        let steps = 20;
        let points = (0..=steps).map(|i| {
            let (sin, cos) = (from + (to - from) * i as f32 / steps as f32).to_radians().sin_cos();
            self.at((center.0 + cos * radius, center.1 + sin * radius))
        });
        self.path(points.collect());
    }

    /// Curves that start where the one before ended.
    fn curves(&self, start: (f32, f32), curves: &[[(f32, f32); 3]]) {
        let mut points = vec![self.at(start)];
        for [a, b, end] in curves {
            let from = *points.last().unwrap_or(&Pos2::ZERO);
            let curve = [from, self.at(*a), self.at(*b), self.at(*end)];
            let shape = CubicBezierShape::from_points_stroke(curve, false, Color32::TRANSPARENT, Stroke::NONE);
            points.extend(shape.flatten(Some(0.05)).into_iter().skip(1));
        }
        self.path(points);
    }
}

pub fn paint(painter: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let scale = size / 20.0;
    let origin = center - vec2(size, size) / 2.0;
    let mut pen = Pen { painter, origin, scale, stroke: Stroke::new(1.6 * scale, color) };
    match icon {
        Icon::Home => pen.outline(&[
            (3.0, 9.5),
            (10.0, 3.0),
            (17.0, 9.5),
            (17.0, 17.0),
            (12.0, 17.0),
            (12.0, 12.0),
            (8.0, 12.0),
            (8.0, 17.0),
            (3.0, 17.0),
        ]),
        Icon::Movies => {
            pen.rect((2.5, 4.0), (17.5, 16.0));
            for (x, edge) in [(6.0, 2.5), (14.0, 17.5)] {
                pen.line(&[(x, 4.0), (x, 16.0)]);
                pen.line(&[(x, 8.0), (edge, 8.0)]);
                pen.line(&[(x, 12.0), (edge, 12.0)]);
            }
        }
        Icon::Shows => {
            pen.rect((2.5, 6.0), (17.5, 16.5));
            pen.line(&[(7.0, 2.5), (10.0, 6.0), (13.0, 2.5)]);
        }
        Icon::Collections => {
            pen.rect((2.5, 8.0), (17.5, 17.0));
            pen.line(&[(4.5, 5.2), (15.5, 5.2)]);
            pen.line(&[(6.5, 2.5), (13.5, 2.5)]);
        }
        Icon::Videos => {
            pen.rect((2.5, 5.0), (12.5, 15.0));
            pen.outline(&[(12.5, 9.0), (17.5, 6.0), (17.5, 14.0), (12.5, 11.0)]);
        }
        Icon::Music => {
            pen.circle((5.5, 15.0), 2.4);
            pen.circle((14.0, 13.5), 2.4);
            pen.line(&[(7.9, 15.0), (7.9, 4.5), (16.4, 3.0), (16.4, 13.5)]);
        }
        Icon::Folder => {
            pen.outline(&[(2.5, 4.5), (8.0, 4.5), (10.0, 7.0), (17.5, 7.0), (17.5, 16.0), (2.5, 16.0)]);
        }
        Icon::Person => {
            pen.circle((10.0, 6.5), 3.5);
            pen.curves(
                (3.5, 17.5),
                &[[(4.1, 13.9), (6.5, 12.5), (10.0, 12.5)], [(13.5, 12.5), (15.9, 13.9), (16.5, 17.5)]],
            );
        }
        Icon::Settings => {
            for (y, knob) in [(5.0, 11.0), (10.0, 7.0), (15.0, 13.0)] {
                pen.line(&[(3.0, y), (knob - 2.7, y)]);
                pen.line(&[(knob + 2.7, y), (17.0, y)]);
                pen.circle((knob, y), 2.0);
            }
        }
        Icon::Search => {
            pen.circle((8.5, 8.5), 5.5);
            pen.line(&[(12.5, 12.5), (17.0, 17.0)]);
        }
        Icon::Refresh => {
            pen.arc((10.0, 10.0), 6.5, 0.0, 314.0);
            pen.line(&[(16.5, 2.5), (16.5, 6.5), (12.5, 6.5)]);
        }
        Icon::Play => pen.fill(&[(5.0, 3.0), (16.5, 10.0), (5.0, 17.0)]),
        Icon::Pause => {
            pen.stroke.width *= 1.9;
            pen.line(&[(6.5, 4.5), (6.5, 15.5)]);
            pen.line(&[(13.5, 4.5), (13.5, 15.5)]);
        }
        Icon::Previous => {
            pen.fill(&[(16.0, 4.0), (16.0, 16.0), (6.5, 10.0)]);
            pen.line(&[(4.5, 4.8), (4.5, 15.2)]);
        }
        Icon::Next => {
            pen.fill(&[(4.0, 4.0), (13.5, 10.0), (4.0, 16.0)]);
            pen.line(&[(15.5, 4.8), (15.5, 15.2)]);
        }
        Icon::Volume(level) => {
            pen.outline(&[(3.0, 8.0), (6.0, 8.0), (10.0, 4.5), (10.0, 15.5), (6.0, 12.0), (3.0, 12.0)]);
            if level <= 0.0 {
                pen.line(&[(13.0, 8.0), (17.0, 12.0)]);
                pen.line(&[(17.0, 8.0), (13.0, 12.0)]);
            } else {
                pen.arc((10.5, 10.0), 3.5, -45.0, 45.0);
                if level > 50.0 {
                    pen.arc((10.4, 10.0), 7.0, -45.0, 45.0);
                }
            }
        }
        Icon::Fullscreen | Icon::ExitFullscreen => {
            // Corner brackets, pointing outwards or inwards.
            let (tip, arm) = if icon == Icon::Fullscreen { (7.0, 2.5) } else { (2.5, 7.0) };
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let at = |across: f32, down: f32| (10.0 + x * across, 10.0 + y * down);
                pen.line(&[at(arm, tip), at(tip, tip), at(tip, arm)]);
            }
        }
        Icon::Left => pen.line(&[(12.0, 4.0), (6.0, 10.0), (12.0, 16.0)]),
        Icon::Right => pen.line(&[(8.0, 4.0), (14.0, 10.0), (8.0, 16.0)]),
        Icon::Check => {
            pen.stroke.width *= 1.2;
            pen.line(&[(4.0, 10.5), (8.0, 14.5), (16.0, 5.5)]);
        }
        Icon::Heart(filled) => {
            if filled {
                pen.dot((6.6, 7.4), 3.6);
                pen.dot((13.4, 7.4), 3.6);
                pen.fill(&[(3.5, 9.3), (10.0, 6.5), (16.5, 9.3), (10.0, 16.5)]);
            }
            pen.curves(
                (10.0, 16.5),
                &[
                    [(10.0, 16.5), (3.0, 12.5), (3.0, 7.7)],
                    [(3.0, 3.5), (8.5, 3.0), (10.0, 6.5)],
                    [(11.5, 3.0), (17.0, 3.5), (17.0, 7.7)],
                    [(17.0, 12.5), (10.0, 16.5), (10.0, 16.5)],
                ],
            );
        }
        Icon::Star => {
            let spike = |i: i32, radius: f32| {
                let (sin, cos) = (i as f32 * 36.0 - 90.0).to_radians().sin_cos();
                (10.0 + cos * radius, 10.0 + sin * radius)
            };
            for i in 0..5 {
                pen.fill(&[(10.0, 10.0), spike(i * 2 - 1, 3.5), spike(i * 2, 8.3), spike(i * 2 + 1, 3.5)]);
            }
        }
        Icon::Subtitles => {
            pen.rect((2.5, 4.0), (17.5, 16.0));
            pen.arc((7.1, 10.0), 2.0, -45.0, -315.0);
            pen.arc((13.1, 10.0), 2.0, -45.0, -315.0);
        }
        Icon::Audio => {
            for (x, half) in [(4.0, 2.0), (8.0, 5.5), (12.0, 3.0), (16.0, 1.5)] {
                pen.line(&[(x, 10.0 - half), (x, 10.0 + half)]);
            }
        }
    }
}

/// The focus ring for widgets that are drawn by hand.
pub fn focus_ring(painter: &Painter, rect: Rect, radius: CornerRadius) {
    painter.rect_stroke(rect, radius, Stroke::new(2.0, theme::get().accent), StrokeKind::Outside);
}

/// Jellyrust's own icon, made from `assets/jellyrust.svg`. The file has the picture on
/// the left and how opaque it is on the right, because JPEG can't have transparency.
pub fn logo(ui: &egui::Ui, rect: Rect) {
    let pixels = (rect.width() * ui.pixels_per_point()).round().max(1.0) as usize;
    let id = egui::Id::unique(("logo", pixels));
    let texture = ui.data(|data| data.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let image = shrink(&crate::images::decode(include_bytes!("../../assets/logo.jpg"))?, pixels);
        let texture = ui.ctx().load_texture("logo", image, egui::TextureOptions::LINEAR);
        ui.data_mut(|data| data.insert_temp(id, texture.clone()));
        Some(texture)
    });
    if let Some(texture) = texture {
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(texture.id(), rect, all, Color32::WHITE);
    }
}

/// Averages the pixels that end up in the same place. Graphics cards skip most of them.
fn shrink(file: &egui::ColorImage, size: usize) -> egui::ColorImage {
    let side = file.height();
    let size = size.min(side);
    let range = |i: usize| i * side / size..((i + 1) * side).div_ceil(size);
    let mut pixels = Vec::with_capacity(size * size);
    for (y, x) in (0..size).flat_map(|y| (0..size).map(move |x| (y, x))) {
        let mut sum = [0_u32; 4];
        for row in range(y) {
            for column in range(x) {
                let color = file.pixels()[row * file.width() + column];
                let opacity = file.pixels()[row * file.width() + side + column];
                let parts = [color.r(), color.g(), color.b(), opacity.r()];
                sum.iter_mut().zip(parts).for_each(|(sum, part)| *sum += u32::from(part));
            }
        }
        let count = (range(y).len() * range(x).len()) as u32;
        let [r, g, b, a] = sum.map(|sum| (sum / count) as u8);
        pixels.push(Color32::from_rgba_premultiplied(r.min(a), g.min(a), b.min(a), a));
    }
    egui::ColorImage::new([size, size], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_loads() {
        let file = crate::images::decode(include_bytes!("../../assets/logo.jpg")).unwrap();
        assert_eq!((file.width(), file.height()), (320, 160));
        for size in [36, 45, 152, 500] {
            let logo = shrink(&file, size);
            assert_eq!(logo.pixels().len(), size.min(160).pow(2));
            let middle = logo.height() / 2 * logo.width() + logo.width() / 2;
            assert!(logo.pixels()[0].a() < 5 && logo.pixels()[middle].a() > 250);
        }
    }
}
