//! Types shared by the manager, the renderer and the storage layer.
//!
//! Nothing here touches the operating system: these are plain, serialisable values.

pub mod ipc;
pub mod shaders;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use shaders::{ProcParams, ShaderId, ShaderSpec};

/// `RUSTED_BG_PROFILE` keeps a test copy apart from the installed app: it is added to the
/// name of everything that is shared between processes or registered with Windows.
pub fn profile_suffix() -> String {
    let name = std::env::var("RUSTED_BG_PROFILE").unwrap_or_default();
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if name.is_empty() { name } else { format!("-{name}") }
}

pub const APP_NAME: &str = "Rusted BG";
/// Name of the window and of the menu entry on Linux.
pub const APP_ID: &str = "rusted-bg";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Assignment key that applies to every monitor without an assignment of its own.
pub const ALL_MONITORS: &str = "*";

pub const FPS_CHOICES: [u32; 3] = [24, 30, 60];
pub const DEFAULT_FPS: u32 = 30;

/// What a wallpaper is made of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    Video { path: PathBuf },
    Image { path: PathBuf },
    Procedural { shader: ShaderId, params: ProcParams },
}

impl Content {
    pub fn kind_label(&self) -> &'static str {
        match self {
            Content::Video { .. } => "Video",
            Content::Image { .. } => "Image",
            Content::Procedural { .. } => "Live shader",
        }
    }

    pub fn path(&self) -> Option<&PathBuf> {
        match self {
            Content::Video { path } | Content::Image { path } => Some(path),
            Content::Procedural { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaleMode {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
}

impl ScaleMode {
    pub const ALL: [ScaleMode; 4] = [Self::Fill, Self::Fit, Self::Stretch, Self::Center];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fill => "Fill",
            Self::Fit => "Fit",
            Self::Stretch => "Stretch",
            Self::Center => "Center",
        }
    }

    /// Maps a source of `src` pixels onto a target of `dst` pixels.
    pub fn layout(self, src: (f32, f32), dst: (f32, f32)) -> Placement {
        let (sw, sh) = (src.0.max(1.0), src.1.max(1.0));
        let (dw, dh) = (dst.0.max(1.0), dst.1.max(1.0));
        let scale = match self {
            Self::Stretch => return Placement::FULL,
            Self::Fill => (dw / sw).max(dh / sh),
            Self::Fit => (dw / sw).min(dh / sh),
            Self::Center => 1.0,
        };
        // Size of the scaled source relative to the target, per axis.
        let axis = |s: f32, d: f32| {
            let ratio = s * scale / d;
            if ratio >= 1.0 {
                let visible = 1.0 / ratio;
                ([0.5 - visible / 2.0, 0.5 + visible / 2.0], [0.0, 1.0])
            } else {
                ([0.0, 1.0], [0.5 - ratio / 2.0, 0.5 + ratio / 2.0])
            }
        };
        let (sx, dx) = axis(sw, dw);
        let (sy, dy) = axis(sh, dh);
        Placement { src: [sx[0], sy[0], sx[1], sy[1]], dst: [dx[0], dy[0], dx[1], dy[1]] }
    }
}

/// Normalised `[left, top, right, bottom]` rectangles in source and target space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub src: [f32; 4],
    pub dst: [f32; 4],
}

impl Placement {
    pub const FULL: Placement = Placement { src: [0.0, 0.0, 1.0, 1.0], dst: [0.0, 0.0, 1.0, 1.0] };
}

/// When a monitor's wallpaper should pause because of what covers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PausePolicy {
    Never,
    /// Plays only while the desktop itself is in use.
    #[default]
    AnyApp,
    Fullscreen,
    Maximized,
    AnyFullscreen,
}

impl PausePolicy {
    pub const ALL: [PausePolicy; 5] =
        [Self::AnyApp, Self::Fullscreen, Self::Maximized, Self::AnyFullscreen, Self::Never];

    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Never pause",
            Self::AnyApp => "Whenever an app is in use",
            Self::Fullscreen => "Fullscreen app on this monitor",
            Self::Maximized => "Fullscreen or maximized app",
            Self::AnyFullscreen => "Fullscreen app on any monitor",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatteryMode {
    Normal,
    #[default]
    Reduce,
    Pause,
}

impl BatteryMode {
    pub const ALL: [BatteryMode; 3] = [Self::Normal, Self::Reduce, Self::Pause];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "No change",
            Self::Reduce => "Reduce quality",
            Self::Pause => "Pause",
        }
    }
}

/// A connected display.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonitorInfo {
    /// Stable device path or connector name, or the closest thing the system offers.
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    pub dpi: u32,
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 || value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 4], b: [f32; 4]) {
        for i in 0..4 {
            assert!((a[i] - b[i]).abs() < 1e-4, "{a:?} != {b:?}");
        }
    }

    #[test]
    fn fill_crops_the_long_axis() {
        // 4:3 source on a 16:9 screen: full width, cropped top and bottom.
        let p = ScaleMode::Fill.layout((1024.0, 768.0), (1920.0, 1080.0));
        close(p.dst, [0.0, 0.0, 1.0, 1.0]);
        close(p.src, [0.0, 0.125, 1.0, 0.875]);
    }

    #[test]
    fn fit_letterboxes() {
        let p = ScaleMode::Fit.layout((1000.0, 1000.0), (2000.0, 1000.0));
        close(p.src, [0.0, 0.0, 1.0, 1.0]);
        close(p.dst, [0.25, 0.0, 0.75, 1.0]);
    }

    #[test]
    fn center_keeps_pixels_one_to_one() {
        let small = ScaleMode::Center.layout((960.0, 540.0), (1920.0, 1080.0));
        close(small.dst, [0.25, 0.25, 0.75, 0.75]);
        let large = ScaleMode::Center.layout((3840.0, 2160.0), (1920.0, 1080.0));
        close(large.src, [0.25, 0.25, 0.75, 0.75]);
    }

    #[test]
    fn stretch_is_identity() {
        assert_eq!(ScaleMode::Stretch.layout((10.0, 99.0), (5.0, 5.0)), Placement::FULL);
    }

    #[test]
    fn human_readable_units() {
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(12_000_000), "12.0 MB");
        assert_eq!(format_duration(30.4), "0:30");
        assert_eq!(format_duration(3725.0), "1:02:05");
    }
}
