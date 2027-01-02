//! Creations: folders of plain text (potluck.toml, Luau, notes) that make
//! everything in the world. The base game's own come built in; players'
//! live in their data folder, where any editor can change them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::script::KnobValue;
use crate::settings::data_dir;

const MAX_FILE: u64 = 128 * 1024;
const MAX_FILES: usize = 64;
pub const MAX_SIZE: usize = 384 * 1024;

/// Files Potluck puts in every creation's folder: they grow with the API,
/// so they don't count against what a maker may share. In step with the
/// market's `checks::ours`.
pub fn ours(name: &str) -> bool {
    matches!(name, "AGENTS.md" | "types/potluck.d.luau")
}
/// How big a shared world or game can be: its blocks come along, packed.
pub const MAX_WORLD_SIZE: usize = 1536 * 1024;

/// The most a creation of this kind can hold, all its files together (a
/// game made of code is held to `MAX_SIZE` by the market).
pub fn max_size(kind: &str) -> usize {
    if matches!(kind, "world" | "game" | "story") { MAX_WORLD_SIZE } else { MAX_SIZE }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Manifest {
    pub name: String,
    pub by: String,
    pub kind: String,
    pub about: String,
    pub main: String,
    pub version: u32,
    pub remix_of: Option<String>,
    pub license: String,
    /// The API modules it needs, by version: world = "0.1".
    pub needs: BTreeMap<String, String>,
    /// What it's a remix of on the market, so the market can draw its family
    /// tree and carry suggestions back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<FromRef>,
    /// Buttons it asks for with `@potluck/input`, by id: `[actions.buck]`
    /// with a name, a pad button and a key. Players can change them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub actions: BTreeMap<String, ActionDef>,
    /// Its client half: a file that runs on each player's own game, for
    /// what only that player sees (`@potluck/net`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// Sounds of its own, made from numbers: `[sounds.moo]` with a wave, a
    /// pitch and a length (`sound::recipe` reads them).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sounds: BTreeMap<String, serde_json::Value>,
    /// Music of its own, as notes: `[tunes.chase]` with a tempo and its
    /// parts (`potluck_hud::tunes` reads them, `@potluck/stage` plays them).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tunes: BTreeMap<String, serde_json::Value>,
    /// Blocks of its own, drawn in letters: `[blocks.marble]` with its
    /// colours and pictures (`made::read` reads them).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<String, serde_json::Value>,
    /// Items of their own, drawn in letters too: `[items.lamp_oil]` with a
    /// kind, colours and a picture (`made::items::read` reads them).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub items: BTreeMap<String, serde_json::Value>,
    /// What it changes about the player's screen: `[hud]`, a part of
    /// Potluck's own at a time (`potluck_hud::Def` reads it).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hud: BTreeMap<String, serde_json::Value>,
    /// Pictures for its screens, drawn in letters: `[pictures.shield]`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pictures: BTreeMap<String, serde_json::Value>,
    /// Where it runs: "world" (or nothing), on the world's host, changing
    /// play for everyone; or "player", a screen creation: only its client
    /// half, on the player's own game in any world, seeing nothing of the
    /// world but the block they aim at.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub side: String,
    /// A mini game (`minigame = true`): it takes a whole world over, with
    /// its own map, rounds and waiting room (`@potluck/arena`). A world
    /// that runs one holds no day and night, never counts a fall as
    /// the player's own, and a creation of this kind runs only where it's
    /// asked for (a kept world's `enable`, a server's `creations`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub minigame: bool,
    /// How a game plays, for people looking for one: `[game]`, its genres,
    /// how many players and about how long (`potluck_catalog`).
    #[serde(skip_serializing_if = "potluck_catalog::Game::is_empty")]
    pub game: potluck_catalog::Game,
    /// What it feels like or when it fits, up to three from the list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub themes: Vec<String>,
    /// What it offers players to have for good: `[products.moon]` (`shop`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub products: potluck_catalog::products::Products,
    /// Other creations it's built from, by the name it gives them:
    /// `[uses]`, each a market code and a version (`crate::uses`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub uses: BTreeMap<String, crate::uses::UseRef>,
    /// Its functions that run by themselves, files of commands in its
    /// `functions/` folder: `[functions]`.
    #[serde(skip_serializing_if = "potluck_commands::functions::ByItself::is_empty")]
    pub functions: potluck_commands::functions::ByItself,
    /// Commands of its own, `/bedwars start`, that functions do the work of:
    /// `[commands.start]`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, potluck_commands::made::Declared>,
}

impl Manifest {
    /// A screen creation (`side = "player"`): the player's own screen only.
    pub fn on_screen_only(&self) -> bool {
        self.side == "player"
    }

    /// A world or a game shared from Your worlds: a world.toml and its
    /// blocks, to play, not code to run. (A game can be code too.)
    pub fn is_world(&self) -> bool {
        matches!(self.kind.as_str(), "world" | "game" | "story") && self.main == "world.toml"
    }
}

/// One of a creation's actions: what players see it called, and the pad
/// button and key it starts on (`crate::input::PAD_BUTTONS`, `key_ok`).
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct ActionDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pad: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub keys: String,
    /// Works in any world the creation runs in, with no riding and no
    /// controls taken (the vein miner's button): it never sets the game's own
    /// buttons aside, except the pad's D-pad down while a block is being broken.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
}

