//! Settings and session storage.
//!
//! Only the access token is stored, never the password. The file is created
//! with mode 0600 inside a 0700 directory and is replaced atomically. On Windows
//! it's inside the user's profile, which other users can't open either.

use serde::{Deserialize, Serialize};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

// `Debug` is deliberately not derived, so the token can't end up in a log.
#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    pub server: String,
    pub user_id: String,
    pub user_name: String,
    pub token: String,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub device_id: String,
    /// Remembered after sign-out to prefill the login form.
    pub last_server: String,
    pub session: Option<Session>,
    pub volume: f64,
    /// Streaming limit in bits per second. 0 plays the original file.
    pub max_bitrate: u64,
    pub autoplay_next: bool,
    /// The ID of one of the themes in `presets.rs`.
    pub theme: String,
    /// Like "#e86a33". Empty for the one of the theme.
    pub accent: String,
    pub rounded_corners: bool,
    /// Relative to the normal size.
    pub subtitle_scale: f64,
    /// Whether to ask GitHub for new versions.
    pub check_updates: bool,
    /// When that last happened, in seconds since 1970.
    pub updates_checked: u64,
    /// The newest version found.
    pub latest_version: String,
    /// A version the user doesn't want to hear about.
    pub skipped_version: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            device_id: String::new(),
            last_server: String::new(),
            session: None,
            volume: 100.0,
            max_bitrate: 0,
            autoplay_next: true,
            theme: "dark".into(),
            accent: String::new(),
            rounded_corners: true,
            subtitle_scale: 1.0,
            check_updates: true,
            updates_checked: 0,
            latest_version: String::new(),
            skipped_version: String::new(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let mut config: Self =
            fs::read(config_path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        config.volume = if config.volume.is_finite() { config.volume.clamp(0.0, 100.0) } else { 100.0 };
        if !(0.25..=4.0).contains(&config.subtitle_scale) {
            config.subtitle_scale = 1.0;
        }
        if config.device_id.len() != 32 || !config.device_id.bytes().all(|b| b.is_ascii_hexdigit()) {
            config.device_id = random_id();
        }
        config
    }

    /// The newer version to tell the user about, if any.
    pub fn update(&self) -> Option<&str> {
        self.newer_version().filter(|latest| self.check_updates && *latest != self.skipped_version)
    }

    /// The newer version, even if the user doesn't want to hear about it.
    pub fn newer_version(&self) -> Option<&str> {
        let latest = self.latest_version.as_str();
        crate::api::is_newer(latest, env!("CARGO_PKG_VERSION")).then_some(latest)
    }

    pub fn save(&self) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        write_private(&config_path(), &bytes)
    }
}

fn random_id() -> String {
    // Seeded by the system. Only identifies the device to the server; it isn't a
    // secret.
    let half = || RandomState::new().hash_one(0_u8);
    format!("{:016x}{:016x}", half(), half())
}

/// `$env_var/jellyrust`, or `~/fallback/jellyrust`. Relative paths are ignored,
/// as the XDG specification requires.
fn base_dir(env_var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(env_var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(fallback)))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("jellyrust")
}

pub fn config_dir() -> PathBuf {
    let (env_var, fallback) = if cfg!(windows) {
        ("APPDATA", "AppData/Roaming")
    } else if cfg!(target_os = "macos") {
        ("XDG_CONFIG_HOME", "Library/Application Support")
    } else {
        ("XDG_CONFIG_HOME", ".config")
    };
    base_dir(env_var, fallback)
}

fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn image_cache_dir() -> PathBuf {
    let (env_var, fallback) = if cfg!(windows) {
        ("LOCALAPPDATA", "AppData/Local")
    } else if cfg!(target_os = "macos") {
        ("XDG_CACHE_HOME", "Library/Caches")
    } else {
        ("XDG_CACHE_HOME", ".cache")
    };
    base_dir(env_var, fallback).join("images")
}

pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(dir)
}

/// Writes through a fresh 0600 temporary file and a rename, so the contents are
/// never readable by other users and never half-written.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);

    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    create_private_dir(dir)?;
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".tmp-{}-{unique}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let result = (|| {
        // `create_new` refuses to follow a symlink planted at the path.
        let mut options = fs::OpenOptions::new();
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.write(true).create_new(true).open(&tmp)?;
        #[cfg(unix)]
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        // Windows can't rename a file that's still open.
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_private_and_replaced() {
        let dir = std::env::temp_dir().join(format!("jellyrust-test-{}", random_id()));
        let path = dir.join("config.json");
        write_private(&path, b"one").unwrap();
        write_private(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        #[cfg(unix)]
        {
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "temporary file left behind");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn random_ids_are_valid() {
        let id = random_id();
        assert_eq!(id.len(), 32);
        assert_ne!(id, random_id());
    }
}
