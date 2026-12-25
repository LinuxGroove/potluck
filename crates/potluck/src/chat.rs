//! Chat in a world. Every line goes through the world's host, so chat works
//! in a friend's world on a LAN with no internet as well as on a server.
//! The host tidies and filters each line, keeps anyone from flooding it,
//! holds younger players to quick lines, and sends a short history to
//! whoever joins. Places go in chat too: share where you are, and it shows
//! on everyone's map to go to or keep.
//!
//! Lines are shaped for a bridge to another chat later (the LinuxGroove
//! Fluxer server): each says where it came from (`Source`), `Line::may_leave`
//! says whether it may go out of the world, and `Chat::inbox` takes lines
//! from outside. Nothing crosses to or from a younger player: their lines
//! stay in the world, and bridged lines never reach their games.
//!
//! A line that starts with a slash is a command (`commands.rs`): a private
//! message, going somewhere, switching to survival or creative.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::PathBuf;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::net::{Net, Role};
use crate::settings::Settings;
use crate::ui::{Fonts, Focus, Screen, WorldInfo, DIM, GOLD, INK, MINT};

/// The longest line, in letters.
pub const MAX_LEN: usize = 160;
/// How wide the chat screen is, at the bottom left over the world.
pub const WIDTH: f32 = 600.0;

/// The panel's width at a window's height: it scales as every menu does.
pub fn width(window_height: f32) -> f32 {
    WIDTH * crate::ui::draw::scale(window_height)
}
/// Lines each game keeps.
const KEEP: usize = 100;
/// Lines a player gets when they join.
const HISTORY: usize = 30;
/// At most this many lines in this many seconds from one player.
const RATE: (usize, f64) = (5, 8.0);
/// Lines shown over the world while playing, and for how long.
const FEED: usize = 6;
const FEED_SECS: f64 = 12.0;

/// What younger players say (and anyone can, with a pad and no typing).
pub use potluck_catalog::QUICK;

/// A place shared in chat.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub at: [i32; 3],
}

/// Who a private line is for (`/msg`), as the host knows them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct To {
    pub id: u32,
    pub name: String,
}

/// Who a line is from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Source {
    /// A player in this world, by their id here.
    Player(u32),
    /// A creation, by its id: always shown as from the creation.
    Creation(String),
    /// Another chat linked to this world, by its name ("Fluxer").
    Bridge(String),
    /// The world itself.
    World,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Line {
    /// The host's number for it, in order.
    pub id: u64,
    pub name: String,
    pub from: Source,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Said by a younger player: it stays in the world.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub young: bool,
    /// For one player only (`/msg`): only they and whoever sent it see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<To>,
    /// Unix seconds.
    pub at: i64,
}

impl Line {
    /// Whether it may go out of the world, to a bridge: players' own lines
    /// to everyone, never a younger player's.
    pub fn may_leave(&self) -> bool {
        matches!(self.from, Source::Player(_)) && !self.young && self.to.is_none()
    }

    /// Whether a younger player's game may show it: anything but a bridge's
    /// or a private line.
    pub fn for_young(&self) -> bool {
        !matches!(self.from, Source::Bridge(_)) && self.to.is_none()
    }

    /// Whether this player sees it: lines to everyone, and private lines
    /// they sent or got.
    pub fn shown_to(&self, me: u32) -> bool {
        self.to.as_ref().is_none_or(|t| t.id == me || self.from == Source::Player(me))
    }

    /// The name as chat shows it.
    pub fn who(&self) -> String {
        match &self.from {
            Source::Creation(_) => format!("{} (a creation)", self.name),
            Source::Bridge(on) => format!("{} on {on}", self.name),
            _ => self.name.clone(),
        }
    }

    /// The name as this player's chat shows it: private lines say who
    /// they're between.
    pub fn who_for(&self, me: u32) -> String {
        match &self.to {
            Some(t) if self.from == Source::Player(me) => format!("You to {}", t.name),
            Some(_) if self.from == Source::World => self.name.clone(),
            Some(_) => format!("{} to you", self.name),
            None => self.who(),
        }
    }

    /// The words as chat shows them.
    pub fn words(&self) -> String {
        match &self.place {
            Some(p) if self.text.is_empty() => format!("shared {} ({}, {}, {}), on your map", p.name, p.at[0], p.at[1], p.at[2]),
            Some(p) => format!("{} · {} ({}, {}, {}), on your map", self.text, p.name, p.at[0], p.at[1], p.at[2]),
            None => self.text.clone(),
        }
    }
}

/// What a player asks to say.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Say {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// Words chat hides, from `assets/chat_words.txt`: whole words, and words
/// starting with a listed one (`word*`), after folding look-alikes.
pub struct Words {
    whole: HashSet<String>,
    starts: Vec<String>,
}

impl Words {
    pub fn parse(text: &str) -> Words {
        let mut w = Words { whole: HashSet::new(), starts: vec![] };
        for line in text.lines() {
            let l = line.split('#').next().unwrap_or("").trim().to_lowercase();
            if l.is_empty() {
                continue;
            }
            match l.strip_suffix('*') {
                Some(p) => w.starts.push(fold(p)),
                None => {
                    w.whole.insert(fold(&l));
                }
            }
        }
        w
    }

