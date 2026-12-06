#version 100
precision highp float;

varying vec2 v_uv;

uniform vec3 u_forward;
uniform vec3 u_right;
uniform vec3 u_up;
uniform float u_tan_half_fov;
uniform float u_aspect;
uniform vec3 u_zenith;
uniform vec3 u_horizon;
uniform vec3 u_sun_color;
uniform vec3 u_sun_dir;
uniform float u_time;
uniform float u_night;
uniform float u_underwater;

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

float fbm2(vec2 p) {
    float s = 0.0;
    float a = 0.5;
    for (int i = 0; i < 5; i++) {
        s += vnoise2(p) * a;
        p = p * 2.03 + vec2(13.7, -7.1);
        a *= 0.5;
    }
    return s;
}

void main() {
    // Texture coordinates have their origin at the top of the screen, while
    // the sky's up vector points towards the top, so flip the vertical axis.
    vec2 s = vec2(v_uv.x * 2.0 - 1.0, 1.0 - v_uv.y * 2.0);
    vec3 dir = normalize(u_forward
        + u_right * (s.x * u_tan_half_fov * u_aspect)
        + u_up * (s.y * u_tan_half_fov));

    float h = max(dir.y, 0.0);
    vec3 col = mix(u_horizon, u_zenith, pow(h, 0.55));

    // Below the horizon fades to a darker haze.
    if (dir.y < 0.0) {
        col = mix(u_horizon, u_horizon * 0.42, clamp(-dir.y * 2.5, 0.0, 1.0));
    }

    // Sun disk and atmospheric halo.
    float sd = max(dot(dir, normalize(u_sun_dir)), 0.0);
    col += u_sun_color * pow(sd, 1500.0) * 6.5;
    col += u_sun_color * pow(sd, 32.0) * 0.28;
    col += u_sun_color * pow(sd, 8.0) * 0.075;

    // Moon opposite the sun.
    vec3 moon_dir = normalize(-u_sun_dir);
    float md = max(dot(dir, moon_dir), 0.0);
    col += vec3(0.62, 0.72, 0.95) * smoothstep(0.9993, 0.9998, md) * u_night * 2.8;
    col += vec3(0.25, 0.35, 0.6) * pow(md, 90.0) * u_night * 0.22;

    // Stars, only on the night side and above the horizon.
    if (u_night > 0.01 && dir.y > 0.015) {
        vec2 sp = vec2(atan(dir.z, dir.x), asin(clamp(dir.y, -1.0, 1.0)));
        vec2 cell = floor(sp * 95.0);
        float rnd = hash12(cell);
        vec2 f = fract(sp * 95.0);
        vec2 star_pos = vec2(hash12(cell + 1.7), hash12(cell + 5.3));
        float d = length(f - star_pos);
        float star = smoothstep(0.12, 0.0, d) * step(0.955, rnd);
        star += smoothstep(0.06, 0.0, d) * step(0.995, rnd) * 1.8;
        col += vec3(0.8, 0.88, 1.0) * star * u_night * smoothstep(0.015, 0.22, dir.y);
    }

    // Procedural cloud deck, projected onto a virtual ceiling.
    if (dir.y > 0.015) {
        vec2 cp = dir.xz / max(dir.y, 0.02);
        vec2 wind = vec2(u_time * 0.008, u_time * 0.003);
        float c = fbm2(cp * 1.25 + wind);
        c = smoothstep(0.53, 0.78, c);
        float horizon_fade = smoothstep(0.02, 0.25, dir.y);
        vec3 cloud = mix(u_horizon * 0.9, u_sun_color * 0.9 + vec3(0.32), 0.45);
        cloud = mix(cloud * 0.42, cloud, 0.55 + u_night * -0.15);
        col = mix(col, cloud, c * 0.72 * horizon_fade);
    }

    // Warm horizon scattering toward the sun.
    vec3 hdir = normalize(vec3(dir.x, 0.0, dir.z) + vec3(0.0001, 0.0, 0.0));
    vec3 hsun = normalize(vec3(u_sun_dir.x, 0.0, u_sun_dir.z) + vec3(0.0001, 0.0, 0.0));
    float glow = pow(max(dot(hdir, hsun), 0.0), 7.0);
    col += u_sun_color * glow * 0.16 * (1.0 - smoothstep(0.0, 0.5, abs(dir.y)));

    if (u_underwater > 0.5) {
        col = mix(vec3(0.015, 0.10, 0.13), vec3(0.03, 0.22, 0.26), clamp(dir.y * 0.5 + 0.5, 0.0, 1.0));
        col *= 0.9;
    }

    col = pow(max(col, vec3(0.0)), vec3(1.0 / 2.2));
    gl_FragColor = vec4(col, 1.0);
}
