//! Application state and everything around the pages: title bar, sidebar, dialogs, toasts,
//! background events and the actions that change the library or the desktop.

use crate::icons::{self, Icon};
use crate::jobs::{Event, Jobs};
use crate::link::{Link, Phase};
use crate::pages::details::Subject;
use crate::pages::editor::Editor;
use crate::preview::{Preview, ShaderPreview, VideoPreview};
use crate::theme::*;
use crate::thumbs::{Size, Thumb, Thumbs};
use crate::{chrome, demo, widgets, Options};
use catalog::{Fetched, Item};
use egui::*;
use shared::ipc::{Assignment, DesiredState, OutputState};
use shared::{Content, MonitorInfo, ProcParams, ShaderId, ALL_MONITORS};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use storage::{Library, LibraryEntry, Paths, RemoveOutcome, Session, Settings};
use tokio_util::sync::CancellationToken;
use url::Url;

const PREVIEW_LIMIT: usize = 40 << 20;
const HOVER_DELAY: f64 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Discover,
    Library,
    Favorites,
    Editor,
    Settings,
}

impl Page {
    const ALL: [(Page, Icon, &'static str); 5] = [
        (Page::Library, Icon::Library, "Library"),
        (Page::Discover, Icon::Discover, "Discover"),
        (Page::Favorites, Icon::Heart, "Favorites"),
        (Page::Editor, Icon::Editor, "Editor"),
        (Page::Settings, Icon::Settings, "Settings"),
    ];
}

pub enum Download {
    Active { done: u64, total: Option<u64>, speed: f64, cancel: CancellationToken },
    Failed(String),
}

pub enum Dialog {
    Rename { id: String, name: String },
    Remove { id: String },
    Preview(Subject),
    SavePreset { name: String },
    ClearCache,
}

struct Toast {
    text: String,
    error: bool,
    until: f64,
}

#[derive(Default)]
pub struct Remote {
    pub url: Option<Url>,
    pub data: Option<Fetched>,
    pub loading: bool,
    pub error: Option<String>,
}

/// What a moving preview shows.
#[derive(Clone)]
pub enum Moving {
    File(PathBuf),
    Remote(Url),
    Shader(ShaderId, ProcParams),
}

struct Removal {
    id: String,
    deadline: f64,
}

pub struct App {
    pub paths: Paths,
    pub demo: bool,
    demo_url: Option<Url>,
    pub settings: Settings,
    pub library: Library,
    pub session: Session,
    pub link: Link,
    pub jobs: Jobs,
    pub thumbs: Thumbs,
    pub video: VideoPreview,
    pub shaders: ShaderPreview,
    pub monitors: Vec<MonitorInfo>,
    monitors_checked: f64,
    pub page: Page,
    toasts: Vec<Toast>,
    pub dialog: Option<Dialog>,
    pub importing: Option<(String, f32)>,
    pub remote: Remote,
    pub downloads: HashMap<String, Download>,
    assets: HashMap<Url, Option<Result<PathBuf, String>>>,
    pub browse: crate::pages::Browse,
    pub selected: Option<Subject>,
    pub panel: bool,
    open_panel_at: Option<f64>,
    /// The preview in the details panel is playing.
    pub playing: bool,
    hover: Option<(String, f64)>,
    hover_seen: bool,
    pub editor: Editor,
    pub cache_bytes: Option<u64>,
    save_settings_at: Option<f64>,
    removals: Vec<Removal>,
    pub updates: crate::update::Updates,
    capture: Option<PathBuf>,
    frames: u64,
}

pub fn window_icon() -> IconData {
    let (rgba, side) = icons::rasterize(Icon::Logo, 64);
    IconData { rgba, width: side, height: side }
}

pub fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: Paths, options: Options) -> anyhow::Result<Self> {
        let ctx = &cc.egui_ctx;
        install(ctx);
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) {
                chrome::install(handle.hwnd.get(), ctx, (1280.0, 800.0));
            }
        }
        let state = cc.wgpu_render_state.as_ref().ok_or_else(|| anyhow::anyhow!("{} is not available", crate::GRAPHICS))?;
        let settings = Settings::load(&paths);
        let library = Library::load(&paths);
        let session = Session::load(&paths);
        let jobs = Jobs::new(ctx.clone(), paths.catalog_cache())?;
        let link = Link::start(ctx.clone(), options.demo);
        link.adopt(
            DesiredState { assignments: session.assignments.clone(), playback: settings.playback.clone(), paused: session.paused },
            settings.restore_wallpaper && !session.assignments.is_empty(),
        );
        let demo_url = if options.demo { demo::start_server(&jobs.runtime) } else { None };
        let page = options.page.as_deref().and_then(|name| Page::ALL.iter().find(|(_, _, n)| n.eq_ignore_ascii_case(name)));
        let mut app = Self {
            thumbs: Thumbs::new(ctx, paths.thumbs()),
            shaders: ShaderPreview::new(state),
            video: VideoPreview::default(),
            demo: options.demo,
            demo_url,
            editor: Editor::new(&library),
            library,
            session,
            link,
            jobs,
            monitors: platform::monitors::list(),
            monitors_checked: 0.0,
            page: page.map_or(Page::Library, |p| p.0),
            toasts: Vec::new(),
            dialog: None,
            importing: None,
            remote: Remote::default(),
            downloads: HashMap::new(),
            assets: HashMap::new(),
            browse: Default::default(),
            selected: None,
            panel: false,
            open_panel_at: None,
            playing: false,
            hover: None,
            hover_seen: false,
            cache_bytes: None,
            save_settings_at: None,
            removals: Vec::new(),
            updates: Default::default(),
            capture: options.capture,
            frames: 0,
            settings,
            paths,
        };
        set_reduced_motion(ctx, app.settings.reduced_motion);
        ctx.set_zoom_factor(app.settings.ui_scale);
        app.reload_catalog();
        app.measure_cache();
        crate::update::clean(&app.paths.downloads());
        Ok(app)
    }

    // ---- Messages ----------------------------------------------------------------------

    pub fn toast(&mut self, ctx: &Context, text: impl Into<String>) {
        self.push_toast(ctx, text.into(), false);
    }
    pub fn toast_error(&mut self, ctx: &Context, text: impl Into<String>) {
        self.push_toast(ctx, text.into(), true);
    }
    fn push_toast(&mut self, ctx: &Context, text: String, error: bool) {
        if error {
            log::warn!("{text}");
        }
        self.toasts.retain(|t| t.text != text);
        if self.toasts.len() >= 4 {
            self.toasts.remove(0);
        }
        self.toasts.push(Toast { text, error, until: now(ctx) + if error { 9.0 } else { 4.0 } });
        ctx.request_repaint();
    }

    fn save_library(&mut self, ctx: &Context) {
        if let Err(e) = self.library.save(&self.paths) {
            self.toast_error(ctx, format!("The library could not be saved: {e:#}"));
        }
    }

    /// Call after changing `settings`; they are written shortly afterwards.
    pub fn settings_changed(&mut self, ctx: &Context) {
        self.settings = std::mem::take(&mut self.settings).sanitized();
        self.save_settings_at = Some(now(ctx) + 0.4);
        ctx.request_repaint_after(Duration::from_millis(450));
    }

    pub fn playback_changed(&mut self, ctx: &Context) {
        self.settings_changed(ctx);
        self.link.set(self.desired());
    }

    // ---- Wallpaper on the desktop --------------------------------------------------------

    fn desired(&self) -> DesiredState {
        DesiredState { assignments: self.session.assignments.clone(), playback: self.settings.playback.clone(), paused: self.session.paused }
    }

    fn push_session(&mut self, ctx: &Context) {
        if let Err(e) = self.session.save(&self.paths) {
            self.toast_error(ctx, format!("The current wallpaper could not be remembered: {e:#}"));
        }
        self.link.set(self.desired());
    }

    pub fn target_name(&self) -> String {
        self.monitor_name(&self.settings.target_monitor)
    }

    pub fn monitor_name(&self, id: &str) -> String {
        if id == ALL_MONITORS {
            return "All monitors".into();
        }
        self.monitors.iter().find(|m| m.id == id).map_or("Disconnected monitor".into(), |m| m.name.clone())
    }

    pub fn monitor_options(&self) -> Vec<(String, String)> {
        let mut options = vec![(ALL_MONITORS.to_owned(), "All monitors".to_owned())];
        options.extend(self.monitors.iter().map(|m| (m.id.clone(), format!("{}  ({} × {})", m.name, m.width, m.height))));
        if !options.iter().any(|(id, _)| *id == self.settings.target_monitor) {
            options.push((self.settings.target_monitor.clone(), "Disconnected monitor".into()));
        }
        options
    }

    pub fn apply(&mut self, ctx: &Context, id: &str) {
        let Some(entry) = self.library.get(id).cloned() else { return };
        if entry.missing() {
            return self.toast_error(ctx, format!("The file of “{}” is missing. It may have been moved or deleted.", entry.name));
        }
        self.apply_content(ctx, entry.id, entry.name, entry.content);
    }

    pub fn apply_content(&mut self, ctx: &Context, wallpaper_id: String, name: String, content: Content) {
        let target = self.settings.target_monitor.clone();
        if target != ALL_MONITORS && !self.monitors.iter().any(|m| m.id == target) {
            return self.toast_error(ctx, "The selected monitor is not connected. Choose another one in Settings.");
        }
        if target == ALL_MONITORS {
            self.session.assignments.clear();
        }
        let place = self.target_name();
        let assignment = Assignment { wallpaper_id, name: name.clone(), content, scale: self.settings.scale_mode };
        self.session.assignments.insert(target, assignment);
        self.session.paused = false;
        self.push_session(ctx);
        if self.demo {
            self.toast(ctx, format!("“{name}” selected. Demo mode leaves your real desktop unchanged."));
        } else {
            self.toast(ctx, format!("“{name}” applied to {}", place.replacen("All", "all", 1)));
        }
    }

    pub fn clear_wallpaper(&mut self, ctx: &Context) {
        self.session.assignments.clear();
        self.session.paused = false;
        self.push_session(ctx);
        self.toast(ctx, if cfg!(windows) { "Live wallpaper stopped. Your Windows wallpaper is back." } else { "Live wallpaper stopped. Your normal wallpaper is back." });
    }

    /// Where a library entry is applied: a short label for its badge.
    pub fn applied(&self, id: &str) -> bool {
        self.session.assignments.values().any(|a| a.wallpaper_id == id)
    }

    /// The scale mode also changes wallpapers that are already on the desktop.
    pub fn scale_changed(&mut self, ctx: &Context) {
        for assignment in self.session.assignments.values_mut() {
            assignment.scale = self.settings.scale_mode;
        }
        self.settings_changed(ctx);
        self.push_session(ctx);
    }

    // ---- Library -------------------------------------------------------------------------

    pub fn import(&mut self, files: Vec<PathBuf>) {
        for file in files {
            self.jobs.import(file, self.settings.import_mode, self.settings.media_dir(&self.paths));
        }
    }

    pub fn toggle_favorite(&mut self, ctx: &Context, id: &str) {
        if let Some(entry) = self.library.get_mut(id) {
            entry.favorite = !entry.favorite;
            self.save_library(ctx);
        }
    }

    pub fn add_entry(&mut self, ctx: &Context, entry: LibraryEntry) {
        self.library.upsert(entry);
        self.save_library(ctx);
    }

    fn remove(&mut self, ctx: &Context, id: String) {
        self.playing = false;
        self.panel = false;
        self.selected = None;
        if self.applied(&id) {
            self.session.assignments.retain(|_, a| a.wallpaper_id != id);
            self.push_session(ctx);
        }
        // Playback needs a moment to let go of the file.
        self.removals.push(Removal { id, deadline: now(ctx) + 6.0 });
    }

    fn finish_removals(&mut self, ctx: &Context) {
        for removal in std::mem::take(&mut self.removals) {
            let Some(name) = self.library.get(&removal.id).map(|e| e.name.clone()) else { continue };
            let folders = [self.settings.media_dir(&self.paths), self.paths.default_media()];
            match self.library.remove(&removal.id, &folders) {
                Ok(outcome) => {
                    self.save_library(ctx);
                    let what = if outcome == RemoveOutcome::FileDeleted { "and its managed copy were" } else { "was" };
                    self.toast(ctx, format!("“{name}” {what} removed"));
                }
                Err(_) if now(ctx) < removal.deadline => {
                    self.removals.push(removal);
                    ctx.request_repaint_after(Duration::from_millis(300));
                }
                Err(e) => self.toast_error(ctx, format!("“{name}” could not be removed: {e:#}")),
            }
        }
    }

    pub fn cache_folders(&self) -> Vec<PathBuf> {
        vec![self.paths.thumbs(), self.paths.catalog_cache()]
    }
    pub fn measure_cache(&self) {
        self.jobs.measure_cache(self.cache_folders());
    }

    // ---- Catalog -------------------------------------------------------------------------

    /// Reads the catalog again. Shows the cached copy until the answer arrives.
    pub fn reload_catalog(&mut self) {
        let target = if self.demo {
            self.demo_url.clone().map(|u| (u, None))
        } else {
            match self.settings.repo() {
                Ok(Some(repo)) => Url::parse(&repo.catalog_url()).ok().map(|u| (u, Some(repo.release_base()))),
                Ok(None) => None,
                Err(e) => {
                    self.remote = Remote { error: Some(e.0.to_owned()), ..Default::default() };
                    return;
                }
            }
        };
        let Some((url, base)) = target else {
            self.remote = Remote::default();
            return;
        };
        if self.remote.url.as_ref() != Some(&url) {
            let data = self.jobs.client.cached(&url, base.as_deref());
            self.remote = Remote { url: Some(url.clone()), data, ..Default::default() };
        }
        self.remote.loading = true;
        self.remote.error = None;
        self.assets.retain(|_, a| !matches!(a, Some(Err(_))));
        self.thumbs.retry_failed();
        self.jobs.fetch_catalog(url, base);
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.remote.data.as_ref()?.catalog.wallpapers.iter().find(|i| i.id == id)
    }

    pub fn download(&mut self, ctx: &Context, id: &str) {
        if matches!(self.downloads.get(id), Some(Download::Active { .. })) || self.library.by_catalog_id(id).is_some_and(|e| !e.missing()) {
            return;
        }
        let Some(item) = self.item(id).cloned() else {
            return self.toast_error(ctx, "This wallpaper is no longer in the catalog.");
        };
        let cancel = self.jobs.download(&item, self.paths.downloads(), self.settings.media_dir(&self.paths));
        let total = (item.size_bytes > 0).then_some(item.size_bytes);
        self.downloads.insert(item.id, Download::Active { done: 0, total, speed: 0.0, cancel });
    }

    pub fn cancel_download(&mut self, id: &str) {
        if let Some(Download::Active { cancel, .. }) = self.downloads.get(id) {
            cancel.cancel();
        }
    }

    // ---- Background events ----------------------------------------------------------------

    fn handle(&mut self, ctx: &Context, event: Event) {
        match event {
            Event::Catalog(result) => {
                self.remote.loading = false;
                match result {
                    Ok(fetched) => {
                        for skipped in &fetched.catalog.skipped {
                            log::warn!("catalog entry skipped: {skipped}");
                        }
                        self.remote.data = Some(fetched);
                        self.remote.error = None;
                    }
                    Err(e) => self.remote.error = Some(e.to_string()),
                }
            }
            Event::Asset(url, result) => {
                self.assets.insert(url, Some(result));
            }
            Event::Importing { name, fraction } => self.importing = Some((name, fraction)),
            Event::Imported(result) => {
                self.importing = None;
                match result {
                    Ok(entry) => {
                        self.toast(ctx, format!("“{}” added to your library", entry.name));
                        self.add_entry(ctx, *entry);
                    }
                    Err(e) => self.toast_error(ctx, e),
                }
            }
            Event::Progress { id, done, total, speed } => {
                if let Some(Download::Active { done: d, total: t, speed: s, .. }) = self.downloads.get_mut(&id) {
                    (*d, *s) = (done, speed);
                    *t = total.or(*t);
                }
            }
            Event::Downloaded { id, result } => {
                self.downloads.remove(&id);
                match result {
                    Ok(entry) => {
                        self.toast(ctx, format!("“{}” is in your library", entry.name));
                        self.add_entry(ctx, *entry);
                    }
                    Err(None) => self.toast(ctx, "Download cancelled"),
                    Err(Some(e)) => {
                        self.toast_error(ctx, format!("Download failed: {e}"));
                        self.downloads.insert(id, Download::Failed(e));
                    }
                }
            }
            Event::Picked(files) => self.import(files),
            Event::MediaFolder(folder) => {
                self.settings.media_folder = Some(folder);
                self.settings_changed(ctx);
                self.toast(ctx, "New imports and downloads go to the chosen folder. Existing files stay where they are.");
            }
            Event::CacheSize(bytes) => self.cache_bytes = Some(bytes),
            Event::UpdateChecked(result) => self.update_checked(result),
            Event::UpdateProgress(share) => self.update_progress(share),
            Event::UpdateDownloaded(result) => self.update_downloaded(ctx, result),
            Event::CacheCleared(bytes) => {
                self.toast(ctx, format!("{} of cached files deleted", shared::format_bytes(bytes)));
                self.measure_cache();
            }
        }
    }

    // ---- Artwork --------------------------------------------------------------------------

    /// Reports whether the pointer has rested on a card long enough to play its preview.
    pub fn rests_on(&mut self, ui: &Ui, key: &str, response: &Response) -> bool {
        if !response.contains_pointer() || !self.settings.hover_previews || self.settings.reduced_motion {
            return false;
        }
        self.hover_seen = true;
        let time = now(ui.ctx());
        if self.hover.as_ref().is_none_or(|(k, _)| k != key) {
            self.hover = Some((key.to_owned(), time));
        }
        let rested = time - self.hover.as_ref().map_or(time, |h| h.1);
        if rested < HOVER_DELAY {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(HOVER_DELAY - rested + 0.01));
            return false;
        }
        !self.playing && self.dialog.is_none()
    }

    /// Paints a still picture and, when `moving` is given, the live preview above it.
    pub fn art(&mut self, ui: &Ui, rect: Rect, radius: CornerRadius, thumb: Thumb, moving: Option<&Moving>, behind: Color32) {
        match thumb {
            Thumb::Ready(texture) => widgets::cover_image(ui, texture.id(), texture.resolution_vec2(), rect, radius, Color32::WHITE),
            Thumb::Loading => widgets::skeleton(ui, rect, radius),
            Thumb::Failed => {
                ui.painter().rect_filled(rect, radius, SURFACE);
                icons::paint(ui, Icon::Image, rect, 28.0, MUTED);
            }
        }
        // Nothing moves while the window is in the background.
        let Some(moving) = moving.filter(|_| self.capture.is_some() || ui.input(|i| i.focused)) else { return };
        let file = match moving {
            Moving::Shader(shader, params) => {
                self.shaders.show(ui, rect, *shader, params, true);
                if radius.nw > 0 {
                    // Square lower corners meet the card's text area.
                    let round = if radius.sw > 0 { rect } else { rect.with_max_y(rect.bottom() + 40.0) };
                    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    widgets::mask_corners(&painter, round, radius.nw as f32, behind);
                }
                return;
            }
            Moving::File(path) => Ok(path.clone()),
            Moving::Remote(url) => match self.assets.get(url) {
                Some(Some(Ok(path))) => Ok(path.clone()),
                Some(Some(Err(e))) => Err(Some(e.clone())),
                Some(None) => Err(None),
                None => {
                    self.assets.insert(url.clone(), None);
                    self.jobs.fetch_asset(url.clone(), PREVIEW_LIMIT);
                    Err(None)
                }
            },
        };
        let preview = match file {
            Ok(path) => self.video.show(ui.ctx(), &path),
            Err(None) => Preview::Loading,
            Err(Some(e)) => Preview::Failed(e),
        };
        match preview {
            Preview::Frame(texture) => widgets::cover_image(ui, texture.id(), texture.resolution_vec2(), rect, radius, Color32::WHITE),
            Preview::Loading => {
                let bar = Rect::from_min_max(pos2(rect.left() + 1.0, rect.bottom() - 4.0), pos2(rect.right() - 1.0, rect.bottom()));
                widgets::progress_at(ui, bar, None);
            }
            Preview::Failed(e) => {
                let galley = ui.painter().layout(e, meta(), TEXT, rect.width() - 24.0);
                let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - galley.size().y - 16.0), rect.max);
                ui.painter().with_clip_rect(rect).rect_filled(strip, 0, Color32::from_black_alpha(210));
                ui.painter().with_clip_rect(rect).galley(strip.min + vec2(12.0, 8.0), galley, TEXT);
            }
        }
    }

    // ---- Selection -------------------------------------------------------------------------

    /// A click selects. The details panel opens a moment later, so that the grid does not
    /// move under the pointer in the middle of a double click.
    pub fn select(&mut self, ctx: &Context, subject: Subject) {
        if self.selected.as_ref() != Some(&subject) {
            self.playing = false;
        }
        self.selected = Some(subject);
        if !self.panel {
            self.open_panel_at = Some(now(ctx) + 0.3);
            ctx.request_repaint_after(Duration::from_millis(310));
        }
    }

    pub fn close_panel(&mut self) {
        self.panel = false;
        self.playing = false;
        self.selected = None;
        self.open_panel_at = None;
    }

    pub fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.close_panel();
        }
    }

    // ---- Shell ------------------------------------------------------------------------------

    fn title_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0, SIDEBAR);
        #[cfg(target_os = "macos")]
        let left = chrome::BUTTONS;
        #[cfg(not(target_os = "macos"))]
        let left = 0.0;
        icons::paint(ui, Icon::Logo, Rect::from_min_size(rect.min + vec2(left + 18.0, 0.0), vec2(26.0, rect.height())), 24.0, Color32::WHITE);
        let name = ui.painter().text(rect.left_center() + vec2(left + 54.0, 0.0), Align2::LEFT_CENTER, "Rusted BG", strong(), TEXT);
        if self.demo {
            widgets::badge(ui, pos2(name.right() + 64.0, rect.center().y - 11.0), "DEMO", SELECTED, ACCENT_HOVER);
        }
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        #[cfg(not(target_os = "macos"))]
        let width = widgets::CAPTION_BUTTON;
        #[cfg(windows)]
        let maximize_hovered = chrome::maximize_hovered();
        #[cfg(target_os = "macos")]
        chrome::drag_area(ui, rect, maximized);
        if cfg!(target_os = "macos") {
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, BORDER));
            return;
        }
        #[cfg(unix)]
        let maximize_hovered = false;
        #[cfg(target_os = "linux")]
        chrome::drag_area(ui, rect.with_max_x(rect.right() - width * 3.0), maximized);
        let button = |ui: &Ui, index: f32, icon: Icon, name: &str, danger: bool, forced: bool| {
            widgets::caption_button(ui, rect, index, icon, name, danger, forced)
        };
        if button(ui, 3.0, Icon::Minimize, "Minimize", false, false) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        let (icon, label) = if maximized { (Icon::Restore, "Restore") } else { (Icon::Maximize, "Maximize") };
        if button(ui, 2.0, icon, label, false, maximize_hovered) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if button(ui, 1.0, Icon::Close, "Close", true, false) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        #[cfg(windows)]
        {
            let scale = ui.ctx().pixels_per_point();
            let x = |index: f32| ((rect.right() - width * index) * scale) as i32;
            chrome::set_regions(chrome::Regions { height: (rect.height() * scale) as i32, buttons_left: x(3.0), maximize: (x(2.0), x(1.0)) });
        }
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, BORDER));
    }

    fn sidebar(&mut self, ui: &mut Ui, open: f32) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        ui.painter().vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, BORDER));
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_space(12.0);
        for (page, icon, name) in Page::ALL {
            let (row, response) = ui.allocate_exact_size(vec2(rect.width(), 42.0), Sense::click());
            let area = row.shrink2(vec2(10.0, 0.0));
            let selected = self.page == page;
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, name));
            let t = ctx.animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
            ui.painter().rect_filled(area, RADIUS, if selected { SELECTED } else { mix(SIDEBAR, HOVER, t) });
            if response.has_focus() {
                ui.painter().rect_stroke(area, RADIUS, Stroke::new(2.0, ACCENT_HOVER), StrokeKind::Inside);
            }
            let ink = if selected { ACCENT_HOVER } else { mix(MUTED, TEXT, t) };
            icons::paint(ui, icon, Rect::from_min_size(area.min, vec2(44.0, 42.0)), 20.0, ink);
            if open > 0.0 {
                let painter = ui.painter().with_clip_rect(area);
                painter.text(area.left_center() + vec2(48.0, 0.0), Align2::LEFT_CENTER, name, strong(), ink.gamma_multiply(open));
            }
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                self.go(page);
            }
            if open < 0.5 {
                widgets::tooltip(response, name);
            }
        }
        let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - if open > 0.5 { 128.0 } else { 104.0 }), rect.max);
        self.update_row(ui, footer.top(), open);
        self.playback_footer(ui, footer, open);
    }

    fn playback_footer(&mut self, ui: &mut Ui, rect: Rect, open: f32) {
        let ctx = ui.ctx().clone();
        let toggle = Rect::from_min_size(rect.min + vec2(14.0, 4.0), Vec2::splat(CONTROL));
        let response = ui.interact(toggle, Id::unique("sidebar-toggle"), Sense::click());
        let name = if self.settings.sidebar_collapsed { "Expand sidebar" } else { "Collapse sidebar" };
        if widgets::icon_button_at(ui, Icon::Sidebar, name, MUTED, toggle, response, Color32::TRANSPARENT).clicked() {
            self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
            self.settings_changed(&ctx);
        }
        ui.painter().hline(rect.x_range(), toggle.bottom() + 6.0, Stroke::new(1.0, BORDER));

        let (title, status, tint) = self.playback_status();
        let active = !self.session.assignments.is_empty();
        let pause = Rect::from_min_size(
            if open > 0.5 { pos2(rect.right() - 48.0, toggle.bottom() + 24.0) } else { pos2(rect.left() + 14.0, toggle.bottom() + 16.0) },
            Vec2::splat(CONTROL),
        );
        if open > 0.5 {
            let picture = Rect::from_min_size(pos2(rect.left() + 14.0, toggle.bottom() + 24.0), vec2(56.0, 36.0));
            let current = self.session.assignments.values().next().cloned();
            match current {
                Some(a) => {
                    let thumb = self.thumbs.content(&a.wallpaper_id, &a.content, Size::Card);
                    self.art(ui, picture, CornerRadius::same(6), thumb, None, SIDEBAR);
                }
                None => {
                    ui.painter().rect(picture, 6, SURFACE, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                    icons::paint(ui, Icon::Monitor, picture, 18.0, MUTED);
                }
            }
            let width = pause.left() - picture.right() - 14.0;
            let galley = widgets::elided(ui, &title, body(), TEXT, width);
            ui.painter().galley(pos2(picture.right() + 10.0, picture.top() - 1.0), galley, TEXT);
            let galley = widgets::elided(ui, &status, meta(), tint, width);
            let place = Rect::from_min_size(pos2(picture.right() + 10.0, picture.top() + 19.0), galley.size());
            ui.painter().galley(place.min, galley, tint);
            let info = ui.interact(place, Id::unique("playback-status"), Sense::hover());
            widgets::tooltip(info, &status);
        }
        let (icon, name) = if self.session.paused { (Icon::Play, "Resume wallpaper") } else { (Icon::Pause, "Pause wallpaper") };
        ui.scope(|ui| {
            if !active {
                ui.disable();
            }
            let response = ui.interact(pause, Id::unique("pause"), if active { Sense::click() } else { Sense::hover() });
            let tint = if active { TEXT } else { BORDER };
            let name = if active { name } else { "Apply a wallpaper first" };
            if widgets::icon_button_at(ui, icon, name, tint, pause, response, SURFACE).clicked() {
                self.session.paused = !self.session.paused;
                self.push_session(&ctx);
            }
        });
    }

    fn playback_status(&self) -> (String, String, Color32) {
        let mut names = self.session.assignments.values().map(|a| a.name.as_str());
        let Some(first) = names.next() else { return ("No wallpaper".into(), "Nothing applied".into(), MUTED) };
        let more = names.count();
        let title = if more > 0 { format!("{first} +{more}") } else { first.to_owned() };
        let view = self.link.view();
        let (status, tint) = match &view.phase {
            _ if self.session.paused => ("Paused".to_owned(), MUTED),
            Phase::Demo => ("Demo only".to_owned(), MUTED),
            Phase::Starting => ("Starting".to_owned(), MUTED),
            Phase::Failed(_) => ("Stopped working".to_owned(), ERROR),
            Phase::Stopped => ("Not running".to_owned(), MUTED),
            Phase::Running => match view.status.as_ref().map(|s| &s.outputs) {
                Some(outputs) if !outputs.is_empty() => {
                    let output = outputs.iter().find(|o| matches!(o.state, OutputState::Failed(_))).unwrap_or(&outputs[0]);
                    let tint = match output.state {
                        OutputState::Playing | OutputState::Static => SUCCESS,
                        OutputState::Failed(_) => ERROR,
                        _ => MUTED,
                    };
                    (output.state.label().to_string(), tint)
                }
                _ => ("Starting".to_owned(), MUTED),
            },
        };
        (title, status, tint)
    }

    /// Problems with the desktop wallpaper, with a way out.
    fn renderer_notice(&mut self, ui: &mut Ui) {
        let view = self.link.view();
        let text = match (&view.phase, &view.status) {
            (Phase::Failed(e), _) => Some(e.clone()),
            (Phase::Running, Some(status)) if !status.attached && !self.session.assignments.is_empty() && status.uptime_seconds > 8.0 => {
                Some(status.desktop_host.clone())
            }
            (Phase::Running, Some(status)) => status.outputs.iter().find_map(|o| match &o.state {
                OutputState::Failed(e) => Some(format!("{}: {e}", o.name)),
                _ => None,
            }),
            _ => None,
        };
        if let Some(text) = text {
            if widgets::notice(ui, Icon::Alert, ERROR, &text, Some("Restart")) {
                self.link.restart();
            }
            ui.add_space(12.0);
        }
    }

    fn toasts(&mut self, ctx: &Context) {
        let time = now(ctx);
        self.toasts.retain(|t| t.until > time);
        let Some(next) = self.toasts.iter().map(|t| t.until).reduce(f64::min) else { return };
        ctx.request_repaint_after(Duration::from_secs_f64(next - time + 0.01));
        let mut dismissed = None;
        Area::new(Id::unique("toasts")).order(Order::Tooltip).anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -24.0)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (index, toast) in self.toasts.iter().enumerate() {
                let frame = Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(RADIUS)
                    .inner_margin(Margin { left: 14, right: 6, top: 6, bottom: 6 })
                    .shadow(ctx.global_style().visuals.popup_shadow);
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (area, _) = ui.allocate_exact_size(vec2(20.0, CONTROL), Sense::hover());
                        let (icon, tint) = if toast.error { (Icon::Alert, ERROR) } else { (Icon::Check, SUCCESS) };
                        icons::paint(ui, icon, area, 17.0, tint);
                        let galley = ui.painter().layout(toast.text.clone(), body(), TEXT, 340.0);
                        let (area, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
                        response.widget_info(|| WidgetInfo::labeled(Role::Status, true, &toast.text));
                        ui.painter().galley(area.min, galley, TEXT);
                        ui.push_id(index, |ui| {
                            if widgets::icon_button(ui, Icon::Close, "Dismiss", MUTED).clicked() {
                                dismissed = Some(index);
                            }
                        });
                    });
                });
            }
        });
        if let Some(index) = dismissed {
            self.toasts.remove(index);
        }
    }

    fn dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let mut keep = true;
        match &mut dialog {
            Dialog::Rename { id, name } => {
                let mut save = false;
                keep = !widgets::dialog(ctx, "rename", 380.0, |ui| {
                    widgets::label(ui, "Rename wallpaper", section(), TEXT);
                    save = name_field(ui, name);
                    save |= confirm_row(ui, &mut keep, "Rename", widgets::Kind::Primary, !name.trim().is_empty());
                }) && keep;
                if save && !name.trim().is_empty() {
                    keep = false;
                    match self.library.rename(id, name) {
                        Ok(()) => self.save_library(ctx),
                        Err(e) => self.toast_error(ctx, e.to_string()),
                    }
                }
            }
            Dialog::Remove { id } => {
                let Some(entry) = self.library.get(id).cloned() else { return };
                let mut confirmed = false;
                keep = !widgets::dialog(ctx, "remove", 420.0, |ui| {
                    widgets::label(ui, format!("Remove “{}”?", entry.name), section(), TEXT);
                    let owned = entry.source.owns_file();
                    let text = match entry.content.path() {
                        Some(path) if owned => format!("This deletes the copy managed by Rusted BG ({}):\n{}", shared::format_bytes(entry.size_bytes), path.display()),
                        Some(path) => format!("Only the library entry is removed. Your original file stays where it is:\n{}", path.display()),
                        None => "This preset is removed from your library.".to_owned(),
                    };
                    widgets::label(ui, text, body(), MUTED);
                    confirmed = confirm_row(ui, &mut keep, if owned { "Delete" } else { "Remove" }, widgets::Kind::Danger, true);
                }) && keep;
                if confirmed {
                    keep = false;
                    self.remove(ctx, id.clone());
                }
            }
            Dialog::SavePreset { name } => {
                let mut save = false;
                keep = !widgets::dialog(ctx, "preset", 380.0, |ui| {
                    widgets::label(ui, "Save as new preset", section(), TEXT);
                    save = name_field(ui, name);
                    save |= confirm_row(ui, &mut keep, "Save", widgets::Kind::Primary, !name.trim().is_empty());
                }) && keep;
                if save && !name.trim().is_empty() {
                    keep = false;
                    self.save_preset(ctx, name.trim());
                }
            }
            Dialog::ClearCache => {
                let mut confirmed = false;
                keep = !widgets::dialog(ctx, "cache", 420.0, |ui| {
                    widgets::label(ui, "Clear cached files?", section(), TEXT);
                    widgets::label(ui, "Thumbnails and the saved copy of the online catalog are deleted and made again when needed. Wallpapers are not affected.", body(), MUTED);
                    confirmed = confirm_row(ui, &mut keep, "Clear cache", widgets::Kind::Primary, true);
                }) && keep;
                if confirmed {
                    keep = false;
                    self.assets.clear();
                    self.jobs.clear_cache(self.cache_folders());
                }
            }
            Dialog::Preview(subject) => {
                let subject = subject.clone();
                keep = self.large_preview(ctx, &subject);
            }
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    fn drop_target(&mut self, ctx: &Context) {
        let (hovering, dropped) = ctx.input(|i| {
            let dropped: Vec<PathBuf> = i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect();
            (!i.raw.hovered_files.is_empty(), dropped)
        });
        if !dropped.is_empty() {
            self.go(Page::Library);
            self.import(dropped);
        }
        if hovering {
            let rect = ctx.content_rect();
            let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("drop-target")));
            painter.rect_filled(rect, 0, Color32::from_black_alpha(180));
            painter.rect_stroke(rect.shrink(24.0), CARD_RADIUS, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            painter.text(rect.center(), Align2::CENTER_CENTER, "Drop videos or pictures to add them", heading(), TEXT);
        }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if self.dialog.is_some() {
            return;
        }
        for (index, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5].into_iter().enumerate() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
                self.go(Page::ALL[index].0);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            ctx.memory_mut(|m| m.request_focus(Id::unique("search")));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::I)) {
            self.jobs.pick_files(true);
        }
        if self.page == Page::Discover && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
            self.reload_catalog();
        }
        if self.panel && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close_panel();
        }
    }

    fn take_capture(&mut self, ctx: &Context) {
        self.frames += 1;
        if self.capture.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
            if now(ctx) > 6.0 {
                let path = self.capture.take().unwrap();
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(move |picture| {
                    let [w, h] = picture.resolution();
                    let bytes: Vec<u8> = picture.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
                    let saved = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgb8);
                    std::process::exit(if saved.is_ok() { 0 } else { 1 });
                })));
            }
        }
    }
}

