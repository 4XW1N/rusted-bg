//! Thumbnails: made or fetched on background threads, cached on disk, and kept as textures
//! within a memory budget.

use crate::jobs::Jobs;
use egui::{ColorImage, TextureHandle, TextureOptions};
use image::RgbaImage;
use procedural::Engine;
use sha2::{Digest, Sha256};
use shared::{Content, ProcParams, ShaderId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Condvar, Mutex, Weak};
use std::time::Duration;
use storage::LibraryEntry;
use tokio::sync::Semaphore;
use url::Url;

#[derive(Clone, Copy, PartialEq)]
pub enum Size {
    Card,
    Large,
}

impl Size {
    fn pixels(self) -> (u32, u32) {
        match self {
            Size::Card => (640, 360),
            Size::Large => (1280, 720),
        }
    }
}

enum Work {
    Video(PathBuf),
    Image(PathBuf),
    Shader(ShaderId, Box<ProcParams>),
}

struct Job {
    key: String,
    work: Work,
    size: Size,
}

enum Slot {
    Loading,
    Ready { texture: TextureHandle, bytes: usize, used: u64 },
    Failed,
}

pub enum Thumb {
    Ready(TextureHandle),
    Loading,
    Failed,
}

type Queue = Arc<(Mutex<Option<Vec<Job>>>, Condvar)>;

/// How long the workers keep their graphics device after the last thumbnail.
const IDLE: Duration = Duration::from_secs(5);

/// The graphics device of the workers, made when a shader needs a thumbnail. It is not the
/// window's: wgpu ends the program when another thread submits work while a window resizes.
#[derive(Default)]
struct Studio(Mutex<Weak<Engine>>);

impl Studio {
    fn engine(&self) -> anyhow::Result<Arc<Engine>> {
        let mut shared = self.0.lock().unwrap();
        if let Some(engine) = shared.upgrade() {
            return Ok(engine);
        }
        let (_, device, queue) = procedural::create_device(&procedural::create_instance())?;
        let engine = Arc::new(Engine::new(device, queue, wgpu::TextureFormat::Rgba8Unorm));
        *shared = Arc::downgrade(&engine);
        Ok(engine)
    }
}

pub struct Thumbs {
    slots: HashMap<String, Slot>,
    queue: Queue,
    done: mpsc::Receiver<(String, Option<ColorImage>)>,
    failed: mpsc::Sender<(String, Option<ColorImage>)>,
    ctx: egui::Context,
    network: Arc<Semaphore>,
    frame: u64,
    pub budget_mb: u32,
}

impl Thumbs {
    pub fn new(ctx: &egui::Context, cache: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&cache);
        let jobs: Queue = Arc::new((Mutex::new(Some(Vec::new())), Condvar::new()));
        let (sender, done) = mpsc::channel();
        let studio = Arc::new(Studio::default());
        // Two workers keep the rest of the processor free while a large library is scanned.
        for _ in 0..2 {
            let (jobs, sender, ctx, cache, studio) = (jobs.clone(), sender.clone(), ctx.clone(), cache.clone(), studio.clone());
            std::thread::spawn(move || {
                let _ = media::init_thread();
                let mut engine = None;
                while let Some(job) = next(&jobs, &mut engine) {
                    let picture = produce(&job, &cache, &studio, &mut engine);
                    if let Err(e) = &picture {
                        log::warn!("no thumbnail for {}: {e:#}", job.key);
                    }
                    let picture = picture.ok().map(|p| ColorImage::from_rgba_unmultiplied([p.width() as usize, p.height() as usize], &p));
                    let _ = sender.send((job.key, picture));
                    ctx.request_repaint();
                }
            });
        }
        Self { slots: HashMap::new(), queue: jobs, done, failed: sender, ctx: ctx.clone(), network: Arc::new(Semaphore::new(6)), frame: 0, budget_mb: 128 }
    }

    /// Call once at the start of a frame.
    pub fn begin(&mut self) {
        self.frame += 1;
        // Uploading a few per frame avoids a hitch when many finish together.
        for (key, picture) in self.done.try_iter().take(6) {
            let slot = match picture {
                Some(picture) => {
                    let bytes = picture.pixels().len() * 4;
                    let texture = self.ctx.load_texture(&key, picture, TextureOptions::LINEAR);
                    Slot::Ready { texture, bytes, used: self.frame }
                }
                None => Slot::Failed,
            };
            self.slots.insert(key, slot);
        }
        self.evict();
    }

    fn evict(&mut self) {
        let budget = self.budget_mb as usize * 1024 * 1024;
        let mut ready: Vec<(u64, usize, String)> = self
            .slots
            .iter()
            .filter_map(|(k, s)| if let Slot::Ready { bytes, used, .. } = s { Some((*used, *bytes, k.clone())) } else { None })
            .collect();
        let mut total: usize = ready.iter().map(|r| r.1).sum();
        if total <= budget {
            return;
        }
        ready.sort_unstable();
        for (used, bytes, key) in ready {
            // Whatever was on screen a moment ago stays, even over budget.
            if total <= budget || used + 2 >= self.frame {
                break;
            }
            self.slots.remove(&key);
            total -= bytes;
        }
    }

    pub fn memory(&self) -> usize {
        self.slots.values().map(|s| if let Slot::Ready { bytes, .. } = s { *bytes } else { 0 }).sum()
    }

    pub fn retry_failed(&mut self) {
        self.slots.retain(|_, s| !matches!(s, Slot::Failed));
    }

    fn lookup(&mut self, key: &str) -> Option<Thumb> {
        Some(match self.slots.get_mut(key)? {
            Slot::Ready { texture, used, .. } => {
                *used = self.frame;
                Thumb::Ready(texture.clone())
            }
            Slot::Loading => Thumb::Loading,
            Slot::Failed => Thumb::Failed,
        })
    }

    fn push(&self, job: Job) {
        if let Some(jobs) = self.queue.0.lock().unwrap().as_mut() {
            jobs.push(job);
            self.queue.1.notify_one();
        }
    }

    pub fn entry(&mut self, entry: &LibraryEntry, size: Size) -> Thumb {
        self.content(&entry.id, &entry.content, size)
    }

    pub fn content(&mut self, id: &str, content: &Content, size: Size) -> Thumb {
        let key = match content {
            Content::Procedural { shader, params } => format!("{}@{:?}@{}", shader.spec().slug, size.pixels(), serde_json::to_string(params).unwrap_or_default()),
            _ => format!("{id}@{:?}", size.pixels()),
        };
        if let Some(thumb) = self.lookup(&key) {
            return thumb;
        }
        let work = match content {
            Content::Video { path } => Work::Video(path.clone()),
            Content::Image { path } => Work::Image(path.clone()),
            Content::Procedural { shader, params } => Work::Shader(*shader, params.clone().into()),
        };
        self.slots.insert(key.clone(), Slot::Loading);
        self.push(Job { key, work, size });
        Thumb::Loading
    }

    pub fn remote(&mut self, jobs: &Jobs, url: Option<&Url>, size: Size) -> Thumb {
        let Some(url) = url else { return Thumb::Failed };
        let key = format!("{url}@{:?}", size.pixels());
        if let Some(thumb) = self.lookup(&key) {
            return thumb;
        }
        self.slots.insert(key.clone(), Slot::Loading);
        let (client, url, queue, failed, ctx, network) =
            (jobs.client.clone(), url.clone(), self.queue.clone(), self.failed.clone(), self.ctx.clone(), self.network.clone());
        jobs.runtime.spawn(async move {
            let _slot = network.acquire_owned().await;
            match client.asset(&url, 4 << 20).await {
                Ok(path) => {
                    if let Some(jobs) = queue.0.lock().unwrap().as_mut() {
                        jobs.push(Job { key, work: Work::Image(path), size });
                        queue.1.notify_one();
                    }
                }
                Err(e) => {
                    log::info!("thumbnail {url}: {e}");
                    let _ = failed.send((key, None));
                    ctx.request_repaint();
                }
            }
        });
        Thumb::Loading
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        *self.queue.0.lock().unwrap() = None;
        self.queue.1.notify_all();
    }
}

