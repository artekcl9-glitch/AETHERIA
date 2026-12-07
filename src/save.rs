//! Binary savegame (version 3).
//!
//! The world is a deterministic density field, so we do not store the whole
//! 25 MB voxel grid. We store the brush edits (replayed on load), the built
//! pieces, tree states, player, inventory, settings and the water mask.

use std::fs;
use std::io;

use macroquad::prelude::*;

use crate::inventory::{Inventory, Substance, INV_SLOTS};
use crate::world::{WORLD_X, WORLD_Z};
use super::{FluidKind, FluidSim, Game, PieceShape, Settings, Structure, SIM_N};

const MAGIC: &[u8; 4] = b"AETH";
const VERSION: u32 = 3;

pub fn save_path() -> String {
    std::env::var("AETHERIA_SAVE").unwrap_or_else(|_| "savegame.aeth".to_string())
}

pub fn save_exists() -> bool {
    fs::metadata(save_path()).is_ok()
}

#[derive(Clone, Copy)]
pub struct SavedEdit {
    pub center: Vec3,
    pub radius: f32,
    pub add: bool,
    pub substance: u8,
}

#[derive(Clone)]
pub struct SavedSettings {
    pub seed: u32,
    pub sea_level: f32,
    pub amplitude: f32,
    pub caves: f32,
    pub overhang: f32,
    pub flat_world: bool,
    pub time_hours: f32,
    pub time_speed: f32,
    pub render_distance: i32,
    pub fog: f32,
    pub exposure: f32,
    pub gravity: f32,
    pub brush: f32,
    pub sensitivity: f32,
    pub invert_mouse: bool,
    pub show_debug: bool,
    pub shadows: bool,
    pub grass: bool,
    pub vignette: bool,
    pub bloom: bool,
}

impl SavedSettings {
    pub fn from_settings(s: &Settings) -> Self {
        Self {
            seed: s.seed,
            sea_level: s.sea_level,
            amplitude: s.amplitude,
            caves: s.caves,
            overhang: s.overhang,
            flat_world: s.flat_world,
            time_hours: s.time_hours,
            time_speed: s.time_speed,
            render_distance: s.render_distance,
            fog: s.fog,
            exposure: s.exposure,
            gravity: s.gravity,
            brush: s.brush,
            sensitivity: s.sensitivity,
            invert_mouse: s.invert_mouse,
            show_debug: s.show_debug,
            shadows: s.shadows,
            grass: s.grass,
            vignette: s.vignette,
            bloom: s.bloom,
        }
    }

    pub fn apply_to(&self, s: &mut Settings) {
        s.seed = self.seed;
        s.sea_level = self.sea_level;
        s.amplitude = self.amplitude;
        s.caves = self.caves;
        s.overhang = self.overhang;
        s.flat_world = self.flat_world;
        s.time_hours = self.time_hours;
        s.time_speed = self.time_speed;
        s.render_distance = self.render_distance;
        s.fog = self.fog;
        s.exposure = self.exposure;
        s.gravity = self.gravity;
        s.brush = self.brush;
        s.sensitivity = self.sensitivity;
        s.invert_mouse = self.invert_mouse;
        s.show_debug = self.show_debug;
        s.shadows = self.shadows;
        s.grass = self.grass;
        s.vignette = self.vignette;
        s.bloom = self.bloom;
    }
}

#[derive(Clone, Copy)]
pub struct SavedPlayer {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub flying: bool,
    pub third_person: bool,
}

#[derive(Clone, Copy)]
pub struct SavedTree {
    pub x: f32,
    pub z: f32,
    pub ground: f32,
    pub height: f32,
    pub radius: f32,
    pub seed: u32,
    pub alive: bool,
}

#[derive(Clone)]
pub struct SavedFluid {
    pub kind: u8,
    pub ox: f32,
    pub oz: f32,
    pub depth: Vec<f32>,
    pub floor: Vec<f32>,
}

#[derive(Clone)]
pub struct SaveGame {
    pub settings: SavedSettings,
    pub player: SavedPlayer,
    pub edits: Vec<SavedEdit>,
    pub structures: Vec<Structure>,
    pub trees: Vec<SavedTree>,
    pub inventory: Vec<(u8, u32)>,
    pub selected: usize,
    pub infinite: bool,
    pub water_mask: Vec<bool>,
    pub elapsed: f32,
    pub water_charges: u8,
    pub lava_charges: u8,
    pub fluids: Vec<SavedFluid>,
}

