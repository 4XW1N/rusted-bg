#version 300 es

precision highp float;
precision highp int;

struct Params {
    vec2 resolution;
    float time;
    float brightness;
    vec2 offset;
    float scale;
    float density;
    vec4 c0_;
    vec4 c1_;
    vec4 c2_;
    vec4 c3_;
};
struct VsOut {
    vec4 clip;
    vec2 uv;
};
const float WATERLINE = -0.17;

layout(std140) uniform Params_block_0Fragment { Params _group_0_binding_0_fs; };

smooth in vec2 _vs2fs_location0;
layout(location = 0) out vec4 _fs2p_location0;

vec2 view(vec2 uv) {
    vec2 p = vec2(0.0);
    p = (uv - vec2(0.5));
    float _e7 = p.y;
    p.y = -(_e7);
    float _e11 = p.x;
    float _e15 = _group_0_binding_0_fs.resolution.x;
    float _e20 = _group_0_binding_0_fs.resolution.y;
    p.x = ((_e11 * _e15) / _e20);
    vec2 _e22 = p;
    float _e25 = _group_0_binding_0_fs.scale;
    float _e31 = _group_0_binding_0_fs.offset.x;
    float _e35 = _group_0_binding_0_fs.offset.y;
    return ((_e22 / vec2(_e25)) - vec2(_e31, _e35));
}

float portrait() {
    float _e3 = _group_0_binding_0_fs.resolution.x;
    float _e7 = _group_0_binding_0_fs.resolution.y;
    return (1.0 - smoothstep(0.6, 0.95, (_e3 / _e7)));
}

float pixel() {
    float _e3 = _group_0_binding_0_fs.resolution.y;
    float _e6 = _group_0_binding_0_fs.scale;
    return (1.0 / (_e3 * _e6));
}

float hash21_(vec2 p_1) {
    vec3 q = vec3(0.0);
    q = fract((vec3(p_1.x, p_1.y, p_1.x) * 0.1031));
    vec3 _e9 = q;
    vec3 _e10 = q;
    vec3 _e11 = q;
    q = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33)))));
    float _e20 = q.x;
    float _e22 = q.y;
    float _e25 = q.z;
    return fract(((_e20 + _e22) * _e25));
}

vec2 hash22_(vec2 p_2) {
    vec3 q_1 = vec3(0.0);
    q_1 = fract((vec3(p_2.x, p_2.y, p_2.x) * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e12 = q_1;
    vec3 _e13 = q_1;
    vec3 _e14 = q_1;
    q_1 = (_e12 + vec3(dot(_e13, (_e14.yzx + vec3(33.33)))));
    vec3 _e22 = q_1;
    vec3 _e24 = q_1;
    vec3 _e27 = q_1;
    return fract(((_e22.xx + _e24.yz) * _e27.zy));
}

uniform highp sampler2D noise_table;

float noise(vec2 p) {
    vec2 cell = floor(p);
    vec2 f = p - cell;
    vec2 s = f * f * (3.0 - 2.0 * f);
    vec4 k = texelFetch(noise_table, ivec2(cell) & 255, 0);
    vec2 row = mix(k.xz, k.yw, s.x);
    return mix(row.x, row.y, s.y);
}

float fbm(vec2 p_4, int octaves) {
    vec2 q_2 = vec2(0.0);
    float sum = 0.0;
    float amp = 0.5;
    int i_1 = 0;
    q_2 = p_4;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e44 = i_1;
            i_1 = (_e44 + 1);
        }
        loop_init = false;
        int _e9 = i_1;
        if ((_e9 < octaves)) {
        } else {
            break;
        }
        {
            float _e11 = sum;
            float _e12 = amp;
            vec2 _e13 = q_2;
            float _e14 = noise(_e13);
            sum = (_e11 + (_e12 * _e14));
            float _e18 = q_2.x;
            float _e22 = q_2.y;
            float _e27 = q_2.x;
            float _e31 = q_2.y;
            q_2 = ((vec2(((0.8 * _e18) - (0.6 * _e22)), ((0.6 * _e27) + (0.8 * _e31))) * 2.03) + vec2(17.0));
            float _e41 = amp;
            amp = (_e41 * 0.5);
        }
    }
    float _e47 = sum;
    return _e47;
}

