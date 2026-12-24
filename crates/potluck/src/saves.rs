//! What players keep in a game from one round, copy or version to the next
//! (`@potluck/saves` 0.2): 64 KB for each player in each game.
//!
//! On LinuxGroove's servers it's kept with the player's market account: one
//! copy of the game holds it at a time (the market's `saves.rs`), so a
//! player who moves between copies brings it with them and nothing is lost
//! or goes back in time. A world hosted anywhere else could make up what it
//! liked, so it keeps its own on the host's computer, and the player's real
//! progress never hears of it.
//!
//! Creations read and write a `Sheet` for each player here (`Saves`, in the
//! sandboxes' shared state); the `Keeper` opens sheets, keeps them as they
//! change and gives them back, through files or the market's `Desk`.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// The most a game keeps for each player, as JSON.
pub const MOST: usize = 64 * 1024;
/// Seconds between keeping a sheet that keeps changing.
const EVERY: f64 = 10.0;
/// Seconds between saying a sheet nothing changed on is still in use.
const BEAT: f64 = 25.0;
/// How long another copy gets to give a player's progress back, and how long
/// a player waits for it at all.
const PATIENCE: f64 = 10.0;
const GIVE_UP: f64 = 20.0;

/// Where a sheet is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    /// Not here yet.
    Opening,
    /// With the player's account.
    Official,
    /// On the computer that hosts this world.
    Here,
    /// Only until the round ends.
    Nowhere,
}

/// What one game keeps for one player.
#[derive(Clone, Debug)]
pub struct Sheet {
    data: BTreeMap<String, Json>,
    used: usize,
    dirty: bool,
    /// The creation heard that it's here, so it may use it.
    told: bool,
    /// Whole seconds since this was last kept, as it opened (`saves.away`):
    /// none for a player with nothing kept before.
    away: Option<u64>,
    pub at: At,
}

fn size(key: &str, value: &Json) -> usize {
    // its quotes, colon and comma too, as the market counts it
    Json::String(key.into()).to_string().len() + value.to_string().len() + 2
}

impl Sheet {
    fn new() -> Sheet {
        Sheet { data: BTreeMap::new(), used: 2, dirty: false, told: false, away: None, at: At::Opening }
    }

    fn fill(&mut self, data: Json, at: At) {
        self.data = match data {
            Json::Object(m) => m.into_iter().collect(),
            _ => BTreeMap::new(),
        };
        self.used = 2 + self.data.iter().map(|(k, v)| size(k, v)).sum::<usize>();
        self.at = at;
    }

    fn json(&self) -> Json {
        Json::Object(self.data.clone().into_iter().collect())
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        self.data.get(key)
    }

    pub fn keys(&self) -> Vec<String> {
        self.data.keys().cloned().collect()
    }

    pub fn used(&self) -> usize {
        self.used
    }

    /// Seconds since the player's progress was last kept, when it opened.
    pub fn away(&self) -> Option<u64> {
        self.away
    }

    pub fn set(&mut self, key: &str, value: Option<Json>) -> Result<(), String> {
        let old = self.data.get(key);
        if old == value.as_ref() {
            return Ok(());
        }
        let was = old.map_or(0, |v| size(key, v));
        let new = value.as_ref().map_or(0, |v| size(key, v));
        if new > was && self.used - was + new > MOST {
            return Err(format!("this player's progress is full ({} KB): forget something with saves.set(player, key, nil) first", MOST >> 10));
        }
        self.used = self.used - was + new;
        self.dirty = true;
        match value {
            Some(v) => self.data.insert(key.to_string(), v),
            None => self.data.remove(key),
        };
        Ok(())
    }
}

/// Every sheet open in this world, by creation and player.
#[derive(Default, Debug)]
pub struct Saves {
    /// The creations that asked for them (`saves.ready`).
    pub wants: BTreeSet<String>,
    pub sheets: HashMap<(String, u32), Sheet>,
}

