//! Commands a creation declares for itself (docs/commands-plan.md, section
//! 8): `[commands.start]` in its potluck.toml says what it takes, who may
//! run it and the function that does the work. What's wrong with one is said
//! here, so the game and the market read them alike.
//!
//! In the function `$count` is what was typed for `count`. It's put in as one
//! finished value: read by itself as the kind of argument it stands for, or
//! put in words as it is. Nobody can type a selector or another command into
//! one.

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

use crate::args::{Value, first};
use crate::read::Why;
use crate::{Env, Kind, Node, arg, path, word};

/// The most commands one creation has, and arguments one takes.
pub const MOST: usize = 32;
pub const MOST_ARGS: usize = 6;
const MOST_CHOICES: usize = 32;
const MOST_LETTERS: usize = 24;
const MOST_ABOUT: usize = 120;
/// Words kept for good (`lasting`), in bytes: far more than any worlds use.
const MOST_KEPT: usize = 4 * 1024 * 1024;

/// Who may run a declared command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    /// Everyone.
    Player,
    /// Whoever runs the world, and whoever made the creation.
    #[default]
    Operator,
    /// Whoever made the creation.
    Developer,
}

/// One command, as potluck.toml has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Declared {
    /// What it does, for `/help`.
    pub about: String,
    /// What it takes, in order: `count: whole 1..8`, `color: word red|blue`,
    /// with ` = 4` after it for what it is when it's left out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// The function that does it: `start` is functions/start.txt. Left out,
    /// the creation's code answers it (`command.on`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub run: String,
    pub who: Who,
    /// Also by its own name alone: `/start`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub alias: bool,
}

/// One argument of a declared command.
#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub name: &'static str,
    pub kind: Kind,
    /// What it is when it's left out.
    pub default: Option<String>,
}

/// Words the tree holds on to for good, one copy of each. None once there
/// are far too many.
pub fn lasting(s: &str) -> Option<&'static str> {
    static KEPT: LazyLock<Mutex<(HashMap<String, &'static str>, usize)>> = LazyLock::new(Default::default);
    let mut kept = KEPT.lock().unwrap();
    if let Some(s) = kept.0.get(s) {
        return Some(s);
    }
    kept.1 += s.len().max(16);
    if kept.1 > MOST_KEPT {
        return None;
    }
    let all: &'static str = Box::leak(s.to_string().into_boxed_str());
    kept.0.insert(s.to_string(), all);
    Some(all)
}

/// What's wrong with a creation's `[commands]`, if anything is, in one that
/// `has` these files.
pub fn check(all: &BTreeMap<String, Declared>, has: impl Fn(&str) -> bool) -> Result<(), String> {
    if all.len() > MOST {
        return Err(format!("[commands] in potluck.toml has {MOST} commands at most."));
    }
    for (name, d) in all {
        d.read(name)?;
        if d.run.is_empty() {
            continue;
        }
        let file = crate::functions::file(&d.run);
        if !has(&file) {
            return Err(format!("[commands.{name}] in potluck.toml runs \"{}\", but there's no {file}.", d.run));
        }
    }
    Ok(())
}

type Choices = &'static [(&'static str, &'static [&'static str])];