    fn listed(&self, word: &str) -> bool {
        let f = fold(word);
        self.whole.contains(&f) || self.starts.iter().any(|s| f.starts_with(s.as_str()))
    }

    /// The text with every listed word starred out.
    pub fn mask(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String| {
            if !word.is_empty() {
                if self.listed(word) {
                    out.extend(word.chars().map(|_| '*'));
                } else {
                    out.push_str(word);
                }
                word.clear();
            }
        };
        for c in text.chars() {
            if c.is_alphanumeric() || "@$".contains(c) {
                word.push(c);
            } else {
                flush(&mut word, &mut out);
                out.push(c);
            }
        }
        flush(&mut word, &mut out);
        out
    }
}

impl Default for Words {
    fn default() -> Self {
        Words::parse(include_str!("../../../assets/chat_words.txt"))
    }
}

/// Lower case with number and symbol stand-ins turned back into letters and
/// runs of a letter squashed, as the market's checks fold words.
fn fold(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        let c = match c {
            '0' => 'o',
            '1' | '!' => 'i',
            '3' => 'e',
            '4' | '@' => 'a',
            '5' | '$' => 's',
            '7' => 't',
            c => c,
        };
        if out.chars().last() != Some(c) {
            out.push(c);
        }
    }
    out
}

/// One line's words tidied: no control characters, single spaces, cut to
/// `MAX_LEN` letters.
pub fn tidy(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_LEN).collect()
}

/// Chat on this game: the lines seen here, what this player said, and on
/// the host, what it needs to keep order.
#[derive(Resource)]
pub struct Chat {
    /// Lines seen here, oldest first, with when they arrived (seconds since
    /// the game started), for fading them out.
    pub lines: VecDeque<(Line, f64)>,
    /// What this game's own player said, for the host.
    pub out: Vec<Say>,
    /// What this player said to their party, for `party::tick`.
    pub party: Vec<String>,
    /// Lines from outside the world (a bridge), for the host to pass on.
    pub inbox: Vec<Line>,
    /// Lines that may leave the world, for a bridge to take, oldest first.
    pub outbox: VecDeque<Line>,
    /// A server writes every line here as JSON, one a line, for its operator.
    pub log: Option<PathBuf>,
    next: u64,
    /// When each player last spoke (the host's), for keeping order.
    said: HashMap<u32, VecDeque<f64>>,
    words: Words,
    /// The world the lines are from (`Library::world`).
    world: u32,
    /// This game's player is younger: lines from outside the world stay hidden.
    pub young: bool,
    /// A parent turned chat off on this game: nothing shows.
    pub muted: bool,
    /// This game's player, by their id in the world, for private lines.
    pub me: u32,
    /// Who last sent each player a private line (the host's), for `/r`.
    pub replies: HashMap<u32, u32>,
    /// This player asked the host where someone is (`/tp NAME`), and the
    /// answers, with where ops sent this player.
    pub asked: bool,
    pub found: Vec<crate::commands::Going>,
    /// Everyone in the world by name, and whether this player is an op, for
    /// tab completion (kept up to date by `run`).
    pub names: Vec<String>,
    pub op: bool,
    /// The next number for a line only this game shows (`note`).
    local: u64,
    /// Commands from a server's staff (the fleet console), run as an op
    /// would: (number, line); and what each said back.
    pub console: Vec<(u64, String)>,
    pub console_replies: Vec<(u64, String)>,
    /// Lines from a server's staff for everyone here.
    pub broadcasts: Vec<String>,
}

/// The console's number as a speaker: never a player's.
pub const CONSOLE: u32 = u32::MAX - 7;

impl Default for Chat {
    fn default() -> Self {
        Chat {
            lines: VecDeque::new(),
            out: vec![],
            party: vec![],
            inbox: vec![],
            outbox: VecDeque::new(),
            log: None,
            next: 1,
            said: HashMap::new(),
            words: Words::default(),
            world: 0,
            young: false,
            muted: false,
            me: 1,
            replies: HashMap::new(),
            asked: false,
            found: vec![],
            names: vec![],
            op: false,
            local: 1 << 62,
            console: vec![],
            console_replies: vec![],
            broadcasts: vec![],
        }
    }
}

/// Who's speaking, as the host knows them.
pub struct Speaker<'a> {
    pub id: u32,
    pub name: &'a str,
    pub young: bool,
}

impl Chat {
    /// The host's word on a line a player asked to say: the line, or why not.
    pub fn hear(&mut self, who: Speaker, say: Say, allowed: bool, now: f64) -> Result<Line, String> {
        if !allowed {
            return Err("Chat is off in this world.".into());
        }
        let mut text = tidy(&say.text);
        let place = match say.place {
            Some(p) => {
                let inside = crate::world::Voxels::inside(p.at[0], p.at[1].clamp(crate::world::MIN_Y, crate::world::WY - 1), p.at[2]);
                if !inside {
                    return Err("That place isn't in this world.".into());
                }
                let name: String = tidy(&p.name).chars().take(32).collect();
                Some(Place { name: self.words.mask(if name.is_empty() { "A place" } else { &name }), at: p.at })
            }
            None => None,
        };
        if text.is_empty() && place.is_none() {
            return Err(String::new());
        }
        // younger players say quick lines, which need no filter
        if who.young && !text.is_empty() && !QUICK.contains(&text.as_str()) {
            return Err("Younger players chat with quick lines.".into());
        }
        self.slow(who.id, now)?;
        text = self.words.mask(&text);
        let line = Line { id: self.take_id(), name: who.name.chars().take(20).collect(), from: Source::Player(who.id), text, place, young: who.young, to: None, at: crate::hosting::now() };
        Ok(line)
    }

