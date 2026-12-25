//! Discover: one front page for everything there is to play (Play) and to
//! make with (Make and collect), from the market, the official servers,
//! friends and this computer. What each page shows comes from the market in
//! rows (`Page`) or as a search (`Answer::List`), asked for by `ask` while the
//! page is open and kept by the address it was asked at (`State::got`), so
//! going back to a page shows it at once. With no internet it shows what was
//! played last and what's on this computer.

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::creations::{Library, Origin};
use crate::settings::Settings;
use crate::ui::{button, field, note, Act, Focus, Item as Line, Kind, Screen, WorldInfo};

/// The pages of Play and of Make and collect.
pub const PLAY: &[&str] = &["Home", "Games", "Worlds", "Stories", "Friends", "Search"];
pub const MAKE: &[&str] = &["Home", "Creatures", "Blocks", "Items and food", "Search"];
/// Make and collect's search page; Play's is `search(false)`, one later for the Stories tab.
pub const SEARCH: usize = 4;

/// The search page of Play or of Make and collect.
pub fn search(make: bool) -> usize {
    if make { SEARCH } else { PLAY.len() - 1 }
}
/// A game's page, in parts.
pub const PARTS: &[&str] = &["This one", "What's new", "Goes with it"];

/// One thing on the market (or one of Potluck's own), as the market tells it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    /// Its code, `base:ID` for one of Potluck's own, `world:ID` for an
    /// official world.
    pub key: String,
    pub code: String,
    pub base: String,
    pub name: String,
    pub kind: String,
    /// "round", "world", or "" for something to make with.
    pub play: String,
    pub about: String,
    pub by: String,
    pub handle: String,
    pub official: bool,
    /// A player's game that runs on our servers (`arcade.rs`).
    pub arcade: bool,
    pub genres: Vec<String>,
    pub themes: Vec<String>,
    pub players: (i64, i64),
    pub minutes: i64,
    pub pad: bool,
    pub all_ages: bool,
    /// Thumbs up of a hundred, once enough people said.
    pub liked: Option<i64>,
    pub playing: i64,
    pub favorites: i64,
    pub remixes: i64,
    pub worlds: i64,
    pub version: i64,
    pub updated: i64,
    pub cover: bool,
    pub badge: String,
    pub address: String,
    pub world: String,
    pub state: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub about: String,
    pub items: Vec<Item>,
}

/// A holiday whose days these are.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Holiday {
    pub theme: String,
    pub name: String,
    pub ends: i64,
}

/// The front page of Play or of Make and collect.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Page {
    pub rows: Vec<Row>,
    /// Genres and themes something here has: (key, name).
    pub genres: Vec<(String, String)>,
    pub themes: Vec<(String, String)>,
    pub holiday: Option<Holiday>,
    pub more: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct News {
    pub version: i64,
    pub note: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct From {
    pub code: String,
    pub name: String,
    pub by: String,
}

/// What this player said of a thing.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Mine {
    pub vote: Option<bool>,
    pub favorite: bool,
    pub played: bool,
    pub mine: bool,
    /// Follows its maker; nothing when they aren't anyone's to follow.
    pub following: Option<bool>,
}

/// Everything on one thing's page.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Thing {
    pub item: Item,
    pub news: Vec<News>,
    pub license: String,
    pub made_with: Vec<Item>,
    pub used_by: Vec<Item>,
    pub remixes: Vec<Item>,
    pub from: Option<From>,
    /// What players said when they liked it, and how many did.
    pub chips: BTreeMap<String, i64>,
    pub also: Vec<Item>,
    pub me: Mine,
}

/// What a thumb can say with it; the market's words.
pub const SAYS: &[(&str, &str)] = &[("friends", "Fun with friends"), ("kids", "Good for kids"), ("maps", "Great maps"), ("funny", "Made me laugh"), ("hard", "A real challenge"), ("pretty", "Looks beautiful"), ("clever", "Clever idea"), ("confusing", "Hard to follow")];

/// What the market said to one question.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Asking,
    Page(Page),
    List(Vec<Item>, bool),
    Thing(Box<Thing>),
    /// It didn't answer (true), or said why not.
    No(bool, String),
}

/// A tile: one thing to open, with its picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub key: String,
    /// What it is, in a word: what its picture's colors go by too.
    pub kind: String,
    /// The small line under its name.
    pub line: String,
    pub about: String,
    /// The badge on its picture, and whether it's about people being there now.
    pub badge: Option<(String, bool)>,
    /// The code and version whose cover the market has.
    pub cover: Option<(String, i64)>,
    /// The creation here whose picture to use.
    pub here: Option<String>,
    /// Part of a shelf that goes on for more than a row.
    pub shelf: bool,
    /// The row it's in, for the market's counts.
    pub row: String,
}

/// Something played before, for Continue.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Recent {
    /// "world" (kept here), "game" (a creation's id), "official" or "server".
    pub what: String,
    /// The world's id, the creation's id, or the address.
    pub id: String,
    pub name: String,
    /// The world asked for on an official server.
    pub world: String,
    /// The market's key for it, when it has one.
    pub key: String,
    pub at: u64,
}

impl Recent {
    pub fn act(&self) -> Act {
        match self.what.as_str() {
            "world" => Act::PlayWorld(self.id.clone(), false),
            "game" => Act::SoloGame(self.id.clone()),
            // a player's game goes through the market each time: which copy has
            // a seat changes, and so do their names with each version
            "official" if crate::arcade::code_of(&self.world).is_some() => Act::Arcade(crate::arcade::Ask::Play(crate::arcade::code_of(&self.world).unwrap_or_default(), self.name.clone())),
            "official" => Act::JoinOfficialGame(self.id.clone(), self.world.clone()),
            _ => Act::JoinAddress(self.id.clone()),
        }
    }
}

/// How many things Continue remembers.
const RECENTS: usize = 8;

/// Discover, as this player has it open.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The page open on Play and on Make and collect.
    pub pages: [usize; 2],
    /// What the market said, by the path it was asked, and when.
    pub got: HashMap<String, (f64, Answer)>,
    /// The genre and theme looked through, how many are playing (0 for any).
    pub genre: String,
    pub theme: String,
    pub players: i64,
    /// Search only where friends are: what they're in, by key, as the market
    /// is asked ("" when nobody's in anything).
    pub friends: Option<String>,
    /// More of a long shelf has been asked for: pages of it so far.
    pub further: usize,
    /// The column each row was left on, by the row's name.
    pub at: BTreeMap<String, usize>,
    pub recent: Vec<Recent>,
    /// Where the player is on their way to: played once they're there.
    pub going: Option<Recent>,
    pub worlds: Vec<crate::worlds::Kept>,
    /// The game's page: the part open.
    pub part: usize,
    /// What was searched for, once the typing stopped for a moment.
    pub typed: String,
    pub settle: f32,
    /// Seconds the menus have been open, for how old an answer is.
    pub clock: f64,
    /// What was shown, opened and played by row, to tell the market in counts.
    pub saw: BTreeMap<(String, String), [i64; 3]>,
    pub since_saw: f32,
}

fn recent_file() -> std::path::PathBuf {
    crate::settings::data_dir().join("recent.json")
}

