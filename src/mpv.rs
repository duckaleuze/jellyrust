//! Small safe wrapper around libmpv's client and OpenGL render APIs.
//!
//! mpv draws straight into the window's framebuffer using egui's GL context, so
//! hardware-decoded frames never pass through system memory.

use crate::report;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, Ordering};

pub type GetProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

mod ffi {
    use super::*;
    use libloading::Library;
    use std::mem::ManuallyDrop;
    use std::sync::OnceLock;

    #[repr(C)]
    pub struct Handle {
        _private: [u8; 0],
    }
    #[repr(C)]
    pub struct RenderContext {
        _private: [u8; 0],
    }
    #[repr(C)]
    pub struct RenderParam {
        pub kind: c_int,
        pub data: *mut c_void,
    }
    #[repr(C)]
    pub struct OpenGlInitParams {
        pub get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
        pub get_proc_address_ctx: *mut c_void,
    }
    #[repr(C)]
    pub struct OpenGlFbo {
        pub fbo: c_int,
        pub w: c_int,
        pub h: c_int,
        pub internal_format: c_int,
    }
    #[repr(C)]
    pub struct Event {
        pub id: c_int,
        pub error: c_int,
        pub userdata: u64,
        pub data: *mut c_void,
    }
    #[repr(C)]
    pub struct EventProperty {
        pub name: *const c_char,
        pub format: c_int,
        pub data: *mut c_void,
    }
    /// Only the leading fields, which are all we read.
    #[repr(C)]
    pub struct EventEndFile {
        pub reason: c_int,
        pub error: c_int,
    }

    /// Only the leading fields, which are all we read.
    #[repr(C)]
    pub struct EventLogMessage {
        pub prefix: *const c_char,
        pub level: *const c_char,
        pub text: *const c_char,
        pub log_level: c_int,
    }

    pub const LOG_WARN: c_int = 30;

    pub const FORMAT_STRING: c_int = 1;
    pub const FORMAT_FLAG: c_int = 3;
    pub const FORMAT_DOUBLE: c_int = 5;

    pub const EVENT_NONE: c_int = 0;
    pub const EVENT_SHUTDOWN: c_int = 1;
    pub const EVENT_LOG_MESSAGE: c_int = 2;
    pub const EVENT_COMMAND_REPLY: c_int = 5;
    pub const EVENT_END_FILE: c_int = 7;
    pub const EVENT_FILE_LOADED: c_int = 8;
    pub const EVENT_PLAYBACK_RESTART: c_int = 21;
    pub const EVENT_PROPERTY_CHANGE: c_int = 22;

    pub const END_FILE_EOF: c_int = 0;
    pub const END_FILE_ERROR: c_int = 4;

    pub const PARAM_END: c_int = 0;
    pub const PARAM_API_TYPE: c_int = 1;
    pub const PARAM_OPENGL_INIT: c_int = 2;
    pub const PARAM_OPENGL_FBO: c_int = 3;
    pub const PARAM_FLIP_Y: c_int = 4;
    pub const PARAM_X11_DISPLAY: c_int = 8;
    pub const PARAM_WL_DISPLAY: c_int = 9;
    pub const PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;

