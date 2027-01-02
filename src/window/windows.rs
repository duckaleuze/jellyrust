//! Opens the window and runs the program in it. This does for Windows what eframe
//! does for Linux, with Direct3D 11 instead of OpenGL.

mod direct3d;

use crate::app::App;
use crate::idle::IdleInhibitor;
use crate::theme::SystemFonts;
use crate::{report, theme, viewport};
use direct3d::Painter;
use egui::{RawInput, TexturesDelta, ViewportEvent, ViewportId, ViewportInfo};
use egui_winit::{ActionRequested, State};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PM_QS_POSTMESSAGE, PM_REMOVE, PeekMessageW, WM_TIMER,
};
use windows::core::{HSTRING, w};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::windows::{IconExtWindows as _, WindowAttributesExtWindows as _};
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::{Icon, Window, WindowId};

/// How often to run while the window can't be seen. Windows doesn't ask to draw it
/// then, which would otherwise set the pace.
const HIDDEN_INTERVAL: Duration = Duration::from_millis(100);
/// How long to wait for Windows to ask for a frame before going on without one.
const REDRAW_TIMEOUT: Duration = Duration::from_millis(250);
/// How often in a row the graphics device may fail.
const MAX_FAILURES: u32 = 3;

type Result<T> = std::result::Result<T, String>;

/// egui wants to run again.
struct Repaint {
    when: Instant,
    /// Which pass asked for it. If others have run since, it's been done already.
    pass: u64,
}

/// Returns once the window has been closed.
pub fn run() -> Result<()> {
    let event_loop = EventLoop::with_user_event().build().map_err(|e| e.to_string())?;
    let mut shell = Shell { proxy: event_loop.create_proxy(), running: None, result: Ok(()) };
    event_loop.run_app(&mut shell).map_err(|e| e.to_string())?;
    shell.result
}

/// There's no console to write to.
pub fn show_error(text: &str) {
    // SAFETY: Both strings are valid.
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Jellyrust"), MB_OK | MB_ICONERROR) };
}

struct Shell {
    proxy: EventLoopProxy<Repaint>,
    running: Option<Running>,
    result: Result<()>,
}

impl Shell {
    /// Runs something, and ends the program if it fails.
    fn with(&mut self, event_loop: &ActiveEventLoop, run: impl FnOnce(&mut Running) -> Result<()>) {
        let Some(running) = &mut self.running else { return };
        if let Err(e) = run(running).and_then(|()| running.run_if_due(event_loop)) {
            report::problem(&e);
            self.result = Err(e);
            event_loop.exit();
        }
    }
}

impl ApplicationHandler<Repaint> for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none() {
            match Running::new(event_loop, self.proxy.clone()) {
                Ok(running) => self.running = Some(running),
                Err(e) => {
                    self.result = Err(e);
                    return event_loop.exit();
                }
            }
        }
        self.with(event_loop, |running| running.frame(event_loop, true));
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, _: StartCause) {
        self.with(event_loop, |_| Ok(()));
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, repaint: Repaint) {
        self.with(event_loop, |running| {
            let pass = running.ctx.cumulative_pass_nr_for(ViewportId::ROOT);
            if pass == repaint.pass || pass == repaint.pass + 1 {
                let earliest = if running.is_hidden() { Instant::now() + HIDDEN_INTERVAL } else { repaint.when };
                running.repaint_by(repaint.when.max(earliest));
            }
            Ok(())
        });
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.with(event_loop, |running| {
                if running.state.on_mouse_motion(delta) {
                    running.repaint_by(Instant::now());
                }
                Ok(())
            });
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        self.with(event_loop, |running| running.on_event(event_loop, &event));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(mut running) = self.running.take() {
            running.app.on_exit();
            running.textures.clear();
        }
    }
}

// Fields are dropped from top to bottom, and the window has to be the last.
struct Running {
    app: App,
    /// Only `None` while it's being replaced.
    painter: Option<Painter>,
    /// How often in a row it has been replaced.
    failures: u32,
    state: State,
    ctx: egui::Context,
    started: Instant,
    info: ViewportInfo,
    actions: Vec<ActionRequested>,
    /// Input that egui hasn't seen yet, because the window was hidden.
    input: RawInput,
    /// Changes the painter hasn't seen yet.
    textures: TexturesDelta,
    repaint_at: Option<Instant>,
    redraw_deadline: Option<Instant>,
    shown: bool,
    window: Window,
}

