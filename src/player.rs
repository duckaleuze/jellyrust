//! Playback: session state, server reports and the on-screen controls.

use crate::api::{
    Item, MediaStream, PlayOptions, Previews, Progress, ReportKind, Segment, SegmentKind, Stream, TICKS_PER_SECOND,
};
use crate::config::Config;
use crate::mpv::{Event, Mpv, Value};
use crate::net::{Net, Res};
use crate::ui::{self, BITRATES, icon_button_with, icons::Icon, text_line};
use crate::{report, theme};
use egui::{
    self, Align, Button, Color32, CursorIcon, Key, Layout, Modifiers, Popup, PopupCloseBehavior, Rect, Response,
    RichText, Sense, Shape, Spinner, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand, containers::menu::MenuConfig,
    containers::menu::SubMenuButton, pos2, vec2,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const CONTROLS_TIMEOUT: Duration = Duration::from_millis(2500);
const NOTICE_TIME: Duration = Duration::from_secs(6);
const SHORT_NOTICE_TIME: Duration = Duration::from_millis(1500);
/// How long a button to skip something shows by itself. After that it comes and
/// goes with the controls.
const SKIP_TIME: Duration = Duration::from_secs(8);
/// How long preview pictures stay in memory after the last look at them.
const SHEET_TIME: Duration = Duration::from_secs(10);
/// Credits that end this close to the end of the file are the last thing in it.
const END_MARGIN: f64 = 20.0;
const SPEEDS: [f64; 8] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0];
const SUBTITLE_SIZES: [(f64, &str); 5] =
    [(0.75, "Small"), (1.0, "Normal"), (1.25, "Large"), (1.5, "Larger"), (2.0, "Largest")];
/// Of the preview pictures on the seek bar.
const PREVIEW_WIDTH: f32 = 240.0;
const DELAY_STEP: f64 = 0.1;
const MAX_DELAY: f64 = 60.0;
const REPORT_INTERVAL: Duration = Duration::from_secs(10);
/// Between the controls and the edge of the window.
const EDGE: f32 = 16.0;
const BAR_HEIGHT: f32 = 96.0;
/// Of everything on top of the video.
const OPACITY: f32 = 0.93;
/// Narrower than this, there's no room for the volume slider.
const NARROW: f32 = 600.0;

/// What the app should do after the player has run.
pub enum Outcome {
    Continue,
    Close,
    Play(Box<Item>),
}

#[derive(PartialEq, Debug)]
enum Phase {
    /// Waiting for the server, or for mpv to open the stream.
    Opening,
    Playing,
    Failed(String),
}

#[derive(Debug, PartialEq)]
struct Track {
    id: i64,
    kind: String,
    /// The index in the file, matching Jellyfin's stream index.
    index: Option<i64>,
    /// The URL, for subtitles loaded separately.
    external: Option<String>,
}

fn parse_tracks(json: &str) -> Vec<Track> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    list.iter()
        .filter_map(|track| {
            let external = track["external"].as_bool() == Some(true);
            Some(Track {
                id: track["id"].as_i64()?,
                kind: track["type"].as_str()?.to_owned(),
                index: track["ff-index"].as_i64().filter(|_| !external),
                external: track["external-filename"].as_str().filter(|_| external).map(Into::into),
            })
        })
        .collect()
}

pub struct Player {
    item: Item,
    previous: Option<Item>,
    next: Option<Item>,
    phase: Phase,
    /// Matches stream replies to the latest request.
    request: u64,
    stream: Option<Stream>,
    options: PlayOptions,
    tracks: Vec<Track>,
    /// Whether the chosen audio and subtitles still have to be applied.
    tracks_pending: bool,
    audio: Option<i64>,
    subtitle: Option<i64>,

    position: f64,
    duration: f64,
    buffered: f64,
    paused: bool,
    buffering: bool,
    hwdec: String,
    volume: f64,

    /// Whether the server has been told about this session.
    reported: bool,
    last_report: Instant,
    report_now: bool,

    /// A short message, and when it disappears on its own.
    notice: Option<(String, Option<Instant>)>,
    last_activity: Instant,
    /// Where subtitles are, in percent from the top. mpv's own may be different before it's set.
    subtitles_at: Option<u32>,
    dragging: Option<f32>,

    segments: Vec<Segment>,
    /// The start of the segment being played, and since when it has been.
    in_segment: Option<(f64, Instant)>,
    previews: Option<Previews>,
    /// The sheet of preview pictures in memory. Without a picture if it couldn't
    /// be loaded.
    sheet: Option<(u32, Option<egui::TextureHandle>)>,
    sheet_loading: bool,
    sheet_used: Instant,
    /// Whether the pointer is on the seek bar.
    looking_ahead: bool,
    speed: f64,
    subtitle_delay: f64,
}

impl Player {
    pub fn new(item: Item, from_start: bool, speed: f64, net: &Net, config: &Config) -> Self {
        let start = if from_start { 0.0 } else { item.resume_seconds() };
        let now = Instant::now();
        let mut player = Self {
            previous: None,
            next: None,
            phase: Phase::Opening,
            request: 0,
            stream: None,
            options: PlayOptions { max_bitrate: config.max_bitrate, ..Default::default() },
            tracks: Vec::new(),
            tracks_pending: false,
            audio: None,
            subtitle: None,
            position: start,
            duration: item.run_time_ticks.unwrap_or(0) as f64 / TICKS_PER_SECOND,
            buffered: 0.0,
            paused: false,
            buffering: true,
            hwdec: String::new(),
            volume: config.volume,
            reported: false,
            last_report: now,
            report_now: false,
            notice: None,
            last_activity: now,
            subtitles_at: None,
            dragging: None,
            segments: Vec::new(),
            in_segment: None,
            previews: None,
            sheet: None,
            sheet_loading: false,
            sheet_used: now,
            looking_ahead: false,
            speed,
            subtitle_delay: 0.0,
            item,
        };
        net.segments(player.item.id.clone());
        if player.item.kind == "Episode"
            && let Some(series) = player.item.series_id.clone()
        {
            net.adjacent(series, player.item.id.clone());
        }
        player.request_stream(net);
        player
    }

