//! Sparse grass tufts around the player.
//!
//! These are cheap crossed blade strips, not a full foliage system. They are
//! regenerated when the player moves far enough, which gives the ground scale
//! and breaks up the smooth density surface without touching the chunk meshes.

use macroquad::prelude::*;

use crate::atlas;
use crate::inventory::Substance;
use crate::world::World;

#[inline]
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
fn rand01(seed: u32, salt: u32) -> f32 {
    (hash(seed.wrapping_add(salt.wrapping_mul(0x9e37_79b9))) & 0xffff) as f32 / 65535.0
}

pub fn build_grass_mesh(
    world: &World,
    center: Vec3,
    radius: f32,
    texture: &Texture2D,
) -> Mesh {
    let sea = world.params.sea_level;
    let step = 0.42f32;
    let cells = (radius / step).ceil() as i32;
    let r2 = radius * radius;
    let base = Substance::Grass.base_color();
    let mut vertices: Vec<Vertex> = Vec::with_capacity(24_000);
    let mut indices: Vec<u16> = Vec::with_capacity(36_000);

    for gz in -cells..=cells {
        for gx in -cells..=cells {
            if vertices.len() + 16 > 45_000 {
                break;
            }
            let cell_seed = hash(
                (gx as u32)
                    .wrapping_mul(0x27d4_eb2d)
                    .wrapping_add((gz as u32).wrapping_mul(0x1656_67b1))
                    .wrapping_add(world.params.seed),
            );
            // About 62% of cells grow a tuft.
            if rand01(cell_seed, 1) > 0.82 {
                continue;
            }
            let x = center.x + gx as f32 * step + (rand01(cell_seed, 2) - 0.5) * step * 0.8;
            let z = center.z + gz as f32 * step + (rand01(cell_seed, 3) - 0.5) * step * 0.8;
            let dx = x - center.x;
            let dz = z - center.z;
            let d2 = dx * dx + dz * dz;
            if d2 > r2 {
                continue;
            }
            let h = world.surface_height(x, z);
            // The heightmap is sampled on a 1 m lattice, but the rendered
            // density surface can sit higher or lower. Probe the real surface
            // so blades are not buried inside the ground.
            let mut sy = h + 1.0;
            let mut found = false;
            for _ in 0..15 {
                if world.density_at(vec3(x, sy, z)) > 0.0 {
                    found = true;
                    break;
                }
                sy -= 0.11;
            }
            if !found || sy < sea + 0.30 {
                continue;
            }
            // Skip steep slopes: grass on a cliff face looks wrong.
            let hx = world.surface_height(x + 0.55, z);
            let hz = world.surface_height(x, z + 0.55);
            let slope = (hx - h).abs().max((hz - h).abs());
            if slope > 0.55 {
                continue;
            }
            if world.substance_at(vec3(x, sy - 0.06, z)) != Substance::Grass {
                continue;
            }
            // Fade height near the rebuild radius so the patch has no hard rim.
            let edge = (1.0 - ((d2.sqrt() / radius) - 0.72) / 0.28).clamp(0.0, 1.0);
            if edge <= 0.02 {
                continue;
            }
            let tuft_tint = 0.82 + rand01(cell_seed, 4) * 0.36;
            let dark = base * 0.75 * tuft_tint;
            let light = base * 1.10 * tuft_tint;
            let dark = [
                (dark.x.clamp(0.0, 1.0) * 255.0) as u8,
                (dark.y.clamp(0.0, 1.0) * 255.0) as u8,
                (dark.z.clamp(0.0, 1.0) * 255.0) as u8,
                255,
            ];
            let light = [
                (light.x.clamp(0.0, 1.0) * 255.0) as u8,
                (light.y.clamp(0.0, 1.0) * 255.0) as u8,
                (light.z.clamp(0.0, 1.0) * 255.0) as u8,
                255,
            ];

            // Alpha-cutout cards: three crossed quads per tuft. The atlas
            // supplies the blade silhouette, so a single card is a whole
            // clump of grass instead of two opaque triangles.
            let base_angle = rand01(cell_seed, 10) * std::f32::consts::TAU;
            let card_w = (0.11 + rand01(cell_seed, 11) * 0.07) * edge;
            let card_h = (0.17 + rand01(cell_seed, 12) * 0.18) * edge;
            let b = vec3(x, sy + 0.012, z);
            for k in 0..2u32 {
                let angle = base_angle + k as f32 * std::f32::consts::PI / 2.0;
                let (s, c) = angle.sin_cos();
                let dir = vec3(c, 0.0, s);
                let side = dir * card_w;
                let bend = dir * (0.02 + rand01(cell_seed, 13 + k) * 0.07) * edge;
                let top = b + vec3(0.0, card_h, 0.0) + bend;
                let bl = b - side;
                let br = b + side;
                let tr = top + side;
                let tl = top - side;
                if vertices.len() + 4 > 65_000 {
                    break;
                }
                let n = (dir.cross(vec3(0.0, 1.0, 0.0)) + vec3(0.0, 0.55, 0.0))
                    .normalize_or_zero();
                let i0 = vertices.len() as u16;
                for (p, col, uv, sway) in [
                    (bl, dark, atlas::card_uv(12, 0.0, 1.0), 0.0f32),
                    (br, dark, atlas::card_uv(12, 1.0, 1.0), 0.0),
                    (tr, light, atlas::card_uv(12, 1.0, 0.0), 1.0),
                    (tl, light, atlas::card_uv(12, 0.0, 0.0), 1.0),
                ] {
                    vertices.push(Vertex {
                        position: p,
                        uv,
                        color: col,
                        normal: vec4(n.x, n.y, n.z, sway),
                    });
                }
                indices.extend_from_slice(&[i0, i0 + 1, i0 + 2, i0, i0 + 2, i0 + 3]);
            }
        }
    }

    Mesh {
        vertices,
        indices,
        texture: Some(texture.clone()),
    }
}
