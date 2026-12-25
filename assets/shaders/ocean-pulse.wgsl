const HORIZON: f32 = 0.16;

fn swell(p: vec2<f32>, fine: f32) -> f32 {
    let t = u.time * 0.42;
    var h = 0.55 * sin(p.x * 0.55 + p.y * 0.95 + t) + 0.36 * sin(-p.x * 0.80 + p.y * 1.35 + t * 1.2 + 1.0);
    h = h + 1.30 * noise(p * 0.95 + vec2<f32>(t * 0.45, -t * 0.55));
    h = h + 0.62 * noise(p * 2.2 + vec2<f32>(-t * 0.8, t * 0.5)) * mix(0.35, 1.0, fine);
    h = h + 0.30 * noise(p * 5.1 + vec2<f32>(t * 1.1, t * 0.9)) * fine;
    return h;
}

fn sky(p: vec2<f32>, moon: vec2<f32>) -> vec3<f32> {
    let h = max(p.y - HORIZON, 0.0);
    var c = mix(u.c2.rgb * 1.05, u.c0.rgb * 0.9, smoothstep(0.0, 0.36, h));
    c = c + u.c1.rgb * 0.28 * exp(-h * 13.0);
    let d = length(p - moon);
    let bank = fbm(vec2<f32>(p.x * 1.7 - u.time * 0.006, h * 7.0 + 2.0), 4);
    c = c + u.c3.rgb * (0.30 * exp(-d * 7.0) + 0.11 * exp(-d * 2.3));
    c = mix(c, u.c3.rgb * 1.06, smoothstep(pixel() * 1.5, -pixel() * 1.5, d - 0.036));
    let cloud = smoothstep(0.42, 0.78, bank) * smoothstep(0.0, 0.05, h);
    let lining = u.c2.rgb * 0.62 + u.c3.rgb * 0.24 * exp(-d * 5.0);
    return mix(c, lining, cloud * 0.72);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = view(in.uv);
    let moon = vec2<f32>(mix(0.26, 0.07, portrait()), HORIZON + 0.17);
    if (p.y > HORIZON) {
        return finish(sky(p, moon), in.uv, in.clip.xy);
    }

    // Cast the pixel onto a water plane one unit below the eye.
    let down = HORIZON - p.y;
    let z = 0.62 / (down + 0.004);
    // A phone shows a narrow strip of sea, where the nearest waves would fill the whole width.
    let near = portrait() * smoothstep(0.04, 0.32, down);
    let detail = mix(1.0, 2.6, portrait());
    let w = vec2<f32>(p.x * z * 1.6, z * 1.6) * detail;
    let fine = 1.0 / (1.0 + z * detail * 0.16);
    let e = 0.05 + z * detail * 0.012;
    let h = swell(w, fine);
    let gx = (swell(w + vec2<f32>(e, 0.0), fine) - h) / e;
    let gz = (swell(w + vec2<f32>(0.0, e), fine) - h) / e;
    let flatten = 1.0 / (1.0 + z * 0.10);
    let slope = vec2<f32>(gx, gz) * 0.20 * flatten;

    // Schlick fresnel against the grazing view angle.
    let facing = clamp(down * 1.25 + slope.y * 0.62, 0.0, 1.0);
    let fresnel = 0.05 + 0.95 * pow(1.0 - facing, 4.0);
    let mirror = vec2<f32>(p.x + slope.x * 0.34, HORIZON + clamp(down * 0.62 + slope.y * 0.42, 0.004, 0.6));
    var reflected = mix(u.c2.rgb * 1.05, u.c0.rgb, smoothstep(0.0, 0.36, mirror.y - HORIZON));
    reflected = reflected + u.c3.rgb * 0.20 * exp(-length((mirror - moon) * vec2<f32>(1.0, 0.45)) * 5.5);

    let body = mix(u.c0.rgb, u.c1.rgb, clamp(0.10 + 0.24 * h + 0.55 * slope.y, 0.0, 0.85));
    var c = mix(body, reflected, fresnel);
    // Light passing through thin crests.
    c = c + u.c1.rgb * 0.34 * smoothstep(1.35, 2.35, h) * flatten;

    // Moon glitter: facets whose slope sends the moon toward the eye.
    let lane = (p.x - moon.x * (1.0 - down * 0.35)) / (0.055 + down * mix(0.42, 0.20, portrait()));
    // Fine ripples break the light on the nearest waves into glints.
    let ripple = noise(w * vec2<f32>(3.1, 6.3) + vec2<f32>(u.time * 0.5, -u.time * 0.7))
        + noise(w * vec2<f32>(6.7, 13.0) - vec2<f32>(u.time * 0.6, u.time * 0.4)) - 1.25;
    let glint = mix(1.0, smoothstep(-0.15, 0.55, ripple), near);
    let facet = pow(clamp(0.5 + slope.y * 1.5 + 0.35 * slope.x + ripple * 0.45 * near, 0.0, 1.0), 5.0) * glint;
    c = c + u.c3.rgb * facet * exp(-lane * lane) * (0.55 + 1.5 * fine) * (1.0 - 0.72 * near);
    // The pulse: a slow ring of light travelling through the water.
    let ring = fract(u.time * 0.035) * 26.0;
    let away = length(w / detail - vec2<f32>(0.6, 2.0)) + (h - 1.0) * 0.5;
    c = c + u.c1.rgb * 0.24 * exp(-pow((away - ring) * 0.75, 2.0)) * (1.0 - ring / 26.0);

    c = mix(c, u.c2.rgb * 1.05 + u.c1.rgb * 0.22, exp(-down * 38.0) * 0.75);
    return finish(c, in.uv, in.clip.xy);
}
