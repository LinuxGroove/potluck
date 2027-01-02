//! Functions (docs/commands-plan.md, section 8): files with a command a line
//! and `#` for notes, in a world's own `functions/` folder and in creations'.
//! `/function` runs one now and `/schedule` later; another function can too.
//!
//! A file runs by its own rights: the world's as an op, a creation's held to
//! that creation (`scope`). Whoever runs one by hand gets the smaller of
//! theirs and the file's, looked at again before every line, so calling one
//! lends nobody anything. Nothing in one goes by whose world it is.
//!
//! Each run is a stack of the files it's in, gone on with a few milliseconds
//! a frame, so a long one or a big `/fill` never holds the world up. What it
//! did is one entry in the command log, and one to undo; those nobody typed
//! share an entry a minute.
//!
//! A creation's `[functions]` in potluck.toml has some run by themselves: as
//! it starts (`load`), 20 times a second (`tick`) and on what players do
//! (`on`). They do no more than its code could, so they need no cheats. A
//! world's own can too (`own`), and those do.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use bevy::prelude::*;
use potluck_commands::functions::{self, ByItself, FOLDER, NOT_IN_ONE};

use super::creatures::Creature;
use super::execute::{Run, Who};
use super::code::{Line, Said, Went};
use super::made::{Given, Made};
use super::scope::Scope;
use super::undo::Work;
use super::{Answer, Asked, Done, Hands, Player};
use crate::chat::{Chat, Speaker, CONSOLE, MAX_COMMAND};
use crate::cmdlog::{CommandLog, Person, Ran, Sent};
use crate::creations::Library;

/// Whose functions are the world's own.
pub const WORLD: &str = "world";
/// The most commands one run comes to.
const MOST: u32 = 1000;
/// Functions inside functions.
const DEEP: u8 = 32;
/// Blocks one run may change in all.
const MOST_BLOCKS: i64 = 262_144;
/// How much of a frame they all get.
const SLICE: Duration = Duration::from_millis(5);
/// Runs at once, and functions waiting to.
const MOST_RUNNING: usize = 16;
const MOST_TIMERS: usize = 64;
/// A world's own files.
const MOST_FILES: usize = 256;
use super::own::{Own, MOST_LETTERS};
/// How long runs nobody typed share an entry, in seconds, and how many
/// changes end it sooner.
const SHARED: f64 = 60.0;
const MANY: usize = 5000;

/// How often tick functions run, in a second, whatever the frames do.
const TICKS: f32 = 20.0;
/// A tick function that stops at a limit this often in a row is turned off.
const RUNAWAY: u32 = 20;
/// What happened to players that one function waits to hear of.
const MOST_WAITING: usize = 64;
/// The same for all of them, between two frames.
pub const MOST_DUE: usize = 256;

/// What a function that ran by itself was started by, as the log says it.
const TIMER: &str = "a timer";
const START: &str = "its creation starting";
const WORLD_START: &str = "the world starting";
const TICK: &str = "a tick";
const EVENT: &str = "something a player did";
const FROM_CODE: &str = "its creation's code";
/// What lines of a creation's code go by, in place of a function's name: no
/// file is called that.
const CODE: &str = "its code";

/// Something a player did that a creation's function runs on.
#[derive(Clone, Debug)]
pub struct Due {
    /// With whose it is: `bedwars:respawn`.
    pub function: String,
    pub player: u32,
    /// Where it was, if not where they stand; None for both once they left.
    pub at: Option<Vec3>,
}

/// One file of commands.
#[derive(Debug, PartialEq)]
pub struct Function {
    /// `bedwars:start`.
    name: String,
    text: String,
    hash: String,
    /// Each command, and which line of the file it's on.
    lines: Vec<(usize, String)>,
    /// It's a line of a creation's code, and which.
    ask: Option<u64>,
}

impl Function {
    fn new(name: String, text: String) -> Function {
        let lines = functions::lines(&text);
        Function { hash: hash(&text), name, lines, text, ask: None }
    }

    /// One line of a creation's code, which waits for what comes of it.
    fn code(l: &Line) -> Function {
        Function { name: format!("{}:{CODE}", l.home), hash: String::new(), lines: vec![(1, format!("/{}", l.text))], text: l.text.clone(), ask: Some(l.ask) }
    }
}

/// What a file's text is kept by.
pub fn hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whose a function is: a creation's id, or `world`.
pub fn home_of(name: &str) -> &str {
    name.split_once(':').map_or(WORLD, |(home, _)| home)
}

/// What a line of a function goes by, beside the rest of `Asked`.
#[derive(Clone, Copy)]
pub struct Inside<'a> {
    pub run: &'a Run,
    /// Whose the function is.
    pub home: &'a str,
    /// What `$name` stands for in it.
    pub given: Option<&'a Given>,
}

/// A function's name with whose it is, unless they may not run it: in a
/// function a bare name is the same creation's.
pub fn whole_name(ask: &Asked, name: &str) -> Result<String, String> {
    let home = ask.inside.map_or(WORLD, |i| i.home);
    let whole = if name.contains(':') { name.to_string() } else { format!("{home}:{name}") };
    if ask.scope().is_some_and(|s| !s.made(home_of(&whole))) {
        return Err(match ask.inside {
            Some(_) => format!("{whole} isn't this creation's: a creation's functions run only its own."),
            None => format!("{whole} isn't your creation's: yours are written creation:name."),
        });
    }
    Ok(whole)
}

/// Where a run is in one file.
struct Frame {
    function: Arc<Function>,
    next: usize,
    run: Run,
    deep: u8,
}

/// A creation's own command that a run is for. It goes by the creation's
/// rights, and not by those of whoever typed it.
struct Lent {
    /// `/bedwars start`.
    how: String,
    given: Given,
    /// It's for everyone: how it went is its maker's to read.
    playing: bool,
}

