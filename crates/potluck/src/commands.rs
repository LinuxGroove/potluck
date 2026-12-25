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

use bevy::prelude::*;

use crate::chat::{tidy, Chat, Line, Say, Source, Speaker, To};
use crate::waypoints::{may_go, Goal, Travel};

/// What a command asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Help,
    /// What follows `/msg`: a name, then the words.
    Msg(String),
    /// What follows `/r`: the words.
    Reply(String),
    Party(String),
    /// To a place: x, then y if given, then z.
    Tp(Coord, Option<Coord>, Coord),
    /// To a player, by name; or, for ops, one player to another.
    TpTo(String),
    Mode { survival: bool },
    /// Watching: float through everything and touch nothing.
    Spectate,
    /// Keeps someone in a mode (ops).
    ModeOf { survival: bool, name: String },
    /// Makes someone an op (ops).
    Op(String),
    /// Makes someone not an op (ops).
    Deop(String),
    /// What follows `/give`: a name, an item and how many (ops).
    Give(String),
    /// The world's starting kit, for a name or yourself (ops).
    Kit(String),
    /// Full health, for a name or yourself (ops).
    Heal(String),
    /// A full belly, for a name or yourself (ops).
    Feed(String),
    /// Flying: your own (no name), or whether an op lets someone fly.
    Fly { name: String, on: Option<bool> },
    /// What follows `/time`, `/weather` and `/season` (ops).
    Time(String),
    Weather(String),
    Season(String),
    /// What follows `/ai`: `list` or `find NAME` (ops).
    Ai(String),
    /// Home: to the player's own Hearthstone (the Hearths creation).
    Home,
    /// Find: what the chests, crates and barrels near the player hold (the
    /// Storage creation).
    Find,
    /// On a server of many worlds: back to the Lobby, the worlds there, one
    /// of them by name, or (ops) send someone to one: "NAME WORLD".
    Lobby,
    Worlds,
    World(String),
    Send(String),
}

/// One coordinate of `/tp`: a block, or blocks on from where you are (`~`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coord {
    At(f32),
    On(f32),
}

impl Coord {
    fn parse(s: &str) -> Option<Coord> {
        let (on, n) = match s.strip_prefix('~') {
            Some("") => return Some(Coord::On(0.0)),
            Some(rest) => (true, rest),
            None => (false, s),
        };
        // "inf" and "nan" parse as numbers, and go nowhere
        let v = n.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 1e7)?;
        Some(if on { Coord::On(v) } else { Coord::At(v) })
    }

    /// Where it is, from where you are along the same way.
    pub fn of(self, here: f32) -> f32 {
        match self {
            Coord::At(v) => v,
            Coord::On(d) => here + d,
        }
    }
}

const TP: &str = "/tp X Y Z, /tp X Z or /tp NAME";
const KIT: &str = "/kit [NAME]: gives NAME (or you) the world's starting kit again. Ops only.";
const GIVE: &str = "/give NAME ITEM [QUANTITY]: puts them in NAME's pockets. Ops only.";
const TIME: &str = "/time set day|noon|night|midnight|TICKS, /time add TICKS or /time query. A day is 24000 ticks, or 20 minutes; 30s and 0.5d work too. Ops only.";
const WEATHER: &str = "/weather clear|rain|thunder|snow|fog|cloudy [TIME]. Ops only.";
const SEASON: &str = "/season set spring|summer|autumn|winter|auto, or /season query. Ops only.";
const MODES: &str = "/gamemode survival, creative or spectator";

