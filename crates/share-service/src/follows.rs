//! Following makers: what they make next shows up in a player's Discover.
//! A follow says nothing to anyone but the maker (and to them only how
//! many), carries no messages, and ends with a block either way. Makers
//! under 13 can't be followed: whoever tries hears what they'd hear for a
//! name nobody has.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{json, Value};

use crate::db::{self, now, Account};
use crate::discover::{Item, Now, Page, Row, ROW_MOST};
use crate::limits::{self, Doing};
use crate::market::{fail, App, R};
use crate::sql::{params, Connection};

/// As many makers as one player follows.
const MOST: i64 = 500;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS follows (
    follower TEXT NOT NULL REFERENCES accounts(user_id),
    maker TEXT NOT NULL REFERENCES accounts(user_id),
    since BIGINT NOT NULL,
    PRIMARY KEY (follower, maker)
);
CREATE INDEX IF NOT EXISTS follows_maker ON follows(maker);
"#;

/// A maker someone follows, with the newest thing of theirs.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Maker {
    pub handle: String,
    pub name: String,
    pub since: i64,
    /// What they have on the market that this player may see.
    pub things: i64,
    pub newest: String,
    pub newest_key: String,
    pub newest_at: i64,
}

/// Whether anyone may follow this account.
fn followable(a: &Account) -> bool {
    !a.young && !a.banned
}

pub fn following(db: &Connection, who: &str, maker: &str) -> crate::sql::Result<bool> {
    db.prepare("SELECT 1 FROM follows WHERE follower = ?1 AND maker = ?2")?.exists(params![who, maker])
}

/// Ends what follows there are between two people.
pub fn part(db: &Connection, a: &str, b: &str) -> crate::sql::Result<()> {
    db.execute("DELETE FROM follows WHERE (follower = ?1 AND maker = ?2) OR (follower = ?2 AND maker = ?1)", params![a, b])?;
    Ok(())
}

/// Whether `me` follows the maker of something, for its page; nothing when
/// they can't be followed.
pub fn on_page(db: &Connection, me: &Account, owner: &str) -> R<Option<bool>> {
    if owner == me.user_id {
        return Ok(None);
    }
    match db::account(db, owner)? {
        Some(a) if followable(&a) && !crate::friends::blocked_between(db, &me.user_id, owner)? => Ok(Some(following(db, &me.user_id, owner)?)),
        _ => Ok(None),
    }
}

