//! One account on several devices, with no email or password. Each device
//! signs in to the game server with an anonymous id of its own, and an
//! account starts on the first device the market sees. Another device joins
//! it with a short link code, made on a device that's already in (or on the
//! web) and typed on the new one, or with a recovery code made on the web
//! for when every device is lost. Codes are kept only as hashes.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::sql::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::codes;
use crate::db::{self, now, Account};
use crate::market::{fail, App, Fail, R};

/// A link code works this long.
pub const LINK_SECONDS: i64 = 600;
/// Letters in a recovery code, shown in four groups of five.
pub const RECOVERY_LENGTH: usize = 20;
/// Wrong codes one device may try in an hour.
const TRIES: u32 = 10;
/// Devices on one account, counting the first.
const MAX_DEVICES: i64 = 16;
/// How often a linked device's last visit is written down.
const SEEN_EVERY: i64 = 3600;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS devices (
    id BIGSERIAL PRIMARY KEY,
    -- the game server's id for a device that plays as an account it didn't start
    device TEXT NOT NULL UNIQUE,
    account TEXT NOT NULL REFERENCES accounts(user_id),
    label TEXT NOT NULL DEFAULT '',
    linked BIGINT NOT NULL,
    seen BIGINT NOT NULL,
    host TEXT NOT NULL DEFAULT '',
    os TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS devices_account ON devices(account);
CREATE TABLE IF NOT EXISTS link_codes (
    hash TEXT PRIMARY KEY,
    account TEXT NOT NULL REFERENCES accounts(user_id),
    expires BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS recovery (
    account TEXT PRIMARY KEY REFERENCES accounts(user_id),
    hash TEXT NOT NULL UNIQUE,
    created BIGINT NOT NULL
);
-- codes that worked, so the next try can say so instead of "not a code"
CREATE TABLE IF NOT EXISTS spent_codes (
    hash TEXT PRIMARY KEY,
    recovery BIGINT NOT NULL,
    at BIGINT NOT NULL
);
"#;

/// A device linked to an account, as its page lists it.
#[derive(Clone, Debug, Serialize)]
pub struct Device {
    pub id: i64,
    pub label: String,
    pub linked: i64,
    pub seen: i64,
    /// What the device calls itself (never sent for a younger player's).
    pub host: String,
    /// Its system, such as "Ubuntu 26.04".
    pub os: String,
    /// The last four characters of its id, to tell two alike apart.
    pub short: String,
}

/// What linking did: the account this device plays as now.
#[derive(Clone, Debug, Serialize)]
pub struct Linked {
    pub handle: String,
    pub name: String,
    /// A recovery code did it.
    pub recovery: bool,
    /// The account's player is under 13: the device it links must be too.
    pub young: bool,
    /// The look the account wears, so the device can wear it too.
    pub skin: Option<SkinRef>,
    /// The code was a play tester's: nothing about the device changed, the
    /// account is now the one on their play test page.
    pub tester: bool,
}

/// A look as the market keeps it: where it comes from and its id.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SkinRef {
    pub source: String,
    pub id: String,
}

/// The account a device plays as: the one it was linked to, or its own.
pub fn account_of(db: &Connection, device: &str) -> crate::sql::Result<String> {
    let row: Option<(String, i64)> = db.query_row("SELECT account, seen FROM devices WHERE device = ?1", [device], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    match row {
        Some((account, seen)) => {
            if seen < now() - SEEN_EVERY {
                db.execute("UPDATE devices SET seen = ?2 WHERE device = ?1", params![device, now()])?;
            }
            Ok(account)
        }
        None => Ok(device.to_string()),
    }
}

fn tries() -> &'static Mutex<HashMap<String, (u32, i64)>> {
    static TRIED: OnceLock<Mutex<HashMap<String, (u32, i64)>>> = OnceLock::new();
    TRIED.get_or_init(Default::default)
}

fn too_many(device: &str) -> bool {
    let mut t = tries().lock().unwrap();
    let n = now();
    t.retain(|_, (_, first)| *first > n - 3600);
    t.get(device).is_some_and(|(count, _)| *count >= TRIES)
}

fn missed(device: &str) {
    tries().lock().unwrap().entry(device.to_string()).or_insert((0, now())).0 += 1;
}

/// A line of text from a device or its owner: no control characters, short.
fn tidy(s: &str) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(40).collect()
}

