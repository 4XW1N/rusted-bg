//! Renders the example catalog in `examples/catalog` from the real shaders.
//!
//!     cargo run --release -p procedural --example make_catalog -- examples/catalog

use anyhow::{Context, Result};
use image::{imageops, RgbaImage};
use media::Encoder;
use procedural::{create_device, create_instance, Engine};
use sha2::{Digest, Sha256};
use shared::{ProcParams, ShaderId};
use std::{fs, path::Path};

const FPS: u32 = 30;
const SECONDS: u32 = 8;
const BLEND: u32 = FPS;

/// id, title, description, category, shader, palette index, tags, featured
type Entry = (&'static str, &'static str, &'static str, &'static str, ShaderId, usize, [&'static str; 3], bool);
const ENTRIES: [Entry; 6] = [
    ("neon-horizon", "Neon Horizon", "A cinematic synthwave sunset behind layered mountains, mirrored in still water.", "Cinematic", ShaderId::NeonHorizon, 0, ["synthwave", "sunset", "mountains"], true),
    ("rose-aurora", "Rose Aurora", "Curtains of rose and violet northern lights drifting over a quiet treeline.", "Nature", ShaderId::AuroraDrift, 1, ["aurora", "night", "forest"], true),
    ("lagoon-silk", "Lagoon Silk", "Smooth folds of teal light rolling slowly through the dark.", "Abstract", ShaderId::EmberWaves, 2, ["waves", "teal", "calm"], false),
    ("dusk-tide", "Dusk Tide", "Low light breaking across a violet swell at dusk.", "Nature", ShaderId::OceanPulse, 2, ["ocean", "moon", "dusk"], true),
    ("signal-grid", "Signal Grid", "An endless perspective grid gliding toward a glowing blue horizon.", "Technology", ShaderId::VioletGrid, 1, ["grid", "retro", "cyan"], false),
    ("daylight-dust", "Daylight Dust", "Cool daylight falling through slow, floating dust.", "Minimal", ShaderId::SolarDust, 2, ["light", "particles", "quiet"], false),
];

fn main() -> Result<()> {
    let out = std::env::args().nth(1).context("usage: make_catalog OUTPUT_DIR")?;
    let out = Path::new(&out);
    for dir in ["thumbnails", "previews", "wallpapers"] {
        fs::create_dir_all(out.join(dir))?;
    }
    let (_, device, queue) = create_device(&create_instance())?;
    let engine = Engine::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut wallpapers = Vec::new();
    for (id, title, description, category, shader, palette, tags, featured) in ENTRIES {
        let mut params = ProcParams::for_shader(shader);
        params.palette = shader.spec().palettes[palette].1;
        let frame = |n: u32| engine.snapshot(shader, &params, 6.0 + n as f32 / FPS as f32, 1920, 1080);

        let still = imageops::resize(&frame(FPS * 2)?, 640, 360, imageops::FilterType::Lanczos3);
        let webp = webp::Encoder::from_rgba(still.as_raw(), 640, 360).encode(82.0);
        fs::write(out.join(format!("thumbnails/{id}.webp")), &*webp)?;

        let video = out.join(format!("wallpapers/{id}.mp4"));
        let mut full = Encoder::create(&video, 1920, 1080, FPS, 4_500_000)?;
        let mut small = Encoder::create(&out.join(format!("previews/{id}.mp4")), 480, 270, FPS, 700_000)?;
        for n in 0..FPS * SECONDS {
            let mut picture = frame(n)?;
            if n < BLEND {
                // Fade in from what follows the last frame, so the loop has no visible seam.
                mix(&mut picture, &frame(n + FPS * SECONDS)?, n as f32 / BLEND as f32);
            }
            full.push(&picture)?;
            if n < FPS * 5 {
                small.push(&imageops::thumbnail(&picture, 480, 270))?;
            }
        }
        full.finish()?;
        small.finish()?;
        let bytes = fs::read(&video)?;
        let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        println!("{id}: {} bytes", bytes.len());
        wallpapers.push(serde_json::json!({
            "id": id,
            "title": title,
            "author": "Rusted BG",
            "description": description,
            "category": category,
            "tags": tags,
            "thumbnail_url": format!("thumbnails/{id}.webp"),
            "preview_url": format!("previews/{id}.mp4"),
            "video_url": format!("wallpapers/{id}.mp4"),
            "resolution": "1920x1080",
            "duration_seconds": SECONDS,
            "size_bytes": bytes.len(),
            "sha256": sha,
            "featured": featured,
        }));
    }
    let catalog = serde_json::json!({ "schema_version": 1, "wallpapers": wallpapers });
    fs::write(out.join("catalog.json"), serde_json::to_string_pretty(&catalog)? + "\n")?;
    Ok(())
}

/// Moves `picture` toward `other`; `keep` is how much of `picture` remains.
fn mix(picture: &mut RgbaImage, other: &RgbaImage, keep: f32) {
    let keep = (keep * 256.0) as u32;
    for (a, b) in picture.iter_mut().zip(other.iter()) {
        *a = ((*a as u32 * keep + *b as u32 * (256 - keep)) >> 8) as u8;
    }
}
