//! Keeps the screen on during playback.

use std::marker::PhantomData;

const ES_SYSTEM_REQUIRED: u32 = 0x1;
const ES_DISPLAY_REQUIRED: u32 = 0x2;
const ES_CONTINUOUS: u32 = 0x8000_0000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
}

pub struct IdleInhibitor {
    active: bool,
    /// Windows keeps the setting per thread, so this has to stay on the UI thread.
    _not_send: PhantomData<*const ()>,
}

impl IdleInhibitor {
    /// Never `None`. The window is only needed on Linux.
    pub fn new<W>(_: &W) -> Option<Self> {
        Some(Self { active: false, _not_send: PhantomData })
    }

    pub fn set(&mut self, on: bool) {
        if on == self.active {
            return;
        }
        self.active = on;
        let required = if on { ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { 0 };
        // SAFETY: No preconditions.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | required) };
    }
}

impl Drop for IdleInhibitor {
    fn drop(&mut self) {
        self.set(false);
    }
}
