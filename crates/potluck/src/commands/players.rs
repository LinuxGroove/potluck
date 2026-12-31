//! What a command sets about one player (`/effect`, `/spawnpoint`,
//! `/gamemode`, `/fly`, `/op`), and how
//! `/undo` puts it back (docs/commands-plan.md, section 11).
//!
//! An effect is the same thing a creation's `world.perk`, `haste`, `might`,
//! `healing` or `guard` gives, held under a name no creation can have
//! (`FROM`), for a time. It goes when they leave, as a drink's does. Where
//! someone wakes is kept with the world by their name (`Store::wakes`), and
//! lying in a bed takes its place. A mode, flying and being an op are for one
//! visit: they're `Net`'s, and an undo leaves them alone once it's over.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Done, Hands};
use crate::script::{GameShared, Piece, Scripts, EFFECT, PERKS};

/// Who effects from commands are kept under, beside creations' own.
pub const FROM: &str = "/effect";
/// What `/undo` calls where someone wakes, beside the effects' names.
pub const SPAWNPOINT: &str = "spawnpoint";
/// How strong an effect may be.
pub const MAX_POWER: i64 = 4;
/// How long an effect lasts when nobody says, and the most it may, in seconds.
pub const USUAL: f32 = 30.0;
pub const MAX_SECONDS: i64 = 1_000_000;

/// Every effect, and the block or item it's shown as.
pub const EFFECTS: [(&str, &str); 12] = [
    ("night_sight", "Lantern"),
    ("leap", "Feather"),
    ("gills", "Kelp"),
    ("feather", "Feather"),
    ("fireproof", "Ember"),
    ("luck", "Clover"),
    ("stride", "Leather boots"),
    ("warm", "Campfire"),
    ("haste", "Iron pickaxe"),
    ("strength", "Iron sword"),
    ("healing", "Apple"),
    ("guard", "Shield"),
];

/// Their names, for the command to read.
pub const NAMES: [&str; EFFECTS.len()] = {
    let mut names = [""; EFFECTS.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = EFFECTS[i].0;
        i += 1;
    }
    names
};

/// "Night sight 2".
fn title(name: &str, power: u8) -> String {
    let name = name.replace('_', " ");
    let first = name[..1].to_uppercase();
    format!("{first}{}{}", &name[1..], if power > 1 { format!(" {power}") } else { String::new() })
}

/// "1:05", or with hours "2:01:05".
fn clock(seconds: f32) -> String {
    let s = seconds.ceil().max(0.0) as u32;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// An effect a command gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    pub power: u8,
    /// When it's over, by `UiState::time`.
    pub until: f64,
}

impl GameShared {
    /// Gives a player an effect, in place of the one like it they had, or
    /// takes it away.
    fn put_effect(&mut self, player: u32, name: &'static str, effect: Option<Effect>) {
        match effect {
            Some(e) => self.effects.insert((player, name), e),
            None => self.effects.remove(&(player, name)),
        };
        let power = effect.map(|e| e.power as f32);
        let key = (player, FROM.to_string());
        let mut put = |all: &mut std::collections::BTreeMap<(u32, String), f32>, how: fn(f32) -> f32| match power {
            Some(p) => all.insert(key.clone(), how(p)),
            None => all.remove(&key),
        };
        match name {
            "haste" => {
                put(&mut self.haste, |p| 1.0 + 0.5 * p);
                self.haste_changed.insert(player);
            }
            "strength" => {
                put(&mut self.might, |p| 1.0 + 0.5 * p);
            }
            "healing" => {
                put(&mut self.healing, |p| 1.0 + 0.75 * p);
                self.healing_changed.insert(player);
            }
            // a share off every hurt
            "guard" => {
                put(&mut self.guard, |p| 1.0 - 0.2 * p);
            }
            perk => {
                let Some(i) = PERKS.iter().position(|p| *p == perk) else { return };
                let key = (player, FROM.to_string(), i);
                match power {
                    Some(p) => self.perks.insert(key, p),
                    None => self.perks.remove(&key),
                };
                self.perks_changed.insert(player);
            }
        }
        self.show_effect(player, name);
    }

