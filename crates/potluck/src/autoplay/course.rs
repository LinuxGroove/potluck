//! Building: a house, a wall or a tower where standing (Build Battle), or a
//! course down a lane (Trapsmith), and running one to its goal plate.

use std::collections::HashMap;

use bevy::prelude::*;

use super::exec::go_to;
use super::nav;
use super::sense;
use super::skills::*;
use super::{Auto, Ctx, Status};
use crate::input::Controls;

/// The cells of a course down the lane the player stands at the south end of:
/// a wall with a gap, a row of spike traps with a gap on the other side, and
/// a few crumble blocks, each with the block it's made of.
pub fn course(v: &crate::world::Voxels, start: IVec3, seed: u32) -> Vec<(IVec3, &'static str)> {
    // the floor under the start pad, then the rows of grass north of it
    let floor_y = start.y - 1;
    let mut rows = vec![];
    let mut z = start.z - 1;
    while rows.len() < 60 && z > start.z - 60 {
        let n = nav::name(v, IVec3::new(start.x, floor_y, z));
        if n == "Grass" {
            rows.push(z);
        } else if !rows.is_empty() {
            break;
        }
        z -= 1;
    }
    if rows.len() < 8 {
        return vec![];
    }
    let at = |f: f32| rows[((rows.len() as f32 * f) as usize).min(rows.len() - 1)];
    let gap = if seed % 2 == 0 { 3 } else { -3 };
    let mut out = vec![];
    // the lane's inside is nine wide: x - 4 to x + 4
    for dx in -4..=4 {
        if dx != gap {
            for h in 1..=2 {
                out.push((IVec3::new(start.x + dx, floor_y + h, at(0.25)), "Planks"));
            }
        }
        if dx != -gap {
            out.push((IVec3::new(start.x + dx, floor_y + 1, at(0.5)), "Spike trap"));
        }
    }
    for dx in -1..=1 {
        out.push((IVec3::new(start.x + dx, floor_y + 1, at(0.75)), "Crumble block"));
    }
    // south rows first, bottom layer first
    out.sort_by_key(|(p, _)| (-p.z, p.y));
    out
}

pub fn build(a: &mut Auto, cx: &Ctx, c: &mut Controls, plan: Option<&str>, dt: f32) -> Status {
    let me = cx.me;
    if a.g.phase == 0 {
        let at = standing(me);
        let plan = plan.unwrap_or(match a.game {
            super::Game::Trapsmith => "course",
            _ => "house",
        });
        let cells: Vec<(IVec3, &'static str)> = match plan {
            "course" => course(cx.v, at, a.seed),
            "wall" => wall(at + IVec3::new(0, 0, -3), 7, 3).into_iter().map(|p| (p, "")).collect(),
            "tower" => tower(at + IVec3::new(2, 0, 0), 8).into_iter().map(|p| (p, "")).collect(),
            _ => house(at).into_iter().map(|p| (p, "")).collect(),
        };
        if cells.is_empty() {
            return Status::Failed(format!("nothing to build for {plan} here"));
        }
        a.cells = cells.iter().map(|(p, _)| *p).collect();
        a.cell_names = cells.iter().filter(|(_, n)| !n.is_empty()).map(|(p, n)| (*p, n.to_string())).collect::<HashMap<_, _>>();
        a.give = if plan == "course" { vec!["Planks", "Spike trap", "Crumble block"] } else { vec!["Stone bricks", "Cobblestone", "Planks", "Glass", "Red wool", "Orange wool", "Yellow wool"] };
        a.g.phase = 1;
        info!("autoplay[{}]: building a {plan} of {} blocks", a.name, a.cells.len());
        return Status::Running;
    }
    if a.since > 200.0 {
        return Status::Failed("ran out of time building".into());
    }
    if build_cells(a, cx, c, dt) {
        // done: stand and look at it
        c.look.x = 0.01;
        return Status::Done;
    }
    Status::Running
}

/// The blocks put down: the hotbar slot named for the cell, when it has one.
fn build_cells(a: &mut Auto, cx: &Ctx, c: &mut Controls, dt: f32) -> bool {
    if let Some(first) = a.cells.first() {
        if let Some(name) = a.cell_names.get(first) {
            if let Some(s) = slot_named(cx.me, &name.to_ascii_lowercase()) {
                let done = super::skills::build(a, cx, c, dt);
                c.hotbar_slot = Some(s);
                return done;
            }
        }
    }
    super::skills::build(a, cx, c, dt)
}

/// Runs down the lane to its goal plate.
pub fn race(a: &mut Auto, cx: &Ctx, c: &mut Controls, dt: f32) -> Status {
    let me = cx.me;
    let here = cell(me.pos);
    let under = nav::name(cx.v, here - IVec3::Y);
    if under == "Goal plate" {
        return Status::Done;
    }
    if a.since > 100.0 {
        return Status::Failed("didn't reach the goal plate".into());
    }
    // the plate in this lane: the nearest straight ahead (the lane is nine wide)
    let plates = sense::find_blocks(cx.v, here, 40, (-3, 3), |n| n == "Goal plate");
    let Some(plate) = plates.into_iter().filter(|p| (p.x - here.x).abs() <= 5).min_by_key(|p| ((p.x - here.x).abs(), (p.z - here.z).abs())) else {
        return if a.since > 15.0 { Status::Failed("no goal plate in sight".into()) } else { Status::Running };
    };
    match go_to(a, cx, c, centre(plate + IVec3::Y), 0.6, dt) {
        Status::Failed(w) => Status::Failed(w),
        Status::Done => Status::Done,
        Status::Running => Status::Running,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    #[test]
    fn a_course_leaves_a_way_through() {
        let mut v = crate::tests::world();
        let (stone, grass) = (blocks::by_name("Smooth stone").unwrap(), blocks::by_name("Grass").unwrap());
        // a lane like Trapsmith's: three rows of start pad, then thirty of grass, up y 100
        for z in -520..=-500 {
            for x in 190..=198 {
                v.set(IVec3::new(x, 99, z), if z > -503 { stone } else { grass });
            }
        }
        let start = IVec3::new(194, 100, -500);
        let cells = course(&v, start, 1);
        assert!(!cells.is_empty(), "rows of grass were found");
        // a wall, spikes and crumbles, each with a gap or a way round
        let wall_z = cells.iter().find(|(_, n)| *n == "Planks").unwrap().0.z;
        let in_wall: Vec<_> = cells.iter().filter(|(p, n)| p.z == wall_z && *n == "Planks" && p.y == 100).collect();
        assert_eq!(in_wall.len(), 8, "nine across, with a gap");
        assert!(!in_wall.iter().any(|(p, _)| p.x == start.x - 3), "the gap is on the side the seed says");
        assert!(cells.iter().any(|(_, n)| *n == "Spike trap") && cells.iter().any(|(_, n)| *n == "Crumble block"));
        // south first, so the builder works away from where they stand
        assert!(cells.windows(2).all(|w| w[0].0.z >= w[1].0.z));
        // and no lane means no course
        assert!(course(&v, IVec3::new(300, 100, -400), 0).is_empty());
    }
}
