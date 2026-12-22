//! Friends: each account has a friend code to give out (in person, or in a
//! message), and typing someone's code or their username sends them a
//! request. Two players are friends once the other says yes, and either can
//! remove or block the other. Younger players are asked, and ask, by code
//! only, which keeps their friends to people they (and a parent) know; asking
//! one by username looks the same as asking anyone, and never arrives.
//! `limits` says how often anyone may ask, and how long after a no. The
//! parent's OK for a younger player's new friends happens in their game,
//! behind the parent PIN; the market never sees the PIN.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::sql::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::codes;
use crate::limits::{self, Doing, DAY};
use crate::db::{self, now, Account};
use crate::market::{fail, App, R};

/// Letters in a friend code, shown as two groups of four.
pub const LENGTH: usize = 8;
/// Friends one account may have.
const MAX_FRIENDS: i64 = 200;
/// New requests a player sees in a day; the rest wait behind one line.
const SEEN_A_DAY: i64 = 10;
/// Most creations one page of the friends' market holds.
pub const FRIENDS_PAGE: i64 = 40;
/// Codes that aren't anyone's one account may type in an hour.
const TRIES: u32 = 20;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS friend_codes (
    account TEXT PRIMARY KEY REFERENCES accounts(user_id),
    code TEXT NOT NULL UNIQUE,
    created BIGINT NOT NULL
);
-- both ways round: (a, b) and (b, a)
CREATE TABLE IF NOT EXISTS friends (
    a TEXT NOT NULL REFERENCES accounts(user_id),
    b TEXT NOT NULL REFERENCES accounts(user_id),
    since BIGINT NOT NULL,
    PRIMARY KEY (a, b)
);
CREATE TABLE IF NOT EXISTS friend_requests (
    id BIGSERIAL PRIMARY KEY,
    sender TEXT NOT NULL REFERENCES accounts(user_id),
    receiver TEXT NOT NULL REFERENCES accounts(user_id),
    created BIGINT NOT NULL,
    UNIQUE (sender, receiver)
);
CREATE INDEX IF NOT EXISTS friend_requests_receiver ON friend_requests(receiver);
CREATE TABLE IF NOT EXISTS blocks (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    blocked TEXT NOT NULL REFERENCES accounts(user_id),
    created BIGINT NOT NULL,
    PRIMARY KEY (account, blocked)
);
"#;

/// Someone on a player's friends page.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Person {
    pub handle: String,
    pub name: String,
    /// Friends since, or when the request was sent.
    pub since: i64,
}

/// A request waiting for an answer.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Request {
    pub id: i64,
    pub handle: String,
    pub name: String,
    pub sent: i64,
    /// Under 13: the game asks a parent before saying yes.
    pub young: bool,
    /// Past the first ten that day: shown behind "More requests".
    pub more: bool,
}

/// Everything on a player's friends page.
#[derive(Clone, Debug, Serialize)]
pub struct Page {
    pub code: String,
    pub friends: Vec<Person>,
    /// Requests sent to this player.
    pub asking: Vec<Request>,
    /// Requests this player sent, still waiting.
    pub asked: Vec<Person>,
    pub blocked: Vec<Person>,
}

/// What typing a friend code did.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Added {
    pub handle: String,
    pub name: String,
    /// They'd asked first, so now you're friends; otherwise it's a request.
    pub friends: bool,
}

pub fn are_friends(db: &Connection, a: &str, b: &str) -> crate::sql::Result<bool> {
    db.prepare_cached("SELECT 1 FROM friends WHERE a = ?1 AND b = ?2")?.exists(params![a, b])
}

/// Either has blocked the other.
pub fn blocked_between(db: &Connection, a: &str, b: &str) -> crate::sql::Result<bool> {
    db.prepare_cached("SELECT 1 FROM blocks WHERE (account = ?1 AND blocked = ?2) OR (account = ?2 AND blocked = ?1)")?.exists(params![a, b])
}

