//! Creations' own tests (`@potluck/test`): a creation's `test.luau` gives
//! `test.case` a name and a function for each case, and the game runs each
//! case in a world of its own: a copy of the world with only this creation
//! in it, and players who are only there for the test. A case runs as a
//! coroutine in the creation's sandbox, so it sees everything the creation
//! sees; whenever it asks for something only the game can do (time passing,
//! a player putting a block down, using a creature, pressing a button) it
//! yields, the harness does it here, and the case carries on. Nothing a test
//! does reaches the world anyone plays in.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use mlua::thread::ThreadStatus;
use mlua::{Function, MultiValue, Table, Value};

use crate::blocks;
use crate::creations::Creation;
use crate::creatures::{self, Herd};
use crate::noise::Rng;
use crate::script::{self, Note, PlayerInfo, Scripts};
use crate::world::{self, Voxels};

/// The file a creation keeps its tests in.
pub const FILE: &str = "test.luau";
/// One step of world time: the same as the game's ticks are cut into.
const STEP: f32 = 0.05;
/// The most world time one case may pass, and how long it may take.
const MOST_PLAY: f32 = 600.0;
const MOST_TIME: Duration = Duration::from_secs(30);
/// Test players' ids, out of the way of real players'.
const FIRST_PLAYER: u32 = 9000;
/// How many columns each way round a player the test's world makes as they
/// move (the island is always there).
const LAND_ROUND: i32 = 3;

/// `@potluck/test` 0.1, in every creation's sandbox. Its functions that need
/// the game yield to the harness, so they work only while tests run.
pub const TEST_MODULE: &str = r#"
local test = {}
-- what the harness and the module share: the cases, and what the harness
-- says about the world before each part of a case runs
local h = { cases = {}, people = {}, running = false, kinds = {}, bodies = {}, health = {}, absorb = {}, foods = {}, shown = {}, asked = {}, heard = {}, sent = {}, stage = {}, saved = {} }
local function ask(op, ...)
	if not h.running or not coroutine.isyieldable() then
		error("test." .. op .. " works only in a case, while the creation's tests run", 3)
	end
	return coroutine.yield(op, ...)
end
local function seen(op)
	if not h.running then
		error("test." .. op .. " works only in a case, while the creation's tests run", 3)
	end
end
local function pid(player, op)
	local id = if type(player) == "table" then player.id else player
	if type(id) ~= "number" then
		error("test." .. op .. " needs a player from test.player", 3)
	end
	return id
end
function test.case(name, fn)
	if type(name) ~= "string" or type(fn) ~= "function" then
		error("test.case needs a name and a function: test.case(\"it hops\", function() ... end)", 2)
	end
	if #h.cases >= 64 then
		error("a creation has at most 64 cases", 2)
	end
	table.insert(h.cases, { name = name, fn = fn })
end
-- what a player does, and time passing: these hand over to the game
function test.wait(seconds) ask("wait", seconds) end
function test.player(name, opts)
	local p = ask("player", name, opts)
	h.people[p.id] = p
	return p
end
-- 0.18: a player goes; test.player with the same name brings them back
function test.leave(player) ask("leave", player) end
function test.move(player, at) return ask("move", player, at) end
function test.place(player, at, block, facing) return ask("place", player, at, block, facing) end
function test.dig(player, at) return ask("dig", player, at) end
function test.use_block(player, at) ask("use_block", player, at) end
function test.sow(player, at) ask("sow", player, at) end
function test.use_item(player, aim) ask("use_item", player, aim) end
function test.use(player, creature) ask("event", "used", player, creature) end
function test.hit(player, target)
	-- another player (0.9): a player's table has a name and no kind
	if type(target) == "table" and target.kind == nil and target.name ~= nil then
		ask("hit_player", player, target)
	else
		ask("event", "hit", player, target)
	end
end
function test.ride(player, creature) ask("ride", player, creature) end
function test.get_off(player) ask("get_off", player) end
function test.press(player, action) ask("press", player, action, true) end
function test.release(player, action) ask("press", player, action, false) end
function test.answer(player, choice) ask("answer", player, choice) end
function test.hold(player, block) ask("hold", player, block) end
function test.from_half(player, topic, value) ask("from_half", player, topic, value) end
function test.danger(level) ask("danger", level) end
function test.holiday(name) ask("holiday", name) end
function test.rule(name, on) ask("rule", name, on) end
function test.daytime(time) ask("daytime", time) end
-- 0.16: the host opens or closes the share screen (`world.sharing`)
function test.sharing(on) ask("sharing", on) end
-- 0.17: whether a creation has a player carry something (`world.carry`)
-- 0.18: what `@potluck/shop` offered a player last, them saying yes, and what they have
function test.offered(player) return ask("offered", player) end
function test.get(player, product) ask("get", player, product) end
function test.owns(player, product) return ask("owns", player, product) end
function test.carrying(player) return ask("carrying", player) end
-- 0.11: a player types a command creations answer ("home"), heard as `command`
function test.command(player, name) ask("command", player, name) end
-- 0.10: a player exerts themselves (what sprinting, jumping and fighting add up to)
function test.exert(player, amount) ask("exert", player, amount) end
-- 0.10: players heal by themselves at the rate creations say (`world.healing`); off unless a case asks
function test.regen(on) ask("regen", on) end
-- looking: these only read what the harness said
function test.kind(name)
	seen("kind")
	local k = h.kinds[name]
	if k == nil then
		local all = {}
		for n in h.kinds do
			table.insert(all, n)
		end
		table.sort(all)
		error(string.format("test.kind: there's no kind called %q (there are: %s)", tostring(name), table.concat(all, ", ")), 2)
	end
	return k
end
function test.creature(id)
	seen("creature")
	return h.bodies[if type(id) == "table" then id.id else id]
end
function test.health(player)
	seen("health")
	return h.health[pid(player, "health")]
end
-- 0.10: a player's absorption, and the hunger bar's food and saturation
function test.absorbed(player)
	seen("absorbed")
	return h.absorb[pid(player, "absorbed")] or 0
end
function test.food(player)
	seen("food")
	local f = h.foods[pid(player, "food")]
	if f then
		return f[1], f[2]
	end
	return nil, nil
end
function test.shown(player, id)
	seen("shown")
	local s = h.shown[pid(player, "shown")]
	return s and s[id]
