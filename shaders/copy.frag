#version 100
precision highp float;

varying vec2 v_uv;

uniform sampler2D u_src;

void main() {
    gl_FragColor = vec4(texture2D(u_src, v_uv).rgb, 1.0);
}
