//! The base game's blocks: what each looks like and how it behaves.
//!
//! Block ids are two bytes, stored in chunks and sent over the network, so
//! never renumber one; add new blocks at the end. The hand-written blocks
//! are `BLOCKS` (ids under 256); `shaped` makes the stairs, slabs and walls
//! of the blocks in `SHAPED` from `FIRST_SHAPED` up, eight ids each, and
//! the doors, trapdoors and beds from `FIRST_DOOR`, `FIRST_BED` and
//! `MORE_DOORS`. The game's last blocks go from `FIRST_MORE` (`building`:
//! fences, gates, panes, ladders, banners and the colors of concrete and
//! terracotta), and `FIRST_RESERVED` to `FIRST_MORE` is free for more of the
//! game's own. Items take the ids from 2048 (`items`). Ids from `FIRST_MADE`
//! up, `MADE_BLOCKS` of them, are blocks creations made (`made`), given out
//! by each world. The ids are `u16`, so the layout is meant to last: the
//! block ids from 8192 to 16384 are creations', and 16384 to 24576 their items.

mod building;
pub use building::*;
mod hitbox;
pub use hitbox::*;

use bevy::math::{IVec3, Vec3};
use std::sync::atomic::{AtomicPtr, Ordering};

pub type BlockId = u16;

/// Blocks creations make (`[blocks.marble]` in potluck.toml) take ids from
/// here up, as their creations first run in a world.
pub const FIRST_MADE: BlockId = 8192;
/// Where creations' blocks began in worlds saved `POTLUCKW5`, with room for
/// 512, before the ids were widened.
pub const FIRST_MADE_W5: BlockId = 1280;
/// How many blocks a world of `POTLUCKW5` could hold of creations'.
const MADE_BLOCKS_W5: usize = 512;
/// Where creations' blocks began in worlds saved `POTLUCKW4`, before the
/// game's own doors took the ids up to `FIRST_MADE_W5`.
pub const FIRST_MADE_W4: BlockId = 1024;
/// The game's own blocks that have no id yet: the ids creations' blocks
/// used to have, free for more of the game's, from here to `FIRST_MORE`.
pub const FIRST_RESERVED: BlockId = FIRST_MADE_W5;
/// A block's id from when ids were bytes (saves before `POTLUCKW4`):
/// creations' blocks were 128 and up then.
pub fn old_id(b: u8) -> BlockId {
    if b >= 128 { FIRST_MADE + (b - 128) as BlockId } else { b as BlockId }
}

/// A block's id as a world saved `POTLUCKW5` had it: creations' blocks
/// move from 1280 up to `FIRST_MADE`, keeping their order.
pub fn w5_id(id: BlockId) -> BlockId {
    if (FIRST_MADE_W5..FIRST_MADE_W5 + MADE_BLOCKS_W5 as BlockId).contains(&id) {
        FIRST_MADE + (id - FIRST_MADE_W5)
    } else {
        id
    }
}

/// A block's id as a world saved `POTLUCKW4` had it: creations' blocks
/// move up to `FIRST_MADE`, keeping their order (one past the room, where
/// the game's last blocks were, is air).
pub fn w4_id(id: BlockId) -> BlockId {
    if id < FIRST_MADE_W4 {
        return id;
    }
    let to = (id - FIRST_MADE_W4) as usize;
    if to < MADE_BLOCKS_W5 { w5_id(FIRST_MADE_W5 + to as BlockId) } else { AIR }
}

/// How many blocks creations can make in one world: far more than the block
/// atlas has room to draw, so ids are never what runs out. The base game's
/// own creations may take 4096 of them.
pub const MADE_BLOCKS: usize = 8192;
/// The game's last blocks take the ids from here to `GAME_BLOCKS`
/// (`building`).
pub const FIRST_MORE: BlockId = 1792;
/// One past the last of the game's own blocks, where its items begin.
pub const GAME_BLOCKS: usize = 2048;
/// One past the last block id there can be: tables by block id are this long
/// (the lamp colours' is laid out in rows of `GAME_BLOCKS`).
pub const MAX_BLOCKS: usize = FIRST_MADE as usize + MADE_BLOCKS;
/// Whether an id is one a creation's block can have.
pub fn is_made(id: BlockId) -> bool {
    (FIRST_MADE as usize..MAX_BLOCKS).contains(&(id as usize))
}

pub const AIR: BlockId = 0;
pub const GRASS: BlockId = 1;
pub const DIRT: BlockId = 2;
pub const STONE: BlockId = 3;
pub const SAND: BlockId = 4;
pub const GRAVEL: BlockId = 5;
pub const LOG: BlockId = 6;
pub const LEAVES: BlockId = 7;
pub const PLANKS: BlockId = 8;
pub const MOSSY: BlockId = 9;
pub const SNOW: BlockId = 10;
pub const WOOL_RED: BlockId = 11;
pub const WOOL_CREAM: BlockId = 12;
pub const HAY: BlockId = 13;
pub const PINE: BlockId = 14;
pub const WOOL_BLUE: BlockId = 15;
pub const WOOL_YELLOW: BlockId = 16;
pub const WATER: BlockId = 17;
pub const LANTERN: BlockId = 18;
pub const BIRCH: BlockId = 19;
pub const BIRCH_LEAVES: BlockId = 20;
pub const COBBLE: BlockId = 21;
pub const TALLGRASS: BlockId = 22;
pub const FLOWER_RED: BlockId = 23;
pub const FLOWER_BLUE: BlockId = 24;
pub const FLOWER_WHITE: BlockId = 25;
pub const FLOWER_VIOLET: BlockId = 26;
pub const GLASS: BlockId = 27;
pub const BEDROCK: BlockId = 28;
pub const FERN: BlockId = 29;
pub const BUSH: BlockId = 30;
pub const BARREL: BlockId = 31;
pub const CRATE: BlockId = 32;
pub const BOOKSHELF: BlockId = 33;
pub const CANDLE: BlockId = 34;
pub const STAKE: BlockId = 35;
pub const WHEAT: BlockId = 36;
pub const CARROTS: BlockId = 37;
pub const FARMLAND: BlockId = 38;
pub const POT: BlockId = 39;
pub const TABLE: BlockId = 40;
pub const STOOL: BlockId = 41;
pub const SANDSTONE: BlockId = 42;
pub const SANDSTONE_BRICKS: BlockId = 43;
pub const COLUMN: BlockId = 44;
pub const BRAZIER: BlockId = 45;
pub const FENCE: BlockId = 46;
pub const SLATE: BlockId = 47;
pub const ICE: BlockId = 48;
pub const CACTUS: BlockId = 49;
pub const REEDS: BlockId = 50;
pub const DRY_BUSH: BlockId = 51;
// 47 to 63 are kept for the looks; 64 and up are for the creations' work.
// 64 to 71 were tools before items had ids of their own (`items`); no
// world had them, so they're ores and what's found underground now.
pub const COAL_ORE: BlockId = 64;
pub const COPPER_ORE: BlockId = 65;
pub const IRON_ORE: BlockId = 66;
pub const GOLD_ORE: BlockId = 67;
pub const CRYSTAL_ORE: BlockId = 68;
pub const MOONSILVER_ORE: BlockId = 69;
pub const OLD_CHEST: BlockId = 70;
pub const GLOWCAP: BlockId = 71;
pub const BALLOON_BASKET: BlockId = 72;
pub const TORCH: BlockId = 73;
pub const CHEST: BlockId = 74;
pub const PINE_LOG: BlockId = 75;
pub const PINE_PLANKS: BlockId = 76;
pub const BIRCH_PLANKS: BlockId = 77;
pub const MAPLE_LOG: BlockId = 78;
pub const MAPLE_LEAVES: BlockId = 79;
pub const MAPLE_PLANKS: BlockId = 80;
pub const WILLOW_LOG: BlockId = 81;
pub const WILLOW_LEAVES: BlockId = 82;
pub const WILLOW_PLANKS: BlockId = 83;
pub const PALM_LOG: BlockId = 84;
pub const PALM_FRONDS: BlockId = 85;
pub const PALM_PLANKS: BlockId = 86;
pub const REDWOOD_LOG: BlockId = 87;
pub const REDWOOD_NEEDLES: BlockId = 88;
pub const REDWOOD_PLANKS: BlockId = 89;
pub const STONE_BRICKS: BlockId = 90;
pub const SMOOTH_STONE: BlockId = 91;
pub const GRANITE: BlockId = 92;
pub const POLISHED_GRANITE: BlockId = 93;
pub const MARBLE: BlockId = 94;
pub const MARBLE_BRICKS: BlockId = 95;
pub const BASALT: BlockId = 96;
pub const POLISHED_BASALT: BlockId = 97;
pub const RED_SAND: BlockId = 98;
pub const RED_SANDSTONE: BlockId = 99;
pub const TERRACOTTA: BlockId = 100;
pub const FLOWER_ORANGE: BlockId = 101;
pub const FLOWER_YELLOW: BlockId = 102;
pub const FLOWER_PINK: BlockId = 103;
pub const LAVENDER: BlockId = 104;
pub const HEATHER: BlockId = 105;
pub const CLOVER: BlockId = 106;
pub const BROWN_MUSHROOM: BlockId = 107;
pub const RED_MUSHROOM: BlockId = 108;
pub const MAHOGANY_LOG: BlockId = 109;
pub const MAHOGANY_LEAVES: BlockId = 110;
pub const MAHOGANY_PLANKS: BlockId = 111;
pub const CYPRESS_LOG: BlockId = 112;
pub const CYPRESS_LEAVES: BlockId = 113;
pub const CYPRESS_PLANKS: BlockId = 114;
pub const PLUM_LOG: BlockId = 115;
pub const PLUM_BLOSSOM: BlockId = 116;
pub const PLUM_PLANKS: BlockId = 117;
pub const VINES: BlockId = 118;
pub const ORCHID: BlockId = 119;
pub const HANGING_MOSS: BlockId = 120;
pub const LILY_PAD: BlockId = 121;
pub const MUD: BlockId = 122;
pub const MUD_BRICKS: BlockId = 123;
pub const FALLEN_PETALS: BlockId = 124;
pub const BLUEBELLS: BlockId = 125;
pub const KELP: BlockId = 126;
pub const SEAGRASS: BlockId = 127;
/// Coral in four colors (`CORAL_COLORS`): the reef's blocks, then the
/// branches that grow on them.
pub const CORAL: BlockId = 128;
pub const CORAL_BRANCH: BlockId = 132;
pub const SLATE_BRICKS: BlockId = 136;
pub const POLISHED_SLATE: BlockId = 137;
pub const SMOOTH_SANDSTONE: BlockId = 138;
pub const BASALT_BRICKS: BlockId = 139;
pub const SNOW_BRICKS: BlockId = 140;
pub const MOSSY_COBBLESTONE: BlockId = 141;
// the Long Dusk's own (`world::dusk`): its grounds, stones, wood, plants and
// what's worth going there for
pub const DUSK_GRASS: BlockId = 142;
pub const GLOAM_GRASS: BlockId = 143;
pub const RIME: BlockId = 144;
pub const SALT_CRUST: BlockId = 145;
pub const DUSKSTONE: BlockId = 146;
pub const GLARESTONE: BlockId = 147;
pub const SUNSTONE_ORE: BlockId = 148;
pub const STARGLASS: BlockId = 149;
pub const NIGHTGLASS: BlockId = 150;
pub const DUSKWOOD_LOG: BlockId = 151;
pub const DUSKWOOD_LEAVES: BlockId = 152;
pub const DUSKWOOD_PLANKS: BlockId = 153;
pub const EMBER_FRUIT: BlockId = 154;
pub const LAMP_LILY: BlockId = 155;
pub const SUNREED: BlockId = 156;
pub const DUSKSTONE_BRICKS: BlockId = 157;

