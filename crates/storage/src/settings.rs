use crate::{load_json, save_json, ImportMode, Paths};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use shared::ipc::PlaybackSettings;
use shared::{ScaleMode, ALL_MONITORS, DEFAULT_FPS, FPS_CHOICES};
use std::path::PathBuf;

/// The catalog that Discover shows until another repository is chosen.
pub const DEFAULT_REPO: &str = "https://github.com/4XW1N/rusted-bg";
pub const UI_SCALE_RANGE: std::ops::RangeInclusive<f32> = 0.8..=1.6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub playback: PlaybackSettings,
    pub scale_mode: ScaleMode,
    /// Monitor that Apply targets, or [`ALL_MONITORS`].
    pub target_monitor: String,
    pub start_with_windows: bool,
    pub restore_wallpaper: bool,

    pub import_mode: ImportMode,
    /// `None` uses the default folder.
    pub media_folder: Option<PathBuf>,
    pub thumbnail_memory_mb: u32,

    pub repo_url: String,
    pub repo_branch: String,
    pub catalog_path: String,

    pub hover_previews: bool,
    pub reduced_motion: bool,
    pub ui_scale: f32,
    pub sidebar_collapsed: bool,
    /// Asks GitHub once a day whether there is a newer version.
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            playback: PlaybackSettings::default(),
            scale_mode: ScaleMode::Fill,
            target_monitor: ALL_MONITORS.into(),
            start_with_windows: false,
            restore_wallpaper: true,
            import_mode: ImportMode::Copy,
            media_folder: None,
            thumbnail_memory_mb: 64,
            repo_url: DEFAULT_REPO.into(),
            repo_branch: "main".into(),
            catalog_path: "catalog.json".into(),
            hover_previews: true,
            reduced_motion: false,
            ui_scale: 1.0,
            sidebar_collapsed: false,
            check_updates: true,
        }
    }
}

impl Settings {
    pub fn load(paths: &Paths) -> Self {
        load_json::<Settings>(&paths.settings_file()).unwrap_or_default().sanitized()
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        save_json(&paths.settings_file(), self)
    }

    /// Replaces out-of-range values, for example from a hand-edited file, with safe ones.
    pub fn sanitized(mut self) -> Self {
        if !FPS_CHOICES.contains(&self.playback.fps_limit) {
            self.playback.fps_limit = DEFAULT_FPS;
        }
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(*UI_SCALE_RANGE.start(), *UI_SCALE_RANGE.end())
        } else {
            1.0
        };
        self.thumbnail_memory_mb = self.thumbnail_memory_mb.clamp(16, 512);
        if self.target_monitor.is_empty() {
            self.target_monitor = ALL_MONITORS.into();
        }
        for (value, default) in
            [(&mut self.repo_branch, "main"), (&mut self.catalog_path, "catalog.json")]
        {
            *value = value.trim().trim_matches('/').to_owned();
            if value.is_empty() {
                *value = default.into();
            }
        }
        self.repo_url = self.repo_url.trim().to_owned();
        self.media_folder = self.media_folder.filter(|p| p.is_absolute());
        self
    }

    pub fn media_dir(&self, paths: &Paths) -> PathBuf {
        self.media_folder.clone().unwrap_or_else(|| paths.default_media())
    }

    /// The configured catalog repository, or `None` when the address was cleared.
    pub fn repo(&self) -> Result<Option<RepoRef>, RepoError> {
        if self.repo_url.is_empty() {
            return Ok(None);
        }
        RepoRef::parse(&self.repo_url, &self.repo_branch, &self.catalog_path).map(Some)
    }
}

