//! What players carry: every block, and items, things that are only carried
//! and held (tools, swords and hoes, what ores give, ingots, charcoal and
//! flint, and cooked food; armour later).
//!
//! A `Thing` is either. Ids under `FIRST_ITEM` are blocks, by their block
//! id, and so are creations' (`blocks::FIRST_MADE` up, `is_made`); ids from
//! `FIRST_ITEM` to `LAST_ITEM` are the game's own items, listed in `ITEMS`.
//! Like block ids, item ids are saved and sent, so never renumber one; add
//! new items at the end. Ids from `FIRST_MADE_ITEM` up are items creations
//! made (`made::items`, world 0.25), given in each world as their creations
//! start. Players and creations go by names, which `by_name` looks up among
//! blocks first and items after.
//!
//! Pockets are 36 slots (`Slots`): the hotbar's nine, then the backpack's
//! 27. `Slots::give` fills what's there first, hotbar before backpack, and
//! `take` empties the backpack first, so what's in hand lasts.

use std::sync::atomic::{AtomicPtr, Ordering};

use serde::{Deserialize, Serialize};

use crate::blocks::{self, BlockId};

pub type Thing = u16;

/// Items' ids start here, after every block's (they were 256 up when block
/// ids were bytes; nothing keeps an item's id, only its name).
pub const FIRST_ITEM: Thing = blocks::GAME_BLOCKS as Thing;
/// The game's items have the ids from `FIRST_ITEM` to here (6144 of them),
/// where creations' blocks begin (`blocks::FIRST_MADE`).
pub const LAST_ITEM: Thing = blocks::FIRST_MADE;
/// Items creations made (`[items.name]`, world 0.25) take ids from here,
/// after creations' blocks (`blocks::MAX_BLOCKS`): they were 3072 up before
/// worlds saved `POTLUCKW6`, but nothing keeps an item's id, only its name.
pub const FIRST_MADE_ITEM: Thing = blocks::MAX_BLOCKS as Thing;
/// How many items creations can make in one world. The base game's own
/// creations may take 4096 of them.
pub const MADE_ITEMS: usize = 8192;

pub const WOODEN_PICKAXE: Thing = FIRST_ITEM + 0;
pub const STONE_PICKAXE: Thing = FIRST_ITEM + 1;
pub const WOODEN_AXE: Thing = FIRST_ITEM + 2;
pub const STONE_AXE: Thing = FIRST_ITEM + 3;
pub const WOODEN_SHOVEL: Thing = FIRST_ITEM + 4;
pub const STONE_SHOVEL: Thing = FIRST_ITEM + 5;
pub const WOODEN_SWORD: Thing = FIRST_ITEM + 6;
pub const STONE_SWORD: Thing = FIRST_ITEM + 7;
pub const COAL: Thing = FIRST_ITEM + 8;
pub const RAW_COPPER: Thing = FIRST_ITEM + 9;
pub const RAW_IRON: Thing = FIRST_ITEM + 10;
pub const RAW_GOLD: Thing = FIRST_ITEM + 11;
pub const CRYSTAL: Thing = FIRST_ITEM + 12;
pub const RAW_MOONSILVER: Thing = FIRST_ITEM + 13;
pub const CHARCOAL: Thing = FIRST_ITEM + 14;
pub const FLINT: Thing = FIRST_ITEM + 15;
pub const COPPER_INGOT: Thing = FIRST_ITEM + 16;
pub const IRON_INGOT: Thing = FIRST_ITEM + 17;
pub const GOLD_INGOT: Thing = FIRST_ITEM + 18;
pub const MOONSILVER_INGOT: Thing = FIRST_ITEM + 19;
pub const FLINT_AND_STEEL: Thing = FIRST_ITEM + 20;
pub const BREAD: Thing = FIRST_ITEM + 21;
pub const ROASTED_CARROTS: Thing = FIRST_ITEM + 22;
/// The first of the metal tools (copper, iron and moonsilver pickaxes,
/// axes, shovels, swords and hoes, 279 to 293).
pub const COPPER_PICKAXE: Thing = FIRST_ITEM + 23;
pub const IRON_PICKAXE: Thing = FIRST_ITEM + 24;
pub const MOONSILVER_HOE: Thing = FIRST_ITEM + 37;
/// The tools for the land and water (294 to 300), and fish (301, 302).
pub const SHEARS: Thing = FIRST_ITEM + 38;
pub const COOKED_FISH: Thing = FIRST_ITEM + 46;
/// Armor (303 to 318: a cap or helmet, a coat, leggings and boots in wool,
/// copper, iron and moonsilver) and the shield (319).
pub const WOOL_CAP: Thing = FIRST_ITEM + 47;
pub const SHIELD: Thing = FIRST_ITEM + 63;
/// What's shot and thrown: a bow, arrows, a sling and a spear (320 to 323).
pub const BOW: Thing = FIRST_ITEM + 64;
pub const SPEAR: Thing = FIRST_ITEM + 67;
/// Food, and what farm animals give (world 0.20): seeds to the fried egg.
pub const SEEDS: Thing = FIRST_ITEM + 68;
pub const FRIED_EGG: Thing = FIRST_ITEM + 81;
/// What hostile creatures leave (world 0.21), and meat cooked: silk to
/// gloom dust.
pub const SILK: Thing = FIRST_ITEM + 82;
pub const GLOOM_DUST: Thing = FIRST_ITEM + 89;
/// Leather armor (346 to 349: a cap, a coat, leggings and boots).
pub const LEATHER_CAP: Thing = FIRST_ITEM + 90;
pub const LEATHER_BOOTS: Thing = FIRST_ITEM + 93;

