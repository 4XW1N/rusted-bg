pub mod details;
mod discover;
pub mod editor;
mod library;
mod settings;

use crate::theme::*;
use crate::widgets;
use egui::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Sort {
    #[default]
    Newest,
    Name,
    Largest,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Filter {
    #[default]
    All,
    /// Files the user added.
    Mine,
    /// Wallpapers from Discover.
    Downloaded,
    Videos,
    Pictures,
    Procedural,
}

/// Search, sorting and filters. Each page remembers its own.
#[derive(Default)]
pub struct Browse {
    pub library_search: String,
    pub favorites_search: String,
    pub discover_search: String,
    pub library_sort: Sort,
    pub discover_sort: Sort,
    pub filter: Filter,
    /// Empty shows every category.
    pub category: String,
}

pub fn matches(search: &str, fields: &[&str]) -> bool {
    let search = search.to_lowercase();
    search.split_whitespace().all(|word| fields.iter().any(|f| f.to_lowercase().contains(word)))
}

/// A scrolling page body whose content keeps clear of the window edge.
fn scroll(ui: &mut Ui, id: &str, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - PADDING);
        content(ui);
        ui.add_space(PADDING);
    });
}

/// Page title on the left, controls on the right.
fn header(ui: &mut Ui, title: &str, detail: &str, controls: impl FnOnce(&mut Ui)) {
    // The controls take their place first, so a long text is shortened instead of running under them.
    let size = vec2(ui.available_width() - PADDING, if detail.is_empty() { 36.0 } else { 50.0 });
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_size(size);
        controls(ui);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(Label::new(RichText::new(title).font(heading()).color(TEXT)).truncate());
            if !detail.is_empty() {
                ui.add(Label::new(RichText::new(detail).font(meta()).color(MUTED)).truncate());
            }
        });
    });
    ui.add_space(12.0);
}

fn sort_menu(ui: &mut Ui, sort: &mut Sort) {
    let options = [(Sort::Newest, "Newest first"), (Sort::Name, "Name"), (Sort::Largest, "Largest first")];
    widgets::dropdown(ui, "Sort", sort, &options.map(|(s, n)| (s, n.to_owned())), 140.0);
}

#[test]
fn search_needs_every_word() {
    assert!(matches("neon sun", &["Neon Horizon", "sunset"]));
    assert!(!matches("neon rain", &["Neon Horizon", "sunset"]));
    assert!(matches("  ", &["anything"]));
}