end
-- 0.18: what `@potluck/stage` has a player see: camera, world, music, dress, moves, title
function test.stage(player)
	seen("stage")
	return h.stage[pid(player, "stage")] or {}
end
-- 0.18: what `@potluck/saves` keeps for a player, here or gone
function test.saved(player)
	seen("saved")
	return h.saved[pid(player, "saved")] or {}
end
function test.asked(player)
	seen("asked")
	return h.asked[pid(player, "asked")]
end
function test.heard(name)
	seen("heard")
	if type(name) ~= "string" then
		error("test.heard needs a sound's name", 2)
	end
	return h.heard[name] or 0
end
function test.sent(player, topic)
	seen("sent")
	if type(topic) ~= "string" then
		error("test.sent needs a player and a topic", 2)
	end
	local s = h.sent[pid(player, "sent")]
	local m = s and s[topic]
	if m then
		return m.value, m.times
	end
	return nil, 0
end
function test.check(ok, message)
	if not ok then
		error(message or "a check failed", 2)
	end
	return ok
end
function test.same(got, want, message)
	if got ~= want then
		error(string.format("%s: got %s, wanted %s", message or "not the same", tostring(got), tostring(want)), 2)
	end
end
return test, h
"#;

/// How one case went.
#[derive(Debug, Clone)]
pub struct Case {
    pub name: String,
    pub passed: bool,
    /// Why it failed, with the line, when it did.
    pub problem: Option<String>,
    /// World time it passed, in seconds.
    pub played: f32,
    /// The last lines the creation printed during it.
    pub log: Vec<String>,
}

/// How a creation's tests went.
#[derive(Debug, Clone)]
pub struct Report {
    pub name: String,
    /// Why no case could run (no test.luau, or it didn't load).
    pub problem: Option<String>,
    pub cases: Vec<Case>,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.problem.is_none() && self.cases.iter().all(|c| c.passed)
    }

    /// Plain text, as the dev bridge and `potluck-server --test` show it.
    pub fn text(&self) -> String {
        if let Some(p) = &self.problem {
            return format!("{}: {p}", self.name);
        }
        let passed = self.cases.iter().filter(|c| c.passed).count();
        let mut s = format!("{}: {passed} of {} cases passed\n", self.name, self.cases.len());
        for c in &self.cases {
            if c.passed {
                s.push_str(&format!("  pass  {} ({:.1} s of play)\n", c.name, c.played));
            } else {
                s.push_str(&format!("  FAIL  {}: {}\n", c.name, c.problem.as_deref().unwrap_or("it failed")));
                for l in &c.log {
                    s.push_str(&format!("        printed: {l}\n"));
                }
            }
        }
        s.trim_end().to_string()
    }
}

/// Runs a creation's tests, each case in its own copy of `world`.
pub fn run(creation: &Creation, world: &Voxels) -> Report {
    run_in(creation, world.seed, &world.encode())
}

/// The same, with the world as `Voxels::encode` keeps it.
pub fn run_in(creation: &Creation, seed: u32, bytes: &[u8]) -> Report {
    let name = creation.manifest.name.clone();
    let Some(src) = creation.files.get(FILE) else {
        return Report { name, problem: Some(format!("it has no {FILE}")), cases: vec![] };
    };
    let fresh = || Voxels::decode(seed, bytes).unwrap_or_else(|| Voxels::empty(seed));
    // learn its cases' names
    let names = match Harness::new(creation, fresh(), src) {
        Ok(h) => h.names(),
        Err(e) => return Report { name, problem: Some(e), cases: vec![] },
    };
    if names.is_empty() {
        return Report { name, problem: Some(format!("{FILE} has no cases: give test.case a name and a function")), cases: vec![] };
    }
    let cases = names
        .iter()
        .enumerate()
        .map(|(i, case)| match Harness::new(creation, fresh(), src) {
            Ok(mut h) => h.case(i, case),
            Err(e) => Case { name: case.clone(), passed: false, problem: Some(e), played: 0.0, log: vec![] },
        })
        .collect();
    Report { name, problem: None, cases }
}

/// Plays a creation with bots in a copy of the world for a while, and says
/// what one of them saw, what it printed and what went wrong: the dev
/// bridge's `play` with `bots`.
pub fn rehearse(creation: &Creation, seed: u32, bytes: &[u8], bots: usize, seconds: u32) -> Result<String, String> {
    let world = Voxels::decode(seed, bytes).unwrap_or_else(|| Voxels::empty(seed));
    let started = Instant::now();
    let (h, case) = play_bots(creation, world, bots, seconds)?;
    let vm = &h.scripts.vms[&h.id];
    let mut s = format!("{}: {bots} bots played {:.0} s (worked out in {:.0} s). What the first of them saw, as it changed, and what the creation printed:\n", creation.manifest.name, case.played, started.elapsed().as_secs_f32());
    for l in &vm.log {
        s.push_str(l);
        s.push('\n');
    }
    match case.problem {
        Some(p) => s.push_str(&format!("It stopped: {p}\n")),
        None => s.push_str("Nothing went wrong.\n"),
    }
    s.push_str(&vm.budget());
    Ok(s)
}

/// How a game's trial for the Arcade went (`potluck-server --trial`): the
/// market judges the numbers (`arcade::judged` there).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Trial {
    /// What went wrong, in words for its maker; empty when nothing did.
    pub problem: String,
    pub cases: usize,
    pub bots: usize,
    /// Real time its ticks took, in ms: for each tenth of a second of play,
    /// and the longest.
    pub tick_ms: f32,
    pub peak_ms: f32,
    pub memory_mb: f32,
}

/// Runs a game's own tests in `world`, then a room of bots playing it on
/// empty land, as an Arcade copy would run it.
pub fn trial(creation: &Creation, world: &Voxels, bots: usize, seconds: u32) -> Trial {
    let mut t = Trial { bots, ..Default::default() };
    let r = run(creation, world);
    t.cases = r.cases.len();
    if let Some(p) = &r.problem {
        t.problem = format!("Its own tests have to pass, and {p}.");
        return t;
    }
    if let Some(c) = r.cases.iter().find(|c| !c.passed) {
        t.problem = format!("Its own test \"{}\" failed: {}", c.name, c.problem.as_deref().unwrap_or("it failed"));
        return t;
    }
    match play_bots(creation, Voxels::empty(crate::world::VOID_SEED), bots, seconds) {
        Err(e) => t.problem = format!("It didn't start: {e}"),
        Ok((h, case)) => {
            if let Some(p) = case.problem {
                t.problem = format!("With {bots} bots playing it stopped: {p}");
            }
            t.tick_ms = h.spent.as_secs_f32() * 1000.0 / (case.played * 10.0).max(1.0);
            t.peak_ms = h.longest.as_secs_f32() * 1000.0;
            t.memory_mb = h.scripts.vms[&h.id].memory() as f32 / (1 << 20) as f32;
        }
    }
    t
}