impl State {
    /// Reads what was played last, and the worlds kept here.
    pub fn open(&mut self) {
        self.recent = std::fs::read(recent_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        self.worlds = crate::worlds::list();
        // a world that's been deleted can't be gone back to
        self.recent.retain(|r| r.what != "world" || self.worlds.iter().any(|k| k.id == r.id));
        // an answer that didn't come is asked for again
        self.got.retain(|_, a| !matches!(a.1, Answer::No(..)));
    }

    /// Something was played: first in Continue from now on.
    pub fn played(&mut self, mut r: Recent) {
        r.at = crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if self.recent.is_empty() {
            self.recent = std::fs::read(recent_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        }
        // a player's game goes by its code: its worlds' names change
        let arcade = crate::arcade::code_of(&r.world);
        self.recent.retain(|x| !(x.what == r.what && x.id == r.id && x.world == r.world) && (arcade.is_none() || crate::arcade::code_of(&x.world) != arcade));
        self.recent.insert(0, r);
        self.recent.truncate(RECENTS);
        let _ = std::fs::create_dir_all(crate::settings::data_dir());
        if let Ok(b) = serde_json::to_vec_pretty(&self.recent) {
            let _ = std::fs::write(recent_file(), b);
        }
    }

    pub fn page(&self, make: bool) -> Option<&Page> {
        match self.got.get(home(make)).map(|a| &a.1) {
            Some(Answer::Page(p)) => Some(p),
            _ => None,
        }
    }

    /// The market can't be reached, as far as the last question went.
    pub fn offline(&self, make: bool) -> bool {
        matches!(self.got.get(home(make)).map(|a| &a.1), Some(Answer::No(true, _)))
    }

    /// An item the market has told of, by its key.
    pub fn item(&self, key: &str) -> Option<&Item> {
        let is = |i: &&Item| i.key == key || !i.code.is_empty() && i.code == key;
        if let Some((_, Answer::Thing(t))) = self.got.get(&thing(key)) {
            return Some(&t.item);
        }
        self.got.values().find_map(|(_, a)| match a {
            Answer::Page(p) => p.rows.iter().flat_map(|r| &r.items).find(is),
            Answer::List(l, _) => l.iter().find(is),
            Answer::Thing(t) => t.also.iter().chain(&t.made_with).chain(&t.used_by).chain(&t.remixes).find(is),
            _ => None,
        })
    }

    pub fn thing(&self, key: &str) -> Option<&Thing> {
        match self.got.get(&thing(key)).map(|a| &a.1) {
            Some(Answer::Thing(t)) => Some(t),
            _ => None,
        }
    }

    pub fn thing_mut(&mut self, key: &str) -> Option<&mut Thing> {
        match self.got.get_mut(&thing(key)).map(|a| &mut a.1) {
            Some(Answer::Thing(t)) => Some(t),
            _ => None,
        }
    }

    /// A maker is followed, or isn't any more: every page of theirs says so,
    /// and the row of what they make is asked for again.
    pub fn follow(&mut self, handle: &str, on: bool) {
        for (_, a) in self.got.values_mut() {
            if let Answer::Thing(t) = a {
                if t.item.handle == handle && t.me.following.is_some() {
                    t.me.following = Some(on);
                }
            }
        }
        self.got.retain(|p, _| !p.starts_with("/api/discover/mine"));
    }

    /// People in every game and world the market knows of.
    pub fn playing(&self) -> i64 {
        let mut seen = std::collections::HashSet::new();
        self.page(false).map_or(0, |p| p.rows.iter().flat_map(|r| &r.items).filter(|i| seen.insert(i.key.as_str())).map(|i| i.playing).sum())
    }

    fn count(&mut self, row: &str, key: &str, what: usize) {
        if !row.is_empty() && !key.is_empty() {
            self.saw.entry((row.into(), key.into())).or_default()[what] += 1;
        }
    }
}

/// The rows that are this player's own, asked for signed in.
fn mine(make: bool) -> &'static str {
    if make { "/api/discover/mine?tab=make" } else { "/api/discover/mine?tab=play" }
}

fn home(make: bool) -> &'static str {
    if make { "/api/discover?tab=make" } else { "/api/discover?tab=play" }
}

pub fn thing(key: &str) -> String {
    format!("/api/c/{}/page", enc(key))
}

/// Text made safe to go in an address.
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What a page looks through on the market: the address of each part of it
/// asked for so far.
fn looks(s: &State, make: bool) -> Vec<String> {
    let page = s.pages[make as usize];
    let kind = match (make, page) {
        (false, 1) => "round",
        (false, 2) => "world",
        (false, 3) => "story",
        (true, 1) => "creature",
        (true, 2) => "block",
        (true, 3) => "item,food,tool,weapon,armor",
        (m, n) if n == search(m) => "",
        _ => return vec![],
    };
    let mut q = format!("/api/search?tab={}", if make { "make" } else { "play" });
    if !kind.is_empty() {
        q.push_str(&format!("&kind={}", enc(kind)));
    }
    for (k, v) in [("genre", &s.genre), ("theme", &s.theme)] {
        if !v.is_empty() {
            q.push_str(&format!("&{k}={}", enc(v)));
        }
    }
    if page == search(make) {
        if s.typed.trim().is_empty() && s.genre.is_empty() && s.theme.is_empty() && s.players == 0 && s.friends.is_none() {
            return vec![];
        }
        match s.friends.as_deref() {
            Some("") => return vec![],
            Some(keys) => q.push_str(&format!("&keys={}", enc(keys))),
            None => {}
        }
        if !s.typed.trim().is_empty() {
            q.push_str(&format!("&q={}", enc(s.typed.trim())));
        }
    }
    if s.players > 0 && !make {
        q.push_str(&format!("&players={}", s.players));
    }
    (0..=s.further).map(|n| if n == 0 { q.clone() } else { format!("{q}&after={}", n * PER_LOOK) }).collect()
}

/// Every address a page is made from.
pub fn paths(s: &State, make: bool, page: usize) -> Vec<String> {
    let mut s = State { genre: s.genre.clone(), theme: s.theme.clone(), players: s.players, typed: s.typed.clone(), further: s.further, friends: s.friends.clone(), ..default() };
    s.pages[make as usize] = page;
    let mut v = vec![home(make).to_string()];
    if page == 0 {
        v.push(mine(make).into());
    }
    v.extend(looks(&s, make));
    v
}

/// How many the market gives at once.
const PER_LOOK: usize = 24;

/// What the screen that's open needs from the market.
pub fn wants(focus: &Focus) -> Vec<String> {
    let s = &focus.discover;
    match &focus.screen {
        Screen::Title => vec![home(false).into()],
        Screen::Discover(make) => paths(s, *make, s.pages[*make as usize]),
        Screen::GamePage(key) => match market_key(key, focus) {
            Some(k) => vec![thing(&k)],
            None => vec![],
        },
        _ => vec![],
    }
}

/// The market's key for a page's: its code, or Potluck's own by id.
pub fn market_key(key: &str, focus: &Focus) -> Option<String> {
    if key.contains(':') {
        return (!key.starts_with("hosted:")).then(|| key.to_string());
    }
    if key.len() == 8 && key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        return Some(key.to_string());
    }
    focus.discover.item(&format!("base:{key}")).map(|i| i.key.clone()).or_else(|| crate::creations::ON_REQUEST.contains(&key).then(|| format!("base:{key}")))
}

/// Reads an answer by the address it was asked at.
pub fn read(path: &str, v: Value) -> Answer {
    let bad = |_| Answer::No(false, "The market said something this version of the game can't read.".into());
    if path.starts_with("/api/discover") {
        serde_json::from_value(v).map(Answer::Page).unwrap_or_else(bad)
    } else if path.starts_with("/api/search") {
        let more = v["more"].as_bool().unwrap_or(false);
        serde_json::from_value(v["items"].clone()).map(|l| Answer::List(l, more)).unwrap_or_else(bad)
    } else {
        serde_json::from_value(v).map(|t| Answer::Thing(Box::new(t))).unwrap_or_else(bad)
    }
}

/// How old an answer may get before it's asked for again, in seconds: who's
/// playing changes.
const STALE: f64 = 60.0;

/// Asks the market for what the open page needs, once the typing stops.
pub fn ask(time: Res<Time<Real>>, mut focus: ResMut<Focus>, settings: Res<Settings>, shares: Res<crate::share::ShareJobs>, net: Res<crate::net::Net>) {
    // somewhere online counts as played once the player is in
    if focus.discover.going.is_some() && matches!(&net.role, crate::net::Role::Client(c) if c.welcomed) {
        if let Some(r) = focus.discover.going.take() {
            focus.discover.played(r);
        }
    }
    // nothing about anyone goes out before the player has said who's playing,
    // and the title asks for nothing at all until then
    let on = match focus.screen {
        Screen::Discover(_) | Screen::GamePage(_) => true,
        Screen::Title => settings.age_asked,
        _ => false,
    };
    if focus.discover.since_saw > 0.0 || on {
        focus.discover.since_saw += time.delta_secs();
    }
    tell(&mut focus, &settings, &shares, on);
    if !on {
        return;
    }
    let dt = time.delta_secs();
    let typed = focus.fields.get("discover").cloned().unwrap_or_default();
    if focus.discover.friends.is_some() {
        let now = focus.live.games_friends_are_in().join(",");
        if focus.discover.friends.as_ref() != Some(&now) {
            focus.discover.friends = Some(now);
        }
    }
    let s = &mut focus.discover;
    s.clock += dt as f64;
    if typed != s.typed {
        s.settle += dt;
        if s.settle > 0.35 {
            s.typed = typed;
            s.settle = 0.0;
            s.further = 0;
        }
    } else {
        s.settle = 0.0;
    }
    let who = crate::share::Who { young: settings.young || !settings.age_asked, ..crate::share::Who::of(&settings) };
    for path in wants(&focus) {
        if !settings.age_asked && path.starts_with("/api/discover/mine") {
            continue;
        }
        let s = &mut focus.discover;
        let old = match s.got.get(&path) {
            Some((_, Answer::Asking)) => continue,
            Some((at, _)) => s.clock - at > STALE,
            None => true,
        };
        if old {
            // what's there stays while it's asked again
            match s.got.get_mut(&path) {
                Some(x) => x.0 = s.clock,
                None => {
                    s.got.insert(path.clone(), (s.clock, Answer::Asking));
                }
            }
            shares.look(&who, path, settings.age_asked);
        }
    }
}

