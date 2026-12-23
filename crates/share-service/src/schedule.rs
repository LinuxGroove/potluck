//! The mini game schedule (docs/minigame-schedule.md): which of the fleet's
//! mini games are open when. Staff plan slots (one game, from a time) and
//! rotations (some of a list of games at a time, moving on every few hours)
//! in the console; `run_schedule` turns the plan into `drain` and `open`
//! actions for the nodes; `public_schedule` is what players and the website
//! may read, with mystery entries shown as "???" until they open.
//!
//! The picks are plain functions of the entries and a time (`live_at`,
//! `upcoming`), so tests need no database. All times are UTC seconds.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::now;
use crate::fleet::Fleet;
use crate::market::{fail, Fail, R};

/// Games open at once when staff haven't said.
pub const DEFAULT_CAP: usize = 3;
/// Fewest seconds a rotation step lasts, and most.
pub const MIN_STEP: i64 = 3600;
pub const MAX_STEP: i64 = 90 * 86400;
/// How far ahead the public schedule looks, by default and at most.
pub const DAYS: i64 = 7;
pub const MAX_DAYS: i64 = 30;
/// Most rows the public schedule lists.
pub const MAX_UPCOMING: usize = 60;
/// How long before a game closes its players are told, in seconds.
const WARN_BEFORE: i64 = 600;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Slot,
    Rotation,
}

/// One planned thing. `ends` of 0 means it has no end.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    #[serde(default)]
    pub id: i64,
    pub kind: Kind,
    pub games: Vec<String>,
    pub starts: i64,
    #[serde(default)]
    pub ends: i64,
    /// A rotation's step, in seconds.
    #[serde(default)]
    pub every: i64,
    /// How many of a rotation's games are open at a time.
    #[serde(default = "one")]
    pub live: usize,
    #[serde(default)]
    pub mystery: bool,
    #[serde(default)]
    pub title: String,
    /// What a mystery says in place of the game, if staff wrote anything.
    #[serde(default)]
    pub hint: String,
}

fn one() -> usize {
    1
}

impl Entry {
    fn open_at(&self, t: i64) -> bool {
        t >= self.starts && (self.ends == 0 || t < self.ends)
    }

    /// The games open at `t`, and the span of the step they are open for
    /// (its end is None for a slot that never ends).
    pub fn picks(&self, t: i64) -> Option<(Vec<String>, i64, Option<i64>)> {
        if !self.open_at(t) || self.games.is_empty() {
            return None;
        }
        let end = |to: i64| if self.ends == 0 { Some(to) } else { Some(to.min(self.ends)) };
        match self.kind {
            Kind::Slot => Some((self.games.clone(), self.starts, (self.ends != 0).then_some(self.ends))),
            Kind::Rotation => {
                let every = self.every.max(MIN_STEP);
                let step = (t - self.starts) / every;
                Some((self.step_games(step), self.starts + step * every, end(self.starts + (step + 1) * every)))
            }
        }
    }

    /// A rotation's games for one step: `live` of them, moving on by `live`.
    fn step_games(&self, step: i64) -> Vec<String> {
        let n = self.games.len() as i64;
        let live = (self.live.max(1) as i64).min(n);
        (0..live).map(|i| self.games[((step * live + i) % n) as usize].clone()).collect()
    }
}

/// The games open at `t`, each with the entry that opened it: slots first,
/// then rotations, each oldest first, a game once, and no more than `cap`.
pub fn live_at(entries: &[Entry], t: i64, cap: usize) -> Vec<(String, i64)> {
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by_key(|e| (e.kind == Kind::Rotation, e.id));
    let mut out: Vec<(String, i64)> = vec![];
    for e in sorted {
        if let Some((games, _, _)) = e.picks(t) {
            for g in games {
                if out.len() < cap && !out.iter().any(|(o, _)| *o == g) {
                    out.push((g, e.id));
                }
            }
        }
    }
    out
}

/// A game on the plan from some time: one row of the upcoming list.
#[derive(Debug, PartialEq)]
pub struct Coming {
    pub starts: i64,
    pub ends: Option<i64>,
    pub game: String,
    pub entry: i64,
}

