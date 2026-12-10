//! AETHERIA - a smooth, continuous world in the spirit of Minecraft.
//!
//! The terrain is a signed density field meshed with marching tetrahedra, so
//! there are no cubes: hills, caves, cliffs and trees are all organic surfaces.
//! Everything visual is driven by three built-in GLSL shader programs.

mod atlas;
mod grass;
mod inventory;
mod mesher;
mod player;
mod save;
mod ui;
mod world;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use macroquad::miniquad::{
    BlendFactor, BlendState, BlendValue, CullFace, Equation,
};
use macroquad::prelude::*;

use inventory::{Inventory, Substance};
use player::Player;
use save::{SaveGame, SavedEdit};
use world::{
    World, WorldParams, CHUNKS_X, CHUNKS_Y, CHUNKS_Z, CHUNK_SIZE, WORLD_X, WORLD_Y,
    WORLD_Z,
};

/// Temporary development switch: always generate a flat plain, which is handy
/// for testing building pieces. Set to `false` to recover the natural world.
/// Bump this whenever the visual build changes so it is obvious whether the
/// running binary is the freshly built one.
const GAME_BUILD: &str = "0.9.0-pruebas";

// Finite bucket charges. The world sea stays as landscape water; the player
// bucket is a finite tool and only refills by draining a local puddle.
// Test mode: while the project is still in testing, buckets never run out.
// Set to `false` to restore the finite charges (8 water, 4 lava) and refill.
const BUCKETS_INFINITE: bool = true;
const WATER_MAX_CHARGES: u8 = 8;
const LAVA_MAX_CHARGES: u8 = 4;
const WATER_POUR_VOLUME: f32 = 1.2;
const LAVA_POUR_VOLUME: f32 = 0.9;

fn window_conf() -> Conf {
    Conf {
        window_title: format!("AETHERIA {} - mundos libres", GAME_BUILD),
        window_width: 1280,
        window_height: 720,
        window_resizable: true,
        sample_count: 4,
        high_dpi: false,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Settings {
    seed: u32,
    sea_level: f32,
    amplitude: f32,
    caves: f32,
    overhang: f32,
    flat_world: bool,

    time_hours: f32,
    time_speed: f32,

    render_distance: i32,
    fog: f32,
    exposure: f32,
    gravity: f32,
    brush: f32,
    sensitivity: f32,
    invert_mouse: bool,
    show_debug: bool,
    shadows: bool,
    grass: bool,
    vignette: bool,
    bloom: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 20260214,
            sea_level: 30.0,
            amplitude: 1.0,
            caves: 1.0,
            overhang: 3.6,
            // The natural terrain is the main experience; flat is a testing
            // toggle in the world settings.
            flat_world: false,
            time_hours: 10.4,
            time_speed: 0.035,
            render_distance: 5,
            fog: 0.0050,
            exposure: 0.95,
            gravity: 21.0,
            brush: 1.6,
            // Touchpads produce much smaller deltas than a gaming mouse.
            sensitivity: 0.1000,
            invert_mouse: false,
            show_debug: false,
            shadows: true,
            grass: true,
            vignette: true,
            bloom: true,
        }
    }
}

impl Settings {
    fn world_params(&self) -> WorldParams {
        WorldParams {
            seed: self.seed,
            sea_level: self.sea_level,
            amplitude: self.amplitude,
            caves: self.caves,
            overhang: self.overhang,
            flat: self.flat_world,
        }
    }

    fn pending_world_changes(&self, world: &World) -> bool {
        let p = &world.params;
        self.seed != p.seed
            || (self.sea_level - p.sea_level).abs() > 1e-4
            || (self.amplitude - p.amplitude).abs() > 1e-4
            || (self.caves - p.caves).abs() > 1e-4
            || (self.overhang - p.overhang).abs() > 1e-4
            || self.flat_world != p.flat
    }
}

// ---------------------------------------------------------------------------
// Shader programs
// ---------------------------------------------------------------------------

struct Materials {
    terrain: Material,
    grass: Material,
    foliage: Material,
    water: Material,
    water_sim: Material,
    sky: Material,
    splash: Material,
    lava: Material,
    shadow: Material,
    vignette: Material,
    shadow_target: RenderTarget,
    shadow_depth: Material,
    atlas_preview: Texture2D,
    scene_target: RenderTarget,
    bloom_a: RenderTarget,
    bloom_b: RenderTarget,
    refract_target: RenderTarget,
    copy: Material,
    bloom_bright: Material,
    bloom_blur: Material,
    composite: Material,
}

fn terrain_uniforms() -> Vec<UniformDesc> {
    vec![
        UniformDesc::new("u_camera_pos", UniformType::Float3),
        UniformDesc::new("u_sun_dir", UniformType::Float3),
        UniformDesc::new("u_sun_color", UniformType::Float3),
        UniformDesc::new("u_sky_color", UniformType::Float3),
        UniformDesc::new("u_ground_color", UniformType::Float3),
        UniformDesc::new("u_fog_color", UniformType::Float3),
        UniformDesc::new("u_fog_density", UniformType::Float1),
        UniformDesc::new("u_water_level", UniformType::Float1),
        UniformDesc::new("u_underwater", UniformType::Float1),
        UniformDesc::new("u_exposure", UniformType::Float1),
        UniformDesc::new("u_time", UniformType::Float1),
        UniformDesc::new("u_light_vp", UniformType::Mat4),
        UniformDesc::new("u_shadow_strength", UniformType::Float1),
        UniformDesc::new("u_debug", UniformType::Float1),
    ]
}

fn load_materials() -> Materials {
    let shadow_target = render_target_ex(
        2048,
        2048,
        RenderTargetParams {
            sample_count: 1,
            depth: true,
        },
    );
    let sw = (screen_width() as u32).max(1);
    let sh = (screen_height() as u32).max(1);
    let bw = (sw / 4).max(1);
    let bh = (sh / 4).max(1);
    let scene_target = render_target_ex(
        sw,
        sh,
        RenderTargetParams {
            sample_count: 1,
            depth: true,
        },
    );
    scene_target.texture.set_filter(FilterMode::Linear);
    let bloom_a = render_target_ex(
        bw,
        bh,
        RenderTargetParams {
            sample_count: 1,
            depth: false,
        },
    );
    bloom_a.texture.set_filter(FilterMode::Linear);
    let bloom_b = render_target_ex(
        bw,
        bh,
        RenderTargetParams {
            sample_count: 1,
            depth: false,
        },
    );
    bloom_b.texture.set_filter(FilterMode::Linear);
    // Opaque copy for screen-space water refraction. Water is drawn after
    // this copy, so sampling it never reads and writes the same target.
    let refract_target = render_target_ex(
        sw,
        sh,
        RenderTargetParams {
            sample_count: 1,
            depth: false,
        },
    );
    refract_target.texture.set_filter(FilterMode::Linear);

    let terrain = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/terrain.vert"),
            fragment: include_str!("../shaders/terrain.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Back,
                depth_test: Comparison::Less,
                depth_write: true,
                ..Default::default()
            },
            uniforms: terrain_uniforms(),
            textures: vec!["u_shadow".to_string()],
        },
    )
    .expect("terrain shader failed to compile");
    let atlas_preview = atlas::build_material_atlas().color;
    // The shadow map is packed into the colour target (RGBA8). Sampling a
    // depth attachment is not portable across GL/GLES backends, so depth is
    // encoded as 24-bit RGBA instead.
    shadow_target.texture.set_filter(FilterMode::Nearest);
    terrain.set_texture("u_shadow", shadow_target.texture.clone());

    // Same shader and lighting, but double-sided so single-triangle grass
    // blades are visible from both sides.
    let grass = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/grass.vert"),
            fragment: include_str!("../shaders/terrain.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Less,
                depth_write: true,
                ..Default::default()
            },
            uniforms: terrain_uniforms(),
            textures: vec!["u_shadow".to_string()],
        },
    )
    .expect("grass shader failed to compile");
    grass.set_texture("u_shadow", shadow_target.texture.clone());

    // Double-sided terrain material for alpha-cutout leaf cards. It keeps the
    // same lighting as the rest of the vegetation but does not apply wind.
    let foliage = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/terrain.vert"),
            fragment: include_str!("../shaders/terrain.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Less,
                depth_write: true,
                ..Default::default()
            },
            uniforms: terrain_uniforms(),
            textures: vec!["u_shadow".to_string()],
        },
    )
    .expect("foliage shader failed to compile");
    foliage.set_texture("u_shadow", shadow_target.texture.clone());

    let water = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/water.vert"),
            fragment: include_str!("../shaders/water.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Less,
                // miniquad only enables the depth test when depth write is on,
                // so keep it on for water as well (it is drawn after the land).
                depth_write: true,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                alpha_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Zero,
                    BlendFactor::One,
                )),
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("u_camera_pos", UniformType::Float3),
                UniformDesc::new("u_sun_dir", UniformType::Float3),
                UniformDesc::new("u_sun_color", UniformType::Float3),
                UniformDesc::new("u_sky_color", UniformType::Float3),
                UniformDesc::new("u_fog_color", UniformType::Float3),
                UniformDesc::new("u_fog_density", UniformType::Float1),
                UniformDesc::new("u_underwater", UniformType::Float1),
                UniformDesc::new("u_exposure", UniformType::Float1),
                UniformDesc::new("u_time", UniformType::Float1),
                UniformDesc::new("u_wave_scale", UniformType::Float1),
            ],
            textures: vec!["u_refract".to_string()],
        },
    )
    .expect("water shader failed to compile");
    water.set_texture("u_refract", refract_target.texture.clone());

    // Same shader, but back-face culling. Used for the local water sheets so
    // the player does not see the underside of the 25 cm simulation tiles
    // when standing inside deep water.
    let water_sim = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/water.vert"),
            fragment: include_str!("../shaders/water.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Back,
                depth_test: Comparison::Less,
                depth_write: true,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                alpha_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Zero,
                    BlendFactor::One,
                )),
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("u_camera_pos", UniformType::Float3),
                UniformDesc::new("u_sun_dir", UniformType::Float3),
                UniformDesc::new("u_sun_color", UniformType::Float3),
                UniformDesc::new("u_sky_color", UniformType::Float3),
                UniformDesc::new("u_fog_color", UniformType::Float3),
                UniformDesc::new("u_fog_density", UniformType::Float1),
                UniformDesc::new("u_underwater", UniformType::Float1),
                UniformDesc::new("u_exposure", UniformType::Float1),
                UniformDesc::new("u_time", UniformType::Float1),
                UniformDesc::new("u_wave_scale", UniformType::Float1),
            ],
            textures: vec!["u_refract".to_string()],
        },
    )
    .expect("water sim shader failed to compile");
    water_sim.set_texture("u_refract", refract_target.texture.clone());

    let sky = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/sky.vert"),
            fragment: include_str!("../shaders/sky.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Always,
                depth_write: false,
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("u_forward", UniformType::Float3),
                UniformDesc::new("u_right", UniformType::Float3),
                UniformDesc::new("u_up", UniformType::Float3),
                UniformDesc::new("u_tan_half_fov", UniformType::Float1),
                UniformDesc::new("u_aspect", UniformType::Float1),
                UniformDesc::new("u_zenith", UniformType::Float3),
                UniformDesc::new("u_horizon", UniformType::Float3),
                UniformDesc::new("u_sun_color", UniformType::Float3),
                UniformDesc::new("u_sun_dir", UniformType::Float3),
                UniformDesc::new("u_time", UniformType::Float1),
                UniformDesc::new("u_night", UniformType::Float1),
                UniformDesc::new("u_underwater", UniformType::Float1),
            ],
            textures: vec![],
        },
    )
    .expect("sky shader failed to compile");

    let splash = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/splash.vert"),
            fragment: include_str!("../shaders/splash.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Less,
                depth_write: true,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
            uniforms: vec![],
            textures: vec![],
        },
    )
    .expect("splash shader failed to compile");

    let lava = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/lava.vert"),
            fragment: include_str!("../shaders/lava.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Less,
                depth_write: true,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("u_camera_pos", UniformType::Float3),
                UniformDesc::new("u_fog_color", UniformType::Float3),
                UniformDesc::new("u_fog_density", UniformType::Float1),
                UniformDesc::new("u_exposure", UniformType::Float1),
                UniformDesc::new("u_time", UniformType::Float1),
            ],
            textures: vec![],
        },
    )
    .expect("lava shader failed to compile");

    let shadow = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/shadow.vert"),
            fragment: include_str!("../shaders/shadow.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Less,
                depth_write: true,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                alpha_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Zero,
                    BlendFactor::One,
                )),
                ..Default::default()
            },
            uniforms: vec![],
            textures: vec![],
        },
    )
    .expect("shadow shader failed to compile");

    let vignette = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/vignette.vert"),
            fragment: include_str!("../shaders/vignette.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Always,
                depth_write: false,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                alpha_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Zero,
                    BlendFactor::One,
                )),
                ..Default::default()
            },
            uniforms: vec![UniformDesc::new("u_strength", UniformType::Float1)],
            textures: vec![],
        },
    )
    .expect("vignette shader failed to compile");

    let shadow_depth = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/shadow_pass.vert"),
            fragment: include_str!("../shaders/shadow_pass.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Back,
                depth_test: Comparison::Less,
                depth_write: true,
                ..Default::default()
            },
            uniforms: vec![],
            textures: vec![],
        },
    )
    .expect("shadow pass shader failed to compile");

    let bloom_bright = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/post.vert"),
            fragment: include_str!("../shaders/bloom_bright.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Always,
                depth_write: false,
                ..Default::default()
            },
            uniforms: vec![UniformDesc::new("u_threshold", UniformType::Float1)],
            textures: vec!["u_scene".to_string()],
        },
    )
    .expect("bloom bright shader failed to compile");
    bloom_bright.set_texture("u_scene", scene_target.texture.clone());

    let bloom_blur = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/post.vert"),
            fragment: include_str!("../shaders/bloom_blur.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Always,
                depth_write: false,
                ..Default::default()
            },
            uniforms: vec![UniformDesc::new("u_texel", UniformType::Float2)],
            textures: vec!["u_src".to_string()],
        },
    )
    .expect("bloom blur shader failed to compile");

    let composite = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/post.vert"),
            fragment: include_str!("../shaders/composite.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Always,
                depth_write: false,
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("u_texel", UniformType::Float2),
                UniformDesc::new("u_bloom_strength", UniformType::Float1),
                UniformDesc::new("u_aa", UniformType::Float1),
            ],
            textures: vec!["u_scene".to_string(), "u_bloom".to_string()],
        },
    )
    .expect("composite shader failed to compile");
    composite.set_texture("u_scene", scene_target.texture.clone());
    composite.set_texture("u_bloom", bloom_a.texture.clone());

    let copy = load_material(
        ShaderSource::Glsl {
            vertex: include_str!("../shaders/post.vert"),
            fragment: include_str!("../shaders/copy.frag"),
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::Always,
                depth_write: false,
                ..Default::default()
            },
            uniforms: vec![],
            textures: vec!["u_src".to_string()],
        },
    )
    .expect("copy shader failed to compile");
    copy.set_texture("u_src", scene_target.texture.clone());

    Materials {
        terrain,
        grass,
        foliage,
        water,
        water_sim,
        sky,
        splash,
        lava,
        shadow,
        vignette,
        shadow_target,
        shadow_depth,
        atlas_preview,
        scene_target,
        bloom_a,
        bloom_b,
        refract_target,
        copy,
        bloom_bright,
        bloom_blur,
        composite,
    }
}

// ---------------------------------------------------------------------------
// Loading screen / progressive world generation
// ---------------------------------------------------------------------------

struct Loading {
    rx: Option<Receiver<World>>,
    world: Option<World>,
    meshes: HashMap<IVec3, Vec<Mesh>>,
    queue: Vec<IVec3>,
    next: usize,
    total: usize,
    render_distance: i32,
    spawn: Vec3,
    label: &'static str,
    started_at: f64,
    save: Option<SaveGame>,
}

impl Loading {
    fn start(
        params: WorldParams,
        render_distance: i32,
        label: &'static str,
        save: Option<SaveGame>,
    ) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let world = World::new(params);
            let _ = tx.send(world);
        });
        Self {
            rx: Some(rx),
            world: None,
            meshes: HashMap::new(),
            queue: Vec::new(),
            next: 0,
            total: 0,
            render_distance,
            spawn: Vec3::ZERO,
            label,
            started_at: get_time(),
            save,
        }
    }

    fn update(&mut self, texture: &Texture2D, budget: usize) -> bool {
        if self.world.is_none() {
            if let Some(rx) = &self.rx {
                match rx.try_recv() {
                    Ok(mut world) => {
                        self.spawn = world.find_spawn();
                        if let Some(save) = &self.save {
                            for edit in &save.edits {
                                let (min, max) = world.edit_sphere(
                                    edit.center,
                                    edit.radius,
                                    edit.add,
                                    Substance::from_id(edit.substance),
                                );
                                world.mark_edited(min, max);
                            }
                            // Natural water/sea is regenerated. Only override
                            // columns touched by the saved edits, so new
                            // rivers and lakes keep their water.
                            for i in 0..world.water_mask.len().min(save.water_mask.len()) {
                                if world.edited_mask[i] {
                                    world.water_mask[i] = save.water_mask[i];
                                }
                            }
                            world.rebuild_water_render();
                            // Match trees by position/seed instead of index:
                            // generation changes can alter the generated count.
                            for tree in &save.trees {
                                let exists = world.trees.iter().any(|t| {
                                    (t.x - tree.x).abs() < 0.25
                                        && (t.z - tree.z).abs() < 0.25
                                        && t.seed == tree.seed
                                });
                                if !exists {
                                    world.trees.push(world::TreeData {
                                        x: tree.x,
                                        z: tree.z,
                                        ground: tree.ground,
                                        height: tree.height,
                                        radius: tree.radius,
                                        seed: tree.seed,
                                    });
                                }
                            }
                            self.spawn = save.player.pos;
                        }
                        // Validation helper: carve a deep dry shaft inland to
                        // check that no phantom water appears below sea level.
                        if std::env::var("AETHERIA_SHAFT").is_ok() {
                            let sea = world.params.sea_level;
                            let mut target = None;
                            'find: for x in 24..WORLD_X - 24 {
                                for z in 24..WORLD_Z - 24 {
                                    let h = world.heights[x * WORLD_Z + z];
                                    if h < sea + 7.0 {
                                        continue;
                                    }
                                    let mut near_water = false;
                                    for dz in -14i32..=14 {
                                        for dx in -14i32..=14 {
                                            let nx = (x as i32 + dx) as usize;
                                            let nz = (z as i32 + dz) as usize;
                                            if world.water_mask[nx * WORLD_Z + nz] {
                                                near_water = true;
                                            }
                                        }
                                    }
                                    if !near_water {
                                        target = Some((x, z, h));
                                        break 'find;
                                    }
                                }
                            }
                            if let Some((x, z, h)) = target {
                                let mut y = sea - 9.0;
                                while y <= h + 0.5 {
                                    let (min, max) = world.edit_sphere(
                                        vec3(x as f32 + 0.5, y, z as f32 + 0.5),
                                        2.3,
                                        false,
                                        Substance::Dirt,
                                    );
                                    world.mark_edited(min, max);
                                    y += 0.9;
                                }
                                let center =
                                    vec3(x as f32 + 0.5, (sea + h) * 0.5, z as f32 + 0.5);
                                let flood = world.flood_after_edit(center, 3.0, sea);
                                world.rebuild_water_render();
                                self.spawn = vec3(x as f32 + 0.5, h + 2.5, z as f32 + 0.5);
                                println!(
                                    "shaft at {x},{z} h={h:.1} flood connected={} changed={}",
                                    flood.connected, flood.changed
                                );
                            }
                        }
                        if std::env::var("AETHERIA_STATS").is_ok() {
                            let sea = world.params.sea_level;
                            let mut land = 0usize;
                            let mut hmin = f32::MAX;
                            let mut hmax = f32::MIN;
                            for &h in &world.heights {
                                if h > sea {
                                    land += 1;
                                }
                                hmin = hmin.min(h);
                                hmax = hmax.max(h);
                            }
                            let total = world.heights.len().max(1);
                            println!(
                                "stats: land {:.1}%  height {:.1}..{:.1}  sea {:.1}  spawn {:?}",
                                land as f32 / total as f32 * 100.0,
                                hmin,
                                hmax,
                                sea,
                                self.spawn
                            );
                        }
                        self.prepare_queue();
                        self.world = Some(world);
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => {
                        panic!("world generation thread stopped unexpectedly");
                    }
                }
            }
            return false;
        }

        for _ in 0..budget {
            if self.next >= self.queue.len() {
                break;
            }
            let chunk = self.queue[self.next];
            let mesh = mesher::build_chunk_mesh(
                self.world.as_ref().unwrap(),
                chunk,
                texture,
            );
            self.meshes.insert(chunk, mesh);
            self.next += 1;
        }

        self.next >= self.queue.len()
    }

    fn prepare_queue(&mut self) {
        let radius = self.render_distance as f32 * CHUNK_SIZE as f32 + 22.0;
        let mut queue = Vec::new();
        for cy in 0..CHUNKS_Y {
            for cx in 0..CHUNKS_X {
                for cz in 0..CHUNKS_Z {
                    let c = ivec3(cx, cy, cz);
                    let cc = c.as_vec3() * CHUNK_SIZE as f32
                        + vec3(
                            CHUNK_SIZE as f32 * 0.5,
                            CHUNK_SIZE as f32 * 0.5,
                            CHUNK_SIZE as f32 * 0.5,
                        );
                    let d = cc.distance(self.spawn);
                    if d <= radius {
                        queue.push((d, c));
                    }
                }
            }
        }
        queue.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        self.queue = queue.into_iter().map(|(_, c)| c).collect();
        self.total = self.queue.len();
    }

    fn progress(&self) -> f32 {
        if self.world.is_none() {
            let t = (get_time() - self.started_at) as f32;
            (0.05 + (t.sin() * 0.5 + 0.5) * 0.12).clamp(0.0, 1.0)
        } else if self.total > 0 {
            (self.next as f32 / self.total as f32).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    fn draw(&self) {
        let sw = screen_width();
        let sh = screen_height();
        clear_background(Color::new(0.008, 0.014, 0.026, 1.0));

        // Dark atmospheric gradient.
        let bands = 32;
        for i in 0..bands {
            let t = i as f32 / bands as f32;
            let col = Color::new(
                0.008 + t * 0.025,
                0.014 + t * 0.035,
                0.026 + t * 0.055,
                1.0,
            );
            draw_rectangle(0.0, t * sh, sw, sh / bands as f32 + 1.0, col);
        }

        // Slow breathing glow behind the title.
        let pulse = (get_time() as f32 * 0.6).sin() * 0.5 + 0.5;
        draw_circle(
            sw * 0.5,
            sh * 0.30,
            170.0 + pulse * 18.0,
            Color::new(0.12, 0.18, 0.24, 0.18),
        );
        draw_circle(
            sw * 0.5,
            sh * 0.30,
            100.0,
            Color::new(0.22, 0.28, 0.29, 0.12),
        );

        ui::centered_text("A E T H E R I A", sh * 0.30, 64.0, Color::new(0.93, 0.88, 0.72, 1.0));
        ui::centered_text(
            "MUNDOS LIBRES SIN BLOQUES",
            sh * 0.30 + 34.0,
            18.0,
            Color::new(0.62, 0.68, 0.68, 1.0),
        );

        let progress = self.progress();
        let bar_w = sw.min(620.0) * 0.8;
        let bar_x = (sw - bar_w) * 0.5;
        let bar_y = sh * 0.62;
        draw_rectangle(bar_x - 2.0, bar_y - 2.0, bar_w + 4.0, 18.0, Color::new(0.03, 0.05, 0.06, 1.0));
        draw_rectangle(bar_x, bar_y, bar_w, 14.0, Color::new(0.10, 0.13, 0.14, 1.0));
        draw_rectangle(
            bar_x,
            bar_y,
            bar_w * progress,
            14.0,
            Color::new(0.86, 0.70, 0.38, 1.0),
        );
        draw_rectangle_lines(
            bar_x - 2.0,
            bar_y - 2.0,
            bar_w + 4.0,
            18.0,
            1.0,
            Color::new(0.68, 0.58, 0.36, 0.6),
        );

        let status = if self.world.is_none() {
            "TALLANDO CONTINENTES, CUEVAS Y BOSQUES...".to_owned()
        } else {
            format!(
                "MODELANDO EL TERRENO   {}/{}",
                self.next, self.total
            )
        };
        ui::centered_text(&status, bar_y + 44.0, 16.0, Color::new(0.72, 0.75, 0.72, 1.0));
        ui::centered_text(
            self.label,
            bar_y + 68.0,
            13.0,
            Color::new(0.46, 0.52, 0.52, 1.0),
        );
        ui::centered_text(
            &format!("BUILD {}", GAME_BUILD),
            bar_y + 88.0,
            12.0,
            Color::new(0.40, 0.47, 0.47, 1.0),
        );

        ui::centered_text(
            "Todo esta hecho de densidad y luz: excava, esculpe y construye.",
            sh - 48.0,
            15.0,
            Color::new(0.44, 0.50, 0.50, 1.0),
        );
    }

    fn into_parts(
        mut self,
    ) -> (
        World,
        HashMap<IVec3, Vec<Mesh>>,
        Vec3,
        Option<SaveGame>,
    ) {
        (self.world.unwrap(), self.meshes, self.spawn, self.save.take())
    }
}

// ---------------------------------------------------------------------------
// Sky / lighting state shared by the shaders
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct SkyInfo {
    sun_dir: Vec3,
    light_dir: Vec3,
    sun_color: Vec3,
    sky_color: Vec3,
    ground_color: Vec3,
    fog_color: Vec3,
    zenith: Vec3,
    horizon: Vec3,
    night: f32,
    underwater: bool,
}

fn sky_info(settings: &Settings, world: &World, eye: Vec3) -> SkyInfo {
    let a = (settings.time_hours - 6.0) / 24.0 * std::f32::consts::TAU;
    let sun_dir = vec3(a.cos(), a.sin(), 0.26).normalize();
    let day = world::smoothstep(-0.06, 0.24, sun_dir.y);
    let twilight = world::smoothstep(-0.36, 0.01, sun_dir.y)
        * (1.0 - world::smoothstep(0.02, 0.38, sun_dir.y));
    let night = 1.0 - day;

    let day_zenith = vec3(0.095, 0.225, 0.50);
    let night_zenith = vec3(0.006, 0.012, 0.032);
    let sunset_zenith = vec3(0.16, 0.11, 0.25);
    let day_horizon = vec3(0.56, 0.72, 0.92);
    let night_horizon = vec3(0.018, 0.030, 0.065);
    let sunset_horizon = vec3(0.95, 0.38, 0.15);

    let mut zenith = night_zenith.lerp(day_zenith, day);
    zenith = zenith.lerp(sunset_zenith, twilight * 0.60);
    let mut horizon = night_horizon.lerp(day_horizon, day);
    horizon = horizon.lerp(sunset_horizon, twilight * 0.75);

    let warm = vec3(1.0, 0.56, 0.22);
    let white = vec3(1.0, 0.96, 0.87);
    let sun_tint = warm.lerp(white, day);
    let mut sun_color = sun_tint * (0.16 + day * 0.92);
    let light_dir = if sun_dir.y > -0.02 {
        sun_dir
    } else {
        sun_color = vec3(0.075, 0.11, 0.21);
        -sun_dir
    };

    let underwater = world.is_submerged(eye, world.params.sea_level);
    let mut fog_color = horizon * 0.70 + sun_color * 0.03;
    let mut sky_color = zenith * 0.80 + horizon * 0.09 + vec3(0.006, 0.008, 0.012);
    let mut ground_color = vec3(0.050, 0.040, 0.028) * (0.30 + day * 0.75);
    if underwater {
        fog_color = vec3(0.015, 0.085, 0.105);
        sky_color = vec3(0.02, 0.10, 0.12);
        ground_color = vec3(0.01, 0.045, 0.055);
    }

    SkyInfo {
        sun_dir,
        light_dir,
        sun_color,
        sky_color,
        ground_color,
        fog_color,
        zenith,
        horizon,
        night,
        underwater,
    }
}

// ---------------------------------------------------------------------------
// Water effects (splashes and leaks)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Particle {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    max_life: f32,
    size: f32,
    color: Color,
    /// Height where the droplet produces a splash and dies.
    floor: f32,
    splash: bool,
}

struct Waterfall {
    x: f32,
    z: f32,
    top: f32,
    bottom: f32,
    life: f32,
    max_life: f32,
    acc: f32,
}

// ---------------------------------------------------------------------------
// Build pieces
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum BuildTool {
    Sphere,
    Block,
    Slab,
    Stairs,
    Roof,
    Wall,
    Floor,
    Water,
    Lava,
    Tree,
}