/// The colors coral comes in, in the order of its ids.
pub const CORAL_COLORS: [(&str, &str); 4] = [("Pink", "pink"), ("Orange", "orange"), ("Purple", "purple"), ("Yellow", "yellow")];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Air,
    /// A full cube that hides the faces behind it.
    Solid,
    /// A full cube with holes (leaves, glass): drawn, but neighbours still show.
    Cutout,
    /// Two crossed quads (grass, flowers); not solid.
    Cross,
    Water,
    /// Boxes smaller than the block (barrels, tables, candles): see `Cuboid`.
    Model,
}

pub struct Block {
    pub name: &'static str,
    /// Texture names for the top, the sides and the bottom.
    pub faces: [&'static str; 3],
    pub shape: Shape,
    /// Gives light (lanterns, candles, braziers, torches).
    pub light: bool,
    /// Seconds to break by hand; 0 is instant, negative can't be broken.
    pub hardness: f32,
    /// A model's boxes.
    pub model: &'static [Cuboid],
    /// Whether bodies bump into a model (a table, but not a candle).
    pub solid: bool,
    /// Which creation made it, as a number (0 for the game's own), so boxes
    /// can join its kin (`When::Kin`).
    pub kin: u16,
    /// A block that faces the way it was put down (world 0.15): the id of
    /// its north-facing self, and which way this one faces (`QUARTERS`).
    /// `turn_of` is 0 for blocks that don't turn.
    pub turn_of: BlockId,
    pub quarter: u8,
    /// What it's carried, counted and named as when that isn't itself or
    /// its north-facing self (0): a slab at the top of its block is a slab.
    pub carried: BlockId,
}

/// The ways a block that turns can face, in quarter turns clockwise from
/// north as seen from above: its picture's top row points that way.
pub const QUARTERS: [&str; 4] = ["north", "east", "south", "west"];

/// Which way a side faces: east, west, up, down, south, north.
pub const SIDES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// One box of a block model, in sixteenths of a block, as Minecraft's are.
/// Each face shows the part of its texture it covers, so a model's side
/// texture is drawn as a picture of the model from the side.
#[derive(Clone, Copy)]
pub struct Cuboid {
    pub from: [u8; 3],
    pub to: [u8; 3],
    /// Textures for the top, the sides and the bottom; "" takes the block's.
    pub tex: [&'static str; 3],
    /// Glows (a flame, coals); the glow map says which pixels.
    pub glow: bool,
    pub when: When,
}

/// When a box of a model shows, by what's next to the block (indices into `SIDES`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    Always,
    /// Only when the block that way isn't the same: a column's base and capital.
    Alone(usize),
    /// Only when the block that way is the same: a column's shaft going on.
    Same(usize),
    /// Only when the block that way is the same or a full block: a fence's rails.
    Joins(usize),
    /// Only when the block that way was made by the same creation: a wire
    /// reaching out to what it joins (world 0.15).
    Kin(usize),
}

impl When {
    /// Whether a box shows in block `id`, given what's next to it.
    pub fn holds(self, id: BlockId, next: impl Fn(usize) -> BlockId) -> bool {
        match self {
            When::Always => true,
            When::Alone(d) => next(d) != id,
            When::Same(d) => next(d) == id,
            When::Joins(d) => {
                let n = next(d);
                n == id || is_opaque(n) || building::joins(id, n, d)
            }
            When::Kin(d) => {
                let n = next(d);
                n == id || (block(id).kin != 0 && block(n).kin == block(id).kin)
            }
        }
    }

    /// The same, for a block turned `q` quarter turns clockwise.
    pub fn turned(self, q: u8) -> When {
        let t = |d: usize| turn_side(d, q);
        match self {
            When::Always => When::Always,
            When::Alone(d) => When::Alone(t(d)),
            When::Same(d) => When::Same(t(d)),
            When::Joins(d) => When::Joins(t(d)),
            When::Kin(d) => When::Kin(t(d)),
        }
    }
}

/// A side (an index into `SIDES`) after `q` quarter turns clockwise from
/// above: north to east to south to west. Up and down stay.
pub fn turn_side(d: usize, q: u8) -> usize {
    // east, west, up, down, south, north in turn order: north 5, east 0, south 4, west 1
    const ROUND: [usize; 4] = [5, 0, 4, 1];
    match ROUND.iter().position(|&r| r == d) {
        Some(i) => ROUND[(i + q as usize) % 4],
        None => d,
    }
}

impl Cuboid {
    pub const fn new(from: [u8; 3], to: [u8; 3]) -> Self {
        Cuboid { from, to, tex: ["", "", ""], glow: false, when: When::Always }
    }

    pub const fn tex(mut self, tex: [&'static str; 3]) -> Self {
        self.tex = tex;
        self
    }

    pub const fn glow(mut self) -> Self {
        self.glow = true;
        self
    }

    pub const fn when(mut self, when: When) -> Self {
        self.when = when;
        self
    }
}

const fn b(name: &'static str, faces: [&'static str; 3], shape: Shape, hardness: f32) -> Block {
    Block { name, faces, shape, light: false, hardness, model: &[], solid: false, kin: 0, turn_of: 0, quarter: 0, carried: 0 }
}

/// A block made of boxes.
const fn m(name: &'static str, faces: [&'static str; 3], model: &'static [Cuboid], solid: bool, hardness: f32) -> Block {
    Block { name, faces, shape: Shape::Model, light: false, hardness, model, solid, kin: 0, turn_of: 0, quarter: 0, carried: 0 }
}

const fn lit(mut b: Block) -> Block {
    b.light = true;
    b
}

const fn bx(from: [u8; 3], to: [u8; 3]) -> Cuboid {
    Cuboid::new(from, to)
}