/// What opens after `from` and by `to`: a slot's start, and each of a
/// rotation's steps that starts in the span.
pub fn upcoming(entries: &[Entry], from: i64, to: i64) -> Vec<Coming> {
    let mut out = vec![];
    for e in entries {
        match e.kind {
            Kind::Slot => {
                if e.starts > from && e.starts <= to && !e.games.is_empty() {
                    out.push(Coming { starts: e.starts, ends: (e.ends != 0).then_some(e.ends), game: e.games[0].clone(), entry: e.id });
                }
            }
            Kind::Rotation => {
                let every = e.every.max(MIN_STEP);
                // the first step boundary after `from`
                let first = if from < e.starts { 0 } else { (from - e.starts) / every + 1 };
                let mut step = first;
                loop {
                    let at = e.starts + step * every;
                    if at > to || (e.ends != 0 && at >= e.ends) {
                        break;
                    }
                    let end = if e.ends == 0 { at + every } else { (at + every).min(e.ends) };
                    for g in e.step_games(step) {
                        out.push(Coming { starts: at, ends: Some(end), game: g, entry: e.id });
                    }
                    step += 1;
                    if out.len() > 2000 {
                        break;
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.starts.cmp(&b.starts).then_with(|| a.game.cmp(&b.game)));
    out
}

// ---------- times ----------

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// A time as a browser's `datetime-local` field writes it
/// (`2026-12-25T18:30`) in a zone `tz` minutes behind UTC (what
/// JavaScript's `getTimezoneOffset` says: UTC = local + tz), as UTC seconds.
pub fn parse_local(s: &str, tz: i64) -> Option<i64> {
    let (date, time) = s.trim().split_once('T').or_else(|| s.trim().split_once(' '))?;
    let mut d = date.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|n| n.parse::<i64>().ok());
    let (h, min) = (t.next()??, t.next()??);
    if d.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(0..24).contains(&h) || !(0..60).contains(&min) || !(1970..=2200).contains(&y) || !(-900..=900).contains(&tz) {
        return None;
    }
    Some(days_from_civil(y, m, day) * 86400 + h * 3600 + min * 60 + tz * 60)
}

/// RFC 3339, in UTC.
pub fn iso(t: i64) -> String {
    let u = crate::console::utc(t);
    // "2026-12-20 04:00 UTC" -> "2026-12-20T04:00:00Z"
    format!("{}T{}:00Z", &u[..10], &u[11..16])
}

// ---------- the fleet's side ----------

/// A mini game the fleet knows: a pool's group, or a world that says it is
/// one, with the copies that carry it.
#[derive(Debug, Clone)]
pub struct Game {
    pub game: String,
    pub name: String,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone)]
pub struct Member {
    pub id: String,
    pub state: String,
    pub draining: bool,
}

/// Which games are held to the plan: `schedule` follows it, `off` stays
/// closed, `always` ignores it.
pub fn mode_ok(m: &str) -> bool {
    matches!(m, "schedule" | "off" | "always")
}

/// A name for a game with no world to take one from.
fn title_of(game: &str) -> String {
    game.split(['-', '_']).filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
}

impl Fleet {
    /// The mini games, by id.
    pub async fn games(&self) -> R<BTreeMap<String, Game>> {
        let c = self.pool.get().await?;
        let rows = c.query("SELECT id, name, state, tbl, status FROM fleet_worlds WHERE NOT removed AND id <> 'lobby' ORDER BY id", &[]).await?;
        let mut out: BTreeMap<String, Game> = BTreeMap::new();
        for r in rows {
            let tbl: String = r.get(3);
            let t: toml::Table = toml::from_str(&tbl).unwrap_or_default();
            if t.get("arcade").and_then(|v| v.as_bool()) == Some(true) {
                continue;
            }
            let group = t.get("group").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let is_game = t.get("game").and_then(|v| v.as_bool()).unwrap_or(false);
            let key = if !group.is_empty() {
                group
            } else if is_game {
                r.get::<_, String>(0)
            } else {
                continue;
            };
            let status: Value = r.get(4);
            let name: String = r.get(1);
            let g = out.entry(key.clone()).or_insert_with(|| Game { game: key.clone(), name: if name.is_empty() { title_of(&key) } else { name }, members: vec![] });
            g.members.push(Member { id: r.get(0), state: r.get(2), draining: status["draining"].as_bool().unwrap_or(false) });
        }
        // a game defined in the catalog is known before any copy runs, so the
        // plan can name it and the deploy can come first
        for (id, _, name, _) in self.defs().await? {
            out.entry(id.clone()).or_insert_with(|| Game { game: id.clone(), name: if name.is_empty() { title_of(&id) } else { name }, members: vec![] });
        }
        Ok(out)
    }

    pub async fn entries(&self) -> R<Vec<Entry>> {
        self.entries_at(now()).await
    }

    /// What's still planned at `t`: not cancelled, not over.
    pub async fn entries_at(&self, t: i64) -> R<Vec<Entry>> {
        let c = self.pool.get().await?;
        let rows = c
            .query(
                "SELECT id, kind, games, starts, ends, every_secs, live, mystery, title, hint FROM fleet_schedule
                 WHERE NOT cancelled AND (ends = 0 OR ends > $1) ORDER BY id",
                &[&t],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| Entry {
                id: r.get(0),
                kind: if r.get::<_, String>(1) == "rotation" { Kind::Rotation } else { Kind::Slot },
                games: serde_json::from_value(r.get::<_, Value>(2)).unwrap_or_default(),
                starts: r.get(3),
                ends: r.get(4),
                every: r.get(5),
                live: r.get::<_, i32>(6).max(1) as usize,
                mystery: r.get(7),
                title: r.get(8),
                hint: r.get(9),
            })
            .collect())
    }

    pub async fn max_live(&self) -> R<usize> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT value FROM fleet_settings WHERE key = 'max_live'", &[]).await?.and_then(|r| r.get::<_, String>(0).parse().ok()).unwrap_or(DEFAULT_CAP))
    }

    pub async fn set_max_live(&self, n: usize) -> R<()> {
        if !(1..=20).contains(&n) {
            return fail(400, "open games at once: 1 to 20");
        }
        let c = self.pool.get().await?;
        c.execute("INSERT INTO fleet_settings (key, value) VALUES ('max_live', $1) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value", &[&n.to_string()]).await?;
        Ok(())
    }

    /// Games and their modes: (mode, applied, since).
    pub async fn game_modes(&self) -> R<BTreeMap<String, (String, String, i64)>> {
        let c = self.pool.get().await?;
        Ok(c.query("SELECT game, mode, applied, since FROM fleet_games", &[]).await?.iter().map(|r| (r.get(0), (r.get(1), r.get(2), r.get(3)))).collect())
    }

    /// Checks an entry against the games the fleet knows, and keeps it. A
    /// game named in it follows the plan from now on.
    pub async fn add_entry(&self, e: &Entry, by: &str) -> R<i64> {
        self.check_entry(e).await?;
        let t = now();
        let c = self.pool.get().await?;
        let kind = if e.kind == Kind::Rotation { "rotation" } else { "slot" };
        let r = c
            .query_one(
                "INSERT INTO fleet_schedule (kind, games, starts, ends, every_secs, live, mystery, title, hint, by_staff, created)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING id",
                &[&kind, &json!(e.games), &e.starts, &e.ends, &e.every, &(e.live as i32), &e.mystery, &e.title.trim(), &e.hint.trim(), &by, &t],
            )
            .await?;
        for g in &e.games {
            c.execute("INSERT INTO fleet_games (game, mode) VALUES ($1,'schedule') ON CONFLICT (game) DO UPDATE SET mode = 'schedule' WHERE fleet_games.mode = 'always'", &[g]).await?;
        }
        drop(c);
        self.run_schedule().await?;
        Ok(r.get(0))
    }

    pub async fn check_entry(&self, e: &Entry) -> R<()> {
        let known = self.games().await?;
        if e.games.is_empty() {
            return fail(400, "pick a game");
        }
        for g in &e.games {
            if !known.contains_key(g) {
                return fail(400, format!("the fleet has no mini game {g:?}"));
            }
        }
        let distinct: BTreeSet<&String> = e.games.iter().collect();
        if distinct.len() != e.games.len() {
            return fail(400, "a game is listed twice");
        }
        if e.ends != 0 && e.ends <= e.starts {
            return fail(400, "it has to end after it starts");
        }
        if e.title.chars().count() > 60 || e.hint.chars().count() > 140 {
            return fail(400, "the title is 60 letters at most and the hint 140");
        }
        match e.kind {
            Kind::Slot if e.games.len() != 1 => fail(400, "a slot is one game; use a rotation for several"),
            Kind::Rotation if e.games.len() < 2 => fail(400, "a rotation needs at least two games"),
            Kind::Rotation if !(MIN_STEP..=MAX_STEP).contains(&e.every) => fail(400, "a rotation's step is 1 hour to 90 days"),
            Kind::Rotation if e.live == 0 || e.live >= e.games.len() => fail(400, "a rotation opens at least one game and fewer than all of them"),
            _ => Ok(()),
        }
    }

    pub async fn cancel_entry(&self, id: i64) -> R<()> {
        let c = self.pool.get().await?;
        c.execute("UPDATE fleet_schedule SET cancelled = true WHERE id = $1", &[&id]).await?;
        drop(c);
        self.run_schedule().await
    }

    /// `schedule` follows the plan, `off` keeps a game closed, `always`
    /// lets it run as it always did.
    pub async fn set_game_mode(&self, game: &str, mode: &str) -> R<()> {
        if !mode_ok(mode) {
            return fail(400, "a game follows the schedule, stays off or is always on");
        }
        if !self.games().await?.contains_key(game) {
            return fail(404, format!("the fleet has no mini game {game:?}"));
        }
        let c = self.pool.get().await?;
        c.execute("INSERT INTO fleet_games (game, mode) VALUES ($1,$2) ON CONFLICT (game) DO UPDATE SET mode = EXCLUDED.mode", &[&game, &mode]).await?;
        drop(c);
        self.run_schedule().await
    }

    /// Games closed by the plan: their copies have no gate and no row on
    /// the Servers page.
    pub async fn closed_games(&self) -> R<BTreeSet<String>> {
        let c = self.pool.get().await?;
        Ok(c.query("SELECT game FROM fleet_games WHERE applied = 'off'", &[]).await?.iter().map(|r| r.get(0)).collect())
    }

    /// The plan, carried out: closes and opens games, tells their players,
    /// and asks again when a node's copies disagree with it. Every pass of
    /// the registry's chores.
    pub async fn run_schedule(&self) -> R<()> {
        self.run_schedule_at(now()).await
    }

    pub async fn run_schedule_at(&self, t: i64) -> R<()> {
        self.run_deploys_at(t).await?;
        let entries = self.entries_at(t).await?;
        let cap = self.max_live().await?;
        let games = self.games().await?;
        let live: BTreeSet<String> = live_at(&entries, t, cap).into_iter().map(|(g, _)| g).collect();
        let soon: BTreeSet<String> = live_at(&entries, t + WARN_BEFORE, cap).into_iter().map(|(g, _)| g).collect();
        let c = self.pool.get().await?;
        let rows = c.query("SELECT game, mode, applied, since, warned, asserted FROM fleet_games", &[]).await?;
        drop(c);
        for r in rows {
            let (game, mode, applied): (String, String, String) = (r.get(0), r.get(1), r.get(2));
            let (warned, asserted): (i64, i64) = (r.get(4), r.get(5));
            let Some(g) = games.get(&game) else { continue };
            let want = match mode.as_str() {
                "always" => "on",
                "off" => "off",
                _ if live.contains(&game) => "on",
                _ => "off",
            };
            if mode == "always" && applied != "off" {
                continue;
            }
            let c = self.pool.get().await?;
            if applied != want {
                let kind = if want == "off" { "drain" } else { "open" };
                for m in &g.members {
                    self.queue(kind, &m.id, "", 0, "", "schedule").await?;
                }
                c.execute("UPDATE fleet_games SET applied = $2, since = $3, asserted = $3 WHERE game = $1", &[&game, &want, &t]).await?;
                if want == "on" {
                    self.queue("broadcast", "lobby", &format!("{} is open now.", g.name), 0, "", "schedule").await?;
                }
                let _ = self.audit("schedule", &format!("{kind} {game}"), "").await;
            } else if t - asserted > 600 {
                // a node that restarted forgets: ask again when its copies don't agree
                let off = want == "off";
                let wrong: Vec<&Member> = g
                    .members
                    .iter()
                    .filter(|m| if off { matches!(m.state.as_str(), "open" | "full" | "waking") && !m.draining } else { m.draining })
                    .collect();
                if !wrong.is_empty() {
                    for m in wrong {
                        self.queue(if off { "drain" } else { "open" }, &m.id, "", 0, "", "schedule").await?;
                    }
                    c.execute("UPDATE fleet_games SET asserted = $2 WHERE game = $1", &[&game, &t]).await?;
                }
            }
            if want == "on" && mode == "schedule" && !soon.contains(&game) && t - warned > 2 * WARN_BEFORE {
                self.queue("broadcast", &game, &format!("{} leaves the rotation in about {} minutes. Rounds under way finish.", g.name, WARN_BEFORE / 60), 0, "", "schedule").await?;
                c.execute("UPDATE fleet_games SET warned = $2 WHERE game = $1", &[&game, &t]).await?;
            }
        }
        Ok(())
    }

    /// What anyone may read: what's open that the plan opened, and what
    /// opens in the next `days`. Mystery rows give the time and a hint,
    /// never the game; a mystery game shows once it's open.
    pub async fn public_schedule(&self, days: i64) -> R<Value> {
        self.public_schedule_at(now(), days).await
    }

    pub async fn public_schedule_at(&self, t: i64, days: i64) -> R<Value> {
        let days = days.clamp(1, MAX_DAYS);
        let entries = self.entries_at(t).await?;
        let cap = self.max_live().await?;
        let games = self.games().await?;
        let modes = self.game_modes().await?;
        let name = |g: &str| games.get(g).map(|g| g.name.clone()).unwrap_or_else(|| title_of(g));
        let by_id: BTreeMap<i64, &Entry> = entries.iter().map(|e| (e.id, e)).collect();
        let live: Vec<Value> = live_at(&entries, t, cap)
            .into_iter()
            .filter(|(g, _)| modes.get(g).is_some_and(|m| m.0 == "schedule"))
            // nothing to open until a copy runs
            .filter(|(g, _)| games.get(g).is_some_and(|g| !g.members.is_empty()))
            .filter_map(|(g, id)| {
                let (_, from, until) = by_id.get(&id)?.picks(t)?;
                Some(json!({ "game": g, "name": name(&g), "since": from, "until": until }))
            })
            .collect();
        let coming: Vec<Value> = upcoming(&entries, t, t + days * 86400)
            .into_iter()
            .take(MAX_UPCOMING)
            .filter_map(|c| {
                let e = by_id.get(&c.entry)?;
                let kind = if e.kind == Kind::Rotation { "rotation" } else { "slot" };
                Some(if e.mystery {
                    // the game, its name and the entry's title stay out of the answer
                    json!({ "starts": c.starts, "ends": c.ends, "kind": kind, "mystery": true, "name": "???", "hint": e.hint })
                } else {
                    json!({ "starts": c.starts, "ends": c.ends, "kind": kind, "mystery": false, "game": c.game, "name": name(&c.game), "title": e.title })
                })
            })
            .collect();
        Ok(json!({ "now": t, "live": live, "upcoming": coming }))
    }
}

