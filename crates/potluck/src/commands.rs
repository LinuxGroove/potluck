//! Commands in chat, as Minecraft has them: a line that starts with a
//! slash does something instead of going to everyone. `TREE` is every
//! command: what's typed, who may, what `/help` and Tab say, and what goes
//! wrong all come from it (`crates/commands` reads lines by it, and
//! docs/commands-plan.md is where it's going).
//!
//! A command never lets a player do what the menus don't: `/tp` follows
//! the map's rules (`waypoints::may_go`: anywhere at once while building,
//! not in survival, and nowhere where the world turned teleporting off),
//! and `/gamemode` is the Survival switch in Settings. Private messages
//! follow chat's rules: the host filters them, slows floods and keeps them
//! in a server's log, they never leave the world, and younger players
//! send and get them only with their friends (`pals`). Only the world's
//! host may `/tp` to someone incognito.
//!
//! Ops are the world's own: the host's player always, a server's `ops` by
//! their market handle, and whoever an op makes one. They go anywhere at
//! once, on the map too, even where the world keeps them in survival or
//! turned teleporting off (`Net::trip_rules`), and a server's `mode` (or
//! an op's `/gamemode MODE NAME`) keeps players in a mode, which ops alone
//! can change.
//!
//! Every command goes to the world's host, a player's own game being its
//! host when they play alone. `host` decides, `carry` does it, and what only
//! a player's own game can do (its mode, flying, a trip) goes back to it as
//! a `Do`, for `own`.

mod carry;
pub mod code;
pub mod creatures;
pub mod data;
pub mod execute;
pub mod fair;
pub mod functions;
pub mod made;
pub mod marks;
pub mod own;
pub mod players;
pub mod pockets;
pub mod scope;
pub mod settings;
pub mod undo;

pub use carry::{Done, Hands};

use std::sync::LazyLock;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use potluck_commands::{arg, plain, word, Args, Env, Gate, Kind, Node, Tree};
pub use potluck_commands::{Coord, Failure, Help, Tab, Why};
use potluck_commands::Value;
use creatures::Creature;
use execute::{Run, Step, Test, Who};
use pockets::XpHow;

use crate::settings::Inbox;
use crate::chat::{tidy, Chat, Line, Source, Speaker, To};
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
    /// Someone to a place (ops).
    TpAt { name: String, x: Coord, y: Option<Coord>, z: Coord },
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
    /// Sends someone off; they may come back.
    Kick { name: String, why: String },
    /// Sends someone off for good.
    Ban { name: String, why: String },
    /// Keeps out a market handle, here or not.
    BanHandle(String),
    /// Who's banned, or someone who isn't any more.
    Pardon(String),
    /// Who's let in by `/allow`, or a handle that is now, or isn't.
    Allow { who: String, on: bool },
    /// Words for everyone, in chat.
    Say(String),
    /// Words in someone's chat, for them alone.
    Tellraw { name: String, words: String },
    /// Big words across someone's screen.
    Title { name: String, words: String },
    Playsound { sound: &'static str, name: String },
    /// A step of `/execute`, on the way to what it runs.
    Step(Step),
    /// A line that only tested something: how many times it was so.
    Passed(usize),
    /// Nothing, and why, for a `store` to keep as 0.
    Nothing(String),
    /// `/reload`.
    Reload,
    /// One block (`to` is None), or all of them between two places.
    Blocks { from: At, to: Option<At>, block: String, how: Fill },
    /// Copies the box between two places to another, whose lowest corner is
    /// `to`: `masked` leaves out the empty cells, `cut` takes the blocks
    /// from where they were.
    Clone { from: At, corner: At, to: At, masked: bool, cut: bool },
    /// Runs a file of commands (`functions`).
    Function(String),
    Functions,
    /// A creation's own command.
    Made(made::Made),
    /// Runs one in so many seconds, or (None) no longer.
    Schedule { name: String, after: Option<f32> },
    Timers,
    /// One of the world's settings (or, with no name, its rules): says what
    /// it is, or sets it.
    Setting { name: Option<&'static str>, to: Option<&'static str> },
    /// Takes what someone carries: all of it, one thing, or so many.
    Clear { name: String, item: String, n: Option<u32> },
    /// Someone's XP: says it, or changes it.
    Xp { name: String, how: pockets::XpHow },
    /// Gives someone an effect for so many seconds.
    Effect { name: String, what: &'static str, seconds: f32, power: u8 },
    /// Ends one effect a command gave someone, or all of them.
    EndEffect { name: String, what: Option<&'static str> },
    /// Where someone wakes after a fall; None is by their bed or at the start.
    Spawnpoint { name: String, at: Option<At> },
    /// Brings a creature.
    Summon { creature: String, at: Option<At> },
    /// Takes a creature away, or a player's health.
    Kill(String),
    /// What `/data` reads and changes.
    Data(data::Ask),
    /// Scores, tags and teams.
    Marks(marks::How),
    /// Puts back what a command changed.
    Undo(undo::Which),
    /// What's been run here (`cmdlog`).
    Log(crate::cmdlog::Find),
    /// How one command is typed.
    HelpOf(String),
    /// A Potluck developer's powers here, and why; or none.
    Staff(Option<String>),
}

/// Coordinates as typed.
pub type At = (Coord, Option<Coord>, Coord);

/// Which blocks `/fill` changes, as typed.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    All,
    Keep,
    Hollow,
    Outline,
    Only(String),
}

/// The most `/give` puts in at once.
pub const MAX_GIVE: u32 = 999;

const TIMES: Kind = Kind::Choice(&[("day", &[]), ("noon", &[]), ("night", &[]), ("midnight", &[]), ("sunrise", &[]), ("sunset", &[])]);
const WEATHERS: Kind = Kind::Choice(&[("clear", &[]), ("rain", &[]), ("thunder", &["storm"]), ("snow", &[]), ("fog", &[]), ("cloudy", &[])]);
const SEASONS: Kind = Kind::Choice(&[("spring", &[]), ("summer", &[]), ("autumn", &["fall"]), ("winter", &[]), ("auto", &["calendar"])]);
const MODES: Kind = Kind::Choice(&[("survival", &["s", "0"]), ("creative", &["c", "1"])]);
const ON_OFF: Kind = Kind::Choice(&[("on", &["true"]), ("off", &["false"])]);
const RULES: Kind = Kind::Choice(&[("fire_spreads", &[]), ("mob_griefing", &[]), ("pvp", &[]), ("keep_inventory", &[])]);
const DANGERS: Kind = Kind::Choice(&[("peaceful", &[]), ("gentle", &["easy"]), ("normal", &[]), ("hard", &[])]);
const COUNT: Kind = Kind::Whole { min: 1, max: MAX_GIVE as i64, offer: &["1", "5", "10", "32", "64"] };

/// XP or levels, for `/xp`.
const AMOUNT: Kind = Kind::Whole { min: 0, max: 1_000_000, offer: &["0", "10", "100"] };
const ADDED: Kind = Kind::Whole { min: -1_000_000, max: 1_000_000, offer: &["10", "100", "1000"] };
const UNITS: Kind = Kind::Choice(&[("points", &[]), ("levels", &[])]);

/// What `/effect` gives, how strong and for how long.
const EFFECTS: Kind = Kind::Named { all: &players::NAMES, what: "an effect, like haste" };
const SECONDS: Kind = Kind::Whole { min: 1, max: players::MAX_SECONDS, offer: &["30", "60", "300"] };
const POWER: Kind = Kind::Whole { min: 1, max: players::MAX_POWER, offer: &["1", "2", "3", "4"] };

/// What `/log` looks for.
const LOG: Kind = Kind::Filters(&[("by", true), ("command", true), ("since", true), ("near", true), ("failed", false), ("id", true), ("before", true), ("menu", false)]);

/// What `/undo` looks for.
const UNDO: Kind = Kind::Filters(&[("by", true), ("since", true), ("force", false)]);

/// The game's sounds, for `/playsound`.
static SOUNDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| crate::sound::SOUNDS.iter().map(|s| s.0).collect());

pub(crate) type Does = fn(&Args) -> Command;