impl SaveGame {
    pub fn capture(settings: &Settings, game: &Game, inventory: &Inventory) -> Self {
        let trees = game
            .world
            .trees
            .iter()
            .enumerate()
            .map(|(i, t)| SavedTree {
                x: t.x,
                z: t.z,
                ground: t.ground,
                height: t.height,
                radius: t.radius,
                seed: t.seed,
                alive: game.tree_alive.get(i).copied().unwrap_or(true),
            })
            .collect();
        Self {
            settings: SavedSettings::from_settings(settings),
            player: SavedPlayer {
                pos: game.player.pos,
                yaw: game.player.yaw,
                pitch: game.player.pitch,
                flying: game.player.flying,
                third_person: game.third_person,
            },
            edits: game.edit_log.clone(),
            structures: game.structures.clone(),
            trees,
            inventory: inventory
                .slots
                .iter()
                .map(|s| (s.substance.id(), s.count))
                .collect(),
            selected: inventory.selected,
            infinite: inventory.infinite,
            water_mask: game.world.water_mask.clone(),
            elapsed: game.elapsed,
            water_charges: game.water_charges,
            lava_charges: game.lava_charges,
            fluids: game
                .fluid_sims
                .iter()
                .map(|sim| SavedFluid {
                    kind: match sim.kind {
                        FluidKind::Water => 0,
                        FluidKind::Lava => 1,
                    },
                    ox: sim.ox,
                    oz: sim.oz,
                    depth: sim.depth.clone(),
                    floor: sim.floor.clone(),
                })
                .collect(),
        }
    }

    pub fn apply_to_game(&self, game: &mut Game, inventory: &mut Inventory) {
        game.structures = self.structures.clone();
        for tree in &self.trees {
            if let Some(i) = game.world.trees.iter().position(|t| {
                (t.x - tree.x).abs() < 0.25
                    && (t.z - tree.z).abs() < 0.25
                    && t.seed == tree.seed
            }) {
                if i < game.tree_alive.len() {
                    game.tree_alive[i] = tree.alive;
                }
            }
        }
        game.player.pos = self.player.pos;
        game.player.yaw = self.player.yaw;
        game.player.pitch = self.player.pitch;
        game.player.flying = self.player.flying;
        game.third_person = self.player.third_person;
        game.elapsed = self.elapsed;
        game.edit_log = self.edits.clone();
        game.water_charges = self.water_charges;
        game.lava_charges = self.lava_charges;

        // Restore finite bucket water/lava pools. The floor may contain NaN
        // sentinels; f32 bit-preserving encoding keeps them intact.
        game.fluid_sims.clear();
        if std::env::var("AETHERIA_FLUIDDEBUG").is_ok() {
            let sum: f32 = self.fluids.iter().flat_map(|f| f.depth.iter()).sum();
            println!(
                "loaded fluids {} volume {:.3} m3",
                self.fluids.len(),
                sum * crate::SIM_CELL * crate::SIM_CELL
            );
        }
        for fluid in &self.fluids {
            if fluid.depth.len() != SIM_N * SIM_N
                || fluid.floor.len() != SIM_N * SIM_N
            {
                continue;
            }
            let mut sim = FluidSim {
                kind: if fluid.kind == 0 {
                    FluidKind::Water
                } else {
                    FluidKind::Lava
                },
                ox: fluid.ox,
                oz: fluid.oz,
                depth: fluid.depth.clone(),
                floor: fluid.floor.clone(),
                active: fluid.depth.iter().map(|d| *d > 0.004).collect(),
                mesh: Mesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                    texture: Some(game.texture.clone()),
                },
                dirty: true,
            };
            for i in 0..SIM_N * SIM_N {
                if sim.depth[i] > 0.004 && sim.floor[i].is_nan() {
                    sim.ensure_floor(&game.world, i);
                }
            }
            sim.rebuild_mesh(&game.texture);
            sim.dirty = false;
            game.fluid_sims.push(sim);
        }

