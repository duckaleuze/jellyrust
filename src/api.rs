//! Minimal blocking Jellyfin API client. Everything here runs on worker threads.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::json;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;
use ureq::http::Uri;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, ResponseExt};

pub const TICKS_PER_SECOND: f64 = 10_000_000.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_JSON_BYTES: u64 = 32 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

// ---------------------------------------------------------------- errors

#[derive(Debug, Clone, PartialEq)]
pub enum ApiError {
    /// The token was revoked or has expired.
    Unauthorized,
    Other(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => f.write_str("Your session has expired. Sign in again."),
            Self::Other(message) => f.write_str(message),
        }
    }
}

impl From<ureq::Error> for ApiError {
    fn from(e: ureq::Error) -> Self {
        Self::Other(match e {
            ureq::Error::Timeout(_) => "The server took too long to respond.".into(),
            ureq::Error::HostNotFound => "Server not found. Check the address.".into(),
            ureq::Error::ConnectionFailed => "Couldn't connect to the server.".into(),
            ureq::Error::Io(e) => match e.kind() {
                std::io::ErrorKind::ConnectionRefused => {
                    "The server refused the connection. Check the address and port.".into()
                }
                _ if e.to_string().contains("certificate") => {
                    "The server's security certificate isn't valid, so the connection was stopped.".into()
                }
                _ => format!("Network error: {e}"),
            },
            e => format!("Request failed: {e}"),
        })
    }
}

pub type Result<T> = std::result::Result<T, ApiError>;

fn err<T>(message: impl Into<String>) -> Result<T> {
    Err(ApiError::Other(message.into()))
}

// ----------------------------------------------------------------- models

/// Jellyfin sends `null` for many empty fields, which plain `default` rejects.
fn nullable<'de, D, T>(d: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct UserData {
    pub played: bool,
    pub is_favorite: bool,
    pub playback_position_ticks: i64,
    pub played_percentage: Option<f32>,
    pub unplayed_item_count: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ImageTags {
    primary: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Item {
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    #[serde(rename = "Type", deserialize_with = "nullable")]
    pub kind: String,
    pub collection_type: Option<String>,
    pub overview: Option<String>,
    pub production_year: Option<i32>,
    pub run_time_ticks: Option<i64>,
    pub community_rating: Option<f32>,
    pub official_rating: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub genres: Vec<String>,
    pub series_name: Option<String>,
    pub series_id: Option<String>,
    pub season_id: Option<String>,
    pub index_number: Option<i32>,
    pub parent_index_number: Option<i32>,
    #[serde(deserialize_with = "nullable")]
    pub image_tags: ImageTags,
    #[serde(deserialize_with = "nullable")]
    pub backdrop_image_tags: Vec<String>,
    pub parent_backdrop_item_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub parent_backdrop_image_tags: Vec<String>,
    pub series_primary_image_tag: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub user_data: UserData,
}

impl Item {
    pub fn is_playable(&self) -> bool {
        matches!(self.kind.as_str(), "Movie" | "Episode" | "Video" | "MusicVideo" | "Trailer")
    }

    /// 0..1 if partially watched.
    pub fn progress(&self) -> Option<f32> {
        let percent = self.user_data.played_percentage?;
        (percent > 0.0 && percent < 100.0).then_some(percent / 100.0)
    }

    pub fn resume_seconds(&self) -> f64 {
        self.user_data.playback_position_ticks.max(0) as f64 / TICKS_PER_SECOND
    }

    /// "S1:E6", when known.
    pub fn episode_code(&self) -> Option<String> {
        match (self.parent_index_number, self.index_number) {
            (Some(s), Some(e)) => Some(format!("S{s}:E{e}")),
            (None, Some(e)) => Some(format!("E{e}")),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Page {
    #[serde(deserialize_with = "nullable")]
    pub items: Vec<Item>,
    pub total_record_count: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaStream {
    pub index: i64,
    #[serde(rename = "Type", deserialize_with = "nullable")]
    pub kind: String,
    pub display_title: Option<String>,
    pub is_external: bool,
    pub is_external_url: Option<bool>,
    pub delivery_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct MediaSource {
    #[serde(deserialize_with = "nullable")]
    id: String,
    supports_direct_play: bool,
    supports_direct_stream: bool,
    transcoding_url: Option<String>,
    #[serde(deserialize_with = "nullable")]
    media_streams: Vec<MediaStream>,
    default_audio_stream_index: Option<i64>,
    default_subtitle_stream_index: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct PlaybackInfo {
    #[serde(deserialize_with = "nullable")]
    media_sources: Vec<MediaSource>,
    play_session_id: Option<String>,
    error_code: Option<String>,
}

/// Everything the player needs to open one item.
#[derive(Clone)]
pub struct Stream {
    pub url: String,
    pub transcoding: bool,
    pub media_source_id: String,
    pub play_session_id: String,
    pub streams: Vec<MediaStream>,
    pub audio_index: Option<i64>,
    pub subtitle_index: Option<i64>,
}

/// A part of a video that people may want to skip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub kind: SegmentKind,
    /// In seconds.
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SegmentKind {
    Intro,
    Recap,
    Commercial,
    Preview,
    Credits,
}

impl SegmentKind {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Intro" => Self::Intro,
            "Recap" => Self::Recap,
            "Commercial" => Self::Commercial,
            "Preview" => Self::Preview,
            "Outro" => Self::Credits,
            _ => return None,
        })
    }
}

/// Pictures of a video at regular intervals, which the server keeps as sheets of
/// many small ones. Jellyfin calls this trickplay.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Previews {
    /// Of one picture, in pixels.
    pub width: u32,
    pub height: u32,
    /// Pictures per row and column of a sheet.
    pub tile_width: u32,
    pub tile_height: u32,
    pub thumbnail_count: u32,
    /// Milliseconds between two pictures.
    pub interval: u32,
    #[serde(skip)]
    pub source_id: String,
}

impl Previews {
    /// Whether the numbers make sense, and a sheet is small enough to load.
    fn is_usable(&self) -> bool {
        let fits = |size: u32, count: u32| {
            size > 0 && count > 0 && u64::from(size) * u64::from(count) <= crate::images::MAX_DIMENSION as u64
        };
        fits(self.width, self.tile_width)
            && fits(self.height, self.tile_height)
            && self.thumbnail_count > 0
            && self.interval > 0
    }

    /// The sheet with the picture for this time, and its column and row there.
    pub fn locate(&self, seconds: f64) -> (u32, u32, u32) {
        let index = (seconds.max(0.0) * 1000.0 / f64::from(self.interval)) as u32;
        let index = index.min(self.thumbnail_count - 1);
        let place = index % (self.tile_width * self.tile_height);
        (index / (self.tile_width * self.tile_height), place % self.tile_width, place / self.tile_width)
    }
}

#[derive(Clone, Default)]
pub struct PlayOptions {
    pub max_bitrate: u64,
    pub start_ticks: i64,
    pub media_source_id: Option<String>,
    pub audio_index: Option<i64>,
    /// -1 disables subtitles.
    pub subtitle_index: Option<i64>,
}

/// A snapshot of the player for the server's playback tracking.
#[derive(Clone)]
pub struct Progress {
    pub item_id: String,
    pub media_source_id: String,
    pub play_session_id: String,
    pub position_ticks: i64,
    pub paused: bool,
    pub transcoding: bool,
    pub audio_index: Option<i64>,
    pub subtitle_index: Option<i64>,
    pub volume: i32,
}

pub enum ReportKind {
    Start,
    Progress,
    Stop,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Sort {
    #[default]
    Name,
    Added,
    Released,
    Rating,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Name, Self::Added, Self::Released, Self::Rating];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Added => "Date added",
            Self::Released => "Release date",
            Self::Rating => "Rating",
        }
    }

    fn query(self) -> &'static str {
        match self {
            Self::Name => "sortBy=SortName&sortOrder=Ascending",
            Self::Added => "sortBy=DateCreated,SortName&sortOrder=Descending",
            Self::Released => "sortBy=PremiereDate,SortName&sortOrder=Descending",
            Self::Rating => "sortBy=CommunityRating,SortName&sortOrder=Descending",
        }
    }
}

