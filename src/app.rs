//! Application state: navigation, incoming data and user actions.

use crate::api::{Api, ApiError, Item, Sort, UserData};
use crate::config::Config;
use crate::idle::IdleInhibitor;
use crate::images::{self, Images};
use crate::mpv::{Gpu, Mpv, Wake};
use crate::net::{Msg, Net, Res};
use crate::player::{Outcome, Player};
use crate::report::{self, Activity};
use crate::{memory, theme, ui};
use egui::{self, Key, Modifiers, ViewportCommand};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

pub const PAGE_SIZE: usize = 100;
const MAX_HISTORY: usize = 50;
const TOAST_TIME: Duration = Duration::from_secs(6);
/// How long an unused video player is kept around for the next video.
const MPV_IDLE: Duration = Duration::from_secs(10);
/// How long after the last activity to return freed memory to the system.
const TRIM_DELAY: Duration = Duration::from_millis(1500);
/// Pages of a library kept in memory.
const MAX_PAGES: usize = 8;
/// Longer than a frame at 24 fps, so that events are handled along with the next
/// video frame instead of causing a repaint of their own.
const EVENT_DELAY: Duration = Duration::from_millis(60);
const HOME_MAX_AGE: Duration = Duration::from_secs(300);
const UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, PartialEq, Debug)]
pub enum Route {
    Home,
    Search,
    Library(String),
    /// A movie or video.
    Item(String),
    Series {
        id: String,
        season: Option<String>,
    },
}

