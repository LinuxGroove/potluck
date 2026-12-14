//! Tools and weapons as they're held: each a handful of flat colored boxes,
//! as the sword is built (grip, a wide guard, a flat blade, a narrower
//! tip), in place of its picture cut out. The game's own go by their
//! pictures' names (`sword_iron`); a creation's tool or weapon takes the
//! shape its name says (a Moonblade is a sword, a Gnome's pick a pickaxe)
//! in its picture's colors, and any other keeps its picture.
//!
//! A model's own space: the hand holds it at the origin, its handle runs up
//! +Y, what works (an edge, a hoe's blade) faces -Z, and it's thin along X.
//! A unit is a block.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::made::Picture;

/// How a model is held, which says how it sits in a hand and in the view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    /// A sword, a spear, a sickle, shears: out ahead of the fist.
    Blade,
    /// A pickaxe, an axe, a shovel, a hoe, a hammer: raised ahead.
    Tool,
    /// A fishing rod: long, up and ahead.
    Rod,
    /// A bow: upright.
    Bow,
    /// A shield: upright, facing ahead.
    Shield,
    /// A bucket, a watering can, a sling: hanging from the fist.
    Hang,
}

/// What a box is made to look like: flat color, or polished metal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    Matte,
    Metal,
}

/// One box: its middle, its size, its color (sRGB), its finish, and a lean
/// about X (radians) round its middle.
#[derive(Clone, Copy, Debug)]
pub struct Bit {
    pub at: Vec3,
    pub size: Vec3,
    pub color: u32,
    pub finish: Finish,
    pub lean: f32,
}

pub struct Model {
    pub hold: Hold,
    pub bits: Vec<Bit>,
}

/// What a model's parts are colored with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    /// The head or blade, and a darker shade of it.
    pub head: u32,
    pub shade: u32,
    /// A sword's guard.
    pub guard: u32,
    /// The handle, or a sword's grip.
    pub handle: u32,
    pub grip: u32,
    pub finish: Finish,
}

const WOOD: u32 = 0x805833;
const DARK_WOOD: u32 = 0x553820;
const GRIP: u32 = 0x5c3b21;
const GOLD: u32 = 0xd9ad4d;
const BINDING: u32 = 0x7a4026;
const CREAM: u32 = 0xe0d6c4;
const IRON: u32 = 0xbcc7d8;
const IRON_SHADE: u32 = 0x808a9a;
const COPPER: u32 = 0xd8763a;
const COPPER_SHADE: u32 = 0xa34a22;

fn colors(made: &str) -> Colors {
    let (head, shade, guard, finish) = match made {
        "wood" => (0xb58a55, 0x95693e, DARK_WOOD, Finish::Matte),
        "stone" => (0x9ea1a5, 0x6f747b, DARK_WOOD, Finish::Matte),
        "copper" => (COPPER, COPPER_SHADE, GOLD, Finish::Metal),
        "moonsilver" => (0xa6d2ff, 0x6c93c8, GOLD, Finish::Metal),
        _ => (IRON, IRON_SHADE, GOLD, Finish::Metal),
    };
    Colors { head, shade, guard, handle: WOOD, grip: GRIP, finish }
}

/// Boxes being gathered.
#[derive(Default)]
struct Bits(Vec<Bit>);

impl Bits {
    fn add(&mut self, at: [f32; 3], size: [f32; 3], color: u32, finish: Finish) -> &mut Bit {
        self.0.push(Bit { at: Vec3::from_array(at), size: Vec3::from_array(size), color, finish, lean: 0.0 });
        self.0.last_mut().expect("just pushed")
    }

    fn matte(&mut self, at: [f32; 3], size: [f32; 3], color: u32) -> &mut Bit {
        self.add(at, size, color, Finish::Matte)
    }

