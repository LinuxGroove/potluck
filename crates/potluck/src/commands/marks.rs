//! What commands keep about players and creatures: scores (`/scoreboard`),
//! tags (`/tag`) and teams (`/team`), and how `/undo` puts them back
//! (docs/commands-plan.md, sections 7 and 11). They're saved with the world
//! in its `Store`, and selectors and `/execute if score` go by them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use potluck_commands::Is;
use serde::{Deserialize, Serialize};

use super::creatures::{Creature, SUMMONED};
use super::execute::Found;
use super::{Answer, Asked, Done, Hands, Player};

/// The most objectives, teams and tags on one, and how many scores and tags
/// there are in all.
const MOST: usize = 64;
const MOST_KEPT: usize = 10_000;
/// Scores stop here either way.
pub const MAX_SCORE: i64 = i32::MAX as i64;

pub static NONE: Marks = Marks { run: 0, home: String::new(), made: BTreeMap::new(), objectives: BTreeMap::new(), counting: BTreeMap::new(), open: BTreeMap::new(), shown: None, colors: BTreeMap::new(), teams: BTreeSet::new(), members: BTreeMap::new(), tags: BTreeMap::new(), data: BTreeMap::new() };

/// What these names are of, in errors and for Tab.
pub const OBJECTIVE: &str = "an objective";
pub const TEAM: &str = "a team";
pub const TAG: &str = "a tag";

/// What an objective can count by itself: falls, players they beat, and the
/// level they're at.
pub const COUNTS: [(&str, &[&str]); 3] = [(DEATHS, &["deathcount"]), (KILLS, &["playerkillcount"]), (LEVEL, &[])];
pub const DEATHS: &str = "deaths";
pub const KILLS: &str = "player_kills";
const LEVEL: &str = "level";

/// A team's colors, in the order of `waypoints::COLORS`, which has how each
/// looks. Games tell each other the place in it, so add at the end only.
pub const COLORS: [(&str, &[&str]); 8] = [("mint", &["aqua", "cyan"]), ("gold", &["yellow", "orange"]), ("red", &[]), ("violet", &["purple"]), ("blue", &[]), ("pink", &["magenta"]), ("green", &["lime"]), ("white", &[])];

/// How one of them looks, by its place from 1 (0 is none).
pub fn color(team: u8) -> Option<[u8; 3]> {
    crate::waypoints::COLORS.get((team as usize).checked_sub(1)?).map(|c| c.1)
}

/// Whose the scores on the screen are, as a creation's lines are somebody's.
pub const FROM: &str = "commands/scores";
const SIDEBAR: &str = "sidebar";
/// The most scores on the screen at once.
const MOST_SHOWN: usize = 10;

/// What's kept here by name, for Tab: by what it's a name of.
#[derive(Clone, Debug, Default)]
pub struct Names(pub BTreeMap<&'static str, Vec<String>>);
pub static NO_NAMES: Names = Names(BTreeMap::new());

/// Everything commands keep here, by who has it (`Holder::key`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Marks {
    /// The run of the world creatures' ids are from.
    #[serde(skip)]
    pub run: u64,
    /// The creation these are, or "" for the world's own.
    #[serde(skip)]
    pub home: String,
    /// What each creation's functions keep, by its id: names of its own, that
    /// others write with the id before them (`bedwars:points`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    made: BTreeMap<String, Marks>,
    objectives: BTreeMap<String, BTreeMap<String, i64>>,
    /// What an objective counts by itself (`COUNTS`), where it does.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    counting: BTreeMap<String, String>,
    /// Who may change a score of their own once, with `/trigger`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    open: BTreeMap<String, BTreeSet<String>>,
    /// The objective whose scores everyone sees.
    #[serde(skip_serializing_if = "Option::is_none")]
    shown: Option<String>,
    /// Teams' colors, of those that have one.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    colors: BTreeMap<String, String>,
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
    /// Whether they may answer one with `/trigger`, by its objective.
    Open(String),
    /// The objective whose scores everyone sees.
    Shown,
    Team(String),
    /// A team's color.
    Color(String),
    /// Which team someone's in.
    Member,
    Tag(String),
    /// What `/data` keeps at this path, as JSON.
    Data(String),
}