float stars(vec2 p_5, float density) {
    float total = 0.0;
    int layer = 0;
    bool loop_init_1 = true;
    while(true) {
        if (!loop_init_1) {
            int _e76 = layer;
            layer = (_e76 + 1);
        }
        loop_init_1 = false;
        int _e6 = layer;
        if ((_e6 < 2)) {
        } else {
            break;
        }
        {
            int _e9 = layer;
            float cells = (26.0 + (float(_e9) * 22.0));
            vec2 g = (p_5 * cells);
            vec2 id = floor(g);
            int _e17 = layer;
            vec2 _e23 = hash22_((id + vec2((float(_e17) * 71.0))));
            if ((_e23.x < (density * 0.55))) {
                vec2 _e31 = hash22_((id + vec2(9.0)));
                vec2 centre = (vec2(0.2) + (0.6 * _e31));
                float d = length((fract(g) - centre));
                float size = (0.035 + ((0.05 * _e23.y) * _e23.y));
                float _e49 = _group_0_binding_0_fs.time;
                float twinkle = (0.7 + (0.3 * sin(((_e49 * (0.5 + (_e23.y * 1.4))) + (_e23.y * 40.0)))));
                float _e65 = total;
                total = (_e65 + ((smoothstep(size, 0.0, d) * (0.35 + (0.65 * _e23.y))) * twinkle));
            }
        }
    }
    float _e79 = total;
    return _e79;
}

vec4 finish(vec3 color, vec2 uv_1, vec2 clip) {
    vec3 c_1 = vec3(0.0);
    vec2 q_3 = (uv_1 - vec2(0.5));
    float _e17 = _group_0_binding_0_fs.brightness;
    c_1 = ((max(color, vec3(0.0)) * (1.0 - (dot(q_3, q_3) * 0.45))) * _e17);
    vec3 _e20 = c_1;
    vec3 over = max((_e20 - vec3(0.8)), vec3(0.0));
    vec3 _e27 = c_1;
    c_1 = (min(_e27, vec3(0.8)) + (0.2 * (vec3(1.0) - exp((-(over) * 5.0)))));
    vec3 _e41 = c_1;
    float _e42 = hash21_(clip);
    float _e46 = hash21_((clip + vec2(57.0)));
    c_1 = (_e41 + vec3((((_e42 + _e46) - 1.0) / 255.0)));
    vec3 _e54 = c_1;
    return vec4(_e54, 1.0);
}

float ridge(float x, float seed, float freq) {
    float h = 0.0;
    float _e5 = noise(vec2((x * freq), seed));
    h = (1.0 - abs(((_e5 * 2.0) - 1.0)));
    float _e14 = h;
    float _e23 = noise(vec2(((x * freq) * 2.3), (seed + 5.0)));
    h = ((_e14 * 0.65) + (0.25 * (1.0 - abs(((_e23 * 2.0) - 1.0)))));
    float _e34 = h;
    float _e41 = noise(vec2(((x * freq) * 7.0), (seed + 11.0)));
    return (_e34 + (0.1 * _e41));
}

