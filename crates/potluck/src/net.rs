//! Friends' worlds: one player hosts, the rest join over the network. The
//! host owns the world and runs every creation; when someone joins they get
//! the world and its creations, so there's nothing to install. Messages are
//! JSON in length-prefixed frames over TCP, and hosts announce themselves on
//! the local network with a UDP beacon. A world shared from home takes
//! friends over the internet too, peer to peer (`p2p.rs`), with the same
//! frames and the same events.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::time::Instant;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::creations::{Creation, Library, Origin, Payload};
use crate::creatures::{Body, Herd, Part};
use crate::game::{throw, Action, Actions};
use crate::items::Thing;
use crate::mesh::ChunkEntities;
use crate::player::{Me, MAX_HEALTH};
use crate::render::Clock;
use crate::script::Scripts;
use crate::settings::Settings;
use crate::skins::SkinId;
use crate::ui::{Focus, Screen, Toasts, WorldInfo};
use crate::transport::{self, Link, TlsFiles, Wire};
use crate::world::Voxels;

pub const PORT: u16 = 47126;
const BEACON: u16 = 47127;
/// How long a joined world's name stays on screen after joining, in seconds.
const NAME_SHOWS: f32 = 8.0;
/// Most pieces worn over a look (one a slot).
pub const MAX_WORN: usize = 9;
pub const PROTOCOL: u32 = 103;
/// How far away (in blocks, across the ground) a player hears about
/// creatures and other players.
pub const NEAR: f32 = 144.0;
/// Beyond this, players and creatures are sent a quarter as often.
const CLOSE: f32 = 32.0;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlayerSnap {
    pub id: u32,
    /// Sent when a player first comes into view, or changes name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub pos: [f32; 3],
    pub yaw: f32,
    /// What they hold (`items::Thing`, 0 for nothing), sent when it
    /// changes: none means as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Thing>,
    /// What they wear on their head, body, legs and feet and on their arm
    /// (`world.wear`), sent when it changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worn: Option<[Thing; 5]>,
    /// Their skin (`skins`), sent when they first come into view or change it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<SkinId>,
    /// How many times they've swung what's in hand, counting round
    /// (`player::Me::swings`), sent when it changes: their arm swings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swings: Option<u8>,
    /// Whether they're crouching, sent when it changes (PROTOCOL 83).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sneak: Option<bool>,
    /// The pieces they wear over their look (`pieces`, PROTOCOL 61), by id,
    /// sent when it changes; their files come as `Msg::PieceFile` first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pieces: Option<Vec<String>>,
    /// The tag on their back (`tagpass`, PROTOCOL 62), as the host checked
    /// it: `own:ID`, `house:NAME` or empty for none, sent when it changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// The color of their team (`commands::marks::COLORS`, from 1, or 0 for
    /// none, PROTOCOL 103), sent when it changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<u8>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BodySnap {
    pub id: u64,
    /// Sent when a creature first comes into view.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub creation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub phase: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rider: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// A move it's showing: which, its count, how long it lasts and what
    /// it's aimed at (PROTOCOL 80).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act: Option<(String, u32, f32, Option<[f32; 3]>)>,
    /// What it's hitched behind and how loosely, so each game can draw the
    /// line (PROTOCOL 86).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hitch: Option<(u64, f32, bool)>,
    pub rev: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Look {
    pub id: u64,
    pub rev: u32,
    pub parts: Vec<Part>,
    pub half: [f32; 3],
    pub seat: f32,
    pub rideable: bool,
    /// How fast it can go (0 for one that never moves) and whether it
    /// flies, for how it's animated.
    pub speed: f32,
    pub flies: bool,
    /// The clip it plays once as it's drawn (`clip`, PROTOCOL 64).
    #[serde(default)]
    pub clip: Option<String>,
    /// Where it's hitched to and hitches from, along its facing (PROTOCOL 86).
    #[serde(default)]
    pub hitch: (Option<f32>, Option<f32>),
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Msg {
    /// `pass` is the market's word on who this is, for worlds that ask.
    Hello {
        name: String,
        protocol: u32,
        #[serde(default)]
        pass: Option<String>,
        /// Under 13: chat always filtered, nothing from outside the world.
        #[serde(default)]
        young: bool,
        /// How they look (`skins`): the game picks one when they don't say.
        #[serde(default)]
        skin: Option<SkinId>,
        /// An AI player says so (PROTOCOL 63) and proves it holds the
        /// server's key (`ai`): the host answers with `AiChallenge`.
        #[serde(default)]
        ai: Option<crate::ai::AiHello>,
        /// The world of a server of many worlds they're going to, and the
        /// ticket their last world gave them (PROTOCOL 77, `portals`).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        world: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ticket: Option<String>,
        /// The fingerprint of the base creations this game carries
        /// (`creations::base_print`, PROTOCOL 85): a host with the same sends
        /// its running base creations as `Base`, without their files.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        base: String,
    },
    /// A base creation the host runs, which the guest carries too (their
    /// `base_print`s matched): its id and its knobs, in place of `Creation`.
    Base { id: String, knobs: BTreeMap<String, serde_json::Value> },
    /// The host's nonce for an AI player's proof (to the AI player).
    AiChallenge(String),
    /// An AI player's proof of the key (to the host): `ai::proof`.
    AiProof(String),
    /// An AI player says what it's doing, for ops' `/ai list` (to the host).
    AiStatus(String),
    /// A player wears another skin now (to the host).
    Skin(SkinId),
    /// A player without a market pass changed their name (to the host).
    Rename(String),
    /// A player wears these pieces now (to the host, PROTOCOL 61): ids, at
    /// most `MAX_WORN`, whose files follow as `PieceFile`s.
    Wear(Vec<String>),
    /// Whether this player is on the world's public map (to the host,
    /// PROTOCOL 90): only adults who turned it on get a name.
    OnMap(bool),
    /// A piece's file, under its id (both ways): kept only when it's that
    /// file and passes the checks; the host gives it to each player once.
    PieceFile { id: String, file: String },
    /// A player asks to wear a tag (to the host, PROTOCOL 62): the market's
    /// tag pass and which tag ("own", "linuxgroove" or "potluck"). The host
    /// checks the pass and tells others only what it allows.
    Tag { pass: String, choice: String },
    /// `teleport` and `chat`: what this world lets players do.
    Welcome { id: u32, seed: u32, time: f32, host: String, teleport: bool, chat: bool, #[serde(default = "yes")] screens: bool, #[serde(default = "yes")] ores: bool },
    Refused(String),
    Creation(Payload),
    Stop(String),
    /// What blocks that hold things hold now (`holders`), by place: None
    /// where a note went. The welcome's world carries them all.
    Notes(Vec<([i32; 3], Option<crate::holders::Note>)>),
    /// Chests whose lids went up or came down (true: up), after the blocks;
    /// the welcome lists the ones that are up.
    Lids(Vec<([i32; 3], bool)>),
    /// Every gate and title in the world, whole, when any changed
    /// (`holo`, PROTOCOL 78).
    Holos(crate::holo::Holos),
    /// Every block creations made in this world (`made`), by id: in the
    /// welcome, and again when it changes.
    Made(Vec<crate::made::Entry>),
    /// Every item creations made in this world (`made::items`), by id: in
    /// the welcome, and again when it changes.
    MadeItems(Vec<crate::made::items::Entry>),
    /// The recipe book (`recipes`): in the welcome, and again when it changes.
    Recipes(Vec<crate::recipes::Entry>),
    /// The book of goals (`goals`): in the welcome, and again when it changes.
    GoalBook(Vec<crate::goals::Entry>),
    /// The goals you've done (`world.achieve`), by their keys.
    Done(Vec<String>),
    Blocks(Vec<(i32, i32, i32, crate::blocks::BlockId)>),
    /// Where a player is, and how many swings they've made (`Me::swings`).
    Me {
        pos: [f32; 3],
        yaw: f32,
        #[serde(default)]
        swings: u8,
        /// Crouching (PROTOCOL 83).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sneak: bool,
        /// Moved at once since the last (a trip), not walked.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        jumped: bool,
    },
    /// Players near you that moved (or changed what they hold or wear),
    /// those gone from view, and what you wear yourself when that changes.
    People {
        list: Vec<PlayerSnap>,
        gone: Vec<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wear: Option<[Thing; 5]>,
    },
    /// Creatures near you that changed, and those gone from view.
    Bodies { list: Vec<BodySnap>, gone: Vec<u64> },
    /// Everyone in the world, by name, now and then.
    Roster(Vec<String>),
    /// Back where the host last let you be: a move it didn't take (faster
    /// than you can go, or a jump it didn't allow).
    Back([f32; 3]),
    /// The host's count of your health ran out: you went down.
    Down,
    /// Off to another server, with what the creation said about it.
    Go {
        address: String,
        note: String,
        /// Through a portal (PROTOCOL 77): the world there, and a ticket
        /// that says who they are. An address starting with `:` is a port
        /// on the same host.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        world: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ticket: Option<String>,
    },
    /// The worlds this world's portals go to, as this player sees them, and
    /// whether this is the Lobby and has a way back to it (PROTOCOL 77), and
    /// whether it has a map (PROTOCOL 79).
    Portals { list: Vec<crate::portals::View>, lobby: bool, back: bool, map: bool },
    Looks(Vec<Look>),
    Act(Action),
    Thrown([f32; 3]),
    Toast(String),
    /// Everyone slept: it's morning, at this time of day.
    Morning(f32),
    /// An op set the time of day.
    Time(f32),
    Tweak { id: String, knobs: BTreeMap<String, serde_json::Value> },
    /// What someone has, or is offered, in a game (`shop`, PROTOCOL 89).
    Shop(crate::shop::Tell),
    /// The creation that has your controls now (`input.focus`), or none.
    Focus(Option<String>),
    /// A line a creation shows on your screen (`ui.show`), or hides with None.
    Piece { creation: String, id: String, piece: Option<crate::script::Piece> },
    /// The question a creation asks you now (`ui.ask`), or none.
    Panel(Option<crate::script::Panel>),
    /// A sound a creation played near you, or for you (`sound.play`).
    Sound(crate::sound::Play),
    /// A message from a creation to its client half on your game (`net.send`).
    Net(crate::script::Note),
    /// Blocks creations gave you or took (`world.give`, `world.take`): the
    /// host's count of these so far, and (block, more or fewer).
    Pockets { seq: u32, changes: Vec<(crate::items::Thing, i32)> },
    /// A creation hurt (less than 0) or healed (more) you.
    Health(f32),
    /// Where the next blow came from, so you're pushed away from it.
    HurtFrom([f32; 3]),
    /// How fast you heal by yourself now (1 as usual, 0 not at all).
    Healing(f32),
    /// Absorption a creation gave you (`world.absorb`): at least this many
    /// points, for this many seconds; 0 takes it away.
    Absorb(f32, f32),
    /// Your XP here now (`world.reward`).
    Xp(u32),
    /// How much faster than usual you dig now (`world.haste`).
    Haste(f32),
    /// What games change besides the screen (`stage`).
    Stage(Box<crate::stage::Stage>),
    /// A push: added to how fast this player's going.
    Push([f32; 3]),
    /// What perks you have now (`world.perk`), in `script::PERKS` order.
    Perks(Vec<f32>),
    /// A creation hurt you, but only down to some health: (how much, the
    /// least it leaves).
    HurtTo(f32, f32),
    /// What each thing held does to blocks now (`world.digging`): how much
    /// faster it digs each kind and its level, all of it.
    Digging(Vec<(crate::items::Thing, crate::items::Digging)>),
    /// What creations have players carry (`world.carry`), all of it, by
    /// player (PROTOCOL 87).
    Carried(Vec<(u32, Vec<crate::held::CarryBox>)>),
    /// What breaking each block gives now (`world.drops`), all of it.
    Drops(Vec<(crate::blocks::BlockId, crate::items::Drop)>),
    /// The weather and the season now (`@potluck/sky`).
    Sky(crate::sky::Sky),
    /// Lightning struck there (`sky.strike`).
    Strike([f32; 3]),
    /// A shot set off (`world.shoot`): its id, look, where it is, how fast
    /// and how strongly it falls. Every game flies its own copy.
    Shot { id: u32, look: u8, at: [f32; 3], vel: [f32; 3], drop: f32 },
    /// A shot came down.
    ShotGone(u32),
    /// Something lies on the ground (`loot`, PROTOCOL 66): its id, what it
    /// is, how many, where and how fast it's moving. Every game lets it
    /// fall the same way.
    Loose {
        id: u32,
        thing: crate::items::Thing,
        count: u32,
        at: [f32; 3],
        vel: [f32; 3],
    },
    /// How many are left in a lot on the ground.
    LooseCount(u32, u32),
    /// A lot on the ground was picked up or went.
    LooseGone(u32),
    /// A tree began to fall (`trunk`): its id, where it turns, the way it
    /// falls and its logs, each by where it stood from the pivot and what it is.
    Trunk { id: u32, pivot: [f32; 3], dir: [f32; 3], cells: Vec<([i32; 3], u16)> },
    /// A tree came to rest: its logs are blocks now.
    TrunkDown(u32),
    /// What a player asks to say in chat (to the host).
    Say(crate::chat::Say),
    /// Lines of chat, as the host keeps them (from the host).
    Chat(Vec<crate::chat::Line>),
    /// The market's word that this player is a Potluck developer, before
    /// their `/staff on` and now and then after (to the host, PROTOCOL 95).
    Vouch { pass: String },
    /// Who this player takes private messages from (to the host, PROTOCOL
    /// 102): said when it isn't anyone, and when it changes.
    Inbox(crate::settings::Inbox),
    /// Who's here with a market account, for the game of someone who takes
    /// private messages only from some to know those by: their id, and a print only a friend's handle gives
    /// with `salt`, which is this connection's own (`pals::print`; from the
    /// host, PROTOCOL 98).
    Near { salt: String, here: Vec<(u32, String)> },
    /// Which of them this player takes private messages from (to the host).
    Friends(Vec<u32>),
    /// A command a player typed, slash and all, and how far up they were
    /// looking (to the host, PROTOCOL 91; the look since 96).
    Command(String, f32),
    /// What a command the host heard does on your own game (from the host).
    Do(crate::commands::Do),
    /// Where the player or place you asked for is (`/tp`), to go there; or
    /// where an op sends you (`by`, `/tp NAME OTHER`), to go at once.
    /// `exact`: right there, not on the ground at that spot.
    Found {
        name: String,
        at: [f32; 3],
        exact: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// A creation sends you there (`world.send`, PROTOCOL 43): go at once,
    /// through the dark, and say you're at the place it names.
    Sent {
        at: [f32; 3],
        name: String,
        /// Where to look on arriving (world 0.53, PROTOCOL 88).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        facing: Option<[f32; 3]>,
    },
    /// What you may do here: whether you're an op, and the mode the world
    /// keeps you in (Some(true) survival), if it does. Sent when either
    /// changes, and after the welcome if you're an op or kept.
    Powers { op: bool, kept: Option<bool> },
    /// A mini game makes you a spectator (`arena.mode`, PROTOCOL 81): you
    /// float and watch, and others don't see you, until it says otherwise.
    Watch { on: bool },
    /// Whether an op lets you fly (`/fly NAME on|off`, PROTOCOL 55): None
    /// when it's left to the mode (creative players fly, survival ones don't).
    Fly { allowed: Option<bool> },
    /// What you carry here, as the host keeps it for you: sent when you
    /// come into survival in someone else's world (you bring nothing from
    /// elsewhere), with the count of the host's changes so far.
    Carry { seq: u32, slots: Vec<(u8, Thing, u32)> },
}

pub enum Event {
    Msg(u32, Msg),
    World(u32, Vec<u8>),
    Joined(u32, Sender<Vec<u8>>),
    Gone(u32),
    Link(u32, Link),
}

pub fn decode(w: Wire) -> Option<Event> {
    match w {
        Wire::Joined(id, s) => Some(Event::Joined(id, s)),
        Wire::Gone(id) => Some(Event::Gone(id)),
        Wire::Link(id, l) => Some(Event::Link(id, l)),
        Wire::Data(id, b) => match b.first() {
            Some(1) => Some(Event::World(id, b[1..].to_vec())),
            Some(0) => serde_json::from_slice(&b[1..]).ok().map(|m| Event::Msg(id, m)),
            _ => None,
        },
    }
}

/// How many servers in a row may send a player on before one lets them in: a
/// Lobby, another node's front and a copy of a game are three.
pub const SENT_ON_MOST: u8 = 5;

/// Whether a world is the one asked for when joining (`Net::went`), or a copy
/// of it (`bedwars-2` of `bedwars`).
pub(crate) fn bound_for(went: &str, world: &str) -> bool {
    !went.is_empty() && (went == world || world.strip_prefix(went).and_then(|n| n.strip_prefix('-')).is_some_and(|n| n.parse::<u32>().is_ok()))
}

pub fn frame_msg(m: &Msg) -> Vec<u8> {
    let mut out = vec![0u8];
    out.extend_from_slice(&serde_json::to_vec(m).unwrap_or_default());
    out
}

fn frame_world(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    out.push(1);
    out.extend_from_slice(bytes);
    out
}

/// How long a Potluck developer's powers last, and how long the market's
/// word that they are one holds: their game asks again well before.
const STAFF_FOR: Duration = Duration::from_secs(30 * 60);
const VOUCHED_FOR: Duration = Duration::from_secs(20 * 60);

/// How to open a world to others.
pub struct HostOptions {
    pub name: String,
    pub port: u16,
    /// A certificate, its key and the port to serve TLS (wss and https) on.
    pub tls: Option<(PathBuf, PathBuf, u16)>,
    /// Announce it on the local network.
    pub beacon: bool,
    pub rules: crate::hosting::Rules,
}

pub struct Remote {
    pub id: u32,
    pub name: String,
    /// The market handle, when the player came with a pass.
    pub handle: Option<String>,
    pub pos: Vec3,
    pub yaw: f32,
    /// What they hold and wear, for drawing them (`held::Holds`,
    /// `worn::Wears`).
    pub held: Thing,
    pub worn: [Thing; 5],
    /// Their skin, as they said (none: the game picks one by their number).
    pub skin: Option<SkinId>,
    /// The pieces they wear over it (ids; the files are kept apart).
    pub pieces: Vec<String>,
    /// The tag on their back, as the host allowed it (`tagpass::resolve`).
    pub tag: String,
    /// Their own tag as the host allowed it, whatever they wear (what the Tag item puts on walls).
    pub own_tag: String,
    /// On the host: the piece files this player has been given, and how
    /// many they've given the host.
    pub given: HashSet<String>,
    /// The party they came with, and while they're being sent on to a
    /// world for it, that (`seats.rs`).
    pub party: Option<crate::seats::Party>,
    pub trip: bool,
    pub gave: u8,
    /// Their swings so far, counting round (`Me::swings`).
    pub swings: u8,
    /// The color of their team (`PlayerSnap::team`).
    pub team: u8,
    /// Whether they're crouching.
    pub sneak: bool,
    /// Under 13, as the player said when they joined.
    pub young: bool,
    /// Asked to show on the public map; kept only for adults (`Msg::OnMap`).
    pub on_map: bool,
    /// Private messages and teleports to them are off (`Rules::quiet`).
    pub quiet: bool,
    /// Which players here are friends of theirs, as a younger player's own
    /// game says, who it was last asked about, and what salts their prints
    /// (`pals`).
    pub friends: HashSet<u32>,
    /// Who they take private messages from; friends only when younger,
    /// whatever this says.
    pub inbox: crate::settings::Inbox,
    pub asked_of: Vec<(u32, String)>,
    pub salt: String,
    /// Came peer to peer: their key, and whether through the relay now.
    pub link: Option<Link>,
    /// An op here (the host's): on the server's list, or made one by an op.
    pub op: bool,
    /// When the market last said they're a Potluck developer, and until
    /// when their powers are on here.
    pub vouched: Option<Instant>,
    pub staff: Option<Instant>,
    /// The market codes of creations here that they made, as the market
    /// said when they joined, and which of them their game was told of.
    pub makes: Vec<String>,
    told_makes: Vec<String>,
    /// Whoever runs the world has been told of it this visit.
    makes_known: bool,
    /// The mode the world keeps them in (Some(true) survival), if it does.
    pub kept: Option<bool>,
    /// A mini game has them watching (`arena.mode`): they change nothing,
    /// and nobody else hears of them.
    /// A mini game keeps them inside this box (`arena.confine`).
    pub confine: Option<(Vec3, Vec3)>,
    pub watch: bool,
    /// Whether an op lets them fly: None leaves it to their mode.
    pub fly: Option<bool>,
    /// When they came, in nanoseconds: tells this visit from others by the
    /// same name, since what an op says of someone goes as they leave.
    pub visit: u64,
    /// What the host lets them dig: seconds of digging in hand, and when
    /// that was counted; and blocks they may still change at once.
    pub dig: (f32, f64),
    pub changes_left: (f32, f64),
    /// Sent what the host keeps for them since they were last kept in survival.
    pub carrying: bool,
    /// How far they may still go at once, across and up (the host's word on
    /// moving), when that was counted, and until when any move is taken (a
    /// move the host made: arriving, a /tp, being thrown, falling).
    pub stride: (f32, f32, f64),
    pub free_until: f64,
    /// How the game being played has them move, and what it has them wear
    /// (`stage`).
    pub moves: crate::stage::Moves,
    pub dress: Option<crate::stage::Dress>,
    /// When the host last let them jump somewhere (a trip) by themselves.
    pub jumped_at: f64,
    /// Their health as the host counts it in survival: what creations did to
    /// it and what they've healed since, so their game can't refuse to fall.
    pub health: f32,
    /// How fast they heal by themselves, as creations last said.
    pub healing: f32,
    /// Their absorption, as creations last gave it, and when it runs out.
    pub absorb: f32,
    pub absorb_until: f64,
    /// When the host last let them heal, and when it last put them down.
    pub healed_at: f64,
    pub downed_at: f64,
    /// Columns whose ores the host has told this player of, where it keeps
    /// them to itself.
    pub ores_told: HashSet<IVec2>,
    /// An AI player (proved the server's key), who it is, and the hello it
    /// waits to have let through while its proof is out.
    pub ai: bool,
    ai_wait: Option<(String, f64, Msg)>,
    ai_ok: bool,
    /// What an AI player last said it's doing (`ai::tidy_goal`).
    pub ai_goal: String,
    out: Option<Sender<Vec<u8>>>,
    pub welcomed: bool,
    /// What this player has been told, so only changes go out.
    seen: Seen,
}

impl Remote {
    /// Whether they take private messages only from some, so the host asks
    /// their game who here that is.
    pub fn picks(&self) -> bool {
        self.young || self.inbox != crate::settings::Inbox::Anyone
    }

    /// An op here, or a Potluck developer whose powers are on.
    pub fn powers(&self) -> bool {
        self.op || self.staff.is_some()
    }

    /// The look others see: a game's uniform over their own.
    pub fn wearing(&self) -> Option<crate::skins::SkinId> {
        match (&self.dress, &self.skin) {
            (Some(d), Some(own)) => Some(d.over(own)),
            (Some(d), None) => Some(d.over(&crate::skins::SkinId::builtin(""))),
            _ => self.skin.clone(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Seen {
    bodies: HashMap<u64, BodySnap>,
    revs: HashMap<u64, u32>,
    players: HashMap<u32, PlayerSnap>,
    /// What they were last told they wear themselves.
    wear: [Thing; 5],
    /// sends so far, for sending far things less often
    tick: u32,
}

/// Centimetres are plenty, and shorter to send.
fn r2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn r2v(v: Vec3) -> [f32; 3] {
    [r2(v.x), r2(v.y), r2(v.z)]
}

impl Remote {
    /// They asked to show (or not) on the public map: kept only for adults
    /// signed in with a handle.
    pub fn ask_map(&mut self, on: bool) {
        self.on_map = on && !self.young && self.handle.is_some();
    }

    /// Who the public map shows, and where. Everyone is a dot; an adult who
    /// asked shows by handle, and every other dot has no name and nothing
    /// that says why (its key starts with `~` and stays on the node).
    pub fn map_dot(&self) -> Option<(String, f32, f32)> {
        if self.ai {
            return None;
        }
        let key = match &self.handle {
            Some(h) if self.on_map && !self.young => h.clone(),
            _ => format!("~{}", self.id),
        };
        Some((key, self.pos.x, self.pos.z))
    }
}

fn remote(id: u32, name: String, out: Option<Sender<Vec<u8>>>) -> Remote {
    let visit = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_nanos() as u64);
    Remote { id, name, handle: None, party: None, trip: false, pos: Vec3::ZERO, yaw: 0.0, held: 0, worn: [0; 5], skin: None, pieces: vec![], tag: String::new(), own_tag: String::new(), given: HashSet::new(), gave: 0, swings: 0, team: 0, sneak: false, young: false, on_map: false, quiet: false, friends: HashSet::new(), inbox: Default::default(), asked_of: vec![], salt: String::new(), link: None, op: false, vouched: None, staff: None, makes: vec![], told_makes: vec![], makes_known: false, kept: None, watch: false, confine: None, fly: None, visit, dig: (DIG_AHEAD, 0.0), changes_left: (CHANGES_AT_ONCE, 0.0), carrying: false, stride: (STRIDE_AHEAD, UP_AHEAD, 0.0), free_until: f64::INFINITY, moves: Default::default(), dress: None, jumped_at: f64::NEG_INFINITY, health: crate::player::MAX_HEALTH, healing: 1.0, absorb: 0.0, absorb_until: 0.0, healed_at: 0.0, downed_at: f64::NEG_INFINITY, ores_told: HashSet::new(), ai: false, ai_wait: None, ai_ok: false, ai_goal: String::new(), out, welcomed: false, seen: Seen::default() }
}

pub struct HostNet {
    /// The host's clock, as of this frame (for the checks on guests).
    now: f64,
    events: Mutex<Receiver<Wire>>,
    status: Arc<Mutex<String>>,
    name: String,
    since_status: f32,
    players: BTreeMap<u32, Remote>,
    stop_beacon: Arc<Mutex<bool>>,
    pub rules: crate::hosting::Rules,
    since_roster: f32,
    /// When bad AI proofs came, and until when the host isn't listening.
    ai_fails: Vec<f64>,
    ai_paused_until: f64,
    /// An op paused the AI players: they stay, but change no blocks and say nothing.
    ai_held: bool,
    /// Blocks people (not AI players) put down, which AI players leave alone,
    /// and blocks AI players put down, which they may take back.
    human_built: HashSet<IVec3>,
    ai_built: HashSet<IVec3>,
    /// Bytes sent this second, and the last whole second's.
    sent: (usize, usize, f32),
    /// What players asked to say, for chat.
    says: Vec<(u32, crate::chat::Say)>,
    /// Commands players typed, for `chat::run`.
    commands: Vec<(u32, String, f32)>,
    /// Players sent off (`Net::send_off`), let go of on the next frame.
    sent_off: Vec<u32>,
    /// The market being asked which creations here a player made, by who
    /// and which visit.
    asking: Vec<(u32, u64, Mutex<Receiver<Vec<String>>>)>,
    /// Players welcomed since chat last looked, for its history.
    welcomed: Vec<u32>,
    /// Where connections tell the world about themselves, and the next
    /// player's number: kept for sharing from home later.
    tx: Sender<Wire>,
    next: Arc<Mutex<u32>>,
    /// Open on the local network (a port and maybe a beacon), not only shared.
    lan: bool,
    /// Shared from home, peer to peer.
    p2p: Option<P2pHost>,
}

/// A world shared from home: the endpoint friends dial, and who it lets in.
struct P2pHost {
    sharing: crate::p2p::Sharing,
    rules: crate::hosting::Rules,
    /// The code friends type, to show.
    code: String,
}

fn yes() -> bool {
    true
}

pub struct ClientNet {
    events: Mutex<Receiver<Wire>>,
    out: Sender<Vec<u8>>,
    pub host_name: String,
    players: BTreeMap<u32, Remote>,
    pub welcomed: bool,
    /// When this world let us in, for how long its name stays on screen.
    welcomed_at: Option<crate::time::Instant>,
    pub addr: String,
    /// The same as passes name it (`p2p:<the host's key>` for one shared
    /// from home).
    pass_for: String,
    /// Everyone in the world, as the host last said.
    pub roster: Vec<String>,
    /// What the world lets players do, from its welcome.
    teleport: bool,
    chat: bool,
    screens: bool,
    /// Lines of chat from the host, for chat to take.
    lines: Vec<crate::chat::Line>,
    /// Where the host says `/tp` goes, and where ops sent this
    /// player, for chat to take.
    found: Vec<crate::commands::Going>,
    /// What the host says this player's commands do here.
    doing: Vec<crate::commands::Do>,
    /// What the host said this player may do (`Msg::Powers`).
    op: bool,
    kept: Option<bool>,
    /// Whether a mini game has this player watching (`Msg::Watch`).
    watch: bool,
    /// Whether an op lets this player fly (`Msg::Fly`).
    fly: Option<bool>,
    /// On a server of many worlds: the portals as the host last said, and
    /// whether this is the Lobby and has a way back to it.
    portals: Option<(Vec<crate::portals::View>, bool, bool)>,
    /// The host said this world has no map (a Lobby's).
    no_map: bool,
    /// What to call the world in messages: its address, or its name when it
    /// was shared from home.
    shown: String,
    /// Peer to peer: which way the connection goes now, once it's up.
    link: Option<Link>,
    p2p: bool,
    /// The skin the host was last told this player wears.
    told: Option<SkinId>,
    /// The name the host was last told.
    told_name: String,
    /// The pieces the host was last told this player wears.
    told_pieces: Vec<String>,
    told_map: bool,
    /// The pass and choice the host was last told.
    told_tag: (String, String),
}

pub enum Role {
    Solo,
    Host(HostNet),
    Client(ClientNet),
}

#[derive(Resource)]
pub struct Net {
    pub role: Role,
    pub my_id: u32,
    lan: Option<Mutex<Receiver<(String, String)>>>,
    since_send: f32,
    /// Messages to send at the next chance (host: to everyone).
    pending: Vec<Msg>,
    /// What creations have players carry (`world.carry`), by player.
    pub carried: std::collections::BTreeMap<u32, Vec<crate::held::CarryBox>>,
    /// What this player wears (`world.wear`), for drawing them from behind.
    pub worn: [Thing; 5],
    /// This player's skin, as settings say (`skins::keep`): sent with the
    /// hello, and to the host whenever it changes.
    pub skin: Option<SkinId>,
    /// The pieces this player wears over it (`skins::keep`), told the same way.
    pub pieces: Vec<String>,
    /// Whether they asked to show on the public map (`Settings::on_map`).
    pub on_map: bool,
    /// The tag pass and choice this player wears a tag by (`skins::keep`):
    /// told to the host the same way.
    pub tag_pass: String,
    pub tag_choice: String,
    /// This player's name now (`Settings::name`), told to a host that changed it.
    pub name: String,
    /// The mode the kept world being played keeps everyone in (true for
    /// survival), when it says: a game shared on the market, say. Guests
    /// follow the host's own mode, so it holds for them too.
    pub world_mode: Option<bool>,
    /// What a mini game keeps this game's own player to when it hosts or
    /// plays alone (`arena.mode`): the mode, and whether they only watch.
    pub own_arena: (Option<bool>, bool),
    /// The box a mini game keeps this game's own player in.
    pub own_confine: Option<(Vec3, Vec3)>,
    /// Whether this world has cheats: ops (the host's own player among them)
    /// have their commands. Off in a world that says so (`cheats = false`
    /// in a world's world.toml or a server's server.toml).
    pub cheats: bool,
    /// Whether the makers of creations that run here have commands for them
    /// (`creation_developers`). Needs `cheats` too.
    pub makers: bool,
    /// This player leads a party, so a portal takes all of them; and where
    /// one just sent this player.
    pub leads: bool,
    pub led: Option<(String, String, Option<String>)>,
    /// Where a server is showing a party's leader the way to: that join is
    /// theirs alone, since everyone else is shown the way too (`party::acts`).
    pub shown: Option<String>,
    /// The world and ticket the next join asks for (a portal's `Msg::Go`).
    pub going: Option<(String, Option<String>)>,
    /// How many times this player was sent on since a world last let them
    /// in: servers that send each other's players round and round are given up on.
    pub sent_on: u8,
    /// The world of the server they asked for as they joined it, which its
    /// portals may not list (a copy of a player's game).
    pub went: String,
    /// Players asking to go through a portal, by its id or name (the
    /// pause menu, `/world`, creations' `portals.send`), for `travel`.
    pub portal_asks: Vec<(u32, String)>,
    /// Who the world's ops keep out and let in (`/ban`, `/allow`).
    pub door: crate::door::Door,
    /// Which players here this game's player takes private messages from.
    pub pals: crate::pals::Pals,
}

impl Default for Net {
    fn default() -> Self {
        Self { role: Role::Solo, my_id: 1, lan: None, since_send: 0.0, pending: vec![], carried: Default::default(), worn: [0; 5], skin: None, name: String::new(), pieces: vec![], on_map: false, tag_pass: String::new(), tag_choice: String::new(), world_mode: None, own_arena: (None, false), own_confine: None, cheats: true, makers: true, going: None, sent_on: 0, went: String::new(), leads: false, led: None, shown: None, portal_asks: vec![], door: Default::default(), pals: Default::default() }
    }
}

/// Those of these market codes that run here, as the ids they run by.
fn made_here(codes: &[String], lib: &Library) -> Vec<String> {
    if codes.is_empty() {
        return vec![];
    }
    lib.running.iter().filter(|id| lib.list.get(*id).and_then(|c| c.code.as_deref()).is_some_and(|c| codes.contains(&crate::share::clean_code(c)))).cloned().collect()
}

impl HostNet {
    #[allow(clippy::too_many_arguments)]
    fn new(name: String, rules: crate::hosting::Rules, tx: Sender<Wire>, rx: Receiver<Wire>, status: Arc<Mutex<String>>, next: Arc<Mutex<u32>>, stop_beacon: Arc<Mutex<bool>>, lan: bool) -> HostNet {
        HostNet {
            now: 0.0,
            events: Mutex::new(rx),
            status,
            name,
            since_status: 9.0,
            players: BTreeMap::new(),
            stop_beacon,
            rules,
            since_roster: 9.0,
            ai_fails: vec![],
            ai_paused_until: 0.0,
            ai_held: false,
            human_built: HashSet::new(),
            ai_built: HashSet::new(),
            sent: (0, 0, 0.0),
            says: vec![],
            commands: vec![],
            sent_off: vec![],
            asking: vec![],
            welcomed: vec![],
            tx,
            next,
            lan,
            p2p: None,
        }
    }
}

impl ClientNet {
    fn new(rx: Receiver<Wire>, out: Sender<Vec<u8>>, addr: &str, shown: &str) -> ClientNet {
        ClientNet {
            events: Mutex::new(rx),
            out,
            host_name: String::new(),
            players: BTreeMap::new(),
            welcomed: false,
            welcomed_at: None,
            addr: addr.to_string(),
            pass_for: addr.to_string(),
            roster: vec![],
            teleport: true,
            chat: true,
            screens: true,
            lines: vec![],
            found: vec![],
            doing: vec![],
            op: false,
            kept: None,
            watch: false,
            fly: None,
            portals: None,
            no_map: false,
            shown: shown.to_string(),
            link: None,
            p2p: false,
            told: None,
            told_name: String::new(),
            told_pieces: vec![],
            told_map: false,
            told_tag: Default::default(),
        }
    }
}

/// This machine's address on the local network, for telling friends.
pub fn local_ip() -> String {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("10.255.255.255:1")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

impl Net {
    /// The party a player is being sent on with, until they are.
    pub fn trip_of(&self, pid: u32) -> Option<crate::seats::Party> {
        let Role::Host(h) = &self.role else { return None };
        h.players.get(&pid).filter(|p| p.trip).and_then(|p| p.party.clone())
    }

    pub fn trip_done(&mut self, pid: u32) {
        if let Role::Host(h) = &mut self.role {
            if let Some(p) = h.players.get_mut(&pid) {
                p.trip = false;
            }
        }
    }

    /// Who here came with a party, and which.
    pub fn parties(&self) -> Vec<(u32, &str)> {
        self.remote_players().iter().filter_map(|p| Some((p.id, p.party.as_ref()?.id.as_str()))).collect()
    }

    pub fn remote_players(&self) -> Vec<&Remote> {
        match &self.role {
            Role::Solo => vec![],
            Role::Host(h) => h.players.values().filter(|p| p.welcomed).collect(),
            Role::Client(c) => c.players.values().collect(),
        }
    }

    pub fn host(&mut self, name: &str) -> Result<String, String> {
        if let Role::Host(_) = self.role {
            return Ok(format!("{}:{PORT}", local_ip()));
        }
        self.host_with(HostOptions { name: format!("{name}'s world"), port: PORT, tls: None, beacon: true, rules: Default::default() })
    }

    pub fn host_with(&mut self, o: HostOptions) -> Result<String, String> {
        self.leave();
        let (tx, rx) = channel();
        let status = Arc::new(Mutex::new("{}".to_string()));
        let next = Arc::new(Mutex::new(1u32));
        if let Some((cert, key, tls_port)) = &o.tls {
            let cfg = transport::tls_config(&TlsFiles { cert, key })?;
            transport::listen(*tls_port, Some(cfg), tx.clone(), status.clone(), next.clone())?;
        }
        transport::listen(o.port, None, tx.clone(), status.clone(), next.clone())?;
        let stop = Arc::new(Mutex::new(false));
        if o.beacon {
            // tell the local network every second
            let stop2 = stop.clone();
            let label = format!("POTLUCK{PROTOCOL}|{}|{}", o.name, o.port);
            std::thread::spawn(move || {
                let Ok(s) = UdpSocket::bind("0.0.0.0:0") else { return };
                let _ = s.set_broadcast(true);
                while !*stop2.lock().unwrap() {
                    let _ = s.send_to(label.as_bytes(), ("255.255.255.255", BEACON));
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
        }
        self.role = Role::Host(HostNet::new(o.name, o.rules, tx, rx, status, next, stop, true));
        self.my_id = 1;
        Ok(format!("{}:{}", local_ip(), o.port))
    }

    /// Shares this world from home: friends with the market's pass for
    /// `secret`'s key dial it peer to peer. A world that isn't open to the
    /// local network already opens to nobody else. `rules` say who comes in
    /// (passes for `p2p:<key>`, from the market).
    pub fn share_from_home(&mut self, name: &str, code: &str, secret: crate::p2p::SecretKey, relay: Option<crate::p2p::Relay>, through_relay: bool, rules: crate::hosting::Rules) -> Result<(), String> {
        if let Role::Client(_) = self.role {
            return Err("only the world's host can share it".into());
        }
        if through_relay && relay.is_none() {
            return Err("Connect through LinuxGroove is on, and LinuxGroove's relay isn't running".into());
        }
        if let Role::Solo = self.role {
            let (tx, rx) = channel();
            let status = Arc::new(Mutex::new("{}".to_string()));
            self.role = Role::Host(HostNet::new(format!("{name}'s world"), Default::default(), tx, rx, status, Arc::new(Mutex::new(1)), Arc::new(Mutex::new(true)), false));
            self.my_id = 1;
        }
        let Role::Host(h) = &mut self.role else { unreachable!() };
        // a fresh key each time: the old endpoint goes first
        h.p2p = None;
        let sharing = crate::p2p::Sharing::start(secret, relay, through_relay, h.tx.clone(), h.next.clone())?;
        h.p2p = Some(P2pHost { sharing, rules, code: code.to_string() });
        Ok(())
    }

    /// Stops sharing from home: friends who came that way leave.
    pub fn stop_sharing(&mut self) {
        if let Role::Host(h) = &mut self.role {
            h.p2p = None;
        }
    }

    /// The code and key of the world shared from home, and the addresses
    /// it listens on, while it's shared.
    pub fn shared(&self) -> Option<(&str, &str, Vec<String>)> {
        match &self.role {
            Role::Host(HostNet { p2p: Some(p), .. }) => Some((&p.code, p.sharing.key(), p.sharing.addrs())),
            _ => None,
        }
    }

    /// Who may come into the world shared from home, while it's shared.
    pub fn shared_rules(&self) -> Option<&crate::hosting::Rules> {
        match &self.role {
            Role::Host(HostNet { p2p: Some(p), .. }) => Some(&p.rules),
            _ => None,
        }
    }

    /// Changes who may come into the world shared from home (Friends, or
    /// anyone with the code): the market decides, and this keeps the code.
    pub fn set_share_code(&mut self, code: &str) {
        if let Role::Host(HostNet { p2p: Some(p), .. }) = &mut self.role {
            p.code = code.to_string();
        }
    }

    /// Joins a world shared from home, by what the market said of it.
    #[allow(clippy::too_many_arguments)]
    pub fn join_p2p(&mut self, code: &str, shown: &str, host_key: &str, addrs: &[String], secret: crate::p2p::SecretKey, relay: Option<crate::p2p::Relay>, through_relay: bool, name: &str, pass: String, young: bool) -> Result<(), String> {
        let going: (String, Option<String>) = Default::default();
        self.leave();
        let (tx, rx) = channel();
        let out = crate::p2p::dial(secret, relay, through_relay, host_key, addrs, tx)?;
        let _ = out.send(frame_msg(&Msg::Hello { name: name.to_string(), protocol: PROTOCOL, pass: Some(pass), young, skin: self.skin.clone(), ai: None, world: going.0.clone(), ticket: going.1.clone(), base: crate::creations::base_print().into() }));
        let mut c = ClientNet::new(rx, out, &format!("p2p:{code}"), shown);
        c.told = self.skin.clone();
        c.told_name = name.to_string();
        c.p2p = true;
        c.pass_for = format!("p2p:{host_key}");
        self.role = Role::Client(c);
        Ok(())
    }

    /// Which way the connection to a world shared from home goes: Some(true)
    /// through LinuxGroove's relay, Some(false) direct.
    pub fn relayed(&self) -> Option<bool> {
        match &self.role {
            Role::Client(c) if c.p2p => c.link.as_ref().map(|l| l.relayed),
            _ => None,
        }
    }

    pub fn join(&mut self, addr: &str, name: &str, pass: Option<String>, young: bool) -> Result<(), String> {
        let going = self.going.take().unwrap_or_default();
        self.leave();
        self.went = going.0.clone();
        let (tx, rx) = channel();
        let out = transport::connect(addr, PORT, tx)?;
        let _ = out.send(frame_msg(&Msg::Hello { name: name.to_string(), protocol: PROTOCOL, pass, young, skin: self.skin.clone(), ai: None, world: going.0.clone(), ticket: going.1.clone(), base: crate::creations::base_print().into() }));
        let mut c = ClientNet::new(rx, out, addr, addr);
        c.told = self.skin.clone();
        c.told_name = name.to_string();
        self.role = Role::Client(c);
        Ok(())
    }

    /// Sends a player to another server.
    pub fn send_away(&self, pid: u32, address: &str, note: &str) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Go { address: address.to_string(), note: note.to_string(), world: String::new(), ticket: None }));
            }
        }
    }

    /// Tells a player why they can't stay, and lets go of their connection:
    /// a changed game that doesn't leave by itself is out all the same.
    pub fn send_off(&mut self, pid: u32, why: &str) {
        self.send_to(pid, Msg::Refused(why.to_string()));
        if let Role::Host(h) = &mut self.role {
            h.sent_off.push(pid);
        }
    }

    /// A remote player's market handle, if they came with a pass.
    pub fn handle_of(&self, pid: u32) -> Option<String> {
        match &self.role {
            Role::Host(h) => h.players.get(&pid).and_then(|p| p.handle.clone()),
            _ => None,
        }
    }

    pub fn rules(&self) -> Option<&crate::hosting::Rules> {
        match &self.role {
            Role::Host(h) => Some(&h.rules),
            _ => None,
        }
    }

    pub fn leave(&mut self) {
        self.carried.clear();
        if let Role::Host(h) = &self.role {
            *h.stop_beacon.lock().unwrap() = true;
        }
        self.role = Role::Solo;
        self.my_id = 1;
    }

    /// Starts listening for hosts' beacons on the local network.
    pub fn listen_lan(&mut self) {
        if self.lan.is_some() {
            return;
        }
        let (tx, rx) = channel();
        crate::time::spawn(move || {
            let Ok(s) = UdpSocket::bind(("0.0.0.0", BEACON)) else { return };
            let mut buf = [0u8; 256];
            while let Ok((n, from)) = s.recv_from(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]).to_string();
                let parts: Vec<&str> = text.split('|').collect();
                if parts.len() == 3 && parts[0] == format!("POTLUCK{PROTOCOL}") {
                    if tx.send((parts[1].to_string(), format!("{}:{}", from.ip(), parts[2]))).is_err() {
                        break;
                    }
                }
            }
        });
        self.lan = Some(Mutex::new(rx));
    }

    fn send_host(&self, m: &Msg) {
        if let Role::Client(c) = &self.role {
            let _ = c.out.send(frame_msg(m));
        }
    }

    fn broadcast(&mut self, m: &Msg) {
        if let Role::Host(h) = &mut self.role {
            let f = frame_msg(m);
            for p in h.players.values().filter(|p| p.welcomed) {
                if let Some(o) = &p.out {
                    h.sent.0 += f.len();
                    let _ = o.send(f.clone());
                }
            }
        }
    }

    pub fn broadcast_creation(&mut self, c: &Creation) {
        self.pending.push(Msg::Creation(c.payload()));
    }
    pub fn broadcast_stop(&mut self, id: &str) {
        self.pending.push(Msg::Stop(id.to_string()));
    }
    pub fn broadcast_toast(&mut self, t: &str) {
        self.pending.push(Msg::Toast(t.to_string()));
    }
    pub fn broadcast_time(&mut self, time: f32) {
        self.pending.push(Msg::Time(time));
    }
    pub fn broadcast_morning(&mut self, time: f32) {
        self.pending.push(Msg::Morning(time));
    }
    pub fn broadcast_digging(&mut self, digging: Vec<(crate::items::Thing, crate::items::Digging)>) {
        self.pending.push(Msg::Digging(digging));
    }
    pub fn broadcast_carried(&mut self, list: Vec<(u32, Vec<crate::held::CarryBox>)>) {
        self.carried = list.iter().cloned().collect();
        self.pending.push(Msg::Carried(list));
    }
    pub fn broadcast_drops(&mut self, drops: Vec<(crate::blocks::BlockId, crate::items::Drop)>) {
        self.pending.push(Msg::Drops(drops));
    }
    pub fn broadcast_sky(&mut self, sky: crate::sky::Sky) {
        self.pending.push(Msg::Sky(sky));
    }
    pub fn broadcast_strike(&mut self, at: Vec3) {
        self.pending.push(Msg::Strike(at.to_array()));
    }
    /// A shot set off or came down, for every game.
    pub fn broadcast_shot(&mut self, news: &crate::script::ShotNews) {
        self.pending.push(match news {
            crate::script::ShotNews::Flew(f) => Msg::Shot { id: f.id, look: f.look, at: f.pos.to_array(), vel: f.vel.to_array(), drop: f.drop },
            crate::script::ShotNews::Gone(id) => Msg::ShotGone(*id),
        });
    }
    /// What happened on the ground, for every game.
    pub fn broadcast_loot(&mut self, news: Vec<crate::loot::News>) {
        for n in news {
            self.pending.push(loot_msg(n));
        }
    }
    /// Everything on the ground, for a game that has just come.
    pub fn send_loot_to(&mut self, pid: u32, list: &[crate::loot::Loose]) {
        for l in list {
            self.send_to(pid, loot_msg(crate::loot::News::Added(l.clone())));
        }
    }
    /// Trees that began to fall or came down, for every game.
    pub fn broadcast_trunks(&mut self, news: Vec<crate::trunk::News>) {
        for n in news {
            self.pending.push(match n {
                crate::trunk::News::Fell(t) => Msg::Trunk { id: t.id, pivot: t.pivot.to_array(), dir: t.dir.to_array(), cells: t.cells.iter().map(|(c, b)| (c.to_array(), *b)).collect() },
                crate::trunk::News::Down(id) => Msg::TrunkDown(id),
            });
        }
    }
    pub fn send_creation(&self, c: &Creation) {
        self.send_host(&Msg::Creation(c.payload()));
    }
    pub fn send_tweak(&self, id: &str, knobs: &BTreeMap<String, crate::script::KnobValue>) {
        let knobs = knobs.iter().map(|(k, v)| (k.clone(), crate::creations::knob_to_json(v))).collect();
        self.send_host(&Msg::Tweak { id: id.to_string(), knobs });
    }
    pub fn throw(&mut self, pid: u32, v: Vec3) {
        self.free_move(pid, FREE_FOR);
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Thrown(v.to_array())));
            }
        }
    }
}

