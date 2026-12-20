//! Finding a way on foot through the blocks the client knows: A* over the
//! cells a player can stand in. It steps up a block, drops up to three, jumps
//! a one-block gap in a straight line, and keeps off what hurts (spike traps)
//! and what falls away (crumble blocks) where it can.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use bevy::prelude::*;

use crate::blocks;
use crate::world::Voxels;

/// How far a drop it will take on purpose.
const DROP: i32 = 3;
/// Cells it looks at before it settles for the nearest it got to.
const BUDGET: usize = 12_000;

/// What a cell's floor is worth to stand on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Floor {
    /// Nothing to stand on (or it hurts).
    No,
    Yes,
    /// It falls away or is better avoided: allowed, at a price.
    Dear,
}

pub fn name(v: &Voxels, p: IVec3) -> &'static str {
    blocks::block(v.get(p.x, p.y, p.z)).name
}

pub fn solid(v: &Voxels, p: IVec3) -> bool {
    blocks::is_solid(v.get(p.x, p.y, p.z))
}

/// What the block under a standing cell is like.
pub fn floor_of(v: &Voxels, foot: IVec3) -> Floor {
    let under = foot - IVec3::Y;
    if !solid(v, under) {
        return Floor::No;
    }
    let n = name(v, under).to_ascii_lowercase();
    if n.contains("spike") || n.contains("fence") || n.contains("lava") || n.contains("magma") || n.contains("cactus") {
        Floor::No
    } else if n.contains("crumble") {
        Floor::Dear
    } else {
        Floor::Yes
    }
}

/// Whether a body fits in a cell (feet and head clear).
pub fn clear(v: &Voxels, foot: IVec3) -> bool {
    !solid(v, foot) && !solid(v, foot + IVec3::Y)
}

/// Whether a player could stand with their feet in this cell.
pub fn standable(v: &Voxels, foot: IVec3) -> bool {
    clear(v, foot) && floor_of(v, foot) != Floor::No
}

#[derive(Clone, Copy, PartialEq)]
struct Node {
    f: f32,
    p: IVec3,
}

impl Eq for Node {}

impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f).then_with(|| (o.p.x, o.p.y, o.p.z).cmp(&(self.p.x, self.p.y, self.p.z)))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// One step of a path: the cell to be in, and whether getting there takes a
/// jump (a step up or a gap).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub cell: IVec3,
    pub jump: bool,
}

/// The way found: the legs to take, and whether it got all the way to the
/// goal (false: it's the nearest it could reach, where bridging has to begin).
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub legs: Vec<Leg>,
    pub arrived: bool,
}

