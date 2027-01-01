//! Keeps glibc from holding on to freed memory.
//!
//! By default every thread gets its own heap, and freed blocks stay in it. With
//! image decoding, the graphics driver and mpv that adds up to far more than the
//! data in use. Other C libraries behave well enough to be left alone.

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

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub use glibc::{configure, trim};

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn configure() {}

/// Returns freed memory to the system. Takes a few milliseconds at most.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn trim() {}