/// The newest request first: it is the one on screen after fast scrolling.
/// Lets go of `engine` when there is nothing to do for a while.
fn next(queue: &Queue, engine: &mut Option<Arc<Engine>>) -> Option<Job> {
    let mut jobs = queue.0.lock().unwrap();
    loop {
        if let Some(job) = jobs.as_mut()?.pop() {
            return Some(job);
        }
        if engine.is_none() {
            jobs = queue.1.wait(jobs).unwrap();
            continue;
        }
        let (guard, waited) = queue.1.wait_timeout(jobs, IDLE).unwrap();
        jobs = guard;
        if waited.timed_out() && jobs.as_ref().is_some_and(|j| j.is_empty()) {
            // Freeing a device takes a moment, and the window needs the lock.
            drop(jobs);
            *engine = None;
            jobs = queue.0.lock().unwrap();
        }
    }
}

fn produce(job: &Job, cache: &Path, studio: &Studio, engine: &mut Option<Arc<Engine>>) -> anyhow::Result<RgbaImage> {
    let (width, height) = job.size.pixels();
    let stamp = match &job.work {
        Work::Video(path) | Work::Image(path) => {
            let data = std::fs::metadata(path)?;
            format!("{}|{}|{:?}", path.display(), data.len(), data.modified().ok())
        }
        Work::Shader(..) => format!("{}|{}", job.key, env!("CARGO_PKG_VERSION")),
    };
    let digest = Sha256::digest(format!("{stamp}|{width}"));
    let name: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    let file = cache.join(name + ".jpg");
    if let Ok(picture) = image::open(&file) {
        return Ok(picture.into_rgba8());
    }
    let picture = match &job.work {
        Work::Video(path) => media::video_thumbnail(path, (width, height))?.1,
        Work::Image(path) => media::load_image(path, width)?.0,
        Work::Shader(shader, params) => {
            let engine = match engine {
                Some(engine) => engine,
                none => none.insert(studio.engine()?),
            };
            engine.snapshot(*shader, params, 8.0, width, height)?
        }
    };
    // Transparent pictures lose their alpha here on purpose: wallpapers sit on black.
    let mut flat = image::RgbImage::new(picture.width(), picture.height());
    for (to, from) in flat.pixels_mut().zip(picture.pixels()) {
        let a = from[3] as u16;
        to.0 = [0, 1, 2].map(|i| (from[i] as u16 * a / 255) as u8);
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88).encode_image(&flat)?;
    let _ = std::fs::write(&file, jpeg);
    Ok(image::DynamicImage::ImageRgb8(flat).into_rgba8())
}
