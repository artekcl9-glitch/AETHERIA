#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Model;
uniform mat4 Projection;

varying float v_depth;
varying vec2 v_uv;

void main() {
    vec4 clip = Projection * Model * vec4(position, 1.0);
    v_depth = clip.z / clip.w * 0.5 + 0.5;
    v_uv = texcoord;
    gl_Position = clip;
}