/// What the UI asks for. Applied after the frame has been laid out.
pub enum Action {
    Go(Route),
    Back,
    Forward,
    Open(Item),
    Play {
        item: Item,
        from_start: bool,
    },
    LoadPage {
        id: String,
        page: usize,
    },
    SetSort {
        id: String,
        sort: Sort,
    },
    SetPlayed(String, bool),
    SetFavorite(String, bool),
    Search(String),
    Refresh,
    SignIn,
    SignOut,
    SetBitrate(u64),
    ToggleAutoplay,
    SetTheme(&'static str),
    /// Like "#e86a33", or empty for the one of the theme.
    SetAccent(String),
    ToggleCorners,
    ShowSettings(ui::Tab),
    CloseSettings,
    QuickConnect,
    CancelQuickConnect,
    ToggleUpdates,
    CheckForUpdate,
    SkipUpdate,
    /// Opens a web page in the browser.
    Visit(&'static str),
    SaveReport,
}

/// A check for updates that the user asked for.
#[derive(Clone, Copy, PartialEq)]
pub enum UpdateCheck {
    Idle,
    Checking,
    Failed,
}

/// A library or collection, loaded one page at a time as it's scrolled.
pub struct Library {
    pub item: Item,
    pub sort: Sort,
    pub total: Option<usize>,
    pub pages: HashMap<usize, Vec<Item>>,
    requested: HashSet<usize>,
    pub error: Option<String>,
}

impl Library {
    fn new(item: Item) -> Self {
        Self { item, sort: Sort::default(), total: None, pages: HashMap::new(), requested: HashSet::new(), error: None }
    }

    /// Makes room for `page` by dropping those furthest away from it.
    fn forget_far_pages(&mut self, page: usize) {
        while self.pages.len() >= MAX_PAGES
            && let Some(far) = self.pages.keys().copied().max_by_key(|p| p.abs_diff(page))
        {
            self.pages.remove(&far);
            self.requested.remove(&far);
        }
    }

    fn reset(&mut self) {
        *self = Self { sort: self.sort, ..Self::new(std::mem::take(&mut self.item)) };
    }
}

/// Everything fetched from the server. Kept between visits, so going back is
/// instant, and refreshed in the background.
#[derive(Default)]
pub struct Store {
    pub views: Option<Vec<Item>>,
    pub resume: Vec<Item>,
    pub next_up: Vec<Item>,
    pub latest: HashMap<String, Vec<Item>>,
    pub libraries: HashMap<String, Library>,
    pub items: HashMap<String, Item>,
    pub seasons: HashMap<String, Vec<Item>>,
    /// By season ID.
    pub episodes: HashMap<String, Vec<Item>>,
    /// The episode to continue with, by series ID.
    pub series_next: HashMap<String, Item>,
    pub results: Option<(String, Vec<Item>)>,
    /// Why the current page couldn't load.
    pub error: Option<String>,
    home_loaded: Option<Instant>,
}

impl Store {
    fn update_user_data(&mut self, id: &str, data: &UserData) {
        let libraries = self.libraries.values_mut().flat_map(|l| l.pages.values_mut().flatten());
        self.resume
            .iter_mut()
            .chain(&mut self.next_up)
            .chain(self.latest.values_mut().flatten())
            .chain(libraries)
            .chain(self.items.values_mut())
            .chain(self.seasons.values_mut().flatten())
            .chain(self.episodes.values_mut().flatten())
            .chain(self.series_next.values_mut())
            .chain(self.results.iter_mut().flat_map(|r| &mut r.1))
            .filter(|item| item.id == id)
            .for_each(|item| item.user_data = data.clone());
    }
}

#[derive(Default)]
pub struct LoginForm {
    pub server: String,
    pub user: String,
    pub password: String,
    pub error: Option<String>,
    pub busy: bool,
    pub quick: Option<QuickConnect>,
}

/// Waiting for a code to be entered on another device.
pub struct QuickConnect {
    /// `None` until the server has sent it.
    pub code: Option<String>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for QuickConnect {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub struct App {
    config: Config,
    net: Net,
    images: Images,
    store: Store,
    login: LoginForm,
    routes: Vec<Route>,
    /// Pages that were left by going back, most recent last.
    forward: Vec<Route>,
    search: String,
    searched: String,
    search_due: Option<Instant>,
    toast: Option<(String, Instant)>,
    /// The page of the settings window, if it's open.
    settings: Option<ui::Tab>,
    update_check: UpdateCheck,
    player: Option<Player>,
    /// Created on demand, and freed a while after the last video.
    mpv: Option<Mpv>,
    mpv_used: Instant,
    trim_at: Option<Instant>,
    had_video: bool,
    was_playing: bool,
    /// What video is drawn with. `None` if the window can't show any.
    gpu: Option<Gpu>,
    idle: Option<IdleInhibitor>,
    #[cfg(feature = "e2e")]
    driver: Option<crate::e2e::Driver>,
}

impl App {
    /// The inhibitor must not outlive the window, which `on_exit` takes care of.
    pub fn new(ctx: &egui::Context, gpu: Option<Gpu>, idle: Option<IdleInhibitor>) -> Self {
        let config = Config::load();
        theme::install_font(ctx);
        theme::apply(ctx, &config);
        let mut app = Self {
            net: Net::new(ctx),
            images: Images::new(ctx),
            store: Store::default(),
            login: LoginForm { server: config.last_server.clone(), ..Default::default() },
            routes: vec![Route::Home],
            forward: Vec::new(),
            search: String::new(),
            searched: String::new(),
            search_due: None,
            toast: None,
            settings: None,
            update_check: UpdateCheck::Idle,
            player: None,
            mpv: None,
            mpv_used: Instant::now(),
            trim_at: None,
            had_video: false,
            was_playing: false,
            gpu,
            idle,
            #[cfg(feature = "e2e")]
            driver: crate::e2e::Driver::from_env(),
            config,
        };
        if let Some(session) = &app.config.session {
            match Api::new(session, &app.config.device_id) {
                Ok(api) => app.connect(Arc::new(api)),
                Err(e) => app.login.error = Some(e.to_string()),
            }
        }
        app.check_for_update();
        app
    }

    /// At most once a day, and only if the user lets us.
    fn check_for_update(&self) {
        let last = SystemTime::UNIX_EPOCH + Duration::from_secs(self.config.updates_checked);
        // An error means that it's in the future, after the clock was changed.
        let is_due = last.elapsed().map_or(true, |age| age > UPDATE_INTERVAL);
        if self.config.check_updates && is_due {
            self.net.check_for_update();
        }
    }

    fn save_report(&mut self) {
        let config = &self.config;
        let settings = format!(
            "theme {}, accent color {}, rounded corners: {}, quality {}, next episode automatically: {}, subtitle size {}",
            theme::find(&config.theme).name,
            if config.accent.is_empty() { "from the theme" } else { &config.accent },
            config.rounded_corners,
            ui::BITRATES.iter().find(|b| b.0 == config.max_bitrate).map_or("custom", |b| b.1),
            config.autoplay_next,
            config.subtitle_scale
        );
        match report::save(&settings) {
            Ok(path) => {
                show_file(&path);
                self.show_toast(format!("Report saved to {}", path.display()));
            }
            Err(e) => self.show_toast(format!("Couldn't save the report: {e}")),
        }
    }

    fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.show_toast(format!("Couldn't save settings: {e}"));
        }
    }

    fn show_toast(&mut self, text: String) {
        self.toast = Some((text, Instant::now()));
    }

    fn connect(&mut self, api: Arc<Api>) {
        report::hide(&api.base);
        report::hide(api.base.split("://").nth(1).unwrap_or_default());
        report::hide(api.host());
        if let Some(session) = &self.config.session {
            report::hide(&session.user_name);
        }
        self.net.set_api(Some(Arc::clone(&api)));
        self.images.set_api(Some(api));
        self.store = Store::default();
        self.routes = vec![Route::Home];
        self.forward.clear();
        self.load_home();
    }

    fn load_home(&mut self) {
        self.store.home_loaded = Some(Instant::now());
        self.net.home();
    }

    fn sign_out(&mut self, reason: Option<String>) {
        self.net.set_api(None);
        self.images.set_api(None);
        self.store = Store::default();
        self.routes = vec![Route::Home];
        self.forward.clear();
        self.search.clear();
        self.searched.clear();
        self.search_due = None;
        self.settings = None;
        self.player = None;
        if let Some(mpv) = &self.mpv {
            let _ = mpv.command(&["stop"]);
        }
        let user = self.config.session.take().map(|s| s.user_name).unwrap_or_default();
        self.login = LoginForm { server: self.config.last_server.clone(), user, error: reason, ..Default::default() };
        self.save_config();
        let _ = std::thread::Builder::new().spawn(images::clear_disk_cache);
    }

    // ------------------------------------------------------------ messages

    /// Unwraps a result, signing out if the session is no longer valid.
    fn accept<T>(&mut self, result: Res<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(ApiError::Unauthorized) => {
                self.sign_out(Some(ApiError::Unauthorized.to_string()));
                None
            }
            Err(ApiError::Other(message)) => {
                report::problem(&message);
                self.store.error = Some(message);
                None
            }
        }
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Login(Ok((api, session))) => {
                self.login = LoginForm::default();
                self.config.last_server.clone_from(&session.server);
                self.config.session = Some(session);
                self.save_config();
                self.connect(api);
            }
            Msg::Login(Err(e)) => {
                report::problem(&format!("Sign-in: {e}"));
                self.login.busy = false;
                self.login.quick = None;
                self.login.error = Some(e.to_string());
            }
            Msg::QuickCode(code) => {
                if let Some(quick) = &mut self.login.quick {
                    quick.code = Some(code);
                }
            }
            Msg::Update(Ok(found)) => {
                self.update_check = UpdateCheck::Idle;
                self.config.latest_version = found.unwrap_or_default();
                let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
                self.config.updates_checked = now.map_or(0, |d| d.as_secs());
                self.save_config();
            }
            // It will be checked again the next time.
            Msg::Update(Err(e)) => {
                report::problem(&format!("Checking for updates: {e}"));
                if self.update_check == UpdateCheck::Checking {
                    self.update_check = UpdateCheck::Failed;
                }
            }
            Msg::Segments(item, result) => {
                if let (Some(player), Ok(segments)) = (&mut self.player, result) {
                    player.on_segments(&item, segments);
                }
            }
            Msg::Previews(item, result) => {
                if let (Some(player), Ok(previews)) = (&mut self.player, result) {
                    player.on_previews(&item, previews);
                }
            }
            Msg::Sheet(item, sheet, texture) => {
                if let Some(player) = &mut self.player {
                    player.on_sheet(&item, sheet, texture);
                }
            }
            Msg::Views(result) => {
                if let Some(views) = self.accept(result) {
                    for view in &views {
                        self.net.latest(view.id.clone());
                        self.store.libraries.entry(view.id.clone()).or_insert_with(|| Library::new(view.clone()));
                    }
                    self.store.views = Some(views);
                }
            }
            Msg::Resume(result) => {
                if let Some(items) = self.accept(result) {
                    self.store.resume = items;
                }
            }
            Msg::NextUp(result) => {
                if let Some(items) = self.accept(result) {
                    self.store.next_up = items;
                }
            }
            Msg::Latest(view, result) => {
                if let Some(items) = self.accept(result) {
                    self.store.latest.insert(view, items);
                }
            }
            Msg::Browse { id, sort, page, result } => {
                if let Err(ApiError::Other(message)) = &result {
                    if let Some(library) = self.store.libraries.get_mut(&id) {
                        library.error = Some(message.clone());
                    }
                } else if let Some(result) = self.accept(result)
                    && let Some(library) = self.store.libraries.get_mut(&id)
                    && library.sort == sort
                {
                    library.total = Some(result.total_record_count);
                    library.pages.insert(page, result.items);
                }
            }
            Msg::Search(term, result) => {
                if term == self.searched
                    && let Some(items) = self.accept(result)
                {
                    self.store.results = Some((term, items));
                }
            }
            Msg::Item(id, result) => {
                if let Some(item) = self.accept(result) {
                    self.store.items.insert(id, item);
                }
            }
            Msg::Seasons(series, result) => {
                if let Some(seasons) = self.accept(result) {
                    self.store.seasons.insert(series, seasons);
                    self.pick_season();
                }
            }
            Msg::Episodes(season, result) => {
                if let Some(episodes) = self.accept(result) {
                    self.store.episodes.insert(season, episodes);
                }
            }
            Msg::SeriesNextUp(series, result) => {
                if let Some(next) = self.accept(result) {
                    match next {
                        Some(next) => self.store.series_next.insert(series, next),
                        None => self.store.series_next.remove(&series),
                    };
                    self.pick_season();
                }
            }
            Msg::UserData(id, result) => match result {
                Ok(data) => {
                    self.store.update_user_data(&id, &data);
                    self.net.home_progress();
                    self.refresh_page();
                }
                Err(ApiError::Unauthorized) => {
                    self.accept::<()>(Err(ApiError::Unauthorized));
                }
                Err(e) => self.show_toast(e.to_string()),
            },
            Msg::Stream { request, result } => match result {
                Err(ApiError::Unauthorized) => {
                    self.accept::<()>(Err(ApiError::Unauthorized));
                }
                result => {
                    if let (Some(player), Some(mpv), Some(api)) = (&mut self.player, &self.mpv, self.net.api()) {
                        player.on_stream(request, result, mpv, &self.net, &self.config, &api.media_auth_header());
                    }
                }
            },
            Msg::Adjacent(episode, Ok(adjacent)) => {
                let (previous, next) = *adjacent;
                if let Some(player) = &mut self.player {
                    player.on_adjacent(&episode, previous, next);
                }
            }
            // Only costs the previous and next buttons.
            Msg::Adjacent(_, Err(_)) => {}
            Msg::PlaybackSaved => {
                self.net.home_progress();
                self.refresh_page();
            }
        }
    }

