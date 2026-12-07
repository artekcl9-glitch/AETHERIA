#version 100
precision highp float;

varying vec2 v_uv;

uniform sampler2D u_src;
uniform vec2 u_texel;

void main() {
    // 9-tap Gaussian, applied horizontally and then vertically.
    vec3 s = texture2D(u_src, v_uv).rgb * 0.227027;
    s += texture2D(u_src, v_uv + u_texel * 1.0).rgb * 0.194594;
    s += texture2D(u_src, v_uv - u_texel * 1.0).rgb * 0.194594;
    s += texture2D(u_src, v_uv + u_texel * 2.0).rgb * 0.121621;
    s += texture2D(u_src, v_uv - u_texel * 2.0).rgb * 0.121621;
    s += texture2D(u_src, v_uv + u_texel * 3.0).rgb * 0.054054;
    s += texture2D(u_src, v_uv - u_texel * 3.0).rgb * 0.054054;
    s += texture2D(u_src, v_uv + u_texel * 4.0).rgb * 0.016216;
    s += texture2D(u_src, v_uv - u_texel * 4.0).rgb * 0.016216;
    gl_FragColor = vec4(s, 1.0);
}
