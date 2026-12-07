//! Procedural material atlas.
//!
//! The game deliberately ships without external assets, so the texture atlas
//! is generated at startup. Each 128×128 tile is a detail multiplier around
//! mid-grey; the terrain shader multiplies it by the per-vertex material
//! colour. Tiles are laid out 4×4 and indexed by `Substance::id() - 1`.

use macroquad::prelude::*;

const ATLAS: u32 = 512;
const TILE: u32 = 128;
const COLS: u32 = 4;

#[inline]
fn sstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 0x00ff_ffff as f32
}

/// Value noise whose lattice wraps after `period_x` / `period_y` cells, so a
/// tile repeats seamlessly. Separate periods allow stretched (anisotropic)
/// detail such as wood grain or bark ridges.
fn pnoise2(x: f32, y: f32, period_x: i32, period_y: i32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let fx = x - xi as f32;
    let fy = y - yi as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let w = |ix: i32, iy: i32| {
        hash2(
            ix.rem_euclid(period_x),
            iy.rem_euclid(period_y),
            seed,
        )
    };
    let a = w(xi, yi);
    let b = w(xi + 1, yi);
    let c = w(xi, yi + 1);
    let d = w(xi + 1, yi + 1);
    let ab = a + (b - a) * sx;
    let cd = c + (d - c) * sx;
    ab + (cd - ab) * sy
}

fn fbm2(
    u: f32,
    v: f32,
    period_x: i32,
    period_y: i32,
    seed: u32,
    octaves: u32,
) -> f32 {
    let mut sum = 0.0;
    let mut norm = 0.0;
    let mut amp = 0.5;
    let mut cells_x = period_x as f32;
    let mut cells_y = period_y as f32;
    let mut px = period_x;
    let mut py = period_y;
    for i in 0..octaves {
        sum += amp
            * pnoise2(
                u * cells_x,
                v * cells_y,
                px,
                py,
                seed.wrapping_add(i * 131),
            );
        norm += amp;
        amp *= 0.5;
        cells_x *= 2.0;
        cells_y *= 2.0;
        px *= 2;
        py *= 2;
    }
    sum / norm.max(1e-6)
}

#[inline]
fn fbm(u: f32, v: f32, period: i32, seed: u32, octaves: u32) -> f32 {
    fbm2(u, v, period, period, seed, octaves)
}

