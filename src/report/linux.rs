//! Readings from Linux, mostly out of `/proc`.

use super::Memory;
use std::path::PathBuf;
use std::time::Duration;

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

pub fn memory() -> Memory {
    let text = read("/proc/self/smaps_rollup");
    let kilobytes = |name: &str| -> u64 {
        let line = text.lines().find_map(|line| line.strip_prefix(name));
        line.and_then(|rest| rest.split_whitespace().next()?.parse().ok()).unwrap_or(0)
    };
    let private = kilobytes("Private_Clean:") + kilobytes("Private_Dirty:");
    Memory { private: private * 1024, total: kilobytes("Rss:") * 1024 }
}

pub fn cpu_time() -> Duration {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `time` is valid for writing.
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &raw mut time) };
    Duration::new(time.tv_sec.unsigned_abs(), time.tv_nsec.unsigned_abs() as u32)
}

pub fn describe() -> String {
    let release = read("/etc/os-release");
    let name = release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux");
    let cpu = read("/proc/cpuinfo");
    let cpu = cpu.lines().find_map(|line| line.strip_prefix("model name")?.split_once(": ")).map_or("", |c| c.1);
    let variable = |name| std::env::var(name).unwrap_or_else(|_| "unknown".into());
    format!(
        "{}, kernel {}, {} on {}, {} x {cpu}",
        name.trim_matches('"'),
        read("/proc/sys/kernel/osrelease").trim(),
        variable("XDG_CURRENT_DESKTOP"),
        variable("XDG_SESSION_TYPE"),
        std::thread::available_parallelism().map_or(0, usize::from),
    )
}

/// The downloads folder, whose name depends on the language.
pub fn downloads() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    let folders = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let path =
        folders.lines().find_map(|line| line.trim().strip_prefix("XDG_DOWNLOAD_DIR=")).map(|p| p.trim_matches('"'));
    Some(match path {
        Some(path) => path.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(path), |rest| home.join(rest)),
        None => home.join("Downloads"),
    })
}

/// The marker file already shows that the program didn't exit normally, and the
/// system's own crash handler has the details.
pub fn catch_crashes() {}

pub fn last_error() -> Option<String> {
    None
}
