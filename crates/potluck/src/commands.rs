//! Commands in chat, as Minecraft has them: a line that starts with a
//! slash does something instead of going to everyone. A few, kept simple:
//!
//! - `/msg NAME words` (or `/tell`, `/w`): only NAME sees them, and you.
//! - `/r words`: answers whoever last sent you a private message.
//! - `/tp X Y Z`, `/tp X Z` (on the ground there) or `/tp NAME`: go there.
//!   `~` is where you are along that way, `~5` five blocks on from it.
//! - `/gamemode survival` or `/gamemode creative`.
//! - `/fly`: fly, or land; `/fly on` and `/fly off` say which. Creative
//!   players may; survival ones only when an op says so.
//! - `/help`: these.
//!
//! And for ops:
//!
//! - `/give NAME ITEM [N]`: puts N (one) of an item in NAME's pockets.
//! - `/fly NAME [on|off]`: lets NAME fly, or not (ops always may).
//! - `/tp NAME OTHER`: sends NAME to OTHER.
//! - `/gamemode MODE NAME`: keeps NAME in that mode.
//! - `/op NAME` and `/deop NAME`: makes NAME an op until they leave, or not.
//!
//! A command never lets a player do what the menus don't: `/tp` follows
//! the map's rules (`waypoints::may_go`: anywhere at once while building,
//! not in survival, and nowhere where the world turned teleporting off),
//! and `/gamemode` is the Survival switch in Settings. Private messages
//! follow chat's rules: the host filters them, slows floods and keeps them
//! in a server's log, they never leave the world, and younger players
//! neither send nor get them. Only the world's host may `/tp` to a younger
//! player, as only the host's map shows where everyone is.
//!
//! Ops are the world's own: the host's player always, a server's `ops` by
//! their market handle, and whoever an op makes one. They go anywhere at
//! once, on the map too, even where the world keeps them in survival or
//! turned teleporting off (`Net::trip_rules`), and a server's `mode` (or
//! an op's `/gamemode MODE NAME`) keeps players in a mode, which ops alone
//! can change. Younger players still go to and are sent to nobody but by
//! the world's host.
//!
//! The player's own game runs `/help`, `/gamemode` and `/tp` to a place
//! (`local`); the host runs `/msg`, `/r`, `/tp NAME` and the ops' commands
//! (`host`), since only it knows everyone, where they are and who's an op.

use std::sync::LazyLock;

use bevy::prelude::*;
use potluck_commands::{arg, word, Args, Env, Gate, Kind, Node, Tree};
pub use potluck_commands::{Coord, Failure, Help, Tab, Why};

use crate::chat::{tidy, Chat, Line, Say, Source, Speaker, To};
use crate::waypoints::{may_go, Goal, Travel};

/// What a command asks for. A name left out is "": the player's own.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Help,
    Msg { to: String, words: String },
    Reply(String),
    Party(String),
    /// To a place: x, then y if given, then z.
    Tp(Coord, Option<Coord>, Coord),
    /// To a player, by name.
    TpTo(String),
    /// One player to another (ops).
    TpSend { name: String, to: String },
    Mode { survival: bool },
    /// Watching: float through everything and touch nothing.
    Spectate,
    /// Keeps someone in a mode (ops).
    ModeOf { survival: bool, name: String },
    /// Makes someone an op (ops).
    Op(String),
    /// Makes someone not an op (ops).
    Deop(String),
    /// Things for someone's pockets (ops).
    Give { to: String, item: String, n: u32 },
    /// The world's starting kit, for a name or yourself (ops).
    Kit(String),
    /// Full health, for a name or yourself (ops).
    Heal(String),
    /// A full belly, for a name or yourself (ops).
    Feed(String),
    /// Flying: your own (no name), or whether an op lets someone fly.
    Fly { name: String, on: Option<bool> },
    Time(TimeHow),
    Weather { kind: crate::sky::Kind, strength: f32, seconds: Option<f32> },
    Season(SeasonHow),
    /// Every AI player and what it's doing (ops).
    AiList,
    /// Where any player is (ops).
    AiFind(String),
    /// "pause", "resume" or "stop" for all of them (ops).
    AiControl(&'static str),
    /// Home: to the player's own Hearthstone (the Hearths creation).
    Home,
    /// Find: what the chests, crates and barrels near the player hold (the
    /// Storage creation).
    Find,
    /// On a server of many worlds: back to the Lobby, the worlds there, one
    /// of them by name, or (ops) send someone to one.
    Lobby,
    Worlds,
    World(String),
    Send { name: String, world: String },
}

/// The most `/give` puts in at once.
pub const MAX_GIVE: u32 = 999;

