//! `/execute` (docs/commands-plan.md, section 6): who a command runs as,
//! where, and which way they look, changed a step at a time before it runs.
//! None of it changes whose word it is: what's allowed, and what's said
//! back, go by whoever typed the line.

use std::f32::consts::PI;

use bevy::prelude::*;
use potluck_commands::{Args, Base, Coord, Is, Selector, Sort, Value, Whole, PLAYER};

use super::creatures::{self, Creature};
use super::{data, marks, Asked, Command, Player};
use crate::chat::CONSOLE;

/// The most a line may come to: everyone as everyone is a lot of players.
const MAX_RUNS: usize = 1000;

/// A player or a creature, by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Player(u32),
    Creature(u64),
}

/// One of those a name or a selector finds.
#[derive(Clone, Copy, Debug)]
pub enum Found<'a> {
    Player(&'a Player),
    Creature(&'a Creature),
}

impl Found<'_> {
    pub fn who(&self) -> Who {
        match self {
            Found::Player(p) => Who::Player(p.id),
            Found::Creature(c) => Who::Creature(c.id),
        }
    }

    fn pos(&self) -> Vec3 {
        match self {
            Found::Player(p) => p.pos,
            Found::Creature(c) => c.pos,
        }
    }

    fn way(&self) -> (f32, f32) {
        match self {
            Found::Player(p) => p.way,
            Found::Creature(c) => (c.yaw, 0.0),
        }
    }

    fn eyes(&self) -> f32 {
        match self {
            Found::Player(_) => crate::player::EYE,
            Found::Creature(c) => c.tall * 0.85,
        }
    }
}

/// Who a command runs as, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// `@s`, or the console.
    pub who: Who,
    /// The console is nowhere until a step says where.
    pub at: Option<Vec3>,
    /// Round and up, as a player's own view has them.
    pub way: (f32, f32),
    /// `^` starts at the eyes, not the feet.
    pub(super) eyes: bool,
    /// It's where, or toward where, this incognito player is, or
    /// the way they look: nobody is sent to a place that comes from it, and
    /// nothing is asked from there, as the answer would say where they are.
    pub hidden: Option<String>,
    /// Where what comes of its command is kept (`store`).
    pub store: Vec<Keep>,
}

/// A score that what comes of a command goes in.
#[derive(Clone, Debug, PartialEq)]
pub struct Keep {
    /// Whose objective it is, as `Mark.of`.
    pub of: String,
    pub objective: String,
    pub who: marks::Holder,
    /// What it came to, and not only whether it worked.
    pub result: bool,
    /// An earlier one of the same line has started it: this one adds to it.
    pub more: bool,
}

impl Run {
    /// As whoever typed it, where they stand.
    pub fn new(ask: &Asked) -> Run {
        if let Some(i) = ask.inside {
            return i.run.clone();
        }
        let own = ask.here.iter().find(|p| p.id == ask.who.id && p.id != CONSOLE);
        Run { who: Who::Player(ask.who.id), at: own.map(|p| p.pos), way: own.map_or((PI, 0.0), |p| p.way), eyes: false, hidden: None, store: vec![] }
    }

    /// Whether something can be asked or done that goes by where this is.
    pub fn asks_from_here(&self) -> Result<(), String> {
        self.hidden.as_ref().map_or(Ok(()), |name| Err(format!("Where {name} is stays theirs: only this world's host can use it.")))
    }

    /// The block at these coordinates, unless that would say where somebody is.
    pub fn block(&self, x: Coord, y: Option<Coord>, z: Coord) -> Result<IVec3, String> {
        if [Some(x), y, Some(z)].into_iter().flatten().any(|c| !matches!(c, Coord::At(_))) {
            self.asks_from_here()?;
        }
        Ok(self.place(x, y, z)?.floor().as_ivec3())
    }

