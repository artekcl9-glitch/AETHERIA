//! Materials and the ten-slot hotbar.
//!
//! The hotbar has ten slots. Slots are selected with the number keys
//! 1..9 for the first nine slots and 0 for the tenth (last) slot.

use macroquad::prelude::*;

pub const INV_SLOTS: usize = 13;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Substance {
    Air = 0,
    Dirt = 1,
    Grass = 2,
    Stone = 3,
    Sand = 4,
    Snow = 5,
    Clay = 6,
    Wood = 7,
    Leaves = 8,
    Crystal = 9,
    Obsidian = 10,
    // Ids 11..13 are reserved: 11 is the built-plank material and 12/13 are the
    // grass/leaf cutout cards. The new carried materials start at 14.
    Brick = 14,
    Ice = 15,
    Gravel = 16,
}

impl Substance {
    /// The ten substances that can be carried in the hotbar, in slot order.
    pub const HOTBAR: [Substance; INV_SLOTS] = [
        Substance::Dirt,
        Substance::Grass,
        Substance::Stone,
        Substance::Sand,
        Substance::Snow,
        Substance::Clay,
        Substance::Wood,
        Substance::Leaves,
        Substance::Crystal,
        Substance::Obsidian,
        Substance::Brick,
        Substance::Ice,
        Substance::Gravel,
    ];

    pub fn id(self) -> u8 {
        self as u8
    }

    pub fn from_id(id: u8) -> Self {
        match id {
            1 => Substance::Dirt,
            2 => Substance::Grass,
            3 => Substance::Stone,
            4 => Substance::Sand,
            5 => Substance::Snow,
            6 => Substance::Clay,
            7 => Substance::Wood,
            8 => Substance::Leaves,
            9 => Substance::Crystal,
            10 => Substance::Obsidian,
            14 => Substance::Brick,
            15 => Substance::Ice,
            16 => Substance::Gravel,
            _ => Substance::Air,
        }
    }

    pub fn is_solid(self) -> bool {
        !matches!(self, Substance::Air)
    }

    pub fn name(self) -> &'static str {
        match self {
            Substance::Air => "Aire",
            Substance::Dirt => "Tierra",
            Substance::Grass => "Hierba",
            Substance::Stone => "Piedra",
            Substance::Sand => "Arena",
            Substance::Snow => "Nieve",
            Substance::Clay => "Arcilla",
            Substance::Wood => "Madera",
            Substance::Leaves => "Hojas",
            Substance::Crystal => "Cristal",
            Substance::Obsidian => "Obsidiana",
            Substance::Brick => "Ladrillo",
            Substance::Ice => "Hielo",
            Substance::Gravel => "Grava",
        }
    }

    /// Linear-space base colour used by the terrain shader.
    pub fn base_color(self) -> Vec3 {
        match self {
            Substance::Air => vec3(0.0, 0.0, 0.0),
            Substance::Dirt => vec3(0.30, 0.21, 0.14),
            Substance::Grass => vec3(0.19, 0.34, 0.11),
            Substance::Stone => vec3(0.36, 0.37, 0.39),
            Substance::Sand => vec3(0.66, 0.58, 0.40),
            Substance::Snow => vec3(0.84, 0.88, 0.93),
            Substance::Clay => vec3(0.48, 0.26, 0.19),
            Substance::Wood => vec3(0.42, 0.29, 0.16),
            Substance::Leaves => vec3(0.14, 0.32, 0.11),
            Substance::Crystal => vec3(0.22, 0.62, 0.72),
            Substance::Obsidian => vec3(0.07, 0.06, 0.10),
            Substance::Brick => vec3(0.58, 0.27, 0.19),
            Substance::Ice => vec3(0.62, 0.84, 0.95),
            Substance::Gravel => vec3(0.44, 0.43, 0.40),
        }
    }

    /// Natural materials that look wrong as a spherical density blob.
    pub fn can_brush(self) -> bool {
        !matches!(self, Substance::Wood | Substance::Leaves)
    }

    /// Colour used by the immediate-mode UI (already roughly gamma-corrected).
    pub fn ui_color(self) -> Color {
        let c = self.base_color();
        Color::new(
            c.x.powf(1.0 / 2.2),
            c.y.powf(1.0 / 2.2),
            c.z.powf(1.0 / 2.2),
            1.0,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ItemStack {
    pub substance: Substance,
    pub count: u32,
}

#[derive(Clone, Debug)]
pub struct Inventory {
    pub slots: [ItemStack; INV_SLOTS],
    pub selected: usize,
    /// Temporary testing mode: nothing is consumed and the UI shows "inf".
    pub infinite: bool,
}

impl Inventory {
    pub fn new() -> Self {
        let mut slots = [ItemStack {
            substance: Substance::Dirt,
            count: 0,
        }; INV_SLOTS];
        for (slot, substance) in slots.iter_mut().zip(Substance::HOTBAR.iter()) {
            slot.substance = *substance;
            slot.count = match substance {
                Substance::Crystal => 16,
                Substance::Obsidian => 24,
                Substance::Ice => 32,
                _ => 48,
            };
        }
        Self {
            slots,
            selected: 0,
            infinite: true,
        }
    }

    pub fn selected_stack(&self) -> ItemStack {
        self.slots[self.selected.min(INV_SLOTS - 1)]
    }

    /// Select with a digit scroll offset: 0..9 maps to visual slots 1..9,0.
    pub fn select(&mut self, slot: usize) {
        if slot < INV_SLOTS {
            self.selected = slot;
        }
    }

    pub fn cycle(&mut self, delta: i32) {
        let n = INV_SLOTS as i32;
        self.selected = (((self.selected as i32 + delta) % n + n) % n) as usize;
    }

    pub fn add(&mut self, substance: Substance, amount: u32) {
        if amount == 0 || self.infinite {
            return;
        }
        if let Some(stack) = self
            .slots
            .iter_mut()
            .find(|stack| stack.substance == substance)
        {
            stack.count = stack.count.saturating_add(amount).min(9999);
        }
    }

    /// Consume one item from the selected slot. Returns false when empty.
    pub fn consume_selected(&mut self) -> bool {
        if self.infinite {
            return true;
        }
        if self.slots[self.selected].count > 0 {
            self.slots[self.selected].count -= 1;
            true
        } else {
            false
        }
    }

    /// Text shown for a stack count in the hotbar/inventory.
    pub fn count_text(&self, stack: &ItemStack) -> String {
        if self.infinite {
            "inf".to_owned()
        } else if stack.count > 999 {
            "999+".to_owned()
        } else {
            stack.count.to_string()
        }
    }

    /// The label shown in the corner of a slot: 1..9 and then 0 for slot ten.
    pub fn slot_label(slot: usize) -> &'static str {
        match slot {
            0 => "1",
            1 => "2",
            2 => "3",
            3 => "4",
            4 => "5",
            5 => "6",
            6 => "7",
            7 => "8",
            8 => "9",
            9 => "0",
            10 => "-",
            11 => "=",
            _ => "[",
        }
    }
}
