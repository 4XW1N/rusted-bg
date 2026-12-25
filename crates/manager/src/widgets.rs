//! Reusable interface components. Every control is drawn here, so the look stays consistent
//! and each one has a hover state, a focus ring and an accessible name.

use crate::icons::{self, Icon};
use crate::theme::*;
use egui::epaint::RectShape;
use egui::*;

const UV: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// 0..1 hover animation; instant with reduced motion.
fn hover(ui: &Ui, response: &Response) -> f32 {
    ui.ctx().animate_bool_with_time(response.id.with("hover"), response.hovered() || response.has_focus(), ui.style().animation_time)
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: u8) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius + 2, Stroke::new(2.0, ACCENT_HOVER), StrokeKind::Outside);
    }
}

fn describe(response: &Response, enabled: bool, kind: Role, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(kind, enabled, label));
}

/// One line of text cut with an ellipsis at `width`.
pub fn elided(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<Galley> {
    let mut job = text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

pub fn label(ui: &mut Ui, text: impl Into<String>, font: FontId, color: Color32) -> Response {
    ui.add(Label::new(RichText::new(text).font(font).color(color)).wrap())
}

pub fn tooltip(response: Response, text: &str) -> Response {
    response.on_hover_ui(|ui| {
        ui.label(RichText::new(text).font(meta()).color(TEXT));
    })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Danger,
}

pub fn button(ui: &mut Ui, icon: Option<Icon>, text: &str, kind: Kind) -> Response {
    button_sized(ui, icon, text, kind, None)
}

pub fn button_sized(ui: &mut Ui, icon: Option<Icon>, text: &str, kind: Kind, width: Option<f32>) -> Response {
    let enabled = ui.is_enabled();
    let galley = ui.painter().layout_no_wrap(text.to_owned(), strong(), Color32::PLACEHOLDER);
    let icon_width = if icon.is_some() { 24.0 } else { 0.0 };
    let content = galley.size().x + icon_width;
    let (rect, response) = ui.allocate_exact_size(vec2(width.unwrap_or(content + 32.0), CONTROL), Sense::click());
    describe(&response, enabled, Role::Button, text);
    let t = hover(ui, &response);
    let (fill, border, ink) = match kind {
        Kind::Primary => (mix(ACCENT, ACCENT_HOVER, t), Color32::TRANSPARENT, ON_ACCENT),
        Kind::Secondary => (mix(SURFACE, HOVER, t), BORDER, TEXT),
        Kind::Danger => (mix(SURFACE, Color32::from_rgb(0x45, 0x25, 0x28), t), ERROR.gamma_multiply(0.6), ERROR),
    };
    let rect_drawn = if response.is_pointer_button_down_on() { rect.shrink(0.5) } else { rect };
    ui.painter().rect(rect_drawn, RADIUS, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    let mut x = rect.center().x - content / 2.0;
    if let Some(icon) = icon {
        icons::paint(ui, icon, Rect::from_min_size(pos2(x, rect.top()), vec2(17.0, rect.height())), 17.0, ink);
        x += icon_width;
    }
    ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
    focus_ring(ui, &response, rect, RADIUS);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str, tint: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CONTROL), Sense::click());
    icon_button_at(ui, icon, name, tint, rect, response, Color32::TRANSPARENT)
}

/// Paints an icon button for a response that already exists, for controls placed on artwork.
pub fn icon_button_at(ui: &Ui, icon: Icon, name: &str, tint: Color32, rect: Rect, response: Response, base: Color32) -> Response {
    describe(&response, ui.is_enabled(), Role::Button, name);
    let t = hover(ui, &response);
    ui.painter().rect_filled(rect, RADIUS, mix(base, HOVER, t));
    icons::paint(ui, icon, rect, 18.0, mix(tint, if tint == MUTED { TEXT } else { tint }, t));
    focus_ring(ui, &response, rect, RADIUS);
    tooltip(response.on_hover_cursor(CursorIcon::PointingHand), name)
}

pub const CAPTION_BUTTON: f32 = 46.0;

/// A window button in the title bar `bar`, counted from the right edge starting at 1.
pub fn caption_button(ui: &Ui, bar: Rect, index: f32, icon: Icon, name: &str, danger: bool, forced: bool) -> bool {
    let area = Rect::from_min_size(pos2(bar.right() - CAPTION_BUTTON * index, bar.top()), vec2(CAPTION_BUTTON, bar.height()));
    let response = ui.interact(area, Id::unique(("window", name)), Sense::click());
    describe(&response, true, Role::Button, name);
    let hot = response.hovered() || forced;
    if hot {
        ui.painter().rect_filled(area, 0, if danger { Color32::from_rgb(0xC4, 0x3B, 0x3B) } else { HOVER });
    }
    if response.has_focus() {
        ui.painter().rect_stroke(area.shrink(2.0), 4, Stroke::new(2.0, ACCENT_HOVER), StrokeKind::Inside);
    }
    icons::paint(ui, icon, area, 15.0, if hot { TEXT } else { MUTED });
    response.clicked()
}

pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), if selected { strong() } else { body() }, Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 28.0, 32.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, text));
    let t = hover(ui, &response);
    let (fill, border, ink) =
        if selected { (SELECTED, ACCENT, ACCENT_HOVER) } else { (mix(SURFACE, HOVER, t), BORDER, mix(MUTED, TEXT, t)) };
    ui.painter().rect(rect, 16, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    focus_ring(ui, &response, rect, 16);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Mutually exclusive options in one bar.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (option, name) in options {
            if chip(ui, name, *value == *option).clicked() && *value != *option {
                *value = *option;
                changed = true;
            }
        }
    });
    changed
}

