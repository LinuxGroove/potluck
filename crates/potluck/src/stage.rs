//! `@potluck/stage`: what else a game makes its own besides the screen
//! (`hud`): where the camera stands, how the world looks, its music, what
//! players wear, how they move, and a title card. The host keeps what each
//! creation says of each player (`Stages`) and tells that player's game
//! what it comes to (`Stage`, `Msg::Stage`), which draws it (`view`, `tune`).
//!
//! What stays the player's own: nothing shakes, rolls or zooms, changes of
//! view and color are slow, and "Games may change the screen" turned off
//! keeps the camera and colors as Potluck's (`Settings::game_huds`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy::prelude::*;
use mlua::{Table, Value};
use serde::{Deserialize, Serialize};

use crate::script::bad;
use crate::skins::{Made, SkinId, FIELDS};

pub mod tune;
pub mod view;

/// Where the camera stands.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum View {
    /// The player's own choice of first person, behind or in front.
    #[default]
    Own,
    First,
    Behind,
    Shoulder,
    Top,
    Side,
    Fixed,
}

pub const VIEWS: &[(&str, View)] = &[("first", View::First), ("behind", View::Behind), ("shoulder", View::Shoulder), ("top", View::Top), ("side", View::Side), ("fixed", View::Fixed)];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Camera {
    pub view: View,
    /// Blocks from the player.
    pub distance: f32,
    /// How far over their feet it looks at them from (behind, shoulder,
    /// side), and where it looks (fixed).
    pub height: f32,
    /// The way it looks, in radians, as a creature's `facing` (top, side).
    pub facing: f32,
    /// How steeply a top view looks down, in radians: a quarter turn is
    /// straight down.
    pub tilt: f32,
    pub at: Option<[f32; 3]>,
    pub look: Option<[f32; 3]>,
    /// A side view's player walks only along the picture.
    pub lane: bool,
    /// Seconds a change of view takes.
    pub blend: f32,
}

impl Camera {
    /// The player walks as the picture faces, not as they do.
    pub fn steers(&self) -> bool {
        matches!(self.view, View::Top | View::Side | View::Fixed)
    }

    /// Which way up the picture is across the ground, for someone at `feet`.
    pub fn heading(&self, feet: Vec3) -> f32 {
        match (self.view, self.at) {
            (View::Fixed, Some(at)) => {
                let d = self.look.map_or(feet, Vec3::from_array) - Vec3::from_array(at);
                if Vec2::new(d.x, d.z).length() < 0.5 { self.facing } else { (-d.x).atan2(-d.z) }
            }
            _ => self.facing,
        }
    }

    pub fn shows_body(&self) -> bool {
        !matches!(self.view, View::Own | View::First)
    }
}

/// How the world looks, over the time of day and the weather.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Air {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sky: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizon: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fog: Option<[u8; 3]>,
    /// How far the fog lets anyone see, in blocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reach: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<[u8; 3]>,
    /// Cooler (-1) to warmer (1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warmth: Option<f32>,
    /// How rich the colors are: 1 as usual, 0 nearly gray, 2 at most.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<f32>,
    /// Darker (-1) to brighter (1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bright: Option<f32>,
    /// The time of day the sky shows, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<f32>,
}

/// A tune and which of its parts play.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Music {
    /// "creation/name", or "" for quiet.
    pub tune: String,
    /// None for all of them.
    #[serde(default)]
    pub parts: Option<Vec<String>>,
    pub volume: f32,
}

/// A uniform or a costume: over the player's own look, or a whole one.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Dress {
    /// A look maker's code.
    pub look: String,
    /// Colors by the maker's row.
    pub colors: BTreeMap<usize, [u8; 3]>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Moves {
    pub speed: f32,
    pub jump: f32,
    pub gravity: f32,
    /// Jumps before landing.
    pub jumps: u8,
    pub fly: bool,
}

