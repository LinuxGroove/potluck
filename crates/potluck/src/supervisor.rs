//! The supervisor: a `potluck-server` whose server.toml lists worlds runs
//! one worker process per world (the same binary, `--worker=<id>`), starts
//! them, wakes and puts them to sleep, restarts one that falls over, keeps
//! every world's portals up to date, checks remote worlds, and, as a node
//! of the official fleet, talks to the market's registry (`fleet.rs`).
//!
//! Workers talk to it over a Unix socket in the data folder, a JSON line at
//! a time (`portals::Up` and `portals::Down`). Nothing here runs a world:
//! a supervisor that stops leaves its workers to save and stop too.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::hosting::ServerConfig;
use crate::portals::{Down, Link, LinkState, Portal, Signer, State, Up, WorldEntry, WorldStatus};

/// The control socket's name in the data folder.
pub const SOCKET: &str = "control.sock";
/// Restarts allowed in `RESTART_WINDOW` before a world is left down.
const RESTARTS: usize = 5;
const RESTART_WINDOW: Duration = Duration::from_secs(600);
/// How long a world gets to save and stop before it's killed.
const STOP_GRACE: Duration = Duration::from_secs(25);
/// A world that hasn't said how it is for this long is treated as down.
const QUIET: Duration = Duration::from_secs(30);
/// A mini game the schedule closed waits this long for its round to end,
/// and this long after telling people who are only waiting in its room.
const DRAIN_MAX: Duration = Duration::from_secs(45 * 60);
const DRAIN_GRACE: Duration = Duration::from_secs(90);

/// What a mini game the schedule closed does next: `round` is where its
/// round is (`game.round`), `humans` who's in it besides AI players, `asked`
/// how long ago it was closed and `told` how long ago its players heard.
#[derive(Debug, PartialEq, Eq)]
pub enum Drain {
    Wait,
    Tell,
    Stop,
}

pub fn drain_step(round: &str, humans: usize, asked: Duration, told: Option<Duration>) -> Drain {
    if humans == 0 || asked > DRAIN_MAX {
        return Drain::Stop;
    }
    if told.is_none() {
        return Drain::Tell;
    }
    // a round never stops under its players; a room that's only waiting does, after a grace
    if matches!(round, "starting" | "playing" | "ending") || told.is_some_and(|t| t < DRAIN_GRACE) {
        return Drain::Wait;
    }
    Drain::Stop
}

/// Where many worlds keep what's theirs together: the shared signing key,
/// the inventory groups, the socket.
pub fn groups_dir(data: &Path) -> PathBuf {
    data.join("groups")
}

struct Worker {
    entry: WorldEntry,
    cfg: ServerConfig,
    child: Option<Child>,
    out: Option<Sender<Down>>,
    status: Option<WorldStatus>,
    heard: Instant,
    state: State,
    empty_since: Option<Instant>,
    restarts: Vec<Instant>,
    stopping: Option<Instant>,
    /// Kept running: the Lobby and the front world never sleep.
    always: bool,
    /// Asked to stay asleep (the console, or a world leased elsewhere).
    held: bool,
    maintenance: Option<(i64, String)>,
    /// The schedule closed this mini game: when, and whether its players have
    /// been told it's going. It stops once no round is running.
    drain: Option<(Instant, Option<Instant>)>,
    /// Asked to restart: started again once it has stopped.
    again: bool,
    /// An Arcade copy that goes for good once it has stopped.
    gone: bool,
    /// What an Arcade copy has used of a processor lately (`Usage`).
    usage: Usage,
}

/// What the supervisor tells the fleet thread, and hears back.
#[derive(Default)]
pub struct Shared {
    pub worlds: BTreeMap<String, (State, Option<WorldStatus>, ServerConfig)>,
    /// Worlds the schedule closed, finishing their round.
    pub draining: Vec<String>,
    /// Arcade copies stopped for good, and why.
    pub over: BTreeMap<String, String>,
    /// Something the market should hear before the next heartbeat's time.
    pub beat_now: bool,
    /// From the fleet: actions to do.
    pub actions: Vec<crate::fleet::Action>,
    /// Results of actions and console commands, for the fleet.
    pub done: Vec<(u64, bool, String)>,
    /// Worlds the fleet says this node may run, and worlds it has to let go.
    pub leased: Option<Vec<String>>,
    /// Portals for worlds on other nodes of the fleet.
    pub fleet_portals: Vec<Portal>,
    /// Other nodes' keys, whose tickets every world here takes.
    pub fleet_keys: Vec<String>,
    /// Worlds the console gave this node (kept in fleet-worlds.toml).
    pub given: Vec<WorldEntry>,
    /// Worlds saved since the fleet last backed up.
    pub saved: Vec<String>,
    /// Each world's [[world]] table as TOML, to hand it to another node.
    pub tables: BTreeMap<String, String>,
    /// Each local world's folder, for backups.
    pub folders: BTreeMap<String, PathBuf>,
}

pub struct Supervisor {
    pub base: ServerConfig,
    config: PathBuf,
    data: PathBuf,
    exe: PathBuf,
    workers: BTreeMap<String, Worker>,
    portals: Vec<Portal>,
    /// Remote worlds' last word: (state, players, max, protocol, all ages).
    remote: Arc<Mutex<BTreeMap<String, (State, usize, usize, u32)>>>,
    /// Worlds elsewhere whose status pages are read, and whether anyone's
    /// here to see the answer.
    watched: Arc<Mutex<Watched>>,
    up_tx: Sender<(String, Up)>,
    up_rx: Receiver<(String, Up)>,
    links: Arc<Mutex<BTreeMap<String, Sender<Down>>>>,
    signer: Signer,
    pub shared: Arc<Mutex<Shared>>,
    /// Worlds with DNS names of their own, for the proxy (`names.rs`).
    names: crate::names::Names,
    next_command: u64,
    /// When each player was first seen in each world, to keep one world a player.
    seen: BTreeMap<(String, String), Instant>,
    /// The server's boards, from every world's scores (a pool's copies add
    /// up), kept in boards.json and sent to the market when listed.
    boards: crate::hosting::Boards,
    boards_sent: Instant,
    boards_busy: Arc<std::sync::atomic::AtomicBool>,
    /// Players' progress on its way to the market, on our own servers.
    desk: Option<crate::saves::Desk>,
    /// The day worlds' old chat was last let go of, since 1970.
    chat_day: i64,
}

/// How often changed boards go to the market.
const BOARDS_EVERY: Duration = Duration::from_secs(60);

/// Whether a world has an address of its own.
fn only_address(m: &crate::portals::Multi, id: &str) -> bool {
    m.worlds.iter().any(|w| w.id == id && w.table.contains_key("address"))
}

/// The arguments a worker is started with.
pub fn worker_args(id: &str, config: &Path, data: &Path, folder: &str) -> Vec<String> {
    vec![
        format!("--worker={id}"),
        format!("--config={}", config.display()),
        format!("--data={}", data.join(folder).display()),
        format!("--control={}", data.join(SOCKET).display()),
        format!("--fleet-key={}", data.join("fleet.key").display()),
        format!("--groups={}", groups_dir(data).display()),
    ]
}

impl Supervisor {
    pub fn new(base: ServerConfig, config: PathBuf, data: PathBuf, exe: PathBuf) -> std::io::Result<Supervisor> {
        let signer = Signer::load_or_make(&data)?;
        let (up_tx, up_rx) = channel();
        let mut s = Supervisor {
            base,
            config,
            data,
            exe,
            workers: BTreeMap::new(),
            portals: vec![],
            remote: Arc::new(Mutex::new(BTreeMap::new())),
            watched: Arc::new(Mutex::new(Watched::default())),
            up_tx,
            up_rx,
            links: Arc::new(Mutex::new(BTreeMap::new())),
            signer,
            shared: Arc::new(Mutex::new(Shared::default())),
            names: Default::default(),
            next_command: 1,
            seen: BTreeMap::new(),
            boards: crate::hosting::Boards::default(),
            boards_sent: Instant::now(),
            boards_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            desk: None,
            chat_day: i64::MIN,
        };
        if s.base.ours() {
            let link = crate::share::MarketLink::new(&s.base.market, &s.base.market_token);
            s.desk = Some(crate::saves::Desk::market(link, s.data.join("saves-waiting.json")));
        }
        s.boards = crate::hosting::Boards::load(&s.data.join("boards.json"));
        s.shared.lock().unwrap().given = crate::fleet::given_worlds(&s.data);
        s.plan();
        Ok(s)
    }

    pub fn public_key(&self) -> String {
        self.signer.public()
    }

    /// The worlds this server runs: server.toml's, then any the fleet gave it.
    fn multi(&self) -> crate::portals::Multi {
        let mut m = self.base.multi.clone();
        m.take_given(&self.shared.lock().unwrap().given);
        m
    }