/// What these words ask for, if they're a command: None when they don't
/// start with a slash, so they're for chat.
pub fn parse(text: &str) -> Option<Result<Command, String>> {
    let rest = text.trim().strip_prefix('/')?;
    let (word, args) = match rest.split_once(char::is_whitespace) {
        Some((w, a)) => (w, a.trim()),
        None => (rest, ""),
    };
    Some(match word.to_lowercase().as_str() {
        "help" | "?" => Ok(Command::Help),
        "msg" | "tell" | "w" | "whisper" if args.is_empty() => Err("/msg NAME words: only they see them.".into()),
        "msg" | "tell" | "w" | "whisper" => Ok(Command::Msg(args.into())),
        "r" | "reply" if args.is_empty() => Err("/r words: an answer to whoever last sent you a private message.".into()),
        "r" | "reply" => Ok(Command::Reply(args.into())),
        "p" | "party" if args.is_empty() => Err("/p words: only your party sees them.".into()),
        "p" | "party" => Ok(Command::Party(args.into())),
        "tp" | "teleport" => {
            let parts: Vec<&str> = args.split_whitespace().collect();
            let coords: Option<Vec<Coord>> = parts.iter().map(|p| Coord::parse(p)).collect();
            match (parts.len(), coords) {
                (0, _) => Err(TP.into()),
                (2, Some(c)) => Ok(Command::Tp(c[0], None, c[1])),
                (3, Some(c)) => Ok(Command::Tp(c[0], Some(c[1]), c[2])),
                (n, Some(_)) if n > 3 => Err(TP.into()),
                // one word or more, not all numbers: a name, which may have spaces
                _ => Ok(Command::TpTo(args.into())),
            }
        }
        "gamemode" => {
            let (mode, name) = match args.split_once(char::is_whitespace) {
                Some((m, n)) => (m, n.trim()),
                None => (args, ""),
            };
            if name.is_empty() && matches!(mode.to_lowercase().as_str(), "spectator" | "sp" | "3") {
                return Some(Ok(Command::Spectate));
            }
            let survival = match mode.to_lowercase().as_str() {
                "survival" | "s" | "0" => Some(true),
                "creative" | "c" | "1" => Some(false),
                _ => None,
            };
            match (survival, name) {
                (Some(survival), "") => Ok(Command::Mode { survival }),
                (Some(survival), name) => Ok(Command::ModeOf { survival, name: name.into() }),
                (None, _) if args.is_empty() => Err(format!("{MODES}.")),
                (None, _) => Err(format!("Potluck has survival and creative: {MODES}.")),
            }
        }
        "home" => Ok(Command::Home),
        "find" => Ok(Command::Find),
        "lobby" | "hub" => Ok(Command::Lobby),
        "worlds" => Ok(Command::Worlds),
        "world" | "server" if args.is_empty() => Err("/world NAME: off to that world. /worlds lists them.".into()),
        "world" | "server" => Ok(Command::World(args.into())),
        "send" if args.is_empty() => Err("/send NAME WORLD: sends them through that world's portal.".into()),
        "send" => Ok(Command::Send(args.into())),
        "give" if args.is_empty() => Err(GIVE.into()),
        "give" => Ok(Command::Give(args.into())),
        "kit" => Ok(Command::Kit(args.into())),
        "heal" => Ok(Command::Heal(args.into())),
        "feed" => Ok(Command::Feed(args.into())),
        "fly" => {
            let mut parts: Vec<&str> = args.split_whitespace().collect();
            let on = match parts.last().map(|w| w.to_lowercase()).as_deref() {
                Some("on" | "true") => Some(true),
                Some("off" | "false") => Some(false),
                _ => None,
            };
            if on.is_some() {
                parts.pop();
            }
            Ok(Command::Fly { name: parts.join(" "), on })
        }
        "time" if args.is_empty() => Err(TIME.into()),
        "time" => Ok(Command::Time(args.into())),
        "weather" if args.is_empty() => Err(WEATHER.into()),
        "weather" => Ok(Command::Weather(args.into())),
        "season" if args.is_empty() => Err(SEASON.into()),
        "season" => Ok(Command::Season(args.into())),
        "ai" if args.is_empty() => Err(AI.into()),
        "ai" => Ok(Command::Ai(args.into())),
        "op" if args.is_empty() => Err("/op NAME: makes them an op until they leave.".into()),
        "op" => Ok(Command::Op(args.into())),
        "deop" if args.is_empty() => Err("/deop NAME: makes them not an op.".into()),
        "deop" => Ok(Command::Deop(args.into())),
        "" => Err("Type a command after the slash. /help lists them.".into()),
        other => Err(format!("There's no /{}. /help lists the commands.", other.chars().take(20).collect::<String>())),
    })
}