    /// Declares functions that are looked up in libmpv when it's loaded.
    macro_rules! functions {
        ($($(#[$doc:meta])* fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;)*) => {
            struct Functions {
                $($name: unsafe extern "C" fn($($ty),*) $(-> $ret)?,)*
            }

            impl Functions {
                /// # Safety
                /// `library` must be libmpv with client API version 2.
                unsafe fn find(library: &Library) -> Result<Self, libloading::Error> {
                    // SAFETY: The signatures match mpv's headers.
                    unsafe { Ok(Self { $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)* }) }
                }
            }

            $(
                /// # Safety
                /// See mpv's headers.
                pub unsafe fn $name($($arg: $ty),*) $(-> $ret)? {
                    let functions = FUNCTIONS.get().expect("libmpv is loaded before anything uses it");
                    // SAFETY: Guaranteed by the caller.
                    unsafe { (functions.$name)($($arg),*) }
                }
            )*
        };
    }

    static FUNCTIONS: OnceLock<Functions> = OnceLock::new();

    /// Loads libmpv. This waits until the first video because it pulls in some
    /// 200 other libraries, which take 16 MB and delay startup by 30 ms.
    pub fn load() -> Result<(), String> {
        if FUNCTIONS.get().is_some() {
            return Ok(());
        }
        let (name, missing) = library();
        // SAFETY: Loading libmpv runs no code with preconditions, and it's found
        // through the system's library path like any linked library, or next to
        // the program. The version in the name guarantees the API. It's never
        // unloaded, because some of its dependencies don't support that.
        let functions = unsafe {
            let library = ManuallyDrop::new(Library::new(name).map_err(|_| missing)?);
            Functions::find(&library).map_err(|e| format!("mpv is too old: {e}"))?
        };
        let _ = FUNCTIONS.set(functions);
        Ok(())
    }

    /// Where libmpv is, and what to say if it isn't.
    #[cfg(not(windows))]
    fn library() -> (&'static str, &'static str) {
        ("libmpv.so.2", "mpv's library (libmpv.so.2) isn't installed")
    }

    /// Windows has no system copy, so it comes with Jellyrust. The full path keeps
    /// Windows from looking for it in other folders.
    #[cfg(windows)]
    fn library() -> (std::path::PathBuf, &'static str) {
        let folder: std::path::PathBuf = if cfg!(test) {
            concat!(env!("CARGO_MANIFEST_DIR"), "/target/mpv").into()
        } else {
            std::env::current_exe().unwrap_or_default().parent().map(Into::into).unwrap_or_default()
        };
        (folder.join("libmpv-2.dll"), "libmpv-2.dll is missing. Keep it in the same folder as jellyrust.exe")
    }

    functions! {
        fn mpv_create() -> *mut Handle;
        fn mpv_initialize(ctx: *mut Handle) -> c_int;
        fn mpv_terminate_destroy(ctx: *mut Handle);
        fn mpv_error_string(error: c_int) -> *const c_char;
        fn mpv_set_option_string(ctx: *mut Handle, name: *const c_char, data: *const c_char) -> c_int;
        fn mpv_set_property_string(ctx: *mut Handle, name: *const c_char, data: *const c_char) -> c_int;
        fn mpv_command_async(ctx: *mut Handle, userdata: u64, args: *const *const c_char) -> c_int;
        fn mpv_command(ctx: *mut Handle, args: *const *const c_char) -> c_int;
        fn mpv_observe_property(ctx: *mut Handle, userdata: u64, name: *const c_char, format: c_int) -> c_int;
        fn mpv_request_log_messages(ctx: *mut Handle, min_level: *const c_char) -> c_int;
        fn mpv_wait_event(ctx: *mut Handle, timeout: f64) -> *mut Event;
        fn mpv_set_wakeup_callback(
            ctx: *mut Handle,
            cb: Option<unsafe extern "C" fn(*mut c_void)>,
            data: *mut c_void,
        );

        fn mpv_render_context_create(
            res: *mut *mut RenderContext,
            mpv: *mut Handle,
            params: *mut RenderParam,
        ) -> c_int;
        fn mpv_render_context_set_update_callback(
            ctx: *mut RenderContext,
            cb: Option<unsafe extern "C" fn(*mut c_void)>,
            data: *mut c_void,
        );
        fn mpv_render_context_update(ctx: *mut RenderContext) -> u64;
        fn mpv_render_context_render(ctx: *mut RenderContext, params: *mut RenderParam) -> c_int;
        fn mpv_render_context_free(ctx: *mut RenderContext);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Flag(bool),
    Double(f64),
    Text(String),
    /// The property is currently unavailable.
    None,
}

#[derive(Debug)]
pub enum Event {
    FileLoaded,
    /// Playback started, or resumed after a seek.
    PlaybackRestart,
    EndOfFile,
    Failed(String),
    /// A subtitle file finished loading, or couldn't be loaded.
    SubtitleAdded(bool),
    Property(&'static str, Value),
    Shutdown,
}

/// The window system connection, needed for zero-copy hardware decoding.
#[derive(Clone, Copy)]
pub enum NativeDisplay {
    Wayland(*mut c_void),
    X11(*mut c_void),
    Unknown,
}

/// Properties reported through [`Event::Property`]. The observer ID is the index.
const OBSERVED: &[(&str, c_int)] = &[
    ("time-pos", ffi::FORMAT_DOUBLE),
    ("duration", ffi::FORMAT_DOUBLE),
    ("demuxer-cache-time", ffi::FORMAT_DOUBLE),
    ("pause", ffi::FORMAT_FLAG),
    ("paused-for-cache", ffi::FORMAT_FLAG),
    ("seeking", ffi::FORMAT_FLAG),
    ("track-list", ffi::FORMAT_STRING),
    ("hwdec-current", ffi::FORMAT_STRING),
    // Only for reports.
    ("video-codec", ffi::FORMAT_STRING),
    ("video-params", ffi::FORMAT_STRING),
    ("container-fps", ffi::FORMAT_STRING),
    ("frame-drop-count", ffi::FORMAT_STRING),
    ("decoder-frame-drop-count", ffi::FORMAT_STRING),
    ("audio-codec-name", ffi::FORMAT_STRING),
    ("current-ao", ffi::FORMAT_STRING),
    ("mpv-version", ffi::FORMAT_STRING),
    ("ffmpeg-version", ffi::FORMAT_STRING),
];

/// Marks replies to `sub-add`, the only command whose outcome matters.
const SUB_ADD: u64 = 1;

/// Why mpv wants attention.
#[derive(Clone, Copy, PartialEq)]
pub enum Wake {
    /// A new video frame should be drawn now.
    Frame,
    /// Events are waiting. During playback there are several per frame.
    Events,
}

type WakeUp = Box<dyn Fn(Wake) + Send + Sync>;

pub struct Mpv {
    handle: *mut ffi::Handle,
    render: Arc<Renderer>,
    // Referenced by mpv's callbacks, so they're freed after mpv in `drop`.
    wake: *mut WakeUp,
    get_proc_address: *mut GetProcAddress,
}

/// The render half, shared with egui's paint callback.
///
/// The pointer is only used on the UI thread, where the GL context is current:
/// egui_glow runs paint callbacks there, and `Mpv` (neither Send nor Sync) does
/// the rest. It's null once `Mpv` has been dropped, so a leftover paint callback
/// does nothing instead of using a freed context.
pub struct Renderer(AtomicPtr<ffi::RenderContext>);

fn cstring(text: &str) -> Result<CString, String> {
    CString::new(text).map_err(|_| "Text contains a NUL byte".to_owned())
}

fn check(code: c_int) -> Result<(), String> {
    if code >= 0 {
        return Ok(());
    }
    // SAFETY: mpv_error_string always returns a valid static string.
    let text = unsafe { CStr::from_ptr(ffi::mpv_error_string(code)) };
    Err(text.to_string_lossy().into_owned())
}

/// Passes `args` on as a NULL-terminated list of C strings.
fn with_args(args: &[&str], run: impl FnOnce(*const *const c_char) -> c_int) -> Result<(), String> {
    let args = args.iter().map(|arg| cstring(arg)).collect::<Result<Vec<_>, _>>()?;
    let mut list: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
    list.push(ptr::null());
    check(run(list.as_ptr()))
}

unsafe extern "C" fn on_frame(data: *mut c_void) {
    // SAFETY: `data` is the `wake` allocation, which outlives all mpv callbacks.
    let wake = unsafe { &*data.cast::<WakeUp>() };
    wake(Wake::Frame);
}

unsafe extern "C" fn on_events(data: *mut c_void) {
    // SAFETY: As in `on_frame`.
    let wake = unsafe { &*data.cast::<WakeUp>() };
    wake(Wake::Events);
}

unsafe extern "C" fn on_get_proc_address(data: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: `data` is the `get_proc_address` allocation, which outlives the
    // render context, and mpv passes a valid C string.
    unsafe {
        let load = &*data.cast::<GetProcAddress>();
        load(CStr::from_ptr(name)).cast_mut()
    }
}

/// Options applied before mpv starts. Media comes from a remote server, so
/// anything that would let a stream reach local files or run code is off.
const OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("hwdec", "auto-safe"),
    ("keep-open", "no"),
    ("idle", "yes"),
    ("audio-client-name", "Jellyrust"),
    ("user-agent", concat!("Jellyrust/", env!("CARGO_PKG_VERSION"))),
    // Buffering. By default mpv keeps filling its buffer until it's full, whatever
    // the bitrate. Twenty seconds ride out a hiccup or a disk spinning up, and the
    // size only matters above 25 Mbps.
    ("cache", "yes"),
    ("cache-secs", "20"),
    ("demuxer-max-bytes", "64MiB"),
    ("demuxer-max-back-bytes", "8MiB"),
    ("demuxer-donate-buffer", "no"),
    ("network-timeout", "60"),
    ("curl-buffer-size", "1MiB"),
    // Each extra thread keeps its own decoder state and frames, about 5 MB, while
    // the graphics card does the actual work. Doesn't affect software decoding.
    ("hwdec-threads", "1"),
    // The interface draws its own. This doesn't include subtitles.
    ("video-osd", "no"),
    // Hardening and isolation from the user's own mpv setup.
    ("config", "no"),
    ("load-scripts", "no"),
    ("ytdl", "no"),
    ("osc", "no"),
    ("terminal", "no"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("tls-verify", "yes"),
    // Redirects could carry the access token to another host. mpv has two HTTP
    // implementations, and which one is used depends on its version.
    ("curl-max-redirects", "0"),
    ("stream-lavf-o", "max_redirects=0"),
    ("load-unsafe-playlists", "no"),
    ("access-references", "no"),
    ("ordered-chapters", "no"),
    ("autoload-files", "no"),
    ("resume-playback", "no"),
    ("save-position-on-quit", "no"),
    // Limits what an HLS playlist can point to. Notably excludes `file`.
    ("demuxer-lavf-o", "protocol_whitelist=[http,https,httpproxy,tls,tcp,crypto,data]"),
];

impl Mpv {
    /// The GL context must be current on the calling thread.
    pub fn new(
        get_proc_address: GetProcAddress,
        display: NativeDisplay,
        wake: impl Fn(Wake) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let mut mpv = Self::start(get_proc_address, wake)?;
        mpv.attach(display)?;
        Ok(mpv)
    }

    /// Starts mpv without anything to draw on yet.
    fn start(get_proc_address: GetProcAddress, wake: impl Fn(Wake) + Send + Sync + 'static) -> Result<Self, String> {
        ffi::load()?;
        // SAFETY: No preconditions. Rust programs keep LC_NUMERIC at "C", which
        // mpv requires, because nothing here calls setlocale for it.
        let handle = unsafe { ffi::mpv_create() };
        if handle.is_null() {
            return Err("Couldn't start mpv".into());
        }
        // From here on `Drop` cleans up if a step fails.
        let mpv = Self {
            handle,
            render: Arc::new(Renderer(AtomicPtr::new(ptr::null_mut()))),
            wake: Box::into_raw(Box::new(Box::new(wake))),
            get_proc_address: Box::into_raw(Box::new(get_proc_address)),
        };

        for (name, value) in OPTIONS {
            match mpv.set_option(name, value) {
                // Missing when mpv was built without scripting or curl, in which
                // case there's nothing to turn off, or in older versions.
                Err(_)
                    if matches!(
                        *name,
                        "osc" | "ytdl" | "load-scripts" | "curl-max-redirects" | "curl-buffer-size" | "hwdec-threads"
                    ) => {}
                result => result.map_err(|e| format!("mpv option {name}: {e}"))?,
            }
        }
        // Test runs shouldn't play sound out loud.
        #[cfg(feature = "e2e")]
        {
            mpv.set_option("ao", "null")?;
            // For comparing settings: "name=value name=value".
            for option in std::env::var("JELLYRUST_MPV").unwrap_or_default().split_whitespace() {
                let (name, value) = option.split_once('=').ok_or("expected name=value")?;
                mpv.set_option(name, value)?;
            }
        }
        // SAFETY: `handle` is valid and not yet initialized.
        check(unsafe { ffi::mpv_initialize(handle) })?;

        // The verbose messages say why hardware decoding is used or not.
        // SAFETY: Valid handle and C string.
        check(unsafe { ffi::mpv_request_log_messages(handle, c"v".as_ptr()) })?;
        for (id, (name, format)) in OBSERVED.iter().enumerate() {
            let name = cstring(name)?;
            // SAFETY: `handle` and `name` are valid; mpv copies the name.
            check(unsafe { ffi::mpv_observe_property(handle, id as u64, name.as_ptr(), *format) })?;
        }
        Ok(mpv)
    }

    fn attach(&mut self, display: NativeDisplay) -> Result<(), String> {
        let mut init = ffi::OpenGlInitParams {
            get_proc_address: on_get_proc_address,
            get_proc_address_ctx: self.get_proc_address.cast(),
        };
        let mut params = vec![
            ffi::RenderParam { kind: ffi::PARAM_API_TYPE, data: c"opengl".as_ptr().cast_mut().cast() },
            ffi::RenderParam { kind: ffi::PARAM_OPENGL_INIT, data: (&raw mut init).cast() },
        ];
        match display {
            NativeDisplay::Wayland(data) => params.push(ffi::RenderParam { kind: ffi::PARAM_WL_DISPLAY, data }),
            NativeDisplay::X11(data) => params.push(ffi::RenderParam { kind: ffi::PARAM_X11_DISPLAY, data }),
            NativeDisplay::Unknown => {}
        }
        params.push(ffi::RenderParam { kind: ffi::PARAM_END, data: ptr::null_mut() });

        let mut render = ptr::null_mut();
        // SAFETY: The parameter list is terminated, and everything it points to
        // lives through the call (the loader and display live longer still).
        check(unsafe { ffi::mpv_render_context_create(&raw mut render, self.handle, params.as_mut_ptr()) })?;
        self.render = Arc::new(Renderer(AtomicPtr::new(render)));

        // SAFETY: Both handles are valid, and `wake` is only freed after they are
        // destroyed. The callback just requests a repaint, which is allowed.
        unsafe {
            ffi::mpv_set_wakeup_callback(self.handle, Some(on_events), self.wake.cast());
            ffi::mpv_render_context_set_update_callback(render, Some(on_frame), self.wake.cast());
        }
        Ok(())
    }

    pub fn renderer(&self) -> Arc<Renderer> {
        Arc::clone(&self.render)
    }

    fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let (name, value) = (cstring(name)?, cstring(value)?);
        // SAFETY: Valid handle and C strings.
        check(unsafe { ffi::mpv_set_option_string(self.handle, name.as_ptr(), value.as_ptr()) })
    }

    pub fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let (name, value) = (cstring(name)?, cstring(value)?);
        // SAFETY: Valid handle and C strings.
        check(unsafe { ffi::mpv_set_property_string(self.handle, name.as_ptr(), value.as_ptr()) })
    }

    /// Queues a command without blocking the UI. Arguments are passed as a list,
    /// so nothing in them is parsed as mpv command syntax.
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        self.command_async(0, args)
    }