    /// Once its seasons are known, shows the season being watched.
    fn pick_season(&mut self) {
        let Some(Route::Series { id, season }) = self.routes.last_mut() else { return };
        if season.is_some() {
            return;
        }
        let Some(seasons) = self.store.seasons.get(id) else { return };
        let watching = self.store.series_next.get(id).and_then(|next| next.season_id.as_ref());
        let pick = seasons
            .iter()
            .find(|s| Some(&s.id) == watching)
            // Season 0 is specials.
            .or_else(|| seasons.iter().find(|s| s.index_number != Some(0)))
            .or(seasons.first());
        if let Some(pick) = pick {
            *season = Some(pick.id.clone());
            self.net.episodes(id.clone(), pick.id.clone());
        }
    }

    // ---------------------------------------------------------- navigation

    fn go(&mut self, route: Route) {
        // Changing the season or typing a search isn't a new page.
        let replaces = match (self.routes.last(), &route) {
            (Some(Route::Series { id: a, .. }), Route::Series { id: b, .. }) => a == b,
            (Some(current), new) => current == new,
            (None, _) => false,
        };
        if replaces {
            self.routes.pop();
        }
        self.routes.push(route);
        self.forward.clear();
        if self.routes.len() > MAX_HISTORY {
            self.routes.remove(0);
        }
        self.refresh_page();
    }