/// A function a command asked for.
pub struct Call {
    function: Arc<Function>,
    run: Run,
    lent: Option<Lent>,
}

/// A function that's running, with all it has done so far.
struct Running {
    /// The one that was asked for.
    name: String,
    /// Whoever typed it; None when it ran by itself.
    by: Option<u32>,
    lent: Option<Lent>,
    stack: Vec<Frame>,
    /// What it runs for after this, for what players do.
    waiting: VecDeque<(Arc<Function>, Run)>,
    /// What set it off, as the log says it.
    via: &'static str,
    /// This run stopped at a limit.
    limited: bool,
    /// Its creation's log has been told what didn't work.
    told: bool,
    /// How many commands it may still run.
    left: u32,
    blocks: i64,
    work: Work,
    /// Since when its entry in the log is shared.
    since: f64,
    /// People the log knows by number already.
    known: HashSet<u32>,
    /// For lines of a creation's code: the one that's running, how that goes,
    /// and all there were.
    ask: Option<u64>,
    went: Went,
    said: Said,
}

impl Running {
    fn ran(&mut self) -> &mut Ran {
        self.work.ran.get_or_insert_default()
    }

    /// One of its commands didn't work.
    fn failed(&mut self, at: &str, why: &str) {
        self.ran().failed += 1;
        self.went.why.get_or_insert_with(|| why.to_string());
        if self.work.why.is_none() {
            self.work.why = Some(format!("{at}: {why}"));
        }
    }

    /// It ends here, whatever was left of it.
    fn stop(&mut self, at: &str, why: &str) {
        self.failed(at, why);
        self.work.why = Some(format!("{at}: {why}"));
        self.stack.clear();
    }

    /// It ends at a limit.
    fn limit(&mut self, at: &str, which: &str) {
        self.stop(at, &format!("it stopped here, {which}"));
        self.limited = true;
    }

    /// Runs once more, sharing its entry.
    fn again(&mut self, function: Arc<Function>, run: Run) {
        self.ran().runs += 1;
        self.ask = function.ask;
        self.went = Went { home: home_of(&function.name).to_string(), ask: function.ask.unwrap_or_default(), ok: true, count: 0, why: None };
        (self.left, self.blocks, self.limited) = (MOST, 0, false);
        self.stack.push(Frame { function, next: 0, run, deep: 1 });
    }

    /// Its entry has been shared for long enough, or is a lot to undo.
    fn full(&self, now: f64) -> bool {
        self.by.is_none() && (now >= self.since + SHARED || self.work.cells() + self.work.beside.len() > MANY)
    }

    /// Writes down all it did.
    fn end(mut self, voxels: &crate::world::Voxels) {
        self.work.settle(voxels);
        self.close();
    }

    fn close(mut self) {
        self.said.keep(&self.name, &mut self.work);
        self.work.end();
    }

    /// One line of code is over: what came of it, for the code.
    fn told(&mut self) -> Option<Went> {
        self.ask.take()?;
        self.went.ok = self.went.count > 0;
        Some(self.went.clone())
    }

    fn went(&mut self) {
        let r = self.ran();
        self.work.done = Done { ok: r.failed < r.commands.max(1), count: 0 };
    }
}

/// The functions there are, and those running.
#[derive(Default)]
pub struct Functions {
    all: BTreeMap<String, Arc<Function>>,
    /// The world's files as they were last read: when changed, and how long.
    stamps: HashMap<String, (u128, u64)>,
    looked: f64,
    /// When what's waiting was last marked for saving.
    saved: f64,
    running: VecDeque<Running>,
    /// Those nobody typed that are over, until their minute is.
    resting: HashMap<String, Running>,
    /// Creations' load functions that couldn't be written down yet.
    loads: Vec<String>,
    /// How far along the next tick is.
    ticked: f32,
    /// How many runs in a row tick functions stopped at a limit.
    runaway: HashMap<String, u32>,
    /// Nothing new starts till then: the log couldn't be written.
    held_till: f64,
    /// What went wrong in the world's own that ran by themselves, for
    /// whoever's world it is.
    notes: Vec<String>,
    /// What a command just asked to run, for `begin` or the run it's in.
    pub calls: Vec<Call>,
}

impl Functions {
    /// Reads the files again, when it's been a moment.
    pub fn look(&mut self, lib: &Library, own: &Own, log: &CommandLog, now: f64) {
        if now < self.looked + 1.0 && self.looked > 0.0 {
            return;
        }
        self.looked = now.max(f64::MIN_POSITIVE);
        self.read(lib, own, log);
    }

    fn read(&mut self, lib: &Library, own: &Own, log: &CommandLog) {
        let mut old = std::mem::take(&mut self.all);
        let mut stamps = HashMap::new();
        let mut put = |name: String, text: Option<&str>| {
            let same = old.remove(&name).filter(|f| text.is_none_or(|t| t == f.text));
            if let Some(f) = same.or_else(|| Some(Arc::new(Function::new(name.clone(), text?.to_string())))) {
                self.all.insert(name, f);
            }
        };
        let named = |home: &str, file: &str| file.strip_suffix(".txt").map(|f| format!("{home}:{f}")).filter(|n| potluck_commands::path::is_function(n));
        for id in lib.running.iter().filter(|id| *id != WORLD) {
            let Some(c) = lib.list.get(id) else { continue };
            for (file, text) in c.files.range(FOLDER.to_string()..).take_while(|(f, _)| f.starts_with(FOLDER)) {
                if let Some(n) = named(id, &file[FOLDER.len()..]) {
                    put(n, Some(text));
                }
            }
        }
        let dir = log.world().map(|w| w.join(FOLDER));
        let mut files: Vec<_> = dir.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().collect();
        files.sort_by_key(|f| f.file_name());
        for f in files.into_iter().take(MOST_FILES) {
            let Some(n) = f.file_name().to_str().and_then(|f| named(WORLD, f)) else { continue };
            let Some(meta) = std::fs::symlink_metadata(f.path()).ok().filter(|m| m.is_file() && m.len() <= MOST_LETTERS) else { continue };
            let changed = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            let stamp = (changed, meta.len());
            let text = if self.stamps.get(&n) == Some(&stamp) { None } else { std::fs::read_to_string(f.path()).ok() };
            stamps.insert(n.clone(), stamp);
            put(n, text.as_deref());
        }
        // what it came with, where its folder has nothing by that name
        for (file, text) in &own.files {
            if let Some(n) = named(WORLD, &file[FOLDER.len().min(file.len())..]).filter(|n| !stamps.contains_key(n)) {
                put(n, Some(text));
            }
        }
        self.stamps = stamps;
    }