const TIMES: Kind = Kind::Choice(&[("day", &[]), ("noon", &[]), ("night", &[]), ("midnight", &[]), ("sunrise", &[]), ("sunset", &[])]);
const WEATHERS: Kind = Kind::Choice(&[("clear", &[]), ("rain", &[]), ("thunder", &["storm"]), ("snow", &[]), ("fog", &[]), ("cloudy", &[])]);
const SEASONS: Kind = Kind::Choice(&[("spring", &[]), ("summer", &[]), ("autumn", &["fall"]), ("winter", &[]), ("auto", &["calendar"])]);
const MODES: Kind = Kind::Choice(&[("survival", &["s", "0"]), ("creative", &["c", "1"])]);
const ON_OFF: Kind = Kind::Choice(&[("on", &["true"]), ("off", &["false"])]);
const COUNT: Kind = Kind::Whole { min: 1, max: MAX_GIVE as i64, offer: &["1", "5", "10", "32", "64"] };

type Does = fn(&Args) -> Command;

/// Every command, in the order `/help` lists them. What's typed, what goes
/// wrong, Tab, `/help` and who may all come from here (docs/commands-plan.md).
static TREE: LazyLock<Tree<Does>> = LazyLock::new(|| {
    use Kind::{Column, Item, Player, Span, Spot, Text};
    fn cmd(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about)
    }
    fn ops(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about).needs(Gate::World).cheat()
    }
    fn end(label: &'static str, kind: Kind, does: Does) -> Node<Does> {
        arg(label, kind).runs(does)
    }
    let ask_time: Does = |_| Command::Time(TimeHow::Query);
    Tree::new([
        cmd("msg", "only they see them").or(&["tell", "w", "whisper"]).then(arg("NAME", Player).then(end("words", Text, |a| Command::Msg { to: a.text("NAME"), words: a.text("words") }))),
        cmd("r", "answers the last private message").or(&["reply"]).then(end("words", Text, |a| Command::Reply(a.text("words")))),
        cmd("p", "only your party sees them, wherever they are").or(&["party"]).then(end("words", Text, |a| Command::Party(a.text("words")))),
        cmd("tp", "go there, while building")
            .or(&["teleport"])
            .cheat()
            .then(end("X Y Z", Spot, |a| spot(a, "X Y Z")))
            .then(end("X Z", Column, |a| spot(a, "X Z")))
            .then(end("NAME", Player, |a| Command::TpTo(a.text("NAME"))).then(end("OTHER", Player, |a| Command::TpSend { name: a.text("NAME"), to: a.text("OTHER") }).needs(Gate::World).about("sends NAME to OTHER; ops go anywhere"))),
        cmd("gamemode", "switch, as in Settings; spectators float and watch")
            .cheat()
            .then(
                end("survival|creative", MODES, |a| Command::Mode { survival: a.choice("survival|creative") == Some("survival") })
                    .then(end("NAME", Player, |a| Command::ModeOf { survival: a.choice("survival|creative") == Some("survival"), name: a.text("NAME") }).needs(Gate::World).about("keeps NAME in that mode")),
            )
            .then(word("spectator").or(&["sp", "3"]).runs(|_| Command::Spectate)),
        cmd("fly", "fly, or land; creative, or when an op says")
            .runs(fly)
            .then(end("on|off", ON_OFF, fly))
            .then(end("NAME", Player, fly).shown_to(Gate::World).about("lets them fly, or not").then(end("on|off", ON_OFF, fly))),
        cmd("find", "look in the chests near you for something, and put things away").runs(|_| Command::Find),
        cmd("home", "back to your Hearthstone, after a short wait").runs(|_| Command::Home),
        cmd("lobby", "on a server of many worlds: back to the Lobby").or(&["hub"]).runs(|_| Command::Lobby),
        cmd("worlds", "on a server of many worlds: the list").runs(|_| Command::Worlds),
        cmd("world", "on a server of many worlds: off to one").or(&["server"]).then(end("WORLD", Text, |a| Command::World(a.text("WORLD")))),
        word("help").or(&["?"]).runs(|_| Command::Help),
        ops("op", "makes them an op until they leave").then(end("NAME", Player, |a| Command::Op(a.text("NAME")))),
        ops("deop", "makes them not an op").then(end("NAME", Player, |a| Command::Deop(a.text("NAME")))),
        ops("give", "puts N of an item in their pockets").then(arg("NAME", Player).then(end("ITEM", Item, give).then(end("N", COUNT, give)))),
        ops("kit", "gives them (or you) the world's starting kit").runs(|a| Command::Kit(a.text("NAME"))).then(end("NAME", Player, |a| Command::Kit(a.text("NAME")))),
        ops("heal", "fills their health, or yours").runs(|a| Command::Heal(a.text("NAME"))).then(end("NAME", Player, |a| Command::Heal(a.text("NAME")))),
        ops("feed", "fills their hunger, or yours").runs(|a| Command::Feed(a.text("NAME"))).then(end("NAME", Player, |a| Command::Feed(a.text("NAME")))),
        // where someone is isn't the game's to change, so not a cheat
        word("send").needs(Gate::World).about("sends them through that world's portal").then(arg("NAME", Player).then(end("WORLD", Text, |a| Command::Send { name: a.text("NAME"), world: a.text("WORLD") }))),
        ops("time", "the time of day, by a word or in ticks (100, 30s, 0.5d)")
            .then(word("set").then(end("WHEN", TIMES, |a| Command::Time(TimeHow::Set(time_named(a.choice("WHEN").unwrap_or("")).unwrap_or(0.0))))).then(end("TICKS", Span { min: 0.0, max: 1e7 }, |a| Command::Time(TimeHow::Set(clock_of(a.ticks("TICKS").unwrap_or(0.0)))))))
            .then(word("add").then(end("TICKS", Span { min: -1e12, max: 1e12 }, |a| Command::Time(TimeHow::Add((a.ticks("TICKS").unwrap_or(0.0) / DAY_TICKS).rem_euclid(1.0))))))
            .then(word("query").runs(ask_time).then(word("daytime").hidden().runs(ask_time))),
        ops("weather", "sets the weather, for a time (100, 30s, 0.5d) or a while").then(end("WEATHER", WEATHERS, weather).then(end("TIME", Span { min: 1.0, max: 1_000_000.0 }, weather))),
        ops("season", "sets the season; auto goes by the days again")
            .then(word("set").then(end("SEASON", SEASONS, season)))
            .then(word("query").runs(|_| Command::Season(SeasonHow::Query)))
            .then(end("SEASON", SEASONS, season).hidden()),
        ops("ai", "where AI players are and what they're doing; hold, free or send them away")
            .then(word("list").runs(|_| Command::AiList))
            .then(word("find").then(end("NAME", Text, |a| Command::AiFind(a.text("NAME")))))
            .then(end("HOW", Kind::Choice(&[("pause", &[]), ("resume", &[]), ("stop", &[])]), |a| Command::AiControl(a.choice("HOW").unwrap_or("stop")))),
    ])
});

