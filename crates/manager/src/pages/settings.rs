use super::{header, scroll};
use crate::app::{App, Dialog, Page};
use crate::icons::Icon;
use crate::link::{renderer_path, Phase};
use crate::theme::*;
use crate::widgets::{self, group, row, toggle, Kind};
use egui::*;
use shared::ipc::RendererStatus;
use shared::{format_bytes, BatteryMode, PausePolicy, ScaleMode, FPS_CHOICES};
use storage::ImportMode;

fn named<T: Copy, const N: usize>(all: [T; N], label: impl Fn(T) -> &'static str) -> Vec<(T, String)> {
    all.into_iter().map(|v| (v, label(v).to_owned())).collect()
}

impl App {
    pub fn settings_page(&mut self, ui: &mut Ui) {
        header(ui, "Settings", "", |_| {});
        scroll(ui, "settings", |ui| {
            ui.set_max_width(ui.available_width().min(820.0));
            ui.spacing_mut().item_spacing.y = 16.0;
            self.display_settings(ui);
            self.playback_settings(ui);
            self.performance(ui);
            self.startup_settings(ui);
            self.catalog_settings(ui);
            self.storage_settings(ui);
            self.interface_settings(ui);
        self.update_settings(ui);
            let text = format!("Rusted BG {}. Settings are kept in {}", shared::APP_VERSION, self.paths.config.display());
            widgets::label(ui, text, meta(), MUTED);
            if widgets::button(ui, None, "Licences", Kind::Secondary).clicked() {
                let file = self.paths.data.join("LICENSES.txt");
                let opened = std::fs::write(&file, crate::licenses::text()).map_err(anyhow::Error::from).and_then(|()| platform::install::open_file(&file));
                if let Err(e) = opened {
                    self.toast_error(ui.ctx(), format!("The licences could not be opened: {e:#}"));
                }
            }
        });
    }

    fn display_settings(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        group(ui, "Monitors", |ui| {
            let monitors = self.monitor_options();
            row(ui, "Apply wallpapers to", "Choosing one monitor keeps the wallpapers on the others.", |ui| {
                if widgets::dropdown(ui, "Apply wallpapers to", &mut self.settings.target_monitor, &monitors, 260.0) {
                    self.settings_changed(&ctx);
                }
            });
            row(ui, "Fit", "How videos and pictures with another shape fill the screen.", |ui| {
                if widgets::dropdown(ui, "Fit", &mut self.settings.scale_mode, &named(ScaleMode::ALL, |m| m.label()), 160.0) {
                    self.scale_changed(&ctx);
                }
            });
            if !self.session.assignments.is_empty() {
                let current: Vec<String> = self.session.assignments.iter().map(|(m, a)| format!("{}: {}", self.monitor_name(m), a.name)).collect();
                row(ui, "Current wallpaper", &current.join("\n"), |ui| {
                    if widgets::button(ui, Some(Icon::Stop), "Stop wallpaper", Kind::Secondary).clicked() {
                        self.clear_wallpaper(&ctx);
                    }
                });
            }
        });
    }

    fn playback_settings(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut changed = false;
        group(ui, "Playback", |ui| {
            row(ui, "Frame rate limit", "30 FPS looks smooth and leaves power for other apps.", |ui| {
                let options: Vec<_> = FPS_CHOICES.iter().map(|f| (*f, format!("{f} FPS"))).collect();
                changed |= widgets::dropdown(ui, "Frame rate limit", &mut self.settings.playback.fps_limit, &options, 160.0);
            });
            let policies = named(PausePolicy::ALL, |p| p.label());
            row(ui, "Pause for other apps", "The wallpaper stops so it cannot slow your apps, and continues on the desktop.", |ui| {
                changed |= widgets::dropdown(ui, "Pause for other apps", &mut self.settings.playback.pause_policy, &policies, 260.0);
            });
            if self.monitors.len() > 1 {
                for monitor in self.monitors.clone() {
                    let mut options = vec![(None, "Same as above".to_owned())];
                    options.extend(policies.iter().map(|(p, n)| (Some(*p), n.clone())));
                    let mut value = self.settings.playback.monitor_policies.get(&monitor.id).copied();
                    row(ui, &format!("Pause on {}", monitor.name), "", |ui| {
                        if widgets::dropdown(ui, &monitor.name, &mut value, &options, 260.0) {
                            changed = true;
                            match value {
                                Some(policy) => self.settings.playback.monitor_policies.insert(monitor.id.clone(), policy),
                                None => self.settings.playback.monitor_policies.remove(&monitor.id),
                            };
                        }
                    });
                }
            }
            row(ui, "On battery", "", |ui| {
                changed |= widgets::dropdown(ui, "On battery", &mut self.settings.playback.battery, &named(BatteryMode::ALL, |b| b.label()), 260.0);
            });
            row(ui, "Low-power mode", "Always draws fewer frames at a lower resolution.", |ui| {
                changed |= toggle(ui, &mut self.settings.playback.low_power, "Low-power mode").changed();
            });
            row(ui, "Hardware video decoding", "Turn this off only if videos show errors. Software decoding is used by itself when needed.", |ui| {
                changed |= toggle(ui, &mut self.settings.playback.hardware_decoding, "Hardware video decoding").changed();
            });
        });
        if changed {
            self.playback_changed(&ctx);
        }
    }

