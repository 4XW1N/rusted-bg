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

smooth out vec2 _vs2fs_location0;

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

float noise(vec2 p_3) {
    vec2 i_3 = floor(p_3);
    vec2 f = fract(p_3);
    vec2 s = ((f * f) * (vec2(3.0) - (2.0 * f)));
    float _e10 = hash21_(i_3);
    float _e15 = hash21_((i_3 + vec2(1.0, 0.0)));
    float _e20 = hash21_((i_3 + vec2(0.0, 1.0)));
    float _e25 = hash21_((i_3 + vec2(1.0, 1.0)));
    return mix(mix(_e10, _e15, s.x), mix(_e20, _e25, s.x), s.y);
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

void main() {
    uint i = uint(gl_VertexID);
    VsOut out_ = VsOut(vec4(0.0), vec2(0.0));
    vec2 uv_2 = vec2(float(((i << 1u) & 2u)), float((i & 2u)));
    out_.clip = vec4(((uv_2.x * 2.0) - 1.0), (1.0 - (uv_2.y * 2.0)), 0.0, 1.0);
    out_.uv = uv_2;
    VsOut _e26 = out_;
    gl_Position = _e26.clip;
    _vs2fs_location0 = _e26.uv;
    return;
}

