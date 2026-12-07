#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Model;
uniform mat4 Projection;
uniform vec3 u_camera_pos;
uniform float u_time;

varying vec3 v_world;
varying vec3 v_normal;
varying vec4 v_color;
varying float v_mat;
varying float v_dist;
varying vec2 v_uv;

void main() {
    vec4 wp = Model * vec4(position, 1.0);
    // normal.w stores the card height (0 at the root, 1 at the tip), so the
    // sway grows with height and the roots stay planted.
    float sway = normal.w;
    float phase = wp.x * 0.7 + wp.z * 0.9;
    wp.x += sin(u_time * 1.55 + phase) * 0.055 * sway;
    wp.z += cos(u_time * 1.25 + phase * 1.13) * 0.035 * sway;

    v_world = wp.xyz;
    v_normal = normal.xyz;
    v_mat = 20.0;
    v_color = color0 / 255.0;
    v_dist = length(wp.xyz - u_camera_pos);
    v_uv = texcoord;
    gl_Position = Projection * wp;
}