impl BuildTool {
    fn label(self) -> &'static str {
        match self {
            BuildTool::Sphere => "Pincel",
            BuildTool::Block => "Bloque",
            BuildTool::Slab => "Losa",
            BuildTool::Stairs => "Escalera",
            BuildTool::Roof => "Tejado",
            BuildTool::Wall => "Pared",
            BuildTool::Floor => "Piso",
            BuildTool::Water => "Cubeta de agua",
            BuildTool::Lava => "Cubeta de lava",
            BuildTool::Tree => "Arbol",
        }
    }

    fn is_fluid(self) -> bool {
        matches!(self, BuildTool::Water | BuildTool::Lava)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FluidKind {
    Water,
    Lava,
}

// ---------------------------------------------------------------------------
// Local heightfield fluid simulation (water and lava buckets)
// ---------------------------------------------------------------------------

const SIM_N: usize = 96;
const SIM_CELL: f32 = 0.25;

/// Depth in metres for a finite volume spread over `cells` simulation cells.
/// Kept separate from `FluidSim` so the unit conversion is testable without a
/// GPU texture.
fn fluid_depth(total_volume: f32, cells: usize) -> f32 {
    total_volume / (cells as f32 * SIM_CELL * SIM_CELL)
}

struct FluidSim {
    kind: FluidKind,
    ox: f32,
    oz: f32,
    depth: Vec<f32>,
    floor: Vec<f32>,
    active: Vec<bool>,
    mesh: Mesh,
    dirty: bool,
}

impl FluidSim {
    fn new(target: Vec3, texture: &Texture2D, kind: FluidKind) -> Self {
        let span = SIM_N as f32 * SIM_CELL;
        let ox = (target.x - span * 0.5).clamp(0.0, WORLD_X as f32 - span);
        let oz = (target.z - span * 0.5).clamp(0.0, WORLD_Z as f32 - span);
        let mut sim = Self {
            kind,
            ox,
            oz,
            depth: vec![0.0; SIM_N * SIM_N],
            floor: vec![f32::NAN; SIM_N * SIM_N],
            active: vec![false; SIM_N * SIM_N],
            mesh: Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                texture: Some(texture.clone()),
            },
            dirty: true,
        };
        let volume = match kind {
            FluidKind::Water => WATER_POUR_VOLUME,
            FluidKind::Lava => LAVA_POUR_VOLUME,
        };
        sim.add_fluid(target, volume);
        sim
    }

    fn min_depth(&self) -> f32 {
        match self.kind {
            FluidKind::Water => 0.025,
            FluidKind::Lava => 0.040,
        }
    }

    fn contains(&self, p: Vec3) -> bool {
        let span = SIM_N as f32 * SIM_CELL;
        p.x >= self.ox + 0.5
            && p.z >= self.oz + 0.5
            && p.x <= self.ox + span - 0.5
            && p.z <= self.oz + span - 0.5
    }

    fn bounds(&self) -> (f32, f32, f32, f32) {
        let span = SIM_N as f32 * SIM_CELL;
        (self.ox, self.oz, self.ox + span, self.oz + span)
    }

    fn depth_at_world(&self, x: f32, z: f32) -> f32 {
        let fx = (x - self.ox) / SIM_CELL;
        let fz = (z - self.oz) / SIM_CELL;
        if fx < 0.0 || fz < 0.0 || fx >= SIM_N as f32 || fz >= SIM_N as f32 {
            return 0.0;
        }
        self.depth[fz as usize * SIM_N + fx as usize]
    }

    fn surface_at_world(&self, x: f32, z: f32) -> Option<f32> {
        let fx = (x - self.ox) / SIM_CELL;
        let fz = (z - self.oz) / SIM_CELL;
        if fx < 0.0 || fz < 0.0 || fx >= SIM_N as f32 || fz >= SIM_N as f32 {
            return None;
        }
        let i = fz as usize * SIM_N + fx as usize;
        if self.depth[i] > 0.004 && !self.floor[i].is_nan() {
            Some(self.floor[i] + self.depth[i])
        } else {
            None
        }
    }

    /// Local water that sits at/below the sea level in a naturally wet column
    /// is already part of the sea. Removing it avoids two overlapping water
    /// sheets and odd edges where a bucket meets the ocean/river.
    fn merge_natural(&mut self, world: &World, sea: f32) -> bool {
        let mut changed = false;
        for i in 0..SIM_N * SIM_N {
            if self.depth[i] <= 0.004 {
                continue;
            }
            let x = i % SIM_N;
            let z = i / SIM_N;
            let wx = self.ox + (x as f32 + 0.5) * SIM_CELL;
            let wz = self.oz + (z as f32 + 0.5) * SIM_CELL;
            if !world.is_wet_column(wx, wz) {
                continue;
            }
            self.ensure_floor(world, i);
            if self.floor[i] + self.depth[i] <= sea + 0.08 {
                self.depth[i] = 0.0;
                self.active[i] = false;
                changed = true;
            }
        }
        if changed {
            self.dirty = true;
        }
        changed
    }

    fn remove_at(&mut self, pos: Vec3, radius: f32) {
        let r2 = radius * radius;
        let x0 = (((pos.x - radius - self.ox) / SIM_CELL).floor() as i32).max(0);
        let x1 = (((pos.x + radius - self.ox) / SIM_CELL).ceil() as i32)
            .min(SIM_N as i32 - 1);
        let z0 = (((pos.z - radius - self.oz) / SIM_CELL).floor() as i32).max(0);
        let z1 = (((pos.z + radius - self.oz) / SIM_CELL).ceil() as i32)
            .min(SIM_N as i32 - 1);
        for z in z0..=z1 {
            for x in x0..=x1 {
                let wx = self.ox + (x as f32 + 0.5) * SIM_CELL;
                let wz = self.oz + (z as f32 + 0.5) * SIM_CELL;
                let d2 = (wx - pos.x).powi(2) + (wz - pos.z).powi(2);
                if d2 <= r2 {
                    let i = z as usize * SIM_N + x as usize;
                    self.depth[i] = 0.0;
                    self.active[i] = false;
                }
            }
        }
        self.dirty = true;
    }

    fn add_fluid(&mut self, target: Vec3, total_volume: f32) {
        let r = match self.kind {
            FluidKind::Water => 0.80f32,
            FluidKind::Lava => 0.70f32,
        };
        // Distribute a finite bucket volume over the pour footprint instead of
        // adding the same depth to every cell (which created an effectively
        // infinite source).
        let mut cells = 0usize;
        for z in 0..SIM_N {
            for x in 0..SIM_N {
                let cx = self.ox + (x as f32 + 0.5) * SIM_CELL;
                let cz = self.oz + (z as f32 + 0.5) * SIM_CELL;
                let d2 = (cx - target.x).powi(2) + (cz - target.z).powi(2);
                if d2 <= r * r {
                    cells += 1;
                }
            }
        }
        if cells == 0 {
            return;
        }
        // depth is metres per cell, so the volume has to be divided by the
        // actual footprint area (cells * cell_area), not just by the number of
        // cells. The old version produced a volume `cell_area` times smaller
        // and the water ended up as a 3 cm film.
        let per_cell = fluid_depth(total_volume, cells);
        for z in 0..SIM_N {
            for x in 0..SIM_N {
                let cx = self.ox + (x as f32 + 0.5) * SIM_CELL;
                let cz = self.oz + (z as f32 + 0.5) * SIM_CELL;
                let d2 = (cx - target.x).powi(2) + (cz - target.z).powi(2);
                if d2 <= r * r {
                    let i = z * SIM_N + x;
                    self.depth[i] += per_cell;
                    self.active[i] = true;
                }
            }
        }
        self.dirty = true;
    }

    fn volume(&self) -> f32 {
        self.depth.iter().sum::<f32>() * SIM_CELL * SIM_CELL
    }

    /// Remove exactly `volume` cubic metres, lowering the whole pool
    /// proportionally so its shape is preserved. Returns false (and changes
    /// nothing) when the pool does not hold enough water for a full charge.
    fn take_volume(&mut self, volume: f32) -> bool {
        let total = self.volume();
        if total + 1.0e-4 < volume {
            return false;
        }
        let keep = ((total - volume) / total).clamp(0.0, 1.0);
        for i in 0..SIM_N * SIM_N {
            self.depth[i] *= keep;
            if self.depth[i] <= 0.004 {
                self.depth[i] = 0.0;
                self.active[i] = false;
            }
        }
        self.dirty = true;
        true
    }

    fn ensure_floor(&mut self, world: &World, i: usize) {
        if !self.floor[i].is_nan() {
            return;
        }
        let x = i % SIM_N;
        let z = i / SIM_N;
        let wx = self.ox + (x as f32 + 0.5) * SIM_CELL;
        let wz = self.oz + (z as f32 + 0.5) * SIM_CELL;
        let step = 0.5f32;
        let mut y = WORLD_Y as f32 - 2.0;
        let mut solid = None;
        while y > 0.5 {
            if world.density_at(vec3(wx, y, wz)) > 0.0 {
                solid = Some(y);
                break;
            }
            y -= step;
        }
        if let Some(mut lo) = solid {
            let mut hi = (lo + step).min(WORLD_Y as f32 - 1.0);
            for _ in 0..7 {
                let mid = (lo + hi) * 0.5;
                if world.density_at(vec3(wx, mid, wz)) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            self.floor[i] = hi + 0.02;
        } else {
            self.floor[i] = 1.0;
        }
    }

    fn invalidate(&mut self, min: Vec3, max: Vec3) {
        let span = SIM_N as f32 * SIM_CELL;
        if max.x < self.ox
            || min.x > self.ox + span
            || max.z < self.oz
            || min.z > self.oz + span
        {
            return;
        }
        let x0 = (((min.x - self.ox) / SIM_CELL).floor() as i32 - 2).max(0) as usize;
        let x1 = (((max.x - self.ox) / SIM_CELL).ceil() as i32 + 2)
            .min(SIM_N as i32 - 1) as usize;
        let z0 = (((min.z - self.oz) / SIM_CELL).floor() as i32 - 2).max(0) as usize;
        let z1 = (((max.z - self.oz) / SIM_CELL).ceil() as i32 + 2)
            .min(SIM_N as i32 - 1) as usize;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let i = z * SIM_N + x;
                self.floor[i] = f32::NAN;
                if self.depth[i] > 0.0 {
                    self.active[i] = true;
                }
            }
        }
        self.dirty = true;
    }

    fn step(&mut self, world: &World, texture: &Texture2D, dt: f32) {
        let (iters, flow_rate, out_factor, max_flow, budget_factor, min_depth) =
            match self.kind {
                FluidKind::Water => (
                    (dt * 30.0).clamp(1.0, 3.0) as usize,
                    0.36,
                    0.30,
                    0.22,
                    0.55,
                    self.min_depth(),
                ),
                FluidKind::Lava => (
                    (dt * 15.0).clamp(1.0, 2.0) as usize,
                    0.14,
                    0.22,
                    0.09,
                    0.35,
                    self.min_depth(),
                ),
            };
        let mut any = false;
        // Water that leaves the simulated patch or falls into a hole in the world
        // is lost: edge cells drain, and cells with no solid floor below them
        // drain fast. Nothing is created, so the total volume only goes down.
        let drain_edge = 0.9 * dt;
        let drain_void = 6.0 * dt;
        for i in 0..SIM_N * SIM_N {
            if self.depth[i] <= 0.0 {
                continue;
            }
            let x = i % SIM_N;
            let z = i / SIM_N;
            let edge = x == 0 || z == 0 || x + 1 == SIM_N || z + 1 == SIM_N;
            self.ensure_floor(world, i);
            let void = self.floor[i] < 1.5;
            let loss = if void {
                drain_void
            } else if edge {
                drain_edge
            } else {
                0.0
            };
            if loss > 0.0 {
                self.depth[i] = (self.depth[i] * (1.0 - loss)).max(0.0);
                self.active[i] = true;
                any = true;
                if self.depth[i] <= 0.004 {
                    self.depth[i] = 0.0;
                    self.active[i] = false;
                }
            }
        }
        for _ in 0..iters {
            let mut changed = false;
            for i in 0..SIM_N * SIM_N {
                // A finite bucket pour can be thinner than min_depth in every
                // cell. It must still get a valid floor or its mesh vertices
                // become NaN and the water is invisible.
                if self.depth[i] > 0.004 && self.floor[i].is_nan() {
                    self.ensure_floor(world, i);
                }
                // Thin films (below the old min_depth) must still spread: a hard
                // threshold stopped the water as a visible square-cell "mosaic".
                if !self.active[i] || self.depth[i] <= 0.004 {
                    continue;
                }
                let x = i % SIM_N;
                let z = i / SIM_N;
                let surf = self.floor[i] + self.depth[i];
                let mut budget = self.depth[i] * budget_factor;
                let neighbours = [
                    (x.wrapping_sub(1), z, x > 0),
                    (x + 1, z, x + 1 < SIM_N),
                    (x, z.wrapping_sub(1), z > 0),
                    (x, z + 1, z + 1 < SIM_N),
                ];
                for (nx, nz, ok) in neighbours {
                    if !ok || budget <= 0.0 {
                        continue;
                    }
                    let ni = nz * SIM_N + nx;
                    self.ensure_floor(world, ni);
                    let ns = self.floor[ni] + self.depth[ni];
                    let diff = surf - ns;
                    if diff <= 0.008 {
                        continue;
                    }
                    let flow = (diff * flow_rate)
                        .min(self.depth[i] * out_factor)
                        .min(budget)
                        .min(max_flow);
                    if flow <= 0.0002 {
                        continue;
                    }
                    self.depth[i] -= flow;
                    self.depth[ni] += flow;
                    self.active[ni] = true;
                    budget -= flow;
                    changed = true;
                    any = true;
                }
                if self.depth[i] < min_depth * 0.5 {
                    self.active[i] = false;
                }
            }
            if !changed {
                break;
            }
        }
        if any || self.dirty {
            self.rebuild_mesh(texture);
            self.dirty = false;
        }
    }

    /// Ledges where a wet cell spills into a dry, much lower neighbour. The
    /// renderer draws a curtain there and the game emits falling droplets.
    fn flow_drops(&self) -> Vec<(f32, f32, f32, f32)> {
        let n = SIM_N;
        let mut out = Vec::new();
        for z in 0..n {
            for x in 0..n {
                let i = z * n + x;
                if self.depth[i] <= 0.06 || self.floor[i].is_nan() {
                    continue;
                }
                let surf = self.floor[i] + self.depth[i];
                let neighbours = [
                    (x.wrapping_sub(1), z, x > 0),
                    (x + 1, z, x + 1 < n),
                    (x, z.wrapping_sub(1), z > 0),
                    (x, z + 1, z + 1 < n),
                ];
                for (nx, nz, ok) in neighbours {
                    if !ok {
                        continue;
                    }
                    let ni = nz * n + nx;
                    if self.depth[ni] > 0.02 || self.floor[ni].is_nan() {
                        continue;
                    }
                    let drop = self.floor[i] - self.floor[ni];
                    if drop > 0.45 && surf - self.floor[ni] > 0.55 {
                        let wx = self.ox + (nx as f32 + 0.5) * SIM_CELL;
                        let wz = self.oz + (nz as f32 + 0.5) * SIM_CELL;
                        out.push((wx, wz, surf, self.floor[ni] + 0.02));
                        if out.len() >= 12 {
                            return out;
                        }
                    }
                }
            }
        }
        out
    }

    fn rebuild_mesh(&mut self, texture: &Texture2D) {
        let n = SIM_N;
        let stride = n + 1;
        // Smoothed depth (3x3 box, dry outside the grid). The rendered shoreline
        // follows this field instead of the 25 cm cell grid, which is what made
        // square "tiles" at the edge of every pool.
        let mut ds = vec![0.0f32; n * n];
        for z in 0..n {
            for x in 0..n {
                let mut acc = 0.0f32;
                for dz in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let cx = x as i32 + dx;
                        let cz = z as i32 + dz;
                        if cx >= 0 && cz >= 0 && cx < n as i32 && cz < n as i32 {
                            acc += self.depth[cz as usize * n + cx as usize];
                        }
                    }
                }
                ds[z * n + x] = acc / 9.0;
            }
        }
        // Per-corner depth and height. A corner's height is the mean surface of
        // the wet cells that touch it; corners with no wet neighbour fall back to
        // a neighbouring cell's floor. Corners with no height at all emit nothing.
        let mut csum = vec![0.0f32; stride * stride];
        let mut ccount = vec![0u32; stride * stride];
        let mut cdepth = vec![0.0f32; stride * stride];
        let mut cfloor = vec![f32::NAN; stride * stride];
        let mut wet_cells = 0usize;
        let mut surface_sum = 0.0f32;
        let mut surface_min = f32::MAX;
        let mut surface_max = f32::MIN;
        for z in 0..n {
            for x in 0..n {
                let i = z * n + x;
                if self.depth[i] > 0.004 && !self.floor[i].is_nan() {
                    let s = self.floor[i] + self.depth[i];
                    wet_cells += 1;
                    surface_sum += s;
                    surface_min = surface_min.min(s);
                    surface_max = surface_max.max(s);
                }
                for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let ci = (z + dz) * stride + (x + dx);
                    if self.depth[i] > 0.004 && !self.floor[i].is_nan() {
                        csum[ci] += self.floor[i] + self.depth[i];
                        ccount[ci] += 1;
                    }
                    if cfloor[ci].is_nan() && !self.floor[i].is_nan() {
                        cfloor[ci] = self.floor[i];
                    }
                }
            }
        }
        for z in 0..=n {
            for x in 0..=n {
                let mut acc = 0.0f32;
                let mut cnt = 0u32;
                for dz in [-1i32, 0] {
                    for dx in [-1i32, 0] {
                        let cx = x as i32 + dx;
                        let cz = z as i32 + dz;
                        if cx >= 0 && cz >= 0 && cx < n as i32 && cz < n as i32 {
                            acc += ds[cz as usize * n + cx as usize];
                            cnt += 1;
                        }
                    }
                }
                cdepth[z * stride + x] = if cnt > 0 { acc / cnt as f32 } else { 0.0 };
            }
        }
        // A settled pool is level. Only collapse sub-decimetre noise; a wider
        // level lifted sloped water under or above the terrain.
        let flat_level = if wet_cells > 0 && surface_max - surface_min < 0.08 {
            Some(surface_sum / wet_cells as f32)
        } else {
            None
        };
        let corner_h = |x: usize, z: usize| -> Option<f32> {
            let ci = z * stride + x;
            if let Some(level) = flat_level {
                if ccount[ci] > 0 {
                    return Some(level);
                }
            }
            if ccount[ci] > 0 {
                return Some(csum[ci] / ccount[ci] as f32);
            }
            if !cfloor[ci].is_nan() {
                return Some(cfloor[ci]);
            }
            None
        };
        let (color, base_alpha, edge_lo, edge_hi) = match self.kind {
            FluidKind::Water => ([150, 205, 215, 255], 0.92f32, 0.003f32, 0.07f32),
            FluidKind::Lava => ([255, 110, 25, 255], 1.0f32, 0.003f32, 0.10f32),
        };
        let min_alpha = match self.kind {
            FluidKind::Water => 0.0f32,
            FluidKind::Lava => 0.55f32,
        };
        // Alpha from the smoothed depth: 0 on dry ground, rising smoothly to the
        // full film. The shoreline is a gradient, not a cell-shaped edge.
        let calpha = |x: usize, z: usize| -> u8 {
            let t = ((cdepth[z * stride + x] - edge_lo) / (edge_hi - edge_lo)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            let a = base_alpha * (min_alpha + (1.0 - min_alpha) * t);
            (a.clamp(0.0, 1.0) * 255.0) as u8
        };
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u16> = Vec::new();
        for z in 0..n {
            for x in 0..n {
                let i = z * n + x;
                if ds[i] <= 0.0005 && self.depth[i] <= 0.004 {
                    continue;
                }
                let x0 = self.ox + x as f32 * SIM_CELL;
                let x1 = x0 + SIM_CELL;
                let z0 = self.oz + z as f32 * SIM_CELL;
                let z1 = z0 + SIM_CELL;
                let (Some(h00), Some(h10), Some(h01), Some(h11)) = (
                    corner_h(x, z),
                    corner_h(x + 1, z),
                    corner_h(x, z + 1),
                    corner_h(x + 1, z + 1),
                ) else {
                    continue;
                };
                let a00 = calpha(x, z);
                let a10 = calpha(x + 1, z);
                let a01 = calpha(x, z + 1);
                let a11 = calpha(x + 1, z + 1);
                if a00.max(a10).max(a01).max(a11) == 0 {
                    continue;
                }
                let start = vertices.len();
                add_quad(
                    &mut vertices,
                    &mut indices,
                    [
                        vec3(x0, h00, z0),
                        vec3(x1, h10, z0),
                        vec3(x1, h11, z1),
                        vec3(x0, h01, z1),
                    ],
                    vec3(0.0, 1.0, 0.0),
                    color,
                    0.0,
                );
                if vertices.len() >= start + 4 {
                    for (k, a) in [a00, a10, a11, a01].iter().enumerate() {
                        vertices[start + k].color[3] = *a;
                    }
                }
                // Side walls only where the film is thick and a neighbour is dry.
                if self.depth[i] <= 0.04 {
                    continue;
                }
                let neighbours = [
                    (x.wrapping_sub(1), z, x > 0, vec3(-1.0, 0.0, 0.0)),
                    (x + 1, z, x + 1 < n, vec3(1.0, 0.0, 0.0)),
                    (x, z.wrapping_sub(1), z > 0, vec3(0.0, 0.0, -1.0)),
                    (x, z + 1, z + 1 < n, vec3(0.0, 0.0, 1.0)),
                ];
                for (nx, nz, ok, normal) in neighbours {
                    let wet = ok && self.depth[nz * n + nx] > 0.004;
                    if wet {
                        continue;
                    }
                    let mut bottom = self.floor[i] - 0.30;
                    if ok {
                        let nf = self.floor[nz * n + nx];
                        if !nf.is_nan() && nf + 0.02 < bottom {
                            bottom = nf + 0.02;
                        }
                    }
                    let q = match (nx, nz) {
                        (_, _) if normal.x < 0.0 => [
                            vec3(x0, h00, z0),
                            vec3(x0, bottom, z0),
                            vec3(x0, bottom, z1),
                            vec3(x0, h01, z1),
                        ],
                        (_, _) if normal.x > 0.0 => [
                            vec3(x1, h10, z0),
                            vec3(x1, h11, z1),
                            vec3(x1, bottom, z1),
                            vec3(x1, bottom, z0),
                        ],
                        (_, _) if normal.z < 0.0 => [
                            vec3(x0, h00, z0),
                            vec3(x1, h10, z0),
                            vec3(x1, bottom, z0),
                            vec3(x0, bottom, z0),
                        ],
                        _ => [
                            vec3(x0, h01, z1),
                            vec3(x0, bottom, z1),
                            vec3(x1, bottom, z1),
                            vec3(x1, h11, z1),
                        ],
                    };
                    let side_alpha = if normal.x < 0.0 {
                        [a00, 0, 0, a01]
                    } else if normal.x > 0.0 {
                        [a10, a11, 0, 0]
                    } else if normal.z < 0.0 {
                        [a00, a10, 0, 0]
                    } else {
                        [a01, 0, 0, a11]
                    };
                    let start = vertices.len();
                    add_quad(&mut vertices, &mut indices, q, normal, color, 0.0);
                    if vertices.len() >= start + 4 {
                        for (k, a) in side_alpha.iter().enumerate() {
                            vertices[start + k].color[3] = *a;
                        }
                    }
                }
            }
        }
        self.mesh = Mesh {
            vertices,
            indices,
            texture: Some(texture.clone()),
        };
    }
}

