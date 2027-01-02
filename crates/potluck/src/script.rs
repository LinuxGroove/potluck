//! Running creations: one Luau sandbox per creation, the API modules they
//! require, and the calls into them (each tick, and when players use things).
//!
//! The API is versioned by module, never by the game (`MODULES`), and
//! docs/api.md is the promise that goes with it.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use crate::time::Instant;

use bevy::prelude::*;
use mlua::{Function, Lua, Table, Value, Vector, VmState};

use crate::blocks;
use crate::items::{self, Slots, Thing};
use crate::creations::{ActionDef, Creation};
use crate::creatures::{Body, Herd, Part};
use crate::noise::Rng;
use crate::world::{self, Voxels};

/// The modules and their versions this game provides: (name, major, minor).
pub const MODULES: &[(&str, u32, u32)] = &[("world", 0, 56), ("tweak", 0, 1), ("game", 0, 3), ("store", 0, 1), ("input", 0, 1), ("ui", 0, 8), ("sound", 0, 3), ("net", 0, 2), ("test", 0, 19), ("sky", 0, 2), ("power", 0, 1), ("portals", 0, 3), ("holo", 0, 2), ("arena", 0, 3), ("hud", 0, 1), ("stage", 0, 1), ("saves", 0, 2), ("shop", 0, 1), ("command", 0, 1)];

/// The most times one click of the grid's result makes it (a stack).
pub const MAX_GRID_TIMES: u32 = 64;

const MEMORY_LIMIT: usize = 32 << 20;
const TICK_BUDGET: Duration = Duration::from_millis(15);
/// All creations' share of a tick together: past it, the creations still to
/// run this tick hear their events and timers but their creatures' `tick`
/// waits for the next (with the time they missed), and the next tick starts
/// with the first of those, so a busy world slows its creatures, not itself.
const ALL_TICK_BUDGET: Duration = Duration::from_millis(25);
const LOAD_BUDGET: Duration = Duration::from_millis(300);
/// How many slices of wall time a slice may stretch to while the machine is
/// busy elsewhere, if the code itself ran for less than its slice.
const BUSY_STRETCH: u32 = 8;

/// A slice of time for a creation's code to run in. The clock on the wall
/// says when it's up; past that, a slice that ran over only because the
/// machine gave the core to something else (other threads, other programs,
/// a busy server) isn't held against the creation, so long as the code itself
/// ran for less than its slice and the wall says less than `BUSY_STRETCH`
/// slices. Where a thread's own time can't be read, the wall alone decides.
#[derive(Clone, Copy)]
pub(crate) struct Slice {
    start: Instant,
    ran: Option<Duration>,
    length: Duration,
}

impl Slice {
    pub(crate) fn new(length: Duration) -> Slice {
        Slice { start: Instant::now(), ran: thread_time(), length }
    }

    /// Gives back time the game spent on the creation's behalf (making land
    /// for it), so that isn't counted as the creation's own.
    pub(crate) fn grant(&mut self, spent: Duration) {
        self.start += spent;
        if let Some(r) = &mut self.ran {
            *r += spent;
        }
    }

    /// Whether the slice is used up. Cheap until the wall says it's up.
    pub(crate) fn over(&self) -> bool {
        let wall = self.start.elapsed();
        if wall <= self.length {
            return false;
        }
        if wall > self.length * BUSY_STRETCH {
            return true;
        }
        match (self.ran, thread_time()) {
            (Some(a), Some(b)) => b.saturating_sub(a) > self.length,
            _ => true,
        }
    }
}

/// The time this thread has run on a core.
fn thread_time() -> Option<Duration> {
    #[cfg(unix)]
    {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: clock_gettime only writes the timespec it's given
        if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) } == 0 {
            return Some(Duration::new(t.tv_sec as u64, t.tv_nsec as u32));
        }
    }
    None
}
/// Timers one creation may have waiting at once.
pub const MAX_TIMERS: usize = 64;
/// Handlers one creation may give `world.on`.
pub const MAX_HANDLERS: usize = 32;
/// What `sky.on("strike")` is kept as among a creation's handlers.
const SKY_STRIKE: &str = "sky:strike";
/// What `world.on` can listen for.
pub const EVENTS: &[&str] = &["player_joined", "player_left", "block_placed", "block_broken", "block_used", "item_placed", "item_used", "player_fell", "player_hit", "command", "recipe_fetch", "recipe_craft"];

/// A world's rules (`world.rule`, world 0.28): what a server, or the host's
/// own kept world, allows. What each means is up to the creations that
/// read them, except that players' shots hit other players only with `pvp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WorldRules {
    /// Fire spreads to what burns beside it (the Fire creation).
    pub fire_spreads: bool,
    /// Creatures change the world: embers that start fires (Ember Imps).
    pub mob_griefing: bool,
    /// Players can hurt each other: by hand and with weapons (Sparring),
    /// and with what they shoot (Ranged).
    pub pvp: bool,
    /// Collaborative mode: guests may bring their own creations into the
    /// world, which then run for everyone, and tweak the ones running. Off
    /// unless the host turns it on; the host and ops always may. Not one of `world.rule`'s: it's the game's, not creations'.
    pub guests_bring: bool,
    /// Players keep what they carry when they fall, on any danger (world
    /// 0.43). Off, the danger decides, as it always has (Lost packs).
    pub keep_inventory: bool,
}

impl Default for WorldRules {
    fn default() -> Self {
        Self { fire_spreads: true, mob_griefing: true, pvp: false, guests_bring: false, keep_inventory: false }
    }
}

impl WorldRules {
    /// Every rule's name, as `world.rule` takes them.
    pub const NAMES: [&'static str; 4] = ["fire_spreads", "mob_griefing", "pvp", "keep_inventory"];

    pub fn get(&self, name: &str) -> Option<bool> {
        match name {
            "fire_spreads" => Some(self.fire_spreads),
            "mob_griefing" => Some(self.mob_griefing),
            "pvp" => Some(self.pvp),
            "keep_inventory" => Some(self.keep_inventory),
            _ => None,
        }
    }

    /// Turns one rule round, by name.
    pub fn flip(&mut self, name: &str) {
        match name {
            "fire_spreads" => self.fire_spreads = !self.fire_spreads,
            "mob_griefing" => self.mob_griefing = !self.mob_griefing,
            "pvp" => self.pvp = !self.pvp,
            "guests_bring" => self.guests_bring = !self.guests_bring,
            "keep_inventory" => self.keep_inventory = !self.keep_inventory,
            _ => {}
        }
    }
}

/// How dangerous a world is (`world.danger`, world 0.21): what its hostile
/// creatures do is up to them, and whether a fallen player loses what they
/// carry is up to the Lost packs creation. Gentle unless the world says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Danger {
    Peaceful,
    #[default]
    Gentle,
    Normal,
    Hard,
}

impl Danger {
    pub const ALL: [Danger; 4] = [Danger::Peaceful, Danger::Gentle, Danger::Normal, Danger::Hard];

    /// Its name as creations see it.
    pub fn as_str(self) -> &'static str {
        match self {
            Danger::Peaceful => "peaceful",
            Danger::Gentle => "gentle",
            Danger::Normal => "normal",
            Danger::Hard => "hard",
        }
    }

    /// Its name as players see it.
    pub fn label(self) -> &'static str {
        match self {
            Danger::Peaceful => "Peaceful",
            Danger::Gentle => "Gentle",
            Danger::Normal => "Normal",
            Danger::Hard => "Hard",
        }
    }

    pub fn parse(s: &str) -> Option<Danger> {
        Danger::ALL.into_iter().find(|d| d.as_str().eq_ignore_ascii_case(s.trim()))
    }

    /// The next one round, for a button that changes it.
    pub fn next(self) -> Danger {
        Danger::ALL[(Danger::ALL.iter().position(|d| *d == self).unwrap_or(0) + 1) % Danger::ALL.len()]
    }
}
/// The most block events (`block_placed`, `block_broken`, `block_used`)
/// creations hear in one tick; past it they wait for the next.
pub const BLOCK_EVENTS_A_TICK: usize = 64;
/// The most block events waiting; past it new ones are dropped.
const BLOCK_EVENTS_WAITING: usize = 512;
/// What one creation may keep with `@potluck/store`, counted as JSON.
pub const STORE_QUOTA: usize = 64 << 10;
/// What a store may hold: `STORE_QUOTA`, until the website's catalogue builder
/// raises it so a creation's constants fit (`raise_store_quota`).
static QUOTA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(STORE_QUOTA);

pub fn raise_store_quota(to: usize) {
    QUOTA.store(to, std::sync::atomic::Ordering::Relaxed);
}
/// Pieces (different ids) one creation may show at once with `@potluck/ui`.
pub const MAX_PIECES: usize = 8;
/// Where a piece can go: top right, top left, above the hotbar, or big in
/// the middle of the screen (a countdown).
pub const PLACES: &[&str] = &["right", "left", "bottom", "center"];
/// The hunger bar's place, beside the hotbar (`ui.food`).
pub const FOOD: &str = "food";
/// A meter's place: a bar beside the health bar (`ui.meter`).
pub const METER: &str = "meter";
/// Where the piece sits that takes a player's hotbar away (`ui.hotbar`).
pub const NO_HOTBAR: &str = "no-hotbar";
/// The same for the map (`ui.map`).
pub const NO_MAP: &str = "no-map";
/// Meters a player's screen shows, from every creation together.
pub const MAX_METERS: usize = 3;
/// An effect's place: an icon and a line in the column at the bottom left
/// (`ui.effect`).
pub const EFFECT: &str = "effect";
/// Effects a player's screen shows, from every creation together.
pub const MAX_EFFECTS: usize = 6;
/// What `world.perk` can grant, in the order every game keeps them and
/// the host sends them. The player's own game works out the first four
/// (night sight, a higher jump, breathing under water, slow falls) and
/// walking faster; the rest are for creations to read.
pub const PERKS: &[&str] = &["night_sight", "leap", "gills", "feather", "fireproof", "luck", "stride", "warm"];
/// The most one creation grants of a perk (1 is its usual strength).
pub const MAX_PERK: f64 = 4.0;
/// The fastest `world.healing` makes a player heal by themselves.
pub const MAX_HEALING: f64 = 4.0;
/// The most absorption (`world.absorb`): ten hearts' worth.
pub const MAX_ABSORB: f64 = 20.0;
/// The most exertion one report counts, and the most kept for a creation.
pub const MAX_EFFORT_AT_ONCE: f32 = 8.0;
pub const MAX_EFFORT_KEPT: f32 = 100.0;
/// The longest absorption lasts, in seconds.
pub const MAX_ABSORB_SECONDS: f64 = 600.0;
/// Choices a panel can offer.
pub const MAX_CHOICES: usize = 8;
/// Squares a container's panel can have, and kinds of thing a player can put in.
pub const MAX_SLOTS: usize = 54;
/// The most `world.haste` or `world.might` changes a player by, either way.
pub const MAX_KNACK: f64 = 4.0;
/// The most XP one `world.reward` gives.
pub const MAX_REWARD: f64 = 100.0;
/// XP each creation may give each player a second, on average, and the most
/// it can give at once (`world.reward`), so a stranger's creation can't
/// flood anyone with levels.
pub const XP_RATE: f32 = 4.0;
pub const XP_BURST: f32 = 120.0;
/// Charms one thing may carry (`world.charm`), and how long a name.
pub const MAX_CHARMS: usize = 4;
pub const CHARM_NAME: usize = 16;

/// A player's level for this much XP, and how far they are toward the
/// next, 0 to 1: level n takes 5 n (n + 1) XP, so 10 for the first, 30
/// for the second and 550 for the tenth.
pub fn xp_level(xp: u32) -> (u32, f32) {
    // worked out, then made exact (the square root can be one off)
    let need = |l: u32| 5 * l as u64 * (l as u64 + 1);
    let xp64 = xp as u64;
    let mut level = (((1.0 + 0.8 * xp as f64).sqrt() - 1.0) / 2.0).floor() as u32;
    while need(level + 1) <= xp64 {
        level += 1;
    }
    while level > 0 && need(level) > xp64 {
        level -= 1;
    }
    let (from, to) = (need(level), need(level + 1));
    (level, ((xp64 - from) as f64 / (to - from) as f64) as f32)
}

/// The XP a player needs for a level (as much as XP can be, past that).
pub fn xp_for(level: u32) -> u32 {
    let l = level as u64;
    (5 * l * (l + 1)).min(u32::MAX as u64) as u32
}
/// How long after a player's hit someone's fall is their doing, in seconds.
const THEIR_DOING: f64 = 10.0;
/// The most `world.digging` speeds a kind of block up by.
pub const MAX_DIGGING: f64 = 10.0;
/// Panels waiting on one player's screen, from every creation together.
pub const MAX_PANELS: usize = 8;
/// Questions one creation may have waiting for answers, over every player.
pub const MAX_ASKS: usize = 64;
/// Letters of a question's text (ui.ask): the gnome's welcome and stories run to about 500.
pub const MAX_ASK_TEXT: usize = 800;
/// After a player closes a creation's panel, its questions to them are
/// answered with nil for this many seconds.
pub const QUIET: f64 = 10.0;
/// Sounds one creation may play in a second (`@potluck/sound`).
pub const SOUNDS_A_SECOND: f32 = 10.0;
/// Messages a creation may send its client halves a second (`net.send`).
pub const NOTES_A_SECOND: f32 = 30.0;
/// Messages each player's client half may send its creation a second.
pub const NOTES_UP_A_SECOND: f32 = 10.0;
/// The most a message's value may be, as JSON.
pub const MAX_NOTE: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub enum KnobValue {
    Number(f64),
    Color(String),
    Toggle(bool),
}

#[derive(Clone, Debug)]
pub struct Knob {
    pub key: String,
    pub label: String,
    pub value: KnobValue,
    pub min: f64,
    pub max: f64,
    pub order: i64,
}

#[derive(Clone, Debug)]
pub struct KindDef {
    pub name: String,
    pub parts: Vec<Part>,
    pub half: Vec3,
    pub speed: f32,
    pub rideable: bool,
    pub seat: f32,
    /// Floats with no gravity, as `creature:climb` says (world 0.9).
    pub flies: bool,
    /// Swims under water with no gravity and never leaves it (world 0.31).
    pub swims: bool,
    /// Rides the surface of the water, as a boat (world 0.35); it swims too.
    pub floats: bool,
    /// Walks on land and paddles on the water's top, as a duck (world 0.53).
    pub paddles: bool,
    /// Walks on the bottom under water instead of floating up, as a crab (world 0.53).
    pub wades: bool,
    pub count: u32,
    pub home: Vec3,
    /// `home = "here"` (world 0.21): each one's home is wherever it was
    /// spawned, for creatures that turn up near players.
    pub home_here: bool,
    /// What it does by itself, before any code (world 0.10).
    pub behaviours: Option<crate::behaviours::Behaviours>,
    /// Whether a rider steers it (world 0.23): `steer = false` for a cart,
    /// which goes where its code says however its rider pushes.
    pub steer: bool,
    /// Whether doors it walks into open for it, and shut behind it
    /// (world 0.31): `doors = true` for villagers, never for monsters.
    pub doors: bool,
    /// A clip its body plays once whenever it takes this kind's body, over
    /// whatever it was doing (world 0.40): `"slam"`, `"death"`. A body with
    /// arms and legs 3 blocks tall or more has the big characters' clips.
    pub clip: Option<String>,
    /// Hitch points along its facing (world 0.49): `front`, where something
    /// pulls it, and `back`, where it pulls something.
    pub hitch_front: Option<f32>,
    pub hitch_back: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerInfo {
    pub id: u32,
    pub name: String,
    pub pos: Vec3,
}

/// What a creation asked for that the game does outside the sandbox.
#[derive(Default)]
pub struct Outbox {
    pub toasts: Vec<String>,
    /// (player, velocity): riders thrown off.
    pub throws: Vec<(u32, Vec3)>,
    /// (creation, board, lower is better, player, value, added to a count).
    pub scores: Vec<(String, String, bool, u32, f64, bool)>,
    /// (player, link, note): players off to another server.
    pub sends: Vec<(u32, String, String)>,
    /// Shots creations set off (`world.shoot`), to fly from the next tick.
    pub shots: Vec<Shot>,
    /// Blows creations struck (`world.strike`), landed on the next tick.
    pub strikes: Vec<Strike>,
}

/// A blow from `world.strike` (world 0.45): who struck, for which creation,
/// where, how far it reaches and how hard it hits.
#[derive(Clone, Debug)]
pub struct Strike {
    pub player: u32,
    pub creation: String,
    pub at: Vec3,
    pub radius: f32,
    pub power: f32,
}

/// The most creatures one blow can reach, and blows a creation can strike a tick.
pub const MAX_STRUCK: usize = 12;
pub const MAX_STRIKES: usize = 8;

/// A shot in the air (`world.shoot`, `self:throw`): how it flies, who shot
/// it, which creation, and how hard it hits.
#[derive(Clone, Debug)]
pub struct Shot {
    pub fly: crate::shots::Flying,
    pub creation: String,
    /// The player who shot it (0 for a creature's).
    pub shooter: u32,
    /// The creature that threw it (`self:throw`, world 0.21), which it
    /// can't hit; a creature's shots hit players, and players' don't.
    pub by: Option<u64>,
    pub power: f32,
}

/// What the host tells every game about shots.
#[derive(Clone, Debug, PartialEq)]
pub enum ShotNews {
    Flew(crate::shots::Flying),
    Gone(u32),
}

/// What every creation in a world can see beyond the world itself: its
/// boards, the other servers it can send players to, and what it keeps.
/// A load registered with `@potluck/power`: who, how many watts, its class
/// (1 lights, 2 farm, 3 machines, 4 heavy) and what it last got.
#[derive(Clone, Debug)]
pub struct PowerLoad {
    pub by: String,
    pub at: Vec3,
    pub watts: f32,
    pub class: u8,
    pub got: f32,
}

#[derive(Default)]
pub struct GameShared {
    /// The host is on the share screen, so games hold their countdowns
    /// (`world.sharing`, world 0.51).
    pub sharing: bool,
    /// What players are made to carry (`world.carry`, world 0.52), by
    /// player: the creation and its boxes.
    pub carried: BTreeMap<u32, (String, Vec<crate::held::CarryBox>)>,
    pub carried_changed: bool,
    pub boards: crate::hosting::Boards,
    /// Scores kept here, for a server of many worlds' supervisor (`travel`
    /// makes it `Some` there; nothing is kept otherwise).
    pub scores_out: Option<Vec<crate::portals::Scored>>,
    /// Where a mini game's round is (`game.round`), "" with none.
    pub round: String,
    /// How many a round takes (`game.round`'s `max`), 0 when it hasn't said.
    pub round_max: usize,
    /// The same by creation, and whether it still counts for the boards.
    pub rounds: BTreeMap<String, crate::commands::fair::Round>,
    /// Players who came as a party, by a number each party here has
    /// (`game.party`), and how many of any party are still on their way.
    pub parties: BTreeMap<u32, u32>,
    pub coming: usize,
    pub links: Vec<String>,
    pub store: Store,
    /// The server turned teleporting off (`world.may_travel`), and who it
    /// doesn't apply to (ops).
    pub no_travel: bool,
    pub travel_ops: Vec<u32>,
    pub input: InputState,
    pub ui: UiState,
    /// Sounds creations played since the host last looked: (only this
    /// player, or anyone near enough; the sound).
    pub sounds: Vec<(Option<u32>, crate::sound::Play)>,
    /// Messages creations sent their client halves since the host last
    /// looked: (one player, or everyone here; the message).
    pub notes: Vec<(Option<u32>, Note)>,
    /// What each player carries, as their game last said.
    pub pockets: HashMap<u32, Pockets>,
    /// The time of day (`render::Clock::time`), set by the host each frame;
    /// none yet is the clock's own start.
    pub day: Option<f32>,
    /// How dangerous this world is (`world.danger`).
    pub danger: Danger,
    /// The holiday a creation's test asks for, in place of the calendar's.
    pub holiday: Option<String>,
    /// What this world allows (`world.rule`).
    pub rules: WorldRules,
    /// Hurts (less than 0) and heals creations gave players since the host
    /// last looked, and the least health each hurt leaves (0 for none).
    pub health: Vec<(u32, f32, f32)>,
    /// Where each hurt came from this tick (`world.hurt`'s `from`), the
    /// last said for each player, so their game can push them away from it.
    pub hurt_from: Vec<(u32, Vec3)>,
    /// How fast each creation lets each player heal by themselves
    /// (`world.healing`), where it isn't 1: (player, creation).
    pub healing: BTreeMap<(u32, String), f32>,
    /// Players whose healing changed since the host last looked.
    pub healing_changed: BTreeSet<u32>,
    /// Absorption creations gave players since the host last looked
    /// (`world.absorb`): (player, points, seconds).
    pub absorbs: Vec<(u32, f32, f32)>,
    /// Each player's health, as the host last counted it (`world.health`).
    pub vitals: HashMap<u32, f32>,
    /// What each player's exertion has come to since a creation last asked
    /// (`world.effort`): sprinting, jumping, fighting.
    pub effort: HashMap<u32, f32>,
    /// How much of each hurt each creation lets through to each player
    /// (`world.guard`, armor), where it isn't 1: (player, creation).
    pub guard: BTreeMap<(u32, String), f32>,
    /// What each player's game was last told it comes to, of 20.
    pub armor_told: BTreeMap<u32, i32>,
    /// What each player has in hand, as their game last said (`world.held`).
    pub held: HashMap<u32, Thing>,
    /// How much faster holding something digs each kind of block, and how
    /// hard a block it reaches (`world.digging`): (what's held, creation)
    /// to what it does.
    pub digging: BTreeMap<(Thing, String), items::Digging>,
    /// Whether `digging` changed since the host last sent it.
    pub digging_changed: bool,
    /// What breaking a block gives (`world.drops`): (block, creation) to
    /// when it was said, so the last one said counts, and the rule.
    pub drops: BTreeMap<(blocks::BlockId, String), (u64, items::Drop)>,
    /// Counts `world.drops` calls, for `drops`'s order.
    pub drops_said: u64,
    /// Whether `drops` changed since the host last sent it.
    pub drops_changed: bool,
    /// The last shot's id (`world.shoot`).
    pub shots_made: u32,
    /// The player and block whose `block_broken` a creation is hearing now:
    /// what `world.give` gives that player meanwhile lands on the ground
    /// there (`loot`) rather than in their pockets.
    pub dropping: Option<(u32, IVec3)>,
    /// Things for the ground, for the host to put down: who they're for,
    /// what, how many and where.
    pub loot_out: Vec<LootDrop>,
    /// Trees to topple (world 0.42): where they turn, the way they fall,
    /// their logs by where they stood and what they are, and the hurt.
    pub fallen: std::collections::VecDeque<IVec3>,
    pub trunks_out: Vec<(Vec3, Vec3, Vec<(IVec3, blocks::BlockId)>, f32)>,
    /// How many shots each creation has in the air.
    pub shots_flying: HashMap<String, usize>,
    /// Things held that are always aimed (`world.aims`): Interact with one
    /// is heard as `item_used`, whatever it points at. (thing, creation).
    pub aims: BTreeSet<(Thing, String)>,
    /// Commands creations' code asked for (`command.run`).
    pub code: crate::commands::code::Lines,
    /// Each player here's name, for what's kept by name (XP, charms).
    pub names: HashMap<u32, String>,
    /// What new players get once (the world's `starting_kit`).
    pub kit: Vec<String>,
    /// How much faster each creation has each player dig (`world.haste`),
    /// where it isn't 1: (player, creation).
    pub haste: BTreeMap<(u32, String), f32>,
    /// Players whose haste changed since the host last looked.
    pub haste_changed: BTreeSet<u32>,
    /// What games change besides the screen (`stage`).
    pub stages: crate::stage::Stages,
    /// What games keep for the players here (`saves`).
    pub saves: crate::saves::Saves,
    /// What the players here have for good in games (`shop`).
    pub shop: crate::shop::Shop,
    /// What each creation grants each player (`world.perk`), where it isn't
    /// 0: (player, creation, index into `PERKS`).
    pub perks: BTreeMap<(u32, String, usize), f32>,
    /// Players whose perks changed since the host last looked.
    pub perks_changed: BTreeSet<u32>,
    /// How much harder each creation has each player hit (`world.might`),
    /// where it isn't 1: (player, creation).
    pub might: BTreeMap<(u32, String), f32>,
    /// Players whose XP changed since the host last looked.
    pub xp_changed: BTreeSet<u32>,
    /// Players whose place to wake changed since the host last looked.
    pub wakes_changed: BTreeSet<u32>,
    /// Which run of a world this is, to tell its creatures' ids from the
    /// last one's; 0 till something asks (`new_herd`).
    pub herd_run: u64,
    /// Counts ticks between looks for marks kept on creatures that are gone.
    pub marks_look: u64,
    /// The summoned creatures that have been here since the world started.
    pub arrived: BTreeSet<u64>,
    pub summoned_look: u64,
    /// The color of each player's team, where it has one (`marks::COLORS`, from 1).
    pub team_colors: BTreeMap<u32, u8>,
    /// What `/effect` gave each player here: (player, effect).
    pub effects: BTreeMap<(u32, &'static str), crate::commands::players::Effect>,
    /// Players whose goals changed since the host last looked.
    pub goals_changed: BTreeSet<u32>,
    /// What each creation may still give each player (`world.reward`): the
    /// XP left and when it was worked out.
    pub xp_left: HashMap<(u32, String), (f32, f64)>,
    /// What each player is seen wearing (`world.wear`), in `WEAR_SLOTS`
    /// order, 0 for nothing; players wearing nothing aren't here.
    pub worn: HashMap<u32, [Thing; 5]>,
    /// The weather and the season (`@potluck/sky`), as creations last said.
    pub sky: crate::sky::Sky,
    /// Whether `sky` changed since the host last sent it.
    pub sky_changed: bool,
    /// An op's `/weather` holds the weather this many more seconds, and
    /// what creations asked for meanwhile waits in `wanted`.
    pub weather_hold: f32,
    pub wanted: Option<crate::sky::Sky>,
    /// An op's `/season set` holds the season until `/season set auto`.
    pub season_lock: Option<crate::sky::Season>,
    /// The seasons and weather this world has when it names several
    /// (`server.toml`'s lists): what creations ask for is made to fit.
    /// Empty: any. Ops' commands go past them.
    pub seasons_allowed: Vec<crate::sky::Season>,
    pub weather_allowed: Vec<crate::sky::Kind>,
    /// Loads creations have registered with `@potluck/power`, by place, and
    /// the watts the Power creation last delivered to each.
    pub power_loads: BTreeMap<String, PowerLoad>,
    /// Lightning creations made since the last tick (`sky.strike`).
    pub strikes: Vec<Vec3>,
    /// Players creations sent somewhere since the host last looked
    /// (`world.send`): (player, where, what the place is called).
    pub sends: Vec<(u32, Vec3, String, Option<Vec3>)>,
    /// The worlds this server's portals lead to, as `@potluck/portals` reads
    /// them (filled by `travel.rs` on a server of several worlds; empty
    /// elsewhere), and players creations sent through one since the host
    /// last looked.
    pub portal_list: Vec<PortalInfo>,
    pub portal_sends: Vec<(u32, String)>,
    /// What mini games said about players' modes since the host last looked
    /// (`arena.mode`): (player, the mode kept, None for the world's; watching).
    pub arena_modes: Vec<(u32, Option<bool>, bool)>,
    /// Boxes mini games keep players in since the host last looked
    /// (`arena.confine`): None lets them go.
    pub arena_confines: Vec<(u32, Option<(Vec3, Vec3)>)>,
}

/// A world a portal leads to, for creations (`portals.list`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortalInfo {
    pub id: String,
    pub name: String,
    pub about: String,
    /// open, full, asleep, waking, down, maintenance, mismatch or unknown
    pub state: String,
    pub players: usize,
    pub max: usize,
    pub mode: String,
    pub danger: String,
    pub all_ages: bool,
    pub colour: String,
    /// The world this creation runs in.
    pub here: bool,
    /// The Lobby, and whether the server made it itself (`[lobby] mode = "auto"`).
    pub lobby: bool,
    pub plaza: bool,
    /// A mini game, not a world to stay in (portals 0.3).
    pub game: bool,
}

/// Where a player can be seen wearing something (`world.wear`): a cap or
/// helmet, a coat, leggings, boots, and a shield on the arm.
pub const WEAR_SLOTS: [&str; 5] = ["head", "body", "legs", "feet", "arm"];

/// The most `world.hurt` or `world.heal` does at once: a whole bar.
pub const MAX_HURT: f64 = crate::player::MAX_HEALTH as f64;

/// How much `world.hurt` or `world.heal` does, from what the creation
/// passed.
fn health_amount(n: f64) -> mlua::Result<f32> {
    if !n.is_finite() || n < 0.0 {
        return Err(bad("hurt and heal take a number from 0 to 20"));
    }
    Ok(n.min(MAX_HURT) as f32)
}

/// The least health a `world.hurt` leaves (`down_to`), 0 for none.
fn down_to(n: Option<f64>) -> mlua::Result<f32> {
    match n {
        None => Ok(0.0),
        Some(n) if n.is_finite() && (0.0..=MAX_HURT).contains(&n) => Ok(n as f32),
        Some(_) => Err(bad("down_to takes a number from 0 to 20")),
    }
}

/// The most `world.give` or `world.take` moves at once.
pub const MAX_GIVE: u32 = 64;

/// What a player carries (`world.pockets`). Their pockets live on their own
/// game: the host keeps a copy of their slots as it last heard, gives and
/// takes on it as their game will, and sends the changes back.
#[derive(Default, Clone, Debug)]
pub struct Pockets {
    /// In creative a player has everything, and nothing is counted.
    pub survival: bool,
    pub slots: Slots,
    /// How many lots of changes the host has sent them, so a report from
    /// before the last one arrived is ignored.
    pub sent: u32,
    /// Changes not sent yet: (thing, more or fewer).
    pub changes: Vec<(Thing, i32)>,
    /// What a guest's own game may add by itself before it next reports:
    /// what the blocks they broke can give (the host's word on breaking).
    pub earned: HashMap<Thing, u32>,
    /// What a guest put down since their last report, out of what they carry.
    pub placed: HashMap<Thing, u32>,
}

impl Pockets {
    /// What `world.give` puts in a survival player's pockets: as many as
    /// there's room for, the hotbar first.
    pub fn give(&mut self, t: Thing, n: u32) -> u32 {
        let k = self.slots.give(t, n);
        if k > 0 {
            self.changes.push((t, k as i32));
        }
        k
    }

    pub fn take(&mut self, t: Thing, n: u32) -> bool {
        if !self.slots.take(t, n) {
            return false;
        }
        self.changes.push((t, -(n as i32)));
        true
    }

    pub fn count(&self, t: Thing) -> u32 {
        self.slots.count(t)
    }
}

/// Something to lie on the ground, from a broken block or a toss.
#[derive(Clone, Debug, PartialEq)]
pub struct LootDrop {
    pub player: u32,
    pub thing: Thing,
    pub count: u32,
    pub at: Vec3,
    pub vel: Vec3,
    pub wait: f32,
}

/// Something a player can carry, by name, for give, take and holding.
pub(crate) fn carried_thing(name: &str) -> mlua::Result<Thing> {
    let t = items::by_name(name).ok_or_else(|| bad(format!("there's nothing called \"{name}\" to carry")))?;
    if !items::carriable(t) {
        return Err(bad(format!("players can't carry {name}")));
    }
    Ok(t)
}

/// What was in a kit, as players are told.
pub fn kit_words(got: &[(Thing, u32)]) -> String {
    got.iter().map(|(t, n)| if *n > 1 { format!("{n} {}", items::name(*t)) } else { items::name(*t).to_string() }).collect::<Vec<_>>().join(", ")
}

/// How many for give and take: a whole number from 1 to `MAX_GIVE`, 1 if left out.
fn how_many(n: Option<f64>) -> mlua::Result<u32> {
    match n {
        None => Ok(1),
        Some(n) if n.fract() == 0.0 && (1.0..=MAX_GIVE as f64).contains(&n) => Ok(n as u32),
        Some(_) => Err(bad(format!("give and take move a whole number of blocks, 1 to {MAX_GIVE}"))),
    }
}

/// A message between a creation and its client half (`@potluck/net`): a
/// topic and a value of what the store keeps, as JSON.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    pub creation: String,
    pub topic: String,
    pub value: serde_json::Value,
}

/// A message's topic and value from a creation, checked: 1 to 32 letters,
/// and a value the store could keep, `MAX_NOTE` bytes at most.
pub(crate) fn note_of(topic: &str, value: &Value) -> mlua::Result<serde_json::Value> {
    if topic.is_empty() || topic.chars().count() > 32 {
        return Err(bad("a message's topic is 1 to 32 letters"));
    }
    let j = match value {
        Value::Nil => serde_json::Value::Null,
        v => to_json(v, 0).ok_or_else(|| bad("a message carries numbers, strings, true or false, vectors, and tables of those"))?,
    };
    if serde_json::to_vec(&j).map_or(usize::MAX, |b| b.len()) > MAX_NOTE {
        return Err(bad(format!("a message can carry at most {MAX_NOTE} bytes")));
    }
    Ok(j)
}

/// A line a creation shows on a player's screen (`@potluck/ui`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Piece {
    pub text: String,
    /// One of `PLACES`, or `METER`.
    pub at: String,
    /// A meter's fill (0 to 1) and colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meter: Option<(f32, [u8; 3])>,
    /// An effect's picture: the name of a block or an item (`ui.effect`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The hunger bar (`ui.food`): food points and saturation, 0 to 20 each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub food: Option<(f32, f32)>,
}

/// A question a creation asks one player, and the choices they have.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Panel {
    pub creation: String,
    pub ask: u32,
    pub title: String,
    pub text: String,
    pub choices: Vec<String>,
    /// A container's contents as squares (what, how many), with `slots` of
    /// them (ui 0.5). With slots, the player's backpack shows beside it and
    /// `choices` are what they could put in, by name; answers are
    /// `take_choice` and `put_choice`.
    #[serde(default)]
    pub things: Vec<(String, u32)>,
    #[serde(default)]
    pub slots: u32,
    /// A search over what containers near the player hold (ui 0.6): `things`
    /// are what was found (one per container and kind), `places` says where
    /// each is, and `choices` are what the player carries. Answers are a
    /// container's (`take_choice`, `put_choice`), and `FIND_ALL` puts away
    /// everything that has a home.
    #[serde(default)]
    pub find: bool,
    #[serde(default)]
    pub places: Vec<String>,
    /// A sign or notice board, shown as a wooden board (ui 0.7).
    #[serde(default)]
    pub readable: bool,
}

/// How many finds a search panel lists.
pub const MAX_FIND: usize = 96;

/// The answer to a search panel for putting away everything that already has
/// a place in a container near the player (ui 0.6).
pub const FIND_ALL: u32 = 30_000;

/// The answer to a container's panel for taking `n` of the thing in its
/// square `i` out (ui 0.5).
pub fn take_choice(i: usize, n: u32) -> u32 {
    10_000 + i as u32 * 100 + n.min(99)
}

/// The answer for putting `n` of the thing at `j` in `choices` in.
pub fn put_choice(j: usize, n: u32) -> u32 {
    20_000 + j as u32 * 100 + n.min(99)
}

/// What a player's screen should change, for the host to tell them.
#[derive(Clone, Debug, PartialEq)]
pub enum UiChange {
    Piece { creation: String, id: String, piece: Option<Piece> },
    /// The panel to show now, or none.
    Panel(Option<Panel>),
}

/// What creations show on players' screens.
#[derive(Default)]
pub struct UiState {
    /// (one player, or None for everyone; creation; id): what's shown.
    pub pieces: BTreeMap<(Option<u32>, String, String), Piece>,
    changed: Vec<(Option<u32>, String, String)>,
    /// Each player's panels waiting, the first one on their screen.
    pub panels: BTreeMap<u32, VecDeque<Panel>>,
    /// The panel each player was last told about.
    shown: BTreeMap<u32, u32>,
    panels_changed: BTreeSet<u32>,
    /// (player, creation): its questions get nil until then, in world time.
    quiet: BTreeMap<(u32, String), f64>,
    /// Players who just arrived, to be shown what's up for everyone.
    joined: Vec<u32>,
    next_ask: u32,
    pub time: f64,
}

impl UiState {
    fn forget_player(&mut self, pid: u32) {
        self.pieces.retain(|k, _| k.0 != Some(pid));
        self.changed.retain(|k| k.0 != Some(pid));
        self.panels.remove(&pid);
        self.shown.remove(&pid);
        self.panels_changed.remove(&pid);
        self.quiet.retain(|k, _| k.0 != pid);
        self.joined.retain(|p| *p != pid);
    }

    fn forget_creation(&mut self, creation: &str) {
        let gone: Vec<_> = self.pieces.keys().filter(|k| k.1 == creation).cloned().collect();
        for k in gone {
            self.pieces.remove(&k);
            self.changed.push(k);
        }
        self.forget_panels(creation);
        self.quiet.retain(|k, _| k.1 != creation);
    }

    /// Takes a creation's panels off every screen (when it stops or reloads,
    /// nothing is left to hear the answers).
    fn forget_panels(&mut self, creation: &str) {
        for (pid, q) in self.panels.iter_mut() {
            if q.front().is_some_and(|p| p.creation == creation) {
                self.panels_changed.insert(*pid);
            }
            q.retain(|p| p.creation != creation);
        }
    }

    /// What one player sees for a creation's piece: their own, or everyone's.
    fn seen_by(&self, pid: u32, creation: &str, id: &str) -> Option<Piece> {
        let k = |who| (who, creation.to_string(), id.to_string());
        self.pieces.get(&k(Some(pid))).or_else(|| self.pieces.get(&k(None))).cloned()
    }

