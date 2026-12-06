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
varying float v_dist;
varying float v_alpha;

void main() {
    vec4 wp = Model * vec4(position, 1.0);
    wp.y += sin(wp.x * 0.65 + u_time * 1.25) * 0.016
          + sin(wp.z * 0.90 - u_time * 1.05) * 0.012;
    v_world = wp.xyz;
    v_dist = length(wp.xyz - u_camera_pos);
    v_alpha = color0.a / 255.0;
    gl_Position = Projection * wp;
}
