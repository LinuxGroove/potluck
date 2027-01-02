//! potluck-server: a Potluck world that runs with nobody at the keyboard,
//! for friends to join at any time. It serves plain WebSockets on one port
//! and, given a certificate, TLS on another, so it can live at an https
//! address. A web browser pointed at either port sees how many are playing.
//!
//! Its settings are in server.toml in its data folder (an example is
//! written there on the first run), or the file --config names:
//! who may join, what they may do, the creations it always runs, whether
//! it's in the market's server list, and other servers it can send
//! players to. The command line and the POTLUCK_* environment variables
//! win over the file:
//!
//!     potluck-server [--config=server.toml] [--name="Riverbend"] [--port=47126] [--seed=26]
//!                    [--tls-port=443 --cert=fullchain.pem --key=privkey.pem]
//!                    [--data=/var/lib/potluck] [--no-beacon] [--max-players=50]
//!     potluck-server --log [--by=NAME] [--since=2h] [--command=give] [--failed]
//!     potluck-server --test=balloon|path/to/folder|all
//!     potluck-server --typecheck=balloon|path/to/folder|all

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;

use potluck::creations::{Creation, Library, Origin, Payload};
use potluck::hosting::ServerConfig;
use potluck::*;

const SAVE_EVERY: f32 = 60.0;

#[derive(Resource)]
struct Opts {
    cfg: ServerConfig,
    /// The market's key, for passes (fetched before starting).
    market_key: Option<String>,
    /// Creations the server always runs, fetched from the market.
    pinned: Vec<Payload>,
    /// One world of a server of many: how it reaches the others.
    link: Option<potluck::portals::Link>,
    /// A worker's node folder (the supervisor's), where the AI key is kept for every world.
    node_dir: Option<PathBuf>,
}

#[derive(Resource, Default)]
struct Saving {
    since: f32,
}

/// The web map's tiles for this world, drawn every `MAP_EVERY` seconds
/// from what changed.
#[derive(Resource, Default)]
struct WebMap {
    keeper: Option<potluck::webmap::Keeper>,
    since: f32,
    dots: potluck::webmap::Dots,
}

const MAP_EVERY: f32 = 30.0;

fn webmap(time: Res<Time>, mut map: ResMut<WebMap>, mut voxels: ResMut<world::Voxels>, opts: Res<Opts>, scripts: Res<script::Scripts>, net: Res<net::Net>) {
    if !opts.cfg.has_map() {
        return;
    }
    map.since += time.delta_secs();
    if map.since < MAP_EVERY && map.keeper.is_some() {
        return;
    }
    map.since = 0.0;
    let keeper = map.keeper.get_or_insert_with(|| potluck::webmap::Keeper::open(&settings::data_dir().join("map")));
    let palette = potluck::map::Palette::default();
    keeper.step(&mut voxels, &palette);
    // what the map marks, written beside the tiles for the node to send
    let marks = potluck::webmap::markers(&scripts.shared.lock().unwrap().store);
    let text = serde_json::to_string(&marks).unwrap_or_default();
    let file = settings::data_dir().join("map").join("markers.json");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) && keeper.has_tiles() {
        let _ = std::fs::write(&file, text);
    }
    // adults who turned it on, shown late and roughly (`webmap::Dots`)
    let here = net.remote_players().into_iter().filter_map(|p| p.map_dot()).collect();
    let dots = map.dots.step(time.elapsed_secs_f64(), here);
    let text = serde_json::to_string(&dots).unwrap_or_default();
    let file = settings::data_dir().join("map").join("players.json");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) && map.keeper.as_ref().is_some_and(|k| k.has_tiles()) {
        let _ = std::fs::write(&file, text);
    }
}

fn arg(args: &[String], key: &str, env: &str) -> Option<String> {
    args.iter().find_map(|a| a.strip_prefix(&format!("--{key}=")).map(|s| s.to_string())).or_else(|| std::env::var(env).ok().filter(|v| !v.is_empty()))
}

fn world_file() -> PathBuf {
    settings::data_dir().join("world.potluck")
}

fn creations_file() -> PathBuf {
    settings::data_dir().join("world-creations.json")
}

fn boards_file() -> PathBuf {
    settings::data_dir().join("boards.json")
}

/// What creations keep with `@potluck/store`.
fn store_file() -> PathBuf {
    settings::data_dir().join("store.json")
}