#[derive(Clone, Copy)]
struct Structure {
    center: Vec3,
    /// Half extents in the piece's local space (before yaw).
    half: Vec3,
    yaw: f32,
    substance: Substance,
    shape: PieceShape,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PieceShape {
    Box,
    /// Triangular prism used for roofs and ramps.
    Wedge,
    /// Four-step block, used for stairs.
    Stairs,
}

#[derive(Clone, Copy)]
enum EditAction {
    Placed,
    Removed(Structure),
}

#[derive(Clone, Copy)]
struct StructureHit {
    index: usize,
    point: Vec3,
    normal: Vec3,
    distance: f32,
    substance: Substance,
}

impl StructureHit {
    fn as_ray_hit(self) -> world::RayHit {
        world::RayHit {
            point: self.point,
            normal: self.normal,
            substance: self.substance,
            distance: self.distance,
        }
    }
}

#[inline]
fn rotate_y(p: Vec3, yaw: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    vec3(p.x * c - p.z * s, p.y, p.x * s + p.z * c)
}

fn add_quad(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    q: [Vec3; 4],
    normal: Vec3,
    color: [u8; 4],
    mat: f32,
) {
    if vertices.len() + 4 > 60_000 {
        return;
    }
    let base = vertices.len() as u16;
    for p in q {
        vertices.push(Vertex {
            position: p,
            uv: vec2(0.0, 0.0),
            color,
            normal: vec4(normal.x, normal.y, normal.z, mat),
        });
    }
    let face = (q[1] - q[0]).cross(q[2] - q[0]);
    if face.dot(normal) >= 0.0 {
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    } else {
        indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// Fullscreen quad used by the bloom/composite passes.
fn screen_quad(w: f32, h: f32) -> Mesh {
    let mut vertices = Vec::with_capacity(4);
    let mut indices = Vec::with_capacity(6);
    for (x, y, u, v) in [
        (0.0, 0.0, 0.0, 0.0),
        (w, 0.0, 1.0, 0.0),
        (w, h, 1.0, 1.0),
        (0.0, h, 0.0, 1.0),
    ] {
        vertices.push(Vertex {
            position: vec3(x, y, 0.0),
            uv: vec2(u, v),
            color: [255, 255, 255, 255],
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        });
    }
    indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// Material id used when drawing a built piece.
fn piece_material(substance: Substance) -> f32 {
    // Built wood uses its own material id (11) so the shader can draw real
    // planks and seams; trees keep id 7 and stay bark-like.
    if substance == Substance::Wood {
        11.0
    } else {
        substance.id() as f32
    }
}

/// Vertex colour for a built face, with a gentle per-face shade.
fn piece_color(substance: Substance, shade: f32) -> [u8; 4] {
    let tint = substance.base_color() * 1.10 * shade;
    [
        (tint.x.clamp(0.0, 1.0) * 255.0) as u8,
        (tint.y.clamp(0.0, 1.0) * 255.0) as u8,
        (tint.z.clamp(0.0, 1.0) * 255.0) as u8,
        255,
    ]
}

fn push_box(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    center: Vec3,
    half: Vec3,
    yaw: f32,
    substance: Substance,
) {
    // Chamfered edges: 2 cm of bevel catch the light and make stacked blocks
    // read as crafted pieces instead of perfect Lego cubes. Thin pieces get a
    // smaller effective bevel because the inset is clamped per axis.
    let bevel = 0.018f32;
    let insets = [
        (bevel / half.x).clamp(0.0, 0.42),
        (bevel / half.y).clamp(0.0, 0.42),
        (bevel / half.z).clamp(0.0, 0.42),
    ];
    let mat = piece_material(substance);
    let p = |c: [f32; 3]| {
        center + rotate_y(
            vec3(c[0] * half.x, c[1] * half.y, c[2] * half.z),
            yaw,
        )
    };
    let n = |c: [f32; 3]| rotate_y(vec3(c[0], c[1], c[2]).normalize_or_zero(), yaw);

    // Six inset faces.
    for axis in 0..3usize {
        let (a1, a2) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let u1 = 1.0 - insets[a1];
        let u2 = 1.0 - insets[a2];
        for sign in [-1.0f32, 1.0] {
            let mut q = [Vec3::ZERO; 4];
            for (k, (s1, s2)) in
                [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                    .iter()
                    .enumerate()
            {
                let mut c = [0.0f32; 3];
                c[axis] = sign;
                c[a1] = s1 * u1;
                c[a2] = s2 * u2;
                q[k] = p(c);
            }
            let mut nc = [0.0f32; 3];
            nc[axis] = sign;
            let shade = if axis == 1 {
                if sign > 0.0 { 1.04 } else { 0.80 }
            } else {
                0.96
            };
            add_quad(
                vertices,
                indices,
                q,
                n(nc),
                piece_color(substance, shade),
                mat,
            );
        }
    }

    // Twelve edge chamfers.
    for (a, b) in [(0usize, 1usize), (0, 2), (1, 2)] {
        let c = 3 - a - b;
        let ua = 1.0 - insets[a];
        let ub = 1.0 - insets[b];
        let uc = 1.0 - insets[c];
        for sa in [-1.0f32, 1.0] {
            for sb in [-1.0f32, 1.0] {
                let a_minus = {
                    let mut v = [0.0f32; 3];
                    v[a] = sa;
                    v[b] = sb * ub;
                    v[c] = -uc;
                    p(v)
                };
                let a_plus = {
                    let mut v = [0.0f32; 3];
                    v[a] = sa;
                    v[b] = sb * ub;
                    v[c] = uc;
                    p(v)
                };
                let b_minus = {
                    let mut v = [0.0f32; 3];
                    v[a] = sa * ua;
                    v[b] = sb;
                    v[c] = -uc;
                    p(v)
                };
                let b_plus = {
                    let mut v = [0.0f32; 3];
                    v[a] = sa * ua;
                    v[b] = sb;
                    v[c] = uc;
                    p(v)
                };
                let mut nc = [0.0f32; 3];
                nc[a] = sa;
                nc[b] = sb;
                add_quad(
                    vertices,
                    indices,
                    [a_minus, a_plus, b_plus, b_minus],
                    n(nc),
                    piece_color(substance, 0.90),
                    mat,
                );
            }
        }
    }

    // Eight corner triangles.
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            for sz in [-1.0f32, 1.0] {
                let px = p([sx, sy * (1.0 - insets[1]), sz * (1.0 - insets[2])]);
                let py = p([sx * (1.0 - insets[0]), sy, sz * (1.0 - insets[2])]);
                let pz = p([sx * (1.0 - insets[0]), sy * (1.0 - insets[1]), sz]);
                add_tri(
                    vertices,
                    indices,
                    [px, py, pz],
                    n([sx, sy, sz]),
                    piece_color(substance, 0.86),
                    mat,
                );
            }
        }
    }
}
fn add_tri(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    tri: [Vec3; 3],
    normal: Vec3,
    color: [u8; 4],
    mat: f32,
) {
    if vertices.len() + 3 > 60_000 {
        return;
    }
    let base = vertices.len() as u16;
    for p in tri {
        vertices.push(Vertex {
            position: p,
            uv: vec2(0.0, 0.0),
            color,
            normal: vec4(normal.x, normal.y, normal.z, mat),
        });
    }
    let face = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
    if face.dot(normal) >= 0.0 {
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    } else {
        indices.extend_from_slice(&[base, base + 2, base + 1]);
    }
}

/// Triangular prism: full height at -Z, tapering to the floor at +Z. Two of
/// these mirrored make a gabled roof; rotating with R aims the slope.
fn push_wedge(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    center: Vec3,
    half: Vec3,
    yaw: f32,
    substance: Substance,
) {
    let mat = piece_material(substance);
    let p = |sx: f32, sy: f32, sz: f32| {
        center + rotate_y(vec3(sx * half.x, sy * half.y, sz * half.z), yaw)
    };
    let n = |nx: f32, ny: f32, nz: f32| rotate_y(vec3(nx, ny, nz), yaw);

    let b0 = p(-1.0, -1.0, -1.0);
    let b1 = p(1.0, -1.0, -1.0);
    let b2 = p(1.0, -1.0, 1.0);
    let b3 = p(-1.0, -1.0, 1.0);
    let t0 = p(-1.0, 1.0, -1.0);
    let t1 = p(1.0, 1.0, -1.0);

    // Bottom.
    add_quad(
        vertices,
        indices,
        [b0, b1, b2, b3],
        n(0.0, -1.0, 0.0),
        piece_color(substance, 0.80),
        mat,
    );
    // Vertical back face.
    add_quad(
        vertices,
        indices,
        [b0, b1, t1, t0],
        n(0.0, 0.0, -1.0),
        piece_color(substance, 0.96),
        mat,
    );
    // Sloped roof plane.
    let slope = n(0.0, half.z, half.y).normalize_or_zero();
    add_quad(
        vertices,
        indices,
        [t0, t1, b2, b3],
        slope,
        piece_color(substance, 1.08),
        mat,
    );
    // Two triangular sides.
    add_tri(
        vertices,
        indices,
        [b0, t0, b3],
        n(-1.0, 0.0, 0.0),
        piece_color(substance, 0.90),
        mat,
    );
    add_tri(
        vertices,
        indices,
        [b1, b2, t1],
        n(1.0, 0.0, 0.0),
        piece_color(substance, 0.94),
        mat,
    );
}

/// Four-step stair block ascending toward +Z. The collision boxes in
/// `colliders_for` mirror these steps so the player can actually walk up.
fn push_stairs(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    center: Vec3,
    half: Vec3,
    yaw: f32,
    substance: Substance,
) {
    let mat = piece_material(substance);
    let p = |c: [f32; 3]| {
        center + rotate_y(
            vec3(c[0] * half.x, c[1] * half.y, c[2] * half.z),
            yaw,
        )
    };
    let n = |c: [f32; 3]| rotate_y(vec3(c[0], c[1], c[2]).normalize_or_zero(), yaw);
    let steps = 4usize;
    let step = 2.0f32 / steps as f32;

    add_quad(
        vertices,
        indices,
        [
            p([-1.0, -1.0, -1.0]),
            p([1.0, -1.0, -1.0]),
            p([1.0, -1.0, 1.0]),
            p([-1.0, -1.0, 1.0]),
        ],
        n([0.0, -1.0, 0.0]),
        piece_color(substance, 0.80),
        mat,
    );

    let mut prev_top = -1.0f32;
    for i in 0..steps {
        let z0 = -1.0 + i as f32 * step;
        let z1 = z0 + step;
        let top = -1.0 + (i as f32 + 1.0) * step;
        // Tread.
        add_quad(
            vertices,
            indices,
            [
                p([-1.0, top, z0]),
                p([1.0, top, z0]),
                p([1.0, top, z1]),
                p([-1.0, top, z1]),
            ],
            n([0.0, 1.0, 0.0]),
            piece_color(substance, 1.04),
            mat,
        );
        // Riser (faces the lower side).
        add_quad(
            vertices,
            indices,
            [
                p([-1.0, prev_top, z0]),
                p([1.0, prev_top, z0]),
                p([1.0, top, z0]),
                p([-1.0, top, z0]),
            ],
            n([0.0, 0.0, -1.0]),
            piece_color(substance, 0.90),
            mat,
        );
        // Side profile, one rectangle per step (no overlaps).
        add_quad(
            vertices,
            indices,
            [
                p([-1.0, -1.0, z0]),
                p([-1.0, top, z0]),
                p([-1.0, top, z1]),
                p([-1.0, -1.0, z1]),
            ],
            n([-1.0, 0.0, 0.0]),
            piece_color(substance, 0.92),
            mat,
        );
        add_quad(
            vertices,
            indices,
            [
                p([1.0, -1.0, z0]),
                p([1.0, -1.0, z1]),
                p([1.0, top, z1]),
                p([1.0, top, z0]),
            ],
            n([1.0, 0.0, 0.0]),
            piece_color(substance, 0.95),
            mat,
        );
        prev_top = top;
    }

    // Front end of the staircase.
    add_quad(
        vertices,
        indices,
        [
            p([-1.0, -1.0, 1.0]),
            p([-1.0, 1.0, 1.0]),
            p([1.0, 1.0, 1.0]),
            p([1.0, -1.0, 1.0]),
        ],
        n([0.0, 0.0, 1.0]),
        piece_color(substance, 0.96),
        mat,
    );
}

/// Collision boxes derived from a built piece. Wedges and stairs become a
/// short flight of AABB steps so the player can walk up them with the existing
/// step-up collision instead of hitting a solid 1 m cube.
fn colliders_for(s: &Structure) -> Vec<world::BuildBox> {
    let quarter = (s.yaw / std::f32::consts::FRAC_PI_2).round() as i32;
    let swap = quarter.rem_euclid(2) == 1;
    let aabb_half =
        |local: Vec3| if swap { vec3(local.z, local.y, local.x) } else { local };

    match s.shape {
        PieceShape::Box => vec![world::BuildBox {
            center: s.center,
            half: aabb_half(s.half),
        }],
        PieceShape::Wedge => {
            let steps = 4usize;
            let step_z = 2.0 * s.half.z / steps as f32;
            let mut out = Vec::with_capacity(steps);
            for i in 0..steps {
                let t = i as f32 / steps as f32;
                let top = s.half.y * (1.0 - 2.0 * t);
                let bottom = -s.half.y;
                let cy = (top + bottom) * 0.5;
                let hy = (top - bottom) * 0.5;
                let cz = -s.half.z + (i as f32 + 0.5) * step_z;
                out.push(world::BuildBox {
                    center: s.center + rotate_y(vec3(0.0, cy, cz), s.yaw),
                    half: aabb_half(vec3(s.half.x, hy, step_z * 0.5)),
                });
            }
            out
        }
        PieceShape::Stairs => {
            let steps = 4usize;
            let step_z = 2.0 * s.half.z / steps as f32;
            let step_h = 2.0 * s.half.y / steps as f32;
            let mut out = Vec::with_capacity(steps);
            for i in 0..steps {
                let top = -s.half.y + (i as f32 + 1.0) * step_h;
                let bottom = -s.half.y;
                let cy = (top + bottom) * 0.5;
                let hy = (top - bottom) * 0.5;
                let cz = -s.half.z + (i as f32 + 0.5) * step_z;
                out.push(world::BuildBox {
                    center: s.center + rotate_y(vec3(0.0, cy, cz), s.yaw),
                    half: aabb_half(vec3(s.half.x, hy, step_z * 0.5)),
                });
            }
            out
        }
    }
}

/// Add a smooth ellipsoid to a mesh (avatar body and tree foliage).
fn push_ellipsoid(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    origin: Vec3,
    yaw: f32,
    center: Vec3,
    radii: Vec3,
    pivot: Option<Vec3>,
    swing: f32,
    color: [u8; 4],
) {
    const STACKS: usize = 12;
    const SLICES: usize = 20;
    if vertices.len() + (STACKS + 1) * (SLICES + 1) > 60_000 {
        return;
    }
    let base = vertices.len() as u16;
    for i in 0..=STACKS {
        let phi = std::f32::consts::PI * i as f32 / STACKS as f32;
        let sy = phi.cos();
        let sr = phi.sin();
        for j in 0..=SLICES {
            let theta = std::f32::consts::TAU * j as f32 / SLICES as f32;
            let unit = vec3(sr * theta.cos(), sy, sr * theta.sin());
            let mut p =
                center + vec3(unit.x * radii.x, unit.y * radii.y, unit.z * radii.z);
            let mut n = vec3(
                unit.x / radii.x,
                unit.y / radii.y,
                unit.z / radii.z,
            )
            .normalize_or_zero();
            if let Some(pv) = pivot {
                let (s, c) = swing.sin_cos();
                let d = p - pv;
                p = pv + vec3(d.x, d.y * c - d.z * s, d.y * s + d.z * c);
                n = vec3(n.x, n.y * c - n.z * s, n.y * s + n.z * c);
            }
            p = rotate_y(p, yaw) + origin;
            n = rotate_y(n, yaw);
            vertices.push(Vertex {
                position: p,
                uv: vec2(0.0, 0.0),
                color,
                normal: vec4(n.x, n.y, n.z, 1.0),
            });
        }
    }
    for i in 0..STACKS {
        for j in 0..SLICES {
            let a = base + (i * (SLICES + 1) + j) as u16;
            let b = a + 1;
            let c = a + (SLICES + 1) as u16;
            let d = c + 1;
            let pa = vertices[a as usize].position;
            let pb = vertices[b as usize].position;
            let pc = vertices[c as usize].position;
            let na = vec3(
                vertices[a as usize].normal.x,
                vertices[a as usize].normal.y,
                vertices[a as usize].normal.z,
            );
            if (pb - pa).cross(pc - pa).dot(na) >= 0.0 {
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            } else {
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
    }
}

fn push_cylinder(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    base: Vec3,
    top: Vec3,
    r0: f32,
    r1: f32,
    color: [u8; 4],
    mat: f32,
    sides: usize,
) {
    let axis = (top - base).normalize_or_zero();
    if axis.length_squared() < 0.1 {
        return;
    }
    let helper = if axis.y.abs() < 0.9 {
        vec3(0.0, 1.0, 0.0)
    } else {
        vec3(1.0, 0.0, 0.0)
    };
    let u = axis.cross(helper).normalize_or_zero();
    let w = axis.cross(u).normalize_or_zero();
    for i in 0..sides {
        let a0 = std::f32::consts::TAU * i as f32 / sides as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / sides as f32;
        let d0 = u * a0.cos() + w * a0.sin();
        let d1 = u * a1.cos() + w * a1.sin();
        let p0 = base + d0 * r0;
        let p1 = base + d1 * r0;
        let q0 = top + d0 * r1;
        let q1 = top + d1 * r1;
        let normal = (d0 + d1).normalize_or_zero();
        add_quad(
            vertices,
            indices,
            [p0, p1, q1, q0],
            normal,
            color,
            mat,
        );
    }
}

fn build_tree_mesh(tree: &world::TreeData, texture: &Texture2D) -> Mesh {
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let mut state = tree
        .seed
        .wrapping_mul(747_796_405)
        .wrapping_add(2_891_336_453)
        | 1;
    let mut rnd = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state as f32) / (u32::MAX as f32)
    };
    let u8c = |c: Vec3| {
        [
            (c.x.clamp(0.0, 1.0) * 255.0) as u8,
            (c.y.clamp(0.0, 1.0) * 255.0) as u8,
            (c.z.clamp(0.0, 1.0) * 255.0) as u8,
            255,
        ]
    };
    // Bark is a little deeper and greyer than planks.
    let wood = u8c(Substance::Wood.base_color() * 0.92);
    let leaf = Substance::Leaves.base_color();

    let base = vec3(tree.x, tree.ground - 0.5, tree.z);
    let lean = vec3((rnd() - 0.5) * 0.7, 0.0, (rnd() - 0.5) * 0.7);
    let top = vec3(tree.x, tree.ground + tree.height, tree.z) + lean;
    push_cylinder(
        &mut vertices,
        &mut indices,
        base,
        top,
        tree.radius,
        tree.radius * 0.5,
        wood,
        7.0,
        14,
    );

    let mut tips = vec![top];
    let branches = 4 + (rnd() * 2.0) as usize;
    for i in 0..branches {
        let t = 0.55 + rnd() * 0.22;
        let start = base.lerp(top, t);
        let a = std::f32::consts::TAU * i as f32 / branches as f32 + rnd() * 0.8;
        let dir = vec3(a.cos() * 0.9, 0.45 + rnd() * 0.55, a.sin() * 0.9)
            .normalize_or_zero();
        let len = 1.2 + rnd() * 1.1;
        let end = start + dir * len;
        push_cylinder(
            &mut vertices,
            &mut indices,
            start,
            end,
            tree.radius * 0.45,
            tree.radius * 0.14,
            wood,
            7.0,
            10,
        );
        tips.push(end);
    }

    for (ti, tip) in tips.iter().enumerate() {
        // Many small clusters read as leaves; a few big spheres read as a
        // plastic blob. Keep the clusters smaller and more numerous.
        let clusters = if ti == 0 { 14 } else { 9 };
        for _ in 0..clusters {
            let c = *tip
                + vec3(
                    (rnd() - 0.5) * 2.6,
                    (rnd() - 0.25) * 1.5,
                    (rnd() - 0.5) * 2.6,
                );
            let r = 0.40 + rnd() * 0.42;
            let tint = 0.72 + rnd() * 0.46;
            let bottom = u8c(leaf * tint * 1.05);
            let top = u8c(leaf * tint * 1.40);
            let base_angle = rnd() * std::f32::consts::TAU;
            // Four crossed alpha cards per cluster. The atlas leaves cut out
            // the silhouette, so foliage looks leafy instead of like a solid
            // plastic ellipsoid.
            for k in 0..4u32 {
                let angle = base_angle + k as f32 * std::f32::consts::PI / 4.0;
                let (s, cang) = angle.sin_cos();
                let dir = vec3(cang, 0.0, s);
                let side = dir * r;
                let up = vec3(0.0, r * (0.82 + rnd() * 0.22), 0.0);
                let bl = c - side;
                let br = c + side;
                let tr = c + side + up;
                let tl = c - side + up;
                let n = (dir.cross(vec3(0.0, 1.0, 0.0))
                    + vec3(0.0, 0.62, 0.0))
                .normalize_or_zero();
                if vertices.len() + 4 > 60_000 {
                    break;
                }
                let i0 = vertices.len() as u16;
                for (p, col, uv) in [
                    (bl, bottom, atlas::card_uv(13, 0.0, 1.0)),
                    (br, bottom, atlas::card_uv(13, 1.0, 1.0)),
                    (tr, top, atlas::card_uv(13, 1.0, 0.0)),
                    (tl, top, atlas::card_uv(13, 0.0, 0.0)),
                ] {
                    vertices.push(Vertex {
                        position: p,
                        uv,
                        color: col,
                        normal: vec4(n.x, n.y, n.z, 21.0),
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

fn shadow_vertex(pos: Vec3, alpha: f32) -> Vertex {
    Vertex {
        position: pos,
        uv: vec2(0.0, 0.0),
        color: [0, 0, 0, (alpha.clamp(0.0, 1.0) * 255.0) as u8],
        normal: vec4(0.0, 1.0, 0.0, 0.0),
    }
}

/// Soft contact shadows under trees and built pieces. This is not a shadow
/// map: it is a cheap grounded decal that follows the terrain height, which
/// removes the "floating object" look without an extra render pass.
fn build_shadow_mesh(
    world: &World,
    structures: &[Structure],
    tree_alive: &[bool],
    texture: &Texture2D,
) -> Mesh {
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let tau = std::f32::consts::TAU;

    for (i, tree) in world.trees.iter().enumerate() {
        if !tree_alive.get(i).copied().unwrap_or(false) {
            continue;
        }
        let ground = world.surface_height(tree.x, tree.z);
        if ground < world.params.sea_level + 0.2 {
            continue;
        }
        let radius = (1.0 + tree.radius * 2.0).clamp(1.0, 2.1);
        let segments = 18u16;
        let center = vertices.len() as u16;
        vertices.push(shadow_vertex(
            vec3(tree.x, ground + 0.045, tree.z),
            0.12,
        ));
        for s in 0..=segments {
            let a = s as f32 / segments as f32 * tau;
            let x = tree.x + a.cos() * radius;
            let z = tree.z + a.sin() * radius;
            let y = world.surface_height(x, z);
            vertices.push(shadow_vertex(vec3(x, y + 0.05, z), 0.0));
        }
        for s in 0..segments {
            indices.extend_from_slice(&[
                center,
                center + 1 + s,
                center + 2 + s,
            ]);
        }
    }

    for s in structures {
        if s.shape == PieceShape::Box && s.half.y > 1.0 {
            // Tall wall pieces cast a full shadow map shadow in an ideal
            // renderer; a ground decal under them only adds noise.
            continue;
        }
        let quarter = (s.yaw / std::f32::consts::FRAC_PI_2).round() as i32;
        let half = if quarter.rem_euclid(2) == 1 {
            vec3(s.half.z, s.half.y, s.half.x)
        } else {
            s.half
        };
        let hx = half.x + 0.25;
        let hz = half.z + 0.25;
        let mut grid = [[0u16; 3]; 3];
        for (iz, vz) in [-1.0f32, 0.0, 1.0].iter().enumerate() {
            for (ix, vx) in [-1.0f32, 0.0, 1.0].iter().enumerate() {
                let x = s.center.x + vx * hx;
                let z = s.center.z + vz * hz;
                let y = world.surface_height(x, z) + 0.04;
                let alpha = if *vx == 0.0 && *vz == 0.0 { 0.08 } else { 0.0 };
                grid[iz][ix] = vertices.len() as u16;
                vertices.push(shadow_vertex(vec3(x, y, z), alpha));
            }
        }
        for iz in 0..2 {
            for ix in 0..2 {
                let a = grid[iz][ix];
                let b = grid[iz][ix + 1];
                let c = grid[iz + 1][ix];
                let d = grid[iz + 1][ix + 1];
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }

    Mesh {
        vertices,
        indices,
        texture: Some(texture.clone()),
    }
}

fn build_tree_meshes(world: &World, texture: &Texture2D) -> Vec<Mesh> {
    world
        .trees
        .iter()
        .map(|tree| build_tree_mesh(tree, texture))
        .collect()
}

fn ray_aabb(eye: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = 1.0e9f32;
    for i in 0..3 {
        let e = [eye.x, eye.y, eye.z][i];
        let d = [dir.x, dir.y, dir.z][i];
        let lo = [min.x, min.y, min.z][i];
        let hi = [max.x, max.y, max.z][i];
        if d.abs() < 1.0e-6 {
            if e < lo || e > hi {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d;
        let mut t1 = (lo - e) * inv;
        let mut t2 = (hi - e) * inv;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return None;
        }
    }
    if tmax < 0.0 {
        None
    } else {
        Some(tmin.max(0.0))
    }
}


fn ray_build_box(
    eye: Vec3,
    dir: Vec3,
    b: &world::BuildBox,
) -> Option<(f32, Vec3, Vec3)> {
    let t = ray_aabb(eye, dir, b.center - b.half, b.center + b.half)?;
    if t <= 0.001 {
        return None;
    }
    let point = eye + dir * t;
    let local = vec3(
        (point.x - b.center.x) / b.half.x.max(1e-4),
        (point.y - b.center.y) / b.half.y.max(1e-4),
        (point.z - b.center.z) / b.half.z.max(1e-4),
    );
    let ax = local.x.abs();
    let ay = local.y.abs();
    let az = local.z.abs();
    let normal = if ax >= ay && ax >= az {
        vec3(local.x.signum(), 0.0, 0.0)
    } else if ay >= az {
        vec3(0.0, local.y.signum(), 0.0)
    } else {
        vec3(0.0, 0.0, local.z.signum())
    };
    Some((t, point, normal))
}

/// Raycast against the colliders of every built piece. This is what makes it
/// possible to place a block on top of a floor/wall or another block: the
/// terrain raycast alone only sees the natural density field.
fn raycast_built_structures(
    structures: &[Structure],
    eye: Vec3,
    dir: Vec3,
    max_dist: f32,
) -> Option<StructureHit> {
    let mut best: Option<StructureHit> = None;
    for (i, s) in structures.iter().enumerate() {
        for b in colliders_for(s) {
            if let Some((t, point, normal)) = ray_build_box(eye, dir, &b) {
                if t <= max_dist && best.map_or(true, |h| t < h.distance) {
                    best = Some(StructureHit {
                        index: i,
                        point,
                        normal,
                        distance: t,
                        substance: s.substance,
                    });
                }
            }
        }
    }
    best
}
fn ray_sphere(eye: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = eye - center;
    let b = oc.dot(dir);
    let c = oc.dot(oc) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let t = -b - root;
    if t >= 0.0 {
        Some(t)
    } else {
        let t2 = -b + root;
        if t2 >= 0.0 {
            Some(t2)
        } else {
            None
        }
    }
}

fn settings_card(rect: Rect, title: &str, subtitle: &str) {
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        Color::new(0.055, 0.070, 0.085, 0.94),
    );
    draw_rectangle_lines(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        1.0,
        Color::new(0.28, 0.33, 0.35, 0.8),
    );
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        2.0,
        Color::new(0.92, 0.76, 0.42, 0.9),
    );
    ui::text_at(title, rect.x + 18.0, rect.y + 30.0, 17.0, ui::ACCENT);
    ui::text_at(
        subtitle,
        rect.x + 18.0,
        rect.y + 50.0,
        12.0,
        ui::TEXT_DIM,
    );
}

// ---------------------------------------------------------------------------
// Game
// ---------------------------------------------------------------------------

struct Game {
    world: World,
    meshes: HashMap<IVec3, Vec<Mesh>>,
    tree_meshes: Vec<Mesh>,
    tree_alive: Vec<bool>,
    dirty: HashSet<IVec3>,
    player: Player,
    water_mesh: Mesh,
    texture: Texture2D,
    ui: ui::UiState,
    menu_open: bool,
    menu_tab: usize,
    inventory_open: bool,
    ignore_look: bool,
    hit: Option<world::RayHit>,
    structure_hit: Option<StructureHit>,
    action_cooldown: f32,
    place_cooldown: f32,
    elapsed: f32,
    frame: u64,
    toast: String,
    toast_timer: f32,
    spawn: Vec3,
    particles: Vec<Particle>,
    waterfalls: Vec<Waterfall>,
    splash_timer: f32,
    build_tool: BuildTool,
    piece_rotation: i32,
    structures: Vec<Structure>,
    history: Vec<EditAction>,
    edit_log: Vec<SavedEdit>,
    structure_mesh: Mesh,
    shadow_mesh: Mesh,
    grass_mesh: Mesh,
    grass_center: Vec3,
    fluid_sims: Vec<FluidSim>,
    wheel_open: bool,
    third_person: bool,
    water_charges: u8,
    lava_charges: u8,
    bucket_refill_timer: f32,
    save_requested: bool,
    load_requested: bool,
    exit_requested: bool,

    screenshot: Option<String>,
    screenshot_frame: u64,
    force_menu_frame: Option<u64>,
    force_inventory_frame: Option<u64>,
}

impl Game {
    fn new(
        world: World,
        meshes: HashMap<IVec3, Vec<Mesh>>,
        spawn: Vec3,
        texture: &Texture2D,
    ) -> Self {
        let mut safe = spawn;
        for _ in 0..24 {
            if world.is_solid_at(safe + vec3(0.0, 0.35, 0.0)) {
                safe.y += 1.0;
            } else {
                break;
            }
        }
        let mut player = Player::new(safe);
        player.flying = false;
        let water_mesh = mesher::build_water_mesh(&world, texture);
        let tree_meshes = build_tree_meshes(&world, texture);
        let tree_alive = vec![true; world.trees.len()];

        let screenshot = std::env::var("AETHERIA_SCREENSHOT").ok();
        let screenshot_frame = std::env::var("AETHERIA_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(40);
        let force_menu_frame = if std::env::var("AETHERIA_MENU").is_ok() {
            Some(14)
        } else {
            None
        };
        let force_inventory_frame = if std::env::var("AETHERIA_INV").is_ok() {
            Some(14)
        } else {
            None
        };
        // First person is the default for now. AETHERIA_THIRD=1 is only used
        // for validation screenshots.
        let start_third_person = std::env::var("AETHERIA_THIRD").is_ok();
        let screenshot_yaw = std::env::var("AETHERIA_YAW")
            .ok()
            .and_then(|v| v.parse::<f32>().ok());
        let screenshot_pitch = std::env::var("AETHERIA_PITCH")
            .ok()
            .and_then(|v| v.parse::<f32>().ok());
        if let Some(yaw) = screenshot_yaw {
            player.yaw = yaw;
        }
        if let Some(pitch) = screenshot_pitch {
            player.pitch = pitch.clamp(-1.5, 1.5);
        }
        // Debug/validation helper: AETHERIA_CAM="x,y,z,yaw,pitch" frees the
        // camera so screenshots can be taken from any vantage point.
        if let Ok(spec) = std::env::var("AETHERIA_CAM") {
            let n: Vec<f32> = spec
                .split(',')
                .filter_map(|s| s.trim().parse().ok())
                .collect();
            if n.len() >= 5 {
                player.pos = vec3(n[0], n[1], n[2]);
                player.yaw = n[3];
                player.pitch = n[4].clamp(-1.5, 1.5);
                player.flying = true;
            }
        }

        show_mouse(false);
        set_cursor_grab(true);

        let shadow_mesh = build_shadow_mesh(&world, &[], &tree_alive, texture);

        Self {
            world,
            meshes,
            tree_meshes,
            tree_alive,
            dirty: HashSet::new(),
            player,
            water_mesh,
            texture: texture.clone(),
            ui: ui::UiState::new(),
            menu_open: false,
            menu_tab: 0,
            inventory_open: false,
            ignore_look: true,
            hit: None,
            structure_hit: None,
            action_cooldown: 0.0,
            place_cooldown: 0.0,
            elapsed: 0.0,
            frame: 0,
            toast: String::new(),
            toast_timer: 0.0,
            spawn: safe,
            particles: Vec::new(),
            waterfalls: Vec::new(),
            splash_timer: 0.0,
            build_tool: BuildTool::Block,
            piece_rotation: 0,
            structures: Vec::new(),
            history: Vec::new(),
            edit_log: Vec::new(),
            structure_mesh: Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                texture: Some(texture.clone()),
            },
            shadow_mesh,
            grass_mesh: Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                texture: Some(texture.clone()),
            },
            grass_center: vec3(1.0e9, 0.0, 1.0e9),
            fluid_sims: Vec::new(),
            wheel_open: false,
            third_person: start_third_person,
            water_charges: WATER_MAX_CHARGES,
            lava_charges: LAVA_MAX_CHARGES,
            bucket_refill_timer: 0.0,
            save_requested: false,
            load_requested: false,
            exit_requested: false,
            screenshot,
            screenshot_frame,
            force_menu_frame,
            force_inventory_frame,
        }
    }

    fn set_menu(&mut self, open: bool) {
        if self.menu_open == open {
            return;
        }
        self.menu_open = open;
        self.ignore_look = true;
        self.hit = None;
        self.structure_hit = None;
        let free_mouse = open || self.inventory_open;
        show_mouse(free_mouse);
        set_cursor_grab(!free_mouse);
    }

    fn set_inventory(&mut self, open: bool) {
        if self.inventory_open == open {
            return;
        }
        self.inventory_open = open;
        self.ignore_look = true;
        self.hit = None;
        self.structure_hit = None;
        let free_mouse = open || self.menu_open;
        show_mouse(free_mouse);
        set_cursor_grab(!free_mouse);
        self.ui.hover = false;
    }

    fn set_wheel(&mut self, open: bool) {
        if self.wheel_open == open {
            return;
        }
        self.wheel_open = open;
        self.ignore_look = true;
        self.hit = None;
        self.structure_hit = None;
        let free_mouse = open || self.menu_open || self.inventory_open;
        show_mouse(free_mouse);
        set_cursor_grab(!free_mouse);
    }

    fn draw_wheel(&mut self) {
        let sw = screen_width();
        let sh = screen_height();
        let (mx, my) = mouse_position();
        let center = vec2(sw * 0.5, sh * 0.5 - 12.0);
        let outer = 205.0f32.min(sh * 0.30);
        let inner = outer * 0.42;
        let tools = [
            BuildTool::Sphere,
            BuildTool::Block,
            BuildTool::Slab,
            BuildTool::Stairs,
            BuildTool::Roof,
            BuildTool::Wall,
            BuildTool::Floor,
            BuildTool::Tree,
        ];
        let n = tools.len();
        let tau = std::f32::consts::TAU;
        let sector = tau / n as f32;
        let d = vec2(mx, my) - center;
        let radius = d.length();
        let mut hovered: Option<usize> = None;
        if radius > inner && radius < outer {
            let rel = (d.y.atan2(d.x) + std::f32::consts::FRAC_PI_2).rem_euclid(tau);
            hovered = Some(((rel / sector).floor() as usize).min(n - 1));
        }

        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.008, 0.012, 0.018, 0.42));
        draw_circle(
            center.x,
            center.y,
            outer + 12.0,
            Color::new(0.02, 0.03, 0.04, 0.70),
        );

        for k in 0..n {
            let mid = -std::f32::consts::FRAC_PI_2 + k as f32 * sector;
            let a0 = mid - sector * 0.5;
            let a1 = mid + sector * 0.5;
            let active = self.build_tool == tools[k];
            let hover = hovered == Some(k);
            let fill = if active {
                Color::new(0.52, 0.40, 0.16, 0.92)
            } else if hover {
                Color::new(0.26, 0.25, 0.20, 0.90)
            } else {
                Color::new(0.065, 0.078, 0.092, 0.86)
            };
            let steps = 14;
            for s in 0..steps {
                let aa = a0 + (a1 - a0) * s as f32 / steps as f32;
                let bb = a0 + (a1 - a0) * (s + 1) as f32 / steps as f32;
                draw_triangle(
                    center,
                    center + vec2(aa.cos(), aa.sin()) * outer,
                    center + vec2(bb.cos(), bb.sin()) * outer,
                    fill,
                );
            }
            let edge = if active {
                Color::new(0.98, 0.80, 0.40, 1.0)
            } else if hover {
                Color::new(0.86, 0.76, 0.52, 0.95)
            } else {
                Color::new(0.38, 0.42, 0.42, 0.75)
            };
            for a in [a0, a1] {
                draw_line(
                    center.x + a.cos() * inner,
                    center.y + a.sin() * inner,
                    center.x + a.cos() * outer,
                    center.y + a.sin() * outer,
                    1.4,
                    edge,
                );
            }
            let label = match tools[k] {
                BuildTool::Sphere => "Pincel",
                BuildTool::Block => "Bloque",
                BuildTool::Slab => "Losa",
                BuildTool::Stairs => "Escalera",
                BuildTool::Roof => "Tejado",
                BuildTool::Wall => "Pared",
                BuildTool::Floor => "Piso",
                BuildTool::Water => "Agua",
                BuildTool::Lava => "Lava",
                BuildTool::Tree => "Arbol",
            };
            let label_r = (inner + outer) * 0.5;
            let lx = center.x + mid.cos() * label_r;
            let ly = center.y + mid.sin() * label_r;
            let dims = measure_text(label, None, 17, 1.0);
            ui::shadow_text(
                label,
                lx - dims.width * 0.5,
                ly + 6.0,
                17.0,
                if active || hover {
                    Color::new(0.98, 0.92, 0.74, 1.0)
                } else {
                    Color::new(0.72, 0.78, 0.76, 0.95)
                },
            );
            let icon_c = center + vec2(mid.cos(), mid.sin()) * (label_r - 34.0);
            match tools[k] {
                BuildTool::Sphere => {
                    draw_circle(icon_c.x, icon_c.y, 9.0, Color::new(0.78, 0.66, 0.48, 1.0));
                }
                BuildTool::Block => {
                    let s = 9.0;
                    draw_rectangle(
                        icon_c.x - s,
                        icon_c.y - s,
                        s * 2.0,
                        s * 2.0,
                        Color::new(0.74, 0.62, 0.44, 1.0),
                    );
                    draw_rectangle(
                        icon_c.x - s,
                        icon_c.y - s,
                        s * 2.0,
                        3.0,
                        Color::new(0.88, 0.76, 0.56, 1.0),
                    );
                    draw_rectangle(
                        icon_c.x + s - 3.0,
                        icon_c.y - s,
                        3.0,
                        s * 2.0,
                        Color::new(0.55, 0.45, 0.32, 1.0),
                    );
                    draw_line(
                        icon_c.x - s,
                        icon_c.y + 1.0,
                        icon_c.x + s,
                        icon_c.y + 1.0,
                        1.0,
                        Color::new(0.48, 0.38, 0.26, 1.0),
                    );
                }
                BuildTool::Slab => {
                    draw_rectangle(
                        icon_c.x - 12.0,
                        icon_c.y - 4.0,
                        24.0,
                        9.0,
                        Color::new(0.74, 0.62, 0.44, 1.0),
                    );
                    draw_rectangle(
                        icon_c.x - 12.0,
                        icon_c.y - 4.0,
                        24.0,
                        3.0,
                        Color::new(0.88, 0.76, 0.56, 1.0),
                    );
                }
                BuildTool::Stairs => {
                    for (i, w) in [8.0f32, 16.0, 24.0].iter().enumerate() {
                        let h = 5.0;
                        draw_rectangle(
                            icon_c.x - w * 0.5,
                            icon_c.y + 8.0 - (i as f32 + 1.0) * h,
                            *w,
                            h,
                            Color::new(0.74, 0.62, 0.44, 1.0),
                        );
                    }
                }
                BuildTool::Roof => {
                    draw_triangle(
                        vec2(icon_c.x - 14.0, icon_c.y + 5.0),
                        vec2(icon_c.x, icon_c.y - 11.0),
                        vec2(icon_c.x + 14.0, icon_c.y + 5.0),
                        Color::new(0.66, 0.44, 0.30, 1.0),
                    );
                    draw_line(
                        icon_c.x - 14.0,
                        icon_c.y + 5.0,
                        icon_c.x,
                        icon_c.y - 11.0,
                        1.4,
                        Color::new(0.86, 0.62, 0.42, 1.0),
                    );
                    draw_line(
                        icon_c.x,
                        icon_c.y - 11.0,
                        icon_c.x + 14.0,
                        icon_c.y + 5.0,
                        1.4,
                        Color::new(0.50, 0.32, 0.22, 1.0),
                    );
                    draw_rectangle(
                        icon_c.x - 10.0,
                        icon_c.y + 5.0,
                        20.0,
                        6.0,
                        Color::new(0.48, 0.33, 0.22, 1.0),
                    );
                }
                BuildTool::Wall => {
                    draw_rectangle(icon_c.x - 6.0, icon_c.y - 11.0, 12.0, 22.0, Color::new(0.72, 0.68, 0.58, 1.0));
                }
                BuildTool::Floor => {
                    draw_triangle(
                        vec2(icon_c.x - 12.0, icon_c.y + 3.0),
                        vec2(icon_c.x - 2.0, icon_c.y - 8.0),
                        vec2(icon_c.x + 12.0, icon_c.y + 1.0),
                        Color::new(0.72, 0.68, 0.58, 1.0),
                    );
                    draw_triangle(
                        vec2(icon_c.x - 12.0, icon_c.y + 3.0),
                        vec2(icon_c.x + 12.0, icon_c.y + 1.0),
                        vec2(icon_c.x + 2.0, icon_c.y + 10.0),
                        Color::new(0.58, 0.54, 0.46, 1.0),
                    );
                }
                BuildTool::Water => {
                    draw_circle(icon_c.x, icon_c.y, 10.0, Color::new(0.28, 0.66, 0.96, 1.0));
                }
                BuildTool::Lava => {
                    draw_circle(icon_c.x, icon_c.y, 10.0, Color::new(1.0, 0.36, 0.06, 1.0));
                }
                BuildTool::Tree => {
                    draw_rectangle(
                        icon_c.x - 2.0,
                        icon_c.y - 2.0,
                        4.0,
                        14.0,
                        Color::new(0.40, 0.26, 0.14, 1.0),
                    );
                    draw_circle(
                        icon_c.x,
                        icon_c.y - 6.0,
                        9.0,
                        Color::new(0.22, 0.52, 0.18, 1.0),
                    );
                }
            }
        }

        draw_circle(center.x, center.y, inner - 3.0, ui::PANEL_BG);
        draw_circle_lines(
            center.x,
            center.y,
            inner - 3.0,
            1.6,
            Color::new(0.78, 0.67, 0.43, 0.75),
        );
        let shown = hovered.map(|k| tools[k]).unwrap_or(self.build_tool);
        ui::centered_text(
            "HERRAMIENTA",
            center.y - 34.0,
            13.0,
            Color::new(0.58, 0.64, 0.62, 0.95),
        );
        let name = shown.label();
        let nd = measure_text(name, None, 20, 1.0);
        draw_text(
            name,
            center.x - nd.width * 0.5,
            center.y + 2.0,
            20.0,
            Color::new(0.98, 0.90, 0.70, 1.0),
        );
        let instr_y = center.y + outer + 30.0;
        draw_rectangle(
            center.x - 170.0,
            instr_y - 16.0,
            340.0,
            24.0,
            Color::new(0.02, 0.03, 0.04, 0.68),
        );
        ui::centered_text(
            "Clic para elegir   -   G / Esc cerrar",
            instr_y,
            13.0,
            Color::new(0.72, 0.78, 0.76, 0.98),
        );

        draw_circle(mx, my, 3.2, Color::new(0.98, 0.92, 0.74, 0.95));
        draw_circle_lines(
            mx,
            my,
            8.0,
            1.2,
            Color::new(0.98, 0.80, 0.40, 0.75),
        );

        if is_mouse_button_pressed(MouseButton::Right) {
            self.set_wheel(false);
        } else if is_mouse_button_pressed(MouseButton::Left) {
            if let Some(k) = hovered {
                self.build_tool = tools[k];
                self.notify(format!("Herramienta: {}", self.build_tool.label()));
                self.set_wheel(false);
            }
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.toast = text.into();
        self.toast_timer = 2.4;
    }

    // ---------------------------------------------------------------------
    // Water effects
    // ---------------------------------------------------------------------

    fn rebuild_water(&mut self) {
        self.water_mesh = mesher::build_water_mesh(&self.world, &self.texture);
    }

    /// Closest target for construction: built pieces take priority over the
    /// terrain when they are in front of it.
    fn placement_hit(&self) -> Option<world::RayHit> {
        match (self.hit, self.structure_hit) {
            (Some(terrain), Some(built)) if built.distance + 0.02 < terrain.distance => {
                Some(built.as_ray_hit())
            }
            (Some(terrain), _) => Some(terrain),
            (None, Some(built)) => Some(built.as_ray_hit()),
            (None, None) => None,
        }
    }

    /// World transform for the piece currently selected in the build tool.
    fn piece_placement(
        &self,
        hit: &world::RayHit,
    ) -> Option<(Vec3, Vec3, f32, PieceShape)> {
        let yaw = self.piece_rotation as f32 * std::f32::consts::FRAC_PI_2;
        let cx = (hit.point.x * 2.0).round() * 0.5;
        let cz = (hit.point.z * 2.0).round() * 0.5;
        let snap_xz = |v: f32| (v * 2.0).round() * 0.5;
        let grid_y = |v: f32, step: f32| (v / step).round() * step;
        let top_center = |half_y: f32, y_step: f32| {
            let p = hit.point + hit.normal * half_y;
            let y = if hit.normal.y.abs() > 0.5 {
                p.y
            } else {
                grid_y(p.y, y_step)
            };
            vec3(snap_xz(p.x), y, snap_xz(p.z))
        };
        match self.build_tool {
            BuildTool::Sphere | BuildTool::Water | BuildTool::Lava | BuildTool::Tree => None,
            BuildTool::Block => Some((
                top_center(0.5, 0.5),
                vec3(0.5, 0.5, 0.5),
                0.0,
                PieceShape::Box,
            )),
            BuildTool::Slab => Some((
                top_center(0.25, 0.25),
                vec3(0.5, 0.25, 0.5),
                0.0,
                PieceShape::Box,
            )),
            BuildTool::Stairs => Some((
                top_center(0.5, 0.5),
                vec3(0.5, 0.5, 0.5),
                yaw,
                PieceShape::Stairs,
            )),
            BuildTool::Roof => Some((
                top_center(0.5, 0.5),
                vec3(0.5, 0.5, 0.5),
                yaw,
                PieceShape::Wedge,
            )),
            BuildTool::Wall => {
                let half = vec3(2.0, 1.5, 0.075);
                Some((
                    vec3(cx, hit.point.y + half.y + 0.02, cz),
                    half,
                    yaw,
                    PieceShape::Box,
                ))
            }
            BuildTool::Floor => {
                let half = vec3(2.0, 0.06, 1.5);
                Some((
                    vec3(cx, hit.point.y + half.y + 0.02, cz),
                    half,
                    yaw,
                    PieceShape::Box,
                ))
            }
        }
    }

    /// Eye position and view direction for the active camera.
    fn camera_pose(&self) -> (Vec3, Vec3) {
        if !self.third_person {
            return (self.player.eye(), self.player.look_dir());
        }
        let look = self.player.look_dir();
        let mut right = look.cross(vec3(0.0, 1.0, 0.0));
        if right.length_squared() < 1e-4 {
            right = vec3(1.0, 0.0, 0.0);
        } else {
            right = right.normalize();
        }
        let up = right.cross(look).normalize_or_zero();
        let pivot = self.player.pos + vec3(0.0, 1.45, 0.0);
        let shoulder = right * 0.58 + up * 0.32;
        let desired = 3.9f32;
        let mut dist = desired;
        let back = (-look * desired + shoulder).normalize_or_zero();
        if let Some(hit) = self.world.raycast(pivot, back, desired + 0.45) {
            dist = (hit.distance - 0.28).clamp(0.9, desired);
        }
        let blend = dist / desired;
        let mut eye = pivot - look * dist + shoulder * (0.45 + 0.55 * blend);
        if self.world.is_solid_at(eye) {
            eye.y += 0.45;
        }
        let target = pivot + look * 5.5 + shoulder;
        let forward = (target - eye).normalize_or_zero();
        let forward = if forward.length_squared() < 0.5 {
            look
        } else {
            forward
        };
        (eye, forward)
    }

    fn build_avatar_mesh(&self) -> Mesh {
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u16> = Vec::new();
        let bob = (self.player.walk_phase * 2.0).sin()
            * 0.018
            * self.player.walk_amount;
        let origin = self.player.pos + vec3(0.0, bob, 0.0);
        let yaw = self.player.yaw;
        let swing = (self.player.walk_phase.sin() * 0.62 * self.player.walk_amount)
            .clamp(-0.85, 0.85);
        let skin = [140, 96, 68, 255];
        let shirt = [22, 60, 84, 255];
        let pants = [30, 33, 42, 255];
        let hair = [24, 15, 10, 255];
        let boots = [16, 12, 9, 255];

        // Pelvis, torso, head.
        push_ellipsoid(
            &mut vertices,
            &mut indices,
            origin,
            yaw,
            vec3(0.0, 0.84, 0.0),
            vec3(0.19, 0.13, 0.15),
            None,
            0.0,
            pants,
        );
        push_ellipsoid(
            &mut vertices,
            &mut indices,
            origin,
            yaw,
            vec3(0.0, 1.13, 0.0),
            vec3(0.25, 0.31, 0.15),
            None,
            0.0,
            shirt,
        );
        push_ellipsoid(
            &mut vertices,
            &mut indices,
            origin,
            yaw,
            vec3(0.0, 1.59, 0.0),
            vec3(0.18, 0.21, 0.18),
            None,
            0.0,
            skin,
        );
        push_ellipsoid(
            &mut vertices,
            &mut indices,
            origin,
            yaw,
            vec3(0.0, 1.68, 0.015),
            vec3(0.19, 0.12, 0.19),
            None,
            0.0,
            hair,
        );
        push_ellipsoid(
            &mut vertices,
            &mut indices,
            origin,
            yaw,
            vec3(0.0, 1.56, -0.17),
            vec3(0.04, 0.05, 0.06),
            None,
            0.0,
            skin,
        );

        // Limbs with a simple opposite-phase walk swing.
        for side in [-1.0f32, 1.0] {
            let shoulder = vec3(0.29 * side, 1.35, 0.0);
            push_ellipsoid(
                &mut vertices,
                &mut indices,
                origin,
                yaw,
                shoulder,
                vec3(0.115, 0.12, 0.115),
                None,
                0.0,
                shirt,
            );
            push_ellipsoid(
                &mut vertices,
                &mut indices,
                origin,
                yaw,
                vec3(0.32 * side, 1.06, 0.0),
                vec3(0.08, 0.28, 0.08),
                Some(shoulder),
                swing * side,
                skin,
            );
            let hip = vec3(0.11 * side, 0.83, 0.0);
            push_ellipsoid(
                &mut vertices,
                &mut indices,
                origin,
                yaw,
                vec3(0.11 * side, 0.46, 0.0),
                vec3(0.10, 0.38, 0.10),
                Some(hip),
                -swing * side,
                pants,
            );
            push_ellipsoid(
                &mut vertices,
                &mut indices,
                origin,
                yaw,
                vec3(0.11 * side, 0.08, -0.03),
                vec3(0.105, 0.075, 0.15),
                Some(hip),
                -swing * side,
                boots,
            );
        }

        // Material 20 means "avatar": use vertex colour only, no terrain
        // texture. Otherwise the skin and clothes would sample the dirt tile.
        for v in &mut vertices {
            v.normal.w = 20.0;
        }
        Mesh {
            vertices,
            indices,
            texture: Some(self.texture.clone()),
        }
    }

    fn rebuild_shadows(&mut self) {
        self.shadow_mesh = build_shadow_mesh(
            &self.world,
            &self.structures,
            &self.tree_alive,
            &self.texture,
        );
    }

    fn update_grass(&mut self, texture: &Texture2D, enabled: bool) {
        if !enabled {
            if !self.grass_mesh.vertices.is_empty() {
                self.grass_mesh.vertices.clear();
                self.grass_mesh.indices.clear();
                self.grass_center = vec3(1.0e9, 0.0, 1.0e9);
            }
            return;
        }
        let dx = self.player.pos.x - self.grass_center.x;
        let dz = self.player.pos.z - self.grass_center.z;
        if dx * dx + dz * dz < 12.0 && !self.grass_mesh.vertices.is_empty() {
            return;
        }
        self.grass_center = self.player.pos;
        self.grass_mesh =
            grass::build_grass_mesh(&self.world, self.player.pos, 16.0, texture);
    }

    fn rebuild_structures(&mut self) {
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u16> = Vec::new();
        for s in &self.structures {
            // Slight overlap between neighbouring pieces hides the shared
            // internal faces and kills the z-fighting that made stacked
            // blocks shimmer.
            let half = s.half * 1.002;
            match s.shape {
                PieceShape::Box => push_box(
                    &mut vertices,
                    &mut indices,
                    s.center,
                    half,
                    s.yaw,
                    s.substance,
                ),
                PieceShape::Wedge => push_wedge(
                    &mut vertices,
                    &mut indices,
                    s.center,
                    half,
                    s.yaw,
                    s.substance,
                ),
                PieceShape::Stairs => push_stairs(
                    &mut vertices,
                    &mut indices,
                    s.center,
                    half,
                    s.yaw,
                    s.substance,
                ),
            }
        }
        self.structure_mesh = Mesh {
            vertices,
            indices,
            texture: Some(self.texture.clone()),
        };
        self.rebuild_shadows();
        self.rebuild_colliders();
    }

    fn rebuild_colliders(&mut self) {
        self.world.build_boxes.clear();
        for s in &self.structures {
            self.world.build_boxes.extend(colliders_for(s));
        }
    }

    fn place_piece(&mut self, hit: &world::RayHit, inventory: &mut Inventory) {
        let stack = inventory.selected_stack();
        if stack.count == 0 {
            self.notify("Ese espacio del inventario esta vacio");
            self.place_cooldown = 0.35;
            return;
        }
        if let Some((center, half, yaw, shape)) = self.piece_placement(hit) {
            self.structures.push(Structure {
                center,
                half,
                yaw,
                substance: stack.substance,
                shape,
            });
            self.history.push(EditAction::Placed);
            if self.history.len() > 96 {
                self.history.remove(0);
            }
            self.rebuild_structures();
            self.structure_hit = None;
            inventory.consume_selected();
            let msg = if self.build_tool == BuildTool::Block {
                format!("Bloque de {}", stack.substance.name())
            } else {
                format!(
                    "{} de {}  ({} grados)",
                    self.build_tool.label(),
                    stack.substance.name(),
                    self.piece_rotation * 90
                )
            };
            self.notify(msg);
            self.place_cooldown = 0.20;
        }
    }

    fn pick_tree(&self, eye: Vec3, dir: Vec3, max_dist: f32) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (i, tree) in self.world.trees.iter().enumerate() {
            if !self.tree_alive.get(i).copied().unwrap_or(false) {
                continue;
            }
            let r = tree.radius + 0.35;
            let t_trunk = ray_aabb(
                eye,
                dir,
                vec3(tree.x - r, tree.ground - 0.2, tree.z - r),
                vec3(
                    tree.x + r,
                    tree.ground + tree.height * 0.82,
                    tree.z + r,
                ),
            );
            let t_crown = ray_sphere(
                eye,
                dir,
                vec3(tree.x, tree.ground + tree.height * 0.86, tree.z),
                1.7 + tree.radius,
            );
            let t = match (t_trunk, t_crown) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            if let Some(t) = t {
                if t <= max_dist && best.map_or(true, |(_, bt)| t < bt) {
                    best = Some((i, t));
                }
            }
        }
        best
    }

    fn plant_tree_at(&mut self, hit: &world::RayHit) {
        let ground = if hit.normal.y > 0.5 {
            hit.point.y
        } else {
            self.world.surface_height(hit.point.x, hit.point.z)
        };
        let seed = random_seed();
        let mut state = seed | 1;
        let mut rnd = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32) / (u32::MAX as f32)
        };
        let tree = world::TreeData {
            x: hit.point.x,
            z: hit.point.z,
            ground,
            height: 5.4 + rnd() * 3.6,
            radius: 0.22 + rnd() * 0.15,
            seed,
        };
        let mesh = build_tree_mesh(&tree, &self.texture);
        self.world.trees.push(tree);
        self.tree_meshes.push(mesh);
        self.tree_alive.push(true);
        self.rebuild_shadows();
        self.notify("Arbol plantado");
        self.place_cooldown = 0.35;
    }

    fn fluid_surface(&self, hit: &world::RayHit) -> (Vec3, f32, f32) {
        let x = (hit.point.x * 2.0).round() * 0.5;
        let z = (hit.point.z * 2.0).round() * 0.5;
        let sea = self.world.params.sea_level;
        // If the player pours a bucket into natural water, the ray hits the
        // river/sea bed. Pour at the water surface instead of the bed.
        let wet = self.world.is_wet_column(x, z);
        let ground = if wet && hit.point.y < sea {
            sea
        } else if hit.normal.y > 0.5 {
            hit.point.y
        } else {
            self.world.surface_height(x, z)
        };
        (vec3(x, ground, z), ground + 0.28, 2.1)
    }

    /// Dry natural-water columns where new stone now rises above sea level.
    /// Returns true when the water mask/render changed.
    fn dry_water_columns(&mut self, center: Vec3, radius: f32) -> bool {
        let sea = self.world.params.sea_level;
        let x0 = ((center.x - radius).floor() as i32).max(0);
        let x1 = ((center.x + radius).ceil() as i32).min(WORLD_X as i32 - 1);
        let z0 = ((center.z - radius).floor() as i32).max(0);
        let z1 = ((center.z + radius).ceil() as i32).min(WORLD_Z as i32 - 1);
        let mut changed = false;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let idx = x as usize * WORLD_Z + z as usize;
                let solid_above = self
                    .world
                    .density_at(vec3(x as f32 + 0.5, sea + 0.12, z as f32 + 0.5))
                    > 0.0;
                if !solid_above {
                    continue;
                }
                let was_wet = self.world.water_mask[idx];
                let was_edited = self.world.edited_mask[idx];
                self.world.water_mask[idx] = false;
                self.world.edited_mask[idx] = true;
                if was_wet || !was_edited {
                    changed = true;
                }
            }
        }
        changed
    }

    /// Turn a patch of lava/water contact into stone or obsidian, remove the
    /// local fluids there and dry the natural-water columns the stone breaks
    /// through. Returns true if the natural water mask changed.
    fn lava_solidify(&mut self, pos: Vec3, radius: f32, deep: bool) -> bool {
        let substance = if deep {
            Substance::Obsidian
        } else {
            Substance::Stone
        };
        let (min, max) = self.world.edit_sphere(pos, radius, true, substance);
        self.edit_log.push(SavedEdit {
            center: pos,
            radius,
            add: true,
            substance: substance.id(),
        });
        self.mark_dirty(min, max);
        // Remove nearby cyan water droplets and replace them with steam so the
        // contact does not look like glowing water lines on the stone.
        self.particles
            .retain(|p| p.pos.distance_squared(pos) > 8.0);
        self.spawn_steam(vec3(pos.x, pos.y + 0.25, pos.z), 14);
        let water_changed = self.dry_water_columns(pos, radius + 0.25);

        let texture = self.texture.clone();
        for sim in &mut self.fluid_sims {
            sim.remove_at(pos, radius + 2.0);
            sim.rebuild_mesh(&texture);
            sim.dirty = false;
        }
        water_changed
    }

    fn spend_charge(&mut self, kind: FluidKind) {
        if BUCKETS_INFINITE {
            return;
        }
        match kind {
            FluidKind::Water => self.water_charges = self.water_charges.saturating_sub(1),
            FluidKind::Lava => self.lava_charges = self.lava_charges.saturating_sub(1),
        }
    }

    fn charge_label(charges: u8, max: u8) -> String {
        if BUCKETS_INFINITE {
            "inf".to_owned()
        } else {
            format!("{charges}/{max}")
        }
    }

    fn place_fluid(&mut self, hit: &world::RayHit, kind: FluidKind) {
        let (center, _, _) = self.fluid_surface(hit);
        let sea = self.world.params.sea_level;
        let wet = self.world.is_wet_column(center.x, center.z);

        if !BUCKETS_INFINITE && kind == FluidKind::Water && self.water_charges == 0 {
            self.notify("Cubeta de agua vacia: sumergete en un charco propio para recargarla");
            self.place_cooldown = 0.35;
            return;
        }
        if !BUCKETS_INFINITE && kind == FluidKind::Lava && self.lava_charges == 0 {
            self.notify("No queda lava en la cubeta");
            self.place_cooldown = 0.35;
            return;
        }

        // Lava poured into the sea/river solidifies on contact instead of
        // creating a local sim below the water surface.
        if kind == FluidKind::Lava && wet && center.y <= sea + 0.08 {
            self.spend_charge(FluidKind::Lava);
            let changed =
                self.lava_solidify(vec3(center.x, sea - 0.05, center.z), 0.80, false);
            if changed {
                self.world.rebuild_water_render();
                self.rebuild_water();
            }
            self.notify("La lava se solidifica al tocar el agua");
            self.place_cooldown = 0.35;
            return;
        }
        // A water bucket in the sea/river just merges with the natural water.
        // It still spends a charge: the bucket is finite even when the target
        // is already wet.
        if kind == FluidKind::Water && wet && center.y <= sea + 0.08 {
            self.spend_charge(FluidKind::Water);
            self.spawn_splash(
                vec3(center.x, sea + 0.08, center.z),
                18,
                2.0,
                false,
            );
            self.notify("El agua se une al mar/rio");
            self.place_cooldown = 0.25;
            return;
        }

        if let Some(sim) = self
            .fluid_sims
            .iter_mut()
            .find(|sim| sim.kind == kind && sim.contains(center))
        {
            let volume = match kind {
                FluidKind::Water => WATER_POUR_VOLUME,
                FluidKind::Lava => LAVA_POUR_VOLUME,
            };
            sim.add_fluid(center, volume);
        } else {
            self.fluid_sims
                .push(FluidSim::new(center, &self.texture, kind));
        }
        self.spend_charge(kind);
        if kind == FluidKind::Water {
            // Visual falling stream from the bucket down to the target.
            let top = self.player.eye().y + 0.10;
            let bottom = self.water_bottom(center.x, center.z, top);
            self.add_fall_fx(center.x, center.z, top, bottom, 1.1);
            self.spawn_splash(
                vec3(center.x, center.y + 0.45, center.z),
                24,
                2.4,
                false,
            );
        }
        if std::env::var("AETHERIA_FLUIDDEBUG").is_ok() {
            let sum: f32 = self
                .fluid_sims
                .iter()
                .filter(|sim| sim.kind == kind)
                .flat_map(|sim| sim.depth.iter())
                .sum();
            println!(
                "pour {:?} at {:?} volume {:.3} m3",
                kind,
                center,
                sum * SIM_CELL * SIM_CELL
            );
        }
        self.notify(match kind {
            FluidKind::Water => "Cubeta de agua vertida",
            FluidKind::Lava => "Cubeta de lava vertida",
        });
        self.place_cooldown = 0.25;
    }

    fn update_fluid_sims(&mut self, dt: f32) {
        let sea = self.world.params.sea_level;
        let texture = self.texture.clone();
        let mut falls = Vec::new();
        for sim in &mut self.fluid_sims {
            sim.step(&self.world, &texture, dt);
            if sim.kind == FluidKind::Water {
                falls.extend(sim.flow_drops());
                if sim.merge_natural(&self.world, sea) {
                    sim.rebuild_mesh(&texture);
                    sim.dirty = false;
                }
            }
        }
        for (x, z, top, bottom) in falls.into_iter().take(12) {
            self.add_fall_fx(x, z, top, bottom, 2.5);
        }
    }

    fn update_bucket_refill(&mut self, dt: f32) {
        if BUCKETS_INFINITE || self.water_charges >= WATER_MAX_CHARGES {
            self.bucket_refill_timer = 0.0;
            return;
        }
        let eye = self.player.eye();
        // Refill only from a local pool, and take the same volume back out of
        // that pool. Natural sea/river water is landscape, not a free source:
        // the bucket is finite and water is conserved.
        let source = self.fluid_sims.iter().position(|sim| {
            sim.kind == FluidKind::Water
                && sim
                    .surface_at_world(eye.x, eye.z)
                    .map_or(false, |s| self.player.pos.y < s + 0.10)
                && sim.volume() + 1.0e-4 >= WATER_POUR_VOLUME
        });
        let Some(source) = source else {
            self.bucket_refill_timer = 0.0;
            return;
        };
        self.bucket_refill_timer += dt;
        if self.bucket_refill_timer >= 0.7 {
            self.bucket_refill_timer = 0.0;
            let texture = self.texture.clone();
            if let Some(sim) = self.fluid_sims.get_mut(source) {
                if sim.take_volume(WATER_POUR_VOLUME) {
                    sim.rebuild_mesh(&texture);
                    sim.dirty = false;
                } else {
                    return;
                }
            }
            self.water_charges = (self.water_charges + 1).min(WATER_MAX_CHARGES);
            self.notify("Cubeta de agua recargada (el charco baja)");
        }
    }

    fn resolve_fluid_contacts(&mut self) {
        let n = self.fluid_sims.len();
        let mut contacts: Vec<(Vec3, bool)> = Vec::new();
        'pairs: for wi in 0..n {
            if self.fluid_sims[wi].kind != FluidKind::Water {
                continue;
            }
            for li in 0..n {
                if self.fluid_sims[li].kind != FluidKind::Lava {
                    continue;
                }
                let (wx0, wz0, wx1, wz1) = self.fluid_sims[wi].bounds();
                let (lx0, lz0, lx1, lz1) = self.fluid_sims[li].bounds();
                if wx1 < lx0 || lx1 < wx0 || wz1 < lz0 || lz1 < wz0 {
                    continue;
                }
                let lava = &self.fluid_sims[li];
                for z in 0..SIM_N {
                    for x in 0..SIM_N {
                        let i = z * SIM_N + x;
                        let ld = lava.depth[i];
                        if ld <= 0.02 {
                            continue;
                        }
                        let cwx = lava.ox + (x as f32 + 0.5) * SIM_CELL;
                        let cwz = lava.oz + (z as f32 + 0.5) * SIM_CELL;
                        if cwx < wx0 || cwx > wx1 || cwz < wz0 || cwz > wz1 {
                            continue;
                        }
                        let wd = self.fluid_sims[wi].depth_at_world(cwx, cwz);
                        if wd <= 0.02 {
                            continue;
                        }
                        let y = if !lava.floor[i].is_nan() {
                            lava.floor[i] + (ld * 0.5).min(0.75)
                        } else {
                            self.world.surface_height(cwx, cwz) + 0.35
                        };
                        contacts.push((vec3(cwx, y, cwz), ld > 1.2));
                        if contacts.len() >= 32 {
                            break 'pairs;
                        }
                    }
                }
            }
        }
        // Lava that has flowed into natural sea/river water solidifies even
        // when there is no local water sim to pair it with. This is the case
        // for a lava bucket poured directly into the ocean.
        let sea = self.world.params.sea_level;
        for li in 0..n {
            if self.fluid_sims[li].kind != FluidKind::Lava {
                continue;
            }
            let lava = &self.fluid_sims[li];
            for z in 0..SIM_N {
                for x in 0..SIM_N {
                    let i = z * SIM_N + x;
                    let ld = lava.depth[i];
                    if ld <= 0.05 {
                        continue;
                    }
                    let wx = lava.ox + (x as f32 + 0.5) * SIM_CELL;
                    let wz = lava.oz + (z as f32 + 0.5) * SIM_CELL;
                    if !self.world.is_wet_column(wx, wz) {
                        continue;
                    }
                    let floor = if lava.floor[i].is_nan() {
                        self.world.surface_height(wx, wz)
                    } else {
                        lava.floor[i]
                    };
                    // If the lava column sits on a bed below sea level it is
                    // touching the natural water, even if its top is above
                    // the surface (thick lava on a shallow river bed).
                    if floor >= sea {
                        continue;
                    }
                    contacts.push((vec3(wx, sea - 0.02, wz), ld > 1.2));
                    if contacts.len() >= 32 {
                        break;
                    }
                }
            }
        }

        if contacts.is_empty() {
            return;
        }
        let mut water_changed = false;
        for (pos, deep) in contacts {
            water_changed |= self.lava_solidify(pos, 0.55, deep);
        }
        if water_changed {
            self.world.rebuild_water_render();
            self.rebuild_water();
        }
    }

    fn draw_build_preview(&self) {
        if self.build_tool == BuildTool::Sphere {
            return;
        }
        let target = if self.build_tool.is_fluid() || self.build_tool == BuildTool::Tree
        {
            self.hit
        } else {
            self.placement_hit()
        };
        let Some(hit) = target else {
            return;
        };
        if self.build_tool.is_fluid() {
            let (c, y, r) = self.fluid_surface(&hit);
            let col = if self.build_tool == BuildTool::Water {
                Color::new(0.45, 0.82, 1.0, 0.95)
            } else {
                Color::new(1.0, 0.42, 0.12, 0.98)
            };
            let y = y + 0.04;
            let segments = 40;
            let mut prev = vec3(c.x + r, y, c.z);
            for i in 1..=segments {
                let a = i as f32 / segments as f32 * std::f32::consts::TAU;
                let p = vec3(c.x + a.cos() * r, y, c.z + a.sin() * r);
                draw_line_3d(prev, p, col);
                prev = p;
            }
            return;
        }
        if self.build_tool == BuildTool::Tree {
            let ground = if hit.normal.y > 0.5 {
                hit.point.y
            } else {
                self.world.surface_height(hit.point.x, hit.point.z)
            };
            let y = ground + 0.05;
            let r = 1.0;
            let col = Color::new(0.46, 0.90, 0.40, 0.95);
            let mut prev = vec3(hit.point.x + r, y, hit.point.z);
            for i in 1..=32 {
                let a = i as f32 / 32.0 * std::f32::consts::TAU;
                let p = vec3(
                    hit.point.x + a.cos() * r,
                    y,
                    hit.point.z + a.sin() * r,
                );
                draw_line_3d(prev, p, col);
                prev = p;
            }
            return;
        }
        let Some((center, half, yaw, shape)) = self.piece_placement(&hit) else {
            return;
        };
        let p = |sx: f32, sy: f32, sz: f32| {
            center + rotate_y(vec3(sx * half.x, sy * half.y, sz * half.z), yaw)
        };
        let col = Color::new(1.0, 0.84, 0.34, 0.95);
        if shape == PieceShape::Wedge {
            let b0 = p(-1.0, -1.0, -1.0);
            let b1 = p(1.0, -1.0, -1.0);
            let b2 = p(1.0, -1.0, 1.0);
            let b3 = p(-1.0, -1.0, 1.0);
            let t0 = p(-1.0, 1.0, -1.0);
            let t1 = p(1.0, 1.0, -1.0);
            for (a, b) in [
                (b0, b1),
                (b1, b2),
                (b2, b3),
                (b3, b0),
                (b0, t0),
                (b1, t1),
                (t0, t1),
                (t0, b3),
                (t1, b2),
            ] {
                draw_line_3d(a, b, col);
            }
            return;
        }
        let corners = [
            p(-1.0, -1.0, -1.0),
            p(1.0, -1.0, -1.0),
            p(1.0, -1.0, 1.0),
            p(-1.0, -1.0, 1.0),
            p(-1.0, 1.0, -1.0),
            p(1.0, 1.0, -1.0),
            p(1.0, 1.0, 1.0),
            p(-1.0, 1.0, 1.0),
        ];
        let edges = [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        for (a, b) in edges {
            draw_line_3d(corners[a], corners[b], col);
        }
    }

    /// First solid height below the sea surface, used as the waterfall target.
    fn water_bottom(&self, x: f32, z: f32, top: f32) -> f32 {
        let mut y = top - 0.15;
        let mut guard = 0;
        while y > 2.0 && guard < 200 {
            if self.world.density_at(vec3(x, y, z)) > 0.0 {
                return y + 0.42;
            }
            y -= 0.35;
            guard += 1;
        }
        2.0
    }

    fn add_fall_fx(&mut self, x: f32, z: f32, top: f32, bottom: f32, life: f32) {
        if top - bottom < 0.35 {
            return;
        }
        if let Some(w) = self
            .waterfalls
            .iter_mut()
            .find(|w| (w.x - x).abs() < 1.2 && (w.z - z).abs() < 1.2)
        {
            // An ongoing spill keeps its stream alive; a bucket pour refreshes
            // it without shortening a longer leak.
            w.life = w.life.max(life);
            w.max_life = w.max_life.max(life);
            return;
        }
        // A small curtain of three leaking points instead of a single thread.
        for (k, (ox, oz)) in [(0.0f32, 0.0f32), (0.50, 0.26), (-0.46, 0.30)]
            .iter()
            .enumerate()
        {
            let bx = x + ox;
            let bz = z + oz;
            self.waterfalls.push(Waterfall {
                x: bx,
                z: bz,
                top,
                bottom: self.water_bottom(bx, bz, top).max(bottom - 0.5),
                life,
                max_life: life,
                acc: k as f32 * 0.35,
            });
        }
    }

    fn add_waterfall(&mut self, x: f32, z: f32, top: f32) {
        let bottom = self.water_bottom(x, z, top);
        self.add_fall_fx(x, z, top, bottom, 10.0);
        self.notify("El agua se abre paso por el hueco");
    }

    fn spawn_splash(&mut self, at: Vec3, count: usize, power: f32, splash: bool) {
        if self.particles.len() > 1300 {
            return;
        }
        for _ in 0..count {
            let a = macroquad::rand::gen_range(0.0f32, std::f32::consts::TAU);
            let r = macroquad::rand::gen_range(0.15f32, 1.0);
            let up = macroquad::rand::gen_range(0.2f32, 1.0);
            let pos = at + vec3(a.cos() * r * 0.4, 0.05, a.sin() * r * 0.4);
            let vel = vec3(
                a.cos() * r * power,
                up * power,
                a.sin() * r * power,
            );
            let life = macroquad::rand::gen_range(0.45f32, 1.15);
            self.particles.push(Particle {
                pos,
                vel,
                life,
                max_life: life,
                size: macroquad::rand::gen_range(0.045f32, 0.110),
                color: Color::new(0.60, 0.84, 0.94, 0.85),
                floor: at.y - 0.15,
                splash,
            });
        }
    }

    fn spawn_steam(&mut self, at: Vec3, count: usize) {
        if self.particles.len() > 1300 {
            return;
        }
        for _ in 0..count {
            let a = macroquad::rand::gen_range(0.0f32, std::f32::consts::TAU);
            let r = macroquad::rand::gen_range(0.1f32, 1.0);
            let pos = at + vec3(a.cos() * r * 0.5, 0.08, a.sin() * r * 0.5);
            let vel = vec3(
                a.cos() * r * 0.45,
                1.4 + macroquad::rand::gen_range(0.0f32, 1.4),
                a.sin() * r * 0.45,
            );
            let life = macroquad::rand::gen_range(0.6f32, 1.4);
            self.particles.push(Particle {
                pos,
                vel,
                life,
                max_life: life,
                size: macroquad::rand::gen_range(0.07f32, 0.16),
                color: Color::new(0.82, 0.86, 0.86, 0.55),
                floor: at.y - 0.05,
                splash: false,
            });
        }
    }

    fn update_water_fx(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);

        // Emit droplets from every active leak.
        let mut waterfalls = std::mem::take(&mut self.waterfalls);
        for wf in &mut waterfalls {
            wf.life -= dt;
            wf.acc += dt * 90.0;
            while wf.acc >= 1.0 {
                wf.acc -= 1.0;
                if self.particles.len() > 1400 {
                    break;
                }
                let x = wf.x + macroquad::rand::gen_range(-0.28f32, 0.28);
                let z = wf.z + macroquad::rand::gen_range(-0.28f32, 0.28);
                let speed = macroquad::rand::gen_range(5.0f32, 9.5);
                let life = (wf.top - wf.bottom).max(0.5) / speed + 0.6;
                self.particles.push(Particle {
                    pos: vec3(x, wf.top - 0.05, z),
                    vel: vec3(
                        macroquad::rand::gen_range(-0.35f32, 0.35),
                        -speed,
                        macroquad::rand::gen_range(-0.35f32, 0.35),
                    ),
                    life,
                    max_life: life,
                    size: macroquad::rand::gen_range(0.050f32, 0.100),
                    color: Color::new(0.55, 0.82, 0.92, 0.90),
                    floor: wf.bottom,
                    splash: true,
                });
            }
        }
        waterfalls.retain(|w| w.life > 0.0);
        self.waterfalls = waterfalls;

        // Integrate.
        let mut impacts: Vec<Vec3> = Vec::new();
        for p in &mut self.particles {
            p.life -= dt;
            p.vel.y -= 16.0 * dt;
            p.pos += p.vel * dt;
            if p.splash && p.pos.y <= p.floor {
                p.life = 0.0;
                impacts.push(vec3(p.pos.x, p.floor, p.pos.z));
            }
            if p.pos.y < 1.0 || self.world.density_at(p.pos) > 0.0 {
                p.life = 0.0;
            }
        }
        self.particles.retain(|p| p.life > 0.0);

        for at in impacts.into_iter().take(24) {
            self.spawn_splash(at, 2, 1.6, false);
        }
    }

    fn draw_water_fx(&self, materials: &Materials, right: Vec3, up: Vec3) {
        if self.particles.is_empty() && self.waterfalls.is_empty() {
            return;
        }
        let mut vertices: Vec<Vertex> = Vec::with_capacity(self.particles.len() * 4 + 64);
        let mut indices: Vec<u16> = Vec::with_capacity(self.particles.len() * 6 + 96);
        // A visible falling stream, not just sparse droplets. Two crossed
        // camera-facing ribbons give the pour/leak a continuous column.
        let width = 0.10;
        for wf in &self.waterfalls {
            let alpha = ((wf.life / wf.max_life).min(1.0) * 0.58).clamp(0.0, 0.58);
            let col = [150u8, 205, 225, (alpha * 255.0) as u8];
            let h1 = vec3(right.x, 0.0, right.z) * width;
            let h2 = vec3(-right.z, 0.0, right.x) * width;
            for h in [h1, h2] {
                let n = h.cross(vec3(0.0, 1.0, 0.0)).normalize_or_zero();
                let q = [
                    vec3(wf.x - h.x, wf.bottom, wf.z - h.z),
                    vec3(wf.x + h.x, wf.bottom, wf.z + h.z),
                    vec3(wf.x + h.x, wf.top, wf.z + h.z),
                    vec3(wf.x - h.x, wf.top, wf.z - h.z),
                ];
                add_quad(&mut vertices, &mut indices, q, n, col, 0.0);
            }
        }
        for p in &self.particles {
            if vertices.len() + 4 > 60_000 {
                break;
            }
            let t = (p.life / p.max_life).clamp(0.0, 1.0);
            let fade = (t * 1.5).min(1.0);
            let col = [
                (p.color.r * 255.0) as u8,
                (p.color.g * 255.0) as u8,
                (p.color.b * 255.0) as u8,
                (p.color.a * fade * 255.0) as u8,
            ];
            let s = p.size * (0.55 + 0.45 * t);
            let rr = right * s;
            let uu = up * s;
            let base = vertices.len() as u16;
            // Diamond-shaped billboard: reads as a droplet at small sizes.
            let corners = [
                p.pos + rr,
                p.pos + uu,
                p.pos - rr,
                p.pos - uu,
            ];
            for c in corners {
                vertices.push(Vertex {
                    position: c,
                    uv: vec2(0.0, 0.0),
                    color: col,
                    normal: vec4(0.0, 1.0, 0.0, 0.0),
                });
            }
            indices.extend_from_slice(&[
                base,
                base + 1,
                base + 2,
                base,
                base + 2,
                base + 3,
            ]);
        }
        let mesh = Mesh {
            vertices,
            indices,
            texture: Some(self.texture.clone()),
        };
        gl_use_material(&materials.splash);
        draw_mesh(&mesh);
        gl_use_default_material();
    }

    fn frame(
        &mut self,
        dt: f32,
        settings: &mut Settings,
        inventory: &mut Inventory,
        materials: &Materials,
        texture: &Texture2D,
    ) -> bool {
        self.frame += 1;
        // Explicit clear resets both colour and depth. Macroquad keeps the
        // depth buffer between frames otherwise, which made the terrain fail
        // its depth test after the first frame.
        clear_background(Color::new(0.008, 0.013, 0.022, 1.0));
        self.elapsed += dt;
        self.action_cooldown = (self.action_cooldown - dt).max(0.0);
        self.place_cooldown = (self.place_cooldown - dt).max(0.0);
        self.toast_timer = (self.toast_timer - dt).max(0.0);

        if let Some(f) = self.force_menu_frame {
            if self.frame == f {
                self.set_menu(true);
                if let Ok(v) = std::env::var("AETHERIA_TAB") {
                    self.menu_tab = v.parse::<usize>().unwrap_or(0).min(2);
                }
            }
        }
        if let Some(f) = self.force_inventory_frame {
            if self.frame == f {
                self.set_inventory(true);
            }
        }
        if std::env::var("AETHERIA_WHEEL").is_ok() && self.frame == 14 {
            self.set_wheel(true);
        }
        // Validation helper: drop a few rotatable pieces in front of the player.
        if std::env::var("AETHERIA_BUILD").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let side = vec3(yaw.cos(), 0.0, yaw.sin());
            let base = p + f * 5.0;
            let ground = self.world.surface_height(base.x, base.z);
            let mk = |point: Vec3| world::RayHit {
                point,
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            inventory.select(2);
            self.build_tool = BuildTool::Wall;
            self.piece_rotation = 0;
            self.place_piece(&mk(vec3(base.x, ground, base.z)), inventory);
            inventory.select(3);
            self.build_tool = BuildTool::Wall;
            self.piece_rotation = 1;
            self.place_piece(
                &mk(vec3(base.x + side.x * 4.0, ground, base.z + side.z * 4.0)),
                inventory,
            );
            inventory.select(4);
            self.build_tool = BuildTool::Floor;
            self.piece_rotation = 0;
            self.place_piece(
                &mk(vec3(base.x - side.x * 3.5, ground, base.z - side.z * 3.5)),
                inventory,
            );
            inventory.select(6);
            self.build_tool = BuildTool::Roof;
            self.piece_rotation = 0;
            self.place_piece(
                &mk(vec3(base.x + side.x * 2.5, ground, base.z + side.z * 2.5)),
                inventory,
            );
            self.build_tool = BuildTool::Wall;
            self.piece_rotation = 0;
            self.notify("Piezas de prueba colocadas");
        }
        // Validation helper: showcase the new piece shapes in a row.
        if std::env::var("AETHERIA_SHAPE").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let base = p + f * 8.0;
            let ground = self.world.surface_height(base.x, base.z).round();
            let mk = |point: Vec3| world::RayHit {
                point,
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            let place = |this: &mut Self,
                         inventory: &mut Inventory,
                         tool: BuildTool,
                         rot: i32,
                         dx: f32,
                         dz: f32,
                         level: i32| {
                inventory.select(6);
                this.build_tool = tool;
                this.piece_rotation = rot;
                this.place_piece(
                    &mk(vec3(base.x + dx, ground + level as f32, base.z + dz)),
                    inventory,
                );
            };
            place(self, inventory, BuildTool::Block, 0, -3.4, 0.0, 0);
            place(self, inventory, BuildTool::Slab, 0, -1.7, 0.0, 0);
            place(self, inventory, BuildTool::Stairs, 0, 0.0, 0.0, 0);
            place(self, inventory, BuildTool::Stairs, 1, 1.7, 0.0, 0);
            place(self, inventory, BuildTool::Roof, 0, 3.4, 0.0, 0);
            // A four-piece climbable flight.
            for i in 0..4 {
                place(
                    self,
                    inventory,
                    BuildTool::Stairs,
                    2,
                    -3.0,
                    -2.0 - i as f32,
                    i,
                );
            }
            self.build_tool = BuildTool::Block;
            self.piece_rotation = 0;
            self.notify("Formas de prueba colocadas");
        }
        // Validation helper: place blocks on top of a built floor.
        if std::env::var("AETHERIA_STACK").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let base = p + f * 7.0;
            let ground = self.world.surface_height(base.x, base.z).round();
            let mk = |point: Vec3| world::RayHit {
                point,
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            inventory.select(2);
            self.build_tool = BuildTool::Floor;
            self.piece_rotation = 0;
            self.place_piece(&mk(vec3(base.x, ground, base.z)), inventory);
            let mut surface = ground + 0.14;
            for _ in 0..2 {
                let eye = vec3(base.x, ground + 4.0, base.z);
                let target = vec3(base.x, surface, base.z);
                let dir = (target - eye).normalize_or_zero();
                let Some(sh) =
                    raycast_built_structures(&self.structures, eye, dir, 12.0)
                else {
                    break;
                };
                inventory.select(6);
                self.build_tool = BuildTool::Block;
                self.place_piece(&sh.as_ray_hit(), inventory);
                surface += 1.0;
            }
            self.build_tool = BuildTool::Block;
            self.notify("Bloques apilados sobre el piso");
        }
        // Validation helper: place a marker, edit the terrain, save and exit.
        if std::env::var("AETHERIA_SAVETEST").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let base = p + f * 6.0;
            let ground = self.world.surface_height(base.x, base.z).round();
            let mk = |point: Vec3| world::RayHit {
                point,
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            inventory.select(6);
            self.build_tool = BuildTool::Block;
            self.piece_rotation = 0;
            self.place_piece(&mk(vec3(base.x, ground, base.z)), inventory);
            self.place_piece(&mk(vec3(base.x, ground + 1.0, base.z)), inventory);
            // A visible terrain edit exercises the edit-log replay on load.
            let edit_center = base + vec3(2.0, -0.4, 0.0);
            let (min, max) =
                self.world.edit_sphere(edit_center, 1.1, false, Substance::Grass);
            self.edit_log.push(SavedEdit {
                center: edit_center,
                radius: 1.1,
                add: false,
                substance: Substance::Grass.id(),
            });
            self.mark_dirty(min, max);
            // A finite bucket pool also exercises fluid persistence.
            self.water_charges = 8;
            self.place_fluid(
                &mk(vec3(base.x - f.x * 2.0 + 1.5, ground, base.z - f.z * 2.0)),
                FluidKind::Water,
            );
            self.save_requested = true;
            self.exit_requested = true;
            self.notify("SAVETEST: guardando y saliendo");
        }
        // Validation helper: build a small wooden house out of 1 m blocks.
        if std::env::var("AETHERIA_HOUSE").is_ok() && self.frame == 8 {
            // Fixed relative to the world spawn so the camera can be moved
            // independently for screenshots.
            let spawn = self.world.find_spawn();
            let f = vec3(0.35f32.sin(), 0.0, -0.35f32.cos());
            let origin = spawn + f * 11.0;
            let bx = origin.x.floor();
            let bz = origin.z.floor();
            let g = self.world.surface_height(origin.x, origin.z).round();
            let mk = |point: Vec3| world::RayHit {
                point,
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            self.build_tool = BuildTool::Block;
            self.piece_rotation = 0;
            let mut blocks = 0usize;
            let put = |this: &mut Self,
                           inventory: &mut Inventory,
                           slot: usize,
                           x: i32,
                           z: i32,
                           level: i32,
                           blocks: &mut usize| {
                inventory.select(slot);
                this.place_piece(
                    &mk(vec3(bx + x as f32, g + level as f32, bz + z as f32)),
                    inventory,
                );
                *blocks += 1;
            };
            // Stone floor.
            for x in 0..6 {
                for z in 0..4 {
                    put(self, inventory, 2, x, z, 0, &mut blocks);
                }
            }
            // Wood walls with a two block doorway and windows on the near
            // (south, z == 3) face.
            for level in 1..=3 {
                for x in 0..6 {
                    for z in 0..4 {
                        let edge = x == 0 || x == 5 || z == 0 || z == 3;
                        if !edge {
                            continue;
                        }
                        if z == 3 && (x == 2 || x == 3) && level <= 2 {
                            continue; // doorway
                        }
                        if level == 2 && z == 3 && (x == 1 || x == 4) {
                            continue; // windows
                        }
                        put(self, inventory, 6, x, z, level, &mut blocks);
                    }
                }
            }
            // Wooden ceiling.
            for x in 0..6 {
                for z in 0..4 {
                    put(self, inventory, 6, x, z, 4, &mut blocks);
                }
            }
            // Gable ends: fill the strip between ceiling and roof.
            for z in 1..=2 {
                put(self, inventory, 6, 0, z, 5, &mut blocks);
                put(self, inventory, 6, 5, z, 5, &mut blocks);
            }
            // Two-slope gable roof out of wedges (R = 180 / 0 degrees).
            self.build_tool = BuildTool::Roof;
            for x in 0..6 {
                self.piece_rotation = 2;
                put(self, inventory, 6, x, 0, 5, &mut blocks);
                put(self, inventory, 6, x, 1, 6, &mut blocks);
                self.piece_rotation = 0;
                put(self, inventory, 6, x, 2, 6, &mut blocks);
                put(self, inventory, 6, x, 3, 5, &mut blocks);
            }
            self.build_tool = BuildTool::Block;
            self.piece_rotation = 0;
            self.build_tool = BuildTool::Block;
            self.notify(format!(
                "Casa de prueba: {} bloques en {:.0},{:.0}",
                blocks, bx + 2.5, bz + 2.0
            ));
            println!("house at {:.1} {:.1} {:.1}", bx + 2.5, g, bz + 2.0);
        }
        // Validation helper: flood the ground with many water buckets.
        if std::env::var("AETHERIA_FLOOD").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let base = p + f * 9.0;
            let ground = self.world.surface_height(base.x, base.z);
            self.water_charges = 64;
            for dz in -3i32..=3 {
                for dx in -3i32..=3 {
                    let hit = world::RayHit {
                        point: vec3(
                            base.x + dx as f32 * 2.0,
                            ground,
                            base.z + dz as f32 * 2.0,
                        ),
                        normal: vec3(0.0, 1.0, 0.0),
                        substance: Substance::Grass,
                        distance: 0.0,
                    };
                    self.place_fluid(&hit, FluidKind::Water);
                }
            }
            self.notify("Inundacion de prueba");
        }
        // Validation helper: pour lava into natural sea/river water.
        if std::env::var("AETHERIA_LAVATEST").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let sea = self.world.params.sea_level;
            let mut found = None;
            'find: for r in 2..40 {
                for i in 0..72 {
                    let a = i as f32 / 72.0 * std::f32::consts::TAU;
                    let x = p.x + a.cos() * r as f32;
                    let z = p.z + a.sin() * r as f32;
                    if self.world.is_wet_column(x, z) {
                        found = Some((x, z));
                        break 'find;
                    }
                }
            }
            if let Some((x, z)) = found {
                self.player.pos = vec3(x, sea + 3.0, z + 5.0);
                self.player.yaw = 0.0;
                self.player.pitch = -0.55;
                self.player.flying = true;
                let hit = world::RayHit {
                    point: vec3(x, sea, z),
                    normal: vec3(0.0, 1.0, 0.0),
                    substance: Substance::Sand,
                    distance: 0.0,
                };
                self.place_fluid(&hit, FluidKind::Lava);
                self.notify("Lava vertida en el agua natural");
            }
        }
        // Validation helper: pour one charge at the player's feet, empty the
        // bucket, and stand in the local pool so the conservative refill runs.
        if std::env::var("AETHERIA_BUCKETTEST").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let ground = self.world.surface_height(p.x, p.z);
            let hit = world::RayHit {
                point: vec3(p.x, ground, p.z),
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            self.water_charges = 8;
            self.place_fluid(&hit, FluidKind::Water);
            self.water_charges = 0;
            self.player.pos = vec3(p.x, ground + 0.02, p.z);
            self.player.flying = false;
            self.notify("Cubeta 0/8; charco local para recargar");
        }
        // Validation helper: plant a tree in front and check the pick ray.
        if std::env::var("AETHERIA_TREETEST").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let ground = self.world.surface_height(p.x, p.z);
            let hit = world::RayHit {
                point: vec3(p.x + f.x * 7.0, ground, p.z + f.z * 7.0),
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            self.plant_tree_at(&hit);
            let tree = *self.world.trees.last().unwrap();
            let eye = self.player.eye();
            let target = vec3(tree.x, tree.ground + tree.height * 0.7, tree.z);
            let dir = (target - eye).normalize_or_zero();
            println!("tree pick: {:?}", self.pick_tree(eye, dir, 40.0));
            self.build_tool = BuildTool::Tree;
        }
        // Validation helper: place one water pool and one lava pool.
        if std::env::var("AETHERIA_FLUIDS").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let side = vec3(yaw.cos(), 0.0, yaw.sin());
            let ground = self.world.surface_height(p.x, p.z);
            let mk = |point: Vec3| world::RayHit {
                point,
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            self.place_fluid(
                &mk(vec3(
                    p.x + f.x * 5.0 + side.x * 2.0,
                    ground,
                    p.z + f.z * 5.0 + side.z * 2.0,
                )),
                FluidKind::Water,
            );
            self.place_fluid(
                &mk(vec3(
                    p.x + f.x * 8.0 - side.x * 2.0,
                    ground,
                    p.z + f.z * 8.0 - side.z * 2.0,
                )),
                FluidKind::Lava,
            );
            self.notify("Piscinas de prueba");
        }
        // Validation helper: dig a basin and pour water at its rim, so the
        // flow has to run downhill and fall over the lip.
        if std::env::var("AETHERIA_WATERPIT").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let f = vec3(self.player.yaw.sin(), 0.0, -self.player.yaw.cos());
            let base = p + f * 7.5;
            let ground = self.world.surface_height(base.x, base.z);
            let (min, max) = self.world.edit_sphere(
                vec3(base.x, ground - 1.6, base.z),
                2.0,
                false,
                Substance::Grass,
            );
            self.mark_dirty(min, max);
            let rim = vec3(base.x + 2.15, ground, base.z);
            let rim_ground = self.world.surface_height(rim.x, rim.z);
            let hit = world::RayHit {
                point: vec3(rim.x, rim_ground, rim.z),
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            self.water_charges = 8;
            self.place_fluid(&hit, FluidKind::Water);
            self.player.pos = base + vec3(0.0, 9.0, 7.5);
            self.player.flying = true;
            self.player.pitch = -0.72;
            self.notify("Prueba: charco sobre una cuenca");
        }
        // Validation helper: a raised stone mound with water on top, so the
        // stream has to run over the edge and fall.
        if std::env::var("AETHERIA_WATERFALL").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let f = vec3(self.player.yaw.sin(), 0.0, -self.player.yaw.cos());
            let base = p + f * 8.5;
            let ground = self.world.surface_height(base.x, base.z);
            let (min, max) = self.world.edit_sphere(
                vec3(base.x, ground + 1.15, base.z),
                2.1,
                true,
                Substance::Stone,
            );
            self.mark_dirty(min, max);
            let top = self.world.surface_height(base.x, base.z);
            let hit = world::RayHit {
                point: vec3(base.x, top, base.z),
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Stone,
                distance: 0.0,
            };
            self.water_charges = 8;
            self.place_fluid(&hit, FluidKind::Water);
            self.place_fluid(&hit, FluidKind::Water);
            self.player.pos = base + vec3(0.0, 4.0, 8.5);
            self.player.flying = true;
            self.player.pitch = -0.38;
            self.notify("Prueba: agua cayendo por un monticulo");
        }
        // Validation helper: water and lava in the same spot (contact + visuals).
        if std::env::var("AETHERIA_MIXTEST").is_ok() && self.frame == 8 {
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let f = vec3(yaw.sin(), 0.0, -yaw.cos());
            let base = p + f * 6.0;
            let ground = self.world.surface_height(base.x, base.z);
            let hit = world::RayHit {
                point: vec3(base.x, ground, base.z),
                normal: vec3(0.0, 1.0, 0.0),
                substance: Substance::Grass,
                distance: 0.0,
            };
            self.place_fluid(&hit, FluidKind::Water);
            self.place_fluid(&hit, FluidKind::Lava);
            self.notify("Agua + lava de prueba");
        }
        // Validation helper: pour water into the sea in front of the camera.
        if std::env::var("AETHERIA_FX").is_ok() && self.frame == 8 {
            let sea = self.world.params.sea_level;
            let p = self.player.pos;
            let yaw = self.player.yaw;
            let fwd = vec3(yaw.sin(), 0.0, -yaw.cos());
            let mut found = None;
            let mut r = 3.0f32;
            while r < 90.0 {
                let x = p.x + fwd.x * r;
                let z = p.z + fwd.z * r;
                if x > 2.0
                    && z > 2.0
                    && x < WORLD_X as f32 - 2.0
                    && z < WORLD_Z as f32 - 2.0
                    && self.world.is_submerged(vec3(x, sea - 0.5, z), sea)
                {
                    found = Some((x, z));
                    break;
                }
                r += 1.2;
            }
            if let Some((x, z)) = found {
                self.waterfalls.push(Waterfall {
                    x,
                    z,
                    top: sea + 6.0,
                    bottom: sea,
                    life: 60.0,
                    max_life: 60.0,
                    acc: 0.0,
                });
                self.spawn_splash(vec3(x, sea + 0.05, z), 60, 3.6, false);
                println!("fx: water at {:.1},{:.1} (r={:.1})", x, z, r);
            }
        }

        if !self.menu_open && !self.inventory_open && !self.wheel_open {
            settings.time_hours =
                (settings.time_hours + settings.time_speed * dt).rem_euclid(24.0);
        }

        if is_key_pressed(KeyCode::G)
            && !self.menu_open
            && !self.inventory_open
        {
            self.set_wheel(!self.wheel_open);
        }
        if self.wheel_open {
            if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Tab) {
                self.set_wheel(false);
            }
        } else {
            if is_key_pressed(KeyCode::E) {
                if self.menu_open {
                    self.set_menu(false);
                }
                self.set_inventory(!self.inventory_open);
            }
            if is_key_pressed(KeyCode::Tab) || is_key_pressed(KeyCode::Escape) {
                if self.inventory_open {
                    self.set_inventory(false);
                } else {
                    self.set_menu(!self.menu_open);
                }
            }
        }
        if is_key_pressed(KeyCode::F3) {
            settings.show_debug = !settings.show_debug;
        }
        if is_key_pressed(KeyCode::F5) {
            self.third_person = !self.third_person;
            self.notify(if self.third_person {
                "Camara en tercera persona"
            } else {
                "Camara en primera persona"
            });
        }

