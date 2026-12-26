//! Updates of the program itself: finds a newer release, downloads it, and hands over to its setup.

use crate::app::{now, App};
use crate::icons::{self, Icon};
use crate::theme::*;
use crate::widgets::{self, group, row, toggle, Kind};
use catalog::{Error, Update};
use egui::*;
use std::path::{Path, PathBuf};

const EVERY: f64 = 24.0 * 3600.0;
const PREFIX: &str = "update-";

/// What a release calls the file for this system. `None` where updates come another way.
pub fn file() -> Option<&'static str> {
    if cfg!(windows) {
        Some("rusted-bg.exe")
    } else if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
        Some("Rusted_BG-x86_64.AppImage")
    } else {
        #[cfg(target_os = "macos")]
        if platform::install::bundle().is_some() {
            return Some("Rusted_BG.dmg");
        }
        None
    }
}

#[derive(Default)]
pub enum State {
    #[default]
    Unknown,
    Checking,
    Current,
    CheckFailed(String),
    Available(Update),
    Downloading(Update, f32),
    /// Downloaded and verified, but something still has to finish before the app can close.
    Ready(Update, PathBuf),
    Failed(Update, String),
}

#[derive(Default)]
pub struct Updates {
    pub state: State,
    next: f64,
}

/// The name of the download, without the `.part` it has until it is complete.
pub fn download_name(update: &Update) -> String {
    format!("{PREFIX}{}{}", update.version, if cfg!(windows) { ".exe" } else if cfg!(target_os = "macos") { ".dmg" } else { ".AppImage" })
}

/// Turns the verified download into something that can be started: the setup, or on a Mac the
/// new app beside the old one.
pub fn unpack(part: &Path, target: PathBuf) -> anyhow::Result<PathBuf> {
    #[cfg(unix)]
    std::fs::set_permissions(part, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    std::fs::rename(part, &target)?;
    #[cfg(target_os = "macos")]
    let target = {
        let staged = platform::install::stage(&target);
        let _ = std::fs::remove_file(&target);
        staged?
    };
    Ok(target)
}

/// Starts the new version, which waits for this window to close.
fn start(path: &Path) -> anyhow::Result<()> {
    // A copy that was never installed gets the usual setup, with its choices.
    let mode = if cfg!(target_os = "macos") || crate::setup_is_installed() { "--update" } else { "--setup" };
    #[cfg(target_os = "macos")]
    let path = &platform::install::swap(path)?;
    std::process::Command::new(path).arg(mode).spawn()?;
    Ok(())
}

/// The first steps of a new version on a Mac: the old window closes, and the wallpaper changes to
/// the new program.
#[cfg(target_os = "macos")]
pub fn take_over(window: &str, paths: &storage::Paths) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while platform::SingleInstance::acquire(window).is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    let restarted = crate::restart::stop_renderer().and_then(|ran| match program() {
        Ok(program) if ran => crate::restart::resume(&program, paths),
        _ => Ok(()),
    });
    if let Err(e) = restarted {
        log::warn!("the wallpaper still runs the old version: {e:#}");
    }
    log::info!("updated to version {}", shared::APP_VERSION);
}

pub fn explain(error: &Error) -> String {
    match error {
        Error::Checksum => "The download was damaged. Try again".into(),
        Error::Invalid(_) | Error::NotFound => "GitHub did not give a usable answer. Try again later".into(),
        other => other.to_string(),
    }
}

/// The file this program was started from; on Linux the AppImage.
pub fn program() -> std::io::Result<PathBuf> {
    #[cfg(windows)]
    return std::env::current_exe();
    #[cfg(not(windows))]
    platform::program_path()
}

/// Deletes the setup files of earlier updates.
pub fn clean(folder: &Path) {
    let own = program().ok();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(PREFIX) && Some(entry.path()) != own {
            // One that is still closing goes next time.
            let _ = std::fs::remove_file(entry.path());
        }
    }
    #[cfg(target_os = "macos")]
    platform::install::clean();
}

impl App {
    /// Looks for a new version at the start and once a day.
    pub fn check_updates_in_time(&mut self, ctx: &Context) {
        let idle = matches!(self.updates.state, State::Unknown | State::Current | State::CheckFailed(_));
        if self.settings.check_updates && idle && now(ctx) >= self.updates.next {
            self.check_updates(ctx);
        }
    }

    fn check_updates(&mut self, ctx: &Context) {
        let Some(file) = file() else { return };
        self.updates.next = now(ctx) + EVERY;
        self.updates.state = State::Checking;
        self.jobs.check_update(file);
    }

    pub fn update_checked(&mut self, result: Result<Option<Update>, String>) {
        self.updates.state = match result {
            Ok(Some(update)) => State::Available(update),
            Ok(None) => State::Current,
            Err(e) => {
                log::warn!("cannot check for updates: {e}");
                State::CheckFailed(e)
            }
        };
    }

    pub fn update_progress(&mut self, share: f32) {
        if let State::Downloading(_, done) = &mut self.updates.state {
            *done = share;
        }
    }

    pub fn update_downloaded(&mut self, ctx: &Context, result: Result<PathBuf, String>) {
        let State::Downloading(update, _) = std::mem::take(&mut self.updates.state) else { return };
        match result {
            Ok(path) => {
                self.updates.state = State::Ready(update, path);
                self.finish_update(ctx);
            }
            Err(e) => {
                self.toast_error(ctx, format!("The update could not be downloaded. {e}"));
                self.updates.state = State::Failed(update, e);
            }
        }
    }