    /// The world is left: what they had done by then is in it.
    pub fn leave(&mut self) {
        let all: Vec<Running> = self.running.drain(..).chain(self.resting.drain().map(|(_, r)| r)).collect();
        for mut r in all {
            r.went();
            r.close();
        }
        self.all.clear();
        self.calls.clear();
        self.stamps.clear();
        self.loads.clear();
        self.runaway.clear();
        self.looked = 0.0;
    }

    /// Whether any is running.
    pub fn busy(&self) -> bool {
        !self.running.is_empty()
    }

    /// Reads the files again at the next command.
    #[cfg(test)]
    pub fn look_again(&mut self) {
        self.looked = 0.0;
    }

    /// Whether what this line of the console's asked for still runs.
    pub fn answers(&self, console: u64) -> bool {
        self.running.iter().any(|r| r.work.console == Some(console))
    }

    /// Runs what a command that was typed asked for, as one.
    pub fn begin(&mut self, by: u32, mut work: Work) {
        let mut calls = std::mem::take(&mut self.calls);
        let Some(first) = calls.first_mut() else { return };
        work.ran = Some(Ran { runs: 1, ..default() });
        let (name, lent) = (first.function.name.clone(), first.lent.take());
        let stack = calls.into_iter().rev().map(|Call { function, run, .. }| Frame { function, next: 0, run, deep: 1 }).collect();
        self.running.push_back(Running { name, by: Some(by), lent, stack, waiting: default(), via: "", limited: false, told: false, left: MOST, blocks: 0, work, since: 0.0, known: default(), ask: None, went: default(), said: default() });
    }

    /// A creation started, maybe with other files than it had.
    fn started(&mut self, id: &str, by_itself: &ByItself) {
        self.looked = 0.0;
        self.runaway.retain(|n, _| home_of(n) != id);
        self.loads.retain(|n| home_of(n) != id);
        self.loads.extend(by_itself.load.iter().map(|n| format!("{id}:{n}")));
    }

    /// Every function there is, by the name it's typed by.
    pub fn names(&self) -> Vec<String> {
        self.all.keys().map(|n| n.strip_prefix("world:").unwrap_or(n).to_string()).collect()
    }

    /// How many ticks have gone by since the last frame.
    fn ticks(&mut self, dt: f32) -> u32 {
        self.ticked += dt * TICKS;
        let n = self.ticked.floor();
        self.ticked -= n;
        n as u32
    }

    /// Runs a tick function, once however many ticks it's due: when the
    /// world falls behind it misses some, and its entry says how many.
    fn tick(&mut self, name: &str, ticks: u32, log: &CommandLog, now: f64) {
        if self.runaway.get(name).is_some_and(|n| *n >= RUNAWAY) || !self.alone(name, Run::nowhere(), TICK, log, now) {
            return;
        }
        if let Some(r) = self.running.iter_mut().find(|r| r.by.is_none() && r.name == name) {
            r.ran().skipped += ticks - 1;
        }
    }

    /// Runs one by itself. False when that can't be written down yet.
    fn alone(&mut self, name: &str, run: Run, via: &'static str, log: &CommandLog, now: f64) -> bool {
        let Some(function) = self.all.get(name).cloned() else { return true };
        self.alone_with(function, run, via, log, now)
    }

    /// How many lines of a creation's code wait behind the one running.
    fn code_waiting(&self, home: &str) -> usize {
        let name = format!("{home}:{CODE}");
        self.running.iter().chain(self.resting.values()).find(|r| r.by.is_none() && r.name == name).map_or(0, |r| r.waiting.len())
    }

    fn alone_with(&mut self, function: Arc<Function>, run: Run, via: &'static str, log: &CommandLog, now: f64) -> bool {
        let name = function.name.clone();
        let name = name.as_str();
        if let Some(r) = self.running.iter_mut().find(|r| r.by.is_none() && r.name == name) {
            // each thing a player did is heard, and the rest come round again
            if via == FROM_CODE || via == EVENT && r.waiting.len() < MOST_WAITING {
                r.waiting.push_back((function, run));
            } else {
                r.ran().skipped += 1;
            }
            return true;
        }
        if now < self.held_till {
            return false;
        }
        let mut r = match self.resting.remove(name) {
            Some(r) => r,
            None => {
                let by = Person { key: "functions".into(), name: "A function".into() };
                let line = if via == FROM_CODE { format!("Commands from the code of {}", home_of(name)) } else { format!("/function {name}") };
                let Ok(id) = log.start(&Sent { by: by.clone(), via, command: Some("function"), gated: true, line: &line, pos: None, to: vec![] }) else {
                    self.held_till = now + 1.0;
                    return false;
                };
                let work = Work::new(id, log.clone(), by, CONSOLE, None, Done::all(0), vec![], vec![], default());
                Running { name: name.to_string(), by: None, lent: None, stack: vec![], waiting: default(), via, limited: false, told: false, left: 0, blocks: 0, work, since: now, known: default(), ask: None, went: default(), said: default() }
            }
        };
        r.again(function, run);
        self.running.push_back(r);
        true
    }
}

