use super::{header, scroll};
use crate::app::{App, Dialog, Moving};
use crate::icons::Icon;
use crate::theme::*;
use crate::thumbs::Thumb;
use crate::widgets::{self, Kind};
use egui::*;
use shared::{Content, ProcParams, ShaderId, FPS_CHOICES};
use storage::{Library, LibraryEntry, Source};

/// A draft of a procedural wallpaper. Nothing changes until it is saved or applied.
pub struct Editor {
    base: String,
    name: String,
    preset: bool,
    shader: ShaderId,
    draft: ProcParams,
    saved: ProcParams,
}

impl Editor {
    pub fn unsaved(&self) -> bool {
        self.draft != self.saved
    }
}

impl Editor {
    pub fn new(library: &Library) -> Self {
        let mut editor = Self {
            base: String::new(),
            name: String::new(),
            preset: false,
            shader: ShaderId::NeonHorizon,
            draft: ProcParams::default(),
            saved: ProcParams::default(),
        };
        if let Some(entry) = library.entries.iter().find(|e| matches!(e.content, Content::Procedural { .. })) {
            editor.open(entry);
        }
        editor
    }

    pub fn open(&mut self, entry: &LibraryEntry) {
        if let Content::Procedural { shader, params } = &entry.content {
            self.base = entry.id.clone();
            self.name = entry.name.clone();
            self.preset = entry.source == Source::Preset;
            self.shader = *shader;
            self.draft = params.clone();
            self.saved = params.clone();
        }
    }

    fn content(&self) -> Content {
        Content::Procedural { shader: self.shader, params: self.draft.clone().sanitized() }
    }
}

