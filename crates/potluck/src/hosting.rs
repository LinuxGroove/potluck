//! Running a world for others: a dedicated server's settings (server.toml),
//! who may join and what they may do, passes from the market that say who
//! a player is, and the boards creations keep scores on.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Who may join a world.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Join {
    /// Anyone who knows the address.
    #[default]
    Anyone,
    /// Players the market vouches for, with a pass.
    SignedIn,
    /// Only the handles in `allow`.
    List,
}

/// Whether players may bring their own creations into a world.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Bring {
    Anyone,
    /// Only players the market vouches for.
    SignedIn,
    /// Only ops (and the host): the default.
    #[default]
    Nobody,
}

/// What mode a world plays in: each player's own choice (the Survival
/// switch in Settings), or one the world keeps everyone in.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Choose,
    /// The default: the host decides, and a server's host is its settings.
    #[default]
    Survival,
    Creative,
}

impl Mode {
    /// The mode players are kept in, if any: Some(true) for survival.
    pub fn kept(self) -> Option<bool> {
        match self {
            Mode::Choose => None,
            Mode::Survival => Some(true),
            Mode::Creative => Some(false),
        }
    }
}

/// A dedicated server's settings. Every field has a default, so an empty
/// server.toml (or none) is a working server.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    /// What players see in the server list and when they join.
    pub name: String,
    /// A line or two about the world, for the server list.
    pub about: String,
    pub port: u16,
    /// TLS (wss and https) on this port, with `cert` and `key`.
    pub tls_port: Option<u16>,
    pub cert: Option<String>,
    pub key: Option<String>,
    /// The seed of a new world.
    pub seed: u32,
    pub max_players: usize,
    pub join: Join,
    /// Handles that may join when `join = "list"`.
    pub allow: Vec<String>,
    /// Handles that may never join.
    pub ban: Vec<String>,
    /// Handles of the server's ops, who may `/tp` anyone anywhere, keep
    /// players in a mode and make others ops (`commands.rs`). They join
    /// signed in to the market, so their handle is theirs.
    pub ops: Vec<String>,
    /// "choose" (each player's own Survival switch), or "survival" or
    /// "creative" to keep everyone in that mode.
    pub mode: Mode,
    pub bring: Bring,
    /// Whether players may place and break blocks.
    pub build: bool,
    /// Announce the world on the local network.
    pub beacon: bool,
    /// Show it in the market's server list. Needs `address` and `market_token`.
    pub list: bool,
    /// A listed server is for players 13 and older unless this says it's
    /// for all ages: then younger players may join too.
    pub all_ages: bool,
    /// Draw this world's web map (`webmap.rs`) into `map/` in its folder. A
    /// fleet node sends it to the market for the public map page; nothing
    /// else does. Turn it off to keep a world off the map.
    pub map: bool,
    /// Keep where the ores are to this server (anti x-ray): listed servers do
    /// unless this says false, others when it says true.
    pub hide_ores: Option<bool>,
    /// The address players use, as the server list gives it: wss://host or host:port.
    pub address: String,
    pub market: String,
    /// From the market's Your servers page.
    pub market_token: String,
    /// Creations this world always runs, by market code (`ABCD2345`, or
    /// `ABCD2345@3` for one version).
    pub creations: Vec<String>,
    /// Other servers creations can send players to, by name: rodeo = "wss://rodeo.example.org".
    pub links: BTreeMap<String, String>,
    /// Whether players may go to waypoints and friends from the map.
    pub teleport: bool,
    /// Whether players may chat.
    pub chat: bool,
    /// Whether players may run their own screen creations (maps, meters,
    /// helpers on their own screen that see only what they see).
    pub screens: bool,
    /// How dangerous the world is: "peaceful", "gentle", "normal" or "hard".
    pub danger: crate::script::Danger,
    /// Whether fire spreads to what burns beside it (`world.rule`).
    pub fire_spreads: bool,
    /// Whether creatures change the world: embers that start fires.
    pub mob_griefing: bool,
    /// Whether players can hurt each other.
    pub pvp: bool,
    /// Whether players keep what they carry when they fall, on any danger.
    pub keep_inventory: bool,
    /// What every new player gets once, the first time they join in survival:
    /// item names with an optional count ("Wooden axe", "Bread 4"). Empty: nothing.
    pub kit: Vec<String>,
    /// Whether ops have their commands (`/time`, `/give`, `/tp NAME OTHER`
    /// and the rest). Off, nobody does, so the world plays as it is.
    pub cheats: bool,
    /// Whether whoever made a creation that runs here has commands for what's
    /// its own (`commands::scope`). Needs `cheats`.
    pub creation_developers: bool,
    /// Holds the time of day still: day, noon, night, midnight, sunrise,
    /// sunset or a tick count (6000 is noon). Empty: the day goes by.
    pub time: String,
    /// The weather this world has, a list of clear, cloudy, rain, thunder,
    /// snow or fog (one word works too). One: held, always that. Several:
    /// creations may pick only among them. Empty: any, and ops' `/weather`
    /// can change it either way.
    #[serde(deserialize_with = "one_or_many")]
    pub weather: Vec<String>,
    /// A world from the market to run, by its code (`CODE` or `CODE@3`): its
    /// seed, rules, season, weather, creations and, on a first start, its
    /// blocks. What this file sets itself wins over the world's.
    pub from: String,
    /// The seasons this world has, a list of spring, summer, autumn or
    /// winter (one word works too). One: held, always that (winter: snow
    /// lies everywhere and the trees are bare). Several: the days go
    /// through those and skip the rest. Empty: all four.
    #[serde(deserialize_with = "one_or_many")]
    pub season: Vec<String>,
    /// Which base creations run: "all" (the usual), "none" (only the few
    /// the world needs to work) or "only" (those and `base_only`).
    pub base: String,
    /// With base = "only": the base creations that run, by id.
    pub base_only: Vec<String>,
    /// With base = "all": base creations to leave out, by id.
    pub base_off: Vec<String>,
    /// Creations' knobs as this world starts them, by creation id then knob:
    /// `[knobs.bedwars]` with `min = 4` and `max = 8`. What a knob allows
    /// still holds, and ops can turn them in Tweak after.
    pub knobs: BTreeMap<String, BTreeMap<String, toml::Value>>,
    /// The world's own functions that run by themselves, and its own
    /// commands (`commands::own`), with the files in `functions/` in the
    /// data folder.
    #[serde(skip_serializing_if = "potluck_commands::functions::ByItself::is_empty")]
    pub functions: potluck_commands::functions::ByItself,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, potluck_commands::made::Declared>,
    /// AI players (docs/ai-players-plan.md): off unless `players` is more than 0.
    pub ai: AiConfig,
    /// Many worlds: `[[world]]`, `[lobby]`, `[[portal]]`, `peers` and
    /// `[fleet]` (portals.rs), taken out before the rest is read.
    #[serde(skip)]
    pub multi: crate::portals::Multi,
    /// One world of a fleet node's many (set by `Multi::config_for`, which
    /// gives the world no `multi` of its own): it tells the market it's official.
    #[serde(skip)]
    pub official: bool,
}