pub fn text_field(ui: &mut Ui, id: &str, value: &mut String, hint: &str, width: f32, icon: Option<Icon>) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, CONTROL), Sense::hover());
    let background = ui.painter().add(Shape::Noop);
    let left = if icon.is_some() { 36.0 } else { 12.0 };
    let clearable = icon == Some(Icon::Search) && !value.is_empty();
    let inner = Rect::from_min_max(rect.min + vec2(left, 0.0), rect.max - vec2(if clearable { 36.0 } else { 12.0 }, 0.0));
    let edit = TextEdit::singleline(value)
        .id(Id::unique(id))
        .frame(Frame::NONE)
        .hint_text(RichText::new(hint).color(MUTED))
        .font(body())
        .align(Align2::LEFT_CENTER)
        .desired_width(inner.width())
        .min_size(inner.size())
        .char_limit(400);
    // A separate child keeps the layout after the field, not after its inner text.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let mut response = child.add(edit);
    // Screen readers would otherwise announce an unnamed field.
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(hint));
    if let Some(icon) = icon {
        icons::paint(ui, icon, Rect::from_min_size(rect.min, vec2(38.0, CONTROL)), 16.0, MUTED);
    }
    if clearable {
        let area = Rect::from_min_max(pos2(rect.right() - 34.0, rect.top() + 2.0), rect.max - vec2(2.0, 2.0));
        let clear = ui.interact(area, Id::unique((id, "clear")), Sense::click());
        if icon_button_at(ui, Icon::Close, "Clear", MUTED, area, clear, Color32::TRANSPARENT).clicked() {
            value.clear();
            response.mark_changed();
        }
    }
    let focused = response.has_focus();
    let border = if focused { ACCENT } else { BORDER };
    let shape = RectShape::new(rect, RADIUS, if focused { BACKGROUND } else { SURFACE }, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().set(background, shape);
    response
}

pub fn toggle(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, name));
    let t = ui.ctx().animate_bool_with_time(response.id, *on, ui.style().animation_time);
    let h = hover(ui, &response);
    ui.painter().rect(rect, 12, mix(mix(HOVER, BORDER, h), mix(ACCENT, ACCENT_HOVER, h), t), Stroke::new(1.0, mix(BORDER, ACCENT, t)), StrokeKind::Inside);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.0, mix(TEXT, ON_ACCENT, t));
    focus_ring(ui, &response, rect, 12);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A slider with its name and value above it. Arrow keys move it, double-click resets it.