impl Saves {
    /// The sheet a creation reads and writes, or why there isn't one.
    pub fn sheet(&mut self, creation: &str, pid: u32) -> Result<&mut Sheet, String> {
        if !self.wants.contains(creation) {
            return Err("call saves.ready first: it says when a player's progress is here".into());
        }
        match self.sheets.get_mut(&(creation.to_string(), pid)) {
            Some(s) if s.told => Ok(s),
            _ => Err("this player's progress isn't here yet: use it from saves.ready on".into()),
        }
    }

    /// A creation starts, or starts again: it hears about everyone.
    pub fn want(&mut self, creation: &str) {
        self.wants.insert(creation.to_string());
        self.sheets.iter_mut().filter(|(k, _)| k.0 == creation).for_each(|(_, s)| s.told = false);
    }

    /// Players whose progress is here, or won't be, that a creation hasn't
    /// heard about: it's told now, and may use it from here on.
    pub fn settled(&mut self, creation: &str) -> Vec<(u32, bool)> {
        let mut out = vec![];
        for ((c, p), s) in self.sheets.iter_mut() {
            if c == creation && s.at != At::Opening && !s.told {
                s.told = true;
                out.push((*p, s.at != At::Nowhere));
            }
        }
        out.sort();
        out
    }
}

impl Saves {
    /// What a creation keeps for the players here (one of them, by name, if
    /// asked), for its maker's helper. `again` empties what's kept on this
    /// computer first and tells the creation the player is new; progress kept
    /// with a player's account is never touched.
    pub fn look(&mut self, creation: &str, names: &BTreeMap<u32, String>, only: Option<&str>, again: bool) -> Result<Vec<(String, usize, Json)>, String> {
        if !self.wants.contains(creation) {
            return Err(format!("{creation} isn't running, or keeps nothing: it never called saves.ready"));
        }
        let mut out = vec![];
        for ((_, pid), s) in self.sheets.iter_mut().filter(|(k, _)| k.0 == creation) {
            let name = names.get(pid).cloned().unwrap_or_else(|| format!("player {pid}"));
            if only.is_some_and(|o| !o.eq_ignore_ascii_case(&name)) {
                continue;
            }
            if again {
                match s.at {
                    At::Here => {}
                    At::Official => return Err(format!("{name}'s progress is kept with their account, so only they can start over")),
                    At::Opening | At::Nowhere => return Err(format!("{name}'s progress isn't here to start over")),
                }
                s.dirty |= !s.data.is_empty();
                s.fill(Json::Null, At::Here);
                s.away = None;
                s.told = false;
            }
            out.push((name, s.used, s.json()));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        if out.is_empty() {
            return Err(only.map_or("nobody's progress is open".into(), |o| format!("nobody called {o} has progress open here")));
        }
        Ok(out)
    }

    /// What a creation's own tests see kept so far, by player's name.
    pub fn note(&self, came: &[(u32, String)], kept: &mut BTreeMap<String, Json>) {
        for ((_, pid), s) in &self.sheets {
            if let Some((_, name)) = came.iter().find(|p| p.0 == *pid) {
                if s.at != At::Nowhere {
                    kept.insert(name.clone(), s.json());
                }
            }
        }
    }

    /// Sheets for a creation's own tests, with no keeper, after a tick:
    /// `came` is everyone who ever did, `here` who still is, and what each
    /// has stays in `kept`. Nothing is kept for those in `unkept`.
    pub fn pretend(&mut self, came: &[(u32, String)], here: &[u32], kept: &mut BTreeMap<String, Json>, unkept: &BTreeSet<String>, away: &BTreeMap<String, u64>) {
        self.note(came, kept);
        self.sheets.retain(|(c, pid), _| self.wants.contains(c) && here.contains(pid));
        for c in &self.wants {
            for (pid, name) in came.iter().filter(|p| here.contains(&p.0)) {
                self.sheets.entry((c.clone(), *pid)).or_insert_with(|| {
                    let mut s = Sheet::new();
                    match unkept.contains(name) {
                        true => s.at = At::Nowhere,
                        false => {
                            s.fill(kept.get(name).cloned().unwrap_or_default(), At::Here);
                            s.away = away.get(name).copied();
                        }
                    }
                    s
                });
            }
        }
    }
}

/// A player as the keeper knows them.
#[derive(Clone, Debug)]
pub struct Who {
    pub pid: u32,
    pub name: String,
    pub handle: Option<String>,
    /// This game's own player.
    pub own: bool,
}

/// One thing asked of the market (`saves.rs` there says what each does).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Ask {
    #[serde(rename = "do")]
    pub act: String,
    pub game: String,
    pub handle: String,
    pub place: String,
    pub tag: u64,
    pub take: bool,
    pub rev: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Json>,
    pub version: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Answer {
    pub place: String,
    pub tag: u64,
    /// The market's "ok", "wait", "lost" or "nobody", or the desk's own
    /// "offline".
    pub state: String,
    pub rev: i64,
    /// With an "ok" to an open: seconds since the market last had this
    /// progress kept or spoken for, by its own clock. None: it's new.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub away: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Json>,
}

enum Step {
    /// Asked for since, asked again at, and since when another copy had it.
    Asking { since: f64, next: f64, waited: Option<f64> },
    /// Held, as this opening of it, last kept or spoken for at.
    Held { rev: i64, said: f64 },
    /// Given up on.
    Loose,
}

struct Book {
    game: String,
    version: i64,
    /// The market handle, or the file's name for one kept here.
    who: String,
    /// Kept in a file on this computer.
    file: bool,
    tag: u64,
    step: Step,
}

/// Where the market is reached from.
#[derive(Clone, Default)]
pub enum Way {
    /// It isn't: sheets are files here.
    #[default]
    Here,
    /// Through this server's own desk.
    Desk(Desk),
    /// Through the supervisor's.
    Supervisor(crate::portals::Link),
}

#[derive(Resource, Default)]
pub struct Keeper {
    pub way: Way,
    /// This copy's name on its server.
    pub place: String,
    /// Players who have gone, but whom creations haven't been told of yet:
    /// what they keep in `player_left` still counts.
    pub leaving: BTreeSet<u32>,
    books: HashMap<(String, u32), Book>,
    tag: u64,
    out: Vec<Ask>,
    /// What was asked for lately, to give back what comes too late.
    opened: VecDeque<Ask>,
}

/// How a game is known, whoever runs it: `base:ID`, `code:CODE`, or
/// `mine:ID` for one its maker hasn't shared.
pub fn game_key(c: &crate::creations::Creation) -> String {
    match &c.code {
        _ if c.origin == crate::creations::Origin::Base => format!("base:{}", c.id),
        Some(code) => format!("code:{code}"),
        None => format!("mine:{}", c.id),
    }
}

fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(64).collect()
}

