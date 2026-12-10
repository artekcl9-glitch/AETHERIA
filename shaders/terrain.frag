#version 100
precision highp float;

varying vec3 v_world;
varying vec3 v_normal;
varying vec4 v_color;
varying float v_mat;
varying float v_dist;
varying vec2 v_uv;

uniform vec3 u_camera_pos;
uniform vec3 u_sun_dir;
uniform vec3 u_sun_color;
uniform vec3 u_sky_color;
uniform vec3 u_ground_color;
uniform vec3 u_fog_color;
uniform float u_fog_density;
uniform float u_water_level;
uniform float u_underwater;
uniform float u_exposure;
uniform float u_time;

// The mesh texture is the packed procedural atlas: colour on the left half
// and a prefiltered mip level on the right. Macroquad reserves the name
// `Texture` and always binds the current mesh texture to it.
uniform sampler2D Texture;
// Directional shadow map rendered from the sun.
uniform sampler2D u_shadow;
uniform mat4 u_light_vp;
uniform float u_shadow_strength;
uniform float u_debug;

float hash13(vec3 p) {
    p = fract(p * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

float vnoise(vec3 p) {
    vec3 i = floor(p);
    vec3 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float n000 = hash13(i);
    float n100 = hash13(i + vec3(1.0, 0.0, 0.0));
    float n010 = hash13(i + vec3(0.0, 1.0, 0.0));
    float n110 = hash13(i + vec3(1.0, 1.0, 0.0));
    float n001 = hash13(i + vec3(0.0, 0.0, 1.0));
    float n101 = hash13(i + vec3(1.0, 0.0, 1.0));
    float n011 = hash13(i + vec3(0.0, 1.0, 1.0));
    float n111 = hash13(i + vec3(1.0, 1.0, 1.0));
    float nx00 = mix(n000, n100, f.x);
    float nx10 = mix(n010, n110, f.x);
    float nx01 = mix(n001, n101, f.x);
    float nx11 = mix(n011, n111, f.x);
    return mix(mix(nx00, nx10, f.y), mix(nx01, nx11, f.y), f.z);
}

vec2 tile_uv(float id, vec2 uv) {
    float idx = clamp(id - 1.0, 0.0, 15.0);
    vec2 cell = vec2(mod(idx, 4.0), floor(idx / 4.0));
    vec2 f = fract(uv);
    // Inset by 3% so linear filtering does not bleed into the next tile. The
    // packed atlas is 1024 wide: colour is the left half (0..0.5), while the
    // vertical tile size stays 0.25.
    f = 0.03 + f * 0.94;
    return vec2((cell.x + f.x) * 0.125, (cell.y + f.y) * 0.25);
}

vec3 sample_atlas(vec2 uv, float mip) {
    vec3 c = texture2D(Texture, uv).rgb;
    // Skip the second (mip) fetch for nearby fragments where the blend weight
    // is already zero.
    if (mip > 0.001) {
        c = mix(c, texture2D(Texture, uv + vec2(0.5, 0.0)).rgb, mip);
    }
    return c;
}

vec3 tri_detail(vec3 p, vec3 N, float id, float scale) {
    vec3 w = abs(N);
    w = pow(w, vec3(6.0));
    w /= max(w.x + w.y + w.z, 1e-4);
    // Blend towards the prefiltered half at distance to avoid shimmering.
    float mip = smoothstep(18.0, 92.0, v_dist);
    vec3 x = sample_atlas(tile_uv(id, p.zy * scale), mip);
    vec3 y = sample_atlas(tile_uv(id, p.xz * scale), mip);
    vec3 z = sample_atlas(tile_uv(id, p.xy * scale), mip);
    return x * w.x + y * w.y + z * w.z;
}

float atlas_luma(vec2 uv) {
    return dot(texture2D(Texture, uv).rgb, vec3(0.30, 0.59, 0.11));
}

/// Expand the atlas detail around mid-grey so it actually reads in the final
/// image instead of being swallowed by lighting.
vec3 detail_contrast(vec3 s) {
    return vec3(1.0) + (s - vec3(0.5)) * 1.55;
}

float unpack_depth(vec4 rgba) {
    return dot(rgba, vec4(1.0, 1.0 / 255.0, 1.0 / 65025.0, 1.0 / 16581375.0));
}

float shadow_factor(vec3 world, vec3 n, vec3 l) {
    // Normal offset: push the lookup point off the surface along its normal
    // (more on grazing angles). It removes shadow acne without a large bias,
    // so contact edges stay attached to the object casting them.
    float grazing = 1.0 - clamp(dot(n, l), 0.0, 1.0);
    world += n * (0.02 + 0.07 * grazing);
    vec4 lp = u_light_vp * vec4(world, 1.0);
    vec3 proj = lp.xyz / lp.w * 0.5 + 0.5;
    if (proj.x < 0.002 || proj.x > 0.998 || proj.y < 0.002
        || proj.y > 0.998 || proj.z > 1.0 || proj.z < 0.0) {
        return 1.0;
    }
    // 4×4 PCF (16 taps) over a slightly widened kernel: softer penumbrae
    // than the old 3×3, with a small constant bias for what is left.
    float bias = 0.0012;
    vec2 texel = vec2(1.0 / 2048.0) * 1.35;
    float s = 0.0;
    for (int y = 0; y < 4; y++) {
        for (int x = 0; x < 4; x++) {
            vec2 o = vec2(float(x), float(y)) - 1.5;
            float d = unpack_depth(texture2D(u_shadow, proj.xy + o * texel));
            s += (proj.z - bias > d) ? 0.0 : 1.0;
        }
    }
    return s / 16.0;
}

void main() {
    vec3 N = normalize(v_normal);
    vec3 V = normalize(u_camera_pos - v_world);
    vec3 L = normalize(u_sun_dir);
    float mat = floor(v_mat + 0.5);

    vec3 albedo = v_color.rgb;
    bool card = mat > 19.5;
    float grain = 0.0;

    if (card) {
        // Alpha-cutout card: grass (20) or leaves (21). The atlas tile has a
        // real alpha mask, so gaps become sky instead of solid geometry.
        vec4 t = texture2D(Texture, v_uv);
        if (t.a < 0.42) {
            discard;
        }
        // Cards are lit like foliage, not like a flat wall: bias the normal
        // towards the sky and compensate the darker vertex tint that used to
        // be multiplied by an untextured blade colour.
        albedo = t.rgb * v_color.rgb * (mat > 20.5 ? 1.02 : 0.82);
        N = normalize(v_normal);
        if (!gl_FrontFacing) {
            N = -N;
        }
        N = normalize(mix(N, vec3(0.0, 1.0, 0.0), mat > 20.5 ? 0.58 : 0.82));
        if (mat > 20.5) {
            // Leaves: a little transmitted green light from the sun.
            albedo *= 0.92 + 0.20 * max(N.y, 0.0);
        }
    } else {
        // Fine procedural grain keeps interpolated surfaces from looking plastic.
        grain = vnoise(v_world * 0.9) - 0.5;
        float fine = vnoise(v_world * 4.7 + 17.0) - 0.5;
        float micro = vnoise(v_world * 14.0 + 3.0) - 0.5;
        albedo *= 1.0 + grain * 0.16 + fine * 0.07 + micro * 0.03;

        // Real per-material texture detail from the generated atlas.
        if (mat > 0.5 && mat < 16.5) {
            float fade = 1.0 - smoothstep(22.0, 95.0, v_dist);
            vec3 d1 = detail_contrast(tri_detail(v_world, N, mat, 2.05));
            vec3 d2 = detail_contrast(tri_detail(v_world, N, mat, 6.10));
            vec3 d3 = detail_contrast(tri_detail(v_world, N, mat, 13.0));
            vec3 det = mix(vec3(1.0), d1, 0.82);
            det *= mix(vec3(1.0), d2, 0.26);
            det *= mix(vec3(1.0), d3, 0.12);
            albedo *= mix(vec3(1.0), det, fade);
        }

        // Broad grass patches plus a cheap procedural normal so even the flat
        // plain reads as a rough, uneven surface instead of a plastic plane.
        float patch = vnoise(v_world * 0.12 + vec3(3.1, 1.7, 5.3)) - 0.5;
        albedo *= 1.0 + patch * (mat > 1.5 && mat < 2.5 ? 0.24 : 0.07);
        float dn1 = vnoise(v_world * 1.7 + vec3(9.0, 2.0, 4.0)) - 0.5;
        float dn2 = vnoise(v_world * 7.0 - vec3(4.0, 6.0, 1.0)) - 0.5;
        N = normalize(N + vec3(dn1 * 0.38 + dn2 * 0.14, 0.0, dn2 * 0.38 - dn1 * 0.14));

        // Normal detail derived from the colour atlas height (finite
        // differences on the dominant projection). It fades with distance so
        // far terrain stays calm.
        if (mat > 0.5 && mat < 16.5) {
            float nfade = 1.0 - smoothstep(14.0, 70.0, v_dist);
            vec3 w = abs(N);
            vec2 uv;
            vec3 tangent;
            vec3 bitangent;
            if (w.y >= w.x && w.y >= w.z) {
                uv = tile_uv(mat, v_world.xz * 4.1);
                tangent = vec3(1.0, 0.0, 0.0);
                bitangent = vec3(0.0, 0.0, 1.0);
            } else if (w.x >= w.z) {
                uv = tile_uv(mat, v_world.zy * 4.1);
                tangent = vec3(0.0, 0.0, 1.0);
                bitangent = vec3(0.0, 1.0, 0.0);
            } else {
                uv = tile_uv(mat, v_world.xy * 4.1);
                tangent = vec3(1.0, 0.0, 0.0);
                bitangent = vec3(0.0, 1.0, 0.0);
            }
            vec2 e = vec2(1.0 / 1024.0, 1.0 / 512.0);
            vec2 muv = uv + vec2(0.5, 0.0);
            if (nfade > 0.001) {
                float h0 = atlas_luma(muv);
                float hx = atlas_luma(muv + vec2(e.x, 0.0));
                float hy = atlas_luma(muv + vec2(0.0, e.y));
                vec2 grad = vec2(hx - h0, hy - h0) * 3.0;
                N = normalize(N - tangent * grad.x * nfade - bitangent * grad.y * nfade);
            }
        }

        if (mat > 5.5 && mat < 6.5) {
            // clay: subtle horizontal bands
            albedo *= 1.0 + sin(v_world.y * 4.0 + grain * 3.0) * 0.04;
        }
        if (mat > 2.5 && mat < 3.5) {
            // stone strata
            float strata = sin(v_world.y * 2.2 + vnoise(v_world * 0.35) * 5.0);
            albedo *= 1.0 + strata * 0.045;
        }
        if (mat > 6.5 && mat < 7.5) {
            // wood grain / bark
            float wood_grain = sin(v_world.y * 4.6 + vnoise(v_world * 0.8) * 5.0);
            albedo *= 1.0 + wood_grain * 0.07;
        }
        if (mat > 7.5 && mat < 8.5) {
            // leaves block: add a little transmitted green light
            albedo *= 0.9 + 0.18 * max(N.y, 0.0);
        }
        if (mat > 10.5 && mat < 11.5) {
            // Built planks (material 11). Horizontal boards on walls, boards
            // running along X on floors and ceilings. Dark seams plus a per-board
            // tone make houses look built instead of painted brown.
            float coord;
            float along;
            if (abs(N.y) < 0.7) {
                coord = v_world.y;
                along = abs(N.x) > abs(N.z) ? v_world.z : v_world.x;
            } else {
                coord = v_world.z;
                along = v_world.x;
            }
            float boardf = coord / 0.32;
            float board = fract(boardf);
            float seam = smoothstep(0.0, 0.07, min(board, 1.0 - board));
            albedo *= mix(0.56, 1.0, seam);
            float id = floor(boardf) + (abs(N.y) >= 0.7 ? 37.0 : 0.0);
            float tone = hash13(vec3(id, floor(along * 0.65), 4.0));
            albedo *= 0.88 + tone * 0.24;
            float grain2 = vnoise(vec3(along * 8.0, id * 5.3, 2.0)) - 0.5;
            albedo *= 1.0 + grain2 * 0.13;
        }
    }

    float ndl = max(dot(N, L), 0.0);
    float wrap = clamp(dot(N, L) * 0.5 + 0.5, 0.0, 1.0);
    vec3 hemi = mix(u_ground_color, u_sky_color, N.y * 0.5 + 0.5);
    float ao = mix(0.42, 1.0, v_color.a);
    vec3 ambient = hemi * (0.42 + 0.20 * max(N.y, 0.0)) * ao;
    ambient += vec3(0.075, 0.082, 0.095) * ao;

    float shade = 1.0;
    if (u_shadow_strength > 0.001) {
        shade = mix(1.0, shadow_factor(v_world, N, L), u_shadow_strength);
    }
    vec3 direct = u_sun_color * ndl * (0.85 + 0.15 * wrap) * mix(0.62, 1.0, ao) * shade;

    float spec_power = 38.0;
    float spec_amount = 0.025;
    if (mat > 4.5 && mat < 5.5) {
        spec_power = 120.0;
        spec_amount = 0.16;
    } else if (mat > 8.5 && mat < 9.5) {
        spec_power = 180.0;
        spec_amount = 0.35;
    } else if (mat > 9.5 && mat < 10.5) {
        spec_power = 220.0;
        spec_amount = 0.55;
    } else if (mat > 14.5 && mat < 15.5) {
        // Ice: a glossy, cold highlight.
        spec_power = 90.0;
        spec_amount = 0.22;
    } else if (mat > 6.5 && mat < 7.5) {
        spec_power = 24.0;
        spec_amount = 0.018;
    }
    vec3 H = normalize(L + V);
    vec3 specular = u_sun_color * pow(max(dot(N, H), 0.0), spec_power) * spec_amount * ndl * shade;

    vec3 emission = vec3(0.0);
    if (mat > 8.5 && mat < 9.5) {
        float pulse = 0.55 + 0.45 * sin(u_time * 1.7 + v_world.y * 2.3 + v_world.x * 0.7);
        emission = vec3(0.06, 0.35, 0.44) * (0.45 + 0.75 * pulse);
    }

    vec3 color = albedo * (ambient + direct + vec3(0.045)) + specular + emission;

    // Height fog / aerial perspective.
    float fog = 1.0 - exp(-pow(v_dist * u_fog_density, 2.0));
    fog = clamp(fog, 0.0, 0.965);
    if (u_underwater > 0.5) {
        float uw = 1.0 - exp(-max(v_dist - 1.0, 0.0) * 0.085);
        fog = clamp(max(fog, uw), 0.0, 0.94);
        color = mix(color, color * vec3(0.55, 0.9, 0.95), 0.35);
    }
    color = mix(color, u_fog_color, fog);

    color *= u_exposure;
    color = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
    color = pow(max(color, vec3(0.0)), vec3(1.0 / 2.2));

    if (u_debug > 0.5) {
        if (u_debug > 1.5) {
            vec4 lp = u_light_vp * vec4(v_world, 1.0);
            vec3 proj = lp.xyz / lp.w * 0.5 + 0.5;
            if (u_debug < 2.5) {
                gl_FragColor = vec4(proj.x, proj.y, proj.z, 1.0);
            } else {
                gl_FragColor = vec4(
                    vec3(unpack_depth(texture2D(u_shadow, proj.xy))),
                    1.0
                );
            }
            return;
        }
        gl_FragColor = vec4(vec3(shade), 1.0);
        return;
    }
    gl_FragColor = vec4(color, 1.0);
}