fn play_bots(creation: &Creation, world: Voxels, bots: usize, seconds: u32) -> Result<(Harness, Case), String> {
    let actions: Vec<String> = creation.manifest.actions.keys().map(|a| format!("{a:?}")).collect();
    let src = format!("local BOTS, SECONDS, ACTIONS = {bots}, {seconds}, {{{}}} {}", actions.join(", "), include_str!("testing/bots.luau"));
    let mut h = Harness::new(creation, world, &src)?;
    h.sent_on = true;
    let case = h.case(0, "bots");
    Ok((h, case))
}

/// One case's world: the creation running alone, with its test file loaded.
struct Harness {
    id: String,
    voxels: Voxels,
    herd: Herd,
    scripts: Scripts,
    rng: Rng,
    played: f32,
    /// Test players' health, which survival players' games keep in play.
    health: BTreeMap<u32, f32>,
    /// Test players' absorption (`world.absorb`), and how fast they heal by
    /// themselves (`world.healing`), as their games would keep them.
    absorb: BTreeMap<u32, f32>,
    healing: BTreeMap<u32, f32>,
    /// Whether test players heal by themselves (`test.regen`).
    regen: bool,
    /// The sounds the creation played since the case began, by the names it
    /// plays them by (`test.heard`).
    heard: BTreeMap<String, u32>,
    /// The last thing the creation sent each player's client half on each
    /// topic since the case began (`test.sent`, test 0.3).
    sent: BTreeMap<u32, BTreeMap<String, (serde_json::Value, u32)>>,
    /// Trees falling (`world.fell`), as the host would fall them.
    trunks: crate::trunk::Trunks,
    /// Players go where `world.send` says, as their games would take them
    /// (tests put players where they want them themselves).
    sent_on: bool,
    /// What the creation keeps for each player (`test.saved`), by name,
    /// those it can't keep anything for, and everyone who ever came.
    saved: BTreeMap<String, serde_json::Value>,
    unsaved: std::collections::BTreeSet<String>,
    /// Seconds a player was away, by name (`test.player`'s `away`).
    away: BTreeMap<String, u64>,
    /// What it was last seen to offer each player (`test.offered`), and all it offers.
    offered: BTreeMap<u32, String>,
    offers: Vec<String>,
    came: Vec<(u32, String)>,
    /// Real time the creation's ticks took, together and the longest.
    spent: Duration,
    longest: Duration,
}

/// Why a case stops early.
enum Stop {
    /// A mistake in the test, said plainly.
    Problem(String),
}

impl Harness {
    fn new(creation: &Creation, voxels: Voxels, src: &str) -> Result<Harness, String> {
        let mut h = Harness { id: creation.id.clone(), voxels, herd: Herd::default(), scripts: Scripts::default(), rng: Rng::new(7), played: 0.0, health: BTreeMap::new(), absorb: BTreeMap::new(), healing: BTreeMap::new(), regen: false, heard: BTreeMap::new(), sent: BTreeMap::new(), trunks: crate::trunk::Trunks::default(), sent_on: false, saved: BTreeMap::new(), unsaved: Default::default(), away: BTreeMap::new(), offered: BTreeMap::new(), offers: creation.manifest.products.keys().cloned().collect(), came: vec![], spent: Duration::ZERO, longest: Duration::ZERO };
        h.scripts.start(creation, &mut h.herd).map_err(|e| format!("it didn't start: {e}"))?;
        let Harness { scripts, voxels, herd, id, .. } = &mut h;
        let vm = scripts.vms.get_mut(id.as_str()).ok_or("it didn't start")?;
        let mut log = Vec::new();
        // the top level runs with a load's time, as main.luau's does
        vm.session(voxels, herd, &[], &mut scripts.out, id, 0.0, &mut log, |lua, vm| lua.load(src).set_name(format!("@{FILE}")).call::<()>(vm.test_harness.clone())).map_err(|e| format!("{FILE} didn't load: {e}"))?;
        Ok(h)
    }

    fn names(&self) -> Vec<String> {
        let vm = &self.scripts.vms[&self.id];
        vm.test_harness.get::<Table>("cases").into_iter().flat_map(|t| t.sequence_values::<Table>().collect::<Vec<_>>()).flatten().map(|c| c.get::<String>("name").unwrap_or_default()).collect()
    }

