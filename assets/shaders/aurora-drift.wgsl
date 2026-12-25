const SHORE: f32 = -0.27;

fn curtain(p: vec2<f32>, layer: f32) -> vec3<f32> {
    let t = u.time * (0.045 + layer * 0.012);
    let x = p.x * (0.9 + layer * 0.25) + layer * 3.1;
    // The lower hem of the curtain: slow folds plus finer drift.
    let fold = (noise(vec2<f32>(x * 1.3 + t, layer * 9.0 + t * 0.5)) - 0.5) * 0.44
        + (noise(vec2<f32>(x * 3.4 - t * 1.3, layer * 5.0 + 2.0)) - 0.5) * 0.13;
    let hem = -0.045 + layer * 0.10 + fold;
    let d = p.y - hem;
    // Vertical rays, stretched along the field lines.
    let warp = x + fold * 1.4 + d * 0.10;
    let rays = 0.42 + 0.58 * noise(vec2<f32>(warp * 15.0 + t * 2.0, t * 1.1 + layer))
        * (0.55 + 0.75 * noise(vec2<f32>(warp * 43.0 - t * 3.0, layer * 3.0)));
    let tall = 0.13 + 0.22 * noise(vec2<f32>(x * 1.9 - t, 4.0 + layer));
    let body = smoothstep(-0.028, 0.020, d) * exp(-max(d, 0.0) / tall);
    let patchy = smoothstep(0.18, 0.72, noise(vec2<f32>(x * 0.9 - t * 0.7, 20.0 + layer * 7.0 + t * 0.3)));
    let up = clamp(d / (tall * 2.4), 0.0, 1.0);
    var tint = mix(u.c1.rgb, u.c2.rgb, smoothstep(0.05, 0.55, up));
    tint = mix(tint, u.c3.rgb, smoothstep(0.45, 1.0, up));
    let edge = exp(-abs(d - 0.012) * 48.0) * 0.38;
    return tint * (body * rays + edge * rays) * patchy * (0.95 - layer * 0.18);
}

fn sky(p: vec2<f32>, with_stars: bool) -> vec3<f32> {
    let h = clamp((p.y - SHORE) / 0.8, 0.0, 1.0);
    var c = mix(u.c0.rgb * 1.9 + u.c2.rgb * 0.10, u.c0.rgb * 0.65, h);
    var glow = curtain(p, 0.0) + curtain(p, 1.0) + curtain(p, 2.0);
    if (with_stars) {
        c = c + stars(p, u.density) * 0.75 * (1.0 - clamp(dot(glow, vec3<f32>(0.4)), 0.0, 0.8));
    }
    // Diffuse light the aurora casts into the air.
    c = c + mix(u.c1.rgb, u.c2.rgb, 0.5) * 0.10 * exp(-abs(p.y - 0.04) * 4.0);
    return c + glow;
}

// Height of a conifer treeline above the shore.
fn trees(x: f32, scale: f32, seed: f32) -> f32 {
    let g = x * scale;
    var h = 0.0;
    for (var k = -1; k <= 1; k = k + 1) {
        let id = floor(g) + f32(k);
        let r = hash22(vec2<f32>(id, seed));
        let centre = id + 0.25 + 0.5 * r.x;
        let tall = 0.4 + 0.6 * r.y;
        let d = abs(g - centre);
        // Stepped branches make a spruce silhouette.
        let taper = 1.0 - d * (2.1 - 0.5 * r.x);
        let steps = 0.055 * abs(fract(taper * 7.0) - 0.5);
        h = max(h, tall * (taper + steps));
    }
    return max(h, 0.0);
}

fn land(p: vec2<f32>) -> vec2<f32> {
    let hill = 0.035 + 0.085 * noise(vec2<f32>(p.x * 1.5 + 3.0, 1.0)) * smoothstep(0.0, 0.9, abs(p.x + 0.1));
    let back = hill + trees(p.x, 34.0, 3.0) * 0.030;
    let front = hill * 0.34 + trees(p.x + 0.3, 20.0, 8.0) * 0.060 * (0.35 + smoothstep(0.1, 0.8, abs(p.x)));
    return vec2<f32>(back, front);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = view(in.uv);
    let mirrored = p.y < SHORE;
    var q = p;
    let depth = SHORE - p.y;
    if (mirrored) {
        let wobble = (noise(vec2<f32>(p.x * 7.0, depth * 90.0 - u.time * 0.35)) - 0.5) * (0.006 + depth * 0.10);
        q = vec2<f32>(p.x + wobble, SHORE + depth * 1.35 + abs(wobble) * 0.6);
    }
    var c = sky(q, !mirrored);
    let heights = land(q);
    let h = q.y - SHORE;
    let aa = pixel() * 1.2;
    let mist = mix(u.c1.rgb, u.c2.rgb, 0.6);
    c = mix(c, u.c0.rgb * 0.80 + mist * 0.055, smoothstep(aa, -aa, h - heights.x));
    c = c + mist * 0.05 * exp(-abs(h - 0.02) * 40.0);
    c = mix(c, u.c0.rgb * 0.26, smoothstep(aa, -aa, h - heights.y));
    if (mirrored) {
        c = c * mix(0.60, 0.28, smoothstep(0.0, 0.24, depth)) + u.c0.rgb * 0.25;
        c = c + mist * 0.10 * exp(-depth * 190.0);
    }
    return finish(c, in.uv, in.clip.xy);
}