    /// Shows a piece (or hides it, with None), to one player or everyone.
    pub fn set_piece(&mut self, who: Option<u32>, creation: &str, id: &str, piece: Option<Piece>) -> Result<(), String> {
        let key = (who, creation.to_string(), id.to_string());
        match piece {
            Some(p) => {
                // a HUD's values are counted apart from lines and meters
                let hud = id.starts_with(crate::hud::ID);
                let most = if hud { crate::hud::lua::MAX_VALUES } else { MAX_PIECES };
                let ids: BTreeSet<&String> = self.pieces.keys().filter(|k| k.1 == creation && k.2.starts_with(crate::hud::ID) == hud).map(|k| &k.2).collect();
                if !ids.contains(&key.2) && ids.len() >= most {
                    if hud {
                        return Err(format!("a creation keeps at most {most} values on a screen"));
                    }
                    return Err(format!("a creation can show at most {MAX_PIECES} pieces: ui.hide one first, or show it again with the same id"));
                }
                if self.pieces.get(&key) != Some(&p) {
                    self.pieces.insert(key.clone(), p);
                    self.changed.push(key);
                }
            }
            None => {
                // hiding it for everyone hides it for each player too
                let gone: Vec<_> = self.pieces.keys().filter(|k| k.1 == key.1 && k.2 == key.2 && (who.is_none() || k.0 == who)).cloned().collect();
                for k in gone {
                    self.pieces.remove(&k);
                    self.changed.push(k);
                }
            }
        }
        Ok(())
    }
}

/// Which creations' actions players hold, and which creation has each
/// player's controls (`@potluck/input`).
#[derive(Default)]
pub struct InputState {
    /// (player, creation, action) held now.
    pub held: BTreeSet<(u32, String, String)>,
    /// The creation that has each player's controls.
    pub focus: BTreeMap<u32, String>,
    /// Players whose focus changed, for the host to tell them.
    pub changed: Vec<u32>,
}

impl InputState {
    fn forget_player(&mut self, pid: u32) {
        self.held.retain(|h| h.0 != pid);
        self.focus.remove(&pid);
    }

    fn forget_creation(&mut self, creation: &str) {
        self.held.retain(|h| h.1 != creation);
        let gone: Vec<u32> = self.focus.iter().filter(|(_, c)| *c == creation).map(|(p, _)| *p).collect();
        for p in gone {
            self.focus.remove(&p);
            self.changed.push(p);
        }
    }
}

/// A player from a creation: their table (with an id) or the id itself.
pub(crate) fn pid_of(v: &Value) -> mlua::Result<u32> {
    match v {
        Value::Integer(i) => Ok(*i as u32),
        Value::Number(n) => Ok(*n as u32),
        Value::Table(t) => t.get::<Option<u32>>("id")?.ok_or_else(|| bad("that isn't a player")),
        _ => Err(bad("that isn't a player")),
    }
}

/// What creations keep in a world with `@potluck/store`: each creation's
/// keys and their values, as JSON. A server saves it beside the world.
#[derive(serde::Serialize, serde::Deserialize, Default, Debug, Clone)]
pub struct Store {
    pub data: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    /// Each player's XP, by name (`world.reward`, world 0.22).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub xp: BTreeMap<String, u32>,
    /// Where each player wakes after a fall, by name (`/spawnpoint`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wakes: BTreeMap<String, [f32; 3]>,
    /// Creatures commands brought, by their ids, which stay the same.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub summoned: BTreeMap<u64, crate::commands::creatures::Snap>,
    /// The scores, tags and teams commands keep (`/scoreboard`, `/tag`, `/team`).
    #[serde(default, skip_serializing_if = "no_marks")]
    pub marks: Arc<crate::commands::marks::Marks>,
    /// The functions that run later (`/schedule`), by name, in seconds.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timers: BTreeMap<String, f32>,
    /// Who scheduled each, by lowercase name (none for the console), so what
    /// runs later is still theirs to run when it's time.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timer_by: BTreeMap<String, String>,
    /// How many commands have brought.
    #[serde(default)]
    pub summons: u64,
    /// The goals each player has done, by name (`world.achieve`, world 0.36),
    /// each as its creation and its own id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub goals: BTreeMap<String, BTreeSet<String>>,
    /// The charms on each player's things, by name and the thing's name
    /// (`world.charm`, world 0.22).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub charms: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// What each guest carried here in survival when last heard, by name:
    /// the host keeps it, so guests bring nothing from elsewhere.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub carried: BTreeMap<String, Carried>,
    /// Who has had the world's starting kit, by lowercase name.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub kitted: BTreeSet<String>,
    /// Bytes each creation uses, worked out when first needed.
    #[serde(skip)]
    used: HashMap<String, usize>,
    /// Changed since it was last saved.
    #[serde(skip)]
    pub dirty: bool,
}

/// A guest's pockets as the host keeps them: every slot's thing by name
/// ("" for none) and how many, as `worlds::Stood` keeps a player's own.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Carried {
    pub things: Vec<String>,
    pub counts: Vec<u32>,
}

impl Carried {
    pub fn of(slots: &Slots) -> Carried {
        Carried { things: slots.0.iter().map(|s| if s.thing == 0 || s.count == 0 { String::new() } else { items::name(s.thing).to_string() }).collect(), counts: slots.0.iter().map(|s| s.count).collect() }
    }

    pub fn slots(&self) -> Slots {
        let filled: Vec<(u8, Thing, u32)> = self
            .things
            .iter()
            .zip(&self.counts)
            .enumerate()
            .filter(|(_, (n, c))| !n.is_empty() && **c > 0)
            .filter_map(|(i, (n, c))| Some((i as u8, items::by_name(n)?, (*c).min(items::stack(items::by_name(n)?)))))
            .collect();
        Slots::from_filled(&filled)
    }
}

fn no_marks(m: &Arc<crate::commands::marks::Marks>) -> bool {
    m.is_empty()
}

fn entry_size(key: &str, value: &serde_json::Value) -> usize {
    key.len() + value.to_string().len()
}

impl Store {
    pub fn load(path: &std::path::Path) -> Store {
        let mut store: Store = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Arc::make_mut(&mut store.marks).tidy(&|id| store.summoned.contains_key(&id));
        store
    }

    pub fn save(&mut self, path: &std::path::Path) {
        if !self.dirty {
            return;
        }
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_string(self).unwrap_or_default()).is_ok() && std::fs::rename(tmp, path).is_ok() {
            self.dirty = false;
        }
    }

    /// The bytes a creation's keys and values take, as JSON.
    pub fn used(&mut self, creation: &str) -> usize {
        if let Some(n) = self.used.get(creation) {
            return *n;
        }
        let n = self.data.get(creation).map(|m| m.iter().map(|(k, v)| entry_size(k, v)).sum()).unwrap_or(0);
        self.used.insert(creation.to_string(), n);
        n
    }

    pub fn get(&self, creation: &str, key: &str) -> Option<&serde_json::Value> {
        self.data.get(creation)?.get(key)
    }

    /// Keeps a value, or forgets the key with None. Refused past the quota.
    pub fn set(&mut self, creation: &str, key: &str, value: Option<serde_json::Value>) -> Result<(), String> {
        let used = self.used(creation);
        let old = self.get(creation, key).map(|v| entry_size(key, v)).unwrap_or(0);
        let new = value.as_ref().map(|v| entry_size(key, v)).unwrap_or(0);
        let quota = QUOTA.load(std::sync::atomic::Ordering::Relaxed);
        if new > old && used - old + new > quota {
            return Err(format!("this creation's store is full ({} KB): forget something with store.set(key, nil) first", STORE_QUOTA >> 10));
        }
        let keys = self.data.entry(creation.to_string()).or_default();
        match value {
            Some(v) => {
                keys.insert(key.to_string(), v);
            }
            None => {
                keys.remove(key);
            }
        }
        if keys.is_empty() {
            self.data.remove(creation);
        }
        self.used.insert(creation.to_string(), used - old + new);
        self.dirty = true;
        Ok(())
    }

    pub fn keys(&self, creation: &str) -> Vec<String> {
        self.data.get(creation).map(|m| m.keys().cloned().collect()).unwrap_or_default()
    }
}

/// A creation's timers and world event handlers, kept from tick to tick.
#[derive(Default)]
pub(crate) struct Waiting {
    next: u32,
    timers: Vec<Timer>,
    on: Vec<(String, Function)>,
    /// `input.on` handlers, by action.
    inputs: Vec<(String, Function)>,
    /// What to call when each of its shots lands, by shot.
    landed: Vec<(u32, Function)>,
    /// (player, action): pressed since the last tick.
    presses: Vec<(u32, String)>,
    /// `ui.ask` questions waiting: (ask, player, what to call).
    asks: Vec<(u32, u32, Function)>,
    /// (ask, player, choice from 0): answers to give on the next tick.
    answers: Vec<(u32, u32, Option<u32>)>,
    /// Sounds it may still play, refilled each tick up to a second's worth.
    sound_budget: f32,
    /// `net.on` handlers, by topic.
    net_on: Vec<(String, Function)>,
    /// (player, topic, value): messages from players' client halves, for
    /// the next tick.
    notes: Vec<(u32, String, serde_json::Value)>,
    /// Messages it may still send, refilled like `sound_budget`.
    note_budget: f32,
    /// Lightning it may still make (`sky.strike`), refilled a strike a second.
    strike_budget: f32,
    /// Messages each player's client half may still send it.
    heard_from: HashMap<u32, f32>,
    /// What `saves.ready` calls.
    saves_ready: Option<Function>,
    /// What `shop.on` calls.
    shop_on: Option<Function>,
    /// `command.on`, by command, and what `command.run` calls when one is
    /// over, by the line.
    pub(crate) answers_to: BTreeMap<String, Function>,
    pub(crate) went: HashMap<u64, Function>,
}

impl Waiting {
    fn handlers(&self) -> usize {
        self.on.len() + self.inputs.len() + self.net_on.len()
    }
}

/// The handler limit's message, for world.on, input.on and net.on.
fn too_many_handlers() -> mlua::Error {
    bad(format!("a creation can give world.on, input.on and net.on at most {MAX_HANDLERS} handlers"))
}

pub(crate) struct Timer {
    id: u32,
    left: f64,
    every: Option<f64>,
    f: Function,
}

pub(crate) fn add_timer(w: &Mutex<Waiting>, seconds: f64, every: bool, f: Function) -> mlua::Result<u32> {
    if !seconds.is_finite() {
        return Err(bad("a timer needs a number of seconds"));
    }
    let mut w = w.lock().unwrap();
    if w.timers.len() >= MAX_TIMERS {
        return Err(bad(format!("a creation can have at most {MAX_TIMERS} timers waiting: world.cancel the ones it's done with")));
    }
    w.next += 1;
    let id = w.next;
    // a tick is a tenth of a second, so nothing comes sooner
    let s = seconds.clamp(0.1, 86400.0);
    w.timers.push(Timer { id, left: s, every: every.then_some(s), f });
    Ok(id)
}

/// `world.cancel`: whether there was a timer with that id.
pub(crate) fn cancel_timer(w: &Mutex<Waiting>, id: Option<u32>) -> bool {
    let mut w = w.lock().unwrap();
    let n = w.timers.len();
    w.timers.retain(|t| Some(t.id) != id);
    w.timers.len() < n
}

/// Counts a creation's timers down by `step` seconds and calls those that
/// are due, soonest first.
pub(crate) fn run_timers(waiting: &Mutex<Waiting>, step: f64) -> mlua::Result<()> {
    let due: Vec<u32> = {
        let mut w = waiting.lock().unwrap();
        for t in w.timers.iter_mut() {
            t.left -= step;
        }
        let mut due: Vec<(f64, u32)> = w.timers.iter().filter(|t| t.left <= 1e-6).map(|t| (t.left, t.id)).collect();
        due.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        due.into_iter().map(|(_, id)| id).collect()
    };
    for timer in due {
        let f = {
            let mut w = waiting.lock().unwrap();
            // a timer before it may have cancelled it
            let Some(i) = w.timers.iter().position(|t| t.id == timer) else { continue };
            let t = &mut w.timers[i];
            let f = t.f.clone();
            match t.every {
                Some(every) => {
                    t.left += every;
                    if t.left <= 1e-6 {
                        t.left = every;
                    }
                }
                None => {
                    w.timers.remove(i);
                }
            }
            f
        };
        f.call::<()>(())?;
    }
    Ok(())
}

/// Everything the API's functions can reach during one call into a creation.
struct Ctx<'a> {
    voxels: &'a mut Voxels,
    herd: &'a mut Herd,
    players: &'a [PlayerInfo],
    out: &'a mut Outbox,
    creation: &'a str,
    kinds: &'a [KindDef],
    time: f64,
    rng: &'a mut Rng,
    log: &'a mut Vec<String>,
}

#[derive(Default)]
struct LoadState {
    kinds: Vec<(KindDef, Option<Table>)>,
    /// How each kind looks and moves, for a creation that uses this one.
    shapes: BTreeMap<String, serde_json::Value>,
    knobs: Vec<Knob>,
    saved: BTreeMap<String, KnobValue>,
    log: Vec<String>,
}

/// The fields of a creature's kind that another creation can borrow: how it
/// looks and moves, never what it does.
const BORROWED: [&str; 14] = ["name", "body", "size", "speed", "rideable", "seat", "flies", "swims", "floats", "paddles", "wades", "steer", "doors", "clip"];

pub struct Vm {
    pub(crate) lua: Lua,
    world: Table,
    base: Table,
    game: Table,
    /// `@potluck/portals`, for what's bound to a tick (`sign`).
    portals: Table,
    /// `@potluck/holo`, bound to a tick too.
    holo: Table,
    /// `@potluck/arena`, bound to a tick too.
    arena: Table,
    shared: Arc<Mutex<GameShared>>,
    waiting: Arc<Mutex<Waiting>>,
    /// Its actions, from potluck.toml.
    pub actions: BTreeMap<String, ActionDef>,
    /// Its functions that run by themselves, from there too.
    pub functions: potluck_commands::functions::ByItself,
    /// Where `print` writes, read after every call into the creation.
    state: Arc<Mutex<LoadState>>,
    pub kinds: Vec<KindDef>,
    /// What `world.borrow` gives of each kind.
    shapes: BTreeMap<String, serde_json::Value>,
    pub(crate) kind_tables: HashMap<String, Table>,
    instances: HashMap<u64, Table>,
    /// The same tables by id in Lua, for `world.get_creature`, which may ask
    /// for one before its first tick (it hears `spawned` then all the same).
    by_id: Table,
    /// What `@potluck/test` shares with the harness: the cases its
    /// `test.luau` gave, and what the harness tells it (`testing.rs`).
    pub(crate) test_harness: Table,
    pub knobs: Vec<Knob>,
    pub log: Vec<String>,
    pub error: Option<String>,
    errors: u32,
    pub paused: bool,
    deadline: Arc<Mutex<Slice>>,
    rng: Rng,
    pub load_ms: f32,
    /// How long its ticks take, on average and at most lately, in ms: its
    /// budget is `TICK_BUDGET`.
    pub tick_ms: f32,
    pub tick_peak: f32,
    /// What Look inside shows of them, taken once a second so the screen
    /// isn't redrawn every tick: (average, longest, memory in bytes).
    shown: (f32, f32, usize),
    ticks: u32,
    /// Built into the game (`Origin::Base`): its errors go to the log, not
    /// to players, and it's never paused for them.
    pub built_in: bool,
    /// Time its creatures' `tick` missed while the world was busy.
    owed: f32,
}

#[derive(Resource, Default)]
pub struct Scripts {
    pub vms: BTreeMap<String, Vm>,
    pub shared: Arc<Mutex<GameShared>>,
    pub players: Vec<PlayerInfo>,
    pub out: Outbox,
    time: f64,
    tick_acc: f32,
    /// Who was here last tick, to tell creations who came and went.
    seen: Vec<PlayerInfo>,
    /// What players did to blocks, for creations' `world.on`: (player,
    /// event, where, the block).
    block_events: Vec<(u32, &'static str, IVec3, blocks::BlockId)>,
    lid_uses: Vec<(u32, IVec3)>,
    /// Players who used what's in their hand on nothing (`item_used`), and
    /// which way they looked.
    item_events: Vec<(u32, Vec3)>,
    /// Players in survival whose health ran out (`player_fell`), and where.
    fell_events: Vec<(u32, Vec3)>,
    /// Players who hit another player (`player_hit`): (who hit, who was hit).
    hit_events: Vec<(u32, u32)>,
    /// Who last hit each player where that can hurt, when, and the creations
    /// it's only for: whose doing it is when they fall.
    last_hit: BTreeMap<u32, (u32, f64, Vec<String>)>,
    /// Commands players typed that creations answer (`command`, world 0.39):
    /// (who, the command's name).
    command_events: Vec<(u32, String)>,
    /// Recipes players asked to make from the item guide (`Scripts::use_recipe`):
    /// creations hear `recipe_fetch` first, so what's in nearby chests can
    /// come to the player, and the recipe's own creation `recipe_craft` on
    /// the tick after. (player, creation, station, index, where they stand)
    fetch_events: Vec<(u32, String, String, usize, Vec3)>,
    craft_events: Vec<(u32, String, String, usize, Vec<(String, u32)>)>,
    /// Makings from the crafting grid, waiting for the next tick's `recipe_craft`.
    grid_crafts: Vec<(u32, String, String, usize, Vec<(String, u32)>)>,
    /// Lightning that struck since the host last looked, for every game.
    strikes_out: Vec<Vec3>,
    /// The first creation a busy tick left its creatures' `tick` to, which
    /// the next tick starts with (`ALL_TICK_BUDGET`).
    resume_at: Option<String>,
    /// Where each creature is with its kind's behaviours.
    behaving: HashMap<u64, crate::behaviours::Behaving>,
    /// Shots in the air (`world.shoot`).
    pub shots: Vec<Shot>,
    /// Shots that set off or are gone since the host last looked.
    pub shot_news: Vec<ShotNews>,
    /// Creations with functions that started since `commands::functions::run`
    /// last looked, and what players did that those run on.
    pub started: Vec<String>,
    pub due: Vec<crate::commands::functions::Due>,
    /// The functions and commands of the world itself.
    pub own: Arc<crate::commands::own::Own>,
    /// How long functions' commands took since the last tick, which is out
    /// of what creations get (`ALL_TICK_BUDGET`).
    pub commands_took: Duration,
}

/// What a creation that used up its time is told.
const TOO_LONG: &str = "this creation took too long";

/// The most creatures a creation may have at once.
pub const MAX_CREATURES: usize = 64;

/// Where a creature this big goes when it's put at `p`.
pub(crate) fn clear_of(voxels: &Voxels, h: Vec3, mut p: Vec3) -> Vec3 {
    // inside something solid, it's put on top; in grass, on a
    // rail or in water, it stays where it was put
    if crate::blocks::is_solid(voxels.at(p.floor().as_ivec3())) {
        p.y = voxels.top(p.x.floor() as i32, p.z.floor() as i32) as f32 + 1.2;
    }
    // one wider than a block, put down beside a wall, starts just
    // clear of it rather than stuck in it
    let clear = |q: Vec3| !crate::player::blocked(voxels, Vec3::new(q.x - h.x, q.y, q.z - h.x), Vec3::new(h.x * 2.0, h.y, h.x * 2.0));
    if clear(p) {
        return p;
    }
    let reach = (h.x - 0.45).max(0.0) + 0.05;
    let mut best: Option<(f32, Vec3)> = None;
    for i in -4..=4 {
        for j in -4..=4 {
            let off = Vec3::new(i as f32, 0.0, j as f32) * (reach / 4.0);
            if clear(p + off) && best.is_none_or(|(d, _)| off.length() < d) {
                best = Some((off.length(), p + off));
            }
        }
    }
    best.map_or(p, |(_, q)| q)
}

pub(crate) fn vec_of(v: &Value) -> Option<Vec3> {
    match v {
        Value::Vector(v) => Some(Vec3::new(v.x(), v.y(), v.z())),
        Value::Table(t) => {
            let a: Option<f32> = t.get(1).ok();
            if let Some(x) = a {
                Some(Vec3::new(x, t.get(2).unwrap_or(0.0), t.get(3).unwrap_or(0.0)))
            } else {
                Some(Vec3::new(t.get("x").ok()?, t.get("y").ok()?, t.get("z").ok()?))
            }
        }
        _ => None,
    }
}

pub(crate) fn vector(p: Vec3) -> Value {
    Value::Vector(Vector::new(p.x, p.y, p.z))
}

/// Sets a shot off from `pos` the way `aim` says (normalized), with the
/// look, speed, drop and power in `opts`: `world.shoot` for a player, or
/// `self:throw` for a creature (`by`, world 0.21).
#[allow(clippy::too_many_arguments)]
fn launch(ctx: &mut Ctx, sh: &Mutex<GameShared>, w: &Mutex<Waiting>, opts: &Table, pos: Vec3, aim: Vec3, shooter: u32, by: Option<u64>, landed: Option<Function>) -> mlua::Result<u32> {
    let look = match opts.get::<Option<String>>("look")? {
        None => 1,
        Some(l) => crate::shots::LOOKS.iter().position(|k| *k == l).ok_or_else(|| bad(format!("a shot looks like one of: {}", crate::shots::LOOKS.join(", "))))? as u8,
    };
    let number = |key: &str, default: f64, lo: f64, hi: f64, what: &str| -> mlua::Result<f32> {
        match opts.get::<Option<f64>>(key)? {
            None => Ok(default as f32),
            Some(n) if n.is_finite() && (lo..=hi).contains(&n) => Ok(n as f32),
            Some(_) => Err(bad(format!("a shot's {key} is {lo} to {hi} ({what})"))),
        }
    };
    let speed = number("speed", 30.0, 4.0, 60.0, "blocks a second")?;
    let drop = number("drop", 1.0, 0.0, 2.0, "how strongly it falls")?;
    let power = number("power", 1.0, 0.0, 20.0, "what the creature it hits is told")?;
    let creation = ctx.creation.to_string();
    let flying = ctx.out.shots.iter().filter(|s| s.creation == creation).count() + sh.lock().unwrap().shots_flying.get(&creation).copied().unwrap_or(0);
    if flying >= crate::shots::MAX_FLYING {
        return Err(bad(format!("a creation can have at most {} shots in the air", crate::shots::MAX_FLYING)));
    }
    let id = {
        let mut sh = sh.lock().unwrap();
        sh.shots_made = sh.shots_made.wrapping_add(1).max(1);
        sh.shots_made
    };
    let fly = crate::shots::Flying { id, look, pos, vel: aim * speed, drop, age: 0.0, stuck: false };
    ctx.out.shots.push(Shot { fly, creation, shooter, by, power });
    if let Some(f) = landed {
        w.lock().unwrap().landed.push((id, f));
    }
    Ok(id)
}

pub(crate) fn bad(msg: impl Into<String>) -> mlua::Error {
    mlua::Error::RuntimeError(msg.into())
}

/// The API module a `require` names, once its version is one this game
/// has; None for one of the creation's own files.
pub(crate) fn api_module(name: &str) -> mlua::Result<Option<&'static str>> {
    let Some(m) = name.strip_prefix("@potluck/") else { return Ok(None) };
    let (module, version) = m.split_once('@').unwrap_or((m, ""));
    let Some((found, major, minor)) = MODULES.iter().find(|(n, _, _)| *n == module) else {
        let all: Vec<&str> = MODULES.iter().map(|m| m.0).collect();
        return Err(bad(format!("there's no module called @potluck/{module} (there are: {})", all.join(", "))));
    };
    if !version.is_empty() {
        let mut it = version.split('.');
        let want_major: u32 = it.next().and_then(|v| v.parse().ok()).ok_or_else(|| bad(format!("can't read the version in \"{name}\"")))?;
        let want_minor: u32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        if want_major != *major || want_minor > *minor {
            return Err(bad(format!("this creation needs @potluck/{module} {version}, and this game has {major}.{minor}: update Potluck")));
        }
    }
    Ok(Some(found))
}

/// Runs one of the creation's own files for `require`, once.
pub(crate) fn own_file(lua: &Lua, files: &BTreeMap<String, String>, cache: &Table, name: &str) -> mlua::Result<Value> {
    let file = name.trim_start_matches("./");
    let file = if file.ends_with(".luau") { file.to_string() } else { format!("{file}.luau") };
    if let Some(v) = cache.get::<Option<Value>>(file.as_str())? {
        return Ok(v);
    }
    let src = files.get(&file).ok_or_else(|| bad(format!("there's no file called {file} in this creation")))?;
    let v: Value = lua.load(src.as_str()).set_name(format!("@{file}")).eval()?;
    let v = if v.is_nil() { Value::Boolean(true) } else { v };
    cache.set(file.as_str(), v.clone())?;
    Ok(v)
}

/// Sends what the creation prints to `log`, a line at a time.
pub(crate) fn print_to(lua: &Lua, log: impl Fn(String) + Send + 'static) -> mlua::Result<()> {
    lua.globals().set(
        "print",
        lua.create_function(move |lua, args: mlua::Variadic<Value>| {
            let line: Vec<String> = args.iter().map(|v| lua.coerce_string(v.clone()).ok().flatten().map(|s| s.to_string_lossy()).unwrap_or_else(|| format!("{v:?}"))).collect();
            log(line.join(" "));
            Ok(())
        })?,
    )
}

/// Creations load code only through require, from their own files, and
/// keep to their own environment.
pub(crate) fn lock_down(lua: &Lua) -> mlua::Result<()> {
    for name in ["loadstring", "getfenv", "setfenv", "collectgarbage", "newproxy"] {
        lua.globals().set(name, Value::Nil)?;
    }
    lua.sandbox(true)
}

/// A piece for `ui.show`, checked and tidied: None when the text is empty.
pub(crate) fn piece_of(id: &str, text: &str, opts: Option<Table>) -> mlua::Result<Option<Piece>> {
    if id.is_empty() || id.chars().count() > 32 {
        return Err(bad("a piece's id is 1 to 32 letters"));
    }
    let at = match &opts {
        Some(o) => o.get::<Option<String>>("at")?.unwrap_or_else(|| "right".into()),
        None => "right".into(),
    };
    if !PLACES.contains(&at.as_str()) {
        return Err(bad(format!("a piece can go at: {}", PLACES.join(", "))));
    }
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    Ok((!text.is_empty()).then_some(Piece { text, at, meter: None, icon: None, food: None }))
}

/// The hunger bar for `ui.food`: food points and saturation (0 to 20), nil
/// takes it away.
pub(crate) fn food_of(food: Option<f64>, saturation: Option<f64>) -> mlua::Result<Option<Piece>> {
    let Some(f) = food else { return Ok(None) };
    let s = saturation.unwrap_or(0.0);
    if !f.is_finite() || !s.is_finite() || !(0.0..=20.0).contains(&f) || !(0.0..=20.0).contains(&s) {
        return Err(bad("the food bar takes food and saturation from 0 to 20"));
    }
    Ok(Some(Piece { text: String::new(), at: FOOD.into(), meter: None, icon: None, food: Some((f as f32, s.min(f) as f32)) }))
}

/// A meter for `ui.meter`: how full (0 to 1, nil takes it away) and its colour.
pub(crate) fn meter_of(id: &str, value: Option<f64>, opts: Option<Table>) -> mlua::Result<Option<Piece>> {
    if id.is_empty() || id.chars().count() > 32 {
        return Err(bad("a meter's id is 1 to 32 letters"));
    }
    let Some(v) = value else { return Ok(None) };
    if !v.is_finite() {
        return Err(bad("a meter is a number from 0 to 1"));
    }
    let color = match opts.map(|o| o.get::<Option<String>>("color")).transpose()?.flatten() {
        Some(c) => parse_color(&c).ok_or_else(|| bad("a meter's color is \"#rrggbb\""))?.to_srgba().to_u8_array_no_alpha(),
        None => [224, 160, 64],
    };
    Ok(Some(Piece { text: String::new(), at: METER.into(), meter: Some((v.clamp(0.0, 1.0) as f32, color)), icon: None, food: None }))
}

/// An effect for `ui.effect`: a picture (a block's or an item's name) and
/// a line or two beside it; no text takes it away.
pub(crate) fn effect_of(id: &str, icon: &str, text: &str) -> mlua::Result<Option<Piece>> {
    if id.is_empty() || id.chars().count() > 32 {
        return Err(bad("an effect's id is 1 to 32 letters"));
    }
    if icon.is_empty() || icon.chars().count() > 40 {
        return Err(bad("an effect's picture is the name of a block or an item"));
    }
    // two short lines at most: its name, and how long it lasts
    let text: String = text.lines().take(2).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(24).collect::<String>()).collect::<Vec<_>>().join("\n");
    Ok((!text.is_empty()).then_some(Piece { text, at: EFFECT.into(), meter: None, icon: Some(icon.to_string()), food: None }))
}

/// (where, volume, pitch, caption) from `sound.play`'s options.
pub(crate) fn sound_options(opts: Option<Table>) -> mlua::Result<(Option<[f32; 3]>, f32, f32, Option<String>)> {
    let Some(o) = opts else { return Ok((None, 1.0, 1.0, None)) };
    let at = match o.get::<Value>("at")? {
        Value::Nil => None,
        // a creature (or a player, or anything with a position): where it is
        Value::Table(t) if t.raw_get::<Option<Value>>("position")?.is_some() => vec_of(&t.raw_get::<Value>("position")?),
        v => Some(vec_of(&v).ok_or_else(|| bad("a sound's at is a position or a creature"))?),
    };
    let volume = o.get::<Option<f32>>("volume")?.unwrap_or(1.0);
    let pitch = o.get::<Option<f32>>("pitch")?.unwrap_or(1.0);
    if !volume.is_finite() || !pitch.is_finite() {
        return Err(bad("a sound's volume and pitch are numbers"));
    }
    let caption = o.get::<Option<String>>("caption")?.map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(30).collect::<String>()).filter(|c| !c.is_empty());
    Ok((at.map(|p| p.to_array()), volume.clamp(0.0, 1.0), pitch.clamp(0.5, 2.0), caption))
}

pub fn parse_color(s: &str) -> Option<Color> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(Color::srgb_u8((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub(crate) fn spot(name: &str) -> Option<Vec3> {
    match name {
        "green" => Some(Vec3::new(world::GREEN.x + 0.5, world::GREEN_Y as f32 + 1.0, world::GREEN.z + 7.5)),
        "paddock" => Some(world::paddock()),
        "creek" => Some(world::creek()),
        "start" | "hill" => Some(Vec3::new(world::START.x + 0.5, 0.0, world::START.z + 0.5)),
        _ => None,
    }
}

/// `world.biome` (world 0.30): the kind of land the seed makes somewhere, by
/// a name that stays the same from one version to the next.
pub(crate) fn biome_id(b: world::wild::Biome) -> &'static str {
    use world::wild::Biome;
    match b {
        Biome::Home => "island",
        Biome::Sea => "sea",
        Biome::Beach => "beach",
        Biome::Meadow => "meadow",
        Biome::Forest => "forest",
        Biome::Birchwood => "birchwood",
        Biome::Pinewood => "pinewood",
        Biome::Snowfield => "snowfield",
        Biome::Desert => "desert",
        Biome::Savanna => "savanna",
        Biome::Marsh => "marsh",
        Biome::Mountain => "mountain",
        Biome::Maplewood => "maplewood",
        Biome::Redwoods => "redwoods",
        Biome::Badlands => "badlands",
        Biome::FlowerFields => "flower_fields",
        Biome::Heath => "heath",
        Biome::Rainforest => "rainforest",
        Biome::Swamp => "swamp",
        Biome::BlossomGrove => "blossom_grove",
        Biome::DeepOcean => "deep_ocean",
        Biome::CoralReef => "coral_reef",
        Biome::Glare => "glare",
        Biome::Gold => "gold",
        Biome::Gloaming => "gloaming",
        Biome::LongNight => "long_night",
    }
}

/// `world.kind`: what a block is made of. Client halves share it.
pub(crate) fn kind_of(name: &str) -> mlua::Result<&'static str> {
    if let Some(id) = blocks::by_name(name) {
        return Ok(crate::sound::material(id).name());
    }
    // things to hold go by their names, as the game's blocks do
    let t = items::by_name(name).ok_or_else(|| bad(format!("there's no block called \"{name}\"")))?;
    Ok(crate::sound::named(items::name(t)).name())
}

/// `world.drops`'s rule for `block`: `{ gives, count, level }`.
fn drop_rule(t: &Table, block: &str) -> mlua::Result<items::Drop> {
    for pair in t.pairs::<Value, Value>() {
        let (k, _) = pair?;
        let k = k.as_string().map(|s| s.to_string_lossy()).unwrap_or_default();
        if !["gives", "count", "level"].contains(&k.as_str()) {
            return Err(bad(format!("a drop has gives, count and level, not \"{k}\"")));
        }
    }
    let gives = match t.get::<Value>("gives")? {
        Value::Nil => blocks::by_name(block).map(items::of_block).unwrap_or(0),
        Value::Boolean(false) => 0,
        Value::String(s) => {
            let name = s.to_string_lossy();
            let t = carried_thing(&name)?;
            if !items::carriable(t) {
                return Err(bad(format!("players can't carry {name}")));
            }
            t
        }
        _ => return Err(bad("a drop's gives is the name of what breaking it gives, or false for nothing")),
    };
    let count = |v: Value| -> mlua::Result<u32> {
        let n = match v {
            Value::Integer(n) => n as f64,
            Value::Number(n) => n,
            _ => f64::NAN,
        };
        if n.fract() != 0.0 || !(0.0..=MAX_GIVE as f64).contains(&n) {
            return Err(bad(format!("a drop's count is a whole number from 0 to {MAX_GIVE}, or {{ least, most }}")));
        }
        Ok(n as u32)
    };
    let (least, most) = match t.get::<Value>("count")? {
        Value::Nil => (1, 1),
        Value::Table(r) => {
            let (a, b) = (count(r.get(1)?)?, count(r.get(2)?)?);
            if a > b {
                return Err(bad("a drop's count { least, most } needs least no more than most"));
            }
            (a, b)
        }
        v => {
            let n = count(v)?;
            (n, n)
        }
    };
    let level = match t.get::<Value>("level")? {
        Value::Nil => 0,
        Value::Integer(n) if (0..=items::MAX_LEVEL as i64).contains(&i64::from(n)) => n as u8,
        Value::Number(n) if n.fract() == 0.0 && (0.0..=items::MAX_LEVEL as f64).contains(&n) => n as u8,
        _ => return Err(bad(format!("a drop's level is a whole number from 0 to {}", items::MAX_LEVEL))),
    };
    Ok(items::Drop { gives: if most == 0 { 0 } else { gives }, least, most, level })
}

/// `world.find_block`: the middle of the nearest block of that name within
/// `radius` (up to 16) of `p`, or nil. Client halves share it.
pub(crate) fn find_block(voxels: &Voxels, p: &Value, radius: f32, name: &str) -> mlua::Result<Option<Value>> {
    let p = vec_of(p).ok_or_else(|| bad("world.find_block needs a position"))?.floor().as_ivec3();
    let id = blocks::by_name(name).ok_or_else(|| bad(format!("there's no block called \"{name}\"")))?;
    let r = radius.clamp(0.0, 16.0) as i32;
    let mut best: Option<(i32, IVec3)> = None;
    for y in -r..=r {
        for z in -r..=r {
            for x in -r..=r {
                let q = p + IVec3::new(x, y, z);
                if blocks::base(voxels.at(q)) == id {
                    let d = x * x + y * y + z * z;
                    if best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, q));
                    }
                }
            }
        }
    }
    Ok(best.map(|(_, q)| vector(q.as_vec3() + Vec3::splat(0.5))))
}

pub(crate) fn player_table(lua: &Lua, p: &PlayerInfo) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("id", p.id)?;
    t.set("name", p.name.clone())?;
    t.set("position", vector(p.pos))?;
    Ok(t)
}

/// A Luau value as Luau would write it, kept short: for the dev bridge.
pub(crate) fn show(v: &Value) -> String {
    fn go(v: &Value, depth: u32, out: &mut String) {
        if out.len() > 2000 {
            return;
        }
        match v {
            Value::Nil => out.push_str("nil"),
            Value::Boolean(b) => out.push_str(&b.to_string()),
            Value::Integer(i) => out.push_str(&i.to_string()),
            Value::Number(n) => out.push_str(&n.to_string()),
            Value::String(s) => out.push_str(&format!("{:?}", s.to_string_lossy())),
            Value::Vector(v) => out.push_str(&format!("vector({}, {}, {})", v.x(), v.y(), v.z())),
            Value::Table(t) if depth < 4 => {
                out.push('{');
                let mut first = true;
                let n = t.raw_len();
                for i in 1..=n {
                    if !first {
                        out.push_str(", ");
                    }
                    first = false;
                    go(&t.raw_get::<Value>(i).unwrap_or(Value::Nil), depth + 1, out);
                }
                for (k, val) in t.pairs::<Value, Value>().flatten() {
                    if matches!(k, Value::Integer(i) if i >= 1 && i as usize <= n) {
                        continue;
                    }
                    if !first {
                        out.push_str(", ");
                    }
                    first = false;
                    match &k {
                        Value::String(s) => out.push_str(&s.to_string_lossy()),
                        other => {
                            out.push('[');
                            go(other, depth + 1, out);
                            out.push(']');
                        }
                    }
                    out.push_str(" = ");
                    go(&val, depth + 1, out);
                }
                out.push('}');
            }
            Value::Table(_) => out.push_str("{...}"),
            Value::Function(_) => out.push_str("function"),
            other => out.push_str(other.type_name()),
        }
    }
    let mut out = String::new();
    go(v, 0, &mut out);
    if out.len() > 2000 {
        let cut = (0..=2000).rev().find(|&i| out.is_char_boundary(i)).unwrap_or(0);
        out.truncate(cut);
        out.push_str(" ...");
    }
    out
}

