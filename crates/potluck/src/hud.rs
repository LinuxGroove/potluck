//! Games with screens of their own (`[hud]` in potluck.toml and
//! `@potluck/hud`): which creation has the screen, which of Potluck's own
//! parts it leaves, the pieces and values it put there, and the screen of
//! its own that's open. The kinds of piece and the checks are in the
//! `potluck-hud` crate, which the market shares; `lua` is what creations
//! call and `draw` what a player sees.
//!
//! What stays Potluck's whatever a game does: the Menu button, a strip
//! saying whose screen it is, captions, and a player's own setting to keep
//! Potluck's HUD (`Settings::game_huds`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use potluck_hud::{Change, Def, Piece, Shown};
use serde_json::Value as Json;

use crate::creations::Library;
use crate::halves::Did;
use crate::player::{Me, MAX_HEALTH};
use crate::settings::Settings;
use crate::ui::{Focus, Screen, WorldInfo};

pub mod draw;
pub mod lua;

/// Where a value from the host sits among a player's pieces, which screen
/// it opened, and the parts it changed.
pub const VALUE: &str = "hud-value";
pub const OPEN: &str = "hud-open";
pub const PART: &str = "hud-part";
/// What a creation hears when a player closes one of its screens.
pub const CLOSED: &str = "hud-closed";
/// The ids those have: `hud:gold`, `hud:open`, `hud:part:health`.
pub const ID: &str = "hud:";
/// Small pieces a creation may show beside a game that isn't its own, and
/// the most room each has.
pub const GUESTS: usize = 3;
pub const GUEST_ROOM: [f32; 2] = [260.0, 120.0];

/// Something shown, worked out.
#[derive(Clone, Debug, PartialEq)]
pub enum Now {
    Number(f64),
    Words(String),
    List(Vec<Json>),
    Nothing,
}

impl Now {
    fn of(j: &Json) -> Now {
        match j {
            Json::Number(n) => Now::Number(n.as_f64().unwrap_or(0.0)),
            Json::Bool(b) => Now::Number(*b as u8 as f64),
            Json::String(s) => Now::Words(s.clone()),
            Json::Array(a) => Now::List(a.clone()),
            _ => Now::Nothing,
        }
    }

    pub fn yes(&self) -> bool {
        match self {
            Now::Number(n) => *n != 0.0,
            Now::Words(w) => !w.is_empty(),
            Now::List(l) => !l.is_empty(),
            Now::Nothing => false,
        }
    }

    pub fn number(&self) -> f64 {
        match self {
            Now::Number(n) => *n,
            Now::Words(w) => w.parse().unwrap_or(0.0),
            Now::List(l) => l.len() as f64,
            Now::Nothing => 0.0,
        }
    }

    pub fn words(&self) -> String {
        match self {
            // whole numbers as they are, others to a tenth
            Now::Number(n) if (n - n.round()).abs() < 0.05 => format!("{}", n.round() as i64),
            Now::Number(n) => format!("{n:.1}"),
            Now::Words(w) => w.clone(),
            _ => String::new(),
        }
    }
}

/// The creation's screen that's open.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub creation: String,
    pub name: String,
    /// "Zone Rush by Ken", for the strip.
    pub credit: String,
    pub piece: Arc<Piece>,
}

impl Own {
    /// Its buttons, in reading order: the words on each and its number.
    pub fn buttons(&self) -> Vec<(String, u32)> {
        let mut out = vec![];
        self.piece.each(&mut |p| {
            if let Some(id) = p.press {
                let mut said = String::new();
                p.each(&mut |c| {
                    if let (true, Some(Shown::Words(w))) = (said.is_empty(), &c.text) {
                        said = w.clone();
                    }
                });
                out.push((said, id));
            }
        });
        out
    }
}

/// What creations did with this player's screen.
#[derive(Resource, Default)]
pub struct Screens {
    /// The creation whose HUD it is, and what it changes.
    pub owner: Option<String>,
    pub def: Def,
    /// Parts changed as the game runs (`hud.part`), by creation.
    live: BTreeMap<(String, String), Change>,
    pub roots: BTreeMap<(String, String), Arc<Piece>>,
    /// Values halves set: a value and the most it can be.
    values: BTreeMap<(String, String), (Json, Option<f64>)>,
    /// The same from the host.
    host: BTreeMap<(String, String), (Json, Option<f64>)>,
    /// The game's own, worked out each frame.
    pub game: HashMap<&'static str, Json>,
    pub open: Option<Own>,
    /// The part being arranged (`arrange`), shown whatever the game is doing.
    arranging: Option<String>,
    /// The host's last ask to open one, by creation, so each is heard once.
    asked: BTreeMap<String, String>,
    /// For the halves, on their next frame.
    pub did: Vec<(String, Did)>,
    /// Creations whose screen the player closed, for their host half.
    pub closed: Vec<String>,
}