/// The market's name for what a creation was remixed from: a code and its
/// version, or one of the base game's creations by its id.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct FromRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default)]
    pub version: u32,
}

/// What the market knows one of the player's creations by: its code there,
/// the newest version, and whether it's shared to Everyone. Kept by creation
/// id in market.json, so sharing again makes the next version.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct Mark {
    pub code: String,
    pub version: u32,
    #[serde(default)]
    pub everyone: bool,
}

/// A draft of one of the player's creations out with their friends: a code
/// of its own that only friends can load, for a while. The market says until
/// when (`MyMade.expires`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Draft {
    pub code: String,
    /// Unix time it was last sent out.
    pub sent: i64,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            name: "Untitled".into(),
            by: "someone".into(),
            kind: "creature".into(),
            about: String::new(),
            main: "main.luau".into(),
            version: 1,
            remix_of: None,
            license: "CC-BY-4.0".into(),
            needs: BTreeMap::new(),
            from: None,
            actions: BTreeMap::new(),
            client: None,
            sounds: BTreeMap::new(),
            tunes: BTreeMap::new(),
            blocks: BTreeMap::new(),
            items: BTreeMap::new(),
            side: String::new(),
            minigame: false,
            hud: BTreeMap::new(),
            pictures: BTreeMap::new(),
            game: Default::default(),
            themes: vec![],
            uses: BTreeMap::new(),
            functions: Default::default(),
            commands: BTreeMap::new(),
            products: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// Made by Potluck and built into the game.
    Base,
    /// In the player's own folder.
    Mine,
    /// Came from a friend's world.
    Friend(String),
    /// Loaded from a share code.
    Code(String),
}

#[derive(Clone, Debug)]
pub struct Creation {
    pub id: String,
    pub manifest: Manifest,
    pub files: BTreeMap<String, String>,
    pub dir: Option<PathBuf>,
    pub origin: Origin,
    pub stamp: u64,
    pub knobs: BTreeMap<String, KnobValue>,
    /// The share code of its last share.
    pub code: Option<String>,
    /// The market checked it fit for every age (base creations are).
    pub all_ages: bool,
}

/// A creation as sent between games and to the share server.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Payload {
    pub format: u32,
    pub id: String,
    pub manifest: Manifest,
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub knobs: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub code: Option<String>,
    /// The market checked it fit for every age, as the sender heard.
    #[serde(default)]
    pub all_ages: bool,
}

pub fn knob_to_json(v: &KnobValue) -> serde_json::Value {
    match v {
        KnobValue::Number(n) => serde_json::json!(n),
        KnobValue::Toggle(b) => serde_json::json!(b),
        KnobValue::Color(c) => serde_json::json!(c),
    }
}

pub fn knob_from_json(v: &serde_json::Value) -> Option<KnobValue> {
    match v {
        serde_json::Value::Number(n) => Some(KnobValue::Number(n.as_f64()?)),
        serde_json::Value::Bool(b) => Some(KnobValue::Toggle(*b)),
        serde_json::Value::String(s) => Some(KnobValue::Color(s.clone())),
        _ => None,
    }
}

impl Creation {
    /// Its name with who made it, as labels in the world show it. What ships
    /// with the game is Potluck's, so it needs no byline.
    pub fn credit(&self) -> String {
        if self.origin == Origin::Base { self.manifest.name.clone() } else { format!("{} by {}", self.manifest.name, self.manifest.by) }
    }

    /// The picture for its card on the market, as base64: the one its
    /// maker took of the game's screen, else the card picture the game took of
    /// it. Only pictures the game takes are covers, so files in the creation's
    /// folder are never used. The market checks and shrinks it.
    pub fn cover(&self) -> Option<String> {
        use base64::Engine;
        let bytes = std::fs::read(self.cover_path()?).ok()?;
        Some(base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    /// Where that picture is, without reading it.
    pub fn cover_path(&self) -> Option<PathBuf> {
        [crate::photos::taken(&self.id), crate::photos::file(&self.id)].into_iter().find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= 4 * 1024 * 1024))
    }

    /// Whether its maker put a cover picture in its folder, which is never
    /// used and there's no other, so its page can say so.
    pub fn stray_cover(&self) -> bool {
        self.editable() && !crate::photos::taken(&self.id).is_file() && self.dir.as_ref().is_some_and(|d| ["cover.png", "cover.jpg"].iter().any(|f| d.join(f).is_file()))
    }