    /// Where coordinates come to from here.
    pub fn place(&self, x: Coord, y: Option<Coord>, z: Coord) -> Result<Vec3, String> {
        let fixed = |c: Coord| matches!(c, Coord::At(_));
        let all = fixed(x) && y.is_none_or(fixed) && fixed(z);
        let Some(at) = self.at.or(all.then_some(Vec3::ZERO)) else { return Err(NOWHERE.into()) };
        if let (Coord::Way(left), Some(Coord::Way(up)), Coord::Way(ahead)) = (x, y, z) {
            let look = Quat::from_euler(EulerRot::YXZ, self.way.0, self.way.1, 0.0);
            return Ok(self.from(at) + look * Vec3::new(-left, up, -ahead));
        }
        Ok(Vec3::new(x.of(at.x), y.map_or(at.y, |y| y.of(at.y)), z.of(at.z)))
    }

    fn from(&self, at: Vec3) -> Vec3 {
        if self.eyes { at + Vec3::Y * crate::player::EYE } else { at }
    }

    /// Turned to look at a place.
    fn toward(mut self, to: Vec3) -> Result<Run, String> {
        let d = to - self.from(self.at.ok_or(NOWHERE)?);
        if d.length_squared() > 1e-6 {
            let flat = d.xz().length();
            // straight up or down there's no way round to turn
            self.way = (if flat > 1e-3 { (-d.x).atan2(-d.z) } else { self.way.0 }, d.y.atan2(flat));
        }
        Ok(self)
    }
}

/// Answers of their own rather than something gone wrong.
pub const NOT_SO: &str = "The test didn't pass, so nothing was done.";
pub const NOBODY: &str = "That finds nobody here.";

const NOWHERE: &str = "The console is nowhere: say where from with x, y and z, or /execute positioned.";

/// One step of `/execute`.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    As(Value),
    At(Value),
    Positioned(Coord, Option<Coord>, Coord),
    PositionedAs(Value),
    Rotated(Coord, Coord),
    RotatedAs(Value),
    Facing(Coord, Option<Coord>, Coord),
    /// Toward someone's feet, or their eyes.
    FacingOf(Value, bool),
    Anchored { eyes: bool },
    /// Down to the corner of the block, along these.
    Align([bool; 3]),
    If { not: bool, test: Test },
    /// What comes of the command goes in this score of theirs.
    Store { result: bool, who: Value, objective: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    /// This block is there.
    Block(Coord, Option<Coord>, Coord, String),
    /// Someone is found.
    Entity(Value),
    /// There's something at this path on it.
    Data(data::On, String),
    DataOf(Value, String),
    /// One's score is in a range; a score that isn't there is in none.
    Score(Value, String, Whole),
    /// Two scores, compared.
    Scores(Value, String, &'static str, Value, String),
}

/// Whoever a name or a selector is, asked from `run`: at least one.
fn those<'a>(who: &Value, run: &Run, ask: &Asked<'a>) -> Result<Vec<Found<'a>>, String> {
    match who {
        Value::Select(s) => find(s, run, ask),
        Value::Player(name) => super::whom(ask.here, ask.who.id, name).map(|p| vec![Found::Player(p)]),
        _ => Err("Say who: that needs a player's name.".into()),
    }
}

/// The score of the one this is, if it has one.
fn score_of(who: &Value, objective: &str, run: &Run, ask: &Asked) -> Result<Option<i64>, String> {
    let (of, objective) = ask.whose(objective)?;
    let marks = ask.marks.at(&of);
    if !marks.has_objective(objective) {
        return Err(marks::no_objective(&of, objective));
    }
    let them = match who {
        Value::Text(made_up) => marks::holder(ask, made_up)?,
        // finding nobody is an answer, and not being told isn't
        Value::Select(s) => {
            if s.needs_place() {
                run.asks_from_here()?;
            }
            match find(s, run, ask) {
                Ok(found) => held(found[0], ask),
                Err(_) => return Ok(None),
            }
        }
        _ => held(those(who, run, ask)?[0], ask),
    };
    Ok(marks.score(&them, objective))
}

fn held(f: Found, ask: &Asked) -> marks::Holder {
    match f {
        Found::Player(p) => marks::Holder::player(p),
        Found::Creature(c) => ask.marks.creature(c),
    }
}