/// Every command, in the order `/help` lists them. What's typed, what goes
/// wrong, Tab, `/help` and who may all come from here (docs/commands-plan.md).
static TREE: LazyLock<Tree<Does>> = LazyLock::new(|| {
    use Kind::{Column, Entities, Item, Player, Players, Span, Spot, Text};
    fn cmd(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about)
    }
    fn ops(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about).needs(Gate::World).cheat()
    }
    // for a creation's own maker too, on what's its own (`scope`)
    fn made(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about).needs(Gate::Maker).cheat()
    }
    // one op can't make more, so a bad one stays one
    fn owner(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about).needs(Gate::Owner).cheat()
    }
    // who's here and what's said to them isn't the game itself, so these
    // work with cheats off
    fn runs_it(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about).needs(Gate::World)
    }
    let ask_xp: Does = |a| xp(a, |_, _| XpHow::Query);
    let ask_time: Does = |_| Command::Time(TimeHow::Query);
    Tree::new([
        cmd("msg", "only they see them").or(&["tell", "w", "whisper"]).alone().then(arg("NAME", Player).then(end("words", Text, |a| Command::Msg { to: a.text("NAME"), words: a.text("words") }))),
        cmd("r", "answers the last private message").or(&["reply"]).alone().then(end("words", Text, |a| Command::Reply(a.text("words")))),
        cmd("p", "only your party sees them, wherever they are").or(&["party"]).alone().then(end("words", Text, |a| Command::Party(a.text("words")))),
        cmd("tp", "go there, while building")
            .or(&["teleport"])
            .cheat()
            .then(end("X Y Z", Spot, |a| spot(a, "X Y Z")))
            .then(end("X Z", Column, |a| spot(a, "X Z")))
            .then(end("NAME", Player, |a| Command::TpTo(a.text("NAME"))))
            // several at once only with somewhere to go
            .then(arg("NAME", Players)
                .then(end("X Y Z", Spot, |a| {
                    let (x, y, z) = coords(a, "X Y Z");
                    Command::TpAt { name: a.text("NAME"), x, y, z }
                }).needs(Gate::World).about("sends NAME there"))
                .then(end("OTHER", Player, |a| Command::TpSend { name: a.text("NAME"), to: a.text("OTHER") }).needs(Gate::World).about("sends NAME to OTHER; ops go anywhere"))),
        cmd("gamemode", "switch, as in Settings")
            .cheat()
            .then(
                end("survival|creative", MODES, |a| Command::Mode { survival: a.choice("survival|creative") == Some("survival") })
                    .then(end("NAME", Players, |a| Command::ModeOf { survival: a.choice("survival|creative") == Some("survival"), name: a.text("NAME") }).needs(Gate::World).about("keeps NAME in that mode")),
            )
            .then(word("spectator").about("float and watch, touching nothing").or(&["sp", "3"]).runs(|_| Command::Spectate)),
        cmd("fly", "fly, or land; creative, or when an op says")
            .runs(fly)
            .then(end("on|off", ON_OFF, fly))
            .then(end("NAME", Players, fly).shown_to(Gate::World).cheat().about("lets them fly, or not").then(end("on|off", ON_OFF, fly))),
        cmd("find", "look in the chests near you for something, and put things away").runs(|_| Command::Find),
        cmd("home", "back to your Hearthstone, after a short wait").runs(|_| Command::Home),
        cmd("lobby", "on a server of many worlds: back to the Lobby").or(&["hub"]).runs(|_| Command::Lobby),
        cmd("worlds", "on a server of many worlds: the list").runs(|_| Command::Worlds),
        cmd("world", "on a server of many worlds: off to one").or(&["server"]).then(end("WORLD", Text, |a| Command::World(a.text("WORLD")))),
        word("help").about("every command you may use, or more about one").or(&["?"]).runs((|_| Command::Help) as Does).then(end("COMMAND", Text, |a| Command::HelpOf(a.text("COMMAND")))),
        owner("op", "makes them an op until they leave; only the world's owner can").then(end("NAME", Player, |a| Command::Op(a.text("NAME")))),
        owner("deop", "makes them not an op; only the world's owner can").then(end("NAME", Player, |a| Command::Deop(a.text("NAME")))),
        made("give", "puts N of an item in their pockets").then(arg("NAME", Players).then(end("ITEM", Item, give).then(end("N", COUNT, give)))),
        ops("kit", "gives them (or you) the world's starting kit").runs(|a| Command::Kit(a.text("NAME"))).then(end("NAME", Players, |a| Command::Kit(a.text("NAME")))),
        made("clear", "empties their pockets, or yours; or takes only ITEM, or N of it")
            .runs(clear)
            .then(end("NAME", Players, clear).then(end("ITEM", Item, clear).then(end("N", COUNT, clear)))),
        ops("xp", "how much XP they have; give or take some, or set it")
            .then(word("add").then(arg("NAME", Players).then(end("AMOUNT", ADDED, |a| xp(a, XpHow::Add)).then(end("points|levels", UNITS, |a| xp(a, XpHow::Add))))))
            .then(word("set").then(arg("NAME", Players).then(end("AMOUNT", AMOUNT, |a| xp(a, XpHow::Set)).then(end("points|levels", UNITS, |a| xp(a, XpHow::Set))))))
            .then(word("query").runs(ask_xp).then(end("NAME", Players, ask_xp))),
        ops("heal", "fills their health, or yours").runs(|a| Command::Heal(a.text("NAME"))).then(end("NAME", Players, |a| Command::Heal(a.text("NAME")))),
        ops("feed", "fills their hunger, or yours").runs(|a| Command::Feed(a.text("NAME"))).then(end("NAME", Players, |a| Command::Feed(a.text("NAME")))),
        ops("effect", "gives them an effect, like haste, for 30 seconds or as long as you say; or ends those commands gave")
            .then(word("give").then(arg("NAME", Players).then(end("EFFECT", EFFECTS, effect).then(end("SECONDS", SECONDS, effect).then(end("POWER", POWER, effect))))))
            .then(word("clear").runs(end_effect as Does).then(end("NAME", Players, end_effect).then(end("EFFECT", EFFECTS, end_effect)))),
        ops("spawnpoint", "they (or you) wake here after a fall, or at a place; until they lie in a bed")
            .runs(spawnpoint)
            .then(end("NAME", Players, spawnpoint)
                .then(word("reset").about("by their bed, or at the start, again").runs(|a| Command::Spawnpoint { name: a.text("NAME"), at: None }))
                .then(end("X Y Z", Spot, spawnpoint))),
        made("summon", "brings a creature here, or to a place; it stays with the world").then(end("CREATURE", Kind::Creature, summon).then(end("X Y Z", Spot, summon))),
        made("kill", "takes creatures away, or a player's health; you, when you name nobody").runs(kill).then(end("NAME", Entities, kill)),
        // where someone is isn't the game's to change, so not a cheat
        runs_it("kick", "sends them out of this world; they can come back")
            .then(end("NAME", Players, |a| Command::Kick { name: a.text("NAME"), why: a.text("WHY") }).then(end("WHY", Text, |a| Command::Kick { name: a.text("NAME"), why: a.text("WHY") }))),
        runs_it("ban", "sends them out for good; a player who's gone by their market handle")
            .then(word("handle").then(end("HANDLE", Text, |a| Command::BanHandle(a.text("HANDLE")))))
            .then(end("NAME", Player, |a| Command::Ban { name: a.text("NAME"), why: a.text("WHY") }).then(end("WHY", Text, |a| Command::Ban { name: a.text("NAME"), why: a.text("WHY") }))),
        runs_it("pardon", "who's banned, or lets one of them back").runs((|_| Command::Pardon(String::new())) as Does).then(end("WHO", Text, |a| Command::Pardon(a.text("WHO")))),
        runs_it("allow", "where only a list may come in: who's on it by command, or puts a market handle on it")
            .runs(|_| Command::Allow { who: String::new(), on: true })
            .then(word("remove").then(end("HANDLE", Text, |a| Command::Allow { who: a.text("HANDLE"), on: false })))
            .then(end("HANDLE", Text, |a| Command::Allow { who: a.text("HANDLE"), on: true })),
        runs_it("say", "says it to everyone here, in chat").then(end("words", Text, |a| Command::Say(a.text("words")))),
        word("tellraw").about("puts it in their chat alone").needs(Gate::Maker).then(arg("NAME", Players).then(end("words", Text, |a| Command::Tellraw { name: a.text("NAME"), words: a.text("words") }))),
        word("title").about("puts it big across their screen").needs(Gate::Maker).then(arg("NAME", Players).then(end("words", Text, |a| Command::Title { name: a.text("NAME"), words: a.text("words") }))),
        word("playsound").about("plays them a sound, or yourself").needs(Gate::Maker)
            .then(end("SOUND", Kind::Named { all: SOUNDS.as_slice(), what: "one of the game's sounds" }, playsound).then(end("NAME", Players, playsound))),
        word("send").needs(Gate::World).about("sends them through that world's portal").then(arg("NAME", Players).then(end("WORLD", Text, |a| Command::Send { name: a.text("NAME"), world: a.text("WORLD") }))),
        execute(),
        made("setblock", "puts a block there")
            .then(arg("X Y Z", Spot).then(end("BLOCK", Kind::Block, |a| set(a, Fill::All)).then(word("keep").about("only if nothing's there").runs(|a| set(a, Fill::Keep))))),
        made("fill", "fills the box between two places, up to 32,768 blocks").then(
            arg("X Y Z", Spot).then(
                arg("X2 Y2 Z2", Spot).then(
                    end("BLOCK", Kind::Block, |a| set(a, Fill::All))
                        .then(word("keep").about("only where nothing is").runs(|a| set(a, Fill::Keep)))
                        .then(word("hollow").about("the sides, with nothing inside").runs(|a| set(a, Fill::Hollow)))
                        .then(word("outline").about("the sides, leaving what's inside").runs(|a| set(a, Fill::Outline)))
                        .then(word("replace").then(end("OLD", Kind::Block, |a| set(a, Fill::Only(a.text("OLD")))).about("only where OLD is"))),
                ),
            ),
        ),
        made("clone", "copies the box between two places, up to 32,768 blocks, to a third: its lowest corner").then(
            arg("X Y Z", Spot).then(
                arg("X2 Y2 Z2", Spot).then(
                    end("X3 Y3 Z3", Spot, |a| copy(a, false, false))
                        .then(word("masked").about("leaving out the empty parts").runs(|a| copy(a, true, false)))
                        .then(word("move").about("taking the blocks from where they were").runs(|a| copy(a, false, true))),
                ),
            ),
        ),
        ops("gamerule", "how the world's rules are set, or sets one")
            .runs((|_| Command::Setting { name: None, to: None }) as Does)
            .then(end("RULE", RULES, rule).then(end("on|off", ON_OFF, rule))),
        ops("difficulty", "how dangerous the world is, or sets it").runs(danger).then(end("LEVEL", DANGERS, danger)),
        scoreboard(),
        trigger(),
        tag(),
        data(),
        team(),
        made("function", "runs a file of commands, as whoever you are and by the smaller of your rights and its own: one in the world's functions folder, or one of a creation's; /undo puts back all it did")
            .then(word("list").about("which there are").runs(|_| Command::Functions))
            .then(end("FUNCTION", Kind::Function, |a| Command::Function(a.text("FUNCTION")))),
        made("schedule", "runs a function later (20 ticks are a second; 30s and 0.5d work too), by its own rights and once; /undo doesn't stop it, clear does")
            .then(word("function").then(arg("FUNCTION", Kind::Function).then(end("TIME", Span { min: 1.0, max: 1e8 }, |a| Command::Schedule { name: a.text("FUNCTION"), after: Some(a.ticks("TIME").unwrap_or(1.0) / 20.0) }))))
            .then(word("clear").then(end("FUNCTION", Kind::Function, |a| Command::Schedule { name: a.text("FUNCTION"), after: None })))
            .then(word("list").runs(|_| Command::Timers)),
        ops("reload", "reads the world's own functions and commands again, runs the ones that go as it starts, and turns back on any that stopped for doing too much").runs(|_| Command::Reload),
        made("undo", "says what putting back what a command changed would do; confirm then does it")
            .then(word("last").runs((|_| Command::Undo(undo::Which::Last { force: false })) as Does).then(word("force").about("what's changed since too").runs(|_| Command::Undo(undo::Which::Last { force: true }))))
            .then(word("confirm").runs((|_| Command::Undo(undo::Which::Confirm(None))) as Does).then(end("ID", Kind::Whole { min: 1, max: i64::MAX, offer: &[] }, |a| Command::Undo(undo::Which::Confirm(a.whole("ID").map(|n| n as u64)))).about("only if that's the one it last told you of")))
            .then(end("ID", Kind::Whole { min: 1, max: i64::MAX, offer: &[] }, |a| back(a, false)).about("by its number in /log").then(menu(false)).then(word("force").runs((|a| back(a, true)) as Does).then(menu(true))))
            .then(end("BY", UNDO, |a| Command::Undo(undo::Which::By {
                name: a.filter("BY", "by").unwrap_or("").to_string(),
                // a time that can't be read is told of when it's decided
                since: a.filter("BY", "since").map(|s| crate::cmdlog::seconds(s).unwrap_or(-1)),
                force: a.filter("BY", "force").is_some(),
            })).about("all by someone: by=NAME since=1h")),
        // the market says who may (`Net::vouched`), never this world
        word("staff")
            .needs(Gate::Staff)
            .about("a Potluck developer's: every command here for 30 minutes, saying why; or off again")
            .then(word("on").then(end("REASON", Text, |a| Command::Staff(Some(a.text("REASON"))))))
            .then(word("off").runs(|_| Command::Staff(None))),
        // looking changes nothing, so it works with cheats off
        word("log").needs(Gate::World).about("what's been run here, the newest first").runs(log as Does).then(end("FILTERS", LOG, log)),
        ops("time", "the time of day, by a word or in ticks (30s and 0.5d work too); a day is 24000 ticks, or 20 minutes")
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
    let (x, y, z) = coords(a, label);
    Command::Tp(x, y, z)
}

fn coords(a: &Args, label: &str) -> (Coord, Option<Coord>, Coord) {
    a.spot(label).unwrap_or((Coord::On(0.0), None, Coord::On(0.0)))
}

fn set(a: &Args, how: Fill) -> Command {
    let to = a.spot("X2 Y2 Z2").map(|_| coords(a, "X2 Y2 Z2"));
    Command::Blocks { from: coords(a, "X Y Z"), to, block: a.text("BLOCK"), how }
}

fn copy(a: &Args, masked: bool, cut: bool) -> Command {
    Command::Clone { from: coords(a, "X Y Z"), corner: coords(a, "X2 Y2 Z2"), to: coords(a, "X3 Y3 Z3"), masked, cut }
}

fn rule(a: &Args) -> Command {
    Command::Setting { name: a.choice("RULE"), to: a.choice("on|off") }
}

fn danger(a: &Args) -> Command {
    Command::Setting { name: Some(settings::DIFFICULTY), to: a.choice("LEVEL") }
}

fn back(a: &Args, force: bool) -> Command {
    Command::Undo(undo::Which::One { id: a.whole("ID").unwrap_or(0) as u64, force, menu: false })
}

fn who(a: &Args) -> Value {
    a.who("NAME").cloned().unwrap_or(Value::Player(String::new()))
}

/// `/undo ID menu`, as the command log's page asks.
fn menu(force: bool) -> Node<Does> {
    let runs: Does = if force { |a| on_page(a, true) } else { |a| on_page(a, false) };
    word("menu").hidden().runs(runs)
}

fn on_page(a: &Args, force: bool) -> Command {
    Command::Undo(undo::Which::One { id: a.whole("ID").unwrap_or(0) as u64, force, menu: true })
}

const SCORE: Kind = Kind::Whole { min: -marks::MAX_SCORE, max: marks::MAX_SCORE, offer: &["0", "1", "10"] };
const OBJECTIVE: Kind = Kind::Label(marks::OBJECTIVE);

/// An argument that ends a command.
fn end(label: &'static str, kind: Kind, does: Does) -> Node<Does> {
    arg(label, kind).runs(does)
}

/// `/scoreboard`.
fn scoreboard() -> Node<Does> {
    use marks::How;
    use Kind::{Choice, Holder, Holders};
    let add: Does = |a| Command::Marks(How::Add { who: a.text("HOLDER"), objective: a.text("OBJECTIVE"), by: a.whole("SCORE").unwrap_or(0) });
    let less: Does = |a| Command::Marks(How::Add { who: a.text("HOLDER"), objective: a.text("OBJECTIVE"), by: -a.whole("SCORE").unwrap_or(0) });
    let make: Does = |a| Command::Marks(How::Objective { name: a.text("OBJECTIVE"), on: true, counts: a.choice("deaths|player_kills|level").unwrap_or("") });
    let show: Does = |a| Command::Marks(How::Show { objective: Some(a.text("OBJECTIVE")).filter(|o| !o.is_empty()) });
    let reset: Does = |a| Command::Marks(How::Reset { who: a.text("HOLDER"), objective: Some(a.text("OBJECTIVE")).filter(|o| !o.is_empty()) });
    word("scoreboard")
        .needs(Gate::Maker)
        .cheat()
        .then(
            word("objectives")
                .about("what scores are kept of, set by hand, or counting every player's deaths, the players they beat or their level; removing one takes every score of it away, and setdisplay sidebar shows one's scores at the side of everyone's screen, or takes them off")
                .then(word("add").then(end("OBJECTIVE", Kind::Label("a new objective"), make).then(end("deaths|player_kills|level", Choice(&marks::COUNTS), make))))
                .then(word("remove").then(end("OBJECTIVE", OBJECTIVE, |a| Command::Marks(How::Objective { name: a.text("OBJECTIVE"), on: false, counts: "" }))))
                .then(word("list").runs(|_| Command::Marks(How::Objectives)))
                .then(word("setdisplay").then(word("sidebar").runs(show).then(end("OBJECTIVE", OBJECTIVE, show)))),
        )
        .then(
            word("players")
                .about("keeps scores, for players, creatures and names of your own like #round: remove takes that many off, reset clears one or all, and operation changes a score by another (= copies it, < and > keep the lower or higher, >< swaps them); enable lets a player change one of theirs once, with /trigger")
                .then(word("set").then(arg("HOLDER", Holders).then(arg("OBJECTIVE", OBJECTIVE).then(end("SCORE", SCORE, |a| Command::Marks(How::Set { who: a.text("HOLDER"), objective: a.text("OBJECTIVE"), to: a.whole("SCORE").unwrap_or(0) }))))))
                .then(word("add").then(arg("HOLDER", Holders).then(arg("OBJECTIVE", OBJECTIVE).then(end("SCORE", SCORE, add)))))
                .then(word("remove").then(arg("HOLDER", Holders).then(arg("OBJECTIVE", OBJECTIVE).then(end("SCORE", SCORE, less)))))
                .then(word("get").then(arg("HOLDER", Holder).then(end("OBJECTIVE", OBJECTIVE, |a| Command::Marks(How::Get { who: a.text("HOLDER"), objective: a.text("OBJECTIVE") })))))
                .then(word("list").then(end("HOLDER", Holder, |a| Command::Marks(How::Scores { who: a.text("HOLDER") }))))
                .then(word("reset").then(end("HOLDER", Holders, reset).then(end("OBJECTIVE", OBJECTIVE, reset))))
                .then(word("enable").then(arg("HOLDER", Holders).then(end("OBJECTIVE", OBJECTIVE, |a| Command::Marks(How::Open { who: a.text("HOLDER"), objective: a.text("OBJECTIVE") })))))
                .then(word("operation").then(arg("HOLDER", Holders).then(arg("OBJECTIVE", OBJECTIVE).then(arg("SIGN", Choice(&marks::SIGNS)).then(arg("HOLDER2", Holder).then(end("OBJECTIVE2", OBJECTIVE, |a| {
                    Command::Marks(How::Operate { who: a.text("HOLDER"), objective: a.text("OBJECTIVE"), sign: a.choice("SIGN").unwrap_or("="), from: a.text("HOLDER2"), other: a.text("OBJECTIVE2") })
                }))))))),
        )
}

/// `/trigger`: a player's own answer, where they've been asked for one.
fn trigger() -> Node<Does> {
    use marks::How;
    let add: Does = |a| Command::Marks(How::Answer { objective: a.text("OBJECTIVE"), by: a.whole("SCORE").unwrap_or(1), set: false });
    word("trigger").about("answers a game that asked you to: adds 1 to your score there, or as many as you say, or sets it").then(
        end("OBJECTIVE", OBJECTIVE, add)
            .then(word("add").then(end("SCORE", SCORE, add)))
            .then(word("set").then(end("SCORE", SCORE, |a| Command::Marks(How::Answer { objective: a.text("OBJECTIVE"), by: a.whole("SCORE").unwrap_or(0), set: true })))),
    )
}

/// What `/data` is on, by which of its labels are there: `2` for the second.
fn on(a: &Args, second: bool) -> data::On {
    let [stored, who, at] = if second { ["STORAGE2", "NAME2", "X2 Y2 Z2"] } else { ["STORAGE", "NAME", "X Y Z"] };
    if a.spot(at).is_some() {
        let (x, y, z) = coords(a, at);
        data::On::Block(x, y, z)
    } else if a.get(who).is_some() {
        data::On::One(a.text(who))
    } else {
        data::On::Storage(a.text(stored))
    }
}

/// `/data`.
fn data() -> Node<Does> {
    use data::{Ask, From, How};
    use Kind::{Choice, Entities, Json, Path, Spot, Storage};
    fn change(a: &Args, from: From) -> Command {
        let how = match a.choice("set|append|prepend|merge") {
            Some("append") => How::Append,
            Some("prepend") => How::Prepend,
            Some("merge") => How::Merge,
            _ => How::Set,
        };
        Command::Data(Ask::Change(on(a, false), a.text("PATH"), how, from))
    }
    let list: Does = |_| Command::Data(Ask::List);
    let get: Does = |a| Command::Data(Ask::Get(on(a, false), a.text("PATH")));
    let remove: Does = |a| Command::Data(Ask::Remove(on(a, false), a.text("PATH")));
    let merge: Does = |a| Command::Data(Ask::Change(on(a, false), String::new(), How::Merge, From::Typed(a.text("VALUE"))));
    let typed: Does = |a| change(a, From::Typed(a.text("VALUE")));
    let from: Does = |a| change(a, From::Data(on(a, true), a.text("PATH2")));
    let modify = || {
        arg("PATH", Path).then(
            arg("set|append|prepend|merge", Choice(&data::HOWS)).then(word("value").then(end("VALUE", Json, typed))).then(
                word("from")
                    .then(word("storage").then(end("STORAGE2", Storage, from).then(end("PATH2", Path, from))))
                    .then(word("entity").then(end("NAME2", Kind::Holder, from).then(end("PATH2", Path, from))))
                    .then(word("block").then(end("X2 Y2 Z2", Spot, from).then(end("PATH2", Path, from)))),
            ),
        )
    };
    word("data")
        .about("keeps anything else a world should remember: numbers, words, lists and maps, under names of your own or on players and creatures")
        .needs(Gate::Maker)
        .cheat()
        .then(word("list").runs(list))
        .then(
            word("get")
                .then(word("storage").then(end("STORAGE", Storage, get).then(end("PATH", Path, get))))
                .then(word("entity").then(end("NAME", Entities, get).then(end("PATH", Path, get))))
                .then(word("block").then(end("X Y Z", Spot, get).then(end("PATH", Path, get)))),
        )
        .then(word("merge").then(word("storage").then(arg("STORAGE", Storage).then(end("VALUE", Json, merge)))).then(word("entity").then(arg("NAME", Entities).then(end("VALUE", Json, merge)))))
        .then(word("modify").then(word("storage").then(arg("STORAGE", Storage).then(modify()))).then(word("entity").then(arg("NAME", Entities).then(modify()))))
        .then(word("remove").then(word("storage").then(end("STORAGE", Storage, remove).then(end("PATH", Path, remove)))).then(word("entity").then(arg("NAME", Entities).then(end("PATH", Path, remove)))))
}

/// `/tag`.
fn tag() -> Node<Does> {
    use marks::How;
    const TAG: Kind = Kind::Label(marks::TAG);
    word("tag").about("short labels on players and creatures, for selectors to find them by").needs(Gate::Maker).cheat().then(
        arg("NAME", Kind::Entities)
            .then(word("add").then(end("TAG", TAG, |a| Command::Marks(How::Tag { who: a.text("NAME"), tag: a.text("TAG"), on: true }))))
            .then(word("remove").then(end("TAG", TAG, |a| Command::Marks(How::Tag { who: a.text("NAME"), tag: a.text("TAG"), on: false }))))
            .then(word("list").runs(|a| Command::Marks(How::Tags { who: a.text("NAME") }))),
    )
}

/// `/team`.
fn team() -> Node<Does> {
    use marks::How;
    const TEAM: Kind = Kind::Label(marks::TEAM);
    let join: Does = |a| Command::Marks(How::Join { who: a.text("NAME"), team: Some(a.text("TEAM")) });
    const COLOR: Kind = Kind::Choice(&marks::COLORS);
    let make: Does = |a| Command::Marks(How::Team { name: a.text("TEAM"), on: true, color: a.choice("COLOR").unwrap_or("") });
    let teams: Does = |_| Command::Marks(How::Teams);
    let leave: Does = |a| Command::Marks(How::Join { who: a.text("NAME"), team: None });
    word("team")
        .about("puts players and creatures (or you) in teams, one each, for selectors to find them by; a team's color is the color of its players' names")
        .needs(Gate::Maker)
        .cheat()
        .then(word("add").then(end("TEAM", Kind::Label("a new team"), make).then(end("COLOR", COLOR, make))))
        .then(word("color").then(arg("TEAM", TEAM).then(end("COLOR", COLOR, |a| Command::Marks(How::Color { name: a.text("TEAM"), color: a.choice("COLOR").unwrap_or("white") })))))
        .then(word("remove").then(end("TEAM", TEAM, |a| Command::Marks(How::Team { name: a.text("TEAM"), on: false, color: "" }))))
        .then(word("join").then(arg("TEAM", TEAM).runs(join).then(arg("NAME", Kind::Entities).runs(join))))
        .then(word("leave").runs(leave).then(arg("NAME", Kind::Entities).runs(leave)))
        .then(word("list").runs(teams).then(end("TEAM", TEAM, |a| Command::Marks(How::Members { name: a.text("TEAM") }))))
}

/// `/execute` and its steps.
fn execute() -> Node<Does> {
    use Kind::{Block, Choice, Entities, Spot, Turn};
    const EYES: Kind = Choice(&[("eyes", &[]), ("feet", &[])]);
    const AXES: Kind = Choice(&[("x", &[]), ("y", &[]), ("z", &[]), ("xy", &["yx"]), ("xz", &["zx"]), ("yz", &["zy"]), ("xyz", &["xzy", "yxz", "yzx", "zxy", "zyx"])]);
    fn part(name: &'static str, about: &'static str) -> Node<Does> {
        word(name).about(about)
    }
    fn step(label: &'static str, kind: Kind, does: Does) -> Node<Does> {
        arg(label, kind).steps(does)
    }
    fn test<const NOT: bool>(name: &'static str, about: &'static str) -> Node<Does> {
        let block: Does = |a| {
            let (x, y, z) = coords(a, "X Y Z");
            Command::Step(Step::If { not: NOT, test: Test::Block(x, y, z, a.text("BLOCK")) })
        };
        let entity: Does = |a| Command::Step(Step::If { not: NOT, test: Test::Entity(who(a)) });
        fn of(a: &Args, label: &str) -> Value {
            a.get(label).cloned().unwrap_or(Value::Player(String::new()))
        }
        let within: Does = |a| Command::Step(Step::If { not: NOT, test: Test::Score(of(a, "HOLDER"), a.text("OBJECTIVE"), a.range("RANGE").unwrap_or(potluck_commands::Whole { from: 0, to: 0 })) });
        let than: Does = |a| Command::Step(Step::If { not: NOT, test: Test::Scores(of(a, "HOLDER"), a.text("OBJECTIVE"), a.choice("COMPARE").unwrap_or("="), of(a, "HOLDER2"), a.text("OBJECTIVE2")) });
        let stored: Does = |a| Command::Step(Step::If { not: NOT, test: Test::Data(on(a, false), a.text("PATH")) });
        let theirs: Does = |a| Command::Step(Step::If { not: NOT, test: Test::DataOf(of(a, "HOLDER"), a.text("PATH")) });
        part(name, about)
            .then(word("score").then(
                arg("HOLDER", Kind::Holder).then(
                    arg("OBJECTIVE", OBJECTIVE)
                        .then(word("matches").then(step("RANGE", Kind::Range, within).runs(within)))
                        .then(arg("COMPARE", Choice(&marks::COMPARES)).then(arg("HOLDER2", Kind::Holder).then(step("OBJECTIVE2", OBJECTIVE, than).runs(than)))),
                ),
            ))
            .then(word("block").then(arg("X Y Z", Spot).then(step("BLOCK", Block, block).runs(block))))
            .then(
                word("data")
                    .then(word("storage").then(arg("STORAGE", Kind::Storage).then(step("PATH", Kind::Path, stored).runs(stored))))
                    .then(word("entity").then(arg("HOLDER", Kind::Holder).then(step("PATH", Kind::Path, theirs).runs(theirs))))
                    .then(word("block").then(arg("X Y Z", Spot).then(step("PATH", Kind::Path, stored).runs(stored)))),
            )
            .then(word("entity").then(step("NAME", Entities, entity).runs(entity)))
    }
    word("execute")
        .needs(Gate::World)
        .about("runs a command as someone else, somewhere else, or only if something's so; any of these parts, in any order, then run")
        .typed("/execute as NAME at NAME if block X Y Z BLOCK run COMMAND")
        .then(part("as", "as each of them: @s in what follows is them").then(step("NAME", Entities, |a| Command::Step(Step::As(who(a))))))
        .then(part("at", "from where each of them is, the way they're turned").then(step("NAME", Entities, |a| Command::Step(Step::At(who(a))))))
        .then(
            part("positioned", "from a place, or from where someone is")
                .then(word("as").then(step("NAME", Entities, |a| Command::Step(Step::PositionedAs(who(a))))))
                .then(step("X Y Z", Spot, |a| {
                    let (x, y, z) = coords(a, "X Y Z");
                    Command::Step(Step::Positioned(x, y, z))
                })),
        )
        .then(
            part("rotated", "turned this way in degrees (0 is south, 90 west; 90 is straight down), or as someone is")
                .then(word("as").then(step("NAME", Entities, |a| Command::Step(Step::RotatedAs(who(a))))))
                .then(step("YAW PITCH", Turn, |a| {
                    let (yaw, _, pitch) = coords(a, "YAW PITCH");
                    Command::Step(Step::Rotated(yaw, pitch))
                })),
        )
        .then({
            let to: Does = |a| Command::Step(Step::FacingOf(who(a), a.choice("eyes|feet") == Some("eyes")));
            part("facing", "turned toward a place, or toward someone")
                .then(word("entity").then(step("NAME", Entities, to).then(step("eyes|feet", EYES, to))))
                .then(step("X Y Z", Spot, |a| {
                    let (x, y, z) = coords(a, "X Y Z");
                    Command::Step(Step::Facing(x, y, z))
                }))
        })
        .then(part("anchored", "whether ^ starts at the eyes or the feet").then(step("eyes|feet", EYES, |a| Command::Step(Step::Anchored { eyes: a.choice("eyes|feet") == Some("eyes") }))))
        .then(part("align", "to the corner of the block, along these").then(step("AXES", AXES, |a| {
            let on = a.choice("AXES").unwrap_or("");
            Command::Step(Step::Align(["x", "y", "z"].map(|c| on.contains(c))))
        })))
        .then(test::<false>("if", "goes on only if that block is there, someone is found, or a score or data is so"))
        .then(test::<true>("unless", "goes on only if not"))
        .then({
            fn keep(a: &Args) -> Command {
                let who = a.get("HOLDER").cloned().unwrap_or(Value::Player(String::new()));
                Command::Step(Step::Store { result: a.choice("result|success") == Some("result"), who, objective: a.text("OBJECTIVE") })
            }
            part("store", "keeps in a score how much the command came to (how many it found or gave, or the number it asked for), or 1 if it worked and 0 if not")
                .then(arg("result|success", Choice(&[("result", &[]), ("success", &[])])).then(word("score").then(arg("HOLDER", Kind::Holders).then(step("OBJECTIVE", OBJECTIVE, keep)))))
        })
        .then(part("run", "the command, by your own rights whoever it runs as").before_any())
}

fn playsound(a: &Args) -> Command {
    Command::Playsound { sound: a.choice("SOUND").unwrap_or("pop"), name: a.text("NAME") }
}

fn give(a: &Args) -> Command {
    Command::Give { to: a.text("NAME"), item: a.text("ITEM"), n: a.whole("N").unwrap_or(1) as u32 }
}

fn clear(a: &Args) -> Command {
    Command::Clear { name: a.text("NAME"), item: a.text("ITEM"), n: a.whole("N").map(|n| n as u32) }
}

fn xp(a: &Args, how: fn(i64, bool) -> XpHow) -> Command {
    Command::Xp { name: a.text("NAME"), how: how(a.whole("AMOUNT").unwrap_or(0), a.choice("points|levels") == Some("levels")) }
}

fn effect(a: &Args) -> Command {
    let seconds = a.whole("SECONDS").map_or(players::USUAL, |n| n as f32);
    Command::Effect { name: a.text("NAME"), what: a.choice("EFFECT").unwrap_or_default(), seconds, power: a.whole("POWER").unwrap_or(1) as u8 }
}

fn end_effect(a: &Args) -> Command {
    Command::EndEffect { name: a.text("NAME"), what: a.choice("EFFECT") }
}

fn spawnpoint(a: &Args) -> Command {
    // here, when no place is said
    let here = (Coord::On(0.0), Some(Coord::On(0.0)), Coord::On(0.0));
    Command::Spawnpoint { name: a.text("NAME"), at: Some(a.spot("X Y Z").map_or(here, |_| coords(a, "X Y Z"))) }
}

fn summon(a: &Args) -> Command {
    Command::Summon { creature: a.text("CREATURE"), at: a.spot("X Y Z") }
}

fn kill(a: &Args) -> Command {
    Command::Kill(a.text("NAME"))
}

fn fly(a: &Args) -> Command {
    Command::Fly { name: a.text("NAME"), on: a.choice("on|off").map(|w| w == "on") }
}

fn log(a: &Args) -> Command {
    let f = |word| a.filter("FILTERS", word).map(str::to_string);
    Command::Log(crate::cmdlog::Find { by: f("by"), command: f("command"), since: f("since"), near: f("near"), failed: f("failed").is_some(), id: f("id"), before: f("before"), menu: f("menu").is_some() })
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
    /// It's this player's world.
    pub owner: bool,
    /// The market says they're a Potluck developer.
    pub staff: bool,
    /// They made a creation that runs here.
    pub maker: bool,
    /// The world has cheats.
    pub cheats: bool,
    /// The kinds of creature here, as they're typed.
    pub creatures: &'a [String],
    /// `players` is everyone. A guest's game may not know them all.
    pub everyone: bool,
    /// What `$name` stands for, in a function a creation's command runs.
    pub given: Option<&'a made::Given>,
    /// What commands keep here, by name, as far as this game knows.
    pub kept: &'a marks::Names,
}

impl Env for Words<'_> {
    fn may(&self, gate: Gate) -> bool {
        match gate {
            Gate::Everyone => true,
            Gate::Maker => self.op || self.maker,
            Gate::World => self.op,
            Gate::Owner => self.owner,
            Gate::Staff => self.staff,
        }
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
    fn is_block(&self, name: &str) -> bool {
        crate::blocks::by_name(name).is_some()
    }
    fn is_creature(&self, name: &str) -> bool {
        // one more creation has is known by its creation, and told of later
        self.creatures.iter().any(|c| {
            let c = plain(c);
            c == name || c.split_once(':').is_some_and(|(_, k)| k == name) || name.split_once(':').is_some_and(|(_, k)| k == c)
        })
    }
    fn creatures(&self) -> Vec<String> {
        self.creatures.to_vec()
    }
    fn given(&self, name: &str) -> Option<&str> {
        self.given?.get(name).map(String::as_str)
    }
    fn kept(&self, what: &str) -> Vec<String> {
        if self.op || self.staff { self.kept.0.get(what).cloned().unwrap_or_default() } else { vec![] }
    }
    fn blocks(&self, typed: &str) -> Vec<String> {
        item_names(typed).into_iter().filter(|n| self.is_block(n)).collect()
    }
}

/// What this line asks for, if it's a command: None when it doesn't start
/// with a slash, so it's for chat.
pub fn read(text: &str, w: &Words) -> Option<Result<Command, Failure>> {
    Some(TREE.read(text, w)?.map(|r| (r.run)(&r.args)))
}

/// The commands a player may type, and what each does, for `/help`.
pub fn help(op: bool, owner: bool) -> Vec<Help> {
    TREE.help(&Words { players: &[], op, owner, staff: false, maker: false, cheats: true, creatures: &[], everyone: false, given: None, kept: &marks::NO_NAMES })
}

/// Every command there is, for the website's field guide.
#[cfg(test)]
pub fn list() -> Vec<potluck_commands::Listed> {
    TREE.list()
}

/// What a player's own game does when the host has heard a command.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Do {
    /// Survival or creative, as Settings switches it.
    Mode { survival: bool },
    /// Watching: float and touch nothing.
    Spectate,
    /// Fly or land; None turns it round.
    Fly { on: Option<bool> },
    /// Lines in the chat box only this player sees: (from, words).
    Lines(Vec<(String, String)>),
    /// Words an op puts in this player's chat: who, and what (PROTOCOL 94).
    Told { by: String, words: String },
    /// Words an op puts across this player's screen (PROTOCOL 94).
    Title(String),
    /// The command log, for its page, and what an undo asked for from there
    /// would do (PROTOCOL 100).
    Log(crate::cmdlog::Page),
    Undo(crate::logpage::Would),
    /// The creations running here that this player made, by id: their
    /// commands are theirs to use (PROTOCOL 101).
    Makes(Vec<String>),
    /// A Potluck developer's powers here are on, or off (PROTOCOL 95).
    Staff(bool),
    /// Where this player wakes after a fall, by a command; None is by their
    /// bed or at the start (PROTOCOL 99).
    Wake(Option<[f32; 3]>),
}

