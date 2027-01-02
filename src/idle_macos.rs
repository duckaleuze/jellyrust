//! Keeps the screen on during playback.

use std::ffi::c_void;

type CFStringRef = *const c_void;

const UTF8: u32 = 0x0800_0100;
const LEVEL_ON: u32 = 255;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: *const c_void, text: *const i8, encoding: u32) -> CFStringRef;
    fn CFRelease(object: *const c_void);
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(kind: CFStringRef, level: u32, reason: CFStringRef, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

pub struct IdleInhibitor {
    /// What keeps the screen on.
    assertion: Option<u32>,
}

impl IdleInhibitor {
    /// Never `None`. The window is only needed on Linux.
    pub fn new<W>(_: &W) -> Option<Self> {
        Some(Self { assertion: None })
    }

    pub fn set(&mut self, on: bool) {
        if on == self.assertion.is_some() {
            return;
        }
        if let Some(id) = self.assertion.take() {
            // SAFETY: The ID came from the system and is only released once.
            unsafe { IOPMAssertionRelease(id) };
            return;
        }
        let mut id = 0;
        // SAFETY: The texts are valid C strings, and both objects are released after
        // the last use. Neither is null, because the texts are valid UTF-8.
        let result = unsafe {
            let kind = CFStringCreateWithCString(std::ptr::null(), c"PreventUserIdleDisplaySleep".as_ptr(), UTF8);
            let reason = CFStringCreateWithCString(std::ptr::null(), c"Playing a video".as_ptr(), UTF8);
            let result = IOPMAssertionCreateWithName(kind, LEVEL_ON, reason, &raw mut id);
            CFRelease(kind);
            CFRelease(reason);
            result
        };
        self.assertion = (result == 0).then_some(id);
    }
}

impl Drop for IdleInhibitor {
    fn drop(&mut self) {
        self.set(false);
    }
}
