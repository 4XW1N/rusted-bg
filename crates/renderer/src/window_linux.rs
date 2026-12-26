//! The window thread: owns the desktop connection and every wallpaper window, and watches the
//! monitors, the apps and the power state. All drawing happens on the render thread.

use crate::coverage::{self, Coverage};
use crate::ipc::{self, Order, Shared};
use crate::render::{self, compatible, Command, Target};
use anyhow::Result;
use platform::desktop::{Desktop, Window};
use shared::ipc::{Assignment, DesiredState};
use shared::MonitorInfo;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Event {
    Sync,
    Quit,
    /// The render thread no longer uses a window.
    Release(Window),
    /// The render thread has shut down.
    Finished,
}

/// Sends events to the window thread and wakes it up.
#[derive(Clone)]
pub struct Control {
    events: Sender<Event>,
    wake: Arc<UnixStream>,
}

impl Control {
    pub fn send(&self, event: Event) {
        if self.events.send(event).is_ok() {
            // When the buffer is full, the thread is about to wake up anyway.
            let _ = (&*self.wake).write(&[1]);
        }
    }
}

struct Pane {
    monitor: MonitorInfo,
    window: Window,
    assignment: Assignment,
}

struct State {
    shared: Arc<Shared>,
    render: Sender<Command>,
    desktop: Desktop,
    panes: Vec<Pane>,
    /// Windows waiting for the render thread to let go of them.
    retired: Vec<Window>,
    monitors: Vec<MonitorInfo>,
}

const WATCH: Duration = Duration::from_millis(500);
/// Monitor changes arrive in bursts; act once they settle.
const SETTLE: Duration = Duration::from_millis(400);
const QUIT_LIMIT: Duration = Duration::from_secs(3);

pub fn run(desired: DesiredState, start: Instant) -> Result<()> {
    let desktop = Desktop::connect()?;
    log::info!("desktop: {}", desktop.describe());
    let (events, inbox) = channel();
    let (mut woken, wake) = UnixStream::pair()?;
    woken.set_nonblocking(true)?;
    wake.set_nonblocking(true)?;
    let control = Control { events, wake: Arc::new(wake) };

    let shared = Arc::new(Shared { desired: desired.into(), status: Default::default() });
    let render = render::spawn(shared.clone(), control.clone(), start);
    let orders = std::sync::Mutex::new(control);
    ipc::spawn(shared.clone(), Arc::new(move |order| {
        let event = match order {
            Order::Sync => Event::Sync,
            Order::Quit => Event::Quit,
        };
        orders.lock().unwrap().send(event);
    }));

    let mut state = State { shared, render, desktop, panes: Vec::new(), retired: Vec::new(), monitors: Vec::new() };
    state.sync();
    let mut watch_at = Instant::now();
    let mut settle_at: Option<Instant> = None;
    let mut quit_at: Option<Instant> = None;
    loop {
        while matches!(woken.read(&mut [0; 64]), Ok(n) if n > 0) {}
        while let Ok(event) = inbox.try_recv() {
            match event {
                Event::Sync if quit_at.is_none() => state.sync(),
                Event::Sync => {}
                Event::Quit => {
                    if quit_at.is_none() {
                        quit_at = Some(Instant::now() + QUIT_LIMIT);
                        let _ = state.render.send(Command::Quit);
                    }
                }
                Event::Release(window) => state.release(&window),
                Event::Finished => {
                    state.close();
                    log::info!("renderer stopped");
                    return Ok(());
                }
            }
        }
        let now = Instant::now();
        if quit_at.is_some_and(|t| t <= now) {
            // The render thread hangs. Leave without closing the connection it still uses.
            log::warn!("the render thread did not answer");
            std::process::exit(0);
        }
        if quit_at.is_none() {
            if settle_at.is_some_and(|t| t <= now) {
                settle_at = None;
                state.sync();
            }
            if watch_at <= now {
                watch_at = now + WATCH;
                state.watch();
            }
        }
        let next = [Some(watch_at).filter(|_| quit_at.is_none()), settle_at.filter(|_| quit_at.is_none()), quit_at];
        let next = next.into_iter().flatten().min().unwrap_or(now + WATCH);
        // Rounded up, or the last millisecond would be spent spinning.
        let wait = next.saturating_duration_since(Instant::now()).as_millis() as u32 + 1;
        match state.desktop.wait(woken.as_fd(), wait) {
            Ok(changes) => {
                if changes.layout {
                    settle_at = Some(Instant::now() + SETTLE);
                }
                for window in changes.exposed {
                    let _ = state.render.send(Command::Expose(window));
                }
            }
            Err(error) => {
                // The render thread may still use the dead connection, so nothing is freed.
                log::error!("the desktop session ended: {error:#}");
                std::process::exit(1);
            }
        }
    }
}

impl State {
    /// Makes the windows match the monitors and the wanted wallpapers.
    fn sync(&mut self) {
        let desired = self.shared.desired.lock().unwrap().clone();
        self.monitors = self.desktop.monitors();
        let mut problem = None;
        let mut old = std::mem::take(&mut self.panes);
        for monitor in &self.monitors {
            let Some(assignment) = desired.assignment_for(&monitor.id) else { continue };
            let reusable =
                old.iter().position(|p| p.monitor == *monitor && compatible(&p.assignment.content, &assignment.content));
            let window = match reusable {
                Some(index) => old.swap_remove(index).window,
                None => match self.desktop.create_window(monitor) {
                    Ok(window) => window,
                    Err(error) => {
                        log::error!("cannot create a wallpaper window: {error:#}");
                        problem = Some(format!("The desktop refused the wallpaper window: {error:#}"));
                        continue;
                    }
                },
            };
            self.panes.push(Pane { monitor: monitor.clone(), window, assignment: assignment.clone() });
        }
        self.retired.extend(old.into_iter().map(|p| p.window));
        {
            let mut status = self.shared.status.lock().unwrap();
            status.attached = problem.is_none();
            status.desktop_host = problem.unwrap_or_else(|| self.desktop.describe().to_owned());
            status.monitors = self.monitors.clone();
        }
        let targets = self
            .panes
            .iter()
            .map(|p| Target { monitor: p.monitor.clone(), window: p.window.clone(), assignment: p.assignment.clone() })
            .collect();
        let _ = self.render.send(Command::Show { targets, playback: desired.playback, paused: desired.paused });
    }

    /// Twice a second: are the windows in place, what covers them, how is the computer powered?
    fn watch(&mut self) {
        let coverage = if self.panes.is_empty() {
            Coverage::new()
        } else {
            let windows: Vec<_> = self.panes.iter().map(|p| (p.window.clone(), p.monitor.clone())).collect();
            self.desktop.keep_order(&windows);
            coverage::measure(&self.monitors, &self.desktop.app_windows())
        };
        let _ = self.render.send(Command::Conditions { coverage, battery: platform::on_battery(), away: false });
    }

    fn release(&mut self, window: &Window) {
        if let Some(index) = self.retired.iter().position(|w| w == window) {
            let window = self.retired.swap_remove(index);
            self.desktop.destroy(&window);
        }
    }

    fn close(&mut self) {
        let windows: Vec<Window> = self.panes.drain(..).map(|p| p.window).chain(self.retired.drain(..)).collect();
        for window in &windows {
            self.desktop.destroy(window);
        }
    }
}
