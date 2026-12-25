//! The panel beside the gallery and the large preview.

use super::{discover, library};
use crate::app::{App, Dialog, Download, Moving, Page};
use crate::icons::Icon;
use crate::theme::*;
use crate::thumbs::{Size, Thumb};
use crate::widgets::{self, Kind};
use catalog::Item;
use egui::*;
use shared::{format_bytes, format_duration, Content, ScaleMode};
use storage::{LibraryEntry, Source};

#[derive(Clone, PartialEq, Debug)]
pub enum Subject {
    /// Id of a library entry.
    Entry(String),
    /// Id of a catalog item.
    Item(String),
}

fn fact(ui: &mut Ui, name: &str, value: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(96.0, 18.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, name, meta(), MUTED);
        let galley = widgets::elided(ui, value, meta(), TEXT, ui.available_width());
        let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x, 18.0), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{name}: {value}")));
        let cut = galley.elided;
        ui.painter().galley(rect.left_center() - vec2(0.0, galley.size().y / 2.0), galley, TEXT);
        if cut {
            widgets::tooltip(response, value);
        }
    });
}

impl App {
    fn artwork(&mut self, subject: &Subject, size: Size) -> Option<(String, Thumb, Option<Moving>)> {
        match subject {
            Subject::Entry(id) => {
                let entry = self.library.get(id)?.clone();
                let moving = if entry.missing() { None } else { library::moving(&entry) };
                Some((entry.name.clone(), self.thumbs.entry(&entry, size), moving))
            }
            Subject::Item(id) => {
                let item = self.item(id)?.clone();
                let thumb = self.thumbs.remote(&self.jobs, item.thumbnail_url.as_ref(), size);
                Some((item.title, thumb, item.preview_url.map(Moving::Remote)))
            }
        }
    }