/// Every player and creature a selector finds, in its order: at least one.
pub fn find<'a>(s: &Selector, run: &Run, ask: &Asked<'a>) -> Result<Vec<Found<'a>>, String> {
    if run.who == Who::Player(CONSOLE) && s.base == Base::Me {
        return Err("The console isn't a player: name one.".into());
    }
    if run.at.is_none() && s.needs_place() {
        return Err(NOWHERE.into());
    }
    if s.needs_place() {
        run.asks_from_here()?;
    }
    let from = run.at.unwrap_or(Vec3::ZERO);
    let from = Vec3::new(s.at[0].unwrap_or(from.x), s.at[1].unwrap_or(from.y), s.at[2].unwrap_or(from.z));
    let is = |all: &[Is], hit: &dyn Fn(&str) -> bool| {
        // any of those it may be, and none of those it may not
        let (not, may): (Vec<_>, Vec<_>) = all.iter().partition(|i| i.not);
        (may.is_empty() || may.iter().any(|i| hit(&i.what))) && !not.iter().any(|i| hit(&i.what))
    };
    let boxed = s.size.iter().any(Option::is_some);
    let inside = |p: Vec3| {
        (0..3).all(|i| {
            let d = s.size[i].unwrap_or(0.0);
            // the block it starts in and the ones it goes on to
            let (a, b) = (from[i].floor() + d.min(0.0), from[i].floor() + d.max(0.0) + 1.0);
            (a..b).contains(&p[i])
        })
    };
    let mode = |p: &Player| if p.watching { "spectator" } else if p.survival { "survival" } else { "creative" };
    // creatures only where it asks for them, or is run as one
    let some = !s.players_only() || s.base == Base::Me && matches!(run.who, Who::Creature(_));
    let kind = |hit: &dyn Fn(&str) -> bool| is(&s.kind, hit);
    let creatures = ask.creatures.iter().filter(|c| some && (s.base != Base::Me || run.who == Who::Creature(c.id)));
    // they've no name, mode or level to go by
    let creatures = creatures.filter(|c| kind(&|k| c.is(k)) && is(&s.name, &|_| false) && is(&s.mode, &|_| false) && s.level.is_none()).map(Found::Creature);
    let mut found: Vec<Found> = ask
        .here
        .iter()
        .filter(|p| p.id != CONSOLE && (s.base != Base::Me || Who::Player(p.id) == run.who))
        .filter(|_| kind(&|k| k == PLAYER))
        .filter(|p| is(&s.name, &|n| p.name.trim().eq_ignore_ascii_case(n)) && is(&s.mode, &|m| mode(p) == m))
        .filter(|p| s.level.is_none_or(|r| r.holds(p.level as f32)))
        .map(Found::Player)
        .chain(creatures)
        .filter(|f| ask.marks.fits(&held(*f, ask), s))
        .filter(|f| ask.scope().is_none_or(|s| s.sees(f)))
        .filter(|f| s.distance.is_none_or(|r| r.holds(f.pos().distance(from))) && (!boxed || inside(f.pos())))
        .collect();
    let off = |f: &Found| f.pos().distance_squared(from);
    match s.sort {
        Sort::Nearest => found.sort_by(|a, b| off(a).total_cmp(&off(b))),
        Sort::Furthest => found.sort_by(|a, b| off(b).total_cmp(&off(a))),
        Sort::Random => {
            use std::hash::BuildHasher;
            let dice = std::collections::hash_map::RandomState::new();
            found.sort_by_key(|p| dice.hash_one(p.who()));
        }
        // by when they came, players first
        Sort::Arbitrary => found.sort_by_key(|f| match f.who() {
            Who::Player(id) => (0, id as u64),
            Who::Creature(id) => (1, id),
        }),
    }
    found.truncate(s.limit.map_or(usize::MAX, |n| n as usize));
    if found.is_empty() { Err(NOBODY.into()) } else { Ok(found) }
}