/// The code from a play tester's page, typed where link codes go: it ties
/// the account this device plays as to that tester, for grown-ups only.
fn link_tester(db: &Connection, device: &str, code: &str) -> R<Option<Linked>> {
    let tester: Option<i64> = db
        .query_row("SELECT id FROM playtesters WHERE code = ?1 AND code_expires >= ?2 AND revoked = 0", params![hash(code), now()], |r| r.get(0))
        .optional()?;
    let Some(tester) = tester else { return Ok(None) };
    let account = account_of(db, device)?;
    let Some(a) = db::account(db, &account)? else { return fail(409, "open the market from the game once (your profile), then type the code again") };
    if a.young {
        return fail(403, "play testing is for grown-ups, so this account can't be linked");
    }
    let taken: Option<i64> = db.query_row("SELECT id FROM playtesters WHERE account = ?1 AND id <> ?2", params![account, tester], |r| r.get(0)).optional()?;
    if taken.is_some() {
        return fail(409, "this account is already linked to another play test page");
    }
    db.execute("UPDATE playtesters SET account = ?2, code = '', code_expires = 0 WHERE id = ?1", params![tester, account])?;
    // testers are in the closed beta
    db.execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [&account])?;
    db::log(db, &account, "linked_tester", &a.handle, "");
    let skin = db::skin(db, &account)?.map(|(source, id)| SkinRef { source, id });
    Ok(Some(Linked { handle: a.handle, name: a.name, recovery: false, young: false, skin, tester: true }))
}

/// From the market's own command line: a new recovery code for a maker,
/// for when every one of their devices is gone and they have no code.
pub fn admin_recovery(db: &Connection, handle: &str) -> R<String> {
    let Some(me) = by_handle(db, handle)? else { return fail(404, "there's no such maker") };
    let code = codes::letters(RECOVERY_LENGTH);
    db.execute(
        "INSERT INTO recovery (account, hash, created) VALUES (?1, ?2, ?3) ON CONFLICT(account) DO UPDATE SET hash = excluded.hash, created = excluded.created",
        params![me.user_id, hash(&code), now()],
    )?;
    db::log(db, "operator", "recovery_code", &me.handle, "from the command line");
    Ok(code)
}

/// From the market's own command line: make a device (the game server's id
/// for it) play as a maker's account, as a link code would.
pub fn admin_link(db: &Connection, handle: &str, device: &str) -> R<()> {
    let Some(me) = by_handle(db, handle)? else { return fail(404, "there's no such maker") };
    if device == me.user_id {
        return fail(409, "that's the account's own first device already");
    }
    db.execute(
        "INSERT INTO devices (device, account, label, linked, seen) VALUES (?1, ?2, 'added by the operator', ?3, ?3) ON CONFLICT(device) DO UPDATE SET account = excluded.account, label = excluded.label, linked = excluded.linked, seen = excluded.seen",
        params![device, me.user_id, now()],
    )?;
    db::log(db, "operator", "linked", &me.handle, device);
    Ok(())
}

fn by_handle(db: &Connection, handle: &str) -> crate::sql::Result<Option<Account>> {
    let id: Option<String> = db.query_row("SELECT user_id FROM accounts WHERE lower(handle) = lower(?1)", [handle.trim_start_matches('@')], |r| r.get(0)).optional()?;
    match id {
        Some(id) => db::account(db, &id),
        None => Ok(None),
    }
}

pub(crate) fn hash(code: &str) -> String {
    codes::sha256_hex(code.as_bytes())
}

