//! A kept world's settings, as the `world.toml` in its folder: what the
//! new-world screen asks and the Change page edits, written out with a
//! comment on every setting so a player can read it, change it with any
//! text editor before the world starts (or between plays) and be told
//! plainly what's wrong with it. The game writes the file from the
//! settings and reads it back when the world is played, so the two never
//! disagree: the file wins, and the settings follow it.
//!
//! The settings, in the file's own words:
//!
//! - top: `name`, `seed` (a number or any words; a world with blocks saved
//!   keeps its seed)
//! - `[game]`: `mode` ("player" for each player's own, "survival" or
//!   "creative"), `locked` (keep everyone in that mode), `difficulty`
//!   (peaceful, gentle, normal, hard), `cheats`, `creation_developers`, `keep_inventory`
//! - `[rules]`: `fire_spreads`, `mob_griefing`, `pvp`, `guests_bring`
//! - `[time]`: `cycle` (the day goes by) and `start` (a time to begin at,
//!   or to hold still when there's no cycle)
//! - `[start]`: `biome`, where new players begin
//! - `[functions]` and `[commands.NAME]`: what the world has of its own
//!   (`commands::own`), with its files in `functions/`
//! - `[creations]`: `enable` (player creations that run here from the
//!   start) and `disable` (creations that never run here)
//!
//! A shared world's `world.toml` on the market is a different thing
//! (`worlds::Plan`); the market's copy is never read from a folder.

use serde::{Deserialize, Serialize};

use crate::script::{Danger, WorldRules};
use crate::world::wild::Biome;

/// The file's name in a world's folder.
pub const FILE: &str = "world.toml";

/// The longest a world's name can be.
pub const LONGEST_NAME: usize = 32;

/// The places a new player can begin, as the file writes them and as
/// players read them: (id, label, the land it means; none for the Green).
pub const BIOMES: &[(&str, &str, Option<Biome>)] = &[
    ("green", "The Green", None),
    ("meadow", "Meadows", Some(Biome::Meadow)),
    ("forest", "Forest", Some(Biome::Forest)),
    ("birchwood", "Birch woods", Some(Biome::Birchwood)),
    ("pinewood", "Pine woods", Some(Biome::Pinewood)),
    ("snowfield", "Snowfields", Some(Biome::Snowfield)),
    ("desert", "Desert", Some(Biome::Desert)),
    ("savanna", "Dry grassland", Some(Biome::Savanna)),
    ("marsh", "Marsh", Some(Biome::Marsh)),
    ("swamp", "Swamp", Some(Biome::Swamp)),
    ("mountain", "Mountains", Some(Biome::Mountain)),
    ("maplewood", "Maple woods", Some(Biome::Maplewood)),
    ("redwoods", "Redwoods", Some(Biome::Redwoods)),
    ("badlands", "Badlands", Some(Biome::Badlands)),
    ("flower-fields", "Flower fields", Some(Biome::FlowerFields)),
    ("heath", "Heath", Some(Biome::Heath)),
    ("rainforest", "Rainforest", Some(Biome::Rainforest)),
    ("blossom-grove", "Blossom groves", Some(Biome::BlossomGrove)),
    ("beach", "Beach", Some(Biome::Beach)),
];

/// The modes a world can start players in.
pub const MODES: &[&str] = &["player", "survival", "creative"];

/// A seed in the file: a number, or any words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum SeedValue {
    Number(i64),
    Words(String),
}

fn seed_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match SeedValue::deserialize(d)? {
        SeedValue::Number(n) => n.to_string(),
        SeedValue::Words(w) => w,
    })
}

/// What kind of play a world is for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameSection {
    pub mode: String,
    pub locked: bool,
    pub difficulty: String,
    pub cheats: bool,
    /// Whoever made a creation that runs here has commands for what's its own.
    pub creation_developers: bool,
    pub keep_inventory: bool,
    /// What every new player gets once, the first time they join in survival:
    /// item names with an optional count ("Wooden axe", "Bread 4"). Empty: nothing.
    pub starting_kit: Vec<String>,
}

impl Default for GameSection {
    fn default() -> Self {
        Self { mode: "player".into(), locked: false, difficulty: "gentle".into(), cheats: true, creation_developers: true, keep_inventory: false, starting_kit: vec![] }
    }
}