/// What this game needs to do what the host said.
pub struct Here<'a> {
    pub chat: &'a mut Chat,
    pub settings: &'a mut crate::settings::Settings,
    pub me: &'a mut crate::player::Me,
    /// This player may fly (`Net::may_fly`).
    pub fly: bool,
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

/// What a command's words are for the party alone: they go through the
/// market, so this world's host never gets them.
pub fn party(text: &str) -> Option<String> {
    let w = Words { players: &[], op: false, owner: false, staff: false, maker: false, cheats: true, creatures: &[], everyone: false, given: None, kept: &marks::NO_NAMES };
    match read(text, &w) {
        Some(Ok(Command::Party(words))) => Some(words),
        _ => None,
    }
}

/// Seconds between asking the market again while a developer's powers are
/// on, so the host hears when they're taken away (`Net::VOUCHED_FOR`).
pub const VOUCH_AGAIN: f64 = 15.0 * 60.0;

/// Whether this needs the market's word that a Potluck developer typed it.
pub fn asks_for_staff(text: &str) -> bool {
    let w = Words { players: &[], op: false, owner: false, staff: true, maker: false, cheats: true, creatures: &[], everyone: false, given: None, kept: &marks::NO_NAMES };
    matches!(read(text, &w), Some(Ok(Command::Staff(Some(_)))))
}