fn tries() -> &'static Mutex<HashMap<String, (u32, i64)>> {
    static TRIED: OnceLock<Mutex<HashMap<String, (u32, i64)>>> = OnceLock::new();
    TRIED.get_or_init(Default::default)
}

fn too_many(who: &str) -> bool {
    let mut t = tries().lock().unwrap();
    let n = now();
    t.retain(|_, (_, first)| *first > n - 3600);
    t.get(who).is_some_and(|(count, _)| *count >= TRIES)
}

fn missed(who: &str) {
    tries().lock().unwrap().entry(who.to_string()).or_insert((0, now())).0 += 1;
}

fn people(db: &Connection, sql: &str, me: &str) -> crate::sql::Result<Vec<Person>> {
    let mut st = db.prepare(sql)?;
    let list = st.query_map([me], |r| Ok(Person { handle: r.get(0)?, name: r.get(1)?, since: r.get(2)? }))?.collect();
    list
}

impl App {
    /// This account's friend code, made the first time it's asked for.
    pub fn friend_code(&self, me: &Account) -> R<String> {
        let db = self.db();
        if let Some(code) = db.query_row("SELECT code FROM friend_codes WHERE account = ?1", [&me.user_id], |r| r.get(0)).optional()? {
            return Ok(code);
        }
        self.make_friend_code(&db, me)
    }

    /// A new friend code: the old one stops working, and friends stay friends.
    pub fn new_friend_code(&self, me: &Account) -> R<String> {
        let db = self.db();
        limits::take(&db, me, Doing::FriendCode, "")?;
        self.make_friend_code(&db, me)
    }

    fn make_friend_code(&self, db: &Connection, me: &Account) -> R<String> {
        for _ in 0..8 {
            let code = codes::letters(LENGTH);
            let taken = db.prepare_cached("SELECT 1 FROM friend_codes WHERE code = ?1")?.exists([&code])?;
            if taken {
                continue;
            }
            db.execute(
                "INSERT INTO friend_codes (account, code, created) VALUES (?1, ?2, ?3) ON CONFLICT(account) DO UPDATE SET code = excluded.code, created = excluded.created",
                params![me.user_id, code, now()],
            )?;
            return Ok(code);
        }
        fail(500, "couldn't make a code: try again")
    }

    pub fn friends_page(&self, me: &Account) -> R<Page> {
        let code = self.friend_code(me)?;
        let db = self.db();
        let friends = people(&db, "SELECT a.handle, a.name, f.since FROM friends f JOIN accounts a ON a.user_id = f.b WHERE f.a = ?1 ORDER BY lower(a.name)", &me.user_id)?;
        let mut st = db.prepare("SELECT r.id, a.handle, a.name, r.created, a.young, ROW_NUMBER() OVER (PARTITION BY r.created / 86400 ORDER BY r.created, r.id) FROM friend_requests r JOIN accounts a ON a.user_id = r.sender WHERE r.receiver = ?1 AND r.unseen = 0 AND a.banned = 0 ORDER BY r.created")?;
        let asking = st.query_map([&me.user_id], |r| Ok(Request { id: r.get(0)?, handle: r.get(1)?, name: r.get(2)?, sent: r.get(3)?, young: r.get(4)?, more: r.get::<_, i64>(5)? > SEEN_A_DAY }))?.collect::<Result<Vec<_>, _>>()?;
        let asked = people(&db, "SELECT a.handle, CASE WHEN r.by_name = 1 THEN '@' || a.handle ELSE a.name END, r.created FROM friend_requests r JOIN accounts a ON a.user_id = r.receiver WHERE r.sender = ?1 ORDER BY r.created", &me.user_id)?;
        let blocked = people(&db, "SELECT CASE WHEN b.seen_as = '' THEN a.handle ELSE lower(b.seen_as) END, CASE WHEN b.seen_as = '' THEN a.name ELSE b.seen_as END, b.created FROM blocks b JOIN accounts a ON a.user_id = b.blocked WHERE b.account = ?1 ORDER BY lower(a.name)", &me.user_id)?;
        Ok(Page { code, friends, asking, asked, blocked })
    }

