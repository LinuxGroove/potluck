//! Many worlds from one server (docs/multi-world-plan.md): the worlds a
//! server.toml lists (`[[world]]`), its Lobby (`[lobby]`), the portals
//! between them (`[[portal]]`, and one for every world), the tickets that
//! carry a player from one world to another, and what each world's worker
//! knows of the others while it runs.
//!
//! One `potluck-server` with worlds listed runs as a supervisor that starts
//! a worker process per world (`supervisor.rs`); a worker is an ordinary
//! world with a `Link` to the others in its `Rules`. A server with no
//! `[[world]]` is one world, exactly as before.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::hosting::{now, same_address, ServerConfig};

/// The id players and creations use for "the Lobby, wherever it is".
pub const LOBBY: &str = "lobby";
/// How long a ticket is good for, in seconds.
pub const TICKET_SECONDS: i64 = 60;
/// Keys in a `[[world]]` table that are about the world's place on the
/// server, not its settings.
const META_KEYS: &[&str] = &["id", "folder", "remote", "trust", "portal", "order", "sleep_after", "inventory_group", "memory", "tick_budget_ms", "creations_max", "bring_max_per_player", "color", "colour", "group", "ops_extra", "copies", "warm", "land", "game", "arcade"]; // spelling-ok: "colour" still read

/// How the Lobby is made.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LobbyMode {
    /// On when there are two or more worlds, made for you.
    #[default]
    Auto,
    /// No Lobby: players arrive in the first world.
    Off,
    /// A `[[world]]` built by hand is the Lobby: `lobby.world` names it.
    World,
    /// A creation is the Lobby, in a world of its own: `lobby.creation`.
    Creation,
    /// The Lobby is on another server, at `lobby.address`: these worlds'
    /// way back goes there (a node of the fleet with no Lobby of its own).
    Remote,
}

/// The `[lobby]` table.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct LobbyConfig {
    pub mode: LobbyMode,
    /// With mode = "world": the id of the `[[world]]` that's the Lobby.
    pub world: String,
    /// With mode = "creation": a market code (or a folder in the data
    /// folder) for the creation that builds the Lobby.
    pub creation: String,
    /// What players see it called.
    pub name: String,
    /// Whether players can always go back (the pause menu and /lobby).
    #[serde(rename = "return")]
    pub back: bool,
    /// Whether players who join with no world named land in the Lobby.
    pub default: bool,
    /// With mode = "remote": the Lobby's address.
    pub address: String,
    /// Whether the Lobby has a map, minimap and waypoints. Left out, a Lobby
    /// the server makes itself (mode = "auto") has none, and a world of your
    /// own keeps them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<bool>,
    /// With mode = "auto": "plaza" (a small plaza in the sea, with only the
    /// Lobby creation running) or "island" (a whole island like any world's).
    pub land: String,
}

impl Default for LobbyConfig {
    fn default() -> Self {
        LobbyConfig { mode: LobbyMode::Auto, world: String::new(), creation: String::new(), name: "Lobby".into(), back: true, default: true, address: String::new(), map: None, land: "plaza".into() }
    }
}

/// Where a portal goes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Dest {
    /// A world of this server, by id.
    Local(String),
    /// A world on another server, by address.
    Remote(String),
    /// Whichever world of a group the registry picks (`fleet`).
    Group(String),
}

impl Dest {
    /// `local:arena`, `remote:wss://host`, `group:survival`; a bare id is local.
    pub fn parse(s: &str) -> Result<Dest, String> {
        let s = s.trim();
        if let Some(r) = s.strip_prefix("local:") {
            return Ok(Dest::Local(r.trim().into()));
        }
        if let Some(r) = s.strip_prefix("remote:") {
            if r.trim().is_empty() {
                return Err("a remote portal needs an address".into());
            }
            if let Some((_, w)) = r.split_once('#') {
                if w.trim().is_empty() {
                    return Err(format!("\"{}\": name a world after the #, or leave the # out", r.trim()));
                }
            }
            return Ok(Dest::Remote(r.trim().into()));
        }
        if let Some(r) = s.strip_prefix("group:") {
            return Ok(Dest::Group(r.trim().into()));
        }
        if s.contains("://") || s.contains(':') {
            return Err(format!("\"{s}\": write remote:{s} for a world on another server"));
        }
        if s.is_empty() {
            return Err("a portal needs somewhere to go: to = \"local:<world id>\"".into());
        }
        Ok(Dest::Local(s.into()))
    }
}

/// A `[[world]]`: its place on this server, and the settings it changes
/// from the server's own (any server.toml setting may be given per world).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WorldEntry {
    pub id: String,
    /// Where its world.toml and save live, from the data folder
    /// (`worlds/<id>` when not given).
    pub folder: String,
    /// A world on another server: only a portal here, no worker.
    pub remote: String,
    /// How a remote world's tickets are trusted: "market" (a pass, as any
    /// listed server) or "peer:<key>" (it accepts our signed tickets).
    pub trust: String,
    /// Whether the Lobby and the Worlds list show it.
    pub portal: bool,
    pub order: i32,
    /// Seconds with nobody in it before it saves and stops. 0: never.
    pub sleep_after: u32,
    /// Worlds of one group share what players carry (`inventory`).
    pub inventory_group: String,
    /// A group for `group:` portals and the fleet: worlds of one kind.
    pub group: String,
    /// The most memory its worker may use, in MB (0: no limit).
    pub memory_mb: u64,
    /// The most time all its creations may take a tick, in ms (0: no limit).
    pub tick_budget_ms: f32,
    /// How many creations may run there at once (0: no limit).
    pub creations_max: usize,
    /// How many creations each player may bring (0: no limit).
    pub bring_max_per_player: usize,
    /// A color for its portal, like "#4cc38a" (`color`, or `colour`).
    pub colour: String,
    /// How many copies of it the server may run at once (`copies`, a pool
    /// of match worlds); 1 is the world alone.
    pub copies: u32,
    /// How many of those copies stay awake (`warm`).
    pub warm: u32,
    /// A player's game in the Arcade: it sleeps until the market wakes it,
    /// and is stopped for good when it breaks its budgets.
    pub arcade: bool,
    /// The settings table as written, without the keys above.
    pub table: toml::Table,
    /// The whole table as written, to hand the world to another node.
    pub raw: toml::Table,
}

/// A `[[portal]]`: one more way out of the Lobby, or a renamed one.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct PortalEntry {
    pub id: String,
    pub name: String,
    pub about: String,
    /// local:<world>, remote:<address> or group:<name>.
    pub to: String,
    #[serde(alias = "color")]
    pub colour: String,
    pub order: i32,
    /// Only for a remote one: whether LinuxGroove or the market list says
    /// it's for all ages. An operator's own word isn't enough for younger
    /// players, so this only narrows (false hides it from them).
    pub all_ages: Option<bool>,
    /// Leave it out of the Lobby and the list (a portal block can still go).
    pub hidden: bool,
    /// A mini game: the Lobby stands it with the others, apart from the
    /// worlds. A pool of copies (`group:`) always is one.
    pub game: bool,
}

/// The `[fleet]` table: a server that's one node of the official fleet.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct FleetConfig {
    /// The node's token from the console (empty: not part of a fleet).
    pub token: String,
    /// The market the fleet registry lives on (the server's `market` when empty).
    pub market: String,
    pub region: String,
    /// How this node calls itself in the console (the machine's name when empty).
    pub node: String,
    /// Minutes between backups of each world to the market's store.
    pub sync_minutes: u32,
    /// Back worlds up to the market's store.
    pub backups: bool,
    /// Take players' games from the Arcade. Leave it off where the market
    /// or anything else worth guarding runs.
    pub arcade: bool,
}

impl Default for FleetConfig {
    fn default() -> Self {
        FleetConfig { token: String::new(), market: String::new(), region: String::new(), node: String::new(), sync_minutes: 5, backups: true, arcade: false }
    }
}

/// Everything about many worlds in a server.toml.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Multi {
    /// The server's own settings, as written: every world starts from them.
    pub base: toml::Table,
    pub worlds: Vec<WorldEntry>,
    pub lobby: LobbyConfig,
    pub portals: Vec<PortalEntry>,
    /// Other servers' public keys whose tickets this one accepts.
    pub peers: Vec<String>,
    /// Worlds with no address of their own are reached on the server's own
    /// name, at `<address>/w/<port>`, which a web proxy passes to the world.
    pub world_paths: bool,
    pub fleet: FleetConfig,
}

fn str_of(t: &toml::Table, k: &str) -> Result<String, String> {
    match t.get(k) {
        None => Ok(String::new()),
        Some(toml::Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(format!("{k} should be text")),
    }
}

fn num_of(t: &toml::Table, k: &str) -> Result<i64, String> {
    match t.get(k) {
        None => Ok(0),
        Some(toml::Value::Integer(i)) => Ok(*i),
        Some(toml::Value::Float(f)) => Ok(*f as i64),
        Some(_) => Err(format!("{k} should be a number")),
    }
}

/// "10m", "30s", "2h" or a number of seconds.
pub fn seconds_of(s: &str) -> Result<u32, String> {
    let s = s.trim();
    if s.is_empty() || s == "0" || s == "never" {
        return Ok(0);
    }
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()));
    let n: u32 = n.parse().map_err(|_| format!("\"{s}\" isn't a time: 30s, 10m or 2h"))?;
    Ok(match unit.trim() {
        "" | "s" => n,
        "m" => n * 60,
        "h" => n * 3600,
        _ => return Err(format!("\"{s}\" isn't a time: 30s, 10m or 2h")),
    })
}

