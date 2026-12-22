//! The market's public read API, for pages that aren't the game: the
//! website's market pages are built from it every twelve hours.
//!
//! Everything here is anonymous and read-only, and shows only what a
//! moderator checked for all ages: nobody who asks can tell which player
//! is looking, and a visitor's age is unknown, so the answer is the one
//! that's fine for the youngest. There's no header or setting that turns
//! the filter off. Answers carry `Access-Control-Allow-Origin: *` (no
//! cookies are read or set) and a short `Cache-Control`, so Caddy or a CDN
//! can absorb a crowd. Lists page by id (`after`), so a crawl of every
//! creation costs the same at the end as at the start.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::Shared;
use crate::codes;
use crate::db::{self, Creation};
use crate::market::{App, Fail};
use crate::sql::params;

type R<T> = Result<T, Fail>;

/// Most a page of the list holds.
pub const PAGE_MAX: i64 = 100;
/// How long a takedown stays in `removed`: more than two refreshes of the website.
const REMOVED_DAYS: i64 = 3;
/// Mini games the game is offered at once.
const GAMES_MAX: i64 = 60;

/// What a creation must be to show here: listed, a version of it looked at
/// and checked for all ages (that one is what shows), and its maker neither banned nor younger.
const PUBLIC: &str = "c.listing = 'listed' AND a.banned = 0 AND a.young = 0 AND EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.all_ages = 1 AND v.state = 'ok')";

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/public/creations", get(creations))
        .route("/api/public/creations/{code}", get(creation))
        .route("/api/public/boards", get(boards))
        .route("/api/public/discover", get(discover))
        .route("/api/public/servers", get(servers))
        .route("/api/public/games", get(games))
        .route("/api/public/jams", get(jams))
        .route("/api/public/schedule", get(schedule))
        .route("/api/public/removed", get(removed))
}

/// An answer anyone's page may read and any cache may keep for a while.
fn open(v: Value, max_age: u32) -> Response {
    let mut r = Json(v).into_response();
    let h = r.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_str(&format!("public, max-age={max_age}")).unwrap_or(HeaderValue::from_static("no-cache")));
    r
}