    fn back(&mut self) {
        if self.routes.len() > 1 {
            self.forward.extend(self.routes.pop());
            self.refresh_page();
        }
    }

    fn forward(&mut self) {
        if let Some(route) = self.forward.pop() {
            self.routes.push(route);
            self.refresh_page();
        }
    }

    /// Fetches the current page's data. Whatever is cached shows meanwhile.
    fn refresh_page(&mut self) {
        self.store.error = None;
        match self.routes.last().cloned() {
            Some(Route::Home) | None => {
                if self.store.home_loaded.is_none_or(|at| at.elapsed() > HOME_MAX_AGE) {
                    self.load_home();
                }
            }
            Some(Route::Search | Route::Library(_)) => {}
            Some(Route::Item(id)) => self.net.item(id),
            Some(Route::Series { id, season }) => {
                self.net.item(id.clone());
                self.net.series_next_up(id.clone());
                self.net.seasons(id.clone());
                if let Some(season) = season {
                    self.net.episodes(id, season);
                }
            }
        }
    }

    fn open(&mut self, item: Item) {
        match item.kind.as_str() {
            "Series" => {
                let id = item.id.clone();
                self.store.items.insert(id.clone(), item);
                self.go(Route::Series { id, season: None });
            }
            "Season" | "Episode" if item.series_id.is_some() => {
                let id = item.series_id.clone().unwrap_or_default();
                let season = if item.kind == "Season" { Some(item.id) } else { item.season_id };
                self.go(Route::Series { id, season });
            }
            "BoxSet" | "CollectionFolder" | "UserView" | "Folder" => {
                let id = item.id.clone();
                self.store.libraries.entry(id.clone()).or_insert_with(|| Library::new(item));
                self.go(Route::Library(id));
            }
            _ => {
                let id = item.id.clone();
                // List entries are complete enough to draw the page right away.
                self.store.items.insert(id.clone(), item);
                self.go(Route::Item(id));
            }
        }
    }