fn spot(a: &Args, label: &str) -> Command {
    let (x, y, z) = a.spot(label).unwrap_or((Coord::On(0.0), None, Coord::On(0.0)));
    Command::Tp(x, y, z)
}

fn give(a: &Args) -> Command {
    Command::Give { to: a.text("NAME"), item: a.text("ITEM"), n: a.whole("N").unwrap_or(1) as u32 }
}

fn fly(a: &Args) -> Command {
    Command::Fly { name: a.text("NAME"), on: a.choice("on|off").map(|w| w == "on") }
}

fn weather(a: &Args) -> Command {
    let (kind, strength) = a.choice("WEATHER").and_then(weather_named).unwrap_or((crate::sky::Kind::Clear, 0.0));
    Command::Weather { kind, strength, seconds: a.ticks("TIME").map(|t| t / 20.0) }
}

fn season(a: &Args) -> Command {
    Command::Season(a.choice("SEASON").and_then(crate::sky::Season::named).map_or(SeasonHow::Auto, SeasonHow::Set))
}

/// What the tree knows of the world: who's here and what this player may do.
pub struct Words<'a> {
    /// Everyone in the world, by name.
    pub players: &'a [String],
    /// This player is an op.
    pub op: bool,
    /// The world has cheats.
    pub cheats: bool,
    /// `players` is everyone. A guest's game may not know them all.
    pub everyone: bool,
}

impl Env for Words<'_> {
    fn may(&self, gate: Gate) -> bool {
        gate == Gate::Everyone || self.op
    }
    fn cheats(&self) -> bool {
        self.cheats
    }
    fn players(&self) -> Vec<String> {
        self.players.iter().filter(|p| !p.trim().is_empty()).cloned().collect()
    }
    fn knows_everyone(&self) -> bool {
        self.everyone
    }
    fn is_item(&self, name: &str) -> bool {
        crate::items::by_name(name).is_some()
    }
    fn items(&self, typed: &str) -> Vec<String> {
        item_names(typed)
    }
}

/// What this line asks for, if it's a command: None when it doesn't start
/// with a slash, so it's for chat.
pub fn read(text: &str, w: &Words) -> Option<Result<Command, Failure>> {
    Some(TREE.read(text, w)?.map(|r| (r.run)(&r.args)))
}

