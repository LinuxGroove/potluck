//! `--autoplay=GAME`: a real game window that plays a mini game by itself, by
//! feeding the same `Controls` a person would, so rounds can be tested and
//! filmed with no people in them. Every one of the six mini games has a
//! player (Bed Wars, Sky Wars, Build Battle, Zone Rush, Wrangle Wars,
//! Trapsmith).
//!
//! It reads the map from what its game knows (blocks by name, creatures by
//! kind, other players), never from constants, and plays *goals*: data that
//! can be given at the start (`--goals=`), added while it runs
//! (`--control=FILE`, see `goal`), or left to the game's own plan when
//! there are none. When a move gets nowhere it unsticks itself (jump, dig,
//! plan again) and, failing that, says so and gives the goal up.
//!
//! Options: `--name=`, `--join=ws://host:port`, `--world=ID` (when the world
//! isn't named for the game), `--goals=JSON`, `--control=FILE`,
//! `--groups=a,b`, `--fps=N` (a lower frame rate, so a dozen clients fit on
//! one machine), `--record=FILE.mp4`. docs/autoplay.md has the rest.

mod course;
mod exec;
mod games;
pub mod goal;
mod nav;
mod record;
mod sense;
mod skills;
mod wrangle;

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;

use crate::creatures::Herd;
use crate::input::Controls;
use crate::items;
use crate::net::Net;
use crate::player::Me;
use crate::settings::Settings;
use crate::ui::{Act, Acts, Focus, Screen};
use crate::world::Voxels;
use goal::{Command, Goal, Mode};
use skills::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Game {
    BedWars,
    SkyWars,
    BuildBattle,
    ZoneRush,
    Wrangle,
    Trapsmith,
}

impl Game {
    pub fn parse(s: &str) -> Option<Game> {
        Some(match s.to_ascii_lowercase().replace(['-', '_'], "").as_str() {
            "bedwars" => Game::BedWars,
            "skywars" => Game::SkyWars,
            "buildbattle" => Game::BuildBattle,
            "zonerush" => Game::ZoneRush,
            "wrangle" | "wranglewars" => Game::Wrangle,
            "trapsmith" => Game::Trapsmith,
            _ => return None,
        })
    }

    /// The world a server names for it by default.
    pub fn world(self) -> &'static str {
        match self {
            Game::BedWars => "bedwars",
            Game::SkyWars => "skywars",
            Game::BuildBattle => "buildbattle",
            Game::ZoneRush => "zonerush",
            Game::Wrangle => "wrangle",
            Game::Trapsmith => "trapsmith",
        }
    }
}

/// What a frame of a goal came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Running,
    Done,
    Failed(String),
}

/// What the player can see this frame.
pub struct Ctx<'a> {
    pub me: &'a Me,
    pub v: &'a Voxels,
    pub net: &'a Net,
    pub herd: &'a Herd,
}

/// What the map has told this player, once, from the blocks.
#[derive(Default)]
pub struct Learned {
    pub own_bed: Option<String>,
    pub forge: Option<Vec3>,
    /// The zone's middle and half its width (Zone Rush).
    pub zone: Option<(Vec3, f32)>,
    /// Where the team's own pen is: its middle and corners (Wrangle Wars).
    pub pen: Option<(Vec3, IVec3, IVec3)>,
    /// Nobody to take turns with: hold the zone for good.
    pub alone: bool,
    /// Seconds spent waiting for the map's blocks to arrive after a start.
    pub waited: u32,
}

/// What the goal being done has got to so far.
#[derive(Default)]
pub struct Scratch {
    pub phase: u32,
    pub uses: u32,
    pub tried: u32,
    pub t0: f32,
    pub lost: f32,
    pub crate_since: f32,
    pub body: Option<u64>,
    pub cell: Option<IVec3>,
    pub bed: Option<(String, IVec3)>,
    pub skip: Vec<IVec3>,
}

/// Shopping in progress.
#[derive(Default)]
pub struct Shop {
    pub wants: Vec<String>,
    pub have: HashMap<String, u32>,
    pub visits: u32,
    pub bought: u32,
}

/// Watching for a move that gets nowhere.
#[derive(Default)]
pub struct Stuck {
    pub from: Vec3,
    pub window: f32,
    pub intent: f32,
    pub level: u32,
    /// Seconds of unsticking left, and which way to shuffle.
    pub until: f32,
    pub side: f32,
    pub dig: bool,
}

struct Control {
    path: String,
    offset: usize,
    every: f32,
}