    fn start_mpv(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if self.mpv.is_none() {
            let gpu = self.gpu.clone().ok_or("it needs OpenGL, which isn't available")?;
            let wake = ctx.clone();
            self.mpv = Some(Mpv::new(gpu, move |why| match why {
                // A plain `request_repaint` draws two frames, which would double
                // the work of playing video.
                Wake::Frame => wake.request_repaint_after(Duration::from_nanos(1)),
                Wake::Events => wake.request_repaint_after(EVENT_DELAY),
            })?);
        }
        Ok(())
    }

    fn play(&mut self, item: Item, from_start: bool, ctx: &egui::Context) {
        if let Err(e) = self.start_mpv(ctx) {
            report::problem(&format!("Starting mpv: {e}"));
            return self.show_toast(format!("Couldn't start the video player: {e}"));
        }
        // The speed carries over to the next episode.
        let speed = self.player.as_ref().map_or(1.0, Player::speed);
        if let Some(old) = &mut self.player {
            old.stop(&self.net);
        }
        report::new_video();
        report::hide(&item.name);
        report::hide(item.series_name.as_deref().unwrap_or_default());
        self.had_video = true;
        let title = format!("{} – Jellyrust", item.name);
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
        self.player = Some(Player::new(item, from_start, speed, &self.net, &self.config));
        self.images.shrink();
    }

    fn trim_soon(&mut self) {
        self.trim_at = Some(Instant::now() + TRIM_DELAY);
    }

    fn trim(&mut self, ctx: &egui::Context) {
        let Some(at) = self.trim_at else { return };
        if let Some(wait) = at.checked_duration_since(Instant::now()) {
            ctx.request_repaint_after(wait);
        } else {
            self.trim_at = None;
            memory::trim();
        }
    }

    /// Must be called from `ui`, where the GL context is current.
    fn free_mpv(&mut self, ctx: &egui::Context) {
        if self.player.is_some() {
            self.mpv_used = Instant::now();
        } else if self.mpv.is_some() {
            match MPV_IDLE.checked_sub(self.mpv_used.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => {
                    self.mpv = None;
                    if let Some(gpu) = &self.gpu {
                        gpu.trim();
                    }
                    memory::trim();
                }
            }
        }
    }

