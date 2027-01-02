#![forbid(unsafe_op_in_unsafe_fn)]
// No console window.
#![cfg_attr(all(windows, not(feature = "e2e")), windows_subsystem = "windows")]

mod api;
mod app;
mod config;
#[cfg(feature = "e2e")]
mod e2e;
#[cfg_attr(windows, path = "idle_windows.rs")]
#[cfg_attr(target_os = "macos", path = "idle_macos.rs")]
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
#[cfg_attr(windows, path = "window/windows.rs")]
#[cfg_attr(not(windows), path = "window/eframe.rs")]
mod window;

fn main() -> std::process::ExitCode {
    // install.sh uses this to find out what's installed.
    if std::env::args().nth(1).is_some_and(|arg| arg == "--version") {
        println!("jellyrust {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }
    memory::configure();
    report::start();
    let result = window::run();
    report::finish();
    if let Err(e) = result {
        window::show_error(&format!("Jellyrust can't open its window: {e}"));
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

/// How the window starts out.
fn viewport() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("Jellyrust")
        .with_app_id("jellyrust")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([480.0, 360.0])
}
