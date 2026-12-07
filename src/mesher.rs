//! Chunk meshing with marching tetrahedra.
//!
//! Each lattice cube is split into six tetrahedra. A fixed decomposition
//! gives every shared cube face the same diagonal, so neighbouring chunks
//! produce watertight surfaces without a huge marching-cubes table.

use macroquad::prelude::*;
use std::collections::HashMap;

use crate::inventory::Substance;
use crate::world;
use crate::world::{World, CHUNK_SIZE};

const TETS: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 3, 2, 7],
    [0, 2, 6, 7],
    [0, 6, 4, 7],
    [0, 4, 5, 7],
    [0, 5, 1, 7],
];

#[inline]
fn corner(i: usize) -> IVec3 {
    ivec3(
        (i & 1) as i32,
        ((i >> 1) & 1) as i32,
        ((i >> 2) & 1) as i32,
    )
}

pub fn build_chunk_mesh(world: &World, chunk: IVec3, texture: &Texture2D) -> Vec<Mesh> {
    if chunk.x < 0
        || chunk.y < 0
        || chunk.z < 0
        || chunk.x >= crate::world::CHUNKS_X
        || chunk.y >= crate::world::CHUNKS_Y
        || chunk.z >= crate::world::CHUNKS_Z
    {
        return Vec::new();
    }

    let base = chunk * CHUNK_SIZE;
    let mut builder = MeshBuilder::new(world, texture.clone());

    for cy in 0..CHUNK_SIZE {
        for cx in 0..CHUNK_SIZE {
            for cz in 0..CHUNK_SIZE {
                let cell = base + ivec3(cx, cy, cz);
                let mut dens = [0.0f32; 8];
                let mut pts = [Vec3::ZERO; 8];
                let mut mask = 0u8;
                for (i, d) in dens.iter_mut().enumerate() {
                    let o = corner(i);
                    let g = cell + o;
                    *d = world.grid_density(g.x, g.y, g.z);
                    pts[i] = g.as_vec3();
                    if *d > 0.0 {
                        mask |= 1 << i;
                    }
                }
                if mask == 0 || mask == 255 {
                    continue;
                }
                for tet in TETS {
                    builder.process_tet(
                        [pts[tet[0]], pts[tet[1]], pts[tet[2]], pts[tet[3]]],
                        [dens[tet[0]], dens[tet[1]], dens[tet[2]], dens[tet[3]]],
                    );
                }
            }
        }
    }

    builder
        .finish()
        .into_iter()
        .map(|mesh| subdivide_mesh(mesh, 2, 3))
        .collect()
}

/// Split some triangles in two along their longest edge. This does not change
/// the surface shape but increases the polygon count by roughly 66%, which
/// smooths the silhouette and lighting on the 1 m density lattice.
fn subdivide_mesh(mesh: Mesh, num: usize, den: usize) -> Mesh {
    let base_vertices = mesh.vertices;
    let mut vertices = base_vertices.clone();
    let mut indices: Vec<u16> = Vec::with_capacity(mesh.indices.len() * 3 / 2);
    let mut tri = 0usize;
    for chunk in mesh.indices.chunks_exact(3) {
        let a = chunk[0];
        let b = chunk[1];
        let c = chunk[2];
        let do_split = tri % den < num && vertices.len() < 60_000;
        tri += 1;
        if !do_split {
            indices.extend_from_slice(&[a, b, c]);
            continue;
        }
        let pa = base_vertices[a as usize].position;
        let pb = base_vertices[b as usize].position;
        let pc = base_vertices[c as usize].position;
        let eab = pa.distance_squared(pb);
        let ebc = pb.distance_squared(pc);
        let eca = pc.distance_squared(pa);
        let (v0, v1, edge) = if eab >= ebc && eab >= eca {
            (a, b, 0)
        } else if ebc >= eca {
            (b, c, 1)
        } else {
            (c, a, 2)
        };
        let va = &base_vertices[v0 as usize];
        let vb = &base_vertices[v1 as usize];
        let mid = (va.position + vb.position) * 0.5;
        let normal = (vec3(va.normal.x, va.normal.y, va.normal.z)
            + vec3(vb.normal.x, vb.normal.y, vb.normal.z))
        .normalize_or_zero();
        let normal = if normal.length_squared() < 0.1 {
            vec3(va.normal.x, va.normal.y, va.normal.z)
        } else {
            normal
        };
        let avg = |x: u8, y: u8| ((x as u16 + y as u16) / 2) as u8;
        let color = [
            avg(va.color[0], vb.color[0]),
            avg(va.color[1], vb.color[1]),
            avg(va.color[2], vb.color[2]),
            avg(va.color[3], vb.color[3]),
        ];
        let m = vertices.len() as u16;
        vertices.push(Vertex {
            position: mid,
            uv: (va.uv + vb.uv) * 0.5,
            color,
            normal: vec4(normal.x, normal.y, normal.z, va.normal.w),
        });
        match edge {
            0 => indices.extend_from_slice(&[a, m, c, m, b, c]),
            1 => indices.extend_from_slice(&[a, b, m, a, m, c]),
            _ => indices.extend_from_slice(&[a, b, m, m, b, c]),
        }
    }
    Mesh {
        vertices,
        indices,
        texture: mesh.texture,
    }
}

