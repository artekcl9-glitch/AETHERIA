//! Smooth, continuous world representation.
//!
//! The world is stored as a scalar density field on a regular lattice
//! (positive = solid, negative = air) plus a per-cell substance id.
//! Meshing runs marching tetrahedra over that field, which is what removes
//! the "blocky" look while keeping the freedom to carve and build anywhere.

use std::collections::VecDeque;

use macroquad::prelude::*;

use crate::inventory::Substance;

pub const CHUNK_SIZE: i32 = 16;
pub const WORLD_X: usize = 256;
pub const WORLD_Y: usize = 96;
pub const WORLD_Z: usize = 256;
pub const DIM_X: usize = WORLD_X + 1;
pub const DIM_Y: usize = WORLD_Y + 1;
pub const DIM_Z: usize = WORLD_Z + 1;
pub const CHUNKS_X: i32 = WORLD_X as i32 / CHUNK_SIZE;
pub const CHUNKS_Y: i32 = WORLD_Y as i32 / CHUNK_SIZE;
pub const CHUNKS_Z: i32 = WORLD_Z as i32 / CHUNK_SIZE;

// -------------------------------------------------------------------------
// Deterministic value noise
// -------------------------------------------------------------------------

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
fn hash2(seed: u32, x: i32, z: i32) -> f32 {
    let h = seed
        ^ (x as u32).wrapping_mul(0x8da6_b343)
        ^ (z as u32).wrapping_mul(0xd816_3841);
    (hash_u32(h) as f32) * (1.0 / (u32::MAX as f32))
}

