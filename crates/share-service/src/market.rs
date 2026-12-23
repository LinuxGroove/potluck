//! What the market does, for the game's API and the web pages alike:
//! sharing a version, remixing, loading by code, suggesting and merging
//! changes, stars, reports and moderators' decisions.

use std::collections::BTreeMap;
use std::sync::Mutex;

use ed25519_dalek::SigningKey;
use crate::sql::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::avatar::Avatar;
use crate::checks::{self, Check, Toml, Words};
use crate::codes;
use crate::config::Config;
use crate::db::{self, now, Account, Creation};
use crate::forgejo::Forgejo;
use crate::identity::Identity;
use crate::store::Store;

pub struct App {
    pub cfg: Config,
    db: Mutex<Connection>,
    pub git: Forgejo,
    pub store: Store,
    pub ids: Identity,
    pub key: SigningKey,
    pub words: Words,
    /// One change to git at a time: shares, remixes and merges are rare next
    /// to reads, and this keeps versions numbered in order.
    pub writing: tokio::sync::Mutex<()>,
    /// The fleet's registry, when `postgres` is set (`fleet::Fleet::open`).
    pub fleet: std::sync::OnceLock<std::sync::Arc<crate::fleet::Fleet>>,
    /// Play testing: one feedback kept, one filing and one status check at a
    /// time.
    pub playtest_submit: tokio::sync::Mutex<()>,
    pub playtest_filing: tokio::sync::Mutex<()>,
    pub playtest_sync: tokio::sync::Mutex<()>,
    /// The shared HTTP client, also the automated reviewer's.
    pub http: reqwest::Client,
    /// Discover's pages, kept a minute (`discover::Page`).
    pub discovered: crate::discover::Kept,
    /// Who's on, where, and their parties (`live.rs`).
    pub live: crate::live::Live,
    /// Who's waiting for a seat in a player's game (`arcade.rs`).
    pub arcade: crate::arcade::Line,
}

#[derive(Debug)]
pub struct Fail {
    pub status: u16,
    pub message: String,
}

pub type R<T> = Result<T, Fail>;

pub fn fail<T>(status: u16, message: impl Into<String>) -> R<T> {
    Err(Fail { status, message: message.into() })
}

impl From<crate::sql::Error> for Fail {
    fn from(e: crate::sql::Error) -> Fail {
        eprintln!("database: {e}");
        Fail { status: 500, message: "the market's index had a problem".into() }
    }
}

impl From<crate::forgejo::Error> for Fail {
    fn from(e: crate::forgejo::Error) -> Fail {
        eprintln!("{e}");
        Fail { status: if e.status == 405 { 409 } else { 502 }, message: if e.status == 405 { e.message } else { "the market couldn't save to git just now; try again".into() } }
    }
}

/// Where a remix came from: a creation on the market by code, or one of the
/// base game's by its folder name, at a version.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Parent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default)]
    pub version: i64,
}

/// A version's signed list of files, which games download by hash.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    pub format: u32,
    pub code: String,
    pub path: String,
    pub version: i64,
    pub commit: String,
    pub name: String,
    pub by: String,
    pub kind: String,
    /// Versions signed before 2026-11-29 spelled it `licence`.
    #[serde(alias = "licence")]
    pub license: String,
    pub needs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Parent>,
    pub files: BTreeMap<String, FileRef>,
    pub created: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileRef {
    pub sha256: String,
    pub size: usize,
}

#[derive(Serialize, Clone, Debug)]
pub struct Shared {
    pub code: String,
    pub version: i64,
    pub url: String,
    /// unlisted, waiting, listed, hidden or removed
    pub listing: String,
    /// ok, waiting or held
    pub state: String,
    pub checks: Vec<Check>,
    pub message: String,
}

pub fn slug(s: &str) -> String {
    let mut out: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let out: String = out.trim_matches('-').chars().take(40).collect();
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "creation".into() } else { out }
}

/// The base game's creations, the roots of every family tree that starts
/// from something Potluck made. Keep in step with `BASE` in the game's
/// creations.rs.
macro_rules! base {
    ($($id:literal $(+ $file:literal)*),* $(,)?) => {
        &[$(($id, &[
            ("potluck.toml", include_str!(concat!("../../../creations/", $id, "/potluck.toml"))),
            ("main.luau", include_str!(concat!("../../../creations/", $id, "/main.luau"))),
            $(($file, include_str!(concat!("../../../creations/", $id, "/", $file))),)*
            ("AGENTS.md", include_str!("../../../creations/AGENTS.md")),
            ("types/potluck.d.luau", include_str!("../../../creations/types/potluck.d.luau")),
        ])),*]
    };
}

pub const BASE: &[(&str, &[(&str, &str)])] = base!["mossback", "woolly" + "test.luau", "pebble-crab", "glowbug", "gnome", "duck", "frog", "mole", "pup", "rodeo-ram" + "client.luau", "jelly", "tag-bot", "villagers" + "trades.luau" + "looks.luau" + "villages.luau" + "test.luau", "gloomlings", "workbench", "farming" + "test.luau", "hunger" + "test.luau", "tools" + "test.luau", "balloon" + "client.luau" + "test.luau", "old-greens" + "test.luau", "hedgehog" + "hedgehog.bbmodel" + "test.luau", "storage" + "test.luau", "brickworks" + "test.luau", "mining" + "test.luau", "fire" + "test.luau", "furnace" + "test.luau", "circuits" + "test.luau", "power" + "test.luau", "water" + "test.luau", "armor" + "test.luau", "ranged" + "test.luau", "hens" + "test.luau", "goats" + "test.luau", "bees" + "test.luau", "lost-packs" + "test.luau", "crawlers" + "test.luau", "boars" + "test.luau", "imps" + "test.luau", "sentinels" + "test.luau", "charms" + "test.luau", "rails" + "test.luau", "weather" + "climate.luau" + "test.luau", "diggings" + "test.luau", "curator" + "test.luau", "gloom-hollow" + "test.luau", "crystal-grottos" + "test.luau", "lost-workshop" + "test.luau", "moonsilver-vault" + "test.luau", "mole-runs" + "test.luau", "deep-kitchen" + "test.luau", "music-boxes" + "test.luau", "glimmerfly" + "test.luau", "sparring" + "test.luau", "brewing" + "test.luau", "fish" + "test.luau", "sea-turtles" + "test.luau", "boats" + "test.luau", "sea-wrecks" + "test.luau", "moon-jellies" + "test.luau", "eels" + "test.luau", "bogles" + "test.luau", "puffcaps" + "test.luau", "rockjaws" + "test.luau", "ponies" + "test.luau", "alpacas" + "test.luau", "frostwisps" + "test.luau", "sandsnappers" + "test.luau", "duskwasps" + "test.luau", "fenlures" + "test.luau", "danglers" + "test.luau", "pilferlings" + "test.luau", "gloam" + "warden.bbmodel" + "sovereign.bbmodel" + "bellwright.bbmodel" + "test.luau", "long-dusk" + "test.luau", "hush" + "test.luau", "far-ruins" + "test.luau", "goals" + "goals.luau" + "test.luau", "rainbows" + "test.luau", "hearths" + "test.luau", "timber" + "test.luau", "songbirds" + "test.luau", "hybrids" + "test.luau", "griffin" + "test.luau", "phoenix" + "test.luau", "bedwars" + "round.luau" + "test.luau", "skywars" + "round.luau" + "test.luau", "buildbattle" + "round.luau" + "test.luau", "wrangle" + "round.luau" + "test.luau", "trapsmith" + "round.luau" + "test.luau", "zone-rush" + "round.luau" + "client.luau" + "test.luau", "potluck-hud" + "client.luau"];

pub const POTLUCK: &str = "potluck";

/// How long a draft loads for its maker's friends, and how many a maker has out.
const DRAFT_FOR: i64 = 7 * 86400;
const DRAFTS: i64 = 10;

/// Whether someone may see a creation that's a draft: its maker, their
/// friends while it lasts, and moderators.
pub(crate) fn may_try(db: &Connection, c: &Creation, who: Option<&Account>) -> R<()> {
    if !c.draft() || who.is_some_and(|w| w.user_id == c.owner || w.moderator) {
        return Ok(());
    }
    if !match who {
        Some(w) => crate::friends::are_friends(db, &w.user_id, &c.owner)?,
        None => false,
    } {
        return fail(403, "that's a draft, which only its maker's friends can try");
    }
    if c.expires <= now() {
        return fail(410, "that draft has run out: ask its maker to share it again");
    }
    Ok(())
}