struct MeshBuilder<'a> {
    world: &'a World,
    texture: Texture2D,
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
    cache: HashMap<[i32; 3], u16>,
    parts: Vec<Mesh>,
}

impl<'a> MeshBuilder<'a> {
    fn new(world: &'a World, texture: Texture2D) -> Self {
        Self {
            world,
            texture,
            vertices: Vec::with_capacity(4096),
            indices: Vec::with_capacity(8192),
            cache: HashMap::with_capacity(4096),
            parts: Vec::new(),
        }
    }

    fn finish(mut self) -> Vec<Mesh> {
        self.flush();
        self.parts
    }

    fn flush(&mut self) {
        if self.vertices.is_empty() || self.indices.is_empty() {
            return;
        }
        self.parts.push(Mesh {
            vertices: std::mem::take(&mut self.vertices),
            indices: std::mem::take(&mut self.indices),
            texture: Some(self.texture.clone()),
        });
        self.cache.clear();
    }

    fn add_triangle(&mut self, a: Vec3, b: Vec3, c: Vec3) {
        if self.vertices.len() + 3 > 60_000 {
            self.flush();
        }
        let ia = self.vertex(a);
        let ib = self.vertex(b);
        let ic = self.vertex(c);

        // Keep winding consistent with the outward normal.
        let pa = self.vertices[ia as usize].position;
        let pb = self.vertices[ib as usize].position;
        let pc = self.vertices[ic as usize].position;
        let face = (pb - pa).cross(pc - pa);
        let na = vec3(
            self.vertices[ia as usize].normal.x,
            self.vertices[ia as usize].normal.y,
            self.vertices[ia as usize].normal.z,
        );
        let nb = vec3(
            self.vertices[ib as usize].normal.x,
            self.vertices[ib as usize].normal.y,
            self.vertices[ib as usize].normal.z,
        );
        let nc = vec3(
            self.vertices[ic as usize].normal.x,
            self.vertices[ic as usize].normal.y,
            self.vertices[ic as usize].normal.z,
        );
        if face.dot(na + nb + nc) < 0.0 {
            self.indices.extend_from_slice(&[ia, ic, ib]);
        } else {
            self.indices.extend_from_slice(&[ia, ib, ic]);
        }
    }

    fn vertex(&mut self, pos: Vec3) -> u16 {
        let key = [
            (pos.x * 1024.0).round() as i32,
            (pos.y * 1024.0).round() as i32,
            (pos.z * 1024.0).round() as i32,
        ];
        if let Some(&idx) = self.cache.get(&key) {
            return idx;
        }
        if self.vertices.len() >= 65_000 {
            self.flush();
        }

        let grad = self.world.gradient_at(pos);
        let mut normal = (-grad).normalize_or_zero();
        if normal.length_squared() < 0.1 {
            normal = vec3(0.0, 1.0, 0.0);
        }

        let mut substance = self.world.substance_at(pos - normal * 0.42);
        if !substance.is_solid() {
            // The sample can land in an air cell even though the surface is
            // solid; probe a little deeper and then around the point.
            for depth in [0.8f32, 1.3, 0.25] {
                let s = self.world.substance_at(pos - normal * depth);
                if s.is_solid() {
                    substance = s;
                    break;
                }
            }
            if !substance.is_solid() {
                substance = Substance::Stone;
            }
        }

        // Baked ambient occlusion. Besides checking straight out (overhangs,
        // cave ceilings), probe the tangent plane so wall corners and narrow
        // crevices darken instead of reading as flat lit surfaces.
        let ao = vertex_ao(self.world, pos, normal);

        let color = terrain_color(self.world, substance, pos, normal);
        let col = [
            (color.x.clamp(0.0, 1.0) * 255.0) as u8,
            (color.y.clamp(0.0, 1.0) * 255.0) as u8,
            (color.z.clamp(0.0, 1.0) * 255.0) as u8,
            (ao * 255.0) as u8,
        ];

        let idx = self.vertices.len() as u16;
        self.vertices.push(Vertex {
            position: pos,
            uv: vec2(0.0, 0.0),
            color: col,
            normal: vec4(normal.x, normal.y, normal.z, substance.id() as f32),
        });
        self.cache.insert(key, idx);
        idx
    }

