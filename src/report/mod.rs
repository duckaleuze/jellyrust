//! Notes about memory, video and problems, for a report the user can save and
//! share. Nothing is ever sent anywhere. What could say who somebody is or what
//! they watch is taken out, see `scrub`.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "linux.rs")]
mod system;

use crate::config;
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
#[cfg(target_os = "macos")]
pub use system::fact;

const INTERVAL: Duration = Duration::from_secs(5);
/// An hour's worth.
const MAX_SAMPLES: usize = 720;
const MAX_NOTES: usize = 80;
const MAX_NOTE_LENGTH: usize = 400;
const MB: f64 = 1024.0 * 1024.0;

/// What the program is doing, to tell memory use apart.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Activity {
    Starting,
    Browsing,
    Playing,
    Paused,
    /// The player is still loaded, in case another video follows.
    JustWatched,
    /// The player has been freed.
    AfterVideo,
}

impl Activity {
    fn label(self) -> &'static str {
        match self {
            Self::Starting => "Starting",
            Self::Browsing => "Browsing, before any video",
            Self::Playing => "Playing",
            Self::Paused => "Paused",
            Self::JustWatched => "Right after a video",
            Self::AfterVideo => "Browsing, after a video",
        }
    }
}

/// Memory in bytes.
#[derive(Clone, Copy, Default)]
struct Memory {
    /// Not shared with other programs.
    private: u64,
    /// Including what's shared, such as system libraries.
    total: u64,
}

#[derive(Clone, Copy)]
struct Sample {
    seconds: u32,
    activity: Activity,
    memory: Memory,
    /// Of one core.
    cpu_percent: f32,
}