#[derive(Resource)]
pub struct Auto {
    pub game: Game,
    pub name: String,
    groups: Vec<String>,
    control: Option<Control>,
    queue: VecDeque<Goal>,
    active: Option<Goal>,
    /// Play the game's own plan when nothing is queued.
    pub auto: bool,
    /// Seconds in the current goal, and in the round.
    pub since: f32,
    pub round_t: f32,
    /// Where this player stood when the round (or the last teleport) put them.
    pub spawn: Vec3,
    /// How many times the round has put them somewhere (1 at the start).
    pub arrivals: u32,
    /// The game's own plan's place in itself.
    pub stage: u32,
    /// Where this player stood last frame (a jump means they were sent).
    last: Vec3,
    started: bool,
    pub map: Learned,
    pub g: Scratch,
    pub shop: Shop,
    stuck: Stuck,
    /// A route being walked: its legs, which one, how old it is, and where it goes.
    pub route: Vec<nav::Leg>,
    pub route_at: usize,
    pub route_age: f32,
    pub route_to: Vec3,
    pub route_arrived: bool,
    /// Bridging: which way, and when the last block went down.
    pub axis: IVec3,
    pub placed: f32,
    pub interacted: f32,
    answered: f32,
    pub swung: f32,
    /// Blocks to put down, and the block each wants by name (if any).
    pub cells: Vec<IVec3>,
    pub cell_names: HashMap<IVec3, String>,
    /// Things to put in the hotbar (creative games hand out blocks).
    pub give: Vec<&'static str>,
    /// Build Battle: flying round the plots, rating them.
    judge: bool,
    seen: Vec3,
    pub seed: u32,
    status_t: f32,
}

impl Auto {
    fn new(game: Game, name: String, seed: u32) -> Auto {
        Auto {
            game,
            name,
            groups: vec![],
            control: None,
            queue: VecDeque::new(),
            active: None,
            auto: true,
            since: 0.0,
            round_t: 0.0,
            spawn: Vec3::ZERO,
            arrivals: 0,
            stage: 0,
            last: Vec3::ZERO,
            started: false,
            map: Learned::default(),
            g: Scratch::default(),
            shop: Shop::default(),
            stuck: Stuck::default(),
            route: vec![],
            route_at: 0,
            route_age: 9.0,
            route_to: Vec3::splat(f32::MAX),
            route_arrived: false,
            axis: IVec3::ZERO,
            placed: 0.0,
            interacted: 0.0,
            answered: 0.0,
            swung: 0.0,
            cells: vec![],
            cell_names: HashMap::new(),
            give: vec![],
            judge: false,
            seen: Vec3::ZERO,
            seed,
            status_t: 0.0,
        }
    }

    #[cfg(test)]
    pub fn for_test() -> Auto {
        Auto::new(Game::BedWars, "Tester".into(), 7)
    }

    /// Starts over for a round, or after being put somewhere new.
    fn arrive(&mut self, at: Vec3, first: bool) {
        self.spawn = at;
        self.arrivals = if first { 1 } else { self.arrivals + 1 };
        self.queue.clear();
        self.active = None;
        self.stage = 0;
        self.since = 0.0;
        self.g = Scratch::default();
        self.route.clear();
        self.route_age = 9.0;
        self.axis = IVec3::ZERO;
        self.cells.clear();
        self.stuck = Stuck::default();
        self.map.waited = 0;
        if first {
            self.round_t = 0.0;
            self.map = Learned::default();
            self.judge = false;
        }
    }

    fn start(&mut self, goal: Goal) {
        info!("autoplay[{}]: {}", self.name, describe(&goal));
        self.active = Some(goal);
        self.since = 0.0;
        self.g = Scratch::default();
        self.route.clear();
        self.route_age = 9.0;
        self.axis = IVec3::ZERO;
        self.stuck.level = 0;
    }

    /// Takes an instruction, if it's for this player.
    fn tell(&mut self, cmd: Command) {
        if !cmd.for_me(&self.name, &self.groups) {
            return;
        }
        match cmd.mode {
            Mode::Now => {
                self.queue.clear();
                self.active = None;
                self.auto = false;
                if cmd.goal == Goal::Auto {
                    self.auto = true;
                    self.stage = 0;
                } else {
                    self.queue.push_back(cmd.goal);
                }
            }
            Mode::Queue => {
                self.auto = false;
                self.queue.push_back(cmd.goal);
            }
        }
    }
}

fn describe(g: &Goal) -> String {
    format!("{g:?}")
}

