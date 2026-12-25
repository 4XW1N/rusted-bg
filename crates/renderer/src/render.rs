//! The render thread: owns the graphics devices and decides when each output draws.

use crate::coverage::{should_pause, Coverage};
use crate::ipc::Shared;
use crate::window::{FINISHED, RELEASE};
use anyhow::{anyhow, bail, Context, Result};
use media::{D3d, Player, PlayerState};
use procedural::{Engine, ImageInstance, ProcInstance};
use shared::ipc::{Assignment, OutputState, OutputStatus, PlaybackSettings};
use shared::{BatteryMode, Content, MonitorInfo, ProcParams, ScaleMode, ShaderId};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::QueryPerformanceCounter;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, ShowWindowAsync, SW_SHOWNA};

pub struct Target {
    pub monitor: MonitorInfo,
    pub hwnd: isize,
    pub assignment: Assignment,
}

pub enum Command {
    Show { targets: Vec<Target>, playback: PlaybackSettings, paused: bool },
    Conditions { coverage: Coverage, battery: bool, away: bool },
    Picture { path: PathBuf, result: Result<image::RgbaImage> },
    Quit,
}

pub fn spawn(shared: Arc<Shared>, control: isize, start: Instant) -> Sender<Command> {
    let (sender, receiver) = channel();
    let own = sender.clone();
    std::thread::Builder::new()
        .name("render".into())
        .spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| Renderer::new(shared, control, own, start).run(receiver));
            if std::panic::catch_unwind(run).is_err() {
                // The manager notices the exit code and offers a restart.
                std::process::exit(3);
            }
            post(control, FINISHED, 0);
        })
        .expect("the system can start a thread");
    sender
}

fn post(control: isize, message: u32, value: isize) {
    // SAFETY: posting to a handle that may be gone simply fails.
    let _ = unsafe { PostMessageW(Some(HWND(control as *mut _)), message, WPARAM(0), LPARAM(value)) };
}

/// Frames a new shader wallpaper draws before drawing may stop; when it is paused earlier, the
/// picture stands still meanwhile. A worker thread of the AMD driver keeps a whole processor
/// core busy if drawing stops before it is done: 150 frames were too few, 192 were enough.
const WARM_UP: u32 = 240;

/// One wallpaper window.
struct Output {
    target: Target,
    painter: Painter,
    /// Render size; smaller than the window when saving power, DXGI scales it up.
    pixels: (u32, u32),
    shown: bool,
    /// Frames left of `WARM_UP`.
    warm_up: u32,
    dirty: bool,
    failures: u32,
    retry_at: Option<Instant>,
    next: Instant,
    state: OutputState,
    stats: Stats,
}

enum Painter {
    Empty,
    Failed(String),
    Live { surface: Surface, instance: ProcInstance, params: ProcParams, time: f32, last: Option<Instant> },
    LoadingPicture { path: PathBuf },
    Picture { surface: Surface, image: ImageInstance },
    Video { swap: IDXGISwapChain1, source: Rc<Source> },
}

struct Surface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

/// A decoder, shared by every output that shows the same file.
struct Source {
    path: PathBuf,
    d3d: Arc<D3d>,
    player: RefCell<Player>,
    hardware: Cell<bool>,
    playing: Cell<bool>,
    fresh: Cell<bool>,
    next: Cell<Instant>,
}

#[derive(Default)]
struct Stats {
    frames: u64,
    missed: u64,
    last: Option<Instant>,
    intervals: VecDeque<f32>,
}

impl Stats {
    fn frame(&mut self, now: Instant) {
        self.frames += 1;
        if let Some(last) = self.last.replace(now) {
            if self.intervals.len() == 240 {
                self.intervals.pop_front();
            }
            self.intervals.push_back((now - last).as_secs_f32() * 1000.0);
        }
    }
    /// Counts frames that came too late, unless playback has only just started or resumed.
    fn miss(&mut self, frames: u64) {
        if self.last.is_some() {
            self.missed += frames;
        }
    }
    /// Called on pause, so the gap does not count as a slow frame.
    fn interrupt(&mut self) {
        self.last = None;
    }
    fn average_and_p95(&self) -> (f32, f32) {
        if self.intervals.is_empty() {
            return (0.0, 0.0);
        }
        let mut sorted: Vec<f32> = self.intervals.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let average = sorted.iter().sum::<f32>() / sorted.len() as f32;
        (average, sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)])
    }
}

