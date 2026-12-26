//! Design tokens from DESIGN.md, and the egui style derived from them.

use egui::epaint::Shadow;
use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Vec2};
use std::sync::Arc;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x10, 0x11, 0x15);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x17, 0x18, 0x1D);
pub const SURFACE: Color32 = Color32::from_rgb(0x20, 0x21, 0x27);
pub const HOVER: Color32 = Color32::from_rgb(0x29, 0x2A, 0x32);
pub const BORDER: Color32 = Color32::from_rgb(0x34, 0x34, 0x3D);
pub const ACCENT: Color32 = Color32::from_rgb(0xFA, 0x78, 0x42);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xFF, 0x94, 0x67);
pub const SELECTED: Color32 = Color32::from_rgb(0x39, 0x26, 0x1F);
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF3, 0xF1);
pub const MUTED: Color32 = Color32::from_rgb(0xA0, 0xA0, 0xAC);
pub const SUCCESS: Color32 = Color32::from_rgb(0x69, 0xC9, 0x9A);
pub const ERROR: Color32 = Color32::from_rgb(0xF0, 0x78, 0x78);
/// Text on accent-coloured surfaces; white would miss the contrast target.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x1B, 0x0D, 0x07);

pub const TITLE_BAR: f32 = 40.0;
pub const SIDEBAR_WIDE: f32 = 220.0;
pub const SIDEBAR_NARROW: f32 = 64.0;
pub const PADDING: f32 = 24.0;
pub const CARD_RADIUS: u8 = 12;
pub const RADIUS: u8 = 8;
pub const CONTROL: f32 = 36.0;
pub const TRANSITION: f32 = 0.15;

fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}
pub fn heading() -> FontId {
    FontId::new(28.0, semibold())
}
pub fn section() -> FontId {
    FontId::new(18.0, semibold())
}
pub fn strong() -> FontId {
    FontId::new(14.0, semibold())
}
pub fn body() -> FontId {
    FontId::proportional(14.0)
}
pub fn meta() -> FontId {
    FontId::proportional(12.0)
}

/// Uses the Segoe UI fonts installed with Windows, which may not be redistributed. The
/// AppImage and the Mac app bring Inter along.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    #[cfg(windows)]
    let (dir, files) = {
        let windows = std::env::var_os("WINDIR").map_or_else(|| "C:\\Windows".into(), std::path::PathBuf::from);
        (windows.join("Fonts"), ["segoeui.ttf", "seguisb.ttf"])
    };
    #[cfg(unix)]
    let (dir, files) = {
        let dir = platform::bundled("share/fonts/inter").unwrap_or_else(|| "/usr/share/fonts/opentype/inter".into());
        (dir, ["Inter-Regular.otf", "Inter-SemiBold.otf"])
    };
    let mut load = |name: &str, file: &str| {
        let bytes = std::fs::read(dir.join(file)).ok()?;
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        Some(name.to_owned())
    };
    let regular = load("interface", files[0]);
    let bold = load("interface-semibold", files[1]).or_else(|| regular.clone());
    for (family, first) in [(FontFamily::Proportional, regular), (semibold(), bold)] {
        fonts.families.insert(family, first.into_iter().chain(fallback.iter().cloned()).collect());
    }
    fonts
}

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, heading()),
            (TextStyle::Body, body()),
            (TextStyle::Button, body()),
            (TextStyle::Small, meta()),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::splat(8.0);
        style.spacing.interact_size.y = CONTROL;
        style.spacing.button_padding = Vec2::new(12.0, 8.0);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.45;

        let v = &mut style.visuals;
        v.panel_fill = BACKGROUND;
        v.window_fill = SURFACE;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(CARD_RADIUS);
        v.menu_corner_radius = CornerRadius::same(RADIUS);
        v.extreme_bg_color = BACKGROUND;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(0x7A, 0x40, 0x28);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.popup_shadow = Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(110) };
        v.window_shadow = v.popup_shadow;
        for (widget, fill, border) in [
            (&mut v.widgets.noninteractive, SURFACE, BORDER),
            (&mut v.widgets.inactive, SURFACE, BORDER),
            (&mut v.widgets.hovered, HOVER, BORDER),
            (&mut v.widgets.active, HOVER, ACCENT),
            (&mut v.widgets.open, HOVER, ACCENT),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.fg_stroke = Stroke::new(1.0, TEXT);
            widget.corner_radius = CornerRadius::same(RADIUS);
            widget.expansion = 0.0;
        }
    });
}

pub fn set_reduced_motion(ctx: &Context, reduced: bool) {
    ctx.global_style_mut(|s| s.animation_time = if reduced { 0.0 } else { TRANSITION });
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}