/// The commands a player may type, and what each does, for `/help`.
pub fn help(op: bool) -> Vec<Help> {
    TREE.help(&Words { players: &[], op, cheats: true, everyone: false })
}

/// What the player's own game needs to run a command.
pub struct Here<'a> {
    pub chat: &'a mut Chat,
    pub settings: &'a mut crate::settings::Settings,
    pub me: &'a mut crate::player::Me,
    pub travel: &'a mut Travel,
    pub toasts: &'a mut crate::ui::Toasts,
    /// What a trip goes by here: (survival, whether the world lets this
    /// player go), from `Net::trip_rules`.
    pub trips: (bool, bool),
    /// This player is an op, with others to be one among (not alone).
    pub op: bool,
    /// The mode the world keeps this player in, if it does.
    pub kept: Option<bool>,
    /// This player may fly (`Net::may_fly`).
    pub fly: bool,
    /// The world has cheats (`Net::cheats_here`): off, the commands that
    /// change the game for you aren't there.
    pub cheats: bool,
    /// Seconds since the game started.
    pub now: f64,
}

impl Here<'_> {
    /// Answers a command in the chat box, as a line only this player sees.
    fn say(&mut self, words: impl Into<String>) {
        let words = words.into();
        self.chat.note("Game", &words, self.now);
    }
}

/// The game mode's name, for the settings.
pub fn mode_name(s: &crate::settings::Settings) -> &'static str {
    if s.spectator {
        "Spectator"
    } else if s.survival {
        "Survival"
    } else {
        "Creative"
    }
}

/// What the world keeping someone in a mode says.
pub fn kept_line(survival: bool) -> &'static str {
    if survival {
        "This world keeps you in survival."
    } else {
        "This world keeps you in creative."
    }
}

/// Runs a command typed on this game: what it can do itself, and what it
/// asks the host for (through chat, as a line would go).
pub fn local(text: &str, mut h: Here) {
    let names = h.chat.names.clone();
    let cmd = match read(text, &Words { players: &names, op: h.op, cheats: h.cheats, everyone: false }) {
        Some(Ok(c)) => c,
        // the host knows who's here and what there is: it says
        Some(Err(Failure { why: Why::Nobody(_) | Why::Several(..) | Why::NoItem(_), .. })) => return h.chat.out.push(Say { text: text.into(), place: None }),
        Some(Err(f)) => return h.say(f.to_string()),
        None => return,
    };
    match cmd {
        Command::Help => {
            for line in help(h.op) {
                h.chat.note(&line.how, line.what, h.now);
            }
        }
        Command::Spectate if h.kept.is_some() && !h.op => h.say(kept_line(h.settings.survival)),
        Command::Spectate => {
            h.settings.spectator = true;
            h.say("Spectator: you float and watch. /gamemode creative or survival ends it.");
        }
        Command::Mode { survival } if h.settings.spectator => {
            h.settings.spectator = false;
            h.settings.survival = survival;
            h.settings.save();
            h.say(if survival { "Survival: health, and blocks that run out." } else { "Creative: build with everything." });
        }
        Command::Mode { survival } if survival == h.settings.survival => h.say(if survival { "You're in survival already." } else { "You're in creative already." }),
        // kept in a mode: only ops change it, through the host
        Command::Mode { .. } if h.kept.is_some() && !h.op => h.say(kept_line(h.settings.survival)),
        Command::Mode { .. } if h.kept.is_some() => h.chat.out.push(Say { text: text.into(), place: None }),
        Command::Mode { survival } => {
            h.settings.survival = survival;
            h.settings.save();
            h.say(if survival { "Survival: health, and blocks that run out." } else { "Creative: build with everything." });
        }
        Command::Tp(x, y, z) => {
            let p = h.me.pos;
            let to = Vec3::new(x.of(p.x), y.map_or(p.y, |y| y.of(p.y)), z.of(p.z));
            let edge = (crate::world::BORDER - 2) as f32;
            if to.x.abs() > edge || to.z.abs() > edge {
                return h.say("That's past the edge of the world.");
            }
            let name = match y {
                Some(_) => format!("{}, {}, {}", to.x.floor(), to.y.floor(), to.z.floor()),
                None => format!("{}, {}", to.x.floor(), to.z.floor()),
            };
            match may_go(&Goal::Spot, h.trips.0, h.trips.1, h.me.riding.is_some(), h.travel.rest) {
                // with a height, there if it's clear; without, on the ground
                Ok(wait) => h.travel.start(h.me, to, y.is_some(), &name, wait),
                Err(why) => h.say(why),
            }
        }
        Command::TpTo(_) => match may_go(&Goal::Player, h.trips.0, h.trips.1, h.me.riding.is_some(), h.travel.rest) {
            // only the host knows where everyone is: ask it
            Ok(_) => {
                h.chat.asked = true;
                h.chat.out.push(Say { text: text.into(), place: None });
            }
            Err(why) => h.say(why),
        },
        // someone else's flying is an op's to say (naming yourself is /fly)
        Command::Fly { name, .. } if !name.is_empty() && !name.eq_ignore_ascii_case(h.settings.name.trim()) => {
            if h.op {
                h.chat.out.push(Say { text: text.into(), place: None });
            } else {
                h.say("Only ops can change someone else's flying. /fly alone is yours.");
            }
        }
        Command::Fly { .. } if h.settings.spectator => h.say("Spectators already float. /gamemode creative or survival ends it."),
        Command::Fly { .. } if !h.fly => h.say(if h.settings.survival { "Flying is off in survival. An op can allow it: /fly NAME on." } else { "An op turned off your flying." }),
        Command::Fly { on, .. } => {
            let on = on.unwrap_or(!h.me.flying);
            h.me.flying = on;
            if on {
                h.me.vel.y = 0.0;
            }
            h.say(if on { "Flying: Jump rises, Crouch sinks." } else { "Walking." });
        }
        // through the market, not this world
        Command::Party(words) => h.chat.party.push(words),
        // the rest the host does
        _ => h.chat.out.push(Say { text: text.into(), place: None }),
    }
}