// the models' boxes
const BARREL_BOXES: &[Cuboid] = &[bx([2, 0, 1], [14, 15, 15]), bx([1, 0, 2], [15, 15, 14]), bx([2, 15, 2], [14, 16, 14])];
const CANDLE_BOXES: &[Cuboid] = &[
    bx([6, 0, 6], [10, 1, 10]).tex(["candle_dish", "candle_dish", "candle_dish"]),
    bx([7, 1, 7], [9, 7, 9]),
    bx([7, 7, 7], [9, 11, 9]).tex(["flame", "flame", "flame"]).glow(),
];
// a lily pad lies on the water (a wet block, so the water's drawn round
// it), a rounded pad a sixteenth thick; fallen petals lie in drifts
const LILY_BOXES: &[Cuboid] = &[bx([2, 14, 1], [14, 15, 15]), bx([1, 14, 3], [15, 15, 13])];
const PETAL_BOXES: &[Cuboid] = &[bx([1, 0, 2], [6, 1, 6]), bx([8, 0, 1], [12, 1, 5]), bx([3, 0, 9], [9, 1, 14]), bx([11, 0, 8], [15, 1, 13]), bx([7, 0, 6], [10, 1, 9])];
const STAKE_BOXES: &[Cuboid] = &[
    bx([4, 0, 4], [12, 12, 12]),
    bx([4, 12, 4], [12, 16, 12]).when(When::Same(2)),
    bx([5, 12, 5], [11, 14, 11]).when(When::Alone(2)),
    bx([6, 14, 6], [10, 15, 10]).when(When::Alone(2)),
    bx([7, 15, 7], [9, 16, 9]).when(When::Alone(2)),
];
const POT_BOXES: &[Cuboid] = &[bx([4, 0, 4], [12, 8, 12]), bx([3, 8, 3], [13, 10, 13])];
const TABLE_BOXES: &[Cuboid] = &[
    bx([0, 13, 0], [16, 16, 16]),
    bx([1, 0, 1], [3, 13, 3]),
    bx([13, 0, 1], [15, 13, 3]),
    bx([1, 0, 13], [3, 13, 15]),
    bx([13, 0, 13], [15, 13, 15]),
];
const STOOL_BOXES: &[Cuboid] = &[
    bx([3, 7, 3], [13, 9, 13]),
    bx([4, 0, 4], [6, 7, 6]),
    bx([10, 0, 4], [12, 7, 6]),
    bx([4, 0, 10], [6, 7, 12]),
    bx([10, 0, 10], [12, 7, 12]),
];
const COLUMN_BOXES: &[Cuboid] = &[
    bx([3, 3, 3], [13, 13, 13]),
    bx([3, 0, 3], [13, 3, 13]).tex(["", "column_shaft", ""]).when(When::Same(3)),
    bx([3, 13, 3], [13, 16, 13]).tex(["", "column_shaft", ""]).when(When::Same(2)),
    bx([1, 0, 1], [15, 3, 15]).when(When::Alone(3)),
    bx([1, 13, 1], [15, 16, 15]).when(When::Alone(2)),
];
const BRAZIER_BOXES: &[Cuboid] = &[
    bx([2, 6, 2], [14, 11, 14]),
    bx([3, 11, 3], [13, 12, 13]).tex(["coals", "coals", "coals"]).glow(),
    bx([3, 0, 3], [5, 6, 5]),
    bx([11, 0, 3], [13, 6, 5]),
    bx([3, 0, 11], [5, 6, 13]),
    bx([11, 0, 11], [13, 6, 13]),
];
const BASKET_BOXES: &[Cuboid] = &[bx([2, 0, 2], [14, 10, 14]), bx([1, 10, 1], [15, 12, 15])];
const FENCE_BOXES: &[Cuboid] = &[
    bx([6, 0, 6], [10, 16, 10]).tex(["log_top", "", "log_top"]),
    bx([10, 6, 7], [16, 9, 9]).when(When::Joins(0)),
    bx([10, 11, 7], [16, 14, 9]).when(When::Joins(0)),
    bx([0, 6, 7], [6, 9, 9]).when(When::Joins(1)),
    bx([0, 11, 7], [6, 14, 9]).when(When::Joins(1)),
    bx([7, 6, 10], [9, 9, 16]).when(When::Joins(4)),
    bx([7, 11, 10], [9, 14, 16]).when(When::Joins(4)),
    bx([7, 6, 0], [9, 9, 6]).when(When::Joins(5)),
    bx([7, 11, 0], [9, 14, 6]).when(When::Joins(5)),
];

/// A torch: a stick with a flame on top, the candle's flame.
const TORCH_BOXES: &[Cuboid] = &[bx([7, 0, 7], [9, 7, 9]).tex(["torch_top", "torch", "torch_top"]), bx([7, 7, 7], [9, 11, 9]).tex(["flame", "flame", "flame"]).glow()];
/// An old chest: a box with a lid a little wider than it.
const CHEST_BOXES: &[Cuboid] = &[bx([1, 0, 2], [15, 10, 14]), bx([0, 10, 1], [16, 14, 15])];