struct Log {
    started: Instant,
    activity: Activity,
    samples: VecDeque<Sample>,
    /// About the current or latest video.
    video: BTreeMap<&'static str, String>,
    /// How mpv picked a decoder for it.
    decoder: VecDeque<String>,
    /// How mpv started.
    renderer: Vec<String>,
    versions: BTreeMap<&'static str, String>,
    problems: VecDeque<(u32, String)>,
    graphics: String,
    /// Names that must not end up in a report.
    hidden: Vec<String>,
    last_crash: Option<String>,
    /// Held open and locked while running. Not empty if the program didn't exit
    /// normally.
    marker: Option<File>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Log>> {
    LOG.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with(run: impl FnOnce(&mut Log)) {
    if let Some(log) = &mut *lock() {
        run(log);
    }
}

fn marker_path() -> PathBuf {
    config::config_dir().join("running.txt")
}

fn crash_path() -> PathBuf {
    config::config_dir().join("crash.txt")
}

/// Call once, before anything that could crash.
pub fn start() {
    let marker = open_marker();
    // Only the first of several windows knows how the last run ended.
    let last_crash = marker.as_ref().and_then(|(_, before)| {
        let details = fs::read_to_string(crash_path()).ok().map(|text| text.trim().to_owned());
        let _ = fs::remove_file(crash_path());
        match (details.filter(|text| !text.is_empty()), before.trim()) {
            (None, "") => None,
            (Some(details), _) => Some(details),
            (None, before) => Some(format!("It ended unexpectedly, or the computer was turned off. {before}")),
        }
    });
    *lock() = Some(Log {
        started: Instant::now(),
        activity: Activity::Starting,
        samples: VecDeque::new(),
        video: BTreeMap::new(),
        decoder: VecDeque::new(),
        renderer: Vec::new(),
        versions: BTreeMap::new(),
        problems: VecDeque::new(),
        graphics: String::new(),
        hidden: Vec::new(),
        last_crash,
        marker: marker.map(|(file, _)| file),
    });
    with(Log::mark);

    std::panic::set_hook(Box::new(|info| {
        let text = info.payload_as_str().unwrap_or("unknown error");
        let place = info.location().map(|l| format!("{}:{}", source_name(l.file()), l.line())).unwrap_or_default();
        eprintln!("Jellyrust crashed at {place}: {text}");
        let cause = system::last_error().map(|error| format!("\nafter: {error}")).unwrap_or_default();
        write_crash(&format!("{text}\nat {place}{cause}"));
    }));
    system::catch_crashes();
    let _ = std::thread::Builder::new().name("report".into()).spawn(sample);
}

/// Call when exiting normally.
pub fn finish() {
    with(|log| {
        if let Some(file) = &log.marker {
            let _ = file.set_len(0);
        }
    });
}

/// Returns the file and what was in it, or `None` if another window has it.
fn open_marker() -> Option<(File, String)> {
    config::create_private_dir(&config::config_dir()).ok()?;
    let mut options = fs::OpenOptions::new();
    let mut file = options.read(true).write(true).create(true).truncate(false).open(marker_path()).ok()?;
    file.try_lock().ok()?;
    let mut before = String::new();
    let _ = (&mut file).take(1024).read_to_string(&mut before);
    Some((file, before))
}

/// Leaves out the folders of the computer this was built on.
fn source_name(path: &str) -> &str {
    path.split_once("index.crates.io-")
        .and_then(|(_, rest)| rest.split_once(['/', '\\']))
        .map_or(path, |(_, name)| name)
}

fn write_crash(text: &str) {
    // One crash often causes more, but the first one is what matters.
    static CRASHED: AtomicBool = AtomicBool::new(false);
    if CRASHED.swap(true, Ordering::Relaxed) {
        return;
    }
    // The crash may have happened while the log was locked.
    let (activity, hidden) = match LOG.try_lock().as_deref() {
        Ok(Some(log)) => (log.activity.label(), log.hidden.clone()),
        _ => ("Unknown", Vec::new()),
    };
    let text = format!(
        "Jellyrust {} on {}, while: {activity}\n{}",
        env!("CARGO_PKG_VERSION"),
        timestamp(SystemTime::now()),
        scrub(text, &hidden)
    );
    let _ = config::write_private(&crash_path(), text.as_bytes());
}

// ------------------------------------------------------------------ notes

pub fn set_activity(activity: Activity) {
    with(|log| {
        if log.activity != activity {
            log.activity = activity;
            log.mark();
        }
    });
}

pub fn set_graphics(text: String) {
    with(|log| log.graphics = text);
}

/// Forgets the details of the previous video.
pub fn new_video() {
    with(|log| {
        log.video.clear();
        log.decoder.clear();
    });
}

pub fn video(name: &'static str, value: String) {
    with(|log| {
        log.video.insert(name, value);
    });
}

pub fn version(name: &'static str, value: String) {
    with(|log| {
        log.versions.insert(name, value);
    });
}

pub fn get_version(name: &str) -> Option<String> {
    lock().as_ref()?.versions.get(name).cloned()
}

/// How mpv prepares for drawing. The first messages are the interesting ones.
pub fn renderer(text: &str) {
    with(|log| {
        let text = scrub(text, &log.hidden);
        if log.renderer.len() < MAX_NOTES && !log.renderer.contains(&text) {
            log.renderer.push(text);
        }
    });
}

/// How mpv picks a decoder.
pub fn decoder(text: &str) {
    with(|log| {
        let text = scrub(text, &log.hidden);
        if log.decoder.back() != Some(&text) {
            push(&mut log.decoder, text);
        }
    });
}

pub fn problem(text: &str) {
    with(|log| {
        let text = scrub(text, &log.hidden);
        let seconds = log.started.elapsed().as_secs() as u32;
        if log.problems.back().is_none_or(|(_, last)| *last != text) {
            push(&mut log.problems, (seconds, text));
        }
    });
}

/// Keeps this name out of reports, except for very short ones.
pub fn hide(name: &str) {
    let name = name.trim();
    if name.chars().count() >= 3 {
        with(|log| {
            if !log.hidden.iter().any(|known| known == name) {
                log.hidden.push(name.to_owned());
                // Longer ones first, in case one contains another.
                log.hidden.sort_by_key(|name| std::cmp::Reverse(name.len()));
            }
        });
    }
}

fn push<T>(list: &mut VecDeque<T>, value: T) {
    if list.len() == MAX_NOTES {
        list.pop_front();
    }
    list.push_back(value);
}

impl Log {
    /// Records that the program is running, and what it's doing.
    fn mark(&mut self) {
        let Some(file) = &mut self.marker else { return };
        let text = format!(
            "Jellyrust {} on {}, while: {}",
            env!("CARGO_PKG_VERSION"),
            timestamp(SystemTime::now()),
            self.activity.label()
        );
        let _ = file.set_len(0).and_then(|()| file.rewind()).and_then(|()| file.write_all(text.as_bytes()));
    }
}

// --------------------------------------------------------------- readings

fn sample() {
    let (mut last, mut last_cpu) = (Instant::now(), system::cpu_time());
    loop {
        std::thread::sleep(INTERVAL);
        let (now, cpu, memory) = (Instant::now(), system::cpu_time(), system::memory());
        let cpu_percent = cpu.saturating_sub(last_cpu).as_secs_f32() / (now - last).as_secs_f32() * 100.0;
        (last, last_cpu) = (now, cpu);
        with(|log| {
            if log.samples.len() == MAX_SAMPLES {
                log.samples.pop_front();
            }
            let seconds = (now - log.started).as_secs() as u32;
            log.samples.push_back(Sample { seconds, activity: log.activity, memory, cpu_percent });
        });
    }
}

// ---------------------------------------------------------------- privacy

/// Takes out addresses, IDs, tokens, folders and the names in `hidden`.
fn scrub(text: &str, hidden: &[String]) -> String {
    let mut text = text.trim().to_owned();
    for name in hidden {
        text = replace_ignoring_case(&text, name, "<hidden>");
    }
    if let Some(home) = std::env::home_dir().and_then(|home| home.to_str().map(str::to_owned))
        && home.len() > 1
    {
        text = replace_ignoring_case(&text, &home, "<home>");
    }
    let mut out = String::with_capacity(text.len());
    for piece in text.split_inclusive(|c: char| c.is_whitespace() || "'\"()<>,;".contains(c)) {
        let word = piece.trim_end_matches(|c: char| c.is_whitespace() || "'\"()<>,;".contains(c));
        let rest = &piece[word.len()..];
        out.push_str(if word.contains("://") || word.parse::<std::net::IpAddr>().is_ok() || is_address(word) {
            "<address>"
        } else if has_id(word) {
            "<ID>"
        } else {
            word
        });
        out.push_str(rest);
    }
    match out.char_indices().nth(MAX_NOTE_LENGTH) {
        Some((end, _)) => format!("{}…", &out[..end]),
        None => out,
    }
}

fn replace_ignoring_case(text: &str, name: &str, with: &str) -> String {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let name: Vec<char> = name.chars().map(lower).collect();
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    while i < chars.len() {
        let is_word = |at: Option<&char>| at.is_some_and(|c| c.is_alphanumeric());
        let matches = chars.len() - i >= name.len() && chars[i..].iter().zip(&name).all(|(a, b)| lower(*a) == *b);
        // Not in the middle of another word.
        let whole =
            !is_word(i.checked_sub(1).and_then(|before| chars.get(before))) && !is_word(chars.get(i + name.len()));
        if matches && whole && !name.is_empty() {
            out.push_str(with);
            i += name.len();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// "10.0.0.2:8096" and "[::1]:8096".
fn is_address(word: &str) -> bool {
    word.trim_end_matches(['.', ':']).parse::<std::net::SocketAddr>().is_ok()
        || word.trim_end_matches(['.', ':']).parse::<std::net::IpAddr>().is_ok()
}

/// Jellyfin's IDs and tokens are 32 hexadecimal digits.
fn has_id(word: &str) -> bool {
    word.split(|c: char| !c.is_ascii_hexdigit() && c != '-')
        .any(|part| part.bytes().filter(u8::is_ascii_hexdigit).count() >= 24)
}

// ----------------------------------------------------------------- report

/// Writes the report to the downloads folder and returns its path.
pub fn save(settings: &str) -> io::Result<PathBuf> {
    let text = {
        let log = lock();
        let log = log.as_ref().ok_or(io::ErrorKind::NotFound)?;
        log.write(settings)
    };
    let now = timestamp(SystemTime::now());
    let name: String =
        now.chars().filter(|c| c.is_ascii_digit() || *c == ' ').map(|c| if c == ' ' { '-' } else { c }).collect();
    let folder = system::downloads().filter(|folder| folder.is_dir()).or_else(std::env::home_dir);
    let path = folder.ok_or(io::ErrorKind::NotFound)?.join(format!("jellyrust-report-{}.txt", name.trim_matches('-')));
    config::write_private(&path, text.as_bytes())?;
    Ok(path)
}

#[cfg(feature = "e2e")]
pub fn print() {
    with(|log| println!("{}", log.write("")));
}

impl Log {
    fn write(&self, settings: &str) -> String {
        let mut out = String::new();
        let mut line = |text: &str| {
            out.push_str(text);
            // So that it also looks right in old versions of Notepad.
            out.push_str(if cfg!(windows) { "\r\n" } else { "\n" });
        };
        let now = system::memory();
        line("JELLYRUST REPORT");
        line("");
        line("Addresses, user names, titles, IDs and sign-in tokens are left out. Still, have a look");
        line("before sharing this. Jellyrust never sends it by itself.");
        line("");
        line(&format!("Saved:     {}", timestamp(SystemTime::now())));
        line(&format!("Jellyrust: {} ({})", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH));
        line(&format!("System:    {}", system::describe()));
        line(&format!("Graphics:  {}", self.graphics));
        line(&format!("Settings:  {settings}"));
        for (name, value) in &self.versions {
            line(&format!("{:<10} {value}", format!("{name}:")));
        }
        line(&format!("Running:   {}", clock(self.started.elapsed().as_secs() as u32)));
        line(&format!(
            "Memory:    {:.0} MB private, {:.0} MB with shared",
            now.private as f64 / MB,
            now.total as f64 / MB
        ));

        line("");
        line("LAST CRASH");
        for text in self.last_crash.as_deref().unwrap_or("None").lines() {
            line(&format!("  {}", scrub(text, &self.hidden)));
        }

        line("");
        line("MEMORY AND PROCESSOR, private memory in MB and percent of one core");
        line(&format!("  {:<28} {:>6} {:>8} {:>8} {:>6} {:>6}", "", "time", "average", "highest", "CPU", "max"));
        let mut groups: BTreeMap<Activity, Vec<&Sample>> = BTreeMap::new();
        for sample in &self.samples {
            groups.entry(sample.activity).or_default().push(sample);
        }
        for (activity, samples) in &groups {
            let count = samples.len() as f64;
            let memory = || samples.iter().map(|s| s.memory.private as f64 / MB);
            let cpu = || samples.iter().map(|s| f64::from(s.cpu_percent));
            line(&format!(
                "  {:<28} {:>6} {:>8.0} {:>8.0} {:>6.1} {:>6.1}",
                activity.label(),
                clock((samples.len() as u64 * INTERVAL.as_secs()) as u32),
                memory().sum::<f64>() / count,
                memory().fold(0.0, f64::max),
                cpu().sum::<f64>() / count,
                cpu().fold(0.0, f64::max),
            ));
        }

        line("");
        line("LATEST VIDEO");
        if self.video.is_empty() {
            line("  None");
        }
        for (name, value) in &self.video {
            line(&format!("  {name:<20} {}", scrub(value, &self.hidden)));
        }

        line("");
        line("HOW ITS DECODER WAS CHOSEN");
        for note in self.renderer.iter().chain(&self.decoder) {
            line(&format!("  {note}"));
        }

        line("");
        line("PROBLEMS");
        if self.problems.is_empty() {
            line("  None");
        }
        for (seconds, text) in &self.problems {
            line(&format!("  {:>8}  {text}", clock(*seconds)));
        }

        line("");
        line("OVER TIME, private MB / with shared MB / CPU");
        // Every reading at first and around changes, otherwise one per minute.
        let mut last: Option<&Sample> = None;
        for sample in &self.samples {
            let changed = last.is_none_or(|l| {
                l.activity != sample.activity
                    || l.memory.private.abs_diff(sample.memory.private) > 10 * 1024 * 1024
                    || sample.seconds - l.seconds >= 60
            });
            if changed {
                line(&format!(
                    "  {:>8}  {:>5.0} {:>5.0} {:>6.1}%  {}",
                    clock(sample.seconds),
                    sample.memory.private as f64 / MB,
                    sample.memory.total as f64 / MB,
                    sample.cpu_percent,
                    sample.activity.label()
                ));
                last = Some(sample);
            }
        }
        out
    }
}

fn clock(seconds: u32) -> String {
    crate::ui::clock(f64::from(seconds))
}

/// "2027-01-31 18:05:00 UTC"
fn timestamp(time: SystemTime) -> String {
    let seconds = time.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // Howard Hinnant's algorithm, which counts years from March.
    let days = seconds / 86400 + 719_468;
    let era_day = days % 146_097;
    let year_of_era = (era_day - era_day / 1460 + era_day / 36524 - era_day / 146_096) / 365;
    let day_of_year = era_day - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = days / 146_097 * 400 + year_of_era + u64::from(month <= 2);
    let (h, m, s) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let mut out = String::new();
    let _ = write!(out, "{year}-{month:02}-{day:02} {h:02}:{m:02}:{s:02} UTC");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_details_are_removed() {
        let hidden = ["The Secret Film".to_owned(), "nas.example.com".to_owned(), "maria".to_owned()];
        let text = "Failed to open http://10.0.0.5:8096/Videos/0123456789abcdef0123456789abcdef/stream?x=1: \
                    the secret film, Maria at NAS.example.com, 192.168.1.2:80 or 10.1.2.3, \
                    token=\"0123456789abcdef0123456789abcdef\" on fe80::1";
        let clean = scrub(text, &hidden);
        for secret in ["10.", "8096", "abcdef", "ecret", "aria", "xample", "192", "fe80", "stream"] {
            assert!(!clean.contains(secret), "{secret} is still in {clean}");
        }
        assert!(clean.starts_with("Failed to open <address>"), "{clean}");
        // What's useful stays.
        let useful = "Using hardware decoding (d3d11va-copy), 1920x1080 at 23.976, error 0xC0000005, mpv 0.42.0";
        assert_eq!(scrub(useful, &hidden), useful);
    }

    #[test]
    fn readings_make_sense() {
        let memory = system::memory();
        assert!(memory.private > 100_000 && memory.total >= memory.private, "{} {}", memory.private, memory.total);
        let before = system::cpu_time();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(80) {
            std::hint::black_box(start);
        }
        assert!(system::cpu_time() > before);
        assert!(!system::describe().is_empty());
    }

    #[test]
    fn crash_locations_are_short() {
        assert_eq!(
            source_name("/home/me/.cargo/registry/src/index.crates.io-1a2b/x-1.0/src/lib.rs"),
            "x-1.0/src/lib.rs"
        );
        assert_eq!(source_name("C:\\cargo\\index.crates.io-1a2b\\x-1.0\\src\\lib.rs"), "x-1.0\\src\\lib.rs");
        assert_eq!(source_name("src/app.rs"), "src/app.rs");
    }

    #[test]
    fn formats_dates() {
        let at = |seconds| timestamp(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
        assert_eq!(at(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(at(951_827_696), "2000-02-29 12:34:56 UTC");
        assert_eq!(at(1_798_761_599), "2026-12-31 23:59:59 UTC");
    }
}
