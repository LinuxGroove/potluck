//! The market's own index in PostgreSQL: accounts, creations and their versions,
//! stars, plays, reports, the review queue and suggested changes. Git history
//! lives in Forgejo and files in the store; this is what's searched and shown.

use crate::sql::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS accounts (
    user_id TEXT PRIMARY KEY,
    handle TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    created BIGINT NOT NULL,
    beta BIGINT NOT NULL DEFAULT 0,
    moderator BIGINT NOT NULL DEFAULT 0,
    trusted BIGINT NOT NULL DEFAULT 0,
    banned BIGINT NOT NULL DEFAULT 0,
    -- the profile, edited on the web: a line about them and their block head
    about TEXT NOT NULL DEFAULT '',
    avatar TEXT NOT NULL DEFAULT '',
    -- once a name is set on the web, the game's name no longer changes it
    named_on_web BIGINT NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS web_sessions (
    token TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES accounts(user_id),
    expires BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS tickets (
    ticket TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    expires BIGINT NOT NULL,
    -- the market page the link opens once it has signed the browser in
    next TEXT NOT NULL DEFAULT '/me'
);
CREATE TABLE IF NOT EXISTS invites (
    code TEXT PRIMARY KEY,
    made_by TEXT NOT NULL,
    created BIGINT NOT NULL,
    used_by TEXT,
    used_at BIGINT
);
CREATE TABLE IF NOT EXISTS creations (
    id BIGSERIAL PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    owner TEXT NOT NULL REFERENCES accounts(user_id),
    slug TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    about TEXT NOT NULL DEFAULT '',
    licence TEXT NOT NULL DEFAULT '',
    -- what the maker asked for: 'everyone' or 'code'
    visibility TEXT NOT NULL,
    -- 'unlisted' (works by code), 'waiting' (for a person), 'listed', 'hidden', 'removed'
    listing TEXT NOT NULL,
    -- where a hidden creation goes back to when a moderator clears it
    hidden_from TEXT,
    parent BIGINT REFERENCES creations(id),
    parent_version BIGINT,
    base TEXT UNIQUE,
    latest BIGINT NOT NULL DEFAULT 0,
    stars BIGINT NOT NULL DEFAULT 0,
    plays BIGINT NOT NULL DEFAULT 0,
    remixes BIGINT NOT NULL DEFAULT 0,
    created BIGINT NOT NULL,
    updated BIGINT NOT NULL,
    UNIQUE (owner, slug)
);
CREATE TABLE IF NOT EXISTS versions (
    creation BIGINT NOT NULL REFERENCES creations(id),
    n BIGINT NOT NULL,
    git_commit TEXT NOT NULL,
    manifest TEXT NOT NULL,
    signature TEXT NOT NULL,
    size BIGINT NOT NULL,
    checks TEXT NOT NULL,
    -- 'ok', 'waiting' (a person looks before it's listed) or 'held' (failed a check)
    state TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    PRIMARY KEY (creation, n)
);
CREATE TABLE IF NOT EXISTS files (
    creation BIGINT NOT NULL,
    n BIGINT NOT NULL,
    path TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    size BIGINT NOT NULL,
    PRIMARY KEY (creation, n, path)
);
CREATE INDEX IF NOT EXISTS files_by_hash ON files(sha256);
CREATE TABLE IF NOT EXISTS stars (
    user_id TEXT NOT NULL,
    creation BIGINT NOT NULL,
    created BIGINT NOT NULL,
    PRIMARY KEY (user_id, creation)
);
CREATE TABLE IF NOT EXISTS plays (
    creation BIGINT NOT NULL,
    who TEXT NOT NULL,
    day BIGINT NOT NULL,
    PRIMARY KEY (creation, who, day)
);
CREATE INDEX IF NOT EXISTS plays_by_day ON plays(day);
-- the creations a shared world or game runs (its newest version)
CREATE TABLE IF NOT EXISTS includes (
    world BIGINT NOT NULL,
    creation BIGINT NOT NULL,
    PRIMARY KEY (world, creation)
);
CREATE INDEX IF NOT EXISTS includes_by_creation ON includes(creation);
-- days a creation ran on a listed server (who is the server)
CREATE TABLE IF NOT EXISTS hosted (
    creation BIGINT NOT NULL,
    who TEXT NOT NULL,
    day BIGINT NOT NULL,
    PRIMARY KEY (creation, who, day)
);
CREATE INDEX IF NOT EXISTS hosted_by_day ON hosted(day);
CREATE TABLE IF NOT EXISTS reports (
    id BIGSERIAL PRIMARY KEY,
    creation BIGINT NOT NULL,
    version BIGINT NOT NULL,
    reporter TEXT NOT NULL,
    reason TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    open BIGINT NOT NULL DEFAULT 1,
    UNIQUE (creation, reporter)
);
CREATE TABLE IF NOT EXISTS queue (
    id BIGSERIAL PRIMARY KEY,
    creation BIGINT NOT NULL,
    version BIGINT NOT NULL,
    -- 'new_maker', 'update', 'ages', 'reports' or 'checks'
    why TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    open BIGINT NOT NULL DEFAULT 1,
    decided_by TEXT,
    decision TEXT,
    decided_at BIGINT
);
CREATE TABLE IF NOT EXISTS ai_reviews (
    creation BIGINT NOT NULL,
    version BIGINT NOT NULL,
    -- JSON: verdict ('approve', 'reject', 'feedback'), rating ('all_ages'
    -- or 'thirteen_up') and notes, from the automated reviewer
    review TEXT NOT NULL,
    created BIGINT NOT NULL,
    PRIMARY KEY (creation, version)
);
CREATE TABLE IF NOT EXISTS ai_review_failures (
    creation BIGINT NOT NULL,
    version BIGINT NOT NULL,
    tries BIGINT NOT NULL,
    last BIGINT NOT NULL,
    PRIMARY KEY (creation, version)
);
CREATE TABLE IF NOT EXISTS suggestions (
    id BIGSERIAL PRIMARY KEY,
    creation BIGINT NOT NULL,
    from_creation BIGINT NOT NULL,
    from_version BIGINT NOT NULL,
    pull BIGINT NOT NULL,
    by_user TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    -- 'open', 'merged' or 'closed'
    state TEXT NOT NULL,
    merged_version BIGINT,
    created BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS banned_files (
    sha256 TEXT PRIMARY KEY,
    created BIGINT NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS log (
    id BIGSERIAL PRIMARY KEY,
    at BIGINT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS search (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    about TEXT NOT NULL DEFAULT '',
    maker TEXT NOT NULL DEFAULT '',
    text TEXT NOT NULL DEFAULT '',
    doc tsvector GENERATED ALWAYS AS (
        setweight(to_tsvector('simple', name), 'A') || setweight(to_tsvector('simple', maker), 'B')
        || setweight(to_tsvector('simple', about), 'B') || setweight(to_tsvector('simple', text), 'C')) STORED
);
CREATE INDEX IF NOT EXISTS search_doc ON search USING GIN (doc);
"#;

/// Connects to the market's PostgreSQL (`postgres` in the config) and makes
/// any tables it hasn't got.
pub fn open(conn: &str) -> crate::sql::Result<Connection> {
    let conn = Connection::open(conn)?;
    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(crate::servers::SCHEMA)?;
    conn.execute_batch(crate::devices::SCHEMA)?;
    conn.execute_batch(crate::jams::SCHEMA)?;
    conn.execute_batch(crate::friends::SCHEMA)?;
    conn.execute_batch(crate::follows::SCHEMA)?;
    conn.execute_batch(crate::limits::SCHEMA)?;
    conn.execute_batch(crate::privacy::SCHEMA)?;
    conn.execute_batch(crate::live::SCHEMA)?;
    conn.execute_batch(crate::video::SCHEMA)?;
    conn.execute_batch(crate::saves::SCHEMA)?;
    conn.execute_batch(crate::discover::SCHEMA)?;
    conn.execute_batch(crate::makers::SCHEMA)?;
    conn.execute_batch(crate::shop::SCHEMA)?;
    conn.execute_batch(crate::groups::SCHEMA)?;
    conn.execute_batch(crate::tags::SCHEMA)?;
    conn.execute_batch(crate::worlds::SCHEMA)?;
    conn.execute_batch(crate::pieces::SCHEMA)?;
    conn.execute_batch(crate::playtest::SCHEMA)?;
    // testers who linked before this let them into the closed beta
    conn.execute_batch(crate::playtest::LET_TESTERS_IN)?;
    crate::groups::seed(&conn)?;
    add_columns(&conn)?;
    do_once(&conn)?;
    // a market from before `checked_name`: what's checked now is what was seen
    conn.execute_batch("UPDATE creations c SET checked_name = name, checked_about = about, checked_cover = cover WHERE checked_name = '' AND EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.n = c.latest AND v.all_ages = 1 AND v.state = 'ok')")?;
    Ok(conn)
}

/// Columns added after markets were already running: a market made before
/// them gets them on its next start.
const ADDED: &[(&str, &str, &str)] = &[
    // where a play tester was when it happened
    ("playtest_feedback", "place", "TEXT NOT NULL DEFAULT ''"),
    // a player under 13, as their game says: they share by code only
    ("accounts", "young", "BIGINT NOT NULL DEFAULT 0"),
    // a moderator checked this version for all ages
    ("versions", "all_ages", "BIGINT NOT NULL DEFAULT 0"),
    // the server says it's for all ages
    ("servers", "all_ages", "BIGINT NOT NULL DEFAULT 0"),
    // what a linked device calls itself and its system (no addresses, ever)
    ("devices", "host", "TEXT NOT NULL DEFAULT ''"),
    ("devices", "os", "TEXT NOT NULL DEFAULT ''"),
    // the look the account wears, as "source:id" ("builtin:rambler"), so a
    // device that links to the account can wear it too
    ("accounts", "skin", "TEXT NOT NULL DEFAULT ''"),
    // the picture on its card: the hash of a small JPEG in the store
    ("creations", "cover", "TEXT NOT NULL DEFAULT ''"),
    // one of the market's own fleet nodes (listed from the fleet instead)
    ("servers", "official", "BIGINT NOT NULL DEFAULT 0"),
    // its token was made on the market's own machine: only then does the
    // market believe it's official, and let it keep players' progress
    ("servers", "ours", "BIGINT NOT NULL DEFAULT 0"),
    // its newest version's manifest says it's a mini game
    ("creations", "minigame", "BIGINT NOT NULL DEFAULT 0"),
    // what a moderator saw when they last checked it for all ages
    ("creations", "checked_name", "TEXT NOT NULL DEFAULT ''"),
    ("creations", "checked_about", "TEXT NOT NULL DEFAULT ''"),
    ("creations", "checked_cover", "TEXT NOT NULL DEFAULT ''"),
    // what its newest version says about itself: genres and themes as words
    // with spaces round them, and how many players (0: it doesn't say)
    ("creations", "genres", "TEXT NOT NULL DEFAULT ''"),
    ("creations", "themes", "TEXT NOT NULL DEFAULT ''"),
    ("creations", "players_min", "BIGINT NOT NULL DEFAULT 0"),
    ("creations", "players_max", "BIGINT NOT NULL DEFAULT 0"),
    ("creations", "minutes", "BIGINT NOT NULL DEFAULT 0"),
    // 0 only when it says it doesn't work on a controller
    ("creations", "pad", "BIGINT NOT NULL DEFAULT 1"),
    // when it was first listed for everyone, which its age counts from
    ("creations", "listed_at", "BIGINT NOT NULL DEFAULT 0"),
    // a draft for friends stops loading then (unix seconds)
    ("creations", "expires", "BIGINT NOT NULL DEFAULT 0"),
    // seconds played on servers the market measures (its own), and the few
    // more requests a day a rank may one day give
    ("accounts", "measured", "BIGINT NOT NULL DEFAULT 0"),
    ("accounts", "extra_asks", "BIGINT NOT NULL DEFAULT 0"),
    // a request made by username: its sender sees only the username back
    ("friend_requests", "by_name", "BIGINT NOT NULL DEFAULT 0"),
    // one that was never going to arrive (a block, a child, their privacy):
    // the sender's list shows it as any other
    ("friend_requests", "unseen", "BIGINT NOT NULL DEFAULT 0"),
    // someone blocked while they played under a made-up name: what the
    // player's list calls them
    ("blocks", "seen_as", "TEXT NOT NULL DEFAULT ''"),
    // the holiday a jam is for ('' for a week's jam); its entries say so too
    ("jams", "holiday", "TEXT NOT NULL DEFAULT ''"),
];

/// Something done once to a market that was running before this version, in
/// the order they're written here, and never again.
const ONCE: &[(&str, &str)] = &[
    // things already listed have been since about when they were made
    ("listed_at", "UPDATE creations SET listed_at = created WHERE listing = 'listed' AND listed_at = 0"),
    // the official servers from before the market asked for more than their word
    ("servers_ours", "UPDATE servers SET ours = 1 WHERE official = 1"),
];

fn do_once(conn: &Connection) -> crate::sql::Result<()> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS done_once (key TEXT PRIMARY KEY, at BIGINT NOT NULL)")?;
    for (key, sql) in ONCE {
        if conn.execute("INSERT INTO done_once (key, at) VALUES (?1, ?2) ON CONFLICT DO NOTHING", params![key, now()])? > 0 {
            conn.execute_batch(sql)?;
        }
    }
    Ok(())
}

fn add_columns(conn: &Connection) -> crate::sql::Result<()> {
    for (table, column, def) in ADDED {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN IF NOT EXISTS {column} {def}"))?;
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct Account {
    pub user_id: String,
    pub handle: String,
    pub name: String,
    pub created: i64,
    pub beta: bool,
    pub moderator: bool,
    pub trusted: bool,
    pub banned: bool,
    pub about: String,
    pub avatar: String,
    pub named_on_web: bool,
    pub young: bool,
}

fn account_row(r: &Row) -> crate::sql::Result<Account> {
    Ok(Account {
        user_id: r.get(0)?,
        handle: r.get(1)?,
        name: r.get(2)?,
        created: r.get(3)?,
        beta: r.get(4)?,
        moderator: r.get(5)?,
        trusted: r.get(6)?,
        banned: r.get(7)?,
        about: r.get(8)?,
        avatar: r.get(9)?,
        named_on_web: r.get(10)?,
        young: r.get(11)?,
    })
}

const ACCOUNT: &str = "SELECT user_id, handle, name, created, beta, moderator, trusted, banned, about, avatar, named_on_web, young FROM accounts";

pub fn account(db: &Connection, user_id: &str) -> crate::sql::Result<Option<Account>> {
    db.query_row(&format!("{ACCOUNT} WHERE user_id = ?1"), [user_id], account_row).optional()
}

/// The look an account wears: its source and id, or none yet.
pub fn skin(db: &Connection, user_id: &str) -> crate::sql::Result<Option<(String, String)>> {
    let s: String = db.query_row("SELECT skin FROM accounts WHERE user_id = ?1", [user_id], |r| r.get(0)).optional()?.unwrap_or_default();
    Ok(s.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())))
}

pub fn account_by_handle(db: &Connection, handle: &str) -> crate::sql::Result<Option<Account>> {
    db.query_row(&format!("{ACCOUNT} WHERE lower(handle) = lower(?1)"), [handle], account_row).optional()
}

/// Names Forgejo or the market keep for themselves.
const RESERVED: &[&str] = &[
    "actions", "admin", "api", "assets", "avatar", "avatars", "forgejo", "ghost", "gitea", "profile", "root", "c", "explore", "git", "issues", "login", "market", "moderator", "new", "notifications", "org", "potluck", "pulls", "repo", "review", "search", "signin", "signout", "static", "user", "users", "f", "me", "help", "about", "servers", "jams", "groups", "tags", "v", "w",
];

/// Whether a handle may be taken as it is: 2 to 24 of lowercase letters,
/// digits, dashes and underscores, and not one of the reserved names.
pub fn handle_ok(handle: &str) -> bool {
    (2..=24).contains(&handle.len())
        && handle.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !handle.starts_with(['-', '_'])
        && !handle.ends_with(['-', '_'])
        && !RESERVED.contains(&handle)
}

/// Moves an account to a new handle everywhere the market keeps it as text
/// (rows that point at the account by its id follow on their own).
pub fn rename_handle(db: &Connection, user_id: &str, old: &str, new: &str) -> crate::sql::Result<()> {
    db.execute("UPDATE accounts SET handle = ?2 WHERE user_id = ?1", params![user_id, new])?;
    db.execute("UPDATE scores SET handle = ?2 WHERE lower(handle) = lower(?1)", params![old, new])?;
    // the fleet's staff table is made by the fleet, so it may not be here
    let fleet: bool = db.query_row("SELECT to_regclass('fleet_staff') IS NOT NULL", [], |r| r.get(0))?;
    if fleet {
        db.execute(crate::fleet::RENAME_STAFF, params![old, new])?;
    }
    db.execute(
        "UPDATE search SET maker = a.name || ' ' || a.handle FROM creations c JOIN accounts a ON a.user_id = c.owner WHERE c.code = search.code AND c.owner = ?1",
        [user_id],
    )?;
    Ok(())
}

/// A handle for a new account from the name a player chose in game: letters,
/// digits, dashes and underscores, unique, never one of the reserved names.
pub fn free_handle(db: &Connection, name: &str) -> crate::sql::Result<String> {
    let mut base: String = name.chars().filter_map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { Some(c.to_ascii_lowercase()) } else if c == ' ' || c == '.' { Some('-') } else { None }).collect();
    base = base.trim_matches(|c| c == '-' || c == '_').chars().take(24).collect();
    if base.len() < 2 {
        base = format!("maker{base}");
    }
    let mut handle = base.clone();
    let mut n = 2;
    while RESERVED.contains(&handle.as_str()) || account_by_handle(db, &handle)?.is_some() || crate::video::is_mask(db, &handle)? {
        handle = format!("{base}{n}");
        n += 1;
    }
    Ok(handle)
}

pub fn ensure_account(db: &Connection, user_id: &str, name: &str) -> crate::sql::Result<Account> {
    if let Some(mut a) = account(db, user_id)? {
        let clean: String = name.trim().chars().take(32).collect();
        if !clean.is_empty() && clean != a.name && !a.named_on_web {
            db.execute("UPDATE accounts SET name = ?2 WHERE user_id = ?1", params![user_id, clean])?;
            a.name = clean;
        }
        return Ok(a);
    }
    let name: String = name.trim().chars().take(32).collect();
    let name = if name.is_empty() { "builder".to_string() } else { name };
    let handle = free_handle(db, &name)?;
    db.execute("INSERT INTO accounts (user_id, handle, name, created) VALUES (?1, ?2, ?3, ?4)", params![user_id, handle, name, now()])?;
    Ok(account(db, user_id)?.expect("account just made"))
}

#[derive(Clone, Debug, Serialize)]
pub struct Creation {
    pub id: i64,
    pub code: String,
    pub owner: String,
    pub handle: String,
    pub maker: String,
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub about: String,
    pub license: String,
    pub visibility: String,
    pub listing: String,
    pub parent: Option<i64>,
    pub parent_version: Option<i64>,
    pub base: Option<String>,
    pub latest: i64,
    pub stars: i64,
    pub plays: i64,
    pub remixes: i64,
    pub created: i64,
    pub updated: i64,
    /// A moderator checked a version of it for all ages (`approved`).
    pub all_ages: bool,
    /// The newest version checked for all ages, or 0. Younger players and
    /// the public pages stay on it until a newer one has been looked at.
    pub approved: i64,
    /// Its name, about line and picture as they were when that version was
    /// checked (empty when nothing has changed since).
    pub checked_name: String,
    pub checked_about: String,
    pub checked_cover: String,
    /// The hash of its cover picture in the store, or empty.
    pub cover: String,
    pub minigame: bool,
    pub genres: Vec<String>,
    pub themes: Vec<String>,
    /// The fewest and most players; 0 when it doesn't say.
    pub players: (i64, i64),
    pub minutes: i64,
    pub pad: bool,
    /// When it was first listed; 0 for never.
    pub listed_at: i64,
    /// When a draft stops loading for friends.
    pub expires: i64,
}

impl Creation {
    pub fn path(&self) -> String {
        format!("{}/{}", self.handle, self.slug)
    }
    /// This creation as a moderator checked it for all ages: that version,
    /// under the name, about line and picture it had then.
    pub fn checked(mut self) -> Self {
        if self.approved > 0 && self.approved < self.latest && !self.checked_name.is_empty() {
            self.latest = self.approved;
            self.name = self.checked_name.clone();
            self.about = self.checked_about.clone();
            self.cover = self.checked_cover.clone();
        }
        self
    }
    /// Something only its maker's friends can load, for a while.
    pub fn draft(&self) -> bool {
        self.visibility == "draft"
    }
    pub fn visible_to_all(&self) -> bool {
        !self.draft() && matches!(self.listing.as_str(), "listed" | "unlisted" | "waiting")
    }
}

pub const CREATION: &str = "SELECT c.id, c.code, c.owner, a.handle, a.name, c.slug, c.name, c.kind, c.about, c.licence, c.visibility, c.listing, c.parent, c.parent_version, c.base, c.latest, c.stars, c.plays, c.remixes, c.created, c.updated, COALESCE((SELECT MAX(v.n) FROM versions v WHERE v.creation = c.id AND v.all_ages = 1 AND v.state = 'ok'), 0), c.cover, c.checked_name, c.checked_about, c.checked_cover, c.minigame, c.genres, c.themes, c.players_min, c.players_max, c.minutes, c.pad, c.listed_at, c.expires FROM creations c JOIN accounts a ON a.user_id = c.owner";

pub fn creation_row(r: &Row) -> crate::sql::Result<Creation> {
    Ok(Creation {
        id: r.get(0)?,
        code: r.get(1)?,
        owner: r.get(2)?,
        handle: r.get(3)?,
        maker: r.get(4)?,
        slug: r.get(5)?,
        name: r.get(6)?,
        kind: r.get(7)?,
        about: r.get(8)?,
        license: r.get(9)?,
        visibility: r.get(10)?,
        listing: r.get(11)?,
        parent: r.get(12)?,
        parent_version: r.get(13)?,
        base: r.get(14)?,
        latest: r.get(15)?,
        stars: r.get(16)?,
        plays: r.get(17)?,
        remixes: r.get(18)?,
        created: r.get(19)?,
        updated: r.get(20)?,
        all_ages: r.get::<_, i64>(21)? > 0,
        approved: r.get(21)?,
        cover: r.get(22)?,
        checked_name: r.get(23)?,
        checked_about: r.get(24)?,
        checked_cover: r.get(25)?,
        minigame: r.get(26)?,
        genres: words_of(&r.get::<_, String>(27)?),
        themes: words_of(&r.get::<_, String>(28)?),
        players: (r.get(29)?, r.get(30)?),
        minutes: r.get(31)?,
        pad: r.get(32)?,
        listed_at: r.get(33)?,
        expires: r.get(34)?,
    })
}

fn words_of(s: &str) -> Vec<String> {
    s.split_whitespace().map(|w| w.to_string()).collect()
}

/// Words as kept in a column, each with a space on both sides, so one can
/// be looked for with LIKE.
pub fn kept_words(w: &[String]) -> String {
    if w.is_empty() { String::new() } else { format!(" {} ", w.join(" ")) }
}

pub fn creation(db: &Connection, id: i64) -> crate::sql::Result<Option<Creation>> {
    db.query_row(&format!("{CREATION} WHERE c.id = ?1"), [id], creation_row).optional()
}

/// A creation by its code. A draft isn't one yet to anything but sharing,
/// loading and reporting (`any_by_code`).
pub fn creation_by_code(db: &Connection, code: &str) -> crate::sql::Result<Option<Creation>> {
    Ok(any_by_code(db, code)?.filter(|c| !c.draft()))
}

pub fn any_by_code(db: &Connection, code: &str) -> crate::sql::Result<Option<Creation>> {
    db.query_row(&format!("{CREATION} WHERE c.code = ?1"), [code], creation_row).optional()
}

pub fn creation_by_base(db: &Connection, base: &str) -> crate::sql::Result<Option<Creation>> {
    db.query_row(&format!("{CREATION} WHERE c.base = ?1"), [base], creation_row).optional()
}

pub fn creations_where(db: &Connection, clause: &str, args: &[&dyn crate::sql::ToValue]) -> crate::sql::Result<Vec<Creation>> {
    let mut st = db.prepare(&format!("{CREATION} {clause}"))?;
    let rows = st.query_map(args, creation_row)?;
    rows.collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct Version {
    pub creation: i64,
    pub n: i64,
    pub git_commit: String,
    pub manifest: String,
    pub signature: String,
    pub size: i64,
    pub checks: String,
    pub state: String,
    pub note: String,
    pub created: i64,
    /// A moderator checked this version for all ages.
    pub all_ages: bool,
}

fn version_row(r: &Row) -> crate::sql::Result<Version> {
    Ok(Version {
        creation: r.get(0)?,
        n: r.get(1)?,
        git_commit: r.get(2)?,
        manifest: r.get(3)?,
        signature: r.get(4)?,
        size: r.get(5)?,
        checks: r.get(6)?,
        state: r.get(7)?,
        note: r.get(8)?,
        created: r.get(9)?,
        all_ages: r.get::<_, i64>(10)? > 0,
    })
}

const VERSION: &str = "SELECT creation, n, git_commit, manifest, signature, size, checks, state, note, created, all_ages FROM versions";

pub fn version(db: &Connection, creation: i64, n: i64) -> crate::sql::Result<Option<Version>> {
    db.query_row(&format!("{VERSION} WHERE creation = ?1 AND n = ?2"), params![creation, n], version_row).optional()
}

pub fn versions(db: &Connection, creation: i64) -> crate::sql::Result<Vec<Version>> {
    let mut st = db.prepare(&format!("{VERSION} WHERE creation = ?1 ORDER BY n DESC"))?;
    let rows = st.query_map([creation], version_row)?;
    rows.collect()
}

/// The newest version a moderator checked for all ages: what younger players load.
pub fn approved(db: &Connection, creation: i64) -> crate::sql::Result<Option<Version>> {
    db.query_row(&format!("{VERSION} WHERE creation = ?1 AND all_ages = 1 AND state = 'ok' ORDER BY n DESC LIMIT 1"), [creation], version_row).optional()
}

/// Remembers what a moderator saw as they checked a creation for all ages.
pub fn keep_checked(db: &Connection, creation: i64, n: i64) -> crate::sql::Result<()> {
    db.execute("UPDATE creations SET checked_name = name, checked_about = about, checked_cover = cover WHERE id = ?1 AND latest = ?2", params![creation, n])?;
    Ok(())
}

/// The newest version others may load: anything that passed its checks.
pub fn loadable(db: &Connection, creation: i64) -> crate::sql::Result<Option<Version>> {
    db.query_row(&format!("{VERSION} WHERE creation = ?1 AND state != 'held' ORDER BY n DESC LIMIT 1"), [creation], version_row).optional()
}

pub fn files(db: &Connection, creation: i64, n: i64) -> crate::sql::Result<Vec<(String, String, i64)>> {
    let mut st = db.prepare("SELECT path, sha256, size FROM files WHERE creation = ?1 AND n = ?2 ORDER BY path")?;
    let rows = st.query_map(params![creation, n], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    rows.collect()
}

pub fn log(db: &Connection, actor: &str, action: &str, target: &str, note: &str) {
    let _ = db.execute("INSERT INTO log (at, actor, action, target, note) VALUES (?1, ?2, ?3, ?4, ?5)", params![now(), actor, action, target, note]);
}

/// Puts a creation in front of moderators, once per open reason.
pub fn enqueue(db: &Connection, creation: i64, version: i64, why: &str, detail: &str) -> crate::sql::Result<()> {
    let open: Option<i64> = db
        .query_row("SELECT id FROM queue WHERE creation = ?1 AND why = ?2 AND open = 1", params![creation, why], |r| r.get(0))
        .optional()?;
    match open {
        Some(id) => {
            db.execute("UPDATE queue SET version = ?2, detail = ?3 WHERE id = ?1", params![id, version, detail])?;
        }
        None => {
            db.execute("INSERT INTO queue (creation, version, why, detail, created) VALUES (?1, ?2, ?3, ?4, ?5)", params![creation, version, why, detail, now()])?;
        }
    }
    Ok(())
}

pub fn is_banned_file(db: &Connection, sha256: &str) -> bool {
    db.query_row("SELECT 1 FROM banned_files WHERE sha256 = ?1", [sha256], |_| Ok(())).optional().ok().flatten().is_some()
}

/// Keeps the search index's row for a creation in step.
pub fn index_search(db: &Connection, c: &Creation, text: &str) -> crate::sql::Result<()> {
    db.execute("DELETE FROM search WHERE code = ?1", [&c.code])?;
    if c.listing == "listed" {
        db.execute("INSERT INTO search (code, name, about, maker, text) VALUES (?1, ?2, ?3, ?4, ?5)", params![c.code, c.name, c.about, format!("{} {}", c.maker, c.handle), text])?;
    }
    Ok(())
}

/// Turns what someone typed into a tsquery: every word, each as a prefix.
pub fn search_query(q: &str) -> String {
    q.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(8)
        .map(|w| format!("{}:*", w.to_lowercase()))
        .collect::<Vec<_>>()
        .join(" & ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_maker_takes_a_new_handle() {
        use super::*;
        assert!(handle_ok("iishadowrealm") && handle_ok("a-b_2"));
        assert!(!handle_ok("x") && !handle_ok("Caps") && !handle_ok("admin") && !handle_ok("-x") && !handle_ok("sp ace"));
        let db = open(&crate::testpg::database()).unwrap();
        let a = ensure_account(&db, "dev-rename-1", "Glad Wild Penguin").unwrap();
        ensure_account(&db, "dev-rename-2", "Someone").unwrap();
        db.execute("INSERT INTO servers (owner, token_hash, name, created) VALUES ('dev-rename-2', 'h-rename', 's', 0)", []).unwrap();
        let sid: i64 = db.query_row("SELECT id FROM servers WHERE token_hash = 'h-rename'", [], |r| r.get(0)).unwrap();
        db.execute("INSERT INTO scores (server, creation, board, who, handle, value, at) VALUES (?1, 'x', 'Wins', 'p', ?2, 1, 0)", params![sid, a.handle]).unwrap();
        rename_handle(&db, &a.user_id, &a.handle, "iishadowrealm").unwrap();
        assert_eq!(account_by_handle(&db, "iishadowrealm").unwrap().map(|b| b.user_id), Some(a.user_id.clone()));
        assert!(account_by_handle(&db, &a.handle).unwrap().is_none());
        let on_board: String = db.query_row("SELECT handle FROM scores WHERE server = ?1", [sid], |r| r.get(0)).unwrap();
        assert_eq!(on_board, "iishadowrealm");
        // a game sending its name later changes the name, never the handle
        assert_eq!(ensure_account(&db, "dev-rename-1", "iiShadowRealm").unwrap().handle, "iishadowrealm");
    }

    /// Every query written out whole in the market's code, prepared against
    /// a fresh index: PostgreSQL parses and plans each one, so a word it
    /// doesn't know, a column that isn't there or a type that doesn't fit
    /// fails here rather than on a page. Queries put together with
    /// `format!` are checked with their `{...}` parts filled in plainly.
    #[test]
    fn every_query_prepares() {
        const SOURCES: &[(&str, &str)] = &[
            ("api.rs", include_str!("api.rs")),
            ("console/picker.rs", include_str!("console/picker.rs")),
            ("boards.rs", include_str!("boards.rs")),
            ("db.rs", include_str!("db.rs")),
            ("devices.rs", include_str!("devices.rs")),
            ("discover.rs", include_str!("discover.rs")),
            ("friends.rs", include_str!("friends.rs")),
            ("limits.rs", include_str!("limits.rs")),
            ("privacy.rs", include_str!("privacy.rs")),
            ("groups.rs", include_str!("groups.rs")),
            ("jams.rs", include_str!("jams.rs")),
            ("public.rs", include_str!("public.rs")),
            ("review.rs", include_str!("review.rs")),
            ("market.rs", include_str!("market.rs")),
            ("pieces.rs", include_str!("pieces.rs")),
            ("servers.rs", include_str!("servers.rs")),
            ("tags.rs", include_str!("tags.rs")),
            ("web.rs", include_str!("web.rs")),
            ("worlds.rs", include_str!("worlds.rs")),
            ("main.rs", include_str!("main.rs")),
        ];
        let db = super::open(&crate::testpg::database()).unwrap();
        let mut bad = vec![];
        let mut n = 0;
        for (file, src) in SOURCES {
            for q in literals(src) {
                let head = q.trim_start().split_whitespace().next().unwrap_or("").to_uppercase();
                if !matches!(head.as_str(), "SELECT" | "INSERT" | "UPDATE" | "DELETE" | "WITH") {
                    continue;
                }
                if q.split_whitespace().count() < 3 {
                    continue;
                }
                let sql = fill(&q);
                if sql.is_none() {
                    continue;
                }
                n += 1;
                if let Err(e) = db.check(&sql.unwrap()) {
                    bad.push(format!("{file}: {e}\n    {q}"));
                }
            }
        }
        assert!(n > 150, "found only {n} queries");
        assert!(bad.is_empty(), "{} of {n} queries don't prepare:\n{}", bad.len(), bad.join("\n"));
    }

    /// `{name}` parts of a format string, filled with something plain.
    fn fill(q: &str) -> Option<String> {
        if !q.contains('{') {
            return Some(q.to_string());
        }
        if q.contains("{table}") {
            return None;
        }
        let mut out = q.replace("sc.value {order}", "sc.value DESC");
        for (from, to) in [
            ("{ACCOUNT}", super::ACCOUNT),
            ("{CREATION}", super::CREATION),
            ("{ages}", ""),
            ("{order}", "c.created DESC"),
            ("{clause}", "WHERE 1 = 1"),
            ("{col}", "moderator = 1"),
            ("{column}", "moderator"),
            ("{table}", "accounts"),
            ("{where_}", ""),
            ("{limit}", "10"),
        ] {
            out = out.replace(from, to);
        }
        (!out.contains('{')).then_some(out)
    }

    /// The string literals in Rust source, plain and raw, with `\"` and
    /// line-continuation escapes undone.
    fn literals(src: &str) -> Vec<String> {
        let b = src.as_bytes();
        let mut out = vec![];
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if b[i] == b'\'' && b.get(i + 2) == Some(&b'\'') {
                i += 3;
                continue;
            }
            if b[i] == b'r' && b.get(i + 1) == Some(&b'#') && b.get(i + 2) == Some(&b'"') {
                let start = i + 3;
                let end = src[start..].find("\"#").map(|e| start + e).unwrap_or(b.len());
                out.push(src[start..end].to_string());
                i = end + 2;
                continue;
            }
            if b[i] == b'"' {
                let mut s = String::new();
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    if b[j] == b'\\' && j + 1 < b.len() {
                        match b[j + 1] {
                            b'n' => s.push('\n'),
                            b'\n' => {
                                j += 2;
                                while j < b.len() && (b[j] == b' ' || b[j] == b'\n') {
                                    j += 1;
                                }
                                continue;
                            }
                            c => s.push(c as char),
                        }
                        j += 2;
                        continue;
                    }
                    let ch = src[j..].chars().next().unwrap();
                    s.push(ch);
                    j += ch.len_utf8();
                }
                out.push(s);
                i = j + 1;
                continue;
            }
            i += 1;
        }
        out
    }
}