    pub fn payload(&self) -> Payload {
        Payload {
            format: 1,
            id: self.id.clone(),
            manifest: self.manifest.clone(),
            files: self.files.clone(),
            knobs: self.knobs.iter().map(|(k, v)| (k.clone(), knob_to_json(v))).collect(),
            code: self.code.clone(),
            all_ages: self.all_ages || self.origin == Origin::Base,
        }
    }

    pub fn from_payload(p: Payload, origin: Origin) -> Result<Creation, String> {
        let size: usize = p.files.iter().filter(|(k, _)| !ours(k)).map(|(k, v)| k.len() + v.len()).sum();
        let most = if p.manifest.is_world() { MAX_WORLD_SIZE } else { MAX_SIZE };
        if size > most || p.files.len() > MAX_FILES {
            return Err("that creation is too big".into());
        }
        // a screen creation is its client half alone
        let runs = match &p.manifest.client {
            Some(c) if p.manifest.on_screen_only() => c.clone(),
            _ => p.manifest.main.clone(),
        };
        if !p.files.contains_key(&runs) {
            return Err(format!("that creation has no {runs}"));
        }
        for name in p.files.keys() {
            if !safe_name(name) {
                return Err(format!("that creation has a file with a strange name: {name}"));
            }
        }
        Ok(Creation {
            id: slug(&p.id),
            manifest: p.manifest,
            files: p.files,
            dir: None,
            origin,
            stamp: 0,
            knobs: p.knobs.iter().filter_map(|(k, v)| Some((k.clone(), knob_from_json(v)?))).collect(),
            code: p.code,
            all_ages: p.all_ages,
        })
    }

    pub fn size(&self) -> usize {
        self.files.values().map(|v| v.len()).sum()
    }

    pub fn editable(&self) -> bool {
        self.origin == Origin::Mine
    }
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 80
        && !name.starts_with('/')
        && !name.contains("..")
        && !name.contains('\\')
        && name.chars().all(|c| c.is_alphanumeric() || "._-/".contains(c))
}

pub fn slug(s: &str) -> String {
    let mut out: String = s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let out = out.trim_matches('-').chars().take(40).collect::<String>();
    if out.is_empty() { "creation".into() } else { out }
}

/// Writes a creation's files into its folder, and what editors read beside it.
fn write_files(dir: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    for (name, text) in files {
        let p = dir.join(name);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("couldn't make {}: {e}", parent.display()))?;
        }
        std::fs::write(&p, text).map_err(|e| format!("couldn't write {}: {e}", p.display()))?;
    }
    crate::editor::write(&mine_dir());
    Ok(())
}

/// The base game's creations, built in: each one's potluck.toml and
/// main.luau, the files after a `+`, and the API's notes and types.
macro_rules! base {
    ($($id:literal $(+ $file:literal)*),* $(,)?) => {
        &[$(($id, &[
            ("potluck.toml", include_str!(concat!("../../../creations/", $id, "/potluck.toml"))),
            ("main.luau", include_str!(concat!("../../../creations/", $id, "/main.luau"))),
            $(($file, include_str!(concat!("../../../creations/", $id, "/", $file))),)*
            ("AGENTS.md", AGENTS_MD),
            ("types/potluck.d.luau", TYPES),
        ])),*]
    };
}

/// The ids of the base game's creations.
pub fn base_ids() -> Vec<&'static str> {
    BASE.iter().map(|(id, _)| *id).collect()
}

/// The base creations a world that turns the rest off keeps: the ways
/// players go back to the Lobby and set a home.
pub const ENGINE_BASE: &[&str] = &["gates", "hearths"];
/// Base creations that run only in a world that names them (a server's
/// `base_only`, or a kept world's `[creations] enable`): the arena games,
/// which take a world over.
pub const ON_REQUEST: &[&str] = &["bedwars", "skywars", "buildbattle", "wrangle", "trapsmith", "zone-rush"];