pub static BLOCKS: &[Block] = &[
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Grass", ["grass_top", "grass_side", "dirt"], Shape::Solid, 0.5),
    b("Dirt", ["dirt", "dirt", "dirt"], Shape::Solid, 0.45),
    b("Stone", ["stone", "stone", "stone"], Shape::Solid, 1.2),
    b("Sand", ["sand", "sand", "sand"], Shape::Solid, 0.4),
    b("Gravel", ["gravel", "gravel", "gravel"], Shape::Solid, 0.5),
    b("Oak log", ["log_top", "log_side", "log_top"], Shape::Solid, 1.0),
    b("Oak leaves", ["leaves", "leaves", "leaves"], Shape::Cutout, 0.15),
    b("Planks", ["planks", "planks", "planks"], Shape::Solid, 0.8),
    b("Mossy brick", ["mossy_brick", "mossy_brick", "mossy_brick"], Shape::Solid, 1.4),
    b("Snow", ["snow", "snow_side", "stone"], Shape::Solid, 0.4),
    b("Red wool", ["wool_red", "wool_red", "wool_red"], Shape::Solid, 0.3),
    b("Cream wool", ["wool_cream", "wool_cream", "wool_cream"], Shape::Solid, 0.3),
    b("Hay", ["hay_top", "hay_side", "hay_top"], Shape::Solid, 0.3),
    b("Pine needles", ["pine", "pine", "pine"], Shape::Cutout, 0.15),
    b("Blue wool", ["wool_blue", "wool_blue", "wool_blue"], Shape::Solid, 0.3),
    b("Yellow wool", ["wool_yellow", "wool_yellow", "wool_yellow"], Shape::Solid, 0.3),
    b("Water", ["water", "water", "water"], Shape::Water, -1.0),
    lit(b("Lantern", ["lantern", "lantern", "lantern"], Shape::Solid, 0.3)),
    b("Birch log", ["birch_log_top", "birch_side", "birch_log_top"], Shape::Solid, 1.0),
    b("Birch leaves", ["birch_leaves", "birch_leaves", "birch_leaves"], Shape::Cutout, 0.15),
    b("Cobblestone", ["cobble", "cobble", "cobble"], Shape::Solid, 1.3),
    b("Tall grass", ["tallgrass", "tallgrass", "tallgrass"], Shape::Cross, 0.0),
    b("Red flower", ["flower_red", "flower_red", "flower_red"], Shape::Cross, 0.0),
    b("Blue flower", ["flower_blue", "flower_blue", "flower_blue"], Shape::Cross, 0.0),
    b("White flower", ["flower_white", "flower_white", "flower_white"], Shape::Cross, 0.0),
    b("Violet flower", ["flower_violet", "flower_violet", "flower_violet"], Shape::Cross, 0.0),
    b("Glass", ["glass", "glass", "glass"], Shape::Cutout, 0.3),
    b("Bedrock", ["bedrock", "bedrock", "bedrock"], Shape::Solid, -1.0),
    b("Fern", ["fern", "fern", "fern"], Shape::Cross, 0.0),
    b("Bush", ["bush", "bush", "bush"], Shape::Cross, 0.1),
    m("Barrel", ["barrel_top", "barrel_side", "barrel_top"], BARREL_BOXES, true, 0.8),
    b("Crate", ["crate", "crate", "crate"], Shape::Solid, 0.6),
    b("Bookshelf", ["planks", "bookshelf", "planks"], Shape::Solid, 0.8),
    lit(m("Candle", ["candle", "candle", "candle"], CANDLE_BOXES, false, 0.0)),
    m("Stake", ["stake_top", "stake", "stake_top"], STAKE_BOXES, true, 0.9),
    b("Wheat", ["wheat", "wheat", "wheat"], Shape::Cross, 0.0),
    b("Carrots", ["carrots", "carrots", "carrots"], Shape::Cross, 0.0),
    b("Farmland", ["farmland", "dirt", "dirt"], Shape::Solid, 0.45),
    m("Clay pot", ["pot_top", "pot", "pot_top"], POT_BOXES, false, 0.3),
    m("Table", ["planks", "table", "planks"], TABLE_BOXES, true, 0.6),
    m("Stool", ["stool_top", "stool", "planks"], STOOL_BOXES, true, 0.4),
    b("Sandstone", ["sandstone_top", "sandstone", "sandstone_top"], Shape::Solid, 1.0),
    b("Sandstone bricks", ["sandstone_top", "sandstone_bricks", "sandstone_top"], Shape::Solid, 1.1),
    m("Column", ["column_top", "column", "column_top"], COLUMN_BOXES, true, 1.3),
    lit(m("Brazier", ["brazier_top", "brazier", "brazier_top"], BRAZIER_BOXES, true, 0.8)),
    m("Fence", ["planks", "fence", "planks"], FENCE_BOXES, true, 0.6),
    // 47 to 51: the lands past the island (`world::wild`)
    b("Slate", ["slate", "slate", "slate"], Shape::Solid, 1.8),
    b("Ice", ["ice", "ice", "ice"], Shape::Solid, 0.5),
    b("Cactus", ["cactus_top", "cactus_side", "cactus_top"], Shape::Solid, 0.4),
    b("Reeds", ["reeds", "reeds", "reeds"], Shape::Cross, 0.0),
    b("Dry bush", ["dry_bush", "dry_bush", "dry_bush"], Shape::Cross, 0.0),
    // 52 to 63: kept for the looks
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    b("Air", ["", "", ""], Shape::Air, 0.0),
    // 64 to 69: ores (the mining creation says what each gives, and which
    // pickaxe it needs)
    b("Coal ore", ["ore_coal", "ore_coal", "ore_coal"], Shape::Solid, 1.5),
    b("Copper ore", ["ore_copper", "ore_copper", "ore_copper"], Shape::Solid, 1.8),
    b("Iron ore", ["ore_iron", "ore_iron", "ore_iron"], Shape::Solid, 2.0),
    b("Gold ore", ["ore_gold", "ore_gold", "ore_gold"], Shape::Solid, 2.0),
    b("Crystal ore", ["ore_crystal", "ore_crystal", "ore_crystal"], Shape::Solid, 2.4),
    b("Moonsilver ore", ["ore_moonsilver", "ore_moonsilver", "ore_moonsilver"], Shape::Solid, 3.0),
    // 70: in old workings underground; the mining creation opens it
    m("Old chest", ["old_chest_top", "old_chest", "old_chest_top"], CHEST_BOXES, true, 0.8),
    // 71: a mushroom that glows on cave floors
    b("Glowcap", ["glowcap", "glowcap", "glowcap"], Shape::Cross, 0.0),
    // 72: put down, it becomes a hot air balloon (the balloon creation)
    m("Balloon basket", ["basket_top", "basket", "basket_top"], BASKET_BOXES, true, 0.5),
    // 73: a torch, made from coal and planks at a workbench
    lit(m("Torch", ["torch_top", "torch", "torch_top"], TORCH_BOXES, false, 0.0)),
    // 74: a wooden chest for storage, made of planks at a workbench; two
    // side by side are a double chest (the storage creation)
    m("Chest", ["chest_top", "chest", "chest_top"], CHEST_BOXES, true, 0.8),
    // woods: each its log, leaves and planks (pines had oak's logs before)
    b("Pine log", ["pine_log_top", "pine_log_side", "pine_log_top"], Shape::Solid, 1.0),
    b("Pine planks", ["pine_planks", "pine_planks", "pine_planks"], Shape::Solid, 0.8),
    b("Birch planks", ["birch_planks", "birch_planks", "birch_planks"], Shape::Solid, 0.8),
    b("Maple log", ["maple_log_top", "maple_log_side", "maple_log_top"], Shape::Solid, 1.0),
    b("Maple leaves", ["maple_leaves", "maple_leaves", "maple_leaves"], Shape::Cutout, 0.15),
    b("Maple planks", ["maple_planks", "maple_planks", "maple_planks"], Shape::Solid, 0.8),
    b("Willow log", ["willow_log_top", "willow_log_side", "willow_log_top"], Shape::Solid, 1.0),
    b("Willow leaves", ["willow_leaves", "willow_leaves", "willow_leaves"], Shape::Cutout, 0.15),
    b("Willow planks", ["willow_planks", "willow_planks", "willow_planks"], Shape::Solid, 0.8),
    b("Palm log", ["palm_log_top", "palm_log_side", "palm_log_top"], Shape::Solid, 1.0),
    b("Palm fronds", ["palm_fronds", "palm_fronds", "palm_fronds"], Shape::Cutout, 0.15),
    b("Palm planks", ["palm_planks", "palm_planks", "palm_planks"], Shape::Solid, 0.8),
    b("Redwood log", ["redwood_log_top", "redwood_log_side", "redwood_log_top"], Shape::Solid, 1.2),
    b("Redwood needles", ["redwood_needles", "redwood_needles", "redwood_needles"], Shape::Cutout, 0.15),
    b("Redwood planks", ["redwood_planks", "redwood_planks", "redwood_planks"], Shape::Solid, 0.8),
    // stones
    b("Stone bricks", ["stone_bricks", "stone_bricks", "stone_bricks"], Shape::Solid, 1.4),
    b("Smooth stone", ["smooth_stone", "smooth_stone", "smooth_stone"], Shape::Solid, 1.3),
    b("Granite", ["granite", "granite", "granite"], Shape::Solid, 1.4),
    b("Polished granite", ["polished_granite", "polished_granite", "polished_granite"], Shape::Solid, 1.4),
    b("Marble", ["marble", "marble", "marble"], Shape::Solid, 1.4),
    b("Marble bricks", ["marble_bricks", "marble_bricks", "marble_bricks"], Shape::Solid, 1.4),
    b("Basalt", ["basalt_top", "basalt_side", "basalt_top"], Shape::Solid, 1.5),
    b("Polished basalt", ["polished_basalt", "polished_basalt", "polished_basalt"], Shape::Solid, 1.5),
    b("Red sand", ["red_sand", "red_sand", "red_sand"], Shape::Solid, 0.4),
    b("Red sandstone", ["red_sandstone_top", "red_sandstone", "red_sandstone_top"], Shape::Solid, 0.9),
    b("Terracotta", ["terracotta", "terracotta", "terracotta"], Shape::Solid, 1.1),
    // plants: more flowers (and so more dyes), mushrooms, heather, clover
    b("Orange flower", ["flower_orange", "flower_orange", "flower_orange"], Shape::Cross, 0.0),
    b("Yellow flower", ["flower_yellow", "flower_yellow", "flower_yellow"], Shape::Cross, 0.0),
    b("Pink flower", ["flower_pink", "flower_pink", "flower_pink"], Shape::Cross, 0.0),
    b("Lavender", ["lavender", "lavender", "lavender"], Shape::Cross, 0.0),
    b("Heather", ["heather", "heather", "heather"], Shape::Cross, 0.0),
    b("Clover", ["clover", "clover", "clover"], Shape::Cross, 0.0),
    b("Brown mushroom", ["mushroom_brown", "mushroom_brown", "mushroom_brown"], Shape::Cross, 0.0),
    b("Red mushroom", ["mushroom_red", "mushroom_red", "mushroom_red"], Shape::Cross, 0.0),
    // the rainforests', swamps' and blossom groves' woods
    b("Mahogany log", ["mahogany_log_top", "mahogany_log_side", "mahogany_log_top"], Shape::Solid, 1.1),
    b("Mahogany leaves", ["mahogany_leaves", "mahogany_leaves", "mahogany_leaves"], Shape::Cutout, 0.15),
    b("Mahogany planks", ["mahogany_planks", "mahogany_planks", "mahogany_planks"], Shape::Solid, 0.8),
    b("Cypress log", ["cypress_log_top", "cypress_log_side", "cypress_log_top"], Shape::Solid, 1.0),
    b("Cypress leaves", ["cypress_leaves", "cypress_leaves", "cypress_leaves"], Shape::Cutout, 0.15),
    b("Cypress planks", ["cypress_planks", "cypress_planks", "cypress_planks"], Shape::Solid, 0.8),
    b("Plum log", ["plum_log_top", "plum_log_side", "plum_log_top"], Shape::Solid, 1.0),
    b("Plum blossom", ["plum_blossom", "plum_blossom", "plum_blossom"], Shape::Cutout, 0.15),
    b("Plum planks", ["plum_planks", "plum_planks", "plum_planks"], Shape::Solid, 0.8),
    // their plants: vines and moss hang from the trees, lily pads float
    b("Vines", ["vines", "vines", "vines"], Shape::Cross, 0.0),
    b("Orchid", ["orchid", "orchid", "orchid"], Shape::Cross, 0.0),
    b("Hanging moss", ["hanging_moss", "hanging_moss", "hanging_moss"], Shape::Cross, 0.0),
    m("Lily pad", ["lily_pad", "lily_pad", "lily_pad"], LILY_BOXES, false, 0.0),
    b("Mud", ["mud", "mud", "mud"], Shape::Solid, 0.5),
    b("Mud bricks", ["mud_bricks", "mud_bricks", "mud_bricks"], Shape::Solid, 1.1),
    m("Fallen petals", ["fallen_petals", "fallen_petals", "fallen_petals"], PETAL_BOXES, false, 0.0),
    b("Bluebells", ["bluebells", "bluebells", "bluebells"], Shape::Cross, 0.0),
    // under the sea (`wet`): kelp forests, sea grass and coral reefs
    b("Kelp", ["kelp", "kelp", "kelp"], Shape::Cross, 0.0),
    b("Sea grass", ["seagrass", "seagrass", "seagrass"], Shape::Cross, 0.0),
    b("Pink coral", ["coral_pink", "coral_pink", "coral_pink"], Shape::Solid, 0.8),
    b("Orange coral", ["coral_orange", "coral_orange", "coral_orange"], Shape::Solid, 0.8),
    b("Purple coral", ["coral_purple", "coral_purple", "coral_purple"], Shape::Solid, 0.8),
    b("Yellow coral", ["coral_yellow", "coral_yellow", "coral_yellow"], Shape::Solid, 0.8),
    b("Pink coral branch", ["coral_branch_pink", "coral_branch_pink", "coral_branch_pink"], Shape::Cross, 0.0),
    b("Orange coral branch", ["coral_branch_orange", "coral_branch_orange", "coral_branch_orange"], Shape::Cross, 0.0),
    b("Purple coral branch", ["coral_branch_purple", "coral_branch_purple", "coral_branch_purple"], Shape::Cross, 0.0),
    b("Yellow coral branch", ["coral_branch_yellow", "coral_branch_yellow", "coral_branch_yellow"], Shape::Cross, 0.0),
    // more stones to build with, each with its stairs, slabs and walls
    b("Slate bricks", ["slate_bricks", "slate_bricks", "slate_bricks"], Shape::Solid, 1.5),
    b("Polished slate", ["polished_slate", "polished_slate", "polished_slate"], Shape::Solid, 1.5),
    b("Smooth sandstone", ["smooth_sandstone", "smooth_sandstone", "smooth_sandstone"], Shape::Solid, 0.9),
    b("Basalt bricks", ["basalt_bricks", "basalt_bricks", "basalt_bricks"], Shape::Solid, 1.5),
    b("Snow bricks", ["snow_bricks", "snow_bricks", "snow_bricks"], Shape::Solid, 0.5),
    b("Mossy cobblestone", ["mossy_cobblestone", "mossy_cobblestone", "mossy_cobblestone"], Shape::Solid, 1.4),
    // the Long Dusk's (`world::dusk`): the Gold's amber grass, the
    // Gloaming's violet, the Long Night's frost, the Glare's salt, the
    // stones under them all, and what grows and glints on them
    b("Dusk grass", ["dusk_grass_top", "dusk_grass_side", "dirt"], Shape::Solid, 0.5),
    b("Gloam grass", ["gloam_grass_top", "gloam_grass_side", "dirt"], Shape::Solid, 0.5),
    b("Rime", ["rime", "rime_side", "duskstone"], Shape::Solid, 0.6),
    b("Salt crust", ["salt", "salt_side", "glarestone"], Shape::Solid, 0.4),
    b("Duskstone", ["duskstone", "duskstone", "duskstone"], Shape::Solid, 1.3),
    b("Glarestone", ["glarestone_top", "glarestone", "glarestone_top"], Shape::Solid, 1.2),
    b("Sunstone ore", ["ore_sunstone", "ore_sunstone", "ore_sunstone"], Shape::Solid, 2.6),
    b("Starglass", ["starglass", "starglass", "starglass"], Shape::Cross, 1.2),
    b("Nightglass", ["nightglass", "nightglass", "nightglass"], Shape::Solid, 2.2),
    b("Duskwood log", ["duskwood_log_top", "duskwood_log_side", "duskwood_log_top"], Shape::Solid, 1.0),
    b("Duskwood leaves", ["duskwood_leaves", "duskwood_leaves", "duskwood_leaves"], Shape::Cutout, 0.15),
    b("Duskwood planks", ["duskwood_planks", "duskwood_planks", "duskwood_planks"], Shape::Solid, 0.8),
    b("Ember pod", ["ember_fruit", "ember_fruit", "ember_fruit"], Shape::Cross, 0.0),
    b("Lamp lily", ["lamp_lily", "lamp_lily", "lamp_lily"], Shape::Cross, 0.0),
    b("Sunreed", ["sunreed", "sunreed", "sunreed"], Shape::Cross, 0.0),
    b("Duskstone bricks", ["duskstone_bricks", "duskstone_bricks", "duskstone_bricks"], Shape::Solid, 1.5),
];