/// An answer came: kept, unless it's only that the market is gone and there's
/// something from before.
pub fn heard(s: &mut State, path: String, answer: Answer) {
    if matches!(answer, Answer::No(..)) && s.got.get(&path).is_some_and(|a| !matches!(a.1, Answer::Asking | Answer::No(..))) {
        return;
    }
    s.got.insert(path, (s.clock, answer));
}

/// Tells the market how a visit went, as counts by row, once the player has
/// left (or every few minutes).
fn tell(focus: &mut Focus, settings: &Settings, shares: &crate::share::ShareJobs, on: bool) {
    let s = &mut focus.discover;
    if s.saw.is_empty() || (on && s.since_saw < 180.0) {
        return;
    }
    let saw = std::mem::take(&mut s.saw);
    s.since_saw = 0.0;
    if settings.age_asked && !settings.young {
        let seen: Vec<Value> = saw.into_iter().map(|((row, key), [shown, opened, played])| serde_json::json!({ "row": row, "key": key, "shown": shown, "opened": opened, "played": played })).collect();
        shares.saw(&crate::share::Who::of(settings), seen);
    }
}

/// Counts what a page showed, the first time it's drawn.
pub fn shown(focus: &mut Focus, drawn: &[usize]) {
    let tiles: Vec<(String, String)> = drawn.iter().filter_map(|&n| match focus.items.get(n).map(|i| &i.kind) {
        Some(Kind::Place(_, t)) => Some((t.row.clone(), t.key.clone())),
        _ => None,
    }).collect();
    for (row, key) in tiles {
        if focus.discover.saw.get(&(row.clone(), key.clone())).is_none_or(|c| c[0] == 0) {
            focus.discover.count(&row, &key, 0);
        }
    }
}

/// The player opened a tile, or played what's on a page.
pub fn opened(focus: &mut Focus, row: &str, key: &str) {
    focus.discover.count(row, key, 1);
}

// ---------- tiles ----------

/// A kind in a word, for a tile ("Game", "Creature").
pub fn kind_word(i: &Item) -> String {
    match i.play.as_str() {
        "round" => "Game".into(),
        "world" => "World".into(),
        "story" => "Story".into(),
        _ => crate::ui::kind_name(&i.kind).to_string(),
    }
}

/// "94% liked", "12 playing", "New": what a tile says beside its maker.
fn facts(i: &Item) -> Vec<String> {
    let mut v = vec![];
    if let Some(l) = i.liked {
        v.push(format!("{l}% liked"));
    }
    if i.play.is_empty() && i.worlds > 0 {
        v.push(format!("in {} {}", i.worlds, if i.worlds == 1 { "world" } else { "worlds" }));
    }
    v
}

fn badge(i: &Item, focus: &Focus) -> Option<(String, bool)> {
    match focus.live.friends_in(&i.key) {
        0 => {}
        1 => return Some(("1 FRIEND IN".into(), true)),
        n => return Some((format!("{n} FRIENDS IN"), true)),
    }
    if i.playing > 0 {
        return Some((format!("{} PLAYING", i.playing), true));
    }
    let make = i.play.is_empty();
    match i.badge.as_str() {
        "" => None,
        "official" => Some(("OFFICIAL".into(), true)),
        "arcade" => Some(("ARCADE".into(), true)),
        "new" => Some(("NEW".into(), false)),
        "updated" => Some(("UPDATED".into(), false)),
        "pick" => Some(("PICKED".into(), false)),
        theme => {
            let name = focus.discover.page(make).and_then(|p| p.themes.iter().find(|t| t.0 == theme)).map(|t| t.1.clone()).or_else(|| focus.discover.page(make).and_then(|p| p.holiday.as_ref()).filter(|h| h.theme == theme).map(|h| h.name.clone()));
            name.map(|n| (n.to_uppercase(), false))
        }
    }
}

/// The creation here that a market item is, when there is one.
pub fn here(i: &Item, lib: &Library) -> Option<String> {
    if !i.base.is_empty() {
        return lib.list.contains_key(&i.base).then(|| i.base.clone());
    }
    if i.code.is_empty() {
        return None;
    }
    lib.list.values().find(|c| c.code.as_deref() == Some(i.code.as_str())).map(|c| c.id.clone())
}

fn tile(i: &Item, row: &str, focus: &Focus, lib: &Library) -> Line {
    let mut line = vec![];
    if i.official && i.by.is_empty() {
        line.push("by Potluck".to_string());
    } else if !i.by.is_empty() {
        line.push(format!("by {}", i.by));
    }
    line.extend(facts(i));
    Line {
        label: i.name.clone(),
        kind: Kind::Place(
            Act::GamePage(i.key.clone()),
            Box::new(Tile {
                key: i.key.clone(),
                kind: kind_word(i),
                line: line.join("  \u{b7}  "),
                about: i.about.clone(),
                badge: badge(i, focus),
                cover: (i.cover && !i.code.is_empty()).then(|| (i.code.clone(), i.version)),
                here: here(i, lib),
                shelf: false,
                row: row.into(),
            }),
        ),
    }
}

/// One of the games here, as a tile.
fn local_tile(g: &crate::games::Game, row: &str) -> Line {
    let mut line = if g.by.is_empty() { "On the official servers".to_string() } else { format!("by {}", g.by) };
    if g.here.is_some() {
        line.push_str("  \u{b7}  here");
    }
    Line {
        label: g.name.clone(),
        kind: Kind::Place(Act::GamePage(g.key.clone()), Box::new(Tile { key: g.key.clone(), kind: "Game".into(), line, about: g.about.clone(), badge: g.badge().filter(|b| b.1), here: g.here.clone(), row: row.into(), ..default() })),
    }
}

fn recent_tile(r: &Recent, focus: &Focus, lib: &Library) -> Line {
    let known = (!r.key.is_empty()).then(|| focus.discover.item(&r.key)).flatten();
    let kind = match r.what.as_str() {
        "world" => "Your world",
        "game" => "Game",
        "official" if known.is_some_and(|i| i.play == "round") => "Game",
        _ => "World",
    };
    let when = crate::worlds::ago(r.at);
    let here = match r.what.as_str() {
        "game" => Some(r.id.clone()),
        _ => known.and_then(|i| here(i, lib)),
    };
    Line {
        label: r.name.clone(),
        kind: Kind::Place(
            r.act(),
            Box::new(Tile {
                key: r.key.clone(),
                kind: kind.into(),
                line: when,
                about: match r.what.as_str() {
                    "world" => "Your world, as you left it.".into(),
                    "game" => "On this computer. Start a round alone, or with friends from its page.".into(),
                    _ => "Back where you were playing.".into(),
                },
                badge: known.filter(|i| i.playing > 0).map(|i| (format!("{} PLAYING", i.playing), true)),
                cover: known.filter(|i| i.cover && !i.code.is_empty()).map(|i| (i.code.clone(), i.version)),
                here,
                shelf: false,
                row: String::new(),
            }),
        ),
    }
}

fn chip(label: impl Into<String>, act: Act) -> Line {
    Line { label: label.into(), kind: Kind::Chip(act) }
}

/// A friend's open world, as a tile.
fn open_tile(w: &crate::share::OpenWorld) -> Line {
    let here = if w.players == 1 { "1 HERE".to_string() } else { format!("{} HERE", w.players) };
    let line = if w.invited { format!("{} invited you", w.by) } else { format!("{}'s world", w.by) };
    Line { label: w.name.clone(), kind: Kind::Place(Act::JoinCode(w.code.clone()), Box::new(Tile { kind: "World".into(), line, about: format!("{} has it open now. Join them.", w.by), badge: Some((here, true)), ..default() })) }
}

fn server_tile(s: &crate::share::Listed) -> Line {
    let full = s.max_players > 0 && s.players >= s.max_players;
    let mut about = s.about.clone();
    if !s.creations.is_empty() {
        about.push_str(&format!("{}Runs {}.", if about.is_empty() { "" } else { " " }, s.creations.join(", ")));
    }
    match s.join.as_str() {
        "list" => about.push_str(" Invited players only."),
        "signed-in" => about.push_str(" Signed-in players only."),
        _ => {}
    }
    Line {
        label: s.name.clone(),
        kind: Kind::Place(
            Act::JoinAddress(s.address.clone()),
            Box::new(Tile { kind: "World".into(), line: if full { "Full just now".into() } else { "A players' server".into() }, about, badge: (s.players > 0).then(|| (format!("{} OF {}", s.players, s.max_players), true)), ..default() }),
        ),
    }
}

/// Puts the tiles in a row or on a shelf under a heading; nothing for none.
fn row(v: &mut Vec<Line>, title: &str, tiles: Vec<Line>) {
    if tiles.is_empty() {
        return;
    }
    v.push(Line { label: title.into(), kind: Kind::Head });
    v.extend(tiles);
}