    #[cfg(feature = "e2e")]
    pub fn describe(&self) -> String {
        format!(
            "{:?} speed={} delay={:.1} segments={} sheet={:?} phase={:?} pos={:.1}/{:.1} buffered={:.1} paused={} buffering={} hwdec={} transcoding={:?} audio={:?} sub={:?} vol={} tracks={} next={:?}",
            self.item.name,
            self.speed,
            self.subtitle_delay,
            self.segments.len(),
            self.sheet.as_ref().map(|(n, texture)| (n, texture.is_some())),
            self.phase,
            self.position,
            self.duration,
            self.buffered,
            self.paused,
            self.buffering,
            self.hwdec,
            self.stream.as_ref().map(|s| s.transcoding),
            self.audio,
            self.subtitle,
            self.volume,
            self.tracks.len(),
            self.next.as_ref().map(|n| &n.name),
        )
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn is_playing(&self) -> bool {
        self.phase == Phase::Playing && !self.paused
    }

    // ------------------------------------------------------------- session

    fn request_stream(&mut self, net: &Net) {
        static REQUESTS: AtomicU64 = AtomicU64::new(1);
        self.request = REQUESTS.fetch_add(1, Ordering::Relaxed);
        self.phase = Phase::Opening;
        self.buffering = true;
        self.notice = None;
        self.options.start_ticks = (self.position * TICKS_PER_SECOND) as i64;
        net.open_stream(self.request, self.item.id.clone(), self.options.clone());
    }

    /// Reopens the stream where it is, with changed options.
    fn restart(&mut self, net: &Net, mpv: &Mpv) {
        self.stop(net);
        let _ = mpv.command(&["stop"]);
        self.options.media_source_id = self.stream.take().map(|s| s.media_source_id);
        self.options.audio_index = self.audio;
        self.options.subtitle_index = Some(self.subtitle.unwrap_or(-1));
        self.request_stream(net);
    }

    /// Continues where it was, with a new mpv and nothing left on the graphics card.
    #[cfg(windows)]
    pub fn restart_after_loss(&mut self, net: &Net, mpv: &Mpv) {
        self.sheet = None;
        self.restart(net, mpv);
    }

    pub fn on_stream(
        &mut self,
        request: u64,
        result: Res<Stream>,
        mpv: &Mpv,
        net: &Net,
        config: &Config,
        header: &str,
    ) {
        if request != self.request {
            return;
        }
        let opened = result.map_err(|e| e.to_string()).and_then(|stream| {
            mpv.set("volume", &format!("{:.0}", self.volume))?;
            mpv.set("speed", &self.speed.to_string())?;
            mpv.set("sub-delay", &format!("{:.2}", self.subtitle_delay))?;
            mpv.set("sub-scale", &config.subtitle_scale.to_string())?;
            if stream.transcoding {
                mpv.load_hls(&stream.url, self.position)?;
            } else {
                mpv.load_file(&stream.url, header, self.position)?;
            }
            Ok(stream)
        });
        match opened {
            Ok(stream) => {
                self.audio = stream.audio_index;
                self.subtitle = stream.subtitle_index;
                self.tracks.clear();
                self.tracks_pending = true;
                report::video("transcoding", if stream.transcoding { "yes" } else { "no" }.into());
                if self.previews.is_none() {
                    net.previews(self.item.id.clone(), stream.media_source_id.clone());
                }
                self.stream = Some(stream);
            }
            Err(e) => self.fail(e),
        }
    }

    fn fail(&mut self, message: String) {
        report::problem(&message);
        self.phase = Phase::Failed(message);
    }

    pub fn on_segments(&mut self, item: &str, segments: Vec<Segment>) {
        if item == self.item.id {
            self.segments = segments;
        }
    }

    pub fn on_previews(&mut self, item: &str, previews: Option<Previews>) {
        if item == self.item.id {
            self.previews = previews;
        }
    }

    pub fn on_sheet(&mut self, item: &str, sheet: u32, texture: Option<egui::TextureHandle>) {
        if item == self.item.id {
            self.sheet_loading = false;
            self.sheet = Some((sheet, texture));
        }
    }

    pub fn on_adjacent(&mut self, episode: &str, previous: Option<Item>, next: Option<Item>) {
        if episode == self.item.id {
            self.previous = previous;
            self.next = next;
        }
    }

    fn report(&mut self, kind: ReportKind, net: &Net) {
        let Some(stream) = &self.stream else { return };
        self.last_report = Instant::now();
        self.report_now = false;
        net.report(
            kind,
            Progress {
                item_id: self.item.id.clone(),
                media_source_id: stream.media_source_id.clone(),
                play_session_id: stream.play_session_id.clone(),
                position_ticks: (self.position.max(0.0) * TICKS_PER_SECOND) as i64,
                paused: self.paused,
                transcoding: stream.transcoding,
                audio_index: self.audio,
                subtitle_index: self.subtitle,
                volume: self.volume as i32,
            },
        );
    }

    /// Tells the server that playback ended, which saves the position. Nothing
    /// is sent if playback never began, so a failure can't erase old progress.
    pub fn stop(&mut self, net: &Net) {
        if std::mem::take(&mut self.reported) {
            self.report(ReportKind::Stop, net);
        }
    }

    // -------------------------------------------------------------- events

    pub fn logic(&mut self, ctx: &egui::Context, mpv: &Mpv, net: &Net, config: &Config) -> Outcome {
        while let Some(event) = mpv.poll() {
            match event {
                Event::Property("mpv-version", Value::Text(v)) => report::version("mpv", v),
                Event::Property("ffmpeg-version", Value::Text(v)) => report::version("FFmpeg", v),
                // Leftovers from the previous file.
                _ if self.stream.is_none() => {}
                Event::FileLoaded => {
                    self.phase = Phase::Playing;
                    self.apply_tracks(mpv);
                }
                Event::PlaybackRestart => {
                    self.buffering = false;
                    if !self.reported {
                        self.reported = true;
                        self.report(ReportKind::Start, net);
                    }
                    self.report_now = true;
                }
                Event::EndOfFile => {
                    // A dropped connection also looks like the end of the file.
                    if self.duration > 0.0 && self.position < self.duration - 15.0 {
                        self.fail("The connection to the server was lost.".into());
                        continue;
                    }
                    self.position = self.position.max(self.duration);
                    return match self.next.take().filter(|_| config.autoplay_next) {
                        Some(next) => Outcome::Play(Box::new(next)),
                        None => Outcome::Close,
                    };
                }
                Event::Failed(reason) => {
                    self.fail(format!("This video can't be played ({reason})."));
                }
                Event::SubtitleAdded(true) => self.notice = None,
                Event::SubtitleAdded(false) => {
                    // Replacing the file also cancels this, which isn't a failure.
                    if self.notice.take().is_some() {
                        self.subtitle = None;
                        self.notify("The subtitles couldn't be loaded. Try selecting them again.");
                    }
                }
                Event::Shutdown => return Outcome::Close,
                Event::Property(name, value) => self.on_property(name, value, mpv),
            }
        }

        if self.sheet.is_some() && self.sheet_used.elapsed() > SHEET_TIME {
            self.sheet = None;
        }

        if self.reported && self.phase == Phase::Playing {
            let elapsed = self.last_report.elapsed();
            if elapsed >= REPORT_INTERVAL || (self.report_now && elapsed > Duration::from_millis(500)) {
                self.report(ReportKind::Progress, net);
            }
            // While paused nothing else wakes us, and the server needs to hear
            // from us or it ends the transcode.
            let wait = if self.report_now { Duration::from_millis(510) } else { REPORT_INTERVAL };
            ctx.request_repaint_after(wait.saturating_sub(self.last_report.elapsed()));
        }
        Outcome::Continue
    }

    fn on_property(&mut self, name: &str, value: Value, mpv: &Mpv) {
        match (name, value) {
            // Between loading a file and its first frame mpv still reports 0.
            ("time-pos", Value::Double(v)) if !self.buffering => self.position = v,
            ("duration", Value::Double(v)) if v > 0.0 => self.duration = v,
            ("demuxer-cache-time", Value::Double(v)) => self.buffered = v,
            ("pause", Value::Flag(v)) => {
                self.paused = v;
                self.report_now = true;
            }
            ("paused-for-cache" | "seeking", Value::Flag(v)) => {
                if self.phase == Phase::Playing {
                    self.buffering = v;
                }
            }
            ("track-list", Value::Text(json)) => {
                self.tracks = parse_tracks(&json);
                self.apply_tracks(mpv);
            }
            ("hwdec-current", Value::Text(v)) => {
                report::video("hardware decoding", v.clone());
                self.hwdec = v;
            }
            ("video-params", Value::Text(json)) => {
                let params: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                let get = |key: &str| params[key].as_str().map_or_else(|| params[key].to_string(), Into::into);
                let size = format!("{}x{}", get("w"), get("h"));
                let format = [get("pixelformat"), get("hw-pixelformat"), get("colormatrix"), get("gamma")].join(" ");
                report::video("size", size);
                report::video("format", format.replace("null", "-"));
            }
            ("video-codec", Value::Text(v)) => report::video("video codec", v),
            ("container-fps", Value::Text(v)) => report::video("frames per second", v),
            ("frame-drop-count", Value::Text(v)) => report::video("frames dropped late", v),
            ("decoder-frame-drop-count", Value::Text(v)) => report::video("frames not decoded", v),
            ("audio-codec-name", Value::Text(v)) => report::video("audio codec", v),
            ("current-ao", Value::Text(v)) => report::video("audio output", v),
            _ => {}
        }
    }

    // -------------------------------------------------------------- tracks

    fn streams<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a MediaStream> {
        self.stream.iter().flat_map(|s| &s.streams).filter(move |s| s.kind == kind)
    }

    /// Selects the audio and subtitles the server suggested, once both the file
    /// and its track list are there.
    fn apply_tracks(&mut self, mpv: &Mpv) {
        if !self.tracks_pending || self.phase != Phase::Playing || self.tracks.is_empty() {
            return;
        }
        self.tracks_pending = false;
        if let Some(audio) = self.audio {
            self.show_audio(audio, mpv);
        }
        if let Some(subtitle) = self.subtitle {
            self.show_subtitle(subtitle, mpv);
        }
    }

    fn embedded(&self, kind: &str, index: i64) -> Option<&Track> {
        // A transcode has its own numbering.
        if self.stream.as_ref().is_none_or(|s| s.transcoding) {
            return None;
        }
        self.tracks.iter().find(|t| t.kind == kind && t.index == Some(index))
    }

    /// Returns whether the track is available without reopening the stream.
    fn show_audio(&self, index: i64, mpv: &Mpv) -> bool {
        match self.embedded("audio", index) {
            Some(track) => mpv.set("aid", &track.id.to_string()).is_ok(),
            None => false,
        }
    }

    fn show_subtitle(&mut self, index: i64, mpv: &Mpv) -> bool {
        if let Some(track) = self.embedded("sub", index) {
            return mpv.set("sid", &track.id.to_string()).is_ok();
        }
        let Some(stream) = self.streams("Subtitle").find(|s| s.index == index) else { return false };
        let Some(url) = stream.delivery_url.as_deref() else { return false };
        match self.tracks.iter().find(|t| t.external.as_deref() == Some(url)) {
            Some(track) => mpv.set("sid", &track.id.to_string()).is_ok(),
            None => {
                let title = stream.display_title.as_deref().unwrap_or("Subtitles");
                let started = mpv.add_subtitle(url, title).is_ok();
                // The server may have to extract them from the video first,
                // which can take a while.
                self.notice = started.then(|| ("Loading subtitles…".into(), None));
                started
            }
        }
    }

    fn select_audio(&mut self, index: i64, mpv: &Mpv, net: &Net) {
        self.audio = Some(index);
        self.report_now = true;
        if !self.show_audio(index, mpv) {
            self.restart(net, mpv);
        }
    }

    fn select_subtitle(&mut self, index: Option<i64>, mpv: &Mpv, net: &Net) {
        // Subtitles without a file of their own are part of the picture.
        let burned_in = self.subtitle.is_some_and(|current| {
            self.embedded("sub", current).is_none()
                && self.streams("Subtitle").any(|s| s.index == current && s.delivery_url.is_none())
        });
        self.subtitle = index;
        self.report_now = true;
        let _ = mpv.set("sid", "no");
        let shown = index.is_none_or(|index| self.show_subtitle(index, mpv));
        if burned_in || !shown {
            self.restart(net, mpv);
        }
    }

    // ------------------------------------------------------------ controls

    fn seek_to(&mut self, seconds: f64, mpv: &Mpv) {
        let end = if self.duration > 0.0 { self.duration - 1.0 } else { f64::MAX };
        let target = seconds.clamp(0.0, end.max(0.0));
        if self.phase == Phase::Playing && mpv.command(&["seek", &format!("{target:.3}"), "absolute+exact"]).is_ok() {
            self.position = target;
            self.buffering = true;
            self.report_now = true;
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Some(Instant::now() + NOTICE_TIME)));
    }