/// What the world allows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RuleSection {
    pub fire_spreads: bool,
    pub mob_griefing: bool,
    pub pvp: bool,
    pub guests_bring: bool,
}

impl Default for RuleSection {
    fn default() -> Self {
        Self { fire_spreads: true, mob_griefing: true, pvp: false, guests_bring: false }
    }
}

/// The day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimeSection {
    pub cycle: bool,
    pub start: String,
}

impl Default for TimeSection {
    fn default() -> Self {
        Self { cycle: true, start: String::new() }
    }
}

/// Where players begin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StartSection {
    pub biome: String,
}

impl Default for StartSection {
    fn default() -> Self {
        Self { biome: "green".into() }
    }
}

/// Which creations run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CreationSection {
    pub enable: Vec<String>,
    pub disable: Vec<String>,
}

/// A kept world's settings, as `world.toml` holds them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorldConfig {
    pub name: String,
    /// Empty for a seed of its own, a number, or any words.
    #[serde(deserialize_with = "seed_text")]
    pub seed: String,
    pub game: GameSection,
    pub rules: RuleSection,
    pub time: TimeSection,
    pub start: StartSection,
    pub creations: CreationSection,
    /// Its functions that run by themselves, and commands of its own.
    pub functions: potluck_commands::functions::ByItself,
    pub commands: std::collections::BTreeMap<String, potluck_commands::made::Declared>,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self { name: String::new(), seed: String::new(), game: GameSection::default(), rules: RuleSection::default(), time: TimeSection::default(), start: StartSection::default(), creations: CreationSection::default(), functions: Default::default(), commands: Default::default() }
    }
}

/// A seed from what a player typed: a number as it is, anything else as a
/// number made of its letters (the same words, the same world), and
/// nothing as none.
pub fn seed_of(text: &str) -> Option<u32> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(n) = t.parse::<i64>() {
        return Some(n as u32);
    }
    // the word "void" is a world with no land at all, as a mini game's has
    if t.eq_ignore_ascii_case("void") {
        return Some(crate::world::VOID_SEED);
    }
    // FNV-1a, so the same words are always the same world
    let mut h: u32 = 0x811c_9dc5;
    for b in t.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    Some(h)
}

/// The starting mode a `mode` word means: none for each player's own.
pub fn mode_of(word: &str) -> Option<Option<bool>> {
    match word {
        "player" => Some(None),
        "survival" => Some(Some(true)),
        "creative" => Some(Some(false)),
        _ => None,
    }
}

fn mode_word(mode: Option<bool>) -> &'static str {
    match mode {
        None => "player",
        Some(true) => "survival",
        Some(false) => "creative",
    }
}

/// A danger by the name the file uses.
pub fn danger_of(word: &str) -> Option<Danger> {
    Danger::ALL.iter().copied().find(|d| d.as_str() == word)
}

/// The land a `biome` word means: none for the Green; `Err` when it's not
/// a place.
pub fn biome_of(word: &str) -> Result<Option<Biome>, String> {
    BIOMES.iter().find(|(id, ..)| *id == word).map(|(.., b)| *b).ok_or_else(|| format!("start.biome: \"{word}\" isn't a place to begin ({})", BIOMES.iter().map(|b| b.0).collect::<Vec<_>>().join(", ")))
}

/// What a place is called on the new-world screen.
pub fn biome_label(word: &str) -> &'static str {
    BIOMES.iter().find(|(id, ..)| *id == word).map(|b| b.1).unwrap_or("The Green")
}

/// The place after this one in the list, round to the first.
pub fn next_biome(word: &str) -> &'static str {
    let at = BIOMES.iter().position(|(id, ..)| *id == word).unwrap_or(0);
    BIOMES[(at + 1) % BIOMES.len()].0
}

/// The times of day to begin at, as the new-world screen turns through
/// them (each one `commands::time_named` knows).
pub const TIMES: &[(&str, &str)] = &[("", "As the world has it"), ("sunrise", "Sunrise"), ("day", "Morning"), ("noon", "Noon"), ("sunset", "Sunset"), ("night", "Night"), ("midnight", "Midnight")];

/// The time after this one, round to the first.
pub fn next_time(word: &str) -> &'static str {
    let at = TIMES.iter().position(|(id, _)| *id == word).unwrap_or(0);
    TIMES[(at + 1) % TIMES.len()].0
}