/// One thing a command changed. What's kept is None where there's nothing;
/// a score is its number, a member's their team, a team's color and the
/// objective shown their names, an objective what it counts by itself, and
/// the rest "".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Mark {
    /// The creation whose it is, or "" for the world's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub of: String,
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
        // a creation's are told from the world's as they're written
        let full = |n: &str| if self.of.is_empty() { n.to_string() } else { format!("{}:{n}", self.of) };
        match (&self.what, &self.now) {
            (What::Objective(o), Some(_)) => format!("{} the objective {}", verb("makes", "made"), full(o)),
            (What::Objective(o), None) => format!("{} the objective {}", verb("removes", "removed"), full(o)),
            (What::Score(o), Some(n)) => format!("{} {name}'s {} to {n}", verb("sets", "set"), full(o)),
            (What::Score(o), None) => format!("{} {name}'s {}", verb("clears", "cleared"), full(o)),
            (What::Open(o), Some(_)) => format!("{} {name} answer {}", verb("lets", "let"), full(o)),
            (What::Open(o), None) => format!("{} {name} answering {}", verb("stops", "stopped"), full(o)),
            (What::Shown, Some(o)) => format!("{} {} on the screen", verb("shows", "showed"), full(o)),
            (What::Shown, None) => format!("{} the scores off the screen", verb("takes", "took")),
            (What::Color(t), Some(c)) => format!("{} team {} {c}", verb("makes", "made"), full(t)),
            (What::Color(t), None) => format!("{} team {}'s color away", verb("takes", "took"), full(t)),
            (What::Team(t), Some(_)) => format!("{} team {}", verb("makes", "made"), full(t)),
            (What::Team(t), None) => format!("{} team {}", verb("removes", "removed"), full(t)),
            (What::Member, Some(t)) => format!("{} {name} in team {}", verb("puts", "put"), full(t)),
            (What::Member, None) => format!("{} {name} out of their team", verb("takes", "took")),
            (What::Tag(t), Some(_)) => format!("{} {name} {}", verb("tags", "tagged"), full(t)),
            (What::Data(p), now) => {
                let place = if p.is_empty() { format!("{name}'s data") } else { format!("{name}'s {p}") };
                now.as_ref().map_or_else(|| format!("{} {place}", verb("removes", "removed")), |v| format!("{} {place} to {}", verb("sets", "set"), super::data::short(v, 60)))
            }
            (What::Tag(t), None) => format!("{} the tag {} off {name}", verb("takes", "took"), full(t)),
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
    /// A creation's own, with nothing in them yet.
    pub fn new(home: &str, run: u64) -> Marks {
        Marks { home: home.to_string(), run, ..Marks::default() }
    }

    /// Whether a creation keeps anything here.
    pub fn keeps(&self, creation: &str) -> bool {
        self.home == creation || self.made.contains_key(creation)
    }

    /// The creations that keep something here.
    pub fn creations(&self) -> impl Iterator<Item = (&str, &Marks)> {
        self.made.iter().map(|(c, m)| (c.as_str(), m))
    }

    /// What these creations keep and nothing else, as the one's own where
    /// there's just one.
    pub fn only(&self, creations: &[String]) -> Marks {
        if let [one] = creations {
            return if self.keeps(one) { self.at(one).clone() } else { Marks::new(one, self.run) };
        }
        let made = self.made.iter().filter(|(c, _)| creations.contains(c)).map(|(c, m)| (c.clone(), m.clone())).collect();
        Marks { run: self.run, made, ..Marks::default() }
    }

    /// What this creation keeps ("" is these themselves).
    pub fn at(&self, creation: &str) -> &Marks {
        if creation.is_empty() || creation == self.home { self } else { self.made.get(creation).unwrap_or(&NONE) }
    }

    /// The same, to change.
    fn at_mut(&mut self, creation: &str) -> &mut Marks {
        if creation.is_empty() || creation == self.home {
            return self;
        }
        let run = self.run;
        self.made.entry(creation.to_string()).or_insert_with(|| Marks::new(creation, run))
    }

    /// What's in these, then what each creation keeps, with its id before it.
    fn with_made(&self, list: impl Fn(&Marks) -> Vec<String>) -> Vec<String> {
        let made = self.made.iter().flat_map(|(c, m)| list(m).into_iter().map(move |n| format!("{c}:{n}")));
        list(self).into_iter().chain(made).collect()
    }

    /// Whose a name is, as a selector writes it, and the name there.
    fn named<'a>(&'a self, name: &'a str) -> (&'a Marks, &'a str) {
        name.split_once(':').map_or((self, name), |(c, n)| (self.at(c), n))
    }

    /// Goes by this run of the world.
    pub fn set_run(&mut self, run: u64) {
        self.run = run;
        self.made.values_mut().for_each(|m| m.run = run);
    }

    /// Lets go of who may answer what, for those who aren't to stay.
    fn close(&mut self, stays: &dyn Fn(&String) -> bool) {
        self.open.values_mut().for_each(|o| o.retain(stays));
        self.open.retain(|_, o| !o.is_empty());
    }

    /// A creature, by its id.
    pub fn creature(&self, c: &Creature) -> Holder {
        let key = if c.id >= SUMMONED { format!("s:{}", c.id) } else { format!("w:{}:{}", self.run, c.id) };
        Holder { key, name: format!("the {}", c.kind) }
    }

    /// The names of all that's here, a creation's with its id before them.
    pub fn names(&self) -> Names {
        let once = |all: Vec<String>| all.into_iter().collect::<BTreeSet<String>>().into_iter().collect::<Vec<_>>();
        let made_up = self.objectives.values().flat_map(BTreeMap::keys).filter(|k| k.starts_with('#')).cloned().collect();
        Names(BTreeMap::from([
            (OBJECTIVE, self.with_made(|m| m.objectives.keys().cloned().collect())),
            (TEAM, self.with_made(|m| m.teams.iter().cloned().collect())),
            (TAG, once(self.with_made(|m| m.tags.values().flatten().cloned().collect()))),
            ("stored", self.with_made(|m| m.stored().map(str::to_string).collect())),
            ("#", once(made_up)),
        ]))
    }

    /// Whether someone may set a score of this, or why not.
    pub fn may_set(&self, of: &str, objective: &str) -> Result<(), String> {
        if !self.has_objective(objective) {
            return Err(no_objective(of, objective));
        }
        if self.counting.get(objective).is_some_and(|c| c == LEVEL) {
            return Err(format!("{objective} is always each player's level, so nothing else can set it."));
        }
        Ok(())
    }

    /// Whether any objective counts this by itself.
    fn counts(&self, what: &str) -> bool {
        self.counting.values().any(|c| c == what) || self.made.values().any(|m| m.counts(what))
    }

    /// Whether that would leave all of them as they are.
    fn is_counted(&self, what: &str, player: &str, to: i64) -> bool {
        let who = Holder { key: format!("p:{}", player.trim()), name: String::new() };
        self.counting.iter().filter(|(_, c)| *c == what).all(|(o, _)| self.score(&who, o) == Some(to)) && self.made.values().all(|m| m.is_counted(what, player, to))
    }

    /// Changes this player's score in every objective that counts this (only
    /// in these creations' own, where it's only theirs to know of).
    /// Returns whether that changed any.
    fn count(&mut self, what: &str, player: &str, only: &[String], to: &dyn Fn(i64) -> i64) -> bool {
        let mut changed = false;
        if only.is_empty() || only.contains(&self.home) {
            let who = Holder { key: format!("p:{}", player.trim()), name: String::new() };
            let all: Vec<String> = self.counting.iter().filter(|(_, c)| *c == what).map(|(o, _)| o.clone()).collect();
            for o in all {
                let (was, score) = (self.score(&who, &o), What::Score(o));
                let now = to(was.unwrap_or(0)).clamp(-MAX_SCORE, MAX_SCORE);
                if was != Some(now) && self.full(&score, &who.key).is_none() {
                    self.put(&score, &who.key, Some(&now.to_string()));
                    changed = true;
                }
            }
        }
        for m in self.made.values_mut() {
            changed |= m.count(what, player, only, to);
        }
        changed
    }

    pub fn has_objective(&self, name: &str) -> bool {
        self.objectives.contains_key(name)
    }

    pub fn score(&self, who: &Holder, objective: &str) -> Option<i64> {
        self.objectives.get(objective)?.get(&norm(&who.key)).copied()
    }

    pub fn has_tag(&self, who: &Holder, tag: &str) -> bool {
        self.get(&What::Tag(tag.into()), &who.key).is_some()
    }

    /// The scores shown, as lines under their name: those of players here and
    /// of made-up names, the highest first.
    fn sidebar<'a>(&self, here: impl Iterator<Item = &'a str>) -> Option<String> {
        let shown = self.shown.as_ref()?;
        let scores = self.objectives.get(shown)?;
        let plain = |n: &str| n.replace('_', " ");
        let made_up = scores.range("#".to_string()..).take_while(|(k, _)| k.starts_with('#')).map(|(k, n)| (plain(&k[1..]), *n));
        let mut all: Vec<(String, i64)> = here.filter_map(|p| Some((p.trim().to_string(), *scores.get(&norm(&format!("p:{}", p.trim())))?))).chain(made_up).collect();
        all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        all.truncate(MOST_SHOWN);
        Some(std::iter::once(plain(shown)).chain(all.into_iter().map(|(who, n)| format!("{who}  {n}"))).collect::<Vec<_>>().join("\n"))
    }

    /// Whether this one has these scores, tags and team.
    pub fn fits(&self, who: &Holder, s: &potluck_commands::Selector) -> bool {
        let key = norm(&who.key);
        let tag = |i: &Is| {
            let (m, name) = self.named(&i.what);
            let tags = m.tags.get(&key);
            if name.is_empty() { tags.is_none_or(BTreeSet::is_empty) } else { tags.is_some_and(|t| t.contains(name)) }
        };
        let in_it = |i: &Is| {
            let (m, name) = self.named(&i.what);
            m.members.get(&key).map_or("", String::as_str) == name
        };
        s.tag.iter().all(|i| tag(i) != i.not)
            && s.team.iter().filter(|i| i.not).all(|i| !in_it(i))
            && (s.team.iter().all(|i| i.not) || s.team.iter().any(|i| !i.not && in_it(i)))
            && s.scores.iter().all(|(o, r)| {
                let (m, name) = self.named(o);
                m.score(who, name).is_some_and(|n| r.holds(n))
            })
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
        use super::data::{MOST_IN_ALL, MOST_IN_ONE, MOST_ON_ONE, MOST_STORED};
        let key = norm(key);
        let size = to.to_string().len();
        let most = if key.starts_with('@') { MOST_STORED } else { MOST_ON_ONE };
        if size > most {
            return Err(format!("That comes to more than the {} KB one keeps.", most / 1024));
        }
        let rest: usize = self.data.iter().filter(|(k, _)| **k != key).map(|(_, v)| v.to_string().len()).sum();
        let (whose, most) = if self.home.is_empty() { ("This world", MOST_IN_ALL) } else { ("A creation", MOST_IN_ONE) };
        if rest + size > most {
            return Err(format!("{whose} keeps {} KB of data at most.", most / 1024));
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
            What::Objective(o) => self.objectives.get(o).map(|_| self.counting.get(o).cloned().unwrap_or_default()),
            What::Score(o) => self.objectives.get(o)?.get(&key).map(i64::to_string),
            What::Open(o) => there(self.open.get(o).is_some_and(|all| all.contains(&key))),
            What::Shown => self.shown.clone(),
            What::Color(t) => self.colors.get(t).cloned(),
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
            (What::Objective(o), Some(counts)) => {
                self.objectives.entry(o.clone()).or_default();
                match counts {
                    "" => _ = self.counting.remove(o),
                    c => _ = self.counting.insert(o.clone(), c.to_string()),
                }
            }
            (What::Objective(o), None) => {
                self.objectives.remove(o);
                self.counting.remove(o);
                self.shown.take_if(|s| s == o);
            }
            (What::Score(o), to) => {
                if let Some(all) = self.objectives.get_mut(o) {
                    match to.and_then(|n| n.parse().ok()) {
                        Some(n) => _ = all.insert(key, n),
                        None => _ = all.remove(&key),
                    }
                }
            }
            (What::Open(o), Some(_)) if self.objectives.contains_key(o) => _ = self.open.entry(o.clone()).or_default().insert(key),
            (What::Open(_), Some(_)) => {}
            (What::Open(o), None) => {
                if let Some(all) = self.open.get_mut(o) {
                    all.remove(&key);
                    if all.is_empty() {
                        self.open.remove(o);
                    }
                }
            }
            (What::Shown, to) => self.shown = to.filter(|o| self.objectives.contains_key(*o)).map(str::to_string),
            (What::Color(t), Some(c)) if self.teams.contains(t) => _ = self.colors.insert(t.clone(), c.to_string()),
            (What::Color(_), Some(_)) => {}
            (What::Color(t), None) => _ = self.colors.remove(t),
            (What::Team(t), Some(_)) => _ = self.teams.insert(t.clone()),
            (What::Team(t), None) => {
                self.teams.remove(t);
                self.colors.remove(t);
            }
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
            What::Objective(o) => self.objectives.get(o).into_iter().flatten().map(|(k, _)| (What::Score(o.clone()), k.clone())).chain(self.open.get(o).into_iter().flatten().map(|k| (What::Open(o.clone()), k.clone()))).chain(self.shown.iter().filter(|s| *s == o).map(|_| (What::Shown, String::new()))).collect(),
            What::Team(t) => self.members.iter().filter(|(_, m)| *m == t).map(|(k, _)| (What::Member, k.clone())).chain(self.colors.get(t).map(|_| (What::Color(t.clone()), String::new()))).collect(),
            _ => vec![],
        };
        with.into_iter().chain([(what.clone(), String::new())]).collect()
    }

    /// Why there's no keeping one more of these, if there isn't.
    fn full(&self, what: &What, who: &str) -> Option<String> {
        if self.get(what, who).is_some() {
            return None;
        }
        let kept = self.objectives.values().map(BTreeMap::len).sum::<usize>() + self.open.values().map(BTreeSet::len).sum::<usize>() + self.members.len() + self.tags.values().map(BTreeSet::len).sum::<usize>();
        match what {
            What::Objective(_) if self.objectives.len() >= MOST => Some(format!("A world has {MOST} objectives at most.")),
            What::Team(_) if self.teams.len() >= MOST => Some(format!("A world has {MOST} teams at most.")),
            What::Tag(_) if self.tags.get(&norm(who)).is_some_and(|t| t.len() >= MOST) => Some(format!("One can have {MOST} tags at most.")),
            What::Score(_) | What::Open(_) | What::Tag(_) | What::Member if kept >= MOST_KEPT => Some(format!("This world keeps {MOST_KEPT} scores, tags and team members already, and that's the most.")),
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
            let is = to.at(&m.of).get(&m.what, &m.who);
            if is == m.was {
                continue;
            }
            // an objective or a team goes only with nothing left in it
            let kept = m.was.is_none() && to.at(&m.of).whole(&m.what).len() > 1;
            if !force && (is != m.now || kept) {
                stay += 1;
                continue;
            }
            for (what, who) in if m.was.is_none() && matches!(m.what, What::Objective(_) | What::Team(_)) { to.at(&m.of).whole(&m.what) } else { vec![(m.what.clone(), m.who.clone())] } {
                let was = to.at(&m.of).get(&what, &who);
                to.at_mut(&m.of).put(&what, &who, m.was.as_deref());
                let now = to.at(&m.of).get(&what, &who);
                if was != now {
                    out.push(Mark { of: m.of.clone(), name: m.name.clone(), what, who, was, now });
                }
            }
        }
        (out, stay)
    }

    /// As it's kept with a world that starts again: other creatures have the
    /// ids of the ones no command brought.
    pub fn tidy(&mut self, summoned: &dyn Fn(u64) -> bool) {
        let stays = |k: &String| !k.starts_with("w:") && k.strip_prefix("s:").is_none_or(|id| id.parse().is_ok_and(summoned));
        self.objectives.values_mut().for_each(|o| o.retain(|k, _| stays(k)));
        self.members.retain(|k, _| stays(k));
        self.tags.retain(|k, _| stays(k));
        self.data.retain(|k, _| stays(k));
        self.close(&stays);
        self.made.iter_mut().for_each(|(c, m)| {
            m.home.clone_from(c);
            m.tidy(summoned);
        });
        self.made.retain(|_, m| !m.is_empty());
    }

    /// Lets go of what's kept for creatures that are gone, so it doesn't fill
    /// the world's limit: `here` says whether one (by its id) is still about.
    /// Returns whether anything went.
    pub fn drop_gone(&mut self, here: &dyn Fn(u64) -> bool) -> bool {
        let run = self.run;
        let stays = |k: &String| match k.split_once(':') {
            Some(("w", rest)) => rest.split_once(':').is_none_or(|(r, id)| r.parse::<u64>().is_ok_and(|r| r != run) || id.parse().is_ok_and(here)),
            Some(("s", id)) => id.parse().is_ok_and(here),
            _ => true,
        };
        let before = (self.members.len(), self.tags.len(), self.data.len(), self.objectives.values().map(BTreeMap::len).sum::<usize>());
        self.objectives.values_mut().for_each(|o| o.retain(|k, _| stays(k)));
        self.members.retain(|k, _| stays(k));
        self.tags.retain(|k, _| stays(k));
        self.data.retain(|k, _| stays(k));
        self.close(&stays);
        let made = self.made.values_mut().fold(false, |went, m| m.drop_gone(here) || went);
        self.made.retain(|_, m| !m.is_empty());
        made || before != (self.members.len(), self.tags.len(), self.data.len(), self.objectives.values().map(BTreeMap::len).sum::<usize>())
    }

    /// Nothing about any player, for a world that's shared.
    pub fn without_players(&mut self) {
        let stays = |k: &String| !k.starts_with("p:");
        self.objectives.values_mut().for_each(|o| o.retain(|k, _| stays(k)));
        self.members.retain(|k, _| stays(k));
        self.tags.retain(|k, _| stays(k));
        self.data.retain(|k, _| stays(k));
        self.close(&stays);
        self.made.values_mut().for_each(Marks::without_players);
    }

    pub fn is_empty(&self) -> bool {
        self.made.values().all(Marks::is_empty) && self.objectives.is_empty() && self.teams.is_empty() && self.tags.is_empty() && self.data.is_empty()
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
    /// Made, counting one of `COUNTS` or "", or taken away.
    Objective { name: String, on: bool, counts: &'static str },
    Objectives,
    Set { who: String, objective: String, to: i64 },
    Add { who: String, objective: String, by: i64 },
    Get { who: String, objective: String },
    /// One score, or all of them.
    Reset { who: String, objective: Option<String> },
    /// They may answer this one, once.
    Open { who: String, objective: String },
    /// And do: so many more, or that many.
    Answer { objective: String, by: i64, set: bool },
    Operate { who: String, objective: String, sign: &'static str, from: String, other: String },
    Scores { who: String },
    Tag { who: String, tag: String, on: bool },
    Tags { who: String },
    /// The scores everyone sees, or none.
    Show { objective: Option<String> },
    /// Made, in this color or "", or taken away.
    Team { name: String, on: bool, color: &'static str },
    Color { name: String, color: &'static str },
    /// Into a team, or out of the one they're in.
    Join { who: String, team: Option<String> },
    Teams,
    Members { name: String },
}

impl How {
    /// Whoever it's about, where it's about someone.
    pub fn who(&mut self) -> Option<&mut String> {
        match self {
            How::Set { who, .. } | How::Add { who, .. } | How::Get { who, .. } | How::Reset { who, .. } | How::Open { who, .. } | How::Operate { who, .. } | How::Scores { who } | How::Tag { who, .. } | How::Tags { who } | How::Join { who, .. } => Some(who),
            _ => None,
        }
    }
}

/// Whoever a name is, or a made-up one.
pub fn holder(ask: &Asked, name: &str) -> Result<Holder, String> {
    if name.starts_with('#') {
        return Ok(Holder { key: name.to_string(), name: name.to_string() });
    }
    // a creation's reach goes no further here than a selector's
    let found = match super::creatures::named(ask.creatures, name) {
        Some(c) => Found::Creature(c),
        None => Found::Player(super::whom(ask.here, ask.who.id, name)?),
    };
    match found {
        Found::Creature(c) if ask.scope().is_some_and(|s| !s.sees(&found)) => Err(format!("That {} isn't the creation's.", c.kind)),
        Found::Player(p) if ask.scope().is_some_and(|s| !s.sees(&found)) => Err(format!("{} isn't in one of the creation's areas.", p.name.trim())),
        Found::Creature(c) => Ok(ask.marks.creature(c)),
        Found::Player(p) => Ok(Holder::player(p)),
    }
}

/// What `/trigger` comes to for this player. Whether it's asked of them is
/// all they hear of an objective.
pub fn answer(mut how: How, ask: &Asked, me: &Player) -> Result<Answer, String> {
    let How::Answer { objective, .. } = &mut how else { return Err(String::new()) };
    let no = format!("Nothing here asks you for {objective} now.");
    let (of, bare) = objective.split_once(':').unwrap_or(("", objective));
    let of = of.to_string();
    let who = Holder::player(me);
    if !of.is_empty() && !ask.marks.keeps(&of) || ask.marks.at(&of).get(&What::Open(bare.to_string()), &who.key).is_none() {
        return Err(no);
    }
    *objective = bare.to_string();
    Ok(Answer::Marks { by: ask.who.id, of, how, who: Some(who), from: None })
}

pub(super) fn no_objective(of: &str, name: &str) -> String {
    let name = if of.is_empty() { name.to_string() } else { format!("{of}:{name}") };
    format!("There's no objective called {name}: /scoreboard objectives add {name} makes it.")
}

impl crate::script::GameShared {
    /// What commands keep in this world now. Let go of it before changing
    /// any, or they're all copied.
    pub fn marks(&mut self) -> Arc<Marks> {
        if self.store.marks.run != self.herd_run {
            Arc::make_mut(&mut self.store.marks).set_run(self.herd_run);
        }
        self.store.marks.clone()
    }

    /// Something happened that objectives count by themselves.
    fn count(&mut self, what: &str, player: &str, only: &[String], to: &dyn Fn(i64) -> i64) {
        // most worlds count nothing, and nothing is copied there
        if self.store.marks.counts(what) {
            self.store.dirty |= Arc::make_mut(&mut self.store.marks).count(what, player, only, to);
        }
    }

    /// A player fell in survival, and maybe another had just hit them, which
    /// may be only these creations' to know of.
    pub fn count_fall(&mut self, who: &str, by: Option<(&str, &[String])>) {
        self.count(DEATHS, who, &[], &|n| n + 1);
        if let Some((by, only)) = by {
            self.count(KILLS, by, only, &|n| n + 1);
        }
    }

    /// Everyone's level, as it is now.
    pub fn count_levels(&mut self) {
        if !self.store.marks.counts(LEVEL) {
            return;
        }
        let all: Vec<(String, i64)> = self.names.values().map(|n| (n.clone(), crate::script::xp_level(self.store.xp.get(n).copied().unwrap_or(0)).0 as i64)).collect();
        for (name, level) in all {
            let is = self.store.marks.is_counted(LEVEL, &name, level);
            if !is {
                self.count(LEVEL, &name, &[], &|_| level);
            }
        }
    }

    /// Puts the scores that are shown on everyone's screen, and finds the
    /// color of each player's team. Inside a creation's own area they're the
    /// creation's, where it has any, and of the players there.
    pub fn show_marks(&mut self, players: &[crate::script::PlayerInfo], arena: &crate::arena::Arena) {
        let mine = |id: u32| (Some(id), FROM.to_string(), SIDEBAR.to_string());
        // worked out from a borrow, so a tick with nothing shown copies nothing
        let all = &self.store.marks;
        let at = |p: &crate::script::PlayerInfo| arena.deciding(p.pos.floor().as_ivec3()).map(|a| a.key.split_once('/').map_or(a.key.as_str(), |(c, _)| c));
        let any = |has: fn(&Marks) -> bool| has(all) || all.made.values().any(has);
        let (scores, colors) = (any(|m| m.shown.is_some()), any(|m| !m.colors.is_empty()));
        if !scores && !colors && self.team_colors.is_empty() && !self.ui.pieces.keys().any(|k| k.1 == FROM) {
            return;
        }
        let mut team_colors = BTreeMap::new();
        let mut pieces = vec![];
        for p in players {
            let own = at(p).and_then(|c| all.made.get_key_value(c));
            if colors {
                let of = |m: &Marks| {
                    let color = m.colors.get(m.members.get(&norm(&format!("p:{}", p.name.trim())))?)?;
                    Some(COLORS.iter().position(|c| c.0 == color)? as u8 + 1)
                };
                if let Some(c) = own.and_then(|(_, m)| of(m)).or_else(|| of(all)) {
                    team_colors.insert(p.id, c);
                }
            }
            let text = scores.then(|| match own.filter(|(_, m)| m.shown.is_some()) {
                Some((c, m)) => m.sidebar(players.iter().filter(|q| at(q) == Some(c)).map(|q| q.name.as_str())),
                None => all.sidebar(players.iter().map(|q| q.name.as_str())),
            });
            pieces.push((p.id, text.flatten().map(|text| crate::script::Piece { text, at: "right".into(), meter: None, icon: None, food: None })));
        }
        self.team_colors = team_colors;
        for (id, piece) in pieces {
            if piece.is_some() || self.ui.pieces.contains_key(&mine(id)) {
                let _ = self.ui.set_piece(Some(id), FROM, SIDEBAR, piece);
            }
        }
    }

    /// Keeps something, or no longer, and gives what that changed. Why not,
    /// where there's no room.
    pub fn put_mark(&mut self, mut m: Mark) -> Result<Mark, String> {
        let all = self.marks();
        if let Some(why) = m.now.as_ref().and_then(|_| all.at(&m.of).full(&m.what, &m.who)) {
            return Err(why);
        }
        m.was = all.at(&m.of).get(&m.what, &m.who);
        drop(all);
        if m.was != m.now {
            let marks = Arc::make_mut(&mut self.store.marks).at_mut(&m.of);
            marks.put(&m.what, &m.who, m.now.as_deref());
            m.now = marks.get(&m.what, &m.who);
            self.store.dirty |= m.was != m.now;
        }
        Ok(m)
    }
}

impl Asked<'_> {
    /// Whose it is where a command names nothing that's kept.
    pub fn home(&self) -> Result<String, String> {
        if self.marks.home.is_empty() && self.scope().is_some() {
            return Err("More than one creation here is yours, so that could be any of theirs. Their functions can do it.".into());
        }
        Ok(self.marks.home.clone())
    }

    /// Whose something commands keep is, and its name there: a creation's
    /// own in its functions, and anywhere with its id before it.
    pub fn whose<'n>(&self, name: &'n str) -> Result<(String, &'n str), String> {
        let (of, bare) = name.split_once(':').unwrap_or((&self.marks.home, name));
        match self.scope() {
            Some(_) if of.is_empty() => Err(format!("{name} isn't your creation's: yours are written creation:name.")),
            Some(s) if !s.made(of) => Err(format!("{name} isn't {} creation's.", if self.inside.is_some() { "this" } else { "your" })),
            _ => Ok((of.to_string(), bare)),
        }
    }
}

impl How {
    /// The names in it of what's kept.
    fn names(&mut self) -> Vec<&mut String> {
        match self {
            How::Objective { name, .. } | How::Team { name, .. } | How::Color { name, .. } | How::Members { name } => vec![name],
            How::Set { objective, .. } | How::Add { objective, .. } | How::Get { objective, .. } | How::Open { objective, .. } | How::Answer { objective, .. } | How::Reset { objective: Some(objective), .. } | How::Show { objective: Some(objective) } => vec![objective],
            How::Operate { objective, other, .. } => vec![objective, other],
            How::Tag { tag, .. } => vec![tag],
            How::Join { team: Some(team), .. } => vec![team],
            _ => vec![],
        }
    }

    /// Whose marks it's about, with that taken off its names.
    pub fn of(&mut self, ask: &Asked) -> Result<String, String> {
        let mut of: Option<String> = None;
        for name in self.names() {
            let (c, bare) = ask.whose(name)?;
            if of.as_ref().is_some_and(|o| *o != c) {
                return Err("Both of those have to be the same creation's, or the world's.".into());
            }
            if !c.is_empty() && !ask.marks.keeps(&c) && ask.scope().is_none() {
                return Err(format!("No creation called {c} keeps anything here."));
            }
            *name = bare.to_string();
            of = Some(c);
        }
        of.map_or_else(|| ask.home(), Ok)
    }
}

impl Hands<'_> {
    /// What commands keep in this world now.
    pub fn marks(&self) -> Arc<Marks> {
        self.scripts.shared.lock().unwrap().marks()
    }

    /// Changes these, one after another, and notes what each was.
    pub(super) fn put_marks(&mut self, all: Vec<Mark>) {
        if all.is_empty() {
            return;
        }
        let mut sh = self.scripts.shared.lock().unwrap();
        let sh = &mut *sh;
        let marks = Arc::make_mut(&mut sh.store.marks);
        for mut m in all {
            let marks = marks.at_mut(&m.of);
            m.was = marks.get(&m.what, &m.who);
            marks.put(&m.what, &m.who, m.now.as_deref());
            m.now = marks.get(&m.what, &m.who);
            if m.was != m.now {
                sh.store.dirty = true;
                self.beside.marks.push(m);
            }
        }
    }

    /// Puts what came of a command in these scores.
    pub(super) fn keep(&mut self, by: u32, done: Done, to: Vec<super::execute::Keep>) -> Done {
        let worked = done.ok as i64;
        let came_to = if done.ok { self.value.unwrap_or(done.count as i64) } else { 0 };
        for k in to {
            let all = self.marks();
            let marks = all.at(&k.of);
            let what = What::Score(k.objective.clone());
            let before = marks.score(&k.who, &k.objective).filter(|_| k.more).unwrap_or(0);
            let n = if k.result { before.saturating_add(came_to) } else { before.max(worked) };
            let why = marks.may_set(&k.of, &k.objective).err().or_else(|| marks.full(&what, &k.who.key));
            drop(all);
            if let Some(why) = why {
                self.tell(by, why);
                return Done::not();
            }
            let name = if k.who.key.starts_with(['s', 'w']) { k.who.name.clone() } else { String::new() };
            self.put_marks(vec![Mark { of: k.of, what, who: k.who.key, name, was: None, now: Some(n.clamp(-MAX_SCORE, MAX_SCORE).to_string()) }]);
        }
        done
    }

    /// Does what one of these commands asks for. `who` and `from` are the
    /// ones it's about.
    pub(super) fn mark(&mut self, by: u32, of: &str, how: How, who: Option<Holder>, from: Option<Holder>) -> Done {
        match self.marked(of, how, who, from) {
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

    fn marked(&mut self, of: &str, how: How, who: Option<Holder>, from: Option<Holder>) -> Result<(String, u32), String> {
        let all = self.marks();
        let marks = all.at(of);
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
        let known = |o: &str| if marks.has_objective(o) { Ok(()) } else { Err(no_objective(of, o)) };
        let one = |what: What, h: &Holder, now: Option<String>| Mark { of: of.to_string(), what, name: if h.key.starts_with(['s', 'w']) { h.name.clone() } else { String::new() }, who: h.key.clone(), was: None, now };
        let score = |h: &Holder, o: &str, n: i64| one(What::Score(o.to_string()), h, Some(n.clamp(-MAX_SCORE, MAX_SCORE).to_string()));
        let (text, changes) = match how {
            How::Objective { name, on, counts } => {
                let what = What::Objective(name.clone());
                match (marks.get(&what, "").is_some(), on) {
                    (true, true) => return Err(format!("There's an objective called {name} already.")),
                    (false, false) => return Err(no_objective(of, &name)),
                    _ => {}
                }
                let mut all = all_of(marks, of, what, on);
                all.iter_mut().filter(|m| m.now.is_some()).for_each(|m| m.now = Some(counts.to_string()));
                let by_itself = match counts {
                    "" => "",
                    DEATHS => ", which counts each player's falls in survival",
                    KILLS => ", which counts the players each one beats",
                    _ => ", which is each player's level",
                };
                (format!("{} the objective {name}{by_itself}.", if on { "Made" } else { "Removed" }), all)
            }
            How::Show { objective } => {
                if let Some(o) = &objective {
                    known(o)?;
                }
                match (&objective, &marks.shown) {
                    (None, None) => return Err("No scores are on the screen.".into()),
                    (Some(a), Some(b)) if a == b => return Err(format!("{a} is on the screen already.")),
                    _ => {}
                }
                let text = match &objective {
                    Some(o) if of.is_empty() => format!("Everyone here sees the {o} scores now."),
                    Some(o) => format!("Everyone in {of}'s areas sees its {o} scores now."),
                    None => "Took the scores off the screen.".into(),
                };
                (text, vec![Mark { of: of.to_string(), what: What::Shown, who: String::new(), name: String::new(), was: None, now: objective }])
            }
            How::Color { name, color } => {
                if !marks.teams.contains(&name) {
                    return Err(format!("There's no team called {name}: /team add {name} makes it."));
                }
                if marks.colors.get(&name).is_some_and(|c| c == color) {
                    return Err(format!("Team {name} is {color} already."));
                }
                (format!("Team {name} is {color}."), vec![Mark { of: of.to_string(), what: What::Color(name), who: String::new(), name: String::new(), was: None, now: Some(color.into()) }])
            }
            How::Team { name, on, color } => {
                let what = What::Team(name.clone());
                match (marks.get(&what, "").is_some(), on) {
                    (true, true) => return Err(format!("There's a team called {name} already.")),
                    (false, false) => return Err(format!("There's no team called {name}.")),
                    _ => {}
                }
                let mut all = all_of(marks, of, what, on);
                if on && !color.is_empty() {
                    all.push(Mark { of: of.to_string(), what: What::Color(name.clone()), who: String::new(), name: String::new(), was: None, now: Some(color.into()) });
                }
                (format!("{} team {name}.", if on { "Made" } else { "Removed" }), all)
            }
            How::Objectives => return Ok((list("Objectives", marks.with_made(|m| m.objectives.keys().map(|o| m.counting.get(o).map_or(o.clone(), |c| format!("{o} ({c})"))).collect())), 0)),
            How::Teams => return Ok((list("Teams", marks.with_made(|m| m.teams.iter().map(|t| format!("{t} ({}{})", m.colors.get(t).map_or(String::new(), |c| format!("{c}, ")), m.members.values().filter(|m| *m == t).count())).collect())), 0)),
            How::Members { name } => {
                if !marks.teams.contains(&name) {
                    return Err(format!("There's no team called {name}."));
                }
                return Ok((list(&format!("Team {name}"), marks.members.iter().filter(|(_, t)| **t == name).map(|(k, _)| called(k)).collect()), 0));
            }
            How::Get { objective, .. } => {
                known(&objective)?;
                let n = marks.score(&who, &objective).ok_or_else(|| format!("{name} has no {objective} score."))?;
                self.value = Some(n);
                return Ok((format!("{name}'s {objective} is {n}."), 0));
            }
            How::Scores { .. } => {
                let key = norm(&who.key);
                return Ok((list(&format!("{name}'s scores"), marks.with_made(|m| m.objectives.iter().filter_map(|(o, all)| Some(format!("{o} {}", all.get(&key)?))).collect())), 0));
            }
            How::Tags { .. } => return Ok((list(&format!("{name}'s tags"), marks.with_made(|m| m.tags.get(&norm(&who.key)).into_iter().flatten().cloned().collect())), 0)),
            How::Set { objective, to, .. } => {
                marks.may_set(of, &objective)?;
                (format!("{name}'s {objective} is {to}."), vec![score(&who, &objective, to)])
            }
            How::Add { objective, by, .. } => {
                marks.may_set(of, &objective)?;
                let n = (marks.score(&who, &objective).unwrap_or(0) + by).clamp(-MAX_SCORE, MAX_SCORE);
                (format!("{name}'s {objective} is {n}."), vec![score(&who, &objective, n)])
            }
            How::Open { objective, .. } => {
                marks.may_set(of, &objective)?;
                if !who.key.starts_with("p:") {
                    return Err("Only a player can answer.".into());
                }
                let typed = if of.is_empty() { objective.clone() } else { format!("{of}:{objective}") };
                (format!("{name} can use /trigger {typed} once."), vec![one(What::Open(objective), &who, Some(String::new()))])
            }
            How::Answer { objective, by, set } => {
                let n = if set { by } else { marks.score(&who, &objective).unwrap_or(0) + by };
                ("Answered.".into(), vec![score(&who, &objective, n), one(What::Open(objective.clone()), &who, None)])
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
                marks.may_set(of, &objective)?;
                if sign == "><" { marks.may_set(of, &other)? } else { known(&other)? }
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
            self.chat.hides(&words)
        };
        if changes.iter().any(|m| m.now.is_some() && (m.who.starts_with('#') && hidden(&m.who) || matches!(&m.what, What::Objective(n) | What::Team(n) | What::Tag(n) if hidden(n)))) {
            return Err("Pick another name: chat hides a word in that one.".into());
        }
        if let Some(why) = changes.iter().filter(|m| m.now.is_some()).find_map(|m| marks.full(&m.what, &m.who)) {
            return Err(why);
        }
        drop(all);
        self.put_marks(changes);
        Ok((text, 1))
    }
}

/// Making one of these, or taking it away with all that goes with it.
fn all_of(marks: &Marks, of: &str, what: What, on: bool) -> Vec<Mark> {
    let all = if on { vec![(what, String::new())] } else { marks.whole(&what) };
    all.into_iter().map(|(what, who)| Mark { of: of.to_string(), name: if who.starts_with(['s', 'w']) { "a creature".into() } else { String::new() }, what, who, was: None, now: on.then(String::new) }).collect()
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
        assert!(m.drop_gone(&|id| id == 7));
        assert!(m.get(&What::Tag("seen".into()), "w:3:7").is_some(), "one still about stays");
        assert!(m.get(&What::Tag("seen".into()), "w:3:8").is_none(), "one that's gone doesn't");
        assert!(m.get(&What::Tag("seen".into()), "s:5").is_none());
        assert!(m.get(&What::Tag("seen".into()), "p:ken").is_some(), "a player's stays");
        assert!(!m.drop_gone(&|id| id == 7), "nothing more to let go");
    }

    #[test]
    fn another_world_never_shows_the_last_ones_scores() {
        let mut sh = crate::script::GameShared::default();
        Arc::make_mut(&mut sh.store.marks).put(&What::Tag("seen".into()), "p:ken", Some("1"));
        assert!(!sh.marks().is_empty());
        // leaving for a world where nothing's been marked
        sh.store = Default::default();
        sh.new_herd();
        assert!(sh.marks().is_empty(), "the last world's tags came along");
    }
}
