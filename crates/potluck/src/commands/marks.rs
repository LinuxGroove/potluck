//! What commands keep about players and creatures: scores (`/scoreboard`),
//! tags (`/tag`) and teams (`/team`), and how `/undo` puts them back
//! (docs/commands-plan.md, sections 7 and 11). They're saved with the world
//! in its `Store`, and selectors and `/execute if score` go by them.

use std::collections::{BTreeMap, BTreeSet};

use potluck_commands::Is;
use serde::{Deserialize, Serialize};

use super::creatures::{Creature, SUMMONED};
use super::{Asked, Done, Hands, Player};

/// The most objectives, teams and tags on one, and how many scores and tags
/// there are in all.
const MOST: usize = 64;
const MOST_KEPT: usize = 10_000;
/// Scores stop here either way.
pub const MAX_SCORE: i64 = i32::MAX as i64;

pub static NONE: Marks = Marks { run: 0, objectives: BTreeMap::new(), teams: BTreeSet::new(), members: BTreeMap::new(), tags: BTreeMap::new(), data: BTreeMap::new() };

/// Everything commands keep here, by who has it (`Holder::key`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Marks {
    /// The run of the world creatures' ids are from.
    #[serde(skip)]
    pub run: u64,
    objectives: BTreeMap<String, BTreeMap<String, i64>>,
    teams: BTreeSet<String>,
    members: BTreeMap<String, String>,
    tags: BTreeMap<String, BTreeSet<String>>,
    /// What `/data` keeps, by `Holder::key` or `data::key_of`; never empty.
    data: BTreeMap<String, serde_json::Value>,
}

/// Something with scores, tags and a team.
#[derive(Clone, Debug, PartialEq)]
pub struct Holder {
    /// `p:` and a player's name, `s:` and a summoned creature's id, `w:` and
    /// another's with the run it's from, or a made-up name after a `#`.
    pub key: String,
    /// What it's called.
    pub name: String,
}

impl Holder {
    pub fn player(p: &Player) -> Holder {
        Holder { key: format!("p:{}", p.name.trim()), name: p.name.trim().to_string() }
    }
}

/// Names are the same however they're written.
fn norm(key: &str) -> String {
    if key.starts_with("p:") { key.to_lowercase() } else { key.to_string() }
}

/// One thing kept.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum What {
    Objective(String),
    /// A score, by its objective.
    Score(String),
    Team(String),
    /// Which team someone's in.
    Member,
    Tag(String),
    /// What `/data` keeps at this path, as JSON.
    Data(String),
}

/// One thing a command changed. What's kept is None where there's nothing;
/// a score is its number, a member's their team, and the rest "".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Mark {
    pub what: What,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub who: String,
    /// What to call it, where `who` doesn't say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub was: Option<String>,
    pub now: Option<String>,
}

impl Mark {
    /// Whether this took a whole objective or team away, or any data.
    pub fn takes_all(&self) -> bool {
        matches!(self.what, What::Objective(_) | What::Team(_)) && self.now.is_none() || matches!(&self.what, What::Data(p) if self.now.is_none() || p.is_empty())
    }

    /// Changes the name of the player it's about.
    pub fn each_name(&mut self, to: &dyn Fn(&str) -> String) {
        if let Some(n) = self.who.strip_prefix("p:") {
            self.who = format!("p:{}", to(n));
        }
        // a player's name may be among what's kept, by itself
        if let What::Data(_) = self.what {
            for v in [&mut self.was, &mut self.now].into_iter().flatten() {
                if let Ok(mut all) = serde_json::from_str(v) {
                    super::creatures::each_word(&mut all, to);
                    *v = all.to_string();
                }
            }
        }
    }

