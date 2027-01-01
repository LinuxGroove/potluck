//! `/summon` and `/kill`, and putting back what they did.
//!
//! The herd isn't saved: its creations bring it back each time a world
//! starts. What a command brings has nobody to do that, so the world keeps
//! it (`Store::summoned`), with the fields its creation's code gave it, under
//! an id that stays the same.

use std::collections::BTreeMap;

use bevy::prelude::*;
use potluck_commands::plain;
use serde::{Deserialize, Serialize};

use super::{Done, Hands};
use crate::creatures::{Body, Herd, Part};
use crate::script::{GameShared, KindDef, Scripts, MAX_CREATURES};

/// The ids of creatures commands bring start here, past any the herd gives.
pub const SUMMONED: u64 = 1 << 40;
/// How often the world looks whether its summoned creatures are here, and how
/// often it writes down how they are, in ticks: reading what their creation
/// keeps on each costs more than looking.
const LOOK: u64 = 10;
const WRITE: u64 = 100;

/// A creature as a command sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Creature {
    pub id: u64,
    pub creation: String,
    pub kind: String,
    pub pos: Vec3,
    pub yaw: f32,
    pub tall: f32,
    pub rider: Option<u32>,
}

impl Creature {
    fn of(b: &Body) -> Creature {
        Creature { id: b.id, creation: b.creation.clone(), kind: b.kind.clone(), pos: b.pos, yaw: b.yaw, tall: b.half.y, rider: b.rider }
    }

    /// Whether this is what it was called: "woolly", or "woolly:woolly".
    pub fn is(&self, name: &str) -> bool {
        is(name, &self.creation, &self.kind)
    }
}

/// Every creature here.
pub fn all(herd: &Herd) -> Vec<Creature> {
    herd.bodies.values().map(Creature::of).collect()
}

/// `name` is as `plain` has it.
fn is(name: &str, creation: &str, kind: &str) -> bool {
    match name.split_once(':') {
        Some((c, k)) => plain(creation) == c.trim() && plain(kind) == k.trim(),
        None => plain(kind) == name,
    }
}

/// A creature by its id where a name goes, as `super::by_id` for players.
pub fn by_id(id: u64) -> String {
    format!("\u{2}{id}")
}

pub fn named<'a>(all: &'a [Creature], name: &str) -> Option<&'a Creature> {
    let id: u64 = name.strip_prefix('\u{2}')?.parse().ok()?;
    all.iter().find(|c| c.id == id)
}

/// "a Woolly"
fn a(kind: &str) -> String {
    format!("{} {kind}", if kind.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" })
}

// ---------- keeping one ----------

/// A creature as it stood, to put back.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Snap {
    pub id: u64,
    /// The run of the world its id is from, unless a command brought it.
    #[serde(default)]
    pub run: u64,
    pub creation: String,
    pub kind: String,
    /// The kind it came as; none for one a command brought, so it never
    /// counts for the ones its creation keeps up.
    pub born: String,
    pub pos: Vec3,
    pub yaw: f32,
    pub home: Vec3,
    pub speed: f32,
    pub wander: bool,
    /// Its body, where its creation's code has changed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<Part>>,
    /// What its creation's code keeps on it; None before its first tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<serde_json::Value>,
}

/// What a command did to a creature.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Life {
    Came(Snap),
    Went(Snap),
}

/// Changes each word in this, the names things are under too.
pub fn each_word(v: &mut serde_json::Value, to: &dyn Fn(&str) -> String) {
    use serde_json::Value;
    match v {
        Value::String(s) => *s = to(s),
        Value::Array(all) => all.iter_mut().for_each(|v| each_word(v, to)),
        Value::Object(o) => {
            *o = std::mem::take(o).into_iter().map(|(k, mut v)| {
                each_word(&mut v, to);
                (to(&k), v)
            }).collect()
        }
        _ => {}
    }
}

impl Life {
    /// Changes each word its creation keeps on it.
    pub fn each_word(&mut self, to: &dyn Fn(&str) -> String) {
        let (Life::Came(s) | Life::Went(s)) = self;
        s.fields.iter_mut().for_each(|f| each_word(f, to));
    }

    fn snap(&self) -> &Snap {
        match self {
            Life::Came(s) | Life::Went(s) => s,
        }
    }
}

/// What undoing all of these comes to, the newest first: one that came and
/// went again is as it was.
pub fn back(all: &[Life]) -> Vec<Life> {
    let mut out: Vec<Life> = vec![];
    for l in all {
        let same = |o: &Life| (o.snap().id, o.snap().run) == (l.snap().id, l.snap().run);
        match (l, out.iter().position(same)) {
            (_, Some(i)) => drop(out.remove(i)),
            (Life::Came(s), None) => out.push(Life::Went(s.clone())),
            (Life::Went(s), None) => out.push(Life::Came(s.clone())),
        }
    }
    out
}