    fn set_speed(&mut self, speed: f64, mpv: &Mpv) {
        if mpv.set("speed", &speed.to_string()).is_ok() {
            self.speed = speed;
        }
    }

    /// Goes to the next speed up or down.
    fn step_speed(&mut self, up: bool, mpv: &Mpv) {
        let next = if up {
            SPEEDS.into_iter().find(|s| *s > self.speed)
        } else {
            SPEEDS.into_iter().rev().find(|s| *s < self.speed)
        };
        if let Some(speed) = next {
            self.set_speed(speed, mpv);
        }
        self.notice = Some((format!("Speed {}x", self.speed), Some(Instant::now() + SHORT_NOTICE_TIME)));
    }

    /// Positive delays show subtitles later.
    fn set_subtitle_delay(&mut self, seconds: f64, mpv: &Mpv) {
        // Rounded, so that steps add up to exactly zero.
        let delay = (seconds.clamp(-MAX_DELAY, MAX_DELAY) * 10.0).round() / 10.0;
        if mpv.set("sub-delay", &format!("{delay:.1}")).is_ok() {
            self.subtitle_delay = delay;
        }
    }

    /// What's being played, if it can be skipped.
    fn segment(&self) -> Option<Segment> {
        let inside = |s: &&Segment| (s.start..s.end - 1.0).contains(&self.position);
        self.segments.iter().find(inside).copied().filter(|_| self.phase == Phase::Playing)
    }