    fn said(&self, done: bool) -> String {
        let verb = |now: &'static str, then: &'static str| if done { then } else { now };
        let name = if self.name.is_empty() { self.who.strip_prefix("p:").unwrap_or(&self.who) } else { &self.name };
        match (&self.what, &self.now) {
            (What::Objective(o), Some(_)) => format!("{} the objective {o}", verb("makes", "made")),
            (What::Objective(o), None) => format!("{} the objective {o}", verb("removes", "removed")),
            (What::Score(o), Some(n)) => format!("{} {name}'s {o} to {n}", verb("sets", "set")),
            (What::Score(o), None) => format!("{} {name}'s {o}", verb("clears", "cleared")),
            (What::Team(t), Some(_)) => format!("{} team {t}", verb("makes", "made")),
            (What::Team(t), None) => format!("{} team {t}", verb("removes", "removed")),
            (What::Member, Some(t)) => format!("{} {name} in team {t}", verb("puts", "put")),
            (What::Member, None) => format!("{} {name} out of their team", verb("takes", "took")),
            (What::Tag(t), Some(_)) => format!("{} {name} {t}", verb("tags", "tagged")),
            (What::Data(p), now) => {
                let place = if p.is_empty() { format!("{name}'s data") } else { format!("{name}'s {p}") };
                now.as_ref().map_or_else(|| format!("{} {place}", verb("removes", "removed")), |v| format!("{} {place} to {}", verb("sets", "set"), super::data::short(v, 60)))
            }
            (What::Tag(t), None) => format!("{} the tag {t} off {name}", verb("takes", "took")),
        }
    }
}

/// What a few of these do, or did.
pub fn said(all: &[Mark], done: bool) -> Vec<String> {
    const FEW: usize = 6;
    let mut out: Vec<String> = all.iter().take(FEW).map(|m| m.said(done)).collect();
    if all.len() > FEW {
        out.push(format!("{} more like that", all.len() - FEW));
    }
    out
}

impl Marks {
    /// A copy for looking things up in this run of the world.
    pub fn of_run(&self, run: u64) -> Marks {
        Marks { run, ..self.clone() }
    }

    /// A creature, by its id.
    pub fn creature(&self, c: &Creature) -> Holder {
        let key = if c.id >= SUMMONED { format!("s:{}", c.id) } else { format!("w:{}:{}", self.run, c.id) };
        Holder { key, name: format!("the {}", c.kind) }
    }

    pub fn has_objective(&self, name: &str) -> bool {
        self.objectives.contains_key(name)
    }

    pub fn score(&self, who: &Holder, objective: &str) -> Option<i64> {
        self.objectives.get(objective)?.get(&norm(&who.key)).copied()
    }

    /// Whether this one has these scores, tags and team.
    pub fn fits(&self, who: &Holder, s: &potluck_commands::Selector) -> bool {
        let key = norm(&who.key);
        let tags = self.tags.get(&key);
        let tag = |i: &Is| if i.what.is_empty() { tags.is_none_or(BTreeSet::is_empty) } else { tags.is_some_and(|t| t.contains(&i.what)) };
        let team = self.members.get(&key).map_or("", String::as_str);
        let in_it = |i: &Is| i.what == team;
        s.tag.iter().all(|i| tag(i) != i.not)
            && s.team.iter().filter(|i| i.not).all(|i| !in_it(i))
            && (s.team.iter().all(|i| i.not) || s.team.iter().any(|i| !i.not && in_it(i)))
            && s.scores.iter().all(|(o, r)| self.score(who, o).is_some_and(|n| r.holds(n)))
    }

    /// What `/data` keeps under this key.
    pub fn data(&self, key: &str) -> Option<&serde_json::Value> {
        self.data.get(&norm(key))
    }

    /// The names it stores things under.
    pub fn stored(&self) -> impl Iterator<Item = &str> {
        self.data.keys().filter_map(|k| k.strip_prefix('@'))
    }

    /// Someone's tags, team and scores, for `/data` to read.
    pub fn about(&self, who: &Holder, all: &mut serde_json::Map<String, serde_json::Value>) {
        let key = norm(&who.key);
        if let Some(t) = self.tags.get(&key) {
            all.insert("tags".into(), serde_json::json!(t));
        }
        if let Some(t) = self.members.get(&key) {
            all.insert("team".into(), serde_json::json!(t));
        }
        let scores: BTreeMap<&String, i64> = self.objectives.iter().filter_map(|(o, s)| Some((o, *s.get(&key)?))).collect();
        if !scores.is_empty() {
            all.insert("scores".into(), serde_json::json!(scores));
        }
    }