pub fn slider(ui: &mut Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32, format: impl Fn(f32) -> String) -> bool {
    let (min, max) = (*range.start(), *range.end());
    let width = ui.available_width();
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 44.0), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(rect.left() + 8.0, rect.bottom() - 13.0), pos2(rect.right() - 8.0, rect.bottom() - 9.0));
    let before = *value;
    if let Some(pointer) = response.interact_pointer_pos() {
        *value = egui::remap_clamp(pointer.x, track.x_range(), min..=max);
    }
    if response.double_clicked() {
        *value = default;
    }
    if response.has_focus() {
        let filter = EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
        let steps = ui.input(|i| i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32);
        *value = (*value + steps * (max - min) / 40.0).clamp(min, max);
    }
    let changed = *value != before;
    if changed {
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *value as f64, name));
    let t = hover(ui, &response);
    let painter = ui.painter();
    painter.text(rect.left_top(), Align2::LEFT_TOP, name, body(), TEXT);
    painter.text(rect.right_top(), Align2::RIGHT_TOP, format(*value), meta(), MUTED);
    let x = egui::remap_clamp(*value, min..=max, track.x_range());
    painter.rect_filled(track, 2, BORDER);
    painter.rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), 2, ACCENT);
    painter.circle(pos2(x, track.center().y), 7.0 + t, mix(ACCENT, ACCENT_HOVER, t), Stroke::new(2.0, BACKGROUND));
    if response.has_focus() {
        painter.circle_stroke(pos2(x, track.center().y), 11.0, Stroke::new(2.0, ACCENT_HOVER));
    }
    changed
}

/// A drop-down list. Returns true when another option was chosen.
pub fn dropdown<T: PartialEq + Clone>(ui: &mut Ui, name: &str, value: &mut T, options: &[(T, String)], width: f32) -> bool {
    let current = options.iter().find(|(o, _)| o == value).map_or("Choose", |(_, n)| n.as_str());
    let (rect, response) = ui.allocate_exact_size(vec2(width, CONTROL), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), format!("{name}: {current}")));
    let t = hover(ui, &response);
    ui.painter().rect(rect, RADIUS, mix(SURFACE, HOVER, t), Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let galley = elided(ui, current, body(), TEXT, width - 44.0);
    ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
    icons::paint(ui, Icon::ChevronDown, Rect::from_min_max(pos2(rect.right() - 32.0, rect.top()), rect.max), 14.0, MUTED);
    focus_ring(ui, &response, rect, RADIUS);
    let mut changed = false;
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    menu(&response, width, |ui| {
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for (option, text) in options {
                if menu_item(ui, None, text, option == value).clicked() {
                    changed = option != value;
                    *value = option.clone();
                }
            }
        });
    });
    changed
}

pub fn menu(response: &Response, width: f32, content: impl FnOnce(&mut Ui)) {
    let frame = Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(4))
        .shadow(response.ctx.global_style().visuals.popup_shadow);
    Popup::menu(response).gap(4.0).frame(frame).width(width - 10.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        content(ui)
    });
}

pub fn menu_item(ui: &mut Ui, icon: Option<Icon>, text: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, text));
    let active = response.hovered() || response.has_focus();
    ui.painter().rect_filled(rect, 6, if selected { SELECTED } else if active { HOVER } else { SURFACE });
    let mut x = rect.left() + 10.0;
    if let Some(icon) = icon {
        icons::paint(ui, icon, Rect::from_min_size(pos2(x, rect.top()), vec2(16.0, 32.0)), 16.0, MUTED);
        x += 26.0;
    }
    let galley = elided(ui, text, body(), if selected { ACCENT_HOVER } else { TEXT }, rect.right() - x - 28.0);
    ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, TEXT);
    if selected {
        icons::paint(ui, Icon::Check, Rect::from_min_max(pos2(rect.right() - 28.0, rect.top()), rect.max), 14.0, ACCENT);
    }
    focus_ring(ui, &response, rect.shrink(2.0), 6);
    response
}