    /// The line by its picture, and how long is left.
    fn show_effect(&mut self, player: u32, name: &'static str) {
        let icon = EFFECTS.iter().find(|e| e.0 == name).map(|e| e.1.to_string());
        let piece = self.effects.get(&(player, name)).map(|e| Piece { text: format!("{}\n{}", title(name, e.power), clock((e.until - self.ui.time) as f32)), at: EFFECT.into(), meter: None, icon, food: None });
        // each stands for itself, so all of them may be up at once
        let _ = self.ui.set_piece(Some(player), &format!("{FROM}/{name}"), name, piece);
    }

    /// Takes away the effects that are over, and counts the others down.
    pub fn run_effects(&mut self) {
        let now = self.ui.time;
        for ((player, name), e) in self.effects.clone() {
            if e.until <= now {
                self.put_effect(player, name, None);
            } else {
                self.show_effect(player, name);
            }
        }
    }

    /// Nobody has any, as a world starts.
    pub fn end_effects(&mut self) {
        for (player, name) in self.effects.keys().copied().collect::<Vec<_>>() {
            self.put_effect(player, name, None);
        }
    }

    /// Where a player wakes, by their name.
    fn wake_of(&self, who: &str) -> Option<[f32; 3]> {
        self.store.wakes.get(who).copied()
    }

    fn put_wake(&mut self, who: &str, at: Option<[f32; 3]>) {
        match at {
            Some(at) => self.store.wakes.insert(who.to_string(), at),
            None => self.store.wakes.remove(who),
        };
        self.store.dirty = true;
        let here: Vec<u32> = self.names.iter().filter(|(_, n)| *n == who).map(|(id, _)| *id).collect();
        self.wakes_changed.extend(here);
    }
}

impl Scripts {
    /// Where each player wakes, for those it changed for (or who just came).
    pub fn wake_changes(&mut self) -> Vec<(u32, Option<[f32; 3]>)> {
        let mut sh = self.shared.lock().unwrap();
        let changed = std::mem::take(&mut sh.wakes_changed);
        changed.into_iter().filter_map(|pid| sh.names.get(&pid).map(|n| (pid, sh.wake_of(n)))).collect()
    }

    /// Someone lay down in a bed: they wake there now.
    pub fn slept(&mut self, player: u32) {
        let mut sh = self.shared.lock().unwrap();
        if let Some(who) = sh.names.get(&player).cloned().filter(|n| sh.store.wakes.contains_key(n)) {
            sh.put_wake(&who, None);
        }
    }
}

// ---------- undoing it ----------

/// How something about a player is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Is {
    /// No effect, or they wake by their bed or at the start.
    Unset,
    Wakes([f32; 3]),
    /// An undo gives back the time that was left when the command took it,
    /// however long ago that was: a mistake costs nobody their effect.
    Has { power: u8, seconds: f32 },
    /// The time of day, as the clock has it. It runs on, so an undo turns
    /// it back by as much as the command moved it.
    Time(f32),
    /// Weather a command holds, and for how long; Unset is the world's own.
    Weather { kind: crate::sky::Kind, strength: f32, seconds: f32 },
    /// A season a command holds; Unset is by the days.
    Season(crate::sky::Season),
    /// `MODE`, `FLYING` or `OP`, for this visit of theirs (`Remote::visit`).
    Here { set: Option<bool>, visit: u64 },
}

/// Whose the time, the weather and the season are: nobody's.
const WORLD: &str = "";
pub const TIME: &str = "time";
pub const WEATHER: &str = "weather";
pub const SEASON: &str = "season";
/// The mode someone's kept in (survival is true), whether they may fly, and
/// whether they're an op.
pub const MODE: &str = "mode";
pub const FLYING: &str = "flying";
pub const OP: &str = "being an op";
/// The longest a hold is written down as: a server's may never end.
const LONGEST: f32 = 1e9;

impl Is {
    /// Whether this is still what a command left: an effect's time runs on.
    fn still(&self, left: &Is) -> bool {
        match (self, left) {
            (Is::Has { power: a, seconds: s }, Is::Has { power: b, seconds: t }) => a == b && *s <= t + 1.0,
            (Is::Weather { kind: a, strength: p, seconds: s }, Is::Weather { kind: b, strength: q, seconds: t }) => a == b && p == q && *s <= t + 1.0,
            _ => self == left,
        }
    }
}

/// One thing a command set about a player.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Kept {
    /// Whose, by the name the world keeps their things under.
    pub who: String,
    /// `SPAWNPOINT`, or an effect.
    pub what: String,
    pub was: Is,
    pub now: Is,
}