const HELP: &str = "Options (or the POTLUCK_* environment variables; these win over server.toml):
  --config=FILE        the settings file (POTLUCK_CONFIG), server.toml in the data folder by default
  --name=NAME          what players see (POTLUCK_NAME)
  --port=47126         plain WebSocket and status page (POTLUCK_PORT)
  --tls-port=443       TLS: wss:// and https:// (POTLUCK_TLS_PORT)
  --cert=FILE          TLS certificate chain, PEM (POTLUCK_CERT)
  --key=FILE           TLS private key, PEM (POTLUCK_KEY)
  --seed=26            the world's seed for a new world (POTLUCK_SEED)
  --max-players=50     how many may play at once (POTLUCK_MAX_PLAYERS)
  --data=DIR           where the world is kept (POTLUCK_HOME)
  --no-beacon          don't announce the world on the local network
  --ai-players=N       how many AI players the world takes (POTLUCK_AI_PLAYERS); the
                       key they prove themselves with is made in the data folder
                       (ai.key) and shown by the snap's `info --ai-key`
  --ai-key-rotate      make a new AI key and stop (every AI player must be given it)
  --log                print every command run in this server's worlds and stop,
                       with --by=NAME, --command=give, --since=2h, --failed or
                       --id=N for some of them. It checks that the log is whole
                       and ends with 1 if a line was changed or taken out
  --check              read the settings, say what's wrong, and stop
  --test=CREATION      run a creation's own tests (its test.luau) in a fresh world
                       and stop: an id, a folder, or all for every one that has
                       tests. It ends with 1 if any failed, for scripts and CI
  --map=DIR            draw the world's web map into DIR (z/x/y.png tiles) and stop:
                       the island from --seed, or a saved world with --world=FILE
  --trial=CODE[@N]     try a game from the market for the Arcade: its own tests,
                       then --bots=N bots playing it for a minute, and print how
                       it went as JSON (the fleet's nodes run this themselves)
  --typecheck=CREATION type check a creation's files with the API's types and
                       say what's sure to be wrong: an id, a folder, or all.
                       It ends with 1 if anything was, for scripts and CI";

/// The settings: server.toml, then the environment and command line over it.
/// This server's ores key, made the first time and kept beside the world,
/// so its ores stay where they were.
fn ores_key() -> u32 {
    let path = settings::data_dir().join("ores.key");
    if let Some(k) = std::fs::read_to_string(&path).ok().and_then(|t| t.trim().parse::<u32>().ok()).filter(|k| *k != 0) {
        return k;
    }
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1));
    let k = (h.finish() as u32).max(1);
    let _ = std::fs::write(&path, k.to_string());
    k
}

fn config_path(args: &[String]) -> PathBuf {
    arg(args, "config", "POTLUCK_CONFIG").map(PathBuf::from).unwrap_or_else(|| settings::data_dir().join("server.toml"))
}

/// A worker's argument (set only by the supervisor, never from the environment).
fn worker_arg(args: &[String], key: &str) -> Option<String> {
    args.iter().find_map(|a| a.strip_prefix(&format!("--{key}=")).map(|s| s.to_string()))
}

/// One world's worker: what it knows of the others, from the shared
/// settings, the server's key and the folder for inventory groups.
fn worker_link(base: &ServerConfig, id: &str, args: &[String]) -> potluck::portals::Link {
    use potluck::portals::{Link, LinkState, Signer};
    let signer = worker_arg(args, "fleet-key").and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| Signer::from_secret(&t));
    let m = &base.multi;
    let entry = m.local().into_iter().find(|w| w.id == id);
    let mut trusted: Vec<String> = signer.iter().map(|s| s.public()).collect();
    trusted.extend(m.peers.iter().cloned());
    let mut me = vec![id.to_string(), m.address_of(base, id)];
    if m.front().as_deref() == Some(id) && !base.address.is_empty() {
        me.push(base.address.clone());
    }
    let state = LinkState {
        here: id.to_string(),
        lobby: m.lobby_id(),
        back: m.lobby.back,
        no_map: m.lobby_id().as_deref() == Some(id) && !m.lobby_has_map(),
        portals: m.portal_list(base),
        ours: base.ours(),
        trusted,
        me,
        tick_budget_ms: entry.as_ref().map(|e| e.tick_budget_ms).unwrap_or(0.0),
        creations_max: entry.as_ref().map(|e| e.creations_max).unwrap_or(0),
        bring_max_per_player: entry.as_ref().map(|e| e.bring_max_per_player).unwrap_or(0),
        inventory_group: entry.as_ref().map(|e| e.inventory_group.clone()).unwrap_or_default(),
        groups_dir: worker_arg(args, "groups").map(PathBuf::from),
        ..Default::default()
    };
    Link { state: std::sync::Arc::new(std::sync::Mutex::new(state)), signer }
}

