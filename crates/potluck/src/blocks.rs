//! The base game's blocks: what each looks like and how it behaves.
//!
//! Block ids are two bytes, stored in chunks and sent over the network, so
//! never renumber one; add new blocks at the end. The hand-written blocks
//! are `BLOCKS` (ids under 256); `shaped` makes the stairs, slabs and walls
//! of the blocks in `SHAPED` from `FIRST_SHAPED` up, eight ids each. Ids
//! from `FIRST_MADE` up are blocks creations made (`made`), given out by
//! each world.

use std::sync::atomic::{AtomicPtr, Ordering};

pub type BlockId = u16;

/// Blocks creations make (`[blocks.marble]` in potluck.toml) take ids from
/// here up, as their creations first run in a world.
pub const FIRST_MADE: BlockId = 1024;
/// A block's id from when ids were bytes (saves before `POTLUCKW4`):
/// creations' blocks were 128 and up then.
pub fn old_id(b: u8) -> BlockId {
    if b >= 128 { FIRST_MADE + (b - 128) as BlockId } else { b as BlockId }
}

/// How many blocks creations can make in one world.
pub const MADE_BLOCKS: usize = 1024;
/// One past the last block id there can be: tables by block id are this long.
pub const MAX_BLOCKS: usize = FIRST_MADE as usize + MADE_BLOCKS;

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
                n == id || is_opaque(n)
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
const BARREL_BOXES: &[Cuboid] = &[bx([2, 0, 1], [14, 16, 15]), bx([1, 0, 2], [15, 16, 14])];
const CANDLE_BOXES: &[Cuboid] = &[
    bx([6, 0, 6], [10, 1, 10]).tex(["candle_dish", "candle_dish", "candle_dish"]),
    bx([7, 1, 7], [9, 7, 9]),
    bx([7, 7, 7], [9, 11, 9]).tex(["flame", "flame", "flame"]).glow(),
];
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
    m("Stool", ["planks", "stool", "planks"], STOOL_BOXES, true, 0.4),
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
    if id >= FIRST_MADE {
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

/// The blocks a new player starts with in the hotbar.
pub const STARTER_HOTBAR: [BlockId; 9] =
    [GRASS, PLANKS, COBBLE, WOOL_RED, LANTERN, HAY, LOG, GLASS, MOSSY];

/// Looks a block up by its name (as creations write it), ignoring case and
/// spaces: "mossy brick", "Mossy_Brick" and "mossybrick" all match.
/// Blocks creations made are found after the game's own.
pub fn by_name(name: &str) -> Option<BlockId> {
    let key = squash(name);
    BLOCKS
        .iter()
        .position(|b| squashes_to(b.name, &key))
        .map(|i| i as BlockId)
        .or_else(|| shaped().iter().position(|b| b.as_ref().is_some_and(|b| b.carried == 0 && b.quarter == 0 && squashes_to(b.name, &key))).map(|i| FIRST_SHAPED + i as BlockId))
        .or_else(|| (FIRST_MADE..MAX_BLOCKS as BlockId).find(|&id| made(id).is_some_and(|b| b.quarter == 0 && squashes_to(b.name, &key))))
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
    let base = base(id);
    if block(base).turn_of == 0 {
        return id;
    }
    if let Some((family, Form::Stairs(_))) = form(base) {
        return family_id(family, q % 4);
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
];

/// The id of a family's `k`th form.
pub fn family_id(family: usize, k: u8) -> BlockId {
    FIRST_SHAPED + family as BlockId * FAMILY + k as BlockId
}

/// Which family a shaped block is of, and what it is.
pub fn form(id: BlockId) -> Option<(usize, Form)> {
    if !(FIRST_SHAPED..FIRST_MADE).contains(&id) {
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

/// Every shaped block, by id less `FIRST_SHAPED` (None for spare ids and
/// shapes a family doesn't have), made once.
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
        v
    })
}

/// Every block id the game itself has (not creations'): the hand-written
/// ones, then the shaped ones.
pub fn game_ids() -> impl Iterator<Item = BlockId> {
    (0..BLOCKS.len() as BlockId).chain(shaped().iter().enumerate().filter(|(_, b)| b.is_some()).map(|(i, _)| FIRST_SHAPED + i as BlockId))
}

/// Whether a block is a tree's trunk, of any wood.
pub fn is_log(id: BlockId) -> bool {
    matches!(id, LOG | BIRCH | PINE_LOG | MAPLE_LOG | WILLOW_LOG | PALM_LOG | REDWOOD_LOG)
}

/// Whether a block is a tree's crown (leaves, needles, fronds): drawn with
/// the seasons, let through to the sky and kept out of the ray tracer whole.
pub fn is_leaves(id: BlockId) -> bool {
    matches!(id, LEAVES | BIRCH_LEAVES | PINE | MAPLE_LEAVES | WILLOW_LEAVES | PALM_FRONDS | REDWOOD_NEEDLES)
}

/// What a body bumps into in a block: nothing, the whole block, or its
/// boxes (stairs and slabs, which are walked on).
pub enum Collide {
    None,
    Full,
    Boxes(&'static [Cuboid]),
}

pub fn collide(id: BlockId) -> Collide {
    if !is_solid(id) {
        return Collide::None;
    }
    match form(id) {
        Some((_, Form::Stairs(_) | Form::Slab | Form::TopSlab)) => Collide::Boxes(block(id).model),
        _ => Collide::Full,
    }
}