    fn case(&mut self, index: usize, name: &str) -> Case {
        let started = Instant::now();
        let mut case = Case { name: name.to_string(), passed: false, problem: None, played: 0.0, log: vec![] };
        let co = {
            let vm = &self.scripts.vms[&self.id];
            let f = vm.test_harness.get::<Table>("cases").and_then(|t| t.get::<Table>(index + 1)).and_then(|c| c.get::<Function>("fn"));
            match f.and_then(|f| vm.lua.create_thread(f)) {
                Ok(co) => co,
                Err(e) => {
                    case.problem = Some(e.to_string());
                    return case;
                }
            }
        };
        // the world has been running a tick, so creatures that come by
        // themselves are there
        self.pass(0.1);
        self.played = 0.0;
        self.heard.clear();
        self.sent.clear();
        let log_from = self.scripts.vms[&self.id].log.len();
        self.scripts.vms.get_mut(&self.id).expect("the creation runs").error = None;
        let mut reply = MultiValue::new();
        let outcome: Result<(), String> = loop {
            if started.elapsed() > MOST_TIME {
                break Err(format!("it took longer than {} s to run", MOST_TIME.as_secs()));
            }
            if self.played > MOST_PLAY {
                break Err(format!("it passed more than {MOST_PLAY:.0} s of play"));
            }
            if let Err(e) = self.tell() {
                break Err(e.to_string());
            }
            // resumed in a session, so the world's functions work
            let time = self.scripts.time().max(0.001);
            let players = self.scripts.players.clone();
            let Harness { scripts, voxels, herd, id, .. } = self;
            let vm = scripts.vms.get_mut(id.as_str()).expect("the creation runs");
            let mut log = Vec::new();
            let arg = std::mem::take(&mut reply);
            let r = vm.session(voxels, herd, &players, &mut scripts.out, id, time, &mut log, |_, _| co.resume::<MultiValue>(arg));
            vm.log.extend(log);
            let asked = match r {
                Err(e) => break Err(e),
                Ok(v) => v,
            };
            if co.status() != ThreadStatus::Resumable {
                break self.stopped();
            }
            match self.answer(asked) {
                Ok(v) => reply = v,
                Err(Stop::Problem(e)) => break Err(e),
            }
            // the creation's own code going wrong fails the case too
            if let Err(e) = self.stopped() {
                break Err(e);
            }
        };
        case.played = self.played;
        case.passed = outcome.is_ok();
        case.problem = outcome.err().map(|e| {
            if e.contains("destructed callback") {
                // a scoped world function held over a hand-over to the game
                format!("{e} (a test action ran in the middle of a call to world or a creature, as in world.spawn(kind, test.player().position): give test actions lines of their own)")
            } else {
                e
            }
        });
        if !case.passed {
            let log = &self.scripts.vms[&self.id].log;
            let from = log_from.min(log.len()).max(log.len().saturating_sub(8));
            case.log = log[from..].to_vec();
        }
        case
    }

    /// Tells the module what the world's like now, for `test.kind`,
    /// `test.creature`, `test.shown` and the rest, which only read it.
    /// Counts the sounds played since it last looked, as the game would
    /// send them to players.
    fn listen(&mut self) {
        let mine = format!("{}/", self.id);
        for (_, p) in std::mem::take(&mut self.scripts.shared.lock().unwrap().sounds) {
            let name = p.name.strip_prefix(&mine).unwrap_or(&p.name).to_string();
            *self.heard.entry(name).or_default() += 1;
        }
        // modes an arena keeps players in, as the host would send them
        {
            let mut sh = self.scripts.shared.lock().unwrap();
            for (pid, kept, _watch) in std::mem::take(&mut sh.arena_modes) {
                if let Some(survival) = kept {
                    sh.pockets.entry(pid).or_default().survival = survival;
                }
            }
        }
        let notes = std::mem::take(&mut self.scripts.shared.lock().unwrap().notes);
        for (who, n) in notes.into_iter().filter(|(_, n)| n.creation == self.id) {
            for p in self.scripts.players.iter().filter(|p| who.is_none_or(|w| w == p.id)) {
                let m = self.sent.entry(p.id).or_default().entry(n.topic.clone()).or_insert((serde_json::Value::Null, 0));
                *m = (n.value.clone(), m.1 + 1);
            }
        }
    }

    fn tell(&mut self) -> mlua::Result<()> {
        self.listen();
        self.scripts.shared.lock().unwrap().saves.note(&self.came, &mut self.saved);
        let players = self.scripts.players.clone();
        let (shown, asked) = {
            let sh = self.scripts.shared.lock().unwrap();
            let mut shown: BTreeMap<u32, BTreeMap<String, String>> = BTreeMap::new();
            // pieces for everyone first, so a player's own replace them
            let mut pieces: Vec<_> = sh.ui.pieces.iter().filter(|((_, c, _), _)| *c == self.id).collect();
            pieces.sort_by_key(|((who, _, _), _)| who.is_some());
            for ((who, _, id), piece) in pieces {
                for p in players.iter().filter(|p| who.is_none_or(|w| w == p.id)) {
                    shown.entry(p.id).or_default().insert(id.clone(), piece.text.clone());
                }
            }
            let asked: Vec<_> = players.iter().filter_map(|p| sh.ui.panels.get(&p.id).and_then(|q| q.front().cloned()).map(|f| (p.id, f))).collect();
            (shown, asked)
        };
        let mut foods: Vec<(u32, (f32, f32))> = vec![];
        {
            let sh = self.scripts.shared.lock().unwrap();
            for ((who, c, _), piece) in sh.ui.pieces.iter().filter(|((_, c, _), _)| *c == self.id) {
                let _ = c;
                for p in players.iter().filter(|p| who.is_none_or(|w| w == p.id)) {
                    if let Some(f) = piece.food {
                        foods.push((p.id, f));
                    }
                }
            }
        }
        let Harness { scripts, herd, id, health, absorb, heard, sent, saved, came, .. } = self;
        let vm = scripts.vms.get_mut(id.as_str()).expect("the creation runs");
        let lua = &vm.lua;
        let h = vm.test_harness.clone();
        h.set("running", true)?;
        let kinds = lua.create_table()?;
        for (name, t) in &vm.kind_tables {
            kinds.set(name.as_str(), t.clone())?;
        }
        h.set("kinds", kinds)?;
        let bodies = lua.create_table()?;
        for b in herd.bodies.values().filter(|b| b.creation == *id) {
            // only creatures the creation has met: making one here would
            // keep its `spawned` from being called
            if let Some(t) = vm.known(b.id) {
                vm.fill(&t, b, &players)?;
                bodies.set(b.id, t)?;
            }
        }
        h.set("bodies", bodies)?;
        let healths = lua.create_table()?;
        // where they are now, in the tables test.player gave
        let people: Table = h.get("people")?;
        for p in &players {
            if let Some(t) = people.get::<Option<Table>>(p.id)? {
                t.raw_set("position", script::vector(p.pos))?;
            }
        }
        for p in &players {
            healths.set(p.id, health.get(&p.id).copied().unwrap_or(20.0))?;
        }
        h.set("health", healths)?;
        let absorbs = lua.create_table()?;
        for p in &players {
            absorbs.set(p.id, absorb.get(&p.id).copied().unwrap_or(0.0))?;
        }
        h.set("absorb", absorbs)?;
        let fs = lua.create_table()?;
        for (pid, (f, s)) in &foods {
            fs.set(*pid, vec![*f, *s])?;
        }
        h.set("foods", fs)?;
        let s = lua.create_table()?;
        for (pid, pieces) in shown {
            s.set(pid, lua.create_table_from(pieces)?)?;
        }
        h.set("shown", s)?;
        let s = lua.create_table()?;
        for p in &players {
            s.set(p.id, scripts.shared.lock().unwrap().stages.of(p.id).to_lua(lua)?)?;
        }
        h.set("stage", s)?;
        let s = lua.create_table()?;
        for (pid, name) in came.iter() {
            if let Some(v) = saved.get(name) {
                s.set(*pid, script::from_json(lua, v)?)?;
            }
        }
        h.set("saved", s)?;
        let a = lua.create_table()?;
        for (pid, panel) in asked {
            let t = lua.create_table()?;
            t.set("title", panel.title)?;
            t.set("text", panel.text)?;
            t.set("choices", panel.choices)?;
            t.set("slots", panel.slots)?;
            t.set("find", panel.find)?;
            let things = lua.create_table()?;
            for (i, (name, count)) in panel.things.iter().enumerate() {
                let one = lua.create_table()?;
                one.set("name", name.as_str())?;
                one.set("count", *count)?;
                one.set("where", panel.places.get(i).cloned().unwrap_or_default())?;
                things.push(one)?;
            }
            t.set("things", things)?;
            a.set(pid, t)?;
        }
        h.set("asked", a)?;
        h.set("heard", lua.create_table_from(heard.iter().map(|(k, v)| (k.as_str(), *v)))?)?;
        let s = lua.create_table()?;
        for (pid, topics) in sent.iter() {
            let t = lua.create_table()?;
            for (topic, (value, times)) in topics {
                // a message with no value still says it was sent
                let m = lua.create_table()?;
                m.set("value", if value.is_null() { Value::Boolean(true) } else { script::from_json(lua, value)? })?;
                m.set("times", *times)?;
                t.set(topic.as_str(), m)?;
            }
            s.set(*pid, t)?;
        }
        h.set("sent", s)
    }