/// Somewhere the host says to go: the player this game asked for (`/tp
/// NAME`), or where an op sends this player (`by`).
#[derive(Clone, Debug, PartialEq)]
pub struct Going {
    /// Who's there.
    pub name: String,
    pub at: Vec3,
    /// The op who sent this player, if one did.
    pub by: Option<String>,
}

/// Goes to a player the host found for `/tp NAME`, if this game asked, or
/// where an op sent this player. `trips` is `Net::trip_rules`.
pub fn found(chat: &mut Chat, trips: (bool, bool), me: &crate::player::Me, travel: &mut Travel, toasts: &mut crate::ui::Toasts) {
    for g in std::mem::take(&mut chat.found) {
        if !g.at.is_finite() {
            continue;
        }
        match &g.by {
            // an op's word goes, but a rider can't be lifted off
            Some(by) if me.riding.is_some() => toasts.push(format!("{by} tried to send you to {}: get off first.", g.name)),
            Some(by) => {
                toasts.push(if by == &g.name { format!("{by} brought you to them.") } else { format!("{by} sent you to {}.", g.name) });
                travel.start(me, g.at, true, &g.name, 0.0);
            }
            None if !std::mem::take(&mut chat.asked) => {}
            None => match may_go(&Goal::Player, trips.0, trips.1, me.riding.is_some(), travel.rest) {
                Ok(wait) => travel.start(me, g.at, true, &g.name, wait),
                Err(why) => toasts.push(why),
            },
        }
    }
}

/// Someone in the world, as the host knows them.
#[derive(Clone, Debug)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub young: bool,
    pub pos: Vec3,
    pub op: bool,
    /// An AI player, and what it last said it's doing.
    pub ai: Option<String>,
}