fn shelf(tiles: impl IntoIterator<Item = Line>) -> Vec<Line> {
    tiles
        .into_iter()
        .map(|mut l| {
            if let Kind::Place(_, t) = &mut l.kind {
                t.shelf = true;
            }
            l
        })
        .collect()
}

/// The page of Discover that's open.
pub fn items(focus: &Focus, lib: &Library, settings: &Settings, info: &WorldInfo, make: bool) -> (String, Vec<Line>) {
    let s = &focus.discover;
    let mut v = vec![];
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    let offline = s.offline(make);
    if offline {
        v.push(note(if make { "No internet: showing what's on this computer." } else { "No internet: showing what you can play on this computer." }));
    }
    let page = s.pages[make as usize].min(PLAY.len() - 1);
    let friends = |v: &mut Vec<Line>| {
        if settings.join_worlds {
            row(v, "Friends' worlds, open now", focus.open_worlds.iter().map(open_tile).collect());
        }
    };
    // the games this player made have a row of their own, high up
    let made = || {
        let games = crate::games::all(lib, &focus.games_worlds, &focus.games_heard);
        games.iter().filter(|g| g.mine).map(|g| local_tile(g, "made")).collect::<Vec<_>>()
    };
    // the rest on this computer; `own_only` leaves out the ones that come with Potluck
    let locals = |own_only: bool| {
        let games = crate::games::all(lib, &focus.games_worlds, &focus.games_heard);
        games.iter().filter(|g| g.here.is_some() && !g.mine && !(own_only && g.ours)).map(|g| local_tile(g, "here")).collect::<Vec<_>>()
    };
    match (make, page) {
        (false, 0) => {
            row(&mut v, "Continue", s.recent.iter().map(|r| recent_tile(r, focus, lib)).collect());
            friends(&mut v);
            row(&mut v, "Games you made", made());
            own_rows(&mut v, focus, lib, make);
            market_rows(&mut v, focus, lib, make);
            // what the official servers open next, the soonest first
            let mut soon: Vec<_> = crate::games::all(lib, &focus.games_worlds, &focus.games_heard).into_iter().filter(|g| g.official.is_none() && g.opens_in.is_some()).collect();
            soon.sort_by_key(|g| g.opens_in);
            row(&mut v, "Coming up", soon.iter().map(|g| local_tile(g, "coming")).collect());
            genres(&mut v, focus, make);
            // online, the market's rows show what comes with Potluck, but a
            // game the player kept here is never left out
            row(&mut v, "On this computer", locals(s.page(false).is_some() && !info.in_world));
            if !offline {
                v.push(button("Go to the Lobby", Act::PlayOfficial));
            }
        }
        (true, 0) => {
            own_rows(&mut v, focus, lib, make);
            market_rows(&mut v, focus, lib, make);
            genres(&mut v, focus, make);
            if s.page(true).is_none() {
                // the player's own first, then what comes with Potluck
                let mut here: Vec<_> = lib.list.values().filter(|c| !lib.is_minigame(&c.id)).collect();
                here.sort_by_key(|c| matches!(c.origin, Origin::Base));
                row(&mut v, "On this computer", here.into_iter().take(PER_LOOK).map(|c| local_thing(c, lib)).collect());
            }
            // younger players see what's checked for all ages only, here
            if !settings.young && s.page(true).is_some() {
                v.push(button("Open the market in a browser", Act::Market("/".into(), "Make and collect".into())));
            }
        }
        (false, 4) => {
            friends(&mut v);
            if focus.open_worlds.is_empty() {
                v.push(note(if settings.join_worlds { "None of your friends has a world open just now. When one does, it's here." } else { "A parent turned off joining friends' worlds." }));
            }
            let made: Vec<Line> = focus.friends_made.iter().flatten().filter(|m| matches!(m.kind.as_str(), "game" | "world" | "story")).map(friend_tile).collect();
            row(&mut v, "Games and worlds your friends made", made);
            let rest: Vec<Line> = focus.friends_made.iter().flatten().filter(|m| !matches!(m.kind.as_str(), "game" | "world" | "story")).take(12).map(friend_tile).collect();
            row(&mut v, "More from your friends", rest);
            v.push(button("Join with a code or an address", Act::OpenJoin));
            v.push(button("Social", Act::OpenFriends));
        }
        _ => {
            if page == search(make) {
                v.push(field("Search", "discover", focus.fields.get("discover").cloned().unwrap_or_default()));
            }
            genres(&mut v, focus, make);
            if (make, page) == (false, 2) && settings.servers {
                let list: Vec<Line> = focus.servers.iter().filter(|x| x.all_ages || !settings.young).map(server_tile).collect();
                row(&mut v, "Players' servers", list);
            }
            if (make, page) == (false, 1) {
                row(&mut v, "Games you made", made());
            }
            results(&mut v, focus, lib, make, page);
            if (make, page) == (false, 1) {
                row(&mut v, "On this computer", shelf(locals(false)));
            }
            if (make, page) == (false, 2) {
                if !offline {
                    v.push(button("Go to the Lobby", Act::PlayOfficial));
                }
                v.push(button("Join with a code or an address", Act::OpenJoin));
            }
            if page == search(make) {
                v.push(button("Enter a code", Act::OpenCode));
            }
        }
    }
    ((if make { "Make and collect" } else { "Play" }).into(), v)
}

/// This player's own rows: friends, makers they follow, favorites. They come
/// when they come: nothing is said while they're missing.
fn own_rows(v: &mut Vec<Line>, focus: &Focus, lib: &Library, make: bool) {
    if let Some((_, Answer::Page(p))) = focus.discover.got.get(mine(make)) {
        for r in &p.rows {
            row(v, &r.title, r.items.iter().map(|i| tile(i, &r.id, focus, lib)).collect());
        }
    }
}

/// The rows the market put together.
fn market_rows(v: &mut Vec<Line>, focus: &Focus, lib: &Library, make: bool) {
    match focus.discover.got.get(home(make)).map(|a| &a.1) {
        Some(Answer::Page(p)) => {
            for r in &p.rows {
                row(v, &r.title, r.items.iter().map(|i| tile(i, &r.id, focus, lib)).collect());
            }
            if p.rows.is_empty() {
                v.push(note("Nothing is out for everyone yet. Be the first: the Workshop has all you need."));
            }
        }
        Some(Answer::No(false, why)) => v.push(note(why.clone())),
        Some(Answer::No(true, _)) => {}
        _ => v.push(note("Asking the market...")),
    }
}

/// The genres and themes to look through, as small buttons: the one chosen
/// first, to take it away.
fn genres(v: &mut Vec<Line>, focus: &Focus, make: bool) {
    let s = &focus.discover;
    let Some(p) = s.page(make) else { return };
    let page = s.pages[make as usize];
    let all: Vec<(bool, &(String, String))> = p.genres.iter().filter(|_| !make).map(|g| (false, g)).chain(p.themes.iter().map(|t| (true, t))).collect();
    if all.is_empty() {
        return;
    }
    if page == 0 {
        v.push(Line { label: "Look by kind".into(), kind: Kind::Head });
    }
    for (theme, (key, name)) in &all {
        let on = *key == if *theme { &s.theme } else { &s.genre }.as_str();
        if on {
            v.push(chip(format!("{name}  \u{d7}"), Act::DiscoverBy(*theme, String::new())));
        }
    }
    if page == search(make) && !make {
        let label = if s.players == 0 { "Any number of players".to_string() } else if s.players == 1 { "For 1 player  \u{d7}".into() } else { format!("For {} players  \u{d7}", s.players) };
        v.push(chip(label, Act::DiscoverPlayers));
        if s.friends.is_some() {
            v.push(chip("Friends are in  \u{d7}", Act::DiscoverFriends));
        } else if !focus.live.games_friends_are_in().is_empty() {
            v.push(chip("Friends are in", Act::DiscoverFriends));
        }
    }
    let most = if page == 0 { 14 } else { 10 };
    for (theme, (key, name)) in all.iter().take(most) {
        let on = *key == if *theme { &s.theme } else { &s.genre }.as_str();
        if !on {
            v.push(chip(name.clone(), Act::DiscoverBy(*theme, key.clone())));
        }
    }
}