/// The blocks creations made, by id less `FIRST_MADE`. Only `set_made`
/// stores here, and only blocks it leaked, which are never freed; looking
/// one up is one load, as meshing does it for every block.
static MADE: [AtomicPtr<Block>; MADE_BLOCKS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; MADE_BLOCKS];

/// A made block's id that no creation here has given a block (a guest's
/// copy of a world before the host's list comes).
static UNKNOWN: Block = Block { name: "Unknown block", faces: ["missing"; 3], shape: Shape::Solid, light: false, hardness: 1.0, model: &[], solid: false, kin: 0, turn_of: 0, quarter: 0, carried: 0 };

/// Gives a made block's id its block, or takes it away (`made` only).
pub(crate) fn set_made(id: BlockId, b: Option<&'static Block>) {
    if let Some(slot) = id.checked_sub(FIRST_MADE).and_then(|i| MADE.get(i as usize)) {
        let p = b.map(|b| b as *const Block as *mut Block).unwrap_or(std::ptr::null_mut());
        slot.store(p, Ordering::Release);
    }
}

/// The block a creation made with this id, if one did.
pub fn made(id: BlockId) -> Option<&'static Block> {
    if id < FIRST_MADE {
        return None;
    }
    let p = MADE.get((id - FIRST_MADE) as usize)?.load(Ordering::Acquire);
    // SAFETY: `set_made` only stores pointers to leaked blocks, never freed
    (!p.is_null()).then(|| unsafe { &*p })
}

pub fn block(id: BlockId) -> &'static Block {
    if let Some(b) = BLOCKS.get(id as usize) {
        return b;
    }
    if is_made(id) {
        return made(id).unwrap_or(&UNKNOWN);
    }
    id.checked_sub(FIRST_SHAPED).and_then(|i| shaped().get(i as usize)).and_then(Option::as_ref).unwrap_or(&BLOCKS[0])
}

pub fn shape(id: BlockId) -> Shape {
    block(id).shape
}

/// Bodies can't pass through it.
pub fn is_solid(id: BlockId) -> bool {
    let b = block(id);
    matches!(b.shape, Shape::Solid | Shape::Cutout) || (b.shape == Shape::Model && b.solid)
}

/// Hides the faces of the blocks next to it.
pub fn is_opaque(id: BlockId) -> bool {
    shape(id) == Shape::Solid
}

/// What putting a block down may take the place of: air, water and plants.
pub fn replaceable(id: BlockId) -> bool {
    id == AIR || is_water(id) || shape(id) == Shape::Cross
}

/// Whether a block drops when nothing is under it: sand and gravel.
pub fn falls(id: BlockId) -> bool {
    matches!(id, SAND | GRAVEL | RED_SAND)
}

/// The blocks a new player starts with in the hotbar.
pub const STARTER_HOTBAR: [BlockId; 9] =
    [GRASS, PLANKS, COBBLE, WOOL_RED, LANTERN, HAY, LOG, GLASS, MOSSY];

/// Looks a block up by its name (as creations write it), ignoring case and
/// spaces: "mossy brick", "Mossy_Brick" and "mossybrick" all match.
/// Blocks creations made are found after the game's own.
pub fn by_name(name: &str) -> Option<BlockId> {
    let key = squash(name);
    game_names()
        .get(&key)
        .copied()
        .or_else(|| (FIRST_MADE..MAX_BLOCKS as BlockId).find(|&id| made(id).is_some_and(|b| b.quarter == 0 && squashes_to(b.name, &key))))
}

/// The game's own blocks by squashed name, the first of a name winning, as
/// `by_name` once found them by looking down the lists: creations look
/// names up thousands of times a tick.
fn game_names() -> &'static std::collections::HashMap<String, BlockId> {
    static NAMES: std::sync::OnceLock<std::collections::HashMap<String, BlockId>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names = std::collections::HashMap::new();
        for (i, b) in BLOCKS.iter().enumerate() {
            names.entry(squash(b.name)).or_insert(i as BlockId);
        }
        for (i, b) in shaped().iter().enumerate() {
            if let Some(b) = b.as_ref().filter(|b| b.carried == 0 && b.quarter == 0) {
                names.entry(squash(b.name)).or_insert(FIRST_SHAPED + i as BlockId);
            }
        }
        names
    })
}

/// The block as it's carried and named: a turned block's north-facing
/// self, and any other block as it is.
pub fn base(id: BlockId) -> BlockId {
    let b = block(id);
    match (b.carried, b.turn_of) {
        (0, 0) => id,
        (0, t) => t,
        (c, _) => c,
    }
}

/// Which way a block that turns faces (an index into `QUARTERS`), or None
/// for one that doesn't.
pub fn facing(id: BlockId) -> Option<u8> {
    let b = block(id);
    (b.turn_of != 0).then_some(b.quarter)
}

/// A block that turns, facing `q` (an index into `QUARTERS`); any other
/// block as it is.
pub fn turned(id: BlockId, q: u8) -> BlockId {
    let q = q % 4;
    if let Some((wood, h)) = hinged(id) {
        return hinged_id(
            wood,
            match h {
                Hinged::Door { top, open, .. } => Hinged::Door { top, open, q },
                Hinged::Trapdoor { high, open, .. } => Hinged::Trapdoor { high, open, q },
            },
        );
    }
    if let Some((color, head, _)) = bed(id) {
        return bed_id(color, head, q);
    }
    let base = base(id);
    if block(base).turn_of == 0 {
        return id;
    }
    if let Some((family, Form::Stairs(_))) = form(base) {
        return family_id(family, q % 4);
    }
    // the game's last blocks lie four to a turn, facing each way in order
    if (FIRST_MORE..GAME_BLOCKS as BlockId).contains(&base) {
        return id - block(id).quarter as BlockId + q as BlockId;
    }
    (FIRST_MADE..MAX_BLOCKS as BlockId).find(|&v| made(v).is_some_and(|b| b.turn_of == base && b.quarter == q % 4)).unwrap_or(base)
}

/// The way a player looking along `(x, z)` faces, as a quarter (an index
/// into `QUARTERS`): what they put down faces away from them.
pub fn quarter_looking(x: f32, z: f32) -> u8 {
    if z.abs() >= x.abs() {
        if z < 0.0 { 0 } else { 2 }
    } else if x > 0.0 {
        1
    } else {
        3
    }
}

/// A name as `by_name` compares it: letters and digits, lowercase.
pub fn squash(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Whether `name` squashes to `key` (itself squashed), without making a
/// string: creations look names up thousands of times a tick.
pub fn squashes_to(name: &str, key: &str) -> bool {
    let mut k = key.chars();
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).all(|c| k.next() == Some(c)) && k.next().is_none()
}

