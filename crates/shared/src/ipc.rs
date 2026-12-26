//! Protocol between the manager and the renderer: one JSON object per line over a
//! local named pipe (a Unix socket on Linux). The manager sends the complete desired state and the renderer
//! works out what changed, so a lost or repeated message can never leave them disagreeing.

use crate::{BatteryMode, Content, MonitorInfo, PausePolicy, ScaleMode, DEFAULT_FPS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest accepted message; anything larger is a protocol error.
pub const MAX_MESSAGE: usize = 1024 * 1024;

/// Pipe name, unique per Windows user.
#[cfg(windows)]
pub fn pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let user: String = user.chars().filter(|c| c.is_alphanumeric()).collect();
    format!(r"\\.\pipe\rusted-bg-renderer-{user}{}", crate::profile_suffix())
}

/// Socket path inside a folder only this user can enter.
#[cfg(unix)]
pub fn pipe_name() -> String {
    runtime_dir().join(format!("rusted-bg-renderer{}.sock", crate::profile_suffix())).to_string_lossy().into_owned()
}

/// A private folder next to the settings. macOS empties `/tmp` of files that were not used for days.
#[cfg(target_os = "macos")]
pub fn runtime_dir() -> std::path::PathBuf {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|h| h.is_absolute()) else {
        return "/nonexistent".into();
    };
    let dir = home.join("Library/Application Support/Rusted BG/run");
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir);
    match std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)) {
        Ok(()) => dir,
        Err(_) => "/nonexistent".into(),
    }
}

/// `$XDG_RUNTIME_DIR`, or a private folder in `/tmp` on systems without one.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn runtime_dir() -> std::path::PathBuf {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|d| d.is_absolute() && d.is_dir()) {
        return dir;
    }
    let user = std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0);
    let dir = std::path::PathBuf::from(format!("/tmp/rusted-bg-{user}"));
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    // Someone else could have created the folder first to listen in.
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() && m.uid() == user && m.mode() & 0o077 == 0 => dir,
        _ => std::path::PathBuf::from("/nonexistent"),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    pub wallpaper_id: String,
    pub name: String,
    pub content: Content,
    #[serde(default)]
    pub scale: ScaleMode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackSettings {
    pub fps_limit: u32,
    pub pause_policy: PausePolicy,
    /// Overrides of `pause_policy`, keyed by monitor id.
    pub monitor_policies: BTreeMap<String, PausePolicy>,
    pub battery: BatteryMode,
    pub low_power: bool,
    pub hardware_decoding: bool,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            fps_limit: DEFAULT_FPS,
            pause_policy: PausePolicy::default(),
            monitor_policies: BTreeMap::new(),
            battery: BatteryMode::default(),
            low_power: false,
            hardware_decoding: true,
        }
    }
}

impl PlaybackSettings {
    pub fn policy_for(&self, monitor: &str) -> PausePolicy {
        self.monitor_policies.get(monitor).copied().unwrap_or(self.pause_policy)
    }
}

/// Everything the renderer needs to know.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesiredState {
    /// Keyed by monitor id, or [`crate::ALL_MONITORS`].
    pub assignments: BTreeMap<String, Assignment>,
    pub playback: PlaybackSettings,
    pub paused: bool,
}

impl DesiredState {
    pub fn assignment_for(&self, monitor: &str) -> Option<&Assignment> {
        self.assignments.get(monitor).or_else(|| self.assignments.get(crate::ALL_MONITORS))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    GetStatus,
    SetState { state: DesiredState },
    SetPaused { paused: bool },
    Shutdown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "response", rename_all = "snake_case")]
pub enum Response {
    Status { status: Box<RendererStatus> },
    Ok,
    Error { message: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", content = "detail", rename_all = "snake_case")]
pub enum OutputState {
    #[default]
    Starting,
    Playing,
    /// A still image: drawn once, nothing to animate.
    Static,
    PausedByUser,
    PausedByApp,
    PausedOnBattery,
    PausedWhileLocked,
    Failed(String),
}

impl OutputState {
    pub fn label(&self) -> &str {
        match self {
            Self::Starting => "Starting",
            Self::Playing => "Playing",
            Self::Static => "Still image",
            Self::PausedByUser => "Paused",
            Self::PausedByApp => "Paused for app",
            Self::PausedOnBattery => "Paused on battery",
            Self::PausedWhileLocked => "Paused while locked",
            Self::Failed(message) => message,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OutputStatus {
    pub monitor_id: String,
    pub wallpaper_id: String,
    pub name: String,
    pub state: OutputState,
    pub fps: f32,
    pub frame_ms_avg: f32,
    pub frame_ms_p95: f32,
    pub frames: u64,
    pub dropped: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RendererStatus {
    pub version: String,
    pub pid: u32,
    pub uptime_seconds: f64,
    /// Process start to the first frame on screen.
    pub startup_ms: Option<f32>,
    pub cpu_percent: f32,
    pub gpu_percent: Option<f32>,
    pub ram_mb: f32,
    pub paused: bool,
    pub on_battery: bool,
    /// How the renderer is attached to the desktop, or why it is not.
    pub desktop_host: String,
    pub attached: bool,
    pub monitors: Vec<MonitorInfo>,
    pub outputs: Vec<OutputStatus>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_assignment_falls_back_to_all() {
        let make = |id: &str| Assignment {
            wallpaper_id: id.into(),
            name: id.into(),
            content: Content::Image { path: "a.png".into() },
            scale: ScaleMode::Fill,
        };
        let mut state = DesiredState::default();
        assert!(state.assignment_for("m1").is_none());
        state.assignments.insert("*".into(), make("all"));
        state.assignments.insert("m2".into(), make("two"));
        assert_eq!(state.assignment_for("m1").unwrap().wallpaper_id, "all");
        assert_eq!(state.assignment_for("m2").unwrap().wallpaper_id, "two");
    }

    #[test]
    fn messages_round_trip_on_one_line() {
        let request = Request::SetState { state: DesiredState::default() };
        let line = serde_json::to_string(&request).unwrap();
        assert!(!line.contains('\n'));
        assert!(matches!(serde_json::from_str(&line).unwrap(), Request::SetState { .. }));
        let failed = OutputState::Failed("no codec".into());
        let text = serde_json::to_string(&failed).unwrap();
        assert_eq!(serde_json::from_str::<OutputState>(&text).unwrap(), failed);
    }
}
