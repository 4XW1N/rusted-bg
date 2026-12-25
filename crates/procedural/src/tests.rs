use super::*;

/// Every shader compiles, draws something, and moves.
#[test]
fn shaders_render_and_animate() {
    let instance = create_instance();
    let (_, device, queue) = create_device(&instance).expect("a DirectX 12 adapter (WARP is enough)");
    let engine = Engine::new(device, queue, wgpu::TextureFormat::Bgra8Unorm);
    for id in ShaderId::ALL {
        let params = ProcParams::for_shader(id);
        let a = engine.snapshot(id, &params, 10.0, 160, 90).unwrap();
        let b = engine.snapshot(id, &params, 14.0, 160, 90).unwrap();
        let bright = a.pixels().map(|p| p.0[..3].iter().map(|v| *v as u64).sum::<u64>()).sum::<u64>();
        assert!(bright / (160 * 90) > 12, "{id:?} is nearly black");
        assert_ne!(a.as_raw(), b.as_raw(), "{id:?} does not move");
    }
}