/// What using a block does, said as a hint ("Open" a chest), for the blocks
/// the base game's creations answer. Right click uses these too.
pub fn use_verb(name: &str) -> Option<&'static str> {
    match name {
        "Chest" | "Crate" | "Barrel" | "Dispenser" | "Chute" | "Gnome crate" => Some("Open"),
        "Table" | "Workbench" => Some("Craft"),
        "Furnace" => Some("Cook"),
        "Anvil" => Some("Smith"),
        "Sign" => Some("Write"),
        "Flower pot" => Some("Plant"),
        "Item frame" | "Shelf" => Some("Put"),
        _ if name.ends_with(" door") || name.ends_with(" trapdoor") || name.ends_with(" gate") => Some("Open"),
        _ if name.ends_with(" bed") => Some("Sleep"),
        _ => None,
    }
}

/// Shaped blocks' ids start here: each block in `SHAPED` has `FAMILY` ids,
/// what `FORMS` says, so one family's ids never move when another's added.
pub const FIRST_SHAPED: BlockId = 256;
pub const FAMILY: BlockId = 8;

/// What a shaped block is: stairs facing a way (an index into `QUARTERS`,
/// the way a player walks up them), a slab in the bottom or top half of its
/// block, or a wall.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Stairs(u8),
    Slab,
    TopSlab,
    Wall,
}

/// Each family's ids in order; the last is spare.
const FORMS: [Option<Form>; FAMILY as usize] =
    [Some(Form::Stairs(0)), Some(Form::Stairs(1)), Some(Form::Stairs(2)), Some(Form::Stairs(3)), Some(Form::Slab), Some(Form::TopSlab), Some(Form::Wall), None];

/// The blocks that come as stairs and slabs (and walls, for stone), with the
/// word their shapes are named by. Add new ones at the end only: a block's
/// place here is its shapes' ids.
pub const SHAPED: &[(BlockId, &str, bool)] = &[
    (STONE, "Stone", true),
    (COBBLE, "Cobblestone", true),
    (PLANKS, "Oak", false),
    (MOSSY, "Mossy brick", true),
    (SANDSTONE, "Sandstone", true),
    (SANDSTONE_BRICKS, "Sandstone brick", true),
    (SLATE, "Slate", true),
    (STONE_BRICKS, "Stone brick", true),
    (SMOOTH_STONE, "Smooth stone", true),
    (GRANITE, "Granite", true),
    (POLISHED_GRANITE, "Polished granite", true),
    (MARBLE, "Marble", true),
    (MARBLE_BRICKS, "Marble brick", true),
    (BASALT, "Basalt", true),
    (POLISHED_BASALT, "Polished basalt", true),
    (RED_SANDSTONE, "Red sandstone", true),
    (BIRCH_PLANKS, "Birch", false),
    (PINE_PLANKS, "Pine", false),
    (MAPLE_PLANKS, "Maple", false),
    (WILLOW_PLANKS, "Willow", false),
    (PALM_PLANKS, "Palm", false),
    (REDWOOD_PLANKS, "Redwood", false),
    // thatch and tiles, for roofs
    (HAY, "Hay", false),
    (TERRACOTTA, "Terracotta", false),
    // the newer woods, mud and stones
    (MAHOGANY_PLANKS, "Mahogany", false),
    (CYPRESS_PLANKS, "Cypress", false),
    (PLUM_PLANKS, "Plum", false),
    (MUD_BRICKS, "Mud brick", true),
    (SLATE_BRICKS, "Slate brick", true),
    (POLISHED_SLATE, "Polished slate", true),
    (SMOOTH_SANDSTONE, "Smooth sandstone", true),
    (BASALT_BRICKS, "Basalt brick", true),
    (SNOW_BRICKS, "Snow brick", true),
    (MOSSY_COBBLESTONE, "Mossy cobblestone", true),
    // the Long Dusk's
    (DUSKSTONE, "Duskstone", true),
    (DUSKSTONE_BRICKS, "Duskstone brick", true),
    (DUSKWOOD_PLANKS, "Duskwood", false),
];

/// The id of a family's `k`th form.
pub fn family_id(family: usize, k: u8) -> BlockId {
    FIRST_SHAPED + family as BlockId * FAMILY + k as BlockId
}

/// Which family a shaped block is of, and what it is.
pub fn form(id: BlockId) -> Option<(usize, Form)> {
    if !(FIRST_SHAPED..FIRST_MORE).contains(&id) {
        return None;
    }
    let i = (id - FIRST_SHAPED) as usize;
    let family = i / FAMILY as usize;
    if family >= SHAPED.len() {
        return None;
    }
    FORMS[i % FAMILY as usize].map(|f| (family, f))
}

/// The shaped form of a block, if it comes in that shape.
pub fn shaped_as(base: BlockId, f: Form) -> Option<BlockId> {
    let family = SHAPED.iter().position(|s| s.0 == base)?;
    let k = FORMS.iter().position(|x| *x == Some(f))? as u8;
    let id = family_id(family, k);
    (block(id).shape != Shape::Air).then_some(id)
}

/// What a shaped block was cut from (the slab's full block).
pub fn cut_from(id: BlockId) -> Option<BlockId> {
    form(id).map(|(family, _)| SHAPED[family].0)
}

const STAIRS_BOXES: &[Cuboid] = &[bx([0, 0, 0], [16, 8, 16]), bx([0, 8, 0], [16, 16, 8])];
const SLAB_BOXES: &[Cuboid] = &[bx([0, 0, 0], [16, 8, 16])];
const TOP_SLAB_BOXES: &[Cuboid] = &[bx([0, 8, 0], [16, 16, 16])];
const WALL_BOXES: &[Cuboid] = &[
    bx([4, 0, 4], [12, 16, 12]),
    bx([12, 0, 5], [16, 14, 11]).when(When::Joins(0)),
    bx([0, 0, 5], [4, 14, 11]).when(When::Joins(1)),
    bx([5, 0, 12], [11, 14, 16]).when(When::Joins(4)),
    bx([5, 0, 0], [11, 14, 4]).when(When::Joins(5)),
];

/// A box turned `q` quarters clockwise about the middle of its block, as
/// seen from above (north goes to east).
pub fn turn_box(c: Cuboid, q: u8) -> Cuboid {
    let (mut a, mut b) = (c.from, c.to);
    for _ in 0..q % 4 {
        let (ax, az, bx, bz) = (a[0], a[2], b[0], b[2]);
        a[0] = 16 - bz;
        b[0] = 16 - az;
        a[2] = ax;
        b[2] = bx;
    }
    Cuboid { from: a, to: b, when: c.when.turned(q), ..c }
}

/// Plaster, rugs, the wools the game didn't begin with and stained glass
/// take ids from here, one of each of `COLORS`: plaster, then rugs, then
/// wool (with gaps for the first four wools, which keep their own ids in
/// `BLOCKS`), then stained glass.
pub const FIRST_COLORED: BlockId = 576;
const COLORED: BlockId = 4 * COLORS.len() as BlockId;

// a rug is a sixteenth thick, and nothing to bump into
const RUG_BOXES: &[Cuboid] = &[bx([0, 0, 0], [16, 1, 16])];

/// The colors of the wools in `BLOCKS` (white is cream wool).
const FIRST_WOOLS: [&str; 4] = ["white", "red", "blue", "yellow"];

/// Every color's plaster, rug and wool, as `FIRST_COLORED` numbers them.
fn colored_set() -> Vec<Option<Block>> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut v = Vec::with_capacity(COLORED as usize);
    for (stem, key) in COLORS {
        let tile = leak(format!("plaster_{key}"));
        v.push(Some(b(leak(format!("{stem} plaster")), [tile; 3], Shape::Solid, 1.0)));
    }
    for (stem, key) in COLORS {
        let wool = wool_tile(key);
        v.push(Some(m(leak(format!("{stem} rug")), [wool; 3], RUG_BOXES, false, 0.1)));
    }
    for (stem, key) in COLORS {
        v.push((!FIRST_WOOLS.contains(&key)).then(|| b(leak(format!("{stem} wool")), [wool_tile(key); 3], Shape::Solid, 0.3)));
    }
    for (stem, key) in COLORS {
        let tile = leak(format!("glass_{key}"));
        v.push(Some(b(leak(format!("{stem} stained glass")), [tile; 3], Shape::Cutout, 0.3)));
    }
    v
}

/// Whether a block is stained glass, drawn see-through in its color
/// (`mesh::TINTED`).
pub fn is_stained(id: BlockId) -> bool {
    (FIRST_COLORED + 3 * COLORS.len() as BlockId..FIRST_COLORED + COLORED).contains(&id)
}

/// Glazed tiles take ids from here, one of each of `COLORS`, then the
/// colored candles.
pub const FIRST_GLAZED: BlockId = 864;
const GLAZED: BlockId = 2 * COLORS.len() as BlockId;

/// Every color's glazed tile and candle, as `FIRST_GLAZED` numbers them.
fn glazed_set() -> Vec<Option<Block>> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut v = Vec::with_capacity(GLAZED as usize);
    for (stem, key) in COLORS {
        let tile = leak(format!("glazed_{key}"));
        v.push(Some(b(leak(format!("{stem} glazed tile")), [tile; 3], Shape::Solid, 1.1)));
    }
    for (stem, key) in COLORS {
        let tile = leak(format!("candle_{key}"));
        v.push(Some(lit(m(leak(format!("{stem} candle")), [tile; 3], CANDLE_BOXES, false, 0.0))));
    }
    v
}

/// Whether a block is a candle, plain or colored: they all burn alike.
pub fn is_candle(id: BlockId) -> bool {
    id == CANDLE || (FIRST_GLAZED + COLORS.len() as BlockId..FIRST_GLAZED + GLAZED).contains(&id)
}