    /// Whether the creation's own code went wrong (a tick, an event).
    fn stopped(&mut self) -> Result<(), String> {
        match self.scripts.vms.get_mut(&self.id).and_then(|vm| vm.error.take()) {
            Some(e) => Err(format!("the creation went wrong: {e}")),
            None => Ok(()),
        }
    }

    /// Players' progress, as a host would open and keep it.
    fn keep_saves(&mut self) {
        let here: Vec<u32> = self.came.iter().map(|p| p.0).filter(|&p| self.scripts.players.iter().any(|q| q.id == p) || self.scripts.leaving(p)).collect();
        self.scripts.shared.lock().unwrap().saves.pretend(&self.came, &here, &mut self.saved, &self.unsaved, &self.away);
    }

    /// World time passing, as the game passes it.
    fn pass(&mut self, secs: f32) {
        let steps = (secs.max(0.0) / STEP).round() as usize;
        for _ in 0..steps {
            creatures::step(&mut self.herd, &self.voxels, STEP, &mut self.rng);
            let people: Vec<Vec3> = self.scripts.players.iter().map(|p| p.pos).collect();
            creatures::doors(&mut self.herd, &mut self.voxels, &people, STEP);
            let began = Instant::now();
            self.scripts.tick(&mut self.voxels, &mut self.herd, STEP);
            let took = began.elapsed();
            self.spent += took;
            self.longest = self.longest.max(took);
            self.keep_saves();
            creatures::separate(&mut self.herd, &self.voxels, &people);
            // what play would send to players' games, done here; and what
            // lay on the ground is picked up at once
            for d in self.scripts.take_loot() {
                self.scripts.give_to(d.player, d.thing, d.count);
            }
            for (pivot, dir, cells, hurt) in self.scripts.take_trunks() {
                self.trunks.fell(pivot, dir, cells, hurt);
            }
            let walkers: Vec<(u32, Vec3)> = self.scripts.players.iter().map(|p| (p.id, p.pos)).collect();
            let landed = self.trunks.step_host(&mut self.voxels, &walkers, STEP);
            self.trunks.news.clear();
            for (pid, amount) in landed.hurt {
                self.scripts.hurt_player(pid, amount);
            }
            self.scripts.mark_fallen(&landed.lying);
            if self.sent_on {
                let sends = std::mem::take(&mut self.scripts.shared.lock().unwrap().sends);
                for (pid, to, _, _) in sends {
                    self.make_land_round(to);
                    if let Some(p) = self.scripts.players.iter_mut().find(|p| p.id == pid) {
                        p.pos = to;
                    }
                }
            }
            let _ = self.scripts.pocket_changes();
            for (pid, points, _) in self.scripts.absorb_changes() {
                let a = self.absorb.entry(pid).or_insert(0.0);
                *a = if points <= 0.0 { 0.0 } else { a.max(points) };
            }
            for (pid, mut d, to) in self.scripts.health_changes() {
                // absorption takes a hurt first, as the player's game does
                if d < 0.0 {
                    let a = self.absorb.entry(pid).or_insert(0.0);
                    let soaked = (-d).min(*a);
                    *a -= soaked;
                    d += soaked;
                }
                let h = self.health.entry(pid).or_insert(20.0);
                *h = if d < 0.0 { (*h + d).max(to.min(*h)) } else { (*h + d).min(20.0) };
                // hurt too badly: the game tells the host where they fell
                // (`player_fell`) and they're whole again (on the hill in
                // play; a test leaves them where they stood)
                if *h <= 0.0 {
                    *h = 20.0;
                    if let Some(p) = self.scripts.players.iter().find(|p| p.id == pid) {
                        let at = p.pos;
                        self.scripts.fell(pid, at);
                    }
                }
            }
            // a player sent somewhere lands there, as their game would
            for (pid, to, _, _) in self.scripts.send_changes() {
                self.make_land_round(to);
                let at = crate::waypoints::landing(&self.voxels, to, true);
                if let Some(p) = self.scripts.players.iter_mut().find(|p| p.id == pid) {
                    p.pos = at;
                }
            }
            let ids: Vec<u32> = self.scripts.players.iter().map(|p| p.id).collect();
            let _ = self.scripts.ui_changes(&ids);
            self.listen();
            let _ = self.scripts.net_changes(&ids);
            let _ = self.scripts.focus_changes();
            for (pid, rate) in self.scripts.healing_changes() {
                self.healing.insert(pid, rate);
            }
            // players heal by themselves, a point every 4 s at the usual rate
            for (pid, h) in self.health.iter_mut().filter(|_| self.regen) {
                if *h < 20.0 {
                    // only where a creation has said how fast (`world.healing`)
                    if let Some(rate) = self.healing.get(pid) {
                        *h = (*h + STEP * rate / 4.0).min(20.0);
                    }
                }
            }
            let health: Vec<(u32, f32)> = self.health.iter().map(|(p, h)| (*p, *h)).collect();
            for (pid, h) in health {
                self.scripts.set_vitals(pid, h);
            }
            let _ = self.scripts.digging_changes();
            let _ = self.scripts.drops_changes();
            let _ = self.scripts.sky_changes();
            let _ = self.scripts.strike_changes();
            // shots wait in the outbox for the next tick to fly them
            let shots = std::mem::take(&mut self.scripts.out.shots);
            self.scripts.out = Default::default();
            self.scripts.out.shots = shots;
            self.played += STEP;
        }
    }

