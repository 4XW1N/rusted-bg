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
const float HORIZON = 0.16;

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

float swell(vec2 p_6, float fine) {
    float h = 0.0;
    float _e4 = _group_0_binding_0_fs.time;
    float t = (_e4 * 0.42);
    h = ((0.55 * sin((((p_6.x * 0.55) + (p_6.y * 0.95)) + t))) + (0.36 * sin(((((-(p_6.x) * 0.8) + (p_6.y * 1.35)) + (t * 1.2)) + 1.0))));
    float _e36 = h;
    float _e46 = noise(((p_6 * 0.95) + vec2((t * 0.45), (-(t) * 0.55))));
    h = (_e36 + (1.3 * _e46));
    float _e50 = h;
    float _e60 = noise(((p_6 * 2.2) + vec2((-(t) * 0.8), (t * 0.5))));
    h = (_e50 + ((0.62 * _e60) * mix(0.35, 1.0, fine)));
    float _e68 = h;
    float _e77 = noise(((p_6 * 5.1) + vec2((t * 1.1), (t * 0.9))));
    h = (_e68 + ((0.3 * _e77) * fine));
    float _e82 = h;
    return _e82;
}

vec3 sky(vec2 p_7, vec2 moon) {
    vec3 c_2 = vec3(0.0);
    float h_1 = max((p_7.y - HORIZON), 0.0);
    vec4 _e9 = _group_0_binding_0_fs.c2_;
    vec4 _e15 = _group_0_binding_0_fs.c0_;
    c_2 = mix((_e9.xyz * 1.05), (_e15.xyz * 0.9), smoothstep(0.0, 0.36, h_1));
    vec3 _e24 = c_2;
    vec4 _e27 = _group_0_binding_0_fs.c1_;
    c_2 = (_e24 + ((_e27.xyz * 0.28) * exp((-(h_1) * 13.0))));
    float d_1 = length((p_7 - moon));
    float _e44 = _group_0_binding_0_fs.time;
    float _e54 = fbm(vec2(((p_7.x * 1.7) - (_e44 * 0.006)), ((h_1 * 7.0) + 2.0)), 4);
    vec3 _e55 = c_2;
    vec4 _e58 = _group_0_binding_0_fs.c3_;
    c_2 = (_e55 + (_e58.xyz * ((0.3 * exp((-(d_1) * 7.0))) + (0.11 * exp((-(d_1) * 2.3))))));
    vec3 _e75 = c_2;
    vec4 _e78 = _group_0_binding_0_fs.c3_;
    float _e82 = pixel();
    float _e85 = pixel();
    c_2 = mix(_e75, (_e78.xyz * 1.06), smoothstep((_e82 * 1.5), (-(_e85) * 1.5), (d_1 - 0.036)));
    float cloud = (smoothstep(0.42, 0.78, _e54) * smoothstep(0.0, 0.05, h_1));
    vec4 _e102 = _group_0_binding_0_fs.c2_;
    vec4 _e108 = _group_0_binding_0_fs.c3_;
    vec3 lining = ((_e102.xyz * 0.62) + ((_e108.xyz * 0.24) * exp((-(d_1) * 5.0))));
    vec3 _e118 = c_2;
    return mix(_e118, lining, (cloud * 0.72));
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec3 reflected = vec3(0.0);
    vec3 c = vec3(0.0);
    vec2 _e2 = view(in_.uv);
    float _e3 = portrait();
    vec2 moon_1 = vec2(mix(0.26, 0.07, _e3), 0.32999998);
    if ((_e2.y > HORIZON)) {
        vec3 _e12 = sky(_e2, moon_1);
        vec4 _e16 = finish(_e12, in_.uv, in_.clip.xy);
        _fs2p_location0 = _e16;
        return;
    }
    float down = (HORIZON - _e2.y);
    float z = (0.62 / (down + 0.004));
    float _e24 = portrait();
    float near = (_e24 * smoothstep(0.04, 0.32, down));
    float _e29 = portrait();
    float detail = mix(1.0, 2.6, _e29);
    vec2 w = (vec2(((_e2.x * z) * 1.6), (z * 1.6)) * detail);
    float fine_1 = (1.0 / (1.0 + ((z * detail) * 0.16)));
    float e = (0.05 + ((z * detail) * 0.012));
    float _e53 = swell(w, fine_1);
    float _e57 = swell((w + vec2(e, 0.0)), fine_1);
    float gx = ((_e57 - _e53) / e);
    float _e63 = swell((w + vec2(0.0, e)), fine_1);
    float gz = ((_e63 - _e53) / e);
    float flatten = (1.0 / (1.0 + (z * 0.1)));
    vec2 slope = ((vec2(gx, gz) * 0.2) * flatten);
    float facing = clamp(((down * 1.25) + (slope.y * 0.62)), 0.0, 1.0);
    float fresnel = (0.05 + (0.95 * pow((1.0 - facing), 4.0)));
    vec2 mirror = vec2((_e2.x + (slope.x * 0.34)), (HORIZON + clamp(((down * 0.62) + (slope.y * 0.42)), 0.004, 0.6)));
    vec4 _e112 = _group_0_binding_0_fs.c2_;
    vec4 _e118 = _group_0_binding_0_fs.c0_;
    reflected = mix((_e112.xyz * 1.05), _e118.xyz, smoothstep(0.0, 0.36, (mirror.y - HORIZON)));
    vec3 _e128 = reflected;
    vec4 _e131 = _group_0_binding_0_fs.c3_;
    reflected = (_e128 + ((_e131.xyz * 0.2) * exp((-(length(((mirror - moon_1) * vec2(1.0, 0.45)))) * 5.5))));
    vec4 _e149 = _group_0_binding_0_fs.c0_;
    vec4 _e153 = _group_0_binding_0_fs.c1_;
    vec3 body = mix(_e149.xyz, _e153.xyz, clamp(((0.1 + (0.24 * _e53)) + (0.55 * slope.y)), 0.0, 0.85));
    vec3 _e167 = reflected;
    c = mix(body, _e167, fresnel);
    vec3 _e170 = c;
    vec4 _e173 = _group_0_binding_0_fs.c1_;
    c = (_e170 + (((_e173.xyz * 0.34) * smoothstep(1.35, 2.35, _e53)) * flatten));
    float _e191 = portrait();
    float lane = ((_e2.x - (moon_1.x * (1.0 - (down * 0.35)))) / (0.055 + (down * mix(0.42, 0.2, _e191))));
    float _e205 = _group_0_binding_0_fs.time;
    float _e210 = _group_0_binding_0_fs.time;
    float _e216 = noise(((w * vec2(3.1, 6.3)) + vec2((_e205 * 0.5), (-(_e210) * 0.7))));
    float _e223 = _group_0_binding_0_fs.time;
    float _e228 = _group_0_binding_0_fs.time;
    float _e233 = noise(((w * vec2(6.7, 13.0)) - vec2((_e223 * 0.6), (_e228 * 0.4))));
    float ripple = ((_e216 + _e233) - 1.25);
    float glint = mix(1.0, smoothstep(-0.15, 0.55, ripple), near);
    float facet = (pow(clamp((((0.5 + (slope.y * 1.5)) + (0.35 * slope.x)) + ((ripple * 0.45) * near)), 0.0, 1.0), 5.0) * glint);
    vec3 _e261 = c;
    vec4 _e264 = _group_0_binding_0_fs.c3_;
    c = (_e261 + ((((_e264.xyz * facet) * exp((-(lane) * lane))) * (0.55 + (1.5 * fine_1))) * (1.0 - (0.72 * near))));
    float _e284 = _group_0_binding_0_fs.time;
    float ring = (fract((_e284 * 0.035)) * 26.0);
    float away = (length(((w / vec2(detail)) - vec2(0.6, 2.0))) + ((_e53 - 1.0) * 0.5));
    vec3 _e302 = c;
    vec4 _e305 = _group_0_binding_0_fs.c1_;
    c = (_e302 + (((_e305.xyz * 0.24) * exp(-(pow(((away - ring) * 0.75), 2.0)))) * (1.0 - (ring / 26.0))));
    vec3 _e323 = c;
    vec4 _e326 = _group_0_binding_0_fs.c2_;
    vec4 _e332 = _group_0_binding_0_fs.c1_;
    c = mix(_e323, ((_e326.xyz * 1.05) + (_e332.xyz * 0.22)), (exp((-(down) * 38.0)) * 0.75));
    vec3 _e344 = c;
    vec4 _e348 = finish(_e344, in_.uv, in_.clip.xy);
    _fs2p_location0 = _e348;
    return;
}

