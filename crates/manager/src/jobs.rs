//! Work that must not run on the interface thread: networking, imports and file dialogs.
//! Results come back as [`Event`]s.

use catalog::{Client, Download, Fetched, Item};
use shared::Content;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use storage::{copy_into, new_id, now, sniff_media, ImportMode, LibraryEntry, MediaType, Source};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use url::Url;

pub enum Event {
    Catalog(Result<Fetched, catalog::Error>),
    Asset(Url, Result<PathBuf, String>),
    Importing { name: String, fraction: f32 },
    Imported(Result<Box<LibraryEntry>, String>),
    Progress { id: String, done: u64, total: Option<u64>, speed: f64 },
    Downloaded { id: String, result: Result<Box<LibraryEntry>, Option<String>> },
    Picked(Vec<PathBuf>),
    MediaFolder(PathBuf),
    CacheSize(u64),
    CacheCleared(u64),
    UpdateChecked(Result<Option<catalog::Update>, String>),
    /// Share of the file that has arrived, from 0 to 1.
    UpdateProgress(f32),
    UpdateDownloaded(Result<PathBuf, String>),
}

struct Import {
    path: PathBuf,
    mode: ImportMode,
    folder: PathBuf,
}

pub struct Jobs {
    pub runtime: tokio::runtime::Runtime,
    pub client: Client,
    sender: Sender,
    events: mpsc::Receiver<Event>,
    imports: mpsc::Sender<Import>,
    download_slots: Arc<Semaphore>,
}

#[derive(Clone)]
struct Sender {
    events: mpsc::Sender<Event>,
    ctx: egui::Context,
}

impl Sender {
    fn send(&self, event: Event) {
        let _ = self.events.send(event);
        self.ctx.request_repaint();
    }
}