// ---------- the console's words ----------

/// What adding or removing an entry would do right now, for the preview.
pub async fn describe(f: &Fleet, what: &str, settings: &str, id: i64) -> R<String> {
    let t = now();
    let cap = f.max_live().await?;
    let mut entries = f.entries().await?;
    let games = f.games().await?;
    let name = |g: &str| games.get(g).map(|g| g.name.clone()).unwrap_or_else(|| title_of(g));
    let people = |g: &str| games.get(g).map(|g| g.members.len()).unwrap_or(0);
    let before: BTreeSet<String> = live_at(&entries, t, cap).into_iter().map(|(g, _)| g).collect();
    let mut said = String::new();
    match what {
        "schedule-add" => {
            let e: Entry = serde_json::from_str(settings).map_err(|e| Fail { status: 400, message: format!("that entry doesn't read: {e}") })?;
            f.check_entry(&e).await?;
            let names: Vec<String> = e.games.iter().map(|g| name(g)).collect();
            let span = if e.ends == 0 { format!("from {}, with no end", crate::console::utc(e.starts)) } else { format!("from {} to {}", crate::console::utc(e.starts), crate::console::utc(e.ends)) };
            said = match e.kind {
                Kind::Slot => format!("Opens {} {span}.", names[0]),
                Kind::Rotation => format!("Rotates {} {span}, {} at a time, a new pick every {} hours.", names.join(", "), e.live, e.every / 3600),
            };
            if e.mystery {
                said += " The public schedule shows it as ???";
                if !e.hint.trim().is_empty() {
                    said += &format!(" with the hint \"{}\"", e.hint.trim());
                }
                said += " until it opens.";
            }
            let mut e = e;
            e.id = i64::MAX;
            entries.push(e);
        }
        "schedule-cancel" => {
            said = "Takes that entry off the plan.".into();
            entries.retain(|e| e.id != id);
        }
        _ => {}
    }
    let after: BTreeSet<String> = live_at(&entries, t, cap).into_iter().map(|(g, _)| g).collect();
    // only games that follow the plan close or open
    let modes = f.game_modes().await?;
    let follows = |g: &String| modes.get(g).is_none_or(|m| m.0 != "always") || what == "schedule-add";
    let closes: Vec<String> = before.difference(&after).filter(|g| follows(g)).map(|g| format!("{} ({} copies)", name(g), people(g))).collect();
    let opens: Vec<String> = after.difference(&before).map(|g| name(g)).collect();
    if !closes.is_empty() {
        said += &format!(" Closes now: {}. Rounds under way finish first, and players waiting in a room are sent back to the Lobby.", closes.join(", "));
    }
    if !opens.is_empty() {
        said += &format!(" Opens now: {}.", opens.join(", "));
    }
    if live_at(&entries, t, usize::MAX).len() > cap {
        said += &format!(" More games are planned at once than the cap of {cap}; slots win over rotations, then the older entry.");
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(id: i64, game: &str, starts: i64, ends: i64) -> Entry {
        Entry { id, kind: Kind::Slot, games: vec![game.into()], starts, ends, every: 0, live: 1, mystery: false, title: String::new(), hint: String::new() }
    }

    fn rotation(id: i64, games: &[&str], starts: i64, every_hours: i64, live: usize) -> Entry {
        Entry { id, kind: Kind::Rotation, games: games.iter().map(|g| g.to_string()).collect(), starts, ends: 0, every: every_hours * 3600, live, mystery: false, title: String::new(), hint: String::new() }
    }

    fn names(v: Vec<(String, i64)>) -> Vec<String> {
        v.into_iter().map(|(g, _)| g).collect()
    }

    #[test]
    fn a_rotation_moves_on_by_its_live_count_and_wraps() {
        let r = rotation(1, &["bed", "sky", "build", "wrangle"], 1000, 12, 2);
        let at = |h: i64| names(live_at(&[r.clone()], 1000 + h * 3600, 9));
        assert_eq!(at(0), ["bed", "sky"]);
        assert_eq!(at(11), ["bed", "sky"]);
        assert_eq!(at(12), ["build", "wrangle"]);
        assert_eq!(at(24), ["bed", "sky"]);
        // three games, two at a time: the picks overlap and wrap
        let r = rotation(1, &["a", "b", "c"], 0, 1, 2);
        assert_eq!(names(live_at(&[r.clone()], 3600, 9)), ["c", "a"]);
        assert_eq!(names(live_at(&[r], 7200, 9)), ["b", "c"]);
        // nothing before it starts, nothing after it ends
        let mut r = rotation(1, &["a", "b"], 1000, 1, 1);
        r.ends = 1000 + 5 * 3600;
        assert!(live_at(&[r.clone()], 999, 9).is_empty());
        assert!(live_at(&[r], 1000 + 5 * 3600, 9).is_empty());
    }

    #[test]
    fn slots_win_the_cap_over_rotations_and_a_game_counts_once() {
        let es = [rotation(1, &["a", "b", "c"], 0, 1, 2), slot(2, "z", 0, 0), slot(3, "a", 0, 0)];
        // slots first (z, a), then the rotation fills what the cap leaves: step 0 is a, b
        assert_eq!(names(live_at(&es, 10, 3)), ["z", "a", "b"]);
        assert_eq!(names(live_at(&es, 10, 2)), ["z", "a"]);
        assert_eq!(live_at(&es, 10, 99).len(), 3);
    }

    #[test]
    fn upcoming_lists_steps_and_openings_and_stops_at_the_end() {
        let r = rotation(1, &["a", "b", "c"], 0, 24, 1);
        let day = 86400;
        // from the middle of step 0: steps 1 and 2 start inside the week's first three days
        let up = upcoming(&[r.clone()], 100, 3 * day);
        assert_eq!(up.iter().map(|c| (c.starts, c.game.as_str())).collect::<Vec<_>>(), [(day, "b"), (2 * day, "c"), (3 * day, "a")]);
        assert_eq!(up[0].ends, Some(2 * day));
        // before it starts, the first step is the first row
        let up = upcoming(&[rotation(1, &["a", "b"], 5 * day, 24, 1)], 0, 6 * day);
        assert_eq!(up.iter().map(|c| (c.starts, c.game.as_str())).collect::<Vec<_>>(), [(5 * day, "a"), (6 * day, "b")]);
        // a rotation with an end cuts its last step short and stops
        let mut r = rotation(1, &["a", "b"], 0, 24, 1);
        r.ends = day + day / 2;
        let up = upcoming(&[r], 0, 10 * day);
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].ends, Some(day + day / 2));
        // slots show only before they start
        let s = slot(2, "z", 500, 0);
        assert_eq!(upcoming(&[s.clone()], 0, 1000).len(), 1);
        assert!(upcoming(&[s], 500, 1000).is_empty());
    }

    #[test]
    fn local_times_become_utc_whatever_the_zone_and_the_season() {
        // UTC itself
        assert_eq!(parse_local("1970-01-02T00:00", 0), Some(86400));
        // New York in winter is UTC-5: JavaScript says 300
        assert_eq!(parse_local("2026-12-25T18:30", 300), parse_local("2026-12-25T23:30", 0));
        // and in summer UTC-4: 240
        assert_eq!(parse_local("2026-07-04T20:00", 240), parse_local("2026-07-05T00:00", 0));
        // east of Greenwich the offset is negative (Berlin in winter, UTC+1)
        assert_eq!(parse_local("2026-12-25T01:00", -60), parse_local("2026-12-25T00:00", 0));
        assert_eq!(iso(parse_local("2026-12-25T23:30", 0).unwrap()), "2026-12-25T23:30:00Z");
        for bad in ["", "2026-13-01T00:00", "2026-12-25", "2026-12-25T25:00", "x-y-zT1:2"] {
            assert_eq!(parse_local(bad, 0), None, "{bad}");
        }
        // a leap day
        assert_eq!(parse_local("2028-03-01T00:00", 0).unwrap() - parse_local("2028-02-28T00:00", 0).unwrap(), 2 * 86400);
    }

    #[test]
    fn a_rotation_steps_by_length_so_daylight_saving_never_moves_it() {
        // 24 hour steps across the US change (2026-03-08): still exactly 86400 s apart
        let r = rotation(1, &["a", "b"], parse_local("2026-03-07T12:00", 300).unwrap(), 24, 1);
        let up = upcoming(&[r], parse_local("2026-03-07T12:00", 300).unwrap(), parse_local("2026-03-10T12:00", 240).unwrap());
        assert!(up.windows(2).all(|w| w[1].starts - w[0].starts == 86400));
    }

    use crate::fleet::{new_token, Beat, BeatWorld};

    fn pool(copies: &[(&str, &str, bool)]) -> Beat {
        Beat {
            key: "k".into(),
            worlds: copies
                .iter()
                .map(|(id, group, draining)| BeatWorld {
                    id: id.to_string(),
                    name: if group.is_empty() { "Lobby".into() } else { format!("{} game", group) },
                    state: "open".into(),
                    address: format!("wss://{id}.example"),
                    max: 8,
                    all_ages: true,
                    status: json!({ "players": 0 }),
                    table: if group.is_empty() { format!("id = \"{id}\"") } else { format!("id = \"{id}\"\ngroup = \"{group}\"") },
                    draining: *draining,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    async fn asked(f: &Fleet) -> Vec<(String, String)> {
        let c = f.pool.get().await.unwrap();
        c.query("SELECT kind, world FROM fleet_actions WHERE by_staff = 'schedule' ORDER BY id", &[]).await.unwrap().iter().map(|r| (r.get(0), r.get(1))).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_day_of_the_schedule_closes_opens_warns_and_hides_mysteries() {
        let dir = std::env::temp_dir().join(format!("potluck-sched-{}", new_token(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = Fleet::open(&crate::testpg::database(), &dir).await.unwrap();
        // earlier tests share the database: start clean
        for q in ["DELETE FROM fleet_schedule", "DELETE FROM fleet_games", "DELETE FROM fleet_actions", "DELETE FROM fleet_worlds", "DELETE FROM fleet_nodes"] {
            f.pool.get().await.unwrap().execute(q, &[]).await.unwrap();
        }
        f.add_node("pot1").await.unwrap();
        f.add_node("pot2").await.unwrap();
        f.heartbeat("pot1", &pool(&[("lobby", "", false)])).await.unwrap();
        let on_pot2 = |bed: bool| pool(&[("bedwars-1", "bedwars", bed), ("bedwars-2", "bedwars", bed), ("skywars-1", "skywars", false)]);
        f.heartbeat("pot2", &on_pot2(false)).await.unwrap();
        let t0 = now();
        // Bed Wars opens now for an hour; Sky Wars is a mystery that opens in two hours
        let bed = Entry { id: 0, kind: Kind::Slot, games: vec!["bedwars".into()], starts: t0 - 10, ends: t0 + 3600, every: 0, live: 1, mystery: false, title: "Opening hour".into(), hint: String::new() };
        let sky = Entry { id: 0, kind: Kind::Slot, games: vec!["skywars".into()], starts: t0 + 7200, ends: 0, every: 0, live: 1, mystery: true, title: "Secret name".into(), hint: "Something is coming to the sky.".into() };
        assert!(f.add_entry(&Entry { games: vec!["nothing".into()], ..bed.clone() }, "ada").await.is_err(), "an unknown game");
        f.add_entry(&bed, "ada").await.unwrap();
        f.add_entry(&sky, "ada").await.unwrap();
        let first = asked(&f).await;
        // Bed Wars opens (both copies), Sky Wars is closed (its one copy), and the Lobby is told
        assert_eq!(first.iter().filter(|a| a.0 == "open").map(|a| a.1.as_str()).collect::<Vec<_>>(), ["bedwars-1", "bedwars-2"]);
        assert_eq!(first.iter().filter(|a| a.0 == "drain").map(|a| a.1.as_str()).collect::<Vec<_>>(), ["skywars-1"]);
        // asking again changes nothing
        f.run_schedule_at(t0 + 30).await.unwrap();
        assert_eq!(asked(&f).await, first);
        // pot1 (the Lobby's node) hears of Bed Wars and not of the closed Sky Wars
        let a = f.heartbeat("pot1", &pool(&[("lobby", "", false)])).await.unwrap();
        let ids: Vec<&str> = a["portals"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"bedwars-1") && !ids.contains(&"skywars-1"), "{ids:?}");
        // the public answer: Bed Wars is open, and Sky Wars is ??? with no game, title or id in it
        let public = f.public_schedule_at(t0 + 60, 7).await.unwrap();
        assert_eq!(public["live"][0]["game"], "bedwars");
        let text = public.to_string();
        assert!(!text.contains("skywars") && !text.contains("Secret") && !text.contains("Sky"), "{text}");
        assert_eq!(public["upcoming"][0]["name"], "???");
        assert_eq!(public["upcoming"][0]["mystery"], true);
        assert_eq!(public["upcoming"][0]["hint"], "Something is coming to the sky.");
        // nine minutes before Bed Wars ends its players are told, once
        f.run_schedule_at(t0 + 3000).await.unwrap();
        f.run_schedule_at(t0 + 3030).await.unwrap();
        let warns = asked(&f).await.into_iter().filter(|a| a.0 == "broadcast" && a.1 == "bedwars").count();
        // one for each node (a group isn't on one node), and none from the second pass
        assert_eq!(warns, 2);
        // at the hour Bed Wars drains and, two hours in, Sky Wars opens and is named
        f.run_schedule_at(t0 + 3700).await.unwrap();
        assert!(asked(&f).await.iter().filter(|a| a.0 == "drain" && a.1.starts_with("bedwars")).count() == 2);
        f.run_schedule_at(t0 + 7300).await.unwrap();
        assert!(asked(&f).await.iter().any(|a| a.0 == "open" && a.1 == "skywars-1"));
        let public = f.public_schedule_at(t0 + 7300, 7).await.unwrap();
        assert_eq!(public["live"][0]["game"], "skywars");
        // a node that restarted says its Bed Wars copies are open again: they're asked again, but not before ten minutes
        f.heartbeat("pot2", &on_pot2(false)).await.unwrap();
        let n = asked(&f).await.len();
        f.run_schedule_at(t0 + 7400).await.unwrap();
        assert_eq!(asked(&f).await.len(), n, "too soon to ask again");
        f.run_schedule_at(t0 + 8000).await.unwrap();
        assert_eq!(asked(&f).await.iter().filter(|a| a.0 == "drain" && a.1.starts_with("bedwars")).count(), 6, "asked again at 7300, when the copies were found open, and at 8000");
        // a game staff set to always on opens whatever the plan says
        f.set_game_mode("bedwars", "always").await.unwrap();
        assert!(asked(&f).await.iter().filter(|a| a.0 == "open" && a.1.starts_with("bedwars")).count() >= 2);
        assert!(f.closed_games().await.unwrap().is_empty() || !f.closed_games().await.unwrap().contains("bedwars"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
