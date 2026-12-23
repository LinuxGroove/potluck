//! What there is to play and to make with, for the game's Discover, the
//! market's front page and the website: one catalog in rows, each asked for
//! once and kept a minute. A thing's rating is the share of thumbs up from
//! people who really played it on servers the market measures; its place in
//! Trending also weighs who's playing this week, who came back the next day,
//! how many of its players made it a favorite and how often it's remixed.
//! New things start with a bonus that fades and old ones are never marked
//! down. docs/market-discovery.md has the reasons.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

pub use potluck_catalog::calendar::{days, year_of};
use potluck_catalog::{calendar, Sort, GENRES, THEMES};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::codes;
use crate::db::{self, now, Account, Creation};
use crate::limits::{self, Doing, DAY};
use crate::market::{fail, App, R};
use crate::sql::{params, Connection, OptionalExtension};

pub const SCHEMA: &str = r#"
-- a thumb up or down: one for each player and game, changeable. A game is
-- a market code, or `base:ID` for one of Potluck's own
CREATE TABLE IF NOT EXISTS votes (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    game TEXT NOT NULL,
    up BIGINT NOT NULL,
    at BIGINT NOT NULL,
    PRIMARY KEY (account, game)
);
CREATE INDEX IF NOT EXISTS votes_game ON votes(game);
-- how long someone played a game on a day, as LinuxGroove's own servers
-- measured it; kept 60 days
CREATE TABLE IF NOT EXISTS play_time (
    game TEXT NOT NULL,
    who TEXT NOT NULL,
    day BIGINT NOT NULL,
    seconds BIGINT NOT NULL,
    PRIMARY KEY (game, who, day)
);
CREATE INDEX IF NOT EXISTS play_time_who ON play_time(who, game);
-- what the last working out of the rankings made of each game
CREATE TABLE IF NOT EXISTS ranks (
    game TEXT PRIMARY KEY,
    score DOUBLE PRECISION NOT NULL,
    -- thumbs up of a hundred, and how many thumbs that counts
    up BIGINT NOT NULL,
    votes BIGINT NOT NULL,
    week BIGINT NOT NULL,
    at BIGINT NOT NULL
);
-- rows staff put together
CREATE TABLE IF NOT EXISTS shelves (
    slug TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    about TEXT NOT NULL DEFAULT '',
    -- codes and base:IDs with spaces between
    items TEXT NOT NULL,
    -- 'play' or 'make'
    tab TEXT NOT NULL DEFAULT 'play',
    starts BIGINT NOT NULL DEFAULT 0,
    ends BIGINT NOT NULL DEFAULT 0,
    place BIGINT NOT NULL DEFAULT 0
);
-- a holiday's dates when staff change them from the usual ones
CREATE TABLE IF NOT EXISTS holidays (
    theme TEXT NOT NULL,
    year BIGINT NOT NULL,
    starts BIGINT NOT NULL,
    ends BIGINT NOT NULL,
    PRIMARY KEY (theme, year)
);
-- how often each thing was shown, opened and played from each row, a day
-- at a time and with nobody's name on it
CREATE TABLE IF NOT EXISTS row_stats (
    game TEXT NOT NULL,
    in_row TEXT NOT NULL,
    day BIGINT NOT NULL,
    shown BIGINT NOT NULL DEFAULT 0,
    opened BIGINT NOT NULL DEFAULT 0,
    played BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (game, in_row, day)
);
-- short words from a fixed list that players say about a game
CREATE TABLE IF NOT EXISTS vote_chips (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    game TEXT NOT NULL,
    chip TEXT NOT NULL,
    PRIMARY KEY (account, game, chip)
);
-- people who played one also played the other
CREATE TABLE IF NOT EXISTS also_played (
    game TEXT NOT NULL,
    other TEXT NOT NULL,
    score DOUBLE PRECISION NOT NULL,
    PRIMARY KEY (game, other)
);
"#;

/// Seconds someone plays before their thumb counts in what everyone sees.
pub const VOTE_AFTER: i64 = 300;
/// Thumbs before a percent is shown; until then a game is "New".
const VOTES_SHOWN: i64 = 5;
/// The most of a day's play that counts, so long sessions don't win.
pub const DAY_MOST: i64 = 4 * 3600;
/// Below this many things to play, everything is in one grid: a row needs
/// something to choose from.
const FEW: usize = 30;
/// A row needs this many things not shown above it.
const ROW_LEAST: usize = 4;
pub const ROW_MOST: usize = 24;
/// Reports in a week that take a game out of the rankings till a person looks.
const SPIKE: i64 = 3;
/// Times something new is sure to be shown before how it's liked decides.
const QUOTA: i64 = 300;
/// How long a game is new.
const NEW_FOR: i64 = 30 * DAY;

/// One thing in a row.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    /// Its code, or `base:ID` for one of Potluck's own.
    pub key: String,
    pub code: String,
    pub base: String,
    pub name: String,
    pub kind: String,
    /// Rounds with a start and end, or a world to stay in: "round", "world",
    /// or "" for something to make with.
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub liked: Option<i64>,
    /// People in it now, on every server the market knows of.
    pub playing: i64,
    pub favorites: i64,
    pub remixes: i64,
    /// Listed worlds and games that run it.
    pub worlds: i64,
    pub version: i64,
    pub updated: i64,
    pub cover: bool,
    /// "official", "arcade", "new", "updated", "pick" or a holiday's theme.
    pub badge: String,
    /// Where to join it now, when a server runs it.
    pub address: String,
    pub world: String,
    pub state: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub about: String,
    pub items: Vec<Item>,
}

/// A holiday whose days these are.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Holiday {
    pub theme: String,
    pub name: String,
    pub starts: i64,
    pub ends: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Page {
    pub rows: Vec<Row>,
    /// Genres and themes something here has, to look through: (key, name).
    pub genres: Vec<(String, String)>,
    pub themes: Vec<(String, String)>,
    pub holiday: Option<Holiday>,
    /// More than the rows hold.
    pub more: bool,
}

/// Pages made lately, by who may see them and the tab.
#[derive(Default)]
pub struct Kept(Mutex<HashMap<(bool, String), (i64, i64, Page)>>);