impl App {
    pub fn new(cfg: Config, conn: Connection, git: Forgejo, store: Store, ids: Identity, key: SigningKey, words: Words, http: reqwest::Client) -> App {
        App { cfg, db: Mutex::new(conn), git, store, ids, key, words, writing: tokio::sync::Mutex::new(()), fleet: std::sync::OnceLock::new(), playtest_submit: Default::default(), playtest_filing: Default::default(), playtest_sync: Default::default(), http, discovered: Default::default(), live: Default::default(), arcade: Default::default() }
    }

    /// The index, for a moment: never held across an await.
    /// Everything the market needs from its config: the index, git hosting,
    /// the store, sign-in and the signing key in its data folder.
    pub fn open(cfg: Config, words: Words) -> Result<App, String> {
        let http = reqwest::Client::builder().user_agent(concat!("potluck-share/", env!("CARGO_PKG_VERSION"))).timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
        let review_http = if cfg.review.url.is_empty() {
            http.clone()
        } else {
            reqwest::Client::builder().user_agent(concat!("potluck-share/", env!("CARGO_PKG_VERSION"))).timeout(std::time::Duration::from_secs(300)).build().map_err(|e| e.to_string())?
        };
        std::fs::create_dir_all(&cfg.data).map_err(|e| format!("couldn't make {}: {e}", cfg.data.display()))?;
        if cfg.postgres.is_empty() {
            return Err("the market keeps its index in PostgreSQL: set postgres = ... in the config (or POSTGRES_URL)".into());
        }
        let conn = db::open(&cfg.postgres).map_err(|e| format!("the index (PostgreSQL): {e}"))?;
        let store = Store::new(&cfg, http.clone())?;
        let key = codes::signing_key(&cfg.data).map_err(|e| format!("the signing key: {e}"))?;
        let git = Forgejo::new(&cfg.forgejo, http.clone());
        let ids = Identity::new(&cfg.nakama, cfg.dev_accounts, http);
        Ok(App::new(cfg, conn, git, store, ids, key, words, review_http))
    }

    pub fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn url(&self, c: &Creation) -> String {
        format!("{}/c/{}", self.cfg.public_url, c.code)
    }

    fn new_code(&self) -> R<String> {
        let db = self.db();
        for _ in 0..20 {
            let code = codes::new_code();
            let taken: Option<i64> = db.query_row("SELECT id FROM creations WHERE code = ?1", [&code], |r| r.get(0)).optional()?;
            if taken.is_none() {
                return Ok(code);
            }
        }
        fail(503, "couldn't find a free code; try again")
    }

    /// The account behind a game's session, made the first time it's seen:
    /// the device's own, or the one it was linked to. `young` is what the
    /// game says about its player (under 13), when it says.
    pub async fn game_account(&self, token: &str, name: &str, young: Option<bool>) -> R<Account> {
        let (_, id) = self.game_device(token).await?;
        let name = if name.trim().is_empty() && self.cfg.dev_accounts { token.split(':').nth(2).unwrap_or("").to_string() } else { name.to_string() };
        let db = self.db();
        let mut a = db::ensure_account(&db, &id, &name)?;
        if let Some(y) = young.filter(|y| *y != a.young) {
            // a younger player's profile has no line about them
            db.execute("UPDATE accounts SET young = ?2, about = CASE WHEN ?2::BIGINT <> 0 THEN '' ELSE about END WHERE user_id = ?1", params![id, y])?;
            a.young = y;
            if y {
                a.about.clear();
            }
        }
        if a.banned {
            return fail(403, "this account can't share on the market");
        }
        Ok(a)
    }

    /// From the command line: gives a maker a new handle. Their handle is made
    /// once from the first name their game sent (often a made-up one), and
    /// changing their name in the game changes only the name. Their git user
    /// and repositories move first, so a failure there changes nothing here.
    pub async fn rename_handle(&self, old: &str, new: &str) -> R<db::Account> {
        let old = old.trim_start_matches('@');
        let new = new.trim_start_matches('@').to_ascii_lowercase();
        if !db::handle_ok(&new) {
            return fail(400, "a handle is 2 to 24 lowercase letters, digits, dashes and underscores, and not a reserved name");
        }
        let _writing = self.writing.lock().await;
        let Some(me) = db::account_by_handle(&self.db(), old)? else { return fail(404, "there's no such maker") };
        if me.handle == new {
            return Ok(me);
        }
        if db::account_by_handle(&self.db(), &new)?.is_some_and(|a| a.user_id != me.user_id) {
            return fail(409, format!("@{new} is taken"));
        }
        if !me.handle.eq_ignore_ascii_case(&new) {
            if let Ok(u) = self.git.user(&new).await {
                return fail(409, format!("the name {new} is taken in git hosting ({})", u["email"].as_str().unwrap_or("")));
            }
        }
        self.git.rename_user(&me.handle, &new).await?;
        let db = self.db();
        db::rename_handle(&db, &me.user_id, &me.handle, &new)?;
        db::log(&db, "operator", "rename_handle", &new, &format!("was @{}", me.handle));
        Ok(db::account(&db, &me.user_id)?.expect("the account just renamed"))
    }

    fn resolve_from(&self, from: &Parent) -> R<Option<(Creation, i64)>> {
        let db = self.db();
        let c = match (&from.code, &from.base) {
            (Some(code), _) => db::creation_by_code(&db, &codes::clean(code))?,
            (None, Some(base)) => db::creation_by_base(&db, base)?,
            _ => return Ok(None),
        };
        let Some(c) = c else { return Ok(None) };
        // a withdrawn creation still loads by code, so a remix of it keeps its lineage
        if !c.visible_to_all() && c.listing != "withdrawn" {
            return Ok(None);
        }
        let v = if from.version > 0 && db::version(&db, c.id, from.version)?.is_some() { from.version } else { c.latest };
        Ok(Some((c, v)))
    }

    /// The maker's user in git hosting, made if there isn't one yet.
    async fn git_user(&self, me: &Account) -> Result<(), crate::forgejo::Error> {
        // someone with creations has their repositories there already
        let ours = self.db().query_row("SELECT 1 FROM creations WHERE owner = ?1 LIMIT 1", [&me.user_id], |_| Ok(())).is_ok();
        self.git.ensure_user(&me.handle, &me.name, ours).await
    }

    /// Makes a creation's repository and its row: empty, or with the history
    /// of the version it's a remix of.
    async fn new_creation(&self, me: &Account, toml: &Toml, visibility: &str, parent: Option<(Creation, i64)>, base: Option<&str>) -> R<Creation> {
        let base_slug = slug(&toml.name);
        self.git_user(me).await?;
        let mut n = 1;
        let slug = loop {
            let s = if n == 1 { base_slug.clone() } else { format!("{base_slug}-{n}") };
            n += 1;
            let taken = self.db().query_row("SELECT 1 FROM creations WHERE owner = ?1 AND slug = ?2", params![me.user_id, s], |_| Ok(())).optional()?.is_some();
            if taken {
                continue;
            }
            match self.git.create_repo(&me.handle, &s, &toml.about).await {
                Ok(()) => break s,
                // left in git hosting by something the index has forgotten
                Err(e) if e.status == 409 && n < 50 => continue,
                Err(e) => return Err(e.into()),
            }
        };
        let repo = format!("{}/{slug}", me.handle);
        if let Some((p, v)) = &parent {
            let scratch = self.cfg.data.join("tmp");
            let _ = std::fs::create_dir_all(&scratch);
            self.git.copy_commit(&p.path(), &format!("refs/tags/v{v}"), &repo, "main", &scratch).await?;
        }
        let code = self.new_code()?;
        let db = self.db();
        let t = now();
        db.execute(
            "INSERT INTO creations (code, owner, slug, name, kind, about, licence, visibility, listing, parent, parent_version, base, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'unlisted', ?9, ?10, ?11, ?12, ?12)",
            params![code, me.user_id, slug, toml.name, toml.kind, toml.about, toml.license, visibility, parent.as_ref().map(|p| p.0.id), parent.as_ref().map(|p| p.1), base, t],
        )?;
        if let Some((p, _)) = parent.as_ref().filter(|_| visibility != "draft") {
            db.execute("UPDATE creations SET remixes = remixes + 1 WHERE id = ?1", [p.id])?;
            db::log(&db, &me.user_id, "remix", &p.code, &code);
        }
        Ok(db::any_by_code(&db, &code)?.expect("just made"))
    }

    /// Saves files as the next version of a creation: checks, a commit (or
    /// the one a merge just made), a tag, the files in the store, a signed
    /// manifest, and what happens to its listing.
    async fn publish(&self, me: &Account, c: &Creation, files: BTreeMap<String, String>, note: &str, merged: Option<String>) -> R<Shared> {
        self.publish_with(me, c, files, note, merged, false).await
    }