/// Doors and trapdoors take ids from here, `HINGED` for each of the first
/// `DOOR_ROOM` woods in `DOORS`, and the woods after them from
/// `MORE_DOORS`; beds from `FIRST_BED`, `BED_SET` for each of `COLORS`.
/// Glazed tiles and colored candles (`FIRST_GLAZED`) fill the room between
/// the first doors and the beds.
pub const FIRST_DOOR: BlockId = 640;
pub const HINGED: BlockId = 32;
pub const DOOR_ROOM: usize = 7;
pub const FIRST_BED: BlockId = 896;
pub const BED_SET: BlockId = 8;
/// The doors and trapdoors of the woods after the first `DOOR_ROOM`, up to
/// `FIRST_RESERVED`: room for eight more woods.
pub const MORE_DOORS: BlockId = 1024;

/// The woods doors and trapdoors come in: the word they're named by, and
/// their pictures' stem (`door_oak`, `door_oak_top`, `trapdoor_oak`). Add
/// at the end only.
pub const DOORS: &[(&str, &str)] = &[
    ("Oak", "oak"),
    ("Birch", "birch"),
    ("Pine", "pine"),
    ("Maple", "maple"),
    ("Willow", "willow"),
    ("Palm", "palm"),
    ("Redwood", "redwood"),
    // from here at `MORE_DOORS`
    ("Mahogany", "mahogany"),
    ("Cypress", "cypress"),
    ("Plum", "plum"),
    ("Duskwood", "duskwood"),
];

/// The sixteen colors wool, dye and beds come in: how they're named, and
/// the key of their pictures (`wool_light_gray`). Never reorder.
pub const COLORS: [(&str, &str); 16] = [
    ("White", "white"),
    ("Light gray", "light_gray"),
    ("Gray", "gray"),
    ("Black", "black"),
    ("Brown", "brown"),
    ("Red", "red"),
    ("Orange", "orange"),
    ("Yellow", "yellow"),
    ("Lime", "lime"),
    ("Green", "green"),
    ("Cyan", "cyan"),
    ("Light blue", "light_blue"),
    ("Blue", "blue"),
    ("Purple", "purple"),
    ("Magenta", "magenta"),
    ("Pink", "pink"),
];

/// The wool picture of a color (white wool is the cream the game began with).
pub fn wool_tile(key: &str) -> &'static str {
    if key == "white" {
        return "wool_cream";
    }
    Box::leak(format!("wool_{key}").into_boxed_str())
}

/// What a door or trapdoor is: which half of a door (or which half of its
/// block a shut trapdoor lies in), whether it's open, and which way it
/// faces (an index into `QUARTERS`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hinged {
    Door { top: bool, open: bool, q: u8 },
    Trapdoor { high: bool, open: bool, q: u8 },
}

impl Hinged {
    pub fn open(self) -> bool {
        match self {
            Hinged::Door { open, .. } | Hinged::Trapdoor { open, .. } => open,
        }
    }

    fn index(self) -> BlockId {
        let bit = |b: bool| b as BlockId;
        match self {
            Hinged::Door { top, open, q } => bit(top) * 8 + bit(open) * 4 + q as BlockId % 4,
            Hinged::Trapdoor { high, open, q } => 16 + bit(high) * 8 + bit(open) * 4 + q as BlockId % 4,
        }
    }
}

/// The first id of a wood's doors and trapdoors.
fn first_hinged(wood: usize) -> BlockId {
    if wood < DOOR_ROOM {
        FIRST_DOOR + wood as BlockId * HINGED
    } else {
        MORE_DOORS + (wood - DOOR_ROOM) as BlockId * HINGED
    }
}

/// The id of one of a wood's doors or trapdoors.
pub fn hinged_id(wood: usize, h: Hinged) -> BlockId {
    first_hinged(wood) + h.index()
}

/// Which wood a door or trapdoor is of, and what it is.
pub fn hinged(id: BlockId) -> Option<(usize, Hinged)> {
    let first = DOORS.len().min(DOOR_ROOM) as BlockId * HINGED;
    let more = DOORS.len().saturating_sub(DOOR_ROOM) as BlockId * HINGED;
    let (wood, k) = if (FIRST_DOOR..FIRST_DOOR + first).contains(&id) {
        (((id - FIRST_DOOR) / HINGED) as usize, (id - FIRST_DOOR) % HINGED)
    } else if (MORE_DOORS..MORE_DOORS + more).contains(&id) {
        (DOOR_ROOM + ((id - MORE_DOORS) / HINGED) as usize, (id - MORE_DOORS) % HINGED)
    } else {
        return None;
    };
    let (open, q) = ((k / 4) % 2 == 1, (k % 4) as u8);
    Some((wood, if k < 16 { Hinged::Door { top: k >= 8, open, q } } else { Hinged::Trapdoor { high: k >= 24, open, q } }))
}

/// A door, trapdoor or gate opened or shut, keeping everything else about
/// it; None for anything else.
pub fn opened(id: BlockId, open: bool) -> Option<BlockId> {
    if let Some((wood, _, q)) = gate(id) {
        return Some(gate_id(wood, open, q));
    }
    let (wood, h) = hinged(id)?;
    Some(hinged_id(
        wood,
        match h {
            Hinged::Door { top, q, .. } => Hinged::Door { top, open, q },
            Hinged::Trapdoor { high, q, .. } => Hinged::Trapdoor { high, open, q },
        },
    ))
}

/// A trapdoor moved up into the top of its block, keeping everything else
/// about it; anything else as it is.
pub fn trapdoor_high(id: BlockId) -> BlockId {
    match hinged(id) {
        Some((wood, Hinged::Trapdoor { open, q, .. })) => hinged_id(wood, Hinged::Trapdoor { high: true, open, q }),
        _ => id,
    }
}

/// The id of a bed's foot or head, of a color (an index into `COLORS`),
/// facing `q`: the way from its foot to its head.
pub fn bed_id(color: usize, head: bool, q: u8) -> BlockId {
    FIRST_BED + color as BlockId * BED_SET + head as BlockId * 4 + q as BlockId % 4
}

/// A bed's color, whether this is its head, and which way it faces.
pub fn bed(id: BlockId) -> Option<(usize, bool, u8)> {
    if !(FIRST_BED..FIRST_BED + COLORS.len() as BlockId * BED_SET).contains(&id) {
        return None;
    }
    let i = id - FIRST_BED;
    let k = i % BED_SET;
    Some(((i / BED_SET) as usize, k >= 4, (k % 4) as u8))
}

/// One step the way a quarter faces, across the ground: north is -z.
pub fn step_of(q: u8) -> [i32; 3] {
    [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]][q as usize % 4]
}

/// The other half of something two blocks big (a door's upper or lower
/// half, a bed's head or foot): which way it is from this one, and what it
/// is when the two agree.
pub fn partner(id: BlockId) -> Option<([i32; 3], BlockId)> {
    if let Some((wood, Hinged::Door { top, open, q })) = hinged(id) {
        return Some(([0, if top { -1 } else { 1 }, 0], hinged_id(wood, Hinged::Door { top: !top, open, q })));
    }
    let (color, head, q) = bed(id)?;
    let s = step_of(q);
    let off = if head { [-s[0], 0, -s[2]] } else { s };
    Some((off, bed_id(color, !head, q)))
}

// a door's leaf is three sixteenths thick: shut across the north side of
// its block, open against the west, hinged where they meet
const DOOR_SHUT: &[Cuboid] = &[bx([0, 0, 0], [16, 16, 3])];
const DOOR_OPEN: &[Cuboid] = &[bx([0, 0, 0], [3, 16, 16])];
const TRAP_LOW: &[Cuboid] = &[bx([0, 0, 0], [16, 3, 16])];
const TRAP_HIGH: &[Cuboid] = &[bx([0, 13, 0], [16, 16, 16])];
const TRAP_OPEN: &[Cuboid] = &[bx([0, 0, 0], [16, 16, 3])];

