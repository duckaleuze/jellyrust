//! Runs API calls off the UI thread and delivers results as messages.

use crate::api::{
    self, Api, ApiError, Item, Page, PlayOptions, Previews, Progress, QuickConnect, ReportKind, Segment, Sort, Stream,
    UserData,
};
use crate::config::Session;
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const WORKERS: usize = 4;
/// For messages that have nothing to do with an account.
const ANY_ACCOUNT: u64 = u64::MAX;
/// How often to ask whether a Quick Connect code has been entered.
const QUICK_CONNECT_INTERVAL: Duration = Duration::from_secs(2);

pub type Res<T> = Result<T, ApiError>;

/// A background result. Each variant says which request it answers, so late
/// replies can be matched up or ignored.
pub enum Msg {
    Login(Res<(Arc<Api>, Session)>),
    /// The code to show for Quick Connect.
    QuickCode(String),
    Views(Res<Vec<Item>>),
    Resume(Res<Vec<Item>>),
    NextUp(Res<Vec<Item>>),
    Latest(String, Res<Vec<Item>>),
    Browse {
        id: String,
        sort: Sort,
        page: usize,
        result: Res<Page>,
    },
    Search(String, Res<Vec<Item>>),
    Item(String, Res<Item>),
    Seasons(String, Res<Vec<Item>>),
    Episodes(String, Res<Vec<Item>>),
    SeriesNextUp(String, Res<Option<Item>>),
    UserData(String, Res<UserData>),
    Stream {
        request: u64,
        result: Res<Stream>,
    },
    Adjacent(String, Res<Box<(Option<Item>, Option<Item>)>>),
    Segments(String, Res<Vec<Segment>>),
    Previews(String, Res<Option<Previews>>),
    /// A sheet of preview pictures, by item and number.
    Sheet(String, u32, Option<egui::TextureHandle>),
    /// A newer version, if there is one.
    Update(Res<Option<String>>),
    /// The server has recorded where playback stopped.
    PlaybackSaved,
}

type Job = Box<dyn FnOnce() + Send>;

pub struct Net {
    jobs: Sender<Job>,
    /// A single thread, so playback reports arrive in order.
    reports: Sender<Job>,
    messages: Sender<(u64, Msg)>,
    inbox: Receiver<(u64, Msg)>,
    ctx: egui::Context,
    api: Option<Arc<Api>>,
    /// Bumped when the account changes, which makes older replies stale.
    generation: u64,
}

fn spawn(name: &str, threads: usize) -> Sender<Job> {
    let (sender, receiver) = channel::<Job>();
    let receiver = Arc::new(Mutex::new(receiver));
    for i in 0..threads {
        let receiver = Arc::clone(&receiver);
        std::thread::Builder::new()
            .name(format!("{name}-{i}"))
            .spawn(move || {
                loop {
                    let job = receiver.lock().unwrap_or_else(PoisonError::into_inner).recv();
                    match job {
                        Ok(job) => job(),
                        Err(_) => return,
                    }
                }
            })
            .expect("failed to start a thread");
    }
    sender
}

impl Net {
    pub fn new(ctx: &egui::Context) -> Self {
        let (messages, inbox) = channel();
        Self {
            jobs: spawn("net", WORKERS),
            reports: spawn("report", 1),
            messages,
            inbox,
            ctx: ctx.clone(),
            api: None,
            generation: 0,
        }
    }

    pub fn set_api(&mut self, api: Option<Arc<Api>>) {
        self.api = api;
        self.generation += 1;
    }

    pub fn api(&self) -> Option<&Arc<Api>> {
        self.api.as_ref()
    }

    /// The next result for the current account.
    pub fn poll(&self) -> Option<Msg> {
        while let Ok((generation, msg)) = self.inbox.try_recv() {
            if generation == self.generation || generation == ANY_ACCOUNT {
                return Some(msg);
            }
        }
        None
    }

    fn submit(&self, queue: &Sender<Job>, job: impl FnOnce() -> Msg + Send + 'static) {
        let (messages, ctx, generation) = (self.messages.clone(), self.ctx.clone(), self.generation);
        let _ = queue.send(Box::new(move || {
            if messages.send((generation, job())).is_ok() {
                ctx.request_repaint();
            }
        }));
    }

    fn run(&self, job: impl FnOnce(&Api) -> Msg + Send + 'static) {
        if let Some(api) = self.api.clone() {
            self.submit(&self.jobs, move || job(&api));
        }
    }

    pub fn login(&self, server: String, user: String, password: String, device_id: String) {
        self.submit(&self.jobs, move || {
            let result = Api::login(&server, &user, &password, &device_id);
            Msg::Login(result.map(|(api, session)| (Arc::new(api), session)))
        });
    }

    /// Gets a code, then waits until it has been entered on another device or
    /// `cancelled` is set.
    pub fn quick_connect(&self, server: String, device_id: String, cancelled: Arc<AtomicBool>) {
        let (messages, ctx, generation) = (self.messages.clone(), self.ctx.clone(), self.generation);
        let send = move |msg| {
            let _ = messages.send((generation, msg));
            ctx.request_repaint();
        };
        let wait = move || {
            let result = Self::wait_for_approval(&server, &device_id, &cancelled, &send);
            if cancelled.load(Ordering::Relaxed) {
                // Nobody is going to use it.
                if let Ok(Some((api, _))) = result {
                    let _ = api.logout();
                }
                return;
            }
            match result {
                Ok(Some((api, session))) => send(Msg::Login(Ok((Arc::new(api), session)))),
                Ok(None) => {}
                Err(e) => send(Msg::Login(Err(e))),
            }
        };
        // A thread of its own, because it may wait for minutes.
        let _ = std::thread::Builder::new().name("quick-connect".into()).spawn(wait);
    }