const BASE: &[(&str, &[(&str, &str)])] = base!["mossback", "woolly" + "test.luau", "pebble-crab", "glowbug", "gnome", "duck", "frog", "mole", "pup" + "test.luau", "rodeo-ram" + "client.luau", "jelly", "tag-bot", "villagers" + "trades.luau" + "looks.luau" + "villages.luau" + "test.luau", "gloomlings", "workbench", "farming" + "test.luau", "hunger" + "test.luau", "tools" + "test.luau", "balloon" + "client.luau" + "test.luau", "old-greens" + "test.luau", "hedgehog" + "hedgehog.bbmodel" + "test.luau", "storage" + "test.luau", "brickworks" + "test.luau", "mining" + "test.luau", "fire" + "test.luau", "furnace" + "test.luau", "circuits" + "test.luau", "power" + "test.luau", "water" + "test.luau", "armor" + "test.luau", "ranged" + "test.luau", "hens" + "test.luau", "goats" + "test.luau", "bees" + "test.luau", "lost-packs" + "test.luau", "crawlers" + "test.luau", "boars" + "test.luau", "imps" + "test.luau", "sentinels" + "test.luau", "charms" + "test.luau", "rails" + "test.luau", "weather" + "climate.luau" + "test.luau", "diggings" + "test.luau", "curator" + "test.luau", "gloom-hollow" + "test.luau", "crystal-grottos" + "test.luau", "lost-workshop" + "test.luau", "moonsilver-vault" + "test.luau", "mole-runs" + "test.luau", "deep-kitchen" + "test.luau", "music-boxes" + "test.luau", "glimmerfly" + "test.luau", "sparring" + "test.luau", "brewing" + "test.luau", "fish" + "test.luau", "sea-turtles" + "test.luau", "boats" + "test.luau", "sea-wrecks" + "test.luau", "moon-jellies" + "test.luau", "eels" + "test.luau", "bogles" + "test.luau", "puffcaps" + "test.luau", "rockjaws" + "test.luau", "ponies" + "test.luau", "alpacas" + "test.luau", "frostwisps" + "test.luau", "sandsnappers" + "test.luau", "duskwasps" + "test.luau", "fenlures" + "test.luau", "danglers" + "test.luau", "pilferlings" + "test.luau", "gloam" + "warden.bbmodel" + "sovereign.bbmodel" + "bellwright.bbmodel" + "test.luau", "long-dusk" + "test.luau", "hush" + "test.luau", "far-ruins" + "test.luau", "goals" + "goals.luau" + "test.luau", "rainbows" + "test.luau", "hearths" + "test.luau", "timber" + "test.luau", "songbirds" + "test.luau", "hybrids" + "test.luau", "griffin" + "test.luau", "phoenix" + "test.luau", "lobby", "gates" + "test.luau", "bedwars" + "round.luau" + "test.luau", "skywars" + "round.luau" + "test.luau", "buildbattle" + "round.luau" + "test.luau", "wrangle" + "round.luau" + "test.luau", "trapsmith" + "round.luau" + "test.luau", "zone-rush" + "round.luau" + "client.luau" + "test.luau", "potluck-hud" + "client.luau", "luck-of-the-pot" + "test.luau"];

pub const AGENTS_MD: &str = include_str!("../../../creations/AGENTS.md");
pub const TYPES: &str = include_str!("../../../creations/types/potluck.d.luau");

#[derive(Resource, Default)]
pub struct Library {
    pub list: BTreeMap<String, Creation>,
    /// The creations running in this world.
    pub running: Vec<String>,
    since_scan: f32,
    /// Creations whose files changed on disk since the last frame.
    pub changed: Vec<String>,
    /// The market's codes for creations, by id (market.json).
    pub marks: BTreeMap<String, Mark>,
    /// Drafts out with friends, by creation id (drafts.json).
    pub drafts: BTreeMap<String, Draft>,
    /// Counts the worlds started or joined, so client halves start afresh
    /// in each.
    pub world: u32,
    /// The player's screen creations turned on: they run on this game
    /// alone, in every world, and never go to a host.
    pub screens: Vec<String>,
}

fn mine_dir() -> PathBuf {
    data_dir().join("creations")
}

/// The folder the player's own creations are in, one folder each.
pub fn my_folder() -> PathBuf {
    mine_dir()
}

fn tweaks_path() -> PathBuf {
    data_dir().join("tweaks.json")
}

fn screens_path() -> PathBuf {
    crate::settings::data_dir().join("screens.json")
}

/// One of the base creations as the game carries it.
pub fn base_creation(id: &str) -> Option<Creation> {
    let (id, files) = BASE.iter().find(|(b, _)| *b == id)?;
    let files: BTreeMap<String, String> = files.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let manifest: Manifest = toml::from_str(&files["potluck.toml"]).ok()?;
    Some(Creation { id: id.to_string(), manifest, files, dir: None, origin: Origin::Base, stamp: 0, knobs: BTreeMap::new(), code: None, all_ages: true })
}

/// A fingerprint of every base creation's files (SHA-256, in hex): two
/// games with the same one carry the same base creations, so a host sends
/// a guest only their knobs (`net::Msg::Base`), not their files.
pub fn base_print() -> &'static str {
    static PRINT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PRINT.get_or_init(|| {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        for (id, files) in BASE {
            h.update(id.as_bytes());
            h.update([0]);
            let mut files: Vec<&(&str, &str)> = files.iter().collect();
            files.sort();
            for (name, text) in files {
                h.update(name.as_bytes());
                h.update([0]);
                h.update((text.len() as u64).to_le_bytes());
                h.update(text.as_bytes());
            }
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    })
}

impl Library {
    /// Whether this creation is a mini game: one that says so, or one of the
    /// base arena games.
    pub fn is_minigame(&self, id: &str) -> bool {
        ON_REQUEST.contains(&id) || self.list.get(id).is_some_and(|c| c.manifest.minigame)
    }

