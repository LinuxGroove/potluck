//! The kinds of argument, and the values they're read as.

use crate::read::Why;
use crate::select::plain;
use crate::select::{is_label, Whole};
use crate::{Env, Gate, Selector};

/// What an argument may be.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A whole number in a range, with some to offer.
    Whole { min: i64, max: i64, offer: &'static [&'static str] },
    /// One of these words; each with others that mean the same.
    Choice(&'static [(&'static str, &'static [&'static str])]),
    /// One of many words, too many to say in full: a sound, say.
    Named { all: &'static [&'static str], what: &'static str },
    /// The rest of the line.
    Text,
    /// The same, as JSON.
    Json,
    /// Someone here: a name, or for ops a selector that picks one.
    Player,
    /// Someone here, or for ops as many as a selector finds.
    Players,
    /// Any players and creatures: a name, or as many as a selector finds.
    Entities,
    /// Whoever keeps a score: as `Entities`, or a made-up name after a `#`.
    Holders,
    /// The same, and only one.
    Holder,
    /// A name for something commands keep, one word of letters, digits and
    /// `_`, `-`, `.` or `+`: what it's a name of.
    Label(&'static str),
    /// The name of something `/data` stores: `quest`, or `myquest:doors`.
    Storage,
    /// The name of a function: `start`, or `bedwars:start`.
    Function,
    /// A path into data: `team.red[0]`.
    Path,
    /// Whole numbers from one to another: `5`, `..10`, `3..` or `1..5`.
    Range,
    /// A kind of creature, by its name.
    Creature,
    /// An item or a block, by its name.
    Item,
    /// A block, by its name.
    Block,
    /// Three coordinates, or two with none for the height.
    Spot,
    Column,
    /// Which way something looks, in degrees: round, then up or down.
    Turn,
    /// A span of time in ticks, as Minecraft writes it: `100`, `5s`, `0.5d`.
    Span { min: f32, max: f32 },
    /// What to look for, in any order: `by=Drew since=2h failed`. Each word
    /// and whether it takes something after an `=`.
    Filters(&'static [(&'static str, bool)]),
}

/// One coordinate: a block, blocks on from where you are (`~`), or blocks
/// left, up or ahead of the way you look (`^`, for all three or none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coord {
    At(f32),
    On(f32),
    Way(f32),
}

impl Coord {
    pub fn read(s: &str) -> Option<Coord> {
        let (kind, n): (fn(f32) -> Coord, &str) = match s.chars().next() {
            Some('~') => (Coord::On, &s[1..]),
            Some('^') => (Coord::Way, &s[1..]),
            _ => (Coord::At, s),
        };
        if n.is_empty() && !s.is_empty() {
            return Some(kind(0.0));
        }
        // "inf" and "nan" are numbers to Rust, and go nowhere
        let v = n.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 1e7)?;
        Some(kind(v))
    }

    /// Where it is, from where you are along the same way.
    pub fn of(self, here: f32) -> f32 {
        match self {
            Coord::At(v) => v,
            Coord::On(d) | Coord::Way(d) => here + d,
        }
    }
}

/// Ticks in a day, a second and a tick.
const SPANS: [(char, f32); 3] = [('d', 24000.0), ('s', 20.0), ('t', 1.0)];