impl Kept {
    /// "Kaden's haste to 2 for 0:40"
    fn said(&self) -> String {
        let Kept { who, what, .. } = self;
        if who == WORLD {
            return match self.now {
                Is::Time(t) => format!("the time to {}", super::ticks_of(t)),
                Is::Weather { kind, seconds, .. } if seconds < LONGEST => format!("the weather to {} for {}", kind.name(), clock(seconds)),
                Is::Weather { kind, .. } => format!("the weather to {}", kind.name()),
                Is::Season(s) => format!("the season to {}", s.name()),
                _ if what == SEASON => "the season to go by the days".into(),
                _ => format!("the {what} to the world's own"),
            };
        }
        match self.now {
            Is::Here { set, .. } => match (what.as_str(), set) {
                (MODE, Some(s)) => format!("{who}'s mode to {}", if s { "survival" } else { "creative" }),
                (MODE, None) => format!("{who}'s mode to their own choice"),
                (FLYING, Some(on)) => format!("{who}'s flying to {}", if on { "on" } else { "off" }),
                (FLYING, None) => format!("{who}'s flying to go by their mode"),
                (_, on) => format!("{who} as {} op", if on == Some(true) { "an" } else { "no" }),
            },
            Is::Unset if what == SPAWNPOINT => format!("{who}'s spawn point to their bed or the start"),
            Is::Unset => format!("{who}'s {} to none", what.replace('_', " ")),
            Is::Wakes(p) => format!("{who}'s spawn point to {}", spot(p)),
            Is::Has { power, seconds } => format!("{who}'s {} to {power} for {}", what.replace('_', " "), clock(seconds)),
            _ => what.clone(),
        }
    }
}

fn spot(p: [f32; 3]) -> String {
    p.map(|n| (n.floor() as i32).to_string()).join(", ")
}

/// "sets Kaden's haste to none, ..." for `/undo` to say, or "set ...".
pub fn said(all: &[Kept], verb: &str) -> Vec<String> {
    const MOST: usize = 6;
    let mut out: Vec<String> = all.iter().take(MOST).map(|k| format!("{verb} {}", k.said())).collect();
    if all.len() > MOST {
        out.push(format!("{} more like that", all.len() - MOST));
    }
    out
}

/// Why something set for one visit can't be undone after it.
fn gone(k: &Kept) -> String {
    format!("{} has left or joined again since, and {} went with them.", k.who, if k.what == OP { OP.into() } else { format!("their {}", k.what) })
}

/// What undoing all of these comes to, the newest first, how many have
/// changed since and stay (none with `force`), and what can't be done. `is`
/// is how one is now, or None for someone who has to be here. Who's an op is
/// only for whoever `owns` the world to say, so undoing it is too.
pub fn back(all: &[Kept], is: &dyn Fn(&str, &str) -> Option<Is>, force: bool, owns: bool) -> (Vec<Kept>, u32, Vec<String>) {
    let (mut out, mut stay, mut why): (Vec<Kept>, u32, Vec<String>) = (vec![], 0, vec![]);
    for k in all {
        if k.what == OP && !owns {
            let word = "Only whoever owns this world says who's an op.".to_string();
            if !why.contains(&word) {
                why.push(word);
            }
            continue;
        }
        let i = match out.iter().position(|o| o.who == k.who && o.what == k.what) {
            Some(i) => i,
            None => {
                let Some(is) = is(&k.who, &k.what) else {
                    let word = match k.now {
                        Is::Here { .. } => gone(k),
                        _ => format!("{} isn't here, and effects go when they do.", k.who),
                    };
                    if !why.contains(&word) {
                        why.push(word);
                    }
                    continue;
                };
                out.push(Kept { was: is, now: is, ..k.clone() });
                out.len() - 1
            }
        };
        // not even with force: it may be someone else by that name
        if let (Is::Here { visit: a, .. }, Is::Here { visit: b, .. }) = (out[i].now, k.now) && a != b {
            if !why.contains(&gone(k)) {
                why.push(gone(k));
            }
            continue;
        }
        if let (Is::Time(is), Is::Time(was), Is::Time(left)) = (out[i].now, k.was, k.now) {
            out[i].now = Is::Time((is + was - left).rem_euclid(1.0));
            continue;
        }
        // an effect that's run out is already how undoing it would leave it
        if out[i].now == k.was {
            let what = k.what.replace('_', " ");
            let whose = if k.who == WORLD { "The".into() } else { format!("{}'s", k.who) };
            let word = format!("{whose} {} is as it was already.", if k.what == SPAWNPOINT { "spawn point" } else { &what });
            if !why.contains(&word) {
                why.push(word);
            }
        } else if force || out[i].now.still(&k.now) {
            out[i].now = k.was;
        } else {
            stay += 1;
        }
    }
    out.retain(|k| k.was != k.now);
    (out, stay, why)
}