/// "1G", "512M" or a number of MB.
pub fn megabytes_of(s: &str) -> Result<u64, String> {
    let s = s.trim().to_uppercase();
    if s.is_empty() || s == "0" {
        return Ok(0);
    }
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()));
    let n: u64 = n.parse().map_err(|_| format!("\"{s}\" isn't a size: 512M or 2G"))?;
    Ok(match unit.trim().trim_end_matches('B') {
        "" | "M" => n,
        "G" => n * 1024,
        _ => return Err(format!("\"{s}\" isn't a size: 512M or 2G")),
    })
}

impl WorldEntry {
    pub fn from_table(mut t: toml::Table) -> Result<WorldEntry, String> {
        let id = str_of(&t, "id")?;
        let at = |e: String| format!("[[world]] {}: {e}", if id.is_empty() { "(no id)" } else { &id });
        // game = "CODE": a mini game from the market, as a pool of copies with
        // no land, always day and nothing else of the base game running;
        // anything the world says itself still wins
        if let Some(v) = t.get("game").cloned() {
            let toml::Value::String(code) = v else { return Err(at("game is the market code of a mini game, in quotes".into())) };
            if code.trim().is_empty() {
                return Err(at("game needs a market code".into()));
            }
            let mut pinned: Vec<toml::Value> = match t.remove("creations") {
                Some(toml::Value::Array(a)) => a,
                Some(_) => return Err(at("creations is a list of market codes".into())),
                None => vec![],
            };
            let code = toml::Value::String(code.trim().to_string());
            if !pinned.contains(&code) {
                pinned.push(code);
            }
            t.insert("creations".into(), toml::Value::Array(pinned));
            for (k, v) in [("base", toml::Value::String("none".into())), ("time", toml::Value::String("noon".into())), ("copies", toml::Value::Integer(3))] {
                t.entry(k).or_insert(v);
            }
            if !t.contains_key("land") && !t.contains_key("seed") {
                t.insert("land".into(), toml::Value::String("void".into()));
            }
        }
        let raw = t.clone();
        let sleep = match t.get("sleep_after") {
            Some(toml::Value::Integer(i)) => *i as u32,
            Some(toml::Value::String(s)) => seconds_of(s).map_err(at)?,
            None => 600,
            Some(_) => return Err(at("sleep_after should be a time like \"10m\"".into())),
        };
        let memory = match t.get("memory") {
            Some(toml::Value::Integer(i)) => *i as u64,
            Some(toml::Value::String(s)) => megabytes_of(s).map_err(at)?,
            None => 0,
            Some(_) => return Err(at("memory should be a size like \"1G\"".into())),
        };
        let budget = match t.get("tick_budget_ms") {
            Some(toml::Value::Integer(i)) => *i as f32,
            Some(toml::Value::Float(f)) => *f as f32,
            None => 0.0,
            Some(_) => return Err(at("tick_budget_ms should be a number".into())),
        };
        let portal = match t.get("portal") {
            Some(toml::Value::Boolean(b)) => *b,
            None => true,
            Some(_) => return Err(at("portal should be true or false".into())),
        };
        let w = WorldEntry {
            folder: str_of(&t, "folder").map_err(at)?,
            remote: str_of(&t, "remote").map_err(at)?,
            trust: str_of(&t, "trust").map_err(at)?,
            portal,
            order: num_of(&t, "order").map_err(at)? as i32,
            sleep_after: sleep,
            inventory_group: str_of(&t, "inventory_group").map_err(at)?,
            group: str_of(&t, "group").map_err(at)?,
            memory_mb: memory,
            tick_budget_ms: budget,
            creations_max: num_of(&t, "creations_max").map_err(at)?.max(0) as usize,
            bring_max_per_player: num_of(&t, "bring_max_per_player").map_err(at)?.max(0) as usize,
            copies: num_of(&t, "copies").map_err(at)?.clamp(0, 64) as u32,
            arcade: t.get("arcade").and_then(|v| v.as_bool()).unwrap_or(false),
            warm: match t.get("warm") {
                Some(toml::Value::Integer(i)) => (*i).clamp(0, 64) as u32,
                None => 1,
                Some(_) => return Err(at("warm should be a number".into())),
            },
            colour: match str_of(&t, "color").map_err(at)? { c if c.is_empty() => str_of(&t, "colour").map_err(at)?, c => c }, // spelling-ok
            id: id.clone(),
            table: toml::Table::new(),
            raw: toml::Table::new(),
        };
        // land = "void": a world with no land, by its seed
        match str_of(&t, "land").map_err(at)?.trim() {
            "" | "world" => {}
            "void" if t.contains_key("seed") => return Err(at("land = \"void\" makes its own seed, so leave seed out".into())),
            "void" => {
                t.insert("seed".into(), toml::Value::Integer(crate::world::VOID_SEED as i64));
            }
            other => return Err(at(format!("land is \"world\" or \"void\", not \"{other}\""))),
        }
        for k in META_KEYS {
            t.remove(*k);
        }
        Ok(WorldEntry { table: t, raw, ..w })
    }

    /// Where its world.toml and save live, from the data folder.
    pub fn folder(&self) -> String {
        if self.folder.is_empty() { format!("worlds/{}", self.id) } else { self.folder.clone() }
    }

    pub fn is_remote(&self) -> bool {
        !self.remote.is_empty()
    }
}

impl Multi {
    /// Takes the many-worlds tables out of a server.toml's table, leaving
    /// the server's own settings.
    pub fn take(t: &mut toml::Table) -> Result<Multi, String> {
        let mut m = Multi::default();
        if let Some(v) = t.remove("world") {
            let toml::Value::Array(list) = v else { return Err("world should be a list: write [[world]] for each".into()) };
            for v in list {
                let toml::Value::Table(t) = v else { return Err("each [[world]] should be a table".into()) };
                m.worlds.push(WorldEntry::from_table(t)?);
            }
        }
        let pools = m.expand_copies()?;
        if let Some(v) = t.remove("lobby") {
            m.lobby = v.try_into().map_err(|e: toml::de::Error| format!("[lobby]: {}", e.message()))?;
        }
        if let Some(v) = t.remove("portal") {
            m.portals = v.try_into().map_err(|e: toml::de::Error| format!("[[portal]]: {}", e.message()))?;
        }
        if let Some(v) = t.remove("peers") {
            m.peers = v.try_into().map_err(|e: toml::de::Error| format!("peers: {}", e.message()))?;
        }
        if let Some(v) = t.remove("world_paths") {
            m.world_paths = v.as_bool().ok_or("world_paths should be true or false")?;
        }
        if let Some(v) = t.remove("fleet") {
            m.fleet = v.try_into().map_err(|e: toml::de::Error| format!("[fleet]: {}", e.message()))?;
        }
        // each pool's one portal, unless a [[portal]] of the same id says more
        for p in pools {
            if !m.portals.iter().any(|q| q.id == p.id) {
                m.portals.push(p);
            }
        }
        m.base = t.clone();
        Ok(m)
    }

