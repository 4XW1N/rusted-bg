//! `cargo run -p procedural --example snap -- OUT_DIR [WIDTH HEIGHT]` renders each wallpaper to a PNG.
use shared::{ProcParams, ShaderId};
fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(args.first().map(String::as_str).unwrap_or("."));
    let size = |i: usize, d| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (w, h) = (size(1, 1280), size(2, 720));
    let (_, device, queue) = procedural::create_device(&procedural::create_instance())?;
    let engine = procedural::Engine::new(device, queue, wgpu::TextureFormat::Bgra8Unorm);
    for id in ShaderId::ALL {
        engine
            .snapshot(id, &ProcParams::for_shader(id), 42.0, w, h)?
            .save(dir.join(format!("{}.png", id.spec().slug)))?;
    }
    Ok(())
}
