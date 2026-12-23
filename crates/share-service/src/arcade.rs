//! The Arcade: games players made, played on LinuxGroove's own servers
//! (docs/market-discovery.md, section 7). A maker offers a game; it's in
//! once the market has checked it for all ages, enough different people have
//! played it in a week, and a trial on a node of the fleet has gone well: its
//! own tests pass and a room of bots stays inside the budgets. Its pool of
//! copies costs nothing while nobody plays: every copy sleeps, `play` wakes
//! one for whoever comes first, and when as many rounds run as staff allow,
//! people wait their turn. Official games aren't part of any of this, so
//! they never wait.
//!
//! Only nodes whose server.toml says `[fleet] arcade = true` are given
//! players' games, so they never run beside the market or the Lobby.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::codes;
use crate::db::{self, now, Account};
use crate::fleet::{Fleet, DOWN_AFTER};
use crate::market::{fail, App, R};
use crate::sql::params;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS arcade (
    code TEXT PRIMARY KEY,
    agreed BIGINT NOT NULL,
    terms INT NOT NULL,
    state TEXT NOT NULL DEFAULT 'asked',
    version BIGINT NOT NULL DEFAULT 0,
    trying BIGINT NOT NULL DEFAULT 0,
    action BIGINT NOT NULL DEFAULT 0,
    started BIGINT NOT NULL DEFAULT 0,
    tried BIGINT NOT NULL DEFAULT 0,
    result JSONB NOT NULL DEFAULT '{}',
    run INT NOT NULL DEFAULT 0,
    pool TEXT NOT NULL DEFAULT '',
    node TEXT NOT NULL DEFAULT '',
    deployed BIGINT NOT NULL DEFAULT 0,
    waived BOOL NOT NULL DEFAULT false,
    note TEXT NOT NULL DEFAULT '',
    since BIGINT NOT NULL DEFAULT 0
);
"#;

/// The terms a maker agrees to; a new number asks again.
pub const TERMS: i32 = 1;
pub const TERMS_SAY: &[&str] = &[
    "LinuxGroove runs copies of your game on its servers, for anyone to play. It's free for you and for players.",
    "Your game stays yours, under the license you gave it. You can take it out whenever you like.",
    "Only versions checked for all ages go in. Each new one gets a trial first: its own tests, then a room of bots.",
    "It can't ask players for money, for anything about themselves, or to go somewhere else.",
    "We may close it if players report it, if it's too heavy for our servers, or if the Arcade needs the room.",
];
/// How long a trial may take before it's asked for again.
const TRIAL_MOST: i64 = 900;
/// Before the node has made a new pool, and before one that's gone is made anew.
const SETTLE: i64 = 120;
/// How long a seat is kept for someone told to go there: a party gets longer,
/// as its members have ten seconds to say no.
const HELD: i64 = 20;
const HELD_PARTY: i64 = 60;
/// Someone who hasn't asked again for this long has given up waiting.
const GONE: i64 = 10;
/// A copy that isn't up this long after it was woken isn't coming.
const WAKE_MOST: i64 = 60;
/// This many reports in a day close a game until somebody has looked.
const REPORTS: i64 = 3;
/// What a trial's average and longest tick may take, in ms, of the 100 ms
/// between a creation's ticks, and its memory in MB.
pub const TICK_MOST: f64 = 8.0;
pub const PEAK_MOST: f64 = 60.0;
pub const MEMORY_MOST: f64 = 24.0;

/// What staff set: how much of the servers the Arcade may use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub on: bool,
    /// Copies awake at once, over every game.
    pub rounds: i64,
    /// Copies one game may have.
    pub each: i64,
    /// Games in the Arcade.
    pub games: i64,
    /// Different players in the last week before a game gets in.
    pub players: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { on: true, rounds: 8, each: 2, games: 20, players: 20 }
    }
}

impl Limits {
    pub fn check(&self) -> R<()> {
        for (n, lo, hi, what) in [(self.rounds, 0, 200, "rounds at once"), (self.each, 1, 8, "copies of a game"), (self.games, 0, 200, "games"), (self.players, 0, 10_000, "players in a week")] {
            if !(lo..=hi).contains(&n) {
                return fail(400, format!("{what}: {lo} to {hi}"));
            }
        }
        Ok(())
    }
}

/// A game in the Arcade, or on its way there.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Entry {
    pub code: String,
    /// "asked", "open", "paused" (staff or the budgets) or "out" (its maker).
    pub state: String,
    pub version: i64,
    pub trying: i64,
    pub action: i64,
    pub started: i64,
    pub tried: i64,
    pub result: Value,
    pub run: i32,
    pub pool: String,
    pub node: String,
    pub deployed: i64,
    pub waived: bool,
    pub note: String,
    pub since: i64,
}

const ENTRY: &str = "SELECT code, state, version, trying, action, started, tried, result, run, pool, node, deployed, waived, note, since FROM arcade";