    /// A box from `a` to `b` (in the plane of Y and Z), `wide` along X and
    /// `thick` across.
    fn rod(&mut self, a: (f32, f32), b: (f32, f32), wide: f32, thick: f32, color: u32, finish: Finish) {
        let (dy, dz) = (b.0 - a.0, b.1 - a.1);
        let long = dy.hypot(dz);
        self.add([0.0, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0], [wide, long, thick], color, finish).lean = dz.atan2(dy);
    }

    /// The wooden handle most tools share, with a binding under the head.
    fn handle(&mut self, from: f32, to: f32, c: Colors) {
        self.matte([0.0, (from + to) / 2.0, 0.0], [0.05, to - from, 0.05], c.handle);
    }

    fn binding(&mut self, y: f32) {
        self.matte([0.0, y, 0.0], [0.068, 0.045, 0.068], BINDING);
    }
}

fn sword(c: Colors) -> Model {
    let mut b = Bits::default();
    b.matte([0.0, 0.0, 0.0], [0.06, 0.2, 0.06], c.grip);
    b.add([0.0, 0.125, 0.0], [0.065, 0.05, 0.24], c.guard, c.finish);
    b.add([0.0, 0.435, 0.0], [0.035, 0.57, 0.12], c.head, c.finish);
    b.add([0.0, 0.75, 0.0], [0.035, 0.06, 0.06], c.head, c.finish);
    Model { hold: Hold::Blade, bits: b.0 }
}

fn pickaxe(c: Colors) -> Model {
    let mut b = Bits::default();
    b.handle(-0.12, 0.6, c);
    b.binding(0.52);
    b.add([0.0, 0.61, 0.0], [0.08, 0.09, 0.16], c.shade, c.finish);
    // two arms curving down to their points
    for side in [-1.0f32, 1.0] {
        b.rod((0.615, 0.06 * side), (0.585, 0.21 * side), 0.062, 0.072, c.head, c.finish);
        b.rod((0.59, 0.19 * side), (0.52, 0.31 * side), 0.045, 0.048, c.head, c.finish);
    }
    Model { hold: Hold::Tool, bits: b.0 }
}

fn axe(c: Colors) -> Model {
    let mut b = Bits::default();
    b.handle(-0.12, 0.66, c);
    b.binding(0.43);
    b.add([0.0, 0.55, 0.0], [0.078, 0.15, 0.09], c.shade, c.finish);
    b.add([0.0, 0.55, -0.095], [0.05, 0.17, 0.11], c.head, c.finish);
    b.add([0.0, 0.55, -0.165], [0.036, 0.26, 0.05], c.head, c.finish);
    b.add([0.0, 0.55, 0.065], [0.062, 0.1, 0.045], c.shade, c.finish);
    Model { hold: Hold::Tool, bits: b.0 }
}

fn shovel(c: Colors) -> Model {
    let mut b = Bits::default();
    b.handle(-0.13, 0.5, c);
    b.matte([0.0, -0.14, 0.0], [0.055, 0.045, 0.15], c.handle);
    b.binding(0.46);
    b.add([0.0, 0.52, 0.0], [0.06, 0.06, 0.1], c.shade, c.finish);
    b.add([0.0, 0.65, 0.0], [0.04, 0.2, 0.2], c.head, c.finish);
    b.add([0.0, 0.775, 0.0], [0.04, 0.05, 0.13], c.head, c.finish);
    Model { hold: Hold::Tool, bits: b.0 }
}

fn hoe(c: Colors) -> Model {
    let mut b = Bits::default();
    b.handle(-0.12, 0.66, c);
    b.binding(0.55);
    b.add([0.0, 0.625, -0.06], [0.065, 0.06, 0.14], c.shade, c.finish);
    // the blade, across, turned back toward the hand
    b.add([0.0, 0.575, -0.15], [0.19, 0.14, 0.04], c.head, c.finish);
    Model { hold: Hold::Tool, bits: b.0 }
}

