//! What makers get back about what they made, and what they can ask for:
//! how a game is doing, in totals and never who; asking staff to feature it
//! from a day; saying it's happy to be filmed; and the videos about it that
//! staff let on its page. Also what's kept from a holiday: a badge for whoever
//! made something for it, a keepsake for whoever played.
//!
//! And the other side of numbers that matter: votes that look arranged are
//! flagged for a person to see, who can hold a game's votes where they were.

use std::collections::HashMap;

use crate::codes;
use crate::db::{self, now, Account, Creation};
use crate::discover::{self, year_of};
use crate::limits::DAY;
use crate::market::{fail, App, R};
use crate::sql::{params, Connection, OptionalExtension};
use potluck_catalog::{Sort, THEMES};
use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = r#"
-- a maker asks for a week in the Featured row
CREATE TABLE IF NOT EXISTS feature_asks (
    id BIGSERIAL PRIMARY KEY,
    creation BIGINT NOT NULL REFERENCES creations(id),
    why TEXT NOT NULL,
    starts BIGINT NOT NULL,
    ends BIGINT NOT NULL,
    -- 'waiting', 'yes', 'no'
    state TEXT NOT NULL DEFAULT 'waiting',
    reason TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    decided BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS feature_asks_creation ON feature_asks(creation);
-- its maker would like people to film it, and a line on why it's fun to
CREATE TABLE IF NOT EXISTS film_ok (
    creation BIGINT PRIMARY KEY REFERENCES creations(id),
    line TEXT NOT NULL,
    at BIGINT NOT NULL
);
-- videos by people in the video program, on a page once staff saw them
CREATE TABLE IF NOT EXISTS videos (
    id BIGSERIAL PRIMARY KEY,
    creation BIGINT NOT NULL REFERENCES creations(id),
    account TEXT NOT NULL REFERENCES accounts(user_id),
    url TEXT NOT NULL,
    title TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'waiting',
    created BIGINT NOT NULL,
    decided BIGINT NOT NULL DEFAULT 0,
    UNIQUE (creation, url)
);
-- something about a game's votes that a person should look at
CREATE TABLE IF NOT EXISTS vote_flags (
    game TEXT NOT NULL,
    why TEXT NOT NULL,
    detail TEXT NOT NULL,
    at BIGINT NOT NULL,
    -- when staff said it's fine (0: nobody has)
    closed BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (game, why)
);
-- a game whose votes count as they were on a day, till staff let go
CREATE TABLE IF NOT EXISTS vote_holds (
    game TEXT PRIMARY KEY,
    since BIGINT NOT NULL
);
-- 'made' something for a holiday, or 'played' it
CREATE TABLE IF NOT EXISTS keepsakes (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    kind TEXT NOT NULL,
    theme TEXT NOT NULL,
    year BIGINT NOT NULL,
    game TEXT NOT NULL,
    at BIGINT NOT NULL,
    PRIMARY KEY (account, kind, theme, year, game)
);
"#;

/// How long a game is in the Featured row.
const FEATURED_FOR: i64 = 7 * DAY;
/// Shares of players aren't said until there are this many.
const ENOUGH: i64 = 5;
/// Seconds of a holiday game that earn its keepsake.
const KEEPSAKE_AFTER: i64 = 600;

/// How a creation is doing, for its maker.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbers {
    pub code: String,
    pub name: String,
    pub version: i64,
    pub listing: String,
    /// Different players each of the last 28 days, the oldest first.
    pub days: Vec<i64>,
    pub week: i64,
    pub week_before: i64,
    /// Over the last 28 days, where our servers measured it: minutes someone
    /// plays on a day, and of a hundred, how many left within a minute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_at_once: Option<i64>,
    /// Of a hundred, how many came back the next day, and within a week.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back_next_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back_in_a_week: Option<i64>,
    pub rows: Vec<FromRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub liked: Option<i64>,
    pub votes: i64,
    /// What players say, by the words they pick from.
    pub says: Vec<(String, i64)>,
    pub favorites: i64,
    pub favorites_week: i64,
    pub remixes: i64,
    pub worlds: i64,
    /// Reports nobody has settled, by reason.
    pub reports: Vec<(String, i64)>,
    /// Players who came by a video creator's link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_video: Option<i64>,
    /// What it says to people looking for something to film.
    pub film: String,
    pub featured: Option<Featured>,
    /// Jams it could be in and isn't: (slug, theme).
    pub jams: Vec<(String, String)>,
    /// What stands out, in plain words.
    pub notes: Vec<String>,
}

/// How often it was shown in a row, its page opened from there, and played.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FromRow {
    pub row: String,
    pub title: String,
    pub shown: i64,
    pub opened: i64,
    pub played: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Featured {
    pub starts: i64,
    pub ends: i64,
    pub state: String,
    pub reason: String,
}