    /// Lines up a worker for every local world (without starting them).
    fn plan(&mut self) {
        let m = self.multi();
        let front = m.front();
        let lobby = m.lobby_id();
        for w in m.local() {
            if self.workers.contains_key(&w.id) {
                continue;
            }
            let mut cfg = match m.config_for(&self.base, &w.id) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("potluck-server: {e}");
                    continue;
                }
            };
            if Some(w.id.clone()) == lobby && m.lobby.mode == crate::portals::LobbyMode::Creation && !m.lobby.creation.is_empty() {
                cfg.creations.push(m.lobby.creation.clone());
            }
            let always = Some(w.id.clone()) == front || Some(w.id.clone()) == lobby || w.sleep_after == 0;
            self.workers.insert(w.id.clone(), Worker {
                entry: w,
                cfg,
                child: None,
                out: None,
                status: None,
                heard: Instant::now(),
                state: State::Asleep,
                empty_since: None,
                restarts: vec![],
                stopping: None,
                always,
                held: false,
                maintenance: None,
                drain: None,
                again: false,
                gone: false,
                usage: Usage::default(),
            });
        }
        self.portals = m.portal_list(&self.base);
    }

    /// Starts listening for workers and starts the worlds that are always on.
    #[cfg(unix)]
    pub fn open(&mut self) -> std::io::Result<()> {
        let path = self.data.join(SOCKET);
        // one supervisor a folder: a socket that answers belongs to another
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            return Err(std::io::Error::other(format!("another potluck-server is already running in {}", self.data.display())));
        }
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path)?;
        let tx = self.up_tx.clone();
        let links = self.links.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let tx = tx.clone();
                let links = links.clone();
                std::thread::spawn(move || serve_worker(conn, tx, links));
            }
        });
        match std::net::TcpListener::bind(("127.0.0.1", crate::names::PORT)) {
            Ok(l) => crate::names::serve(l, self.names.clone()),
            Err(e) => eprintln!("potluck-server: port {} is busy ({e}); worlds with names of their own need proxy.worlds entries", crate::names::PORT),
        }
        self.name_worlds();
        let ids: Vec<String> = self.workers.iter().filter(|(_, w)| w.always).map(|(id, _)| id.clone()).collect();
        for id in ids {
            self.start(&id);
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub fn open(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::other("many worlds on one server need Linux"))
    }

    fn start(&mut self, id: &str) {
        if let Some(leased) = self.shared.lock().unwrap().leased.clone() {
            if !leased.iter().any(|l| l == id) {
                if let Some(w) = self.workers.get_mut(id) {
                    w.held = true;
                }
                eprintln!("potluck-server: {id} runs on another node of the fleet; not starting it here");
                return;
            }
        }
        let Some(w) = self.workers.get_mut(id) else { return };
        if w.child.is_some() || w.held {
            return;
        }
        let folder = self.data.join(w.entry.folder());
        let _ = std::fs::create_dir_all(&folder);
        let mut cmd = Command::new(&self.exe);
        cmd.args(worker_args(id, &self.config, &self.data, &w.entry.folder()));
        match cmd.spawn() {
            Ok(mut child) => {
                limit(&mut child, w.entry.memory_mb, w.entry.arcade);
                w.usage = Usage::default();
                eprintln!("potluck-server: started {} ({}) on port {}", w.cfg.name, id, w.cfg.port);
                w.child = Some(child);
                w.state = State::Waking;
                w.heard = Instant::now();
                w.empty_since = None;
                w.stopping = None;
            }
            Err(e) => {
                eprintln!("potluck-server: couldn't start {id}: {e}");
                w.state = State::Down;
            }
        }
    }

    fn stop(&mut self, id: &str) {
        let Some(w) = self.workers.get_mut(id) else { return };
        if w.child.is_none() || w.stopping.is_some() {
            return;
        }
        w.stopping = Some(Instant::now());
        match &w.out {
            Some(o) => {
                let _ = o.send(Down::Stop);
            }
            None => {
                if let Some(c) = &w.child {
                    term(c.id());
                }
            }
        }
    }

    /// Stops every world (saving each) and waits for them.
    pub fn stop_all(&mut self) {
        let ids: Vec<String> = self.workers.keys().cloned().collect();
        for id in &ids {
            self.stop(id);
        }
        let until = Instant::now() + STOP_GRACE;
        while Instant::now() < until && self.workers.values().any(|w| w.child.is_some()) {
            for w in self.workers.values_mut() {
                if let Some(c) = &mut w.child {
                    if c.try_wait().ok().flatten().is_some() {
                        w.child = None;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        for w in self.workers.values_mut() {
            if let Some(mut c) = w.child.take() {
                eprintln!("potluck-server: {} didn't stop in time", w.entry.id);
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        // the last of what they said: scores, and players' progress
        while let Ok((id, up)) = self.up_rx.recv_timeout(Duration::from_millis(200)) {
            self.hear(&id, up);
        }
        if let Some(d) = &self.desk {
            d.drain(Duration::from_secs(10));
        }
        self.boards.save(&self.data.join("boards.json"));
        let _ = std::fs::remove_file(self.data.join(SOCKET));
    }

    /// One turn: what workers said, who stopped, who sleeps, the portals.
    pub fn step(&mut self) {
        while let Ok((id, up)) = self.up_rx.try_recv() {
            self.hear(&id, up);
        }
        self.tell_saves();
        let links = self.links.lock().unwrap().clone();
        let now = Instant::now();
        let mut restart = vec![];
        let mut to_stop = vec![];
        for (id, w) in self.workers.iter_mut() {
            if w.out.is_none() {
                if let Some(o) = links.get(id) {
                    w.out = Some(o.clone());
                    if let Some(m) = &w.maintenance {
                        let _ = o.send(Down::Maintenance { until: m.0, note: m.1.clone() });
                    }
                }
            }
            if let Some(c) = &mut w.child {
                if let Ok(Some(code)) = c.try_wait() {
                    w.child = None;
                    w.out = None;
                    self.links.lock().unwrap().remove(id);
                    w.status = None;
                    let meant = w.stopping.take().is_some();
                    if meant || (code.success() && !w.always) {
                        w.state = State::Asleep;
                        self.shared.lock().unwrap().saved.push(id.clone());
                        if std::mem::take(&mut w.again) {
                            restart.push(id.clone());
                        }
                    } else {
                        eprintln!("potluck-server: {id} stopped unexpectedly ({code})");
                        w.restarts.retain(|t| now.duration_since(*t) < RESTART_WINDOW);
                        if w.restarts.len() < RESTARTS {
                            w.restarts.push(now);
                            w.state = State::Waking;
                            restart.push(id.clone());
                        } else {
                            eprintln!("potluck-server: {id} keeps falling over; leaving it down until the server restarts");
                            w.state = State::Down;
                        }
                    }
                    continue;
                }
                if w.state != State::Waking && now.duration_since(w.heard) > QUIET {
                    w.state = State::Down;
                }
                // a player's game past its budgets stops for good: the market
                // takes it out of the Arcade and tells its maker why
                if w.entry.arcade && w.stopping.is_none() {
                    if let Some(why) = w.usage.look(c.id(), w.entry.memory_mb, now) {
                        eprintln!("potluck-server: {id} is stopped: {why}");
                        w.held = true;
                        let mut sh = self.shared.lock().unwrap();
                        sh.over.insert(id.clone(), why);
                        sh.beat_now = true;
                        to_stop.push(id.clone());
                    }
                }
                if let Some(t) = w.stopping {
                    if now.duration_since(t) > STOP_GRACE {
                        eprintln!("potluck-server: {id} didn't stop in time");
                        let _ = c.kill();
                    }
                }
                // closed by the schedule: finish the round, then save and stop
                if let Some((asked, told)) = w.drain {
                    if w.stopping.is_none() {
                        let (round, humans) = w.status.as_ref().map(|s| (s.round.clone(), s.humans)).unwrap_or_default();
                        match drain_step(&round, humans, now.duration_since(asked), told.map(|t| now.duration_since(t))) {
                            Drain::Wait => {}
                            Drain::Tell => {
                                if let Some(o) = &w.out {
                                    let _ = o.send(Down::Broadcast("This game is leaving the rotation. You'll be sent back to the Lobby when the round ends.".into()));
                                }
                                w.drain = Some((asked, Some(now)));
                            }
                            Drain::Stop => {
                                eprintln!("potluck-server: {id} is off the schedule; it stops");
                                to_stop.push(id.clone());
                            }
                        }
                    }
                }
                // nobody here for long enough: it saves and sleeps
                let players = w.status.as_ref().map(|s| s.players).unwrap_or(0);
                if players == 0 && !w.always && w.entry.sleep_after > 0 && w.status.is_some() {
                    let since = *w.empty_since.get_or_insert(now);
                    if now.duration_since(since) > Duration::from_secs(w.entry.sleep_after as u64) && w.stopping.is_none() {
                        eprintln!("potluck-server: {id} has been empty for a while; it sleeps");
                        to_stop.push(id.clone());
                    }
                } else {
                    w.empty_since = None;
                }
            }
        }
        for id in to_stop {
            self.stop(&id);
        }
        for id in restart {
            self.start(&id);
        }
        self.let_go();
        self.one_world_each(now);
        self.send_boards(now);
        self.fleet_actions();
        self.publish();
        self.forget_chat(crate::hosting::now());
    }

    /// Once a day: worlds let go of their own old chat as they run, and this
    /// does it for those asleep, stopped or moved to another node.
    fn forget_chat(&mut self, now: i64) {
        if self.chat_day == now.div_euclid(86400) {
            return;
        }
        self.chat_day = now.div_euclid(86400);
        let mut folders: Vec<PathBuf> = self.workers.values().map(|w| self.data.join(w.entry.folder())).collect();
        folders.extend(std::fs::read_dir(self.data.join("worlds")).into_iter().flatten().flatten().map(|f| f.path()));
        std::thread::spawn(move || folders.iter().for_each(|f| crate::chatlog::forget_old(f, now)));
    }

    /// Arcade copies that were asked to go, once they've stopped.
    fn let_go(&mut self) {
        let gone: Vec<String> = self.workers.iter().filter(|(_, w)| w.gone && w.child.is_none()).map(|(id, _)| id.clone()).collect();
        if gone.is_empty() {
            return;
        }
        for id in &gone {
            if let Some(w) = self.workers.remove(id) {
                // what it kept was only ever its own round's
                let folder = self.data.join(w.entry.folder());
                if w.entry.arcade && folder.starts_with(self.data.join("worlds")) {
                    let _ = std::fs::remove_dir_all(folder);
                }
            }
        }
        {
            let mut sh = self.shared.lock().unwrap();
            sh.given.retain(|w| !gone.contains(&w.id));
            sh.over.retain(|id, _| !gone.contains(id));
            crate::fleet::keep_given(&self.data, &sh.given);
        }
        self.name_worlds();
        self.portals = self.multi().portal_list(&self.base);
    }

    /// Tries a player's game out in a process of its own, off this thread,
    /// one at a time: it can't touch a world here, and is stopped after a
    /// few minutes whatever it does.
    fn trial(&self, a: &crate::fleet::Action) {
        static ONE: Mutex<()> = Mutex::new(());
        let (shared, exe, config, data) = (self.shared.clone(), self.exe.clone(), self.config.clone(), self.data.join(format!("trial-{}", a.id)));
        let (id, what, bots) = (a.id, a.text.clone(), a.until);
        std::thread::spawn(move || {
            let _one = ONE.lock();
            let _ = std::fs::create_dir_all(&data);
            let said = try_out(&exe, &config, &data, &what, bots);
            let _ = std::fs::remove_dir_all(&data);
            let mut sh = shared.lock().unwrap();
            sh.done.push(match said {
                Ok(json) => (id, true, json),
                Err(e) => (id, false, e),
            });
            sh.beat_now = true;
        });
    }

    /// Every minute, boards that changed: saved, and sent to the market
    /// when the server is listed (off this thread). Worlds of many don't
    /// send their own, so a pool's copies make one board.
    fn send_boards(&mut self, now: Instant) {
        use std::sync::atomic::Ordering;
        if now.duration_since(self.boards_sent) < BOARDS_EVERY || self.boards_busy.load(Ordering::SeqCst) {
            return;
        }
        self.boards_sent = now;
        let mut posts: Vec<serde_json::Value> = vec![];
        for (key, bs) in self.boards.boards.iter_mut() {
            let which = if let Some(id) = key.strip_prefix("base:") {
                serde_json::json!({ "base": id })
            } else if let Some(code) = key.strip_prefix("code:") {
                serde_json::json!({ "creation": code })
            } else {
                continue;
            };
            for (name, b) in bs.iter_mut().filter(|(_, b)| b.dirty) {
                b.dirty = false;
                let mut post = which.clone();
                post["board"] = serde_json::json!(name);
                post["lower"] = serde_json::json!(b.lower);
                post["scores"] = serde_json::json!(b.scores.iter().take(20).collect::<Vec<_>>());
                posts.push(post);
            }
        }
        if posts.is_empty() {
            return;
        }
        self.boards.save(&self.data.join("boards.json"));
        if !self.base.list || self.base.market_token.is_empty() {
            return;
        }
        let link = crate::share::MarketLink::new(&self.base.market, &self.base.market_token);
        let busy = self.boards_busy.clone();
        busy.store(true, Ordering::SeqCst);
        std::thread::spawn(move || {
            if let Err(e) = link.boards(&serde_json::json!({ "boards": posts })) {
                eprintln!("potluck-server: boards didn't reach the market ({e})");
            }
            busy.store(false, Ordering::SeqCst);
        });
    }

    /// What the market said about players' progress, to the worlds they're in.
    fn tell_saves(&mut self) {
        let Some(d) = &self.desk else { return };
        let mut each: BTreeMap<String, Vec<crate::saves::Answer>> = BTreeMap::new();
        for a in d.answers() {
            each.entry(a.place.clone()).or_default().push(a);
        }
        let links = self.links.lock().unwrap();
        for (id, list) in each {
            if let Some(o) = links.get(&id) {
                let _ = o.send(Down::Saves(list));
            }
        }
    }

    fn hear(&mut self, id: &str, up: Up) {
        match up {
            Up::Hello { .. } => {
                if let Some(w) = self.workers.get_mut(id) {
                    w.heard = Instant::now();
                }
            }
            Up::Status(st) => {
                if let Some(w) = self.workers.get_mut(id) {
                    w.heard = Instant::now();
                    w.state = if st.players >= st.max.max(1) { State::Full } else { State::Open };
                    w.status = Some(st);
                }
            }
            Up::Wake(to) => {
                let to = self.portals.iter().find(|p| p.id == to).and_then(|p| match &p.to {
                    crate::portals::Dest::Local(w) => Some(w.clone()),
                    _ => None,
                }).unwrap_or(to);
                if self.workers.get(&to).is_some_and(|w| w.child.is_none()) {
                    if let Some(w) = self.workers.get_mut(&to) {
                        w.held = false;
                    }
                    self.start(&to);
                }
            }
            // the world with the seats: its round waits, and nobody else sits
            Up::Hold(mut h) => {
                let to = self.portals.iter().find(|p| p.id == h.to).and_then(|p| match &p.to {
                    crate::portals::Dest::Local(w) => Some(w.clone()),
                    _ => None,
                }).unwrap_or(h.to.clone());
                if let Some(w) = self.workers.get(&to) {
                    if let Some(o) = &w.out {
                        h.to = to;
                        let _ = o.send(Down::Hold(h));
                    }
                }
            }
            Up::Reply { id: n, text } => self.shared.lock().unwrap().done.push((n, true, text)),
            Up::Saves(asks) => {
                if let Some(d) = &self.desk {
                    // a world only asks as itself
                    d.send(asks.into_iter().map(|a| crate::saves::Ask { place: id.to_string(), ..a }).collect());
                }
            }
            Up::Saved => self.shared.lock().unwrap().saved.push(id.to_string()),
            Up::Scores(list) => {
                for k in list.iter().take(1024) {
                    self.boards.take(k);
                }
            }
        }
    }

    /// A player is in one world of a server at a time: if they turn up in
    /// a second one for more than a few seconds, the first lets them go.
    fn one_world_each(&mut self, now: Instant) {
        let mut wheres: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, w) in &self.workers {
            if let Some(st) = &w.status {
                for n in &st.names {
                    wheres.entry(n.to_lowercase()).or_default().push(id.clone());
                    self.seen.entry((id.clone(), n.to_lowercase())).or_insert(now);
                }
            }
        }
        self.seen.retain(|(w, n), _| wheres.get(n).is_some_and(|ws| ws.contains(w)));
        for (name, ws) in wheres.iter().filter(|(_, ws)| ws.len() > 1) {
            // the oldest is where they were; they've gone on
            let mut by_age: Vec<(Instant, &String)> = ws.iter().map(|w| (self.seen[&(w.clone(), name.clone())], w)).collect();
            by_age.sort();
            let (_, newest) = by_age.last().cloned().unwrap();
            if now.duration_since(self.seen[&(newest.clone(), name.clone())]) < Duration::from_secs(10) {
                continue;
            }
            for (_, w) in &by_age[..by_age.len() - 1] {
                if let Some(o) = self.workers.get(*w).and_then(|w| w.out.as_ref()) {
                    let _ = o.send(Down::Kick { name: name.clone(), why: "You're playing in another world of this server now.".into() });
                }
            }
        }
    }

    /// What the fleet asked for.
    fn fleet_actions(&mut self) {
        use crate::fleet::ActionKind as K;
        let actions = std::mem::take(&mut self.shared.lock().unwrap().actions);
        for a in actions {
            let ok = |s: &mut Self, text: String| s.shared.lock().unwrap().done.push((a.id, true, text));
            let world = a.world.clone();
            match a.kind {
                K::Broadcast => {
                    for (id, w) in &self.workers {
                        if world.is_empty() || world == *id || w.entry.group == world {
                            if let Some(o) = &w.out {
                                let _ = o.send(Down::Broadcast(a.text.clone()));
                            }
                        }
                    }
                    ok(self, "sent".into());
                }
                K::Command => {
                    let n = self.next_command;
                    self.next_command += 1;
                    match self.workers.get(&world).and_then(|w| w.out.clone()) {
                        Some(o) => {
                            let _ = o.send(Down::Command { id: a.id.max(n), line: a.text.clone() });
                        }
                        None => self.shared.lock().unwrap().done.push((a.id, false, format!("{world} isn't running"))),
                    }
                }
                K::Stop | K::Sleep => {
                    if let Some(w) = self.workers.get_mut(&world) {
                        w.held = a.kind == K::Stop;
                    }
                    self.stop(&world);
                    ok(self, "stopping".into());
                }
                K::Start | K::Wake => {
                    if let Some(w) = self.workers.get_mut(&world) {
                        w.held = false;
                    }
                    self.start(&world);
                    ok(self, "starting".into());
                }
                K::Restart => {
                    if let Some(w) = self.workers.get_mut(&world) {
                        // started again once it has stopped
                        w.again = w.child.is_some();
                        w.held = false;
                    }
                    if self.workers.get(&world).is_some_and(|w| w.child.is_none()) {
                        self.start(&world);
                    }
                    self.stop(&world);
                    ok(self, "restarting".into());
                }
                K::Maintenance => {
                    for (id, w) in self.workers.iter_mut() {
                        if world.is_empty() || world == *id {
                            w.maintenance = if a.until > 0 { Some((a.until, a.text.clone())) } else { None };
                            if let Some(o) = &w.out {
                                let _ = o.send(Down::Maintenance { until: a.until, note: a.text.clone() });
                            }
                        }
                    }
                    ok(self, if a.until > 0 { "closed for maintenance".into() } else { "open again".into() });
                }
                K::Kick => {
                    for w in self.workers.values() {
                        if world.is_empty() || w.entry.id == world {
                            if let Some(o) = &w.out {
                                let _ = o.send(Down::Kick { name: a.text.clone(), why: "Sent away by the server's staff.".into() });
                            }
                        }
                    }
                    ok(self, "sent away".into());
                }
                K::Create => match self.create(&a) {
                    Ok(address) => ok(self, format!("{world} is open at {address}")),
                    Err(e) => self.shared.lock().unwrap().done.push((a.id, false, e)),
                },
                K::Configure => match self.configure(&a) {
                    Ok(text) => ok(self, text),
                    Err(e) => self.shared.lock().unwrap().done.push((a.id, false, e)),
                },
                K::Give => {
                    // a world moving here: its settings are kept, its save comes down
                    match crate::fleet::accept_world(&self.data, &a).and_then(|e| self.settle(e)) {
                        Ok(entry) => {
                            {
                                let mut sh = self.shared.lock().unwrap();
                                sh.given.retain(|w| w.id != entry.id);
                                sh.given.push(entry.clone());
                                if let Some(l) = &mut sh.leased {
                                    if !l.contains(&entry.id) {
                                        l.push(entry.id.clone());
                                    }
                                }
                                crate::fleet::keep_given(&self.data, &sh.given);
                            }
                            self.workers.remove(&entry.id);
                            self.plan();
                            self.start(&entry.id);
                            ok(self, format!("{} runs here now", entry.id));
                        }
                        Err(e) => self.shared.lock().unwrap().done.push((a.id, false, e)),
                    }
                }
                K::Drain | K::Open => {
                    // a world's id, or a pool's group
                    let ids: Vec<String> = self.workers.iter().filter(|(id, w)| **id == world || w.entry.group == world).map(|(id, _)| id.clone()).collect();
                    for id in &ids {
                        if let Some(w) = self.workers.get_mut(id) {
                            if a.kind == K::Drain {
                                w.held = true;
                                if w.drain.is_none() {
                                    w.drain = Some((Instant::now(), None));
                                }
                            } else {
                                w.held = false;
                                w.drain = None;
                            }
                        }
                        if a.kind == K::Open && self.workers.get(id).is_some_and(|w| w.always && w.child.is_none()) {
                            self.start(id);
                        }
                    }
                    if ids.is_empty() {
                        self.shared.lock().unwrap().done.push((a.id, false, format!("{world} isn't here")));
                    } else {
                        ok(self, if a.kind == K::Drain { "closing after the round".into() } else { "open".into() });
                    }
                }
                K::Remove => {
                    let now_ = a.text == "now";
                    match self.workers.get_mut(&world) {
                        Some(w) if w.entry.arcade => {
                            w.held = true;
                            w.gone = true;
                            if w.drain.is_none() {
                                w.drain = Some((Instant::now(), None));
                            }
                            if now_ {
                                self.stop(&world);
                            }
                            ok(self, "going".into());
                        }
                        Some(_) => self.shared.lock().unwrap().done.push((a.id, false, format!("{world} isn't in the Arcade"))),
                        None => ok(self, "gone already".into()),
                    }
                }
                K::Trial => self.trial(&a),
                K::Release => {
                    // a world moving away: save, stop, and let the fleet back it up
                    if let Some(w) = self.workers.get_mut(&world) {
                        w.held = true;
                    }
                    self.stop(&world);
                    {
                        let mut sh = self.shared.lock().unwrap();
                        sh.given.retain(|w| w.id != world);
                        crate::fleet::keep_given(&self.data, &sh.given);
                    }
                    ok(self, "stopping to move".into());
                }
            }
        }
    }

    /// Gives a world coming to this server a port of its own that's free
    /// here, and keeps one players travel to from another server always on,
    /// as nothing over there can wake it.
    fn settle(&self, entry: WorldEntry) -> Result<WorldEntry, String> {
        let mut m = self.multi();
        m.worlds.retain(|w| w.id != entry.id);
        let taken: Vec<u16> = m.ports(&self.base).into_iter().map(|(_, p)| p).chain([self.base.port]).collect();
        let mut t = entry.raw.clone();
        let port = t.get("port").and_then(|p| p.as_integer()).map(|p| p as u16);
        if !port.is_some_and(|p| crate::portals::MADE_PORTS.contains(&p) && !taken.contains(&p)) {
            let free = crate::portals::MADE_PORTS.clone().find(|p| !taken.contains(p)).ok_or("this server has no port left for another world")?;
            t.insert("port".into(), (free as i64).into());
        }
        if entry.arcade {
            // the market wakes these for whoever comes first
        } else if m.lobby.mode == crate::portals::LobbyMode::Remote {
            t.insert("sleep_after".into(), 0i64.into());
        } else if t.contains_key("address") {
            // players can go straight to its name, which wouldn't wake it
            t.entry("sleep_after").or_insert(0i64.into());
        }
        WorldEntry::from_table(t)
    }

    /// Whether the server's settings still hold with this world in them.
    fn check_with(&self, entry: &WorldEntry) -> Result<ServerConfig, String> {
        let mut m = self.multi();
        m.worlds.retain(|w| w.id != entry.id);
        m.worlds.push(entry.clone());
        m.check(&self.base)?;
        // a name the world has already is left be: a server's first world
        // may well go by the server's own
        let had = self.multi().worlds.iter().find(|w| w.id == entry.id).and_then(|w| w.table.get("address").cloned());
        if let Some(a) = entry.table.get("address").filter(|a| had.as_ref() != Some(*a)).and_then(|a| a.as_str()) {
            let name = crate::names::host_of(a);
            let another = m.local().iter().any(|w| w.id != entry.id && w.table.get("address").and_then(|a| a.as_str()).is_some_and(|a| crate::names::host_of(a) == name));
            if another || name == crate::names::host_of(&self.base.address) {
                return Err(format!("{name} is the server's or another world's name already"));
            }
        }
        m.config_for(&self.base, &entry.id)
    }

    fn keep(&self, entry: &WorldEntry) {
        let mut sh = self.shared.lock().unwrap();
        sh.given.retain(|w| w.id != entry.id);
        sh.given.push(entry.clone());
        if let Some(l) = &mut sh.leased {
            if !l.contains(&entry.id) {
                l.push(entry.id.clone());
            }
        }
        crate::fleet::keep_given(&self.data, &sh.given);
    }

    /// A new world, made from the console. Returns its address. A game with
    /// `copies` is made as a pool: each copy is a world of its own, and the
    /// address is the first one's.
    fn create(&mut self, a: &crate::fleet::Action) -> Result<String, String> {
        let entry = crate::fleet::accept_world(&self.data, a)?;
        let (copies, _) = crate::portals::Multi::expand_pool(entry.clone())?;
        for c in &copies {
            if self.multi().local().iter().chain(self.multi().worlds.iter()).any(|w| w.id == c.id) {
                return Err(format!("this server has a world called {} already", c.id));
            }
        }
        let mut first = String::new();
        let mut made = vec![];
        for c in copies {
            let c = self.settle(c)?;
            let own = c.table.contains_key("address");
            if !own && (!self.base.multi.world_paths || self.base.address.is_empty()) {
                return Err("this server can't reach a world without a name of its own: set address and world_paths = true in its server.toml".into());
            }
            self.check_with(&c)?;
            self.keep(&c);
            made.push(c.id.clone());
            if first.is_empty() {
                first = c.id.clone();
            }
        }
        self.plan();
        self.name_worlds();
        self.portals = self.multi().portal_list(&self.base);
        // an Arcade game's copies sleep until somebody plays
        for id in made.iter().filter(|_| !entry.arcade) {
            self.start(id);
        }
        Ok(self.multi().address_of(&self.base, &first))
    }

    /// New settings for a world here, from the console: kept, and the world
    /// restarted with them if it's running.
    fn configure(&mut self, a: &crate::fleet::Action) -> Result<String, String> {
        let new = crate::fleet::accept_world(&self.data, a)?;
        let m = self.multi();
        let Some(old) = m.local().into_iter().find(|w| w.id == new.id) else { return Err(format!("{} isn't a world here", new.id)) };
        if m.made_lobby() && new.id == crate::portals::LOBBY {
            return Err("the Lobby the server makes has no settings of its own to change".into());
        }
        // what the console may set comes from it, the rest stays
        let mut only = crate::portals::Multi { worlds: vec![old], ..Default::default() };
        only.take_given(std::slice::from_ref(&new));
        let mut entry = only.worlds.remove(0);
        if m.lobby.mode == crate::portals::LobbyMode::Remote {
            let mut t = entry.raw.clone();
            t.insert("sleep_after".into(), 0i64.into());
            entry = WorldEntry::from_table(t)?;
        }
        // taking a world's name away leaves it the server's own, by path
        let had = only_address(&m, &entry.id);
        if had && !entry.table.contains_key("address") && m.front() != Some(entry.id.clone()) && !self.base.multi.world_paths {
            return Err("without a name of its own it would need world_paths = true in this server's server.toml".into());
        }
        let cfg = self.check_with(&entry)?;
        self.keep(&entry);
        self.name_worlds();
        self.portals = self.multi().portal_list(&self.base);
        let front = m.front() == Some(entry.id.clone()) || m.lobby_id() == Some(entry.id.clone());
        let Some(w) = self.workers.get_mut(&entry.id) else { return Ok("saved".into()) };
        w.always = front || entry.sleep_after == 0;
        w.cfg = cfg;
        w.entry = entry;
        let running = w.child.is_some();
        if running {
            // started again with the new settings once it has stopped
            w.again = true;
        }
        let id = w.entry.id.clone();
        if running {
            self.stop(&id);
            Ok("saved; restarting with the new settings".into())
        } else if w.always && !w.held {
            self.start(&id);
            Ok("saved; starting".into())
        } else {
            Ok("saved; it starts with them next time".into())
        }
    }

    /// Which name is which world, for worlds given one of their own.
    fn name_worlds(&self) {
        let m = self.multi();
        let ports = m.ports(&self.base);
        let own = crate::names::host_of(&self.base.address);
        let list: std::collections::BTreeMap<String, u16> = m
            .local()
            .iter()
            .filter_map(|w| {
                let host = crate::names::host_of(w.table.get("address")?.as_str()?);
                let port = ports.iter().find(|(i, _)| *i == w.id)?.1;
                (!host.is_empty() && host != own).then_some((host, port))
            })
            .collect();
        *self.names.lock().unwrap() = list;
    }

    /// Every world hears how the others are doing.
    fn publish(&mut self) {
        let remote = self.remote.lock().unwrap().clone();
        let fleet = self.shared.lock().unwrap().fleet_portals.clone();
        let mut list = self.multi().portal_list(&self.base);
        for p in list.iter_mut() {
            match &p.to {
                crate::portals::Dest::Local(id) => {
                    if let Some(w) = self.workers.get(id) {
                        p.state = if w.maintenance.is_some() || w.drain.is_some() { State::Maintenance } else { w.state };
                        p.players = w.status.as_ref().map(|s| s.players).unwrap_or(0);
                        p.round = w.status.as_ref().map(|s| s.round.clone()).unwrap_or_default();
                        if let Some(st) = &w.status {
                            p.max = st.max;
                            p.seats = st.seats;
                        }
                    }
                }
                crate::portals::Dest::Remote(a) => {
                    if let Some((st, players, max, protocol)) = remote.get(&p.id) {
                        p.state = *st;
                        // a world named past the # isn't the one whose page answered:
                        // only whether that server is up, and its protocol, carry over
                        if crate::portals::remote_parts(a).1.is_empty() {
                            p.players = *players;
                            p.max = *max;
                        } else if *st == State::Full {
                            p.state = State::Open;
                        }
                        p.protocol = *protocol;
                        if *protocol != 0 && *protocol != crate::net::PROTOCOL {
                            p.state = State::Mismatch;
                        }
                    }
                }
                crate::portals::Dest::Group(_) => {}
            }
        }
        // worlds on other nodes of the fleet: the registry knows which there
        // are (every heartbeat); their own status pages say who's in them now
        let mut elsewhere: Vec<(String, String)> = list
            .iter()
            .filter_map(|p| match &p.to {
                crate::portals::Dest::Remote(a) => Some((p.id.clone(), a.clone())),
                _ => None,
            })
            .collect();
        let mut pools: Vec<String> = vec![];
        for mut f in fleet {
            if !list.iter().any(|p| p.id == f.id) {
                if let crate::portals::Dest::Remote(a) = &f.to {
                    elsewhere.push((f.id.clone(), a.clone()));
                    if let Some(&seen) = remote.get(&f.id) {
                        fresher(&mut f, seen);
                    }
                }
                // a copy in another node's pool: one way in for the pool, not one each
                if !f.group.is_empty() && !pools.contains(&f.group) {
                    pools.push(f.group.clone());
                }
                if !f.group.is_empty() {
                    f.hidden = true;
                    f.game = true;
                }
                list.push(f);
            }
        }
        for g in pools {
            if list.iter().any(|p| p.id == g) {
                continue;
            }
            let members: Vec<Portal> = list.iter().filter(|q| q.group == g && matches!(q.to, crate::portals::Dest::Remote(_))).cloned().collect();
            if let Some(p) = pool_door(&g, &members) {
                list.push(p);
            }
        }
        {
            let busy = self.workers.values().any(|w| w.status.as_ref().is_some_and(|s| s.players > 0));
            *self.watched.lock().unwrap() = Watched { worlds: elsewhere, busy };
        }
        // what the schedule closed has no gate; a pool with every copy closed has none either
        let closed: Vec<String> = self.workers.iter().filter(|(_, w)| w.drain.is_some()).map(|(id, _)| id.clone()).collect();
        let closed_groups: Vec<String> = self.workers.values().filter(|w| w.drain.is_some()).map(|w| w.entry.group.clone()).filter(|g| !g.is_empty()).collect();
        list.retain(|p| !matches!(&p.to, crate::portals::Dest::Local(id) if closed.contains(id)));
        // a group is open when any of its worlds is
        let snapshot = list.clone();
        for p in list.iter_mut() {
            if let crate::portals::Dest::Group(g) = &p.to {
                let members: Vec<&Portal> = snapshot.iter().filter(|q| &q.group == g && !matches!(q.to, crate::portals::Dest::Group(_))).collect();
                p.players = members.iter().map(|q| q.players).sum();
                p.max = members.iter().map(|q| q.max).sum();
                p.state = if members.iter().any(|q| q.state == State::Open) {
                    State::Open
                } else if members.iter().any(|q| q.state == State::Asleep) {
                    State::Asleep
                } else if members.is_empty() {
                    State::Down
                } else {
                    State::Full
                };
                p.all_ages = !members.is_empty() && members.iter().all(|q| q.all_ages);
            }
        }
        list.retain(|p| !(matches!(&p.to, crate::portals::Dest::Group(g) if closed_groups.contains(g)) && p.state == State::Down));
        {
            let mut sh = self.shared.lock().unwrap();
            // the market seats Arcade players by these, so it hears at once
            let said = |s: &Shared, id: &str| s.worlds.get(id).map(|(state, st, _)| (*state, st.as_ref().map(|s| (s.players, s.round.clone()))));
            let changed = self.workers.iter().any(|(id, w)| w.entry.arcade && said(&sh, id) != Some((w.state, w.status.as_ref().map(|s| (s.players, s.round.clone())))));
            sh.beat_now |= changed;
            sh.worlds = self.workers.iter().map(|(id, w)| (id.clone(), (if w.maintenance.is_some() || w.drain.is_some() { State::Maintenance } else { w.state }, w.status.clone(), w.cfg.clone()))).collect();
            sh.draining = self.workers.iter().filter(|(_, w)| w.drain.is_some()).map(|(id, _)| id.clone()).collect();
            sh.tables = self.workers.iter().map(|(id, w)| (id.clone(), toml::to_string(&w.entry.raw).unwrap_or_default())).collect();
            sh.folders = self.workers.iter().map(|(id, w)| (id.clone(), self.data.join(w.entry.folder()))).collect();
        }
        if list != self.portals {
            self.portals = list;
            for w in self.workers.values() {
                if let Some(o) = &w.out {
                    let _ = o.send(Down::Portals(self.portals.clone()));
                }
            }
        }
    }

    /// Reads the status pages of worlds elsewhere, off this thread: every
    /// couple of seconds while anyone's here to see, every half minute
    /// when nobody is.
    pub fn watch_remote(&self, stop: Arc<AtomicBool>) {
        let (watched, remote) = (self.watched.clone(), self.remote.clone());
        std::thread::spawn(move || {
            let mut last: Option<Instant> = None;
            while !stop.load(Ordering::SeqCst) {
                let Watched { worlds, busy } = watched.lock().unwrap().clone();
                if !worlds.is_empty() && last.is_none_or(|t| t.elapsed() >= if busy { WATCH } else { WATCH_IDLE }) {
                    last = Some(Instant::now());
                    // all at once, so a world that doesn't answer holds up no other
                    let seen: BTreeMap<String, (State, usize, usize, u32)> = std::thread::scope(|sc| {
                        let asked: Vec<_> = worlds.iter().map(|(id, a)| (id, sc.spawn(move || probe(a)))).collect();
                        asked.into_iter().filter_map(|(id, h)| Some((id.clone(), h.join().ok()?))).collect()
                    });
                    *remote.lock().unwrap() = seen;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
    }

    /// The portals as they stand (for tests and the status page).
    pub fn portals(&self) -> &[Portal] {
        &self.portals
    }

    pub fn state_of(&self, id: &str) -> Option<State> {
        self.workers.get(id).map(|w| w.state)
    }

    /// Runs until `stop` is set, then stops every world.
    pub fn run(&mut self, stop: Arc<AtomicBool>) {
        self.watch_remote(stop.clone());
        while !stop.load(Ordering::SeqCst) {
            self.step();
            std::thread::sleep(Duration::from_millis(250));
        }
        eprintln!("potluck-server: stopping every world");
        self.stop_all();
    }
}

/// How long an Arcade copy may use more than a processor before it's stopped:
/// making its map takes a while at first.
const BUSY_MOST: Duration = Duration::from_secs(60);
/// How often that's looked at.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// What an Arcade copy's process uses.
#[derive(Default)]
struct Usage {
    last: Option<(Instant, f32)>,
    busy: Duration,
}

impl Usage {
    /// Looks at the process now and then; says why it has to stop, if it does.
    fn look(&mut self, pid: u32, memory_mb: u64, now: Instant) -> Option<String> {
        if self.last.is_some_and(|(t, _)| now.duration_since(t) < LOOK_EVERY) {
            return None;
        }
        let (cpu, mb) = process(pid)?;
        self.took(cpu, mb, memory_mb, now)
    }

    fn took(&mut self, cpu: f32, mb: u64, memory_mb: u64, now: Instant) -> Option<String> {
        if let Some((t, before)) = self.last.replace((now, cpu)) {
            let passed = now.duration_since(t);
            if cpu - before > passed.as_secs_f32() {
                self.busy += passed;
            } else {
                self.busy = Duration::ZERO;
            }
        }
        if memory_mb > 0 && mb > memory_mb {
            return Some(format!("It used {mb} MB of memory, and a game here may use {memory_mb}."));
        }
        (self.busy >= BUSY_MOST).then(|| "It kept a whole processor busy for a minute.".to_string())
    }
}

/// Seconds of processor time a process has used, and its memory in MB.
fn process(pid: u32) -> Option<(f32, u64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // after the name, which may have spaces in it
    let v: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let ticks: u64 = v.get(11)?.parse::<u64>().ok()? + v.get(12)?.parse::<u64>().ok()?;
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let kb: u64 = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.split_whitespace().next()?.parse().ok()?;
    // Linux counts these in hundredths of a second everywhere Potluck runs
    Some((ticks as f32 / 100.0, kb / 1024))
}

/// How long a trial may take: a game's tests, and a minute's play with bots.
const TRIAL_MOST: Duration = Duration::from_secs(300);

/// Runs `potluck-server --trial` and gives back the JSON it prints.
fn try_out(exe: &Path, config: &Path, data: &Path, what: &str, bots: i64) -> Result<String, String> {
    let mut child = Command::new(exe)
        .args([format!("--trial={what}"), format!("--bots={bots}"), format!("--config={}", config.display()), format!("--data={}", data.display())])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("The trial couldn't start: {e}"))?;
    limit(&mut child, 1024, true);
    let out = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut last = String::new();
        for l in out.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
            if l.starts_with('{') {
                last = l;
            }
        }
        last
    });
    let began = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(_)) => break true,
            Ok(None) if began.elapsed() < TRIAL_MOST => std::thread::sleep(Duration::from_millis(250)),
            _ => break false,
        }
    };
    if !ended {
        let _ = child.kill();
        let _ = child.wait();
        return Err("The trial took longer than five minutes.".into());
    }
    match reader.join() {
        Ok(l) if !l.is_empty() => Ok(l),
        _ => Err("It fell over in its trial.".into()),
    }
}

/// How often worlds elsewhere are asked how they are, with players here
/// and without.
const WATCH: Duration = Duration::from_secs(2);
const WATCH_IDLE: Duration = Duration::from_secs(30);

#[derive(Clone, Default)]
struct Watched {
    /// (portal id, address).
    worlds: Vec<(String, String)>,
    busy: bool,
}

/// The way into a pool of copies on another node: through a copy that's
/// up (a warm one always is), asking for the pool by name, so that node
/// sends the player on to whichever copy takes them
/// (`remote:<copy>#<group>`). Its state and players are the copies'.
fn pool_door(group: &str, members: &[Portal]) -> Option<Portal> {
    let door = members.iter().find(|q| q.state == State::Open).or_else(|| members.first())?;
    let crate::portals::Dest::Remote(a) = &door.to else { return None };
    let address = crate::portals::remote_parts(a).0.to_string();
    let first = &members[0];
    Some(Portal {
        id: group.to_string(),
        name: first.name.clone(),
        about: first.about.clone(),
        to: crate::portals::Dest::Remote(format!("{address}#{group}")),
        address,
        state: if members.iter().any(|q| q.state == State::Open) {
            State::Open
        } else if members.iter().any(|q| q.state == State::Asleep) {
            State::Asleep
        } else if members.iter().all(|q| q.state == State::Full) {
            State::Full
        } else {
            State::Down
        },
        players: members.iter().map(|q| q.players).sum(),
        max: members.iter().map(|q| q.max).sum(),
        mode: first.mode.clone(),
        danger: first.danger.clone(),
        all_ages: members.iter().all(|q| q.all_ages),
        order: first.order,
        colour: first.colour.clone(),
        protocol: first.protocol,
        game: true,
        ..Default::default()
    })
}

/// A fleet world as the registry has it, brought up to date by what its
/// status page said. No answer (asleep, or unreachable) leaves the
/// registry's word, and maintenance stays maintenance.
fn fresher(p: &mut Portal, (state, players, max, protocol): (State, usize, usize, u32)) {
    if state == State::Down || p.state == State::Maintenance {
        return;
    }
    (p.players, p.max, p.protocol, p.state) = (players, max, protocol, state);
}

/// A remote world's status page, read: state, players, max and protocol.
pub fn probe(address: &str) -> (State, usize, usize, u32) {
    let Some(url) = status_url(address) else { return (State::Down, 0, 0, 0) };
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).build().into();
    let Ok(mut r) = agent.get(&url).call() else { return (State::Down, 0, 0, 0) };
    let Ok(v) = r.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).ok_or(()) else { return (State::Down, 0, 0, 0) };
    let players = crate::transport::players_in(&v);
    let max = v["max_players"].as_u64().unwrap_or(0) as usize;
    let protocol = v["protocol"].as_u64().unwrap_or(0) as u32;
    let state = if protocol != 0 && protocol != crate::net::PROTOCOL {
        State::Mismatch
    } else if max > 0 && players >= max {
        State::Full
    } else {
        State::Open
    };
    (state, players, max, protocol)
}