        if self.menu_open || self.inventory_open || self.wheel_open {
            self.hit = None;
            self.structure_hit = None;
        } else {
            self.update_play(dt, settings, inventory, texture);
        }

        self.update_grass(texture, settings.grass);
        self.stream_meshes(settings);
        self.update_water_fx(dt);
        self.update_fluid_sims(dt);
        self.resolve_fluid_contacts();
        self.update_bucket_refill(dt);

        self.draw_scene(settings, materials);
        self.draw_hud(settings, inventory);
        if self.inventory_open {
            self.draw_inventory(inventory);
        }
        if self.wheel_open {
            self.draw_wheel();
        }

        let mut regen = false;
        if self.menu_open {
            regen = self.draw_menu(settings);
        }

        self.finish_frame();
        regen
    }

    fn update_play(
        &mut self,
        dt: f32,
        settings: &mut Settings,
        inventory: &mut Inventory,
        _texture: &Texture2D,
    ) {
        if !self.ignore_look {
            // macroquad returns (last - current), i.e. the opposite of the
            // physical mouse movement. Negate it so right looks right and up
            // looks up. The "invert" option then flips both axes.
            let delta = -mouse_delta_position();
            if delta.length_squared() > 0.0 && delta.length() < 3.0 {
                let invert = settings.invert_mouse;
                let look_speed = settings.sensitivity * 12.0;
                self.player.look_at_yaw_pitch(
                    delta.x,
                    delta.y,
                    look_speed,
                    invert,
                );
            }
        } else {
            self.ignore_look = false;
        }

        let keys = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
            KeyCode::Key9,
            KeyCode::Key0,
            KeyCode::Minus,
            KeyCode::Equal,
            KeyCode::LeftBracket,
        ];
        for (i, key) in keys.iter().enumerate() {
            if is_key_pressed(*key) {
                inventory.select(i);
            }
        }
        let (_, wheel) = mouse_wheel();
        if wheel.abs() > 0.05 {
            inventory.cycle(if wheel > 0.0 { -1 } else { 1 });
        }

        if is_key_pressed(KeyCode::F) {
            self.player.flying = !self.player.flying;
            self.player.vel.y = 0.0;
            self.notify(if self.player.flying {
                "Vuelo activado"
            } else {
                "Vuelo desactivado"
            });
        }
        if is_key_pressed(KeyCode::R) {
            self.piece_rotation = (self.piece_rotation + 1) % 4;
            self.notify(format!(
                "Rotacion de la pieza: {} grados",
                self.piece_rotation * 90
            ));
        }
        if is_key_pressed(KeyCode::B) {
            self.build_tool = BuildTool::Block;
            self.notify("Herramienta: Bloque de 1 m");
        }
        if is_key_pressed(KeyCode::V) {
            self.build_tool = BuildTool::Sphere;
            self.notify("Herramienta: Pincel");
        }
        if is_key_pressed(KeyCode::T) {
            self.build_tool = BuildTool::Roof;
            self.notify("Herramienta: Tejado (R orienta la pendiente)");
        }
        if is_key_pressed(KeyCode::L) {
            self.build_tool = BuildTool::Slab;
            self.notify("Herramienta: Losa (media altura)");
        }
        if is_key_pressed(KeyCode::K) {
            self.build_tool = BuildTool::Stairs;
            self.notify("Herramienta: Escalera (R orienta)");
        }
        if is_key_down(KeyCode::LeftControl) && is_key_pressed(KeyCode::S) {
            self.save_requested = true;
            self.notify("Guardando partida...");
        }
        if is_key_pressed(KeyCode::Z) {
            match self.history.pop() {
                Some(EditAction::Placed) => {
                    if self.structures.pop().is_some() {
                        self.rebuild_structures();
                        self.structure_hit = None;
                        self.notify("Deshacer: pieza retirada");
                        self.action_cooldown = 0.12;
                    }
                }
                Some(EditAction::Removed(structure)) => {
                    self.structures.push(structure);
                    self.rebuild_structures();
                    self.structure_hit = None;
                    self.notify("Deshacer: pieza restaurada");
                    self.action_cooldown = 0.12;
                }
                None => self.notify("Nada que deshacer"),
            }
        }

        let yaw = self.player.yaw;
        let forward = vec3(yaw.sin(), 0.0, -yaw.cos());
        let right = vec3(yaw.cos(), 0.0, yaw.sin());
        let mut wish = Vec3::ZERO;
        if is_key_down(KeyCode::W) {
            wish += forward;
        }
        if is_key_down(KeyCode::S) {
            wish -= forward;
        }
        if is_key_down(KeyCode::D) {
            wish += right;
        }
        if is_key_down(KeyCode::A) {
            wish -= right;
        }
        if wish.length_squared() > 1.0 {
            wish = wish.normalize();
        }

        let jump = is_key_down(KeyCode::Space);
        let descend = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::C);
        let sprint = is_key_down(KeyCode::LeftShift) && !self.player.flying;
        let was_in_water = self.player.in_water;
        let sea = self.world.params.sea_level;

        self.player.update(
            &self.world,
            dt,
            wish,
            jump,
            descend,
            sprint,
            settings.gravity,
            sea,
        );

        if !was_in_water && self.player.in_water {
            self.spawn_splash(
                vec3(self.player.pos.x, sea + 0.06, self.player.pos.z),
                34,
                3.2,
                false,
            );
        }
        if self.player.in_water && self.player.vel.length_squared() > 1.2 {
            self.splash_timer -= dt;
            if self.splash_timer <= 0.0 {
                self.spawn_splash(
                    vec3(self.player.pos.x, sea + 0.05, self.player.pos.z),
                    4,
                    1.5,
                    false,
                );
                self.splash_timer = 0.20;
            }
        } else {
            self.splash_timer = 0.0;
        }

        if self.player.pos.y < 0.4 {
            self.reset_player();
        }

        let (aim_eye, aim_dir) = self.camera_pose();
        let reach = if self.third_person { 12.5 } else { 8.5 };
        self.hit = self.world.raycast(aim_eye, aim_dir, reach);
        self.structure_hit =
            raycast_built_structures(&self.structures, aim_eye, aim_dir, reach);

        let left = is_mouse_button_down(MouseButton::Left);
        if left && self.action_cooldown <= 0.0 {
            // Picking a built piece back up has priority over the terrain.
            let mut piece_removed = false;
            if let Some(sh) = self.structure_hit {
                let terrain_blocked = self
                    .hit
                    .map(|h| h.distance + 0.2 < sh.distance)
                    .unwrap_or(false);
                if !terrain_blocked {
                    let removed = self.structures.remove(sh.index);
                    self.history.push(EditAction::Removed(removed));
                    if self.history.len() > 96 {
                        self.history.remove(0);
                    }
                    self.rebuild_structures();
                    self.structure_hit = None;
                    inventory.add(removed.substance, 1);
                    self.notify(format!("{} retirado", removed.substance.name()));
                    self.action_cooldown = 0.18;
                    self.hit = None;
                    piece_removed = true;
                }
            }
            if !piece_removed {
            let mut tree_mined = false;
            if let Some((ti, t)) = self.pick_tree(aim_eye, aim_dir, reach) {
                let terrain_blocked = self
                    .hit
                    .map(|h| h.distance + 0.2 < t)
                    .unwrap_or(false);
                if !terrain_blocked {
                    self.tree_alive[ti] = false;
                    self.rebuild_shadows();
                    inventory.add(Substance::Wood, 6);
                    inventory.add(Substance::Leaves, 2);
                    self.notify("Arbol talado: +6 Madera, +2 Hojas");
                    self.action_cooldown = 0.32;
                    self.hit = None;
                    tree_mined = true;
                }
            }
            if !tree_mined {
            if let Some(hit) = self.hit {
                let radius = settings.brush;
                let center = hit.point + aim_dir * (radius * 0.12);
                let mined = self
                    .world
                    .dominant_substance(center, radius.min(2.4));
                let (min, max) = self.world.edit_sphere(center, radius, false, mined);
                self.edit_log.push(SavedEdit {
                    center,
                    radius,
                    add: false,
                    substance: mined.id(),
                });
                let skirt_changed = self.world.mark_edited(min, max);
                // Only flood when the new cavity really reaches existing
                // water through air; a dry hole in the middle of the land
                // stays completely dry.
                let flood = self.world.flood_after_edit(center, radius, sea);
                if flood.changed {
                    self.world.rebuild_water_render();
                }
                if skirt_changed || flood.changed {
                    self.rebuild_water();
                }
                if flood.changed {
                    self.notify("El agua se drena hacia el hueco");
                }
                if flood.connected {
                    if center.y > sea - 0.8 {
                        self.add_waterfall(center.x, center.z, sea);
                    }
                    self.spawn_splash(hit.point + hit.normal * 0.12, 16, 2.8, false);
                }
                self.mark_dirty(min, max);
                if mined.is_solid() {
                    let amount = (radius * 1.15).round().clamp(1.0, 8.0) as u32;
                    inventory.add(mined, amount);
                }
                self.action_cooldown = 0.16;
                self.hit = None;
            }
            }
            }
        }

        let right_click = is_mouse_button_down(MouseButton::Right);
        if right_click && self.place_cooldown <= 0.0 {
            let use_built = !matches!(
                self.build_tool,
                BuildTool::Sphere | BuildTool::Water | BuildTool::Lava | BuildTool::Tree
            );
            let target = if use_built {
                self.placement_hit()
            } else {
                self.hit
            };
            if let Some(hit) = target {
                match self.build_tool {
                    BuildTool::Sphere => {
                        let stack = inventory.selected_stack();
                        if !stack.substance.can_brush() {
                            self.notify(
                                "Madera/Hojas no van con el pincel: usa Bloque/Tejado/Pared o planta un arbol",
                            );
                            self.place_cooldown = 0.40;
                        } else if stack.count > 0 {
                            let radius = settings.brush;
                            let center =
                                hit.point + hit.normal * (radius * 0.70 + 0.22);
                            let in_water = center.y < sea + 1.0
                                && self.world.is_wet_column(center.x, center.z);
                            let (min, max) = self.world.edit_sphere(
                                center,
                                radius,
                                true,
                                stack.substance,
                            );
                            self.edit_log.push(SavedEdit {
                                center,
                                radius,
                                add: true,
                                substance: stack.substance.id(),
                            });
                            if in_water {
                                self.spawn_splash(
                                    hit.point + hit.normal * 0.2,
                                    8,
                                    1.8,
                                    false,
                                );
                            }
                            if self.world.mark_edited(min, max) {
                                self.rebuild_water();
                            }
                            if self.dry_water_columns(center, radius) {
                                self.world.rebuild_water_render();
                                self.rebuild_water();
                            }
                            self.mark_dirty(min, max);
                            inventory.consume_selected();
                            self.notify(format!("Colocando {}", stack.substance.name()));
                            self.place_cooldown = 0.20;
                            self.hit = None;
                        } else {
                            self.notify("Ese espacio del inventario esta vacio");
                            self.place_cooldown = 0.35;
                        }
                    }
                    BuildTool::Block
                    | BuildTool::Slab
                    | BuildTool::Stairs
                    | BuildTool::Roof
                    | BuildTool::Wall
                    | BuildTool::Floor => {
                        self.place_piece(&hit, inventory);
                        self.hit = None;
                    }
                    BuildTool::Water => {
                        self.place_fluid(&hit, FluidKind::Water);
                        self.hit = None;
                    }
                    BuildTool::Lava => {
                        self.place_fluid(&hit, FluidKind::Lava);
                        self.hit = None;
                    }
                    BuildTool::Tree => {
                        self.plant_tree_at(&hit);
                        self.hit = None;
                    }
                }
            }
        }
    }

    fn reset_player(&mut self) {
        let mut p = self.world.find_spawn();
        for _ in 0..24 {
            if self.world.is_solid_at(p + vec3(0.0, 0.35, 0.0)) {
                p.y += 1.0;
            } else {
                break;
            }
        }
        self.spawn = p;
        self.player.pos = p;
        self.player.vel = Vec3::ZERO;
        self.player.flying = false;
        self.notify("Jugador reubicado en la superficie");
    }

    fn mark_dirty(&mut self, min: Vec3, max: Vec3) {
        // Rebuild the local grass patch so blades do not float over an edit.
        self.grass_center = vec3(1.0e9, 0.0, 1.0e9);
        for sim in &mut self.fluid_sims {
            sim.invalidate(min, max);
        }
        let c0 = (min / CHUNK_SIZE as f32).floor().as_ivec3() - ivec3(1, 1, 1);
        let c1 = (max / CHUNK_SIZE as f32).floor().as_ivec3() + ivec3(1, 1, 1);
        for y in c0.y.max(0)..=c1.y.min(CHUNKS_Y - 1) {
            for x in c0.x.max(0)..=c1.x.min(CHUNKS_X - 1) {
                for z in c0.z.max(0)..=c1.z.min(CHUNKS_Z - 1) {
                    self.dirty.insert(ivec3(x, y, z));
                }
            }
        }
    }

    fn stream_meshes(&mut self, settings: &mut Settings) {
        let center = (self.player.pos / CHUNK_SIZE as f32).floor().as_ivec3();
        let radius_m = settings.render_distance as f32 * CHUNK_SIZE as f32 + 22.0;
        let radius2 = radius_m * radius_m;

        let mut jobs: Vec<(f32, IVec3)> = Vec::new();
        let mut seen: HashSet<IVec3> = HashSet::new();

        for &c in self.dirty.iter() {
            if c.x < 0 || c.y < 0 || c.z < 0 || c.x >= CHUNKS_X || c.y >= CHUNKS_Y || c.z >= CHUNKS_Z {
                continue;
            }
            let cc = c.as_vec3() * CHUNK_SIZE as f32
                + vec3(CHUNK_SIZE as f32 * 0.5, CHUNK_SIZE as f32 * 0.5, CHUNK_SIZE as f32 * 0.5);
            let d = cc.distance(self.player.pos);
            if d * d <= radius2 && seen.insert(c) {
                jobs.push((d, c));
            }
        }

        for cy in 0..CHUNKS_Y {
            for cx in 0..CHUNKS_X {
                for cz in 0..CHUNKS_Z {
                    let c = ivec3(cx, cy, cz);
                    if self.meshes.contains_key(&c) || !seen.insert(c) {
                        continue;
                    }
                    let cc = c.as_vec3() * CHUNK_SIZE as f32
                        + vec3(
                            CHUNK_SIZE as f32 * 0.5,
                            CHUNK_SIZE as f32 * 0.5,
                            CHUNK_SIZE as f32 * 0.5,
                        );
                    let d = cc.distance(self.player.pos);
                    if d * d <= radius2 {
                        jobs.push((d, c));
                    }
                }
            }
        }

        jobs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let budget = 3;
        for (_, c) in jobs.into_iter().take(budget) {
            let mesh = mesher::build_chunk_mesh(&self.world, c, &self.texture);
            self.meshes.insert(c, mesh);
            self.dirty.remove(&c);
        }

        let unload_m = radius_m + 64.0;
        let unload2 = unload_m * unload_m;
        let pp = self.player.pos;
        self.meshes.retain(|c, _| {
            let cc = c.as_vec3() * CHUNK_SIZE as f32
                + vec3(
                    CHUNK_SIZE as f32 * 0.5,
                    CHUNK_SIZE as f32 * 0.5,
                    CHUNK_SIZE as f32 * 0.5,
                );
            cc.distance_squared(pp) <= unload2 || *c == center
        });

        let _ = center;
    }

    fn draw_scene(&self, settings: &Settings, materials: &Materials) {
        let (eye, forward) = self.camera_pose();
        let mut sky = sky_info(settings, &self.world, eye);
        if self.fluid_sims.iter().any(|sim| {
            sim.kind == FluidKind::Water
                && sim
                    .surface_at_world(eye.x, eye.z)
                    .map_or(false, |level| eye.y < level)
        }) {
            sky.underwater = true;
        }
        let sw = screen_width();
        let sh = screen_height();

        // The 3D scene renders to an offscreen target so bloom, grading and
        // FXAA can be applied before the HUD.
        let mut scene_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, sw, sh));
        scene_cam.render_target = Some(materials.scene_target.clone());
        set_camera(&scene_cam);
        clear_background(Color::new(0.008, 0.013, 0.022, 1.0));

        let right = forward.cross(vec3(0.0, 1.0, 0.0)).normalize_or_zero();
        let right = if right.length_squared() < 0.1 {
            vec3(1.0, 0.0, 0.0)
        } else {
            right
        };
        let up = right.cross(forward).normalize_or_zero();
        let fov = (72.0f32 + if self.player.sprinting { 6.0 } else { 0.0 }).to_radians();

        // ---- Sky ------------------------------------------------------
        gl_use_material(&materials.sky);
        materials.sky.set_uniform("u_forward", forward);
        materials.sky.set_uniform("u_right", right);
        materials.sky.set_uniform("u_up", up);
        materials.sky.set_uniform("u_tan_half_fov", (fov * 0.5).tan());
        materials.sky.set_uniform("u_aspect", sw / sh.max(1.0));
        materials.sky.set_uniform("u_zenith", sky.zenith);
        materials.sky.set_uniform("u_horizon", sky.horizon);
        materials.sky.set_uniform("u_sun_color", sky.sun_color);
        materials.sky.set_uniform("u_sun_dir", sky.sun_dir);
        materials.sky.set_uniform("u_time", self.elapsed);
        materials.sky.set_uniform("u_night", sky.night);
        materials
            .sky
            .set_uniform("u_underwater", if sky.underwater { 1.0f32 } else { 0.0f32 });
        draw_rectangle(0.0, 0.0, sw, sh, WHITE);
        gl_use_default_material();

        // ---- Directional shadow map -----------------------------------
        let radius_m = settings.render_distance as f32 * CHUNK_SIZE as f32 + 30.0;
        let radius2 = radius_m * radius_m;
        let daylight = (1.0 - sky.night).clamp(0.0, 1.0);
        let shadow_strength = if !settings.shadows
            || std::env::var("AETHERIA_NOSHADOW").is_ok()
        {
            0.0
        } else {
            daylight * 0.68
        };
        let light_dir = vec3(
            sky.light_dir.x,
            sky.light_dir.y.max(0.20),
            sky.light_dir.z,
        )
        .normalize_or_zero();
        let shadow_center = eye + forward * 30.0;
        let shadow_half = 64.0f32;
        let shadow_radius2 = (shadow_half + 14.0) * (shadow_half + 14.0);
        let light_pos = shadow_center + light_dir * 150.0;
        let light_up = if light_dir.y.abs() > 0.96 {
            vec3(0.0, 0.0, 1.0)
        } else {
            vec3(0.0, 1.0, 0.0)
        };
        let light_vp = Mat4::orthographic_rh_gl(
            -shadow_half,
            shadow_half,
            -shadow_half,
            shadow_half,
            0.1,
            400.0,
        ) * Mat4::look_at_rh(light_pos, shadow_center, light_up);

        // Render the shadow map every other frame and reuse it in between:
        // the sun and camera move slowly, so a one-frame-old shadow map is
        // imperceptible and this roughly halves the shadow-map cost.
        if shadow_strength > 0.01 && self.frame % 2 == 1 {
            let shadow_cam = Camera3D {
                position: light_pos,
                target: shadow_center,
                up: light_up,
                fovy: shadow_half * 2.0,
                aspect: Some(1.0),
                projection: Projection::Orthographics,
                render_target: Some(materials.shadow_target.clone()),
                viewport: None,
                z_near: 0.1,
                z_far: 400.0,
            };
            set_camera(&shadow_cam);
            // White unpacks to depth > 1, i.e. "nothing occludes here".
            clear_background(Color::new(1.0, 1.0, 1.0, 1.0));
            gl_use_material(&materials.shadow_depth);
            for (coord, parts) in &self.meshes {
                let center = coord.as_vec3() * CHUNK_SIZE as f32
                    + vec3(
                        CHUNK_SIZE as f32 * 0.5,
                        CHUNK_SIZE as f32 * 0.5,
                        CHUNK_SIZE as f32 * 0.5,
                    );
                if (center - eye).length_squared() > shadow_radius2 {
                    continue;
                }
                for mesh in parts {
                    draw_mesh(mesh);
                }
            }
            for (i, (tree, mesh)) in self
                .world
                .trees
                .iter()
                .zip(self.tree_meshes.iter())
                .enumerate()
            {
                if !self.tree_alive.get(i).copied().unwrap_or(false) {
                    continue;
                }
                if (vec3(tree.x, tree.ground, tree.z) - eye).length_squared()
                    <= shadow_radius2
                {
                    draw_mesh(mesh);
                }
            }
            if !self.structure_mesh.vertices.is_empty() {
                draw_mesh(&self.structure_mesh);
            }
            set_default_camera();
        }

        // ---- 3D world -------------------------------------------------
        let camera = Camera3D {
            position: eye,
            target: eye + forward,
            up: vec3(0.0, 1.0, 0.0),
            fovy: fov,
            aspect: None,
            projection: Projection::Perspective,
            render_target: Some(materials.scene_target.clone()),
            viewport: None,
            z_near: 0.05,
            z_far: 640.0,
        };
        set_camera(&camera);

        let set_terrain_uniforms = |m: &Material| {
            m.set_uniform("u_camera_pos", eye);
            m.set_uniform("u_sun_dir", sky.light_dir);
            m.set_uniform("u_sun_color", sky.sun_color);
            m.set_uniform("u_sky_color", sky.sky_color);
            m.set_uniform("u_ground_color", sky.ground_color);
            m.set_uniform("u_fog_color", sky.fog_color);
            m.set_uniform(
                "u_fog_density",
                settings.fog * if sky.underwater { 2.4 } else { 1.0 },
            );
            m.set_uniform("u_water_level", self.world.params.sea_level);
            m.set_uniform(
                "u_underwater",
                if sky.underwater { 1.0f32 } else { 0.0f32 },
            );
            m.set_uniform("u_exposure", settings.exposure);
            m.set_uniform("u_time", self.elapsed);
            m.set_uniform("u_light_vp", light_vp);
            m.set_uniform("u_shadow_strength", shadow_strength);
            m.set_uniform(
                "u_debug",
                std::env::var("AETHERIA_SHADOWDEBUG")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(0.0),
            );
        };
        set_terrain_uniforms(&materials.terrain);
        gl_use_material(&materials.terrain);

        for (coord, parts) in &self.meshes {
            let center = coord.as_vec3() * CHUNK_SIZE as f32
                + vec3(
                    CHUNK_SIZE as f32 * 0.5,
                    CHUNK_SIZE as f32 * 0.5,
                    CHUNK_SIZE as f32 * 0.5,
                );
            let v = center - eye;
            let d2 = v.length_squared();
            if d2 > radius2 {
                continue;
            }
            if v.dot(forward) < -34.0 && d2 > 48.0 * 48.0 {
                continue;
            }
            for mesh in parts {
                draw_mesh(mesh);
            }
        }

        // Mesh trees (real trunks, branches and alpha-cutout foliage cards).
        set_terrain_uniforms(&materials.foliage);
        gl_use_material(&materials.foliage);
        if std::env::var("AETHERIA_NOTREES").is_err() {
            for (i, (tree, mesh)) in self
                .world
                .trees
                .iter()
                .zip(self.tree_meshes.iter())
                .enumerate()
            {
                if !self.tree_alive.get(i).copied().unwrap_or(false) {
                    continue;
                }
                let d2 = (vec3(tree.x, tree.ground, tree.z) - eye).length_squared();
                if d2 <= radius2 {
                    draw_mesh(mesh);
                }
            }
        }
        set_terrain_uniforms(&materials.terrain);
        gl_use_material(&materials.terrain);

        // Player-built walls and floors share the terrain lighting.
        if !self.structure_mesh.vertices.is_empty() {
            draw_mesh(&self.structure_mesh);
        }

        // Visible avatar in third person.
        if self.third_person {
            let avatar = self.build_avatar_mesh();
            draw_mesh(&avatar);
        }

        // Local grass tufts. Double-sided material, same lighting as terrain.
        if settings.grass
            && std::env::var("AETHERIA_NOGRASS").is_err()
            && !self.grass_mesh.vertices.is_empty()
        {
            set_terrain_uniforms(&materials.grass);
            gl_use_material(&materials.grass);
            draw_mesh(&self.grass_mesh);
        }

        // Soft contact shadows under trees and built pieces.
        if !self.shadow_mesh.vertices.is_empty() {
            gl_use_material(&materials.shadow);
            draw_mesh(&self.shadow_mesh);
        }

        // ---- Lava ----------------------------------------------------
        if self
            .fluid_sims
            .iter()
            .any(|sim| sim.kind == FluidKind::Lava && !sim.mesh.vertices.is_empty())
        {
            gl_use_material(&materials.lava);
            materials.lava.set_uniform("u_camera_pos", eye);
            materials.lava.set_uniform("u_fog_color", sky.fog_color);
            materials.lava.set_uniform(
                "u_fog_density",
                settings.fog * if sky.underwater { 2.4 } else { 1.0 },
            );
            materials.lava.set_uniform("u_exposure", settings.exposure);
            materials.lava.set_uniform("u_time", self.elapsed);
            for sim in &self.fluid_sims {
                if sim.kind == FluidKind::Lava && !sim.mesh.vertices.is_empty() {
                    draw_mesh(&sim.mesh);
                }
            }
        }

        // ---- Water ----------------------------------------------------
        // Copy the opaque scene first. Water samples this copy for refraction;
        // it never samples the target it is currently writing to. Skip the
        // full-screen copy when no water is visible this frame.
        let has_water = std::env::var("AETHERIA_NOWATER").is_err()
            && (!self.water_mesh.vertices.is_empty()
                || self
                    .fluid_sims
                    .iter()
                    .any(|s| s.kind == FluidKind::Water && !s.mesh.vertices.is_empty()));
        if has_water {
            let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, sw, sh));
            cam.render_target = Some(materials.refract_target.clone());
            set_camera(&cam);
            gl_use_material(&materials.copy);
            draw_mesh(&screen_quad(sw, sh));
            set_camera(&camera);
        }
        if has_water {
            gl_use_material(&materials.water);
            materials.water.set_uniform("u_camera_pos", eye);
            materials.water.set_uniform("u_sun_dir", sky.light_dir);
            materials.water.set_uniform("u_sun_color", sky.sun_color);
            materials.water.set_uniform("u_sky_color", sky.sky_color);
            materials.water.set_uniform("u_fog_color", sky.fog_color);
            materials.water.set_uniform(
                "u_fog_density",
                settings.fog * if sky.underwater { 2.4 } else { 1.0 },
            );
            materials
                .water
                .set_uniform("u_underwater", if sky.underwater { 1.0f32 } else { 0.0f32 });
            materials.water.set_uniform("u_exposure", settings.exposure);
            materials.water.set_uniform("u_time", self.elapsed);
            materials.water.set_uniform("u_wave_scale", 1.0f32);
            if !self.water_mesh.vertices.is_empty() {
                draw_mesh(&self.water_mesh);
            }
            gl_use_material(&materials.water_sim);
            materials.water_sim.set_uniform("u_camera_pos", eye);
            materials.water_sim.set_uniform("u_sun_dir", sky.light_dir);
            materials.water_sim.set_uniform("u_sun_color", sky.sun_color);
            materials.water_sim.set_uniform("u_sky_color", sky.sky_color);
            materials.water_sim.set_uniform("u_fog_color", sky.fog_color);
            materials.water_sim.set_uniform(
                "u_fog_density",
                settings.fog * if sky.underwater { 2.4 } else { 1.0 },
            );
            materials.water_sim.set_uniform(
                "u_underwater",
                if sky.underwater { 1.0f32 } else { 0.0f32 },
            );
            materials.water_sim.set_uniform("u_exposure", settings.exposure);
            materials.water_sim.set_uniform("u_time", self.elapsed);
            materials.water_sim.set_uniform("u_wave_scale", 0.04f32);
            for sim in &self.fluid_sims {
                if sim.kind == FluidKind::Water && !sim.mesh.vertices.is_empty() {
                    draw_mesh(&sim.mesh);
                }
            }
        }

        // ---- Splashes / falling water --------------------------------
        self.draw_water_fx(materials, right, up);

        // ---- Selection ring ------------------------------------------
        gl_use_default_material();
        if let Some(hit) = self.hit {
            if self.build_tool == BuildTool::Sphere {
            let n = hit.normal;
            let tangent = if n.y.abs() < 0.92 {
                n.cross(vec3(0.0, 1.0, 0.0)).normalize_or_zero()
            } else {
                n.cross(vec3(1.0, 0.0, 0.0)).normalize_or_zero()
            };
            if tangent.length_squared() > 0.1 {
                let bitangent = n.cross(tangent).normalize_or_zero();
                let r = settings.brush;
                let center = hit.point + n * 0.035;
                let segments = 40;
                let col = Color::new(0.98, 0.80, 0.38, 0.8);
                let mut prev = center + tangent * r;
                for i in 1..=segments {
                    let a = i as f32 / segments as f32 * std::f32::consts::TAU;
                    let p = center + tangent * (a.cos() * r) + bitangent * (a.sin() * r);
                    draw_line_3d(prev, p, col);
                    prev = p;
                }
            }
            }
        }
        self.draw_build_preview();

        set_default_camera();
        self.composite_scene(settings, materials);

        // Underwater colour wash (the shaders already fog the geometry).
        if sky.underwater {
            draw_rectangle(
                0.0,
                0.0,
                sw,
                sh,
                Color::new(0.03, 0.18, 0.22, 0.10),
            );
        }

        if std::env::var("AETHERIA_ATLASVIEW").is_ok() {
            draw_texture_ex(
                &materials.atlas_preview,
                12.0,
                260.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(256.0, 256.0)),
                    ..Default::default()
                },
            );
        }
        if std::env::var("AETHERIA_SHADOWVIEW").is_ok() {
            draw_texture_ex(
                &materials.shadow_target.texture,
                12.0,
                12.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(220.0, 220.0)),
                    ..Default::default()
                },
            );
        }

        // Cinematic vignette. Cheap 2D overlay, no scene texture needed.
        if settings.vignette {
            gl_use_material(&materials.vignette);
            materials
                .vignette
                .set_uniform("u_strength", if sky.underwater { 0.78f32 } else { 0.52f32 });
            draw_mesh(&screen_quad(sw, sh));
            gl_use_default_material();
        }
    }

    /// Bright-pass + separable blur + FXAA/grading composite. The scene was
    /// rendered to `materials.scene_target`; this presents it to the screen.
    fn composite_scene(&self, settings: &Settings, materials: &Materials) {
        let sw = screen_width();
        let sh = screen_height();
        let bw = (sw * 0.25).max(1.0);
        let bh = (sh * 0.25).max(1.0);
        let no_bloom = !settings.bloom || std::env::var("AETHERIA_NOBLOOM").is_ok();

        if !no_bloom {
            // Bright pass: scene -> bloom_a.
            let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, bw, bh));
            cam.render_target = Some(materials.bloom_a.clone());
            set_camera(&cam);
            gl_use_material(&materials.bloom_bright);
            materials.bloom_bright.set_uniform("u_threshold", 0.88f32);
            draw_mesh(&screen_quad(bw, bh));

            // Horizontal blur: bloom_a -> bloom_b.
            let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, bw, bh));
            cam.render_target = Some(materials.bloom_b.clone());
            set_camera(&cam);
            gl_use_material(&materials.bloom_blur);
            materials
                .bloom_blur
                .set_texture("u_src", materials.bloom_a.texture.clone());
            materials
                .bloom_blur
                .set_uniform("u_texel", vec2(1.0 / bw, 0.0));
            draw_mesh(&screen_quad(bw, bh));

            // Vertical blur: bloom_b -> bloom_a.
            let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, bw, bh));
            cam.render_target = Some(materials.bloom_a.clone());
            set_camera(&cam);
            gl_use_material(&materials.bloom_blur);
            materials
                .bloom_blur
                .set_texture("u_src", materials.bloom_b.texture.clone());
            materials
                .bloom_blur
                .set_uniform("u_texel", vec2(0.0, 1.0 / bh));
            draw_mesh(&screen_quad(bw, bh));
        }

        set_default_camera();
        gl_use_material(&materials.composite);
        materials
            .composite
            .set_uniform("u_texel", vec2(1.0 / sw.max(1.0), 1.0 / sh.max(1.0)));
        materials.composite.set_uniform(
            "u_bloom_strength",
            if no_bloom { 0.0f32 } else { 0.20f32 },
        );
        materials
            .composite
            .set_uniform("u_aa", if no_bloom { 0.0f32 } else { 1.0f32 });
        draw_mesh(&screen_quad(sw, sh));
        gl_use_default_material();
    }

    fn draw_hud(&self, settings: &Settings, inventory: &Inventory) {
        if self.inventory_open {
            return;
        }
        let sw = screen_width();
        let sh = screen_height();

        // Crosshair.
        if !self.menu_open && !self.inventory_open && !self.wheel_open {
            let cx = sw * 0.5;
            let cy = sh * 0.5;
            let col = Color::new(0.96, 0.94, 0.86, 0.85);
            draw_circle(cx, cy, 1.8, col);
            draw_line(cx - 9.0, cy, cx - 3.0, cy, 1.4, col);
            draw_line(cx + 3.0, cy, cx + 9.0, cy, 1.4, col);
            draw_line(cx, cy - 9.0, cx, cy - 3.0, 1.4, col);
            draw_line(cx, cy + 3.0, cx, cy + 9.0, 1.4, col);
        }

        // Top-left title / status.
        ui::shadow_text("AETHERIA", 22.0, 40.0, 28.0, Color::new(0.95, 0.90, 0.76, 0.95));
        let status = format!(
            "Semilla {}   |   {}   |   {} FPS   |   BUILD {}",
            settings.seed,
            ui::time_string(settings.time_hours),
            get_fps(),
            GAME_BUILD
        );
        ui::shadow_text(&status, 22.0, 62.0, 15.0, Color::new(0.70, 0.77, 0.76, 0.95));

        if settings.show_debug {
            let eye = self.player.eye();
            let mut lines = vec![
                format!("XYZ  {:.1}  {:.1}  {:.1}", eye.x, eye.y, eye.z),
                format!(
                    "Chunks {}   Dirty {}   Altura terreno {:.1}",
                    self.meshes.len(),
                    self.dirty.len(),
                    self.world.surface_height(self.player.pos.x, self.player.pos.z)
                ),
                format!(
                    "Fisica  {}   Agua {}   Vuelo {}",
                    if self.player.on_ground { "suelo" } else { "aire" },
                    if self.player.in_water { "si" } else { "no" },
                    if self.player.flying { "si" } else { "no" }
                ),
                format!(
                    "Mar {:.0}   Pincel {:.1} m   Distancia {}",
                    self.world.params.sea_level, settings.brush, settings.render_distance
                ),
            ];
            if let Some(hit) = self.hit {
                lines.push(format!(
                    "Objetivo {} a {:.1} m",
                    hit.substance.name(),
                    hit.distance
                ));
            }
            for (i, line) in lines.iter().enumerate() {
                ui::shadow_text(
                    line,
                    22.0,
                    88.0 + i as f32 * 19.0,
                    14.0,
                    Color::new(0.64, 0.74, 0.72, 0.9),
                );
            }
        }

        // Top-right hint.
        ui::right_text(
            "TAB / ESC  menu del mundo",
            sw - 22.0,
            38.0,
            15.0,
            Color::new(0.82, 0.82, 0.76, 0.85),
        );
        ui::right_text(
            "CLIC IZQ excavar   |   CLIC DER colocar   |   F volar",
            sw - 22.0,
            60.0,
            14.0,
            Color::new(0.62, 0.70, 0.69, 0.85),
        );
        ui::right_text(
            "F5 camara   |   G rueda de herramientas   |   R rotar",
            sw - 22.0,
            82.0,
            14.0,
            Color::new(0.62, 0.70, 0.69, 0.85),
        );

        // Hotbar.
        let slot = 46.0;
        let gap = 5.0;
        let total = inventory.slots.len() as f32 * slot
            + (inventory.slots.len() as f32 - 1.0) * gap;
        let x0 = (sw - total) * 0.5;
        let y0 = sh - 78.0;
        draw_rectangle(
            x0 - 10.0,
            y0 - 10.0,
            total + 20.0,
            slot + 20.0,
            Color::new(0.025, 0.035, 0.042, 0.72),
        );
        draw_rectangle_lines(
            x0 - 10.0,
            y0 - 10.0,
            total + 20.0,
            slot + 20.0,
            1.0,
            Color::new(0.55, 0.52, 0.38, 0.45),
        );

        for (i, stack) in inventory.slots.iter().enumerate() {
            let x = x0 + i as f32 * (slot + gap);
            let selected = i == inventory.selected;
            draw_rectangle(
                x,
                y0,
                slot,
                slot,
                if selected {
                    Color::new(0.16, 0.15, 0.12, 0.95)
                } else {
                    Color::new(0.07, 0.085, 0.10, 0.9)
                },
            );
            draw_rectangle_lines(
                x,
                y0,
                slot,
                slot,
                if selected { 2.2 } else { 1.0 },
                if selected {
                    Color::new(0.98, 0.80, 0.40, 1.0)
                } else {
                    Color::new(0.40, 0.44, 0.44, 0.65)
                },
            );

            let label = Inventory::slot_label(i);
            draw_text(
                label,
                x + 5.0,
                y0 + 14.0,
                13.0,
                if i == 9 {
                    Color::new(0.98, 0.80, 0.40, 0.95)
                } else {
                    Color::new(0.58, 0.63, 0.62, 0.9)
                },
            );

            let cx = x + slot * 0.5;
            let cy = y0 + slot * 0.5 + 2.0;
            let base = stack.substance.ui_color();
            let light = Color::new(
                (base.r + 0.18).min(1.0),
                (base.g + 0.18).min(1.0),
                (base.b + 0.16).min(1.0),
                1.0,
            );
            let dark = Color::new(base.r * 0.55, base.g * 0.55, base.b * 0.55, 1.0);
            draw_circle(cx, cy, 14.0, dark);
            draw_circle(cx - 2.5, cy - 2.5, 11.5, base);
            draw_circle(cx - 5.0, cy - 5.0, 5.0, light);
            if stack.substance == Substance::Crystal {
                draw_circle(cx + 4.0, cy + 4.0, 3.0, Color::new(0.75, 0.98, 1.0, 0.85));
            }

            let txt = inventory.count_text(stack);
            let dims = measure_text(&txt, None, 13, 1.0);
            draw_text(
                &txt,
                x + slot - dims.width - 4.0,
                y0 + slot - 4.0,
                13.0,
                if stack.count == 0 && !inventory.infinite {
                    Color::new(0.62, 0.30, 0.25, 0.9)
                } else {
                    Color::new(0.98, 0.96, 0.88, 0.96)
                },
            );
        }

        let selected = inventory.selected_stack();
        let brush_blocked =
            self.build_tool == BuildTool::Sphere && !selected.substance.can_brush();
        let mode = match self.build_tool {
            BuildTool::Sphere if brush_blocked => format!(
                "Modo Pincel   |   {} no va con pincel: usa Bloque/Losa/Escalera/Tejado/Pared o Arbol",
                selected.substance.name()
            ),
            BuildTool::Sphere => {
                "Modo Pincel   |   G rueda de herramientas   |   B bloque".to_owned()
            }
            BuildTool::Block => format!(
                "Modo Bloque de {}   |   clic derecho para colocar   |   V pincel",
                selected.substance.name()
            ),
            BuildTool::Slab => format!(
                "Modo Losa de {}   |   clic derecho   |   Z deshacer",
                selected.substance.name()
            ),
            BuildTool::Stairs => format!(
                "Modo Escalera de {}  {} grados   |   clic derecho   |   R orientar",
                selected.substance.name(),
                self.piece_rotation * 90
            ),
            BuildTool::Roof => format!(
                "Modo Tejado de {}  {} grados   |   clic derecho   |   R orientar",
                selected.substance.name(),
                self.piece_rotation * 90
            ),
            BuildTool::Water => format!(
                "Modo Cubeta de agua {}   |   clic derecho   |   recarga en tus charcos",
                Self::charge_label(self.water_charges, WATER_MAX_CHARGES)
            ),
            BuildTool::Lava => format!(
                "Modo Cubeta de lava {}   |   clic derecho   |   lava finita",
                Self::charge_label(self.lava_charges, LAVA_MAX_CHARGES)
            ),
            BuildTool::Tree => {
                "Modo Arbol   |   clic derecho para plantar   |   G rueda".to_owned()
            }
            BuildTool::Wall | BuildTool::Floor => format!(
                "Modo {} de {}  {} grados   |   G rueda   |   R rotar",
                self.build_tool.label(),
                selected.substance.name(),
                self.piece_rotation * 90
            ),
        };
        let mdims = measure_text(&mode, None, 14, 1.0);
        ui::shadow_text(
            &mode,
            (sw - mdims.width) * 0.5,
            y0 - 42.0,
            14.0,
            if self.build_tool == BuildTool::Sphere && !brush_blocked {
                Color::new(0.72, 0.79, 0.78, 0.95)
            } else {
                Color::new(0.99, 0.84, 0.46, 1.0)
            },
        );

        let name = format!(
            "{}   -   pincel {:.1} m   -   {}",
            selected.substance.name(),
            settings.brush,
            if self.player.flying { "volando" } else { "caminando" }
        );
        let dims = measure_text(&name, None, 16, 1.0);
        ui::shadow_text(
            &name,
            (sw - dims.width) * 0.5,
            y0 - 20.0,
            16.0,
            Color::new(0.94, 0.92, 0.84, 0.98),
        );

        // Toast.
        if self.toast_timer > 0.0 && !self.menu_open {
            let alpha = (self.toast_timer * 2.0).min(1.0);
            let dims = measure_text(&self.toast, None, 16, 1.0);
            let tx = (sw - dims.width) * 0.5;
            let ty = y0 - 76.0;
            draw_rectangle(
                tx - 12.0,
                ty - 19.0,
                dims.width + 24.0,
                27.0,
                Color::new(0.02, 0.03, 0.04, 0.55 * alpha),
            );
            draw_text(
                &self.toast,
                tx,
                ty,
                16.0,
                Color::new(0.96, 0.88, 0.64, alpha),
            );
        }

        // Controls hint (bottom-left).
        ui::shadow_text(
            "WASD | G rueda | B bloque | L losa | K escalera | T tejado | V pincel | R rotar | Z deshacer | F5 camara | E inventario",
            20.0,
            sh - 20.0,
            13.0,
            Color::new(0.55, 0.63, 0.62, 0.75),
        );
    }

    fn draw_inventory(&mut self, inventory: &mut Inventory) {
        let sw = screen_width();
        let sh = screen_height();
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.008, 0.012, 0.018, 0.58));

        let panel_w = 860.0f32.min(sw - 40.0);
        let panel_h = 700.0f32.min(sh - 20.0);
        let px = (sw - panel_w) * 0.5;
        let py = (sh - panel_h) * 0.5;
        ui::panel(Rect::new(px, py, panel_w, panel_h));

        if is_key_pressed(KeyCode::R) {
            self.piece_rotation = (self.piece_rotation + 1) % 4;
        }

        ui::text_at(
            "INVENTARIO",
            px + 40.0,
            py + 52.0,
            34.0,
            Color::new(0.96, 0.90, 0.76, 1.0),
        );
        ui::text_at(
            "13 materias en la barra. Elige la herramienta abajo.",
            px + 41.0,
            py + 78.0,
            15.0,
            ui::TEXT_DIM,
        );
        let selected = inventory.selected_stack();
        ui::right_text(
            &format!("Materia: {}", selected.substance.name()),
            px + panel_w - 40.0,
            py + 50.0,
            16.0,
            ui::ACCENT,
        );
        ui::right_text(
            &format!("Herramienta: {}", self.build_tool.label()),
            px + panel_w - 40.0,
            py + 72.0,
            14.0,
            Color::new(0.72, 0.78, 0.74, 0.92),
        );

        let slot_w = 100.0f32;
        let slot_h = 112.0f32;
        let gap = 12.0f32;
        let cols = 7usize;
        let grid_w = cols as f32 * slot_w + (cols - 1) as f32 * gap;
        let x0 = px + (panel_w - grid_w) * 0.5;
        let y0 = py + 100.0;
        let (mx, my) = mouse_position();
        let keys = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
            KeyCode::Key9,
            KeyCode::Key0,
            KeyCode::Minus,
            KeyCode::Equal,
            KeyCode::LeftBracket,
        ];
        for (i, key) in keys.iter().enumerate() {
            if is_key_pressed(*key) {
                inventory.select(i);
            }
        }

        for i in 0..inventory.slots.len() {
            let stack = inventory.slots[i];
            let cx = x0 + (i % cols) as f32 * (slot_w + gap);
            let cy = y0 + (i / cols) as f32 * (slot_h + gap);
            let rect = Rect::new(cx, cy, slot_w, slot_h);
            let hover = rect.contains(vec2(mx, my));
            let is_selected = i == inventory.selected;
            if hover {
                self.ui.hover = true;
            }
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                inventory.select(i);
            }

            let fill = if is_selected {
                Color::new(0.17, 0.15, 0.10, 0.98)
            } else if hover {
                Color::new(0.12, 0.14, 0.16, 0.96)
            } else {
                Color::new(0.065, 0.078, 0.092, 0.94)
            };
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
            let edge = if is_selected {
                Color::new(0.98, 0.80, 0.40, 1.0)
            } else if hover {
                Color::new(0.80, 0.72, 0.52, 0.95)
            } else {
                Color::new(0.36, 0.40, 0.40, 0.65)
            };
            draw_rectangle_lines(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                if is_selected { 2.4 } else { 1.2 },
                edge,
            );

            let label = Inventory::slot_label(i);
            draw_text(
                label,
                cx + 9.0,
                cy + 20.0,
                14.0,
                if i == 9 {
                    Color::new(0.98, 0.80, 0.40, 0.95)
                } else {
                    Color::new(0.56, 0.62, 0.62, 0.90)
                },
            );

            let icon = vec2(cx + slot_w * 0.5, cy + slot_h * 0.40);
            let base = stack.substance.ui_color();
            let light = Color::new(
                (base.r + 0.18).min(1.0),
                (base.g + 0.18).min(1.0),
                (base.b + 0.16).min(1.0),
                1.0,
            );
            let dark = Color::new(base.r * 0.55, base.g * 0.55, base.b * 0.55, 1.0);
            draw_circle(icon.x, icon.y, 23.0, dark);
            draw_circle(icon.x - 4.0, icon.y - 4.0, 19.0, base);
            draw_circle(icon.x - 8.0, icon.y - 8.0, 8.0, light);
            if stack.substance == Substance::Crystal {
                draw_circle(
                    icon.x + 7.0,
                    icon.y + 7.0,
                    5.0,
                    Color::new(0.75, 0.98, 1.0, 0.85),
                );
            }

            let name = stack.substance.name();
            let dims = measure_text(name, None, 15, 1.0);
            draw_text(
                name,
                cx + (slot_w - dims.width) * 0.5,
                cy + slot_h - 28.0,
                15.0,
                Color::new(0.88, 0.89, 0.84, 0.96),
            );
            let count_txt = if inventory.infinite {
                "inf".to_owned()
            } else {
                format!("x{}", inventory.count_text(&stack))
            };
            ui::right_text(
                &count_txt,
                cx + slot_w - 9.0,
                cy + slot_h - 8.0,
                14.0,
                Color::new(0.72, 0.78, 0.74, 0.9),
            );

            if hover {
                draw_rectangle(
                    rect.x,
                    rect.y + rect.h - 3.0,
                    rect.w,
                    3.0,
                    Color::new(0.98, 0.80, 0.40, 0.75),
                );
            }
        }

        // Separate build-tool and fluid items.
        ui::text_at(
            "HERRAMIENTAS Y FLUIDOS",
            x0,
            py + 382.0,
            16.0,
            ui::ACCENT,
        );
        let base = selected.substance.ui_color();
        let dark = Color::new(base.r * 0.55, base.g * 0.55, base.b * 0.55, 1.0);
        let light = Color::new(
            (base.r + 0.18).min(1.0),
            (base.g + 0.18).min(1.0),
            (base.b + 0.16).min(1.0),
            1.0,
        );
        let tool_gap = 14.0f32;
        let tool_cols = 5usize;
        let tool_w = (grid_w - (tool_cols - 1) as f32 * tool_gap) / tool_cols as f32;
        let tool_h = 100.0f32;
        let tools = [
            BuildTool::Sphere,
            BuildTool::Block,
            BuildTool::Slab,
            BuildTool::Stairs,
            BuildTool::Roof,
            BuildTool::Wall,
            BuildTool::Floor,
            BuildTool::Tree,
            BuildTool::Water,
            BuildTool::Lava,
        ];
        let tools_w =
            tool_cols as f32 * tool_w + (tool_cols - 1) as f32 * tool_gap;
        let tx0 = px + (panel_w - tools_w) * 0.5;
        let ty = py + 400.0;
        for (k, tool) in tools.iter().enumerate() {
            let ty = ty + (k / tool_cols) as f32 * (tool_h + tool_gap);
            let rect = Rect::new(
                tx0 + (k % tool_cols) as f32 * (tool_w + tool_gap),
                ty,
                tool_w,
                tool_h,
            );
            let hover = rect.contains(vec2(mx, my));
            let active = self.build_tool == *tool;
            if hover {
                self.ui.hover = true;
            }
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                self.build_tool = *tool;
            }
            let fill = if active {
                Color::new(0.17, 0.15, 0.10, 0.98)
            } else if hover {
                Color::new(0.12, 0.14, 0.16, 0.96)
            } else {
                Color::new(0.065, 0.078, 0.092, 0.94)
            };
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
            draw_rectangle_lines(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                if active { 2.4 } else { 1.2 },
                if active {
                    Color::new(0.98, 0.80, 0.40, 1.0)
                } else if hover {
                    Color::new(0.80, 0.72, 0.52, 0.95)
                } else {
                    Color::new(0.36, 0.40, 0.40, 0.65)
                },
            );
            let label = tool.label();
            let ld = measure_text(label, None, 15, 1.0);
            draw_text(
                label,
                rect.x + (rect.w - ld.width) * 0.5,
                ty + 22.0,
                15.0,
                Color::new(0.94, 0.92, 0.84, 0.98),
            );
            let bucket = match *tool {
                BuildTool::Water => Some((self.water_charges, WATER_MAX_CHARGES)),
                BuildTool::Lava => Some((self.lava_charges, LAVA_MAX_CHARGES)),
                _ => None,
            };
            if let Some((charges, max)) = bucket {
                ui::right_text(
                    &Self::charge_label(charges, max),
                    rect.x + rect.w - 8.0,
                    ty + 12.0,
                    11.0,
                    if charges == 0 {
                        Color::new(0.92, 0.42, 0.34, 0.95)
                    } else {
                        Color::new(0.86, 0.78, 0.52, 0.95)
                    },
                );
            }
            let cx = rect.x + rect.w * 0.5;
            match *tool {
                BuildTool::Sphere => {
                    draw_circle(cx, ty + 58.0, 23.0, dark);
                    draw_circle(cx - 4.0, ty + 54.0, 19.0, base);
                    draw_circle(cx - 8.0, ty + 50.0, 8.0, light);
                }
                BuildTool::Block => {
                    let s = 18.0;
                    let cyy = ty + 56.0;
                    draw_rectangle(cx - s, cyy - s, s * 2.0, s * 2.0, base);
                    draw_rectangle(cx - s, cyy - s, s * 2.0, 5.0, light);
                    draw_rectangle(cx + s - 5.0, cyy - s, 5.0, s * 2.0, dark);
                    draw_rectangle_lines(
                        cx - s,
                        cyy - s,
                        s * 2.0,
                        s * 2.0,
                        1.2,
                        dark,
                    );
                    draw_line(cx - s, cyy - 3.0, cx + s, cyy - 3.0, 1.0, dark);
                    draw_line(cx - s, cyy + 4.0, cx + s, cyy + 4.0, 1.0, dark);
                }
                BuildTool::Slab => {
                    let cyy = ty + 58.0;
                    draw_rectangle(cx - 30.0, cyy - 6.0, 60.0, 16.0, base);
                    draw_rectangle(cx - 30.0, cyy - 6.0, 60.0, 5.0, light);
                    draw_rectangle_lines(
                        cx - 30.0,
                        cyy - 6.0,
                        60.0,
                        16.0,
                        1.2,
                        dark,
                    );
                }
                BuildTool::Stairs => {
                    let cyy = ty + 62.0;
                    for (w, up) in [(56.0f32, 2.0f32), (40.0, 14.0), (24.0, 26.0)] {
                        draw_rectangle(cx - w * 0.5, cyy - up, w, 12.0, base);
                        draw_rectangle(cx - w * 0.5, cyy - up, w, 4.0, light);
                        draw_rectangle_lines(
                            cx - w * 0.5,
                            cyy - up,
                            w,
                            12.0,
                            1.0,
                            dark,
                        );
                    }
                }
                BuildTool::Roof => {
                    let cyy = ty + 60.0;
                    draw_triangle(
                        vec2(cx - 34.0, cyy + 12.0),
                        vec2(cx, cyy - 22.0),
                        vec2(cx + 34.0, cyy + 12.0),
                        base,
                    );
                    draw_line(cx - 34.0, cyy + 12.0, cx, cyy - 22.0, 1.6, light);
                    draw_line(cx, cyy - 22.0, cx + 34.0, cyy + 12.0, 1.6, dark);
                    draw_rectangle(cx - 24.0, cyy + 12.0, 48.0, 12.0, dark);
                }
                BuildTool::Wall => {
                    draw_rectangle(cx - 14.0, ty + 34.0, 28.0, 50.0, base);
                    draw_rectangle_lines(cx - 14.0, ty + 34.0, 28.0, 50.0, 1.0, dark);
                    draw_triangle(
                        vec2(cx + 14.0, ty + 34.0),
                        vec2(cx + 22.0, ty + 28.0),
                        vec2(cx + 22.0, ty + 78.0),
                        dark,
                    );
                    draw_triangle(
                        vec2(cx + 14.0, ty + 34.0),
                        vec2(cx + 22.0, ty + 78.0),
                        vec2(cx + 14.0, ty + 84.0),
                        dark,
                    );
                }
                BuildTool::Floor => {
                    let p0 = vec2(cx - 38.0, ty + 52.0);
                    let p1 = vec2(cx - 6.0, ty + 38.0);
                    let p2 = vec2(cx + 38.0, ty + 50.0);
                    let p3 = vec2(cx + 6.0, ty + 66.0);
                    draw_triangle(p0, p1, p2, base);
                    draw_triangle(p0, p2, p3, base);
                    draw_line(p0.x, p0.y, p1.x, p1.y, 1.0, dark);
                    draw_line(p1.x, p1.y, p2.x, p2.y, 1.0, dark);
                    draw_line(p2.x, p2.y, p3.x, p3.y, 1.0, dark);
                    draw_line(p3.x, p3.y, p0.x, p0.y, 1.0, dark);
                }
                BuildTool::Water | BuildTool::Lava => {
                    let liquid = if *tool == BuildTool::Water {
                        Color::new(0.28, 0.66, 0.96, 1.0)
                    } else {
                        Color::new(1.0, 0.36, 0.06, 1.0)
                    };
                    let metal = Color::new(0.58, 0.59, 0.62, 1.0);
                    let metal_dark = Color::new(0.30, 0.31, 0.33, 1.0);
                    draw_circle_lines(cx, ty + 42.0, 12.0, 1.6, metal_dark);
                    draw_rectangle(cx - 14.0, ty + 40.0, 28.0, 32.0, metal);
                    draw_rectangle(cx - 11.0, ty + 46.0, 22.0, 21.0, liquid);
                    draw_rectangle_lines(
                        cx - 14.0,
                        ty + 40.0,
                        28.0,
                        32.0,
                        1.0,
                        metal_dark,
                    );
                    draw_rectangle(cx - 16.0, ty + 38.0, 32.0, 3.0, metal_dark);
                }
                BuildTool::Tree => {
                    draw_rectangle(
                        cx - 3.0,
                        ty + 50.0,
                        6.0,
                        20.0,
                        Color::new(0.40, 0.26, 0.14, 1.0),
                    );
                    draw_circle(
                        cx,
                        ty + 44.0,
                        13.0,
                        Color::new(0.22, 0.52, 0.18, 1.0),
                    );
                    draw_circle(
                        cx - 7.0,
                        ty + 48.0,
                        8.0,
                        Color::new(0.26, 0.58, 0.20, 1.0),
                    );
                }
            }
            let hint = match *tool {
                BuildTool::Sphere => "esfera de materia",
                BuildTool::Block => "cubo de 1 m para casas",
                BuildTool::Slab => "media altura: losas y techos",
                BuildTool::Stairs => "R: orientar la escalera",
                BuildTool::Roof => "R: orientar la pendiente",
                BuildTool::Wall | BuildTool::Floor => "R: girar 90 grados",
                BuildTool::Water => "finita; recarga en tus charcos",
                BuildTool::Lava => "finita; no se recarga",
                BuildTool::Tree => "clic derecho: plantar",
            };
            let hd = measure_text(hint, None, 11, 1.0);
            draw_text(
                hint,
                rect.x + (rect.w - hd.width) * 0.5,
                ty + 92.0,
                11.0,
                Color::new(0.58, 0.64, 0.62, 0.95),
            );
            if hover {
                draw_rectangle(
                    rect.x,
                    rect.y + rect.h - 3.0,
                    rect.w,
                    3.0,
                    Color::new(0.98, 0.80, 0.40, 0.75),
                );
            }
        }

        ui::text_at(
            "Materias infinitas en pruebas; las cubetas tambien (BUCKETS_INFINITE).",
            px + 40.0,
            py + panel_h - 36.0,
            13.0,
            Color::new(0.64, 0.70, 0.66, 0.92),
        );
        ui::text_at(
            "E / ESC vuelve   -   1..9, 0, - = [ eligen materia   -   G abre la rueda en el juego",
            px + 40.0,
            py + panel_h - 16.0,
            14.0,
            Color::new(0.55, 0.62, 0.60, 0.92),
        );
        ui::right_text(
            &format!("BUILD {}", GAME_BUILD),
            px + panel_w - 20.0,
            py + panel_h - 16.0,
            11.0,
            Color::new(0.50, 0.57, 0.55, 0.95),
        );
    }

    fn draw_menu(&mut self, settings: &mut Settings) -> bool {
        let sw = screen_width();
        let sh = screen_height();
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.004, 0.007, 0.012, 0.80));

        let panel_w = 980.0f32.min(sw - 32.0);
        let panel_h = 680.0f32.min(sh - 16.0);
        let px = (sw - panel_w) * 0.5;
        let py = (sh - panel_h) * 0.5;
        ui::panel(Rect::new(px, py, panel_w, panel_h));

        ui::text_at(
            "AJUSTES",
            px + 40.0,
            py + 52.0,
            36.0,
            Color::new(0.96, 0.90, 0.76, 1.0),
        );
        ui::text_at(
            &format!("AETHERIA - configuracion general  -  BUILD {}", GAME_BUILD),
            px + 41.0,
            py + 76.0,
            14.0,
            ui::TEXT_DIM,
        );
        ui::right_text(
            &format!("Semilla actual: {}", self.world.params.seed),
            px + panel_w - 40.0,
            py + 46.0,
            13.0,
            Color::new(0.58, 0.64, 0.62, 0.95),
        );
        ui::right_text(
            if settings.flat_world {
                "MUNDO PLANO TEMPORAL"
            } else {
                "MUNDO NATURAL"
            },
            px + panel_w - 40.0,
            py + 68.0,
            13.0,
            Color::new(0.98, 0.78, 0.38, 0.95),
        );

        let tabs = ["MUNDO", "GRAFICOS", "JUEGO"];
        let tab_w = 156.0f32;
        let tab_gap = 8.0f32;
        let tab_y = py + 96.0;
        let mut tab_x = px + 40.0;
        for (i, label) in tabs.iter().enumerate() {
            let rect = Rect::new(tab_x, tab_y, tab_w, 32.0);
            let hover = rect.contains(vec2(mouse_position().0, mouse_position().1));
            let active = self.menu_tab == i;
            if hover {
                self.ui.hover = true;
            }
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                self.menu_tab = i;
            }
            let fill = if active {
                Color::new(0.46, 0.35, 0.13, 0.95)
            } else if hover {
                Color::new(0.13, 0.16, 0.18, 0.96)
            } else {
                Color::new(0.075, 0.09, 0.105, 0.94)
            };
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
            draw_rectangle_lines(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                1.2,
                if active {
                    Color::new(0.98, 0.80, 0.40, 1.0)
                } else if hover {
                    Color::new(0.76, 0.70, 0.52, 0.9)
                } else {
                    Color::new(0.30, 0.35, 0.36, 0.75)
                },
            );
            let dims = measure_text(label, None, 15, 1.0);
            draw_text(
                label,
                rect.x + (rect.w - dims.width) * 0.5,
                rect.y + 21.0,
                15.0,
                if active {
                    Color::new(0.99, 0.92, 0.72, 1.0)
                } else {
                    Color::new(0.74, 0.79, 0.77, 0.95)
                },
            );
            tab_x += tab_w + tab_gap;
        }
        draw_line(
            px + 40.0,
            py + 138.0,
            px + panel_w - 40.0,
            py + 138.0,
            1.0,
            Color::new(0.28, 0.33, 0.35, 0.65),
        );

        let cx = px + 40.0;
        let col_gap = 24.0f32;
        let col_w = (panel_w - 80.0 - col_gap) * 0.5;
        let left = Rect::new(cx, py + 152.0, col_w, 402.0);
        let right = Rect::new(cx + col_w + col_gap, py + 152.0, col_w, 402.0);

        match self.menu_tab {
            0 => self.draw_menu_world(settings, left, right),
            1 => self.draw_menu_graphics(settings, left, right),
            _ => self.draw_menu_game(settings, left, right),
        }

        let footer_y = py + panel_h - 76.0;
        let apply = Rect::new(cx, footer_y, 320.0, 44.0);
        let respawn = Rect::new(cx + 336.0, footer_y, 240.0, 44.0);
        let close = Rect::new(cx + 592.0, footer_y, 220.0, 44.0);
        if self.ui.button(apply, "APLICAR Y REGENERAR", true) {
            self.set_menu(false);
            show_mouse(false);
            set_cursor_grab(true);
            return true;
        }
        if self.ui.button(respawn, "VOLVER A LA SUPERFICIE", false) {
            self.reset_player();
            self.set_menu(false);
            return false;
        }
        if self.ui.button(close, "CERRAR (TAB)", false) {
            self.set_menu(false);
            return false;
        }

        ui::text_at(
            "Los cambios de terreno se aplican al regenerar. El resto se aplica al instante.",
            cx,
            py + panel_h - 16.0,
            12.0,
            Color::new(0.50, 0.57, 0.55, 0.95),
        );
        false
    }

    fn draw_menu_world(&mut self, settings: &mut Settings, left: Rect, right: Rect) {
        settings_card(left, "TERRENO", "Semilla y forma del mundo");
        settings_card(right, "MUNDO ACTUAL", "Resumen y modo de prueba");

        let mut sy = left.y + 78.0;
        ui::text_at("SEMILLA", left.x + 18.0, sy + 10.0, 16.0, ui::TEXT_DIM);
        ui::right_text(
            &settings.seed.to_string(),
            left.x + left.w - 210.0,
            sy + 12.0,
            20.0,
            ui::ACCENT,
        );
        if self.ui.button(
            Rect::new(left.x + left.w - 196.0, sy - 8.0, 50.0, 30.0),
            "-",
            false,
        ) {
            settings.seed = settings.seed.wrapping_sub(1);
        }
        if self.ui.button(
            Rect::new(left.x + left.w - 138.0, sy - 8.0, 50.0, 30.0),
            "+",
            false,
        ) {
            settings.seed = settings.seed.wrapping_add(1);
        }
        if self.ui.button(
            Rect::new(left.x + left.w - 80.0, sy - 8.0, 62.0, 30.0),
            "AZAR",
            false,
        ) {
            settings.seed = random_seed();
        }

        sy += 60.0;
        let sw = left.w - 36.0;
        for (id, label, value, min, max, dec) in [
            (
                "sea",
                "NIVEL DEL MAR",
                &mut settings.sea_level,
                18.0f32,
                45.0f32,
                1usize,
            ),
            (
                "amp",
                "AMPLITUD DEL RELIEVE",
                &mut settings.amplitude,
                0.35,
                2.0,
                2,
            ),
            (
                "caves",
                "CUEVAS Y CAVERNAS",
                &mut settings.caves,
                0.0,
                2.0,
                2,
            ),
            (
                "over",
                "VOLADIZOS / OVERHANGS",
                &mut settings.overhang,
                0.0,
                8.0,
                1,
            ),
        ] {
            let changed = self
                .ui
                .slider(id, left.x + 18.0, sy, sw, label, value, min, max, dec);
            let _ = changed;
            sy += 58.0;
        }

        ui::text_at(
            "Los cambios de terreno se hornean al regenerar.",
            left.x + 18.0,
            left.y + left.h - 18.0,
            12.0,
            ui::TEXT_DIM,
        );

        let mut ty = right.y + 78.0;
        ui::text_at(
            &format!("Semilla {}", self.world.params.seed),
            right.x + 18.0,
            ty,
            16.0,
            ui::ACCENT,
        );
        ty += 28.0;
        ui::text_at(
            if settings.flat_world {
                "Modo: plano temporal (hierba, arboles de malla)."
            } else {
                "Modo: mundo natural (colinas, costas y arboles)."
            },
            right.x + 18.0,
            ty,
            13.0,
            Color::new(0.72, 0.78, 0.74, 0.95),
        );
        ty += 24.0;
        ui::text_at(
            &format!(
                "Chunks cargados: {}   Arboles: {}",
                self.meshes.len(),
                self.world.trees.len()
            ),
            right.x + 18.0,
            ty,
            13.0,
            Color::new(0.66, 0.72, 0.70, 0.95),
        );
        ty += 36.0;
        ui::text_at(
            "Ajustes instantaneos:",
            right.x + 18.0,
            ty,
            14.0,
            Color::new(0.86, 0.84, 0.72, 0.95),
        );
        ty += 22.0;
        for line in [
            "hora, velocidad y graficos",
            "sensibilidad y camara",
            "vuelo, pincel y gravedad",
        ] {
            ui::text_at(
                &format!("- {}", line),
                right.x + 26.0,
                ty,
                13.0,
                Color::new(0.62, 0.69, 0.66, 0.95),
            );
            ty += 21.0;
        }
        ty += 10.0;
        if settings.pending_world_changes(&self.world) {
            ui::text_at(
                "TIENES CAMBIOS DE TERRENO SIN APLICAR",
                right.x + 18.0,
                ty,
                13.0,
                Color::new(0.98, 0.72, 0.34, 1.0),
            );
        }
        let mut flat = settings.flat_world;
        if self.ui.toggle(
            Rect::new(right.x + 18.0, right.y + right.h - 56.0, right.w - 36.0, 32.0),
            "MUNDO PLANO (PRUEBAS)",
            &mut flat,
        ) {
            settings.flat_world = flat;
        }
        ui::text_at(
            "El cambio de mundo se aplica al regenerar.",
            right.x + 18.0,
            right.y + right.h - 16.0,
            11.0,
            Color::new(0.58, 0.64, 0.62, 0.95),
        );
    }

    fn draw_menu_graphics(&mut self, settings: &mut Settings, left: Rect, right: Rect) {
        settings_card(left, "RENDIMIENTO", "Distancia, niebla y exposicion");
        settings_card(right, "CAMARA E INTERFAZ", "Vista y datos de pantalla");

        let mut sy = left.y + 82.0;
        let sw = left.w - 36.0;
        let mut distance = settings.render_distance as f32;
        if self.ui.slider(
            "dist",
            left.x + 18.0,
            sy,
            sw,
            "DISTANCIA DE DIBUJADO",
            &mut distance,
            2.0,
            9.0,
            1,
        ) {
            settings.render_distance = distance.round() as i32;
        }
        sy += 56.0;
        self.ui.slider(
            "fog",
            left.x + 18.0,
            sy,
            sw,
            "DENSIDAD DE NIEBLA",
            &mut settings.fog,
            0.001,
            0.030,
            3,
        );
        sy += 56.0;
        self.ui.slider(
            "exposure",
            left.x + 18.0,
            sy,
            sw,
            "EXPOSICION / BRILLO",
            &mut settings.exposure,
            0.55,
            1.9,
            2,
        );
        sy += 62.0;
        ui::text_at(
            "Mas distancia = mas chunks visibles y menos FPS.",
            left.x + 18.0,
            sy,
            12.0,
            ui::TEXT_DIM,
        );

        sy += 30.0;
        let mut shadows = settings.shadows;
        if self.ui.toggle(
            Rect::new(left.x + 18.0, sy, sw, 32.0),
            "SOMBRAS DIRECCIONALES",
            &mut shadows,
        ) {
            settings.shadows = shadows;
        }
        sy += 38.0;
        let mut grass = settings.grass;
        if self.ui.toggle(
            Rect::new(left.x + 18.0, sy, sw, 32.0),
            "HIERBA Y MATORRALES",
            &mut grass,
        ) {
            settings.grass = grass;
        }
        sy += 38.0;
        let mut vignette = settings.vignette;
        if self.ui.toggle(
            Rect::new(left.x + 18.0, sy, sw, 32.0),
            "VINETA CINEMATICA",
            &mut vignette,
        ) {
            settings.vignette = vignette;
        }
        sy += 38.0;
        let mut bloom = settings.bloom;
        if self.ui.toggle(
            Rect::new(left.x + 18.0, sy, sw, 32.0),
            "BLOOM Y POSTPROCESO",
            &mut bloom,
        ) {
            settings.bloom = bloom;
        }

        let mut ty = right.y + 82.0;
        let mut third = self.third_person;
        if self.ui.toggle(
            Rect::new(right.x + 18.0, ty, right.w - 36.0, 32.0),
            "CAMARA EN TERCERA PERSONA",
            &mut third,
        ) {
            self.third_person = third;
        }
        ty += 48.0;
        ui::text_at(
            &format!(
                "Resolucion: {} x {}",
                screen_width() as i32,
                screen_height() as i32
            ),
            right.x + 18.0,
            ty,
            13.0,
            Color::new(0.66, 0.72, 0.70, 0.95),
        );
        ty += 22.0;
        ui::text_at(
            &format!("FPS: {}", get_fps()),
            right.x + 18.0,
            ty,
            13.0,
            Color::new(0.66, 0.72, 0.70, 0.95),
        );
        ty += 34.0;
        ui::text_at(
            "F5 tambien cambia de camara en el juego.",
            right.x + 18.0,
            ty,
            12.0,
            ui::TEXT_DIM,
        );
    }

    fn draw_menu_game(&mut self, settings: &mut Settings, left: Rect, right: Rect) {
        settings_card(left, "TIEMPO", "Ciclo de dia y noche");
        settings_card(right, "MOVIMIENTO Y RATON", "Fisica, pincel y controles");

        let mut sy = left.y + 82.0;
        let sw = left.w - 36.0;
        self.ui.slider(
            "hour",
            left.x + 18.0,
            sy,
            sw,
            "HORA DEL DIA",
            &mut settings.time_hours,
            0.0,
            24.0,
            1,
        );
        sy += 64.0;
        self.ui.slider(
            "speed",
            left.x + 18.0,
            sy,
            sw,
            "VELOCIDAD DEL TIEMPO (h/s)",
            &mut settings.time_speed,
            0.0,
            0.20,
            3,
        );
        sy += 78.0;
        let bw = (sw - 3.0 * 8.0) / 4.0;
        if self.ui.button(Rect::new(left.x + 18.0, sy, bw, 28.0), "ALBA", false) {
            settings.time_hours = 6.2;
        }
        if self.ui.button(
            Rect::new(left.x + 18.0 + (bw + 8.0), sy, bw, 28.0),
            "MEDIODIA",
            false,
        ) {
            settings.time_hours = 12.0;
        }
        if self.ui.button(
            Rect::new(left.x + 18.0 + (bw + 8.0) * 2.0, sy, bw, 28.0),
            "OCASO",
            false,
        ) {
            settings.time_hours = 18.2;
        }
        if self.ui.button(
            Rect::new(left.x + 18.0 + (bw + 8.0) * 3.0, sy, bw, 28.0),
            "NOCHE",
            false,
        ) {
            settings.time_hours = 0.0;
        }

        sy += 44.0;
        let half = (sw - 8.0) * 0.5;
        if self.ui.button(
            Rect::new(left.x + 18.0, sy, half, 30.0),
            "GUARDAR PARTIDA",
            true,
        ) {
            self.save_requested = true;
        }
        if self.ui.button(
            Rect::new(left.x + 18.0 + half + 8.0, sy, half, 30.0),
            "CARGAR PARTIDA",
            false,
        ) {
            self.load_requested = true;
        }
        sy += 38.0;
        if self.ui.button(
            Rect::new(left.x + 18.0, sy, sw, 30.0),
            "SALIR AL MENU",
            false,
        ) {
            self.exit_requested = true;
        }

        let mut ry = right.y + 80.0;
        let rw = right.w - 36.0;
        self.ui.slider(
            "gravity",
            right.x + 18.0,
            ry,
            rw,
            "GRAVEDAD",
            &mut settings.gravity,
            7.0,
            32.0,
            1,
        );
        ry += 58.0;
        self.ui.slider(
            "brush",
            right.x + 18.0,
            ry,
            rw,
            "RADIO DEL PINCEL (m)",
            &mut settings.brush,
            0.6,
            4.0,
            1,
        );
        ry += 58.0;
        self.ui.slider(
            "sens",
            right.x + 18.0,
            ry,
            rw,
            "SENSIBILIDAD DEL RATON",
            &mut settings.sensitivity,
            0.0100,
            0.3000,
            4,
        );
        ry += 64.0;
        self.ui.toggle(
            Rect::new(right.x + 18.0, ry, rw, 32.0),
            "INVERTIR X/Y",
            &mut settings.invert_mouse,
        );
        ry += 44.0;
        let mut flying = self.player.flying;
        if self.ui.toggle(
            Rect::new(right.x + 18.0, ry, rw, 32.0),
            "MODO VUELO",
            &mut flying,
        ) {
            self.player.flying = flying;
            self.player.vel.y = 0.0;
        }
    }

    fn finish_frame(&mut self) {
        if let Some(path) = &self.screenshot {
            if self.frame >= self.screenshot_frame {
                let img = get_screen_data();
                img.export_png(path);
                println!("screenshot written to {}", path);
                std::process::exit(0);
            }
        }
    }
}