/// What the host does with a command a player sent.
#[derive(Debug)]
pub enum Answer {
    /// A private line, for the one it's to and the one who sent it.
    Private(Line),
    /// Someone goes somewhere: the player who asked (`/tp NAME`), or one an
    /// op sends (`/tp NAME OTHER`).
    Go { who: u32, going: Going },
    /// Someone is an op now, or isn't, and the mode they're kept in.
    Powers { who: u32, op: bool, kept: Option<bool> },
    /// A line on someone's screen.
    Tell { who: u32, text: String },
    /// Things for a player's pockets (the host's word on `/give`).
    Give { to: u32, thing: crate::items::Thing, n: u32, by: u32 },
    /// The world's starting kit for a player (the host's word on `/kit`).
    Kit { to: u32, by: u32 },
    /// Full health (`feed` false) or a full belly, as the host says.
    Vital { to: u32, by: u32, feed: bool },
    /// Whether an op lets someone fly.
    Fly { who: u32, allowed: Option<bool> },
    /// An op sets, moves or asks the time of day.
    Time { who: u32, how: TimeHow },
    /// An op sets the weather, for `seconds` (None: a while).
    Weather { who: u32, kind: crate::sky::Kind, strength: f32, seconds: Option<f32> },
    /// An op sets the season, or asks it.
    Season { who: u32, how: SeasonHow },
    /// An op pauses, resumes or stops the AI players.
    AiControl { who: u32, how: &'static str },
    /// A player asked to go home: creations hear `command` "home".
    Home { who: u32 },
    /// A player asked to search the containers near them: `command` "find".
    Find { who: u32 },
    /// Someone goes through a portal, by its id or name (`travel`).
    Portal { who: u32, to: String },
    /// A player asked which worlds there are.
    Worlds { who: u32 },
}

/// What `/time` asks for, in fractions of a day (the clock's own).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimeHow {
    Set(f32),
    Add(f32),
    Query,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeasonHow {
    /// Held at this season until `Auto`.
    Set(crate::sky::Season),
    /// By the days again.
    Auto,
    Query,
}

/// Ticks in a day, as Minecraft counts: 0 is sunrise, 6000 noon, 12000
/// sunset and 18000 midnight.
pub const DAY_TICKS: f32 = 24000.0;

/// The time of day for a tick count, as the clock holds it.
pub fn clock_of(ticks: f32) -> f32 {
    (0.25 + ticks / DAY_TICKS).rem_euclid(1.0)
}

/// The tick count of the day for the clock's time.
pub fn ticks_of(time: f32) -> u32 {
    ((time - 0.25).rem_euclid(1.0) * DAY_TICKS).round() as u32 % DAY_TICKS as u32
}

/// The clock's time for a word (`noon`) or a tick count (`6000`, `5s`).
pub fn time_named(word: &str) -> Option<f32> {
    let ticks = match word.trim().to_lowercase().as_str() {
        "sunrise" => 0.0,
        "day" => 1000.0,
        "noon" => 6000.0,
        "sunset" => 12000.0,
        "night" => 13000.0,
        "midnight" => 18000.0,
        n => potluck_commands::ticks(n).filter(|t| *t >= 0.0)?,
    };
    Some(clock_of(ticks))
}

/// The weather for a word, and how strong it is.
pub fn weather_named(word: &str) -> Option<(crate::sky::Kind, f32)> {
    use crate::sky::Kind;
    Some(match word.trim().to_lowercase().as_str() {
        "clear" => (Kind::Clear, 0.0),
        "rain" => (Kind::Rain, 0.7),
        "thunder" | "storm" => (Kind::Storm, 1.0),
        "snow" => (Kind::Snow, 0.7),
        "fog" => (Kind::Fog, 0.7),
        "cloudy" => (Kind::Cloudy, 0.6),
        _ => return None,
    })
}

/// The player a command named, or whoever typed it when it named nobody.
/// (The console isn't a player, though it's among `here` to have ops' rights.)
fn whom<'a>(here: &'a [Player], who: &Speaker, name: &str) -> Result<&'a Player, String> {
    let found = if name.is_empty() { here.iter().find(|p| p.id == who.id) } else { here.iter().find(|p| p.name.trim() == name) };
    found.ok_or_else(|| "Say who: that needs a player's name.".into())
}