/// New instructions from the control file, one JSON object a line.
fn read_control(a: &mut Auto, dt: f32) {
    let Some(ctl) = a.control.as_mut() else { return };
    ctl.every += dt;
    if ctl.every < 0.5 {
        return;
    }
    ctl.every = 0.0;
    let Ok(bytes) = std::fs::read(&ctl.path) else { return };
    if bytes.len() < ctl.offset {
        ctl.offset = 0;
    }
    let Some(end) = bytes[ctl.offset..].iter().rposition(|&b| b == b'\n') else { return };
    let text = String::from_utf8_lossy(&bytes[ctl.offset..ctl.offset + end]).to_string();
    ctl.offset += end + 1;
    let name = a.name.clone();
    for line in text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
        match Command::parse(line) {
            Ok(cmd) => a.tell(cmd),
            // said loudly, by everyone who reads it
            Err(why) => warn!("autoplay[{name}]: can't use the instruction {line:?}: {why}"),
        }
    }
}

pub struct Options {
    pub goals: Option<String>,
    pub control: Option<String>,
    pub groups: Vec<String>,
    pub world: Option<String>,
    pub fps: Option<f32>,
}

pub fn add(app: &mut App, game: &str, name: String, record: Option<String>, opts: Options) {
    if let Some(f) = record {
        record::start_recording(app, f, 30);
    }
    let game = Game::parse(game).unwrap_or_else(|| {
        warn!("autoplay: don't know a game called {game:?}: bedwars, skywars, buildbattle, zonerush, wrangle or trapsmith; playing Build Battle");
        Game::BuildBattle
    });
    let seed = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let mut auto = Auto::new(game, name.clone(), seed);
    auto.groups = opts.groups;
    auto.control = opts.control.map(|path| {
        // only what's written from now on is for this player
        let offset = std::fs::metadata(&path).map(|m| m.len() as usize).unwrap_or(0);
        Control { path, offset, every: 0.0 }
    });
    if let Some(text) = opts.goals {
        match goal::parse_list(&text) {
            Ok(list) => {
                auto.auto = false;
                auto.queue.extend(list);
            }
            Err(why) => error!("autoplay[{name}]: can't use --goals: {why}"),
        }
    }
    app.insert_resource(auto);
    let world = opts.world.unwrap_or_else(|| game.world().to_string());
    app.add_systems(Startup, move |mut settings: ResMut<Settings>, mut net: ResMut<Net>| {
        settings.name = name.clone();
        settings.age_asked = true;
        net.going = Some((world.clone(), None));
    });
    // a window behind the others still plays; a low frame rate lets many share a machine
    let rate = opts.fps.or_else(|| std::env::var("POTLUCK_FPS").ok().and_then(|v| v.parse().ok())).filter(|f| *f >= 1.0);
    app.insert_resource(match rate {
        Some(f) => {
            let wait = bevy::winit::UpdateMode::reactive_low_power(std::time::Duration::from_secs_f32(1.0 / f));
            bevy::winit::WinitSettings { focused_mode: wait, unfocused_mode: wait }
        }
        None => bevy::winit::WinitSettings::continuous(),
    });
    app.add_systems(Update, drive.after(crate::input::read).before(crate::ui::menu_input));
}