/// Something waiting for staff.
#[derive(Clone, Debug)]
pub struct FeatureAsk {
    pub id: i64,
    pub creation: Creation,
    pub why: String,
    pub starts: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Video {
    pub id: i64,
    pub code: String,
    pub game: String,
    pub url: String,
    pub title: String,
    pub by: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flag {
    pub game: String,
    pub why: String,
    pub detail: String,
    pub at: i64,
    pub held: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Keepsake {
    pub theme: String,
    pub year: i64,
    pub game: String,
}

/// What a row is called, from its id.
pub fn row_title(id: &str) -> String {
    let (kind, of) = id.split_once(':').unwrap_or((id, ""));
    match kind {
        "official" => "On our servers".into(),
        "trending" => "Trending".into(),
        "new" => "New and rising".into(),
        "liked" => "Most liked".into(),
        "worlds" => "Worlds to visit".into(),
        "featured" => "Featured".into(),
        "all" | "everything" => "Everything".into(),
        "friends-in" => "Friends are playing".into(),
        "follows" => "From makers you follow".into(),
        "favorites" => "Your favorites".into(),
        "because" => "Because you played something".into(),
        "back" => "Favorites that are back".into(),
        "also" => "Players also play".into(),
        "made-with" => "What a game is made with".into(),
        "used-by" => "Worlds and games that use it".into(),
        "remixes" => "Remixes of the original".into(),
        "search" | "results" => "Searching".into(),
        "genre" => potluck_catalog::genre(of).unwrap_or(of).into(),
        "holiday" | "theme" => potluck_catalog::theme(of).map_or(of, |t| t.0).into(),
        "kind" => discover::kind_title(of),
        "jam" => "A jam".into(),
        "shelf" => "A row staff made".into(),
        _ => "Somewhere else".into(),
    }
}

fn percent(n: i64, of: i64) -> Option<i64> {
    (of >= ENOUGH).then(|| (n * 100 + of / 2) / of)
}

fn tidy(text: &str, most: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(most).collect()
}

/// An address a video can have: https, a host with a dot, no user or port.
fn video_url(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let ok = url.len() <= 200 && host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) && url.chars().all(|c| c.is_ascii_graphic() && !"\"'<>\\".contains(c));
    ok.then(|| url.to_string())
}

/// What stands out, and what might help.
fn notes(n: &Numbers) -> Vec<String> {
    let mut v = vec![];
    let sum = |f: fn(&FromRow) -> i64| n.rows.iter().map(f).sum::<i64>();
    let (shown, opened, played) = (sum(|r| r.shown), sum(|r| r.opened), sum(|r| r.played));
    if shown >= 200 && opened * 100 < shown * 3 {
        v.push("Many people see it and few open its page. A clearer picture or name could help.".into());
    }
    if opened >= 30 && played * 100 < opened * 30 {
        v.push("Most people who open its page don't play. See that the first lines say what you do in it.".into());
    }
    if n.left_at_once.is_some_and(|x| x >= 40) {
        v.push("Many leave within a minute. The first moments matter most: say what to do, and let them do it at once.".into());
    }
    if n.back_next_day.is_some_and(|x| x >= 30) {
        v.push("People come back the next day more than they do for most games.".into());
    } else if n.back_next_day.is_some_and(|x| x < 8) {
        v.push("Few come back the next day. Something to keep between visits (saves) gives them a reason.".into());
    }
    if n.liked.is_some_and(|x| x < 50) {
        v.push("More thumbs down than up. What players say below may tell you why.".into());
    }
    if !n.reports.is_empty() {
        v.push("Someone reported it, and a moderator will look. Fix it if you know what it's about.".into());
    }
    v
}

impl App {
    fn mine(&self, db: &Connection, me: &Account, code: &str) -> R<Creation> {
        match db::any_by_code(db, &codes::clean(code))?.filter(|c| c.listing != "removed") {
            Some(c) if c.owner == me.user_id => Ok(c),
            // not a hint that there is one
            _ => fail(404, "none of your creations has that code"),
        }
    }

    /// How one of the maker's own creations is doing.
    pub fn numbers(&self, me: &Account, code: &str) -> R<Numbers> {
        let jams = self.running_jams()?;
        let db = self.db();
        let c = self.mine(&db, me, code)?;
        let t = now();
        let today = t / DAY;
        // who played on which day, however it was counted
        const PEOPLE: &str = "(SELECT p.who, p.day FROM plays p WHERE p.creation = ?1 UNION SELECT who, day FROM play_time WHERE game = ?2) x";
        let one = |sql: &str, args: &[&dyn crate::sql::ToValue]| -> R<i64> { Ok(db.query_row(sql, args, |r| r.get(0))?) };
        let pairs = |sql: &str, args: &[&dyn crate::sql::ToValue]| -> R<Vec<(String, i64)>> {
            let mut st = db.prepare(sql)?;
            let v = st.query_map(args, |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            Ok(v)
        };
        let mut n = Numbers { code: c.code.clone(), name: c.name.clone(), version: c.latest, listing: c.listing.clone(), days: vec![0; 28], favorites: c.stars, remixes: c.remixes, ..Default::default() };
        {
            let mut st = db.prepare(&format!("SELECT day, COUNT(DISTINCT who) FROM {PEOPLE} WHERE day > ?3 GROUP BY day"))?;
            for r in st.query_map(params![c.id, c.code, today - 28], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
                let (day, players) = r?;
                if let Some(d) = n.days.get_mut((27 - (today - day)) as usize) {
                    *d = players;
                }
            }
        }
        let between = |from: i64, to: i64| one(&format!("SELECT COUNT(DISTINCT who) FROM {PEOPLE} WHERE day > ?3 AND day <= ?4"), params![c.id, c.code, from, to]);
        n.week = between(today - 7, today)?;
        n.week_before = between(today - 14, today - 7)?;
        let (visits, seconds, quick): (i64, i64, i64) =
            db.query_row("SELECT COUNT(*), COALESCE(SUM(seconds), 0)::BIGINT, COUNT(*) FILTER (WHERE seconds < 60) FROM play_time WHERE game = ?1 AND day > ?2", params![c.code, today - 28], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        n.minutes = (visits >= ENOUGH).then(|| (seconds / visits + 30) / 60);
        n.left_at_once = percent(quick, visits);
        // whose first day was long enough ago, and who of them came again
        let first = format!("(SELECT who, MIN(day) AS first FROM {PEOPLE} WHERE day > ?3 GROUP BY who) f");
        for (within, out) in [(1, &mut n.back_next_day), (7, &mut n.back_in_a_week)] {
            let could = one(&format!("SELECT COUNT(*) FROM {first} WHERE f.first <= ?4"), params![c.id, c.code, today - 35, today - within])?;
            let did = one(&format!("SELECT COUNT(DISTINCT f.who) FROM {first} JOIN (SELECT who AS w, day AS d FROM {PEOPLE}) again ON again.w = f.who AND again.d > f.first AND again.d <= f.first + ?5 WHERE f.first <= ?4"), params![c.id, c.code, today - 35, today - within, within])?;
            *out = percent(did, could);
        }
        {
            let mut st = db.prepare("SELECT in_row, SUM(shown)::BIGINT, SUM(opened)::BIGINT, SUM(played)::BIGINT FROM row_stats WHERE game = ?1 AND day > ?2 GROUP BY in_row")?;
            let rows: Vec<FromRow> = st
                .query_map(params![c.code, today - 28], |r| {
                    let row: String = r.get(0)?;
                    Ok(FromRow { title: row_title(&row), row, shown: r.get(1)?, opened: r.get(2)?, played: r.get(3)? })
                })?
                .collect::<Result<_, _>>()?;
            // rows with one name are one line
            for r in rows {
                match n.rows.iter_mut().find(|x| x.title == r.title) {
                    Some(x) => {
                        x.shown += r.shown;
                        x.opened += r.opened;
                        x.played += r.played;
                    }
                    None => n.rows.push(r),
                }
            }
            n.rows.sort_by_key(|r| std::cmp::Reverse((r.played, r.opened, r.shown)));
        }
        if let Some((up, votes)) = db.query_row("SELECT up, votes FROM ranks WHERE game = ?1", [&c.code], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).optional()? {
            n.votes = votes;
            n.liked = (votes >= ENOUGH).then_some(up);
        }
        n.says = pairs("SELECT chip, COUNT(*) FROM vote_chips WHERE game = ?1 GROUP BY chip ORDER BY COUNT(*) DESC, chip", params![c.code])?
            .into_iter()
            .map(|(k, x)| (discover::CHIPS.iter().find(|c| c.0 == k).map_or(k.clone(), |c| c.1.to_string()), x))
            .collect();
        n.favorites_week = one("SELECT COUNT(*) FROM stars WHERE creation = ?1 AND created > ?2", params![c.id, t - 7 * DAY])?;
        n.worlds = one("SELECT COUNT(*) FROM includes i JOIN creations w ON w.id = i.world WHERE i.creation = ?1 AND w.listing = 'listed'", params![c.id])?;
        n.reports = pairs("SELECT reason, COUNT(*) FROM reports WHERE creation = ?1 AND open = 1 GROUP BY reason ORDER BY reason", params![c.id])?;
        let came = one(&format!("SELECT COUNT(DISTINCT x.who) FROM {PEOPLE} JOIN video_came v ON v.account = x.who WHERE x.day >= v.at / 86400"), params![c.id, c.code])?;
        n.by_video = (came >= 3).then_some(came);
        n.film = db.query_row("SELECT line FROM film_ok WHERE creation = ?1", [c.id], |r| r.get(0)).optional()?.unwrap_or_default();
        n.featured = db
            .query_row("SELECT starts, ends, state, reason FROM feature_asks WHERE creation = ?1 AND ends > ?2 ORDER BY id DESC LIMIT 1", params![c.id, t], |r| Ok(Featured { starts: r.get(0)?, ends: r.get(1)?, state: r.get(2)?, reason: r.get(3)? }))
            .optional()?;
        if c.visible_to_all() {
            for j in jams.iter().filter(|j| j.takes(&c)) {
                if !db.prepare("SELECT 1 FROM jam_entries WHERE jam = ?1 AND creation = ?2")?.exists(params![j.id, c.id])? {
                    n.jams.push((j.slug.clone(), j.theme.clone()));
                }
            }
        }
        n.notes = notes(&n);
        Ok(n)
    }

    /// Asks staff for a week in the Featured row, from a day.
    pub fn ask_feature(&self, me: &Account, code: &str, starts: i64, why: &str) -> R<()> {
        let db = self.db();
        let c = self.mine(&db, me, code)?;
        let t = now();
        if c.listing != "listed" {
            return fail(409, "share it with Everyone first: the Featured row is for what anyone can play");
        }
        let why = tidy(why, 300);
        if why.is_empty() {
            return fail(400, "say in a line why now: a new version, a holiday, an event");
        }
        if starts < t - DAY || starts > t + 90 * DAY {
            return fail(400, "pick a day in the next 90");
        }
        let last: Option<(String, i64)> = db.query_row("SELECT state, created FROM feature_asks WHERE creation IN (SELECT id FROM creations WHERE owner = ?1) ORDER BY id DESC LIMIT 1", [&me.user_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        match last {
            Some((s, _)) if s == "waiting" => return fail(409, "you have one waiting already: staff answer within a few days"),
            Some((_, at)) if at > t - 30 * DAY => return fail(429, "one ask every 30 days, so there's room for everyone"),
            _ => {}
        }
        db.execute("INSERT INTO feature_asks (creation, why, starts, ends, created) VALUES (?1, ?2, ?3, ?4, ?5)", params![c.id, why, starts.max(t), starts.max(t) + FEATURED_FOR, t])?;
        db::log(&db, &me.user_id, "feature_ask", &c.code, &why);
        Ok(())
    }

    pub fn feature_asks(&self) -> R<Vec<FeatureAsk>> {
        let db = self.db();
        let mut st = db.prepare("SELECT id, creation, why, starts FROM feature_asks WHERE state = 'waiting' ORDER BY starts")?;
        let rows: Vec<(i64, i64, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        let mut v = vec![];
        for (id, c, why, starts) in rows {
            if let Some(creation) = db::creation(&db, c)? {
                v.push(FeatureAsk { id, creation, why, starts });
            }
        }
        Ok(v)
    }

    pub fn decide_feature(&self, staff: &Account, id: i64, yes: bool, reason: &str) -> R<()> {
        self.staff(staff)?;
        let db = self.db();
        let reason = tidy(reason, 200);
        if !yes && reason.is_empty() {
            return fail(400, "say why not, for the maker");
        }
        // asked for a day that's gone by: its week starts now
        let t = now();
        let n = db.execute(
            "UPDATE feature_asks SET state = ?2, reason = ?3, decided = ?4, ends = GREATEST(starts, ?4) + ?5, starts = GREATEST(starts, ?4) WHERE id = ?1 AND state = 'waiting'",
            params![id, if yes { "yes" } else { "no" }, reason, t, FEATURED_FOR],
        )?;
        if n == 0 {
            return fail(409, "someone answered that one already");
        }
        db::log(&db, &staff.user_id, "feature", &id.to_string(), if yes { "yes" } else { &reason });
        drop(db);
        self.discover_again();
        Ok(())
    }

    /// The codes in the Featured row now.
    pub fn featured(&self, db: &Connection, t: i64) -> R<Vec<String>> {
        let mut st = db.prepare("SELECT c.code FROM feature_asks f JOIN creations c ON c.id = f.creation WHERE f.state = 'yes' AND f.starts <= ?1 AND f.ends > ?1 ORDER BY f.starts DESC")?;
        let v = st.query_map([t], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Says a game is happy to be filmed, with a line about it; an empty line
    /// takes it back.
    pub fn film_ok(&self, me: &Account, code: &str, line: &str) -> R<()> {
        let db = self.db();
        let c = self.mine(&db, me, code)?;
        let line = tidy(line, 120);
        if line.is_empty() {
            db.execute("DELETE FROM film_ok WHERE creation = ?1", [c.id])?;
            return Ok(());
        }
        if !self.words.find(&line).is_empty() {
            return fail(400, "try other words: that line has one we don't show");
        }
        db.execute("INSERT INTO film_ok (creation, line, at) VALUES (?1, ?2, ?3) ON CONFLICT (creation) DO UPDATE SET line = excluded.line, at = excluded.at", params![c.id, line, now()])?;
        Ok(())
    }

    /// A few games worth filming this week: ones whose makers asked for it
    /// first, then good ones few people have seen. All ages, and never the
    /// creator's own.
    pub fn worth_filming(&self, me: &Account) -> R<Vec<(Creation, String)>> {
        let db = self.db();
        let list = db::creations_where(&db, "WHERE c.listing = 'listed' AND a.banned = 0 AND c.base IS NULL AND c.owner <> ?1 AND (c.minigame = 1 OR c.kind IN ('game', 'world')) AND c.latest > 0 ORDER BY c.updated DESC LIMIT 500", &[&me.user_id])?;
        let get = |sql: &str| -> R<HashMap<String, String>> {
            let mut st = db.prepare(sql)?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            Ok(v)
        };
        let lines = get("SELECT c.code, f.line FROM film_ok f JOIN creations c ON c.id = f.creation")?;
        let ranks: HashMap<String, (f64, i64)> = {
            let mut st = db.prepare("SELECT game, score, week FROM ranks")?;
            let v = st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<_, _>>()?;
            v
        };
        let week = now() / (7 * DAY);
        let mut v: Vec<(f64, Creation)> = list
            .into_iter()
            .filter(|c| c.all_ages)
            .map(|c| {
                let (score, players) = ranks.get(&c.code).copied().unwrap_or((0.3, 0));
                // liked, but not seen by many yet; each week shuffles a little
                let overlooked = (score + 0.3) / (2.0 + players as f64).ln();
                let turn = 0.6 + 0.8 * (crc(&format!("{week}{}", c.code)) % 1000) as f64 / 1000.0;
                (overlooked * turn * if lines.contains_key(&c.code) { 3.0 } else { 1.0 }, c)
            })
            .collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(v.into_iter().take(5).map(|(_, c)| { let l = lines.get(&c.code).cloned().unwrap_or_default(); (c, l) }).collect())
    }

    /// Someone in the video program adds a video about a game to its page,
    /// once staff have seen it.
    pub fn add_video(&self, me: &Account, code: &str, url: &str, title: &str) -> R<()> {
        let db = self.db();
        if !db.prepare("SELECT 1 FROM video_creators WHERE account = ?1 AND until > ?2")?.exists(params![me.user_id, now()])? {
            return fail(403, "this is for video creators in the program");
        }
        let Some(url) = video_url(url) else { return fail(400, "that isn't a video's address: it starts with https://") };
        let title = tidy(title, 80);
        if title.is_empty() || !self.words.find(&title).is_empty() {
            return fail(400, "give it a title, in words fit for all ages");
        }
        let Some(c) = db::creation_by_code(&db, &codes::clean(code))?.filter(|c| c.listing == "listed") else { return fail(404, "that code isn't anything listed on the market") };
        let waiting: i64 = db.query_row("SELECT COUNT(*) FROM videos WHERE account = ?1 AND state = 'waiting'", [&me.user_id], |r| r.get(0))?;
        if waiting >= 5 {
            return fail(429, "five of yours are waiting already");
        }
        if db.execute("INSERT INTO videos (creation, account, url, title, created) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING", params![c.id, me.user_id, url, title, now()])? == 0 {
            return fail(409, "that video was sent for this game already");
        }
        Ok(())
    }

    fn videos_where(&self, clause: &str, args: &[&dyn crate::sql::ToValue]) -> R<Vec<Video>> {
        let db = self.db();
        let mut st = db.prepare(&format!("SELECT v.id, c.code, c.name, v.url, v.title, a.name, v.state FROM videos v JOIN creations c ON c.id = v.creation JOIN accounts a ON a.user_id = v.account WHERE {clause} LIMIT 100"))?;
        let v = st.query_map(args, |r| Ok(Video { id: r.get(0)?, code: r.get(1)?, game: r.get(2)?, url: r.get(3)?, title: r.get(4)?, by: r.get(5)?, state: r.get(6)? }))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn videos_of(&self, c: &Creation) -> R<Vec<Video>> {
        self.videos_where("v.creation = ?1 AND v.state = 'yes' AND a.banned = 0 ORDER BY v.id DESC", &[&c.id])
    }

    pub fn my_videos(&self, me: &Account) -> R<Vec<Video>> {
        self.videos_where("v.account = ?1 ORDER BY v.id DESC", &[&me.user_id])
    }

    pub fn videos_waiting(&self) -> R<Vec<Video>> {
        self.videos_where("v.state = 'waiting' ORDER BY v.id", &[])
    }

    /// Lets a video on its game's page, or not; a yes can be taken back.
    pub fn decide_video(&self, staff: &Account, id: i64, yes: bool) -> R<()> {
        self.staff(staff)?;
        let db = self.db();
        if db.execute("UPDATE videos SET state = ?2, decided = ?3 WHERE id = ?1", params![id, if yes { "yes" } else { "no" }, now()])? == 0 {
            return fail(404, "there's no such video");
        }
        db::log(&db, &staff.user_id, "video", &id.to_string(), if yes { "yes" } else { "no" });
        Ok(())
    }

    fn staff(&self, who: &Account) -> R<()> {
        if who.moderator { Ok(()) } else { fail(403, "only moderators can do that") }
    }

    // ---- votes that look arranged ----

    /// Games to look at, the newest first, and any whose votes are held.
    pub fn flags(&self) -> R<Vec<Flag>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT f.game, f.why, f.detail, f.at, COALESCE(h.since, 0)::BIGINT FROM vote_flags f LEFT JOIN vote_holds h ON h.game = f.game WHERE f.closed = 0 OR h.since IS NOT NULL
             UNION ALL SELECT h.game, 'held', '', h.since, h.since FROM vote_holds h WHERE NOT EXISTS (SELECT 1 FROM vote_flags f WHERE f.game = h.game) ORDER BY 4 DESC LIMIT 200",
        )?;
        let v = st.query_map([], |r| Ok(Flag { game: r.get(0)?, why: r.get(1)?, detail: r.get(2)?, at: r.get(3)?, held: r.get(4)? }))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// What staff do about a game's votes: "fine" (nothing's wrong), "hold"
    /// (votes from a day ago on don't count for now), "count" (let go, and
    /// they all count) or "drop" (let go, and those are thrown out).
    pub fn settle_votes(&self, staff: &Account, game: &str, what: &str) -> R<()> {
        self.staff(staff)?;
        let game = discover::key_of(game);
        let db = self.db();
        let t = now();
        match what {
            "fine" => {}
            "hold" => {
                db.execute("INSERT INTO vote_holds (game, since) VALUES (?1, ?2) ON CONFLICT DO NOTHING", params![game, t - DAY])?;
            }
            "count" => {
                db.execute("DELETE FROM vote_holds WHERE game = ?1", [&game])?;
            }
            "drop" => {
                let since: Option<i64> = db.query_row("SELECT since FROM vote_holds WHERE game = ?1", [&game], |r| r.get(0)).optional()?;
                let Some(since) = since else { return fail(409, "hold its votes first, then throw them out") };
                let tx = db.unchecked_transaction()?;
                tx.execute("DELETE FROM vote_chips WHERE game = ?1 AND account IN (SELECT account FROM votes WHERE game = ?1 AND at >= ?2)", params![game, since])?;
                tx.execute("DELETE FROM votes WHERE game = ?1 AND at >= ?2", params![game, since])?;
                tx.execute("DELETE FROM vote_holds WHERE game = ?1", [&game])?;
                tx.commit()?;
            }
            _ => return fail(400, "fine, hold, count or drop"),
        }
        if what != "hold" {
            db.execute("UPDATE vote_flags SET closed = ?2 WHERE game = ?1", params![game, t])?;
        }
        db::log(&db, &staff.user_id, "votes", &game, what);
        Ok(())
    }

    /// What someone kept from holidays: "made" or "played".
    pub fn keepsakes(&self, db: &Connection, account: &str, kind: &str) -> R<Vec<Keepsake>> {
        let mut st = db.prepare("SELECT theme, year, game FROM keepsakes WHERE account = ?1 AND kind = ?2 ORDER BY year DESC, theme, at")?;
        let v = st.query_map(params![account, kind], |r| Ok(Keepsake { theme: r.get(0)?, year: r.get(1)?, game: r.get(2)? }))?.collect::<Result<_, _>>()?;
        Ok(v)
    }
}

fn crc(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Looks for votes that don't look like players liking a game. With the
/// rankings; a flag staff closed stays closed for a week.
pub fn look_for_trouble(db: &Connection, reported: &[String]) -> R<()> {
    let t = now();
    let flag = |game: &str, why: &str, detail: &str| {
        db.execute(
            "INSERT INTO vote_flags (game, why, detail, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (game, why) DO UPDATE SET detail = excluded.detail, at = CASE WHEN vote_flags.closed = 0 THEN vote_flags.at ELSE excluded.at END, closed = 0 WHERE vote_flags.closed = 0 OR vote_flags.closed < ?5",
            params![game, why, detail, t, t - 7 * DAY],
        )
    };
    let three = |sql: &str, args: &[&dyn crate::sql::ToValue]| -> R<Vec<(String, i64, i64)>> {
        let mut st = db.prepare(sql)?;
        let v = st.query_map(args, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        Ok(v)
    };
    for (table, what, key) in [("votes v", "votes", "v.account"), ("(SELECT c.code AS game, s.user_id AS account, s.created AS at FROM stars s JOIN creations c ON c.id = s.creation) v", "favorites", "v.account")] {
        let sql = format!("SELECT v.game, COUNT(*), COUNT(*) FILTER (WHERE a.created > v.at - ?2) FROM {table} JOIN accounts a ON a.user_id = {key} WHERE v.at > ?1 GROUP BY v.game HAVING COUNT(*) >= 10");
        for (game, all, new) in three(&sql, params![t - DAY, 7 * DAY])? {
            if new * 10 >= all * 6 {
                flag(&game, if what == "votes" { "new_accounts" } else { "new_favorites" }, &format!("{new} of {all} {what} today came from accounts under a week old"))?;
            }
        }
    }
    for (game, today, before) in three("SELECT game, COUNT(*) FILTER (WHERE at > ?1), COUNT(*) FILTER (WHERE at <= ?1) FROM votes WHERE at > ?2 GROUP BY game HAVING COUNT(*) FILTER (WHERE at > ?1) >= 20", params![t - DAY, t - 15 * DAY])? {
        if before > 0 && today * 14 > before * 5 {
            flag(&game, "burst", &format!("{today} votes today, and {before} in the two weeks before"))?;
        }
    }
    let only = "SELECT v.game, COUNT(*), COUNT(*) FILTER (WHERE NOT EXISTS (SELECT 1 FROM play_time p WHERE p.who = v.account AND p.game <> v.game)) FROM votes v WHERE v.at > ?1 GROUP BY v.game HAVING COUNT(*) >= 10";
    for (game, all, only) in three(only, params![t - 7 * DAY])? {
        if only * 10 >= all * 8 {
            flag(&game, "only_this", &format!("{only} of {all} people who voted this week have played nothing else"))?;
        }
    }
    for game in reported {
        flag(game, "reports", "Reported by several people this week. It's out of the rows till the reports are settled")?;
    }
    Ok(())
}

/// Once a night: badges and keepsakes from the holidays that are on.
pub fn keep(db: &Connection) -> R<()> {
    let t = now();
    for (theme, _, sort) in THEMES {
        if *sort != Sort::Holiday {
            continue;
        }
        for year in [year_of(t) - 1, year_of(t), year_of(t) + 1] {
            let Some((from, to)) = discover::window(db, theme, year)?.filter(|w| w.0 <= t && t < w.1 + DAY) else { continue };
            let like = format!("% {theme} %");
            let (first, last) = (from / DAY, to / DAY);
            // something five people played while it was on
            db.execute(
                "INSERT INTO keepsakes (account, kind, theme, year, game, at) SELECT c.owner, 'made', ?1, ?2, c.code, ?3 FROM creations c WHERE c.listing = 'listed' AND c.themes LIKE ?4 AND (SELECT COUNT(DISTINCT who) FROM plays p WHERE p.creation = c.id AND p.day BETWEEN ?5 AND ?6) >= 5 ON CONFLICT DO NOTHING",
                params![theme, year, t, like, first, last],
            )?;
            db.execute(
                "INSERT INTO keepsakes (account, kind, theme, year, game, at) SELECT p.who, 'played', ?1, ?2, p.game, ?3 FROM play_time p JOIN creations c ON c.code = p.game JOIN accounts a ON a.user_id = p.who WHERE c.themes LIKE ?4 AND p.day BETWEEN ?5 AND ?6 GROUP BY p.who, p.game HAVING SUM(p.seconds)::BIGINT >= ?7 ON CONFLICT DO NOTHING",
                params![theme, year, t, like, first, last, KEEPSAKE_AFTER],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::tests::{game, played};
    use crate::discover::{Now, Saw};
    use crate::groups::tests::{account, app};

    #[test]
    fn a_maker_sees_how_its_going_and_nobody_else_does() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        let bob = account(&app, "bob", false);
        game(&app, "AAAAAAAA", true, 40, " party ", "");
        assert_eq!(app.numbers(&bob, "AAAAAAAA").unwrap_err().status, 404);
        assert!(app.numbers(&ada, "AAAAAAAA").unwrap().back_next_day.is_none(), "too few to say anything of");
        for n in 0..10 {
            let who = format!("p{n}");
            account(&app, &who, false);
            // half leave at once, three come back the next day
            played(&app, "AAAAAAAA", &who, 3, if n < 5 { 20 } else { 700 });
            if n >= 7 {
                played(&app, "AAAAAAAA", &who, 2, 600);
            }
        }
        for _ in 0..3 {
            app.saw(&[Saw { key: "AAAAAAAA".into(), row: "trending".into(), shown: 3, opened: 2, played: 1 }]).unwrap();
        }
        app.report(&bob, "AAAAAAAA", "broken", "it stops").unwrap();
        let n = app.numbers(&ada, "AAAA-AAAA").unwrap();
        assert_eq!((n.week, n.week_before, n.days[24], n.days[25]), (10, 0, 10, 3));
        assert_eq!((n.back_next_day, n.back_in_a_week), (Some(30), None), "nobody's first day was a week ago yet");
        assert_eq!(n.left_at_once, Some(38), "5 of 13 visits");
        assert_eq!(n.rows, vec![FromRow { row: "trending".into(), title: "Trending".into(), shown: 9, opened: 6, played: 3 }]);
        assert_eq!(n.reports, vec![("broken".to_string(), 1)]);
        let text = serde_json::to_string(&n).unwrap();
        assert!(!text.contains("bob") && !text.contains("it stops") && !text.contains("p7"), "totals only: {text}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn staff_say_yes_to_a_week_in_the_featured_row() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        let mo = account(&app, "mo", true);
        game(&app, "AAAAAAAA", true, 40, "", "");
        let t = now();
        assert_eq!(app.ask_feature(&ada, "AAAAAAAA", t + 200 * DAY, "soon").unwrap_err().status, 400);
        app.ask_feature(&ada, "AAAAAAAA", t, "A new version").unwrap();
        assert_eq!(app.ask_feature(&ada, "AAAAAAAA", t, "Again").unwrap_err().status, 409);
        let id = app.feature_asks().unwrap()[0].id;
        assert_eq!(app.decide_feature(&ada, id, true, "").unwrap_err().status, 403);
        assert_eq!(app.decide_feature(&mo, id, false, "").unwrap_err().status, 400, "a no says why");
        app.decide_feature(&mo, id, true, "").unwrap();
        let page = app.discover(true, "play", &Now::default()).unwrap();
        assert_eq!(page.rows[0].id, "featured");
        assert_eq!(app.numbers(&ada, "AAAAAAAA").unwrap().featured.unwrap().state, "yes");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn votes_that_look_arranged_are_flagged_and_can_be_held() {
        let (app, dir) = app();
        account(&app, "ada", false);
        let mo = account(&app, "mo", true);
        game(&app, "AAAAAAAA", true, 40, "", "");
        let vote = |who: &str, up: bool, at: i64, born: i64| {
            let a = account(&app, who, false);
            app.db().execute("UPDATE accounts SET created = ?2 WHERE user_id = ?1", params![a.user_id, born]).unwrap();
            played(&app, "AAAAAAAA", who, 0, 400);
            app.db().execute("INSERT INTO votes (account, game, up, at) VALUES (?1, 'AAAAAAAA', ?2, ?3)", params![who, up as i64, at]).unwrap();
        };
        let t = now();
        for n in 0..6 {
            vote(&format!("old{n}"), n < 3, t - 5 * DAY, t - 400 * DAY);
        }
        discover::rank(&app.db()).unwrap();
        assert!(app.flags().unwrap().is_empty());
        for n in 0..12 {
            vote(&format!("new{n}"), true, t - 60, t - 3600);
        }
        let liked = || -> (i64, i64) {
            discover::rank(&app.db()).unwrap();
            app.db().query_row("SELECT up, votes FROM ranks WHERE game = 'AAAAAAAA'", (), |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        };
        assert_eq!(liked(), (75, 12), "a day-old account's vote is half a vote");
        let flags = app.flags().unwrap();
        assert!(flags.iter().any(|f| f.why == "new_accounts"), "{flags:?}");
        app.settle_votes(&mo, "AAAAAAAA", "hold").unwrap();
        assert_eq!(liked(), (50, 6), "held as they were");
        assert_eq!(app.settle_votes(&account(&app, "eve", false), "AAAAAAAA", "count").unwrap_err().status, 403);
        app.settle_votes(&mo, "AAAAAAAA", "drop").unwrap();
        assert_eq!(liked(), (50, 6));
        assert!(app.flags().unwrap().is_empty(), "settled, and not raised again");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_holiday_brings_its_games_back_with_a_jam_and_something_to_keep() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        let mo = account(&app, "mo", true);
        let id = game(&app, "AAAAAAAA", true, 400, "", " easter ");
        game(&app, "BBBBBBBB", true, 400, "", "");
        let t = now();
        let year = year_of(t);
        // near enough to get ready for
        app.set_holiday(&mo, "easter", year, Some((t + 20 * DAY, t + 40 * DAY))).unwrap();
        let jam = app.holiday_jam(&mo, "easter", year).unwrap();
        assert!(jam.running());
        assert_eq!(app.holiday_jam(&mo, "easter", year).unwrap_err().status, 409);
        app.make_jam(&mo, "Things that float", "", 0, 7).unwrap();
        assert_eq!(app.running_jams().unwrap().len(), 2, "beside the week's");
        assert_eq!(app.current_jam().unwrap().unwrap().theme, "Things that float");
        assert_eq!(app.enter_jam(&ada, &jam.slug, "BBBBBBBB").unwrap_err().status, 409, "it says nothing of easter");
        app.enter_jam(&ada, &jam.slug, "AAAAAAAA").unwrap();
        assert_eq!(app.numbers(&ada, "AAAAAAAA").unwrap().jams.len(), 1, "the other one");
        // and it's here
        app.set_holiday(&mo, "easter", year, Some((t - 2 * DAY, t + 9 * DAY))).unwrap();
        app.db().execute("INSERT INTO stars (user_id, creation, created) VALUES ('mo', ?1, ?2)", params![id, t - 300 * DAY]).unwrap();
        let mine = app.discover_mine(&mo, false, &Now::default()).unwrap();
        assert_eq!(mine.rows[0].title, "Back for Easter");
        let score = || -> f64 {
            discover::rank(&app.db()).unwrap();
            app.db().query_row("SELECT score FROM ranks WHERE game = 'AAAAAAAA'", (), |r| r.get(0)).unwrap()
        };
        for n in 0..5 {
            let who = format!("p{n}");
            account(&app, &who, false);
            played(&app, "AAAAAAAA", &who, 0, 700);
            app.db().execute("INSERT INTO plays (creation, who, day) VALUES (?1, ?2, ?3)", params![id, who, t / DAY]).unwrap();
        }
        let before = score();
        app.db().execute("UPDATE creations SET updated = ?2 WHERE id = ?1", params![id, t]).unwrap();
        assert!(score() > before * 1.5, "made over for this year, it's new again");
        keep(&app.db()).unwrap();
        let db = app.db();
        assert_eq!(app.keepsakes(&db, "ada", "made").unwrap(), vec![Keepsake { theme: "easter".into(), year, game: "AAAAAAAA".into() }]);
        assert_eq!(app.keepsakes(&db, "p1", "played").unwrap().len(), 1);
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_video_goes_on_a_games_page_once_staff_saw_it() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        let vi = account(&app, "vi", false);
        let mo = account(&app, "mo", true);
        let id = game(&app, "AAAAAAAA", true, 40, "", "");
        game(&app, "BBBBBBBB", true, 40, "", "");
        assert_eq!(app.add_video(&vi, "AAAAAAAA", "https://video.example/1", "I tried it").unwrap_err().status, 403);
        app.db().execute("INSERT INTO video_creators (account, channel, slug, until, since) VALUES ('vi', 'x', 'vi', ?1, 0)", [now() + DAY]).unwrap();
        for bad in ["http://video.example/1", "https://a", "https://me@video.example/", "javascript:alert(1)", "https://video.example/\"onclick=1"] {
            assert_eq!(app.add_video(&vi, "AAAAAAAA", bad, "I tried it").unwrap_err().status, 400, "{bad}");
        }
        app.add_video(&vi, "AAAAAAAA", "https://video.example/1", "I tried it").unwrap();
        let c = db::creation(&app.db(), id).unwrap().unwrap();
        assert!(app.videos_of(&c).unwrap().is_empty());
        let v = app.videos_waiting().unwrap();
        app.decide_video(&mo, v[0].id, true).unwrap();
        assert_eq!(app.videos_of(&c).unwrap()[0].title, "I tried it");
        app.film_ok(&ada, "BBBBBBBB", "The bridge  gives way").unwrap();
        let worth = app.worth_filming(&vi).unwrap();
        assert_eq!((worth[0].0.code.as_str(), worth[0].1.as_str()), ("BBBBBBBB", "The bridge gives way"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_someone_played_leads_to_more_like_it() {
        let (app, dir) = app();
        account(&app, "ada", false);
        let bob = account(&app, "bob", false);
        for n in 0..5 {
            game(&app, &format!("PUZZLE{n}A"), true, 40, " puzzle ", "");
        }
        played(&app, "PUZZLE0A", "bob", 0, 400);
        let page = app.discover_mine(&bob, false, &Now::default()).unwrap();
        let row = page.rows.iter().find(|r| r.id == "because").expect("a row");
        assert_eq!(row.title, "Because you played PUZZLE0A");
        assert_eq!(row.items.len(), 4);
        assert!(row.items.iter().all(|i| i.key != "PUZZLE0A"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
