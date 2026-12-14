//! Players' own tags. A player with a tag of their own asks for it with a
//! picture (a PNG); a person looks at it (the same automatic check as pieces
//! runs first); approving gives them the `own_tag` right and lists the tag.
//! Games fetch the signed list of tags (id, owner's handle, size and the
//! picture by hash), and a player's pass (`tagpass`) says which one is
//! theirs. A moderator can take a tag back at once, and a ban does too.

use base64::Engine;
use crate::sql::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::codes;
use crate::db::{self, now, Account};
use crate::groups;
use crate::market::{fail, Fail, App, R};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS tags (
    id TEXT PRIMARY KEY,
    -- one tag per account, ever
    owner TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    width BIGINT NOT NULL,
    height BIGINT NOT NULL,
    sha256 TEXT NOT NULL,
    -- 'waiting', 'listed', 'rejected' or 'removed'
    status TEXT NOT NULL,
    why TEXT NOT NULL DEFAULT '',
    decided_by TEXT,
    created BIGINT NOT NULL
);
"#;

/// Pixels to a block of a tag's picture.
pub const PIXELS_A_BLOCK: u32 = 32;
/// The largest tag, in blocks: as the house tags.
pub const MAX_WIDE: u32 = 9;
pub const MAX_HIGH: u32 = 3;
pub const MAX_BYTES: usize = 96 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tag {
    pub id: String,
    /// The owner's market handle.
    pub by: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Request {
    pub id: String,
    pub by: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub status: String,
    pub why: String,
    pub created: i64,
}

/// What a picture says about itself: (width, height) in blocks.
pub fn size_of(bytes: &[u8]) -> Result<(u32, u32), String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!("that picture is over {} KB", MAX_BYTES / 1024));
    }
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map_err(|_| "that isn't a PNG picture".to_string())?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || w % PIXELS_A_BLOCK != 0 || h % PIXELS_A_BLOCK != 0 {
        return Err(format!("a tag's picture is a whole number of blocks of {PIXELS_A_BLOCK} by {PIXELS_A_BLOCK} pixels"));
    }
    let (bw, bh) = (w / PIXELS_A_BLOCK, h / PIXELS_A_BLOCK);
    if bw > MAX_WIDE || bh > MAX_HIGH {
        return Err(format!("a tag is at most {MAX_WIDE} blocks wide and {MAX_HIGH} high ({} by {} pixels)", MAX_WIDE * PIXELS_A_BLOCK, MAX_HIGH * PIXELS_A_BLOCK));
    }
    Ok((bw, bh))
}

fn tag_id(sha: &str) -> String {
    format!("own-{}", &sha[..10])
}

const COLS: &str = "t.id, COALESCE(a.handle, ''), t.name, t.width, t.height, t.sha256, t.status, t.why, t.created";
const FROM: &str = "FROM tags t LEFT JOIN accounts a ON a.user_id = t.owner";

fn request_row(r: &crate::sql::Row) -> crate::sql::Result<Request> {
    Ok(Request { id: r.get(0)?, by: r.get(1)?, name: r.get(2)?, width: r.get(3)?, height: r.get(4)?, status: r.get(6)?, why: r.get(7)?, created: r.get(8)? })
}

/// Signs text the way passes are signed: the text, a dot, the signature.
pub fn sign_text(app: &App, json: &str) -> String {
    let sig = codes::sign(&app.key, json);
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let sig = base64::engine::general_purpose::STANDARD.decode(sig).unwrap_or_default();
    format!("{}.{}", b64.encode(json), b64.encode(sig))
}

/// What a tag pass says: this account, which own tag, whether the house tags
/// are theirs, and until when.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TagPass {
    pub handle: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub own: String,
    #[serde(default)]
    pub house: bool,
    pub exp: i64,
}

/// A day: how long a pass lasts before the game asks for another.
pub const PASS_SECONDS: i64 = 86400;

impl App {
    /// Asks for a tag of one's own. A person looks at it before it's listed.
    pub async fn request_tag(&self, me: &Account, name: &str, bytes: &[u8]) -> R<Request> {
        if me.banned {
            return fail(403, "this account can't ask for a tag");
        }
        if me.young {
            return fail(403, "younger players don't make tags of their own");
        }
        let name: String = name.trim().chars().take(30).collect();
        if name.is_empty() {
            return fail(400, "give the tag a name");
        }
        let found = self.words.find(&name);
        if !found.is_empty() {
            return fail(400, format!("the name uses a word that isn't allowed here: {}", found.join(", ")));
        }
        let (width, height) = size_of(bytes).map_err(|m| Fail { status: 400, message: m })?;
        let sha = codes::sha256_hex(bytes);
        let verdict = {
            let b = bytes.to_vec();
            tokio::task::spawn_blocking(move || crate::pieces::image_check(&b)).await.unwrap_or(crate::pieces::Verdict::Unsure)
        };
        let (status, why) = match verdict {
            crate::pieces::Verdict::Reject(w) => ("rejected", w),
            _ => ("waiting", "A person will look at it first.".to_string()),
        };
        self.store.put(&sha, bytes).await.map_err(|e| Fail { status: 500, message: e })?;
        let db = self.db();
        let id = tag_id(&sha);
        // one tag each, ever: a rejected or waiting request is replaced by a
        // new one, a listed or removed tag never is
        let have: Option<String> = db.query_row("SELECT status FROM tags WHERE owner = ?1", [&me.user_id], |r| r.get(0)).optional()?;
        match have.as_deref() {
            Some("listed") => return fail(409, "you already have a tag; there's one each"),
            Some("removed") => return fail(403, "your tag was taken back by a moderator"),
            Some(_) => {
                db.execute("DELETE FROM tags WHERE owner = ?1", [&me.user_id])?;
            }
            None => {}
        }
        db.execute(
            "INSERT INTO tags (id, owner, name, width, height, sha256, status, why, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id, me.user_id, name, width, height, sha, status, why, now()],
        )?;
        db::log(&db, &me.user_id, "tag.request", &id, status);
        Ok(db.query_row(&format!("SELECT {COLS} {FROM} WHERE t.id = ?1"), [&id], request_row)?)
    }