/// How fast the host lets a guest go, in blocks a second across and up,
/// a good deal over what their game moves them (running with every perk,
/// jumping, swimming up; flying in creative), with a few blocks to spare
/// for the network's jitter. Falling isn't limited.
const SURVIVAL_STRIDE: f32 = 18.0;
const SURVIVAL_UP: f32 = 14.0;
const CREATIVE_STRIDE: f32 = 36.0;
const STRIDE_AHEAD: f32 = 8.0;
const UP_AHEAD: f32 = 6.0;
/// A trip in survival waits a minute after the last, on the player's game;
/// the host takes one at most this often.
const SURVIVAL_JUMPS: f64 = 50.0;
/// How long a move the host made (or a fall) is taken however far it goes.
pub const FREE_FOR: f64 = 3.0;
/// How many columns round a guest the host tells of the ores they can see,
/// where the world keeps the rest to itself.
const ORES_ROUND: i32 = 4;

/// How far from a guest's eye a block they change can be: a little more
/// than their reach, for where the host last heard they were.
const BUILD_REACH: f32 = 10.0;
/// Blocks a guest changes at most: so many a second, with more at once (a
/// door or a bed is two).
const CHANGES_A_SECOND: f32 = 30.0;
const CHANGES_AT_ONCE: f32 = 60.0;
/// Digging in survival: a guest's breaks may run this much faster than
/// their hands (for perks and the network's jitter), with this many seconds
/// of digging banked at most.
const DIG_SLACK: f32 = 1.6;
const DIG_AHEAD: f32 = 2.0;

