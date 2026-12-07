#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Model;
uniform mat4 Projection;
uniform float u_time;
uniform float u_wave_scale;
uniform vec3 u_camera_pos;

varying vec3 v_world;
varying vec2 v_uv;
varying vec2 v_screen;
varying float v_dist;
varying float v_alpha;

float wave(vec2 p, float t) {
    return sin(p.x * 0.29 + t * 0.90) * 0.115
        + sin(p.y * 0.43 - t * 0.70) * 0.080
        + sin((p.x + p.y) * 0.15 + t * 0.45) * 0.130
        + sin((p.x - p.y) * 0.70 - t * 1.40) * 0.028;
}

void main() {
    vec4 wp = Model * vec4(position, 1.0);
    wp.y += wave(wp.xz, u_time) * u_wave_scale;
    v_world = wp.xyz;
    v_uv = texcoord;
    v_dist = length(wp.xyz - u_camera_pos);
    v_alpha = color0.a / 255.0;
    gl_Position = Projection * wp;
    v_screen = gl_Position.xy / gl_Position.w * 0.5 + 0.5;
}
