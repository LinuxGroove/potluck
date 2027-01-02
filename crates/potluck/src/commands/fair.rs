//! Fair play (docs/commands-plan.md, section 5): once a command that isn't
//! for everyone has changed a mini game's round, or a player in it, that
//! round puts nothing on the boards, and the command log says why.
//!
//! It goes by what a command changed, its undo too, not by which it was. A
//! command a game has for everyone is part of playing it, and so are the
//! functions a creation runs by itself. A creation that never says where its
//! round is (`game.round`) has none to spoil.

use std::collections::BTreeSet;

use bevy::prelude::*;

use super::execute::Who;
use super::undo::{Beside, Job};
use super::{Answer, Do, Hands, Player};
use crate::arena::{Arena, Area};

/// A creation's round, as it says itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Round {
    phase: String,
    /// A command changed it, or what it'll start from.
    off: bool,
}

impl Round {
    /// Goes on to where the creation says it is. What was changed while it
    /// waited goes for the round that comes of it, and one that only stops
    /// counting down is the same one still waiting.
    pub fn goes(&mut self, phase: &str) {
        if matches!(self.phase.as_str(), "playing" | "ending") && !matches!(phase, "playing" | "ending") {
            self.off = false;
        }
        self.phase = phase.into();
    }

    pub fn counts(&self) -> bool {
        !self.off
    }
}

/// The creation whose area it is.
fn whose(a: &Area) -> &str {
    a.key.split_once('/').map_or(&a.key, |(c, _)| c)
}

/// The creation whose game someone's in, unless they only watch.
fn playing<'a>(p: &Player, arena: &'a Arena) -> Option<&'a str> {
    arena.deciding(p.pos.is_finite().then(|| p.pos.floor().as_ivec3())?).filter(|_| !p.watching).map(whose)
}

/// Whose games these would change, for what nothing else tells of once
/// they're done.
pub fn about<'a>(answers: impl IntoIterator<Item = &'a Answer>, here: &[Player], arena: &Arena) -> BTreeSet<String> {
    let player = |id: u32| here.iter().find(|p| p.id == id).and_then(|p| playing(p, arena)).map(str::to_string);
    let game = |answer: &Answer| match answer {
        Answer::Go { who, .. } | Answer::Vital { to: who, .. } | Answer::Kill { who: Who::Player(who), .. } => player(*who),
        Answer::Own { who, what: Do::Mode { .. } | Do::Spectate | Do::Fly { .. } } => player(*who),
        Answer::Function { name, .. } | Answer::Schedule { name, .. } => Some(super::functions::home_of(name).to_string()),
        Answer::Made { asked, .. } if !asked.playing => Some(super::functions::home_of(&asked.function).to_string()),
        _ => None,
    };
    answers.into_iter().filter_map(game).collect()
}

/// Whose games this changed, and whether it changed the world's own rules,
/// which all of them go by.
fn changed(jobs: &[Job], beside: &Beside, here: &[Player], arena: &Arena) -> (BTreeSet<String>, bool) {
    let mut games = BTreeSet::new();
    let named = beside.moved.iter().map(|m| &m.who).chain(beside.kept.iter().filter(|k| k.what != super::players::OP).map(|k| &k.who));
    // being made an op changes nothing by itself
    for who in named {
        games.extend(here.iter().filter(|p| p.name.trim() == who.trim()).filter_map(|p| playing(p, arena)).map(str::to_string));
    }
    for l in &beside.lives {
        let (super::creatures::Life::Came(s) | super::creatures::Life::Went(s)) = l;
        games.insert(s.creation.clone());
        games.extend(arena.deciding(s.pos.floor().as_ivec3()).map(|a| whose(a).to_string()));
    }
    // how things look changes no game
    games.extend(beside.marks.iter().filter(|m| !matches!(m.what, super::marks::What::Shown | super::marks::What::Color(_))).map(|m| m.of.clone()));
    let reaches = |a: &Area, lo: IVec3, hi: IVec3| lo.cmple(a.max).all() && hi.cmpge(a.min).all();
    for a in &arena.areas {
        let hit = jobs.iter().any(|j| match j {
            Job::Fill { lo, hi, .. } => reaches(a, *lo, *hi),
            Job::Copy { lo, hi, to, cut, .. } => reaches(a, *to, *to + (*hi - *lo)) || *cut && reaches(a, *lo, *hi),
            Job::Back { cells, .. } => cells.iter().any(|c| a.holds(c.p)),
        });
        if hit {
            games.insert(whose(a).to_string());
        }
    }
    (games, !beside.settings.is_empty())
}

impl Hands<'_> {
    /// Stops the rounds a command changed from counting, and tells whoever's
    /// in them, once. `id` is the command's, in the log.
    pub fn fair(&mut self, id: u64, about: BTreeSet<String>, jobs: &[Job], beside: &Beside) {
        let (mut games, every) = changed(jobs, beside, self.here, &self.voxels.arena);
        games.extend(about);
        let off: Vec<String> = {
            let mut sh = self.scripts.shared.lock().unwrap();
            let hit = sh.rounds.iter_mut().filter(|(c, r)| r.counts() && !r.phase.is_empty() && (every || games.contains(*c)));
            hit.map(|(c, r)| {
                r.off = true;
                c.clone()
            }).collect()
        };
        if off.is_empty() {
            return;
        }
        let here = self.here;
        for p in here.iter().filter(|p| p.pos.is_finite() && self.voxels.arena.deciding(p.pos.floor().as_ivec3()).is_some_and(|a| off.iter().any(|c| c == whose(a)))) {
            let text = "A command changed this round, so it won't count for the boards.";
            match self.owner == Some(p.id) {
                true => self.toasts.push(text),
                false => self.net.tell(p.id, text),
            }
        }
        self.log.spoils(id, off);
    }
}