    fn process_tet(&mut self, pts: [Vec3; 4], dens: [f32; 4]) {
        let mut inside = [0usize; 4];
        let mut inside_count = 0usize;
        for (i, d) in dens.iter().enumerate() {
            if *d > 0.0 {
                inside[inside_count] = i;
                inside_count += 1;
            }
        }

        #[inline]
        fn edge_point(pa: Vec3, pb: Vec3, da: f32, db: f32) -> Vec3 {
            let denom = da - db;
            let t = if denom.abs() < 1e-6 {
                0.5
            } else {
                (da / denom).clamp(0.0, 1.0)
            };
            pa + (pb - pa) * t
        }

        match inside_count {
            1 => {
                let a = inside[0];
                let others: Vec<usize> = (0..4).filter(|&i| i != a).collect();
                let p0 = edge_point(pts[a], pts[others[0]], dens[a], dens[others[0]]);
                let p1 = edge_point(pts[a], pts[others[1]], dens[a], dens[others[1]]);
                let p2 = edge_point(pts[a], pts[others[2]], dens[a], dens[others[2]]);
                self.add_triangle(p0, p1, p2);
            }
            3 => {
                let outside = (0..4).find(|&i| dens[i] <= 0.0).unwrap_or(0);
                let inside_idx: Vec<usize> = (0..4).filter(|&i| i != outside).collect();
                let p0 = edge_point(
                    pts[outside],
                    pts[inside_idx[0]],
                    dens[outside],
                    dens[inside_idx[0]],
                );
                let p1 = edge_point(
                    pts[outside],
                    pts[inside_idx[1]],
                    dens[outside],
                    dens[inside_idx[1]],
                );
                let p2 = edge_point(
                    pts[outside],
                    pts[inside_idx[2]],
                    dens[outside],
                    dens[inside_idx[2]],
                );
                self.add_triangle(p0, p1, p2);
            }
            2 => {
                let a = inside[0];
                let b = inside[1];
                let outside: Vec<usize> = (0..4).filter(|&i| dens[i] <= 0.0).collect();
                let c = outside[0];
                let d = outside[1];
                let p_ac = edge_point(pts[a], pts[c], dens[a], dens[c]);
                let p_ad = edge_point(pts[a], pts[d], dens[a], dens[d]);
                let p_bd = edge_point(pts[b], pts[d], dens[b], dens[d]);
                let p_bc = edge_point(pts[b], pts[c], dens[b], dens[c]);
                self.add_triangle(p_ac, p_ad, p_bd);
                self.add_triangle(p_ac, p_bd, p_bc);
            }
            _ => {}
        }
    }
}

/// Baked ambient occlusion for one mesh vertex.
///
/// Five density probes is deliberately cheap: this runs for every generated
/// vertex, and the world is streamed in chunks. The result darkens cave
/// ceilings, overhangs and concave corners without needing a screen-space
/// pass.
fn vertex_ao(world: &World, pos: Vec3, normal: Vec3) -> f32 {
    let mut occ = 0.0f32;
    let mut weight = 0.0f32;

    // Straight out: an overhang or a cave roof above this surface.
    let out = world.density_at(pos + normal * 0.85);
    occ += 0.9 * (out * 0.9).clamp(0.0, 1.0);
    weight += 0.9;

    // Tangent plane: nearby walls and corners.
    let up = if normal.y.abs() < 0.9 {
        vec3(0.0, 1.0, 0.0)
    } else {
        vec3(1.0, 0.0, 0.0)
    };
    let tangent = normal.cross(up).normalize_or_zero();
    let bitangent = normal.cross(tangent).normalize_or_zero();
    for dir in [tangent, -tangent, bitangent, -bitangent] {
        let p = pos + normal * 0.15 + dir * 0.85;
        if world.density_at(p) > 0.0 {
            occ += 0.55;
        }
        weight += 0.55;
    }

    let occlusion = (occ / weight.max(1e-4)).clamp(0.0, 1.0);
    (1.0 - occlusion * 0.78).clamp(0.34, 1.0)
}

