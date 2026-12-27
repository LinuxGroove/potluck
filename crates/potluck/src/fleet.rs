//! A server as one node of the official fleet (docs/multi-world-plan.md,
//! sections 6, 11 and 12): a heartbeat to the market's registry every few
//! seconds with how each world is doing, the console's actions coming back
//! (broadcasts, commands, stops, maintenance, moving worlds), backups of
//! every world's folder to the market's store, and worlds handed over.
//!
//! The market decides which node may run which world (a lease); a node
//! never starts a world the registry gave to another.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::portals::{Portal, State, WorldEntry};
use crate::supervisor::Shared;

/// Seconds between heartbeats.
pub const BEAT: u64 = 15;

/// Tiles in one call to the market (about 40 KB each as PNG).
/// Seconds between a node's looks at its worlds' maps.
const MAP_EVERY: u64 = 60;
const MAP_BATCH: usize = 64;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ActionKind {
    Broadcast,
    Command,
    Stop,
    Start,
    Sleep,
    Wake,
    Restart,
    Maintenance,
    Kick,
    /// A world moves to this node: its settings and save.
    Give,
    /// A new world for this node, from its settings.
    Create,
    /// New settings for a world here.
    Configure,
    /// A world moves away from this node: save, stop, back it up.
    Release,
    /// The schedule closed a mini game (a world or a pool): it takes no
    /// newcomers, lets the round it's in finish, then saves and stops.
    Drain,
    /// The schedule opened a mini game again.
    Open,
    /// An Arcade copy nobody needs any more: its round finishes (`text`
    /// "now" doesn't wait for it), and it goes, save and all.
    Remove,
    /// Try a player's game out for the Arcade: `text` is its code and
    /// version, `until` how many bots play it.
    Trial,
}

/// Something the console asked a node to do.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Action {
    pub id: u64,
    pub kind: ActionKind,
    /// The world (or group, for a broadcast); empty for every world.
    #[serde(default)]
    pub world: String,
    /// A message, a command line, or a player's name.
    #[serde(default)]
    pub text: String,
    /// Maintenance until (unix seconds; 0 opens again).
    #[serde(default)]
    pub until: i64,
    /// For Give: the world's [[world]] table, as TOML.
    #[serde(default)]
    pub table: String,
}

/// A file of a world's save, by hash.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

/// Worlds the console gave this node, kept between starts.
pub fn given_worlds(data: &Path) -> Vec<WorldEntry> {
    let Ok(text) = std::fs::read_to_string(data.join("fleet-worlds.toml")) else { return vec![] };
    let Ok(mut t) = toml::from_str::<toml::Table>(&text) else { return vec![] };
    crate::portals::Multi::take(&mut t).map(|m| m.worlds).unwrap_or_default()
}

pub fn keep_given(data: &Path, worlds: &[WorldEntry]) {
    let list: Vec<toml::Value> = worlds.iter().map(|w| toml::Value::Table(w.raw.clone())).collect();
    let mut t = toml::Table::new();
    t.insert("world".into(), toml::Value::Array(list));
    let text = format!("# Worlds and settings set in the fleet's console, over server.toml's. Change them there.\n{}", toml::to_string(&t).unwrap_or_default());
    let _ = std::fs::write(data.join("fleet-worlds.toml"), text);
}

/// A world handed to this node: its table (the save came down already).
pub fn accept_world(_data: &Path, a: &Action) -> Result<WorldEntry, String> {
    let t: toml::Table = toml::from_str(&a.table).map_err(|e| format!("the world's settings didn't read: {}", e.message()))?;
    let w = WorldEntry::from_table(t)?;
    if w.id != a.world {
        return Err(format!("the settings are for {}, not {}", w.id, a.world));
    }
    if w.is_remote() {
        return Err("a remote world can't move".into());
    }
    Ok(w)
}

