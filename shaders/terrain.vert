#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Model;
uniform mat4 Projection;
uniform vec3 u_camera_pos;

varying vec3 v_world;
varying vec3 v_normal;
varying vec4 v_color;
varying float v_mat;
varying float v_dist;
varying vec2 v_uv;

void main() {
    vec4 wp = Model * vec4(position, 1.0);
    v_world = wp.xyz;
    v_normal = normal.xyz;
    v_mat = normal.w;
    v_color = color0 / 255.0;
    v_dist = length(wp.xyz - u_camera_pos);
    v_uv = texcoord;
    gl_Position = Projection * wp;
}