/// How many of a block go in one slot.
pub const BLOCK_STACK: u32 = 99;
/// Slots in the hotbar, the first of the pockets.
pub const HOTBAR: usize = 9;
/// Every slot: the hotbar's and the backpack's.
pub const POCKETS: usize = 36;

/// Something only carried and held, never put down.
pub struct Item {
    pub name: &'static str,
    /// Its picture's tile in the block atlas, which is its icon.
    pub icon: &'static str,
    /// How many go in one slot.
    pub stack: u32,
}

const fn tool(name: &'static str, icon: &'static str) -> Item {
    Item { name, icon, stack: 1 }
}

/// Something that stacks as blocks do.
const fn stuff(name: &'static str, icon: &'static str) -> Item {
    Item { name, icon, stack: BLOCK_STACK }
}

/// The game's own items, from `FIRST_ITEM` on (the tools and gloomlings
/// creations say what these do).
pub static ITEMS: &[Item] = &[
    tool("Wooden pickaxe", "pickaxe_wood"),
    tool("Stone pickaxe", "pickaxe_stone"),
    tool("Wooden axe", "axe_wood"),
    tool("Stone axe", "axe_stone"),
    tool("Wooden shovel", "shovel_wood"),
    tool("Stone shovel", "shovel_stone"),
    tool("Wooden sword", "sword_wood"),
    tool("Stone sword", "sword_stone"),
    // what ores give (the mining creation says which)
    stuff("Coal", "coal"),
    stuff("Raw copper", "raw_copper"),
    stuff("Raw iron", "raw_iron"),
    stuff("Raw gold", "raw_gold"),
    stuff("Crystal", "crystal"),
    stuff("Raw moonsilver", "raw_moonsilver"),
    // what furnaces make (the furnace creation), and the fire creation's
    // flint and steel
    stuff("Charcoal", "charcoal"),
    stuff("Flint", "flint"),
    stuff("Copper ingot", "copper_ingot"),
    stuff("Iron ingot", "iron_ingot"),
    stuff("Gold ingot", "gold_ingot"),
    stuff("Moonsilver ingot", "moonsilver_ingot"),
    tool("Flint and steel", "flint_and_steel"),
    stuff("Bread", "bread"),
    stuff("Roasted carrots", "roasted_carrots"),
    // metal tools: the workbench makes copper ones and the tools
    // creation's anvil iron and moonsilver; hoes till for the farming
    // creation
    tool("Copper pickaxe", "pickaxe_copper"),
    tool("Iron pickaxe", "pickaxe_iron"),
    tool("Moonsilver pickaxe", "pickaxe_moonsilver"),
    tool("Copper axe", "axe_copper"),
    tool("Iron axe", "axe_iron"),
    tool("Moonsilver axe", "axe_moonsilver"),
    tool("Copper shovel", "shovel_copper"),
    tool("Iron shovel", "shovel_iron"),
    tool("Moonsilver shovel", "shovel_moonsilver"),
    tool("Copper sword", "sword_copper"),
    tool("Iron sword", "sword_iron"),
    tool("Moonsilver sword", "sword_moonsilver"),
    tool("Copper hoe", "hoe_copper"),
    tool("Iron hoe", "hoe_iron"),
    tool("Moonsilver hoe", "hoe_moonsilver"),
    // shears and the hammer (the tools creation), a bucket and a fishing
    // rod (the water creation), a watering can and a sickle (farming), and
    // what the rod catches, cooked in a furnace or on a campfire
    tool("Shears", "shears"),
    tool("Bucket", "bucket"),
    tool("Water bucket", "bucket_water"),
    tool("Fishing rod", "fishing_rod"),
    tool("Watering can", "watering_can"),
    tool("Sickle", "sickle"),
    tool("Hammer", "hammer"),
    stuff("Raw fish", "fish_raw"),
    stuff("Cooked fish", "fish_cooked"),
    // armor, put on by using it on nothing (the armor creation)
    tool("Wool cap", "armor_wool_head"),
    tool("Wool coat", "armor_wool_body"),
    tool("Wool leggings", "armor_wool_legs"),
    tool("Wool boots", "armor_wool_feet"),
    tool("Copper helmet", "armor_copper_head"),
    tool("Copper coat", "armor_copper_body"),
    tool("Copper leggings", "armor_copper_legs"),
    tool("Copper boots", "armor_copper_feet"),
    tool("Iron helmet", "armor_iron_head"),
    tool("Iron coat", "armor_iron_body"),
    tool("Iron leggings", "armor_iron_legs"),
    tool("Iron boots", "armor_iron_feet"),
    tool("Moonsilver helmet", "armor_moonsilver_head"),
    tool("Moonsilver coat", "armor_moonsilver_body"),
    tool("Moonsilver leggings", "armor_moonsilver_legs"),
    tool("Moonsilver boots", "armor_moonsilver_feet"),
    tool("Shield", "shield"),
    tool("Bow", "bow"),
    stuff("Arrow", "arrow"),
    tool("Sling", "sling"),
    tool("Spear", "spear"),
    // seeds from tall grass, wild berries and apples (farming), what the
    // furnace's cooking pot makes, and what hens, goats and bees give
    stuff("Seeds", "seeds"),
    stuff("Berries", "berries"),
    stuff("Apple", "apple"),
    stuff("Baked potato", "baked_potato"),
    stuff("Pumpkin pie", "pumpkin_pie"),
    stuff("Berry pie", "berry_pie"),
    stuff("Bean stew", "bean_stew"),
    stuff("Fish stew", "fish_stew"),
    stuff("Porridge", "porridge"),
    stuff("Honey", "honey"),
    stuff("Honey cake", "honey_cake"),
    stuff("Feather", "feather"),
    tool("Milk bucket", "bucket_milk"),
    stuff("Fried egg", "fried_egg"),
    stuff("Silk", "silk"),
    stuff("Leather", "leather"),
    stuff("Bristles", "bristles"),
    stuff("Raw meat", "raw_meat"),
    stuff("Cooked meat", "cooked_meat"),
    stuff("Ember", "ember"),
    stuff("Sentinel core", "sentinel_core"),
    stuff("Gloom dust", "gloom_dust"),
    tool("Leather cap", "armor_leather_head"),
    tool("Leather coat", "armor_leather_body"),
    tool("Leather leggings", "armor_leather_legs"),
    tool("Leather boots", "armor_leather_feet"),
    // dyes, in `blocks::COLORS`' order
    stuff("White dye", "dye_white"),
    stuff("Light gray dye", "dye_light_gray"),
    stuff("Gray dye", "dye_gray"),
    stuff("Black dye", "dye_black"),
    stuff("Brown dye", "dye_brown"),
    stuff("Red dye", "dye_red"),
    stuff("Orange dye", "dye_orange"),
    stuff("Yellow dye", "dye_yellow"),
    stuff("Lime dye", "dye_lime"),
    stuff("Green dye", "dye_green"),
    stuff("Cyan dye", "dye_cyan"),
    stuff("Light blue dye", "dye_light_blue"),
    stuff("Blue dye", "dye_blue"),
    stuff("Purple dye", "dye_purple"),
    stuff("Magenta dye", "dye_magenta"),
    stuff("Pink dye", "dye_pink"),
    // a player's own tag, to put on a wall (the host checks it is theirs)
    tool("Tag", "banner_red"),
    // the first hoes: tilling takes one in hand
    tool("Wooden hoe", "hoe_wood"),
    tool("Stone hoe", "hoe_stone"),
    // handles for tools (workbench), and what ripe wheat gives: grain,
    // ground into flour for bread
    stuff("Stick", "stick"),
    stuff("Grain", "grain"),
    stuff("Flour", "flour"),
];

