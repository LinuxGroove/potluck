//! Worlds the player keeps. Each lives in its own folder under `worlds/`
//! in the data folder and saves as they play: every two minutes, when the
//! pause menu opens, on leaving and on quitting. A save holds the island
//! (`made::world_bytes`: every block, run-length encoded), what creations
//! keep (`@potluck/store`), their boards, the creations running besides the
//! base game's, and the player: what they carry, their health and where
//! they stood. Friends' worlds and servers aren't kept here: their host
//! keeps them. `--play` and `--shot` use the title's own world, which is
//! never saved, so pictures stay comparable.

use std::path::{Path, PathBuf};
use crate::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::items::{self, Slots};
use crate::creations::{Creation, Library, Origin, Payload};
use crate::creatures::Herd;
use crate::hosting::Boards;
use crate::net::{Net, Role};
use crate::player::Me;
use crate::script::{Scripts, Store};
use crate::settings::{self, Settings};
use crate::ui::{Act, Acts, Focus, Screen, Toasts, WorldInfo};
use crate::world::Voxels;
use crate::worldcfg::{self, WorldConfig};

/// Seconds between saves while playing.
pub const SAVE_EVERY: f32 = 120.0;
/// The longest name a world can have.
const LONGEST_NAME: usize = worldcfg::LONGEST_NAME;

/// A kept world, as the list shows it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Kept {
    /// Its folder's name.
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub seed: u32,
    /// When it was made and last played, in seconds since 1970.
    pub created: u64,
    pub played: u64,
    /// How dangerous it is (`world.danger`); gentle for one from before.
    #[serde(default)]
    pub danger: crate::script::Danger,
    /// What it allows (`world.rule`); the defaults for one from before.
    #[serde(default)]
    pub rules: crate::script::WorldRules,
    /// The mode it keeps everyone in (true for survival), or none for each
    /// player's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<bool>,
    /// A game from the market: it starts fresh every time it's played, and
    /// keeps only its boards.
    #[serde(default)]
    pub game: bool,
    /// A story from the market or the built-in one: its own world for each
    /// player, cheats always off and survival kept (see docs/story-mode-plan.md).
    #[serde(default)]
    pub story: bool,
    /// The mini game this world is kept for (`games::world_key`): Games
    /// makes one for each, and it's left out of the player's worlds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minigame: Option<String>,
    /// The market code it's shared as, once it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared: Option<String>,
    /// The market code it came from, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The creations it came with, by market code, fetched once it's here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wants: Vec<Want>,
    /// The mode new players begin in (true for survival), when the world
    /// says; they may change it unless `mode` keeps them in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_mode: Option<bool>,
    /// Ops have their commands (and the host in their own world).
    #[serde(default = "yes")]
    pub cheats: bool,
    /// So does whoever made a creation that runs here, for what's its own.
    #[serde(default = "yes")]
    pub makers: bool,
    /// What new players get once (`starting_kit` in world.toml).
    #[serde(default)]
    pub kit: Vec<String>,
    /// The day goes by; off, the sun stays at `time_start`.
    #[serde(default = "yes")]
    pub daylight: bool,
    /// A time to begin at (`worldcfg::TIMES`, or a tick count); empty for the world's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub time_start: String,
    /// Where new players begin (`worldcfg::BIOMES`); empty for the Green.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start_biome: String,
    /// Creations of the player's own that run here from the start, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enable: Vec<String>,
    /// Creations that never run here, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disable: Vec<String>,
    /// The functions it has run by themselves, and commands of its own
    /// (`commands::own`); the files are in its `functions/` folder.
    #[serde(default, skip_serializing_if = "potluck_commands::functions::ByItself::is_empty")]
    pub functions: potluck_commands::functions::ByItself,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub commands: std::collections::BTreeMap<String, potluck_commands::made::Declared>,
}

fn yes() -> bool {
    true
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            seed: 0,
            created: 0,
            played: 0,
            danger: Default::default(),
            rules: Default::default(),
            mode: None,
            game: false,
            story: false,
            minigame: None,
            shared: None,
            from: None,
            wants: vec![],
            start_mode: None,
            cheats: true,
            makers: true,
            kit: vec![],
            daylight: true,
            time_start: String::new(),
            start_biome: String::new(),
            enable: vec![],
            disable: vec![],
            functions: Default::default(),
            commands: Default::default(),
        }
    }
}

/// A creation a shared world brings along, by its market code.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Want {
    pub code: String,
    /// The version it was shared with; none for the newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    #[serde(default)]
    pub name: String,
}

/// A shared world's `world.toml`: how to make it again, and what it runs.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Plan {
    pub seed: u32,
    pub danger: crate::script::Danger,
    /// "survival", "creative" or "" for each player's own.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mode: String,
    /// A game: starts fresh every time someone plays it.
    pub game: bool,
    /// The generator version (`world::GEN`) a story's seed was made for;
    /// 0 for a world that doesn't say.
    #[serde(skip_serializing_if = "is_zero")]
    pub generator: u32,
    /// Where players start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<[f32; 3]>,
    pub rules: crate::script::WorldRules,
    pub creations: Vec<Want>,
    /// Cheats, the day and where players begin, when the world says (a
    /// world shared before they existed has the usual).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cheats: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daylight: Option<bool>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub time_start: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub start_biome: String,
    /// What a server holds: the season, the weather, and which base
    /// creations run (as `server.toml` says them). A game at home doesn't
    /// use these yet.
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::hosting::one_or_many")]
    pub season: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::hosting::one_or_many")]
    pub weather: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub base: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub base_only: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub base_off: Vec<String>,
}

/// What a server takes from a world on the market, besides the settings
/// it puts into its own config.
#[derive(Debug, Default)]
pub struct Applied {
    /// The world's blocks, for a server that has none saved yet.
    pub blocks: Option<Vec<u8>>,
    /// What its creations kept.
    pub store: Option<String>,
    /// The creations it runs, to fetch from the market.
    pub wants: Vec<Want>,
    /// Its functions' files, and whether its functions and commands are
    /// the ones the server has.
    pub functions: std::collections::BTreeMap<String, String>,
    pub own: bool,
}

/// Puts a market world's setup into a server's settings. The server's own
/// word wins: a setting is taken from the world only where the server
/// still has the usual one. Who may join, who's an op, the address and
/// every limit stay the server's, and are never in a world.
pub fn apply_to_server(cfg: &mut crate::hosting::ServerConfig, p: &Payload) -> Result<Applied, String> {
    use crate::hosting::Mode;
    if !p.manifest.is_world() {
        return Err("that isn't a world".into());
    }
    let plan: Plan = p.files.get("world.toml").and_then(|t| toml::from_str(t).ok()).ok_or("that world has no world.toml")?;
    let blocks = unpack_blocks(&p.files)?;
    if let Some(b) = &blocks {
        crate::made::read_world(b).ok_or("its blocks are damaged")?;
    }
    if cfg.seed == crate::SEED {
        cfg.seed = plan.seed;
    }
    if cfg.danger == crate::script::Danger::Gentle {
        cfg.danger = plan.danger;
    }
    if cfg.mode == Mode::Survival {
        match plan.mode.as_str() {
            "creative" => cfg.mode = Mode::Creative,
            "" => cfg.mode = Mode::Choose,
            _ => {}
        }
    }
    cfg.fire_spreads &= plan.rules.fire_spreads;
    cfg.mob_griefing &= plan.rules.mob_griefing;
    cfg.pvp |= plan.rules.pvp;
    cfg.keep_inventory |= plan.rules.keep_inventory;
    if plan.cheats == Some(false) {
        cfg.cheats = false;
    }
    if plan.daylight == Some(false) && cfg.time.trim().is_empty() {
        cfg.time = if crate::worldcfg::clock_of(&plan.time_start).is_some() { plan.time_start.clone() } else { "day".into() };
    }
    if cfg.season.is_empty() {
        cfg.season = plan.season.clone();
    }
    if cfg.weather.is_empty() {
        cfg.weather = plan.weather.clone();
    }
    if cfg.base == "all" && cfg.base_only.is_empty() && cfg.base_off.is_empty() && !plan.base.is_empty() {
        cfg.base = plan.base.clone();
        cfg.base_only = plan.base_only.clone();
        cfg.base_off = plan.base_off.clone();
    }
    // all of its own or none, as they're made for each other
    let own = cfg.functions.is_empty() && cfg.commands.is_empty();
    let functions: std::collections::BTreeMap<_, _> = p.files.iter().filter(|(n, _)| own && crate::commands::own::is_file(n)).map(|(n, t)| (n.clone(), t.clone())).collect();
    if own {
        cfg.functions = p.manifest.functions.clone();
        cfg.commands = p.manifest.commands.clone();
    }
    // a world's words are someone else's: only what the server's own check accepts
    cfg.check()?;
    let store = p.files.get("store.json").filter(|s| serde_json::from_str::<serde_json::Value>(s).is_ok()).cloned();
    Ok(Applied { blocks, store, wants: plan.creations.into_iter().take(64).collect(), functions, own })
}