impl Jobs {
    pub fn new(ctx: egui::Context, cache: PathBuf) -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        let (events, inbox) = mpsc::channel();
        let sender = Sender { events, ctx };
        let (imports, queue) = mpsc::channel::<Import>();
        let worker = sender.clone();
        // One import at a time: copying in parallel only makes disks slower.
        std::thread::Builder::new().name("import".into()).spawn(move || {
            for job in queue {
                let result = import(&job, &worker);
                worker.send(Event::Imported(result.map(Box::new)));
            }
        })?;
        Ok(Self { runtime, client: Client::new(cache)?, sender, events: inbox, imports, download_slots: Arc::new(Semaphore::new(2)) })
    }

    pub fn next(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    pub fn fetch_catalog(&self, url: Url, release_base: Option<String>) {
        let (client, sender) = (self.client.clone(), self.sender.clone());
        self.runtime.spawn(async move { sender.send(Event::Catalog(client.fetch(&url, release_base.as_deref()).await)) });
    }

    pub fn check_update(&self, file: &'static str) {
        let (client, sender) = (self.client.clone(), self.sender.clone());
        self.runtime.spawn(async move {
            let found = client.update(shared::APP_VERSION, file).await;
            // A release may carry the same program again under a new number.
            let found = match found {
                Ok(Some(update)) => {
                    let own = tokio::task::spawn_blocking(own_checksum).await.ok().flatten();
                    Ok(Some(update).filter(|u| Some(&u.sha256) != own.as_ref()))
                }
                other => other.map_err(|e| crate::update::explain(&e)),
            };
            sender.send(Event::UpdateChecked(found));
        });
    }

    /// Downloads and verifies the new program into `folder`.
    pub fn download_update(&self, folder: PathBuf, update: catalog::Update) {
        let (client, sender) = (self.client.clone(), self.sender.clone());
        self.runtime.spawn(async move {
            let name = crate::update::download_name(&update);
            let target = folder.join(&name);
            let mut meter = Meter::default();
            let result = Download::new(&folder, &name, update.url, Some(update.sha256))
                .run(&client, &CancellationToken::new(), |p| {
                    if meter.update(p.done).is_some() {
                        let total = p.total.unwrap_or(update.size).max(1);
                        sender.send(Event::UpdateProgress((p.done as f32 / total as f32).min(1.0)));
                    }
                })
                .await
                .map_err(|e| crate::update::explain(&e))
                .and_then(|part| make_program(&part, &target).map(|()| target).map_err(|e| explain(&e)));
            sender.send(Event::UpdateDownloaded(result));
        });
    }

    /// Fetches a preview clip into the cache.
    pub fn fetch_asset(&self, url: Url, max_bytes: usize) {
        let (client, sender) = (self.client.clone(), self.sender.clone());
        self.runtime.spawn(async move {
            let result = client.asset(&url, max_bytes).await.map_err(|e| e.to_string());
            sender.send(Event::Asset(url, result));
        });
    }

    pub fn import(&self, path: PathBuf, mode: ImportMode, folder: PathBuf) {
        let _ = self.imports.send(Import { path, mode, folder });
    }

    pub fn download(&self, item: &Item, parts: PathBuf, folder: PathBuf) -> CancellationToken {
        let cancel = CancellationToken::new();
        let (client, sender, token, item, slots) = (self.client.clone(), self.sender.clone(), cancel.clone(), item.clone(), self.download_slots.clone());
        self.runtime.spawn(async move {
            let download = Download::new(&parts, &item.id, item.video_url.clone(), item.sha256.clone());
            let id = item.id.clone();
            let finished = id.clone();
            let result = async {
                let _slot = tokio::select! {
                    slot = slots.acquire_owned() => slot.map_err(|_| None)?,
                    _ = token.cancelled() => { download.discard(); return Err(None); }
                };
                std::fs::create_dir_all(&parts).map_err(|e| Some(explain(&e)))?;
                let mut meter = Meter::default();
                let part = download
                    .run(&client, &token, |p| {
                        if let Some(speed) = meter.update(p.done) {
                            sender.send(Event::Progress { id: id.clone(), done: p.done, total: p.total, speed });
                        }
                    })
                    .await
                    .map_err(|e| if matches!(e, catalog::Error::Cancelled) { None } else { Some(e.to_string()) })?;
                let discard = part.clone();
                let done = tokio::task::spawn_blocking(move || {
                    let _ = media::init_thread();
                    finish(&item, &part, &folder)
                })
                .await
                .map_err(|_| Some("The downloaded file could not be read.".to_owned()))?;
                if done.is_err() {
                    let _ = std::fs::remove_file(discard);
                }
                download.discard();
                done.map_err(Some)
            }
            .await;
            sender.send(Event::Downloaded { id: finished, result: result.map(Box::new) });
        });
        cancel
    }

    fn dialog(&self, run: impl FnOnce() -> Option<Event> + Send + 'static) {
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            if let Some(event) = run() {
                sender.send(event);
            }
        });
    }

    pub fn pick_files(&self, videos_first: bool) {
        self.dialog(move || {
            let (videos, images) = (["mp4", "m4v", "mov", "webm", "mkv", "avi", "wmv"], ["png", "jpg", "jpeg", "webp", "bmp", "gif"]);
            let all: Vec<&str> = videos.iter().chain(&images).copied().collect();
            let dialog = rfd::FileDialog::new().set_title("Import wallpapers");
            let dialog = if videos_first {
                dialog.add_filter("Videos", &videos).add_filter("Videos and images", &all)
            } else {
                dialog.add_filter("Images", &images).add_filter("Videos and images", &all)
            };
            dialog.pick_files().map(Event::Picked)
        });
    }

    pub fn pick_media_folder(&self) {
        self.dialog(|| rfd::FileDialog::new().set_title("Choose where wallpapers are stored").pick_folder().map(Event::MediaFolder));
    }

    pub fn measure_cache(&self, folders: Vec<PathBuf>) {
        self.dialog(move || Some(Event::CacheSize(folders.iter().map(|f| storage::dir_size(f)).sum())));
    }

    /// Empties the given cache folders. They only hold files that can be made or fetched again.
    pub fn clear_cache(&self, folders: Vec<PathBuf>) {
        self.dialog(move || {
            let before: u64 = folders.iter().map(|f| storage::dir_size(f)).sum();
            for file in folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten() {
                if file.file_type().is_ok_and(|t| t.is_file()) {
                    let _ = std::fs::remove_file(file.path());
                }
            }
            let after: u64 = folders.iter().map(|f| storage::dir_size(f)).sum();
            Some(Event::CacheCleared(before.saturating_sub(after)))
        });
    }
}

/// Smoothed download speed, reported about eight times a second.
#[derive(Default)]
struct Meter {
    last: Option<(Instant, u64)>,
    speed: f64,
}