impl ServerConfig {
    /// Whether this is one of LinuxGroove's own servers, which the market
    /// keeps players' progress for (it checks the token too).
    pub fn ours(&self) -> bool {
        (self.official || !self.multi.fleet.token.trim().is_empty()) && !self.market_token.trim().is_empty()
    }
}

/// The `[ai]` table of server.toml.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct AiConfig {
    /// The most AI players here at once; 0 turns them away. They count
    /// toward `max_players` too.
    pub players: usize,
    /// Whether they may chat at all.
    pub chat: bool,
    /// Whether they may join a world that's for all ages: only with this
    /// set, and then only with the kid-safe rules.
    pub all_ages: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig { players: 0, chat: true, all_ages: false }
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            name: "Potluck server".into(),
            about: String::new(),
            port: crate::net::PORT,
            tls_port: None,
            cert: None,
            key: None,
            seed: crate::SEED,
            max_players: 50,
            join: Join::Anyone,
            allow: vec![],
            ban: vec![],
            ops: vec![],
            mode: Mode::Survival,
            bring: Bring::Nobody,
            build: true,
            beacon: true,
            list: false,
            all_ages: false,
            map: true,
            hide_ores: None,
            address: String::new(),
            market: crate::share::DEFAULT_MARKET.into(),
            market_token: String::new(),
            creations: vec![],
            links: BTreeMap::new(),
            teleport: true,
            chat: true,
            screens: true,
            danger: crate::script::Danger::Gentle,
            fire_spreads: true,
            mob_griefing: true,
            time: String::new(),
            weather: Vec::new(),
            from: String::new(),
            season: Vec::new(),
            base: "all".into(),
            base_only: vec![],
            base_off: vec![],
            knobs: BTreeMap::new(),
            functions: Default::default(),
            commands: BTreeMap::new(),
            pvp: false,
            keep_inventory: false,
            kit: vec![],
            cheats: true,
            creation_developers: true,
            ai: AiConfig::default(),
            multi: crate::portals::Multi::default(),
            official: false,
        }
    }
}

/// A setting that is a word or a list of words, as a list.
pub fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Words {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Words::deserialize(d)? {
        Words::One(w) if w.trim().is_empty() => Vec::new(),
        Words::One(w) => vec![w],
        Words::Many(v) => v,
    })
}

impl ServerConfig {
    /// The world's rules, as `world.rule` gives them.
    pub fn world_rules(&self) -> crate::script::WorldRules {
        crate::script::WorldRules { fire_spreads: self.fire_spreads, mob_griefing: self.mob_griefing, pvp: self.pvp, guests_bring: self.bring != Bring::Nobody, keep_inventory: self.keep_inventory }
    }

    /// Whether this world gets a public map: ordinary worlds only, never a
    /// mini game (no land, or only mini games running) and never one with
    /// `map = false`. Whether it's all ages makes no difference.
    pub fn has_map(&self) -> bool {
        let game = crate::world::is_void(self.seed) || (self.base == "only" && !self.base_only.is_empty() && self.base_only.iter().all(|id| crate::creations::ON_REQUEST.contains(&id.as_str())));
        self.map && !game
    }

    /// The time of day `time` holds, as the clock has it.
    pub fn held_time(&self) -> Option<f32> {
        // a world that runs only mini games is always day unless `time` says otherwise
        if self.time.trim().is_empty() && self.base == "only" && !self.base_only.is_empty() && self.base_only.iter().all(|id| crate::creations::ON_REQUEST.contains(&id.as_str())) {
            return Some(0.5);
        }
        crate::commands::time_named(&self.time)
    }

    /// The seasons this world has, when `season` limits them.
    pub fn seasons(&self) -> Vec<crate::sky::Season> {
        let mut v: Vec<_> = self.season.iter().filter_map(|n| crate::sky::Season::named(n.trim())).collect();
        v.dedup();
        v
    }

