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

use crate::items;
use crate::creations::{Creation, Library, Origin, Payload};
use crate::creatures::Herd;
use crate::hosting::Boards;
use crate::net::{Net, Role};
use crate::player::Me;
use crate::script::{Scripts, Store};
use crate::settings::{self, Settings};
use crate::ui::{Act, Acts, Focus, Screen, Toasts, WorldInfo};
use crate::world::Voxels;

/// Seconds between saves while playing.
pub const SAVE_EVERY: f32 = 120.0;
/// The longest name a world can have.
const LONGEST_NAME: usize = 32;

/// A kept world, as the list shows it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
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
    /// The market code it's shared as, once it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared: Option<String>,
    /// The market code it came from, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The creations it came with, by market code, fetched once it's here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wants: Vec<Want>,
    /// The radio station it plays (`/station`): a station's id, or empty
    /// for Auto.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub station: String,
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
    /// Where players start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<[f32; 3]>,
    pub rules: crate::script::WorldRules,
    pub creations: Vec<Want>,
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

/// A world's folder, if `id` is one (a plain name, never a path).
fn dir(id: &str) -> Option<PathBuf> {
    let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    plain.then(|| root().join(id))
}

fn now() -> u64 {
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
    let mut out = vec![];
    for entry in std::fs::read_dir(root()).into_iter().flatten().flatten() {
        let id = entry.file_name().to_string_lossy().to_string();
        if dir(&id).is_none() {
            continue;
        }
        if let Some(mut k) = read_json::<Kept>(&entry.path().join("meta.json")) {
            k.id = id;
            out.push(k);
        }
    }
    out.sort_by(|a, b| b.played.cmp(&a.played).then(a.name.cmp(&b.name)));
    out
}

/// Makes a new world's folder, named "World 1", "World 2" and so on, from
/// a seed of its own.
pub fn make(seed: Option<u32>) -> Result<Kept, String> {
    let have = list();
    let n = (1..).find(|n| !have.iter().any(|k| k.name == format!("World {n}")) && dir(&format!("world-{n}")).is_some_and(|d| !d.exists())).unwrap_or(1);
    let seed = seed.unwrap_or_else(|| {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        (t as u32) ^ ((t >> 32) as u32).rotate_left(7) ^ std::process::id()
    });
    let kept = Kept { id: format!("world-{n}"), name: format!("World {n}"), seed, created: now(), played: now(), ..Default::default() };
    let d = dir(&kept.id).ok_or("a world needs a plain name")?;
    std::fs::create_dir_all(&d).map_err(|e| format!("couldn't make {}: {e}", d.display()))?;
    write(&d.join("meta.json"), serde_json::to_string_pretty(&kept).unwrap_or_default().as_bytes())?;
    Ok(kept)
}

/// Renames a world (what the list shows; its folder stays).
pub fn rename(id: &str, name: &str) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    let mut k: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
    if name.is_empty() {
        return Err("a world needs a name".into());
    }
    k.name = name;
    write(&d.join("meta.json"), serde_json::to_string_pretty(&k).unwrap_or_default().as_bytes())
}

/// Sets how dangerous a world is, and says what it is now.
pub fn set_danger(id: &str, danger: crate::script::Danger) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    let mut k: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    k.danger = danger;
    write(&d.join("meta.json"), serde_json::to_string_pretty(&k).unwrap_or_default().as_bytes())
}

/// Turns one of a world's rules round (`world.rule`'s names), and says
/// what they are now.
pub fn flip_rule(id: &str, rule: &str) -> Result<crate::script::WorldRules, String> {
    let d = dir(id).ok_or("no such world")?;
    let mut k: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    k.rules.flip(rule);
    write(&d.join("meta.json"), serde_json::to_string_pretty(&k).unwrap_or_default().as_bytes())?;
    Ok(k.rules)
}

/// Deletes a world for good.
pub fn forget(id: &str) -> Result<(), String> {
    let d = dir(id).ok_or("no such world")?;
    if !d.join("meta.json").exists() {
        return Err("no such world".into());
    }
    std::fs::remove_dir_all(&d).map_err(|e| format!("couldn't delete {}: {e}", d.display()))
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
    write(&d.join("meta.json"), serde_json::to_string_pretty(&kept).unwrap_or_default().as_bytes())
}

fn write_meta(d: &Path, kept: &Kept) -> Result<(), String> {
    write(&d.join("meta.json"), serde_json::to_string_pretty(kept).unwrap_or_default().as_bytes())
}