    /// Makes the land round where a player goes, as the game streams it
    /// round players: past the island nothing is there until it's made.
    fn make_land_round(&mut self, at: Vec3) {
        let middle = world::key_of(at.x.floor() as i32, at.z.floor() as i32);
        for dz in -LAND_ROUND..=LAND_ROUND {
            for dx in -LAND_ROUND..=LAND_ROUND {
                self.voxels.ensure(middle + IVec2::new(dx, dz));
            }
        }
    }

    fn player(&self, v: Option<&Value>, op: &str) -> Result<PlayerInfo, Stop> {
        let id = match v {
            Some(Value::Table(t)) => t.get::<Option<u32>>("id").ok().flatten(),
            Some(Value::Integer(i)) => Some(*i as u32),
            Some(Value::Number(n)) => Some(*n as u32),
            _ => None,
        };
        id.and_then(|id| self.scripts.players.iter().find(|p| p.id == id).cloned()).ok_or_else(|| Stop::Problem(format!("test.{op} needs a player from test.player")))
    }

    fn body(&self, v: Option<&Value>, op: &str) -> Result<u64, Stop> {
        let id = match v {
            Some(Value::Table(t)) => t.get::<Option<u64>>("id").ok().flatten(),
            Some(Value::Integer(i)) => Some(*i as u64),
            Some(Value::Number(n)) => Some(*n as u64),
            _ => None,
        };
        id.filter(|id| self.herd.bodies.contains_key(id)).ok_or_else(|| Stop::Problem(format!("test.{op} needs one of the creation's creatures, by its id")))
    }

    fn at(v: Option<&Value>, op: &str) -> Result<IVec3, Stop> {
        v.and_then(script::vec_of).map(|p| p.floor().as_ivec3()).ok_or_else(|| Stop::Problem(format!("test.{op} needs a position")))
    }

    fn lua(&self) -> &mlua::Lua {
        &self.scripts.vms[&self.id].lua
    }