fn snap_bodies(herd: &Herd) -> Vec<BodySnap> {
    herd.bodies
        .values()
        .map(|b| BodySnap {
            id: b.id,
            creation: b.creation.clone(),
            kind: b.kind.clone(),
            pos: r2v(b.pos),
            yaw: r2(b.yaw),
            phase: r2(b.phase),
            rider: b.rider,
            says: b.says.as_ref().map(|s| s.0.clone()),
            act: b.act.as_ref().map(|a| (a.name.clone(), a.n, a.secs, a.at.map(r2v))),
            hitch: b.hitch.map(|h| (h.to, r2(h.slack), h.rigid)),
            rev: b.rev,
        })
        .collect()
}

fn look_of(b: &Body) -> Look {
    Look { id: b.id, rev: b.rev, parts: b.parts.clone(), half: b.half.to_array(), seat: b.seat, rideable: b.rideable, speed: b.speed, flies: b.flies, clip: b.clip.clone(), hitch: (b.hitch_front, b.hitch_back) }
}

/// Worlds found on the local network show in the Join screen.
pub fn lan_list(net: Res<Net>, mut focus: ResMut<Focus>) {
    if let Some(rx) = &net.lan {
        for (name, addr) in rx.lock().unwrap().try_iter() {
            if !focus.lan.iter().any(|(_, a)| *a == addr) {
                focus.lan.push((name, addr));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn host_net(
    time: Res<Time>,
    mut net: ResMut<Net>,
    mut voxels: ResMut<Voxels>,
    mut herd: ResMut<Herd>,
    mut lib: ResMut<Library>,
    mut scripts: ResMut<Scripts>,
    mut actions: ResMut<Actions>,
    mut toasts: ResMut<Toasts>,
    me: Option<Res<Me>>,
    clock: Res<Clock>,
    settings: Res<Settings>,
    mut info: ResMut<WorldInfo>,
    ticks: Res<crate::hosting::TickTimes>,
    mut heard: ResMut<crate::sound::Heard>,
    mut made_sent: Local<(u64, u64, u64, u64)>,
) {
    let pending = std::mem::take(&mut net.pending);
    info.joined = matches!(net.role, Role::Client(_));
    if !info.joined {
        info.quiet = false;
    }
    info.portals = net.portals().cloned();
    info.ops = matches!(&net.role, Role::Client(c) if c.op) || !matches!(&net.role, Role::Client(_));
    info.no_map = matches!(&net.role, Role::Client(c) if c.no_map) || me.as_ref().is_some_and(|m| m.map_hidden());
    if !info.joined {
        // alone or hosting, what you wear is what creations say
        net.worn = scripts.worn(net.my_id);
    }
    let Role::Host(_) = &net.role else {
        // a joined game's changes are `client_net`'s to send, after this
        if !matches!(net.role, Role::Client(_)) {
            voxels.changes.clear();
            voxels.note_changes.clear();
            info.line = String::new();
            // a game played alone keeps its player in a mode and a box too
            net.hear_arenas(&scripts);
        }
        return;
    };
    if let Role::Host(h) = &mut net.role {
        h.now = time.elapsed_secs_f64();
        // guests heal by themselves as their games do: a point every 4 s
        let now = h.now;
        for p in h.players.values_mut() {
            let dt = (now - p.healed_at).clamp(0.0, 1.0) as f32;
            p.healed_at = now;
            p.health = (p.health + dt * p.healing / 4.0).min(crate::player::MAX_HEALTH);
        }
    }
    // a world hosted from a game plays by its host: their mode, and the
    // world's own word on guests bringing creations
    if me.is_some() {
        net.follow_host(settings.survival, scripts.world_rules().guests_bring);
    }
    net.hear_arenas(&scripts);
    // guests in survival carry what the host keeps for them here
    if let Role::Host(h) = &mut net.role {
        for p in h.players.values_mut().filter(|p| p.welcomed) {
            // worlds that keep them in survival, and ones that let them choose
            // once they've carried something here
            let kept = p.kept != Some(false);
            if kept && !p.carrying && (p.kept == Some(true) || scripts.has_carried(&p.name)) {
                let (seq, slots) = scripts.carry_for(p.id, &p.name);
                if let Some(o) = &p.out {
                    let _ = o.send(frame_msg(&Msg::Carry { seq, slots }));
                }
            }
            p.carrying = kept;
        }
    }
    // blocks creations made go before anything built with them
    if crate::made::generation() != made_sent.0 {
        made_sent.0 = crate::made::generation();
        net.broadcast(&Msg::Made(crate::made::table()));
    }
    // and items too, before anyone is given one
    if crate::made::items::generation() != made_sent.1 {
        made_sent.1 = crate::made::items::generation();
        net.broadcast(&Msg::MadeItems(crate::made::items::table()));
    }
    if crate::recipes::generation() != made_sent.2 {
        made_sent.2 = crate::recipes::generation();
        net.broadcast(&Msg::Recipes(crate::recipes::table()));
    }
    if crate::goals::generation() != made_sent.3 {
        made_sent.3 = crate::goals::generation();
        net.broadcast(&Msg::GoalBook(crate::goals::table()));
    }
    for m in &pending {
        net.broadcast(m);
    }
    let events: Vec<Event> = match &net.role {
        Role::Host(h) => h.events.lock().unwrap().try_iter().filter_map(decode).collect(),
        _ => vec![],
    };
    // blocks a player may not change go back as they were, to them alone
    let mut undo: Vec<(u32, Vec<(i32, i32, i32, crate::blocks::BlockId)>)> = vec![];
    let mut events: std::collections::VecDeque<Event> = events.into();
    // whoever was sent off is gone, whatever their game still says
    if let Role::Host(h) = &mut net.role {
        for id in std::mem::take(&mut h.sent_off) {
            events.push_front(Event::Gone(id));
        }
    }
    while let Some(ev) = events.pop_front() {
        match ev {
            Event::Joined(id, out) => {
                if let Role::Host(h) = &mut net.role {
                    h.players.insert(id, remote(id, format!("guest {id}"), Some(out)));
                }
            }
            Event::Gone(id) => {
                let gone = match &mut net.role {
                    Role::Host(h) => h.players.remove(&id).map(|p| (p.name, p.welcomed)),
                    _ => None,
                };
                if let Some((n, true)) = gone {
                    toasts.push(format!("{n} left"));
                    for b in herd.bodies.values_mut() {
                        if b.rider == Some(id) {
                            b.rider = None;
                        }
                    }
                    herd.riders.remove(&id);
                }
            }
            Event::World(..) => {}
            Event::Link(id, link) => {
                if let Role::Host(h) = &mut net.role {
                    if let Some(p) = h.players.get_mut(&id) {
                        p.link = Some(link);
                    }
                }
            }
            Event::Msg(id, m) => match m {
                Msg::AiProof(proof) => {
                    let Role::Host(h) = &mut net.role else { continue };
                    let now = h.now;
                    let key = h.rules.ai_key.clone();
                    let Some(p) = h.players.get_mut(&id) else { continue };
                    let Some((nonce, at, hello)) = p.ai_wait.take() else { continue };
                    let Msg::Hello { ai: Some(ai), .. } = &hello else { continue };
                    let good = key.map(|k| crate::ai::same(&proof, &crate::ai::proof(&k, &nonce, &ai.nonce, PROTOCOL))).unwrap_or(false) && now - at <= crate::ai::CHALLENGE_SECONDS;
                    if !good {
                        let out = p.out.clone();
                        h.ai_fails.retain(|t| now - t < 60.0);
                        h.ai_fails.push(now);
                        if h.ai_fails.len() >= crate::ai::FAILS_PER_MINUTE {
                            h.ai_paused_until = now + crate::ai::PAUSE_SECONDS;
                            h.ai_fails.clear();
                            eprintln!("potluck: too many bad AI proofs; not listening for AI players for ten minutes");
                        }
                        if let Some(out) = out {
                            let _ = out.send(frame_msg(&Msg::Refused("That isn't this server's AI key.".into())));
                        }
                        continue;
                    }
                    p.ai_ok = true;
                    events.push_front(Event::Msg(id, hello));
                }
                Msg::Hello { name, protocol, pass, young, skin, ai, world, ticket, base } => {
                    let Net { role, door, .. } = &mut *net;
                    let Role::Host(h) = role else { continue };
                    let here = h.players.values().filter(|p| p.welcomed).count() + usize::from(me.is_some());
                    let ais_here = h.players.values().filter(|p| p.welcomed && p.ai).count();
                    let ai_now = h.now;
                    let ai_paused = h.ai_paused_until > ai_now;
                    // an AI player first gets a challenge, and its hello waits for the proof
                    if let Some(a) = &ai {
                        let Some(p) = h.players.get_mut(&id) else { continue };
                        let Some(out) = p.out.clone() else { continue };
                        if p.welcomed {
                            continue;
                        }
                        if !p.ai_ok {
                            if protocol != PROTOCOL {
                                let _ = out.send(frame_msg(&Msg::Refused("This world runs a different version of Potluck.".into())));
                            } else if ai_paused || h.rules.ai_key.is_none() || h.rules.ai_players == 0 {
                                let _ = out.send(frame_msg(&Msg::Refused("This world doesn't have AI players.".into())));
                            } else if a.nonce.len() < 16 || a.nonce.len() > 128 {
                                let _ = out.send(frame_msg(&Msg::Refused("That isn't an AI player.".into())));
                            } else {
                                let nonce = crate::ai::random_hex(16);
                                let _ = out.send(frame_msg(&Msg::AiChallenge(nonce.clone())));
                                p.ai_wait = Some((nonce, ai_now, Msg::Hello { name, protocol, pass, young, skin, ai, world, ticket, base }));
                            }
                            continue;
                        }
                    }
                    let peer = h.players.get(&id).and_then(|p| p.link.as_ref()).map(|l| l.peer.clone());
                    // who came from home: the market's pass for this world and this player's key
                    let mut rules = match (&peer, &h.p2p) {
                        (Some(_), Some(p2p)) => p2p.rules.clone(),
                        (Some(_), None) => continue,
                        (None, _) => h.rules.clone(),
                    };
                    rules.allow.extend_from_slice(door.allowed());
                    let Some(p) = h.players.get_mut(&id) else { continue };
                    let Some(out) = p.out.clone() else { continue };
                    if p.welcomed {
                        continue;
                    }
                    if protocol != PROTOCOL {
                        let _ = out.send(frame_msg(&Msg::Refused("This world runs a different version of Potluck.".into())));
                        continue;
                    }
                    let is_ai = ai.is_some() && p.ai_ok;
                    let admitted = if let (true, Some(a)) = (is_ai, &ai) {
                        rules.admit_ai(&a.persona, here, ais_here).map(|shown| (shown, None, false, None))
                    } else if ai.is_some() {
                        Err("That isn't an AI player.".into())
                    } else {
                        match &peer {
                            Some(peer) => rules.admit_peer(pass.as_deref(), here, peer).map(|(shown, handle, young)| (shown, handle, young, None)),
                            // through a portal: the ticket says who they are
                            None => match (&ticket, &rules.link) {
                                // a ticket this world can't take still leaves the market's pass
                                (Some(t), Some(link)) => rules.admit_ticket(link, t, here).or_else(|e| if pass.as_deref().is_some_and(|p| !p.is_empty()) { rules.admit(&name, pass.as_deref(), here).map(|(shown, handle)| (shown, handle, young, None)) } else { Err(e) }),
                                _ => rules.admit(&name, pass.as_deref(), here).map(|(shown, handle)| (shown, handle, young, rules.party(pass.as_deref()))),
                            },
                        }
                    };
                    // and nobody this world's ops keep out
                    let admitted = admitted.and_then(|who| match door.refuses(who.1.as_deref(), &who.0) {
                        Some(why) if !is_ai => Err(why),
                        _ => Ok(who),
                    });
                    let (shown, handle, young, party) = match admitted {
                        Ok(w) => w,
                        Err(why) => {
                            let _ = out.send(frame_msg(&Msg::Refused(why)));
                            continue;
                        }
                    };
                    // asking for another world of this server: off there at once
                    // when it's open, or in here while it wakes
                    let mut ask_after = None;
                    if let (false, None, Some(link)) = (is_ai, &peer, &rules.link) {
                        if ticket.is_some() {
                            link.state.lock().unwrap().came += 1;
                        }
                        if !world.is_empty() && world != link.here() {
                            match link.find(&world) {
                                // a pool's portal is open when any copy is, but the copy that
                                // takes this player may be asleep: it wakes first
                                Some(to) if to.state == crate::portals::State::Open && link.choose(&to, party.as_ref()).map_or(party.is_some(), |q| q.state == crate::portals::State::Open) => {
                                    let op = rules.is_op(handle.as_deref(), &shown);
                                    match crate::travel::go_msg(link, &to, &shown, handle.as_deref(), young, op, party.as_ref()) {
                                        Ok(go) => {
                                            let _ = out.send(frame_msg(&go));
                                            continue;
                                        }
                                        Err(why) => {
                                            let _ = out.send(frame_msg(&Msg::Refused(why)));
                                            continue;
                                        }
                                    }
                                }
                                Some(_) => ask_after = Some(world.clone()),
                                None => {}
                            }
                        }
                    }
                    p.ai = is_ai;
                    if let Some(link) = &rules.link {
                        link.seated(party.as_ref(), &shown);
                    }
                    p.trip = ask_after.is_some();
                    p.party = party;
                    // nobody else may carry the label, and an AI player is never an op
                    p.op = !is_ai && rules.is_op(handle.as_deref(), &shown);
                    p.kept = rules.mode.kept();
                    p.name = shown;
                    p.handle = handle;
                    p.young = young;
                    p.quiet = rules.quiet(pass.as_deref());
                    p.skin = skin.and_then(|s| s.cleaned(young));
                    if let Some(link) = &rules.link {
                        crate::travel::bring_pockets(link, &p.name, &scripts);
                    }
                    // where they'll appear, until they say where they are
                    p.pos = Vec3::new(crate::world::START.x, 0.0, crate::world::START.z);
                    // the world, then everything in it
                    // a world that keeps its ores to itself sends only those anyone can see
                    let secret = voxels.secret_ores();
                    let world = frame_world(&if secret { voxels.encode_hiding_ores() } else { voxels.encode() });
                    let mut sent = world.len();
                    let _ = out.send(frame_msg(&Msg::Welcome { id, seed: voxels.seed, time: clock.time, host: h.name.clone(), teleport: rules.teleport, chat: rules.chat, screens: rules.screens, ores: !secret }));
                    let made = frame_msg(&Msg::Made(crate::made::table()));
                    sent += made.len();
                    let _ = out.send(made);
                    let made = frame_msg(&Msg::MadeItems(crate::made::items::table()));
                    sent += made.len();
                    let _ = out.send(made);
                    let book = frame_msg(&Msg::Recipes(crate::recipes::table()));
                    sent += book.len();
                    let _ = out.send(book);
                    let goals = frame_msg(&Msg::GoalBook(crate::goals::table()));
                    sent += goals.len();
                    let _ = out.send(goals);
                    let _ = out.send(world);
                    let up: Vec<_> = voxels.lids.iter().filter(|(_, l)| l.open).map(|(p, _)| (p.to_array(), true)).collect();
                    if !up.is_empty() {
                        let _ = out.send(frame_msg(&Msg::Lids(up)));
                    }
                    // base creations the guest carries too go as their knobs alone
                    let same_base = !base.is_empty() && base == crate::creations::base_print();
                    for cid in &lib.running {
                        if let Some(c) = lib.list.get(cid) {
                            let m = if same_base && c.origin == Origin::Base {
                                Msg::Base { id: c.id.clone(), knobs: c.knobs.iter().map(|(k, v)| (k.clone(), crate::creations::knob_to_json(v))).collect() }
                            } else {
                                Msg::Creation(c.payload())
                            };
                            let f = frame_msg(&m);
                            sent += f.len();
                            let _ = out.send(f);
                        }
                    }
                    // what tools dig faster here, and what blocks give
                    let digging = scripts.digging();
                    if !digging.is_empty() {
                        let _ = out.send(frame_msg(&Msg::Digging(digging)));
                    }
                    let carried = scripts.carry_list();
                    if !carried.is_empty() {
                        let _ = out.send(frame_msg(&Msg::Carried(carried)));
                    }
                    let drops = scripts.drops();
                    if !drops.is_empty() {
                        let _ = out.send(frame_msg(&Msg::Drops(drops)));
                    }
                    // and the weather
                    let _ = out.send(frame_msg(&Msg::Sky(scripts.sky())));
                    // and what they may do here, when it's more than most
                    if p.op || p.kept.is_some() {
                        let _ = out.send(frame_msg(&Msg::Powers { op: p.powers(), kept: p.kept }));
                    }
                    p.welcomed = true;
                    // where they first say they are is taken, however far from the start
                    // an AI player's game needs a few seconds to read the world before it knows the ground
                    p.free_until = h.now + if p.ai { FREE_FOR * 5.0 } else { FREE_FOR };
                    h.welcomed.push(id);
                    // which creations here they made, for commands of their own
                    if let (false, false, Some(pass)) = (is_ai, p.young, pass.as_deref().and_then(|t| rules.pass_of(t, p.handle.as_deref()))) {
                        // what runs first, since only so many are asked about
                        let mut all: Vec<_> = lib.list.iter().collect();
                        all.sort_by_key(|(id, _)| !lib.running.contains(id));
                        let codes = all.into_iter().filter_map(|(_, c)| c.code.clone()).collect();
                        h.asking.push((id, p.visit, Mutex::new(crate::share::who_made(&rules.market, pass, codes))));
                    }
                    h.sent.0 += sent;
                    h.since_roster = 9.0;
                    toasts.push(format!("{} joined", p.name));
                    if let Some(w) = ask_after {
                        net.portal_asks.push((id, w));
                    }
                }
                Msg::Blocks(list) => {
                    let build = net.rules().map(|r| r.build).unwrap_or(true);
                    if build {
                        let few = list.len() <= 8;
                        let now = time.elapsed_secs_f64();
                        let survival = net.kept_of(id).unwrap_or_else(|| scripts.in_survival(id));
                        let mut refused = vec![];
                        let mut placed: Vec<IVec3> = vec![];
                        let watching = net.remote_players().iter().any(|r| r.id == id && r.watch);
                        let mut told = false;
                        for (x, y, z, b) in list {
                            let p = IVec3::new(x, y, z);
                            let old = voxels.at(p);
                            // a mini game's areas: what its players may change, and
                            // nothing at all for those only watching
                            let arena = if watching { Err("You're watching.") } else { voxels.arena.may(id, p, old, b) };
                            if let Err(why) = arena {
                                if !told {
                                    net.tell(id, why);
                                    told = true;
                                }
                                refused.push((x, y, z, old));
                                continue;
                            }
                            // the host's word on what a guest can change: near them,
                            // and in survival only what their hands can break, no faster
                            if !net.may_change(id, p, old, b, survival, now, &scripts) {
                                net.why_refused(id, p, old, survival, &scripts);
                                refused.push((x, y, z, old));
                                continue;
                            }
                            // a tag on a wall keeps the blocks it sits on whole until
                            // the one who put it there takes it off (ops may break it)
                            if old != b && !crate::tagpass::may_change(&voxels, p, &net.name_of(id).unwrap_or_default(), net.op_of(id)) {
                                refused.push((x, y, z, old));
                                continue;
                            }
                            // an AI player takes down only the land's own blocks nobody
                            // put there, and its own work: never what people built
                            if !net.ai_may_change(id, p, old, b) {
                                refused.push((x, y, z, old));
                                continue;
                            }
                            // and in survival they put down only what they carry (a
                            // door's or a bed's other half comes with it)
                            use crate::blocks::{base, is_water, partner, AIR};
                            if survival && b != AIR && !is_water(b) && base(b) != base(old) {
                                let other = partner(b).map(|(off, _)| p + IVec3::from_array(off));
                                if !other.is_some_and(|o| placed.contains(&o)) && !scripts.spend(id, base(b)) {
                                    refused.push((x, y, z, old));
                                    continue;
                                }
                                placed.push(p);
                            }
                            if few {
                                block_sound(&mut heard, p, old, b);
                            }
                            if voxels.set(p, b) {
                                // a break under or beside water lets it in
                                if b == crate::blocks::AIR {
                                    voxels.flood_after_break(p);
                                }
                                for (c, was, now) in voxels.settle_falling(p) {
                                    net.note_built(id, c, now);
                                    scripts.player_block(id, c, was, now);
                                }
                                net.note_built(id, p, b);
                                scripts.player_block(id, p, old, b);
                                if survival
                                    && old != crate::blocks::AIR
                                    && !crate::blocks::is_water(old)
                                {
                                    scripts.broke(
                                        id,
                                        old,
                                        p,
                                        crate::noise::hash2(
                                            p.x ^ p.y.wrapping_mul(7919),
                                            p.z,
                                            (time.elapsed_secs() * 1000.0) as i32,
                                        ),
                                    );
                                } else if old != crate::blocks::AIR {
                                    eprintln!("potluck: player {id} broke {} with no credit (survival {survival})", crate::blocks::block(old).name);
                                }
                                crate::holders::give_back(&mut voxels, &mut scripts, id, p);
                            } else if old == b {
                                eprintln!("potluck: player {id} changed {x},{y},{z} to {}, but the host's world already has that there", crate::blocks::block(b).name);
                            }
                        }
                        if !refused.is_empty() {
                            undo.push((id, refused));
                        }
                    } else {
                        undo.push((id, list.iter().map(|&(x, y, z, _)| (x, y, z, voxels.at(IVec3::new(x, y, z)))).collect()));
                    }
                }
                Msg::Me { pos, yaw, swings, sneak, jumped } => {
                    let riding = herd.bodies.values().any(|b| b.rider == Some(id));
                    let survival = net.kept_of(id).unwrap_or_else(|| scripts.in_survival(id));
                    let to = Vec3::from_array(pos);
                    let mut ok = net.may_move(id, to, jumped, riding, survival);
                    if ok && !net.inside_confine(id, to) {
                        ok = false;
                    }
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed) {
                            if ok {
                                p.pos = to;
                            } else if let Some(o) = &p.out {
                                // back where the host last let them be
                                let _ = o.send(frame_msg(&Msg::Back(p.pos.to_array())));
                            }
                            p.yaw = if yaw.is_finite() { yaw } else { p.yaw };
                            p.swings = swings;
                            p.sneak = sneak;
                        }
                    }
                }
                Msg::AiStatus(goal) => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed && p.ai) {
                            p.ai_goal = crate::ai::tidy_goal(&goal);
                        }
                    }
                }
                Msg::Act(a) => actions.0.push((id, a)),
                Msg::Skin(skin) => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed) {
                            p.skin = skin.cleaned(p.young);
                        }
                    }
                }
                Msg::Rename(new) => {
                    // only a name nobody vouches for can change; the market's names stay
                    let hosts = net.name.clone();
                    if let Role::Host(h) = &mut net.role {
                        let new = tidy_name(&new);
                        let taken = h.players.iter().any(|(pid, p)| *pid != id && p.name.eq_ignore_ascii_case(&new)) || hosts.eq_ignore_ascii_case(&new);
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed && p.handle.is_none() && !p.ai) {
                            if !new.is_empty() && !taken && !crate::ai::is_labeled(&new) {
                                p.name = new;
                            }
                        }
                    }
                }
                Msg::OnMap(on) => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed) {
                            p.ask_map(on);
                        }
                    }
                }
                Msg::Wear(ids) => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed) {
                            p.pieces = ids.into_iter().filter(|i| crate::pieces::is_id(i)).take(MAX_WORN).collect();
                        }
                    }
                }
                Msg::Tag { pass, choice } => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed) {
                            // backed by the market's word, for this player where the host knows who they are
                            p.own_tag = match crate::tagpass::key() {
                                Some(key) if pass.len() < 2048 => crate::tagpass::resolve(&pass, &key, "own", p.handle.as_deref()).unwrap_or_default(),
                                _ => String::new(),
                            };
                            p.tag = match crate::tagpass::key() {
                                Some(key) if pass.len() < 2048 && choice.len() < 32 => crate::tagpass::resolve(&pass, &key, &choice, p.handle.as_deref()).unwrap_or_default(),
                                _ => String::new(),
                            };
                        }
                    }
                }
                Msg::PieceFile { id: file_id, file } => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.welcomed && p.gave < 16) {
                            p.gave += 1;
                            crate::pieces::relay_put(&file_id, &file);
                        }
                    }
                }
                Msg::Say(say) => {
                    if let Role::Host(h) = &mut net.role {
                        if h.players.get(&id).is_some_and(|p| p.welcomed && !(p.ai && h.ai_held)) && h.says.len() < 256 && h.commands.len() < 256 {
                            // bots and AI players say theirs as a line
                            if say.text.trim_start().starts_with('/') {
                                h.commands.push((id, say.text, 0.0));
                            } else {
                                h.says.push((id, say));
                            }
                        }
                    }
                }
                Msg::Inbox(from) => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| !p.young && p.inbox != from) {
                            // who that is comes next, and until then it's nobody
                            p.inbox = from;
                            p.friends.clear();
                            p.asked_of.clear();
                        }
                    }
                }
                Msg::Friends(ids) => {
                    if let Role::Host(h) = &mut net.role {
                        if let Some(p) = h.players.get_mut(&id).filter(|p| p.picks()) {
                            p.friends = ids.into_iter().take(crate::pals::MOST).collect();
                        }
                    }
                }
                Msg::Vouch { pass } => {
                    if let Some(why) = net.vouch_for(id, &pass) {
                        net.tell(id, &format!("A developer's powers don't work here: {why}."));
                    }
                }
                Msg::Command(line, pitch) => {
                    if let Role::Host(h) = &mut net.role {
                        if h.players.get(&id).is_some_and(|p| p.welcomed && !(p.ai && h.ai_held)) && h.commands.len() < 256 {
                            h.commands.push((id, line, pitch));
                        }
                    }
                }
                Msg::Creation(p) => {
                    let (who, welcomed) = match &net.role {
                        Role::Host(h) => h.players.get(&id).map(|p| (p.name.clone(), p.welcomed)).unwrap_or_default(),
                        _ => Default::default(),
                    };
                    if !welcomed {
                        continue;
                    }
                    if !net.may_bring(id) {
                        net.tell(id, "Bringing creations here needs the host to turn on collaborative mode.");
                        continue;
                    }
                    match Creation::from_payload(p, Origin::Friend(who.clone())) {
                        Ok(c) => {
                            // a world of a server of several may cap what guests bring
                            // (creations_max, bring_max_per_player); a new version
                            // of one already here doesn't count again
                            let (max, per) = net.rules().and_then(|r| r.link.as_ref()).map(|l| {
                                let s = l.state.lock().unwrap();
                                (s.creations_max, s.bring_max_per_player)
                            }).unwrap_or((0, 0));
                            if !lib.list.contains_key(&c.id) {
                                let brought = lib.list.values().filter(|x| matches!(x.origin, Origin::Friend(_))).count();
                                let theirs = lib.list.values().filter(|x| matches!(&x.origin, Origin::Friend(n) if *n == who)).count();
                                if max > 0 && brought >= max {
                                    net.tell(id, &format!("This world runs {max} brought creations at most, and has them."));
                                    continue;
                                }
                                if per > 0 && theirs >= per {
                                    net.tell(id, &format!("Each player may bring {per} creations here, and you have."));
                                    continue;
                                }
                            }
                            let name = c.manifest.name.clone();
                            let cid = lib.add(c);
                            crate::game::bring(&cid, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                            toasts.push(format!("{who} brought {name}"));
                        }
                        Err(e) => toasts.push(format!("{who}'s creation didn't load: {e}")),
                    }
                }
                Msg::Tweak { id: cid, knobs } => {
                    // a creation's knobs change play for everyone: the host's and ops'
                    // to turn, or anyone's in collaborative mode
                    if !net.may_bring(id) {
                        net.tell(id, "Only the world's host and ops can tweak its creations here.");
                        continue;
                    }
                    if let Some(c) = lib.list.get_mut(&cid) {
                        c.knobs = knobs.iter().filter_map(|(k, v)| Some((k.clone(), crate::creations::knob_from_json(v)?))).collect();
                        crate::game::bring(&cid, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                    }
                }
                _ => {}
            },
        }
    }
    for (pid, list) in undo {
        if !net.rules().is_some_and(|r| r.build) {
            net.tell(pid, "This world doesn't let players change blocks.");
        }
        if let Role::Host(h) = &net.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                // and what the holders among them hold, which their game let go of
                let notes: Vec<_> = list.iter().map(|&(x, y, z, _)| [x, y, z]).filter_map(|p| voxels.notes.get(&IVec3::from_array(p)).map(|n| (p, Some(n.clone())))).collect();
                let _ = o.send(frame_msg(&Msg::Blocks(list)));
                if !notes.is_empty() {
                    let _ = o.send(frame_msg(&Msg::Notes(notes)));
                }
            }
        }
    }
    // twenty times a second: blocks, and what changed near each player
    net.since_send += time.delta_secs();
    let mut changes: Vec<(i32, i32, i32, crate::blocks::BlockId)> = voxels.changes.drain(..).map(|(p, b)| (p.x, p.y, p.z, b)).collect();
    // where the world keeps its ores to itself, the ones a change just opened
    // to view go too, and each player hears of the ores they can see near them
    if voxels.secret_ores() {
        let opened: Vec<IVec3> = changes.iter().filter(|c| !crate::blocks::is_opaque(c.3)).map(|c| IVec3::new(c.0, c.1, c.2)).collect();
        for p in opened {
            changes.extend(voxels.ores_beside(p).into_iter().map(|(q, b)| (q.x, q.y, q.z, b)));
        }
        if let Role::Host(h) = &mut net.role {
            for p in h.players.values_mut().filter(|p| p.welcomed) {
                let at = crate::world::key_of(p.pos.x.floor() as i32, p.pos.z.floor() as i32);
                let mut told = 0;
                'near: for r in 0..=ORES_ROUND {
                    for dz in -r..=r {
                        for dx in -r..=r {
                            let k = at + IVec2::new(dx, dz);
                            if dx.abs().max(dz.abs()) != r || p.ores_told.contains(&k) || !voxels.has(k) {
                                continue;
                            }
                            p.ores_told.insert(k);
                            let list: Vec<_> = voxels.seen_ores(k).into_iter().map(|(q, b)| (q.x, q.y, q.z, b)).collect();
                            if let (false, Some(o)) = (list.is_empty(), &p.out) {
                                let _ = o.send(frame_msg(&Msg::Blocks(list)));
                            }
                            told += 1;
                            if told >= 2 {
                                break 'near;
                            }
                        }
                    }
                }
            }
        }
    }
    if !changes.is_empty() {
        net.broadcast(&Msg::Blocks(changes));
    }
    // and after the blocks, what holders hold
    if let Some(notes) = note_news(&mut voxels) {
        net.broadcast(&Msg::Notes(notes));
    }
    if !voxels.lid_changes.is_empty() {
        let list: Vec<_> = std::mem::take(&mut voxels.lid_changes).into_iter().map(|(p, up)| (p.to_array(), up)).collect();
        net.broadcast(&Msg::Lids(list));
    }
    if voxels.holos_sent != voxels.holos_rev {
        voxels.holos_sent = voxels.holos_rev;
        net.broadcast(&Msg::Holos(voxels.holos.clone()));
    }
    if net.since_send >= 0.05 {
        net.since_send = 0.0;
        // what everyone holds and wears, as their games and creations say
        // (the host's own straight from its hand)
        if let Role::Host(h) = &mut net.role {
            for p in h.players.values_mut() {
                p.held = scripts.held_by(p.id);
                p.worn = scripts.worn(p.id);
                p.team = scripts.team_color(p.id);
            }
        }
        let mut everyone = vec![];
        if let Some(me) = &me {
            let (held, worn) = (Some(me.held(settings.survival)), Some(net.worn));
            everyone.push(PlayerSnap { id: 1, name: settings.name.clone(), pos: r2v(me.pos), yaw: r2(me.yaw), held, worn, skin: Some(settings.dress.as_ref().map_or_else(|| settings.skin_id(), |d| d.over(&settings.skin_id()))), swings: Some(me.swings), sneak: Some(me.sneak > 0.5), pieces: Some(net.pieces.iter().filter(|_| settings.dress.is_none()).filter(|i| crate::pieces::file_of(i).is_some()).cloned().collect()), tag: Some(crate::tagpass::resolve_own(&net.tag_pass, &net.tag_choice)), team: Some(scripts.team_color(1)) });
        }
        everyone.extend(net.remote_players().iter().map(|p| PlayerSnap { id: p.id, name: p.name.clone(), pos: r2v(p.pos), yaw: r2(p.yaw), held: Some(p.held), worn: Some(p.worn), skin: p.wearing(), swings: Some(p.swings), sneak: Some(p.sneak), pieces: Some(p.pieces.iter().filter(|_| p.dress.is_none()).filter(|i| crate::pieces::file_of(i).is_some()).cloned().collect()), tag: Some(p.tag.clone()), team: Some(p.team) }));
        let bodies = snap_bodies(&herd);
        let mut watchers: HashSet<u32> = net.remote_players().iter().filter(|p| p.watch).map(|p| p.id).collect();
        if net.own_arena.1 {
            watchers.insert(net.my_id);
        }
        if let Role::Host(h) = &mut net.role {
            let mut sent = 0;
            for p in h.players.values_mut().filter(|p| p.welcomed) {
                let Some(out) = &p.out else { continue };
                // the files of what others wear, once each, ahead of who wears them
                for s in everyone.iter().filter(|s| s.id != p.id) {
                    for id in s.pieces.iter().flatten() {
                        if p.given.contains(id) {
                            continue;
                        }
                        if let Some(file) = crate::pieces::file_of(id) {
                            p.given.insert(id.clone());
                            let f = frame_msg(&Msg::PieceFile { id: id.clone(), file: file.to_string() });
                            sent += f.len();
                            let _ = out.send(f);
                        }
                    }
                }
                // nobody hears of players a mini game has watching
                let seen: Vec<PlayerSnap>;
                let everyone = if watchers.is_empty() {
                    &everyone
                } else {
                    seen = everyone.iter().filter(|s| s.id == p.id || !watchers.contains(&s.id)).cloned().collect();
                    &seen
                };
                for m in news_for(p.id, p.pos, p.worn, &mut p.seen, everyone, &bodies, &herd) {
                    let f = frame_msg(&m);
                    sent += f.len();
                    let _ = out.send(f);
                }
            }
            h.sent.0 += sent;
        }
    }
    let names: Vec<String> = net.remote_players().iter().map(|p| p.name.clone()).collect();
    let n = names.len();
    let through = net.remote_players().iter().filter(|p| p.link.as_ref().is_some_and(|l| l.relayed)).count();
    let friends = format!("{n} {}", if n == 1 { "friend" } else { "friends" });
    let friends = if through > 0 { format!("{friends} ({through} through LinuxGroove)") } else { friends };
    info.line = match &net.role {
        Role::Host(HostNet { p2p: Some(p), lan, .. }) => {
            let code = crate::ui::pretty_world_code(&p.code);
            if *lan { format!("Hosting at {}, shared as {code}  ·  {friends}", local_ip()) } else { format!("Shared as {code}  ·  {friends}") }
        }
        Role::Host(HostNet { lan: false, .. }) => format!("Not shared  ·  {friends}"),
        _ => format!("Hosting at {}  ·  {friends}", local_ip()),
    };
    let creations: Vec<String> = lib.running.iter().filter_map(|id| lib.list.get(id)).map(|c| c.credit()).collect();
    let dt = time.delta_secs();
    let roster = {
        let Role::Host(h) = &mut net.role else { return };
        h.sent.2 += dt;
        if h.sent.2 >= 1.0 {
            h.sent = (0, h.sent.0, 0.0);
        }
        h.since_roster += dt;
        let mut all = names;
        if me.is_some() {
            all.insert(0, settings.name.clone());
        }
        h.since_status += dt;
        if h.since_status > 1.0 {
            h.since_status = 0.0;
            let ais = h.players.values().filter(|p| p.welcomed && p.ai).count();
            *h.status.lock().unwrap() = serde_json::json!({
                "name": h.name, "players": all.len(), "humans": all.len().saturating_sub(ais), "ai_players": ais, "ai_max": h.rules.ai_players, "max_players": h.rules.max_players, "creations": creations,
                "creatures": herd.bodies.len(), "version": crate::share::version(), "protocol": PROTOCOL,
                "tick_ms": ticks.average_ms(), "tick_ms_max": ticks.max_ms(), "bytes_per_second": h.sent.1,
                "up_seconds": ticks.up_seconds(),
            })
            .to_string();
        }
        if h.since_roster > 2.0 {
            h.since_roster = 0.0;
            Some(all)
        } else {
            None
        }
    };
    if let Some(all) = roster {
        net.broadcast(&Msg::Roster(all));
    }
}