    /// Loads and selects a subtitle file. Ends in [`Event::SubtitleAdded`].
    pub fn add_subtitle(&self, url: &str, title: &str) -> Result<(), String> {
        self.command_async(SUB_ADD, &["sub-add", url, "select", title])
    }

    fn command_async(&self, id: u64, args: &[&str]) -> Result<(), String> {
        with_args(args, |list| {
            // SAFETY: Valid handle and NULL-terminated list; mpv copies it.
            unsafe { ffi::mpv_command_async(self.handle, id, list) }
        })
    }

    /// Runs a command and waits for it. Only for commands that finish instantly.
    fn command_now(&self, args: &[&str]) -> Result<(), String> {
        with_args(args, |list| {
            // SAFETY: Valid handle and NULL-terminated list.
            unsafe { ffi::mpv_command(self.handle, list) }
        })
    }

    /// Starts playing a plain file, sending `header` with every request.
    ///
    /// The file can't make mpv open anything else, so the access token in the
    /// header only ever goes to the server the URL points to.
    pub fn load_file(&self, url: &str, header: &str, start_seconds: f64) -> Result<(), String> {
        self.load(url, Some(header), start_seconds)
    }

    /// Starts playing an HLS stream. Its playlist may point to any host, so no
    /// credentials are attached. Jellyfin puts them in the playlist's own URLs.
    pub fn load_hls(&self, url: &str, start_seconds: f64) -> Result<(), String> {
        self.load(url, None, start_seconds)
    }