/// Blocks are packed into files of at most this many letters.
const CHUNK: usize = 120_000;

/// Where the player stood and what they had, saved with the world. Things
/// go by name, so a save outlives a block's id changing.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Stood {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub slot: usize,
    /// Every slot's thing, the hotbar's then the backpack's ("" for none),
    /// and how many of it.
    #[serde(alias = "hotbar")]
    pub pockets: Vec<String>,
    pub counts: Vec<u32>,
    pub health: f32,
    pub flying: bool,
    /// The foot of the bed they wake at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bed: Option<[i32; 3]>,
}

impl Stood {
    pub fn of(me: &Me) -> Stood {
        Stood {
            pos: me.pos.to_array(),
            yaw: me.yaw,
            pitch: me.pitch,
            slot: me.slot,
            pockets: me.pockets.0.iter().map(|s| if s.thing == 0 { String::new() } else { items::name(s.thing).to_string() }).collect(),
            counts: me.pockets.0.iter().map(|s| s.count).collect(),
            health: me.health,
            flying: me.flying,
            bed: me.bed.map(|b| b.to_array()),
        }
    }

    /// Puts the player back as they were. A thing that's gone (its
    /// creation isn't here any more) leaves its slot empty.
    pub fn put(&self, me: &mut Me, voxels: &Voxels) {
        me.respawn(voxels, None);
        let pos = Vec3::from_array(self.pos);
        if pos.is_finite() {
            me.place(pos);
        }
        me.yaw = if self.yaw.is_finite() { self.yaw } else { 0.0 };
        me.pitch = if self.pitch.is_finite() { self.pitch.clamp(-1.55, 1.55) } else { 0.0 };
        me.slot = self.slot.min(8);
        // nothing carried over from the world before; a save with no pockets
        // listed (a world from the market) begins with the starting kit
        me.cursor = None;
        me.fetching = None;
        me.pockets = if self.pockets.is_empty() { Slots::starting(crate::blocks::STARTER_HOTBAR) } else { Slots::default() };
        for (i, slot) in me.pockets.0.iter_mut().enumerate() {
            match self.pockets.get(i).and_then(|n| items::by_name(n)) {
                Some(t) => {
                    slot.thing = t;
                    slot.count = self.counts.get(i).copied().unwrap_or(0).min(items::stack(t));
                }
                None => slot.count = 0,
            }
        }
        if self.health.is_finite() && self.health > 0.0 {
            me.health = self.health.min(crate::player::MAX_HEALTH);
        }
        me.flying = self.flying;
        me.bed = self.bed.map(IVec3::from_array);
    }
}

/// A creation that was running, besides the base game's: the player's own
/// by its folder, anyone else's whole.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Ran {
    id: String,
    #[serde(default)]
    mine: bool,
    #[serde(default)]
    payload: Option<Payload>,
}

/// Everything a kept world's folder holds.
pub struct Loaded {
    pub kept: Kept,
    /// None for a world that's never been saved: it starts from its seed.
    pub voxels: Option<Voxels>,
    pub store: Store,
    pub boards: Boards,
    ran: Vec<Ran>,
    pub stood: Option<Stood>,
}

/// The kept world being played, if any.
#[derive(Resource, Default)]
pub struct Current {
    pub id: Option<String>,
    /// Seconds since it last saved.
    pub since: f32,
    /// Creations being fetched for worlds from the market: code to world.
    pub fetching: std::collections::HashMap<String, String>,
}

impl Current {
    /// Asks the market for what a world from it still has to fetch.
    pub fn fetch(&mut self, id: &str, shares: &crate::share::ShareJobs, settings: &Settings) -> usize {
        let wants = pending(id);
        for w in &wants {
            let code = crate::share::clean_code(&w.code);
            if self.fetching.insert(code.clone(), id.to_string()).is_none() {
                shares.load(&crate::share::Who::of(settings), &code, w.version);
            }
        }
        wants.len()
    }
}

fn root() -> PathBuf {
    settings::data_dir().join("worlds")
}

/// A kept world's folder.
pub fn folder(id: &str) -> Option<PathBuf> {
    dir(id)
}

/// A world's folder, if `id` is one (a plain name, never a path).
fn dir(id: &str) -> Option<PathBuf> {
    let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    plain.then(|| root().join(id))
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| format!("couldn't save {}: {e}", path.display()))
}

fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok())
}

/// The kept worlds, last played first.
pub fn list() -> Vec<Kept> {
    let mut out = every();
    out.retain(|k| k.minigame.is_none() && !hosted_before(k));
    out
}

/// A world an earlier Host a game made, a new one every time: nothing in it
/// lasts, so it isn't one of the player's worlds either. It stays on disk.
fn hosted_before(k: &Kept) -> bool {
    k.seed == crate::world::VOID_SEED && k.from.is_none() && !k.cheats && k.enable.len() == 1 && k.disable.len() > 1 && !k.daylight && k.time_start == "noon"
}

/// The worlds kept for mini games, played lately first.
pub fn list_games() -> Vec<Kept> {
    let mut out = every();
    out.retain(|k| k.minigame.is_some());
    out
}

fn every() -> Vec<Kept> {
    let mut out = vec![];
    for entry in std::fs::read_dir(root()).into_iter().flatten().flatten() {
        let id = entry.file_name().to_string_lossy().to_string();
        if dir(&id).is_none() {
            continue;
        }
        // what its world.toml says, or the last the game wrote when that's broken
        if let Some(mut k) = read_kept(&entry.path()).ok().or_else(|| read_json::<Kept>(&entry.path().join("meta.json"))) {
            k.id = id;
            out.push(k);
        }
    }
    out.sort_by(|a, b| b.played.cmp(&a.played).then(a.name.cmp(&b.name)));
    out
}

/// The name the next new world gets: "World 1", "World 2" and so on.
pub fn next_name() -> String {
    let have = list();
    let n = (1..).find(|n| !have.iter().any(|k| k.name == format!("World {n}")) && dir(&format!("world-{n}")).is_some_and(|d| !d.exists())).unwrap_or(1);
    format!("World {n}")
}

/// Makes a new world's folder from a seed of its own, or the one given,
/// with the usual settings.
/// `Kept.from` of the player's own copy of Potluck's story.
/// Where a story starts and restarts its player: a few blocks from Ellin's
/// hall (x, z), which Luck of the Pot places at (180, 188).
pub const STORY_SPAWN: (f32, f32) = (181.5, 190.5);

pub const OFFICIAL_STORY: &str = "potluck-story";

/// The player's world for Potluck's own story: the one they've begun, or a
/// new one. Always survival with no cheats, and always theirs alone.
pub fn official_story() -> Result<String, String> {
    if let Some(k) = list().into_iter().find(|k| k.story && k.from.as_deref() == Some(OFFICIAL_STORY)) {
        return Ok(k.id);
    }
    let mut cfg = WorldConfig { name: "Potluck Story".into(), ..Default::default() };
    cfg.game.mode = "survival".into();
    cfg.game.locked = true;
    cfg.game.cheats = false;
    let mut k = create(&cfg)?;
    k.story = true;
    k.from = Some(OFFICIAL_STORY.into());
    let d = dir(&k.id).ok_or("a world needs a plain name")?;
    write_meta(&d, &k)?;
    Ok(k.id)
}