/// The wgpu side, created only when a shader or a picture needs it.
struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    engine: Engine,
    lost: Arc<AtomicBool>,
}

struct Renderer {
    shared: Arc<Shared>,
    control: isize,
    sender: Sender<Command>,
    start: Instant,
    gpu: Option<Gpu>,
    d3d: Option<Arc<D3d>>,
    outputs: Vec<Output>,
    /// Replaced outputs that stay visible until their successor has drawn.
    leaving: Vec<Output>,
    playback: PlaybackSettings,
    paused: bool,
    coverage: Coverage,
    battery: bool,
    away: bool,
    published: Instant,
}

impl Renderer {
    fn new(shared: Arc<Shared>, control: isize, sender: Sender<Command>, start: Instant) -> Self {
        {
            let mut status = shared.status.lock().unwrap();
            status.version = shared::APP_VERSION.into();
            status.pid = std::process::id();
        }
        Self {
            shared,
            control,
            sender,
            start,
            gpu: None,
            d3d: None,
            outputs: Vec::new(),
            leaving: Vec::new(),
            playback: Default::default(),
            paused: false,
            coverage: Default::default(),
            battery: false,
            away: false,
            published: Instant::now(),
        }
    }

    fn run(mut self, receiver: Receiver<Command>) {
        loop {
            // Handle everything that is waiting, then sleep until the next frame is due.
            loop {
                match receiver.try_recv() {
                    Ok(Command::Quit) | Err(TryRecvError::Disconnected) => return,
                    Ok(command) => self.handle(command),
                    Err(TryRecvError::Empty) => break,
                }
            }
            let wake = self.tick();
            let now = Instant::now();
            if now - self.published > Duration::from_millis(500) {
                self.publish(now);
            }
            match wake {
                // thread::sleep uses a high-resolution timer; channel time-outs do not.
                Some(at) if at.saturating_duration_since(now) < Duration::from_millis(50) => {
                    std::thread::sleep(at.saturating_duration_since(now));
                }
                other => {
                    let wait = other.map_or(Duration::from_secs(1), |at| at.saturating_duration_since(now));
                    match receiver.recv_timeout(wait.min(Duration::from_secs(1))) {
                        Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                        Ok(command) => self.handle(command),
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                }
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Show { targets, playback, paused } => {
                let hardware_changed = playback.hardware_decoding != self.playback.hardware_decoding;
                self.playback = playback;
                self.paused = paused;
                self.show(targets);
                if hardware_changed {
                    for output in &mut self.outputs {
                        if matches!(output.painter, Painter::Video { .. }) {
                            output.painter = Painter::Empty;
                        }
                    }
                }
                self.refresh_sizes();
            }
            Command::Conditions { coverage, battery, away } => {
                self.coverage = coverage;
                self.away = away;
                if self.battery != battery {
                    self.battery = battery;
                    self.refresh_sizes();
                }
            }
            Command::Picture { path, result } => self.picture_loaded(&path, result),
            Command::Quit => {}
        }
    }

    fn reduced(&self) -> bool {
        self.playback.low_power || self.battery && self.playback.battery == BatteryMode::Reduce
    }

    fn pixels_for(&self, monitor: &MonitorInfo) -> (u32, u32) {
        let scale = if self.reduced() { 0.6 } else { 1.0 };
        let side = |v: u32| ((v as f32 * scale / 2.0).round() as u32 * 2).max(2);
        (side(monitor.width), side(monitor.height))
    }

    fn show(&mut self, targets: Vec<Target>) {
        let mut old = std::mem::take(&mut self.outputs);
        for target in targets {
            if let Some(index) = old.iter().position(|o| o.target.hwnd == target.hwnd) {
                let mut output = old.swap_remove(index);
                if let (Painter::Live { params, .. }, Content::Procedural { params: new, .. }) =
                    (&mut output.painter, &target.assignment.content)
                {
                    output.dirty |= params != new;
                    *params = new.clone().sanitized();
                }
                output.dirty |= output.target.assignment.scale != target.assignment.scale;
                output.target = target;
                self.outputs.push(output);
            } else {
                self.outputs.push(Output {
                    pixels: self.pixels_for(&target.monitor),
                    target,
                    painter: Painter::Empty,
                    shown: false,
                    warm_up: WARM_UP,
                    dirty: true,
                    failures: 0,
                    retry_at: None,
                    next: Instant::now(),
                    state: OutputState::Starting,
                    stats: Stats::default(),
                });
            }
        }
        self.leaving.append(&mut old);
    }

    /// Applies a changed power mode to the render sizes.
    fn refresh_sizes(&mut self) {
        for i in 0..self.outputs.len() {
            let pixels = self.pixels_for(&self.outputs[i].target.monitor);
            if self.outputs[i].pixels == pixels {
                continue;
            }
            let output = &mut self.outputs[i];
            output.pixels = pixels;
            output.dirty = true;
            match &mut output.painter {
                Painter::Live { surface, .. } | Painter::Picture { surface, .. } => {
                    (surface.config.width, surface.config.height) = pixels;
                    if let Some(gpu) = &self.gpu {
                        surface.surface.configure(gpu.engine.device(), &surface.config);
                    }
                }
                Painter::Video { swap, .. } => {
                    // SAFETY: no back buffer references are held between frames.
                    let resized = unsafe { swap.ResizeBuffers(0, pixels.0, pixels.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)) };
                    if let Err(error) = resized {
                        output.fail(anyhow!(error));
                    }
                }
                _ => {}
            }
        }
    }

    fn picture_loaded(&mut self, path: &Path, result: Result<image::RgbaImage>) {
        let waiting: Vec<usize> = (0..self.outputs.len())
            .filter(|i| matches!(&self.outputs[*i].painter, Painter::LoadingPicture { path: p } if p == path))
            .collect();
        for i in waiting {
            let made = match &result {
                Ok(picture) => self.make_surface(self.outputs[i].target.hwnd, self.outputs[i].pixels).map(|surface| {
                    let gpu = self.gpu.as_ref().expect("created with the surface");
                    Painter::Picture { surface, image: gpu.engine.image(picture) }
                }),
                Err(error) => Err(anyhow!("{error:#}")),
            };
            let output = &mut self.outputs[i];
            match made {
                Ok(painter) => output.painter = painter,
                Err(error) => output.fail(error),
            }
            output.dirty = true;
        }
    }

    fn gpu(&mut self) -> Result<&Gpu> {
        if self.gpu.is_none() {
            let instance = procedural::create_instance();
            let (adapter, device, queue) = procedural::create_device(&instance)?;
            let lost = Arc::new(AtomicBool::new(false));
            let flag = lost.clone();
            device.set_device_lost_callback(move |reason, message| {
                if reason != wgpu::DeviceLostReason::Destroyed {
                    log::error!("graphics device lost: {message}");
                    flag.store(true, Ordering::Release);
                }
            });
            log::info!("shaders run on {}", adapter.get_info().name);
            let engine = Engine::new(device, queue, wgpu::TextureFormat::Bgra8Unorm);
            self.gpu = Some(Gpu { instance, adapter, engine, lost });
        }
        Ok(self.gpu.as_ref().expect("set above"))
    }

    fn make_surface(&mut self, hwnd: isize, pixels: (u32, u32)) -> Result<Surface> {
        use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
        let gpu = self.gpu()?;
        let handle = Win32WindowHandle::new(hwnd.try_into().context("the wallpaper window is gone")?);
        // SAFETY: the window outlives the surface: it is destroyed only after RELEASE.
        let surface = unsafe {
            gpu.instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
                raw_window_handle: RawWindowHandle::Win32(handle),
            })
        }?;
        let mut config = surface
            .get_default_config(&gpu.adapter, pixels.0, pixels.1)
            .context("the graphics card cannot draw to this window")?;
        config.format = gpu.engine.format();
        config.view_formats.clear();
        config.desired_maximum_frame_latency = 1;
        // Pacing is ours; never block one monitor on another one's refresh.
        let modes = surface.get_capabilities(&gpu.adapter).present_modes;
        config.present_mode =
            if modes.contains(&wgpu::PresentMode::Mailbox) { wgpu::PresentMode::Mailbox } else { wgpu::PresentMode::Fifo };
        surface.configure(gpu.engine.device(), &config);
        Ok(Surface { surface, config })
    }

    fn make_painter(&mut self, i: usize) -> Result<Painter> {
        let (hwnd, pixels) = (self.outputs[i].target.hwnd, self.outputs[i].pixels);
        match self.outputs[i].target.assignment.content.clone() {
            Content::Procedural { shader, params } => self.make_live(hwnd, pixels, shader, params.sanitized()),
            Content::Image { path } => {
                let (sender, file) = (self.sender.clone(), path.clone());
                std::thread::spawn(move || {
                    let result = if file.exists() {
                        media::load_image(&file, procedural::MAX_IMAGE_SIDE).map(|(picture, _)| picture)
                    } else {
                        Err(anyhow!("The picture is missing: {}", file.display()))
                    };
                    let _ = sender.send(Command::Picture { path: file, result });
                });
                Ok(Painter::LoadingPicture { path })
            }
            Content::Video { path } => {
                let source = self.source(&path)?;
                let swap = make_swap_chain(&source.d3d, hwnd, pixels)?;
                Ok(Painter::Video { swap, source })
            }
        }
    }

    fn make_live(&mut self, hwnd: isize, pixels: (u32, u32), shader: ShaderId, params: ProcParams) -> Result<Painter> {
        let surface = self.make_surface(hwnd, pixels)?;
        let instance = self.gpu()?.engine.procedural(shader);
        Ok(Painter::Live { surface, instance, params, time: 6.0, last: None })
    }

    fn source(&mut self, path: &Path) -> Result<Rc<Source>> {
        let shared = self.outputs.iter().find_map(|o| match &o.painter {
            Painter::Video { source, .. } if source.path == path => Some(source.clone()),
            _ => None,
        });
        if let Some(source) = shared {
            return Ok(source);
        }
        if !path.exists() {
            bail!("The video is missing: {}", path.display());
        }
        if self.d3d.as_ref().is_none_or(|d| d.lost()) {
            self.d3d = Some(D3d::new()?);
        }
        let d3d = self.d3d.clone().expect("set above");
        let hardware = self.playback.hardware_decoding;
        Ok(Rc::new(Source {
            path: path.to_owned(),
            player: Player::open(path, hardware.then(|| d3d.clone()))?.into(),
            d3d,
            hardware: hardware.into(),
            playing: true.into(),
            fresh: false.into(),
            next: Instant::now().into(),
        }))
    }

    fn pause_reason(&self, output: &Output) -> Option<OutputState> {
        let id = &output.target.monitor.id;
        if self.paused {
            Some(OutputState::PausedByUser)
        } else if self.away {
            Some(OutputState::PausedWhileLocked)
        } else if should_pause(self.playback.policy_for(id), id, &self.coverage) {
            Some(OutputState::PausedByApp)
        } else if self.battery && self.playback.battery == BatteryMode::Pause {
            Some(OutputState::PausedOnBattery)
        } else {
            None
        }
    }

    /// Draws whatever is due and returns when to wake up next; `None` means nothing moves.
    fn tick(&mut self) -> Option<Instant> {
        if self.gpu.as_ref().is_some_and(|g| g.lost.load(Ordering::Acquire)) || self.d3d.as_ref().is_some_and(|d| d.lost()) {
            log::warn!("recreating the graphics devices");
            for output in self.outputs.iter_mut().filter(|o| !matches!(o.painter, Painter::Failed(_))) {
                output.painter = Painter::Empty;
                output.dirty = true;
            }
            (self.gpu, self.d3d) = (None, None);
        }

        let mut wake: Option<Instant> = None;
        let mut at = |t: Instant| wake = Some(wake.map_or(t, |w| w.min(t)));
        let limit = if self.reduced() { self.playback.fps_limit.min(24) } else { self.playback.fps_limit };

        self.advance_videos(limit, &mut at);
        for i in 0..self.outputs.len() {
            let now = Instant::now();
            if self.outputs[i].retry_at.is_some_and(|t| t <= now) {
                self.outputs[i].retry_at = None;
                self.outputs[i].painter = Painter::Empty;
            }
            if matches!(self.outputs[i].painter, Painter::Empty) {
                self.outputs[i].warm_up = WARM_UP;
                match self.make_painter(i) {
                    Ok(painter) => self.outputs[i].painter = painter,
                    Err(error) => self.outputs[i].fail(error),
                }
            }
            let paused = self.pause_reason(&self.outputs[i]);
            let output = &mut self.outputs[i];
            if let Some(t) = output.retry_at {
                at(t);
            }
            if let Err(error) = output.draw(self.gpu.as_ref(), limit, paused.is_some(), now, &mut at) {
                output.fail(error);
            }
            output.state = match (&output.painter, paused) {
                (Painter::Failed(message), _) => OutputState::Failed(message.clone()),
                _ if !output.shown => OutputState::Starting,
                (Painter::Picture { .. }, _) => OutputState::Static,
                (_, Some(reason)) => reason,
                _ => OutputState::Playing,
            };
        }
        self.finish_leaving();
        wake
    }

    /// Polls each decoder once per tick and handles its failures.
    fn advance_videos(&mut self, limit: u32, at: &mut impl FnMut(Instant)) {
        let mut sources: Vec<(Rc<Source>, bool)> = Vec::new();
        for output in &self.outputs {
            if let Painter::Video { source, .. } = &output.painter {
                // An output that has not drawn yet needs a frame even while paused.
                let wanted = !output.shown || self.pause_reason(output).is_none();
                match sources.iter_mut().find(|(s, _)| Rc::ptr_eq(s, source)) {
                    Some((_, any)) => *any |= wanted,
                    None => sources.push((source.clone(), wanted)),
                }
            }
        }
        for (source, wanted) in sources {
            source.fresh.set(false);
            let state = source.player.borrow().state();
            if let PlayerState::Failed(message) = state {
                self.video_failed(&source, message);
                continue;
            }
            if source.playing.replace(wanted) != wanted {
                let _ = source.player.borrow().set_playing(wanted);
            }
            if !wanted {
                continue;
            }
            let now = Instant::now();
            let interval = Duration::from_secs_f64(1.0 / limit as f64);
            let tolerance = Duration::from_millis(4);
            if now + tolerance >= source.next.get() && source.player.borrow().poll() {
                source.fresh.set(true);
                // Keeps the average at the limit without drifting after a stall.
                let next = source.next.get() + interval;
                source.next.set(if next + interval < now { now + interval } else { next });
            }
            let pause = Duration::from_millis(if state == PlayerState::Loading { 15 } else { 8 });
            at((now + pause).max(source.next.get() - tolerance));
        }
    }

    fn video_failed(&mut self, source: &Rc<Source>, message: String) {
        if source.hardware.replace(false) {
            log::warn!("hardware decoding failed ({message}); trying software");
            match Player::open(&source.path, None) {
                Ok(player) => {
                    *source.player.borrow_mut() = player;
                    source.playing.set(true);
                    return;
                }
                Err(error) => log::error!("{error:#}"),
            }
        }
        for output in &mut self.outputs {
            if matches!(&output.painter, Painter::Video { source: s, .. } if Rc::ptr_eq(s, source)) {
                output.fail(anyhow!("{message}"));
            }
        }
    }

    /// Lets go of replaced windows once their successor is visible or has failed.
    fn finish_leaving(&mut self) {
        if self.leaving.is_empty() {
            return;
        }
        let (outputs, control) = (&self.outputs, self.control);
        let mut released = false;
        self.leaving.retain_mut(|old| {
            let waiting = outputs.iter().any(|o| {
                o.target.monitor.id == old.target.monitor.id && !o.shown && !matches!(o.painter, Painter::Failed(_))
            });
            if !waiting {
                old.painter = Painter::Empty;
                post(control, RELEASE, old.target.hwnd);
                released = true;
            }
            waiting
        });
        if !released || !self.leaving.is_empty() {
            return;
        }
        // Free a device nothing uses any more: an idle one still costs tens of megabytes.
        let video = |o: &Output| matches!(o.painter, Painter::Video { .. });
        let shaders = |o: &Output| matches!(o.painter, Painter::Live { .. } | Painter::Picture { .. } | Painter::LoadingPicture { .. });
        if !self.outputs.iter().any(video) {
            self.d3d = None;
        }
        if !self.outputs.iter().any(shaders) {
            self.gpu = None;
        }
    }

    fn publish(&mut self, now: Instant) {
        self.published = now;
        let outputs = self.outputs.iter().map(Output::status).collect();
        let first = self.outputs.iter().any(|o| o.shown);
        let mut status = self.shared.status.lock().unwrap();
        status.uptime_seconds = self.start.elapsed().as_secs_f64();
        if first && status.startup_ms.is_none() {
            status.startup_ms = Some(self.start.elapsed().as_secs_f32() * 1000.0);
        }
        status.paused = self.paused;
        status.on_battery = self.battery;
        status.outputs = outputs;
    }
}