    /// Turns each `[[world]]` with `copies` into that many worlds,
    /// `<id>-1` to `<id>-N`, in one group named for it, with their own
    /// folders and ports; the first `warm` of them never sleep. Each pool
    /// gets one portal (`group:<id>`), which sends players to the copy whose
    /// round is filling, or wakes another (`seats::choose`).
    fn expand_copies(&mut self) -> Result<Vec<PortalEntry>, String> {
        let mut out = vec![];
        let mut portals = vec![];
        for w in std::mem::take(&mut self.worlds) {
            if w.copies <= 1 || w.is_remote() {
                out.push(w);
                continue;
            }
            let at = |e: &str| format!("[[world]] {}: {e}", w.id);
            if w.table.contains_key("address") {
                return Err(at("a world with copies can't have an address of its own (its copies are reached by port)"));
            }
            let group = if w.group.is_empty() { w.id.clone() } else { w.group.clone() };
            let text = |k: &str| match w.table.get(k) {
                Some(toml::Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            let name = if text("name").is_empty() { w.id.clone() } else { text("name") };
            portals.push(PortalEntry { id: w.id.clone(), name, about: text("about"), to: format!("group:{group}"), colour: w.colour.clone(), order: w.order, all_ages: None, hidden: !w.portal, game: true });
            for n in 1..=w.copies {
                let mut c = w.clone();
                c.id = format!("{}-{n}", w.id);
                c.folder = if w.folder.is_empty() { String::new() } else { format!("{}-{n}", w.folder) };
                c.group = group.clone();
                c.portal = false;
                c.copies = 1;
                if n <= w.warm {
                    c.sleep_after = 0;
                }
                for k in ["port", "tls_port"] {
                    if let Some(toml::Value::Integer(p)) = w.table.get(k) {
                        c.table.insert(k.into(), toml::Value::Integer(p + n as i64 - 1));
                    }
                }
                c.raw.insert("id".into(), c.id.clone().into());
                // read again (a restart, the console), it's still one copy, not a pool
                c.raw.insert("copies".into(), toml::Value::Integer(1));
                c.raw.insert("group".into(), group.clone().into());
                out.push(c);
            }
        }
        self.worlds = out;
        Ok(portals)
    }

    /// A world with `copies` as the console gives it: its copies, and the one
    /// portal for them. A world with one copy is returned as it is.
    pub fn expand_pool(entry: WorldEntry) -> Result<(Vec<WorldEntry>, Vec<PortalEntry>), String> {
        let mut m = Multi { worlds: vec![entry], ..Default::default() };
        let portals = m.expand_copies()?;
        Ok((m.worlds, portals))
    }

    /// Whether this server runs several worlds (and so a supervisor).
    pub fn many(&self) -> bool {
        !self.worlds.is_empty()
    }

    /// Whether there's a Lobby, and its world id.
    pub fn lobby_id(&self) -> Option<String> {
        match self.lobby.mode {
            LobbyMode::Off => None,
            LobbyMode::World => Some(self.lobby.world.clone()),
            // One world alone needs no Lobby, unless it's in a fleet, whose
            // other nodes' worlds join its portals.
            LobbyMode::Auto if self.worlds.len() < 2 && self.fleet.token.trim().is_empty() => None,
            LobbyMode::Auto | LobbyMode::Creation | LobbyMode::Remote => Some(LOBBY.into()),
        }
    }

    /// The Lobby's address when it's on another server.
    pub fn remote_lobby(&self) -> Option<String> {
        let a = self.lobby.address.trim();
        let a = a.strip_prefix("remote:").unwrap_or(a).trim();
        (self.lobby.mode == LobbyMode::Remote && !a.is_empty()).then(|| a.to_string())
    }

    /// Whether the supervisor makes the Lobby's world itself (it isn't one
    /// of the `[[world]]`s).
    pub fn made_lobby(&self) -> bool {
        matches!(self.lobby.mode, LobbyMode::Auto | LobbyMode::Creation) && self.lobby_id().is_some() && !self.worlds.iter().any(|w| w.id == LOBBY)
    }

    /// Whether the Lobby this server makes is the small plaza in the sea.
    pub fn plaza_lobby(&self) -> bool {
        self.made_lobby() && self.lobby.mode == LobbyMode::Auto && self.lobby.land.trim() != "island"
    }

    /// Every world a worker runs here, the Lobby first when it's made.
    pub fn local(&self) -> Vec<WorldEntry> {
        let mut v = vec![];
        if self.made_lobby() {
            let mut t = toml::Table::new();
            t.insert("name".into(), self.lobby.name.clone().into());
            v.push(WorldEntry { id: LOBBY.into(), portal: false, sleep_after: 0, table: t, ..Default::default() });
        }
        v.extend(self.worlds.iter().filter(|w| !w.is_remote()).cloned());
        v
    }

    /// Whether the Lobby has a map (`[lobby] map`).
    pub fn lobby_has_map(&self) -> bool {
        self.lobby.map.unwrap_or(self.lobby.mode != LobbyMode::Auto)
    }

    /// The world players land in when they name none.
    pub fn front(&self) -> Option<String> {
        if self.lobby.default {
            if let Some(l) = self.lobby_id() {
                return Some(l);
            }
        }
        self.local().first().map(|w| w.id.clone())
    }

    /// Problems worth stopping for.
    pub fn check(&self, base: &ServerConfig) -> Result<(), String> {
        if !matches!(self.lobby.land.trim(), "plaza" | "island") {
            return Err("[lobby] land is \"plaza\" or \"island\"".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut folders = std::collections::BTreeSet::new();
        for w in &self.worlds {
            if w.id.is_empty() {
                return Err("every [[world]] needs an id, like id = \"meadow\"".into());
            }
            if !w.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') || w.id.len() > 32 {
                return Err(format!("[[world]] id \"{}\": use lowercase letters, digits and dashes", w.id));
            }
            if w.id == LOBBY && self.made_lobby() {
                return Err("\"lobby\" is the Lobby's own id; give that world another, or set [lobby] mode = \"world\" with world = \"lobby\"".into());
            }
            if !ids.insert(w.id.clone()) {
                return Err(format!("two worlds have the id \"{}\"", w.id));
            }
            if w.is_remote() {
                if base.list && w.remote.contains("://") && w.remote.split("://").nth(1).is_some_and(|r| r.contains('/')) {
                    return Err(format!("[[world]] {}: a remote address with a path can't be listed", w.id));
                }
                if !(w.trust.is_empty() || w.trust == "market" || w.trust.starts_with("peer:")) {
                    return Err(format!("[[world]] {}: trust is \"market\" or \"peer:<key>\"", w.id));
                }
                continue;
            }
            if !folders.insert(w.folder()) {
                return Err(format!("two worlds share the folder {}", w.folder()));
            }
            // its own settings must make sense on their own
            let c = self.config_for(base, &w.id)?;
            c.check().map_err(|e| format!("[[world]] {}: {e}", w.id))?;
        }
        if self.lobby.mode == LobbyMode::World && !self.worlds.iter().any(|w| w.id == self.lobby.world && !w.is_remote()) {
            return Err(format!("[lobby] world = \"{}\" isn't one of this server's [[world]]s", self.lobby.world));
        }
        if self.lobby.mode == LobbyMode::Remote && self.remote_lobby().is_none() {
            return Err("[lobby] mode = \"remote\" needs address = \"wss://...\", the Lobby's server".into());
        }
        if self.lobby.mode == LobbyMode::Creation && self.lobby.creation.trim().is_empty() {
            return Err("[lobby] mode = \"creation\" needs creation = \"<market code>\"".into());
        }
        let mut groups: BTreeMap<String, bool> = BTreeMap::new();
        for w in self.worlds.iter().filter(|w| !w.inventory_group.is_empty()) {
            let c = self.config_for(base, &w.id)?;
            if let Some(a) = groups.insert(w.inventory_group.clone(), c.all_ages) {
                if a != c.all_ages {
                    return Err(format!("inventory_group \"{}\" mixes worlds for all ages with ones that aren't", w.inventory_group));
                }
            }
        }
        for p in &self.portals {
            if p.id.is_empty() {
                return Err("every [[portal]] needs an id".into());
            }
            let d = Dest::parse(&p.to).map_err(|e| format!("[[portal]] {}: {e}", p.id))?;
            if let Dest::Local(id) = &d {
                if !ids.contains(id) && Some(id.clone()) != self.lobby_id() {
                    return Err(format!("[[portal]] {} goes to \"{id}\", which isn't a world here", p.id));
                }
            }
        }
        for k in &self.peers {
            if !looks_like_public(k) {
                return Err(format!("peers: \"{k}\" isn't a server's public key (potluck-server --fleet-key shows one)"));
            }
        }
        let ports = self.ports(base);
        let mut seen = std::collections::BTreeSet::new();
        for (id, p) in &ports {
            if !seen.insert(*p) {
                return Err(format!("two worlds would use port {p} (set port in [[world]] {id})"));
            }
        }
        Ok(())
    }

    /// The settings one world runs with: the server's, then its own over them.
    pub fn config_for(&self, base: &ServerConfig, id: &str) -> Result<ServerConfig, String> {
        let local = self.local();
        let Some(w) = local.iter().find(|w| w.id == id) else { return Err(format!("no world \"{id}\" here")) };
        let mut t = self.base.clone();
        for (k, v) in &w.table {
            t.insert(k.clone(), v.clone());
        }
        let mut c: ServerConfig = toml::Value::Table(t).try_into().map_err(|e: toml::de::Error| format!("[[world]] {id}: {}", e.message()))?;
        c.multi = Multi::default();
        // every world of a fleet node is official, not just the supervisor
        c.official = !self.fleet.token.trim().is_empty();
        // what the command line said wins for every world, as it does for one
        c.max_players = if w.table.contains_key("max_players") { c.max_players } else { base.max_players };
        c.market = base.market.clone();
        c.cert = base.cert.clone();
        c.key = base.key.clone();
        let ports = self.ports(base);
        if let Some((_, p)) = ports.iter().find(|(i, _)| i == id) {
            c.port = *p;
        }
        c.tls_port = self.tls_ports(base).into_iter().find(|(i, _)| i == id).map(|(_, p)| p);
        if !w.table.contains_key("address") {
            c.address = self.address_of(base, id);
        }
        // a world beside others is announced as itself
        c.beacon = c.beacon && Some(id.to_string()) == self.front();
        if Some(id.to_string()) == self.lobby_id() {
            // the Lobby is a place to meet and choose: nothing to build or fight
            if !w.table.contains_key("build") {
                c.build = false;
            }
            if !w.table.contains_key("danger") {
                c.danger = crate::script::Danger::Peaceful;
            }
            if !w.table.contains_key("mode") {
                c.mode = crate::hosting::Mode::Creative;
            }
            c.pvp = false;
            // a Lobby with no map has no going to spots either; ops still may
            if !self.lobby_has_map() && !w.table.contains_key("teleport") {
                c.teleport = false;
            }
            if !w.table.contains_key("name") && !self.lobby.name.is_empty() {
                c.name = self.lobby.name.clone();
            }
        }
        if !w.table.contains_key("seed") && !self.base.contains_key("seed") {
            c.seed = base.seed;
        }
        if self.plaza_lobby() && id == LOBBY && !w.table.contains_key("seed") {
            c.seed = crate::world::PLAZA_SEED;
        }
        Ok(c)
    }

    /// Each local world's plain port: the front world has the server's own,
    /// the rest count up from it unless they set one.
    pub fn ports(&self, base: &ServerConfig) -> Vec<(String, u16)> {
        let front = self.front();
        let mut next = base.port.saturating_add(1);
        let mut v = vec![];
        for w in self.local() {
            let p = match w.table.get("port") {
                Some(toml::Value::Integer(i)) => *i as u16,
                _ if Some(w.id.clone()) == front => base.port,
                _ => {
                    let p = next;
                    next = next.saturating_add(1);
                    p
                }
            };
            v.push((w.id.clone(), p));
        }
        v
    }

    /// Each local world's TLS port, when the server serves TLS.
    pub fn tls_ports(&self, base: &ServerConfig) -> Vec<(String, u16)> {
        let Some(tls) = base.tls_port else { return vec![] };
        let front = self.front();
        let mut next = tls.saturating_add(1);
        let mut v = vec![];
        for w in self.local() {
            let p = match w.table.get("tls_port") {
                Some(toml::Value::Integer(i)) => *i as u16,
                _ if Some(w.id.clone()) == front => tls,
                _ => {
                    let p = next;
                    next = next.saturating_add(1);
                    p
                }
            };
            v.push((w.id.clone(), p));
        }
        v
    }

    /// The address players use for a local world. With the server's own
    /// address known, the same host with the world's port; without it, a
    /// port alone (":47127"), which the game reads as "the host I'm on".
    pub fn address_of(&self, base: &ServerConfig, id: &str) -> String {
        if let Some(w) = self.local().iter().find(|w| w.id == id) {
            if let Some(toml::Value::String(a)) = w.table.get("address") {
                return a.clone();
            }
        }
        // paths are the proxy's doing, and a proxy means wss: at a plain ws
        // address the front world answers every path itself, so a world is
        // reached at its own port there
        let plain = base.address.starts_with("ws://") || base.address.starts_with("http://");
        if self.world_paths && !plain && !base.address.is_empty() && Some(id.to_string()) != self.front() {
            if let Some((_, port)) = self.ports(base).into_iter().find(|(i, _)| i == id) {
                return path_address(&base.address, port);
            }
        }
        let secure = base.address.starts_with("wss://") || base.address.starts_with("https://");
        let port = if secure { self.tls_ports(base).into_iter().find(|(i, _)| i == id).map(|(_, p)| p) } else { None }.or_else(|| self.ports(base).into_iter().find(|(i, _)| i == id).map(|(_, p)| p)).unwrap_or(base.port);
        if Some(id.to_string()) == self.front() && !base.address.is_empty() {
            return base.address.clone();
        }
        if base.address.is_empty() {
            return format!(":{port}");
        }
        let (scheme, rest) = base.address.split_once("://").map_or(("", base.address.as_str()), |(s, r)| (s, r));
        let host = rest.split('/').next().unwrap_or("");
        // a host may be [v6]:port, a name:port or a bare name
        let host = if host.starts_with('[') { host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default() } else { host.split(':').next().unwrap_or("").to_string() };
        if scheme.is_empty() { format!("{host}:{port}") } else { format!("{scheme}://{host}:{port}") }
    }

    /// The portals the server offers, before anything about them is known
    /// live: one for every world (but the Lobby), then `[[portal]]`s, which
    /// rename one with the same id.
    pub fn portal_list(&self, base: &ServerConfig) -> Vec<Portal> {
        let mut v: Vec<Portal> = vec![];
        let lobby = self.lobby_id();
        for w in self.local().iter().chain(self.worlds.iter().filter(|w| w.is_remote())) {
            let c = if w.is_remote() { None } else { self.config_for(base, &w.id).ok() };
            let name = c.as_ref().map(|c| c.name.clone()).or_else(|| match w.table.get("name") {
                Some(toml::Value::String(s)) => Some(s.clone()),
                _ => None,
            }).unwrap_or_else(|| w.id.clone());
            let about = c.as_ref().map(|c| c.about.clone()).or_else(|| match w.table.get("about") {
                Some(toml::Value::String(s)) => Some(s.clone()),
                _ => None,
            }).unwrap_or_default();
            let is_lobby = Some(w.id.clone()) == lobby;
            v.push(Portal {
                id: w.id.clone(),
                name,
                about,
                to: if w.is_remote() { Dest::Remote(w.remote.clone()) } else { Dest::Local(w.id.clone()) },
                address: if w.is_remote() { w.remote.clone() } else { self.address_of(base, &w.id) },
                state: if w.is_remote() { State::Unknown } else { State::Asleep },
                players: 0,
                max: c.as_ref().map(|c| c.max_players).unwrap_or(0),
                mode: c.as_ref().map(|c| mode_word(c.mode).to_string()).unwrap_or_default(),
                danger: c.as_ref().map(|c| c.danger.as_str().to_string()).unwrap_or_default(),
                all_ages: c.as_ref().map(|c| c.all_ages).unwrap_or(false),
                order: w.order,
                colour: w.colour.clone(),
                hidden: !w.portal || is_lobby,
                lobby: is_lobby,
                trust: w.trust.clone(),
                group: w.group.clone(),
                protocol: if w.is_remote() { 0 } else { crate::net::PROTOCOL },
                plaza: is_lobby && self.lobby.mode == LobbyMode::Auto,
                round: String::new(),
                seats: 0,
                // a copy in a pool is a mini game's
                game: !w.group.is_empty(),
            });
        }
        // a Lobby on another server: the way back goes there
        if self.lobby.mode == LobbyMode::Remote {
            if let Some(a) = self.remote_lobby() {
                v.push(Portal {
                    id: LOBBY.into(),
                    name: self.lobby.name.clone(),
                    to: Dest::Remote(a.clone()),
                    address: a,
                    state: State::Unknown,
                    all_ages: true,
                    hidden: true,
                    lobby: true,
                    order: i32::MIN,
                    ..Default::default()
                });
            }
        }
        for p in &self.portals {
            let Ok(to) = Dest::parse(&p.to) else { continue };
            let base_portal = match &to {
                Dest::Local(id) => v.iter().find(|q| &q.id == id).cloned(),
                _ => None,
            };
            let mut q = base_portal.unwrap_or(Portal {
                id: p.id.clone(),
                address: match &to {
                    Dest::Remote(a) => remote_parts(a).0.to_string(),
                    _ => String::new(),
                },
                to: to.clone(),
                state: State::Unknown,
                ..Default::default()
            });
            q.id = p.id.clone();
            if !p.name.is_empty() {
                q.name = p.name.clone();
            }
            if q.name.is_empty() {
                q.name = p.id.clone();
            }
            if !p.about.is_empty() {
                q.about = p.about.clone();
            }
            if !p.colour.is_empty() {
                q.colour = p.colour.clone();
            }
            if let Dest::Group(g) = &to {
                q.group = g.clone();
            }
            q.game = p.game || matches!(to, Dest::Group(_));
            q.order = p.order;
            q.hidden = p.hidden;
            if let Some(a) = p.all_ages {
                // only narrows: a remote world counts for all ages when the
                // market says so, never on this file's word alone
                q.all_ages = q.all_ages && a;
            }
            v.retain(|o| o.id != q.id);
            v.push(q);
        }
        v.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        v
    }
}

pub fn mode_word(m: crate::hosting::Mode) -> &'static str {
    match m {
        crate::hosting::Mode::Choose => "choose",
        crate::hosting::Mode::Survival => "survival",
        crate::hosting::Mode::Creative => "creative",
    }
}

/// How a portal's world is doing.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Open,
    Full,
    /// Saved and stopped; going there wakes it.
    Asleep,
    Waking,
    /// Not answering.
    Down,
    /// Runs another version of the game.
    Mismatch,
    /// Closed for now by its operators.
    Maintenance,
    #[default]
    Unknown,
}

impl State {
    /// Whether going there can work now (or after waking).
    pub fn enterable(self) -> bool {
        matches!(self, State::Open | State::Asleep | State::Waking | State::Unknown)
    }