fn entry_of(r: &tokio_postgres::Row) -> Entry {
    Entry {
        code: r.get(0),
        state: r.get(1),
        version: r.get(2),
        trying: r.get(3),
        action: r.get(4),
        started: r.get(5),
        tried: r.get(6),
        result: r.get(7),
        run: r.get(8),
        pool: r.get(9),
        node: r.get(10),
        deployed: r.get(11),
        waived: r.get(12),
        note: r.get(13),
        since: r.get(14),
    }
}

/// What the market knows of a game that offers itself.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub name: String,
    pub about: String,
    pub maker: String,
    /// The newest version checked for all ages, 0 for none.
    pub checked: i64,
    pub players: (i64, i64),
    /// Different people who played it in the last seven days.
    pub week: i64,
    pub reports: i64,
    /// Why it can't be in the Arcade at all, "" when it can.
    pub no: String,
}

/// A copy of a game, as its node last said.
#[derive(Clone, Debug, Default)]
struct Copy {
    id: String,
    name: String,
    pool: String,
    state: String,
    address: String,
    players: i64,
    max: i64,
    round: String,
    seats: i64,
    over: String,
    draining: bool,
    /// Its node answers.
    up: bool,
}

impl Copy {
    fn awake(&self) -> bool {
        self.up && matches!(self.state.as_str(), "open" | "full" | "waking" | "maintenance")
    }
    /// Seats free for people joining the next round.
    fn room(&self) -> i64 {
        let filling = matches!(self.round.as_str(), "" | "waiting" | "starting");
        if self.state != "open" || !self.up || self.draining || !filling {
            return 0;
        }
        let most = if self.seats > 0 && !self.round.is_empty() { self.seats.min(self.max) } else { self.max };
        (most - self.players).max(0)
    }
}

/// Who waits, who has a seat kept, and which copies were just woken. Only in
/// memory: after a restart everyone waiting asks again within a second or two.
#[derive(Default)]
pub struct Line(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    line: Vec<Wait>,
    held: Vec<Held>,
    woken: HashMap<String, i64>,
}

struct Wait {
    who: String,
    code: String,
    seats: i64,
    seen: i64,
}

struct Held {
    who: String,
    copy: String,
    seats: i64,
    until: i64,
}

/// What a player is told when they press Play.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Go {
    /// A seat is kept: go there.
    Ready { address: String, world: String },
    /// A copy is being woken for them.
    Starting,
    /// Every round that may run is running.
    Waiting { place: usize },
    /// It didn't start.
    Failed,
}

impl Waiting {
    /// Finds seats in one step, so two parties are never promised the same
    /// ones: a copy that's filling, one that's waking, or one asleep to wake
    /// (the second answer) when fewer than `rounds` run.
    fn seat(&mut self, who: &str, code: &str, seats: i64, pool: &str, copies: &[Copy], rounds: i64, t: i64) -> (Go, Option<String>) {
        self.held.retain(|h| h.until > t && h.who != who);
        self.line.retain(|w| t - w.seen < GONE);
        self.woken.retain(|id, at| t - *at < WAKE_MOST * 2 && !copies.iter().any(|c| c.id == *id && c.state == "open"));
        let kept = |w: &Waiting, id: &str| w.held.iter().filter(|h| h.copy == id).map(|h| h.seats).sum::<i64>();
        let mine: Vec<&Copy> = copies.iter().filter(|c| c.pool == pool).collect();
        // the fullest copy that still fits them all
        if let Some(c) = mine.iter().filter(|c| c.room() - kept(self, &c.id) >= seats).max_by_key(|c| (c.players + kept(self, &c.id), std::cmp::Reverse(c.id.clone()))) {
            self.line.retain(|w| w.who != who);
            self.held.push(Held { who: who.into(), copy: c.id.clone(), seats, until: t + if seats > 1 { HELD_PARTY } else { HELD } });
            return (Go::Ready { address: c.address.clone(), world: c.id.clone() }, None);
        }
        match self.line.iter_mut().find(|w| w.who == who) {
            Some(w) if w.code == code => (w.seen, w.seats) = (t, seats),
            other => {
                if let Some(w) = other {
                    w.code.clear();
                }
                self.line.retain(|w| !w.code.is_empty());
                self.line.push(Wait { who: who.into(), code: code.into(), seats, seen: t });
            }
        }
        let place = self.line.iter().position(|w| w.who == who).unwrap_or(0) + 1;
        let waking: Vec<&&Copy> = mine.iter().filter(|c| c.up && (c.state == "waking" || self.woken.contains_key(&c.id))).collect();
        if !waking.is_empty() {
            let late = waking.iter().all(|c| self.woken.get(&c.id).is_some_and(|at| t - at > WAKE_MOST));
            if late {
                self.line.retain(|w| w.who != who);
                return (Go::Failed, None);
            }
            // room for those ahead of them in it, and them
            let ahead: i64 = self.line.iter().take_while(|w| w.who != who).filter(|w| w.code == code).map(|w| w.seats).sum();
            if ahead + seats <= waking.iter().map(|c| c.max.max(1)).sum() {
                return (Go::Starting, None);
            }
        }
        let running = copies.iter().filter(|c| c.awake() || self.woken.contains_key(&c.id)).count() as i64;
        // whoever has waited longest gets the next copy that may start
        if running + place as i64 <= rounds {
            if let Some(c) = mine.iter().find(|c| c.up && c.state == "asleep" && !c.draining && !self.woken.contains_key(&c.id) && c.max >= seats) {
                self.woken.insert(c.id.clone(), t);
                return (Go::Starting, Some(c.id.clone()));
            }
        }
        (Go::Waiting { place }, None)
    }
}

