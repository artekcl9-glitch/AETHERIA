#version 100
precision highp float;

varying vec3 v_world;
varying float v_dist;
varying float v_alpha;

uniform vec3 u_camera_pos;
uniform vec3 u_fog_color;
uniform float u_fog_density;
uniform float u_exposure;
uniform float u_time;

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float vnoise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash12(i);
    float b = hash12(i + vec2(1.0, 0.0));
    float c = hash12(i + vec2(0.0, 1.0));
    float d = hash12(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

void main() {
    vec2 p = v_world.xz * 0.9;
    float t = u_time * 0.35;
    float n = vnoise2(p + vec2(t, -t * 0.7)) * 0.55
            + vnoise2(p * 2.1 + vec2(-t * 0.6, t)) * 0.30
            + vnoise2(p * 4.3 + vec2(t * 1.2, 3.7)) * 0.15;

    float veins = smoothstep(0.47, 0.82, n);
    vec3 crust = vec3(0.16, 0.025, 0.008);
    vec3 hot = vec3(1.0, 0.30, 0.02);
    vec3 white = vec3(1.0, 0.83, 0.28);
    vec3 col = mix(crust, hot, smoothstep(0.20, 0.68, n));
    col = mix(col, white, veins * 0.85);

    // Slow dark plates drifting on the surface.
    float plate = smoothstep(0.62, 0.92, vnoise2(p * 0.55 - vec2(t * 0.3, 7.0)));
    col = mix(col, vec3(0.08, 0.012, 0.004), plate * 0.35);

    float fog = 1.0 - exp(-pow(v_dist * u_fog_density, 2.0));
    col = mix(col, u_fog_color, clamp(fog, 0.0, 0.90));

    col *= u_exposure;
    col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
    col = pow(max(col, vec3(0.0)), vec3(1.0 / 2.2));
    gl_FragColor = vec4(col, v_alpha);
}