    pub fn word(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Full => "full",
            State::Asleep => "asleep",
            State::Waking => "waking",
            State::Down => "down",
            State::Mismatch => "another version",
            State::Maintenance => "maintenance",
            State::Unknown => "",
        }
    }
}

/// A portal as the server knows it now.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Portal {
    pub id: String,
    pub name: String,
    pub about: String,
    pub to: Dest,
    /// Where players go: a local world's address, or the remote one.
    pub address: String,
    pub state: State,
    pub players: usize,
    pub max: usize,
    /// "survival", "creative" or "choose".
    pub mode: String,
    /// "peaceful", "gentle", "normal" or "hard", "" when not known.
    #[serde(default)]
    pub danger: String,
    pub all_ages: bool,
    pub order: i32,
    pub colour: String,
    pub hidden: bool,
    /// The Lobby itself.
    pub lobby: bool,
    #[serde(default)]
    pub trust: String,
    #[serde(default)]
    pub group: String,
    /// The protocol it runs, 0 when not known.
    #[serde(default)]
    pub protocol: u32,
    /// The Lobby the server makes itself (`[lobby] mode = "auto"`), where
    /// the base Lobby creation builds its plaza of portals.
    #[serde(default)]
    pub plaza: bool,
    /// Where its mini game's round is, "" when it has none (`game.round`).
    #[serde(default)]
    pub round: String,
    /// How many one round takes (`game.round`'s `max`), 0 when not known.
    #[serde(default)]
    pub seats: usize,
    /// A mini game (`PortalEntry::game`), stood apart from the worlds.
    #[serde(default)]
    pub game: bool,
}

impl Default for Dest {
    fn default() -> Self {
        Dest::Local(String::new())
    }
}

/// A portal as a player's game sees it (`Msg::Portals`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct View {
    pub id: String,
    pub name: String,
    pub about: String,
    pub state: State,
    pub players: usize,
    pub max: usize,
    pub mode: String,
    pub all_ages: bool,
    pub colour: String,
    /// The world this player is in now.
    pub here: bool,
    /// Why this player can't go, in words, or empty.
    pub why_not: String,
}