    /// Whether nothing but these credits is left.
    fn is_ending(&self, segment: Segment) -> bool {
        segment.kind == SegmentKind::Credits && self.duration > 0.0 && segment.end >= self.duration - END_MARGIN
    }

    fn skip(&mut self, mpv: &Mpv, outcome: &mut Outcome) {
        let Some(segment) = self.segment() else { return };
        if self.is_ending(segment) {
            // Counts as watched to the end.
            self.position = self.duration;
            *outcome = self.next.take().map_or(Outcome::Close, |next| Outcome::Play(Box::new(next)));
        } else {
            self.seek_to(segment.end, mpv);
        }
    }

    fn skip_button(&mut self, ui: &mut Ui, screen: Rect, controls: bool, mpv: &Mpv, outcome: &mut Outcome) {
        let Some(segment) = self.segment() else {
            self.in_segment = None;
            return;
        };
        let since = match self.in_segment {
            Some((start, since)) if start == segment.start => since,
            _ => self.in_segment.insert((segment.start, Instant::now())).1,
        };
        if since.elapsed() > SKIP_TIME && !controls {
            return;
        }
        let label = match segment.kind {
            SegmentKind::Credits if self.is_ending(segment) && self.next.is_some() => "Next episode",
            SegmentKind::Credits => "Skip credits",
            SegmentKind::Intro => "Skip intro",
            SegmentKind::Recap => "Skip recap",
            SegmentKind::Commercial => "Skip ad",
            SegmentKind::Preview => "Skip preview",
        };
        let c = theme::player();
        let size = vec2(136.0, 38.0);
        let rect = Rect::from_min_size(screen.max - vec2(EDGE, EDGE + BAR_HEIGHT + 12.0) - size, size);
        let button = Button::new(RichText::new(label).size(15.0)).fill(c.bg.gamma_multiply(OPACITY));
        let button = button.stroke(Stroke::new(1.0, c.text.gamma_multiply(0.35)));
        if ui.put(rect, button).clicked() {
            self.skip(mpv, outcome);
        }
    }

    fn toggle_pause(&mut self, mpv: &Mpv) {
        let _ = mpv.set("pause", if self.paused { "no" } else { "yes" });
    }