impl Default for Moves {
    fn default() -> Self {
        Moves { speed: 1.0, jump: 1.0, gravity: 1.0, jumps: 1, fly: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Card {
    pub title: String,
    pub line: String,
    pub color: [u8; 3],
    pub seconds: f32,
    /// Counts up, so the same words can come twice.
    pub n: u32,
}

/// All of it for one player, as their game hears it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Stage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub air: Option<Air>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub music: Option<Music>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dress: Option<Dress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moves: Option<Moves>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
}

impl Stage {
    fn over(&mut self, s: &Stage) {
        macro_rules! take { ($($f:ident),*) => { $(if s.$f.is_some() { self.$f = s.$f.clone(); })* } }
        take!(camera, air, music, dress, moves, card);
    }

    /// Kept to what a game may ask, whoever sent it.
    pub fn tidy(mut self) -> Stage {
        fn within(n: &mut f32, lo: f32, hi: f32, usual: f32) {
            *n = if n.is_finite() { n.clamp(lo, hi) } else { usual };
        }
        if let Some(c) = &mut self.camera {
            within(&mut c.distance, 2.0, 40.0, 6.0);
            within(&mut c.height, -8.0, 40.0, 1.6);
            within(&mut c.facing, -10.0, 10.0, 0.0);
            within(&mut c.tilt, 0.3, 1.55, 1.1);
            within(&mut c.blend, 0.4, 5.0, 1.2);
            for p in [&mut c.at, &mut c.look] {
                *p = p.filter(|p| p.iter().all(|n| n.is_finite()));
            }
        }
        if let Some(a) = &mut self.air {
            a.reach.iter_mut().for_each(|n| within(n, 16.0, 520.0, 520.0));
            a.warmth.iter_mut().for_each(|n| within(n, -1.0, 1.0, 0.0));
            a.color.iter_mut().for_each(|n| within(n, 0.0, 2.0, 1.0));
            a.bright.iter_mut().for_each(|n| within(n, -1.0, 1.0, 0.0));
            a.time.iter_mut().for_each(|n| within(n, 0.0, 1.0, 0.5));
        }
        if let Some(m) = &mut self.music {
            within(&mut m.volume, 0.0, 1.0, 1.0);
        }
        if let Some(m) = &mut self.moves {
            within(&mut m.speed, 0.25, 3.0, 1.0);
            within(&mut m.jump, 0.0, 3.0, 1.0);
            within(&mut m.gravity, 0.2, 3.0, 1.0);
            m.jumps = m.jumps.clamp(1, 5);
        }
        if let Some(c) = &mut self.card {
            within(&mut c.seconds, 1.0, 8.0, 3.0);
            c.title = c.title.chars().take(40).collect();
            c.line = c.line.chars().take(80).collect();
        }
        self
    }

    /// As a creation's tests read it, in the module's own words.
    pub fn to_lua(&self, lua: &mlua::Lua) -> mlua::Result<Table> {
        let t = lua.create_table()?;
        for (key, v) in [
            ("camera", serde_json::to_value(&self.camera)),
            ("world", serde_json::to_value(&self.air)),
            ("music", serde_json::to_value(&self.music)),
            ("dress", Ok(self.dress.as_ref().map(|d| {
                let mut o = serde_json::Map::from_iter([("look".to_string(), d.look.clone().into())]);
                for (key, label) in CLOTHES {
                    if let Some(c) = FIELDS.iter().position(|f| f.label == *label).and_then(|r| d.colors.get(&r)) {
                        o.insert(key.to_string(), format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]).into());
                    }
                }
                serde_json::Value::Object(o)
            }).unwrap_or_default())),
            ("moves", serde_json::to_value(&self.moves)),
            ("title", serde_json::to_value(self.card.as_ref().map(|c| (&c.title, &c.line)).map(|(t, l)| BTreeMap::from([("title", t), ("line", l)])))),
        ] {
            t.set(key, crate::script::from_json(lua, &v.unwrap_or_default())?)?;
        }
        Ok(t)
    }

    pub fn moves(&self) -> Moves {
        self.moves.clone().unwrap_or_default()
    }
}

impl Dress {
    /// What a player who wears `own` wears instead.
    pub fn over(&self, own: &SkinId) -> SkinId {
        let mut made = Made::parse(&self.look).or_else(|| Made::parse(&own.id)).or_else(|| crate::skins::LOOKS.iter().find(|l| l.key == own.id).map(|l| l.made)).unwrap_or_default();
        for (row, rgb) in &self.colors {
            if *row < FIELDS.len() {
                made.set_custom(*row, *rgb);
            }
        }
        SkinId::builtin(&made.code())
    }
}