/// Whether a trial went well enough, in words when it didn't.
pub fn judged(v: &Value) -> Result<(), String> {
    if let Some(p) = v["problem"].as_str().filter(|p| !p.is_empty()) {
        return Err(p.chars().take(300).collect());
    }
    let n = |k: &str| v[k].as_f64().unwrap_or(f64::MAX);
    if n("tick_ms") > TICK_MOST {
        return Err(format!("With {} players it takes {:.1} ms of every tick, and the Arcade allows {TICK_MOST:.0}.", v["bots"], n("tick_ms")));
    }
    if n("peak_ms") > PEAK_MOST {
        return Err(format!("Its longest tick took {:.0} ms, and the Arcade allows {PEAK_MOST:.0}.", n("peak_ms")));
    }
    if n("memory_mb") > MEMORY_MOST {
        return Err(format!("It uses {:.0} MB, and the Arcade allows {MEMORY_MOST:.0}.", n("memory_mb")));
    }
    Ok(())
}

/// The `[[world]]` table a game's pool is made from.
pub fn table(pool: &str, code: &str, version: i64, f: &Facts, each: i64) -> toml::Table {
    let mut t = toml::Table::new();
    let text = |s: &str| toml::Value::String(s.to_string());
    let most = if f.players.1 > 0 { f.players.1.clamp(2, 40) } else { 16 };
    for (k, v) in [
        ("id", text(pool)),
        ("name", text(&f.name)),
        ("about", text(&f.about.chars().take(200).collect::<String>())),
        ("game", text(&format!("{code}@{version}"))),
        ("group", text(pool)),
        ("copies", each.into()),
        ("warm", 0i64.into()),
        ("arcade", true.into()),
        ("portal", false.into()),
        ("sleep_after", text("2m")),
        ("memory", text("768M")),
        ("tick_budget_ms", 15i64.into()),
        // a few more than a round takes, for friends to watch
        ("max_players", (most + 4).into()),
        ("all_ages", true.into()),
    ] {
        t.insert(k.into(), v);
    }
    t
}

fn pool_id(code: &str, run: i32) -> String {
    format!("a-{}-{run}", code.to_lowercase())
}

impl App {
    /// What the market knows about a game, or None when there's no such code.
    pub fn arcade_facts(&self, code: &str) -> R<Option<(Facts, String)>> {
        let db = self.db();
        let Some(c) = db::creation_by_code(&db, code)? else { return Ok(None) };
        let owner = db::account(&db, &c.owner)?;
        let t = now();
        let day = t / 86400;
        let week: i64 = db.query_row("SELECT COUNT(DISTINCT who) FROM plays WHERE creation = ?1 AND day > ?2 AND who <> ?3", params![c.id, day - 7, c.owner], |r| r.get(0))?;
        let reports: i64 = db.query_row("SELECT COUNT(*) FROM reports WHERE creation = ?1 AND open = 1 AND created > ?2", params![c.id, t - 86400], |r| r.get(0))?;
        let no = if owner.as_ref().is_none_or(|o| o.banned) || c.listing != "listed" {
            "It has to be on the market for everyone."
        } else if !c.minigame {
            "The Arcade is for games with rounds."
        } else {
            ""
        };
        let who = c.owner.clone();
        let c = c.checked();
        Ok(Some((Facts { name: c.name.clone(), about: c.about.clone(), maker: c.maker.clone(), checked: c.approved, players: c.players, week, reports, no: no.into() }, who)))
    }

    /// A maker offers their game (having agreed to the terms), or takes it out.
    pub async fn arcade_offer(&self, me: &Account, code: &str, yes: bool, terms: i32) -> R<Value> {
        let code = codes::clean(code);
        let Some((facts, owner)) = self.arcade_facts(&code)? else { return fail(404, "nothing has that code") };
        if owner != me.user_id {
            return fail(403, "only its maker can do that");
        }
        let f = crate::fleet::fleet(self)?;
        if yes {
            if me.young {
                return fail(403, "The Arcade is for makers of 13 and up.");
            }
            if !facts.no.is_empty() {
                return fail(409, facts.no);
            }
            if terms != TERMS {
                return fail(409, "The Arcade's terms have changed. Read them again first.");
            }
            f.arcade_offered(&code).await?;
        } else if f.arcade_entry(&code).await?.is_some_and(|e| e.state != "paused") {
            // a paused one is out already, and its day's wait stands
            f.arcade_out(&code, "out", "").await?;
        }
        self.arcade_of(&code).await
    }