    /// Whether a base creation waits to be brought into a world: the arena
    /// games, and Potluck's own HUD, there to look inside and remix.
    pub fn waits(&self, id: &str) -> bool {
        self.is_minigame(id) || self.list.get(id).is_some_and(|c| c.manifest.kind == "hud")
    }

    /// Whether a mini game is running in this world.
    pub fn minigame_running(&self) -> bool {
        self.running.iter().any(|id| self.is_minigame(id))
    }

    /// Whether this world is there to play a mini game: one is running, and
    /// nothing else of the base game is (as Host a game and a server's
    /// games are set up, on every player's screen).
    pub fn game_world(&self) -> bool {
        self.minigame_running()
            && self.running.iter().all(|id| self.is_minigame(id) || ENGINE_BASE.contains(&id.as_str()) || !BASE.iter().any(|b| b.0 == id))
    }

    /// Turns one of the player's screen creations on or off, and keeps it so.
    pub fn set_screen(&mut self, id: &str, on: bool) {
        self.screens.retain(|s| s != id);
        if on {
            self.screens.push(id.to_string());
        }
        let _ = std::fs::write(screens_path(), serde_json::to_string(&self.screens).unwrap_or_default());
    }
}

fn drafts_path() -> PathBuf {
    data_dir().join("drafts.json")
}

fn marks_path() -> PathBuf {
    data_dir().join("market.json")
}

fn read_dir_files(dir: &Path) -> (BTreeMap<String, String>, u64) {
    let mut files = BTreeMap::new();
    let mut stamp = 0u64;
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((d, prefix)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            if name.starts_with('.') {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                if prefix.is_empty() && files.len() < MAX_FILES {
                    stack.push((p, format!("{name}/")));
                }
                continue;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(ext, "luau" | "lua" | "toml" | "md" | "txt" | "json" | "bbmodel") || meta.len() > MAX_FILE || !safe_name(&name) {
                continue;
            }
            let m = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
            stamp = stamp.wrapping_add(m.wrapping_mul(31)).wrapping_add(meta.len());
            if let Ok(t) = std::fs::read_to_string(&p) {
                files.insert(name, t);
            }
            if files.len() >= MAX_FILES {
                break;
            }
        }
    }
    (files, stamp)
}

fn load_dir(id: &str, dir: &Path) -> Option<Creation> {
    let (files, stamp) = read_dir_files(dir);
    let manifest: Manifest = toml::from_str(files.get("potluck.toml")?).unwrap_or_default();
    Some(Creation { id: id.to_string(), manifest, files, dir: Some(dir.to_path_buf()), origin: Origin::Mine, stamp, knobs: BTreeMap::new(), code: None, all_ages: false })
}

impl Library {
    /// A creation as its files are now, for its tests: a folder by its path,
    /// one of the player's from its folder (as saved, whether or not it's
    /// been reloaded), or any other in the library. Its knobs are as its
    /// code sets them, so tests go the same way for everyone.
    pub fn to_test(&self, what: &str) -> Result<Creation, String> {
        let path = Path::new(what);
        let dir = if what.contains('/') || what.starts_with('.') { path.to_path_buf() } else { mine_dir().join(what) };
        let mut c = if dir.join("potluck.toml").is_file() {
            let toml_text = std::fs::read_to_string(dir.join("potluck.toml")).map_err(|e| format!("{}: {e}", dir.display()))?;
            toml::from_str::<Manifest>(&toml_text).map_err(|e| format!("potluck.toml: {}", e.message()))?;
            let id = dir.canonicalize().ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_else(|| what.to_string());
            load_dir(&id, &dir).ok_or_else(|| format!("couldn't read {}", dir.display()))?
        } else if what.contains('/') || what.starts_with('.') {
            return Err(format!("there's no potluck.toml in {}", dir.display()));
        } else {
            self.list.get(what).cloned().ok_or_else(|| format!("there's no creation called \"{what}\""))?
        };
        c.knobs.clear();
        Ok(c)
    }