/// `None` shows an indeterminate bar.
pub fn progress(ui: &mut Ui, fraction: Option<f32>, width: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, format!("{:.0} percent", fraction.unwrap_or(0.0) * 100.0)));
    progress_at(ui, rect, fraction);
}

pub fn progress_at(ui: &Ui, rect: Rect, fraction: Option<f32>) {
    ui.painter().rect_filled(rect, 2, BORDER);
    let bar = match fraction {
        Some(f) => Rect::from_min_size(rect.min, vec2(rect.width() * f.clamp(0.0, 1.0), rect.height())),
        None if ui.style().animation_time == 0.0 => rect.shrink2(vec2(rect.width() * 0.3, 0.0)),
        None => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            let t = (ui.input(|i| i.time) * 0.8).fract() as f32;
            let x = rect.left() + (rect.width() * 1.3) * t - rect.width() * 0.3;
            Rect::from_min_size(pos2(x, rect.top()), vec2(rect.width() * 0.3, rect.height())).intersect(rect)
        }
    };
    ui.painter().rect_filled(bar, 2, ACCENT);
}

/// Placeholder while artwork loads.
pub fn skeleton(ui: &Ui, rect: Rect, radius: CornerRadius) {
    let mut color = SURFACE;
    if ui.style().animation_time > 0.0 {
        let wave = (ui.input(|i| i.time) * 2.5 + rect.left() as f64 * 0.004).sin() as f32 * 0.5 + 0.5;
        color = mix(SURFACE, HOVER, wave);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
    ui.painter().rect_filled(rect, radius, color);
}

/// Paints a texture so that it covers `rect`, cropping instead of stretching.
pub fn cover_image(ui: &Ui, texture: TextureId, size: Vec2, rect: Rect, radius: CornerRadius, tint: Color32) {
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let visible = rect.size() / (size * scale);
    let uv = Rect::from_center_size(UV.center(), visible);
    ui.painter().add(RectShape::filled(rect, radius, tint).with_texture(texture, uv));
}

/// Rounds the corners of content that cannot be clipped, such as live shader previews.
pub fn mask_corners(painter: &egui::Painter, rect: Rect, radius: f32, background: Color32) {
    for (corner, dx, dy) in [
        (rect.left_top(), 1.0, 1.0),
        (rect.right_top(), -1.0, 1.0),
        (rect.right_bottom(), -1.0, -1.0),
        (rect.left_bottom(), 1.0, -1.0),
    ] {
        let center = corner + vec2(dx, dy) * radius;
        let mut mesh = Mesh::default();
        mesh.colored_vertex(corner - vec2(dx, dy) * 0.5, background);
        for i in 0..=10u32 {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / 10.0;
            mesh.colored_vertex(center - vec2(dx * a.cos(), dy * a.sin()) * radius, background);
            if i > 0 {
                mesh.add_triangle(0, i, i + 1);
            }
        }
        painter.add(mesh);
    }
}

/// A vertical or horizontal fade used to keep text on artwork readable.
pub fn scrim(ui: &Ui, rect: Rect, from: Color32, to: Color32, horizontal: bool) {
    let mut mesh = Mesh::default();
    let colors = if horizontal { [from, to, to, from] } else { [from, from, to, to] };
    for (p, c) in [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()].into_iter().zip(colors) {
        mesh.colored_vertex(p, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);
}

pub fn badge(ui: &Ui, right_top: Pos2, text: &str, fill: Color32, ink: Color32) -> Rect {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), meta(), ink);
    let size = galley.size() + vec2(14.0, 6.0);
    let rect = Rect::from_min_size(right_top - vec2(size.x, 0.0), size);
    ui.painter().rect_filled(rect, 6, fill);
    ui.painter().galley(rect.min + vec2(7.0, 3.0), galley, ink);
    rect
}

pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, text: &str, action: Option<(Icon, &str)>) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space(48.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
        ui.painter().rect(rect, 20, SURFACE, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        icons::paint(ui, icon, rect, 30.0, ACCENT);
        ui.add_space(12.0);
        label(ui, title, section(), TEXT);
        ui.scope(|ui| {
            ui.set_max_width(440.0);
            label(ui, text, body(), MUTED);
        });
        if let Some((icon, name)) = action {
            ui.add_space(12.0);
            clicked = button(ui, Some(icon), name, Kind::Primary).clicked();
        }
        ui.add_space(24.0);
    });
    clicked
}

/// A bordered message with an icon, for conditions that last (offline, renderer problems).
pub fn notice(ui: &mut Ui, icon: Icon, color: Color32, text: &str, action: Option<&str>) -> bool {
    let mut clicked = false;
    Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(RADIUS).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_width(ui.available_width());
            let (rect, _) = ui.allocate_exact_size(vec2(20.0, CONTROL), Sense::hover());
            icons::paint(ui, icon, rect, 18.0, color);
            let reserve = if action.is_some() { 150.0 } else { 0.0 };
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - reserve);
                label(ui, text, body(), TEXT);
            });
            if let Some(name) = action {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| clicked = button(ui, None, name, Kind::Secondary).clicked());
            }
        });
    });
    clicked
}

