#version 100
precision highp float;

varying vec2 v_uv;

uniform float u_strength;

void main() {
    vec2 p = v_uv * 2.0 - 1.0;
    // Slightly wider than tall so the corners darken naturally.
    float d = length(p * vec2(1.0, 0.92));
    float v = smoothstep(0.42, 1.18, d);
    vec3 tint = mix(vec3(0.015, 0.025, 0.04), vec3(0.02, 0.01, 0.005), v);
    gl_FragColor = vec4(tint, v * u_strength);
}