pub fn make(seed: Option<u32>) -> Result<Kept, String> {
    create(&WorldConfig { seed: seed.map(|s| s.to_string()).unwrap_or_default(), ..Default::default() })
}

/// Makes a new world's folder with these settings, and writes its
/// `world.toml`. No name makes it "World 1", "World 2" and so on, and no
/// seed one of its own.
pub fn create(cfg: &WorldConfig) -> Result<Kept, String> {
    let mut cfg = cfg.clone();
    if cfg.name.trim().is_empty() {
        cfg.name = next_name();
    }
    cfg.check()?;
    let n = (1..).find(|n| dir(&format!("world-{n}")).is_some_and(|d| !d.exists())).unwrap_or(1);
    let seed = worldcfg::seed_of(&cfg.seed).unwrap_or_else(|| {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        (t as u32) ^ ((t >> 32) as u32).rotate_left(7) ^ std::process::id()
    });
    cfg.seed = seed.to_string();
    let mut kept = Kept { id: format!("world-{n}"), created: now(), played: now(), ..Default::default() };
    kept.take(&cfg);
    let d = dir(&kept.id).ok_or("a world needs a plain name")?;
    std::fs::create_dir_all(&d).map_err(|e| format!("couldn't make {}: {e}", d.display()))?;
    write_meta(&d, &kept)?;
    Ok(kept)
}

/// A kept world's `world.toml`.
pub fn config_path(id: &str) -> Option<PathBuf> {
    dir(id).map(|d| d.join(worldcfg::FILE))
}

/// A kept world as its folder says: meta.json with `world.toml` laid over
/// it, so a settings file someone edited is what counts. A seed can't be
/// changed once blocks are saved.
fn read_kept(d: &Path) -> Result<Kept, String> {
    let mut k: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    match std::fs::read_to_string(d.join(worldcfg::FILE)) {
        Ok(text) => {
            let cfg = WorldConfig::parse(&text)?;
            let seed = worldcfg::seed_of(&cfg.seed);
            if seed.is_some_and(|s| s != k.seed) && d.join("world.potluck").exists() {
                return Err(format!("{}: seed: this world has been played, so its seed can't change (it's {})", worldcfg::FILE, k.seed));
            }
            k.take(&cfg);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("couldn't read {}: {e}", d.join(worldcfg::FILE).display())),
    }
    // a story is played as written, whatever its settings file says
    if k.story {
        k.cheats = false;
        k.mode = Some(true);
    }
    Ok(k)
}

/// Reads a world's `world.toml` again into its settings (after someone
/// edited it), saying what's wrong with it if something is.
pub fn reread(id: &str) -> Result<Kept, String> {
    let d = dir(id).ok_or("no such world")?;
    let mut k = read_kept(&d)?;
    write_meta(&d, &k)?;
    k.id = id.to_string();
    Ok(k)
}

/// Renames a world (what the list shows; its folder stays).
pub fn rename(id: &str, name: &str) -> Result<(), String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
    if name.is_empty() {
        return Err("a world needs a name".into());
    }
    change(id, |k| k.name = name).map(|_| ())
}

/// Sets how dangerous a world is, and says what it is now.
pub fn set_danger(id: &str, danger: crate::script::Danger) -> Result<(), String> {
    change(id, |k| k.danger = danger).map(|_| ())
}

/// Sets a world's rules and how dangerous it is, as commands leave them.
pub fn set_rules(id: &str, rules: crate::script::WorldRules, danger: crate::script::Danger) -> Result<(), String> {
    change(id, |k| (k.rules, k.danger) = (rules, danger)).map(|_| ())
}

/// Turns one of a world's rules round (`world.rule`'s names), and says
/// what they are now.
pub fn flip_rule(id: &str, rule: &str) -> Result<crate::script::WorldRules, String> {
    change(id, |k| k.rules.flip(rule)).map(|k| k.rules)
}

/// Turns one of a world's other settings round, by the name the Change page
/// gives it: "cheats", "creation_developers" or "daylight".
pub fn flip_setting(id: &str, what: &str) -> Result<Kept, String> {
    change(id, |k| match what {
        "cheats" => k.cheats = !k.cheats && !k.story,
        "creation_developers" => k.makers = !k.makers,
        "starting_kit" => k.kit = if k.kit.is_empty() { starter_kit() } else { vec![] },
        "daylight" => k.daylight = !k.daylight,
        _ => {}
    })
}

/// Deletes a world for good.
pub fn forget(id: &str) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    if !d.join("meta.json").exists() {
        return Err("no such world".into());
    }
    std::fs::remove_dir_all(&d).map_err(|e| format!("couldn't delete {}: {e}", d.display()))
}

/// Starts a story over: what was built, what its creations kept and where the
/// player stood are cleared, and the seed, the settings and the creations stay.
pub fn start_over(id: &str) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    let kept: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    if !kept.story {
        return Err("only a story can start over".into());
    }
    for f in ["world.potluck", "store.json", "player.json", "boards.json"] {
        let p = d.join(f);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("couldn't clear {f}: {e}"))?;
        }
    }
    Ok(())
}

/// Saves the world as it is into its folder.
pub fn save(id: &str, voxels: &Voxels, lib: &Library, scripts: &Scripts, me: &Me) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    let mut kept: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    if kept.game {
        // a game starts fresh every time: only its boards stay
        let sh = scripts.shared.lock().unwrap();
        write(&d.join("boards.json"), serde_json::to_string(&sh.boards).unwrap_or_default().as_bytes())?;
        kept.played = now();
        crate::cmdlog::saved(&d);
        return write_meta(&d, &kept);
    }
    write(&d.join("world.potluck"), &crate::made::world_bytes(voxels))?;
    {
        let sh = scripts.shared.lock().unwrap();
        write(&d.join("store.json"), serde_json::to_string(&sh.store).unwrap_or_default().as_bytes())?;
        write(&d.join("boards.json"), serde_json::to_string(&sh.boards).unwrap_or_default().as_bytes())?;
    }
    let ran: Vec<Ran> = lib
        .running
        .iter()
        .filter_map(|id| lib.list.get(id))
        .filter(|c| c.origin != Origin::Base)
        .map(|c| match c.origin {
            Origin::Mine => Ran { id: c.id.clone(), mine: true, payload: None },
            _ => Ran { id: c.id.clone(), mine: false, payload: Some(c.payload()) },
        })
        .collect();
    write(&d.join("creations.json"), serde_json::to_string(&ran).unwrap_or_default().as_bytes())?;
    write(&d.join("player.json"), serde_json::to_string_pretty(&Stood::of(me)).unwrap_or_default().as_bytes())?;
    kept.played = now();
    write(&d.join("meta.json"), serde_json::to_string_pretty(&kept).unwrap_or_default().as_bytes())?;
    crate::cmdlog::saved(&d);
    Ok(())
}

/// Writes a world's settings: meta.json, and `world.toml` beside it when
/// they differ from what it says (so a file someone is editing keeps its
/// own comments until a setting really changes).
fn write_meta(d: &Path, kept: &Kept) -> Result<(), String> {
    write(&d.join("meta.json"), serde_json::to_string_pretty(kept).unwrap_or_default().as_bytes())?;
    let cfg = kept.config();
    let same = std::fs::read_to_string(d.join(worldcfg::FILE)).ok().and_then(|t| WorldConfig::parse(&t).ok()).is_some_and(|c| c == cfg);
    if !same {
        write(&d.join(worldcfg::FILE), cfg.render().as_bytes())?;
    }
    Ok(())
}

/// Changes a kept world's settings, as its folder has them now.
fn change(id: &str, f: impl FnOnce(&mut Kept)) -> Result<Kept, String> {
    let d = dir(id).ok_or("no such world")?;
    let mut k = read_kept(&d)?;
    f(&mut k);
    write_meta(&d, &k)?;
    k.id = id.to_string();
    Ok(k)
}

/// The next mode round for a world: each player's own, survival, creative.
pub fn next_mode(mode: Option<bool>) -> Option<bool> {
    match mode {
        None => Some(true),
        Some(true) => Some(false),
        Some(false) => None,
    }
}