#[inline]
fn hash3(seed: u32, x: i32, y: i32, z: i32) -> f32 {
    let h = seed
        ^ (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    (hash_u32(h) as f32) * (1.0 / (u32::MAX as f32))
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn value_noise2(seed: u32, x: f32, z: f32) -> f32 {
    let xi = x.floor();
    let zi = z.floor();
    let fx = fade(x - xi);
    let fz = fade(z - zi);
    let (xi, zi) = (xi as i32, zi as i32);
    let a = hash2(seed, xi, zi);
    let b = hash2(seed, xi + 1, zi);
    let c = hash2(seed, xi, zi + 1);
    let d = hash2(seed, xi + 1, zi + 1);
    lerp(lerp(a, b, fx), lerp(c, d, fx), fz)
}

pub fn value_noise3(seed: u32, x: f32, y: f32, z: f32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let zi = z.floor();
    let fx = fade(x - xi);
    let fy = fade(y - yi);
    let fz = fade(z - zi);
    let (xi, yi, zi) = (xi as i32, yi as i32, zi as i32);
    let c000 = hash3(seed, xi, yi, zi);
    let c100 = hash3(seed, xi + 1, yi, zi);
    let c010 = hash3(seed, xi, yi + 1, zi);
    let c110 = hash3(seed, xi + 1, yi + 1, zi);
    let c001 = hash3(seed, xi, yi, zi + 1);
    let c101 = hash3(seed, xi + 1, yi, zi + 1);
    let c011 = hash3(seed, xi, yi + 1, zi + 1);
    let c111 = hash3(seed, xi + 1, yi + 1, zi + 1);
    let x00 = lerp(c000, c100, fx);
    let x10 = lerp(c010, c110, fx);
    let x01 = lerp(c001, c101, fx);
    let x11 = lerp(c011, c111, fx);
    lerp(lerp(x00, x10, fy), lerp(x01, x11, fy), fz)
}

pub fn fbm2(seed: u32, x: f32, z: f32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut px = x;
    let mut pz = z;
    for o in 0..octaves {
        sum += value_noise2(seed.wrapping_add(o * 1013), px, pz) * amp;
        norm += amp;
        amp *= 0.5;
        px = px * 2.02 + 13.7;
        pz = pz * 2.02 - 7.1;
    }
    sum / norm.max(1e-6)
}

pub fn fbm3(seed: u32, x: f32, y: f32, z: f32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut px = x;
    let mut py = y;
    let mut pz = z;
    for o in 0..octaves {
        sum += value_noise3(seed.wrapping_add(o * 1013), px, py, pz) * amp;
        norm += amp;
        amp *= 0.5;
        px = px * 2.03 + 17.3;
        py = py * 2.03 - 9.1;
        pz = pz * 2.03 + 3.7;
    }
    sum / norm.max(1e-6)
}

#[inline]
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// -------------------------------------------------------------------------
// Parameters
// -------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct WorldParams {
    pub seed: u32,
    pub sea_level: f32,
    pub amplitude: f32,
    pub caves: f32,
    pub overhang: f32,
    /// Temporary development mode: a perfectly flat grass plane, no caves,
    /// hills, trees or water.
    pub flat: bool,
}

impl Default for WorldParams {
    fn default() -> Self {
        Self {
            seed: 20260214,
            sea_level: 30.0,
            amplitude: 1.0,
            caves: 1.0,
            overhang: 3.6,
            flat: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Biome {
    Ocean,
    Beach,
    Plains,
    Forest,
    Desert,
    Snow,
    Mountain,
}
// -------------------------------------------------------------------------
// World
// -------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub point: Vec3,
    pub normal: Vec3,
    pub substance: Substance,
    pub distance: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BuildBox {
    pub center: Vec3,
    pub half: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct TreeData {
    pub x: f32,
    pub z: f32,
    pub ground: f32,
    pub height: f32,
    pub radius: f32,
    pub seed: u32,
}

pub struct World {
    pub params: WorldParams,
    pub density: Vec<f32>,
    pub substances: Vec<u8>,
    pub heights: Vec<f32>,
    /// Collision boxes for player-built walls/floors.
    pub build_boxes: Vec<BuildBox>,
    /// Per-column flag: does this column hold open water at sea level?
    /// Starts with the natural ocean/lakes and grows when a dig connects
    /// a new cavity to the water. Dry holes therefore stay dry.
    pub water_mask: Vec<bool>,
    /// Water columns used by the renderer. It is `water_mask` plus a small
    /// skirt under the beaches (except in edited columns) so the water edge is
    /// hidden by the terrain instead of showing a jagged 1 m border.
    pub water_render: Vec<bool>,
    /// Columns touched by the brush. Their skirt is removed so a dry hole
    /// near the coast never shows phantom water.
    pub edited_mask: Vec<bool>,
    /// Mesh-tree descriptors placed on the terrain.
    pub trees: Vec<TreeData>,
    /// Columns occupied by generated ruins (used to avoid placing trees there).
    pub ruin_mask: Vec<bool>,
    /// Deterministic biome per column, cached to keep meshing cheap.
    pub biomes: Vec<Biome>,
}

impl World {
    pub fn new(params: WorldParams) -> Self {
        let mut world = Self {
            params,
            density: vec![0.0; DIM_X * DIM_Y * DIM_Z],
            substances: vec![Substance::Air.id(); WORLD_X * WORLD_Y * WORLD_Z],
            heights: vec![0.0; WORLD_X * WORLD_Z],
            build_boxes: Vec::new(),
            water_mask: vec![false; WORLD_X * WORLD_Z],
            water_render: vec![false; WORLD_X * WORLD_Z],
            edited_mask: vec![false; WORLD_X * WORLD_Z],
            trees: Vec::new(),
            ruin_mask: vec![false; WORLD_X * WORLD_Z],
            biomes: Vec::new(),
        };
        world.generate();
        world.rebuild_water_render();
        world
    }

    #[inline]
    pub fn didx(x: usize, y: usize, z: usize) -> usize {
        (y * DIM_X + x) * DIM_Z + z
    }

    #[inline]
    pub fn cidx(x: usize, y: usize, z: usize) -> usize {
        (y * WORLD_X + x) * WORLD_Z + z
    }

    #[inline]
    fn height_index(x: usize, z: usize) -> usize {
        x.clamp(0, WORLD_X - 1) * WORLD_Z + z.clamp(0, WORLD_Z - 1)
    }

    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        self.heights[Self::height_index(x as usize, z as usize)]
    }

    /// Biome classification from height, temperature and moisture. The result
    /// is deterministic and is not saved: regenerating the world reproduces it.
    pub fn biome_at(&self, x: f32, z: f32) -> Biome {
        let idx = Self::height_index(x as usize, z as usize);
        if let Some(b) = self.biomes.get(idx) {
            return *b;
        }
        Self::classify_biome(
            self.params.seed,
            self.params.sea_level,
            self.heights[idx],
            x,
            z,
        )
    }

    fn classify_biome(seed: u32, sea: f32, h: f32, x: f32, z: f32) -> Biome {
        if h < sea + 0.8 {
            return Biome::Ocean;
        }
        if h < sea + 2.2 {
            return Biome::Beach;
        }
        let temp =
            fbm2(seed ^ 0x2c1b_3d4e, x * 0.0035, z * 0.0035, 4)
                - ((h - sea) / 55.0).max(0.0) * 0.30;
        let wet = fbm2(seed ^ 0x77a1_9c2d, x * 0.0042, z * 0.0042, 3);
        if h > sea + 20.0 {
            Biome::Snow
        } else if temp > 0.62 && wet < 0.43 {
            Biome::Desert
        } else if h > sea + 16.0 {
            Biome::Mountain
        } else if wet > 0.56 {
            Biome::Forest
        } else {
            Biome::Plains
        }
    }

    // ---------------------------------------------------------------------
    // Generation
    // ---------------------------------------------------------------------

    fn terrain_height(seed: u32, x: f32, z: f32, sea: f32, amplitude: f32) -> f32 {
        let cont = (fbm2(seed ^ 0x1a2b_3c4d, x * 0.0045, z * 0.0045, 4) - 0.5) * 2.0;
        let hills = (fbm2(seed ^ 0x51f2_7c99, x * 0.018, z * 0.018, 5) - 0.5) * 2.0;
        let mask = smoothstep(
            0.46,
            0.78,
            fbm2(seed ^ 0x7bb1_2f31, x * 0.0042 + 40.0, z * 0.0042 - 17.0, 3),
        );
        let ridge_n = fbm2(seed ^ 0x2fdd_8831, x * 0.0085 - 91.0, z * 0.0085 + 53.0, 4);
        let ridge = (1.0 - (ridge_n * 2.0 - 1.0).abs()).powf(2.1);
        let micro = (fbm2(seed ^ 0x6a09_e667, x * 0.09, z * 0.09, 3) - 0.5) * 2.0 * 1.5;
        let h = sea - 3.0
            + cont * 16.0 * amplitude
            + hills * 5.5 * amplitude
            + ridge * 26.0 * mask * amplitude
            + micro * amplitude;
        h.clamp(2.0, WORLD_Y as f32 - 6.0)
    }

    fn generate_flat(&mut self) {
        let sea = self.params.sea_level;
        let ground = (sea + 3.0).min(WORLD_Y as f32 - 4.0);
        for x in 0..WORLD_X {
            for z in 0..WORLD_Z {
                self.heights[x * WORLD_Z + z] = ground;
            }
        }
        self.biomes = vec![Biome::Plains; WORLD_X * WORLD_Z];
        for y in 0..DIM_Y {
            let yf = y as f32;
            for x in 0..DIM_X {
                for z in 0..DIM_Z {
                    let idx = Self::didx(x, y, z);
                    self.density[idx] = if y == 0 { 2.0 } else { ground - yf };
                }
            }
        }
        for x in 0..WORLD_X {
            for z in 0..WORLD_Z {
                for y in 0..WORLD_Y {
                    let yc = y as f32 + 0.5;
                    if yc >= ground {
                        break;
                    }
                    let sub = if yc >= ground - 1.0 {
                        Substance::Grass
                    } else if yc >= ground - 4.0 {
                        Substance::Dirt
                    } else {
                        Substance::Stone
                    };
                    self.substances[Self::cidx(x, y, z)] = sub.id();
                }
            }
        }
        self.water_mask.fill(false);
        self.water_render.fill(false);
        self.generate_trees(true);
    }

    fn generate(&mut self) {
        if self.params.flat {
            self.generate_flat();
            return;
        }
        let seed = self.params.seed;
        let sea = self.params.sea_level;
        let amp = self.params.amplitude;
        let overhang_amp = self.params.overhang;
        let caves = self.params.caves;

        self.ruin_mask.fill(false);
        for x in 0..WORLD_X {
            for z in 0..WORLD_Z {
                let idx = x * WORLD_Z + z;
                let xf = x as f32 + 0.5;
                let zf = z as f32 + 0.5;
                let mut h = Self::terrain_height(seed, xf, zf, sea, amp);

                // Rivers: narrow channels along contour lines of a low
                // frequency, domain-warped noise. Carving the bed below the
                // sea level lets the existing sea water fill the channel.
                let warp =
                    (fbm2(seed ^ 0x4d3a_1f27, xf * 0.006, zf * 0.006, 2) - 0.5) * 18.0;
                let rn = fbm2(
                    seed ^ 0x6ab7_3c91,
                    (xf + warp) * 0.010,
                    (zf - warp) * 0.010,
                    3,
                );
                let r = (rn - 0.5).abs();
                let channel = 1.0 - smoothstep(0.0, 0.045, r);
                if channel > 0.0 && h < sea + 14.0 {
                    let target = sea - 1.35;
                    h -= channel * (h - target).max(0.0) * 0.88;
                }
                self.heights[idx] = h;
            }
        }

        // Cache the biome for every column. Meshing reads this per vertex, so
        // recomputing the noise there would be needlessly expensive.
        self.biomes = Vec::with_capacity(WORLD_X * WORLD_Z);
        for x in 0..WORLD_X {
            for z in 0..WORLD_Z {
                let idx = x * WORLD_Z + z;
                self.biomes.push(Self::classify_biome(
                    seed,
                    sea,
                    self.heights[idx],
                    x as f32 + 0.5,
                    z as f32 + 0.5,
                ));
            }
        }

        // Density lattice -------------------------------------------------
        for y in 0..DIM_Y {
            let yf = y as f32;
            for x in 0..DIM_X {
                for z in 0..DIM_Z {
                    let h = self.height_at(x as f32, z as f32);
                    let depth = h - yf;
                    let idx = Self::didx(x, y, z);

                    if y == 0 {
                        self.density[idx] = 2.0;
                        continue;
                    }
                    if depth < -24.0 {
                        self.density[idx] = -1.0;
                        continue;
                    }

                    // Large organic folds / overhangs near the surface.
                    let fold = (fbm3(
                        seed ^ 0xa511_e9b3,
                        x as f32 * 0.031,
                        yf * 0.024,
                        z as f32 * 0.031,
                        3,
                    ) - 0.5)
                        * 2.0;
                    let fold_weight = 1.0 - smoothstep(0.0, 26.0, depth.max(0.0));
                    let mut d = depth + fold * overhang_amp * fold_weight;

                    // Caves: intersection of two noise "worms" plus caverns.
                    if depth > 2.0 && caves > 0.001 {
                        let a = (fbm3(
                            seed ^ 0x3c6e_f372,
                            x as f32 * 0.044,
                            yf * 0.058,
                            z as f32 * 0.044,
                            3,
                        ) - 0.5)
                            .abs();
                        let b = (fbm3(
                            seed ^ 0x94d0_4f37,
                            x as f32 * 0.052 + 31.0,
                            yf * 0.052,
                            z as f32 * 0.052 - 11.0,
                            3,
                        ) - 0.5)
                            .abs();
                        let tunnel = (1.0 - smoothstep(0.0, 0.070, a))
                            * (1.0 - smoothstep(0.0, 0.105, b));
                        let cavern = smoothstep(
                            0.64,
                            0.80,
                            fbm3(
                                seed ^ 0x0bad_c0de,
                                x as f32 * 0.021,
                                yf * 0.036,
                                z as f32 * 0.021,
                                4,
                            ),
                        );
                        let mask = smoothstep(2.0, 10.0, depth);
                        d -= (tunnel * 8.5 + cavern * 11.0) * caves * mask;
                    }

                    self.density[idx] = d;
                }
            }
        }

        // Per-cell substances --------------------------------------------
        for x in 0..WORLD_X {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(WORLD_X - 1);
            for z in 0..WORLD_Z {
                let zm = z.saturating_sub(1);
                let zp = (z + 1).min(WORLD_Z - 1);
                let h = self.heights[x * WORLD_Z + z];
                let hx0 = self.heights[xm * WORLD_Z + z];
                let hx1 = self.heights[xp * WORLD_Z + z];
                let hz0 = self.heights[x * WORLD_Z + zm];
                let hz1 = self.heights[x * WORLD_Z + zp];
                let slope = ((hx1 - hx0).abs() + (hz1 - hz0).abs()) * 0.5;
                let snowline = sea
                    + 18.0
                    + (fbm2(seed ^ 0x4f1b_bcdd, x as f32 * 0.03, z as f32 * 0.03, 3) - 0.5)
                        * 4.0;

                let biome = self.biome_at(x as f32 + 0.5, z as f32 + 0.5);
                let surface = if h > snowline || biome == Biome::Snow {
                    Substance::Snow
                } else if h < sea + 1.8 {
                    if h < sea - 12.0 {
                        Substance::Clay
                    } else {
                        Substance::Sand
                    }
                } else if biome == Biome::Desert {
                    let patch = fbm2(
                        seed ^ 0x37c1_8be5,
                        x as f32 * 0.055,
                        z as f32 * 0.055,
                        3,
                    );
                    if patch > 0.63 {
                        Substance::Clay
                    } else {
                        Substance::Sand
                    }
                } else if biome == Biome::Mountain {
                    if h > snowline - 4.0 {
                        Substance::Snow
                    } else {
                        Substance::Stone
                    }
                } else if slope > 1.85 {
                    Substance::Stone
                } else {
                    Substance::Grass
                };

                for y in 0..WORLD_Y {
                    let di = Self::didx(x, y, z);
                    if self.density[di] <= 0.0 {
                        continue;
                    }
                    let yc = y as f32 + 0.5;
                    let depth = h - yc;
                    let mut substance = if depth < 1.25 {
                        surface
                    } else if depth < 4.2 {
                        if surface == Substance::Snow {
                            Substance::Stone
                        } else {
                            Substance::Dirt
                        }
                    } else {
                        Substance::Stone
                    };
                    // Ore veins. Only underground stone, so the surface keeps
                    // its biome material; caves and mined walls expose them.
                    if substance == Substance::Stone && depth > 5.0 {
                        let ore = fbm3(
                            seed ^ 0x1f7a_9c33,
                            x as f32 * 0.075,
                            yc * 0.075,
                            z as f32 * 0.075,
                            3,
                        );
                        if ore > 0.80 {
                            substance = Substance::Crystal;
                        } else if ore < 0.09 && yc < sea - 8.0 {
                            substance = Substance::Obsidian;
                        }
                    }
                    self.substances[Self::cidx(x, y, z)] = substance.id();
                }
            }
        }

        self.generate_ruins();
        self.generate_boulders();

        // Natural water: a low column whose density is actually open at sea
        // level. Using the density avoids sandbars that the heightmap alone
        // would classify incorrectly.
        for x in 0..WORLD_X {
            for z in 0..WORLD_Z {
                let idx = x * WORLD_Z + z;
                let h = self.heights[idx];
                let probe = vec3(x as f32 + 0.5, sea - 0.4, z as f32 + 0.5);
                self.water_mask[idx] =
                    h < sea + 0.8 && self.density_at(probe) <= 0.0;
            }
        }

        self.generate_trees(false);
    }

    fn mark_ruin_column(&mut self, x: i32, z: i32, radius: i32) {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let xx = x + dx;
                let zz = z + dz;
                if xx < 0 || zz < 0 || xx >= WORLD_X as i32 || zz >= WORLD_Z as i32 {
                    continue;
                }
                self.ruin_mask[xx as usize * WORLD_Z + zz as usize] = true;
            }
        }
    }

    fn add_ruin_cell(&mut self, x: i32, y: i32, z: i32, sub: Substance) {
        if x < 0
            || z < 0
            || x >= WORLD_X as i32
            || z >= WORLD_Z as i32
            || y < 1
            || y >= WORLD_Y as i32
        {
            return;
        }
        let x = x as usize;
        let z = z as usize;
        let y = y as usize;
        self.density[Self::didx(x, y, z)] = 12.0;
        self.substances[Self::cidx(x, y, z)] = sub.id();
    }

    fn add_ruin_floor(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) {
        for x in x0..=x1 {
            for z in z0..=z1 {
                if x < 0
                    || z < 0
                    || x >= WORLD_X as i32
                    || z >= WORLD_Z as i32
                {
                    continue;
                }
                let h = self.heights[x as usize * WORLD_Z + z as usize];
                let y = h.floor() as i32;
                for yy in (y - 1).max(1)..=y.min(WORLD_Y as i32 - 1) {
                    let di = Self::didx(x as usize, yy as usize, z as usize);
                    if self.density[di] > 0.0 {
                        self.substances[Self::cidx(x as usize, yy as usize, z as usize)] =
                            Substance::Stone.id();
                    }
                }
            }
        }
    }

    fn generate_ruins(&mut self) {
        let seed = self.params.seed;
        let sea = self.params.sea_level;
        let mut rng = Rng::new(seed ^ 0x2f6d_1a4b);
        let cx = WORLD_X as f32 * 0.5;
        let cz = WORLD_Z as f32 * 0.5;
        let mut placed = 0u32;

        for _ in 0..700 {
            if placed >= 4 {
                break;
            }
            let x = 24 + (rng.next_f32() * (WORLD_X as f32 - 48.0)) as i32;
            let z = 24 + (rng.next_f32() * (WORLD_Z as f32 - 48.0)) as i32;
            let h = self.heights[x as usize * WORLD_Z + z as usize];
            if h < sea + 3.5 || h > sea + 32.0 {
                continue;
            }
            let dx = x as f32 - cx;
            let dz = z as f32 - cz;
            if dx * dx + dz * dz < 26.0 * 26.0 {
                continue;
            }
            let slope = (self.height_at((x + 1) as f32, z as f32)
                - self.height_at((x - 1) as f32, z as f32))
                .abs()
                + (self.height_at(x as f32, (z + 1) as f32)
                    - self.height_at(x as f32, (z - 1) as f32))
                    .abs();
            if slope > 2.4 {
                continue;
            }
            if self.ruin_mask[x as usize * WORLD_Z + z as usize] {
                continue;
            }

            let g = h.round() as i32;
            let tower = rng.next_f32() < 0.28;
            if tower {
                let half = 2; // 4x4 footprint
                let x0 = x - half;
                let z0 = z - half;
                let x1 = x + half;
                let z1 = z + half;
                let base_h = 5 + (rng.next_f32() * 3.0) as i32;
                self.add_ruin_floor(x0, z0, x1, z1);
                for wx in x0..=x1 {
                    for wz in z0..=z1 {
                        let edge = wx == x0 || wx == x1 || wz == z0 || wz == z1;
                        if !edge {
                            continue;
                        }
                        // Broken top: each side varies in height.
                        let side_h = base_h - ((rng.next_f32() * 3.0) as i32);
                        for yy in g..=g + side_h {
                            if wz == z1 && (wx == x || wx == x + 1) && yy < g + 2 {
                                continue; // doorway
                            }
                            if rng.next_f32() < 0.10 {
                                continue; // missing stones
                            }
                            self.add_ruin_cell(wx, yy, wz, Substance::Stone);
                        }
                    }
                }
                self.mark_ruin_column(x, z, half + 2);
            } else {
                let half = 3; // 7x7 hut
                let x0 = x - half;
                let z0 = z - half;
                let x1 = x + half;
                let z1 = z + half;
                let wall_h = 2 + (rng.next_f32() * 2.0) as i32;
                self.add_ruin_floor(x0, z0, x1, z1);
                for wx in x0..=x1 {
                    for wz in z0..=z1 {
                        let edge = wx == x0 || wx == x1 || wz == z0 || wz == z1;
                        if !edge {
                            continue;
                        }
                        for yy in g..=g + wall_h {
                            if wz == z1 && (wx == x || wx == x + 1) && yy < g + 2 {
                                continue; // doorway
                            }
                            if yy == g + 1 && rng.next_f32() < 0.16 {
                                continue; // window / broken patch
                            }
                            if rng.next_f32() < 0.08 {
                                continue;
                            }
                            self.add_ruin_cell(wx, yy, wz, Substance::Stone);
                        }
                    }
                }
                // Ruined roof: some wooden/stone slabs with holes.
                for rx in x0 + 1..=x1 - 1 {
                    for rz in z0 + 1..=z1 - 1 {
                        if rng.next_f32() < 0.42 {
                            continue;
                        }
                        let sub = if rng.next_f32() < 0.35 {
                            Substance::Wood
                        } else {
                            Substance::Stone
                        };
                        self.add_ruin_cell(rx, g + wall_h, rz, sub);
                    }
                }
                self.mark_ruin_column(x, z, half + 2);
            }
            placed += 1;
            if std::env::var("AETHERIA_RUINS").is_ok() {
                println!("ruin {} at {} {} h {:.1}", placed, x, z, h);
            }
        }
    }

    fn add_density_sphere(
        &mut self,
        cx: f32,
        cy: f32,
        cz: f32,
        radius: f32,
        sub: Substance,
    ) {
        let r2 = radius * radius;
        let x0 = (cx - radius - 1.0).floor() as i32;
        let x1 = (cx + radius + 1.0).ceil() as i32;
        let y0 = (cy - radius - 1.0).floor() as i32;
        let y1 = (cy + radius + 1.0).ceil() as i32;
        let z0 = (cz - radius - 1.0).floor() as i32;
        let z1 = (cz + radius + 1.0).ceil() as i32;
        for y in y0..=y1 {
            if y < 1 || y >= WORLD_Y as i32 {
                continue;
            }
            for x in x0..=x1 {
                if x < 0 || x >= WORLD_X as i32 {
                    continue;
                }
                for z in z0..=z1 {
                    if z < 0 || z >= WORLD_Z as i32 {
                        continue;
                    }
                    let dx = x as f32 + 0.5 - cx;
                    let dy = y as f32 + 0.5 - cy;
                    let dz = z as f32 + 0.5 - cz;
                    if dx * dx + dy * dy + dz * dz <= r2 {
                        self.density[Self::didx(x as usize, y as usize, z as usize)] = 10.0;
                        self.substances[Self::cidx(x as usize, y as usize, z as usize)] =
                            sub.id();
                    }
                }
            }
        }
    }

    fn generate_boulders(&mut self) {
        let seed = self.params.seed;
        let sea = self.params.sea_level;
        let mut rng = Rng::new(seed ^ 0x5b1c_9e77);
        let mut placed = 0u32;
        for _ in 0..500 {
            if placed >= 55 {
                break;
            }
            let x = 6 + (rng.next_f32() * (WORLD_X as f32 - 12.0)) as i32;
            let z = 6 + (rng.next_f32() * (WORLD_Z as f32 - 12.0)) as i32;
            let h = self.heights[x as usize * WORLD_Z + z as usize];
            if h < sea + 2.2 || h > sea + 38.0 {
                continue;
            }
            if self.ruin_mask[x as usize * WORLD_Z + z as usize] {
                continue;
            }
            let slope = (self.height_at((x + 1) as f32, z as f32)
                - self.height_at((x - 1) as f32, z as f32))
                .abs()
                + (self.height_at(x as f32, (z + 1) as f32)
                    - self.height_at(x as f32, (z - 1) as f32))
                    .abs();
            if slope > 2.2 {
                continue;
            }
            let crystal = rng.next_f32() < 0.10;
            let radius = if crystal {
                0.65 + rng.next_f32() * 0.45
            } else {
                0.55 + rng.next_f32() * 0.95
            };
            let sub = if crystal {
                Substance::Crystal
            } else {
                Substance::Stone
            };
            self.add_density_sphere(
                x as f32 + 0.5,
                h + 0.15,
                z as f32 + 0.5,
                radius,
                sub,
            );
            self.mark_ruin_column(x, z, (radius.ceil() as i32) + 1);
            placed += 1;
            if std::env::var("AETHERIA_RUINS").is_ok() {
                println!("boulder {} at {} {} h {:.1}", placed, x, z, h);
            }
        }
    }

    fn generate_trees(&mut self, flat: bool) {
        let seed = self.params.seed;
        let sea = self.params.sea_level;
        let cx = WORLD_X as f32 * 0.5;
        let cz = WORLD_Z as f32 * 0.5;
        let mut rng = Rng::new(seed ^ 0x9e37_79b9);

        if flat {
            let ground = (sea + 3.0).min(WORLD_Y as f32 - 4.0);
            let heroes = [
                (10.5f32, -7.5f32),
                (14.0, 6.0),
                (-11.0, 10.0),
                (-13.0, -5.0),
                (18.0, -11.0),
                (5.0, 17.0),
                (-18.0, 14.0),
                (21.0, 15.0),
            ];
            for (dx, dz) in heroes {
                let height = 6.5 + rng.next_f32() * 2.8;
                let radius = 0.26 + rng.next_f32() * 0.13;
                self.trees.push(TreeData {
                    x: cx + dx,
                    z: cz + dz,
                    ground,
                    height,
                    radius,
                    seed: rng.next_u32(),
                });
            }
            for _ in 0..18 {
                let a = rng.next_f32() * std::f32::consts::TAU;
                let r = 13.0 + rng.next_f32() * 55.0;
                let x = cx + a.cos() * r;
                let z = cz + a.sin() * r;
                if x < 4.0 || z < 4.0 || x > WORLD_X as f32 - 4.0 || z > WORLD_Z as f32 - 4.0 {
                    continue;
                }
                let height = 5.5 + rng.next_f32() * 4.5;
                let radius = 0.20 + rng.next_f32() * 0.17;
                self.trees.push(TreeData {
                    x,
                    z,
                    ground,
                    height,
                    radius,
                    seed: rng.next_u32(),
                });
            }
            return;
        }

        let attempts = ((WORLD_X * WORLD_Z) as f32 / 220.0) as u32;
        for _ in 0..attempts {
            if self.trees.len() >= 110 {
                break;
            }
            let x = 7 + (rng.next_f32() * (WORLD_X as f32 - 14.0)) as usize;
            let z = 7 + (rng.next_f32() * (WORLD_Z as f32 - 14.0)) as usize;
            let dx = x as f32 - cx;
            let dz = z as f32 - cz;
            if dx * dx + dz * dz < 10.0 * 10.0 {
                continue;
            }
            if self.ruin_mask[x * WORLD_Z + z] {
                continue;
            }
            let h = self.heights[x * WORLD_Z + z];
            if h < sea + 2.5 || h > sea + 34.0 {
                continue;
            }
            let biome = self.biome_at(x as f32 + 0.5, z as f32 + 0.5);
            let base = match biome {
                Biome::Forest => 0.82,
                Biome::Plains => 0.34,
                Biome::Snow => 0.16,
                Biome::Mountain => 0.09,
                _ => 0.0,
            };
            if base <= 0.0 {
                continue;
            }
            let forest = fbm2(seed ^ 0x51ed_270b, x as f32 * 0.012, z as f32 * 0.012, 3);
            let chance = base + (forest - 0.5).max(0.0) * 0.22;
            if rng.next_f32() > chance {
                continue;
            }
            let hx = (self.heights[(x + 1) * WORLD_Z + z]
                - self.heights[(x - 1) * WORLD_Z + z])
                .abs();
            let hz = (self.heights[x * WORLD_Z + z + 1]
                - self.heights[x * WORLD_Z + z - 1])
                .abs();
            if hx + hz > 2.4 {
                continue;
            }
            let height = 4.5 + rng.next_f32() * 4.0;
            let radius = 0.18 + rng.next_f32() * 0.14;
            self.trees.push(TreeData {
                x: x as f32 + 0.5,
                z: z as f32 + 0.5,
                ground: h,
                height,
                radius,
                seed: rng.next_u32(),
            });
        }
    }

    // ---------------------------------------------------------------------
    // Sampling
    // ---------------------------------------------------------------------

    pub fn grid_density(&self, x: i32, y: i32, z: i32) -> f32 {
        let x = x.clamp(0, DIM_X as i32 - 1) as usize;
        let y = y.clamp(0, DIM_Y as i32 - 1) as usize;
        let z = z.clamp(0, DIM_Z as i32 - 1) as usize;
        self.density[Self::didx(x, y, z)]
    }

    pub fn density_at(&self, p: Vec3) -> f32 {
        if p.y < 0.0 {
            return 1.0;
        }
        if p.y > WORLD_Y as f32 || p.x < 0.0 || p.x > WORLD_X as f32 || p.z < 0.0
            || p.z > WORLD_Z as f32
        {
            return -1.0;
        }

        let x = p.x.clamp(0.0, (WORLD_X - 1) as f32);
        let y = p.y.clamp(0.0, (WORLD_Y - 1) as f32);
        let z = p.z.clamp(0.0, (WORLD_Z - 1) as f32);
        let xi = x.floor() as usize;
        let yi = y.floor() as usize;
        let zi = z.floor() as usize;
        let x1 = (xi + 1).min(WORLD_X);
        let y1 = (yi + 1).min(WORLD_Y);
        let z1 = (zi + 1).min(WORLD_Z);
        let fx = x - xi as f32;
        let fy = y - yi as f32;
        let fz = z - zi as f32;

        let c000 = self.density[Self::didx(xi, yi, zi)];
        let c100 = self.density[Self::didx(x1, yi, zi)];
        let c010 = self.density[Self::didx(xi, y1, zi)];
        let c110 = self.density[Self::didx(x1, y1, zi)];
        let c001 = self.density[Self::didx(xi, yi, z1)];
        let c101 = self.density[Self::didx(x1, yi, z1)];
        let c011 = self.density[Self::didx(xi, y1, z1)];
        let c111 = self.density[Self::didx(x1, y1, z1)];

        let x00 = lerp(c000, c100, fx);
        let x10 = lerp(c010, c110, fx);
        let x01 = lerp(c001, c101, fx);
        let x11 = lerp(c011, c111, fx);
        lerp(lerp(x00, x10, fy), lerp(x01, x11, fy), fz)
    }

    pub fn gradient_at(&self, p: Vec3) -> Vec3 {
        let e = 0.32;
        vec3(
            self.density_at(p + vec3(e, 0.0, 0.0))
                - self.density_at(p - vec3(e, 0.0, 0.0)),
            self.density_at(p + vec3(0.0, e, 0.0))
                - self.density_at(p - vec3(0.0, e, 0.0)),
            self.density_at(p + vec3(0.0, 0.0, e))
                - self.density_at(p - vec3(0.0, 0.0, e)),
        ) / (2.0 * e)
    }

    pub fn substance_at(&self, p: Vec3) -> Substance {
        if p.x < 0.0 || p.y < 0.0 || p.z < 0.0 {
            return Substance::Air;
        }
        let x = (p.x.floor() as usize).min(WORLD_X - 1);
        let y = (p.y.floor() as usize).min(WORLD_Y - 1);
        let z = (p.z.floor() as usize).min(WORLD_Z - 1);
        Substance::from_id(self.substances[Self::cidx(x, y, z)])
    }

    pub fn find_spawn(&self) -> Vec3 {
        let cx = WORLD_X / 2;
        let cz = WORLD_Z / 2;
        let sea = self.params.sea_level;

        for radius in 0..110 {
            let steps = (radius * 8).max(8);
            for i in 0..steps {
                let a = i as f32 / steps as f32 * std::f32::consts::TAU;
                let x = (cx as f32 + a.cos() * radius as f32) as i32;
                let z = (cz as f32 + a.sin() * radius as f32) as i32;
                if x < 6 || z < 6 || x >= WORLD_X as i32 - 6 || z >= WORLD_Z as i32 - 6 {
                    continue;
                }
                let h = self.heights[x as usize * WORLD_Z + z as usize];
                if h > sea + 2.0 && h < sea + 24.0 {
                    let y = (h + 2.4).min(WORLD_Y as f32 - 3.0);
                    return vec3(x as f32 + 0.5, y, z as f32 + 0.5);
                }
            }
        }
        vec3(WORLD_X as f32 * 0.5, sea + 8.0, WORLD_Z as f32 * 0.5)
    }

    pub fn surface_height(&self, x: f32, z: f32) -> f32 {
        self.height_at(x, z)
    }

    // ---------------------------------------------------------------------
    // Raycasting and editing
    // ---------------------------------------------------------------------

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<RayHit> {
        let dir = dir.normalize_or_zero();
        if dir.length_squared() < 0.5 {
            return None;
        }
        let step = 0.055;
        let mut t = 0.0;
        let mut prev = origin;
        while t < max_dist {
            t += step;
            let p = origin + dir * t;
            let d = self.density_at(p);
            if d > 0.0 {
                let mut a = prev;
                let mut b = p;
                for _ in 0..7 {
                    let m = (a + b) * 0.5;
                    if self.density_at(m) > 0.0 {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                let point = b;
                let normal = (-self.gradient_at(point)).normalize_or_zero();
                let normal = if normal.length_squared() < 0.1 {
                    vec3(0.0, 1.0, 0.0)
                } else {
                    normal
                };
                let substance = self.substance_at(point - normal * 0.35);
                return Some(RayHit {
                    point,
                    normal,
                    substance,
                    distance: t,
                });
            }
            prev = p;
        }
        None
    }

    /// Modify a spherical region. Returns the world-space AABB touched.
    pub fn edit_sphere(
        &mut self,
        center: Vec3,
        radius: f32,
        place: bool,
        substance: Substance,
    ) -> (Vec3, Vec3) {
        let radius = radius.max(0.35);
        let min = center - Vec3::splat(radius + 1.0);
        let max = center + Vec3::splat(radius + 1.0);

        let ix0 = (center.x - radius).floor() as i32;
        let ix1 = (center.x + radius).ceil() as i32;
        let iy0 = (center.y - radius).floor() as i32;
        let iy1 = (center.y + radius).ceil() as i32;
        let iz0 = (center.z - radius).floor() as i32;
        let iz1 = (center.z + radius).ceil() as i32;

        for iy in iy0.max(0)..=iy1.min(DIM_Y as i32 - 1) {
            for ix in ix0.max(0)..=ix1.min(DIM_X as i32 - 1) {
                for iz in iz0.max(0)..=iz1.min(DIM_Z as i32 - 1) {
                    let p = vec3(ix as f32, iy as f32, iz as f32);
                    let dist = p.distance(center);
                    if dist > radius {
                        continue;
                    }
                    let fall = (radius - dist) / radius;
                    let idx = Self::didx(ix as usize, iy as usize, iz as usize);
                    if place {
                        let target = fall * 2.4 + 0.03;
                        self.density[idx] = self.density[idx].max(target);
                    } else {
                        let target = -(fall * 2.4 + 0.03);
                        self.density[idx] = self.density[idx].min(target);
                    }
                }
            }
        }

        if place {
            let cx0 = (center.x - radius).floor() as i32;
            let cx1 = (center.x + radius).ceil() as i32;
            let cy0 = (center.y - radius).floor() as i32;
            let cy1 = (center.y + radius).ceil() as i32;
            let cz0 = (center.z - radius).floor() as i32;
            let cz1 = (center.z + radius).ceil() as i32;
            for y in cy0.max(0)..=cy1.min(WORLD_Y as i32 - 1) {
                for x in cx0.max(0)..=cx1.min(WORLD_X as i32 - 1) {
                    for z in cz0.max(0)..=cz1.min(WORLD_Z as i32 - 1) {
                        let p = vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
                        if p.distance(center) <= radius + 0.25 {
                            self.substances[Self::cidx(x as usize, y as usize, z as usize)] =
                                substance.id();
                        }
                    }
                }
            }
        }

        (min, max)
    }

    pub fn dominant_substance(&self, center: Vec3, radius: f32) -> Substance {
        let mut counts = [0u32; 11];
        let x0 = (center.x - radius).floor() as i32;
        let x1 = (center.x + radius).ceil() as i32;
        let y0 = (center.y - radius).floor() as i32;
        let y1 = (center.y + radius).ceil() as i32;
        let z0 = (center.z - radius).floor() as i32;
        let z1 = (center.z + radius).ceil() as i32;
        for y in y0.max(0)..=y1.min(WORLD_Y as i32 - 1) {
            for x in x0.max(0)..=x1.min(WORLD_X as i32 - 1) {
                for z in z0.max(0)..=z1.min(WORLD_Z as i32 - 1) {
                    let p = vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
                    if p.distance(center) > radius {
                        continue;
                    }
                    let id = self.substances[Self::cidx(x as usize, y as usize, z as usize)];
                    if id != 0 {
                        counts[id as usize] += 1;
                    }
                }
            }
        }
        let mut best = 0usize;
        for i in 1..counts.len() {
            if counts[i] > counts[best] {
                best = i;
            }
        }
        Substance::from_id(best as u8)
    }

    pub fn is_solid_at(&self, p: Vec3) -> bool {
        self.density_at(p) > 0.0
    }

    /// Recompute the water skirt used by the renderer: the real water plus a
    /// few metres under untouched beaches (the terrain hides it), but never
    /// under columns the player has edited.
    pub fn rebuild_water_render(&mut self) {
        self.water_render.copy_from_slice(&self.water_mask);
        let mut wet: Vec<(i32, i32)> = Vec::new();
        for x in 0..WORLD_X {
            for z in 0..WORLD_Z {
                if self.water_mask[x * WORLD_Z + z] {
                    wet.push((x as i32, z as i32));
                }
            }
        }
        const R: i32 = 4;
        for (x, z) in wet {
            for dz in -R..=R {
                for dx in -R..=R {
                    if dx * dx + dz * dz > R * R {
                        continue;
                    }
                    let nx = x + dx;
                    let nz = z + dz;
                    if nx < 0 || nz < 0 || nx >= WORLD_X as i32 || nz >= WORLD_Z as i32 {
                        continue;
                    }
                    let idx = nx as usize * WORLD_Z + nz as usize;
                    if !self.edited_mask[idx] {
                        self.water_render[idx] = true;
                    }
                }
            }
        }
    }

    /// Flag the columns touched by an edit and refresh the water skirt.
    /// Returns true when the rendered water shape changed.
    pub fn mark_edited(&mut self, min: Vec3, max: Vec3) -> bool {
        let x0 = (min.x.floor() as i32 - 1).max(0);
        let x1 = (max.x.ceil() as i32 + 1).min(WORLD_X as i32 - 1);
        let z0 = (min.z.floor() as i32 - 1).max(0);
        let z1 = (max.z.ceil() as i32 + 1).min(WORLD_Z as i32 - 1);
        let mut any = false;
        for x in x0..=x1 {
            for z in z0..=z1 {
                let idx = x as usize * WORLD_Z + z as usize;
                if !self.edited_mask[idx] {
                    self.edited_mask[idx] = true;
                    any = true;
                }
            }
        }
        if any {
            let before = self.water_render.clone();
            self.rebuild_water_render();
            before != self.water_render
        } else {
            false
        }
    }

    /// True when this map column is covered by open water at sea level.
    #[inline]
    pub fn is_wet_column(&self, x: f32, z: f32) -> bool {
        let xi = x.floor() as i32;
        let zi = z.floor() as i32;
        if xi < 0 || zi < 0 || xi >= WORLD_X as i32 || zi >= WORLD_Z as i32 {
            return false;
        }
        self.water_mask[xi as usize * WORLD_Z + zi as usize]
    }

    /// After a dig, look locally for a path through air that reaches an
    /// already-flooded column. Only then is the new cavity filled, so dry
    /// holes far from water never spawn phantom water.
    pub fn flood_after_edit(&mut self, center: Vec3, radius: f32, sea: f32) -> FloodInfo {
        let reach = radius + 7.0;
        let x0 = (center.x - reach).floor().max(1.0) as i32;
        let x1 = (center.x + reach).ceil().min((WORLD_X - 1) as f32) as i32;
        let z0 = (center.z - reach).floor().max(1.0) as i32;
        let z1 = (center.z + reach).ceil().min((WORLD_Z - 1) as f32) as i32;
        let y1 = (sea.floor() as i32).min(WORLD_Y as i32 - 2);
        let y0 = (center.y - radius - 2.0).floor().max(1.0) as i32;
        if x1 < x0 || z1 < z0 || y1 < y0 {
            return FloodInfo::default();
        }

        let w = (x1 - x0 + 1) as usize;
        let h = (y1 - y0 + 1) as usize;
        let d = (z1 - z0 + 1) as usize;
        let mut visited = vec![false; w * h * d];
        let mut queue: VecDeque<(i32, i32, i32)> = VecDeque::new();
        let seed_r2 = (radius + 0.55) * (radius + 0.55);

        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    let p = vec3(x as f32, y as f32, z as f32);
                    if (p - center).length_squared() > seed_r2 {
                        continue;
                    }
                    if self.density_at(p) > 0.0 {
                        continue;
                    }
                    let vi = ((y - y0) as usize * w + (x - x0) as usize) * d
                        + (z - z0) as usize;
                    if !visited[vi] {
                        visited[vi] = true;
                        queue.push_back((x, y, z));
                    }
                }
            }
        }
        if queue.is_empty() {
            return FloodInfo::default();
        }

        let mut visited_cols: Vec<(i32, i32)> = Vec::new();
        let mut connected = false;
        let mut budget = 15_000usize;
        while let Some((x, y, z)) = queue.pop_front() {
            budget = budget.saturating_sub(1);
            if budget == 0 {
                break;
            }
            visited_cols.push((x, z));
            if self.water_mask[x as usize * WORLD_Z + z as usize] {
                connected = true;
                break;
            }
            for (nx, ny, nz) in [
                (x + 1, y, z),
                (x - 1, y, z),
                (x, y + 1, z),
                (x, y - 1, z),
                (x, y, z + 1),
                (x, y, z - 1),
            ] {
                if nx < x0 || nx > x1 || ny < y0 || ny > y1 || nz < z0 || nz > z1 {
                    continue;
                }
                let vi = ((ny - y0) as usize * w + (nx - x0) as usize) * d
                    + (nz - z0) as usize;
                if visited[vi] {
                    continue;
                }
                if self.density_at(vec3(nx as f32, ny as f32, nz as f32)) > 0.0 {
                    continue;
                }
                visited[vi] = true;
                queue.push_back((nx, ny, nz));
            }
        }

        let mut changed = false;
        if connected {
            for (x, z) in visited_cols {
                if x < 0 || z < 0 || x >= WORLD_X as i32 || z >= WORLD_Z as i32 {
                    continue;
                }
                let idx = x as usize * WORLD_Z + z as usize;
                if !self.water_mask[idx] {
                    self.water_mask[idx] = true;
                    changed = true;
                }
            }
        }
        FloodInfo { connected, changed }
    }

    /// True when `p` is below sea level and has open air all the way up to
    /// the water surface in a column that actually holds water. Dry holes
    /// and sealed caves are therefore not "underwater".
    pub fn is_submerged(&self, p: Vec3, sea_level: f32) -> bool {
        if p.y >= sea_level {
            return false;
        }
        if !self.is_wet_column(p.x, p.z) {
            return false;
        }
        let mut y = p.y.max(1.0);
        let step = 0.65;
        while y < sea_level {
            if self.density_at(vec3(p.x, y, p.z)) > 0.0 {
                return false;
            }
            y += step;
        }
        true
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FloodInfo {
    pub connected: bool,
    pub changed: bool,
}

// -------------------------------------------------------------------------
// Tiny deterministic RNG
// -------------------------------------------------------------------------

struct Rng {
    state: u32,
}

impl Rng {
    fn new(seed: u32) -> Self {
        Self {
            state: seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453),
        }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        hash_u32(x ^ 0x9e37_79b9)
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) * (1.0 / (u32::MAX as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_world_is_flat() {
        let params = WorldParams {
            flat: true,
            ..WorldParams::default()
        };
        let world = World::new(params);
        let sea = world.params.sea_level;
        let ground = (sea + 3.0).min(WORLD_Y as f32 - 4.0);
        for &h in &world.heights {
            assert!((h - ground).abs() < 1e-4, "flat world height mismatch");
        }
        assert!(!world.water_mask.iter().any(|&w| w));
    }

    #[test]
    fn dry_hole_stays_dry() {
        let mut world = World::new(WorldParams::default());
        let sea = world.params.sea_level;
        let mut dry = None;
        'find: for x in 20..WORLD_X - 20 {
            for z in 20..WORLD_Z - 20 {
                if world.heights[x * WORLD_Z + z] < sea + 6.0 {
                    continue;
                }
                let mut near_water = false;
                for dz in -10i32..=10 {
                    for dx in -10i32..=10 {
                        let nx = (x as i32 + dx) as usize;
                        let nz = (z as i32 + dz) as usize;
                        if world.water_mask[nx * WORLD_Z + nz] {
                            near_water = true;
                        }
                    }
                }
                if !near_water {
                    dry = Some((x, z));
                    break 'find;
                }
            }
        }
        let (x, z) = dry.expect("no dry spot found");
        let h = world.heights[x * WORLD_Z + z];
        let center = vec3(x as f32 + 0.5, h - 3.0, z as f32 + 0.5);
        world.edit_sphere(center, 2.0, false, Substance::Dirt);
        let flood = world.flood_after_edit(center, 2.0, sea);
        assert!(!flood.connected, "a dry hole must not reach water");
        assert!(!flood.changed, "a dry hole must not create water");

        // A deep shaft that goes below sea level must also stay dry when it
        // is not connected to the ocean.
        let deep_center = vec3(x as f32 + 0.5, sea - 3.0, z as f32 + 0.5);
        world.edit_sphere(deep_center, 2.5, false, Substance::Stone);
        let deep = world.flood_after_edit(deep_center, 2.5, sea);
        assert!(!deep.connected, "a dry shaft below sea must stay dry");
        assert!(!deep.changed);
    }

    #[test]
    fn coastal_breach_floods_the_hole() {
        let mut world = World::new(WorldParams::default());
        let sea = world.params.sea_level;
        let mut spot = None;
        'find: for x in 24..WORLD_X - 24 {
            for z in 24..WORLD_Z - 24 {
                if world.heights[x * WORLD_Z + z] < sea + 1.5 {
                    continue;
                }
                let mut wet_neighbour = false;
                for dz in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = (x as i32 + dx) as usize;
                        let nz = (z as i32 + dz) as usize;
                        if world.water_mask[nx * WORLD_Z + nz] {
                            wet_neighbour = true;
                        }
                    }
                }
                if wet_neighbour {
                    spot = Some((x, z));
                    break 'find;
                }
            }
        }
        let (x, z) = spot.expect("no coastal dry column found");
        let center = vec3(x as f32 + 0.5, sea - 1.0, z as f32 + 0.5);
        world.edit_sphere(center, 4.0, false, Substance::Dirt);
        let flood = world.flood_after_edit(center, 4.0, sea);
        assert!(flood.connected, "a breach next to the sea must connect");
        assert!(flood.changed, "the breached column must become wet");
    }

    #[test]
    fn edit_inside_water_connects() {
        let mut world = World::new(WorldParams::default());
        let sea = world.params.sea_level;
        let mut wet = None;
        'find: for x in 20..WORLD_X - 20 {
            for z in 20..WORLD_Z - 20 {
                if world.water_mask[x * WORLD_Z + z]
                    && world.heights[x * WORLD_Z + z] < sea - 5.0
                {
                    wet = Some((x, z));
                    break 'find;
                }
            }
        }
        let (x, z) = wet.expect("no deep water found");
        let center = vec3(x as f32 + 0.5, sea - 1.5, z as f32 + 0.5);
        world.edit_sphere(center, 1.5, false, Substance::Sand);
        let flood = world.flood_after_edit(center, 1.5, sea);
        assert!(flood.connected, "digging inside water must connect");
    }
}
