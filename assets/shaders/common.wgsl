// Shared by every procedural wallpaper. Colours are display-referred (sRGB) throughout.

struct Params {
    resolution: vec2<f32>,
    time: f32,
    brightness: f32,
    offset: vec2<f32>,
    scale: f32,
    density: f32,
    c0: vec4<f32>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    c3: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Params;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    // One triangle that covers the screen; uv has its origin at the top left.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: VsOut;
    out.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

// Centred coordinates: y runs from -0.5 (bottom) to 0.5 (top) at scale 1.
fn view(uv: vec2<f32>) -> vec2<f32> {
    var p = uv - 0.5;
    p.y = -p.y;
    p.x = p.x * u.resolution.x / u.resolution.y;
    return p / u.scale - vec2<f32>(u.offset.x, u.offset.y);
}

// 0 on wide and square screens, 1 on phones held upright. Scenes use it to bring what sits
// at the sides into a narrow frame.
fn portrait() -> f32 {
    return 1.0 - smoothstep(0.6, 0.95, u.resolution.x / u.resolution.y);
}

// Size of one output pixel in view() units, for resolution-independent antialiasing.
fn pixel() -> f32 {
    return 1.0 / (u.resolution.y * u.scale);
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q = q + dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q = q + dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn fbm(p: vec2<f32>, octaves: i32) -> f32 {
    var q = p;
    var sum = 0.0;
    var amp = 0.5;
    for (var i = 0; i < octaves; i = i + 1) {
        sum = sum + amp * noise(q);
        q = vec2<f32>(0.8 * q.x - 0.6 * q.y, 0.6 * q.x + 0.8 * q.y) * 2.03 + 17.0;
        amp = amp * 0.5;
    }
    return sum;
}

// Sparse twinkling stars. `density` 0..1 decides how many cells hold one.
fn stars(p: vec2<f32>, density: f32) -> f32 {
    var total = 0.0;
    for (var layer = 0; layer < 2; layer = layer + 1) {
        let cells = 26.0 + f32(layer) * 22.0;
        let g = p * cells;
        let id = floor(g);
        let r = hash22(id + f32(layer) * 71.0);
        if (r.x < density * 0.55) {
            let centre = 0.2 + 0.6 * hash22(id + 9.0);
            let d = length(fract(g) - centre);
            let size = 0.035 + 0.05 * r.y * r.y;
            let twinkle = 0.7 + 0.3 * sin(u.time * (0.5 + r.y * 1.4) + r.y * 40.0);
            total = total + smoothstep(size, 0.0, d) * (0.35 + 0.65 * r.y) * twinkle;
        }
    }
    return total;
}

// Brightness, soft highlight roll-off, vignette, and dither to hide banding in dark gradients.
fn finish(color: vec3<f32>, uv: vec2<f32>, clip: vec2<f32>) -> vec4<f32> {
    let q = uv - 0.5;
    var c = max(color, vec3<f32>(0.0)) * (1.0 - dot(q, q) * 0.45) * u.brightness;
    let over = max(c - 0.8, vec3<f32>(0.0));
    c = min(c, vec3<f32>(0.8)) + 0.2 * (1.0 - exp(-over * 5.0));
    c = c + (hash21(clip) + hash21(clip + 57.0) - 1.0) / 255.0;
    return vec4<f32>(c, 1.0);
}