/// Why a player can't go through a portal, if they can't.
pub fn why_not(p: &Portal, young: bool, op: bool) -> Option<String> {
    if young && !p.all_ages {
        return Some("That world isn't for all ages.".into());
    }
    match p.state {
        State::Full if !op => Some(format!("{} is full.", p.name)),
        State::Down => Some(format!("{} isn't answering right now.", p.name)),
        State::Mismatch => Some(format!("{} runs a different version of Potluck.", p.name)),
        State::Maintenance if !op => Some(format!("{} is closed for maintenance.", p.name)),
        _ if p.protocol != 0 && p.protocol != crate::net::PROTOCOL => Some(format!("{} runs a different version of Potluck.", p.name)),
        _ => None,
    }
}

/// What one player sees of the portals: younger players see only worlds
/// for all ages (the others are left out, not greyed).
pub fn views(list: &[Portal], here: &str, young: bool, op: bool) -> Vec<View> {
    list.iter()
        .filter(|p| !p.hidden || p.lobby)
        .filter(|p| !young || p.all_ages)
        .map(|p| View {
            id: p.id.clone(),
            name: p.name.clone(),
            about: p.about.clone(),
            state: p.state,
            players: p.players,
            max: p.max,
            mode: p.mode.clone(),
            all_ages: p.all_ages,
            colour: p.colour.clone(),
            here: p.id == here || matches!(&p.to, Dest::Local(id) if id == here),
            why_not: why_not(p, young, op).unwrap_or_default(),
        })
        .collect()
}

/// Who a ticket carries from one world to another.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ticket {
    /// The world it's for: a local world's id, or a remote server's address.
    pub to: String,
    pub name: String,
    #[serde(default)]
    pub handle: Option<String>,
    #[serde(default)]
    pub young: bool,
    /// The world they came from.
    #[serde(default)]
    pub from: String,
    /// The party they're with, whose seats are held where they go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<crate::seats::Party>,
    pub exp: i64,
    pub nonce: String,
    /// The signer's public key, which the receiver must trust.
    pub key: String,
}

/// A server's signing key: Ed25519, kept in fleet.key in the data folder.
#[derive(Clone)]
pub struct Signer {
    key: ed25519_dalek::SigningKey,
}

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Signer({})", self.public())
    }
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

/// Whether text has the shape of a server's public key.
pub fn looks_like_public(s: &str) -> bool {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s.trim()).map(|b| b.len() == 32).unwrap_or(false)
}

impl Signer {
    pub fn from_secret(text: &str) -> Option<Signer> {
        use base64::Engine;
        let b = base64::engine::general_purpose::STANDARD.decode(text.trim()).ok()?;
        let b: [u8; 32] = b.try_into().ok()?;
        Some(Signer { key: ed25519_dalek::SigningKey::from_bytes(&b) })
    }

    pub fn new() -> Signer {
        let mut b = [0u8; 32];
        getrandom::fill(&mut b).expect("random bytes");
        Signer { key: ed25519_dalek::SigningKey::from_bytes(&b) }
    }

    /// The one in `dir/fleet.key`, made the first time.
    pub fn load_or_make(dir: &std::path::Path) -> std::io::Result<Signer> {
        use base64::Engine;
        let path = dir.join("fleet.key");
        if let Some(s) = std::fs::read_to_string(&path).ok().and_then(|t| Signer::from_secret(&t)) {
            return Ok(s);
        }
        let s = Signer::new();
        std::fs::create_dir_all(dir)?;
        let text = base64::engine::general_purpose::STANDARD.encode(s.key.to_bytes());
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?;
            f.write_all(format!("{text}\n").as_bytes())?;
        }
        #[cfg(not(unix))]
        std::fs::write(&path, format!("{text}\n"))?;
        Ok(s)
    }

    pub fn public(&self) -> String {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(self.key.verifying_key().to_bytes())
    }

    pub fn sign(&self, text: &str) -> String {
        use base64::Engine;
        use ed25519_dalek::Signer as _;
        base64::engine::general_purpose::STANDARD.encode(self.key.sign(text.as_bytes()).to_bytes())
    }

    /// A ticket for a player, good for `TICKET_SECONDS`.
    pub fn ticket(&self, to: &str, name: &str, handle: Option<&str>, young: bool, from: &str, party: Option<&crate::seats::Party>) -> String {
        use base64::Engine;
        let t = Ticket {
            to: to.into(),
            name: name.into(),
            handle: handle.map(|h| h.to_string()),
            young,
            from: from.into(),
            party: party.cloned(),
            exp: now() + TICKET_SECONDS,
            nonce: nonce(),
            key: self.public(),
        };
        let json = serde_json::to_string(&t).unwrap_or_default();
        let sig = self.sign(&json);
        let sig = base64::engine::general_purpose::STANDARD.decode(sig).unwrap_or_default();
        format!("{}.{}", b64().encode(json), b64().encode(sig))
    }
}

impl Default for Signer {
    fn default() -> Self {
        Signer::new()
    }
}

fn nonce() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Opens a ticket: signed by a key in `trusted`, for `me` (a world id or
/// this server's address), not run out, and not seen before.
/// A remote destination's address and the world asked for there:
/// `wss://host#bedwars` is the world (or pool) `bedwars` on the server at
/// `wss://host`, which sends the player on to it; no `#` asks for none.
pub fn remote_parts(a: &str) -> (&str, &str) {
    match a.split_once('#') {
        Some((addr, world)) => (addr.trim(), world.trim()),
        None => (a.trim(), ""),
    }
}

pub fn open_ticket(text: &str, trusted: &[String], me: &[String], seen: &mut BTreeMap<String, i64>) -> Result<Ticket, &'static str> {
    use base64::Engine;
    let (body, sig) = text.rsplit_once('.').ok_or("that isn't a ticket")?;
    let json = b64().decode(body).map_err(|_| "that isn't a ticket")?;
    let json = String::from_utf8(json).map_err(|_| "that isn't a ticket")?;
    let sig = b64().decode(sig).map_err(|_| "that isn't a ticket")?;
    let sig = base64::engine::general_purpose::STANDARD.encode(sig);
    let t: Ticket = serde_json::from_str(&json).map_err(|_| "that isn't a ticket")?;
    if !trusted.iter().any(|k| k == &t.key) {
        return Err("that ticket is from a server this one doesn't trust");
    }
    if !crate::share::verify(&t.key, &json, &sig) {
        return Err("that ticket wasn't signed by its server");
    }
    if t.exp < now() {
        return Err("that ticket ran out; go through the portal again");
    }
    if !me.iter().any(|m| m == &t.to || (!m.is_empty() && same_address(m, &t.to))) {
        return Err("that ticket is for another world");
    }
    let n = now();
    seen.retain(|_, exp| *exp >= n);
    if seen.contains_key(&t.nonce) {
        return Err("that ticket was used already");
    }
    seen.insert(t.nonce.clone(), t.exp);
    Ok(t)
}

/// What a running world asks of the supervisor, and what it's told
/// (one JSON per line over the control socket).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Up {
    Hello { world: String, pid: u32 },
    Status(WorldStatus),
    /// A player wants to go to a world that's asleep.
    Wake(String),
    /// Seats kept in another world for a party on its way there.
    Hold(crate::seats::Hold),
    /// What a console command said.
    Reply { id: u64, text: String },
    /// The world saved (after an autosave or before stopping).
    Saved,
    /// Scores creations kept since the last word (`game.score`, `game.add`):
    /// the supervisor keeps the server's boards and sends them to the market.
    Scores(Vec<Scored>),
    /// Players' progress to open, keep or give back (`saves.rs`).
    Saves(Vec<crate::saves::Ask>),
}

/// One score a creation kept in a world, for the server's boards.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Scored {
    /// How the market knows the creation: "base:<id>" or "code:<code>".
    pub creation: String,
    pub board: String,
    pub lower: bool,
    /// Added to the player's count (`game.add`), not a best.
    pub add: bool,
    pub name: String,
    pub handle: Option<String>,
    pub value: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Down {
    Portals(Vec<Portal>),
    /// Save and stop.
    Stop,
    /// A line for every player, from the server's staff.
    Broadcast(String),
    /// A command to run as the console, as an op would.
    Command { id: u64, line: String },
    /// Send this player away (they're in another world of this server now).
    Kick { name: String, why: String },
    /// Seats to keep here for a party on its way.
    Hold(crate::seats::Hold),
    /// What the market said about players' progress.
    Saves(Vec<crate::saves::Answer>),
    /// Closed for maintenance until a time (0: open again), with a note.
    Maintenance { until: i64, note: String },
}

/// How a world is doing, every few seconds.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct WorldStatus {
    pub players: usize,
    pub max: usize,
    /// Players who aren't AI players.
    pub humans: usize,
    /// Who's here: names, and handles of signed-in players who aren't young
    /// (the fleet counts unique players by a salted hash of the handle).
    pub names: Vec<String>,
    pub handles: Vec<String>,
    /// Younger players here, counted only.
    pub young: usize,
    pub tick_ms: f32,
    pub tick_ms_max: f32,
    pub rss_mb: f32,
    pub bytes_per_second: usize,
    pub creatures: usize,
    pub creations: usize,
    /// Players who came through a portal, and left through one, since the last.
    pub came: usize,
    pub went: usize,
    /// Where its mini game's round is (`game.round`): "waiting",
    /// "starting", "playing" or "ending", "" with none.
    #[serde(default)]
    pub round: String,
    /// How many one round takes, 0 when it hasn't said.
    #[serde(default)]
    pub seats: usize,
}

