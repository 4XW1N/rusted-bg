fn crest(x: f32, i: f32, t: f32) -> f32 {
    let k = i * 1.7;
    return 0.105 * sin(x * (1.15 + i * 0.07) + t * (0.55 + i * 0.05) + k * 2.1)
        + 0.050 * sin(x * (2.30 - i * 0.12) - t * (0.42 + i * 0.03) + k * 3.7)
        + 0.020 * sin(x * 3.9 + t * 0.62 + k * 5.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = view(in.uv);
    let t = u.time * 0.30;
    // Gentle diagonal so the folds do not read as a chart.
    let q = vec2<f32>(p.x * 0.96 + p.y * 0.30, p.y - p.x * 0.17);

    var c = u.c0.rgb * (0.75 + 0.5 * in.uv.y);
    c = c + u.c1.rgb * 0.42 * exp(-length(p - vec2<f32>(0.45, 0.34)) * 2.3);

    for (var n = 0; n < 8; n = n + 1) {
        let i = f32(n);
        let level = 0.37 - i * 0.118;
        let y = level + crest(q.x, i, t);
        // Slope of the crest tilts the sheet's surface toward or away from the light.
        let slope = (crest(q.x + 0.02, i, t) - crest(q.x - 0.02, i, t)) / 0.04;
        let d = (y - q.y) / sqrt(1.0 + slope * slope);
        let lit = clamp(0.5 + slope * 1.25 + 0.30 * sin(q.x * 1.4 + i * 1.9 + t * 0.7), 0.0, 1.0);

        // Contact shadow this sheet throws on the ones behind it.
        c = c * (1.0 - 0.48 * exp(-max(-d, 0.0) * 13.0));

        let into = max(d, 0.0);
        let sheen = exp(-into * (7.0 + 5.0 * (1.0 - lit)));
        var sheet = mix(u.c0.rgb * 1.15, u.c1.rgb, 0.16 + 0.84 * exp(-into * 4.2));
        sheet = mix(sheet, u.c2.rgb, sheen * (0.18 + 0.82 * lit));
        sheet = mix(sheet, u.c3.rgb, exp(-into * 46.0) * lit * lit * 0.85);
        // Soft secondary reflection deeper in the fold.
        sheet = sheet + u.c2.rgb * 0.16 * lit * exp(-pow((into - 0.115) * 15.0, 2.0));
        let aa = pixel() * 1.3;
        c = mix(c, sheet, smoothstep(-aa, aa, d));
    }

    // Sparks lifting off the folds.
    for (var n = 0; n < 2; n = n + 1) {
        let cells = 7.0 + f32(n) * 5.0;
        var g = p * cells + vec2<f32>(sin(u.time * 0.12 + f32(n)) * 0.6, -u.time * (0.16 + 0.07 * f32(n)));
        let id = floor(g);
        let r = hash22(id + f32(n) * 31.0);
        if (r.x < u.density * 0.6) {
            let centre = 0.5 + 0.28 * vec2<f32>(sin(u.time * 0.4 + r.y * 30.0), cos(u.time * 0.3 + r.x * 50.0));
            let d = length(fract(g) - centre);
            let pulse = 0.5 + 0.5 * sin(u.time * (0.6 + r.y) + r.y * 20.0);
            c = c + (u.c3.rgb * smoothstep(0.035, 0.0, d) + u.c2.rgb * 0.16 * smoothstep(0.22, 0.0, d)) * pulse * 0.85;
        }
    }
    return finish(c, in.uv, in.clip.xy);
}