    fn load(&self, url: &str, header: Option<&str>, start_seconds: f64) -> Result<(), String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("Unsupported stream address".into());
        }
        // `append` takes the header verbatim instead of splitting it at commas.
        self.command_now(&["change-list", "http-header-fields", "clr", ""])?;
        if let Some(header) = header {
            self.command_now(&["change-list", "http-header-fields", "append", header])?;
        }
        self.set("access-references", if header.is_none() { "yes" } else { "no" })?;
        let start = if start_seconds > 0.0 { format!("{start_seconds:.3}") } else { "none".into() };
        self.set("start", &start)?;
        // Tracks are picked explicitly once the file has loaded.
        self.set("aid", "auto")?;
        self.set("sid", "no")?;
        self.set("pause", "no")?;
        self.command(&["loadfile", url, "replace"])
    }

    /// Returns the next pending event without blocking.
    pub fn poll(&self) -> Option<Event> {
        loop {
            // SAFETY: Valid handle. The event stays valid until the next call,
            // and everything in it is copied before then.
            let event = unsafe { &*ffi::mpv_wait_event(self.handle, 0.0) };
            match event.id {
                ffi::EVENT_NONE => return None,
                ffi::EVENT_SHUTDOWN => return Some(Event::Shutdown),
                ffi::EVENT_FILE_LOADED => return Some(Event::FileLoaded),
                ffi::EVENT_PLAYBACK_RESTART => return Some(Event::PlaybackRestart),
                ffi::EVENT_COMMAND_REPLY if event.userdata == SUB_ADD => {
                    return Some(Event::SubtitleAdded(event.error >= 0));
                }
                ffi::EVENT_LOG_MESSAGE if !event.data.is_null() => {
                    // SAFETY: LOG_MESSAGE events carry an mpv_event_log_message,
                    // whose strings are valid.
                    unsafe { note(&*event.data.cast::<ffi::EventLogMessage>()) };
                }
                ffi::EVENT_END_FILE if !event.data.is_null() => {
                    // SAFETY: END_FILE events carry an mpv_event_end_file.
                    let end = unsafe { &*event.data.cast::<ffi::EventEndFile>() };
                    match end.reason {
                        ffi::END_FILE_EOF => return Some(Event::EndOfFile),
                        ffi::END_FILE_ERROR => {
                            let reason = check(end.error).err().unwrap_or_default();
                            return Some(Event::Failed(reason));
                        }
                        // Stopped or replaced by us.
                        _ => {}
                    }
                }
                ffi::EVENT_PROPERTY_CHANGE if !event.data.is_null() => {
                    let Some((name, expected)) = OBSERVED.get(event.userdata as usize) else { continue };
                    // SAFETY: PROPERTY_CHANGE events carry an mpv_event_property.
                    let property = unsafe { &*event.data.cast::<ffi::EventProperty>() };
                    let value = if property.format != *expected || property.data.is_null() {
                        Value::None
                    } else {
                        // SAFETY: `format` says which type `data` points to.
                        unsafe { read_value(property) }
                    };
                    return Some(Event::Property(name, value));
                }
                _ => {}
            }
        }
    }
}