    fn performance(&mut self, ui: &mut Ui) {
        let view = self.link.view();
        group(ui, "Measured performance", |ui| {
            match (&view.phase, &view.status) {
                (Phase::Running, Some(status)) => measurements(ui, status),
                (Phase::Demo, _) => {
                    widgets::label(ui, "Demo mode does not start the wallpaper renderer, so there is nothing to measure.", body(), MUTED);
                }
                (Phase::Failed(e), _) => {
                    widgets::label(ui, e.as_str(), body(), ERROR);
                }
                _ => {
                    widgets::label(ui, "Apply a wallpaper to see what it costs.", body(), MUTED);
                }
            }
            if !matches!(view.phase, Phase::Demo | Phase::Stopped) {
                ui.horizontal(|ui| {
                    if widgets::button(ui, Some(Icon::Refresh), "Restart renderer", Kind::Secondary).clicked() {
                        self.link.restart();
                    }
                });
            }
        });
    }

    fn startup_settings(&mut self, ui: &mut Ui) {
        const START: &str = if cfg!(windows) { "Start with Windows" } else { "Start after signing in" };
        let ctx = ui.ctx().clone();
        group(ui, "Startup", |ui| {
            let help = if self.demo { "Not available in demo mode." } else { "Shows your wallpaper after signing in, without opening this window." };
            let demo = self.demo;
            row(ui, START, help, |ui| {
                ui.add_enabled_ui(!demo, |ui| {
                    if toggle(ui, &mut self.settings.start_with_windows, START).changed() {
                        let path = renderer_path();
                        let command = self.settings.start_with_windows.then_some((path.as_path(), "--restore"));
                        if let Err(e) = platform::autostart::set(command) {
                            self.settings.start_with_windows = !self.settings.start_with_windows;
                            self.toast_error(&ctx, format!("The startup entry could not be changed: {e:#}"));
                        }
                        self.settings_changed(&ctx);
                    }
                });
            });
            row(ui, "Restore previous wallpaper", "Continues with the last wallpaper when Rusted BG starts.", |ui| {
                if toggle(ui, &mut self.settings.restore_wallpaper, "Restore previous wallpaper").changed() {
                    self.settings_changed(&ctx);
                }
            });
        });
    }

    fn catalog_settings(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        group(ui, "Discover catalog", |ui| {
            if self.demo {
                widgets::label(ui, "Demo mode always shows the example catalog from this computer. The fields below are used outside demo mode.", body(), MUTED);
            }
            let mut changed = false;
            row(ui, "GitHub repository", "A public repository, for example https://github.com/owner/name", |ui| {
                changed |= widgets::text_field(ui, "repo-url", &mut self.settings.repo_url, "https://github.com/owner/name", 320.0, None).changed();
            });
            row(ui, "Branch", "", |ui| {
                changed |= widgets::text_field(ui, "repo-branch", &mut self.settings.repo_branch, "main", 200.0, None).changed();
            });
            row(ui, "Catalog path", "", |ui| {
                changed |= widgets::text_field(ui, "repo-path", &mut self.settings.catalog_path, "catalog.json", 200.0, None).changed();
            });
            let editing = ["repo-url", "repo-branch", "repo-path"].iter().any(|id| ctx.memory(|m| m.has_focus(Id::unique(*id))));
            if changed {
                ctx.data_mut(|d| d.insert_temp(Id::unique("repo-edited"), true));
            }
            // Cleaning up while someone types would fight with them, so wait for the end.
            if !editing && ctx.data_mut(|d| d.remove_temp::<bool>(Id::unique("repo-edited"))).unwrap_or(false) {
                self.settings_changed(&ctx);
                self.reload_catalog();
            }
            let (text, tint) = match self.settings.repo() {
                Err(e) => (e.0.to_owned(), ERROR),
                _ if self.demo => (String::new(), MUTED),
                Ok(None) => ("No repository chosen yet.".to_owned(), MUTED),
                Ok(Some(_)) => match (&self.remote.error, &self.remote.data) {
                    _ if self.remote.loading => ("Loading the catalog".to_owned(), MUTED),
                    (Some(e), _) => (e.clone(), ERROR),
                    (None, Some(d)) if d.catalog.skipped.is_empty() => (format!("{} wallpapers", d.catalog.wallpapers.len()), SUCCESS),
                    (None, Some(d)) => (format!("{} wallpapers, {} entries skipped. The first problem: {}", d.catalog.wallpapers.len(), d.catalog.skipped.len(), d.catalog.skipped[0]), MUTED),
                    _ => (String::new(), MUTED),
                },
            };
            if !text.is_empty() {
                widgets::label(ui, text, meta(), tint);
            }
            ui.horizontal(|ui| {
                if widgets::button(ui, Some(Icon::Refresh), "Refresh catalog", Kind::Secondary).clicked() {
                    self.reload_catalog();
                }
                if self.remote.data.is_some() && widgets::button(ui, Some(Icon::Discover), "Open Discover", Kind::Secondary).clicked() {
                    self.go(Page::Discover);
                }
            });
        });
    }