impl Net {
    /// Tells a player which creation has their controls now.
    pub fn send_focus(&self, pid: u32, creation: Option<String>) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Focus(creation)));
            }
        }
    }

    /// A sound for one player to hear.
    /// Where a hurt came from, ahead of the health message that follows.
    pub fn send_hurt_from(&self, pid: u32, from: Vec3) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::HurtFrom(from.to_array())));
            }
        }
    }

    pub fn send_pockets(&self, pid: u32, seq: u32, changes: Vec<(crate::items::Thing, i32)>) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Pockets { seq, changes }));
            }
        }
    }

    /// A creation's hurt or heal, and the least health a hurt leaves (0 for
    /// none).
    /// The host counts it too for a survival player, and when its count
    /// runs out they go down: this returns where, for `player_fell`.
    pub fn send_health(&mut self, pid: u32, change: f32, down_to: f32, survival: bool) -> Option<Vec3> {
        use crate::player::MAX_HEALTH;
        let Role::Host(h) = &mut self.role else { return None };
        let now = h.now;
        let p = h.players.get_mut(&pid)?;
        let m = if down_to > 0.0 && change < 0.0 { Msg::HurtTo(-change, down_to) } else { Msg::Health(change) };
        if let Some(o) = &p.out {
            let _ = o.send(frame_msg(&m));
        }
        if !survival || !change.is_finite() {
            return None;
        }
        if change > 0.0 {
            p.health = (p.health + change).min(MAX_HEALTH);
            return None;
        }
        // absorption takes what it can first, as their own game does
        let mut change = change;
        if p.absorb > 0.0 && now < p.absorb_until {
            let soaked = (-change).min(p.absorb);
            p.absorb -= soaked;
            change += soaked;
        } else {
            p.absorb = 0.0;
        }
        let floor = if down_to > 0.0 { down_to.min(p.health) } else { f32::NEG_INFINITY };
        p.health = (p.health + change).max(floor);
        if p.health > 0.0 {
            return None;
        }
        p.health = MAX_HEALTH;
        p.downed_at = now;
        p.free_until = now + FREE_FOR;
        if let Some(o) = &p.out {
            let _ = o.send(frame_msg(&Msg::Down));
        }
        Some(p.pos)
    }

    /// A creation's absorption for a guest: their game keeps it, and the
    /// host counts it so a hurt it soaks up doesn't put them down.
    pub fn send_absorb(&mut self, pid: u32, points: f32, seconds: f32) {
        if let Role::Host(h) = &mut self.role {
            let now = h.now;
            if let Some(p) = h.players.get_mut(&pid) {
                if points <= 0.0 {
                    p.absorb = 0.0;
                } else if points >= p.absorb {
                    p.absorb = points.min(crate::script::MAX_ABSORB as f32);
                    p.absorb_until = now + seconds.clamp(1.0, crate::script::MAX_ABSORB_SECONDS as f32) as f64;
                }
                if let Some(o) = &p.out {
                    let _ = o.send(frame_msg(&Msg::Absorb(points, seconds)));
                }
            }
        }
    }

    /// A guest's health as the host counts it, for `world.health`.
    pub fn health_of(&self, pid: u32) -> Option<f32> {
        match &self.role {
            Role::Host(h) => h.players.get(&pid).map(|p| p.health),
            _ => None,
        }
    }

    pub fn send_healing(&mut self, pid: u32, rate: f32) {
        if let Role::Host(h) = &mut self.role {
            if let Some(p) = h.players.get_mut(&pid) {
                p.healing = if rate.is_finite() { rate.max(0.0) } else { 1.0 };
                if let Some(o) = &p.out {
                    let _ = o.send(frame_msg(&Msg::Healing(rate)));
                }
            }
        }
    }

    /// A guest's game says they fell: the host's count starts again, and a
    /// fall the host itself just put them down for isn't heard twice.
    pub fn fell_here(&mut self, pid: u32) -> bool {
        let Role::Host(h) = &mut self.role else { return true };
        let now = h.now;
        let Some(p) = h.players.get_mut(&pid) else { return true };
        p.health = crate::player::MAX_HEALTH;
        now - p.downed_at > FREE_FOR
    }

    /// A player's XP, or how fast they dig, for their game alone.
    pub fn send_to(&mut self, pid: u32, m: Msg) {
        // moves the host makes itself are taken however far they go
        if matches!(m, Msg::Sent { .. } | Msg::Found { by: Some(_), .. }) {
            self.free_move(pid, FREE_FOR);
        }
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&m));
            }
        }
    }

    pub fn send_note(&self, pid: u32, note: crate::script::Note) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Net(note)));
            }
        }
    }

    pub fn send_sound(&self, pid: u32, play: crate::sound::Play) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Sound(play)));
            }
        }
    }

    pub fn send_shop(&self, pid: u32, t: crate::shop::Tell) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Shop(t)));
            }
        }
    }

    /// What a creation shows one player, or asks them.
    pub fn send_ui(&self, pid: u32, change: crate::script::UiChange) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let m = match change {
                    crate::script::UiChange::Piece { creation, id, piece } => Msg::Piece { creation, id, piece },
                    crate::script::UiChange::Panel(p) => Msg::Panel(p),
                };
                let _ = o.send(frame_msg(&m));
            }
        }
    }

    /// A line for one player's screen.
    /// Asks the host to say something in chat (a guest).
    pub fn say(&self, say: &crate::chat::Say) {
        if let Role::Client(c) = &self.role {
            let _ = c.out.send(frame_msg(&Msg::Say(say.clone())));
        }
    }

    /// Asks the host to run a command (a guest).
    pub fn command(&self, line: &str, pitch: f32) {
        if let Role::Client(c) = &self.role {
            let _ = c.out.send(frame_msg(&Msg::Command(line.to_string(), pitch)));
        }
    }

    /// What the host says commands do here, since last asked (a guest).
    pub fn take_doing(&mut self) -> Vec<crate::commands::Do> {
        match &mut self.role {
            Role::Client(c) => std::mem::take(&mut c.doing),
            _ => vec![],
        }
    }

    /// Lines of chat the host sent since last asked (a guest).
    pub fn take_chat(&mut self) -> Vec<crate::chat::Line> {
        match &mut self.role {
            Role::Client(c) => std::mem::take(&mut c.lines),
            _ => vec![],
        }
    }

    /// Where the host says `/tp` goes, and where ops sent this
    /// player, since last asked (a guest).
    pub fn take_found(&mut self) -> Vec<crate::commands::Going> {
        match &mut self.role {
            Role::Client(c) => std::mem::take(&mut c.found),
            _ => vec![],
        }
    }

    /// What players asked to say since last asked (the host).
    pub fn take_says(&mut self) -> Vec<(u32, crate::chat::Say)> {
        match &mut self.role {
            Role::Host(h) => std::mem::take(&mut h.says),
            _ => vec![],
        }
    }

    /// Commands players typed since last asked (the host).
    pub fn take_commands(&mut self) -> Vec<(u32, String, f32)> {
        match &mut self.role {
            Role::Host(h) => std::mem::take(&mut h.commands),
            _ => vec![],
        }
    }

    /// Players welcomed since last asked (the host).
    pub fn take_welcomed(&mut self) -> Vec<u32> {
        match &mut self.role {
            Role::Host(h) => std::mem::take(&mut h.welcomed),
            _ => vec![],
        }
    }

    /// Asks the game of each player who takes private messages only from some
    /// (every younger one) which players here those are, whenever who's here changes (`own`: the host's own player's handle).
    pub fn ask_friends(&mut self, own: Option<&str>) {
        let me = self.my_id;
        let Role::Host(h) = &mut self.role else { return };
        if !h.players.values().any(Remote::picks) {
            return;
        }
        let here: Vec<(u32, String)> = own.map(|o| (me, o.to_string())).into_iter().chain(h.players.values().filter(|p| p.welcomed).filter_map(|p| Some((p.id, p.handle.clone()?)))).collect();
        for p in h.players.values_mut().filter(|p| p.picks() && p.welcomed) {
            let others: Vec<(u32, String)> = here.iter().filter(|(id, _)| *id != p.id).cloned().collect();
            if others == p.asked_of {
                continue;
            }
            p.friends.retain(|id| others.iter().any(|o| o.0 == *id));
            if p.salt.is_empty() {
                p.salt = crate::ai::random_hex(16);
            }
            if let Some(o) = &p.out {
                let here = others.iter().map(|(id, handle)| (*id, crate::pals::print(&p.salt, handle))).collect();
                let _ = o.send(frame_msg(&Msg::Near { salt: p.salt.clone(), here }));
            }
            p.asked_of = others;
        }
    }

    /// The players here with a market account: who they are, by handle (the
    /// host).
    pub fn signed_in(&self) -> Vec<(u32, String)> {
        match &self.role {
            Role::Host(h) => h.players.values().filter_map(|p| Some((p.id, p.handle.clone()?))).collect(),
            _ => vec![],
        }
    }

    /// Tells the host who this player takes private messages from (a guest).
    pub fn tell_inbox(&self, from: crate::settings::Inbox) {
        self.send_host(&Msg::Inbox(from));
    }

    /// Tells the host which players here those are (a guest).
    pub fn tell_friends(&self, ids: Vec<u32>) {
        self.send_host(&Msg::Friends(ids));
    }

    /// A line of chat to everyone here; younger players' games get only
    /// what's for them, and never the words the filter hid (the host).
    pub fn send_chat(&mut self, line: &crate::chat::Line) {
        if let Role::Host(h) = &mut self.role {
            let f = frame_msg(&Msg::Chat(vec![line.clone()]));
            let filtered = if line.plain.is_some() { frame_msg(&Msg::Chat(vec![line.filtered()])) } else { f.clone() };
            for p in h.players.values().filter(|p| p.welcomed && (!p.young || line.for_young()) && line.to.is_none()) {
                if let Some(o) = &p.out {
                    let f = if p.young { &filtered } else { &f };
                    h.sent.0 += f.len();
                    let _ = o.send(f.clone());
                }
            }
        }
    }

    /// Lines of chat to one player: the history when they join (the host).
    pub fn send_chat_to(&self, pid: u32, lines: Vec<crate::chat::Line>) {
        if lines.is_empty() {
            return;
        }
        if let Role::Host(h) = &self.role {
            if let Some((p, o)) = h.players.get(&pid).and_then(|p| Some((p, p.out.as_ref()?))) {
                let lines = if p.young { lines.iter().map(|l| l.filtered()).collect() } else { lines };
                let _ = o.send(frame_msg(&Msg::Chat(lines)));
            }
        }
    }

    /// Whether private messages and teleports pass this player by.
    pub fn quiet_of(&self, pid: u32) -> bool {
        matches!(&self.role, Role::Host(h) if h.players.get(&pid).is_some_and(|p| p.quiet))
    }

    /// Whether a player here said they're under 13 (the host).
    pub fn young_of(&self, pid: u32) -> bool {
        match &self.role {
            Role::Host(h) => h.players.get(&pid).is_some_and(|p| p.young),
            _ => false,
        }
    }

    /// The tag a player here may show (`own:ID`, `house:NAME` or none), as
    /// the host checked it.
    pub fn tag_of(&self, pid: u32) -> String {
        if pid == self.my_id {
            return crate::tagpass::resolve_own(&self.tag_pass, &self.tag_choice);
        }
        self.remote_players().iter().find(|p| p.id == pid).map(|p| p.tag.clone()).unwrap_or_default()
    }

    /// A player's own tag, the one the Tag item puts on walls: theirs whatever they wear, never a house tag.
    pub fn own_tag_of(&self, pid: u32) -> String {
        if pid == self.my_id {
            return crate::tagpass::resolve_own(&self.tag_pass, "own");
        }
        self.remote_players().iter().find(|p| p.id == pid).map(|p| p.own_tag.clone()).unwrap_or_default()
    }

    /// A player's name here, as others see it.
    pub fn name_of(&self, pid: u32) -> Option<String> {
        match &self.role {
            Role::Host(h) => h.players.get(&pid).map(|p| p.name.clone()),
            Role::Client(c) => c.players.get(&pid).map(|p| p.name.clone()),
            Role::Solo => None,
        }
    }

    /// The address of the world joined, for keeping its waypoints apart.
    pub fn joined_address(&self) -> Option<&str> {
        match &self.role {
            Role::Client(c) => Some(&c.addr),
            _ => None,
        }
    }

    /// Whether this world lets players go places from the map.
    pub fn teleport_allowed(&self) -> bool {
        match &self.role {
            Role::Solo => true,
            Role::Host(h) => h.rules.teleport,
            Role::Client(c) => c.teleport,
        }
    }

    /// Whether this world lets players chat.
    pub fn chat_allowed(&self) -> bool {
        match &self.role {
            Role::Solo => true,
            Role::Host(h) => h.rules.chat,
            Role::Client(c) => c.chat,
        }
    }

    /// Whether this world lets players run their own screen creations.
    pub fn screens_allowed(&self) -> bool {
        match &self.role {
            Role::Solo => true,
            Role::Host(h) => h.rules.screens,
            Role::Client(c) => c.screens,
        }
    }

    /// Whether this game's player is an op: always alone or hosting (it's
    /// their world), and on a guest when the host says so.
    pub fn op(&self) -> bool {
        match &self.role {
            Role::Client(c) => c.op,
            _ => self.cheats,
        }
    }

    /// Whether it's this game's own world, not one it joined.
    pub fn owns(&self) -> bool {
        !matches!(self.role, Role::Client(_))
    }

    /// Whether the host's own cheats apply to this game's player: always in
    /// someone else's world (the host's commands decide what they may do).
    pub fn cheats_here(&self) -> bool {
        match &self.role {
            Role::Client(_) => true,
            _ => self.cheats,
        }
    }

    /// The mode the world keeps this game's player in (Some(true)
    /// survival), if it does. Never the host's own player: it's their world.
    pub fn kept(&self) -> Option<bool> {
        match &self.role {
            Role::Client(c) => c.kept,
            _ => self.own_arena.0.or(self.world_mode),
        }
    }

    /// What a trip goes by for this game's player: (survival, whether the
    /// world lets them go). Ops go anywhere at once, even where the world
    /// keeps them in survival or turned teleporting off; survival they
    /// chose themselves still counts, as it does for everyone.
    pub fn trip_rules(&self, survival: bool) -> (bool, bool) {
        if self.op() {
            (survival && self.kept().is_none(), true)
        } else {
            (survival, self.teleport_allowed())
        }
    }

    /// `trip_rules` for a player here (the host), by their mode.
    pub fn trips_of(&self, pid: u32, survival: bool) -> (bool, bool) {
        if pid == self.my_id {
            self.trip_rules(survival)
        } else if self.op_of(pid) {
            (survival && self.kept_of(pid).is_none(), true)
        } else {
            let here = match &self.role {
                // whoever came by a world code goes by its rules
                Role::Host(h) if h.players.get(&pid).is_some_and(|p| p.link.is_some()) => h.p2p.as_ref().map(|p| p.rules.teleport),
                _ => None,
            };
            (survival, here.unwrap_or_else(|| self.teleport_allowed()))
        }
    }

    /// Whether a player here is an op (the host): the host's own player
    /// always is.
    pub fn op_of(&self, pid: u32) -> bool {
        match &self.role {
            Role::Host(h) => self.cheats && pid == self.my_id || h.players.get(&pid).is_some_and(|p| self.cheats && p.op || p.staff.is_some()),
            Role::Solo => self.cheats && pid == self.my_id,
            Role::Client(_) => false,
        }
    }

    /// Whether this game's player may fly: ops always (in a world with
    /// others), and anyone in creative unless an op said no; in survival
    /// only if an op said yes. `survival` is their mode.
    pub fn may_fly(&self, survival: bool) -> bool {
        match &self.role {
            Role::Solo => !survival,
            Role::Host(_) => true,
            Role::Client(c) => c.op || c.fly.unwrap_or(!survival),
        }
    }

    /// What an op said about a player's flying (the host).
    pub fn fly_of(&self, pid: u32) -> Option<bool> {
        match &self.role {
            Role::Host(h) => h.players.get(&pid).and_then(|p| p.fly),
            _ => None,
        }
    }

    /// A player's visit, and what's been said of them for as long as it
    /// lasts: whether they're an op, the mode they're kept in, and whether
    /// they fly (the host).
    pub fn said_of(&self, pid: u32) -> Option<(u64, bool, Option<bool>, Option<bool>)> {
        match &self.role {
            Role::Host(h) => h.players.get(&pid).filter(|p| p.welcomed).map(|p| (p.visit, p.op, p.kept, p.fly)),
            _ => None,
        }
    }

    /// Lets a player here fly, or not, or leaves it to their mode (the
    /// host), telling their game.
    pub fn set_fly(&mut self, pid: u32, allowed: Option<bool>) {
        if let Role::Host(h) = &mut self.role {
            if let Some(p) = h.players.get_mut(&pid).filter(|p| p.welcomed) {
                p.fly = allowed;
                if let Some(o) = &p.out {
                    let _ = o.send(frame_msg(&Msg::Fly { allowed }));
                }
            }
        }
    }

    /// Takes any move of a guest's for a while: the host moved them itself.
    /// How the game has a player move, and what it has them wear.
    pub fn set_stage(&mut self, pid: u32, s: &crate::stage::Stage) {
        if let Role::Host(h) = &mut self.role {
            if let Some(p) = h.players.get_mut(&pid) {
                (p.moves, p.dress) = (s.moves(), s.dress.clone());
            }
        }
    }

    pub fn free_move(&mut self, pid: u32, secs: f64) {
        if let Role::Host(h) = &mut self.role {
            let now = h.now;
            if let Some(p) = h.players.get_mut(&pid) {
                p.free_until = p.free_until.max(now + secs);
            }
        }
    }

    /// Whether the host takes a guest's move to `to`: anything while it's
    /// moving them itself or they ride, a jump (a trip to a waypoint or a
    /// friend) where the world lets them teleport, at most once a while in
    /// survival, and otherwise no faster than they can walk, run, swim or fly.
    fn may_move(&mut self, pid: u32, to: Vec3, jumped: bool, riding: bool, survival: bool) -> bool {
        let Role::Host(h) = &mut self.role else { return true };
        let now = h.now;
        let p2p = h.p2p.as_ref().map(|p| p.rules.teleport);
        let teleport_here = h.rules.teleport;
        let Some(p) = h.players.get_mut(&pid).filter(|p| p.welcomed) else { return false };
        if !to.is_finite() {
            return false;
        }
        let op = p.powers();
        let (across, up, then) = &mut p.stride;
        let dt = (now - *then).clamp(0.0, 5.0) as f32;
        *then = now;
        let (fast, rise) = if survival { (SURVIVAL_STRIDE, SURVIVAL_UP) } else { (CREATIVE_STRIDE, CREATIVE_STRIDE) };
        // a game's own moves: quicker, higher, or flying
        let m = &p.moves;
        let (fast, rise) = (fast * m.speed.max(1.0), rise * m.jump.max(1.0) * m.jumps as f32);
        let (fast, rise) = if m.fly { (fast.max(CREATIVE_STRIDE * m.speed.max(1.0)), rise.max(CREATIVE_STRIDE)) } else { (fast, rise) };
        *across = (*across + dt * fast).min(STRIDE_AHEAD * m.speed.max(1.0));
        *up = (*up + dt * rise).min(UP_AHEAD * m.jump.max(1.0) * m.jumps as f32);
        if now < p.free_until || riding {
            return true;
        }
        let teleport = op || if p.link.is_some() { p2p.unwrap_or(teleport_here) } else { teleport_here };
        if jumped && teleport && (!survival || op || now - p.jumped_at >= SURVIVAL_JUMPS) {
            p.jumped_at = now;
            return true;
        }
        let d = to - p.pos;
        let flat = Vec2::new(d.x, d.z).length();
        let rose = d.y.max(0.0);
        if flat > *across || rose > *up {
            return false;
        }
        *across -= flat;
        *up -= rose;
        true
    }

    /// Whether an AI player may make this change: it takes down only the
    /// land's own blocks that nobody placed, or what it placed itself, and
    /// puts nothing where it would bury or wall in what people built.
    /// Other players aren't asked.
    pub fn ai_may_change(&self, pid: u32, at: IVec3, old: crate::blocks::BlockId, new: crate::blocks::BlockId) -> bool {
        let Role::Host(h) = &self.role else { return true };
        if !h.players.get(&pid).is_some_and(|p| p.ai) || old == new {
            return true;
        }
        if h.ai_held {
            return false;
        }
        use crate::blocks::{block, is_water, AIR};
        if old != AIR && !is_water(old) {
            let mine = h.ai_built.contains(&at);
            let land = !h.human_built.contains(&at) && crate::ai::natural_name(block(old).name);
            if !mine && !land {
                return false;
            }
        }
        true
    }

    /// Remember who put a block down, for `ai_may_change`.
    pub fn note_built(&mut self, pid: u32, at: IVec3, new: crate::blocks::BlockId) {
        let Role::Host(h) = &mut self.role else { return };
        let ai = h.players.get(&pid).is_some_and(|p| p.ai);
        if new == crate::blocks::AIR {
            h.ai_built.remove(&at);
            h.human_built.remove(&at);
        } else if ai {
            if h.ai_built.len() < 200_000 {
                h.ai_built.insert(at);
            }
        } else if h.human_built.len() < 400_000 {
            h.human_built.insert(at);
        }
    }

    /// Whether a guest's change to one block stands: within reach of where
    /// the host last heard they were, at most so many a second, and in
    /// survival only what the world's rules let their hands break, no faster
    /// than they dig. The host's own player and solo play aren't asked.
    pub fn may_change(&mut self, pid: u32, at: IVec3, old: crate::blocks::BlockId, new: crate::blocks::BlockId, survival: bool, now: f64, scripts: &crate::script::Scripts) -> bool {
        let Role::Host(h) = &mut self.role else { return true };
        let Some(p) = h.players.get_mut(&pid).filter(|p| p.welcomed) else { return false };
        if (at.as_vec3() + Vec3::splat(0.5)).distance(p.pos + Vec3::Y * 1.6) > BUILD_REACH {
            return false;
        }
        let (left, then) = &mut p.changes_left;
        *left = (*left + (now - *then) as f32 * CHANGES_A_SECOND).min(CHANGES_AT_ONCE);
        *then = now;
        if *left < 1.0 {
            return false;
        }
        *left -= 1.0;
        let breaking = old != crate::blocks::AIR && !crate::blocks::is_water(old) && (new == crate::blocks::AIR || crate::blocks::is_water(new));
        if !survival || !breaking {
            return true;
        }
        let Some(takes) = scripts.dig_seconds(pid, old) else { return false };
        let (ahead, then) = &mut p.dig;
        // (a block that takes longer than the usual credit to break still can be, by waiting for it)
        *ahead = (*ahead + (now - *then) as f32 * DIG_SLACK).min(DIG_AHEAD.max(takes));
        *then = now;
        if *ahead < takes {
            return false;
        }
        *ahead -= takes;
        true
    }

    /// Says on stderr why the host refused a guest's block change (the server's log).
    pub fn why_refused(&self, pid: u32, at: IVec3, old: crate::blocks::BlockId, survival: bool, scripts: &crate::script::Scripts) {
        let Role::Host(h) = &self.role else { return };
        let Some(p) = h.players.get(&pid) else { return };
        let d = (at.as_vec3() + Vec3::splat(0.5)).distance(p.pos + Vec3::Y * 1.6);
        eprintln!(
            "potluck: refused {} at {at} for {}: {d:.1} away (reach {BUILD_REACH}), survival {survival}, changes left {:.1}, dig ahead {:.2}, dig time {:?}",
            crate::blocks::block(old).name,
            p.name,
            p.changes_left.0,
            p.dig.0,
            scripts.dig_seconds(pid, old)
        );
    }

    /// Whether a guest here may bring a creation, which runs for everyone:
    /// ops always may, others as the rules they came in by say.
    pub fn may_bring(&self, pid: u32) -> bool {
        let Role::Host(h) = &self.role else { return false };
        let Some(p) = h.players.get(&pid).filter(|p| p.welcomed) else { return false };
        if p.powers() {
            return true;
        }
        let rules = match (&p.link, &h.p2p) {
            (Some(_), Some(p2p)) => &p2p.rules,
            _ => &h.rules,
        };
        // an all-ages world runs only what its host chose from the market
        !rules.all_ages && rules.may_bring(p.handle.as_deref())
    }

    /// A world hosted from a game plays by its host: everyone is kept in the
    /// host's mode (but those an op set otherwise), and guests bring
    /// creations only when the world lets them.
    pub fn follow_host(&mut self, survival: bool, guests_bring: bool) {
        use crate::hosting::{Bring, Mode};
        let Role::Host(h) = &mut self.role else { return };
        let mode = if survival { Mode::Survival } else { Mode::Creative };
        let bring = if guests_bring { Bring::Anyone } else { Bring::Nobody };
        let was = h.rules.mode.kept();
        for r in std::iter::once(&mut h.rules).chain(h.p2p.as_mut().map(|p| &mut p.rules)) {
            r.bring = bring;
            r.mode = mode;
        }
        if was != mode.kept() {
            for p in h.players.values_mut().filter(|p| p.welcomed && p.kept == was) {
                p.kept = mode.kept();
                if let Some(o) = &p.out {
                    let _ = o.send(frame_msg(&Msg::Powers { op: p.powers(), kept: p.kept }));
                }
            }
        }
    }

    /// The mode the world keeps a player here in, if it does (the host).
    pub fn kept_of(&self, pid: u32) -> Option<bool> {
        match &self.role {
            Role::Host(h) => h.players.get(&pid).and_then(|p| p.kept),
            _ => None,
        }
    }

    /// Makes a player here an op, or not, and keeps them in a mode (the
    /// host), telling their game.
    /// Whether `pos` is where a mini game lets this player be (always, with
    /// no `arena.confine`).
    pub fn inside_confine(&self, pid: u32, pos: Vec3) -> bool {
        match self.confine_of(pid) {
            Some((lo, hi)) => pos.cmpge(lo).all() && pos.cmple(hi).all(),
            None => true,
        }
    }

    /// The box a mini game keeps a player in, if it does.
    pub fn confine_of(&self, pid: u32) -> Option<(Vec3, Vec3)> {
        match &self.role {
            Role::Host(h) if pid != self.my_id => h.players.get(&pid).and_then(|p| p.confine),
            Role::Client(_) => None,
            _ => self.own_confine,
        }
    }

    /// Sets or clears a player's `arena.confine` box.
    pub fn set_confine(&mut self, pid: u32, to: Option<(Vec3, Vec3)>) {
        if pid == self.my_id && !matches!(self.role, Role::Client(_)) {
            self.own_confine = to;
        }
        if let Role::Host(h) = &mut self.role {
            if let Some(p) = h.players.get_mut(&pid) {
                p.confine = to;
            }
        }
    }

    /// Whether a mini game has this game's player watching.
    pub fn watching(&self) -> bool {
        match &self.role {
            Role::Client(c) => c.watch,
            _ => self.own_arena.1,
        }
    }

    /// Takes what mini games said since last time about players' modes
    /// (`arena.mode`) and where they may be (`arena.confine`).
    pub fn hear_arenas(&mut self, scripts: &Scripts) {
        let (modes, confines) = {
            let mut sh = scripts.shared.lock().unwrap();
            (std::mem::take(&mut sh.arena_modes), std::mem::take(&mut sh.arena_confines))
        };
        for (pid, kept, watch) in modes {
            self.set_arena_mode(pid, kept, watch);
        }
        for (pid, to) in confines {
            self.set_confine(pid, to);
        }
    }

    /// What a mini game says about a player's mode (`arena.mode`): the mode
    /// it keeps them in (None gives them back to the world's), and whether
    /// they only watch.
    pub fn set_arena_mode(&mut self, pid: u32, kept: Option<bool>, watch: bool) {
        // the player at this game's own keyboard, hosting or alone
        if pid == self.my_id && !matches!(self.role, Role::Client(_)) {
            self.own_arena = (kept, watch);
            return;
        }
        if let Role::Host(h) = &mut self.role {
            let world = h.rules.mode.kept();
            if let Some(p) = h.players.get_mut(&pid).filter(|p| p.welcomed) {
                let kept = kept.or(world);
                let Some(o) = &p.out else { return };
                if p.kept != kept {
                    p.kept = kept;
                    let _ = o.send(frame_msg(&Msg::Powers { op: p.powers(), kept }));
                }
                if p.watch != watch {
                    p.watch = watch;
                    let _ = o.send(frame_msg(&Msg::Watch { on: watch }));
                }
            }
        }
    }

    pub fn set_powers(&mut self, pid: u32, op: bool, kept: Option<bool>) {
        if let Role::Host(h) = &mut self.role {
            if let Some(p) = h.players.get_mut(&pid).filter(|p| p.welcomed) {
                (p.op, p.kept) = (op, kept);
                if let Some(o) = &p.out {
                    let _ = o.send(frame_msg(&Msg::Powers { op: p.powers(), kept }));
                }
            }
        }
    }

    /// Takes a pass a player here sent as the market's word that they're a
    /// Potluck developer. One that doesn't say so ends their powers. Returns
    /// why it couldn't be read.
    fn vouch_for(&mut self, pid: u32, pass: &str) -> Option<&'static str> {
        let Role::Host(h) = &mut self.role else { return None };
        let p = h.players.get_mut(&pid).filter(|p| p.welcomed && !p.ai)?;
        let rules = match (&p.link, &h.p2p) {
            (Some(_), Some(p2p)) => &p2p.rules,
            _ => &h.rules,
        };
        let said = if pass.len() < 2048 { rules.vouches(pass, p.handle.as_deref()) } else { Err("that isn't a pass") };
        p.vouched = (said == Ok(true)).then(Instant::now);
        said.err()
    }

    /// Whether the market said not long ago that a player here is a Potluck
    /// developer.
    pub fn vouched(&self, pid: u32) -> bool {
        matches!(&self.role, Role::Host(h) if h.players.get(&pid).is_some_and(|p| p.vouched.is_some_and(|t| t.elapsed() < VOUCHED_FOR)))
    }

    /// Takes what the market has said since of who made what runs here, and
    /// tells their games when it's changed. It says so for whoever runs the
    /// world too, once a visit: nobody has commands there unknown to them.
    pub fn tell_makers(&mut self, lib: &Library) -> Vec<String> {
        let on = self.cheats && self.makers;
        let mut news = vec![];
        let Role::Host(h) = &mut self.role else { return news };
        let HostNet { asking, players, .. } = h;
        asking.retain_mut(|(id, visit, said)| {
            let said = said.get_mut().unwrap().try_recv();
            if let (Ok(codes), Some(p)) = (&said, players.get_mut(id).filter(|p| p.visit == *visit)) {
                p.makes = codes.clone();
            }
            matches!(said, Err(std::sync::mpsc::TryRecvError::Empty))
        });
        for p in players.values_mut().filter(|p| !p.makes.is_empty()) {
            let now = if on { made_here(&p.makes, lib) } else { vec![] };
            if now != p.told_makes {
                p.told_makes = now.clone();
                if !(now.is_empty() || p.op || std::mem::replace(&mut p.makes_known, true)) {
                    let short = |s: &str| s.chars().take(40).collect::<String>();
                    let mut what: Vec<String> = now.iter().filter_map(|id| lib.list.get(id)).map(|c| short(&c.manifest.name)).collect();
                    let more = what.len().saturating_sub(2);
                    what.truncate(2);
                    news.push(format!("{} made {}{}, which runs here, and has commands for it.", short(&p.name), what.join(" and "), if more > 0 { format!(" and {more} more") } else { String::new() }));
                }
                if let Some(o) = &p.out {
                    let _ = o.send(frame_msg(&Msg::Do(crate::commands::Do::Makes(now))));
                }
            }
        }
        for line in &news {
            players.values().filter(|p| p.op).filter_map(|p| p.out.as_ref()).for_each(|o| {
                let _ = o.send(frame_msg(&Msg::Toast(line.clone())));
            });
        }
        news
    }

    /// The creations running here that a guest made, by id, where this
    /// world lets makers have commands for them.
    pub fn makes(&self, pid: u32, lib: &Library) -> Vec<String> {
        match &self.role {
            Role::Host(h) if self.cheats && self.makers => h.players.get(&pid).map_or(vec![], |p| made_here(&p.makes, lib)),
            _ => vec![],
        }
    }

    /// A Potluck developer's powers begin or end, and their game hears it.
    pub fn set_staff(&mut self, pid: u32, on: bool) {
        let Role::Host(h) = &mut self.role else { return };
        let Some(p) = h.players.get_mut(&pid).filter(|p| p.welcomed) else { return };
        p.staff = on.then(|| Instant::now() + STAFF_FOR);
        if let Some(o) = &p.out {
            let _ = o.send(frame_msg(&Msg::Powers { op: p.powers(), kept: p.kept }));
            let _ = o.send(frame_msg(&Msg::Do(crate::commands::Do::Staff(on))));
        }
    }

    /// Ends the powers that ran out, or that the market hasn't stood by.
    pub fn end_staff(&mut self) {
        let Role::Host(h) = &self.role else { return };
        let now = Instant::now();
        let over: Vec<u32> = h.players.values().filter(|p| p.staff.is_some_and(|t| t <= now) || p.staff.is_some() && !self.vouched(p.id)).map(|p| p.id).collect();
        for pid in over {
            self.set_staff(pid, false);
        }
    }

    /// Tells the host who this player is, by the market (a guest).
    pub fn vouch(&self, pass: String) {
        self.send_host(&Msg::Vouch { pass });
    }

    /// The world this game is in, as the market writes it on a pass for it.
    pub fn pass_for(&self) -> Option<&str> {
        match &self.role {
            Role::Client(c) if c.welcomed => Some(&c.pass_for),
            _ => None,
        }
    }

    /// An op's `/ai pause|resume|stop`: pause keeps AI players here but stops
    /// their building, breaking and chat; stop sends them away and refuses AI
    /// players until `resume`; resume undoes both. Returns what to tell the op.
    pub fn ai_control(&mut self, how: &str) -> String {
        let Role::Host(h) = &mut self.role else { return "Only the host can do that.".into() };
        match how {
            "pause" => {
                h.ai_held = true;
                "AI players are paused: they stay, but don't build, break or chat. /ai resume lets them go on.".into()
            }
            "resume" => {
                h.ai_held = false;
                h.ai_paused_until = 0.0;
                "AI players may play again.".into()
            }
            _ => {
                h.ai_held = false;
                h.ai_paused_until = h.now + 1.0e9;
                let mut n = 0;
                for p in h.players.values().filter(|p| p.ai) {
                    if let Some(o) = &p.out {
                        let _ = o.send(frame_msg(&Msg::Refused("An op stopped the AI players. /ai resume lets them back.".into())));
                        n += 1;
                    }
                }
                format!("AI players stopped ({n} sent away). /ai resume lets them back.")
            }
        }
    }

    /// The worlds this world's portals go to, if it's one of a server of
    /// many: the list, whether this is the Lobby, and whether there's a way back.
    pub fn portals(&self) -> Option<&(Vec<crate::portals::View>, bool, bool)> {
        match &self.role {
            Role::Client(c) => c.portals.as_ref().filter(|p| !p.0.is_empty()),
            _ => None,
        }
    }

    pub fn tell(&self, pid: u32, text: &str) {
        if let Role::Host(h) = &self.role {
            if let Some(o) = h.players.get(&pid).and_then(|p| p.out.as_ref()) {
                let _ = o.send(frame_msg(&Msg::Toast(text.to_string())));
            }
        }
    }

    /// Bytes sent to players in the last whole second.
    pub fn bytes_per_second(&self) -> usize {
        match &self.role {
            Role::Host(h) => h.sent.1,
            _ => 0,
        }
    }
}

