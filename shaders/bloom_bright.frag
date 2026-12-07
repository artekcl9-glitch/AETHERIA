#version 100
precision highp float;

varying vec2 v_uv;

uniform sampler2D u_scene;
uniform float u_threshold;

void main() {
    vec3 c = texture2D(u_scene, v_uv).rgb;
    float l = max(c.r, max(c.g, c.b));
    // Soft knee: only the energy above the threshold blooms, so the sky does
    // not wash out the whole frame.
    float k = max(l - u_threshold, 0.0) / max(l, 0.0001);
    gl_FragColor = vec4(c * k, 1.0);
}