fn settings_from(args: &[String]) -> Result<ServerConfig, String> {
    let path = config_path(args);
    if !path.exists() && arg(args, "config", "POTLUCK_CONFIG").is_none() {
        // somewhere to start: every setting, commented
        let _ = std::fs::write(&path, ServerConfig::example());
    }
    let mut c = ServerConfig::read(&path)?;
    if let Some(v) = arg(args, "name", "POTLUCK_NAME") {
        c.name = v;
    }
    if let Some(v) = arg(args, "port", "POTLUCK_PORT").and_then(|p| p.parse().ok()) {
        c.port = v;
    }
    if let Some(v) = arg(args, "seed", "POTLUCK_SEED").and_then(|p| p.parse().ok()) {
        c.seed = v;
    }
    if let Some(v) = arg(args, "max-players", "POTLUCK_MAX_PLAYERS").and_then(|p| p.parse().ok()) {
        c.max_players = v;
    }
    if let Some(v) = arg(args, "cert", "POTLUCK_CERT") {
        c.cert = Some(v);
    }
    if let Some(v) = arg(args, "key", "POTLUCK_KEY") {
        c.key = Some(v);
    }
    if let Some(v) = arg(args, "tls-port", "POTLUCK_TLS_PORT").and_then(|p| p.parse().ok()) {
        c.tls_port = Some(v);
    }
    if args.iter().any(|a| a == "--no-beacon") {
        c.beacon = false;
    }
    if let Some(v) = arg(args, "ai-players", "POTLUCK_AI_PLAYERS").and_then(|p| p.parse().ok()) {
        c.ai.players = v;
    }
    c.check()?;
    Ok(c)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("potluck-server {}\n\n{HELP}", share::version());
        return;
    }
    if let Some(d) = args.iter().find_map(|a| a.strip_prefix("--data=")) {
        // set before any thread starts
        unsafe { std::env::set_var("POTLUCK_HOME", d) };
    }
    let _ = std::fs::create_dir_all(settings::data_dir());
    if let Some(what) = args.iter().find_map(|a| a.strip_prefix("--test=")) {
        let seed = arg(&args, "seed", "POTLUCK_SEED").and_then(|s| s.parse().ok()).unwrap_or(SEED);
        std::process::exit(potluck::cli::test("potluck-server", what, seed));
    }
    if let Some(out) = args.iter().find_map(|a| a.strip_prefix("--map=")) {
        let seed = arg(&args, "seed", "POTLUCK_SEED").and_then(|s| s.parse().ok()).unwrap_or(SEED);
        std::process::exit(potluck::cli::map("potluck-server", out, args.iter().find_map(|a| a.strip_prefix("--world=")), seed));
    }
    if let Some(what) = args.iter().find_map(|a| a.strip_prefix("--typecheck=")) {
        std::process::exit(potluck::cli::typecheck("potluck-server", what));
    }
    if args.iter().any(|a| a == "--log") {
        std::process::exit(potluck::cmdlog::cli(&settings::data_dir(), &args));
    }
    if args.iter().any(|a| a == "--ai-key-rotate") {
        match crate::ai::rotate_key(&settings::data_dir()) {
            Ok(_) => println!("A new AI key is in {}. AI players with the old one can't join now.", settings::data_dir().join("ai.key").display()),
            Err(e) => {
                eprintln!("potluck-server: couldn't make a new AI key: {e}");
                std::process::exit(2);
            }
        }
        return;
    }
    let cfg = match settings_from(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("potluck-server: {e}");
            std::process::exit(2);
        }
    };
    if let Some(what) = worker_arg(&args, "trial") {
        let bots = worker_arg(&args, "bots").and_then(|b| b.parse().ok()).unwrap_or(8);
        let t = trial(&cfg, &what, bots);
        println!("{}", serde_json::to_string(&t).unwrap_or_default());
        return;
    }
    // save before going on Ctrl-C, SIGTERM or SIGHUP
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = stop.clone();
        if let Err(e) = ctrlc::set_handler(move || {
            STOP.store(true, Ordering::SeqCst);
            stop.store(true, Ordering::SeqCst);
        }) {
            eprintln!("Can't catch stop signals ({e}); the world saves every minute");
        }
    }
    // one world of many, started by its supervisor
    let worker = worker_arg(&args, "worker");
    let (cfg, link) = match &worker {
        Some(id) => {
            let mut base = cfg;
            // worlds the fleet gave this node are kept beside the settings
            if let Some(root) = worker_arg(&args, "control").map(PathBuf::from).and_then(|c| c.parent().map(|p| p.to_path_buf())) {
                base.multi.take_given(&potluck::fleet::given_worlds(&root));
            }
            let link = worker_link(&base, id, &args);
            match base.multi.config_for(&base, id) {
                Ok(c) => (c, Some(link)),
                Err(e) => {
                    eprintln!("potluck-server: {e}");
                    std::process::exit(2);
                }
            }
        }
        None => (cfg, None),
    };
    if worker.is_none() && cfg.multi.many() {
        if args.iter().any(|a| a == "--check") {
            println!("The settings are fine: {} worlds on this server.", cfg.multi.local().len());
            for (id, port) in cfg.multi.ports(&cfg) {
                let c = cfg.multi.config_for(&cfg, &id).map(|c| c.name).unwrap_or_default();
                println!("  {id}: {c}, port {port}, {}", cfg.multi.address_of(&cfg, &id));
            }
            for w in cfg.multi.worlds.iter().filter(|w| w.is_remote()) {
                println!("  {}: on another server, {}", w.id, w.remote);
            }
            return;
        }
        run_supervisor(cfg, config_path(&args), stop);
        return;
    }
    if args.iter().any(|a| a == "--check") {
        println!("The settings are fine: {} on port {}, up to {} players, {} pinned creations.", cfg.name, cfg.port, cfg.max_players, cfg.creations.len());
        return;
    }
    // the market: its key checks passes, and pinned creations come from it
    let market = share::MarketLink::new(&cfg.market, &cfg.market_token);
    let market_key = match market.key() {
        Ok(k) => Some(k),
        Err(e) => {
            eprintln!("potluck-server: couldn't reach the market at {} ({e}); players come in without passes", cfg.market);
            None
        }
    };
    let mut pinned = vec![];
    for c in &cfg.creations {
        let (code, version) = match c.split_once('@') {
            Some((code, v)) => (code, v.parse().ok()),
            None => (c.as_str(), None),
        };
        match market.load(code, version) {
            // an all-ages server runs only what the market checked for every age
            Ok(p) if cfg.all_ages && !p.all_ages => eprintln!("potluck-server: leaves out {} ({c}): this server is for all ages, and the market hasn't checked it for every age", p.manifest.name),
            Ok(p) => {
                eprintln!("potluck-server: runs {} by {} ({c})", p.manifest.name, p.manifest.by);
                pinned.push(p);
            }
            Err(e) => eprintln!("potluck-server: couldn't load {c}: {e}"),
        }
    }
    // a world from the market: its setup goes into these settings, its blocks
    // into a save that isn't there yet, and what it runs is fetched
    let mut cfg = cfg;
    let mut own = potluck::commands::own::Own::default();
    if !cfg.from.trim().is_empty() {
        let from = cfg.from.clone();
        let (code, version) = match from.split_once('@') {
            Some((code, v)) => (code.to_string(), v.parse().ok()),
            None => (from.clone(), None),
        };
        let applied = market.load(&code, version).and_then(|p| potluck::worlds::apply_to_server(&mut cfg, &p).map(|a| (p.manifest.name, a)));
        match applied {
            Ok((name, a)) => {
                eprintln!("potluck-server: runs the world {name} ({from})");
                if !world_file().exists() {
                    if let Some(b) = a.blocks {
                        let _ = std::fs::create_dir_all(settings::data_dir());
                        let _ = std::fs::write(world_file(), b);
                    }
                    if let (Some(st), false) = (a.store, store_file().exists()) {
                        let _ = std::fs::write(store_file(), st);
                    }
                }
                (own.files, own.shared) = (a.functions, a.own);
                for w in a.wants {
                    match market.load(&w.code, w.version) {
                        Ok(p) if cfg.all_ages && !p.all_ages => eprintln!("potluck-server: leaves out {} ({}): this server is for all ages, and the market hasn't checked it for every age", p.manifest.name, w.code),
                        Ok(p) => {
                            eprintln!("potluck-server: runs {} by {} ({})", p.manifest.name, p.manifest.by, w.code);
                            pinned.push(p);
                        }
                        Err(e) => {
                            eprintln!("potluck-server: the world {name} needs {} ({}), which didn't load: {e}", w.name, w.code);
                            std::process::exit(2);
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("potluck-server: couldn't load the world {from}: {e}");
                std::process::exit(2);
            }
        }
    }
    // the supervisor hears how this world is, and tells it of the others
    if let (Some(link), Some(control)) = (&link, worker_arg(&args, "control")) {
        if let Err(e) = potluck::supervisor::connect(std::path::Path::new(&control), link) {
            eprintln!("potluck-server: couldn't reach the supervisor at {control} ({e})");
            std::process::exit(2);
        }
    }

    let mut app = App::new();
    app.add_plugins((MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / 30.0))), bevy::log::LogPlugin::default()));
    sim(&mut app, cfg.seed);
    // a server that keeps its ores to itself puts them by a key of its own
    let ores = cfg.hides_ores().then(ores_key);
    if let Some(k) = ores {
        app.insert_resource(world::generate_with(cfg.seed, Some(k)));
        info!("Ores are kept to this server (ores.key); players see only those in view");
    }
    // a plaza Lobby runs its arches and nothing else, and a Lobby saved as
    // an island before is set aside, not loaded over the plaza
    let plaza = world::is_plaza(cfg.seed);
    if plaza {
        app.insert_resource(potluck::game::OnlyBase(vec!["lobby".into()]));
    }
    // a world that limits its base creations runs only those
    if !plaza {
        if let Some(allowed) = cfg.base_allowed() {
            info!("Runs {} of the base game's creations (base = {})", allowed.len(), cfg.base);
            app.insert_resource(potluck::game::OnlyBase(allowed));
        }
    }
    if !cfg.knobs.is_empty() {
        app.insert_resource(potluck::game::StartKnobs(cfg.knob_values()));
    }
    // a world kept from before
    if let Ok(bytes) = std::fs::read(world_file()) {
        match potluck::underground::with_ores(ores.or(Some(0)), || made::read_world(&bytes)) {
            Some(v) if world::is_void(cfg.seed) && v.seed != cfg.seed => {
                let dir = settings::data_dir();
                for f in ["world.potluck", "store.json", "world-creations.json"] {
                    if dir.join(f).exists() {
                        let _ = std::fs::rename(dir.join(f), dir.join(format!("land-{f}")));
                    }
                }
                info!("This world has no land now (land = \"void\"); the world it had is kept beside it as land-world.potluck");
            }
            Some(v) if plaza && v.seed != cfg.seed => {
                let dir = settings::data_dir();
                for f in ["world.potluck", "store.json", "boards.json", "world-creations.json"] {
                    if dir.join(f).exists() {
                        let _ = std::fs::rename(dir.join(f), dir.join(format!("island-{f}")));
                    }
                }
                info!("The Lobby is a plaza now; its island is kept beside it as island-world.potluck");
            }
            Some(v) => {
                info!("Loaded the world from {}", world_file().display());
                app.insert_resource(v);
            }
            None => warn!("{} is damaged; starting a new world", world_file().display()),
        }
    }
    let mut s = settings::Settings::default();
    s.name = cfg.name.clone();
    {
        let scripts = app.world().resource::<script::Scripts>();
        let mut shared = scripts.shared.lock().unwrap();
        shared.boards = hosting::Boards::load(&boards_file());
        shared.store = script::Store::load(&store_file());
        shared.links = cfg.links.keys().cloned().collect();
        shared.danger = cfg.danger;
        shared.rules = cfg.world_rules();
        shared.kit = cfg.kit.clone();
    }
    (own.functions, own.commands) = (cfg.functions.clone(), cfg.commands.clone());
    if let Some(f) = potluck::commands::own::missing(&own, Some(&settings::data_dir())) {
        warn!("The world's own functions name {f}, which isn't in {}", settings::data_dir().display());
    }
    app.world_mut().resource_mut::<script::Scripts>().set_own(own);
    app.world_mut().resource_mut::<net::Net>().cheats = cfg.cheats;
    app.world_mut().resource_mut::<net::Net>().makers = cfg.creation_developers;
    // a held time stands still, and held weather never runs out
    if let Some(t) = cfg.held_time() {
        let mut c = app.world_mut().resource_mut::<render::Clock>();
        c.time = t;
        c.running = false;
        app.world_mut().resource_mut::<script::Scripts>().set_day(t);
    }
    {
        // several seasons or kinds of weather limit what creations pick
        let (seasons, weather) = (cfg.seasons(), cfg.weathers());
        let weather: Vec<_> = weather.into_iter().map(|w| w.0).collect();
        app.world_mut().resource_mut::<script::Scripts>().limit_sky(
            if seasons.len() > 1 { seasons.clone() } else { Vec::new() },
            if weather.len() > 1 { weather } else { Vec::new() },
        );
        app.world_mut().resource_mut::<script::Scripts>().fit_sky();
        app.world_mut().resource_mut::<sky::Weather>().fresh = true;
    }
    if let Some(season) = cfg.held_season() {
        app.world_mut().resource_mut::<sky::Weather>().fresh = true;
        app.world_mut().resource_mut::<script::Scripts>().lock_season(Some(season));
    }
    if let Some((kind, strength)) = cfg.held_weather() {
        app.world_mut().resource_mut::<sky::Weather>().fresh = true;
        app.world_mut().resource_mut::<script::Scripts>().hold_weather(kind, strength, f32::MAX / 4.0);
    }
    // who its ops keep out and let in
    app.world_mut().resource_mut::<net::Net>().door = potluck::door::Door::server(settings::data_dir());
    // and every command
    app.insert_resource(potluck::cmdlog::CommandLog::server(settings::data_dir()));
    {
        // every line of chat, for the operator; their own word list, if they keep one
        let mut chat = app.world_mut().resource_mut::<chat::Chat>();
        chat.log = Some(potluck::chatlog::ChatLog::new(settings::data_dir()));
        if let Ok(words) = std::fs::read_to_string(settings::data_dir().join("chat_words.txt")) {
            chat.use_words(&words);
            info!("Chat hides the words in {}", settings::data_dir().join("chat_words.txt").display());
        }
    }
    let node_dir = worker.as_ref().and_then(|_| worker_arg(&args, "control")).map(PathBuf::from).and_then(|c| c.parent().map(|p| p.to_path_buf()));
    // a world of many lists itself only through its supervisor's front world
    let listing = (cfg.list && worker.as_ref().is_none_or(|id| cfg.multi.front().as_deref() == Some(id.as_str()) || !cfg.multi.many())).then(|| (cfg.clone(), Arc::new(market)));
    // a world of many hands its scores to the supervisor, which sends the boards
    let own_boards = link.is_none();
    // players' progress is kept with their accounts on our own servers, and
    // in files here on anyone else's
    {
        use potluck::saves::{Desk, Keeper, Way};
        let mut keeper = app.world_mut().resource_mut::<Keeper>();
        match (&link, &worker) {
            (Some(l), Some(id)) if l.state.lock().unwrap().ours => {
                keeper.place = id.clone();
                keeper.way = Way::Supervisor(l.clone());
            }
            (None, _) if cfg.ours() => {
                keeper.place = "world".into();
                keeper.way = Way::Desk(Desk::market(share::MarketLink::new(&cfg.market, &cfg.market_token), settings::data_dir().join("saves-waiting.json")));
            }
            _ => {}
        }
    }
    if let Some(l) = &link {
        app.insert_resource(travel::Travel::new(l.clone(), cfg.max_players)).add_systems(Update, travel::travel.after(Sim));
    }
    app.insert_resource(s)
        .insert_resource(Opts { cfg, market_key, pinned, link, node_dir })
        .init_resource::<Saving>()
        .init_resource::<WebMap>()
        .add_systems(Startup, (open, bring_saved, bring_pinned).chain().after(start_marker))
        .add_systems(Update, (clock, log_toasts, autosave, webmap).after(Sim));
    app.add_systems(Startup, start_marker);
    if let Some((cfg, link)) = listing {
        app.insert_resource(Listing { cfg, link, since: 55.0, busy: Arc::new(AtomicBool::new(false)), own_boards }).add_systems(Update, list_on_market.after(Sim));
    }
    app.run();
}