    fn close_player(&mut self, ctx: &egui::Context) {
        if let Some(mut player) = self.player.take() {
            player.stop(&self.net);
        }
        if let Some(mpv) = &self.mpv {
            let _ = mpv.command(&["stop"]);
        }
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(ViewportCommand::Title("Jellyrust".into()));
        self.save_config();
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Go(route) => self.go(route),
            Action::Back => self.back(),
            Action::Forward => self.forward(),
            Action::Open(item) => self.open(item),
            Action::Play { item, from_start } => self.play(item, from_start, ctx),
            Action::LoadPage { id, page } => {
                if let Some(library) = self.store.libraries.get_mut(&id)
                    && library.error.is_none()
                    && library.requested.insert(page)
                {
                    library.forget_far_pages(page);
                    self.net.browse(library.item.clone(), library.sort, page, PAGE_SIZE);
                }
            }
            Action::SetSort { id, sort } => {
                if let Some(library) = self.store.libraries.get_mut(&id) {
                    library.sort = sort;
                    library.reset();
                }
            }
            Action::SetPlayed(id, on) => self.net.set_played(id, on),
            Action::SetFavorite(id, on) => self.net.set_favorite(id, on),
            Action::Search(term) => {
                self.search = term;
                self.search_due = Some(Instant::now() + Duration::from_millis(200));
                if self.routes.last() != Some(&Route::Search) {
                    self.go(Route::Search);
                }
            }
            Action::Refresh => {
                self.store.home_loaded = None;
                self.store.libraries.values_mut().for_each(Library::reset);
                self.refresh_page();
            }
            Action::SignIn => {
                self.login.busy = true;
                self.login.error = None;
                self.net.login(
                    self.login.server.clone(),
                    self.login.user.trim().to_owned(),
                    std::mem::take(&mut self.login.password),
                    self.config.device_id.clone(),
                );
            }
            Action::QuickConnect => {
                let cancelled = Arc::new(AtomicBool::new(false));
                self.login.error = None;
                self.login.quick = Some(QuickConnect { code: None, cancelled: Arc::clone(&cancelled) });
                self.net.quick_connect(self.login.server.clone(), self.config.device_id.clone(), cancelled);
            }
            Action::CancelQuickConnect => self.login.quick = None,
            Action::ToggleUpdates => {
                self.config.check_updates = !self.config.check_updates;
                self.save_config();
                self.check_for_update();
            }
            Action::CheckForUpdate => {
                self.update_check = UpdateCheck::Checking;
                self.net.check_for_update();
            }
            Action::Visit(page) => open_page(page),
            Action::SkipUpdate => {
                self.config.skipped_version.clone_from(&self.config.latest_version);
                self.save_config();
            }
            Action::SaveReport => self.save_report(),
            Action::SignOut => {
                self.net.logout();
                self.sign_out(None);
            }
            Action::SetBitrate(bitrate) => {
                self.config.max_bitrate = bitrate;
                self.save_config();
            }
            Action::ToggleAutoplay => {
                self.config.autoplay_next = !self.config.autoplay_next;
                self.save_config();
            }
            Action::SetTheme(id) => {
                self.config.theme = id.to_owned();
                theme::apply(ctx, &self.config);
                self.save_config();
            }
            Action::SetAccent(color) => {
                // Changes all the time while picking one, so it's saved when the window closes.
                self.config.accent = color;
                theme::apply(ctx, &self.config);
            }
            Action::ToggleCorners => {
                self.config.rounded_corners = !self.config.rounded_corners;
                theme::apply(ctx, &self.config);
                self.save_config();
            }
            Action::ShowSettings(tab) => self.settings = Some(tab),
            Action::CloseSettings => {
                self.settings = None;
                self.update_check = UpdateCheck::Idle;
                self.save_config();
            }
        }
    }

    /// Searches once typing pauses.
    fn run_search(&mut self, ctx: &egui::Context) {
        let Some(due) = self.search_due else { return };
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            ctx.request_repaint_after(wait);
            return;
        }
        self.search_due = None;
        let term = self.search.trim().to_owned();
        if term.is_empty() {
            self.store.results = None;
        } else if term != self.searched {
            self.net.search(term.clone());
        }
        self.searched = term;
    }

    fn main_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let route = self.routes.last().cloned().unwrap_or(Route::Home);
        let views = self.store.views.as_deref().unwrap_or_default();
        let is_section = |route: &&Route| match route {
            Route::Home => true,
            Route::Library(id) => views.iter().any(|view| view.id == *id),
            _ => false,
        };
        let sidebar = ui::Sidebar {
            section: self.routes.iter().rev().find(is_section).filter(|_| route != Route::Search),
            views,
            settings: self.settings,
            update: self.config.update().is_some(),
        };
        ui::sidebar(ui, &sidebar, actions);

        let library = if let Route::Library(id) = &route { self.store.libraries.get(id) } else { None };
        let header = ui::Header {
            title: match &route {
                Route::Home => "Home",
                Route::Search => "Search",
                Route::Library(_) => library.map_or("", |library| &library.item.name),
                Route::Item(id) | Route::Series { id, .. } => self.store.items.get(id).map_or("", |item| &item.name),
            },
            count: library.and_then(|library| library.total),
            can_go_back: self.routes.len() > 1 && !is_section(&&route),
            sort: library.map(|library| (library.item.id.as_str(), library.sort)),
        };
        ui::page(ui, |ui| {
            ui::header(ui, &header, &mut self.search, actions);
            let mut page = ui::Page { store: &self.store, images: &mut self.images, actions };
            match &route {
                Route::Home => page.home(ui),
                Route::Search => page.search(ui, &self.search),
                Route::Library(id) => page.library(ui, id),
                Route::Item(id) => page.item(ui, id),
                Route::Series { id, season } => page.series(ui, id, season.as_deref()),
            }
        });
        if let Some(tab) = self.settings {
            let settings = ui::Settings { tab, config: &self.config, check: self.update_check };
            return ui::settings(ui.ctx(), &settings, actions);
        }

        // Leave keys alone while typing or while a menu is open.
        if !ui.ctx().egui_wants_keyboard_input() && !egui::Popup::is_any_open(ui.ctx()) {
            let back = ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Escape)
                    || i.consume_key(Modifiers::NONE, Key::Backspace)
                    || i.consume_key(Modifiers::ALT, Key::ArrowLeft)
            });
            if back {
                actions.push(Action::Back);
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowRight)) {
                actions.push(Action::Forward);
            }
        }
        // The side buttons of a mouse.
        if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) {
            actions.push(Action::Back);
        }
        if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra2)) {
            actions.push(Action::Forward);
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
            actions.push(Action::Refresh);
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((text, since)) = &self.toast else { return };
        let Some(left) = TOAST_TIME.checked_sub(since.elapsed()) else {
            self.toast = None;
            return;
        };
        ui::toast(ctx, text);
        ctx.request_repaint_after(left);
    }
}

