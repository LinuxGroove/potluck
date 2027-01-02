//! What a creation says of its functions (docs/commands-plan.md, section 8):
//! `[functions]` in its potluck.toml names the ones that run by themselves.
//! What's wrong with it is said here, so the game and the market read it
//! alike. Running them is the game's.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The folder they're in, a world's and a creation's.
pub const FOLDER: &str = "functions/";
/// How many tick functions one creation has, and how many load ones.
const MOST_TICK: usize = 8;
const MOST_LOAD: usize = 16;

/// What `[functions.on]` can name: what Luau hears with `world.on`.
pub const EVENTS: &[&str] = &["player_joined", "player_left", "player_fell", "player_hit", "block_placed", "block_broken", "block_used", "item_placed", "item_used"];

/// What a function can't do: what's about who may be here or do what, and
/// what answers a person.
pub const NOT_IN_ONE: &[&str] = &["op", "deop", "staff", "kick", "ban", "pardon", "allow", "log", "undo", "msg", "r", "p", "help", "find", "home", "worlds", "spectate", "ai", "trigger", "reload"];

/// `[functions]` in potluck.toml: which of a creation's functions run by
/// themselves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ByItself {
    /// Once, each time the creation starts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub load: Vec<String>,
    /// 20 times a second.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tick: Vec<String>,
    /// As a player does something (`EVENTS`), by what it is.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub on: BTreeMap<String, String>,
}

impl ByItself {
    pub fn is_empty(&self) -> bool {
        *self == ByItself::default()
    }

    /// What's wrong with it, if anything is, in a creation that `has` these
    /// files.
    pub fn check(&self, has: impl Fn(&str) -> bool) -> Result<(), String> {
        if self.tick.len() > MOST_TICK || self.load.len() > MOST_LOAD {
            return Err(format!("[functions] in potluck.toml has at most {MOST_LOAD} in load and {MOST_TICK} in tick."));
        }
        if let Some(e) = self.on.keys().find(|e| !EVENTS.contains(&e.as_str())) {
            return Err(format!("[functions.on] in potluck.toml doesn't know \"{e}\": it can be {}.", EVENTS.join(", ")));
        }
        let mut all = self.load.iter().chain(&self.tick).chain(self.on.values());
        match all.find(|n| !has(&file(n))) {
            Some(n) => Err(format!("[functions] in potluck.toml names \"{n}\", but there's no {}.", file(n))),
            None => Ok(()),
        }
    }
}

/// The file a function is in.
pub fn file(name: &str) -> String {
    format!("{FOLDER}{name}.txt")
}

/// The commands in a file, each with a `/`, and which line of it they're on.
pub fn lines(text: &str) -> Vec<(usize, String)> {
    let all = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())).filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    all.map(|(i, l)| (i, if l.starts_with('/') { l.to_string() } else { format!("/{l}") })).collect()
}
