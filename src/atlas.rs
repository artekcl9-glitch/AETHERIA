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
        12 => {
            // Grass card: bright blades; alpha is generated separately.
            let n = fbm(u, v, 8, 131, 3);
            let d = 0.78 + n * 0.22;
            (d * 0.66, d * 0.98, d * 0.46)
        }
        13 => {
            // Leaf card: clustered foliage with dark gaps; alpha separate.
            let clump = fbm(u, v, 10, 141, 4);
            let fine = pnoise2(u * 26.0, v * 26.0, 26, 26, 143);
            let d = 0.55 + clump * 0.30 + fine * 0.20;
            (d * 0.72, d * 1.04, d * 0.50)
        }
        14 => {
            // Brick: staggered courses with mortar joints and per-brick tone.
            let row = v * 4.0;
            let r = row.floor();
            let off = if (r as i32) % 2 == 0 { 0.0 } else { 0.5 };
            let col = (u * 2.0 + off).fract();
            let fx = (row.fract()).min(1.0 - row.fract());
            let fy = col.min(1.0 - col);
            let mortar = 1.0 - sstep(0.0, 0.05, fx.min(fy));
            let tone = hash2((r as i32).rem_euclid(8), (col * 8.0) as i32, 150);
            let n = fbm(u, v, 8, 151, 3);
            let d = (0.52 + tone * 0.20 + n * 0.12) * (1.0 - mortar * 0.62);
            (d * 1.10, d * 0.62, d * 0.50)
        }
        15 => {
            // Ice: pale blue with cracks and faint sparkle.
            let n = fbm(u, v, 6, 161, 3);
            let crack = 1.0 - sstep(0.0, 0.02, (fbm(u, v, 4, 163, 3) - 0.5).abs());
            let d = 0.74 + n * 0.16 - crack * 0.12;
            (d * 0.82, d * 0.94, d * 1.08)
        }
        16 => {
            // Gravel: many small grey-brown stones on a darker base.
            let stone = pnoise2(u * 14.0, v * 14.0, 14, 14, 171);
            let pebble = hash2(px as i32 / 6, py as i32 / 6, 173);
            let n = fbm(u, v, 10, 175, 3);
            let d = 0.36 + n * 0.14 + pebble * 0.22 - (1.0 - stone) * 0.05;
            (d * 1.02, d * 0.99, d * 0.94)
        }
        _ => {
            let n = fbm(u, v, 6, 7, 3);
            let d = 0.55 + n * 0.25;
            (d, d, d)
        }
    }
}

/// Alpha mask for the cutout cards (grass and leaves). Returns 1.0 for solid
/// pixels and 0.0 for holes, so `terrain.frag` can `discard` the gaps.
fn card_alpha(id: u32, u: f32, v: f32) -> f32 {
    if id == 12 {
        // Grass card: seven curved blades rooted at the bottom of the tile.
        let h = 1.0 - v;
        let mut a = 0.0;
        for i in 0..7u32 {
            let s = i * 97;
            let bx = 0.08 + i as f32 / 6.0 * 0.84
                + (hash2(i as i32, 0, 700 + s) - 0.5) * 0.045;
            let height = 0.52 + hash2(i as i32, 1, 701 + s) * 0.42;
            if h > height {
                continue;
            }
            let t = (h / height).clamp(0.0, 1.0);
            let bend = (hash2(i as i32, 2, 702 + s) - 0.5) * 0.20 * t * t;
            let width = 0.014 + 0.020 * (1.0 - t);
            if (u - (bx + bend)).abs() < width {
                a = 1.0;
            }
        }
        a
    } else if id == 13 {
        // Leaf card: overlapping leaf blobs with a few holes for the sky.
        let mut a = 0.0;
        for i in 0..11u32 {
            let s = i * 131;
            let cx = 0.14 + hash2(i as i32, 3, 800 + s) * 0.72;
            let cy = 0.12 + hash2(i as i32, 4, 801 + s) * 0.76;
            let rx = 0.085 + hash2(i as i32, 5, 802 + s) * 0.16;
            let ry = 0.065 + hash2(i as i32, 6, 803 + s) * 0.14;
            let dx = (u - cx) / rx;
            let dy = (v - cy) / ry;
            if dx * dx + dy * dy < 1.0 {
                a = 1.0;
            }
        }
        for i in 0..4u32 {
            let s = i * 71;
            let cx = 0.20 + hash2(i as i32, 7, 810 + s) * 0.60;
            let cy = 0.18 + hash2(i as i32, 8, 811 + s) * 0.64;
            let r = 0.018 + hash2(i as i32, 9, 812 + s) * 0.034;
            let dx = (u - cx) / r;
            let dy = (v - cy) / r;
            if dx * dx + dy * dy < 1.0 {
                a = 0.0;
            }
        }
        a
    } else {
        1.0
    }
}

/// UV inside an atlas tile, with a small inset so linear filtering does not
/// bleed between neighbouring materials. `u`/`v` are local card coordinates.
pub fn card_uv(id: u32, u: f32, v: f32) -> Vec2 {
    let idx = (id.max(1) - 1) as f32;
    let cell = vec2((idx as u32 % COLS) as f32, (idx as u32 / COLS) as f32);
    let f = vec2(0.035 + u.clamp(0.0, 1.0) * 0.93, 0.035 + v.clamp(0.0, 1.0) * 0.93);
    // The packed texture is 1024×512: the left half is the colour atlas and
    // the right half is the prefiltered mip level. Only X is halved.
    vec2((cell.x + f.x) * 0.125, (cell.y + f.y) * 0.25)
}

