//! Finds the window that hosts wallpapers behind the desktop icons.
//!
//! Windows has no public API for this. Explorer creates a `WorkerW` window behind the icons
//! when its `Progman` window receives message 0x052C, which it does itself for the
//! "fade between wallpapers" effect. Two layouts exist:
//!
//! * classic: the icons live in one top-level `WorkerW` and a second, empty one sits behind it;
//! * raised (Windows 11 24H2 and later): the icons and the wallpaper `WorkerW` are both
//!   children of `Progman`, and our windows go between them.

use platform::wide;
use shared::MonitorInfo;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Host {
    pub parent: HWND,
    /// The icon view our windows must stay below; only needed in the raised layout.
    icons: Option<HWND>,
}

impl Host {
    pub fn describe(&self) -> &'static str {
        if self.icons.is_some() { "Behind the desktop icons (raised desktop)" } else { "Behind the desktop icons" }
    }

    pub fn alive(&self) -> bool {
        // SAFETY: IsWindow accepts any handle value.
        unsafe { IsWindow(Some(self.parent)).as_bool() && self.icons.is_none_or(|i| IsWindow(Some(i)).as_bool()) }
    }

    pub fn find() -> Result<Self, &'static str> {
        // SAFETY: only window queries and a message with a time-out; every handle is checked.
        unsafe {
            let progman = FindWindowW(w!("Progman"), None).map_err(|_| "Windows Explorer is not running")?;
            for (wparam, lparam) in [(0xD, 0), (0xD, 1)] {
                let mut answer = 0;
                SendMessageTimeoutW(progman, 0x052C, WPARAM(wparam), LPARAM(lparam), SMTO_ABORTIFHUNG, 1000, Some(&mut answer));
            }
            if let Ok(icons) = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None) {
                let raised = GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0
                    || FindWindowExW(Some(progman), None, w!("WorkerW"), None).is_ok();
                if raised {
                    return Ok(Self { parent: progman, icons: Some(icons) });
                }
            }
            let mut worker = HWND::default();
            let _ = EnumWindows(Some(find_worker), LPARAM(&mut worker as *mut _ as isize));
            if worker.is_invalid() {
                return Err("The desktop is not ready yet");
            }
            Ok(Self { parent: worker, icons: None })
        }
    }

    /// Creates a hidden window covering `monitor`. It is shown once it has something to show.
    pub fn create_window(&self, monitor: &MonitorInfo) -> windows::core::Result<HWND> {
        let (x, y) = self.position(monitor);
        // SAFETY: the class is registered at start-up and the parent was checked by the caller.
        unsafe {
            let ex = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOPARENTNOTIFY;
            let hwnd = CreateWindowExW(
                ex, CLASS, w!("Rusted BG wallpaper"), WS_CHILD | WS_CLIPSIBLINGS,
                x, y, monitor.width as i32, monitor.height as i32,
                Some(self.parent), None, None, None,
            )?;
            // A layered window stays invisible until its opacity has been set.
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            self.restack(hwnd);
            Ok(hwnd)
        }
    }

    fn position(&self, monitor: &MonitorInfo) -> (i32, i32) {
        let mut point = [POINT { x: monitor.x, y: monitor.y }];
        // SAFETY: a live parent and one valid point.
        unsafe { MapWindowPoints(None, Some(self.parent), &mut point) };
        (point[0].x, point[0].y)
    }

    fn restack(&self, hwnd: HWND) {
        if let Some(icons) = self.icons {
            // SAFETY: plain call on live handles; failure only means the order is retried later.
            let _ = unsafe { SetWindowPos(hwnd, Some(icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
    }

    /// Explorer may put its own wallpaper window above ours; put ours back when that happens.
    pub fn keep_order(&self, ours: &[HWND]) {
        let Some(icons) = self.icons else { return };
        let mut left = ours.len();
        // SAFETY: walks sibling handles; a stale handle just ends the walk.
        let mut next = unsafe { GetWindow(icons, GW_HWNDNEXT) };
        while let (Ok(hwnd), true) = (next, left > 0) {
            if ours.contains(&hwnd) {
                left -= 1;
            } else if class_of(hwnd) == "WorkerW" {
                break;
            }
            next = unsafe { GetWindow(hwnd, GW_HWNDNEXT) };
        }
        if left > 0 {
            log::info!("restoring the window order behind the icons");
            ours.iter().for_each(|h| self.restack(*h));
        }
    }
}

pub const CLASS: PCWSTR = w!("RustedBgWallpaper");

pub fn class_of(hwnd: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: the buffer length is passed implicitly by the slice.
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

unsafe extern "system" fn find_worker(hwnd: HWND, out: LPARAM) -> BOOL {
    // SAFETY: `out` points to the HWND in `Host::find`, alive for the whole enumeration.
    unsafe {
        if FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None).is_ok() {
            if let Ok(worker) = FindWindowExW(None, Some(hwnd), w!("WorkerW"), None) {
                *(out.0 as *mut HWND) = worker;
                return false.into();
            }
        }
    }
    true.into()
}

/// Makes Explorer paint the normal Windows wallpaper again after ours is gone.
pub fn repaint() {
    let mut path = [0u16; 260];
    // SAFETY: the buffer is as long as announced, and the same path is written back unchanged.
    unsafe {
        if SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr().cast()), Default::default()).is_ok() {
            let current = wide(platform::from_wide(&path));
            let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(current.as_ptr() as *mut _), Default::default());
        }
    }
}