/// What a time to begin at is called.
pub fn time_label(word: &str) -> String {
    match TIMES.iter().find(|(id, _)| *id == word) {
        Some((_, label)) => (*label).to_string(),
        None => word.to_string(),
    }
}

/// The clock a `start` time means (0 midnight, 0.5 noon).
pub fn clock_of(word: &str) -> Option<f32> {
    crate::commands::time_named(word)
}

impl WorldConfig {
    /// Checks everything the settings say, in words that point at the line
    /// to change.
    pub fn check(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("name: a world needs a name".into());
        }
        if name.chars().count() > LONGEST_NAME {
            return Err(format!("name: at most {LONGEST_NAME} letters"));
        }
        if name.chars().any(|c| c.is_control()) {
            return Err("name: no control characters".into());
        }
        if let Some(n) = self.seed.trim().parse::<i64>().ok() {
            if !(0..=u32::MAX as i64).contains(&n) {
                return Err(format!("seed: {n} is out of range, use 0 to {} or any words", u32::MAX));
            }
        }
        if mode_of(&self.game.mode).is_none() {
            return Err(format!("game.mode: \"{}\" isn't a mode (player, survival, creative)", self.game.mode));
        }
        if self.game.locked && self.game.mode == "player" {
            return Err("game.locked: needs a mode to keep everyone in; set game.mode to survival or creative, or locked to false".into());
        }
        if danger_of(&self.game.difficulty).is_none() {
            return Err(format!("game.difficulty: \"{}\" isn't a difficulty (peaceful, gentle, normal, hard)", self.game.difficulty));
        }
        biome_of(&self.start.biome)?;
        let start = self.time.start.trim();
        if !start.is_empty() && clock_of(start).is_none() {
            return Err(format!("time.start: \"{start}\" isn't a time (sunrise, day, noon, sunset, night, midnight or a tick count, 6000 is noon)"));
        }
        for (key, list) in [("enable", &self.creations.enable), ("disable", &self.creations.disable)] {
            if let Some(bad) = list.iter().find(|c| c.trim().is_empty() || c.chars().any(|ch| ch.is_control())) {
                return Err(format!("creations.{key}: \"{bad}\" isn't a creation's name"));
            }
        }
        if let Some(c) = self.creations.enable.iter().find(|c| self.creations.disable.contains(c)) {
            return Err(format!("creations: \"{c}\" is in both enable and disable"));
        }
        crate::commands::own::check_words(&self.functions, &self.commands, FILE)
    }

    /// Checks the creations named exist: `own` are the player's own
    /// creations' ids and `all` every creation's.
    pub fn check_creations(&self, own: &[String], all: &[String]) -> Result<(), String> {
        if let Some(c) = self.creations.enable.iter().find(|c| !own.contains(c)) {
            let mine = if own.is_empty() { "you have none of your own yet".to_string() } else { format!("yours are {}", own.join(", ")) };
            return Err(format!("creations.enable: no creation of yours called \"{c}\" ({mine})"));
        }
        if let Some(c) = self.creations.disable.iter().find(|c| !all.contains(c)) {
            return Err(format!("creations.disable: no creation called \"{c}\""));
        }
        Ok(())
    }

    /// The rules, as creations read them.
    pub fn world_rules(&self) -> WorldRules {
        WorldRules { fire_spreads: self.rules.fire_spreads, mob_griefing: self.rules.mob_griefing, pvp: self.rules.pvp, guests_bring: self.rules.guests_bring, keep_inventory: self.game.keep_inventory }
    }

    /// Reads a `world.toml`'s text, with the line a mistake is on.
    pub fn parse(text: &str) -> Result<WorldConfig, String> {
        let cfg: WorldConfig = toml::from_str(text).map_err(|e| {
            let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            match line {
                Some(l) => format!("{FILE}, line {l} (\"{}\"): {}", text.lines().nth(l - 1).unwrap_or("").trim(), e.message()),
                None => format!("{FILE}: {}", e.message()),
            }
        })?;
        cfg.check().map_err(|e| format!("{FILE}: {e}"))?;
        Ok(cfg)
    }

    /// The file's text: every setting, each with what it does.
    pub fn render(&self) -> String {
        let q = |s: &str| format!("{:?}", s);
        let list = |v: &[String]| format!("[{}]", v.iter().map(|s| q(s)).collect::<Vec<_>>().join(", "));
        let seed = match self.seed.trim().parse::<i64>() {
            Ok(n) => n.to_string(),
            Err(_) => q(self.seed.trim()),
        };
        let mut t = String::new();
        t.push_str("# This world's settings. The game writes this file from the world's settings\n");
        t.push_str("# and reads it again when you play the world, so you can change anything here\n");
        t.push_str("# with a text editor while the world isn't open. If something's wrong, the game\n");
        t.push_str("# says which line. (Settings you change in the game are written back here;\n");
        t.push_str("# your own comments aren't kept.)\n\n");
        t.push_str("# What the list of worlds calls it, 32 letters at most.\n");
        t.push_str(&format!("name = {}\n\n", q(self.name.trim())));
        t.push_str("# The seed makes the land: a number, or any words (the same words always make\n");
        t.push_str("# the same land). Once a world has been played its seed can't change.\n");
        t.push_str(&format!("seed = {seed}\n\n"));
        t.push_str("[game]\n");
        t.push_str("# Who plays in what: \"player\" (each player's own choice), \"survival\" or\n# \"creative\". New players begin in it.\n");
        t.push_str(&format!("mode = {}\n", q(&self.game.mode)));
        t.push_str("# Keep everyone in that mode; only ops can change it. Needs a mode above.\n");
        t.push_str(&format!("locked = {}\n", self.game.locked));
        t.push_str("# \"peaceful\" (no hostile creatures), \"gentle\", \"normal\" or \"hard\". On normal\n# and hard, players who fall leave what they carry where they fell.\n");
        t.push_str(&format!("difficulty = {}\n", q(&self.game.difficulty)));
        t.push_str("# Ops (and you, in your own world) can use /gamemode, /tp, /time, /weather,\n# /give and the other commands that change the game. Off, nobody can.\n");
        t.push_str(&format!("cheats = {}\n", self.game.cheats));
        t.push_str("# Whoever made a creation that runs here can use commands on what belongs to it:\n# its creatures, its things, and the blocks in its own areas. Needs cheats.\n");
        t.push_str(&format!("creation_developers = {}\n", self.game.creation_developers));
        t.push_str("# Players keep what they carry when they fall, whatever the difficulty.\n");
        t.push_str(&format!("keep_inventory = {}\n", self.game.keep_inventory));
        t.push_str("# Every new player gets these once, the first time they join in survival (an op's\n# /kit gives them again). Item names with an optional count; none, no kit.\n");
        t.push_str(&format!("starting_kit = [{}]\n\n", self.game.starting_kit.iter().map(|k| q(k)).collect::<Vec<_>>().join(", ")));
        t.push_str("[rules]\n");
        t.push_str("# Fire spreads to what burns beside it.\n");
        t.push_str(&format!("fire_spreads = {}\n", self.rules.fire_spreads));
        t.push_str("# Creatures change the world: embers that start fires.\n");
        t.push_str(&format!("mob_griefing = {}\n", self.rules.mob_griefing));
        t.push_str("# Players can hurt each other, by hand, with weapons and with what they shoot.\n");
        t.push_str(&format!("pvp = {}\n", self.rules.pvp));
        t.push_str("# Collaborative mode: friends who join may bring their own creations and\n# tweak the ones running. Off, only you decide what runs.\n");
        t.push_str(&format!("guests_bring = {}\n\n", self.rules.guests_bring));
        t.push_str("[time]\n");
        t.push_str("# The day goes by. Off, the sun stays where `start` puts it.\n");
        t.push_str(&format!("cycle = {}\n", self.time.cycle));
        t.push_str("# The time of day to begin at: sunrise, day, noon, sunset, night, midnight or\n# a tick count (6000 is noon). Empty: the world's own. Without a day cycle it's\n# the time every play.\n");
        t.push_str(&format!("start = {}\n\n", q(self.time.start.trim())));
        t.push_str("[start]\n");
        let places = BIOMES.iter().map(|b| b.0).collect::<Vec<_>>().join(", ");
        t.push_str(&format!("# Where new players begin: the Green, or the nearest land of a kind. One of\n# {}.\n", wrap(&places, 76)));
        t.push_str(&format!("biome = {}\n\n", q(&self.start.biome)));
        t.push_str("[creations]\n");
        t.push_str("# Creations of your own that run in this world from the start, by name as the\n# Creations sheet lists them.\n");
        t.push_str(&format!("enable = {}\n", list(&self.creations.enable)));
        t.push_str("# Creations that never run here, the base game's too, by name. They\n# stay off however the world is played.\n");
        t.push_str(&format!("disable = {}\n", list(&self.creations.disable)));
        t.push_str(&crate::commands::own::render(&self.functions, &self.commands));
        t
    }
}