impl Meter {
    fn update(&mut self, done: u64) -> Option<f64> {
        let now = Instant::now();
        let Some((then, before)) = self.last else {
            self.last = Some((now, done));
            return Some(0.0);
        };
        let elapsed = now - then;
        if elapsed < Duration::from_millis(120) {
            return None;
        }
        let current = done.saturating_sub(before) as f64 / elapsed.as_secs_f64();
        self.speed = if self.speed == 0.0 { current } else { self.speed * 0.8 + current * 0.2 };
        self.last = Some((now, done));
        Some(self.speed)
    }
}

fn explain(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(code) if code == if cfg!(windows) { 112 } else { 28 } => "The disk is full.".into(),
        Some(code) if code == if cfg!(windows) { 5 } else { 13 } => "Access to the folder was denied.".into(),
        _ => error.to_string(),
    }
}

/// Reads a wallpaper file and describes it for the library.
fn inspect(path: &Path) -> Result<(Content, (u32, u32), f64, &'static str), String> {
    let kind = sniff_media(path).map_err(|e| explain(&e))?;
    match kind {
        Some((MediaType::Video, ext)) => {
            let (info, _) = media::video_thumbnail(path, (320, 180)).map_err(|e| e.to_string())?;
            Ok((Content::Video { path: path.into() }, (info.width, info.height), info.duration_seconds, ext))
        }
        Some((MediaType::Image, ext)) => {
            let (_, size) = media::load_image(path, 64).map_err(|e| e.to_string())?;
            Ok((Content::Image { path: path.into() }, size, 0.0, ext))
        }
        None => Err("This is not a supported video or image.".into()),
    }
}

fn import(job: &Import, sender: &Sender) -> Result<LibraryEntry, String> {
    let _ = media::init_thread();
    let name = job.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let fail = |e: String| format!("{name}: {e}");
    sender.send(Event::Importing { name: name.clone(), fraction: 0.0 });
    // Checked before copying, so an unsupported file never lands in managed storage.
    let (mut content, (width, height), duration, ext) = inspect(&job.path).map_err(fail)?;
    let size = std::fs::metadata(&job.path).map_err(|e| fail(explain(&e)))?.len();
    let source = match job.mode {
        ImportMode::Link => Source::Linked,
        ImportMode::Copy => {
            let mut last = Instant::now();
            let copy = copy_into(&job.path, &job.folder, ext, |done| {
                if last.elapsed() > Duration::from_millis(100) {
                    last = Instant::now();
                    sender.send(Event::Importing { name: name.clone(), fraction: done as f32 / size.max(1) as f32 });
                }
            })
            .map_err(|e| fail(e.downcast_ref::<std::io::Error>().map_or_else(|| e.to_string(), explain)))?;
            match &mut content {
                Content::Video { path } | Content::Image { path } => *path = copy,
                Content::Procedural { .. } => {}
            }
            Source::Managed
        }
    };
    Ok(LibraryEntry { id: new_id("local"), name, content, source, width, height, duration_seconds: duration, size_bytes: size, favorite: false, added_at: now() })
}

/// Checks a finished download, moves it into managed storage and describes it.
fn finish(item: &Item, part: &Path, folder: &Path) -> Result<LibraryEntry, String> {
    let (mut content, (width, height), duration, ext) = inspect(part)?;
    let size = std::fs::metadata(part).map_err(|e| explain(&e))?.len();
    std::fs::create_dir_all(folder).map_err(|e| explain(&e))?;
    let target = (0..1000)
        .map(|n| folder.join(if n == 0 { format!("{}.{ext}", item.id) } else { format!("{}-{n}.{ext}", item.id) }))
        .find(|p| !p.exists())
        .ok_or("The wallpaper folder is full of files with this name.")?;
    let target = match std::fs::rename(part, &target) {
        Ok(()) => target,
        // Managed storage can be on another drive.
        Err(_) => copy_into(part, folder, ext, |_| {}).map_err(|e| e.to_string())?,
    };
    match &mut content {
        Content::Video { path } | Content::Image { path } => *path = target,
        Content::Procedural { .. } => {}
    }
    Ok(LibraryEntry {
        id: format!("catalog:{}", item.id),
        name: item.title.clone(),
        content,
        source: Source::Catalog { catalog_id: item.id.clone(), author: item.author.clone() },
        width,
        height,
        duration_seconds: duration,
        size_bytes: size,
        favorite: false,
        added_at: now(),
    })
}

fn own_checksum() -> Option<String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(crate::update::program().ok()?).ok()?, &mut hash).ok()?;
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn make_program(part: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::set_permissions(part, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    std::fs::rename(part, target)
}