/// Words with the ones chat hides starred out, remembered since the same
/// ones are asked for every frame.
fn clean(w: String) -> String {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static LIST: crate::chat::Words = crate::chat::Words::default();
        static SEEN: RefCell<HashMap<String, String>> = RefCell::default();
    }
    if !w.chars().any(char::is_alphabetic) {
        return w;
    }
    SEEN.with_borrow_mut(|seen| {
        if let Some(c) = seen.get(&w) {
            return c.clone();
        }
        if seen.len() > 512 {
            seen.clear();
        }
        let c = LIST.with(|l| l.mask(&w));
        seen.insert(w, c.clone());
        c
    })
}

impl Screens {
    /// What a client half said (`lua::Said`).
    pub fn hear(&mut self, creation: &str, said: lua::Said) {
        let key = |n: String| (creation.to_string(), n);
        match said {
            lua::Said::Root(n, Some(p)) => {
                self.roots.insert(key(n), p);
            }
            lua::Said::Root(n, None) => {
                self.roots.remove(&key(n));
            }
            lua::Said::Value(n, Some(v)) => {
                self.values.insert(key(n), v);
            }
            lua::Said::Value(n, None) => {
                self.values.remove(&key(n));
            }
            lua::Said::Part(n, Some(c)) => {
                self.live.insert(key(n), c);
            }
            lua::Said::Part(n, None) => {
                self.live.remove(&key(n));
            }
            lua::Said::Open(name, piece) => self.open = Some(Own { creation: creation.into(), name, credit: String::new(), piece }),
            lua::Said::Close => {
                if self.open.as_ref().is_some_and(|o| o.creation == creation) {
                    self.open = None;
                }
            }
        }
    }

    /// A half stopped: nothing of its stays.
    pub fn forget(&mut self, creation: &str) {
        self.roots.retain(|k, _| k.0 != creation);
        self.values.retain(|k, _| k.0 != creation);
        self.live.retain(|k, _| k.0 != creation);
        self.asked.remove(creation);
        if self.open.as_ref().is_some_and(|o| o.creation == creation) {
            self.open = None;
        }
    }

    /// The values a half may read (`hud.get`).
    pub fn tell(&self, creation: &str, desk: &Mutex<lua::Desk>) {
        let mut d = desk.lock().unwrap();
        d.host = self.host.range((creation.to_string(), String::new())..).take_while(|(k, _)| k.0 == creation).map(|(k, v)| (k.1.clone(), v.0.clone())).collect();
        if d.game.is_empty() || !d.names().is_empty() || self.open.is_some() {
            d.game = self.game.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        }
    }

    /// The player closed the open screen themselves.
    pub fn close(&mut self) {
        if let Some(o) = self.open.take() {
            self.did.push((o.creation.clone(), Did::Closed));
            self.closed.push(o.creation);
        }
    }

    pub fn press(&mut self, id: u32) {
        if let Some(o) = &self.open {
            self.did.push((o.creation.clone(), Did::Pressed(id)));
        }
    }

    /// A value a creation's pieces are tied to: its own first, then the game's.
    pub fn value(&self, creation: &str, name: &str) -> (Now, Option<f64>) {
        let key = (creation.to_string(), name.to_string());
        if let Some((j, max)) = self.values.get(&key).or_else(|| self.host.get(&key)) {
            return (Now::of(j), *max);
        }
        (self.game.get(name).map_or(Now::Nothing, Now::of), None)
    }

    /// What a piece shows now. Words are a stranger's, made as the game runs,
    /// so they pass the same list chat's do.
    pub fn now(&self, creation: &str, s: &Shown) -> (Now, Option<f64>) {
        match self.raw(creation, s) {
            (Now::Words(w), max) => (Now::Words(clean(w)), max),
            n => n,
        }
    }

    fn raw(&self, creation: &str, s: &Shown) -> (Now, Option<f64>) {
        match s {
            Shown::Number(n) => (Now::Number(*n), None),
            Shown::Words(w) => (Now::Words(w.clone()), None),
            Shown::Bound(name, words) => {
                let (v, max) = self.value(creation, name);
                match words {
                    Some(w) => (Now::Words(w.replace("{}", &v.words()).replace("{max}", &max.map(|m| Now::Number(m).words()).unwrap_or_default())), max),
                    None => (v, max),
                }
            }
        }
    }