fn start_marker() {}

fn open(opts: Res<Opts>, mut net: ResMut<net::Net>, mut exit: MessageWriter<AppExit>) {
    let c = &opts.cfg;
    let tls = match (&c.cert, &c.key) {
        (Some(cert), Some(key)) => Some((PathBuf::from(cert), PathBuf::from(key), c.tls_port.unwrap_or(443))),
        _ => None,
    };
    let mut rules = c.rules();
    rules.market_key = opts.market_key.clone();
    rules.link = opts.link.clone();
    if c.ai.players > 0 {
        // a world's worker takes the node's key (in the supervisor's folder, above its own), so one
        // key lets AI players into every world here, and into every node it's copied to
        let keys = opts.node_dir.clone().unwrap_or_else(settings::data_dir);
        match crate::ai::load_or_make_key(&keys) {
            Ok(k) => {
                rules.ai_key = Some(k);
                info!("AI players: up to {}. The key is in {}", c.ai.players, keys.join("ai.key").display());
            }
            Err(e) => error!("Couldn't make the AI key ({e}): no AI players can join"),
        }
    }
    if let Some(k) = &opts.market_key {
        crate::tagpass::set_key(k);
    }
    let o = net::HostOptions { name: c.name.clone(), port: c.port, tls: tls.clone(), beacon: c.beacon, rules };
    match net.host_with(o) {
        Ok(addr) => {
            info!("{} is open at ws://{addr} (and http://{addr} for its status page)", c.name);
            if let Some((_, _, p)) = &tls {
                info!("TLS on port {p}: players join with wss://<your domain>:{p} or https://<your domain>");
            }
        }
        Err(e) => {
            error!("Couldn't open the world: {e}");
            exit.write(AppExit::error());
        }
    }
}

