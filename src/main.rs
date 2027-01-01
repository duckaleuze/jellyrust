#![forbid(unsafe_op_in_unsafe_fn)]

mod api;
mod app;
mod config;
#[cfg(feature = "e2e")]
mod e2e;
#[cfg(target_os = "linux")]
mod idle;
mod images;
mod memory;
mod mpv;
mod net;
mod player;
mod theme;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    memory::configure();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Jellyrust")
            .with_app_id("jellyrust")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([480.0, 360.0])
            .with_icon(theme::icon()),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("jellyrust", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