    /// What this player's friends have made, newest first: the market in
    /// the game. A creation shows while it's loadable and not taken down,
    /// whether it's listed to everyone or shared by code, since friends are
    /// who the code goes to. A younger player sees only what a moderator
    /// checked for all ages (the rest still loads by its code). Filters:
    /// `kind` and a friend's `handle`; pages by `offset`.
    pub fn friends_creations(&self, me: &Account, kind: &str, handle: &str, offset: i64, limit: i64) -> R<(Vec<serde_json::Value>, bool)> {
        let kind = if crate::checks::KINDS.contains(&kind) { kind } else { "" };
        let limit = limit.clamp(1, FRIENDS_PAGE);
        let db = self.db();
        let young = me.young as i64;
        let list = db::creations_where(
            &db,
            "WHERE c.owner IN (SELECT b FROM friends WHERE a = ?1) AND a.banned = 0 AND c.listing IN ('listed', 'unlisted', 'waiting') AND c.base IS NULL \
             AND (?2 = '' OR c.kind = ?2) AND (?3 = '' OR a.handle = ?3) \
             AND EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.state != 'held') \
             AND (?4 = 0 OR EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.all_ages = 1 AND v.state = 'ok')) \
             ORDER BY c.updated DESC, c.id DESC LIMIT ?5 OFFSET ?6",
            &[&me.user_id, &kind, &handle, &young, &(limit + 1), &offset.max(0)],
        )?;
        let more = list.len() as i64 > limit;
        let out = list
            .iter()
            .take(limit as usize)
            .map(|c| if me.young { c.clone().checked() } else { c.clone() })
            .map(|c| {
                serde_json::json!({
                    "code": c.code, "pretty": codes::pretty(&c.code), "name": c.name, "kind": c.kind, "about": c.about,
                    "by": c.maker, "handle": c.handle, "version": c.latest, "stars": c.stars, "remixes": c.remixes,
                    "cover": !c.cover.is_empty(), "all_ages": c.all_ages, "updated": c.updated,
                })
            })
            .collect();
        Ok((out, more))
    }

    /// Someone's friend code, typed: a request to them, or friends at once
    /// when they'd already asked.
    pub fn add_friend(&self, me: &Account, code: &str) -> R<Added> {
        if too_many(&me.user_id) {
            return fail(429, "that's a lot of codes that aren't anyone's: wait an hour and try again");
        }
        let typed = code.trim();
        let code = codes::clean(typed);
        let db = self.db();
        let them: Option<String> = if !typed.starts_with('@') && code.len() == LENGTH { db.query_row("SELECT account FROM friend_codes WHERE code = ?1", [&code], |r| r.get(0)).optional()? } else { None };
        let Some(them) = them else {
            drop(db);
            // not a code: someone's username, for players who may ask that way
            if !me.young && !typed.is_empty() {
                return self.ask_by_name(me, typed);
            }
            missed(&me.user_id);
            return fail(404, if typed.starts_with('@') { "ask them for their friend code: players under 13 make friends by code" } else { "that isn't anyone's friend code: check it with them" });
        };
        let other = db::account(&db, &them)?.ok_or(crate::market::Fail { status: 404, message: "that account has gone".into() })?;
        if them == me.user_id {
            return fail(409, "that's your own code: give it to a friend");
        }
        if other.banned || me.banned {
            return fail(403, "that code can't be used");
        }
        if blocked_between(&db, &me.user_id, &them)? {
            // the same answer as a wrong code: a block isn't something to find out
            return fail(404, "that isn't anyone's friend code: check it with them");
        }
        if are_friends(&db, &me.user_id, &them)? {
            return fail(409, format!("you're already friends with {}", other.name));
        }
        // a no stands, whichever way they're asked
        if let Some(until) = limits::waiting(&db, &me.user_id, &them)? {
            return fail(409, too_soon(&other.name, until));
        }
        let tx = db.unchecked_transaction()?;
        let theirs: Option<i64> = tx.query_row("SELECT id FROM friend_requests WHERE sender = ?1 AND receiver = ?2", params![them, me.user_id], |r| r.get(0)).optional()?;
        let friends = if theirs.is_some() {
            befriend(&tx, &me.user_id, &them)?;
            true
        } else {
            let waiting: i64 = tx.query_row("SELECT COUNT(*) FROM friend_requests WHERE sender = ?1", [&me.user_id], |r| r.get(0))?;
            if waiting >= limits::most_waiting(&tx, me)? {
                return fail(409, "you have a lot of requests waiting for an answer already");
            }
            limits::clear_wait(&tx, &them, &me.user_id)?;
            // a code they were given, so one that wasn't arriving does now
            tx.execute("INSERT INTO friend_requests (sender, receiver, created) VALUES (?1, ?2, ?3) ON CONFLICT (sender, receiver) DO UPDATE SET unseen = 0, by_name = 0", params![me.user_id, them, now()])?;
            false
        };
        db::log(&tx, &me.user_id, if friends { "friends" } else { "friend_request" }, &other.handle, "");
        tx.commit()?;
        Ok(Added { handle: other.handle, name: other.name, friends })
    }