fn folder(game: &str) -> PathBuf {
    crate::settings::data_dir().join("saves").join(plain(&game.replace(':', "-")))
}

/// The file a host keeps one player's progress in.
pub fn file(game: &str, who: &str) -> PathBuf {
    folder(game).join(format!("{who}.json"))
}

/// What a host kept for a player, and how many seconds ago by this
/// computer's clock (the file's own time), if it kept anything.
fn read(game: &str, who: &str, before: Option<&str>) -> (Json, Option<u64>) {
    let at = |g: &str| {
        let path = file(g, who);
        let data: Json = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok())?;
        let away = std::fs::metadata(&path).and_then(|m| m.modified()).ok().map(|t| std::time::SystemTime::now().duration_since(t).map_or(0, |d| d.as_secs()));
        Some((data, away))
    };
    // a game its maker has shared since goes on from what it kept before
    at(game).or_else(|| before.and_then(at)).unwrap_or_else(|| (Json::Object(Default::default()), None))
}

fn write(path: &Path, data: &Json) {
    let tmp = path.with_extension("tmp");
    let done = std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).and_then(|_| std::fs::write(&tmp, data.to_string())).and_then(|_| std::fs::rename(&tmp, path));
    if let Err(e) = done {
        warn!("Couldn't keep a player's progress in {} ({e})", path.display());
    }
}

/// The file's name for a player on this host: their market handle, else
/// their name, apart from handles.
fn local_name(w: &Who) -> String {
    match &w.handle {
        _ if w.own => "~host".into(),
        Some(h) => plain(h),
        None => format!("~~{}", plain(&w.name)),
    }
}

