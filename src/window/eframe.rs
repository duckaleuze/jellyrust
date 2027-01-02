//! Opens the window with eframe, which draws with OpenGL.

use crate::app::App;
use crate::idle::IdleInhibitor;
use crate::mpv::Gpu;
use crate::{report, theme, viewport};
use eframe::glow::{self, HasContext as _};
use std::sync::Arc;

struct Adapter(App);

impl eframe::App for Adapter {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.0.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.0.ui(ui);
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.0.raw_input_hook(ctx, input);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        theme::get().bg.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _: Option<&glow::Context>) {
        self.0.on_exit();
        // On a Mac, quitting from the menu ends the program right after this.
        report::finish();
    }
}

/// Returns once the window has been closed.
pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        // On a Mac, the icon comes with the app.
        viewport: viewport().with_icon(if cfg!(target_os = "macos") { Default::default() } else { theme::icon() }),
        renderer: eframe::Renderer::Glow,
        // See `SystemFonts`.
        system_font_fallback: false,
        ..Default::default()
    };
    let create: eframe::AppCreator<'_> = Box::new(|cc| {
        if let Some(gl) = &cc.gl {
            // SAFETY: The context is current, and these names are valid.
            let text = unsafe { [glow::RENDERER, glow::VERSION].map(|name| gl.get_parameter_string(name)) };
            report::set_graphics(text.join(", OpenGL "));
        }
        cc.egui_ctx.add_font_provider(Arc::new(theme::SystemFonts::default()));
        Ok(Box::new(Adapter(App::new(&cc.egui_ctx, Gpu::new(cc), IdleInhibitor::new(cc)))))
    });
    eframe::run_native("jellyrust", options, create).map_err(|e| e.to_string())
}

pub fn show_error(text: &str) {
    eprintln!("{text}");
}