    /// Someone's username, typed or picked from who's here: a request to
    /// them, or friends at once when they'd already asked. The answer says
    /// nothing about them: a child, someone who takes requests by code only
    /// and someone who blocked this player all look like anyone else.
    pub fn ask_by_name(&self, me: &Account, handle: &str) -> R<Added> {
        if too_many(&me.user_id) {
            return fail(429, "that's a lot of names that aren't anyone's: wait an hour and try again");
        }
        if me.young {
            return fail(403, "ask them for their friend code: players under 13 make friends by code");
        }
        if me.banned {
            return fail(403, "you can't ask anyone just now");
        }
        let handle = handle.trim().trim_start_matches('@').to_lowercase();
        let db = self.db();
        crate::video::not_hidden(&db, me)?;
        // a made-up name looks like anyone else's: asked, and never answered
        if let Some((_, mask)) = crate::video::behind(&db, &handle)? {
            limits::take(&db, me, Doing::Ask, &mask.handle)?;
            return Ok(Added { handle: mask.handle.clone(), name: mask.handle, friends: false });
        }
        let Some(other) = db::account_by_handle(&db, &handle)?.filter(|a| !a.banned) else {
            missed(&me.user_id);
            return fail(404, "nobody has that username or friend code: check it with them");
        };
        let them = &other.user_id;
        if *them == me.user_id {
            return fail(409, "that's you");
        }
        if are_friends(&db, &me.user_id, them)? {
            return fail(409, format!("you're already friends with {}", other.name));
        }
        let mine: bool = db.prepare_cached("SELECT 1 FROM blocks WHERE account = ?1 AND blocked = ?2")?.exists(params![me.user_id, them])?;
        if mine {
            return fail(409, format!("you blocked @{handle}: unblock them first"));
        }
        let theirs: bool = db.prepare_cached("SELECT 1 FROM friend_requests WHERE sender = ?1 AND receiver = ?2 AND unseen = 0")?.exists(params![them, me.user_id])?;
        let tx = db.unchecked_transaction()?;
        if theirs {
            befriend(&tx, &me.user_id, them)?;
            db::log(&tx, &me.user_id, "friends", &other.handle, "");
            tx.commit()?;
            return Ok(Added { handle: other.handle, name: other.name, friends: true });
        }
        let already: bool = tx.prepare_cached("SELECT 1 FROM friend_requests WHERE sender = ?1 AND receiver = ?2")?.exists(params![me.user_id, them])?;
        if already {
            return fail(409, format!("you've asked @{handle} already"));
        }
        let blocked = blocked_between(&tx, &me.user_id, them)?;
        if let Some(until) = limits::waiting(&tx, &me.user_id, them)?.filter(|_| !blocked) {
            return fail(409, too_soon(&format!("@{handle}"), until));
        }
        let waiting: i64 = tx.query_row("SELECT COUNT(*) FROM friend_requests WHERE sender = ?1", [&me.user_id], |r| r.get(0))?;
        if waiting >= limits::most_waiting(&tx, me)? {
            return fail(409, "you have a lot of requests waiting for an answer already");
        }
        limits::take(&tx, me, Doing::Ask, them)?;
        let open = match crate::privacy::of(&tx, &other)?.asks {
            crate::privacy::Asks::Anyone => true,
            crate::privacy::Asks::Played => crate::privacy::have_met(&tx, &me.user_id, them)?,
            crate::privacy::Asks::Code => false,
        };
        let unseen = blocked || !open || other.young;
        if !unseen {
            limits::clear_wait(&tx, them, &me.user_id)?;
        }
        tx.execute("INSERT INTO friend_requests (sender, receiver, created, by_name, unseen) VALUES (?1, ?2, ?3, 1, ?4)", params![me.user_id, them, now(), unseen as i64])?;
        db::log(&tx, &me.user_id, "friend_request", &other.handle, "by username");
        tx.commit()?;
        Ok(Added { name: format!("@{}", other.handle), handle: other.handle, friends: false })
    }

