//! Pieces players make for slots (hair, hats, glasses, backs, necks): kept
//! by hash, checked with the same code the game uses (`potluck-pieces`),
//! looked at by an automatic image check, then listed, starred, reported
//! and decided on by moderators. A piece nobody has approved yet is seen
//! only by its maker and the moderators; younger players see only pieces
//! the check or a moderator marked all ages.

use potluck_pieces::{id_of, Piece, Slot};
use crate::sql::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::db::{self, now, Account};
use crate::market::{fail, App, R};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS pieces (
    id TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    slot TEXT NOT NULL,
    name TEXT NOT NULL,
    tags TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL,
    all_ages BIGINT NOT NULL DEFAULT 0,
    hidden BIGINT NOT NULL DEFAULT 0,
    stars BIGINT NOT NULL DEFAULT 0,
    why TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS pieces_slot ON pieces(slot, status);
CREATE TABLE IF NOT EXISTS piece_stars (
    user_id TEXT NOT NULL,
    piece TEXT NOT NULL REFERENCES pieces(id),
    created BIGINT NOT NULL,
    PRIMARY KEY (user_id, piece)
);
CREATE TABLE IF NOT EXISTS piece_reports (
    id BIGSERIAL PRIMARY KEY,
    piece TEXT NOT NULL REFERENCES pieces(id),
    reporter TEXT NOT NULL,
    reason TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    open BIGINT NOT NULL DEFAULT 1
);
"#;

/// Pieces one player may share in an hour.
pub const PER_HOUR: i64 = 10;
/// Reports one player may make in an hour.
pub const REPORTS_PER_HOUR: i64 = 20;
pub const PAGE: i64 = 48;

/// What the automatic image check says.
#[derive(Debug, PartialEq, Clone)]
pub enum Verdict {
    Pass,
    Unsure,
    Reject(String),
}

/// Runs the configured image check (`POTLUCK_PIECE_CHECK`, a command given
/// the piece's file and four side pictures' folder is left for later: for
/// now just the file) and reads its first line: `pass`, `unsure` or
/// `reject REASON`. With no command, or when it fails, a person decides.
pub fn image_check(bytes: &[u8]) -> Verdict {
    let Ok(cmd) = std::env::var("POTLUCK_PIECE_CHECK") else { return Verdict::Unsure };
    let dir = std::env::temp_dir().join(format!("piece-check-{}", id_of(bytes)));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("piece.json");
    if std::fs::write(&file, bytes).is_err() {
        return Verdict::Unsure;
    }
    let out = std::process::Command::new(&cmd).arg(&file).output();
    let _ = std::fs::remove_dir_all(&dir);
    let Ok(out) = out else { return Verdict::Unsure };
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next().unwrap_or("").trim();
    match line.split_once(' ').unwrap_or((line, "")) {
        ("pass", _) if out.status.success() => Verdict::Pass,
        ("reject", why) if out.status.success() => Verdict::Reject(if why.is_empty() { "The image check turned it down.".into() } else { why.into() }),
        _ => Verdict::Unsure,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    pub id: String,
    pub slot: String,
    pub name: String,
    pub tags: Vec<String>,
    pub by: String,
    pub stars: i64,
    pub status: String,
    pub all_ages: bool,
    pub why: String,
    pub created: i64,
}

const COLS: &str = "p.id, p.slot, p.name, p.tags, COALESCE(a.handle, ''), p.stars, p.status, p.all_ages, p.why, p.created, p.hidden, p.owner";
const FROM: &str = "FROM pieces p LEFT JOIN accounts a ON a.user_id = p.owner";

fn row(r: &crate::sql::Row) -> crate::sql::Result<(Listed, bool, String)> {
    let tags: String = r.get(3)?;
    Ok((
        Listed {
            id: r.get(0)?,
            slot: r.get(1)?,
            name: r.get(2)?,
            tags: tags.split(',').filter(|t| !t.is_empty()).map(String::from).collect(),
            by: r.get(4)?,
            stars: r.get(5)?,
            status: r.get(6)?,
            all_ages: r.get::<_, i64>(7)? != 0,
            why: r.get(8)?,
            created: r.get(9)?,
        },
        r.get::<_, i64>(10)? != 0,
        r.get(11)?,
    ))
}

/// Whether `me` may see a piece: everyone sees what's listed and not
/// hidden (younger players only what's all ages); makers see their own
/// whatever its state; moderators see all.
pub fn visible(p: &Listed, hidden: bool, owner: &str, me: Option<&Account>, young: bool) -> bool {
    if let Some(me) = me {
        if me.moderator || me.user_id == owner {
            return true;
        }
    }
    p.status == "listed" && !hidden && (!young || p.all_ages)
}

/// Shares a piece: checks it, keeps its row (the file itself goes in the
/// store by the caller), and decides by the verdict. Returns the row and
/// whether this is a new one.
pub fn add(db: &Connection, me: &Account, bytes: &[u8], piece: &Piece, verdict: Verdict, words: &crate::checks::Words) -> R<Listed> {
    if me.banned {
        return fail(403, "this account can't share");
    }
    let id = id_of(bytes);
    let shown = format!("{} {}", piece.name, piece.tags.join(" "));
    let found = words.find(&shown);
    if !found.is_empty() {
        return fail(400, format!("The name or tags use a word that isn't allowed here: {}.", found.join(", ")));
    }
    if let Some(have) = get(db, &id)? {
        return Ok(have.0);
    }
    let recent: i64 = db.query_row("SELECT COUNT(*) FROM pieces WHERE owner = ?1 AND created > ?2", params![me.user_id, now() - 3600], |r| r.get(0))?;
    if recent >= PER_HOUR && !me.moderator {
        return fail(429, "that's a lot of pieces in an hour; try again later");
    }
    let (status, all_ages, why) = match verdict {
        Verdict::Pass => ("listed", 1, String::new()),
        Verdict::Unsure => ("waiting", 0, "A person will look at it first.".to_string()),
        Verdict::Reject(w) => ("rejected", 0, w),
    };
    db.execute(
        "INSERT INTO pieces (id, owner, slot, name, tags, status, all_ages, why, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, me.user_id, piece.slot.key(), piece.name, piece.tags.join(","), status, all_ages, why, now()],
    )?;
    db::log(db, &me.user_id, "piece.share", &id, status);
    Ok(get(db, &id)?.map(|g| g.0).ok_or(()).or_else(|_| fail(500, "lost the piece"))?)
}

pub fn get(db: &Connection, id: &str) -> R<Option<(Listed, bool, String)>> {
    Ok(db.query_row(&format!("SELECT {COLS} {FROM} WHERE p.id = ?1"), [id], row).optional()?)
}

#[derive(Default)]
pub struct Query {
    pub slot: Option<String>,
    pub sort: String,
    pub q: String,
    pub mine: bool,
    pub page: i64,
}

/// A page of the library, for the viewer.
pub fn list(db: &Connection, me: Option<&Account>, young: bool, q: &Query) -> R<Vec<Listed>> {
    let order = match q.sort.as_str() {
        "stars" | "popular" => "p.stars DESC, p.created DESC",
        _ => "p.created DESC",
    };
    let mut stmt = db.prepare(&format!("SELECT {COLS} {FROM} WHERE (?1 = '' OR p.slot = ?1) ORDER BY {order}"))?;
    let slot = q.slot.clone().unwrap_or_default();
    let needle = q.q.trim().to_lowercase();
    let rows = stmt.query_map([slot], row)?;
    let mut out = vec![];
    for r in rows {
        let (p, hidden, owner) = r?;
        if q.mine && me.map(|m| m.user_id != owner).unwrap_or(true) {
            continue;
        }
        if !visible(&p, hidden, &owner, me, young) {
            continue;
        }
        if !needle.is_empty() && !p.name.to_lowercase().contains(&needle) && !p.tags.iter().any(|t| t.to_lowercase().contains(&needle)) {
            continue;
        }
        out.push(p);
    }
    let skip = (q.page.max(0) * PAGE) as usize;
    Ok(out.into_iter().skip(skip).take(PAGE as usize).collect())
}

pub fn star(db: &Connection, me: &Account, id: &str, on: bool) -> R<i64> {
    let Some((p, hidden, owner)) = get(db, id)? else { return fail(404, "no piece has that id") };
    if !visible(&p, hidden, &owner, Some(me), me.young) {
        return fail(404, "no piece has that id");
    }
    if on {
        db.execute("INSERT INTO piece_stars (user_id, piece, created) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![me.user_id, id, now()])?;
    } else {
        db.execute("DELETE FROM piece_stars WHERE user_id = ?1 AND piece = ?2", params![me.user_id, id])?;
    }
    db.execute("UPDATE pieces SET stars = (SELECT COUNT(*) FROM piece_stars WHERE piece = ?1) WHERE id = ?1", [id])?;
    Ok(db.query_row("SELECT stars FROM pieces WHERE id = ?1", [id], |r| r.get(0))?)
}

/// A report. Enough different players hide the piece until a moderator
/// decides (`hide_after` of them).
pub fn report(db: &Connection, me: &Account, id: &str, reason: &str, note: &str, hide_after: i64) -> R<()> {
    let reason = match reason {
        "unkind" | "unsafe" | "broken" | "copied" | "other" => reason,
        _ => return fail(400, "pick a reason: unkind, unsafe, broken, copied or other"),
    };
    let Some((p, hidden, owner)) = get(db, id)? else { return fail(404, "no piece has that id") };
    if !visible(&p, hidden, &owner, Some(me), me.young) {
        return fail(404, "no piece has that id");
    }
    if owner == me.user_id {
        return fail(400, "you can't report your own piece");
    }
    let recent: i64 = db.query_row("SELECT COUNT(*) FROM piece_reports WHERE reporter = ?1 AND created > ?2", params![me.user_id, now() - 3600], |r| r.get(0))?;
    if recent >= REPORTS_PER_HOUR {
        return fail(429, "too many reports in an hour");
    }
    let note: String = note.chars().take(500).collect();
    let again: Option<i64> = db.query_row("SELECT id FROM piece_reports WHERE piece = ?1 AND reporter = ?2 AND open = 1", params![id, me.user_id], |r| r.get(0)).optional()?;
    if again.is_none() {
        db.execute("INSERT INTO piece_reports (piece, reporter, reason, note, created) VALUES (?1, ?2, ?3, ?4, ?5)", params![id, me.user_id, reason, note, now()])?;
    }
    let n: i64 = db.query_row("SELECT COUNT(DISTINCT reporter) FROM piece_reports WHERE piece = ?1 AND open = 1", [id], |r| r.get(0))?;
    if n >= hide_after.max(1) {
        db.execute("UPDATE pieces SET hidden = 1 WHERE id = ?1", [id])?;
    }
    db::log(db, &me.user_id, "piece.report", id, reason);
    Ok(())
}

/// What a moderator may decide about a piece.
pub fn decide(db: &Connection, moderator: &Account, id: &str, action: &str, why: &str) -> R<Listed> {
    if !moderator.moderator {
        return fail(403, "only moderators decide");
    }
    if get(db, id)?.is_none() {
        return fail(404, "no piece has that id");
    }
    let why: String = why.chars().take(200).collect();
    match action {
        // listed, and fine for younger players too
        "list_all" => db.execute("UPDATE pieces SET status = 'listed', all_ages = 1, hidden = 0, why = '' WHERE id = ?1", [id])?,
        // listed, for older players only
        "list" => db.execute("UPDATE pieces SET status = 'listed', all_ages = 0, hidden = 0, why = '' WHERE id = ?1", [id])?,
        "reject" => db.execute("UPDATE pieces SET status = 'rejected', hidden = 0, why = ?2 WHERE id = ?1", params![id, if why.is_empty() { "A moderator turned it down." } else { &why }])?,
        "remove" => db.execute("UPDATE pieces SET status = 'removed', why = ?2 WHERE id = ?1", params![id, if why.is_empty() { "A moderator took it down." } else { &why }])?,
        // the reports were wrong: show it again
        "dismiss" => db.execute("UPDATE pieces SET hidden = 0 WHERE id = ?1", [id])?,
        _ => return fail(400, "decide with list, list_all, reject, remove or dismiss"),
    };
    if matches!(action, "list" | "list_all" | "dismiss" | "reject" | "remove") {
        db.execute("UPDATE piece_reports SET open = 0 WHERE piece = ?1", [id])?;
    }
    db::log(db, &moderator.user_id, &format!("piece.{action}"), id, &why);
    Ok(get(db, id)?.map(|g| g.0).ok_or(()).or_else(|_| fail(500, "lost the piece"))?)
}

/// What moderators look at: waiting pieces and reported ones, oldest first.
pub fn queue(db: &Connection, moderator: &Account) -> R<Vec<Listed>> {
    if !moderator.moderator {
        return fail(403, "only moderators see the queue");
    }
    let mut stmt = db.prepare(&format!(
        "SELECT {COLS} {FROM} WHERE p.status = 'waiting' OR (p.status = 'listed' AND (p.hidden = 1 OR EXISTS (SELECT 1 FROM piece_reports r WHERE r.piece = p.id AND r.open = 1))) ORDER BY p.created"
    ))?;
    let v = stmt.query_map([], row)?.filter_map(|r| r.ok()).map(|r| r.0).collect();
    Ok(v)
}

impl App {
    /// Shares a piece's file: the same checks the game makes, the image
    /// check, then the file by its hash.
    pub async fn share_piece(&self, me: &Account, bytes: &[u8]) -> R<Listed> {
        let piece = Piece::from_bytes(bytes).map_err(|e| crate::market::Fail { status: 400, message: e })?;
        piece.check().map_err(|e| crate::market::Fail { status: 400, message: e })?;
        let verdict = {
            let b = bytes.to_vec();
            tokio::task::spawn_blocking(move || image_check(&b)).await.unwrap_or(Verdict::Unsure)
        };
        let listed = add(&self.db(), me, bytes, &piece, verdict, &self.words)?;
        self.store.put(&listed.id, bytes).await.map_err(|e| crate::market::Fail { status: 500, message: e })?;
        Ok(listed)
    }

    pub fn piece_list(&self, me: Option<&Account>, young: bool, q: &Query) -> R<Vec<Listed>> {
        list(&self.db(), me, young, q)
    }

    pub fn piece_star(&self, me: &Account, id: &str, on: bool) -> R<i64> {
        star(&self.db(), me, id, on)
    }

    pub fn piece_report(&self, me: &Account, id: &str, reason: &str, note: &str) -> R<()> {
        report(&self.db(), me, id, reason, note, self.cfg.hide_after_reports as i64)
    }

    pub fn piece_decide(&self, me: &Account, id: &str, action: &str, why: &str) -> R<Listed> {
        decide(&self.db(), me, id, action, why)
    }

    pub fn piece_queue(&self, me: &Account) -> R<Vec<Listed>> {
        queue(&self.db(), me)
    }

    /// A piece's file, if `me` may see it.
    pub async fn piece_file(&self, me: Option<&Account>, young: bool, id: &str) -> R<Vec<u8>> {
        let ok = {
            let db = self.db();
            match get(&db, id)? {
                Some((p, hidden, owner)) => visible(&p, hidden, &owner, me, young),
                None => false,
            }
        };
        if !ok {
            return fail(404, "no piece has that id");
        }
        match self.store.get(id).await {
            Ok(Some(b)) if id_of(&b) == id => Ok(b),
            _ => fail(404, "that piece's file is missing"),
        }
    }
}

/// Slots a piece may be listed under, for the game's pickers.
pub fn slot_keys() -> Vec<&'static str> {
    potluck_pieces::SLOTS.iter().map(|s: &Slot| s.key()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = Connection::open(&crate::testpg::database()).unwrap();
        c.execute_batch("CREATE TABLE accounts (user_id TEXT PRIMARY KEY, handle TEXT); CREATE TABLE log (at BIGINT, actor TEXT, action TEXT, target TEXT, note TEXT);").unwrap();
        c.execute_batch(SCHEMA).unwrap();
        c
    }

    fn acct(id: &str, moderator: bool, young: bool) -> Account {
        Account { user_id: id.into(), handle: id.into(), name: id.into(), created: 0, beta: true, moderator, trusted: false, banned: false, about: String::new(), avatar: String::new(), named_on_web: false, young }
    }

    fn hat(name: &str) -> (Vec<u8>, Piece) {
        let mut p = Piece::blank(Slot::Hat, "x", [200, 80, 80]);
        p.name = name.into();
        let b = p.to_bytes();
        (b, p)
    }

    fn words() -> crate::checks::Words {
        crate::checks::Words::parse("grumbleweed\n")
    }

    #[test]
    fn a_waiting_piece_is_seen_only_by_its_maker_and_moderators_until_listed() {
        let db = conn();
        let (maker, other, boss, kid) = (acct("maker", false, false), acct("other", false, false), acct("boss", true, false), acct("kid", false, true));
        let (bytes, p) = hat("Top hat");
        let l = add(&db, &maker, &bytes, &p, Verdict::Unsure, &words()).unwrap();
        assert_eq!(l.status, "waiting");
        let q = Query::default();
        assert_eq!(list(&db, Some(&maker), false, &q).unwrap().len(), 1);
        assert_eq!(list(&db, Some(&boss), false, &q).unwrap().len(), 1);
        assert!(list(&db, Some(&other), false, &q).unwrap().is_empty());
        assert_eq!(queue(&db, &boss).unwrap().len(), 1);
        assert!(queue(&db, &other).is_err());
        assert!(decide(&db, &other, &l.id, "list", "").is_err());
        decide(&db, &boss, &l.id, "list", "").unwrap();
        assert_eq!(list(&db, Some(&other), false, &q).unwrap().len(), 1);
        assert!(list(&db, Some(&kid), true, &q).unwrap().is_empty(), "not all ages yet");
        decide(&db, &boss, &l.id, "list_all", "").unwrap();
        assert_eq!(list(&db, Some(&kid), true, &q).unwrap().len(), 1);
        assert!(queue(&db, &boss).unwrap().is_empty());
    }

    #[test]
    fn a_passed_piece_is_listed_for_everyone_and_a_rejected_one_for_nobody() {
        let db = conn();
        let maker = acct("maker", false, false);
        let kid = acct("kid", false, true);
        let (bytes, p) = hat("Beanie");
        let l = add(&db, &maker, &bytes, &p, Verdict::Pass, &words()).unwrap();
        assert!(l.all_ages && l.status == "listed");
        assert_eq!(list(&db, Some(&kid), true, &Query::default()).unwrap().len(), 1);
        let (b2, p2) = hat("Bad");
        let l2 = add(&db, &maker, &b2, &p2, Verdict::Reject("Not allowed.".into()), &words()).unwrap();
        assert_eq!(l2.status, "rejected");
        assert_eq!(list(&db, Some(&kid), true, &Query::default()).unwrap().len(), 1);
        assert_eq!(list(&db, Some(&maker), false, &Query::default()).unwrap().len(), 2, "the maker still sees why");
    }

    #[test]
    fn names_and_tags_go_through_the_word_filter_and_sharing_is_rate_limited() {
        let db = conn();
        let maker = acct("maker", false, false);
        let (bytes, p) = hat("Grumbleweed hat");
        assert!(add(&db, &maker, &bytes, &p, Verdict::Pass, &words()).is_err());
        for i in 0..PER_HOUR {
            let (b, p) = hat(&format!("Hat {i}"));
            add(&db, &maker, &b, &p, Verdict::Pass, &words()).unwrap();
        }
        let (b, p) = hat("One too many");
        assert_eq!(add(&db, &maker, &b, &p, Verdict::Pass, &words()).unwrap_err().status, 429);
    }

    #[test]
    fn stars_count_once_each_and_enough_reports_hide_a_piece_until_a_moderator_decides() {
        let db = conn();
        let maker = acct("maker", false, false);
        let boss = acct("boss", true, false);
        let (bytes, p) = hat("Cap");
        let id = add(&db, &maker, &bytes, &p, Verdict::Pass, &words()).unwrap().id;
        let fans: Vec<_> = (0..3).map(|i| acct(&format!("fan{i}"), false, false)).collect();
        for f in &fans {
            star(&db, f, &id, true).unwrap();
        }
        assert_eq!(star(&db, &fans[0], &id, true).unwrap(), 3);
        assert_eq!(star(&db, &fans[0], &id, false).unwrap(), 2);
        assert!(report(&db, &maker, &id, "other", "", 2).is_err(), "not your own");
        assert!(report(&db, &fans[0], &id, "nonsense", "", 2).is_err());
        report(&db, &fans[0], &id, "unkind", "", 2).unwrap();
        report(&db, &fans[0], &id, "unkind", "", 2).unwrap();
        assert_eq!(list(&db, Some(&fans[1]), false, &Query::default()).unwrap().len(), 1, "one reporter isn't enough");
        report(&db, &fans[1], &id, "unsafe", "", 2).unwrap();
        assert!(list(&db, Some(&fans[2]), false, &Query::default()).unwrap().is_empty(), "hidden");
        assert_eq!(queue(&db, &boss).unwrap().len(), 1);
        decide(&db, &boss, &id, "dismiss", "").unwrap();
        assert_eq!(list(&db, Some(&fans[2]), false, &Query::default()).unwrap().len(), 1);
        assert!(queue(&db, &boss).unwrap().is_empty());
        decide(&db, &boss, &id, "remove", "Not a hat.").unwrap();
        assert!(list(&db, Some(&fans[2]), false, &Query::default()).unwrap().is_empty());
    }

    #[test]
    fn the_library_filters_by_slot_and_search_and_sorts_by_stars() {
        let db = conn();
        let maker = acct("maker", false, false);
        let fan = acct("fan", false, false);
        let (b1, p1) = hat("Plain cap");
        let mut p2 = Piece::blank(Slot::Hair, "x", [90, 60, 30]);
        p2.name = "Long hair".into();
        p2.tags = vec!["wavy".into()];
        let b2 = p2.to_bytes();
        let i1 = add(&db, &maker, &b1, &p1, Verdict::Pass, &words()).unwrap().id;
        let i2 = add(&db, &maker, &b2, &p2, Verdict::Pass, &words()).unwrap().id;
        star(&db, &fan, &i1, true).unwrap();
        let all = list(&db, None, false, &Query { sort: "popular".into(), ..Default::default() }).unwrap();
        assert_eq!(all[0].id, i1);
        let hair = list(&db, None, false, &Query { slot: Some("hair".into()), ..Default::default() }).unwrap();
        assert_eq!(hair.len(), 1);
        assert_eq!(hair[0].id, i2);
        assert_eq!(list(&db, None, false, &Query { q: "WAVY".into(), ..Default::default() }).unwrap().len(), 1);
        assert_eq!(list(&db, Some(&fan), false, &Query { mine: true, ..Default::default() }).unwrap().len(), 0);
    }
}