fn hammer(c: Colors) -> Model {
    let mut b = Bits::default();
    b.handle(-0.12, 0.52, c);
    b.binding(0.44);
    b.add([0.0, 0.56, 0.0], [0.13, 0.13, 0.26], c.shade, c.finish);
    for side in [-1.0f32, 1.0] {
        b.add([0.0, 0.56, 0.145 * side], [0.15, 0.15, 0.04], c.head, c.finish);
    }
    Model { hold: Hold::Tool, bits: b.0 }
}

/// A sickle's crescent: boxes along a ring segment round (`cu`, `cv`) in
/// the icon's pixels (u up the handle, v across it), so the model and the
/// icon are the same shape.
fn sickle(c: Colors) -> Model {
    const K: f32 = 0.0125;
    let to_model = |u: f32, v: f32| ((u + 18.0) * K, v * K);
    let (cu, cv, r_in, wmax, a0, a1) = (-1.0f32, -15.0f32, 12.0f32, 5.6f32, 92.0f32, -112.0f32);
    let mut b = Bits::default();
    b.add([0.0, 0.02, 0.0], [0.052, 0.28, 0.052], c.handle, Finish::Matte);
    for y in [-0.06, -0.02, 0.02, 0.06, 0.10] {
        b.matte([0.0, y, 0.0], [0.064, 0.022, 0.064], BINDING);
    }
    b.matte([0.0, -0.14, 0.0], [0.07, 0.045, 0.07], c.handle);
    b.add([0.0, 0.17, 0.0], [0.07, 0.06, 0.07], c.shade, c.finish);
    b.add([0.0, 0.22, 0.0], [0.03, 0.09, 0.04], c.shade, c.finish);
    // the blade, wide at its base and tapering to the point
    let steps = 14;
    let at = |i: usize| {
        let t = i as f32 / steps as f32;
        let ang = (a0 + (a1 - a0) * t).to_radians();
        let w = wmax * (1.0 - t.powf(1.7)).powf(0.9) * (0.7 + 0.3 * (t / 0.3).min(1.0));
        let w = w.max(0.6);
        let r = r_in + w / 2.0;
        (to_model(cu + r * ang.cos(), cv + r * ang.sin()), w * K * 1.25)
    };
    for i in 0..steps {
        let ((p, wa), (q, wb)) = (at(i), at(i + 1));
        b.rod(p, q, 0.03 * (1.15 - 0.4 * i as f32 / steps as f32), (wa + wb) / 2.0 * 1.05, c.head, c.finish);
    }
    Model { hold: Hold::Blade, bits: b.0 }
}

fn shears() -> Model {
    let (c, mut b) = (colors("iron"), Bits::default());
    for side in [-1.0f32, 1.0] {
        // each blade crosses to the other side above the rivet
        b.rod((0.1, -0.035 * side), (0.4, 0.055 * side), 0.025, 0.05, c.head, c.finish);
        b.rod((-0.06, 0.07 * side), (0.12, -0.035 * side), 0.03, 0.03, c.shade, c.finish);
        for (at, size) in [([0.0, -0.07, 0.07 * side], [0.04, 0.03, 0.1]), ([0.0, -0.17, 0.07 * side], [0.04, 0.03, 0.1]), ([0.0, -0.12, 0.115 * side], [0.04, 0.1, 0.03]), ([0.0, -0.12, 0.025 * side], [0.04, 0.1, 0.03])] {
            b.matte(at, size, 0xae3934);
        }
    }
    b.add([0.0, 0.12, 0.0], [0.07, 0.04, 0.04], GOLD, Finish::Metal);
    Model { hold: Hold::Blade, bits: b.0 }
}