/// What a world's worker knows of the others, shared with its `Rules`.
#[derive(Default, Debug)]
pub struct LinkState {
    /// This world's id.
    pub here: String,
    pub lobby: Option<String>,
    pub back: bool,
    /// This world is a Lobby with no map.
    pub no_map: bool,
    pub portals: Vec<Portal>,
    /// Keys whose tickets this world takes: its own server's and its peers'.
    pub trusted: Vec<String>,
    /// Ids and addresses a ticket may be for, to come in here.
    pub me: Vec<String>,
    pub seen: BTreeMap<String, i64>,
    /// To the supervisor.
    pub outbox: Vec<Up>,
    /// Players waiting for a world to wake: (player, portal, since).
    pub waiting: Vec<(u32, String, f64)>,
    /// Seats kept for parties: in the worlds this one sent them to, and
    /// here for those sent here (`to` is this world).
    pub holds: Vec<crate::seats::Hold>,
    /// Who came into this world with a party lately (its number, a name and
    /// when): they can be here before the hold for them is.
    pub sat: Vec<(String, String, i64)>,
    /// What the market said about players' progress.
    pub saves: Vec<crate::saves::Answer>,
    /// The market keeps players' progress for this server (it's one of ours).
    pub ours: bool,
    /// Closed for maintenance until (unix seconds), and why.
    pub maintenance: Option<(i64, String)>,
    /// Lines from staff for every player.
    pub broadcasts: Vec<String>,
    /// Console commands to run: (id, line).
    pub commands: Vec<(u64, String)>,
    /// Players to send away: (name, why).
    pub kicks: Vec<(String, String)>,
    pub came: usize,
    pub went: usize,
    /// Set when the portals changed and players should hear.
    pub changed: bool,
    /// Ask the world to save and stop.
    pub stop: bool,
    /// This world's limits.
    pub tick_budget_ms: f32,
    pub creations_max: usize,
    pub bring_max_per_player: usize,
    /// Worlds that share what players carry, and where it's kept.
    pub inventory_group: String,
    pub groups_dir: Option<std::path::PathBuf>,
}

#[derive(Clone, Default, Debug)]
pub struct Link {
    pub state: Arc<Mutex<LinkState>>,
    pub signer: Option<Signer>,
}

impl PartialEq for Link {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.state, &other.state)
    }
}

impl Link {
    /// The portal a player means by an id or a name: "lobby" for the Lobby.
    pub fn find(&self, what: &str) -> Option<Portal> {
        let s = self.state.lock().unwrap();
        let what = what.trim().to_lowercase();
        if what == LOBBY {
            let l = s.lobby.clone()?;
            return s.portals.iter().find(|p| p.id == l || p.lobby).cloned();
        }
        s.portals.iter().find(|p| p.id.to_lowercase() == what).or_else(|| s.portals.iter().find(|p| p.name.to_lowercase() == what)).cloned()
    }

    /// Which world a portal leads to now, for a player or their whole party.
    pub fn choose(&self, to: &Portal, party: Option<&crate::seats::Party>) -> Result<Portal, String> {
        let s = self.state.lock().unwrap();
        crate::seats::choose(&s.portals, to, &s.holds, party, now())
    }

    /// Someone of a party came into this world: one seat less to keep.
    pub fn seated(&self, party: Option<&crate::seats::Party>, name: &str) {
        let Some(party) = party else { return };
        let mut s = self.state.lock().unwrap();
        let here = s.here.clone();
        s.holds.iter_mut().filter(|h| h.to == here && h.party.id == party.id).for_each(|h| {
            h.who.insert(name.to_lowercase());
        });
        let now = crate::hosting::now();
        s.sat.retain(|(_, _, at)| now - at < crate::seats::HOLD);
        s.sat.push((party.id.clone(), name.to_lowercase(), now));
    }

    pub fn here(&self) -> String {
        self.state.lock().unwrap().here.clone()
    }

    pub fn views(&self, young: bool, op: bool) -> (Vec<View>, bool, bool) {
        let s = self.state.lock().unwrap();
        let in_lobby = s.lobby.as_deref() == Some(s.here.as_str());
        (views(&s.portals, &s.here, young, op), in_lobby, s.lobby.is_some() && s.back)
    }

    /// Whether players here see a map.
    pub fn has_map(&self) -> bool {
        !self.state.lock().unwrap().no_map
    }
}