impl Drop for Functions {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Hands<'_> {
    fn function(&mut self, by: u32, name: &str) -> Option<Arc<Function>> {
        let found = self.chat.functions.all.get(name).cloned();
        if found.is_none() {
            self.tell(by, format!("There's no function called {}: /function list says which there are.", name.strip_prefix("world:").unwrap_or(name)));
        }
        found
    }

    /// `/function`.
    pub(super) fn call(&mut self, by: u32, name: &str, run: Run) -> Done {
        let Some(f) = self.function(by, name) else { return Done::not() };
        if self.chat.functions.running.len() >= MOST_RUNNING {
            self.tell(by, "The world's still busy with other functions: wait a moment.");
            return Done::not();
        }
        self.chat.functions.calls.push(Call { function: f, run, lent: None });
        Done::all(0)
    }

    /// A creation's own command.
    pub(super) fn call_made(&mut self, by: u32, asked: Made, run: Run) -> Done {
        if asked.in_code() {
            let who = if let Who::Player(id) = run.who { Some(id).filter(|id| *id != CONSOLE) } else { None };
            return self.answered(by, &asked, who);
        }
        let done = self.call(by, &asked.function, run);
        if let Some(c) = self.chat.functions.calls.last_mut().filter(|_| done.ok) {
            c.lent = Some(Lent { how: asked.how, given: asked.given, playing: asked.playing });
        }
        done
    }

    /// Whether someone hears of a function: a creation's maker only of theirs.
    fn hears_of(&self, by: u32, name: &str) -> bool {
        let scope = self.here.iter().find(|p| p.id == by).and_then(|p| p.scope.as_ref());
        scope.is_none_or(|s| s.made(home_of(name)))
    }

    /// `/function list`.
    pub(super) fn functions(&mut self, by: u32) -> Done {
        const SOME: usize = 40;
        let all: Vec<&str> = self.chat.functions.all.keys().filter(|n| self.hears_of(by, n)).map(|n| n.strip_prefix("world:").unwrap_or(n)).collect();
        let more = if all.len() > SOME { format!(" and {} more", all.len() - SOME) } else { String::new() };
        let text = if all.is_empty() { "There are no functions here: they're .txt files in a functions folder, in the world's folder or a creation's.".into() } else { format!("Functions: {}{more}.", all[..all.len().min(SOME)].join(", ")) };
        self.tell(by, text);
        Done::all(0)
    }

    /// `/reload`: the world's own as its files have them now.
    pub(super) fn reload(&mut self, by: u32) -> Done {
        let mut own = (*self.scripts.own).clone();
        // a server's are in its server.toml, which it reads as it starts
        if let Some(id) = self.world.filter(|_| !self.server) {
            let kept = match crate::worlds::reread(id) {
                Ok(k) => k,
                Err(why) => {
                    self.tell(by, format!("Nothing was read: {why}"));
                    return Done::not();
                }
            };
            // a story's world has none
            if !kept.story {
                (own.functions, own.commands) = (kept.functions, kept.commands);
            }
        }
        let missing = super::own::missing(&own, self.log.world().as_deref());
        let load = own.functions.load.len() as u32;
        self.scripts.set_own(own);
        self.chat.functions.runaway.clear();
        self.chat.functions.looked = 0.0;
        self.tell(by, match missing {
            Some(f) => format!("Read the world's functions again, but there's no {f}."),
            None if load > 0 => format!("Read the world's functions again: {load} that run{} as it starts will now.", if load == 1 { "s" } else { "" }),
            None => "Read the world's functions again.".to_string(),
        });
        Done::all(1)
    }

    /// `/schedule function` and `/schedule clear`.
    pub(super) fn schedule(&mut self, by: u32, name: String, after: Option<f32>) -> Done {
        let short = name.strip_prefix("world:").unwrap_or(&name).to_string();
        if after.is_some() && self.function(by, &name).is_none() {
            return Done::not();
        }
        let who = self.here.iter().find(|p| p.id == by).filter(|p| p.id != CONSOLE).map(|p| p.name.trim().to_lowercase());
        let (was, full) = {
            let mut sh = self.scripts.shared.lock().unwrap();
            let full = sh.store.timers.len() >= MOST_TIMERS && !sh.store.timers.contains_key(&name);
            let was = match after {
                Some(_) if full => None,
                Some(s) => {
                    match who {
                        Some(w) => _ = sh.store.timer_by.insert(name.clone(), w),
                        None => _ = sh.store.timer_by.remove(&name),
                    }
                    sh.store.timers.insert(name, s)
                }
                None => {
                    sh.store.timer_by.remove(&name);
                    sh.store.timers.remove(&name)
                }
            };
            sh.store.dirty = true;
            (was, full)
        };
        let (ok, text) = match after {
            Some(_) if full => (false, format!("{MOST_TIMERS} functions are waiting already, and that's the most.")),
            Some(s) => (true, format!("{short} runs in {}{}.", in_words(s), if was.is_some() { ", and not when it was going to" } else { "" })),
            None if was.is_none() => (false, format!("{short} isn't waiting to run.")),
            None => (true, format!("{short} won't run.")),
        };
        self.tell(by, text);
        if ok { Done::all(1) } else { Done::not() }
    }

