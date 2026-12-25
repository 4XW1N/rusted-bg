//! The window thread: owns every window and watches the desktop, the monitors and the power
//! state. Child windows of Explorer share its input queue, so nothing here may block;
//! all drawing happens on the render thread.

use crate::coverage::{self, Coverage};
use crate::desktop::{self, Host};
use crate::ipc::{self, Order, Shared};
use crate::render::{self, Command, Target};
use anyhow::{Context, Result};
use shared::ipc::{Assignment, DesiredState};
use shared::{Content, MonitorInfo};
use std::cell::RefCell;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const SYNC: u32 = WM_APP + 1;
/// Sent by the render thread when it no longer uses a window.
pub const RELEASE: u32 = WM_APP + 2;
/// Sent by the render thread when it has shut down.
pub const FINISHED: u32 = WM_APP + 3;

const WATCH_TIMER: usize = 1;
const SETTLE_TIMER: usize = 2;
const QUIT_TIMER: usize = 3;

struct Pane {
    monitor: MonitorInfo,
    hwnd: HWND,
    assignment: Assignment,
}

struct State {
    shared: Arc<Shared>,
    render: Sender<Command>,
    host: Option<Host>,
    panes: Vec<Pane>,
    /// Windows waiting for the render thread to let go of them.
    retired: Vec<HWND>,
    monitors: Vec<MonitorInfo>,
    coverage: Coverage,
    battery: bool,
    locked: bool,
    display_off: bool,
    taskbar_created: u32,
    quitting: bool,
}

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

