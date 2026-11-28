//! Commands in chat, as Minecraft has them: a line that starts with a
//! slash does something instead of going to everyone. A few, kept simple:
//!
//! - `/msg NAME words` (or `/tell`, `/w`): only NAME sees them, and you.
//! - `/r words`: answers whoever last sent you a private message.
//! - `/tp X Y Z`, `/tp X Z` (on the ground there) or `/tp NAME`: go there.
//!   `~` is where you are along that way, `~5` five blocks on from it.
//! - `/gamemode survival` or `/gamemode creative`.
//! - `/help`: these.
//!
//! And for ops:
//!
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
    ("/tp X Y Z  or  /tp NAME", "go there, while building"),
    ("/gamemode survival  or  creative", "switch, as in Settings"),
    ("/gamemode spectator", "float and watch; survival or creative ends it"),
];

/// What ops can do too, for their `/help`.
pub const OPS: &[(&str, &str)] = &[
    ("/tp NAME OTHER", "sends NAME to OTHER; ops go anywhere"),
    ("/gamemode MODE NAME", "keeps NAME in that mode"),
    ("/op NAME  or  /deop NAME", "makes them an op, or not"),
];

/// What the player's own game needs to run a command.
pub struct Here<'a> {
    pub chat: &'a mut Chat,
    pub settings: &'a mut crate::settings::Settings,
    pub me: &'a crate::player::Me,
    pub travel: &'a mut Travel,
    pub toasts: &'a mut crate::ui::Toasts,
    /// What a trip goes by here: (survival, whether the world lets this
    /// player go), from `Net::trip_rules`.
    pub trips: (bool, bool),
    /// This player is an op, with others to be one among (not alone).
    pub op: bool,
    /// The mode the world keeps this player in, if it does.
    pub kept: Option<bool>,
    /// Seconds since the game started.
    pub now: f64,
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
pub fn local(cmd: Result<Command, String>, text: &str, h: Here) {
    let cmd = match cmd {
        Ok(c) => c,
        Err(why) => return h.toasts.push(why),
    };
    match cmd {
        Command::Help => {
            let ops = if h.op { OPS } else { &[] };
            for (how, what) in HELP.iter().chain(ops) {
                h.chat.note(how, what, h.now);
            }
        }
        Command::Spectate if h.kept.is_some() && !h.op => h.toasts.push(kept_line(h.settings.survival)),
        Command::Spectate => {
            h.settings.spectator = true;
            h.toasts.push("Spectator: you float and watch. /gamemode creative or survival ends it.");
        }
        Command::Mode { survival } if h.settings.spectator => {
            h.settings.spectator = false;
            h.settings.survival = survival;
            h.settings.save();
            h.toasts.push(if survival { "Survival: health, and blocks that run out." } else { "Creative: build with everything." });
        }
        Command::Mode { survival } if survival == h.settings.survival => h.toasts.push(if survival { "You're in survival already." } else { "You're in creative already." }),
        // kept in a mode: only ops change it, through the host
        Command::Mode { .. } if h.kept.is_some() && !h.op => h.toasts.push(kept_line(h.settings.survival)),
        Command::Mode { .. } if h.kept.is_some() => h.chat.out.push(Say { text: text.into(), place: None }),
        Command::Mode { survival } => {
            h.settings.survival = survival;
            h.settings.save();
            h.toasts.push(if survival { "Survival: health, and blocks that run out." } else { "Creative: build with everything." });
        }
        Command::Tp(x, y, z) => {
            let p = h.me.pos;
            let to = Vec3::new(x.of(p.x), y.map_or(p.y, |y| y.of(p.y)), z.of(p.z));
            let edge = (crate::world::BORDER - 2) as f32;
            if to.x.abs() > edge || to.z.abs() > edge {
                return h.toasts.push("That's past the edge of the world.");
            }
            let name = match y {
                Some(_) => format!("{}, {}, {}", to.x.floor(), to.y.floor(), to.z.floor()),
                None => format!("{}, {}", to.x.floor(), to.z.floor()),
            };
            match may_go(&Goal::Spot, h.trips.0, h.trips.1, h.me.riding.is_some(), h.travel.rest) {
                // with a height, there if it's clear; without, on the ground
                Ok(wait) => h.travel.start(h.me, to, y.is_some(), &name, wait),
                Err(why) => h.toasts.push(why),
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
            Err(why) => h.toasts.push(why),
        },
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
pub fn host(chat: &mut Chat, who: Speaker, text: &str, here: &[Player], owner: Option<u32>, kept: &dyn Fn(u32) -> Option<bool>, allowed: bool, now: f64) -> Result<Vec<Answer>, String> {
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
        // the player's own game runs the rest
        _ => Err(String::new()),
    }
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