/// Detail colour for one material id at tile coordinates `u, v` in `0..1`.
fn tile(id: u32, u: f32, v: f32, px: u32, py: u32) -> (f32, f32, f32) {
    match id {
        1 => {
            // Dirt: clumpy earth with grit and small pebbles.
            let n = fbm(u, v, 6, 11, 4);
            let grit = pnoise2(u * 40.0, v * 40.0, 40, 40, 13);
            let mut d = 0.50 + n * 0.30;
            if grit > 0.80 {
                d *= 0.62;
            } else if grit < 0.07 {
                d *= 1.14;
            }
            (d * 1.02, d * 0.93, d * 0.84)
        }
        2 => {
            // Grass: vertical blades plus broad colour clumps.
            let n = fbm(u, v, 6, 21, 4);
            let blade = 0.5 + 0.5 * (u * 6.2831853 * 15.0 + n * 9.0).sin();
            let mut d = 0.42 + n * 0.22 + blade * 0.22;
            if blade < 0.16 {
                d *= 0.74;
            }
            if hash2(px as i32 / 7, py as i32 / 7, 29) > 0.988 {
                d = 1.05;
            }
            (d * 0.84, d * 1.06, d * 0.66)
        }
        3 => {
            // Stone: mottled rock with thin dark veins.
            let n = fbm(u, v, 5, 31, 5);
            let n2 = fbm(u, v, 10, 37, 4);
            let vein = 1.0 - sstep(0.0, 0.045, (n2 - 0.5).abs());
            let d = (0.55 + n * 0.32) * (1.0 - vein * 0.42);
            let speck = hash2(px as i32, py as i32, 41);
            let d = d * (0.94 + speck * 0.10);
            (d, d, d * 1.02)
        }
        4 => {
            // Sand: warm fine grain.
            let n = fbm(u, v, 24, 51, 3);
            let grain = hash2(px as i32, py as i32, 53);
            let d = 0.56 + n * 0.22 + (grain - 0.5) * 0.16;
            (d * 1.05, d * 0.96, d * 0.80)
        }
        5 => {
            // Snow: soft blue-white with sparse sparkle.
            let n = fbm(u, v, 6, 61, 3);
            let mut d = 0.72 + n * 0.18;
            if hash2(px as i32 / 2, py as i32 / 2, 63) > 0.97 {
                d = 1.06;
            }
            (d * 0.96, d * 0.99, d * 1.06)
        }
        6 => {
            // Clay: smooth horizontal bands.
            let n = fbm(u, v, 4, 71, 3);
            let band = 0.5 + 0.5 * (v * 6.2831853 * 6.0 + n * 5.0).sin();
            let d = 0.54 + n * 0.18 + band * 0.10;
            (d * 1.06, d * 0.88, d * 0.82)
        }
        7 => {
            // Bark: deep vertical ridges.
            let ridges = pnoise2(u * 18.0, v * 3.0, 18, 3, 81);
            let groove = sstep(0.35, 0.65, ridges);
            let fine = pnoise2(u * 50.0, v * 10.0, 50, 10, 83);
            let d = 0.46 + groove * 0.30 + fine * 0.14;
            (d * 1.05, d * 0.88, d * 0.74)
        }
        8 => {
            // Leaves: clustered blobs with dark gaps (opaque, no alpha test).
            let clump = fbm(u, v, 9, 91, 4);
            let leaf = pnoise2(u * 22.0, v * 22.0, 22, 22, 93);
            let mut d = 0.42 + clump * 0.34 + leaf * 0.18;
            if leaf < 0.22 {
                d *= 0.55;
            }
            (d * 0.84, d * 1.04, d * 0.68)
        }
        9 => {
            // Crystal: bright facets.
            let facet = ((u * 3.0 + v * 2.0) * 3.1415927).sin().abs();
            let n = fbm(u, v, 6, 101, 3);
            let d = 0.58 + facet * 0.25 + n * 0.12;
            (d * 0.82, d * 1.00, d * 1.10)
        }
        10 => {
            // Obsidian: dark glass with purple streaks.
            let n = fbm(u, v, 5, 111, 4);
            let streak = pnoise2(u * 30.0, v * 2.0, 30, 2, 113);
            let d = 0.26 + n * 0.22 + streak * 0.10;
            (d * 0.92, d * 0.86, d * 1.12)
        }
        11 => {
            // Planks: four boards per tile, dark seams and grain.
            let bf = v * 4.0;
            let board = bf.floor();
            let f = bf.fract();
            let seam = sstep(0.0, 0.045, f.min(1.0 - f));
            let tone = hash2((board as i32).rem_euclid(4), 0, 121);
            let grain = fbm2(u, v, 3, 18, 123, 3);
            let d = (0.50 + tone * 0.16 + grain * 0.20) * (0.55 + 0.45 * seam);
            (d * 1.04, d * 0.90, d * 0.76)
        }
        _ => {
            let n = fbm(u, v, 6, 7, 3);
            let d = 0.55 + n * 0.25;
            (d, d, d)
        }
    }
}

pub fn build_material_atlas() -> Texture2D {
    let mut image = Image::gen_image_color(ATLAS as u16, ATLAS as u16, Color::new(0.5, 0.5, 0.5, 1.0));
    for id in 1..=11u32 {
        let slot = id - 1;
        let ox = (slot % COLS) * TILE;
        let oy = (slot / COLS) * TILE;
        for y in 0..TILE {
            for x in 0..TILE {
                let u = (x as f32 + 0.5) / TILE as f32;
                let v = (y as f32 + 0.5) / TILE as f32;
                let (r, g, b) = tile(id, u, v, x, y);
                let idx = (((oy + y) * ATLAS + (ox + x)) * 4) as usize;
                image.bytes[idx] = (r.clamp(0.0, 1.0) * 255.0) as u8;
                image.bytes[idx + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
                image.bytes[idx + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
                image.bytes[idx + 3] = 255;
            }
        }
    }
    if let Ok(path) = std::env::var("AETHERIA_ATLAS_PNG") {
        image.export_png(&path);
    }
    let texture = Texture2D::from_image(&image);
    texture.set_filter(FilterMode::Linear);
    texture
}