impl Keeper {
    /// One turn: what came back, who came and went, what changed. Returns
    /// what to tell players. `game` says a creation's key and version.
    pub fn turn(&mut self, saves: &mut Saves, who: &[Who], now: f64, answers: Vec<Answer>, game: impl Fn(&str) -> Option<(String, i64)>) -> Vec<(u32, String)> {
        let mut say = vec![];
        let market = !matches!(self.way, Way::Here);
        let mut late = vec![];
        for a in answers.into_iter().filter(|a| a.place == self.place) {
            let Some((key, b)) = self.books.iter_mut().find(|(_, b)| b.tag == a.tag) else {
                // opened for someone who's gone again
                late.push(a);
                continue;
            };
            let sheet = saves.sheets.entry(key.clone()).or_insert_with(Sheet::new);
            match (&mut b.step, a.state.as_str()) {
                (Step::Asking { .. }, "ok") => {
                    sheet.fill(a.data.unwrap_or_default(), At::Official);
                    sheet.away = a.away;
                    b.step = Step::Held { rev: a.rev, said: now };
                }
                (Step::Asking { waited, next, .. }, "wait") => {
                    waited.get_or_insert(now);
                    *next = now + 1.0;
                }
                (Step::Asking { .. }, "nobody") => {
                    b.step = Step::Loose;
                    sheet.at = At::Nowhere;
                    say.push((key.1, "Sign in to keep your progress in this game.".into()));
                }
                (Step::Asking { next, .. }, _) => *next = now + 2.0,
                // asked twice, and the second one counts now
                (Step::Held { rev, .. }, "ok") if a.data.is_some() => *rev = (*rev).max(a.rev),
                (Step::Held { rev, .. }, "lost") if a.rev == *rev => {
                    b.step = Step::Loose;
                    sheet.at = At::Nowhere;
                    say.push((key.1, "Your progress moved on elsewhere, so what you do here won't be kept.".into()));
                }
                (Step::Loose, "ok") => late.push(a),
                _ => {}
            }
        }

        for a in late.iter().filter(|a| a.state == "ok" && a.data.is_some()) {
            if let Some(o) = self.opened.iter().find(|o| o.tag == a.tag) {
                self.out.push(Ask { act: "close".into(), rev: a.rev, take: false, ..o.clone() });
            }
        }

        // who went, and what stopped
        let gone: Vec<(String, u32)> = self.books.keys().filter(|(c, p)| !saves.wants.contains(c) || !(who.iter().any(|w| w.pid == *p) || self.leaving.contains(p))).cloned().collect();
        for key in gone {
            self.close(saves, &key);
        }
        saves.sheets.retain(|k, _| self.books.contains_key(k));

        // who came
        for c in &saves.wants {
            for w in who {
                let key = (c.clone(), w.pid);
                if self.books.contains_key(&key) {
                    continue;
                }
                let Some((game, version)) = game(c) else { continue };
                let file = !market || game.starts_with("mine:");
                self.tag = (self.tag + 1).max(crate::hosting::now().max(0) as u64 * 1000);
                let mut step = Step::Asking { since: now, next: now, waited: None };
                let mut sheet = Sheet::new();
                if !file && w.handle.is_none() {
                    step = Step::Loose;
                    sheet.at = At::Nowhere;
                    say.push((w.pid, "Sign in to keep your progress in this game.".into()));
                }
                let name = if file { local_name(w) } else { w.handle.clone().unwrap_or_default() };
                saves.sheets.insert(key.clone(), sheet);
                self.books.insert(key, Book { game, version, who: name, file, tag: self.tag, step });
            }
        }

        // someone here twice (their old connection hasn't gone yet) waits
        // for their first self to leave
        let first: HashMap<(String, String), u64> = self.books.values().filter(|b| !matches!(b.step, Step::Loose)).fold(HashMap::new(), |mut m, b| {
            m.entry((b.game.clone(), b.who.clone())).and_modify(|t: &mut u64| *t = (*t).min(b.tag)).or_insert(b.tag);
            m
        });
        for (key, b) in self.books.iter_mut() {
            let Some(sheet) = saves.sheets.get_mut(key) else { continue };
            match &mut b.step {
                Step::Asking { since, next, waited } => {
                    if now - *since > GIVE_UP {
                        b.step = Step::Loose;
                        sheet.at = At::Nowhere;
                        say.push((key.1, "Your progress couldn't be reached, so this round won't count.".into()));
                        continue;
                    }
                    if now < *next || first.get(&(b.game.clone(), b.who.clone())).is_some_and(|t| *t < b.tag) {
                        continue;
                    }
                    if b.file {
                        let before = b.game.starts_with("code:").then(|| format!("mine:{}", key.0));
                        let (data, away) = read(&b.game, &b.who, before.as_deref());
                        sheet.fill(data, At::Here);
                        sheet.away = away;
                        b.step = Step::Held { rev: 0, said: now };
                        continue;
                    }
                    let take = waited.is_some_and(|w| now - w >= PATIENCE);
                    *next = now + 5.0;
                    let open = Ask { act: "open".into(), game: b.game.clone(), handle: b.who.clone(), place: self.place.clone(), tag: b.tag, take, version: b.version, ..default() };
                    self.opened.push_back(open.clone());
                    if self.opened.len() > 512 {
                        self.opened.pop_front();
                    }
                    self.out.push(open);
                }
                Step::Held { rev, said } => {
                    if sheet.dirty && now - *said >= EVERY {
                        *said = now;
                        sheet.dirty = false;
                        let data = sheet.json();
                        if b.file {
                            write(&file(&b.game, &b.who), &data);
                        } else {
                            self.out.push(Ask { act: "keep".into(), game: b.game.clone(), handle: b.who.clone(), place: self.place.clone(), tag: b.tag, rev: *rev, data: Some(data), version: b.version, ..default() });
                        }
                    } else if !b.file && now - *said >= BEAT {
                        *said = now;
                        self.out.push(Ask { act: "keep".into(), game: b.game.clone(), handle: b.who.clone(), place: self.place.clone(), tag: b.tag, rev: *rev, version: b.version, ..default() });
                    }
                }
                Step::Loose => {}
            }
        }
        say
    }