/// wss://host → https://host/status.json; a bare host:port → http.
pub fn status_url(address: &str) -> Option<String> {
    let a = crate::portals::remote_parts(address).0.trim_end_matches('/');
    let (scheme, rest) = if let Some(r) = a.strip_prefix("wss://").or_else(|| a.strip_prefix("https://")) {
        ("https", r)
    } else if let Some(r) = a.strip_prefix("ws://").or_else(|| a.strip_prefix("http://")) {
        ("http", r)
    } else {
        ("http", a)
    };
    let (host, path) = rest.split_once('/').map_or((rest, String::new()), |(h, p)| (h, format!("/{p}")));
    if host.is_empty() {
        return None;
    }
    let host = if scheme == "http" && !host.contains(':') { format!("{host}:{}", crate::net::PORT) } else { host.to_string() };
    Some(format!("{scheme}://{host}{path}/status.json"))
}

#[cfg(unix)]
fn serve_worker(conn: std::os::unix::net::UnixStream, tx: Sender<(String, Up)>, links: Arc<Mutex<BTreeMap<String, Sender<Down>>>>) {
    let Ok(writer) = conn.try_clone() else { return };
    let mut lines = BufReader::new(conn).lines();
    // the first line says which world this is
    let Some(Ok(first)) = lines.next() else { return };
    let Ok(Up::Hello { world, pid }) = serde_json::from_str::<Up>(&first) else { return };
    let (dtx, drx) = channel::<Down>();
    links.lock().unwrap().insert(world.clone(), dtx);
    let _ = tx.send((world.clone(), Up::Hello { world: world.clone(), pid }));
    std::thread::spawn(move || {
        let mut w = writer;
        for d in drx {
            let mut line = serde_json::to_string(&d).unwrap_or_default();
            line.push('\n');
            if w.write_all(line.as_bytes()).is_err() {
                return;
            }
        }
    });
    for line in lines.map_while(Result::ok) {
        if let Ok(up) = serde_json::from_str::<Up>(&line) {
            if tx.send((world.clone(), up)).is_err() {
                return;
            }
        }
    }
}

