//! Local persistence: settings, the wallpaper library and the last applied session.

mod files;
mod library;
mod settings;

pub use files::{dir_size, sniff_media, MediaType};
pub use library::{copy_into, new_id, now, ImportMode, Library, LibraryEntry, RemoveOutcome, Source};
pub use settings::{Settings, RepoError, RepoRef, UI_SCALE_RANGE};

use anyhow::{Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use shared::ipc::Assignment;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Where everything lives. The demo mode and the tests use an isolated root.
#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    /// `~/.config/rusted-bg` for settings, `~/.local/share/rusted-bg` for media and caches.
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn system() -> Result<Self> {
        let folder = |name: &str, fallback: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(fallback)))
                .context("$HOME is not set")
        };
        Self {
            config: folder("XDG_CONFIG_HOME", ".config")?.join("rusted-bg"),
            data: folder("XDG_DATA_HOME", ".local/share")?.join("rusted-bg"),
        }
        .prepared()
    }

    /// Everything in `~/Library/Application Support/Rusted BG`.
    #[cfg(target_os = "macos")]
    pub fn system() -> Result<Self> {
        let home = std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()).context("$HOME is not set")?;
        let root = home.join("Library/Application Support/Rusted BG");
        Self { config: root.join("config"), data: root.join("data") }.prepared()
    }

    /// `%APPDATA%\RustedBG` for settings, `%LOCALAPPDATA%\RustedBG` for media and caches.
    #[cfg(windows)]
    pub fn system() -> Result<Self> {
        let var = |name: &str| {
            std::env::var_os(name).map(PathBuf::from).with_context(|| format!("%{name}% is not set"))
        };
        Self { config: var("APPDATA")?.join("RustedBG"), data: var("LOCALAPPDATA")?.join("RustedBG") }
            .prepared()
    }

    pub fn isolated(root: &Path) -> Result<Self> {
        Self { config: root.join("config"), data: root.join("data") }.prepared()
    }

    fn prepared(self) -> Result<Self> {
        for dir in [&self.config, &self.thumbs(), &self.catalog_cache(), &self.downloads(), &self.default_media()] {
            fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        Ok(self)
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }
    pub fn library_file(&self) -> PathBuf {
        self.config.join("library.json")
    }
    pub fn session_file(&self) -> PathBuf {
        self.config.join("session.json")
    }
    pub fn cache(&self) -> PathBuf {
        self.data.join("cache")
    }
    pub fn thumbs(&self) -> PathBuf {
        self.cache().join("thumbnails")
    }
    pub fn catalog_cache(&self) -> PathBuf {
        self.cache().join("catalog")
    }
    pub fn downloads(&self) -> PathBuf {
        self.data.join("downloads")
    }
    pub fn default_media(&self) -> PathBuf {
        self.data.join("wallpapers")
    }
}

/// The wallpapers that were on the desktop, restored at the next start.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Session {
    pub assignments: BTreeMap<String, Assignment>,
    pub paused: bool,
}

impl Session {
    pub fn load(paths: &Paths) -> Self {
        load_json(&paths.session_file()).unwrap_or_default()
    }
    pub fn save(&self, paths: &Paths) -> Result<()> {
        save_json(&paths.session_file(), self)
    }
}

/// Reads a JSON file. A damaged file is moved aside rather than overwritten, so
/// nothing the user had is lost silently.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(value) => Some(value),
        Err(error) => {
            let backup = path.with_extension("json.damaged");
            log::error!("{} is damaged ({error}); keeping it as {}", path.display(), backup.display());
            let _ = fs::rename(path, backup);
            None
        }
    }
}

/// Writes through a temporary file, so a crash cannot leave half a file behind.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let temp = path.with_extension("json.tmp");
    let write = || -> std::io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(&serde_json::to_vec_pretty(value)?)?;
        file.sync_all()?;
        fs::rename(&temp, path)
    };
    write().with_context(|| format!("cannot save {}", path.display()))
}