/// Simple box-filtered mip level used by the terrain shader at distance. This
/// is a real second texture rather than `glGenerateMipmap`, which macroquad
/// does not expose for `Texture2D`.
fn downsample(src: &Image, factor: u32) -> Image {
    let dw = (src.width as u32 / factor).max(1);
    let dh = (src.height as u32 / factor).max(1);
    let mut dst = Image::gen_image_color(dw as u16, dh as u16, Color::new(0.5, 0.5, 0.5, 1.0));
    for y in 0..dh {
        for x in 0..dw {
            let mut sum = [0.0f32; 4];
            let mut n = 0.0f32;
            for sy in 0..factor {
                for sx in 0..factor {
                    let px = (x * factor + sx).min(src.width as u32 - 1);
                    let py = (y * factor + sy).min(src.height as u32 - 1);
                    let i = ((py * src.width as u32 + px) * 4) as usize;
                    sum[0] += src.bytes[i] as f32;
                    sum[1] += src.bytes[i + 1] as f32;
                    sum[2] += src.bytes[i + 2] as f32;
                    sum[3] += src.bytes[i + 3] as f32;
                    n += 1.0;
                }
            }
            let i = ((y * dw + x) * 4) as usize;
            for c in 0..4 {
                dst.bytes[i + c] = (sum[c] / n) as u8;
            }
        }
    }
    dst
}

/// Nearest-neighbour upscale used to pack the prefiltered mip level back into
/// the same 512×512 half as the colour atlas.
fn upscale_nearest(src: &Image, w: u32, h: u32) -> Image {
    let mut dst = Image::gen_image_color(w as u16, h as u16, Color::new(0.5, 0.5, 0.5, 1.0));
    for y in 0..h {
        for x in 0..w {
            let sx = (x * src.width as u32 / w).min(src.width as u32 - 1);
            let sy = (y * src.height as u32 / h).min(src.height as u32 - 1);
            let si = ((sy * src.width as u32 + sx) * 4) as usize;
            let di = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                dst.bytes[di + c] = src.bytes[si + c];
            }
        }
    }
    dst
}

pub struct AtlasTextures {
    /// Packed 1024×512 texture: colour atlas on the left, prefiltered mip on
    /// the right. Both halves are sampled through macroquad's reserved
    /// `Texture` sampler, which is reliably bound to the mesh texture.
    pub color: Texture2D,
}

pub fn build_material_atlas() -> AtlasTextures {
    let mut image = Image::gen_image_color(ATLAS as u16, ATLAS as u16, Color::new(0.5, 0.5, 0.5, 1.0));
    for id in 1..=16u32 {
        let slot = id - 1;
        let ox = (slot % COLS) * TILE;
        let oy = (slot / COLS) * TILE;
        for y in 0..TILE {
            for x in 0..TILE {
                let u = (x as f32 + 0.5) / TILE as f32;
                let v = (y as f32 + 0.5) / TILE as f32;
                let (r, g, b) = tile(id, u, v, x, y);
                let a = card_alpha(id, u, v);
                let idx = (((oy + y) * ATLAS + (ox + x)) * 4) as usize;
                image.bytes[idx] = (r.clamp(0.0, 1.0) * 255.0) as u8;
                image.bytes[idx + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
                image.bytes[idx + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
                image.bytes[idx + 3] = (a.clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
    if std::env::var("AETHERIA_ATLAS_DEBUG").is_ok() {
        for (id, x, y) in [(12u32, 64u32, 64u32), (12, 20, 64), (13, 64, 64), (13, 20, 64)] {
            let slot = id - 1;
            let ox = (slot % COLS) * TILE;
            let oy = (slot / COLS) * TILE;
            let i = (((oy + y) * ATLAS + (ox + x)) * 4) as usize;
            println!(
                "atlas id {id} at {x},{y}: rgba {} {} {} {}",
                image.bytes[i], image.bytes[i + 1], image.bytes[i + 2], image.bytes[i + 3]
            );
        }
    }
    if let Ok(path) = std::env::var("AETHERIA_ATLAS_PNG") {
        image.export_png(&path);
    }
    let mip_small = downsample(&image, 4);
    let mip = upscale_nearest(&mip_small, ATLAS, ATLAS);
    if let Ok(path) = std::env::var("AETHERIA_ATLAS_MIP_PNG") {
        mip.export_png(&path);
    }
    // Pack colour and mip into one texture so both are reached through the
    // reserved `Texture` sampler (custom sampler slots are unreliable here).
    let mut packed = Image::gen_image_color(
        (ATLAS * 2) as u16,
        ATLAS as u16,
        Color::new(0.5, 0.5, 0.5, 1.0),
    );
    for y in 0..ATLAS {
        for x in 0..(ATLAS * 2) {
            let src = if x < ATLAS { &image } else { &mip };
            let sx = if x < ATLAS { x } else { x - ATLAS };
            let si = ((y * ATLAS + sx) * 4) as usize;
            let di = ((y * ATLAS * 2 + x) * 4) as usize;
            for c in 0..4 {
                packed.bytes[di + c] = src.bytes[si + c];
            }
        }
    }
    let texture = Texture2D::from_image(&packed);
    texture.set_filter(FilterMode::Linear);
    AtlasTextures { color: texture }
}