/// A block as a thing to carry.
pub const fn of_block(b: BlockId) -> Thing {
    b as Thing
}

/// The block a thing puts down, if it's a block (and not air).
pub fn block(t: Thing) -> Option<BlockId> {
    (t > 0 && (t < FIRST_ITEM || blocks::is_made(t as BlockId))).then_some(t as BlockId)
}

/// The items creations made, by id less `FIRST_MADE_ITEM`. Only
/// `set_made_item` stores here, and only items it leaked, which are never
/// freed.
static MADE: [AtomicPtr<Item>; MADE_ITEMS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; MADE_ITEMS];

/// Gives a made item's id its item, or takes it away (`made::items` only).
pub(crate) fn set_made_item(t: Thing, i: Option<&'static Item>) {
    if let Some(slot) = t.checked_sub(FIRST_MADE_ITEM).and_then(|k| MADE.get(k as usize)) {
        slot.store(i.map(|i| i as *const Item as *mut Item).unwrap_or(std::ptr::null_mut()), Ordering::Release);
    }
}

/// The item a creation made with this id, if one did.
pub fn made_item(t: Thing) -> Option<&'static Item> {
    let p = MADE.get(t.checked_sub(FIRST_MADE_ITEM)? as usize)?.load(Ordering::Acquire);
    // SAFETY: `set_made_item` only stores pointers to leaked items, never freed
    (!p.is_null()).then(|| unsafe { &*p })
}

