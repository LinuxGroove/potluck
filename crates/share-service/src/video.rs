//! Video creators: people who film or stream Potluck (docs/video-creators.md).
//! They apply, prove the channel is theirs, and a member of staff decides,
//! with being in the program and playing incognito as two separate yeses.
//!
//! Incognito is a made-up name the market puts in the pass that the game
//! joins with, so our servers never hear the real one. It works on
//! LinuxGroove's servers only: anyone else's hear who's really there. The
//! market keeps which account used which name for a year, for reports, and
//! each time staff look one up it's written down. A made-up name never goes
//! to anyone else.

use crate::sql::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::codes;
use crate::db::{self, now, Account};
use crate::limits::DAY;
use crate::market::{fail, App, R};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS video_asks (
    id BIGSERIAL PRIMARY KEY,
    account TEXT NOT NULL REFERENCES accounts(user_id),
    channel TEXT NOT NULL,
    makes TEXT NOT NULL,
    -- '13' (13 to 17) or '18'
    age TEXT NOT NULL,
    -- a parent's email, for someone under 18
    parent TEXT NOT NULL DEFAULT '',
    incognito BIGINT NOT NULL,
    why TEXT NOT NULL DEFAULT '',
    -- goes in the channel's description, to prove it's theirs
    proof TEXT NOT NULL,
    -- 'waiting', 'yes', 'no'
    state TEXT NOT NULL DEFAULT 'waiting',
    reason TEXT NOT NULL DEFAULT '',
    decided_by TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    decided BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS video_asks_account ON video_asks(account);
CREATE TABLE IF NOT EXISTS video_creators (
    account TEXT PRIMARY KEY REFERENCES accounts(user_id),
    channel TEXT NOT NULL,
    -- their link, /v/SLUG
    slug TEXT NOT NULL UNIQUE,
    -- until when they're in the program, and may play incognito (0: not)
    until BIGINT NOT NULL,
    incognito BIGINT NOT NULL DEFAULT 0,
    -- when they last played incognito, or were let: it ends unused
    used BIGINT NOT NULL DEFAULT 0,
    -- the creation their link opens ('' for Potluck itself)
    game TEXT NOT NULL DEFAULT '',
    since BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS masks (
    -- lowercase letters, as a handle is; a name is never given out twice
    handle TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    -- '' once a year has gone by
    account TEXT NOT NULL,
    made BIGINT NOT NULL,
    -- when it was last put on and taken off (0: it's on)
    worn BIGINT NOT NULL,
    ended BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS masks_account ON masks(account, made);
CREATE TABLE IF NOT EXISTS video_opens (
    creator TEXT NOT NULL REFERENCES accounts(user_id),
    day BIGINT NOT NULL,
    opens BIGINT NOT NULL,
    PRIMARY KEY (creator, day)
);
-- who came by whose link: only ever shown as totals
CREATE TABLE IF NOT EXISTS video_came (
    account TEXT PRIMARY KEY REFERENCES accounts(user_id),
    creator TEXT NOT NULL REFERENCES accounts(user_id),
    -- the account was new
    fresh BIGINT NOT NULL,
    at BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS video_came_creator ON video_came(creator, at);
"#;

/// How long a first yes lasts, and one after that.
pub const FIRST: i64 = 90 * DAY;
pub const LATER: i64 = 365 * DAY;
/// Incognito ends by itself when it isn't used for this long.
const UNUSED: i64 = 90 * DAY;
/// After a no, asking again waits this long.
const AGAIN: i64 = 30 * DAY;
/// New names a day.
const NAMES_A_DAY: i64 = 3;
/// How long the market knows who used a name.
const KNOWN: i64 = 365 * DAY;
/// An account this young that came by a link is a new player.
const FRESH: i64 = 3 * DAY;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Apply {
    pub channel: String,
    pub makes: String,
    pub age: String,
    pub parent: String,
    pub incognito: bool,
    pub why: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Asked {
    pub id: i64,
    pub handle: String,
    pub name: String,
    /// When the account was made.
    pub since: i64,
    pub channel: String,
    pub makes: String,
    pub age: String,
    pub parent: String,
    pub incognito: bool,
    pub why: String,
    pub proof: String,
    pub state: String,
    pub reason: String,
    pub decided_by: String,
    pub created: i64,
    pub decided: i64,
    /// Reports against what they share that nobody's settled, and whether
    /// they're paused.
    pub reports: i64,
    pub paused: bool,
}

/// A made-up name.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Mask {
    pub handle: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Creator {
    pub handle: String,
    pub name: String,
    pub channel: String,
    pub slug: String,
    pub until: i64,
    pub incognito: i64,
    pub game: String,
    /// The name they're playing under now, if they are.
    pub mask: bool,
}

/// What came of a link: totals, never who.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Came {
    pub opens: i64,
    pub players: i64,
    /// New to Potluck, and how many of those played again a week later.
    pub fresh: i64,
    pub stayed: i64,
}

/// The name an account plays under now, when it's incognito.
pub fn mask_of(db: &Connection, account: &str) -> R<Option<Mask>> {
    Ok(db
        .prepare_cached("SELECT m.handle, m.name FROM masks m JOIN video_creators v ON v.account = m.account WHERE m.account = ?1 AND m.ended = 0 AND v.until > ?2 AND v.incognito > ?2 LIMIT 1")?
        .query_row(params![account, now()], |r| Ok(Mask { handle: r.get(0)?, name: r.get(1)? }))
        .optional()?)
}

/// The account behind a made-up name, for blocks and reports. Nothing says
/// to whoever asked that it was one.
pub fn behind(db: &Connection, handle: &str) -> R<Option<(String, Mask)>> {
    Ok(db.query_row("SELECT account, handle, name FROM masks WHERE handle = ?1", [handle.trim_start_matches('@').to_lowercase()], |r| Ok((r.get(0)?, Mask { handle: r.get(1)?, name: r.get(2)? }))).optional()?)
}

pub fn is_mask(db: &Connection, handle: &str) -> crate::sql::Result<bool> {
    db.prepare_cached("SELECT 1 FROM masks WHERE handle = ?1")?.exists([handle.to_lowercase()])
}

/// Stops what a hidden adult mustn't do: asking, inviting, voting.
pub fn not_hidden(db: &Connection, me: &Account) -> R<()> {
    if mask_of(db, &me.user_id)?.is_some() {
        return fail(403, "not while you're incognito: turn it off first");
    }
    Ok(())
}

fn tidy(s: &str, n: usize) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(n).collect()
}

impl App {
    /// Whether an address is LinuxGroove's own: the official door, or one of
    /// the fleet's nodes.
    pub fn is_ours(&self, address: &str) -> R<bool> {
        let host = crate::live::host_of(address);
        if host.is_empty() {
            return Ok(false);
        }
        if !self.cfg.official.is_empty() && host == crate::live::host_of(&self.cfg.official) {
            return Ok(true);
        }
        let db = self.db();
        let mut st = db.prepare_cached("SELECT address FROM servers WHERE official = 1 AND last_seen > ?1")?;
        let ours: Vec<String> = st.query_map([now() - 3600], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(ours.iter().any(|a| crate::live::host_of(a) == host))
    }

    /// Asks to be in the program. Answers with the code for the channel.
    pub fn video_apply(&self, me: &Account, a: &Apply) -> R<String> {
        if me.banned {
            return fail(403, "you can't apply just now");
        }
        if me.young {
            return fail(403, "for someone under 13, a parent applies from an account of their own");
        }
        let channel = tidy(&a.channel, 200);
        let link = reqwest::Url::parse(&channel).ok().filter(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h.contains('.')));
        if link.is_none() {
            return fail(400, "your channel's address starts with https://");
        }
        if !matches!(a.age.as_str(), "13" | "18") {
            return fail(400, "say whether you're 18 or older");
        }
        let parent = tidy(&a.parent, 120);
        if a.age == "13" && (!parent.contains('@') || !parent.contains('.')) {
            return fail(400, "under 18, a parent has to agree: give an email address we can write to them at");
        }
        let makes = tidy(&a.makes, 400);
        if makes.is_empty() {
            return fail(400, "say what you like to make");
        }
        let why = tidy(&a.why, 400);
        if a.incognito && why.is_empty() {
            return fail(400, "say why you'd like to play incognito");
        }
        let db = self.db();
        let last: Option<(String, i64)> = db.query_row("SELECT state, decided FROM video_asks WHERE account = ?1 ORDER BY id DESC LIMIT 1", [&me.user_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        match last {
            Some((s, _)) if s == "waiting" => return fail(409, "you've applied already: an answer takes up to a week"),
            Some((s, at)) if s == "no" && at + AGAIN > now() => return fail(409, format!("you can apply again in {} days", (at + AGAIN - now()) / DAY + 1)),
            _ => {}
        }
        let proof = format!("potluck-{}", codes::new_code().to_lowercase());
        db.execute(
            "INSERT INTO video_asks (account, channel, makes, age, parent, incognito, why, proof, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![me.user_id, channel, makes, a.age, if a.age == "13" { parent } else { String::new() }, a.incognito as i64, why, proof, now()],
        )?;
        db::log(&db, &me.user_id, "video_apply", &me.handle, "");
        Ok(proof)
    }

    /// Takes back an application nobody's answered yet.
    pub fn video_unapply(&self, me: &Account) -> R<()> {
        self.db().execute("DELETE FROM video_asks WHERE account = ?1 AND state = 'waiting'", [&me.user_id])?;
        Ok(())
    }

    fn video_asked(&self, only: &str, of: &str) -> R<Vec<Asked>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT v.id, a.handle, a.name, a.created, v.channel, v.makes, v.age, v.parent, v.incognito, v.why, v.proof, v.state, v.reason, v.decided_by, v.created, v.decided,
                    (SELECT COUNT(*) FROM reports r JOIN creations c ON c.id = r.creation WHERE c.owner = v.account AND r.open = 1),
                    EXISTS (SELECT 1 FROM pauses p WHERE p.account = v.account AND p.until > ?3)
             FROM video_asks v JOIN accounts a ON a.user_id = v.account WHERE (?1 = '' OR v.state = ?1) AND (?2 = '' OR v.account = ?2) ORDER BY v.id DESC LIMIT 100",
        )?;
        let list = st
            .query_map(params![only, of, now()], |r| {
                Ok(Asked {
                    id: r.get(0)?,
                    handle: r.get(1)?,
                    name: r.get(2)?,
                    since: r.get(3)?,
                    channel: r.get(4)?,
                    makes: r.get(5)?,
                    age: r.get(6)?,
                    parent: r.get(7)?,
                    incognito: r.get(8)?,
                    why: r.get(9)?,
                    proof: r.get(10)?,
                    state: r.get(11)?,
                    reason: r.get(12)?,
                    decided_by: r.get(13)?,
                    created: r.get(14)?,
                    decided: r.get(15)?,
                    reports: r.get(16)?,
                    paused: r.get(17)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(list)
    }

    /// Applications for the console, those waiting or all.
    pub fn video_asks(&self, all: bool) -> R<Vec<Asked>> {
        self.video_asked(if all { "" } else { "waiting" }, "")
    }

    /// A member of staff's answer: the program, and incognito, apart.
    pub fn video_decide(&self, staff: &str, id: i64, program: bool, incognito: bool, reason: &str) -> R<()> {
        let reason = tidy(reason, 300);
        if !program && reason.is_empty() {
            return fail(400, "a no comes with a reason");
        }
        let db = self.db();
        let Some((account, channel, asked_hidden)): Option<(String, String, bool)> = db.query_row("SELECT account, channel, incognito FROM video_asks WHERE id = ?1 AND state = 'waiting'", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()? else {
            return fail(409, "that one's been answered already");
        };
        let Some(who) = db::account(&db, &account)? else { return fail(404, "that account has gone") };
        let tx = db.unchecked_transaction()?;
        tx.execute("UPDATE video_asks SET state = ?2, reason = ?3, decided_by = ?4, decided = ?5 WHERE id = ?1", params![id, if program { "yes" } else { "no" }, reason, staff, now()])?;
        if program {
            let before: bool = tx.prepare_cached("SELECT 1 FROM video_creators WHERE account = ?1")?.exists([&account])?;
            let until = now() + if before { LATER } else { FIRST };
            let hidden = if incognito && asked_hidden { until } else { 0 };
            tx.execute(
                "INSERT INTO video_creators (account, channel, slug, until, incognito, used, since) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                 ON CONFLICT (account) DO UPDATE SET channel = excluded.channel, until = excluded.until, incognito = excluded.incognito, used = excluded.used",
                params![account, channel, who.handle, until, hidden, now()],
            )?;
        }
        db::log(&tx, staff, "video_decide", &who.handle, &format!("program={program} incognito={}", incognito && asked_hidden));
        tx.commit()?;
        Ok(())
    }

    /// Everyone in the program.
    pub fn video_creators(&self) -> R<Vec<Creator>> {
        let db = self.db();
        let mut st = db.prepare("SELECT a.handle, a.name, v.channel, v.slug, v.until, v.incognito, v.game, EXISTS (SELECT 1 FROM masks m WHERE m.account = v.account AND m.ended = 0) FROM video_creators v JOIN accounts a ON a.user_id = v.account WHERE v.until > ?1 ORDER BY v.since")?;
        let list = st.query_map([now()], |r| Ok(Creator { handle: r.get(0)?, name: r.get(1)?, channel: r.get(2)?, slug: r.get(3)?, until: r.get(4)?, incognito: r.get(5)?, game: r.get(6)?, mask: r.get(7)? }))?.collect::<Result<_, _>>()?;
        Ok(list)
    }

    /// Staff end someone's incognito (`what` "incognito", at once and until
    /// they're let again) or their place in the program ("program").
    pub fn video_end(&self, staff: &str, handle: &str, what: &str) -> R<()> {
        let db = self.db();
        let Some(who) = db::account_by_handle(&db, handle.trim_start_matches('@'))? else { return fail(404, "nobody has that name on the market") };
        db.execute("UPDATE masks SET ended = ?2 WHERE account = ?1 AND ended = 0", params![who.user_id, now()])?;
        db.execute("UPDATE video_creators SET incognito = 0, until = CASE WHEN ?2 THEN ?3 ELSE until END WHERE account = ?1", params![who.user_id, what == "program", now()])?;
        db::log(&db, staff, &format!("video_end:{what}"), &who.handle, "");
        drop(db);
        // back to the lobby under their own name: their game hears it's over
        self.nudge(&who.user_id);
        Ok(())
    }

    /// Who played under a made-up name, for a report about them. Every look
    /// is written down with why.
    pub fn video_look_up(&self, staff: &str, name: &str, why: &str) -> R<Vec<(String, String, i64, i64)>> {
        let why = tidy(why, 200);
        if why.is_empty() {
            return fail(400, "say why you're looking them up");
        }
        let db = self.db();
        let mut st = db.prepare("SELECT m.name, COALESCE(a.handle, ''), m.made, m.ended FROM masks m LEFT JOIN accounts a ON a.user_id = m.account WHERE m.handle = ?1 OR lower(m.name) = ?1 ORDER BY m.made DESC LIMIT 20")?;
        let list: Vec<(String, String, i64, i64)> = st.query_map([name.trim().trim_start_matches('@').to_lowercase()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        db::log(&db, staff, "video_look_up", name, &why);
        Ok(list)
    }

    /// What a player's own game and page show of all this.
    pub fn video_state(&self, me: &Account) -> R<Value> {
        let asked = self.video_asked("", &me.user_id)?.into_iter().next();
        let db = self.db();
        // unused for long enough, it's over
        db.execute("UPDATE video_creators SET incognito = 0 WHERE account = ?1 AND used < ?2", params![me.user_id, now() - UNUSED])?;
        let c: Option<(String, i64, i64, String)> = db.query_row("SELECT slug, until, incognito, game FROM video_creators WHERE account = ?1 AND until > ?2", params![me.user_id, now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
        let today: i64 = db.query_row("SELECT COUNT(*) FROM masks WHERE account = ?1 AND made > ?2", params![me.user_id, now() - DAY], |r| r.get(0))?;
        let mask = mask_of(&db, &me.user_id)?;
        let last: Option<Mask> = db.query_row("SELECT handle, name FROM masks WHERE account = ?1 ORDER BY made DESC LIMIT 1", [&me.user_id], |r| Ok(Mask { handle: r.get(0)?, name: r.get(1)? })).optional()?;
        let came = if c.is_some() { Some(came(&db, &me.user_id)?) } else { None };
        Ok(json!({
            "asked": asked.map(|a| json!({ "state": a.state, "reason": a.reason, "proof": a.proof, "channel": a.channel, "again": if a.state == "no" { a.decided + AGAIN } else { 0 } })),
            "program": c.as_ref().map_or(0, |c| c.1),
            "incognito": c.as_ref().map_or(0, |c| c.2),
            "mask": mask,
            "last": last,
            "names_left": (NAMES_A_DAY - today).max(0),
            "link": c.as_ref().map(|c| format!("{}/v/{}", self.cfg.public_url, c.0)),
            "game": c.as_ref().map(|c| c.3.clone()),
            "came": came,
        }))
    }

    /// Goes incognito, under the last name or a new one, or stops.
    pub fn video_mask(&self, me: &Account, on: bool, new: bool) -> R<Value> {
        let db = self.db();
        if !on {
            db.execute("UPDATE masks SET ended = ?2 WHERE account = ?1 AND ended = 0", params![me.user_id, now()])?;
        } else {
            let may: bool = db.prepare_cached("SELECT 1 FROM video_creators WHERE account = ?1 AND until > ?2 AND incognito > ?2")?.exists(params![me.user_id, now()])?;
            if !may || me.banned || me.young {
                return fail(403, "incognito is for video creators a member of staff let use it");
            }
            let last: Option<String> = if new { None } else { db.query_row("SELECT handle FROM masks WHERE account = ?1 ORDER BY made DESC LIMIT 1", [&me.user_id], |r| r.get(0)).optional()? };
            db.execute("UPDATE masks SET ended = ?2 WHERE account = ?1 AND ended = 0", params![me.user_id, now()])?;
            match last {
                Some(h) => {
                    db.execute("UPDATE masks SET ended = 0, worn = ?2 WHERE handle = ?1", params![h, now()])?;
                }
                None => {
                    let today: i64 = db.query_row("SELECT COUNT(*) FROM masks WHERE account = ?1 AND made > ?2", params![me.user_id, now() - DAY], |r| r.get(0))?;
                    if today >= NAMES_A_DAY {
                        return fail(429, format!("{NAMES_A_DAY} new names a day: keep this one until tomorrow"));
                    }
                    let m = self.new_mask(&db)?;
                    db.execute("INSERT INTO masks (handle, name, account, made, worn) VALUES (?1, ?2, ?3, ?4, ?4)", params![m.handle, m.name, me.user_id, now()])?;
                }
            }
            db.execute("UPDATE video_creators SET used = ?2 WHERE account = ?1", params![me.user_id, now()])?;
        }
        drop(db);
        // friends see them go offline, or come back
        self.sight_changed(me)?;
        self.video_state(me)
    }

    /// A name nobody has or had, made as a new player's is.
    fn new_mask(&self, db: &Connection) -> R<Mask> {
        for _ in 0..200 {
            let name = potluck_catalog::names::petname(&codes::token());
            let handle = name.to_lowercase();
            let had: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM masks WHERE handle = ?1) OR EXISTS (SELECT 1 FROM accounts WHERE lower(handle) = ?1 OR lower(name) = ?1)", [&handle], |r| r.get(0))?;
            if !had && db::handle_ok(&handle) && self.words.find(&name).is_empty() {
                return Ok(Mask { handle, name });
            }
        }
        fail(503, "couldn't make a name just now: try again")
    }

    /// Which creation their link opens.
    pub fn video_game(&self, me: &Account, code: &str) -> R<()> {
        let code = codes::clean(code);
        let db = self.db();
        if !code.is_empty() && !db.prepare_cached("SELECT 1 FROM creations WHERE code = ?1 AND listing = 'listed'")?.exists([&code])? {
            return fail(404, "that code isn't anything listed on the market");
        }
        if db.execute("UPDATE video_creators SET game = ?2 WHERE account = ?1 AND until > ?3", params![me.user_id, code, now()])? == 0 {
            return fail(403, "links are for video creators in the program");
        }
        Ok(())
    }

    /// Someone opened a creator's link: whose it is and what it opens.
    pub fn video_link(&self, slug: &str, count: bool) -> R<(Account, String)> {
        let db = self.db();
        let Some((id, game)): Option<(String, String)> = db.query_row("SELECT account, game FROM video_creators WHERE slug = ?1 AND until > ?2", params![slug.to_lowercase(), now()], |r| Ok((r.get(0)?, r.get(1)?))).optional()? else {
            return fail(404, "that link isn't anyone's, or it has run out");
        };
        if count {
            db.execute("INSERT INTO video_opens (creator, day, opens) VALUES (?1, ?2, 1) ON CONFLICT (creator, day) DO UPDATE SET opens = video_opens.opens + 1", params![id, now() / DAY])?;
        }
        let who = db::account(&db, &id)?.filter(|a| !a.banned).ok_or(crate::market::Fail { status: 404, message: "that link isn't anyone's, or it has run out".into() })?;
        Ok((who, game))
    }

    /// A player's game came by a link. The first one counts.
    pub fn video_came(&self, me: &Account, slug: &str) -> R<Value> {
        let (who, game) = self.video_link(slug, false)?;
        if who.user_id != me.user_id {
            let fresh = me.created > now() - FRESH;
            self.db().execute("INSERT INTO video_came (account, creator, fresh, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING", params![me.user_id, who.user_id, fresh as i64, now()])?;
        }
        Ok(json!({ "game": game }))
    }

    /// Forgets who used names a year ago. With the other chores.
    pub fn video_chores(&self) -> R<()> {
        let db = self.db();
        db.execute("UPDATE masks SET account = '' WHERE ended > 0 AND ended < ?1 AND account <> ''", [now() - KNOWN])?;
        db.execute("UPDATE masks SET ended = ?1 WHERE ended = 0 AND NOT EXISTS (SELECT 1 FROM video_creators v WHERE v.account = masks.account AND v.until > ?1 AND v.incognito > ?1)", [now()])?;
        db.execute("DELETE FROM video_asks WHERE state <> 'waiting' AND decided < ?1", [now() - KNOWN])?;
        Ok(())
    }
}

fn came(db: &Connection, creator: &str) -> R<Came> {
    let opens = db.query_row("SELECT COALESCE(SUM(opens), 0)::BIGINT FROM video_opens WHERE creator = ?1", [creator], |r| r.get(0))?;
    let (players, fresh) = db.query_row("SELECT COUNT(*), COUNT(*) FILTER (WHERE fresh = 1) FROM video_came WHERE creator = ?1", [creator], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let stayed = db.query_row("SELECT COUNT(*) FROM video_came v JOIN last_on l ON l.account = v.account WHERE v.creator = ?1 AND v.fresh = 1 AND l.at > v.at + ?2", params![creator, 7 * DAY], |r| r.get(0))?;
    Ok(Came { opens, players, fresh, stayed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::tests::{account, app};

    fn ask(incognito: bool) -> Apply {
        Apply { channel: "https://videos.example/@mo".into(), makes: "Tours of small games".into(), age: "18".into(), incognito, why: "People stop playing to say hello".into(), ..Default::default() }
    }

    #[tokio::test]
    async fn two_yeses_make_a_hidden_video_creator_our_servers_only_know_by_a_made_up_name() {
        let (app, dir) = app();
        let (mo, ada) = (account(&app, "mo", false), account(&app, "ada", false));
        assert_eq!(app.video_apply(&mo, &Apply { channel: "mo".into(), ..ask(true) }).unwrap_err().status, 400);
        assert_eq!(app.video_apply(&mo, &Apply { age: "13".into(), ..ask(true) }).unwrap_err().status, 400, "a parent has to agree");
        assert!(app.video_apply(&mo, &ask(true)).unwrap().starts_with("potluck-"));
        assert_eq!(app.video_apply(&mo, &ask(true)).unwrap_err().status, 409);
        let id = app.video_asks(false).unwrap()[0].id;
        assert_eq!(app.video_decide("@staff", id, false, false, "").unwrap_err().status, 400, "a no has a reason");
        app.video_decide("@staff", id, true, false, "").unwrap();
        assert_eq!(app.video_mask(&mo, true, false).unwrap_err().status, 403, "the program alone isn't incognito");
        app.video_apply(&mo, &ask(true)).unwrap();
        app.video_decide("@staff", app.video_asks(false).unwrap()[0].id, true, true, "").unwrap();

        app.db().execute("INSERT INTO servers (owner, token_hash, name, address, official, last_seen, created) VALUES (?1, 'x', 'Ours', 'wss://play.example', 1, ?2, 0)", params![ada.user_id, now()]).unwrap();
        let v = app.video_mask(&mo, true, false).unwrap();
        let handle = v["mask"]["handle"].as_str().unwrap().to_string();
        let says = |pass: String| {
            use base64::Engine;
            serde_json::from_slice::<Value>(&base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(pass.split('.').next().unwrap()).unwrap()).unwrap()
        };
        let p = says(app.pass(&mo, "wss://play.example/").unwrap());
        assert_eq!((p["handle"].as_str(), p["quiet"].as_bool()), (Some(handle.as_str()), Some(true)));
        assert!(!p.to_string().contains("mo\""));
        assert!(!app.ask_first(&mo, "wss://play.example").unwrap());
        assert!(app.ask_first(&mo, "wss://elsewhere.example").unwrap());
        assert_eq!(says(app.pass(&mo, "wss://elsewhere.example").unwrap())["handle"], "mo");

        // asking a made-up name to be friends looks like asking anyone, and
        // blocking it blocks who's behind it without saying who
        assert_eq!(app.ask_by_name(&ada, &handle).unwrap().handle, handle);
        assert_eq!(app.ask_by_name(&mo, "ada").unwrap_err().status, 403, "nothing private while hidden");
        app.block(&ada, &handle).unwrap();
        assert!(crate::friends::blocked_between(&app.db(), &ada.user_id, &mo.user_id).unwrap());
        assert_eq!(app.friends_page(&ada).unwrap().blocked[0].handle, handle);
        app.unblock(&ada, &handle).unwrap();
        assert!(!crate::friends::blocked_between(&app.db(), &ada.user_id, &mo.user_id).unwrap());

        // staff can always tell, and it's written down
        assert_eq!(app.video_look_up("@staff", &handle, "").unwrap_err().status, 400);
        assert_eq!(app.video_look_up("@staff", &handle, "report 4").unwrap()[0].1, "mo");
        // three new names a day, and the last one stays theirs
        app.video_mask(&mo, true, true).unwrap();
        app.video_mask(&mo, true, true).unwrap();
        assert_eq!(app.video_mask(&mo, true, true).unwrap_err().status, 429);
        app.video_end("@staff", "mo", "incognito").unwrap();
        assert!(mask_of(&app.db(), &mo.user_id).unwrap().is_none());
        assert_eq!(says(app.pass(&mo, "wss://play.example").unwrap())["handle"], "mo");
        assert_eq!(app.video_mask(&mo, true, false).unwrap_err().status, 403);
        // nobody new gets the name
        assert_ne!(crate::db::free_handle(&app.db(), &handle).unwrap(), handle);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_link_counts_who_came_once_and_only_as_totals() {
        let (app, dir) = app();
        let (mo, ada) = (account(&app, "mo", false), account(&app, "ada", false));
        assert!(app.video_link("mo", true).is_err());
        app.video_apply(&mo, &ask(false)).unwrap();
        app.video_decide("@staff", app.video_asks(false).unwrap()[0].id, true, true, "").unwrap();
        assert_eq!(app.video_state(&mo).unwrap()["incognito"], 0, "it wasn't asked for");
        app.video_link("mo", true).unwrap();
        app.video_link("MO", true).unwrap();
        app.video_came(&ada, "mo").unwrap();
        app.video_came(&ada, "mo").unwrap();
        app.video_came(&mo, "mo").unwrap();
        let came = came(&app.db(), &mo.user_id).unwrap();
        assert_eq!((came.opens, came.players), (2, 1));
        let _ = std::fs::remove_dir_all(dir);
    }
}
