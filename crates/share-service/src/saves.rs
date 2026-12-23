//! What players keep in each game (`@potluck/saves`), so their progress
//! follows them from one copy of it to the next and through its updates.
//! Only LinuxGroove's own servers read and write it (`servers.ours`): anyone
//! else's could make up what they liked, so a world hosted elsewhere keeps
//! its own.
//!
//! One copy of a game holds a player's progress at a time. It opens it when
//! they come in and gives it back when they go. A copy opened after them
//! waits while another still holds it, and may take it over once that one
//! has been quiet, or has had its chance. Opening counts `rev` up, so what
//! a copy that lost its hold sends late is refused and nothing goes back in
//! time.

use crate::sql::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::{self, now, Account};
use crate::market::{fail, App, R};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS saves (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    -- 'code:CODE' for a game on the market, 'base:ID' for one of Potluck's
    game TEXT NOT NULL,
    data TEXT NOT NULL DEFAULT '{}',
    rev BIGINT NOT NULL DEFAULT 0,
    -- the copy playing it now ('' for none), and when it last said so
    holder TEXT NOT NULL DEFAULT '',
    held BIGINT NOT NULL DEFAULT 0,
    updated BIGINT NOT NULL,
    -- the game's version that wrote it
    version BIGINT NOT NULL DEFAULT 0,
    -- how it was before the game last changed version, to go back to
    older TEXT NOT NULL DEFAULT '',
    older_version BIGINT NOT NULL DEFAULT 0,
    older_at BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (account, game)
);
"#;