impl Running {
    fn new(event_loop: &ActiveEventLoop, proxy: EventLoopProxy<Repaint>) -> Result<Self> {
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        ctx.options_mut(|options| options.max_passes = const { std::num::NonZeroUsize::new(2).unwrap() });
        ctx.add_font_provider(Arc::new(SystemFonts::default()));

        let builder = fit_monitors(viewport(), event_loop);
        // build.rs puts the icon into the program under this number.
        let icon = Icon::from_resource(1, None).ok();
        let attributes = egui_winit::create_winit_window_attributes(&ctx, builder.clone())
            // Shown once there's something in it.
            .with_visible(false)
            .with_taskbar_icon(icon.clone())
            .with_window_icon(icon)
            // Nothing can be dropped here, and it would load more of Windows.
            .with_drag_and_drop(false);
        let window = event_loop.create_window(attributes).map_err(|e| e.to_string())?;
        egui_winit::apply_viewport_builder_to_window(&ctx, &window, &builder);
        let mut info = ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &ctx, &window, true);

        let painter = Painter::new(handle(&window)?).map_err(|e| format!("Direct3D 11: {e}"))?;
        let scale = Some(window.scale_factor() as f32);
        let side = Some(crate::images::MAX_DIMENSION);
        let state = State::new(ctx.clone(), ViewportId::ROOT, event_loop, scale, event_loop.system_theme(), side);
        ctx.set_request_repaint_callback(move |request| {
            let when = Instant::now() + request.delay;
            let _ = proxy.send_event(Repaint { when, pass: request.current_cumulative_pass_nr });
        });
        let app = App::new(&ctx, Some(painter.gpu()), IdleInhibitor::new(&window));
        Ok(Self {
            app,
            painter: Some(painter),
            failures: 0,
            state,
            ctx,
            started: Instant::now(),
            info,
            actions: Vec::new(),
            input: RawInput::default(),
            textures: TexturesDelta::default(),
            repaint_at: None,
            redraw_deadline: None,
            shown: false,
            window,
        })
    }

    fn is_hidden(&self) -> bool {
        self.window.is_visible() == Some(false) || self.window.is_minimized() == Some(true)
    }

    fn repaint_by(&mut self, when: Instant) {
        self.repaint_at = Some(self.repaint_at.map_or(when, |at| at.min(when)));
    }

    /// Asks Windows for a chance to draw once it's time, and decides how long to
    /// sleep.
    fn run_if_due(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let now = Instant::now();
        if self.repaint_at.is_some_and(|at| at <= now) {
            self.repaint_at = None;
            if self.is_hidden() {
                self.frame(event_loop, true)?;
                // Whatever it asked for can wait a little.
                self.repaint_at = self.repaint_at.map(|at| at.max(now + HIDDEN_INTERVAL));
            } else {
                self.window.request_redraw();
                self.redraw_deadline.get_or_insert(now + REDRAW_TIMEOUT);
            }
        }
        if self.redraw_deadline.is_some_and(|at| at <= now) {
            self.redraw_deadline = None;
            self.frame(event_loop, false)?;
        }
        let next = self.repaint_at.into_iter().chain(self.redraw_deadline).min();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
        Ok(())
    }

    fn on_event(&mut self, event_loop: &ActiveEventLoop, event: &WindowEvent) -> Result<()> {
        match event {
            WindowEvent::RedrawRequested => {
                run_timers();
                self.redraw_deadline = None;
                return self.frame(event_loop, true);
            }
            WindowEvent::CloseRequested => {
                self.info.events.push(ViewportEvent::Close);
                self.ctx.request_repaint();
            }
            WindowEvent::Occluded(occluded) => self.info.occluded = Some(*occluded),
            _ => {}
        }
        let response = self.state.on_window_event(&self.window, event);
        if response.repaint {
            let size = self.window.inner_size();
            // Drawing right away keeps the content in step with the window's edge. The
            // size is 0 while minimized.
            if matches!(event, WindowEvent::Resized(_)) && size.width > 0 && size.height > 0 {
                return self.frame(event_loop, true);
            }
            self.repaint_by(Instant::now());
        }
        Ok(())
    }

    /// Runs the program once, and draws it if `draw` is set and it can be seen.
    fn frame(&mut self, event_loop: &ActiveEventLoop, draw: bool) -> Result<()> {
        egui_winit::update_viewport_info(&mut self.info, &self.ctx, &self.window, false);
        let visible = self.info.visible().unwrap_or(true) || self.actions.iter().any(ActionRequested::wants_paint);

        let mut input = std::mem::take(&mut self.input);
        input.append(self.state.take_egui_input(&self.window));
        input.time = Some(self.started.elapsed().as_secs_f64());
        input.viewports = std::iter::once((ViewportId::ROOT, self.info.clone())).collect();
        self.app.raw_input_hook(&self.ctx, &mut input);
        let close = input.viewport().close_requested();
        self.info.events.clear();

        if draw && visible {
            let app = &mut self.app;
            let output = self.ctx.run_ui(input, |ui| {
                app.logic(ui.ctx());
                app.ui(ui);
            });
            self.textures.append(output.textures_delta);
            self.state.handle_platform_output_with_event_loop(&self.window, event_loop, output.platform_output);
            let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
            self.paint(&primitives, output.pixels_per_point)?;
            for (_, viewport) in output.viewport_output {
                self.run_commands(viewport.commands);
            }
        } else {
            let app = &mut self.app;
            let output = self.ctx.run_logic(&input, |ctx| app.logic(ctx));
            self.input = input;
            self.state.handle_platform_output_with_event_loop(&self.window, event_loop, output.platform_output);
            for (_, commands) in output.viewport_commands {
                self.run_commands(commands);
            }
        }
        if close {
            event_loop.exit();
        }
        Ok(())
    }

    fn run_commands(&mut self, commands: Vec<egui::ViewportCommand>) {
        egui_winit::process_viewport_commands(&self.ctx, &mut self.info, commands, &self.window, &mut self.actions);
    }

    fn paint(&mut self, primitives: &[egui::ClippedPrimitive], pixels_per_point: f32) -> Result<()> {
        let size = self.window.inner_size().into();
        let background = theme::get().bg.to_normalized_gamma_f32();
        let Some(painter) = &mut self.painter else { return Ok(()) };
        let mut show = || {
            painter.paint(size, pixels_per_point, background, primitives, &mut self.textures)?;
            run_actions(&mut self.actions, &mut self.state, painter)?;
            #[cfg(feature = "e2e")]
            if crate::e2e::LOSE_GPU.swap(false, std::sync::atomic::Ordering::Relaxed) {
                return Err(windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_REMOVED.into());
            }
            painter.present()
        };
        match show() {
            Ok(true) => self.failures = 0,
            // Nothing waited for the screen, so animations would run as fast as they can.
            Ok(false) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => self.replace_painter(&e)?,
        }
        if !std::mem::replace(&mut self.shown, true) {
            self.window.set_visible(true);
        }
        Ok(())
    }

    /// Starts over with the graphics card, after its driver was restarted, updated or
    /// removed.
    fn replace_painter(&mut self, error: &windows::core::Error) -> Result<()> {
        report::problem(&format!("Direct3D 11 stopped working: {error}"));
        self.failures += 1;
        if self.failures > MAX_FAILURES {
            return Err(format!("Direct3D 11: {error}"));
        }
        // A window can only have one swap chain, so the old one has to go first.
        self.painter = None;
        let painter = Painter::new(handle(&self.window)?).map_err(|e| format!("Direct3D 11: {e}"))?;
        self.app.replace_gpu(painter.gpu(), &self.ctx);
        self.painter = Some(painter);
        // Makes egui send its font texture again.
        self.textures.clear();
        self.ctx.set_font_providers(vec![Arc::new(SystemFonts::default())]);
        self.ctx.request_repaint();
        Ok(())
    }
}