    /// `publish`, and with `force` the files may be the very ones the last
    /// version has: a new version is saved on the same commit.
    async fn publish_with(&self, me: &Account, c: &Creation, files: BTreeMap<String, String>, note: &str, merged: Option<String>, force: bool) -> R<Shared> {
        let banned = |h: &str| db::is_banned_file(&self.db(), h);
        let (toml, mut results) = checks::run(&files, &self.words, &banned);
        let toml = toml.unwrap_or_default();
        // what it uses has to be here for others to fetch
        if !toml.uses.is_empty() && checks::use_problems(&toml.uses).is_empty() {
            let (used, problems) = self.used(c.id, &toml)?;
            results.push(match problems.is_empty() {
                true => checks::Check::new("Uses", "pass", format!("uses {}", used.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(", "))),
                false => checks::Check::new("Uses", "fail", problems.join("; ")),
            });
        }
        let n = c.latest + 1;
        let repo = c.path();
        let message = if note.trim().is_empty() { format!("Version {n}") } else { note.trim().chars().take(200).collect() };
        let commit = match merged {
            Some(sha) => sha,
            None => match self.git.commit(&repo, &me.handle, &me.name, &message, &files).await? {
                Some(sha) => sha,
                // A remix shared with nothing changed yet: its history is its parent's.
                None if c.latest == 0 || force => self.git.head(&repo).await?,
                None => return fail(409, format!("nothing has changed since version {}", c.latest)),
            },
        };
        self.git.tag(&repo, &me.handle, &format!("v{n}"), &commit, &message).await?;
        let mut refs = BTreeMap::new();
        for (path, text) in &files {
            let sha = codes::sha256_hex(text.as_bytes());
            self.store.put(&sha, text.as_bytes()).await.map_err(|e| Fail { status: 502, message: format!("couldn't store the files ({e})") })?;
            refs.insert(path.clone(), FileRef { sha256: sha, size: text.len() });
        }
        let parent_code = c.parent.and_then(|p| db::creation(&self.db(), p).ok().flatten()).map(|p| p.code);
        let manifest = Manifest {
            format: 2,
            code: c.code.clone(),
            path: repo.clone(),
            version: n,
            commit: commit.clone(),
            name: toml.name.clone(),
            by: me.name.clone(),
            kind: toml.kind.clone(),
            license: toml.license.clone(),
            needs: toml.needs.clone(),
            from: parent_code.map(|code| Parent { code: Some(code), base: None, version: c.parent_version.unwrap_or(0) }),
            files: refs,
            created: now(),
        };
        let text = serde_json::to_string(&manifest).expect("a manifest");
        let sig = codes::sign(&self.key, &text);
        let size: usize = files.values().map(|v| v.len()).sum();

        let held = checks::failed(&results);
        let wants_everyone = c.visibility == "everyone";
        let state = if held {
            "held"
        } else if wants_everyone && !me.trusted && c.listing != "hidden" && c.listing != "removed" {
            "waiting"
        } else {
            "ok"
        };
        let mut listing = c.listing.clone();
        let msg;
        if listing == "hidden" || listing == "removed" {
            msg = "saved, but it's hidden while a moderator looks at it".to_string();
        } else if held {
            msg = format!("version {n} is saved for you, but nobody else can load it yet: {}", results.iter().filter(|c| c.result == "fail").map(|c| format!("{} ({})", c.name.to_lowercase(), c.note)).collect::<Vec<_>>().join("; "));
        } else if c.draft() {
            listing = "draft".into();
            msg = "your friends can load it for a week; nobody else can".into();
        } else if !wants_everyone {
            listing = "unlisted".into();
            msg = "anyone with the code can load it".into();
        } else if me.trusted {
            listing = "listed".into();
            msg = "it's on the market for everyone".into();
        } else {
            if listing != "listed" {
                listing = "waiting".into();
            }
            msg = if listing == "listed" { "the new version is on the market; a moderator will look at what changed".into() } else { "a moderator will look at it before it's listed; anyone with the code can load it now".to_string() };
        }

        let search_text: String = files.iter().filter(|(p, _)| (p.ends_with(".luau") || p.ends_with(".md")) && !p.starts_with("types/") && *p != "AGENTS.md").map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n");
        let db = self.db();
        let t = now();
        db.execute(
            "INSERT INTO versions (creation, n, git_commit, manifest, signature, size, checks, state, note, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![c.id, n, commit, text, sig, size as i64, serde_json::to_string(&results).unwrap_or_default(), state, message, t],
        )?;
        for (path, f) in &manifest.files {
            db.execute("INSERT INTO files (creation, n, path, sha256, size) VALUES (?1, ?2, ?3, ?4, ?5)", params![c.id, n, path, f.sha256, f.size as i64])?;
        }
        db.execute(
            "UPDATE creations SET latest = ?2, name = ?3, kind = ?4, about = ?5, licence = ?6, listing = ?7, updated = ?8, minigame = ?9, genres = ?10, themes = ?11, players_min = ?12, players_max = ?13, minutes = ?14, pad = ?15 WHERE id = ?1",
            params![c.id, n, if toml.name.is_empty() { c.name.clone() } else { toml.name.clone() }, toml.kind, toml.about, toml.license, listing, t, toml.minigame as i64, db::kept_words(&toml.game.genres), db::kept_words(&toml.themes), toml.game.players.map_or(0, |p| p.0 as i64), toml.game.players.map_or(0, |p| p.1 as i64), toml.game.minutes.unwrap_or(0) as i64, toml.game.pad.unwrap_or(true) as i64],
        )?;
        if state == "waiting" {
            let why = if c.listing == "listed" { "update" } else { "new_maker" };
            db::enqueue(&db, c.id, n, why, "")?;
        } else if state == "ok" && c.all_ages && c.base.is_none() {
            // a trusted maker's update is out at once, but younger players
            // stay on the checked version until someone looks at this one
            db::enqueue(&db, c.id, n, "ages", "")?;
        }
        // The game's own creations aren't a stranger's code: no person needs to look.
        if !held && c.base.is_none() && !c.draft() && checks::warned(&results) {
            let notes: Vec<String> = results.iter().filter(|c| c.result == "warn").map(|c| format!("{}: {}", c.name, c.note)).collect();
            db::enqueue(&db, c.id, n, "checks", &notes.join("; "))?;
        }
        let updated = db::creation(&db, c.id)?.expect("still there");
        db::index_search(&db, &updated, &search_text)?;
        // and which a creation is built from
        if !toml.is_world() {
            db.execute("DELETE FROM includes WHERE world = ?1", [c.id])?;
            for u in toml.uses.values().take(8) {
                if let Some(inc) = db::creation_by_code(&db, &codes::clean(&u.code))? {
                    db.execute("INSERT INTO includes (world, creation) VALUES (?1, ?2) ON CONFLICT DO NOTHING", params![c.id, inc.id])?;
                }
            }
        }
        // which creations a world or game runs, for "in N worlds"
        if toml.is_world() {
            db.execute("DELETE FROM includes WHERE world = ?1", [c.id])?;
            for w in checks::world_plan(&files).map(|p| p.creations).unwrap_or_default().iter().take(64) {
                if let Some(inc) = db::creation_by_code(&db, &codes::clean(&w.code))? {
                    db.execute("INSERT INTO includes (world, creation) VALUES (?1, ?2) ON CONFLICT DO NOTHING", params![c.id, inc.id])?;
                }
            }
        }
        Ok(Shared { code: c.code.clone(), version: n, url: self.url(c), listing, state: state.into(), checks: results, message: msg })
    }

    /// The creations a `[uses]` names, as (id, "Name by maker"), and what's
    /// wrong with any that others couldn't fetch.
    fn used(&self, this: i64, toml: &Toml) -> R<(Vec<(i64, String)>, Vec<String>)> {
        let db = self.db();
        let (mut used, mut problems) = (vec![], vec![]);
        for (name, u) in &toml.uses {
            let Some(c) = db::creation_by_code(&db, &codes::clean(&u.code))? else {
                problems.push(format!("uses.{name}: no creation has the code {}", u.code));
                continue;
            };
            if c.id == this {
                problems.push(format!("uses.{name}: it can't use itself"));
            } else if c.listing == "removed" || c.listing == "hidden" {
                problems.push(format!("uses.{name}: {} isn't on the market any more", c.name));
            } else if db::version(&db, c.id, u.version as i64)?.is_none_or(|v| v.state == "held") {
                problems.push(format!("uses.{name}: {} has no version {} others can load", c.name, u.version));
            } else {
                used.push((c.id, c.name.clone()));
            }
        }
        Ok((used, problems))
    }