/// What the window calls.
impl App {
    /// Runs before `ui`, and by itself while the window is hidden, which keeps
    /// playback going.
    pub fn logic(&mut self, ctx: &egui::Context) {
        while let Some(msg) = self.net.poll() {
            self.handle(msg);
            self.trim_soon();
        }
        self.run_search(ctx);

        let outcome = match (&mut self.player, &self.mpv) {
            (Some(player), Some(mpv)) => player.logic(ctx, mpv, &self.net, &self.config),
            (_, Some(mpv)) => {
                while mpv.poll().is_some() {}
                Outcome::Continue
            }
            _ => Outcome::Continue,
        };
        self.finish(outcome, ctx);
        // Starting a video leaves a lot behind, such as what its shaders were made from.
        let playing = self.player.as_ref().is_some_and(Player::is_playing);
        if playing && !self.was_playing {
            self.trim_soon();
        }
        self.was_playing = playing;
        report::set_activity(match &self.player {
            Some(player) if player.is_playing() => Activity::Playing,
            Some(_) => Activity::Paused,
            None if self.mpv.is_some() => Activity::JustWatched,
            None if self.had_video => Activity::AfterVideo,
            None => Activity::Browsing,
        });
        if let Some(idle) = &mut self.idle {
            idle.set(playing);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some(mpv) = &self.mpv {
            mpv.renderer().update();
        }
        self.free_mpv(&ctx);
        if let (Some(player), Some(mpv)) = (&mut self.player, &self.mpv) {
            let outcome = player.ui(ui, mpv, &self.net, &mut self.config);
            self.finish(outcome, &ctx);
        } else {
            if self.images.begin_frame() {
                self.trim_soon();
            }
            let mut actions = Vec::new();
            if self.net.api().is_some() {
                self.main_ui(ui, &mut actions);
            } else {
                ui::login(ui, &mut self.login, &mut actions);
            }
            self.images.end_frame();
            for action in actions {
                self.apply(action, &ctx);
                // Show the result of the action without waiting for input.
                ctx.request_repaint();
            }
        }
        self.toast_ui(&ctx);
        self.trim(&ctx);

        #[cfg(feature = "e2e")]
        if let Some(driver) = &mut self.driver {
            if std::mem::take(&mut driver.dump_state) {
                println!(
                    "stats={:?} cursor={:?} route={:?} player={:?}",
                    driver.stats(),
                    ctx.output(|o| o.cursor_icon),
                    self.routes.last(),
                    self.player.as_ref().map(Player::describe)
                );
            }
            driver.schedule(&ctx);
        }
    }

    #[cfg_attr(not(feature = "e2e"), expect(unused_variables))]
    pub fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // egui makes its font texture as wide as the graphics card allows, which
        // costs 2 MB here and another 2 MB on the card before any text is drawn.
        if let Some(side) = &mut input.max_texture_side {
            *side = (*side).min(images::MAX_DIMENSION);
        }

        #[cfg(feature = "e2e")]
        if let Some(driver) = &mut self.driver {
            driver.inject(ctx, input);
        }
    }