    /// Everything standing on the screen now: whose, under what name, the piece.
    pub fn standing(&self) -> Vec<(String, String, Arc<Piece>)> {
        let mut out = vec![];
        if let Some(owner) = &self.owner {
            // a piece under a part's name takes that part's place
            for (part, mut p) in self.def.pieces() {
                if self.arranging.as_ref() == Some(&part) {
                    p.show = None;
                }
                if !self.roots.contains_key(&(owner.clone(), part.clone())) {
                    out.push((owner.clone(), part, Arc::new(p)));
                }
            }
        }
        let mut guests: BTreeMap<&str, usize> = BTreeMap::new();
        for ((c, name), p) in &self.roots {
            if self.owner.as_ref() != Some(c) {
                let n = guests.entry(c).or_default();
                let [w, h] = p.measure();
                if *n >= GUESTS || w > GUEST_ROOM[0] || h > GUEST_ROOM[1] {
                    continue;
                }
                *n += 1;
            }
            out.push((c.clone(), name.clone(), p.clone()));
        }
        out
    }
}

/// Which of the creations running here has the screen: the mini game being
/// played, else a HUD someone put in this world, else the first that
/// changes it.
pub fn owner(lib: &Library, screens: &Screens) -> Option<String> {
    let changes = |id: &&String| lib.list.get(*id).is_some_and(|c| !c.manifest.hud.is_empty()) || screens.roots.keys().chain(screens.live.keys()).any(|k| k.0 == **id);
    let mut ids: Vec<&String> = lib.running.iter().filter(changes).collect();
    ids.sort();
    let kind = |id: &&&String, k: &str| lib.list.get(**id).is_some_and(|c| c.manifest.kind == k);
    let first = ids.iter().find(|id| lib.is_minigame(id)).or_else(|| ids.iter().find(|id| kind(id, "hud"))).or_else(|| ids.iter().find(|id| lib.list.get(**id).is_some_and(|c| !c.manifest.hud.is_empty())));
    first.map(|id| id.to_string())
}

/// The game's own values, by the names makers use (docs/api.md lists them).
#[allow(clippy::too_many_arguments)]
fn game_values(me: &Me, survival: bool, info: &WorldInfo, others: usize, day: f32) -> HashMap<&'static str, Json> {
    let n = |v: f32| Json::from((v as f64 * 100.0).round() / 100.0);
    let food = crate::vitals::food_of(me).filter(|_| survival);
    let (level, into) = crate::script::xp_level(me.xp.unwrap_or(0));
    let slot = me.pockets.0[me.slot];
    let held = me.held(survival);
    let facing = me.yaw.rem_euclid(std::f32::consts::TAU).to_degrees();
    let p = me.pos.floor().as_ivec3();
    HashMap::from([
        ("health", n(me.health.max(0.0))),
        ("max_health", n(MAX_HEALTH)),
        ("absorb", n(me.absorb.max(0.0))),
        ("food", n(food.map_or(0.0, |f| f.0))),
        ("saturation", n(food.map_or(0.0, |f| f.1))),
        ("has_food", Json::from(food.is_some())),
        ("air", n((me.air / crate::player::BREATH * 20.0).clamp(0.0, 20.0))),
        ("short_of_air", Json::from(survival && me.air < crate::player::BREATH - 0.01)),
        ("xp", n(into)),
        ("xp_total", Json::from(me.xp.unwrap_or(0))),
        ("level", Json::from(level)),
        ("survival", Json::from(survival)),
        ("held", Json::from(if held == 0 { String::new() } else { crate::items::name(held).to_string() })),
        ("held_count", Json::from(if survival { slot.count } else { 0 })),
        ("slot", Json::from(me.slot + 1)),
        ("aim", Json::from(me.target.map_or("", |h| crate::blocks::block(h.id).name))),
        ("x", Json::from(p.x)),
        ("y", Json::from(p.y)),
        ("z", Json::from(p.z)),
        ("coordinates", Json::from(format!("{}, {}, {}", p.x, p.y, p.z))),
        ("facing", n(facing)),
        ("speed", n(Vec2::new(me.vel.x, me.vel.z).length())),
        ("has_map", Json::from(!info.no_map)),
        ("players", Json::from(others + 1)),
        ("daytime", n(day)),
    ])
}