/// A push a creation gives a player: how fast, each way.
pub type Push = (u32, [f32; 3]);
pub const PUSH_MOST: f32 = 40.0;

/// What creations said, on the host.
#[derive(Default)]
pub struct Stages {
    /// By creation and player, with when it was said: the latest counts.
    said: BTreeMap<(String, u32), (u64, Stage)>,
    clock: u64,
    cards: u32,
    changed: BTreeSet<u32>,
    pub pushes: Vec<Push>,
}

impl Stages {
    fn set(&mut self, creation: &str, pid: u32, change: impl FnOnce(&mut Stage)) {
        self.clock += 1;
        let e = self.said.entry((creation.into(), pid)).or_default();
        let before = e.1.clone();
        change(&mut e.1);
        e.1 = std::mem::take(&mut e.1).tidy();
        if e.1 != before {
            e.0 = self.clock;
            self.changed.insert(pid);
        }
        if e.1 == Stage::default() {
            self.said.remove(&(creation.into(), pid));
        }
    }

    pub fn of(&self, pid: u32) -> Stage {
        let mut all: Vec<&(u64, Stage)> = self.said.iter().filter(|(k, _)| k.1 == pid).map(|(_, v)| v).collect();
        all.sort_by_key(|v| v.0);
        let mut s = Stage::default();
        all.iter().for_each(|v| s.over(&v.1));
        s
    }

    pub fn changes(&mut self) -> Vec<(u32, Stage)> {
        std::mem::take(&mut self.changed).into_iter().map(|p| (p, self.of(p))).collect()
    }

    /// Someone who's arrived hears theirs, plain or not.
    pub fn tell(&mut self, pid: u32) {
        self.changed.insert(pid);
    }

    pub fn forget_creation(&mut self, id: &str) {
        self.changed.extend(self.said.keys().filter(|k| k.0 == id).map(|k| k.1));
        self.said.retain(|k, _| k.0 != id);
    }

    pub fn forget_player(&mut self, pid: u32) {
        self.said.retain(|k, _| k.1 != pid);
        self.changed.remove(&pid);
        self.pushes.retain(|p| p.0 != pid);
    }

    pub fn clear(&mut self) {
        let here: Vec<u32> = self.said.keys().map(|k| k.1).collect();
        self.said.clear();
        self.changed.extend(here);
    }
}

// ---------- what creations call ----------

fn known(what: &str, t: &Table, keys: &[&str]) -> mlua::Result<()> {
    for p in t.pairs::<Value, Value>() {
        let k = p?.0.to_string()?;
        if !keys.contains(&k.as_str()) {
            return Err(bad(format!("{what}: there's no \"{k}\" (there's {})", keys.join(", "))));
        }
    }
    Ok(())
}

fn number(what: &str, t: &Table, key: &str) -> mlua::Result<Option<f32>> {
    match t.get::<Value>(key)? {
        Value::Nil => Ok(None),
        Value::Integer(n) => Ok(Some(n as f32)),
        Value::Number(n) if n.is_finite() => Ok(Some(n as f32)),
        _ => Err(bad(format!("{what}: {key} is a number"))),
    }
}

fn color(what: &str, t: &Table, key: &str) -> mlua::Result<Option<[u8; 3]>> {
    match t.get::<Option<String>>(key)? {
        None => Ok(None),
        Some(s) => potluck_hud::color(&s).map(|c| Some([c[0], c[1], c[2]])).ok_or_else(|| bad(format!("{what}: {key} is a color like \"#ffcc00\""))),
    }
}

fn spot(what: &str, t: &Table, key: &str) -> mlua::Result<Option<[f32; 3]>> {
    match t.get::<Value>(key)? {
        Value::Nil => Ok(None),
        v => crate::script::vec_of(&v).filter(|v| v.is_finite()).map(|v| Some(v.to_array())).ok_or_else(|| bad(format!("{what}: {key} is a position"))),
    }
}