fn spear() -> Model {
    let (c, mut b) = (colors("iron"), Bits::default());
    b.matte([0.0, 0.15, 0.0], [0.045, 1.2, 0.045], c.handle);
    b.binding(0.74);
    b.add([0.0, 0.8, 0.0], [0.035, 0.08, 0.08], c.head, c.finish);
    b.add([0.0, 0.89, 0.0], [0.03, 0.1, 0.13], c.head, c.finish);
    b.add([0.0, 0.975, 0.0], [0.028, 0.07, 0.08], c.head, c.finish);
    b.add([0.0, 1.035, 0.0], [0.025, 0.05, 0.035], c.head, c.finish);
    Model { hold: Hold::Blade, bits: b.0 }
}

fn arrow() -> Model {
    let (c, mut b) = (colors("stone"), Bits::default());
    b.matte([0.0, 0.2, 0.0], [0.025, 0.56, 0.025], c.handle);
    b.matte([0.0, 0.51, 0.0], [0.025, 0.07, 0.08], c.shade);
    b.matte([0.0, 0.565, 0.0], [0.025, 0.05, 0.035], c.shade);
    for (size, color) in [([0.012, 0.13, 0.09], 0xb8463a), ([0.09, 0.13, 0.012], CREAM)] {
        b.matte([0.0, -0.03, 0.0], size, color);
    }
    Model { hold: Hold::Blade, bits: b.0 }
}

fn bow() -> Model {
    let mut b = Bits::default();
    b.matte([0.0, 0.0, 0.0], [0.065, 0.17, 0.065], BINDING);
    for side in [-1.0f32, 1.0] {
        let points = [(0.07, 0.0), (0.21, 0.025), (0.33, 0.085), (0.42, 0.17)];
        for (i, w) in points.windows(2).enumerate() {
            b.rod((w[0].0 * side, w[0].1), (w[1].0 * side, w[1].1), 0.05 - 0.008 * i as f32, 0.052 - 0.008 * i as f32, WOOD, Finish::Matte);
        }
    }
    // the string, on the archer's side
    b.matte([0.0, 0.0, 0.17], [0.01, 0.84, 0.01], CREAM);
    Model { hold: Hold::Bow, bits: b.0 }
}

fn shield() -> Model {
    let (c, mut b) = (colors("iron"), Bits::default());
    b.matte([0.0, 0.02, -0.07], [0.34, 0.38, 0.045], WOOD);
    b.matte([0.0, -0.2, -0.07], [0.22, 0.08, 0.045], WOOD);
    for (at, size) in [([0.0, 0.225, -0.07], [0.38, 0.035, 0.06]), ([-0.18, 0.02, -0.07], [0.035, 0.4, 0.06]), ([0.18, 0.02, -0.07], [0.035, 0.4, 0.06]), ([0.0, -0.245, -0.07], [0.24, 0.035, 0.06])] {
        b.add(at, size, c.shade, c.finish);
    }
    b.add([0.0, 0.0, -0.105], [0.1, 0.1, 0.045], c.head, c.finish);
    // the grip behind it
    b.matte([0.0, 0.0, -0.02], [0.04, 0.14, 0.06], GRIP);
    Model { hold: Hold::Shield, bits: b.0 }
}

fn bucket(full: Option<u32>) -> Model {
    let (c, mut b) = (colors("iron"), Bits::default());
    // the handle, held at its top
    b.add([0.0, 0.0, 0.0], [0.28, 0.025, 0.025], c.shade, c.finish);
    for side in [-1.0f32, 1.0] {
        b.add([0.135 * side, -0.065, 0.0], [0.022, 0.13, 0.025], c.shade, c.finish);
        b.add([0.125 * side, -0.24, 0.0], [0.03, 0.23, 0.28], c.head, c.finish);
        b.add([0.0, -0.24, 0.125 * side], [0.22, 0.23, 0.03], c.head, c.finish);
        // the rim
        b.add([0.13 * side, -0.125, 0.0], [0.035, 0.025, 0.29], c.shade, c.finish);
        b.add([0.0, -0.125, 0.13 * side], [0.225, 0.025, 0.035], c.shade, c.finish);
    }
    b.add([0.0, -0.345, 0.0], [0.25, 0.03, 0.25], c.shade, c.finish);
    if let Some(color) = full {
        b.matte([0.0, -0.17, 0.0], [0.22, 0.03, 0.22], color);
    }
    Model { hold: Hold::Hang, bits: b.0 }
}