/// The files of a world's folder worth keeping (not the socket, not
/// half-written ones), with their hashes.
pub fn files_of(folder: &Path) -> Vec<(FileRef, PathBuf)> {
    let mut v = vec![];
    let Ok(dir) = std::fs::read_dir(folder) else { return v };
    for e in dir.flatten() {
        let path = e.path();
        let Ok(meta) = e.metadata() else { continue };
        let name = e.file_name().to_string_lossy().to_string();
        if !meta.is_file() || name.ends_with(".tmp") || name.ends_with(".sock") || name == "fleet.key" {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        v.push((FileRef { name, sha256: crate::share::sha256_hex(&bytes), size: meta.len() }, path));
    }
    v.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    v
}

/// Talks to the registry for a node.
pub struct Node {
    market: String,
    token: String,
    node: String,
    region: String,
    public_key: String,
    data: PathBuf,
    address: String,
    sync: Duration,
    backups: bool,
    /// Whether worlds here can be reached on the node's own name, by path.
    paths: bool,
    /// It takes players' games from the Arcade.
    arcade: bool,
    agent: ureq::Agent,
    /// The markers last sent for each world, so only a change is sent again.
    markers: Mutex<BTreeMap<String, String>>,
    dots: Mutex<BTreeMap<String, String>>,
}

impl Node {
    pub fn new(cfg: &crate::hosting::ServerConfig, data: &Path, public_key: String) -> Option<Node> {
        let f = &cfg.multi.fleet;
        if f.token.trim().is_empty() {
            return None;
        }
        let market = if f.market.is_empty() { cfg.market.clone() } else { f.market.clone() };
        let node = if f.node.is_empty() { std::fs::read_to_string("/etc/hostname").map(|h| h.trim().to_string()).unwrap_or_else(|_| "node".into()) } else { f.node.clone() };
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).build().into();
        Some(Node {
            market: market.trim_end_matches('/').to_string(),
            token: f.token.trim().to_string(),
            node,
            region: f.region.clone(),
            public_key,
            data: data.to_path_buf(),
            address: cfg.address.clone(),
            sync: Duration::from_secs(f.sync_minutes.max(1) as u64 * 60),
            backups: f.backups,
            paths: cfg.multi.world_paths && !cfg.address.is_empty(),
            arcade: f.arcade && cfg.multi.world_paths && !cfg.address.is_empty(),
            agent,
            dots: Mutex::new(BTreeMap::new()), markers: Mutex::new(BTreeMap::new()),
        })
    }

    fn auth(&self) -> String {
        format!("Fleet {}", self.token)
    }

    fn post(&self, path: &str, body: &serde_json::Value) -> Result<serde_json::Value, String> {
        let mut r = self.agent.post(&format!("{}{path}", self.market)).header("Authorization", &self.auth()).header("Content-Type", "application/json").send(serde_json::to_string(body).unwrap_or_default()).map_err(|e| e.to_string())?;
        let status = r.status().as_u16();
        let v: serde_json::Value = r.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or(()).unwrap_or(serde_json::Value::Null);
        if status >= 400 {
            return Err(v["error"].as_str().map(|s| s.to_string()).unwrap_or_else(|| format!("the market answered {status}")));
        }
        Ok(v)
    }

    fn get_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        let mut r = self.agent.get(&format!("{}{path}", self.market)).header("Authorization", &self.auth()).call().map_err(|e| e.to_string())?;
        if r.status().as_u16() >= 400 {
            return Err(format!("the market answered {}", r.status()));
        }
        r.body_mut().with_config().limit(512 * 1024 * 1024).read_to_vec().map_err(|e| e.to_string())
    }

    /// One heartbeat: how the node and its worlds are, and what's been done;
    /// back come actions, leases, the fleet's other worlds and keys.
    pub fn beat(&self, shared: &Mutex<Shared>) -> Result<(), String> {
        let (worlds, done) = {
            let mut sh = shared.lock().unwrap();
            let worlds: Vec<serde_json::Value> = sh
                .worlds
                .iter()
                .map(|(id, (state, st, cfg))| {
                    serde_json::json!({
                        "id": id, "name": cfg.name, "state": state, "address": cfg.address, "max": cfg.max_players,
                        "all_ages": cfg.all_ages, "mode": crate::portals::mode_word(cfg.mode), "status": st,
                        "table": sh.tables.get(id).cloned().unwrap_or_default(), "draining": sh.draining.contains(id), "over": sh.over.get(id).cloned().unwrap_or_default(),
                    })
                })
                .collect();
            let done: Vec<serde_json::Value> = std::mem::take(&mut sh.done).into_iter().map(|(id, ok, text)| serde_json::json!({ "id": id, "ok": ok, "text": text })).collect();
            (worlds, done)
        };
        let body = serde_json::json!({
            "node": self.node, "region": self.region, "version": crate::share::version(), "protocol": crate::net::PROTOCOL,
            // which build of the snap this is, when it runs from one
            "revision": std::env::var("SNAP_REVISION").unwrap_or_default(),
            "key": self.public_key, "address": self.address, "capacity": capacity_with(self.paths, self.arcade), "worlds": worlds, "done": done,
        });
        let v = self.post("/api/fleet/heartbeat", &body)?;
        let actions: Vec<Action> = serde_json::from_value(v["actions"].clone()).unwrap_or_default();
        let leases: Option<Vec<String>> = serde_json::from_value(v["leases"].clone()).ok();
        let portals: Vec<Portal> = serde_json::from_value(v["portals"].clone()).unwrap_or_default();
        let keys: Vec<String> = serde_json::from_value(v["keys"].clone()).unwrap_or_default();
        let mut ready = vec![];
        for a in actions {
            if a.kind == ActionKind::Give {
                // the save comes down before the world starts
                match self.restore(&a) {
                    Ok(()) => ready.push(a),
                    Err(e) => shared.lock().unwrap().done.push((a.id, false, format!("couldn't fetch the save: {e}"))),
                }
            } else {
                ready.push(a);
            }
        }
        let mut sh = shared.lock().unwrap();
        sh.actions.extend(ready);
        if leases.is_some() {
            sh.leased = leases;
        }
        sh.fleet_portals = portals;
        sh.fleet_keys = keys;
        Ok(())
    }

    /// Sends a world's web map to the market (`webmap::Keeper` writes it in
    /// the world's `map/` folder): asks what the market has, then sends the
    /// tiles that changed since, a few at a time. Returns how many tiles went.
    pub fn send_map(&self, id: &str, folder: &Path, all_ages: bool) -> Result<usize, String> {
        let dir = folder.join("map");
        let Some(index) = std::fs::read_to_string(dir.join("index.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return Ok(0) };
        let rev = index["rev"].as_u64().unwrap_or(0);
        let tiles: BTreeMap<String, u64> = serde_json::from_value(index["tiles"].clone()).unwrap_or_default();
        let have = self.get_json(&format!("/api/fleet/map/{id}"))?["rev"].as_u64().unwrap_or(0);
        if have == rev {
            return Ok(0);
        }
        // a market that's ahead of us has an older world's map: send it all
        let from = if have > rev { 0 } else { have };
        let mut todo: Vec<&String> = tiles.iter().filter(|(_, r)| **r > from).map(|(n, _)| n).collect();
        todo.sort();
        let mut sent = 0;
        let batches: Vec<&[&String]> = if todo.is_empty() { vec![&[]] } else { todo.chunks(MAP_BATCH).collect() };
        let n = batches.len();
        for (i, batch) in batches.into_iter().enumerate() {
            let mut files = serde_json::Map::new();
            for name in batch {
                if let Ok(png) = std::fs::read(dir.join(format!("{name}.png"))) {
                    files.insert((*name).clone(), serde_json::Value::String(base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png)));
                }
            }
            sent += files.len();
            self.post("/api/fleet/map", &serde_json::json!({ "world": id, "rev": rev, "reset": have > rev, "bounds": index["bounds"], "max_zoom": index["max_zoom"], "tile": index["tile"], "all_ages": all_ages, "tiles": files, "last": i + 1 == n }))?;
        }
        Ok(sent)
    }

    /// Sends what the world's map marks (`map/markers.json`) when it has changed.
    /// The players who chose to be on the map, as `players.json` has them.
    pub fn send_dots(&self, id: &str, folder: &Path) -> Result<(), String> {
        let Ok(text) = std::fs::read_to_string(folder.join("map").join("players.json")) else { return Ok(()) };
        if self.dots.lock().unwrap().get(id) == Some(&text) {
            return Ok(());
        }
        let Ok(list) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(()) };
        self.post("/api/fleet/map/players", &serde_json::json!({ "world": id, "players": list }))?;
        self.dots.lock().unwrap().insert(id.to_string(), text);
        Ok(())
    }

    pub fn send_markers(&self, id: &str, folder: &Path) -> Result<(), String> {
        let Ok(text) = std::fs::read_to_string(folder.join("map").join("markers.json")) else { return Ok(()) };
        if self.markers.lock().unwrap().get(id) == Some(&text) {
            return Ok(());
        }
        let Ok(marks) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(()) };
        self.post("/api/fleet/map/markers", &serde_json::json!({ "world": id, "markers": marks }))?;
        self.markers.lock().unwrap().insert(id.to_string(), text);
        Ok(())
    }

    fn get_json(&self, path: &str) -> Result<serde_json::Value, String> {
        let mut r = self.agent.get(&format!("{}{path}", self.market)).header("Authorization", &self.auth()).call().map_err(|e| e.to_string())?;
        let status = r.status().as_u16();
        let v: serde_json::Value = r.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null);
        if status >= 400 {
            return Err(v["error"].as_str().map(|s| s.to_string()).unwrap_or_else(|| format!("the market answered {status}")));
        }
        Ok(v)
    }

    /// The newest backup of a world, into its folder here.
    pub fn restore(&self, a: &Action) -> Result<(), String> {
        let t: toml::Table = toml::from_str(&a.table).map_err(|e| e.message().to_string())?;
        let w = WorldEntry::from_table(t)?;
        let bytes = self.get_bytes(&format!("/api/fleet/manifest/{}", a.world))?;
        let m: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let files: Vec<FileRef> = serde_json::from_value(m["files"].clone()).unwrap_or_default();
        let folder = self.data.join(w.folder());
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        for f in files {
            if f.name.contains('/') || f.name.contains("..") {
                continue;
            }
            let b = self.get_bytes(&format!("/api/fleet/files/{}", f.sha256))?;
            if crate::share::sha256_hex(&b) != f.sha256 {
                return Err(format!("{} came down damaged", f.name));
            }
            let tmp = folder.join(format!("{}.tmp", f.name));
            std::fs::write(&tmp, &b).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, folder.join(&f.name)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Backs one world's folder up: files the store hasn't got, then the
    /// manifest that names them all.
    pub fn back_up(&self, id: &str, folder: &Path) -> Result<usize, String> {
        let files = files_of(folder);
        let shas: Vec<&str> = files.iter().map(|(f, _)| f.sha256.as_str()).collect();
        let v = self.post("/api/fleet/files/missing", &serde_json::json!({ "sha256": shas }))?;
        let missing: Vec<String> = serde_json::from_value(v["missing"].clone()).unwrap_or_default();
        let mut sent = 0;
        for (f, path) in &files {
            if !missing.contains(&f.sha256) {
                continue;
            }
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let r = self.agent.put(&format!("{}/api/fleet/files/{}", self.market, f.sha256)).header("Authorization", &self.auth()).send(&bytes[..]).map_err(|e| e.to_string())?;
            if r.status().as_u16() >= 400 {
                return Err(format!("the store refused {} ({})", f.name, r.status()));
            }
            sent += 1;
        }
        let list: Vec<&FileRef> = files.iter().map(|(f, _)| f).collect();
        self.post("/api/fleet/manifest", &serde_json::json!({ "world": id, "files": list }))?;
        Ok(sent)
    }

    /// Hears at once when the market has something for this node, so a
    /// player isn't kept waiting for the next heartbeat.
    fn listen(&self, shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
        let (agent, url, auth) = (self.agent.clone(), format!("{}/api/fleet/wait", self.market), self.auth());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let said = agent.get(&url).header("Authorization", &auth).call().ok().filter(|r| r.status().as_u16() == 200).and_then(|mut r| r.body_mut().read_to_string().ok()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
                match said {
                    Some(v) if v["news"] == true => {
                        shared.lock().unwrap().beat_now = true;
                        // the heartbeat fetches it before this asks again
                        std::thread::sleep(Duration::from_secs(1));
                    }
                    Some(_) => {}
                    None => std::thread::sleep(Duration::from_secs(BEAT)),
                }
            }
        });
    }

    /// Runs the heartbeat and the backups until `stop`.
    pub fn run(self, shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
        if self.arcade {
            self.listen(shared.clone(), stop.clone());
        }
        std::thread::spawn(move || {
            let mut last_backup: BTreeMap<String, Instant> = BTreeMap::new();
            let mut failing = false;
            let mut last_map = Instant::now() - Duration::from_secs(MAP_EVERY);
            while !stop.load(Ordering::SeqCst) {
                // the market takes a backup only of worlds it has heard of, and
                // the first beat goes out before any world is up
                let told: std::collections::BTreeSet<String> = shared.lock().unwrap().worlds.keys().cloned().collect();
                match self.beat(&shared) {
                    Ok(()) => {
                        if failing {
                            eprintln!("potluck-server: the fleet's registry answers again");
                        }
                        failing = false;
                    }
                    Err(e) => {
                        if !failing {
                            eprintln!("potluck-server: the fleet's registry didn't answer ({e}); worlds keep running");
                        }
                        failing = true;
                    }
                }
                if self.backups && !failing {
                    let saved: Vec<String> = std::mem::take(&mut shared.lock().unwrap().saved);
                    let folders = shared.lock().unwrap().folders.clone();
                    for (id, folder) in &folders {
                        let due = last_backup.get(id).map(|t| t.elapsed() >= self.sync).unwrap_or(true);
                        if (due && told.contains(id)) || saved.contains(id) {
                            match self.back_up(id, folder) {
                                Ok(_) => {
                                    last_backup.insert(id.clone(), Instant::now());
                                }
                                Err(e) => eprintln!("potluck-server: couldn't back {id} up ({e})"),
                            }
                        }
                    }
                }
                if !failing && last_map.elapsed() >= Duration::from_secs(MAP_EVERY) {
                    last_map = Instant::now();
                    let worlds: Vec<(String, bool)> = shared.lock().unwrap().worlds.iter().filter(|(_, (_, _, c))| c.has_map()).map(|(id, (_, _, c))| (id.clone(), c.all_ages)).collect();
                    let folders = shared.lock().unwrap().folders.clone();
                    for (id, all_ages) in worlds {
                        if let Some(folder) = folders.get(&id) {
                            // each on its own: markers and dots must not wait on tiles that fail
                            let sent = [self.send_map(&id, folder, all_ages).map(|_| ()), self.send_markers(&id, folder), self.send_dots(&id, folder)];
                            for e in sent.into_iter().filter_map(|r| r.err()) {
                                eprintln!("potluck-server: couldn't send {id}'s map ({e})");
                            }
                        }
                    }
                }
                for _ in 0..BEAT * 4 {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    if std::mem::take(&mut shared.lock().unwrap().beat_now) {
                        break;
                    }
                }
            }
        });
    }
}

/// What this machine has, and whether its worlds can be reached by path.
fn capacity_with(paths: bool, arcade: bool) -> serde_json::Value {
    let mut c = capacity();
    c["paths"] = paths.into();
    c["arcade"] = arcade.into();
    c
}

/// What this machine has: cores, memory, and how busy it is.
pub fn capacity() -> serde_json::Value {
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let load = std::fs::read_to_string("/proc/loadavg").ok().and_then(|t| t.split_whitespace().next().and_then(|l| l.parse::<f32>().ok())).unwrap_or(0.0);
    let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kb = |key: &str| mem.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
    serde_json::json!({ "cpus": cpus, "load": load, "memory_mb": kb("MemTotal:") / 1024, "free_mb": kb("MemAvailable:") / 1024 })
}

/// How a world's state reads in the console.
pub fn state_word(s: State) -> &'static str {
    match s {
        State::Unknown => "unknown",
        s => s.word(),
    }
}
