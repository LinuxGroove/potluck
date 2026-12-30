//! The world's settings that commands change (`/gamerule`, `/difficulty`),
//! and how `/undo` puts them back (docs/commands-plan.md, section 11).
//!
//! They're the ones on a kept world's Change page, so a change is written
//! there at once. A server's are its `server.toml`'s, which nothing here
//! writes to: a change lasts until it starts again.

use serde::{Deserialize, Serialize};

use super::{Done, Hands};
use crate::script::{Danger, WorldRules};

/// What `/undo` and the log call the world's danger, beside its rules.
pub const DIFFICULTY: &str = "difficulty";

/// One setting a command changed, in the words it's typed with.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Was {
    pub name: String,
    pub was: String,
    pub now: String,
}

/// How a world is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Set {
    pub rules: WorldRules,
    pub danger: Danger,
}

fn word(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

impl Set {
    pub fn get(&self, name: &str) -> Option<&'static str> {
        if name == DIFFICULTY { Some(self.danger.as_str()) } else { self.rules.get(name).map(word) }
    }

    /// Sets one, if it's a setting and that's something it can be.
    fn put(&mut self, name: &str, to: &str) {
        if name == DIFFICULTY {
            self.danger = Danger::parse(to).unwrap_or(self.danger);
        } else if self.rules.get(name).is_some_and(|on| word(on) != to) {
            self.rules.flip(name);
        }
    }

    /// Puts back what a command changed, but for what's been changed since
    /// (unless `force`). Gives those.
    pub fn back<'a>(&mut self, all: &'a [Was], force: bool) -> Vec<&'a Was> {
        let mut stay = vec![];
        for w in all {
            if force || self.get(&w.name) == Some(w.now.as_str()) {
                self.put(&w.name, &w.was);
            } else {
                stay.push(w);
            }
        }
        stay
    }

    /// What's different in `now`.
    pub fn changes(&self, now: &Set) -> Vec<Was> {
        WorldRules::NAMES
            .into_iter()
            .chain([DIFFICULTY])
            .filter_map(|n| Some((n, self.get(n)?, now.get(n)?)))
            .filter(|(_, was, now)| was != now)
            .map(|(n, was, now)| Was { name: n.into(), was: was.into(), now: now.into() })
            .collect()
    }
}

/// "pvp is off and difficulty is hard", for what a command left behind.
pub fn said(all: &[Was]) -> String {
    all.iter().map(|w| format!("{} is {}", w.name, w.now)).collect::<Vec<_>>().join(", ")
}

impl Hands<'_> {
    /// How this world is set now.
    pub fn set(&self) -> Set {
        Set { rules: self.scripts.world_rules(), danger: self.scripts.danger() }
    }

    /// Sets it, here and in a kept world's folder, and notes what changed.
    pub fn put_settings(&mut self, to: Set) -> Result<(), String> {
        let changed = self.set().changes(&to);
        if changed.is_empty() {
            return Ok(());
        }
        if let Some(id) = self.world {
            crate::worlds::set_rules(id, to.rules, to.danger).map_err(|e| format!("The world's settings couldn't be written: {e}"))?;
        }
        self.scripts.set_rules(to.rules);
        self.scripts.set_danger(to.danger);
        self.beside.settings.extend(changed);
        Ok(())
    }

    /// `/gamerule` and `/difficulty`: says how one is set, or all the rules
    /// (no name), or changes one.
    pub(super) fn setting(&mut self, by: u32, name: Option<&'static str>, to: Option<&'static str>) -> Done {
        let now = self.set();
        let Some(name) = name else {
            let all: Vec<String> = WorldRules::NAMES.iter().filter_map(|n| Some(format!("{n} is {}", now.get(n)?))).collect();
            self.tell(by, format!("{}.", all.join(", ")));
            return Done::all(0);
        };
        let is = now.get(name).unwrap_or_default();
        let Some(to) = to else {
            self.tell(by, format!("{name} is {is}."));
            return Done::all(0);
        };
        if is == to {
            self.tell(by, format!("{name} is {to} already."));
            return Done::all(0);
        }
        let mut next = now;
        next.put(name, to);
        match self.put_settings(next) {
            Ok(()) => {
                let until = if self.server { " until the server starts again" } else { "" };
                self.tell(by, format!("{name} is {to} now{until}. It was {is}."));
                Done::all(1)
            }
            Err(why) => {
                self.tell(by, why);
                Done::not()
            }
        }
    }
}