fn camera_of(t: &Table) -> mlua::Result<Camera> {
    let what = "stage.camera";
    known(what, t, &["view", "distance", "height", "facing", "tilt", "at", "look", "lane", "blend"])?;
    let name: String = t.get::<Option<String>>("view")?.unwrap_or_default();
    let view = VIEWS.iter().find(|v| v.0 == name).map(|v| v.1).ok_or_else(|| bad(format!("{what}: view is one of {}", VIEWS.iter().map(|v| v.0).collect::<Vec<_>>().join(", "))))?;
    let usual = match view {
        View::Top => 16.0,
        View::Side => 12.0,
        View::Shoulder => 3.0,
        _ => 5.0,
    };
    let at = spot(what, t, "at")?;
    if view == View::Fixed && at.is_none() {
        return Err(bad("stage.camera: a fixed view needs at, where the camera stands"));
    }
    Ok(Camera {
        view,
        distance: number(what, t, "distance")?.unwrap_or(usual),
        height: number(what, t, "height")?.unwrap_or(1.6),
        facing: number(what, t, "facing")?.unwrap_or(0.0),
        tilt: number(what, t, "tilt")?.unwrap_or(1.1),
        at,
        look: spot(what, t, "look")?,
        lane: t.get::<Option<bool>>("lane")?.unwrap_or(false),
        blend: number(what, t, "blend")?.unwrap_or(1.2),
    })
}

fn air_of(t: &Table) -> mlua::Result<Air> {
    let what = "stage.world";
    known(what, t, &["sky", "horizon", "fog", "reach", "light", "warmth", "color", "bright", "time"])?;
    Ok(Air {
        sky: color(what, t, "sky")?,
        horizon: color(what, t, "horizon")?,
        fog: color(what, t, "fog")?,
        reach: number(what, t, "reach")?,
        light: color(what, t, "light")?,
        warmth: number(what, t, "warmth")?,
        color: number(what, t, "color")?,
        bright: number(what, t, "bright")?,
        time: number(what, t, "time")?,
    })
}

/// The look maker's rows a uniform may color, by the names creations use.
pub const CLOTHES: &[(&str, &str)] = &[("top", "Top color"), ("trim", "Trim"), ("pants", "Pants"), ("shoes", "Shoe color"), ("hair", "Hair color")];

fn dress_of(t: &Table) -> mlua::Result<Dress> {
    let what = "stage.dress";
    let mut keys = vec!["look"];
    keys.extend(CLOTHES.iter().map(|c| c.0));
    known(what, t, &keys)?;
    let look: String = t.get::<Option<String>>("look")?.unwrap_or_default();
    if !look.is_empty() && Made::parse(&look).is_none() {
        return Err(bad("stage.dress: look is a look's code, like the one under Settings, Your look, Make your own (m1-...)"));
    }
    let mut colors = BTreeMap::new();
    for (key, label) in CLOTHES {
        if let (Some(c), Some(row)) = (color(what, t, key)?, FIELDS.iter().position(|f| f.label == *label)) {
            colors.insert(row, c);
        }
    }
    Ok(Dress { look, colors })
}

/// Which players a call is for: one, or everyone here.
fn players(v: &Value, here: impl Fn() -> Vec<u32>) -> mlua::Result<Vec<u32>> {
    match v {
        Value::Nil => Ok(here()),
        v => Ok(vec![crate::script::pid_of(v)?]),
    }
}