fn near(a: Vec3, b: [f32; 3]) -> bool {
    let (dx, dz) = (a.x - b[0], a.z - b[2]);
    dx * dx + dz * dz <= NEAR * NEAR
}

/// What one player needs to hear: players and creatures near them that
/// changed since they were last told, those gone from view, the look of
/// any creature they haven't seen in its current look, and what they wear
/// (`wear`) when it changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn news_for(me: u32, at: Vec3, wear: [Thing; 5], seen: &mut Seen, everyone: &[PlayerSnap], bodies: &[BodySnap], herd: &Herd) -> Vec<Msg> {
    seen.tick = seen.tick.wrapping_add(1);
    let turn = seen.tick;
    // far things move on a quarter of the sends, spread over them
    let later = |id: u64, pos: [f32; 3]| {
        let (dx, dz) = (at.x - pos[0], at.z - pos[2]);
        dx * dx + dz * dz > CLOSE * CLOSE && (turn as u64 + id) % 4 != 0
    };
    let mut out = vec![];
    let mut list = vec![];
    let mut here = std::collections::HashSet::new();
    for p in everyone.iter().filter(|p| p.id != me && near(at, p.pos)) {
        here.insert(p.id);
        let old = seen.players.get(&p.id);
        if old.is_some() && later(p.id as u64, p.pos) {
            continue;
        }
        if old.is_none_or(|old| moved(old.pos, p.pos) || (old.yaw - p.yaw).abs() > 0.01 || old.name != p.name || old.held != p.held || old.worn != p.worn || old.skin != p.skin || old.swings != p.swings || old.sneak != p.sneak || old.pieces != p.pieces || old.tag != p.tag || old.team != p.team) {
            let mut snap = p.clone();
            if let Some(o) = old {
                // only what changed goes again
                if o.name == p.name {
                    snap.name.clear();
                }
                if o.skin == p.skin {
                    snap.skin = None;
                }
                if o.held == p.held {
                    snap.held = None;
                }
                if o.worn == p.worn {
                    snap.worn = None;
                }
                if o.swings == p.swings {
                    snap.swings = None;
                }
                if o.sneak == p.sneak {
                    snap.sneak = None;
                }
                if o.pieces == p.pieces {
                    snap.pieces = None;
                }
                if o.tag == p.tag {
                    snap.tag = None;
                }
                if o.team == p.team {
                    snap.team = None;
                }
            }
            seen.players.insert(p.id, p.clone());
            list.push(snap);
        }
    }
    let gone: Vec<u32> = seen.players.keys().filter(|id| !here.contains(id)).copied().collect();
    for id in &gone {
        seen.players.remove(id);
    }
    let wear = (seen.wear != wear).then(|| {
        seen.wear = wear;
        wear
    });
    if !list.is_empty() || !gone.is_empty() || wear.is_some() {
        out.push(Msg::People { list, gone, wear });
    }
    let mut list = vec![];
    let mut looks = vec![];
    let mut here = std::collections::HashSet::new();
    for b in bodies.iter().filter(|b| near(at, b.pos)) {
        here.insert(b.id);
        let known = seen.bodies.get(&b.id).is_some_and(|o| o.rev == b.rev && o.rider == b.rider && o.says == b.says && o.act == b.act);
        if known && later(b.id, b.pos) {
            continue;
        }
        if seen.revs.get(&b.id) != Some(&b.rev) {
            if let Some(body) = herd.bodies.get(&b.id) {
                looks.push(look_of(body));
            }
            seen.revs.insert(b.id, b.rev);
        }
        let old = seen.bodies.get(&b.id);
        let changed = old.is_none_or(|old| moved(old.pos, b.pos) || (old.yaw - b.yaw).abs() > 0.01 || old.rider != b.rider || old.says != b.says || old.act != b.act || old.rev != b.rev);
        if changed {
            let mut snap = b.clone();
            if old.is_some_and(|o| o.kind == b.kind) {
                // what it is only changes when it becomes another kind
                snap.creation.clear();
                snap.kind.clear();
            }
            seen.bodies.insert(b.id, b.clone());
            list.push(snap);
        }
    }
    let gone: Vec<u64> = seen.bodies.keys().filter(|id| !here.contains(id)).copied().collect();
    for id in &gone {
        seen.bodies.remove(id);
        seen.revs.remove(id);
    }
    // the look first, so a new creature is never drawn as a blank
    if !looks.is_empty() {
        out.push(Msg::Looks(looks));
    }
    if !list.is_empty() || !gone.is_empty() {
        out.push(Msg::Bodies { list, gone });
    }
    out
}