/// What a page or a search found, on a shelf, with more when there's more.
fn results(v: &mut Vec<Line>, focus: &Focus, lib: &Library, make: bool, page: usize) {
    let s = &focus.discover;
    let paths = looks(s, make);
    if paths.is_empty() {
        v.push(note(if s.friends.is_some() { "None of your friends is in a game just now." } else if make { "Type what you're after: a creature, a maker, a kind of block." } else { "Type a game, a world or who made it, or choose a kind above." }));
        return;
    }
    let name = if page == search(make) { "search".to_string() } else { format!("all-{}", if make { MAKE[page] } else { PLAY[page] }.to_lowercase().replace(' ', "-")) };
    let (mut tiles, mut more, mut waiting) = (vec![], false, false);
    for p in &paths {
        match s.got.get(p).map(|a| &a.1) {
            Some(Answer::List(l, m)) => {
                tiles.extend(l.iter().map(|i| tile(i, &name, focus, lib)));
                more = *m;
            }
            Some(Answer::No(true, _)) => {}
            Some(Answer::No(false, why)) => v.push(note(why.clone())),
            _ => waiting = true,
        }
    }
    let none = tiles.is_empty();
    row(v, if page == search(make) { "Found" } else { "Everything" }, shelf(tiles));
    if waiting {
        v.push(note("Asking the market..."));
    } else if none && !s.offline(make) {
        v.push(note(if page == search(make) { "Nothing has that in it. Try fewer words." } else { "Nothing here yet. Make the first: the Workshop has all you need." }));
    } else if more {
        v.push(button("Show more", Act::DiscoverMore));
    }
}

fn local_thing(c: &crate::creations::Creation, _lib: &Library) -> Line {
    Line {
        label: c.manifest.name.clone(),
        kind: Kind::Place(Act::Inside(c.id.clone()), Box::new(Tile { kind: crate::ui::kind_name(&c.manifest.kind).into(), line: format!("by {}", c.manifest.by), about: c.manifest.about.clone(), here: Some(c.id.clone()), ..default() })),
    }
}

fn friend_tile(m: &crate::share::FriendMade) -> Line {
    Line {
        label: m.name.clone(),
        kind: Kind::Place(
            Act::GamePage(m.code.clone()),
            Box::new(Tile { key: m.code.clone(), kind: crate::ui::kind_name(&m.kind).into(), line: format!("by {}", m.by), about: m.about.clone(), cover: m.cover.then(|| (m.code.clone(), m.version as i64)), row: "friends".into(), ..default() }),
        ),
    }
}

/// The title's strip: what's going on right now.
pub fn strip(focus: &Focus, lib: &Library, settings: &Settings) -> Vec<Line> {
    let mut v: Vec<Line> = vec![];
    if settings.join_worlds {
        v.extend(focus.open_worlds.iter().take(2).map(open_tile));
    }
    if let Some(p) = focus.discover.page(false) {
        let mut seen = std::collections::HashSet::new();
        let mut all: Vec<(&str, &Item)> = p.rows.iter().flat_map(|r| r.items.iter().map(move |i| (r.id.as_str(), i))).filter(|(_, i)| seen.insert(i.key.as_str())).collect();
        // the fullest first; with nobody about, the rows' own order
        all.sort_by_key(|(_, i)| std::cmp::Reverse(i.playing));
        v.extend(all.into_iter().take(STRIP).map(|(r, i)| tile(i, r, focus, lib)));
        v.truncate(STRIP);
        // a holiday's days: its games come last, where they're always found
        if let Some(h) = &p.holiday {
            let left = (h.ends - crate::worlds::now() as i64).max(0) / 86_400;
            let line = match left {
                0 => "The last day".to_string(),
                1 => "1 day left".into(),
                n => format!("{n} days left"),
            };
            v.truncate(STRIP - 1);
            v.push(Line { label: h.name.clone(), kind: Kind::Place(Act::DiscoverBy(true, h.theme.clone()), Box::new(Tile { kind: "Holiday".into(), line, badge: Some(("ON NOW".into(), false)), ..default() })) });
        }
    }
    v.truncate(STRIP);
    v
}

/// How many tiles the title's strip has.
pub const STRIP: usize = 5;

// ---------- a page for one thing ----------

/// Everything known about what a page is for: from the market, from this
/// computer and from the official servers.
#[derive(Clone, Debug, Default)]
pub struct About {
    pub item: Item,
    pub here: Option<String>,
    /// Where the official servers have it: address and world.
    pub official: Option<(String, String)>,
    pub opens_in: Option<i64>,
}

pub fn about(key: &str, focus: &Focus, lib: &Library) -> Option<About> {
    let mkey = market_key(key, focus);
    let told = mkey.as_deref().and_then(|k| focus.discover.item(k)).cloned();
    let short = key.strip_prefix("base:").unwrap_or(key);
    let games = crate::games::all(lib, &focus.games_worlds, &focus.games_heard);
    let game = games.into_iter().find(|g| g.key == short || g.code.as_deref() == Some(short) || told.as_ref().is_some_and(|t| !t.code.is_empty() && g.code.as_ref() == Some(&t.code)));
    let made = focus.friends_made.iter().flatten().find(|m| m.code == key);
    let c = lib.list.get(short).or_else(|| lib.list.values().find(|c| c.code.as_deref() == Some(short)));
    let mut a = About { here: c.map(|c| c.id.clone()), ..default() };
    if let Some(t) = told {
        a.item = t;
        if a.item.official && !a.item.address.is_empty() {
            a.official = Some((a.item.address.clone(), a.item.world.clone()));
        }
    } else if let Some(g) = &game {
        a.item = Item { key: key.into(), code: g.code.clone().unwrap_or_default(), base: if g.ours { g.key.clone() } else { String::new() }, name: g.name.clone(), kind: "game".into(), play: "round".into(), about: g.about.clone(), by: g.by.clone(), official: g.ours, ..default() };
    } else if let Some(m) = made {
        a.item = Item { key: m.code.clone(), code: m.code.clone(), name: m.name.clone(), kind: m.kind.clone(), play: if matches!(m.kind.as_str(), "game" | "world") { "world".into() } else if m.kind == "story" { "story".into() } else { String::new() }, about: m.about.clone(), by: m.by.clone(), handle: m.handle.clone(), version: m.version as i64, cover: m.cover, remixes: m.remixes, ..default() };
    } else if let Some(c) = c {
        a.item = Item { key: key.into(), code: c.code.clone().unwrap_or_default(), name: c.manifest.name.clone(), kind: c.manifest.kind.clone(), about: c.manifest.about.clone(), by: c.manifest.by.clone(), ..default() };
    } else {
        return None;
    }
    if let Some(g) = &game {
        a.opens_in = g.opens_in;
        if let Some(o) = &g.official {
            a.official = Some((o.address.clone(), o.world.clone()));
            a.item.playing = a.item.playing.max(o.players as i64);
        }
    }
    Some(a)
}