/// How many ticks a span is: `100` or `100t`, `5s` seconds, `0.5d` days.
pub fn ticks(s: &str) -> Option<f32> {
    let s = s.to_lowercase();
    let (n, per) = SPANS.iter().find_map(|(c, per)| s.strip_suffix(*c).map(|n| (n, *per))).unwrap_or((&s, 1.0));
    n.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 1e7).map(|v| v * per)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Whole(i64),
    /// The choice's own word, whichever way it was typed.
    Choice(&'static str),
    Text(String),
    /// Someone's name.
    Player(String),
    /// Whoever this finds, once somebody asks the world.
    Select(Selector),
    /// Coordinates, the height left out for a column or a turn.
    Spot(Coord, Option<Coord>, Coord),
    Ticks(f32),
    Filters(Vec<(&'static str, String)>),
    Range(Whole),
}

/// What a line's arguments were, by their labels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args(pub(crate) Vec<(&'static str, Value)>);

impl Args {
    pub fn get(&self, label: &str) -> Option<&Value> {
        self.0.iter().find(|(l, _)| *l == label).map(|(_, v)| v)
    }

    /// Words, a name or an item; "" when it was left out.
    pub fn text(&self, label: &str) -> String {
        match self.get(label) {
            Some(Value::Text(t) | Value::Player(t)) => t.clone(),
            _ => String::new(),
        }
    }

    /// Everyone the line names.
    pub fn players(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter_map(|(_, v)| if let Value::Player(p) = v { Some(p.as_str()) } else { None })
    }

    /// The first selector in the line, and its label.
    pub fn selector(&self) -> Option<(&'static str, &Selector)> {
        self.0.iter().find_map(|(l, v)| if let Value::Select(s) = v { Some((*l, s)) } else { None })
    }

    /// The same line with a name where `label` was.
    pub fn with(&self, label: &str, name: &str) -> Args {
        Args(self.0.iter().map(|(l, v)| (*l, if *l == label { Value::Player(name.to_string()) } else { v.clone() })).collect())
    }

    pub fn choice(&self, label: &str) -> Option<&'static str> {
        match self.get(label) {
            Some(Value::Choice(c)) => Some(c),
            _ => None,
        }
    }

    pub fn whole(&self, label: &str) -> Option<i64> {
        match self.get(label) {
            Some(Value::Whole(n)) => Some(*n),
            _ => None,
        }
    }

    pub fn ticks(&self, label: &str) -> Option<f32> {
        match self.get(label) {
            Some(Value::Ticks(t)) => Some(*t),
            _ => None,
        }
    }

    /// One of the filters: "" for one that takes nothing.
    pub fn filter(&self, label: &str, word: &str) -> Option<&str> {
        match self.get(label) {
            Some(Value::Filters(f)) => f.iter().find(|(w, _)| *w == word).map(|(_, v)| v.as_str()),
            _ => None,
        }
    }

    pub fn range(&self, label: &str) -> Option<Whole> {
        match self.get(label) {
            Some(Value::Range(r)) => Some(*r),
            _ => None,
        }
    }

    /// Who `label` is: a name, or a selector nobody's answered yet.
    pub fn who(&self, label: &str) -> Option<&Value> {
        self.get(label).filter(|v| matches!(v, Value::Player(_) | Value::Select(_)))
    }

    pub fn spot(&self, label: &str) -> Option<(Coord, Option<Coord>, Coord)> {
        match self.get(label) {
            Some(Value::Spot(x, y, z)) => Some((*x, *y, *z)),
            _ => None,
        }
    }
}

/// The word at the start of `rest`.
pub(crate) fn first(rest: &str) -> &str {
    rest.split_whitespace().next().unwrap_or("")
}

/// Where whole words end in `rest`, the longest first.
fn cuts(rest: &str) -> Vec<usize> {
    let mut v: Vec<usize> = rest.char_indices().filter(|(i, c)| c.is_whitespace() && !rest[..*i].ends_with(char::is_whitespace)).map(|(i, _)| i).collect();
    let end = rest.trim_end().len();
    if !v.contains(&end) {
        v.push(end);
    }
    v.retain(|c| *c > 0);
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

/// Words in quotes at the start of `rest`: what's in them, and where they end.
fn quoted(rest: &str) -> Option<(&str, usize)> {
    let inside = rest.strip_prefix('"')?;
    let end = inside.find('"')?;
    let after = end + 2;
    (rest[after..].is_empty() || rest[after..].starts_with(char::is_whitespace)).then_some((&inside[..end], after))
}

/// One filter at the start of `rest`: its word, what's after the `=` (the
/// quotes taken off) if there is one, and where it ends.
fn filter(rest: &str) -> (&str, Option<&str>, usize) {
    let end = first(rest).len();
    match rest[..end].split_once('=') {
        None => (&rest[..end], None, end),
        Some((word, value)) => match quoted(&rest[word.len() + 1..]) {
            Some((v, len)) => (word, Some(v), word.len() + 1 + len),
            None => (word, Some(value), end),
        },
    }
}

/// Several words that are all coordinates: never a name nobody here has.
fn all_numbers(words: &str) -> bool {
    words.split_whitespace().count() > 1 && words.split_whitespace().all(|w| Coord::read(w).is_some())
}

impl Kind {
    /// What `rest` (never empty) starts with, read as this kind: each way it
    /// can be, best first, with how long it is.
    pub(crate) fn read(&self, rest: &str, last: bool, env: &dyn Env) -> Result<Vec<(Value, usize)>, Why> {
        let w = first(rest);
        let one = |v: Value| Ok(vec![(v, w.len())]);
        match self {
            Kind::Whole { min, max, .. } => match w.parse::<i64>() {
                Ok(n) if (*min..=*max).contains(&n) => one(Value::Whole(n)),
                _ => Err(Why::Wrong),
            },
            Kind::Choice(all) => {
                let t = w.to_lowercase();
                all.iter().find(|(n, others)| *n == t || others.contains(&t.as_str())).map_or(Err(Why::Wrong), |(n, _)| one(Value::Choice(n)))
            }
            Kind::Named { all, .. } => all.iter().find(|n| n.eq_ignore_ascii_case(w)).map_or(Err(Why::Wrong), |n| one(Value::Choice(n))),
            Kind::Text | Kind::Json => Ok(vec![(Value::Text(rest.trim_end().to_string()), rest.len())]),
            Kind::Span { min, max } => ticks(w).filter(|t| (*min..=*max).contains(t)).map_or(Err(Why::Wrong), |t| one(Value::Ticks(t))),
            Kind::Filters(all) => {
                let mut found: Vec<(&'static str, String)> = vec![];
                let mut at = 0;
                loop {
                    at += rest[at..].len() - rest[at..].trim_start().len();
                    if at == rest.len() {
                        return Ok(vec![(Value::Filters(found), at)]);
                    }
                    let (word, value, len) = filter(&rest[at..]);
                    let known = all.iter().find(|(w, takes)| w.eq_ignore_ascii_case(word) && *takes == value.is_some_and(|v| !v.is_empty()) && (*takes || value.is_none()));
                    match known {
                        Some((w, _)) if !found.iter().any(|(f, _)| f == w) => found.push((w, value.unwrap_or("").to_string())),
                        _ => return Err(Why::Wrong),
                    }
                    at += len;
                }
            }
            Kind::Spot | Kind::Column | Kind::Turn => {
                let n = if *self == Kind::Spot { 3 } else { 2 };
                let mut at = 0;
                let mut c = vec![];
                for _ in 0..n {
                    let gap = rest[at..].len() - rest[at..].trim_start().len();
                    let w = first(&rest[at..]);
                    c.push(Coord::read(w).ok_or(Why::Wrong)?);
                    at += gap + w.len();
                }
                // ^ is three together
                let ways = c.iter().filter(|c| matches!(c, Coord::Way(_))).count();
                if ways > 0 && (ways < n || n < 3) {
                    return Err(Why::Wrong);
                }
                Ok(vec![(Value::Spot(c[0], (n == 3).then(|| c[1]), c[n - 1]), at)])
            }
            Kind::Label(_) => if crate::path::is_storage(w) { one(Value::Text(w.to_string())) } else { Err(Why::Wrong) },
            Kind::Function => if crate::path::is_function(w) { one(Value::Text(w.to_string())) } else { Err(Why::Wrong) },
            Kind::Storage => if crate::path::is_storage(w) { one(Value::Text(w.to_string())) } else { Err(Why::Wrong) },
            Kind::Path => if crate::path::read(w).is_some() { one(Value::Text(w.to_string())) } else { Err(Why::Wrong) },
            Kind::Range => Whole::read(w).map_or(Err(Why::Wrong), |r| one(Value::Range(r))),
            Kind::Holders | Kind::Holder if w.strip_prefix('#').is_some_and(is_label) => one(Value::Text(w.to_string())),
            Kind::Player | Kind::Players | Kind::Entities | Kind::Holders | Kind::Holder if rest.starts_with('@') => {
                // who's here and where isn't everyone's to ask
                if !env.may(Gate::Maker) {
                    return Err(Why::NotAllowed(Gate::World));
                }
                let (s, len) = Selector::read(rest).map_err(Why::Selector)?;
                if !rest[len..].is_empty() && !rest[len..].starts_with(char::is_whitespace) {
                    return Err(Why::Selector("A selector ends at its ].".into()));
                }
                if matches!(self, Kind::Player | Kind::Players) && !s.players_only() {
                    return Err(Why::Selector("That takes players, and this finds creatures too: use @a or @p.".into()));
                }
                if *self == Kind::Player && !s.one() {
                    return Err(Why::Selector("That takes one player: add limit=1, or name them.".into()));
                }
                if *self == Kind::Holder && !s.one() {
                    return Err(Why::Selector("That takes only one: add limit=1, or a name.".into()));
                }
                Ok(vec![(Value::Select(s), len)])
            }
            Kind::Player | Kind::Players | Kind::Entities | Kind::Holders | Kind::Holder => {
                let (name, only) = match quoted(rest) {
                    Some((n, end)) => (n, Some(end)),
                    None => (rest, None),
                };
                let all = env.players();
                let mut found = vec![];
                for cut in only.map_or_else(|| cuts(rest), |_| vec![name.len()]) {
                    let typed = name[..cut].trim().to_lowercase();
                    let same: Vec<&String> = all.iter().filter(|p| !typed.is_empty() && p.trim().to_lowercase() == typed).collect();
                    match same.len() {
                        0 => {}
                        1 => found.push((Value::Player(same[0].trim().to_string()), only.unwrap_or(cut))),
                        n => return Err(Why::Several(n, same[0].clone())),
                    }
                }
                if !found.is_empty() {
                    return Ok(found);
                }
                if !env.knows_everyone() {
                    let len = only.unwrap_or(if last { rest.trim_end().len() } else { w.len() });
                    let name = if only.is_some() { name } else { &rest[..len] };
                    if !all_numbers(name) {
                        return Ok(vec![(Value::Player(name.to_string()), len)]);
                    }
                }
                Err(Why::Nobody(first(name).chars().take(20).collect()))
            }
            Kind::Creature => {
                let found: Vec<(Value, usize)> = match quoted(rest) {
                    Some((n, end)) => vec![(plain(n), end)],
                    None => cuts(rest).into_iter().map(|c| (plain(&rest[..c]), c)).collect(),
                }
                .into_iter()
                .filter(|(n, _)| env.is_creature(n))
                .map(|(n, end)| (Value::Text(n), end))
                .collect();
                if !found.is_empty() {
                    return Ok(found);
                }
                // a guest's game may not know them all, so the host decides
                if !env.knows_everyone() && Coord::read(w).is_none() {
                    return Ok(vec![quoted(rest).map_or((Value::Text(plain(w)), w.len()), |(n, end)| (Value::Text(plain(n)), end))]);
                }
                Err(Why::NoCreature(w.chars().take(30).collect()))
            }
            Kind::Item | Kind::Block => {
                let block = *self == Kind::Block;
                // iron_pickaxe is Iron pickaxe, as Minecraft writes it
                let spaced = |s: &str| s.trim().replace('_', " ");
                let found: Vec<(Value, usize)> = match quoted(rest) {
                    Some((n, end)) => vec![(spaced(n), end)],
                    None => cuts(rest).into_iter().map(|c| (spaced(&rest[..c]), c)).collect(),
                }
                .into_iter()
                .filter(|(n, _)| !n.is_empty() && if block { env.is_block(n) } else { env.is_item(n) })
                .map(|(n, end)| (Value::Text(n), end))
                .collect();
                if !found.is_empty() {
                    return Ok(found);
                }
                // in the middle of a line only its first word is surely the name
                Err(if block { Why::NoBlock(w.chars().take(30).collect()) } else { Why::NoItem(rest.trim().chars().take(30).collect()) })
            }
        }
    }

    /// What it should have been, in words.
    pub(crate) fn expects(&self) -> String {
        match self {
            Kind::Whole { min, max, .. } => format!("a whole number from {min} to {max}"),
            Kind::Choice(all) => either(&all.iter().map(|(n, _)| n.to_string()).collect::<Vec<_>>()),
            Kind::Named { what, .. } => what.to_string(),
            Kind::Text => "some words".into(),
            Kind::Json => "a value, as JSON".into(),
            Kind::Filters(all) => either(&all.iter().map(|(w, takes)| if *takes { format!("{w}=...") } else { w.to_string() }).collect::<Vec<_>>()),
            Kind::Player | Kind::Players | Kind::Entities => "someone here".into(),
            Kind::Holders | Kind::Holder => "someone here, or a name of your own after a #".into(),
            Kind::Label(what) => format!("the name of {what} (letters and digits, up to 32)"),
            Kind::Function => "a function's name, like start or bedwars:start".into(),
            Kind::Storage => "a name for what's stored, like quest or myquest:doors".into(),
            Kind::Path => "a path into it, like doors[0].open".into(),
            Kind::Range => "a range (5, ..10, 3.. or 1..5)".into(),
            Kind::Creature => "a creature".into(),
            Kind::Item => "an item".into(),
            Kind::Block => "a block".into(),
            Kind::Turn => "a turn (YAW PITCH, in degrees)".into(),
            Kind::Spot => "a place (X Y Z)".into(),
            Kind::Column => "a place (X Z)".into(),
            Kind::Span { min, .. } if *min > 0.0 => format!("a time ({min} ticks or more: 100, 30s or 0.5d)"),
            Kind::Span { .. } => "a time (100, 30s or 0.5d)".into(),
        }
    }

    /// What could be typed here, for what is so far.
    pub(crate) fn offers(&self, typed: &str, env: &dyn Env) -> Vec<String> {
        let t = typed.trim_start().to_lowercase();
        let begins = |s: &str| s.to_lowercase().starts_with(&t);
        let kept = |what: &str| env.kept(what).into_iter().filter(|n| begins(n)).collect::<Vec<_>>();
        match self {
            Kind::Whole { offer, .. } => offer.iter().filter(|o| begins(o)).map(|o| o.to_string()).collect(),
            Kind::Choice(all) => all.iter().filter(|(n, _)| begins(n)).map(|(n, _)| n.to_string()).collect(),
            Kind::Named { all, .. } => all.iter().filter(|n| begins(n)).map(|n| n.to_string()).collect(),
            Kind::Player | Kind::Players | Kind::Entities | Kind::Holders | Kind::Holder if t.starts_with('@') => if env.may(Gate::Maker) { crate::select::offers(typed.trim_start(), (!matches!(self, Kind::Player | Kind::Players)).then(|| env.creatures())) } else { vec![] },
            Kind::Holders | Kind::Holder if t.starts_with('#') => kept("#"),
            Kind::Creature => env.creatures().into_iter().filter(|c| begins(c) || c.starts_with(&t.replace(' ', "_"))).collect(),
            Kind::Player | Kind::Players | Kind::Entities | Kind::Holders | Kind::Holder => env.players().into_iter().filter(|p| begins(p)).collect(),
            Kind::Item => env.items(typed),
            Kind::Block => env.blocks(typed),
            Kind::Label(what) => kept(what),
            Kind::Function => kept("functions"),
            Kind::Storage => kept("stored"),
            _ => vec![],
        }
    }
}

/// a, b or c
pub(crate) fn either(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] => format!("{} or {last}", all.join(", ")),
    }
}