    /// `/schedule list`.
    pub(super) fn timers(&mut self, by: u32) -> Done {
        let all = self.scripts.shared.lock().unwrap().store.timers.clone();
        let all: Vec<String> = all.iter().filter(|(n, _)| self.hears_of(by, n)).map(|(n, s)| format!("{} in {}", n.strip_prefix("world:").unwrap_or(n), in_words(*s))).collect();
        self.tell(by, if all.is_empty() { "No function is waiting to run.".into() } else { format!("Waiting: {}.", all.join(", ")) });
        Done::all(0)
    }
}

fn in_words(s: f32) -> String {
    let some = |n: f32, one: &str| if n == 1.0 { format!("1 {one}") } else { format!("{n} {one}s") };
    match s {
        ..60.0 => some((s * 10.0).round() / 10.0, "second"),
        60.0..3600.0 => some((s / 60.0).round(), "minute"),
        _ => some((s / 360.0).round() / 10.0, "hour"),
    }
}

/// The world as the lines of functions find it, looked at again only when
/// one has changed it.
#[derive(Default)]
struct Seen {
    here: Option<Vec<Player>>,
    /// The same, with who runs it held to what whose function it is may do.
    held: Option<(String, (Option<u32>, Option<u32>), Vec<Player>)>,
    creatures: Option<Vec<Creature>>,
    kinds: Option<(String, Vec<String>)>,
}

/// Whether an answer may change any of that.
fn changes(a: &Answer) -> bool {
    !matches!(
        a,
        Answer::Marks { .. } | Answer::Data { .. } | Answer::Tell { .. } | Answer::Own { .. } | Answer::Sound { .. } | Answer::Say { .. } | Answer::Blocks { .. } | Answer::Function { .. } | Answer::Made { .. } | Answer::Functions { .. } | Answer::Schedule { .. } | Answer::Timers { .. } | Answer::Value(_) | Answer::Keep { .. } | Answer::Refused { .. }
    )
}