    pub fn my_tag(&self, me: &Account) -> R<Option<Request>> {
        let db = self.db();
        Ok(db.query_row(&format!("SELECT {COLS} {FROM} WHERE t.owner = ?1"), [&me.user_id], request_row).optional()?)
    }

    /// What's waiting for a person to look at.
    pub fn tag_queue(&self, moderator: &Account) -> R<Vec<Request>> {
        if !moderator.moderator {
            return fail(403, "only moderators can do that");
        }
        let db = self.db();
        let mut st = db.prepare(&format!("SELECT {COLS} {FROM} WHERE t.status = 'waiting' ORDER BY t.created"))?;
        let rows = st.query_map([], request_row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// A moderator's decision: `approve` lists the tag and gives its owner the
    /// right to it; `reject` turns it down with a reason; `remove` takes a
    /// listed tag back for good.
    pub fn tag_decide(&self, moderator: &Account, id: &str, action: &str, why: &str) -> R<Request> {
        if !moderator.moderator {
            return fail(403, "only moderators can do that");
        }
        let db = self.db();
        let row: Option<(String, String)> = db.query_row("SELECT owner, status FROM tags WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let Some((owner, status)) = row else { return fail(404, "no tag has that id") };
        let tx = db.unchecked_transaction()?;
        match action {
            "approve" if status == "waiting" => {
                self.grant_own_tag(&tx, &moderator.user_id, &owner, id)?;
                tx.execute("UPDATE tags SET status = 'listed', why = '', decided_by = ?2 WHERE id = ?1", params![id, moderator.user_id])?;
            }
            "reject" if status == "waiting" => {
                tx.execute("UPDATE tags SET status = 'rejected', why = ?2, decided_by = ?3 WHERE id = ?1", params![id, if why.trim().is_empty() { "A moderator turned it down." } else { why.trim() }, moderator.user_id])?;
            }
            "remove" if status == "listed" => {
                self.revoke_own_tag(&tx, &moderator.user_id, &owner)?;
                tx.execute("UPDATE tags SET status = 'removed', why = ?2, decided_by = ?3 WHERE id = ?1", params![id, why.trim(), moderator.user_id])?;
            }
            _ => return fail(409, "that tag isn't in a state for that"),
        }
        db::log(&tx, &moderator.user_id, &format!("tag.{action}"), id, why);
        tx.commit()?;
        Ok(db.query_row(&format!("SELECT {COLS} {FROM} WHERE t.id = ?1"), [id], request_row)?)
    }

    /// Every listed tag whose owner isn't banned.
    pub fn listed_tags(&self) -> R<Vec<Tag>> {
        let db = self.db();
        let mut st = db.prepare("SELECT t.id, a.handle, t.name, t.width, t.height, t.sha256 FROM tags t JOIN accounts a ON a.user_id = t.owner WHERE t.status = 'listed' AND a.banned = 0 ORDER BY t.created")?;
        let rows = st.query_map([], |r| Ok(Tag { id: r.get(0)?, by: r.get(1)?, name: r.get(2)?, width: r.get(3)?, height: r.get(4)?, sha256: r.get(5)? }))?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// The signed list games fetch: JSON `{ "tags": [...], "exp": ... }`.
    pub fn signed_tags(&self) -> R<String> {
        let list = self.listed_tags()?;
        let json = serde_json::to_string(&serde_json::json!({ "tags": list, "exp": now() + PASS_SECONDS })).map_err(|e| Fail { status: 500, message: e.to_string() })?;
        Ok(sign_text(self, &json))
    }

    /// A listed tag's picture.
    pub async fn tag_picture(&self, id: &str) -> R<Vec<u8>> {
        let sha: Option<String> = self.db().query_row("SELECT sha256 FROM tags WHERE id = ?1 AND status = 'listed'", [id], |r| r.get(0)).optional()?;
        let Some(sha) = sha else { return fail(404, "no tag has that id") };
        match self.store.get(&sha).await {
            Ok(Some(b)) if codes::sha256_hex(&b) == sha => Ok(b),
            _ => fail(404, "that tag's picture is missing"),
        }
    }

    /// This account's pass for the game to show hosts: signed, for a day.
    pub fn tag_pass(&self, me: &Account) -> R<String> {
        let rights = self.rights_of(me)?;
        let own = {
            let db = self.db();
            own_listed(&db, me, rights.own_tag.as_deref())?
        };
        let pass = TagPass { handle: me.handle.clone(), own: own.unwrap_or_default(), house: rights.house_tags, exp: now() + PASS_SECONDS };
        let json = serde_json::to_string(&pass).map_err(|e| Fail { status: 500, message: e.to_string() })?;
        Ok(sign_text(self, &json))
    }
}

/// The own tag an account may wear: the right and a listed tag agree.
fn own_listed(db: &Connection, me: &Account, right: Option<&str>) -> R<Option<String>> {
    let Some(id) = right else { return Ok(None) };
    let ok = db.prepare_cached("SELECT 1 FROM tags WHERE id = ?1 AND owner = ?2 AND status = 'listed'")?.exists(params![id, me.user_id])?;
    Ok(ok.then(|| id.to_string()))
}

#[allow(dead_code)]
const _: &str = groups::OWN_TAG;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::tests::{account, app};

    fn png(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([shade, 40, 90, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn sizes_are_whole_blocks_and_never_past_the_house_tag() {
        assert_eq!(size_of(&png(96, 64, 1)).unwrap(), (3, 2));
        assert_eq!(size_of(&png(288, 96, 1)).unwrap(), (9, 3));
        assert!(size_of(&png(300, 96, 1)).is_err());
        assert!(size_of(&png(320, 96, 1)).is_err(), "ten blocks is too wide");
        assert!(size_of(&png(96, 128, 1)).is_err(), "four blocks is too tall");
        assert!(size_of(b"not a png").is_err());
    }

    #[tokio::test]
    async fn a_tag_is_asked_for_looked_at_listed_and_taken_back() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        let mo = account(&app, "mo", true);
        let bytes = png(192, 64, 7);
        let asked = app.request_tag(&ada, "Ada", &bytes).await.unwrap();
        assert_eq!(asked.status, "waiting");
        assert_eq!((asked.width, asked.height), (6, 2));
        assert!(app.listed_tags().unwrap().is_empty(), "nothing is listed before a person looks");
        assert_eq!(app.rights_of(&ada).unwrap().own_tag, None);
        assert_eq!(app.tag_queue(&ada).unwrap_err().status, 403);
        assert_eq!(app.tag_queue(&mo).unwrap().len(), 1);
        assert_eq!(app.tag_decide(&ada, &asked.id, "approve", "").unwrap_err().status, 403);
        app.tag_decide(&mo, &asked.id, "approve", "").unwrap();
        assert_eq!(app.rights_of(&ada).unwrap().own_tag.as_deref(), Some(asked.id.as_str()));
        assert_eq!(app.listed_tags().unwrap().len(), 1);
        assert_eq!(app.tag_picture(&asked.id).await.unwrap(), bytes);
        // a second request is refused: one each, ever
        assert_eq!(app.request_tag(&ada, "Again", &png(96, 32, 9)).await.unwrap_err().status, 409);
        // the pass carries the tag and (not being team) no house tags
        let pass = app.tag_pass(&ada).unwrap();
        let body: TagPass = serde_json::from_slice(&base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(pass.split('.').next().unwrap()).unwrap()).unwrap();
        assert_eq!((body.own.as_str(), body.house), (asked.id.as_str(), false));
        // a moderator takes it back: no right, no listing, no new ask
        app.tag_decide(&mo, &asked.id, "remove", "not kind").unwrap();
        assert_eq!(app.rights_of(&ada).unwrap().own_tag, None);
        assert!(app.listed_tags().unwrap().is_empty());
        assert_eq!(app.request_tag(&ada, "Again", &png(96, 32, 9)).await.unwrap_err().status, 403);
        assert!(app.tag_picture(&asked.id).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn younger_players_and_bad_words_are_turned_away_and_a_rejected_ask_can_be_redone() {
        let (app, dir) = app();
        let mut kid = account(&app, "kid", false);
        kid.young = true;
        assert_eq!(app.request_tag(&kid, "Kid", &png(96, 32, 1)).await.unwrap_err().status, 403);
        let ada = account(&app, "ada", false);
        let mo = account(&app, "mo", true);
        let a = app.request_tag(&ada, "Ada", &png(96, 32, 1)).await.unwrap();
        app.tag_decide(&mo, &a.id, "reject", "try again").unwrap();
        assert_eq!(app.my_tag(&ada).unwrap().unwrap().status, "rejected");
        let b = app.request_tag(&ada, "Ada", &png(96, 32, 2)).await.unwrap();
        assert_eq!(b.status, "waiting");
        assert_ne!(a.id, b.id);
        let _ = std::fs::remove_dir_all(dir);
    }
}