    /// Keeps anyone from flooding chat (or commands): a few at a time.
    pub fn slow(&mut self, id: u32, now: f64) -> Result<(), String> {
        let times = self.said.entry(id).or_default();
        while times.front().is_some_and(|t| now - t > RATE.1) {
            times.pop_front();
        }
        if times.len() >= RATE.0 {
            return Err("Slow down a little: a few lines at a time.".into());
        }
        times.push_back(now);
        Ok(())
    }

    /// The host's next number for a line.
    pub fn take_id(&mut self) -> u64 {
        self.next += 1;
        self.next - 1
    }

    /// The words with listed ones starred out.
    pub fn mask(&self, text: &str) -> String {
        self.words.mask(text)
    }

    /// A line only this game's player sees, from the game itself: what
    /// `/help` says.
    pub fn note(&mut self, who: &str, words: &str, now: f64) {
        self.local += 1;
        let line = Line { id: self.local, name: who.into(), from: Source::World, text: words.into(), place: None, young: false, to: Some(To { id: self.me, name: String::new() }), at: crate::hosting::now() };
        self.lines.push_back((line, now));
        if self.lines.len() > KEEP {
            self.lines.pop_front();
        }
    }

    /// A line from outside the world, numbered by this host.
    pub fn bridged(&mut self, mut line: Line) -> Line {
        line.id = self.take_id();
        line.text = self.words.mask(&tidy(&line.text));
        line.young = false;
        line.place = None;
        line.to = None;
        line
    }

    /// What Tab goes by for this game's player.
    pub fn command_words(&self) -> crate::commands::Words<'_> {
        crate::commands::Words { players: &self.names, op: self.op, cheats: true, everyone: false }
    }

    /// Keeps a line seen here.
    pub fn keep(&mut self, line: Line, now: f64) {
        if self.lines.iter().any(|(l, _)| l.id == line.id && l.at == line.at && l.text == line.text) {
            return;
        }
        if let Some(path) = &self.log {
            write_log(path, &line);
        }
        if line.may_leave() {
            self.outbox.push_back(line.clone());
            if self.outbox.len() > KEEP {
                self.outbox.pop_front();
            }
        }
        self.lines.push_back((line, now));
        if self.lines.len() > KEEP {
            self.lines.pop_front();
        }
    }

    /// The last lines, for someone joining: never private ones, and
    /// younger players don't get a bridge's.
    pub fn history(&self, young: bool) -> Vec<Line> {
        let shown: Vec<&Line> = self.lines.iter().map(|(l, _)| l).filter(|l| l.to.is_none() && (!young || l.for_young())).collect();
        shown[shown.len().saturating_sub(HISTORY)..].iter().map(|l| (*l).clone()).collect()
    }

    /// Hides these words (one a line, as `assets/chat_words.txt`) instead.
    pub fn use_words(&mut self, list: &str) {
        self.words = Words::parse(list);
    }

    /// The lines this game's player sees, oldest first.
    pub fn seen(&self) -> impl DoubleEndedIterator<Item = &(Line, f64)> {
        self.lines.iter().filter(|(l, _)| !self.muted && l.shown_to(self.me) && (!self.young || l.for_young() || l.from == Source::World))
    }

    /// Places others shared lately, newest first: (line id, who, place).
    pub fn places(&self, me: u32) -> Vec<(u64, String, Place)> {
        self.seen().rev().filter_map(|(l, _)| l.place.clone().filter(|_| l.from != Source::Player(me)).map(|p| (l.id, l.name.clone(), p))).take(8).collect()
    }
}