fn moved(a: [f32; 3], b: [f32; 3]) -> bool {
    (a[0] - b[0]).abs() > 0.01 || (a[1] - b[1]).abs() > 0.01 || (a[2] - b[2]).abs() > 0.01
}

#[allow(clippy::too_many_arguments)]
pub fn client_net(
    mut commands: Commands,
    time: Res<Time>,
    mut net: ResMut<Net>,
    mut voxels: ResMut<Voxels>,
    mut herd: ResMut<Herd>,
    mut lib: ResMut<Library>,
    mut scripts: ResMut<Scripts>,
    mut actions: ResMut<Actions>,
    mut toasts: ResMut<Toasts>,
    mut me: ResMut<Me>,
    mut clock: ResMut<Clock>,
    mut chunks: ResMut<ChunkEntities>,
    mut focus: ResMut<Focus>,
    mut info: ResMut<WorldInfo>,
    mut acts: ResMut<crate::ui::Acts>,
    (mut heard, mut shots, mut weather, mut thunder, settings): (ResMut<crate::sound::Heard>, ResMut<crate::shots::Shots>, ResMut<crate::sky::Weather>, ResMut<crate::sky::Thunder>, Option<Res<Settings>>),
) {
    let Role::Client(_) = &net.role else { return };
    // a younger player stays only where every creation is checked for all
    // ages, unless a parent said otherwise
    let careful = settings.as_ref().is_some_and(|s| s.young && !s.unchecked);
    let events: Vec<Event> = match &net.role {
        Role::Client(c) => c.events.lock().unwrap().try_iter().filter_map(decode).collect(),
        _ => vec![],
    };
    for ev in events {
        match ev {
            Event::Link(_, link) => {
                if let Role::Client(c) = &mut net.role {
                    c.link = Some(link);
                }
            }
            Event::Gone(_) => {
                let (welcomed, addr) = match &net.role {
                    Role::Client(c) => (c.welcomed, c.shown.clone()),
                    _ => (false, String::new()),
                };
                if welcomed {
                    toasts.push("Lost the connection to the world.");
                    acts.0.push(crate::ui::Act::Leave);
                } else {
                    let p2p = matches!(&net.role, Role::Client(c) if c.p2p);
                    focus.status = if p2p {
                        format!("Couldn't join {addr}: nobody answered. Is the host still playing in it? Ask them to keep it open, then try again.")
                    } else {
                        format!("Couldn't join {addr}: nobody answered.")
                    };
                    toasts.push(focus.status.clone());
                    net.leave();
                }
                return;
            }
            Event::World(_, bytes) => {
                if let Some(v) = crate::underground::with_ores(voxels.ores, || Voxels::decode(voxels.seed, &bytes)) {
                    *voxels = v;
                    for (_, slots) in chunks.map.drain() {
                        for e in slots.into_iter().flatten() {
                            commands.entity(e).despawn();
                        }
                    }
                    for (_, tags) in chunks.tagged.drain() {
                        for e in tags {
                            commands.entity(e).despawn();
                        }
                    }
                    chunks.meshed = 0;
                    chunks.sizes.clear();
                    me.respawn(&voxels, None);
                    info.in_world = true;
                    focus.go(Screen::Playing);
                }
            }
            Event::Joined(..) => {}
            Event::Msg(_, m) => match m {
                Msg::Made(list) => crate::made::adopt(&list),
                Msg::MadeItems(list) => crate::made::items::adopt(&list),
                Msg::Recipes(book) => crate::recipes::adopt(&book),
                Msg::GoalBook(book) => crate::goals::adopt(&book),
                Msg::Done(list) => me.done = Some(list.into_iter().take(4096).collect()),
                Msg::Welcome { id, seed, time, host, teleport, chat, screens, ores } => {
                    net.my_id = id;
                    net.pals = Default::default();
                    voxels.seed = seed;
                    // a listed server tells guests only of the ores they can see
                    voxels.ores = if ores { Some(0) } else { None };
                    clock.time = time;
                    herd.bodies.clear();
                    // nothing lying or falling where we were comes along, and
                    // from here this game only copies the host's: left as a
                    // host's, dropped things and felled trees hung in the air
                    *shots = Default::default();
                    // nor does what we carried there: the host says what's
                    // carried here (`Msg::Carry`)
                    me.pockets = crate::items::Slots::starting(crate::blocks::STARTER_HOTBAR);
                    me.cursor = None;
                    me.fetching = None;
                    lib.running.clear();
                    lib.world += 1;
                    // the host's changes to what you carry count from nothing here
                    me.pockets_seen = 0;
                    scripts.vms.clear();
                    me.rules = Default::default();
                    // a bed is in a world: this one's beds are yet to be found
                    me.bed = None;
                    me.wake = None;
                    // nor are the old world's lines and panel
                    me.pieces.clear();
                    me.panel = None;
                    // nor the buttons a creation there had claimed, or what it had us carry
                    me.focus = None;
                    net.carried.clear();
                    // the host's sky comes next, taken at once
                    weather.fresh = true;
                    weather.strikes.clear();
                    net.sent_on = 0;
                    if let Role::Client(c) = &mut net.role {
                        c.welcomed = true;
                        c.welcomed_at = Some(crate::time::Instant::now());
                        c.host_name = host.clone();
                        (c.teleport, c.chat, c.screens) = (teleport, chat, screens);
                        c.lines.clear();
                    }
                    toasts.push(format!("Welcome to {host}"));
                }
                Msg::Refused(why) => {
                    focus.status = why.clone();
                    net.sent_on = 0;
                    // on the way from one world to another there's no going back into the first
                    if info.in_world {
                        toasts.push(why);
                        acts.0.push(crate::ui::Act::Leave);
                    } else {
                        net.leave();
                    }
                    return;
                }
                Msg::Creation(p) => {
                    let host = match &net.role { Role::Client(c) => c.host_name.clone(), _ => String::new() };
                    let pid = p.id.clone();
                    // my own creation coming back keeps its folder
                    let mine = lib.list.get(&pid).map(|c| c.origin == Origin::Mine).unwrap_or(false);
                    if mine {
                        if let Some(c) = lib.list.get_mut(&pid) {
                            c.knobs = p.knobs.iter().filter_map(|(k, v)| Some((k.clone(), crate::creations::knob_from_json(v)?))).collect();
                        }
                        if !lib.running.contains(&pid) {
                            lib.running.push(pid);
                        }
                    } else if careful && !p.all_ages {
                        focus.status = format!("This world runs {}, which hasn't been checked for all ages yet. A parent can allow worlds like this in Family.", p.manifest.name);
                        net.leave();
                        return;
                    } else if let Ok(c) = Creation::from_payload(p, Origin::Friend(host)) {
                        let id = c.id.clone();
                        lib.list.insert(id.clone(), c);
                        if !lib.running.contains(&id) {
                            lib.running.push(id);
                        }
                    }
                }
                Msg::Base { id, knobs } => {
                    // my own creation of that name stays mine, as with `Creation`
                    let mine = lib.list.get(&id).is_some_and(|c| c.origin == Origin::Mine);
                    if !mine && !lib.list.get(&id).is_some_and(|c| c.origin == Origin::Base) {
                        match crate::creations::base_creation(&id) {
                            Some(c) => {
                                lib.list.insert(id.clone(), c);
                            }
                            None => warn!("the host runs a base creation this game hasn't got: {id}"),
                        }
                    }
                    if let Some(c) = lib.list.get_mut(&id).filter(|_| !mine) {
                        c.knobs = knobs.iter().filter_map(|(k, v)| Some((k.clone(), crate::creations::knob_from_json(v)?))).collect();
                    }
                    if lib.list.contains_key(&id) && !lib.running.contains(&id) {
                        lib.running.push(id);
                    }
                }
                Msg::Stop(id) => lib.running.retain(|r| *r != id),
                Msg::Blocks(list) => {
                    // what others built and broke (my own come back unchanged)
                    let few = list.len() <= 8;
                    for (x, y, z, b) in list {
                        let p = IVec3::new(x, y, z);
                        // ores a listed server shows as they come into view make no sound
                        if few && !crate::underground::is_ore(b) {
                            block_sound(&mut heard, p, voxels.at(p), b);
                        }
                        voxels.apply(p, b);
                    }
                }
                Msg::Notes(list) => {
                    for (p, n) in list {
                        voxels.set_note(IVec3::from_array(p), n.unwrap_or_default());
                    }
                }
                Msg::Lids(list) => {
                    for (p, up) in list {
                        voxels.set_lid(IVec3::from_array(p), up, false);
                    }
                }
                Msg::Holos(h) => {
                    voxels.set_holos(h);
                    voxels.holos_sent = voxels.holos_rev;
                }
                Msg::People { list, gone, wear } => {
                    let my = net.my_id;
                    if let Some(w) = wear {
                        net.worn = w;
                    }
                    if let Role::Client(c) = &mut net.role {
                        for id in gone {
                            c.players.remove(&id);
                        }
                        for p in list.into_iter().filter(|p| p.id != my) {
                            let r = c.players.entry(p.id).or_insert_with(|| Remote { welcomed: true, ..remote(p.id, String::new(), None) });
                            if !p.name.is_empty() {
                                r.name = p.name;
                            }
                            r.pos = Vec3::from_array(p.pos);
                            r.yaw = p.yaw;
                            if let Some(h) = p.held {
                                r.held = h;
                            }
                            if let Some(w) = p.worn {
                                r.worn = w;
                            }
                            if p.skin.is_some() {
                                r.skin = p.skin;
                            }
                            if let Some(n) = p.swings {
                                r.swings = n;
                            }
                            if let Some(t) = p.team {
                                r.team = t;
                            }
                            if let Some(c) = p.sneak {
                                r.sneak = c;
                            }
                            if let Some(ids) = p.pieces {
                                r.pieces = ids.into_iter().filter(|i| crate::pieces::is_id(i)).take(MAX_WORN).collect();
                            }
                            if let Some(t) = p.tag {
                                r.tag = tidy_tag(&t);
                            }
                        }
                    }
                }
                Msg::PieceFile { id, file } => {
                    if let Role::Client(c) = &net.role {
                        if c.welcomed {
                            crate::pieces::relay_put(&id, &file);
                        }
                    }
                }
                Msg::Roster(all) => {
                    if let Role::Client(c) = &mut net.role {
                        c.roster = all;
                    }
                }
                Msg::Chat(lines) => {
                    if let Role::Client(c) = &mut net.role {
                        c.lines.extend(lines);
                        let n = c.lines.len();
                        if n > 200 {
                            c.lines.drain(..n - 200);
                        }
                    }
                }
                Msg::Found { name, at, exact, by } => {
                    if let Role::Client(c) = &mut net.role {
                        c.found.truncate(4);
                        c.found.push(crate::commands::Going { name, at: Vec3::from_array(at), exact, by });
                    }
                }
                Msg::Near { salt, here } => {
                    net.pals.salt = salt;
                    net.pals.near = here.into_iter().take(crate::pals::MOST).collect();
                }
                Msg::Do(what) => {
                    if let Role::Client(c) = &mut net.role {
                        c.doing.truncate(15);
                        c.doing.push(what);
                    }
                }
                Msg::Watch { on } => {
                    if let Role::Client(c) = &mut net.role {
                        c.watch = on;
                    }
                }
                Msg::Powers { op, kept } => {
                    if let Role::Client(c) = &mut net.role {
                        if op != c.op {
                            toasts.push(if op { "You're an op here: /help lists what ops can do." } else { "You're not an op here any more." });
                        }
                        (c.op, c.kept) = (op, kept);
                    }
                }
                Msg::Portals { list, lobby, back, map } => {
                    if let Role::Client(c) = &mut net.role {
                        c.no_map = !map;
                        c.portals = Some((list, lobby, back));
                    }
                }
                Msg::Fly { allowed } => {
                    if let Role::Client(c) = &mut net.role {
                        c.fly = allowed;
                    }
                }
                Msg::Go { address, note, world, ticket } => {
                    net.sent_on += 1;
                    if net.sent_on > SENT_ON_MOST {
                        net.sent_on = 0;
                        focus.status = "That server kept sending you round in circles, so you're back here. Whoever runs it needs to look at its addresses.".into();
                        toasts.push(focus.status.clone());
                        if info.in_world {
                            acts.0.push(crate::ui::Act::Leave);
                        } else {
                            net.leave();
                        }
                        return;
                    }
                    if !note.is_empty() {
                        toasts.push(note);
                    }
                    let mut address = address;
                    let on_the_way = matches!(&net.role, Role::Client(c) if !c.welcomed) || bound_for(&net.went, &world);
                    if let Role::Client(c) = &mut net.role {
                        // leaving on purpose isn't losing the connection
                        c.welcomed = false;
                        address = crate::portals::resolve(&c.addr, &address);
                    }
                    // whoever leads a party takes it along through a portal
                    // (`party::tick`); a server only showing the way to where
                    // the party's going already finds each of them their seat
                    if net.leads && !on_the_way {
                        net.led = Some((address, world, ticket));
                        return;
                    }
                    net.going = (!world.is_empty() || ticket.is_some()).then_some((world, ticket));
                    net.shown = net.leads.then(|| address.clone());
                    acts.0.push(crate::ui::Act::JoinAddress(address));
                    return;
                }
                Msg::Looks(list) => {
                    for l in list {
                        let b = herd.bodies.entry(l.id).or_insert_with(|| blank_body(l.id));
                        b.parts = l.parts;
                        b.rev = l.rev;
                        b.half = Vec3::from_array(l.half);
                        b.seat = l.seat;
                        b.rideable = l.rideable;
                        b.speed = if l.speed.is_finite() { l.speed.max(0.0) } else { 0.0 };
                        b.flies = l.flies;
                        b.clip = l.clip;
                        b.hitch_front = l.hitch.0.filter(|v| v.is_finite());
                        b.hitch_back = l.hitch.1.filter(|v| v.is_finite());
                    }
                }
                Msg::Bodies { list, gone } => {
                    for id in gone {
                        herd.bodies.remove(&id);
                    }
                    for s in list {
                        let b = herd.bodies.entry(s.id).or_insert_with(|| blank_body(s.id));
                        if !s.creation.is_empty() {
                            b.creation = s.creation;
                            b.kind = s.kind;
                        }
                        b.pos = Vec3::from_array(s.pos);
                        b.yaw = s.yaw;
                        b.phase = s.phase;
                        b.rider = s.rider;
                        b.hitch = s.hitch.map(|(to, slack, rigid)| crate::creatures::Hitch { to, slack: if slack.is_finite() { slack.clamp(0.0, crate::creatures::MAX_SLACK) } else { 0.0 }, rigid });
                        b.says = s.says.map(|t| (t, 1.0));
                        b.act = s.act.map(|(name, n, secs, at)| crate::creatures::Act { name, n, secs, left: secs, at: at.map(Vec3::from_array) });
                    }
                }
                Msg::Thrown(v) => throw(&mut me, Vec3::from_array(v)),
                Msg::Toast(t) => toasts.push(t),
                Msg::Time(t) if t.is_finite() => clock.time = t.rem_euclid(1.0),
                Msg::Time(_) => {}
                Msg::Morning(t) => {
                    clock.time = t;
                    me.woke = true;
                }
                Msg::Focus(c) => me.focus = c,
                Msg::Piece { creation, id, piece } => me.show(crate::script::UiChange::Piece { creation, id, piece }),
                Msg::Panel(p) => me.show(crate::script::UiChange::Panel(p)),
                Msg::Sound(p) => heard.0.push(p),
                Msg::Shot { id, look, at, vel, drop } => {
                    let (pos, vel) = (Vec3::from_array(at), Vec3::from_array(vel));
                    if pos.is_finite() && vel.is_finite() && drop.is_finite() {
                        shots.add(crate::shots::Flying { id, look, pos, vel, drop: drop.clamp(0.0, 2.0), age: 0.0, stuck: false });
                    }
                }
                Msg::ShotGone(id) => shots.gone(id),
                Msg::Loose {
                    id,
                    thing,
                    count,
                    at,
                    vel,
                } => {
                    let (pos, vel) = (Vec3::from_array(at), Vec3::from_array(vel));
                    if pos.is_finite() && vel.is_finite() && count > 0 {
                        shots.loot.add(crate::loot::Loose::fresh(id, thing, count, pos, vel, 0.0));
                    }
                }
                Msg::LooseCount(id, n) => shots.loot.set_count(id, n),
                Msg::LooseGone(id) => shots.loot.gone(id),
                Msg::Trunk { id, pivot, dir, cells } => {
                    let (pivot, dir) = (Vec3::from_array(pivot), Vec3::from_array(dir));
                    if pivot.is_finite() && dir.is_finite() && !cells.is_empty() && cells.len() <= crate::trunk::MOST_CELLS {
                        let cells = cells.into_iter().map(|(c, b)| (IVec3::from_array(c), b)).collect();
                        shots.trunks.add(crate::trunk::Trunk::new(id, pivot, dir, cells, 0.0));
                    }
                }
                Msg::TrunkDown(id) => shots.trunks.gone(id),
                Msg::Sky(sky) => weather.take(sky),
                Msg::Strike(at) => crate::sky::strike(&mut weather, &mut thunder, Vec3::from_array(at), Some(me.pos)),
                Msg::Net(n) => me.notes.push(n),
                Msg::Shop(t) => me.shop.push(t),
                Msg::Pockets { seq, changes } => {
                    me.change_pockets(&changes);
                    me.pockets_seen = seq;
                }
                Msg::Down => me.health = 0.0,
                Msg::Back(at) if at.iter().all(|v| v.is_finite()) => {
                    me.place(Vec3::from_array(at));
                    me.jumped = false;
                }
                Msg::Carry { seq, slots } => {
                    me.pockets = crate::items::Slots::from_filled(&slots);
                    me.cursor = None;
                    me.fetching = None;
                    me.pockets_seen = seq;
                }
                Msg::Health(change) if change.is_finite() => me.health_due += change.clamp(-MAX_HEALTH, MAX_HEALTH),
                Msg::HurtFrom(at) if at.iter().all(|v| v.is_finite()) => me.hurt_from = Some(Vec3::from_array(at)),
                Msg::Healing(rate) if rate.is_finite() => me.healing = rate.clamp(0.0, crate::script::MAX_HEALING as f32),
                Msg::Absorb(points, seconds) if points.is_finite() && seconds.is_finite() => me.absorbing(points, seconds),
                Msg::Xp(xp) => me.xp = Some(xp),
                Msg::Sent { at, name, facing } => me.sent = Some((Vec3::from_array(at), name.chars().take(40).collect(), facing.map(Vec3::from_array))),
                Msg::Stage(s) => me.stage = s.tidy(),
                Msg::Push(p) => me.pushed(Vec3::from_array(p)),
                Msg::Haste(n) if n.is_finite() => me.haste = n.clamp(1.0 / crate::script::MAX_KNACK as f32, crate::script::MAX_KNACK as f32),
                Msg::Perks(list) => {
                    for (mine, level) in me.perks.iter_mut().zip(list) {
                        *mine = if level.is_finite() { level.clamp(0.0, crate::script::MAX_PERK as f32) } else { 0.0 };
                    }
                }
                Msg::Digging(list) => {
                    let ok = |d: &crate::items::Digging| d.speeds.iter().all(|v| v.is_finite());
                    me.rules.digging = list
                        .into_iter()
                        .filter(|(_, d)| ok(d))
                        .map(|(t, d)| {
                            let speeds = d.speeds.map(|v| v.clamp(0.0, crate::script::MAX_DIGGING as f32));
                            (t, crate::items::Digging { speeds, level: d.level.min(crate::items::MAX_LEVEL) })
                        })
                        .collect();
                }
                Msg::Carried(list) => {
                    net.carried = list.into_iter().take(64).map(|(p, mut b)| {
                        b.truncate(crate::held::CARRY_BOXES);
                        b.retain(|b| b.size.iter().chain(&b.at).chain(&b.color).all(|v| v.is_finite()));
                        (p, b)
                    }).collect();
                }
                Msg::Drops(list) => {
                    let most = crate::script::MAX_GIVE;
                    me.rules.drops = list
                        .into_iter()
                        .map(|(b, d)| {
                            let (least, most) = (d.least.min(most), d.most.min(most));
                            (b, crate::items::Drop { gives: d.gives, least: least.min(most), most, level: d.level.min(crate::items::MAX_LEVEL) })
                        })
                        .collect();
                }
                Msg::HurtTo(n, down_to) if n.is_finite() && down_to.is_finite() && me.hurts.len() < 64 => {
                    me.hurts.push((n.clamp(0.0, MAX_HEALTH), down_to.clamp(0.0, MAX_HEALTH)))
                }
                _ => {}
            },
        }
    }
    // send what I did (notes are the host's to send)
    voxels.note_changes.clear();
    voxels.dropped.clear();
    let changes: Vec<(i32, i32, i32, crate::blocks::BlockId)> = voxels.changes.drain(..).map(|(p, b)| (p.x, p.y, p.z, b)).collect();
    if !changes.is_empty() {
        net.send_host(&Msg::Blocks(changes));
    }
    net.since_send += time.delta_secs();
    let tick = net.since_send >= 0.05;
    for (_, a) in std::mem::take(&mut actions.0) {
        if matches!(a, Action::Ride(..)) && !tick {
            continue;
        }
        net.send_host(&Msg::Act(a));
    }
    if tick {
        net.since_send = 0.0;
        net.send_host(&Msg::Me { pos: me.pos.to_array(), yaw: me.yaw, swings: me.swings, sneak: me.sneak > 0.5, jumped: std::mem::take(&mut me.jumped) });
        // a new look, chosen while here
        let skin = net.skin.clone();
        let changed = matches!(&net.role, Role::Client(c) if c.welcomed && c.told != skin);
        if let (true, Some(s)) = (changed, skin.clone()) {
            net.send_host(&Msg::Skin(s));
            if let Role::Client(c) = &mut net.role {
                c.told = skin;
            }
        }
        let on_map = net.on_map;
        if matches!(&net.role, Role::Client(c) if c.welcomed && c.told_map != on_map) {
            net.send_host(&Msg::OnMap(on_map));
            if let Role::Client(c) = &mut net.role {
                c.told_map = on_map;
            }
        }
        // and the pieces over it, with the files the host hasn't got
        let worn = net.pieces.clone();
        if matches!(&net.role, Role::Client(c) if c.welcomed && c.told_pieces != worn) {
            net.send_host(&Msg::Wear(worn.clone()));
            for id in &worn {
                if let Some(file) = crate::pieces::file_of(id) {
                    net.send_host(&Msg::PieceFile { id: id.clone(), file: file.to_string() });
                }
            }
            if let Role::Client(c) = &mut net.role {
                c.told_pieces = worn;
            }
        }
    }
    // a new name, told to the host
    if tick && matches!(&net.role, Role::Client(c) if c.welcomed && !net.name.is_empty() && c.told_name != net.name) {
        let name = net.name.clone();
        net.send_host(&Msg::Rename(name.clone()));
        if let Role::Client(c) = &mut net.role {
            c.told_name = name;
        }
    }
    // and the tag on its back, with the pass that backs it
    let tag = (net.tag_pass.clone(), net.tag_choice.clone());
    if tick && matches!(&net.role, Role::Client(c) if c.welcomed && c.told_tag != tag) {
        net.send_host(&Msg::Tag { pass: tag.0.clone(), choice: tag.1.clone() });
        if let Role::Client(c) = &mut net.role {
            c.told_tag = tag;
        }
    }
    if let Role::Client(c) = &net.role {
        let way = match (&c.link, c.p2p) {
            (Some(l), true) if l.relayed => "  ·  through LinuxGroove",
            (Some(_), true) => "  ·  direct",
            _ => "",
        };
        info.line = format!("In {}  ·  {} here{way}", c.host_name, c.roster.len().max(c.players.len() + 1));
        // which world this is shows for a moment on the way in, and after
        // that only on the pause menu
        info.quiet = c.welcomed_at.is_none_or(|t| t.elapsed().as_secs_f32() > NAME_SHOWS);
    }
}

