//! Selectors: a question about who, in place of a name (`@a[distance=..10]`).
//! A base picks the candidates, filters narrow them, and the command runs
//! once for each that's left. This reads them; the game answers them.

/// Which players and creatures a selector starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// `@s`: whoever is running it.
    Me,
    /// `@p`: the nearest.
    Nearest,
    /// `@r`: one at random.
    Random,
    /// `@a`: every player.
    All,
    /// `@n`: the nearest player or creature.
    Near,
    /// `@e`: every player and creature.
    Each,
}

pub const BASES: [(&str, Base); 6] = [("@a", Base::All), ("@p", Base::Nearest), ("@r", Base::Random), ("@s", Base::Me), ("@e", Base::Each), ("@n", Base::Near)];

/// What `type` calls a player.
pub const PLAYER: &str = "player";

/// The words a filter may start with.
pub const FILTERS: [&str; 16] = ["type", "distance", "x", "y", "z", "dx", "dy", "dz", "name", "gamemode", "level", "tag", "team", "scores", "sort", "limit"];

const MODES: [&str; 3] = ["survival", "creative", "spectator"];
const SORTS: [(&str, Sort); 4] = [("nearest", Sort::Nearest), ("furthest", Sort::Furthest), ("random", Sort::Random), ("arbitrary", Sort::Arbitrary)];

/// The most players a line may ask for.
const MAX_LIMIT: u32 = 1000;

/// A range as it's typed: `5`, `..10`, `3..` or `1..5`, both ends in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub from: f32,
    pub to: f32,
}

impl Range {
    pub fn read(s: &str) -> Option<Range> {
        let n = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite());
        let r = match s.split_once("..") {
            None => n(s).map(|v| Range { from: v, to: v })?,
            Some(("", "")) => return None,
            Some((a, b)) => Range { from: if a.is_empty() { f32::NEG_INFINITY } else { n(a)? }, to: if b.is_empty() { f32::INFINITY } else { n(b)? } },
        };
        (r.from <= r.to).then_some(r)
    }

    pub fn holds(&self, v: f32) -> bool {
        (self.from..=self.to).contains(&v)
    }
}

/// Whole numbers from one to another, both in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole {
    pub from: i64,
    pub to: i64,
}

impl Whole {
    pub fn read(s: &str) -> Option<Whole> {
        let n = |s: &str| s.parse::<i32>().ok().map(i64::from);
        let r = match s.split_once("..") {
            None => n(s).map(|v| Whole { from: v, to: v })?,
            Some(("", "")) => return None,
            Some((a, b)) => Whole { from: if a.is_empty() { i64::MIN } else { n(a)? }, to: if b.is_empty() { i64::MAX } else { n(b)? } },
        };
        (r.from <= r.to).then_some(r)
    }

    pub fn holds(&self, v: i64) -> bool {
        (self.from..=self.to).contains(&v)
    }
}

/// Whether this can name a tag, a team or an objective.
pub fn is_label(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "_-.+".contains(c))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Nearest,
    Furthest,
    Random,
    Arbitrary,
}

/// Something a filter asks for, or (`!`) asks not to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Is {
    pub not: bool,
    pub what: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    pub base: Base,
    /// Measured from here on, where it isn't left to whoever runs it.
    pub at: [Option<f32>; 3],
    /// A box from there: how far it goes each way.
    pub size: [Option<f32>; 3],
    pub distance: Option<Range>,
    /// The kind of creature, or `PLAYER`.
    pub kind: Vec<Is>,
    pub name: Vec<Is>,
    pub mode: Vec<Is>,
    pub level: Option<Range>,
    /// Tags it has, or hasn't, all of them so. "" is having none.
    pub tag: Vec<Is>,
    /// The team it's in; "" is none.
    pub team: Vec<Is>,
    /// Scores it has, each by its objective.
    pub scores: Vec<(String, Whole)>,
    pub sort: Sort,
    pub limit: Option<u32>,
}

