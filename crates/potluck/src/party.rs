//! Who's on and where, and the party: what the market says through
//! `/api/live` (the market's `live.rs`), asked over and over on a thread
//! while the player has friends, each answer waiting until there's news.
//! A party's trip is a note that the market gives everyone in it: each game
//! joins by itself, with a pass that says which party it's with, so the
//! server keeps their seats together (`seats.rs`).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::chat::Chat;
use crate::net::{Net, Role};
use crate::settings::Settings;
use crate::share::{ShareJobs, Who};
use crate::ui::{button, dialog, go, note, Act, Acts, Fonts, Focus, Item, Kind, Screen, Toasts, WorldInfo};

/// The most in a party (the market's `MOST`).
pub const MOST: usize = 8;

/// Where a player is or is going, as the market writes it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Place {
    /// "official", "server", "home" or "".
    pub kind: String,
    pub address: String,
    pub world: String,
    pub code: String,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Doing {
    pub name: String,
    pub key: String,
}

/// A friend as they let this player see them.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Friend {
    pub handle: String,
    pub name: String,
    pub on: bool,
    /// Unix seconds.
    pub last_on: Option<i64>,
    #[serde(rename = "in")]
    pub playing: Option<Doing>,
    pub join: bool,
    pub ask: bool,
    /// What this player says of them: kept close, hidden from.
    pub close: bool,
    pub hidden: bool,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Person {
    pub handle: String,
    pub name: String,
    pub young: bool,
    pub on: bool,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct To {
    #[serde(flatten)]
    pub place: Place,
    pub name: String,
    /// It's played in rounds, in several copies at once: only going there
    /// together lands everyone in the same one.
    pub rounds: bool,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Trip {
    pub id: u64,
    pub to: To,
    pub by: String,
    /// This player's own idea.
    pub mine: bool,
    /// Seconds until everyone goes, as of the answer.
    #[serde(rename = "in")]
    pub left: i64,
    /// This player isn't coming.
    pub stays: bool,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Said {
    pub n: u64,
    pub handle: String,
    pub name: String,
    pub text: String,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Party {
    pub members: Vec<Person>,
    pub leader: Option<String>,
    pub leads: bool,
    pub open: bool,
    pub young: bool,
    pub invited: Vec<Person>,
    pub trip: Option<Trip>,
    pub lines: Vec<Said>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Invite {
    pub from: String,
    pub name: String,
    #[serde(rename = "in")]
    pub with: Vec<String>,
    /// People in it this player blocked.
    pub blocked: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Welcome {
    pub handle: String,
    pub name: String,
    pub place: Place,
}

/// Everything the market last said.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct View {
    pub seen: u64,
    pub friends: Vec<Friend>,
    pub party: Option<Party>,
    pub invites: Vec<Invite>,
    pub asks: Vec<Person>,
    pub let_in: Vec<Welcome>,
    /// The name they play under while incognito (`video`).
    pub mask: Option<crate::video::Mask>,
}

impl View {
    pub fn friend(&self, handle: &str) -> Option<&Friend> {
        self.friends.iter().find(|f| f.handle == handle)
    }

    /// A party of more than this player.
    pub fn with_others(&self) -> Option<&Party> {
        self.party.as_ref().filter(|p| p.members.len() > 1)
    }

    /// What friends are in now, by key, each once.
    pub fn games_friends_are_in(&self) -> Vec<String> {
        self.friends.iter().filter_map(|f| f.playing.as_ref()).map(|p| p.key.clone()).filter(|k| !k.is_empty()).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
    }

    /// Friends in this game now, by its key in Discover.
    pub fn friends_in(&self, key: &str) -> usize {
        self.friends.iter().filter(|f| f.playing.as_ref().is_some_and(|p| p.key == key)).count()
    }
}

/// What's asked of the market's party (its `Do`).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Do {
    Invite { handle: String },
    Answer { from: String, yes: bool },
    Leave,
    Remove { handle: String },
    Lead { handle: String },
    Open { on: bool },
    Go { place: Place },
    Stay { on: bool },
    Say { text: String },
}

/// What the menus ask of this file (`Act::Social`).
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Do(Do),
    Close(String, bool),
    Hide(String, bool),
    /// To where a friend is.
    Join(String),
    /// Someone asked to join this player.
    Let(String, bool),
    /// The next answer to one of the privacy questions.
    Privacy(&'static str),
    /// The next choice of who may send this player private messages, which
    /// their own game and the world's host keep to, not the market.
    Inbox,
    /// The party's trip: now, or without this player.
    Go,
    Stay,
    /// Everyone to where this player is.
    Here,
    /// Opens this player's world to their party alone, and takes them in.
    Host,
    Invites,
    Member(String),
}

/// What came back.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// An answer to the question that waits (`true`) or another.
    View(bool, Box<View>),
    /// The question that waits had no answer.
    Quiet,
    Nothing,
    Went(Place),
    Asked(String),
    /// The party can't be taken there, in words; true when the market doesn't
    /// know the place, so whoever leads may go alone.
    NoTrip(String, bool),
    Privacy(serde_json::Map<String, serde_json::Value>),
}

/// The asking, and the trip being counted down.
#[derive(Resource, Default)]
pub struct Line {
    /// A question is out that waits for news.
    waiting: bool,
    /// Seconds until the next, after one that failed, and how long the last wait was.
    rest: f32,
    slow: f32,
    told: Place,
    /// The trips seen to, and the one counting down.
    trip: u64,
    pub leaving: Option<(To, f32)>,
    /// Acts for the next frame, and those not to take the party along again.
    going: Vec<Act>,
    unasked: Vec<Act>,
    /// Where a leader goes alone when the party can't come: the join, and
    /// the world and ticket a portal gave.
    alone: Option<(Act, Option<(String, Option<String>)>)>,
    /// The last of the party's lines shown, and who had asked or invited.
    said: u64,
    asked: Vec<String>,
    /// The code of this player's world, once it's open to their party.
    hosting: Option<String>,
    asked_privacy: bool,
}

/// Where this player is, for the market.
pub fn here(net: &Net, focus: &Focus, info: &WorldInfo) -> Place {
    if !info.in_world {
        return Place::default();
    }
    if let Some(w) = &focus.shared {
        return Place { kind: "home".into(), code: w.code.clone(), ..default() };
    }
    let Role::Client(c) = &net.role else { return Place::default() };
    if let Some(code) = c.addr.strip_prefix("p2p:") {
        return Place { kind: "home".into(), code: crate::share::clean_code(code), ..default() };
    }
    let world = info.portals.as_ref().and_then(|p| p.0.iter().find(|w| w.here)).map(|w| w.id.clone()).unwrap_or_else(|| net.went.clone());
    Place { kind: "server".into(), address: c.addr.clone(), world, code: String::new() }
}

/// Whether being here is being there already.
fn there(here: &Place, to: &To) -> bool {
    if here.kind.is_empty() || to.rounds {
        return false;
    }
    if here.kind == "home" || to.place.kind == "home" {
        return here.kind == to.place.kind && here.code == to.place.code;
    }
    let host = |a: &str| a.trim().trim_end_matches('/').trim_start_matches("wss://").trim_start_matches("ws://").to_ascii_lowercase();
    host(&here.address) == host(&to.place.address) && here.world == to.place.world
}

/// The join that goes there.
fn way(place: &Place) -> Option<Act> {
    match place.kind.as_str() {
        "official" => Some(Act::JoinOfficialGame(place.address.clone(), place.world.clone())),
        "server" => Some(Act::JoinAddress(place.address.clone())),
        "home" => Some(Act::JoinCode(place.code.clone())),
        _ => None,
    }
}

/// Asks the market while there's a reason to, and acts on what it says.
#[allow(clippy::too_many_arguments)]
pub fn tick(
    time: Res<Time<bevy::time::Real>>,
    mut line: ResMut<Line>,
    mut focus: ResMut<Focus>,
    mut settings: ResMut<Settings>,
    mut net: ResMut<Net>,
    info: Res<WorldInfo>,
    shares: Res<ShareJobs>,
    mut acts: ResMut<Acts>,
    mut toasts: ResMut<Toasts>,
    mut chat: ResMut<Chat>,
) {
    let line = &mut *line;
    let now = time.elapsed_secs_f64();
    for n in std::mem::take(&mut focus.live_news) {
        match n {
            News::View(waited, v) => {
                if waited {
                    line.waiting = false;
                    line.slow = 0.0;
                }
                // two answers can cross: the older one says nothing new
                if v.seen >= focus.live.seen || waited {
                    news(line, &focus.live, &v, &mut toasts, &mut chat, &settings, now);
                    focus.live = *v;
                }
            }
            News::Quiet => {
                line.waiting = false;
                line.slow = (line.slow * 2.0).clamp(8.0, 180.0);
                line.rest = line.slow;
            }
            News::Nothing => {}
            News::Went(place) => line.going.extend(way(&place)),
            News::Asked(name) => focus.status = format!("Asked {name}. You'll go when they say yes."),
            News::NoTrip(why, unknown) => {
                let alone = line.alone.take();
                if let Some((act, going)) = alone.filter(|_| unknown) {
                    toasts.push("The party can't come along there, so you're going alone");
                    if going.is_some() {
                        net.going = going;
                    }
                    line.going.push(act);
                } else {
                    toasts.push(why.clone());
                    focus.status = why;
                }
            }
            News::Privacy(p) => focus.privacy = Some(p),
        }
    }
    for text in std::mem::take(&mut chat.party) {
        if focus.live.with_others().is_none() {
            chat.note("Party", "You're not in a party: start one under Social.", now);
        } else {
            match say(&settings, &text) {
                Ok(text) => shares.party(&Who::of(&settings), Do::Say { text }),
                Err(why) => toasts.push(why),
            }
        }
    }
    // a Potluck developer's powers need the market's word first
    for typed in std::mem::take(&mut chat.vouch) {
        if let Some(world) = net.pass_for() {
            shares.vouch(&Who::of(&settings), world, typed);
        }
    }
    // friends who said yes
    let welcome = focus.live.let_in.first().map(|w| w.handle.clone());
    if let Some(h) = welcome.filter(|h| !line.asked.contains(&format!("in:{h}"))) {
        line.asked.push(format!("in:{h}"));
        shares.join_friend(&Who::of(&settings), &h);
    }

    // a trip: this player's own goes at once, others' after a moment to say no
    let trip = focus.live.with_others().and_then(|p| p.trip.clone()).filter(|t| t.id != line.trip);
    if let Some(t) = trip {
        line.trip = t.id;
        // one from before this game started is over for it
        if !t.stays && (t.left > 0 || t.mine) {
            line.alone = None;
            if there(&here(&net, &focus, &info), &t.to) {
                // everyone else is on their way here
                focus.status.clear();
            } else if t.mine {
                line.going.extend(way(&t.to.place));
            } else {
                line.leaving = Some((t.to.clone(), t.left as f32));
                if matches!(focus.screen, Screen::Playing | Screen::Pause | Screen::Title | Screen::Friends | Screen::Discover(_) | Screen::GamePage(_) | Screen::Worlds(_)) {
                    focus.go(Screen::Trip);
                } else {
                    toasts.push(format!("{} is taking the party to {}", t.by, t.to.name));
                }
            }
        }
    }
    if let Some((to, left)) = &mut line.leaving {
        *left -= time.delta_secs();
        focus.trip_left = left.max(0.0);
        if *left <= 0.0 {
            line.going.extend(way(&to.place));
            line.leaving = None;
            if focus.screen == Screen::Trip {
                focus.go(if info.in_world { Screen::Playing } else { Screen::Title });
            }
        }
    }
    // a portal a leader walked into takes everyone
    net.leads = focus.live.with_others().is_some_and(|p| p.leads);
    if let Some((address, world, ticket)) = net.led.take() {
        shares.party(&Who::of(&settings), Do::Go { place: Place { kind: "server".into(), address: address.clone(), world: world.clone(), ..default() } });
        line.alone = Some((Act::JoinAddress(address), Some((world, ticket))));
        toasts.push("Taking the party...");
    }
    // out of the world this is first, which saves it, then off
    if !line.going.is_empty() {
        if info.in_world {
            acts.0.push(Act::Leave);
        }
        let out = std::mem::take(&mut line.going);
        line.unasked = out.clone();
        acts.0.extend(out);
    }
    // a world opened just for the party takes them in
    let open = focus.shared.as_ref().filter(|w| w.who == "party").map(|w| w.code.clone());
    if open != line.hosting {
        line.hosting = open.clone();
        if let Some(code) = open.filter(|_| focus.live.with_others().is_some()) {
            shares.party(&Who::of(&settings), Do::Go { place: Place { kind: "home".into(), code, ..default() } });
        }
    }

    // someone with friends asks from then on, on every start
    let has = focus.friends.as_ref().is_some_and(|f| !f.friends.is_empty()) || !focus.live.friends.is_empty();
    if has && !settings.has_friends {
        settings.has_friends = true;
        settings.save();
    }
    // and anyone looking at who's on or who to invite: a new friend may have
    // said yes since
    let looking = matches!(focus.screen, Screen::Friends | Screen::PartyInvite) || focus.live.party.is_some();
    if !settings.age_asked || !(settings.has_friends || settings.mask.is_some() || looking) || settings.market.is_empty() {
        return;
    }
    let place = here(&net, &focus, &info);
    if place != line.told && line.slow == 0.0 {
        line.told = place.clone();
        shares.live(&Who::of(&settings), None, place.clone());
    }
    line.rest -= time.delta_secs();
    if !line.waiting && line.rest <= 0.0 {
        line.waiting = true;
        line.rest = 0.2;
        line.told = place.clone();
        // the first answer comes at once
        let seen = (focus.live.seen > 0 || line.asked_privacy).then_some(focus.live.seen);
        line.asked_privacy = true;
        shares.live(&Who::of(&settings), Some(seen), place);
    }
}

/// A line for the party as it's sent: with no phone number or address in it,
/// or why a younger player's stays here. The market looks again.
fn say(settings: &Settings, text: &str) -> Result<String, &'static str> {
    use crate::chat::{contact, flagged, tidy, NOT_SENT, QUICK, QUICK_ONLY};
    let text = tidy(text);
    if settings.quick_lines_only() && !QUICK.contains(&text.as_str()) {
        return Err(QUICK_ONLY);
    }
    if settings.young && flagged(&text) {
        return Err(NOT_SENT);
    }
    Ok(contact::mask(&text))
}

/// What's new to say out loud.
fn news(line: &mut Line, was: &View, v: &View, toasts: &mut Toasts, chat: &mut Chat, settings: &Settings, now: f64) {
    for i in v.invites.iter().filter(|i| !was.invites.iter().any(|w| w.from == i.from)) {
        toasts.push(format!("{} invites you to their party: it's under Social", i.name));
    }
    for a in v.asks.iter().filter(|a| !was.asks.contains(a)) {
        toasts.push(format!("{} asks to join you: say yes under Social", a.name));
    }
    line.asked.retain(|a| v.let_in.iter().any(|w| a == &format!("in:{}", w.handle)));
    let (Some(p), had) = (&v.party, was.party.as_ref()) else {
        if was.with_others().is_some() {
            toasts.push("The party's over");
        }
        line.said = 0;
        line.leaving = None;
        return;
    };
    if let Some(h) = had {
        for m in p.members.iter().filter(|m| !h.members.iter().any(|o| o.handle == m.handle)) {
            toasts.push(format!("{} joined the party", m.name));
        }
        for m in h.members.iter().filter(|m| !p.members.iter().any(|o| o.handle == m.handle)) {
            toasts.push(format!("{} left the party", m.name));
        }
    }
    // its lines go in the chat, for whoever may see chat
    if settings.chat && !settings.streamer {
        for l in p.lines.iter().filter(|l| l.n > line.said) {
            chat.note(&format!("Party, {}", l.name), &crate::chat::hide(&l.text, settings), now);
        }
    }
    line.said = p.lines.last().map_or(line.said, |l| l.n);
}

/// Takes what's this file's from the menus, and a leader's joins, which take
/// the whole party along.
#[allow(clippy::too_many_arguments)]
pub fn acts(
    mut acts: ResMut<Acts>,
    mut focus: ResMut<Focus>,
    mut line: ResMut<Line>,
    mut settings: ResMut<Settings>,
    mut net: ResMut<Net>,
    info: Res<WorldInfo>,
    shares: Res<ShareJobs>,
) {
    let who = Who::of(&settings);
    let mut rest = vec![];
    for act in std::mem::take(&mut acts.0) {
        let unasked = line.unasked.iter().position(|a| *a == act).map(|i| line.unasked.remove(i)).is_some();
        let shown = matches!(&act, Act::JoinAddress(a) if net.shown.as_ref() == Some(a));
        if shown {
            net.shown = None;
        }
        let unasked = unasked || shown;
        let (act, approved) = match act {
            Act::Approved(a) if matches!(*a, Act::Social(_)) => (*a, true),
            a => (a, false),
        };
        let leads = focus.live.with_others().is_some_and(|p| p.leads);
        match act {
            Act::JoinOfficialGame(..) | Act::JoinAddress(_) | Act::JoinCode(_) if leads && !unasked => {
                let place = match act {
                    Act::JoinOfficialGame(address, world) => Place { kind: "official".into(), address, world, ..default() },
                    Act::JoinAddress(address) => Place { kind: "server".into(), address: address.trim().into(), ..default() },
                    Act::JoinCode(code) => Place { kind: "home".into(), code: crate::share::clean_code(&code), ..default() },
                    _ => unreachable!(),
                };
                focus.status = "Taking the party...".into();
                line.alone = way(&place).filter(|_| place.kind == "server").map(|w| (w, None));
                shares.party(&who, Do::Go { place });
            }
            Act::Social(ask) => match ask {
                Ask::Do(what) => {
                    focus.status.clear();
                    let what = match what {
                        Do::Say { text } => {
                            focus.fields.remove("partysay");
                            if text.trim().is_empty() {
                                continue;
                            }
                            match say(&settings, &text) {
                                Ok(text) => Do::Say { text },
                                Err(why) => {
                                    focus.status = why.into();
                                    continue;
                                }
                            }
                        }
                        what => what,
                    };
                    shares.party(&who, what);
                }
                Ask::Close(h, on) => shares.friend_mark(&who, "close", &h, on),
                Ask::Hide(h, on) => shares.friend_mark(&who, "hide", &h, on),
                Ask::Let(h, on) => shares.friend_mark(&who, "let", &h, on),
                Ask::Join(h) => {
                    focus.status = "Asking...".into();
                    shares.join_friend(&who, &h);
                }
                // a younger player's friends see more only when a parent says so
                Ask::Privacy(key) if settings.young && !approved && key != "offline" => {
                    if settings.parent_pin.is_empty() {
                        focus.status = "This needs a parent's OK: ask a parent to set a PIN, under Settings, Family.".into();
                    } else {
                        focus.fields.remove("okpin");
                        focus.status.clear();
                        focus.go(Screen::ParentOk(Box::new(Act::Social(Ask::Privacy(key)))));
                    }
                }
                Ask::Privacy(key) => {
                    let Some(p) = focus.privacy.as_mut() else {
                        shares.privacy(&who, None);
                        continue;
                    };
                    turn(p, key);
                    shares.privacy(&who, Some(p.clone()));
                }
                Ask::Inbox => {
                    if !settings.young {
                        settings.inbox = settings.inbox.next();
                        settings.save();
                    }
                }
                Ask::Go => {
                    if let Some(l) = line.leaving.as_mut() {
                        l.1 = 0.0;
                    } else if let Some(t) = focus.live.party.as_ref().and_then(|p| p.trip.clone()) {
                        shares.party(&who, Do::Stay { on: false });
                        line.going.extend(way(&t.to.place));
                    }
                }
                Ask::Stay => {
                    line.leaving = None;
                    shares.party(&who, Do::Stay { on: true });
                    focus.go(if info.in_world { Screen::Playing } else { Screen::Title });
                }
                Ask::Here => {
                    let place = here(&net, &focus, &info);
                    if place.kind.is_empty() {
                        focus.status = "Go somewhere first, or host a world for your party.".into();
                    } else {
                        focus.status = "Bringing the party...".into();
                        shares.party(&who, Do::Go { place });
                    }
                }
                Ask::Host => {
                    if info.joined {
                        focus.status = "This is a friend's world: only its host can share it.".into();
                    } else if focus.shared.is_some() {
                        rest.push(Act::Social(Ask::Here));
                    } else {
                        // `tick` takes them in once it's open
                        settings.world_who = "party".into();
                        rest.push(Act::ShareWorld);
                    }
                }
                Ask::Invites => {
                    focus.status.clear();
                    focus.go(Screen::PartyInvite);
                    if focus.friends.is_none() {
                        shares.friends(&who);
                    }
                }
                Ask::Member(h) => {
                    focus.status.clear();
                    focus.go(Screen::PartyMember(h));
                }
            },
            Act::OpenFriends => {
                // what's kept private is asked about once Social opens
                if focus.privacy.is_none() {
                    shares.privacy(&who, None);
                }
                rest.push(Act::OpenFriends);
            }
            other => rest.push(other),
        }
    }
    acts.0 = rest;
}

/// The privacy page's questions: the market's key, what's asked, and the
/// answers in the order they turn.
pub const QUESTIONS: &[(&str, &str, &[(&str, &str)])] = &[
    ("online", "Who sees when you're on", FRIENDS),
    ("playing", "Who sees what you play", FRIENDS),
    ("join", "Who can join you", &[("all", "Friends"), ("ask", "Friends, ask me first"), ("close", "Close friends"), ("nobody", "Nobody")]),
    ("invite", "Who can invite you to a party", FRIENDS),
    ("last_on", "Who sees when you were last on", FRIENDS),
    ("asks", "Who can send friend requests", &[("anyone", "Anyone"), ("played", "People I've played with"), ("code", "Only with my code")]),
];
const FRIENDS: &[(&str, &str)] = &[("all", "Friends"), ("close", "Close friends"), ("nobody", "Nobody")];

fn turn(p: &mut serde_json::Map<String, serde_json::Value>, key: &str) {
    if key == "offline" {
        let on = p.get("offline").and_then(|v| v.as_bool()).unwrap_or(false);
        p.insert("offline".into(), (!on).into());
        return;
    }
    let Some((_, _, answers)) = QUESTIONS.iter().find(|q| q.0 == key) else { return };
    let now = p.get(key).and_then(|v| v.as_str()).and_then(|v| answers.iter().position(|a| a.0 == v)).unwrap_or(0);
    p.insert(key.into(), answers[(now + 1) % answers.len()].0.into());
}

// ---------- the pages ----------

fn ask(label: impl Into<String>, a: Ask) -> Item {
    button(label, Act::Social(a))
}

/// Social's first page: the party, or making one.
pub fn page(focus: &Focus, settings: &Settings, info: &WorldInfo) -> Vec<Item> {
    let mut v = vec![];
    let live = &focus.live;
    for a in &live.asks {
        v.push(note(format!("{} asks to join you", a.name)));
        v.push(Item { label: "Let them in".into(), kind: Kind::Chip(Act::Social(Ask::Let(a.handle.clone(), true))) });
        v.push(Item { label: "Not now".into(), kind: Kind::Chip(Act::Social(Ask::Let(a.handle.clone(), false))) });
    }
    for i in &live.invites {
        let others: Vec<&str> = i.with.iter().filter(|n| **n != i.name).map(|n| n.as_str()).collect();
        v.push(note(if others.is_empty() { format!("{} invites you to a party", i.name) } else { format!("{} invites you to a party with {}", i.name, list(&others)) }));
        if !i.blocked.is_empty() {
            let b: Vec<&str> = i.blocked.iter().map(|n| n.as_str()).collect();
            v.push(note(format!("You've blocked {}, who's in it.", list(&b))));
        }
        v.push(Item { label: "Join the party".into(), kind: Kind::Chip(Act::Social(Ask::Do(Do::Answer { from: i.from.clone(), yes: true }))) });
        v.push(Item { label: "No thanks".into(), kind: Kind::Chip(Act::Social(Ask::Do(Do::Answer { from: i.from.clone(), yes: false }))) });
    }
    let Some(p) = &live.party else {
        v.push(note(format!("A party goes from game to game together, up to {MOST} friends. Whoever leads picks a game, and everyone goes.")));
        v.push(ask("Invite friends", Ask::Invites));
        return v;
    };
    if let Some(t) = p.trip.as_ref().filter(|t| t.stays) {
        v.push(ask(format!("Join the party in {}", t.to.name), Ask::Go));
    }
    for m in &p.members {
        let mut what = vec![];
        if p.leader.as_deref() == Some(m.handle.as_str()) {
            what.push("leads");
        }
        if !m.on {
            what.push("away");
        }
        v.push(go(m.name.clone(), Act::Social(Ask::Member(m.handle.clone())), what.join(", ")));
    }
    if !p.invited.is_empty() {
        let names: Vec<&str> = p.invited.iter().map(|i| i.name.as_str()).collect();
        v.push(note(format!("Waiting for {}", list(&names))));
    }
    if p.leads || p.open {
        v.push(ask("Invite friends", Ask::Invites));
    }
    if p.leads {
        v.push(go("Pick a game", Act::Discover(false), ""));
        if info.in_world && (info.joined || focus.shared.is_some()) {
            v.push(ask("Bring everyone here", Ask::Here));
        }
        v.push(Item { label: "Members can invite".into(), kind: Kind::Choice { act: Act::Social(Ask::Do(Do::Open { on: !p.open })), value: if p.open { "Yes" } else { "No" }.into(), colour: None } });
    }
    if info.in_world && !info.joined && focus.shared.is_none() && settings.share_worlds {
        v.push(ask("Host this world, just for us", Ask::Host));
    }
    if settings.chat {
        for l in p.lines.iter().rev().take(3).rev() {
            v.push(note(format!("{}: {}", l.name, crate::chat::hide(&l.text, settings))));
        }
        if settings.quick_lines_only() {
            for q in crate::chat::QUICK.iter().take(4) {
                v.push(Item { label: q.to_string(), kind: Kind::Chip(Act::Social(Ask::Do(Do::Say { text: q.to_string() }))) });
            }
        } else {
            let typed = focus.fields.get("partysay").cloned().unwrap_or_default();
            v.push(Item { label: "Say to the party".into(), kind: Kind::Field { key: "partysay".into(), value: typed.clone() } });
            v.push(ask("Send", Ask::Do(Do::Say { text: typed })));
        }
    }
    v.push(ask("Leave the party", Ask::Do(Do::Leave)));
    v
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [a] => a.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Friends to invite, whoever's on first.
pub fn invite_page(focus: &Focus) -> (String, Vec<Item>) {
    let mut v = vec![];
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    let party = focus.live.party.as_ref();
    let mut all: Vec<&Friend> = focus.live.friends.iter().filter(|f| !party.is_some_and(|p| p.members.iter().any(|m| m.handle == f.handle))).collect();
    all.sort_by_key(|f| !f.on);
    if all.is_empty() {
        v.push(note(if focus.live.friends.is_empty() { "Your friends show here once the market answers. Add some under Social." } else { "All your friends are in the party." }));
    }
    for f in all {
        let asked = party.is_some_and(|p| p.invited.iter().any(|i| i.handle == f.handle));
        let what = if asked { "invited".to_string() } else { doing(f) };
        v.push(go(f.name.clone(), Act::Social(Ask::Do(Do::Invite { handle: f.handle.clone() })), what));
    }
    v.push(button("Back", Act::Back));
    ("Invite to the party".into(), v)
}

/// One of the party.
pub fn member_page(focus: &Focus, handle: &str) -> (String, Vec<Item>) {
    let p = focus.live.party.clone().unwrap_or_default();
    let name = p.members.iter().find(|m| m.handle == handle).map_or(handle.to_string(), |m| m.name.clone());
    let mut v = vec![note(format!("{name} (@{handle})"))];
    if p.leads && p.leader.as_deref() != Some(handle) {
        v.push(ask("Make them the leader", Ask::Do(Do::Lead { handle: handle.into() })));
        v.push(ask("Take them out of the party", Ask::Do(Do::Remove { handle: handle.into() })));
    }
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    v.push(button("Back", Act::Back));
    (name, v)
}

/// The party's leaving: come along, or not.
pub fn trip_page(focus: &Focus) -> (String, Vec<Item>) {
    let t = focus.live.party.as_ref().and_then(|p| p.trip.clone()).unwrap_or_default();
    dialog(
        "The party's off",
        vec![note(format!("{} is taking the party to {}.", t.by, t.to.name)), note(format!("You go along in {}.", focus.trip_left.ceil() as i32))],
        ask("Go now", Ask::Go),
        vec![ask("Stay here", Ask::Stay)],
        &focus.status,
    )
}

/// What a friend's doing, in a word or two.
pub fn doing(f: &Friend) -> String {
    match (&f.playing, f.on, f.last_on) {
        (Some(p), ..) => format!("in {}", p.name),
        (None, true, _) => "on now".into(),
        (None, false, Some(at)) => {
            let ago = (crate::hosting::now() - at).max(0);
            match ago / 86400 {
                0 => "on today".into(),
                1 => "on yesterday".into(),
                n if n < 30 => format!("on {n} days ago"),
                _ => String::new(),
            }
        }
        _ => String::new(),
    }
}

/// A friend's own page: where they are, and what this player lets them see.
pub fn friend_items(focus: &Focus, handle: &str) -> Vec<Item> {
    let mut v = vec![];
    let Some(f) = focus.live.friend(handle) else { return v };
    let what = doing(f);
    if !what.is_empty() {
        v.push(note(format!("{} is {what}", f.name)));
    }
    if f.join {
        v.push(ask(if f.ask { "Ask to join them" } else { "Join them" }, Ask::Join(handle.into())));
    }
    if !focus.live.party.as_ref().is_some_and(|p| p.members.iter().any(|m| m.handle == handle) || !(p.leads || p.open)) {
        v.push(ask("Invite to the party", Ask::Do(Do::Invite { handle: handle.into() })));
    }
    v.push(yes("Close friend", f.close, Ask::Close(handle.into(), !f.close)));
    v.push(yes("Look offline to them", f.hidden, Ask::Hide(handle.into(), !f.hidden)));
    v
}

fn yes(label: &str, on: bool, a: Ask) -> Item {
    Item { label: label.into(), kind: Kind::Choice { act: Act::Social(a), value: if on { "Yes" } else { "No" }.into(), colour: None } }
}

/// Who may send this player private messages, here and in Settings.
pub fn inbox(settings: &Settings) -> Item {
    Item { label: "Who can send you private messages".into(), kind: Kind::Choice { act: Act::Social(Ask::Inbox), value: settings.inbox.says().into(), colour: None } }
}

/// The privacy page.
pub fn privacy_page(focus: &Focus, settings: &Settings) -> Vec<Item> {
    let mut v = vec![];
    if settings.young {
        v.push(note("Only your friends can send you private messages."));
    } else {
        v.push(inbox(settings));
    }
    match &focus.privacy {
        None => v.push(note("Asking the market...")),
        Some(p) => {
            v.push(yes("Appear offline", p.get("offline").and_then(|o| o.as_bool()).unwrap_or(false), Ask::Privacy("offline")));
            for (key, asked, answers) in QUESTIONS {
                if *key == "asks" && settings.young {
                    continue;
                }
                let now = p.get(*key).and_then(|x| x.as_str()).unwrap_or("");
                let said = answers.iter().find(|a| a.0 == now).map_or("Nobody", |a| a.1);
                v.push(Item { label: asked.to_string(), kind: Kind::Choice { act: Act::Social(Ask::Privacy(key)), value: said.into(), colour: None } });
            }
            if settings.young {
                v.push(note("Changing these needs a parent's PIN."));
            }
        }
    }
    v
}

// ---------- on the screen while playing ----------

#[derive(Component)]
pub struct Corner;

/// The party down the side while playing: who's in it, who leads, who's away.
pub fn corner(mut commands: Commands, fonts: Res<Fonts>, focus: Res<Focus>, settings: Res<Settings>, info: Res<WorldInfo>, mut q: Query<(&mut Text, &mut Visibility), With<Corner>>) {
    let Ok((mut text, mut vis)) = q.single_mut() else {
        if q.is_empty() {
            commands.spawn((
                Corner,
                Text::new(""),
                TextFont { font: fonts.ui.clone().into(), font_size: FontSize::Px(14.0), ..default() },
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
                TextLayout::justify(Justify::Right),
                Node { position_type: PositionType::Absolute, right: px(18), top: percent(44), ..default() },
                Visibility::Hidden,
                Pickable::IGNORE,
            ));
        }
        return;
    };
    let shown = corner_text(&focus.live, settings.streamer);
    let show = !shown.is_empty() && info.in_world && focus.screen == Screen::Playing;
    vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    if text.0 != shown {
        text.0 = shown;
    }
}

fn corner_text(live: &View, streamer: bool) -> String {
    let Some(p) = live.with_others() else { return String::new() };
    let mut out = vec!["PARTY".to_string()];
    for (i, m) in p.members.iter().enumerate() {
        let name = if streamer { format!("Friend {}", i + 1) } else { m.name.clone() };
        let mark = if !m.on { " (away)" } else if p.leader.as_deref() == Some(m.handle.as_str()) { " (leads)" } else { "" };
        out.push(format!("{name}{mark}"));
    }
    out.join("\n")
}

/// A player with friends and a party, as the market tells it.
#[cfg(test)]
pub fn sample() -> View {
    serde_json::from_value(serde_json::json!({
        "seen": 4,
        "friends": [
            { "handle": "kes", "name": "Kestrel", "on": true, "last_on": null, "in": { "name": "Sky Wars", "key": "base:skywars" }, "join": true, "ask": true, "close": true, "hidden": false },
            { "handle": "wren", "name": "Wren", "on": false, "last_on": 5, "in": null, "join": false, "ask": false, "close": false, "hidden": false }
        ],
        "party": { "members": [{ "handle": "me", "name": "Me", "young": false, "on": true }, { "handle": "kes", "name": "Kestrel", "young": false, "on": false }], "leader": "me", "leads": true, "open": false, "young": false, "invited": [{ "handle": "wren", "name": "Wren" }],
            "trip": { "id": 9, "to": { "kind": "official", "address": "wss://a", "world": "skywars", "code": "", "name": "Sky Wars", "key": "base:skywars", "all_ages": true, "max": 8, "rounds": true }, "by": "Me", "mine": true, "in": 7, "stays": false },
            "lines": [{ "n": 1, "handle": "kes", "name": "Kestrel", "text": "hello" }] },
        "invites": [], "asks": [], "let_in": []
    }))
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_markets_answer_reads() {
        let v = sample();
        assert_eq!(v.friends_in("base:skywars"), 1);
        let p = v.with_others().unwrap();
        let t = p.trip.as_ref().unwrap();
        assert_eq!((t.to.name.as_str(), t.left, t.mine), ("Sky Wars", 7, true));
        assert_eq!(way(&t.to.place), Some(Act::JoinOfficialGame("wss://a".into(), "skywars".into())));
        assert_eq!(corner_text(&v, false), "PARTY\nMe (leads)\nKestrel (away)");
        assert!(!corner_text(&v, true).contains("Kestrel"));
        assert_eq!(serde_json::to_value(Do::Stay { on: true }).unwrap(), serde_json::json!({ "do": "stay", "on": true }));
        assert_eq!(serde_json::to_value(Do::Leave).unwrap(), serde_json::json!({ "do": "leave" }));
    }

    /// Everyone types to their party, and nobody's phone number goes along.
    #[test]
    fn a_partys_lines_are_typed_and_looked_at_first() {
        use crate::chat::{NOT_SENT, QUICK, QUICK_ONLY};
        let grown = Settings::default();
        let mut kid = Settings { young: true, ..default() };
        for s in [&grown, &kid] {
            assert_eq!(say(s, " meet by the well "), Ok("meet by the well".into()));
        }
        assert_eq!(say(&grown, "ring 555-123-4567"), Ok("ring ************".into()));
        for bad in ["ring 555-123-4567", "oh shit", "I live at 12 Oak Street", "add me on discord"] {
            assert_eq!(say(&kid, bad), Err(NOT_SENT), "{bad}");
        }
        let mut focus = Focus::default();
        focus.live = sample();
        focus.live.party.as_mut().unwrap().young = true;
        let types = |focus: &Focus, s: &Settings| page(focus, s, &WorldInfo::default()).iter().any(|i| matches!(&i.kind, Kind::Field { key, .. } if key == "partysay"));
        assert!(types(&focus, &grown) && types(&focus, &kid));
        kid.young_quick_lines = true;
        assert!(!types(&focus, &kid), "a parent can keep them to quick lines");
        assert_eq!(say(&kid, "hello there"), Err(QUICK_ONLY));
        assert!(say(&kid, QUICK[0]).is_ok());
    }

    #[test]
    fn privacy_answers_turn_round() {
        let mut p = serde_json::Map::new();
        p.insert("join".into(), "ask".into());
        turn(&mut p, "join");
        assert_eq!(p["join"], "close");
        turn(&mut p, "join");
        turn(&mut p, "join");
        assert_eq!(p["join"], "all");
        turn(&mut p, "offline");
        assert_eq!(p["offline"], true);
    }

    /// A leader's own pick takes the party; a join a server showed them the
    /// way to is theirs alone, and only that once.
    #[test]
    fn the_way_a_server_shows_a_leader_is_no_new_trip() {
        let mut app = App::new();
        app.init_resource::<Acts>().init_resource::<Focus>().init_resource::<Line>().init_resource::<Settings>().init_resource::<Net>().init_resource::<WorldInfo>().init_resource::<ShareJobs>().add_systems(Update, acts);
        *app.world_mut().resource_mut::<Settings>() = Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), ..default() };
        let mut v = sample();
        v.party.as_mut().unwrap().leads = true;
        app.world_mut().resource_mut::<Focus>().live = v;
        let to = Act::JoinAddress("wss://a/w/47128".into());
        app.world_mut().resource_mut::<Net>().shown = Some("wss://a/w/47128".into());
        app.world_mut().resource_mut::<Acts>().0.push(to.clone());
        app.update();
        assert_eq!(app.world().resource::<Acts>().0, vec![to.clone()], "they go on");
        assert!(app.world().resource::<Focus>().status.is_empty());
        app.update();
        assert!(app.world().resource::<Acts>().0.is_empty());
        assert_eq!(app.world().resource::<Focus>().status, "Taking the party...");
    }
}