fn watering_can() -> Model {
    let (c, mut b) = (colors("copper"), Bits::default());
    b.add([0.0, 0.0, 0.02], [0.03, 0.03, 0.2], c.shade, c.finish);
    for z in [-0.07, 0.11] {
        b.add([0.0, -0.05, z], [0.03, 0.09, 0.03], c.shade, c.finish);
    }
    b.add([0.0, -0.19, 0.02], [0.18, 0.2, 0.24], c.head, c.finish);
    b.add([0.0, -0.085, 0.02], [0.19, 0.025, 0.25], c.shade, c.finish);
    // the spout, up and ahead to its rose
    b.rod((-0.24, -0.09), (-0.08, -0.29), 0.045, 0.045, c.head, c.finish);
    b.add([0.0, -0.065, -0.305], [0.1, 0.1, 0.04], c.shade, c.finish).lean = -0.7;
    Model { hold: Hold::Hang, bits: b.0 }
}

fn sling() -> Model {
    let mut b = Bits::default();
    b.matte([0.0, 0.01, 0.0], [0.05, 0.04, 0.05], BINDING);
    for side in [-1.0f32, 1.0] {
        b.rod((0.0, 0.01 * side), (-0.36, 0.07 * side), 0.012, 0.012, CREAM, Finish::Matte);
    }
    b.matte([0.0, -0.385, 0.0], [0.09, 0.05, 0.17], BINDING);
    b.matte([0.0, -0.34, 0.0], [0.075, 0.07, 0.085], 0x787b80);
    Model { hold: Hold::Hang, bits: b.0 }
}

fn fishing_rod() -> Model {
    let mut b = Bits::default();
    b.matte([0.0, -0.01, 0.0], [0.055, 0.24, 0.055], GRIP);
    b.matte([0.0, 0.42, 0.0], [0.035, 0.62, 0.035], WOOD);
    b.matte([0.0, 0.9, 0.0], [0.022, 0.36, 0.022], WOOD);
    b.add([0.0, 0.16, -0.055], [0.05, 0.08, 0.075], IRON_SHADE, Finish::Metal);
    // the line hangs from the tip to a bobber
    let (tip, end) = ((1.07, 0.0), (0.74, -0.2));
    b.rod(tip, end, 0.008, 0.008, CREAM, Finish::Matte);
    b.matte([0.0, end.0, end.1], [0.055, 0.04, 0.055], CREAM);
    b.matte([0.0, end.0 - 0.037, end.1 - 0.022], [0.055, 0.04, 0.055], 0xc93a33);
    Model { hold: Hold::Rod, bits: b.0 }
}

fn flint_and_steel() -> Model {
    let mut b = Bits::default();
    // the steel, a loop round the fingers, and the flint held with it
    for (at, size) in [([0.0, 0.07, -0.02], [0.04, 0.035, 0.17]), ([0.0, -0.08, -0.02], [0.04, 0.035, 0.17]), ([0.0, -0.005, -0.09], [0.04, 0.16, 0.035])] {
        b.add(at, size, IRON_SHADE, Finish::Metal);
    }
    b.matte([0.0, 0.14, 0.03], [0.05, 0.09, 0.08], 0x4a4d55);
    b.matte([0.0, 0.2, 0.025], [0.04, 0.04, 0.04], 0x62656b);
    Model { hold: Hold::Blade, bits: b.0 }
}

/// A shape a creation's tool or weapon can take, in its colors.
type Shape = fn(Colors) -> Model;