/// The commands, for `/help`: (how to type it, what it does).
pub const HELP: &[(&str, &str)] = &[
    ("/msg NAME words", "only they see them"),
    ("/r words", "answers the last private message"),
    ("/p words", "only your party sees them, wherever they are"),
    ("/tp X Y Z  or  /tp NAME", "go there, while building"),
    ("/gamemode survival  or  creative", "switch, as in Settings"),
    ("/gamemode spectator", "float and watch; survival or creative ends it"),
    ("/fly  or  /fly on|off", "fly, or land; creative, or when an op says"),
    ("/find", "look in the chests near you for something, and put things away"),
    ("/home", "back to your Hearthstone, after a short wait"),
    ("/lobby, /worlds  or  /world NAME", "on a server of many worlds: the Lobby, the list, or off to one"),
];

/// What ops can do too, for their `/help`.
pub const OPS: &[(&str, &str)] = &[
    ("/tp NAME OTHER", "sends NAME to OTHER; ops go anywhere"),
    ("/gamemode MODE NAME", "keeps NAME in that mode"),
    ("/op NAME  or  /deop NAME", "makes them an op, or not"),
    ("/give NAME ITEM [N]", "puts N of an item in their pockets"),
    ("/kit [NAME]", "gives them the world's starting kit"),
    ("/heal [NAME]", "fills their health"),
    ("/feed [NAME]", "fills their hunger"),
    ("/fly NAME [on|off]", "lets them fly, or not"),
    ("/send NAME WORLD", "sends them through that world's portal"),
    ("/time set day|noon|night|midnight|N", "sets the time of day (a day is 24000 ticks, 20 minutes); add N, or query"),
    ("/weather clear|rain|thunder [TIME]", "sets the weather; also snow, fog, cloudy"),
    ("/season set spring|summer|autumn|winter", "sets the season; auto goes by the days again"),
];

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

/// What the world keeping someone in a mode says.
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

/// Whether a command changes the game itself (the mode, where you are, the
/// time, what you have): what a world with cheats off leaves out.
pub fn is_cheat(cmd: &Command) -> bool {
    matches!(cmd, Command::Mode { .. } | Command::ModeOf { .. } | Command::Spectate | Command::Tp(..) | Command::TpTo(_) | Command::Give(_) | Command::Kit(_) | Command::Heal(_) | Command::Feed(_) | Command::Time(_) | Command::Weather(_) | Command::Season(_) | Command::Ai(_) | Command::Op(_) | Command::Deop(_))
}

pub fn kept_line(survival: bool) -> &'static str {
    if survival {
        "This world keeps you in survival."
    } else {
        "This world keeps you in creative."
    }
}