impl App {
    pub fn follow(&self, me: &Account, handle: &str, on: bool) -> R<bool> {
        let db = self.db();
        let nobody = || fail(404, "there's no maker by that name to follow");
        let Some(maker) = db::account_by_handle(&db, handle.trim().trim_start_matches('@'))? else { return nobody() };
        if !on {
            db.execute("DELETE FROM follows WHERE follower = ?1 AND maker = ?2", params![me.user_id, maker.user_id])?;
            return Ok(false);
        }
        if maker.user_id == me.user_id {
            return fail(409, "that's you");
        }
        if me.banned {
            return fail(403, "you can't follow anyone just now");
        }
        if !followable(&maker) || crate::friends::blocked_between(&db, &me.user_id, &maker.user_id)? {
            return nobody();
        }
        if following(&db, &me.user_id, &maker.user_id)? {
            return Ok(true);
        }
        let n: i64 = db.query_row("SELECT COUNT(*) FROM follows WHERE follower = ?1", [&me.user_id], |r| r.get(0))?;
        if n >= MOST {
            return fail(409, "that's as many makers as you can follow: stop following one first");
        }
        limits::take(&db, me, Doing::Follow, &maker.user_id)?;
        db.execute("INSERT INTO follows (follower, maker, since) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![me.user_id, maker.user_id, now()])?;
        Ok(true)
    }

    /// The makers a player follows, whoever has the newest thing first, and
    /// how many follow them.
    pub fn follows(&self, me: &Account) -> R<Value> {
        let db = self.db();
        let mut st = db.prepare("SELECT a.handle, a.name, f.since FROM follows f JOIN accounts a ON a.user_id = f.maker WHERE f.follower = ?1 AND a.banned = 0 AND a.young = 0 ORDER BY f.since DESC")?;
        let list = st.query_map([&me.user_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?.collect::<Result<Vec<_>, _>>()?;
        let mut st = db.prepare("SELECT c.code FROM creations c JOIN follows f ON f.maker = c.owner WHERE f.follower = ?1 AND c.listing = 'listed' ORDER BY c.updated DESC")?;
        let codes = st.query_map([&me.user_id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        let mine: i64 = db.query_row("SELECT COUNT(*) FROM follows WHERE maker = ?1", [&me.user_id], |r| r.get(0))?;
        drop(st);
        drop(db);
        // named as this player may see them, newest first
        let made = if codes.is_empty() { vec![] } else { self.items(me.young, &codes, &Now::default())? };
        let mut makers: Vec<Maker> = list
            .into_iter()
            .map(|(handle, name, since)| {
                let new = made.iter().find(|m| m.handle == handle);
                Maker {
                    things: made.iter().filter(|m| m.handle == handle).count() as i64,
                    newest: new.map(|m| m.name.clone()).unwrap_or_default(),
                    newest_key: new.map(|m| m.key.clone()).unwrap_or_default(),
                    newest_at: new.map_or(0, |m| m.updated),
                    handle,
                    name,
                    since,
                }
            })
            .collect();
        makers.sort_by_key(|m| std::cmp::Reverse(m.newest_at));
        Ok(json!({ "makers": makers, "followers": mine }))
    }

    /// The rows of Discover that are this player's own: where their friends
    /// are, what the makers they follow made, and their favorites. Apart from
    /// the page everyone gets, which is kept and handed out for a minute.
    pub fn discover_mine(&self, me: &Account, make: bool, live: &Now) -> R<Page> {
        let friends: Vec<String> = if make { vec![] } else {
            let mut v: Vec<(String, i64)> = self.friends_in(me)?.into_iter().collect();
            v.sort_by_key(|x| std::cmp::Reverse(x.1));
            v.into_iter().map(|x| x.0).collect()
        };
        let (made, kept) = {
            let db = self.db();
            let codes = |sql: &str| -> R<Vec<String>> {
                let mut st = db.prepare(sql)?;
                let v = st.query_map([&me.user_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
                Ok(v)
            };
            (
                codes("SELECT c.code FROM creations c JOIN follows f ON f.maker = c.owner WHERE f.follower = ?1 AND c.listing = 'listed' ORDER BY c.updated DESC LIMIT 200")?,
                codes("SELECT c.code FROM creations c JOIN stars s ON s.creation = c.id WHERE s.user_id = ?1 AND c.listing = 'listed' ORDER BY s.created DESC LIMIT 200")?,
            )
        };
        let mut page = Page::default();
        let because = if make { vec![] } else { self.because(me, live)? };
        // favorites made for a holiday that's come round again
        let back: Vec<(String, Vec<String>)> = {
            let db = self.db();
            let mut v = vec![];
            for h in crate::discover::holidays_on(&db, now())? {
                let mut st = db.prepare("SELECT c.code FROM creations c JOIN stars s ON s.creation = c.id WHERE s.user_id = ?1 AND c.listing = 'listed' AND c.themes LIKE ?2 AND c.listed_at < ?3 AND s.created < ?3 ORDER BY c.updated DESC LIMIT 24")?;
                let codes: Vec<String> = st.query_map(params![me.user_id, format!("% {} %", h.theme), h.starts], |r| r.get(0))?.collect::<Result<_, _>>()?;
                v.push((h.name, codes));
            }
            v
        };
        let all: Vec<String> = friends.iter().chain(&made).chain(&kept).chain(because.iter().flat_map(|b| &b.1)).chain(back.iter().flat_map(|b| &b.1)).cloned().collect::<HashSet<_>>().into_iter().collect();
        if all.is_empty() {
            return Ok(page);
        }
        let known = self.items(me.young, &all, live)?;
        let mut put = |id: &str, title: &str, keys: &[String]| {
            let items: Vec<Item> = keys.iter().filter_map(|k| known.iter().find(|i| i.key == *k && i.play.is_empty() == make)).take(ROW_MOST).cloned().collect();
            if !items.is_empty() {
                page.rows.push(Row { id: id.into(), title: title.into(), items, ..Default::default() });
            }
        };
        put("friends-in", "Friends are playing", &friends);
        for (name, codes) in &back {
            put("back", &format!("Back for {name}"), codes);
        }
        put("follows", "From makers you follow", &made);
        put("favorites", "Your favorites", &kept);
        for (name, codes) in &because {
            put("because", &format!("Because you played {name}"), codes);
        }
        Ok(page)
    }

    /// For the two games this player played last: what others who played it
    /// also play, or failing that its own genres, less what they've played.
    fn because(&self, me: &Account, live: &Now) -> R<Vec<(String, Vec<String>)>> {
        let (played, also) = {
            let db = self.db();
            let mut st = db.prepare("SELECT game FROM (SELECT c.code AS game, p.day FROM plays p JOIN creations c ON c.id = p.creation WHERE p.who = ?1 UNION ALL SELECT game, day FROM play_time WHERE who = ?1 AND seconds >= 60) x GROUP BY game ORDER BY MAX(day) DESC, COUNT(*) DESC, game")?;
            let played: Vec<String> = st.query_map([&me.user_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let mut also = vec![];
            for g in played.iter().take(6) {
                let mut st = db.prepare("SELECT other FROM also_played WHERE game = ?1 ORDER BY score DESC LIMIT 40")?;
                also.push(st.query_map([g], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?);
            }
            (played, also)
        };
        let known = self.items(me.young, &played, live)?;
        let mut out: Vec<(String, Vec<String>)> = vec![];
        let mut said: HashSet<String> = played.iter().cloned().collect();
        for (g, others) in played.iter().zip(also) {
            let Some(it) = known.iter().find(|i| i.key == *g && !i.play.is_empty()) else { continue };
            let mut keys = others;
            if keys.len() < 4 {
                if let Some(genre) = it.genres.first() {
                    keys.extend(self.look(me.young, &crate::discover::Look { tab: "play".into(), genre: genre.clone(), ..Default::default() }, live)?.0.into_iter().map(|i| i.key));
                }
            }
            keys.retain(|k| said.insert(k.clone()));
            // one or two more isn't a row to choose from
            if keys.len() >= 3 {
                out.push((it.name.clone(), keys));
            }
            if out.len() == 2 {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::tests::{account, app};

    #[test]
    fn following_a_maker() {
        let (app, _dir) = app();
        let (ada, bo) = (account(&app, "ada", false), account(&app, "bo", false));
        assert!(app.follow(&ada, "@bo", true).unwrap());
        assert!(app.follow(&ada, "bo", true).unwrap(), "twice is once");
        let v = app.follows(&ada).unwrap();
        assert_eq!(v["makers"][0]["handle"], "bo");
        assert_eq!(v["makers"][0]["things"], 0);
        assert_eq!(app.follows(&bo).unwrap()["followers"], 1);
        assert_eq!(app.follow(&ada, "ada", true).unwrap_err().status, 409);
        assert_eq!(app.follow(&ada, "nobody-here", true).unwrap_err().status, 404);
        assert_eq!(on_page(&app.db(), &ada, &bo.user_id).unwrap(), Some(true));
        assert_eq!(on_page(&app.db(), &ada, &ada.user_id).unwrap(), None);
        // off, on and off again is enough changing your mind for a day
        assert!(!app.follow(&ada, "bo", false).unwrap());
        assert!(app.follow(&ada, "bo", true).unwrap());
        app.follow(&ada, "bo", false).unwrap();
        assert_eq!(app.follow(&ada, "bo", true).unwrap_err().status, 429);
        // a block ends it, both ways, and looks like nobody
        app.follow(&bo, "ada", true).unwrap();
        app.block(&ada, "bo").unwrap();
        assert_eq!(app.follows(&bo).unwrap()["makers"], json!([]));
        assert_eq!(app.follow(&bo, "ada", true).unwrap_err().status, 404);
    }

    #[test]
    fn makers_under_13_cant_be_followed() {
        let (app, _dir) = app();
        let (ada, kid) = (account(&app, "ada", false), account(&app, "kid", false));
        app.follow(&ada, "kid", true).unwrap();
        app.db().execute("UPDATE accounts SET young = 1 WHERE user_id = ?1", [&kid.user_id]).unwrap();
        assert_eq!(app.follows(&ada).unwrap()["makers"], json!([]), "nor kept on the list");
        assert_eq!(app.follow(&ada, "kid", true).unwrap_err().message, app.follow(&ada, "nobody-here", true).unwrap_err().message);
        assert_eq!(on_page(&app.db(), &ada, &kid.user_id).unwrap(), None);
    }
}