    /// Whether there's room to keep this here.
    pub fn room(&self, key: &str, to: &serde_json::Value) -> Result<(), String> {
        use super::data::{MOST_IN_ALL, MOST_ON_ONE, MOST_STORED};
        let key = norm(key);
        let size = to.to_string().len();
        let most = if key.starts_with('@') { MOST_STORED } else { MOST_ON_ONE };
        if size > most {
            return Err(format!("That comes to more than the {} KB one keeps.", most / 1024));
        }
        let rest: usize = self.data.iter().filter(|(k, _)| **k != key).map(|(_, v)| v.to_string().len()).sum();
        if rest + size > MOST_IN_ALL {
            return Err(format!("This world keeps {} KB of data at most.", MOST_IN_ALL / 1024));
        }
        if key.starts_with('@') && !self.data.contains_key(&key) && self.stored().count() >= MOST {
            return Err(format!("A world stores things under {MOST} names at most."));
        }
        Ok(())
    }

    fn get(&self, what: &What, who: &str) -> Option<String> {
        let key = norm(who);
        let there = |on: bool| on.then(String::new);
        match what {
            What::Objective(o) => there(self.objectives.contains_key(o)),
            What::Score(o) => self.objectives.get(o)?.get(&key).map(i64::to_string),
            What::Team(t) => there(self.teams.contains(t)),
            What::Member => self.members.get(&key).cloned(),
            What::Data(p) => {
                let path = potluck_commands::path::read(p)?;
                super::data::at(self.data.get(&key)?, &path).map(|v| v.to_string())
            }
            What::Tag(t) => there(self.tags.get(&key).is_some_and(|all| all.contains(t))),
        }
    }

    /// Keeps something, or no longer. What goes with an objective or a team
    /// that isn't there stays out.
    fn put(&mut self, what: &What, who: &str, to: Option<&str>) {
        let key = norm(who);
        match (what, to) {
            (What::Objective(o), Some(_)) => _ = self.objectives.entry(o.clone()).or_default(),
            (What::Objective(o), None) => _ = self.objectives.remove(o),
            (What::Score(o), to) => {
                if let Some(all) = self.objectives.get_mut(o) {
                    match to.and_then(|n| n.parse().ok()) {
                        Some(n) => _ = all.insert(key, n),
                        None => _ = all.remove(&key),
                    }
                }
            }
            (What::Team(t), Some(_)) => _ = self.teams.insert(t.clone()),
            (What::Team(t), None) => _ = self.teams.remove(t),
            (What::Member, Some(t)) if self.teams.contains(t) => _ = self.members.insert(key, t.to_string()),
            (What::Member, Some(_)) => {}
            (What::Member, None) => _ = self.members.remove(&key),
            (What::Data(p), to) => {
                let Some(path) = potluck_commands::path::read(p) else { return };
                let mut all = self.data.remove(&key).unwrap_or_else(|| serde_json::json!({}));
                super::data::put(&mut all, &path, to.and_then(|t| serde_json::from_str(t).ok()));
                if all.as_object().is_some_and(|o| !o.is_empty()) {
                    self.data.insert(key, all);
                }
            }
            (What::Tag(t), Some(_)) => _ = self.tags.entry(key).or_default().insert(t.clone()),
            (What::Tag(t), None) => {
                if let Some(all) = self.tags.get_mut(&key) {
                    all.remove(t);
                    if all.is_empty() {
                        self.tags.remove(&key);
                    }
                }
            }
        }
    }

    /// Everything that goes with an objective or a team, then itself.
    fn whole(&self, what: &What) -> Vec<(What, String)> {
        let with: Vec<(What, String)> = match what {
            What::Objective(o) => self.objectives.get(o).into_iter().flatten().map(|(k, _)| (What::Score(o.clone()), k.clone())).collect(),
            What::Team(t) => self.members.iter().filter(|(_, m)| *m == t).map(|(k, _)| (What::Member, k.clone())).collect(),
            _ => vec![],
        };
        with.into_iter().chain([(what.clone(), String::new())]).collect()
    }

    /// Why there's no keeping one more of these, if there isn't.
    fn full(&self, what: &What, who: &str) -> Option<String> {
        if self.get(what, who).is_some() {
            return None;
        }
        let kept = self.objectives.values().map(BTreeMap::len).sum::<usize>() + self.members.len() + self.tags.values().map(BTreeSet::len).sum::<usize>();
        match what {
            What::Objective(_) if self.objectives.len() >= MOST => Some(format!("A world has {MOST} objectives at most.")),
            What::Team(_) if self.teams.len() >= MOST => Some(format!("A world has {MOST} teams at most.")),
            What::Tag(_) if self.tags.get(&norm(who)).is_some_and(|t| t.len() >= MOST) => Some(format!("One can have {MOST} tags at most.")),
            What::Score(_) | What::Tag(_) | What::Member if kept >= MOST_KEPT => Some(format!("This world keeps {MOST_KEPT} scores, tags and team members already, and that's the most.")),
            _ => None,
        }
    }