fn percent(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

impl App {
    pub fn save_preset(&mut self, ctx: &Context, name: &str) {
        let entry = LibraryEntry {
            id: storage::new_id("preset"),
            name: name.chars().take(80).collect(),
            content: self.editor.content(),
            source: Source::Preset,
            width: 0,
            height: 0,
            duration_seconds: 0.0,
            size_bytes: 0,
            favorite: false,
            added_at: storage::now(),
        };
        self.editor.open(&entry);
        self.toast(ctx, format!("“{}” saved to your library", entry.name));
        self.add_entry(ctx, entry);
    }

    pub fn editor_page(&mut self, ui: &mut Ui) {
        // The preset being edited may have been removed in the library.
        if self.library.get(&self.editor.base).is_none() {
            self.editor = Editor::new(&self.library);
        }
        let ctx = ui.ctx().clone();
        let changed = self.editor.draft != self.editor.saved;
        let spec = self.editor.shader.spec();
        header(ui, "Editor", if changed { "Unsaved changes" } else { spec.description }, |ui| {
            if widgets::button(ui, Some(Icon::Monitor), "Apply wallpaper", Kind::Primary).clicked() {
                let e = &self.editor;
                let (id, name, content) = (e.base.clone(), e.name.clone(), e.content());
                self.apply_content(&ctx, id, name, content);
            }
            if widgets::button(ui, Some(Icon::Wand), "Save as new preset", Kind::Secondary).clicked() {
                self.dialog = Some(Dialog::SavePreset { name: format!("My {}", self.editor.shader.spec().name) });
            }
            if self.editor.preset && changed && widgets::button(ui, Some(Icon::Check), "Update preset", Kind::Secondary).clicked() {
                if let Some(mut entry) = self.library.get(&self.editor.base).cloned() {
                    entry.content = self.editor.content();
                    self.editor.open(&entry);
                    self.toast(&ctx, format!("“{}” updated", entry.name));
                    self.add_entry(&ctx, entry);
                }
            }
        });
        let area = ui.available_rect_before_wrap();
        let controls = 320.0;
        let left = Rect::from_min_max(area.min, pos2(area.right() - controls - 2.0 * PADDING, area.bottom() - PADDING));
        let height = (left.width() * 9.0 / 16.0).min(left.height());
        let preview = Rect::from_min_size(left.min, vec2(height * 16.0 / 9.0, height));
        let moving = Moving::Shader(self.editor.shader, self.editor.draft.clone());
        let playing = (self.dialog.is_none() && !self.settings.reduced_motion).then_some(&moving);
        ui.painter().rect_filled(preview, CARD_RADIUS, SURFACE);
        if playing.is_some() && ui.input(|i| i.focused) {
            self.art(ui, preview, CornerRadius::same(CARD_RADIUS), Thumb::Loading, playing, BACKGROUND);
        } else {
            // A still frame keeps showing the draft without spending power.
            self.shaders.show(ui, preview, self.editor.shader, &self.editor.draft, false);
            widgets::mask_corners(ui.painter(), preview, CARD_RADIUS as f32, BACKGROUND);
        }

        let right = Rect::from_min_max(pos2(area.right() - controls - PADDING, area.top()), area.max);
        ui.scope_builder(UiBuilder::new().max_rect(right), |ui| scroll(ui, "editor-controls", |ui| self.editor_controls(ui)));
    }

    fn editor_controls(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 12.0;
        let presets: Vec<(String, String)> =
            self.library.entries.iter().filter(|e| matches!(e.content, Content::Procedural { .. })).map(|e| (e.id.clone(), e.name.clone())).collect();
        let mut base = self.editor.base.clone();
        let width = ui.available_width();
        if widgets::dropdown(ui, "Wallpaper", &mut base, &presets, width) {
            if let Some(entry) = self.library.get(&base).cloned() {
                self.editor.open(&entry);
            }
        }
        let spec = self.editor.shader.spec();
        let defaults = ProcParams::for_shader(self.editor.shader);
        let draft = &mut self.editor.draft;

        widgets::group(ui, "Colors", |ui| {
            for (name, palette) in spec.palettes {
                let selected = draft.palette == *palette;
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, *name));
                let fill = if selected { SELECTED } else if response.hovered() || response.has_focus() { HOVER } else { SURFACE };
                let line = if selected || response.has_focus() { ACCENT } else { BORDER };
                ui.painter().rect(rect, RADIUS, fill, Stroke::new(1.0, line), StrokeKind::Inside);
                ui.painter().text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, *name, body(), if selected { ACCENT_HOVER } else { TEXT });
                for (i, [r, g, b]) in palette.iter().enumerate() {
                    let center = pos2(rect.right() - 74.0 + i as f32 * 20.0, rect.center().y);
                    ui.painter().circle(center, 7.0, Color32::from_rgb(*r, *g, *b), Stroke::new(1.0, BORDER));
                }
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    draft.palette = *palette;
                }
            }
            for (color, role) in draft.palette.iter_mut().zip(spec.color_roles) {
                ui.horizontal(|ui| {
                    widgets::label(ui, role, body(), TEXT);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.color_edit_button_srgb(color).on_hover_text(role);
                    });
                });
            }
        });
        widgets::group(ui, "Motion and light", |ui| {
            widgets::slider(ui, "Animation speed", &mut draft.speed, 0.0..=3.0, defaults.speed, |v| if v == 0.0 { "Still".into() } else { format!("{v:.2}×") });
            widgets::slider(ui, "Brightness", &mut draft.brightness, 0.3..=1.6, defaults.brightness, percent);
            if let Some(name) = spec.density_label {
                widgets::slider(ui, name, &mut draft.density, 0.0..=1.0, defaults.density, percent);
            }
            widgets::label(ui, "FPS limit", body(), TEXT);
            let mut options = vec![(None, "Global".to_owned())];
            options.extend(FPS_CHOICES.iter().map(|f| (Some(*f), f.to_string())));
            let names: Vec<(Option<u32>, &str)> = options.iter().map(|(v, n)| (*v, n.as_str())).collect();
            widgets::segmented(ui, &mut draft.fps_limit, &names);
        });
        widgets::group(ui, "Position", |ui| {
            widgets::slider(ui, "Scale", &mut draft.scale, 0.5..=2.5, defaults.scale, percent);
            widgets::slider(ui, "Horizontal", &mut draft.offset[0], -0.5..=0.5, 0.0, percent);
            widgets::slider(ui, "Vertical", &mut draft.offset[1], -0.5..=0.5, 0.0, percent);
        });
        ui.add_enabled_ui(*draft != defaults, |ui| {
            if widgets::button_sized(ui, Some(Icon::Refresh), "Reset to defaults", Kind::Secondary, Some(width)).clicked() {
                *draft = defaults;
            }
        });
    }
}