fn failed(f: Fail) -> Response {
    let status = StatusCode::from_u16(f.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut r = (status, Json(json!({ "error": f.message }))).into_response();
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    r
}

/// What the public sees is the version that was checked (`Creation::checked`).
fn view(c: &Creation, files: Vec<Value>, from: Option<String>) -> Value {
    json!({
        "code": c.code, "pretty": codes::pretty(&c.code), "name": c.name, "kind": c.kind, "about": c.about,
        "by": c.maker, "handle": c.handle, "license": c.license, "version": c.latest,
        "genres": c.genres, "themes": c.themes, "players": c.players, "minutes": c.minutes,
        "stars": c.stars, "plays": c.plays, "remixes": c.remixes, "created": c.created, "updated": c.updated,
        "cover": !c.cover.is_empty(), "from": from, "files": files,
    })
}

impl App {
    /// A page of public creations in id order, and the id to ask after for the next.
    pub fn public_creations(&self, kind: &str, after: i64, limit: i64) -> R<(Vec<Value>, Option<i64>)> {
        let kind = if crate::checks::KINDS.contains(&kind) { kind } else { "" };
        let limit = limit.clamp(1, PAGE_MAX);
        let db = self.db();
        let list = db::creations_where(&db, &format!("WHERE {PUBLIC} AND c.id > ?1 AND (?2 = '' OR c.kind = ?2) ORDER BY c.id LIMIT ?3"), &[&after, &kind, &(limit + 1)])?;
        let more = list.len() as i64 > limit;
        let list: Vec<Creation> = list.into_iter().take(limit as usize).collect();
        let next = if more { list.last().map(|c| c.id) } else { None };
        let out = list.iter().map(|c| self.public_view(&db, c)).collect();
        Ok((out, next))
    }

    pub fn public_creation(&self, code: &str) -> R<Option<Value>> {
        let db = self.db();
        let list = db::creations_where(&db, &format!("WHERE {PUBLIC} AND c.code = ?1"), &[&codes::clean(code)])?;
        Ok(list.first().map(|c| self.public_view(&db, c)))
    }

    fn public_view(&self, db: &crate::sql::Connection, c: &Creation) -> Value {
        let c = &c.clone().checked();
        let files: Vec<Value> = db
            .prepare("SELECT path, size FROM files WHERE creation = ?1 AND n = ?2 ORDER BY path LIMIT 200")
            .and_then(|mut st| st.query_map(params![c.id, c.latest], |r| Ok(json!({ "path": r.get::<_, String>(0)?, "size": r.get::<_, i64>(1)? }))).map(|rows| rows.flatten().collect()))
            .unwrap_or_default();
        // a remix says what it came from, when that's public too
        let from = c.parent.and_then(|p| db::creation(db, p).ok().flatten()).filter(|p| p.listing == "listed").map(|p| p.code);
        view(c, files, from)
    }

    /// Mini games other players made, the most played first: what the
    /// game's Games screen offers beside the ones built in.
    pub fn public_games(&self) -> R<Vec<Value>> {
        let db = self.db();
        let list = db::creations_where(&db, &format!("WHERE {PUBLIC} AND c.minigame = 1 AND c.base IS NULL ORDER BY c.plays DESC, c.stars DESC, c.id LIMIT {GAMES_MAX}"), &[])?;
        Ok(list.into_iter().map(|c| c.checked()).map(|c| json!({ "code": c.code, "name": c.name, "about": c.about, "by": c.maker, "plays": c.plays, "stars": c.stars })).collect())
    }

    /// Codes taken down in the last few days: a page built before then should hide itself.
    /// A code counts when the log has touched it and it isn't public now.
    pub fn public_removed(&self) -> R<Vec<String>> {
        let db = self.db();
        let since = db::now() - REMOVED_DAYS * 86400;
        let mut st = db.prepare(&format!(
            "SELECT DISTINCT l.target FROM log l JOIN creations c ON c.code = l.target JOIN accounts a ON a.user_id = c.owner WHERE l.at >= ?1 AND NOT ({PUBLIC}) ORDER BY l.target LIMIT 2000"
        ))?;
        let list = st.query_map([since], |r| r.get::<_, String>(0))?.flatten().collect();
        Ok(list)
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ListQ {
    kind: String,
    after: i64,
    limit: i64,
}

async fn creations(State(app): State<Shared>, Query(q): Query<ListQ>) -> Response {
    let limit = if q.limit <= 0 { PAGE_MAX } else { q.limit };
    match app.public_creations(&q.kind, q.after.max(0), limit) {
        Ok((list, next)) => open(json!({ "creations": list, "next": next }), 60),
        Err(e) => failed(e),
    }
}

async fn creation(State(app): State<Shared>, Path(code): Path<String>) -> Response {
    match app.public_creation(&code) {
        Ok(Some(v)) => open(v, 60),
        Ok(None) => failed(Fail { status: 404, message: "no public creation has that code".into() }),
        Err(e) => failed(e),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct BoardQ {
    group: String,
}

/// The mini games other players share, and `hosted`: the ones the official
/// servers run right now, each with where to connect.
async fn games(State(app): State<Shared>) -> Response {
    let worlds = match crate::fleet::fleet(&app) {
        Ok(f) => f.official_worlds().await.unwrap_or_default(),
        Err(_) => vec![],
    };
    match app.public_games() {
        Ok(list) => open(json!({ "games": list, "hosted": hosted(&worlds, &app.cfg.official, true) }), 30),
        Err(e) => failed(e),
    }
}

/// The official worlds that are mini games, a pool's copies as one, only the
/// all-ages ones when `young`. `address` is where to connect and
/// `world` the name to ask for there: a copy that's up sends players on to
/// whichever copy takes them. With none up, the Lobby wakes one.
pub(crate) fn hosted(worlds: &[Value], lobby: &str, young: bool) -> Vec<Value> {
    let text = |w: &Value, k: &str| w[k].as_str().unwrap_or("").to_string();
    let mut pools: Vec<(String, Vec<&Value>)> = vec![];
    for w in worlds.iter().filter(|w| w["game"] == true && (!young || w["all_ages"] == true)) {
        let group = text(w, "group");
        let key = if group.is_empty() { text(w, "id") } else { group };
        match pools.iter_mut().find(|p| p.0 == key) {
            Some(p) => p.1.push(w),
            None => pools.push((key, vec![w])),
        }
    }
    pools
        .into_iter()
        .filter_map(|(key, copies)| {
            let door = copies.iter().filter(|w| w["state"] == "open").max_by_key(|w| w["players"].as_i64());
            let address = door.map(|w| text(w, "address")).filter(|a| a.contains("://")).unwrap_or_else(|| lobby.to_string());
            if address.is_empty() {
                return None;
            }
            let state = if door.is_some() { "open".to_string() } else { text(copies[0], "state") };
            let sum = |k: &str| copies.iter().filter_map(|w| w[k].as_i64()).sum::<i64>();
            let first = copies[0];
            Some(json!({
                "id": key, "name": first["name"], "about": first["about"], "code": first["plays_code"], "base": first["plays_base"],
                "all_ages": copies.iter().all(|w| w["all_ages"] == true),
                "state": state, "players": sum("players"), "max_players": sum("max"), "each": first["max"], "address": address, "world": key,
            }))
        })
        .collect()
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TabQ {
    tab: String,
}

/// The front page's rows, as anyone of any age may see them.
async fn discover(State(app): State<Shared>, Query(q): Query<TabQ>) -> Response {
    match app.discover(true, &q.tab, &crate::api::live(&app, true).await) {
        Ok(p) => open(json!(p), 60),
        Err(e) => failed(e),
    }
}

async fn boards(State(app): State<Shared>, Query(q): Query<BoardQ>) -> Response {
    let group = if q.group.is_empty() { "creations" } else { q.group.as_str() };
    match app.boards(group, true) {
        Ok(boards) => {
            let list: Vec<Value> = boards
                .iter()
                .map(|b| {
                    let rows: Vec<Value> = b.rows.iter().map(|r| json!({ "code": r.creation.code, "name": r.creation.name, "kind": r.creation.kind, "by": r.creation.maker, "value": r.value })).collect();
                    json!({ "key": b.key, "title": b.title, "unit": b.unit, "rows": rows })
                })
                .collect();
            open(json!({ "group": group, "boards": list }), 300)
        }
        Err(e) => failed(e),
    }
}

/// Servers players listed and the market's own fleet, as far as they're
/// checked for all ages. Official mini games and their addresses are in
/// `/api/public/games`.
async fn servers(State(app): State<Shared>) -> Response {
    let listed = match app.listed_servers() {
        Ok(l) => l,
        Err(e) => return failed(e),
    };
    let servers: Vec<Value> = listed
        .into_iter()
        .filter(|s| s.all_ages)
        .map(|s| json!({ "name": s.name, "about": s.about, "address": s.address, "players": s.players, "max_players": s.max_players, "join": s.join, "version": s.version }))
        .collect();
    let official: Vec<Value> = match crate::fleet::fleet(&app) {
        Ok(f) => f.official_worlds().await.unwrap_or_default(),
        Err(_) => vec![],
    }
    .into_iter()
    .filter(|w| w["all_ages"] == true && w["id"] != "lobby")
    .map(|w| json!({ "id": w["id"], "name": w["name"], "about": w["about"], "state": w["state"], "players": w["players"], "max_players": w["max"], "game": w["game"], "group": w["group"] }))
    .collect();
    open(json!({ "servers": servers, "official": official }), 60)
}

/// Which mini games are open and which open next. Mystery entries are
/// "???" with their time and hint (`schedule::public_schedule`).
async fn schedule(State(app): State<Shared>, Query(q): Query<ScheduleQ>) -> Response {
    let f = match crate::fleet::fleet(&app) {
        Ok(f) => f,
        // a market with no fleet has nothing planned
        Err(_) => return open(json!({ "now": crate::db::now(), "live": [], "upcoming": [] }), 60),
    };
    match f.public_schedule(q.days.unwrap_or(crate::schedule::DAYS)).await {
        Ok(v) => open(v, 60),
        Err(e) => failed(e),
    }
}

#[derive(Deserialize)]
struct ScheduleQ {
    days: Option<i64>,
}

async fn jams(State(app): State<Shared>) -> Response {
    let entry = |c: &Creation| json!({ "code": c.code, "name": c.name, "kind": c.kind, "by": c.maker });
    let jam = |j: &crate::jams::Jam| json!({ "slug": j.slug, "theme": j.theme, "about": j.about, "starts": j.starts, "ends": j.ends });
    let built = (|| -> R<Value> {
        let current = match app.current_jam()? {
            Some(j) => {
                let mut v = jam(&j);
                v["entries"] = json!(app.jam_entries(&j)?.iter().filter(|e| e.creation.listing == "listed" && e.creation.all_ages).map(|e| entry(&e.creation)).collect::<Vec<_>>());
                v
            }
            None => Value::Null,
        };
        let last = match app.jams()?.into_iter().find(|j| j.over()) {
            Some(j) => {
                let mut v = jam(&j);
                v["favorites"] = json!(app.favourites(&j)?.iter().filter(|e| e.creation.listing == "listed" && e.creation.all_ages).map(|e| entry(&e.creation)).collect::<Vec<_>>());
                v
            }
            None => Value::Null,
        };
        Ok(json!({ "current": current, "last": last }))
    })();
    match built {
        Ok(v) => open(v, 300),
        Err(e) => failed(e),
    }
}

async fn removed(State(app): State<Shared>) -> Response {
    match app.public_removed() {
        Ok(list) => open(json!({ "removed": list }), 60),
        Err(e) => failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A market over its own database, with no git hosting: the public API
    /// only reads what the index holds.
    fn market() -> (Arc<App>, std::path::PathBuf) {
        let run = codes::new_code()[..5].to_lowercase();
        let dir = std::env::temp_dir().join(format!("potluck-public-test-{run}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::default();
        cfg.data = dir.clone();
        cfg.store.kind = "folder".into();
        let http = reqwest::Client::new();
        let conn = db::open(&crate::testpg::database()).unwrap();
        let st = crate::store::Store::new(&cfg, http.clone()).unwrap();
        let git = crate::forgejo::Forgejo::new(&cfg.forgejo, http.clone());
        let ids = crate::identity::Identity::new(&cfg.nakama, true, http);
        let key = codes::signing_key(&dir).unwrap();
        let app = Arc::new(App::new(cfg, conn, git, st, ids, key, crate::checks::Words::parse(""), reqwest::Client::new()));
        (app, dir)
    }

    /// One creation, its newest version in `state` and `all_ages`, by a maker in the given shape.
    fn add(app: &App, code: &str, listing: &str, state: &str, all_ages: i64, banned: i64, young: i64) {
        let db = app.db();
        let user = format!("u-{code}");
        db.execute("INSERT INTO accounts (user_id, handle, name, created, banned, young) VALUES (?1, ?1, ?2, 0, ?3, ?4)", params![user, format!("Maker {code}"), banned, young]).unwrap();
        db.execute(
            "INSERT INTO creations (code, owner, slug, name, kind, about, visibility, listing, latest, created, updated) VALUES (?1, ?2, ?1, ?3, 'creature', 'a gentle one', 'everyone', ?4, 1, 100, 100)",
            params![code, user, format!("Creature {code}"), listing],
        )
        .unwrap();
        let id: i64 = db.query_row("SELECT id FROM creations WHERE code = ?1", [code], |r| r.get(0)).unwrap();
        db.execute("INSERT INTO versions (creation, n, git_commit, manifest, signature, size, checks, state, created, all_ages) VALUES (?1, 1, 'c', '{}', 's', 1, '[]', ?2, 100, ?3)", params![id, state, all_ages]).unwrap();
        db.execute("INSERT INTO files (creation, n, path, sha256, size) VALUES (?1, 1, 'main.luau', 'ab', 12)", params![id]).unwrap();
    }

    #[tokio::test]
    async fn only_whats_checked_for_all_ages_is_public() {
        let (app, dir) = market();
        add(&app, "AAAAAAA2", "listed", "ok", 1, 0, 0);
        add(&app, "BBBBBBB3", "listed", "ok", 0, 0, 0); // never looked at for all ages
        add(&app, "CCCCCCC4", "listed", "waiting", 1, 0, 0); // a new version waits for a person
        add(&app, "DDDDDDD5", "unlisted", "ok", 1, 0, 0); // by code only
        add(&app, "EEEEEEE6", "listed", "ok", 1, 1, 0); // a banned maker
        add(&app, "FFFFFFF7", "listed", "ok", 1, 0, 1); // a younger player's
        add(&app, "GGGGGGG8", "hidden", "ok", 1, 0, 0); // a moderator hid it
        add(&app, "HHHHHHH9", "listed", "ok", 1, 0, 0);

        let (list, next) = app.public_creations("", 0, 100).unwrap();
        let codes: Vec<&str> = list.iter().map(|c| c["code"].as_str().unwrap()).collect();
        assert_eq!(codes, ["AAAAAAA2", "HHHHHHH9"], "{list:?}");
        assert!(next.is_none());
        assert_eq!(list[0]["files"][0]["path"], "main.luau");
        assert_eq!(list[0]["by"], "Maker AAAAAAA2");

        // a list pages by id, so a crawl sees each creation once
        let (first, next) = app.public_creations("", 0, 1).unwrap();
        assert_eq!(first[0]["code"], "AAAAAAA2");
        let (second, next) = app.public_creations("", next.unwrap(), 1).unwrap();
        assert_eq!(second[0]["code"], "HHHHHHH9");
        assert!(next.is_none());
        assert!(app.public_creations("world", 0, 100).unwrap().0.is_empty(), "kinds filter");

        assert!(app.public_creation("AAAAAAA2").unwrap().is_some());
        for hidden in ["BBBBBBB3", "CCCCCCC4", "DDDDDDD5", "EEEEEEE6", "FFFFFFF7", "GGGGGGG8"] {
            assert!(app.public_creation(hidden).unwrap().is_none(), "{hidden} is not public");
        }

        // a takedown shows up in `removed` once the log has touched it
        db::log(&app.db(), "mod", "hide", "GGGGGGG8", "reports");
        db::log(&app.db(), "mod", "not_all_ages", "BBBBBBB3", "");
        db::log(&app.db(), "mod", "share", "AAAAAAA2", "still public: not removed");
        assert_eq!(app.public_removed().unwrap(), ["BBBBBBB3", "GGGGGGG8"]);

        // over HTTP: open to any page, cached, and nothing in the way of the filter
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let router = crate::router(app.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let res = reqwest::get(format!("{url}/api/public/creations?limit=1000")).await.unwrap();
        assert_eq!(res.headers()["access-control-allow-origin"], "*");
        assert!(res.headers()["cache-control"].to_str().unwrap().contains("max-age"));
        let body: Value = res.json().await.unwrap();
        assert_eq!(body["creations"].as_array().unwrap().len(), 2);
        let res = reqwest::get(format!("{url}/api/public/creations/BBBBBBB3")).await.unwrap();
        assert_eq!(res.status(), 404);
        let res = reqwest::get(format!("{url}/api/public/servers")).await.unwrap();
        assert_eq!(res.status(), 200);
        let sitemap = reqwest::get(format!("{url}/sitemap.xml")).await.unwrap().text().await.unwrap();
        assert!(sitemap.contains("/c/AAAAAAA2") && !sitemap.contains("BBBBBBB3"), "{sitemap}");
        let robots = reqwest::get(format!("{url}/robots.txt")).await.unwrap().text().await.unwrap();
        assert!(robots.contains("Sitemap:") && robots.contains("Disallow: /me"));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn viewer(app: &App, id: &str, young: i64) -> db::Account {
        let db = app.db();
        db.execute("INSERT INTO accounts (user_id, handle, name, created, young) VALUES (?1, ?1, ?1, 0, ?2)", params![id, young]).unwrap();
        db::account(&db, id).unwrap().unwrap()
    }

    #[tokio::test]
    async fn friends_see_what_friends_made() {
        let (app, dir) = market();
        add(&app, "AAAAAAA2", "listed", "ok", 1, 0, 0); // a friend's, checked for all ages
        add(&app, "BBBBBBB3", "unlisted", "ok", 0, 0, 0); // a friend's, by code, never checked
        add(&app, "CCCCCCC4", "hidden", "ok", 1, 0, 0); // a friend's, hidden by a moderator
        add(&app, "DDDDDDD5", "listed", "held", 1, 0, 0); // a friend's, held
        add(&app, "EEEEEEE6", "listed", "ok", 1, 0, 0); // not a friend's
        add(&app, "FFFFFFF7", "listed", "ok", 1, 1, 0); // a banned friend's
        let me = viewer(&app, "me", 0);
        let kid = viewer(&app, "kid", 1);
        for who in [&me.user_id, &kid.user_id] {
            for code in ["AAAAAAA2", "BBBBBBB3", "CCCCCCC4", "DDDDDDD5", "FFFFFFF7"] {
                crate::friends::befriend(&app.db(), who, &format!("u-{code}")).unwrap();
            }
        }
        let codes_of = |v: &[Value]| v.iter().map(|c| c["code"].as_str().unwrap().to_string()).collect::<Vec<_>>();

        let (list, more) = app.friends_creations(&me, "", "", 0, 40).unwrap();
        let got = codes_of(&list);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.contains(&"AAAAAAA2".to_string()) && got.contains(&"BBBBBBB3".to_string()), "{got:?}");
        assert!(!more);
        assert_eq!(list[0]["pretty"].as_str().unwrap().len(), 9);

        // a younger player sees only what was checked for all ages
        let (list, _) = app.friends_creations(&kid, "", "", 0, 40).unwrap();
        assert_eq!(codes_of(&list), ["AAAAAAA2"]);

        // filters: a friend, a kind, and a page at a time
        let (list, _) = app.friends_creations(&me, "", "u-BBBBBBB3", 0, 40).unwrap();
        assert_eq!(codes_of(&list), ["BBBBBBB3"]);
        assert!(app.friends_creations(&me, "world", "", 0, 40).unwrap().0.is_empty());
        let (first, more) = app.friends_creations(&me, "", "", 0, 1).unwrap();
        let (second, more2) = app.friends_creations(&me, "", "", 1, 1).unwrap();
        assert!(more && !more2);
        assert_ne!(codes_of(&first), codes_of(&second));

        // ending the friendship ends the list
        app.db().execute("DELETE FROM friends WHERE a = 'me' OR b = 'me'", params![]).unwrap();
        assert!(app.friends_creations(&me, "", "", 0, 40).unwrap().0.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod hosted_tests {
    use super::*;

    #[test]
    fn a_pool_is_one_game_with_an_address_to_join() {
        let copy = |id: &str, state: &str, players: i64| json!({ "id": id, "group": "wrangle", "name": "Wrangle Wars", "game": true, "all_ages": true, "state": state, "players": players, "max": 50, "address": format!("wss://pot.example.org/w/{id}"), "plays_base": "wrangle", "plays_code": "" });
        let worlds = [copy("wrangle-1", "open", 1), copy("wrangle-2", "open", 3), copy("wrangle-3", "asleep", 0), json!({ "id": "meadow", "game": false, "all_ages": true })];
        let v = hosted(&worlds, "wss://lobby.example.org", true);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0]["world"].as_str(), v[0]["players"].as_i64(), v[0]["address"].as_str()), (Some("wrangle"), Some(4), Some("wss://pot.example.org/w/wrangle-2")));
        // nobody up: the Lobby wakes a copy
        let v = hosted(&[copy("wrangle-3", "asleep", 0)], "wss://lobby.example.org", true);
        assert_eq!(v[0]["address"], "wss://lobby.example.org");
        // a game for 13 and up is there for everyone but younger players
        let mut older = copy("bedwars-1", "open", 0);
        older["all_ages"] = json!(false);
        older["group"] = json!("bedwars");
        assert!(hosted(&[older.clone()], "", true).is_empty());
        assert_eq!(hosted(&[older], "", false)[0]["world"], "bedwars");
    }
}