/// The host's word on a command a player sent: what to do, or why not
/// (empty when there's nothing to say). `owner` is the host's own player,
/// if it has one (a server hasn't); `kept` is the mode each player is kept
/// in, by id.
#[allow(clippy::too_many_arguments)]
pub fn host(chat: &mut Chat, who: Speaker, text: &str, here: &[Player], owner: Option<u32>, kept: &dyn Fn(u32) -> Option<bool>, can_fly: &dyn Fn(u32) -> bool, allowed: bool, now: f64) -> Result<Vec<Answer>, String> {
    let op = here.iter().any(|p| p.id == who.id && p.op);
    let names: Vec<String> = here.iter().map(|p| p.name.clone()).collect();
    let cmd = match read(text, &Words { players: &names, op, cheats: true, everyone: true }) {
        Some(Ok(c)) => c,
        Some(Err(why)) => return Err(why.to_string()),
        None => return Err(String::new()),
    };
    let ops_only = || if op { Ok(()) } else { Err("Only ops can do that here.".to_string()) };
    let find = |name: &str| whom(here, &who, name);
    // younger players go to and are sent to nobody but by the world's host
    let host = owner == Some(who.id);
    let guarded = |p: &Player| if p.young && !host { Err(format!("You can't teleport to {}.", p.name)) } else { Ok(()) };
    match cmd {
        Command::Msg { to, words } => {
            let to = find(&to)?;
            chat.private(who, to, &words, allowed, now).map(|l| vec![Answer::Private(l)])
        }
        Command::Reply(words) => {
            let Some(last) = chat.replies.get(&who.id).copied() else { return Err("Nobody's sent you a private message yet.".into()) };
            let Some(to) = here.iter().find(|p| p.id == last) else { return Err("Whoever sent you that has left.".into()) };
            chat.private(who, to, &words, allowed, now).map(|l| vec![Answer::Private(l)])
        }
        Command::TpTo(name) => {
            chat.slow(who.id, now)?;
            let them = find(&name)?;
            if them.id == who.id {
                return Err("That's you.".into());
            }
            guarded(them)?;
            Ok(vec![Answer::Go { who: who.id, going: Going { name: them.name.clone(), at: them.pos, by: None } }])
        }
        Command::TpSend { name, to } => {
            chat.slow(who.id, now)?;
            let (them, to) = (find(&name)?, find(&to)?);
            if them.id == to.id {
                return Err(format!("{} is there already.", them.name));
            }
            if them.young && !host {
                return Err(format!("You can't teleport {}.", them.name));
            }
            guarded(to)?;
            let mut out = vec![Answer::Go { who: them.id, going: Going { name: to.name.clone(), at: to.pos, by: (them.id != who.id).then(|| who.name.chars().take(20).collect()) } }];
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("Sent {} to {}.", them.name, to.name) });
            }
            Ok(out)
        }
        Command::ModeOf { survival, name } => {
            let them = find(&name)?;
            let line = if survival { "survival" } else { "creative" };
            if Some(them.id) == owner {
                return Err(format!("{} is the world's host: their mode is their own.", them.name));
            }
            if kept(them.id) == Some(survival) {
                return Err(format!("{} is kept in {line} already.", them.name));
            }
            let mut out = vec![Answer::Powers { who: them.id, op: them.op, kept: Some(survival) }];
            if them.id != who.id {
                out.push(Answer::Tell { who: them.id, text: format!("{} keeps you in {line}.", who.name) });
                out.push(Answer::Tell { who: who.id, text: format!("{} is in {line} now.", them.name) });
            }
            Ok(out)
        }
        // an op kept in a mode changing their own (`local` sends it here)
        Command::Mode { survival } => {
            Ok(vec![Answer::Powers { who: who.id, op: true, kept: Some(survival) }])
        }
        Command::Op(name) => {
            let them = find(&name)?;
            if them.op {
                return Err(format!("{} is an op already.", them.name));
            }
            Ok(vec![Answer::Powers { who: them.id, op: true, kept: kept(them.id) }, Answer::Tell { who: who.id, text: format!("{} is an op until they leave.", them.name) }])
        }
        Command::Deop(name) => {
            let them = find(&name)?;
            if Some(them.id) == owner {
                return Err(format!("{} is the world's host, and always an op.", them.name));
            }
            if !them.op {
                return Err(format!("{} isn't an op.", them.name));
            }
            let mut out = vec![Answer::Powers { who: them.id, op: false, kept: kept(them.id) }];
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("{} isn't an op now.", them.name) });
            }
            Ok(out)
        }
        Command::Give { to, item, n } => {
            let them = find(&to)?;
            let Some(thing) = crate::items::by_name(&item) else {
                return Err(format!("There's no {} to give.", item.chars().take(30).collect::<String>()));
            };
            Ok(vec![Answer::Give { to: them.id, thing, n, by: who.id }])
        }
        Command::Kit(name) => Ok(vec![Answer::Kit { to: find(&name)?.id, by: who.id }]),
        Command::Heal(name) => Ok(vec![Answer::Vital { to: find(&name)?.id, by: who.id, feed: false }]),
        Command::Feed(name) => Ok(vec![Answer::Vital { to: find(&name)?.id, by: who.id, feed: true }]),
        Command::Fly { name, on } if !name.is_empty() => {
            ops_only()?;
            let them = find(&name)?;
            if them.op {
                return Err(format!("{} is an op, so can always fly.", them.name));
            }
            let now = can_fly(them.id);
            let want = on.unwrap_or(!now);
            if want == now {
                return Err(format!("{} {} fly already.", them.name, if now { "can" } else { "can't" }));
            }
            let mut out = vec![Answer::Fly { who: them.id, allowed: Some(want) }];
            let by: String = who.name.chars().take(20).collect();
            out.push(Answer::Tell { who: them.id, text: if want { format!("{by} lets you fly: double-tap Jump, or /fly.") } else { format!("{by} turned off your flying.") } });
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("{} {} fly now.", them.name, if want { "can" } else { "can't" }) });
            }
            Ok(out)
        }
        // younger players too: it only ever takes them to a block they put down
        Command::Home => {
            chat.slow(who.id, now)?;
            Ok(vec![Answer::Home { who: who.id }])
        }
        Command::Find => {
            chat.slow(who.id, now)?;
            Ok(vec![Answer::Find { who: who.id }])
        }
        Command::Lobby => {
            chat.slow(who.id, now)?;
            Ok(vec![Answer::Portal { who: who.id, to: crate::portals::LOBBY.into() }])
        }
        Command::World(to) => {
            chat.slow(who.id, now)?;
            Ok(vec![Answer::Portal { who: who.id, to }])
        }
        Command::Worlds => Ok(vec![Answer::Worlds { who: who.id }]),
        Command::Send { name, world } => {
            let them = find(&name)?;
            Ok(vec![Answer::Portal { who: them.id, to: world.clone() }, Answer::Tell { who: who.id, text: format!("Sending {} to {world}.", them.name) }])
        }
        Command::Time(how) => Ok(vec![Answer::Time { who: who.id, how }]),
        Command::Weather { kind, strength, seconds } => Ok(vec![Answer::Weather { who: who.id, kind, strength, seconds }]),
        Command::Season(how) => Ok(vec![Answer::Season { who: who.id, how }]),
        Command::AiList => {
            let line = |p: &Player| format!("{} at {}, {}, {}: {}", p.name, p.pos.x.round(), p.pos.y.round(), p.pos.z.round(), p.ai.as_deref().filter(|g| !g.is_empty()).unwrap_or("no word yet"));
            let ais: Vec<String> = here.iter().filter(|p| p.ai.is_some()).map(line).collect();
            Ok(vec![Answer::Tell { who: who.id, text: if ais.is_empty() { "No AI players here.".into() } else { ais.join("\n") } }])
        }
        Command::AiFind(name) => {
            let text = match here.iter().find(|p| p.name.eq_ignore_ascii_case(&name) || p.name.to_lowercase().starts_with(&name.to_lowercase())) {
                Some(p) => format!("{} is at {}, {}, {}.", p.name, p.pos.x.round(), p.pos.y.round(), p.pos.z.round()),
                None => format!("There's nobody called {name} here."),
            };
            Ok(vec![Answer::Tell { who: who.id, text }])
        }
        Command::AiControl(how) => Ok(vec![Answer::AiControl { who: who.id, how }]),
        // the player's own game runs the rest
        _ => Err(String::new()),
    }
}