    /// The season `season` holds, when it names only one.
    pub fn held_season(&self) -> Option<crate::sky::Season> {
        match self.seasons().as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// The kinds of weather this world has, when `weather` limits them.
    pub fn weathers(&self) -> Vec<(crate::sky::Kind, f32)> {
        let mut v: Vec<_> = self.weather.iter().filter_map(|n| crate::commands::weather_named(n)).collect();
        v.dedup_by_key(|w| w.0);
        v
    }

    /// `[knobs]` as knob values, by creation id.
    pub fn knob_values(&self) -> BTreeMap<String, BTreeMap<String, crate::script::KnobValue>> {
        self.knobs.iter().map(|(id, ks)| (id.clone(), ks.iter().filter_map(|(k, v)| Some((k.clone(), knob_of(v)?))).collect())).collect()
    }

    /// The base creations that run here, when the settings limit them:
    /// none means all of them.
    pub fn base_allowed(&self) -> Option<Vec<String>> {
        let all = crate::creations::base_ids();
        let engine = || crate::creations::ENGINE_BASE.iter().map(|s| s.to_string());
        match self.base.as_str() {
            "none" => Some(engine().collect()),
            "only" => Some(engine().chain(self.base_only.iter().cloned()).collect()),
            _ if !self.base_off.is_empty() => Some(all.iter().filter(|id| !self.base_off.iter().any(|o| o == *id)).map(|s| s.to_string()).collect()),
            _ => None,
        }
    }

    /// The weather `weather` holds, and how strong, when it names only one.
    pub fn held_weather(&self) -> Option<(crate::sky::Kind, f32)> {
        match self.weathers().as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    pub fn read(path: &Path) -> Result<ServerConfig, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => ServerConfig::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ServerConfig::default()),
            Err(e) => Err(format!("couldn't read {}: {e}", path.display())),
        }
    }

    /// A server.toml's text: the server's own settings, and its worlds.
    pub fn parse(text: &str) -> Result<ServerConfig, String> {
        let mut t: toml::Table = toml::from_str(text).map_err(|e| e.message().to_string())?;
        let multi = crate::portals::Multi::take(&mut t)?;
        let mut c: ServerConfig = toml::Value::Table(t).try_into().map_err(|e: toml::de::Error| e.message().to_string())?;
        c.multi = multi;
        Ok(c)
    }

    /// Problems worth stopping for, in words an operator can act on.
    pub fn check(&self) -> Result<(), String> {
        if !self.time.trim().is_empty() && self.held_time().is_none() {
            return Err(format!("time = \"{}\" isn't a time: day, noon, night, midnight, sunrise, sunset or a tick count", self.time));
        }
        for w in &self.weather {
            if crate::commands::weather_named(w).is_none() {
                return Err(format!("weather = \"{w}\" isn't weather: clear, cloudy, rain, thunder, snow or fog"));
            }
        }
        if !self.from.trim().is_empty() {
            let code = self.from.split('@').next().unwrap_or("");
            if crate::share::clean_code(code).len() != 8 {
                return Err(format!("from = \"{}\" isn't a world's code", self.from));
            }
        }
        for n in &self.season {
            if crate::sky::Season::named(n.trim()).is_none() {
                return Err(format!("season = \"{n}\" isn't a season: spring, summer, autumn or winter"));
            }
        }
        if !matches!(self.base.as_str(), "all" | "none" | "only") {
            return Err(format!("base = \"{}\" isn't one of all, none or only", self.base));
        }
        let known = crate::creations::base_ids();
        for id in self.base_only.iter().chain(&self.base_off) {
            if !known.contains(&id.as_str()) {
                return Err(format!("\"{id}\" isn't a base creation (base_only and base_off take ids such as \"farming\")"));
            }
        }
        for (id, ks) in &self.knobs {
            for (k, v) in ks {
                if knob_of(v).is_none() {
                    return Err(format!("[knobs.{id}] {k} should be a number, true or false, or a color"));
                }
            }
        }
        crate::commands::own::check_words(&self.functions, &self.commands, "server.toml")?;
        if self.max_players == 0 {
            return Err("max_players is 0, so nobody could join".into());
        }
        if self.cert.is_some() != self.key.is_some() {
            return Err("TLS needs both cert and key".into());
        }
        if self.join == Join::List && self.allow.is_empty() {
            return Err("join = \"list\" with nobody in allow".into());
        }
        if self.list && (self.address.is_empty() || self.market_token.is_empty()) {
            return Err("list = true needs the address players use and a market_token from the market's Your servers page".into());
        }
        for (name, to) in &self.links {
            if to.trim().is_empty() {
                return Err(format!("the link {name} has no address"));
            }
        }
        for c in &self.creations {
            let code = c.split('@').next().unwrap_or("");
            if crate::share::clean_code(code).len() != 8 {
                return Err(format!("{c} isn't a creation code"));
            }
        }
        if self.multi.many() {
            self.multi.check(self)?;
        }
        Ok(())
    }

    pub fn rules(&self) -> Rules {
        Rules {
            max_players: self.max_players,
            join: self.join,
            allow: self.allow.iter().map(|h| h.trim_start_matches('@').to_lowercase()).collect(),
            ban: self.ban.iter().map(|h| h.trim_start_matches('@').to_lowercase()).collect(),
            ops: self.ops.iter().map(|h| h.trim_start_matches('@').to_lowercase()).collect(),
            mode: self.mode,
            bring: self.bring,
            build: self.build,
            address: self.address.clone(),
            links: self.links.clone(),
            market_key: None,
            market: self.market.clone(),
            listed: self.list,
            all_ages: self.all_ages,
            teleport: self.teleport,
            chat: self.chat,
            screens: self.screens,
            ai_players: self.ai.players,
            ai_chat: self.ai.chat,
            ai_all_ages: self.ai.all_ages,
            ai_key: None,
            link: None,
        }
    }

    /// Whether this server keeps where its ores are to itself.
    pub fn hides_ores(&self) -> bool {
        self.hide_ores.unwrap_or(self.list)
    }

    /// A commented server.toml to start from.
    pub fn example() -> &'static str {
        include_str!("../../../packaging/server.toml")
    }
}

