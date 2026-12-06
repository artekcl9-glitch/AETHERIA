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
    return sin(p.x * 0.31 + t * 0.85) * 0.065
        + sin(p.y * 0.47 - t * 0.63) * 0.045
        + sin((p.x + p.y) * 0.17 + t * 0.41) * 0.075;
}

void main() {
    vec4 wp = Model * vec4(position, 1.0);
    wp.y += wave(wp.xz, u_time);
    v_world = wp.xyz;
    v_uv = texcoord;
    v_dist = length(wp.xyz - u_camera_pos);
    gl_Position = Projection * wp;
}
