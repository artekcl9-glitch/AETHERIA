//! Smooth, continuous world representation.
//!
//! The world is stored as a scalar density field on a regular lattice
//! (positive = solid, negative = air) plus a per-cell substance id.
//! Meshing runs marching tetrahedra over that field, which is what removes
//! the "blocky" look while keeping the freedom to carve and build anywhere.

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
}

impl Default for WorldParams {
    fn default() -> Self {
        Self {
            seed: 20260214,
            sea_level: 30.0,
            amplitude: 1.0,
            caves: 1.0,
            overhang: 3.6,
        }
    }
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

pub struct World {
    pub params: WorldParams,
    pub density: Vec<f32>,
    pub substances: Vec<u8>,
    pub heights: Vec<f32>,
}

impl World {
    pub fn new(params: WorldParams) -> Self {
        let mut world = Self {
            params,
            density: vec![0.0; DIM_X * DIM_Y * DIM_Z],
            substances: vec![Substance::Air.id(); WORLD_X * WORLD_Y * WORLD_Z],
            heights: vec![0.0; WORLD_X * WORLD_Z],
        };
        world.generate();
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

    fn generate(&mut self) {
        let seed = self.params.seed;
        let sea = self.params.sea_level;
        let amp = self.params.amplitude;
        let overhang_amp = self.params.overhang;
        let caves = self.params.caves;

        for x in 0..WORLD_X {
            for z in 0..WORLD_Z {
                self.heights[x * WORLD_Z + z] =
                    Self::terrain_height(seed, x as f32 + 0.5, z as f32 + 0.5, sea, amp);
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
                    + 29.0
                    + (fbm2(seed ^ 0x4f1b_bcdd, x as f32 * 0.03, z as f32 * 0.03, 3) - 0.5)
                        * 7.0;

                let surface = if h > snowline {
                    Substance::Snow
                } else if h < sea + 1.8 || h < sea - 1.0 {
                    if h < sea - 12.0 {
                        Substance::Clay
                    } else {
                        Substance::Sand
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
                    let substance = if depth < 1.25 {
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
                    self.substances[Self::cidx(x, y, z)] = substance.id();
                }
            }
        }

        self.plant_forest();
    }

    fn plant_forest(&mut self) {
        let seed = self.params.seed;
        let sea = self.params.sea_level;
        let mut rng = Rng::new(seed ^ 0x9e37_79b9);
        let attempts = ((WORLD_X * WORLD_Z) as f32 / 165.0) as u32;
        let cx = WORLD_X as f32 * 0.5;
        let cz = WORLD_Z as f32 * 0.5;

        for _ in 0..attempts {
            let x = 7 + (rng.next_f32() * (WORLD_X as f32 - 14.0)) as usize;
            let z = 7 + (rng.next_f32() * (WORLD_Z as f32 - 14.0)) as usize;
            // Keep a small open meadow around the world centre so the player
            // never spawns inside a trunk or canopy.
            let dx = x as f32 - cx;
            let dz = z as f32 - cz;
            if dx * dx + dz * dz < 9.0 * 9.0 {
                continue;
            }
            let h = self.heights[x * WORLD_Z + z];
            if h < sea + 2.5 || h > sea + 34.0 {
                continue;
            }
            let forest = fbm2(seed ^ 0x51ed_270b, x as f32 * 0.012, z as f32 * 0.012, 3);
            if forest < 0.50 && rng.next_f32() > 0.18 {
                continue;
            }
            let hx =
                (self.heights[(x + 1) * WORLD_Z + z] - self.heights[(x - 1) * WORLD_Z + z])
                    .abs();
            let hz =
                (self.heights[x * WORLD_Z + z + 1] - self.heights[x * WORLD_Z + z - 1])
                    .abs();
            if hx + hz > 2.4 {
                continue;
            }
            let trunk = 3.8 + rng.next_f32() * 3.2;
            self.plant_tree(x, z, h, trunk);
        }
    }

    fn plant_tree(&mut self, x: usize, z: usize, h: f32, trunk: f32) {
        let bx = x as f32 + 0.5;
        let bz = z as f32 + 0.5;
        let base_y = h.floor();
        let top = (base_y + trunk).min(WORLD_Y as f32 - 3.0);

        let min_x = (bx - 5.0).floor().max(1.0) as usize;
        let max_x = (bx + 5.0).ceil().min((WORLD_X - 2) as f32) as usize;
        let min_z = (bz - 5.0).floor().max(1.0) as usize;
        let max_z = (bz + 5.0).ceil().min((WORLD_Z - 2) as f32) as usize;
        let min_y = (base_y - 1.0).max(1.0) as usize;
        let max_y = (top + 4.0).min((WORLD_Y - 2) as f32) as usize;

        for gy in min_y..=max_y {
            for gx in min_x..=max_x {
                for gz in min_z..=max_z {
                    let px = gx as f32;
                    let py = gy as f32;
                    let pz = gz as f32;
                    let dx = px - bx;
                    let dz = pz - bz;
                    let horiz = (dx * dx + dz * dz).sqrt();

                    // Trunk.
                    if py <= top + 0.5 && horiz < 0.78 {
                        let di = Self::didx(gx, gy, gz);
                        self.density[di] = self.density[di].max((0.85 - horiz).min(0.8) + 0.1);
                        if gy < WORLD_Y && gx > 0 && gz > 0 {
                            self.substances[Self::cidx(gx, gy, gz)] = Substance::Wood.id();
                        }
                    }

                    // Canopy: three overlapping organic blobs.
                    let r1 = 1.75 + (value_noise2(0x7711, px * 0.5, pz * 0.5) - 0.5) * 0.55;
                    let d1 = vec3(px, py, pz).distance(vec3(bx, top - 0.3, bz));
                    let d2 = vec3(px, py, pz).distance(vec3(
                        bx + (rng_side(seed_of(&self.params), x, z) * 0.9),
                        top + 0.5,
                        bz - 0.35,
                    ));
                    let d3 = vec3(px, py, pz)
                        .distance(vec3(bx - 0.7, top + 0.9, bz + 0.65));
                    let mut leaf = 0.0f32;
                    if d1 < r1 {
                        leaf = (r1 - d1).max(leaf);
                    }
                    if d2 < 1.45 {
                        leaf = (1.45 - d2).max(leaf);
                    }
                    if d3 < 1.55 {
                        leaf = (1.55 - d3).max(leaf);
                    }
                    if leaf > 0.0 {
                        let di = Self::didx(gx, gy, gz);
                        self.density[di] = self.density[di].max(leaf * 1.1);
                        let ci = Self::cidx(gx, gy, gz);
                        let current = self.substances[ci];
                        if current == Substance::Air.id()
                            || current == Substance::Wood.id()
                            || current == Substance::Leaves.id()
                        {
                            self.substances[ci] = Substance::Leaves.id();
                        }
                    }
                }
            }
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

    /// True when `p` is below sea level and has open air all the way up to
    /// the water surface. Caves below sea level are therefore not "underwater".
    pub fn is_submerged(&self, p: Vec3, sea_level: f32) -> bool {
        if p.y >= sea_level {
            return false;
        }
        if p.x < 0.0 || p.z < 0.0 || p.x > WORLD_X as f32 || p.z > WORLD_Z as f32 {
            return true;
        }
        let mut y = p.y;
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

fn seed_of(params: &WorldParams) -> u32 {
    params.seed
}

fn rng_side(seed: u32, x: usize, z: usize) -> f32 {
    (value_noise2(seed ^ 0x51ab_33cd, x as f32 * 0.7, z as f32 * 0.7) - 0.5) * 2.0
}
