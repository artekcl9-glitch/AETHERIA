#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Model;
uniform mat4 Projection;

varying vec4 v_color;

void main() {
    v_color = color0 / 255.0;
    gl_Position = Projection * Model * vec4(position, 1.0);
}
