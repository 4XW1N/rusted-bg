use super::details::Subject;
use super::{header, matches, scroll, sort_menu, Sort};
use crate::app::{App, Download, Moving, Page};
use crate::icons::Icon;
use crate::theme::*;
use crate::thumbs::Size;
use crate::widgets::{self, Kind};
use catalog::{Freshness, Item};
use egui::*;
use shared::format_bytes;

pub fn resolution(item: &Item) -> String {
    if item.width == 0 { "Unknown resolution".into() } else { format!("{} × {}", item.width, item.height) }
}

pub fn size(item: &Item) -> String {
    if item.size_bytes == 0 { "Unknown size".into() } else { format_bytes(item.size_bytes) }
}

fn ago(seconds: u64) -> String {
    match seconds {
        0..=119 => "just now".into(),
        120..=7199 => format!("{} minutes ago", seconds / 60),
        7200..=172_799 => format!("{} hours ago", seconds / 3600),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

impl App {
    pub fn discover(&mut self, ui: &mut Ui) {
        let configured = self.remote.url.is_some();
        let has_data = self.remote.data.is_some();
        header(ui, "Discover", "", |ui| {
            if configured {
                if self.remote.loading {
                    widgets::label(ui, "Refreshing", meta(), MUTED);
                } else if widgets::icon_button(ui, Icon::Refresh, "Refresh catalog", MUTED).clicked() {
                    self.reload_catalog();
                }
            }
            if has_data {
                sort_menu(ui, &mut self.browse.discover_sort);
                widgets::text_field(ui, "search", &mut self.browse.discover_search, "Search the catalog", 240.0, Some(Icon::Search));
            }
        });
        scroll(ui, "discover", |ui| {
            if has_data {
                self.catalog(ui);
            } else if self.remote.loading {
                let rect = ui.allocate_exact_size(vec2(ui.available_width(), 260.0), Sense::hover()).0;
                widgets::skeleton(ui, rect, CornerRadius::same(CARD_RADIUS));
                ui.add_space(16.0);
                widgets::grid(ui, 8, |ui, _, rect| widgets::skeleton(ui, rect, CornerRadius::same(CARD_RADIUS)));
            } else if let Some(error) = self.remote.error.clone() {
                if widgets::empty_state(ui, Icon::CloudOff, "The catalog could not be loaded", &error, Some((Icon::Refresh, "Try again"))) {
                    self.reload_catalog();
                }
                if !self.demo && ui.vertical_centered(|ui| widgets::button(ui, Some(Icon::Settings), "Repository settings", Kind::Secondary).clicked()).inner {
                    self.go(Page::Settings);
                }
            } else {
                self.not_connected(ui);
            }
        });
    }

    /// No repository yet: say so, and show the wallpapers that are really available.
    fn not_connected(&mut self, ui: &mut Ui) {
        let text = "Discover reads wallpapers from a public GitHub repository that you choose. Add its address in Settings to browse and download.";
        if widgets::empty_state(ui, Icon::Discover, "Connect a catalog", text, Some((Icon::Settings, "Choose repository"))) {
            self.go(Page::Settings);
        }
        widgets::label(ui, "Included with Rusted BG", section(), TEXT);
        ui.add_space(8.0);
        let builtin: Vec<_> = self.library.entries.iter().filter(|e| e.source == storage::Source::Builtin).cloned().collect();
        widgets::grid(ui, builtin.len(), |ui, index, rect| self.library_card(ui, rect, &builtin[index]));
    }

    fn catalog(&mut self, ui: &mut Ui) {
        let Some(data) = &self.remote.data else { return };
        let mut items = data.catalog.wallpapers.clone();
        let offline = match (&data.freshness, &self.remote.error) {
            (Freshness::Offline { reason }, _) | (_, Some(reason)) => Some((reason.clone(), data.checked_at)),
            _ => None,
        };
        if let Some((reason, checked)) = offline.filter(|_| !self.remote.loading) {
            let text = format!("Showing the saved catalog from {}. {reason}", ago(storage::now().saturating_sub(checked)));
            if widgets::notice(ui, Icon::CloudOff, MUTED, &text, Some("Try again")) {
                self.reload_catalog();
            }
            ui.add_space(12.0);
        }
        if items.is_empty() {
            widgets::empty_state(ui, Icon::Discover, "This catalog has no wallpapers yet", "Add entries to catalog.json in the repository, then refresh.", None);
            return;
        }
        let searching = !self.browse.discover_search.trim().is_empty();
        if !searching && self.browse.category.is_empty() {
            let featured = items.iter().find(|i| i.featured).unwrap_or(&items[0]).clone();
            self.banner(ui, &featured);
            ui.add_space(16.0);
        }

        let mut categories: Vec<String> = Vec::new();
        for item in &items {
            if !item.category.is_empty() && !categories.contains(&item.category) {
                categories.push(item.category.clone());
            }
        }
        categories.sort();
        if !self.browse.category.is_empty() && !categories.contains(&self.browse.category) {
            self.browse.category.clear();
        }
        ui.horizontal_wrapped(|ui| {
            if widgets::chip(ui, "All", self.browse.category.is_empty()).clicked() {
                self.browse.category.clear();
            }
            for category in &categories {
                if widgets::chip(ui, category, self.browse.category == *category).clicked() {
                    self.browse.category = category.clone();
                }
            }
        });
        ui.add_space(12.0);

        let (search, category) = (&self.browse.discover_search, &self.browse.category);
        items.retain(|i| {
            let tags = i.tags.join(" ");
            (category.is_empty() || i.category == *category) && matches(search, &[&i.title, &i.author, &i.category, &tags, &i.description])
        });
        match self.browse.discover_sort {
            // Maintainers add new wallpapers at the end of the file.
            Sort::Newest => items.reverse(),
            Sort::Name => items.sort_by_key(|i| i.title.to_lowercase()),
            Sort::Largest => items.sort_by_key(|i| std::cmp::Reverse(i.size_bytes)),
        }
        if items.is_empty() {
            if widgets::empty_state(ui, Icon::Search, "Nothing matches", "Try another word or category.", Some((Icon::Refresh, "Show everything"))) {
                self.browse.discover_search.clear();
                self.browse.category.clear();
            }
            return;
        }
        widgets::grid(ui, items.len(), |ui, index, rect| self.catalog_card(ui, rect, &items[index]));
    }

    fn banner(&mut self, ui: &mut Ui, item: &Item) {
        let ctx = ui.ctx().clone();
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, (width * 0.32).clamp(230.0, 340.0)), Sense::hover());
        let thumb = self.thumbs.remote(&self.jobs, item.thumbnail_url.as_ref(), Size::Large);
        self.art(ui, rect, CornerRadius::same(CARD_RADIUS), thumb, None, BACKGROUND);
        let shade = rect.with_max_x(rect.left() + rect.width() * 0.75);
        widgets::scrim(ui, shade, Color32::from_rgba_premultiplied(9, 9, 12, 225), Color32::TRANSPARENT, true);
        widgets::mask_corners(ui.painter(), rect, CARD_RADIUS as f32, BACKGROUND);
        let area = Rect::from_min_max(rect.min + vec2(28.0, 24.0), pos2(rect.left() + (rect.width() * 0.6).min(520.0), rect.bottom() - 24.0));
        // A child, so the content below starts under the banner and not under this text.
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::bottom_up(Align::Min)));
        {
            ui.horizontal(|ui| {
                self.download_button(ui, item);
                if widgets::button(ui, Some(Icon::Play), "Preview", Kind::Secondary).clicked() {
                    self.dialog = Some(crate::app::Dialog::Preview(Subject::Item(item.id.clone())));
                }
            });
            ui.add_space(8.0);
            widgets::label(ui, format!("{}  ·  {}  ·  {}", item.author, resolution(item), size(item)), meta(), MUTED);
            widgets::label(ui, item.description.as_str(), body(), TEXT);
            if widgets::label(ui, item.title.as_str(), heading(), TEXT).interact(Sense::click()).clicked() {
                self.select(&ctx, Subject::Item(item.id.clone()));
            }
        }
    }

    /// Download, progress with cancel, retry or apply, depending on the state.
    pub fn download_button(&mut self, ui: &mut Ui, item: &Item) {
        let ctx = ui.ctx().clone();
        if let Some(entry) = self.library.by_catalog_id(&item.id).filter(|e| !e.missing()) {
            let id = entry.id.clone();
            let applied = self.applied(&id);
            let name = if applied { "Apply again" } else { "Apply" };
            if widgets::button(ui, Some(Icon::Check), name, Kind::Primary).clicked() {
                self.apply(&ctx, &id);
            }
            return;
        }
        match self.downloads.get(&item.id) {
            Some(Download::Active { done, total, speed, cancel }) => {
                let fraction = total.map(|t| *done as f32 / t.max(1) as f32);
                let text = match total {
                    _ if *done == 0 => "Starting".to_owned(),
                    Some(total) => format!("{} of {}, {}/s", format_bytes(*done), format_bytes(*total), format_bytes(*speed as u64)),
                    None => format!("{}, {}/s", format_bytes(*done), format_bytes(*speed as u64)),
                };
                if widgets::button(ui, Some(Icon::Close), "Cancel", Kind::Secondary).clicked() {
                    cancel.cancel();
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add(Label::new(RichText::new(text).font(meta()).color(TEXT)).extend());
                    widgets::progress(ui, fraction.filter(|_| *done > 0), 190.0);
                });
            }
            Some(Download::Failed(_)) => {
                if widgets::button(ui, Some(Icon::Refresh), "Retry download", Kind::Primary).clicked() {
                    self.download(&ctx, &item.id);
                }
            }
            None => {
                if widgets::button(ui, Some(Icon::Download), "Download", Kind::Primary).clicked() {
                    self.download(&ctx, &item.id);
                }
            }
        }
    }

    fn catalog_card(&mut self, ui: &mut Ui, rect: Rect, item: &Item) {
        let ctx = ui.ctx().clone();
        let entry = self.library.by_catalog_id(&item.id).filter(|e| !e.missing()).map(|e| e.id.clone());
        let subject = Subject::Item(item.id.clone());
        let state = self.downloads.get(&item.id);
        let (progress, detail, action) = match state {
            Some(Download::Active { done, total, speed, .. }) => (
                Some(total.filter(|_| *done > 0).map(|t| *done as f32 / t.max(1) as f32)),
                format!("{}  ·  {}/s", format_bytes(*done), format_bytes(*speed as u64)),
                Some((Icon::Close, "Cancel download")),
            ),
            Some(Download::Failed(_)) => (None, "Download failed".to_owned(), Some((Icon::Refresh, "Retry download"))),
            None => (
                None,
                format!("{}  ·  {}  ·  {}", item.author, resolution(item), size(item)),
                if entry.is_some() { Some((Icon::Check, "Apply")) } else { Some((Icon::Download, "Download")) },
            ),
        };
        let badge = match &entry {
            Some(id) if self.applied(id) => Some(("Applied", ACCENT, ON_ACCENT)),
            Some(_) => Some(("Installed", SURFACE, SUCCESS)),
            None => None,
        };
        let active = progress.is_some();
        let key = format!("item:{}", item.id);
        let model = widgets::Card { id: &key, title: &item.title, detail, selected: self.selected.as_ref() == Some(&subject), badge, favorite: None, action, progress };
        let thumb = self.thumbs.remote(&self.jobs, item.thumbnail_url.as_ref(), Size::Card);
        let hover = ui.interact(rect, Id::unique(("hover", &key)), Sense::hover());
        let moving = if self.rests_on(ui, &key, &hover) { item.preview_url.clone().map(Moving::Remote) } else { None };
        let response = widgets::card(ui, rect, &model, |ui, rect, radius| self.art(ui, rect, radius, thumb, moving.as_ref(), BACKGROUND));
        if response.action {
            match &entry {
                Some(id) => self.apply(&ctx, id),
                None if active => self.cancel_download(&item.id),
                None => self.download(&ctx, &item.id),
            }
        } else if response.card.double_clicked() {
            self.select(&ctx, subject);
            match &entry {
                Some(id) => self.apply(&ctx, id),
                None => self.toast(&ctx, "Download this wallpaper first, then apply it."),
            }
        } else if response.card.clicked() {
            self.select(&ctx, subject);
        }
    }
}
