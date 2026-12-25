//! `cargo run -p procedural --example snap -- OUT_DIR [WIDTH HEIGHT [all [SECONDS]]]` renders each wallpaper to a PNG,
//! or with `all` one for each of its palettes, numbered as in the list.
use shared::{ProcParams, ShaderId};
fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(args.first().map(String::as_str).unwrap_or("."));
    let size = |i: usize, d| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (w, h) = (size(1, 1280), size(2, 720));
    let seconds = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(42.0);
    let (_, device, queue) = procedural::create_device(&procedural::create_instance())?;
    let engine = procedural::Engine::new(device, queue, wgpu::TextureFormat::Bgra8Unorm);
    for id in ShaderId::ALL {
        let spec = id.spec();
        let mut params = ProcParams::for_shader(id);
        if args.get(3).is_some_and(|a| a == "all") {
            for (i, (_, palette)) in spec.palettes.iter().enumerate() {
                params.palette = *palette;
                engine.snapshot(id, &params, seconds, w, h)?.save(dir.join(format!("{}-{i}.png", spec.slug)))?;
            }
        } else {
            engine.snapshot(id, &params, 42.0, w, h)?.save(dir.join(format!("{}.png", spec.slug)))?;
        }
    }
    Ok(())
}
