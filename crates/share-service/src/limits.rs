//! One limiter for everything that can be overdone: friend requests,
//! invites, votes, reports, listings. Every action has an allowance for a
//! day that grows with how long an account has been a good neighbor (its
//! standing), a short burst limit, and a wait before doing it to the same
//! person or creation again; and an account people keep blocking or
//! reporting is paused, longer each time. It all lives in PostgreSQL, so a
//! restart forgets nothing.
//!
//! Blocking someone, reporting danger and leaving never go through here in
//! a way that stops them.

use serde::Serialize;

use crate::db::{now, Account};
use crate::market::{fail, R};
use crate::sql::{params, Connection, OptionalExtension};

pub const SCHEMA: &str = r#"
-- what accounts did, for counting; kept 120 days
CREATE TABLE IF NOT EXISTS doings (
    id BIGSERIAL PRIMARY KEY,
    account TEXT NOT NULL REFERENCES accounts(user_id),
    action TEXT NOT NULL,
    -- who or what it was done to
    target TEXT NOT NULL,
    at BIGINT NOT NULL,
    -- for a friend request: 1 it was accepted, -1 it wasn't
    went BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS doings_account ON doings(account, action, at);
CREATE INDEX IF NOT EXISTS doings_target ON doings(target, action, at);
-- waits before one account may do something to another again
CREATE TABLE IF NOT EXISTS waits (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    target TEXT NOT NULL,
    until BIGINT NOT NULL,
    -- how many times they've been told no
    noes BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (account, target)
);
-- accounts that can't ask or invite anyone for now
CREATE TABLE IF NOT EXISTS pauses (
    account TEXT PRIMARY KEY REFERENCES accounts(user_id),
    until BIGINT NOT NULL,
    step BIGINT NOT NULL,
    since BIGINT NOT NULL,
    why TEXT NOT NULL
);
"#;

pub const DAY: i64 = 86_400;
/// Never, as a time.
pub const FOREVER: i64 = i64::MAX / 2;
/// How long what accounts did is kept.
const KEPT: i64 = 120 * DAY;
/// A pause is forgotten, and the next starts from the shortest, after this
/// long without another.
const FORGOTTEN: i64 = 90 * DAY;
/// How long each pause lasts; past the last, a moderator looks.
const PAUSES: [i64; 3] = [DAY, 3 * DAY, 7 * DAY];
/// This many different people blocking or reporting an account within a week
/// of being asked by it pauses it.
const COMPLAINTS: i64 = 3;

/// How far an account is trusted, worked out here from what the market
/// measured and never from what a game says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// Its first week, or under three hours played on servers we measure.
    New,
    Regular,
    /// Earned: time played, requests people accept, no trouble.
    Trusted,
}

/// Something that's limited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Asking to be friends by username.
    Ask,
    Invite,
    Follow,
    Vote,
    Favorite,
    Report,
    Suggest,
    List,
    Rename,
    FriendCode,
    /// Telling how a visit to Discover went.
    Saw,
    /// Getting something a game offers.
    Get,
}

struct Rule {
    key: &'static str,
    /// New, regular, trusted: how many a day.
    day: [i64; 3],
    /// At most this many in this many seconds.
    burst: (i64, i64),
    /// To the same one: at most this many in this many seconds.
    same: (i64, i64),
    /// "You can ask more people".
    more: &'static str,
}

impl Doing {
    pub const ALL: [Doing; 12] = [Doing::Ask, Doing::Invite, Doing::Follow, Doing::Vote, Doing::Favorite, Doing::Report, Doing::Suggest, Doing::List, Doing::Rename, Doing::FriendCode, Doing::Saw, Doing::Get];