    /// Puts back what commands changed, the newest first, but for what has
    /// changed since (unless `force`). Gives what that changes, and how many
    /// stay.
    pub fn back(&self, all: &[Mark], force: bool) -> (Vec<Mark>, u32) {
        let mut to = self.clone();
        let (mut out, mut stay): (Vec<Mark>, u32) = (vec![], 0);
        for m in all {
            let is = to.get(&m.what, &m.who);
            if is == m.was {
                continue;
            }
            // an objective or a team goes only with nothing left in it
            let kept = m.was.is_none() && to.whole(&m.what).len() > 1;
            if !force && (is != m.now || kept) {
                stay += 1;
                continue;
            }
            for (what, who) in if m.was.is_none() && matches!(m.what, What::Objective(_) | What::Team(_)) { to.whole(&m.what) } else { vec![(m.what.clone(), m.who.clone())] } {
                let was = to.get(&what, &who);
                to.put(&what, &who, m.was.as_deref());
                let now = to.get(&what, &who);
                if was != now {
                    out.push(Mark { name: m.name.clone(), what, who, was, now });
                }
            }
        }
        (out, stay)
    }

    /// As it's kept with a world that starts again: other creatures have the
    /// ids of the ones no command brought.
    pub fn tidy(&mut self, summoned: impl Fn(u64) -> bool) {
        let stays = |k: &String| !k.starts_with("w:") && k.strip_prefix("s:").is_none_or(|id| id.parse().is_ok_and(&summoned));
        self.objectives.values_mut().for_each(|o| o.retain(|k, _| stays(k)));
        self.members.retain(|k, _| stays(k));
        self.tags.retain(|k, _| stays(k));
        self.data.retain(|k, _| stays(k));
    }

    /// Lets go of what's kept for creatures that are gone, so it doesn't fill
    /// the world's limit: `here` says whether one (by its id) is still about.
    /// Returns whether anything went.
    pub fn drop_gone(&mut self, here: impl Fn(u64) -> bool) -> bool {
        let run = self.run;
        let stays = |k: &String| match k.split_once(':') {
            Some(("w", rest)) => rest.split_once(':').is_none_or(|(r, id)| r.parse::<u64>().is_ok_and(|r| r != run) || id.parse().is_ok_and(&here)),
            Some(("s", id)) => id.parse().is_ok_and(&here),
            _ => true,
        };
        let before = (self.members.len(), self.tags.len(), self.data.len(), self.objectives.values().map(BTreeMap::len).sum::<usize>());
        self.objectives.values_mut().for_each(|o| o.retain(|k, _| stays(k)));
        self.members.retain(|k, _| stays(k));
        self.tags.retain(|k, _| stays(k));
        self.data.retain(|k, _| stays(k));
        before != (self.members.len(), self.tags.len(), self.data.len(), self.objectives.values().map(BTreeMap::len).sum::<usize>())
    }

    /// Nothing about any player, for a world that's shared.
    pub fn without_players(&mut self) {
        let stays = |k: &String| !k.starts_with("p:");
        self.objectives.values_mut().for_each(|o| o.retain(|k, _| stays(k)));
        self.members.retain(|k, _| stays(k));
        self.tags.retain(|k, _| stays(k));
        self.data.retain(|k, _| stays(k));
    }

    pub fn is_empty(&self) -> bool {
        self.objectives.is_empty() && self.teams.is_empty() && self.tags.is_empty() && self.data.is_empty()
    }
}

/// What `/scoreboard players operation` does, by the sign it's typed with.
pub const SIGNS: [(&str, &[&str]); 9] = [("=", &[]), ("+=", &[]), ("-=", &[]), ("*=", &[]), ("/=", &[]), ("%=", &[]), ("<", &[]), (">", &[]), ("><", &[])];
/// How `/execute if score` compares.
pub const COMPARES: [(&str, &[&str]); 5] = [("=", &["=="]), ("<", &[]), ("<=", &[]), (">", &[]), (">=", &[])];

pub fn compare(sign: &str, a: i64, b: i64) -> bool {
    match sign {
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        ">=" => a >= b,
        _ => a == b,
    }
}