/// Does what egui asked for that isn't about the window itself.
fn run_actions(actions: &mut Vec<ActionRequested>, state: &mut State, painter: &Painter) -> windows::core::Result<()> {
    for action in actions.drain(..) {
        let event = match action {
            ActionRequested::Screenshot(callback) => {
                callback.complete(Arc::new(painter.screenshot()?));
                continue;
            }
            ActionRequested::PaintWhileHidden => continue,
            ActionRequested::Cut => egui::Event::Cut,
            ActionRequested::Copy => egui::Event::Copy,
            ActionRequested::Paste => match state.clipboard_text() {
                Some(text) if !text.is_empty() => egui::Event::Paste(text.replace("\r\n", "\n")),
                _ => continue,
            },
        };
        state.egui_input_mut().events.push(event);
    }
    Ok(())
}

fn handle(window: &Window) -> Result<HWND> {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Ok(HWND(handle.hwnd.get() as *mut _)),
        _ => Err("The window has no handle".into()),
    }
}

/// Windows doesn't show windows that are larger than the largest screen.
fn fit_monitors(builder: egui::ViewportBuilder, event_loop: &ActiveEventLoop) -> egui::ViewportBuilder {
    let sizes = event_loop.available_monitors().map(|monitor| {
        let size = monitor.size().to_logical::<f32>(monitor.scale_factor());
        egui::vec2(size.width, size.height)
    });
    match (builder.inner_size, sizes.reduce(egui::Vec2::max)) {
        (Some(size), Some(largest)) if largest != egui::Vec2::ZERO => builder.with_inner_size(size.min(largest)),
        _ => builder,
    }
}

/// Runs the timers that are due. Windows moves a page on with one after a flick on a
/// touchpad, but puts drawing first, so it would stall for as long as something moves.
/// See <https://github.com/emilk/egui/issues/4350>.
fn run_timers() {
    for _ in 0..16 {
        let mut message = MSG::default();
        // SAFETY: `message` is valid for writing, and this is the window's thread. winit
        // keeps any events this leads to for later.
        unsafe {
            let which = PM_REMOVE | PM_QS_POSTMESSAGE;
            if !PeekMessageW(&raw mut message, None, WM_TIMER, WM_TIMER, which).as_bool() {
                return;
            }
            DispatchMessageW(&raw const message);
        }
    }
}