/// The same for a list of choices, by how it's written.
fn choices(written: &str, words: &[&str]) -> Option<Choices> {
    static KEPT: LazyLock<Mutex<HashMap<String, Choices>>> = LazyLock::new(Default::default);
    if let Some(c) = KEPT.lock().unwrap().get(written) {
        return Some(c);
    }
    // what the list itself takes counts too
    lasting(&format!("{written}{}", " ".repeat(words.len() * 32)))?;
    let all: Vec<(&'static str, &'static [&'static str])> = words.iter().map(|w| lasting(w).map(|w| (w, &[] as &[&str]))).collect::<Option<_>>()?;
    let all: Choices = Box::leak(all.into_boxed_slice());
    KEPT.lock().unwrap().insert(written.to_string(), all);
    Some(all)
}

const TOO_MANY: &str = "there are too many different commands: start the game again";

/// Whether a command can be called this.
pub fn is_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= MOST_LETTERS && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

/// Whether an argument can: it's what comes after a `$`.
fn is_arg(s: &str) -> bool {
    is_name(s) && !s.contains('-')
}

/// An argument as it's written, checked, with nothing kept for good: the
/// market reads any number of these.
struct Written<'a> {
    name: &'a str,
    kind: Is<'a>,
    default: Option<&'a str>,
}

enum Is<'a> {
    Words(Vec<&'a str>),
    Plain(Kind),
}

impl<'a> Written<'a> {
    /// Reads one: `count: whole 1..8 = 4`.
    fn parse(s: &'a str) -> Result<Written<'a>, String> {
        let (name, rest) = s.split_once(':').ok_or_else(|| format!("\"{s}\" should be a name, a colon and what it is, like \"count: whole 1..8\""))?;
        let name = name.trim();
        if !is_arg(name) {
            return Err(format!("\"{name}\" can't be an argument's name: that's small letters, digits and _, {MOST_LETTERS} at most"));
        }
        let (kind, default) = rest.split_once('=').map_or((rest, None), |(k, d)| (k, Some(d.trim())));
        let (kind, more) = kind.trim().split_once(char::is_whitespace).unwrap_or((kind.trim(), ""));
        let more = more.trim();
        let plain = |k: Kind| if more.is_empty() { Ok(Is::Plain(k)) } else { Err(format!("{name}: \"{more}\" is more than {kind} takes")) };
        let kind = match kind {
            "whole" => {
                let (min, max) = more.split_once("..").and_then(|(a, b)| Some((a.trim().parse::<i32>().ok()?, b.trim().parse::<i32>().ok()?))).filter(|(a, b)| a <= b).ok_or_else(|| format!("{name}: a whole number says from what to what, like \"whole 1..8\""))?;
                Is::Plain(Kind::Whole { min: min.into(), max: max.into(), offer: &[] })
            }
            "word" => {
                let words: Vec<&str> = more.split('|').map(str::trim).collect();
                if words.len() > MOST_CHOICES || !words.iter().all(|w| !w.is_empty() && w.len() <= MOST_LETTERS && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))) {
                    return Err(format!("{name}: the words are small letters, digits, _ and -, with | between them, like \"word red|blue\", {MOST_CHOICES} at most"));
                }
                Is::Words(words)
            }
            "player" => plain(Kind::Player)?,
            "item" => plain(Kind::Item)?,
            "block" => plain(Kind::Block)?,
            "text" => plain(Kind::Text)?,
            k => return Err(format!("{name}: there's no kind of argument called \"{k}\": it can be whole, word, player, item, block or text")),
        };
        // the rest are checked as they're used, since only a world knows them
        if let Some(d) = default {
            let fits = match &kind {
                Is::Plain(Kind::Whole { min, max, .. }) => d.parse().is_ok_and(|n| (*min..=*max).contains(&n)),
                Is::Words(all) => all.contains(&d),
                Is::Plain(Kind::Player) => return Err(format!("{name}: a player has nothing it can be when it's left out")),
                _ => !d.is_empty() && !d.contains(['\n', '$']),
            };
            if !fits {
                return Err(format!("{name}: \"{d}\" isn't one it can be"));
            }
        }
        Ok(Written { name, kind, default })
    }

    /// It as the tree holds it.
    fn keep(self) -> Result<Arg, String> {
        let kind = match self.kind {
            Is::Words(all) => Kind::Choice(choices(&all.join("|"), &all).ok_or(TOO_MANY)?),
            Is::Plain(k) => k,
        };
        Ok(Arg { name: lasting(self.name).ok_or(TOO_MANY)?, kind, default: self.default.map(str::to_string) })
    }
}

impl Declared {
    /// What it takes, or what's wrong with it.
    pub fn args(&self, name: &str) -> Result<Vec<Arg>, String> {
        self.read(name)?.into_iter().map(Written::keep).collect()
    }

    fn read(&self, name: &str) -> Result<Vec<Written<'_>>, String> {
        let bad = |why: String| format!("[commands.{name}] in potluck.toml: {why}.");
        if !is_name(name) {
            return Err(bad(format!("a command's name is small letters, digits, _ and -, {MOST_LETTERS} at most, and starts with a letter")));
        }
        if self.about.trim().is_empty() || self.about.chars().count() > MOST_ABOUT || self.about.chars().any(char::is_control) {
            return Err(bad(format!("about says what it does, in {MOST_ABOUT} letters at most")));
        }
        if !self.run.is_empty() && (!path::is_function(&self.run) || self.run.contains(':')) {
            return Err(bad("run names one of the creation's functions, like \"start\", or is left out for its code to answer".into()));
        }
        if self.args.len() > MOST_ARGS {
            return Err(bad(format!("a command takes {MOST_ARGS} arguments at most")));
        }
        let all = self.args.iter().map(|a| Written::parse(a)).collect::<Result<Vec<Written>, String>>().map_err(bad)?;
        for (i, a) in all.iter().enumerate() {
            if all[..i].iter().any(|b| b.name == a.name) {
                return Err(bad(format!("two arguments are called {}", a.name)));
            }
            if matches!(a.kind, Is::Plain(Kind::Text)) && i + 1 < all.len() {
                return Err(bad(format!("{}: text is the rest of the line, so it comes last", a.name)));
            }
            if a.default.is_none() && all[..i].iter().any(|b| b.default.is_some()) {
                return Err(bad(format!("{} comes after one that can be left out, so it has to say what it is then too", a.name)));
            }
        }
        Ok(all)
    }

    /// It as a part of the tree, doing `run`.
    pub fn node<R: Clone>(&self, name: &str, run: R) -> Result<Node<R>, String> {
        let args = self.args(name)?;
        let mut next: Option<Node<R>> = None;
        // a line may end where the rest can be left out
        let mut ends = true;
        for a in args.iter().rev() {
            let mut n = arg(a.name, a.kind.clone());
            if ends {
                n = n.runs(run.clone());
            }
            if let Some(m) = next.take() {
                n = n.then(m);
            }
            ends &= a.default.is_some();
            next = Some(n);
        }
        let mut n = word(lasting(name).ok_or(TOO_MANY)?).about(lasting(self.about.trim()).ok_or(TOO_MANY)?);
        if ends {
            n = n.runs(run);
        }
        Ok(match next {
            Some(m) => n.then(m),
            None => n,
        })
    }
}