/// What a step makes of one run: none when a test stops it.
fn step(s: &Step, run: Run, ask: &Asked) -> Result<Vec<Run>, String> {
    let host = ask.owner == Some(ask.who.id);
    // where someone incognito is stays theirs, as with /tp, but for the host
    // (so is where what they're riding is)
    let hidden = |f: &Found| {
        let p = match f {
            Found::Player(p) => Some(*p),
            Found::Creature(c) => ask.here.iter().find(|p| Some(p.id) == c.rider),
        };
        p.filter(|p| p.quiet && !host && p.id != ask.who.id).map(|p| p.name.clone())
    };
    let one = |r: Run| Ok(vec![r]);
    Ok(match s {
        Step::As(who) => those(who, &run, ask)?.into_iter().map(|p| Run { who: p.who(), ..run.clone() }).collect(),
        Step::At(who) => those(who, &run, ask)?.into_iter().map(|p| Run { at: Some(p.pos()), way: p.way(), hidden: hidden(&p), ..run.clone() }).collect(),
        Step::PositionedAs(who) => those(who, &run, ask)?.into_iter().map(|p| Run { at: Some(p.pos()), hidden: hidden(&p).or(run.hidden.clone()), ..run.clone() }).collect(),
        Step::RotatedAs(who) => those(who, &run, ask)?.into_iter().map(|p| Run { way: p.way(), hidden: hidden(&p).or(run.hidden.clone()), ..run.clone() }).collect(),
        Step::FacingOf(who, eyes) => {
            let up = |p: &Found| Vec3::Y * if *eyes { p.eyes() } else { 0.0 };
            return those(who, &run, ask)?.into_iter().map(|p| Run { hidden: hidden(&p).or(run.hidden.clone()), ..run.clone() }.toward(p.pos() + up(&p))).collect();
        }
        Step::Positioned(x, y, z) => return one(Run { at: Some(run.place(*x, *y, *z)?), ..run }),
        Step::Rotated(yaw, pitch) => {
            // as Minecraft counts: 0 is south and 90 west, and down is more
            let (was_yaw, was_pitch) = ((PI - run.way.0).to_degrees(), -run.way.1.to_degrees());
            let pitch = pitch.of(was_pitch).clamp(-90.0, 90.0);
            return one(Run { way: (PI - yaw.of(was_yaw).to_radians(), -pitch.to_radians()), ..run });
        }
        Step::Facing(x, y, z) => {
            let to = run.place(*x, *y, *z)?;
            return run.toward(to).and_then(one);
        }
        Step::Anchored { eyes } => vec![Run { eyes: *eyes, ..run }],
        Step::Align(along) => {
            let at = run.at.ok_or(NOWHERE)?;
            let mut to = at;
            for i in (0..3).filter(|i| along[*i]) {
                to[i] = at[i].floor();
            }
            vec![Run { at: Some(to), ..run }]
        }
        Step::Store { result, who, objective } => {
            let (of, objective) = ask.whose(objective)?;
            ask.marks.at(&of).may_set(&of, objective)?;
            let them = match who {
                Value::Text(made_up) => vec![marks::holder(ask, made_up)?],
                _ => those(who, &run, ask)?.into_iter().map(|f| held(f, ask)).collect(),
            };
            let mut run = run;
            run.store.extend(them.into_iter().map(|who| Keep { of: of.clone(), objective: objective.to_string(), who, result: *result, more: false }));
            vec![run]
        }
        Step::If { not, test } => {
            let so = match test {
                Test::Block(x, y, z, name) => {
                    let at = run.block(*x, *y, *z)?;
                    // land that isn't here is neither one thing nor another
                    let Some(there) = (ask.block)(at) else { return Ok(vec![]) };
                    crate::blocks::by_name(name).is_some_and(|b| crate::blocks::base(there) == crate::blocks::base(b))
                }
                Test::Entity(who) => {
                    // finding nobody is an answer, and not being told isn't
                    if matches!(who, Value::Select(s) if s.needs_place()) {
                        run.asks_from_here()?;
                    }
                    those(who, &run, ask).is_ok()
                }
                Test::Data(on, path) => data::there(on, path, &run, ask)?,
                Test::DataOf(who, path) => data::there_for(who, path, &run, ask)?,
                Test::Score(who, objective, range) => score_of(who, objective, &run, ask)?.is_some_and(|n| range.holds(n)),
                Test::Scores(who, objective, sign, other, by) => {
                    let (a, b) = (score_of(who, objective, &run, ask)?, score_of(other, by, &run, ask)?);
                    a.zip(b).is_some_and(|(a, b)| marks::compare(sign, a, b))
                }
            };
            if so != *not { vec![run] } else { vec![] }
        }
    })
}