    /// Keeps a sheet a last time and gives it back.
    fn close(&mut self, saves: &mut Saves, key: &(String, u32)) {
        let sheet = saves.sheets.remove(key);
        let Some(b) = self.books.remove(key) else { return };
        let data = sheet.filter(|s| s.dirty).map(|s| s.json());
        let Step::Held { rev, .. } = b.step else { return };
        if b.file {
            if let Some(d) = data {
                write(&file(&b.game, &b.who), &d);
            }
        } else {
            self.out.push(Ask { act: "close".into(), game: b.game, handle: b.who, place: self.place.clone(), tag: b.tag, rev, data, version: b.version, ..default() });
        }
    }

    /// The world is stopping: every sheet is given back.
    pub fn close_all(&mut self, saves: &mut Saves) {
        for key in self.books.keys().cloned().collect::<Vec<_>>() {
            self.close(saves, &key);
        }
        self.ship();
        if let Way::Desk(d) = &self.way {
            d.drain(Duration::from_secs(10));
        }
    }

    fn answers(&self) -> Vec<Answer> {
        match &self.way {
            Way::Here => vec![],
            Way::Desk(d) => d.answers(),
            Way::Supervisor(l) => std::mem::take(&mut l.state.lock().unwrap().saves),
        }
    }

    fn ship(&mut self) {
        let out = std::mem::take(&mut self.out);
        if out.is_empty() {
            return;
        }
        match &self.way {
            Way::Here => {}
            Way::Desk(d) => d.send(out),
            Way::Supervisor(l) => l.state.lock().unwrap().outbox.push(crate::portals::Up::Saves(out)),
        }
    }
}