/// "puts back a Woolly", "removes 3 creatures (Bee, Woolly)"; or, `done`,
/// what was.
pub fn said(all: &[Life], done: bool) -> Vec<String> {
    let mut out = vec![];
    for came in [true, false] {
        let mut kinds: BTreeMap<&str, u32> = BTreeMap::new();
        all.iter().filter(|l| matches!(l, Life::Came(_)) == came).for_each(|l| *kinds.entry(l.snap().kind.as_str()).or_default() += 1);
        let n: u32 = kinds.values().sum();
        let names: Vec<&str> = kinds.into_keys().collect();
        let what = match (n, names.as_slice()) {
            (0, _) => continue,
            (1, [kind]) => a(kind),
            (_, few) if few.len() <= 4 => format!("{n} creatures ({})", few.join(", ")),
            _ => format!("{n} creatures"),
        };
        let verb = match (came, done) {
            (true, false) => "puts back",
            (true, true) => "put back",
            (false, false) => "removes",
            (false, true) => "removed",
        };
        out.push(format!("{verb} {what}"));
    }
    out
}

impl GameShared {
    /// A world starts, with none of the last one's creatures.
    pub fn new_herd(&mut self) {
        self.herd_run = 0;
        // and none of its scores, tags and data
        self.marks_seen = None;
        self.arrived.clear();
    }

    fn herd_run(&mut self) -> u64 {
        if self.herd_run == 0 {
            use std::hash::BuildHasher;
            // as many bits as JSON's readers keep whole
            self.herd_run = (std::collections::hash_map::RandomState::new().hash_one(0) >> 12).max(1);
        }
        self.herd_run
    }
}

impl Scripts {
    fn kinds(&self) -> impl Iterator<Item = (&str, &KindDef)> {
        self.vms.iter().flat_map(|(id, vm)| vm.kinds.iter().map(move |k| (id.as_str(), k)))
    }

    /// Every kind of creature here as it's typed, with its creation where
    /// two have one by that name.
    pub fn kind_names(&self) -> Vec<String> {
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        self.kinds().for_each(|(_, k)| *seen.entry(plain(&k.name)).or_default() += 1);
        let mut all: Vec<String> = self.kinds().map(|(c, k)| if seen[&plain(&k.name)] > 1 { format!("{c}:{}", plain(&k.name)) } else { plain(&k.name) }.replace(' ', "_")).collect();
        all.sort();
        all.dedup();
        all
    }

    /// Those of `kind_names` that these creations make.
    pub fn kind_names_of(&self, creations: &[String]) -> Vec<String> {
        let own: Vec<(String, String)> = self.kinds().filter(|(c, _)| creations.iter().any(|o| o == c)).map(|(c, k)| (c.to_string(), k.name.clone())).collect();
        self.kind_names().into_iter().filter(|n| own.iter().any(|(c, k)| is(&plain(n), c, k))).collect()
    }

    /// The kind of creature this names, and whose it is.
    fn kind_of(&self, name: &str) -> Result<(String, KindDef), String> {
        let mut found = self.kinds().filter(|(c, k)| is(name, c, &k.name));
        let short: String = name.chars().take(30).collect();
        match (found.next(), found.next()) {
            (None, _) => Err(format!("There's no creature called {short} here.")),
            (Some((c, k)), None) => Ok((c.to_string(), k.clone())),
            (Some((c, _)), Some(_)) => Err(format!("More than one creation has a {short}: say whose, like {c}:{}.", short.replace(' ', "_"))),
        }
    }

    /// A creature as it is now.
    fn snap(&self, b: &Body, run: u64) -> Snap {
        let vm = self.vms.get(&b.creation);
        let same = vm.and_then(|vm| vm.kinds.iter().find(|k| k.name == b.kind)).is_some_and(|k| k.parts == b.parts);
        Snap {
            id: b.id,
            run: if b.id >= SUMMONED { 0 } else { run },
            creation: b.creation.clone(),
            kind: b.kind.clone(),
            born: b.born.clone(),
            pos: b.pos,
            yaw: b.yaw,
            home: b.home,
            speed: b.speed,
            wander: b.wander,
            parts: (!same).then(|| b.parts.clone()),
            fields: vm.and_then(|vm| vm.memory_of(b.id)),
        }
    }

    /// Whether this one is here, as itself and not another with its number.
    fn has(&self, herd: &Herd, s: &Snap) -> bool {
        herd.bodies.contains_key(&s.id) && (s.id >= SUMMONED || s.run == self.shared.lock().unwrap().herd_run)
    }