/// The game's own tool or weapon with this picture, if it is one.
pub fn of_icon(icon: &str) -> Option<Model> {
    let shaped = |shape: &str| -> Option<Shape> {
        match shape {
            "sword" => Some(sword),
            "pickaxe" => Some(pickaxe),
            "axe" => Some(axe),
            "shovel" => Some(shovel),
            "hoe" => Some(hoe),
            _ => None,
        }
    };
    if let Some((shape, made)) = icon.split_once('_') {
        if let (Some(f), "wood" | "stone" | "copper" | "iron" | "moonsilver") = (shaped(shape), made) {
            return Some(f(colors(made)));
        }
    }
    Some(match icon {
        "shears" => shears(),
        "sickle" => sickle(colors("copper")),
        "hammer" => hammer(colors("iron")),
        "bucket" => bucket(None),
        "bucket_water" => bucket(Some(0x2f6db3)),
        "bucket_milk" => bucket(Some(0xf4f6f8)),
        "watering_can" => watering_can(),
        "fishing_rod" => fishing_rod(),
        "flint_and_steel" => flint_and_steel(),
        "bow" => bow(),
        "arrow" => arrow(),
        "sling" => sling(),
        "spear" => spear(),
        "shield" => shield(),
        _ => return None,
    })
}

/// The model for a creation's tool or weapon, by what its name says it is,
/// in its picture's colors.
pub fn of_made(name: &str, picture: &Picture) -> Option<Model> {
    let words: Vec<String> = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
    let shape: Shape = words.iter().rev().find_map(|w| -> Option<Shape> {
        let ends = |ends: &[&str]| ends.iter().any(|e| w.ends_with(e));
        // longer names first: a pickaxe is no axe
        Some(if ends(&["pickaxe", "pick"]) {
            pickaxe
        } else if ends(&["axe", "hatchet"]) {
            axe
        } else if ends(&["sword", "blade", "dagger", "knife", "saber"]) {
            sword
        } else if ends(&["shovel", "spade"]) {
            shovel
        } else if w == "hoe" {
            hoe
        } else if ends(&["hammer", "mallet"]) {
            hammer
        } else if ends(&["sickle", "scythe"]) {
            sickle
        } else if ends(&["spear"]) || w == "lance" {
            |_| spear()
        } else if w == "bow" || ends(&["longbow", "shortbow"]) {
            |_| bow()
        } else {
            return None;
        })
    })?;
    let mut model = shape(from_picture(picture));
    if words.first().is_some_and(|w| w == "broken") {
        snap_off(&mut model);
    }
    Some(model)
}

/// A worn out tool ("Broken ...") is its tool with the ends snapped off: the
/// two boxes furthest from the hand go.
fn snap_off(model: &mut Model) {
    // up the handle, and twice as much out to either side of it
    let out = |b: &Bit| b.at.y + 2.0 * b.at.z.abs();
    for _ in 0..2 {
        let far = (0..model.bits.len()).max_by(|&a, &b| out(&model.bits[a]).total_cmp(&out(&model.bits[b])));
        if let Some(i) = far.filter(|_| model.bits.len() > 2) {
            model.bits.remove(i);
        }
    }
}

fn brightness(c: u32) -> u32 {
    let [_, r, g, b] = c.to_be_bytes();
    (r as u32 * 3 + g as u32 * 6 + b as u32) / 10
}

