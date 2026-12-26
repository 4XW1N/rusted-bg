// Draws a video frame with a scale mode. The planes hold BT.709 colours in limited range.
struct Placement {
    src: vec4<f32>,
    dst: vec4<f32>,
};

@group(0) @binding(0) var<uniform> place: Placement;
@group(0) @binding(1) var luma: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;
@group(0) @binding(3) var blue: texture_2d<f32>;
@group(0) @binding(4) var red: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let at = mix(place.dst.xy, place.dst.zw, corner);
    var out: VsOut;
    out.clip = vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    out.uv = mix(place.src.xy, place.src.zw, corner);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let y = (textureSample(luma, smooth_sampler, in.uv).r * 255.0 - 16.0) / 219.0;
    let u = (textureSample(blue, smooth_sampler, in.uv).r * 255.0 - 128.0) / 224.0;
    let v = (textureSample(red, smooth_sampler, in.uv).r * 255.0 - 128.0) / 224.0;
    let color = vec3<f32>(y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u);
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