/// What a host lets players do. A friend's world from the pause menu has
/// the defaults: anyone who knows the address, sixteen at most.
#[derive(Clone, Debug)]
pub struct Rules {
    pub max_players: usize,
    pub join: Join,
    pub allow: Vec<String>,
    pub ban: Vec<String>,
    /// Handles of ops, lowercased.
    pub ops: Vec<String>,
    /// The mode the world keeps players in, if it does.
    pub mode: Mode,
    pub bring: Bring,
    pub build: bool,
    /// The address passes must name, if this world has one.
    pub address: String,
    pub links: BTreeMap<String, String>,
    /// The market's public key, to check passes with.
    pub market_key: Option<String>,
    /// Where that market is, to ask who made what runs here.
    pub market: String,
    /// In the market's server list, where strangers find it.
    pub listed: bool,
    /// For all ages: younger players may join even though it's listed.
    pub all_ages: bool,
    /// Players may go to waypoints and friends from the map.
    pub teleport: bool,
    /// Players may chat.
    pub chat: bool,
    /// Players may run their own screen creations.
    pub screens: bool,
    /// The most AI players at once (0: none), whether they may chat and
    /// whether an all-ages world takes them.
    pub ai_players: usize,
    pub ai_chat: bool,
    pub ai_all_ages: bool,
    /// The key an AI player proves it holds (`ai::proof`); none: no AI.
    pub ai_key: Option<String>,
    /// A world among others on one server (portals.rs): the portals, tickets
    /// and the supervisor's word.
    pub link: Option<crate::portals::Link>,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { max_players: 16, join: Join::Anyone, allow: vec![], ban: vec![], ops: vec![], mode: Mode::Survival, bring: Bring::Nobody, build: true, address: String::new(), links: BTreeMap::new(), market_key: None, market: String::new(), listed: false, all_ages: false, teleport: true, chat: true, screens: true, ai_players: 0, ai_chat: true, ai_all_ages: false, ai_key: None, link: None }
    }
}

/// Who the market says a player is.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pass {
    pub handle: String,
    pub name: String,
    /// The server it's for ("" for any).
    #[serde(default)]
    pub aud: String,
    /// Unix seconds.
    pub exp: i64,
    /// Under 13, as their game told the market.
    #[serde(default)]
    pub young: bool,
    /// For a world shared from home: the key of the player's game it's
    /// for, so a pass copied to another device opens nothing.
    #[serde(default)]
    pub peer: String,
    /// The party they're on their way with, and how many it is.
    #[serde(default)]
    pub party: String,
    #[serde(default)]
    pub seats: usize,
    /// Nobody may write to them alone or teleport to them.
    #[serde(default)]
    pub quiet: bool,
    /// A Potluck developer. Only on a pass asked for with `staff`.
    #[serde(default)]
    pub staff: bool,
}

pub fn now() -> i64 {
    crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Two ways of writing a server's address that mean the same server.
pub fn same_address(a: &str, b: &str) -> bool {
    fn tidy(s: &str) -> String {
        let s = s.trim().trim_end_matches('/').to_lowercase();
        // the scheme doesn't matter (a bare name is tried secure and plain),
        // nor do the ports a game adds when none is typed
        let rest = s.split_once("://").map_or(s.as_str(), |(_, r)| r);
        let rest = rest.split('/').next().unwrap_or("").to_string();
        rest.strip_suffix(":443").or_else(|| rest.strip_suffix(":47126")).map(|r| r.to_string()).unwrap_or(rest)
    }
    tidy(a) == tidy(b)
}

/// What the market signed, as JSON text: the JSON, a dot, the signature.
pub fn signed(text: &str, key: &str) -> Result<String, &'static str> {
    let (body, sig) = text.rsplit_once('.').ok_or("that isn't a pass")?;
    use base64::Engine;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let json = b64.decode(body).map_err(|_| "that isn't a pass")?;
    let json = String::from_utf8(json).map_err(|_| "that isn't a pass")?;
    let sig = b64.decode(sig).map_err(|_| "that isn't a pass")?;
    let sig = base64::engine::general_purpose::STANDARD.encode(sig);
    if !crate::share::verify(key, &json, &sig) {
        return Err("the market didn't sign that pass");
    }
    Ok(json)
}

impl Pass {
    /// A pass as the market writes it: the JSON, a dot, the signature.
    pub fn open(text: &str, key: &str, address: &str) -> Result<Pass, &'static str> {
        let json = signed(text, key)?;
        let p: Pass = serde_json::from_str(&json).map_err(|_| "that isn't a pass")?;
        if p.exp < now() {
            return Err("that pass ran out; join again");
        }
        if !p.aud.is_empty() && !address.is_empty() && !same_address(&p.aud, address) {
            return Err("that pass is for another address");
        }
        Ok(p)
    }
}

impl Rules {
    /// Whether a player who came with this handle is one of the world's ops.
    ///
    /// An entry like `name:Ken` matches a player by the name they typed,
    /// for a world with no market to sign them in (a home server): with a
    /// market, names prove nothing, so those entries are ignored.
    pub fn is_op(&self, handle: Option<&str>, name: &str) -> bool {
        let by_handle = handle.is_some_and(|h| self.ops.iter().any(|o| o == &h.to_lowercase()));
        let by_name = self.market_key.is_none() && self.ops.iter().any(|o| o.strip_prefix("name:").is_some_and(|n| n.trim() == name.trim().to_lowercase()));
        by_handle || by_name
    }