    fn rule(self) -> Rule {
        const NONE: (i64, i64) = (i64::MAX, 1);
        let r = |key, day, burst, same, more| Rule { key, day, burst, same, more };
        match self {
            Doing::Ask => r("ask", [5, 20, 40], (5, 600), NONE, "ask more people"),
            Doing::Invite => r("invite", [15, 30, 60], (10, 600), (1, 600), "invite more people"),
            Doing::Follow => r("follow", [30, 60, 120], (20, 600), (2, DAY), "follow more makers"),
            Doing::Vote => r("vote", [30, 100, 200], (20, 600), (2, DAY), "vote on this"),
            Doing::Favorite => r("favorite", [60, 200, 400], (40, 600), (4, DAY), "change this favorite"),
            Doing::Report => r("report", [10, 10, 20], (10, 3600), NONE, "report more"),
            Doing::Suggest => r("suggest", [3, 10, 20], (5, 600), (3, DAY), "suggest more changes"),
            Doing::List => r("list", [3, 5, 20], NONE, NONE, "share something new to Everyone"),
            Doing::Rename => r("rename", [3, 3, 3], NONE, NONE, "change your name or picture"),
            Doing::Saw => r("saw", [60, 60, 60], (6, 600), NONE, "tell us more"),
            Doing::Get => r("get", [30, 60, 100], (10, 600), (10, DAY), "get more things"),
            Doing::FriendCode => r("friend_code", [3, 3, 3], NONE, NONE, "make a new friend code"),
        }
    }

    pub fn key(self) -> &'static str {
        self.rule().key
    }
}

fn count(db: &Connection, who: &str, key: &str, target: Option<&str>, since: i64) -> crate::sql::Result<i64> {
    match target {
        Some(t) => db.query_row("SELECT COUNT(*) FROM doings WHERE account = ?1 AND action = ?2 AND target = ?3 AND at > ?4", params![who, key, t, since], |r| r.get(0)),
        None => db.query_row("SELECT COUNT(*) FROM doings WHERE account = ?1 AND action = ?2 AND at > ?3", params![who, key, since], |r| r.get(0)),
    }
}

/// How many of the last twenty requests that were answered (or ran out) were
/// accepted, and how many those are.
fn accepted(db: &Connection, who: &str) -> crate::sql::Result<(i64, i64)> {
    db.query_row("SELECT COALESCE(SUM(CASE WHEN went > 0 THEN 1 ELSE 0 END), 0), COUNT(*) FROM (SELECT went FROM doings WHERE account = ?1 AND action = 'ask' AND went != 0 ORDER BY at DESC LIMIT 20) x", [who], |r| Ok((r.get(0)?, r.get(1)?)))
}

pub fn standing(db: &Connection, a: &Account) -> R<Standing> {
    let t = now();
    let measured: i64 = db.query_row("SELECT measured FROM accounts WHERE user_id = ?1", [&a.user_id], |r| r.get(0))?;
    if a.moderator || a.trusted {
        return Ok(Standing::Trusted);
    }
    if t - a.created < 7 * DAY || measured < 3 * 3600 {
        return Ok(Standing::New);
    }
    let (yes, of) = accepted(db, &a.user_id)?;
    let trouble = db.query_row("SELECT 1 FROM pauses WHERE account = ?1 AND since > ?2", params![a.user_id, t - FORGOTTEN], |_| Ok(())).optional()?.is_some();
    let earned = t - a.created > 30 * DAY && measured > 20 * 3600 && yes >= 5 && yes * 2 >= of && !trouble;
    Ok(if earned { Standing::Trusted } else { Standing::Regular })
}

/// How many a day an account may do of something now.
pub fn allowance(db: &Connection, a: &Account, what: Doing) -> R<i64> {
    let mut n = what.rule().day[standing(db, a)? as usize];
    if matches!(what, Doing::Ask | Doing::Invite) {
        // a rank bought one day adds a little room, and only while there's no
        // trouble; it never shortens a wait
        if paused(db, &a.user_id)?.is_none() {
            let extra: i64 = db.query_row("SELECT extra_asks FROM accounts WHERE user_id = ?1", [&a.user_id], |r| r.get(0))?;
            n += extra.clamp(0, 10);
        }
        let (yes, of) = accepted(db, &a.user_id)?;
        if what == Doing::Ask && of >= 20 && yes * 5 < of {
            n = (n / 2).max(1);
        }
    }
    Ok(n)
}

