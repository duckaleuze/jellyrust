//! Lets mpv draw with the window's OpenGL context.

use super::{Renderer, check, ffi};
use eframe::egui_glow::CallbackFn;
use raw_window_handle::{HasDisplayHandle as _, RawDisplayHandle};
use std::any::Any;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr;
use std::sync::Arc;

type GetProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

/// The window system connection, needed for zero-copy hardware decoding.
#[derive(Clone, Copy)]
enum NativeDisplay {
    Wayland(*mut c_void),
    X11(*mut c_void),
    Unknown,
}

/// What mpv needs to draw.
#[derive(Clone)]
pub struct Gpu {
    get_proc_address: GetProcAddress,
    display: NativeDisplay,
}

#[repr(C)]
struct InitParams {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct Fbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

const INIT_PARAMS: c_int = 2;
const FBO: c_int = 3;
const FLIP_Y: c_int = 4;
const X11_DISPLAY: c_int = 8;
const WL_DISPLAY: c_int = 9;

unsafe extern "C" fn on_get_proc_address(data: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: `data` is the `Gpu` that outlives the render context, and mpv passes
    // a valid C string.
    unsafe {
        let gpu = &*data.cast::<Gpu>();
        (gpu.get_proc_address)(CStr::from_ptr(name)).cast_mut()
    }
}

impl Gpu {
    /// `None` if the window doesn't use OpenGL.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        let display = match cc.display_handle().map(|handle| handle.as_raw()) {
            Ok(RawDisplayHandle::Wayland(d)) => NativeDisplay::Wayland(d.display.as_ptr()),
            Ok(RawDisplayHandle::Xlib(d)) => {
                d.display.map_or(NativeDisplay::Unknown, |display| NativeDisplay::X11(display.as_ptr()))
            }
            _ => NativeDisplay::Unknown,
        };
        Some(Self { get_proc_address: cc.get_proc_address.clone()?, display })
    }

    /// Nothing to do here. The driver gives memory back by itself.
    pub fn trim(&self) {}

    /// # Safety
    /// `handle` must be valid, the GL context current, and `self` must stay where
    /// it is for as long as the result exists.
    pub(super) unsafe fn attach(&self, handle: *mut ffi::Handle) -> Result<*mut ffi::RenderContext, String> {
        let mut init = InitParams {
            get_proc_address: on_get_proc_address,
            get_proc_address_ctx: ptr::from_ref(self).cast_mut().cast(),
        };
        let mut params = vec![
            ffi::RenderParam { kind: ffi::PARAM_API_TYPE, data: c"opengl".as_ptr().cast_mut().cast() },
            ffi::RenderParam { kind: INIT_PARAMS, data: (&raw mut init).cast() },
        ];
        match self.display {
            NativeDisplay::Wayland(data) => params.push(ffi::RenderParam { kind: WL_DISPLAY, data }),
            NativeDisplay::X11(data) => params.push(ffi::RenderParam { kind: X11_DISPLAY, data }),
            NativeDisplay::Unknown => {}
        }
        params.push(ffi::RenderParam { kind: ffi::PARAM_END, data: ptr::null_mut() });

        let mut render = ptr::null_mut();
        // SAFETY: The parameter list is terminated, and everything it points to
        // lives through the call (the loader and display live longer still).
        check(unsafe { ffi::mpv_render_context_create(&raw mut render, handle, params.as_mut_ptr()) })?;
        Ok(render)
    }
}

impl Renderer {
    /// For an `egui::PaintCallback` that covers the window.
    pub fn callback(self: Arc<Self>) -> Arc<dyn Any + Send + Sync> {
        Arc::new(CallbackFn::new(move |info, _| {
            let [width, height] = info.screen_size_px;
            self.draw(width.cast_signed(), height.cast_signed());
        }))
    }

    /// Draws the current frame over the whole default framebuffer.
    fn draw(&self, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        let mut fbo = Fbo { fbo: 0, w: width, h: height, internal_format: 0 };
        let mut flip: c_int = 1;
        // SAFETY: Both are what these parameters point to in mpv's headers. Runs in
        // egui's paint callback, where the GL context is current.
        unsafe {
            self.render([
                ffi::RenderParam { kind: FBO, data: (&raw mut fbo).cast() },
                ffi::RenderParam { kind: FLIP_Y, data: (&raw mut flip).cast() },
            ]);
        }
    }
}