    fn set_volume(&mut self, volume: f64, mpv: &Mpv, config: &mut Config) {
        self.volume = volume.clamp(0.0, 100.0).round();
        config.volume = self.volume;
        let _ = mpv.set("volume", &format!("{:.0}", self.volume));
    }

    pub fn ui(&mut self, ui: &mut Ui, mpv: &Mpv, net: &Net, config: &mut Config) -> Outcome {
        let ctx = ui.ctx().clone();
        // Light themes are too bright next to a video.
        *ui.visuals_mut() = theme::player().visuals();
        let screen = ui.max_rect();
        let fullscreen = ui.input(|i| i.viewport().fullscreen == Some(true));
        let surface = ui.interact(screen, ui.scope_id().with("video"), Sense::click());

        if self.stream.is_some() {
            ui.painter().add(egui::PaintCallback { rect: screen, callback: mpv.renderer().callback() });
        } else {
            ui.painter().rect_filled(screen, 0, Color32::BLACK);
        }

        let menu_open = Popup::is_any_open(&ctx);
        let active =
            ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_down() || !i.events.is_empty());
        if active || menu_open || self.dragging.is_some() {
            self.last_activity = Instant::now();
        }

        let mut outcome = Outcome::Continue;
        if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) {
            outcome = Outcome::Close;
        }
        if !menu_open {
            if surface.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
            }
            if surface.clicked() {
                self.toggle_pause(mpv);
            }
            let wheel = ui.input(|i| i.smooth_scroll_delta().y);
            if wheel != 0.0 {
                self.set_volume(self.volume + f64::from(wheel.signum()) * 2.0, mpv, config);
            }
            self.keyboard(&ctx, fullscreen, mpv, config, &mut outcome);
        }

        if let Phase::Failed(message) = &self.phase {
            let message = message.clone();
            self.failure(ui, screen, &message, net, mpv, &mut outcome);
            return outcome;
        }
        if self.buffering {
            let rect = Rect::from_center_size(screen.center(), vec2(44.0, 44.0));
            Spinner::new().color(theme::ON_DARK).paint_at(ui, rect);
        }

        self.show_notice(ui, screen);

        let idle = self.last_activity.elapsed();
        let visible = self.paused || self.phase == Phase::Opening || idle < CONTROLS_TIMEOUT;
        // Keep subtitles clear of the controls.
        let covered = if visible { (EDGE + BAR_HEIGHT + 8.0) / screen.height().max(1.0) } else { 0.0 };
        let at = (100.0 * (1.0 - covered.min(0.5))) as u32;
        if self.subtitles_at != Some(at) && mpv.set("sub-pos", &at.to_string()).is_ok() {
            self.subtitles_at = Some(at);
        }
        let opacity = ctx.animate_bool(ui.scope_id().with("controls"), visible);
        if visible && !self.paused {
            ctx.request_repaint_after(CONTROLS_TIMEOUT.saturating_sub(idle));
        }
        self.looking_ahead = false;
        if opacity > 0.0 {
            ui.scope_builder(UiBuilder::new().max_rect(screen), |ui| {
                ui.set_opacity(opacity);
                self.controls(ui, screen, fullscreen, mpv, net, config, &mut outcome);
            });
        } else {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        // The preview pictures need the same place.
        if !self.looking_ahead {
            self.skip_button(ui, screen, visible, mpv, &mut outcome);
        }
        outcome
    }

    fn show_notice(&mut self, ui: &Ui, screen: Rect) {
        let Some((text, until)) = self.notice.clone() else { return };
        if let Some(until) = until {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                self.notice = None;
                return;
            };
            ui.ctx().request_repaint_after(left);
        }
        let c = theme::player();
        let galley = ui.painter().layout_no_wrap(text, theme::font(14.0), c.text);
        let center = pos2(screen.center().x, screen.top() + 84.0);
        let pill = Rect::from_center_size(center, galley.size() + vec2(28.0, 16.0));
        ui.painter().rect_filled(pill, c.radius(8.0), c.bg.gamma_multiply(OPACITY));
        ui.painter().galley(center - galley.size() / 2.0, galley, c.text);
    }

    fn keyboard(
        &mut self,
        ctx: &egui::Context,
        fullscreen: bool,
        mpv: &Mpv,
        config: &mut Config,
        outcome: &mut Outcome,
    ) {
        // Keys work the same whichever control was used last.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::Space) || pressed(Key::K) {
            self.toggle_pause(mpv);
        }
        if pressed(Key::F) || pressed(Key::F11) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
        }
        for (key, step) in [(Key::ArrowLeft, -10.0), (Key::ArrowRight, 10.0), (Key::J, -30.0), (Key::L, 30.0)] {
            if pressed(key) {
                self.seek_to(self.position + step, mpv);
            }
        }
        for (key, step) in [(Key::ArrowUp, 5.0), (Key::ArrowDown, -5.0)] {
            if pressed(key) {
                self.set_volume(self.volume + step, mpv, config);
            }
        }
        if pressed(Key::S) {
            self.skip(mpv, outcome);
        }
        for (key, up) in [(Key::OpenBracket, false), (Key::CloseBracket, true)] {
            if pressed(key) {
                self.step_speed(up, mpv);
            }
        }
        for (key, step) in [(Key::Z, -DELAY_STEP), (Key::X, DELAY_STEP)] {
            if pressed(key) {
                self.set_subtitle_delay(self.subtitle_delay + step, mpv);
                let text = format!("Subtitle delay {}", delay_text(self.subtitle_delay));
                self.notice = Some((text, Some(Instant::now() + SHORT_NOTICE_TIME)));
            }
        }
        if pressed(Key::N)
            && let Some(next) = &self.next
        {
            *outcome = Outcome::Play(Box::new(next.clone()));
        }
        if pressed(Key::Escape) {
            if fullscreen {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            } else {
                *outcome = Outcome::Close;
            }
        }
    }

    fn failure(&mut self, ui: &mut Ui, screen: Rect, message: &str, net: &Net, mpv: &Mpv, outcome: &mut Outcome) {
        ui.painter().rect_filled(screen, 0, Color32::from_black_alpha(200));
        let area = Rect::from_center_size(screen.center(), vec2(screen.width().min(520.0), 130.0));
        ui.scope_builder(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Center)), |ui| {
            ui.label(RichText::new(message).size(17.0).color(theme::ON_DARK));
            ui.add_space(12.0);
            if ui.button("Try again").clicked() {
                self.restart(net, mpv);
            }
            if ui.button("Go back").clicked() {
                *outcome = Outcome::Close;
            }
        });
    }

    #[expect(clippy::too_many_arguments)]
    fn controls(
        &mut self,
        ui: &mut Ui,
        screen: Rect,
        fullscreen: bool,
        mpv: &Mpv,
        net: &Net,
        config: &mut Config,
        outcome: &mut Outcome,
    ) {
        let c = theme::player();
        self.title(ui, screen, outcome);

        let bar = Rect::from_min_max(
            pos2(screen.left() + EDGE, screen.bottom() - EDGE - BAR_HEIGHT),
            screen.max - vec2(EDGE, EDGE),
        );
        // Keeps clicks next to the buttons from pausing.
        ui.interact(bar, ui.scope_id().with("bar"), Sense::click_and_drag());
        ui.painter().rect_filled(bar, c.radius(12.0), c.bg.gamma_multiply(OPACITY));
        ui.painter().rect_stroke(bar, c.radius(12.0), Stroke::new(1.0, c.line), StrokeKind::Inside);

        let track = Rect::from_min_size(bar.min + vec2(EDGE, 11.0), vec2(bar.width() - EDGE * 2.0, 24.0));
        self.seek_bar(ui, track, mpv, net);

        let row = Rect::from_min_max(pos2(track.left(), bar.bottom() - 58.0), bar.max - vec2(EDGE, 16.0));
        ui.scope_builder(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if let Some(previous) = &self.previous
                && button(ui, Icon::Previous, "Previous episode").clicked()
            {
                *outcome = Outcome::Play(Box::new(previous.clone()));
            }
            let (icon, label) = if self.paused { (Icon::Play, "Play") } else { (Icon::Pause, "Pause") };
            let colors = [c.on_accent, c.on_accent];
            if icon_button_with(ui, icon, vec2(40.0, 34.0), label, colors, c.accent).clicked() {
                self.toggle_pause(mpv);
            }
            if let Some(next) = &self.next
                && button(ui, Icon::Next, "Next episode").clicked()
            {
                *outcome = Outcome::Play(Box::new(next.clone()));
            }
            self.volume_control(ui, screen.width() > NARROW, mpv, config);
            ui.add_space(4.0);
            let shown = self.dragging.map_or(self.position, |f| f64::from(f) * self.duration);
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(ui::clock(shown));
            ui.label(RichText::new(format!("/ {}", ui::clock(self.duration))).color(c.muted));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (icon, label) = if fullscreen {
                    (Icon::ExitFullscreen, "Exit full screen")
                } else {
                    (Icon::Fullscreen, "Full screen")
                };
                if button(ui, icon, label).clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
                }
                self.menus(ui, bar, mpv, net, config);
            });
        });
    }

    /// What's playing and the way back, at the top left.
    fn title(&self, ui: &mut Ui, screen: Rect, outcome: &mut Outcome) {
        let c = theme::player();
        let (title, subtitle) = match &self.item.series_name {
            Some(series) => {
                let code = self.item.episode_code().map(|c| format!("{c} · ")).unwrap_or_default();
                (series.as_str(), format!("{code}{}", self.item.name))
            }
            None => (self.item.name.as_str(), String::new()),
        };
        let background = ui.painter().add(Shape::Noop);
        let min = screen.min + vec2(EDGE, 14.0);
        let button_rect = Rect::from_min_size(min + vec2(5.0, 5.0), vec2(30.0, 30.0));
        ui.scope_builder(UiBuilder::new().max_rect(button_rect), |ui| {
            if button(ui, Icon::Left, "Back").clicked() {
                *outcome = Outcome::Close;
            }
        });
        let end = screen.right() - EDGE - 16.0;
        let at = pos2(button_rect.right() + 8.0, min.y + 10.0);
        let mut text = text_line(ui.painter(), at, title, 15.0, c.text, end - at.x);
        let at = pos2(text.right() + 10.0, min.y + 11.0);
        if !subtitle.is_empty() && end - at.x > 40.0 {
            text = text_line(ui.painter(), at, &subtitle, 13.5, c.muted, end - at.x);
        }
        let pill = Rect::from_min_max(min, pos2(text.right() + 16.0, min.y + 40.0));
        ui.painter().set(background, Shape::rect_filled(pill, c.radius(10.0), c.bg.gamma_multiply(OPACITY)));
    }

    fn volume_control(&mut self, ui: &mut Ui, has_slider: bool, mpv: &Mpv, config: &mut Config) {
        let label = if self.volume > 0.0 { "Mute" } else { "Unmute" };
        if button(ui, Icon::Volume(self.volume as f32), label).clicked() {
            self.set_volume(if self.volume > 0.0 { 0.0 } else { 100.0 }, mpv, config);
        }
        if !has_slider {
            return;
        }
        let (rect, response) = ui.allocate_exact_size(vec2(90.0, 30.0), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::slider(true, self.volume, "Volume"));
        if let Some(pos) = response.interact_pointer_pos() {
            let fraction = (pos.x - rect.left()) / rect.width();
            self.set_volume(f64::from(fraction) * 100.0, mpv, config);
        }
        let knob = if response.hovered() || response.dragged() { 5.5 } else { 0.0 };
        slider(ui, rect, 4.0, self.volume as f32 / 100.0, None, knob);
        response.on_hover_cursor(CursorIcon::PointingHand);
    }

    /// The picture for this time, as its texture and the part of it to show. Asks
    /// for the sheet it's on if that isn't there yet.
    fn preview(&mut self, seconds: f64, net: &Net) -> Option<(egui::TextureId, Rect, egui::Vec2)> {
        let previews = self.previews.as_ref()?;
        self.sheet_used = Instant::now();
        let (sheet, column, row) = previews.locate(seconds);
        match &self.sheet {
            Some((loaded, texture)) if *loaded == sheet => {
                let texture = texture.as_ref()?;
                let size = vec2(previews.width as f32, previews.height as f32);
                // The last sheet may have fewer rows.
                let scale = texture.resolution_vec2();
                let min = vec2(column as f32, row as f32) * size / scale;
                let uv = Rect::from_min_size(min.to_pos2(), size / scale);
                Some((texture.id(), uv, size))
            }
            _ => {
                if !std::mem::replace(&mut self.sheet_loading, true) {
                    net.preview_sheet(self.item.id.clone(), previews.clone(), sheet);
                }
                None
            }
        }
    }

    fn seek_bar(&mut self, ui: &mut Ui, rect: Rect, mpv: &Mpv, net: &Net) {
        let c = theme::player();
        let response = ui.interact(rect, ui.scope_id().with("seek"), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::slider(true, self.position, "Position"));
        if self.duration <= 0.0 {
            return;
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let fraction_at = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        if response.is_pointer_button_down_on()
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.dragging = Some(fraction_at(pos.x));
        } else if let Some(fraction) = self.dragging.take() {
            self.seek_to(f64::from(fraction) * self.duration, mpv);
        }

        let fraction = self.dragging.unwrap_or((self.position / self.duration) as f32);
        let buffered = (self.buffered / self.duration) as f32;
        let knob = if response.hovered() || self.dragging.is_some() { 8.5 } else { 7.5 };
        slider(ui, rect, 5.0, fraction, Some(buffered), knob);

        let pointer = response.hover_pos().or(response.interact_pointer_pos());
        self.looking_ahead = pointer.is_some();
        if let Some(pos) = pointer {
            let seconds = f64::from(fraction_at(pos.x)) * self.duration;
            if let Some((texture, uv, size)) = self.preview(seconds, net) {
                let size = size * (PREVIEW_WIDTH / size.x);
                let half = size.x / 2.0;
                let center = pos.x.clamp(rect.left() + half, (rect.right() - half).max(rect.left() + half));
                let picture = Rect::from_min_size(pos2(center - half, rect.top() - 53.0 - size.y), size);
                let painter = ui.painter();
                painter.rect_filled(picture.expand(2.0), c.radius(8.0), c.bg.gamma_multiply(OPACITY));
                let shape = egui::epaint::RectShape::filled(picture, c.radius(6.0), Color32::WHITE);
                painter.add(shape.with_texture(texture, uv));
            }
            let galley = ui.painter().layout_no_wrap(ui::clock(seconds), theme::font(13.0), c.text);
            let half = galley.size().x / 2.0 + 8.0;
            let center = pos2(pos.x.clamp(rect.left() + half, rect.right() - half), rect.top() - 32.0);
            let bubble = Rect::from_center_size(center, galley.size() + vec2(16.0, 8.0));
            ui.painter().rect_filled(bubble, c.radius(6.0), c.bg.gamma_multiply(OPACITY));
            ui.painter().galley(center - galley.size() / 2.0, galley, c.text);
        }
    }

    fn menus(&mut self, ui: &mut Ui, bar: Rect, mpv: &Mpv, net: &Net, config: &mut Config) {
        let title =
            |stream: &MediaStream| stream.display_title.clone().unwrap_or_else(|| format!("Track {}", stream.index));
        self.settings_menu(ui, bar, mpv, net, config);

        let subtitles: Vec<_> = self.streams("Subtitle").map(|s| (s.index, title(s))).collect();
        if !subtitles.is_empty() {
            menu(ui, bar, Icon::Subtitles, "Subtitles", |ui| {
                let options = std::iter::once((None, "Off".to_owned()))
                    .chain(subtitles.into_iter().map(|(index, label)| (Some(index), label)));
                for (index, label) in options {
                    let selected = self.subtitle == index;
                    if ui.selectable_label(selected, label).clicked() && !selected {
                        self.select_subtitle(index, mpv, net);
                    }
                }
            });
        }

        let audio: Vec<_> = self.streams("Audio").map(|s| (s.index, title(s))).collect();
        if audio.len() > 1 {
            menu(ui, bar, Icon::Audio, "Audio", |ui| {
                for (index, label) in audio {
                    let selected = self.audio == Some(index);
                    if ui.selectable_label(selected, label).clicked() && !selected {
                        self.select_audio(index, mpv, net);
                    }
                }
            });
        }
    }
}