/// Creations players brought last time come back.
fn bring_saved(mut lib: ResMut<Library>, mut scripts: ResMut<script::Scripts>, mut herd: ResMut<creatures::Herd>, mut net: ResMut<net::Net>, mut toasts: ResMut<ui::Toasts>) {
    let Ok(text) = std::fs::read_to_string(creations_file()) else { return };
    let Ok(list) = serde_json::from_str::<Vec<Payload>>(&text) else { return };
    for p in list {
        let by = p.manifest.by.clone();
        if let Ok(c) = Creation::from_payload(p, Origin::Friend(by)) {
            let id = lib.add(c);
            game::bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
        }
    }
}

/// Fetches a game from the market, as an Arcade copy would, and tries it.
fn trial(cfg: &ServerConfig, what: &str, bots: usize) -> potluck::testing::Trial {
    let no = |problem: String| potluck::testing::Trial { problem, ..Default::default() };
    let (code, version) = match what.split_once('@') {
        Some((code, v)) => (code, v.parse().ok()),
        None => (what, None),
    };
    let p = match share::MarketLink::new(&cfg.market, &cfg.market_token).load(code, version) {
        Ok(p) => p,
        Err(e) => return no(format!("It couldn't be loaded: {e}")),
    };
    match Creation::from_payload(p, Origin::Code(code.to_string())) {
        Ok(c) => potluck::testing::trial(&c, &world::generate(SEED), bots.clamp(1, 32), 60),
        Err(e) => no(format!("It couldn't be read: {e}")),
    }
}