    pub fn load() -> Self {
        let mut lib = Library::default();
        // (base_creation makes each the same way)
        for (id, files) in BASE {
            let files: BTreeMap<String, String> = files.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let manifest: Manifest = toml::from_str(&files["potluck.toml"]).expect("base creation manifest");
            lib.list.insert(id.to_string(), Creation { id: id.to_string(), manifest, files, dir: None, origin: Origin::Base, stamp: 0, knobs: BTreeMap::new(), code: None, all_ages: true });
        }
        if mine_dir().is_dir() {
            crate::editor::write(&mine_dir());
        }
        if let Ok(rd) = std::fs::read_dir(mine_dir()) {
            for e in rd.flatten() {
                if e.path().is_dir() {
                    let id = e.file_name().to_string_lossy().to_string();
                    if let Some(c) = load_dir(&id, &e.path()) {
                        lib.list.insert(id, c);
                    }
                }
            }
        }
        lib.marks = std::fs::read_to_string(marks_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        lib.drafts = std::fs::read_to_string(drafts_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // the screen creations the player keeps on
        let on: Vec<String> = std::fs::read_to_string(screens_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        lib.screens = on.into_iter().filter(|id| lib.list.get(id).is_some_and(|c| c.manifest.on_screen_only())).collect();
        for (id, m) in &lib.marks {
            if let Some(c) = lib.list.get_mut(id).filter(|c| c.origin == Origin::Mine) {
                c.code = Some(m.code.clone());
            }
        }
        // knob settings for every creation
        if let Ok(t) = std::fs::read_to_string(tweaks_path()) {
            if let Ok(m) = serde_json::from_str::<BTreeMap<String, BTreeMap<String, serde_json::Value>>>(&t) {
                for (id, knobs) in m {
                    if let Some(c) = lib.list.get_mut(&id) {
                        c.knobs = knobs.iter().filter_map(|(k, v)| Some((k.clone(), knob_from_json(v)?))).collect();
                    }
                }
            }
        }
        lib
    }

    pub fn save_knobs(&self) {
        let m: BTreeMap<&String, BTreeMap<&String, serde_json::Value>> = self
            .list
            .iter()
            .filter(|(_, c)| !c.knobs.is_empty() && matches!(c.origin, Origin::Base | Origin::Mine))
            .map(|(id, c)| (id, c.knobs.iter().map(|(k, v)| (k, knob_to_json(v))).collect()))
            .collect();
        let _ = std::fs::create_dir_all(data_dir());
        if let Ok(t) = serde_json::to_string_pretty(&m) {
            let _ = std::fs::write(tweaks_path(), t);
        }
    }

    /// Remembers the code a creation's draft is out under, or that it has none.
    pub fn draft(&mut self, id: &str, draft: Option<Draft>) {
        match draft {
            Some(d) => self.drafts.insert(id.to_string(), d),
            None => self.drafts.remove(id),
        };
        let _ = std::fs::create_dir_all(data_dir());
        if let Ok(t) = serde_json::to_string_pretty(&self.drafts) {
            let _ = std::fs::write(drafts_path(), t);
        }
    }

    /// Remembers a creation's code and version on the market.
    pub fn mark(&mut self, id: &str, mark: Mark) {
        if let Some(c) = self.list.get_mut(id) {
            c.code = Some(mark.code.clone());
        }
        self.marks.insert(id.to_string(), mark);
        let mine: BTreeMap<&String, &Mark> = self.marks.iter().filter(|(id, _)| self.list.get(*id).is_some_and(|c| c.origin == Origin::Mine)).collect();
        let _ = std::fs::create_dir_all(data_dir());
        if let Ok(t) = serde_json::to_string_pretty(&mine) {
            let _ = std::fs::write(marks_path(), t);
        }
    }

    /// Puts a new version's files (a merged suggestion) in one of the
    /// player's creations' folders. A running one reloads as for any edit.
    pub fn replace_files(&mut self, id: &str, files: BTreeMap<String, String>) -> Result<(), String> {
        let c = self.list.get_mut(id).ok_or("that creation isn't here")?;
        let dir = c.dir.clone().ok_or("that creation has no folder")?;
        for name in files.keys() {
            if !safe_name(name) {
                return Err(format!("a strange file name: {name}"));
            }
        }
        for name in c.files.keys().filter(|n| !files.contains_key(*n)) {
            let _ = std::fs::remove_file(dir.join(name));
        }
        for (name, text) in &files {
            let p = dir.join(name);
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&p, text).map_err(|e| format!("couldn't write {}: {e}", p.display()))?;
        }
        if let Ok(m) = toml::from_str::<Manifest>(files.get("potluck.toml").map(|s| s.as_str()).unwrap_or("")) {
            c.manifest = m;
        }
        c.files = files;
        c.stamp = read_dir_files(&dir).1;
        if self.running.iter().any(|r| r == id) {
            self.changed.push(id.to_string());
        }
        Ok(())
    }

    /// Looks for edits on disk to the creations of mine that are running.
    pub fn watch(&mut self, dt: f32) {
        self.since_scan += dt;
        if self.since_scan < 0.4 {
            return;
        }
        self.since_scan = 0.0;
        for id in self.running.clone() {
            if self.refresh(&id) {
                self.changed.push(id);
            }
        }
    }

    /// Reads one of the player's creations from its folder again if it has
    /// been edited: only running ones are watched, so whatever starts one
    /// asks for this first. True when its files changed.
    pub fn refresh(&mut self, id: &str) -> bool {
        let Some(c) = self.list.get_mut(id) else { return false };
        let Some(dir) = c.dir.clone() else { return false };
        let (files, stamp) = read_dir_files(&dir);
        if stamp == c.stamp || !files.contains_key("potluck.toml") {
            return false;
        }
        c.stamp = stamp;
        if let Ok(m) = toml::from_str::<Manifest>(&files["potluck.toml"]) {
            c.manifest = m;
        }
        if c.files == files {
            return false;
        }
        c.files = files;
        true
    }

    /// Finds folders of the player's own that arrived since the game
    /// started (made by a tool, or copied in) and adds them. Folders already
    /// listed are left alone, so what's running isn't disturbed.
    pub fn rescan_mine(&mut self) -> usize {
        self.rescan_in(&mine_dir())
    }

    fn rescan_in(&mut self, dir: &Path) -> usize {
        let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
        let mut found = 0;
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() && !self.list.contains_key(&id) {
                if let Some(mut c) = load_dir(&id, &e.path()) {
                    c.code = self.marks.get(&id).map(|m| m.code.clone());
                    self.list.insert(id, c);
                    found += 1;
                }
            }
        }
        found
    }

    /// Reads one of the player's creations from its folder again, or finds
    /// a new one there, without waiting for the watcher (the dev bridge
    /// asks). A new folder gets AGENTS.md and the types, as a remix does.
    /// True when its files changed.
    pub fn read_mine(&mut self, id: &str) -> Result<bool, String> {
        if !safe_name(id) || id.contains('/') {
            return Err(format!("\"{id}\" isn't a creation's folder name"));
        }
        let dir = mine_dir().join(id);
        let toml_text = std::fs::read_to_string(dir.join("potluck.toml")).map_err(|_| format!("there's no {} with a potluck.toml", dir.display()))?;
        toml::from_str::<Manifest>(&toml_text).map_err(|e| format!("potluck.toml: {}", e.message()))?;
        if let Some(old) = self.list.get(id).filter(|c| !matches!(c.origin, Origin::Mine | Origin::Base)) {
            return Err(format!("{} from another world has that id: give the folder another name", old.manifest.name));
        }
        for (name, text) in [("AGENTS.md", crate::guide::for_folder()), ("types/potluck.d.luau", TYPES.to_string())] {
            let p = dir.join(name);
            if !p.exists() {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&p, text);
            }
        }
        let mut c = load_dir(id, &dir).ok_or_else(|| format!("couldn't read {}", dir.display()))?;
        crate::editor::write(&mine_dir());
        let changed = match self.list.get(id) {
            Some(old) => {
                c.knobs = old.knobs.clone();
                c.code = old.code.clone();
                old.files != c.files || old.origin != Origin::Mine
            }
            None => true,
        };
        self.list.insert(id.to_string(), c);
        Ok(changed)
    }