impl Player {
    /// Stays open while trying things out.
    fn settings_menu(&mut self, ui: &mut Ui, bar: Rect, mpv: &Mpv, net: &Net, config: &mut Config) {
        popup_button(ui, bar, Icon::Settings, "Playback settings", PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_width(250.0);
            let current = config.max_bitrate;
            let label = BITRATES.iter().find(|b| b.0 == current).map_or("Custom", |b| b.1);
            setting(ui, "Quality", label, |ui| {
                for (bitrate, label) in BITRATES {
                    if ui.selectable_label(bitrate == current, label).clicked() && bitrate != current {
                        config.max_bitrate = bitrate;
                        self.options.max_bitrate = bitrate;
                        self.restart(net, mpv);
                    }
                }
            });
            setting(ui, "Speed", &format!("{}x", self.speed), |ui| {
                for speed in SPEEDS {
                    if ui.selectable_label(speed == self.speed, format!("{speed}x")).clicked() {
                        self.set_speed(speed, mpv);
                    }
                }
            });
            ui.separator();
            let scale = config.subtitle_scale;
            let label = SUBTITLE_SIZES.iter().find(|s| s.0 == scale).map_or("Custom", |s| s.1);
            setting(ui, "Subtitle size", label, |ui| {
                for (size, label) in SUBTITLE_SIZES {
                    if ui.selectable_label(size == scale, label).clicked()
                        && mpv.set("sub-scale", &size.to_string()).is_ok()
                    {
                        config.subtitle_scale = size;
                    }
                }
            });
            setting(ui, "Subtitle delay", &delay_text(self.subtitle_delay), |ui| {
                ui.set_width(180.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(12.0, 6.0);
                    ui.visuals_mut().widgets.inactive.weak_bg_fill = theme::get().button;
                    if ui.button("−").clicked() {
                        self.set_subtitle_delay(self.subtitle_delay - DELAY_STEP, mpv);
                    }
                    let value = Button::new(delay_text(self.subtitle_delay)).frame(false);
                    if ui.add_sized([100.0, 32.0], value).on_hover_text("Click to reset").clicked() {
                        self.set_subtitle_delay(0.0, mpv);
                    }
                    if ui.button("+").clicked() {
                        self.set_subtitle_delay(self.subtitle_delay + DELAY_STEP, mpv);
                    }
                });
                let hint = "Higher if they show too early, lower if too late.";
                // Menus would stretch every line to the full width.
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.label(RichText::new(hint).small().color(theme::get().muted));
                });
            });
        });
    }
}