/// Keeps messages from mpv that help to understand a problem.
///
/// # Safety
/// The strings in `message` must be valid.
unsafe fn note(message: &ffi::EventLogMessage) {
    // SAFETY: Guaranteed by the caller.
    let (prefix, text) = unsafe { (CStr::from_ptr(message.prefix), CStr::from_ptr(message.text)) };
    let (prefix, text) = (prefix.to_string_lossy(), text.to_string_lossy());
    if message.log_level <= ffi::LOG_WARN {
        report::problem(&format!("mpv, {prefix}: {text}"));
    } else if prefix == "vd" {
        report::decoder(&format!("{prefix}: {text}"));
    } else if prefix.starts_with("libmpv_render") {
        report::renderer(&format!("{prefix}: {text}"));
    }
}

/// # Safety
/// `property.data` must point to a value of type `property.format`.
unsafe fn read_value(property: &ffi::EventProperty) -> Value {
    // SAFETY: Guaranteed by the caller.
    unsafe {
        match property.format {
            ffi::FORMAT_FLAG => Value::Flag(*property.data.cast::<c_int>() != 0),
            ffi::FORMAT_DOUBLE => Value::Double(*property.data.cast::<f64>()),
            ffi::FORMAT_STRING => {
                let text = *property.data.cast::<*const c_char>();
                if text.is_null() {
                    Value::None
                } else {
                    Value::Text(CStr::from_ptr(text).to_string_lossy().into_owned())
                }
            }
            _ => Value::None,
        }
    }
}

