//! Playback: session state, server reports and the on-screen controls.

use crate::api::{Item, MediaStream, PlayOptions, Progress, ReportKind, Stream, TICKS_PER_SECOND};
use crate::config::Config;
use crate::mpv::{Event, Mpv, Value};
use crate::net::{Net, Res};
use crate::theme;
use crate::ui::{self, BITRATES, icon_button, icons::Icon, text_line};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Key, Layout, Modifiers, Popup, Rect, RichText, Sense, Spinner, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};
use eframe::egui_glow::CallbackFn;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const CONTROLS_TIMEOUT: Duration = Duration::from_millis(2500);
const NOTICE_TIME: Duration = Duration::from_secs(6);
const REPORT_INTERVAL: Duration = Duration::from_secs(10);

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
    notice: Option<(&'static str, Option<Instant>)>,
    last_activity: Instant,
    subtitles_raised: bool,
    dragging: Option<f32>,
}

impl Player {
    pub fn new(item: Item, from_start: bool, net: &Net, config: &Config) -> Self {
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
            subtitles_raised: false,
            dragging: None,
            item,
        };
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
            "{:?} phase={:?} pos={:.1}/{:.1} buffered={:.1} paused={} buffering={} hwdec={} transcoding={:?} audio={:?} sub={:?} vol={} tracks={} next={:?}",
            self.item.name,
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