/// Keeps a worker inside its memory: the kernel refuses it more data than
/// twice its budget (`Usage` stops it at the budget itself, by what it really
/// uses), and it runs a little nicer than the supervisor so a busy world
/// can't starve the rest. The limit is on data, not address space: every
/// thread's malloc arena reserves 64 MB of addresses it never touches, so on
/// a machine with many cores a cap on those stopped worlds before they began.
#[cfg(unix)]
fn limit(child: &mut Child, memory_mb: u64, arcade: bool) {
    #[cfg(target_os = "linux")]
    unsafe {
        let pid = child.id() as libc::pid_t;
        if memory_mb > 0 {
            let bytes = memory_mb.saturating_mul(2 * 1024 * 1024) as libc::rlim_t;
            let lim = libc::rlimit { rlim_cur: bytes, rlim_max: bytes };
            libc::prlimit(pid, libc::RLIMIT_DATA, &lim, std::ptr::null_mut());
        }
        // players' games give way to everything else here
        libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, if arcade { 10 } else { 2 });
    }
    let _ = (child, memory_mb, arcade);
}

#[cfg(not(unix))]
fn limit(_child: &mut Child, _memory_mb: u64, _arcade: bool) {}

#[cfg(unix)]
fn term(pid: u32) {
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGTERM);
    }
}

