//! Chat in a world. Every line goes through the world's host, so chat works
//! in a friend's world on a LAN with no internet as well as on a server.
//! The host tidies and filters each line, keeps anyone from flooding it,
//! sends nothing of a younger player's that the filter flags, and sends a
//! short history to whoever joins. Places go in chat too: share where you
//! are, and it shows on everyone's map to go to or keep.
//!
//! Lines are shaped for a bridge to another chat later (the LinuxGroove
//! Fluxer server): each says where it came from (`Source`), `Line::may_leave`
//! says whether it may go out of the world, and `Chat::inbox` takes lines
//! from outside. Nothing crosses to or from a younger player: their lines
//! stay in the world, and bridged lines never reach their games.
//!
//! A line that starts with a slash is a command (`commands.rs`): a private
//! message, going somewhere, switching to survival or creative.

use std::collections::{HashMap, VecDeque};
use std::f32::consts::FRAC_PI_2;
use std::io::Write;
use std::path::PathBuf;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::net::{Net, Role};
use crate::settings::{Inbox, Settings};
use crate::ui::{Fonts, Focus, Screen, WorldInfo, DIM, GOLD, INK, MINT};

/// The longest line, in letters.
pub const MAX_LEN: usize = 160;
/// The longest command, in letters.
pub const MAX_COMMAND: usize = 1024;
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
/// And this many commands.
const COMMAND_RATE: (usize, f64) = (20, 10.0);
/// Lines shown over the world while playing, and for how long.
const FEED: usize = 6;
const FEED_SECS: f64 = 12.0;

/// What younger players say (and anyone can, with a pad and no typing).
pub use potluck_catalog::{contact, QUICK};
use contact::{join_spelled, personal};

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

/// A line's words, and its place's name, as they were before the filter.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Plain {
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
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
    /// What was typed, where the filter hid some of it (PROTOCOL 97): only
    /// for players who turned the filter off, never sent to a younger one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain: Option<Plain>,
    /// Unix seconds.
    pub at: i64,
}

impl Line {
    /// Whether it may go out of the world, to a bridge: players' own lines
    /// to everyone, never a younger player's.
    pub fn may_leave(&self) -> bool {
        matches!(self.from, Source::Player(_)) && !self.young && self.to.is_none()
    }

    /// Whether a younger player's game may show it: anything but a bridge's.
    /// Private lines reach them only from `friends` (`fine_for`).
    pub fn for_young(&self) -> bool {
        !matches!(self.from, Source::Bridge(_))
    }

    /// Whether a private line to `me` is from someone they take them from:
    /// `allowed`, or whoever it likes when it's not from a player.
    pub fn from_allowed(&self, me: u32, allowed: &std::collections::HashSet<u32>) -> bool {
        self.to.is_none() || !matches!(self.from, Source::Player(id) if id != me && !allowed.contains(&id))
    }

    /// Whether the younger player `me` takes it from the host: their own
    /// game's word on private lines too, whatever the host let through.
    pub fn fine_for(&self, me: u32, friends: &std::collections::HashSet<u32>) -> bool {
        self.for_young() && (self.to.is_none() || matches!(self.from, Source::Player(id) if id == me || friends.contains(&id)))
    }