/// Every run a line's steps come to, at least one, or why there's none.
pub fn runs<'s>(steps: impl IntoIterator<Item = &'s Step>, ask: &Asked) -> Result<Vec<Run>, String> {
    let mut all = vec![Run::new(ask)];
    for s in steps {
        let (mut next, mut why) = (vec![], None);
        for r in all {
            match step(s, r, ask) {
                Ok(found) => next.extend(found),
                Err(e) => why = why.or(Some(e)),
            }
            if next.len() > MAX_RUNS {
                return Err(too_many());
            }
        }
        if next.is_empty() {
            return Err(why.unwrap_or_else(|| NOT_SO.into()));
        }
        all = next;
    }
    Ok(all)
}

/// How many a line's last test finds from each of these, for `store`: one
/// that only says so counts as 1.
pub fn counted(runs: Vec<Run>, last: &Step, ask: &Asked) -> Vec<(Run, Command)> {
    let count = |r: &Run| match last {
        Step::If { not: false, test: Test::Entity(who) } => {
            if matches!(who, Value::Select(s) if s.needs_place()) {
                r.asks_from_here()?;
            }
            those(who, r, ask).map(|found| found.len())
        }
        _ => match step(last, r.clone(), ask)?.len() {
            0 => Err(NOT_SO.to_string()),
            n => Ok(n),
        },
    };
    runs.into_iter().map(|r| match count(&r) {
        Ok(n) => (r, Command::Passed(n)),
        Err(why) => (r, Command::Nothing(why)),
    }).collect()
}

fn too_many() -> String {
    format!("That's more than {MAX_RUNS} at once: narrow it down with a filter or limit.")
}

/// What a line comes to for these runs: its command once for each, and once
/// for each player a selector in it finds, with who that's about.
pub fn spread(runs: Vec<Run>, args: &Args, run: super::Does, ask: &Asked) -> Result<(Vec<(Run, Command)>, Vec<u32>), String> {
    let mut out: Vec<(Run, Command)> = vec![];
    let mut about: Vec<u32> = vec![];
    let mut why = None;
    'runs: for mut r in runs {
        // each selector in turn is asked who it finds
        let mut lines = vec![args.clone()];
        while let Some((label, s)) = lines.first().and_then(|a| a.selector()) {
            match find(s, &r, ask) {
                Ok(found) if out.len() + lines.len() * found.len() > MAX_RUNS => return Err(too_many()),
                Ok(found) => lines = lines.iter().flat_map(|a| found.iter().map(|p| a.with(label, &name_of(p.who())))).collect(),
                // that's 0 where somebody's counting
                Err(e) if !r.store.is_empty() => {
                    out.push((r, Command::Nothing(e)));
                    continue 'runs;
                }
                Err(e) => {
                    why = why.or(Some(e));
                    continue 'runs;
                }
            }
        }
        let named = lines.iter().flat_map(|a| a.players()).filter_map(|n| super::named(ask.here, n)).map(|p| p.id);
        let r_who = if let Who::Player(id) = r.who { Some(id) } else { None };
        for id in named.chain(r_who.filter(|id| *id != ask.who.id)) {
            if !about.contains(&id) {
                about.push(id);
            }
        }
        for a in &lines {
            match acted(run(a), &r, ask) {
                Ok(c) => out.push((r.clone(), c)),
                Err(e) => {
                    why = why.or(Some(e));
                    continue;
                }
            }
            r.store.iter_mut().for_each(|k| k.more = true);
        }
    }
    if out.is_empty() { Err(why.unwrap_or_else(|| NOBODY.into())) } else { Ok((out, about)) }
}

/// Whoever this is where a name goes.
pub fn name_of(who: Who) -> String {
    match who {
        Who::Player(id) => super::by_id(id),
        Who::Creature(id) => creatures::by_id(id),
    }
}

