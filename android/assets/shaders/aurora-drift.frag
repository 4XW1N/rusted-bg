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
const float SHORE = -0.27;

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
    vec3 q_1 = vec3(0.0);
    q_1 = fract((vec3(p_1.x, p_1.y, p_1.x) * 0.1031));
    vec3 _e9 = q_1;
    vec3 _e10 = q_1;
    vec3 _e11 = q_1;
    q_1 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33)))));
    float _e20 = q_1.x;
    float _e22 = q_1.y;
    float _e25 = q_1.z;
    return fract(((_e20 + _e22) * _e25));
}

vec2 hash22_(vec2 p_2) {
    vec3 q_2 = vec3(0.0);
    q_2 = fract((vec3(p_2.x, p_2.y, p_2.x) * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e12 = q_2;
    vec3 _e13 = q_2;
    vec3 _e14 = q_2;
    q_2 = (_e12 + vec3(dot(_e13, (_e14.yzx + vec3(33.33)))));
    vec3 _e22 = q_2;
    vec3 _e24 = q_2;
    vec3 _e27 = q_2;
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
    vec2 q_3 = vec2(0.0);
    float sum = 0.0;
    float amp = 0.5;
    int i_1 = 0;
    q_3 = p_4;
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
            vec2 _e13 = q_3;
            float _e14 = noise(_e13);
            sum = (_e11 + (_e12 * _e14));
            float _e18 = q_3.x;
            float _e22 = q_3.y;
            float _e27 = q_3.x;
            float _e31 = q_3.y;
            q_3 = ((vec2(((0.8 * _e18) - (0.6 * _e22)), ((0.6 * _e27) + (0.8 * _e31))) * 2.03) + vec2(17.0));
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
    vec2 q_4 = (uv_1 - vec2(0.5));
    float _e17 = _group_0_binding_0_fs.brightness;
    c_1 = ((max(color, vec3(0.0)) * (1.0 - (dot(q_4, q_4) * 0.45))) * _e17);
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

vec3 curtain(vec2 p_6, float layer_1) {
    vec3 tint = vec3(0.0);
    float _e4 = _group_0_binding_0_fs.time;
    float t = (_e4 * (0.045 + (layer_1 * 0.012)));
    float x_1 = ((p_6.x * (0.9 + (layer_1 * 0.25))) + (layer_1 * 3.1));
    float _e28 = noise(vec2(((x_1 * 1.3) + t), ((layer_1 * 9.0) + (t * 0.5))));
    float _e43 = noise(vec2(((x_1 * 3.4) - (t * 1.3)), ((layer_1 * 5.0) + 2.0)));
    float fold = (((_e28 - 0.5) * 0.44) + ((_e43 - 0.5) * 0.13));
    float hem = ((-0.045 + (layer_1 * 0.1)) + fold);
    float d_1 = (p_6.y - hem);
    float warp = ((x_1 + (fold * 1.4)) + (d_1 * 0.1));
    float _e71 = noise(vec2(((warp * 15.0) + (t * 2.0)), ((t * 1.1) + layer_1)));
    float _e82 = noise(vec2(((warp * 43.0) - (t * 3.0)), (layer_1 * 3.0)));
    float rays = (0.42 + ((0.58 * _e71) * (0.55 + (0.75 * _e82))));
    float _e96 = noise(vec2(((x_1 * 1.9) - t), (4.0 + layer_1)));
    float tall = (0.13 + (0.22 * _e96));
    float body = (smoothstep(-0.028, 0.02, d_1) * exp((-(max(d_1, 0.0)) / tall)));
    float _e123 = noise(vec2(((x_1 * 0.9) - (t * 0.7)), ((20.0 + (layer_1 * 7.0)) + (t * 0.3))));
    float patchy = smoothstep(0.18, 0.72, _e123);
    float up = clamp((d_1 / (tall * 2.4)), 0.0, 1.0);
    vec4 _e135 = _group_0_binding_0_fs.c1_;
    vec4 _e139 = _group_0_binding_0_fs.c2_;
    tint = mix(_e135.xyz, _e139.xyz, smoothstep(0.05, 0.55, up));
    vec3 _e146 = tint;
    vec4 _e149 = _group_0_binding_0_fs.c3_;
    tint = mix(_e146, _e149.xyz, smoothstep(0.45, 1.0, up));
    float edge = (exp((-(abs((d_1 - 0.012))) * 48.0)) * 0.38);
    vec3 _e164 = tint;
    return (((_e164 * ((body * rays) + (edge * rays))) * patchy) * (0.95 - (layer_1 * 0.18)));
}

vec3 sky(vec2 p_7, bool with_stars) {
    vec3 c_2 = vec3(0.0);
    vec3 glow = vec3(0.0);
    float h_1 = clamp(((p_7.y - SHORE) / 0.8), 0.0, 1.0);
    vec4 _e12 = _group_0_binding_0_fs.c0_;
    vec4 _e18 = _group_0_binding_0_fs.c2_;
    vec4 _e25 = _group_0_binding_0_fs.c0_;
    c_2 = mix(((_e12.xyz * 1.9) + (_e18.xyz * 0.1)), (_e25.xyz * 0.65), h_1);
    vec3 _e32 = curtain(p_7, 0.0);
    vec3 _e34 = curtain(p_7, 1.0);
    vec3 _e37 = curtain(p_7, 2.0);
    glow = ((_e32 + _e34) + _e37);
    if (with_stars) {
        vec3 _e40 = c_2;
        float _e43 = _group_0_binding_0_fs.density;
        float _e44 = stars(p_7, _e43);
        vec3 _e47 = glow;
        c_2 = (_e40 + vec3(((_e44 * 0.75) * (1.0 - clamp(dot(_e47, vec3(0.4)), 0.0, 0.8)))));
    }
    vec3 _e59 = c_2;
    vec4 _e62 = _group_0_binding_0_fs.c1_;
    vec4 _e66 = _group_0_binding_0_fs.c2_;
    c_2 = (_e59 + ((mix(_e62.xyz, _e66.xyz, 0.5) * 0.1) * exp((-(abs((p_7.y - 0.04))) * 4.0))));
    vec3 _e82 = c_2;
    vec3 _e83 = glow;
    return (_e82 + _e83);
}

float trees(float x, float scale, float seed) {
    float h = 0.0;
    int k = -1;
    float g_1 = (x * scale);
    bool loop_init_2 = true;
    while(true) {
        if (!loop_init_2) {
            int _e50 = k;
            k = (_e50 + 1);
        }
        loop_init_2 = false;
        int _e8 = k;
        if ((_e8 <= 1)) {
        } else {
            break;
        }
        {
            int _e12 = k;
            float id_1 = (floor(g_1) + float(_e12));
            vec2 _e16 = hash22_(vec2(id_1, seed));
            float centre_1 = ((id_1 + 0.25) + (0.5 * _e16.x));
            float tall_1 = (0.4 + (0.6 * _e16.y));
            float d_2 = abs((g_1 - centre_1));
            float taper = (1.0 - (d_2 * (2.1 - (0.5 * _e16.x))));
            float steps = (0.055 * abs((fract((taper * 7.0)) - 0.5)));
            float _e46 = h;
            h = max(_e46, (tall_1 * (taper + steps)));
        }
    }
    float _e53 = h;
    return max(_e53, 0.0);
}

vec2 land(vec2 p_8) {
    float _e8 = noise(vec2(((p_8.x * 1.5) + 3.0), 1.0));
    float hill = (0.035 + ((0.085 * _e8) * smoothstep(0.0, 0.9, abs((p_8.x + 0.1)))));
    float _e24 = trees(p_8.x, 34.0, 3.0);
    float back = (hill + (_e24 * 0.03));
    float _e35 = trees((p_8.x + 0.3), 20.0, 8.0);
    float front = ((hill * 0.34) + ((_e35 * 0.06) * (0.35 + smoothstep(0.1, 0.8, abs(p_8.x)))));
    return vec2(back, front);
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec2 q = vec2(0.0);
    vec3 c = vec3(0.0);
    vec2 _e2 = view(in_.uv);
    bool mirrored = (_e2.y < SHORE);
    q = _e2;
    float depth = (SHORE - _e2.y);
    if (mirrored) {
        float _e17 = _group_0_binding_0_fs.time;
        float _e22 = noise(vec2((_e2.x * 7.0), ((depth * 90.0) - (_e17 * 0.35))));
        float wobble = ((_e22 - 0.5) * (0.006 + (depth * 0.1)));
        q = vec2((_e2.x + wobble), ((SHORE + (depth * 1.35)) + (abs(wobble) * 0.6)));
    }
    vec2 _e41 = q;
    vec3 _e43 = sky(_e41, !(mirrored));
    c = _e43;
    vec2 _e45 = q;
    vec2 _e46 = land(_e45);
    float _e48 = q.y;
    float h_2 = (_e48 - SHORE);
    float _e51 = pixel();
    float aa = (_e51 * 1.2);
    vec4 _e56 = _group_0_binding_0_fs.c1_;
    vec4 _e60 = _group_0_binding_0_fs.c2_;
    vec3 mist = mix(_e56.xyz, _e60.xyz, 0.6);
    vec3 _e64 = c;
    vec4 _e67 = _group_0_binding_0_fs.c0_;
    c = mix(_e64, ((_e67.xyz * 0.8) + (mist * 0.055)), smoothstep(aa, -(aa), (h_2 - _e46.x)));
    vec3 _e79 = c;
    c = (_e79 + ((mist * 0.05) * exp((-(abs((h_2 - 0.02))) * 40.0))));
    vec3 _e91 = c;
    vec4 _e94 = _group_0_binding_0_fs.c0_;
    c = mix(_e91, (_e94.xyz * 0.26), smoothstep(aa, -(aa), (h_2 - _e46.y)));
    if (mirrored) {
        vec3 _e103 = c;
        vec4 _e113 = _group_0_binding_0_fs.c0_;
        c = ((_e103 * mix(0.6, 0.28, smoothstep(0.0, 0.24, depth))) + (_e113.xyz * 0.25));
        vec3 _e118 = c;
        c = (_e118 + ((mist * 0.1) * exp((-(depth) * 190.0))));
    }
    vec3 _e127 = c;
    vec4 _e131 = finish(_e127, in_.uv, in_.clip.xy);
    _fs2p_location0 = _e131;
    return;
}

