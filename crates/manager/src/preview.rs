//! Moving previews inside the manager. At most one video is decoded at a time, and nothing
//! runs unless it was drawn in the current frame.

use eframe::egui_wgpu::{self, wgpu, CallbackResources, CallbackTrait, ScreenDescriptor};
use egui::{ColorImage, Rect, TextureHandle, TextureOptions, Ui};
use media::{D3d, Player, PlayerState};
use procedural::{Engine, ProcInstance};
use shared::{ProcParams, ShaderId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    frame: Mutex<Option<ColorImage>>,
    error: Mutex<Option<String>>,
    wanted: Mutex<Option<Instant>>,
}

struct Playing {
    path: PathBuf,
    shared: Arc<Shared>,
    texture: Option<TextureHandle>,
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

pub enum Preview {
    Frame(TextureHandle),
    Loading,
    Failed(String),
}

#[derive(Default)]
pub struct VideoPreview {
    playing: Option<Playing>,
    used: bool,
}

impl VideoPreview {
    /// Shows `path`, starting it if needed. Another video that was playing stops.
    pub fn show(&mut self, ctx: &egui::Context, path: &Path) -> Preview {
        self.used = true;
        if self.playing.as_ref().is_none_or(|p| p.path != path) {
            let shared = Arc::new(Shared::default());
            let (worker, file, ctx) = (shared.clone(), path.to_owned(), ctx.clone());
            std::thread::spawn(move || {
                if let Err(e) = play(&worker, &file, &ctx) {
                    *worker.error.lock().unwrap() = Some(e.to_string());
                    ctx.request_repaint();
                }
            });
            self.playing = Some(Playing { path: path.into(), shared, texture: None });
        }
        let playing = self.playing.as_mut().expect("set above");
        *playing.shared.wanted.lock().unwrap() = Some(Instant::now());
        if let Some(error) = playing.shared.error.lock().unwrap().clone() {
            return Preview::Failed(error);
        }
        if let Some(frame) = playing.shared.frame.lock().unwrap().take() {
            match &mut playing.texture {
                Some(texture) if texture.resolution() == frame.resolution() => texture.set(frame, TextureOptions::LINEAR),
                slot => *slot = Some(ctx.load_texture("video-preview", frame, TextureOptions::LINEAR)),
            }
        }
        // Keeps `wanted` fresh while the video is loading.
        ctx.request_repaint_after(Duration::from_millis(200));
        playing.texture.clone().map_or(Preview::Loading, Preview::Frame)
    }

    /// Stops the video when nothing on screen asked for it.
    pub fn end_frame(&mut self) {
        if !std::mem::take(&mut self.used) {
            self.playing = None;
        }
    }
}

fn play(shared: &Shared, path: &Path, ctx: &egui::Context) -> anyhow::Result<()> {
    media::init_thread()?;
    let mut hardware = D3d::new().ok();
    let limits = media::Limits { width: 960, height: 540, fps: 30 };
    let mut player = Player::open(path, hardware.clone(), limits)?;
    let mut playing = false;
    while !shared.stop.load(Ordering::Relaxed) {
        // A minimized window stops drawing, which leaves `wanted` behind.
        let wanted = shared.wanted.lock().unwrap().is_none_or(|t| t.elapsed() < Duration::from_millis(700));
        match player.state() {
            PlayerState::Failed(_) if hardware.take().is_some() => {
                player = Player::open(path, None, limits)?;
                playing = false;
            }
            PlayerState::Failed(e) => anyhow::bail!(e),
            PlayerState::Loading => {}
            PlayerState::Ready => {
                if playing != wanted {
                    player.set_playing(wanted)?;
                    playing = wanted;
                }
                if playing && player.poll() {
                    let (w, h) = player.size();
                    let scale = (960.0 / w.max(1) as f32).min(540.0 / h.max(1) as f32).min(1.0);
                    let side = |v: u32| ((v as f32 * scale) as u32).max(2);
                    let picture = player.read(side(w), side(h))?;
                    let size = [picture.width() as usize, picture.height() as usize];
                    *shared.frame.lock().unwrap() = Some(ColorImage::from_rgba_unmultiplied(size, &picture));
                    ctx.request_repaint();
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if wanted { 6 } else { 100 }));
    }
    Ok(())
}

/// Draws procedural wallpapers directly into the window, without copies.
pub struct ShaderPreview {
    engine: Arc<Engine>,
    instances: HashMap<ShaderId, Arc<ProcInstance>>,
    time: f32,
    last: Option<Instant>,
    /// How far the sun of Neon Horizon has risen; see `Engine::update_staged`.
    pub stage: f32,
}

impl ShaderPreview {
    pub fn new(state: &egui_wgpu::RenderState) -> Self {
        let engine = Arc::new(Engine::new(state.device.clone(), state.queue.clone(), state.target_format));
        Self { engine, instances: HashMap::new(), time: 8.0, last: None, stage: 1.0 }
    }

    pub fn show(&mut self, ui: &Ui, rect: Rect, shader: ShaderId, params: &ProcParams, moving: bool) {
        let instance = self.instances.entry(shader).or_insert_with(|| Arc::new(self.engine.procedural(shader))).clone();
        if moving && params.speed > 0.0 {
            let now = Instant::now();
            let step = self.last.replace(now).map_or(0.0, |l| (now - l).as_secs_f32().min(0.1));
            self.time += step * params.speed;
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        } else {
            self.last = None;
        }
        let scale = ui.ctx().pixels_per_point();
        let paint = ShaderPaint {
            engine: self.engine.clone(),
            instance,
            stage: self.stage,
            params: params.clone(),
            time: self.time,
            size: ((rect.width() * scale) as u32, (rect.height() * scale) as u32),
        };
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, paint));
    }
}

struct ShaderPaint {
    stage: f32,
    engine: Arc<Engine>,
    instance: Arc<ProcInstance>,
    params: ProcParams,
    time: f32,
    size: (u32, u32),
}

impl CallbackTrait for ShaderPaint {
    fn prepare(&self, _: &wgpu::Device, _: &wgpu::Queue, _: &ScreenDescriptor, _: &mut wgpu::CommandEncoder, _: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        self.engine.update_staged(&self.instance, &self.params, self.time, self.size.0.max(1), self.size.1.max(1), self.stage);
        Vec::new()
    }
    fn paint(&self, _: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, _: &CallbackResources) {
        Engine::draw(&self.instance, pass);
    }
}