/// The item a thing is, if it's one of the game's items or one a creation
/// made.
pub fn item(t: Thing) -> Option<&'static Item> {
    if t >= FIRST_MADE_ITEM {
        return made_item(t);
    }
    if t >= LAST_ITEM {
        return None;
    }
    t.checked_sub(FIRST_ITEM).and_then(|i| ITEMS.get(i as usize))
}

/// Something to hold that's never put down.
pub fn is_item(t: Thing) -> bool {
    (FIRST_ITEM..LAST_ITEM).contains(&t) || (FIRST_MADE_ITEM as usize..FIRST_MADE_ITEM as usize + MADE_ITEMS).contains(&(t as usize))
}

/// Whether this is a seed: an item (named "...seeds") put into the ground
/// with Place, which creations hear as `item_placed`.
pub fn is_seed(t: Thing) -> bool {
    is_item(t) && name(t).to_ascii_lowercase().ends_with("seeds")
}

pub fn name(t: Thing) -> &'static str {
    match (block(t), item(t)) {
        (Some(b), _) => blocks::block(b).name,
        (_, Some(i)) => i.name,
        _ if t == 0 => "Nothing",
        _ => "Unknown thing",
    }
}

/// The atlas tile that's its icon: a block's side, an item's picture.
pub fn icon(t: Thing) -> &'static str {
    match (block(t), item(t)) {
        (Some(b), _) => blocks::block(b).faces[1],
        (_, Some(i)) => i.icon,
        _ => "missing",
    }
}

