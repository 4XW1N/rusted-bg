use super::*;
use platform::desktop::AppWindow;

pub fn measure(monitors: &[MonitorInfo], windows: &[AppWindow]) -> Coverage {
    let app_in_use = windows.iter().any(|w| w.focused);
    let placed: Vec<(Rect, bool)> = windows.iter().filter_map(|w| Some((w.rect?, w.maximized))).collect();
    monitors
        .iter()
        .map(|m| {
            let mut cover = cover(m, &placed);
            // Wayland tells the monitor but not the position.
            for window in windows.iter().filter(|w| w.monitors.contains(&m.id)) {
                cover.fullscreen |= window.fullscreen;
                cover.maximized |= window.maximized;
            }
            (m.id.clone(), Cover { app_in_use, ..cover })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_without_a_position_cover_their_monitor() {
        let monitor = |id: &str, x| MonitorInfo { id: id.into(), name: id.into(), x, y: 0, width: 1920, height: 1080, primary: x == 0, dpi: 96 };
        let game = AppWindow { monitors: vec!["b".into()], fullscreen: true, focused: true, ..Default::default() };
        let coverage = measure(&[monitor("a", 0), monitor("b", 1920)], &[game]);
        assert!(!coverage["a"].fullscreen && coverage["b"].fullscreen);
        assert!(coverage["a"].app_in_use && !coverage["b"].maximized);
    }
}