/// The creations server.toml pins, fetched from the market at start.
fn bring_pinned(opts: Res<Opts>, mut lib: ResMut<Library>, mut scripts: ResMut<script::Scripts>, mut herd: ResMut<creatures::Herd>, mut net: ResMut<net::Net>, mut toasts: ResMut<ui::Toasts>) {
    for p in &opts.pinned {
        let code = p.code.clone().unwrap_or_default();
        if let Ok(c) = Creation::from_payload(p.clone(), Origin::Code(code)) {
            let id = lib.add(c);
            game::bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
        }
    }
}

/// The market's server list: a heartbeat every minute with who's here and
/// what runs, and boards that changed. Off the main thread, so a slow
/// market never holds up the world.
#[derive(Resource)]
struct Listing {
    cfg: ServerConfig,
    link: Arc<share::MarketLink>,
    since: f32,
    busy: Arc<AtomicBool>,
    /// Sends this world's boards itself (not a world of many).
    own_boards: bool,
}

fn list_on_market(time: Res<Time>, mut listing: ResMut<Listing>, net: Res<net::Net>, lib: Res<Library>, scripts: Res<script::Scripts>) {
    listing.since += time.delta_secs();
    if listing.since < 60.0 || listing.busy.load(Ordering::SeqCst) {
        return;
    }
    listing.since = 0.0;
    let players: Vec<String> = net.remote_players().iter().map(|p| p.name.clone()).collect();
    let creations: Vec<serde_json::Value> = lib
        .running
        .iter()
        .filter_map(|id| lib.list.get(id))
        .filter(|c| c.origin != Origin::Base)
        .map(|c| serde_json::json!({ "name": c.manifest.name, "code": c.code }))
        .collect();
    let c = &listing.cfg;
    let body = serde_json::json!({
        "name": c.name, "about": c.about, "address": c.address, "players": players.len(), "max_players": c.max_players,
        "join": c.join, "creations": creations, "version": share::version(), "protocol": net::PROTOCOL, "all_ages": c.all_ages,
        // a node of the official fleet: the market lists its worlds and games
        // from the fleet, and takes this only for the boards
        "official": c.official || !c.multi.fleet.token.trim().is_empty(),
    });
    // boards that changed since the market last heard, by creation code
    let boards: Vec<serde_json::Value> = if !listing.own_boards {
        vec![]
    } else {
        let mut shared = scripts.shared.lock().unwrap();
        let mut out = vec![];
        for (cid, bs) in shared.boards.boards.iter_mut() {
            // by market code, or the base game's own by name
            let which = match lib.list.get(cid) {
                Some(c) if c.origin == Origin::Base => serde_json::json!({ "base": cid }),
                Some(c) => match &c.code {
                    Some(code) => serde_json::json!({ "creation": code }),
                    None => continue,
                },
                None => continue,
            };
            for (name, b) in bs.iter_mut().filter(|(_, b)| b.dirty) {
                b.dirty = false;
                let mut post = which.clone();
                post["board"] = serde_json::json!(name);
                post["lower"] = serde_json::json!(b.lower);
                post["scores"] = serde_json::json!(b.scores.iter().take(20).collect::<Vec<_>>());
                out.push(post);
            }
        }
        out
    };
    let link = listing.link.clone();
    let busy = listing.busy.clone();
    busy.store(true, Ordering::SeqCst);
    std::thread::spawn(move || {
        if let Err(e) = link.heartbeat(&body) {
            eprintln!("potluck-server: the server list didn't take this server ({e})");
        }
        if !boards.is_empty() {
            if let Err(e) = link.boards(&serde_json::json!({ "boards": boards })) {
                eprintln!("potluck-server: boards didn't reach the market ({e})");
            }
        }
        busy.store(false, Ordering::SeqCst);
    });
}

