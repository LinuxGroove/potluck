//! What a player can tell about the map from what their game knows: blocks
//! by name round them, creatures by kind, other players. Nothing here knows
//! where a game put anything; it looks.

use bevy::prelude::*;

use crate::blocks;
use crate::creatures::{Body, Herd};
use crate::net::Net;
use crate::world::Voxels;

/// Every block within `rx` blocks across and from `dy.0` to `dy.1` up or down
/// from `centre` whose name `pred` likes, nearest first.
pub fn find_blocks(v: &Voxels, centre: IVec3, rx: i32, dy: (i32, i32), pred: impl Fn(&str) -> bool) -> Vec<IVec3> {
    let mut out = vec![];
    for x in centre.x - rx..=centre.x + rx {
        for z in centre.z - rx..=centre.z + rx {
            for y in centre.y + dy.0..=centre.y + dy.1 {
                let id = v.get(x, y, z);
                if id != blocks::AIR && pred(blocks::block(id).name) {
                    out.push(IVec3::new(x, y, z));
                }
            }
        }
    }
    out.sort_by_key(|p| (*p - centre).length_squared());
    out
}

/// The names of the beds round a point and where each one's blocks are. A bed
/// is two blocks long; the list has both.
pub fn beds(v: &Voxels, centre: IVec3, rx: i32) -> Vec<(String, IVec3)> {
    find_blocks(v, centre, rx, (-14, 14), |n| n.to_ascii_lowercase().ends_with(" bed")).into_iter().map(|p| (blocks::block(v.get(p.x, p.y, p.z)).name.to_string(), p)).collect()
}

/// Creatures whose kind's name has `word` in it (any case), nearest first.
pub fn bodies<'a>(herd: &'a Herd, from: Vec3, word: &str) -> Vec<&'a Body> {
    let word = word.to_ascii_lowercase();
    let mut out: Vec<&Body> = herd.bodies.values().filter(|b| b.kind.to_ascii_lowercase().contains(&word)).collect();
    out.sort_by(|a, b| a.pos.distance(from).total_cmp(&b.pos.distance(from)));
    out
}

/// Other players by name and place.
pub fn players(net: &Net) -> Vec<(String, Vec3)> {
    net.remote_players().iter().filter(|r| !r.watch).map(|r| (r.name.clone(), r.pos)).collect()
}

/// The middle and the sides of a block cluster (the zone, a pen's floor).
pub fn extent(cells: &[IVec3]) -> Option<(Vec3, IVec3, IVec3)> {
    let first = *cells.first()?;
    let (lo, hi) = cells.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    Some(((lo.as_vec3() + hi.as_vec3()) * 0.5 + Vec3::new(0.5, 1.0, 0.5), lo, hi))
}

/// The cells of the largest group (cells touching along an edge or a corner)
/// among `cells`: one pen's floor out of both pens' wool.
pub fn biggest_group(cells: &[IVec3]) -> Vec<IVec3> {
    let set: std::collections::HashSet<IVec3> = cells.iter().copied().collect();
    let mut seen = std::collections::HashSet::new();
    let mut best: Vec<IVec3> = vec![];
    for &c in cells {
        if seen.contains(&c) {
            continue;
        }
        let mut group = vec![];
        let mut todo = vec![c];
        seen.insert(c);
        while let Some(p) = todo.pop() {
            group.push(p);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let n = p + IVec3::new(dx, 0, dz);
                    if set.contains(&n) && seen.insert(n) {
                        todo.push(n);
                    }
                }
            }
        }
        if group.len() > best.len() {
            best = group;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_are_told_apart() {
        let mut cells = vec![];
        for x in 0..4 {
            for z in 0..3 {
                cells.push(IVec3::new(x, 5, z));
            }
        }
        cells.push(IVec3::new(20, 5, 0));
        cells.push(IVec3::new(21, 5, 0));
        let g = biggest_group(&cells);
        assert_eq!(g.len(), 12);
        let (mid, lo, hi) = extent(&g).unwrap();
        assert_eq!((lo, hi), (IVec3::new(0, 5, 0), IVec3::new(3, 5, 2)));
        assert_eq!(mid, Vec3::new(2.0, 6.0, 1.5));
    }

    #[test]
    fn blocks_are_found_by_name_nearest_first() {
        let mut v = crate::tests::world();
        let wool = blocks::by_name("Red wool").unwrap();
        for p in [IVec3::new(192, 100, -560), IVec3::new(196, 100, -560), IVec3::new(200, 101, -560)] {
            v.set(p, wool);
        }
        let found = find_blocks(&v, IVec3::new(197, 100, -560), 10, (-3, 3), |n| n == "Red wool");
        assert_eq!(found.first(), Some(&IVec3::new(196, 100, -560)));
        assert_eq!(found.len(), 3);
        assert!(find_blocks(&v, IVec3::new(197, 100, -560), 2, (-3, 3), |n| n == "Blue wool").is_empty());
    }
}