/// A body with nothing in it, for tests.
pub fn blank_body_for_tests() -> Body {
    blank_body(0)
}

fn blank_body(id: u64) -> Body {
    Body {
        id,
        creation: String::new(),
        kind: String::new(),
        pos: Vec3::ZERO,
        vel: Vec3::ZERO,
        yaw: 0.0,
        half: Vec3::new(0.4, 1.0, 0.4),
        goal: None,
        wander: false,
        wander_in: 0.0,
        home: Vec3::ZERO,
        speed: 0.0,
        rider: None,
        rideable: false,
        seat: 1.0,
        flies: false,
        swims: false,
        floats: false,
        paddles: false,
        wades: false,
        climb: 0.0,
        says: None,
        on_ground: true,
        face: None,
        parts: vec![],
        rev: 0,
        phase: 0.0,
        born: String::new(),
        path: Default::default(),
        shove: Vec2::ZERO,
        path_speed: 0.0,
        along: 0.0,
        steer: true,
        doors: false,
        clip: None,
        act: None,
        hitch: None,
        hitch_front: None,
        hitch_back: None,
    }
}

// ---------- other players' bodies ----------

/// Another player's body: whose, and the swings it has made.
#[derive(Component)]
pub struct PlayerView(u32, u8);

impl PlayerView {
    /// Whose body it is.
    pub fn id(&self) -> u32 {
        self.0
    }
}