#[allow(clippy::too_many_arguments)]
fn drive(time: Res<Time>, mut a: ResMut<Auto>, mut c: ResMut<Controls>, mut me: ResMut<Me>, focus: Res<Focus>, mut acts: ResMut<Acts>, voxels: Res<Voxels>, net: Res<Net>, herd: Res<Herd>) {
    let dt = time.delta_secs().min(0.1);
    let a = &mut *a;
    a.since += time.delta_secs().min(1.0);
    a.round_t += dt;
    a.placed += dt;
    a.interacted += dt;
    a.answered += dt;
    a.swung += dt;
    a.status_t += dt;
    read_control(a, dt);

    // hotbar things a goal asked for (creative games hand out blocks)
    if !a.give.is_empty() && a.started {
        let names = std::mem::take(&mut a.give);
        for (slot, n) in (1..).zip(names.iter()) {
            if let Some(thing) = items::by_name(n) {
                if !(0..items::HOTBAR).any(|i| me.pockets.0[i].thing == thing && !me.pockets.0[i].empty()) {
                    me.pockets.0[slot] = items::Slot { thing, count: 64 };
                }
            }
        }
    }
    // Build Battle starts creative with an empty hotbar: take some blocks as the block picker would
    if a.game == Game::BuildBattle && a.started && !(0..items::HOTBAR).any(|i| me.pockets.0[i].thing != 0 && !me.pockets.0[i].empty()) {
        let names = ["Stone bricks", "Cobblestone", "Planks", "Glass", "Red wool", "Orange wool", "Yellow wool"];
        for (i, slot) in (0..names.len()).zip(1..) {
            if let Some(thing) = items::by_name(names[(a.seed as usize + i) % names.len()]) {
                me.pockets.0[slot] = items::Slot { thing, count: 64 };
            }
        }
    }
    // while judging, stay up in the air as a player who flies would
    if a.game == Game::BuildBattle && a.started && me.pos.y < 100.0 && me.pos.distance(a.seen) > 12.0 && a.seen != Vec3::ZERO {
        info!("autoplay[{}]: judging", a.name);
        a.judge = true;
    }
    a.seen = me.pos;
    let rating = focus.panel.as_ref().is_some_and(|p| p.title == "Rate this build");
    if a.game == Game::BuildBattle && (rating || a.started && me.pos.y < 60.0) {
        a.judge = true;
    }
    if a.judge {
        me.flying = true;
        if me.pos.y >= 85.0 {
            me.vel = Vec3::ZERO;
        }
    }
    let me = &*me;

    // the creation's questions
    if focus.screen == Screen::Panel {
        if let Some(p) = &focus.panel {
            if a.answered > 0.7 {
                a.answered = 0.0;
                let pick = exec::answer(a, p);
                acts.0.push(Act::Answer(pick));
            }
        }
        return;
    }
    if !focus.playing() {
        // a window without the keyboard pauses; this one plays on
        if focus.screen == Screen::Pause && a.answered > 0.5 {
            a.answered = 0.0;
            acts.0.push(Act::Resume);
        }
        return;
    }

    // in the waiting room (a glass room high over every map), or in the round
    let moved = a.last != Vec3::ZERO && me.pos.distance(a.last) > 12.0;
    a.last = me.pos;
    if me.pos.y > 100.0 {
        a.started = false;
        a.judge = false;
        a.queue.clear();
        a.active = None;
        c.look.x = 0.01;
        return;
    }
    if a.judge {
        // carried to in front of each plot: look back at it
        if me.pos.y < 85.0 {
            c.jump = true;
        }
        face(me, &mut c, Vec3::new(me.pos.x, 72.0, me.pos.z - 14.0), dt);
        return;
    }
    if !a.started {
        a.started = true;
        // goals told at the start (--goals=) wait for the round
        let told: Vec<Goal> = if a.auto { vec![] } else { a.queue.iter().cloned().collect() };
        a.arrive(me.pos, true);
        a.queue.extend(told);
    } else if moved {
        info!("autoplay[{}]: sent to {:.0}", a.name, me.pos);
        let told: Vec<Goal> = if a.auto { vec![] } else { a.queue.iter().cloned().collect() };
        a.arrive(me.pos, false);
        a.queue.extend(told);
    }
    let cx = Ctx { me, v: &voxels, net: &net, herd: &herd };
    games::learn(a, &cx);
    a.map.alone = sense::players(&net).iter().all(|(_, p)| p.y < 40.0);

    if a.stuck.until > 0.0 {
        a.stuck.until -= dt;
        unstick(a, &cx, &mut c, dt);
        return;
    }

    // what to do now
    if a.active.is_none() {
        let goal = match a.queue.pop_front() {
            Some(g) => g,
            None if a.auto => {
                let more = games::next(a, &cx);
                a.queue.extend(more);
                a.queue.pop_front().unwrap_or(Goal::Idle)
            }
            None => Goal::Idle,
        };
        a.start(goal);
    }
    let goal = a.active.clone().unwrap_or(Goal::Idle);
    let status = exec::run(a, &goal, &cx, &mut c, dt);
    match status {
        Status::Running => {}
        Status::Done => {
            info!("autoplay[{}]: done: {}", a.name, describe(&goal));
            a.active = None;
        }
        Status::Failed(why) => {
            warn!("autoplay[{}]: couldn't {}: {why}", a.name, describe(&goal));
            a.active = None;
            // the game's own plan carries on with its next goal; told goals wait for new orders
            if !a.auto {
                a.queue.clear();
            }
        }
    }
    watch_for_stuck(a, &cx, &c, dt);
    if a.status_t > 10.0 {
        a.status_t = 0.0;
        info!("autoplay[{}]: at {:.0}, {}", a.name, me.pos, a.active.as_ref().map(describe).unwrap_or_else(|| "between goals".into()));
    }
}