fn clock(time: Res<Time>, mut clock: ResMut<render::Clock>) {
    if !clock.running {
        return;
    }
    clock.time = (clock.time + time.delta_secs() / (20.0 * 60.0)) % 1.0;
}

fn log_toasts(mut toasts: ResMut<ui::Toasts>) {
    for (t, _) in toasts.0.drain(..) {
        info!("{t}");
    }
}

/// Set by Ctrl-C, or by systemd (or snapd) stopping the service.
static STOP: AtomicBool = AtomicBool::new(false);

fn autosave(time: Res<Time>, mut saving: ResMut<Saving>, voxels: Res<world::Voxels>, lib: Res<Library>, scripts: Res<script::Scripts>, travel: Option<Res<travel::Travel>>, mut keeper: ResMut<potluck::saves::Keeper>, mut exit: MessageWriter<AppExit>) {
    saving.since += time.delta_secs();
    let stopping = STOP.load(Ordering::SeqCst) || travel.as_ref().is_some_and(|t| t.stopping());
    if saving.since < SAVE_EVERY && !stopping {
        return;
    }
    saving.since = 0.0;
    save(&voxels, &lib);
    {
        let mut shared = scripts.shared.lock().unwrap();
        shared.boards.save(&boards_file());
        shared.store.save(&store_file());
        if stopping {
            keeper.close_all(&mut shared.saves);
        }
    }
    // the fleet backs up what was saved
    if let Some(t) = &travel {
        t.link.state.lock().unwrap().outbox.push(potluck::portals::Up::Saved);
    }
    if stopping {
        info!("Saved the world; stopping");
        exit.write(AppExit::Success);
    }
}