/// The most a game keeps for each player, as JSON.
pub const MOST: usize = 64 * 1024;
/// How long a copy holds a player's progress without a word.
pub const LEASE: i64 = 60;
/// Things asked for at once.
const ASKS: usize = 200;

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Ask {
    /// "open", "keep" (with nothing new to keep, that it's still played) or
    /// "close" (kept a last time, and given back).
    #[serde(rename = "do")]
    pub act: String,
    pub game: String,
    pub handle: String,
    /// Which copy is asking, and its own mark for the player, both said back.
    pub place: String,
    pub tag: u64,
    /// Open it though another copy holds it: it was asked for long enough.
    pub take: bool,
    pub rev: i64,
    pub data: Option<Value>,
    pub version: i64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Answer {
    pub place: String,
    pub tag: u64,
    /// "ok", "wait" (another copy holds it), "lost" (another copy took it,
    /// or the player started over) or "nobody".
    pub state: String,
    pub rev: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// One of a player's games on their own page.
pub struct Kept {
    pub game: String,
    pub name: String,
    pub bytes: usize,
    pub updated: i64,
    pub older_at: i64,
}

fn good_game(game: &str) -> bool {
    matches!(game.split_once(':'), Some(("code" | "base", id)) if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

impl App {
    /// What a server of ours asks about its players' progress.
    pub fn saves(&self, token: &str, asks: Vec<Ask>) -> R<Vec<Answer>> {
        let id = self.our_server(token)?;
        if asks.len() > ASKS {
            return fail(400, &format!("at most {ASKS} at once"));
        }
        asks.into_iter().map(|a| self.save_one(id, a)).collect()
    }

    fn save_one(&self, server: i64, a: Ask) -> R<Answer> {
        if !good_game(&a.game) {
            return fail(400, "that isn't a game");
        }
        let db = self.db();
        let say = |state: &str, rev: i64, data: Option<Value>| Ok(Answer { place: a.place.clone(), tag: a.tag, state: state.into(), rev, data });
        let handle = a.handle.trim_start_matches('@').to_lowercase();
        let account: Option<String> = match crate::video::behind(&db, &handle)? {
            Some((who, _)) if !who.is_empty() => Some(who),
            _ => db.query_row("SELECT user_id FROM accounts WHERE lower(handle) = ?1 AND banned = 0", [&handle], |r| r.get(0)).optional()?,
        };
        let Some(account) = account else { return say("nobody", 0, None) };
        // each server names its own copies
        let place = format!("{server}/{}", a.place.chars().take(80).collect::<String>());
        let t = now();
        match a.act.as_str() {
            "open" => {
                db.execute("INSERT INTO saves (account, game, updated, version) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING", params![account, a.game, t, a.version])?;
                // the one statement decides, so two copies can't both open it
                let got: Option<(i64, String)> = db
                    .query_row(
                        "UPDATE saves SET rev = rev + 1, holder = ?3, held = ?4,
                             older = CASE WHEN version <> ?5 AND data <> '{}' THEN data ELSE older END,
                             older_at = CASE WHEN version <> ?5 AND data <> '{}' THEN updated ELSE older_at END,
                             older_version = CASE WHEN version <> ?5 AND data <> '{}' THEN version ELSE older_version END,
                             version = ?5
                         WHERE account = ?1 AND game = ?2 AND (holder = '' OR holder = ?3 OR held < ?6 OR ?7) RETURNING rev, data",
                        params![account, a.game, place, t, a.version, t - LEASE, a.take],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                match got {
                    Some((rev, data)) => say("ok", rev, Some(serde_json::from_str(&data).unwrap_or_else(|_| json!({})))),
                    None => say("wait", 0, None),
                }
            }
            "keep" | "close" => {
                let holder = if a.act == "close" { "" } else { place.as_str() };
                let data = match &a.data {
                    Some(d) if !d.is_object() => return fail(400, "progress is a table of named values"),
                    Some(d) => Some(d.to_string()),
                    None => None,
                };
                if data.as_ref().is_some_and(|d| d.len() > MOST) {
                    return fail(413, "a game keeps at most 64 KB for each player");
                }
                // a closed one may still be kept by the copy that closed it,
                // should its answer have gone astray: nobody opened it since
                let n = db.execute(
                    "UPDATE saves SET data = COALESCE(?5, data), updated = CASE WHEN ?5 IS NULL THEN updated ELSE ?6 END, holder = ?7, held = ?6
                     WHERE account = ?1 AND game = ?2 AND rev = ?3 AND (holder = ?4 OR holder = '')",
                    params![account, a.game, a.rev, place, data, t, holder],
                )?;
                say(if n > 0 { "ok" } else { "lost" }, a.rev, None)
            }
            _ => fail(400, "open, keep or close"),
        }
    }

    /// The games that keep something for a player.
    pub fn my_saves(&self, me: &Account) -> R<Vec<Kept>> {
        let db = self.db();
        let mut st = db.prepare("SELECT game, data, updated, older, older_at FROM saves WHERE account = ?1 AND (data <> '{}' OR older <> '') ORDER BY updated DESC LIMIT 200")?;
        let rows: Vec<(String, String, i64, String, i64)> = st.query_map([&me.user_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.flatten().collect();
        let mut out = vec![];
        for (game, data, updated, older, older_at) in rows {
            let c = match game.split_once(':') {
                Some(("base", id)) => db::creation_by_base(&db, id)?,
                Some((_, code)) => db::creation_by_code(&db, code)?,
                None => None,
            };
            // one taken down still says how much it holds, not its name
            let name = match c {
                Some(c) if !matches!(c.listing.as_str(), "removed" | "hidden") => c.name,
                Some(_) => "A game that was taken down".into(),
                None => game.split_once(':').map_or(game.clone(), |g| g.1.replace('-', " ")),
            };
            out.push(Kept { game, name, bytes: data.len(), updated, older_at: if older.is_empty() { 0 } else { older_at } });
        }
        Ok(out)
    }

    /// Starts a game over, or puts back how it was before its last update.
    /// A copy playing it now loses its hold, so it can't write over this.
    pub fn change_save(&self, me: &Account, game: &str, back: bool) -> R<()> {
        let set = if back { "data = older, version = older_version, older = '', older_at = 0" } else { "data = '{}', older = '', older_at = 0" };
        let also = if back { " AND older <> ''" } else { "" };
        let n = self.db().execute(&format!("UPDATE saves SET {set}, rev = rev + 1, holder = '', held = 0, updated = ?3 WHERE account = ?1 AND game = ?2{also}"), params![me.user_id, game, now()])?;
        if n == 0 {
            return fail(404, "there's nothing kept there");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::tests::{account, app};

    fn server(app: &App, owner: &Account, token: &str, ours: bool) {
        app.db()
            .execute("INSERT INTO servers (owner, token_hash, name, ours, created) VALUES (?1, ?2, 'S', ?3, 0)", params![owner.user_id, crate::codes::sha256_hex(token.as_bytes()), ours])
            .unwrap();
    }

    fn ask(act: &str, place: &str, rev: i64, data: Option<Value>) -> Ask {
        Ask { act: act.into(), game: "code:ABCDEFGH".into(), handle: "ada".into(), place: place.into(), rev, data, version: 1, tag: 7, take: false }
    }

    #[tokio::test]
    async fn progress_moves_between_copies_and_never_backwards() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        server(&app, &ada, "ours", true);
        server(&app, &ada, "theirs", false);
        let one = |a: Ask| app.saves("ours", vec![a]).unwrap().remove(0);
        assert_eq!(app.saves("theirs", vec![ask("open", "a", 0, None)]).unwrap_err().status, 403, "only our own servers");
        assert_eq!(one(Ask { handle: "nobody".into(), ..ask("open", "a", 0, None) }).state, "nobody");

        let a = one(ask("open", "a", 0, None));
        assert_eq!((a.state.as_str(), a.data.clone()), ("ok", Some(json!({}))));
        assert_eq!(one(ask("keep", "a", a.rev, Some(json!({ "coins": 5 })))).state, "ok");
        // another copy waits its turn, until this one gives it back
        assert_eq!(one(ask("open", "b", 0, None)).state, "wait");
        assert_eq!(one(ask("close", "a", a.rev, Some(json!({ "coins": 6 })))).state, "ok");
        // saying so again changes nothing
        assert_eq!(one(ask("close", "a", a.rev, Some(json!({ "coins": 6 })))).state, "ok");
        let b = one(ask("open", "b", 0, None));
        assert_eq!(b.data, Some(json!({ "coins": 6 })));
        assert_eq!(one(ask("keep", "a", a.rev, Some(json!({ "coins": 1 })))).state, "lost", "too late");
        // taken over from a copy that never gave it back
        let c = one(Ask { take: true, ..ask("open", "c", 0, None) });
        assert_eq!(c.state, "ok");
        assert_eq!(one(ask("keep", "b", b.rev, Some(json!({})))).state, "lost");
        // and one that went quiet
        app.db().execute("UPDATE saves SET held = held - 100", params![]).unwrap();
        assert_eq!(one(ask("open", "d", 0, None)).state, "ok");
        assert!(app.saves("ours", vec![ask("keep", "d", 9, Some(json!([1])))]).is_err());
        assert_eq!(app.saves("ours", vec![ask("keep", "d", 9, Some(json!({ "x": "y".repeat(MOST) })))]).unwrap_err().status, 413);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_player_sees_what_games_keep_and_can_start_over_or_go_back() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        server(&app, &ada, "ours", true);
        let one = |a: Ask| app.saves("ours", vec![a]).unwrap().remove(0);
        let a = one(ask("open", "a", 0, None));
        assert!(app.my_saves(&ada).unwrap().is_empty(), "nothing's kept yet");
        one(ask("close", "a", a.rev, Some(json!({ "level": 3 }))));
        // the game's next version spoils it
        let b = one(Ask { version: 2, ..ask("open", "a", 0, None) });
        one(ask("keep", "a", b.rev, Some(json!({ "level": 0 }))));
        let mine = app.my_saves(&ada).unwrap();
        assert!(mine.len() == 1 && mine[0].older_at > 0);
        app.change_save(&ada, "code:ABCDEFGH", true).unwrap();
        assert_eq!(one(ask("keep", "a", b.rev, Some(json!({ "level": 0 })))).state, "lost");
        let c = one(ask("open", "a", 0, None));
        assert_eq!(c.data, Some(json!({ "level": 3 })));
        app.change_save(&ada, "code:ABCDEFGH", false).unwrap();
        assert!(app.my_saves(&ada).unwrap().is_empty());
        assert_eq!(app.change_save(&ada, "code:ZZZZZZZZ", false).unwrap_err().status, 404);
        let _ = std::fs::remove_dir_all(dir);
    }
}