/// Keeps players' progress as the world runs. A guest's game keeps nothing:
/// its host does.
pub fn keep(time: Res<Time>, mut keeper: ResMut<Keeper>, scripts: Res<crate::script::Scripts>, lib: Res<crate::creations::Library>, net: Res<crate::net::Net>, me: Option<Res<crate::player::Me>>, mut toasts: ResMut<crate::ui::Toasts>) {
    let guest = matches!(net.role, crate::net::Role::Client(_));
    let mut sh = scripts.shared.lock().unwrap();
    if keeper.books.is_empty() && (guest || sh.saves.wants.is_empty()) {
        return;
    }
    let who: Vec<Who> = if guest {
        vec![]
    } else {
        scripts.players.iter().map(|p| Who { pid: p.id, name: p.name.clone(), handle: net.handle_of(p.id), own: me.is_some() && p.id == net.my_id }).collect()
    };
    let leaving = if guest { default() } else { keeper.books.keys().map(|k| k.1).filter(|&p| scripts.leaving(p)).collect() };
    keeper.leaving = leaving;
    let answers = keeper.answers();
    let say = keeper.turn(&mut sh.saves, &who, time.elapsed_secs_f64(), answers, |id| lib.list.get(id).map(|c| (game_key(c), c.manifest.version as i64)));
    drop(sh);
    keeper.ship();
    for (pid, text) in say {
        if me.is_some() && pid == net.my_id {
            toasts.push(text);
        } else {
            net.tell(pid, &text);
        }
    }
}

/// The game is quitting.
fn at_the_end(mut quits: MessageReader<AppExit>, mut keeper: ResMut<Keeper>, scripts: Res<crate::script::Scripts>) {
    if quits.read().next().is_some() {
        keeper.close_all(&mut scripts.shared.lock().unwrap().saves);
    }
}

pub fn add(app: &mut App) {
    app.init_resource::<Keeper>().add_systems(Update, keep.after(crate::game::host_step).in_set(crate::Sim)).add_systems(Last, at_the_end);
}

/// Where a server's asks wait for the market: sent in order, a few at a
/// time, and again until it answers. What still waits when the server stops
/// is written down and sent at its next start.
#[derive(Clone)]
pub struct Desk {
    at: Arc<(Mutex<Waiting>, Condvar)>,
}

#[derive(Default)]
struct Waiting {
    queue: VecDeque<Ask>,
    /// Being sent now.
    sending: Vec<Ask>,
    answers: Vec<Answer>,
    file: PathBuf,
}

impl Waiting {
    fn add(&mut self, a: Ask) {
        let mut a = a;
        if a.act != "open" {
            // the last word on a sheet is enough
            if let Some(i) = self.queue.iter().position(|q| q.act != "open" && q.tag == a.tag && q.place == a.place && q.rev == a.rev) {
                let old = self.queue.remove(i).unwrap_or_default();
                a.data = a.data.or(old.data);
                if old.act == "close" {
                    a.act = old.act;
                }
            }
        }
        self.queue.push_back(a);
    }

    /// The next few, in order, at most a megabyte or so.
    fn take(&mut self) -> Vec<Ask> {
        let mut out = vec![];
        let mut bytes = 0;
        while let Some(a) = self.queue.front() {
            bytes += 200 + a.data.as_ref().map_or(0, |d| d.to_string().len());
            if !out.is_empty() && (bytes > 1_000_000 || out.len() >= 100) {
                break;
            }
            out.extend(self.queue.pop_front());
        }
        out
    }

    fn note(&self) {
        let left: Vec<&Ask> = self.sending.iter().chain(&self.queue).filter(|a| a.act != "open").collect();
        if left.is_empty() {
            let _ = std::fs::remove_file(&self.file);
        } else {
            write(&self.file, &serde_json::to_value(left).unwrap_or_default());
        }
    }
}

/// Why the market didn't take what it was sent.
#[derive(Debug)]
pub enum Refused {
    /// It may yet.
    Later(String),
    /// It won't.
    No(String),
}

