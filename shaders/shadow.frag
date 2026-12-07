#version 100
precision highp float;

varying vec4 v_color;

void main() {
    gl_FragColor = vec4(0.0, 0.0, 0.0, v_color.a);
}
