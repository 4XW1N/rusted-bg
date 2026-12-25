//! SVG icons, rasterised at the exact pixel size they are shown at and tinted when painted.

use egui::{Color32, ColorImage, Context, Id, Rect, TextureHandle, TextureOptions, Ui, Vec2};
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

macro_rules! icons {
    ($($name:ident = $file:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Icon { $($name),* }
        impl Icon {
            #[cfg(test)]
            const ALL: &'static [Icon] = &[$(Icon::$name),*];
            fn svg(self) -> &'static str {
                match self { $(Icon::$name => include_str!(concat!("../../../assets/", $file, ".svg"))),* }
            }
        }
    };
}

icons! {
    Logo = "logo/rusted-bg",
    Discover = "icons/discover", Library = "icons/library", Heart = "icons/heart", HeartFilled = "icons/heart-filled",
    Editor = "icons/editor", Settings = "icons/settings", Play = "icons/play", Pause = "icons/pause", Stop = "icons/stop",
    Search = "icons/search", Download = "icons/download", Import = "icons/import", Video = "icons/video", Image = "icons/image",
    Check = "icons/check", Close = "icons/close", Minimize = "icons/minimize", Maximize = "icons/maximize", Restore = "icons/restore",
    ChevronDown = "icons/chevron-down", Sidebar = "icons/sidebar", Refresh = "icons/refresh", Trash = "icons/trash",
    Pencil = "icons/pencil", Folder = "icons/folder", Monitor = "icons/monitor", Alert = "icons/alert",
    Expand = "icons/expand", CloudOff = "icons/cloud-off", Wand = "icons/wand",
}

/// Renders an icon to straight-alpha RGBA pixels.
pub fn rasterize(icon: Icon, side: u32) -> (Vec<u8>, u32) {
    let side = side.clamp(1, 512);
    let tree = usvg::Tree::from_str(icon.svg(), &usvg::Options::default()).expect("bundled icons are valid");
    let mut pixmap = tiny_skia::Pixmap::new(side, side).expect("side is not zero");
    let scale = side as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let pixels = pixmap.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    (pixels.collect(), side)
}

type Cache = Arc<Mutex<HashMap<(Icon, u32), TextureHandle>>>;

fn texture(ctx: &Context, icon: Icon, side: u32) -> TextureHandle {
    let cache: Cache = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(Id::unique("icon-cache")).clone());
    let mut cache = cache.lock().unwrap();
    if cache.len() > 400 {
        // Only reached by trying many interface scales.
        cache.clear();
    }
    cache
        .entry((icon, side))
        .or_insert_with(|| {
            let (rgba, side) = rasterize(icon, side);
            let image = ColorImage::from_rgba_unmultiplied([side as usize; 2], &rgba);
            ctx.load_texture(format!("{icon:?}"), image, TextureOptions::LINEAR)
        })
        .clone()
}

/// Paints `icon` centred in `rect`, `size` points wide.
pub fn paint(ui: &Ui, icon: Icon, rect: Rect, size: f32, tint: Color32) {
    let scale = ui.ctx().pixels_per_point();
    let side = (size * scale).round().max(1.0);
    let handle = texture(ui.ctx(), icon, side as u32);
    // Whole pixels keep thin strokes crisp.
    let min = ((rect.center() - Vec2::splat(size / 2.0)).to_vec2() * scale).round() / scale;
    let target = Rect::from_min_size(min.to_pos2(), Vec2::splat(side / scale));
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    ui.painter().image(handle.id(), target, uv, tint);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_icon_draws_something() {
        for icon in Icon::ALL {
            let (rgba, side) = rasterize(*icon, 24);
            assert_eq!(side, 24);
            let inked = rgba.chunks(4).filter(|p| p[3] > 100).count();
            assert!(inked > 10, "{icon:?} is empty");
        }
    }
}