fn delay_text(seconds: f64) -> String {
    if seconds == 0.0 { "0 s".into() } else { format!("{seconds:+.1} s") }
}

/// A button among the controls.
fn button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let c = theme::player();
    icon_button_with(ui, icon, vec2(30.0, 30.0), label, [c.text, c.text], Color32::TRANSPARENT)
}

/// A button that opens something above the controls, and is lit up while that's open.
fn popup_button(
    ui: &mut Ui,
    bar: Rect,
    icon: Icon,
    label: &str,
    close: PopupCloseBehavior,
    content: impl FnOnce(&mut Ui),
) {
    let background = ui.painter().add(Shape::Noop);
    let response = button(ui, icon, label);
    let right = if icon == Icon::Settings { bar.right() } else { response.rect.right() };
    let popup = Popup::menu(&response).anchor(bar.with_max_x(right)).align(egui::RectAlign::TOP_END).gap(12.0);
    if popup.close_behavior(close).show(content).is_some() {
        let c = theme::player();
        let fill = c.bg.lerp_to_gamma(c.accent, 0.34);
        ui.painter().set(background, Shape::rect_filled(response.rect, c.radius(7.0), fill));
    }
}

fn menu(ui: &mut Ui, bar: Rect, icon: Icon, label: &str, content: impl FnOnce(&mut Ui)) {
    popup_button(ui, bar, icon, label, PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(180.0);
        menu_style(ui);
        ui.label(RichText::new(label).small().color(theme::get().muted));
        egui::ScrollArea::vertical().max_height(360.0).show(ui, content);
    });
}