/// The names of items and blocks that start with what's typed (or, with
/// none, contain it), once each, in the order of the Blocks sheet.
fn item_names(typed: &str) -> Vec<String> {
    let t = typed.trim().to_lowercase();
    let mut names: Vec<String> = vec![];
    for thing in crate::ui::guide_things("") {
        let n = crate::items::name(thing);
        if !names.iter().any(|x| x == n) {
            names.push(n.to_string());
        }
    }
    let starts: Vec<String> = names.iter().filter(|n| n.to_lowercase().starts_with(&t)).cloned().collect();
    if !starts.is_empty() || t.is_empty() {
        return starts;
    }
    names.into_iter().filter(|n| n.to_lowercase().contains(&t)).collect()
}

/// What could come at the end of `text`, a command being typed: where the
/// part being completed starts, and what it could be there.
pub fn candidates(text: &str, w: &Words) -> (usize, Vec<String>) {
    potluck_commands::candidates(&TREE, text, w)
}

/// Tab on `text`: finishes the word when one option fits, goes as far as
/// they agree, and otherwise says to show the options.
pub fn tab(text: &str, w: &Words) -> Tab {
    potluck_commands::tab(&TREE, text, w)
}

/// `text` with the option picked from the selector put in.
pub fn picked(text: &str, w: &Words, choice: &str) -> String {
    potluck_commands::picked(&TREE, text, w, choice)
}

impl Chat {
    /// The host's word on a private line from one player to another.
    pub fn private(&mut self, who: Speaker, to: &Player, text: &str, allowed: bool, now: f64) -> Result<Line, String> {
        if !allowed {
            return Err("Chat is off in this world.".into());
        }
        if who.young {
            return Err("Younger players chat with quick lines, for everyone to see.".into());
        }
        if to.id == who.id {
            return Err("That's you.".into());
        }
        if to.young {
            return Err(format!("{} can't get private messages.", to.name));
        }
        let text = tidy(text);
        if text.is_empty() {
            return Err(format!("Write something for {} after their name.", to.name));
        }
        self.slow(who.id, now)?;
        let line = Line {
            id: self.take_id(),
            name: who.name.chars().take(20).collect(),
            from: Source::Player(who.id),
            text: self.mask(&text),
            place: None,
            young: false,
            to: Some(To { id: to.id, name: to.name.chars().take(20).collect() }),
            at: crate::hosting::now(),
        };
        self.replies.insert(to.id, who.id);
        Ok(line)
    }
}