impl App {
    /// The device behind a game's session, and the account it plays as.
    pub async fn game_device(&self, token: &str) -> R<(String, String)> {
        let device = self.ids.user_id(token).await.map_err(|m| Fail { status: 401, message: m })?;
        let account = account_of(&self.db(), &device)?;
        Ok((device, account))
    }

    /// A code another device types to play as this account, for ten
    /// minutes. It works once, and making one ends any earlier one.
    pub fn link_code(&self, me: &Account) -> R<String> {
        let code = codes::new_code();
        let db = self.db();
        db.execute("DELETE FROM link_codes WHERE expires < ?1 OR account = ?2", params![now(), me.user_id])?;
        db.execute("INSERT INTO link_codes (hash, account, expires) VALUES (?1, ?2, ?3)", params![hash(&code), me.user_id, now() + LINK_SECONDS])?;
        Ok(code)
    }

    /// A new recovery code, shown once: it works as often as needed until a
    /// new one replaces it.
    pub fn recovery_code(&self, me: &Account) -> R<String> {
        let code = codes::letters(RECOVERY_LENGTH);
        let db = self.db();
        db.execute(
            "INSERT INTO recovery (account, hash, created) VALUES (?1, ?2, ?3) ON CONFLICT(account) DO UPDATE SET hash = excluded.hash, created = excluded.created",
            params![me.user_id, hash(&code), now()],
        )?;
        db::log(&db, &me.user_id, "recovery_code", &me.handle, "");
        Ok(code)
    }

    /// When this account's recovery code was made, if it has one.
    pub fn recovery_made(&self, me: &Account) -> R<Option<i64>> {
        Ok(self.db().query_row("SELECT created FROM recovery WHERE account = ?1", [&me.user_id], |r| r.get(0)).optional()?)
    }

    /// The devices linked to this account (the first isn't in the list).
    pub fn devices(&self, me: &Account) -> R<Vec<Device>> {
        let db = self.db();
        let mut st = db.prepare("SELECT id, label, linked, seen, host, os, device FROM devices WHERE account = ?1 ORDER BY linked")?;
        let list = st
            .query_map([&me.user_id], |r| {
                let id: String = r.get(6)?;
                let short: String = id.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                Ok(Device { id: r.get(0)?, label: r.get(1)?, linked: r.get(2)?, seen: r.get(3)?, host: r.get(4)?, os: r.get(5)?, short })
            })?.collect::<Result<Vec<_>, _>>()?;
        Ok(list)
    }

    /// The device behind a game's session plays as the account a code
    /// belongs to from now on: a link code, or a recovery code, which stays
    /// good until a new one replaces it.
    pub async fn link(&self, token: &str, code: &str, label: &str, host: &str, os: &str) -> R<Linked> {
        let device = self.ids.user_id(token).await.map_err(|m| Fail { status: 401, message: m })?;
        self.link_device(&device, code, label, host, os)
    }