#[cfg(not(unix))]
fn term(_pid: u32) {}

/// A worker's side of the control socket: what the supervisor says lands
/// in the world's `Link`, and what the world queues in it goes up.
#[cfg(unix)]
pub fn connect(path: &Path, link: &Link) -> std::io::Result<()> {
    let conn = std::os::unix::net::UnixStream::connect(path)?;
    let mut w = conn.try_clone()?;
    let here = link.state.lock().unwrap().here.clone();
    let mut hello = serde_json::to_string(&Up::Hello { world: here, pid: std::process::id() }).unwrap_or_default();
    hello.push('\n');
    w.write_all(hello.as_bytes())?;
    let state = link.state.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(conn).lines().map_while(Result::ok) {
            let Ok(d) = serde_json::from_str::<Down>(&line) else { continue };
            hear_down(&state, d);
        }
        // the supervisor went away: this world saves and stops too
        state.lock().unwrap().stop = true;
    });
    let state = link.state.clone();
    std::thread::spawn(move || loop {
        let out = std::mem::take(&mut state.lock().unwrap().outbox);
        for up in out {
            let mut line = serde_json::to_string(&up).unwrap_or_default();
            line.push('\n');
            if w.write_all(line.as_bytes()).is_err() {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    });
    Ok(())
}

#[cfg(not(unix))]
pub fn connect(_path: &Path, _link: &Link) -> std::io::Result<()> {
    Err(std::io::Error::other("many worlds on one server need Linux"))
}

/// What the supervisor said, kept for the world to act on.
pub fn hear_down(state: &Mutex<LinkState>, d: Down) {
    let mut s = state.lock().unwrap();
    match d {
        Down::Portals(list) => {
            s.portals = list;
            s.changed = true;
        }
        Down::Stop => s.stop = true,
        Down::Saves(mut list) => s.saves.append(&mut list),
        Down::Broadcast(text) => s.broadcasts.push(text),
        Down::Command { id, line } => s.commands.push((id, line)),
        Down::Hold(mut h) => {
            let now = crate::hosting::now();
            // whoever got here before this did has their seat
            h.who.extend(s.sat.iter().filter(|(id, _, at)| *id == h.party.id && now - at < crate::seats::HOLD).map(|(_, name, _)| name.clone()));
            s.holds.retain(|o| o.good(now) && o.party.id != h.party.id);
            s.holds.push(h);
        }
        Down::Kick { name, why } => s.kicks.push((name, why)),
        Down::Maintenance { until, note } => {
            s.maintenance = if until > 0 { Some((until, note)) } else { None };
        }
    }
}

#[cfg(test)]
mod console_tests {
    use super::*;
    use crate::fleet::{Action, ActionKind};

    const POT2: &str = "address = \"wss://creative.example.org\"\nport = 47126\nworld_paths = true\n\
        [lobby]\nmode = \"remote\"\naddress = \"wss://lobby.example.org\"\n\
        [[world]]\nid = \"creative\"\nname = \"Creative\"\nport = 47126\nchat = false\nmode = \"creative\"\n";

    /// The word that seats are held can come after the players they're for:
    /// they still count as here, so the round doesn't wait for them.
    #[test]
    fn a_party_here_before_its_hold_is_not_waited_for() {
        let link = crate::portals::Link::default();
        link.state.lock().unwrap().here = "sw-1".into();
        let party = crate::seats::Party::new("p1", 3).unwrap();
        let hold = crate::seats::hold(&mut vec![], &party, "sw-1", Some("Ada"), crate::hosting::now()).unwrap();
        link.seated(Some(&party), "Ada");
        link.seated(Some(&crate::seats::Party::new("p2", 2).unwrap()), "Cy");
        let left = || link.state.lock().unwrap().holds.iter().map(crate::seats::Hold::left).sum::<usize>();
        hear_down(&link.state, Down::Hold(hold.clone()));
        assert_eq!(left(), 2);
        link.seated(Some(&party), "Bo");
        assert_eq!(left(), 1);
        // heard again (from another front): nobody loses their seat
        hear_down(&link.state, Down::Hold(hold));
        assert_eq!(left(), 1);
    }

    fn action(kind: ActionKind, table: &str) -> Action {
        let t: toml::Table = toml::from_str(table).unwrap();
        Action { id: 1, kind, world: t["id"].as_str().unwrap().into(), text: String::new(), until: 0, table: table.into() }
    }

    fn server(text: &str) -> (Supervisor, PathBuf) {
        let data = std::env::temp_dir().join(format!("potluck-console-{}", crate::share::sha256_hex(format!("{:?}{text}", Instant::now()).as_bytes())[..12].to_string()));
        std::fs::create_dir_all(&data).unwrap();
        let base = ServerConfig::parse(text).unwrap();
        // a program that isn't there: worlds are planned, never run
        (Supervisor::new(base, data.join("server.toml"), data.clone(), data.join("no-such-program")).unwrap(), data)
    }

    /// What stops a hungry world is data it uses, never addresses a thread
    /// only reserves (Elf Bowling couldn't start on a 32 core machine).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_worlds_memory_limit_is_on_data() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        limit(&mut child, 768, true);
        let limits = std::fs::read_to_string(format!("/proc/{}/limits", child.id())).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        let soft = |what: &str| limits.lines().find_map(|l| l.strip_prefix(what)).and_then(|l| l.split_whitespace().next()).unwrap().to_string();
        assert_eq!(soft("Max data size"), (1536u64 << 20).to_string());
        assert_eq!(soft("Max address space"), "unlimited");
    }

    #[test]
    fn the_console_makes_a_world_reached_by_path() {
        let (mut s, data) = server(POT2);
        let a = action(ActionKind::Create, "id = \"sky\"\nname = \"Sky\"\nmode = \"survival\"\n");
        assert_eq!(s.create(&a).unwrap(), "wss://creative.example.org/w/47130");
        assert_eq!(s.create(&action(ActionKind::Create, "id = \"two\"\nname = \"Two\"\n")).unwrap(), "wss://creative.example.org/w/47131");
        assert!(s.create(&a).unwrap_err().contains("already"));
        assert!(s.create(&action(ActionKind::Create, "id = \"bad\"\ndanger = \"deadly\"\n")).is_err());
        // kept for the next start, always on as its Lobby is elsewhere
        let kept = crate::fleet::given_worlds(&data);
        assert_eq!(kept.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["sky", "two"]);
        assert_eq!(kept[0].sleep_after, 0);
        let mut again = ServerConfig::parse(POT2).unwrap().multi;
        again.take_given(&kept);
        assert_eq!(again.address_of(&ServerConfig::parse(POT2).unwrap(), "sky"), "wss://creative.example.org/w/47130");
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_world_needs_an_address_where_there_are_no_paths() {
        let (mut s, data) = server("port = 47126\n[[world]]\nid = \"a\"\n");
        assert!(s.create(&action(ActionKind::Create, "id = \"sky\"\n")).unwrap_err().contains("world_paths"));
        assert!(s.create(&action(ActionKind::Create, "id = \"sky\"\naddress = \"wss://sky.example.org\"\n")).is_ok());
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn the_consoles_settings_go_over_server_toml() {
        let (mut s, data) = server(POT2);
        // chat was off in server.toml: left out by the console, it's the server's own again
        s.configure(&action(ActionKind::Configure, "id = \"creative\"\nname = \"Workshop\"\nmode = \"survival\"\nport = 1\n")).unwrap();
        let c = &s.workers["creative"].cfg;
        assert_eq!((c.name.as_str(), c.chat, c.mode, c.port), ("Workshop", true, crate::hosting::Mode::Survival, 47126));
        assert!(s.configure(&action(ActionKind::Configure, "id = \"nowhere\"\n")).is_err());
        assert!(s.configure(&action(ActionKind::Configure, "id = \"creative\"\nmax_players = 0\n")).is_err());
        assert_eq!(s.workers["creative"].cfg.name, "Workshop", "a bad change changes nothing");
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_dns_name_is_optional_and_the_proxy_hears_of_it() {
        let (mut s, data) = server(POT2);
        let a = action(ActionKind::Create, "id = \"sky\"\naddress = \"wss://sky.example.org\"\n");
        assert_eq!(s.create(&a).unwrap(), "wss://sky.example.org");
        assert_eq!(s.names.lock().unwrap().get("sky.example.org"), Some(&47130));
        let taken = action(ActionKind::Create, "id = \"two\"\naddress = \"wss://SKY.example.org\"\n");
        assert!(s.create(&taken).unwrap_err().contains("already"));
        // left empty in the settings, it goes back to the server's name
        s.configure(&action(ActionKind::Configure, "id = \"sky\"\nname = \"Sky\"\n")).unwrap();
        assert!(s.names.lock().unwrap().is_empty());
        assert_eq!(s.multi().address_of(&s.base, "sky"), "wss://creative.example.org/w/47130");
        s.configure(&action(ActionKind::Configure, "id = \"sky\"\naddress = \"wss://isles.example.org\"\n")).unwrap();
        assert_eq!(s.names.lock().unwrap().get("isles.example.org"), Some(&47130));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_world_that_goes_by_the_servers_name_can_still_be_changed() {
        let text = POT2.replace("name = \"Creative\"\n", "name = \"Creative\"\naddress = \"wss://creative.example.org\"\n");
        let (mut s, data) = server(&text);
        s.configure(&action(ActionKind::Configure, "id = \"creative\"\nname = \"Workshop\"\naddress = \"wss://creative.example.org\"\n")).unwrap();
        assert_eq!(s.workers["creative"].cfg.name, "Workshop");
        let _ = std::fs::remove_dir_all(data);
    }

    /// A world's status page that says what's in `players` when asked.
    fn status_server(players: Arc<std::sync::atomic::AtomicUsize>) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("127.0.0.1:{}", l.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let _ = c.read(&mut [0; 1024]);
                let names: Vec<String> = (0..players.load(Ordering::SeqCst)).map(|i| format!("\"P{i}\"")).collect();
                let body = format!("{{\"players\":[{}],\"max_players\":16,\"protocol\":{}}}", names.join(","), crate::net::PROTOCOL);
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        address
    }

    #[test]
    fn a_fleet_worlds_players_are_counted_between_heartbeats() {
        let players = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let address = status_server(players.clone());
        let (mut s, data) = server(POT2);
        // as the registry last had it, which it says again only in 15 seconds
        let there = Portal { id: "far".into(), name: "Far".into(), to: crate::portals::Dest::Remote(address), state: State::Open, max: 16, ..Default::default() };
        s.shared.lock().unwrap().fleet_portals = vec![there];
        // somebody's here to see it
        s.publish();
        s.watched.lock().unwrap().busy = true;
        let stop = Arc::new(AtomicBool::new(false));
        s.watch_remote(stop.clone());
        for want in [1, 3, 0] {
            players.store(want, Ordering::SeqCst);
            let since = Instant::now();
            loop {
                s.publish();
                s.watched.lock().unwrap().busy = true;
                if s.portals().iter().find(|p| p.id == "far").unwrap().players == want {
                    break;
                }
                assert!(since.elapsed() < Duration::from_secs(5), "still not {want}");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        stop.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_closed_game_lets_its_round_finish_and_never_strands_a_round() {
        let s = |n: u64| Duration::from_secs(n);
        // nobody in it: stops at once
        assert_eq!(drain_step("waiting", 0, s(1), None), Drain::Stop);
        // a round under way: players are told, then it waits, however long they stay told
        assert_eq!(drain_step("playing", 4, s(10), None), Drain::Tell);
        assert_eq!(drain_step("playing", 4, s(600), Some(s(590))), Drain::Wait);
        assert_eq!(drain_step("ending", 4, s(700), Some(s(690))), Drain::Wait);
        // people only waiting in the room get a grace period, then it stops
        assert_eq!(drain_step("waiting", 2, s(30), Some(s(20))), Drain::Wait);
        assert_eq!(drain_step("waiting", 2, s(200), Some(s(100))), Drain::Stop);
        // a round that never ends is cut off at the limit
        assert_eq!(drain_step("playing", 4, DRAIN_MAX + s(1), Some(s(5))), Drain::Stop);
    }

    #[test]
    fn another_nodes_pool_is_one_door_into_it() {
        let (mut s, data) = server(POT2);
        let copy = |n: u32, state: State, players: usize| Portal {
            id: format!("bedwars-{n}"),
            name: "Bed Wars".into(),
            to: crate::portals::Dest::Remote(format!("wss://pot2.example.org/w/4712{n}")),
            address: format!("wss://pot2.example.org/w/4712{n}"),
            group: "bedwars".into(),
            state,
            players,
            max: 8,
            all_ages: true,
            ..Default::default()
        };
        s.shared.lock().unwrap().fleet_portals = vec![copy(1, State::Open, 3), copy(2, State::Asleep, 0), copy(3, State::Asleep, 0)];
        s.publish();
        let list = s.portals();
        assert!(list.iter().filter(|p| p.group == "bedwars").all(|p| p.hidden), "the copies aren't arches of their own");
        let door = list.iter().find(|p| p.id == "bedwars").expect("one way into the pool");
        assert!(!door.hidden && door.game);
        assert_eq!(door.to, crate::portals::Dest::Remote("wss://pot2.example.org/w/47121#bedwars".into()));
        assert_eq!(door.address, "wss://pot2.example.org/w/47121");
        assert_eq!((door.state, door.players, door.max), (State::Open, 3, 24));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn an_arcade_games_copies_sleep_until_played_and_go_for_good() {
        let (mut s, data) = server(POT2);
        let table = "id = \"a-k7m2qx4p-1\"\nname = \"Sky golf\"\ngame = \"K7M2QX4P@3\"\ngroup = \"a-k7m2qx4p-1\"\ncopies = 2\nwarm = 0\narcade = true\nportal = false\nsleep_after = \"2m\"\nmemory = \"768M\"\nmax_players = 12\nall_ages = true\n";
        s.create(&action(ActionKind::Create, table)).unwrap();
        let ids = ["a-k7m2qx4p-1-1", "a-k7m2qx4p-1-2"];
        for id in ids {
            let w = &s.workers[id];
            assert!(w.child.is_none() && !w.always && w.entry.arcade, "{id} sleeps");
            assert_eq!((w.entry.sleep_after, w.entry.memory_mb), (120, 768));
        }
        s.publish();
        assert!(s.portals().iter().filter(|p| p.id.starts_with("a-")).all(|p| p.hidden), "never an arch in a Lobby");
        // kept over a restart, and gone with its folder once the market says so
        assert_eq!(crate::fleet::given_worlds(&data).iter().filter(|w| w.arcade).count(), 2);
        let folder = data.join(s.workers[ids[0]].entry.folder());
        std::fs::create_dir_all(&folder).unwrap();
        let mut a = action(ActionKind::Remove, "id = \"x\"");
        a.world = ids[0].into();
        s.shared.lock().unwrap().actions.push(a);
        s.fleet_actions();
        s.let_go();
        assert!(!s.workers.contains_key(ids[0]) && !folder.exists());
        assert!(s.workers.contains_key(ids[1]));
        assert_eq!(crate::fleet::given_worlds(&data).iter().map(|w| w.id.clone()).collect::<Vec<_>>(), [ids[1]]);
        // nothing else goes that way
        let front = s.workers.keys().find(|k| !k.starts_with("a-")).unwrap().clone();
        let mut a = action(ActionKind::Remove, "id = \"x\"");
        a.world = front.clone();
        s.shared.lock().unwrap().actions.push(a);
        s.fleet_actions();
        s.let_go();
        assert!(s.workers.contains_key(&front));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_players_game_is_stopped_when_it_takes_too_much() {
        let (mut u, t) = (Usage::default(), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        // busy while it makes its map, then quiet
        for s in 0..8u64 {
            assert_eq!(u.took(s as f32 * 9.0, 300, 768, at(s * 5)), None);
        }
        assert_eq!(u.took(64.0, 300, 768, at(40)), None);
        assert_eq!(u.busy, Duration::ZERO);
        let why = (9..30u64).find_map(|s| u.took(64.0 + (s - 8) as f32 * 9.0, 300, 768, at(s * 5)));
        assert!(why.unwrap().contains("processor"));
        assert!(Usage::default().took(1.0, 900, 768, t).unwrap().contains("900 MB"));
    }

    #[test]
    fn status_pages_keep_their_path() {
        assert_eq!(status_url("wss://lobby.example.org/w/47130").unwrap(), "https://lobby.example.org/w/47130/status.json");
        assert_eq!(status_url("wss://lobby.example.org/").unwrap(), "https://lobby.example.org/status.json");
        assert_eq!(status_url("pot.local").unwrap(), "http://pot.local:47126/status.json");
    }
}