vec3 scene(vec2 p_6, float detail) {
    vec3 c_2 = vec3(0.0);
    int i_2 = 0;
    vec3 rock = vec3(0.0);
    float h_1 = (p_6.y - WATERLINE);
    float _e8 = _group_0_binding_0_fs.c3_.w;
    vec2 sun_pos = vec2(0.0, (0.075 - ((1.0 - _e8) * 0.42)));
    float to_sun = length((p_6 - sun_pos));
    vec4 _e21 = _group_0_binding_0_fs.c1_;
    vec4 _e25 = _group_0_binding_0_fs.c0_;
    c_2 = mix(_e21.xyz, _e25.xyz, smoothstep(-0.04, 0.52, h_1));
    vec3 _e32 = c_2;
    vec4 _e35 = _group_0_binding_0_fs.c2_;
    float _e40 = _group_0_binding_0_fs.c3_.w;
    c_2 = mix(_e32, _e35.xyz, ((0.62 * mix(0.4, 1.0, _e40)) * exp((-(max(h_1, 0.0)) * 9.0))));
    vec3 _e54 = c_2;
    vec4 _e57 = _group_0_binding_0_fs.c1_;
    c_2 = (_e54 + ((_e57.xyz * 0.5) * exp((-(to_sun) * 3.4))));
    float star_fade = (smoothstep(0.22, 0.6, h_1) * detail);
    if ((star_fade > 0.0)) {
        vec3 _e73 = c_2;
        float _e76 = _group_0_binding_0_fs.time;
        float _e84 = _group_0_binding_0_fs.density;
        float _e85 = stars((p_6 + vec2((_e76 * 0.0008), 0.0)), _e84);
        c_2 = (_e73 + vec3(((_e85 * star_fade) * 0.8)));
    }
    float _e96 = _group_0_binding_0_fs.time;
    float _e105 = fbm(vec2(((p_6.x * 1.6) + (_e96 * 0.012)), (p_6.y * 11.0)), 3);
    vec3 _e106 = c_2;
    vec4 _e109 = _group_0_binding_0_fs.c2_;
    c_2 = mix(_e106, _e109.xyz, ((smoothstep(0.52, 0.85, _e105) * 0.34) * exp((-(abs((h_1 - 0.24))) * 7.0))));
    float _e125 = portrait();
    float r = mix(0.195, 0.15, _e125);
    float _e129 = pixel();
    float _e132 = pixel();
    float disc = smoothstep((_e129 * 1.5), (-(_e132) * 1.5), (to_sun - r));
    float v = ((p_6.y - sun_pos.y) / r);
    float _e146 = _group_0_binding_0_fs.time;
    float band = fract(((v * 5.5) + (_e146 * 0.05)));
    float cut = (clamp((0.1 - (v * 0.42)), 0.0, 0.7) * step(v, 0.22));
    float slit = smoothstep((cut - 0.04), (cut + 0.04), band);
    vec4 _e168 = _group_0_binding_0_fs.c1_;
    vec4 _e172 = _group_0_binding_0_fs.c2_;
    vec4 _e178 = _group_0_binding_0_fs.c2_;
    vec3 sun = mix(mix(_e168.xyz, _e172.xyz, 0.45), mix(_e178.xyz, vec3(1.0), 0.45), smoothstep(-1.0, 0.8, v));
    vec3 _e188 = c_2;
    c_2 = mix(_e188, (sun * 1.08), (disc * mix(1.0, slit, step(v, 0.22))));
    vec3 _e197 = c_2;
    vec4 _e200 = _group_0_binding_0_fs.c2_;
    c_2 = (_e197 + (((_e200.xyz * 0.3) * exp((-(max((to_sun - r), 0.0)) * 13.0))) * (1.0 - disc)));
    bool loop_init_2 = true;
    while(true) {
        if (!loop_init_2) {
            int _e354 = i_2;
            i_2 = (_e354 + 1);
        }
        loop_init_2 = false;
        int _e218 = i_2;
        if ((_e218 < 4)) {
        } else {
            break;
        }
        {
            int _e221 = i_2;
            float f_1 = float(_e221);
            float _e226 = _group_0_binding_0_fs.time;
            float x_1 = ((p_6.x + (_e226 * (0.0016 + (0.0016 * f_1)))) + (f_1 * 7.3));
            float valley = smoothstep(0.02, (0.95 - (f_1 * 0.08)), abs(p_6.x));
            float base = (0.05 - (f_1 * 0.013));
            float _e256 = ridge(x_1, ((f_1 * 13.0) + 2.0), (2.0 + (f_1 * 0.7)));
            float height = (base + (_e256 * (0.045 + ((0.13 + (f_1 * 0.035)) * valley))));
            float _e266 = pixel();
            float _e269 = pixel();
            float mask = smoothstep((_e266 * 1.2), (-(_e269) * 1.2), (h_1 - height));
            float haze = (0.66 - (f_1 * 0.18));
            vec4 _e281 = _group_0_binding_0_fs.c3_;
            vec4 _e290 = _group_0_binding_0_fs.c1_;
            vec4 _e294 = _group_0_binding_0_fs.c2_;
            rock = mix((_e281.xyz * (0.95 - (f_1 * 0.22))), mix(_e290.xyz, _e294.xyz, 0.3), (haze * 0.75));
            vec3 _e302 = rock;
            vec4 _e305 = _group_0_binding_0_fs.c1_;
            vec4 _e309 = _group_0_binding_0_fs.c2_;
            rock = mix(_e302, mix(_e305.xyz, _e309.xyz, 0.4), ((0.5 - (f_1 * 0.1)) * exp((-(max(h_1, 0.0)) * 26.0))));
            vec3 _e325 = rock;
            vec4 _e328 = _group_0_binding_0_fs.c2_;
            rock = (_e325 + ((((_e328.xyz * 0.34) * exp((-((height - h_1)) * 85.0))) * exp((-(abs(p_6.x)) * 2.4))) * (1.0 - (f_1 * 0.2))));
            vec3 _e351 = c_2;
            vec3 _e352 = rock;
            c_2 = mix(_e351, _e352, mask);
        }
    }
    vec3 _e357 = c_2;
    return _e357;
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec3 c = vec3(0.0);
    vec2 _e2 = view(in_.uv);
    if ((_e2.y >= WATERLINE)) {
        vec3 _e7 = scene(_e2, 1.0);
        vec4 _e11 = finish(_e7, in_.uv, in_.clip.xy);
        _fs2p_location0 = _e11;
        return;
    }
    float depth = (WATERLINE - _e2.y);
    float z = (0.055 / (depth + 0.012));
    float _e27 = _group_0_binding_0_fs.time;
    float _e32 = noise(vec2(((_e2.x * z) * 5.0), ((z * 26.0) - (_e27 * 0.55))));
    float _e45 = _group_0_binding_0_fs.time;
    float _e50 = noise(vec2((((_e2.x * z) * 11.0) + 4.0), ((z * 58.0) + (_e45 * 0.4))));
    float ripple = ((_e32 - 0.5) + (0.6 * (_e50 - 0.5)));
    float spread = smoothstep(0.0, 0.3, depth);
    vec2 q_4 = vec2((_e2.x + ((ripple * 0.055) * (0.3 + spread))), (((WATERLINE + (depth * 0.92)) + ((ripple * 0.1) * spread)) + 0.001));
    float _e80 = _group_0_binding_0_fs.c2_.z;
    float _e84 = _group_0_binding_0_fs.c2_.x;
    float cold = smoothstep(0.0, 0.1, (_e80 - _e84));
    vec3 _e90 = scene(q_4, 0.0);
    c = (_e90 * mix(vec3(0.7, 0.66, 0.76), vec3(0.56, 0.68, 0.8), cold));
    vec3 _e102 = c;
    vec4 _e105 = _group_0_binding_0_fs.c0_;
    c = mix(_e102, (_e105.xyz * 0.75), (smoothstep(0.02, 0.4, depth) * 0.72));
    float path = (exp((-(abs(_e2.x)) * (6.5 - (5.0 * spread)))) * smoothstep(0.12, 0.42, ripple));
    vec3 _e128 = c;
    vec4 _e131 = _group_0_binding_0_fs.c2_;
    float _e139 = _group_0_binding_0_fs.c3_.w;
    c = (_e128 + ((((_e131.xyz * path) * 0.55) * _e139) * (1.0 - (spread * 0.55))));
    vec3 _e147 = c;
    vec4 _e150 = _group_0_binding_0_fs.c2_;
    c = (_e147 + ((_e150.xyz * 0.3) * exp((-(depth) * 170.0))));
    vec3 _e160 = c;
    vec4 _e164 = finish(_e160, in_.uv, in_.clip.xy);
    _fs2p_location0 = _e164;
    return;
}