/// Whether the answer to this may be a trip this game takes.
pub fn asks_to_go(text: &str) -> bool {
    let w = Words { players: &[], op: true, owner: false, staff: false, maker: false, cheats: true, creatures: &[], everyone: false, given: None, kept: &marks::NO_NAMES };
    matches!(read(text, &w), Some(Ok(Command::Tp(..) | Command::TpTo(_))))
}

/// Does on this game what the host said a command comes to.
pub fn own(what: Do, mut h: Here) {
    match what {
        Do::Lines(lines) => {
            for (who, words) in lines {
                h.chat.note(&who, &words, h.now);
            }
        }
        // an op's words are chat: a parent who turned it off hears none
        Do::Told { .. } | Do::Title(_) if h.chat.muted => {}
        Do::Told { by, words } => h.chat.note(&by, &words, h.now),
        Do::Title(title) => {
            let n = h.me.stage.card.as_ref().map_or(1, |c| c.n.wrapping_add(1));
            h.me.stage.card = Some(crate::stage::Card { title, color: [255, 255, 255], seconds: 4.0, n, ..Default::default() });
            h.me.stage = std::mem::take(&mut h.me.stage).tidy();
        }
        // `chat::acts` has the menus
        Do::Log(page) => h.chat.page = Some(page),
        Do::Undo(w) => h.chat.would = Some(w),
        Do::Makes(ids) => {
            h.chat.makes = ids;
            h.chat.kinds_at = 0.0;
        }
        Do::Staff(on) => {
            h.chat.staff = on;
            h.chat.vouch_at = h.now + VOUCH_AGAIN;
            h.say(if on { "Potluck developer: every command here is yours for 30 minutes. Each one is in this world's log. /staff off ends it." } else { "You're not using a developer's powers here any more." });
        }
        Do::Wake(at) => h.me.wake = at.map(Vec3::from_array).filter(|p| p.is_finite()),
        Do::Spectate => {
            h.settings.spectator = true;
            h.say("Spectator: you float and watch. /gamemode creative or survival ends it.");
        }
        Do::Mode { survival } if survival == h.settings.survival && !h.settings.spectator => h.say(if survival { "You're in survival already." } else { "You're in creative already." }),
        Do::Mode { survival } => {
            h.settings.spectator = false;
            h.settings.survival = survival;
            h.settings.save();
            h.say(if survival { "Survival: health, and blocks that run out." } else { "Creative: build with everything." });
        }
        Do::Fly { .. } if h.settings.spectator => h.say("Spectators already float. /gamemode creative or survival ends it."),
        Do::Fly { .. } if !h.fly => h.say("You can't fly here now."),
        Do::Fly { on } => {
            let on = on.unwrap_or(!h.me.flying);
            h.me.flying = on;
            if on {
                h.me.vel.y = 0.0;
            }
            h.say(if on { "Flying: Jump rises, Crouch sinks." } else { "Walking." });
        }
    }
}