/// What a mode is called.
pub fn mode_label(mode: Option<bool>) -> &'static str {
    match mode {
        None => "Each player's own",
        Some(true) => "Survival",
        Some(false) => "Creative",
    }
}

/// The mode a world is mostly played in, in a word.
pub fn mode_word(k: &Kept) -> &'static str {
    match k.mode.or(k.start_mode) {
        Some(true) => "survival",
        Some(false) => "creative",
        None => "your own mode",
    }
}

/// Sets the mode a world keeps everyone in.
pub fn set_mode(id: &str, mode: Option<bool>) -> Result<(), String> {
    change(id, |k| k.mode = mode).map(|_| ())
}

/// Notes the market code a world is shared as.
pub fn set_shared(id: &str, code: &str) -> Result<(), String> {
    change(id, |k| k.shared = Some(code.to_string())).map(|_| ())
}

fn listing(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A kept world as a creation to share on the market (kind "world", or
/// "game" for one that starts fresh every time): its blocks packed small,
/// what its creations keep, its rules, where players start and the market
/// codes of the creations it runs, which have to be shared first.
pub fn package(id: &str, lib: &Library, game: bool, by: &str) -> Result<Payload, String> {
    package_kind(id, lib, if game { "game" } else { "world" }, by)
}

/// A world's seed and where it starts, as a story: no blocks and no store,
/// so whoever loads it begins fresh, in survival and with no cheats.
pub fn package_story(id: &str, lib: &Library, by: &str) -> Result<Payload, String> {
    package_kind(id, lib, "story", by)
}

fn package_kind(id: &str, lib: &Library, kind: &str, by: &str) -> Result<Payload, String> {
    let game = kind == "game";
    let story = kind == "story";
    let d = dir(id).ok_or("no such world")?;
    let kept = read_kept(&d)?;
    let ran: Vec<Ran> = read_json(&d.join("creations.json")).unwrap_or_default();
    let mut wants = vec![];
    let mut missing = vec![];
    for r in &ran {
        let name = match (&r.payload, lib.list.get(&r.id)) {
            (Some(p), _) => p.manifest.name.clone(),
            (None, Some(c)) => c.manifest.name.clone(),
            _ => r.id.clone(),
        };
        let mark = lib.marks.get(&r.id).filter(|m| m.version > 0);
        let code = mark.map(|m| m.code.clone()).or_else(|| r.payload.as_ref().and_then(|p| p.code.clone()));
        match code {
            Some(code) => wants.push(Want { code, version: mark.map(|m| m.version), name }),
            None => missing.push(name),
        }
    }
    // a world from the market that hasn't fetched everything yet still names it
    for w in &kept.wants {
        if !wants.iter().any(|x| x.code == w.code) {
            wants.push(w.clone());
        }
    }
    if !missing.is_empty() {
        let them = if missing.len() == 1 { "it" } else { "them" };
        return Err(format!("Share {} on the market first, so the world can bring {them} along", listing(&missing)));
    }
    let stood: Option<Stood> = read_json(&d.join("player.json"));
    let plan = Plan {
        seed: kept.seed,
        danger: kept.danger,
        mode: match kept.mode {
            None => String::new(),
            Some(true) => "survival".into(),
            Some(false) => "creative".into(),
        },
        game,
        start: stood.map(|s| s.pos),
        generator: if story { crate::world::GEN } else { 0 },
        rules: kept.rules,
        creations: wants,
        cheats: Some(kept.cheats && !story).filter(|c| !c),
        daylight: Some(kept.daylight).filter(|d| !d),
        time_start: kept.time_start.clone(),
        start_biome: kept.start_biome.clone(),
        ..Default::default()
    };
    // what it has of its own goes where a creation's does, so the market
    // reads it the same way; a story has no cheats, and so none
    let functions = if story { Default::default() } else { crate::commands::own::files_in(&d)? };
    if !story {
        crate::commands::own::check(&kept.functions, &kept.commands, worldcfg::FILE, |f| functions.contains_key(f))?;
    }
    let manifest = crate::creations::Manifest {
        functions: if story { Default::default() } else { kept.functions.clone() },
        commands: if story { Default::default() } else { kept.commands.clone() },
        name: kept.name.clone(),
        by: by.to_string(),
        kind: kind.into(),
        about: String::new(),
        main: "world.toml".into(),
        ..Default::default()
    };
    let mut files = functions;
    files.insert("potluck.toml".to_string(), toml::to_string(&manifest).map_err(|e| e.to_string())?);
    files.insert("world.toml".to_string(), toml::to_string(&plan).map_err(|e| e.to_string())?);
    if let (false, Ok(store)) = (story, std::fs::read_to_string(d.join("store.json"))) {
        if !matches!(store.trim(), "" | "{}") {
            // the players' own scores, tags and teams stay here
            let mut all: serde_json::Value = serde_json::from_str(&store).map_err(|e| e.to_string())?;
            // marks that can't be cleaned are left out, never shared as they are
            match all.get("marks").cloned().map(serde_json::from_value::<crate::commands::marks::Marks>) {
                Some(Ok(mut m)) => {
                    m.without_players();
                    all["marks"] = serde_json::to_value(m).map_err(|e| e.to_string())?;
                }
                Some(Err(_)) => {
                    if let Some(o) = all.as_object_mut() {
                        o.remove("marks");
                    }
                }
                None => {}
            }
            // and so does what waits to run, which goes by who asked
            if let Some(o) = all.as_object_mut() {
                o.remove("timers");
                o.remove("timer_by");
            }
            files.insert("store.json".to_string(), all.to_string());
        }
    }
    if let (false, Ok(bytes)) = (story, std::fs::read(d.join("world.potluck"))) {
        for (i, piece) in pack(&bytes).iter().enumerate() {
            files.insert(format!("world/{i}.txt"), piece.clone());
        }
    }
    let payload = Payload { format: 1, id: format!("world:{id}"), manifest, files, knobs: Default::default(), code: kept.shared.clone(), all_ages: false };
    let size: usize = payload.files.iter().map(|(k, v)| k.len() + v.len()).sum();
    if size > crate::creations::MAX_WORLD_SIZE {
        return Err(format!("It's {} KB packed, and a shared world can be {} KB. Clear some of what's built far out first", size / 1024, crate::creations::MAX_WORLD_SIZE / 1024));
    }
    Ok(payload)
}

/// A world's blocks as text: gzipped, in base64, in pieces of `CHUNK`.
fn pack(bytes: &[u8]) -> Vec<String> {
    use base64::Engine;
    use std::io::Write;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    let _ = gz.write_all(bytes);
    let text = base64::engine::general_purpose::STANDARD.encode(gz.finish().unwrap_or_default());
    text.as_bytes().chunks(CHUNK).map(|c| String::from_utf8_lossy(c).to_string()).collect()
}

/// What `pack` made, back as the world's bytes (at most 64 MB of them).
fn unpack_blocks(files: &std::collections::BTreeMap<String, String>) -> Result<Option<Vec<u8>>, String> {
    use base64::Engine;
    use std::io::Read;
    let mut text = String::new();
    for i in 0.. {
        match files.get(&format!("world/{i}.txt")) {
            Some(t) => text.push_str(t.trim()),
            None if i == 0 => return Ok(None),
            None => break,
        }
    }
    let gz = base64::engine::general_purpose::STANDARD.decode(text).map_err(|_| "its blocks are damaged")?;
    let mut out = vec![];
    flate2::read::GzDecoder::new(&gz[..]).take(64 << 20).read_to_end(&mut out).map_err(|_| "its blocks are damaged")?;
    Ok(Some(out))
}

/// A world or game from the market, kept as a new world: its blocks, what
/// its creations keep, where players start and what it wants fetched.
pub fn unpack(p: &Payload, code: &str) -> Result<Kept, String> {
    let plan: Plan = p.files.get("world.toml").and_then(|t| toml::from_str(t).ok()).ok_or("that world has no world.toml")?;
    let blocks = unpack_blocks(&p.files)?;
    if let Some(b) = &blocks {
        crate::made::read_world(b).ok_or("its blocks are damaged")?;
    }
    let story = p.manifest.kind == "story";
    if story && plan.generator > crate::world::GEN {
        return Err("This story needs a newer Potluck".into());
    }
    // someone else's words: only what the settings file would accept
    crate::commands::own::check(&p.manifest.functions, &p.manifest.commands, "potluck.toml", |f| p.files.contains_key(f))?;
    let mut kept = make(Some(plan.seed))?;
    let d = dir(&kept.id).ok_or("no such world")?;
    let name: String = p.manifest.name.trim().chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
    let have = list();
    // a second copy of the same world gets a number
    kept.name = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") }).find(|n| !have.iter().any(|k| k.name == *n)).unwrap_or(name);
    kept.danger = plan.danger;
    kept.rules = plan.rules;
    kept.cheats = plan.cheats.unwrap_or(true);
    if story {
        // a story is played as written: survival, no cheats, whoever hosts it
        kept.story = true;
        kept.cheats = false;
        kept.mode = Some(true);
    }
    kept.daylight = plan.daylight.unwrap_or(true);
    // only what the settings file would accept: a shared world is someone else's words
    if worldcfg::clock_of(&plan.time_start).is_some() {
        kept.time_start = plan.time_start.clone();
    }
    if worldcfg::biome_of(&plan.start_biome).is_ok() && plan.start_biome != "green" {
        kept.start_biome = plan.start_biome.clone();
    }
    kept.mode = if story { Some(true) } else { match plan.mode.as_str() {
        "survival" => Some(true),
        "creative" => Some(false),
        _ => None,
    } };
    kept.game = plan.game || p.manifest.kind == "game";
    kept.from = Some(code.to_string());
    kept.wants = plan.creations.into_iter().take(64).collect();
    if !story {
        kept.functions = p.manifest.functions.clone();
        kept.commands = p.manifest.commands.clone();
        for (name, text) in p.files.iter().filter(|(n, _)| crate::commands::own::is_file(n)) {
            let _ = std::fs::create_dir_all(d.join(potluck_commands::functions::FOLDER));
            write(&d.join(name), text.as_bytes())?;
        }
    }
    if let Some(b) = blocks {
        write(&d.join("world.potluck"), &b)?;
    }
    if let Some(store) = p.files.get("store.json").filter(|s| serde_json::from_str::<serde_json::Value>(s).is_ok()) {
        write(&d.join("store.json"), store.as_bytes())?;
    }
    if let Some(at) = plan.start.filter(|a| a.iter().all(|v| v.is_finite())) {
        let stood = Stood { pos: at, health: crate::player::MAX_HEALTH, pockets: vec![], counts: vec![], ..Default::default() };
        write(&d.join("player.json"), serde_json::to_string_pretty(&stood).unwrap_or_default().as_bytes())?;
    }
    write_meta(&d, &kept)?;
    Ok(kept)
}

/// The creations a world from the market still has to fetch.
pub fn pending(id: &str) -> Vec<Want> {
    let Some(d) = dir(id) else { return vec![] };
    let Some(kept) = read_json::<Kept>(&d.join("meta.json")) else { return vec![] };
    let ran: Vec<Ran> = read_json(&d.join("creations.json")).unwrap_or_default();
    let have: Vec<String> = ran.iter().filter_map(|r| r.payload.as_ref()?.code.clone()).map(|c| crate::share::clean_code(&c)).collect();
    kept.wants.into_iter().filter(|w| !have.contains(&crate::share::clean_code(&w.code))).collect()
}

/// A creation a world from the market wanted, fetched: it runs whenever
/// the world is played.
pub fn fetched(id: &str, p: &Payload) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    let mut ran: Vec<Ran> = read_json(&d.join("creations.json")).unwrap_or_default();
    ran.retain(|r| r.payload.as_ref().and_then(|x| x.code.as_ref()) != p.code.as_ref());
    ran.push(Ran { id: p.id.clone(), mine: false, payload: Some(p.clone()) });
    write(&d.join("creations.json"), serde_json::to_string(&ran).unwrap_or_default().as_bytes())
}

/// Reads a kept world's folder.
pub fn load(id: &str) -> Result<Loaded, String> {
    let d = dir(id).ok_or("no such world")?;
    let mut kept = read_kept(&d)?;
    kept.id = id.to_string();
    // what world.toml said is the world's settings from now on
    if read_json::<Kept>(&d.join("meta.json")).is_some_and(|raw| Kept { id: id.to_string(), ..raw } != kept) {
        write_meta(&d, &kept)?;
    }
    let voxels = match std::fs::read(d.join("world.potluck")) {
        Ok(bytes) => Some(crate::made::read_world(&bytes).ok_or_else(|| format!("{} is damaged", kept.name))?),
        Err(_) => None,
    };
    Ok(Loaded {
        voxels,
        store: Store::load(&d.join("store.json")),
        boards: Boards::load(&d.join("boards.json")),
        ran: read_json(&d.join("creations.json")).unwrap_or_default(),
        stood: read_json(&d.join("player.json")),
        kept,
    })
}

/// How long ago, in words.
pub fn ago(then: u64) -> String {
    let s = now().saturating_sub(then);
    match s {
        0..=89 => "just now".into(),
        90..=3599 => format!("{} minutes ago", (s + 30) / 60),
        3600..=7199 => "an hour ago".into(),
        7200..=86_399 => format!("{} hours ago", s / 3600),
        86_400..=172_799 => "yesterday".into(),
        _ => format!("{} days ago", s / 86_400),
    }
}

/// Whether this game is playing someone else's world.
fn guest(net: &Net) -> bool {
    matches!(net.role, Role::Client(_))
}

/// Plays a kept world: its island, what creations kept, its creations and
/// the player as they were (or, a new world, where its settings start them).
#[allow(clippy::too_many_arguments)]
fn enter(loaded: Loaded, lib: &mut Library, scripts: &mut Scripts, herd: &mut Herd, net: &mut Net, toasts: &mut Toasts, me: &mut Me, voxels: &mut Voxels, clock: &mut crate::render::Clock, settings: &mut Settings) {
    let kept = &loaded.kept;
    let fresh = loaded.stood.is_none();
    *voxels = loaded.voxels.unwrap_or_else(|| crate::world::generate(kept.seed));
    herd.bodies.clear();
    {
        let mut sh = scripts.shared.lock().unwrap();
        sh.store = loaded.store;
        sh.boards = loaded.boards;
        sh.danger = kept.danger;
        sh.rules = kept.rules;
        sh.kit = kept.kit.clone();
    }
    net.world_mode = kept.mode;
    net.own_arena = (None, false);
    net.own_confine = None;
    net.cheats = kept.cheats;
    net.makers = kept.makers;
    // the day: going by, or held where the world says
    clock.running = kept.daylight;
    if let Some(t) = worldcfg::clock_of(&kept.time_start).filter(|_| fresh || !kept.daylight) {
        clock.time = t;
        scripts.set_day(t);
    }
    // a new player begins in the mode the world says, and may change it unless it keeps them there
    if let Some(survival) = kept.start_mode.filter(|_| fresh) {
        settings.survival = survival;
        settings.spectator = false;
    }
    crate::game::start_world_without(lib, scripts, herd, net, toasts, &kept.disable, &kept.enable);
    if kept.story {
        scripts.set_own(Default::default());
    } else {
        let own = crate::commands::own::Own { functions: kept.functions.clone(), commands: kept.commands.clone(), files: Default::default(), shared: kept.from.is_some() };
        if let Some(f) = crate::commands::own::missing(&own, dir(&kept.id).as_deref()) {
            toasts.push(format!("{} names {f}, which isn't in the world's folder.", worldcfg::FILE));
        }
        scripts.set_own(own);
    }
    for r in loaded.ran {
        if r.mine {
            if !kept.disable.contains(&r.id) && lib.list.get(&r.id).is_some_and(|c| c.origin == Origin::Mine) {
                crate::game::bring(&r.id, lib, scripts, herd, net, toasts);
            }
        } else if let Some(p) = r.payload {
            if kept.disable.contains(&p.id) {
                continue;
            }
            let by = p.manifest.by.clone();
            if let Ok(c) = Creation::from_payload(p, Origin::Friend(by)) {
                let id = lib.add(c);
                crate::game::bring(&id, lib, scripts, herd, net, toasts);
            }
        }
    }
    // the player's own creations the settings start with
    for id in &kept.enable {
        if !lib.running.contains(id) && !kept.disable.contains(id) && lib.list.get(id).is_some_and(|c| c.origin != Origin::Base) {
            crate::game::bring(id, lib, scripts, herd, net, toasts);
        }
    }
    me.bed = None;
    me.wake = None;
    // the title island's creations run too, so what they showed or asked
    // there (the gardeners' welcome) doesn't come along
    me.pieces.clear();
    me.panel = None;
    // where it starts players, when it's not the hill
    me.spawn = worldcfg::biome_of(&kept.start_biome).ok().flatten().and_then(|b| worldcfg::find_start(kept.seed, b));
    // a story brings its player back beside Ellin, never to wherever the night is
    if kept.story {
        me.spawn = Some(STORY_SPAWN);
    }
    match &loaded.stood {
        Some(s) => s.put(me, voxels),
        None => {
            // a new world starts with the starting kit, never the last world's pockets
            me.respawn(voxels, None);
            me.pockets = Slots::starting(crate::blocks::STARTER_HOTBAR);
            me.slot = 0;
            me.cursor = None;
            me.fetching = None;
        }
    }
}

/// The worlds screens' acts, before `game::do_acts`; saving before leaving
/// or quitting, which `do_acts` then does.
#[allow(clippy::too_many_arguments)]
pub fn acts(
    mut acts: ResMut<Acts>,
    mut focus: ResMut<Focus>,
    mut lib: ResMut<Library>,
    mut scripts: ResMut<Scripts>,
    mut herd: ResMut<Herd>,
    mut net: ResMut<Net>,
    mut toasts: ResMut<Toasts>,
    mut settings: ResMut<Settings>,
    mut me: ResMut<Me>,
    mut voxels: ResMut<Voxels>,
    mut info: ResMut<WorldInfo>,
    mut current: ResMut<Current>,
    shares: Res<crate::share::ShareJobs>,
    mut clock: ResMut<crate::render::Clock>,
) {
    let mut rest = vec![];
    // a new world is played in this same frame: its act goes to the front
    let mut queue: std::collections::VecDeque<Act> = std::mem::take(&mut acts.0).into();
    while let Some(act) = queue.pop_front() {
        match act {
            Act::OpenWorlds(host) => {
                focus.worlds = list();
                focus.status.clear();
                focus.go(Screen::Worlds(host));
            }
            Act::Discover(make) => {
                // creations made by a tool since the game started
                lib.rescan_mine();
                remember_games(&mut lib);
                focus.games_worlds = list_games();
                focus.games_wanted = None;
                focus.discover.open();
                focus.status.clear();
                focus.go(Screen::Discover(make));
                // until the player says their age, only all-ages games are asked for
                let who = crate::share::Who { young: settings.young || !settings.age_asked, ..crate::share::Who::of(&settings) };
                shares.games(&who);
                if settings.servers {
                    shares.servers(&who);
                }
                if settings.age_asked {
                    if settings.join_worlds {
                        shares.worlds(&who);
                    }
                    if focus.friends_made.is_none() {
                        shares.friends_made(&who, 0);
                    }
                }
            }
            Act::DiscoverBy(theme, key) => {
                if !matches!(focus.screen, Screen::Discover(_)) {
                    // from the title: Play opens at it
                    focus.discover.pages[0] = 0;
                    queue.push_front(Act::DiscoverBy(theme, key));
                    queue.push_front(Act::Discover(false));
                    continue;
                }
                let make = focus.screen == Screen::Discover(true);
                let page = focus.discover.pages[make as usize];
                let d = &mut focus.discover;
                (*if theme { &mut d.theme } else { &mut d.genre }) = key;
                d.further = 0;
                // from the front page, to where what's of that kind is
                if page == 0 {
                    d.pages[make as usize] = if make || theme { crate::discover::search(make) } else { 1 };
                }
                focus.sel = if page == 0 { 1 } else { focus.sel.min(3) };
            }
            Act::DiscoverPlayers => {
                let d = &mut focus.discover;
                d.players = match d.players {
                    0 => 1,
                    1 => 2,
                    2 => 4,
                    4 => 8,
                    8 => 16,
                    _ => 0,
                };
                d.further = 0;
            }
            Act::DiscoverMore => focus.discover.further += 1,
            Act::DiscoverFriends => {
                focus.discover.friends = match focus.discover.friends {
                    Some(_) => None,
                    None => Some(focus.live.games_friends_are_in().join(",")),
                };
                focus.discover.further = 0;
            }
            Act::DiscoverMaker(make, handle) => {
                let typed = format!("@{handle}");
                focus.fields.insert("discover".into(), typed.clone());
                let d = &mut focus.discover;
                (d.genre, d.theme, d.players, d.friends, d.further) = (String::new(), String::new(), 0, None, 0);
                d.typed = typed;
                d.pages[make as usize] = crate::discover::search(make);
                focus.go(Screen::Discover(make));
            }
            Act::DiscoverSearch(make) => {
                focus.discover.pages[make as usize] = crate::discover::search(make);
                focus.sel = 0;
                // onto the field itself
                focus.to_field = true;
            }
            Act::Continue => {
                if let Some(r) = focus.discover.recent.first().cloned() {
                    queue.push_front(r.act());
                }
            }
            Act::Story => match official_story() {
                Ok(id) => queue.push_front(Act::PlayWorld(id, false)),
                Err(e) => focus.status = e,
            },
            Act::OpenThisWorld => {
                focus.this_world = current.id.clone();
                focus.worlds = list();
                focus.status.clear();
                focus.go(Screen::ThisWorld);
            }
            Act::GamePage(key) => {
                focus.status.clear();
                focus.fields.remove("says");
                focus.discover.part = 0;
                focus.go(Screen::GamePage(key));
            }
            Act::HostGame(id) => match game_world(&id, &lib) {
                Ok(world) => {
                    queue.push_front(Act::PlayWorld(world, false));
                    // then the page that shares it with a code
                    queue.push_back(Act::OpenShareWorld);
                }
                Err(e) => focus.status = e,
            },
            Act::SoloGame(id) => match game_world(&id, &lib) {
                Ok(world) => queue.push_front(Act::PlayWorld(world, false)),
                Err(e) => {
                    toasts.push(e.clone());
                    focus.status = e;
                }
            },
            Act::QuickWorld(host, survival) => {
                // the first world: one choice, then straight in
                let mut cfg = WorldConfig { name: next_name(), ..Default::default() };
                cfg.game.mode = (if survival { "survival" } else { "creative" }).into();
                match create(&cfg) {
                    Ok(k) => queue.push_front(Act::PlayWorld(k.id, host)),
                    Err(e) => focus.status = e,
                }
            }
            Act::NewWorld(host) => {
                focus.new_world = WorldConfig { name: next_name(), ..Default::default() };
                // new worlds start in survival, which a player can change here
                focus.new_world.game.mode = "survival".into();
                focus.draft_id = None;
                focus.new_page = 0;
                focus.fields.remove("nw_name");
                focus.fields.remove("nw_seed");
                focus.status.clear();
                focus.go(Screen::NewWorld(host));
            }
            Act::NewOpt(key, way) => {
                pull_draft(&mut focus);
                set_option(&mut focus.new_world, &key, way);
                focus.status.clear();
                // a settings file that's been written follows the screen
                if let Some(id) = focus.draft_id.clone() {
                    if let Err(e) = update_draft(&id, &focus.new_world) {
                        focus.status = e;
                    }
                }
            }
            Act::NewWorldFile => {
                pull_draft(&mut focus);
                let made = match focus.draft_id.clone() {
                    Some(id) => update_draft(&id, &focus.new_world).map(|_| id),
                    None => check_draft(&focus.new_world, &lib).and_then(|_| create(&focus.new_world)).map(|k| {
                        focus.new_world.seed = k.seed.to_string();
                        k.id
                    }),
                };
                match made {
                    Ok(id) => {
                        focus.draft_id = Some(id.clone());
                        if let Some(path) = config_path(&id) {
                            crate::creations::open_folder(&path);
                            focus.status = format!("Written to {}. Edit it, save it, then press Read it again.", path.display());
                        }
                    }
                    Err(e) => focus.status = e,
                }
            }
            Act::NewWorldReload => {
                if let Some(id) = focus.draft_id.clone() {
                    match reread(&id).and_then(|k| check_draft(&k.config(), &lib).map(|_| k)) {
                        Ok(k) => {
                            focus.new_world = k.config();
                            focus.fields.remove("nw_name");
                            focus.fields.remove("nw_seed");
                            focus.status = "Read it again.".into();
                        }
                        Err(e) => focus.status = e,
                    }
                }
            }
            Act::MakeWorld(host) => {
                pull_draft(&mut focus);
                let made = match focus.draft_id.clone() {
                    // a settings file that was written is what the world is made from
                    Some(id) => reread(&id).and_then(|k| check_draft(&k.config(), &lib).map(|_| k)),
                    None => check_draft(&focus.new_world, &lib).and_then(|_| create(&focus.new_world)),
                };
                match made {
                    Ok(k) => {
                        focus.draft_id = None;
                        queue.push_front(Act::PlayWorld(k.id, host));
                    }
                    Err(e) => focus.status = e,
                }
            }
            Act::NewWorldCancel(host) => {
                if let Some(id) = focus.draft_id.take() {
                    let _ = forget(&id);
                }
                focus.worlds = list();
                focus.status.clear();
                focus.go(Screen::Worlds(host));
            }
            Act::WorldSetting(id, what) => match flip_setting(&id, &what) {
                Ok(k) => {
                    // the open world changes straight away
                    if current.id.as_deref() == Some(id.as_str()) {
                        net.cheats = k.cheats;
                        net.makers = k.makers;
                        clock.running = k.daylight;
                    }
                    focus.worlds = list();
                }
                Err(e) => focus.status = e,
            },
            Act::EditWorldFile(id) => match reread(&id) {
                Ok(_) => {
                    if let Some(path) = config_path(&id) {
                        crate::creations::open_folder(&path);
                        focus.status = format!("Opened {}. Save it, then Read it again, or just play.", path.display());
                    }
                }
                Err(e) => focus.status = e,
            },
            Act::ReloadWorldFile(id) => match reread(&id) {
                Ok(_) => {
                    focus.worlds = list();
                    focus.status = if current.id.as_deref() == Some(id.as_str()) { "Read it. The world takes it the next time it's played.".into() } else { "Read it again.".into() };
                }
                Err(e) => focus.status = e,
            },
            Act::PlayWorld(id, host) => match load(&id) {
                Ok(loaded) => {
                    let name = loaded.kept.name.clone();
                    let loaded_game = loaded.kept.minigame.clone();
                    // a world or game from the market: count a play, and fetch
                    // what's still missing (it comes in as it arrives)
                    if let Some(from) = loaded.kept.from.clone() {
                        let mut codes = vec![from];
                        codes.extend(loaded.kept.wants.iter().map(|w| w.code.clone()));
                        shares.played(&crate::share::Who::of(&settings), codes);
                    }
                    if current.fetch(&id, &shares, &settings) > 0 {
                        toasts.push("Fetching this world's creations from the market");
                    }
                    enter(loaded, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts, &mut me, &mut voxels, &mut clock, &mut settings);
                    current.id = Some(id.clone());
                    current.since = 0.0;
                    // for Continue: a mini game by its creation, a world by itself
                    let game = loaded_game.and_then(|key| lib.list.values().find(|c| crate::games::world_key(c) == key));
                    focus.discover.played(match game {
                        Some(c) => crate::discover::Recent { what: "game".into(), id: c.id.clone(), name: c.manifest.name.clone(), key: c.code.clone().unwrap_or_else(|| format!("base:{}", c.id)), ..Default::default() },
                        None => crate::discover::Recent { what: "world".into(), id: id.clone(), name: name.clone(), ..Default::default() },
                    });
                    // played now, so it's first in the list
                    let _ = save(&id, &voxels, &lib, &scripts, &me);
                    if host {
                        match net.host(&settings.name) {
                            Ok(addr) => toasts.push(format!("{name} is open. Friends on this network can join; or give them {addr}")),
                            Err(e) => toasts.push(format!("Couldn't open {name} to friends: {e}")),
                        }
                    }
                    info.in_world = true;
                    focus.go(Screen::Playing);
                }
                Err(e) => focus.status = format!("Couldn't open that world: {e}"),
            },
            Act::OpenForget(id) => {
                focus.status.clear();
                focus.fields.remove("world_name");
                focus.go(Screen::Forget(id));
            }
            Act::ForgetWorld(id) => {
                if current.id.as_deref() == Some(id.as_str()) {
                    focus.status = "That world is open. Leave it first.".into();
                } else {
                    match forget(&id) {
                        Ok(()) => toasts.push("Deleted the world"),
                        Err(e) => toasts.push(format!("Couldn't delete the world: {e}")),
                    }
                    focus.worlds = list();
                    focus.go(Screen::Worlds(false));
                }
            }
            Act::StartOver(id) => {
                if current.id.as_deref() == Some(id.as_str()) {
                    focus.status = "That story is open. Leave it first.".into();
                } else {
                    match start_over(&id) {
                        Ok(()) => toasts.push("Started the story over"),
                        Err(e) => toasts.push(format!("Couldn't start it over: {e}")),
                    }
                    focus.worlds = list();
                    focus.go(Screen::Worlds(false));
                }
            }
            Act::WorldDanger(id) => {
                let next = focus.worlds.iter().find(|k| k.id == id).map(|k| k.danger.next()).unwrap_or_default();
                match set_danger(&id, next) {
                    Ok(()) => {
                        // the open world changes straight away
                        if current.id.as_deref() == Some(id.as_str()) {
                            scripts.set_danger(next);
                        }
                        focus.worlds = list();
                    }
                    Err(e) => focus.status = e,
                }
            }
            Act::WorldRule(id, rule) => match flip_rule(&id, &rule) {
                Ok(rules) => {
                    // the open world changes straight away
                    if current.id.as_deref() == Some(id.as_str()) {
                        scripts.set_rules(rules);
                    }
                    focus.worlds = list();
                }
                Err(e) => focus.status = e,
            },
            Act::WorldMode(id) => {
                let next = next_mode(focus.worlds.iter().find(|k| k.id == id).and_then(|k| k.mode));
                match set_mode(&id, next) {
                    Ok(()) => {
                        if current.id.as_deref() == Some(id.as_str()) {
                            net.world_mode = next;
                        }
                        focus.worlds = list();
                    }
                    Err(e) => focus.status = e,
                }
            }
            Act::OpenPublish(id) => {
                focus.status.clear();
                focus.worlds = list();
                focus.go(Screen::PublishWorld(id));
            }
            Act::WorldEveryone => {
                let on = focus.fields.get("world_everyone").is_some_and(|v| v == "1");
                focus.fields.insert("world_everyone".into(), if on { "0" } else { "1" }.into());
            }
            Act::PublishStory(id) => {
                if !settings.sharing {
                    focus.status = "A parent turned sharing off.".into();
                    continue;
                }
                let everyone = !settings.young && focus.fields.get("world_everyone").is_none_or(|v| v == "1");
                match package_story(&id, &lib, &settings.name) {
                    Ok(p) => {
                        focus.status = "Sharing...".into();
                        let code = p.code.clone();
                        shares.share(&crate::share::Who::of(&settings), p, everyone, code, None);
                    }
                    Err(e) => focus.status = e,
                }
            }
            Act::PublishWorld(id, game) => {
                if !settings.sharing {
                    focus.status = "A parent turned sharing off.".into();
                    continue;
                }
                // what's built so far goes along
                if current.id.as_deref() == Some(id.as_str()) && info.in_world && !guest(&net) {
                    if let Err(e) = save(&id, &voxels, &lib, &scripts, &me) {
                        warn!("{e}");
                    }
                }
                let everyone = !settings.young && focus.fields.get("world_everyone").is_none_or(|v| v == "1");
                match package(&id, &lib, game, &settings.name) {
                    Ok(p) => {
                        focus.status = "Sharing...".into();
                        let code = p.code.clone();
                        shares.share(&crate::share::Who::of(&settings), p, everyone, code, None);
                    }
                    Err(e) => focus.status = e,
                }
            }
            Act::RenameWorld(id) => {
                let name = focus.fields.get("world_name").cloned().unwrap_or_default();
                match rename(&id, &name) {
                    Ok(()) => {
                        focus.worlds = list();
                        focus.go(Screen::Worlds(false));
                    }
                    Err(e) => focus.status = e,
                }
            }
            Act::Leave | Act::Quit => {
                net.world_mode = None;
                net.own_arena = (None, false);
                net.own_confine = None;
                net.cheats = true;
                net.makers = true;
                clock.running = true;
                me.spawn = None;
                if let Some(id) = current.id.take() {
                    if info.in_world && !guest(&net) {
                        if let Err(e) = save(&id, &voxels, &lib, &scripts, &me) {
                            warn!("{e}");
                        }
                    }
                }
                rest.push(act);
            }
            other => rest.push(other),
        }
    }
    acts.0 = rest;
}

/// Takes what was typed on the new-world screen into the settings.
fn pull_draft(focus: &mut Focus) {
    if let Some(n) = focus.fields.get("nw_name") {
        focus.new_world.name = n.clone();
    }
    if let Some(n) = focus.fields.get("nw_seed") {
        focus.new_world.seed = n.clone();
    }
}

/// The word after (or before) this one in a list, round.
fn round<'a>(list: &[&'a str], now: &str, way: i8) -> &'a str {
    let at = list.iter().position(|w| *w == now).unwrap_or(0) as i32;
    list[(at + way.signum() as i32).rem_euclid(list.len() as i32) as usize]
}