fn save(voxels: &world::Voxels, lib: &Library) {
    let bytes = made::world_bytes(voxels);
    let tmp = world_file().with_extension("tmp");
    if std::fs::write(&tmp, &bytes).and_then(|_| std::fs::rename(&tmp, world_file())).is_err() {
        warn!("Couldn't save the world to {}", world_file().display());
    } else {
        potluck::cmdlog::saved(&settings::data_dir());
    }
    // pinned creations come from the market again at the next start
    let brought: Vec<Payload> = lib.running.iter().filter_map(|id| lib.list.get(id)).filter(|c| !matches!(c.origin, Origin::Base | Origin::Code(_))).map(|c| c.payload()).collect();
    let _ = std::fs::write(creations_file(), serde_json::to_string(&brought).unwrap_or_default());
}

/// A server of many worlds: no world here, only the workers that run them.
fn run_supervisor(cfg: ServerConfig, config: PathBuf, stop: Arc<AtomicBool>) {
    let data = settings::data_dir();
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("potluck-server"));
    let mut sup = match potluck::supervisor::Supervisor::new(cfg.clone(), config, data.clone(), exe) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("potluck-server: couldn't make the server's key in {} ({e})", data.display());
            std::process::exit(2);
        }
    };
    if let Err(e) = sup.open() {
        eprintln!("potluck-server: couldn't start the worlds ({e})");
        std::process::exit(2);
    }
    eprintln!("potluck-server: {} worlds; key {}", cfg.multi.local().len(), sup.public_key());
    if let Some(node) = potluck::fleet::Node::new(&cfg, &data, sup.public_key()) {
        let (shared, stop) = (sup.shared.clone(), stop.clone());
        std::thread::spawn(move || node.run(shared, stop));
    }
    sup.run(stop);
}