/// A tool's colors out of its picture, drawn corner to corner as the game's
/// are, the handle at the bottom left: the head is what's most seen toward
/// the top right, the handle toward the bottom left, a guard what's most
/// seen between them away from that line. The darkest color, the outline, is
/// left out.
fn from_picture(p: &Picture) -> Colors {
    let n = p.size.max(1);
    let hex = |c: [u8; 4]| u32::from_be_bytes([0, c[0], c[1], c[2]]);
    let shown: Vec<(f32, f32, u32)> = (0..n * n)
        .filter_map(|i| {
            let c = *p.rgba.get(i).filter(|c| c[3] > 127)?;
            let (x, y) = ((i % n) as f32 / n as f32, 1.0 - (i / n) as f32 / n as f32);
            // along the handle from the bottom left, and off to either side
            Some(((x + y) / 2.0, (x - y).abs(), hex(c)))
        })
        .collect();
    let darkest = shown.iter().map(|s| s.2).min_by_key(|c| brightness(*c));
    // the colors where `keep` says, most seen first
    let most = |keep: &dyn Fn(f32, f32) -> bool| -> Vec<u32> {
        let mut seen: Vec<(u32, usize)> = vec![];
        for &(_, _, c) in shown.iter().filter(|s| keep(s.0, s.1) && Some(s.2) != darkest) {
            match seen.iter_mut().find(|x| x.0 == c) {
                Some(x) => x.1 += 1,
                None => seen.push((c, 1)),
            }
        }
        seen.sort_by(|a, b| b.1.cmp(&a.1).then(brightness(b.0).cmp(&brightness(a.0))));
        seen.into_iter().map(|x| x.0).collect()
    };
    let iron = colors("iron");
    let top = most(&|u, _| u > 0.58);
    let mut two: Vec<u32> = top.iter().take(2).copied().collect();
    two.sort_by_key(|c| std::cmp::Reverse(brightness(*c)));
    // a near-white glint is no head's color
    if two.len() == 2 && brightness(two[0]) > 225 {
        two.swap(0, 1);
    }
    let head = two.first().copied().unwrap_or(iron.head);
    let shade = two.get(1).copied().unwrap_or(head);
    let handle = most(&|u, off| u < 0.36 && off < 0.2).first().copied().unwrap_or(WOOD);
    let guard = most(&|u, off| (0.2..0.55).contains(&u) && off > 0.12).into_iter().find(|c| *c != head && *c != handle).unwrap_or(GOLD);
    Colors { head, shade, guard, handle, grip: handle, finish: Finish::Metal }
}