/// The page for one game, world or thing to make with.
pub fn thing_items(key: &str, focus: &Focus, lib: &Library, settings: &Settings, info: &WorldInfo) -> (String, Vec<Line>) {
    let s = &focus.discover;
    let mkey = market_key(key, focus);
    let Some(a) = about(key, focus, lib) else {
        let mut v = vec![];
        v.push(note(match mkey.as_deref().and_then(|k| s.got.get(&thing(k))).map(|x| &x.1) {
            Some(Answer::No(true, _)) => "This needs internet, and the market didn't answer.".to_string(),
            Some(Answer::No(false, why)) => why.clone(),
            _ => "Asking the market...".into(),
        }));
        v.push(button("Back", Act::Back));
        return ("One moment".into(), v);
    };
    let i = &a.item;
    let page = mkey.as_deref().and_then(|k| s.thing(k));
    let mut v = vec![];
    match PARTS[s.part.min(PARTS.len() - 1)] {
        "What's new" => {
            match page {
                Some(t) if !t.news.is_empty() => {
                    for n in &t.news {
                        let when = crate::worlds::ago(n.at.max(0) as u64);
                        v.push(Line { label: format!("Version {}  \u{b7}  {when}", n.version), kind: Kind::Head });
                        v.push(note(if n.note.trim().is_empty() || n.note.trim() == format!("Version {}", n.version) { "The maker didn't say what changed.".to_string() } else { n.note.clone() }));
                    }
                }
                Some(_) => v.push(note(if i.official { "Changes to Potluck's own games come with new versions of the game." } else { "Nothing new to tell." })),
                None => v.push(note("What's new comes from the market, which hasn't answered.")),
            }
            v.push(button("Back", Act::Back));
        }
        "Goes with it" => {
            if let Some(t) = page {
                let tiles = |l: &[Item], id: &str| l.iter().map(|i| tile(i, id, focus, lib)).collect::<Vec<_>>();
                row(&mut v, "People who played this also played", tiles(&t.also, "also"));
                row(&mut v, "Made with", tiles(&t.made_with, "made-with"));
                row(&mut v, "Worlds and games that use it", tiles(&t.used_by, "used-by"));
                row(&mut v, "Remixes of it", tiles(&t.remixes, "remixes"));
            }
            if v.is_empty() {
                v.push(note("Nothing goes with it yet. What people play next, what it's made with and remixes of it show here."));
            }
            v.push(button("Back", Act::Back));
        }
        _ => {
            play_lines(&mut v, &a, focus, lib, settings, info);
            if let Some(t) = page.filter(|_| settings.age_asked) {
                if !t.me.mine {
                    if !i.code.is_empty() {
                        v.push(chip(if t.me.favorite { "Favorite  \u{d7}" } else { "Favorite" }, Act::Favorite(i.key.clone(), !t.me.favorite)));
                    }
                    if let Some(on) = t.me.following.filter(|_| !i.handle.is_empty()) {
                        v.push(chip(if on { format!("Following {}  \u{d7}", i.by) } else { format!("Follow {}", i.by) }, Act::Follow(i.handle.clone(), !on)));
                    }
                    if t.me.played || t.me.vote.is_some() {
                        v.push(chip(if t.me.vote == Some(true) { "I like it  \u{d7}" } else { "I like it" }, Act::Vote(i.key.clone(), (t.me.vote != Some(true)).then_some(true), vec![])));
                        v.push(chip(if t.me.vote == Some(false) { "Not for me  \u{d7}" } else { "Not for me" }, Act::Vote(i.key.clone(), (t.me.vote != Some(false)).then_some(false), vec![])));
                    }
                    if t.me.vote == Some(true) {
                        v.push(note("What's good about it? Up to three."));
                        let said: Vec<&str> = focus.fields.get("says").map(|x| x.split(' ').filter(|w| !w.is_empty()).collect()).unwrap_or_default();
                        for (k, words) in SAYS {
                            let on = said.contains(k);
                            let mut next: Vec<String> = said.iter().filter(|x| *x != k).map(|x| x.to_string()).collect();
                            if !on {
                                next.push(k.to_string());
                            }
                            if next.len() <= 3 {
                                v.push(chip(if on { format!("{words}  \u{d7}") } else { words.to_string() }, Act::Vote(i.key.clone(), Some(true), next)));
                            }
                        }
                    }
                }
            }
            if !i.code.is_empty() && page.is_some_and(|t| t.me.mine) {
                v.push(button("How it's doing", Act::Numbers(crate::numbers::Ask::Open(i.code.clone()))));
            }
            if i.play == "round" && !i.code.is_empty() && !settings.young && page.is_some_and(|t| t.me.mine) {
                v.push(button("The Arcade", Act::Arcade(crate::arcade::Ask::Open(i.code.clone()))));
            }
            if !i.handle.is_empty() {
                v.push(button(format!("More by {}", i.by), Act::DiscoverMaker(i.play.is_empty(), i.handle.clone())));
            }
            if let Some(id) = &a.here {
                v.push(button("Look inside", Act::Inside(id.clone())));
                if !matches!(lib.list.get(id).map(|c| &c.origin), Some(Origin::Mine)) {
                    v.push(button("Remix it", Act::Remix(id.clone())));
                }
            }
            if !i.code.is_empty() && page.is_some_and(|t| !t.me.mine) && settings.age_asked {
                v.push(button("Report it", Act::OpenReportCode(i.code.clone())));
            }
            v.push(button("Back", Act::Back));
        }
    }
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    (i.name.clone(), v)
}

/// The ways to play something, or to get it.
fn play_lines(v: &mut Vec<Line>, a: &About, focus: &Focus, lib: &Library, settings: &Settings, info: &WorldInfo) {
    let i = &a.item;
    // friends first: where they are is where this player most likely wants to be
    for f in focus.live.friends.iter().filter(|f| f.join && f.playing.as_ref().is_some_and(|p| p.key == i.key)).take(3) {
        v.push(button(if f.ask { format!("Ask to join {}", f.name) } else { format!("Join {}", f.name) }, Act::Social(crate::party::Ask::Join(f.handle.clone()))));
    }
    match i.play.as_str() {
        "round" => {
            if let Some((address, world)) = &a.official {
                v.push(button("Play", Act::JoinOfficialGame(address.clone(), world.clone())));
                v.push(note(if i.playing > 0 { format!("{} playing now, on LinuxGroove's servers.", i.playing) } else { "On LinuxGroove's servers. Be the first in.".to_string() }));
            } else if i.arcade {
                v.push(button("Play", Act::Arcade(crate::arcade::Ask::Play(i.code.clone(), i.name.clone()))));
                v.push(note(if i.playing > 0 { format!("{} playing now, on LinuxGroove's servers.", i.playing) } else { "On LinuxGroove's servers. A round starts when you come.".to_string() }));
            } else if !i.address.is_empty() && settings.servers {
                v.push(button("Play", Act::JoinAddress(i.address.clone())));
                v.push(note("On a players' server."));
            }
            if a.here.is_some() || !i.code.is_empty() {
                let (solo, host) = match (&a.here, i.code.is_empty()) {
                    // the newest version, when the market can be reached
                    (_, false) => (Act::GetGame(i.code.clone(), false), Act::GetGame(i.code.clone(), true)),
                    (Some(id), true) => (Act::SoloGame(id.clone()), Act::HostGame(id.clone())),
                    (None, true) => unreachable!(),
                };
                if settings.share_worlds {
                    v.push(button("Host for friends", host));
                    v.push(note("Runs on this computer, and friends join with a code."));
                }
                v.push(button(if v.is_empty() { "Play" } else { "Play alone" }, solo));
            }
            if let Some(s) = a.opens_in {
                v.push(note(format!("{} on the official servers.", crate::games::opens(s))));
            }
        }
        "story" => {
            if !i.code.is_empty() {
                v.push(button("Begin the story", Act::LoadCode(i.code.clone())));
                v.push(note("Your own copy of its world, played on this computer: survival, no cheats. Invite friends once you're in."));
            }
        }
        "world" => {
            if let Some((address, world)) = &a.official {
                v.push(button("Go there", Act::JoinOfficialGame(address.clone(), world.clone())));
                v.push(note("On LinuxGroove's servers. It keeps going while you're away."));
            } else if !i.address.is_empty() && settings.servers {
                v.push(button("Go there", Act::JoinAddress(i.address.clone())));
            }
            if !i.code.is_empty() {
                v.push(button("Get my own copy", Act::LoadCode(i.code.clone())));
                v.push(note("It goes in My worlds, to play alone or with friends."));
            }
        }
        _ => match &a.here {
            Some(id) => {
                let screen = lib.list.get(id).is_some_and(|c| c.manifest.on_screen_only());
                if info.in_world && !screen && !lib.running.contains(id) {
                    v.push(button("Bring into this world", Act::Run(id.clone())));
                }
                v.push(note("It's in your Workshop."));
            }
            None if !i.code.is_empty() => {
                if info.in_world {
                    v.push(button("Add to this world", Act::LoadCode(i.code.clone())));
                }
                v.push(button("Add to my Workshop", Act::AddMade(i.code.clone())));
                v.push(note("Yours to put in any of your worlds, to look inside and to remix."));
            }
            None => {}
        },
    }
}

/// "Party  ·  Tag", "2 to 16 players", "About 10 minutes": a thing's page's facts.
pub fn chips(a: &About, focus: &Focus) -> Vec<String> {
    let i = &a.item;
    let make = i.play.is_empty();
    let page = focus.discover.page(make);
    let mut v: Vec<String> = i.genres.iter().filter_map(|g| page.and_then(|p| p.genres.iter().find(|x| x.0 == *g)).map(|x| x.1.clone())).collect();
    v.extend(i.themes.iter().filter_map(|g| page.and_then(|p| p.themes.iter().find(|x| x.0 == *g)).map(|x| x.1.clone())));
    if let Some(l) = i.liked {
        v.push(format!("{l}% liked"));
    }
    match i.players {
        (_, 0) => {}
        (a, b) if a == b => v.push(format!("{a} {}", if a == 1 { "player" } else { "players" })),
        (a, b) => v.push(format!("{a} to {b} players")),
    }
    if i.minutes > 0 {
        v.push(format!("About {} {}", i.minutes, if i.minutes == 1 { "minute" } else { "minutes" }));
    }
    if i.pad {
        v.push("Good with a controller".into());
    }
    if i.favorites > 0 {
        v.push(format!("{} {}", i.favorites, if i.favorites == 1 { "favorite" } else { "favorites" }));
    }
    if i.remixes > 0 {
        v.push(format!("{} {}", i.remixes, if i.remixes == 1 { "remix" } else { "remixes" }));
    }
    if i.version > 0 {
        v.push(format!("Version {}", i.version));
    }
    if a.here.is_some() {
        v.push("On this computer".into());
    }
    v
}

// ---------- moving about ----------

/// One line of a screen with tiles: the items on it, side by side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    /// It goes on past the screen's edge: moving along it brings the rest in.
    pub slides: bool,
}