    pub fn on_stream(&mut self, request: u64, result: Res<Stream>, mpv: &Mpv, header: &str) {
        if request != self.request {
            return;
        }
        let opened = result.map_err(|e| e.to_string()).and_then(|stream| {
            mpv.set("volume", &format!("{:.0}", self.volume))?;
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
                self.stream = Some(stream);
            }
            Err(e) => self.phase = Phase::Failed(e),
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
                        self.phase = Phase::Failed("The connection to the server was lost.".into());
                        continue;
                    }
                    self.position = self.position.max(self.duration);
                    return match self.next.take().filter(|_| config.autoplay_next) {
                        Some(next) => Outcome::Play(Box::new(next)),
                        None => Outcome::Close,
                    };
                }
                Event::Failed(reason) => {
                    self.phase = Phase::Failed(format!("This video can't be played ({reason})."));
                }
                Event::SubtitleAdded(true) => self.notice = None,
                Event::SubtitleAdded(false) => {
                    // Replacing the file also cancels this, which isn't a failure.
                    if self.notice.take().is_some() {
                        self.subtitle = None;
                        let text = "The subtitles couldn't be loaded. Try selecting them again.";
                        self.notice = Some((text, Some(Instant::now() + NOTICE_TIME)));
                    }
                }
                Event::Shutdown => return Outcome::Close,
                Event::Property(name, value) => self.on_property(name, value, mpv),
            }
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
            ("hwdec-current", Value::Text(v)) => self.hwdec = v,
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
                self.notice = started.then_some(("Loading subtitles…", None));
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
        let screen = ui.max_rect();
        let fullscreen = ui.input(|i| i.viewport().fullscreen == Some(true));
        let surface = ui.interact(screen, ui.scope_id().with("video"), Sense::click());

        if self.stream.is_some() {
            let renderer = mpv.renderer();
            let draw = CallbackFn::new(move |info, _| {
                let [width, height] = info.screen_size_px;
                renderer.draw(width.cast_signed(), height.cast_signed());
            });
            ui.painter().add(egui::PaintCallback { rect: screen, callback: Arc::new(draw) });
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
        if visible != self.subtitles_raised && mpv.set("sub-pos", if visible { "86" } else { "100" }).is_ok() {
            self.subtitles_raised = visible;
        }
        let opacity = ctx.animate_bool(ui.scope_id().with("controls"), visible);
        if visible && !self.paused {
            ctx.request_repaint_after(CONTROLS_TIMEOUT.saturating_sub(idle));
        }
        if opacity > 0.0 {
            ui.scope_builder(UiBuilder::new().max_rect(screen), |ui| {
                ui.set_opacity(opacity);
                self.controls(ui, screen, fullscreen, mpv, net, config, &mut outcome);
            });
        } else {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        outcome
    }

    fn show_notice(&mut self, ui: &Ui, screen: Rect) {
        let Some((text, until)) = self.notice else { return };
        if let Some(until) = until {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                self.notice = None;
                return;
            };
            ui.ctx().request_repaint_after(left);
        }
        let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::font(15.0), theme::ON_DARK);
        let center = pos2(screen.center().x, screen.top() + 84.0);
        let pill = Rect::from_center_size(center, galley.size() + vec2(28.0, 16.0));
        ui.painter().rect_filled(pill, theme::RADIUS, Color32::from_black_alpha(200));
        ui.painter().galley(center - galley.size() / 2.0, galley, theme::ON_DARK);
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
        // Always on top of the video or black, so light themes need light text here too.
        ui.visuals_mut().override_text_color = Some(theme::ON_DARK);
        let shade = Color32::from_black_alpha(190);
        let top = screen.with_max_y(screen.top() + 110.0);
        let bottom = screen.with_min_y(screen.bottom() - 150.0);
        ui::vertical_gradient(ui.painter(), top, shade, Color32::TRANSPARENT);
        ui::vertical_gradient(ui.painter(), bottom, Color32::TRANSPARENT, shade);

        // Title
        let bar = Rect::from_min_max(screen.min + vec2(16.0, 14.0), pos2(screen.right() - 16.0, screen.top() + 58.0));
        ui.scope_builder(UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)), |ui| {
            if icon_button(ui, Icon::Back, 20.0, "Back").clicked() {
                *outcome = Outcome::Close;
            }
            let (title, subtitle) = match &self.item.series_name {
                Some(series) => {
                    let code = self.item.episode_code().map(|c| format!("{c} · ")).unwrap_or_default();
                    (series.as_str(), format!("{code}{}", self.item.name))
                }
                None => (self.item.name.as_str(), String::new()),
            };
            let at = pos2(ui.cursor().left() + 4.0, bar.center().y);
            let width = bar.right() - at.x;
            if subtitle.is_empty() {
                text_line(ui.painter(), at - vec2(0.0, 12.0), title, 18.0, theme::ON_DARK, width);
            } else {
                text_line(ui.painter(), at - vec2(0.0, 20.0), title, 17.0, theme::ON_DARK, width);
                text_line(ui.painter(), at + vec2(0.0, 2.0), &subtitle, 14.0, theme::ON_DARK_MUTED, width);
            }
        });

        // Seek bar
        let track = Rect::from_min_max(
            pos2(screen.left() + 26.0, screen.bottom() - 88.0),
            pos2(screen.right() - 26.0, screen.bottom() - 64.0),
        );
        self.seek_bar(ui, track, mpv);

        // Buttons
        let row = Rect::from_min_max(pos2(screen.left() + 16.0, screen.bottom() - 60.0), screen.max - vec2(16.0, 12.0));
        ui.scope_builder(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(previous) = &self.previous
                && icon_button(ui, Icon::Previous, 20.0, "Previous episode").clicked()
            {
                *outcome = Outcome::Play(Box::new(previous.clone()));
            }
            let (icon, label) = if self.paused { (Icon::Play, "Play") } else { (Icon::Pause, "Pause") };
            if icon_button(ui, icon, 24.0, label).clicked() {
                self.toggle_pause(mpv);
            }
            if let Some(next) = &self.next
                && icon_button(ui, Icon::Next, 20.0, "Next episode").clicked()
            {
                *outcome = Outcome::Play(Box::new(next.clone()));
            }
            self.volume_control(ui, mpv, config);
            ui.add_space(10.0);
            let shown = self.dragging.map_or(self.position, |f| f64::from(f) * self.duration);
            let time = format!("{} / {}", ui::clock(shown), ui::clock(self.duration));
            ui.label(RichText::new(time).size(14.0));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (icon, label) = if fullscreen {
                    (Icon::ExitFullscreen, "Exit full screen")
                } else {
                    (Icon::Fullscreen, "Full screen")
                };
                if icon_button(ui, icon, 20.0, label).clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
                }
                self.menus(ui, mpv, net, config);
            });
        });
    }

    fn volume_control(&mut self, ui: &mut Ui, mpv: &Mpv, config: &mut Config) {
        let label = if self.volume > 0.0 { "Mute" } else { "Unmute" };
        if icon_button(ui, Icon::Volume(self.volume as f32), 22.0, label).clicked() {
            self.set_volume(if self.volume > 0.0 { 0.0 } else { 100.0 }, mpv, config);
        }
        let (rect, response) = ui.allocate_exact_size(vec2(90.0, 30.0), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::slider(true, self.volume, "Volume"));
        if let Some(pos) = response.interact_pointer_pos() {
            let fraction = (pos.x - rect.left()) / rect.width();
            self.set_volume(f64::from(fraction) * 100.0, mpv, config);
        }
        slider(ui, rect, self.volume as f32 / 100.0, None, response.hovered() || response.dragged());
        response.on_hover_cursor(CursorIcon::PointingHand);
    }

    fn seek_bar(&mut self, ui: &mut Ui, rect: Rect, mpv: &Mpv) {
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
        slider(ui, rect, fraction, Some(buffered), response.hovered() || self.dragging.is_some());

        if let Some(pos) = response.hover_pos().or(response.interact_pointer_pos()) {
            let text = ui::clock(f64::from(fraction_at(pos.x)) * self.duration);
            let galley = ui.painter().layout_no_wrap(text, theme::font(13.0), theme::ON_DARK);
            let half = galley.size().x / 2.0 + 8.0;
            let center = pos2(pos.x.clamp(rect.left() + half, rect.right() - half), rect.top() - 12.0);
            let bubble = Rect::from_center_size(center, galley.size() + vec2(16.0, 8.0));
            ui.painter().rect_filled(bubble, 6, Color32::from_black_alpha(210));
            ui.painter().galley(center - galley.size() / 2.0, galley, theme::ON_DARK);
        }
    }

    fn menus(&mut self, ui: &mut Ui, mpv: &Mpv, net: &Net, config: &mut Config) {
        let title =
            |stream: &MediaStream| stream.display_title.clone().unwrap_or_else(|| format!("Track {}", stream.index));
        let current = config.max_bitrate;
        menu(ui, Icon::Settings, "Quality", |ui| {
            for (bitrate, label) in BITRATES {
                if ui.selectable_label(bitrate == current, label).clicked() && bitrate != current {
                    config.max_bitrate = bitrate;
                    self.options.max_bitrate = bitrate;
                    self.restart(net, mpv);
                }
            }
        });

        let audio: Vec<_> = self.streams("Audio").map(|s| (s.index, title(s))).collect();
        if audio.len() > 1 {
            menu(ui, Icon::Audio, "Audio", |ui| {
                for (index, label) in audio {
                    let selected = self.audio == Some(index);
                    if ui.selectable_label(selected, label).clicked() && !selected {
                        self.select_audio(index, mpv, net);
                    }
                }
            });
        }

        let subtitles: Vec<_> = self.streams("Subtitle").map(|s| (s.index, title(s))).collect();
        if !subtitles.is_empty() {
            menu(ui, Icon::Subtitles, "Subtitles", |ui| {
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
    }
}

fn menu(ui: &mut Ui, icon: Icon, label: &str, content: impl FnOnce(&mut Ui)) {
    let button = icon_button(ui, icon, 21.0, label);
    Popup::menu(&button).align(egui::RectAlign::TOP_END).gap(8.0).show(|ui| {
        ui.set_min_width(180.0);
        ui.label(RichText::new(label).small().color(theme::get().muted));
        egui::ScrollArea::vertical().max_height(360.0).show(ui, content);
    });
}

fn slider(ui: &Ui, rect: Rect, fraction: f32, buffered: Option<f32>, hot: bool) {
    let painter = ui.painter();
    let height = if hot { 6.0 } else { 4.0 };
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), height));
    let part = |fraction: f32| bar.with_max_x(bar.left() + bar.width() * fraction.clamp(0.0, 1.0));
    painter.rect_filled(bar, 3, Color32::from_white_alpha(50));
    if let Some(buffered) = buffered {
        painter.rect_filled(part(buffered), 3, Color32::from_white_alpha(70));
    }
    let filled = part(fraction);
    painter.rect_filled(filled, 3, theme::get().accent_on_dark);
    painter.circle_filled(filled.right_center(), if hot { 8.0 } else { 6.0 }, theme::get().accent_on_dark);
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