// ------------------------------------------------------- input validation

/// Percent-encodes a query value.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// IDs come from the server and end up in URL paths and file names, so nothing
/// but GUID characters is let through.
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn checked(id: &str) -> Result<&str> {
    if is_safe_id(id) { Ok(id) } else { err("The server sent an invalid ID.") }
}

fn host_of(uri: &Uri) -> &str {
    uri.host().unwrap_or_default().trim_start_matches('[').trim_end_matches(']')
}

/// Whether a host is on the local machine or network, where plain HTTP is normal.
fn is_local_host(host: &str) -> bool {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => is_local_v4(ip),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.to_ipv4_mapped().is_some_and(is_local_v4)
        }
        Err(_) => {
            let host = host.to_ascii_lowercase();
            !host.contains('.')
                || [".local", ".lan", ".home", ".internal", ".home.arpa", ".localhost"]
                    .iter()
                    .any(|suffix| host.ends_with(suffix))
        }
    }
}

fn is_local_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    // 100.64.0.0/10 is used by overlay networks such as Tailscale.
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
}

/// True if signing in to this address would send the password unencrypted over
/// the internet.
pub fn is_insecure_remote(input: &str) -> bool {
    normalize_server(input).is_ok_and(|url| {
        url.starts_with("http://") && url.parse::<Uri>().is_ok_and(|uri| !is_local_host(host_of(&uri)))
    })
}