/// Runs a command typed on this game: what it can do itself, and what it
/// asks the host for (through chat, as a line would go).
pub fn local(cmd: Result<Command, String>, text: &str, mut h: Here) {
    let cmd = match cmd {
        Ok(c) => c,
        Err(why) => return h.say(why),
    };
    if !h.cheats && is_cheat(&cmd) {
        return h.say("Cheats are off in this world.");
    }
    match cmd {
        Command::Help => {
            let ops = if h.op { OPS } else { &[] };
            for (how, what) in HELP.iter().chain(ops) {
                h.chat.note(how, what, h.now);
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
        // an op may be sending someone else: the host says, and `found` checks
        Command::TpTo(_) if h.op => {
            h.chat.asked = true;
            h.chat.out.push(Say { text: text.into(), place: None });
        }
        Command::TpTo(_) => match may_go(&Goal::Player, h.trips.0, h.trips.1, h.me.riding.is_some(), h.travel.rest) {
            // only the host knows where everyone is: ask it
            Ok(_) => {
                h.chat.asked = true;
                h.chat.out.push(Say { text: text.into(), place: None });
            }
            Err(why) => h.say(why),
        },
        Command::Time(_) | Command::Weather(_) | Command::Season(_) if !h.op => h.say("Only ops can do that here."),
        Command::Time(_) | Command::Weather(_) | Command::Season(_) => h.chat.out.push(Say { text: text.into(), place: None }),
        Command::Ai(_) if !h.op => h.say("Only ops can do that here."),
        Command::Ai(_) => h.chat.out.push(Say { text: text.into(), place: None }),
        // the host hands it to the Hearths creation, which knows where home is
        Command::Home | Command::Find | Command::Lobby | Command::Worlds | Command::World(_) => h.chat.out.push(Say { text: text.into(), place: None }),
        Command::Send(_) if !h.op => h.say("Only ops can do that here."),
        Command::Send(_) => h.chat.out.push(Say { text: text.into(), place: None }),
        Command::Give(_) if !h.op => h.say("Only ops can do that here."),
        Command::Give(_) => h.chat.out.push(Say { text: text.into(), place: None }),
        Command::Kit(_) if !h.op => h.say("Only ops can do that here."),
        Command::Kit(_) => h.chat.out.push(Say { text: text.into(), place: None }),
        Command::Heal(_) | Command::Feed(_) if !h.op => h.say("Only ops can do that here."),
        Command::Heal(_) | Command::Feed(_) => h.chat.out.push(Say { text: text.into(), place: None }),
        // someone else's flying is an op's to say (naming yourself is /fly)
        Command::Fly { name, on } if !name.is_empty() && !name.eq_ignore_ascii_case(h.settings.name.trim()) => {
            if h.op {
                h.chat.out.push(Say { text: text.into(), place: None });
            } else {
                let _ = on;
                h.say("Only ops can change someone else's flying. /fly alone is yours.");
            }
        }
        Command::Fly { on, .. } if h.settings.spectator => {
            let _ = on;
            h.say("Spectators already float. /gamemode creative or survival ends it.");
        }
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
        Command::Msg(_) | Command::Reply(_) | Command::ModeOf { .. } | Command::Op(_) | Command::Deop(_) => h.chat.out.push(Say { text: text.into(), place: None }),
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

/// A span as Minecraft writes it: `100` or `100t` ticks, `5s` seconds,
/// `0.5d` days.
fn span(s: &str) -> Option<f32> {
    let s = s.to_lowercase();
    let (n, per) = match s.chars().last()? {
        'd' => (&s[..s.len() - 1], DAY_TICKS),
        's' => (&s[..s.len() - 1], 20.0),
        't' => (&s[..s.len() - 1], 1.0),
        _ => (&s[..], 1.0),
    };
    n.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 1e7).map(|v| v * per)
}

/// The time of day for a tick count, as the clock holds it.
pub fn clock_of(ticks: f32) -> f32 {
    (0.25 + ticks / DAY_TICKS).rem_euclid(1.0)
}

/// The tick count of the day for the clock's time.
pub fn ticks_of(time: f32) -> u32 {
    ((time - 0.25).rem_euclid(1.0) * DAY_TICKS).round() as u32 % DAY_TICKS as u32
}

pub(crate) fn time_how(rest: &str) -> Result<TimeHow, String> {
    let words: Vec<String> = rest.split_whitespace().map(|w| w.to_lowercase()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["set", v] => {
            let ticks = match *v {
                "day" => 1000.0,
                "noon" => 6000.0,
                "night" => 13000.0,
                "midnight" => 18000.0,
                "sunrise" => 0.0,
                "sunset" => 12000.0,
                v => span(v).filter(|t| *t >= 0.0).ok_or(TIME)?,
            };
            Ok(TimeHow::Set(clock_of(ticks)))
        }
        ["add", v] => {
            let ticks = span(v).ok_or(TIME)?;
            Ok(TimeHow::Add((ticks / DAY_TICKS).rem_euclid(1.0)))
        }
        ["query"] | ["query", "daytime"] => Ok(TimeHow::Query),
        _ => Err(TIME.into()),
    }
}

pub(crate) fn weather_of(rest: &str) -> Result<(crate::sky::Kind, f32, Option<f32>), String> {
    use crate::sky::Kind;
    let words: Vec<&str> = rest.split_whitespace().collect();
    let (kind, strength) = match words.first().map(|w| w.to_lowercase()).as_deref() {
        Some("clear") => (Kind::Clear, 0.0),
        Some("rain") => (Kind::Rain, 0.7),
        Some("thunder" | "storm") => (Kind::Storm, 1.0),
        Some("snow") => (Kind::Snow, 0.7),
        Some("fog") => (Kind::Fog, 0.7),
        Some("cloudy") => (Kind::Cloudy, 0.6),
        _ => return Err(WEATHER.into()),
    };
    let seconds = match words.get(1) {
        None => None,
        Some(d) if words.len() == 2 => {
            let ticks = span(d).filter(|t| *t >= 1.0 && *t <= 1_000_000.0).ok_or("The time is 1 to 1000000 ticks: 100, 30s or 0.5d.")?;
            Some(ticks / 20.0)
        }
        _ => return Err(WEATHER.into()),
    };
    Ok((kind, strength, seconds))
}

fn season_how(rest: &str) -> Result<SeasonHow, String> {
    use crate::sky::Season;
    let words: Vec<String> = rest.split_whitespace().map(|w| w.to_lowercase()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (name, ok) = match words.as_slice() {
        ["query"] => return Ok(SeasonHow::Query),
        ["set", n] => (*n, true),
        [n] => (*n, true),
        _ => ("", false),
    };
    match name {
        "auto" | "calendar" if ok => Ok(SeasonHow::Auto),
        "fall" if ok => Ok(SeasonHow::Set(Season::Autumn)),
        n => Season::named(n).filter(|_| ok).map(SeasonHow::Set).ok_or_else(|| SEASON.into()),
    }
}

/// Who a command names at the start of `text`, among those here: the
/// longest name the text starts with, as whole words and in any case, so
/// names with spaces work. Returns them and the words after.
pub fn named<'a>(here: &'a [Player], text: &'a str) -> Result<(&'a Player, &'a str), String> {
    let text = text.trim();
    let mut cuts: Vec<usize> = text.char_indices().filter(|(_, c)| c.is_whitespace()).map(|(i, _)| i).collect();
    cuts.push(text.len());
    for &cut in cuts.iter().rev() {
        let name = text[..cut].trim().to_lowercase();
        let found: Vec<&Player> = here.iter().filter(|p| !p.name.trim().is_empty() && p.name.trim().to_lowercase() == name).collect();
        match found.len() {
            0 => continue,
            1 => return Ok((found[0], text[cut..].trim())),
            n => return Err(format!("{n} players here are called {}.", found[0].name)),
        }
    }
    let first: String = text.split_whitespace().next().unwrap_or("").chars().take(20).collect();
    Err(format!("Nobody called {first} is here."))
}

/// The host's word on a command a player sent: what to do, or why not
/// (empty when there's nothing to say). `owner` is the host's own player,
/// if it has one (a server hasn't); `kept` is the mode each player is kept
/// in, by id.
/// `/heal` and `/feed`: whoever is named, or the one who typed them.
fn vital(here: &[Player], who: Speaker, rest: &str, feed: bool, allowed: Result<(), String>) -> Result<Vec<Answer>, String> {
    allowed?;
    let usage = if feed { "/feed [NAME]: fills their hunger." } else { "/heal [NAME]: fills their health." };
    let them = if rest.trim().is_empty() {
        here.iter().find(|p| p.id == who.id).ok_or_else(|| usage.to_string())?
    } else {
        named(here, rest).map_err(|e| format!("{e} {usage}"))?.0
    };
    Ok(vec![Answer::Vital { to: them.id, by: who.id, feed }])
}

pub fn host(chat: &mut Chat, who: Speaker, text: &str, here: &[Player], owner: Option<u32>, kept: &dyn Fn(u32) -> Option<bool>, can_fly: &dyn Fn(u32) -> bool, allowed: bool, now: f64) -> Result<Vec<Answer>, String> {
    let cmd = match parse(text) {
        Some(Ok(c)) => c,
        Some(Err(why)) => return Err(why),
        None => return Err(String::new()),
    };
    let op = here.iter().any(|p| p.id == who.id && p.op);
    let ops_only = || if op { Ok(()) } else { Err("Only ops can do that here.".to_string()) };
    match cmd {
        Command::Msg(rest) => {
            let (to, words) = named(here, &rest)?;
            chat.private(who, to, words, allowed, now).map(|l| vec![Answer::Private(l)])
        }
        Command::Reply(words) => {
            let Some(last) = chat.replies.get(&who.id).copied() else { return Err("Nobody's sent you a private message yet.".into()) };
            let Some(to) = here.iter().find(|p| p.id == last) else { return Err("Whoever sent you that has left.".into()) };
            chat.private(who, to, &words, allowed, now).map(|l| vec![Answer::Private(l)])
        }
        Command::TpTo(names) => {
            chat.slow(who.id, now)?;
            let (them, rest) = named(here, &names)?;
            // younger players go to and are sent to nobody but by the world's host
            let host = owner == Some(who.id);
            let guarded = |p: &Player| if p.young && !host { Err(format!("You can't teleport to {}.", p.name)) } else { Ok(()) };
            if rest.is_empty() {
                if them.id == who.id {
                    return Err("That's you.".into());
                }
                guarded(them)?;
                return Ok(vec![Answer::Go { who: who.id, going: Going { name: them.name.clone(), at: them.pos, by: None } }]);
            }
            ops_only()?;
            let (to, more) = named(here, rest)?;
            if !more.is_empty() {
                return Err(format!("{TP}, or /tp NAME OTHER."));
            }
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
            ops_only()?;
            let (them, _) = named(here, &name)?;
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
            ops_only()?;
            Ok(vec![Answer::Powers { who: who.id, op: true, kept: Some(survival) }])
        }
        Command::Op(name) => {
            ops_only()?;
            let (them, _) = named(here, &name)?;
            if them.op {
                return Err(format!("{} is an op already.", them.name));
            }
            Ok(vec![Answer::Powers { who: them.id, op: true, kept: kept(them.id) }, Answer::Tell { who: who.id, text: format!("{} is an op until they leave.", them.name) }])
        }
        Command::Deop(name) => {
            ops_only()?;
            let (them, _) = named(here, &name)?;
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
        Command::Give(rest) => {
            ops_only()?;
            let (them, tail) = named(here, &rest).map_err(|e| format!("{e} {GIVE}"))?;
            let (item, n) = match tail.rsplit_once(char::is_whitespace) {
                Some((item, n)) if n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => (item.trim(), n.parse::<u32>().unwrap_or(u32::MAX)),
                _ => (tail, 1),
            };
            if item.is_empty() {
                return Err(GIVE.into());
            }
            let Some(thing) = crate::items::by_name(item) else {
                return Err(format!("There's no {} to give.", item.chars().take(30).collect::<String>()));
            };
            if n == 0 || n > MAX_GIVE {
                return Err(format!("Give between 1 and {MAX_GIVE} at a time."));
            }
            Ok(vec![Answer::Give { to: them.id, thing, n, by: who.id }])
        }
        Command::Kit(rest) => {
            ops_only()?;
            let them = if rest.trim().is_empty() {
                here.iter().find(|p| p.id == who.id).ok_or_else(|| KIT.to_string())?
            } else {
                named(here, &rest).map_err(|e| format!("{e} {KIT}"))?.0
            };
            Ok(vec![Answer::Kit { to: them.id, by: who.id }])
        }
        Command::Heal(rest) => vital(here, who, &rest, false, ops_only()),
        Command::Feed(rest) => vital(here, who, &rest, true, ops_only()),
        Command::Fly { name, on } if !name.is_empty() => {
            ops_only()?;
            let (them, _) = named(here, &name)?;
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
        Command::Send(rest) => {
            ops_only()?;
            let (them, to) = named(here, &rest)?;
            if to.trim().is_empty() {
                return Err("/send NAME WORLD: sends them through that world's portal.".into());
            }
            Ok(vec![Answer::Portal { who: them.id, to: to.trim().into() }, Answer::Tell { who: who.id, text: format!("Sending {} to {}.", them.name, to.trim()) }])
        }
        Command::Time(rest) => {
            ops_only()?;
            Ok(vec![Answer::Time { who: who.id, how: time_how(&rest)? }])
        }
        Command::Weather(rest) => {
            ops_only()?;
            let (kind, strength, seconds) = weather_of(&rest)?;
            Ok(vec![Answer::Weather { who: who.id, kind, strength, seconds }])
        }
        Command::Season(rest) => {
            ops_only()?;
            Ok(vec![Answer::Season { who: who.id, how: season_how(&rest)? }])
        }
        Command::Ai(rest) => {
            ops_only()?;
            let mut words = rest.split_whitespace();
            let ais: Vec<&Player> = here.iter().filter(|p| p.ai.is_some()).collect();
            let line = |p: &Player| format!("{} at {}, {}, {}: {}", p.name, p.pos.x.round(), p.pos.y.round(), p.pos.z.round(), p.ai.as_deref().filter(|g| !g.is_empty()).unwrap_or("no word yet"));
            let text = match words.next().map(|w| w.to_lowercase()).as_deref() {
                Some("list") => {
                    if ais.is_empty() {
                        "No AI players here.".to_string()
                    } else {
                        ais.iter().map(|p| line(p)).collect::<Vec<_>>().join("\n")
                    }
                }
                Some("find") => {
                    let name = words.collect::<Vec<_>>().join(" ");
                    match here.iter().find(|p| p.name.eq_ignore_ascii_case(&name) || p.name.to_lowercase().starts_with(&name.to_lowercase())) {
                        Some(p) => format!("{} is at {}, {}, {}.", p.name, p.pos.x.round(), p.pos.y.round(), p.pos.z.round()),
                        None => format!("There's nobody called {name} here."),
                    }
                }
                Some(w) if matches!(w, "pause" | "resume" | "stop") => {
                    let how = match w {
                        "pause" => "pause",
                        "resume" => "resume",
                        _ => "stop",
                    };
                    return Ok(vec![Answer::AiControl { who: who.id, how }]);
                }
                _ => return Err(AI.into()),
            };
            Ok(vec![Answer::Tell { who: who.id, text }])
        }
        // the player's own game runs the rest
        _ => Err(String::new()),
    }
}

/// The most `/give` puts in at once.
pub const MAX_GIVE: u32 = 999;

/// What tab completion goes by.
pub struct Words<'a> {
    /// Everyone in the world, by name.
    pub players: &'a [String],
    /// This player is an op.
    pub op: bool,
}

const AI: &str = "/ai list: where every AI player is and what it's doing. /ai find NAME: where any player is. /tp NAME OTHER sends one. /ai pause, /ai resume and /ai stop hold, free or send away the AI players.";
const COMMANDS: &[&str] = &["/find", "/fly", "/gamemode", "/help", "/home", "/msg", "/p", "/r", "/tp"];
const OP_COMMANDS: &[&str] = &["/ai", "/deop", "/give", "/kit", "/op", "/season", "/time", "/weather"];
const QUANTITIES: &[&str] = &["1", "5", "10", "32", "64"];

/// What follows a player's name at the start of `rest`, when it starts with
/// one (the longest, as whole words, in any case) and a space.
fn after_player<'a>(rest: &'a str, players: &[String]) -> Option<&'a str> {
    let lower = rest.to_lowercase();
    players
        .iter()
        .filter(|p| !p.trim().is_empty())
        .filter(|p| {
            let n = p.trim().to_lowercase();
            lower.starts_with(&n) && lower[n.len()..].starts_with(char::is_whitespace)
        })
        .max_by_key(|p| p.trim().len())
        .map(|p| rest[p.trim().len()..].trim_start())
}

fn starting(options: impl IntoIterator<Item = impl AsRef<str>>, typed: &str) -> Vec<String> {
    let t = typed.to_lowercase();
    options.into_iter().map(|o| o.as_ref().to_string()).filter(|o| o.to_lowercase().starts_with(&t)).collect()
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
    if !text.starts_with('/') {
        return (0, vec![]);
    }
    let Some((cmd, rest)) = text[1..].split_once(char::is_whitespace) else {
        let all = COMMANDS.iter().chain(if w.op { OP_COMMANDS } else { &[] });
        return (0, starting(all, text));
    };
    let rest = rest.trim_start();
    let base = text.len() - rest.len();
    let players = |typed: &str| starting(w.players, typed);
    match cmd.to_lowercase().as_str() {
        "give" if w.op => match after_player(rest, w.players) {
            None => (base, players(rest)),
            Some(tail) => {
                let at = text.len() - tail.len();
                if tail.ends_with(char::is_whitespace) && crate::items::by_name(tail.trim_end()).is_some() {
                    (text.len(), QUANTITIES.iter().map(|q| q.to_string()).collect())
                } else {
                    (at, item_names(tail))
                }
            }
        },
        "fly" => match after_player(rest, w.players).filter(|_| w.op) {
            Some(_) => (text.len(), vec!["on".into(), "off".into()]),
            None if w.op => (base, players(rest).into_iter().chain(starting(["on", "off"], rest)).collect()),
            None => (base, starting(["on", "off"], rest)),
        },
        "msg" | "tell" | "w" | "whisper" | "op" | "deop" => match after_player(rest, w.players) {
            Some(_) => (text.len(), vec![]),
            None => (base, players(rest)),
        },
        "time" if w.op => match rest.split_once(char::is_whitespace) {
            None => (base, starting(["set", "add", "query"], rest)),
            Some(("set", v)) => (text.len() - v.trim_start().len(), starting(["day", "noon", "night", "midnight", "sunrise", "sunset"], v.trim_start())),
            Some(_) => (text.len(), vec![]),
        },
        "weather" if w.op => match rest.split_once(char::is_whitespace) {
            None => (base, starting(["clear", "rain", "thunder", "snow", "fog", "cloudy"], rest)),
            Some(_) => (text.len(), vec![]),
        },
        "season" if w.op => match rest.split_once(char::is_whitespace) {
            None => (base, starting(["set", "query"], rest)),
            Some(("set", v)) => (text.len() - v.trim_start().len(), starting(["spring", "summer", "autumn", "winter", "auto"], v.trim_start())),
            Some(_) => (text.len(), vec![]),
        },
        "tp" | "teleport" => match after_player(rest, w.players) {
            Some(tail) if w.op => (text.len() - tail.len(), players(tail)),
            Some(_) => (text.len(), vec![]),
            None => (base, players(rest)),
        },
        "gamemode" => match rest.split_once(char::is_whitespace) {
            None => (base, starting(["survival", "creative", "spectator"], rest)),
            Some((_, name)) if w.op => (text.len() - name.trim_start().len(), players(name.trim_start())),
            Some(_) => (text.len(), vec![]),
        },
        _ => (text.len(), vec![]),
    }
}

/// What Tab does in the chat field.
#[derive(Debug, PartialEq)]
pub enum Tab {
    /// The field says this now: a word finished, or as far as the options agree.
    Text(String),
    /// There's a choice: a selector lists the options.
    Pick,
    /// Nothing to complete here.
    Nothing,
}

/// Tab on `text`: finishes the word when one option fits, goes as far as
/// they agree, and otherwise says to show the options.
pub fn tab(text: &str, w: &Words) -> Tab {
    let (start, options) = candidates(text, w);
    match options.len() {
        0 => Tab::Nothing,
        1 => Tab::Text(format!("{}{} ", &text[..start], options[0])),
        _ => {
            let first: Vec<char> = options[0].chars().collect();
            let mut len = first.len();
            for o in &options[1..] {
                len = len.min(first.iter().zip(o.chars()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count());
            }
            if len > text[start..].chars().count() {
                Tab::Text(format!("{}{}", &text[..start], first[..len].iter().collect::<String>()))
            } else {
                Tab::Pick
            }
        }
    }
}

/// `text` with the option picked from the selector put in.
pub fn picked(text: &str, w: &Words, choice: &str) -> String {
    let (start, _) = candidates(text, w);
    format!("{}{} ", &text[..start], choice)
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
