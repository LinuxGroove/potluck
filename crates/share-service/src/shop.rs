//! What players have for good in games (`@potluck/shop`): a pass that opens
//! a part of one, a thing to wear in it. Everything is free for now; a free
//! one is had, kept, shown and taken back just as a paid one would be, so
//! all of that works before there's any money.
//!
//! A player's own game says yes here, after asking them (and a parent, for
//! younger players), never the world they're in. A world finds out who has
//! what from a note the market signs for that player with a word the world
//! made up a moment ago, so any host can check it and nobody can copy one.
//!
//! `shop_log` only grows: what was had, taken back and stopped, by whom and
//! why.

use crate::sql::{params, OptionalExtension};
use potluck_catalog::products::{self, Product, Products};
use serde::Serialize;
use serde_json::{json, Value};

use crate::codes;
use crate::db::{self, now, Account, Creation};
use crate::limits::{self, Doing};
use crate::market::{fail, App, Fail, R};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS entitlements (
    user_id TEXT NOT NULL REFERENCES accounts(user_id),
    creation BIGINT NOT NULL REFERENCES creations(id),
    product TEXT NOT NULL,
    -- what it was called when they got it
    name TEXT NOT NULL,
    -- 'free', 'test' (a market set up for testing) or 'staff'
    source TEXT NOT NULL,
    -- a parent said yes, for a younger player
    parent BIGINT NOT NULL DEFAULT 0,
    at BIGINT NOT NULL,
    -- when it was taken back (0 while they have it)
    gone BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, creation, product)
);
CREATE INDEX IF NOT EXISTS entitlements_creation ON entitlements(creation, product);
-- creations whose offers staff stopped: what players have stays theirs
CREATE TABLE IF NOT EXISTS shop_stops (
    creation BIGINT PRIMARY KEY REFERENCES creations(id),
    why TEXT NOT NULL,
    by_staff TEXT NOT NULL,
    at BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS shop_log (
    id BIGSERIAL PRIMARY KEY,
    at BIGINT NOT NULL,
    -- 'got', 'back', 'stop' or 'start'
    what TEXT NOT NULL,
    user_id TEXT NOT NULL DEFAULT '',
    creation BIGINT NOT NULL,
    product TEXT NOT NULL DEFAULT '',
    by_whom TEXT NOT NULL,
    why TEXT NOT NULL DEFAULT ''
);
"#;

/// How long a world may take to use a signed note, in seconds.
const NOTE_FOR: i64 = 120;

/// One thing a player has.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Has {
    pub code: String,
    pub game: String,
    pub product: String,
    pub name: String,
    pub source: String,
    pub parent: bool,
    pub at: i64,
}

#[derive(Clone, Debug)]
pub struct Stop {
    pub code: String,
    pub name: String,
    pub why: String,
    pub by: String,
    pub at: i64,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub at: i64,
    pub what: String,
    pub who: String,
    pub code: String,
    pub product: String,
    pub by: String,
    pub why: String,
}