/// A move that's meant to go somewhere but hasn't moved: shuffle and jump,
/// then dig what's in the way, then plan again, then give the goal up.
fn watch_for_stuck(a: &mut Auto, cx: &Ctx, c: &Controls, dt: f32) {
    let s = &mut a.stuck;
    s.window += dt;
    if c.mv.length() > 0.1 {
        s.intent += dt;
    }
    if s.window < 3.0 {
        return;
    }
    let stuck = s.intent > 2.0 && cx.me.pos.distance(s.from) < 0.8;
    s.window = 0.0;
    s.intent = 0.0;
    s.from = cx.me.pos;
    if !stuck {
        s.level = 0;
        return;
    }
    s.level += 1;
    s.side = if (a.round_t as i32 + s.level as i32) % 2 == 0 { 1.0 } else { -1.0 };
    let what = a.active.as_ref().map(describe).unwrap_or_default();
    warn!("autoplay[{}]: stuck at {:.1} (try {}) on {what}", a.name, cx.me.pos, s.level);
    match s.level {
        1 => s.until = 0.8,
        2 => {
            s.until = 2.5;
            s.dig = true;
        }
        3 => {
            a.route.clear();
            a.route_age = 9.0;
            s.until = 0.8;
        }
        _ => {
            warn!("autoplay[{}]: giving up on {what}", a.name);
            a.active = None;
            s.level = 0;
            if !a.auto {
                a.queue.clear();
            }
        }
    }
}

/// What it does while it's getting itself free.
fn unstick(a: &mut Auto, cx: &Ctx, c: &mut Controls, dt: f32) {
    let me = cx.me;
    if a.stuck.dig {
        // the way ahead is blocked: dig it, at feet and head
        let ahead = cell(me.pos + Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos()));
        let at = if nav::solid(cx.v, ahead + IVec3::Y) { ahead + IVec3::Y } else { ahead };
        if nav::solid(cx.v, at) {
            let _ = face(me, c, at.as_vec3() + Vec3::splat(0.5), dt);
            c.break_held = true;
        }
        if a.stuck.until <= 0.0 {
            a.stuck.dig = false;
        }
        return;
    }
    c.jump = true;
    c.jump_pressed = me.on_ground;
    c.mv = Vec2::new(a.stuck.side * 0.8, 0.6);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_known_by_their_names() {
        assert_eq!(Game::parse("bedwars"), Some(Game::BedWars));
        assert_eq!(Game::parse("Zone-Rush"), Some(Game::ZoneRush));
        assert_eq!(Game::parse("wrangle_wars"), Some(Game::Wrangle));
        assert_eq!(Game::parse("trapsmith"), Some(Game::Trapsmith));
        assert_eq!(Game::parse("chess"), None);
    }

    #[test]
    fn instructions_change_what_a_player_does() {
        let mut a = Auto::for_test();
        a.queue.push_back(Goal::Loot);
        let say = |s: &str| Command::parse(s).unwrap();
        // not for this player: nothing changes
        a.tell(say(r#"{"to":"Someone else","goal":"idle"}"#));
        assert_eq!(a.queue.len(), 1);
        assert!(a.auto);
        // now: drops what it had
        a.tell(say(r#"{"to":"tester","goal":"hunt","player":"Bo"}"#));
        assert_eq!(a.queue, VecDeque::from([Goal::Hunt { player: Some("Bo".into()) }]));
        assert!(!a.auto, "told goals aren't mixed with the game's plan");
        // queue: after it
        a.tell(say(r#"{"mode":"queue","goal":"wait","seconds":2}"#));
        assert_eq!(a.queue.len(), 2);
        // auto: back to the game's own plan
        a.tell(say(r#"{"goal":"auto"}"#));
        assert!(a.queue.is_empty() && a.auto);
    }

    #[test]
    fn the_control_file_is_read_as_it_grows() {
        let path = std::env::temp_dir().join(format!("autoplay-control-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, "{\"goal\":\"loot\"}\n").unwrap();
        let mut a = Auto::for_test();
        a.control = Some(Control { path: path.to_string_lossy().to_string(), offset: 0, every: 1.0 });
        read_control(&mut a, 0.1);
        assert_eq!(a.queue.len(), 1);
        // a line not finished yet waits; a bad one is skipped; a good one after it is used
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("nonsense\n{\"goal\":\"idle\",\"mode\":\"queue\"}\n{\"goal\":\"wa");
        std::fs::write(&path, text).unwrap();
        a.control.as_mut().unwrap().every = 1.0;
        read_control(&mut a, 0.1);
        assert_eq!(a.queue.len(), 2, "the half line isn't read yet");
        let _ = std::fs::remove_file(&path);
    }
}