pub fn run(desired: DesiredState, start: Instant) -> Result<()> {
    // SAFETY: window set-up with valid, 'static class names and procedures.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?.into();
        for (name, proc) in [
            (desktop::CLASS, wallpaper_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT),
            (w!("RustedBgControl"), control_proc),
        ] {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: name, ..Default::default() };
            if RegisterClassW(&class) == 0 {
                return Err(windows::core::Error::from_thread()).context("cannot register a window class");
            }
        }
        // A hidden top-level window: message-only windows do not receive broadcasts.
        let control = CreateWindowExW(
            WS_EX_TOOLWINDOW, w!("RustedBgControl"), w!("Rusted BG renderer"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None,
        )?;
        let shared = Arc::new(Shared { desired: desired.into(), status: Default::default() });
        let handle = control.0 as isize;
        let render = render::spawn(shared.clone(), handle, start);
        STATE.set(Some(State {
            shared: shared.clone(),
            render,
            host: None,
            panes: Vec::new(),
            retired: Vec::new(),
            monitors: Vec::new(),
            coverage: Coverage::new(),
            battery: false,
            locked: false,
            display_off: false,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            quitting: false,
        }));
        ipc::spawn(shared, Arc::new(move |order| {
            let message = match order {
                Order::Sync => SYNC,
                Order::Quit => WM_CLOSE,
            };
            let _ = PostMessageW(Some(HWND(handle as *mut _)), message, WPARAM(0), LPARAM(0));
        }));
        let _ = WTSRegisterSessionNotification(control, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterPowerSettingNotification(HANDLE(control.0), &windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        SetTimer(Some(control), WATCH_TIMER, 500, None);
        with(|s| {
            s.watch();
            s.sync();
        });

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Runs `f` on the state unless a nested message arrives while it is already in use.
fn with(f: impl FnOnce(&mut State)) {
    STATE.with(|state| {
        if let Ok(mut state) = state.try_borrow_mut() {
            if let Some(state) = state.as_mut() {
                f(state);
            }
        }
    });
}

/// True when `new` can be shown by the window that shows `old`, without a visible restart.
fn compatible(old: &Content, new: &Content) -> bool {
    match (old, new) {
        (Content::Procedural { shader: a, .. }, Content::Procedural { shader: b, .. }) => a == b,
        (a, b) => a == b,
    }
}

impl State {
    /// Makes the windows match the monitors and the wanted wallpapers.
    fn sync(&mut self) {
        if self.quitting {
            return;
        }
        let desired = self.shared.desired.lock().unwrap().clone();
        self.monitors = platform::monitors::list();
        if self.host.is_none_or(|h| !h.alive()) {
            // The windows inside a dead host died with it.
            self.panes.clear();
            self.host = None;
            match Host::find() {
                Ok(host) => {
                    log::info!("desktop host: {}", host.describe());
                    self.host = Some(host);
                }
                Err(reason) => self.report(false, reason),
            }
        }
        let mut old = std::mem::take(&mut self.panes);
        if let Some(host) = self.host {
            self.report(true, host.describe());
            for monitor in &self.monitors {
                let Some(assignment) = desired.assignment_for(&monitor.id) else { continue };
                let reusable = old.iter().position(|p| {
                    let same_place = p.monitor == *monitor;
                    // SAFETY: IsWindow accepts any handle value.
                    same_place && compatible(&p.assignment.content, &assignment.content) && unsafe { IsWindow(Some(p.hwnd)) }.as_bool()
                });
                let hwnd = match reusable {
                    Some(index) => old.swap_remove(index).hwnd,
                    None => match host.create_window(monitor) {
                        Ok(hwnd) => hwnd,
                        Err(error) => {
                            log::error!("cannot create a wallpaper window: {error}");
                            self.report(false, &format!("Windows refused the wallpaper window: {}", error.message()));
                            continue;
                        }
                    },
                };
                self.panes.push(Pane { monitor: monitor.clone(), hwnd, assignment: assignment.clone() });
            }
        }
        self.retired.extend(old.into_iter().map(|p| p.hwnd));
        let targets = self
            .panes
            .iter()
            .map(|p| Target { monitor: p.monitor.clone(), hwnd: p.hwnd.0 as isize, assignment: p.assignment.clone() })
            .collect();
        let _ = self.render.send(Command::Show { targets, playback: desired.playback, paused: desired.paused });
    }

    fn report(&self, attached: bool, text: &str) {
        let mut status = self.shared.status.lock().unwrap();
        status.attached = attached;
        status.desktop_host = text.to_owned();
        status.monitors = self.monitors.clone();
    }

    /// Twice a second: is the desktop still there, what covers it, how is it powered?
    fn watch(&mut self) {
        if self.quitting {
            return;
        }
        match self.host {
            Some(host) if host.alive() => {
                let ours: Vec<HWND> = self.panes.iter().map(|p| p.hwnd).collect();
                // SAFETY: IsWindow accepts any handle value.
                if ours.iter().any(|h| !unsafe { IsWindow(Some(*h)) }.as_bool()) {
                    self.sync();
                } else if !ours.is_empty() {
                    host.keep_order(&ours);
                }
            }
            _ => self.sync(),
        }
        self.battery = platform::on_battery();
        self.coverage = if self.panes.is_empty() { Coverage::new() } else { coverage::measure(&self.monitors) };
        self.send_conditions();
    }

    fn send_conditions(&self) {
        let _ = self.render.send(Command::Conditions {
            coverage: self.coverage.clone(),
            battery: self.battery,
            away: self.locked || self.display_off,
        });
    }
}

unsafe extern "system" fn wallpaper_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: standard window procedure; unhandled messages go to the default one.
    unsafe {
        match message {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

unsafe extern "system" fn control_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: standard window procedure; `lparam` is only read for messages that define it.
    unsafe {
        match message {
            SYNC => with(State::sync),
            RELEASE => {
                let old = HWND(lparam.0 as *mut _);
                let mut destroy = false;
                with(|s| {
                    if let Some(index) = s.retired.iter().position(|h| *h == old) {
                        s.retired.swap_remove(index);
                        destroy = true;
                    }
                });
                if destroy {
                    let _ = DestroyWindow(old);
                }
            }
            WM_TIMER => match wparam.0 {
                WATCH_TIMER => with(State::watch),
                SETTLE_TIMER => {
                    let _ = KillTimer(Some(hwnd), SETTLE_TIMER);
                    with(State::sync);
                }
                // The render thread did not answer: leave anyway.
                QUIT_TIMER => PostQuitMessage(0),
                _ => {}
            },
            // Monitor changes arrive in bursts; act once they settle.
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                SetTimer(Some(hwnd), SETTLE_TIMER, 400, None);
            }
            WM_WTSSESSION_CHANGE => with(|s| {
                match wparam.0 as u32 {
                    WTS_SESSION_LOCK => s.locked = true,
                    WTS_SESSION_UNLOCK => s.locked = false,
                    _ => return,
                }
                s.send_conditions();
            }),
            WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE && lparam.0 != 0 => {
                let setting = &*(lparam.0 as *const POWERBROADCAST_SETTING);
                if setting.PowerSetting == windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE {
                    with(|s| {
                        s.display_off = setting.Data[0] == 0;
                        s.send_conditions();
                    });
                }
                return LRESULT(1);
            }
            WM_CLOSE | WM_ENDSESSION => with(|s| {
                if !s.quitting {
                    s.quitting = true;
                    let _ = s.render.send(Command::Quit);
                    SetTimer(Some(hwnd), QUIT_TIMER, 3000, None);
                }
            }),
            FINISHED => {
                let mut windows = Vec::new();
                with(|s| {
                    windows.extend(s.panes.drain(..).map(|p| p.hwnd));
                    windows.append(&mut s.retired);
                });
                for window in &windows {
                    let _ = DestroyWindow(*window);
                }
                if !windows.is_empty() {
                    desktop::repaint();
                }
                log::info!("renderer stopped");
                PostQuitMessage(0);
            }
            _ => {
                let mut restarted = false;
                with(|s| restarted = message == s.taskbar_created && message != 0);
                if restarted {
                    log::info!("Explorer restarted");
                    SetTimer(Some(hwnd), SETTLE_TIMER, 400, None);
                    with(|s| s.host = None);
                }
                return DefWindowProcW(hwnd, message, wparam, lparam);
            }
        }
        LRESULT(0)
    }
}