fn random_seed() -> u32 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    (now ^ (now >> 17) ^ 0xA5A5_5A5A) as u32
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

enum StartAction {
    None,
    NewGame,
    Continue,
    Quit,
}

fn draw_start_menu(
    ui: &mut ui::UiState,
    has_save: bool,
    error: &str,
) -> StartAction {
    let sw = screen_width();
    let sh = screen_height();
    clear_background(Color::new(0.008, 0.013, 0.020, 1.0));

    for i in 0..14 {
        let t = i as f32 / 13.0;
        draw_rectangle(
            0.0,
            sh * 0.62 * t,
            sw,
            sh * 0.62 / 13.0 + 1.0,
            Color::new(
                0.012 + 0.045 * t,
                0.020 + 0.075 * t,
                0.040 + 0.120 * t,
                1.0,
            ),
        );
    }
    draw_rectangle(
        0.0,
        sh * 0.62,
        sw,
        sh * 0.38,
        Color::new(0.010, 0.018, 0.024, 1.0),
    );
    draw_circle(sw * 0.74, sh * 0.20, 120.0, Color::new(0.95, 0.78, 0.42, 0.055));
    draw_circle(sw * 0.74, sh * 0.20, 64.0, Color::new(0.98, 0.86, 0.58, 0.10));
    draw_circle(sw * 0.74, sh * 0.20, 34.0, Color::new(0.99, 0.92, 0.72, 0.32));

    let title = "AETHERIA";
    let dims = measure_text(title, None, 82, 1.0);
    ui::shadow_text(
        title,
        (sw - dims.width) * 0.5,
        sh * 0.27,
        82.0,
        Color::new(0.97, 0.92, 0.78, 1.0),
    );
    ui::centered_text(
        "mundos libres  -  excava, construye, explora",
        sh * 0.27 + 34.0,
        17.0,
        Color::new(0.70, 0.76, 0.75, 0.95),
    );

    let pw = 470.0f32.min(sw - 40.0);
    let ph = 260.0f32.min(sh - 40.0);
    let px = (sw - pw) * 0.5;
    let py = (sh * 0.44).min(sh - ph - 20.0);
    ui::panel(Rect::new(px, py, pw, ph));

    let bx = px + 38.0;
    let bw = pw - 76.0;
    let mut action = StartAction::None;

    if ui.button(Rect::new(bx, py + 30.0, bw, 48.0), "NUEVA PARTIDA", true) {
        action = StartAction::NewGame;
    }
    if has_save {
        if ui.button(
            Rect::new(bx, py + 90.0, bw, 48.0),
            "CONTINUAR PARTIDA",
            false,
        ) {
            action = StartAction::Continue;
        }
    } else {
        draw_rectangle(bx, py + 90.0, bw, 48.0, Color::new(0.075, 0.086, 0.095, 1.0));
        draw_rectangle_lines(
            bx,
            py + 90.0,
            bw,
            48.0,
            1.0,
            Color::new(0.26, 0.29, 0.29, 0.55),
        );
        ui::centered_text(
            "SIN PARTIDA GUARDADA",
            py + 90.0 + 29.0,
            15.0,
            Color::new(0.40, 0.44, 0.44, 0.95),
        );
    }
    if ui.button(Rect::new(bx, py + 152.0, bw, 44.0), "SALIR", false) {
        action = StartAction::Quit;
    }
    if !error.is_empty() {
        ui::text_at(
            error,
            bx,
            py + ph - 34.0,
            13.0,
            Color::new(0.92, 0.48, 0.38, 0.95),
        );
    }
    ui::centered_text(
        &format!("BUILD {}", GAME_BUILD),
        py + ph - 14.0,
        11.0,
        Color::new(0.44, 0.49, 0.49, 0.9),
    );
    ui::centered_text(
        "N: nueva   -   C: continuar   -   Esc: salir",
        sh - 20.0,
        12.0,
        Color::new(0.42, 0.48, 0.47, 0.85),
    );

    if is_key_pressed(KeyCode::N) || is_key_pressed(KeyCode::Enter) {
        action = StartAction::NewGame;
    }
    if is_key_pressed(KeyCode::C) && has_save {
        action = StartAction::Continue;
    }
    if is_key_pressed(KeyCode::Escape) {
        action = StartAction::Quit;
    }
    action
}

