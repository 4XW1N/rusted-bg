use super::*;

/// Every shader compiles, draws something, and moves.
#[test]
fn shaders_render_and_animate() {
    let instance = create_instance();
    let (_, device, queue) = create_device(&instance).expect("a graphics adapter (a software one is enough)");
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

/// Known BT.709 colours come out right, and "fit" leaves black bars at the sides.
#[test]
fn video_frames_keep_their_colours() {
    let (_, device, queue) = create_device(&create_instance()).expect("a graphics adapter (a software one is enough)");
    let engine = Engine::new(device, queue, wgpu::TextureFormat::Bgra8Unorm);
    for (yuv, rgb) in [
        ([235, 128, 128], [255, 255, 255]),
        ([16, 128, 128], [0, 0, 0]),
        ([63, 102, 240], [255, 0, 0]),
        ([173, 42, 26], [0, 255, 0]),
        ([32, 240, 118], [0, 0, 255]),
    ] {
        let video = engine.video((6, 6));
        let planes = [vec![yuv[0]; 36], vec![yuv[1]; 9], vec![yuv[2]; 9]];
        engine.upload_video(&video, [&planes[0], &planes[1], &planes[2]]);
        engine.place_video(&video, (6, 6), shared::ScaleMode::Fit, 60, 20);
        let shot = engine.read_back(60, 20, |pass| engine.draw_video(&video, pass)).unwrap();
        let center = shot.get_pixel(30, 10).0;
        for (got, want) in center.into_iter().zip(rgb) {
            assert!(got.abs_diff(want) <= 3, "{yuv:?} became {center:?} instead of {rgb:?}");
        }
        assert_eq!(shot.get_pixel(2, 10).0, [0, 0, 0, 255]);
    }
}
