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

smooth out vec2 _vs2fs_location0;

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

float noise(vec2 p_3) {
    vec2 i_2 = floor(p_3);
    vec2 f = fract(p_3);
    vec2 s = ((f * f) * (vec2(3.0) - (2.0 * f)));
    float _e10 = hash21_(i_2);
    float _e15 = hash21_((i_2 + vec2(1.0, 0.0)));
    float _e20 = hash21_((i_2 + vec2(0.0, 1.0)));
    float _e25 = hash21_((i_2 + vec2(1.0, 1.0)));
    return mix(mix(_e10, _e15, s.x), mix(_e20, _e25, s.x), s.y);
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

float trees(float x, float scale, float seed) {
    float h = 0.0;
    int k = -1;
    float g = (x * scale);
    bool loop_init_1 = true;
    while(true) {
        if (!loop_init_1) {
            int _e50 = k;
            k = (_e50 + 1);
        }
        loop_init_1 = false;
        int _e8 = k;
        if ((_e8 <= 1)) {
        } else {
            break;
        }
        {
            int _e12 = k;
            float id = (floor(g) + float(_e12));
            vec2 _e16 = hash22_(vec2(id, seed));
            float centre = ((id + 0.25) + (0.5 * _e16.x));
            float tall = (0.4 + (0.6 * _e16.y));
            float d = abs((g - centre));
            float taper = (1.0 - (d * (2.1 - (0.5 * _e16.x))));
            float steps = (0.055 * abs((fract((taper * 7.0)) - 0.5)));
            float _e46 = h;
            h = max(_e46, (tall * (taper + steps)));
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