impl Output {
    fn fail(&mut self, error: anyhow::Error) {
        log::error!("{}: {error:#}", self.target.assignment.name);
        self.failures += 1;
        let wait = Duration::from_secs(5 << self.failures.min(5));
        self.retry_at = Some(Instant::now() + wait);
        self.painter = Painter::Failed(format!("{error:#}"));
        self.stats.interrupt();
    }

    fn status(&self) -> OutputStatus {
        let (average, p95) = self.stats.average_and_p95();
        let decoder = match &self.painter {
            Painter::Video { source, .. } => source.player.borrow().dropped(),
            _ => 0,
        };
        let playing = self.state == OutputState::Playing;
        OutputStatus {
            monitor_id: self.target.monitor.id.clone(),
            wallpaper_id: self.target.assignment.wallpaper_id.clone(),
            name: self.target.assignment.name.clone(),
            state: self.state.clone(),
            fps: if playing && average > 0.0 { 1000.0 / average } else { 0.0 },
            frame_ms_avg: average,
            frame_ms_p95: p95,
            frames: self.stats.frames,
            dropped: self.stats.missed + decoder,
        }
    }

    fn draw(&mut self, gpu: Option<&Gpu>, limit: u32, paused: bool, now: Instant, at: &mut impl FnMut(Instant)) -> Result<()> {
        let output = (self.target.monitor.width, self.target.monitor.height);
        if paused {
            self.stats.interrupt();
        }
        let drawn = match &mut self.painter {
            Painter::Live { surface, instance, params, time, last } => {
                let gpu = gpu.context("no graphics device")?;
                let still = paused || params.speed == 0.0;
                if still {
                    *last = None;
                }
                let moving = !still || self.warm_up > 0;
                if !moving && self.shown && !self.dirty {
                    return Ok(());
                }
                if moving && now < self.next && !self.dirty {
                    at(self.next);
                    return Ok(());
                }
                if !still {
                    let step = last.map_or(0.0, |l| (now - l).as_secs_f32().min(0.1));
                    *time = (*time + step * params.speed) % 36_000.0;
                    *last = Some(now);
                }
                gpu.engine.update(instance, params, *time, surface.config.width, surface.config.height);
                let drawn = surface.present(&gpu.engine, |pass| Engine::draw(instance, pass))?;
                if moving {
                    let fps = params.fps_limit.unwrap_or(limit).min(limit);
                    let (next, missed) = next_frame(self.next, now, fps);
                    self.next = next;
                    if !still {
                        self.stats.miss(missed);
                    }
                }
                if drawn {
                    self.warm_up = self.warm_up.saturating_sub(1);
                }
                at(if drawn { self.next } else { now + Duration::from_millis(100) });
                drawn
            }
            Painter::Picture { surface, image } => {
                if self.shown && !self.dirty {
                    return Ok(());
                }
                let gpu = gpu.context("no graphics device")?;
                // Center means original pixels, whatever the render size is.
                gpu.engine.place_image(image, self.target.assignment.scale, output.0, output.1);
                let drawn = surface.present(&gpu.engine, |pass| gpu.engine.draw_image(image, pass))?;
                if !drawn {
                    at(now + Duration::from_millis(100));
                }
                drawn
            }
            Painter::Video { swap, source } => {
                let ready = source.player.borrow().state() == PlayerState::Ready;
                let due = source.fresh.get() && !(paused && self.shown);
                if !(due || ready && self.dirty && self.shown) {
                    return Ok(());
                }
                present_video(swap, source, self.target.assignment.scale, output, self.pixels)?;
                true
            }
            _ => false,
        };
        if drawn {
            self.dirty = false;
            self.failures = 0;
            if !paused {
                self.stats.frame(now);
            }
            if !self.shown {
                self.shown = true;
                // SAFETY: asynchronous, so this thread never waits for the window thread.
                let _ = unsafe { ShowWindowAsync(HWND(self.target.hwnd as *mut _), SW_SHOWNA) };
            }
        }
        Ok(())
    }
}