fn turned_boxes(boxes: &'static [Cuboid], q: u8) -> &'static [Cuboid] {
    if q % 4 == 0 {
        return boxes;
    }
    Box::leak(boxes.iter().map(|c| turn_box(*c, q)).collect::<Vec<_>>().into_boxed_slice())
}

/// A wood's doors and trapdoors, as `hinged` numbers them.
fn hinged_set(wood: usize) -> Vec<Option<Block>> {
    let (stem, key) = DOORS[wood];
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let (door, trap) = (leak(format!("{stem} door")), leak(format!("{stem} trapdoor")));
    let (low, high, hatch) = (leak(format!("door_{key}")), leak(format!("door_{key}_top")), leak(format!("trapdoor_{key}")));
    let base_door = hinged_id(wood, Hinged::Door { top: false, open: false, q: 0 });
    let base_trap = hinged_id(wood, Hinged::Trapdoor { high: false, open: false, q: 0 });
    (0..HINGED)
        .map(|k| {
            let (_, h) = hinged(first_hinged(wood) + k).expect("a hinged id");
            let (name, tile, boxes, base) = match h {
                Hinged::Door { top, open, .. } => (door, if top { high } else { low }, if open { DOOR_OPEN } else { DOOR_SHUT }, base_door),
                Hinged::Trapdoor { high: up, open, .. } => (trap, hatch, if open { TRAP_OPEN } else if up { TRAP_HIGH } else { TRAP_LOW }, base_trap),
            };
            let q = match h {
                Hinged::Door { q, .. } | Hinged::Trapdoor { q, .. } => q,
            };
            let id = hinged_id(wood, h);
            // what's carried is the shut door's lower half (or the low trapdoor), facing north
            let plain = matches!(h, Hinged::Door { top: false, open: false, .. } | Hinged::Trapdoor { high: false, open: false, .. });
            Some(Block {
                name,
                faces: [tile, tile, tile],
                shape: Shape::Model,
                light: false,
                hardness: 1.2,
                model: turned_boxes(boxes, q),
                solid: !h.open(),
                kin: 0,
                turn_of: base,
                quarter: q,
                carried: if plain || id == base { 0 } else { base },
            })
        })
        .collect()
}

/// A color's beds: foot and head, each facing four ways.
fn bed_set(color: usize) -> Vec<Option<Block>> {
    let (stem, key) = COLORS[color];
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let name = leak(format!("{stem} bed"));
    let wool = wool_tile(key);
    let cover = [wool, wool, "planks"];
    let frame = ["planks", "planks", "planks"];
    let pillow = ["wool_cream", "wool_cream", "wool_cream"];
    let foot: &'static [Cuboid] = Box::leak(vec![bx([0, 3, 0], [16, 9, 16]).tex(cover), bx([0, 0, 13], [3, 3, 16]).tex(frame), bx([13, 0, 13], [16, 3, 16]).tex(frame)].into_boxed_slice());
    let head: &'static [Cuboid] = Box::leak(
        vec![bx([0, 3, 2], [16, 9, 16]).tex(cover), bx([0, 0, 0], [16, 13, 2]).tex(frame), bx([2, 9, 3], [14, 11, 8]).tex(pillow)].into_boxed_slice(),
    );
    let base = bed_id(color, false, 0);
    (0..BED_SET)
        .map(|k| {
            let (head_end, q) = (k >= 4, (k % 4) as u8);
            Some(Block {
                name,
                faces: [wool, wool, "planks"],
                shape: Shape::Model,
                light: false,
                hardness: 0.4,
                model: turned_boxes(if head_end { head } else { foot }, q),
                solid: true,
                kin: 0,
                turn_of: base,
                quarter: q,
                carried: if head_end { base } else { 0 },
            })
        })
        .collect()
}

/// Every block the game makes rather than lists, by id less `FIRST_SHAPED`
/// (None for spare ids, shapes a family doesn't have and creations'
/// room): the shaped families, then the colors, then the doors and
/// trapdoors, then glazed tiles and candles, then the beds, the doors of
/// the later woods and the game's last blocks, made once.
fn shaped() -> &'static [Option<Block>] {
    static ALL: std::sync::OnceLock<Vec<Option<Block>>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let mut v = Vec::with_capacity(SHAPED.len() * FAMILY as usize);
        for (family, &(base, stem, wall)) in SHAPED.iter().enumerate() {
            let full = &BLOCKS[base as usize];
            for (k, f) in FORMS.iter().enumerate() {
                let id = family_id(family, k as u8);
                let made = |name: String, model: &'static [Cuboid]| Block { name: leak(name), faces: full.faces, shape: Shape::Model, light: false, hardness: full.hardness, model, solid: true, kin: 0, turn_of: 0, quarter: 0, carried: 0 };
                v.push(match f {
                    Some(Form::Stairs(q)) => {
                        let model: &'static [Cuboid] = if *q == 0 { STAIRS_BOXES } else { Box::leak(STAIRS_BOXES.iter().map(|c| turn_box(*c, *q)).collect::<Vec<_>>().into_boxed_slice()) };
                        Some(Block { turn_of: family_id(family, 0), quarter: *q, ..made(format!("{stem} stairs"), model) })
                    }
                    Some(Form::Slab) => Some(made(format!("{stem} slab"), SLAB_BOXES)),
                    Some(Form::TopSlab) => Some(Block { carried: id - 1, ..made(format!("{stem} slab"), TOP_SLAB_BOXES) }),
                    Some(Form::Wall) if wall => Some(made(format!("{stem} wall"), WALL_BOXES)),
                    _ => None,
                });
            }
        }
        v.resize_with((FIRST_COLORED - FIRST_SHAPED) as usize, || None);
        v.extend(colored_set());
        v.resize_with((FIRST_DOOR - FIRST_SHAPED) as usize, || None);
        for wood in 0..DOORS.len().min(DOOR_ROOM) {
            v.extend(hinged_set(wood));
        }
        v.resize_with((FIRST_GLAZED - FIRST_SHAPED) as usize, || None);
        v.extend(glazed_set());
        v.resize_with((FIRST_BED - FIRST_SHAPED) as usize, || None);
        for color in 0..COLORS.len() {
            v.extend(bed_set(color));
        }
        v.resize_with((MORE_DOORS - FIRST_SHAPED) as usize, || None);
        for wood in DOOR_ROOM..DOORS.len() {
            v.extend(hinged_set(wood));
        }
        // creations' blocks lie between
        v.resize_with((FIRST_MORE - FIRST_SHAPED) as usize, || None);
        v.extend(building::more_set());
        v
    })
}

// the shaped families stay clear of the colors, the colors of the doors,
// the doors of the glazed tiles, those of the beds, the beds of the doors
// after them and those of creations' blocks, whose room ends where items
// begin
const _: () = assert!(FIRST_SHAPED as usize + SHAPED.len() * FAMILY as usize <= FIRST_COLORED as usize);
const _: () = assert!(FIRST_COLORED as usize + COLORED as usize <= FIRST_DOOR as usize);
const _: () = assert!(FIRST_DOOR as usize + DOOR_ROOM * HINGED as usize <= FIRST_GLAZED as usize);
const _: () = assert!(FIRST_GLAZED as usize + GLAZED as usize <= FIRST_BED as usize);
const _: () = assert!(FIRST_BED as usize + COLORS.len() * BED_SET as usize <= MORE_DOORS as usize);
const _: () = assert!(MORE_DOORS as usize + DOORS.len().saturating_sub(DOOR_ROOM) * HINGED as usize <= FIRST_RESERVED as usize);
const _: () = assert!(FIRST_MORE as usize + MORE <= GAME_BLOCKS);
const _: () = assert!(GAME_BLOCKS == 2048 && MAX_BLOCKS == 16384 && FIRST_MADE as usize >= 8192);

/// Every block id the game itself has (not creations'): the hand-written
/// ones, then the shaped ones.
pub fn game_ids() -> impl Iterator<Item = BlockId> {
    (0..BLOCKS.len() as BlockId).chain(shaped().iter().enumerate().filter(|(_, b)| b.is_some()).map(|(i, _)| FIRST_SHAPED + i as BlockId))
}

/// Whether a block is a tree's trunk, of any wood.
pub fn is_log(id: BlockId) -> bool {
    matches!(id, LOG | BIRCH | PINE_LOG | MAPLE_LOG | WILLOW_LOG | PALM_LOG | REDWOOD_LOG | MAHOGANY_LOG | CYPRESS_LOG | PLUM_LOG | DUSKWOOD_LOG)
}

/// Whether a block is a tree's crown (leaves, needles, fronds): drawn with
/// the seasons, let through to the sky and kept out of the ray tracer whole.
pub fn is_leaves(id: BlockId) -> bool {
    matches!(id, LEAVES | BIRCH_LEAVES | PINE | MAPLE_LEAVES | WILLOW_LEAVES | PALM_FRONDS | REDWOOD_NEEDLES | MAHOGANY_LEAVES | CYPRESS_LEAVES | PLUM_BLOSSOM | DUSKWOOD_LEAVES)
}

/// Whether a block lives under water (kelp, sea grass, coral's branches)
/// or on it (lily pads): the water's still there round it, so it's drawn,
/// swum in and seen through as water is, and taking it away leaves water.
pub fn wet(id: BlockId) -> bool {
    matches!(id, KELP | SEAGRASS | LILY_PAD) || (CORAL_BRANCH..CORAL_BRANCH + CORAL_COLORS.len() as BlockId).contains(&id)
}

/// Water, or a block in it (`wet`).
pub fn is_water(id: BlockId) -> bool {
    id == WATER || wet(id)
}

/// What a body bumps into in a block: nothing, the whole block, or its
/// boxes (stairs and slabs, which are walked on).
pub enum Collide {
    None,
    Full,
    /// Its model's boxes (`collide_boxes`).
    Boxes,
}

/// Whether a block can be sat on: a stool, a chair or a bench, whatever
/// made it.
pub fn is_seat(id: BlockId) -> bool {
    let n = block(id).name.to_lowercase();
    ["stool", "chair", "bench"].iter().any(|w| n.contains(w))
}

/// Where a body's feet are when it sits on the seat block at `at`: over the
/// middle, low enough that its eyes are where a seated person's are.
pub fn seat_spot(at: IVec3) -> Vec3 {
    at.as_vec3() + Vec3::new(0.5, -0.3, 0.5)
}

pub fn collide(id: BlockId) -> Collide {
    // a door or trapdoor, open or shut, is its leaf; a bed is its boxes
    if hinged(id).is_some() || bed(id).is_some() {
        return Collide::Boxes;
    }
    if !is_solid(id) {
        return Collide::None;
    }
    match form(id) {
        Some((_, Form::Stairs(_) | Form::Slab | Form::TopSlab)) => Collide::Boxes,
        // a table, a fence or a pane stops bodies by what's there
        _ if block(id).shape == Shape::Model && !block(id).model.is_empty() => Collide::Boxes,
        _ => Collide::Full,
    }
}