#[macroquad::main(window_conf)]
async fn main() {
    // Terrain chunks are indexed meshes with tens of thousands of vertices,
    // well past macroquad's default 10k/5k draw-call budget. Raise it once so
    // nothing gets silently clamped (which used to tear holes in the terrain).
    macroquad::window::gl_set_drawcall_buffer_capacity(65_000, 700_000);
    println!("AETHERIA build {} starting", GAME_BUILD);

    let materials = load_materials();
    // Mesh textures are the atlas itself: macroquad's reserved `Texture`
    // sampler gives the cutout cards reliable access to it.
    let texture = materials.atlas_preview.clone();
    let mut settings = Settings::default();
    if std::env::var("AETHERIA_FLAT").is_ok() {
        settings.flat_world = true;
    }
    if let Ok(v) = std::env::var("AETHERIA_DIST") {
        if let Ok(n) = v.parse::<i32>() {
            settings.render_distance = n.clamp(2, 10);
        }
    }
    if let Ok(v) = std::env::var("AETHERIA_TIME") {
        if let Ok(n) = v.parse::<f32>() {
            settings.time_hours = n.rem_euclid(24.0);
            settings.time_speed = 0.0;
        }
    }
    let base_settings = settings.clone();
    let mut inventory = Inventory::new();

    // AETHERIA_CONTINUE=1 loads the save automatically (useful for tests and
    // for launching straight into the last game).
    let mut pending_save: Option<SaveGame> = None;
    if std::env::var("AETHERIA_CONTINUE").is_ok() {
        if let Some(save) = save::read_save(&save::save_path()) {
            save.settings.apply_to(&mut settings);
            pending_save = Some(save);
        }
    }

    let auto_start = pending_save.is_some()
        || [
        "AETHERIA_AUTOSTART",
        "AETHERIA_SCREENSHOT",
        "AETHERIA_BUILD",
        "AETHERIA_HOUSE",
        "AETHERIA_SHAPE",
        "AETHERIA_STACK",
        "AETHERIA_SAVETEST",
        "AETHERIA_TREETEST",
        "AETHERIA_FLOOD",
        "AETHERIA_FLUIDS",
        "AETHERIA_WATERPIT",
        "AETHERIA_WATERFALL",
        "AETHERIA_LAVATEST",
        "AETHERIA_MIXTEST",
        "AETHERIA_BUCKETTEST",
        "AETHERIA_SHAFT",
        "AETHERIA_THIRD",
        "AETHERIA_MENU",
        "AETHERIA_INV",
        "AETHERIA_WHEEL",
        "AETHERIA_STATS",
        "AETHERIA_CAM",
    ]
    .iter()
    .any(|key| std::env::var(key).is_ok());

    let mut start_menu = !auto_start;
    let mut start_ui = ui::UiState::new();
    let mut menu_error = String::new();
    let label = if pending_save.is_some() {
        "CARGANDO PARTIDA"
    } else {
        "FORJANDO UN MUNDO CONTINUO"
    };
    let mut loading: Option<Loading> = if auto_start {
        Some(Loading::start(
            settings.world_params(),
            settings.render_distance,
            label,
            pending_save,
        ))
    } else {
        None
    };
    let mut start_frames = 0u32;
    let mut game: Option<Game> = None;

    loop {
        if start_menu && loading.is_none() && game.is_none() {
            start_frames += 1;
            show_mouse(true);
            set_cursor_grab(false);
            let action =
                draw_start_menu(&mut start_ui, save::save_exists(), &menu_error);
            if let Ok(path) = std::env::var("AETHERIA_STARTMENU_SHOT") {
                if start_frames >= 20 {
                    let img = get_screen_data();
                    img.export_png(&path);
                    std::process::exit(0);
                }
            }
            match action {
                StartAction::NewGame => {
                    settings = base_settings.clone();
                    inventory = Inventory::new();
                    menu_error.clear();
                    start_menu = false;
                    loading = Some(Loading::start(
                        settings.world_params(),
                        settings.render_distance,
                        "FORJANDO UN MUNDO CONTINUO",
                        None,
                    ));
                }
                StartAction::Continue => {
                    match save::read_save(&save::save_path()) {
                        Some(save) => {
                            save.settings.apply_to(&mut settings);
                            inventory = Inventory::new();
                            menu_error.clear();
                            start_menu = false;
                            loading = Some(Loading::start(
                                settings.world_params(),
                                settings.render_distance,
                                "CARGANDO PARTIDA",
                                Some(save),
                            ));
                        }
                        None => {
                            menu_error =
                                "No se pudo leer la partida guardada".to_string();
                        }
                    }
                }
                StartAction::Quit => std::process::exit(0),
                StartAction::None => {}
            }
            next_frame().await;
            continue;
        }

        if let Some(load) = loading.as_mut() {
            let ready = load.update(&texture, 9);
            load.draw();
            if ready {
                let (world, meshes, spawn, save) =
                    loading.take().unwrap().into_parts();
                let mut g = Game::new(world, meshes, spawn, &texture);
                if let Some(save) = save.as_ref() {
                    save.apply_to_game(&mut g, &mut inventory);
                }
                game = Some(g);
                show_mouse(false);
                set_cursor_grab(true);
            }
            next_frame().await;
            continue;
        }

        if let Some(g) = game.as_mut() {
            let dt = get_frame_time().clamp(0.0, 0.08);
            let regen =
                g.frame(dt, &mut settings, &mut inventory, &materials, &texture);

            if g.save_requested {
                g.save_requested = false;
                let data = SaveGame::capture(&settings, g, &inventory);
                match save::write_save(&save::save_path(), &data) {
                    Ok(()) => g.notify("Partida guardada"),
                    Err(err) => g.notify(format!("No se pudo guardar: {err}")),
                }
            }

            if g.load_requested {
                g.load_requested = false;
                match save::read_save(&save::save_path()) {
                    Some(save) => {
                        save.settings.apply_to(&mut settings);
                        inventory = Inventory::new();
                        loading = Some(Loading::start(
                            settings.world_params(),
                            settings.render_distance,
                            "CARGANDO PARTIDA",
                            Some(save),
                        ));
                        game = None;
                        continue;
                    }
                    None => g.notify("No se pudo cargar la partida"),
                }
            }

            if g.exit_requested {
                g.exit_requested = false;
                let data = SaveGame::capture(&settings, g, &inventory);
                let _ = save::write_save(&save::save_path(), &data);
                game = None;
                start_menu = true;
                start_ui = ui::UiState::new();
                show_mouse(true);
                set_cursor_grab(false);
                continue;
            }

            if regen {
                show_mouse(false);
                set_cursor_grab(true);
                loading = Some(Loading::start(
                    settings.world_params(),
                    settings.render_distance,
                    "REGENERANDO EL MUNDO",
                    None,
                ));
                game = None;
            }
        }

        next_frame().await;
    }
}