/// Turns user input into a base URL with no trailing slash. Without an explicit
/// scheme, local hosts use HTTP and everything else uses HTTPS.
pub fn normalize_server(input: &str) -> std::result::Result<String, String> {
    const INVALID: &str = "That isn't a valid server address.";
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter your server's address.".into());
    }
    let with_scheme = if input.contains("://") {
        input.to_owned()
    } else {
        let uri: Uri = format!("http://{input}").parse().map_err(|_| INVALID)?;
        let scheme = if is_local_host(host_of(&uri)) { "http" } else { "https" };
        format!("{scheme}://{input}")
    };
    // People paste the address of the web client.
    let trimmed = with_scheme.split(['?', '#']).next().unwrap_or_default();
    let uri: Uri = trimmed.parse().map_err(|_| INVALID)?;
    let scheme = uri.scheme_str().unwrap_or_default();
    if scheme != "http" && scheme != "https" {
        return Err("The address must start with http:// or https://.".into());
    }
    let authority = uri.authority().ok_or(INVALID)?.as_str();
    if host_of(&uri).is_empty() || authority.contains('@') {
        return Err(INVALID.into());
    }
    let mut path = uri.path().trim_end_matches('/');
    path = path.strip_suffix("/index.html").unwrap_or(path);
    path = path.strip_suffix("/web").unwrap_or(path);
    Ok(format!("{scheme}://{authority}{path}"))
}

// ----------------------------------------------------------------- client

fn build_agent() -> Agent {
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .user_agent(format!("Jellyrust/{VERSION}"))
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        // Following redirects with credentials attached could leak them, so only
        // the unauthenticated probe in `discover` does.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .max_idle_connections_per_host(6)
        // The defaults add up to 256 KB for every open connection.
        .input_buffer_size(32 * 1024)
        .output_buffer_size(8 * 1024)
        .build()
        .into()
}

fn device_name() -> String {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    #[cfg(target_os = "macos")]
    let name = crate::report::fact(c"kern.hostname").trim_end_matches(".local").to_owned();
    #[cfg(not(any(windows, target_os = "macos")))]
    let name = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).take(64).collect();
    if name.is_empty() { std::env::consts::OS.into() } else { name }
}

fn auth_header(device_id: &str, token: Option<&str>) -> String {
    let mut header = format!(
        "MediaBrowser Client=\"Jellyrust\", Device=\"{}\", DeviceId=\"{device_id}\", Version=\"{VERSION}\"",
        device_name()
    );
    if let Some(token) = token {
        let _ = write!(header, ", Token=\"{token}\"");
    }
    header
}

fn check_status(status: u16) -> Result<()> {
    match status {
        200..=299 => Ok(()),
        401 => Err(ApiError::Unauthorized),
        403 => err("Your account isn't allowed to do that."),
        404 => err("Not found on the server."),
        300..=399 => err("The server redirected the request. Check the server address."),
        500..=599 => err(format!("The server had a problem (HTTP {status}).")),
        _ => err(format!("The server rejected the request (HTTP {status}).")),
    }
}

/// Checks that a Jellyfin server answers at `base` and returns the final base
/// URL after any redirect, e.g. from HTTP to HTTPS.
fn discover(agent: &Agent, base: &str) -> Result<String> {
    const PROBE: &str = "/System/Info/Public";
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Info {
        product_name: Option<String>,
        id: Option<String>,
    }

    let mut response = agent.get(format!("{base}{PROBE}")).config().max_redirects(4).build().call()?;
    let landed = response.get_uri().to_string();
    if !response.status().is_success() {
        return err("No Jellyfin server was found at that address.");
    }
    let info: Info = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_json()
        .map_err(|_| ApiError::Other("No Jellyfin server was found at that address.".into()))?;
    if info.id.is_none() || !info.product_name.is_some_and(|name| name.contains("Jellyfin")) {
        return err("That address isn't a Jellyfin server.");
    }
    let landed = landed.strip_suffix(PROBE).unwrap_or(base);
    if base.starts_with("https://") && !landed.starts_with("https://") {
        return err("The server redirected to an unencrypted address, so sign-in was stopped.");
    }
    normalize_server(landed).map_err(ApiError::Other)
}

/// The newest release, if it's newer than this program. This asks GitHub and
/// says nothing about the user or their server.
pub fn newer_version() -> Result<Option<String>> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }
    let url = "https://api.github.com/repos/duckaleuze/jellyrust/releases/latest";
    #[cfg(feature = "e2e")]
    let url = &std::env::var("JELLYRUST_UPDATES").unwrap_or(url.into());
    let mut response = build_agent().get(url).header("Accept", "application/vnd.github+json").call()?;
    check_status(response.status().as_u16())?;
    let release: Release = response.body_mut().with_config().limit(1024 * 1024).read_json()?;
    Ok(Some(release.tag_name.trim_start_matches('v').to_owned()).filter(|found| is_newer(found, VERSION)))
}