    /// Carries on after the graphics driver was restarted or updated, which loses
    /// everything that was on the graphics card.
    #[cfg(windows)]
    pub fn replace_gpu(&mut self, gpu: Gpu, ctx: &egui::Context) {
        self.mpv = None;
        self.gpu = Some(gpu);
        self.images.forget();
        // The logo, which is made again when it's needed.
        ctx.data_mut(|data| data.remove_by_type::<egui::TextureHandle>());
        if self.player.is_none() {
            return;
        }
        match self.start_mpv(ctx) {
            Ok(()) => {
                if let (Some(player), Some(mpv)) = (&mut self.player, &self.mpv) {
                    player.restart_after_loss(&self.net, mpv);
                }
            }
            Err(e) => {
                report::problem(&format!("Starting mpv: {e}"));
                self.close_player(ctx);
                self.show_toast(format!("Couldn't start the video player: {e}"));
            }
        }
    }

    /// Must be called while the window still exists, with its GL context current.
    pub fn on_exit(&mut self) {
        if let Some(mut player) = self.player.take() {
            player.stop(&self.net);
            let _ = self.config.save();
        }
        if self.settings.is_some() {
            let _ = self.config.save();
        }
        // mpv's renderer needs the GL context, and the inhibitor the window.
        self.mpv = None;
        self.idle = None;
        self.net.flush(Duration::from_secs(3));
    }
}

impl App {
    fn finish(&mut self, outcome: Outcome, ctx: &egui::Context) {
        match outcome {
            Outcome::Continue => {}
            Outcome::Close => {
                self.close_player(ctx);
                ctx.request_repaint();
            }
            Outcome::Play(item) => self.play(*item, true, ctx),
        }
    }
}

/// Opens a web page in the browser.
fn open_page(address: &str) {
    let mut command = if cfg!(windows) {
        let mut command = std::process::Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
    };
    run(command.arg(address));
}

/// Shows a saved file in Explorer or the Finder. There's no such standard on Linux, where the
/// message with its path has to do.
fn show_file(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // Explorer has its own rules for quotes.
        run(std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())));
    }
    #[cfg(target_os = "macos")]
    run(std::process::Command::new("open").arg("-R").arg(path));
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = path;
}

/// Starts a program without waiting for it.
fn run(command: &mut std::process::Command) {
    match command.spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new().spawn(move || child.wait());
        }
        Err(e) => report::problem(&format!("Starting a program: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libraries_keep_only_nearby_pages() {
        let mut library = Library::new(Item::default());
        for page in 0..MAX_PAGES + 3 {
            library.requested.insert(page);
            library.forget_far_pages(page);
            library.pages.insert(page, Vec::new());
        }
        assert_eq!(library.pages.len(), MAX_PAGES);
        assert!(!library.pages.contains_key(&0) && library.pages.contains_key(&(MAX_PAGES + 2)));
        // A dropped page can be fetched again.
        assert!(library.requested.insert(0));
    }
}
