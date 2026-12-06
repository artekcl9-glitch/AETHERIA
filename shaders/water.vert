#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Model;
uniform mat4 Projection;
uniform float u_time;
uniform vec3 u_camera_pos;

varying vec3 v_world;
varying vec2 v_uv;
varying float v_dist;

float wave(vec2 p, float t) {
    return sin(p.x * 0.29 + t * 0.90) * 0.115
        + sin(p.y * 0.43 - t * 0.70) * 0.080
        + sin((p.x + p.y) * 0.15 + t * 0.45) * 0.130
        + sin((p.x - p.y) * 0.70 - t * 1.40) * 0.028;
}

void main() {
    vec4 wp = Model * vec4(position, 1.0);
    wp.y += wave(wp.xz, u_time);
    v_world = wp.xyz;
    v_uv = texcoord;
    v_dist = length(wp.xyz - u_camera_pos);
    gl_Position = Projection * wp;
}