fn note(db: &crate::sql::Connection, what: &str, user: &str, creation: i64, product: &str, by: &str, why: &str) -> R<()> {
    db.execute("INSERT INTO shop_log (at, what, user_id, creation, product, by_whom, why) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![now(), what, user, creation, product, by, why])?;
    Ok(())
}

impl App {
    /// What a creation offers now, by the version this player would load.
    async fn offers(&self, code: &str, who: Option<&Account>) -> R<(Creation, Products)> {
        let (c, n) = {
            let db = self.db();
            let Some(c) = db::any_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
            if matches!(c.listing.as_str(), "removed" | "hidden") {
                return fail(410, "that creation isn't on the market now");
            }
            let v = if who.is_some_and(|w| w.user_id == c.owner) { db::version(&db, c.id, c.latest)? } else { db::loadable(&db, c.id)? };
            let Some(v) = v else { return fail(404, "that creation has no version you can load yet") };
            (c, v.n)
        };
        let sha = db::files(&self.db(), c.id, n)?.into_iter().find(|f| f.0 == "potluck.toml").map(|f| f.1);
        let bytes = match sha {
            Some(s) => self.store.get(&s).await.map_err(|e| Fail { status: 502, message: e })?.unwrap_or_default(),
            None => vec![],
        };
        let toml: crate::checks::Toml = toml::from_str(&String::from_utf8_lossy(&bytes)).unwrap_or_default();
        Ok((c, toml.products))
    }

    fn stopped(&self, creation: i64) -> R<bool> {
        Ok(self.db().query_row("SELECT 1 FROM shop_stops WHERE creation = ?1", [creation], |_| Ok(())).optional()?.is_some())
    }

    /// One thing a creation offers, for the player's own game to ask about.
    pub async fn product(&self, me: &Account, code: &str, id: &str) -> R<Value> {
        let (c, all) = self.offers(code, Some(me)).await?;
        let Some(p) = all.get(id) else { return fail(404, "that isn't offered any more") };
        let have = self.owned(me, c.id)?.iter().any(|x| x == id);
        Ok(json!({ "code": c.code, "game": c.name, "by": c.maker, "product": id, "name": p.name, "kind": p.kind, "about": p.about, "free": true, "have": have, "stopped": self.stopped(c.id)?, "test": self.cfg.shop_test }))
    }

    /// A player says yes to having something. `parent` is whether a parent
    /// did, for a younger player.
    pub async fn get_product(&self, me: &Account, code: &str, id: &str, parent: bool) -> R<()> {
        let (c, all) = self.offers(code, Some(me)).await?;
        let Some(p) = all.get(id) else { return fail(404, "that isn't offered any more") };
        if self.owned(me, c.id)?.iter().any(|x| x == id) {
            return Ok(());
        }
        if me.young && !parent {
            return fail(403, "this needs a parent's OK");
        }
        if self.stopped(c.id)? {
            return fail(409, "nothing new can be had in this game just now");
        }
        let db = self.db();
        limits::take(&db, me, Doing::Get, &c.code)?;
        self.give(&db, me, &c, id, p, if self.cfg.shop_test { "test" } else { "free" }, parent)
    }

    #[allow(clippy::too_many_arguments)]
    fn give(&self, db: &crate::sql::Connection, me: &Account, c: &Creation, id: &str, p: &Product, source: &str, parent: bool) -> R<()> {
        db.execute(
            "INSERT INTO entitlements (user_id, creation, product, name, source, parent, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (user_id, creation, product) DO UPDATE SET name = excluded.name, source = excluded.source, parent = excluded.parent, at = excluded.at, gone = 0",
            params![me.user_id, c.id, id, p.name.trim(), source, parent as i64, now()],
        )?;
        note(db, "got", &me.user_id, c.id, id, &me.handle, if parent { "a parent said yes" } else { "" })
    }

    /// The products of a creation an account has.
    fn owned(&self, me: &Account, creation: i64) -> R<Vec<String>> {
        let db = self.db();
        let mut st = db.prepare("SELECT product FROM entitlements WHERE user_id = ?1 AND creation = ?2 AND gone = 0 ORDER BY product")?;
        let v = st.query_map(params![me.user_id, creation], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// What a player has in a creation, signed for the world that made up
    /// `word`. It names the player as that world knows them, or not at all
    /// while they're incognito.
    pub fn owned_note(&self, me: &Account, code: &str, word: &str) -> R<String> {
        if !(16..=64).contains(&word.len()) || !word.chars().all(|c| c.is_ascii_alphanumeric()) {
            return fail(400, "that isn't a world asking");
        }
        let Some(c) = db::any_by_code(&self.db(), &codes::clean(code))? else { return fail(404, "no creation has that code") };
        let who = if crate::video::mask_of(&self.db(), &me.user_id)?.is_some() { String::new() } else { me.handle.clone() };
        self.sign_json(&json!({ "owns": self.owned(me, c.id)?, "code": c.code, "who": who, "word": word, "until": now() + NOTE_FOR }))
    }

    /// Everything a player has, newest first.
    pub fn my_things(&self, me: &Account) -> R<Vec<Has>> {
        let db = self.db();
        let mut st = db.prepare("SELECT c.code, c.name, e.product, e.name, e.source, e.parent, e.at FROM entitlements e JOIN creations c ON c.id = e.creation WHERE e.user_id = ?1 AND e.gone = 0 ORDER BY e.at DESC, e.product LIMIT 500")?;
        let v = st
            .query_map([&me.user_id], |r| Ok(Has { code: r.get(0)?, game: r.get(1)?, product: r.get(2)?, name: r.get(3)?, source: r.get(4)?, parent: r.get::<_, i64>(5)? != 0, at: r.get(6)? }))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Takes something back from a player: they asked, or staff did for them.
    pub fn take_back(&self, by: &str, handle: &str, code: &str, product: &str, why: &str) -> R<()> {
        let db = self.db();
        let Some(a) = db::account_by_handle(&db, handle.trim().trim_start_matches('@'))? else { return fail(404, "nobody goes by that") };
        let Some(c) = db::any_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
        let n = db.execute("UPDATE entitlements SET gone = ?4 WHERE user_id = ?1 AND creation = ?2 AND product = ?3 AND gone = 0", params![a.user_id, c.id, product, now()])?;
        if n == 0 {
            return fail(404, "they don't have that");
        }
        note(&db, "back", &a.user_id, c.id, product, by, why.trim())
    }

    /// Stops a creation offering anything new, or lets it again.
    pub fn stop_offers(&self, by: &str, code: &str, on: bool, why: &str) -> R<()> {
        let db = self.db();
        let Some(c) = db::any_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
        let why = why.trim();
        if on && why.is_empty() {
            return fail(400, "say why: the maker sees it");
        }
        if on {
            db.execute("INSERT INTO shop_stops (creation, why, by_staff, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (creation) DO UPDATE SET why = excluded.why, by_staff = excluded.by_staff, at = excluded.at", params![c.id, why, by, now()])?;
        } else if db.execute("DELETE FROM shop_stops WHERE creation = ?1", [c.id])? == 0 {
            return fail(404, "its offers weren't stopped");
        }
        note(&db, if on { "stop" } else { "start" }, "", c.id, "", by, why)
    }

    pub fn stops(&self) -> R<Vec<Stop>> {
        let db = self.db();
        let mut st = db.prepare("SELECT c.code, c.name, s.why, s.by_staff, s.at FROM shop_stops s JOIN creations c ON c.id = s.creation ORDER BY s.at DESC")?;
        let v = st.query_map([], |r| Ok(Stop { code: r.get(0)?, name: r.get(1)?, why: r.get(2)?, by: r.get(3)?, at: r.get(4)? }))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// The newest lines of the log, or only one player's.
    pub fn shop_log(&self, handle: &str) -> R<Vec<Line>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT l.at, l.what, COALESCE(a.handle, ''), c.code, l.product, l.by_whom, l.why FROM shop_log l JOIN creations c ON c.id = l.creation LEFT JOIN accounts a ON a.user_id = l.user_id
             WHERE ?1 = '' OR a.handle = ?1 ORDER BY l.id DESC LIMIT 100",
        )?;
        let v = st
            .query_map([handle.trim().trim_start_matches('@')], |r| Ok(Line { at: r.get(0)?, what: r.get(1)?, who: r.get(2)?, code: r.get(3)?, product: r.get(4)?, by: r.get(5)?, why: r.get(6)? }))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// For a creation's own page: how many have each thing, and whether
    /// staff stopped its offers and why.
    pub fn offers_said(&self, c: &Creation) -> R<(Vec<(String, i64)>, Option<String>)> {
        let db = self.db();
        let mut st = db.prepare("SELECT product, COUNT(*) FROM entitlements WHERE creation = ?1 AND gone = 0 GROUP BY product")?;
        let n = st.query_map([c.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let why = db.query_row("SELECT why FROM shop_stops WHERE creation = ?1", [c.id], |r| r.get(0)).optional()?;
        Ok((n, why))
    }
}

/// Whether a creation's maker could ask money for what it offers one day.
pub fn could_sell(license: &str, parent_license: Option<&str>) -> Result<(), &'static str> {
    products::may_sell(license, parent_license)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::tests::game;
    use crate::groups::tests::{account, app};

    const TOML: &str = "name = \"Moon golf\"\nkind = \"game\"\n[products.moon]\nname = \"The moon course\"\nkind = \"pass\"\nabout = \"Nine more holes\"\n";

    async fn offering(app: &App, code: &str) -> i64 {
        let id = game(app, code, true, 3, "", "");
        let sha = codes::sha256_hex(TOML.as_bytes());
        app.store.put(&sha, TOML.as_bytes()).await.unwrap();
        let db = app.db();
        db.execute("DELETE FROM files WHERE creation = ?1", [id]).unwrap();
        db.execute("INSERT INTO files (creation, n, path, sha256, size) SELECT id, latest, 'potluck.toml', ?2, ?3 FROM creations WHERE id = ?1", params![id, sha, TOML.len() as i64]).unwrap();
        id
    }

    #[tokio::test]
    async fn something_free_is_had_shown_to_a_world_and_taken_back() {
        let (app, dir) = app();
        account(&app, "ada", false);
        let bob = account(&app, "bob", false);
        offering(&app, "AAAAAAAA").await;
        let p = app.product(&bob, "AAAA-AAAA", "moon").await.unwrap();
        assert_eq!((p["name"].as_str(), p["free"].as_bool(), p["have"].as_bool()), (Some("The moon course"), Some(true), Some(false)));
        assert_eq!(app.get_product(&bob, "AAAAAAAA", "sun", false).await.unwrap_err().status, 404);
        app.get_product(&bob, "AAAAAAAA", "moon", false).await.unwrap();
        app.get_product(&bob, "AAAAAAAA", "moon", false).await.unwrap();
        assert_eq!(app.my_things(&bob).unwrap().len(), 1, "asked twice, had once");

        // a world's own word comes back signed
        assert_eq!(app.owned_note(&bob, "AAAAAAAA", "short").unwrap_err().status, 400);
        let note = app.owned_note(&bob, "AAAAAAAA", "0123456789abcdef").unwrap();
        use base64::Engine;
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let v: Value = serde_json::from_slice(&b64.decode(note.split('.').next().unwrap()).unwrap()).unwrap();
        assert_eq!((&v["owns"], &v["who"], &v["word"]), (&json!(["moon"]), &json!("bob"), &json!("0123456789abcdef")));
        assert!(v.get("handle").is_none() && v.get("name").is_none(), "it's no pass into a server");

        app.take_back("mo", "@bob", "AAAAAAAA", "moon", "asked for by mistake").unwrap();
        assert!(app.my_things(&bob).unwrap().is_empty());
        assert_eq!(app.take_back("mo", "bob", "AAAAAAAA", "moon", "").unwrap_err().status, 404);
        app.get_product(&bob, "AAAAAAAA", "moon", false).await.unwrap();
        let log: Vec<String> = app.shop_log("bob").unwrap().into_iter().map(|l| l.what).collect();
        assert_eq!(log, ["got", "back", "got"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn younger_players_need_a_parent_and_staff_can_stop_a_games_offers() {
        let (app, dir) = app();
        account(&app, "ada", false);
        let mut kit = account(&app, "kit", false);
        kit.young = true;
        let bob = account(&app, "bob", false);
        let id = offering(&app, "AAAAAAAA").await;
        assert_eq!(app.get_product(&kit, "AAAAAAAA", "moon", false).await.unwrap_err().status, 403);
        app.get_product(&kit, "AAAAAAAA", "moon", true).await.unwrap();
        assert!(app.my_things(&kit).unwrap()[0].parent);
        assert_eq!(app.stop_offers("mo", "AAAAAAAA", true, " ").unwrap_err().status, 400, "staff say why");
        app.stop_offers("mo", "AAAAAAAA", true, "It said it would cost money").unwrap();
        assert_eq!(app.get_product(&bob, "AAAAAAAA", "moon", false).await.unwrap_err().status, 409);
        assert_eq!(app.my_things(&kit).unwrap().len(), 1, "what someone has stays theirs");
        let c = db::creation(&app.db(), id).unwrap().unwrap();
        assert_eq!(app.offers_said(&c).unwrap(), (vec![("moon".into(), 1)], Some("It said it would cost money".into())));
        app.stop_offers("mo", "AAAAAAAA", false, "").unwrap();
        app.get_product(&bob, "AAAAAAAA", "moon", false).await.unwrap();
        assert!(app.stops().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