    /// Whether someone may come in, and as whom: (name, handle). `players`
    /// is how many are here already.
    pub fn admit(&self, name: &str, pass: Option<&str>, players: usize) -> Result<(String, Option<String>), String> {
        self.open_now()?;
        if players >= self.max_players {
            return Err(format!("This world is full ({} players).", self.max_players));
        }
        if crate::ai::is_labeled(name) {
            return Err("Only AI players may end a name with (Agent).".into());
        }
        let pass = match (pass, &self.market_key) {
            (Some(p), Some(k)) if !p.is_empty() => match Pass::open(p, k, &self.address) {
                Ok(p) => Some(p),
                // a bad pass is only a problem where a pass is needed
                Err(e) if self.join != Join::Anyone => {
                    let hint = if self.address.is_empty() { String::new() } else { format!(" Join with {}.", self.address) };
                    return Err(format!("The market couldn't vouch for you: {e}.{hint}"));
                }
                Err(_) => None,
            },
            _ => None,
        };
        // a listed server is open to strangers: younger players only where it's for all ages
        if pass.as_ref().is_some_and(|p| p.young) && self.listed && !self.all_ages {
            return Err("This server is for players 13 and older. Servers marked All ages are open to everyone.".into());
        }
        let handle = pass.as_ref().map(|p| p.handle.to_lowercase());
        if let Some(h) = &handle {
            if self.ban.contains(h) {
                return Err("You can't join this world.".into());
            }
        }
        match self.join {
            Join::Anyone => {}
            Join::SignedIn if handle.is_none() => return Err("This world is for players signed in to the market. Check Settings, then join again.".into()),
            Join::SignedIn => {}
            Join::List => match &handle {
                Some(h) if self.allow.contains(h) => {}
                Some(_) => return Err("This world only lets in the players on its list.".into()),
                None => return Err("This world only lets in the players on its list, signed in to the market.".into()),
            },
        }
        let shown = match &pass {
            Some(p) => p.name.chars().take(20).collect(),
            None => name.chars().take(20).collect(),
        };
        Ok((shown, handle))
    }

    /// Closed for maintenance (a world of many, by its server's staff).
    pub fn open_now(&self) -> Result<(), String> {
        let Some(link) = &self.link else { return Ok(()) };
        let Some((until, note)) = link.state.lock().unwrap().maintenance.clone() else { return Ok(()) };
        let when = if until > 0 { format!(" until {} UTC", crate::portals::clock_utc(until)) } else { String::new() };
        let note = if note.is_empty() { String::new() } else { format!(" {note}") };
        Err(format!("This world is closed for maintenance{when}.{note}"))
    }