/// Turns one setting of the world being made, by its key on the screen.
fn set_option(d: &mut WorldConfig, key: &str, way: i8) {
    match key {
        "mode" => {
            d.game.mode = round(worldcfg::MODES, &d.game.mode, way).into();
            if d.game.mode == "player" {
                d.game.locked = false;
            }
        }
        "locked" => {
            d.game.locked = !d.game.locked;
            // keeping everyone in a mode needs one
            if d.game.locked && d.game.mode == "player" {
                d.game.mode = "survival".into();
            }
        }
        "difficulty" => {
            let names: Vec<&str> = crate::script::Danger::ALL.iter().map(|d| d.as_str()).collect();
            d.game.difficulty = round(&names, &d.game.difficulty, way).into();
        }
        "cheats" => d.game.cheats = !d.game.cheats,
        "starting_kit" => d.game.starting_kit = if d.game.starting_kit.is_empty() { starter_kit() } else { vec![] },
        "keep_inventory" => d.game.keep_inventory = !d.game.keep_inventory,
        "fire_spreads" => d.rules.fire_spreads = !d.rules.fire_spreads,
        "mob_griefing" => d.rules.mob_griefing = !d.rules.mob_griefing,
        "pvp" => d.rules.pvp = !d.rules.pvp,
        "guests_bring" => d.rules.guests_bring = !d.rules.guests_bring,
        "cycle" => d.time.cycle = !d.time.cycle,
        "time" => {
            let times: Vec<&str> = worldcfg::TIMES.iter().map(|t| t.0).collect();
            d.time.start = round(&times, &d.time.start, way).into();
        }
        "biome" => {
            let places: Vec<&str> = worldcfg::BIOMES.iter().map(|b| b.0).collect();
            d.start.biome = round(&places, &d.start.biome, way).into();
        }
        k => {
            if let Some(id) = k.strip_prefix("creation:") {
                if let Some(at) = d.creations.enable.iter().position(|c| c == id) {
                    d.creations.enable.remove(at);
                } else {
                    d.creations.enable.push(id.to_string());
                    d.creations.disable.retain(|c| c != id);
                }
            }
        }
    }
}