/// How many go in one slot.
pub fn stack(t: Thing) -> u32 {
    item(t).map(|i| i.stack).unwrap_or(BLOCK_STACK)
}

/// Looks a thing up by name, as `blocks::by_name` does: blocks first
/// (the game's, then creations'), then items (the game's, then creations').
pub fn by_name(name: &str) -> Option<Thing> {
    blocks::by_name(name).filter(|&b| b != blocks::AIR).map(of_block).or_else(|| {
        let key = blocks::squash(name);
        static NAMES: std::sync::OnceLock<std::collections::HashMap<String, Thing>> = std::sync::OnceLock::new();
        let names = NAMES.get_or_init(|| {
            let mut names = std::collections::HashMap::new();
            for (i, it) in ITEMS.iter().enumerate() {
                names.entry(blocks::squash(it.name)).or_insert(FIRST_ITEM + i as Thing);
            }
            names
        });
        names
            .get(&key)
            .copied()
            .or_else(|| (FIRST_MADE_ITEM..FIRST_MADE_ITEM + MADE_ITEMS as Thing).find(|&t| made_item(t).is_some_and(|i| blocks::squashes_to(i.name, &key))))
    })
}

/// A thing a player can carry: not air, water or what can't be broken.
pub fn carriable(t: Thing) -> bool {
    match block(t) {
        Some(b) => b != blocks::WATER && blocks::block(b).hardness >= 0.0,
        None => item(t).is_some(),
    }
}

/// One slot of a player's pockets. In survival a slot with a count of 0 is
/// empty, whatever thing it last held; in creative the hotbar's things are
/// what the player chose, and counts don't matter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Slot {
    pub thing: Thing,
    pub count: u32,
}

impl Slot {
    pub fn empty(&self) -> bool {
        self.count == 0
    }
}

/// A player's pockets: the hotbar's nine slots, then the backpack's 27.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots(pub [Slot; POCKETS]);

impl Default for Slots {
    fn default() -> Self {
        Slots([Slot::default(); POCKETS])
    }
}

impl Slots {
    /// The hotbar's things, as a new player's creative hotbar has them: an
    /// iron pickaxe in the first slot (so the hand starts on it), then the
    /// blocks, as many as fit.
    pub fn starting(hotbar: [BlockId; HOTBAR]) -> Self {
        let mut s = Slots::default();
        s.0[0].thing = IRON_PICKAXE;
        for (slot, b) in s.0[1..HOTBAR].iter_mut().zip(hotbar) {
            slot.thing = of_block(b);
        }
        s
    }

    /// How many of a thing could go in.
    pub fn room_for(&self, t: Thing) -> u32 {
        let most = stack(t);
        self.0.iter().map(|s| if s.empty() { most } else if s.thing == t { most.saturating_sub(s.count) } else { 0 }).sum()
    }

    /// Puts up to `n` in, topping up slots with the same thing first, then
    /// empty ones, the hotbar before the backpack; returns how many went in.
    pub fn give(&mut self, t: Thing, n: u32) -> u32 {
        let most = stack(t);
        let mut left = n;
        for s in self.0.iter_mut().filter(|s| !s.empty() && s.thing == t) {
            let k = left.min(most.saturating_sub(s.count));
            s.count += k;
            left -= k;
        }
        for s in self.0.iter_mut().filter(|s| s.empty()) {
            if left == 0 {
                break;
            }
            let k = left.min(most);
            *s = Slot { thing: t, count: k };
            left -= k;
        }
        n - left
    }

    /// How many of a thing are in.
    pub fn count(&self, t: Thing) -> u32 {
        self.0.iter().filter(|s| s.thing == t).map(|s| s.count).sum()
    }

    /// Takes `n` of a thing if there are that many, the backpack's last
    /// slots first, so the hotbar keeps what's in hand.
    pub fn take(&mut self, t: Thing, n: u32) -> bool {
        if self.count(t) < n {
            return false;
        }
        let mut left = n;
        for s in self.0.iter_mut().rev().filter(|s| s.thing == t) {
            let k = left.min(s.count);
            s.count -= k;
            left -= k;
        }
        true
    }