/// Compares versions like "1.2.3". Anything else is never newer.
pub fn is_newer(found: &str, current: &str) -> bool {
    let parse = |version: &str| -> Option<[u32; 3]> {
        let parts = version.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u32>>>()?;
        parts.try_into().ok()
    };
    matches!((parse(found), parse(current)), (Some(found), Some(current)) if found > current)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoginUser {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoginReply {
    user: LoginUser,
    access_token: String,
}

/// Signing in by entering a code on a device that's already signed in.
pub struct QuickConnect {
    agent: Agent,
    base: String,
    device_id: String,
    /// Proves that we're the ones who asked for the code.
    secret: String,
    /// What the user has to enter.
    pub code: String,
}

impl QuickConnect {
    pub fn start(server: &str, device_id: &str) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Reply {
            secret: String,
            code: String,
        }
        let agent = build_agent();
        let base = discover(&agent, &normalize_server(server).map_err(ApiError::Other)?)?;
        let mut response = agent
            .post(format!("{base}/QuickConnect/Initiate"))
            .header("Authorization", auth_header(device_id, None))
            .send_empty()?;
        match check_status(response.status().as_u16()) {
            Err(ApiError::Unauthorized) => return err("Quick Connect is turned off on this server."),
            other => other?,
        }
        let reply: Reply = response.body_mut().with_config().limit(64 * 1024).read_json()?;
        let (secret, code) = (checked(&reply.secret)?.to_owned(), checked(&reply.code)?.to_owned());
        Ok(Self { agent, base, device_id: device_id.to_owned(), secret, code })
    }

    /// Whether the code has been entered.
    pub fn is_approved(&self) -> Result<bool> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Reply {
            authenticated: bool,
        }
        let url = format!("{}/QuickConnect/Connect?secret={}", self.base, self.secret);
        let mut response = self.agent.get(url).header("Authorization", auth_header(&self.device_id, None)).call()?;
        if response.status().as_u16() == 404 {
            return err("The code has expired. Try again.");
        }
        check_status(response.status().as_u16())?;
        let reply: Reply = response.body_mut().with_config().limit(64 * 1024).read_json()?;
        Ok(reply.authenticated)
    }

    pub fn finish(self) -> Result<(Api, crate::config::Session)> {
        let mut response = self
            .agent
            .post(format!("{}/Users/AuthenticateWithQuickConnect", self.base))
            .header("Authorization", auth_header(&self.device_id, None))
            .send_json(json!({ "Secret": self.secret }))?;
        check_status(response.status().as_u16())?;
        let reply: LoginReply = response.body_mut().with_config().limit(MAX_JSON_BYTES).read_json()?;
        Api::signed_in(self.agent, self.base, reply, &self.device_id)
    }
}

pub struct Api {
    agent: Agent,
    pub base: String,
    pub user_id: String,
    token: String,
    auth: String,
}

impl Api {
    /// Rejects stored or received values that aren't safe to put in headers.
    pub fn new(session: &crate::config::Session, device_id: &str) -> Result<Self> {
        Self::with_agent(build_agent(), session, device_id)
    }

    fn with_agent(agent: Agent, session: &crate::config::Session, device_id: &str) -> Result<Self> {
        Ok(Self {
            agent,
            base: normalize_server(&session.server).map_err(ApiError::Other)?,
            user_id: checked(&session.user_id)?.to_owned(),
            token: checked(&session.token)?.to_owned(),
            auth: auth_header(device_id, Some(&session.token)),
        })
    }

    pub fn login(server: &str, user: &str, password: &str, device_id: &str) -> Result<(Self, crate::config::Session)> {
        let agent = build_agent();
        let base = discover(&agent, &normalize_server(server).map_err(ApiError::Other)?)?;
        let mut response = agent
            .post(format!("{base}/Users/AuthenticateByName"))
            .header("Authorization", auth_header(device_id, None))
            .send_json(json!({ "Username": user, "Pw": password }))?;
        match check_status(response.status().as_u16()) {
            Err(ApiError::Unauthorized) => return err("Wrong username or password."),
            other => other?,
        }
        let reply: LoginReply = response.body_mut().with_config().limit(MAX_JSON_BYTES).read_json()?;
        Self::signed_in(agent, base, reply, device_id)
    }

    fn signed_in(
        agent: Agent,
        base: String,
        reply: LoginReply,
        device_id: &str,
    ) -> Result<(Self, crate::config::Session)> {
        let session = crate::config::Session {
            server: base,
            user_id: reply.user.id,
            user_name: reply.user.name,
            token: reply.access_token,
        };
        Ok((Self::with_agent(agent, &session, device_id)?, session))
    }

    pub fn host(&self) -> &str {
        let rest = self.base.split("://").nth(1).unwrap_or_default();
        let authority = rest.split('/').next().unwrap_or_default();
        match authority.rsplit_once(':') {
            Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
            _ => authority,
        }
    }

    /// The header mpv sends with media requests. It has no commas or newlines.
    pub fn media_auth_header(&self) -> String {
        format!("Authorization: MediaBrowser Token=\"{}\"", self.token)
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let mut response = self.agent.get(format!("{}{path}", self.base)).header("Authorization", &self.auth).call()?;
        check_status(response.status().as_u16())?;
        Ok(response.body_mut().with_config().limit(MAX_JSON_BYTES).read_json()?)
    }

    fn post<T: DeserializeOwned>(&self, path: &str, body: serde_json::Value) -> Result<T> {
        let mut response =
            self.agent.post(format!("{}{path}", self.base)).header("Authorization", &self.auth).send_json(body)?;
        check_status(response.status().as_u16())?;
        Ok(response.body_mut().with_config().limit(MAX_JSON_BYTES).read_json()?)
    }

