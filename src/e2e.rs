//! Scripted UI driver for end-to-end tests, compiled only with `--features e2e`.
//!
//! `JELLYRUST_E2E` names a script with one command per line:
//! `wait MS`, `move X Y`, `click X Y`, `wheel DY`, `key NAME`, `text STRING`,
//! `side back|forward`, `mem LABEL`,
//! `textenv VAR`, `shot FILE.ppm`, `state`, `report`, `size W H`, `minimize on|off`,
//! `fullscreen on|off`, `losegpu`, `panic TEXT`, `crash`, `quit`.

use egui::{self, Event, Key, Modifiers, PointerButton, pos2, vec2};
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::VecDeque;
use std::io::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub struct Driver {
    steps: VecDeque<String>,
    resume_at: Instant,
    pointer: egui::Pos2,
    pub dump_state: bool,
    started: Instant,
    frames: u64,
}

impl Driver {
    pub fn from_env() -> Option<Self> {
        let script = std::fs::read_to_string(std::env::var_os("JELLYRUST_E2E")?).ok()?;
        Some(Self {
            steps: script.lines().map(str::trim).filter(|l| !l.is_empty()).map(Into::into).collect(),
            resume_at: Instant::now(),
            pointer: pos2(0.0, 0.0),
            dump_state: false,
            started: Instant::now(),
            frames: 0,
        })
    }

    /// Schedules the next step. Requests made in `inject` would be forgotten when
    /// the frame starts.
    pub fn schedule(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        if self.frames == 1 {
            let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
            let start: f64 = stat.split(' ').nth(21).and_then(|t| t.parse().ok()).unwrap_or(0.0);
            let uptime = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
            let uptime: f64 = uptime.split(' ').next().and_then(|t| t.parse().ok()).unwrap_or(0.0);
            println!("first frame {:.0} ms after the process started", (uptime - start / 100.0) * 1000.0);
        }
        if !self.steps.is_empty() {
            ctx.request_repaint_after(self.resume_at.saturating_duration_since(Instant::now()));
        }
    }

    /// Frames drawn and milliseconds since the app was created.
    pub fn stats(&self) -> (u64, u128) {
        (self.frames, self.started.elapsed().as_millis())
    }

    /// Runs at most one step per frame, so the UI sees each one separately.
    pub fn inject(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // Real input would make runs irreproducible.
        input.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone));
        if Instant::now() < self.resume_at {
            return;
        }
        let Some(step) = self.steps.pop_front() else { return };
        let (command, rest) = step.split_once(' ').unwrap_or((&step, ""));
        let numbers: Vec<f32> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        match command {
            "wait" => self.resume_at = Instant::now() + Duration::from_millis(numbers[0] as u64),
            "move" | "click" => {
                self.pointer = pos2(numbers[0], numbers[1]);
                input.events.push(Event::PointerMoved(self.pointer));
                if command == "click" {
                    self.steps.push_front("release".into());
                    self.steps.push_front("press".into());
                }
            }
            "press" | "release" => input.events.push(Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Primary,
                pressed: command == "press",
                modifiers: Modifiers::NONE,
            }),
            "side" => {
                let button = if rest == "back" { PointerButton::Extra1 } else { PointerButton::Extra2 };
                for pressed in [true, false] {
                    input.events.push(Event::PointerButton {
                        pos: self.pointer,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            "mem" => println!("mem {rest:<22} {}", memory()),
            "wheel" => input.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                source: egui::MouseWheelSource::Unknown,
                delta: vec2(0.0, numbers[0]),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }),
            "key" => {
                let key = Key::from_name(rest).expect("unknown key");
                for pressed in [true, false] {
                    input.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            "text" => input.events.push(Event::Text(rest.into())),
            "textenv" => input.events.push(Event::Text(std::env::var(rest).expect("unset variable"))),
            "shot" => {
                let path = rest.to_owned();
                ctx.request_screenshot(move |image| {
                    let mut out = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
                    out.extend(image.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]));
                    std::fs::File::create(path).and_then(|mut f| f.write_all(&out)).expect("screenshot");
                });
            }
            "state" => self.dump_state = true,
            "report" => crate::report::print(),
            "size" => ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(numbers[0], numbers[1]))),
            "minimize" => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(rest == "on")),
            "fullscreen" => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(rest == "on")),
            #[cfg(windows)]
            "losegpu" => LOSE_GPU.store(true, Ordering::Relaxed),
            "panic" => panic!("{rest}"),
            // SAFETY: Not at all. This tests what happens when a library crashes.
            "crash" => unsafe { std::ptr::null_mut::<u32>().write_volatile(1) },
            "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            other => panic!("unknown e2e command {other}"),
        }
    }
}

/// Makes the window believe that the graphics driver was restarted.
#[cfg(windows)]
pub static LOSE_GPU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Counts what Rust code has allocated, to tell live data from allocator overhead.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);

// SAFETY: Forwards everything to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        // SAFETY: Same contract as ours.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: Same contract as ours.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        LIVE.fetch_add(size, Ordering::Relaxed);
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: Same contract as ours.
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Memory used by this process alone, and by its graphics buffers, in MB.
fn memory() -> String {
    let field = |text: &str, key: &str| -> u64 {
        let values = text.lines().filter_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse::<u64>().ok());
        values.sum()
    };
    let smaps = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let (clean, dirty) = (field(&smaps, "Private_Clean:"), field(&smaps, "Private_Dirty:"));
    // Every descriptor of the same client reports the same numbers.
    let gpu = std::fs::read_dir("/proc/self/fdinfo").into_iter().flatten().flatten().filter_map(|entry| {
        let info = std::fs::read_to_string(entry.path()).ok()?;
        info.contains("drm-client-id").then(|| (field(&info, "drm-memory-vram:"), field(&info, "drm-memory-gtt:")))
    });
    let (vram, gtt) = gpu.max().unwrap_or_default();
    // SAFETY: No preconditions.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let (used, unused) = unsafe {
        let heap = libc::mallinfo2();
        (heap.uordblks + heap.hblkhd, heap.fordblks)
    };
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    let (used, unused) = (0, 0);
    format!(
        "rust={:.1} malloc={:.1} unused={:.1} | huge={:.1} private={:.1} (dirty={:.1}) pss={:.1} rss={:.1} vram={:.1} gtt={:.1} threads={}",
        LIVE.load(Ordering::Relaxed) as f64 / 1048576.0,
        used as f64 / 1048576.0,
        unused as f64 / 1048576.0,
        field(&smaps, "AnonHugePages:") as f64 / 1024.0,
        (clean + dirty) as f64 / 1024.0,
        dirty as f64 / 1024.0,
        field(&smaps, "Pss:") as f64 / 1024.0,
        field(&smaps, "Rss:") as f64 / 1024.0,
        vram as f64 / 1024.0,
        gtt as f64 / 1024.0,
        std::fs::read_dir("/proc/self/task").map_or(0, Iterator::count),
    )
}
