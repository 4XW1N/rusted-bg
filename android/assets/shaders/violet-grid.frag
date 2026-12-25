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
const float HORIZON = 0.03;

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

float line(float x, float w, float f) {
    float d_1 = abs((fract((x - 0.5)) - 0.5));
    float sharp = smoothstep((w + f), (w - (f * 0.5)), d_1);
    return mix(sharp, (2.0 * w), clamp(((f * 1.6) - 0.4), 0.0, 1.0));
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec3 c = vec3(0.0);
    vec2 _e2 = view(in_.uv);
    float h = (_e2.y - HORIZON);
    float glow = exp((-(abs(h)) * 8.5));
    float core = exp((-(abs(h)) * 60.0));
    float wide = exp(((-(_e2.x) * _e2.x) * 1.1));
    if ((h > 0.0)) {
        vec4 _e28 = _group_0_binding_0_fs.c0_;
        vec4 _e34 = _group_0_binding_0_fs.c0_;
        c = mix((_e28.xyz * 1.5), (_e34.xyz * 0.7), smoothstep(0.0, 0.45, h));
        float _e47 = _group_0_binding_0_fs.time;
        float _e55 = _group_0_binding_0_fs.time;
        float _e61 = fbm(vec2(((_e2.x * 1.5) + (_e47 * 0.008)), ((h * 3.2) - (_e55 * 0.004))), 4);
        vec3 _e62 = c;
        vec4 _e65 = _group_0_binding_0_fs.c1_;
        c = (_e62 + (((_e65.xyz * smoothstep(0.35, 0.85, _e61)) * 0.34) * exp((-(h) * 2.6))));
        float _e85 = portrait();
        vec2 centre_1 = mix(vec2(-0.36, 0.19), vec2(-0.05, 0.22), _e85);
        float _e87 = portrait();
        float r = mix(0.185, 0.125, _e87);
        float d_2 = length((_e2 - centre_1));
        float _e93 = pixel();
        float _e96 = pixel();
        float disc = smoothstep((_e93 * 1.5), (-(_e96) * 1.5), (d_2 - r));
        vec2 n = ((_e2 - centre_1) / vec2(r));
        vec3 _e105 = c;
        float _e108 = _group_0_binding_0_fs.density;
        float _e109 = stars(_e2, _e108);
        c = (_e105 + vec3(((_e109 * smoothstep(0.02, 0.25, h)) * (1.0 - disc))));
        float bulge = sqrt(max((1.0 - dot(n, n)), 0.0));
        float sun = clamp(dot(vec3(n, bulge), vec3(0.7536066, 0.648939, 0.10466758)), 0.0, 1.0);
        float _e147 = noise(vec2(((n.x * 0.8) + 3.0), ((n.y + (n.x * 0.22)) * 7.0)));
        float bands = (0.8 + (0.2 * _e147));
        vec4 _e154 = _group_0_binding_0_fs.c0_;
        vec4 _e160 = _group_0_binding_0_fs.c3_;
        vec4 _e169 = _group_0_binding_0_fs.c2_;
        vec3 surface = (((_e154.xyz * 0.9) + (((_e160.xyz * sun) * bands) * 1.15)) + ((_e169.xyz * pow(sun, 3.0)) * 0.32));
        vec3 _e177 = c;
        c = mix(_e177, surface, disc);
        float limb = clamp(dot(normalize((_e2 - centre_1)), vec2(0.7577688, 0.65252316)), 0.0, 1.0);
        vec3 _e188 = c;
        vec4 _e191 = _group_0_binding_0_fs.c2_;
        c = (_e188 + (((_e191.xyz * exp((-(abs((d_2 - r))) * 58.0))) * limb) * 0.62));
        vec3 _e204 = c;
        vec4 _e207 = _group_0_binding_0_fs.c1_;
        c = (_e204 + ((_e207.xyz * glow) * (0.35 + (0.65 * wide))));
        float _e223 = noise(vec2(((_e2.x * 5.0) + 9.0), 2.0));
        float _e241 = noise(vec2((_e2.x * 19.0), 6.0));
        float ridge = ((0.012 + ((0.052 * _e223) * smoothstep(0.05, 0.7, abs((_e2.x - 0.1))))) + (0.012 * _e241));
        float _e245 = pixel();
        float _e246 = pixel();
        float mask = smoothstep(_e245, -(_e246), (h - ridge));
        vec3 _e250 = c;
        vec4 _e253 = _group_0_binding_0_fs.c0_;
        vec4 _e259 = _group_0_binding_0_fs.c1_;
        c = mix(_e250, ((_e253.xyz * 0.75) + ((_e259.xyz * 0.22) * exp((-(h) * 45.0)))), (mask * 0.92));
    } else {
        float z = (0.16 / max(-(h), 0.0008));
        float gx = ((_e2.x * z) * 5.0);
        float _e285 = _group_0_binding_0_fs.time;
        float gz = ((z * 2.6) + (_e285 * 0.28));
        float _e289 = pixel();
        float fx = ((_e289 * z) * 5.0);
        float _e293 = pixel();
        float fz = (((_e293 * z) * 2.6) / max(-(h), 0.0008));
        float near = exp((-(z) * 0.1));
        float _e306 = line(gx, 0.014, fx);
        float _e308 = line(gz, 0.014, fz);
        float grid = max(_e306, _e308);
        float _e313 = line(gx, 0.02, (fx + 0.13));
        float _e317 = line(gz, 0.02, (fz + 0.13));
        float halo = max(_e313, _e317);
        vec4 _e321 = _group_0_binding_0_fs.c0_;
        c = (_e321.xyz * (0.55 + (0.35 * glow)));
        vec3 _e328 = c;
        vec4 _e331 = _group_0_binding_0_fs.c1_;
        c = (_e328 + ((_e331.xyz * glow) * (0.18 + (0.34 * wide))));
        vec3 _e340 = c;
        vec4 _e343 = _group_0_binding_0_fs.c1_;
        c = (_e340 + (((_e343.xyz * halo) * 0.26) * (0.3 + near)));
        vec3 _e352 = c;
        vec4 _e355 = _group_0_binding_0_fs.c2_;
        c = (_e352 + ((_e355.xyz * grid) * (0.35 + (0.65 * near))));
        float _e366 = _group_0_binding_0_fs.time;
        float sweep = (fract((_e366 * 0.06)) * 9.0);
        vec3 _e372 = c;
        vec4 _e375 = _group_0_binding_0_fs.c2_;
        c = (_e372 + ((((_e375.xyz * grid) * exp(-(pow(((z - sweep) * 1.5), 2.0)))) * 0.9) * (1.0 - (sweep / 9.0))));
    }
    vec3 _e394 = c;
    vec4 _e397 = _group_0_binding_0_fs.c1_;
    c = (_e394 + (((mix(_e397.xyz, vec3(1.0), 0.45) * core) * (0.25 + (0.75 * wide))) * 0.8));
    vec3 _e412 = c;
    vec4 _e416 = finish(_e412, in_.uv, in_.clip.xy);
    _fs2p_location0 = _e416;
    return;
}

