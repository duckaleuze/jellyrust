//! Readings from macOS.

use super::Memory;
use std::ffi::CStr;
use std::path::PathBuf;
use std::time::Duration;

/// `private` is the number that Activity Monitor shows.
pub fn memory() -> Memory {
    // SAFETY: All zeros are valid for this type, and it has the size that belongs to
    // this version of the request.
    unsafe {
        let mut usage: libc::rusage_info_v0 = std::mem::zeroed();
        let pid = std::process::id().cast_signed();
        if libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V0, (&raw mut usage).cast()) != 0 {
            return Memory::default();
        }
        // Memory on the graphics chip counts towards the first one only.
        Memory { private: usage.ri_phys_footprint, total: usage.ri_resident_size.max(usage.ri_phys_footprint) }
    }
}

pub fn cpu_time() -> Duration {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `time` is valid for writing.
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &raw mut time) };
    Duration::new(time.tv_sec.unsigned_abs(), time.tv_nsec.unsigned_abs() as u32)
}

/// One of the system's own facts, such as its version. Empty if there's no such fact.
pub fn fact(name: &CStr) -> String {
    let mut text = [0_u8; 256];
    let mut length = text.len();
    // SAFETY: `name` is a C string, and `length` is how much fits into `text`.
    let result = unsafe {
        libc::sysctlbyname(name.as_ptr(), text.as_mut_ptr().cast(), &raw mut length, std::ptr::null_mut(), 0)
    };
    if result != 0 {
        return String::new();
    }
    CStr::from_bytes_until_nul(&text).map(|text| text.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn describe() -> String {
    format!(
        "macOS {} ({}), {}, {} x {}",
        fact(c"kern.osproductversion"),
        fact(c"kern.osversion"),
        fact(c"hw.model"),
        std::thread::available_parallelism().map_or(0, usize::from),
        fact(c"machdep.cpu.brand_string"),
    )
}

/// The Finder translates this name, but on the disk it's always the same.
pub fn downloads() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join("Downloads"))
}

/// The marker file already shows that the program didn't exit normally, and the
/// system's own crash reports have the details.
pub fn catch_crashes() {}

pub fn last_error() -> Option<String> {
    None
}