impl Desk {
    /// `post` sends asks and brings their answers. `file` keeps what waits.
    pub fn new(file: PathBuf, post: impl Fn(&[Ask]) -> Result<Vec<Answer>, Refused> + Send + 'static) -> Desk {
        let queue = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Vec<Ask>>(&t).ok()).unwrap_or_default().into();
        let desk = Desk { at: Arc::new((Mutex::new(Waiting { queue, file, ..default() }), Condvar::new())) };
        let at = Arc::downgrade(&desk.at);
        std::thread::spawn(move || {
            let mut pause = 1;
            loop {
                let Some(at) = at.upgrade() else { return };
                let list = {
                    let mut w = at.0.lock().unwrap();
                    if w.queue.is_empty() {
                        // looks up now and then, to end once nobody's left to send for
                        w = at.1.wait_timeout(w, Duration::from_secs(1)).unwrap().0;
                    }
                    let list = w.take();
                    w.sending = list.clone();
                    list
                };
                if list.is_empty() {
                    continue;
                }
                let said = match post(&list) {
                    // one it won't have doesn't hold up the others
                    Err(Refused::No(_)) if list.len() > 1 => {
                        let mut all = vec![];
                        let mut later = None;
                        for (i, a) in list.iter().enumerate() {
                            match post(std::slice::from_ref(a)) {
                                Ok(mut l) => all.append(&mut l),
                                Err(Refused::No(e)) => all.push(refused(a, &e)),
                                Err(Refused::Later(e)) => {
                                    later = Some((i, e));
                                    break;
                                }
                            }
                        }
                        let mut w = at.0.lock().unwrap();
                        w.answers.append(&mut all);
                        match later {
                            Some((i, e)) => {
                                w.sending.drain(..i);
                                Err(e)
                            }
                            None => Ok(vec![]),
                        }
                    }
                    Err(Refused::No(e)) => Ok(vec![refused(&list[0], &e)]),
                    Err(Refused::Later(e)) => Err(e),
                    Ok(l) => Ok(l),
                };
                let mut w = at.0.lock().unwrap();
                let sending = std::mem::take(&mut w.sending);
                match said {
                    Ok(mut l) => {
                        w.answers.append(&mut l);
                        if pause > 1 || w.file.exists() {
                            w.note();
                        }
                        pause = 1;
                        at.1.notify_all();
                    }
                    Err(e) => {
                        for a in sending.into_iter().rev() {
                            if a.act == "open" {
                                w.answers.push(Answer { place: a.place, tag: a.tag, state: "offline".into(), ..default() });
                            } else if let Some(n) = w.queue.iter_mut().find(|q| q.act != "open" && q.tag == a.tag && q.place == a.place && q.rev == a.rev) {
                                // something newer was said while this was on its way
                                n.data = n.data.take().or(a.data);
                            } else {
                                w.queue.push_front(a);
                            }
                        }
                        w.note();
                        if pause == 1 {
                            eprintln!("potluck-server: players' progress waits for the market ({e})");
                        }
                        drop(w);
                        std::thread::sleep(Duration::from_secs(pause));
                        pause = (pause * 2).min(16);
                    }
                }
            }
        });
        desk
    }

    /// One that sends to the market with a server's token.
    pub fn market(link: crate::share::MarketLink, file: PathBuf) -> Desk {
        Desk::new(file, move |asks| link.saves(asks))
    }

    pub fn send(&self, asks: Vec<Ask>) {
        let mut w = self.at.0.lock().unwrap();
        asks.into_iter().for_each(|a| w.add(a));
        self.at.1.notify_all();
    }

    pub fn answers(&self) -> Vec<Answer> {
        std::mem::take(&mut self.at.0.lock().unwrap().answers)
    }

    /// Waits for everything to be sent, and writes down what couldn't be.
    pub fn drain(&self, most: Duration) {
        let until = Instant::now() + most;
        let mut w = self.at.0.lock().unwrap();
        while !(w.queue.is_empty() && w.sending.is_empty()) && Instant::now() < until {
            w = self.at.1.wait_timeout(w, Duration::from_millis(100)).unwrap().0;
        }
        w.note();
    }
}

fn refused(a: &Ask, why: &str) -> Answer {
    eprintln!("potluck-server: the market didn't take a player's progress ({why})");
    Answer { place: a.place.clone(), tag: a.tag, state: if a.act == "open" { "offline" } else { "lost" }.into(), rev: a.rev, ..default() }
}

#[cfg(test)]
mod tests;