impl Surface {
    /// Draws and presents one frame. Returns false when the surface was not available.
    fn present(&self, engine: &Engine, draw: impl FnOnce(&mut wgpu::RenderPass<'_>)) -> Result<bool> {
        use wgpu::CurrentSurfaceTexture::*;
        let frame = match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => frame,
            Timeout | Occluded => return Ok(false),
            Outdated | Lost => {
                self.surface.configure(engine.device(), &self.config);
                return Ok(false);
            }
            _ => bail!("the graphics driver rejected the wallpaper surface"),
        };
        let view = frame.texture.create_view(&Default::default());
        engine.queue().submit([engine.render(&view, draw)]);
        engine.queue().present(frame);
        Ok(true)
    }
}

fn make_swap_chain(d3d: &D3d, hwnd: isize, pixels: (u32, u32)) -> Result<IDXGISwapChain1> {
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: pixels.0,
        Height: pixels.1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };
    // SAFETY: the window outlives the swap chain: it is destroyed only after RELEASE.
    unsafe {
        let device: IDXGIDevice = d3d.device.cast()?;
        let factory: IDXGIFactory2 = device.GetAdapter()?.GetParent()?;
        let swap = factory.CreateSwapChainForHwnd(&d3d.device, HWND(hwnd as *mut _), &desc, None, None)?;
        let _ = factory.MakeWindowAssociation(HWND(hwnd as *mut _), DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
        Ok(swap)
    }
}