    /// Why there's no bringing this one back, if there isn't.
    fn room_for(&self, herd: &Herd, s: &Snap) -> Result<KindDef, String> {
        let kind = self.vms.get(&s.creation).and_then(|vm| vm.kinds.iter().find(|k| k.name == s.kind)).ok_or_else(|| format!("{} isn't here to come back: its creation doesn't run or no longer has one.", s.kind))?;
        if herd.bodies.values().filter(|b| b.creation == s.creation).count() >= MAX_CREATURES {
            return Err(format!("There are {MAX_CREATURES} creatures of the one {}'s from already, which is the most.", s.kind));
        }
        Ok(kind.clone())
    }

    /// The one its creation has brought since in this one's place, to keep
    /// their number up.
    fn stand_in(&self, herd: &Herd, s: &Snap) -> Option<u64> {
        let count = self.vms.get(&s.creation)?.kinds.iter().find(|k| k.name == s.born)?.count as usize;
        let same: Vec<&Body> = herd.bodies.values().filter(|b| b.creation == s.creation && b.born == s.born).collect();
        let newest = same.last().filter(|b| same.len() >= count && s.run == self.shared.lock().unwrap().herd_run && b.id > s.id)?;
        (newest.kind == newest.born && newest.rider.is_none()).then_some(newest.id)
    }

    /// Puts one back as it stood, under its own id where nobody has that now.
    fn put_back(&mut self, herd: &mut Herd, s: &Snap) -> Result<u64, String> {
        let kind = self.room_for(herd, s)?;
        let run = self.shared.lock().unwrap().herd_run();
        let new = herd.spawn(&s.creation, &kind, s.pos);
        let mut b = herd.bodies.remove(&new).unwrap();
        if s.id >= SUMMONED || s.run == run && !herd.bodies.contains_key(&s.id) {
            b.id = s.id;
        }
        (b.born, b.yaw, b.home, b.speed, b.wander) = (s.born.clone(), s.yaw, s.home, s.speed, s.wander);
        if let Some(parts) = &s.parts {
            b.parts = parts.clone();
        }
        let id = b.id;
        herd.bodies.insert(id, b);
        if let (Some(f), Some(vm)) = (&s.fields, self.vms.get_mut(&s.creation)) {
            // with its fields it goes on from there, and never hears `spawned`
            vm.restore(herd, &s.creation, &[(id, f.clone())].into());
        }
        self.keep(herd, id);
        Ok(id)
    }

    /// Keeps one a command brought with the world, as it is now.
    fn keep(&mut self, herd: &Herd, id: u64) {
        let Some(b) = herd.bodies.get(&id).filter(|_| id >= SUMMONED) else { return };
        let snap = self.snap(b, 0);
        let mut sh = self.shared.lock().unwrap();
        sh.arrived.insert(id);
        if sh.store.summoned.get(&id) != Some(&snap) {
            sh.store.summoned.insert(id, snap);
            sh.store.dirty = true;
        }
    }

    /// Brings back the summoned creatures of a world that just started, and
    /// now and then writes down how each of them is.
    pub(crate) fn keep_summoned(&mut self, herd: &mut Herd) {
        {
            // scores, tags and data on creatures that are gone would fill the world's limit
            let mut sh = self.shared.lock().unwrap();
            sh.marks_look += 1;
            if sh.marks_look.is_multiple_of(600) && !sh.store.marks.is_empty() {
                sh.store.marks.run = sh.herd_run;
                let store = &mut sh.store;
                let summoned = &store.summoned;
                if store.marks.drop_gone(|id| if id >= SUMMONED { summoned.contains_key(&id) } else { herd.bodies.contains_key(&id) }) {
                    store.dirty = true;
                    sh.marks_seen = None;
                }
            }
        }
        let (ids, write): (Vec<(u64, bool)>, bool) = {
            let mut sh = self.shared.lock().unwrap();
            if sh.store.summoned.is_empty() {
                return;
            }
            sh.summoned_look = (sh.summoned_look + 1) % WRITE;
            if !sh.summoned_look.is_multiple_of(LOOK) {
                return;
            }
            (sh.store.summoned.keys().map(|id| (*id, sh.arrived.contains(id))).collect(), sh.summoned_look == 0)
        };
        for (id, arrived) in ids {
            if herd.bodies.contains_key(&id) {
                if write {
                    self.keep(herd, id);
                }
            } else if arrived {
                // its creation let it go
                let mut sh = self.shared.lock().unwrap();
                sh.store.summoned.remove(&id);
                sh.store.dirty = true;
            } else {
                // one whose creation isn't running waits till it does
                let s = self.shared.lock().unwrap().store.summoned.get(&id).cloned();
                let _ = s.map(|s| self.put_back(herd, &s));
            }
        }
    }
}