    /// Whether this pass says that the player here with this handle is a
    /// Potluck developer. It has to be for this very world: one with no
    /// address of its own can't tell a pass a stranger's server was given
    /// from its own, so it takes none.
    pub fn vouches(&self, pass: &str, handle: Option<&str>) -> Result<bool, &'static str> {
        let key = self.market_key.as_ref().ok_or("this world has no market")?;
        if self.address.is_empty() {
            return Err("this world has no address for the market to go by");
        }
        let p = Pass::open(pass, key, &self.address)?;
        if p.aud.is_empty() {
            return Err("that pass is for no world");
        }
        Ok(p.staff && !p.young && !p.quiet && handle.is_some_and(|h| h.eq_ignore_ascii_case(&p.handle)))
    }

    /// A pass that's good for this very world and for who's in here by this
    /// handle, and says nothing against asking the market about them.
    pub fn pass_of<'a>(&self, pass: &'a str, handle: Option<&str>) -> Option<&'a str> {
        let p = Pass::open(pass, self.market_key.as_ref()?, &self.address).ok()?;
        (!p.aud.is_empty() && !p.young && !p.quiet && handle.is_some_and(|h| h.eq_ignore_ascii_case(&p.handle))).then_some(pass)
    }

    /// Whether the market says to keep others' private messages and
    /// teleports away from whoever brought this pass.
    pub fn quiet(&self, pass: Option<&str>) -> bool {
        pass.zip(self.market_key.as_ref()).and_then(|(p, k)| Pass::open(p, k, &self.address).ok()).is_some_and(|p| p.quiet)
    }

    /// The party a pass speaks for, when it's a good one.
    pub fn party(&self, pass: Option<&str>) -> Option<crate::seats::Party> {
        let p = Pass::open(pass?, self.market_key.as_ref()?, &self.address).ok()?;
        crate::seats::Party::new(&p.party, p.seats)
    }

    /// Whether someone coming through a portal of a server this one trusts
    /// may come in: the ticket says who they are, in place of the market's
    /// pass (which is for an address, not a world). Returns (name, handle,
    /// young, their party). Seats held for a party are for that party.
    pub fn admit_ticket(&self, link: &crate::portals::Link, ticket: &str, players: usize) -> Result<(String, Option<String>, bool, Option<crate::seats::Party>), String> {
        self.open_now()?;
        if players >= self.max_players {
            return Err(format!("This world is full ({} players).", self.max_players));
        }
        let t = {
            let mut s = link.state.lock().unwrap();
            let (trusted, me) = (s.trusted.clone(), s.me.clone());
            crate::portals::open_ticket(ticket, &trusted, &me, &mut s.seen)
        }
        .map_err(|e| format!("Couldn't come through the portal: {e}."))?;
        let kept = crate::seats::kept_from(&link.state.lock().unwrap().holds, t.party.as_ref(), now());
        if players + kept >= self.max_players {
            return Err("The last seats here are kept for a party on its way. Try again in a minute.".into());
        }
        if crate::ai::is_labeled(&t.name) {
            return Err("Only AI players may end a name with (Agent).".into());
        }
        if t.young && !self.all_ages {
            return Err("That world isn't for all ages.".into());
        }
        let handle = t.handle.as_ref().map(|h| h.to_lowercase());
        if let Some(h) = &handle {
            if self.ban.contains(h) {
                return Err("You can't join this world.".into());
            }
        }
        match self.join {
            Join::Anyone => {}
            Join::SignedIn if handle.is_none() => return Err("This world is for players signed in to the market. Check Settings, then join again.".into()),
            Join::SignedIn => {}
            Join::List => match &handle {
                Some(h) if self.allow.contains(h) => {}
                _ => return Err("This world only lets in the players on its list.".into()),
            },
        }
        Ok((t.name.chars().take(20).collect(), handle, t.young, t.party))
    }

    /// Whether someone who came peer to peer, from a world shared from
    /// home, may come in: only with the market's pass for this world
    /// (`address` is `p2p:<this host's key>`) and for the key they came
    /// with. The market already decided who may have one (friends, or anyone
    /// with the code, never a stranger's world for a younger player); this
    /// checks the pass and the room. Returns (name, handle, young).
    pub fn admit_peer(&self, pass: Option<&str>, players: usize, peer: &str) -> Result<(String, Option<String>, bool), String> {
        if players >= self.max_players {
            return Err(format!("This world is full ({} players).", self.max_players));
        }
        let Some(key) = &self.market_key else { return Err("This world can't check who you are just now.".into()) };
        let Some(pass) = pass.filter(|p| !p.is_empty()) else { return Err("Join with the world's code, under Join a world.".into()) };
        let p = Pass::open(pass, key, &self.address).map_err(|e| format!("The market couldn't vouch for you: {e}."))?;
        if !same_address(&p.aud, &self.address) || p.peer != peer {
            return Err("That pass is for another world: join again with its code.".into());
        }
        let handle = p.handle.to_lowercase();
        if self.ban.contains(&handle) {
            return Err("You can't join this world.".into());
        }
        Ok((p.name.chars().take(20).collect(), Some(handle), p.young))
    }

    /// Whether an AI player may come in, and as whom: the name it is shown
    /// by. `players` are all who are here, `ais` the AI players among them.
    /// The key is checked apart, by `ai::proof`.
    pub fn admit_ai(&self, persona: &str, players: usize, ais: usize) -> Result<String, String> {
        if self.ai_players == 0 || self.ai_key.is_none() {
            return Err("This world doesn't have AI players.".into());
        }
        if self.all_ages && !self.ai_all_ages {
            return Err("AI players aren't allowed in this world, which is for all ages.".into());
        }
        if ais >= self.ai_players {
            return Err(format!("This world has all the AI players it takes ({}).", self.ai_players));
        }
        if players >= self.max_players {
            return Err(format!("This world is full ({} players).", self.max_players));
        }
        crate::ai::persona_name(persona).map(|n| crate::ai::shown(&n))
    }

    pub fn may_bring(&self, handle: Option<&str>) -> bool {
        match self.bring {
            Bring::Anyone => true,
            Bring::SignedIn => handle.is_some(),
            Bring::Nobody => false,
        }
    }
}

// ---------- how long a tick takes ----------

/// Each frame's time in the world's own systems, for the status page and
/// soak tests.
#[derive(bevy::prelude::Resource)]
pub struct TickTimes {
    started: crate::time::Instant,
    frame: Option<crate::time::Instant>,
    recent: std::collections::VecDeque<f32>,
}

impl Default for TickTimes {
    fn default() -> Self {
        Self { started: crate::time::Instant::now(), frame: None, recent: Default::default() }
    }
}

impl TickTimes {
    pub fn average_ms(&self) -> f32 {
        if self.recent.is_empty() {
            return 0.0;
        }
        (self.recent.iter().sum::<f32>() / self.recent.len() as f32 * 100.0).round() / 100.0
    }

    pub fn max_ms(&self) -> f32 {
        (self.recent.iter().copied().fold(0.0, f32::max) * 100.0).round() / 100.0
    }

    pub fn up_seconds(&self) -> u64 {
        self.started.elapsed().as_secs()
    }
}

pub fn tick_begins(mut t: bevy::prelude::ResMut<TickTimes>) {
    t.frame = Some(crate::time::Instant::now());
}

pub fn tick_ends(mut t: bevy::prelude::ResMut<TickTimes>) {
    if let Some(f) = t.frame.take() {
        let ms = f.elapsed().as_secs_f32() * 1000.0;
        t.recent.push_back(ms);
        // about ten seconds at 30 ticks a second
        if t.recent.len() > 300 {
            t.recent.pop_front();
        }
    }
}

// ---------- boards ----------

/// One player's best on a board.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Score {
    pub name: String,
    /// The market handle when the player had a pass.
    #[serde(default)]
    pub handle: Option<String>,
    pub value: f64,
    pub at: i64,
}

/// A board: higher is better unless `lower` says otherwise (times).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub lower: bool,
    pub scores: Vec<Score>,
    /// Changed since the market last heard.
    #[serde(skip)]
    pub dirty: bool,
}

pub const BOARD_SIZE: usize = 100;