    /// Where a game stands, for its maker.
    pub async fn arcade_of(&self, code: &str) -> R<Value> {
        let f = crate::fleet::fleet(self)?;
        let (lim, e) = (f.arcade_limits().await?, f.arcade_entry(code).await?);
        let Some((facts, _)) = self.arcade_facts(code)? else { return fail(404, "nothing has that code") };
        let (state, words) = stands(e.as_ref(), &facts, &lim);
        Ok(json!({ "state": state, "words": words, "terms": TERMS, "say": TERMS_SAY, "players": facts.week, "need": lim.players }))
    }

    /// Someone (with their party) presses Play, or asks again while waiting.
    pub async fn arcade_play(&self, me: &Account, code: &str, seats: i64) -> R<Go> {
        let code = codes::clean(code);
        let seats = seats.clamp(1, crate::live::MOST as i64);
        let f = crate::fleet::fleet(self)?;
        let lim = f.arcade_limits().await?;
        let e = f.arcade_entry(&code).await?.filter(|e| lim.on && e.state == "open" && !e.pool.is_empty());
        let Some(e) = e else { return fail(409, "That game isn't open on our servers just now.") };
        let copies = f.arcade_copies().await?;
        if copies.iter().filter(|c| c.pool == e.pool).all(|c| c.max < seats) && copies.iter().any(|c| c.pool == e.pool) {
            return fail(409, format!("That game doesn't have {seats} seats, so your party can't stay together there."));
        }
        let (go, wake) = self.arcade.0.lock().unwrap().seat(&me.user_id, &code, seats, &e.pool, &copies, lim.rounds, now());
        if let Some(id) = wake {
            f.queue("wake", &id, "", 0, "", "arcade").await?;
        }
        Ok(go)
    }

    /// They'd rather not wait.
    pub fn arcade_leave(&self, me: &Account) {
        let mut w = self.arcade.0.lock().unwrap();
        w.line.retain(|x| x.who != me.user_id);
        w.held.retain(|x| x.who != me.user_id);
    }

    /// How many are waiting, by game.
    pub fn arcade_waiting(&self) -> BTreeMap<String, usize> {
        let w = self.arcade.0.lock().unwrap();
        let t = now();
        let mut m = BTreeMap::new();
        for x in w.line.iter().filter(|x| t - x.seen < GONE) {
            *m.entry(x.code.clone()).or_insert(0) += 1;
        }
        m
    }

    /// One pass over every game: trials that are done, new versions, ones
    /// that broke a budget, and pools nobody needs any more.
    pub async fn arcade_tend(&self, f: &Fleet, t: i64) -> R<()> {
        let lim = f.arcade_limits().await?;
        let nodes = f.arcade_nodes(t).await?;
        let copies = f.arcade_copies().await?;
        let mut games = 0;
        let mut kept: HashSet<String> = HashSet::new();
        for e in f.arcade_entries().await? {
            if !matches!(e.state.as_str(), "asked" | "open") {
                continue;
            }
            let Some((facts, _)) = self.arcade_facts(&e.code)? else {
                f.arcade_out(&e.code, "out", "").await?;
                continue;
            };
            if !facts.no.is_empty() || facts.checked == 0 && e.state == "open" {
                f.arcade_out(&e.code, "paused", if facts.no.is_empty() { "It isn't checked for all ages any more." } else { &facts.no }).await?;
                continue;
            }
            if facts.reports >= REPORTS {
                f.arcade_out(&e.code, "paused", "Players reported it. Somebody will look at it first.").await?;
                continue;
            }
            if e.state == "open" {
                games += 1;
                let mine: Vec<&Copy> = copies.iter().filter(|c| c.pool == e.pool).collect();
                if let Some(c) = mine.iter().find(|c| !c.over.is_empty() || (c.up && c.state == "down")) {
                    let why = if c.over.is_empty() { "It kept falling over on our servers.".to_string() } else { c.over.clone() };
                    f.arcade_out(&e.code, "paused", &why).await?;
                    continue;
                }
                kept.insert(e.pool.clone());
                // its node is gone, or never made it: somewhere else, then
                let gone = mine.iter().all(|c| !c.up);
                if gone && t - e.deployed > SETTLE && lim.on {
                    if let Some(p) = f.arcade_deploy(&e, e.version, &facts, &lim, &nodes, t).await? {
                        kept.insert(p);
                    }
                    continue;
                }
            }
            if e.trying > 0 {
                match f.action_answer(e.action).await? {
                    Some((ok, said)) => {
                        let v: Value = if ok { serde_json::from_str(&said).unwrap_or(json!({ "problem": "The trial's answer couldn't be read." })) } else { json!({ "problem": said }) };
                        let verdict = judged(&v);
                        let note = verdict.clone().err().unwrap_or_default();
                        f.arcade_tried(&e.code, e.trying, &v, &note).await?;
                        if verdict.is_ok() && (e.state == "open" || games < lim.games) {
                            if let Some(p) = f.arcade_deploy(&e, e.trying, &facts, &lim, &nodes, t).await? {
                                // the old copies finish their rounds
                                kept.remove(&e.pool);
                                kept.insert(p);
                                games += (e.state != "open") as i64;
                            }
                        }
                    }
                    None if t - e.started > TRIAL_MOST => f.arcade_tried(&e.code, 0, &json!({}), "").await?,
                    None => {}
                }
                continue;
            }
            let enough = e.state == "open" || e.waived || facts.week >= lim.players;
            let new = facts.checked > e.version && facts.checked > e.tried;
            if lim.on && enough && new && (e.state == "open" || games < lim.games) {
                if let Some(n) = nodes.first() {
                    f.arcade_try(&e.code, facts.checked, &facts, &n.name, t).await?;
                }
            } else if e.state == "asked" && e.tried == facts.checked && e.tried > 0 && e.note.is_empty() && games < lim.games && lim.on {
                // it passed while there was no place for it
                if let Some(p) = f.arcade_deploy(&e, e.tried, &facts, &lim, &nodes, t).await? {
                    kept.insert(p);
                    games += 1;
                }
            }
        }
        // read again: some closed, and one may have a new pool
        for e in f.arcade_entries().await?.into_iter().filter(|e| e.state == "open" && lim.on) {
            kept.insert(e.pool);
        }
        f.arcade_sweep(&copies, if lim.on { kept } else { HashSet::new() }, t).await
    }
}