/// What these commands ask for, with whoever they're about as typed ("" is
/// whoever runs it).
#[derive(Clone, Debug, PartialEq)]
pub enum How {
    Objective { name: String, on: bool },
    Objectives,
    Set { who: String, objective: String, to: i64 },
    Add { who: String, objective: String, by: i64 },
    Get { who: String, objective: String },
    /// One score, or all of them.
    Reset { who: String, objective: Option<String> },
    Operate { who: String, objective: String, sign: &'static str, from: String, other: String },
    Scores { who: String },
    Tag { who: String, tag: String, on: bool },
    Tags { who: String },
    Team { name: String, on: bool },
    /// Into a team, or out of the one they're in.
    Join { who: String, team: Option<String> },
    Teams,
    Members { name: String },
}

impl How {
    /// Whoever it's about, where it's about someone.
    pub fn who(&mut self) -> Option<&mut String> {
        match self {
            How::Set { who, .. } | How::Add { who, .. } | How::Get { who, .. } | How::Reset { who, .. } | How::Operate { who, .. } | How::Scores { who } | How::Tag { who, .. } | How::Tags { who } | How::Join { who, .. } => Some(who),
            _ => None,
        }
    }
}

/// Whoever a name is, or a made-up one.
pub fn holder(ask: &Asked, name: &str) -> Result<Holder, String> {
    if name.starts_with('#') {
        return Ok(Holder { key: name.to_string(), name: name.to_string() });
    }
    match super::creatures::named(ask.creatures, name) {
        Some(c) => Ok(ask.marks.creature(c)),
        None => super::whom(ask.here, ask.who.id, name).map(Holder::player),
    }
}

fn no_objective(name: &str) -> String {
    format!("There's no objective called {name}: /scoreboard objectives add {name} makes it.")
}

impl crate::script::GameShared {
    /// What commands keep in this world now, copied only when it's changed.
    pub fn marks(&mut self) -> std::sync::Arc<Marks> {
        let run = self.herd_run;
        if let Some((_, m)) = self.marks_seen.as_ref().filter(|(r, _)| *r == run) {
            return m.clone();
        }
        let m = std::sync::Arc::new(self.store.marks.of_run(run));
        self.marks_seen = Some((run, m.clone()));
        m
    }
}

impl Hands<'_> {
    /// What commands keep in this world now.
    pub fn marks(&self) -> std::sync::Arc<Marks> {
        self.scripts.shared.lock().unwrap().marks()
    }

    /// Changes these, one after another, and notes what each was.
    pub(super) fn put_marks(&mut self, all: Vec<Mark>) {
        let mut sh = self.scripts.shared.lock().unwrap();
        sh.marks_seen = None;
        for mut m in all {
            m.was = sh.store.marks.get(&m.what, &m.who);
            sh.store.marks.put(&m.what, &m.who, m.now.as_deref());
            m.now = sh.store.marks.get(&m.what, &m.who);
            if m.was != m.now {
                sh.store.dirty = true;
                self.beside.marks.push(m);
            }
        }
    }

    /// Does what one of these commands asks for. `who` and `from` are the
    /// ones it's about.
    pub(super) fn mark(&mut self, by: u32, how: How, who: Option<Holder>, from: Option<Holder>) -> Done {
        match self.marked(how, who, from) {
            Ok((text, count)) => {
                self.tell(by, text);
                Done::all(count)
            }
            Err(why) => {
                self.tell(by, why);
                Done::not()
            }
        }
    }

