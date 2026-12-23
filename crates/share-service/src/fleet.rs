//! The official fleet's registry (docs/multi-world-plan.md, sections 6, 11
//! and 12), kept in PostgreSQL: the nodes that run our worlds, which node
//! may run which world (its lease), what the console asked each node to do,
//! every world's backups (files in the store under `backups/`, never public)
//! and the metrics behind the console's graphs: per minute for 14 days,
//! per hour for two years, per day for good, and unique players counted by
//! a salted hash of their market handle, never the handle itself.
//!
//! Nodes call `/api/fleet/...` with `Authorization: Fleet <token>`; the
//! token is shown once when the node is added and kept only as a hash.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio_postgres::NoTls;

use crate::api::Shared;
use crate::db::now;
use crate::market::{fail, Fail, R};
use crate::store::is_hash;

/// Moves a staff member to a maker's new handle (`db::rename_handle`).
pub const RENAME_STAFF: &str = "UPDATE fleet_staff SET handle = ?2 WHERE lower(handle) = lower(?1)";

/// A node not heard from for this long is down, and so are its worlds.
pub const DOWN_AFTER: i64 = 90;
/// Minutes kept per minute, hours per hour.
pub const MINUTES_KEPT: i64 = 14 * 86400;
pub const HOURS_KEPT: i64 = 730 * 86400;
/// The largest file of a world's save the registry takes.
pub const MAX_FILE: usize = 512 * 1024 * 1024;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS fleet_nodes (
    name TEXT PRIMARY KEY,
    token_hash TEXT NOT NULL UNIQUE,
    region TEXT NOT NULL DEFAULT '',
    key TEXT NOT NULL DEFAULT '',
    address TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    protocol INT NOT NULL DEFAULT 0,
    capacity JSONB NOT NULL DEFAULT '{}',
    created BIGINT NOT NULL,
    last_seen BIGINT NOT NULL DEFAULT 0,
    retired BOOL NOT NULL DEFAULT false
);
CREATE TABLE IF NOT EXISTS fleet_worlds (
    id TEXT PRIMARY KEY,
    node TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'unknown',
    address TEXT NOT NULL DEFAULT '',
    max_players INT NOT NULL DEFAULT 0,
    all_ages BOOL NOT NULL DEFAULT false,
    mode TEXT NOT NULL DEFAULT '',
    status JSONB NOT NULL DEFAULT '{}',
    tbl TEXT NOT NULL DEFAULT '',
    players INT NOT NULL DEFAULT 0,
    seen BIGINT NOT NULL DEFAULT 0,
    removed BOOL NOT NULL DEFAULT false
);
CREATE TABLE IF NOT EXISTS fleet_actions (
    id BIGSERIAL PRIMARY KEY,
    node TEXT NOT NULL,
    kind TEXT NOT NULL,
    world TEXT NOT NULL DEFAULT '',
    text TEXT NOT NULL DEFAULT '',
    until_at BIGINT NOT NULL DEFAULT 0,
    tbl TEXT NOT NULL DEFAULT '',
    by_staff TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    sent BIGINT,
    done BIGINT,
    ok BOOL,
    answer TEXT
);
CREATE INDEX IF NOT EXISTS fleet_actions_waiting ON fleet_actions (node) WHERE sent IS NULL;
CREATE TABLE IF NOT EXISTS fleet_moves (
    world TEXT PRIMARY KEY,
    from_node TEXT NOT NULL,
    to_node TEXT NOT NULL,
    release_id BIGINT NOT NULL,
    released BIGINT,
    give_id BIGINT,
    created BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS fleet_templates (
    id TEXT NOT NULL,
    version INT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    tbl TEXT NOT NULL DEFAULT '',
    by_staff TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    PRIMARY KEY (id, version)
);
CREATE TABLE IF NOT EXISTS fleet_template_shares (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS fleet_files (
    sha TEXT PRIMARY KEY,
    size BIGINT NOT NULL,
    created BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS fleet_backups (
    id BIGSERIAL PRIMARY KEY,
    world TEXT NOT NULL,
    node TEXT NOT NULL,
    created BIGINT NOT NULL,
    files JSONB NOT NULL,
    bytes BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS fleet_backups_world ON fleet_backups (world, created);
CREATE TABLE IF NOT EXISTS metrics_minute (
    world TEXT NOT NULL, at BIGINT NOT NULL,
    players INT NOT NULL, avg_players REAL NOT NULL, humans INT NOT NULL, young INT NOT NULL,
    tick_ms REAL NOT NULL, tick_ms_max REAL NOT NULL, rss_mb REAL NOT NULL,
    bytes_per_second BIGINT NOT NULL, creatures INT NOT NULL,
    PRIMARY KEY (world, at)
);
CREATE TABLE IF NOT EXISTS metrics_hour (LIKE metrics_minute INCLUDING ALL);
CREATE TABLE IF NOT EXISTS metrics_day (LIKE metrics_minute INCLUDING ALL);
CREATE TABLE IF NOT EXISTS players_all (hash TEXT PRIMARY KEY, first_seen BIGINT NOT NULL, last_seen BIGINT NOT NULL);
CREATE TABLE IF NOT EXISTS players_day (day BIGINT NOT NULL, hash TEXT NOT NULL, PRIMARY KEY (day, hash));
CREATE TABLE IF NOT EXISTS fleet_staff (handle TEXT PRIMARY KEY, role TEXT NOT NULL, added BIGINT NOT NULL);
ALTER TABLE fleet_nodes ADD COLUMN IF NOT EXISTS revision TEXT NOT NULL DEFAULT '';
ALTER TABLE fleet_staff ADD COLUMN IF NOT EXISTS label TEXT NOT NULL DEFAULT '';
CREATE TABLE IF NOT EXISTS fleet_sessions (hash TEXT PRIMARY KEY, who TEXT NOT NULL, label TEXT NOT NULL, expires BIGINT NOT NULL);
CREATE TABLE IF NOT EXISTS fleet_audit (id BIGSERIAL PRIMARY KEY, at BIGINT NOT NULL, staff TEXT NOT NULL, what TEXT NOT NULL, detail TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS fleet_confirms (token TEXT PRIMARY KEY, staff TEXT NOT NULL, plan JSONB NOT NULL, created BIGINT NOT NULL);
CREATE TABLE IF NOT EXISTS fleet_maintenance (
    id BIGSERIAL PRIMARY KEY, world TEXT NOT NULL DEFAULT '', starts BIGINT NOT NULL, ends BIGINT NOT NULL,
    note TEXT NOT NULL DEFAULT '', warned BOOL NOT NULL DEFAULT false, begun BOOL NOT NULL DEFAULT false,
    cancelled BOOL NOT NULL DEFAULT false, by_staff TEXT NOT NULL DEFAULT '', created BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS fleet_schedule (
    id BIGSERIAL PRIMARY KEY, kind TEXT NOT NULL, games JSONB NOT NULL, starts BIGINT NOT NULL, ends BIGINT NOT NULL DEFAULT 0,
    every_secs BIGINT NOT NULL DEFAULT 0, live INT NOT NULL DEFAULT 1, mystery BOOL NOT NULL DEFAULT false,
    title TEXT NOT NULL DEFAULT '', hint TEXT NOT NULL DEFAULT '', cancelled BOOL NOT NULL DEFAULT false,
    by_staff TEXT NOT NULL DEFAULT '', created BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS fleet_games (
    game TEXT PRIMARY KEY, mode TEXT NOT NULL DEFAULT 'schedule', applied TEXT NOT NULL DEFAULT '', since BIGINT NOT NULL DEFAULT 0,
    warned BIGINT NOT NULL DEFAULT 0, asserted BIGINT NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS fleet_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS fleet_game_defs (
    id TEXT NOT NULL, version INT NOT NULL, name TEXT NOT NULL DEFAULT '', tbl TEXT NOT NULL DEFAULT '',
    by_staff TEXT NOT NULL DEFAULT '', created BIGINT NOT NULL, PRIMARY KEY (id, version)
);
CREATE TABLE IF NOT EXISTS fleet_deploys (
    id BIGSERIAL PRIMARY KEY, game TEXT NOT NULL, node TEXT NOT NULL, version INT NOT NULL DEFAULT 0, at BIGINT NOT NULL,
    state TEXT NOT NULL DEFAULT 'planned', note TEXT NOT NULL DEFAULT '', action BIGINT NOT NULL DEFAULT 0,
    cancelled BOOL NOT NULL DEFAULT false, by_staff TEXT NOT NULL DEFAULT '', created BIGINT NOT NULL
);
"#;

/// The registry: a pool of connections and the salt for counting players.
pub struct Fleet {
    pub pool: Pool,
    salt: Vec<u8>,
    /// Told when a node should hear something at once (`arcade.rs`).
    pub news: tokio::sync::Notify,
}

impl From<tokio_postgres::Error> for Fail {
    fn from(e: tokio_postgres::Error) -> Fail {
        Fail { status: 500, message: format!("the fleet's database: {e}") }
    }
}

impl From<deadpool_postgres::PoolError> for Fail {
    fn from(e: deadpool_postgres::PoolError) -> Fail {
        Fail { status: 503, message: format!("the fleet's database isn't answering: {e}") }
    }
}

pub fn sha256_hex(b: &[u8]) -> String {
    let d = Sha256::digest(b);
    d.iter().map(|x| format!("{x:02x}")).collect()
}

/// A random token, hex.
pub fn new_token(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("random bytes");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Fleet {
    /// Connects, makes the tables and reads (or makes) the salt in `data`.
    pub async fn open(conn: &str, data: &std::path::Path) -> Result<Fleet, String> {
        let pg: tokio_postgres::Config = conn.parse().map_err(|e| format!("postgres = {conn:?}: {e}"))?;
        let mgr = Manager::from_config(pg, NoTls, ManagerConfig { recycling_method: RecyclingMethod::Fast });
        let pool = Pool::builder(mgr).max_size(12).build().map_err(|e| e.to_string())?;
        let c = pool.get().await.map_err(|e| format!("couldn't reach PostgreSQL: {e}"))?;
        for tables in [SCHEMA, crate::arcade::SCHEMA] {
            c.batch_execute(tables).await.map_err(|e| format!("couldn't make the fleet's tables: {e}"))?;
        }
        drop(c);
        let path = data.join("fleet-salt");
        let salt = match std::fs::read_to_string(&path) {
            Ok(s) if s.trim().len() >= 32 => s.trim().as_bytes().to_vec(),
            _ => {
                let s = new_token(32);
                std::fs::write(&path, &s).map_err(|e| format!("couldn't write {}: {e}", path.display()))?;
                s.into_bytes()
            }
        };
        Ok(Fleet { pool, salt, news: Default::default() })
    }

    /// A player's market handle as the fleet counts it: never the handle.
    pub fn player_hash(&self, handle: &str) -> String {
        let mut h = Sha256::new();
        h.update(&self.salt);
        h.update(handle.trim().trim_start_matches('@').to_lowercase().as_bytes());
        h.finalize().iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Adds a node; its token is returned once.
    pub async fn add_node(&self, name: &str) -> R<String> {
        let name = name.trim();
        if name.is_empty() || name.len() > 64 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') {
            return fail(400, "a node's name is letters, digits, dots and dashes");
        }
        let token = new_token(24);
        let c = self.pool.get().await?;
        let n = c
            .execute(
                "INSERT INTO fleet_nodes (name, token_hash, created) VALUES ($1, $2, $3)
                 ON CONFLICT (name) DO UPDATE SET token_hash = EXCLUDED.token_hash, retired = false",
                &[&name, &sha256_hex(token.as_bytes()), &now()],
            )
            .await?;
        if n == 0 {
            return fail(409, "couldn't add that node");
        }
        Ok(token)
    }

    /// The node a token belongs to.
    pub async fn node_of(&self, h: &HeaderMap) -> R<String> {
        let token = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Fleet ")).map(|s| s.trim()).unwrap_or("");
        if token.is_empty() {
            return fail(401, "a node sends Authorization: Fleet <token>");
        }
        let c = self.pool.get().await?;
        match c.query_opt("SELECT name FROM fleet_nodes WHERE token_hash = $1 AND NOT retired", &[&sha256_hex(token.as_bytes())]).await? {
            Some(r) => Ok(r.get(0)),
            None => fail(401, "that fleet token isn't known (or its node was retired)"),
        }
    }

    /// Queues something for a world's node, or every node when `world` is
    /// empty or names a group. Returns the actions' ids.
    pub async fn queue(&self, kind: &str, world: &str, text: &str, until: i64, tbl: &str, by: &str) -> R<Vec<i64>> {
        let c = self.pool.get().await?;
        let nodes: Vec<String> = match c.query_opt("SELECT node FROM fleet_worlds WHERE id = $1 AND NOT removed", &[&world]).await? {
            Some(r) => vec![r.get(0)],
            None if world.is_empty() || matches!(kind, "broadcast" | "maintenance" | "kick") => {
                c.query("SELECT name FROM fleet_nodes WHERE NOT retired", &[]).await?.iter().map(|r| r.get(0)).collect()
            }
            None => return fail(404, format!("the fleet has no world {world:?}")),
        };
        let mut ids = vec![];
        for n in nodes {
            let r = c
                .query_one(
                    "INSERT INTO fleet_actions (node, kind, world, text, until_at, tbl, by_staff, created) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
                    &[&n, &kind, &world, &text, &until, &tbl, &by, &now()],
                )
                .await?;
            ids.push(r.get(0));
        }
        self.nudge();
        Ok(ids)
    }

    /// Whether any world, forgotten ones too, has had this id: its backups
    /// and maybe its save are still about.
    pub async fn world_id_used(&self, id: &str) -> R<bool> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT 1 FROM fleet_worlds WHERE id = $1 UNION ALL SELECT 1 FROM fleet_backups WHERE world = $1 LIMIT 1", &[&id]).await?.is_some())
    }

    /// A new world for a node: it's in the registry at once, so the node
    /// holds its lease, and the node is asked to make it.
    pub async fn create_world(&self, node: &str, id: &str, tbl: &str, by: &str) -> R<()> {
        if self.world_id_used(id).await? {
            return fail(409, "a world has had that id already");
        }
        let name = toml::from_str::<toml::Table>(tbl).ok().and_then(|t| t.get("name").and_then(|n| n.as_str()).map(|s| s.to_string())).unwrap_or_else(|| id.to_string());
        let c = self.pool.get().await?;
        let n = c.execute("INSERT INTO fleet_worlds (id, node, name, state, tbl, seen) SELECT $1, name, $3, 'waking', $4, $5 FROM fleet_nodes WHERE name = $2 AND NOT retired", &[&id, &node, &name, &tbl, &now()]).await?;
        if n == 0 {
            return fail(404, "no such node");
        }
        drop(c);
        self.queue("create", id, "", 0, tbl, by).await?;
        Ok(())
    }

    /// Starts moving a world to another node: the old node saves and stops
    /// it, backs it up, and then the new node is given it (`advance`).
    pub async fn start_move(&self, world: &str, to: &str, by: &str) -> R<()> {
        let c = self.pool.get().await?;
        let Some(r) = c.query_opt("SELECT node FROM fleet_worlds WHERE id = $1 AND NOT removed", &[&world]).await? else {
            return fail(404, "no such world");
        };
        let from: String = r.get(0);
        if from == to {
            return fail(400, "it's on that node already");
        }
        if c.query_opt("SELECT 1 FROM fleet_nodes WHERE name = $1 AND NOT retired", &[&to]).await?.is_none() {
            return fail(404, "no such node");
        }
        if c.query_opt("SELECT 1 FROM fleet_moves WHERE world = $1 AND give_id IS NULL", &[&world]).await?.is_some() {
            return fail(409, "it's moving already");
        }
        drop(c);
        let id = self.queue("release", world, "", 0, "", by).await?[0];
        let c = self.pool.get().await?;
        c.execute(
            "INSERT INTO fleet_moves (world, from_node, to_node, release_id, created) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (world) DO UPDATE SET from_node = EXCLUDED.from_node, to_node = EXCLUDED.to_node, release_id = EXCLUDED.release_id, released = NULL, give_id = NULL, created = EXCLUDED.created",
            &[&world, &from, &to, &id, &now()],
        )
        .await?;
        Ok(())
    }

    /// Moves whose old node has let go and backed the world up since: the
    /// new node is given it, with the lease.
    pub async fn advance_moves(&self) -> R<usize> {
        let c = self.pool.get().await?;
        let rows = c
            .query(
                "SELECT m.world, m.to_node, w.tbl FROM fleet_moves m JOIN fleet_worlds w ON w.id = m.world
                 WHERE m.give_id IS NULL AND m.released IS NOT NULL
                 AND EXISTS (SELECT 1 FROM fleet_backups b WHERE b.world = m.world AND b.created >= m.released)",
                &[],
            )
            .await?;
        let mut n = 0;
        for r in rows {
            let (world, to, tbl): (String, String, String) = (r.get(0), r.get(1), r.get(2));
            let id: i64 = c
                .query_one(
                    "INSERT INTO fleet_actions (node, kind, world, tbl, by_staff, created) VALUES ($1,'give',$2,$3,'fleet',$4) RETURNING id",
                    &[&to, &world, &tbl, &now()],
                )
                .await?
                .get(0);
            c.execute("UPDATE fleet_moves SET give_id = $2 WHERE world = $1", &[&world, &id]).await?;
            c.execute("UPDATE fleet_worlds SET node = $2, state = 'waking' WHERE id = $1", &[&world, &to]).await?;
            n += 1;
        }
        Ok(n)
    }

    /// One heartbeat from a node.
    pub async fn heartbeat(&self, node: &str, b: &Beat) -> R<Value> {
        let t = now();
        let c = self.pool.get().await?;
        c.execute(
            "UPDATE fleet_nodes SET region = $2, key = $3, address = $4, version = $5, protocol = $6, capacity = $7, last_seen = $8, revision = $9 WHERE name = $1",
            &[&node, &b.region, &b.key, &b.address, &b.version, &(b.protocol as i32), &b.capacity, &t, &b.revision],
        )
        .await?;
        for d in &b.done {
            let id = d.id as i64;
            let r = c.query_opt("UPDATE fleet_actions SET done = $3, ok = $4, answer = $5 WHERE id = $1 AND node = $2 RETURNING kind, world", &[&id, &node, &t, &d.ok, &d.text]).await?;
            if let Some(r) = r {
                let kind: String = r.get(0);
                // a world the node couldn't make comes off the list again
                if kind == "create" && !d.ok {
                    c.execute("DELETE FROM fleet_worlds WHERE id = $1 AND node = $2 AND address = ''", &[&r.get::<_, String>(1), &node]).await?;
                }
                if kind == "release" && d.ok {
                    c.execute("UPDATE fleet_moves SET released = $2 WHERE release_id = $1", &[&id, &t]).await?;
                }
            }
        }
        let minute = t / 60 * 60;
        let before: std::collections::HashMap<String, i64> = c.query("SELECT id, seen FROM fleet_worlds WHERE node = $1", &[&node]).await?.iter().map(|r| (r.get(0), r.get(1))).collect();
        for w in &b.worlds {
            let mut status = w.status.clone();
            if let Some(o) = status.as_object_mut() {
                o.insert("draining".into(), w.draining.into());
                if !w.over.is_empty() {
                    o.insert("over".into(), w.over.clone().into());
                }
            }
            let s = &status;
            let players = s["players"].as_i64().unwrap_or(0) as i32;
            let max = w.max as i32;
            // the first node to report a world holds its lease; only the holder updates it
            let held = c
                .query_opt(
                    "INSERT INTO fleet_worlds (id, node, name, state, address, max_players, all_ages, mode, status, tbl, players, seen)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
                     ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, state = EXCLUDED.state, address = EXCLUDED.address,
                       max_players = EXCLUDED.max_players, all_ages = EXCLUDED.all_ages, mode = EXCLUDED.mode, status = EXCLUDED.status,
                       tbl = CASE WHEN EXCLUDED.tbl = '' THEN fleet_worlds.tbl ELSE EXCLUDED.tbl END,
                       players = EXCLUDED.players, seen = EXCLUDED.seen, removed = false
                     WHERE fleet_worlds.node = EXCLUDED.node
                     RETURNING id",
                    &[&w.id, &node, &w.name, &w.state, &w.address, &max, &w.all_ages, &w.mode, &status, &w.table, &players, &t],
                )
                .await?
                .is_some();
            if !held {
                // running here but leased to another node: it stops here
                if matches!(w.state.as_str(), "open" | "full" | "waking" | "maintenance") {
                    let waiting = c.query_opt("SELECT 1 FROM fleet_actions WHERE node = $1 AND world = $2 AND kind = 'stop' AND done IS NULL", &[&node, &w.id]).await?;
                    if waiting.is_none() {
                        c.execute(
                            "INSERT INTO fleet_actions (node, kind, world, text, by_staff, created) VALUES ($1,'stop',$2,'it runs on another node',$3,$4)",
                            &[&node, &w.id, &"fleet", &t],
                        )
                        .await?;
                    }
                }
                continue;
            }
            let f = |k: &str| s[k].as_f64().unwrap_or(0.0);
            c.execute(
                "INSERT INTO metrics_minute (world, at, players, avg_players, humans, young, tick_ms, tick_ms_max, rss_mb, bytes_per_second, creatures)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
                 ON CONFLICT (world, at) DO UPDATE SET players = GREATEST(metrics_minute.players, EXCLUDED.players),
                   avg_players = (metrics_minute.avg_players + EXCLUDED.avg_players) / 2,
                   humans = GREATEST(metrics_minute.humans, EXCLUDED.humans), young = GREATEST(metrics_minute.young, EXCLUDED.young),
                   tick_ms = (metrics_minute.tick_ms + EXCLUDED.tick_ms) / 2, tick_ms_max = GREATEST(metrics_minute.tick_ms_max, EXCLUDED.tick_ms_max),
                   rss_mb = GREATEST(metrics_minute.rss_mb, EXCLUDED.rss_mb), bytes_per_second = GREATEST(metrics_minute.bytes_per_second, EXCLUDED.bytes_per_second),
                   creatures = GREATEST(metrics_minute.creatures, EXCLUDED.creatures)",
                &[
                    &w.id,
                    &minute,
                    &players,
                    &(players as f32),
                    &(f("humans") as i32),
                    &(f("young") as i32),
                    &(f("tick_ms") as f32),
                    &(f("tick_ms_max") as f32),
                    &(f("rss_mb") as f32),
                    &(f("bytes_per_second") as i64),
                    &(f("creatures") as i32),
                ],
            )
            .await?;
            // how long each signed-in player played, since the last heartbeat:
            // what counts for thumbs and standing, as it can't be made up
            let handles: Vec<String> = s["handles"].as_array().into_iter().flatten().filter_map(|h| h.as_str()).map(|h| h.to_string()).collect();
            let secs = (t - before.get(&w.id).copied().unwrap_or(t)).clamp(0, 60);
            if !handles.is_empty() && secs > 0 {
                if let Err(e) = self.measure(&c, &handles, crate::discover::plays(&w.table), secs, t).await {
                    eprintln!("potluck-share: measuring play in {}: {e}", w.id);
                }
            }
            let day = t / 86400 * 86400;
            for handle in s["handles"].as_array().into_iter().flatten().filter_map(|h| h.as_str()) {
                let hash = self.player_hash(handle);
                c.execute("INSERT INTO players_all (hash, first_seen, last_seen) VALUES ($1,$2,$2) ON CONFLICT (hash) DO UPDATE SET last_seen = EXCLUDED.last_seen", &[&hash, &t]).await?;
                c.execute("INSERT INTO players_day (day, hash) VALUES ($1,$2) ON CONFLICT DO NOTHING", &[&day, &hash]).await?;
            }
        }
        drop(c);
        self.advance_moves().await?;
        let c = self.pool.get().await?;
        let actions: Vec<Value> = c
            .query(
                "UPDATE fleet_actions SET sent = $2 WHERE node = $1 AND sent IS NULL RETURNING id, kind, world, text, until_at, tbl",
                &[&node, &t],
            )
            .await?
            .iter()
            .map(|r| {
                json!({ "id": r.get::<_, i64>(0), "kind": r.get::<_, String>(1), "world": r.get::<_, String>(2), "text": r.get::<_, String>(3),
                        "until": r.get::<_, i64>(4), "table": r.get::<_, String>(5) })
            })
            .collect();
        let leases: Vec<String> = c.query("SELECT id FROM fleet_worlds WHERE node = $1 AND NOT removed ORDER BY id", &[&node]).await?.iter().map(|r| r.get(0)).collect();
        let keys: Vec<String> = c.query("SELECT key FROM fleet_nodes WHERE NOT retired AND key <> ''", &[]).await?.iter().map(|r| r.get(0)).collect();
        drop(c);
        let portals = self.portals(Some(node)).await?;
        Ok(json!({ "actions": actions, "leases": leases, "portals": portals, "keys": keys }))
    }

    /// Adds a few seconds' play to everyone in a world, and to the game it
    /// plays; now and then, notes who's playing together, so they can ask to
    /// be friends.
    async fn measure(&self, c: &tokio_postgres::Client, handles: &[String], game: Option<String>, secs: i64, t: i64) -> Result<(), tokio_postgres::Error> {
        c.execute("UPDATE accounts SET measured = measured + $1 WHERE handle = ANY($2)", &[&secs, &handles]).await?;
        if let Some(g) = &game {
            c.execute(
                "INSERT INTO play_time (game, who, day, seconds) SELECT $1, user_id, $2, $3 FROM accounts WHERE handle = ANY($4)
                 ON CONFLICT (game, who, day) DO UPDATE SET seconds = LEAST(play_time.seconds + EXCLUDED.seconds, $5)",
                &[g, &(t / 86400), &secs, &handles, &crate::discover::DAY_MOST],
            )
            .await?;
        }
        if (2..=40).contains(&handles.len()) && t % 300 < secs {
            c.execute(
                "INSERT INTO played_with (a, b, at) SELECT x.user_id, y.user_id, $1 FROM accounts x, accounts y WHERE x.handle = ANY($2) AND y.handle = ANY($2) AND x.user_id <> y.user_id
                 ON CONFLICT (a, b) DO UPDATE SET at = EXCLUDED.at",
                &[&t, &handles],
            )
            .await?;
        }
        Ok(())
    }

    /// Every world of the fleet as a portal (`crate::portals::Portal` in
    /// the game), leaving out `except`'s own and the Lobby.
    pub async fn portals(&self, except: Option<&str>) -> R<Vec<Value>> {
        self.worlds_as_portals(except, false).await
    }

    /// Every world of the fleet that players may be shown, the Lobby too
    /// when it's one of them: the market's Servers page.
    pub async fn official_worlds(&self) -> R<Vec<Value>> {
        let mut v = self.worlds_as_portals(None, true).await?;
        v.retain(|w| w["hidden"] != true);
        v.sort_by_key(|w| w["id"] != "lobby");
        Ok(v)
    }

    async fn worlds_as_portals(&self, except: Option<&str>, lobby: bool) -> R<Vec<Value>> {
        let t = now();
        let c = self.pool.get().await?;
        let closed = self.closed_games().await?;
        let rows = c
            .query(
                "SELECT w.id, w.name, w.state, w.address, w.players, w.max_players, w.mode, w.all_ages, w.tbl, w.seen, n.protocol, n.last_seen, COALESCE((w.status->>'humans')::INT, -1)
                 FROM fleet_worlds w JOIN fleet_nodes n ON n.name = w.node
                 WHERE NOT w.removed AND NOT n.retired AND ($1::TEXT IS NULL OR w.node <> $1) AND ($2 OR w.id <> 'lobby') AND w.address <> ''
                 ORDER BY w.id",
                &[&except, &lobby],
            )
            .await?;
        Ok(rows
            .iter()
            .filter(|r| {
                // a game the schedule closed has no gate and no row, and
                // players' games are found in Discover (`arcade_pools`)
                let t_: toml::Table = toml::from_str(&r.get::<_, String>(8)).unwrap_or_default();
                if t_.get("arcade").and_then(|v| v.as_bool()) == Some(true) {
                    return false;
                }
                let group = t_.get("group").and_then(|v| v.as_str()).unwrap_or("");
                !closed.contains(if group.is_empty() { r.get::<_, &str>(0) } else { group })
            })
            .map(|r| {
                let tbl: String = r.get(8);
                let t_: toml::Table = toml::from_str(&tbl).unwrap_or_default();
                let s = |k: &str| t_.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let seen: i64 = r.get(9);
                let node_seen: i64 = r.get(11);
                let mut state: String = r.get(2);
                if t - seen.max(0) > DOWN_AFTER || t - node_seen > DOWN_AFTER {
                    state = "down".into();
                }
                let address: String = r.get(3);
                // what it plays: a creation from the market, or a base game
                let code = s("game");
                let base = ["base_only"].iter().find_map(|k| t_.get(*k).and_then(|v| v.as_array())).and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let base = if base.is_empty() && code.is_empty() && crate::games::BASE_GAMES.contains(&s("group").as_str()) { s("group") } else { base };
                json!({
                    "plays_code": code.split('@').next().unwrap_or(""), "plays_base": base,
                    "id": r.get::<_, String>(0), "name": r.get::<_, String>(1), "about": s("about"),
                    "to": { "remote": address }, "address": address, "state": state,
                    "players": r.get::<_, i32>(4).max(0), "max": r.get::<_, i32>(5).max(0), "mode": r.get::<_, String>(6),
                    // a node's own default when its settings don't say
                    "danger": if s("danger").is_empty() { "gentle".to_string() } else { s("danger") },
                    "all_ages": r.get::<_, bool>(7), "order": t_.get("order").and_then(|v| v.as_integer()).unwrap_or(0),
                    "colour": s("color"), "hidden": t_.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false), "lobby": false, // spelling-ok: Portal's field
                    "trust": "", "group": s("group"),
                    // a mini game: a copy in a pool, or a world whose table says `game = true`
                    "game": !s("group").is_empty() || t_.get("game").and_then(|v| v.as_bool()).unwrap_or(false),
                    "protocol": r.get::<_, i32>(10).max(0),
                    // players who aren't AI players, -1 when the node hasn't said
                    "humans": r.get::<_, i32>(12),
                })
            })
            .collect())
    }

    /// Rolls minutes into hours and hours into days, and lets old ones go.
    pub async fn roll_up(&self) -> R<()> {
        let t = now();
        let c = self.pool.get().await?;
        let cols = "players, avg_players, humans, young, tick_ms, tick_ms_max, rss_mb, bytes_per_second, creatures";
        let agg = "MAX(players), AVG(avg_players)::REAL, MAX(humans), MAX(young), AVG(tick_ms)::REAL, MAX(tick_ms_max), MAX(rss_mb), MAX(bytes_per_second), MAX(creatures)";
        let set = "players = EXCLUDED.players, avg_players = EXCLUDED.avg_players, humans = EXCLUDED.humans, young = EXCLUDED.young, tick_ms = EXCLUDED.tick_ms, tick_ms_max = EXCLUDED.tick_ms_max, rss_mb = EXCLUDED.rss_mb, bytes_per_second = EXCLUDED.bytes_per_second, creatures = EXCLUDED.creatures";
        let hour_from = t / 3600 * 3600 - 2 * 3600;
        c.execute(
            &format!("INSERT INTO metrics_hour (world, at, {cols}) SELECT world, at / 3600 * 3600, {agg} FROM metrics_minute WHERE at >= $1 GROUP BY world, at / 3600 * 3600 ON CONFLICT (world, at) DO UPDATE SET {set}"),
            &[&hour_from],
        )
        .await?;
        let day_from = t / 86400 * 86400 - 2 * 86400;
        c.execute(
            &format!("INSERT INTO metrics_day (world, at, {cols}) SELECT world, at / 86400 * 86400, {agg} FROM metrics_hour WHERE at >= $1 GROUP BY world, at / 86400 * 86400 ON CONFLICT (world, at) DO UPDATE SET {set}"),
            &[&day_from],
        )
        .await?;
        c.execute("DELETE FROM metrics_minute WHERE at < $1", &[&(t - MINUTES_KEPT)]).await?;
        c.execute("DELETE FROM metrics_hour WHERE at < $1", &[&(t - HOURS_KEPT)]).await?;
        c.execute("DELETE FROM players_day WHERE day < $1", &[&(t - HOURS_KEPT)]).await?;
        c.execute("DELETE FROM fleet_confirms WHERE created < $1", &[&(t - 3600)]).await?;
        c.execute("DELETE FROM fleet_sessions WHERE expires < $1", &[&t]).await?;
        Ok(())
    }

    /// Lets old backups go: every one from the last day, the newest of each
    /// hour for a week, of each day for 30 days, and always a world's newest.
    /// Returns the files no backup names any more (to take from the store).
    pub async fn thin_backups(&self) -> R<Vec<String>> {
        let t = now();
        let c = self.pool.get().await?;
        let rows = c.query("SELECT id, world, created FROM fleet_backups ORDER BY world, created DESC", &[]).await?;
        let mut drop_ids: Vec<i64> = vec![];
        let mut by_world: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
        for r in rows {
            by_world.entry(r.get(1)).or_default().push((r.get(0), r.get(2)));
        }
        for list in by_world.values() {
            drop_ids.extend(thin(list, t));
        }
        if !drop_ids.is_empty() {
            c.execute("DELETE FROM fleet_backups WHERE id = ANY($1)", &[&drop_ids]).await?;
        }
        let gone: Vec<String> = c
            .query(
                "DELETE FROM fleet_files f WHERE f.created < $1 AND NOT EXISTS (
                   SELECT 1 FROM fleet_backups b, jsonb_array_elements(b.files) e WHERE e->>'sha256' = f.sha) RETURNING sha",
                &[&(t - 3600)],
            )
            .await?
            .iter()
            .map(|r| r.get(0))
            .collect();
        Ok(gone)
    }

    /// Maintenance on the calendar: a word to players ten minutes before,
    /// then the worlds close until it ends.
    pub async fn run_calendar(&self) -> R<()> {
        let t = now();
        let c = self.pool.get().await?;
        let rows = c
            .query("SELECT id, world, starts, ends, note, warned, begun FROM fleet_maintenance WHERE NOT cancelled AND ends > $1 AND NOT begun", &[&t])
            .await?;
        drop(c);
        for r in rows {
            let (id, world, starts, ends, note, warned): (i64, String, i64, i64, String, bool) = (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5));
            if starts <= t {
                self.queue("maintenance", &world, &note, ends, "", "calendar").await?;
                self.pool.get().await?.execute("UPDATE fleet_maintenance SET begun = true, warned = true WHERE id = $1", &[&id]).await?;
            } else if !warned && starts - t <= 600 {
                let mins = ((starts - t) + 59) / 60;
                let text = if note.is_empty() {
                    format!("The server closes for maintenance in {mins} minutes.")
                } else {
                    format!("The server closes for maintenance in {mins} minutes: {note}")
                };
                self.queue("broadcast", &world, &text, 0, "", "calendar").await?;
                self.pool.get().await?.execute("UPDATE fleet_maintenance SET warned = true WHERE id = $1", &[&id]).await?;
            }
        }
        Ok(())
    }

    pub async fn role(&self, handle: &str) -> R<Option<Role>> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT role FROM fleet_staff WHERE lower(handle) = lower($1)", &[&handle]).await?.and_then(|r| Role::read(&r.get::<_, String>(0))))
    }

    pub async fn set_staff(&self, handle: &str, role: Option<Role>) -> R<()> {
        let c = self.pool.get().await?;
        let handle = handle.trim().trim_start_matches('@');
        match role {
            Some(r) => c.execute("INSERT INTO fleet_staff (handle, role, added) VALUES ($1,$2,$3) ON CONFLICT (handle) DO UPDATE SET role = EXCLUDED.role", &[&handle, &r.word(), &now()]).await?,
            None => c.execute("DELETE FROM fleet_staff WHERE lower(handle) = lower($1)", &[&handle]).await?,
        };
        Ok(())
    }

    /// A GitHub account on the staff, kept by its numeric id (`github:ID`),
    /// which a renamed or re-registered login can't take over.
    pub async fn set_github(&self, id: i64, login: &str, role: Option<Role>) -> R<()> {
        let c = self.pool.get().await?;
        let key = format!("github:{id}");
        match role {
            Some(r) => c.execute("INSERT INTO fleet_staff (handle, role, added, label) VALUES ($1,$2,$3,$4) ON CONFLICT (handle) DO UPDATE SET role = EXCLUDED.role, label = EXCLUDED.label", &[&key, &r.word(), &now(), &login]).await?,
            None => c.execute("DELETE FROM fleet_staff WHERE handle = $1", &[&key]).await?,
        };
        Ok(())
    }

    /// A console session for `who` (a staff key), for twelve hours; the
    /// cookie carries the token and the table only its hash.
    pub async fn open_session(&self, who: &str, label: &str) -> R<String> {
        let token = crate::codes::token();
        let c = self.pool.get().await?;
        c.execute("INSERT INTO fleet_sessions (hash, who, label, expires) VALUES ($1,$2,$3,$4)", &[&hash_token(&token), &who, &label, &(now() + SESSION_SECONDS)]).await?;
        Ok(token)
    }

    pub async fn session(&self, token: &str) -> R<Option<(String, String)>> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT who, label FROM fleet_sessions WHERE hash = $1 AND expires > $2", &[&hash_token(token), &now()]).await?.map(|r| (r.get(0), r.get(1))))
    }

    pub async fn close_session(&self, token: &str) -> R<()> {
        self.pool.get().await?.execute("DELETE FROM fleet_sessions WHERE hash = $1", &[&hash_token(token)]).await?;
        Ok(())
    }

    pub async fn audit(&self, staff: &str, what: &str, detail: &str) -> R<()> {
        let c = self.pool.get().await?;
        c.execute("INSERT INTO fleet_audit (at, staff, what, detail) VALUES ($1,$2,$3,$4)", &[&now(), &staff, &what, &detail]).await?;
        Ok(())
    }
}

/// How long a console sign-in lasts.
pub const SESSION_SECONDS: i64 = 12 * 3600;

fn hash_token(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

/// Which backups (id, created, newest first) the retention rule lets go.
pub fn thin(list: &[(i64, i64)], t: i64) -> Vec<i64> {
    let mut kept_hours = std::collections::BTreeSet::new();
    let mut kept_days = std::collections::BTreeSet::new();
    let mut gone = vec![];
    for (i, &(id, created)) in list.iter().enumerate() {
        let age = t - created;
        let keep = if i == 0 || age <= 86400 {
            true
        } else if age <= 7 * 86400 {
            kept_hours.insert(created / 3600)
        } else if age <= 30 * 86400 {
            kept_days.insert(created / 86400)
        } else {
            false
        };
        if !keep {
            gone.push(id);
        }
    }
    gone
}

/// Who may do what in the console.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Role {
    /// Sees everything, changes nothing.
    Viewer,
    /// Broadcasts, commands, maintenance, sending players away, sleeping,
    /// waking and restarting worlds.
    Operator,
    /// Also stops, moves and forgets worlds, adds and retires nodes, and
    /// says who's staff.
    Admin,
}

impl Role {
    pub fn read(s: &str) -> Option<Role> {
        match s {
            "viewer" => Some(Role::Viewer),
            "operator" => Some(Role::Operator),
            "admin" => Some(Role::Admin),
            _ => None,
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Operator => "operator",
            Role::Admin => "admin",
        }
    }
}

// ---------- what nodes send ----------

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Beat {
    pub node: String,
    pub region: String,
    pub version: String,
    pub protocol: u32,
    /// The node's snap revision, "" when it isn't run from a snap.
    pub revision: String,
    pub key: String,
    pub address: String,
    pub capacity: Value,
    pub worlds: Vec<BeatWorld>,
    pub done: Vec<Done>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct BeatWorld {
    pub id: String,
    pub name: String,
    pub state: String,
    pub address: String,
    pub max: u32,
    pub all_ages: bool,
    pub mode: String,
    pub status: Value,
    pub table: String,
    /// The schedule closed it: it finishes its round and stops.
    pub draining: bool,
    /// Why the node stopped it for good: a player's game past its budgets.
    pub over: String,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Done {
    pub id: u64,
    pub ok: bool,
    pub text: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct FileRef {
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

// ---------- the nodes' API ----------

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/fleet/heartbeat", post(heartbeat))
        .route("/api/fleet/wait", get(wait))
        .route("/api/fleet/files/missing", post(missing))
        .route("/api/fleet/files/{sha}", put(put_file).get(get_file).layer(axum::extract::DefaultBodyLimit::max(MAX_FILE)))
        .route("/api/fleet/manifest", post(manifest))
        .route("/api/fleet/manifest/{world}", get(get_manifest))
        .route("/api/fleet/worlds", get(public_worlds))
        .route("/metrics", get(metrics))
}

/// The fleet's worlds as the Servers page shows them, with how many people
/// (not AI players) are in each: what `potluck-players --fleet` goes by.
async fn public_worlds(State(app): State<Shared>) -> R<Json<Value>> {
    let f = fleet(&app)?;
    Ok(Json(json!({ "worlds": f.official_worlds().await? })))
}

pub fn fleet(app: &crate::market::App) -> R<Arc<Fleet>> {
    match app.fleet.get() {
        Some(f) => Ok(f.clone()),
        None => fail(503, "this market keeps no fleet (postgres isn't set)"),
    }
}

async fn heartbeat(State(app): State<Shared>, h: HeaderMap, Json(b): Json<Beat>) -> R<Json<Value>> {
    let f = fleet(&app)?;
    let node = f.node_of(&h).await?;
    Ok(Json(f.heartbeat(&node, &b).await?))
}

/// Answers once there's something for the node to do, or after a while: a
/// player waits for the copy that's woken for them, so it can't take a
/// heartbeat's time.
async fn wait(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let f = fleet(&app)?;
    let node = f.node_of(&h).await?;
    Ok(Json(json!({ "news": f.wait_for(&node, 20).await? })))
}

#[derive(Deserialize)]
struct Missing {
    sha256: Vec<String>,
}

async fn missing(State(app): State<Shared>, h: HeaderMap, Json(m): Json<Missing>) -> R<Json<Value>> {
    let f = fleet(&app)?;
    f.node_of(&h).await?;
    let want: Vec<String> = m.sha256.into_iter().filter(|s| is_hash(s)).collect();
    let c = f.pool.get().await?;
    let have: Vec<String> = c.query("SELECT sha FROM fleet_files WHERE sha = ANY($1)", &[&want]).await?.iter().map(|r| r.get(0)).collect();
    let missing: Vec<&String> = want.iter().filter(|s| !have.contains(s)).collect();
    Ok(Json(json!({ "missing": missing })))
}

async fn put_file(State(app): State<Shared>, h: HeaderMap, Path(sha): Path<String>, body: Bytes) -> R<Json<Value>> {
    let f = fleet(&app)?;
    f.node_of(&h).await?;
    if !is_hash(&sha) || sha256_hex(&body) != sha {
        return fail(400, "the file isn't the one its name says");
    }
    app.store.put_backup(&sha, &body).await.map_err(|e| Fail { status: 502, message: e })?;
    let c = f.pool.get().await?;
    c.execute("INSERT INTO fleet_files (sha, size, created) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING", &[&sha, &(body.len() as i64), &now()]).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn get_file(State(app): State<Shared>, h: HeaderMap, Path(sha): Path<String>) -> Response {
    let f = match fleet(&app) {
        Ok(f) => f,
        Err(e) => return e.into_response(),
    };
    if let Err(e) = f.node_of(&h).await {
        return e.into_response();
    }
    if !is_hash(&sha) {
        return (StatusCode::NOT_FOUND, "no such file").into_response();
    }
    match app.store.get_backup(&sha).await {
        Ok(Some(b)) => ([(header::CONTENT_TYPE, "application/octet-stream")], b).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "no such file").into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

#[derive(Deserialize)]
struct ManifestIn {
    world: String,
    files: Vec<FileRef>,
}

async fn manifest(State(app): State<Shared>, h: HeaderMap, Json(m): Json<ManifestIn>) -> R<Json<Value>> {
    let f = fleet(&app)?;
    let node = f.node_of(&h).await?;
    let c = f.pool.get().await?;
    // a node backs up only what it holds (or what it's letting go of)
    let holds = c.query_opt("SELECT 1 FROM fleet_worlds WHERE id = $1 AND node = $2", &[&m.world, &node]).await?.is_some()
        || c.query_opt("SELECT 1 FROM fleet_moves WHERE world = $1 AND from_node = $2 AND give_id IS NULL", &[&m.world, &node]).await?.is_some();
    if !holds {
        return fail(403, format!("{} isn't this node's to back up", m.world));
    }
    let shas: Vec<String> = m.files.iter().map(|x| x.sha256.clone()).collect();
    let have: i64 = c.query_one("SELECT count(*) FROM fleet_files WHERE sha = ANY($1)", &[&shas]).await?.get(0);
    let distinct: std::collections::BTreeSet<&String> = shas.iter().collect();
    if have as usize != distinct.len() {
        return fail(400, "send the files the store is missing first");
    }
    if m.files.iter().any(|x| x.name.contains('/') || x.name.contains("..")) {
        return fail(400, "a file's name has a folder in it");
    }
    let bytes: i64 = m.files.iter().map(|x| x.size as i64).sum();
    let files = serde_json::to_value(&m.files).unwrap_or(Value::Null);
    // nothing changed since the last one: keep that one
    let last = c.query_opt("SELECT files FROM fleet_backups WHERE world = $1 ORDER BY created DESC LIMIT 1", &[&m.world]).await?;
    let t = now();
    if last.map(|r| r.get::<_, Value>(0) == files).unwrap_or(false) {
        c.execute("UPDATE fleet_backups SET created = $2 WHERE id = (SELECT id FROM fleet_backups WHERE world = $1 ORDER BY created DESC LIMIT 1)", &[&m.world, &t]).await?;
        return Ok(Json(json!({ "ok": true, "same": true })));
    }
    c.execute("INSERT INTO fleet_backups (world, node, created, files, bytes) VALUES ($1,$2,$3,$4,$5)", &[&m.world, &node, &t, &files, &bytes]).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn get_manifest(State(app): State<Shared>, h: HeaderMap, Path(world): Path<String>) -> R<Json<Value>> {
    let f = fleet(&app)?;
    f.node_of(&h).await?;
    let c = f.pool.get().await?;
    match c.query_opt("SELECT created, files FROM fleet_backups WHERE world = $1 ORDER BY created DESC LIMIT 1", &[&world]).await? {
        Some(r) => Ok(Json(json!({ "world": world, "created": r.get::<_, i64>(0), "files": r.get::<_, Value>(1) }))),
        // a world with no backup yet starts fresh
        None => Ok(Json(json!({ "world": world, "created": 0, "files": [] }))),
    }
}

/// Prometheus' view of the fleet, for whoever has `metrics_token`.
async fn metrics(State(app): State<Shared>, h: HeaderMap) -> Response {
    let token = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if app.cfg.metrics_token.is_empty() || token != app.cfg.metrics_token {
        return (StatusCode::UNAUTHORIZED, "metrics need the token").into_response();
    }
    let f = match fleet(&app) {
        Ok(f) => f,
        Err(e) => return e.into_response(),
    };
    match prometheus(&f).await {
        Ok(text) => ([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], text).into_response(),
        Err(e) => e.into_response(),
    }
}

fn label(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")
}

async fn prometheus(f: &Fleet) -> R<String> {
    let t = now();
    let c = f.pool.get().await?;
    let mut out = String::new();
    out += "# TYPE potluck_node_up gauge\n# TYPE potluck_node_load gauge\n";
    for r in c.query("SELECT name, last_seen, capacity FROM fleet_nodes WHERE NOT retired", &[]).await? {
        let (n, seen, cap): (String, i64, Value) = (r.get(0), r.get(1), r.get(2));
        out += &format!("potluck_node_up{{node=\"{}\"}} {}\n", label(&n), (t - seen <= DOWN_AFTER) as i32);
        out += &format!("potluck_node_load{{node=\"{}\"}} {}\n", label(&n), cap["load"].as_f64().unwrap_or(0.0));
    }
    out += "# TYPE potluck_world_players gauge\n# TYPE potluck_world_tick_ms gauge\n# TYPE potluck_world_rss_mb gauge\n# TYPE potluck_world_up gauge\n";
    for r in c.query("SELECT id, node, players, status, seen, state FROM fleet_worlds WHERE NOT removed", &[]).await? {
        let (id, node, players, s, seen, state): (String, String, i32, Value, i64, String) = (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5));
        let l = format!("world=\"{}\",node=\"{}\"", label(&id), label(&node));
        let up = t - seen <= DOWN_AFTER && matches!(state.as_str(), "open" | "full");
        out += &format!("potluck_world_up{{{l}}} {}\n", up as i32);
        out += &format!("potluck_world_players{{{l}}} {players}\n");
        out += &format!("potluck_world_tick_ms{{{l}}} {}\n", s["tick_ms"].as_f64().unwrap_or(0.0));
        out += &format!("potluck_world_rss_mb{{{l}}} {}\n", s["rss_mb"].as_f64().unwrap_or(0.0));
    }
    let all: i64 = c.query_one("SELECT count(*) FROM players_all", &[]).await?.get(0);
    let today: i64 = c.query_one("SELECT count(*) FROM players_day WHERE day = $1", &[&(t / 86400 * 86400)]).await?.get(0);
    out += &format!("# TYPE potluck_players_all_time gauge\npotluck_players_all_time {all}\n# TYPE potluck_players_today gauge\npotluck_players_today {today}\n");
    Ok(out)
}

/// The registry's own chores, every 30 seconds: maintenance on the
/// calendar, moves, roll-ups, and every hour the backups' retention.
pub fn chores(app: Shared, f: Arc<Fleet>) {
    tokio::spawn(async move {
        let mut n: u64 = 0;
        loop {
            if let Err(e) = f.run_calendar().await {
                eprintln!("potluck-share: the fleet's calendar: {}", e.message);
            }
            if let Err(e) = f.run_schedule().await {
                eprintln!("potluck-share: the mini game schedule: {}", e.message);
            }
            if let Err(e) = f.advance_moves().await {
                eprintln!("potluck-share: moving worlds: {}", e.message);
            }
            if let Err(e) = app.arcade_tend(&f, now()).await {
                eprintln!("potluck-share: the Arcade: {}", e.message);
            }
            if n % 10 == 0 {
                if let Err(e) = f.roll_up().await {
                    eprintln!("potluck-share: the fleet's metrics: {}", e.message);
                }
            }
            if n % 120 == 0 {
                match f.thin_backups().await {
                    Ok(gone) => {
                        for sha in gone {
                            if let Err(e) = app.store.delete_backup(&sha).await {
                                eprintln!("potluck-share: couldn't let backup file {sha} go: {e}");
                            }
                        }
                    }
                    Err(e) => eprintln!("potluck-share: the backups' retention: {}", e.message),
                }
            }
            n += 1;
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beat(worlds: &[(&str, &str, i64)], done: Vec<Done>) -> Beat {
        Beat {
            key: "k".into(),
            revision: "122".into(),
            worlds: worlds
                .iter()
                .map(|(id, state, players)| BeatWorld {
                    id: id.to_string(),
                    name: id.to_string(),
                    state: state.to_string(),
                    address: format!("wss://{id}.example"),
                    max: 50,
                    status: json!({ "players": players, "handles": ["Ada", "bob"], "tick_ms": 2.0 }),
                    table: format!("id = \"{id}\"\nname = \"{id}\""),
                    ..Default::default()
                })
                .collect(),
            done,
            ..Default::default()
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nodes_hold_leases_move_worlds_and_count_players_once() {
        let dir = std::env::temp_dir().join(format!("potluck-fleet-{}", new_token(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = Fleet::open(&crate::testpg::database(), &dir).await.unwrap();
        f.add_node("pot1").await.unwrap();
        f.add_node("pot2").await.unwrap();
        // pot1 reports first, so it holds meadow
        let a = f.heartbeat("pot1", &beat(&[("lobby", "open", 3), ("meadow", "open", 5)], vec![])).await.unwrap();
        assert_eq!(a["leases"], json!(["lobby", "meadow"]));
        // pot2 says it runs meadow too: it's told to stop, and gets no lease
        let b = f.heartbeat("pot2", &beat(&[("meadow", "open", 0), ("wilds", "open", 1)], vec![])).await.unwrap();
        assert_eq!(b["leases"], json!(["wilds"]));
        assert!(b["actions"].as_array().unwrap().iter().any(|x| x["kind"] == "stop" && x["world"] == "meadow"));
        // pot2 sees pot1's worlds as portals, never the Lobby
        let ids: Vec<&str> = b["portals"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["meadow"]);
        assert_eq!(b["portals"][0]["to"], json!({ "remote": "wss://meadow.example" }));
        // the same two players in three worlds count twice, not six times
        let c = f.pool.get().await.unwrap();
        let all: i64 = c.query_one("SELECT count(*) FROM players_all", &[]).await.unwrap().get(0);
        assert_eq!(all, 2);
        drop(c);
        // moving meadow: pot1 lets go, backs it up, then pot2 is given it
        f.start_move("meadow", "pot2", "ada").await.unwrap();
        let a = f.heartbeat("pot1", &beat(&[("lobby", "open", 3), ("meadow", "open", 5)], vec![])).await.unwrap();
        let release = a["actions"].as_array().unwrap().iter().find(|x| x["kind"] == "release").unwrap()["id"].as_u64().unwrap();
        f.heartbeat("pot1", &beat(&[("lobby", "open", 3), ("meadow", "asleep", 0)], vec![Done { id: release, ok: true, text: String::new() }])).await.unwrap();
        assert_eq!(f.advance_moves().await.unwrap(), 0, "not before its backup");
        let c = f.pool.get().await.unwrap();
        c.execute("INSERT INTO fleet_backups (world, node, created, files, bytes) VALUES ('meadow', 'pot1', $1, '[]', 0)", &[&(now() + 1)]).await.unwrap();
        drop(c);
        let b = f.heartbeat("pot2", &beat(&[("wilds", "open", 1)], vec![])).await.unwrap();
        let give = b["actions"].as_array().unwrap().iter().find(|x| x["kind"] == "give").expect("pot2 is given meadow");
        assert!(give["table"].as_str().unwrap().contains("meadow"));
        assert_eq!(b["leases"], json!(["meadow", "wilds"]));
        let a = f.heartbeat("pot1", &beat(&[("lobby", "open", 3)], vec![])).await.unwrap();
        assert_eq!(a["leases"], json!(["lobby"]));
        // the minutes roll up into hours and days
        f.roll_up().await.unwrap();
        let c = f.pool.get().await.unwrap();
        let hours: i64 = c.query_one("SELECT count(*) FROM metrics_hour", &[]).await.unwrap().get(0);
        assert!(hours >= 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn play_is_measured_between_heartbeats() {
        let dir = std::env::temp_dir().join(format!("potluck-fleet-{}", new_token(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let at = crate::testpg::database();
        let db = crate::db::open(&at).unwrap();
        for who in ["ada", "bob"] {
            db.execute("INSERT INTO accounts (user_id, handle, name, created) VALUES (?1, ?1, ?1, 0)", [who]).unwrap();
        }
        let f = Fleet::open(&at, &dir).await.unwrap();
        f.add_node("pot1").await.unwrap();
        let mut b = beat(&[("bedwars-1", "open", 2)], vec![]);
        b.worlds[0].status = json!({ "players": 2, "handles": ["ada", "bob"] });
        b.worlds[0].table = "id = \"bedwars-1\"\nbase_only = [\"bedwars\"]".into();
        f.heartbeat("pot1", &b).await.unwrap();
        let secs = |sql: &str| db.query_row::<_, i64>(sql, (), |r| r.get(0)).unwrap();
        assert_eq!(secs("SELECT SUM(measured)::BIGINT FROM accounts"), 0, "nothing's known before the first heartbeat");
        for (ago, total) in [(15, 15), (4000, 75)] {
            db.execute("UPDATE fleet_worlds SET seen = seen - ?1", [ago]).unwrap();
            f.heartbeat("pot1", &b).await.unwrap();
            let got = secs("SELECT measured FROM accounts WHERE handle = 'ada'");
            assert!((total..=total + 3).contains(&got), "{got}: a node that was away counts a minute at most");
        }
        assert!(secs("SELECT seconds FROM play_time WHERE game = 'base:bedwars' AND who = 'bob'") >= 75);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn backups_thin_out_by_age() {
        let t = 100 * 86400;
        // one every 15 minutes for 40 days, newest first
        let list: Vec<(i64, i64)> = (0..40 * 96).map(|i| (i as i64, t - i as i64 * 900)).collect();
        let gone = thin(&list, t);
        let kept: Vec<i64> = list.iter().filter(|(id, _)| !gone.contains(id)).map(|(_, c)| *c).collect();
        let day = kept.iter().filter(|c| t - **c <= 86400).count();
        let week = kept.iter().filter(|c| t - **c > 86400 && t - **c <= 7 * 86400).count();
        let month = kept.iter().filter(|c| t - **c > 7 * 86400 && t - **c <= 30 * 86400).count();
        assert_eq!(day, 97);
        assert!((143..=145).contains(&week), "about an hour each for six days: {week}");
        assert!((22..=24).contains(&month), "about a day each for 23 days: {month}");
        assert!(kept.iter().all(|c| t - c <= 30 * 86400 + 86400));
        // a world's newest backup stays however old
        assert!(thin(&[(1, 0)], t).is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_world_made_in_the_console() {
        let dir = std::env::temp_dir().join(format!("potluck-fleet-{}", new_token(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = Fleet::open(&crate::testpg::database(), &dir).await.unwrap();
        f.add_node("pot2").await.unwrap();
        assert_eq!(f.create_world("nowhere", "sky", "id = \"sky\"", "ada").await.unwrap_err().status, 404);
        f.create_world("pot2", "sky", "id = \"sky\"\nname = \"Sky\"", "ada").await.unwrap();
        assert!(f.world_id_used("sky").await.unwrap());
        // no portal until the node says where it is
        assert!(f.portals(None).await.unwrap().is_empty());
        assert!(f.official_worlds().await.unwrap().is_empty());
        let a = f.heartbeat("pot2", &beat(&[], vec![])).await.unwrap();
        assert_eq!(a["leases"], json!(["sky"]), "the node may run it");
        assert_eq!(a["actions"][0]["kind"], "create");
        assert!(a["actions"][0]["table"].as_str().unwrap().contains("Sky"));
        // a world the node couldn't make comes off the list, and the id is free
        let id = a["actions"][0]["id"].as_u64().unwrap();
        f.heartbeat("pot2", &beat(&[], vec![Done { id, ok: false, text: "no port".into() }])).await.unwrap();
        assert!(!f.world_id_used("sky").await.unwrap());
    }
}