fn present_video(swap: &IDXGISwapChain1, source: &Source, scale: ScaleMode, output: (u32, u32), pixels: (u32, u32)) -> Result<()> {
    // SAFETY: the back buffer reference is dropped before presenting.
    unsafe {
        let buffer: ID3D11Texture2D = swap.GetBuffer(0)?;
        source.player.borrow().draw(&source.d3d, &buffer, scale, output, pixels)?;
        drop(buffer);
        swap.Present(0, DXGI_PRESENT(0)).ok()?;
    }
    Ok(())
}

/// When the next frame is due, and how many were skipped because this one came late.
/// Rates that divide the refresh rate are locked to it, which avoids visible judder.
fn next_frame(due: Instant, now: Instant, fps: u32) -> (Instant, u64) {
    let nominal = 1.0 / fps as f64;
    let (interval, aligned) = match refresh() {
        Some((period, since)) => {
            let steps = (nominal / period).round();
            if steps >= 1.0 && (steps * period - nominal).abs() < nominal * 0.04 {
                (steps * period, Some((period, since)))
            } else {
                (nominal, None)
            }
        }
        None => (nominal, None),
    };
    let late = now.saturating_duration_since(due).as_secs_f64();
    let missed = (late / interval) as u64;
    let mut next = due.max(now - Duration::from_secs_f64(late % interval)) + Duration::from_secs_f64(interval);
    if let Some((period, since)) = aligned {
        // Nudge toward 2 ms after a refresh, leaving the rest of the period to draw.
        let phase = ((next - now).as_secs_f64() + since - 0.002).rem_euclid(period);
        let error = if phase > period / 2.0 { phase - period } else { phase };
        next = if error > 0.0 { next - Duration::from_secs_f64(error * 0.1) } else { next + Duration::from_secs_f64(-error * 0.1) };
    }
    (next, missed)
}