/// Goes on with every function for a little of this frame, on the host.
#[allow(clippy::too_many_arguments)]
pub fn run(
    time: Res<Time>,
    mut chat: ResMut<Chat>,
    mut net: ResMut<crate::net::Net>,
    settings: Option<Res<crate::settings::Settings>>,
    lib: Res<Library>,
    mut toasts: ResMut<crate::ui::Toasts>,
    mut heard: ResMut<crate::sound::Heard>,
    me: Option<Res<crate::player::Me>>,
    mut scripts: ResMut<crate::script::Scripts>,
    mut clock: ResMut<crate::render::Clock>,
    log: Res<CommandLog>,
    mut voxels: ResMut<crate::world::Voxels>,
    current: Option<Res<crate::worlds::Current>>,
    mut herd: ResMut<crate::creatures::Herd>,
) {
    if matches!(net.role, crate::net::Role::Client(_)) {
        return;
    }
    let now = time.elapsed_secs_f64();
    let cheats = net.cheats;
    let name_of_me = settings.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    // a world with cheats off keeps its own, and what people scheduled,
    // waiting for when they're on
    let due: Vec<String> = {
        let mut sh = scripts.shared.lock().unwrap();
        let store = &mut sh.store;
        let mut due = vec![];
        let mut counted = false;
        for (n, s) in store.timers.iter_mut().filter(|(n, _)| cheats || (home_of(n) != WORLD && !store.timer_by.contains_key(*n))) {
            *s -= time.delta_secs();
            counted = true;
            if *s <= 0.0 {
                due.push(n.clone());
            }
        }
        // what's left is saved about once a second, not every frame
        if counted && now >= chat.functions.saved + 1.0 {
            chat.functions.saved = now;
            store.dirty = true;
        }
        due
    };
    let own = scripts.own.clone();
    let shared = own.shared;
    for id in std::mem::take(&mut scripts.started) {
        if id == WORLD {
            chat.functions.started(WORLD, &own.functions);
        } else if let Some(vm) = scripts.vms.get(&id) {
            chat.functions.started(&id, &vm.functions);
        }
    }
    let mut happened = std::mem::take(&mut scripts.due);
    // the world's own wait for cheats, and miss what happens till then
    happened.retain(|d| cheats || home_of(&d.function) != WORLD);
    let ticks = chat.functions.ticks(time.delta_secs());
    let mut tick: Vec<String> = scripts.vms.iter().filter(|(_, vm)| ticks > 0 && !vm.paused).flat_map(|(id, vm)| vm.functions.tick.iter().map(move |n| format!("{id}:{n}"))).collect();
    tick.extend(own.functions.tick.iter().filter(|_| ticks > 0 && cheats).map(|n| format!("{WORLD}:{n}")));
    if !(due.is_empty() && happened.is_empty() && tick.is_empty() && chat.functions.loads.is_empty()) {
        chat.functions.look(&lib, &own, &log, now);
    }
    for name in std::mem::take(&mut chat.functions.loads) {
        let world = home_of(&name) == WORLD;
        if world && !cheats || !chat.functions.alone(&name, Run::nowhere(), if world { WORLD_START } else { START }, &log, now) {
            chat.functions.loads.push(name);
        }
    }
    for name in due {
        // whoever scheduled it, if they're here, must still be let run it
        let by = scripts.shared.lock().unwrap().store.timer_by.get(&name).cloned();
        if let Some(by) = by {
            let here = crate::chat::everyone(&net, &scripts, me.as_deref().map(|m| (m, name_of_me.as_str(), settings.as_deref())), false);
            if let Some(p) = here.iter().find(|p| p.name.trim().to_lowercase() == by)
                && held(home_of(&name), Some(p.id), &here, &net.makes(p.id, &lib), &voxels, None).is_err()
            {
                let mut sh = scripts.shared.lock().unwrap();
                sh.store.timers.remove(&name);
                sh.store.timer_by.remove(&name);
                drop(sh);
                net.tell(p.id, &format!("{} didn't run: you may not run it any more.", name.strip_prefix("world:").unwrap_or(&name)));
                continue;
            }
        }
        // it waits until it can be written down, and then it's gone
        // before it runs, as it may put itself back
        let to = if chat.functions.alone(&name, Run::nowhere(), TIMER, &log, now) { None } else { Some(1.0) };
        let mut sh = scripts.shared.lock().unwrap();
        match to {
            Some(s) => _ = sh.store.timers.insert(name, s),
            None => {
                sh.store.timers.remove(&name);
                sh.store.timer_by.remove(&name);
            }
        }
    }
    if !happened.is_empty() {
        let here = crate::chat::everyone(&net, &scripts, me.as_deref().map(|m| (m, name_of_me.as_str(), settings.as_deref())), false);
        for d in happened {
            let run = Run::of(d.player, d.at, &here);
            chat.functions.alone(&d.function, run, EVENT, &log, now);
        }
    }
    let code = std::mem::take(&mut scripts.shared.lock().unwrap().code.lines);
    if !code.is_empty() {
        let here = crate::chat::everyone(&net, &scripts, me.as_deref().map(|m| (m, name_of_me.as_str(), settings.as_deref())), false);
        for l in code {
            // lines come faster than they run: the code is told, as it is of any that can't
            if chat.functions.code_waiting(&l.home) >= MOST_WAITING {
                let why = Some("too many commands are waiting to run".to_string());
                scripts.shared.lock().unwrap().code.went.push(Went { home: l.home, ask: l.ask, ok: false, count: 0, why });
                continue;
            }
            let run = l.player.map_or_else(|| Run { at: l.at, ..Run::nowhere() }, |p| Run::of(p, l.at, &here));
            if !chat.functions.alone_with(Arc::new(Function::code(&l)), run, FROM_CODE, &log, now) {
                let why = Some("the command log can't be written".to_string());
                scripts.shared.lock().unwrap().code.went.push(Went { home: l.home, ask: l.ask, ok: false, count: 0, why });
            }
        }
    }
    for name in tick {
        chat.functions.tick(&name, ticks, &log, now);
    }
    let over: Vec<String> = chat.functions.resting.iter().filter(|(_, r)| r.full(now)).map(|(n, _)| n.clone()).collect();
    for n in over {
        chat.functions.resting.remove(&n).unwrap().end(&voxels);
    }
    if chat.functions.running.is_empty() {
        return;
    }
    let young = settings.as_ref().is_some_and(|s| s.young);
    let owner = me.as_ref().map(|_| net.my_id);
    let start = Instant::now();
    let mut seen = Seen::default();
    // each goes on as far as it can, and the first waits longest next time
    for _ in 0..chat.functions.running.len() {
        let mut r = chat.functions.running.pop_front().unwrap();
        while start.elapsed() < SLICE {
            // its blocks are changed before the next line looks at them
            if !r.work.jobs.is_empty() && !r.work.go(&mut voxels) {
                break;
            }
            if r.stack.is_empty() && let Some(w) = r.told() {
                scripts.shared.lock().unwrap().code.went.push(w);
            }
            let Some(frame) = r.stack.last_mut() else {
                // for the next thing a player did
                if r.full(now) {
                    break;
                }
                let Some((function, run)) = r.waiting.pop_front() else { break };
                r.again(function, run);
                continue;
            };
            let Some((n, line)) = frame.function.lines.get(frame.next).cloned() else {
                r.stack.pop();
                continue;
            };
            let code = frame.function.ask.is_some();
            if frame.next == 0 && !code {
                log.keep_text(&frame.function.hash, &frame.function.text);
            }
            frame.next += 1;
            let (function, run, deep) = (frame.function.clone(), frame.run.clone(), frame.deep);
            let at = if code {
                r.said.hear(&line);
                line.clone()
            } else {
                r.ran().files.entry(function.name.clone()).or_insert_with(|| function.hash.clone());
                format!("{} line {n}", function.name.strip_prefix("world:").unwrap_or(&function.name))
            };
            let home = home_of(&function.name);
            // a creation's command is run for whoever typed it, and not by them
            // (or as, in /execute)
            let typed_as = if let Who::Player(id) = run.who { Some(id).filter(|id| *id != CONSOLE) } else { None };
            let (by, for_whom) = if r.lent.is_some() { (None, typed_as.or(r.by)) } else { (r.by, None) };
            let pid = by.unwrap_or(CONSOLE);
            let here = seen.here.get_or_insert_with(|| crate::chat::everyone(&net, &scripts, me.as_deref().map(|m| (m, name_of_me.as_str(), settings.as_deref())), r.by == Some(CONSOLE)));
            if seen.held.as_ref().is_none_or(|(h, whose, _)| h != home || *whose != (by, for_whom)) {
                match held(home, by, here, &net.makes(pid, &lib), &voxels, for_whom) {
                    Ok(all) => seen.held = Some((home.to_string(), (by, for_whom), all)),
                    Err(why) => {
                        r.stop(&at, why);
                        break;
                    }
                }
            }
            let here = &seen.held.as_ref().unwrap().2;
            let Some(own) = here.iter().find(|p| p.id == pid) else { break };
            // a creation's words are the creation's, which has its own checks
            let words = home == WORLD && (young || by.is_some_and(|id| Some(id) != owner && net.young_of(id)));
            let staff = by.is_some_and(|id| seen.here.iter().flatten().any(|p| p.id == id && p.staff));
            let creatures = seen.creatures.get_or_insert_with(|| super::creatures::all(&herd));
            if seen.kinds.as_ref().is_none_or(|(h, _)| h != home) {
                seen.kinds = Some((home.to_string(), if home == WORLD { scripts.kind_names() } else { scripts.kind_names_of(&[home.to_string()]) }));
            }
            // a creation has scores, tags and data of its own
            let world = scripts.shared.lock().unwrap().marks();
            let none;
            let marks = if home == WORLD {
                &*world
            } else if world.keeps(home) {
                world.at(home)
            } else {
                none = super::marks::Marks::new(home, world.run);
                &none
            };
            let ask = Asked {
                who: Speaker { id: pid, name: &own.name, young: words },
                text: &line,
                here,
                creatures,
                kinds: &seen.kinds.as_ref().unwrap().1,
                marks,
                // it's never by whose world it is
                owner: None,
                cheats: cheats || staff || by.is_none() && home != WORLD,
                block: &|p| voxels.told(p, false),
                note: &|p| voxels.notes.get(&p).cloned(),
                chat: net.rules().is_none_or(|r| r.chat),
                now,
                inside: Some(Inside { run: &run, home, given: r.lent.as_ref().map(|l| &l.given) }),
                made: &super::made::NONE,
            };
            // what's an answer, and not something gone wrong
            let fine = |why: &str| matches!(why, super::execute::NOT_SO | super::execute::NOBODY);
            let what = decided(&mut chat, ask, shared);
            drop(world);
            let (lines, refused) = match what {
                Ok((about, lines, refused)) => {
                    let new: Vec<u32> = about.into_iter().filter(|id| r.known.insert(*id)).collect();
                    log.know(new.iter().filter_map(|id| here.iter().find(|p| p.id == *id)).map(|p| if owner == Some(p.id) { Person::owner(&p.name) } else { Person::new(&p.name, net.handle_of(p.id).as_deref()) }));
                    (lines, refused)
                }
                Err(why) => {
                    r.ran().commands += 1;
                    r.left = r.left.saturating_sub(1);
                    if fine(&why) {
                        r.went.why.get_or_insert(why);
                    } else {
                        r.failed(&at, &why);
                    }
                    if r.left == 0 && !r.stack.is_empty() {
                        r.limit(&at, &format!("at {MOST} commands"));
                    }
                    continue;
                }
            };
            let n = (lines.len() + refused.len()) as u32;
            if n > r.left {
                r.limit(&at, &format!("at {MOST} commands"));
                break;
            }
            r.left -= n;
            r.ran().commands += n;
            refused.iter().filter(|w| !fine(w)).for_each(|w| r.failed(&at, w));
            let mut hands = Hands { chat: &mut chat, net: &mut net, toasts: &mut toasts, scripts: &mut scripts, clock: &mut clock, heard: &mut heard, log: &log, here, owner, quiet: Some(pid), unsaid: String::new(), now, voxels: &mut voxels, herd: &mut herd, jobs: vec![], undid: vec![], beside: default(), world: current.as_ref().and_then(|c| c.id.as_deref()), value: None, server: me.is_none() };
            let games = super::fair::about(lines.iter().flatten(), here, &hands.voxels.arena);
            let mut changed = false;
            for answers in lines {
                hands.unsaid.clear();
                changed |= answers.iter().any(changes);
                let done = hands.carry(answers);
                if done.ok {
                    r.went.count += 1;
                } else {
                    // only `store` brings one of those this far
                    let why = std::mem::take(&mut hands.unsaid);
                    if fine(&why) {
                        r.went.why.get_or_insert(why);
                    } else {
                        r.failed(&at, &why);
                    }
                }
            }
            let (jobs, beside) = (std::mem::take(&mut hands.jobs), std::mem::take(&mut hands.beside));
            // a game's own, by itself or for anyone who plays it, is the game
            if home == WORLD || r.by.is_some() && !r.lent.as_ref().is_some_and(|l| l.playing) {
                hands.fair(r.work.id, games, &jobs, &beside);
            }
            r.blocks += jobs.iter().map(|j| j.size()).sum::<i64>();
            r.work.jobs.extend(jobs);
            r.work.beside.add(beside);
            if changed {
                seen = Seen::default();
            }
            let calls = std::mem::take(&mut chat.functions.calls);
            if r.blocks > MOST_BLOCKS {
                r.work.jobs.clear();
                r.limit(&at, "at 262,144 blocks");
            } else if !calls.is_empty() && deep >= DEEP {
                r.limit(&at, &format!("{DEEP} functions deep"));
            } else {
                r.stack.extend(calls.into_iter().rev().map(|Call { function, run, .. }| Frame { function, next: 0, run, deep: deep + 1 }));
            }
        }
        if r.stack.is_empty() && r.work.jobs.is_empty() && let Some(w) = r.told() {
            scripts.shared.lock().unwrap().code.went.push(w);
        }
        if !r.stack.is_empty() || !r.work.jobs.is_empty() || !r.waiting.is_empty() && !r.full(now) {
            chat.functions.running.push_back(r);
            continue;
        }
        r.went();
        let Some(by) = r.by else {
            chat.functions.rest(r, &mut scripts, &log, &voxels, now);
            continue;
        };
        r.work.settle(&voxels);
        let (ran, why, console) = (r.ran().clone(), r.work.why.clone(), r.work.console);
        // the log never has what a player typed in one that's for everyone
        if r.lent.as_ref().is_some_and(|l| l.playing) {
            r.work.why = None;
        }
        let did = r.work.end();
        if let Some(l) = &r.lent {
            // its maker reads what went wrong in Look inside
            if let (Some(why), Some(vm)) = (&why, scripts.vms.get_mut(home_of(&r.name))) {
                vm.log.push(format!("{}: {why}", l.how));
            }
            if l.playing && ran.failed == 0 {
                continue;
            }
        }
        let what = r.lent.as_ref().map_or_else(|| r.name.strip_prefix("world:").unwrap_or(&r.name), |l| &l.how);
        let mut text = format!("Ran {what}: {}", if ran.commands == 1 { "1 command".into() } else { format!("{} commands", ran.commands) });
        text += &match (ran.failed, why) {
            (0, _) | (_, None) => ".".to_string(),
            (n, Some(why)) => format!(", and {n} didn't work ({}).", why.trim_end_matches('.')),
        };
        if !did.is_empty() {
            text += &format!(" {did}");
        }
        if r.lent.as_ref().is_some_and(|l| l.playing) {
            text = format!("Some of {what} didn't work.");
        }
        match console {
            Some(n) => chat.console_replies.push((n, text)),
            None if owner == Some(by) => toasts.push(text),
            None => net.tell(by, &text),
        }
    }
    for text in std::mem::take(&mut chat.functions.notes) {
        if me.is_some() {
            toasts.push(format!("Something went wrong in {text}."));
        } else {
            warn!("Something went wrong in {text}");
        }
    }
    scripts.commands_took += start.elapsed();
}

