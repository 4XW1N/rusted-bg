const HORIZON: f32 = 0.03;

// Coverage of a line of half-width `w` at integer positions, filtered over a footprint `f`.
fn line(x: f32, w: f32, f: f32) -> f32 {
    let d = abs(fract(x - 0.5) - 0.5);
    let sharp = smoothstep(w + f, w - f * 0.5, d);
    // Once a cell is smaller than a pixel, fall back to its average.
    return mix(sharp, 2.0 * w, clamp(f * 1.6 - 0.4, 0.0, 1.0));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = view(in.uv);
    let h = p.y - HORIZON;
    let glow = exp(-abs(h) * 8.5);
    let core = exp(-abs(h) * 60.0);
    let wide = exp(-p.x * p.x * 1.1);
    var c: vec3<f32>;

    if (h > 0.0) {
        c = mix(u.c0.rgb * 1.5, u.c0.rgb * 0.7, smoothstep(0.0, 0.45, h));
        let haze = fbm(vec2<f32>(p.x * 1.5 + u.time * 0.008, h * 3.2 - u.time * 0.004), 4);
        c = c + u.c1.rgb * smoothstep(0.35, 0.85, haze) * 0.34 * exp(-h * 2.6);

        // Planet: a dark disc with one lit limb, partly below the horizon.
        let centre = mix(vec2<f32>(-0.36, HORIZON + 0.16), vec2<f32>(-0.05, HORIZON + 0.19), portrait());
        let r = mix(0.185, 0.125, portrait());
        let d = length(p - centre);
        let disc = smoothstep(pixel() * 1.5, -pixel() * 1.5, d - r);
        let n = (p - centre) / r;
        c = c + stars(p, u.density) * smoothstep(0.02, 0.25, h) * (1.0 - disc);
        let bulge = sqrt(max(1.0 - dot(n, n), 0.0));
        let sun = clamp(dot(vec3<f32>(n, bulge), normalize(vec3<f32>(0.72, 0.62, 0.10))), 0.0, 1.0);
        let bands = 0.80 + 0.20 * noise(vec2<f32>(n.x * 0.8 + 3.0, (n.y + n.x * 0.22) * 7.0));
        let surface = u.c0.rgb * 0.9 + u.c3.rgb * sun * bands * 1.15 + u.c2.rgb * pow(sun, 3.0) * 0.32;
        c = mix(c, surface, disc);
        let limb = clamp(dot(normalize(p - centre), normalize(vec2<f32>(0.72, 0.62))), 0.0, 1.0);
        c = c + u.c2.rgb * exp(-abs(d - r) * 58.0) * limb * 0.62;

        c = c + u.c1.rgb * glow * (0.35 + 0.65 * wide);
        // Distant ridge silhouettes.
        let ridge = 0.012 + 0.052 * noise(vec2<f32>(p.x * 5.0 + 9.0, 2.0)) * smoothstep(0.05, 0.7, abs(p.x - 0.1))
            + 0.012 * noise(vec2<f32>(p.x * 19.0, 6.0));
        let mask = smoothstep(pixel(), -pixel(), h - ridge);
        c = mix(c, u.c0.rgb * 0.75 + u.c1.rgb * 0.22 * exp(-h * 45.0), mask * 0.92);
    } else {
        let z = 0.16 / max(-h, 0.0008);
        let gx = p.x * z * 5.0;
        let gz = z * 2.6 + u.time * 0.28;
        let fx = pixel() * z * 5.0;
        let fz = pixel() * z * 2.6 / max(-h, 0.0008);
        let near = exp(-z * 0.10);
        let grid = max(line(gx, 0.014, fx), line(gz, 0.014, fz));
        let halo = max(line(gx, 0.02, fx + 0.13), line(gz, 0.02, fz + 0.13));
        c = u.c0.rgb * (0.55 + 0.35 * glow);
        // Floor picks up the horizon light, broken by a faint sheen.
        c = c + u.c1.rgb * glow * (0.18 + 0.34 * wide);
        c = c + u.c1.rgb * halo * 0.26 * (0.3 + near);
        c = c + u.c2.rgb * grid * (0.35 + 0.65 * near);
        // A pulse of light runs along the grid toward the horizon.
        let sweep = fract(u.time * 0.06) * 9.0;
        c = c + u.c2.rgb * grid * exp(-pow((z - sweep) * 1.5, 2.0)) * 0.9 * (1.0 - sweep / 9.0);
    }
    c = c + mix(u.c1.rgb, vec3<f32>(1.0), 0.45) * core * (0.25 + 0.75 * wide) * 0.8;
    return finish(c, in.uv, in.clip.xy);
}