    /// The line with only its filtered words, for a younger player's game
    /// and for going out of the world.
    pub fn filtered(&self) -> Line {
        Line { plain: None, ..self.clone() }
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

/// Words and phrases chat hides, from `assets/chat_words.txt`: whole words,
/// and words starting with a listed one (`word*`), after folding look-alikes.
pub struct Words {
    listed: Vec<Vec<Hidden>>,
}

/// One word of the list, as its letters and the fewest of each in a row.
struct Hidden {
    runs: Vec<(char, usize)>,
    starts: bool,
}

impl Hidden {
    fn is(&self, word: &[(char, usize)]) -> bool {
        (if self.starts { word.len() >= self.runs.len() } else { word.len() == self.runs.len() }) && self.runs.iter().zip(word).all(|(a, b)| a.0 == b.0 && b.1 >= a.1)
    }
}

impl Words {
    pub fn parse(text: &str) -> Words {
        let mut listed = vec![];
        for line in text.lines() {
            let l = line.split('#').next().unwrap_or("").trim();
            // doubled letters count only where the line asks for them
            let (doubled, l) = l.strip_prefix('=').map_or((false, l), |l| (true, l));
            let phrase: Vec<Hidden> = l
                .split_whitespace()
                .map(|w| {
                    let (w, starts) = w.strip_suffix('*').map_or((w, false), |w| (w, true));
                    Hidden { runs: fold(w).into_iter().map(|(c, n)| (c, if doubled { n } else { 1 })).collect(), starts }
                })
                .filter(|e| !e.runs.is_empty())
                .collect();
            if !phrase.is_empty() {
                listed.push(phrase);
            }
        }
        Words { listed }
    }

    /// The text with every listed word starred out, and phrases whose words
    /// have only a little between them.
    pub fn mask(&self, text: &str) -> String {
        let mut chars: Vec<char> = text.chars().collect();
        // an exclamation mark inside a word may stand for a letter ("sh!t")
        // or end one ("wow!this"), so it's read both ways
        if text.contains('!') {
            self.star(&mut chars, true);
        }
        self.star(&mut chars, false);
        chars.into_iter().collect()
    }

    fn star(&self, chars: &mut [char], marks: bool) {
        // where each word starts and ends
        let mut words: Vec<(usize, usize, Vec<(char, usize)>)> = vec![];
        let mut from = None;
        for i in 0..=chars.len() {
            let letter = |i: usize| chars.get(i).is_some_and(|c| c.is_alphanumeric() || "@$".contains(*c));
            let inside = letter(i) || marks && from.is_some() && chars.get(i) == Some(&'!') && letter(i + 1);
            match (inside, from) {
                (true, None) => from = Some(i),
                (false, Some(f)) => {
                    words.push((f, i, fold(&chars[f..i].iter().collect::<String>())));
                    from = None;
                }
                _ => {}
            }
        }
        // a phrase goes on over up to three marks or spaces, but not past
        // the end of a sentence or a comma
        let near = |gap: &[char]| gap.len() <= 3 && !gap.windows(2).any(|g| ".,;:?!".contains(g[0]) && g[1].is_whitespace());
        let mut hide = vec![];
        for at in 0..words.len() {
            for phrase in &self.listed {
                let Some(said) = words.get(at..at + phrase.len()) else { continue };
                if phrase.iter().zip(said).all(|(e, w)| e.is(&w.2)) && said.windows(2).all(|w| near(&chars[w[0].1..w[1].0])) {
                    hide.extend(said.iter().map(|w| w.0..w.1));
                }
            }
        }
        for h in hide {
            chars[h].fill('*');
        }
    }
}

impl Default for Words {
    fn default() -> Self {
        Words::parse(include_str!("../../../assets/chat_words.txt"))
    }
}

/// The game's own list, whatever list a world has.
static LIST: std::sync::LazyLock<Words> = std::sync::LazyLock::new(Words::default);

/// Said when a younger player types in a game whose parent keeps them to quick lines.
pub const QUICK_ONLY: &str = "Use a quick line, or ask a parent to let you type.";

/// Why a younger player's line stays with them: others' are starred out,
/// theirs aren't sent at all.
pub const NOT_SENT: &str = "That wasn't sent: no bad words, phone numbers, addresses or links.";

/// Whether a younger player can't send this by the game's own list, whatever
/// a world's says: a party's lines go round the world.
pub fn flagged(text: &str) -> bool {
    LIST.mask(text) != text || contact::has(text) || personal(text) || {
        let joined = join_spelled(text);
        joined != text && LIST.mask(&joined) != joined
    }
}

/// The game's own list, for words that come round the world's host (a
/// party's, through the market): hidden unless this player shows them.
/// Phone numbers and addresses are hidden whatever they chose.
pub fn hide(text: &str, settings: &Settings) -> String {
    let text = contact::mask(text);
    if settings.hides_words() { LIST.mask(&text) } else { text }
}

/// A word's letters and how many of each in a row: lower case, with number
/// and symbol stand-ins turned back into letters.
fn fold(s: &str) -> Vec<(char, usize)> {
    let mut out: Vec<(char, usize)> = vec![];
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
        match out.last_mut() {
            Some((l, n)) if *l == c => *n += 1,
            _ => out.push((c, 1)),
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

/// A command's line with no control characters, its spaces as typed. One
/// that's too long stays too long, for the host to say so.
pub fn tidy_command(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_COMMAND + 1).collect();
    clean.trim().to_string()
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
    /// Commands this game's own player typed, for the host.
    pub commands: Vec<String>,
    /// The command log's page, and what an undo from it would do.
    pub page: Option<crate::cmdlog::Page>,
    pub would: Option<crate::logpage::Would>,
    /// What the host said they do on this game (`commands::own`).
    pub doing: Vec<crate::commands::Do>,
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
    /// When each player last ran a command (the host's).
    ran: HashMap<u32, VecDeque<f64>>,
    words: Words,
    /// This game's player turned the filter off: lines show as typed.
    pub unfiltered: bool,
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
    /// This player asked the host to go somewhere (`/tp`), and the
    /// answers, with where ops sent this player.
    pub asked: bool,
    pub found: Vec<crate::commands::Going>,
    /// Everyone in the world by name, and whether this player is an op, for
    /// tab completion (kept up to date by `run`).
    pub names: Vec<String>,
    /// The kinds of creature here, and when to look again.
    pub kinds: Vec<String>,
    /// The scores, teams, tags and functions here by name, where it's
    /// hosted: an op in someone else's world types them whole.
    pub kept: crate::commands::marks::Names,
    pub(crate) kinds_at: f64,
    pub op: bool,
    /// It's this player's own world.
    pub owner: bool,
    /// A Potluck developer's powers are on for them here, and when to ask
    /// the market again.
    pub staff: bool,
    /// The creations here this player made, as the host says (`Do::Makes`).
    pub makes: Vec<String>,
    /// When the host last looked who made what runs here.
    told_makes: f64,
    pub vouch_at: f64,
    /// `/staff on` lines waiting for the market's word on this player (an
    /// empty one only asks again).
    pub vouch: Vec<String>,
    pub cheats: bool,
    /// The next number for a line only this game shows (`note`).
    local: u64,
    /// Commands from a server's staff (the fleet console), run as an op
    /// would: (number, line); and what each said back.
    pub console: Vec<(u64, String)>,
    pub console_replies: Vec<(u64, String)>,
    /// Lines from a server's staff for everyone here.
    pub broadcasts: Vec<String>,
    /// What's being looked for in the command log, and for whom.
    pub looking: Vec<Looking>,
    /// Commands still changing blocks, the oldest first (the host's), and
    /// what `/undo` has shown to whom.
    pub work: VecDeque<crate::commands::undo::Work>,
    pub undoing: HashMap<u32, crate::commands::undo::Shown>,
    /// The functions there are, and those running.
    pub functions: crate::commands::functions::Functions,
    /// The commands creations here have of their own, those this game's own
    /// player is offered, and when to look again.
    pub made: std::sync::Arc<crate::commands::made::Commands>,
    pub offered: crate::commands::made::Commands,
    made_at: f64,
}

/// Someone waiting for what `/log` finds.
pub struct Looking {
    pub who: u32,
    /// The console's line it answers.
    pub console: Option<u64>,
    pub found: std::sync::Mutex<std::sync::mpsc::Receiver<crate::cmdlog::Shown>>,
}

/// Where the numbers of lines only this game shows start.
const LOCAL: u64 = 1 << 62;

/// The console's number as a speaker: never a player's.
pub const CONSOLE: u32 = u32::MAX - 7;

impl Default for Chat {
    fn default() -> Self {
        Chat {
            page: None,
            would: None,
            lines: VecDeque::new(),
            out: vec![],
            commands: vec![],
            doing: vec![],
            party: vec![],
            kept: Default::default(),
            kinds: vec![],
            kinds_at: 0.0,
            staff: false,
            makes: vec![],
            told_makes: 0.0,
            vouch_at: 0.0,
            vouch: vec![],
            inbox: vec![],
            outbox: VecDeque::new(),
            log: None,
            next: 1,
            said: HashMap::new(),
            ran: HashMap::new(),
            words: Words::default(),
            unfiltered: false,
            world: 0,
            young: false,
            muted: false,
            me: 1,
            replies: HashMap::new(),
            asked: false,
            found: vec![],
            names: vec![],
            op: false,
            owner: false,
            cheats: true,
            local: LOCAL,
            console: vec![],
            console_replies: vec![],
            broadcasts: vec![],
            looking: vec![],
            work: VecDeque::new(),
            undoing: HashMap::new(),
            functions: Default::default(), made: Default::default(), offered: Default::default(), made_at: 0.0,
        }
    }
}

/// Who's speaking, as the host knows them.
#[derive(Clone, Copy)]
pub struct Speaker<'a> {
    pub id: u32,
    pub name: &'a str,
    pub young: bool,
}

impl Chat {
    /// Tests send more commands than anyone could type.
    #[cfg(test)]
    pub fn ran_nothing(&mut self) {
        self.ran.clear();
    }

    /// The host's word on a line a player asked to say: the line, or why not.
    pub fn hear(&mut self, who: Speaker, say: Say, allowed: bool, now: f64) -> Result<Line, String> {
        if !allowed {
            return Err("Chat is off in this world.".into());
        }
        let mut text = tidy(&say.text);
        let mut typed = Plain { text: String::new(), place: String::new() };
        let place = match say.place {
            Some(p) => {
                let inside = crate::world::Voxels::inside(p.at[0], p.at[1].clamp(crate::world::MIN_Y, crate::world::WY - 1), p.at[2]);
                if !inside {
                    return Err("That place isn't in this world.".into());
                }
                let name: String = tidy(&p.name).chars().take(32).collect();
                typed.place = if name.is_empty() { "A place".into() } else { name };
                Some(Place { name: self.mask(&typed.place), at: p.at })
            }
            None => None,
        };
        if text.is_empty() && place.is_none() {
            return Err(String::new());
        }
        self.slow(who.id, now)?;
        // a younger player's line with a hidden word in it goes to nobody
        if who.young && (self.flags(&text) || self.flags(&typed.place)) {
            return Err(NOT_SENT.into());
        }
        // nobody's filter setting shows a phone number or an address, so what
        // was typed doesn't keep one either
        typed.text = contact::mask(&text);
        typed.place = contact::mask(&typed.place);
        text = self.words.mask(&typed.text);
        let hidden = text != typed.text || place.as_ref().is_some_and(|p| p.name != typed.place);
        let plain = hidden.then_some(typed);
        let line = Line { id: self.take_id(), name: who.name.chars().take(20).collect(), from: Source::Player(who.id), text, place, young: who.young, to: None, plain, at: crate::hosting::now() };
        Ok(line)
    }

    /// Keeps anyone from flooding chat: a few at a time.
    pub fn slow(&mut self, id: u32, now: f64) -> Result<(), String> {
        one_more(self.said.entry(id).or_default(), RATE, now).then_some(()).ok_or_else(|| "Slow down a little: a few lines at a time.".into())
    }

    /// And commands, which have a count of their own.
    pub fn slow_command(&mut self, id: u32, now: f64) -> Result<(), String> {
        one_more(self.ran.entry(id).or_default(), COMMAND_RATE, now).then_some(()).ok_or_else(|| "Slow down a little: a few commands at a time.".into())
    }

    /// The host's next number for a line.
    pub fn take_id(&mut self) -> u64 {
        self.next += 1;
        self.next - 1
    }

    /// The words with listed ones, phone numbers and addresses starred out.
    pub fn mask(&self, text: &str) -> String {
        self.words.mask(&contact::mask(text))
    }

    /// Whether a younger player can't send this: what the filter would hide,
    /// and what could say who or where they are.
    pub fn flags(&self, text: &str) -> bool {
        self.hides(text) || flagged(text)
    }

    /// Whether the filter would hide any of it, by this world's list or the
    /// game's own, which a world's may leave words out of.
    pub fn hides(&self, text: &str) -> bool {
        contact::has(text) || self.words.mask(text) != text || LIST.mask(text) != text || {
            let joined = join_spelled(text);
            joined != text && (self.words.mask(&joined) != joined || LIST.mask(&joined) != joined)
        }
    }

    /// Words as everyone gets them, and as typed where the list hid some.
    /// A phone number or an address is in neither.
    pub fn filter(&self, text: &str) -> (String, Option<Plain>) {
        let text = contact::mask(text);
        let masked = self.words.mask(&text);
        let plain = (masked != text).then(|| Plain { text, place: String::new() });
        (masked, plain)
    }

    /// A line as this game's player reads it: as typed when they turned the
    /// filter off, and otherwise with this game's own list over the host's,
    /// which may be shorter. What the game itself says stays as it is.
    pub fn read(&self, line: &Line) -> Line {
        let mut l = line.filtered();
        match &line.plain {
            Some(p) if self.unfiltered && !self.young => {
                l.text = p.text.clone();
                if let Some(at) = &mut l.place {
                    at.name = p.place.clone();
                }
            }
            _ if self.unfiltered && !self.young || l.id > LOCAL => {}
            _ => {
                l.text = self.words.mask(&l.text);
                if let Some(at) = &mut l.place {
                    at.name = self.words.mask(&at.name);
                }
            }
        }
        // a changed host may not have
        if matches!(l.from, Source::Player(_) | Source::Bridge(_)) && l.id <= LOCAL {
            l.text = contact::mask(&l.text);
            if let Some(at) = &mut l.place {
                at.name = contact::mask(&at.name);
            }
        }
        l
    }

    /// A line only this game's player sees, from the game itself: what
    /// `/help` says.
    pub fn note(&mut self, who: &str, words: &str, now: f64) {
        self.local += 1;
        let line = Line { id: self.local, name: who.into(), from: Source::World, text: words.into(), place: None, young: false, to: Some(To { id: self.me, name: String::new() }), plain: None, at: crate::hosting::now() };
        self.lines.push_back((line, now));
        if self.lines.len() > KEEP {
            self.lines.pop_front();
        }
    }

    /// A line from outside the world, numbered by this host.
    pub fn bridged(&mut self, mut line: Line) -> Line {
        line.id = self.take_id();
        (line.text, line.plain) = self.filter(&tidy(&line.text));
        line.young = false;
        line.place = None;
        line.to = None;
        line
    }

    /// What Tab goes by for this game's player.
    pub fn command_words(&self) -> crate::commands::Words<'_> {
        crate::commands::Words { players: &self.names, op: self.op, owner: self.owner, staff: self.staff, maker: !self.makes.is_empty(), cheats: self.cheats, creatures: &self.kinds, everyone: false, given: None, kept: &self.kept }
    }

    /// Keeps a line seen here.
    pub fn keep(&mut self, line: Line, now: f64) {
        if self.lines.iter().any(|(l, _)| l.id == line.id && l.at == line.at && l.text == line.text) {
            return;
        }
        // what a younger player typed is free text that may hold personal
        // details: a world doesn't keep it (quick lines are a known list)
        if let Some(path) = self.log.as_ref().filter(|_| !line.young || QUICK.contains(&line.text.as_str())) {
            write_log(path, &line);
        }
        if line.may_leave() {
            self.outbox.push_back(line.filtered());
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
        self.lines.iter().filter(|(l, _)| !self.muted && l.shown_to(self.me) && (!self.young || l.for_young()))
    }

    /// Places others shared lately, newest first: (line id, who, place).
    pub fn places(&self, me: u32) -> Vec<(u64, String, Place)> {
        self.seen().rev().filter_map(|(l, _)| l.place.clone().filter(|_| l.from != Source::Player(me)).map(|_| self.read(l)).and_then(|l| l.place.map(|p| (l.id, l.name, p)))).take(8).collect()
    }
}

/// Counts one more of something now, unless there were `rate` of them lately.
fn one_more(times: &mut VecDeque<f64>, rate: (usize, f64), now: f64) -> bool {
    while times.front().is_some_and(|t| now - t > rate.1) {
        times.pop_front();
    }
    let room = times.len() < rate.0;
    if room {
        times.push_back(now);
    }
    room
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
    log: Res<crate::cmdlog::CommandLog>,
    mut voxels: ResMut<crate::world::Voxels>,
    current: Option<Res<crate::worlds::Current>>,
    mut herd: ResMut<crate::creatures::Herd>,
) {
    let now = time.elapsed_secs_f64();
    // a new world starts its chat afresh
    if chat.world != lib.world {
        chat.world = lib.world;
        chat.lines.clear();
        chat.said.clear();
        chat.ran.clear();
        chat.staff = false;
        chat.makes.clear();
        chat.vouch.clear();
        // what a command had done by then is in the world that was left
        chat.work.drain(..).for_each(|w| drop(w.end()));
        chat.undoing.clear();
        chat.functions.leave();
        chat.made_at = 0.0;
    }
    if chat.staff && now >= chat.vouch_at {
        chat.vouch_at = now + crate::commands::VOUCH_AGAIN;
        chat.vouch.push(String::new());
    }
    net.end_staff();
    // who made what runs here, for their games to know what they may type
    if now >= chat.told_makes {
        chat.told_makes = now + 2.0;
        for line in net.tell_makers(&lib) {
            info!("{line}");
            if me.is_some() {
                toasts.push(line);
            }
        }
    }
    let young = settings.as_ref().is_some_and(|s| s.young);
    let muted = settings.as_ref().is_some_and(|s| !s.chat);
    (chat.young, chat.muted, chat.me) = (young, muted, net.my_id);
    chat.unfiltered = settings.as_ref().is_some_and(|s| !s.hides_words());
    let name = settings.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    // who tab completion offers
    chat.names = net.remote_players().iter().map(|p| p.name.clone()).chain(me.as_ref().map(|_| name.chars().take(20).collect())).filter(|n: &String| !n.trim().is_empty()).collect();
    (chat.op, chat.owner, chat.cheats) = (net.op(), net.owns(), net.cheats_here());
    if now >= chat.made_at {
        use crate::commands::made::{Asker, Commands};
        chat.made_at = now + 1.0;
        let to = Asker { op: net.owns() || chat.op, staff: chat.staff, own: me.is_some(), owner: net.owns(), young, makes: &chat.makes };
        let client = matches!(net.role, crate::net::Role::Client(_));
        // a world's own are known where it's hosted, and need cheats
        let none = crate::commands::own::Own::default();
        chat.offered = Commands::of(&lib, if client || !net.cheats { &none } else { &scripts.own }, Some(&to));
    }
    // and which creatures: a guest's game knows those it can see
    if (chat.op || chat.staff || !chat.makes.is_empty()) && now >= chat.kinds_at {
        chat.kinds_at = now + 2.0;
        chat.kinds = scripts.kind_names();
        if matches!(net.role, Role::Client(_)) {
            chat.kinds = herd.bodies.values().filter(|b| chat.op || chat.staff || chat.makes.contains(&b.creation)).map(|b| potluck_commands::plain(&b.kind).replace(' ', "_")).collect();
            chat.kinds.sort();
            chat.kinds.dedup();
            chat.kept = Default::default();
        } else {
            chat.functions.look(&lib, &scripts.own, &log, now);
            chat.kept = scripts.shared.lock().unwrap().marks().names();
            let functions = chat.functions.names();
            chat.kept.0.insert("functions", functions);
        }
    }
    let before = chat.lines.back().map(|(l, _)| l.id);
    match &net.role {
        Role::Client(_) => {
            for say in std::mem::take(&mut chat.out) {
                if !muted {
                    net.say(&say);
                }
            }
            for line in std::mem::take(&mut chat.commands) {
                net.command(&line, me.as_ref().map_or(0.0, |m| m.pitch));
            }
            for line in net.take_chat() {
                if muted || young && !line.fine_for(net.my_id, &net.pals.here) || settings.as_ref().is_some_and(|s| s.inbox() != Inbox::Anyone) && !line.from_allowed(net.my_id, &net.pals.here) {
                    continue;
                }
                chat.keep(line, now);
            }
            let found = net.take_found();
            chat.found.extend(found);
            let doing = net.take_doing();
            chat.doing.extend(doing);
        }
        _ => {
            let allowed = net.rules().is_none_or(|r| r.chat);
            let mine = std::mem::take(&mut chat.out);
            let mut says: Vec<(u32, Say)> = if me.is_some() && !muted { mine.into_iter().map(|s| (net.my_id, s)).collect() } else { vec![] };
            says.extend(net.take_says());
            let mut lines = vec![];
            for (pid, say) in says {
                let own = me.is_some() && pid == net.my_id;
                let (who, is_young) = if own { (name.clone(), young) } else { (net.name_of(pid).unwrap_or_default(), net.young_of(pid)) };
                match chat.hear(Speaker { id: pid, name: &who, young: is_young }, say, allowed, now) {
                    Ok(line) => lines.push(line),
                    Err(why) if why.is_empty() => {}
                    Err(why) if own => toasts.push(why),
                    Err(why) => net.tell(pid, &why),
                }
            }
            let mine = std::mem::take(&mut chat.commands);
            let mut asked: Vec<(u32, String, f32)> = me.as_ref().map(|m| mine.into_iter().map(|l| (net.my_id, l, m.pitch)).collect()).unwrap_or_default();
            asked.extend(net.take_commands());
            // the console runs them as the server's own player would, one a frame
            let console = if me.is_none() && !chat.console.is_empty() { Some(chat.console.remove(0)) } else { None };
            if let Some((_, line)) = &console {
                asked.push((CONSOLE, if line.trim_start().starts_with('/') { line.clone() } else { format!("/{}", line.trim()) }, 0.0));
            }
            let console_line = console.as_ref().map(|c| c.0);
            if !asked.is_empty() {
                chat.functions.look(&lib, &scripts.own, &log, now);
                chat.made = std::sync::Arc::new(crate::commands::made::Commands::of(&lib, &scripts.own, None));
            }
            let made_here = chat.made.clone();
            let toasts_before = toasts.0.len();
            for (pid, line, pitch) in asked {
                let console = pid == CONSOLE;
                let owner = if console { Some(CONSOLE) } else { me.as_ref().map(|_| net.my_id) };
                let mut here = everyone(&net, &scripts, me.as_deref().map(|m| (m, name.as_str(), settings.as_deref())), console);
                if let Some(p) = here.iter_mut().find(|p| p.id == pid && pitch.is_finite()) {
                    p.way.1 = pitch.clamp(-FRAC_PI_2, FRAC_PI_2);
                }
                // a creation's own maker may do some of what an op does, to what's its
                let made = net.makes(pid, &lib);
                if let Some(p) = here.iter_mut().find(|p| p.id == pid) {
                    p.makes.clone_from(&made);
                }
                if let Some(i) = here.iter().position(|p| p.id == pid && !p.may_run()).filter(|_| !made.is_empty()) {
                    here[i].scope = Some(crate::commands::scope::Scope::new(pid, made, &voxels.arena, &here));
                }
                let line = tidy_command(&line);
                let flood = if console { Ok(()) } else { chat.slow_command(pid, now) };
                let sender = here.iter().find(|p| p.id == pid).map(|p| p.name.clone()).unwrap_or_default();
                let who = Speaker { id: pid, name: &sender, young: if owner == Some(pid) { !console && young } else { net.young_of(pid) } };
                // ores a server keeps to itself are no secret to a Potluck developer
                let staff = here.iter().any(|p| p.id == pid && p.staff);
                // what everyone may do isn't a cheat for a guest who's no op
                let cheats = net.cheats || !here.iter().any(|p| p.id == pid && p.may_run());
                let person = |id: u32| match here.iter().find(|p| p.id == id) {
                    Some(_) if id == CONSOLE => crate::cmdlog::Person::console(),
                    Some(p) if owner == Some(id) => crate::cmdlog::Person::owner(&p.name),
                    p => crate::cmdlog::Person::new(p.map_or("", |p| p.name.as_str()), net.handle_of(id).as_deref()),
                };
                let own = here.iter().find(|p| p.id == pid).and_then(|p| p.scope.as_ref());
                let (creatures, kinds) = (crate::commands::creatures::all(&herd), own.map_or_else(|| scripts.kind_names(), |s| scripts.kind_names_of(&s.creations)));
                let marks = scripts.shared.lock().unwrap().marks();
                let ask = crate::commands::Asked { who, text: &line, here: &here, creatures: &creatures, kinds: &kinds, marks: &marks, owner, cheats, block: &|p| voxels.told(p, staff), note: &|p| voxels.notes.get(&p).cloned(), chat: allowed, now, inside: None, made: &made_here };
                let said = match flood {
                    Err(why) => {
                        log.flood(&person(pid));
                        Err(why)
                    }
                    Ok(()) => logged(&mut chat, &log, ask, &person),
                };
                let by = person(pid);
                let mut hands = crate::commands::Hands { chat: &mut chat, net: &mut net, toasts: &mut toasts, scripts: &mut scripts, clock: &mut clock, heard: &mut heard, log: &log, here: &here, owner, quiet: None, unsaid: String::new(), now, voxels: &mut voxels, herd: &mut herd, jobs: vec![], undid: vec![], beside: Default::default(), world: current.as_ref().and_then(|c| c.id.as_deref()), value: None, server: me.is_none() };
                match said {
                    Ok((lines, refused, entry)) => {
                        let games = crate::commands::fair::about(lines.iter().flatten(), &here, &hands.voxels.arena);
                        let done = hands.each(pid, lines, refused);
                        let (jobs, undid, beside) = (std::mem::take(&mut hands.jobs), std::mem::take(&mut hands.undid), std::mem::take(&mut hands.beside));
                        if let Entry::Started(id) = entry {
                            hands.fair(id, games, &jobs, &beside);
                        }
                        match entry {
                            // nor until the functions it runs are
                            Entry::Started(id) if !hands.chat.functions.calls.is_empty() => {
                                let console = console_line.filter(|_| pid == CONSOLE);
                                chat.functions.begin(pid, crate::commands::undo::Work::new(id, log.clone(), by, pid, console, done, jobs, undid, beside));
                            }
                            // it isn't over until its blocks are changed
                            Entry::Started(id) if !jobs.is_empty() => {
                                let console = console_line.filter(|_| pid == CONSOLE);
                                chat.work.push_back(crate::commands::undo::Work::new(id, log.clone(), by, pid, console, done, jobs, undid, beside));
                            }
                            Entry::Started(id) if !beside.is_empty() => {
                                use crate::commands::undo::{keep, Undo};
                                let kept = keep(&log, id, &by, &Undo::new(Default::default(), vec![], &beside));
                                // giving things is no harm to be reminded of
                                if !kept {
                                    hands.tell(pid, "What it was couldn't be written down, so this can't be undone.");
                                } else if !beside.settings.is_empty() || beside.moved.iter().any(|m| m.n < 0) || beside.lives.iter().any(|l| matches!(l, crate::commands::creatures::Life::Went(_))) || beside.kept.iter().any(|k| !matches!(k.was, crate::commands::players::Is::Unset | crate::commands::players::Is::Here { .. })) || beside.doors.iter().any(|t| t.was.ban.is_some() && t.now.ban.is_none()) || beside.marks.iter().any(|m| m.takes_all()) {
                                    hands.tell(pid, format!("/undo {id} puts it back."));
                                }
                                log.finish(id, crate::cmdlog::Went { ok: done.ok, count: done.count, why: None, ran: None });
                            }
                            entry => entry.end(&log, done),
                        }
                    }
                    Err(why) if why.is_empty() => {}
                    Err(why) => hands.tell(pid, why),
                }
            }
            // blocks change a little at a time, one command after another
            if chat.work.front_mut().is_some_and(|w| w.step(&mut voxels)) {
                let w = chat.work.pop_front().unwrap();
                let (who, line) = (w.who, w.console);
                let text = w.end();
                match line {
                    Some(n) => chat.console_replies.push((n, text)),
                    None if me.is_some() && who == net.my_id => toasts.push(text),
                    None => net.tell(who, &text),
                }
            }
            // what's been found in the command log goes to whoever asked
            for l in std::mem::take(&mut chat.looking) {
                let mut l = Looking { console: l.console.or(console.as_ref().filter(|_| l.who == CONSOLE).map(|c| c.0)), ..l };
                let got = l.found.get_mut().unwrap().try_recv();
                let found = match got {
                    Ok(found) => found,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        chat.looking.push(l);
                        continue;
                    }
                    Err(_) => crate::cmdlog::Shown::Lines(vec![("Command log".into(), "It couldn't be read.".into())]),
                };
                if let Some(n) = l.console {
                    chat.console_replies.push((n, found.lines().into_iter().map(|(who, words)| format!("{who}: {words}")).collect::<Vec<_>>().join("\n")));
                } else if me.is_some() && l.who == net.my_id {
                    chat.doing.push(found.told());
                } else {
                    net.send_to(l.who, crate::net::Msg::Do(found.told()));
                }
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
                let (text, plain) = chat.filter(&text);
                lines.push(Line { id: chat.take_id(), name: "Server".into(), from: Source::World, text, place: None, young: false, to: None, plain, at: crate::hosting::now() });
            }
            // what the console's command said back
            if let Some((n, _)) = console {
                let from = toasts_before.min(toasts.0.len());
                let said: Vec<String> = toasts.0.drain(from..).map(|(t, _)| t).collect();
                // one that's looking in the log answers when it's found
                let later = chat.work.iter().any(|w| w.console == Some(n)) || chat.functions.answers(n) || chat.looking.iter().any(|l| l.console == Some(n)) || chat.console_replies.iter().any(|r| r.0 == n);
                if !later {
                    chat.console_replies.push((n, if said.is_empty() { "Done.".into() } else { said.join("\n") }));
                }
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

/// A command that has been decided, and what the log still wants to know.
enum Entry {
    /// It says it started.
    Started(u64),
    /// A public one, written once it's over: who, which, and whom it named.
    Public { by: crate::cmdlog::Person, via: &'static str, name: Option<&'static str>, to: Vec<crate::cmdlog::Person> },
}

impl Entry {
    fn end(self, log: &crate::cmdlog::CommandLog, done: crate::commands::Done) {
        let went = crate::cmdlog::Went { ok: done.ok, count: done.count, why: None, ran: None };
        match self {
            Entry::Started(id) => log.finish(id, went),
            Entry::Public { by, via, name, to } => {
                // a public command runs whether or not it can be written
                if let Err(e) = log.whole(&crate::cmdlog::Sent { by, via, command: name, gated: false, line: "", pos: None, to }, went) {
                    warn!("The command log can't be written: {e}");
                }
            }
        }
    }
}

/// Reads and decides a command, with the log written before anything is
/// done: what to do for each player it's about, why any of them were
/// refused, and what to tell the log after; or why not.
fn logged(chat: &mut Chat, log: &crate::cmdlog::CommandLog, ask: crate::commands::Asked, person: &dyn Fn(u32) -> crate::cmdlog::Person) -> Result<(Vec<Vec<crate::commands::Answer>>, Vec<String>, Entry), String> {
    use crate::cmdlog::{Sent, Went};
    use crate::commands::{Answer, Done};
    let line = ask.text;
    if line.chars().count() > MAX_COMMAND {
        let via = "chat";
        Entry::Public { by: person(ask.who.id), via, name: None, to: vec![] }.end(log, Done::not());
        return Err(format!("That's too long: a command has at most {MAX_COMMAND} letters."));
    }
    let Some(heard) = crate::commands::hear(&ask) else { return Err(String::new()) };
    let me = ask.here.iter().find(|p| p.id == ask.who.id);
    let via = if ask.who.id == CONSOLE { "console" } else if me.is_some_and(|p| p.ai.is_some()) { "ai" } else if me.is_some_and(|p| p.staff) { crate::cmdlog::STAFF } else if heard.gated && ask.scope().is_some() { crate::cmdlog::MAKER } else { "chat" };
    let pos = me.filter(|p| p.id != CONSOLE).map(|p| p.pos);
    let mut to: Vec<_> = heard.about.iter().map(|id| person(*id)).collect();
    let sent = |to| Sent { by: person(ask.who.id), via, command: heard.name, gated: heard.gated, line: &line[..heard.keep], pos, to };
    // it can't change anything the log doesn't know of
    let unwritten = |e: std::io::Error| format!("The command log can't be written ({e}), so this waits until it can.");
    let cmds = match heard.what {
        Ok(cmds) => cmds,
        Err(why) => {
            if let Err(e) = log.whole(&sent(to), Went { ok: false, count: 0, why: Some(why.clone()), ran: None }) {
                warn!("The command log can't be written: {e}");
            }
            return Err(why);
        }
    };
    let id = if heard.gated || heard.made { Some(log.start(&sent(to.clone())).map_err(unwritten)?) } else { None };
    let (mut lines, mut refused) = (vec![], vec![]);
    for (run, cmd) in cmds {
        match crate::commands::decide(chat, ask, &run, cmd) {
            Ok(answers) => lines.push(answers),
            Err(why) => refused.push(why),
        }
    }
    // `/fly NAME` and an op's own `/gamemode` are read as anyone's, but what
    // changes a player's powers is written down whole, before it's done
    let id = match id {
        None if lines.iter().flatten().any(|a| matches!(a, Answer::Powers { .. } | Answer::Fly { .. })) => Some(log.start(&sent(to.clone())).map_err(unwritten)?),
        id => id,
    };
    // who /r went to
    for a in lines.iter().flatten() {
        if let Answer::Private(Line { to: Some(t), .. }) = a {
            let t = person(t.id);
            if !to.contains(&t) {
                to.push(t);
            }
        }
    }
    let by = person(ask.who.id);
    match refused.first().filter(|_| lines.is_empty()) {
        // nothing came of it: the first reason will do
        Some(why) => {
            match id {
                Some(id) => log.finish(id, Went { ok: false, count: 0, why: Some(why.clone()), ran: None }),
                None => Entry::Public { by, via, name: heard.name, to }.end(log, Done::not()),
            }
            Err(why.clone())
        }
        None => Ok((lines, refused, id.map_or(Entry::Public { by, via, name: heard.name, to }, Entry::Started))),
    }
}

/// Everyone in this world as the host knows them, for a command: its own
/// player (`me`, by name and settings) and the console with them.
pub(crate) fn everyone(net: &Net, scripts: &crate::script::Scripts, me: Option<(&crate::player::Me, &str, Option<&Settings>)>, console: bool) -> Vec<crate::commands::Player> {
    use crate::commands::Player;
    let mut all: Vec<Player> = net
        .remote_players()
        .iter()
        .map(|p| {
            let (op, kept) = (p.op, net.kept_of(p.id));
            let survival = kept.unwrap_or_else(|| scripts.in_survival(p.id));
            let fly = net.op_of(p.id) || net.fly_of(p.id).unwrap_or(!survival);
            Player { id: p.id, name: p.name.clone(), young: p.young, quiet: p.quiet, inbox: p.inbox, friends: p.friends.iter().copied().collect(), pos: p.pos, way: (p.yaw, 0.0), op, vouched: net.vouched(p.id), staff: p.staff.is_some(), scope: None, makes: vec![], ai: p.ai.then(|| p.ai_goal.clone()), survival, kept, fly, watching: p.watch, level: scripts.level_of(p.id), trips: net.trips_of(p.id, survival) }
        })
        .collect();
    if let Some((me, name, settings)) = me {
        let survival = settings.is_some_and(|s| s.survival);
        let young = settings.is_some_and(|s| s.young);
        all.push(Player { id: net.my_id, name: name.chars().take(20).collect(), young, quiet: false, inbox: settings.map_or_else(Default::default, Settings::inbox), friends: net.pals.here.iter().copied().collect(), pos: me.pos, way: (me.yaw, 0.0), op: true, ai: None, survival, kept: net.kept(), fly: net.may_fly(survival), watching: net.watching() || settings.is_some_and(|s| s.spectator), level: scripts.level_of(net.my_id), trips: net.trip_rules(survival), ..Default::default() });
    }
    if console {
        all.push(Player { id: CONSOLE, name: "Console".into(), op: true, ..Default::default() });
    }
    all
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
    mut unfiltered: Local<bool>,
) {
    let Ok((root, mut vis)) = feed.single_mut() else { return };
    let show = info.in_world && !settings.streamer && matches!(focus.screen, Screen::Playing | Screen::Panel);
    *vis = if show { Visibility::Inherited } else { Visibility::Hidden };
    let now = time.elapsed_secs_f64();
    let fresh: Vec<&(Line, f64)> = chat.seen().filter(|(_, t)| now - t < FEED_SECS + 2.0).collect();
    let fresh = &fresh[fresh.len().saturating_sub(FEED)..];
    let shown: Vec<u64> = rows.iter().map(|(_, l, _)| l.0).collect();
    let want: Vec<u64> = fresh.iter().map(|(l, _)| l.id).collect();
    // and again when the filter's turned on or off
    if shown != want || *unfiltered != chat.unfiltered {
        *unfiltered = chat.unfiltered;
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
                        .with_child((TextSpan::new(chat.read(line).words()), TextFont { font: fonts.ui.clone().into(), font_size: FontSize::Px(15.0), ..default() }, TextColor(words), FeedSpan(words)));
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
            (l.who_for(chat.me), [(c.red * 255.0) as u8, (c.green * 255.0) as u8, (c.blue * 255.0) as u8], chat.read(l).words())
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
#[allow(clippy::too_many_arguments)]
pub fn keys(c: Res<crate::input::Controls>, mut focus: ResMut<Focus>, info: Res<WorldInfo>, settings: Res<Settings>, chat: Res<Chat>, net: Res<Net>, mut toasts: ResMut<crate::ui::Toasts>) {
    if (c.chat || c.slash) && focus.playing() && info.in_world {
        open(&mut focus, &settings, &mut toasts);
        if c.slash && focus.screen == Screen::Chat {
            focus.fields.insert("say".into(), "/".into());
        }
        // what's on it now, not when it was last open: a letter typed by the
        // next frame goes after the field it finds here
        fill_now(&mut focus, &chat, &net, &settings);
    }
}

/// The chat screen's items: the last lines, a field to type in (with a pad,
/// the keyboard on the screen), quick lines and sharing where you are.
pub fn fill(mut focus: ResMut<Focus>, chat: Res<Chat>, net: Res<Net>, settings: Res<Settings>) {
    fill_now(&mut focus, &chat, &net, &settings);
}

fn fill_now(focus: &mut Focus, chat: &Chat, net: &Net, settings: &Settings) {
    if focus.screen != Screen::Chat {
        return;
    }
    let v = items(focus, chat, net.chat_allowed(), settings);
    focus.made = ("Chat".into(), v);
}

/// What the chat screen shows, with chat `allowed` in this world.
pub fn items(focus: &Focus, chat: &Chat, allowed: bool, settings: &Settings) -> Vec<crate::ui::Item> {
    use crate::ui::{button, field, note, Act, Item, Kind};
    let mut v = vec![];
    if focus.fields.contains_key("picks") && settings.chat && allowed {
        // the selector: the options for the word being typed
        let typed = focus.fields.get("say").cloned().unwrap_or_default();
        let (_, options) = crate::commands::candidates_with(&typed, &chat.command_words(), &chat.offered);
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
        let typed = focus.fields.get("say").cloned().unwrap_or_default();
        v.push(field(if settings.quick_lines_only() { "/msg NAME to a friend, or /help" } else { "Say something, or /help" }, "say", typed.clone()));
        // Send stays first after the field: Enter in the field does the button after it
        v.push(button("Send", Act::Say(typed)));
        v.push(note("Or a quick line"));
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
    for what in std::mem::take(&mut chat.doing) {
        crate::commands::own(what, crate::commands::Here { chat: &mut chat, settings: &mut settings, me: &mut me, fly, now: time.elapsed_secs_f64() });
    }
    if let Some(page) = chat.page.take().filter(|_| info.in_world) {
        crate::logpage::found(&mut focus, page);
    }
    if let Some(w) = chat.would.take() {
        crate::logpage::would(&mut focus, w);
    }
    if focus.log.again.is_some_and(|t| t <= time.elapsed_secs_f64()) {
        focus.log.again = None;
        if focus.screen == Screen::CommandLog {
            acts.0.push(Act::Log(crate::logpage::Ask::Look));
        }
    }
    let mut rest = vec![];
    for act in std::mem::take(&mut acts.0) {
        match act {
            Act::Log(ask) if info.in_world => {
                let line = crate::logpage::act(&mut focus, ask, time.elapsed_secs_f64());
                chat.commands.extend(line);
            }
            Act::OpenChat if info.in_world => open(&mut focus, &settings, &mut toasts),
            Act::Say(text) => {
                focus.fields.remove("say");
                focus.go(Screen::Playing);
                if text.trim_start().starts_with('/') {
                    let mut line = tidy_command(&text);
                    if let Some(words) = crate::commands::party(&line) {
                        // through the market, not this world, which hears only that it was used
                        chat.party.push(words);
                        line = "/p (to the party)".into();
                    }
                    // the world hears it with the market's word (`game::share_jobs`)
                    if !net.owns() && crate::commands::asks_for_staff(&line) {
                        chat.vouch.push(line);
                        continue;
                    }
                    chat.asked |= crate::commands::asks_to_go(&line);
                    chat.commands.push(line);
                    continue;
                }
                let text = tidy(&text);
                if settings.quick_lines_only() && !QUICK.contains(&text.as_str()) {
                    toasts.push(QUICK_ONLY);
                    continue;
                }
                // the host would refuse it too: it never leaves this game
                if settings.young && chat.flags(&text) {
                    toasts.push(NOT_SENT);
                    continue;
                }
                if !text.is_empty() {
                    chat.out.push(Say { text: contact::mask(&text), place: None });
                }
            }
            Act::Complete => {
                use crate::commands::Tab;
                let text = focus.fields.get("say").cloned().unwrap_or_default();
                let words = chat.command_words();
                match potluck_commands::tab_from(&text, crate::commands::candidates_with(&text, &words, &chat.offered)) {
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
                    focus.fields.insert("say".into(), potluck_commands::picked_from(&text, crate::commands::candidates_with(&text, &words, &chat.offered).0, &choice));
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