    /// Copies a creation into the player's folder to change as their own.
    pub fn remix(&mut self, id: &str, me: &str) -> Result<String, String> {
        self.remix_as(id, me, None)
    }

    /// A remix under a name of its own: a new game started from another.
    pub fn remix_as(&mut self, id: &str, me: &str, name: Option<&str>) -> Result<String, String> {
        let src = self.list.get(id).ok_or("that creation isn't here")?.clone();
        let base = slug(&name.map_or_else(|| format!("{}-{}", src.manifest.name, me), String::from));
        let new_id = self.free_id(&base);
        let dir = mine_dir().join(&new_id);
        let mut manifest = src.manifest.clone();
        manifest.remix_of = Some(match &src.code {
            Some(code) => format!("{} ({code})", src.manifest.name),
            None => format!("{} by {}", src.manifest.name, src.manifest.by),
        });
        if let Some(n) = name {
            manifest.name = n.to_string();
            manifest.about = String::new();
        }
        manifest.by = me.to_string();
        manifest.version = 1;
        manifest.from = match (&src.origin, self.marks.get(id)) {
            (Origin::Base, _) => Some(FromRef { code: None, base: Some(id.to_string()), version: 0 }),
            (_, Some(m)) => Some(FromRef { code: Some(m.code.clone()), base: None, version: m.version }),
            (_, None) => src.code.clone().map(|code| FromRef { code: Some(code), base: None, version: 0 }),
        };
        let mut files = src.files.clone();
        files.insert("potluck.toml".into(), toml::to_string_pretty(&manifest).unwrap_or_default());
        files.insert("AGENTS.md".into(), crate::guide::for_folder());
        files.insert("types/potluck.d.luau".into(), TYPES.into());
        write_files(&dir, &files)?;
        let mut c = load_dir(&new_id, &dir).ok_or("couldn't read the remix back")?;
        c.knobs = src.knobs.clone();
        self.list.insert(new_id.clone(), c);
        Ok(new_id)
    }

    /// A game of the player's own from a starting shape: theirs from the
    /// first line, a remix of nothing.
    pub fn start_from(&mut self, shape: &crate::shapes::Shape, name: &str, me: &str, about: &str) -> Result<String, String> {
        let id = self.free_id(&slug(name));
        let dir = mine_dir().join(&id);
        let mut files = shape.files(name, me, about);
        files.insert("AGENTS.md".into(), crate::guide::for_folder());
        files.insert("types/potluck.d.luau".into(), TYPES.into());
        write_files(&dir, &files)?;
        let c = load_dir(&id, &dir).ok_or("couldn't read the new game back")?;
        self.list.insert(id.clone(), c);
        Ok(id)
    }