/// Requests an account may have waiting for an answer at once.
pub fn most_waiting(db: &Connection, a: &Account) -> R<i64> {
    let extra: i64 = db.query_row("SELECT extra_asks FROM accounts WHERE user_id = ?1", [&a.user_id], |r| r.get(0))?;
    Ok([10, 30, 50][standing(db, a)? as usize] + extra.clamp(0, 10))
}

/// "in 5 minutes", "in 3 hours", "tomorrow", "in 12 days".
pub fn when(secs: i64) -> String {
    match secs {
        ..=90 => "in a minute".into(),
        91..=5400 => format!("in {} minutes", (secs + 59) / 60),
        5401..=64_800 => format!("in {} hours", (secs + 3599) / 3600),
        64_801..=100_000 => "tomorrow".into(),
        _ => format!("in {} days", (secs + DAY - 1) / DAY),
    }
}

/// An account's pause, while it lasts: until when.
pub fn paused(db: &Connection, who: &str) -> R<Option<i64>> {
    Ok(db.query_row("SELECT until FROM pauses WHERE account = ?1 AND until > ?2", params![who, now()], |r| r.get(0)).optional()?)
}

/// Whether an account may do something now, without doing it.
pub fn may(db: &Connection, a: &Account, what: Doing, target: &str) -> R<()> {
    let (t, rule) = (now(), what.rule());
    if matches!(what, Doing::Ask | Doing::Invite) {
        if let Some(until) = paused(db, &a.user_id)? {
            return fail(429, if until >= FOREVER { "several people said your requests weren't welcome, so a moderator is having a look".to_string() } else { format!("several people said your requests weren't welcome: you can {} {}", rule.more, when(until - t)) });
        }
    }
    let oldest = |since: i64, target: Option<&str>| -> R<i64> {
        Ok(match target {
            Some(x) => db.query_row("SELECT COALESCE(MIN(at), 0) FROM doings WHERE account = ?1 AND action = ?2 AND target = ?3 AND at > ?4", params![a.user_id, rule.key, x, since], |r| r.get(0))?,
            None => db.query_row("SELECT COALESCE(MIN(at), 0) FROM doings WHERE account = ?1 AND action = ?2 AND at > ?3", params![a.user_id, rule.key, since], |r| r.get(0))?,
        })
    };
    if rule.same.0 != i64::MAX && count(db, &a.user_id, rule.key, Some(target), t - rule.same.1)? >= rule.same.0 {
        let again = oldest(t - rule.same.1, Some(target))? + rule.same.1 - t;
        return fail(429, match what {
            Doing::Invite => format!("they have your invitation: you can send another {}", when(again)),
            _ => format!("you've changed your mind about this one already: you can again {}", when(again)),
        });
    }
    if rule.burst.0 != i64::MAX && count(db, &a.user_id, rule.key, None, t - rule.burst.1)? >= rule.burst.0 {
        return fail(429, format!("that's a lot at once: you can {} {}", rule.more, when(oldest(t - rule.burst.1, None)? + rule.burst.1 - t)));
    }
    if count(db, &a.user_id, rule.key, None, t - DAY)? >= allowance(db, a, what)? {
        return fail(429, format!("that's all for today: you can {} {}", rule.more, when(oldest(t - DAY, None)? + DAY - t)));
    }
    Ok(())
}

/// Notes that an account did something, for counting.
pub fn did(db: &Connection, a: &Account, what: Doing, target: &str) -> R<()> {
    db.execute("INSERT INTO doings (account, action, target, at) VALUES (?1, ?2, ?3, ?4)", params![a.user_id, what.key(), target, now()])?;
    Ok(())
}

