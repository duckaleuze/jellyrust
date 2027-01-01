//! Icons drawn as shapes, so they stay sharp at any scale.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Previous,
    Next,
    Volume(f32),
    Fullscreen,
    ExitFullscreen,
    Back,
    Left,
    Right,
    Check,
    Heart,
    Star,
    Subtitles,
    Audio,
    Settings,
}

pub fn paint(painter: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    // Coordinates are on a 24x24 grid centered at the origin.
    let p = |x: f32, y: f32| center + vec2(x * s, y * s);
    let bar = |x0: f32, y0: f32, x1: f32, y1: f32| {
        painter.rect_filled(Rect::from_two_pos(p(x0, y0), p(x1, y1)), s, color);
    };
    let fill = |points: Vec<Pos2>| {
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    let stroke = Stroke::new(2.0 * s, color);
    let line = |points: Vec<Pos2>| {
        painter.add(Shape::line(points, stroke));
    };
    match icon {
        Icon::Play => fill(vec![p(-6.0, -8.5), p(8.5, 0.0), p(-6.0, 8.5)]),
        Icon::Pause => {
            bar(-7.0, -8.0, -2.0, 8.0);
            bar(2.0, -8.0, 7.0, 8.0);
        }
        Icon::Previous => {
            fill(vec![p(7.0, -7.0), p(7.0, 7.0), p(-4.0, 0.0)]);
            bar(-7.0, -7.0, -4.5, 7.0);
        }
        Icon::Next => {
            fill(vec![p(-7.0, -7.0), p(4.0, 0.0), p(-7.0, 7.0)]);
            bar(4.5, -7.0, 7.0, 7.0);
        }
        Icon::Volume(level) => {
            bar(-10.0, -3.5, -5.0, 3.5);
            fill(vec![p(-6.5, -3.0), p(-0.5, -8.0), p(-0.5, 8.0), p(-6.5, 3.0)]);
            if level <= 0.0 {
                line(vec![p(3.0, -3.0), p(9.0, 3.0)]);
                line(vec![p(9.0, -3.0), p(3.0, 3.0)]);
            } else {
                let arc = |radius: f32| {
                    let points = (-5..=5).map(|i| {
                        let angle = i as f32 * 0.17;
                        p(angle.cos() * radius, angle.sin() * radius)
                    });
                    line(points.collect());
                };
                arc(5.0);
                if level > 50.0 {
                    arc(9.5);
                }
            }
        }
        Icon::Fullscreen | Icon::ExitFullscreen => {
            // Corner brackets, pointing outwards or inwards.
            let (tip, arm) = if matches!(icon, Icon::Fullscreen) { (8.0, 3.0) } else { (3.0, 8.0) };
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line(vec![p(x * arm, y * tip), p(x * tip, y * tip), p(x * tip, y * arm)]);
            }
        }
        Icon::Back => {
            line(vec![p(8.0, 0.0), p(-7.0, 0.0)]);
            line(vec![p(-1.0, -6.5), p(-7.5, 0.0), p(-1.0, 6.5)]);
        }
        Icon::Left => line(vec![p(3.0, -7.0), p(-4.0, 0.0), p(3.0, 7.0)]),
        Icon::Right => line(vec![p(-3.0, -7.0), p(4.0, 0.0), p(-3.0, 7.0)]),
        Icon::Check => line(vec![p(-8.0, 0.5), p(-2.5, 6.0), p(8.0, -5.5)]),
        Icon::Heart => {
            painter.circle_filled(p(-4.1, -3.2), 4.9 * s, color);
            painter.circle_filled(p(4.1, -3.2), 4.9 * s, color);
            fill(vec![p(-8.3, -0.7), p(0.0, -4.5), p(8.3, -0.7), p(0.0, 9.0)]);
        }
        Icon::Subtitles => {
            let frame = Rect::from_two_pos(p(-10.0, -7.5), p(10.0, 7.5));
            painter.rect_stroke(frame, 2.5 * s, stroke, StrokeKind::Middle);
            for (y, split) in [(0.0, 2.5), (3.8, -2.5)] {
                bar(-6.5, y - 0.9, split - 1.2, y + 0.9);
                bar(split + 1.2, y - 0.9, 6.5, y + 0.9);
            }
        }
        Icon::Audio => {
            // Two joined notes.
            for x in [-5.5, 6.0] {
                let lift = if x > 0.0 { -2.0 } else { 0.0 };
                painter.circle_filled(p(x - 1.3, 6.5 + lift), 3.2 * s, color);
                bar(x, -7.0 + lift, x + 1.9, 6.5 + lift);
            }
            fill(vec![p(-5.5, -7.0), p(7.9, -9.4), p(7.9, -5.4), p(-5.5, -3.0)]);
        }
        Icon::Settings => {
            painter.circle_stroke(center, 5.0 * s, Stroke::new(3.2 * s, color));
            for i in 0..8 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                // `along` points outwards from the center, `across` sideways.
                let at = |along: f32, across: f32| p(cos * along - sin * across, sin * along + cos * across);
                fill(vec![at(5.5, -2.4), at(10.6, -1.6), at(10.6, 1.6), at(5.5, 2.4)]);
            }
        }
        Icon::Star => {
            let spike = |i: i32, radius: f32| {
                let angle = (i as f32 * 36.0 - 90.0).to_radians();
                p(angle.cos() * radius, angle.sin() * radius)
            };
            for i in 0..5 {
                fill(vec![p(0.0, 0.0), spike(i * 2 - 1, 4.2), spike(i * 2, 10.0), spike(i * 2 + 1, 4.2)]);
            }
        }
    }
}

/// The focus ring for widgets that are drawn by hand.
pub fn focus_ring(painter: &Painter, rect: Rect, radius: f32) {
    painter.rect_stroke(rect, radius, Stroke::new(2.0, crate::theme::get().accent), StrokeKind::Outside);
}