    pub fn logout(&self) -> Result<()> {
        let response = self
            .agent
            .post(format!("{}/Sessions/Logout", self.base))
            .header("Authorization", &self.auth)
            .send_empty()?;
        check_status(response.status().as_u16())
    }

    pub fn views(&self) -> Result<Vec<Item>> {
        let page: Page = self.get(&format!("/UserViews?userId={}", self.user_id))?;
        // Music, books, photos and live TV aren't supported.
        Ok(page
            .items
            .into_iter()
            .filter(|view| {
                matches!(
                    view.collection_type.as_deref(),
                    None | Some("movies" | "tvshows" | "boxsets" | "homevideos" | "musicvideos" | "mixed")
                )
            })
            .collect())
    }

    pub fn resume(&self) -> Result<Vec<Item>> {
        let page: Page = self.get(&format!(
            "/UserItems/Resume?userId={}&limit=20&mediaTypes=Video&enableTotalRecordCount=false",
            self.user_id
        ))?;
        Ok(page.items)
    }

    pub fn next_up(&self) -> Result<Vec<Item>> {
        let page: Page = self.get(&format!(
            "/Shows/NextUp?userId={}&limit=20&enableResumable=false&enableTotalRecordCount=false",
            self.user_id
        ))?;
        Ok(page.items)
    }

    pub fn latest(&self, view_id: &str) -> Result<Vec<Item>> {
        self.get(&format!("/Items/Latest?userId={}&parentId={}&limit=20", self.user_id, checked(view_id)?))
    }

    /// One page of a library or collection.
    pub fn browse(&self, parent: &Item, sort: Sort, start: usize, limit: usize) -> Result<Page> {
        let filter = match (parent.kind.as_str(), parent.collection_type.as_deref()) {
            ("BoxSet", _) => "",
            (_, Some("movies")) => "&recursive=true&includeItemTypes=Movie",
            (_, Some("tvshows")) => "&recursive=true&includeItemTypes=Series",
            (_, Some("boxsets")) => "&recursive=true&includeItemTypes=BoxSet",
            (_, Some("musicvideos")) => "&recursive=true&includeItemTypes=MusicVideo",
            _ => "&recursive=true&includeItemTypes=Movie,Series,Video",
        };
        self.get(&format!(
            "/Items?userId={}&parentId={}&startIndex={start}&limit={limit}&{}{filter}",
            self.user_id,
            checked(&parent.id)?,
            sort.query(),
        ))
    }

    pub fn search(&self, term: &str) -> Result<Vec<Item>> {
        let page: Page = self.get(&format!(
            "/Items?userId={}&recursive=true&includeItemTypes=Movie,Series,Episode,BoxSet&limit=60\
             &enableTotalRecordCount=false&searchTerm={}",
            self.user_id,
            encode(term)
        ))?;
        Ok(page.items)
    }

    pub fn item(&self, id: &str) -> Result<Item> {
        self.get(&format!("/Items/{}?userId={}", checked(id)?, self.user_id))
    }

    pub fn seasons(&self, series_id: &str) -> Result<Vec<Item>> {
        let page: Page = self.get(&format!("/Shows/{}/Seasons?userId={}", checked(series_id)?, self.user_id))?;
        Ok(page.items)
    }

    pub fn episodes(&self, series_id: &str, season_id: &str) -> Result<Vec<Item>> {
        let page: Page = self.get(&format!(
            "/Shows/{}/Episodes?userId={}&seasonId={}&fields=Overview",
            checked(series_id)?,
            self.user_id,
            checked(season_id)?
        ))?;
        Ok(page.items)
    }

    /// The episodes directly before and after this one.
    pub fn adjacent(&self, series_id: &str, episode_id: &str) -> Result<(Option<Item>, Option<Item>)> {
        let page: Page = self.get(&format!(
            "/Shows/{}/Episodes?userId={}&adjacentTo={}",
            checked(series_id)?,
            self.user_id,
            checked(episode_id)?
        ))?;
        let Some(at) = page.items.iter().position(|e| e.id == episode_id) else {
            return Ok((None, None));
        };
        let next = page.items.get(at + 1).cloned();
        let previous = at.checked_sub(1).and_then(|i| page.items.get(i).cloned());
        Ok((previous, next))
    }

    /// The episode to continue a series with.
    pub fn series_next_up(&self, series_id: &str) -> Result<Option<Item>> {
        let page: Page = self.get(&format!(
            "/Shows/NextUp?userId={}&seriesId={}&limit=1&enableTotalRecordCount=false",
            self.user_id,
            checked(series_id)?
        ))?;
        Ok(page.items.into_iter().next())
    }

    fn set_flag(&self, route: &str, id: &str, on: bool) -> Result<UserData> {
        let url = format!("{}/{route}/{}?userId={}", self.base, checked(id)?, self.user_id);
        let mut response = if on {
            self.agent.post(url).header("Authorization", &self.auth).send_empty()?
        } else {
            self.agent.delete(url).header("Authorization", &self.auth).call()?
        };
        check_status(response.status().as_u16())?;
        Ok(response.body_mut().with_config().limit(MAX_JSON_BYTES).read_json()?)
    }