/// "HH:MM" of a unix time, in UTC.
pub fn clock_utc(t: i64) -> String {
    let secs = t.rem_euclid(86_400);
    format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

/// The ports worlds made from the fleet's console take, which the snaps'
/// proxies pass `/w/<port>` to (with the ports before them that server.toml's
/// worlds count up from).
pub const MADE_PORTS: std::ops::RangeInclusive<u16> = 47130..=47179;

/// A world on a server's own name, by its port: `wss://host/w/47130`.
pub fn path_address(base: &str, port: u16) -> String {
    let (scheme, rest) = base.split_once("://").map_or(("", base), |(s, r)| (s, r));
    let host = rest.split('/').next().unwrap_or("");
    let scheme = if scheme.is_empty() { "wss" } else { scheme };
    format!("{scheme}://{host}/w/{port}")
}

/// The settings of a world the fleet's console may set: for these its word
/// is the whole of it (one left out is the server's own), over server.toml's.
pub const CONSOLE_KEYS: &[&str] = &[
    "name", "about", "mode", "danger", "max_players", "all_ages", "join", "allow", "ops", "ban", "bring", "build", "pvp",
    "keep_inventory", "kit", "cheats", "creation_developers", "fire_spreads", "mob_griefing", "teleport", "chat", "screens", "time", "weather",
    "creations", "seed", "sleep_after", "address",
];

impl Multi {
    /// Adds what the console keeps for this server (`fleet-worlds.toml`):
    /// worlds of its own, and new settings for worlds already listed, whose
    /// id, port, address and folder stay as they were.
    pub fn take_given(&mut self, given: &[WorldEntry]) {
        for g in given {
            let Some(at) = self.worlds.iter().position(|w| w.id == g.id) else {
                self.worlds.push(g.clone());
                // a pool the console made: its copies share one gate
                if !g.group.is_empty() && !g.is_remote() && !self.portals.iter().any(|p| p.id == g.group) {
                    let text = |k: &str| match g.raw.get(k) {
                        Some(toml::Value::String(s)) => s.clone(),
                        _ => String::new(),
                    };
                    let shown = !matches!(g.raw.get("portal"), Some(toml::Value::Boolean(false)));
                    self.portals.push(PortalEntry { id: g.group.clone(), name: text("name"), about: text("about"), to: format!("group:{}", g.group), colour: g.colour.clone(), order: g.order, all_ages: None, hidden: !shown, game: true });
                }
                continue;
            };
            if self.worlds[at].is_remote() {
                continue;
            }
            let mut t = self.worlds[at].raw.clone();
            for k in CONSOLE_KEYS {
                t.remove(*k);
            }
            for (k, v) in &g.raw {
                if CONSOLE_KEYS.contains(&k.as_str()) {
                    t.insert(k.clone(), v.clone());
                }
            }
            match WorldEntry::from_table(t) {
                Ok(w) => self.worlds[at] = w,
                Err(e) => eprintln!("potluck-server: the console's settings for {} didn't read: {e}", g.id),
            }
        }
    }
}

/// Where a `Msg::Go` sends a player, from the address they're at now: an
/// address that starts with `:` is another port on the same host.
pub fn resolve(current: &str, to: &str) -> String {
    let Some(port) = to.strip_prefix(':') else { return to.to_string() };
    let (scheme, rest) = match current.split_once("://") {
        Some((s, r)) => (format!("{s}://"), r),
        None => (String::new(), current),
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if let Some(end) = host_port.strip_prefix('[').and_then(|h| h.find(']')) {
        &host_port[..end + 2]
    } else {
        host_port.rsplit_once(':').map(|(h, _)| h).unwrap_or(host_port)
    };
    let host = if host.is_empty() { "127.0.0.1" } else { host };
    format!("{scheme}{host}:{port}")
}

/// Moves what a player carries between worlds of one inventory group: the
/// group keeps one file per group in the server's data folder, by name.
pub mod inventory {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use crate::script::Carried;

    fn file(dir: &Path, group: &str) -> PathBuf {
        let safe: String = group.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        dir.join(format!("{safe}.json"))
    }

    /// What the group keeps, by player name (things by name, so ids can differ).
    pub fn load(dir: &Path, group: &str) -> BTreeMap<String, Carried> {
        std::fs::read_to_string(file(dir, group)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// What a player carries in the group, if the group knows.
    pub fn take(dir: &Path, group: &str, name: &str) -> Option<Carried> {
        load(dir, group).get(&name.to_lowercase()).cloned()
    }

    /// Keeps what a player carries, for the group's next world.
    pub fn put(dir: &Path, group: &str, name: &str, carried: Carried) {
        let _ = std::fs::create_dir_all(dir);
        let mut all = load(dir, group);
        all.insert(name.to_lowercase(), carried);
        let path = file(dir, group);
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        if std::fs::write(&tmp, serde_json::to_string(&all).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::ServerConfig;

    const TWO: &str = r#"
name = "Fleet"
port = 47126
address = "wss://lobby.example.org"

[[world]]
id = "meadow"
name = "Meadow"
mode = "survival"
all_ages = true
address = "wss://meadow.example.org"

[[world]]
id = "wilds"
name = "The Wilds"
max_players = 20
"#;

    const POOL: &str = r#"
name = "Games"
port = 47160

[[world]]
id = "bedwars"
name = "Bed Wars"
base = "only"
base_only = ["bedwars"]
copies = 3
warm = 1
sleep_after = "5m"
"#;

    #[test]
    fn a_game_from_the_market_is_one_line_of_a_pool() {
        let c = ServerConfig::parse("name = \"Games\"\nport = 47160\n\n[[world]]\nid = \"tag\"\nname = \"Tag\"\ngame = \"ABCD-1234\"\n").unwrap();
        c.check().unwrap();
        let ids: Vec<String> = c.multi.local().iter().map(|w| w.id.clone()).collect();
        assert_eq!(ids, ["lobby", "tag-1", "tag-2", "tag-3"], "copies by default");
        let one = c.multi.config_for(&c, "tag-2").unwrap();
        assert_eq!(one.seed, crate::world::VOID_SEED, "no land");
        assert_eq!(one.creations, vec!["ABCD-1234".to_string()], "the game is pinned from the market");
        assert_eq!(one.base, "none");
        assert!(one.held_time().is_some(), "always day");
        // what the world says itself wins
        let c = ServerConfig::parse("name = \"G\"\nport = 47160\n\n[[world]]\nid = \"tag\"\ngame = \"X\"\ncopies = 1\ntime = \"night\"\n").unwrap();
        assert_eq!(c.multi.local().len(), 1, "one copy, no Lobby for a lone world");
        assert!(ServerConfig::parse("name = \"G\"\nport = 47160\n\n[[world]]\nid = \"tag\"\ngame = 5\n").is_err());
    }

    #[test]
    fn copies_make_a_pool_with_one_portal() {
        let c = ServerConfig::parse(POOL).unwrap();
        c.check().unwrap();
        let m = &c.multi;
        let ids: Vec<String> = m.local().iter().map(|w| w.id.clone()).collect();
        assert_eq!(ids, ["lobby", "bedwars-1", "bedwars-2", "bedwars-3"]);
        let w: Vec<&WorldEntry> = m.worlds.iter().collect();
        assert!(w.iter().all(|w| w.group == "bedwars" && !w.portal));
        assert_eq!(w.iter().map(|w| w.sleep_after).collect::<Vec<_>>(), [0, 300, 300], "only the first stays warm");
        assert_eq!(w.iter().map(|w| w.folder()).collect::<Vec<_>>(), ["worlds/bedwars-1", "worlds/bedwars-2", "worlds/bedwars-3"]);
        assert_eq!(m.config_for(&c, "bedwars-2").unwrap().name, "Bed Wars");
        let list = m.portal_list(&c);
        let shown: Vec<&Portal> = list.iter().filter(|p| !p.hidden).collect();
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].id.as_str(), shown[0].name.as_str()), ("bedwars", "Bed Wars"));
        assert_eq!(shown[0].to, Dest::Group("bedwars".into()));
        // an address of its own can't be copied
        let bad = POOL.replace("copies = 3", "copies = 3\naddress = \"wss://b.example.org\"");
        assert!(ServerConfig::parse(&bad).is_err());
    }

    #[test]
    fn a_pool_the_console_gives_keeps_its_copies_and_one_gate() {
        let t: toml::Table = toml::from_str("id = \"sky\"\nname = \"Sky Wars\"\ncopies = 2\nwarm = 1\ngame = \"ABCD2345\"").unwrap();
        let (copies, portals) = Multi::expand_pool(WorldEntry::from_table(t).unwrap()).unwrap();
        assert_eq!(copies.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["sky-1", "sky-2"]);
        assert_eq!(portals.len(), 1);
        // given back from fleet-worlds.toml, they come with the gate
        let mut m = Multi::default();
        m.take_given(&copies);
        assert_eq!(m.worlds.len(), 2);
        assert_eq!(m.portals.iter().map(|p| (p.id.as_str(), p.to.as_str(), p.name.as_str())).collect::<Vec<_>>(), [("sky", "group:sky", "Sky Wars")]);
    }

    #[test]
    fn void_land_is_a_seed_every_copy_shares() {
        let c = ServerConfig::parse(&POOL.replace("copies = 3", "copies = 3\nland = \"void\"")).unwrap();
        c.check().unwrap();
        for id in ["bedwars-1", "bedwars-3"] {
            assert_eq!(c.multi.config_for(&c, id).unwrap().seed, crate::world::VOID_SEED, "{id}");
        }
        assert_ne!(c.multi.config_for(&c, "lobby").unwrap().seed, crate::world::VOID_SEED);
        assert!(ServerConfig::parse(&POOL.replace("copies = 3", "copies = 3\nland = \"void\"\nseed = 5")).is_err());
        assert!(ServerConfig::parse(&POOL.replace("copies = 3", "copies = 3\nland = \"moon\"")).is_err());
        // nothing anywhere, island or wild
        for k in [bevy::math::IVec2::new(5, 5), bevy::math::IVec2::new(40, -20)] {
            assert!((crate::world::MIN_Y..128).all(|y| crate::world::column(crate::world::VOID_SEED, k).get(3, y, 3) == crate::blocks::AIR));
        }
    }

    #[test]
    fn a_pool_fills_one_round_before_waking_another() {
        let member = |id: &str, state: State, players: usize, round: &str| Portal { id: id.into(), name: id.into(), to: Dest::Local(id.into()), group: "bw".into(), state, players, max: 16, round: round.into(), ..Default::default() };
        let door = Portal { id: "bw".into(), name: "Bed Wars".into(), to: Dest::Group("bw".into()), ..Default::default() };
        let pick = |list: Vec<Portal>| crate::seats::choose(&list, &door, &[], None, 0).ok().map(|p| p.id);
        // the fullest copy still waiting or counting down
        assert_eq!(pick(vec![member("bw-1", State::Open, 2, "waiting"), member("bw-2", State::Open, 5, "starting"), member("bw-3", State::Asleep, 0, "")]).as_deref(), Some("bw-2"));
        // every copy playing: one waking takes the next, else one asleep wakes
        assert_eq!(pick(vec![member("bw-1", State::Open, 8, "playing"), member("bw-2", State::Waking, 0, ""), member("bw-3", State::Asleep, 0, "")]).as_deref(), Some("bw-2"));
        assert_eq!(pick(vec![member("bw-1", State::Open, 8, "playing"), member("bw-2", State::Asleep, 0, ""), member("bw-3", State::Asleep, 0, "")]).as_deref(), Some("bw-2"));
        // nothing left to wake: watch the least busy round
        assert_eq!(pick(vec![member("bw-1", State::Open, 8, "playing"), member("bw-2", State::Open, 3, "playing")]).as_deref(), Some("bw-2"));
        // a full copy is never picked to play
        assert_eq!(pick(vec![member("bw-1", State::Full, 16, "waiting"), member("bw-2", State::Asleep, 0, "")]).as_deref(), Some("bw-2"));
    }

    #[test]
    fn counts_add_up_and_bests_stay_bests() {
        let mut b = crate::hosting::Boards::default();
        let k = |add: bool, v: f64| Scored { creation: "base:bedwars".into(), board: if add { "Wins".into() } else { "Best".into() }, lower: false, add, name: "Ann".into(), handle: None, value: v };
        b.take(&k(true, 1.0));
        b.take(&k(true, 1.0));
        b.take(&k(false, 5.0));
        b.take(&k(false, 3.0));
        assert_eq!(b.top("base:bedwars", "Wins", 1)[0].value, 2.0);
        assert_eq!(b.top("base:bedwars", "Best", 1)[0].value, 5.0);
    }

    #[test]
    fn many_worlds_read_with_a_made_lobby() {
        let c = ServerConfig::parse(TWO).unwrap();
        c.check().unwrap();
        let m = &c.multi;
        assert!(m.many());
        assert_eq!(m.lobby_id().as_deref(), Some(LOBBY));
        assert!(m.made_lobby());
        let ids: Vec<String> = m.local().iter().map(|w| w.id.clone()).collect();
        assert_eq!(ids, ["lobby", "meadow", "wilds"]);
        assert_eq!(m.ports(&c), vec![("lobby".into(), 47126), ("meadow".into(), 47127), ("wilds".into(), 47128)]);
        // a world's own settings win over the server's
        let w = m.config_for(&c, "wilds").unwrap();
        assert_eq!((w.name.as_str(), w.max_players, w.port), ("The Wilds", 20, 47128));
        assert!(m.config_for(&c, "meadow").unwrap().all_ages);
        // addresses: the front world keeps the server's; others their own or a port on its host
        assert_eq!(m.address_of(&c, "lobby"), "wss://lobby.example.org");
        assert_eq!(m.address_of(&c, "meadow"), "wss://meadow.example.org");
        assert_eq!(m.address_of(&c, "wilds"), "wss://lobby.example.org:47128");
        // paths are for a server behind a proxy, never a plain address
        let paths = |a: &str| {
            let c = ServerConfig { address: a.into(), ..c.clone() };
            Multi { world_paths: true, ..m.clone() }.address_of(&c, "wilds")
        };
        assert_eq!(paths("wss://lobby.example.org"), "wss://lobby.example.org/w/47128");
        assert_eq!(paths("ws://192.0.2.4:47126"), "ws://192.0.2.4:47128");
    }

    #[test]
    fn a_lobby_the_server_makes_has_no_map_unless_asked() {
        let worlds = "[[world]]\nid = \"meadow\"\n[[world]]\nid = \"wilds\"\n";
        let parse = |lobby: &str| ServerConfig::parse(&format!("{lobby}{worlds}")).unwrap();
        // made for you: no map, and no going to spots (ops still may)
        let c = parse("");
        assert!(!c.multi.lobby_has_map());
        assert!(!c.multi.config_for(&c, LOBBY).unwrap().teleport);
        assert!(c.multi.config_for(&c, "meadow").unwrap().teleport);
        // asked for
        let c = parse("[lobby]\nmap = true\n");
        assert!(c.multi.lobby_has_map() && c.multi.config_for(&c, LOBBY).unwrap().teleport);
        // a world of your own keeps its map unless told otherwise
        let c = parse("[lobby]\nmode = \"world\"\nworld = \"meadow\"\n");
        assert!(c.multi.lobby_has_map() && c.multi.config_for(&c, "meadow").unwrap().teleport);
        let c = parse("[lobby]\nmode = \"world\"\nworld = \"meadow\"\nmap = false\n");
        assert!(!c.multi.lobby_has_map() && !c.multi.config_for(&c, "meadow").unwrap().teleport);
    }

    #[test]
    fn one_world_in_a_fleet_still_has_a_lobby() {
        let one = "port = 47126\n[[world]]\nid = \"meadow\"\n";
        assert_eq!(ServerConfig::parse(one).unwrap().multi.lobby_id(), None);
        let fleet = format!("{one}\n[fleet]\ntoken = \"abc\"\nnode = \"pot1\"\n");
        let c = ServerConfig::parse(&fleet).unwrap();
        c.check().unwrap();
        assert!(c.multi.made_lobby());
        let ids: Vec<String> = c.multi.local().iter().map(|w| w.id.clone()).collect();
        assert_eq!(ids, ["lobby", "meadow"]);
        // each world of a fleet node tells the market it's official
        assert!(c.multi.config_for(&c, "meadow").unwrap().official);
        let not = ServerConfig::parse(&format!("{one}[[world]]\nid = \"wilds\"\n")).unwrap();
        assert!(!not.multi.config_for(&not, "meadow").unwrap().official);
    }

    #[test]
    fn the_made_lobby_is_a_plaza_unless_it_asks_for_the_island() {
        let c = ServerConfig::parse(TWO).unwrap();
        assert!(c.multi.plaza_lobby());
        assert_eq!(c.multi.config_for(&c, "lobby").unwrap().seed, crate::world::PLAZA_SEED);
        assert_ne!(c.multi.config_for(&c, "meadow").unwrap().seed, crate::world::PLAZA_SEED);
        let island = ServerConfig::parse(&format!("{TWO}\n[lobby]\nland = \"island\"\n")).unwrap();
        assert!(!island.multi.plaza_lobby());
        assert_ne!(island.multi.config_for(&island, "lobby").unwrap().seed, crate::world::PLAZA_SEED);
        assert!(ServerConfig::parse(&format!("{TWO}\n[lobby]\nland = \"moon\"\n")).and_then(|c| c.check()).is_err());
    }

    #[test]
    fn bad_many_worlds_say_why() {
        let dup = format!("{TWO}\n[[world]]\nid = \"meadow\"\n");
        assert!(ServerConfig::parse(&dup).and_then(|c| c.check()).unwrap_err().contains("two worlds"));
        let bad = "port = 1\n[[world]]\nid = \"Big World\"\n[[world]]\nid = \"b\"\n";
        assert!(ServerConfig::parse(bad).and_then(|c| c.check()).unwrap_err().contains("lowercase"));
        let remote = format!("{TWO}\n[lobby]\nmode = \"remote\"\n");
        assert!(ServerConfig::parse(&remote).and_then(|c| c.check()).unwrap_err().contains("address"));
    }

    #[test]
    fn a_remote_lobby_is_the_way_back() {
        let t = format!("{TWO}\n[lobby]\nmode = \"remote\"\naddress = \"wss://lobby.other.org\"\n");
        let c = ServerConfig::parse(&t).unwrap();
        c.check().unwrap();
        assert!(!c.multi.made_lobby());
        let list = c.multi.portal_list(&c);
        let l = list.iter().find(|p| p.lobby).unwrap();
        assert_eq!(l.to, Dest::Remote("wss://lobby.other.org".into()));
        // the Lobby isn't one of the portals players pick from, but /lobby finds it
        let link = Link { state: Arc::new(Mutex::new(LinkState { here: "meadow".into(), lobby: c.multi.lobby_id(), back: true, portals: list, ..Default::default() })), signer: None };
        assert_eq!(link.find("lobby").unwrap().address, "wss://lobby.other.org");
    }

    #[test]
    fn a_remote_portal_can_name_a_pool_on_the_other_server() {
        let t = format!("{TWO}\n[[portal]]\nid = \"bedwars\"\nname = \"Bed Wars\"\nto = \"remote:wss://games.other.org#bedwars\"\n");
        let c = ServerConfig::parse(&t).unwrap();
        c.check().unwrap();
        let mut list = c.multi.portal_list(&c);
        let p = list.iter_mut().find(|p| p.id == "bedwars").unwrap();
        // the arch dials the server; the world goes in the hello
        assert_eq!(p.address, "wss://games.other.org");
        p.state = State::Open;
        let p = p.clone();
        let signer = Signer::new();
        let public = signer.public();
        let link = Link { state: Arc::new(Mutex::new(LinkState { here: "meadow".into(), portals: list, ..Default::default() })), signer: Some(signer) };
        let crate::net::Msg::Go { address, world, ticket, .. } = crate::travel::go_msg(&link, &p, "Pip", None, false, false, None).unwrap() else { panic!("not a go") };
        assert_eq!((address.as_str(), world.as_str()), ("wss://games.other.org", "bedwars"));
        // the other server's front takes the ticket as its own, then sends them on
        let mut seen = BTreeMap::new();
        assert!(open_ticket(&ticket.unwrap(), &[public], &["wss://games.other.org".into()], &mut seen).is_ok());
        assert_eq!(crate::supervisor::status_url("wss://games.other.org#bedwars").unwrap(), "https://games.other.org/status.json");
        assert!(Dest::parse("remote:wss://games.other.org#").is_err());
    }

    #[test]
    fn younger_players_see_only_worlds_for_all_ages() {
        let c = ServerConfig::parse(TWO).unwrap();
        let mut list = c.multi.portal_list(&c);
        for p in list.iter_mut() {
            p.state = State::Open;
        }
        let young: Vec<String> = views(&list, "lobby", true, false).into_iter().map(|v| v.id).collect();
        assert!(young.contains(&"meadow".to_string()) && !young.contains(&"wilds".to_string()));
        let all: Vec<String> = views(&list, "lobby", false, false).into_iter().map(|v| v.id).collect();
        assert!(all.contains(&"wilds".to_string()));
        let wilds = list.iter().find(|p| p.id == "wilds").unwrap();
        assert!(why_not(wilds, true, false).is_some());
        let mut full = wilds.clone();
        (full.state, full.players) = (State::Full, 20);
        assert!(why_not(&full, false, false).is_some() && why_not(&full, false, true).is_none(), "ops go into full worlds");
    }

    #[test]
    fn tickets_are_signed_for_one_world_once() {
        let s = Signer::new();
        let other = Signer::new();
        let trusted = vec![s.public()];
        let mut seen = BTreeMap::new();
        let t = s.ticket("meadow", "Drew", Some("drew"), false, "lobby", None);
        let ok = open_ticket(&t, &trusted, &["meadow".into()], &mut seen).unwrap();
        assert_eq!((ok.name.as_str(), ok.handle.as_deref(), ok.from.as_str()), ("Drew", Some("drew"), "lobby"));
        assert!(open_ticket(&t, &trusted, &["meadow".into()], &mut seen).is_err(), "used once");
        let t = s.ticket("meadow", "Drew", None, false, "lobby", None);
        assert!(open_ticket(&t, &trusted, &["wilds".into()], &mut seen).is_err(), "for another world");
        let t = other.ticket("meadow", "Drew", None, false, "lobby", None);
        assert!(open_ticket(&t, &trusted, &["meadow".into()], &mut seen).is_err(), "from a server not trusted");
        // a ticket changed on the way doesn't open
        let t = s.ticket("meadow", "Drew", None, false, "lobby", None);
        let (body, sig) = t.rsplit_once('.').unwrap();
        let forged = format!("{}.{sig}", body.replacen('e', "f", 1));
        assert!(open_ticket(&forged, &trusted, &["meadow".into()], &mut seen).is_err());
        // a remote server's address counts as it
        let t = s.ticket("wss://lobby.example.org", "Drew", None, true, "meadow", None);
        assert!(open_ticket(&t, &trusted, &["lobby".into(), "wss://lobby.example.org/".into()], &mut seen).unwrap().young);
    }

    #[test]
    fn a_port_alone_is_on_the_same_host() {
        assert_eq!(resolve("ws://10.0.0.5:47126", ":47127"), "ws://10.0.0.5:47127");
        assert_eq!(resolve("192.168.1.20", ":47127"), "192.168.1.20:47127");
        assert_eq!(resolve("wss://lobby.example.org", ":8443"), "wss://lobby.example.org:8443");
        assert_eq!(resolve("ws://[::1]:47126", ":47127"), "ws://[::1]:47127");
        assert_eq!(resolve("ws://a:1", "wss://b.org"), "wss://b.org");
        assert_eq!(clock_utc(3600 * 25 + 60 * 7), "01:07");
    }
}
