//! Lets mpv draw with the window's Direct3D 11 device.

use super::{Renderer, check, ffi};
use std::any::Any;
use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::Arc;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::IDXGIDevice3;
use windows::core::Interface as _;

/// What mpv needs to draw.
#[derive(Clone)]
pub struct Gpu(pub ID3D11Device);

/// For both of mpv's structures, which hold one pointer.
#[repr(C)]
struct Pointer(*mut c_void);

const INIT_PARAMS: c_int = 21;
const FBO: c_int = 22;

impl Gpu {
    /// Gives memory back that the driver keeps for later. Must be called on the
    /// UI thread, and not while drawing.
    pub fn trim(&self) {
        // SAFETY: No preconditions. Everything that's drawn sets its own state.
        unsafe {
            if let Ok(context) = self.0.GetImmediateContext() {
                context.ClearState();
                context.Flush();
            }
            if let Ok(device) = self.0.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }

    /// # Safety
    /// `handle` must be valid.
    pub(super) unsafe fn attach(&self, handle: *mut ffi::Handle) -> Result<*mut ffi::RenderContext, String> {
        // mpv keeps its own reference to the device.
        let mut init = Pointer(self.0.as_raw());
        let mut params = [
            ffi::RenderParam { kind: ffi::PARAM_API_TYPE, data: c"d3d11".as_ptr().cast_mut().cast() },
            ffi::RenderParam { kind: INIT_PARAMS, data: (&raw mut init).cast() },
            ffi::RenderParam { kind: ffi::PARAM_END, data: ptr::null_mut() },
        ];
        let mut render = ptr::null_mut();
        // SAFETY: The parameter list is terminated, and everything it points to
        // lives through the call.
        check(unsafe { ffi::mpv_render_context_create(&raw mut render, handle, params.as_mut_ptr()) })?;
        Ok(render)
    }
}

impl Renderer {
    /// For an `egui::PaintCallback` that covers the window.
    pub fn callback(self: Arc<Self>) -> Arc<dyn Any + Send + Sync> {
        self
    }

    /// Draws the current frame over all of `target`, which must belong to the
    /// device mpv was started with. Leaves the device in an unknown state.
    pub fn draw(&self, target: &ID3D11Texture2D) {
        let mut fbo = Pointer(target.as_raw());
        // SAFETY: This is what the parameter points to in mpv's headers. mpv doesn't
        // keep a reference to the texture.
        unsafe { self.render([ffi::RenderParam { kind: FBO, data: (&raw mut fbo).cast() }]) };
    }
}