/// Text broken into lines that go on a `# ` comment.
fn wrap(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut line = 0;
    for w in text.split(' ') {
        if line + w.len() + 1 > width && line > 0 {
            out.push_str("\n# ");
            line = 0;
        }
        if line > 0 {
            out.push(' ');
            line += 1;
        }
        out.push_str(w);
        line += w.len();
    }
    out
}

impl crate::worlds::Kept {
    /// The settings the world has now, as the file holds them.
    pub fn config(&self) -> WorldConfig {
        WorldConfig {
            name: self.name.clone(),
            seed: self.seed.to_string(),
            game: GameSection {
                mode: mode_word(self.mode.or(self.start_mode)).into(),
                locked: self.mode.is_some(),
                difficulty: self.danger.as_str().into(),
                cheats: self.cheats,
                creation_developers: self.makers,
                keep_inventory: self.rules.keep_inventory,
                starting_kit: self.kit.clone(),
            },
            rules: RuleSection { fire_spreads: self.rules.fire_spreads, mob_griefing: self.rules.mob_griefing, pvp: self.rules.pvp, guests_bring: self.rules.guests_bring },
            time: TimeSection { cycle: self.daylight, start: self.time_start.clone() },
            start: StartSection { biome: if self.start_biome.is_empty() { "green".into() } else { self.start_biome.clone() } },
            creations: CreationSection { enable: self.enable.clone(), disable: self.disable.clone() },
            functions: self.functions.clone(),
            commands: self.commands.clone(),
        }
    }