/// Changes a kept world's meta.json.
fn change(id: &str, f: impl FnOnce(&mut Kept)) -> Result<Kept, String> {
    let d = dir(id).ok_or("no such world")?;
    let mut k: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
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
    let d = dir(id).ok_or("no such world")?;
    let kept: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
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
        rules: kept.rules,
        creations: wants,
    };
    let manifest = crate::creations::Manifest {
        name: kept.name.clone(),
        by: by.to_string(),
        kind: if game { "game" } else { "world" }.into(),
        about: String::new(),
        main: "world.toml".into(),
        ..Default::default()
    };
    let mut files = std::collections::BTreeMap::new();
    files.insert("potluck.toml".to_string(), toml::to_string(&manifest).map_err(|e| e.to_string())?);
    files.insert("world.toml".to_string(), toml::to_string(&plan).map_err(|e| e.to_string())?);
    if let Ok(store) = std::fs::read_to_string(d.join("store.json")) {
        if !matches!(store.trim(), "" | "{}") {
            files.insert("store.json".to_string(), store);
        }
    }
    if let Ok(bytes) = std::fs::read(d.join("world.potluck")) {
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
    let mut kept = make(Some(plan.seed))?;
    let d = dir(&kept.id).ok_or("no such world")?;
    let name: String = p.manifest.name.trim().chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
    let have = list();
    // a second copy of the same world gets a number
    kept.name = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") }).find(|n| !have.iter().any(|k| k.name == *n)).unwrap_or(name);
    kept.danger = plan.danger;
    kept.rules = plan.rules;
    kept.mode = match plan.mode.as_str() {
        "survival" => Some(true),
        "creative" => Some(false),
        _ => None,
    };
    kept.game = plan.game || p.manifest.kind == "game";
    kept.from = Some(code.to_string());
    kept.wants = plan.creations.into_iter().take(64).collect();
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
    let mut kept: Kept = read_json(&d.join("meta.json")).ok_or("no such world")?;
    kept.id = id.to_string();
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
/// the player as they were.
#[allow(clippy::too_many_arguments)]
fn enter(loaded: Loaded, lib: &mut Library, scripts: &mut Scripts, herd: &mut Herd, net: &mut Net, toasts: &mut Toasts, me: &mut Me, voxels: &mut Voxels) {
    *voxels = loaded.voxels.unwrap_or_else(|| crate::world::generate(loaded.kept.seed));
    herd.bodies.clear();
    {
        let mut sh = scripts.shared.lock().unwrap();
        sh.store = loaded.store;
        sh.boards = loaded.boards;
        sh.danger = loaded.kept.danger;
        sh.rules = loaded.kept.rules;
    }
    net.world_mode = loaded.kept.mode;
    net.station = loaded.kept.station.clone();
    crate::game::start_world(lib, scripts, herd, net, toasts);
    for r in loaded.ran {
        if r.mine {
            if lib.list.get(&r.id).is_some_and(|c| c.origin == Origin::Mine) {
                crate::game::bring(&r.id, lib, scripts, herd, net, toasts);
            }
        } else if let Some(p) = r.payload {
            let by = p.manifest.by.clone();
            if let Ok(c) = Creation::from_payload(p, Origin::Friend(by)) {
                let id = lib.add(c);
                crate::game::bring(&id, lib, scripts, herd, net, toasts);
            }
        }
    }
    me.bed = None;
    match &loaded.stood {
        Some(s) => s.put(me, voxels),
        None => me.respawn(voxels, None),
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
    settings: Res<Settings>,
    mut me: ResMut<Me>,
    mut voxels: ResMut<Voxels>,
    mut info: ResMut<WorldInfo>,
    mut current: ResMut<Current>,
    shares: Res<crate::share::ShareJobs>,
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
            Act::NewWorld(host) => match make(None) {
                Ok(k) => queue.push_front(Act::PlayWorld(k.id, host)),
                Err(e) => focus.status = format!("Couldn't make a world: {e}"),
            },
            Act::PlayWorld(id, host) => match load(&id) {
                Ok(loaded) => {
                    let name = loaded.kept.name.clone();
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
                    enter(loaded, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts, &mut me, &mut voxels);
                    current.id = Some(id.clone());
                    current.since = 0.0;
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
                let station = std::mem::take(&mut net.station);
                if let Some(id) = current.id.take() {
                    if info.in_world && !guest(&net) {
                        if let Err(e) = save(&id, &voxels, &lib, &scripts, &me) {
                            warn!("{e}");
                        }
                        keep_station(&id, &station);
                    }
                }
                rest.push(act);
            }
            other => rest.push(other),
        }
    }
    acts.0 = rest;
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
        keep_station(&id, &net.station);
    }
}

/// Keeps the radio station a kept world plays (`Net::station`), when it
/// changed.
pub fn keep_station(id: &str, station: &str) {
    let same = dir(id).and_then(|d| read_json::<Kept>(&d.join("meta.json"))).is_some_and(|k| k.station == station);
    if !same {
        if let Err(e) = change(id, |k| k.station = station.to_string()) {
            warn!("{e}");
        }
    }
}