fn write_log(path: &std::path::Path, line: &Line) {
    // keep it to a few megabytes: the older half moves aside
    if std::fs::metadata(path).is_ok_and(|m| m.len() > 4 << 20) {
        let _ = std::fs::rename(path, path.with_extension("old.jsonl"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", serde_json::to_string(line).unwrap_or_default());
    }
}

/// Chat each frame: on the host (or alone), what players said becomes lines
/// for everyone; on a guest, what this player said goes to the host and
/// the host's lines arrive.
#[allow(clippy::too_many_arguments)]
pub fn run(
    time: Res<Time>,
    mut chat: ResMut<Chat>,
    mut net: ResMut<Net>,
    settings: Option<Res<Settings>>,
    lib: Res<crate::creations::Library>,
    mut toasts: ResMut<crate::ui::Toasts>,
    mut heard: ResMut<crate::sound::Heard>,
    me: Option<Res<crate::player::Me>>,
    mut scripts: ResMut<crate::script::Scripts>,
    mut clock: ResMut<crate::render::Clock>,
) {
    let now = time.elapsed_secs_f64();
    // a new world starts its chat afresh
    if chat.world != lib.world {
        chat.world = lib.world;
        chat.lines.clear();
        chat.said.clear();
    }
    let young = settings.as_ref().is_some_and(|s| s.young);
    let muted = settings.as_ref().is_some_and(|s| !s.chat);
    (chat.young, chat.muted, chat.me) = (young, muted, net.my_id);
    let name = settings.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    // who tab completion offers
    chat.names = net.remote_players().iter().map(|p| p.name.clone()).chain(me.as_ref().map(|_| name.chars().take(20).collect())).filter(|n: &String| !n.trim().is_empty()).collect();
    chat.op = net.op() && !matches!(net.role, Role::Solo);
    let before = chat.lines.back().map(|(l, _)| l.id);
    match &net.role {
        Role::Client(_) => {
            for say in std::mem::take(&mut chat.out) {
                if !muted {
                    net.say(&say);
                }
            }
            for line in net.take_chat() {
                if muted || young && !line.for_young() {
                    continue;
                }
                chat.keep(line, now);
            }
            let found = net.take_found();
            chat.found.extend(found);
        }
        _ => {
            let allowed = net.rules().is_none_or(|r| r.chat);
            let mine = std::mem::take(&mut chat.out);
            let mut says: Vec<(u32, Say)> = if me.is_some() && !muted { mine.into_iter().map(|s| (net.my_id, s)).collect() } else { vec![] };
            says.extend(net.take_says());
            // the console speaks as the server's own player would, one line a frame
            let console = if me.is_none() && !chat.console.is_empty() { Some(chat.console.remove(0)) } else { None };
            if let Some((_, line)) = &console {
                let text = if line.trim_start().starts_with('/') { line.clone() } else { format!("/{}", line.trim()) };
                says.push((CONSOLE, Say { text, place: None }));
            }
            let toasts_before = toasts.0.len();
            let owner = me.as_ref().map(|_| net.my_id).or(console.as_ref().map(|_| CONSOLE));
            // everyone here, for commands that name someone
            let here: Vec<crate::commands::Player> = if says.iter().any(|(_, s)| s.text.trim_start().starts_with('/')) {
                let mut all: Vec<_> = net.remote_players().iter().map(|p| crate::commands::Player { id: p.id, name: p.name.clone(), young: p.young || p.quiet, pos: p.pos, op: net.op_of(p.id), ai: p.ai.then(|| p.ai_goal.clone()) }).collect();
                if let Some(me) = &me {
                    all.push(crate::commands::Player { id: net.my_id, name: name.chars().take(20).collect(), young, pos: me.pos, op: true, ai: None });
                }
                if console.is_some() {
                    all.push(crate::commands::Player { id: CONSOLE, name: "Console".into(), young: false, pos: Vec3::ZERO, op: true, ai: None });
                }
                all
            } else {
                vec![]
            };
            let mut lines = vec![];
            let mut private = vec![];
            let mut answers = vec![];
            for (pid, say) in says {
                let own = owner == Some(pid);
                let (who, is_young) = if pid == CONSOLE { ("Console".to_string(), false) } else if own { (name.clone(), young) } else { (net.name_of(pid).unwrap_or_default(), net.young_of(pid)) };
                let who = Speaker { id: pid, name: &who, young: is_young };
                let private = say.text.split_whitespace().next().is_some_and(|w| matches!(w.to_ascii_lowercase().as_str(), "/msg" | "/r"));
                let said = if private && net.quiet_of(pid) {
                    Err("Private messages are off while you're incognito.".into())
                } else if say.text.trim_start().starts_with('/') {
                    let kept = |id: u32| net.kept_of(id);
                    let can_fly = |id: u32| net.op_of(id) || net.fly_of(id).unwrap_or_else(|| !net.kept_of(id).unwrap_or_else(|| scripts.in_survival(id)));
                    crate::commands::host(&mut chat, who, &say.text, &here, owner, &kept, &can_fly, allowed, now).map(|a| answers.extend(a))
                } else {
                    chat.hear(who, say, allowed, now).map(|line| lines.push(line))
                };
                match said {
                    Ok(()) => {}
                    Err(why) if why.is_empty() => {}
                    Err(why) if own => toasts.push(why),
                    Err(why) => net.tell(pid, &why),
                }
            }
            for answer in answers {
                use crate::commands::Answer;
                match answer {
                    Answer::Private(line) => private.push(line),
                    Answer::Go { who, going } if owner == Some(who) => chat.found.push(going),
                    Answer::Go { who, going } => net.send_to(who, crate::net::Msg::Found { name: going.name, at: going.at.to_array(), by: going.by }),
                    // the host's own player is always an op, and never kept
                    Answer::Powers { who, .. } if owner == Some(who) => {}
                    Answer::Powers { who, op, kept } => net.set_powers(who, op, kept),
                    Answer::Fly { who, allowed } if owner == Some(who) => {
                        let _ = allowed;
                    }
                    Answer::Fly { who, allowed } => net.set_fly(who, allowed),
                    Answer::Vital { to, by, feed } => {
                        let who = here.iter().find(|p| p.id == to).map(|p| p.name.clone()).unwrap_or_default();
                        let survival = net.kept_of(to).unwrap_or_else(|| scripts.in_survival(to));
                        let text = if !survival {
                            format!("{who} is in creative: they're always well.")
                        } else {
                            scripts.command(to, if feed { "feed" } else { "heal" });
                            format!("{} {who}.", if feed { "Fed" } else { "Healed" })
                        };
                        if owner == Some(by) {
                            toasts.push(text);
                        } else {
                            net.tell(by, &text);
                        }
                    }
                    Answer::Kit { to, by } => {
                        let who = here.iter().find(|p| p.id == to).map(|p| p.name.clone()).unwrap_or_default();
                        let survival = net.kept_of(to).unwrap_or_else(|| scripts.in_survival(to));
                        let text = if !survival {
                            format!("{who} is in creative: they have everything already.")
                        } else {
                            let got = scripts.give_kit(to);
                            if got.is_empty() {
                                format!("There's no kit to give {who}, or no room for it.")
                            } else {
                                if to != by {
                                    let line = format!("Your starting kit: {}.", got.join(", "));
                                    if owner == Some(to) {
                                        toasts.push(line);
                                    } else {
                                        net.tell(to, &line);
                                    }
                                }
                                format!("Gave {who} the kit: {}.", got.join(", "))
                            }
                        };
                        if owner == Some(by) {
                            toasts.push(text);
                        } else {
                            net.tell(by, &text);
                        }
                    }
                    Answer::Give { to, thing, n, by } => {
                        let who = here.iter().find(|p| p.id == to).map(|p| p.name.clone()).unwrap_or_default();
                        let what = crate::items::name(thing);
                        let survival = net.kept_of(to).unwrap_or_else(|| scripts.in_survival(to));
                        let text = if !survival {
                            format!("{who} is in creative: they have everything already.")
                        } else {
                            match scripts.give_to(to, thing, n) {
                                0 => format!("{who} has no room for {what}."),
                                got if got < n => format!("Gave {who} {got} {what}: that's all that fit."),
                                got => {
                                    if to != by {
                                        let from = here.iter().find(|p| p.id == by).map(|p| p.name.clone()).unwrap_or_default();
                                        let line = format!("{from} gave you {got} {what}.");
                                        if owner == Some(to) {
                                            toasts.push(line);
                                        } else {
                                            net.tell(to, &line);
                                        }
                                    }
                                    format!("Gave {who} {got} {what}.")
                                }
                            }
                        };
                        if owner == Some(by) {
                            toasts.push(text);
                        } else {
                            net.tell(by, &text);
                        }
                    }
                    Answer::Time { who, how } => {
                        use crate::commands::{ticks_of, TimeHow};
                        let text = match how {
                            TimeHow::Query => format!("The time is {} of {}.", ticks_of(clock.time), crate::commands::DAY_TICKS as u32),
                            TimeHow::Set(t) | TimeHow::Add(t) => {
                                let to = if matches!(how, TimeHow::Add(_)) { (clock.time + t).rem_euclid(1.0) } else { t };
                                clock.time = to;
                                scripts.set_day(to);
                                net.broadcast_time(to);
                                format!("The time is {}.", ticks_of(to))
                            }
                        };
                        if owner == Some(who) {
                            toasts.push(text);
                        } else {
                            net.tell(who, &text);
                        }
                    }
                    Answer::Weather { who, kind, strength, seconds } => {
                        // MC picks a while when none is said: ten to twenty minutes
                        let seconds = seconds.unwrap_or(600.0 + (now * 1000.0).fract() as f32 * 600.0);
                        scripts.hold_weather(kind, strength, seconds);
                        let word = if kind == crate::sky::Kind::Storm { "thunder" } else { kind.name() };
                        let text = format!("The weather is {word} for {} minutes.", (seconds / 60.0).ceil() as u32);
                        if owner == Some(who) {
                            toasts.push(text);
                        } else {
                            net.tell(who, &text);
                        }
                    }
                    Answer::Season { who, how } => {
                        use crate::commands::SeasonHow;
                        let text = match how {
                            SeasonHow::Set(s) => {
                                scripts.lock_season(Some(s));
                                format!("The season is {} until /season set auto.", s.name())
                            }
                            SeasonHow::Auto => {
                                scripts.lock_season(None);
                                "The seasons go by the days again.".to_string()
                            }
                            SeasonHow::Query => {
                                let s = scripts.sky();
                                format!("It's {}{}.", s.season.name(), if scripts.season_locked().is_some() { ", held" } else { "" })
                            }
                        };
                        if owner == Some(who) {
                            toasts.push(text);
                        } else {
                            net.tell(who, &text);
                        }
                    }
                    Answer::AiControl { who, how } => {
                        let text = net.ai_control(how);
                        if owner == Some(who) {
                            toasts.push(text);
                        } else {
                            net.tell(who, &text);
                        }
                    }
                    Answer::Home { who } => scripts.command(who, "home"),
                    Answer::Find { who } => scripts.command(who, "find"),
                    Answer::Portal { who, to } => net.portal_asks.push((who, to)),
                    Answer::Worlds { who } => {
                        let text = match net.rules().and_then(|r| r.link.clone()) {
                            Some(link) => {
                                let (list, ..) = link.views(net.young_of(who), net.op_of(who));
                                let words: Vec<String> = list.iter().map(|v| {
                                    let how = if v.here { "you're here".to_string() } else if v.state.word().is_empty() { format!("{} playing", v.players) } else { format!("{} playing, {}", v.players, v.state.word()) };
                                    format!("{} ({how})", v.name)
                                }).collect();
                                if words.is_empty() { "This server has no other worlds.".into() } else { format!("Worlds: {}. /world NAME goes there.", words.join(", ")) }
                            }
                            None => "This server has one world.".into(),
                        };
                        if owner == Some(who) {
                            toasts.push(text);
                        } else {
                            net.tell(who, &text);
                        }
                    }
                    Answer::Tell { who, text } if owner == Some(who) => toasts.push(text),
                    Answer::Tell { who, text } => net.tell(who, &text),
                }
            }
            // a private line goes to the one it's for and back to who sent it;
            // the host keeps it too, for a server's log, never for joiners
            for line in private {
                let ends = [if let Source::Player(id) = line.from { Some(id) } else { None }, line.to.as_ref().map(|t| t.id)];
                for pid in ends.into_iter().flatten().filter(|p| Some(*p) != owner) {
                    net.send_chat_to(pid, vec![line.clone()]);
                }
                chat.keep(line, now);
            }
            for line in std::mem::take(&mut chat.inbox) {
                let line = chat.bridged(line);
                lines.push(line);
            }
            // from the server's staff: a line in chat and a word over the world
            for text in std::mem::take(&mut chat.broadcasts) {
                let text: String = tidy(&text).chars().take(200).collect();
                if text.is_empty() {
                    continue;
                }
                net.broadcast_toast(&text);
                lines.push(Line { id: chat.take_id(), name: "Server".into(), from: Source::World, text, place: None, young: false, to: None, at: crate::hosting::now() });
            }
            // what the console's command said back
            if let Some((n, _)) = console {
                let from = toasts_before.min(toasts.0.len());
                let said: Vec<String> = toasts.0.drain(from..).map(|(t, _)| t).collect();
                chat.console_replies.push((n, if said.is_empty() { "Done.".into() } else { said.join("\n") }));
            }
            for line in lines {
                net.send_chat(&line);
                // the host keeps every line (for joiners and a bridge); its own
                // player sees only theirs to see
                chat.keep(line, now);
            }
            // whoever just joined gets the last few lines
            for pid in net.take_welcomed() {
                let history = chat.history(net.young_of(pid));
                net.send_chat_to(pid, history);
            }
        }
    }
    // a soft sound for a line from someone else
    let fresh = chat.lines.back().filter(|(l, _)| Some(l.id) != before && l.from != Source::Player(net.my_id) && l.shown_to(net.my_id) && (!young || l.for_young()));
    if let Some((l, _)) = fresh.filter(|_| me.is_some() && !muted) {
        // a little higher for a private line
        let pitch = if l.to.is_some() { 1.7 } else { 1.4 };
        heard.0.push(crate::sound::Play { name: "pop".into(), at: None, volume: 0.12, pitch, caption: Some(String::new()) });
    }
}

// ---------- on the screen ----------

/// The words of a private line, over the world.
const WHISPER: Color = Color::srgb(1.0, 0.7, 0.86);

/// A name's colour in chat: the same hue as the player's shirt.
pub fn name_color(line: &Line) -> Color {
    match &line.from {
        Source::Player(id) => Color::hsl((*id as f32 * 67.0) % 360.0, 0.7, 0.72),
        Source::Creation(_) => GOLD,
        Source::Bridge(_) => Color::srgb(0.72, 0.62, 1.0),
        Source::World => DIM,
    }
}

#[derive(Component)]
pub struct Feed;
/// A line over the world: its id and when it came.
#[derive(Component)]
pub struct FeedLine(u64, f64);
/// One coloured part of a line, at full strength.
#[derive(Component)]
pub struct FeedSpan(Color);

pub fn spawn_feed(mut commands: Commands) {
    // by touch the Move stick is in that corner, so it's over it
    let (top, bottom) = if crate::touch::on() { (px(120), Val::Auto) } else { (Val::Auto, px(18)) };
    commands.spawn((
        Feed,
        Node { position_type: PositionType::Absolute, left: px(18), top, bottom, max_width: percent(27), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexStart, row_gap: px(4), ..default() },
        Pickable::IGNORE,
        Visibility::Hidden,
    ));
}

/// Lines over the world while playing, fading out after a while; a menu
/// (and the chat screen, which shows them itself) hides them.
#[allow(clippy::too_many_arguments)]
pub fn draw_feed(
    mut commands: Commands,
    time: Res<Time>,
    chat: Res<Chat>,
    focus: Res<Focus>,
    (info, settings): (Res<WorldInfo>, Res<Settings>),
    fonts: Res<Fonts>,
    mut feed: Query<(Entity, &mut Visibility), With<Feed>>,
    rows: Query<(Entity, &FeedLine, &Children)>,
    kids: Query<&Children, Without<FeedLine>>,
    mut colors: Query<(&FeedSpan, Option<&mut TextColor>, Option<&mut BackgroundColor>)>,
) {
    let Ok((root, mut vis)) = feed.single_mut() else { return };
    let show = info.in_world && !settings.streamer && matches!(focus.screen, Screen::Playing | Screen::Panel);
    *vis = if show { Visibility::Inherited } else { Visibility::Hidden };
    let now = time.elapsed_secs_f64();
    let fresh: Vec<&(Line, f64)> = chat.seen().filter(|(_, t)| now - t < FEED_SECS + 2.0).collect();
    let fresh = &fresh[fresh.len().saturating_sub(FEED)..];
    let shown: Vec<u64> = rows.iter().map(|(_, l, _)| l.0).collect();
    let want: Vec<u64> = fresh.iter().map(|(l, _)| l.id).collect();
    if shown != want {
        for (e, _, _) in &rows {
            commands.entity(e).despawn();
        }
        for (line, t) in fresh {
            let row = commands
                .spawn((
                    FeedLine(line.id, *t),
                    Node { padding: UiRect::axes(px(8), px(3)), border_radius: BorderRadius::all(px(6)), ..default() },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
                    FeedSpan(Color::srgba(0.0, 0.0, 0.0, 0.45)),
                ))
                .with_children(|r| {
                    let name = name_color(line);
                    let words = if line.place.is_some() { MINT } else if line.to.is_some() { WHISPER } else { INK };
                    r.spawn((Text::new(format!("{}  ", line.who_for(chat.me))), TextFont { font: fonts.ui.clone().into(), font_size: FontSize::Px(15.0), ..default() }, TextColor(name), FeedSpan(name)))
                        .with_child((TextSpan::new(line.words()), TextFont { font: fonts.ui.clone().into(), font_size: FontSize::Px(15.0), ..default() }, TextColor(words), FeedSpan(words)));
                })
                .id();
            commands.entity(root).add_child(row);
        }
        return;
    }
    // older lines fade
    for (e, l, names) in &rows {
        let a = (1.0 - ((now - l.1 - FEED_SECS) / 2.0).clamp(0.0, 1.0)) as f32;
        // the row, its name and the words under the name
        let mut all = vec![e];
        for n in names {
            all.push(*n);
            all.extend(kids.get(*n).into_iter().flatten().copied());
        }
        for e in all {
            if let Ok((s, text, bg)) = colors.get_mut(e) {
                let c = s.0.with_alpha(s.0.alpha() * a);
                // a Text is a Node too, so it has a background of its own:
                // colour the words, or the row's background, never both
                if let Some(mut t) = text {
                    t.0 = c;
                } else if let Some(mut b) = bg {
                    b.0 = c;
                }
            }
        }
    }
}

/// What the chat screen shows: the last lines, as (name, its colour, words).
pub fn screen_lines(chat: &Chat, n: usize) -> Vec<(String, [u8; 3], String)> {
    let all: Vec<&(Line, f64)> = chat.seen().collect();
    all[all.len().saturating_sub(n)..]
        .iter()
        .map(|(l, _)| {
            let c = name_color(l).to_srgba();
            (l.who_for(chat.me), [(c.red * 255.0) as u8, (c.green * 255.0) as u8, (c.blue * 255.0) as u8], l.words())
        })
        .collect()
}

/// Lines the chat screen shows at most.
const SCREEN_LINES: usize = 12;

/// Opens chat, if this player may chat.
pub fn open(focus: &mut Focus, settings: &Settings, toasts: &mut crate::ui::Toasts) {
    if !settings.chat {
        toasts.push("A parent turned chat off.");
        return;
    }
    focus.status.clear();
    focus.go(Screen::Chat);
}

/// T or Enter (D-pad up on a pad) opens chat while playing, and a slash
/// opens it with one typed, for a command.
pub fn keys(c: Res<crate::input::Controls>, mut focus: ResMut<Focus>, info: Res<WorldInfo>, settings: Res<Settings>, mut toasts: ResMut<crate::ui::Toasts>) {
    if (c.chat || c.slash) && focus.playing() && info.in_world {
        open(&mut focus, &settings, &mut toasts);
        if c.slash && focus.screen == Screen::Chat && !settings.young {
            focus.fields.insert("say".into(), "/".into());
        }
    }
}

/// The chat screen's items: the last lines, a field to type in (with a pad,
/// the keyboard on the screen), quick lines and sharing where you are.
pub fn fill(mut focus: ResMut<Focus>, chat: Res<Chat>, net: Res<Net>, settings: Res<Settings>) {
    if focus.screen != Screen::Chat {
        return;
    }
    let v = items(&focus, &chat, net.chat_allowed(), &settings);
    focus.made = ("Chat".into(), v);
}

/// What the chat screen shows, with chat `allowed` in this world.
pub fn items(focus: &Focus, chat: &Chat, allowed: bool, settings: &Settings) -> Vec<crate::ui::Item> {
    use crate::ui::{button, field, note, Act, Item, Kind};
    let mut v = vec![];
    if focus.fields.contains_key("picks") && settings.chat && allowed {
        // the selector: the options for the word being typed
        let typed = focus.fields.get("say").cloned().unwrap_or_default();
        let (_, options) = crate::commands::candidates(&typed, &chat.command_words());
        v.push(note("Pick one"));
        for o in options {
            v.push(Item { label: o.clone(), kind: Kind::Chip(Act::Pick(o)) });
        }
        v.push(button("Back", Act::Pick(String::new())));
        return v;
    }
    if !settings.chat {
        v.push(note("A parent turned chat off."));
    } else if !allowed {
        v.push(note("Chat is off in this world."));
    } else {
        // while others watch, what people say stays off the screen
        let lines = if settings.streamer { vec![] } else { screen_lines(&chat, SCREEN_LINES) };
        if settings.streamer {
            v.push(note("Streamer mode hides what's said. Yours still goes to everyone in this world."));
        } else if lines.is_empty() {
            v.push(note("Nobody's said anything yet. Lines go to everyone in this world."));
        }
        for (who, color, words) in lines {
            v.push(Item { label: who, kind: Kind::Line { color, words } });
        }
        if !settings.young {
            let typed = focus.fields.get("say").cloned().unwrap_or_default();
            v.push(field("Say something, or /help", "say", typed.clone()));
            // Send stays first after the field: Enter in the field does the button after it
            v.push(button("Send", Act::Say(typed.clone())));
            v.push(note("Or a quick line"));
        } else {
            v.push(note("Quick lines"));
        }
        for q in QUICK {
            v.push(Item { label: q.to_string(), kind: Kind::Chip(Act::Say(q.to_string())) });
        }
        v.push(button("Share where I am", Act::SharePlace));
        if !focus.status.is_empty() {
            v.push(note(focus.status.clone()));
        }
    }
    v.push(button("Close", Act::Resume));
    v
}

/// Keeps this player in the mode the world keeps them in, and gives them
/// their own back when it stops (leaving, say). Settings' Survival switch
/// flips back too, with a word on why.
pub fn keep_mode(kept: Option<bool>, settings: &mut Settings, toasts: &mut crate::ui::Toasts) {
    match kept {
        Some(survival) if settings.survival != survival => {
            settings.own_survival.get_or_insert(settings.survival);
            settings.survival = survival;
            toasts.push(crate::commands::kept_line(survival));
        }
        None if settings.own_survival.is_some() => settings.survival = settings.own_survival.take().unwrap_or(settings.survival),
        _ => {}
    }
}

/// What chat's buttons do: saying something (or a command), and sharing
/// where you are; and going to whoever the host found for `/tp NAME`.
#[allow(clippy::too_many_arguments)]
pub fn acts(
    time: Res<Time>,
    mut acts: ResMut<crate::ui::Acts>,
    mut focus: ResMut<Focus>,
    mut chat: ResMut<Chat>,
    mut me: ResMut<crate::player::Me>,
    mut settings: ResMut<Settings>,
    info: Res<WorldInfo>,
    mut travel: ResMut<crate::waypoints::Travel>,
    net: Res<Net>,
    mut toasts: ResMut<crate::ui::Toasts>,
    mut watching: Local<bool>,
) {
    use crate::ui::Act;
    // a mini game has this player watching, or lets them play again
    let turned = net.watching() != *watching;
    if turned {
        *watching = net.watching();
        settings.spectator = *watching;
        toasts.push(if *watching { "You're watching: you float, and nobody sees you." } else { "You're back in the game." });
    }
    let kept = net.kept();
    if kept.map_or(settings.own_survival.is_some(), |s| s != settings.survival) {
        // going to watch or coming back has said so already
        let mut unsaid = crate::ui::Toasts::default();
        keep_mode(kept, &mut settings, if turned || *watching { &mut unsaid } else { &mut toasts });
    }
    let trips = net.trip_rules(settings.survival);
    let fly = net.may_fly(settings.survival);
    if me.can_fly != fly {
        me.can_fly = fly;
    }
    if !chat.found.is_empty() {
        crate::commands::found(&mut chat, trips, &me, &mut travel, &mut toasts);
    }
    let mut rest = vec![];
    for act in std::mem::take(&mut acts.0) {
        match act {
            Act::OpenChat if info.in_world => open(&mut focus, &settings, &mut toasts),
            Act::Say(text) => {
                let text = tidy(&text);
                focus.fields.remove("say");
                focus.go(Screen::Playing);
                if text.starts_with('/') {
                    // alone, there's nobody to be an op among
                    let op = net.op() && !matches!(net.role, crate::net::Role::Solo);
                    let here = crate::commands::Here { chat: &mut chat, settings: &mut settings, me: &mut me, travel: &mut travel, toasts: &mut toasts, trips, op, kept: net.kept(), fly, cheats: net.cheats_here(), now: time.elapsed_secs_f64() };
                    crate::commands::local(&text, here);
                } else if !text.is_empty() {
                    chat.out.push(Say { text, place: None });
                }
            }
            Act::Complete => {
                use crate::commands::Tab;
                let text = focus.fields.get("say").cloned().unwrap_or_default();
                let words = chat.command_words();
                match crate::commands::tab(&text, &words) {
                    Tab::Text(t) => {
                        focus.fields.insert("say".into(), t);
                    }
                    Tab::Pick => {
                        focus.fields.insert("picks".into(), "1".into());
                        focus.sel = 1;
                    }
                    Tab::Nothing => toasts.push("Nothing to complete here."),
                }
            }
            Act::Pick(choice) => {
                focus.fields.remove("picks");
                if !choice.is_empty() {
                    let text = focus.fields.get("say").cloned().unwrap_or_default();
                    let words = chat.command_words();
                    focus.fields.insert("say".into(), crate::commands::picked(&text, &words, &choice));
                }
                // back on the field
                let v = items(&focus, &chat, net.chat_allowed(), &settings);
                focus.sel = v.iter().position(|i| matches!(i.kind, crate::ui::Kind::Field { .. })).unwrap_or(0);
            }
            Act::SharePlace => {
                let at = me.pos.floor().as_ivec3();
                chat.out.push(Say { text: String::new(), place: Some(Place { name: format!("{}'s spot", settings.name), at: at.to_array() }) });
                focus.go(Screen::Playing);
            }
            other => rest.push(other),
        }
    }
    acts.0 = rest;
}