// ---------- the commands ----------

impl Hands<'_> {
    /// `/summon`: a creature, where it's said.
    pub(super) fn summon(&mut self, name: &str, at: Vec3, by: u32) -> Done {
        let brought = self.scripts.kind_of(name).and_then(|(creation, kind)| {
            self.voxels.ensure(crate::world::key_of(at.x.floor() as i32, at.z.floor() as i32));
            let pos = crate::script::clear_of(self.voxels, kind.half, at);
            let id = {
                let mut sh = self.scripts.shared.lock().unwrap();
                sh.store.summons += 1;
                sh.store.dirty = true;
                SUMMONED + sh.store.summons
            };
            let yaw = (id - SUMMONED) as f32 * 2.1 % 6.28;
            let s = Snap { id, run: 0, creation, kind: kind.name.clone(), born: String::new(), pos, yaw, home: if kind.home_here { pos } else { kind.home }, speed: kind.speed, wander: true, parts: None, fields: None };
            self.scripts.put_back(self.herd, &s).map(|_| s)
        });
        match brought {
            Ok(s) => {
                self.tell(by, format!("Summoned {} at {}.", a(&s.kind), s.pos.floor().as_ivec3().to_array().map(|n| n.to_string()).join(", ")));
                self.beside.lives.push(Life::Came(s));
                Done::all(1)
            }
            Err(why) => {
                self.tell(by, why);
                Done::not()
            }
        }
    }

    /// Takes a creature away as its creation's own `remove` does, with what
    /// it was written down.
    fn take_away(&mut self, id: u64) -> Option<String> {
        let run = self.scripts.shared.lock().unwrap().herd_run();
        let snap = self.scripts.snap(self.herd.bodies.get(&id)?, run);
        // whoever's riding it finds they aren't (`game::riding`)
        if let Some(rider) = self.herd.bodies.remove(&id).and_then(|b| b.rider) {
            self.herd.riders.remove(&rider);
        }
        let mut sh = self.scripts.shared.lock().unwrap();
        if sh.store.summoned.remove(&id).is_some() {
            sh.store.dirty = true;
        }
        drop(sh);
        let kind = snap.kind.clone();
        self.beside.lives.push(Life::Went(snap));
        Some(kind)
    }

    /// `/kill` for a creature.
    pub(super) fn end_creature(&mut self, id: u64, by: u32) -> Done {
        match self.take_away(id) {
            Some(kind) => {
                self.tell(by, format!("Killed {}.", a(&kind)));
                Done::all(1)
            }
            None => {
                self.tell(by, "It's gone already.");
                Done::not()
            }
        }
    }

    /// `/kill` for a player: a fall like any other, which can't be undone.
    pub(super) fn end_player(&mut self, to: u32, by: u32) -> Done {
        let who = self.name(to);
        if !self.survival(to) || self.here.iter().any(|p| p.id == to && p.watching) {
            self.tell(by, format!("{who} isn't playing survival, so nothing hurts them."));
            return Done::not();
        }
        self.scripts.shared.lock().unwrap().health.push((to, -10_000.0, 0.0));
        if to != by {
            self.tell(by, format!("Killed {who}."));
        }
        Done::all(1)
    }

    /// Why this can't be done to a creature, if it can't.
    pub fn stuck(&self, l: &Life) -> Option<String> {
        match l {
            Life::Went(s) if !self.scripts.has(self.herd, s) => Some(format!("The {} is gone already.", s.kind)),
            Life::Went(_) => None,
            Life::Came(s) => self.scripts.room_for(self.herd, s).err(),
        }
    }

    /// Puts back what commands did to creatures, as far as it goes.
    pub fn put_lives(&mut self, all: &[Life]) {
        for l in all {
            let why = self.stuck(l).or_else(|| match l {
                Life::Went(s) => {
                    self.take_away(s.id);
                    None
                }
                Life::Came(s) => {
                    self.voxels.ensure(crate::world::key_of(s.pos.x.floor() as i32, s.pos.z.floor() as i32));
                    // its creation may have brought another to keep the numbers up
                    let another = self.scripts.stand_in(self.herd, s);
                    match self.scripts.put_back(self.herd, s) {
                        Ok(id) => {
                            another.map(|a| self.take_away(a));
                            let run = self.scripts.shared.lock().unwrap().herd_run();
                            self.beside.lives.push(Life::Came(Snap { id, run: if id >= SUMMONED { 0 } else { run }, ..s.clone() }));
                            None
                        }
                        Err(why) => Some(why),
                    }
                }
            });
            if let Some(why) = why.filter(|w| !self.beside.why.contains(w)) {
                self.beside.why.push(why);
            }
        }
    }
}