    /// A folder name nothing here has yet: `base`, or with a number after it.
    fn free_id(&self, base: &str) -> String {
        let mut id = base.to_string();
        let mut n = 2;
        while self.list.contains_key(&id) || mine_dir().join(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// Keeps a creation of the player's own that the market had and this
    /// device hadn't: its files go in their folder like any they made, and the
    /// mark says it's already on the market, so sharing again makes its next
    /// version and not a second code.
    pub fn install_mine(&mut self, p: Payload, code: &str, version: u32, everyone: bool, draft: bool) -> Result<String, String> {
        let base = slug(&p.id);
        let id = self.free_id(&base);
        let mut c = Creation::from_payload(p, Origin::Mine)?;
        let dir = mine_dir().join(&id);
        let mut files = c.files.clone();
        files.entry("AGENTS.md".into()).or_insert_with(crate::guide::for_folder);
        files.entry("types/potluck.d.luau".into()).or_insert_with(|| TYPES.into());
        write_files(&dir, &files)?;
        let knobs = std::mem::take(&mut c.knobs);
        let mut c = load_dir(&id, &dir).ok_or("couldn't read it back")?;
        c.knobs = knobs;
        self.list.insert(id.clone(), c);
        if draft {
            self.draft(&id, Some(Draft { code: code.to_string(), sent: crate::ui::now_unix() }));
        } else {
            self.mark(&id, Mark { code: code.to_string(), version, everyone });
        }
        Ok(id)
    }

    /// Adds (or updates) a creation that arrived from a friend or a code.
    pub fn add(&mut self, mut c: Creation) -> String {
        // never let one from outside overwrite one of mine or the base game's
        if let Some(old) = self.list.get(&c.id) {
            if matches!(old.origin, Origin::Mine | Origin::Base) && c.origin != old.origin {
                if old.files == c.files {
                    // the same creation: its knobs stay as they were (only a
                    // world's host and ops tweak, with Msg::Tweak)
                    let o = old.clone();
                    let id = o.id.clone();
                    self.list.insert(id.clone(), o);
                    return id;
                }
                c.id = format!("{}-{}", c.id, match &c.origin { Origin::Code(code) => code.to_lowercase(), _ => "friend".into() });
            }
        }
        let id = c.id.clone();
        self.list.insert(id.clone(), c);
        id
    }
}

/// Opens a web page in the system's browser.
pub fn open_link(url: &str) {
    // tests press the buttons too, and nothing should open on the desktop
    if cfg!(test) || !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let (cmd, args): (&str, Vec<&str>) = if cfg!(target_os = "windows") {
        ("cmd", vec!["/C", "start", "", url])
    } else if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else {
        ("xdg-open", vec![url])
    };
    let _ = std::process::Command::new(cmd).args(args).spawn();
}

/// Opens a folder in the system's file manager.
pub fn open_folder(dir: &Path) {
    if cfg!(test) {
        return;
    }
    let cmd = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}

#[cfg(test)]
mod rescan_tests {
    use super::*;

    #[test]
    fn a_folder_that_arrives_after_the_game_started_is_found_once() {
        let dir = std::env::temp_dir().join(format!("potluck-rescan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("toy_sack")).unwrap();
        std::fs::write(dir.join("toy_sack/potluck.toml"), "name = \"Toy sack\"\nkind = \"item\"\n").unwrap();
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        let mut lib = Library::default();
        assert_eq!(lib.rescan_in(&dir), 1, "the folder with a potluck.toml");
        let c = &lib.list["toy_sack"];
        assert_eq!((c.origin.clone(), c.manifest.name.as_str()), (Origin::Mine, "Toy sack"));
        assert_eq!(lib.rescan_in(&dir), 0, "found once, then left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod refresh_tests {
    use super::*;

    #[test]
    fn a_creation_edited_while_it_isnt_running_starts_as_it_is_on_disk() {
        let dir = std::env::temp_dir().join(format!("potluck-refresh-{}", std::process::id()));
        let thing = dir.join("half-written");
        std::fs::create_dir_all(&thing).unwrap();
        std::fs::write(thing.join("potluck.toml"), "name = \"Half\"\n").unwrap();
        std::fs::write(thing.join("main.luau"), "local x = (\n").unwrap();
        let mut lib = Library::default();
        assert_eq!(lib.rescan_in(&dir), 1);
        std::fs::write(thing.join("main.luau"), "local x = 1 -- finished\n").unwrap();
        assert!(lib.refresh("half-written"));
        assert_eq!(lib.list["half-written"].files["main.luau"], "local x = 1 -- finished\n");
        assert!(!lib.refresh("half-written"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
