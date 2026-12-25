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

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec3 c = vec3(0.0);
    int n = 0;
    vec2 _e2 = view(in_.uv);
    float _e9 = portrait();
    vec2 source = mix(vec2(0.72, 0.62), vec2(0.26, 0.56), _e9);
    vec2 away = (_e2 - source);
    float dist = length(away);
    float angle = atan(away.y, away.x);
    vec4 _e18 = _group_0_binding_0_fs.c1_;
    vec4 _e22 = _group_0_binding_0_fs.c0_;
    c = mix(_e18.xyz, _e22.xyz, smoothstep(0.1, 1.45, dist));
    float _e33 = _group_0_binding_0_fs.time;
    float _e38 = _group_0_binding_0_fs.time;
    float _e44 = fbm(((_e2 * 1.7) + vec2((_e33 * 0.012), (_e38 * 0.007))), 4);
    vec3 _e45 = c;
    c = (_e45 * (0.72 + (0.62 * _e44)));
    float _e55 = _group_0_binding_0_fs.time;
    float _e61 = _group_0_binding_0_fs.time;
    float _e65 = noise(vec2(((angle * 9.0) + (_e55 * 0.018)), (_e61 * 0.025)));
    float _e72 = _group_0_binding_0_fs.time;
    float _e78 = noise(vec2(((angle * 23.0) - (_e72 * 0.022)), 7.0));
    float shafts = ((_e65 * 0.6) + (_e78 * 0.4));
    float beam = (smoothstep(0.34, 0.86, shafts) * exp((-(dist) * 1.15)));
    vec3 _e90 = c;
    vec4 _e93 = _group_0_binding_0_fs.c2_;
    c = (_e90 + (((_e93.xyz * beam) * 0.62) * (0.65 + (0.6 * _e44))));
    vec3 _e104 = c;
    vec4 _e107 = _group_0_binding_0_fs.c2_;
    c = (_e104 + (_e107.xyz * ((0.62 * exp((-(dist) * 3.0))) + (0.2 * exp((-(dist) * 1.2))))));
    float light = ((0.22 + (1.05 * exp((-(dist) * 1.25)))) + (beam * 0.9));
    bool loop_init_2 = true;
    while(true) {
        if (!loop_init_2) {
            int _e300 = n;
            n = (_e300 + 1);
        }
        loop_init_2 = false;
        int _e137 = n;
        if ((_e137 < 4)) {
        } else {
            break;
        }
        {
            int _e140 = n;
            float f_1 = float(_e140);
            float cells_1 = (15.0 - (f_1 * 3.6));
            float _e148 = _group_0_binding_0_fs.time;
            float _e156 = _group_0_binding_0_fs.time;
            float _e166 = _group_0_binding_0_fs.time;
            vec2 drift = vec2(((_e148 * (0.02 + (0.012 * f_1))) + (0.25 * sin(((_e156 * 0.07) + f_1)))), (_e166 * (0.012 + (0.01 * f_1))));
            vec2 g_1 = (((_e2 * cells_1) + ((drift * cells_1) * 0.35)) + vec2((f_1 * 19.0)));
            vec2 id_1 = floor(g_1);
            vec2 _e187 = hash22_((id_1 + vec2((f_1 * 47.0))));
            float _e191 = _group_0_binding_0_fs.density;
            if ((_e187.x < (0.06 + (_e191 * 0.72)))) {
                vec2 _e200 = hash22_((id_1 + vec2(11.0)));
                float _e203 = _group_0_binding_0_fs.time;
                float _e217 = _group_0_binding_0_fs.time;
                vec2 sway = (0.13 * vec2(sin(((_e203 * (0.2 + (0.25 * _e200.x))) + (_e200.y * 6.3))), cos(((_e217 * (0.17 + (0.2 * _e200.y))) + (_e200.x * 6.3)))));
                float d_1 = length(((fract(g_1) - (vec2(0.34) + (0.32 * _e200))) - sway));
                float size_1 = ((0.022 + (0.034 * _e187.y)) * (1.0 + (f_1 * 1.05)));
                float soft = (0.35 + ((0.6 * f_1) / 3.0));
                float mote = smoothstep(size_1, (size_1 * (1.0 - soft)), d_1);
                float _e263 = _group_0_binding_0_fs.time;
                float glint = (0.55 + (0.45 * sin(((_e263 * (0.35 + (_e200.x * 0.7))) + (_e200.y * 25.0)))));
                vec3 _e279 = c;
                vec4 _e282 = _group_0_binding_0_fs.c3_;
                vec4 _e286 = _group_0_binding_0_fs.c2_;
                c = (_e279 + ((((mix(_e282.xyz, _e286.xyz, (f_1 / 4.5)) * mote) * light) * glint) * (0.85 - (f_1 * 0.19))));
            }
        }
    }
    vec3 _e303 = c;
    vec4 _e307 = finish(_e303, in_.uv, in_.clip.xy);
    _fs2p_location0 = _e307;
    return;
}