    pub fn set_played(&self, id: &str, on: bool) -> Result<UserData> {
        self.set_flag("UserPlayedItems", id, on)
    }

    pub fn set_favorite(&self, id: &str, on: bool) -> Result<UserData> {
        self.set_flag("UserFavoriteItems", id, on)
    }

    // ------------------------------------------------------------ playback

    /// Asks the server how to play an item. mpv can decode practically anything,
    /// so the original file is used unless the bitrate limit rules it out.
    pub fn open_stream(&self, item_id: &str, options: &PlayOptions) -> Result<Stream> {
        let item_id = checked(item_id)?;
        let bitrate = if options.max_bitrate == 0 { 1_000_000_000 } else { options.max_bitrate };
        let subtitles: Vec<_> =
            ["srt", "subrip", "ass", "ssa", "vtt", "webvtt", "mov_text", "pgssub", "dvdsub", "dvbsub"]
                .iter()
                .map(|format| json!({ "Format": format, "Method": "Embed" }))
                .chain(
                    ["srt", "subrip", "ass", "ssa", "vtt", "webvtt", "pgssub"]
                        .iter()
                        .map(|format| json!({ "Format": format, "Method": "External" })),
                )
                .collect();
        let mut body = json!({
            "UserId": self.user_id,
            "MaxStreamingBitrate": bitrate,
            "StartTimeTicks": options.start_ticks,
            "AutoOpenLiveStream": true,
            "EnableDirectPlay": true,
            "EnableDirectStream": true,
            "EnableTranscoding": true,
            "DeviceProfile": {
                "Name": "Jellyrust",
                "MaxStreamingBitrate": bitrate,
                "MaxStaticBitrate": bitrate,
                "DirectPlayProfiles": [{ "Type": "Video" }, { "Type": "Audio" }],
                "TranscodingProfiles": [{
                    "Type": "Video",
                    "Context": "Streaming",
                    "Protocol": "hls",
                    "Container": "ts",
                    "VideoCodec": "h264",
                    "AudioCodec": "aac,ac3,mp3",
                    "MaxAudioChannels": "6",
                    "MinSegments": 1,
                }],
                "ContainerProfiles": [],
                "CodecProfiles": [],
                "SubtitleProfiles": subtitles,
            },
        });
        if let Some(source) = &options.media_source_id {
            body["MediaSourceId"] = json!(source);
        }
        if let Some(index) = options.audio_index {
            body["AudioStreamIndex"] = json!(index);
        }
        if let Some(index) = options.subtitle_index {
            body["SubtitleStreamIndex"] = json!(index);
        }

        let info: PlaybackInfo = self.post(&format!("/Items/{item_id}/PlaybackInfo?userId={}", self.user_id), body)?;
        if let Some(code) = info.error_code {
            return err(match code.as_str() {
                "NotAllowed" => "Your account isn't allowed to play this.".to_owned(),
                "RateLimitExceeded" => "Too many streams are already playing.".to_owned(),
                _ => "The server has no playable version of this.".to_owned(),
            });
        }
        let Some(source) = info.media_sources.into_iter().next() else {
            return err("The server has no playable version of this.");
        };
        let source_id = checked(&source.id)?.to_owned();
        let play_session_id = info.play_session_id.unwrap_or_default();

        let (url, transcoding) = if source.supports_direct_play || source.supports_direct_stream {
            let url = format!(
                "{}/Videos/{item_id}/stream?static=true&mediaSourceId={source_id}&playSessionId={}",
                self.base,
                encode(&play_session_id)
            );
            (url, false)
        } else if let Some(path) = &source.transcoding_url {
            (self.resolve(path)?, true)
        } else {
            return err("The server can't play this at the selected quality.");
        };

        let mut streams = source.media_streams;
        for stream in &mut streams {
            // Keep subtitle downloads on the server we signed in to.
            stream.delivery_url = match stream.delivery_url.take() {
                Some(path) if stream.is_external_url != Some(true) => self.resolve(&path).ok(),
                _ => None,
            };
        }
        Ok(Stream {
            url,
            transcoding,
            media_source_id: source_id,
            play_session_id,
            streams,
            audio_index: options.audio_index.or(source.default_audio_stream_index),
            subtitle_index: options.subtitle_index.or(source.default_subtitle_stream_index).filter(|index| *index >= 0),
        })
    }