/// Somewhere the host says to go: where this game asked to (`/tp`), or
/// where an op sends this player (`by`).
#[derive(Clone, Debug, PartialEq)]
pub struct Going {
    /// Who's there, or the place.
    pub name: String,
    pub at: Vec3,
    /// Just there if it's clear, or else on the ground at that spot.
    pub exact: bool,
    /// The op who sent this player, if one did.
    pub by: Option<String>,
}

/// Goes where the host says `/tp` goes, if this game asked, or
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
                travel.start(me, g.at, g.exact, &g.name, 0.0);
            }
            None if !std::mem::take(&mut chat.asked) => {}
            // whether they're riding or have just been somewhere, only this game knows
            None => match may_go(&Goal::Player, trips.0, trips.1, me.riding.is_some(), travel.rest) {
                Ok(wait) => travel.start(me, g.at, g.exact, &g.name, wait),
                Err(why) => toasts.push(why),
            },
        }
    }
}

/// Someone in the world, as the host knows them.
#[derive(Clone, Debug, Default)]
pub struct Player {
    pub id: u32,
    pub name: String,
    /// Younger: private messages only with their friends.
    pub young: bool,
    /// Incognito: no private messages either way, and nobody goes to them.
    pub quiet: bool,
    /// Who they take private messages from: friends only when younger.
    pub inbox: crate::settings::Inbox,
    /// Which players here those are (friends, or their party), by their own
    /// game's word (`pals`). Empty and unused for `Inbox::Anyone`.
    pub friends: Vec<u32>,
    pub pos: Vec3,
    /// Round and up. Only who typed the command has said how far up or down
    /// they look; the others look level.
    pub way: (f32, f32),
    pub op: bool,
    /// A Potluck developer who may be one here (the market said so just
    /// now), and one who is: every command there is, until it runs out.
    pub vouched: bool,
    pub staff: bool,
    /// What's theirs here by a creation of their own; None for ops, who
    /// have more, and for whoever made nothing that runs here.
    pub scope: Option<scope::Scope>,
    /// The creations here that they made, for whoever typed a command.
    pub makes: Vec<String>,
    /// An AI player, and what it last said it's doing.
    pub ai: Option<String>,
    /// Playing survival.
    pub survival: bool,
    /// The mode the world keeps them in, if it does.
    pub kept: Option<bool>,
    /// They may fly.
    pub fly: bool,
    /// Watching: they float and touch nothing.
    pub watching: bool,
    /// Their level, from XP.
    pub level: u32,
    /// What a trip goes by for them (`Net::trip_rules`).
    pub trips: (bool, bool),
}

impl Player {
    /// They may use what isn't for everyone.
    pub fn may_run(&self) -> bool {
        self.op || self.staff
    }
}

/// A command someone sent, and what the host knows to answer it.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub who: Speaker<'a>,
    pub text: &'a str,
    /// Everyone here, whoever sent it among them.
    pub here: &'a [Player],
    /// Every creature here, and the kinds there are.
    pub creatures: &'a [Creature],
    pub kinds: &'a [String],
    /// The scores, tags and teams there are.
    pub marks: &'a marks::Marks,
    /// The host's own player, if it has one (a server hasn't).
    pub owner: Option<u32>,
    /// The world has cheats, as far as this player goes.
    pub cheats: bool,
    /// What's in a place as far as they may know: hidden ores are rock, and
    /// land that isn't loaded is None.
    pub block: &'a dyn Fn(IVec3) -> Option<crate::blocks::BlockId>,
    /// What a sign, a pot, a frame or a shelf there holds.
    pub note: &'a dyn Fn(IVec3) -> Option<crate::holders::Note>,
    /// The world has chat.
    pub chat: bool,
    pub now: f64,
    /// It's a line of a function.
    pub inside: Option<functions::Inside<'a>>,
    /// The commands creations here have of their own.
    pub made: &'a made::Commands,
}

