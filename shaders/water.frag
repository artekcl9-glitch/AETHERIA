#version 100
precision highp float;

varying vec3 v_world;
varying vec2 v_uv;
varying float v_dist;
varying float v_alpha;
varying vec2 v_screen;

uniform vec3 u_camera_pos;
uniform vec3 u_sun_dir;
uniform vec3 u_sun_color;
uniform vec3 u_sky_color;
uniform vec3 u_fog_color;
uniform float u_fog_density;
uniform float u_underwater;
uniform float u_exposure;
uniform float u_time;
uniform sampler2D u_refract;

float wave(vec2 p, float t) {
    return sin(p.x * 0.31 + t * 0.85) * 0.065
        + sin(p.y * 0.47 - t * 0.63) * 0.045
        + sin((p.x + p.y) * 0.17 + t * 0.41) * 0.075;
}

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float vnoise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash12(i);
    float b = hash12(i + vec2(1.0, 0.0));
    float c = hash12(i + vec2(0.0, 1.0));
    float d = hash12(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

void main() {
    vec2 p = v_world.xz;
    float eps = 0.18;
    float h0 = wave(p, u_time);
    float hx = wave(p + vec2(eps, 0.0), u_time);
    float hz = wave(p + vec2(0.0, eps), u_time);

    // Smooth ripples (the old quantized hash gave a square mosaic on wide
    // water sheets).
    float rip = (vnoise2(p * 2.4 + vec2(u_time * 0.28, -u_time * 0.22)) - 0.5) * 0.045;
    vec3 N = normalize(vec3(-(hx - h0) / eps + rip, 1.0, -(hz - h0) / eps - rip));
    if (u_underwater > 0.5) {
        N = -N;
    }

    vec3 V = normalize(u_camera_pos - v_world);
    vec3 L = normalize(u_sun_dir);
    float fres = pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 5.0);
    fres = 0.025 + 0.975 * fres;

    vec3 deep = vec3(0.008, 0.052, 0.080);
    vec3 shallow = vec3(0.022, 0.17, 0.20);
    vec3 reflection = u_sky_color * 0.50 + u_sun_color * 0.16;
    vec3 color = mix(mix(deep, shallow, 0.40), reflection, fres);

    // Screen-space refraction from the opaque copy of the scene. Render-target
    // textures are stored bottom-up, so flip the vertical axis like the final
    // composite pass does; otherwise the water reflects a mirrored scene.
    vec2 ruv = clamp(
        vec2(v_screen.x, 1.0 - v_screen.y) + N.xz * 0.010,
        vec2(0.002),
        vec2(0.998)
    );
    vec3 refr = texture2D(u_refract, ruv).rgb;
    color = mix(color, refr * vec3(0.55, 0.78, 0.92), 0.14);

    vec3 H = normalize(L + V);
    float spec = pow(max(dot(N, H), 0.0), 420.0) * 1.7;
    color += u_sun_color * spec;

    // Foam and sparkle on wave crests.
    float crest = smoothstep(0.16, 0.30, h0);
    float shimmer = 0.72 + 0.28 * sin(v_world.x * 2.7 + v_world.z * 2.1 + u_time * 2.2);
    color += vec3(0.34, 0.46, 0.48) * crest * shimmer * 0.20;
    float sparkle = pow(max(dot(N, H), 0.0), 180.0) * 0.35 * crest;
    color += u_sun_color * sparkle;

    float alpha = mix(0.62, 0.96, fres);
    if (u_underwater > 0.5) {
        color = mix(color, vec3(0.02, 0.12, 0.15), 0.4);
        alpha = mix(alpha, 0.72, 0.6);
    }

    float fog = 1.0 - exp(-pow(v_dist * u_fog_density, 2.0));
    fog = clamp(fog, 0.0, 0.97);
    color = mix(color, u_fog_color, fog);
    alpha = mix(alpha, 0.97, fog * 0.6);

    color *= u_exposure;
    color = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
    color = pow(max(color, vec3(0.0)), vec3(1.0 / 2.2));

    gl_FragColor = vec4(color, alpha * v_alpha);
}