/// What a command is when it runs as somebody else: for yourself it's about
/// you, and for them it's what an op may do to them. What's a player's own to
/// say or ask for stays theirs. Every command is named here, so a new one
/// doesn't build until someone has said which it is.
fn acted(cmd: Command, run: &Run, ask: &Asked) -> Result<Command, String> {
    if run.who == Who::Player(ask.who.id) {
        return Ok(cmd);
    }
    let name = name_of(run.who);
    Ok(match cmd {
        Command::Tp(x, y, z) => Command::TpAt { name, x, y, z },
        Command::TpTo(to) => Command::TpSend { name, to },
        Command::Mode { survival } => Command::ModeOf { survival, name },
        Command::Fly { name: n, on } if n.is_empty() => Command::Fly { name, on },
        Command::Kit(n) if n.is_empty() => Command::Kit(name),
        Command::Clear { name: n, item, n: count } if n.is_empty() => Command::Clear { name, item, n: count },
        Command::Xp { name: n, how } if n.is_empty() => Command::Xp { name, how },
        Command::Effect { name: n, what, seconds, power } if n.is_empty() => Command::Effect { name, what, seconds, power },
        Command::EndEffect { name: n, what } if n.is_empty() => Command::EndEffect { name, what },
        Command::Spawnpoint { name: n, at } if n.is_empty() => Command::Spawnpoint { name, at },
        Command::Kill(n) if n.is_empty() => Command::Kill(name),
        Command::Marks(mut how) => {
            if let Some(n) = how.who().filter(|n| n.is_empty()) {
                *n = name;
            }
            Command::Marks(how)
        }
        Command::Data(mut what) => {
            what.who().into_iter().filter(|n| n.is_empty()).for_each(|n| *n = name.clone());
            Command::Data(what)
        }
        Command::Heal(n) if n.is_empty() => Command::Heal(name),
        Command::Feed(n) if n.is_empty() => Command::Feed(name),
        Command::Playsound { sound, name: n } if n.is_empty() => Command::Playsound { sound, name },
        Command::World(world) => Command::Send { name, world },
        Command::Lobby => Command::Send { name, world: crate::portals::LOBBY.into() },
        Command::Spectate | Command::Home | Command::Find | Command::Worlds | Command::Msg { .. } | Command::Reply(_) | Command::Party(_) | Command::Staff(_) => return Err("That one is only for yourself: nobody can do it as someone else.".into()),
        // these name who they're about, or are about the world
        same @ (Command::TpAt { .. }
        | Command::TpSend { .. }
        | Command::ModeOf { .. }
        | Command::Fly { .. }
        | Command::Kit(_)
        | Command::Clear { .. }
        | Command::Xp { .. }
        | Command::Effect { .. }
        | Command::EndEffect { .. }
        | Command::Spawnpoint { .. }
        | Command::Kill(_)
        | Command::Summon { .. }
        | Command::Heal(_)
        | Command::Feed(_)
        | Command::Give { .. }
        | Command::Playsound { .. }
        | Command::Send { .. }
        | Command::Op(_)
        | Command::Deop(_)
        | Command::Kick { .. }
        | Command::Ban { .. }
        | Command::BanHandle(_)
        | Command::Pardon(_)
        | Command::Allow { .. }
        | Command::Say(_)
        | Command::Tellraw { .. }
        | Command::Title { .. }
        | Command::Time(_)
        | Command::Weather { .. }
        | Command::Season(_)
        | Command::AiList
        | Command::AiFind(_)
        | Command::AiControl(_)
        | Command::Blocks { .. }
        | Command::Clone { .. }
        | Command::Function(_)
        | Command::Functions
        | Command::Made(_)
        | Command::Schedule { .. }
        | Command::Timers
        | Command::Setting { .. }
        | Command::Undo(_)
        | Command::Log(_)
        | Command::Help
        | Command::HelpOf(_)
        | Command::Reload
        | Command::Step(_)
        | Command::Nothing(_)
        | Command::Passed(_)) => same,
    })
}