impl<'a> Asked<'a> {
    /// What whoever typed it is held to, if they're here only as a
    /// creation's maker.
    pub fn scope(&self) -> Option<&'a scope::Scope> {
        self.here.iter().find(|p| p.id == self.who.id && !p.may_run())?.scope.as_ref()
    }

    /// What commands keep as far as a creation's maker goes, who types them
    /// by hand: their creations' own and nothing of the world's. None for
    /// anyone else, and in functions, which have their creation's already.
    fn theirs(&self) -> Option<marks::Marks> {
        self.scope().filter(|_| self.inside.is_none()).map(|s| self.marks.only(&s.creations))
    }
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
    /// Blocks to change.
    Blocks { by: u32, job: undo::Job },
    /// Something `/data` keeps, changed.
    Data { by: u32, change: data::Change },
    /// Scores, tags and teams, and who that's about (and whose score it goes by).
    Marks { by: u32, of: String, how: marks::How, who: Option<marks::Holder>, from: Option<marks::Holder> },
    /// One of the world's settings: says it, or sets it.
    Setting { by: u32, name: Option<&'static str>, to: Option<&'static str> },
    /// What `/undo` would do, or do it. `host`: they own the world, or are
    /// staff. `mine`: only their own, on what their creation made.
    Undo { by: u32, which: undo::Which, host: bool, mine: bool },
    /// What's in the command log, for them.
    Log { who: u32, find: crate::cmdlog::Look },
    /// A Potluck developer's powers begin or end.
    Staff { who: u32, on: bool },
    /// Someone's sent off.
    Kick { who: u32, by: u32, why: String },
    /// Someone here is kept out from now on.
    Ban { who: u32, by: u32, why: String },
    /// A handle is, whoever has it, unless it's another op's; the host may ban those too.
    BanHandle { handle: String, by: u32, host: bool },
    Pardon { who: String, by: u32 },
    Allow { who: String, on: bool, by: u32 },
    /// Words in everyone's chat.
    Say { by: u32, words: String, plain: Option<crate::chat::Plain> },
    /// A sound for one player.
    Sound { to: u32, name: &'static str },
    /// Something their own game does.
    Own { who: u32, what: Do },
    /// A line on someone's screen.
    Tell { who: u32, text: String },
    /// Things for a player's pockets (the host's word on `/give`).
    Give { to: u32, thing: crate::items::Thing, n: u32, by: u32 },
    /// The world's starting kit for a player (the host's word on `/kit`).
    Kit { to: u32, by: u32 },
    /// Takes what someone carries: everything, or one thing.
    Clear { to: u32, thing: Option<crate::items::Thing>, n: Option<u32>, by: u32 },
    Xp { to: u32, how: XpHow, by: u32 },
    Effect { to: u32, what: &'static str, seconds: f32, power: u8, by: u32 },
    EndEffect { to: u32, what: Option<&'static str>, by: u32 },
    Spawnpoint { to: u32, at: Option<IVec3>, by: u32 },
    Summon { name: String, at: Vec3, by: u32 },
    Kill { who: Who, by: u32 },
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
    /// A function runs, as and from where this is.
    Function { by: u32, name: String, run: Run },
    /// Which functions there are.
    Functions { by: u32 },
    /// A creation's own command does what it does.
    Made { by: u32, asked: made::Made, run: Run },
    /// A function runs in so many seconds, or (None) no longer does.
    Schedule { by: u32, name: String, after: Option<f32> },
    Timers { by: u32 },
    /// Someone goes through a portal, by its id or name (`travel`).
    Portal { who: u32, to: String },
    /// A player asked which worlds there are.
    Worlds { who: u32 },
    /// The world's functions and commands are read again, and those that run
    /// as it starts do.
    Reload { by: u32 },
    /// What a question's answer is as a number, for `store`.
    Value(i64),
    /// It wasn't done, and why, where the next answer keeps that.
    Refused { who: u32, why: String },
    /// What came of the answers before it goes in these scores.
    Keep { by: u32, to: Vec<execute::Keep> },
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

/// A player by their id where a name goes, for ones a selector found (two
/// can share a name). Nobody can type it: a line's control letters go.
fn by_id(id: u32) -> String {
    format!("\u{1}{id}")
}

fn named<'a>(here: &'a [Player], name: &str) -> Option<&'a Player> {
    match name.strip_prefix('\u{1}') {
        Some(id) => here.iter().find(|p| Ok(p.id) == id.parse()),
        None => here.iter().find(|p| p.name.trim() == name),
    }
}

/// The player a command named, or whoever typed it when it named nobody.
/// (The console isn't a player, though it's among `here` to have ops' rights.)
fn whom<'a>(here: &'a [Player], who: u32, name: &str) -> Result<&'a Player, String> {
    let found = if name.is_empty() { here.iter().find(|p| p.id == who) } else { named(here, name) };
    found.filter(|p| p.id != crate::chat::CONSOLE).ok_or_else(|| "Say who: that needs a player's name.".into())
}

/// A line as the host reads it, before anything's decided.
pub struct Heard {
    /// The command's own name, if there's one like it.
    pub name: Option<&'static str>,
    /// It isn't for everyone.
    pub gated: bool,
    /// Everyone it's about, by id.
    pub about: Vec<u32>,
    /// What it asks for, once for each player its selector found, or what's
    /// wrong with it.
    pub what: Result<Vec<(Run, Command)>, String>,
    /// How much of the line the log may keep: what's after it was private.
    pub keep: usize,
    /// A creation's own command, which the log starts an entry for whoever
    /// it's for, as it may change things.
    pub made: bool,
}

/// Reads a line someone sent.
pub fn hear(ask: &Asked) -> Option<Heard> {
    let theirs = ask.theirs();
    let ask = &Asked { marks: theirs.as_ref().unwrap_or(ask.marks), ..*ask };
    if let Some(heard) = ask.made.hear(ask) {
        return Some(heard);
    }
    let players: Vec<String> = ask.here.iter().filter(|p| p.id != crate::chat::CONSOLE).map(|p| p.name.clone()).collect();
    let own = ask.here.iter().find(|p| p.id == ask.who.id);
    let (op, staff) = (own.is_some_and(Player::may_run), own.is_some_and(|p| p.staff));
    let vouched = staff || own.is_some_and(|p| p.vouched);
    let r = match TREE.read(ask.text, &Words { players: &players, op: op || ask.inside.is_some(), owner: staff || ask.owner == Some(ask.who.id), staff: vouched, maker: own.is_some_and(|p| p.scope.is_some()), cheats: ask.cheats || staff, creatures: ask.kinds, everyone: true, given: ask.inside.and_then(|i| i.given), kept: &marks::NO_NAMES })? {
        Ok(r) => r,
        Err(f) => return Some(Heard { name: f.name, gated: f.gated, about: vec![], what: Err(f.to_string()), keep: if matches!(f.why, Why::Alone(_)) { f.at.start } else { ask.text.len() }, made: false }),
    };
    let steps: Vec<Step> = r.steps.iter().filter_map(|(f, a)| if let Command::Step(s) = f(a) { Some(s) } else { None }).collect();
    // a test at the end of a line is asked as well, and says it passed
    let last = if let Command::Step(s) = (r.run)(&r.args) { Some(s) } else { None };
    let counts = steps.iter().any(|s| matches!(s, Step::Store { .. }));
    let what = if let Some(last) = last.as_ref().filter(|_| counts) { execute::runs(&steps, ask).map(|runs| (execute::counted(runs, last, ask), vec![])) } else { execute::runs(steps.iter().chain(&last), ask).and_then(|runs| if last.is_some() { Ok((vec![(Run::new(ask), Command::Passed(runs.len()))], vec![])) } else { execute::spread(runs, &r.args, r.run, ask) }) };
    let (what, about) = match what {
        Ok((lines, about)) => (Ok(lines), about),
        Err(why) => (Err(why), vec![]),
    };
    Some(Heard { name: Some(r.name), gated: r.gated, about, what, keep: ask.text.len(), made: false })
}

/// The host's word on a command a player sent: what to do, or why not
/// (empty when there's nothing to say).
#[cfg(test)]
pub fn host(chat: &mut Chat, ask: Asked) -> Result<Vec<Answer>, String> {
    let Some(heard) = hear(&ask) else { return Err(String::new()) };
    let mut out = vec![];
    for (run, cmd) in heard.what? {
        out.extend(decide(chat, ask, &run, cmd)?);
    }
    Ok(out)
}

/// What the host does about a command it has read, or why not.
pub fn decide(chat: &mut Chat, ask: Asked, run: &Run, cmd: Command) -> Result<Vec<Answer>, String> {
    // whoever asks for a trigger, it's answered like anyone does
    let theirs = if let Command::Marks(marks::How::Answer { .. }) = cmd { None } else { ask.theirs() };
    let ask = Asked { marks: theirs.as_ref().unwrap_or(ask.marks), ..ask };
    let out = if run.store.is_empty() {
        decided(chat, ask, run, cmd)?
    } else {
        // what it runs doesn't keep anything there again
        let once = Run { store: vec![], ..run.clone() };
        let later = |a: &Answer| matches!(a, Answer::Blocks { .. } | Answer::Function { .. } | Answer::Made { .. } | Answer::Undo { .. });
        let passed = if let Command::Passed(n) = cmd { Some(n as i64) } else { None };
        let mut out = match decided(chat, ask, &once, cmd) {
            Ok(out) if run.store.iter().any(|k| k.result) && out.iter().any(later) => return Err("What that comes to is known only later, so store result can't keep it: store success can, and a function can set a score.".into()),
            Ok(out) => out,
            Err(why) => vec![Answer::Refused { who: ask.who.id, why }],
        };
        out.extend(passed.map(Answer::Value));
        out.push(Answer::Keep { by: ask.who.id, to: run.store.clone() });
        out
    };
    // a creation's maker, who's no op: only what's their creation's
    if let Some(s) = ask.scope() {
        out.iter().try_for_each(|a| s.lets(a, &ask))?;
    }
    Ok(out)
}