/// Every creation's boards in this world: (creation id, board name).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Boards {
    pub boards: BTreeMap<String, BTreeMap<String, Board>>,
}

impl Boards {
    pub fn load(path: &Path) -> Boards {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_string(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }

    /// Keeps a player's best. True when it's a new best.
    pub fn submit(&mut self, creation: &str, board: &str, lower: bool, name: &str, handle: Option<&str>, value: f64) -> bool {
        if !value.is_finite() || board.is_empty() || board.len() > 40 {
            return false;
        }
        let creation_boards = self.boards.entry(creation.to_string()).or_default();
        if creation_boards.len() >= 16 && !creation_boards.contains_key(board) {
            return false;
        }
        let b = creation_boards.entry(board.to_string()).or_insert_with(|| Board { lower, ..Default::default() });
        b.lower = lower;
        let better = |a: f64, b: f64| if lower { a < b } else { a > b };
        // a player is the same player by handle, or by name without one
        let same = |s: &Score| match (handle, &s.handle) {
            (Some(h), Some(sh)) => h == sh,
            (None, None) => s.name == name,
            _ => false,
        };
        let improved = match b.scores.iter_mut().find(|s| same(s)) {
            Some(s) if better(value, s.value) => {
                s.value = value;
                s.name = name.to_string();
                s.at = now();
                true
            }
            Some(_) => false,
            None => {
                b.scores.push(Score { name: name.to_string(), handle: handle.map(|h| h.to_string()), value, at: now() });
                true
            }
        };
        if improved {
            b.scores.sort_by(|x, y| if lower { x.value.total_cmp(&y.value) } else { y.value.total_cmp(&x.value) });
            b.scores.truncate(BOARD_SIZE);
            b.dirty = true;
        }
        improved
    }

    /// Adds to a player's count on a board (`game.add`): counts of wins and
    /// the like, which add up across rounds and across a pool's worlds.
    pub fn add(&mut self, creation: &str, board: &str, name: &str, handle: Option<&str>, amount: f64) -> bool {
        if !amount.is_finite() || board.is_empty() || board.len() > 40 {
            return false;
        }
        let creation_boards = self.boards.entry(creation.to_string()).or_default();
        if creation_boards.len() >= 16 && !creation_boards.contains_key(board) {
            return false;
        }
        let b = creation_boards.entry(board.to_string()).or_default();
        b.lower = false;
        let same = |s: &Score| match (handle, &s.handle) {
            (Some(h), Some(sh)) => h == sh,
            (None, None) => s.name == name,
            _ => false,
        };
        match b.scores.iter_mut().find(|s| same(s)) {
            Some(s) => {
                s.value += amount;
                s.name = name.to_string();
                s.at = now();
            }
            None => b.scores.push(Score { name: name.to_string(), handle: handle.map(|h| h.to_string()), value: amount, at: now() }),
        }
        b.scores.sort_by(|x, y| y.value.total_cmp(&x.value));
        b.scores.truncate(BOARD_SIZE);
        b.dirty = true;
        true
    }

    /// Takes a score one world kept (`Scored`), as the supervisor does for
    /// every world it runs.
    pub fn take(&mut self, s: &crate::portals::Scored) -> bool {
        if s.add {
            self.add(&s.creation, &s.board, &s.name, s.handle.as_deref(), s.value)
        } else {
            self.submit(&s.creation, &s.board, s.lower, &s.name, s.handle.as_deref(), s.value)
        }
    }

    pub fn top(&self, creation: &str, board: &str, n: usize) -> Vec<Score> {
        self.boards.get(creation).and_then(|c| c.get(board)).map(|b| b.scores.iter().take(n).cloned().collect()).unwrap_or_default()
    }
}

/// A knob's value from server.toml.
fn knob_of(v: &toml::Value) -> Option<crate::script::KnobValue> {
    use crate::script::KnobValue;
    match v {
        toml::Value::Integer(i) => Some(KnobValue::Number(*i as f64)),
        toml::Value::Float(f) => Some(KnobValue::Number(*f)),
        toml::Value::Boolean(b) => Some(KnobValue::Toggle(*b)),
        toml::Value::String(s) => Some(KnobValue::Color(s.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_server_toml_is_a_working_server() {
        let c: ServerConfig = toml::from_str("").unwrap();
        assert_eq!(c, ServerConfig::default());
        assert!(c.check().is_ok());
        let example: ServerConfig = toml::from_str(ServerConfig::example()).unwrap();
        assert!(example.check().is_ok(), "the example works as it is");
        assert!(toml::from_str::<ServerConfig>("nmae = \"typo\"").is_err(), "typos are caught");
        let listed: ServerConfig = toml::from_str("list = true").unwrap();
        assert!(listed.check().is_err(), "listing needs an address and a token");
        // ops by handle, and a mode everyone's kept in
        let r = ServerConfig::default().rules();
        assert!(r.ops.is_empty() && r.mode.kept() == Some(true), "no ops, and everyone plays survival, unless a server says");
        assert_eq!(r.bring, Bring::Nobody, "only ops bring creations, unless a server says");
        let c = toml::from_str::<ServerConfig>("time = \"noon\"\nweather = \"thunder\"").unwrap();
        assert!(c.check().is_ok());
        assert!((c.held_time().unwrap() - 0.5).abs() < 1e-6, "noon is half the clock");
        assert_eq!(c.held_weather().unwrap().0, crate::sky::Kind::Storm);
        assert!(ServerConfig::default().held_time().is_none() && ServerConfig::default().held_weather().is_none());
        assert!(toml::from_str::<ServerConfig>("time = \"soon\"").unwrap().check().is_err());
        assert!(toml::from_str::<ServerConfig>("weather = \"hail\"").unwrap().check().is_err());
        let w = toml::from_str::<ServerConfig>("season = \"winter\"\nbase = \"only\"\nbase_only = [\"farming\"]").unwrap();
        assert!(w.check().is_ok() && w.held_season() == Some(crate::sky::Season::Winter));
        // a list limits instead of holding; a word is a list of one
        let l = toml::from_str::<ServerConfig>("season = [\"autumn\", \"winter\"]\nweather = [\"snow\", \"fog\"]").unwrap();
        assert!(l.check().is_ok() && l.held_season().is_none() && l.held_weather().is_none());
        assert_eq!((l.seasons().len(), l.weathers().len()), (2, 2));
        assert!(toml::from_str::<ServerConfig>("weather = [\"snow\", \"hail\"]").unwrap().check().is_err());
        use crate::sky::{fit_season, fit_weather, Kind, Season};
        assert_eq!(fit_season(&[Season::Autumn, Season::Winter], Season::Spring), Season::Autumn);
        assert_eq!(fit_season(&[Season::Spring, Season::Autumn], Season::Winter), Season::Spring);
        assert_eq!(fit_weather(&[Kind::Snow, Kind::Fog], Kind::Rain), Kind::Snow);
        assert_eq!(fit_weather(&[Kind::Snow, Kind::Fog], Kind::Clear), Kind::Fog);
        assert_eq!(fit_weather(&[], Kind::Rain), Kind::Rain);
        let allowed = w.base_allowed().unwrap();
        assert!(allowed.contains(&"farming".to_string()) && !allowed.contains(&"boars".to_string()), "only the chosen base creations run");
        assert!(ServerConfig::default().base_allowed().is_none());
        assert!(toml::from_str::<ServerConfig>("season = \"monsoon\"").unwrap().check().is_err());
        assert!(toml::from_str::<ServerConfig>("base = \"only\"\nbase_only = [\"nope\"]").unwrap().check().is_err());
        // knobs a server starts its creations with
        let k = toml::from_str::<ServerConfig>("[knobs.bedwars]\nmin = 4\nmax = 8.5\nlit = true").unwrap();
        k.check().unwrap();
        let v = k.knob_values();
        assert_eq!(v["bedwars"]["min"], crate::script::KnobValue::Number(4.0));
        assert_eq!(v["bedwars"]["lit"], crate::script::KnobValue::Toggle(true));
        assert!(toml::from_str::<ServerConfig>("[knobs.bedwars]\nmin = [4]").unwrap().check().is_err());
        let off = toml::from_str::<ServerConfig>("base_off = [\"boars\"]").unwrap().base_allowed().unwrap();
        assert!(!off.contains(&"boars".to_string()) && off.contains(&"farming".to_string()));
        let r = toml::from_str::<ServerConfig>("ops = [\"@Ada\", \"bo\"]\nmode = \"survival\"").unwrap().rules();
        assert_eq!(r.ops, ["ada", "bo"]);
        assert!(r.is_op(Some("ada"), "") && r.is_op(Some("Bo"), "") && !r.is_op(Some("cy"), "cy") && !r.is_op(None, "ada"), "by handle, signed in");
        let named = toml::from_str::<ServerConfig>("ops = [\"name:Ken\"]").unwrap().rules();
        assert!(named.is_op(None, "Ken") && !named.is_op(None, "Kenny"), "by name with no market");
        assert_eq!(r.mode.kept(), Some(true));
        assert_eq!(toml::from_str::<ServerConfig>("mode = \"creative\"").unwrap().mode.kept(), Some(false));
        assert!(toml::from_str::<ServerConfig>("mode = \"hardcore\"").is_err());
    }

    #[test]
    fn rules_let_in_who_they_should() {
        let mut r = Rules { max_players: 2, ..Default::default() };
        assert_eq!(r.admit("Jo", None, 0).unwrap(), ("Jo".to_string(), None));
        assert!(r.admit("Jo", None, 2).is_err(), "full");
        r.join = Join::SignedIn;
        assert!(r.admit("Jo", None, 0).is_err(), "no pass");
        r.join = Join::List;
        r.allow = vec!["ada".into()];
        assert!(r.admit("Ada", Some("nonsense"), 0).is_err(), "a pass that isn't one");
        r.bring = Bring::SignedIn;
        assert!(!r.may_bring(None) && r.may_bring(Some("ada")));
        assert!(same_address("Riverbend.example.org", "ws://riverbend.example.org:47126/"));
        assert!(same_address("wss://riverbend.example.org", "https://riverbend.example.org:443"));
        assert!(!same_address("wss://riverbend.example.org", "riverbend.example.org:47443"));
    }

    #[test]
    fn boards_keep_each_players_best() {
        let mut b = Boards::default();
        assert!(b.submit("rodeo", "longest ride", false, "Ada", Some("ada"), 12.0));
        assert!(!b.submit("rodeo", "longest ride", false, "Ada", Some("ada"), 8.0), "not a best");
        assert!(b.submit("rodeo", "longest ride", false, "Bo", None, 20.0));
        assert!(b.submit("rodeo", "fastest lap", true, "Bo", None, 31.5));
        assert!(b.submit("rodeo", "fastest lap", true, "Bo", None, 29.0), "lower is better here");
        let top = b.top("rodeo", "longest ride", 10);
        assert_eq!(top.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Bo", "Ada"]);
        assert_eq!(b.top("rodeo", "fastest lap", 1)[0].value, 29.0);
        assert!(!b.submit("rodeo", "x", false, "Bo", None, f64::NAN));
    }
}