/// A screen's items in lines: tiles in rows (or `cols` to a line on a shelf),
/// small buttons together, everything else on a line of its own.
pub fn lines(items: &[Line], cols: usize) -> Vec<Span> {
    let mut v = vec![];
    let mut i = 0;
    while i < items.len() {
        let start = i;
        match &items[i].kind {
            Kind::Place(_, t) => {
                let shelf = t.shelf;
                while i < items.len() && matches!(&items[i].kind, Kind::Place(_, t) if t.shelf == shelf) && (!shelf || i - start < cols.max(1)) {
                    i += 1;
                }
                v.push(Span { start, end: i, slides: !shelf });
            }
            Kind::Chip(_) => {
                while i < items.len() && matches!(items[i].kind, Kind::Chip(_)) {
                    i += 1;
                }
                v.push(Span { start, end: i, slides: false });
            }
            _ => {
                i += 1;
                v.push(Span { start, end: i, slides: false });
            }
        }
    }
    v
}

/// The name a row's place is remembered by: the heading over it.
pub fn row_name(items: &[Line], start: usize) -> String {
    items[..start].iter().rev().find(|i| i.kind == Kind::Head).map(|i| i.label.clone()).unwrap_or_default()
}

/// The first tile a sliding row of `n` shows when it was left on `at`, with
/// `cols` on the screen.
pub fn slid(at: usize, n: usize, cols: usize) -> usize {
    if n <= cols { 0 } else { (at + 1).saturating_sub(cols).min(n - cols) }
}

/// Where a press goes from `sel`: along a line, or up and down between lines,
/// back to the tile a row was left on (or the one above or below on a shelf).
pub fn step(items: &[Line], sel: usize, cols: usize, at: &BTreeMap<String, usize>, dx: i32, dy: i32, can: impl Fn(usize) -> bool) -> usize {
    let spans = lines(items, cols);
    let Some(mut n) = spans.iter().position(|s| sel >= s.start && sel < s.end) else { return sel };
    let col = sel - spans[n].start;
    if dx != 0 {
        let to = (sel as i32 + dx).clamp(spans[n].start as i32, spans[n].end as i32 - 1) as usize;
        return if can(to) { to } else { sel };
    }
    let from = spans[n];
    let mut left = dy.abs();
    let mut best = sel;
    while left > 0 {
        let next = n as i32 + dy.signum();
        if next < 0 || next as usize >= spans.len() {
            break;
        }
        n = next as usize;
        let s = spans[n];
        if !can(s.start) {
            continue;
        }
        let place = |i: usize| matches!(&items[i].kind, Kind::Place(..));
        let c = if s.slides && place(s.start) {
            at.get(&row_name(items, s.start)).copied().unwrap_or(0)
        } else if place(s.start) && place(from.start) && !from.slides {
            col
        } else {
            0
        };
        best = s.start + c.min(s.end - s.start - 1);
        left -= 1;
    }
    best
}

// ---------- covers ----------

/// Pictures of what's on the market, fetched as they're shown and kept in
/// the data folder by code and version.
#[derive(Resource)]
pub struct Covers {
    list: HashMap<String, Option<Handle<Image>>>,
    tx: std::sync::mpsc::Sender<(String, Option<(u32, u32, Vec<u8>)>)>,
    rx: std::sync::Mutex<std::sync::mpsc::Receiver<(String, Option<(u32, u32, Vec<u8>)>)>>,
    busy: usize,
    /// Goes up when one arrives, so the menu draws again.
    pub version: u64,
}

impl Default for Covers {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Covers { list: default(), tx, rx: rx.into(), busy: 0, version: 0 }
    }
}

impl Covers {
    pub fn get(&self, cover: &Option<(String, i64)>) -> Option<Handle<Image>> {
        let (code, version) = cover.as_ref()?;
        self.list.get(&format!("{code}-{version}")).cloned().flatten()
    }
}

/// A cover is this big at most, in bytes and across.
const COVER_BYTES: u64 = 600 * 1024;
const COVER_WIDE: u32 = 1280;

fn covers_dir() -> std::path::PathBuf {
    crate::settings::data_dir().join("covers")
}

fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let kind = image::guess_format(bytes).ok()?;
    if !matches!(kind, image::ImageFormat::Jpeg | image::ImageFormat::Png) {
        return None;
    }
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(bytes), kind);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(COVER_WIDE);
    limits.max_image_height = Some(COVER_WIDE);
    r.limits(limits);
    let img = r.decode().ok()?;
    // cut to the shape tiles show, so a 16:9 cover isn't squashed into it
    let (w, h) = (img.width(), img.height());
    let shape = crate::photos::SIZE;
    let (tw, th) = if w * shape.y > h * shape.x { (h * shape.x / shape.y, h) } else { (w, w * shape.y / shape.x) };
    let img = img.crop_imm((w - tw) / 2, (h - th) / 2, tw.max(1), th.max(1)).to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// Fetches the covers of what's on the screen, a few at a time.
