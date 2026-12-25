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
            vec2 g_1 = (p_5 * cells);
            vec2 id = floor(g_1);
            int _e17 = layer;
            vec2 _e23 = hash22_((id + vec2((float(_e17) * 71.0))));
            if ((_e23.x < (density * 0.55))) {
                vec2 _e31 = hash22_((id + vec2(9.0)));
                vec2 centre = (vec2(0.2) + (0.6 * _e31));
                float d = length((fract(g_1) - centre));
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

float crest(float x, float i_2, float t) {
    float k = (i_2 * 1.7);
    return (((0.105 * sin((((x * (1.15 + (i_2 * 0.07))) + (t * (0.55 + (i_2 * 0.05)))) + (k * 2.1)))) + (0.05 * sin((((x * (2.3 - (i_2 * 0.12))) - (t * (0.42 + (i_2 * 0.03)))) + (k * 3.7))))) + (0.02 * sin((((x * 3.9) + (t * 0.62)) + (k * 5.0)))));
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec3 c = vec3(0.0);
    int n = 0;
    vec3 sheet = vec3(0.0);
    int n_1 = 0;
    vec2 g = vec2(0.0);
    vec2 _e2 = view(in_.uv);
    float _e5 = _group_0_binding_0_fs.time;
    float t_1 = (_e5 * 0.3);
    vec2 q_4 = vec2(((_e2.x * 0.96) + (_e2.y * 0.3)), (_e2.y - (_e2.x * 0.17)));
    vec4 _e23 = _group_0_binding_0_fs.c0_;
    c = (_e23.xyz * (0.75 + (0.5 * in_.uv.y)));
    vec3 _e33 = c;
    vec4 _e36 = _group_0_binding_0_fs.c1_;
    c = (_e33 + ((_e36.xyz * 0.42) * exp((-(length((_e2 - vec2(0.45, 0.34)))) * 2.3))));
    bool loop_init_2 = true;
    while(true) {
        if (!loop_init_2) {
            int _e198 = n;
            n = (_e198 + 1);
        }
        loop_init_2 = false;
        int _e53 = n;
        if ((_e53 < 8)) {
        } else {
            break;
        }
        {
            int _e56 = n;
            float i_4 = float(_e56);
            float level = (0.37 - (i_4 * 0.118));
            float _e63 = crest(q_4.x, i_4, t_1);
            float y = (level + _e63);
            float _e68 = crest((q_4.x + 0.02), i_4, t_1);
            float _e72 = crest((q_4.x - 0.02), i_4, t_1);
            float slope = ((_e68 - _e72) / 0.04);
            float d_1 = ((y - q_4.y) / sqrt((1.0 + (slope * slope))));
            float lit = clamp(((0.5 + (slope * 1.25)) + (0.3 * sin((((q_4.x * 1.4) + (i_4 * 1.9)) + (t_1 * 0.7))))), 0.0, 1.0);
            vec3 _e103 = c;
            c = (_e103 * (1.0 - (0.48 * exp((-(max(-(d_1), 0.0)) * 13.0)))));
            float into = max(d_1, 0.0);
            float sheen = exp((-(into) * (7.0 + (5.0 * (1.0 - lit)))));
            vec4 _e129 = _group_0_binding_0_fs.c0_;
            vec4 _e135 = _group_0_binding_0_fs.c1_;
            sheet = mix((_e129.xyz * 1.15), _e135.xyz, (0.16 + (0.84 * exp((-(into) * 4.2)))));
            vec3 _e147 = sheet;
            vec4 _e150 = _group_0_binding_0_fs.c2_;
            sheet = mix(_e147, _e150.xyz, (sheen * (0.18 + (0.82 * lit))));
            vec3 _e158 = sheet;
            vec4 _e161 = _group_0_binding_0_fs.c3_;
            sheet = mix(_e158, _e161.xyz, (((exp((-(into) * 46.0)) * lit) * lit) * 0.85));
            vec3 _e172 = sheet;
            vec4 _e175 = _group_0_binding_0_fs.c2_;
            sheet = (_e172 + (((_e175.xyz * 0.16) * lit) * exp(-(pow(((into - 0.115) * 15.0), 2.0)))));
            float _e190 = pixel();
            float aa = (_e190 * 1.3);
            vec3 _e193 = c;
            vec3 _e194 = sheet;
            c = mix(_e193, _e194, smoothstep(-(aa), aa, d_1));
        }
    }
    bool loop_init_3 = true;
    while(true) {
        if (!loop_init_3) {
            int _e324 = n_1;
            n_1 = (_e324 + 1);
        }
        loop_init_3 = false;
        int _e203 = n_1;
        if ((_e203 < 2)) {
        } else {
            break;
        }
        {
            int _e206 = n_1;
            float cells_1 = (7.0 + (float(_e206) * 5.0));
            float _e215 = _group_0_binding_0_fs.time;
            int _e218 = n_1;
            float _e226 = _group_0_binding_0_fs.time;
            int _e228 = n_1;
            g = ((_e2 * cells_1) + vec2((sin(((_e215 * 0.12) + float(_e218))) * 0.6), (-(_e226) * (0.16 + (0.07 * float(_e228))))));
            vec2 _e238 = g;
            vec2 id_1 = floor(_e238);
            int _e240 = n_1;
            vec2 _e246 = hash22_((id_1 + vec2((float(_e240) * 31.0))));
            float _e250 = _group_0_binding_0_fs.density;
            if ((_e246.x < (_e250 * 0.6))) {
                float _e256 = _group_0_binding_0_fs.time;
                float _e266 = _group_0_binding_0_fs.time;
                vec2 centre_1 = (vec2(0.5) + (0.28 * vec2(sin(((_e256 * 0.4) + (_e246.y * 30.0))), cos(((_e266 * 0.3) + (_e246.x * 50.0))))));
                vec2 _e280 = g;
                float d_2 = length((fract(_e280) - centre_1));
                float _e286 = _group_0_binding_0_fs.time;
                float pulse = (0.5 + (0.5 * sin(((_e286 * (0.6 + _e246.y)) + (_e246.y * 20.0)))));
                vec3 _e300 = c;
                vec4 _e303 = _group_0_binding_0_fs.c3_;
                vec4 _e311 = _group_0_binding_0_fs.c2_;
                c = (_e300 + ((((_e303.xyz * smoothstep(0.035, 0.0, d_2)) + ((_e311.xyz * 0.16) * smoothstep(0.22, 0.0, d_2))) * pulse) * 0.85));
            }
        }
    }
    vec3 _e327 = c;
    vec4 _e331 = finish(_e327, in_.uv, in_.clip.xy);
    _fs2p_location0 = _e331;
    return;
}