impl Functions {
    /// One that ran by itself is done for now.
    fn rest(&mut self, mut r: Running, scripts: &mut crate::script::Scripts, log: &CommandLog, voxels: &crate::world::Voxels, now: f64) {
        let home = home_of(&r.name);
        let notes = &mut self.notes;
        let mut tell = |text: String| {
            if home == WORLD {
                notes.push(text.replace("world:", ""));
            } else if let Some(vm) = scripts.vms.get_mut(home) {
                vm.log.push(text);
            }
        };
        // its maker reads what went wrong in Look inside
        if let Some(why) = r.work.why.as_ref().filter(|_| !r.told) {
            r.told = true;
            tell(if r.via == FROM_CODE { format!("command {why}") } else { format!("function {why}") });
        }
        if r.via == TICK {
            let n = self.runaway.entry(r.name.clone()).or_default();
            *n = if r.limited { *n + 1 } else { 0 };
            if *n == RUNAWAY {
                tell(format!("function {} stopped at a limit {RUNAWAY} times in a row, so it's off until {} starts again", r.name, if home == WORLD { "the world" } else { "the creation" }));
            }
        }
        let (name, via) = (r.name.clone(), r.via);
        let rest = std::mem::take(&mut r.waiting);
        if rest.is_empty() {
            self.resting.insert(name, r);
            return;
        }
        // its entry is full, and the rest go in another
        r.end(voxels);
        for (function, run) in rest {
            // a file may have changed since, and a line of code is as it was
            let function = if function.ask.is_some() { Some(function) } else { self.all.get(&name).cloned() };
            if let Some(f) = function {
                self.alone_with(f, run, via, log, now);
            }
        }
    }
}