fn decided(chat: &mut Chat, ask: Asked, run: &Run, cmd: Command) -> Result<Vec<Answer>, String> {
    let Asked { who, here, owner, chat: allowed, now, .. } = ask;
    let own = here.iter().find(|p| p.id == who.id);
    let op = own.is_some_and(Player::may_run);
    let ops_only = |what: &str| if op { Ok(()) } else { Err(what.to_string()) };
    let find = |name: &str| whom(here, who.id, name);
    // the console has no body to move or switch
    let me = || own.filter(|p| p.id != crate::chat::CONSOLE).ok_or_else(|| "The console isn't a player: name one.".to_string());
    // someone incognito is gone to and sent about by nobody but the world's host
    let host = owner == Some(who.id);
    let owns = host || own.is_some_and(|p| p.staff);
    let guarded = |p: &Player| if p.quiet && !host { Err(format!("You can't teleport to {}.", p.name)) } else { Ok(()) };
    // only the host puts words in front of a younger player, whose private lines are their friends'
    let readable = |p: &Player, hint: &str| if (p.young || p.quiet) && !host && p.id != who.id { Err(format!("You can't write to {}{hint}.", p.name)) } else { Ok(()) };
    // a younger player's words go in chat under their own name, not as the server's or on others' screens
    let grown = || if who.young { Err("Younger players write in chat only.".to_string()) } else { Ok(()) };
    // a younger player's private lines are between them and their friends,
    // whoever's op or host
    let private = |to: &Player| {
        if to.id == who.id {
            Ok(())
        } else if to.quiet {
            Err(format!("{} can't get private messages.", to.name))
        } else if who.young && !own.is_some_and(|p| p.friends.contains(&to.id)) {
            Err(format!("You can write only to your friends, and {} isn't one the market knows of.", to.name))
        } else if to.young && !to.friends.contains(&who.id) {
            Err(format!("Only {}'s friends can write to them.", to.name))
        } else if to.inbox != Inbox::Anyone && !to.friends.contains(&who.id) {
            Err(match to.inbox {
                Inbox::Party => format!("{} gets private messages only from their party.", to.name),
                _ => format!("Only {}'s friends can write to them.", to.name),
            })
        } else {
            Ok(())
        }
    };
    // what an op writes others read, so it goes through chat's list as chat does
    let words = |chat: &Chat, text: &str| chat.mask(&tidy(text));
    let handle_of = |typed: &str| crate::door::handle(typed).ok_or_else(|| "That takes a market handle, like @ada.".to_string());
    // who may be sent off: not yourself, whoever's world it is, or (unless
    // it's you) another op, so one bad op can't clear the others out
    let sendable = |p: &Player| {
        if p.id == who.id {
            Err("That's you.".to_string())
        } else if Some(p.id) == owner {
            Err(format!("It's {}'s world.", p.name))
        } else if p.may_run() && !owns {
            Err(format!("{} is an op: only whoever owns this world can send them off.", p.name))
        } else {
            Ok(())
        }
    };
    if matches!(cmd, Command::Msg { .. } | Command::Reply(_)) && own.is_some_and(|p| p.quiet) {
        return Err("Private messages are off while you're incognito.".into());
    }
    match cmd {
        Command::Msg { to, words } => {
            let to = find(&to)?;
            private(to)?;
            chat.private(who, to, &words, allowed, now).map(|l| vec![Answer::Private(l)])
        }
        Command::Reply(words) => {
            let Some(last) = chat.replies.get(&who.id).copied() else { return Err("Nobody's sent you a private message yet.".into()) };
            let Some(to) = here.iter().find(|p| p.id == last) else { return Err("Whoever sent you that has left.".into()) };
            private(to)?;
            chat.private(who, to, &words, allowed, now).map(|l| vec![Answer::Private(l)])
        }
        Command::TpTo(name) => {
            let them = find(&name)?;
            if them.id == who.id {
                return Err("That's you.".into());
            }
            may_go(&Goal::Player, me()?.trips.0, me()?.trips.1, false, 0.0)?;
            guarded(them)?;
            Ok(vec![Answer::Go { who: who.id, going: Going { name: them.name.clone(), at: them.pos, exact: true, by: None } }])
        }
        Command::TpSend { name, to } => {
            let (them, to) = (find(&name)?, find(&to)?);
            if them.id == to.id {
                return Err(format!("{} is there already.", them.name));
            }
            if them.quiet && !host {
                return Err(format!("You can't teleport {}.", them.name));
            }
            guarded(to)?;
            let mut out = vec![Answer::Go { who: them.id, going: Going { name: to.name.clone(), at: to.pos, exact: true, by: (them.id != who.id).then(|| who.name.chars().take(20).collect()) } }];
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
            if them.kept == Some(survival) {
                return Err(format!("{} is kept in {line} already.", them.name));
            }
            let mut out = vec![Answer::Powers { who: them.id, op: them.op, kept: Some(survival) }];
            if them.id != who.id {
                out.push(Answer::Tell { who: them.id, text: format!("{} keeps you in {line}.", who.name) });
                out.push(Answer::Tell { who: who.id, text: format!("{} is in {line} now.", them.name) });
            }
            Ok(out)
        }
        Command::Mode { survival } => {
            let own = me()?;
            match own.kept {
                // an op the world keeps in a mode is kept in the other
                Some(_) if op && !host => Ok(vec![Answer::Powers { who: who.id, op: own.op, kept: Some(survival) }]),
                Some(k) if k != survival => Err(kept_line(k).into()),
                _ => Ok(vec![Answer::Own { who: who.id, what: Do::Mode { survival } }]),
            }
        }
        Command::Spectate => match me()?.kept {
            Some(k) if !op => Err(kept_line(k).into()),
            _ => Ok(vec![Answer::Own { who: who.id, what: Do::Spectate }]),
        },
        Command::TpAt { name, x, y, z } => {
            let them = find(&name)?;
            if them.quiet && !host && them.id != who.id {
                return Err(format!("You can't teleport {}.", them.name));
            }
            let (at, name) = spot_of(run, x, y, z)?;
            let mut out = vec![Answer::Go { who: them.id, going: Going { name: name.clone(), at, exact: true, by: (them.id != who.id).then(|| who.name.chars().take(20).collect()) } }];
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("Sent {} to {name}.", them.name) });
            }
            Ok(out)
        }
        Command::Tp(x, y, z) => {
            let own = me()?;
            let (at, name) = spot_of(run, x, y, z)?;
            may_go(&Goal::Spot, own.trips.0, own.trips.1, false, 0.0)?;
            Ok(vec![Answer::Go { who: who.id, going: Going { name, at, exact: y.is_some(), by: None } }])
        }
        Command::Help => Ok(vec![Answer::Own { who: who.id, what: Do::Lines(TREE.help(&Words { players: &[], op, owner: owns, staff: own.is_some_and(|p| p.staff || p.vouched), maker: own.is_some_and(|p| p.scope.is_some()), cheats: true, creatures: &[], everyone: false, given: None, kept: &marks::NO_NAMES }).into_iter().map(|h| (h.how, h.what.into())).chain(ask.made.help(&ask, None)).collect()) }]),
        Command::HelpOf(name) => {
            let w = Words { players: &[], op, owner: owns, staff: own.is_some_and(|p| p.staff || p.vouched), maker: own.is_some_and(|p| p.scope.is_some()), cheats: true, creatures: &[], everyone: false, given: None, kept: &marks::NO_NAMES };
            let name = name.trim().trim_start_matches('/').to_lowercase();
            let mut lines: Vec<(String, String)> = TREE.help(&w).into_iter().filter(|h| h.how[1..].split(' ').next() == Some(&name)).map(|h| (h.how, h.what.into())).collect();
            if lines.is_empty() {
                lines = ask.made.help(&ask, Some(&name));
            }
            if lines.is_empty() {
                return Err(format!("There's no /{}. /help lists the commands.", name.chars().take(20).collect::<String>()));
            }
            if name == "log" {
                lines.extend(crate::cmdlog::HELP.iter().map(|(a, b)| (a.to_string(), b.to_string())));
            }
            Ok(vec![Answer::Own { who: who.id, what: Do::Lines(lines) }])
        }
        Command::Blocks { from, to, block, how } => {
            let named = |n: &str| crate::blocks::by_name(n).ok_or_else(|| format!("There's no block called {}.", n.chars().take(30).collect::<String>()));
            let block = named(&block)?;
            let how = match how {
                Fill::All => undo::How::All,
                Fill::Keep => undo::How::Keep,
                Fill::Hollow => undo::How::Hollow,
                Fill::Outline => undo::How::Outline,
                Fill::Only(old) => undo::How::Only(named(&old)?),
            };
            let place = |at: At| run.block(at.0, at.1, at.2);
            let a = place(from)?;
            let b = to.map_or(Ok(a), place)?;
            let (lo, hi) = (a.min(b), a.max(b));
            changeable(&ask, lo, hi)?;
            Ok(vec![Answer::Blocks { by: who.id, job: undo::Job::fill(lo, hi, block, how, own.is_some_and(|p| p.staff)) }])
        }
        Command::Clone { from, corner, to, masked, cut } => {
            let place = |at: At| run.block(at.0, at.1, at.2);
            let (a, b, to) = (place(from)?, place(corner)?, place(to)?);
            let (lo, hi) = (a.min(b), a.max(b));
            changeable(&ask, lo, hi)?;
            changeable(&ask, to, to + (hi - lo))?;
            Ok(vec![Answer::Blocks { by: who.id, job: undo::Job::copy(lo, hi, to, masked, cut, own.is_some_and(|p| p.staff)) }])
        }
        Command::Function(name) => {
            let name = functions::whole_name(&ask, &name)?;
            Ok(vec![Answer::Function { by: who.id, name, run: run.clone() }])
        }
        // who may was looked at as it was read (`made::Commands::hear`)
        Command::Made(m) => Ok(vec![Answer::Made { by: who.id, asked: m.masked(who.young, &|t| chat.mask(t))?, run: run.clone() }]),
        Command::Functions => Ok(vec![Answer::Functions { by: who.id }]),
        Command::Schedule { name, after } => Ok(vec![Answer::Schedule { by: who.id, name: functions::whole_name(&ask, &name)?, after }]),
        Command::Timers => Ok(vec![Answer::Timers { by: who.id }]),
        Command::Setting { name, to } => Ok(vec![Answer::Setting { by: who.id, name, to }]),
        Command::Undo(undo::Which::By { name, .. }) if name.is_empty() => Err("Say whose: /undo by=NAME since=1h.".into()),
        Command::Undo(undo::Which::By { since: Some(-1), .. }) => Err("since: expected a time like 30m, 2h or 3d.".into()),
        Command::Undo(which) => Ok(vec![Answer::Undo { by: who.id, which, host: owns, mine: own.is_some_and(|p| p.scope.is_some()) }]),
        Command::Log(find) => {
            if find.near.is_some() {
                run.asks_from_here()?;
            }
            Ok(vec![Answer::Log { who: who.id, find: find.look(run.at)? }])
        }
        Command::Nothing(why) => Err(why),
        Command::Reload => Ok(vec![Answer::Reload { by: who.id }]),
        Command::Passed(n) => Ok(vec![Answer::Tell { who: who.id, text: if n == 1 { "That's so.".into() } else { format!("That's so {n} times.") } }]),
        // never decided: a line's steps are taken as it's read
        Command::Step(_) => Err("Say what to run.".into()),
        // the market carries it; only that it was used comes here
        Command::Party(_) => Ok(vec![]),
        Command::Staff(on) => {
            let own = me()?;
            match on {
                Some(why) if why.trim().is_empty() => Err("Say why: /staff on REASON.".into()),
                Some(_) => Ok(vec![Answer::Staff { who: who.id, on: true }]),
                None if !own.staff => Err("You're not using a developer's powers here.".into()),
                None => Ok(vec![Answer::Staff { who: who.id, on: false }]),
            }
        }
        Command::Op(name) => {
            let them = find(&name)?;
            if them.op {
                return Err(format!("{} is an op already.", them.name));
            }
            Ok(vec![Answer::Powers { who: them.id, op: true, kept: them.kept }, Answer::Tell { who: who.id, text: format!("{} is an op until they leave.", them.name) }])
        }
        Command::Deop(name) => {
            let them = find(&name)?;
            if Some(them.id) == owner {
                return Err(format!("{} is the world's host, and always an op.", them.name));
            }
            if !them.op {
                return Err(format!("{} isn't an op.", them.name));
            }
            let mut out = vec![Answer::Powers { who: them.id, op: false, kept: them.kept }];
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("{} isn't an op now.", them.name) });
            }
            Ok(out)
        }
        Command::Kick { name, why } => {
            let them = find(&name)?;
            sendable(them)?;
            if !why.is_empty() {
                grown()?;
                readable(them, ": leave the reason out")?;
            }
            Ok(vec![Answer::Kick { who: them.id, by: who.id, why: words(chat, &why) }])
        }
        Command::Ban { name, why } => {
            let them = find(&name)?;
            sendable(them)?;
            if !why.is_empty() {
                grown()?;
                readable(them, ": leave the reason out")?;
            }
            if them.ai.is_some() {
                return Err("AI players have no handle to ban: /ai stop sends them away.".into());
            }
            Ok(vec![Answer::Ban { who: them.id, by: who.id, why: words(chat, &why) }])
        }
        Command::BanHandle(typed) => {
            let handle = handle_of(&typed)?;
            Ok(vec![Answer::BanHandle { handle, by: who.id, host: owns }])
        }
        Command::Pardon(name) => Ok(vec![Answer::Pardon { who: name, by: who.id }]),
        Command::Allow { who: typed, on } => {
            let handle = if typed.is_empty() { typed } else { handle_of(&typed)? };
            Ok(vec![Answer::Allow { who: handle, on, by: who.id }])
        }
        Command::Say(text) => {
            grown()?;
            let (words, plain) = chat.filter(&tidy(&text));
            Ok(vec![Answer::Say { by: who.id, words, plain }])
        }
        Command::Tellraw { name, words: text } => {
            grown()?;
            let them = find(&name)?;
            readable(them, "")?;
            let mut out = vec![Answer::Own { who: them.id, what: Do::Told { by: who.name.chars().take(20).collect(), words: words(chat, &text) } }];
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("Told {}.", them.name) });
            }
            Ok(out)
        }
        Command::Title { name, words: text } => {
            grown()?;
            let them = find(&name)?;
            readable(them, "")?;
            let mut out = vec![Answer::Own { who: them.id, what: Do::Title(words(chat, &text)) }];
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("Put it on {}'s screen.", them.name) });
            }
            Ok(out)
        }
        Command::Playsound { sound, name } => {
            let them = find(&name)?;
            let mut out = vec![Answer::Sound { to: them.id, name: sound }];
            if them.id != who.id {
                out.push(Answer::Tell { who: who.id, text: format!("Played {sound} for {}.", them.name) });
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
        Command::Clear { name, item, n } => {
            let thing = match item.as_str() {
                "" => None,
                i => Some(crate::items::by_name(i).ok_or_else(|| format!("There's no {} to take.", i.chars().take(30).collect::<String>()))?),
            };
            Ok(vec![Answer::Clear { to: find(&name)?.id, thing, n, by: who.id }])
        }
        Command::Xp { name, how } => Ok(vec![Answer::Xp { to: find(&name)?.id, how, by: who.id }]),
        Command::Effect { name, what, seconds, power } => Ok(vec![Answer::Effect { to: find(&name)?.id, what, seconds, power, by: who.id }]),
        Command::EndEffect { name, what } => Ok(vec![Answer::EndEffect { to: find(&name)?.id, what, by: who.id }]),
        Command::Spawnpoint { name, at } => {
            let at = at.map(|(x, y, z)| run.block(x, y, z)).transpose()?;
            if at.is_some_and(|p| !crate::world::in_border(crate::world::key_of(p.x, p.z))) {
                return Err("That's past the edge of the world.".into());
            }
            Ok(vec![Answer::Spawnpoint { to: find(&name)?.id, at, by: who.id }])
        }
        Command::Summon { creature, at } => {
            let here = (Coord::On(0.0), Some(Coord::On(0.0)), Coord::On(0.0));
            let (x, y, z) = at.unwrap_or(here);
            // checks what may be asked from here too: it would show where that is
            let p = run.block(x, y, z)?;
            if !crate::world::in_border(crate::world::key_of(p.x, p.z)) {
                return Err("That's past the edge of the world.".into());
            }
            if !(crate::world::MIN_Y..crate::world::WY).contains(&p.y) {
                return Err(format!("The world goes from {} to {} high.", crate::world::MIN_Y + 1, crate::world::WY - 1));
            }
            // a whole number is the middle of that block
            let mid = |c: Coord| if matches!(c, Coord::At(v) if v.fract() == 0.0) { 0.5 } else { 0.0 };
            let at = run.place(x, y, z)? + Vec3::new(mid(x), 0.0, mid(z));
            Ok(vec![Answer::Summon { name: creature, at, by: who.id }])
        }
        Command::Kill(name) => {
            let them = match creatures::named(ask.creatures, &name) {
                Some(c) => Who::Creature(c.id),
                None => Who::Player(find(&name)?.id),
            };
            Ok(vec![Answer::Kill { who: them, by: who.id }])
        }
        Command::Data(what) => Ok(match data::decide(what, run, &ask, chat)? {
            Ok(change) => vec![Answer::Data { by: who.id, change }],
            Err((text, n)) => vec![Answer::Value(n), Answer::Tell { who: who.id, text }],
        }),
        Command::Marks(mut how) => {
            if let marks::How::Answer { .. } = how {
                return marks::answer(how, &ask, me()?).map(|a| vec![a]);
            }
            let of = how.of(&ask)?;
            let them = how.who().map(|n| marks::holder(&ask, n)).transpose()?;
            let from = if let marks::How::Operate { from, .. } = &how { Some(marks::holder(&ask, from)?) } else { None };
            Ok(vec![Answer::Marks { by: who.id, of, how, who: them, from }])
        }
        Command::Heal(name) => Ok(vec![Answer::Vital { to: find(&name)?.id, by: who.id, feed: false }]),
        Command::Feed(name) => Ok(vec![Answer::Vital { to: find(&name)?.id, by: who.id, feed: true }]),
        Command::Fly { name, on } if name.is_empty() || own.is_some_and(|p| named(here, &name).is_some_and(|n| n.id == p.id)) => {
            let own = me()?;
            if !own.fly {
                return Err(if own.survival { "Flying is off in survival. An op can allow it: /fly NAME on." } else { "An op turned off your flying." }.into());
            }
            Ok(vec![Answer::Own { who: who.id, what: Do::Fly { on } }])
        }
        Command::Fly { name, on } => {
            ops_only("Only ops can change someone else's flying. /fly alone is yours.")?;
            let them = find(&name)?;
            if them.may_run() {
                return Err(format!("{} is an op, so can always fly.", them.name));
            }
            let now = them.fly;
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
            Ok(vec![Answer::Home { who: who.id }])
        }
        Command::Find => {
            Ok(vec![Answer::Find { who: who.id }])
        }
        Command::Lobby => {
            Ok(vec![Answer::Portal { who: who.id, to: crate::portals::LOBBY.into() }])
        }
        Command::World(to) => {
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
    }
}

/// Whether one command may change all of this box, or why not.
fn changeable(ask: &Asked, lo: IVec3, hi: IVec3) -> Result<(), String> {
    // the bottom of the world stays
    if lo.y <= crate::world::MIN_Y || hi.y >= crate::world::WY {
        return Err(format!("The world goes from {} to {} high.", crate::world::MIN_Y + 1, crate::world::WY - 1));
    }
    let n = undo::volume(lo, hi);
    if n > undo::MAX_CHANGE {
        return Err(format!("That's {n} blocks, and 32,768 at once is the most."));
    }
    let (first, last) = (crate::world::key_of(lo.x, lo.z), crate::world::key_of(hi.x, hi.z));
    let mut columns = (first.x..=last.x).flat_map(|x| (first.y..=last.y).map(move |z| IVec3::new(x, 0, z) * crate::world::CHUNK));
    if columns.any(|c| (ask.block)(c).is_none()) {
        return Err("Some of that is land that isn't loaded: someone has to be nearer.".into());
    }
    Ok(())
}

/// Where someone goes for these coordinates, and what it's called.
fn spot_of(run: &Run, x: Coord, y: Option<Coord>, z: Coord) -> Result<(Vec3, String), String> {
    let from_here = [Some(x), y, Some(z)].into_iter().flatten().any(|c| !matches!(c, Coord::At(_)));
    if let Some(name) = run.hidden.as_ref().filter(|_| from_here) {
        return Err(format!("You can't teleport to {name}."));
    }
    let at = run.place(x, y, z)?;
    let edge = (crate::world::BORDER - 2) as f32;
    if !at.is_finite() || at.x.abs() > edge || at.z.abs() > edge {
        return Err("That's past the edge of the world.".into());
    }
    let name = match y {
        Some(_) => format!("{}, {}, {}", at.x.floor(), at.y.floor(), at.z.floor()),
        None => format!("{}, {}", at.x.floor(), at.z.floor()),
    };
    Ok((at, name))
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

/// The same, with what creations here have of their own.
pub fn candidates_with(text: &str, w: &Words, made: &made::Commands) -> (usize, Vec<String>) {
    match made.candidates(text, w) {
        made::Offers::Theirs(all) => all,
        made::Offers::Both(more) => {
            let (at, mut all) = candidates(text, w);
            all.extend(more);
            all.sort();
            (at, all)
        }
        made::Offers::Ours => candidates(text, w),
    }
}

#[cfg(test)]
pub fn tab(text: &str, w: &Words) -> Tab {
    potluck_commands::tab(&TREE, text, w)
}

#[cfg(test)]
pub fn picked(text: &str, w: &Words, choice: &str) -> String {
    potluck_commands::picked(&TREE, text, w, choice)
}

impl Chat {
    /// A private line from one player to another who may write to them
    /// (`decide` asks that).
    pub fn private(&mut self, who: Speaker, to: &Player, text: &str, allowed: bool, now: f64) -> Result<Line, String> {
        if !allowed {
            return Err("Chat is off in this world.".into());
        }
        if to.id == who.id {
            return Err("That's you.".into());
        }
        let text = tidy(text);
        if text.is_empty() {
            return Err(format!("Write something for {} after their name.", to.name));
        }
        self.slow(who.id, now)?;
        if who.young && self.flags(&text) {
            return Err(crate::chat::NOT_SENT.into());
        }
        let (text, plain) = self.filter(&text);
        let line = Line {
            id: self.take_id(),
            name: who.name.chars().take(20).collect(),
            from: Source::Player(who.id),
            text,
            place: None,
            young: who.young,
            to: Some(To { id: to.id, name: to.name.chars().take(20).collect() }),
            plain,
            at: crate::hosting::now(),
        };
        self.replies.insert(to.id, who.id);
        Ok(line)
    }
}