impl Renderer {
    /// Acknowledges mpv's update callback. Must be called once per repaint.
    pub fn update(&self) {
        let context = self.0.load(Ordering::Acquire);
        if !context.is_null() {
            // SAFETY: Non-null means the context is still alive.
            unsafe { ffi::mpv_render_context_update(context) };
        }
    }

    /// Draws the current frame over the whole default framebuffer.
    pub fn draw(&self, width: i32, height: i32) {
        let context = self.0.load(Ordering::Acquire);
        if context.is_null() || width <= 0 || height <= 0 {
            return;
        }
        let mut fbo = ffi::OpenGlFbo { fbo: 0, w: width, h: height, internal_format: 0 };
        let mut flip: c_int = 1;
        // The swap already waits for vsync; waiting here would stall the UI.
        let mut block: c_int = 0;
        let mut params = [
            ffi::RenderParam { kind: ffi::PARAM_OPENGL_FBO, data: (&raw mut fbo).cast() },
            ffi::RenderParam { kind: ffi::PARAM_FLIP_Y, data: (&raw mut flip).cast() },
            ffi::RenderParam { kind: ffi::PARAM_BLOCK_FOR_TARGET_TIME, data: (&raw mut block).cast() },
            ffi::RenderParam { kind: ffi::PARAM_END, data: ptr::null_mut() },
        ];
        // SAFETY: Terminated list of live parameters. Runs in egui's paint
        // callback, where the GL context is current.
        unsafe { ffi::mpv_render_context_render(context, params.as_mut_ptr()) };
    }
}

impl Drop for Mpv {
    /// Must run on the UI thread with the GL context current, as in
    /// `eframe::App::on_exit`, and not while a paint callback is running.
    fn drop(&mut self) {
        // SAFETY: mpv requires the render context to go first. After both are
        // gone no callback can run, so the boxes they point to can be freed.
        unsafe {
            let render = self.render.0.swap(ptr::null_mut(), Ordering::AcqRel);
            if !render.is_null() {
                ffi::mpv_render_context_set_update_callback(render, None, ptr::null_mut());
                ffi::mpv_render_context_free(render);
            }
            ffi::mpv_terminate_destroy(self.handle);
            drop(Box::from_raw(self.wake));
            drop(Box::from_raw(self.get_proc_address));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Different versions of mpv know different options.
    #[test]
    fn installed_mpv_accepts_all_options() {
        if ffi::load().is_err() {
            eprintln!("skipped, because libmpv isn't installed");
            return;
        }
        Mpv::start(Arc::new(|_: &CStr| ptr::null()), |_| {}).map(drop).unwrap();
    }
}