type Decided = (Vec<u32>, Vec<Vec<Answer>>, Vec<String>);

/// Reads and decides one line of a function: whom it's about, what to do,
/// and why some of it was refused.
fn decided(chat: &mut Chat, ask: Asked, shared: bool) -> Result<Decided, String> {
    if ask.text.chars().count() > MAX_COMMAND {
        return Err(format!("a command has at most {MAX_COMMAND} letters"));
    }
    let Some(heard) = super::hear(&ask) else { return Err(String::new()) };
    if let Some(n) = heard.name.filter(|n| NOT_IN_ONE.contains(n)) {
        return Err(format!("a function can't use /{n}"));
    }
    let (mut lines, mut refused) = (vec![], vec![]);
    for (run, cmd) in heard.what? {
        match super::decide(chat, ask, &run, cmd) {
            // whoever shared the world is a stranger to those who play it
            Ok(answers) if shared && ask.inside.is_some_and(|i| i.home == WORLD) && answers.iter().any(|a| matches!(a, Answer::Portal { .. })) => refused.push("a shared world's functions can't send players to another world".into()),
            Ok(answers) => lines.push(answers),
            Err(why) => refused.push(why),
        }
    }
    Ok((heard.about, lines, refused))
}

/// Everyone here, with whoever runs a function held to the smaller of what
/// they may do and what it may; or why they can't run it any more. A
/// creation's own command reaches whoever it's for, wherever they are.
fn held(home: &str, by: Option<u32>, here: &[Player], makes: &[String], voxels: &crate::world::Voxels, for_whom: Option<u32>) -> Result<Vec<Player>, &'static str> {
    let mut all = here.to_vec();
    let i = match by {
        Some(id) => all.iter().position(|p| p.id == id).ok_or("whoever ran it left")?,
        None => {
            all.push(Player { id: CONSOLE, name: "A function".into(), op: true, ..default() });
            all.len() - 1
        }
    };
    let may = all[i].may_run();
    if !may && (home == WORLD || !makes.iter().any(|c| c == home)) {
        return Err("whoever ran it may not any more");
    }
    let mut scope = (home != WORLD).then(|| Scope::new(all[i].id, vec![home.to_string()], &voxels.arena, &all));
    // whoever typed one of its commands asked it for an answer
    if let (Some(s), Some(id)) = (&mut scope, for_whom) {
        s.players.push(id);
    }
    let p = &mut all[i];
    (p.op, p.staff, p.vouched) = (scope.is_none(), false, false);
    p.scope = scope;
    Ok(all)
}

impl Run {
    /// As a player who did something, where it was.
    fn of(id: u32, at: Option<Vec3>, here: &[Player]) -> Run {
        let Some(p) = here.iter().find(|p| p.id == id) else { return Run { who: Who::Player(id), ..Run::nowhere() } };
        Run { who: Who::Player(id), at: Some(at.unwrap_or(p.pos)), way: p.way, eyes: false, hidden: p.quiet.then(|| p.name.clone()), store: vec![] }
    }

    /// As nobody, from nowhere: a function that runs by itself.
    fn nowhere() -> Run {
        Run { who: Who::Player(CONSOLE), at: None, way: (std::f32::consts::PI, 0.0), eyes: false, hidden: None, store: vec![] }
    }
}
