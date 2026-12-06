//! First-person player controller with smooth density-field collisions.

use macroquad::prelude::*;

use crate::world::{World, WORLD_X, WORLD_Y, WORLD_Z};

pub struct Player {
    /// Position of the feet.
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
    pub in_water: bool,
    pub sprinting: bool,
    pub walk_phase: f32,
    pub walk_amount: f32,
}

impl Player {
    pub fn new(spawn: Vec3) -> Self {
        Self {
            pos: spawn,
            vel: Vec3::ZERO,
            yaw: 0.35,
            pitch: -0.12,
            on_ground: false,
            flying: false,
            in_water: false,
            sprinting: false,
            walk_phase: 0.0,
            walk_amount: 0.0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        let bob = (self.walk_phase.sin() * 0.032 * self.walk_amount).clamp(-0.04, 0.04);
        self.pos + vec3(0.0, 1.62 + bob, 0.0)
    }

    pub fn look_dir(&self) -> Vec3 {
        let cp = self.pitch.cos();
        vec3(self.yaw.sin() * cp, self.pitch.sin(), -self.yaw.cos() * cp).normalize_or_zero()
    }

    pub fn look_at_yaw_pitch(&mut self, dx: f32, dy: f32, sensitivity: f32, invert: bool) {
        self.yaw += dx * sensitivity;
        let dy = if invert { -dy } else { dy };
        self.pitch -= dy * sensitivity;
        self.pitch = self.pitch.clamp(-1.53, 1.53);
        if self.yaw > std::f32::consts::TAU {
            self.yaw -= std::f32::consts::TAU;
        } else if self.yaw < -std::f32::consts::TAU {
            self.yaw += std::f32::consts::TAU;
        }
    }

    pub fn update(
        &mut self,
        world: &World,
        dt: f32,
        wish: Vec3,
        jump: bool,
        descend: bool,
        sprint: bool,
        gravity: f32,
        sea_level: f32,
    ) {
        let dt = dt.clamp(0.0, 0.06);
        if dt <= 0.0 {
            return;
        }

        let wish = if wish.length_squared() > 1.0 {
            wish.normalize()
        } else {
            wish
        };
        self.sprinting = sprint && !self.flying;

        let probe = self.pos + vec3(0.0, 0.9, 0.0);
        // Only actual water counts: a dry shaft below sea level is still air.
        self.in_water = world.is_submerged(probe, sea_level);

        let speed = if self.flying {
            if self.sprinting {
                24.0
            } else {
                13.0
            }
        } else if self.in_water {
            4.2
        } else if self.sprinting {
            8.8
        } else {
            5.4
        };

        let accel = if self.flying {
            10.0
        } else if self.in_water {
            5.0
        } else if self.on_ground {
            55.0
        } else {
            9.0
        };

        let target = wish * speed;
        let blend = (accel * dt).clamp(0.0, 1.0);
        self.vel.x += (target.x - self.vel.x) * blend;
        self.vel.z += (target.z - self.vel.z) * blend;

        if self.flying {
            let target_y = if jump {
                9.5
            } else if descend {
                -9.5
            } else {
                0.0
            };
            self.vel.y += (target_y - self.vel.y) * (10.0 * dt).clamp(0.0, 1.0);
        } else if self.in_water {
            if jump {
                self.vel.y = 3.8;
            } else if descend {
                self.vel.y = -3.0;
            } else {
                self.vel.y -= gravity * 0.18 * dt;
                self.vel.y *= 1.0 - (1.9 * dt).min(0.7);
                self.vel.y = self.vel.y.clamp(-5.0, 4.0);
            }
            let drag = 1.0 - (2.2 * dt).min(0.65);
            self.vel.x *= drag;
            self.vel.z *= drag;
        } else {
            if jump && self.on_ground {
                self.vel.y = 7.9;
                self.on_ground = false;
            }
            self.vel.y -= gravity * dt;
            self.vel.y = self.vel.y.max(-55.0);
        }

        // Move in small substeps so fast falls cannot tunnel through thin
        // terrain features.
        let displacement = self.vel.length() * dt;
        let steps = if displacement > 0.28 {
            ((displacement / 0.22).ceil() as i32).clamp(2, 8)
        } else {
            1
        };
        let sub_dt = dt / steps as f32;
        self.on_ground = false;
        for _ in 0..steps {
            self.pos += self.vel * sub_dt;
            self.resolve(world);
        }

        // Keep the player inside the finite world.
        self.pos.x = self.pos.x.clamp(1.0, WORLD_X as f32 - 1.0);
        self.pos.z = self.pos.z.clamp(1.0, WORLD_Z as f32 - 1.0);
        self.pos.y = self.pos.y.clamp(0.3, WORLD_Y as f32 - 2.5);
        if self.pos.y <= 0.31 {
            self.on_ground = true;
            self.vel.y = self.vel.y.max(0.0);
        }

        // Foot probe for reliable ground contact on gentle slopes.
        if !self.on_ground {
            let below = self.pos + vec3(0.0, 0.06, 0.0);
            if world.density_at(below) > 0.0 {
                self.on_ground = true;
            }
        }

        let horizontal_speed = vec2(self.vel.x, self.vel.z).length();
        let moving = self.on_ground && horizontal_speed > 0.25;
        let amount_target = if moving { 1.0 } else { 0.0 };
        self.walk_amount += (amount_target - self.walk_amount) * (8.0 * dt).min(1.0);
        if moving {
            self.walk_phase += dt * (6.0 + horizontal_speed * 0.7);
        } else {
            self.walk_phase *= 1.0 - (3.0 * dt).min(1.0);
        }
    }

    fn resolve(&mut self, world: &World) {
        const RADIUS: f32 = 0.36;
        let heights = [0.18f32, 0.62, 1.08, 1.56];
        let angles = 6;

        for _ in 0..3 {
            let mut push = Vec3::ZERO;
            let mut pushed = false;
            for h in heights {
                for a in 0..angles {
                    let ang = a as f32 / angles as f32 * std::f32::consts::TAU;
                    let sample = self.pos
                        + vec3(ang.cos() * RADIUS, h, ang.sin() * RADIUS);
                    let d = world.density_at(sample);
                    if d <= 0.0 {
                        continue;
                    }
                    let grad = world.gradient_at(sample);
                    let glen = grad.length();
                    if glen < 0.05 {
                        push += vec3(0.0, 1.0, 0.0) * 0.02;
                        pushed = true;
                        continue;
                    }
                    let normal = (-grad) / glen;
                    let penetration = (d / glen).clamp(0.0, 0.65);
                    push += normal * (penetration * 0.82 + 0.004);
                    if normal.y > 0.42 {
                        self.on_ground = true;
                    }
                    let into = self.vel.dot(normal);
                    if into < 0.0 {
                        self.vel -= normal * into;
                    }
                    pushed = true;
                }
            }
            // Centre capsule samples catch floors and ceilings the ring misses.
            for h in [0.1f32, 0.9, 1.7] {
                let sample = self.pos + vec3(0.0, h, 0.0);
                let d = world.density_at(sample);
                if d <= 0.0 {
                    continue;
                }
                let grad = world.gradient_at(sample);
                let glen = grad.length().max(0.05);
                let normal = (-grad) / glen;
                let penetration = (d / glen).clamp(0.0, 0.65);
                push += normal * (penetration * 0.82 + 0.004);
                if normal.y > 0.42 {
                    self.on_ground = true;
                }
                let into = self.vel.dot(normal);
                if into < 0.0 {
                    self.vel -= normal * into;
                }
                pushed = true;
            }
            if !pushed || push.length_squared() < 1e-10 {
                break;
            }
            let len = push.length();
            if len > 0.9 {
                push *= 0.9 / len;
            }
            self.pos += push;
        }

        // A horizontal velocity check above the feet helps when we stand on a
        // very sharp ridge where only the outer ring samples touch.
        let down = self.pos + vec3(0.0, -0.08, 0.0);
        if world.density_at(down) > 0.0 && self.vel.y <= 0.2 {
            self.on_ground = true;
            self.vel.y = self.vel.y.max(0.0);
        }
    }
}