/// A public GitHub repository holding a catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoRef {
    pub owner: String,
    pub name: String,
    pub branch: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoError(pub &'static str);

impl std::fmt::Display for RepoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl RepoRef {
    pub fn parse(url: &str, branch: &str, path: &str) -> Result<Self, RepoError> {
        const FORMAT: RepoError =
            RepoError("Use a GitHub address such as https://github.com/owner/repository");
        let url = url.trim();
        if url.contains('@') {
            return Err(RepoError("Remove the credentials: only public repositories are supported"));
        }
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or(url);
        let rest = rest.strip_prefix("www.").unwrap_or(rest);
        let rest = rest.strip_prefix("github.com/").ok_or(FORMAT)?;
        let mut parts = rest.trim_end_matches('/').split('/');
        let owner = parts.next().unwrap_or_default();
        let name = parts.next().unwrap_or_default();
        let name = name.strip_suffix(".git").unwrap_or(name);
        let valid = |s: &str| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        };
        if parts.next().is_some() || !valid(owner) || !valid(name) {
            return Err(FORMAT);
        }
        let clean = |s: &str| {
            let segments_ok = s.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
            segments_ok && !s.contains(['\\', '?', '#', '%', ' '])
        };
        if !clean(branch) {
            return Err(RepoError("The branch name is not valid"));
        }
        if !clean(path) || !path.ends_with(".json") {
            return Err(RepoError("The catalog path must point to a .json file"));
        }
        Ok(Self { owner: owner.into(), name: name.into(), branch: branch.into(), path: path.into() })
    }

    pub fn catalog_url(&self) -> String {
        format!(
            "https://raw.githubusercontent.com/{}/{}/{}/{}",
            self.owner, self.name, self.branch, self.path
        )
    }

    pub fn release_base(&self) -> String {
        format!("https://github.com/{}/{}/releases/download/", self.owner, self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_safe() {
        let s = Settings::default();
        assert_eq!(s.playback.fps_limit, 30);
        let catalog = s.repo().unwrap().unwrap().catalog_url();
        assert_eq!(catalog, "https://raw.githubusercontent.com/4XW1N/rusted-bg/main/catalog.json");
        assert_eq!(Settings { repo_url: String::new(), ..Default::default() }.repo(), Ok(None));
        assert!(!s.start_with_windows);
        assert_eq!(s.clone().sanitized(), s);
    }

    #[test]
    fn persists_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::isolated(dir.path()).unwrap();
        let mut s = Settings { ui_scale: 1.2, ..Default::default() };
        s.playback.fps_limit = 60;
        s.playback.monitor_policies.insert("m".into(), shared::PausePolicy::Never);
        s.save(&paths).unwrap();
        assert_eq!(Settings::load(&paths), s);
    }

    #[test]
    fn old_files_gain_new_fields_and_bad_values_are_repaired() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::isolated(dir.path()).unwrap();
        std::fs::write(
            paths.settings_file(),
            r#"{"ui_scale": 50, "repo_branch": " ", "playback": {"fps_limit": 999}, "unknown": 1,
                "media_folder": "relative\\folder"}"#,
        )
        .unwrap();
        let s = Settings::load(&paths);
        assert_eq!(s.ui_scale, 1.6);
        assert_eq!(s.playback.fps_limit, 30);
        assert_eq!(s.repo_branch, "main");
        assert_eq!(s.media_folder, None);
    }

    #[test]
    fn damaged_file_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::isolated(dir.path()).unwrap();
        std::fs::write(paths.settings_file(), "{ not json").unwrap();
        assert_eq!(Settings::load(&paths), Settings::default());
        assert!(paths.config.join("settings.json.damaged").exists());
    }

    #[test]
    fn repository_addresses() {
        let r = RepoRef::parse("https://github.com/me/rusted-bg.git", "main", "catalog.json").unwrap();
        assert_eq!(r.catalog_url(), "https://raw.githubusercontent.com/me/rusted-bg/main/catalog.json");
        assert!(RepoRef::parse("github.com/me/x/", "feature/a", "dir/c.json").is_ok());
        for bad in ["https://gitlab.com/a/b", "https://github.com/a", "https://tok@github.com/a/b",
                    "https://github.com/a/b/tree/main", "https://github.com.evil.com/a/b", ""] {
            assert!(RepoRef::parse(bad, "main", "catalog.json").is_err(), "{bad}");
        }
        assert!(RepoRef::parse("https://github.com/a/b", "../x", "catalog.json").is_err());
        assert!(RepoRef::parse("https://github.com/a/b", "main", "catalog.txt").is_err());
    }
}