    /// Intros, credits and so on. Empty if the server doesn't know any.
    pub fn segments(&self, item_id: &str) -> Result<Vec<Segment>> {
        #[derive(Default, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        struct Raw {
            #[serde(rename = "Type", deserialize_with = "nullable")]
            kind: String,
            start_ticks: i64,
            end_ticks: i64,
        }
        #[derive(Default, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        struct Reply {
            #[serde(deserialize_with = "nullable")]
            items: Vec<Raw>,
        }
        let reply: Reply = self.get(&format!("/MediaSegments/{}", checked(item_id)?))?;
        let segments = reply.items.iter().filter_map(|raw| {
            let (start, end) = (raw.start_ticks as f64 / TICKS_PER_SECOND, raw.end_ticks as f64 / TICKS_PER_SECOND);
            // Shorter ones are over before anyone could skip them.
            let kind = SegmentKind::from_name(&raw.kind).filter(|_| start >= 0.0 && end - start >= 3.0)?;
            Some(Segment { kind, start, end })
        });
        Ok(segments.collect())
    }

    /// The pictures for the seek bar, if the server has made any.
    pub fn previews(&self, item_id: &str, source_id: &str) -> Result<Option<Previews>> {
        #[derive(Default, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        struct Reply {
            /// By media source, and then by width.
            #[serde(deserialize_with = "nullable")]
            trickplay: HashMap<String, HashMap<String, Previews>>,
        }
        let mut reply: Reply = self.get(&format!("/Items/{}?userId={}", checked(item_id)?, self.user_id))?;
        let Some(sizes) = reply.trickplay.remove(source_id) else { return Ok(None) };
        let best = sizes.into_values().filter(Previews::is_usable).min_by_key(|p| p.width.abs_diff(320));
        Ok(best.map(|previews| Previews { source_id: source_id.to_owned(), ..previews }))
    }

    /// One sheet of preview pictures, as JPEG.
    pub fn preview_sheet(&self, item_id: &str, previews: &Previews, sheet: u32) -> Result<Vec<u8>> {
        let mut response = self
            .agent
            .get(format!(
                "{}/Videos/{}/Trickplay/{}/{sheet}.jpg?mediaSourceId={}",
                self.base,
                checked(item_id)?,
                previews.width,
                checked(&previews.source_id)?
            ))
            .header("Authorization", &self.auth)
            .call()?;
        check_status(response.status().as_u16())?;
        Ok(response.body_mut().with_config().limit(MAX_IMAGE_BYTES).read_to_vec()?)
    }

    /// Joins a server-relative path to the base URL. Absolute URLs are refused,
    /// because the access token is sent along with these requests.
    fn resolve(&self, path: &str) -> Result<String> {
        let plain = path.bytes().all(|b| b.is_ascii_graphic());
        if path.starts_with('/') && !path.starts_with("//") && plain {
            Ok(format!("{}{path}", self.base))
        } else {
            err("The server sent an unexpected stream address.")
        }
    }

    pub fn report(&self, kind: ReportKind, p: &Progress) -> Result<()> {
        let path = match kind {
            ReportKind::Start => "/Sessions/Playing",
            ReportKind::Progress => "/Sessions/Playing/Progress",
            ReportKind::Stop => "/Sessions/Playing/Stopped",
        };
        let response = self
            .agent
            .post(format!("{}{path}", self.base))
            .header("Authorization", &self.auth)
            .config()
            .timeout_global(Some(Duration::from_secs(5)))
            .build()
            .send_json(json!({
                "ItemId": p.item_id,
                "MediaSourceId": p.media_source_id,
                "PlaySessionId": p.play_session_id,
                "PositionTicks": p.position_ticks,
                "IsPaused": p.paused,
                "IsMuted": false,
                "VolumeLevel": p.volume,
                "CanSeek": true,
                "PlayMethod": if p.transcoding { "Transcode" } else { "DirectPlay" },
                "AudioStreamIndex": p.audio_index,
                "SubtitleStreamIndex": p.subtitle_index.unwrap_or(-1),
            }))?;
        check_status(response.status().as_u16())
    }

    // -------------------------------------------------------------- images

    /// Downloads an image as JPEG, scaled by the server to the size we draw.
    pub fn image(&self, image: &ImageRef, width: u32) -> Result<Vec<u8>> {
        let size = match image.kind {
            ImageKind::Primary => format!("fillWidth={width}&fillHeight={}", width * 3 / 2),
            ImageKind::Still | ImageKind::Backdrop => {
                format!("fillWidth={width}&fillHeight={}", width * 9 / 16)
            }
        };
        let mut response = self
            .agent
            .get(format!(
                "{}/Items/{}/Images/{}?{size}&quality=88&format=Jpg&tag={}",
                self.base,
                checked(&image.item_id)?,
                image.kind.path(),
                encode(&image.tag)
            ))
            .header("Authorization", &self.auth)
            .call()?;
        check_status(response.status().as_u16())?;
        Ok(response.body_mut().with_config().limit(MAX_IMAGE_BYTES).read_to_vec()?)
    }
}

// ------------------------------------------------------------- image refs

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImageKind {
    /// A 2:3 poster.
    Primary,
    /// A 16:9 frame from an episode. Also a "Primary" image to Jellyfin.
    Still,
    Backdrop,
}