    pub fn link_device(&self, device: &str, code: &str, label: &str, host: &str, os: &str) -> R<Linked> {
        if too_many(device) {
            return fail(429, "that's a lot of wrong codes: wait an hour and try again");
        }
        let code = codes::clean(code);
        let label = tidy(label);
        let host = tidy(host);
        let os = tidy(os);
        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let (account, recovery): (Option<String>, bool) = match code.len() {
            codes::LENGTH => (tx.query_row("SELECT account FROM link_codes WHERE hash = ?1 AND expires >= ?2", params![hash(&code), now()], |r| r.get(0)).optional()?, false),
            RECOVERY_LENGTH => (tx.query_row("SELECT account FROM recovery WHERE hash = ?1", [hash(&code)], |r| r.get(0)).optional()?, true),
            _ => (None, false),
        };
        let Some(account) = account else {
            if code.len() == codes::LENGTH {
                if let Some(linked) = link_tester(&tx, device, &code)? {
                    tx.commit()?;
                    return Ok(linked);
                }
            }
            missed(device);
            let spent: Option<(bool, i64)> = tx.query_row("SELECT recovery, at FROM spent_codes WHERE hash = ?1", [hash(&code)], |r| Ok((r.get::<_, i64>(0)? != 0, r.get(1)?))).optional()?;
            return match spent {
                Some(_) => fail(404, "that link code was already used, so it has run out: make a new one on your other device"),
                None if code.len() == RECOVERY_LENGTH => fail(404, "the market has no such recovery code. It may be mistyped, or a newer one was made (each new one replaces the last): check the one you saved last"),
                None if code.len() == codes::LENGTH => fail(404, "the market has no such link code. It may be mistyped, or it ran out (link codes last ten minutes): make a new one on your other device"),
                None => fail(404, "that isn't the length of a link code (8 letters) or a recovery code (20 letters)"),
            };
        };
        let current = account_of(&tx, device)?;
        if current == account {
            return fail(409, "this device already plays as that account");
        }
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM devices WHERE account = ?1", [&account], |r| r.get(0))?;
        if count + 1 >= MAX_DEVICES {
            return fail(409, "that account has all the devices it can: unlink one on the market first");
        }
        // A device that started an account of its own leaves it behind, so
        // only an account with nothing to lose can go.
        if current == device {
            if let Some(own) = db::account(&tx, device)? {
                let keeps: i64 = tx.query_row(
                    "SELECT (SELECT COUNT(*) FROM creations WHERE owner = ?1) + (SELECT COUNT(*) FROM servers WHERE owner = ?1) + (SELECT COUNT(*) FROM devices WHERE account = ?1)",
                    [device],
                    |r| r.get(0),
                )?;
                if keeps > 0 || own.moderator {
                    return fail(409, "this device has its own creations, servers or devices on the market, and they'd be left behind. Link the other way: make a code on this device and type it on the other one");
                }
                // its stars and the beta come along; then the empty account goes
                tx.execute("UPDATE creations SET stars = stars - 1 WHERE id IN (SELECT creation FROM stars WHERE user_id = ?1) AND id IN (SELECT creation FROM stars WHERE user_id = ?2)", params![device, account])?;
                tx.execute("INSERT INTO stars (user_id, creation, created) SELECT ?2, creation, created FROM stars WHERE user_id = ?1 ON CONFLICT DO NOTHING", params![device, account])?;
                tx.execute("DELETE FROM stars WHERE user_id = ?1", [device])?;
                // and so do the makers it follows
                tx.execute("INSERT INTO follows (follower, maker, since) SELECT ?2, maker, since FROM follows WHERE follower = ?1 AND maker != ?2 ON CONFLICT DO NOTHING", params![device, account])?;
                tx.execute("DELETE FROM follows WHERE follower = ?1 OR maker = ?1", [device])?;
                if own.beta {
                    tx.execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [&account])?;
                }
                for table in ["web_sessions", "tickets"] {
                    tx.execute(&format!("DELETE FROM {table} WHERE user_id = ?1"), [device])?;
                }
                for table in ["link_codes", "recovery"] {
                    tx.execute(&format!("DELETE FROM {table} WHERE account = ?1"), [device])?;
                }
                tx.execute("UPDATE playtesters SET account = ?2 WHERE account = ?1 AND NOT EXISTS (SELECT 1 FROM playtesters WHERE account = ?2)", params![device, account])?;
                tx.execute("UPDATE playtesters SET account = '' WHERE account = ?1", [device])?;
                tx.execute("DELETE FROM accounts WHERE user_id = ?1", [device])?;
            }
        }
        tx.execute(
            "INSERT INTO devices (device, account, label, linked, seen, host, os) VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6) ON CONFLICT(device) DO UPDATE SET account = excluded.account, label = excluded.label, linked = excluded.linked, seen = excluded.seen, host = excluded.host, os = excluded.os",
            params![device, account, label, now(), host, os],
        )?;
        // A recovery code stays good until a new one replaces it, so losing
        // every device again never leaves an account with no way back in.
        if !recovery {
            tx.execute("INSERT INTO spent_codes (hash, recovery, at) VALUES (?1, 0, ?2) ON CONFLICT (hash) DO UPDATE SET recovery = EXCLUDED.recovery, at = EXCLUDED.at", params![hash(&code), now()])?;
            tx.execute("DELETE FROM link_codes WHERE hash = ?1", [hash(&code)])?;
        }
        let a = db::account(&tx, &account)?.ok_or(Fail { status: 404, message: "that account has gone".into() })?;
        db::log(&tx, &account, if recovery { "recovered" } else { "linked" }, &a.handle, &label);
        tx.commit()?;
        let skin = db::skin(&db, &account)?.map(|(source, id)| SkinRef { source, id });
        Ok(Linked { handle: a.handle, name: a.name, recovery, young: a.young, skin, tester: false })
    }

    /// The look an account wears, as the game reads it.
    pub fn db_skin(&self, account: &str) -> Option<SkinRef> {
        db::skin(&self.db(), account).ok().flatten().map(|(source, id)| SkinRef { source, id })
    }

    /// The look this account wears, kept so the devices linked to it can
    /// wear it too. Only a tidy id from a source the game knows, and only
    /// the game's own looks for a younger player.
    pub fn set_skin(&self, me: &Account, source: &str, id: &str) -> R<()> {
        let fine = !id.is_empty() && id.len() <= 72 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !fine || !matches!(source, "builtin" | "uploaded" | "generated") || (me.young && source != "builtin") {
            return fail(400, "that look isn't one the market keeps");
        }
        self.db().execute("UPDATE accounts SET skin = ?2 WHERE user_id = ?1", params![me.user_id, format!("{source}:{id}")])?;
        Ok(())
    }

    /// The owner's own name for a device, such as "Living room Claw".
    pub fn rename_device(&self, me: &Account, id: i64, name: &str) -> R<()> {
        if self.db().execute("UPDATE devices SET label = ?3 WHERE id = ?1 AND account = ?2", params![id, me.user_id, tidy(name)])? == 0 {
            return fail(404, "that device isn't linked to you");
        }
        Ok(())
    }

    /// Takes a linked device off this account, from its page on the web.
    pub fn unlink(&self, me: &Account, id: i64) -> R<()> {
        let db = self.db();
        if db.execute("DELETE FROM devices WHERE id = ?1 AND account = ?2", params![id, me.user_id])? == 0 {
            return fail(404, "that device isn't linked to you");
        }
        db::log(&db, &me.user_id, "unlinked", &me.handle, &id.to_string());
        Ok(())
    }

    /// The device behind a game's session stops playing as the account it
    /// was linked to, and starts one of its own next time.
    pub async fn leave(&self, token: &str) -> R<()> {
        let (device, account) = self.game_device(token).await?;
        if device == account {
            return fail(409, "this device isn't linked to another one");
        }
        let db = self.db();
        db.execute("DELETE FROM devices WHERE device = ?1", [&device])?;
        db::log(&db, &account, "left", &device, "");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_keeps_its_look_for_linked_devices() {
        let dir = std::env::temp_dir().join(format!("potluck-skin-test-{}", codes::new_code()));
        std::fs::create_dir_all(&dir).unwrap();
        let conn = db::open(&crate::testpg::database()).unwrap();
        conn.execute("INSERT INTO accounts (user_id, handle, name, created) VALUES ('a', 'ann', 'Ann', 0)", []).unwrap();
        assert_eq!(db::skin(&conn, "a").unwrap(), None, "no look kept yet");
        conn.execute("UPDATE accounts SET skin = 'builtin:m1-0103' WHERE user_id = 'a'", []).unwrap();
        assert_eq!(db::skin(&conn, "a").unwrap(), Some(("builtin".into(), "m1-0103".into())));
        assert_eq!(db::skin(&conn, "nobody").unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