    /// What's in, by thing, in order of thing.
    pub fn carried(&self) -> Vec<(Thing, u32)> {
        let mut out: std::collections::BTreeMap<Thing, u32> = Default::default();
        for s in self.0.iter().filter(|s| !s.empty()) {
            *out.entry(s.thing).or_default() += s.count;
        }
        out.into_iter().collect()
    }

    /// The slots with something in: (slot, thing, how many).
    pub fn filled(&self) -> Vec<(u8, Thing, u32)> {
        self.0.iter().enumerate().filter(|(_, s)| !s.empty()).map(|(i, s)| (i as u8, s.thing, s.count)).collect()
    }

    /// Pockets as `filled` lists them.
    pub fn from_filled(list: &[(u8, Thing, u32)]) -> Self {
        let mut s = Slots::default();
        for &(i, t, n) in list {
            if let Some(slot) = s.0.get_mut(i as usize) {
                *slot = Slot { thing: t, count: n.min(stack(t)) };
            }
        }
        s
    }

    /// When a hotbar slot runs out, the backpack's next lot of the same
    /// thing moves into it.
    pub fn refill(&mut self, slot: usize) {
        if slot >= HOTBAR || !self.0[slot].empty() {
            return;
        }
        let t = self.0[slot].thing;
        if let Some(from) = (HOTBAR..POCKETS).find(|&i| !self.0[i].empty() && self.0[i].thing == t) {
            self.0[slot] = self.0[from];
            self.0[from].count = 0;
        }
    }

    /// Moves what's in one slot to another (all of it, or half): into an
    /// empty slot, onto the same thing as far as it stacks, or, moving all
    /// of it, swapped with something else. Returns whether anything moved.
    pub fn shift(&mut self, from: usize, to: usize, half: bool) -> bool {
        if from == to || from >= POCKETS || to >= POCKETS || self.0[from].empty() {
            return false;
        }
        let (a, b) = (self.0[from], self.0[to]);
        let n = if half { a.count.div_ceil(2) } else { a.count };
        if b.empty() {
            self.0[to] = Slot { thing: a.thing, count: n };
            self.0[from].count -= n;
        } else if b.thing == a.thing {
            let k = n.min(stack(a.thing).saturating_sub(b.count));
            if k == 0 {
                return false;
            }
            self.0[to].count += k;
            self.0[from].count -= k;
        } else if !half {
            self.0.swap(from, to);
        } else {
            return false;
        }
        true
    }

    /// Puts the backpack in order: like things together in as few slots as
    /// they fit, blocks before items, by name. The hotbar stays as it is.
    pub fn tidy(&mut self) {
        let mut all: Vec<(Thing, u32)> = vec![];
        for s in self.0[HOTBAR..].iter().filter(|s| !s.empty()) {
            match all.iter_mut().find(|(t, _)| *t == s.thing) {
                Some(e) => e.1 += s.count,
                None => all.push((s.thing, s.count)),
            }
        }
        all.sort_by_key(|(t, _)| (is_item(*t), name(*t)));
        let mut i = HOTBAR;
        for s in &mut self.0[HOTBAR..] {
            s.count = 0;
        }
        for (t, mut n) in all {
            while n > 0 && i < POCKETS {
                let k = n.min(stack(t));
                self.0[i] = Slot { thing: t, count: k };
                n -= k;
                i += 1;
            }
        }
    }
}

/// What a thing in hand does to blocks (`world.digging`): how much faster
/// it breaks each kind, in the order of `sound::DIG_KINDS`, and its level,
/// how hard a block it reaches among the kinds it digs faster.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Digging {
    pub speeds: [f32; 5],
    pub level: u8,
}

impl Default for Digging {
    fn default() -> Self {
        Digging { speeds: [1.0; 5], level: 0 }
    }
}

/// What breaking a block gives in survival (`world.drops`): `least` to
/// `most` of `gives` (nothing when it's 0), once a thing in hand of at
/// least `level` breaks it. A block with no rule gives itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drop {
    pub gives: Thing,
    pub least: u32,
    pub most: u32,
    pub level: u8,
}