    /// No to every request that's waiting behind "More requests".
    pub fn no_to_more(&self, me: &Account) -> R<usize> {
        let more: Vec<i64> = self.friends_page(me)?.asking.iter().filter(|r| r.more).map(|r| r.id).collect();
        for id in &more {
            self.answer_friend(me, *id, false)?;
        }
        Ok(more.len())
    }

    /// Yes or no to a request someone sent this player.
    pub fn answer_friend(&self, me: &Account, id: i64, yes: bool) -> R<Option<Person>> {
        let db = self.db();
        let sender: Option<String> = db.query_row("SELECT sender FROM friend_requests WHERE id = ?1 AND receiver = ?2 AND unseen = 0", params![id, me.user_id], |r| r.get(0)).optional()?;
        let Some(sender) = sender else { return fail(404, "that request has gone") };
        let tx = db.unchecked_transaction()?;
        tx.execute("DELETE FROM friend_requests WHERE id = ?1", [id])?;
        let out = if yes {
            befriend(&tx, &me.user_id, &sender)?;
            db::account(&tx, &sender)?.map(|a| Person { handle: a.handle, name: a.name, since: now() })
        } else {
            limits::said_no(&tx, &sender, &me.user_id)?;
            None
        };
        tx.commit()?;
        Ok(out)
    }

    /// No longer friends, from either side.
    pub fn remove_friend(&self, me: &Account, handle: &str) -> R<()> {
        let db = self.db();
        let Some(other) = db::account_by_handle(&db, handle.trim_start_matches('@'))? else { return fail(404, "nobody has that name on the market") };
        let n = db.execute("DELETE FROM friends WHERE (a = ?1 AND b = ?2) OR (a = ?2 AND b = ?1)", params![me.user_id, other.user_id])?;
        let back = db.execute("DELETE FROM friend_requests WHERE sender = ?1 AND receiver = ?2", params![me.user_id, other.user_id])?;
        if n > 0 {
            // they can't ask to come back for a while; this player can ask any time
            limits::wait(&db, &other.user_id, &me.user_id, 30 * DAY)?;
        } else if back > 0 {
            limits::wait(&db, &me.user_id, &other.user_id, DAY)?;
            return Ok(());
        }
        db.execute("DELETE FROM world_invites WHERE friend = ?2 AND world IN (SELECT code FROM worlds WHERE owner = ?1)", params![me.user_id, other.user_id])?;
        db.execute("DELETE FROM world_invites WHERE friend = ?1 AND world IN (SELECT code FROM worlds WHERE owner = ?2)", params![me.user_id, other.user_id])?;
        if n == 0 {
            return fail(404, "you weren't friends");
        }
        db::log(&db, &me.user_id, "unfriend", &other.handle, "");
        Ok(())
    }