        for (i, slot) in inventory.slots.iter_mut().enumerate() {
            if let Some((id, count)) = self.inventory.get(i) {
                slot.substance = Substance::from_id(*id);
                slot.count = *count;
            }
        }
        inventory.selected = self.selected.min(INV_SLOTS - 1);
        inventory.infinite = self.infinite;
        game.rebuild_structures();
    }
}

// ---------------------------------------------------------------------------
// Binary encoding
// ---------------------------------------------------------------------------

fn w_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn w_bool(buf: &mut Vec<u8>, v: bool) {
    buf.push(if v { 1 } else { 0 });
}

fn w_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn w_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn w_vec3(buf: &mut Vec<u8>, v: Vec3) {
    w_f32(buf, v.x);
    w_f32(buf, v.y);
    w_f32(buf, v.z);
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.pos + n > self.data.len() {
            return None;
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Some(s)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn bool(&mut self) -> Option<bool> {
        self.u8().map(|b| b != 0)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Option<f32> {
        self.take(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn vec3(&mut self) -> Option<Vec3> {
        Some(vec3(self.f32()?, self.f32()?, self.f32()?))
    }
}

fn encode(save: &SaveGame) -> Vec<u8> {
    let mut b = Vec::with_capacity(4096);
    b.extend_from_slice(MAGIC);
    w_u32(&mut b, VERSION);

    let s = &save.settings;
    w_u32(&mut b, s.seed);
    w_f32(&mut b, s.sea_level);
    w_f32(&mut b, s.amplitude);
    w_f32(&mut b, s.caves);
    w_f32(&mut b, s.overhang);
    w_bool(&mut b, s.flat_world);
    w_f32(&mut b, s.time_hours);
    w_f32(&mut b, s.time_speed);
    w_u32(&mut b, s.render_distance.max(0) as u32);
    w_f32(&mut b, s.fog);
    w_f32(&mut b, s.exposure);
    w_f32(&mut b, s.gravity);
    w_f32(&mut b, s.brush);
    w_f32(&mut b, s.sensitivity);
    w_bool(&mut b, s.invert_mouse);
    w_bool(&mut b, s.show_debug);
    w_bool(&mut b, s.shadows);
    w_bool(&mut b, s.grass);
    w_bool(&mut b, s.vignette);
    // Version 3: bloom toggle.
    w_bool(&mut b, s.bloom);

    w_vec3(&mut b, save.player.pos);
    w_f32(&mut b, save.player.yaw);
    w_f32(&mut b, save.player.pitch);
    w_bool(&mut b, save.player.flying);
    w_bool(&mut b, save.player.third_person);

    w_u32(&mut b, save.edits.len() as u32);
    for e in &save.edits {
        w_bool(&mut b, e.add);
        w_u8(&mut b, e.substance);
        w_vec3(&mut b, e.center);
        w_f32(&mut b, e.radius);
    }

    w_u32(&mut b, save.structures.len() as u32);
    for s in &save.structures {
        w_vec3(&mut b, s.center);
        w_vec3(&mut b, s.half);
        w_f32(&mut b, s.yaw);
        w_u8(&mut b, s.substance.id());
        w_u8(
            &mut b,
            match s.shape {
                PieceShape::Box => 0,
                PieceShape::Wedge => 1,
                PieceShape::Stairs => 2,
            },
        );
    }

    w_u32(&mut b, save.trees.len() as u32);
    for t in &save.trees {
        w_f32(&mut b, t.x);
        w_f32(&mut b, t.z);
        w_f32(&mut b, t.ground);
        w_f32(&mut b, t.height);
        w_f32(&mut b, t.radius);
        w_u32(&mut b, t.seed);
        w_bool(&mut b, t.alive);
    }

    w_u32(&mut b, save.inventory.len() as u32);
    for (id, count) in &save.inventory {
        w_u8(&mut b, *id);
        w_u32(&mut b, *count);
    }
    w_u8(&mut b, save.selected as u8);
    w_bool(&mut b, save.infinite);

    w_u32(&mut b, save.water_mask.len() as u32);
    for &w in &save.water_mask {
        w_bool(&mut b, w);
    }

    w_f32(&mut b, save.elapsed);
    // Version 2: finite bucket charges and local fluid pools.
    w_u8(&mut b, save.water_charges);
    w_u8(&mut b, save.lava_charges);
    w_u32(&mut b, save.fluids.len() as u32);
    for fluid in &save.fluids {
        w_u8(&mut b, fluid.kind);
        w_f32(&mut b, fluid.ox);
        w_f32(&mut b, fluid.oz);
        w_u32(&mut b, fluid.depth.len() as u32);
        for &d in &fluid.depth {
            w_f32(&mut b, d);
        }
        w_u32(&mut b, fluid.floor.len() as u32);
        for &f in &fluid.floor {
            w_f32(&mut b, f);
        }
    }
    b
}

fn decode(data: &[u8]) -> Option<SaveGame> {
    let mut r = Reader::new(data);
    if r.take(4)? != MAGIC {
        return None;
    }
    let version = r.u32()?;
    if version != 1 && version != 2 && version != 3 {
        return None;
    }

    let settings = SavedSettings {
        seed: r.u32()?,
        sea_level: r.f32()?,
        amplitude: r.f32()?,
        caves: r.f32()?,
        overhang: r.f32()?,
        flat_world: r.bool()?,
        time_hours: r.f32()?,
        time_speed: r.f32()?,
        render_distance: r.u32()? as i32,
        fog: r.f32()?,
        exposure: r.f32()?,
        gravity: r.f32()?,
        brush: r.f32()?,
        sensitivity: r.f32()?,
        invert_mouse: r.bool()?,
        show_debug: r.bool()?,
        shadows: r.bool()?,
        grass: r.bool()?,
        vignette: r.bool()?,
        bloom: if version >= 3 { r.bool()? } else { true },
    };

    let player = SavedPlayer {
        pos: r.vec3()?,
        yaw: r.f32()?,
        pitch: r.f32()?,
        flying: r.bool()?,
        third_person: r.bool()?,
    };

    let edit_count = r.u32()? as usize;
    if edit_count > 2_000_000 {
        return None;
    }
    let mut edits = Vec::with_capacity(edit_count.min(4096));
    for _ in 0..edit_count {
        let add = r.bool()?;
        let substance = r.u8()?;
        let center = r.vec3()?;
        let radius = r.f32()?;
        edits.push(SavedEdit {
            center,
            radius,
            add,
            substance,
        });
    }

    let structure_count = r.u32()? as usize;
    if structure_count > 1_000_000 {
        return None;
    }
    let mut structures = Vec::with_capacity(structure_count.min(4096));
    for _ in 0..structure_count {
        let center = r.vec3()?;
        let half = r.vec3()?;
        let yaw = r.f32()?;
        let substance = Substance::from_id(r.u8()?);
        let shape = match r.u8()? {
            0 => PieceShape::Box,
            1 => PieceShape::Wedge,
            2 => PieceShape::Stairs,
            _ => return None,
        };
        structures.push(Structure {
            center,
            half,
            yaw,
            substance,
            shape,
        });
    }

    let tree_count = r.u32()? as usize;
    if tree_count > 1_000_000 {
        return None;
    }
    let mut trees = Vec::with_capacity(tree_count.min(4096));
    for _ in 0..tree_count {
        trees.push(SavedTree {
            x: r.f32()?,
            z: r.f32()?,
            ground: r.f32()?,
            height: r.f32()?,
            radius: r.f32()?,
            seed: r.u32()?,
            alive: r.bool()?,
        });
    }

    let inv_count = r.u32()? as usize;
    if inv_count > INV_SLOTS * 4 {
        return None;
    }
    let mut inventory = Vec::with_capacity(inv_count);
    for _ in 0..inv_count {
        inventory.push((r.u8()?, r.u32()?));
    }
    let selected = r.u8()? as usize;
    let infinite = r.bool()?;

    let mask_len = r.u32()? as usize;
    if mask_len != WORLD_X * WORLD_Z {
        return None;
    }
    let mut water_mask = Vec::with_capacity(mask_len);
    for _ in 0..mask_len {
        water_mask.push(r.bool()?);
    }

    let elapsed = r.f32()?;

    let (water_charges, lava_charges, fluids) = if version >= 2 {
        let water_charges = r.u8()?;
        let lava_charges = r.u8()?;
        let count = r.u32()? as usize;
        if count > 64 {
            return None;
        }
        let mut fluids = Vec::with_capacity(count);
        for _ in 0..count {
            let kind = r.u8()?;
            let ox = r.f32()?;
            let oz = r.f32()?;
            let depth_len = r.u32()? as usize;
            if depth_len != SIM_N * SIM_N {
                return None;
            }
            let mut depth = Vec::with_capacity(depth_len);
            for _ in 0..depth_len {
                depth.push(r.f32()?);
            }
            let floor_len = r.u32()? as usize;
            if floor_len != SIM_N * SIM_N {
                return None;
            }
            let mut floor = Vec::with_capacity(floor_len);
            for _ in 0..floor_len {
                floor.push(r.f32()?);
            }
            fluids.push(SavedFluid {
                kind,
                ox,
                oz,
                depth,
                floor,
            });
        }
        (water_charges, lava_charges, fluids)
    } else {
        (
            super::WATER_MAX_CHARGES,
            super::LAVA_MAX_CHARGES,
            Vec::new(),
        )
    };

    Some(SaveGame {
        settings,
        player,
        edits,
        structures,
        trees,
        inventory,
        selected,
        infinite,
        water_mask,
        elapsed,
        water_charges,
        lava_charges,
        fluids,
    })
}

pub fn write_save(path: &str, save: &SaveGame) -> io::Result<()> {
    let bytes = encode(save);
    let tmp = format!("{path}.tmp");
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn read_save(path: &str) -> Option<SaveGame> {
    let data = fs::read(path).ok()?;
    decode(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SaveGame {
        let settings = Settings::default();
        SaveGame {
            settings: SavedSettings::from_settings(&settings),
            player: SavedPlayer {
                pos: vec3(10.0, 20.0, 30.0),
                yaw: 0.5,
                pitch: -0.2,
                flying: true,
                third_person: false,
            },
            edits: vec![SavedEdit {
                center: vec3(1.0, 2.0, 3.0),
                radius: 1.5,
                add: true,
                substance: Substance::Stone.id(),
            }],
            structures: vec![Structure {
                center: vec3(4.0, 5.0, 6.0),
                half: vec3(0.5, 0.5, 0.5),
                yaw: std::f32::consts::FRAC_PI_2,
                substance: Substance::Wood,
                shape: PieceShape::Stairs,
            }],
            trees: vec![SavedTree {
                x: 7.0,
                z: 8.0,
                ground: 9.0,
                height: 6.0,
                radius: 0.3,
                seed: 1234,
                alive: false,
            }],
            inventory: vec![
                (Substance::Dirt.id(), 48),
                (Substance::Grass.id(), 48),
            ],
            selected: 1,
            infinite: true,
            water_mask: vec![false; WORLD_X * WORLD_Z],
            elapsed: 12.5,
            water_charges: 5,
            lava_charges: 2,
            fluids: vec![SavedFluid {
                kind: 0,
                ox: 10.0,
                oz: 20.0,
                depth: {
                    let mut d = vec![0.0; SIM_N * SIM_N];
                    d[100] = 0.5;
                    d
                },
                floor: vec![f32::NAN; SIM_N * SIM_N],
            }],
        }
    }

    #[test]
    fn save_roundtrip_preserves_state() {
        let save = sample();
        let path = std::env::temp_dir().join("aetheria_save_test.aeth");
        let path = path.to_string_lossy().to_string();
        write_save(&path, &save).expect("write");
        let loaded = read_save(&path).expect("read");
        assert_eq!(loaded.player.pos, save.player.pos);
        assert_eq!(loaded.structures.len(), 1);
        assert_eq!(loaded.edits.len(), 1);
        assert_eq!(loaded.trees.len(), 1);
        assert_eq!(loaded.selected, 1);
        assert_eq!(loaded.settings.seed, save.settings.seed);
        assert!(loaded.settings.shadows);
        assert_eq!(loaded.water_mask.len(), WORLD_X * WORLD_Z);
        assert_eq!(loaded.water_charges, 5);
        assert_eq!(loaded.lava_charges, 2);
        assert_eq!(loaded.fluids.len(), 1);
        assert!((loaded.fluids[0].depth[100] - 0.5).abs() < 1e-6);
        assert!(loaded.fluids[0].floor[0].is_nan());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn corrupt_save_is_rejected() {
        assert!(decode(b"not a save").is_none());
        let mut bytes = encode(&sample());
        bytes[0] = b'X';
        assert!(decode(&bytes).is_none());
    }
}
