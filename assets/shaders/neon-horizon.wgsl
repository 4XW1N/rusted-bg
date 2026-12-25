const WATERLINE: f32 = -0.17;

fn ridge(x: f32, seed: f32, freq: f32) -> f32 {
    // Angular peaks: folded value noise with a little fine detail.
    var h = 1.0 - abs(noise(vec2<f32>(x * freq, seed)) * 2.0 - 1.0);
    h = h * 0.65 + 0.25 * (1.0 - abs(noise(vec2<f32>(x * freq * 2.3, seed + 5.0)) * 2.0 - 1.0));
    return h + 0.10 * noise(vec2<f32>(x * freq * 7.0, seed + 11.0));
}

fn scene(p: vec2<f32>, detail: f32) -> vec3<f32> {
    let h = p.y - WATERLINE;
    // c3.w is how far the sun has risen: always 1 for wallpapers, animated by the setup.
    let sun_pos = vec2<f32>(0.0, 0.075 - (1.0 - u.c3.w) * 0.42);
    let to_sun = length(p - sun_pos);

    // Sky: night colour falling into a wide band of horizon glow.
    var c = mix(u.c1.rgb, u.c0.rgb, smoothstep(-0.04, 0.52, h));
    c = mix(c, u.c2.rgb, 0.62 * mix(0.4, 1.0, u.c3.w) * exp(-max(h, 0.0) * 9.0));
    c = c + u.c1.rgb * 0.50 * exp(-to_sun * 3.4);
    let star_fade = smoothstep(0.22, 0.6, h) * detail;
    if (star_fade > 0.0) {
        c = c + stars(p + vec2<f32>(u.time * 0.0008, 0.0), u.density) * star_fade * 0.8;
    }
    // Thin, slow cloud streaks lit from below.
    let streak = fbm(vec2<f32>(p.x * 1.6 + u.time * 0.012, p.y * 11.0), 3);
    c = mix(c, u.c2.rgb, smoothstep(0.52, 0.85, streak) * 0.34 * exp(-abs(h - 0.24) * 7.0));

    // Sun with slits that widen toward its base and sink slowly.
    let r = mix(0.195, 0.150, portrait());
    let disc = smoothstep(pixel() * 1.5, -pixel() * 1.5, to_sun - r);
    let v = (p.y - sun_pos.y) / r;
    let band = fract(v * 5.5 + u.time * 0.05);
    let cut = clamp(0.10 - v * 0.42, 0.0, 0.7) * step(v, 0.22);
    let slit = smoothstep(cut - 0.04, cut + 0.04, band);
    let sun = mix(mix(u.c1.rgb, u.c2.rgb, 0.45), mix(u.c2.rgb, vec3<f32>(1.0), 0.45), smoothstep(-1.0, 0.8, v));
    c = mix(c, sun * 1.08, disc * mix(1.0, slit, step(v, 0.22)));
    c = c + u.c2.rgb * 0.30 * exp(-max(to_sun - r, 0.0) * 13.0) * (1.0 - disc);

    // Four mountain layers, far to near: darker, taller at the sides, faster parallax.
    for (var i = 0; i < 4; i = i + 1) {
        let f = f32(i);
        let x = p.x + u.time * (0.0016 + 0.0016 * f) + f * 7.3;
        let valley = smoothstep(0.02, 0.95 - f * 0.08, abs(p.x));
        let base = 0.05 - f * 0.013;
        let height = base + ridge(x, f * 13.0 + 2.0, 2.0 + f * 0.7) * (0.045 + (0.13 + f * 0.035) * valley);
        let mask = smoothstep(pixel() * 1.2, -pixel() * 1.2, h - height);
        let haze = 0.66 - f * 0.18;
        var rock = mix(u.c3.rgb * (0.95 - f * 0.22), mix(u.c1.rgb, u.c2.rgb, 0.3), haze * 0.75);
        // Mist gathers at the foot of each range.
        rock = mix(rock, mix(u.c1.rgb, u.c2.rgb, 0.4), (0.50 - f * 0.10) * exp(-max(h, 0.0) * 26.0));
        // Rim light on the crest nearest the sun.
        rock = rock + u.c2.rgb * 0.34 * exp(-(height - h) * 85.0) * exp(-abs(p.x) * 2.4) * (1.0 - f * 0.2);
        c = mix(c, rock, mask);
    }
    return c;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = view(in.uv);
    if (p.y >= WATERLINE) {
        return finish(scene(p, 1.0), in.uv, in.clip.xy);
    }
    // Water: the mirrored scene, broken up by ripples that grow toward the viewer.
    let depth = WATERLINE - p.y;
    let z = 0.055 / (depth + 0.012);
    let ripple = noise(vec2<f32>(p.x * z * 5.0, z * 26.0 - u.time * 0.55)) - 0.5
        + 0.6 * (noise(vec2<f32>(p.x * z * 11.0 + 4.0, z * 58.0 + u.time * 0.4)) - 0.5);
    let spread = smoothstep(0.0, 0.30, depth);
    let q = vec2<f32>(p.x + ripple * 0.055 * (0.3 + spread), WATERLINE + depth * 0.92 + ripple * 0.10 * spread + 0.001);
    // Under a cold sun the water must not turn the reflection warm.
    let cold = smoothstep(0.0, 0.10, u.c2.b - u.c2.r);
    var c = scene(q, 0.0) * mix(vec3<f32>(0.70, 0.66, 0.76), vec3<f32>(0.56, 0.68, 0.80), cold);
    c = mix(c, u.c0.rgb * 0.75, smoothstep(0.02, 0.40, depth) * 0.72);
    // Glitter path under the sun.
    let path = exp(-abs(p.x) * (6.5 - 5.0 * spread)) * smoothstep(0.12, 0.42, ripple);
    c = c + u.c2.rgb * path * 0.55 * u.c3.w * (1.0 - spread * 0.55);
    c = c + u.c2.rgb * 0.30 * exp(-depth * 170.0);
    return finish(c, in.uv, in.clip.xy);
}