/// The compositor's refresh period and the time since its last refresh, in seconds.
fn refresh() -> Option<(f64, f64)> {
    let mut info = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let mut counter = 0;
    // SAFETY: cbSize is set and both out-parameters are valid. A null window asks for the desktop.
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut info).ok()?;
        QueryPerformanceCounter(&mut counter).ok()?;
    }
    let rate = info.rateRefresh.uiNumerator as f64 / (info.rateRefresh.uiDenominator as f64).max(1.0);
    let (period, last) = (info.qpcRefreshPeriod as f64, info.qpcVBlank as f64);
    if !(20.0..1000.0).contains(&rate) || period <= 0.0 {
        return None;
    }
    let period_seconds = 1.0 / rate;
    Some((period_seconds, (counter as f64 - last) / period * period_seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_frames_are_counted_and_do_not_pile_up() {
        let due = Instant::now();
        let (next, missed) = next_frame(due, due + Duration::from_millis(1), 30);
        assert_eq!(missed, 0);
        assert!((next - due).as_secs_f64() > 0.028);
        let now = due + Duration::from_millis(110);
        let (next, missed) = next_frame(due, now, 30);
        assert_eq!(missed, 3);
        assert!(next > now, "no burst of catch-up frames");
    }

    #[test]
    fn statistics_ignore_pauses() {
        let mut stats = Stats::default();
        let start = Instant::now();
        for i in 0..100 {
            stats.frame(start + Duration::from_millis(i * 33));
        }
        stats.interrupt();
        stats.frame(start + Duration::from_secs(60));
        let (average, p95) = stats.average_and_p95();
        assert!((average - 33.0).abs() < 0.1 && (p95 - 33.0).abs() < 0.1);
    }
}
