//! Custom title bar with native behaviour.
//!
//! The window keeps its standard frame styles, so Windows still provides the shadow, rounded
//! corners, animations, snapping and the system menu. Only the caption area is taken over,
//! and hit testing tells Windows which parts of our title bar act like the native one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Areas of the title bar in physical client pixels.
#[derive(Clone, Copy, Default)]
pub struct Regions {
    pub height: i32,
    /// Everything right of this is caption buttons.
    pub buttons_left: i32,
    pub maximize: (i32, i32),
}

static REGIONS: Mutex<Regions> = Mutex::new(Regions { height: 0, buttons_left: 0, maximize: (0, 0) });
static MAXIMIZE_HOVERED: AtomicBool = AtomicBool::new(false);
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

pub fn set_regions(regions: Regions) {
    *REGIONS.lock().unwrap() = regions;
}

pub fn maximize_hovered() -> bool {
    MAXIMIZE_HOVERED.load(Ordering::Relaxed)
}

fn hover_maximize(on: bool) {
    if MAXIMIZE_HOVERED.swap(on, Ordering::Relaxed) != on {
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
    }
}

/// `size` is the wanted client size in points.
pub fn install(hwnd: isize, ctx: &egui::Context, size: (f32, f32)) {
    let _ = CONTEXT.set(ctx.clone());
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: called on the thread that owns `hwnd`, which the window procedure also runs on.
    unsafe {
        if !SetWindowSubclass(hwnd, Some(proc), 1, 0).as_bool() {
            log::warn!("cannot customise the title bar");
            return;
        }
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let mut frame = RECT::default();
        let _ = AdjustWindowRectExForDpi(&mut frame, WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32), false, WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32), GetDpiForWindow(hwnd));
        let mut work = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut _ as *mut _), Default::default());
        let (work_width, work_height) = (work.right - work.left, work.bottom - work.top);
        let width = ((size.0 * scale) as i32 + frame.right - frame.left).min(work_width);
        let height = ((size.1 * scale) as i32 + frame.bottom).min(work_height);
        let (x, y) = (work.left + (work_width - width) / 2, work.top + (work_height - height) / 2);
        let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

fn resizable(hwnd: HWND) -> bool {
    // SAFETY: style query on a live window.
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 }
}

unsafe fn frame_thickness(hwnd: HWND) -> i32 {
    // SAFETY: metric queries on a live window.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

unsafe extern "system" fn proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    // SAFETY: standard subclass procedure; `lparam` is only read for messages that define it.
    unsafe {
        match message {
            WM_NCCALCSIZE if wparam.0 != 0 => {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                let top = params.rgrc[0].top;
                let result = DefWindowProcW(hwnd, message, wparam, lparam);
                // A maximized window extends past the screen by its frame.
                params.rgrc[0].top = top + if IsZoomed(hwnd).as_bool() { frame_thickness(hwnd) } else { 0 };
                return result;
            }
            WM_NCHITTEST => {
                let native = DefWindowProcW(hwnd, message, wparam, lparam);
                if native.0 != HTCLIENT as isize && native.0 != HTCAPTION as isize {
                    return native;
                }
                let mut point = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut point);
                if point.y < frame_thickness(hwnd) / 2 + 1 && !IsZoomed(hwnd).as_bool() && resizable(hwnd) {
                    return LRESULT(HTTOP as isize);
                }
                let r = *REGIONS.lock().unwrap();
                let hit = if point.y >= r.height {
                    HTCLIENT
                } else if (r.maximize.0..r.maximize.1).contains(&point.x) {
                    HTMAXBUTTON // Shows the snap layouts of Windows 11.
                } else if point.x >= r.buttons_left {
                    HTCLIENT
                } else {
                    HTCAPTION
                };
                return LRESULT(hit as isize);
            }
            // Double-clicking the title bar must not maximize a window of fixed size.
            WM_SYSCOMMAND if wparam.0 as u32 & 0xFFF0 == SC_MAXIMIZE && !resizable(hwnd) => return LRESULT(0),
            WM_NCMOUSEMOVE => {
                hover_maximize(wparam.0 as u32 == HTMAXBUTTON);
                let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut track);
            }
            WM_NCMOUSELEAVE | WM_MOUSEMOVE => hover_maximize(false),
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wparam.0 as u32 == HTMAXBUTTON => return LRESULT(0),
            WM_NCLBUTTONUP if wparam.0 as u32 == HTMAXBUTTON => {
                hover_maximize(false);
                let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                return LRESULT(0);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}
