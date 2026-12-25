@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = view(in.uv);
    let source = mix(vec2<f32>(0.72, 0.62), vec2<f32>(0.26, 0.56), portrait());
    let away = p - source;
    let dist = length(away);
    let angle = atan2(away.y, away.x);

    // Base: shadow to warm haze, following the light.
    var c = mix(u.c1.rgb, u.c0.rgb, smoothstep(0.10, 1.45, dist));
    let smoke = fbm(p * 1.7 + vec2<f32>(u.time * 0.012, u.time * 0.007), 4);
    c = c * (0.72 + 0.62 * smoke);

    // Shafts of light: angular noise, fading with distance.
    let shafts = noise(vec2<f32>(angle * 9.0 + u.time * 0.018, u.time * 0.025)) * 0.6
        + noise(vec2<f32>(angle * 23.0 - u.time * 0.022, 7.0)) * 0.4;
    let beam = smoothstep(0.34, 0.86, shafts) * exp(-dist * 1.15);
    c = c + u.c2.rgb * beam * 0.62 * (0.65 + 0.6 * smoke);
    c = c + u.c2.rgb * (0.62 * exp(-dist * 3.0) + 0.20 * exp(-dist * 1.2));

    // Four depths of dust. Near motes are large, soft and faint; far ones small and crisp.
    let light = 0.22 + 1.05 * exp(-dist * 1.25) + beam * 0.9;
    for (var n = 0; n < 4; n = n + 1) {
        let f = f32(n);
        let cells = 15.0 - f * 3.6;
        let drift = vec2<f32>(u.time * (0.020 + 0.012 * f) + 0.25 * sin(u.time * 0.07 + f), u.time * (0.012 + 0.010 * f));
        let g = p * cells + drift * cells * 0.35 + f * 19.0;
        let id = floor(g);
        let r = hash22(id + f * 47.0);
        if (r.x < 0.06 + u.density * 0.72) {
            let k = hash22(id + 11.0);
            let sway = 0.13 * vec2<f32>(sin(u.time * (0.2 + 0.25 * k.x) + k.y * 6.3), cos(u.time * (0.17 + 0.2 * k.y) + k.x * 6.3));
            let d = length(fract(g) - (0.34 + 0.32 * k) - sway);
            let size = (0.022 + 0.034 * r.y) * (1.0 + f * 1.05);
            let soft = 0.35 + 0.6 * f / 3.0;
            let mote = smoothstep(size, size * (1.0 - soft), d);
            let glint = 0.55 + 0.45 * sin(u.time * (0.35 + k.x * 0.7) + k.y * 25.0);
            c = c + mix(u.c3.rgb, u.c2.rgb, f / 4.5) * mote * light * glint * (0.85 - f * 0.19);
        }
    }
    return finish(c, in.uv, in.clip.xy);
}
