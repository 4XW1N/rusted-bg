use super::details::Subject;
use super::{header, matches, scroll, sort_menu, Filter, Sort};
use crate::app::{App, Moving};
use crate::icons::Icon;
use crate::theme::*;
use crate::thumbs::Size;
use crate::widgets::{self, Kind};
use egui::*;
use shared::{format_bytes, format_duration, Content};
use storage::{ImportMode, LibraryEntry, Source};

pub fn moving(entry: &LibraryEntry) -> Option<Moving> {
    match &entry.content {
        Content::Video { path } => Some(Moving::File(path.clone())),
        Content::Procedural { shader, params } => Some(Moving::Shader(*shader, params.clone())),
        Content::Image { .. } => None,
    }
}

impl App {
    pub fn library_page(&mut self, ui: &mut Ui, favorites: bool) {
        let ctx = ui.ctx().clone();
        let detail = if favorites {
            String::new()
        } else {
            format!("{} wallpapers, {} in managed storage", self.library.entries.len(), format_bytes(self.library.managed_bytes()))
        };
        header(ui, if favorites { "Favorites" } else { "Library" }, &detail, |ui| {
            if !favorites && widgets::button(ui, Some(Icon::Import), "Import video", Kind::Primary).clicked() {
                self.jobs.pick_files(true);
            }
            if !favorites && widgets::tooltip(widgets::button(ui, Some(Icon::Image), "Import picture", Kind::Secondary), "Choose pictures instead of videos").clicked() {
                self.jobs.pick_files(false);
            }
            if !favorites {
                let modes = [(ImportMode::Copy, "Copy imports".to_owned()), (ImportMode::Link, "Link originals".to_owned())];
                if widgets::dropdown(ui, "Import mode", &mut self.settings.import_mode, &modes, 150.0) {
                    self.settings_changed(&ctx);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(ui.available_width() - PADDING);
            let search = if favorites { &mut self.browse.favorites_search } else { &mut self.browse.library_search };
            widgets::text_field(ui, "search", search, "Search your wallpapers", 220.0, Some(Icon::Search));
            sort_menu(ui, &mut self.browse.library_sort);
            let filters = [(Filter::All, "All"), (Filter::Mine, "My wallpapers"), (Filter::Downloaded, "Downloaded"), (Filter::Videos, "Videos"), (Filter::Pictures, "Pictures"), (Filter::Procedural, "Procedural")];
            for (filter, name) in filters {
                if widgets::chip(ui, name, self.browse.filter == filter).clicked() {
                    self.browse.filter = filter;
                }
            }
        });
        ui.add_space(12.0);
        if let Some((name, fraction)) = self.importing.clone() {
            ui.horizontal(|ui| {
                widgets::label(ui, format!("Importing {name}"), meta(), MUTED);
                widgets::progress(ui, Some(fraction), 160.0);
            });
            ui.add_space(8.0);
        }

        let search = if favorites { self.browse.favorites_search.clone() } else { self.browse.library_search.clone() };
        let mut shown: Vec<usize> = Vec::new();
        for (index, e) in self.library.entries.iter().enumerate() {
            let kind = match self.browse.filter {
                Filter::All => true,
                Filter::Mine => matches!(e.source, Source::Managed | Source::Linked | Source::Preset),
                Filter::Downloaded => matches!(e.source, Source::Catalog { .. }),
                Filter::Videos => matches!(e.content, Content::Video { .. }),
                Filter::Pictures => matches!(e.content, Content::Image { .. }),
                Filter::Procedural => matches!(e.content, Content::Procedural { .. }),
            };
            if kind && (!favorites || e.favorite) && matches(&search, &[&e.name, e.source.label(), e.content.kind_label()]) {
                shown.push(index);
            }
        }
        let entries = &self.library.entries;
        match self.browse.library_sort {
            Sort::Newest => shown.sort_by_key(|i| std::cmp::Reverse(entries[*i].added_at)),
            Sort::Name => shown.sort_by_key(|i| entries[*i].name.to_lowercase()),
            Sort::Largest => shown.sort_by_key(|i| std::cmp::Reverse(entries[*i].size_bytes)),
        }
        scroll(ui, if favorites { "favorites" } else { "library" }, |ui| {
            if shown.is_empty() {
                self.nothing_here(ui, favorites, &search);
                return;
            }
            widgets::grid(ui, shown.len(), |ui, index, rect| {
                let entry = self.library.entries[shown[index]].clone();
                self.library_card(ui, rect, &entry);
            });
        });
    }

    fn nothing_here(&mut self, ui: &mut Ui, favorites: bool, search: &str) {
        if search.trim().is_empty() && !favorites && self.browse.filter == Filter::Mine {
            let text = "Import a video, or drop files anywhere in this window.";
            if widgets::empty_state(ui, Icon::Video, "Add your own wallpapers", text, Some((Icon::Import, "Import video"))) {
                self.jobs.pick_files(true);
            }
        } else if search.trim().is_empty() && !favorites && self.browse.filter == Filter::Downloaded {
            let text = "Wallpapers you download in Discover appear here.";
            if widgets::empty_state(ui, Icon::Download, "Nothing downloaded yet", text, Some((Icon::Discover, "Open Discover"))) {
                self.go(crate::app::Page::Discover);
            }
        } else if !search.trim().is_empty() || self.browse.filter != Filter::All {
            if widgets::empty_state(ui, Icon::Search, "Nothing matches", "Try another word or show every type.", Some((Icon::Refresh, "Clear filters"))) {
                self.browse.filter = Filter::All;
                let search = if favorites { &mut self.browse.favorites_search } else { &mut self.browse.library_search };
                search.clear();
            }
        } else if favorites {
            let text = "Press the heart on a wallpaper to keep it here.";
            if widgets::empty_state(ui, Icon::Heart, "No favorites yet", text, Some((Icon::Library, "Open library"))) {
                self.go(crate::app::Page::Library);
            }
        } else if widgets::empty_state(ui, Icon::Video, "Your library is empty", "Import a video, or drop files anywhere in this window.", Some((Icon::Import, "Import video"))) {
            self.jobs.pick_files(true);
        }
    }

    pub fn library_card(&mut self, ui: &mut Ui, rect: Rect, entry: &LibraryEntry) {
        let ctx = ui.ctx().clone();
        let missing = entry.missing();
        let mut detail = entry.resolution_label();
        if entry.duration_seconds > 0.0 {
            detail += &format!("  ·  {}", format_duration(entry.duration_seconds));
        }
        let subject = Subject::Entry(entry.id.clone());
        let model = widgets::Card {
            id: &entry.id,
            title: &entry.name,
            detail,
            selected: self.selected.as_ref() == Some(&subject),
            badge: if missing {
                Some(("File missing", ERROR, ON_ACCENT))
            } else {
                self.applied(&entry.id).then_some(("Applied", ACCENT, ON_ACCENT))
            },
            favorite: Some(entry.favorite),
            action: None,
            progress: None,
        };
        let thumb = self.thumbs.entry(entry, Size::Card);
        let behind = if model.selected { ACCENT } else { BACKGROUND };
        let hover = ui.interact(rect, Id::unique(("hover", &entry.id)), Sense::hover());
        let play = !missing && self.rests_on(ui, &entry.id, &hover);
        let moving = if play { moving(entry) } else { None };
        let response = widgets::card(ui, rect, &model, |ui, rect, radius| self.art(ui, rect, radius, thumb, moving.as_ref(), behind));
        if response.favorite {
            self.toggle_favorite(&ctx, &entry.id);
        } else if response.card.double_clicked() {
            self.select(&ctx, subject);
            self.apply(&ctx, &entry.id);
        } else if response.card.clicked() {
            self.select(&ctx, subject);
        }
    }
}