/// Does something limited: refused in plain words, or noted.
pub fn take(db: &Connection, a: &Account, what: Doing, target: &str) -> R<()> {
    may(db, a, what, target)?;
    did(db, a, what, target)
}

/// Makes `who` wait before asking `target` again; never less than already.
pub fn wait(db: &Connection, who: &str, target: &str, secs: i64) -> R<()> {
    let until = if secs >= FOREVER { FOREVER } else { now() + secs };
    db.execute("INSERT INTO waits (account, target, until) VALUES (?1, ?2, ?3) ON CONFLICT (account, target) DO UPDATE SET until = GREATEST(waits.until, excluded.until)", params![who, target, until])?;
    Ok(())
}

/// Someone said no: 30 days before they can be asked again, and after a
/// second no, never.
pub fn said_no(db: &Connection, who: &str, target: &str) -> R<()> {
    wait(db, who, target, 30 * DAY)?;
    db.execute("UPDATE waits SET noes = noes + 1, until = CASE WHEN noes >= 1 THEN ?3 ELSE until END WHERE account = ?1 AND target = ?2", params![who, target, FOREVER])?;
    went(db, who, target, false)
}

/// How the last request from one to the other went.
pub fn went(db: &Connection, who: &str, target: &str, yes: bool) -> R<()> {
    db.execute("UPDATE doings SET went = ?3 WHERE account = ?1 AND target = ?2 AND action = 'ask' AND went = 0", params![who, target, if yes { 1i64 } else { -1 }])?;
    Ok(())
}

/// Until when one can't ask the other, if they can't.
pub fn waiting(db: &Connection, who: &str, target: &str) -> R<Option<i64>> {
    Ok(db.query_row("SELECT until FROM waits WHERE account = ?1 AND target = ?2 AND until > ?3", params![who, target, now()], |r| r.get(0)).optional()?)
}

/// Asking someone clears whatever kept them from asking back.
pub fn clear_wait(db: &Connection, who: &str, target: &str) -> R<()> {
    db.execute("DELETE FROM waits WHERE account = ?1 AND target = ?2", params![who, target])?;
    Ok(())
}

/// Someone blocked or reported `about`. When enough different people do,
/// within a week of being asked, that account is paused, and longer each time.
pub fn complaint(db: &Connection, by: &str, about: &str) -> R<()> {
    let t = now();
    if count(db, about, "ask", Some(by), t - 7 * DAY)? == 0 {
        return Ok(());
    }
    if count(db, by, "complaint", Some(about), t - 7 * DAY)? == 0 {
        db.execute("INSERT INTO doings (account, action, target, at) VALUES (?1, 'complaint', ?2, ?3)", params![by, about, t])?;
    }
    // those since the last pause only, so one group doesn't count twice
    let since: i64 = db.query_row("SELECT since FROM pauses WHERE account = ?1", [about], |r| r.get(0)).optional()?.unwrap_or(0);
    let people: i64 = db.query_row("SELECT COUNT(DISTINCT account) FROM doings WHERE target = ?1 AND action = 'complaint' AND at > ?2", params![about, (t - 7 * DAY).max(since)], |r| r.get(0))?;
    if people >= COMPLAINTS {
        let step: i64 = db.query_row("SELECT step FROM pauses WHERE account = ?1 AND since > ?2", params![about, t - FORGOTTEN], |r| r.get(0)).optional()?.map_or(0, |s: i64| s + 1);
        let until = PAUSES.get(step as usize).map_or(FOREVER, |p| t + p);
        db.execute(
            "INSERT INTO pauses (account, until, step, since, why) VALUES (?1, ?2, ?3, ?4, 'people it asked blocked or reported it') ON CONFLICT (account) DO UPDATE SET until = excluded.until, step = excluded.step, since = excluded.since, why = excluded.why",
            params![about, until, step, t],
        )?;
        crate::db::log(db, "limits", "pause", about, &format!("step {}", step + 1));
    }
    Ok(())
}