    pub fn details(&mut self, ui: &mut Ui) {
        let Some(subject) = self.selected.clone() else {
            self.panel = false;
            return;
        };
        let Some((name, thumb, moving)) = self.artwork(&subject, Size::Large) else {
            return self.close_panel();
        };
        let edge = ui.max_rect();
        ui.painter().vline(edge.left() + 0.5, edge.y_range(), Stroke::new(1.0, BORDER));
        ScrollArea::vertical().id_salt("details").auto_shrink([false, false]).show(ui, |ui| {
            Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.horizontal(|ui| {
                    let galley = widgets::elided(ui, &name, section(), TEXT, ui.available_width() - 44.0);
                    ui.label(galley);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, "Close details", MUTED).clicked() {
                            self.close_panel();
                        }
                    });
                });
                self.panel_preview(ui, &subject, thumb, moving);
                match &subject {
                    Subject::Entry(id) => {
                        if let Some(entry) = self.library.get(id).cloned() {
                            self.entry_details(ui, &entry);
                        }
                    }
                    Subject::Item(id) => {
                        if let Some(item) = self.item(id).cloned() {
                            self.item_details(ui, &item);
                        }
                    }
                }
            });
        });
    }

    fn panel_preview(&mut self, ui: &mut Ui, subject: &Subject, thumb: Thumb, moving: Option<Moving>) {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, (width * 9.0 / 16.0).round()), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Open large preview"));
        let play = self.playing && self.dialog.is_none();
        self.art(ui, rect, CornerRadius::same(CARD_RADIUS), thumb, moving.as_ref().filter(|_| play), SIDEBAR);
        if response.has_focus() {
            ui.painter().rect_stroke(rect, CARD_RADIUS, Stroke::new(2.0, ACCENT_HOVER), StrokeKind::Outside);
        }
        let glass = Color32::from_rgba_premultiplied(12, 12, 15, 200);
        if moving.is_some() {
            let area = Rect::from_min_size(rect.left_bottom() + vec2(10.0, -46.0), Vec2::splat(CONTROL));
            let button = ui.interact(area, Id::unique("panel-play"), Sense::click());
            let (icon, name) = if self.playing { (Icon::Pause, "Stop preview") } else { (Icon::Play, "Play preview") };
            if widgets::icon_button_at(ui, icon, name, TEXT, area, button, glass).clicked() {
                self.playing = !self.playing;
            }
        }
        let area = Rect::from_min_size(rect.right_bottom() - vec2(46.0, 46.0), Vec2::splat(CONTROL));
        let expand = ui.interact(area, Id::unique("panel-expand"), Sense::click());
        let expand = widgets::icon_button_at(ui, Icon::Expand, "Large preview", TEXT, area, expand, glass).clicked();
        if expand || response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.dialog = Some(Dialog::Preview(subject.clone()));
        }
    }

    /// Where Apply puts the wallpaper, and how it fits.
    fn apply_options(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let width = ui.available_width();
        let monitors = self.monitor_options();
        widgets::label(ui, "Monitor", meta(), MUTED);
        if widgets::dropdown(ui, "Monitor", &mut self.settings.target_monitor, &monitors, width) {
            self.settings_changed(&ctx);
        }
        widgets::label(ui, "Fit", meta(), MUTED);
        let modes = ScaleMode::ALL.map(|m| (m, m.label()));
        if widgets::segmented(ui, &mut self.settings.scale_mode, &modes) {
            self.scale_changed(&ctx);
        }
    }

    fn entry_details(&mut self, ui: &mut Ui, entry: &LibraryEntry) {
        let ctx = ui.ctx().clone();
        let full = Some(ui.available_width());
        if entry.missing() {
            widgets::notice(ui, Icon::Alert, ERROR, "The file is missing. It may have been moved, renamed or deleted.", None);
        } else {
            self.apply_options(ui);
            let places: Vec<String> = self.session.assignments.iter().filter(|(_, a)| a.wallpaper_id == entry.id).map(|(m, _)| self.monitor_name(m)).collect();
            if !places.is_empty() {
                widgets::label(ui, format!("Applied to {}", places.join(", ")), meta(), SUCCESS);
            }
            if widgets::button_sized(ui, Some(Icon::Monitor), if places.is_empty() { "Apply wallpaper" } else { "Apply again" }, Kind::Primary, full).clicked() {
                self.apply(&ctx, &entry.id);
            }
        }
        ui.horizontal_wrapped(|ui| {
            let (icon, name) = if entry.favorite { (Icon::HeartFilled, "Favorited") } else { (Icon::Heart, "Favorite") };
            if widgets::button(ui, Some(icon), name, Kind::Secondary).clicked() {
                self.toggle_favorite(&ctx, &entry.id);
            }
            if matches!(entry.content, Content::Procedural { .. }) && widgets::button(ui, Some(Icon::Editor), "Edit", Kind::Secondary).clicked() {
                self.editor.open(entry);
                self.go(Page::Editor);
            }
            if entry.source != Source::Builtin {
                if widgets::button(ui, Some(Icon::Pencil), "Rename", Kind::Secondary).clicked() {
                    self.dialog = Some(Dialog::Rename { id: entry.id.clone(), name: entry.name.clone() });
                }
                if widgets::button(ui, Some(Icon::Trash), "Remove", Kind::Danger).clicked() {
                    self.dialog = Some(Dialog::Remove { id: entry.id.clone() });
                }
            }
        });
        ui.add_space(4.0);
        if let Content::Procedural { shader, .. } = &entry.content {
            widgets::label(ui, shader.spec().description, body(), MUTED);
        }
        fact(ui, "Type", entry.content.kind_label());
        fact(ui, "Resolution", &entry.resolution_label());
        if entry.duration_seconds > 0.0 {
            fact(ui, "Duration", &format_duration(entry.duration_seconds));
        }
        if entry.size_bytes > 0 {
            fact(ui, "File size", &format_bytes(entry.size_bytes));
        }
        let source = match &entry.source {
            Source::Catalog { author, .. } if !author.is_empty() => format!("Catalog, by {author}"),
            other => other.label().to_owned(),
        };
        fact(ui, "Source", &source);
        if let Some(path) = entry.content.path() {
            fact(ui, "File", &path.display().to_string());
        }
    }

    fn item_details(&mut self, ui: &mut Ui, item: &Item) {
        let installed = self.library.by_catalog_id(&item.id).is_some_and(|e| !e.missing());
        if installed {
            self.apply_options(ui);
        }
        ui.horizontal_wrapped(|ui| self.download_button(ui, item));
        if let Some(Download::Failed(error)) = self.downloads.get(&item.id) {
            widgets::label(ui, error.as_str(), meta(), ERROR);
        }
        if !item.description.is_empty() {
            widgets::label(ui, item.description.as_str(), body(), MUTED);
        }
        fact(ui, "Author", &item.author);
        fact(ui, "Category", &item.category);
        fact(ui, "Resolution", &discover::resolution(item));
        if item.duration_seconds > 0.0 {
            fact(ui, "Duration", &format_duration(item.duration_seconds));
        }
        fact(ui, "File size", &discover::size(item));
        fact(ui, "Checksum", if item.sha256.is_some() { "Verified after download" } else { "Not provided" });
        if !item.tags.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for tag in &item.tags {
                    if widgets::chip(ui, tag, false).clicked() {
                        self.browse.discover_search = tag.clone();
                        self.browse.category.clear();
                    }
                }
            });
        }
    }

    /// Returns false once closed.
    pub fn large_preview(&mut self, ctx: &Context, subject: &Subject) -> bool {
        let Some((name, thumb, moving)) = self.artwork(subject, Size::Large) else { return false };
        let screen = ctx.content_rect().size();
        let width = (screen.x - 120.0).min((screen.y - 190.0) * 16.0 / 9.0).clamp(320.0, 1280.0);
        let mut open = true;
        let dismissed = widgets::dialog(ctx, "large-preview", width, |ui| {
            ui.horizontal(|ui| {
                let galley = widgets::elided(ui, &name, section(), TEXT, ui.available_width() - 48.0);
                ui.label(galley);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_button(ui, Icon::Close, "Close preview", MUTED).clicked() {
                        open = false;
                    }
                });
            });
            let (rect, _) = ui.allocate_exact_size(vec2(width, (width * 9.0 / 16.0).round()), Sense::hover());
            self.art(ui, rect, CornerRadius::same(CARD_RADIUS), thumb, moving.as_ref(), SIDEBAR);
            ui.horizontal(|ui| match subject {
                Subject::Item(id) => {
                    if let Some(item) = self.item(id).cloned() {
                        self.download_button(ui, &item);
                        if item.preview_url.is_none() {
                            widgets::label(ui, "This wallpaper has no moving preview.", meta(), MUTED);
                        }
                    }
                }
                Subject::Entry(id) => {
                    if widgets::button(ui, Some(Icon::Monitor), "Apply wallpaper", Kind::Primary).clicked() {
                        self.apply(ctx, id);
                    }
                    widgets::label(ui, format!("Applies to: {}", self.target_name()), meta(), MUTED);
                }
            });
        });
        open && !dismissed
    }
}
