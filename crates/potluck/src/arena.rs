//! Arenas for mini games (`@potluck/arena` 0.1): areas of the world where
//! the host decides what players may change, and a journal of every block
//! changed inside them since, so a map is put back as it was after a round.
//!
//! The areas live with the world (`Voxels::arena`), not in a creation's VM,
//! because the host's check on what a guest changes (`net::host_net`'s
//! `Msg::Blocks`) and the journal (`Voxels::set`) both need them. They
//! aren't saved: a creation says them again when it starts.

use crate::blocks::{self, BlockId, AIR};
use bevy::math::{IVec3, Vec3};
use std::collections::{HashMap, HashSet};

/// Most areas a world keeps at once (a Build Battle has one per plot).
pub const MAX_AREAS: usize = 64;
/// Most changed blocks the journal keeps; past it changes aren't put back.
pub const MAX_JOURNAL: usize = 400_000;
/// Longest key.
pub const KEY_LEN: usize = 64;
/// Longest side of an area.
pub const MAX_SIDE: i32 = 1024;
/// Most blocks one `arena.fill` changes.
pub const MAX_FILL: usize = 262_144;

/// What players may do inside an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Nothing changes (but blocks named in `breaks`).
    All,
    /// Put blocks down anywhere there's room, and take away only blocks a
    /// player put down since the area was made (or named in `breaks`).
    Placed,
    /// Anything goes (for whoever the area lets in).
    Open,
}