    fn wait_for_approval(
        server: &str,
        device_id: &str,
        cancelled: &AtomicBool,
        send: &impl Fn(Msg),
    ) -> Res<Option<(Api, Session)>> {
        let request = QuickConnect::start(server, device_id)?;
        if !cancelled.load(Ordering::Relaxed) {
            send(Msg::QuickCode(request.code.clone()));
        }
        loop {
            std::thread::sleep(QUICK_CONNECT_INTERVAL);
            if cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            if request.is_approved()? {
                return request.finish().map(Some);
            }
        }
    }

    pub fn check_for_update(&self) {
        let (messages, ctx) = (self.messages.clone(), self.ctx.clone());
        let _ = self.jobs.send(Box::new(move || {
            let _ = messages.send((ANY_ACCOUNT, Msg::Update(api::newer_version())));
            ctx.request_repaint();
        }));
    }

    /// Revokes the token on the server. Best effort.
    pub fn logout(&self) {
        if let Some(api) = self.api.clone() {
            let _ = self.reports.send(Box::new(move || {
                let _ = api.logout();
            }));
        }
    }

    pub fn home(&self) {
        self.run(|api| Msg::Views(api.views()));
        self.home_progress();
    }

    /// The parts of the home page that change after watching something.
    pub fn home_progress(&self) {
        self.run(|api| Msg::Resume(api.resume()));
        self.run(|api| Msg::NextUp(api.next_up()));
    }

    pub fn latest(&self, view: String) {
        self.run(move |api| {
            let result = api.latest(&view);
            Msg::Latest(view, result)
        });
    }

    pub fn browse(&self, parent: Item, sort: Sort, page: usize, page_size: usize) {
        self.run(move |api| {
            let result = api.browse(&parent, sort, page * page_size, page_size);
            Msg::Browse { id: parent.id, sort, page, result }
        });
    }

    pub fn search(&self, term: String) {
        self.run(move |api| {
            let result = api.search(&term);
            Msg::Search(term, result)
        });
    }

    pub fn item(&self, id: String) {
        self.run(move |api| {
            let result = api.item(&id);
            Msg::Item(id, result)
        });
    }

    pub fn seasons(&self, series: String) {
        self.run(move |api| {
            let result = api.seasons(&series);
            Msg::Seasons(series, result)
        });
    }

    pub fn episodes(&self, series: String, season: String) {
        self.run(move |api| {
            let result = api.episodes(&series, &season);
            Msg::Episodes(season, result)
        });
    }

    pub fn series_next_up(&self, series: String) {
        self.run(move |api| {
            let result = api.series_next_up(&series);
            Msg::SeriesNextUp(series, result)
        });
    }

    pub fn set_played(&self, id: String, on: bool) {
        self.run(move |api| {
            let result = api.set_played(&id, on);
            Msg::UserData(id, result)
        });
    }

    pub fn set_favorite(&self, id: String, on: bool) {
        self.run(move |api| {
            let result = api.set_favorite(&id, on);
            Msg::UserData(id, result)
        });
    }

    pub fn open_stream(&self, request: u64, item: String, options: PlayOptions) {
        self.run(move |api| Msg::Stream { request, result: api.open_stream(&item, &options) });
    }

    pub fn adjacent(&self, series: String, episode: String) {
        self.run(move |api| {
            let result = api.adjacent(&series, &episode);
            Msg::Adjacent(episode, result.map(Box::new))
        });
    }

    pub fn segments(&self, item: String) {
        self.run(move |api| {
            let result = api.segments(&item);
            Msg::Segments(item, result)
        });
    }

    pub fn previews(&self, item: String, source: String) {
        self.run(move |api| {
            let result = api.previews(&item, &source);
            Msg::Previews(item, result)
        });
    }

    pub fn preview_sheet(&self, item: String, previews: Previews, sheet: u32) {
        let ctx = self.ctx.clone();
        self.run(move |api| {
            let bytes = api.preview_sheet(&item, &previews, sheet).ok();
            let texture = bytes
                .as_deref()
                .and_then(crate::images::decode)
                .map(|image| ctx.load_texture(format!("previews-{sheet}"), image, egui::TextureOptions::LINEAR));
            Msg::Sheet(item, sheet, texture)
        });
    }

    pub fn report(&self, kind: ReportKind, progress: Progress) {
        let Some(api) = self.api.clone() else { return };
        if matches!(kind, ReportKind::Stop) {
            self.submit(&self.reports, move || {
                let _ = api.report(kind, &progress);
                Msg::PlaybackSaved
            });
        } else {
            let _ = self.reports.send(Box::new(move || {
                let _ = api.report(kind, &progress);
            }));
        }
    }

    /// Gives queued playback reports a moment to go out before exiting.
    pub fn flush(&self, timeout: Duration) {
        let (done, wait) = channel();
        let _ = self.reports.send(Box::new(move || {
            let _ = done.send(());
        }));
        let _ = wait.recv_timeout(timeout);
    }
}