    /// Share from the game: a new creation (or a remix), or the next version
    /// of one of the player's own.
    pub async fn share(&self, me: &Account, req: ShareReq) -> R<Shared> {
        let _w = self.writing.lock().await;
        let mut visibility = match req.visibility.as_str() {
            "everyone" => "everyone",
            "draft" => "draft",
            _ => "code",
        };
        let not_yet = visibility == "everyone" && self.cfg.invite_only && !me.beta;
        // younger players share with friends, by code
        let young = visibility == "everyone" && me.young;
        if not_yet || young {
            visibility = "code";
        }
        let files = req.files;
        let mut toml: Toml = files.get("potluck.toml").and_then(|t| toml::from_str(t).ok()).unwrap_or_default();
        toml.kind = checks::normal_kind(&toml.kind);
        // new to Everyone: a few a day, so one account can't fill the queue
        let mut first = false;
        if visibility == "everyone" {
            let db = self.db();
            first = match req.code.as_deref().map(codes::clean).filter(|c| !c.is_empty()) {
                Some(code) => db::any_by_code(&db, &code)?.is_some_and(|c| c.owner == me.user_id && c.visibility != "everyone" && c.listed_at == 0),
                None => true,
            };
            if first {
                crate::limits::may(&db, me, crate::limits::Doing::List, "")?;
            }
        }
        let c = match req.code.as_deref().map(codes::clean).filter(|c| !c.is_empty()) {
            Some(code) => {
                let Some(c) = db::any_by_code(&self.db(), &code)? else { return fail(404, "no creation has that code") };
                if c.owner != me.user_id {
                    return fail(403, "that's someone else's creation: remix it to share your own");
                }
                if c.listing == "removed" {
                    return fail(410, "that creation was taken down");
                }
                if c.draft() != (visibility == "draft") {
                    return fail(409, "a draft has a code of its own: share this one without a code");
                }
                if c.visibility != visibility {
                    let db = self.db();
                    db.execute("UPDATE creations SET visibility = ?2 WHERE id = ?1", params![c.id, visibility])?;
                }
                let mut c = c;
                c.visibility = visibility.into();
                c
            }
            None => {
                if toml.name.trim().is_empty() {
                    return fail(400, "a creation needs a name in its potluck.toml");
                }
                let parent = match &req.from {
                    Some(f) => self.resolve_from(f)?,
                    None => None,
                };
                if let Some((p, v)) = &parent {
                    // A remix is something changed: a copy of the original isn't one.
                    let original = self.version_files(p, *v).await?;
                    if same_but_identity(&original, &files) {
                        return fail(409, NOTHING_CHANGED);
                    }
                }
                if visibility == "draft" && self.db().query_row("SELECT COUNT(*) FROM creations WHERE owner = ?1 AND visibility = 'draft' AND expires > ?2", params![me.user_id, now()], |r| r.get::<_, i64>(0))? >= DRAFTS {
                    return fail(429, &format!("you have {DRAFTS} drafts out: wait for one to run out, or share one of them again"));
                }
                self.new_creation(me, &toml, visibility, parent, None).await?
            }
        };
        let total = checks::size(&files);
        if total > if toml.is_world() { checks::MAX_WORLD_SIZE * 2 } else { checks::MAX_SIZE * 2 } || files.len() > checks::MAX_FILES * 2 {
            return fail(413, "that creation is far too big");
        }
        // a draft shared again with nothing new just runs longer
        let mut shared = self.publish_with(me, &c, files, req.note.as_deref().unwrap_or(""), None, req.force || c.draft()).await?;
        if first {
            crate::limits::did(&self.db(), me, crate::limits::Doing::List, &c.code)?;
        }
        if c.draft() {
            self.db().execute("UPDATE creations SET expires = ?2 WHERE id = ?1", params![c.id, now() + DRAFT_FOR])?;
        }
        if let Some(cover) = req.cover.as_deref().filter(|c| !c.is_empty()) {
            if let Err(why) = self.set_cover(&c, cover).await {
                shared.message = format!("{}. The cover picture wasn't used: {why}", shared.message);
            }
        }
        if young {
            shared.message = format!("{}. Younger players share by code, with friends", shared.message);
        } else if not_yet {
            shared.message = format!("{}. Sharing to Everyone is in a closed beta for now: an invite code lets you in", shared.message);
        }
        Ok(shared)
    }