/// Works out whose screen it is, which of Potluck's parts still show
/// (`WorldInfo::hidden`), the values pieces are tied to and the screen
/// that's open.
#[allow(clippy::too_many_arguments)]
pub fn decide(
    lib: Res<Library>,
    mut screens: ResMut<Screens>,
    me: Res<Me>,
    settings: Res<Settings>,
    mut info: ResMut<WorldInfo>,
    mut focus: ResMut<Focus>,
    net: Res<crate::net::Net>,
    clock: Res<crate::render::Clock>,
    mut read: Local<(Option<String>, BTreeMap<String, Json>, Def)>,
) {
    let s = &mut *screens;
    // what the host sent, kept with the pieces it shows
    s.host.clear();
    let mut open: BTreeMap<String, String> = BTreeMap::new();
    let mut parts: Vec<(String, String, Change)> = vec![];
    for ((c, id), p) in &me.pieces {
        let Some(name) = id.strip_prefix(ID) else { continue };
        match p.at.as_str() {
            VALUE => {
                if let Ok((v, max)) = serde_json::from_str::<(Json, Option<f64>)>(&p.text) {
                    if c.is_empty() {
                        // the game's own, from the host
                        continue;
                    }
                    s.host.insert((c.clone(), name.to_string()), (v, max));
                }
            }
            OPEN => {
                open.insert(c.clone(), p.text.clone());
            }
            PART => {
                if let (Some(part), Ok(v)) = (name.strip_prefix("part:"), serde_json::from_str::<Json>(&p.text)) {
                    if let Ok(change) = Change::read(part, &v) {
                        parts.push((c.clone(), part.to_string(), change));
                    }
                }
            }
            _ => {}
        }
    }
    let survival = settings.survival && info.in_world;
    s.game = game_values(&me, survival, &info, net.remote_players().len(), clock.time);
    let armor = me.pieces.get(&(String::new(), format!("{ID}armor"))).and_then(|p| serde_json::from_str::<(Json, Option<f64>)>(&p.text).ok()).map_or(Json::from(0), |v| v.0);
    s.game.insert("armor", if survival { armor } else { Json::from(0) });
    // whose screen it is
    s.owner = if settings.game_huds && info.in_world { owner(&lib, s) } else { None };
    s.arranging = None;
    if let (Some((id, _)), true) = (&focus.arrange.on, focus.screen == Screen::Arrange) {
        s.owner = Some(id.clone());
        s.arranging = focus.arrange.part().map(String::from);
        let drawn: BTreeSet<String> = s.roots.keys().filter(|k| k.0 == *id).map(|k| k.1.clone()).collect();
        if focus.arrange.drawn != drawn {
            focus.arrange.drawn = drawn;
        }
    }
    let table = s.owner.as_ref().and_then(|id| lib.list.get(id)).map(|c| c.manifest.hud.clone()).unwrap_or_default();
    if read.0 != s.owner || read.1 != table {
        // a mistake in it was told when it was loaded (`script`): nothing changes then
        *read = (s.owner.clone(), table.clone(), Def::read(&table).unwrap_or_default());
    }
    let mut def = read.2.clone();
    if let Some(owner) = &s.owner {
        for (c, part, change) in &parts {
            if c == owner {
                def.parts.insert(part.clone(), change.clone());
            }
        }
        for ((c, part), change) in &s.live {
            if c == owner {
                def.parts.insert(part.clone(), change.clone());
            }
        }
    }
    let hidden: BTreeSet<&'static str> = potluck_hud::PARTS
        .iter()
        .map(|p| p.name)
        .filter(|p| !def.ours(p) || s.owner.as_ref().is_some_and(|o| s.roots.contains_key(&(o.clone(), p.to_string()))))
        .collect();
    if info.hidden != hidden {
        info.hidden = hidden;
    }
    info.map_off = def.off("map");
    info.backpack_off = def.off("backpack");
    s.def = def;
    // screens the host opened or closed
    let gone: Vec<String> = s.asked.keys().filter(|c| !open.contains_key(*c)).cloned().collect();
    for c in gone {
        s.asked.remove(&c);
        if s.open.as_ref().is_some_and(|o| o.creation == c) {
            s.open = None;
            s.did.push((c, Did::Closed));
        }
    }
    for (c, what) in open {
        if s.asked.get(&c) != Some(&what) {
            let name = what.split('#').next().unwrap_or("").to_string();
            s.did.push((c.clone(), Did::Opened(name)));
            s.asked.insert(c, what);
        }
    }
    // the menu it shows as: from play only, and gone with it
    if !info.in_world {
        s.open = None;
    }
    if let Some(o) = &mut s.open {
        if o.credit.is_empty() {
            o.credit = lib.list.get(&o.creation).map(|c| c.credit()).unwrap_or_else(|| o.creation.clone());
        }
    }
    match (&s.open, focus.screen == Screen::Own) {
        (Some(o), true) => {
            if focus.own.as_ref() != Some(o) {
                focus.own = Some(o.clone());
            }
        }
        (Some(o), false) if focus.playing() => {
            focus.own = Some(o.clone());
            focus.sel = 0;
            focus.go(Screen::Own);
        }
        // a menu of Potluck's came up over it: it's let go rather than kept waiting
        (Some(_), false) => s.close(),
        (None, true) => {
            focus.own = None;
            focus.go(Screen::Playing);
        }
        (None, false) => focus.own = None,
    }
}

#[cfg(test)]
mod tests;