/// A value as `$name` stands for it.
pub fn written(v: &Value) -> Option<String> {
    match v {
        Value::Whole(n) => Some(n.to_string()),
        Value::Choice(c) => Some(c.to_string()),
        Value::Text(t) | Value::Player(t) => Some(t.clone()),
        _ => None,
    }
}

/// Each `$name` in `s` that stands for something: where it is, how long,
/// and what for.
fn marks<'a>(s: &str, env: &'a dyn Env) -> Vec<(usize, usize, &'a str)> {
    s.match_indices('$')
        .filter_map(|(i, _)| {
            let name = &s[i + 1..];
            let name = &name[..name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(name.len())];
            Some((i, name.len() + 1, env.given(name)?))
        })
        .collect()
}

fn put(s: &str, env: &dyn Env, with: &dyn Fn(usize, usize, &str) -> Option<String>) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for (i, len, value) in marks(s, env) {
        if let Some(v) = with(i, len, value) {
            out += &s[at..i];
            out += &v;
            at = i + len;
        }
    }
    out + &s[at..]
}

/// A line with the ones inside a longer word put in, like `#$color` and
/// `@a[team=$color]`: only where it's letters and digits, which can't be
/// read as anything more there. The others stay for `read`.
pub(crate) fn fill(line: &str, env: &dyn Env) -> String {
    put(line, env, &|i, len, v| {
        let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
        let whole = space(line[..i].chars().next_back()) && space(line[i + len..].chars().next());
        let plain = !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        // after a quote it's most likely JSON, which knows words from numbers
        (!whole && plain && !line[..i].contains('"')).then(|| v.to_string())
    })
}

/// Reads an argument, which may be a `$name` that stands for one.
pub(crate) fn read(kind: &Kind, rest: &str, last: bool, env: &dyn Env) -> Result<Vec<(Value, usize)>, Why> {
    let w = first(rest);
    match kind {
        Kind::Text => return Ok(vec![(Value::Text(put(rest.trim_end(), env, &|_, _, v| Some(v.to_string()))), rest.len())]),
        Kind::Json => {
            let text = rest.trim_end();
            let quoted = |v: &str| {
                let mut out = String::new();
                for c in v.chars() {
                    match c {
                        '"' | '\\' => out.extend(['\\', c]),
                        c if c.is_control() => out.push(' '),
                        c => out.push(c),
                    }
                }
                out
            };
            let text = put(text, env, &|i, _, v| {
                // in quotes already, or a number or words of its own
                let (mut inside, mut after) = (false, false);
                for c in text[..i].chars() {
                    match c {
                        _ if after => after = false,
                        '\\' if inside => after = true,
                        '"' => inside = !inside,
                        _ => {}
                    }
                }
                Some(if inside { quoted(v) } else if v.parse::<i64>().is_ok() { v.to_string() } else { format!("\"{}\"", quoted(v)) })
            });
            return Ok(vec![(Value::Text(text), rest.len())]);
        }
        _ => {}
    }
    let Some(v) = w.strip_prefix('$').and_then(|n| env.given(n)) else { return kind.read(rest, last, env) };
    let v = v.trim();
    // a selector is never somebody's to type here
    if v.is_empty() || v.starts_with('@') {
        return Err(Why::Wrong);
    }
    let ways: Vec<(Value, usize)> = kind.read(v, true, env)?.into_iter().filter(|(_, len)| *len == v.len()).map(|(x, _)| (x, w.len())).collect();
    if ways.is_empty() { Err(Why::Wrong) } else { Ok(ways) }
}