impl Selector {
    /// It never finds a creature, so it goes where only players do.
    pub fn players_only(&self) -> bool {
        !matches!(self.base, Base::Near | Base::Each) || self.kind.iter().any(|k| !k.not) && self.kind.iter().all(|k| k.not || k.what == PLAYER)
    }

    /// It can only ever be one.
    pub fn one(&self) -> bool {
        self.base == Base::Me || self.limit == Some(1)
    }

    /// It needs to know where it's asked from.
    pub fn needs_place(&self) -> bool {
        self.at.iter().any(Option::is_none) && (self.distance.is_some() || self.size.iter().any(Option::is_some) || matches!(self.sort, Sort::Nearest | Sort::Furthest))
    }

    /// The selector `rest` starts with, and how long it is; or what's wrong
    /// with it.
    pub fn read(rest: &str) -> Result<(Selector, usize), String> {
        let word = rest.find(|c: char| c == '[' || c.is_whitespace()).unwrap_or(rest.len());
        let Some((_, base)) = BASES.iter().find(|(w, _)| w.eq_ignore_ascii_case(&rest[..word])) else {
            return Err(format!("There's no {}: it's @a (everyone), @p (the nearest), @r (one at random), @s (you), @e (players and creatures) or @n (the nearest of those).", rest[..word].chars().take(20).collect::<String>()));
        };
        let mut s = Selector {
            base: *base,
            at: [None; 3],
            size: [None; 3],
            distance: None,
            kind: vec![],
            name: vec![],
            mode: vec![],
            level: None,
            tag: vec![],
            team: vec![],
            scores: vec![],
            sort: match base {
                Base::Nearest | Base::Near => Sort::Nearest,
                Base::Random => Sort::Random,
                _ => Sort::Arbitrary,
            },
            limit: matches!(base, Base::Nearest | Base::Random | Base::Near).then_some(1),
        };
        if !rest[word..].starts_with('[') {
            return Ok((s, word));
        }
        let mut seen: Vec<&str> = vec![];
        let mut at = word + 1;
        loop {
            let (part, stop) = part(&rest[at..]).ok_or("A selector's [ needs a ] after its filters.")?;
            let last = rest[at + stop..].starts_with(']');
            at += stop + 1;
            let part = part.trim();
            // @a[] is @a
            if part.is_empty() && last && seen.is_empty() {
                return Ok((s, at));
            }
            let (word, value) = part.split_once('=').map(|(w, v)| (w.trim(), v.trim())).unwrap_or((part, ""));
            let Some(known) = FILTERS.iter().find(|f| f.eq_ignore_ascii_case(word)) else {
                return Err(format!("A selector can't go by \"{}\", only by {}.", word.chars().take(20).collect::<String>(), FILTERS.join(", ")));
            };
            let many = matches!(*known, "type" | "name" | "gamemode" | "tag" | "team");
            if seen.contains(known) && !many {
                return Err(format!("{known} is there twice."));
            }
            seen.push(known);
            s.filter(known, value)?;
            if last {
                return Ok((s, at));
            }
        }
    }