/// When a holiday's games are promoted in a year: (from, to).
pub fn window(db: &Connection, theme: &str, year: i64) -> R<Option<(i64, i64)>> {
    let set: Option<(i64, i64)> = db.query_row("SELECT starts, ends FROM holidays WHERE theme = ?1 AND year = ?2", params![theme, year], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    Ok(set.or_else(|| calendar::usual(theme, year)))
}

/// The holidays on at a time, the one that ends first on top.
pub fn holidays_on(db: &Connection, t: i64) -> R<Vec<Holiday>> {
    let mut on = vec![];
    for (theme, name, sort) in THEMES {
        if *sort != Sort::Holiday {
            continue;
        }
        // a window can run past the end of its year
        for y in [year_of(t) - 1, year_of(t), year_of(t) + 1] {
            if let Some((a, b)) = window(db, theme, y)? {
                if a <= t && t < b {
                    on.push(Holiday { theme: theme.to_string(), name: name.to_string(), starts: a, ends: b });
                }
            }
        }
    }
    on.sort_by_key(|h| h.ends);
    Ok(on)
}

/// The lower end of what a share of thumbs could really be (Wilson's score,
/// 80% sure): three of three doesn't beat nine hundred of a thousand.
pub fn wilson(up: f64, n: f64) -> f64 {
    if n <= 0.0 {
        // nobody said yet: as if half liked it, and only a little sure
        return 0.4;
    }
    let (z, p) = (1.28f64, up / n);
    ((p + z * z / (2.0 * n)) - z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt()) / (1.0 + z * z / n)
}

/// What a game has earned, for its place in Trending.
#[derive(Clone, Copy, Debug, Default)]
pub struct Earned {
    pub up: f64,
    pub votes: f64,
    /// Different players this week.
    pub week: f64,
    /// Everyone who's played it in the last two months.
    pub players: f64,
    /// The share who came back the day after they first played, 0 to 1.
    pub back: f64,
    pub favorites: f64,
    pub remixes: f64,
    /// Days since it was first listed, and since its last version.
    pub age: f64,
    pub since_update: f64,
}

pub fn score(e: &Earned) -> f64 {
    let love = 0.75 + 0.5 * (((e.favorites + 2.0) / (e.players + 20.0)) / 0.25).min(1.0);
    let remixed = (1.0 + 0.1 * (1.0 + e.remixes).log2()).min(1.4);
    let age = 1.0 + 0.8 * (-e.age / 21.0).exp();
    let fresh = if e.since_update < 14.0 && e.age > 14.0 { 1.1 } else { 1.0 };
    wilson(e.up, e.votes) * (1.0 + e.week).ln() * (0.5 + 0.5 * e.back) * love * remixed * age * fresh
}

/// The game a fleet world's settings say it plays: a code, or `base:ID`.
pub fn plays(table: &str) -> Option<String> {
    let t: toml::Table = toml::from_str(table).ok()?;
    let s = |k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let code = codes::clean(s("game").split('@').next().unwrap_or(""));
    if !code.is_empty() {
        return Some(code);
    }
    let base = t.get("base_only").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or_else(|| s("group"));
    crate::games::BASE_GAMES.contains(&base).then(|| format!("base:{base}"))
}

/// A key as people may write it: a code, pretty or not, or `base:ID`.
pub fn key_of(text: &str) -> String {
    match text.trim().strip_prefix("base:") {
        Some(b) => format!("base:{b}"),
        None => codes::clean(text),
    }
}

fn counts(db: &Connection, sql: &str, args: &[&dyn crate::sql::ToValue]) -> R<HashMap<String, i64>> {
    let mut st = db.prepare(sql)?;
    let m = st.query_map(args, |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.collect::<Result<HashMap<_, _>, _>>()?;
    Ok(m)
}

/// Works every game's place out again: every ten minutes, off to the side.
pub fn rank(db: &Connection) -> R<usize> {
    let t = now();
    let today = t / DAY;
    db.execute("UPDATE creations SET listed_at = ?1 WHERE listing = 'listed' AND listed_at = 0", [t])?;
    // people who played, counted once however they did: signed in on their
    // own computer, or on a server that's measured
    const PEOPLE: &str = "(SELECT c.code AS game, p.who, p.day FROM plays p JOIN creations c ON c.id = p.creation WHERE p.who NOT LIKE 'anon:%' UNION SELECT game, who, day FROM play_time WHERE seconds >= 60) x";
    let mut week = counts(db, &format!("SELECT game, COUNT(DISTINCT who) FROM {PEOPLE} WHERE day > ?1 GROUP BY game"), &[&(today - 7)])?;
    // players who just came by a video creator's link count, but never as
    // more than a third: a big channel introduces a game, it can't buy a place
    let led = counts(db, &format!("SELECT game, COUNT(DISTINCT who) FROM {PEOPLE} JOIN video_came v ON v.account = x.who AND v.at > ?2 WHERE day > ?1 GROUP BY game"), &[&(today - 7), &(t - 14 * DAY)])?;
    for (game, n) in led {
        if let Some(w) = week.get_mut(&game) {
            let others = *w - n;
            *w = others + n.min(others / 2 + 5);
        }
    }
    let players = counts(db, &format!("SELECT game, COUNT(DISTINCT who) FROM {PEOPLE} WHERE day > ?1 GROUP BY game"), &[&(today - 60)])?;
    // whose first day was long enough ago to have come back since, and who did
    let first = format!("SELECT game, who, MIN(day) AS first FROM {PEOPLE} WHERE day > ?1 GROUP BY game, who");
    let could = counts(db, &format!("SELECT f.game, COUNT(*) FROM ({first}) f WHERE f.first < ?2 GROUP BY f.game"), &[&(today - 30), &today])?;
    let back = counts(db, &format!("SELECT f.game, COUNT(*) FROM ({first}) f JOIN (SELECT game AS g, who AS w, day AS d FROM {PEOPLE}) n ON n.g = f.game AND n.w = f.who AND n.d = f.first + 1 WHERE f.first < ?2 GROUP BY f.game"), &[&(today - 30), &today])?;
    // thumbs from people who played it where it's measured
    // (an account made that day says half as much), as they were on the day
    // staff held them, if they did
    const COUNTED: &str = "votes v JOIN accounts a ON a.user_id = v.account LEFT JOIN vote_holds h ON h.game = v.game WHERE a.banned = 0 AND (h.since IS NULL OR v.at < h.since) AND (SELECT COALESCE(SUM(p.seconds), 0) FROM play_time p WHERE p.who = v.account AND p.game = v.game) >= 300";
    let votes = counts(db, &format!("SELECT v.game, SUM(CASE WHEN a.created > v.at - 86400 THEN 1 ELSE 2 END)::BIGINT FROM {COUNTED} GROUP BY v.game"), &[])?;
    let up = counts(db, &format!("SELECT v.game, SUM(CASE WHEN a.created > v.at - 86400 THEN 1 ELSE 2 END)::BIGINT FROM {COUNTED} AND v.up = 1 GROUP BY v.game"), &[])?;
    // remixes by someone else, really changed, listed, and that people played;
    // one maker counts once
    let remixes = counts(
        db,
        "SELECT p.code, COUNT(DISTINCT r.owner) FROM creations r JOIN creations p ON p.id = r.parent WHERE r.owner <> p.owner AND r.listing = 'listed'
           AND (SELECT COUNT(DISTINCT who) FROM plays WHERE creation = r.id) >= 5
           AND EXISTS (SELECT 1 FROM files f WHERE f.creation = r.id AND f.n = r.latest AND f.path <> 'potluck.toml' AND NOT EXISTS (SELECT 1 FROM files g WHERE g.creation = p.id AND g.path = f.path AND g.sha256 = f.sha256))
         GROUP BY p.code",
        &[],
    )?;
    let spikes: HashSet<String> = counts(db, "SELECT c.code, COUNT(*) FROM reports r JOIN creations c ON c.id = r.creation WHERE r.open = 1 AND r.created > ?1 GROUP BY c.code", &[&(t - 7 * DAY)])?.into_iter().filter(|x| x.1 >= SPIKE).map(|x| x.0).collect();
    let on = holidays_on(db, t)?;
    let listed: Vec<(String, i64, i64, i64)> = {
        let mut st = db.prepare("SELECT code, stars, listed_at, updated, themes FROM creations WHERE listing = 'listed' AND base IS NULL")?;
        let v = st.query_map([], |r| {
            let (mut since, updated, themes): (i64, i64, String) = (r.get(2)?, r.get(3)?, r.get(4)?);
            // something for a holiday that's on, made over for this year's,
            // is new again while it lasts
            if on.iter().any(|h| updated > h.starts - crate::jams::ANNOUNCED && themes.split(' ').any(|x| x == h.theme)) {
                since = since.max(updated);
            }
            Ok((r.get(0)?, r.get(1)?, since, updated))
        })?.collect::<Result<Vec<_>, _>>()?;
        v
    };
    let mut all: Vec<(String, i64, i64, i64)> = listed;
    // Potluck's own games have been here as long as the market
    all.extend(crate::games::BASE_GAMES.iter().map(|b| (format!("base:{b}"), 0, 1, 0)));
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM ranks", ())?;
    let n = |m: &HashMap<String, i64>, k: &str| m.get(k).copied().unwrap_or(0) as f64;
    for (key, stars, listed_at, updated) in &all {
        let e = Earned {
            up: n(&up, key) / 2.0,
            votes: n(&votes, key) / 2.0,
            week: n(&week, key),
            players: n(&players, key),
            back: if n(&could, key) >= 5.0 { n(&back, key) / n(&could, key) } else { 0.3 },
            favorites: *stars as f64,
            remixes: n(&remixes, key),
            age: ((t - listed_at) as f64 / DAY as f64).max(0.0),
            since_update: (t - updated) as f64 / DAY as f64,
        };
        let s = if spikes.contains(key) { 0.0 } else { score(&e) };
        let percent = if e.votes > 0.0 { (e.up * 100.0 / e.votes).round() as i64 } else { 0 };
        tx.execute("INSERT INTO ranks (game, score, up, votes, week, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![key, s, percent, e.votes as i64, e.week as i64, t])?;
    }
    tx.commit()?;
    let mut reported: Vec<String> = spikes.into_iter().collect();
    reported.sort();
    crate::makers::look_for_trouble(db, &reported)?;
    Ok(all.len())
}

/// Once a night: who also played what, and letting old counts go.
pub fn nightly(db: &Connection) -> R<()> {
    let today = now() / DAY;
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM also_played", ())?;
    // two games, by how many played both against how many played either; at
    // least three people, so a row never tells on anyone
    tx.execute(
        "WITH p AS (SELECT DISTINCT game, who FROM (SELECT c.code AS game, p.who, p.day FROM plays p JOIN creations c ON c.id = p.creation WHERE p.who NOT LIKE 'anon:%' UNION SELECT game, who, day FROM play_time WHERE seconds >= 300) x WHERE day > ?1),
              n AS (SELECT game, COUNT(*) AS n FROM p GROUP BY game)
         INSERT INTO also_played (game, other, score)
         SELECT a.game, b.game, COUNT(*)::DOUBLE PRECISION / sqrt(MIN(na.n) * MIN(nb.n)) FROM p a JOIN p b ON a.who = b.who AND a.game <> b.game JOIN n na ON na.game = a.game JOIN n nb ON nb.game = b.game
         GROUP BY a.game, b.game HAVING COUNT(*) >= 3",
        [today - 60],
    )?;
    tx.execute("DELETE FROM play_time WHERE day < ?1", [today - 60])?;
    tx.execute("DELETE FROM row_stats WHERE day < ?1", [today - 120])?;
    tx.commit()?;
    Ok(())
}

pub fn chores(app: std::sync::Arc<App>) {
    tokio::spawn(async move {
        let mut night = 0;
        loop {
            let a = app.clone();
            let done = tokio::task::spawn_blocking(move || {
                let db = a.db();
                rank(&db)?;
                if now() / DAY != night {
                    nightly(&db)?;
                    crate::makers::keep(&db)?;
                }
                Ok::<_, crate::market::Fail>(now() / DAY)
            })
            .await;
            match done {
                Ok(Ok(day)) => night = day,
                Ok(Err(e)) => eprintln!("potluck-share: the rankings: {}", e.message),
                Err(e) => eprintln!("potluck-share: the rankings: {e}"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
        }
    });
}

/// Who's in what now: official worlds and pools, and listed servers.
#[derive(Clone, Debug, Default)]
pub struct Now {
    /// `public::hosted`'s mini games, and the fleet's other worlds.
    pub pools: Vec<Value>,
    pub worlds: Vec<Value>,
}

fn item_of(c: &Creation) -> Item {
    let round = c.minigame || (c.kind == "game");
    Item {
        key: c.code.clone(),
        code: c.code.clone(),
        name: c.name.clone(),
        kind: c.kind.clone(),
        play: if c.kind == "world" { "world" } else if round { "round" } else { "" }.into(),
        about: c.about.clone(),
        by: c.maker.clone(),
        handle: c.handle.clone(),
        genres: c.genres.clone(),
        themes: c.themes.clone(),
        players: c.players,
        minutes: c.minutes,
        pad: c.pad,
        all_ages: c.all_ages,
        favorites: c.stars,
        remixes: c.remixes,
        version: c.latest,
        updated: c.updated,
        cover: !c.cover.is_empty(),
        ..Default::default()
    }
}

/// What one of Potluck's own games says about itself in its potluck.toml.
fn base_facts(id: &str) -> (potluck_catalog::Game, Vec<String>) {
    let text = crate::market::BASE.iter().find(|b| b.0 == id).and_then(|b| b.1.iter().find(|f| f.0 == "potluck.toml")).map(|f| f.1).unwrap_or("");
    let t: crate::checks::Toml = toml::from_str(text).unwrap_or_default();
    (t.game, t.themes)
}

impl App {
    /// Everything listed that a player may see, with its live numbers, best
    /// first. `make` is things to make with, otherwise things to play.
    fn catalog(&self, db: &Connection, young: bool, make: bool, live: &Now) -> R<Vec<(f64, Item)>> {
        let kinds = if make { "NOT (c.minigame = 1 OR c.kind IN ('game', 'world'))" } else { "(c.minigame = 1 OR c.kind IN ('game', 'world'))" };
        let ages = if young { "AND EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.all_ages = 1 AND v.state = 'ok')" } else { "" };
        let list = db::creations_where(db, &format!("WHERE c.listing = 'listed' AND a.banned = 0 AND c.base IS NULL AND {kinds} {ages} ORDER BY c.updated DESC LIMIT 5000"), &[])?;
        let ranks: HashMap<String, (f64, i64, i64)> = {
            let mut st = db.prepare("SELECT game, score, up, votes FROM ranks")?;
            let m = st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.collect::<Result<_, _>>()?;
            m
        };
        let worlds = counts(db, "SELECT c.code, COUNT(*) FROM includes i JOIN creations w ON w.id = i.world JOIN creations c ON c.id = i.creation WHERE w.listing = 'listed' GROUP BY c.code", &[])?;
        let servers = self.playing_on_servers(db, young)?;
        let t = now();
        let mut out: Vec<(f64, Item)> = vec![];
        if !make {
            for p in &live.pools {
                let s = |k: &str| p[k].as_str().unwrap_or("").to_string();
                let (code, base) = (codes::clean(&s("code")), s("base"));
                let key = if code.is_empty() { format!("base:{base}") } else { code.clone() };
                let arcade = p["arcade"] == true;
                // a player's game is only there while the market lists it
                if arcade && !list.iter().any(|c| c.code == code) {
                    continue;
                }
                let mut it = match list.iter().find(|c| !code.is_empty() && c.code == code) {
                    Some(c) => item_of(&if young { c.clone().checked() } else { c.clone() }),
                    None => {
                        let (g, themes) = base_facts(&base);
                        let players = g.players.map(|p| (p.0 as i64, p.1 as i64)).unwrap_or((0, 0));
                        Item { key, code, name: s("name"), kind: "game".into(), play: "round".into(), about: s("about"), by: "Potluck".into(), genres: g.genres, themes, players, minutes: g.minutes.unwrap_or(0) as i64, pad: g.pad != Some(false), cover: potluck_catalog::covers::of(&base).is_some(), base, ..Default::default() }
                    }
                };
                it.official = !arcade;
                it.arcade = arcade;
                it.all_ages = p["all_ages"] == true;
                it.playing = p["players"].as_i64().unwrap_or(0);
                it.address = s("address");
                it.world = s("world");
                it.state = s("state");
                it.badge = if arcade { "arcade" } else { "official" }.into();
                out.push((0.0, it));
            }
            for w in live.worlds.iter().filter(|w| !young || w["all_ages"] == true) {
                let s = |k: &str| w[k].as_str().unwrap_or("").to_string();
                out.push((
                    0.0,
                    Item {
                        key: format!("world:{}", s("id")), name: s("name"), kind: "world".into(), play: "world".into(), about: s("about"), by: "Potluck".into(), official: true, pad: true,
                        all_ages: w["all_ages"] == true, playing: w["players"].as_i64().unwrap_or(0), players: (1, w["max"].as_i64().unwrap_or(0)), address: s("address"), world: s("id"), state: s("state"),
                        badge: "official".into(), ..Default::default()
                    },
                ));
            }
        }
        for c in &list {
            if out.iter().any(|o| o.1.key == c.code) {
                continue;
            }
            let mut it = item_of(&if young { c.clone().checked() } else { c.clone() });
            it.badge = if t - c.listed_at < NEW_FOR { "new" } else if t - c.updated < 14 * DAY { "updated" } else { "" }.into();
            out.push((0.0, it));
        }
        for (s, it) in &mut out {
            it.playing += servers.get(&it.key).copied().unwrap_or(0);
            it.worlds = worlds.get(&it.key).copied().unwrap_or(0);
            if let Some((score, up, votes)) = ranks.get(&it.key) {
                *s = *score;
                it.liked = (*votes >= VOTES_SHOWN).then_some(*up);
            }
            // what others build with rises as what people play does
            if make {
                *s += 0.3 * (1.0 + it.worlds as f64).ln();
            }
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.playing.cmp(&a.1.playing)).then(b.1.updated.cmp(&a.1.updated)));
        Ok(out)
    }

    /// People on listed servers now, by the games those servers run.
    fn playing_on_servers(&self, db: &Connection, young: bool) -> R<HashMap<String, i64>> {
        let mut st = db.prepare("SELECT creations, players FROM servers WHERE hidden = 0 AND official = 0 AND reachable = 1 AND last_seen > ?1 AND (?2 = 0 OR all_ages = 1)")?;
        let rows = st.query_map(params![now() - crate::servers::LISTED_FOR, young as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
        let mut m = HashMap::new();
        for (text, players) in rows {
            let list: Vec<Value> = serde_json::from_str(&text).unwrap_or_default();
            let codes: HashSet<String> = list.iter().filter_map(|c| c["code"].as_str()).map(codes::clean).collect();
            for c in codes {
                *m.entry(c).or_insert(0) += players;
            }
        }
        Ok(m)
    }

    /// The rows of one tab ("play" or "make") as a player who's `young`, or
    /// isn't, may see them.
    pub fn discover(&self, young: bool, tab: &str, live: &Now) -> R<Page> {
        let make = tab == "make";
        let kept = (young, if make { "make" } else { "play" }.to_string());
        // anything taken down, hidden or approved is in the log: a page from
        // before it is out of date at once, whoever did it
        let logged: i64 = self.db().query_row("SELECT COALESCE(MAX(id), 0)::BIGINT FROM log", [], |r| r.get(0))?;
        if let Some((at, upto, p)) = self.discovered.0.lock().unwrap_or_else(|e| e.into_inner()).get(&kept) {
            if now() - at < 60 && *upto == logged {
                return Ok(p.clone());
            }
        }
        let page = self.make_page(young, make, live)?;
        self.discovered.0.lock().unwrap_or_else(|e| e.into_inner()).insert(kept, (now(), logged, page.clone()));
        Ok(page)
    }

    /// Lets kept pages go: staff changed a row.
    pub fn discover_again(&self) {
        self.discovered.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn make_page(&self, young: bool, make: bool, live: &Now) -> R<Page> {
        let db = self.db();
        let t = now();
        let all: Vec<(f64, Item)> = self.catalog(&db, young, make, live)?;
        let find = |k: &str| all.iter().find(|x| x.1.key == k).map(|x| x.1.clone());
        let mut page = Page::default();
        let mut shown: HashSet<String> = HashSet::new();
        // a row, less what's above it, if enough is left to choose from
        let mut put = |page: &mut Page, id: &str, title: &str, about: &str, items: Vec<Item>, least: usize| {
            let items: Vec<Item> = items.into_iter().filter(|i| !shown.contains(&i.key)).take(ROW_MOST).collect();
            if items.len() >= least {
                shown.extend(items.iter().map(|i| i.key.clone()));
                page.rows.push(Row { id: id.into(), title: title.into(), about: about.into(), items });
            }
        };
        let on = holidays_on(&db, t)?;
        for h in &on {
            let items: Vec<Item> = all.iter().filter(|x| x.1.themes.contains(&h.theme)).map(|x| Item { badge: h.theme.clone(), ..x.1.clone() }).collect();
            if !items.is_empty() {
                if page.holiday.is_none() {
                    page.holiday = Some(h.clone());
                }
                // everyone in it gets a turn near the front: the least shown first
                put(&mut page, &format!("holiday:{}", h.theme), &h.name, "", self.turns(&db, items, t)?, 1);
            }
        }
        if !make {
            put(&mut page, "official", "On our servers", "", all.iter().filter(|x| x.1.official).map(|x| x.1.clone()).collect(), 1);
        }
        for (slug, theme, holiday, codes) in crate::jams::in_jams(&db, t)? {
            // while its holiday is on, that row has them
            if !on.iter().any(|h| h.theme == holiday) {
                let items = codes.iter().filter_map(|k| find(k)).collect();
                put(&mut page, &format!("jam:{slug}"), &format!("Jam: {theme}"), "", self.turns(&db, items, t)?, 3);
            }
        }
        let featured = self.featured(&db, t)?;
        put(&mut page, "featured", "Featured", "", featured.iter().filter_map(|k| find(k)).map(|i| Item { badge: "pick".into(), ..i }).collect(), 1);
        for s in shelves(&db)?.into_iter().filter(|s| (s.tab == "make") == make && s.on(t)) {
            let items: Vec<Item> = s.keys().iter().filter_map(|k| find(k)).map(|i| if i.badge.is_empty() { Item { badge: "pick".into(), ..i } } else { i }).collect();
            put(&mut page, &format!("shelf:{}", s.slug), &s.title, &s.about, items, 1);
        }
        let count = all.len();
        if count < FEW {
            let id = if make { "everything" } else { "all" };
            // what's in a row above isn't here again
            let title = match (make, page.rows.is_empty()) {
                (true, true) => "Everything to make with",
                (true, false) => "More to make with",
                (false, true) => "Everything to play",
                (false, false) => "More to play",
            };
            put(&mut page, id, title, "", all.iter().map(|x| x.1.clone()).collect(), 1);
        } else {
            put(&mut page, "trending", "Trending", "", all.iter().filter(|x| x.0 > 0.0).map(|x| x.1.clone()).collect(), ROW_LEAST);
            let new: Vec<Item> = all.iter().filter(|x| x.1.badge == "new").map(|x| x.1.clone()).collect();
            put(&mut page, "new", "New and rising", "", self.found(&db, new)?, ROW_LEAST);
            let mut top: Vec<&(f64, Item)> = all.iter().filter(|x| x.1.liked.is_some()).collect();
            top.sort_by(|a, b| b.1.liked.cmp(&a.1.liked).then(b.0.total_cmp(&a.0)));
            put(&mut page, "liked", "Most liked", "", top.into_iter().map(|x| x.1.clone()).collect(), ROW_LEAST);
            if make {
                for kind in crate::checks::KINDS.iter().filter(|k| !matches!(**k, "game" | "world")) {
                    put(&mut page, &format!("kind:{kind}"), &kind_title(kind), "", all.iter().filter(|x| x.1.kind == *kind).map(|x| x.1.clone()).collect(), ROW_LEAST);
                }
            } else {
                for (key, name) in GENRES {
                    put(&mut page, &format!("genre:{key}"), name, "", all.iter().filter(|x| x.1.genres.iter().any(|g| g == key)).map(|x| x.1.clone()).collect(), ROW_LEAST);
                }
                put(&mut page, "worlds", "Worlds to visit", "", all.iter().filter(|x| x.1.play == "world").map(|x| x.1.clone()).collect(), ROW_LEAST);
            }
        }
        page.more = page.rows.iter().map(|r| r.items.len()).sum::<usize>() < count;
        page.genres = GENRES.iter().filter(|g| all.iter().any(|x| x.1.genres.iter().any(|k| k == g.0))).map(|g| (g.0.to_string(), g.1.to_string())).collect();
        page.themes = THEMES.iter().filter(|g| g.2 != Sort::Holiday && all.iter().any(|x| x.1.themes.iter().any(|k| k == g.0))).map(|g| (g.0.to_string(), g.1.to_string())).collect();
        Ok(page)
    }

    /// The same things, whoever's been shown the least this week first, so
    /// a maker nobody knows yet is seen as often as anyone.
    fn turns(&self, db: &Connection, mut items: Vec<Item>, t: i64) -> R<Vec<Item>> {
        let seen = counts(db, "SELECT game, SUM(shown)::BIGINT FROM row_stats WHERE day > ?1 GROUP BY game", &[&(t / DAY - 7)])?;
        items.sort_by_key(|i| seen.get(&i.key).copied().unwrap_or(0));
        Ok(items)
    }

    /// New things, best first, with every other place for one that hasn't had
    /// its showings yet: a first game by nobody anyone knows is seen, and one
    /// that's doing well isn't pushed out by the newest.
    fn found(&self, db: &Connection, items: Vec<Item>) -> R<Vec<Item>> {
        let seen = counts(db, "SELECT game, SUM(shown)::BIGINT FROM row_stats GROUP BY game", &[])?;
        let shown = |i: &Item| seen.get(&i.key).copied().unwrap_or(0);
        let (mut owed, rising): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| shown(i) < QUOTA);
        owed.sort_by_key(shown);
        let (mut a, mut b) = (rising.into_iter(), owed.into_iter());
        let mut out = vec![];
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                return Ok(out);
            }
            out.extend(x.into_iter().chain(y));
        }
    }

    /// Looking for something: words, and what to narrow it to.
    pub fn look(&self, young: bool, q: &Look, live: &Now) -> R<(Vec<Item>, bool)> {
        let db = self.db();
        let mut all: Vec<Item> = vec![];
        if q.tab != "make" {
            all.extend(self.catalog(&db, young, false, live)?.into_iter().map(|x| x.1));
        }
        if q.tab != "play" {
            all.extend(self.catalog(&db, young, true, live)?.into_iter().map(|x| x.1));
        }
        let fts = db::search_query(&q.q);
        if !q.q.trim().is_empty() {
            let mut st = db.prepare("SELECT s.code FROM search s WHERE s.doc @@ to_tsquery('simple', ?1) ORDER BY ts_rank(s.doc, to_tsquery('simple', ?1)) DESC LIMIT 500")?;
            let hits: Vec<String> = if fts.is_empty() { vec![] } else { st.query_map([&fts], |r| r.get(0))?.collect::<Result<_, _>>()? };
            let words: Vec<String> = q.q.to_lowercase().split_whitespace().map(|w| w.trim_start_matches('@').to_string()).collect();
            // Potluck's own aren't in the index, and a genre's name finds its games
            let said = |i: &Item| {
                let names = i.genres.iter().filter_map(|g| potluck_catalog::genre(g)).chain(i.themes.iter().filter_map(|g| potluck_catalog::theme(g).map(|t| t.0))).collect::<Vec<_>>().join(" ");
                let text = format!("{} {} {} {names}", i.name, i.by, i.handle).to_lowercase();
                words.iter().all(|w| text.contains(w.as_str()))
            };
            let place = |i: &Item| if said(i) { Some(0) } else { hits.iter().position(|c| *c == i.key).map(|p| p + 1) };
            let mut found: Vec<(usize, Item)> = all.into_iter().filter_map(|i| place(&i).map(|p| (p, i))).collect();
            found.sort_by_key(|x| x.0);
            all = found.into_iter().map(|x| x.1).collect();
        }
        all.retain(|i| {
            (q.kind.is_empty() || q.kind.split(',').any(|k| i.kind == k || (k == "round" && i.play == "round")))
                && (q.genre.is_empty() || i.genres.contains(&q.genre))
                && (q.theme.is_empty() || i.themes.contains(&q.theme))
                && (q.players == 0 || (i.players.1 > 0 && i.players.0 <= q.players && i.players.1 >= q.players))
                && (!q.pad || i.pad)
                && (!q.ages || i.all_ages)
                && (q.by.is_empty() || i.handle == q.by)
                && (q.keys.is_empty() || q.keys.split(',').any(|k| i.key == k))
        });
        match q.sort.as_str() {
            "new" => all.sort_by_key(|i| std::cmp::Reverse(i.updated)),
            "liked" => all.sort_by_key(|i| std::cmp::Reverse(i.liked)),
            "playing" => all.sort_by_key(|i| std::cmp::Reverse(i.playing)),
            _ => {}
        }
        let from = q.after.max(0) as usize;
        let more = all.len() > from + ROW_MOST;
        Ok((all.into_iter().skip(from).take(ROW_MOST).collect(), more))
    }

    /// Items by their keys, in that order: Continue, favorites, follows.
    pub fn items(&self, young: bool, keys: &[String], live: &Now) -> R<Vec<Item>> {
        let db = self.db();
        let mut all = self.catalog(&db, young, false, live)?;
        all.extend(self.catalog(&db, young, true, live)?);
        Ok(keys.iter().filter_map(|k| all.iter().find(|x| x.1.key == *k).map(|x| x.1.clone())).collect())
    }

    /// Whether this player has played a game at all, and for how long where
    /// it's measured.
    fn played_it(&self, db: &Connection, me: &Account, key: &str) -> R<(bool, i64)> {
        let secs: i64 = db.query_row("SELECT COALESCE(SUM(seconds), 0)::BIGINT FROM play_time WHERE who = ?1 AND game = ?2", params![me.user_id, key], |r| r.get(0))?;
        let home: bool = db.prepare("SELECT 1 FROM plays p JOIN creations c ON c.id = p.creation WHERE p.who = ?1 AND c.code = ?2")?.exists(params![me.user_id, key])?;
        Ok((home || secs > 0, secs))
    }

    /// Thumb up, thumb down, or neither again.
    pub fn vote(&self, me: &Account, key: &str, up: Option<bool>, says: &[String]) -> R<Value> {
        let key = key_of(key);
        let db = self.db();
        if me.banned {
            return fail(403, "you can't vote just now");
        }
        crate::video::not_hidden(&db, me)?;
        if let Some(b) = key.strip_prefix("base:") {
            if !crate::games::BASE_GAMES.contains(&b) {
                return fail(404, "there's no game by that name");
            }
        } else {
            match db::creation_by_code(&db, &key)?.filter(|c| c.listing != "removed") {
                None => return fail(404, "no creation has that code"),
                Some(c) if c.owner == me.user_id => return fail(403, "it's your own: other players say how it is"),
                Some(_) => {}
            }
        }
        if up.is_some() && !self.played_it(&db, me, &key)?.0 {
            return fail(403, "play it first, then say if you liked it");
        }
        limits::take(&db, me, Doing::Vote, &key)?;
        match up {
            Some(up) => db.execute("INSERT INTO votes (account, game, up, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (account, game) DO UPDATE SET up = excluded.up, at = excluded.at", params![me.user_id, key, up as i64, now()])?,
            None => db.execute("DELETE FROM votes WHERE account = ?1 AND game = ?2", params![me.user_id, key])?,
        };
        db.execute("DELETE FROM vote_chips WHERE account = ?1 AND game = ?2", params![me.user_id, key])?;
        for c in CHIPS.iter().filter(|c| up.is_some() && says.iter().any(|s| s == c.0)).take(3) {
            db.execute("INSERT INTO vote_chips (account, game, chip) VALUES (?1, ?2, ?3)", params![me.user_id, key, c.0])?;
        }
        Ok(json!({ "vote": up }))
    }

    /// Everything on a thing's page: itself, what's new, what it's made with
    /// and used by, what it was remixed from, what people also play, and what
    /// this player said about it.
    pub fn thing(&self, me: Option<&Account>, young: bool, key: &str, live: &Now) -> R<Value> {
        let key = key_of(key);
        let db = self.db();
        let mut all = self.catalog(&db, young, false, live)?;
        all.extend(self.catalog(&db, young, true, live)?);
        let find = |k: &str| all.iter().find(|x| x.1.key == k).map(|x| x.1.clone());
        let c = if key.contains(':') { None } else { db::creation_by_code(&db, &key)?.filter(|c| c.visible_to_all() && (!young || c.all_ages)).map(|c| if young { c.checked() } else { c }) };
        // something shared by code has a page too, for whoever has the code
        let Some(item) = find(&key).or_else(|| c.as_ref().map(item_of)) else { return fail(404, "there's nothing by that code, or it isn't out for everyone") };
        let some = |keys: Vec<String>| -> Vec<Item> { keys.iter().filter_map(|k| find(k)).take(12).collect() };
        let codes_of = |sql: &str, id: i64| -> R<Vec<String>> {
            let mut st = db.prepare(sql)?;
            let v = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok(v)
        };
        let mut v = json!({ "item": item });
        if let Some(c) = &c {
            let mut st = db.prepare("SELECT n, note, created FROM versions WHERE creation = ?1 AND state IN ('ok', 'waiting') AND n <= ?2 ORDER BY n DESC LIMIT 5")?;
            let news: Vec<Value> = st.query_map(params![c.id, c.latest], |r| Ok(json!({ "version": r.get::<_, i64>(0)?, "note": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)? })))?.collect::<Result<_, _>>()?;
            v["news"] = json!(news);
            v["license"] = json!(c.license);
            v["made_with"] = json!(some(codes_of("SELECT x.code FROM includes i JOIN creations x ON x.id = i.creation WHERE i.world = ?1", c.id)?));
            v["used_by"] = json!(some(codes_of("SELECT x.code FROM includes i JOIN creations x ON x.id = i.world WHERE i.creation = ?1", c.id)?));
            v["remixes"] = json!(some(codes_of("SELECT x.code FROM creations x WHERE x.parent = ?1 AND x.listing = 'listed' ORDER BY x.plays DESC LIMIT 12", c.id)?));
            v["from"] = json!(c.parent.and_then(|p| db::creation(&db, p).ok().flatten()).filter(|p| p.listing == "listed" && (!young || p.all_ages)).map(|p| json!({ "code": p.code, "name": p.name, "by": p.maker })));
            v["chips"] = chips(&db, &key)?;
        }
        let also = {
            let mut st = db.prepare("SELECT other FROM also_played WHERE game = ?1 ORDER BY score DESC LIMIT 24")?;
            let v: Vec<String> = st.query_map([&key], |r| r.get(0))?.collect::<Result<_, _>>()?;
            v
        };
        v["also"] = json!(some(also));
        if let Some(me) = me {
            let vote: Option<i64> = db.query_row("SELECT up FROM votes WHERE account = ?1 AND game = ?2", params![me.user_id, key], |r| r.get(0)).optional()?;
            let favorite: bool = c.as_ref().map(|c| db.prepare("SELECT 1 FROM stars WHERE user_id = ?1 AND creation = ?2").and_then(|mut s| s.exists(params![me.user_id, c.id]))).transpose()?.unwrap_or(false);
            v["me"] = json!({
                "vote": vote.map(|x| x == 1), "favorite": favorite, "played": self.played_it(&db, me, &key)?.0,
                "mine": c.as_ref().is_some_and(|c| c.owner == me.user_id),
                // absent when it isn't anyone's to follow
                "following": c.as_ref().map(|c| crate::follows::on_page(&db, me, &c.owner)).transpose()?.flatten(),
            });
        }
        Ok(v)
    }

    /// What was shown, opened and played from each row: counts only, never
    /// who. `seen` is how a game says it, once a visit.
    pub fn saw(&self, seen: &[Saw]) -> R<()> {
        let db = self.db();
        let day = now() / DAY;
        for s in seen.iter().take(200) {
            let (key, row): (String, String) = (key_of(&s.key), s.row.chars().filter(|c| c.is_ascii_alphanumeric() || ":-_".contains(*c)).take(40).collect());
            if key.is_empty() || key.len() > 40 {
                continue;
            }
            db.execute(
                "INSERT INTO row_stats (game, in_row, day, shown, opened, played) SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE ?1 LIKE '%:%' OR EXISTS (SELECT 1 FROM creations WHERE code = ?1)
                 ON CONFLICT (game, in_row, day) DO UPDATE SET shown = row_stats.shown + excluded.shown, opened = row_stats.opened + excluded.opened, played = row_stats.played + excluded.played",
                params![key, row, day, s.shown.clamp(0, 3), s.opened.clamp(0, 3), s.played.clamp(0, 3)],
            )?;
        }
        Ok(())
    }

    /// Staff put a row together, change it, or (with no items) take it away.
    pub fn set_shelf(&self, moderator: &Account, s: &Shelf) -> R<()> {
        if !moderator.moderator {
            return fail(403, "only moderators can do that");
        }
        let slug = crate::market::slug(if s.slug.is_empty() { &s.title } else { &s.slug });
        let db = self.db();
        let keys = s.keys();
        if keys.is_empty() {
            db.execute("DELETE FROM shelves WHERE slug = ?1", [&slug])?;
        } else {
            if s.title.trim().is_empty() || s.title.chars().count() > 40 {
                return fail(400, "a row's title is 1 to 40 letters");
            }
            for k in &keys {
                let ok = match k.split_once(':') {
                    Some((_, b)) => !b.is_empty(),
                    None => db::creation_by_code(&db, k)?.is_some_and(|c| c.listing == "listed"),
                };
                if !ok {
                    return fail(400, format!("{k} isn't something on the market"));
                }
            }
            let tab = if s.tab == "make" { "make" } else { "play" };
            db.execute(
                "INSERT INTO shelves (slug, title, about, items, tab, starts, ends, place) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT (slug) DO UPDATE SET title = excluded.title, about = excluded.about, items = excluded.items, tab = excluded.tab, starts = excluded.starts, ends = excluded.ends, place = excluded.place",
                params![slug, s.title.trim(), s.about.trim(), keys.join(" "), tab, s.starts, s.ends, s.place],
            )?;
        }
        db::log(&db, &moderator.user_id, "shelf", &slug, &keys.join(" "));
        drop(db);
        self.discover_again();
        Ok(())
    }

    /// Staff change a holiday's dates for one year; `None` puts the usual back.
    pub fn set_holiday(&self, moderator: &Account, theme: &str, year: i64, dates: Option<(i64, i64)>) -> R<()> {
        if !moderator.moderator {
            return fail(403, "only moderators can do that");
        }
        if !potluck_catalog::theme(theme).is_some_and(|t| t.1 == Sort::Holiday) {
            return fail(404, "that isn't a holiday on the list");
        }
        let db = self.db();
        match dates {
            Some((a, b)) if a < b && b - a <= 120 * DAY => db.execute("INSERT INTO holidays (theme, year, starts, ends) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (theme, year) DO UPDATE SET starts = excluded.starts, ends = excluded.ends", params![theme, year, a, b])?,
            Some(_) => return fail(400, "it ends after it starts, within 120 days"),
            None => db.execute("DELETE FROM holidays WHERE theme = ?1 AND year = ?2", params![theme, year])?,
        };
        db::log(&db, &moderator.user_id, "holiday", theme, &year.to_string());
        drop(db);
        self.discover_again();
        Ok(())
    }
}

/// "Creatures", "Blocks".
pub fn kind_title(kind: &str) -> String {
    match kind {
        "hud" => "Screens".into(),
        k => {
            let mut s: String = k.to_string();
            if let Some(c) = s.get_mut(0..1) {
                c.make_ascii_uppercase();
            }
            if s.ends_with('s') { s } else { s + "s" }
        }
    }
}

/// What to narrow a search to.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Look {
    pub q: String,
    /// "play", "make" or both.
    pub tab: String,
    /// One kind or a few ("item,food,tool"); "round" is any game with rounds.
    pub kind: String,
    pub genre: String,
    pub theme: String,
    /// How many are playing: things that take that many.
    pub players: i64,
    pub pad: bool,
    /// Only what's checked for all ages.
    pub ages: bool,
    pub by: String,
    /// Only these, by their keys: where friends are, as a game that knows asks.
    pub keys: String,
    pub sort: String,
    pub after: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Saw {
    pub key: String,
    pub row: String,
    pub shown: i64,
    pub opened: i64,
    pub played: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub slug: String,
    pub title: String,
    pub about: String,
    pub items: String,
    pub tab: String,
    pub starts: i64,
    pub ends: i64,
    pub place: i64,
}

impl Shelf {
    fn on(&self, t: i64) -> bool {
        self.starts <= t && (self.ends == 0 || t < self.ends)
    }

    pub fn keys(&self) -> Vec<String> {
        let mut k: Vec<String> = vec![];
        for s in self.items.split([' ', ',', '\n', '\r']).map(key_of).filter(|s| !s.is_empty()) {
            if !k.contains(&s) && k.len() < ROW_MOST {
                k.push(s);
            }
        }
        k
    }
}

pub fn shelves(db: &Connection) -> R<Vec<Shelf>> {
    let mut st = db.prepare("SELECT slug, title, about, items, tab, starts, ends, place FROM shelves ORDER BY place, title")?;
    let list = st.query_map([], |r| Ok(Shelf { slug: r.get(0)?, title: r.get(1)?, about: r.get(2)?, items: r.get(3)?, tab: r.get(4)?, starts: r.get(5)?, ends: r.get(6)?, place: r.get(7)? }))?.collect::<Result<_, _>>()?;
    Ok(list)
}

/// Short things players say about a game, from a list, counted for its maker.
pub const CHIPS: &[(&str, &str)] = &[("friends", "Fun with friends"), ("kids", "Good for kids"), ("maps", "Great maps"), ("funny", "Made me laugh"), ("hard", "A real challenge"), ("pretty", "Looks beautiful"), ("clever", "Clever idea"), ("confusing", "Hard to follow")];

fn chips(db: &Connection, key: &str) -> R<Value> {
    let n = counts(db, "SELECT chip, COUNT(*) FROM vote_chips WHERE game = ?1 GROUP BY chip", &[&key])?;
    let m: BTreeMap<&str, i64> = CHIPS.iter().filter_map(|c| n.get(c.0).map(|n| (c.0, *n))).collect();
    Ok(json!(m))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::groups::tests::{account, app};

    /// A listed game with its version looked at (for all ages or not).
    pub(crate) fn game(app: &App, code: &str, all_ages: bool, days_old: i64, genres: &str, themes: &str) -> i64 {
        let db = app.db();
        let at = now() - days_old * DAY;
        let id: i64 = db
            .query_row(
                "INSERT INTO creations (code, owner, slug, name, kind, about, licence, visibility, listing, latest, stars, created, updated, minigame, genres, themes, players_min, players_max, listed_at) VALUES (?1, 'ada', ?1, ?1, 'game', '', 'CC0-1.0', 'everyone', 'listed', 1, 0, ?2, ?2, 1, ?3, ?4, 2, 8, ?2) RETURNING id",
                params![code, at, genres, themes],
                |r| r.get(0),
            )
            .unwrap();
        db.execute("INSERT INTO versions (creation, n, git_commit, manifest, signature, size, checks, state, note, created, all_ages) VALUES (?1, 1, '', '', '', 1, '[]', 'ok', '', ?2, ?3)", params![id, at, all_ages as i64]).unwrap();
        id
    }

    pub(crate) fn played(app: &App, key: &str, who: &str, days_ago: i64, secs: i64) {
        app.db().execute("INSERT INTO play_time (game, who, day, seconds) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING", params![key, who, now() / DAY - days_ago, secs]).unwrap();
    }

    #[test]
    fn holidays_fall_on_their_days() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2026, 12, 25), 20_812);
        assert_eq!(calendar::day_of("thanksgiving", 2026), Some(days(2026, 11, 26)));
        assert_eq!(calendar::day_of("thanksgiving", 2027), Some(days(2027, 11, 25)));
        assert_eq!(calendar::day_of("easter", 2027), Some(days(2027, 3, 28)));
        assert_eq!(calendar::day_of("easter", 2030), Some(days(2030, 4, 21)));
        assert_eq!(year_of(days(2026, 12, 31) * DAY + 5), 2026);
        assert_eq!(year_of(days(2027, 1, 1) * DAY), 2027);
        let (app, dir) = app();
        let db = app.db();
        let on = |y, m, d| holidays_on(&db, days(y, m, d) * DAY).unwrap().into_iter().map(|h| h.theme).collect::<Vec<_>>();
        assert_eq!(on(2026, 12, 22), vec!["christmas"]);
        assert!(on(2027, 1, 4).contains(&"christmas".to_string()), "it runs past the end of its year");
        assert_eq!(on(2026, 10, 20), vec!["halloween"]);
        assert!(on(2026, 8, 10).is_empty());
        drop(db);
        // staff move one, for that year only
        let mo = account(&app, "mo", true);
        app.set_holiday(&mo, "halloween", 2027, Some((days(2027, 8, 1) * DAY, days(2027, 9, 1) * DAY))).unwrap();
        let db = app.db();
        assert_eq!(holidays_on(&db, days(2027, 8, 10) * DAY).unwrap()[0].theme, "halloween");
        assert!(holidays_on(&db, days(2027, 10, 30) * DAY).unwrap().iter().all(|h| h.theme != "halloween"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn new_games_have_an_edge_and_loved_old_ones_still_trend() {
        // the plan's own examples (docs/market-discovery.md, section 5)
        let e = |up: f64, votes, week, favorites, players, remixes, age| score(&Earned { up, votes, week, players, back: 0.4, favorites, remixes, age, since_update: 100.0 });
        let classic = e(950.0, 1000.0, 900.0, 900.0, 3000.0, 120.0, 400.0);
        let fresh = e(85.0, 100.0, 300.0, 60.0, 300.0, 2.0, 5.0);
        let quiet_classic = e(950.0, 1000.0, 300.0, 900.0, 3000.0, 120.0, 400.0);
        let fair = e(550.0, 1000.0, 300.0, 60.0, 3000.0, 3.0, 400.0);
        let poor = e(30.0, 100.0, 300.0, 6.0, 300.0, 0.0, 5.0);
        assert!(classic > fresh && fresh > quiet_classic && quiet_classic > fair && fair > poor, "{classic} {fresh} {quiet_classic} {fair} {poor}");
        assert!(wilson(3.0, 3.0) < wilson(900.0, 1000.0), "three of three isn't better than nine hundred of a thousand");
        // a handful of players who all favorite it don't top a real crowd
        assert!(e(4.0, 4.0, 4.0, 3.0, 4.0, 0.0, 5.0) < fair);
    }

    #[test]
    fn a_thumb_counts_after_five_minutes_on_a_measured_server() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        let id = game(&app, "RUNNER", true, 40, " racing ", "");
        let people: Vec<Account> = (0..8).map(|n| account(&app, &format!("p{n}"), false)).collect();
        assert_eq!(app.vote(&people[0], "runner", Some(true), &[]).unwrap_err().status, 403, "play it first");
        assert_eq!(app.vote(&ada, "RUNNER", Some(true), &[]).unwrap_err().status, 403, "not your own");
        // five play it where it's measured, one at home, all with something to say
        for p in &people[..5] {
            played(&app, "RUNNER", &p.user_id, 1, 400);
        }
        app.db().execute("INSERT INTO plays (creation, who, day) VALUES (?1, 'p5', ?2)", params![id, now() / DAY]).unwrap();
        for (n, p) in people[..6].iter().enumerate() {
            app.vote(p, "RUNNER", Some(n != 0), &["funny".into(), "rude words".into()]).unwrap();
        }
        rank(&app.db()).unwrap();
        let live = Now::default();
        let page = app.discover(true, "play", &live).unwrap();
        let it = page.rows.iter().flat_map(|r| &r.items).find(|i| i.key == "RUNNER").unwrap().clone();
        assert_eq!(it.liked, Some(80), "four of the five measured; the one at home doesn't move it");
        let t = app.thing(Some(&people[0]), false, "RUN-NER", &live).unwrap();
        assert_eq!(t["me"]["vote"], false);
        assert_eq!(t["chips"], json!({ "funny": 6 }), "only words from the list");
        // changing their mind, and taking it back
        app.vote(&people[0], "RUNNER", None, &[]).unwrap();
        rank(&app.db()).unwrap();
        app.discover_again();
        let page = app.discover(true, "play", &live).unwrap();
        assert_eq!(page.rows[0].items[0].liked, None, "four thumbs aren't enough to say");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn discover_grows_rows_as_there_is_more_to_play() {
        let (app, dir) = app();
        account(&app, "ada", false);
        game(&app, "OLDER", false, 100, " versus ", "");
        for n in 0..6 {
            game(&app, &format!("PARTY{n}"), true, 100 - n, " party ", " cozy ");
        }
        let live = Now {
            pools: vec![json!({ "id": "bedwars", "name": "Bed Wars", "about": "", "code": "", "base": "bedwars", "all_ages": true, "state": "open", "players": 7, "address": "wss://x", "world": "bedwars" })],
            worlds: vec![json!({ "id": "greenfall", "name": "Greenfall", "about": "", "all_ages": false, "state": "open", "players": 3, "max": 40, "address": "wss://x" })],
        };
        let page = app.discover(false, "play", &live).unwrap();
        let ids: Vec<&str> = page.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["official", "all"], "one grid while there's little");
        assert_eq!(page.rows[0].items.len(), 2);
        assert_eq!((page.rows[0].items[0].key.as_str(), page.rows[0].items[0].playing), ("base:bedwars", 7));
        assert!(page.genres.iter().any(|g| g.0 == "party") && page.themes.iter().any(|t| t.0 == "cozy"));
        // a younger player sees neither the older game nor the world that isn't for all ages
        let kid = app.discover(true, "play", &live).unwrap();
        let keys: Vec<&str> = kid.rows.iter().flat_map(|r| &r.items).map(|i| i.key.as_str()).collect();
        assert!(!keys.contains(&"OLDER") && !keys.contains(&"world:greenfall") && keys.contains(&"PARTY1"), "{keys:?}");
        assert_eq!(app.thing(None, true, "OLDER", &live).unwrap_err().status, 404);
        // a crowd of them: rows, and nothing twice
        for n in 0..40 {
            game(&app, &format!("NEW{n}"), true, n % 20, if n % 2 == 0 { " puzzle " } else { " coop " }, "");
        }
        let mo = account(&app, "mo", true);
        app.set_shelf(&mo, &Shelf { title: "Cozy evenings".into(), items: "party1, PARTY2 party1".into(), ..Default::default() }).unwrap();
        assert!(app.set_shelf(&mo, &Shelf { title: "Nope".into(), items: "NOTHERE".into(), ..Default::default() }).is_err());
        played(&app, "PARTY3", "ada", 0, 900);
        rank(&app.db()).unwrap();
        app.discover_again();
        let page = app.discover(false, "play", &live).unwrap();
        let ids: Vec<&str> = page.rows.iter().map(|r| r.id.as_str()).collect();
        assert!(ids.starts_with(&["official", "shelf:cozy-evenings"]) && ids.contains(&"new"), "{ids:?}");
        let keys: Vec<&str> = page.rows.iter().flat_map(|r| &r.items).map(|i| i.key.as_str()).collect();
        assert_eq!(keys.len(), keys.iter().collect::<HashSet<_>>().len(), "nothing's shown twice");
        // who's been shown least comes first in New
        let first = page.rows.iter().find(|r| r.id == "new").unwrap().items[0].key.clone();
        app.saw(&[Saw { key: first.clone(), row: "new".into(), shown: 1, ..Default::default() }, Saw { key: "MADEUP".into(), row: "new".into(), shown: 1, ..Default::default() }]).unwrap();
        app.discover_again();
        let page = app.discover(false, "play", &live).unwrap();
        assert_ne!(page.rows.iter().find(|r| r.id == "new").unwrap().items[0].key, first);
        assert_eq!(app.db().query_row("SELECT COUNT(*) FROM row_stats", (), |r| r.get::<_, i64>(0)).unwrap(), 1, "only things that exist are counted");
        // looking: by a genre's name, by how many are playing, and paged
        let look = |q: Look| app.look(false, &q, &live).unwrap();
        let (found, more) = look(Look { q: "puzzle".into(), tab: "play".into(), ..Default::default() });
        assert_eq!((found.len(), more), (20, false));
        assert_eq!(look(Look { q: "bed wars".into(), ..Default::default() }).0[0].key, "base:bedwars");
        assert!(look(Look { players: 20, tab: "play".into(), ..Default::default() }).0.iter().all(|i| i.official));
        assert!(look(Look { tab: "play".into(), ..Default::default() }).1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_holidays_games_come_up_in_its_days_and_take_turns() {
        let (app, dir) = app();
        account(&app, "ada", false);
        let mo = account(&app, "mo", true);
        for n in 0..3 {
            game(&app, &format!("PUMPKIN{n}"), true, 400, " party ", " halloween ");
        }
        let live = Now::default();
        let t = now();
        app.set_holiday(&mo, "halloween", year_of(t), Some((t - DAY, t + 5 * DAY))).unwrap();
        // in case it's a day when another holiday's on as well
        let row = |p: &Page| p.rows.iter().find(|r| r.id == "holiday:halloween").map(|r| r.items.iter().map(|i| (i.key.clone(), i.badge.clone())).collect::<Vec<_>>());
        let first = row(&app.discover(true, "play", &live).unwrap()).expect("its row");
        assert_eq!(first.len(), 3);
        assert_eq!(first[0].1, "halloween");
        app.saw(&[Saw { key: first[0].0.clone(), row: "holiday:halloween".into(), shown: 3, ..Default::default() }]).unwrap();
        app.discover_again();
        assert_eq!(row(&app.discover(true, "play", &live).unwrap()).unwrap()[2].0, first[0].0, "the one shown goes to the back");
        app.set_holiday(&mo, "halloween", year_of(t), Some((t - 9 * DAY, t - DAY))).unwrap();
        assert!(row(&app.discover(true, "play", &live).unwrap()).is_none(), "and they're ordinary games again after");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn people_who_played_one_also_play_the_other() {
        let (app, dir) = app();
        account(&app, "ada", false);
        for g in ["AAA", "BBB", "CCC"] {
            game(&app, g, true, 50, "", "");
        }
        for n in 0..4 {
            let p = account(&app, &format!("p{n}"), false);
            played(&app, "AAA", &p.user_id, 0, 400);
            played(&app, "BBB", &p.user_id, 1, 400);
            if n < 2 {
                played(&app, "CCC", &p.user_id, 0, 400);
            }
        }
        nightly(&app.db()).unwrap();
        let t = app.thing(None, true, "AAA", &Now::default()).unwrap();
        let also: Vec<&str> = t["also"].as_array().unwrap().iter().filter_map(|i| i["key"].as_str()).collect();
        assert_eq!(also, vec!["BBB"], "two people aren't enough to say");
        assert_eq!(plays("game = \"AB2-CD3@4\""), Some("AB2CD3".into()));
        assert_eq!(plays("base_only = [\"skywars\"]\ngroup = \"sky\""), Some("base:skywars".into()));
        assert_eq!(plays("id = \"greenfall\""), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
