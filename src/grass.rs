//! Sparse grass tufts around the player.
//!
//! These are cheap crossed blade strips, not a full foliage system. They are
//! regenerated when the player moves far enough, which gives the ground scale
//! and breaks up the smooth density surface without touching the chunk meshes.

use macroquad::prelude::*;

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
            let normal = vec3(h - hx, 0.55, h - hz).normalize_or_zero();
            let normal = if normal.length_squared() < 0.1 {
                vec3(0.0, 1.0, 0.0)
            } else {
                (normal + vec3(0.0, 1.0, 0.0)).normalize_or_zero()
            };
            let tuft_tint = 0.82 + rand01(cell_seed, 4) * 0.36;
            let dark = base * 0.30 * tuft_tint;
            let light = base * 0.72 * tuft_tint;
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

            for blade in 0..2u32 {
                let angle = rand01(cell_seed, 10 + blade) * std::f32::consts::TAU;
                let (s, c) = angle.sin_cos();
                let side = vec3(-s, 0.0, c) * 0.012;
                let height = (0.14 + rand01(cell_seed, 20 + blade) * 0.26) * edge;
                let bend = vec3(c, 0.0, s)
                    * (0.03 + rand01(cell_seed, 30 + blade) * 0.10)
                    * edge;
                let b = vec3(x, sy + 0.015, z);
                let tl = b + vec3(0.0, height, 0.0) + bend - side * 0.18;
                let tr = b + vec3(0.0, height, 0.0) + bend + side * 0.18;
                let bl = b - side;
                let br = b + side;
                if vertices.len() + 4 > 65_000 {
                    break;
                }
                let i0 = vertices.len() as u16;
                for (p, col, sway) in [
                    (bl, dark, 0.0),
                    (br, dark, 0.0),
                    (tr, light, 1.0),
                    (tl, light, 1.0),
                ] {
                    vertices.push(Vertex {
                        position: p,
                        uv: vec2(sway, 0.0),
                        color: col,
                        normal: vec4(normal.x, normal.y, normal.z, 20.0),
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