/// Where a game stands, in a word and in words.
pub fn stands(e: Option<&Entry>, f: &Facts, lim: &Limits) -> (&'static str, String) {
    let Some(e) = e.filter(|e| e.state != "out") else {
        return if f.no.is_empty() { ("offer", String::new()) } else { ("no", f.no.clone()) };
    };
    match e.state.as_str() {
        "open" if !lim.on => ("open", "The Arcade is closed just now. It comes back when the Arcade does.".into()),
        "open" if e.trying > 0 => ("open", format!("It's in the Arcade. Version {} is being tried.", e.trying)),
        "open" if !e.note.is_empty() => ("open", format!("It's in the Arcade with version {}. Version {} didn't pass its trial: {}", e.version, e.tried, e.note)),
        "open" => ("open", "It's in the Arcade: anyone can play it on our servers.".into()),
        "paused" => ("paused", if e.note.is_empty() { "It's out of the Arcade just now.".into() } else { e.note.clone() }),
        _ if e.trying > 0 => ("trying", "It's having its trial: its own tests, then a room of bots.".into()),
        _ if f.checked == 0 => ("asked", "Next, somebody checks it for all ages.".into()),
        _ if !e.note.is_empty() && e.tried >= f.checked => ("failed", e.note.clone()),
        _ if !e.waived && f.week < lim.players => ("asked", format!("It gets its trial once {} people have played it in a week. So far it's {}.", lim.players, f.week)),
        _ if e.tried > 0 && e.tried >= f.checked => ("asked", "It passed its trial, and gets in when there's a place.".into()),
        _ => ("asked", "Its trial starts soon.".into()),
    }
}

/// A node that takes players' games, the one with most room first.
#[derive(Clone, Debug, Serialize)]
pub struct Host {
    pub name: String,
    pub up: bool,
    pub cpus: i64,
    pub load: f64,
    pub free_mb: i64,
    pub memory_mb: i64,
    pub worlds: i64,
}

impl Host {
    /// Whether it has room for more: a third of its processors and a fifth
    /// of its memory stay spare.
    fn roomy(&self) -> bool {
        self.up && self.load < self.cpus.max(1) as f64 * 0.7 && self.free_mb > self.memory_mb / 5
    }
}