/// Menus have little room around their entries by default.
fn menu_style(ui: &mut Ui) {
    ui.spacing_mut().button_padding = vec2(10.0, 6.0);
    ui.spacing_mut().item_spacing.y = 3.0;
}

/// An entry of the settings menu, with its current value, that opens the others.
fn setting(ui: &mut Ui, name: &str, value: &str, content: impl FnOnce(&mut Ui)) {
    menu_style(ui);
    let value = RichText::new(value).color(theme::get().muted);
    let button = Button::new(name).right_text((value, SubMenuButton::arrow_atom(Some(theme::get().muted))));
    let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    SubMenuButton::from_button(button).config(config).ui(ui, |ui| {
        ui.set_min_width(110.0);
        menu_style(ui);
        content(ui);
    });
}

/// `knob` is the radius of what marks the position.
fn slider(ui: &Ui, rect: Rect, height: f32, fraction: f32, buffered: Option<f32>, knob: f32) {
    let (painter, c) = (ui.painter(), theme::player());
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), height));
    let part = |fraction: f32| bar.with_max_x(bar.left() + bar.width() * fraction.clamp(0.0, 1.0));
    let radius = c.radius(height / 2.0);
    painter.rect_filled(bar, radius, Color32::from_white_alpha(38));
    if let Some(buffered) = buffered {
        painter.rect_filled(part(buffered), radius, Color32::from_white_alpha(56));
    }
    let filled = part(fraction);
    painter.rect_filled(filled, radius, c.accent);
    if knob > 0.0 {
        painter.circle_filled(filled.right_center(), knob + 3.5, c.bg);
        painter.circle_filled(filled.right_center(), knob, c.accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mpv_tracks() {
        let tracks = parse_tracks(
            r#"[{"id":1,"type":"audio","ff-index":1,"external":false},
                {"id":2,"type":"sub","ff-index":0,"external":true,"external-filename":"http://nas/s.srt"},
                {"type":"broken"}]"#,
        );
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].index, Some(1));
        assert_eq!(tracks[1].index, None);
        assert_eq!(tracks[1].external.as_deref(), Some("http://nas/s.srt"));
        assert!(parse_tracks("not json").is_empty());
    }
}
