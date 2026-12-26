use super::*;
use crate::desktop::class_of;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn measure(monitors: &[MonitorInfo]) -> Coverage {
    let mut windows: Vec<(Rect, bool)> = Vec::new();
    // SAFETY: the callback runs only during this call and only touches `windows`.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut windows as *mut _ as isize)) };
    let app_in_use = app_in_use();
    monitors.iter().map(|m| (m.id.clone(), Cover { app_in_use, ..cover(m, &windows) })).collect()
}

const SHELL: [&str; 6] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "XamlExplorerHostIslandWindow", "ForegroundStaging"];

/// Whether the focused window is an app, rather than the desktop, the taskbar, Start or a menu.
fn app_in_use() -> bool {
    // SAFETY: these calls only query window handles, which may be null or stale.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        let mut title = [0u16; 64];
        let length = GetWindowTextW(hwnd, &mut title).max(0) as usize;
        is_app(&class_of(hwnd), &String::from_utf16_lossy(&title[..length]), GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32)
    }
}

fn is_app(class: &str, title: &str, ex_style: u32) -> bool {
    // Start and Search are CoreWindows; Store apps sit in an ApplicationFrameWindow instead.
    let shell = SHELL.contains(&class) || matches!(class, "#32768" | "Windows.UI.Core.CoreWindow");
    // Rusted BG's own window uses its title as class: people watch the desktop while choosing.
    let ours = class == "Rusted BG" || (class == "Window Class" && title == "Rusted BG");
    !shell && !ours && !is_overlay(ex_style)
}

/// Driver overlays, docks and desktop shells span the screen but are not apps hiding it.
fn is_overlay(ex_style: u32) -> bool {
    ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) != 0
}

unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
    // SAFETY: `out` is the vector from `measure`; the other calls only query a window handle.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return true.into();
        }
        if is_overlay(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32) {
            return true.into();
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        if cloaked != 0 {
            return true.into();
        }
        let mut rect = RECT::default();
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut rect as *mut _ as *mut _, size_of::<RECT>() as u32).is_err() {
            return true.into();
        }
        // The class name is only needed for the few windows large enough to matter.
        if rect.right - rect.left >= 600 && !SHELL.contains(&class_of(hwnd).as_str()) {
            (*(out.0 as *mut Vec<(Rect, bool)>)).push(((rect.left, rect.top, rect.right, rect.bottom), IsZoomed(hwnd).as_bool()));
        }
    }
    true.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_shells_are_not_fullscreen_apps() {
        assert!(is_overlay(0x80080), "layered tool window of a desktop shell");
        assert!(!is_overlay(WS_EX_APPWINDOW.0 | WS_EX_TOPMOST.0), "a borderless game");
    }

    #[test]
    fn only_real_apps_count() {
        assert!(is_app("Chrome_WidgetWin_1", "Page", WS_EX_WINDOWEDGE.0));
        assert!(is_app("ApplicationFrameWindow", "Photos", 0));
        for class in ["Progman", "WorkerW", "Shell_TrayWnd", "#32768", "Windows.UI.Core.CoreWindow"] {
            assert!(!is_app(class, "", 0), "{class}");
        }
        assert!(!is_app("Window Class", "Rusted BG", 0) && is_app("Window Class", "Another app", 0));
        assert!(!is_app("Dock", "Dock", WS_EX_TOOLWINDOW.0));
    }
}