    /// Does what a case asked, and says what to hand back to it.
    fn answer(&mut self, asked: MultiValue) -> Result<MultiValue, Stop> {
        let a: Vec<Value> = asked.into_iter().collect();
        let op = a.first().and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
        let arg = |i: usize| a.get(i);
        let fail = |e: mlua::Error| Stop::Problem(e.to_string());
        let nothing = Ok(MultiValue::new());
        let one = |v: Value| Ok(MultiValue::from_vec(vec![v]));
        match op.as_str() {
            "wait" => {
                let secs = match arg(1) {
                    Some(Value::Integer(i)) => *i as f32,
                    Some(Value::Number(n)) => *n as f32,
                    _ => return Err(Stop::Problem("test.wait needs a number of seconds".into())),
                };
                self.pass(secs);
                nothing
            }
            "player" => {
                let n = self.came.len() as u32;
                let name = arg(1).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_else(|| format!("Tester {}", n + 1));
                let opts = match arg(2) {
                    Some(Value::Table(t)) => Some(t.clone()),
                    _ => None,
                };
                let at = opts.as_ref().and_then(|o| o.get::<Value>("at").ok()).and_then(|v| script::vec_of(&v)).unwrap_or_else(|| {
                    let g = crate::world::GREEN;
                    Vec3::new(g.x, self.voxels.top(g.x as i32, g.z as i32) as f32 + 1.0, g.z)
                });
                self.make_land_round(at);
                // what they come with from before (`saved`), or false for a
                // player nothing can be kept for
                match opts.as_ref().and_then(|o| o.get::<Value>("saved").ok()) {
                    Some(Value::Boolean(false)) => {
                        self.unsaved.insert(name.clone());
                    }
                    Some(v @ Value::Table(_)) => {
                        let j = script::to_json(&v, 0).filter(|j| j.is_object()).ok_or_else(|| Stop::Problem("test.player: saved is a table of what saves.set would keep, by key".into()))?;
                        self.saved.insert(name.clone(), j);
                    }
                    _ => {}
                }
                // how long they've been gone, for `saves.away`
                if let Some(secs) = opts.as_ref().and_then(|o| o.get::<Option<f64>>("away").ok().flatten()) {
                    self.away.insert(name.clone(), secs.max(0.0) as u64);
                } else {
                    self.away.remove(&name);
                }
                // what they have in it for good already
                let owns: Vec<String> = opts.as_ref().and_then(|o| o.get::<Option<Vec<String>>>("owns").ok().flatten()).unwrap_or_default();
                if let Some(id) = owns.iter().find(|id| !self.offers.contains(id)) {
                    return Err(Stop::Problem(format!("test.player: there's no [products.{id}] in potluck.toml")));
                }
                for id in &owns {
                    self.scripts.shared.lock().unwrap().shop.got(&self.id, FIRST_PLAYER + n, id);
                }
                let survival = opts.as_ref().and_then(|o| o.get::<Option<bool>>("survival").ok().flatten()).unwrap_or(false);
                // what they carry, put in their pockets as the game would
                let mut pockets = crate::items::Slots::default();
                if let Some(Ok(carry)) = opts.as_ref().map(|o| o.get::<Option<Table>>("carrying")) {
                    for (thing, count) in carry.into_iter().flat_map(|t| t.pairs::<String, u32>().flatten().collect::<Vec<_>>()) {
                        let t = crate::items::by_name(&thing).ok_or_else(|| Stop::Problem(format!("test.player: there's nothing called \"{thing}\" to carry")))?;
                        pockets.give(t, count);
                    }
                }
                let p = PlayerInfo { id: FIRST_PLAYER + n, name, pos: at };
                self.scripts.players.push(p.clone());
                self.came.push((p.id, p.name.clone()));
                self.scripts.set_pockets(p.id, survival, &pockets.filled(), 0, None);
                // known by name at once, for their XP and charms
                self.scripts.shared.lock().unwrap().names.insert(p.id, p.name.clone());
                self.health.insert(p.id, 20.0);
                one(Value::Table(script::player_table(self.lua(), &p).map_err(fail)?))
            }
            "leave" => {
                let p = self.player(arg(1), "leave")?;
                self.scripts.players.retain(|q| q.id != p.id);
                self.health.remove(&p.id);
                nothing
            }
            "move" => {
                let p = self.player(arg(1), "move")?;
                let to = arg(2).and_then(script::vec_of).ok_or_else(|| Stop::Problem("test.move needs a position".into()))?;
                let moved = PlayerInfo { pos: to, ..p };
                self.make_land_round(to);
                if let Some(q) = self.scripts.players.iter_mut().find(|q| q.id == moved.id) {
                    *q = moved.clone();
                }
                // the table the case holds moves too
                if let Some(Value::Table(t)) = arg(1) {
                    t.set("position", script::vector(to)).map_err(fail)?;
                }
                one(Value::Table(script::player_table(self.lua(), &moved).map_err(fail)?))
            }
            "place" | "dig" | "use_block" => {
                let p = self.player(arg(1), &op)?;
                let at = Self::at(arg(2), &op)?;
                let old = self.voxels.at(at);
                match op.as_str() {
                    "place" => {
                        let name = arg(3).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                        if crate::items::by_name(&name).is_some_and(crate::items::is_item) {
                            return Err(Stop::Problem(format!("test.place: {name} is something to hold, not to put down")));
                        }
                        let b = blocks::by_name(&name).ok_or_else(|| Stop::Problem(format!("test.place: there's no block called \"{name}\"")))?;
                        // an arena's areas say what players may change (test 0.15)
                        if self.voxels.arena.may(p.id, at, old, b).is_err() {
                            return one(Value::Boolean(false));
                        }
                        // a survival player puts down what they carry
                        {
                            let mut sh = self.scripts.shared.lock().unwrap();
                            let pockets = sh.pockets.entry(p.id).or_default();
                            if pockets.survival && !pockets.slots.take(crate::items::of_block(b), 1) {
                                return Err(Stop::Problem(format!("test.place: {} isn't carrying any {name}", p.name)));
                            }
                        }
                        // a block that turns faces the way it's told (test 0.5), or north
                        let q = match arg(4).and_then(|v| v.as_string().map(|s| s.to_string_lossy())) {
                            Some(f) => blocks::QUARTERS.iter().position(|q| *q == f.as_str()).ok_or_else(|| Stop::Problem(format!("test.place: facing is one of {}", blocks::QUARTERS.join(", "))))? as u8,
                            None => 0,
                        };
                        let b = blocks::turned(b, q);
                        self.voxels.set(at, b);
                        self.scripts.player_block(p.id, at, old, b);
                    }
                    "dig" => {
                        if self.voxels.arena.may(p.id, at, old, blocks::AIR).is_err() {
                            return one(Value::Boolean(false));
                        }
                        if old != blocks::AIR {
                            // a survival player breaks it with what's in hand, as
                            // the game does: not at all if it needs better, and
                            // getting what creations say it gives
                            let rules = self.scripts.rules();
                            let mut sh = self.scripts.shared.lock().unwrap();
                            let held = sh.held.get(&p.id).copied().unwrap_or(0);
                            let pockets = sh.pockets.entry(p.id).or_default();
                            if pockets.survival {
                                if !rules.can_break(held, old) {
                                    return one(Value::Boolean(false));
                                }
                                let roll = crate::noise::hash2(at.x ^ at.y.wrapping_mul(7919), at.z, self.played as i32);
                                if let Some((t, n)) = rules.gives(old, roll) {
                                    pockets.slots.give(t, n);
                                }
                            }
                        }
                        self.voxels.set(at, blocks::AIR);
                        self.scripts.player_block(p.id, at, old, blocks::AIR);
                        self.pass(0.1);
                        return one(Value::Boolean(true));
                    }
                    _ => self.scripts.use_block(p.id, at, old),
                }
                // the creation hears it on the next tick, as in play
                self.pass(0.1);
                nothing
            }
            "sow" => {
                // Place on a block with the seed in hand (test 0.14)
                let p = self.player(arg(1), "sow")?;
                let at = Self::at(arg(2), "sow")?;
                self.scripts.sow(p.id, at);
                self.pass(0.1);
                nothing
            }
            "use_item" => {
                // Interact on nothing in reach, looking `aim` (north if not said)
                let p = self.player(arg(1), "use_item")?;
                let aim = arg(2).and_then(script::vec_of).unwrap_or(Vec3::NEG_Z);
                self.scripts.use_item(p.id, aim);
                self.pass(0.1);
                nothing
            }
            "event" => {
                let event = arg(1).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                let op = if event == "used" { "use" } else { "hit" };
                let p = self.player(arg(2), op)?;
                let b = self.body(arg(3), op)?;
                self.scripts.event(&mut self.voxels, &mut self.herd, b, &event, &p);
                // what it dropped is picked up at once
                for d in self.scripts.take_loot() {
                    self.scripts.give_to(d.player, d.thing, d.count);
                }
                nothing
            }
            "ride" => {
                let p = self.player(arg(1), "ride")?;
                let b = self.body(arg(2), "ride")?;
                if !self.herd.bodies[&b].rideable {
                    return Err(Stop::Problem("test.ride: that creature can't be ridden".into()));
                }
                for o in self.herd.bodies.values_mut().filter(|o| o.rider == Some(p.id)) {
                    o.rider = None;
                }
                self.herd.bodies.get_mut(&b).unwrap().rider = Some(p.id);
                self.scripts.event(&mut self.voxels, &mut self.herd, b, "ridden", &p);
                nothing
            }
            "regen" => {
                self.regen = matches!(arg(1), Some(Value::Boolean(true)));
                nothing
            }
            "exert" => {
                let p = self.player(arg(1), "exert")?;
                let n = match arg(2) {
                    Some(Value::Integer(i)) => *i as f32,
                    Some(Value::Number(n)) => *n as f32,
                    _ => return Err(Stop::Problem("test.exert needs a player and a number".into())),
                };
                self.scripts.add_effort(p.id, n);
                nothing
            }
            "hold" => {
                let p = self.player(arg(1), "hold")?;
                let b = match arg(2).and_then(|v| v.as_string().map(|s| s.to_string_lossy())) {
                    None => 0,
                    Some(name) => crate::items::by_name(&name).ok_or_else(|| Stop::Problem(format!("test.hold: there's nothing called \"{name}\"")))?,
                };
                self.scripts.set_held(p.id, b);
                nothing
            }
            "daytime" => {
                let t = match arg(1) {
                    Some(Value::Integer(i)) => *i as f64,
                    Some(Value::Number(n)) => *n,
                    _ => f64::NAN,
                };
                if !t.is_finite() || !(0.0..=1.0).contains(&t) {
                    return Err(Stop::Problem("test.daytime needs a time of day from 0 to 1 (0 midnight, 0.5 noon)".into()));
                }
                self.scripts.set_day(t as f32);
                nothing
            }
            "command" => {
                // heard as `command` on the next tick, as the game passes it on
                let p = self.player(arg(1), "command")?;
                let name = arg(2).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                self.scripts.command(p.id, &name);
                self.pass(0.1);
                nothing
            }
            "hit_player" => {
                // heard as `player_hit` on the next tick, as the game passes it on
                let p = self.player(arg(1), "hit")?;
                let q = self.player(arg(2), "hit")?;
                self.scripts.player_hit(p.id, q.id);
                self.pass(0.1);
                nothing
            }
            "rule" => {
                let name = arg(1).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                let mut rules = self.scripts.world_rules();
                if rules.get(&name).is_none() {
                    return Err(Stop::Problem(format!("test.rule: \"{name}\" isn't a rule ({})", script::WorldRules::NAMES.join(", "))));
                }
                let on = arg(2).and_then(|v| v.as_boolean()).ok_or_else(|| Stop::Problem("test.rule: say true or false".into()))?;
                if rules.get(&name) != Some(on) {
                    rules.flip(&name);
                }
                self.scripts.set_rules(rules);
                nothing
            }
            "holiday" => {
                let name = arg(1).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                if !name.is_empty() && !potluck_catalog::theme(&name).is_some_and(|t| t.1 == potluck_catalog::Sort::Holiday) {
                    return Err(Stop::Problem(format!("test.holiday: \"{name}\" isn't a holiday (christmas, halloween and the others in the list of themes)")));
                }
                self.scripts.set_holiday(Some(name));
                nothing
            }
            "danger" => {
                let level = arg(1).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                let d = script::Danger::parse(&level).ok_or_else(|| Stop::Problem(format!("test.danger: \"{level}\" isn't a danger (peaceful, gentle, normal or hard)")))?;
                self.scripts.set_danger(d);
                nothing
            }
            "sharing" => {
                let on = arg(1).and_then(|v| v.as_boolean()).unwrap_or(false);
                self.scripts.set_sharing(on);
                nothing
            }
            "offered" => {
                let p = self.player(arg(1), "offered")?.id;
                for (pid, _, product) in self.scripts.shared.lock().unwrap().shop.take_offers() {
                    self.offered.insert(pid, product);
                }
                match self.offered.remove(&p) {
                    Some(id) => one(Value::String(self.lua().create_string(id).map_err(fail)?)),
                    None => one(Value::Nil),
                }
            }
            "get" | "owns" => {
                let p = self.player(arg(1), &op)?.id;
                let id = arg(2).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                let mut sh = self.scripts.shared.lock().unwrap();
                if op == "owns" {
                    return one(Value::Boolean(sh.shop.owns(&self.id, p, &id)));
                }
                if !self.offers.contains(&id) {
                    return Err(Stop::Problem(format!("test.get: there's no [products.{id}] in potluck.toml")));
                }
                sh.shop.got(&self.id, p, &id);
                nothing
            }
            "carrying" => {
                let p = self.player(arg(1), "carrying")?;
                let carrying = self.scripts.carrying(p.id);
                one(Value::Boolean(carrying))
            }
            "get_off" => {
                let p = self.player(arg(1), "get_off")?;
                for o in self.herd.bodies.values_mut().filter(|o| o.rider == Some(p.id)) {
                    o.rider = None;
                }
                nothing
            }
            "press" => {
                let p = self.player(arg(1), "press")?;
                let action = arg(2).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                let known = self.scripts.vms[&self.id].actions.contains_key(&action);
                if !known {
                    return Err(Stop::Problem(format!("test.press: this creation has no action called \"{action}\" in its potluck.toml")));
                }
                let down = matches!(arg(3), Some(Value::Boolean(true)));
                self.scripts.press(p.id, &self.id.clone(), &action, down);
                self.pass(0.1);
                nothing
            }
            "answer" => {
                let p = self.player(arg(1), "answer")?;
                let choice = match arg(2) {
                    Some(Value::Integer(i)) if *i >= 1 => Some(*i as u32 - 1),
                    Some(Value::Number(n)) if *n >= 1.0 => Some(*n as u32 - 1),
                    _ => None,
                };
                let ask = self.scripts.shared.lock().unwrap().ui.panels.get(&p.id).and_then(|q| q.front().map(|f| f.ask));
                let ask = ask.ok_or_else(|| Stop::Problem("test.answer: nobody has asked that player anything".into()))?;
                self.scripts.answer(p.id, ask, choice);
                self.pass(0.1);
                nothing
            }
            "from_half" => {
                let p = self.player(arg(1), "from_half")?;
                let topic = arg(2).and_then(|v| v.as_string().map(|s| s.to_string_lossy())).unwrap_or_default();
                let value = match script::note_of(&topic, arg(3).unwrap_or(&Value::Nil)) {
                    Ok(v) => v,
                    Err(mlua::Error::RuntimeError(e)) => return Err(Stop::Problem(format!("test.from_half: {e}"))),
                    Err(e) => return Err(fail(e)),
                };
                self.scripts.hear(p.id, Note { creation: self.id.clone(), topic, value });
                self.pass(0.1);
                nothing
            }
            other => Err(Stop::Problem(format!("@potluck/test can't {other}"))),
        }
    }
}