    /// Ends a friendship and any request, and stops them sending another or
    /// joining this player's worlds.
    pub fn block(&self, me: &Account, handle: &str) -> R<()> {
        let db = self.db();
        let (other, seen_as) = someone(&db, handle)?;
        if other.user_id == me.user_id {
            return fail(409, "that's you");
        }
        let tx = db.unchecked_transaction()?;
        tx.execute("DELETE FROM friends WHERE (a = ?1 AND b = ?2) OR (a = ?2 AND b = ?1)", params![me.user_id, other.user_id])?;
        tx.execute("DELETE FROM friend_requests WHERE (sender = ?1 AND receiver = ?2) OR (sender = ?2 AND receiver = ?1)", params![me.user_id, other.user_id])?;
        tx.execute("DELETE FROM world_invites WHERE (friend = ?2 AND world IN (SELECT code FROM worlds WHERE owner = ?1)) OR (friend = ?1 AND world IN (SELECT code FROM worlds WHERE owner = ?2))", params![me.user_id, other.user_id])?;
        crate::follows::part(&tx, &me.user_id, &other.user_id)?;
        limits::complaint(&tx, &me.user_id, &other.user_id)?;
        tx.execute("INSERT INTO blocks (account, blocked, created, seen_as) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING", params![me.user_id, other.user_id, now(), seen_as])?;
        db::log(&tx, &me.user_id, "block", &other.handle, "");
        tx.commit()?;
        drop(db);
        self.parted(me, &other.user_id);
        Ok(())
    }

    pub fn unblock(&self, me: &Account, handle: &str) -> R<()> {
        let db = self.db();
        let (other, _) = someone(&db, handle)?;
        if db.execute("DELETE FROM blocks WHERE account = ?1 AND blocked = ?2", params![me.user_id, other.user_id])? > 0 {
            limits::wait(&db, &other.user_id, &me.user_id, 7 * DAY)?;
        }
        Ok(())
    }
}

/// Whoever has a handle, or plays under it (then with the name they go by):
/// blocking a made-up name blocks who's behind it, and says nothing more.
fn someone(db: &Connection, handle: &str) -> R<(Account, String)> {
    let handle = handle.trim_start_matches('@');
    if let Some((account, mask)) = crate::video::behind(db, handle)? {
        if let Some(a) = db::account(db, &account)? {
            return Ok((a, mask.name));
        }
    }
    match db::account_by_handle(db, handle)? {
        Some(a) => Ok((a, String::new())),
        None => fail(404, "nobody has that name on the market"),
    }
}

fn too_soon(name: &str, until: i64) -> String {
    if until >= limits::FOREVER {
        return format!("{name} has said no. They can still ask you");
    }
    format!("it's too soon to ask {name} again: you can {}, and they can ask you any time", limits::when(until - now()))
}

pub(crate) fn befriend(db: &Connection, a: &str, b: &str) -> R<()> {
    for who in [a, b] {
        let n: i64 = db.query_row("SELECT COUNT(*) FROM friends WHERE a = ?1", [who], |r| r.get(0))?;
        if n >= MAX_FRIENDS {
            return fail(409, "one of you has as many friends as the market keeps");
        }
    }
    let t = now();
    for (x, y) in [(a, b), (b, a)] {
        limits::went(db, x, y, true)?;
        db.execute("DELETE FROM waits WHERE account = ?1 AND target = ?2", params![x, y])?;
    }
    db.execute("INSERT INTO friends (a, b, since) VALUES (?1, ?2, ?3), (?2, ?1, ?3) ON CONFLICT DO NOTHING", params![a, b, t])?;
    db.execute("DELETE FROM friend_requests WHERE (sender = ?1 AND receiver = ?2) OR (sender = ?2 AND receiver = ?1)", params![a, b])?;
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// An account that's been here a while and played this long on servers
    /// the market measures.
    pub fn settle(app: &App, who: &str, seconds: i64) {
        app.db().execute("UPDATE accounts SET measured = ?2 WHERE user_id = ?1", params![who, seconds]).unwrap();
    }
}
