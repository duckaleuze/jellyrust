#![forbid(unsafe_op_in_unsafe_fn)]
// No console window.
#![cfg_attr(all(windows, not(feature = "e2e")), windows_subsystem = "windows")]

mod api;
mod app;
mod config;
#[cfg(feature = "e2e")]
mod e2e;
#[cfg_attr(windows, path = "idle_windows.rs")]
mod idle;
mod images;
mod memory;
mod mpv;
mod net;
mod player;
mod presets;
mod report;
mod theme;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    // install.sh uses this to find out what's installed.
    if std::env::args().nth(1).is_some_and(|arg| arg == "--version") {
        println!("jellyrust {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    memory::configure();
    report::start();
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
    let result = eframe::run_native("jellyrust", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))));
    report::finish();
    result
}