const FLAT: [IVec3; 8] = [
    IVec3::new(1, 0, 0),
    IVec3::new(-1, 0, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(0, 0, -1),
    IVec3::new(1, 0, 1),
    IVec3::new(1, 0, -1),
    IVec3::new(-1, 0, 1),
    IVec3::new(-1, 0, -1),
];

/// Every cell a step from `from` can reach, with what it costs and whether
/// it takes a jump.
fn moves(v: &Voxels, from: IVec3) -> Vec<(IVec3, f32, bool)> {
    let mut out = vec![];
    for d in FLAT {
        let diagonal = d.x != 0 && d.z != 0;
        // no cutting corners through a block
        if diagonal && (solid(v, from + IVec3::new(d.x, 0, 0)) || solid(v, from + IVec3::new(0, 0, d.z)) || solid(v, from + IVec3::new(d.x, 1, 0)) || solid(v, from + IVec3::new(0, 1, d.z))) {
            continue;
        }
        let ahead = from + d;
        let step = if diagonal { 1.42 } else { 1.0 };
        if clear(v, ahead) {
            match floor_of(v, ahead) {
                Floor::Yes => {
                    out.push((ahead, step, false));
                    continue;
                }
                Floor::Dear => {
                    out.push((ahead, step + 8.0, false));
                    continue;
                }
                Floor::No => {}
            }
            // nothing under it: a drop, if what's below is safe to land on
            if !solid(v, ahead - IVec3::Y) {
                for k in 1..=DROP {
                    let down = ahead - IVec3::Y * k;
                    if !clear(v, down) {
                        break;
                    }
                    if floor_of(v, down) != Floor::No {
                        out.push((down, step + 1.0 + k as f32, false));
                        break;
                    }
                }
            }
            // a gap of one, jumped in a straight line
            if !diagonal && !solid(v, ahead - IVec3::Y) {
                let far = from + d * 2;
                if clear(v, far) && floor_of(v, far) == Floor::Yes && clear(v, from + IVec3::Y * 2) && clear(v, ahead + IVec3::Y) {
                    out.push((far, 4.0, true));
                }
            }
        } else if !diagonal {
            // a block in the way: step up onto it when there's room
            let up = ahead + IVec3::Y;
            if clear(v, up) && !solid(v, from + IVec3::Y * 2) && floor_of(v, up) != Floor::No {
                let dear = if floor_of(v, up) == Floor::Dear { 8.0 } else { 0.0 };
                out.push((up, 2.0 + dear, true));
            }
        }
    }
    out
}

/// A way from `from` (a standing cell) to within `within` blocks (flat) of
/// `to`, never wandering further than `reach` blocks from either end. When
/// there's none, the way to the nearest cell it could reach.
pub fn find(v: &Voxels, from: IVec3, to: IVec3, within: f32, reach: i32) -> Path {
    let lo = from.min(to) - IVec3::new(reach, 20, reach);
    let hi = from.max(to) + IVec3::new(reach, 20, reach);
    let goal = |p: IVec3| {
        let d = Vec2::new((p.x - to.x) as f32, (p.z - to.z) as f32).length();
        d <= within && (p.y - to.y).abs() <= 3
    };
    let h = |p: IVec3| {
        let d = p - to;
        Vec3::new(d.x as f32, d.y as f32 * 1.5, d.z as f32).length()
    };
    let mut open = BinaryHeap::new();
    let mut cost: HashMap<IVec3, f32> = HashMap::new();
    let mut came: HashMap<IVec3, (IVec3, bool)> = HashMap::new();
    cost.insert(from, 0.0);
    open.push(Node { f: h(from), p: from });
    let (mut best, mut best_h) = (from, h(from));
    let mut seen = 0;
    let mut end = None;
    while let Some(Node { p, .. }) = open.pop() {
        if goal(p) {
            end = Some(p);
            break;
        }
        seen += 1;
        if seen > BUDGET {
            break;
        }
        let here = cost[&p];
        for (n, c, jump) in moves(v, p) {
            if n.x < lo.x || n.z < lo.z || n.x > hi.x || n.z > hi.z || n.y < lo.y || n.y > hi.y {
                continue;
            }
            let g = here + c;
            if cost.get(&n).is_none_or(|&old| g < old) {
                cost.insert(n, g);
                came.insert(n, (p, jump));
                let hn = h(n);
                if hn < best_h {
                    best = n;
                    best_h = hn;
                }
                open.push(Node { f: g + hn, p: n });
            }
        }
    }
    let arrived = end.is_some();
    let mut at = end.unwrap_or(best);
    let mut legs = vec![];
    while at != from {
        let Some(&(back, jump)) = came.get(&at) else { break };
        legs.push(Leg { cell: at, jump });
        at = back;
    }
    legs.reverse();
    Path { legs, arrived }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bit of sky over the sea, where nothing is: a flat plate of stone at
    /// y 100, and a second one a gap away.
    fn plate(v: &mut Voxels, x0: i32, x1: i32, z0: i32, z1: i32, y: i32) {
        let stone = blocks::by_name("Stone").unwrap();
        for x in x0..=x1 {
            for z in z0..=z1 {
                v.set(IVec3::new(x, y, z), stone);
            }
        }
    }

    fn sky() -> Voxels {
        crate::tests::world()
    }

    #[test]
    fn walks_across_a_plate_and_up_a_step() {
        let mut v = sky();
        plate(&mut v, 192, 200, -560, -552, 100);
        plate(&mut v, 196, 200, -560, -552, 101);
        let p = find(&v, IVec3::new(192, 101, -556), IVec3::new(199, 102, -556), 0.6, 20);
        assert!(p.arrived, "there's a way over the step");
        assert!(p.legs.iter().any(|l| l.jump), "up the step takes a jump");
        assert_eq!(p.legs.last().unwrap().cell.x, 199);
    }

    #[test]
    fn jumps_a_gap_of_one_but_not_two() {
        let mut v = sky();
        plate(&mut v, 192, 194, -540, -538, 100);
        plate(&mut v, 196, 198, -540, -538, 100);
        let one = find(&v, IVec3::new(193, 101, -539), IVec3::new(197, 101, -539), 0.6, 12);
        assert!(one.arrived, "a gap of one is jumped");
        plate(&mut v, 204, 206, -540, -538, 100);
        let wide = find(&v, IVec3::new(197, 101, -539), IVec3::new(205, 101, -539), 0.6, 20);
        assert!(!wide.arrived, "a wider gap is for bridging");
        assert!(wide.legs.last().is_none_or(|l| l.cell.x <= 198), "it stops at the near edge");
    }

    #[test]
    fn a_drop_is_taken_to_floor_below() {
        let mut v = sky();
        plate(&mut v, 192, 195, -500, -496, 100);
        plate(&mut v, 196, 199, -500, -496, 98);
        let p = find(&v, IVec3::new(194, 101, -498), IVec3::new(198, 99, -498), 0.6, 12);
        assert!(p.arrived);
    }
}