/// Copies a creature's own fields out of the sandbox, to keep across a reload.
pub(crate) fn to_json(v: &Value, depth: u32) -> Option<serde_json::Value> {
    use serde_json::Value as J;
    if depth > 6 {
        return None;
    }
    Some(match v {
        Value::Nil => J::Null,
        Value::Boolean(b) => J::Bool(*b),
        Value::Integer(i) => J::from(*i),
        Value::Number(n) => serde_json::Number::from_f64(*n).map(J::Number)?,
        Value::String(s) => J::String(s.to_str().ok()?.to_string()),
        Value::Vector(v) => serde_json::json!({ "__vector": [v.x(), v.y(), v.z()] }),
        Value::Table(t) => {
            let mut m = serde_json::Map::new();
            for (k, val) in t.pairs::<Value, Value>().flatten() {
                let key = match &k {
                    Value::String(s) => s.to_str().ok()?.to_string(),
                    Value::Integer(i) => format!("#{i}"),
                    Value::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("#{}", *n as i64),
                    _ => continue,
                };
                if let Some(j) = to_json(&val, depth + 1) {
                    m.insert(key, j);
                }
            }
            J::Object(m)
        }
        _ => return None,
    })
}

pub(crate) fn from_json(lua: &Lua, j: &serde_json::Value) -> mlua::Result<Value> {
    use serde_json::Value as J;
    Ok(match j {
        J::Null => Value::Nil,
        J::Bool(b) => Value::Boolean(*b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        J::String(s) => Value::String(lua.create_string(s)?),
        J::Array(_) => Value::Nil,
        J::Object(m) => {
            if let Some(J::Array(a)) = m.get("__vector") {
                let f = |i: usize| a.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                return Ok(vector(Vec3::new(f(0), f(1), f(2))));
            }
            let t = lua.create_table()?;
            for (k, v) in m {
                if let Some(i) = k.strip_prefix('#').and_then(|i| i.parse::<i64>().ok()) {
                    t.set(i, from_json(lua, v)?)?;
                } else {
                    t.set(k.as_str(), from_json(lua, v)?)?;
                }
            }
            Value::Table(t)
        }
    })
}

const RESERVED: &[&str] = &["id", "position", "rider", "kind"];

/// A part's `texture` from `world.model`: which model, texture and
/// rectangles, and how far its colour is from the model's, as a tint.
fn painted(t: &Table, color: Color) -> mlua::Result<crate::creatures::Painted> {
    let file: String = t.get::<Option<String>>("file")?.ok_or_else(|| bad("a part's texture needs the model's file"))?;
    let own = t.get::<Option<String>>("color")?.and_then(|c| parse_color(&c)).unwrap_or(color).to_srgba();
    let now = color.to_srgba();
    let tint = |a: f32, b: f32| if b < 0.02 { a.max(0.02) / 0.02 } else { a / b }.clamp(0.0, 4.0);
    let mut faces = [None; 6];
    if let Some(fs) = t.get::<Option<Table>>("faces")? {
        for (i, name) in crate::creatures::FACES.iter().enumerate() {
            if let Some(r) = fs.get::<Option<Vec<f32>>>(*name)? {
                if r.len() == 4 {
                    faces[i] = Some([r[0], r[1], r[2], r[3]].map(|x| x.clamp(0.0, 1.0)));
                }
            }
        }
    }
    Ok(crate::creatures::Painted {
        file,
        texture: t.get::<Option<u32>>("index")?.unwrap_or(0),
        faces,
        tint: [tint(now.red, own.red), tint(now.green, own.green), tint(now.blue, own.blue)],
        stamp: t.get::<Option<u32>>("stamp")?.unwrap_or(0),
    })
}

/// `world.model(file, scale)`: a Blockbench model in the creation's folder as
/// a body, the same list of boxes `world.creature`'s `body` takes, so code can
/// change it before using it. What was left out goes to the log.
fn model_body(lua: &Lua, models: &BTreeMap<String, String>, file: &str, scale: f32) -> mlua::Result<Table> {
    let file = file.trim_start_matches("./");
    if !file.ends_with(".bbmodel") {
        return Err(bad(format!("world.model reads Blockbench models (.bbmodel), not {file}")));
    }
    let text = models.get(file).ok_or_else(|| bad(format!("there's no file called {file} in this creation")))?;
    let (parts, notes) = crate::model::read(file, text, scale).map_err(bad)?;
    if !notes.is_empty() {
        let print: mlua::Function = lua.globals().get("print")?;
        for n in notes {
            print.call::<()>(n)?;
        }
    }
    let stamp = crate::model::stamp(text);
    let body = lua.create_table()?;
    for p in parts {
        let t = lua.create_table()?;
        t.set(1, p.name)?;
        t.set("size", vector(p.size))?;
        t.set("at", vector(p.at))?;
        let color = format!("#{:02x}{:02x}{:02x}", p.color[0], p.color[1], p.color[2]);
        t.set("color", color.as_str())?;
        // where its picture is in the model, for the games that draw it
        if let Some((index, faces)) = p.picture {
            let pic = lua.create_table()?;
            pic.set("file", file)?;
            pic.set("index", index)?;
            pic.set("color", color.as_str())?;
            pic.set("stamp", stamp)?;
            let fs = lua.create_table()?;
            for (name, rect) in crate::creatures::FACES.iter().zip(faces) {
                if let Some(r) = rect {
                    fs.set(*name, lua.create_sequence_from(r)?)?;
                }
            }
            pic.set("faces", fs)?;
            t.set("texture", pic)?;
        }
        for (key, on) in [("head", p.head), ("leg", p.leg), ("glow", p.glow)] {
            if on {
                t.set(key, true)?;
            }
        }
        body.push(t)?;
    }
    Ok(body)
}

/// The boxes of something to carry (`world.carry`): a body as a creature's,
/// of which only each box's size, place and color show.
fn carry_boxes(body: &Table) -> mlua::Result<Vec<crate::held::CarryBox>> {
    let mut boxes = Vec::new();
    for part in body.sequence_values::<Table>() {
        let part = part?;
        let size = vec_of(&part.get::<Value>("size")?).unwrap_or(Vec3::splat(0.5)).clamp(Vec3::splat(0.02), Vec3::splat(6.0));
        let at = vec_of(&part.get::<Value>("at")?).unwrap_or(Vec3::ZERO).clamp(Vec3::splat(-8.0), Vec3::splat(8.0));
        let color = part.get::<Option<String>>("color")?.and_then(|c| parse_color(&c)).unwrap_or(Color::srgb(0.6, 0.6, 0.6));
        boxes.push(crate::held::CarryBox { size: size.to_array(), at: at.to_array(), color: color.to_srgba().to_f32_array_no_alpha() });
        if boxes.len() >= crate::held::CARRY_BOXES {
            break;
        }
    }
    if boxes.is_empty() {
        return Err(bad("world.carry: there's nothing to carry in an empty body (nil puts it down)"));
    }
    Ok(boxes)
}

fn parse_kind(def: &Table, own: &crate::sound::Own) -> mlua::Result<KindDef> {
    let name: String = def.get::<Option<String>>("name")?.ok_or_else(|| bad("a creature needs a name"))?;
    let mut parts = Vec::new();
    if let Some(body) = def.get::<Option<Table>>("body")? {
        for part in body.sequence_values::<Table>() {
            let part = part?;
            let pname: String = part.get::<Option<String>>(1)?.or(part.get::<Option<String>>("name")?).unwrap_or_else(|| "part".into());
            let size = vec_of(&part.get::<Value>("size")?).unwrap_or(Vec3::splat(0.5)).clamp(Vec3::splat(0.02), Vec3::splat(6.0));
            let at = vec_of(&part.get::<Value>("at")?).unwrap_or(Vec3::ZERO).clamp(Vec3::splat(-8.0), Vec3::splat(8.0));
            let color = part.get::<Option<String>>("color")?.and_then(|c| parse_color(&c)).unwrap_or(Color::srgb(0.6, 0.6, 0.6));
            // a part that gives light glows too (world 0.27)
            let light = part.get::<Option<f32>>("light")?.unwrap_or(0.0);
            if !(0.0..=1.0).contains(&light) {
                return Err(bad(format!("{name}'s {pname} has light = {light}: a part's light is 0 to 1, 1 as bright as a lantern")));
            }
            let flame = part.get::<Option<bool>>("flame")?.unwrap_or(false);
            let glow = part.get::<Option<bool>>("glow")?.unwrap_or(false) || light > 0.0 || flame;
            let paint = match part.get::<Option<Table>>("texture")? {
                Some(t) => Some(Box::new(painted(&t, color)?)),
                None => None,
            };
            parts.push(Part {
                paint,
                name: pname,
                size,
                at,
                color: color.to_srgba().to_f32_array_no_alpha(),
                leg: part.get::<Option<bool>>("leg")?.unwrap_or(false),
                head: part.get::<Option<bool>>("head")?.unwrap_or(false),
                glow,
                light,
                flame,
            });
            if parts.len() >= crate::model::MAX_PARTS {
                break;
            }
        }
    }
    // the box it collides with: given, or round the body
    let half = match vec_of(&def.get::<Value>("size")?) {
        Some(s) => Vec3::new(s.x / 2.0, s.y, s.z / 2.0),
        None => {
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for p in &parts {
                lo = lo.min(p.at - p.size / 2.0);
                hi = hi.max(p.at + p.size / 2.0);
            }
            if parts.is_empty() {
                Vec3::new(0.4, 1.0, 0.4)
            } else {
                // as wide as it stands (its legs, or its body across its
                // narrower side), not as long as it reaches: the box doesn't
                // turn, and one as long as a pup would rest on the block
                // beside it and hold it up in the air
                let w = (hi.x - lo.x).max(hi.z - lo.z).min(2.8) / 2.0 * 0.85;
                let reach = |a: Vec3, b: Vec3| Vec2::new(a.x.abs().max(b.x.abs()), a.z.abs().max(b.z.abs()));
                let body = reach(lo, hi);
                let legs = parts.iter().filter(|p| p.leg).map(|p| reach(p.at - p.size / 2.0, p.at + p.size / 2.0)).fold(Vec2::ZERO, Vec2::max);
                let w = w.min(body.min_element().max((legs.x + legs.y) / 2.0));
                Vec3::new(w, hi.y.clamp(0.3, 4.0), w)
            }
        }
    };
    let half = half.clamp(Vec3::new(0.1, 0.2, 0.1), Vec3::new(1.5, 4.0, 1.5));
    let home_here = matches!(def.get::<Value>("home")?, Value::String(s) if s.to_str().is_ok_and(|s| s == "here"));
    let home = match def.get::<Value>("home")? {
        _ if home_here => spot("green").unwrap(),
        Value::String(s) => spot(&s.to_str()?).ok_or_else(|| bad(format!("no spot called \"{}\" (try \"green\", \"paddock\", \"creek\", \"start\" or \"here\")", s.to_str().map(|s| s.to_string()).unwrap_or_default())))?,
        v => vec_of(&v).unwrap_or_else(|| spot("green").unwrap()),
    };
    let floats = def.get::<Option<bool>>("floats")?.unwrap_or(false);
    if def.get::<Option<bool>>("flies")?.unwrap_or(false) && (floats || def.get::<Option<bool>>("swims")?.unwrap_or(false)) {
        return Err(bad(format!("{name} flies or swims, not both")));
    }
    let (hitch_front, hitch_back) = match def.get::<Option<Table>>("hitch")? {
        Some(t) => {
            let pt = |k: &str| -> mlua::Result<Option<f32>> {
                Ok(t.get::<Option<f32>>(k)?.filter(|v| v.is_finite()).map(|v| v.clamp(-6.0, 6.0)))
            };
            (pt("front")?, pt("back")?)
        }
        None => (None, None),
    };
    Ok(KindDef {
        hitch_front,
        hitch_back,
        name,
        half,
        speed: def.get::<Option<f32>>("speed")?.unwrap_or(2.0).clamp(0.0, 20.0),
        rideable: def.get::<Option<bool>>("rideable")?.unwrap_or(false),
        seat: def.get::<Option<f32>>("seat")?.unwrap_or(half.y).clamp(0.2, 5.0),
        flies: def.get::<Option<bool>>("flies")?.unwrap_or(false),
        swims: floats || def.get::<Option<bool>>("swims")?.unwrap_or(false),
        floats,
        paddles: def.get::<Option<bool>>("paddles")?.unwrap_or(false) && !floats,
        wades: def.get::<Option<bool>>("wades")?.unwrap_or(false),
        steer: def.get::<Option<bool>>("steer")?.unwrap_or(true),
        doors: def.get::<Option<bool>>("doors")?.unwrap_or(false),
        clip: def.get::<Option<String>>("clip")?.filter(|c| !c.is_empty()).map(|c| c.chars().take(20).collect()),
        count: def.get::<Option<u32>>("count")?.unwrap_or(1).min(32),
        home,
        home_here,
        parts,
        behaviours: match def.get::<Option<Table>>("behaviors")? {
            Some(t) => Some(crate::behaviours::parse(&t, own)?),
            None => None,
        },
    })
}

fn parse_knobs(lua: &Lua, spec: &Table, saved: &BTreeMap<String, KnobValue>, out: &mut Vec<Knob>) -> mlua::Result<Table> {
    let values = lua.create_table()?;
    for pair in spec.pairs::<String, Table>() {
        let (key, t) = pair?;
        let first: Value = t.get(1)?;
        let label = t.get::<Option<String>>("label")?.unwrap_or_else(|| key.clone());
        let order = t.get::<Option<i64>>("order")?.unwrap_or(0);
        let (mut value, min, max) = match &first {
            Value::Integer(i) => (KnobValue::Number(*i as f64), t.get::<Option<f64>>("min")?.unwrap_or(0.0), t.get::<Option<f64>>("max")?.unwrap_or(10.0)),
            Value::Number(n) => (KnobValue::Number(*n), t.get::<Option<f64>>("min")?.unwrap_or(0.0), t.get::<Option<f64>>("max")?.unwrap_or(10.0)),
            Value::Boolean(b) => (KnobValue::Toggle(*b), 0.0, 1.0),
            Value::String(s) if parse_color(&s.to_str()?).is_some() => (KnobValue::Color(s.to_str()?.to_string()), 0.0, 0.0),
            _ => return Err(bad(format!("knob \"{key}\" needs a number, true or false, or a color like \"#4f7a3a\" first"))),
        };
        if let Some(s) = saved.get(&key) {
            if std::mem::discriminant(s) == std::mem::discriminant(&value) {
                value = s.clone();
            }
        }
        if let KnobValue::Number(n) = &mut value {
            *n = n.clamp(min.min(max), max.max(min));
        }
        match &value {
            KnobValue::Number(n) => values.set(key.as_str(), *n)?,
            KnobValue::Toggle(b) => values.set(key.as_str(), *b)?,
            KnobValue::Color(c) => values.set(key.as_str(), c.as_str())?,
        }
        out.push(Knob { key, label, value, min, max, order });
    }
    out.sort_by(|a, b| a.order.cmp(&b.order).then(a.key.cmp(&b.key)));
    Ok(values)
}

/// A creature's table, which finds its handlers and methods in its kind's.
fn creature_table(lua: &Lua, kind: &Table, id: u64) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let mt = lua.create_table()?;
    mt.set("__index", kind.clone())?;
    t.set_metatable(Some(mt))?;
    t.raw_set("id", id)?;
    Ok(t)
}

/// Where a creature is now and who's on it, in its table.
fn fill_creature(lua: &Lua, t: &Table, b: &Body, players: &[PlayerInfo]) -> mlua::Result<()> {
    t.raw_set("position", vector(b.pos))?;
    t.raw_set("kind", b.kind.as_str())?;
    t.raw_set("facing", vector(Quat::from_rotation_y(b.yaw) * Vec3::NEG_Z))?;
    let rider = match b.rider.and_then(|r| players.iter().find(|p| p.id == r)) {
        Some(p) => Value::Table(player_table(lua, p)?),
        None => Value::Nil,
    };
    t.raw_set("rider", rider)
}

impl Vm {
    /// Starts a creation in a new sandbox. An error leaves no VM, and the
    /// caller keeps the last good one running.
    pub fn load(creation: &Creation, saved: &BTreeMap<String, KnobValue>, shared: Arc<Mutex<GameShared>>) -> Result<Vm, String> {
        // what it uses is read in sandboxes of their own, thrown away after:
        // their code never runs in this world, and theirs aren't followed
        let mut borrowed = BTreeMap::new();
        for (name, used) in crate::uses::resolve(creation)? {
            let vm = Vm::load_with(&used, &used.knobs, Default::default(), Default::default(), true).map_err(|e| format!("{} ({name}) didn't load: {e}", used.manifest.name))?;
            borrowed.insert(name, vm.shapes);
        }
        Vm::load_with(creation, saved, shared, borrowed, false)
    }