    /// What would be lost if the window closed now.
    fn update_waits_for(&self) -> Option<&'static str> {
        if self.importing.is_some() {
            Some("an import is running")
        } else if self.downloads.values().any(|d| matches!(d, crate::app::Download::Active { .. })) {
            Some("a wallpaper is downloading")
        } else if self.editor.unsaved() {
            Some("the editor has unsaved changes")
        } else {
            None
        }
    }

    /// Starts the new program, which waits for this window to close and then replaces it.
    fn finish_update(&mut self, ctx: &Context) {
        let State::Ready(update, path) = &self.updates.state else { return };
        if let Some(reason) = self.update_waits_for() {
            self.toast(ctx, format!("The update is ready, but {reason}. Choose “Restart to update” afterwards"));
            return;
        }
        match start(path) {
            Ok(_) => ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(e) => {
                log::error!("cannot start {}: {e}", path.display());
                let (update, e) = (update.clone(), format!("{e:#}"));
                self.toast_error(ctx, format!("The update could not be started. {e}"));
                self.updates.state = State::Failed(update, e);
            }
        }
    }

    fn act_on_update(&mut self, ctx: &Context) {
        match &self.updates.state {
            State::Available(update) | State::Failed(update, _) => {
                let update = update.clone();
                // Better known before the download than after it.
                #[cfg(target_os = "macos")]
                if let Err(e) = platform::install::prepare() {
                    log::warn!("cannot update: {e:#}");
                    self.toast_error(ctx, e.to_string());
                    self.updates.state = State::Failed(update, e.to_string());
                    return;
                }
                self.jobs.download_update(self.paths.downloads(), update.clone());
                self.updates.state = State::Downloading(update, 0.0);
            }
            State::Ready(..) => self.finish_update(ctx),
            _ => {}
        }
    }

    /// Text of the button, and the progress while downloading.
    fn update_offer(&self) -> Option<(String, Option<f32>)> {
        match &self.updates.state {
            State::Available(u) => Some((format!("Update to {}", u.version), None)),
            State::Downloading(_, done) => Some((format!("Updating, {:.0}%", done * 100.0), Some(*done))),
            State::Ready(..) => Some(("Restart to update".into(), None)),
            State::Failed(..) => Some(("Try update again".into(), None)),
            _ => None,
        }
    }

    /// The row above the footer of the sidebar. Takes no room when there is nothing to offer.
    pub fn update_row(&mut self, ui: &mut Ui, bottom: f32, open: f32) {
        let Some((text, progress)) = self.update_offer() else { return };
        let ctx = ui.ctx().clone();
        let bar = ui.max_rect();
        let area = Rect::from_min_max(pos2(bar.left() + 10.0, bottom - 50.0), pos2(bar.right() - 10.0, bottom - 8.0));
        let sense = if progress.is_some() { Sense::hover() } else { Sense::click() };
        let response = ui.interact(area, ui.scope_id().with("update"), sense);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, progress.is_none(), &text));
        let t = ctx.animate_bool_with_time(response.id, response.hovered() && progress.is_none(), ui.style().animation_time);
        ui.painter().rect_filled(area, RADIUS, mix(SURFACE, HOVER, t));
        if response.has_focus() {
            ui.painter().rect_stroke(area, RADIUS, Stroke::new(2.0, ACCENT_HOVER), StrokeKind::Inside);
        }
        icons::paint(ui, Icon::Download, Rect::from_min_size(area.min, vec2(44.0, 42.0)), 20.0, ACCENT_HOVER);
        if open > 0.5 {
            ui.painter().with_clip_rect(area).text(area.left_center() + vec2(48.0, 0.0), Align2::LEFT_CENTER, &text, strong(), TEXT);
        }
        if progress.is_some() {
            widgets::progress_at(ui, Rect::from_min_max(pos2(area.left() + 8.0, area.bottom() - 5.0), pos2(area.right() - 8.0, area.bottom() - 2.0)), progress);
        }
        let clicked = response.clicked();
        if open < 0.5 {
            widgets::tooltip(response, &text);
        }
        if clicked {
            self.act_on_update(&ctx);
        }
    }

    pub fn update_settings(&mut self, ui: &mut Ui) {
        if file().is_none() {
            return;
        }
        let ctx = ui.ctx().clone();
        group(ui, "Updates", |ui| {
            let status = match &self.updates.state {
                State::Unknown => format!("You have version {}", shared::APP_VERSION),
                State::Checking => "Checking…".into(),
                State::Current => format!("Version {} is the newest", shared::APP_VERSION),
                State::CheckFailed(e) | State::Failed(_, e) => e.clone(),
                State::Available(u) => format!("Version {} is available ({:.0} MB). You have {}", u.version, (u.size as f64 / 1e6).max(1.0), shared::APP_VERSION),
                State::Downloading(..) => "The app restarts by itself when the download is done".into(),
                State::Ready(..) => "Downloaded and ready to install".into(),
            };
            row(ui, "Version", &status, |ui| match self.update_offer() {
                Some((text, Some(_))) => {
                    widgets::label(ui, &text, body(), MUTED);
                }
                Some((text, None)) => {
                    if widgets::button(ui, Some(Icon::Download), &text, Kind::Primary).clicked() {
                        self.act_on_update(&ctx);
                    }
                }
                None => {
                    let ready = !matches!(self.updates.state, State::Checking);
                    if ui.add_enabled_ui(ready, |ui| widgets::button(ui, Some(Icon::Refresh), "Check now", Kind::Secondary)).inner.clicked() {
                        self.check_updates(&ctx);
                    }
                }
            });
            row(ui, "Look for updates", "Asks GitHub once a day. Nothing is installed until you choose it", |ui| {
                if toggle(ui, &mut self.settings.check_updates, "Look for updates").changed() {
                    self.settings_changed(&ctx);
                }
            });
        });
    }
}