    fn filter(&mut self, word: &str, value: &str) -> Result<(), String> {
        let wrong = |wants: &str| format!("{word}: expected {wants}, got \"{}\".", value.chars().take(20).collect::<String>());
        let number = || value.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 1e7).ok_or_else(|| wrong("a number"));
        let is = |value: &str| {
            let (not, v) = value.strip_prefix('!').map_or((false, value), |v| (true, v.trim()));
            Is { not, what: v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v).trim().to_string() }
        };
        match word {
            "x" => self.at[0] = Some(number()?),
            "y" => self.at[1] = Some(number()?),
            "z" => self.at[2] = Some(number()?),
            "dx" => self.size[0] = Some(number()?),
            "dy" => self.size[1] = Some(number()?),
            "dz" => self.size[2] = Some(number()?),
            "distance" => self.distance = Some(Range::read(value).filter(|r| r.to >= 0.0).ok_or_else(|| wrong("a distance (5, ..10 or 3..)"))?),
            "level" => self.level = Some(Range::read(value).ok_or_else(|| wrong("a level (5, ..10 or 3..)"))?),
            "name" => {
                let n = is(value);
                if n.what.is_empty() {
                    return Err(wrong("a name"));
                }
                self.name.push(n);
            }
            "tag" | "team" => {
                let n = is(value);
                if !n.what.is_empty() && !crate::path::is_storage(&n.what) {
                    return Err(wrong(&format!("the name of a {word}")));
                }
                if word == "tag" { &mut self.tag } else { &mut self.team }.push(n);
            }
            "scores" => {
                let wants = || wrong("scores in braces, like {kills=5..}");
                let inside = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')).ok_or_else(wants)?;
                for one in inside.split(',') {
                    let (objective, range) = one.split_once('=').ok_or_else(wants)?;
                    let range = Whole::read(range.trim()).filter(|_| crate::path::is_storage(objective.trim())).ok_or_else(wants)?;
                    self.scores.push((objective.trim().to_string(), range));
                }
            }
            "type" => {
                let mut k = is(value);
                k.what = plain(&k.what);
                if k.what.is_empty() {
                    return Err(wrong("player, or a creature"));
                }
                self.kind.push(k);
            }
            "gamemode" => {
                let mut m = is(value);
                m.what = m.what.to_lowercase();
                if !MODES.contains(&m.what.as_str()) {
                    return Err(wrong("survival, creative or spectator"));
                }
                self.mode.push(m);
            }
            "sort" => self.sort = SORTS.iter().find(|(w, _)| w.eq_ignore_ascii_case(value)).ok_or_else(|| wrong("nearest, furthest, random or arbitrary"))?.1,
            _ => self.limit = Some(value.parse::<u32>().ok().filter(|n| (1..=MAX_LIMIT).contains(n)).ok_or_else(|| wrong("a whole number from 1"))?),
        }
        Ok(())
    }
}

/// A creature's name however it's typed: bramble_boar is Bramble boar.
pub fn plain(name: &str) -> String {
    name.trim().replace('_', " ").to_lowercase()
}

/// One filter, up to the comma or bracket after it (not in quotes or braces).
fn part(rest: &str) -> Option<(&str, usize)> {
    let (mut quoted, mut braces) = (false, false);
    for (i, c) in rest.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '{' | '}' if !quoted => braces = c == '{',
            ',' | ']' if !quoted && !braces => return Some((&rest[..i], i)),
            _ => {}
        }
    }
    None
}

/// What a selector being typed could go on as, whole from its `@`, with the
/// kinds of creature there are where it may find them.
pub(crate) fn offers(typed: &str, creatures: Option<Vec<String>>) -> Vec<String> {
    let begins = |w: &str, t: &str| w.starts_with(&t.to_lowercase());
    let Some(open) = typed.find('[') else {
        return BASES.iter().filter(|(w, b)| begins(w, typed) && (creatures.is_some() || !matches!(b, Base::Near | Base::Each))).map(|(w, _)| w.to_string()).collect();
    };
    if Selector::read(typed).is_ok() || !BASES.iter().any(|(w, _)| w.eq_ignore_ascii_case(&typed[..open])) {
        return vec![];
    }
    // the filter being typed is what's after the last comma
    let mut at = open + 1;
    while let Some((_, stop)) = part(&typed[at..]) {
        at += stop + 1;
    }
    let (before, now) = typed.split_at(at);
    match now.split_once('=') {
        None => FILTERS.iter().filter(|f| begins(f, now) && (creatures.is_some() || **f != "type")).map(|f| format!("{before}{f}=")).collect(),
        Some((word, value)) => {
            let kinds = creatures.unwrap_or_default();
            let values: Vec<&str> = match word {
                "type" => std::iter::once(PLAYER).chain(kinds.iter().map(String::as_str)).collect(),
                "gamemode" => MODES.to_vec(),
                "sort" => SORTS.iter().map(|(w, _)| *w).collect(),
                _ => vec![],
            };
            values.into_iter().filter(|v| begins(v, value)).map(|v| format!("{before}{word}={v}")).collect()
        }
    }
}