impl Hands<'_> {
    /// Who's here by the name the world keeps their things under.
    fn here_as(&self, who: &str) -> Option<u32> {
        self.here.iter().find(|p| p.id != crate::chat::CONSOLE && p.name == who).map(|p| p.id)
    }

    /// How something about someone is now (see `back`).
    pub fn is(&self, who: &str, what: &str) -> Option<Is> {
        let sh = self.scripts.shared.lock().unwrap();
        if who == WORLD {
            return Some(match what {
                TIME => Is::Time(self.clock.time),
                WEATHER if sh.weather_hold > 0.0 => Is::Weather { kind: sh.sky.kind, strength: sh.sky.strength, seconds: sh.weather_hold.min(LONGEST) },
                SEASON => sh.season_lock.map_or(Is::Unset, Is::Season),
                _ => Is::Unset,
            });
        }
        if what == SPAWNPOINT {
            return Some(sh.wake_of(who).map_or(Is::Unset, Is::Wakes));
        }
        let id = self.here_as(who)?;
        if [MODE, FLYING, OP].contains(&what) {
            let (visit, op, kept, fly) = self.net.said_of(id)?;
            let set = match what {
                MODE => kept,
                FLYING => fly,
                _ => Some(op),
            };
            return Some(Is::Here { set, visit });
        }
        let e = NAMES.iter().find(|n| **n == what).and_then(|n| sh.effects.get(&(id, *n)));
        Some(e.map_or(Is::Unset, |e| Is::Has { power: e.power, seconds: (e.until - sh.ui.time) as f32 }))
    }

    /// Sets one, and notes how it was.
    fn put(&mut self, who: &str, what: &str, now: Is) {
        let Some(was) = self.is(who, what) else { return };
        if who == WORLD {
            match (what, now) {
                (TIME, Is::Time(t)) => {
                    self.clock.time = t;
                    self.scripts.set_day(t);
                    self.net.broadcast_time(t);
                }
                (WEATHER, Is::Weather { kind, strength, seconds }) => self.scripts.hold_weather(kind, strength, seconds),
                (WEATHER, Is::Unset) => self.scripts.release_weather(),
                (SEASON, Is::Season(s)) => self.scripts.lock_season(Some(s)),
                (SEASON, Is::Unset) => self.scripts.lock_season(None),
                _ => return,
            }
            // as the sky took it
            let now = self.is(who, what).unwrap_or(now);
            self.beside.kept.push(Kept { who: who.into(), what: what.into(), was, now });
            return;
        }
        if let Is::Here { set, .. } = now {
            let Some((id, (_, op, kept, _))) = self.here_as(who).and_then(|id| Some((id, self.net.said_of(id)?))) else { return };
            match what {
                MODE => self.net.set_powers(id, op, set),
                FLYING => self.net.set_fly(id, set),
                _ => self.net.set_powers(id, set == Some(true), kept),
            }
            if was != now {
                self.beside.kept.push(Kept { who: who.into(), what: what.into(), was, now });
            }
            return;
        }
        {
            let mut sh = self.scripts.shared.lock().unwrap();
            let name = NAMES.iter().find(|n| **n == what);
            match (now, name, self.here_as(who)) {
                (Is::Wakes(at), None, _) => sh.put_wake(who, Some(at)),
                (Is::Unset, None, _) => sh.put_wake(who, None),
                (Is::Unset, Some(n), Some(id)) => sh.put_effect(id, n, None),
                (Is::Has { power, seconds }, Some(n), Some(id)) => {
                    let until = sh.ui.time + seconds as f64;
                    sh.put_effect(id, n, Some(Effect { power, until }));
                }
                _ => return,
            }
        }
        self.beside.kept.push(Kept { who: who.into(), what: what.into(), was, now });
    }

    /// Sets the time, the weather or the season.
    pub(super) fn put_sky(&mut self, what: &str, now: Is) -> Done {
        self.put(WORLD, what, now);
        Done::all(1)
    }

    /// Makes someone here an op or not, and keeps them in a mode.
    pub(super) fn powers(&mut self, id: u32, op: bool, kept: Option<bool>) {
        self.put_here(id, OP, Some(op));
        self.put_here(id, MODE, kept);
    }

    /// Lets someone here fly or not.
    pub(super) fn fly(&mut self, id: u32, allowed: Option<bool>) {
        self.put_here(id, FLYING, allowed);
    }

    fn put_here(&mut self, id: u32, what: &str, set: Option<bool>) {
        let who = self.name(id);
        if let Some(Is::Here { visit, set: was }) = self.is(&who, what)
            && was != set
        {
            self.put(&who, what, Is::Here { set, visit });
        }
    }

    /// Puts back what commands set, as far as it goes, and tells whoever
    /// it's about.
    pub fn put_kept(&mut self, by: u32, all: &[Kept], force: bool, owns: bool) {
        let (all, stay, why) = back(all, &|who, what| self.is(who, what), force, owns);
        self.beside.why.extend(why);
        self.beside.stayed += stay;
        let from = self.name(by);
        for k in all {
            self.put(&k.who, &k.what, k.now);
            if let Some(id) = self.here_as(&k.who).filter(|id| *id != by && k.who != WORLD) {
                self.tell(id, format!("{from} set {}.", k.said()));
            }
        }
    }

    /// `/effect give`.
    pub(super) fn effect(&mut self, to: u32, what: &'static str, seconds: f32, power: u8, by: u32) -> Done {
        let who = self.name(to);
        if !self.survival(to) {
            self.tell(by, format!("{who} is in creative: effects are for survival."));
            return Done::not();
        }
        self.put(&who, what, Is::Has { power, seconds });
        let is = format!("{} for {}", title(what, power), clock(seconds));
        if to != by {
            let from = self.name(by);
            self.tell(to, format!("{from} gave you {is}."));
        }
        self.tell(by, format!("Gave {who} {is}."));
        Done::all(1)
    }

    /// `/effect clear`: one, or all that commands gave. A creation's own,
    /// from a drink say, are its to end.
    pub(super) fn end_effect(&mut self, to: u32, what: Option<&'static str>, by: u32) -> Done {
        let who = self.name(to);
        let has: Vec<&str> = NAMES.into_iter().filter(|n| what.is_none_or(|w| w == *n) && self.is(&who, n).is_some_and(|i| i != Is::Unset)).collect();
        if has.is_empty() {
            self.tell(by, format!("{who} has no {} from a command.", what.map_or("effects".into(), |w| w.replace('_', " "))));
            return Done::not();
        }
        for n in &has {
            self.put(&who, n, Is::Unset);
        }
        let gone = has.iter().map(|n| n.replace('_', " ")).collect::<Vec<_>>().join(", ");
        if to != by {
            let from = self.name(by);
            self.tell(to, format!("{from} ended your {gone}."));
        }
        self.tell(by, format!("Ended {who}'s {gone}."));
        Done::all(has.len() as u32)
    }

    /// `/spawnpoint`: where someone wakes after a fall, or (None) by their
    /// bed or at the start again.
    pub(super) fn spawnpoint(&mut self, to: u32, at: Option<IVec3>, by: u32) -> Done {
        let who = self.name(to);
        let now = match at {
            Some(at) => {
                self.voxels.ensure(crate::world::key_of(at.x, at.z));
                Is::Wakes(crate::waypoints::landing(self.voxels, at.as_vec3(), true).to_array())
            }
            None => Is::Unset,
        };
        let is = match now {
            Is::Wakes(p) => format!("at {}", spot(p)),
            _ => "by a bed or at the start".into(),
        };
        if self.is(&who, SPAWNPOINT) == Some(now) {
            self.tell(by, format!("{who} wakes {is} already."));
            return Done::all(0);
        }
        self.put(&who, SPAWNPOINT, now);
        if to != by {
            let from = self.name(by);
            self.tell(to, format!("{from} changed where you wake after a fall: {is}."));
        }
        self.tell(by, format!("{who} wakes {is} after a fall now."));
        Done::all(1)
    }
}
