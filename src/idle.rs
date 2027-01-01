//! Keeps the screen on during playback through Wayland's idle-inhibit protocol,
//! over the connection winit already has open.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::idle_inhibit::zv1::client::{
    zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
};

struct State;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(State: ZwpIdleInhibitManagerV1);
delegate_noop!(State: ZwpIdleInhibitorV1);
delegate_noop!(State: ignore WlSurface);

pub struct IdleInhibitor {
    connection: Connection,
    queue: EventQueue<State>,
    manager: ZwpIdleInhibitManagerV1,
    surface: WlSurface,
    active: Option<ZwpIdleInhibitorV1>,
}

impl IdleInhibitor {
    /// `None` if this isn't Wayland or the compositor lacks the protocol.
    ///
    /// The result must not outlive the window, which holds because eframe keeps
    /// the window until after the app is gone.
    pub fn new(window: &(impl HasDisplayHandle + HasWindowHandle)) -> Option<Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else { return None };
        let RawWindowHandle::Wayland(handle) = window.window_handle().ok()?.as_raw() else { return None };
        // SAFETY: winit's display pointer is valid and outlives this struct.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
        let manager = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
        // SAFETY: winit's surface pointer is a live wl_surface proxy.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), handle.surface.as_ptr().cast()) }.ok()?;
        let surface = WlSurface::from_id(&connection, id).ok()?;
        Some(Self { connection, queue, manager, surface, active: None })
    }

    pub fn set(&mut self, on: bool) {
        if on == self.active.is_some() {
            return;
        }
        match self.active.take() {
            Some(inhibitor) => inhibitor.destroy(),
            None => {
                self.active = Some(self.manager.create_inhibitor(&self.surface, &self.queue.handle(), ()));
            }
        }
        let _ = self.connection.flush();
    }
}

impl Drop for IdleInhibitor {
    fn drop(&mut self) {
        self.set(false);
    }
}