    /// Takes the settings a file or screen says (already checked). The seed
    /// changes only when the settings give one.
    pub fn take(&mut self, cfg: &WorldConfig) {
        self.name = cfg.name.trim().chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
        if let Some(seed) = seed_of(&cfg.seed) {
            self.seed = seed;
        }
        let mode = mode_of(&cfg.game.mode).flatten();
        self.start_mode = mode;
        self.mode = if cfg.game.locked { mode } else { None };
        self.danger = danger_of(&cfg.game.difficulty).unwrap_or_default();
        self.cheats = cfg.game.cheats;
        self.makers = cfg.game.creation_developers;
        self.kit = cfg.game.starting_kit.clone();
        self.rules = cfg.world_rules();
        self.daylight = cfg.time.cycle;
        self.time_start = cfg.time.start.trim().to_string();
        self.start_biome = if cfg.start.biome == "green" { String::new() } else { cfg.start.biome.clone() };
        self.enable = cfg.creations.enable.clone();
        self.disable = cfg.creations.disable.clone();
        self.functions = cfg.functions.clone();
        self.commands = cfg.commands.clone();
    }
}

/// The nearest land of a kind to the island, as a spot to stand: rings of
/// places further and further out, the first whose land (and the land
/// round it, so it isn't an edge) is the one asked for and stands above
/// the sea.
pub fn find_start(seed: u32, biome: Biome) -> Option<(f32, f32)> {
    let ok = |x: f32, z: f32| crate::world::biome(seed, x, z) == biome && crate::world::height(seed, x, z) > crate::world::SEA as f32 + 0.3;
    let (cx, cz) = (crate::world::GREEN.x, crate::world::GREEN.z);
    // roomy ground first; a narrow kind (a beach) takes what there is
    for margin in [24.0_f32, 8.0, 0.0] {
        let mut r = 300.0_f32;
        while r < 9000.0 {
            let steps = ((r * std::f32::consts::TAU) / 60.0).ceil() as usize;
            for i in 0..steps {
                let a = i as f32 / steps as f32 * std::f32::consts::TAU;
                let (x, z) = (cx + r * a.cos(), cz + r * a.sin());
                if [(0.0, 0.0), (margin, 0.0), (-margin, 0.0), (0.0, margin), (0.0, -margin)].iter().all(|(dx, dz)| ok(x + dx, z + dz)) {
                    return Some((x.floor() + 0.5, z.floor() + 0.5));
                }
            }
            r += 60.0;
        }
    }
    None
}
