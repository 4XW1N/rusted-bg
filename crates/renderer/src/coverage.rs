//! Works out whether the desktop is in use, and which monitors are hidden behind windows.

use shared::{MonitorInfo, PausePolicy};
use std::collections::HashMap;

#[cfg_attr(windows, path = "coverage/windows.rs")]
#[cfg_attr(unix, path = "coverage/linux.rs")]
mod sys;
pub use sys::measure;

/// Left, top, right, bottom.
type Rect = (i32, i32, i32, i32);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cover {
    pub fullscreen: bool,
    pub maximized: bool,
    /// An app has the focus, on any monitor.
    pub app_in_use: bool,
}

pub type Coverage = HashMap<String, Cover>;

pub fn should_pause(policy: PausePolicy, monitor: &str, coverage: &Coverage) -> bool {
    let here = coverage.get(monitor).copied().unwrap_or_default();
    match policy {
        PausePolicy::Never => false,
        PausePolicy::AnyApp => here.app_in_use || here.fullscreen || here.maximized,
        PausePolicy::Fullscreen => here.fullscreen,
        PausePolicy::Maximized => here.fullscreen || here.maximized,
        PausePolicy::AnyFullscreen => coverage.values().any(|c| c.fullscreen),
    }
}

fn cover(m: &MonitorInfo, windows: &[(Rect, bool)]) -> Cover {
    let (right, bottom) = (m.x + m.width as i32, m.y + m.height as i32);
    let mut cover = Cover::default();
    for ((left, top, r, b), zoomed) in windows {
        cover.fullscreen |= *left <= m.x && *top <= m.y && *r >= right && *b >= bottom;
        let center = ((left + r) / 2, (top + b) / 2);
        cover.maximized |= *zoomed && (m.x..right).contains(&center.0) && (m.y..bottom).contains(&center.1);
    }
    cover
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: &str, x: i32) -> MonitorInfo {
        MonitorInfo { id: id.into(), name: id.into(), x, y: 0, width: 1920, height: 1080, primary: x == 0, dpi: 96 }
    }

    #[test]
    fn an_app_in_use_pauses_only_with_that_policy() {
        let used = Coverage::from([("a".to_string(), Cover { app_in_use: true, ..Cover::default() })]);
        assert!(should_pause(PausePolicy::AnyApp, "a", &used) && !should_pause(PausePolicy::Fullscreen, "a", &used));
        assert!(!should_pause(PausePolicy::AnyApp, "a", &Coverage::new()));
    }

    #[test]
    fn policies_follow_the_right_monitor() {
        let game = ((1920, 0, 3840, 1080), false);
        let editor = ((0, 0, 1920, 1032), true);
        let monitors = [monitor("a", 0), monitor("b", 1920)];
        let coverage: Coverage = monitors.iter().map(|m| (m.id.clone(), cover(m, &[game, editor]))).collect();
        let pause = |p, m| should_pause(p, m, &coverage);
        assert!(!pause(PausePolicy::Fullscreen, "a") && pause(PausePolicy::Fullscreen, "b"));
        assert!(pause(PausePolicy::Maximized, "a") && pause(PausePolicy::Maximized, "b"));
        assert!(pause(PausePolicy::AnyFullscreen, "a"));
        assert!(!pause(PausePolicy::Never, "b"));
    }
}