    fn storage_settings(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        group(ui, "Storage", |ui| {
            let folder = self.settings.media_dir(&self.paths);
            row(ui, "Managed storage", &format!("{}\n{} used", folder.display(), format_bytes(self.library.managed_bytes())), |ui| {
                if widgets::button(ui, Some(Icon::Folder), "Change", Kind::Secondary).clicked() {
                    self.jobs.pick_media_folder();
                }
                if self.settings.media_folder.is_some() && widgets::button(ui, None, "Use default", Kind::Secondary).clicked() {
                    self.settings.media_folder = None;
                    self.settings_changed(&ctx);
                }
            });
            row(ui, "When importing", "Copies survive moving or deleting the original. Links save space.", |ui| {
                let modes = [(ImportMode::Copy, "Copy files".to_owned()), (ImportMode::Link, "Link to originals".to_owned())];
                if widgets::dropdown(ui, "When importing", &mut self.settings.import_mode, &modes, 180.0) {
                    self.settings_changed(&ctx);
                }
            });
            let used = self.cache_bytes.map_or("Measuring".to_owned(), format_bytes);
            row(ui, "Cache", &format!("{used} of thumbnails and catalog files"), |ui| {
                if widgets::button(ui, Some(Icon::Trash), "Clear cache", Kind::Secondary).clicked() {
                    self.dialog = Some(Dialog::ClearCache);
                }
            });
            let in_use = format!("{} in use now", format_bytes(self.thumbs.memory() as u64));
            row(ui, "Memory for thumbnails", &in_use, |ui| {
                let options = [32u32, 64, 128, 256].map(|m| (m, format!("{m} MB")));
                if widgets::dropdown(ui, "Memory for thumbnails", &mut self.settings.thumbnail_memory_mb, &options, 120.0) {
                    self.settings_changed(&ctx);
                }
            });
        });
    }

    fn interface_settings(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        group(ui, "Interface", |ui| {
            row(ui, "Size", "In addition to the display scale of the system.", |ui| {
                let options = [0.8f32, 0.9, 1.0, 1.1, 1.25, 1.5].map(|s| (s, format!("{:.0}%", s * 100.0)));
                if widgets::dropdown(ui, "Interface size", &mut self.settings.ui_scale, &options, 120.0) {
                    self.settings_changed(&ctx);
                    ctx.set_zoom_factor(self.settings.ui_scale);
                }
            });
            row(ui, "Reduced motion", "Turns off transitions and moving previews that start by themselves.", |ui| {
                if toggle(ui, &mut self.settings.reduced_motion, "Reduced motion").changed() {
                    set_reduced_motion(&ctx, self.settings.reduced_motion);
                    self.settings_changed(&ctx);
                }
            });
            row(ui, "Preview on hover", "Plays a wallpaper after the pointer rests on it.", |ui| {
                if toggle(ui, &mut self.settings.hover_previews, "Preview on hover").changed() {
                    self.settings_changed(&ctx);
                }
            });
        });
    }
}

fn measurements(ui: &mut Ui, status: &RendererStatus) {
    let gpu = status.gpu_percent.map_or("Not available".to_owned(), |g| format!("{g:.1}%"));
    let startup = status.startup_ms.map_or("Waiting".to_owned(), |ms| format!("{ms:.0} ms"));
    let facts = [("Processor", format!("{:.1}%", status.cpu_percent)), ("Graphics", gpu), ("Memory", format!("{:.0} MB", status.ram_mb)), ("First picture after", startup)];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 32.0;
        for (name, value) in facts {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(Label::new(RichText::new(value).font(section()).color(TEXT)).extend());
                ui.add(Label::new(RichText::new(name).font(meta()).color(MUTED)).extend());
            });
        }
    });
    for output in &status.outputs {
        let name = status.monitors.iter().find(|m| m.id == output.monitor_id).map_or("Monitor", |m| m.name.as_str());
        let text = format!(
            "{name}: {}. {:.0} FPS, {:.1} ms between frames, 95% under {:.1} ms, {} of {} frames late",
            output.state.label(),
            output.fps,
            output.frame_ms_avg,
            output.frame_ms_p95,
            output.dropped,
            output.frames + output.dropped
        );
        widgets::label(ui, text, meta(), MUTED);
    }
    widgets::label(ui, format!("{}. The figures cover the renderer process only.", status.desktop_host), meta(), MUTED);
}