impl Rule {
    pub fn by_name(n: &str) -> Option<Rule> {
        match n {
            "all" => Some(Rule::All),
            "placed" => Some(Rule::Placed),
            "open" => Some(Rule::Open),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Area {
    pub key: String,
    pub min: IVec3,
    pub max: IVec3,
    pub rule: Rule,
    /// Only these players may change anything here; None lets everyone.
    pub players: Option<HashSet<u32>>,
    /// Blocks anyone let in may break whatever the rule says (by base).
    pub breaks: HashSet<BlockId>,
    /// The world's own fighting (Sparring, Ranged) reaches players here
    /// when the world has pvp on (arena 0.3); off, only the game that made
    /// the area hears players hit each other here.
    pub pvp: bool,
}

impl Area {
    pub fn holds(&self, p: IVec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    fn volume(&self) -> i64 {
        let d = (self.max - self.min).as_i64vec3() + 1;
        d.x * d.y * d.z
    }
}

#[derive(Default, Debug, Clone)]
pub struct Arena {
    pub areas: Vec<Area>,
    /// What each changed spot inside an area held before its first change.
    pub journal: HashMap<IVec3, BlockId>,
}

impl Arena {
    /// Adds an area, or replaces the one with that key.
    pub fn put(&mut self, area: Area) -> Result<(), String> {
        if let Some(a) = self.areas.iter_mut().find(|a| a.key == area.key) {
            *a = area;
            return Ok(());
        }
        if self.areas.len() >= MAX_AREAS {
            return Err(format!("a world keeps {MAX_AREAS} areas at most"));
        }
        self.areas.push(area);
        Ok(())
    }

    pub fn remove(&mut self, key: &str) -> bool {
        let n = self.areas.len();
        self.areas.retain(|a| a.key != key);
        n != self.areas.len()
    }

    pub fn get(&self, key: &str) -> Option<&Area> {
        self.areas.iter().find(|a| a.key == key)
    }

    /// Whether any area holds `p`, so `Voxels::set` notes what it was.
    pub fn watches(&self, p: IVec3) -> bool {
        !self.areas.is_empty() && self.areas.iter().any(|a| a.holds(p))
    }

    /// Notes what `p` held before it changes, the first time only.
    pub fn note(&mut self, p: IVec3, was: BlockId) {
        if self.journal.len() < MAX_JOURNAL || self.journal.contains_key(&p) {
            self.journal.entry(p).or_insert(was);
        }
    }

    /// Whether the block at `p` was put there since its area was made (the
    /// spot held air, or water, before).
    pub fn placed(&self, p: IVec3) -> bool {
        self.journal.get(&p).is_some_and(|b| *b == AIR || blocks::is_water(*b))
    }

    /// The area that decides `p`: the smallest that holds it, so a plot
    /// inside a map decides its own blocks.
    pub fn deciding(&self, p: IVec3) -> Option<&Area> {
        self.areas.iter().filter(|a| a.holds(p)).min_by_key(|a| a.volume())
    }

    /// The creation whose area (a mini game's map or waiting room) holds
    /// the spot a player stands at, if any: there only that creation hears
    /// players hit each other, and only its shots hit them, so the world's
    /// own fighting (Sparring, Ranged) stays out of mini games. None where
    /// no area holds it, or the area deciding it lets the world's pvp in.
    pub fn owner_at(&self, at: Vec3) -> Option<&str> {
        if self.areas.is_empty() || !at.is_finite() {
            return None;
        }
        let a = self.deciding(at.floor().as_ivec3()).filter(|a| !a.pvp)?;
        Some(a.key.split_once('/').map_or(a.key.as_str(), |(c, _)| c))
    }

    /// Whether player `pid` may change `p` from `old` to `new`, and why not.
    pub fn may(&self, pid: u32, p: IVec3, old: BlockId, new: BlockId) -> Result<(), &'static str> {
        let Some(a) = self.deciding(p) else { return Ok(()) };
        if old == new {
            return Ok(());
        }
        if a.players.as_ref().is_some_and(|ps| !ps.contains(&pid)) {
            return Err("You can't build here.");
        }
        let breaking = old != AIR && !blocks::is_water(old);
        if breaking && a.breaks.contains(&blocks::base(old)) {
            return Ok(());
        }
        match a.rule {
            Rule::Open => Ok(()),
            Rule::All => Err("This part of the map can't be changed."),
            Rule::Placed if !breaking => Ok(()),
            Rule::Placed if self.placed(p) => Ok(()),
            Rule::Placed => Err("You can only break blocks players put down."),
        }
    }

    /// The spots in an area to put back, with what they held, taken out of
    /// the journal.
    pub fn take_back(&mut self, key: &str) -> Vec<(IVec3, BlockId)> {
        let Some(a) = self.get(key).cloned() else { return vec![] };
        let back: Vec<(IVec3, BlockId)> = self.journal.iter().filter(|(p, _)| a.holds(**p)).map(|(p, b)| (*p, *b)).collect();
        for (p, _) in &back {
            self.journal.remove(p);
        }
        back
    }

    /// Forgets what was changed in an area, so what's there now is what
    /// `reset` puts back to (after building a map).
    pub fn forget(&mut self, key: &str) {
        if let Some(a) = self.get(key).cloned() {
            self.journal.retain(|p, _| !a.holds(*p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(key: &str, min: IVec3, max: IVec3, rule: Rule) -> Area {
        Area { key: key.into(), min, max, rule, players: None, breaks: HashSet::new(), pvp: false }
    }

    #[test]
    fn the_smallest_area_decides() {
        let mut a = Arena::default();
        a.put(area("map", IVec3::splat(0), IVec3::splat(100), Rule::All)).unwrap();
        let mut plot = area("plot", IVec3::splat(10), IVec3::splat(20), Rule::Open);
        plot.players = Some([7].into());
        a.put(plot).unwrap();
        let stone = blocks::by_name("Stone").unwrap();
        assert!(a.may(7, IVec3::splat(15), AIR, stone).is_ok());
        assert!(a.may(8, IVec3::splat(15), AIR, stone).is_err());
        assert!(a.may(7, IVec3::splat(50), AIR, stone).is_err());
        assert!(a.may(7, IVec3::splat(500), AIR, stone).is_ok());
    }

    #[test]
    fn placed_lets_players_break_only_what_players_put_down() {
        let mut a = Arena::default();
        let mut map = area("map", IVec3::splat(0), IVec3::splat(100), Rule::Placed);
        let bed = blocks::by_name("Stone bricks").unwrap();
        map.breaks.insert(bed);
        a.put(map).unwrap();
        let stone = blocks::by_name("Stone").unwrap();
        let p = IVec3::new(5, 5, 5);
        assert!(a.may(1, p, stone, AIR).is_err());
        assert!(a.may(1, p, AIR, stone).is_ok());
        a.note(p, AIR);
        assert!(a.may(1, p, stone, AIR).is_ok());
        assert!(a.may(1, IVec3::new(6, 5, 5), bed, AIR).is_ok());
        assert_eq!(a.take_back("map"), vec![(p, AIR)]);
        assert!(a.journal.is_empty());
    }
}