/// A settings row: name and explanation left, control right.
pub fn row(ui: &mut Ui, name: &str, help: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let width = ui.available_width();
        ui.vertical(|ui| {
            ui.set_width((width * 0.5).max(180.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            label(ui, name, body(), TEXT);
            if !help.is_empty() {
                label(ui, help, meta(), MUTED);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
}

pub fn group(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    Frame::new().fill(SIDEBAR).stroke(Stroke::new(1.0, BORDER)).corner_radius(CARD_RADIUS).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 14.0;
        if !title.is_empty() {
            label(ui, title, section(), TEXT);
        }
        content(ui);
    });
}

pub struct Card<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub detail: String,
    pub selected: bool,
    pub badge: Option<(&'a str, Color32, Color32)>,
    /// `Some` shows a heart.
    pub favorite: Option<bool>,
    /// Icon and name of the action at the lower right.
    pub action: Option<(Icon, &'a str)>,
    pub progress: Option<Option<f32>>,
}

pub struct CardResponse {
    pub card: Response,
    pub favorite: bool,
    pub action: bool,
}

pub const CARD_TEXT: f32 = 60.0;

/// A wallpaper card. `art` paints the picture into the given rectangle.
pub fn card(ui: &mut Ui, rect: Rect, model: &Card, art: impl FnOnce(&Ui, Rect, CornerRadius)) -> CardResponse {
    let id = Id::unique(("card", model.id));
    let response = ui.interact(rect, id, Sense::click());
    describe(&response, true, Role::Button, &format!("{}, {}", model.title, model.detail));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let t = ui.ctx().animate_bool_with_time(id.with("hover"), response.contains_pointer() || response.has_focus(), ui.style().animation_time);
    let (fill, border) = if model.selected { (SELECTED, ACCENT) } else { (mix(SIDEBAR, SURFACE, t), mix(BORDER, Color32::from_rgb(0x50, 0x50, 0x5C), t)) };
    ui.painter().rect_filled(rect, CARD_RADIUS, fill);
    let picture = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - CARD_TEXT));
    art(ui, picture, CornerRadius { nw: CARD_RADIUS, ne: CARD_RADIUS, sw: 0, se: 0 });

    let buttons = if model.action.is_some() { 40.0 } else { 0.0 };
    let width = rect.width() - 24.0 - buttons;
    let title = elided(ui, model.title, strong(), TEXT, width);
    ui.painter().galley(pos2(rect.left() + 12.0, picture.bottom() + 10.0), title, TEXT);
    let detail = elided(ui, &model.detail, meta(), MUTED, width);
    ui.painter().galley(pos2(rect.left() + 12.0, picture.bottom() + 32.0), detail, MUTED);
    if let Some(value) = model.progress {
        progress_at(ui, Rect::from_min_max(pos2(rect.left() + 1.0, picture.bottom() - 4.0), pos2(rect.right() - 1.0, picture.bottom())), value);
    }
    if let Some((text, fill, ink)) = model.badge {
        let width = ui.painter().layout_no_wrap(text.to_owned(), meta(), ink).size().x + 14.0;
        badge(ui, picture.left_top() + vec2(10.0 + width, 10.0), text, fill, ink);
    }
    ui.painter().rect_stroke(rect, CARD_RADIUS, Stroke::new(if model.selected { 1.5 } else { 1.0 }, border), StrokeKind::Inside);
    focus_ring(ui, &response, rect, CARD_RADIUS);

    let mut result = CardResponse { card: response.on_hover_cursor(CursorIcon::PointingHand), favorite: false, action: false };
    let glass = Color32::from_rgba_premultiplied(12, 12, 15, 190);
    if let Some(favorite) = model.favorite {
        let area = Rect::from_min_size(picture.right_top() + vec2(-42.0, 8.0), Vec2::splat(34.0));
        let heart = ui.interact(area, id.with("favorite"), Sense::click());
        let (icon, name, tint) =
            if favorite { (Icon::HeartFilled, "Remove from favorites", ACCENT) } else { (Icon::Heart, "Add to favorites", TEXT) };
        // Quiet until needed, but always there for keyboard and touch.
        if favorite || t > 0.0 || heart.has_focus() || heart.hovered() {
            result.favorite = icon_button_at(ui, icon, name, tint, area, heart, glass).clicked();
        }
    }
    if let Some((icon, name)) = model.action {
        let area = Rect::from_min_size(rect.right_bottom() - vec2(46.0, 48.0), Vec2::splat(CONTROL));
        let button = ui.interact(area, id.with("action"), Sense::click());
        result.action = icon_button_at(ui, icon, name, ACCENT, area, button, Color32::TRANSPARENT).clicked();
    }
    result
}

/// Lays out `count` cards and calls `show` only for rows near the visible area.
pub fn grid(ui: &mut Ui, count: usize, mut show: impl FnMut(&mut Ui, usize, Rect)) {
    const GAP: f32 = 16.0;
    let width = ui.available_width();
    let columns = (((width + GAP) / (252.0 + GAP)).floor() as usize).max(1);
    let card_width = (width - GAP * (columns - 1) as f32) / columns as f32;
    let row_height = (card_width * 9.0 / 16.0 + CARD_TEXT).round() + GAP;
    let rows = count.div_ceil(columns);
    let (area, _) = ui.allocate_exact_size(vec2(width, (rows as f32 * row_height - GAP).max(0.0)), Sense::hover());
    let clip = ui.clip_rect();
    // One extra row either side lets keyboard focus move past the visible edge.
    let first = (((clip.top() - area.top()) / row_height).floor() - 1.0).max(0.0) as usize;
    let last = ((((clip.bottom() - area.top()) / row_height).ceil() + 1.0).max(0.0) as usize).min(rows);
    for index in first * columns..(last * columns).min(count) {
        let (row, column) = (index / columns, index % columns);
        let min = area.min + vec2(column as f32 * (card_width + GAP), row as f32 * row_height);
        show(ui, index, Rect::from_min_size(min, vec2(card_width, row_height - GAP)));
    }
}

/// A modal dialog. Returns true when the user dismissed it with Escape or a click outside.
pub fn dialog(ctx: &Context, name: &str, width: f32, content: impl FnOnce(&mut Ui)) -> bool {
    let frame = Frame::new()
        .fill(SIDEBAR)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CARD_RADIUS)
        .inner_margin(Margin::same(24))
        .shadow(ctx.global_style().visuals.window_shadow);
    Modal::new(Id::unique(("dialog", name)))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(170))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 12.0;
            content(ui)
        })
        .should_close()
}