/// The settings of a private world for a mini game: no land under it, only
/// that game running, everyone in survival, and always day.
pub fn game_config(id: &str, lib: &Library) -> Result<WorldConfig, String> {
    let c = lib.list.get(id).filter(|c| lib.is_minigame(id)).ok_or_else(|| format!("\"{id}\" isn't a mini game"))?;
    let mut cfg = WorldConfig { name: c.manifest.name.clone(), seed: "void".into(), ..Default::default() };
    cfg.game.mode = "survival".into();
    cfg.game.locked = true;
    cfg.game.cheats = false;
    cfg.time.cycle = false;
    cfg.time.start = "noon".into();
    cfg.creations.enable = vec![id.to_string()];
    // nothing else of the base game runs in a round
    cfg.creations.disable = lib.list.values().filter(|b| b.origin == Origin::Base && b.id != id && !crate::creations::ENGINE_BASE.contains(&b.id.as_str())).map(|b| b.id.clone()).collect();
    Ok(cfg)
}

/// The saved world a mini game is played in: one for each game, made the
/// first time and used again, starting fresh every time.
pub fn game_world(id: &str, lib: &Library) -> Result<String, String> {
    let cfg = game_config(id, lib)?;
    check_draft(&cfg, lib)?;
    let c = &lib.list[id];
    let key = crate::games::world_key(c);
    let world = match list_games().into_iter().find(|k| k.minigame.as_deref() == Some(key.as_str())) {
        Some(k) => {
            update_draft(&k.id, &cfg)?;
            k.id
        }
        None => {
            let k = create(&cfg)?;
            change(&k.id, |k| {
                k.game = true;
                k.minigame = Some(key);
            })?;
            k.id
        }
    };
    // one from the market is kept with its world, to be here next time
    if !matches!(c.origin, Origin::Base | Origin::Mine) {
        fetched(&world, &c.payload())?;
    }
    Ok(world)
}