/// The module's functions. `clean` hides words chat would.
pub fn bind(lua: &mlua::Lua, shared: &Arc<std::sync::Mutex<crate::script::GameShared>>, creation: &str, tunes: &BTreeMap<String, potluck_hud::tunes::Tune>) -> mlua::Result<Table> {
    let stage = lua.create_table()?;
    // nil gives the thing back; a table sets it
    macro_rules! part {
        ($name:literal, $field:ident, $read:expr) => {{
            let (sh, me) = (shared.clone(), creation.to_string());
            stage.set(
                $name,
                lua.create_function(move |_, (player, t): (Value, Option<Table>)| {
                    let new = t.map(|t| $read(&t)).transpose()?;
                    let mut sh = sh.lock().unwrap();
                    let here: Vec<u32> = sh.names.keys().copied().collect();
                    for pid in players(&player, || here.clone())? {
                        if here.contains(&pid) {
                            sh.stages.set(&me, pid, |s| s.$field = new.clone());
                        }
                    }
                    Ok(())
                })?,
            )?;
        }};
    }
    part!("camera", camera, camera_of);
    part!("world", air, air_of);
    part!("dress", dress, dress_of);
    part!("moves", moves, |t: &Table| -> mlua::Result<Moves> {
        let what = "stage.moves";
        known(what, t, &["speed", "jump", "gravity", "jumps", "fly"])?;
        Ok(Moves {
            speed: number(what, t, "speed")?.unwrap_or(1.0),
            jump: number(what, t, "jump")?.unwrap_or(1.0),
            gravity: number(what, t, "gravity")?.unwrap_or(1.0),
            jumps: number(what, t, "jumps")?.unwrap_or(1.0).clamp(1.0, 5.0) as u8,
            fly: t.get::<Option<bool>>("fly")?.unwrap_or(false),
        })
    });
    let (sh, me, parts) = (shared.clone(), creation.to_string(), tunes.iter().map(|(n, t)| (n.clone(), t.parts.keys().cloned().collect::<Vec<_>>())).collect::<BTreeMap<_, _>>());
    stage.set(
        "music",
        lua.create_function(move |_, (player, tune, opts): (Value, Option<String>, Option<Table>)| {
            let new = match tune {
                None => None,
                Some(n) if n.is_empty() => Some(Music { volume: 1.0, ..default() }),
                Some(n) => {
                    let Some(has) = parts.get(&n) else {
                        return Err(bad(format!("stage.music: there's no tune called \"{n}\" (make one in potluck.toml as [tunes.{n}])")));
                    };
                    let mut m = Music { tune: format!("{me}/{n}"), parts: None, volume: 1.0 };
                    if let Some(o) = &opts {
                        known("stage.music", o, &["parts", "volume"])?;
                        m.volume = number("stage.music", o, "volume")?.unwrap_or(1.0);
                        m.parts = o.get::<Option<Vec<String>>>("parts")?;
                        if let Some(p) = m.parts.iter().flatten().find(|p| !has.contains(p)) {
                            return Err(bad(format!("stage.music: \"{n}\" has no part called \"{p}\" (it has {})", has.join(", "))));
                        }
                    }
                    Some(m)
                }
            };
            let mut sh = sh.lock().unwrap();
            let here: Vec<u32> = sh.names.keys().copied().collect();
            for pid in players(&player, || here.clone())? {
                if here.contains(&pid) {
                    sh.stages.set(&me, pid, |s| s.music = new.clone());
                }
            }
            Ok(())
        })?,
    )?;
    let (sh, me) = (shared.clone(), creation.to_string());
    stage.set(
        "title",
        lua.create_function(move |_, (player, title, opts): (Value, String, Option<Table>)| {
            let mut c = Card { title: title.split_whitespace().collect::<Vec<_>>().join(" "), color: [255, 255, 255], seconds: 3.0, ..default() };
            if let Some(o) = &opts {
                known("stage.title", o, &["line", "color", "seconds"])?;
                c.line = o.get::<Option<String>>("line")?.unwrap_or_default();
                c.color = color("stage.title", o, "color")?.unwrap_or(c.color);
                c.seconds = number("stage.title", o, "seconds")?.unwrap_or(3.0);
            }
            let mut sh = sh.lock().unwrap();
            let here: Vec<u32> = sh.names.keys().copied().collect();
            sh.stages.cards = sh.stages.cards.wrapping_add(1);
            c.n = sh.stages.cards;
            for pid in players(&player, || here.clone())? {
                if here.contains(&pid) {
                    sh.stages.set(&me, pid, |s| s.card = Some(c.clone()));
                }
            }
            Ok(())
        })?,
    )?;
    let sh = shared.clone();
    stage.set(
        "push",
        lua.create_function(move |_, (player, way): (Value, Value)| {
            let pid = crate::script::pid_of(&player)?;
            let way = crate::script::vec_of(&way).filter(|v| v.is_finite()).ok_or_else(|| bad("stage.push takes a player and how fast to push them each way, like {x = 0, y = 12, z = 0}"))?;
            let mut sh = sh.lock().unwrap();
            if sh.names.contains_key(&pid) && sh.stages.pushes.len() < 256 {
                sh.stages.pushes.push((pid, way.clamp_length_max(PUSH_MOST).to_array()));
            }
            Ok(())
        })?,
    )?;
    Ok(stage)
}

#[cfg(test)]
mod tests;