/// Someone who can't ask or invite for now, for the moderators' page.
#[derive(Clone, Debug, Serialize)]
pub struct Paused {
    pub handle: String,
    pub name: String,
    pub until: i64,
    pub step: i64,
    pub why: String,
}

pub fn all_paused(db: &Connection) -> R<Vec<Paused>> {
    let mut st = db.prepare("SELECT a.handle, a.name, p.until, p.step, p.why FROM pauses p JOIN accounts a ON a.user_id = p.account WHERE p.until > ?1 ORDER BY p.until DESC LIMIT 200")?;
    let list = st.query_map([now()], |r| Ok(Paused { handle: r.get(0)?, name: r.get(1)?, until: r.get(2)?, step: r.get(3)?, why: r.get(4)? }))?.collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

/// A moderator lifts a pause (0 days) or sets one.
pub fn set_pause(db: &Connection, moderator: &Account, who: &Account, days: i64) -> R<()> {
    if !moderator.moderator {
        return fail(403, "only moderators can do that");
    }
    let t = now();
    if days <= 0 {
        db.execute("UPDATE pauses SET until = ?2 WHERE account = ?1", params![who.user_id, t])?;
    } else {
        db.execute(
            "INSERT INTO pauses (account, until, step, since, why) VALUES (?1, ?2, 0, ?3, 'a moderator paused it') ON CONFLICT (account) DO UPDATE SET until = excluded.until, since = excluded.since, why = excluded.why",
            params![who.user_id, t + days.min(365) * DAY, t],
        )?;
    }
    crate::db::log(db, &moderator.user_id, if days <= 0 { "unpause" } else { "pause" }, &who.handle, &format!("{days} days"));
    Ok(())
}

/// What the market keeps tidy now and then: requests nobody answered in 30
/// days run out (and wait as long again), and old doings are let go.
pub fn sweep(db: &Connection) -> R<()> {
    let t = now();
    let old = {
        let mut st = db.prepare("SELECT id, sender, receiver FROM friend_requests WHERE created < ?1 LIMIT 500")?;
        let rows = st.query_map([t - 30 * DAY], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.collect::<Result<Vec<_>, _>>()?;
        rows
    };
    for (id, sender, receiver) in old {
        db.execute("DELETE FROM friend_requests WHERE id = ?1", [id])?;
        wait(db, &sender, &receiver, 30 * DAY)?;
        went(db, &sender, &receiver, false)?;
    }
    db.execute("DELETE FROM doings WHERE at < ?1", [t - KEPT])?;
    db.execute("DELETE FROM waits WHERE until < ?1 AND noes = 0", [t])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::friends::tests::settle;
    use crate::groups::tests::{account, app};
    use crate::market::App;

    /// Moves everything that happened back in time, as if that long went by.
    fn pass(app: &App, secs: i64) {
        app.db()
            .execute_batch(&format!(
                "UPDATE doings SET at = at - {secs}; UPDATE waits SET until = until - {secs} WHERE until < {FOREVER}; UPDATE pauses SET until = until - {secs}, since = since - {secs}; UPDATE friend_requests SET created = created - {secs};"
            ))
            .unwrap();
    }

    #[test]
    fn asking_by_username_has_a_days_allowance_that_grows_with_standing() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        for n in 0..60 {
            account(&app, &format!("friend-{n}"), false);
        }
        assert_eq!(standing(&app.db(), &ada).unwrap(), Standing::New, "nothing played on servers we measure yet");
        for n in 0..5 {
            assert!(!app.ask_by_name(&ada, &format!("@friend-{n}")).unwrap().friends);
        }
        let e = app.ask_by_name(&ada, "friend-5").unwrap_err();
        assert_eq!(e.status, 429);
        assert!(e.message.contains("at once") && e.message.contains("minutes"), "{}", e.message);
        pass(&app, 700);
        let e = app.ask_by_name(&ada, "friend-5").unwrap_err();
        assert!(e.message.contains("today") && e.message.contains("tomorrow"), "{}", e.message);
        // three hours played make her a regular: 20 a day
        settle(&app, "ada", 4 * 3600);
        assert_eq!(allowance(&app.db(), &ada, Doing::Ask).unwrap(), 20);
        app.ask_by_name(&ada, "friend-5").unwrap();
        // a bought rank adds ten at most, and only out of trouble
        app.db().execute("UPDATE accounts SET extra_asks = 500 WHERE user_id = 'ada'", ()).unwrap();
        assert_eq!(allowance(&app.db(), &ada, Doing::Ask).unwrap(), 30);
        let mo = account(&app, "mo", true);
        set_pause(&app.db(), &mo, &ada, 2).unwrap();
        assert_eq!(allowance(&app.db(), &ada, Doing::Ask).unwrap(), 20);
        assert!(app.ask_by_name(&ada, "friend-6").unwrap_err().message.contains("2 days"));
        set_pause(&app.db(), &mo, &ada, 0).unwrap();
        app.ask_by_name(&ada, "friend-6").unwrap();
        // most requests turned down: half as many
        app.db().execute("INSERT INTO doings (account, action, target, at, went) SELECT 'ada', 'ask', 'x' || n, 1, -1 FROM generate_series(1, 20) n", ()).unwrap();
        assert_eq!(allowance(&app.db(), &ada, Doing::Ask).unwrap(), 15);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_no_holds_for_a_month_and_a_second_for_good() {
        let (app, dir) = app();
        let (ada, bo) = (account(&app, "ada", false), account(&app, "bo", false));
        let ask = || app.ask_by_name(&ada, "bo");
        let no = || {
            let id = app.friends_page(&bo).unwrap().asking[0].id;
            app.answer_friend(&bo, id, false).unwrap();
        };
        ask().unwrap();
        assert_eq!(app.friends_page(&ada).unwrap().asked[0].name, "@bo", "only the username comes back");
        no();
        let e = ask().unwrap_err();
        assert!(e.message.contains("30 days"), "{}", e.message);
        // his code doesn't get round it either
        let code = app.friend_code(&bo).unwrap();
        assert_eq!(app.add_friend(&ada, &code).unwrap_err().status, 409);
        pass(&app, 31 * DAY);
        ask().unwrap();
        no();
        pass(&app, 300 * DAY);
        assert!(ask().unwrap_err().message.contains("They can still ask you"));
        // and he can: that clears it
        assert!(!app.ask_by_name(&bo, "ada").unwrap().friends);
        assert!(ask().unwrap().friends);
        // unfriended, the one let go waits and the other doesn't
        app.remove_friend(&bo, "ada").unwrap();
        assert!(ask().unwrap_err().message.contains("30 days"));
        app.ask_by_name(&bo, "ada").unwrap();
        // a request nobody answers runs out after a month, and waits another
        app.remove_friend(&bo, "ada").unwrap();
        pass(&app, 40 * DAY);
        ask().unwrap();
        pass(&app, 31 * DAY);
        sweep(&app.db()).unwrap();
        assert!(app.friends_page(&bo).unwrap().asking.is_empty());
        assert!(ask().unwrap_err().message.contains("days"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn being_blocked_young_or_private_looks_the_same_as_being_asked() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        for who in ["open", "blocker", "kid", "shy"] {
            account(&app, who, false);
        }
        let get = |id: &str| crate::db::account(&app.db(), id).unwrap().unwrap();
        app.block(&get("blocker"), "ada").unwrap();
        app.db().execute("UPDATE accounts SET young = 1 WHERE user_id = 'kid'", ()).unwrap();
        let p = crate::privacy::Privacy { asks: crate::privacy::Asks::Played, ..Default::default() };
        app.set_privacy(&get("shy"), &p).unwrap();
        for who in ["open", "blocker", "kid", "shy"] {
            let a = app.ask_by_name(&ada, who).unwrap();
            assert_eq!((a.name, a.friends), (format!("@{who}"), false));
        }
        assert_eq!(app.friends_page(&ada).unwrap().asked.len(), 4, "her list says the same of all four");
        assert_eq!(app.friends_page(&get("open")).unwrap().asking.len(), 1);
        for who in ["blocker", "kid", "shy"] {
            assert!(app.friends_page(&get(who)).unwrap().asking.is_empty(), "{who} hears nothing");
        }
        // once they've played together, the same player may ask
        app.remove_friend(&ada, "shy").unwrap();
        crate::privacy::met(&app.db(), "ada", "shy").unwrap();
        pass(&app, 2 * DAY);
        app.ask_by_name(&ada, "shy").unwrap();
        assert_eq!(app.friends_page(&get("shy")).unwrap().asking.len(), 1);
        // a child asks nobody by name, and a child's code still works
        let kid = get("kid");
        assert_eq!(app.ask_by_name(&kid, "ada").unwrap_err().status, 403);
        assert!(app.add_friend(&kid, "@ada").unwrap_err().message.contains("by code"));
        let code = app.friend_code(&kid).unwrap();
        app.add_friend(&ada, &code).unwrap();
        assert_eq!(app.friends_page(&kid).unwrap().asking.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn enough_blocks_pause_an_account_longer_each_time() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        settle(&app, "ada", 4 * 3600);
        for n in 0..20 {
            account(&app, &format!("p-{n}"), false);
        }
        let get = |id: &str| crate::db::account(&app.db(), id).unwrap().unwrap();
        // people she never asked don't count
        for n in 15..20 {
            app.block(&get(&format!("p-{n}")), "ada").unwrap();
        }
        assert!(paused(&app.db(), "ada").unwrap().is_none());
        for (step, days) in [1, 3, 7].into_iter().enumerate() {
            for n in 0..3 {
                let who = format!("p-{}", step * 3 + n);
                app.ask_by_name(&ada, &who).unwrap();
                app.block(&get(&who), "ada").unwrap();
            }
            let until = paused(&app.db(), "ada").unwrap().expect("paused");
            assert!((until - now() - days * DAY).abs() < 5, "pause {step} is {days} days");
            assert_eq!(app.ask_by_name(&ada, "p-14").unwrap_err().status, 429);
            pass(&app, days * DAY + 60);
        }
        // after the third, a moderator
        for n in 9..12 {
            let who = format!("p-{n}");
            app.ask_by_name(&ada, &who).unwrap();
            app.block(&get(&who), "ada").unwrap();
        }
        assert!(app.ask_by_name(&ada, "p-14").unwrap_err().message.contains("moderator"));
        assert_eq!(all_paused(&app.db()).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_popular_player_sees_ten_requests_a_day() {
        let (app, dir) = app();
        let star = account(&app, "star", false);
        for n in 0..14 {
            let fan = account(&app, &format!("fan-{n}"), false);
            app.ask_by_name(&fan, "star").unwrap();
        }
        let asking = app.friends_page(&star).unwrap().asking;
        assert_eq!((asking.len(), asking.iter().filter(|r| r.more).count()), (14, 4));
        assert_eq!(app.no_to_more(&star).unwrap(), 4);
        assert_eq!(app.friends_page(&star).unwrap().asking.len(), 10);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn waits_read_as_people_say_them() {
        assert_eq!(when(30), "in a minute");
        assert_eq!(when(300), "in 5 minutes");
        assert_eq!(when(7200), "in 2 hours");
        assert_eq!(when(DAY), "tomorrow");
        assert_eq!(when(30 * DAY), "in 30 days");
        for d in Doing::ALL {
            assert!(!d.key().is_empty());
        }
    }
}