pub fn covers(mut covers: ResMut<Covers>, mut images: ResMut<Assets<Image>>, focus: Res<Focus>, settings: Res<Settings>) {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let came: Vec<_> = covers.rx.get_mut().map(|r| r.try_iter().collect()).unwrap_or_default();
    for (key, pic) in came {
        covers.busy = covers.busy.saturating_sub(1);
        let h = pic.map(|(w, h, data)| images.add(Image::new(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)));
        covers.list.insert(key, h);
        covers.version += 1;
    }
    if !matches!(focus.screen, Screen::Discover(_) | Screen::GamePage(_) | Screen::Title) {
        return;
    }
    let page = match &focus.screen {
        Screen::GamePage(key) => focus.discover.item(key).filter(|i| i.cover && !i.code.is_empty()).map(|i| (i.code.clone(), i.version)),
        _ => None,
    };
    let want = page.into_iter().chain(focus.items.iter().filter_map(|i| match &i.kind {
        Kind::Place(_, t) => t.cover.clone(),
        _ => None,
    }));
    for (code, version) in want.collect::<Vec<_>>() {
        if covers.busy >= 4 {
            break;
        }
        let key = format!("{code}-{version}");
        if covers.list.contains_key(&key) || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        covers.list.insert(key.clone(), None);
        covers.busy += 1;
        let (tx, market) = (covers.tx.clone(), settings.market.trim_end_matches('/').to_string());
        crate::time::spawn(move || {
            let file = covers_dir().join(format!("{key}.jpg"));
            let bytes = std::fs::read(&file).ok().or_else(|| {
                let b = crate::share::fetch_bytes(&format!("{market}/cover/{code}"), COVER_BYTES)?;
                decode(&b)?;
                let _ = std::fs::create_dir_all(covers_dir());
                // an older version's picture isn't shown again
                for old in std::fs::read_dir(covers_dir()).into_iter().flatten().flatten() {
                    if old.file_name().to_string_lossy().starts_with(&format!("{code}-")) {
                        let _ = std::fs::remove_file(old.path());
                    }
                }
                let _ = std::fs::write(&file, &b);
                Some(b)
            });
            let _ = tx.send((key, bytes.and_then(|b| decode(&b))));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{menu_items, tiled};

    fn items_of(n: usize, from: usize) -> Value {
        Value::from((0..n).map(|i| serde_json::json!({ "key": format!("ABCD{:04}", from + i), "code": format!("ABCD{:04}", from + i), "name": format!("Game {}", from + i), "kind": "game", "play": "round", "playing": i })).collect::<Vec<_>>())
    }

    fn play() -> Focus {
        let mut focus = Focus::default();
        focus.go(Screen::Discover(false));
        let page = serde_json::json!({ "rows": [{ "id": "now", "title": "Popular", "items": items_of(9, 0) }, { "id": "new", "title": "New", "items": items_of(9, 20) }], "genres": [["party", "Party"]], "themes": [["winter", "Winter"]] });
        let path = home(false).to_string();
        let a = read(&path, page);
        heard(&mut focus.discover, path, a);
        focus
    }

    fn all(focus: &Focus) -> Vec<Line> {
        menu_items(focus, &Library::default(), &default(), &Settings::default(), &default()).1
    }

    #[test]
    fn rows_slide_and_remember_where_they_were_left() {
        let focus = play();
        let v = all(&focus);
        assert!(tiled(&focus.screen));
        let first = v.iter().position(|i| i.label == "Game 0").expect("the first row");
        let can = |i: usize| v[i].selectable();
        let mut at = BTreeMap::new();
        // along the row, stopping at its end
        assert_eq!(step(&v, first, 5, &at, 1, 0, can), first + 1);
        assert_eq!(step(&v, first + 8, 5, &at, 1, 0, can), first + 8);
        assert_eq!(step(&v, first, 5, &at, -1, 0, can), first);
        // down to the next row's own place, over its heading, and back
        let second = v.iter().position(|i| i.label == "Game 20").unwrap();
        at.insert("Popular".to_string(), 6);
        assert_eq!(step(&v, first + 6, 5, &at, 0, 1, can), second);
        assert_eq!(step(&v, second, 5, &at, 0, -1, can), first + 6);
        // what shows of a row left on its seventh, five to a line
        assert_eq!(slid(6, 9, 5), 2);
        assert_eq!(slid(0, 9, 5), 0);
        assert_eq!(slid(8, 9, 5), 4);
    }

    #[test]
    fn friends_and_followed_makers_show_in_play() {
        let mut focus = play();
        focus.live.friends = vec![crate::party::Friend { handle: "drew".into(), name: "Drew".into(), on: true, playing: Some(crate::party::Doing { name: "Game 3".into(), key: "ABCD0003".into() }), join: true, ..default() }];
        let path = mine(false).to_string();
        assert!(wants(&focus).contains(&path));
        let a = read(&path, serde_json::json!({ "rows": [{ "id": "follows", "title": "From makers you follow", "items": items_of(1, 60) }] }));
        heard(&mut focus.discover, path, a);
        let v = all(&focus);
        assert!(v.iter().position(|i| i.label == "Game 60").unwrap() < v.iter().position(|i| i.label == "Popular").unwrap());
        let tile = v.iter().find(|i| i.label == "Game 3").unwrap();
        assert!(matches!(&tile.kind, Kind::Place(_, t) if t.badge.as_ref().is_some_and(|b| b.0 == "1 FRIEND IN")));
        // the search can be kept to where they are
        focus.discover.pages[0] = search(false);
        assert!(all(&focus).iter().any(|i| i.kind == Kind::Chip(Act::DiscoverFriends)));
        focus.discover.friends = Some("ABCD0003".into());
        assert_eq!(paths(&focus.discover, false, search(false)).pop().unwrap(), "/api/search?tab=play&keys=ABCD0003");
        // its page offers to join them, and to follow whoever made it
        let path = thing("ABCD0003");
        let mut item = items_of(4, 0)[3].clone();
        item["by"] = "Lin".into();
        item["handle"] = "lin".into();
        let a = read(&path, serde_json::json!({ "item": item, "me": { "following": false } }));
        heard(&mut focus.discover, path, a);
        focus.go(Screen::GamePage("ABCD0003".into()));
        let settings = Settings { age_asked: true, ..Settings::default() };
        let page = |f: &Focus| menu_items(f, &Library::default(), &default(), &settings, &default()).1;
        let v = page(&focus);
        assert_eq!(v[0].label, "Join Drew");
        assert!(v.iter().any(|i| i.kind == Kind::Chip(Act::Follow("lin".into(), true))));
        focus.discover.follow("lin", true);
        assert!(page(&focus).iter().any(|i| i.kind == Kind::Chip(Act::Follow("lin".into(), false))));
    }

    #[test]
    fn shelves_go_down_by_column() {
        let mut focus = play();
        focus.discover.pages[0] = 1;
        let path = paths(&focus.discover, false, 1).pop().unwrap();
        assert!(path.starts_with("/api/search?tab=play&kind=round"), "{path}");
        let a = read(&path, serde_json::json!({ "items": items_of(12, 40), "more": true }));
        heard(&mut focus.discover, path, a);
        let v = all(&focus);
        let first = v.iter().position(|i| i.label == "Game 40").unwrap();
        let can = |i: usize| v[i].selectable();
        assert_eq!(step(&v, first + 2, 5, &default(), 0, 1, can), first + 7);
        assert_eq!(step(&v, first + 9, 5, &default(), 0, 1, can), first + 11, "the short last line");
        assert!(v.iter().any(|i| i.kind == Kind::Button(Act::DiscoverMore)));
    }

    #[test]
    fn with_no_internet_it_shows_whats_here() {
        let mut focus = Focus::default();
        focus.go(Screen::Discover(false));
        heard(&mut focus.discover, home(false).into(), Answer::No(true, "gone".into()));
        let lib = Library::load();
        let v = menu_items(&focus, &lib, &default(), &Settings::default(), &default()).1;
        assert!(v.iter().any(|i| i.label.starts_with("No internet")));
        assert!(v.iter().any(|i| matches!(&i.kind, Kind::Place(Act::GamePage(k), _) if k == "bedwars" || k == "base:bedwars")), "the base games can still be played");
        // and an answer from before stays when the next one doesn't come
        let mut focus = play();
        heard(&mut focus.discover, home(false).into(), Answer::No(true, "gone".into()));
        assert!(focus.discover.page(false).is_some());
    }

    #[test]
    fn a_game_the_player_made_is_near_the_top_and_plays_from_its_page() {
        let mut lib = Library::load();
        let mut c = crate::creations::base_creation("bedwars").unwrap();
        (c.id, c.origin, c.manifest.name) = ("tides".into(), Origin::Mine, "Tides".into());
        lib.list.insert(c.id.clone(), c);
        let its = |l: &Line| matches!(&l.kind, Kind::Place(Act::GamePage(k), _) if k == "tides");
        let mut focus = play();
        for page in 0..2 {
            focus.discover.pages[0] = page;
            let v = menu_items(&focus, &lib, &default(), &Settings::default(), &default()).1;
            let at = v.iter().position(its).expect("it's there");
            assert_eq!((v[at - 1].label.as_str(), &v[at - 1].kind), ("Games you made", &Kind::Head));
            assert!(v.iter().position(|l| l.label == "Popular" || l.label == "Everything").is_none_or(|market| at < market), "over the market's");
            assert_eq!(v.iter().filter(|l| its(l)).count(), 1, "and only once");
        }
        focus.go(Screen::Inside("tides".into()));
        let has = |focus: &Focus, info: &WorldInfo, a: Act| menu_items(focus, &lib, &default(), &Settings::default(), info).1.iter().any(|i| i.kind == Kind::Button(a.clone()));
        assert!(has(&focus, &default(), Act::SoloGame("tides".into())), "its page in the Workshop plays it");
        let info = WorldInfo { in_world: true, ..default() };
        assert!(!has(&focus, &info, Act::SoloGame("tides".into())) && has(&focus, &info, Act::Run("tides".into())), "in a world it's brought in");
        assert!(!has(&focus, &info, Act::TakeCover("tides".into())), "no cover of what isn't running");
        // while it's played, the pause menu keeps the screen as its cover
        let c = lib.list.get_mut("tides").unwrap();
        c.dir = Some(std::path::PathBuf::from("tides"));
        lib.running = vec!["bedwars".into(), "tides".into()];
        for screen in [Screen::Pause, Screen::Inside("tides".into())] {
            focus.go(screen);
            let v = menu_items(&focus, &lib, &default(), &Settings::default(), &info).1;
            assert!(v.iter().any(|i| i.kind == Kind::Button(Act::TakeCover("tides".into()))));
        }
        lib.running.pop();
        assert_eq!(crate::photos::cover_of(&lib), None, "never of a game that isn't the player's own");
    }

    #[test]
    fn a_games_page_plays_votes_and_reports() {
        let mut focus = play();
        focus.go(Screen::GamePage("ABCD0001".into()));
        let path = thing("ABCD0001");
        let a = read(&path, serde_json::json!({ "item": items_of(1, 1)[0], "me": { "played": true, "vote": true } }));
        heard(&mut focus.discover, path, a);
        focus.fields.insert("says".into(), "maps kids".into());
        let s = Settings { age_asked: true, ..default() };
        let v = menu_items(&focus, &Library::default(), &default(), &s, &default()).1;
        let has = |a: Act| v.iter().any(|i| matches!(&i.kind, Kind::Button(x) | Kind::Chip(x) if *x == a));
        assert!(has(Act::GetGame("ABCD0001".into(), true)) && has(Act::GetGame("ABCD0001".into(), false)));
        assert!(has(Act::Favorite("ABCD0001".into(), true)));
        assert!(has(Act::Vote("ABCD0001".into(), None, vec![])), "a second press takes it back");
        assert!(has(Act::Vote("ABCD0001".into(), Some(true), vec!["maps".into(), "kids".into(), "funny".into()])));
        assert!(has(Act::Vote("ABCD0001".into(), Some(true), vec!["kids".into()])));
        assert!(has(Act::OpenReportCode("ABCD0001".into())));
        // before the age question nothing is said for this player
        let v = menu_items(&focus, &Library::default(), &default(), &Settings::default(), &default()).1;
        assert!(!v.iter().any(|i| matches!(i.kind, Kind::Chip(_))));
    }

    #[test]
    fn the_title_has_nine_lines_at_most_and_a_strip() {
        let mut focus = play();
        focus.go(Screen::Title);
        focus.discover.recent = vec![Recent { what: "world".into(), id: "w".into(), name: "The hill".into(), ..default() }];
        let v = all(&focus);
        let list: Vec<&Line> = v.iter().take_while(|i| i.kind != Kind::Head).filter(|i| i.selectable()).collect();
        assert!(list.len() <= 9);
        assert!(matches!(&list[0].kind, Kind::Go(Act::Continue, s) if s == "The hill"));
        assert_eq!(v.iter().filter(|i| matches!(i.kind, Kind::Place(..))).count(), STRIP);
        // the busiest first
        assert_eq!(v.iter().find(|i| matches!(i.kind, Kind::Place(..))).unwrap().label, "Game 8");
    }
}