/// A person made of painted boxes (`creatures::Person`), for other players
/// and for yourself seen from behind.
fn spawn_person<'a>(commands: &'a mut Commands, look: &crate::skins::Look, pos: Vec3) -> EntityCommands<'a> {
    commands.spawn((Transform::from_translation(pos), Visibility::default(), crate::creatures::Person::new(look), crate::held::Holds::default(), crate::worn::Wears::default()))
}

/// The look another player wears: their skin, or for one who didn't say,
/// the one their number picks.
fn look_of_player(p: &Remote, young: bool) -> crate::skins::Look {
    let look = p.skin.as_ref().map_or_else(|| crate::skins::pick(p.id as u64).clone(), |s| s.look(p.id as u64));
    // what they wear over it: younger players draw only pieces from the library
    look.wearing(p.pieces.iter().filter(|id| !young || crate::pieces::in_library(id)).filter_map(|id| crate::pieces::cached(id).map(|piece| (id.clone(), piece))).collect()).tagged(&p.tag)
}

/// A tag as a game keeps one it was told of: `own:ID` or `house:NAME` made of
/// plain letters, else none.
fn tidy_tag(t: &str) -> String {
    let ok = t.len() <= 60 && (t.starts_with("own:") || t.starts_with("house:")) && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_'));
    if ok { t.to_string() } else { String::new() }
}

/// Other players' bodies where they are, holding and wearing what they do,
/// in the looks they chose.
pub fn draw_players(
    mut commands: Commands,
    net: Res<Net>,
    settings: Res<Settings>,
    mut views: Query<(Entity, &mut PlayerView, &mut Transform, &mut crate::held::Holds, &mut crate::worn::Wears, &mut crate::creatures::Person)>,
    voxels: Res<Voxels>,
    herd: Res<crate::creatures::Herd>,
    bounce: Option<Res<crate::creatures::Bounce>>,
) {
    let players = net.remote_players();
    let mut seen = std::collections::HashSet::new();
    for (e, mut v, mut t, mut holds, mut wears, mut person) in &mut views {
        match players.iter().find(|p| p.id == v.0) {
            Some(p) => {
                seen.insert(p.id);
                // on a mount they sit, rising and falling with its stride
                let mount = herd.bodies.values().find(|b| b.rider == Some(p.id));
                person.sit(mount.is_some());
                person.swim(mount.is_none() && crate::player::swimming_at(&voxels, p.pos));
                person.crouch(p.sneak);
                let lift = mount.and_then(|b| bounce.as_ref().and_then(|x| x.0.get(&b.id))).copied().unwrap_or(0.0);
                t.translation = t.translation.lerp(p.pos + Vec3::Y * lift, 0.4);
                t.rotation = Quat::from_rotation_y(p.yaw);
                let carried = net.carried.get(&p.id).map(|b| crate::held::carry_thing(b));
                holds.set_if_neq(crate::held::Holds(carried.unwrap_or(p.held)));
                wears.set_if_neq(crate::worn::Wears(p.worn));
                let look = look_of_player(p, settings.young);
                if person.look() != look.key {
                    person.wear(&look);
                }
                if v.1 != p.swings {
                    v.1 = p.swings;
                    person.swing(crate::held::Swing::Strike);
                }
            }
            None => commands.entity(e).despawn(),
        }
    }
    for p in players {
        if seen.contains(&p.id) {
            continue;
        }
        spawn_person(&mut commands, &look_of_player(p, settings.young), p.pos).insert(PlayerView(p.id, p.swings));
    }
}

#[derive(Component)]
pub struct MyView;

/// You, when the camera is behind you, wearing what you wear; and in the
/// mirror while you choose your look, in the one you're looking at,
/// turned to face the camera (`skins::Mirror`).
pub fn draw_me(
    mut commands: Commands,
    me: Res<Me>,
    net: Res<Net>,
    settings: Res<Settings>,
    focus: Res<Focus>,
    voxels: Res<Voxels>,
    mirror: Res<crate::skins::Mirror>,
    mut view: Query<(&mut Transform, &mut Visibility, &mut crate::worn::Wears, &mut crate::creatures::Person), With<MyView>>,
    mut swings: Local<u8>,
    bounce: Option<Res<crate::creatures::Bounce>>,
) {
    let Ok((mut t, mut vis, mut wears, mut person)) = view.single_mut() else {
        spawn_person(&mut commands, &settings.look_worn(), me.pos).insert((MyView, Visibility::Hidden));
        return;
    };
    wears.set_if_neq(crate::worn::Wears(net.worn));
    let mirror_on = focus.screen.mirror();
    // in the mirror, the look under the picker's cursor or the one being made
    let look = mirror.preview.clone().filter(|_| mirror_on).map(|l| l.tagged(&settings.my_tag())).unwrap_or_else(|| settings.look_worn());
    if person.look() != look.key {
        person.wear(&look);
    }
    // on a mount you sit, rising and falling with its stride (your view doesn't)
    let lift = me.riding.filter(|_| !mirror_on).and_then(|id| bounce.as_ref().and_then(|x| x.0.get(&id))).copied().unwrap_or(0.0);
    person.sit(me.riding.is_some() && !mirror_on);
    person.swim(!mirror_on && me.riding.is_none() && me.seat.is_none() && !me.flying && crate::player::swimming_at(&voxels, me.pos));
    person.crouch(me.sneak > 0.5 && !mirror_on);
    t.translation = me.pos + Vec3::Y * lift;
    t.rotation = Quat::from_rotation_y(if mirror_on { mirror.way + mirror.turn } else { me.yaw });
    // seen from behind, your arm swings as the view's thing does
    if *swings != me.swings {
        *swings = me.swings;
        if !mirror_on {
            person.swing(me.swung.unwrap_or(crate::held::Swing::Strike));
        }
    }
    let want = if me.third_person() || mirror_on { Visibility::Inherited } else { Visibility::Hidden };
    if *vis != want {
        *vis = want;
    }
}

/// The sound of someone else's block changing: breaking, or placing.
pub(crate) fn block_sound(heard: &mut crate::sound::Heard, p: IVec3, old: crate::blocks::BlockId, new: crate::blocks::BlockId) {
    use crate::blocks::{hinged, Hinged};
    use crate::sound::material;
    if old == new {
        return;
    }
    let at = p.as_vec3() + Vec3::splat(0.5);
    // a door or trapdoor opening or shutting (a door's lower half speaks for both)
    if let (Some((_, a)), Some((_, b))) = (hinged(old), hinged(new)) {
        if a.open() != b.open() {
            if !matches!(b, Hinged::Door { top: true, .. }) {
                heard.game(if b.open() { "door" } else { "door_shut" }, at, 0.55, 1.0);
            }
            return;
        }
    }
    // a gate swinging, a little higher than a door
    if let (Some((_, a, _)), Some((_, b, _))) = (crate::blocks::gate(old), crate::blocks::gate(new)) {
        if a != b {
            heard.game(if b { "door" } else { "door_shut" }, at, 0.45, 1.15);
        }
        return;
    }
    if new == crate::blocks::AIR {
        if let Some(n) = material(old).breaks() {
            heard.game(n, at, 0.6, 1.0);
        }
    } else {
        heard.game("place", at, 0.5, material(new).knock());
    }
}

/// The notes that changed since last time, once each, as `Msg::Notes`
/// sends them; None if none did.
pub fn note_news(voxels: &mut Voxels) -> Option<Vec<([i32; 3], Option<crate::holders::Note>)>> {
    if voxels.note_changes.is_empty() {
        return None;
    }
    let mut at = std::mem::take(&mut voxels.note_changes);
    at.sort_by_key(|p| p.to_array());
    at.dedup();
    Some(at.into_iter().map(|p| (p.to_array(), voxels.notes.get(&p).cloned())).collect())
}

#[cfg(test)]
pub(crate) fn remote_for_test(id: u32) -> Remote {
    remote(id, "Test".into(), None)
}

#[cfg(test)]
pub(crate) fn look_of_player_for_test(p: &Remote, young: bool) -> crate::skins::Look {
    look_of_player(p, young)
}

/// A name as a player may carry it: letters, digits, `_` and spaces, at most 20.
pub fn tidy_name(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == ' ').take(20).collect::<String>().trim().to_string()
}

/// What the ground's news is as a message.
fn loot_msg(n: crate::loot::News) -> Msg {
    match n {
        crate::loot::News::Added(l) => Msg::Loose {
            id: l.id,
            thing: l.thing,
            count: l.count,
            at: l.pos.to_array(),
            vel: l.vel.to_array(),
        },
        crate::loot::News::Count(id, n) => Msg::LooseCount(id, n),
        crate::loot::News::Gone(id) => Msg::LooseGone(id),
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;

    #[test]
    fn everyone_is_a_dot_and_only_adults_who_asked_have_names() {
        let mut kid = remote_for_test(2);
        kid.young = true;
        kid.handle = Some("kid".into());
        kid.ask_map(true);
        assert!(!kid.on_map, "they can't ask for a name");
        let (key, _, _) = kid.map_dot().unwrap();
        assert!(key.starts_with('~') && !key.contains("kid"), "{key}");
        // an adult who didn't ask looks the same as a kid
        let mut adult = remote_for_test(4);
        adult.handle = Some("ann".into());
        let (key, _, _) = adult.map_dot().unwrap();
        assert!(key.starts_with('~') && !key.contains("ann"), "{key}");
        adult.ask_map(true);
        assert_eq!(adult.map_dot().map(|d| d.0), Some("ann".to_string()));
        adult.ask_map(false);
        assert!(adult.map_dot().unwrap().0.starts_with('~'));
        // a signed-out player is a dot too, never named
        let mut guest = remote_for_test(3);
        guest.ask_map(true);
        assert!(guest.map_dot().unwrap().0.starts_with('~'));
    }
}