impl Fleet {
    pub async fn arcade_limits(&self) -> R<Limits> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT value FROM fleet_settings WHERE key = 'arcade'", &[]).await?.and_then(|r| serde_json::from_str(&r.get::<_, String>(0)).ok()).unwrap_or_default())
    }

    pub async fn set_arcade_limits(&self, l: &Limits) -> R<()> {
        l.check()?;
        let c = self.pool.get().await?;
        c.execute("INSERT INTO fleet_settings (key, value) VALUES ('arcade', $1) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value", &[&serde_json::to_string(l).unwrap_or_default()]).await?;
        Ok(())
    }

    pub async fn arcade_entries(&self) -> R<Vec<Entry>> {
        let c = self.pool.get().await?;
        Ok(c.query(&format!("{ENTRY} ORDER BY (state = 'open') DESC, agreed"), &[]).await?.iter().map(entry_of).collect())
    }

    pub async fn arcade_entry(&self, code: &str) -> R<Option<Entry>> {
        let c = self.pool.get().await?;
        Ok(c.query_opt(&format!("{ENTRY} WHERE code = $1"), &[&code]).await?.as_ref().map(entry_of))
    }

    /// A game asks to be in, or asks again after it was closed or failed.
    pub async fn arcade_offered(&self, code: &str) -> R<()> {
        let t = now();
        let c = self.pool.get().await?;
        if c.query_opt("SELECT 1 FROM arcade WHERE code = $1 AND state = 'paused' AND since > $2", &[&code, &(t - 86400)]).await?.is_some() {
            return fail(409, "It was closed less than a day ago. Fix what was wrong, and offer it again tomorrow.");
        }
        if c.query_opt("SELECT 1 FROM arcade WHERE code = $1 AND state <> 'open' AND started > $2", &[&code, &(t - 3600)]).await?.is_some() {
            return fail(409, "Its last trial was less than an hour ago. Try again in a while.");
        }
        c.execute(
            "INSERT INTO arcade (code, agreed, terms, since) VALUES ($1, $2, $3, $2)
             ON CONFLICT (code) DO UPDATE SET agreed = EXCLUDED.agreed, terms = EXCLUDED.terms, since = EXCLUDED.since, state = 'asked', version = 0, trying = 0, tried = 0, pool = '', node = '', note = ''
             WHERE arcade.state <> 'open'",
            &[&code, &t, &TERMS],
        )
        .await?;
        Ok(())
    }

    /// Closes a game: its pool goes at the next pass, or at once when `state`
    /// is staff's "paused" with `arcade_kill`.
    pub async fn arcade_out(&self, code: &str, state: &str, note: &str) -> R<()> {
        let c = self.pool.get().await?;
        c.execute("UPDATE arcade SET state = $2, note = $3, since = $4, trying = 0, pool = '', node = '', version = 0, tried = 0, waived = false WHERE code = $1 AND state <> $2", &[&code, &state, &note, &now()]).await?;
        drop(c);
        self.audit("arcade", &format!("{state} {code}"), note).await?;
        Ok(())
    }

    /// Staff let a game in for its trial without waiting for players.
    pub async fn arcade_waive(&self, code: &str) -> R<()> {
        let c = self.pool.get().await?;
        c.execute("UPDATE arcade SET waived = true, tried = 0, note = '', state = CASE WHEN state = 'open' THEN state ELSE 'asked' END, since = $2 WHERE code = $1 AND state <> 'out'", &[&code, &now()]).await?;
        Ok(())
    }

    /// Stops a game's copies at once, whoever is in them.
    pub async fn arcade_kill(&self, code: &str, note: &str) -> R<()> {
        let pool = self.arcade_entry(code).await?.map(|e| e.pool).unwrap_or_default();
        self.arcade_out(code, "paused", note).await?;
        for c in self.arcade_copies().await?.iter().filter(|c| c.pool == pool) {
            self.queue("remove", &c.id, "now", 0, "", "arcade").await?;
        }
        Ok(())
    }

    /// The nodes that take players' games: those with room first, the least
    /// busy of them at the front.
    pub async fn arcade_nodes(&self, t: i64) -> R<Vec<Host>> {
        let c = self.pool.get().await?;
        let rows = c
            .query(
                "SELECT n.name, n.capacity, n.last_seen, (SELECT COUNT(*) FROM fleet_worlds w WHERE w.node = n.name AND NOT w.removed) FROM fleet_nodes n WHERE NOT n.retired AND COALESCE((n.capacity->>'arcade')::BOOL, false)",
                &[],
            )
            .await?;
        let mut v: Vec<Host> = rows
            .iter()
            .map(|r| {
                let cap: Value = r.get(1);
                let n = |k: &str| cap[k].as_i64().unwrap_or(0);
                Host { name: r.get(0), up: t - r.get::<_, i64>(2) <= DOWN_AFTER, cpus: n("cpus"), load: cap["load"].as_f64().unwrap_or(0.0), free_mb: n("free_mb"), memory_mb: n("memory_mb"), worlds: r.get(3) }
            })
            .collect();
        v.sort_by(|a, b| b.roomy().cmp(&a.roomy()).then(a.worlds.cmp(&b.worlds)).then(a.name.cmp(&b.name)));
        v.retain(|h| h.up);
        Ok(v)
    }

    async fn arcade_copies(&self) -> R<Vec<Copy>> {
        let t = now();
        let c = self.pool.get().await?;
        let rows = c
            .query("SELECT w.id, w.state, w.address, w.players, w.max_players, w.status, w.tbl, w.seen, n.last_seen, n.retired, w.name FROM fleet_worlds w JOIN fleet_nodes n ON n.name = w.node WHERE NOT w.removed AND w.id LIKE 'a-%' ORDER BY w.id", &[])
            .await?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                let tbl: toml::Table = toml::from_str(&r.get::<_, String>(6)).ok()?;
                if tbl.get("arcade").and_then(|v| v.as_bool()) != Some(true) {
                    return None;
                }
                let s: Value = r.get(5);
                let up = t - r.get::<_, i64>(7) <= DOWN_AFTER && t - r.get::<_, i64>(8) <= DOWN_AFTER && !r.get::<_, bool>(9);
                Some(Copy {
                    id: r.get(0),
                    name: r.get(10),
                    pool: tbl.get("group").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    state: r.get(1),
                    address: r.get(2),
                    players: r.get::<_, i32>(3) as i64,
                    max: r.get::<_, i32>(4) as i64,
                    round: s["round"].as_str().unwrap_or("").to_string(),
                    seats: s["seats"].as_i64().unwrap_or(0),
                    over: s["over"].as_str().unwrap_or("").to_string(),
                    draining: s["draining"] == true,
                    up,
                })
            })
            .collect())
    }

    /// The Arcade's games as Discover's pools: `public::hosted`'s shape.
    pub async fn arcade_pools(&self) -> R<Vec<Value>> {
        let lim = self.arcade_limits().await?;
        if !lim.on {
            return Ok(vec![]);
        }
        let copies = self.arcade_copies().await?;
        Ok(self
            .arcade_entries()
            .await?
            .into_iter()
            .filter(|e| e.state == "open" && !e.pool.is_empty())
            .filter_map(|e| {
                let mine: Vec<&Copy> = copies.iter().filter(|c| c.pool == e.pool && c.up && !c.draining).collect();
                let first = mine.iter().filter(|c| c.state == "open").max_by_key(|c| c.players).or_else(|| mine.first())?;
                Some(json!({
                    "id": e.pool, "name": first.name, "about": "", "code": e.code, "base": "", "all_ages": true, "arcade": true,
                    "state": if first.state == "open" { "open" } else { "asleep" }, "players": mine.iter().map(|c| c.players).sum::<i64>(), "max_players": mine.iter().map(|c| c.max).sum::<i64>(),
                    "each": first.max, "address": first.address, "world": e.pool,
                }))
            })
            .collect())
    }

    async fn action_answer(&self, id: i64) -> R<Option<(bool, String)>> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT COALESCE(ok, false), COALESCE(answer, '') FROM fleet_actions WHERE id = $1 AND done IS NOT NULL", &[&id]).await?.map(|r| (r.get(0), r.get(1))))
    }

    /// Asks a node to try a version out.
    async fn arcade_try(&self, code: &str, version: i64, f: &Facts, node: &str, t: i64) -> R<()> {
        let bots = if f.players.1 > 0 { f.players.1.clamp(2, 16) } else { 8 };
        let c = self.pool.get().await?;
        let id: i64 = c
            .query_one("INSERT INTO fleet_actions (node, kind, world, text, until_at, by_staff, created) VALUES ($1,'trial','',$2,$3,'arcade',$4) RETURNING id", &[&node, &format!("{code}@{version}"), &bots, &t])
            .await?
            .get(0);
        c.execute("UPDATE arcade SET trying = $2, action = $3, started = $4 WHERE code = $1", &[&code, &version, &id, &t]).await?;
        self.nudge();
        Ok(())
    }

    async fn arcade_tried(&self, code: &str, version: i64, result: &Value, note: &str) -> R<()> {
        let c = self.pool.get().await?;
        c.execute("UPDATE arcade SET trying = 0, action = 0, tried = CASE WHEN $2::BIGINT = 0 THEN tried ELSE $2::BIGINT END, result = $3, note = $4 WHERE code = $1", &[&code, &version, &result, &note]).await?;
        Ok(())
    }

    /// Makes a game's pool on the node with most room, and points the game at
    /// it. None when no node has any.
    async fn arcade_deploy(&self, e: &Entry, version: i64, f: &Facts, lim: &Limits, nodes: &[Host], t: i64) -> R<Option<String>> {
        let Some(node) = nodes.iter().find(|n| n.roomy()) else { return Ok(None) };
        let c = self.pool.get().await?;
        // every pool has a name of its own, so no old save or lease is picked up
        let run: i32 = c.query_one("UPDATE arcade SET run = run + 1 WHERE code = $1 RETURNING run", &[&e.code]).await?.get(0);
        let pool = pool_id(&e.code, run);
        let tbl = table(&pool, &e.code, version, f, lim.each).to_string();
        c.execute("INSERT INTO fleet_actions (node, kind, world, tbl, by_staff, created) VALUES ($1,'create',$2,$3,'arcade',$4)", &[&node.name, &pool, &tbl, &t]).await?;
        c.execute(
            "UPDATE arcade SET state = 'open', version = $2, pool = $3, node = $4, deployed = $5, since = CASE WHEN state = 'open' THEN since ELSE $5 END, note = '' WHERE code = $1",
            &[&e.code, &version, &pool, &node.name, &t],
        )
        .await?;
        drop(c);
        self.nudge();
        self.audit("arcade", &format!("opened {}", e.code), &format!("version {version} on {}", node.name)).await?;
        Ok(Some(pool))
    }

    /// Copies of pools no game needs: their rounds finish, and they go.
    async fn arcade_sweep(&self, copies: &[Copy], kept: HashSet<String>, t: i64) -> R<()> {
        for c in copies.iter().filter(|c| !kept.contains(&c.pool)) {
            if !c.up {
                // gone from its node (or the node is): off the list
                let db = self.pool.get().await?;
                db.execute("UPDATE fleet_worlds SET removed = true WHERE id = $1 AND seen < $2", &[&c.id, &(t - DOWN_AFTER)]).await?;
                continue;
            }
            let db = self.pool.get().await?;
            let asked = db.query_opt("SELECT 1 FROM fleet_actions WHERE world = $1 AND kind = 'remove' AND created > $2", &[&c.id, &(t - 900)]).await?.is_some();
            drop(db);
            if !asked {
                self.queue("remove", &c.id, "", 0, "", "arcade").await?;
            }
        }
        Ok(())
    }

    /// Something for a node that shouldn't wait for its next heartbeat.
    pub fn nudge(&self) {
        self.news.notify_waiters();
    }

    /// Waits (at most `secs`) for something for this node to do.
    pub async fn wait_for(&self, node: &str, secs: u64) -> R<bool> {
        let until = tokio::time::Instant::now() + std::time::Duration::from_secs(secs);
        loop {
            let heard = self.news.notified();
            tokio::pin!(heard);
            heard.as_mut().enable();
            {
                let c = self.pool.get().await?;
                if c.query_opt("SELECT 1 FROM fleet_actions WHERE node = $1 AND sent IS NULL LIMIT 1", &[&node]).await?.is_some() {
                    return Ok(true);
                }
            }
            if tokio::time::timeout_at(until, heard).await.is_err() {
                return Ok(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(id: &str, state: &str, players: i64, round: &str) -> Copy {
        Copy { id: id.into(), pool: "a-x-1".into(), state: state.into(), address: format!("wss://{id}"), players, max: 12, round: round.into(), seats: 8, up: true, ..Default::default() }
    }

    fn ready(go: &Go) -> &str {
        match go {
            Go::Ready { address, .. } => address,
            _ => panic!("{go:?}"),
        }
    }

    #[test]
    fn seats_are_found_woken_and_waited_for() {
        let mut w = Waiting::default();
        let copies = [copy("one", "open", 5, "waiting"), copy("two", "asleep", 0, "")];
        // the round that's filling, until the seats kept in it run out
        assert_eq!(ready(&w.seat("ada", "X", 1, "a-x-1", &copies, 2, 100).0), "wss://one");
        // asked again: still one seat, not two
        assert_eq!(ready(&w.seat("ada", "X", 1, "a-x-1", &copies, 2, 101).0), "wss://one");
        // a party of three doesn't fit beside her: a copy wakes for all of them
        let (go, wake) = w.seat("bo", "X", 3, "a-x-1", &copies, 2, 102);
        assert_eq!((go, wake.as_deref()), (Go::Starting, Some("two")));
        let (go, wake) = w.seat("bo", "X", 3, "a-x-1", &copies, 2, 104);
        assert_eq!((go, wake), (Go::Starting, None), "it's woken once");
        let up = [copy("one", "open", 8, "playing"), copy("two", "open", 0, "")];
        assert_eq!(ready(&w.seat("bo", "X", 3, "a-x-1", &up, 2, 106).0), "wss://two");
        assert!(w.line.is_empty());
        // a round under way takes nobody, and all that may run do: they wait, in order
        let full = [copy("one", "open", 8, "playing"), copy("two", "open", 8, "playing"), copy("three", "asleep", 0, "")];
        assert_eq!(w.seat("cy", "X", 1, "a-x-1", &full, 2, 200).0, Go::Waiting { place: 1 });
        assert_eq!(w.seat("di", "X", 1, "a-x-1", &full, 2, 200).0, Go::Waiting { place: 2 });
        // room for one more round: it's for whoever waited longest
        let less = [copy("one", "open", 8, "playing"), copy("two", "asleep", 0, ""), copy("three", "asleep", 0, "")];
        assert_eq!(w.seat("di", "X", 1, "a-x-1", &less, 2, 202).0, Go::Waiting { place: 2 });
        assert_eq!(w.seat("cy", "X", 1, "a-x-1", &less, 2, 202).1.as_deref(), Some("two"));
        assert_eq!(w.seat("di", "X", 1, "a-x-1", &less, 2, 204).0, Go::Starting, "she fits in it too");
        // someone who gave up doesn't hold the line
        assert_eq!(w.seat("ed", "X", 1, "a-x-1", &full, 2, 230).0, Go::Waiting { place: 1 });
        // a copy that never comes up is said so
        let mut w = Waiting::default();
        let asleep = [copy("one", "asleep", 0, "")];
        for t in (0..=WAKE_MOST).step_by(2) {
            assert_eq!(w.seat("ada", "X", 1, "a-x-1", &asleep, 2, t).0, Go::Starting);
        }
        assert_eq!(w.seat("ada", "X", 1, "a-x-1", &asleep, 2, WAKE_MOST + 1).0, Go::Failed);
    }

    #[test]
    fn a_trial_is_judged_by_its_tests_and_budgets() {
        let good = json!({ "problem": "", "bots": 8, "tick_ms": 1.2, "peak_ms": 9.0, "memory_mb": 4.0 });
        assert_eq!(judged(&good), Ok(()));
        let with = |k: &str, v: Value| {
            let mut x = good.clone();
            x[k] = v;
            judged(&x).unwrap_err()
        };
        assert!(with("problem", json!("a test failed")).contains("a test"));
        assert!(with("tick_ms", json!(20.0)).contains("20.0 ms"));
        assert!(with("peak_ms", json!(200.0)).contains("200 ms"));
        assert!(with("memory_mb", json!(31.0)).contains("31 MB"));
        assert!(judged(&json!({})).is_err(), "no numbers is no pass");
    }
}
