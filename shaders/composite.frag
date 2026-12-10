#version 100
precision highp float;

varying vec2 v_uv;

uniform sampler2D u_scene;
uniform sampler2D u_bloom;
uniform vec2 u_texel;
uniform float u_bloom_strength;
uniform float u_aa;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

vec3 fxaa(vec2 uv) {
    vec3 c = texture2D(u_scene, uv).rgb;
    float lc = luma(c);
    float ln = luma(texture2D(u_scene, uv + vec2(0.0, -u_texel.y)).rgb);
    float ls = luma(texture2D(u_scene, uv + vec2(0.0, u_texel.y)).rgb);
    float le = luma(texture2D(u_scene, uv + vec2(u_texel.x, 0.0)).rgb);
    float lw = luma(texture2D(u_scene, uv + vec2(-u_texel.x, 0.0)).rgb);
    float mn = min(lc, min(min(ln, ls), min(le, lw)));
    float mx = max(lc, max(max(ln, ls), max(le, lw)));
    if (mx - mn < max(0.025, mx * 0.10)) {
        return c;
    }
    vec2 dir = vec2(-(ln - ls), (le - lw));
    float d = max(abs(dir.x), abs(dir.y));
    dir = d > 0.0001 ? dir / d : vec2(0.0);
    vec3 a = texture2D(u_scene, uv + dir * u_texel * 1.25).rgb;
    vec3 b = texture2D(u_scene, uv - dir * u_texel * 1.25).rgb;
    return mix(c, (a + b) * 0.5, 0.52);
}

void main() {
    // Render-target textures are stored bottom-up relative to the screen.
    vec2 uv = vec2(v_uv.x, 1.0 - v_uv.y);
    // FXAA only runs when post-processing is enabled; otherwise a single
    // sample keeps the low-end path cheap.
    vec3 c = u_aa > 0.5 ? fxaa(uv) : texture2D(u_scene, uv).rgb;
    if (u_bloom_strength > 0.001) {
        c += texture2D(u_bloom, uv).rgb * u_bloom_strength;
    }

    // Gentle grading: a touch more saturation and contrast.
    c = mix(vec3(luma(c)), c, 1.035);
    c = (c - 0.5) * 1.0 + 0.5;
    c = clamp(c, 0.0, 1.0);
    gl_FragColor = vec4(c, 1.0);
}