    /// Keeps a picture for a creation's card: decoded (so it has to be a real
    /// picture), shrunk to fit 960 by 540 and written again as a JPEG, which
    /// drops everything else a file can carry.
    async fn set_cover(&self, c: &Creation, b64: &str) -> Result<(), String> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| "it isn't a picture".to_string())?;
        if bytes.len() > COVER_MOST {
            return Err("it's too big (up to 4 MB)".into());
        }
        let jpeg = cover_jpeg(&bytes)?;
        let sha = codes::sha256_hex(&jpeg);
        if db::is_banned_file(&self.db(), &sha) {
            return Err("that picture was taken down before".into());
        }
        self.store.put(&sha, &jpeg).await?;
        self.db().execute("UPDATE creations SET cover = ?2 WHERE id = ?1", params![c.id, sha]).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// A version's files, from the store by hash.
    pub async fn version_files(&self, c: &Creation, n: i64) -> R<BTreeMap<String, String>> {
        let list = db::files(&self.db(), c.id, n)?;
        let mut out = BTreeMap::new();
        for (path, sha, _) in list {
            let bytes = self.store.get(&sha).await.map_err(|e| Fail { status: 502, message: e })?.ok_or(Fail { status: 500, message: format!("{path} is missing from the store") })?;
            out.insert(path, String::from_utf8_lossy(&bytes).to_string());
        }
        Ok(out)
    }

    /// A version's files by creation id, for the automated reviewer.
    pub async fn version_files_of(&self, creation: i64, n: i64) -> R<BTreeMap<String, String>> {
        let c = db::creation(&self.db(), creation)?.ok_or(Fail { status: 404, message: "gone".into() })?;
        self.version_files(&c, n).await
    }

    /// What a code loads: the signed manifest of the newest version anyone
    /// may load (or its maker's newest), counting a play.
    pub fn load(&self, code: &str, version: Option<i64>, who: Option<&Account>, young: bool, anon: &str) -> R<(Creation, db::Version)> {
        let code = codes::clean(code);
        let db = self.db();
        let Some(c) = db::any_by_code(&db, &code)? else { return fail(404, "no creation has that code") };
        let mine = who.is_some_and(|w| w.user_id == c.owner || w.moderator);
        if c.listing == "removed" && !mine {
            return fail(410, "that creation was taken down");
        }
        if c.listing == "hidden" && !mine {
            return fail(451, "that creation is hidden while a moderator looks at it");
        }
        may_try(&db, &c, who)?;
        let v = match version {
            Some(n) => db::version(&db, c.id, n)?.filter(|v| mine || v.state != "held"),
            None if mine => db::version(&db, c.id, c.latest)?,
            None if c.draft() => db::loadable(&db, c.id)?,
            // younger players stay on the version that was checked for them
            None => match if young { db::approved(&db, c.id)? } else { None } {
                Some(v) => Some(v),
                None => db::loadable(&db, c.id)?,
            },
        };
        let Some(v) = v else { return fail(404, "that creation has no version you can load yet") };
        if !c.draft() {
            count_play(&db, &c, who, anon)?;
        }
        Ok((c, v))
    }

    /// Plays of worlds, games and creations the game already has: a world
    /// from the market played again counts once a day, as loading does.
    pub fn played(&self, codes: &[String], who: Option<&Account>, anon: &str) -> R<usize> {
        let db = self.db();
        let mut n = 0;
        for code in codes.iter().take(64) {
            if let Some(c) = db::creation_by_code(&db, &codes::clean(code))?.filter(|c| c.listing != "removed") {
                n += count_play(&db, &c, who, anon)?;
            }
        }
        Ok(n)
    }

    pub fn star(&self, me: &Account, code: &str, on: bool) -> R<i64> {
        let db = self.db();
        let Some(c) = db::creation_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
        crate::limits::take(&db, me, crate::limits::Doing::Favorite, &c.code)?;
        let changed = if on {
            db.execute("INSERT INTO stars (user_id, creation, created) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![me.user_id, c.id, now()])?
        } else {
            db.execute("DELETE FROM stars WHERE user_id = ?1 AND creation = ?2", params![me.user_id, c.id])?
        };
        if changed > 0 {
            db.execute("UPDATE creations SET stars = (SELECT COUNT(*) FROM stars WHERE creation = ?1) WHERE id = ?1", [c.id])?;
        }
        Ok(db.query_row("SELECT stars FROM creations WHERE id = ?1", [c.id], |r| r.get(0))?)
    }

    /// What depends on one of the maker's creations: worlds and games that run
    /// it, and remixes of it. Told before anything is withdrawn.
    pub fn uses(&self, me: &Account, code: &str) -> R<(i64, i64)> {
        let db = self.db();
        let Some(c) = db::creation_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
        if c.owner != me.user_id {
            return fail(403, "that's someone else's creation");
        }
        let worlds: i64 = db.query_row("SELECT COUNT(*) FROM includes i JOIN creations w ON w.id = i.world WHERE i.creation = ?1 AND w.listing != 'removed' AND w.owner != ?2", params![c.id, me.user_id], |r| r.get(0))?;
        let remixes: i64 = db.query_row("SELECT COUNT(*) FROM creations WHERE parent = ?1 AND listing != 'removed' AND owner != ?2", params![c.id, me.user_id], |r| r.get(0))?;
        Ok((worlds, remixes))
    }

    /// A maker takes their creation off the market without breaking anything
    /// that uses it. `"withdraw"`: gone from every list, search, board and
    /// friend's page, but every version still loads by its code, so worlds and
    /// remixes that pinned one keep pulling it in. `"code"`: no longer shared to
    /// Everyone, still by code. Sharing again lists it anew under the same
    /// code. A moderator's `removed` and `hidden` are theirs to lift.
    pub fn unpublish(&self, me: &Account, code: &str, mode: &str) -> R<&'static str> {
        let db = self.db();
        let Some(c) = db::any_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
        if c.owner != me.user_id {
            return fail(403, "that's someone else's creation");
        }
        if c.base.is_some() {
            return fail(403, "the game's own creations stay");
        }
        if matches!(c.listing.as_str(), "removed" | "hidden") {
            return fail(409, "a moderator has this one, so only they can change it");
        }
        // a draft just ends early: nothing of anyone else's can be built on one
        if c.draft() {
            db.execute("UPDATE creations SET expires = ?2 WHERE id = ?1", params![c.id, now()])?;
            return Ok("friends can't load it any more");
        }
        let (listing, visibility, said) = match mode {
            "withdraw" => ("withdrawn", c.visibility.as_str(), "it's off the market; worlds and remixes that use it still load it, and anyone with the code can too"),
            "code" => ("unlisted", "code", "it's not shared to Everyone any more; anyone with the code can still load it"),
            _ => return fail(400, "withdraw it, or share it by code only"),
        };
        db.execute("UPDATE creations SET listing = ?2, visibility = ?3, hidden_from = NULL WHERE id = ?1", params![c.id, listing, visibility])?;
        db.execute("DELETE FROM search WHERE code = ?1", [&c.code])?;
        // nothing is left for a moderator to look at before listing
        db.execute("UPDATE queue SET open = 0, decided_by = ?2, decision = 'withdrawn', decided_at = ?3 WHERE creation = ?1 AND open = 1", params![c.id, me.user_id, now()])?;
        db::log(&db, &me.user_id, "unpublish", &c.code, mode);
        Ok(said)
    }

    pub fn starred(&self, me: &Account, c: &Creation) -> bool {
        self.db().query_row("SELECT 1 FROM stars WHERE user_id = ?1 AND creation = ?2", params![me.user_id, c.id], |_| Ok(())).optional().ok().flatten().is_some()
    }

    /// Puts an earlier version back: its files as the next version, with the
    /// say a moderator had on it then. Rounds under way finish on what they
    /// started. With no version, the last good one before this.
    pub async fn go_back(&self, me: &Account, code: &str, to: Option<i64>) -> R<Shared> {
        let _w = self.writing.lock().await;
        let (c, v) = {
            let db = self.db();
            let Some(c) = db::creation_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
            if c.owner != me.user_id {
                return fail(403, "that's someone else's creation");
            }
            if matches!(c.listing.as_str(), "removed" | "hidden") {
                return fail(409, "a moderator has this one, so only they can change it");
            }
            let to = match to {
                Some(n) => Some(n),
                None => db.query_row("SELECT MAX(n) FROM versions WHERE creation = ?1 AND n < ?2 AND state <> 'held'", params![c.id, c.latest], |r| r.get(0))?,
            };
            let v = match to {
                Some(n) if n < c.latest => db::version(&db, c.id, n)?.filter(|v| v.state != "held"),
                _ => None,
            };
            let Some(v) = v else { return fail(404, "there's no earlier version to go back to") };
            (c, v)
        };
        let files = self.version_files(&c, v.n).await?;
        let mut shared = self.publish_with(me, &c, files, &format!("Back to version {}", v.n), None, true).await?;
        if shared.state == "held" {
            return Ok(shared);
        }
        let db = self.db();
        // a moderator saw exactly this before
        if v.state == "ok" && shared.state == "waiting" {
            db.execute("UPDATE versions SET state = 'ok' WHERE creation = ?1 AND n = ?2", params![c.id, shared.version])?;
            shared.state = "ok".into();
        }
        if v.all_ages {
            db.execute("UPDATE versions SET all_ages = 1 WHERE creation = ?1 AND n = ?2", params![c.id, shared.version])?;
            db::keep_checked(&db, c.id, shared.version)?;
        }
        if v.state == "ok" {
            let left = if v.all_ages { "" } else { " AND why <> 'ages'" };
            db.execute(&format!("UPDATE queue SET open = 0, decided_by = ?3, decision = 'went_back', decided_at = ?4 WHERE creation = ?1 AND version = ?2 AND open = 1{left}"), params![c.id, shared.version, me.user_id, now()])?;
        }
        shared.message = format!("version {} is version {} again; rounds under way finish on what they started", shared.version, v.n);
        Ok(shared)
    }

    /// A player's report. Every report puts the creation in front of a
    /// moderator; enough different players hide it until one decides.
    pub fn report(&self, me: &Account, code: &str, reason: &str, note: &str) -> R<()> {
        let reason = match reason {
            "unkind" | "unsafe" | "broken" | "copied" | "other" => reason,
            _ => return fail(400, "pick a reason: unkind, unsafe, broken, copied or other"),
        };
        let db = self.db();
        let Some(c) = db::any_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
        if c.owner == me.user_id {
            return fail(400, "you can't report your own creation");
        }
        // danger is always heard; other reasons have a day's limit
        if reason != "unsafe" {
            crate::limits::take(&db, me, crate::limits::Doing::Report, &c.code)?;
        }
        crate::limits::complaint(&db, &me.user_id, &c.owner)?;
        let note: String = note.chars().take(500).collect();
        db.execute(
            "INSERT INTO reports (creation, version, reporter, reason, note, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (creation, reporter) DO UPDATE SET reason = ?4, note = ?5, open = 1",
            params![c.id, c.latest, me.user_id, reason, note, now()],
        )?;
        let open: i64 = db.query_row("SELECT COUNT(*) FROM reports WHERE creation = ?1 AND open = 1", [c.id], |r| r.get(0))?;
        db::enqueue(&db, c.id, c.latest, "reports", &format!("{open} open"))?;
        if open >= self.cfg.hide_after_reports as i64 && matches!(c.listing.as_str(), "listed" | "unlisted" | "waiting" | "withdrawn" | "draft") {
            db.execute("UPDATE creations SET hidden_from = listing, listing = 'hidden' WHERE id = ?1", [c.id])?;
            if let Some(c) = db::creation(&db, c.id)? {
                db::index_search(&db, &c, "")?;
            }
            db::log(&db, "reports", "hide", &c.code, &format!("{open} reports"));
        }
        Ok(())
    }

    /// Suggest a change: the player's remix, as a pull request to the
    /// creation it was remixed from.
    pub async fn suggest(&self, me: &Account, code: &str, title: &str, body: &str) -> R<i64> {
        if me.young {
            return fail(403, "younger players share with friends, so suggestions to other makers aren't open to them");
        }
        let _w = self.writing.lock().await;
        let (remix, parent) = {
            let db = self.db();
            let Some(remix) = db::creation_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
            if remix.owner != me.user_id {
                return fail(403, "you can only suggest changes from your own remix");
            }
            let Some(parent) = remix.parent.and_then(|p| db::creation(&db, p).ok().flatten()) else { return fail(400, "that isn't a remix of anything on the market") };
            if !parent.visible_to_all() {
                return fail(410, "the creation it was remixed from isn't on the market any more");
            }
            if remix.latest == 0 || db::loadable(&db, remix.id)?.map(|v| v.n) != Some(remix.latest) {
                return fail(409, "share your remix first; its newest version has to pass its checks");
            }
            (remix, parent)
        };
        let title: String = if title.trim().is_empty() { format!("A change from {}", me.name) } else { title.trim().chars().take(100).collect() };
        let body: String = body.chars().take(2000).collect();
        let existing: Option<(i64, i64)> = self
            .db()
            .query_row("SELECT id, pull FROM suggestions WHERE creation = ?1 AND from_creation = ?2 AND state = 'open'", params![parent.id, remix.id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let scratch = self.cfg.data.join("tmp");
        let _ = std::fs::create_dir_all(&scratch);
        let id = match existing {
            Some((id, _)) => {
                // the same remix suggesting again: its branch moves on to the newest version
                let sha = self.git.copy_commit(&remix.path(), "main", &parent.path(), &format!("suggestion-{id}"), &scratch).await?;
                self.keep_name_on_branch(&parent, &format!("suggestion-{id}"), &sha, me).await?;
                self.db().execute("UPDATE suggestions SET from_version = ?2, title = ?3, body = ?4 WHERE id = ?1", params![id, remix.latest, title, body])?;
                id
            }
            None => {
                let id: i64 = {
                    let db = self.db();
                    crate::limits::take(&db, me, crate::limits::Doing::Suggest, &parent.owner)?;
                    db.query_row(
                        "INSERT INTO suggestions (creation, from_creation, from_version, pull, by_user, title, body, state, created) VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, 'opening', ?7) RETURNING id",
                        params![parent.id, remix.id, remix.latest, me.user_id, title, body, now()],
                        |r| r.get(0),
                    )?
                };
                let branch = format!("suggestion-{id}");
                let opened = async {
                    let sha = self.git.copy_commit(&remix.path(), "main", &parent.path(), &branch, &scratch).await?;
                    self.keep_name_on_branch(&parent, &branch, &sha, me).await?;
                    self.git_user(me).await?;
                    self.git.open_pull(&parent.path(), &branch, &me.handle, &title, &body).await
                }
                .await;
                match opened {
                    Ok(pull) => {
                        self.db().execute("UPDATE suggestions SET pull = ?2, state = 'open' WHERE id = ?1", params![id, pull as i64])?;
                    }
                    Err(e) => {
                        self.db().execute("DELETE FROM suggestions WHERE id = ?1", [id])?;
                        let _ = self.git.delete_branch(&parent.path(), &branch).await;
                        return Err(e.into());
                    }
                }
                id
            }
        };
        db::log(&self.db(), &me.user_id, "suggest", &parent.code, &format!("from {}", remix.code));
        Ok(id)
    }

    /// A remix renames its maker and says what it came from; on a suggestion's
    /// branch that goes back to the original's own, so the change shows (and
    /// merges) only what the remix really changed.
    async fn keep_name_on_branch(&self, parent: &Creation, branch: &str, sha: &str, me: &Account) -> Result<(), crate::forgejo::Error> {
        let repo = parent.path();
        let tree = self.git.tree(&repo, sha).await?;
        let Some(blob) = tree.get("potluck.toml") else { return Ok(()) };
        let theirs = String::from_utf8_lossy(&self.git.read(&repo, "potluck.toml", sha).await?).to_string();
        let ours = String::from_utf8_lossy(&self.git.read(&repo, "potluck.toml", "main").await?).to_string();
        if let Some(kept) = keep_identity(&ours, &theirs) {
            self.git.update_file(&repo, branch, "potluck.toml", blob, &kept, &me.handle, &me.name, "Keep the original's name and maker").await?;
        }
        Ok(())
    }

    pub fn suggestion(&self, id: i64) -> R<Suggestion> {
        let db = self.db();
        let s = db
            .query_row("SELECT id, creation, from_creation, from_version, pull, by_user, title, body, state, merged_version, created FROM suggestions WHERE id = ?1", [id], suggestion_row)
            .optional()?;
        match s {
            Some(s) => Ok(s),
            None => fail(404, "there's no such suggestion"),
        }
    }

    pub fn suggestions_for(&self, creation: i64, open_only: bool) -> R<Vec<Suggestion>> {
        let db = self.db();
        let mut st = db.prepare(&format!(
            "SELECT id, creation, from_creation, from_version, pull, by_user, title, body, state, merged_version, created FROM suggestions WHERE creation = ?1 {} ORDER BY id DESC",
            if open_only { "AND state = 'open'" } else { "AND state != 'opening'" }
        ))?;
        let rows = st.query_map([creation], suggestion_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// A suggestion's change, as git shows it.
    pub async fn suggestion_diff(&self, s: &Suggestion) -> R<String> {
        let Some(c) = db::creation(&self.db(), s.creation)? else { return fail(404, "gone") };
        if s.state != "open" {
            // merged or closed: what it changed against the version it was suggested to
            return Ok(String::new());
        }
        Ok(self.git.pull_diff(&c.path(), s.pull as u64).await?)
    }

    /// Merge, by the maker of the creation: the change becomes its next version.
    pub async fn merge(&self, me: &Account, id: i64) -> R<Shared> {
        let _w = self.writing.lock().await;
        let s = self.suggestion(id)?;
        let Some(c) = db::creation(&self.db(), s.creation)? else { return fail(404, "that creation is gone") };
        if c.owner != me.user_id {
            return fail(403, "only its maker can merge a change");
        }
        if s.state != "open" {
            return fail(409, "that suggestion isn't open");
        }
        let by = db::account(&self.db(), &s.by_user)?.map(|a| a.name).unwrap_or_else(|| "someone".into());
        let note = format!("Merged \u{201c}{}\u{201d} from {by}", s.title);
        let before = self.version_files(&c, c.latest).await?;
        self.git.merge_pull(&c.path(), s.pull as u64, &me.handle, &note).await?;
        let head = self.git.head(&c.path()).await?;
        let tree = self.git.tree(&c.path(), &head).await?;
        let mut files = BTreeMap::new();
        for path in tree.keys() {
            let bytes = self.git.read(&c.path(), path, &head).await?;
            files.insert(path.clone(), String::from_utf8_lossy(&bytes).to_string());
        }
        // A remix renames its maker (and says what it's a remix of): merging
        // its change keeps this creation's own name and maker.
        let mut commit = head;
        if let (Some(old), Some(new)) = (before.get("potluck.toml"), files.get("potluck.toml")) {
            if let Some(kept) = keep_identity(old, new) {
                files.insert("potluck.toml".into(), kept);
                if let Some(sha) = self.git.commit(&c.path(), &me.handle, &me.name, "Kept its own name and maker", &files).await? {
                    commit = sha;
                }
            }
        }
        let shared = self.publish(me, &c, files, &note, Some(commit)).await?;
        let db = self.db();
        db.execute("UPDATE suggestions SET state = 'merged', merged_version = ?2 WHERE id = ?1", params![id, shared.version])?;
        db::log(&db, &me.user_id, "merge", &c.code, &format!("suggestion {id}"));
        Ok(shared)
    }

    pub async fn close_suggestion(&self, me: &Account, id: i64) -> R<()> {
        let s = self.suggestion(id)?;
        let Some(c) = db::creation(&self.db(), s.creation)? else { return fail(404, "that creation is gone") };
        if c.owner != me.user_id && s.by_user != me.user_id {
            return fail(403, "only its maker or the one who suggested it can close it");
        }
        if s.state != "open" {
            return Ok(());
        }
        self.git.close_pull(&c.path(), s.pull as u64, &me.handle).await?;
        let _ = self.git.delete_branch(&c.path(), &format!("suggestion-{id}")).await;
        self.db().execute("UPDATE suggestions SET state = 'closed' WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The family tree around a creation: its line back to the first, and
    /// every remix below that first one.
    pub fn family(&self, c: &Creation) -> R<(Vec<Creation>, Vec<(Creation, usize)>)> {
        let db = self.db();
        let mut line = vec![c.clone()];
        let mut at = c.clone();
        while let Some(p) = at.parent.and_then(|p| db::creation(&db, p).ok().flatten()) {
            if line.iter().any(|x| x.id == p.id) || line.len() > 50 {
                break;
            }
            line.push(p.clone());
            at = p;
        }
        line.reverse();
        let root = line[0].clone();
        let mut tree = Vec::new();
        fn walk(db: &Connection, node: &Creation, depth: usize, out: &mut Vec<(Creation, usize)>) -> crate::sql::Result<()> {
            out.push((node.clone(), depth));
            if out.len() > 300 || depth > 30 {
                return Ok(());
            }
            let kids = db::creations_where(db, "WHERE c.parent = ?1 ORDER BY c.created", &[&node.id])?;
            for k in kids {
                walk(db, &k, depth + 1, out)?;
            }
            Ok(())
        }
        walk(&db, &root, 0, &mut tree)?;
        Ok((line, tree))
    }

    /// The base game's creations on the market, owned by Potluck itself, so
    /// remixes of them have somewhere to start their family tree.
    pub async fn seed_base(&self) -> R<()> {
        let _w = self.writing.lock().await;
        let me = {
            let db = self.db();
            let a = db::account(&db, POTLUCK)?;
            if a.is_none() {
                db.execute("INSERT INTO accounts (user_id, handle, name, created, beta, trusted) VALUES (?1, ?1, 'Potluck', ?2, 1, 1)", params![POTLUCK, now()])?;
            }
            db::account(&db, POTLUCK)?.expect("made")
        };
        for (id, list) in BASE {
            let files: BTreeMap<String, String> = list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let toml: Toml = toml::from_str(&files["potluck.toml"]).unwrap_or_default();
            let existing = db::creation_by_base(&self.db(), id)?;
            let c = match existing {
                Some(c) => {
                    let now_files = db::files(&self.db(), c.id, c.latest)?;
                    let same = now_files.len() == files.len() && now_files.iter().all(|(p, h, _)| files.get(p).map(|t| codes::sha256_hex(t.as_bytes())) == Some(h.clone()));
                    if same {
                        continue;
                    }
                    c
                }
                None => self.new_creation(&me, &toml, "everyone", None, Some(id)).await?,
            };
            let s = self.publish(&me, &c, files, &format!("{} from the base game", toml.name), None).await?;
            println!("base creation {id} is {} version {} ({})", codes::pretty(&s.code), s.version, s.state);
        }
        // the base game is ours, and made for all ages
        self.db().execute("UPDATE versions SET all_ages = 1 WHERE creation IN (SELECT id FROM creations WHERE base IS NOT NULL AND owner = ?1)", [POTLUCK])?;
        Ok(())
    }

    /// A moderator marks a creation's newest version checked for all ages,
    /// or takes the mark off every version. A new version starts without it,
    /// and younger players stay on the last one checked until it's looked at.
    pub fn set_all_ages(&self, moderator: &Account, code: &str, on: bool) -> R<()> {
        if !moderator.moderator {
            return fail(403, "only moderators can do that");
        }
        let db = self.db();
        let Some(c) = db::creation_by_code(&db, &codes::clean(code))? else { return fail(404, "no creation has that code") };
        if on {
            db.execute("UPDATE versions SET all_ages = 1, state = CASE state WHEN 'waiting' THEN 'ok' ELSE state END WHERE creation = ?1 AND n = ?2", params![c.id, c.latest])?;
            db::keep_checked(&db, c.id, c.latest)?;
            db.execute("UPDATE queue SET open = 0, decided_by = ?2, decision = 'list_all', decided_at = ?3 WHERE creation = ?1 AND why = 'ages' AND open = 1", params![c.id, moderator.user_id, now()])?;
        } else {
            db.execute("UPDATE versions SET all_ages = 0 WHERE creation = ?1", [c.id])?;
        }
        db::log(&db, &moderator.user_id, if on { "all_ages" } else { "not_all_ages" }, &c.code, "");
        Ok(())
    }

    // ---------- moderation ----------

    /// A moderator's decision on something in the review queue.
    pub fn decide(&self, moderator: &Account, item: i64, decision: &str, note: &str) -> R<()> {
        if !moderator.moderator {
            return fail(403, "only moderators can do that");
        }
        let db = self.db();
        let (creation, version): (i64, i64) = match db.query_row("SELECT creation, version FROM queue WHERE id = ?1", [item], |r| Ok((r.get(0)?, r.get(1)?))).optional()? {
            Some(x) => x,
            None => return fail(404, "that's not in the queue"),
        };
        let Some(c) = db::creation(&db, creation)? else { return fail(404, "gone") };
        let close_all = |what: &str| -> crate::sql::Result<()> {
            db.execute("UPDATE queue SET open = 0, decided_by = ?2, decision = ?3, decided_at = ?4 WHERE creation = ?1 AND open = 1", params![creation, moderator.user_id, what, now()])?;
            Ok(())
        };
        match decision {
            // looked at and fine, though not for the youngest: the waiting versions are ok, and it's listed if its maker asked
            "list" => {
                db.execute("UPDATE versions SET all_ages = 0 WHERE creation = ?1", [creation])?;
                db.execute("UPDATE versions SET state = 'ok' WHERE creation = ?1 AND state = 'waiting' AND n <= ?2", params![creation, version])?;
                let listing = if c.listing == "withdrawn" { "withdrawn" } else if c.visibility == "everyone" { "listed" } else { "unlisted" };
                db.execute("UPDATE creations SET listing = ?2, hidden_from = NULL WHERE id = ?1", params![creation, listing])?;
                db.execute("UPDATE reports SET open = 0 WHERE creation = ?1", [creation])?;
                close_all("list")?;
            }
            // looked at, fine for everyone, and fine for the youngest players too
            "list_all" => {
                db.execute("UPDATE versions SET state = 'ok', all_ages = 1 WHERE creation = ?1 AND ((state = 'waiting' AND n <= ?2) OR n = ?2)", params![creation, version])?;
                db::keep_checked(&db, creation, version)?;
                let listing = if c.listing == "withdrawn" { "withdrawn" } else if c.visibility == "everyone" { "listed" } else { "unlisted" };
                db.execute("UPDATE creations SET listing = ?2, hidden_from = NULL WHERE id = ?1", params![creation, listing])?;
                db.execute("UPDATE reports SET open = 0 WHERE creation = ?1", [creation])?;
                close_all("list_all")?;
            }
            // fine to load by code, but not for the market's front page
            "unlist" => {
                db.execute("UPDATE versions SET state = 'ok' WHERE creation = ?1 AND state = 'waiting' AND n <= ?2", params![creation, version])?;
                db.execute("UPDATE creations SET listing = 'unlisted', hidden_from = NULL WHERE id = ?1", [creation])?;
                db.execute("UPDATE reports SET open = 0 WHERE creation = ?1", [creation])?;
                close_all("unlist")?;
            }
            "hide" => {
                db.execute("UPDATE creations SET hidden_from = COALESCE(hidden_from, listing), listing = 'hidden' WHERE id = ?1", [creation])?;
                close_all("hide")?;
            }
            // taken down, and its files can't come back in another creation
            "remove" => {
                db.execute("UPDATE creations SET listing = 'removed' WHERE id = ?1", [creation])?;
                let files = db::files(&db, creation, version)?;
                for (path, sha, _) in files {
                    if path == "AGENTS.md" || path.starts_with("types/") || path == "potluck.toml" {
                        continue;
                    }
                    db.execute("INSERT INTO banned_files (sha256, created, note) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![sha, now(), format!("{} {path}", c.code)])?;
                }
                if !c.cover.is_empty() {
                    db.execute("INSERT INTO banned_files (sha256, created, note) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![c.cover, now(), format!("{} cover", c.code)])?;
                }
                db.execute("UPDATE reports SET open = 0 WHERE creation = ?1", [creation])?;
                close_all("remove")?;
            }
            // the reports were wrong: back to how it was
            "dismiss" => {
                db.execute("UPDATE creations SET listing = COALESCE(hidden_from, listing), hidden_from = NULL WHERE id = ?1 AND listing = 'hidden'", [creation])?;
                db.execute("UPDATE reports SET open = 0 WHERE creation = ?1", [creation])?;
                // every reason this version waited for was on the one page
                db.execute(
                    "UPDATE queue SET open = 0, decided_by = ?2, decision = 'dismiss', decided_at = ?3 WHERE id = ?1 OR (creation = ?4 AND version = ?5 AND open = 1)",
                    params![item, moderator.user_id, now(), creation, version],
                )?;
            }
            _ => return fail(400, "that isn't a decision"),
        }
        if let Some(c) = db::creation(&db, creation)? {
            let text: String = db.query_row("SELECT text FROM search WHERE code = ?1", [&c.code], |r| r.get(0)).optional()?.unwrap_or_default();
            db::index_search(&db, &c, &text)?;
        }
        db::log(&db, &moderator.user_id, decision, &c.code, note);
        Ok(())
    }

    pub fn set_flag(&self, moderator: &Account, handle: &str, flag: &str, on: bool) -> R<()> {
        if !moderator.moderator {
            return fail(403, "only moderators can do that");
        }
        let column = match flag {
            "trusted" | "beta" | "banned" => flag,
            "moderator" if moderator.user_id != POTLUCK => "moderator",
            _ => return fail(400, "that isn't something a moderator can change"),
        };
        let db = self.db();
        let n = db.execute(&format!("UPDATE accounts SET {column} = ?2 WHERE lower(handle) = lower(?1)"), params![handle, on])?;
        if n == 0 {
            return fail(404, "there's no maker with that name");
        }
        db::log(&db, &moderator.user_id, &format!("{column}={on}"), handle, "");
        Ok(())
    }

    pub fn make_invites(&self, by: &str, n: usize) -> R<Vec<String>> {
        let db = self.db();
        let mut out = Vec::new();
        for _ in 0..n.min(50) {
            let code = codes::new_code();
            db.execute("INSERT INTO invites (code, made_by, created) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![code, by, now()])?;
            out.push(code);
        }
        Ok(out)
    }

    pub fn redeem_invite(&self, me: &Account, code: &str) -> R<()> {
        let code = codes::clean(code);
        let db = self.db();
        if me.beta {
            return Ok(());
        }
        let n = db.execute("UPDATE invites SET used_by = ?2, used_at = ?3 WHERE code = ?1 AND used_by IS NULL", params![code, me.user_id, now()])?;
        if n == 0 {
            return fail(404, "that invite doesn't work: it's used, or mistyped");
        }
        db.execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [&me.user_id])?;
        db::log(&db, &me.user_id, "beta", &me.handle, &code);
        Ok(())
    }

    // ---------- signing in on the web ----------

    /// A one-time link that signs a browser in as this player and opens
    /// `next`, one of the market's own pages. The game shows it as a QR code
    /// too, so a player on a controller can carry on on their phone.
    pub fn signin_link(&self, me: &Account, next: &str) -> R<String> {
        let next = local_path(next).unwrap_or("/me");
        let ticket = codes::token();
        let db = self.db();
        db.execute("DELETE FROM tickets WHERE expires < ?1", [now()])?;
        db.execute("INSERT INTO tickets (ticket, user_id, expires, next) VALUES (?1, ?2, ?3, ?4)", params![ticket, me.user_id, now() + 300, next])?;
        Ok(format!("{}/signin/{ticket}", self.cfg.public_url))
    }

    /// Uses a link: a new web session, and the page to open.
    pub fn use_ticket(&self, ticket: &str) -> R<(String, String)> {
        let db = self.db();
        let found: Option<(String, String)> = db.query_row("SELECT user_id, next FROM tickets WHERE ticket = ?1 AND expires >= ?2", params![ticket, now()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        db.execute("DELETE FROM tickets WHERE ticket = ?1", [ticket])?;
        let Some((user, next)) = found else { return fail(410, "that link has been used or has run out: open the market from the game again") };
        let session = codes::token();
        db.execute("INSERT INTO web_sessions (token, user_id, expires) VALUES (?1, ?2, ?3)", params![session, user, now() + 30 * 86400])?;
        Ok((session, next))
    }

    /// A maker's profile, from the web: the name everyone sees, a line about
    /// them and their block head. Once named here, the game's name stops
    /// changing it.
    pub fn update_profile(&self, me: &Account, name: &str, about: &str, avatar: Option<Avatar>) -> R<Account> {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(32).collect();
        // a younger player's profile has no line about them
        let about: String = if me.young { String::new() } else { about.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(280).collect() };
        if name.is_empty() {
            return fail(400, "your name can't be empty");
        }
        let hits: Vec<String> = self.words.find(&name).into_iter().chain(self.words.find(&about)).collect();
        if !hits.is_empty() {
            return fail(400, "your name or about has words the market doesn't allow: try others");
        }
        let avatar = avatar.map(|a| a.encode()).unwrap_or_else(|| me.avatar.clone());
        let db = self.db();
        if name != me.name || avatar != me.avatar {
            crate::limits::take(&db, me, crate::limits::Doing::Rename, "")?;
        }
        db.execute("UPDATE accounts SET name = ?2, about = ?3, avatar = ?4, named_on_web = 1 WHERE user_id = ?1", params![me.user_id, name, about, avatar])?;
        db::log(&db, &me.user_id, "profile", &me.handle, "");
        // Search finds creations by their maker's name too.
        db.execute("UPDATE search SET maker = ?2 WHERE code IN (SELECT code FROM creations WHERE owner = ?1)", params![me.user_id, format!("{} {}", name, me.handle)])?;
        Ok(db::account(&db, &me.user_id)?.expect("the account"))
    }

    pub fn web_account(&self, session: &str) -> Option<Account> {
        let db = self.db();
        let user: Option<String> = db.query_row("SELECT user_id FROM web_sessions WHERE token = ?1 AND expires >= ?2", params![session, now()], |r| r.get(0)).optional().ok().flatten();
        user.and_then(|u| db::account(&db, &u).ok().flatten()).filter(|a| !a.banned)
    }

    pub fn sign_out(&self, session: &str) {
        let _ = self.db().execute("DELETE FROM web_sessions WHERE token = ?1", [session]);
    }
}

/// The most a cover picture may weigh before it's shrunk.
const COVER_MOST: usize = 4 * 1024 * 1024;

/// A picture as a card's cover: a JPEG that fits 960 by 540.
pub fn cover_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|_| "it isn't a picture".to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| "it isn't a PNG, JPEG or WebP picture".to_string())?;
    if img.width() < 64 || img.height() < 64 {
        return Err("it's too small (at least 64 pixels each way)".into());
    }
    let img = if img.width() > 960 || img.height() > 540 { img.thumbnail(960, 540) } else { img };
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82);
    img.to_rgb8().write_with_encoder(enc).map_err(|e| format!("couldn't keep it: {e}"))?;
    Ok(out)
}

#[derive(Deserialize)]
pub struct ShareReq {
    #[serde(default)]
    pub code: Option<String>,
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub visibility: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub from: Option<Parent>,
    /// A picture for its card, as base64 of a PNG, JPEG or WebP.
    #[serde(default)]
    pub cover: Option<String>,
    /// Save a new version even when nothing changed since the last.
    #[serde(default)]
    pub force: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Suggestion {
    pub id: i64,
    pub creation: i64,
    pub from_creation: i64,
    pub from_version: i64,
    pub pull: i64,
    pub by_user: String,
    pub title: String,
    pub body: String,
    pub state: String,
    pub merged_version: Option<i64>,
    pub created: i64,
}

fn suggestion_row(r: &crate::sql::Row) -> crate::sql::Result<Suggestion> {
    Ok(Suggestion {
        id: r.get(0)?,
        creation: r.get(1)?,
        from_creation: r.get(2)?,
        from_version: r.get(3)?,
        pull: r.get(4)?,
        by_user: r.get(5)?,
        title: r.get(6)?,
        body: r.get(7)?,
        state: r.get(8)?,
        merged_version: r.get(9)?,
        created: r.get(10)?,
    })
}

/// A path on the market itself: `/me`, `/c/ABCD2345`. Never another site,
/// so a sign-in link can't be made to send anyone away.
pub fn local_path(p: &str) -> Option<&str> {
    let ok = p.starts_with('/') && !p.starts_with("//") && p.len() < 200 && p.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.@?=&#".contains(c));
    ok.then_some(p)
}

/// What a player sees when they try to remix and haven't changed anything.
pub const NOTHING_CHANGED: &str = "Change something first, then remix it";

/// True when `files` are the original's files, bar the fields of potluck.toml
/// that the remix itself rewrites (its name, maker, version and what it came
/// from). Such a copy isn't a remix, so nothing is made for it.
pub fn same_but_identity(original: &BTreeMap<String, String>, files: &BTreeMap<String, String>) -> bool {
    let strip = |t: &str| -> Option<toml::Table> {
        let mut t: toml::Table = t.parse().ok()?;
        for k in ["name", "by", "remix_of", "from", "version"] {
            t.remove(k);
        }
        Some(t)
    };
    if original.keys().ne(files.keys()) {
        return false;
    }
    original.iter().all(|(path, text)| {
        let other = &files[path];
        if text == other {
            return true;
        }
        path == "potluck.toml" && matches!((strip(text), strip(other)), (Some(a), Some(b)) if a == b)
    })
}

/// The fields of potluck.toml that say whose a creation is. A merged
/// suggestion brings the remix's; this puts the creation's own back, or
/// None when they already match.
pub fn keep_identity(old: &str, merged: &str) -> Option<String> {
    let before: toml::Table = old.parse().ok()?;
    let after: toml::Table = merged.parse().ok()?;
    let ours: toml_edit::DocumentMut = old.parse().ok()?;
    // Edit the merged file in place, so the rest of it keeps its order and layout.
    let mut doc: toml_edit::DocumentMut = merged.parse().ok()?;
    let mut changed = false;
    for key in ["name", "by", "remix_of", "from", "version"] {
        if before.get(key) == after.get(key) {
            continue;
        }
        changed = true;
        match ours.get(key) {
            Some(item) => {
                doc.insert(key, item.clone());
            }
            None => {
                doc.remove(key);
            }
        }
    }
    changed.then(|| doc.to_string())
}

/// One play of a creation, once a day for each player (or address), never
/// its maker's own.
fn count_play(db: &Connection, c: &Creation, who: Option<&Account>, anon: &str) -> R<usize> {
    if who.is_some_and(|w| w.user_id == c.owner) {
        return Ok(0);
    }
    let who_key = who.map(|w| w.user_id.clone()).unwrap_or_else(|| format!("anon:{anon}"));
    let day = now() / 86400;
    let added = db.execute("INSERT INTO plays (creation, who, day) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![c.id, who_key, day])?;
    if added > 0 {
        db.execute("UPDATE creations SET plays = plays + 1 WHERE id = ?1", [c.id])?;
    }
    Ok(added)
}