fn terrain_color(world: &World, substance: Substance, p: Vec3, normal: Vec3) -> Vec3 {
    let seed = world.params.seed;
    let n1 = world::value_noise3(seed ^ 0x1234_5678, p.x * 0.55, p.y * 0.55, p.z * 0.55) - 0.5;
    let n2 = world::value_noise3(seed ^ 0x8765_4321, p.x * 2.3, p.y * 2.3, p.z * 2.3) - 0.5;
    let tint = 1.0 + n1 * 0.30 + n2 * 0.11;
    let mut c = substance.base_color() * tint;

    let slope = normal.y.clamp(0.0, 1.0);
    if substance == Substance::Grass && slope < 0.66 {
        let t = ((0.66 - slope) / 0.66) * 0.85;
        c = c.lerp(Substance::Dirt.base_color() * 0.92, t);
    } else if substance == Substance::Snow && slope < 0.48 {
        let t = ((0.48 - slope) / 0.48) * 0.8;
        c = c.lerp(Substance::Stone.base_color(), t);
    } else if substance == Substance::Sand && p.y < world.params.sea_level - 1.5 {
        c = c.lerp(Substance::Clay.base_color(), 0.35);
    } else if substance == Substance::Grass && p.y > world.params.sea_level + 22.0 {
        c = c.lerp(vec3(0.26, 0.32, 0.15), 0.35);
    }

    // Biome tint: forests are lusher, plains more neutral, deserts/yellow
    // patches dry out the grass. The surface type is chosen in world.rs.
    if substance == Substance::Grass {
        match world.biome_at(p.x, p.z) {
            world::Biome::Forest => c *= vec3(0.86, 1.06, 0.82),
            world::Biome::Plains => c *= vec3(1.02, 1.01, 0.96),
            world::Biome::Desert => c = c.lerp(Substance::Sand.base_color(), 0.55),
            _ => {}
        }
    }

    // Darken deep cave walls slightly (the shader adds the actual darkness).
    if p.y < world.params.sea_level - 6.0 {
        c *= 0.86;
    }
    c
}

/// A large, gently tessellated water plane. The actual waves and normals are
/// calculated in the water shader, the vertices only need enough density for
/// the displacement to look smooth.
pub fn build_water_mesh(world: &World, texture: &Texture2D) -> Mesh {
    let sea = world.params.sea_level;
    let wx = crate::world::WORLD_X;
    let wz = crate::world::WORLD_Z;

    let wet = |x: i32, z: i32| -> bool {
        x >= 0
            && z >= 0
            && (x as usize) < wx
            && (z as usize) < wz
            && world.water_render[x as usize * wz + z as usize]
    };
    // The render mask already contains a skirt under the beaches, so emitting
    // whole cells (instead of any-corner cells) keeps water out of edited dry
    // holes while the visible shoreline still follows the smooth terrain.
    let emit = |x: i32, z: i32| -> bool { wet(x, z) };
    let needed = |x: i32, z: i32| -> bool {
        emit(x - 1, z - 1) || emit(x, z - 1) || emit(x - 1, z) || emit(x, z)
    };

    let stride = wx + 1;
    let mut index = vec![u16::MAX; stride * (wz + 1)];
    let mut vertices: Vec<Vertex> = Vec::new();
    for z in 0..=wz as i32 {
        for x in 0..=wx as i32 {
            if !needed(x, z) || vertices.len() >= 65_000 {
                continue;
            }
            index[z as usize * stride + x as usize] = vertices.len() as u16;
            vertices.push(Vertex {
                position: vec3(x as f32, sea, z as f32),
                uv: vec2(x as f32 / wx as f32, z as f32 / wz as f32),
                color: [150, 205, 215, 255],
                normal: vec4(0.0, 1.0, 0.0, 0.0),
            });
        }
    }

    let mut indices: Vec<u16> = Vec::new();
    for z in 0..wz as i32 {
        for x in 0..wx as i32 {
            if !emit(x, z) {
                continue;
            }
            let a = index[z as usize * stride + x as usize];
            let b = index[z as usize * stride + (x + 1) as usize];
            let c = index[(z + 1) as usize * stride + x as usize];
            let d = index[(z + 1) as usize * stride + (x + 1) as usize];
            if a == u16::MAX || b == u16::MAX || c == u16::MAX || d == u16::MAX {
                continue;
            }
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    Mesh {
        vertices,
        indices,
        texture: Some(texture.clone()),
    }
}