fn name_field(ui: &mut Ui, name: &mut String) -> bool {
    let response = widgets::text_field(ui, "dialog-name", name, "Name", ui.available_width(), None);
    if !response.has_focus() && !response.lost_focus() && ui.memory(|m| m.focused().is_none()) {
        response.request_focus();
    }
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// Cancel and confirm buttons. Clears `keep` on cancel; returns true on confirm.
fn confirm_row(ui: &mut Ui, keep: &mut bool, name: &str, kind: widgets::Kind, enabled: bool) -> bool {
    let mut confirmed = false;
    ui.add_space(4.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_enabled_ui(enabled, |ui| confirmed = widgets::button(ui, None, name, kind).clicked());
        if widgets::button(ui, None, "Cancel", widgets::Kind::Secondary).clicked() {
            *keep = false;
        }
    });
    confirmed
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        while let Some(event) = self.jobs.next() {
            self.handle(ctx, event);
        }
        let time = now(ctx);
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.link.visible.store(!minimized, std::sync::atomic::Ordering::Relaxed);
        if time - self.monitors_checked > 5.0 && !minimized {
            self.monitors_checked = time;
            self.monitors = platform::monitors::list();
        }
        if self.save_settings_at.is_some_and(|at| time >= at) {
            self.save_settings_at = None;
            if let Err(e) = self.settings.save(&self.paths) {
                self.toast_error(ctx, format!("The settings could not be saved: {e:#}"));
            }
        }
        if self.open_panel_at.is_some_and(|at| time >= at) {
            self.open_panel_at = None;
            self.panel = true;
        }
        if self.capture.is_none() && !self.demo {
            self.check_updates_in_time(ctx);
        }
        if !self.removals.is_empty() {
            self.finish_removals(ctx);
        }
        if minimized {
            self.video.end_frame();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.thumbs.budget_mb = self.settings.thumbnail_memory_mb;
        self.thumbs.begin();
        self.hover_seen = false;
        self.shortcuts(&ctx);
        #[cfg(target_os = "linux")]
        chrome::resize_edges(&ctx);
        let fill = |color| Frame::new().fill(color);
        Panel::top("title-bar").exact_size(TITLE_BAR).show_separator_line(false).resizable(false).frame(fill(SIDEBAR)).show(ui, |ui| self.title_bar(ui));
        let open = ctx.animate_bool_with_time(Id::unique("sidebar"), !self.settings.sidebar_collapsed, ui.style().animation_time);
        let width = egui::lerp(SIDEBAR_NARROW..=SIDEBAR_WIDE, open);
        Panel::left("navigation").exact_size(width).show_separator_line(false).resizable(false).frame(fill(SIDEBAR)).show(ui, |ui| self.sidebar(ui, open));
        if self.panel && matches!(self.page, Page::Discover | Page::Library | Page::Favorites) {
            Panel::right("details").exact_size(360.0).show_separator_line(false).resizable(false).frame(fill(SIDEBAR)).show(ui, |ui| self.details(ui));
        }
        CentralPanel::no_frame().frame(fill(BACKGROUND).inner_margin(Margin { left: PADDING as i8, right: 0, top: 20, bottom: 0 })).show(ui, |ui| {
            // Page content keeps its padding on the right, where the scroll bar also lives.
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - PADDING);
                self.renderer_notice(ui);
            });
            match self.page {
                Page::Discover => self.discover(ui),
                Page::Library => self.library_page(ui, false),
                Page::Favorites => self.library_page(ui, true),
                Page::Editor => self.editor_page(ui),
                Page::Settings => self.settings_page(ui),
            }
        });
        self.dialogs(&ctx);
        self.drop_target(&ctx);
        self.toasts(&ctx);
        if !self.hover_seen {
            self.hover = None;
        }
        self.video.end_frame();
        self.take_capture(&ctx);
    }

    fn on_exit(&mut self) {
        if self.save_settings_at.is_some() {
            let _ = self.settings.save(&self.paths);
        }
    }

    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        BACKGROUND.to_normalized_gamma_f32()
    }
}
