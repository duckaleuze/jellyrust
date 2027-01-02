//! Readings from Windows.

use super::Memory;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

#[repr(C)]
#[derive(Default)]
struct MemoryCounters {
    size: u32,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
    private_usage: usize,
    // Only since Windows 10 22H2.
    private_working_set: usize,
    shared_commit: u64,
}

#[repr(C)]
struct VersionInfo {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    service_pack: [u16; 128],
}

#[repr(C)]
struct ExceptionRecord {
    code: u32,
    flags: u32,
    next: *const ExceptionRecord,
    address: *const c_void,
}

#[repr(C)]
struct ExceptionPointers {
    record: *const ExceptionRecord,
    context: *const c_void,
}

const CONTINUE_SEARCH: i32 = 0;

type Filter = unsafe extern "system" fn(*const ExceptionPointers) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn K32GetProcessMemoryInfo(process: *mut c_void, counters: *mut MemoryCounters, size: u32) -> i32;
    fn GetProcessTimes(
        process: *mut c_void,
        created: *mut u64,
        exited: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
    fn SetUnhandledExceptionFilter(filter: Option<Filter>) -> Option<Filter>;
    fn AddVectoredExceptionHandler(first: u32, handler: Filter) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(info: *mut VersionInfo) -> i32;
    fn NtQuerySystemInformation(class: u32, data: *mut c_void, size: u32, needed: *mut u32) -> i32;
}

/// The leading fields of `SYSTEM_PROCESS_INFORMATION`, as far as they're needed. They're
/// the same in all 64-bit versions of Windows since Vista.
#[repr(C)]
struct Process {
    /// How far away the next one is, or 0.
    next: u32,
    threads: u32,
    private_working_set: u64,
    unused: [u64; 8],
    id: usize,
}

/// What Task Manager shows, for versions of Windows that don't offer it directly. They
/// only have a list of everything that's running.
fn private_working_set() -> Option<usize> {
    const PROCESSES: u32 = 5;
    const TOO_SMALL: i32 = 0xC000_0004_u32.cast_signed();
    let mut list: Vec<u64> = Vec::new();
    let mut needed = 256 * 1024;
    // The list can grow in between.
    for _ in 0..5 {
        list = vec![0; needed as usize / 8 + 8 * 1024];
        let size = (list.len() * 8) as u32;
        // SAFETY: `list` is valid for writing that much.
        match unsafe { NtQuerySystemInformation(PROCESSES, list.as_mut_ptr().cast(), size, &raw mut needed) } {
            TOO_SMALL => {}
            0.. => break,
            _ => return None,
        }
    }
    let mut at = 0;
    loop {
        if at + size_of::<Process>() > list.len() * 8 {
            return None;
        }
        // SAFETY: It's inside the list, where Windows has put one of these. They're
        // aligned to 8 bytes.
        let process = unsafe { &*list.as_ptr().cast::<u8>().add(at).cast::<Process>() };
        if process.id == std::process::id() as usize {
            return Some(process.private_working_set as usize).filter(|size| *size > 0);
        }
        if process.next == 0 {
            return None;
        }
        at += process.next as usize;
    }
}

pub fn memory() -> Memory {
    let full = size_of::<MemoryCounters>() as u32;
    // Older versions only know the fields before the last two.
    for size in [full, std::mem::offset_of!(MemoryCounters, private_working_set) as u32] {
        let mut counters = MemoryCounters { size, ..Default::default() };
        // SAFETY: `counters` is valid for writing `size` bytes.
        if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, size) } != 0 {
            let private = Some(counters.private_working_set)
                .filter(|size| *size > 0)
                .or_else(private_working_set)
                .unwrap_or(counters.private_usage.min(counters.working_set));
            return Memory { private: private as u64, total: counters.working_set as u64 };
        }
    }
    Memory::default()
}

pub fn cpu_time() -> Duration {
    let (mut created, mut exited, mut kernel, mut user) = (0, 0, 0, 0);
    // SAFETY: All four are valid for writing. A FILETIME is two 32-bit halves, the
    // lower one first, which is a u64 on all supported processors.
    unsafe {
        GetProcessTimes(GetCurrentProcess(), &raw mut created, &raw mut exited, &raw mut kernel, &raw mut user);
    }
    Duration::from_nanos((kernel + user) * 100)
}

pub fn describe() -> String {
    let mut info = VersionInfo {
        size: size_of::<VersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: `info` is valid for writing and says how large it is.
    unsafe { RtlGetVersion(&raw mut info) };
    // Windows 11 still calls itself 10.
    let name = if info.build >= 22000 { 11 } else { info.major };
    format!(
        "Windows {name} ({}.{}.{}), {} x {}",
        info.major,
        info.minor,
        info.build,
        std::thread::available_parallelism().map_or(0, usize::from),
        std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default(),
    )
}

pub fn downloads() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join("Downloads"))
}

/// The latest serious error, as its code and address. Programs can recover from
/// these, so they only matter if a crash follows.
static ERROR: (AtomicU32, AtomicUsize) = (AtomicU32::new(0), AtomicUsize::new(0));

/// Notes down crashes in drivers and libraries, which Rust doesn't notice.
pub fn catch_crashes() {
    // SAFETY: Both functions have the right signature and stay valid.
    unsafe {
        AddVectoredExceptionHandler(1, on_error);
        SetUnhandledExceptionFilter(Some(on_crash));
    }
}

/// Runs for every error, before anything can handle it. Windows swallows those
/// that happen while it's delivering a message to the window.
unsafe extern "system" fn on_error(pointers: *const ExceptionPointers) -> i32 {
    // Invalid memory, invalid instruction, division by zero.
    const SERIOUS: [u32; 3] = [0xC000_0005, 0xC000_001D, 0xC000_0094];
    // SAFETY: Windows passes valid pointers.
    let record = unsafe { &*(*pointers).record };
    if SERIOUS.contains(&record.code) {
        ERROR.0.store(record.code, Ordering::Relaxed);
        ERROR.1.store(record.address as usize, Ordering::Relaxed);
    }
    CONTINUE_SEARCH
}

unsafe extern "system" fn on_crash(pointers: *const ExceptionPointers) -> i32 {
    // Rust's abort, after a panic that has been noted already.
    const FAST_FAIL: u32 = 0xC000_0409;
    // SAFETY: Windows passes valid pointers.
    let record = unsafe { &*(*pointers).record };
    if record.code != FAST_FAIL {
        super::write_crash(&describe_error(record.code, record.address as usize));
    }
    CONTINUE_SEARCH
}

/// What may have led to a panic.
pub fn last_error() -> Option<String> {
    let code = ERROR.0.load(Ordering::Relaxed);
    (code != 0).then(|| describe_error(code, ERROR.1.load(Ordering::Relaxed)))
}

/// "Error 0xC0000005 in driver.dll at 0x1234"
fn describe_error(code: u32, address: usize) -> String {
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_COUNT: u32 = 0x2;
    let mut module = std::ptr::null_mut();
    let mut name = [0_u16; 512];
    let mut length = 0;
    // SAFETY: The address is only looked up, and both buffers are ours.
    unsafe {
        if GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_COUNT, address as *const c_void, &raw mut module) != 0 {
            length = GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) as usize;
        }
    }
    let path = String::from_utf16_lossy(&name[..length.min(name.len())]);
    let file = path.rsplit('\\').next().filter(|name| !name.is_empty()).unwrap_or("unknown code");
    format!("Error 0x{code:08X} in {file} at 0x{:X}", address.wrapping_sub(module as usize))
}