#[cfg(test)]
mod construction_tests {
    use super::*;

    fn piece(shape: PieceShape, yaw: f32) -> Structure {
        Structure {
            center: vec3(10.0, 5.5, 20.0),
            half: vec3(0.5, 0.5, 0.5),
            yaw,
            substance: Substance::Wood,
            shape,
        }
    }

    #[test]
    fn finite_bucket_depth_conserves_volume() {
        let cells = 32usize;
        let depth = fluid_depth(WATER_POUR_VOLUME, cells);
        let volume = depth * cells as f32 * SIM_CELL * SIM_CELL;
        assert!(
            (volume - WATER_POUR_VOLUME).abs() < 1.0e-5,
            "volume={volume}"
        );
        // The old formula divided by the cell count only and produced a film
        // ~SIM_CELL² times thinner than the requested volume.
        assert!(depth > 0.5, "depth={depth}");
    }

    #[test]
    fn stairs_have_four_walkable_steps() {
        let boxes = colliders_for(&piece(PieceShape::Stairs, 0.0));
        assert_eq!(boxes.len(), 4);
        let tops: Vec<f32> = boxes
            .iter()
            .map(|b| b.center.y + b.half.y)
            .collect();
        assert!(
            tops.windows(2).all(|w| w[1] > w[0] + 0.2),
            "stair tops should rise: {:?}",
            tops
        );
    }