/// Puts the market's games that were played before back in the library.
pub fn remember_games(lib: &mut Library) {
    for k in list_games() {
        let Some(key) = k.minigame else { continue };
        if lib.list.values().any(|c| c.id == key || c.code.as_deref() == Some(key.as_str())) {
            continue;
        }
        let Some(d) = dir(&k.id) else { continue };
        let ran: Vec<Ran> = read_json(&d.join("creations.json")).unwrap_or_default();
        for p in ran.into_iter().filter_map(|r| r.payload).filter(|p| p.code.as_deref() == Some(key.as_str())) {
            if let Ok(c) = Creation::from_payload(p, Origin::Code(key.clone())) {
                lib.add(c);
            }
        }
    }
}

/// Checks a world's settings, and that the creations they name are here.
fn check_draft(cfg: &WorldConfig, lib: &Library) -> Result<(), String> {
    cfg.check()?;
    // the player's own, ones brought from the market, and the base mini games
    let own: Vec<String> = lib.list.values().filter(|c| c.origin != Origin::Base || lib.waits(&c.id)).map(|c| c.id.clone()).collect();
    let all: Vec<String> = lib.list.keys().cloned().collect();
    cfg.check_creations(&own, &all)
}

/// Puts the screen's settings in a world made for them (its settings file
/// follows).
fn update_draft(id: &str, cfg: &WorldConfig) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    cfg.check()?;
    let mut k: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    // the seed is the one made when the file was
    let seed = k.seed;
    k.take(cfg);
    k.seed = seed;
    write_meta(&d, &k)
}

/// Saves the kept world every `SAVE_EVERY` seconds, and when the pause
/// menu opens (where players go before closing the window).
pub fn autosave(time: Res<Time>, mut current: ResMut<Current>, focus: Res<Focus>, info: Res<WorldInfo>, net: Res<Net>, voxels: Res<Voxels>, lib: Res<Library>, scripts: Res<Scripts>, me: Res<Me>, mut paused: Local<bool>) {
    let Some(id) = current.id.clone() else { return };
    if !info.in_world || guest(&net) {
        return;
    }
    current.since += time.delta_secs();
    let pause = focus.screen == Screen::Pause;
    let opened = pause && !*paused;
    *paused = pause;
    if current.since >= SAVE_EVERY || opened {
        current.since = 0.0;
        if let Err(e) = save(&id, &voxels, &lib, &scripts, &me) {
            warn!("{e}");
        }
    }
}

/// The kit the settings' switch turns on: basic wooden tools. A world's file
/// can list anything else.
fn starter_kit() -> Vec<String> {
    crate::script::DEFAULT_KIT.iter().map(|s| s.to_string()).collect()
}