    fn marked(&mut self, how: How, who: Option<Holder>, from: Option<Holder>) -> Result<(String, u32), String> {
        let marks = self.marks();
        let who = who.unwrap_or(Holder { key: String::new(), name: String::new() });
        let name = who.name.clone();
        // those who are here as they write their names
        let called = |k: &str| match k.strip_prefix("p:") {
            Some(n) => self.here.iter().map(|p| p.name.trim()).find(|h| h.to_lowercase() == n).unwrap_or(n).to_string(),
            None if k.starts_with('#') => k.to_string(),
            None => "a creature".to_string(),
        };
        let list = |what: &str, all: Vec<String>| {
            const FEW: usize = 20;
            let more = if all.len() > FEW { format!(" and {} more", all.len() - FEW) } else { String::new() };
            if all.is_empty() { format!("{what}: none.") } else { format!("{what}: {}{more}.", all[..all.len().min(FEW)].join(", ")) }
        };
        let known = |o: &str| if marks.has_objective(o) { Ok(()) } else { Err(no_objective(o)) };
        let one = |what: What, h: &Holder, now: Option<String>| Mark { what, name: if h.key.starts_with(['s', 'w']) { h.name.clone() } else { String::new() }, who: h.key.clone(), was: None, now };
        let score = |h: &Holder, o: &str, n: i64| one(What::Score(o.to_string()), h, Some(n.clamp(-MAX_SCORE, MAX_SCORE).to_string()));
        let (text, changes) = match how {
            How::Objective { name, on } => {
                let what = What::Objective(name.clone());
                match (marks.get(&what, "").is_some(), on) {
                    (true, true) => return Err(format!("There's an objective called {name} already.")),
                    (false, false) => return Err(no_objective(&name)),
                    _ => {}
                }
                (format!("{} the objective {name}.", if on { "Made" } else { "Removed" }), self.all_of(&marks, what, on))
            }
            How::Team { name, on } => {
                let what = What::Team(name.clone());
                match (marks.get(&what, "").is_some(), on) {
                    (true, true) => return Err(format!("There's a team called {name} already.")),
                    (false, false) => return Err(format!("There's no team called {name}.")),
                    _ => {}
                }
                (format!("{} team {name}.", if on { "Made" } else { "Removed" }), self.all_of(&marks, what, on))
            }
            How::Objectives => return Ok((list("Objectives", marks.objectives.keys().cloned().collect()), 0)),
            How::Teams => return Ok((list("Teams", marks.teams.iter().map(|t| format!("{t} ({})", marks.members.values().filter(|m| *m == t).count())).collect()), 0)),
            How::Members { name } => {
                if !marks.teams.contains(&name) {
                    return Err(format!("There's no team called {name}."));
                }
                return Ok((list(&format!("Team {name}"), marks.members.iter().filter(|(_, t)| **t == name).map(|(k, _)| called(k)).collect()), 0));
            }
            How::Get { objective, .. } => {
                known(&objective)?;
                let n = marks.score(&who, &objective).ok_or_else(|| format!("{name} has no {objective} score."))?;
                return Ok((format!("{name}'s {objective} is {n}."), 0));
            }
            How::Scores { .. } => {
                let key = norm(&who.key);
                return Ok((list(&format!("{name}'s scores"), marks.objectives.iter().filter_map(|(o, all)| Some(format!("{o} {}", all.get(&key)?))).collect()), 0));
            }
            How::Tags { .. } => return Ok((list(&format!("{name}'s tags"), marks.tags.get(&norm(&who.key)).into_iter().flatten().cloned().collect()), 0)),
            How::Set { objective, to, .. } => {
                known(&objective)?;
                (format!("{name}'s {objective} is {to}."), vec![score(&who, &objective, to)])
            }
            How::Add { objective, by, .. } => {
                known(&objective)?;
                let n = (marks.score(&who, &objective).unwrap_or(0) + by).clamp(-MAX_SCORE, MAX_SCORE);
                (format!("{name}'s {objective} is {n}."), vec![score(&who, &objective, n)])
            }
            How::Reset { objective, .. } => {
                if let Some(o) = &objective {
                    known(o)?;
                }
                let all: Vec<Mark> = marks.objectives.keys().filter(|o| objective.as_ref().is_none_or(|x| x == *o) && marks.score(&who, o).is_some()).map(|o| one(What::Score(o.clone()), &who, None)).collect();
                if all.is_empty() {
                    return Err(format!("{name} has no {} to clear.", objective.map_or("scores".into(), |o| format!("{o} score"))));
                }
                (format!("Cleared {name}'s {}.", objective.unwrap_or("scores".into())), all)
            }
            How::Operate { objective, sign, other, .. } => {
                let from = from.ok_or("Say whose score to go by.")?;
                known(&objective)?;
                known(&other)?;
                let b = marks.score(&from, &other).ok_or_else(|| format!("{} has no {other} score.", from.name))?;
                let a = marks.score(&who, &objective).unwrap_or(0);
                let n = match sign {
                    "+=" => a + b,
                    "-=" => a - b,
                    "*=" => a.saturating_mul(b),
                    "/=" | "%=" if b == 0 => return Err("Nothing divides by 0.".into()),
                    "/=" => a.div_euclid(b),
                    "%=" => a.rem_euclid(b),
                    "<" => a.min(b),
                    ">" => a.max(b),
                    _ => b,
                };
                let mut all = vec![score(&who, &objective, n)];
                if sign == "><" {
                    all.push(score(&from, &other, a));
                }
                (format!("{name}'s {objective} is {}.", n.clamp(-MAX_SCORE, MAX_SCORE)), all)
            }
            How::Tag { tag, on, .. } => {
                let what = What::Tag(tag.clone());
                match (marks.get(&what, &who.key).is_some(), on) {
                    (true, true) => return Err(format!("{name} has the tag {tag} already.")),
                    (false, false) => return Err(format!("{name} hasn't got the tag {tag}.")),
                    _ => {}
                }
                (if on { format!("Tagged {name} {tag}.") } else { format!("Took the tag {tag} off {name}.") }, vec![one(what, &who, on.then(String::new))])
            }
            How::Join { team, .. } => {
                let is = marks.members.get(&norm(&who.key));
                match &team {
                    Some(t) if !marks.teams.contains(t) => return Err(format!("There's no team called {t}: /team add {t} makes it.")),
                    Some(t) if is == Some(t) => return Err(format!("{name} is in team {t} already.")),
                    None if is.is_none() => return Err(format!("{name} isn't in a team.")),
                    _ => {}
                }
                (team.as_ref().map_or(format!("{name} left their team."), |t| format!("{name} is in team {t}.")), vec![one(What::Member, &who, team)])
            }
        };
        // others read these in lists
        let hidden = |name: &str| {
            let words = name.replace(['_', '-', '.', '+', '#'], " ");
            self.chat.mask(&words) != words
        };
        if changes.iter().any(|m| m.now.is_some() && (m.who.starts_with('#') && hidden(&m.who) || matches!(&m.what, What::Objective(n) | What::Team(n) | What::Tag(n) if hidden(n)))) {
            return Err("Pick another name: chat hides a word in that one.".into());
        }
        if let Some(why) = changes.iter().filter(|m| m.now.is_some()).find_map(|m| marks.full(&m.what, &m.who)) {
            return Err(why);
        }
        self.put_marks(changes);
        Ok((text, 1))
    }

