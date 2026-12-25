// Draws a still picture with a scale mode. `dst` and `src` are [left, top, right, bottom], 0..1.
struct Placement {
    src: vec4<f32>,
    dst: vec4<f32>,
};

@group(0) @binding(0) var<uniform> place: Placement;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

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
    return vec4<f32>(textureSample(picture, smooth_sampler, in.uv).rgb, 1.0);
}