    #[test]
    fn wedge_colliders_step_down_toward_positive_z() {
        let boxes = colliders_for(&piece(PieceShape::Wedge, 0.0));
        assert_eq!(boxes.len(), 4);
        let tops: Vec<f32> = boxes
            .iter()
            .map(|b| b.center.y + b.half.y)
            .collect();
        assert!(
            tops.windows(2).all(|w| w[1] < w[0] - 0.2),
            "wedge tops should descend: {:?}",
            tops
        );
    }

    #[test]
    fn rotated_stairs_swap_their_axis() {
        let flat = colliders_for(&piece(PieceShape::Stairs, 0.0));
        let rotated = colliders_for(&piece(PieceShape::Stairs, std::f32::consts::FRAC_PI_2));
        let flat_dz = flat[3].center.z - flat[0].center.z;
        let rot_dx = rotated[3].center.x - rotated[0].center.x;
        assert!(flat_dz.abs() > 0.5);
        assert!(rot_dx.abs() > 0.5);
    }

    #[test]
    fn build_raycast_hits_the_top_of_a_floor() {
        let floor = Structure {
            center: vec3(10.0, 5.0, 20.0),
            half: vec3(2.0, 0.06, 1.5),
            yaw: 0.0,
            substance: Substance::Stone,
            shape: PieceShape::Box,
        };
        let hit = raycast_built_structures(
            &[floor],
            vec3(10.0, 8.0, 20.0),
            vec3(0.0, -1.0, 0.0),
            10.0,
        )
        .expect("ray should hit the floor");
        assert!((hit.point.y - 5.06).abs() < 0.02, "y={}", hit.point.y);
        assert!(hit.normal.y > 0.9, "normal={:?}", hit.normal);
    }

    #[test]
    fn build_raycast_hits_the_side_of_a_block() {
        let block = Structure {
            center: vec3(10.0, 5.5, 20.0),
            half: vec3(0.5, 0.5, 0.5),
            yaw: 0.0,
            substance: Substance::Wood,
            shape: PieceShape::Box,
        };
        let hit = raycast_built_structures(
            &[block],
            vec3(14.0, 5.5, 20.0),
            vec3(-1.0, 0.0, 0.0),
            10.0,
        )
        .expect("ray should hit the block");
        assert!(hit.normal.x > 0.9, "normal={:?}", hit.normal);
        assert!((hit.point.x - 10.5).abs() < 0.02, "x={}", hit.point.x);
    }
}

#[cfg(test)]
mod construction_walk_tests {
    use super::*;

    #[test]
    fn player_climbs_a_stair_block() {
        let mut world = World::new(WorldParams {
            flat: true,
            ..WorldParams::default()
        });
        let ground = world.surface_height(128.5, 128.5);
        let stairs = Structure {
            center: vec3(128.5, ground + 0.5, 128.5),
            half: vec3(0.5, 0.5, 0.5),
            yaw: 0.0,
            substance: Substance::Wood,
            shape: PieceShape::Stairs,
        };
        world.build_boxes = colliders_for(&stairs);
        let mut player = Player::new(vec3(128.5, ground + 0.15, 127.0));
        let mut max_y = player.pos.y;
        for _ in 0..120 {
            player.update(
                &world,
                1.0 / 60.0,
                vec3(0.0, 0.0, 1.0),
                false,
                false,
                false,
                21.0,
                world.params.sea_level,
            );
            max_y = max_y.max(player.pos.y);
        }
        assert!(
            max_y > ground + 0.60,
            "player did not climb the stairs: max_y={} ground={}",
            max_y,
            ground
        );
    }
}