    /// Making one of these, or taking it away with all that goes with it.
    fn all_of(&self, marks: &Marks, what: What, on: bool) -> Vec<Mark> {
        let all = if on { vec![(what, String::new())] } else { marks.whole(&what) };
        all.into_iter().map(|(what, who)| Mark { name: if who.starts_with(['s', 'w']) { "a creature".into() } else { String::new() }, what, who, was: None, now: on.then(String::new) }).collect()
    }
}

#[cfg(test)]
mod gone_tests {
    use super::*;

    #[test]
    fn what_is_kept_for_creatures_that_are_gone_is_let_go() {
        let mut m = Marks { run: 3, ..Default::default() };
        m.put(&What::Tag("seen".into()), "w:3:7", Some("1"));
        m.put(&What::Tag("seen".into()), "w:3:8", Some("1"));
        m.put(&What::Tag("seen".into()), "w:2:9", Some("1"));
        m.put(&What::Tag("seen".into()), "s:5", Some("1"));
        m.put(&What::Tag("seen".into()), "p:ken", Some("1"));
        assert!(m.drop_gone(|id| id == 7));
        assert!(m.get(&What::Tag("seen".into()), "w:3:7").is_some(), "one still about stays");
        assert!(m.get(&What::Tag("seen".into()), "w:3:8").is_none(), "one that's gone doesn't");
        assert!(m.get(&What::Tag("seen".into()), "s:5").is_none());
        assert!(m.get(&What::Tag("seen".into()), "p:ken").is_some(), "a player's stays");
        assert!(!m.drop_gone(|id| id == 7), "nothing more to let go");
    }

    #[test]
    fn another_world_never_shows_the_last_ones_scores() {
        let mut sh = crate::script::GameShared::default();
        sh.store.marks.put(&What::Tag("seen".into()), "p:ken", Some("1"));
        assert!(!sh.marks().is_empty());
        // leaving for a world where nothing's been marked
        sh.store = Default::default();
        sh.new_herd();
        assert!(sh.marks().is_empty(), "the last world's tags came along");
    }
}