    fn load_with(creation: &Creation, saved: &BTreeMap<String, KnobValue>, shared: Arc<Mutex<GameShared>>, borrowed: BTreeMap<String, BTreeMap<String, serde_json::Value>>, borrowing: bool) -> Result<Vm, String> {
        let started = Instant::now();
        let lua = Lua::new();
        lua.set_memory_limit(MEMORY_LIMIT).map_err(|e| e.to_string())?;
        let deadline = Arc::new(Mutex::new(Slice::new(LOAD_BUDGET)));
        let d = deadline.clone();
        lua.set_interrupt(move |_| {
            if d.lock().unwrap().over() {
                return Err(bad(format!("{TOO_LONG} (is there a loop that never ends?)")));
            }
            Ok(VmState::Continue)
        });
        let own = crate::sound::Own::of(&creation.id, &creation.manifest.sounds)?;
        // a mistake in what it does to the screen is told here, as one in a sound is
        potluck_hud::Def::read(&creation.manifest.hud)?;
        let tunes = potluck_hud::tunes::read(&creation.manifest.tunes)?;
        crate::shop::read(&creation.manifest.products, &creation.manifest.pictures)?;
        if creation.manifest.pictures.len() > potluck_hud::MAX_PICTURES {
            return Err(format!("a creation has at most {} [pictures]", potluck_hud::MAX_PICTURES));
        }
        for (name, v) in &creation.manifest.pictures {
            potluck_hud::Picture::read(name, v)?;
        }
        let state = Arc::new(Mutex::new(LoadState { saved: saved.clone(), ..default() }));
        let waiting = Arc::new(Mutex::new(Waiting { sound_budget: SOUNDS_A_SECOND, note_budget: NOTES_A_SECOND, strike_budget: crate::sky::STRIKES_AT_ONCE, ..default() }));
        let setup = || -> mlua::Result<(Table, Table, Table, Table, Table, Table, Table)> {
            let world = lua.create_table()?;
            let game = lua.create_table()?;
            let base = lua.create_table()?;
            let base_mt = lua.create_table()?;
            base_mt.set("__index", base.clone())?;
            // world 0.11: Blockbench models as bodies
            let models: Arc<BTreeMap<String, String>> = Arc::new(creation.files.iter().filter(|(n, _)| n.ends_with(".bbmodel")).map(|(n, t)| (n.clone(), t.clone())).collect());
            {
                let models = models.clone();
                world.set("model", lua.create_function(move |lua, (file, scale): (String, Option<f32>)| model_body(lua, &models, &file, scale.unwrap_or(1.0)))?)?;
            }
            // world.creature: define a kind of creature
            {
                let st = state.clone();
                let base_mt = base_mt.clone();
                let own = own.clone();
                let models = models.clone();
                world.set(
                    "creature",
                    lua.create_function(move |lua, def: Table| {
                        // body = "frog.bbmodel" is short for world.model("frog.bbmodel")
                        if let Value::String(file) = def.get::<Value>("body")? {
                            let body = model_body(lua, &models, &file.to_str()?, 1.0)?;
                            def.set("body", body)?;
                        }
                        // read for its looks alone, what it does by itself may name things that aren't here
                        if borrowing {
                            def.set("behaviors", Value::Nil)?;
                        }
                        let kind = parse_kind(&def, &own)?;
                        def.set_metatable(Some(base_mt.clone()))?;
                        let mut s = st.lock().unwrap();
                        if s.kinds.iter().any(|(k, _)| k.name == kind.name) {
                            return Err(bad(format!("there's already a creature called \"{}\"", kind.name)));
                        }
                        if s.kinds.len() >= 28 {
                            return Err(bad("a creation can define at most 28 creatures"));
                        }
                        let mut shape = serde_json::Map::new();
                        for field in BORROWED {
                            if let Some(v) = to_json(&def.raw_get::<Value>(field)?, 0).filter(|v| !v.is_null()) {
                                shape.insert(field.to_string(), v);
                            }
                        }
                        s.shapes.insert(kind.name.clone(), serde_json::Value::Object(shape));
                        s.kinds.push((kind, Some(def.clone())));
                        Ok(def)
                    })?,
                )?;
            }
            // world 0.50: a creature of a creation it uses, to make its own from
            {
                let borrowed = borrowed.clone();
                world.set(
                    "borrow",
                    lua.create_function(move |lua, (name, kind): (String, String)| {
                        let theirs = borrowed.get(&name).ok_or_else(|| bad(format!("there's no \"{name}\" under [uses] in potluck.toml")))?;
                        let shape = theirs.get(&kind).ok_or_else(|| {
                            let has = theirs.keys().cloned().collect::<Vec<_>>().join(", ");
                            bad(format!("{name} has no creature called \"{kind}\" (it has: {has})"))
                        })?;
                        let Value::Table(def) = from_json(lua, shape)? else { return Err(bad("that creature can't be borrowed")) };
                        def.set("count", 0)?;
                        Ok(def)
                    })?,
                )?;
            }
            world.set("spot", lua.create_function(|_, name: String| Ok(spot(&name).map(vector)))?)?;
            // world 0.3: the blocks players carry
            {
                let sh = shared.clone();
                world.set(
                    "pockets",
                    lua.create_function(move |lua, player: Value| {
                        let pid = pid_of(&player)?;
                        let sh = sh.lock().unwrap();
                        let p = sh.pockets.get(&pid);
                        if p.is_some_and(|p| !p.survival) {
                            return Ok(Value::Nil);
                        }
                        let t = lua.create_table()?;
                        for (thing, n) in p.map(|p| p.slots.carried()).unwrap_or_default() {
                            t.set(items::name(thing), n)?;
                        }
                        Ok(Value::Table(t))
                    })?,
                )?;
                let sh = shared.clone();
                world.set(
                    "has",
                    lua.create_function(move |_, (player, name): (Value, String)| {
                        let pid = pid_of(&player)?;
                        let t = carried_thing(&name)?;
                        Ok(match sh.lock().unwrap().pockets.get(&pid) {
                            Some(p) if !p.survival => f64::INFINITY,
                            Some(p) => p.count(t) as f64,
                            None => 0.0,
                        })
                    })?,
                )?;
                let sh = shared.clone();
                world.set(
                    "take",
                    lua.create_function(move |_, (player, name, n): (Value, String, Option<f64>)| {
                        let pid = pid_of(&player)?;
                        let (t, n) = (carried_thing(&name)?, how_many(n)?);
                        Ok(match sh.lock().unwrap().pockets.get_mut(&pid) {
                            Some(p) if !p.survival => true,
                            Some(p) => p.take(t, n),
                            None => false,
                        })
                    })?,
                )?;
                let sh = shared.clone();
                world.set(
                    "give",
                    lua.create_function(
                        move |_, (player, name, n, opts): (Value, String, Option<f64>, Option<mlua::Table>)| {
                        let pid = pid_of(&player)?;
                        let (t, n) = (carried_thing(&name)?, how_many(n)?);
                            // world 0.43: `{ pockets = true }` skips the ground
                            let to_pockets = opts.and_then(|o| o.get::<Option<bool>>("pockets").ok().flatten()).unwrap_or(false);
                            let mut sh = sh.lock().unwrap();
                            // what a block gives, while its player's `block_broken`
                            // is heard, lands where it was
                            if let Some((who, at)) = sh.dropping.filter(|(who, _)| *who == pid && !to_pockets) {
                                if sh.pockets.get(&pid).is_some_and(|p| p.survival)
                                    && sh.loot_out.len() < 256
                                {
                                    let at = at.as_vec3() + Vec3::splat(0.5);
                                    let vel = crate::loot::pop(at, sh.loot_out.len());
                                    sh.loot_out.push(LootDrop {
                                        player: who,
                                        thing: t,
                                        count: n,
                                        at,
                                        vel,
                                        wait: crate::loot::BROKEN_WAIT,
                                    });
                                    return Ok(n);
                                }
                            }
                            Ok(match sh.pockets.get_mut(&pid) {
                            Some(p) if !p.survival => n,
                            Some(p) => p.give(t, n),
                            None => 0,
                        })
                        },
                    )?,
                )?;
            }
            // world 0.4: the time of day, and hurting and healing players
            {
                let sh = shared.clone();
                world.set(
                    "daytime",
                    lua.create_function(move |_, ()| Ok(sh.lock().unwrap().day.unwrap_or(crate::render::Clock::default().time)))?,
                )?;
                let sh = shared.clone();
                world.set(
                    "daylight",
                    lua.create_function(move |_, at: Option<Value>| {
                        // world 0.33: somewhere in the Long Dusk, its own
                        // standing sun's light
                        if let Some(p) = at.as_ref().and_then(vec_of).filter(|p| world::Place::at(*p) == world::Place::Dusk) {
                            return Ok(crate::render::Clock::at(world::dusk::sky_time(p.x)).daylight());
                        }
                        let time = sh.lock().unwrap().day.unwrap_or(crate::render::Clock::default().time);
                        Ok(crate::render::Clock::at(time).daylight())
                    })?,
                )?;
                // world 0.21: how dangerous the world is
                let sh = shared.clone();
                world.set("danger", lua.create_function(move |_, ()| Ok(sh.lock().unwrap().danger.as_str()))?)?;
                // world 0.54: whose time of year it is, by this computer's clock
                let sh = shared.clone();
                world.set("holiday", lua.create_function(move |lua, name: Option<String>| {
                    let on: Vec<String> = match &sh.lock().unwrap().holiday {
                        // a test may say it's an ordinary day
                        Some(h) => Some(h.clone()).into_iter().filter(|h| !h.is_empty()).collect(),
                        None => potluck_catalog::calendar::on(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)).into_iter().map(str::to_string).collect(),
                    };
                    match name {
                        Some(n) if !potluck_catalog::theme(&n).is_some_and(|t| t.1 == potluck_catalog::Sort::Holiday) => {
                            let all: Vec<&str> = potluck_catalog::THEMES.iter().filter(|t| t.2 == potluck_catalog::Sort::Holiday).map(|t| t.0).collect();
                            Err(mlua::Error::runtime(format!("\"{n}\" isn't a holiday: pick from {}", all.join(", "))))
                        }
                        Some(n) => Ok(mlua::Value::Boolean(on.contains(&n))),
                        None => on.first().map(|h| lua.create_string(h).map(mlua::Value::String)).unwrap_or(Ok(mlua::Value::Nil)),
                    }
                })?)?;
                // world 0.28: what the world allows
                let sh = shared.clone();
                world.set(
                    "rule",
                    lua.create_function(move |_, name: String| {
                        sh.lock().unwrap().rules.get(&name).ok_or_else(|| bad(format!("world.rule knows {}, not \"{name}\"", WorldRules::NAMES.join(", "))))
                    })?,
                )?;
                // world 0.29: what a creation's station makes, for the item guide
                let me = creation.id.clone();
                world.set(
                    "recipes",
                    lua.create_function(move |_, (station, rows, opts): (String, Table, Option<Table>)| {
                        if station.is_empty() || station.chars().count() > 24 {
                            return Err(bad("a station's name is 1 to 24 letters, like \"Table\""));
                        }
                        // world 0.42: a station with a `block` is a crafting grid opened by using that block
                        let block: String = match &opts {
                            Some(o) => o.get::<Option<String>>("block")?.unwrap_or_default().chars().take(40).collect(),
                            None => String::new(),
                        };
                        let mut out = vec![];
                        for r in rows.sequence_values::<Table>() {
                            let r = r.map_err(|_| bad("world.recipes takes a list of recipes, like { give = \"Planks\", n = 4, want = { [\"Oak log\"] = 1 } }"))?;
                            let give: String = r.get("give").map_err(|_| bad("a recipe needs a give, the name of what it makes"))?;
                            let n = r.get::<Option<f64>>("n")?.unwrap_or(1.0);
                            if n.fract() != 0.0 || !(1.0..=MAX_GIVE as f64).contains(&n) {
                                return Err(bad(format!("a recipe makes a whole number of things from 1 to {MAX_GIVE}")));
                            }
                            let mut want = vec![];
                            if let Some(w) = r.get::<Option<Table>>("want")? {
                                for pair in w.pairs::<String, f64>() {
                                    let (name, k) = pair.map_err(|_| bad("a recipe's want is the things it takes by name, like { Planks = 6 }"))?;
                                    if k.fract() != 0.0 || !(1.0..=MAX_GIVE as f64).contains(&k) {
                                        return Err(bad("a recipe takes a whole number of each thing"));
                                    }
                                    want.push((name, k as u32));
                                }
                            }
                            // world 0.42: a shape is rows of letters (a space is an empty square) and a key from letters to names
                            let mut shape: Vec<Vec<String>> = vec![];
                            if let Some(lines) = r.get::<Option<Table>>("shape")? {
                                let key: Table = r.get::<Option<Table>>("key")?.ok_or_else(|| bad("a recipe with a shape needs a key from its letters to names, like key = { P = \"Planks\" }"))?;
                                for line in lines.sequence_values::<String>() {
                                    let line = line.map_err(|_| bad("a recipe's shape is a list of rows, like { \"PP\", \"PP\" }"))?;
                                    let mut row = vec![];
                                    for ch in line.chars() {
                                        if ch == ' ' || ch == '.' {
                                            row.push(String::new());
                                        } else {
                                            let name: String = key.get::<Option<String>>(ch.to_string())?.ok_or_else(|| bad(format!("a recipe's shape uses {ch}, which its key doesn't name")))?;
                                            row.push(name);
                                        }
                                    }
                                    shape.push(row);
                                }
                                if shape.is_empty() || shape.len() > 3 || shape.iter().any(|r| r.len() > 3) {
                                    return Err(bad("a recipe's shape is at most 3 rows of 3 squares"));
                                }
                                // a square grid of squares, trimmed of empty edges
                                let w = shape.iter().map(|r| r.len()).max().unwrap_or(0);
                                for r in shape.iter_mut() {
                                    r.resize(w, String::new());
                                }
                                while shape.first().is_some_and(|r| r.iter().all(|c| c.is_empty())) {
                                    shape.remove(0);
                                }
                                while shape.last().is_some_and(|r| r.iter().all(|c| c.is_empty())) {
                                    shape.pop();
                                }
                                while !shape.is_empty() && shape.iter().all(|r| r.first().is_some_and(|c| c.is_empty())) {
                                    shape.iter_mut().for_each(|r| {
                                        r.remove(0);
                                    });
                                }
                                while !shape.is_empty() && shape.iter().all(|r| r.last().is_some_and(|c| c.is_empty())) {
                                    shape.iter_mut().for_each(|r| {
                                        r.pop();
                                    });
                                }
                                if shape.is_empty() {
                                    return Err(bad("a recipe's shape has to have something in it"));
                                }
                                // what it takes is what's in the shape
                                want = vec![];
                                for name in shape.iter().flatten().filter(|c| !c.is_empty()) {
                                    match want.iter_mut().find(|(k, _): &&mut (String, u32)| k == name) {
                                        Some(e) => e.1 += 1,
                                        None => want.push((name.clone(), 1)),
                                    }
                                }
                            }
                            want.sort();
                            want.truncate(crate::recipes::MAX_WANT);
                            let note: String = r.get::<Option<String>>("note")?.unwrap_or_default().chars().take(60).collect();
                            let exact = r.get::<Option<bool>>("cut")?.unwrap_or(false);
                            let hand = r.get::<Option<bool>>("hand")?.unwrap_or(false);
                            out.push(crate::recipes::Row { give, n: n as u32, want, note, shape, exact, hand });
                            if out.len() >= crate::recipes::MAX_ROWS {
                                break;
                            }
                        }
                        crate::recipes::set_at(&me, &station, out, &block);
                        Ok(())
                    })?,
                )?;
                // world 0.36: goals, listed and then handed out
                {
                    let me = creation.id.clone();
                    world.set(
                        "goals",
                        lua.create_function(move |_, list: Table| {
                            use crate::goals::{Goal, MAX_GOALS, MAX_GROUP, MAX_TEXT, MAX_TITLE, MAX_XP};
                            let mut out: Vec<Goal> = vec![];
                            for g in list.sequence_values::<Table>() {
                                let g = g.map_err(|_| bad("world.goals takes a list of goals, like { id = \"first_ore\", title = \"Ore\", text = \"Dig some ore.\" }"))?;
                                let id: String = g.get("id").map_err(|_| bad("a goal needs an id, a short name of its own"))?;
                                if id.is_empty() || id.chars().count() > 40 || id.contains('/') {
                                    return Err(bad("a goal's id is 1 to 40 letters, with no slash"));
                                }
                                if out.iter().any(|o| o.id == id) {
                                    return Err(bad(format!("two goals are called {id}")));
                                }
                                let title: String = g.get("title").map_err(|_| bad("a goal needs a title"))?;
                                let cut = |s: String, n: usize| s.chars().take(n).collect::<String>();
                                let xp = g.get::<Option<f64>>("xp")?.unwrap_or(0.0);
                                if !xp.is_finite() || !(0.0..=MAX_XP as f64).contains(&xp) {
                                    return Err(bad(format!("a goal gives 0 to {MAX_XP} XP")));
                                }
                                // Where the story points (story mode, PROTOCOL 73):
                                // ground arrows lead a player with this goal open.
                                let at = match g.get::<Value>("at")? {
                                    Value::Nil => None,
                                    v => Some((vec_of(&v).ok_or_else(|| bad("a goal's at is a position"))?, 0.0)),
                                };
                                let spread = g.get::<Option<f64>>("spread")?.unwrap_or(0.0);
                                let at = at.map(|(p, _)| (p, spread.clamp(0.0, 8.0) as f32));
                                out.push(Goal {
                                    id,
                                    title: cut(title, MAX_TITLE),
                                    text: cut(g.get::<Option<String>>("text")?.unwrap_or_default(), MAX_TEXT),
                                    group: cut(g.get::<Option<String>>("group")?.unwrap_or_else(|| "Goals".into()), MAX_GROUP),
                                    after: g.get::<Option<String>>("after")?.unwrap_or_default(),
                                    xp: xp.floor() as u32,
                                    at,
                                });
                                if out.len() >= MAX_GOALS {
                                    break;
                                }
                            }
                            crate::goals::set(&me, out);
                            Ok(())
                        })?,
                    )?;
                    let (sh, me) = (shared.clone(), creation.id.clone());
                    world.set(
                        "achieve",
                        lua.create_function(move |_, (player, id): (Value, String)| {
                            let pid = pid_of(&player)?;
                            let Some(goal) = crate::goals::find(&crate::goals::key(&me, &id)) else {
                                return Err(bad(format!("{id} isn't one of this creation's goals: list it with world.goals first")));
                            };
                            let mut sh = sh.lock().unwrap();
                            let Some(name) = sh.names.get(&pid).cloned() else { return Ok(false) };
                            if !sh.store.goals.entry(name.clone()).or_default().insert(goal.key) {
                                return Ok(false);
                            }
                            sh.store.dirty = true;
                            sh.goals_changed.insert(pid);
                            // XP is for survival players, once for each goal
                            if goal.goal.xp > 0 && sh.pockets.get(&pid).is_some_and(|p| p.survival) {
                                let xp = sh.store.xp.entry(name).or_insert(0);
                                *xp = xp.saturating_add(goal.goal.xp);
                                sh.xp_changed.insert(pid);
                            }
                            Ok(true)
                        })?,
                    )?;
                    let (sh, me) = (shared.clone(), creation.id.clone());
                    world.set(
                        "achieved",
                        lua.create_function(move |_, (player, id): (Value, String)| {
                            let pid = pid_of(&player)?;
                            let sh = sh.lock().unwrap();
                            Ok(sh.names.get(&pid).and_then(|n| sh.store.goals.get(n)).is_some_and(|d| d.contains(&crate::goals::key(&me, &id))))
                        })?,
                    )?;
                }
                for (name, sign) in [("hurt", -1.0f32), ("heal", 1.0)] {
                    let sh = shared.clone();
                    world.set(
                        name,
                        lua.create_function(move |_, (player, n, opts): (Value, f64, Option<Table>)| {
                            let pid = pid_of(&player)?;
                            let n = health_amount(n)?;
                            // world 0.7: a hurt that stops at some health;
                            // 0.18: one armor doesn't keep off
                            let (down_to, guarded, from) = match opts {
                                Some(o) if sign < 0.0 => (
                                    down_to(o.get::<Option<f64>>("down_to")?)?,
                                    o.get::<Option<bool>>("guarded")?.unwrap_or(true),
                                    // world 0.45: where the blow came from
                                    o.get::<Option<Value>>("from")?.and_then(|v| vec_of(&v)).filter(|v| v.is_finite()),
                                ),
                                _ => (0.0, true, None),
                            };
                            let mut sh = sh.lock().unwrap();
                            // only survival players have health to lose
                            if !sh.pockets.get(&pid).is_some_and(|p| p.survival) {
                                return Ok(false);
                            }
                            // armor takes its share off hurts (`world.guard`)
                            let share = if sign < 0.0 && guarded { sh.guard.iter().filter(|(k, _)| k.0 == pid).map(|(_, g)| *g).product::<f32>() } else { 1.0 };
                            if n > 0.0 && sh.health.len() < 1024 {
                                sh.health.push((pid, sign * n * share, down_to));
                                if let Some(from) = from {
                                    sh.hurt_from.retain(|h| h.0 != pid);
                                    sh.hurt_from.push((pid, from));
                                }
                            }
                            Ok(true)
                        })?,
                    )?;
                }
            }
            // world 0.33: sending a player somewhere at once, through the
            // dark, as a waypoint does (mirrors to the Long Dusk and back)
            {
                let sh = shared.clone();
                world.set(
                    "send",
                    lua.create_function(move |_, (player, to, name, opts): (Value, Value, Option<String>, Option<Table>)| {
                        let pid = pid_of(&player)?;
                        let to = vec_of(&to).filter(|v| v.is_finite()).ok_or_else(|| bad("world.send needs a player and a position"))?;
                        if !(world::MIN_Y as f32..world::WY as f32).contains(&to.y) || to.x.abs() > world::BORDER as f32 || to.z.abs() > world::BORDER as f32 {
                            return Err(bad("world.send goes only to a spot inside the world"));
                        }
                        let name: String = name.unwrap_or_else(|| world::Place::at(to).name().to_string()).chars().take(40).collect();
                        let mut sh = sh.lock().unwrap();
                        if !sh.pockets.contains_key(&pid) {
                            return Ok(false);
                        }
                        // one trip a player at a time: the last one said wins
                        sh.sends.retain(|s| s.0 != pid);
                        // world 0.53: which way they look on arriving
                        let facing = opts.map(|o| o.get::<Value>("facing")).transpose()?.and_then(|v| vec_of(&v)).filter(|v| v.is_finite());
                        sh.sends.push((pid, to, name, facing));
                        Ok(true)
                    })?,
                )?;
            }
            // world 0.6: how fast players heal by themselves
            {
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    "healing",
                    lua.create_function(move |_, (player, rate): (Value, f64)| {
                        let pid = pid_of(&player)?;
                        if !rate.is_finite() || !(0.0..=MAX_HEALING).contains(&rate) {
                            return Err(bad("healing takes a number from 0 to 4 (1 is as usual)"));
                        }
                        let mut sh = sh.lock().unwrap();
                        // anyone whose game has said hello; it matters only in survival
                        if !sh.pockets.contains_key(&pid) {
                            return Ok(false);
                        }
                        let key = (pid, me.clone());
                        let before = sh.healing.get(&key).copied().unwrap_or(1.0);
                        if before != rate as f32 {
                            if rate == 1.0 {
                                sh.healing.remove(&key);
                            } else {
                                sh.healing.insert(key, rate as f32);
                            }
                            sh.healing_changed.insert(pid);
                        }
                        Ok(true)
                    })?,
                )?;
            }
            // world 0.38: absorption, health and exertion
            {
                let sh = shared.clone();
                world.set(
                    "absorb",
                    lua.create_function(move |_, (player, points, seconds): (Value, f64, Option<f64>)| {
                        let pid = pid_of(&player)?;
                        let seconds = seconds.unwrap_or(120.0);
                        if !points.is_finite() || !(0.0..=MAX_ABSORB).contains(&points) || !seconds.is_finite() || !(1.0..=MAX_ABSORB_SECONDS).contains(&seconds) {
                            return Err(bad(format!("absorb takes points from 0 to {MAX_ABSORB} (0 takes it away) and seconds from 1 to {MAX_ABSORB_SECONDS}")));
                        }
                        let mut sh = sh.lock().unwrap();
                        if !sh.pockets.contains_key(&pid) {
                            return Ok(false);
                        }
                        sh.absorbs.push((pid, points as f32, seconds as f32));
                        Ok(true)
                    })?,
                )?;
                let sh = shared.clone();
                world.set(
                    "health",
                    lua.create_function(move |_, player: Value| {
                        let pid = pid_of(&player)?;
                        Ok(sh.lock().unwrap().vitals.get(&pid).copied().map(|h| h as f64))
                    })?,
                )?;
                let sh = shared.clone();
                world.set(
                    "may_travel",
                    lua.create_function(move |_, player: Value| {
                        let pid = pid_of(&player)?;
                        let sh = sh.lock().unwrap();
                        Ok(!sh.no_travel || sh.travel_ops.contains(&pid))
                    })?,
                )?;
                let sh = shared.clone();
                world.set(
                    "effort",
                    lua.create_function(move |_, player: Value| {
                        let pid = pid_of(&player)?;
                        Ok(sh.lock().unwrap().effort.remove(&pid).unwrap_or(0.0) as f64)
                    })?,
                )?;
                // world 0.41: a creation's own work wears a player out too (a vein miner's)
                let sh = shared.clone();
                world.set(
                    "exert",
                    lua.create_function(move |_, (player, n): (Value, f64)| {
                        let pid = pid_of(&player)?;
                        if n.is_finite() && n > 0.0 {
                            let mut sh = sh.lock().unwrap();
                            let e = sh.effort.entry(pid).or_default();
                            *e = (*e + (n as f32).min(MAX_EFFORT_AT_ONCE)).min(MAX_EFFORT_KEPT);
                        }
                        Ok(())
                    })?,
                )?;
            }
            // world 0.18: how much of each hurt reaches a player (armor)
            {
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    "guard",
                    lua.create_function(move |_, (player, share): (Value, f64)| {
                        let pid = pid_of(&player)?;
                        if !share.is_finite() || !(0.0..=1.0).contains(&share) {
                            return Err(bad("guard takes a number from 0 to 1: how much of each hurt reaches them (1 is all of it)"));
                        }
                        let mut sh = sh.lock().unwrap();
                        if !sh.pockets.contains_key(&pid) {
                            return Ok(false);
                        }
                        let key = (pid, me.clone());
                        if share == 1.0 {
                            sh.guard.remove(&key);
                        } else {
                            sh.guard.insert(key, share as f32);
                        }
                        Ok(true)
                    })?,
                )?;
            }
            // world 0.24: what a player is seen wearing, for every game to draw
            {
                let sh = shared.clone();
                world.set(
                    "wear",
                    lua.create_function(move |_, (player, slot, thing): (Value, String, Option<String>)| {
                        let pid = pid_of(&player)?;
                        let i = WEAR_SLOTS.iter().position(|s| *s == slot).ok_or_else(|| bad(format!("world.wear: \"{slot}\" isn't a place to wear something ({})", WEAR_SLOTS.join(", "))))?;
                        let t = match &thing {
                            None => 0,
                            Some(name) => items::by_name(name).ok_or_else(|| bad(format!("world.wear: there's nothing called \"{name}\"")))?,
                        };
                        let mut sh = sh.lock().unwrap();
                        if !sh.pockets.contains_key(&pid) {
                            return Ok(false);
                        }
                        let w = sh.worn.entry(pid).or_default();
                        w[i] = t;
                        if *w == [0; 5] {
                            sh.worn.remove(&pid);
                        }
                        Ok(true)
                    })?,
                )?;
            }
            // world 0.25: items, the game's and those creations made
            {
                world.set(
                    "item",
                    lua.create_function(move |lua, name: String| {
                        let Some(t) = items::by_name(&name).filter(|t| items::is_item(*t)) else {
                            return Ok(Value::Nil);
                        };
                        let j = match crate::made::items::info(t) {
                            Some((v, _)) => v,
                            // the game's own: the base creations know what each is for
                            None => serde_json::json!({ "name": items::name(t), "stack": items::stack(t), "by": "game" }),
                        };
                        from_json(lua, &j)
                    })?,
                )?;
                world.set("items", lua.create_function(|_, ()| Ok(crate::made::items::names()))?)?;
            }
            // world 0.19: things that are always aimed, never used on what
            // they point at
            {
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    "carry",
                    lua.create_function({
                        let (sh, me) = (shared.clone(), creation.id.clone());
                        move |_, (player, body): (Value, Option<Table>)| {
                            let pid = pid_of(&player)?;
                            let boxes = body.map(|b| carry_boxes(&b)).transpose()?;
                            let mut sh = sh.lock().unwrap();
                            let changed = match boxes {
                                Some(b) => sh.carried.insert(pid, (me.clone(), b.clone())).is_none_or(|old| old.1 != b),
                                // only what this creation gave
                                None => sh.carried.get(&pid).is_some_and(|c| c.0 == me) && sh.carried.remove(&pid).is_some(),
                            };
                            sh.carried_changed |= changed;
                            Ok(())
                        }
                    })?,
                )?;
                world.set(
                    "aims",
                    lua.create_function(move |_, (item, on): (String, Option<bool>)| {
                        let Some(t) = items::by_name(&item).filter(|t| items::is_item(*t)) else {
                            return Err(bad(format!("{item} isn't something to hold")));
                        };
                        let mut sh = sh.lock().unwrap();
                        if on.unwrap_or(true) {
                            if sh.aims.len() < 256 {
                                sh.aims.insert((t, me.clone()));
                            }
                        } else {
                            sh.aims.remove(&(t, me.clone()));
                        }
                        Ok(())
                    })?,
                )?;
            }
            // world 0.22: XP, and what it buys
            {
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    "reward",
                    lua.create_function(move |_, (player, n): (Value, f64)| {
                        let pid = pid_of(&player)?;
                        if !n.is_finite() || !(0.0..=MAX_REWARD).contains(&n) {
                            return Err(bad("reward takes a number of XP from 0 to 100"));
                        }
                        let mut sh = sh.lock().unwrap();
                        // only for players in survival
                        if sh.pockets.get(&pid).is_none_or(|p| !p.survival) {
                            return Ok(0);
                        }
                        let Some(name) = sh.names.get(&pid).cloned() else { return Ok(0) };
                        let now = sh.ui.time;
                        let (left, then) = sh.xp_left.get(&(pid, me.clone())).copied().unwrap_or((XP_BURST, now));
                        let left = (left + (now - then).max(0.0) as f32 * XP_RATE).min(XP_BURST);
                        let given = (n.floor() as f32).min(left.floor()).max(0.0) as u32;
                        sh.xp_left.insert((pid, me.clone()), (left - given as f32, now));
                        if given > 0 {
                            let xp = sh.store.xp.entry(name).or_insert(0);
                            *xp = xp.saturating_add(given);
                            sh.store.dirty = true;
                            sh.xp_changed.insert(pid);
                        }
                        Ok(given)
                    })?,
                )?;
            }
            {
                let sh = shared.clone();
                world.set(
                    "xp",
                    lua.create_function(move |_, player: Value| {
                        let pid = pid_of(&player)?;
                        let sh = sh.lock().unwrap();
                        let xp = sh.names.get(&pid).and_then(|n| sh.store.xp.get(n)).copied().unwrap_or(0);
                        Ok((xp, xp_level(xp).0))
                    })?,
                )?;
            }
            {
                let sh = shared.clone();
                world.set(
                    "spend_xp",
                    lua.create_function(move |_, (player, n): (Value, f64)| {
                        let pid = pid_of(&player)?;
                        if !n.is_finite() || n < 0.0 || n > u32::MAX as f64 {
                            return Err(bad("spend_xp takes a number of XP, 0 or more"));
                        }
                        let n = n.ceil() as u32;
                        let mut sh = sh.lock().unwrap();
                        let Some(name) = sh.names.get(&pid).cloned() else { return Ok(false) };
                        let have = sh.store.xp.get(&name).copied().unwrap_or(0);
                        if have < n {
                            return Ok(false);
                        }
                        if n > 0 {
                            sh.store.xp.insert(name, have - n);
                            sh.store.dirty = true;
                            sh.xp_changed.insert(pid);
                        }
                        Ok(true)
                    })?,
                )?;
            }
            world.set("xp_for", lua.create_function(|_, level: f64| {
                if !level.is_finite() || !(0.0..=10_000.0).contains(&level) {
                    return Err(bad("xp_for takes a level from 0 to 10000"));
                }
                Ok(xp_for(level.floor() as u32))
            })?)?;
            // world 0.22: how much faster a player digs, and how much harder
            // they hit, from every creation together
            for knack in ["haste", "might"] {
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    knack,
                    lua.create_function(move |_, (player, share): (Value, Option<f64>)| {
                        let pid = pid_of(&player)?;
                        let mut sh = sh.lock().unwrap();
                        let sh = &mut *sh;
                        let map = if knack == "haste" { &mut sh.haste } else { &mut sh.might };
                        let Some(share) = share else {
                            return Ok(map.iter().filter(|(k, _)| k.0 == pid).map(|(_, v)| *v).product::<f32>().clamp(1.0 / MAX_KNACK as f32, MAX_KNACK as f32) as f64);
                        };
                        if !share.is_finite() || !(1.0 / MAX_KNACK..=MAX_KNACK).contains(&share) {
                            return Err(bad(format!("{knack} takes a number from 0.25 to 4 (1 is as usual)")));
                        }
                        if !sh.pockets.contains_key(&pid) {
                            return Ok(1.0);
                        }
                        let key = (pid, me.clone());
                        let before = map.get(&key).copied().unwrap_or(1.0);
                        if before != share as f32 {
                            if share == 1.0 {
                                map.remove(&key);
                            } else {
                                map.insert(key, share as f32);
                            }
                            if knack == "haste" {
                                sh.haste_changed.insert(pid);
                            }
                        }
                        Ok(share)
                    })?,
                )?;
            }
            // world 0.33: perks (night sight, a higher jump, breathing under
            // water, slow falls, fire resistance, luck, a quicker step,
            // warmth), the most any creation grants
            {
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    "perk",
                    lua.create_function(move |_, (player, name, level): (Value, String, Option<f64>)| {
                        let pid = pid_of(&player)?;
                        let Some(i) = PERKS.iter().position(|p| *p == name) else {
                            return Err(bad(format!("perk knows {}, not \"{name}\"", PERKS.join(", "))));
                        };
                        let mut sh = sh.lock().unwrap();
                        let sh = &mut *sh;
                        let top = |sh: &GameShared| sh.perks.iter().filter(|(k, _)| k.0 == pid && k.2 == i).map(|(_, v)| *v).fold(0.0f32, f32::max);
                        let Some(level) = level else { return Ok(top(sh) as f64) };
                        if !level.is_finite() || !(0.0..=MAX_PERK).contains(&level) {
                            return Err(bad(format!("a perk's level is a number from 0 to {MAX_PERK} (0 takes it away)")));
                        }
                        if !sh.pockets.get(&pid).is_some_and(|p| p.survival) {
                            return Ok(0.0);
                        }
                        let before = top(sh);
                        let key = (pid, me.clone(), i);
                        if level == 0.0 {
                            sh.perks.remove(&key);
                        } else {
                            sh.perks.insert(key, level as f32);
                        }
                        if top(sh) != before {
                            sh.perks_changed.insert(pid);
                        }
                        Ok(level)
                    })?,
                )?;
            }
            // world 0.22: charms on a player's things, by the thing's name,
            // kept with the world; any creation can read them
            {
                let sh = shared.clone();
                world.set(
                    "charms",
                    lua.create_function(move |lua, (player, item): (Value, String)| {
                        let pid = pid_of(&player)?;
                        let sh = sh.lock().unwrap();
                        let list = sh.names.get(&pid).and_then(|n| sh.store.charms.get(n)).and_then(|m| m.get(&item)).cloned().unwrap_or_default();
                        lua.create_sequence_from(list)
                    })?,
                )?;
            }
            {
                let sh = shared.clone();
                world.set(
                    "charm",
                    lua.create_function(move |_, (player, item, list): (Value, String, Vec<String>)| {
                        let pid = pid_of(&player)?;
                        if items::by_name(&item).is_none() {
                            return Err(bad(format!("there's nothing called {item} to charm")));
                        }
                        if list.len() > MAX_CHARMS || list.iter().any(|c| c.is_empty() || c.chars().count() > CHARM_NAME) {
                            return Err(bad(format!("a thing carries at most {MAX_CHARMS} charms, each named in 1 to {CHARM_NAME} letters")));
                        }
                        let mut sh = sh.lock().unwrap();
                        let Some(name) = sh.names.get(&pid).cloned() else { return Ok(false) };
                        let mine = sh.store.charms.entry(name.clone()).or_default();
                        if list.is_empty() {
                            mine.remove(&item);
                        } else {
                            if !mine.contains_key(&item) && mine.len() >= 64 {
                                return Err(bad("a player can have charms on at most 64 kinds of thing"));
                            }
                            mine.insert(item, list);
                        }
                        if mine.is_empty() {
                            sh.store.charms.remove(&name);
                        }
                        sh.store.dirty = true;
                        Ok(true)
                    })?,
                )?;
            }
            // world 0.8: what players hold, and tools that dig faster
            {
                let sh = shared.clone();
                world.set(
                    "held",
                    lua.create_function(move |_, player: Value| {
                        let pid = pid_of(&player)?;
                        let t = sh.lock().unwrap().held.get(&pid).copied().unwrap_or(0);
                        Ok((t != 0).then(|| items::name(t)))
                    })?,
                )?;
                world.set("kind", lua.create_function(move |_, name: String| kind_of(&name))?)?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    "digging",
                    lua.create_function(move |_, (name, speeds): (String, Option<Table>)| {
                        let id = carried_thing(&name)?;
                        let mut d = items::Digging::default();
                        if let Some(t) = &speeds {
                            for pair in t.pairs::<String, f64>() {
                                let (kind, n) = pair.map_err(|_| bad("digging takes speeds by kind, like { hard = 4 }, and a level"))?;
                                if kind == "level" {
                                    if n.fract() != 0.0 || !(0.0..=items::MAX_LEVEL as f64).contains(&n) {
                                        return Err(bad(format!("a digging level is a whole number from 0 to {}", items::MAX_LEVEL)));
                                    }
                                    d.level = n as u8;
                                    continue;
                                }
                                let Some(k) = crate::sound::DIG_KINDS.iter().position(|d| *d == kind) else {
                                    return Err(bad(format!("digging knows {} and level, not \"{kind}\"", crate::sound::DIG_KINDS.join(", "))));
                                };
                                if !n.is_finite() || !(0.0..=MAX_DIGGING).contains(&n) {
                                    return Err(bad(format!("a digging speed is a number from 0 to {MAX_DIGGING} (1 is as usual)")));
                                }
                                d.speeds[k] = n as f32;
                            }
                        }
                        let mut sh = sh.lock().unwrap();
                        let key = (id, me.clone());
                        let now = speeds.is_some().then_some(d).filter(|d| *d != items::Digging::default());
                        if sh.digging.get(&key).copied() != now {
                            match now {
                                Some(d) => sh.digging.insert(key, d),
                                None => sh.digging.remove(&key),
                            };
                            sh.digging_changed = true;
                        }
                        Ok(())
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                world.set(
                    "drops",
                    lua.create_function(move |_, (name, rule): (String, Option<Table>)| {
                        let b = blocks::by_name(&name).filter(|&b| b != blocks::AIR).ok_or_else(|| {
                            if items::by_name(&name).is_some() {
                                bad(format!("{name} is something to hold, not a block to break"))
                            } else {
                                bad(format!("there's no block called \"{name}\""))
                            }
                        })?;
                        let now = match &rule {
                            None => None,
                            Some(t) => Some(drop_rule(t, &name)?),
                        };
                        let mut sh = sh.lock().unwrap();
                        let key = (b, me.clone());
                        if sh.drops.get(&key).map(|e| e.1) != now || now.is_some() {
                            match now {
                                Some(d) => {
                                    sh.drops_said += 1;
                                    let n = sh.drops_said;
                                    sh.drops.insert(key, (n, d))
                                }
                                None => sh.drops.remove(&key),
                            };
                            sh.drops_changed = true;
                        }
                        Ok(())
                    })?,
                )?;
            }
            // world 0.2: timers and world events, kept between ticks
            {
                let w = waiting.clone();
                world.set("after", lua.create_function(move |_, (seconds, f): (f64, Function)| add_timer(&w, seconds, false, f))?)?;
                let w = waiting.clone();
                world.set("every", lua.create_function(move |_, (seconds, f): (f64, Function)| add_timer(&w, seconds, true, f))?)?;
                let w = waiting.clone();
                world.set(
                    "cancel",
                    lua.create_function(move |_, id: Option<u32>| Ok(cancel_timer(&w, id)))?,
                )?;
                let w = waiting.clone();
                world.set(
                    "on",
                    lua.create_function(move |_, (event, f): (String, Function)| {
                        if !EVENTS.contains(&event.as_str()) {
                            return Err(bad(format!("world.on can't listen for \"{event}\" (it can for: {})", EVENTS.join(", "))));
                        }
                        let mut w = w.lock().unwrap();
                        if w.handlers() >= MAX_HANDLERS {
                            return Err(too_many_handlers());
                        }
                        w.on.push((event, f));
                        Ok(())
                    })?,
                )?;
            }
            // input 0.1: the creation's actions, as players press them
            let input = lua.create_table()?;
            {
                let (w, actions) = (waiting.clone(), creation.manifest.actions.clone());
                input.set(
                    "on",
                    lua.create_function(move |_, (action, f): (String, Function)| {
                        if !actions.contains_key(&action) {
                            return Err(bad(format!("there's no action called \"{action}\": add it to potluck.toml as [actions.{action}] with a name, a pad button and a key")));
                        }
                        let mut w = w.lock().unwrap();
                        if w.handlers() >= MAX_HANDLERS {
                            return Err(too_many_handlers());
                        }
                        w.inputs.push((action, f));
                        Ok(())
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                input.set(
                    "held",
                    lua.create_function(move |_, (action, player): (String, Value)| {
                        let pid = pid_of(&player)?;
                        Ok(sh.lock().unwrap().input.held.contains(&(pid, me.clone(), action)))
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                input.set(
                    "focus",
                    lua.create_function(move |_, (player, on): (Value, Option<bool>)| {
                        let pid = pid_of(&player)?;
                        let mut sh = sh.lock().unwrap();
                        let i = &mut sh.input;
                        let before = i.focus.get(&pid).cloned();
                        if on.unwrap_or(true) {
                            i.focus.insert(pid, me.clone());
                        } else if before.as_deref() == Some(me.as_str()) {
                            i.focus.remove(&pid);
                        }
                        if i.focus.get(&pid) != before.as_ref() {
                            i.changed.push(pid);
                        }
                        Ok(())
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                input.set(
                    "focused",
                    lua.create_function(move |_, player: Value| {
                        let pid = pid_of(&player)?;
                        Ok(sh.lock().unwrap().input.focus.get(&pid) == Some(&me))
                    })?,
                )?;
            }
            // ui 0.1: lines on players' screens, and questions with choices
            let ui = lua.create_table()?;
            {
                let who_of = |v: &Value| -> mlua::Result<Option<u32>> { if v.is_nil() { Ok(None) } else { pid_of(v).map(Some) } };
                let (sh, me) = (shared.clone(), creation.id.clone());
                ui.set(
                    "show",
                    lua.create_function(move |_, (player, id, text, opts): (Value, String, String, Option<Table>)| {
                        let who = who_of(&player)?;
                        let piece = piece_of(&id, &text, opts)?;
                        sh.lock().unwrap().ui.set_piece(who, &me, &id, piece).map_err(bad)
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                ui.set(
                    "hide",
                    lua.create_function(move |_, (player, id): (Value, String)| {
                        let who = who_of(&player)?;
                        sh.lock().unwrap().ui.set_piece(who, &me, &id, None).map_err(bad)
                    })?,
                )?;
                // ui 0.2: meters beside the health bar
                let (sh, me) = (shared.clone(), creation.id.clone());
                ui.set(
                    "meter",
                    lua.create_function(move |_, (player, id, value, opts): (Value, String, Option<f64>, Option<Table>)| {
                        let who = who_of(&player)?;
                        let piece = meter_of(&id, value, opts)?;
                        sh.lock().unwrap().ui.set_piece(who, &me, &id, piece).map_err(bad)
                    })?,
                )?;
                // ui 0.7: no hotbar, bars or backpack, and the hand keeps what it holds
                let (sh, me) = (shared.clone(), creation.id.clone());
                ui.set(
                    "hotbar",
                    lua.create_function(move |_, (player, shown): (Value, bool)| {
                        let who = who_of(&player)?;
                        let piece = (!shown).then(|| Piece { text: String::new(), at: NO_HOTBAR.into(), meter: None, icon: None, food: None });
                        sh.lock().unwrap().ui.set_piece(who, &me, NO_HOTBAR, piece).map_err(bad)
                    })?,
                )?;
                // ui 0.8: no minimap, coordinates, waypoints or map screen
                let (sh, me) = (shared.clone(), creation.id.clone());
                ui.set(
                    "map",
                    lua.create_function(move |_, (player, shown): (Value, bool)| {
                        let who = who_of(&player)?;
                        let piece = (!shown).then(|| Piece { text: String::new(), at: NO_MAP.into(), meter: None, icon: None, food: None });
                        sh.lock().unwrap().ui.set_piece(who, &me, NO_MAP, piece).map_err(bad)
                    })?,
                )?;
                // ui 0.4: the hunger bar beside the hotbar
                let (sh, me) = (shared.clone(), creation.id.clone());
                ui.set(
                    "food",
                    lua.create_function(move |_, (player, food, saturation): (Value, Option<f64>, Option<f64>)| {
                        let who = who_of(&player)?;
                        let piece = food_of(food, saturation)?;
                        sh.lock().unwrap().ui.set_piece(who, &me, FOOD, piece).map_err(bad)
                    })?,
                )?;
                // ui 0.3: an icon and a line or two in the column at the bottom left
                let (sh, me) = (shared.clone(), creation.id.clone());
                ui.set(
                    "effect",
                    lua.create_function(move |_, (player, id, icon, text): (Value, String, String, Option<String>)| {
                        let who = who_of(&player)?;
                        let piece = effect_of(&id, &icon, &text.unwrap_or_default())?;
                        sh.lock().unwrap().ui.set_piece(who, &me, &id, piece).map_err(bad)
                    })?,
                )?;
                let (sh, w, me, name) = (shared.clone(), waiting.clone(), creation.id.clone(), creation.manifest.name.clone());
                ui.set(
                    "ask",
                    lua.create_function(move |_, (player, spec, f): (Value, Table, Function)| {
                        let pid = pid_of(&player)?;
                        let line = |s: String, n: usize| -> String { s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(n).collect() };
                        let title = line(spec.get::<Option<String>>("title")?.unwrap_or_else(|| name.clone()), 40);
                        // the text keeps its line breaks
                        let text: String = spec.get::<Option<String>>("text")?.unwrap_or_default().trim().chars().filter(|c| *c == '\n' || !c.is_control()).take(MAX_ASK_TEXT).collect();
                        let mut choices = vec![];
                        if let Some(list) = spec.get::<Option<Table>>("choices")? {
                            for c in list.sequence_values::<String>() {
                                let c = line(c?, 30);
                                if !c.is_empty() {
                                    choices.push(c);
                                }
                            }
                        }
                        // a container (ui 0.5): squares of things, and what could go in
                        let slots = spec.get::<Option<u32>>("slots")?.unwrap_or(0) as usize;
                        let mut things: Vec<(String, u32)> = vec![];
                        let mut places: Vec<String> = vec![];
                        // a search (ui 0.6): what was found and where
                        let find = spec.get::<Option<bool>>("find")?.unwrap_or(false);
                        let readable = spec.get::<Option<bool>>("readable")?.unwrap_or(false);
                        if find {
                            if let Some(list) = spec.get::<Option<Table>>("things")? {
                                for t in list.sequence_values::<Table>() {
                                    let t = t?;
                                    let name: String = t.get("name")?;
                                    let count: u32 = t.get("count")?;
                                    let at: Option<String> = t.get("where")?;
                                    if things.len() < MAX_FIND && count > 0 {
                                        things.push((name.chars().take(40).collect(), count));
                                        places.push(line(at.unwrap_or_default(), 60));
                                    }
                                }
                            }
                            choices.truncate(MAX_SLOTS);
                        } else if slots > 0 {
                            if slots > MAX_SLOTS {
                                return Err(bad(format!("a container's panel has at most {MAX_SLOTS} squares")));
                            }
                            if let Some(list) = spec.get::<Option<Table>>("things")? {
                                for t in list.sequence_values::<Table>() {
                                    let t = t?;
                                    let name: String = t.get("name")?;
                                    let count: u32 = t.get("count")?;
                                    if things.len() < slots && count > 0 {
                                        things.push((name.chars().take(40).collect(), count));
                                    }
                                }
                            }
                        } else if choices.len() > MAX_CHOICES {
                            return Err(bad(format!("a panel has at most {MAX_CHOICES} choices")));
                        }
                        if slots > 0 && choices.len() > MAX_SLOTS {
                            choices.truncate(MAX_SLOTS);
                        }
                        if choices.is_empty() && slots == 0 && !find {
                            choices.push("OK".into());
                        }
                        let mut sh = sh.lock().unwrap();
                        let ui = &mut sh.ui;
                        let mut w = w.lock().unwrap();
                        if w.asks.len() >= MAX_ASKS {
                            return Err(bad(format!("a creation can have at most {MAX_ASKS} questions waiting for answers")));
                        }
                        ui.next_ask += 1;
                        let ask = ui.next_ask;
                        w.asks.push((ask, pid, f));
                        let q = ui.panels.entry(pid).or_default();
                        // one question to a player at a time: a new one takes the old one's place
                        if let Some(i) = q.iter().position(|p| p.creation == me) {
                            let old = q.remove(i).unwrap();
                            w.answers.push((old.ask, pid, None));
                            if i == 0 {
                                ui.panels_changed.insert(pid);
                            }
                        }
                        let quiet = ui.quiet.get(&(pid, me.clone())).is_some_and(|t| *t > ui.time);
                        if quiet || q.len() >= MAX_PANELS {
                            w.answers.push((ask, pid, None));
                        } else {
                            q.push_back(Panel { creation: me.clone(), ask, title, text, choices, things, slots: if find { 0 } else { slots as u32 }, find, places, readable });
                            if q.len() == 1 {
                                ui.panels_changed.insert(pid);
                            }
                        }
                        Ok(ask)
                    })?,
                )?;
                let (sh, w, me) = (shared.clone(), waiting.clone(), creation.id.clone());
                ui.set(
                    "close",
                    lua.create_function(move |_, player: Value| {
                        let pid = pid_of(&player)?;
                        let mut sh = sh.lock().unwrap();
                        let ui = &mut sh.ui;
                        let Some(q) = ui.panels.get_mut(&pid) else { return Ok(false) };
                        let Some(i) = q.iter().position(|p| p.creation == me) else { return Ok(false) };
                        let old = q.remove(i).unwrap();
                        if i == 0 {
                            ui.panels_changed.insert(pid);
                        }
                        w.lock().unwrap().asks.retain(|a| a.0 != old.ask);
                        Ok(true)
                    })?,
                )?;
            }
            // sound 0.1: the game's sounds, by name, somewhere or for one
            // player; 0.2: and the creation's own, from potluck.toml
            let sound = lua.create_table()?;
            {
                let options = sound_options;
                let queue = move |own: &crate::sound::Own, sh: &Mutex<GameShared>, w: &Mutex<Waiting>, who: Option<u32>, name: String, (at, volume, pitch, caption): (Option<[f32; 3]>, f32, f32, Option<String>)| -> mlua::Result<bool> {
                    let (name, own_caption) = own.resolve(&name).ok_or_else(|| bad(crate::sound::Own::unknown(&name)))?;
                    let caption = caption.or(own_caption);
                    let mut w = w.lock().unwrap();
                    if w.sound_budget < 1.0 {
                        // too many at once: this one's skipped
                        return Ok(false);
                    }
                    w.sound_budget -= 1.0;
                    sh.lock().unwrap().sounds.push((who, crate::sound::Play { name, at, volume, pitch, caption }));
                    Ok(true)
                };
                let (sh, w, o) = (shared.clone(), waiting.clone(), own.clone());
                sound.set(
                    "play",
                    lua.create_function(move |_, (name, opts): (String, Option<Table>)| queue(&o, &sh, &w, None, name, options(opts)?))?,
                )?;
                let (sh, w, o) = (shared.clone(), waiting.clone(), own.clone());
                sound.set(
                    "play_for",
                    lua.create_function(move |_, (player, name, opts): (Value, String, Option<Table>)| {
                        let pid = pid_of(&player)?;
                        queue(&o, &sh, &w, Some(pid), name, options(opts)?)
                    })?,
                )?;
                let o = own.clone();
                sound.set("names", lua.create_function(move |_, ()| Ok(o.names()))?)?;
            }
            // sky 0.1: the weather and the season, the same on every game
            // here, and lightning
            let sky = lua.create_table()?;
            {
                let sh = shared.clone();
                sky.set(
                    "weather",
                    lua.create_function(move |lua, ()| {
                        let s = sh.lock().unwrap().sky;
                        let t = lua.create_table()?;
                        t.set("kind", s.kind.name())?;
                        t.set("strength", s.strength)?;
                        t.set("wind", vector(Vec3::new(s.wind[0], 0.0, s.wind[1])))?;
                        Ok(t)
                    })?,
                )?;
                let sh = shared.clone();
                sky.set(
                    "set_weather",
                    lua.create_function(move |_, (kind, opts): (String, Option<Table>)| {
                        let k = crate::sky::Kind::named(&kind).ok_or_else(|| bad(format!("sky.set_weather: \"{kind}\" isn't weather (clear, cloudy, rain, storm, snow or fog)")))?;
                        let mut s = {
                            let g = sh.lock().unwrap();
                            if g.weather_hold > 0.0 { g.wanted.unwrap_or(g.sky) } else { g.sky }
                        };
                        let k = {
                            let g = sh.lock().unwrap();
                            crate::sky::fit_weather(&g.weather_allowed, k)
                        };
                        s.kind = k;
                        s.strength = if k == crate::sky::Kind::Clear { 0.0 } else { 0.6 };
                        s.over = crate::sky::OVER;
                        if let Some(o) = &opts {
                            let num = |key: &str, hi: f32| -> mlua::Result<Option<f32>> {
                                match o.get::<Option<f64>>(key)? {
                                    None => Ok(None),
                                    Some(v) if v.is_finite() && v >= 0.0 && v <= hi as f64 => Ok(Some(v as f32)),
                                    Some(_) => Err(bad(format!("sky.set_weather: {key} is a number from 0 to {hi}"))),
                                }
                            };
                            if let Some(v) = num("strength", 1.0)? {
                                s.strength = v;
                            }
                            if let Some(v) = num("over", crate::sky::MAX_OVER)? {
                                s.over = v;
                            }
                            match o.get::<Value>("wind")? {
                                Value::Nil => {}
                                v => {
                                    let w = vec_of(&v).filter(|w| w.is_finite()).ok_or_else(|| bad("sky.set_weather: wind is a vector, blocks a second along x and z"))?;
                                    s.wind = [w.x, w.z];
                                }
                            }
                        }
                        let s = s.tidy();
                        let mut sh = sh.lock().unwrap();
                        if sh.weather_hold > 0.0 {
                            // an op's weather holds: this is for after it
                            sh.wanted = Some(s);
                        } else if sh.sky != s {
                            sh.sky = s;
                            sh.sky_changed = true;
                        }
                        Ok(())
                    })?,
                )?;
                let sh = shared.clone();
                sky.set(
                    "season",
                    lua.create_function(move |_, ()| {
                        let s = sh.lock().unwrap().sky;
                        Ok((s.season.name(), s.progress))
                    })?,
                )?;
                let sh = shared.clone();
                sky.set(
                    "set_season",
                    lua.create_function(move |_, (name, progress): (String, Option<f64>)| {
                        let season = crate::sky::Season::named(&name).ok_or_else(|| bad(format!("sky.set_season: \"{name}\" isn't a season (spring, summer, autumn or winter)")))?;
                        let progress = match progress {
                            None => 0.0,
                            Some(p) if p.is_finite() && (0.0..=1.0).contains(&p) => p as f32,
                            Some(_) => return Err(bad("sky.set_season: how far through it is a number from 0 to 1")),
                        };
                        let mut sh = sh.lock().unwrap();
                        if sh.season_lock.is_some() {
                            return Ok(());
                        }
                        let mut s = sh.sky;
                        let fitted = crate::sky::fit_season(&sh.seasons_allowed, season);
                        let progress = if fitted == season { progress } else { 0.0 };
                        (s.season, s.progress) = (fitted, progress);
                        if sh.sky != s {
                            sh.sky = s;
                            sh.sky_changed = true;
                        }
                        Ok(())
                    })?,
                )?;
                let sh = shared.clone();
                sky.set(
                    "rainbow",
                    lua.create_function(move |lua, ()| {
                        let b = sh.lock().unwrap().sky.bow;
                        if b[4] <= 0.0 {
                            return Ok(Value::Nil);
                        }
                        let t = lua.create_table()?;
                        t.set("at", vector(Vec3::new(b[0], b[1], b[2])))?;
                        t.set("facing", b[3])?;
                        t.set("strength", b[4])?;
                        Ok(Value::Table(t))
                    })?,
                )?;
                let sh = shared.clone();
                sky.set(
                    "set_rainbow",
                    lua.create_function(move |_, (at, opts): (Value, Option<Table>)| {
                        let mut s = sh.lock().unwrap().sky;
                        if matches!(at, Value::Nil) {
                            s.bow[4] = 0.0;
                        } else {
                            let at = vec_of(&at).filter(|a| a.is_finite()).ok_or_else(|| bad("sky.set_rainbow needs a position for its foot, or nil to take it away"))?;
                            let (mut facing, mut strength) = (s.bow[3], 1.0f32);
                            if let Some(o) = &opts {
                                if let Some(v) = o.get::<Option<f64>>("facing")? {
                                    if !v.is_finite() {
                                        return Err(bad("sky.set_rainbow: facing is a heading in radians"));
                                    }
                                    facing = v as f32;
                                }
                                match o.get::<Option<f64>>("strength")? {
                                    None => {}
                                    Some(v) if v.is_finite() && (0.0..=1.0).contains(&v) => strength = v as f32,
                                    Some(_) => return Err(bad("sky.set_rainbow: strength is a number from 0 to 1")),
                                }
                            }
                            s.bow = [at.x, at.y, at.z, facing, strength];
                        }
                        let s = s.tidy();
                        let mut sh = sh.lock().unwrap();
                        if sh.sky != s {
                            sh.sky = s;
                            sh.sky_changed = true;
                        }
                        Ok(())
                    })?,
                )?;
                let (sh, w) = (shared.clone(), waiting.clone());
                sky.set(
                    "strike",
                    lua.create_function(move |_, at: Value| {
                        let at = vec_of(&at).filter(|a| a.is_finite()).ok_or_else(|| bad("sky.strike needs a position"))?;
                        let mut w = w.lock().unwrap();
                        if w.strike_budget < 1.0 {
                            return Ok(false);
                        }
                        let mut sh = sh.lock().unwrap();
                        if sh.strikes.len() >= 16 {
                            return Ok(false);
                        }
                        w.strike_budget -= 1.0;
                        sh.strikes.push(at);
                        Ok(true)
                    })?,
                )?;
                let w = waiting.clone();
                sky.set(
                    "on",
                    lua.create_function(move |_, (event, f): (String, Function)| {
                        if event != "strike" {
                            return Err(bad(format!("sky.on: there's no \"{event}\" (there's strike)")));
                        }
                        let mut w = w.lock().unwrap();
                        if w.handlers() >= MAX_HANDLERS {
                            return Err(too_many_handlers());
                        }
                        w.on.push((SKY_STRIKE.to_string(), f));
                        Ok(())
                    })?,
                )?;
            }
            // net 0.1: messages to and from the creation's client half
            let net = lua.create_table()?;
            {
                let (sh, w, me) = (shared.clone(), waiting.clone(), creation.id.clone());
                net.set(
                    "send",
                    lua.create_function(move |_, (player, topic, value): (Value, String, Value)| {
                        let who = if player.is_nil() { None } else { Some(pid_of(&player)?) };
                        let value = note_of(&topic, &value)?;
                        let mut w = w.lock().unwrap();
                        if w.note_budget < 1.0 {
                            return Ok(false);
                        }
                        w.note_budget -= 1.0;
                        sh.lock().unwrap().notes.push((who, Note { creation: me.clone(), topic, value }));
                        Ok(true)
                    })?,
                )?;
                let w = waiting.clone();
                net.set(
                    "on",
                    lua.create_function(move |_, (topic, f): (String, Function)| {
                        note_of(&topic, &Value::Nil)?;
                        let mut w = w.lock().unwrap();
                        if w.handlers() >= MAX_HANDLERS {
                            return Err(too_many_handlers());
                        }
                        w.net_on.push((topic, f));
                        Ok(())
                    })?,
                )?;
                net.set("me", lua.create_function(|_, ()| -> mlua::Result<()> { Err(bad("net.me is for a client half, which runs on one player's game")) })?)?;
            }
            // hud 0.1: the values a player's own HUD shows, and its screens
            let hud = lua.create_table()?;
            let stage = crate::stage::bind(&lua, &shared, &creation.id, &tunes)?;
            {
                let who_of = |v: &Value| -> mlua::Result<Option<u32>> { if v.is_nil() { Ok(None) } else { pid_of(v).map(Some) } };
                let said = |at: &str, text: String| Piece { text, at: at.into(), meter: None, icon: None, food: None };
                let name_of = |s: &str| if potluck_hud::name_ok(s) { Ok(format!("{}{s}", crate::hud::ID)) } else { Err(bad(format!("a value's or a screen's name is 1 to 32 letters, numbers, _ or - (not \"{s}\")"))) };
                let (sh, me) = (shared.clone(), creation.id.clone());
                hud.set(
                    "set",
                    lua.create_function(move |_, (player, name, value, max): (Value, String, Value, Option<f64>)| {
                        let who = who_of(&player)?;
                        let id = name_of(&name)?;
                        let v = crate::hud::lua::plain(&value)?;
                        let piece = (!v.is_null()).then(|| said(crate::hud::VALUE, serde_json::json!([v, max.filter(|m| m.is_finite() && *m > 0.0)]).to_string()));
                        sh.lock().unwrap().ui.set_piece(who, &me, &id, piece).map_err(bad)
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                hud.set(
                    "part",
                    lua.create_function(move |_, (player, name, change): (Value, String, Value)| {
                        let who = who_of(&player)?;
                        let v = crate::hud::lua::plain(&change)?;
                        if !v.is_null() || potluck_hud::part(&name).is_none() {
                            potluck_hud::Change::read(&name, &v).map_err(bad)?;
                        }
                        let piece = (!v.is_null()).then(|| said(crate::hud::PART, v.to_string()));
                        sh.lock().unwrap().ui.set_piece(who, &me, &format!("{}part:{name}", crate::hud::ID), piece).map_err(bad)
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                let opened = std::cell::Cell::new(0u32);
                let client = creation.manifest.client.is_some();
                hud.set(
                    "open",
                    lua.create_function(move |_, (player, name): (Value, String)| {
                        let pid = pid_of(&player)?;
                        name_of(&name)?;
                        if !client {
                            return Err(bad("hud.open opens a screen this creation's client half made with hud.screen: add client = \"client.luau\" to potluck.toml"));
                        }
                        // the number makes opening the same one again heard
                        opened.set(opened.get().wrapping_add(1));
                        sh.lock().unwrap().ui.set_piece(Some(pid), &me, &format!("{}open:", crate::hud::ID), Some(said(crate::hud::OPEN, format!("{name}#{}", opened.get())))).map_err(bad)
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                hud.set(
                    "close",
                    lua.create_function(move |_, player: Value| {
                        let who = who_of(&player)?;
                        sh.lock().unwrap().ui.set_piece(who, &me, &format!("{}open:", crate::hud::ID), None).map_err(bad)
                    })?,
                )?;
                let w = waiting.clone();
                hud.set(
                    "closed",
                    lua.create_function(move |_, f: Function| {
                        let mut w = w.lock().unwrap();
                        if w.handlers() >= MAX_HANDLERS {
                            return Err(too_many_handlers());
                        }
                        w.net_on.push((crate::hud::CLOSED.into(), f));
                        Ok(())
                    })?,
                )?;
                for name in ["add", "remove", "screen", "bind", "get", "refresh"].into_iter().chain(potluck_hud::KINDS.iter().map(|k| k.0)) {
                    hud.set(name, lua.create_function(move |_, _: mlua::Variadic<Value>| -> mlua::Result<()> { Err(bad(format!("hud.{name} works in the creation's client half, which draws on the player's own screen: name one with client = \"client.luau\" in potluck.toml"))) })?)?;
                }
            }
            // store 0.1: what this creation keeps in this world
            let store = lua.create_table()?;
            {
                let (sh, me) = (shared.clone(), creation.id.clone());
                store.set(
                    "get",
                    lua.create_function(move |lua, key: String| match sh.lock().unwrap().store.get(&me, &key) {
                        Some(j) => from_json(lua, j),
                        None => Ok(Value::Nil),
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                store.set(
                    "set",
                    lua.create_function(move |_, (key, value): (String, Value)| {
                        if key.is_empty() || key.chars().count() > 64 {
                            return Err(bad("a store key is 1 to 64 letters"));
                        }
                        let j = match &value {
                            Value::Nil => None,
                            v => Some(to_json(v, 0).ok_or_else(|| bad("the store keeps numbers, strings, true or false, vectors, and tables of those"))?),
                        };
                        sh.lock().unwrap().store.set(&me, &key, j).map_err(bad)
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                store.set("keys", lua.create_function(move |_, ()| Ok(sh.lock().unwrap().store.keys(&me)))?)?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                store.set("used", lua.create_function(move |_, ()| Ok(sh.lock().unwrap().store.used(&me)))?)?;
            }
            // saves 0.1: what this game keeps for each player, wherever and
            // whenever they play it (`crate::saves`)
            let saves = lua.create_table()?;
            {
                let (sh, me, w) = (shared.clone(), creation.id.clone(), waiting.clone());
                saves.set(
                    "ready",
                    lua.create_function(move |_, f: Function| {
                        let mut w = w.lock().unwrap();
                        if w.saves_ready.replace(f).is_some() {
                            return Err(bad("saves.ready takes one function: do everything a player's progress starts in it"));
                        }
                        sh.lock().unwrap().saves.want(&me);
                        Ok(())
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                saves.set(
                    "get",
                    lua.create_function(move |lua, (player, key): (Value, String)| {
                        let pid = pid_of(&player)?;
                        let kept = sh.lock().unwrap().saves.sheet(&me, pid).map_err(bad)?.get(&key).cloned();
                        kept.map_or(Ok(Value::Nil), |j| from_json(lua, &j))
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                saves.set(
                    "set",
                    lua.create_function(move |_, (player, key, value): (Value, String, Value)| {
                        let pid = pid_of(&player)?;
                        if key.is_empty() || key.chars().count() > 64 {
                            return Err(bad("a saves key is 1 to 64 letters"));
                        }
                        let j = match &value {
                            Value::Nil => None,
                            v => Some(to_json(v, 0).ok_or_else(|| bad("saves keep numbers, strings, true or false, vectors, and tables of those"))?),
                        };
                        sh.lock().unwrap().saves.sheet(&me, pid).and_then(|s| s.set(&key, j)).map_err(bad)
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                saves.set("keys", lua.create_function(move |_, player: Value| sh.lock().unwrap().saves.sheet(&me, pid_of(&player)?).map(|s| s.keys()).map_err(bad))?)?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                saves.set("used", lua.create_function(move |_, player: Value| sh.lock().unwrap().saves.sheet(&me, pid_of(&player)?).map(|s| s.used()).map_err(bad))?)?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                saves.set("away", lua.create_function(move |_, player: Value| sh.lock().unwrap().saves.sheet(&me, pid_of(&player)?).map(|s| s.away()).map_err(bad))?)?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                saves.set(
                    "kind",
                    lua.create_function(move |_, player: Value| {
                        let at = sh.lock().unwrap().saves.sheet(&me, pid_of(&player)?).ok().map(|s| s.at);
                        Ok(at.map(|a| match a {
                            crate::saves::At::Official => "official",
                            crate::saves::At::Here => "here",
                            _ => "nowhere",
                        }))
                    })?,
                )?;
            }
            // shop 0.1: what players have for good in this game (`crate::shop`)
            let command = crate::commands::code::module(&lua, &shared, &waiting, creation)?;
            let shop = lua.create_table()?;
            {
                let offers = Arc::new(creation.manifest.products.clone());
                let known = |offers: &potluck_catalog::products::Products, id: &str| -> mlua::Result<()> {
                    if offers.contains_key(id) {
                        return Ok(());
                    }
                    let all: Vec<&str> = offers.keys().map(String::as_str).collect();
                    Err(bad(format!("there's no [products.{id}] in potluck.toml{}", if all.is_empty() { String::new() } else { format!(" (there's {})", all.join(", ")) })))
                };
                let (sh, me, w) = (shared.clone(), creation.id.clone(), waiting.clone());
                shop.set(
                    "on",
                    lua.create_function(move |_, f: Function| {
                        if w.lock().unwrap().shop_on.replace(f).is_some() {
                            return Err(bad("shop.on takes one function: it hears of everything everyone has"));
                        }
                        sh.lock().unwrap().shop.want(&me);
                        Ok(())
                    })?,
                )?;
                let (sh, me, o) = (shared.clone(), creation.id.clone(), offers.clone());
                shop.set(
                    "owns",
                    lua.create_function(move |_, (player, id): (Value, String)| {
                        known(&o, &id)?;
                        let mut sh = sh.lock().unwrap();
                        sh.shop.wants.insert(me.clone());
                        Ok(sh.shop.owns(&me, pid_of(&player)?, &id))
                    })?,
                )?;
                let (sh, me, o) = (shared.clone(), creation.id.clone(), offers.clone());
                shop.set(
                    "offer",
                    lua.create_function(move |_, (player, id): (Value, String)| {
                        known(&o, &id)?;
                        let pid = pid_of(&player)?;
                        let mut sh = sh.lock().unwrap();
                        sh.shop.wants.insert(me.clone());
                        let now = sh.ui.time;
                        Ok(sh.shop.offer(&me, pid, &id, now))
                    })?,
                )?;
                shop.set(
                    "list",
                    lua.create_function(move |lua, ()| {
                        let t = lua.create_table()?;
                        for (id, p) in offers.iter() {
                            t.push(lua.create_table_from([("id", id.as_str()), ("name", &p.name), ("kind", &p.kind), ("about", &p.about)])?)?;
                        }
                        Ok(t)
                    })?,
                )?;
            }
            // power 0.1: loads other creations register with the grids the
            // Power creation works out
            let power = lua.create_table()?;
            {
                let place = |v: &Value, who: &str| -> mlua::Result<(String, Vec3)> {
                    let p = vec_of(v).filter(|p| p.is_finite()).ok_or_else(|| bad(format!("{who}: a place is a vector")))?;
                    let f = p.floor();
                    Ok((format!("{},{},{}", f.x as i32, f.y as i32, f.z as i32), f + Vec3::splat(0.5)))
                };
                let (sh, me) = (shared.clone(), creation.id.clone());
                power.set(
                    "consume",
                    lua.create_function(move |_, (at, watts, class): (Value, f64, Option<u8>)| {
                        let (k, p) = place(&at, "power.consume")?;
                        let class = class.unwrap_or(3);
                        if !(0.0..=5000.0).contains(&watts) || !(1..=4).contains(&class) {
                            return Err(bad("power.consume: watts are 0 to 5000 and the class is 1 (lights), 2 (farm), 3 (machines) or 4 (heavy)"));
                        }
                        let mut s = sh.lock().unwrap();
                        let mine = s.power_loads.values().filter(|l| l.by == me).count();
                        if let Some(l) = s.power_loads.get_mut(&k) {
                            if l.by != me {
                                return Err(bad("power.consume: another creation has a load there"));
                            }
                            l.watts = watts as f32;
                            l.class = class;
                        } else {
                            if mine >= 256 {
                                return Err(bad("power.consume: a creation has 256 loads at most"));
                            }
                            s.power_loads.insert(k, PowerLoad { by: me.clone(), at: p, watts: watts as f32, class, got: 0.0 });
                        }
                        Ok(())
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                power.set(
                    "release",
                    lua.create_function(move |_, at: Value| {
                        let (k, _) = place(&at, "power.release")?;
                        let mut s = sh.lock().unwrap();
                        if s.power_loads.get(&k).is_some_and(|l| l.by == me) {
                            s.power_loads.remove(&k);
                        }
                        Ok(())
                    })?,
                )?;
                let sh = shared.clone();
                power.set(
                    "got",
                    lua.create_function(move |_, at: Value| {
                        let (k, _) = place(&at, "power.got")?;
                        Ok(sh.lock().unwrap().power_loads.get(&k).map_or(0.0, |l| l.got))
                    })?,
                )?;
                // for the Power creation: every load, and what each got
                let sh = shared.clone();
                power.set(
                    "loads",
                    lua.create_function(move |lua, ()| {
                        let out = lua.create_table()?;
                        for l in sh.lock().unwrap().power_loads.values() {
                            let t = lua.create_table()?;
                            t.set("at", vector(l.at))?;
                            t.set("watts", l.watts)?;
                            t.set("class", l.class)?;
                            t.set("by", l.by.as_str())?;
                            out.push(t)?;
                        }
                        Ok(out)
                    })?,
                )?;
                let (sh, me) = (shared.clone(), creation.id.clone());
                power.set(
                    "deliver",
                    lua.create_function(move |_, (at, watts): (Value, f64)| {
                        if me != "power" {
                            return Err(bad("power.deliver: only the Power creation hands out power"));
                        }
                        let (k, _) = place(&at, "power.deliver")?;
                        if let Some(l) = sh.lock().unwrap().power_loads.get_mut(&k) {
                            l.got = watts.clamp(0.0, 5000.0) as f32;
                        }
                        Ok(())
                    })?,
                )?;
            }
            // portals 0.1: the worlds this server's portals lead to, and sending
            // a player through one (the host checks it as it checks the menu's)
            let portals = lua.create_table()?;
            let kept_portals = portals.clone();
            {
                let sh = shared.clone();
                portals.set(
                    "list",
                    lua.create_function(move |lua, ()| {
                        let out = lua.create_table()?;
                        for (i, p) in sh.lock().unwrap().portal_list.iter().enumerate() {
                            let t = lua.create_table()?;
                            t.set("id", p.id.clone())?;
                            t.set("name", p.name.clone())?;
                            t.set("about", p.about.clone())?;
                            t.set("state", p.state.clone())?;
                            t.set("players", p.players)?;
                            t.set("max", p.max)?;
                            t.set("mode", p.mode.clone())?;
                            t.set("danger", p.danger.clone())?;
                            t.set("all_ages", p.all_ages)?;
                            t.set("color", p.colour.clone())?;
                            t.set("here", p.here)?;
                            t.set("lobby", p.lobby)?;
                            t.set("plaza", p.plaza)?;
                            t.set("game", p.game)?;
                            out.set(i + 1, t)?;
                        }
                        Ok(out)
                    })?,
                )?;
                let sh = shared.clone();
                portals.set(
                    "send",
                    lua.create_function(move |_, (player, id): (u32, String)| {
                        let mut s = sh.lock().unwrap();
                        if !s.names.contains_key(&player) {
                            return Ok(false);
                        }
                        if !s.portal_list.iter().any(|p| p.id == id) {
                            return Err(bad(format!("portals.send: there's no world {id:?} (portals.list() says which there are)")));
                        }
                        if s.portal_sends.len() < 256 {
                            s.portal_sends.push((player, id.chars().take(64).collect()));
                        }
                        Ok(true)
                    })?,
                )?;
                let sh = shared.clone();
                portals.set("here", lua.create_function(move |_, ()| Ok(sh.lock().unwrap().portal_list.iter().find(|p| p.here).map(|p| p.id.clone())))?)?;
            }
            let holo = lua.create_table()?;
            let kept_holo = holo.clone();
            let arena = lua.create_table()?;
            let kept_arena = arena.clone();
            // tweak { key = { value, min =, max =, label = } }
            let tweak = {
                let st = state.clone();
                lua.create_function(move |lua, spec: Table| {
                    let mut s = st.lock().unwrap();
                    let saved = s.saved.clone();
                    let mut knobs = Vec::new();
                    let t = parse_knobs(lua, &spec, &saved, &mut knobs)?;
                    s.knobs.extend(knobs);
                    Ok(t)
                })?
            };
            let tweak_mod = lua.create_table()?;
            let tweak_mt = lua.create_table()?;
            tweak_mt.set("__call", lua.create_function(move |_, (_, spec): (Value, Table)| tweak.call::<Table>(spec))?)?;
            tweak_mod.set_metatable(Some(tweak_mt))?;
            // require: the API's modules, or another file in the creation
            let files = creation.files.clone();
            let cache = lua.create_table()?;
            let w2 = world.clone();
            let g2 = game.clone();
            // test 0.1: a creation's own tests, which only run in test runs
            let (test, test_harness): (Table, Table) = lua.load(crate::testing::TEST_MODULE).set_name("=@potluck/test").eval()?;
            let t2 = test.clone();
            let req = lua.create_function(move |lua, name: String| {
                if let Some(module) = api_module(&name)? {
                    return Ok(match module {
                        "world" => Value::Table(w2.clone()),
                        "game" => Value::Table(g2.clone()),
                        "store" => Value::Table(store.clone()),
                        "input" => Value::Table(input.clone()),
                        "ui" => Value::Table(ui.clone()),
                        "sound" => Value::Table(sound.clone()),
                        "net" => Value::Table(net.clone()),
                        "hud" => Value::Table(hud.clone()),
                        "stage" => Value::Table(stage.clone()),
                        "saves" => Value::Table(saves.clone()),
                        "shop" => Value::Table(shop.clone()),
                        "command" => Value::Table(command.clone()),
                        "test" => Value::Table(t2.clone()),
                        "sky" => Value::Table(sky.clone()),
                        "power" => Value::Table(power.clone()),
                        "portals" => Value::Table(portals.clone()),
                        "holo" => Value::Table(holo.clone()),
                        "arena" => Value::Table(arena.clone()),
                        _ => Value::Table(tweak_mod.clone()),
                    });
                }
                own_file(lua, &files, &cache, &name)
            })?;
            lua.globals().set("require", req)?;
            let st = state.clone();
            print_to(&lua, move |line| {
                let mut s = st.lock().unwrap();
                s.log.push(line);
                if s.log.len() > 200 {
                    s.log.remove(0);
                }
            })?;
            lock_down(&lua)?;
            Ok((world, base, game, test_harness, kept_portals, kept_holo, kept_arena))
        };
        let (world, base, game, test_harness, portals, holo, arena) = setup().map_err(|e| e.to_string())?;
        let main = creation.manifest.main.clone();
        let src = creation.files.get(&main).ok_or_else(|| format!("{} has no {main}", creation.manifest.name))?;
        // creatures' tables by id, for world.get_creature
        let by_id = lua.create_table().map_err(|e| e.to_string())?;
        let mut vm = Vm {
            lua,
            world,
            portals,
            holo,
            arena,
            base,
            game,
            shared,
            waiting,
            actions: creation.manifest.actions.clone(),
            functions: creation.manifest.functions.clone(),
            state: state.clone(),
            kinds: vec![],
            shapes: BTreeMap::new(),
            kind_tables: HashMap::new(),
            test_harness,
            instances: HashMap::new(),
            by_id,
            knobs: vec![],
            log: vec![],
            error: None,
            errors: 0,
            paused: false,
            deadline,
            rng: Rng::new(crate::noise::seed_of(&creation.id)),
            load_ms: 0.0,
            tick_ms: 0.0,
            tick_peak: 0.0,
            shown: (0.0, 0.0, 0),
            ticks: 0,
            built_in: false,
            owed: 0.0,
        };
        // the top level runs with the read-only parts of the world reachable
        let mut scratch_vox = Voxels::empty(0);
        let mut scratch_herd = Herd::default();
        let mut out = Outbox::default();
        let mut log = Vec::new();
        let r = vm.session(&mut scratch_vox, &mut scratch_herd, &[], &mut out, &creation.id, 0.0, &mut log, |lua, _| {
            lua.load(src.as_str()).set_name(format!("@{main}")).exec()
        });
        let mut s = state.lock().unwrap();
        // one being borrowed from may trip over something this world hasn't
        // got: the creatures it had defined by then will do
        if !borrowing || s.kinds.is_empty() {
            r?;
        }
        vm.shapes = std::mem::take(&mut s.shapes);
        for (k, t) in s.kinds.drain(..) {
            if let Some(t) = t {
                vm.kind_tables.insert(k.name.clone(), t);
            }
            vm.kinds.push(k);
        }
        vm.knobs = std::mem::take(&mut s.knobs);
        vm.log.extend(std::mem::take(&mut s.log));
        vm.log.extend(log);
        vm.load_ms = started.elapsed().as_secs_f32() * 1000.0;
        Ok(vm)
    }

    /// Runs `f` with the API's world functions bound to this tick's state.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn session<R>(
        &mut self,
        voxels: &mut Voxels,
        herd: &mut Herd,
        players: &[PlayerInfo],
        out: &mut Outbox,
        creation: &str,
        time: f64,
        log: &mut Vec<String>,
        f: impl FnOnce(&Lua, &Self) -> mlua::Result<R>,
    ) -> Result<R, String> {
        let budget = if time == 0.0 { LOAD_BUDGET } else { TICK_BUDGET };
        // generous while the API is set up; the creation's own time starts below
        *self.deadline.lock().unwrap() = Slice::new(LOAD_BUDGET);
        let kinds = self.kinds.clone();
        let mut rng = self.rng.clone();
        let ctx = RefCell::new(Ctx { voxels, herd, players, out, creation, kinds: &kinds, time, rng: &mut rng, log });
        let world = self.world.clone();
        let base = self.base.clone();
        let game = self.game.clone();
        let portals = self.portals.clone();
        let holo = self.holo.clone();
        let arena = self.arena.clone();
        let shared = self.shared.clone();
        let kind_tables = self.kind_tables.clone();
        let waiting = self.waiting.clone();
        let r = self.lua.scope(|s| {
            let c = &ctx;
            let id_of = |t: &Table| -> mlua::Result<u64> { t.raw_get::<Option<u64>>("id")?.ok_or_else(|| bad("call this with a colon: self:walk_to(...)")) };
            // ---- world ----
            {
                // portals 0.2: what a sign says, so an arch can name its world
                let sh = shared.clone();
                portals.set(
                    "sign",
                    s.create_function(move |_, (at, lines): (Value, Vec<String>)| {
                        let at = vec_of(&at).ok_or_else(|| bad("portals.sign needs a position"))?.floor().as_ivec3();
                        let mut ctx = c.borrow_mut();
                        // only a server of several worlds
                        if sh.lock().unwrap().portal_list.is_empty() {
                            return Ok(false);
                        }
                        // empty space with a wall behind (to the north) gets a
                        // sign hung on it, facing south
                        if ctx.voxels.at(at) == blocks::AIR && blocks::is_opaque(ctx.voxels.at(at - IVec3::Z)) {
                            ctx.voxels.set(at, blocks::WALL_SIGN);
                        }
                        if !crate::holders::is_sign(ctx.voxels.at(at)) {
                            return Ok(false);
                        }
                        let lines = lines.iter().take(crate::holders::LINES).map(|l| l.chars().filter(|c| !c.is_control()).take(crate::holders::LINE_LEN).collect()).collect();
                        let note = crate::holders::Note { lines, things: vec![] };
                        if ctx.voxels.notes.get(&at) != Some(&note) {
                            ctx.voxels.set_note(at, note);
                        }
                        Ok(true)
                    })?,
                )?;
            }
            // arena 0.1 and on: mini games' areas, putting maps back, players' modes
            {
                use crate::arena::{Area, Rule};
                let creation = c.borrow().creation.to_string();
                let key_of = move |key: &str| -> mlua::Result<String> {
                    let key: String = key.chars().filter(|c| !c.is_control()).collect();
                    if key.is_empty() {
                        return Err(bad("arena needs a key: a short name of your own for the area"));
                    }
                    Ok(format!("{creation}/{key}").chars().take(crate::arena::KEY_LEN).collect())
                };
                let corners = |what: &str, spec: &Table| -> mlua::Result<(IVec3, IVec3)> {
                    let a = vec_of(&spec.get::<Value>("min")?).ok_or_else(|| bad(format!("{what} needs `min`, a corner")))?.floor().as_ivec3();
                    let b = vec_of(&spec.get::<Value>("max")?).ok_or_else(|| bad(format!("{what} needs `max`, the other corner")))?.floor().as_ivec3();
                    let (min, max) = (a.min(b), a.max(b));
                    if (max - min).max_element() >= crate::arena::MAX_SIDE {
                        return Err(bad(format!("{what}: an area is {} blocks a side at most", crate::arena::MAX_SIDE)));
                    }
                    Ok((min, max))
                };
                let kf = key_of.clone();
                arena.set("area", s.create_function(move |_, (key, spec): (String, Table)| {
                    let key = kf(&key)?;
                    let (min, max) = corners("arena.area", &spec)?;
                    let rule = match spec.get::<Option<String>>("rule")? {
                        None => Rule::Placed,
                        Some(n) => Rule::by_name(&n).ok_or_else(|| bad("arena.area's rule is \"all\", \"placed\" or \"open\""))?,
                    };
                    let players = spec.get::<Option<Vec<u32>>>("players")?.map(|ps| ps.into_iter().collect());
                    let mut breaks = std::collections::HashSet::new();
                    for n in spec.get::<Option<Vec<String>>>("breaks")?.unwrap_or_default() {
                        let id = blocks::by_name(&n).ok_or_else(|| bad(format!("arena.area's breaks: there's no block called \"{n}\"")))?;
                        breaks.insert(blocks::base(id));
                    }
                    let pvp = spec.get::<Option<bool>>("pvp")?.unwrap_or(false);
                    c.borrow_mut().voxels.arena.put(Area { key, min, max, rule, players, breaks, pvp }).map_err(bad)?;
                    Ok(true)
                })?)?;
                let kf = key_of.clone();
                arena.set("remove", s.create_function(move |_, key: String| Ok(c.borrow_mut().voxels.arena.remove(&kf(&key)?)))?)?;
                let kf = key_of.clone();
                arena.set("reset", s.create_function(move |_, key: String| {
                    let key = kf(&key)?;
                    let mut ctx = c.borrow_mut();
                    let back = ctx.voxels.arena.take_back(&key);
                    let mut n = 0;
                    for (p, b) in &back {
                        if ctx.voxels.set(*p, *b) {
                            n += 1;
                        }
                    }
                    // putting back is itself a change; it isn't one to undo
                    for (p, _) in &back {
                        ctx.voxels.arena.journal.remove(p);
                    }
                    Ok(n)
                })?)?;
                let kf = key_of.clone();
                arena.set("keep", s.create_function(move |_, key: String| {
                    c.borrow_mut().voxels.arena.forget(&kf(&key)?);
                    Ok(())
                })?)?;
                arena.set("placed", s.create_function(move |_, p: Value| {
                    let p = vec_of(&p).ok_or_else(|| bad("arena.placed needs a position"))?.floor().as_ivec3();
                    Ok(c.borrow().voxels.arena.placed(p))
                })?)?;
                let dl = self.deadline.clone();
                arena.set("fill", s.create_function(move |_, (a, b, name): (Value, Value, String)| {
                    let a = vec_of(&a).ok_or_else(|| bad("arena.fill needs two corners"))?.floor().as_ivec3();
                    let b = vec_of(&b).ok_or_else(|| bad("arena.fill needs two corners"))?.floor().as_ivec3();
                    let (min, max) = (a.min(b), a.max(b));
                    let d = (max - min).as_i64vec3() + 1;
                    if d.x * d.y * d.z > crate::arena::MAX_FILL as i64 {
                        return Err(bad(format!("arena.fill changes {} blocks at most at once", crate::arena::MAX_FILL)));
                    }
                    let id = blocks::by_name(&name).ok_or_else(|| bad(format!("there's no block called \"{name}\"")))?;
                    let mut ctx = c.borrow_mut();
                    let mut n = 0;
                    // a piece at a time, chunk by chunk, skipping chunks that are already
                    // all that block (clearing sky that's already air costs nothing)
                    let chunk = |v: i32| v.div_euclid(32);
                    for cx in chunk(min.x)..=chunk(max.x) {
                        for cz in chunk(min.z)..=chunk(max.z) {
                            // land made from the seed for the fill isn't the creation's time
                            let key = bevy::math::IVec2::new(cx, cz);
                            if !ctx.voxels.has(key) {
                                let t = Instant::now();
                                ctx.voxels.ensure(key);
                                dl.lock().unwrap().grant(t.elapsed());
                            }
                            for cy in chunk(min.y)..=chunk(max.y) {
                                if ctx.voxels.uniform(IVec3::new(cx, cy, cz)) == Some(id) {
                                    continue;
                                }
                                let lo = IVec3::new(cx, cy, cz) * 32;
                                let (a, b) = (lo.max(min), (lo + 31).min(max));
                                for y in a.y..=b.y {
                                    for z in a.z..=b.z {
                                        for x in a.x..=b.x {
                                            if ctx.voxels.set(IVec3::new(x, y, z), id) {
                                                n += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Ok(n)
                })?)?;
                let sh = shared.clone();
                arena.set("confine", s.create_function(move |_, (player, lo, hi): (Value, Option<Value>, Option<Value>)| {
                    let player = pid_of(&player)?;
                    let to = match (lo, hi) {
                        (Some(Value::Vector(a)), Some(Value::Vector(b))) => {
                            let (a, b) = (Vec3::new(a.x(), a.y(), a.z()), Vec3::new(b.x(), b.y(), b.z()));
                            if !a.is_finite() || !b.is_finite() {
                                return Err(bad("arena.confine wants finite corners"));
                            }
                            Some((a.min(b), a.max(b)))
                        }
                        (None, None) => None,
                        _ => return Err(bad("arena.confine(player, min, max) takes two vectors, or none to let them go")),
                    };
                    let mut s = sh.lock().unwrap();
                    if !s.names.contains_key(&player) {
                        return Ok(false);
                    }
                    s.arena_confines.retain(|m| m.0 != player);
                    s.arena_confines.push((player, to));
                    Ok(true)
                })?)?;
                let sh = shared.clone();
                arena.set("mode", s.create_function(move |_, (player, mode): (Value, Option<String>)| {
                    let player = pid_of(&player)?;
                    let (kept, watch) = match mode.as_deref() {
                        None => (None, false),
                        Some("survival") => (Some(true), false),
                        Some("creative") => (Some(false), false),
                        Some("spectator") => (Some(false), true),
                        Some(_) => return Err(bad("arena.mode is \"survival\", \"creative\", \"spectator\" or nil")),
                    };
                    let mut s = sh.lock().unwrap();
                    if !s.names.contains_key(&player) {
                        return Ok(false);
                    }
                    s.arena_modes.retain(|m| m.0 != player);
                    s.arena_modes.push((player, kept, watch));
                    Ok(true)
                })?)?;
            }
            // holo 0.1: gates and titles that hang in the world (`crate::holo`)
            {
                let creation = c.borrow().creation.to_string();
                let key_of = move |key: &str| -> mlua::Result<String> {
                    let key: String = key.chars().filter(|c| !c.is_control()).collect();
                    if key.is_empty() {
                        return Err(bad("holo needs a key: a short name of your own for this one"));
                    }
                    Ok(format!("{creation}/{key}").chars().take(crate::holo::KEY_LEN).collect())
                };
                let mine = {
                    let creation = c.borrow().creation.to_string();
                    move |k: &str| k.starts_with(&format!("{creation}/"))
                };
                let kf = key_of.clone();
                holo.set("gate", s.create_function(move |_, (key, spec): (String, Table)| {
                    let key = kf(&key)?;
                    let at = vec_of(&spec.get::<Value>("at")?).ok_or_else(|| bad("holo.gate needs `at`, a position: the middle of the bottom of the opening"))?;
                    let style = match spec.get::<Option<String>>("style")? {
                        None => crate::holo::GateStyle::Glyph,
                        Some(n) => crate::holo::GateStyle::by_name(&n).ok_or_else(|| bad("holo.gate's style is \"rift\", \"glyph\" or \"voxel\""))?,
                    };
                    let facing = match spec.get::<Option<String>>("facing")? {
                        None => 2,
                        Some(f) => blocks::QUARTERS.iter().position(|q| *q == f.as_str()).ok_or_else(|| bad(format!("holo.gate's facing is one of {}", blocks::QUARTERS.join(", "))))? as u8,
                    };
                    // holo 0.2: `toward`, a position the front turns to face
                    let yaw = match spec.get::<Value>("toward")? {
                        Value::Nil => None,
                        v => {
                            let t = vec_of(&v).ok_or_else(|| bad("holo.gate's toward is a position for its front to face"))?;
                            let (dx, dz) = (t.x - at.x, t.z - at.z);
                            if dx.abs() + dz.abs() < 1e-3 {
                                return Err(bad("holo.gate's toward needs to be somewhere other than the gate"));
                            }
                            Some(dx.atan2(dz))
                        }
                    };
                    let colour = |name: &str| -> mlua::Result<Option<crate::holo::Rgb>> {
                        match spec.get::<Option<String>>(name)? {
                            None => Ok(None),
                            Some(t) => crate::holo::parse_colour(&t).map(Some).ok_or_else(|| bad(format!("holo.gate's {name} is a color like \"#33ccff\""))),
                        }
                    };
                    let (d1, d2) = crate::holo::colours_for(&key, style);
                    // older games draw `facing` alone, so it's the nearest quarter
                    let facing = match yaw {
                        Some(y) => crate::holo::quarter_of(y),
                        None => facing,
                    };
                    let gate = crate::holo::Gate {
                        at: at.to_array(),
                        facing,
                        yaw,
                        style,
                        w: spec.get::<Option<f32>>("width")?.unwrap_or(5.0).round().clamp(1.0, 255.0) as u8,
                        h: spec.get::<Option<f32>>("height")?.unwrap_or(5.0).round().clamp(1.0, 255.0) as u8,
                        c1: colour("color")?.unwrap_or(d1),
                        c2: colour("color2")?.unwrap_or(d2),
                        frame: spec.get::<Option<bool>>("frame")?.unwrap_or(style == crate::holo::GateStyle::Glyph),
                    }
                    .tidy();
                    let mut ctx = c.borrow_mut();
                    Ok(ctx.voxels.put_gate(key, gate))
                })?)?;
                let kf = key_of.clone();
                holo.set("title", s.create_function(move |_, (key, spec): (String, Table)| {
                    let key = kf(&key)?;
                    let at = vec_of(&spec.get::<Value>("at")?).ok_or_else(|| bad("holo.title needs `at`, a position: the middle of the bottom of the title"))?;
                    let style = match spec.get::<Option<String>>("style")? {
                        None => crate::holo::TitleStyle::Glyph,
                        Some(n) => crate::holo::TitleStyle::by_name(&n).ok_or_else(|| bad("holo.title's style is \"rift\", \"glyph\", \"voxel\" or \"graffiti\""))?,
                    };
                    let color = match spec.get::<Option<String>>("color")? {
                        None => [120, 220, 255],
                        Some(t) => crate::holo::parse_colour(&t).ok_or_else(|| bad("holo.title's color is a color like \"#33ccff\""))?,
                    };
                    let title = crate::holo::Title {
                        at: at.to_array(),
                        style,
                        text: spec.get::<Option<String>>("text")?.unwrap_or_default(),
                        line2: spec.get::<Option<String>>("line2")?.unwrap_or_default(),
                        width: spec.get::<Option<f32>>("width")?.unwrap_or(9.0),
                        color,
                    }
                    .tidy();
                    let mut ctx = c.borrow_mut();
                    Ok(ctx.voxels.put_title(key, title))
                })?)?;
                let kf = key_of.clone();
                holo.set("remove", s.create_function(move |_, key: String| {
                    let key = kf(&key)?;
                    Ok(c.borrow_mut().voxels.remove_holo(&key))
                })?)?;
                let own = mine.clone();
                holo.set("clear", s.create_function(move |_, ()| {
                    let mut ctx = c.borrow_mut();
                    let keys: Vec<String> = ctx.voxels.holos.gates.keys().chain(ctx.voxels.holos.titles.keys()).filter(|k| own(k)).cloned().collect();
                    let mut n = 0;
                    for k in keys {
                        n += ctx.voxels.remove_holo(&k) as u32;
                    }
                    Ok(n)
                })?)?;
                let own = mine.clone();
                holo.set("list", s.create_function(move |lua, ()| {
                    let ctx = c.borrow();
                    let out = lua.create_table()?;
                    let mut i = 1;
                    for (k, kind) in ctx.voxels.holos.gates.keys().map(|k| (k, "gate")).chain(ctx.voxels.holos.titles.keys().map(|k| (k, "title"))) {
                        if own(k) {
                            let t = lua.create_table()?;
                            t.set("key", k.split_once('/').map_or(k.as_str(), |(_, k)| k))?;
                            t.set("kind", kind)?;
                            out.set(i, t)?;
                            i += 1;
                        }
                    }
                    Ok(out)
                })?)?;
                // what's written on the sign at a place, so a plaque can take its name from one
                holo.set("sign", s.create_function(move |lua, (at, lines): (Value, Option<Vec<String>>)| {
                    let at = vec_of(&at).ok_or_else(|| bad("holo.sign needs a position"))?.floor().as_ivec3();
                    let mut ctx = c.borrow_mut();
                    if !crate::holders::is_sign(ctx.voxels.at(at)) {
                        return Ok(None);
                    }
                    // with lines, writes them first (a creation can word a sign)
                    if let Some(lines) = lines {
                        let lines = crate::holders::tidy(&lines);
                        crate::holders::write(ctx.voxels, at, lines);
                    }
                    let t = lua.create_table()?;
                    for (i, l) in ctx.voxels.notes.get(&at).map(|n| n.lines.clone()).unwrap_or_default().into_iter().enumerate() {
                        t.set(i + 1, l)?;
                    }
                    Ok(Some(t))
                })?)?;
            }
            world.set("block", s.create_function(move |_, p: Value| {
                let p = vec_of(&p).ok_or_else(|| bad("world.block needs a position"))?;
                Ok(blocks::block(c.borrow().voxels.at(p.floor().as_ivec3())).name)
            })?)?;
            let dl = self.deadline.clone();
            world.set("set_block", s.create_function(move |_, (p, name, facing): (Value, String, Option<String>)| {
                let p = vec_of(&p).ok_or_else(|| bad("world.set_block needs a position"))?.floor().as_ivec3();
                let Some(id) = blocks::by_name(&name) else {
                    if items::by_name(&name).is_some_and(items::is_item) {
                        return Err(bad(format!("{name} is something to hold, not a block to put down")));
                    }
                    return Err(bad(format!("there's no block called \"{name}\"")));
                };
                let mut ctx = c.borrow_mut();
                // land made from the seed to put it on isn't the creation's time
                let key = bevy::math::IVec2::new(p.x.div_euclid(32), p.z.div_euclid(32));
                if !ctx.voxels.has(key) {
                    let t = Instant::now();
                    ctx.voxels.ensure(key);
                    dl.lock().unwrap().grant(t.elapsed());
                }
                // a block that turns faces the way it's told, or the way
                // the one it takes the place of faced (world 0.15)
                let q = match facing {
                    Some(f) => blocks::QUARTERS.iter().position(|q| *q == f.as_str()).ok_or_else(|| bad(format!("world.set_block's facing is one of {}", blocks::QUARTERS.join(", "))))? as u8,
                    None => blocks::facing(ctx.voxels.at(p)).unwrap_or(0),
                };
                // a door or a bed is put down whole (and comes away whole)
                Ok(!ctx.voxels.place(p, blocks::turned(id, q)).is_empty())
            })?)?;
            // world 0.43: fells a tree: its logs leave the world and fall
            // together as one thing, landing as logs where they lie
            {
                let sh = shared.clone();
                world.set("fell", s.create_function(move |_, (at, side, logs, hurt): (Value, Value, Table, Option<f32>)| {
                    let at = vec_of(&at).ok_or_else(|| bad("world.fell needs the stump's position"))?.floor().as_ivec3();
                    let side = vec_of(&side).ok_or_else(|| bad("world.fell needs the way it falls"))?;
                    let mut ctx = c.borrow_mut();
                    let mut shared = sh.lock().unwrap();
                    // a log that already fell and lies there is just a log
                    if let Some(i) = shared.fallen.iter().position(|p| *p == at) {
                        shared.fallen.remove(i);
                        return Ok(false);
                    }
                    let mut cells = vec![];
                    for v in logs.sequence_values::<Value>().take(crate::trunk::MOST) {
                        let p = vec_of(&v?).ok_or_else(|| bad("world.fell's logs are positions"))?.floor().as_ivec3();
                        let id = ctx.voxels.at(p);
                        if blocks::is_log(id) && (p - at).abs().max_element() <= 24 && !shared.fallen.contains(&p) {
                            cells.push((p, id));
                        }
                    }
                    if cells.is_empty() {
                        return Ok(false);
                    }
                    // the leaves joined to the logs come down with them
                    let mut seen: std::collections::HashSet<IVec3> = cells.iter().map(|(p, _)| *p).collect();
                    let mut queue: std::collections::VecDeque<(IVec3, u8)> = cells.iter().map(|(p, _)| (*p, 0)).collect();
                    while let Some((p, d)) = queue.pop_front() {
                        if d >= 6 || cells.len() >= crate::trunk::MOST_CELLS {
                            continue;
                        }
                        for n in [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z] {
                            let q = p + n;
                            if (q - at).abs().max_element() > 24 || !seen.insert(q) {
                                continue;
                            }
                            let id = ctx.voxels.at(q);
                            if blocks::is_leaves(id) && cells.len() < crate::trunk::MOST_CELLS {
                                cells.push((q, id));
                                queue.push_back((q, d + 1));
                            }
                        }
                    }
                    for (p, _) in &cells {
                        ctx.voxels.place(*p, blocks::AIR);
                    }
                    let pivot = at.as_vec3() + Vec3::splat(0.5);
                    let cells = cells.into_iter().map(|(p, id)| (p - at, id)).collect();
                    if shared.trunks_out.len() >= crate::trunk::MOST_TRUNKS {
                        return Ok(false);
                    }
                    shared.trunks_out.push((pivot, Vec3::new(side.x, 0.0, side.z), cells, hurt.unwrap_or(0.0).clamp(0.0, MAX_HURT as f32)));
                    Ok(true)
                })?)?;
            }
            // world 0.41: breaks a block as a player would: what it gives goes
            // to their pockets by what `world.drops` said (a vein miner's)
            {
                let sh = shared.clone();
                world.set("break_block", s.create_function(move |_, (player, p): (Value, Value)| {
                    let pid = pid_of(&player)?;
                    let p = vec_of(&p).ok_or_else(|| bad("world.break_block needs a position"))?.floor().as_ivec3();
                    let mut ctx = c.borrow_mut();
                    let here = ctx.voxels.at(p);
                    if here == blocks::AIR || here == blocks::WATER || blocks::is_water(here) || blocks::block(here).hardness < 0.0 {
                        return Ok(false);
                    }
                    let roll = ctx.rng.next();
                    let mut shared = sh.lock().unwrap();
                    // the last one said counts, as in `drops()`
                    let mut said: BTreeMap<blocks::BlockId, (u64, items::Drop)> = BTreeMap::new();
                    for ((b, _), &(n, d)) in &shared.drops {
                        if said.get(b).is_none_or(|e| e.0 < n) {
                            said.insert(*b, (n, d));
                        }
                    }
                    let rules = items::Rules { digging: Default::default(), drops: said.into_iter().map(|(b, (_, d))| (b, d)).collect() };
                    let gives = rules.gives(here, roll);
                    if let (Some((t, n)), Some(pockets)) = (gives, shared.pockets.get_mut(&pid)) {
                        if pockets.survival {
                            pockets.give(t, n);
                        }
                    }
                    drop(shared);
                    Ok(!ctx.voxels.place(p, blocks::AIR).is_empty())
                })?)?;
            }
            world.set("is_open", s.create_function(move |_, p: Value| {
                let p = vec_of(&p).ok_or_else(|| bad("world.is_open needs a position"))?;
                Ok(blocks::hinged(c.borrow().voxels.at(p.floor().as_ivec3())).map(|(_, h)| h.open()))
            })?)?;
            world.set("set_open", s.create_function(move |_, (p, open): (Value, bool)| {
                let p = vec_of(&p).ok_or_else(|| bad("world.set_open needs a position"))?.floor().as_ivec3();
                let mut ctx = c.borrow_mut();
                let here = ctx.voxels.at(p);
                if blocks::hinged(here).is_none() {
                    return Err(bad(format!("world.set_open opens doors and trapdoors, and that's {}", blocks::block(here).name)));
                }
                Ok(ctx.voxels.set_open(p, open))
            })?)?;
            world.set("facing", s.create_function(move |_, p: Value| {
                let p = vec_of(&p).ok_or_else(|| bad("world.facing needs a position"))?;
                Ok(blocks::facing(c.borrow().voxels.at(p.floor().as_ivec3())).map(|q| blocks::QUARTERS[q as usize]))
            })?)?;
            world.set("top", s.create_function(move |_, (x, z): (f32, f32)| Ok(c.borrow().voxels.top(x.floor() as i32, z.floor() as i32)))?)?;
            // world 0.33: which place a spot is in, the island's world or the
            // Long Dusk past it
            world.set("place", s.create_function(move |_, p: Value| {
                let p = vec_of(&p).ok_or_else(|| bad("world.place needs a position"))?;
                Ok(world::Place::at(p).id())
            })?)?;
            world.set("biome", s.create_function(move |_, p: Value| {
                let p = vec_of(&p).ok_or_else(|| bad("world.biome needs a position"))?;
                Ok(biome_id(world::biome(c.borrow().voxels.seed, p.x.floor(), p.z.floor())))
            })?)?;
            world.set("find_block", s.create_function(move |_, (p, radius, name): (Value, f32, String)| find_block(&*c.borrow().voxels, &p, radius, &name))?)?;
            world.set("find_light", s.create_function(move |_, (p, radius): (Value, f32)| {
                let p = vec_of(&p).ok_or_else(|| bad("world.find_light needs a position"))?.floor().as_ivec3();
                let r = radius.clamp(0.0, 16.0) as i32;
                let ctx = c.borrow();
                // the blocks that give light, at their middles, and (world
                // 0.27) creatures with a lit part, where that part is
                let lit = ctx.herd.bodies.values().filter_map(crate::creatures::light_of).map(|(at, ..)| (at.floor().as_ivec3(), at));
                let best = ctx.voxels.lanterns.iter().map(|q| (*q, q.as_vec3() + Vec3::splat(0.5))).chain(lit)
                    .map(|(q, at)| ((q - p).length_squared(), q, at))
                    .filter(|(d, q, _)| *d <= r * r && (*q - p).abs().max_element() <= r)
                    .min_by(|a, b| (a.0, a.1.x, a.1.y, a.1.z).cmp(&(b.0, b.1.x, b.1.y, b.1.z)).then(a.2.x.total_cmp(&b.2.x)).then(a.2.z.total_cmp(&b.2.z)));
                Ok(best.map(|(_, _, at)| vector(at)))
            })?)?;
            world.set("players", s.create_function(move |lua, ()| {
                let t = lua.create_table()?;
                for (i, p) in c.borrow().players.iter().enumerate() {
                    t.raw_set(i + 1, player_table(lua, p)?)?;
                }
                Ok(t)
            })?)?;
            world.set("nearest_player", s.create_function(move |lua, (p, radius): (Value, Option<f32>)| {
                let p = vec_of(&p).ok_or_else(|| bad("world.nearest_player needs a position"))?;
                let r = radius.unwrap_or(1e9);
                let ctx = c.borrow();
                let best = ctx.players.iter().map(|q| (q.pos.distance(p), q)).filter(|(d, _)| *d <= r).min_by(|a, b| a.0.total_cmp(&b.0));
                match best {
                    Some((_, q)) => Ok(Value::Table(player_table(lua, q)?)),
                    None => Ok(Value::Nil),
                }
            })?)?;
            // world 0.19: shots, flown by the host until they land
            let (sh, w) = (shared.clone(), waiting.clone());
            world.set("shoot", s.create_function(move |_, (player, opts, landed): (Value, Table, Option<Function>)| {
                let pid = pid_of(&player)?;
                let mut ctx = c.borrow_mut();
                let Some(p) = ctx.players.iter().find(|p| p.id == pid) else { return Ok(None) };
                let from = p.pos;
                let aim = opts.get::<Value>("aim").ok().as_ref().and_then(vec_of).filter(|a| a.is_finite() && a.length() > 1e-3).ok_or_else(|| bad("world.shoot needs an aim, the way to shoot"))?.normalize();
                // from about the eyes, a little ahead
                let pos = from + Vec3::Y * 1.5 + aim * 0.4;
                launch(&mut ctx, &sh, &w, &opts, pos, aim, pid, None, landed).map(Some)
            })?)?;
            // world 0.45: a blow at a place for a player, which hits every creature
            // of another creation within reach as that player's own hit would
            // (a power for a shot: handlers see it as `shot.power`)
            world.set("strike", s.create_function(move |_, (player, at, radius, power): (Value, Value, f32, f32)| {
                let pid = pid_of(&player)?;
                let at = vec_of(&at).filter(|a| a.is_finite()).ok_or_else(|| bad("world.strike needs a position"))?;
                let mut ctx = c.borrow_mut();
                if ctx.players.iter().all(|p| p.id != pid) {
                    return Ok(false);
                }
                let creation = ctx.creation.to_string();
                if ctx.out.strikes.iter().filter(|k| k.creation == creation).count() >= MAX_STRIKES {
                    return Ok(false);
                }
                ctx.out.strikes.push(Strike { player: pid, creation, at, radius: radius.clamp(0.1, 12.0), power: power.clamp(0.0, 20.0) });
                Ok(true)
            })?)?;
            world.set("say", s.create_function(move |_, text: String| {
                c.borrow_mut().out.toasts.push(text.chars().take(120).collect());
                Ok(())
            })?)?;
            let sh = shared.clone();
            world.set("sharing", s.create_function(move |_, ()| Ok(sh.lock().unwrap().sharing))?)?;
            world.set("time", s.create_function(move |_, ()| Ok(c.borrow().time))?)?;
            world.set("random", s.create_function(move |_, (lo, hi): (Option<f64>, Option<f64>)| {
                let r = c.borrow_mut().rng.next() as f64;
                Ok(match (lo, hi) {
                    (Some(a), Some(b)) => a + r * (b - a),
                    (Some(b), None) => r * b,
                    _ => r,
                })
            })?)?;
            let kt = kind_tables.clone();
            world.set("spawn", s.create_function(move |_, (kind, p): (Table, Value)| {
                let name: String = kind.get("name")?;
                let p = vec_of(&p).ok_or_else(|| bad("world.spawn needs a position"))?;
                let mut ctx = c.borrow_mut();
                let def = ctx.kinds.iter().find(|k| k.name == name).cloned().ok_or_else(|| bad("world.spawn needs a creature made with world.creature"))?;
                let creation = ctx.creation.to_string();
                if ctx.herd.bodies.values().filter(|b| b.creation == creation).count() >= MAX_CREATURES {
                    return Err(bad("a creation can have at most 64 creatures at once"));
                }
                let _ = &kt;
                let p = clear_of(ctx.voxels, def.half, p);
                Ok(ctx.herd.spawn(&creation, &def, p))
            })?)?;
            world.set("creatures", s.create_function(move |_, kind: Option<Table>| {
                let name: Option<String> = match kind { Some(k) => k.get("name")?, None => None };
                let ctx = c.borrow();
                let ids: Vec<u64> = ctx.herd.bodies.values().filter(|b| b.creation == ctx.creation && name.as_ref().is_none_or(|n| *n == b.kind)).map(|b| b.id).collect();
                Ok(ids)
            })?)?;
            // world 0.54: a creature's own table, from its id
            let kt = self.kind_tables.clone();
            let by_id = self.by_id.clone();
            world.set("get_creature", s.create_function(move |lua, id: u64| {
                let ctx = c.borrow();
                let Some(b) = ctx.herd.bodies.get(&id).filter(|b| b.creation == ctx.creation) else { return Ok(None) };
                let t = match by_id.raw_get::<Option<Table>>(id)? {
                    Some(t) => t,
                    None => {
                        let Some(kind) = kt.get(&b.kind) else { return Ok(None) };
                        let t = creature_table(lua, kind, id)?;
                        by_id.raw_set(id, t.clone())?;
                        t
                    }
                };
                fill_creature(lua, &t, b, ctx.players)?;
                Ok(Some(t))
            })?)?;
            // world 0.49: hitching by id, for creatures of this creation
            world.set("hitch", s.create_function(move |_, (follower, leader, opts): (u64, u64, Option<Table>)| {
                let (slack, rigid) = match opts {
                    Some(o) => (o.get::<Option<f32>>("slack")?.filter(|v| v.is_finite()).unwrap_or(0.6), o.get::<Option<bool>>("rigid")?.unwrap_or(false)),
                    None => (0.6, false),
                };
                let mut ctx = c.borrow_mut();
                let mine = |ctx: &Ctx, i: u64| ctx.herd.bodies.get(&i).is_some_and(|b| b.creation == ctx.creation);
                if !mine(&ctx, follower) || !mine(&ctx, leader) {
                    return Ok((false, Some("a creation hitches only its own creatures".to_string())));
                }
                Ok(match ctx.herd.hitch(follower, leader, slack, rigid) {
                    Ok(()) => (true, None),
                    Err(e) => (false, Some(e.to_string())),
                })
            })?)?;
            world.set("unhitch", s.create_function(move |_, id: u64| {
                let mut ctx = c.borrow_mut();
                let creation = ctx.creation.to_string();
                Ok(ctx.herd.bodies.get_mut(&id).filter(|b| b.creation == creation).and_then(|b| b.hitch.take()).is_some())
            })?)?;
            world.set("hitched", s.create_function(move |_, id: u64| {
                let ctx = c.borrow();
                let behind = ctx.herd.bodies.values().find(|b| b.hitch.is_some_and(|h| h.to == id)).map(|b| b.id);
                Ok((ctx.herd.bodies.get(&id).and_then(|b| b.hitch).map(|h| h.to), behind))
            })?)?;
            // ---- a creature's own methods (self:...) ----
            base.set("walk_to", s.create_function(move |_, (me, p, speed): (Table, Value, Option<f32>)| {
                let id = id_of(&me)?;
                let p = vec_of(&p).ok_or_else(|| bad("walk_to needs a position"))?;
                if let Some(b) = c.borrow_mut().herd.bodies.get_mut(&id) {
                    b.goal = Some(p);
                    b.wander = false;
                    // walking ends a path (world 0.23)
                    b.path.clear();
                    if let Some(s) = speed {
                        b.speed = s.clamp(0.0, 20.0);
                    }
                }
                Ok(())
            })?)?;
            base.set("wander", s.create_function(move |_, (me, speed): (Table, Option<f32>)| {
                let id = id_of(&me)?;
                if let Some(b) = c.borrow_mut().herd.bodies.get_mut(&id) {
                    b.wander = true;
                    b.path.clear();
                    if let Some(s) = speed {
                        b.speed = s.clamp(0.0, 20.0);
                    }
                }
                Ok(())
            })?)?;
            base.set("stop", s.create_function(move |_, me: Table| {
                let id = id_of(&me)?;
                if let Some(b) = c.borrow_mut().herd.bodies.get_mut(&id) {
                    b.goal = None;
                    b.wander = false;
                    b.path.clear();
                }
                Ok(())
            })?)?;
            base.set("hop", s.create_function(move |_, (me, power): (Table, Option<f32>)| {
                let id = id_of(&me)?;
                if let Some(b) = c.borrow_mut().herd.bodies.get_mut(&id) {
                    if b.on_ground {
                        b.vel.y = 7.0 * power.unwrap_or(1.0).clamp(0.0, 3.0);
                    }
                }
                Ok(())
            })?)?;
            // world 0.9: fliers, and changing into another kind
            base.set("climb", s.create_function(move |_, (me, speed): (Table, f32)| {
                let id = id_of(&me)?;
                if !speed.is_finite() {
                    return Err(bad("climb takes a speed in blocks a second"));
                }
                let mut ctx = c.borrow_mut();
                let Some(b) = ctx.herd.bodies.get_mut(&id) else { return Ok(false) };
                // fliers, and (world 0.31) swimmers
                if !b.flies && !b.swims {
                    return Ok(false);
                }
                b.climb = speed.clamp(-crate::creatures::MAX_CLIMB, crate::creatures::MAX_CLIMB);
                Ok(true)
            })?)?;
            // world 0.23: along a path, as a cart on rails
            base.set("follow", s.create_function(move |_, (me, points, speed, more): (Table, Option<Table>, Option<f32>, Option<bool>)| {
                use crate::creatures::{MAX_PATH, MAX_PATH_SPEED};
                let id = id_of(&me)?;
                let mut ctx = c.borrow_mut();
                let Some(b) = ctx.herd.bodies.get_mut(&id) else { return Ok(()) };
                if let Some(s) = speed {
                    if !s.is_finite() {
                        return Err(bad("follow's speed is in blocks a second"));
                    }
                    b.path_speed = s.clamp(0.0, MAX_PATH_SPEED);
                }
                if let Some(points) = points {
                    let mut add = Vec::new();
                    for v in points.sequence_values::<Value>() {
                        add.push(vec_of(&v?).filter(|p| p.is_finite()).ok_or_else(|| bad("follow takes a list of positions"))?);
                    }
                    let keep = if more.unwrap_or(false) { b.path.len() } else { 0 };
                    if keep + add.len() > MAX_PATH {
                        return Err(bad(format!("a path holds at most {MAX_PATH} points")));
                    }
                    b.path.truncate(keep);
                    b.path.extend(add);
                    if b.path.is_empty() {
                        // stopped where it is
                        b.along = 0.0;
                        b.vel = Vec3::ZERO;
                    }
                    b.goal = None;
                    b.wander = false;
                }
                Ok(())
            })?)?;
            // world 0.49: hitching creatures together
            base.set("hitch", s.create_function(move |_, (me, other, opts): (Table, Value, Option<Table>)| {
                let id = id_of(&me)?;
                let leader = match &other {
                    Value::Table(t) => id_of(t)?,
                    Value::Integer(n) if *n > 0 => *n as u64,
                    Value::Number(n) if *n >= 1.0 => *n as u64,
                    _ => return Err(bad("hitch takes the creature to hitch behind")),
                };
                let (slack, rigid) = match opts {
                    Some(o) => (o.get::<Option<f32>>("slack")?.filter(|v| v.is_finite()).unwrap_or(0.6), o.get::<Option<bool>>("rigid")?.unwrap_or(false)),
                    None => (0.6, false),
                };
                let mut ctx = c.borrow_mut();
                // a creation hitches only its own creatures
                let mine = |ctx: &Ctx, i: u64| ctx.herd.bodies.get(&i).is_some_and(|b| b.creation == ctx.creation);
                if !mine(&ctx, id) || !mine(&ctx, leader) {
                    return Ok((false, Some("a creation hitches only its own creatures".to_string())));
                }
                Ok(match ctx.herd.hitch(id, leader, slack, rigid) {
                    Ok(()) => (true, None),
                    Err(e) => (false, Some(e.to_string())),
                })
            })?)?;
            base.set("unhitch", s.create_function(move |_, me: Table| {
                let id = id_of(&me)?;
                Ok(c.borrow_mut().herd.bodies.get_mut(&id).and_then(|b| b.hitch.take()).is_some())
            })?)?;
            base.set("hitched", s.create_function(move |_, me: Table| {
                let id = id_of(&me)?;
                let ctx = c.borrow();
                let behind = ctx.herd.bodies.values().find(|b| b.hitch.is_some_and(|h| h.to == id)).map(|b| b.id);
                Ok((ctx.herd.bodies.get(&id).and_then(|b| b.hitch).map(|h| h.to), behind))
            })?)?;
            base.set("following", s.create_function(move |_, me: Table| {
                let id = id_of(&me)?;
                let ctx = c.borrow();
                Ok(ctx.herd.bodies.get(&id).map(|b| (crate::creatures::path_left(b), b.along, b.path.len())).unwrap_or((0.0, 0.0, 0)))
            })?)?;
            base.set("on_ground", s.create_function(move |_, me: Table| {
                let id = id_of(&me)?;
                Ok(c.borrow().herd.bodies.get(&id).is_some_and(|b| b.on_ground))
            })?)?;
            base.set("become", s.create_function(move |lua, (me, kind): (Table, Table)| {
                let id = id_of(&me)?;
                let name: String = kind.get::<Option<String>>("name")?.ok_or_else(|| bad("become needs a creature made with world.creature"))?;
                let mut ctx = c.borrow_mut();
                let def = ctx.kinds.iter().find(|k| k.name == name).cloned().ok_or_else(|| bad("become needs a creature made with world.creature in this creation"))?;
                let Some(b) = ctx.herd.bodies.get_mut(&id) else { return Ok(()) };
                if b.kind != def.name {
                    b.kind = def.name.clone();
                    b.restyle(&def);
                    b.rev += 1;
                    // its handlers are the new kind's from now on
                    let mt = lua.create_table()?;
                    mt.set("__index", kind)?;
                    me.set_metatable(Some(mt))?;
                    me.raw_set("kind", def.name.as_str())?;
                }
                Ok(())
            })?)?;
            base.set("face", s.create_function(move |_, (me, p): (Table, Value)| {
                let id = id_of(&me)?;
                let p = vec_of(&p).ok_or_else(|| bad("face needs a position"))?;
                if let Some(b) = c.borrow_mut().herd.bodies.get_mut(&id) {
                    let d = p - b.pos;
                    if d.x.abs() + d.z.abs() > 0.01 {
                        b.face = Some(d.x.atan2(d.z) + std::f32::consts::PI);
                    }
                }
                Ok(())
            })?)?;
            // world 0.48: a creature shows an attack
            base.set("animate", s.create_function(move |_, (me, name, secs, at): (Table, String, Option<f32>, Option<Value>)| {
                let id = id_of(&me)?;
                if !crate::creatures::ACTS.contains(&name.as_str()) {
                    return Err(bad("animate takes \"dive\", \"claw\", \"breathe\" or \"slam\""));
                }
                let secs = secs.filter(|s| s.is_finite()).unwrap_or(0.8).clamp(0.1, 6.0);
                let at = at.as_ref().and_then(vec_of).filter(|p| p.is_finite());
                if let Some(b) = c.borrow_mut().herd.bodies.get_mut(&id) {
                    b.act = Some(crate::creatures::Act::new(&name, secs, at));
                }
                Ok(())
            })?)?;
            base.set("say", s.create_function(move |_, (me, text): (Table, String)| {
                let id = id_of(&me)?;
                if let Some(b) = c.borrow_mut().herd.bodies.get_mut(&id) {
                    b.says = Some((text.chars().take(80).collect(), 3.0));
                }
                Ok(())
            })?)?;
            base.set("distance_to", s.create_function(move |_, (me, p): (Table, Value)| {
                let id = id_of(&me)?;
                let p = vec_of(&p).ok_or_else(|| bad("distance_to needs a position"))?;
                Ok(c.borrow().herd.bodies.get(&id).map(|b| b.pos.distance(p)).unwrap_or(f32::MAX))
            })?)?;
            // world 0.21: a creature throws something, at a player or a place
            let (sh, w) = (shared.clone(), waiting.clone());
            base.set("throw", s.create_function(move |_, (me, opts, landed): (Table, Table, Option<Function>)| {
                let id = id_of(&me)?;
                let mut ctx = c.borrow_mut();
                let Some(b) = ctx.herd.bodies.get(&id) else { return Ok(None) };
                // from about its eyes: most of the way up its body
                let (_, hi) = b.bounds();
                let eyes = b.pos + Vec3::Y * (hi.y * 0.8).max(0.3);
                let aim = match (opts.get::<Value>("aim")?, opts.get::<Value>("at")?) {
                    (a, _) if !a.is_nil() => vec_of(&a),
                    (_, t) if !t.is_nil() => vec_of(&t).map(|t| t - eyes),
                    _ => None,
                }
                .filter(|a| a.is_finite() && a.length() > 1e-3)
                .ok_or_else(|| bad("self:throw needs an aim (the way to throw) or at (a place to throw at)"))?
                .normalize();
                launch(&mut ctx, &sh, &w, &opts, eyes + aim * 0.3, aim, 0, Some(id), landed).map(Some)
            })?)?;
            base.set("throw_rider", s.create_function(move |_, (me, force): (Table, Option<f32>)| {
                let id = id_of(&me)?;
                let mut ctx = c.borrow_mut();
                let Some(b) = ctx.herd.bodies.get_mut(&id) else { return Ok(false) };
                let Some(rider) = b.rider.take() else { return Ok(false) };
                let f = force.unwrap_or(5.0).clamp(0.0, 30.0);
                let back = Vec3::new(b.yaw.sin(), 0.0, b.yaw.cos());
                let v = Vec3::Y * (4.0 + f * 0.55) + back * (1.0 + f * 0.45);
                ctx.out.throws.push((rider, v));
                Ok(true)
            })?)?;
            base.set("remove", s.create_function(move |_, me: Table| {
                let id = id_of(&me)?;
                c.borrow_mut().herd.bodies.remove(&id);
                Ok(())
            })?)?;
            // ---- game ----
            let player_id = |p: &Value| -> mlua::Result<u32> {
                match p {
                    Value::Table(t) => t.get::<Option<u32>>("id")?.ok_or_else(|| bad("that isn't a player")),
                    Value::Integer(i) => Ok(*i as u32),
                    Value::Number(n) => Ok(*n as u32),
                    _ => Err(bad("that isn't a player")),
                }
            };
            game.set("score", s.create_function(move |_, (board, player, value, opts): (String, Value, f64, Option<Table>)| {
                let pid = player_id(&player)?;
                if board.trim().is_empty() || board.len() > 40 {
                    return Err(bad("a board's name is 1 to 40 letters"));
                }
                if !value.is_finite() {
                    return Err(bad("a score is a number"));
                }
                let lower = match opts {
                    Some(o) => o.get::<Option<bool>>("lower")?.unwrap_or(false),
                    None => false,
                };
                let mut ctx = c.borrow_mut();
                if ctx.out.scores.len() >= 256 {
                    return Err(bad("too many scores at once"));
                }
                let creation = ctx.creation.to_string();
                ctx.out.scores.push((creation, board, lower, pid, value, false));
                Ok(())
            })?)?;
            // game 0.2: counts that add up (wins, kills), and where a round is
            game.set("add", s.create_function(move |_, (board, player, amount): (String, Value, Option<f64>)| {
                let pid = player_id(&player)?;
                let amount = amount.unwrap_or(1.0);
                if board.trim().is_empty() || board.len() > 40 {
                    return Err(bad("a board's name is 1 to 40 letters"));
                }
                if !amount.is_finite() {
                    return Err(bad("an amount is a number"));
                }
                let mut ctx = c.borrow_mut();
                if ctx.out.scores.len() >= 256 {
                    return Err(bad("too many scores at once"));
                }
                let creation = ctx.creation.to_string();
                ctx.out.scores.push((creation, board, false, pid, amount, true));
                Ok(())
            })?)?;
            let sh = shared.clone();
            game.set("round", s.create_function(move |_, (phase, opts): (String, Option<Table>)| {
                if !matches!(phase.as_str(), "waiting" | "starting" | "playing" | "ending" | "") {
                    return Err(bad("a round is \"waiting\", \"starting\", \"playing\" or \"ending\""));
                }
                // game 0.3: how many it takes, so a party is only sent where all of it plays
                let max = match opts {
                    Some(o) => o.get::<Option<usize>>("max")?.unwrap_or(0).min(256),
                    None => 0,
                };
                let mut sh = sh.lock().unwrap();
                sh.rounds.entry(c.borrow().creation.to_string()).or_default().goes(&phase);
                sh.round = phase;
                sh.round_max = max;
                Ok(())
            })?)?;
            let sh = shared.clone();
            game.set("party", s.create_function(move |_, player: Value| {
                let pid = player_id(&player)?;
                Ok(sh.lock().unwrap().parties.get(&pid).copied())
            })?)?;
            let sh = shared.clone();
            game.set("coming", s.create_function(move |_, ()| Ok(sh.lock().unwrap().coming))?)?;
            let sh = shared.clone();
            game.set("board", s.create_function(move |lua, (board, n): (String, Option<usize>)| {
                let creation = c.borrow().creation.to_string();
                let top = sh.lock().unwrap().boards.top(&creation, &board, n.unwrap_or(10).clamp(1, 100));
                let t = lua.create_table()?;
                for (i, sc) in top.iter().enumerate() {
                    let row = lua.create_table()?;
                    row.set("name", sc.name.clone())?;
                    row.set("value", sc.value)?;
                    t.raw_set(i + 1, row)?;
                }
                Ok(t)
            })?)?;
            let sh = shared.clone();
            game.set("links", s.create_function(move |lua, ()| {
                let t = lua.create_table()?;
                for (i, l) in sh.lock().unwrap().links.iter().enumerate() {
                    t.raw_set(i + 1, l.clone())?;
                }
                Ok(t)
            })?)?;
            let sh = shared.clone();
            game.set("send", s.create_function(move |_, (player, link, note): (Value, String, Option<String>)| {
                let pid = player_id(&player)?;
                if !sh.lock().unwrap().links.contains(&link) {
                    return Err(bad(format!("this world has no link called \"{link}\"")));
                }
                let mut ctx = c.borrow_mut();
                if ctx.out.sends.len() >= 64 {
                    return Err(bad("too many players sent at once"));
                }
                ctx.out.sends.push((pid, link, note.unwrap_or_default().chars().take(120).collect()));
                Ok(())
            })?)?;
            let _ = &kind_tables;
            *self.deadline.lock().unwrap() = Slice::new(budget);
            f(&self.lua, self)
        });
        self.rng = rng;
        // what it printed, in Look inside
        let printed = std::mem::take(&mut self.state.lock().unwrap().log);
        self.log.extend(printed);
        if self.log.len() > 200 {
            let n = self.log.len() - 200;
            self.log.drain(..n);
        }
        r.map_err(|e| tidy_error(&e))
    }

    /// The Lua table for a creature, made the first time it's needed.
    pub(crate) fn instance(&mut self, b: &Body) -> mlua::Result<(Table, bool)> {
        if let Some(t) = self.instances.get(&b.id) {
            return Ok((t.clone(), false));
        }
        let t = match self.by_id.raw_get::<Option<Table>>(b.id)? {
            Some(t) => t,
            None => {
                let kind = self.kind_tables.get(&b.kind).ok_or_else(|| bad("no such kind"))?;
                creature_table(&self.lua, kind, b.id)?
            }
        };
        self.by_id.raw_set(b.id, t.clone())?;
        self.instances.insert(b.id, t.clone());
        Ok((t, true))
    }

    /// A creature's Lua table, if it has had one made already.
    pub(crate) fn known(&self, id: u64) -> Option<Table> {
        self.instances.get(&id).cloned()
    }

    pub(crate) fn fill(&self, t: &Table, b: &Body, players: &[PlayerInfo]) -> mlua::Result<()> {
        fill_creature(&self.lua, t, b, players)
    }

    /// What answers one of its commands (`command.on`).
    pub(crate) fn answers_to(&self, command: &str) -> Option<Function> {
        self.waiting.lock().unwrap().answers_to.get(command).cloned()
    }

    fn failed(&mut self, name: &str, e: String, out: &mut Outbox) {
        if self.error.as_deref() != Some(e.as_str()) {
            if self.built_in {
                // the game's own: for the log (and Look inside), not a player's worry
                bevy::log::warn!("{name}: {e}");
            } else {
                out.toasts.push(format!("{name} has a problem: {e}"));
            }
        }
        self.log.push(format!("error: {e}"));
        self.error = Some(e);
        self.errors += 1;
        if self.errors > 30 && !self.built_in {
            self.paused = true;
            out.toasts.push(format!("{name} is paused after too many errors. Look inside to see why."));
        }
    }

    /// The memory its sandbox uses, in bytes.
    pub fn memory(&self) -> usize {
        self.lua.used_memory()
    }

    /// How it's doing against its budgets, for Look inside: a tick's time
    /// (on average, and the longest lately) of its 15 ms, and its memory of 32 MB.
    pub fn budget(&self) -> String {
        let (avg, peak, mem) = self.shown;
        let mem = if self.ticks == 0 { self.memory() } else { mem };
        format!(
            "a tick takes {avg:.1} ms (at most {peak:.1}) of its {} ms  ·  {:.1} of {} MB",
            TICK_BUDGET.as_millis(),
            mem as f32 / (1 << 20) as f32,
            MEMORY_LIMIT >> 20
        )
    }

    /// The creatures' own fields, to carry over a reload.
    pub fn memories(&self) -> HashMap<u64, serde_json::Value> {
        self.instances.keys().filter_map(|id| Some((*id, self.memory_of(*id)?))).collect()
    }

    /// One creature's own fields, if it's had its first tick.
    pub fn memory_of(&self, id: u64) -> Option<serde_json::Value> {
        let mut o = serde_json::Map::new();
        for (k, v) in self.instances.get(&id)?.pairs::<String, Value>().flatten() {
            if RESERVED.contains(&k.as_str()) {
                continue;
            }
            if let Some(j) = to_json(&v, 0) {
                o.insert(k, j);
            }
        }
        Some(serde_json::Value::Object(o))
    }

    pub fn restore(&mut self, herd: &Herd, creation: &str, mem: &HashMap<u64, serde_json::Value>) {
        for b in herd.bodies.values().filter(|b| b.creation == creation) {
            let Some(j) = mem.get(&b.id) else { continue };
            let Ok((t, _)) = self.instance(b) else { continue };
            if let serde_json::Value::Object(o) = j {
                for (k, v) in o {
                    if let Ok(v) = from_json(&self.lua, v) {
                        let _ = t.raw_set(k.as_str(), v);
                    }
                }
            }
        }
    }
}

fn tidy_error(e: &mlua::Error) -> String {
    let s = match e {
        mlua::Error::CallbackError { cause, .. } => return tidy_error(cause),
        mlua::Error::RuntimeError(s) | mlua::Error::SyntaxError { message: s, .. } => s.clone(),
        mlua::Error::MemoryError(_) => "this creation used too much memory".into(),
        other => other.to_string(),
    };
    // keep the first line, which says where it went wrong
    s.lines().next().unwrap_or("").trim().to_string()
}

impl Scripts {
    /// Bytes every running creation's Luau holds, for the memory report.
    pub fn memory(&self) -> usize {
        self.vms.values().map(|vm| vm.lua.used_memory()).sum()
    }

    pub fn start(&mut self, creation: &Creation, herd: &mut Herd) -> Result<(), String> {
        // its own blocks first, so its code can use them by name
        for used in crate::uses::resolve(creation)?.values() {
            crate::made::register(&used.id, &used.manifest.blocks)?;
            crate::made::items::register(&used.id, &used.manifest.items)?;
        }
        crate::made::register(&creation.id, &creation.manifest.blocks)?;
        crate::made::items::register(&creation.id, &creation.manifest.items)?;
        {
            // its tools dig as their `digs` says
            let mut sh = self.shared.lock().unwrap();
            for (t, d) in crate::made::items::diggers(&creation.id) {
                if sh.digging.insert((t, creation.id.clone()), d) != Some(d) {
                    sh.digging_changed = true;
                }
            }
        }
        let saved = creation.knobs.clone();
        creation.manifest.functions.check(|f| creation.files.contains_key(f))?;
        crate::commands::made::check(creation)?;
        let mut vm = Vm::load(creation, &saved, self.shared.clone())?;
        if !vm.functions.is_empty() || !creation.manifest.commands.is_empty() {
            self.started.push(creation.id.clone());
        }
        vm.built_in = creation.origin == crate::creations::Origin::Base;
        // keep what the creatures were doing across a reload
        if let Some(old) = self.vms.remove(&creation.id) {
            let mem = old.memories();
            vm.restore(herd, &creation.id, &mem);
            // its questions' answers went with the old sandbox; what it shows stays
            self.shared.lock().unwrap().ui.forget_panels(&creation.id);
        }
        // creatures of kinds that are gone go too; the rest take the new look
        herd.bodies.retain(|_, b| b.creation != creation.id || vm.kinds.iter().any(|k| k.name == b.kind));
        for b in herd.bodies.values_mut().filter(|b| b.creation == creation.id) {
            if let Some(k) = vm.kinds.iter().find(|k| k.name == b.kind) {
                b.restyle(k);
            }
        }
        self.vms.insert(creation.id.clone(), vm);
        Ok(())
    }

    pub fn stop(&mut self, id: &str, herd: &mut Herd) {
        self.vms.remove(id);
        let mut sh = self.shared.lock().unwrap();
        sh.input.forget_creation(id);
        sh.ui.forget_creation(id);
        // players heal as usual again
        let slowed: Vec<u32> = sh.healing.keys().filter(|k| k.1 == id).map(|k| k.0).collect();
        sh.healing.retain(|k, _| k.1 != id);
        sh.healing_changed.extend(slowed);
        // and its armor keeps nothing off, and its bows aim no more
        sh.guard.retain(|k, _| k.1 != id);
        sh.rounds.remove(id);
        sh.code.forget(id);
        let hasted: Vec<u32> = sh.haste.keys().filter(|k| k.1 == id).map(|k| k.0).collect();
        sh.haste.retain(|k, _| k.1 != id);
        sh.power_loads.retain(|_, l| l.by != id);
        sh.haste_changed.extend(hasted);
        sh.stages.forget_creation(id);
        sh.saves.wants.remove(id);
        sh.shop.stop(id);
        sh.might.retain(|k, _| k.1 != id);
        let gifted: Vec<u32> = sh.perks.keys().filter(|k| k.1 == id).map(|k| k.0).collect();
        sh.perks.retain(|k, _| k.1 != id);
        sh.perks_changed.extend(gifted);
        sh.xp_left.retain(|k, _| k.1 != id);
        sh.aims.retain(|k| k.1 != id);
        let before = sh.carried.len();
        sh.carried.retain(|_, c| c.0 != id);
        sh.carried_changed |= sh.carried.len() != before;
        crate::recipes::forget(id);
        crate::goals::forget(id);
        // and its tools dig as usual, and its blocks give themselves
        let before = sh.digging.len();
        sh.digging.retain(|k, _| k.1 != id);
        if sh.digging.len() != before {
            sh.digging_changed = true;
        }
        let before = sh.drops.len();
        sh.drops.retain(|k, _| k.1 != id);
        if sh.drops.len() != before {
            sh.drops_changed = true;
        }
        drop(sh);
        herd.bodies.retain(|_, b| b.creation != id);
        // and its shots fall out of the air
        for s in self.shots.iter().filter(|s| s.creation == id) {
            self.shot_news.push(ShotNews::Gone(s.fly.id));
        }
        self.shots.retain(|s| s.creation != id);
        self.out.shots.retain(|s| s.creation != id);
    }

    /// A player pressed (or let go of) one of a creation's actions. Its
    /// handlers run on the next tick.
    pub fn press(&mut self, player: u32, creation: &str, action: &str, down: bool) {
        let Some(vm) = self.vms.get(creation) else { return };
        if !vm.actions.contains_key(action) {
            return;
        }
        let key = (player, creation.to_string(), action.to_string());
        let mut sh = self.shared.lock().unwrap();
        if !down {
            sh.input.held.remove(&key);
        } else if sh.input.held.insert(key) && !vm.paused {
            vm.waiting.lock().unwrap().presses.push((player, action.to_string()));
        }
    }

    /// Whether a creation's action works with nothing live (`always`).
    pub fn is_always(&self, creation: &str, action: &str) -> bool {
        self.vms.get(creation).and_then(|vm| vm.actions.get(action)).is_some_and(|a| a.always)
    }

    /// The creation that has a player's controls, if one does.
    pub fn focus_of(&self, player: u32) -> Option<String> {
        self.shared.lock().unwrap().input.focus.get(&player).cloned()
    }

    /// Players whose controls a creation took or gave back since last asked.
    pub fn focus_changes(&mut self) -> Vec<(u32, Option<String>)> {
        let mut sh = self.shared.lock().unwrap();
        let mut changed = std::mem::take(&mut sh.input.changed);
        changed.sort();
        changed.dedup();
        changed.into_iter().map(|p| (p, sh.input.focus.get(&p).cloned())).collect()
    }

    /// A player answered a creation's question: a choice (from 0), or None
    /// if they closed it. Its function runs on the next tick.
    pub fn answer(&mut self, player: u32, ask: u32, choice: Option<u32>) {
        let (creation, choice) = {
            let mut sh = self.shared.lock().unwrap();
            let ui = &mut sh.ui;
            let Some(q) = ui.panels.get_mut(&player) else { return };
            let Some(i) = q.iter().position(|p| p.ask == ask) else { return };
            let p = q.remove(i).unwrap();
            if i == 0 {
                ui.panels_changed.insert(player);
            }
            // a container's answers are numbers of their own (`take_choice`, `put_choice`)
            let choice = choice.filter(|c| if p.find { *c >= 10_000 && *c < 40_000 } else if p.slots > 0 { *c >= 10_000 && *c < 30_000 } else { (*c as usize) < p.choices.len() });
            if choice.is_none() {
                // closed: leave them be for a while
                ui.quiet.insert((player, p.creation.clone()), ui.time + QUIET);
            }
            (p.creation, choice)
        };
        if let Some(vm) = self.vms.get(&creation) {
            vm.waiting.lock().unwrap().answers.push((ask, player, choice));
        }
    }

    /// What players' screens should change since last asked: pieces shown
    /// or hidden, and the panel each should see now. `players` is who's here.
    pub fn ui_changes(&mut self, players: &[u32]) -> Vec<(u32, UiChange)> {
        let mut sh = self.shared.lock().unwrap();
        let mut out = vec![];
        // how well armor guards each player, out of 20, for games' own HUDs:
        // only the host knows it. It goes as a value of no creation's.
        for p in players {
            let share: f32 = sh.guard.iter().filter(|(k, _)| k.0 == *p).map(|(_, g)| *g).product();
            let armor = ((1.0 - share) * 20.0).round() as i32;
            if sh.armor_told.get(p).copied().unwrap_or(0) != armor {
                sh.armor_told.insert(*p, armor);
                let piece = Piece { text: format!("[{armor},20]"), at: crate::hud::VALUE.into(), meter: None, icon: None, food: None };
                out.push((*p, UiChange::Piece { creation: String::new(), id: format!("{}armor", crate::hud::ID), piece: Some(piece) }));
            }
        }
        sh.armor_told.retain(|p, _| players.contains(p));
        let ui = &mut sh.ui;
        let mut told: BTreeSet<(u32, String, String)> = BTreeSet::new();
        let mut keys: Vec<(u32, String, String)> = vec![];
        for (who, c, id) in std::mem::take(&mut ui.changed) {
            match who {
                Some(p) => keys.push((p, c, id)),
                None => keys.extend(players.iter().map(|p| (*p, c.clone(), id.clone()))),
            }
        }
        // newcomers see what's up for everyone
        for p in std::mem::take(&mut ui.joined) {
            keys.extend(ui.pieces.keys().filter(|k| k.0.is_none()).map(|k| (p, k.1.clone(), k.2.clone())));
        }
        for k in keys {
            if players.contains(&k.0) && told.insert(k.clone()) {
                let piece = ui.seen_by(k.0, &k.1, &k.2);
                out.push((k.0, UiChange::Piece { creation: k.1, id: k.2, piece }));
            }
        }
        for pid in std::mem::take(&mut ui.panels_changed) {
            let front = ui.panels.get(&pid).and_then(|q| q.front()).cloned();
            if front.as_ref().map(|p| p.ask) != ui.shown.get(&pid).copied() {
                match &front {
                    Some(p) => ui.shown.insert(pid, p.ask),
                    None => ui.shown.remove(&pid),
                };
                out.push((pid, UiChange::Panel(front)));
            }
        }
        out
    }

    /// Sounds creations played, and who hears each: the player it's for,
    /// or everyone near enough (everyone, for one that's nowhere).
    pub fn sound_changes(&mut self) -> Vec<(u32, crate::sound::Play)> {
        let list = std::mem::take(&mut self.shared.lock().unwrap().sounds);
        let mut out = vec![];
        for (who, play) in list {
            for p in &self.players {
                let near = match play.at {
                    Some(at) => p.pos.distance(Vec3::from_array(at)) <= crate::sound::HEARD_WITHIN,
                    None => true,
                };
                if who.map_or(near, |w| w == p.id) {
                    out.push((p.id, play.clone()));
                }
            }
        }
        out
    }

    /// A message from a player's client half to its creation. It's dropped
    /// if the creation isn't running, the message is too big, or that
    /// player's half sent too many this second; its handlers run on the
    /// next tick.
    pub fn hear(&mut self, player: u32, note: Note) {
        if note.topic == crate::hud::CLOSED {
            // they closed the screen the creation had open for them
            let _ = self.shared.lock().unwrap().ui.set_piece(Some(player), &note.creation, &format!("{}open:", crate::hud::ID), None);
        }
        let Some(vm) = self.vms.get(&note.creation) else { return };
        if vm.paused || note.topic.is_empty() || note.topic.chars().count() > 32 || serde_json::to_vec(&note.value).map_or(true, |b| b.len() > MAX_NOTE) {
            return;
        }
        let mut w = vm.waiting.lock().unwrap();
        let left = w.heard_from.entry(player).or_insert(NOTES_UP_A_SECOND);
        if *left < 1.0 {
            return;
        }
        *left -= 1.0;
        if w.notes.len() < 256 {
            w.notes.push((player, note.topic, note.value));
        }
    }

    /// What a player's game says they carry. A report from before the
    /// host's last changes reached them is ignored.
    /// A player's game says what they carry. A guest's (`guest`, by name)
    /// in survival may only gain what the host can account for: what
    /// creations gave (already in the host's copy) and what the blocks they
    /// broke can give; anything more is taken back from them.
    pub fn set_pockets(&mut self, player: u32, survival: bool, slots: &[(u8, Thing, u32)], seen: u32, guest: Option<&str>) {
        let mut sh = self.shared.lock().unwrap();
        let p = sh.pockets.entry(player).or_default();
        if seen < p.sent || !p.changes.is_empty() {
            return;
        }
        let mut new = Slots::from_filled(slots);
        if let (Some(name), true) = (guest, survival) {
            let mut things: Vec<Thing> = new.0.iter().filter(|s| s.count > 0).map(|s| s.thing).collect();
            things.sort();
            things.dedup();
            for t in things {
                let (had, has) = (p.slots.count(t), new.count(t));
                if has <= had {
                    continue;
                }
                let earned = p.earned.entry(t).or_default();
                let ok = (has - had).min(*earned);
                *earned -= ok;
                let over = has - had - ok;
                if over > 0 && new.take(t, over) {
                    eprintln!("potluck: took back {over} {} from {name}: no break of theirs gave it (had {had}, report says {has}, earned {ok})", crate::items::name(t));
                    p.changes.push((t, -(over as i32)));
                }
            }
            // what a break earned stays owed until a report counts it: breaks
            // can reach the host before the report of an earlier pickup, and
            // that report mustn't wipe what the later ones will need. A thing
            // they carry less of than the host thought has been dropped or
            // used, so its credit is spent.
            let lost: Vec<Thing> = p.earned.keys().copied().filter(|&t| new.count(t) < p.slots.count(t)).collect();
            for t in lost {
                p.earned.remove(&t);
            }
            p.earned.retain(|_, n| *n > 0);
            p.placed.clear();
            let kept = Carried::of(&new);
            if sh.store.carried.get(name) != Some(&kept) {
                sh.store.carried.insert(name.to_string(), kept);
                sh.store.dirty = true;
            }
        }
        let p = sh.pockets.entry(player).or_default();
        p.survival = survival;
        p.slots = new;
    }

    /// A guest in survival put a block down: it comes out of the host's copy
    /// of what they carry, and false when it isn't there.
    pub fn spend(&mut self, player: u32, block: blocks::BlockId) -> bool {
        let mut sh = self.shared.lock().unwrap();
        let Some(p) = sh.pockets.get_mut(&player) else { return false };
        let t = block as Thing;
        let used = p.placed.entry(t).or_default();
        if p.slots.count(t) <= *used {
            return false;
        }
        *used += 1;
        true
    }

    /// A player in survival broke a block (the host let them): what it
    /// gives lies where it was, for them to pick up. `roll` is 0 to 1.
    pub fn broke(&mut self, player: u32, block: blocks::BlockId, at: IVec3, roll: f32) {
        let rules = self.rules();
        if let Some((t, n)) = rules.gives(block, roll) {
            let at = at.as_vec3() + Vec3::splat(0.5);
            let mut sh = self.shared.lock().unwrap();
            if sh.loot_out.len() < 256 {
                let vel = crate::loot::pop(at, sh.loot_out.len());
                sh.loot_out.push(LootDrop {
                    player,
                    thing: t,
                    count: n,
                    at,
                    vel,
                    wait: crate::loot::BROKEN_WAIT,
                });
            }
        }
    }

    /// What's for the ground now.
    /// Remember where felled logs came to lie, so breaking one doesn't fell
    /// it again (the last few thousand).
    pub fn mark_fallen(&mut self, at: &[IVec3]) {
        let mut sh = self.shared.lock().unwrap();
        for p in at {
            sh.fallen.push_back(*p);
        }
        while sh.fallen.len() > 4000 {
            sh.fallen.pop_front();
        }
    }

    /// Whether a player who has gone is still to be told of (`player_left`):
    /// what's kept for them stays open until creations have heard.
    pub fn leaving(&self, pid: u32) -> bool {
        self.seen.iter().any(|p| p.id == pid) && !self.players.iter().any(|p| p.id == pid)
    }

    pub fn take_trunks(&mut self) -> Vec<(Vec3, Vec3, Vec<(IVec3, blocks::BlockId)>, f32)> {
        std::mem::take(&mut self.shared.lock().unwrap().trunks_out)
    }

    /// Hurts a player as a falling log would, with no guard to take any off.
    pub fn hurt_player(&mut self, pid: u32, amount: f32) {
        if amount > 0.0 {
            self.shared.lock().unwrap().health.push((pid, -amount, 0.0));
        }
    }

    pub fn take_loot(&mut self) -> Vec<LootDrop> {
        std::mem::take(&mut self.shared.lock().unwrap().loot_out)
    }

    /// A player tossed what's in a hotbar slot (one, or the whole lot): it
    /// comes out of their pockets here, and what it was says so.
    pub fn toss_from(&mut self, player: u32, slot: usize, all: bool) -> Option<(Thing, u32)> {
        let mut sh = self.shared.lock().unwrap();
        let p = sh.pockets.get_mut(&player).filter(|p| p.survival)?;
        let s = *p.slots.0.get(slot.min(items::HOTBAR - 1))?;
        if s.empty() {
            return None;
        }
        let n = if all { s.count } else { 1 };
        p.take(s.thing, n).then_some((s.thing, n))
    }

    /// Takes up to `n` of a thing out of a survival player's pockets, as the
    /// host knows them, for them to throw: how many it took.
    pub fn toss_thing(&mut self, player: u32, thing: Thing, n: u32) -> Option<u32> {
        let mut sh = self.shared.lock().unwrap();
        let p = sh.pockets.get_mut(&player).filter(|p| p.survival)?;
        let have = p.slots.0.iter().filter(|s| s.thing == thing && !s.empty()).map(|s| s.count).sum::<u32>();
        let n = n.min(have);
        (n > 0 && p.take(thing, n)).then_some(n)
    }

    /// Whether the host keeps anything carried for this name.
    pub fn has_carried(&self, name: &str) -> bool {
        self.shared.lock().unwrap().store.carried.contains_key(name)
    }

    /// What a guest coming into survival carries here: what the host kept
    /// for them by name, or nothing. The host's copy starts from it, and
    /// the count it's sent with makes their game drop older reports.
    pub fn carry_for(&mut self, player: u32, name: &str) -> (u32, Vec<(u8, Thing, u32)>) {
        let mut sh = self.shared.lock().unwrap();
        let slots = sh.store.carried.get(name).map(Carried::slots).unwrap_or_default();
        let p = sh.pockets.entry(player).or_default();
        p.sent += 1;
        p.changes.clear();
        p.earned.clear();
        p.survival = true;
        p.slots = slots;
        (p.sent, p.slots.filled())
    }

    /// Changes creations made to what players carry: (player, how many
    /// lots they've been sent now, the changes).
    pub fn pocket_changes(&mut self) -> Vec<(u32, u32, Vec<(Thing, i32)>)> {
        let mut sh = self.shared.lock().unwrap();
        let mut out = vec![];
        for (pid, p) in sh.pockets.iter_mut().filter(|(_, p)| !p.changes.is_empty()) {
            p.sent += 1;
            out.push((*pid, p.sent, std::mem::take(&mut p.changes)));
        }
        out.sort_by_key(|c| c.0);
        out
    }

    /// A player changed a block (it was `old`, now `new`): creations hear
    /// `block_placed` or `block_broken`.
    pub fn player_block(&mut self, player: u32, at: IVec3, old: blocks::BlockId, new: blocks::BlockId) {
        let event = match (old, new) {
            (o, n) if o == n => return,
            // to air, or to water flowing in where it was
            (o, blocks::AIR | blocks::WATER) if o != blocks::AIR && o != blocks::WATER => ("block_broken", o),
            (_, blocks::AIR | blocks::WATER) => return,
            (_, n) => ("block_placed", n),
        };
        if self.block_events.len() < BLOCK_EVENTS_WAITING {
            self.block_events.push((player, event.0, at, event.1));
        }
    }

    /// A player used (interacted with) a block: creations hear `block_used`.
    pub fn use_block(&mut self, player: u32, at: IVec3, block: blocks::BlockId) {
        if crate::holders::lid_of(block).is_some() && self.lid_uses.len() < 64 {
            self.lid_uses.push((player, at));
        }
        if block != blocks::AIR && self.block_events.len() < BLOCK_EVENTS_WAITING {
            self.block_events.push((player, "block_used", at, block));
        }
    }

    /// Chests players used since last asked, for lids (`game::chest_lids`).
    pub fn take_lid_uses(&mut self) -> Vec<(u32, IVec3)> {
        std::mem::take(&mut self.lid_uses)
    }

    /// Whether a container's panel (squares, a backpack beside) is on this
    /// player's screen or next in line.
    pub fn container_open(&self, player: u32) -> bool {
        let sh = self.shared.lock().unwrap();
        sh.ui.panels.get(&player).and_then(|q| q.front()).is_some_and(|p| p.slots > 0 && !p.find)
    }

    /// A player pressed Place on a block with a seed in hand: creations hear
    /// `item_placed`, with the block and the seed's name.
    pub fn sow(&mut self, player: u32, at: IVec3) {
        let held = self.shared.lock().unwrap().held.get(&player).copied().unwrap_or(0);
        if items::is_seed(held) && self.block_events.len() < BLOCK_EVENTS_WAITING {
            self.block_events.push((player, "item_placed", at, held));
        }
    }

    /// Whether what's in a player's hand is always aimed (`world.aims`), so
    /// using it on a block or a creature is `item_used` instead.
    pub fn aims(&self, player: u32) -> bool {
        let sh = self.shared.lock().unwrap();
        sh.held.get(&player).is_some_and(|t| sh.aims.iter().any(|(a, _)| a == t))
    }

    /// A player used what's in their hand, aiming at nothing in reach:
    /// creations hear `item_used`, with the way they looked.
    pub fn use_item(&mut self, player: u32, aim: Vec3) {
        let aim = aim.normalize_or_zero();
        if aim != Vec3::ZERO && self.item_events.len() < BLOCK_EVENTS_WAITING {
            self.item_events.push((player, aim));
        }
    }

    /// A player in survival was hurt too badly and went back to the hill,
    /// from `at`: creations hear `player_fell` (world 0.21).
    pub fn fell(&mut self, player: u32, at: Vec3) {
        if at.is_finite() && self.fell_events.len() < BLOCK_EVENTS_WAITING {
            self.fell_events.push((player, at));
        }
    }

    /// Runs some of a creation's code now, between its ticks.
    pub(crate) fn in_code<R>(&mut self, voxels: &mut Voxels, herd: &mut Herd, id: &str, f: impl FnOnce(&Lua) -> mlua::Result<R>) -> Result<R, String> {
        let (players, time) = (self.players.clone(), self.time.max(0.001));
        let vm = self.vms.get_mut(id).ok_or("it isn't running")?;
        let mut log = Vec::new();
        let r = vm.session(voxels, herd, &players, &mut self.out, id, time, &mut log, |lua, _| f(lua));
        vm.log.extend(log);
        if let Err(e) = &r {
            vm.failed(id, e.clone(), &mut self.out);
        }
        r
    }

    /// A player typed a command creations answer (`/home`): they hear
    /// `command` (world 0.39) with its name.
    pub fn command(&mut self, player: u32, name: &str) {
        if self.command_events.len() < BLOCK_EVENTS_WAITING {
            self.command_events.push((player, name.chars().take(32).collect()));
        }
    }

    /// Whether the world lets players travel by themselves (a server's
    /// `teleport`), and which players it doesn't apply to: ops.
    pub fn set_travel(&mut self, allowed: bool, ops: Vec<u32>) {
        let mut sh = self.shared.lock().unwrap();
        sh.no_travel = !allowed;
        sh.travel_ops = ops;
    }

    /// A player hit another (`Action::HitPlayer`): creations hear
    /// `player_hit` (world 0.28), whatever the rules; whether it hurts is
    /// theirs to say.
    pub fn player_hit(&mut self, attacker: u32, victim: u32) {
        if attacker != victim && self.hit_events.len() < BLOCK_EVENTS_WAITING {
            self.hit_events.push((attacker, victim));
        }
    }

    /// A player asked, from the item guide, to make recipe `index` of a
    /// creation's station (world 0.29), standing at `at`. Creations hear
    /// `recipe_fetch(player, wants, at)` (Storage brings what nearby chests
    /// hold to the player's pockets), and on the next tick the recipe's own
    /// creation hears `recipe_craft(player, station, index)` and makes it.
    pub fn use_recipe(&mut self, player: u32, creation: &str, station: &str, index: usize, at: Vec3) {
        if at.is_finite() && self.fetch_events.len() < BLOCK_EVENTS_WAITING && crate::recipes::get(creation, station, index).is_some() {
            self.fetch_events.push((player, creation.to_string(), station.to_string(), index, at));
        }
    }

    /// A player laid things out in the crafting grid and took what they
    /// make (world 0.42), `times` over: the recipe's creation hears
    /// `recipe_craft(player, station, index, used)` once for each, on the next
    /// tick, with what each making takes from what's really in the squares.
    pub fn craft_grid(&mut self, player: u32, creation: &str, station: &str, index: usize, used: Vec<(String, u32)>, times: u32) {
        for _ in 0..times.min(MAX_GRID_TIMES) {
            if self.grid_crafts.len() >= MAX_GRID_TIMES as usize * 2 {
                break;
            }
            self.grid_crafts.push((player, creation.to_string(), station.to_string(), index, used.clone()));
        }
    }

    /// What the world allows, for `world.rule`.
    pub fn set_rules(&mut self, r: WorldRules) {
        self.shared.lock().unwrap().rules = r;
    }

    pub fn world_rules(&self) -> WorldRules {
        self.shared.lock().unwrap().rules
    }

    /// Makes it a holiday, whatever the calendar says: for tests.
    pub fn set_holiday(&mut self, h: Option<String>) {
        self.shared.lock().unwrap().holiday = h;
    }

    /// How dangerous the world is, for `world.danger`.
    pub fn set_danger(&mut self, d: Danger) {
        self.shared.lock().unwrap().danger = d;
    }

    pub fn danger(&self) -> Danger {
        self.shared.lock().unwrap().danger
    }

    /// How fast players heal by themselves now, for those it changed for:
    /// every creation's `world.healing` multiplied together.
    pub fn healing_changes(&mut self) -> Vec<(u32, f32)> {
        let mut sh = self.shared.lock().unwrap();
        let changed = std::mem::take(&mut sh.healing_changed);
        changed.into_iter().map(|pid| (pid, sh.healing.iter().filter(|(k, _)| k.0 == pid).map(|(_, r)| *r).product::<f32>().clamp(0.0, MAX_HEALING as f32))).collect()
    }

    /// What games change for the players they changed it for (`stage`).
    pub fn stage_changes(&mut self) -> Vec<(u32, crate::stage::Stage)> {
        self.shared.lock().unwrap().stages.changes()
    }

    pub fn pushes(&mut self) -> Vec<crate::stage::Push> {
        std::mem::take(&mut self.shared.lock().unwrap().stages.pushes)
    }

    /// How much faster than usual players dig now, for those it changed for:
    /// every creation's `world.haste` multiplied together.
    pub fn haste_changes(&mut self) -> Vec<(u32, f32)> {
        let mut sh = self.shared.lock().unwrap();
        let changed = std::mem::take(&mut sh.haste_changed);
        changed.into_iter().map(|pid| (pid, sh.haste.iter().filter(|(k, _)| k.0 == pid).map(|(_, r)| *r).product::<f32>().clamp(1.0 / MAX_KNACK as f32, MAX_KNACK as f32))).collect()
    }

    /// What every creation's `world.perk`s grant now, for the players it
    /// changed for: the most of each, in `PERKS` order.
    pub fn perk_changes(&mut self) -> Vec<(u32, [f32; PERKS.len()])> {
        let mut sh = self.shared.lock().unwrap();
        let changed = std::mem::take(&mut sh.perks_changed);
        changed
            .into_iter()
            .map(|pid| {
                let mut v = [0.0f32; PERKS.len()];
                for (k, level) in sh.perks.iter().filter(|(k, _)| k.0 == pid) {
                    v[k.2] = v[k.2].max(*level);
                }
                (pid, v)
            })
            .collect()
    }

    /// The level a player's XP comes to.
    pub fn level_of(&self, pid: u32) -> u32 {
        let sh = self.shared.lock().unwrap();
        xp_level(sh.names.get(&pid).and_then(|n| sh.store.xp.get(n)).copied().unwrap_or(0)).0
    }

    /// How much XP the world keeps for this name.
    pub fn xp_of(&self, name: &str) -> u32 {
        self.shared.lock().unwrap().store.xp.get(name).copied().unwrap_or(0)
    }

    /// Sets it (an op's `/xp`), and tells their game if they're here.
    pub fn set_xp(&mut self, name: &str, xp: u32) {
        let mut sh = self.shared.lock().unwrap();
        sh.store.xp.insert(name.to_string(), xp);
        sh.store.dirty = true;
        let here: Vec<u32> = sh.names.iter().filter(|(_, n)| *n == name).map(|(id, _)| *id).collect();
        sh.xp_changed.extend(here);
    }

    /// What the host has a player here carrying.
    pub fn pocket_of(&self, player: u32) -> Slots {
        self.shared.lock().unwrap().pockets.get(&player).map(|p| p.slots.clone()).unwrap_or_default()
    }

    /// How many of a thing the host keeps for someone who's away, if it
    /// keeps anything for that name.
    pub fn kept_of(&self, name: &str, t: Thing) -> Option<u32> {
        self.shared.lock().unwrap().store.carried.get(name).map(|c| c.slots().count(t))
    }

    /// Puts things in what's kept for someone who's away, or (under 0)
    /// takes them out: how many.
    pub fn change_kept(&mut self, name: &str, t: Thing, n: i64) -> u32 {
        let mut sh = self.shared.lock().unwrap();
        let Some(kept) = sh.store.carried.get_mut(name) else { return 0 };
        let mut slots = kept.slots();
        let k = n.unsigned_abs().min(u32::MAX as u64) as u32;
        let done = if n > 0 { slots.give(t, k) } else if slots.take(t, k) { k } else { 0 };
        *kept = Carried::of(&slots);
        sh.store.dirty = true;
        done
    }

    /// Each player's XP, for those whose XP changed (or who just came).
    pub fn xp_changes(&mut self) -> Vec<(u32, u32)> {
        let mut sh = self.shared.lock().unwrap();
        let changed = std::mem::take(&mut sh.xp_changed);
        changed.into_iter().filter_map(|pid| sh.names.get(&pid).map(|n| (pid, sh.store.xp.get(n).copied().unwrap_or(0)))).collect()
    }

    /// The goals each player has done, for those whose goals changed (or who
    /// just came).
    pub fn goal_changes(&mut self) -> Vec<(u32, Vec<String>)> {
        let mut sh = self.shared.lock().unwrap();
        let changed = std::mem::take(&mut sh.goals_changed);
        changed.into_iter().filter_map(|pid| sh.names.get(&pid).map(|n| (pid, sh.store.goals.get(n).map(|d| d.iter().cloned().collect()).unwrap_or_default()))).collect()
    }

    /// Absorption creations gave players since last asked: (player, points,
    /// seconds), for each player's own game to keep and use.
    pub fn absorb_changes(&mut self) -> Vec<(u32, f32, f32)> {
        std::mem::take(&mut self.shared.lock().unwrap().absorbs)
    }

    /// A player's health as the host counts it, for `world.health`.
    pub fn set_vitals(&mut self, player: u32, health: f32) {
        self.shared.lock().unwrap().vitals.insert(player, health);
    }

    /// What a player's game says they've exerted since it last said
    /// (sprinting, jumping, fighting), for `world.effort`.
    pub fn add_effort(&mut self, player: u32, n: f32) {
        if n.is_finite() && n > 0.0 {
            let mut sh = self.shared.lock().unwrap();
            let e = sh.effort.entry(player).or_default();
            *e = (*e + n.min(MAX_EFFORT_AT_ONCE)).min(MAX_EFFORT_KEPT);
        }
    }

    /// What a player has in hand now, as their game says (`world.held`).
    pub fn set_held(&mut self, player: u32, b: Thing) {
        self.shared.lock().unwrap().held.insert(player, b);
    }

    /// How long a survival player takes at least to break a block with
    /// what's in hand, by the world's rules and their haste: None when it
    /// can't be broken that way at all. The host checks guests' breaks by it.
    pub fn dig_seconds(&self, player: u32, block: blocks::BlockId) -> Option<f32> {
        let hardness = blocks::block(block).hardness;
        if hardness < 0.0 {
            return None;
        }
        let rules = self.rules();
        let held = self.held_by(player);
        if !rules.can_break(held, block) {
            return None;
        }
        let haste = {
            let sh = self.shared.lock().unwrap();
            sh.haste.iter().filter(|(k, _)| k.0 == player).map(|(_, r)| *r).product::<f32>().clamp(1.0 / MAX_KNACK as f32, MAX_KNACK as f32)
        };
        Some(hardness.max(0.05) * crate::items::DIG_SCALE / (rules.speed(held, block) * haste).max(0.01))
    }

    /// Whether the host counts a player as in survival (their pockets' mode).
    pub fn in_survival(&self, player: u32) -> bool {
        self.shared.lock().unwrap().pockets.get(&player).is_some_and(|p| p.survival)
    }

    /// Gives a survival player what the world's starting kit says (an op's
    /// `/kit`, or the first time they play here): what went in, empty when
    /// there's no kit or nothing fit.
    pub fn give_kit(&mut self, player: u32) -> Vec<(Thing, u32)> {
        let kit = self.shared.lock().unwrap().kit.clone();
        let mut got = vec![];
        for line in kit {
            let Some((thing, n)) = parse_kit_line(&line) else { continue };
            let k = self.give_to(player, thing, n);
            if k > 0 {
                got.push((thing, k));
            }
        }
        got
    }

    /// Gives the starting kit to each survival player here who hasn't had it
    /// (by name, kept with the world): who got it and what.
    pub fn give_new_kits(&mut self) -> Vec<(u32, Vec<(Thing, u32)>)> {
        let due: Vec<(u32, String)> = {
            let sh = self.shared.lock().unwrap();
            if sh.kit.is_empty() {
                return vec![];
            }
            let mut v: Vec<(u32, String)> = sh.pockets.iter().filter(|(_, p)| p.survival).filter_map(|(id, _)| sh.names.get(id).map(|n| (*id, n.to_lowercase()))).filter(|(_, n)| !sh.store.kitted.contains(n)).collect();
            v.sort();
            v
        };
        let mut out = vec![];
        for (id, name) in due {
            let got = self.give_kit(id);
            let mut sh = self.shared.lock().unwrap();
            sh.store.kitted.insert(name);
            sh.store.dirty = true;
            out.push((id, got));
        }
        out
    }

    /// Gives a survival player things, as `world.give` does (in creative
    /// nothing is counted): how many went in.
    pub fn give_to(&mut self, player: u32, t: Thing, n: u32) -> u32 {
        match self.shared.lock().unwrap().pockets.get_mut(&player) {
            Some(p) if p.survival => p.give(t, n),
            _ => n,
        }
    }

    /// Takes things from a survival player, as `world.take` does: false if
    /// they haven't that many. In creative there's always enough.
    pub fn take_from(&mut self, player: u32, t: Thing, n: u32) -> bool {
        match self.shared.lock().unwrap().pockets.get_mut(&player) {
            Some(p) if p.survival => p.take(t, n),
            _ => true,
        }
    }

    /// What a player has in hand, as their game last said; 0 for nothing.
    pub fn held_by(&self, player: u32) -> Thing {
        self.shared.lock().unwrap().held.get(&player).copied().unwrap_or(0)
    }

    /// What each thing held does to blocks, from every creation's
    /// `world.digging`: their speeds multiplied together and the highest
    /// level. It's what every game is told, in order of what's held.
    pub fn digging(&self) -> Vec<(Thing, items::Digging)> {
        let sh = self.shared.lock().unwrap();
        let mut out: BTreeMap<Thing, items::Digging> = BTreeMap::new();
        for ((t, _), d) in &sh.digging {
            let e = out.entry(*t).or_default();
            for k in 0..5 {
                e.speeds[k] = (e.speeds[k] * d.speeds[k]).clamp(0.0, MAX_DIGGING as f32);
            }
            e.level = e.level.max(d.level);
        }
        out.into_iter().collect()
    }

    /// `digging()`, when it changed since the last time this was asked.
    pub fn digging_changes(&mut self) -> Option<Vec<(Thing, items::Digging)>> {
        let changed = std::mem::take(&mut self.shared.lock().unwrap().digging_changed);
        changed.then(|| self.digging())
    }

    /// What breaking each block gives, by block: for each, the rule a
    /// creation said last (`world.drops`).
    pub fn drops(&self) -> Vec<(blocks::BlockId, items::Drop)> {
        let sh = self.shared.lock().unwrap();
        let mut out: BTreeMap<blocks::BlockId, (u64, items::Drop)> = BTreeMap::new();
        for ((b, _), &(n, d)) in &sh.drops {
            if out.get(b).is_none_or(|e| e.0 < n) {
                out.insert(*b, (n, d));
            }
        }
        out.into_iter().map(|(b, (_, d))| (b, d)).collect()
    }

    /// `drops()`, when it changed since the last time this was asked.
    pub fn drops_changes(&mut self) -> Option<Vec<(blocks::BlockId, items::Drop)>> {
        let changed = std::mem::take(&mut self.shared.lock().unwrap().drops_changed);
        changed.then(|| self.drops())
    }

    /// Everything every game knows about breaking blocks, as `digging()`
    /// and `drops()` say it.
    pub fn rules(&self) -> items::Rules {
        items::Rules { digging: self.digging().into_iter().collect(), drops: self.drops().into_iter().collect() }
    }

    /// The color of a player's team (`/team color`), 0 for none.
    pub fn team_color(&self, player: u32) -> u8 {
        self.shared.lock().unwrap().team_colors.get(&player).copied().unwrap_or(0)
    }

    /// What a player is seen wearing (`world.wear`), in `WEAR_SLOTS` order,
    /// 0 for nothing: for each game to draw on them.
    pub fn worn(&self, player: u32) -> [Thing; 5] {
        self.shared.lock().unwrap().worn.get(&player).copied().unwrap_or_default()
    }

    /// The sky, when a creation changed it since the host last looked.
    pub fn sky_changes(&mut self) -> Option<crate::sky::Sky> {
        let mut sh = self.shared.lock().unwrap();
        std::mem::take(&mut sh.sky_changed).then_some(sh.sky)
    }

    /// An op sets the weather for `seconds`; creations' own say waits.
    pub fn hold_weather(&mut self, kind: crate::sky::Kind, strength: f32, seconds: f32) {
        let mut sh = self.shared.lock().unwrap();
        if sh.weather_hold <= 0.0 {
            sh.wanted = Some(sh.sky);
        }
        sh.weather_hold = seconds.max(1.0);
        sh.sky.kind = kind;
        sh.sky.strength = strength;
        sh.sky.over = crate::sky::OVER;
        sh.sky = sh.sky.tidy();
        sh.sky_changed = true;
    }

    /// What every player carries, when that's changed (`world.carry`).
    pub fn carried_changes(&mut self) -> Option<Vec<(u32, Vec<crate::held::CarryBox>)>> {
        let mut sh = self.shared.lock().unwrap();
        let changed = std::mem::take(&mut sh.carried_changed);
        drop(sh);
        changed.then(|| self.carry_list())
    }

    /// What every player carries now.
    pub fn carry_list(&self) -> Vec<(u32, Vec<crate::held::CarryBox>)> {
        self.shared.lock().unwrap().carried.iter().map(|(p, (_, b))| (*p, b.clone())).collect()
    }

    /// Whether a creation has this player carry something.
    pub fn carrying(&self, player: u32) -> bool {
        self.shared.lock().unwrap().carried.contains_key(&player)
    }

    /// Says whether the host is on the share screen (`world.sharing`).
    pub fn set_sharing(&mut self, on: bool) {
        self.shared.lock().unwrap().sharing = on;
    }

    /// Lets an op's weather go now, for what creations asked for.
    pub fn release_weather(&mut self) {
        self.tick_weather(f32::INFINITY);
    }

    /// Time passes for an op's weather: when it's over, the weather creations
    /// asked for comes back.
    pub fn tick_weather(&mut self, dt: f32) {
        let mut sh = self.shared.lock().unwrap();
        if sh.weather_hold <= 0.0 {
            return;
        }
        sh.weather_hold -= dt;
        if sh.weather_hold <= 0.0 {
            sh.weather_hold = 0.0;
            if let Some(w) = sh.wanted.take() {
                sh.sky.kind = w.kind;
                sh.sky.strength = w.strength;
                sh.sky.wind = w.wind;
                sh.sky.over = crate::sky::OVER;
                sh.sky_changed = true;
            }
        }
    }

    /// An op holds the season at one, or lets the days say again (the
    /// creation's next word puts it right).
    pub fn lock_season(&mut self, season: Option<crate::sky::Season>) {
        let mut sh = self.shared.lock().unwrap();
        sh.season_lock = season;
        if let Some(season) = season {
            sh.sky.season = season;
            sh.sky.progress = 0.5;
            sh.sky_changed = true;
        }
    }

    /// Limits creations to these seasons and kinds of weather (empty: any).
    pub fn limit_sky(&mut self, seasons: Vec<crate::sky::Season>, weather: Vec<crate::sky::Kind>) {
        let mut sh = self.shared.lock().unwrap();
        sh.seasons_allowed = seasons;
        sh.weather_allowed = weather;
    }

    /// The season an op holds, if one.
    pub fn season_locked(&self) -> Option<crate::sky::Season> {
        self.shared.lock().unwrap().season_lock
    }

    /// The weather an op holds, and the seconds left of it.
    pub fn weather_held(&self) -> Option<f32> {
        let sh = self.shared.lock().unwrap();
        (sh.weather_hold > 0.0).then_some(sh.weather_hold)
    }

    /// Makes the sky as it is fit what the limits allow (at the start).
    pub fn fit_sky(&mut self) {
        let mut sh = self.shared.lock().unwrap();
        let s = sh.sky;
        let (season, kind) = (crate::sky::fit_season(&sh.seasons_allowed, s.season), crate::sky::fit_weather(&sh.weather_allowed, s.kind));
        if season != s.season {
            sh.sky.season = season;
            sh.sky.progress = 0.0;
            sh.sky_changed = true;
        }
        if kind != s.kind {
            sh.sky.kind = kind;
            sh.sky.strength = if kind == crate::sky::Kind::Clear { 0.0 } else { 0.6 };
            sh.sky_changed = true;
        }
    }

    /// The night's die for the northern lights (`sky::Sky::lights`).
    pub fn set_lights(&mut self, lights: f32) {
        let mut sh = self.shared.lock().unwrap();
        sh.sky.lights = lights;
        sh.sky_changed = true;
    }

    /// The sky as creations last said, for a game joining.
    pub fn sky(&self) -> crate::sky::Sky {
        self.shared.lock().unwrap().sky
    }

    /// Where lightning struck since the host last looked.
    pub fn strike_changes(&mut self) -> Vec<Vec3> {
        std::mem::take(&mut self.strikes_out)
    }

    /// The time of day creations see (`world.daytime`).
    pub fn set_day(&mut self, time: f32) {
        self.shared.lock().unwrap().day = Some(time.rem_euclid(1.0));
    }

    /// Players creations sent somewhere (`world.send`): (player, where, what
    /// it's called).
    pub fn send_changes(&mut self) -> Vec<(u32, Vec3, String, Option<Vec3>)> {
        std::mem::take(&mut self.shared.lock().unwrap().sends)
    }

    /// Where this tick's hurts came from, for each player they have one for.
    pub fn hurt_sources(&mut self) -> Vec<(u32, Vec3)> {
        std::mem::take(&mut self.shared.lock().unwrap().hurt_from)
    }

    /// How creations hurt or healed players: (player, the change to their
    /// health, the least health it leaves), one for each player and
    /// `down_to`, in order of player and then `down_to` (0, none, first).
    pub fn health_changes(&mut self) -> Vec<(u32, f32, f32)> {
        let list = std::mem::take(&mut self.shared.lock().unwrap().health);
        // down_to is never below 0, so its bits sort as the numbers do
        let mut out: BTreeMap<(u32, u32), f32> = BTreeMap::new();
        for (p, d, to) in list {
            *out.entry((p, to.to_bits())).or_default() += d;
        }
        out.into_iter().filter(|(_, d)| *d != 0.0).map(|((p, to), d)| (p, d, f32::from_bits(to))).collect()
    }

    /// Messages creations sent their client halves, and who each is for:
    /// the player named, or everyone in `players`.
    pub fn net_changes(&mut self, players: &[u32]) -> Vec<(u32, Note)> {
        let list = std::mem::take(&mut self.shared.lock().unwrap().notes);
        let mut out = vec![];
        for (who, note) in list {
            match who {
                Some(p) if players.contains(&p) => out.push((p, note)),
                Some(_) => {}
                None => out.extend(players.iter().map(|p| (*p, note.clone()))),
            }
        }
        out
    }

    /// Calls a creature's handler for something a player did to it.
    pub fn event(&mut self, voxels: &mut Voxels, herd: &mut Herd, body: u64, event: &str, player: &PlayerInfo) {
        self.event_with(voxels, herd, body, event, player, None);
    }

    /// `event`, and the shot that did it (world 0.19: `hit` from a shot).
    pub(crate) fn event_with(&mut self, voxels: &mut Voxels, herd: &mut Herd, body: u64, event: &str, player: &PlayerInfo, shot: Option<&Shot>) {
        let Some(b) = herd.bodies.get(&body).cloned() else { return };
        let shot = shot.map(|s| (s.fly.id, crate::shots::LOOKS.get(s.fly.look as usize).copied().unwrap_or("stone"), s.power));
        let players = self.players.clone();
        let time = self.time;
        let Some(vm) = self.vms.get_mut(&b.creation) else { return };
        if vm.paused {
            return;
        }
        // one spawned since the last tick hasn't had `spawned` yet: it has it
        // first, or its handlers find the fields it sets missing
        let Ok((t, new)) = vm.instance(&b) else { return };
        let _ = vm.fill(&t, &b, &players);
        let mut log = Vec::new();
        let p = player.clone();
        let creation = b.creation.clone();
        if event == "used" {
            // they came to it, so it may ask them things again
            self.shared.lock().unwrap().ui.quiet.remove(&(player.id, creation.clone()));
        }
        // its kind's behaviours first, so its own handler has the last word
        if let Some(k) = vm.kinds.iter().find(|k| k.name == b.kind && k.behaviours.is_some()).cloned() {
            let mut sounds = Vec::new();
            if let Some(body) = herd.bodies.get_mut(&b.id) {
                crate::behaviours::react(body, &k, event, player, &mut self.behaving, &mut vm.rng, &mut sounds);
            }
            self.shared.lock().unwrap().sounds.extend(sounds.into_iter().map(|p| (None, p)));
        }
        // what a creature gives whoever hit it drops where it stands, for
        // them to pick up
        // (a balloon or a boat packed up by a hit goes straight back instead)
        if event == "hit" && !b.rideable {
            self.shared.lock().unwrap().dropping = Some((player.id, b.pos.floor().as_ivec3()));
        }
        let r = vm.session(voxels, herd, &players, &mut self.out, &creation, time.max(0.001), &mut log, |lua, _| {
            if new {
                if let Some(f) = t.get::<Option<Function>>("spawned")? {
                    f.call::<()>(t.clone())?;
                }
            }
            if let Some(f) = t.get::<Option<Function>>(event)? {
                let shot = match shot {
                    Some((id, look, power)) => {
                        let st = lua.create_table()?;
                        st.set("id", id)?;
                        st.set("look", look)?;
                        st.set("power", power)?;
                        Value::Table(st)
                    }
                    None => Value::Nil,
                };
                f.call::<()>((t.clone(), player_table(lua, &p)?, shot))?;
            }
            Ok(())
        });
        self.shared.lock().unwrap().dropping = None;
        vm.log.extend(log);
        if let Err(e) = r {
            let name = b.kind.clone();
            vm.failed(&name, e, &mut self.out);
        }
    }

    /// Shots set off last tick set off, every shot in the air flies on
    /// `step` seconds, and those that came down are told about.
    fn fly_shots(&mut self, voxels: &mut Voxels, herd: &mut Herd, players: &[PlayerInfo], time: f64, step: f32) {
        let pvp = self.world_rules().pvp;
        // blows creations struck last tick land on the creatures of other
        // creations round them, as the striking player's own hit
        for k in std::mem::take(&mut self.out.strikes) {
            let Some(p) = players.iter().find(|p| p.id == k.player).cloned() else { continue };
            let hit: Vec<u64> = herd
                .bodies
                .values()
                .filter(|b| b.creation != k.creation && b.rider != Some(k.player) && (b.pos + Vec3::Y * b.half.y * 0.5).distance(k.at) <= k.radius + b.half.x)
                .map(|b| b.id)
                .take(MAX_STRUCK)
                .collect();
            for id in hit {
                let shot = Shot {
                    fly: crate::shots::Flying { id: 0, look: 0, pos: k.at, vel: Vec3::ZERO, drop: 0.0, age: 0.0, stuck: false },
                    creation: k.creation.clone(),
                    shooter: k.player,
                    by: None,
                    power: k.power,
                };
                self.event_with(voxels, herd, id, "hit", &p, Some(&shot));
            }
        }
        for s in std::mem::take(&mut self.out.shots) {
            self.shot_news.push(ShotNews::Flew(s.fly.clone()));
            self.shots.push(s);
        }
        let mut landed = Vec::new();
        let mut i = 0;
        while i < self.shots.len() {
            // never the creature its shooter rides, or the one that threw it;
            // a creature's shots hit players, and a player's hit other
            // players only where the world's rules let players hurt each other
            let skip = self.shots[i].by.or_else(|| herd.bodies.values().find(|b| self.shots[i].shooter != 0 && b.rider == Some(self.shots[i].shooter)).map(|b| b.id));
            let others: Vec<PlayerInfo>;
            let targets: &[PlayerInfo] = if self.shots[i].by.is_some() {
                players
            } else if pvp {
                // never a player in another creation's mini game
                let by = self.shots[i].creation.as_str();
                others = players.iter().filter(|p| p.id != self.shots[i].shooter && voxels.arena.owner_at(p.pos).is_none_or(|o| o == by)).cloned().collect();
                &others
            } else {
                &[]
            };
            match crate::shots::advance(&mut self.shots[i].fly, voxels, herd, skip, targets, step) {
                Some(l) => {
                    let s = self.shots.swap_remove(i);
                    self.shot_news.push(ShotNews::Gone(s.fly.id));
                    landed.push((s, l));
                }
                None => i += 1,
            }
        }
        {
            let mut sh = self.shared.lock().unwrap();
            sh.shots_flying.clear();
            for s in &self.shots {
                *sh.shots_flying.entry(s.creation.clone()).or_default() += 1;
            }
        }
        for (s, l) in landed {
            self.shot_landed(voxels, herd, players, time, s, l);
        }
    }

    /// A shot came down: the creature it hit hears `hit`, with who shot it,
    /// and the creation that shot it hears where it landed.
    fn shot_landed(&mut self, voxels: &mut Voxels, herd: &mut Herd, players: &[PlayerInfo], time: f64, s: Shot, l: crate::shots::Landed) {
        use crate::shots::Landed;
        let (at, block, creature, player) = match &l {
            Landed::Creature(id, at) => (*at, None, Some(*id), None),
            Landed::Block(b, at) => (*at, Some(blocks::block(voxels.at(*b)).name), None, None),
            Landed::Player(pid, at) => (*at, None, None, players.iter().find(|p| p.id == *pid).cloned()),
            Landed::Nothing(at) => (*at, None, None, None),
        };
        if let (Some(id), Some(p)) = (creature, players.iter().find(|p| s.shooter != 0 && p.id == s.shooter)) {
            self.event_with(voxels, herd, id, "hit", &p.clone(), Some(&s));
        }
        if let Some(p) = player.as_ref().filter(|_| s.shooter != 0) {
            self.last_hit.insert(p.id, (s.shooter, self.time, voxels.arena.owner_at(p.pos).map(str::to_string).into_iter().collect()));
        }
        let Some(vm) = self.vms.get_mut(&s.creation) else { return };
        let f = {
            let mut w = vm.waiting.lock().unwrap();
            w.landed.iter().position(|(i, _)| *i == s.fly.id).map(|i| w.landed.remove(i).1)
        };
        let Some(f) = f else { return };
        if vm.paused {
            return;
        }
        let mut log = Vec::new();
        let r = vm.session(voxels, herd, players, &mut self.out, &s.creation, time.max(0.001), &mut log, |lua, _| {
            let player = player.as_ref().map(|p| player_table(lua, p)).transpose()?;
            f.call::<()>((vector(at), block, creature, player))
        });
        vm.log.extend(log);
        if let Err(e) = r {
            vm.failed(&s.creation, e, &mut self.out);
        }
    }

    /// The world's time as creations see it, in seconds.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// Runs a few lines of Luau in a running creation's sandbox, as if they
    /// were part of its code, with one tick's time: what they printed and
    /// returned (the dev bridge's `run`). An error here is the caller's, so
    /// it doesn't count toward pausing the creation.
    pub fn run(&mut self, voxels: &mut Voxels, herd: &mut Herd, id: &str, code: &str) -> Result<(Vec<String>, String), String> {
        let players = self.players.clone();
        let time = self.time.max(0.001);
        let vm = self.vms.get_mut(id).ok_or_else(|| format!("{id} isn't running in this world"))?;
        // what it prints goes to its log as usual, and back to the caller
        let kept = std::mem::take(&mut vm.log);
        let mut log = Vec::new();
        let r = vm.session(voxels, herd, &players, &mut self.out, id, time, &mut log, |lua, _| {
            let vals: mlua::MultiValue = lua.load(code).set_name("=run").eval()?;
            Ok(vals.iter().map(show).collect::<Vec<_>>().join(", "))
        });
        let mut printed = std::mem::replace(&mut vm.log, kept);
        printed.extend(log);
        vm.log.extend(printed.iter().cloned());
        if vm.log.len() > 200 {
            let n = vm.log.len() - 200;
            vm.log.drain(..n);
        }
        r.map(|v| (printed, v))
    }

    /// The world that's starting has these of its own.
    pub fn set_own(&mut self, own: crate::commands::own::Own) {
        self.own = Arc::new(own);
        self.started.retain(|id| id != crate::commands::functions::WORLD);
        self.started.push(crate::commands::functions::WORLD.into());
    }

    /// A player did something: has the functions that run on it run, but for
    /// creations other than these, where it's only theirs to hear.
    fn happened(&mut self, event: &str, player: u32, at: Option<Vec3>, only: &[String]) {
        for (id, vm) in self.vms.iter().filter(|(_, vm)| !vm.paused) {
            let Some(f) = vm.functions.on.get(event).filter(|_| only.iter().all(|o| o == id)) else { continue };
            if self.due.len() < crate::commands::functions::MOST_DUE {
                self.due.push(crate::commands::functions::Due { function: format!("{id}:{f}"), player, at });
            }
        }
        // what happens in a mini game's area stays the game's
        if let Some(f) = self.own.functions.on.get(event).filter(|_| only.is_empty() && self.due.len() < crate::commands::functions::MOST_DUE) {
            let function = format!("{}:{f}", crate::commands::functions::WORLD);
            self.due.push(crate::commands::functions::Due { function, player, at });
        }
    }

    /// What objectives count by themselves, from what happened since the
    /// last tick.
    pub(crate) fn count_falls<'a>(&mut self, players: &[PlayerInfo], left: &[PlayerInfo], fell: &[(u32, Vec3)], hits: impl Iterator<Item = (&'a (u32, u32), &'a Vec<String>)>) {
        let now = self.time;
        let mut sh = self.shared.lock().unwrap();
        for ((by, to), owners) in hits {
            // out in the world, only where players can hurt each other
            if sh.rules.pvp || !owners.is_empty() {
                self.last_hit.insert(*to, (*by, now, owners.clone()));
            }
        }
        let name = |id: u32| players.iter().chain(left).find(|p| p.id == id).map(|p| p.name.as_str());
        for (who, _) in fell {
            let by = self.last_hit.remove(who).filter(|(_, at, _)| now - at <= THEIR_DOING);
            let by = by.as_ref().and_then(|(by, _, only)| Some((name(*by)?, only.as_slice())));
            if let Some(n) = name(*who) {
                sh.count_fall(n, by);
            }
        }
        for p in left {
            self.last_hit.remove(&p.id);
        }
        sh.count_levels();
    }

    /// Ticks every creation's creatures, ten times a second.
    pub fn tick(&mut self, voxels: &mut Voxels, herd: &mut Herd, dt: f32) {
        self.time += dt as f64;
        self.tick_acc += dt;
        if self.tick_acc < 0.1 {
            return;
        }
        let step = self.tick_acc;
        self.tick_acc = 0.0;
        let players = self.players.clone();
        let time = self.time;
        let joined: Vec<PlayerInfo> = players.iter().filter(|p| !self.seen.iter().any(|q| q.id == p.id)).cloned().collect();
        let left: Vec<PlayerInfo> = self.seen.iter().filter(|q| !players.iter().any(|p| p.id == q.id)).cloned().collect();
        self.seen = players.clone();
        let drop_shared = self.shared.clone();
        let n = self.block_events.len().min(BLOCK_EVENTS_A_TICK);
        let block_events: Vec<_> = self.block_events.drain(..n).collect();
        // and what they used their hands on nothing with
        let n = self.item_events.len().min(BLOCK_EVENTS_A_TICK);
        let item_events: Vec<(u32, Vec3, Thing)> = {
            let sh = self.shared.lock().unwrap();
            self.item_events.drain(..n).map(|(p, aim)| (p, aim, sh.held.get(&p).copied().unwrap_or(0))).collect()
        };
        // and who fell
        let fell_events = std::mem::take(&mut self.fell_events);
        let hit_events = std::mem::take(&mut self.hit_events);
        // inside a mini game's area only the mini game hears players hit
        // each other: the creation that owns where either of them stands
        let hit_owners: Vec<Vec<String>> = hit_events
            .iter()
            .map(|(by, to)| [by, to].iter().filter_map(|id| players.iter().find(|p| p.id == **id)).filter_map(|p| voxels.arena.owner_at(p.pos)).map(str::to_string).collect())
            .collect();
        let command_events = std::mem::take(&mut self.command_events);
        // recipes: the fetch now, the craft a tick after it
        let craft_events = std::mem::take(&mut self.craft_events);
        let grid_crafts = std::mem::take(&mut self.grid_crafts);
        let fetch_events = std::mem::take(&mut self.fetch_events);
        self.craft_events = fetch_events.iter().map(|(p, c, s, i, _)| (*p, c.clone(), s.clone(), *i, vec![])).collect();
        self.craft_events.extend(grid_crafts);
        // and where lightning struck, since the last tick
        let struck = std::mem::take(&mut self.shared.lock().unwrap().strikes);
        self.strikes_out.extend(struck.iter().copied());
        if self.strikes_out.len() > 16 {
            let extra = self.strikes_out.len() - 16;
            self.strikes_out.drain(..extra);
        }
        {
            let mut sh = self.shared.lock().unwrap();
            for p in &left {
                sh.input.forget_player(p.id);
                sh.pockets.remove(&p.id);
                sh.ui.forget_player(p.id);
                sh.healing.retain(|k, _| k.0 != p.id);
                sh.guard.retain(|k, _| k.0 != p.id);
                sh.healing_changed.remove(&p.id);
                sh.absorbs.retain(|a| a.0 != p.id);
                sh.vitals.remove(&p.id);
                sh.effort.remove(&p.id);
                sh.held.remove(&p.id);
                sh.carried_changed |= sh.carried.remove(&p.id).is_some();
                sh.worn.remove(&p.id);
                sh.names.remove(&p.id);
                sh.haste.retain(|k, _| k.0 != p.id);
                sh.haste_changed.remove(&p.id);
                sh.stages.forget_player(p.id);
                sh.might.retain(|k, _| k.0 != p.id);
                sh.perks.retain(|k, _| k.0 != p.id);
                sh.perks_changed.remove(&p.id);
                sh.xp_left.retain(|k, _| k.0 != p.id);
                sh.xp_changed.remove(&p.id);
                sh.wakes_changed.remove(&p.id);
                sh.effects.retain(|k, _| k.0 != p.id);
                sh.goals_changed.remove(&p.id);
            }
            for p in &joined {
                sh.names.insert(p.id, p.name.clone());
                // their XP from before, if they've played here
                sh.xp_changed.insert(p.id);
                sh.wakes_changed.insert(p.id);
                sh.goals_changed.insert(p.id);
                sh.stages.tell(p.id);
            }
            sh.ui.joined.extend(joined.iter().map(|p| p.id));
            sh.ui.time = time;
            sh.run_effects();
        }
        self.count_falls(&players, &left, &fell_events, hit_events.iter().zip(&hit_owners));
        self.shared.lock().unwrap().show_marks(&players, &voxels.arena);
        // functions that run on any of that
        if !self.own.functions.on.is_empty() || self.vms.values().any(|vm| !vm.functions.on.is_empty()) {
            let middle = |p: &IVec3| Some(p.as_vec3() + Vec3::new(0.5, 0.0, 0.5));
            joined.iter().for_each(|p| self.happened("player_joined", p.id, None, &[]));
            block_events.iter().for_each(|(p, e, at, _)| self.happened(e, *p, middle(at), &[]));
            item_events.iter().for_each(|(p, ..)| self.happened("item_used", *p, None, &[]));
            fell_events.iter().for_each(|(p, at)| self.happened("player_fell", *p, Some(*at), &[]));
            for ((by, to), owners) in hit_events.iter().zip(&hit_owners) {
                if let Some(v) = players.iter().find(|p| p.id == *to) {
                    self.happened("player_hit", *by, Some(v.pos), owners);
                }
            }
            left.iter().for_each(|p| self.happened("player_left", p.id, None, &[]));
        }
        self.behaving.retain(|i, _| herd.bodies.contains_key(i));
        self.fly_shots(voxels, herd, &players, time, step);
        self.keep_summoned(herd);
        // round the creations from where the last busy tick stopped
        let mut order: Vec<String> = self.vms.keys().cloned().collect();
        if let Some(at) = self.resume_at.take().and_then(|r| order.iter().position(|k| *k == r)) {
            order.rotate_left(at);
        }
        let budget = ALL_TICK_BUDGET - std::mem::take(&mut self.commands_took).min(ALL_TICK_BUDGET / 2);
        let all_began = Instant::now();
        for id in &order {
            let Some(vm) = self.vms.get_mut(id) else { continue };
            if vm.paused {
                continue;
            }
            let rushed = all_began.elapsed() > budget;
            if rushed && self.resume_at.is_none() {
                self.resume_at = Some(id.clone());
            }
            // its creatures' step: what they missed, or nothing while rushed
            let creature_step = if rushed {
                vm.owed = (vm.owed + step).min(1.0);
                None
            } else {
                Some(step + std::mem::take(&mut vm.owed))
            };
            // keep each kind's numbers up, counting those that came as it
            for k in vm.kinds.clone() {
                let have = herd.bodies.values().filter(|b| b.creation == *id && b.born == k.name).count() as u32;
                for i in have..k.count {
                    let a = i as f32 * 2.4;
                    let mut at = k.home + Vec3::new(a.cos() * 2.5, 2.0, a.sin() * 2.5);
                    // never inside the ground
                    at.y = at.y.max(voxels.top(at.x.floor() as i32, at.z.floor() as i32) as f32 + 1.2);
                    herd.spawn(id, &k, at);
                }
            }
            let by_id = vm.by_id.clone();
            vm.instances.retain(|i, _| {
                let here = herd.bodies.contains_key(i);
                if !here {
                    let _ = by_id.raw_set(*i, Value::Nil);
                }
                here
            });
            // what its creatures do by themselves, before its own code
            if vm.kinds.iter().any(|k| k.behaviours.is_some()) {
                let held = self.shared.lock().unwrap().held.clone();
                let mut sounds = Vec::new();
                crate::behaviours::step(herd, id, &vm.kinds, &players, &held, &mut self.behaving, &mut vm.rng, step, &mut sounds);
                self.shared.lock().unwrap().sounds.extend(sounds.into_iter().map(|p| (None, p)));
            }
            let bodies: Vec<Body> = herd.bodies.values().filter(|b| b.creation == *id).cloned().collect();
            let mut calls = Vec::new();
            let mut astray: Vec<(u64, mlua::Error)> = vec![];
            for b in &bodies {
                match vm.instance(b) {
                    Ok((t, new)) => {
                        let _ = vm.fill(&t, b, &players);
                        calls.push((t, new, b.id));
                    }
                    Err(_) => continue,
                }
            }
            let mut log = Vec::new();
            let waiting = vm.waiting.clone();
            {
                // a player who used a block this creation listens for came to it, so it may ask them things again
                let listens = waiting.lock().unwrap().on.iter().any(|(e, _)| e == "block_used");
                if listens {
                    let mut sh = self.shared.lock().unwrap();
                    for (pid, ..) in block_events.iter().filter(|e| e.1 == "block_used") {
                        sh.ui.quiet.remove(&(*pid, id.clone()));
                    }
                }
            }
            {
                let mut w = waiting.lock().unwrap();
                w.sound_budget = (w.sound_budget + step * SOUNDS_A_SECOND).min(SOUNDS_A_SECOND);
                w.note_budget = (w.note_budget + step * NOTES_A_SECOND).min(NOTES_A_SECOND);
                w.strike_budget = (w.strike_budget + step * crate::sky::STRIKES_A_SECOND).min(crate::sky::STRIKES_AT_ONCE);
                for b in w.heard_from.values_mut() {
                    *b += step * NOTES_UP_A_SECOND;
                }
                w.heard_from.retain(|_, b| *b < NOTES_UP_A_SECOND);
            }
            if !left.is_empty() {
                // questions to players who went get no answer
                let mut w = waiting.lock().unwrap();
                w.asks.retain(|a| !left.iter().any(|p| p.id == a.1));
                w.answers.retain(|a| !left.iter().any(|p| p.id == a.1));
                w.notes.retain(|n| !left.iter().any(|p| p.id == n.0));
            }
            let began = Instant::now();
            let r = vm.session(voxels, herd, &players, &mut self.out, id, time, &mut log, |lua, _| {
                // who came and went
                if !joined.is_empty() || !left.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for (event, list) in [("player_joined", &joined), ("player_left", &left)] {
                        for p in list.iter() {
                            for (_, f) in on.iter().filter(|(e, _)| e == event) {
                                f.call::<()>(player_table(lua, p)?)?;
                            }
                        }
                    }
                }
                // whose progress is here (saves 0.1), and after a reload
                // everyone's again
                if let Some(f) = { let g = waiting.lock().unwrap().saves_ready.clone(); g } {
                    let settled = drop_shared.lock().unwrap().saves.settled(id);
                    for (pid, kept) in settled {
                        let Some(p) = players.iter().find(|p| p.id == pid) else { continue };
                        f.call::<()>((player_table(lua, p)?, kept))?;
                    }
                }
                // what players have in it (shop 0.1)
                if let Some(f) = { let g = waiting.lock().unwrap().shop_on.clone(); g } {
                    let news = drop_shared.lock().unwrap().shop.news(id, |p| players.iter().any(|q| q.id == p));
                    for (pid, product) in news {
                        let Some(p) = players.iter().find(|p| p.id == pid) else { continue };
                        f.call::<()>((player_table(lua, p)?, product))?;
                    }
                }
                // what came of the commands it ran (command 0.1)
                let went: Vec<_> = drop_shared.lock().unwrap().code.went.extract_if(.., |w| w.home == *id).collect();
                for w in went {
                    let f = waiting.lock().unwrap().went.remove(&w.ask);
                    if let Some(f) = f {
                        f.call::<()>((w.ok, w.count, w.why))?;
                    }
                }
                // what players did to blocks
                if !block_events.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for (pid, event, at, b) in &block_events {
                        let Some(p) = players.iter().find(|p| p.id == *pid) else { continue };
                        // what a break gives lies where the block was
                        if *event == "block_broken" {
                            drop_shared.lock().unwrap().dropping = Some((*pid, *at));
                        }
                        let mut done = Ok(());
                        for (_, f) in on.iter().filter(|(e, _)| e == event) {
                            done = f.call::<()>((player_table(lua, p)?, vector(at.as_vec3() + Vec3::splat(0.5)), if *event == "item_placed" { items::name(*b) } else { blocks::block(*b).name }));
                            if done.is_err() {
                                break;
                            }
                        }
                        drop_shared.lock().unwrap().dropping = None;
                        done?;
                    }
                }
                // what players used on nothing: what's in hand (nil for
                // nothing), and the way they looked (world 0.18)
                if !item_events.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for (pid, aim, held) in &item_events {
                        let Some(p) = players.iter().find(|p| p.id == *pid) else { continue };
                        for (_, f) in on.iter().filter(|(e, _)| e == "item_used") {
                            f.call::<()>((player_table(lua, p)?, (*held != 0).then(|| items::name(*held)), vector(*aim)))?;
                        }
                    }
                }
                // players whose health ran out, and where (world 0.21)
                if !fell_events.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for (pid, at) in &fell_events {
                        let Some(p) = players.iter().find(|p| p.id == *pid) else { continue };
                        for (_, f) in on.iter().filter(|(e, _)| e == "player_fell") {
                            f.call::<()>((player_table(lua, p)?, vector(*at)))?;
                        }
                    }
                }
                // commands players typed that creations answer (world 0.39)
                if !command_events.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for (pid, name) in &command_events {
                        let Some(p) = players.iter().find(|p| p.id == *pid) else { continue };
                        for (_, f) in on.iter().filter(|(e, _)| e == "command") {
                            f.call::<()>((player_table(lua, p)?, name.as_str()))?;
                        }
                    }
                }
                // players hitting players (world 0.28): who hit, and who
                if !hit_events.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for ((by, to), owners) in hit_events.iter().zip(&hit_owners) {
                        if owners.iter().any(|o| o != id) {
                            continue;
                        }
                        let (Some(a), Some(v)) = (players.iter().find(|p| p.id == *by), players.iter().find(|p| p.id == *to)) else { continue };
                        for (_, f) in on.iter().filter(|(e, _)| e == "player_hit") {
                            f.call::<()>((player_table(lua, a)?, player_table(lua, v)?))?;
                        }
                    }
                }
                // recipes players asked for from the item guide (world 0.29)
                if !fetch_events.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for (pid, creation, station, index, at) in &fetch_events {
                        let (Some(p), Some(row)) = (players.iter().find(|p| p.id == *pid), crate::recipes::get(creation, station, *index)) else { continue };
                        for (_, f) in on.iter().filter(|(e, _)| e == "recipe_fetch") {
                            let wants = lua.create_table()?;
                            for (name, n) in &row.want {
                                wants.set(name.as_str(), *n)?;
                            }
                            f.call::<()>((player_table(lua, p)?, wants, vector(*at)))?;
                        }
                    }
                }
                if !craft_events.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for (pid, _creation, station, index, used) in craft_events.iter().filter(|e| e.1 == *id) {
                        let Some(p) = players.iter().find(|p| p.id == *pid) else { continue };
                        for (_, f) in on.iter().filter(|(e, _)| e == "recipe_craft") {
                            // world 0.42: made from the grid, what was laid out is what's taken
                            let took = lua.create_table()?;
                            for (name, n) in used {
                                took.set(name.as_str(), *n)?;
                            }
                            f.call::<()>((player_table(lua, p)?, station.as_str(), *index + 1, if used.is_empty() { None } else { Some(took) }))?;
                        }
                    }
                }
                // lightning, wherever it struck (sky 0.1)
                if !struck.is_empty() {
                    let on = waiting.lock().unwrap().on.clone();
                    for at in &struck {
                        for (_, f) in on.iter().filter(|(e, _)| e == SKY_STRIKE) {
                            f.call::<()>(vector(*at))?;
                        }
                    }
                }
                // answers to its questions: the choice, from 1, or nil
                let answers = std::mem::take(&mut waiting.lock().unwrap().answers);
                for (ask, pid, choice) in answers {
                    let f = {
                        let mut w = waiting.lock().unwrap();
                        let Some(i) = w.asks.iter().position(|a| a.0 == ask) else { continue };
                        w.asks.remove(i).2
                    };
                    let Some(p) = players.iter().find(|p| p.id == pid) else { continue };
                    f.call::<()>((player_table(lua, p)?, choice.map(|c| c + 1)))?;
                }
                // messages from players' client halves
                let notes = std::mem::take(&mut waiting.lock().unwrap().notes);
                if !notes.is_empty() {
                    let on = waiting.lock().unwrap().net_on.clone();
                    for (pid, topic, value) in notes {
                        let Some(p) = players.iter().find(|p| p.id == pid) else { continue };
                        for (_, f) in on.iter().filter(|(t, _)| *t == topic) {
                            f.call::<()>((player_table(lua, p)?, from_json(lua, &value)?))?;
                        }
                    }
                }
                // actions players pressed
                let presses = std::mem::take(&mut waiting.lock().unwrap().presses);
                if !presses.is_empty() {
                    let inputs = waiting.lock().unwrap().inputs.clone();
                    for (pid, action) in presses {
                        let Some(p) = players.iter().find(|p| p.id == pid) else { continue };
                        for (_, f) in inputs.iter().filter(|(a, _)| *a == action) {
                            f.call::<()>(player_table(lua, p)?)?;
                        }
                    }
                }
                run_timers(&waiting, step as f64)?;
                for (t, new, id) in &calls {
                    let its = || -> mlua::Result<()> {
                        if *new {
                            if let Some(f) = t.get::<Option<Function>>("spawned")? {
                                f.call::<()>(t.clone())?;
                            }
                        }
                        if let Some(step) = creature_step {
                            if let Some(f) = t.get::<Option<Function>>("tick")? {
                                f.call::<()>((t.clone(), step))?;
                            }
                        }
                        Ok(())
                    };
                    match its() {
                        // one a command brought that can't do without what its
                        // creation gives it isn't the others' trouble
                        Err(e) if *id >= crate::commands::creatures::SUMMONED && !e.to_string().contains(TOO_LONG) => astray.push((*id, e)),
                        r => r?,
                    }
                }
                Ok(())
            });
            let ms = began.elapsed().as_secs_f32() * 1000.0;
            vm.tick_ms = if vm.tick_ms == 0.0 { ms } else { vm.tick_ms * 0.95 + ms * 0.05 };
            vm.tick_peak = (vm.tick_peak * 0.99).max(ms);
            vm.ticks += 1;
            if vm.ticks % 10 == 1 {
                vm.shown = (vm.tick_ms, vm.tick_peak, vm.memory());
            }
            vm.log.extend(log);
            if vm.log.len() > 200 {
                let n = vm.log.len() - 200;
                vm.log.drain(..n);
            }
            for (body, e) in astray {
                if let Some(b) = herd.bodies.remove(&body) {
                    let e = tidy_error(&e);
                    vm.log.push(format!("error: {} from a command: {e}", b.kind));
                    self.out.toasts.push(format!("{} can't be brought by a command, so it left again: {e}", b.kind));
                }
            }
            match r {
                Ok(()) => {
                    if vm.errors > 0 {
                        vm.errors -= 1;
                    }
                }
                Err(e) => {
                    let name = bodies.first().map(|b| b.kind.clone()).unwrap_or_else(|| id.clone());
                    vm.failed(&name, e, &mut self.out);
                }
            }
        }
    }
}

/// What a kit line says: an item's name and how many ("Bread 4"; one when
/// there's no count), None when there's no such item.
pub fn parse_kit_line(line: &str) -> Option<(Thing, u32)> {
    let line = line.trim();
    let (name, n) = match line.rsplit_once(char::is_whitespace) {
        Some((name, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => (name.trim(), n.parse::<u32>().unwrap_or(1).clamp(1, 99)),
        _ => (line, 1),
    };
    items::by_name(name).map(|t| (t, n))
}

/// A starting kit of basic wooden tools, for the settings' one-tap start.
pub const DEFAULT_KIT: [&str; 6] = ["Wooden pickaxe", "Wooden axe", "Wooden shovel", "Wooden sword", "Torch 4", "Bread 4"];
