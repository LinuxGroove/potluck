//! What a creation's own developer may do in someone else's world
//! (docs/commands-plan.md, section 5): bring and take away the creatures it
//! makes, give and take its own blocks and items, and change blocks and speak
//! to players inside its own areas. The market says who made what
//! (`Net::makes`); the world's owner can say no to all of it
//! (`creation_developers`).
//!
//! It's held in two places. A selector finds only what's in here, before any
//! filter, so none can widen it. And whatever a command comes to is looked at
//! once more before it's done (`Scope::lets`), where anything not named is
//! refused.

use bevy::prelude::*;
use potluck_commands::plain;

use super::execute::{Found, Who};
use super::undo::{Job, Which};
use super::{Answer, Asked, Do, Player};
use crate::arena::Arena;
use crate::items::Thing;

/// What belongs to someone's creations here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    /// Whose it is.
    pub who: u32,
    /// Their creations that run here, by id.
    pub creations: Vec<String>,
    /// The players in those creations' areas, and themselves.
    pub players: Vec<u32>,
    /// Those areas, and every other creation's.
    areas: Vec<(IVec3, IVec3)>,
    others: Vec<(IVec3, IVec3)>,
}

/// The creation an area is.
fn whose(key: &str) -> &str {
    key.split_once('/').map_or(key, |(c, _)| c)
}

/// The creation that makes a block or an item; None for the game's own.
pub fn maker(thing: Thing) -> Option<String> {
    let block = crate::blocks::base(thing);
    let blocks = || crate::made::table().into_iter().find(|e| e.id == block).map(|e| e.creation);
    crate::made::items::table().into_iter().find(|e| e.id == thing).map(|e| e.creation).or_else(blocks)
}

impl Scope {
    pub fn new(who: u32, creations: Vec<String>, arena: &Arena, here: &[Player]) -> Scope {
        let (own, others): (Vec<_>, Vec<_>) = arena.areas.iter().partition(|a| creations.iter().any(|c| c == whose(&a.key)));
        let deciding = |p: &Player| p.pos.is_finite() && arena.deciding(p.pos.floor().as_ivec3()).is_some_and(|a| creations.iter().any(|c| c == whose(&a.key)));
        let players = here.iter().filter(|p| p.id == who || deciding(p)).map(|p| p.id).collect();
        let boxes = |all: Vec<&crate::arena::Area>| all.into_iter().map(|a| (a.min, a.max)).collect();
        Scope { who, players, areas: boxes(own), others: boxes(others), creations }
    }

    pub fn made(&self, creation: &str) -> bool {
        self.creations.iter().any(|c| c == creation)
    }

    pub fn makes(&self, thing: Thing) -> bool {
        maker(thing).is_some_and(|c| self.made(&c))
    }

    /// Whether a selector may find this.
    pub fn sees(&self, f: &Found) -> bool {
        match f {
            Found::Player(p) => self.players.contains(&p.id),
            Found::Creature(c) => self.made(&c.creation),
        }
    }

    /// All of this box is in one of their areas, and none of it in another
    /// creation's, which may lie inside.
    pub fn holds(&self, lo: IVec3, hi: IVec3) -> bool {
        self.areas.iter().any(|(a, b)| lo.cmpge(*a).all() && hi.cmple(*b).all()) && !self.others.iter().any(|(a, b)| lo.cmple(*b).all() && hi.cmpge(*a).all())
    }

    /// Why something a command comes to isn't theirs to do. What everyone
    /// may do for themselves passes, and what isn't named here doesn't.
    pub fn lets(&self, a: &Answer, ask: &Asked) -> Result<(), String> {
        let me = self.who;
        let player = |id: u32| {
            if self.players.contains(&id) { Ok(()) } else { Err(format!("{} isn't in one of your creation's areas.", ask.here.iter().find(|p| p.id == id).map_or("That player", |p| p.name.trim()))) }
        };
        let thing = |t: Thing| if self.makes(t) { Ok(()) } else { Err(format!("{} isn't your creation's.", crate::items::name(t))) };
        let area = |lo: IVec3, hi: IVec3| if self.holds(lo, hi) { Ok(()) } else { Err("That isn't all inside one of your creation's areas.".to_string()) };
        match a {
            // anyone's, for themselves
            Answer::Private(_) | Answer::Value(_) | Answer::Refused { .. } => Ok(()),
            Answer::Tell { who, .. } | Answer::Own { who, .. } | Answer::Home { who } | Answer::Find { who } | Answer::Worlds { who } | Answer::Portal { who, .. } | Answer::Staff { who, .. } if *who == me => Ok(()),
            Answer::Go { who, going } if *who == me && going.by.is_none() => Ok(()),
            // and a creation's own command says itself who it's for
            Answer::Functions { .. } | Answer::Timers { .. } | Answer::Made { .. } => Ok(()),
            // their creation's
            Answer::Function { name, .. } | Answer::Schedule { name, .. } => {
                let c = super::functions::home_of(name);
                if self.made(c) { Ok(()) } else { Err(format!("{name} isn't your creation's.")) }
            }
            // only where they've been asked, whoever asked
            Answer::Marks { how: super::marks::How::Answer { .. }, .. } => Ok(()),
            // kept apart from the world's and every other creation's
            Answer::Keep { to, .. } if to.iter().all(|k| self.made(&k.of)) => Ok(()),
            Answer::Marks { of, .. } | Answer::Data { change: super::data::Change { of, .. }, .. } if self.made(of) => Ok(()),
            Answer::Summon { name, .. } => {
                // a name two creations have is told of when it's looked up
                if name.split_once(':').is_none_or(|(c, _)| self.creations.iter().any(|o| plain(o) == plain(c))) { Ok(()) } else { Err("That creature isn't your creation's.".into()) }
            }
            Answer::Kill { who: Who::Creature(id), .. } if ask.creatures.iter().any(|c| c.id == *id && self.made(&c.creation)) => Ok(()),
            Answer::Kill { who: Who::Player(id), .. } if *id == me => Err("Say which of your creation's creatures: /kill @e takes them all.".into()),
            Answer::Kill { .. } => Err("Only your creation's own creatures are yours to take away.".into()),
            Answer::Give { to, thing: t, .. } => thing(*t).and_then(|_| player(*to)),
            Answer::Clear { to, thing: Some(t), .. } => thing(*t).and_then(|_| player(*to)),
            Answer::Clear { thing: None, .. } => Err("Say which of your creation's things to take.".into()),
            Answer::Blocks { job: Job::Fill { lo, hi, .. }, .. } => area(*lo, *hi),
            Answer::Blocks { job: Job::Copy { lo, hi, to, .. }, .. } => area(*lo, *hi).and_then(|_| area(*to, *to + (*hi - *lo))),
            Answer::Own { who, what: Do::Told { .. } | Do::Title(_) } => player(*who),
            Answer::Sound { to, .. } => player(*to),
            // `undo::show` looks at what's in it
            Answer::Undo { which: Which::One { force: true, .. } | Which::Last { force: true } | Which::By { force: true, .. }, .. } => Err("What's changed since isn't yours to put back.".into()),
            Answer::Undo { mine: true, .. } => Ok(()),
            _ => Err("That isn't your creation's to do here.".into()),
        }
    }
}
