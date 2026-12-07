#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Model;
uniform mat4 Projection;

varying vec2 v_uv;

void main() {
    v_uv = texcoord;
    gl_Position = Projection * Model * vec4(position, 1.0);
}