impl ImageKind {
    fn path(self) -> &'static str {
        match self {
            Self::Primary | Self::Still => "Primary",
            Self::Backdrop => "Backdrop",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ImageRef {
    pub item_id: String,
    pub kind: ImageKind,
    pub tag: String,
}

impl ImageRef {
    fn new(item_id: &str, kind: ImageKind, tag: &str) -> Self {
        Self { item_id: item_id.to_owned(), kind, tag: tag.to_owned() }
    }

    /// Episodes use their series' poster.
    pub fn poster(item: &Item) -> Option<Self> {
        if item.kind == "Episode"
            && let (Some(series), Some(tag)) = (&item.series_id, &item.series_primary_image_tag)
        {
            return Some(Self::new(series, ImageKind::Primary, tag));
        }
        Some(Self::new(&item.id, ImageKind::Primary, item.image_tags.primary.as_ref()?))
    }

    pub fn backdrop(item: &Item) -> Option<Self> {
        if let Some(tag) = item.backdrop_image_tags.first() {
            return Some(Self::new(&item.id, ImageKind::Backdrop, tag));
        }
        let tag = item.parent_backdrop_image_tags.first()?;
        Some(Self::new(item.parent_backdrop_item_id.as_ref()?, ImageKind::Backdrop, tag))
    }

    /// A 16:9 image: the episode's own still, otherwise a backdrop.
    pub fn wide(item: &Item) -> Option<Self> {
        if item.kind == "Episode"
            && let Some(tag) = &item.image_tags.primary
        {
            return Some(Self::new(&item.id, ImageKind::Still, tag));
        }
        Self::backdrop(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_server_addresses() {
        let ok = |input: &str, expected: &str| assert_eq!(normalize_server(input).unwrap(), expected, "{input}");
        ok("192.168.1.2:8096", "http://192.168.1.2:8096");
        ok(" http://nas:8096/ ", "http://nas:8096");
        ok("jellyfin.example.com", "https://jellyfin.example.com");
        ok("https://example.com/jellyfin/", "https://example.com/jellyfin");
        ok("http://nas:8096/web/index.html#/home.html", "http://nas:8096");
        ok("http://nas:8096/web/#/home", "http://nas:8096");
        ok("[::1]:8096", "http://[::1]:8096");
        for bad in ["", "ftp://x", "file:///etc/passwd", "http://", "http://user:pw@host", "a b"] {
            assert!(normalize_server(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn warns_about_plaintext_only_when_remote() {
        assert!(is_insecure_remote("http://example.com"));
        assert!(is_insecure_remote("http://8.8.8.8:8096"));
        for fine in ["example.com", "https://example.com", "http://10.0.0.2", "http://nas.local", "http://100.100.1.1"]
        {
            assert!(!is_insecure_remote(fine), "{fine}");
        }
    }

    #[test]
    fn ids_cannot_escape_a_path() {
        assert!(is_safe_id("0123456789abcdef0123456789abcdef"));
        for bad in ["", "../x", "a/b", "a?b", "a\r\nX: y", "a\"b", "%2e"] {
            assert!(!is_safe_id(bad), "{bad}");
        }
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.9.9"));
        for not_newer in ["0.9.9", "0.9.8", "", "2", "9.9.9-beta", "9.9.9\nx"] {
            assert!(!is_newer(not_newer, "0.9.9"), "{not_newer:?}");
        }
    }

    #[test]
    fn finds_preview_pictures() {
        let previews = Previews {
            width: 320,
            height: 180,
            tile_width: 10,
            tile_height: 10,
            thumbnail_count: 250,
            interval: 10_000,
            source_id: String::new(),
        };
        assert!(previews.is_usable());
        assert_eq!(previews.locate(0.0), (0, 0, 0));
        assert_eq!(previews.locate(1239.0), (1, 3, 2));
        assert_eq!(previews.locate(1e9), (2, 9, 4));
        for (width, interval, tile_width) in [(0, 1, 1), (320, 0, 10), (320, 1, 0), (u32::MAX, 1, u32::MAX)] {
            assert!(!Previews { width, interval, tile_width, ..previews.clone() }.is_usable());
        }
    }

    #[test]
    fn encodes_queries() {
        assert_eq!(encode("a b&c=ñ/"), "a%20b%26c%3D%C3%B1%2F");
    }

    fn api() -> Api {
        let session = crate::config::Session {
            server: "http://nas:8096".into(),
            user_id: "u".into(),
            user_name: "n".into(),
            token: "abc123".into(),
        };
        Api::new(&session, "d").ok().unwrap()
    }

    #[test]
    fn stream_paths_stay_on_the_server() {
        let api = api();
        assert_eq!(api.resolve("/videos/x").unwrap(), "http://nas:8096/videos/x");
        for bad in ["http://evil/x", "//evil/x", "file:///etc/passwd", "x", "/a\r\nb"] {
            assert!(api.resolve(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tokens_cannot_inject_headers() {
        let session = crate::config::Session {
            server: "http://nas".into(),
            user_id: "u".into(),
            user_name: "n".into(),
            token: "abc\r\nX-Evil: 1".into(),
        };
        assert!(Api::new(&session, "d").is_err());
    }

    #[test]
    fn tolerates_nulls_and_missing_fields() {
        let item: Item = serde_json::from_str(
            r#"{"Name":null,"Id":"a","Genres":null,"ImageTags":null,"UserData":null,"Type":"Movie"}"#,
        )
        .unwrap();
        assert!(item.name.is_empty() && item.is_playable());
        assert!(ImageRef::poster(&item).is_none());
    }
}