/// The boxes of one finish as a mesh, each face flat in its box's color.
pub fn mesh(bits: &[Bit], finish: Finish) -> Option<Mesh> {
    let (mut pos, mut normal, mut uv, mut color, mut index) = (vec![], vec![], vec![], vec![], vec![]);
    for b in bits.iter().filter(|b| b.finish == finish) {
        let turn = Quat::from_rotation_x(b.lean);
        let [_, r, g, bl] = b.color.to_be_bytes();
        let c = Color::srgb_u8(r, g, bl).to_linear().to_f32_array();
        for n in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
            // two directions along the face, turning left from one to the other
            let along = if n.y != 0.0 { Vec3::Z } else { Vec3::Y };
            let across = along.cross(n);
            let i = pos.len() as u32;
            for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = (n + across * s + along * t) * b.size * 0.5;
                pos.push((b.at + turn * corner).to_array());
                normal.push((turn * n).to_array());
                uv.push([(s + 1.0) / 2.0, (1.0 - t) / 2.0]);
                color.push(c);
            }
            index.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    }
    (!pos.is_empty()).then(|| {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, color)
            .with_inserted_indices(Indices::U32(index))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{ITEMS, SHIELD};

    #[test]
    fn a_broken_tool_is_its_tool_with_the_ends_snapped_off() {
        let picture = Picture { size: 1, rgba: vec![[126, 107, 80, 255]], glow: vec![false] };
        let whole = of_made("Wooden pickaxe", &picture).expect("a pickaxe");
        let broken = of_made("Broken wooden pickaxe", &picture).expect("still a pickaxe");
        assert_eq!(broken.bits.len(), whole.bits.len() - 2);
        let reach = |m: &Model| m.bits.iter().map(|b| b.at.z.abs()).fold(0.0, f32::max);
        assert!(reach(&broken) < reach(&whole) * 0.6, "both points are gone ({} {})", reach(&broken), reach(&whole));
    }

    #[test]
    fn every_tool_and_weapon_has_a_model_that_fits_the_hand() {
        let want = ["pickaxe_", "axe_", "shovel_", "sword_", "hoe_"];
        let gear = ["shears", "sickle", "hammer", "bucket", "bucket_water", "bucket_milk", "watering_can", "fishing_rod", "flint_and_steel", "bow", "arrow", "sling", "spear", "shield"];
        let mut n = 0;
        for item in ITEMS {
            let tool = want.iter().any(|w| item.icon.starts_with(w)) || gear.contains(&item.icon);
            let model = of_icon(item.icon);
            assert_eq!(model.is_some(), tool, "{}", item.name);
            let Some(m) = model else { continue };
            n += 1;
            // something's where the hand closes, and nothing reaches far off
            assert!(m.bits.iter().any(|b| (b.at.abs() - b.size / 2.0).max_element() <= 0.09), "{} is held at its origin", item.name);
            for b in &m.bits {
                assert!(b.at.length() + b.size.length() / 2.0 < 1.25 && b.size.min_element() > 0.0, "{}: {b:?}", item.name);
            }
            let verts: usize = [Finish::Matte, Finish::Metal].iter().filter_map(|f| mesh(&m.bits, *f)).map(|m| m.count_vertices()).sum();
            assert_eq!(verts, m.bits.len() * 24);
        }
        assert_eq!(n, 25 + gear.len());
        assert!(of_icon(crate::items::icon(SHIELD)).is_some());
    }

    #[test]
    fn a_boxs_faces_point_out() {
        let bit = Bit { at: Vec3::new(1.0, 2.0, 3.0), size: Vec3::new(0.2, 0.4, 0.6), color: 0xffffff, finish: Finish::Matte, lean: 0.4 };
        let m = mesh(&[bit], Finish::Matte).unwrap();
        let pos = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
        let normal = m.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().as_float3().unwrap().to_vec();
        let Some(Indices::U32(index)) = m.indices() else { panic!("indices") };
        for t in index.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(pos[t[i] as usize]));
            let n = Vec3::from_array(normal[t[0] as usize]);
            assert!((b - a).cross(c - a).dot(n) > 0.0, "wound to face out");
            assert!((a - bit.at).dot(n) > 0.0, "points away from the middle");
        }
    }

    #[test]
    fn a_creations_tool_takes_its_names_shape_in_its_pictures_colors() {
        // a sword drawn corner to corner: blade, guard, grip, a dark outline
        let rows = ["..............km", ".............kmm", "............kmm.", "...........kmm..", "..........kmm...", ".........kmm....", "........kmm.....", ".......kmm......", "..g...kmm.......", "...g.kmm........", "....gkm.........", "....hgk.........", "...hk.g.........", "..hk............", ".hk.............", "................"];
        let letters = rows.concat();
        let rgba = letters.chars().map(|c| match c {
            'm' => [0x9f, 0xf0, 0xec, 255],
            'g' => [0xc8, 0xa0, 0x40, 255],
            'h' => [0x5a, 0x3a, 0x1e, 255],
            'k' => [0x2a, 0x2d, 0x3a, 255],
            _ => [0; 4],
        });
        let p = Picture { size: 16, rgba: rgba.collect(), glow: vec![false; 256] };
        let c = from_picture(&p);
        assert_eq!((c.head, c.guard, c.handle), (0x9ff0ec, 0xc8a040, 0x5a3a1e));
        let held = |n: &str| of_made(n, &p).map(|m| (m.hold, m.bits.len()));
        assert_eq!(held("Moonblade"), Some((Hold::Blade, 4)));
        assert_eq!(held("Gnome's pick").map(|h| h.0), Some(Hold::Tool));
        assert_ne!(held("Evensteel pickaxe"), held("Evensteel axe"));
        assert_eq!(held("Saddle"), None);
        assert_eq!(held("Rainbow"), None, "a rainbow is no bow");
    }
}
