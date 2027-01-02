//! Keeps glibc, Windows and macOS from holding on to freed memory.
//!
//! By default glibc gives every thread its own heap, and freed blocks stay in it.
//! With image decoding, the graphics driver and mpv that adds up to far more than the
//! data in use. Windows and macOS keep freed blocks too, but let them go when asked. Other C
//! libraries behave well enough to be left alone.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod glibc {
    /// Must run before any other thread starts.
    pub fn configure() {
        // SAFETY: mallopt and prctl only change settings here, and no other
        // thread is running yet.
        unsafe {
            // One heap shared by all threads. Each thread still has a small
            // lock-free cache, so they rarely wait for each other.
            libc::mallopt(libc::M_ARENA_MAX, 1);
            // Larger blocks, like images, are mapped separately and go straight
            // back to the system when freed.
            libc::mallopt(libc::M_MMAP_THRESHOLD, 64 * 1024);
            libc::mallopt(libc::M_TRIM_THRESHOLD, 64 * 1024);
            libc::mallopt(libc::M_TOP_PAD, 64 * 1024);
            // Some distributions back all memory with 2 MB pages where possible.
            // The kernel then merges regions full of freed holes in the background,
            // which takes the freed memory right back.
            libc::prctl(libc::PR_SET_THP_DISABLE, 1, 0, 0, 0);
        }
    }

    pub fn trim() {
        // SAFETY: No preconditions, and safe to call from any thread.
        unsafe {
            libc::malloc_trim(0);
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;

    /// `HEAP_OPTIMIZE_RESOURCES_INFORMATION`
    #[repr(C)]
    struct OptimizeResources {
        version: u32,
        flags: u32,
    }

    const HEAP_OPTIMIZE_RESOURCES: u32 = 3;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessHeap() -> *mut c_void;
        fn HeapCompact(heap: *mut c_void, flags: u32) -> usize;
        fn HeapSetInformation(heap: *mut c_void, class: u32, data: *const c_void, size: usize) -> i32;
    }

    /// Nothing has to be set up in advance.
    pub fn configure() {}

    pub fn trim() {
        let optimize = OptimizeResources { version: 1, flags: 0 };
        // SAFETY: The data has the type that belongs to this class, and the process
        // heap always exists. Both lock what they work on.
        unsafe {
            // Empties the caches of all heaps, including those of libraries.
            HeapSetInformation(
                std::ptr::null_mut(),
                HEAP_OPTIMIZE_RESOURCES,
                (&raw const optimize).cast(),
                size_of::<OptimizeResources>(),
            );
            HeapCompact(GetProcessHeap(), 0);
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;

    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }

    /// Nothing has to be set up in advance.
    pub fn configure() {}

    pub fn trim() {
        // SAFETY: Null means all heaps, and zero as much as possible.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub use glibc::{configure, trim};
#[cfg(target_os = "macos")]
pub use macos::{configure, trim};
#[cfg(windows)]
pub use windows::{configure, trim};

#[cfg(not(any(windows, target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
pub fn configure() {}

/// Returns freed memory to the system. Takes a few milliseconds at most.
#[cfg(not(any(windows, target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
pub fn trim() {}