/// The highest level a tool or a block's need can have.
pub const MAX_LEVEL: u8 = 9;

/// What every game knows about breaking blocks: what each thing in hand
/// digs (by thing) and what each block gives (by block).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub digging: std::collections::HashMap<Thing, Digging>,
    pub drops: std::collections::HashMap<BlockId, Drop>,
}

/// How many times longer than a block's hardness (its seconds by hand,
/// before `HAND`) breaking it takes in survival, so a tool's speed is
/// something to work for.
pub const DIG_SCALE: f32 = 2.5;

/// How fast a bare hand (or a tool that doesn't suit the block) digs each
/// kind of block (`DIG_KINDS`: soft, hard, wood, plant, glass): stone and
/// logs are slow going without a pickaxe or an axe.
pub const HAND: [f32; 5] = [1.0, 0.3, 0.8, 1.0, 1.0];

impl Rules {
    /// How much faster than a hand on soft ground `held` breaks a block
    /// (a tool that doesn't dig that kind of block faster digs it as a hand).
    pub fn speed(&self, held: Thing, b: BlockId) -> f32 {
        let Some(k) = crate::sound::material(b).dig() else { return 1.0 };
        match self.digging.get(&held).map(|d| d.speeds[k]) {
            Some(s) if s > 1.0 => s,
            _ => HAND[k],
        }
    }

    /// How hard a block `held` reaches: its level, if it digs that kind of
    /// block faster than a hand, or 0.
    pub fn level(&self, held: Thing, b: BlockId) -> u8 {
        let Some(k) = crate::sound::material(b).dig() else { return 0 };
        self.digging.get(&held).filter(|d| d.speeds[k] > 1.0).map(|d| d.level).unwrap_or(0)
    }

    /// What the block's own kind is best dug with, and the level that takes
    /// (for the line over the crosshair): "Best tool: pickaxe, level 2".
    pub fn best_tool_line(&self, b: BlockId) -> Option<String> {
        let kind = crate::sound::material(b).dig()?;
        let tool = match crate::sound::DIG_KINDS[kind] {
            "hard" => "pickaxe",
            "wood" => "axe",
            "soft" => "shovel",
            "plant" => "shears or hoe",
            _ => return None,
        };
        let need = self.needs(b);
        Some(if need > 1 { format!("Best tool: {tool}, level {need} or better") } else { format!("Best tool: {tool}") })
    }

    /// The level a block needs before it breaks.
    pub fn needs(&self, b: BlockId) -> u8 {
        self.drops.get(&crate::blocks::base(b)).map(|d| d.level).unwrap_or(0)
    }

    pub fn can_break(&self, held: Thing, b: BlockId) -> bool {
        self.level(held, b) >= self.needs(b)
    }

    /// The thing of the lowest level that breaks a block (by thing, among
    /// equals), to tell a player what it needs; None when nothing does.
    pub fn tool_for(&self, b: BlockId) -> Option<Thing> {
        let need = self.needs(b);
        let mut tools: Vec<(u8, Thing)> = self.digging.keys().map(|&t| (self.level(t, b), t)).filter(|(l, _)| *l >= need).collect();
        tools.sort();
        tools.first().map(|(_, t)| *t)
    }

    /// What breaking a block gives: its rule's thing, as many as `roll`
    /// (0 to 1) picks between least and most, or the block itself; None
    /// for nothing.
    pub fn gives(&self, b: BlockId, roll: f32) -> Option<(Thing, u32)> {
        // a block that turns is carried facing north
        let b = crate::blocks::base(b);
        match self.drops.get(&b) {
            None => Some((of_block(b), 1)),
            Some(d) if d.gives == 0 => None,
            Some(d) => {
                let span = d.most.saturating_sub(d.least) + 1;
                let n = d.least + ((roll.clamp(0.0, 0.999) * span as f32) as u32).min(span - 1);
                (n > 0).then_some((d.gives, n))
            }
        }
    }
}
