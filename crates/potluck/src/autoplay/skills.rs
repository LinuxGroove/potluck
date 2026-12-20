//! The things a player's hands and feet do, one frame at a time, by feeding
//! the same `Controls` a person would: turning, walking a route, bridging
//! with blocks, putting blocks down against what's there, digging.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::nav::{self, Leg};
use super::{Auto, Ctx};
use crate::blocks;
use crate::input::Controls;
use crate::items;
use crate::player::Me;

pub fn wrap(a: f32) -> f32 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    }
    if a < -PI {
        a += TAU;
    }
    a
}

pub fn yaw_for(dir: Vec3) -> f32 {
    (-dir.x).atan2(-dir.z)
}

pub fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec2::new(a.x - b.x, a.z - b.z).length()
}

/// Turns toward a point; true once it's near enough.
pub fn face(me: &Me, c: &mut Controls, at: Vec3, dt: f32) -> bool {
    let d = at - me.eye();
    let want_yaw = yaw_for(Vec3::new(d.x, 0.0, d.z));
    let flat = (d.x * d.x + d.z * d.z).sqrt().max(0.001);
    let want_pitch = d.y.atan2(flat).clamp(-1.5, 1.5);
    turn(me, c, want_yaw, want_pitch, dt)
}

pub fn turn(me: &Me, c: &mut Controls, want_yaw: f32, want_pitch: f32, dt: f32) -> bool {
    let dy = wrap(want_yaw - me.yaw);
    let dp = want_pitch - me.pitch;
    let step = 9.0 * dt;
    c.look.x = -dy.clamp(-step, step);
    c.look.y = -dp.clamp(-step, step);
    dy.abs() < 0.06 && dp.abs() < 0.08
}

pub fn cell(p: Vec3) -> IVec3 {
    IVec3::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
}

pub fn centre(p: IVec3) -> Vec3 {
    p.as_vec3() + Vec3::new(0.5, 0.0, 0.5)
}

/// The hotbar slot with something placeable (and counted), if any.
pub fn block_slot(me: &Me) -> Option<usize> {
    (0..items::HOTBAR).find(|&i| {
        let s = me.pockets.0[i];
        !s.empty() && s.thing < items::FIRST_ITEM && !items::name(s.thing).to_ascii_lowercase().contains("bed")
    })
}

pub fn slot_named(me: &Me, word: &str) -> Option<usize> {
    (0..items::HOTBAR).find(|&i| {
        let s = me.pockets.0[i];
        !s.empty() && items::name(s.thing).to_ascii_lowercase().contains(word)
    })
}

/// How many of a thing (by name) the pockets hold, anywhere in them.
pub fn have(me: &Me, word: &str) -> u32 {
    let word = word.to_ascii_lowercase();
    me.pockets.0.iter().filter(|s| !s.empty() && items::name(s.thing).to_ascii_lowercase().contains(&word)).map(|s| s.count).sum()
}

/// The cell a player's feet are in.
pub fn standing(me: &Me) -> IVec3 {
    cell(me.pos + Vec3::Y * 0.05)
}

/// What a walk along a route comes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Walk {
    Moving,
    /// The whole way was walked.
    Arrived,
    /// The route ended short of the goal (a gap, the end of the island): the
    /// rest is bridging, if there are blocks.
    Stranded,
}

/// Walks toward `to` along a route found over the blocks, planned again every
/// moment and whenever it's wandered off.
pub fn walk(a: &mut Auto, cx: &Ctx, c: &mut Controls, to: Vec3, within: f32, dt: f32) -> Walk {
    let me = cx.me;
    a.route_age += dt;
    let off = a.route.get(a.route_at).is_some_and(|l| flat(me.pos, centre(l.cell)) > 3.5);
    if a.route_age > 1.5 || off || a.route_to.distance(to) > 0.5 {
        let p = nav::find(cx.v, standing(me), cell(to), within, 48);
        a.route = p.legs;
        a.route_at = 0;
        a.route_age = 0.0;
        a.route_arrived = p.arrived;
        a.route_to = to;
    }
    // past the legs already reached
    while let Some(Leg { cell: next, .. }) = a.route.get(a.route_at).copied() {
        if flat(me.pos, centre(next)) < 0.45 && (me.pos.y - next.y as f32).abs() < 1.3 {
            a.route_at += 1;
        } else {
            break;
        }
    }
    let Some(Leg { cell: next, jump }) = a.route.get(a.route_at).copied() else {
        return if a.route_arrived || flat(me.pos, to) <= within { Walk::Arrived } else { Walk::Stranded };
    };
    let target = centre(next);
    let d = target - me.pos;
    let aligned = turn(me, c, yaw_for(Vec3::new(d.x, 0.0, d.z)), 0.0, dt) || wrap(yaw_for(Vec3::new(d.x, 0.0, d.z)) - me.yaw).abs() < 0.5;
    if aligned {
        c.mv = Vec2::new(0.0, 1.0);
        let near = flat(me.pos, target);
        if jump && me.on_ground && (near < 1.7 || next.y as f32 > me.pos.y + 0.2 && near < 2.2) {
            c.jump = true;
            c.jump_pressed = true;
            c.sprint = near > 1.0;
        }
        // stepping up onto a block it's walked into
        if me.on_ground && next.y as f32 > me.pos.y + 0.4 && near < 1.2 {
            c.jump = true;
            c.jump_pressed = true;
        }
    }
    Walk::Moving
}

/// Walks toward a point, turning first, jumping up a step, and stopping at a
/// drop (the plain way, with no route: for when the blocks aren't known).
pub fn go_ahead(me: &Me, c: &mut Controls, v: &crate::world::Voxels, to: &Vec3, dt: f32) {
    let d = Vec3::new(to.x - me.pos.x, 0.0, to.z - me.pos.z);
    if d.length() < 0.3 {
        return;
    }
    let want = yaw_for(d);
    let ok = turn(me, c, want, 0.0, dt);
    if !ok && wrap(want - me.yaw).abs() > 0.5 {
        return;
    }
    let dir = d.normalize();
    let ahead = cell(me.pos + dir * 0.9);
    let feet = cell(me.pos).y;
    // a drop ahead: stay put
    let floor_ahead = (1..=3).any(|k| nav::solid(v, IVec3::new(ahead.x, feet - k, ahead.z)));
    if !floor_ahead && me.on_ground {
        return;
    }
    if nav::solid(v, IVec3::new(ahead.x, feet, ahead.z)) && me.on_ground {
        c.jump = true;
        c.jump_pressed = true;
    }
    c.mv = Vec2::new(0.0, 1.0);
}

/// Bridges backward along one axis: facing away from where it goes, drifting
/// back a little past the edge of the block it stands on, and putting the
/// next block against that block's side. True once within `within` of `to`.
pub fn bridge(a: &mut Auto, cx: &Ctx, c: &mut Controls, to: &Vec3, within: f32, dt: f32) -> bool {
    let (me, v) = (cx.me, cx.v);
    let d = Vec3::new(to.x - me.pos.x, 0.0, to.z - me.pos.z);
    if d.length() <= within {
        return true;
    }
    let Some(slot) = block_slot(me) else { return true };
    c.hotbar_slot = Some(slot);
    // the axis to go along: the longer way still to go, kept until it's done
    if a.axis == IVec3::ZERO || (a.axis.x != 0 && d.x.abs() < 1.5) || (a.axis.z != 0 && d.z.abs() < 1.5) {
        a.axis = if d.x.abs() >= d.z.abs() { IVec3::new(d.x.signum() as i32, 0, 0) } else { IVec3::new(0, 0, d.z.signum() as i32) };
    }
    let axis = a.axis;
    let fax = Vec3::new(axis.x as f32, 0.0, axis.z as f32);
    // the block we're held up by: under the middle of us, or the one before
    let mut s = cell(me.pos) - IVec3::Y;
    if !nav::solid(v, s) {
        s -= axis;
    }
    let f = s + axis;
    // face away from where we're going, with the view on the side of the support block
    let want_yaw = yaw_for(-fax);
    // the point on the support's front face to aim at
    let face_centre = Vec3::new(s.x as f32 + 0.5, s.y as f32 + 0.5, s.z as f32 + 0.5) + fax * 0.5;
    let dd = face_centre - me.eye();
    let want_pitch = dd.y.atan2(Vec3::new(dd.x, 0.0, dd.z).length().max(0.05)).clamp(-1.5, 1.5);
    let aimed = turn(me, c, want_yaw, want_pitch, dt);
    // how far past the support's edge the middle of us is, along the way
    let edge = if axis.x != 0 { (s.x as f32 + 0.5) + 0.5 * axis.x as f32 } else { (s.z as f32 + 0.5) + 0.5 * axis.z as f32 };
    let at = if axis.x != 0 { me.pos.x } else { me.pos.z };
    let over = (at - edge) * (axis.x + axis.z) as f32;
    let air = !nav::solid(v, f);
    c.crouch = true;
    // keep to the middle of the column, whichever way round we face
    let lat = if axis.x != 0 { (s.z as f32 + 0.5) - me.pos.z } else { (s.x as f32 + 0.5) - me.pos.x };
    let lateral = if axis.x != 0 { Vec3::new(0.0, 0.0, lat) } else { Vec3::new(lat, 0.0, 0.0) };
    let drift = |along: f32| {
        let w = fax * along + lateral * 3.0;
        let (sy, cy) = me.yaw.sin_cos();
        Vec2::new(w.x * cy - w.z * sy, w.x * -sy + w.z * -cy).clamp_length_max(1.0)
    };
    if air {
        c.mv = if over < 0.22 { drift(1.0) } else { drift(0.0) };
        // put the block down when the crosshair is on the support's front face
        let on_face = me.target.is_some_and(|h| h.block == s && h.normal == axis);
        if aimed && on_face && a.placed > 0.12 && over > 0.05 {
            c.place_pressed = true;
            a.placed = 0.0;
        }
    } else {
        c.mv = drift(1.0);
    }
    false
}

/// Puts the cells in `a.cells` down one by one against what's already there
/// (below first, then a side). True when none are left.
pub fn build(a: &mut Auto, cx: &Ctx, c: &mut Controls, dt: f32) -> bool {
    let (me, v) = (cx.me, cx.v);
    // a different block per layer, from the blocks in the hotbar
    let layer = a.cells.first().map(|p| p.y).unwrap_or(0);
    let ready: Vec<usize> = (0..items::HOTBAR).filter(|&i| !me.pockets.0[i].empty() && me.pockets.0[i].thing < items::FIRST_ITEM).collect();
    if let Some(s) = ready.get((layer.rem_euclid(7)) as usize % ready.len().max(1)) {
        c.hotbar_slot = Some(*s);
    }
    while let Some(first) = a.cells.first().copied() {
        if nav::solid(v, first) {
            a.cells.remove(0);
        } else {
            break;
        }
    }
    let Some(target) = a.cells.first().copied() else {
        return true;
    };
    let mut best: Option<(IVec3, IVec3)> = None;
    for f in [IVec3::NEG_Y, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        let n = target + f;
        if nav::solid(v, n) {
            best = Some((n, -f));
            break;
        }
    }
    let Some((neighbour, normal)) = best else {
        // nothing to hold it yet: skip to the next
        a.cells.remove(0);
        return false;
    };
    let aim = neighbour.as_vec3() + Vec3::splat(0.5) + normal.as_vec3() * 0.5;
    // too far to reach, or standing where it goes: step to a spot within reach
    let to_cell = flat(me.pos, centre(target));
    if to_cell < 0.9 && (me.pos.y - target.y as f32).abs() < 1.9 {
        c.mv = Vec2::new(0.0, -1.0);
    } else if me.eye().distance(aim) > 4.4 {
        let _ = walk_near(a, cx, c, centre(target), 3.0, dt);
        return false;
    }
    let aimed = face(me, c, aim, dt);
    let on_face = me.target.is_some_and(|h| h.block == neighbour && h.normal == normal);
    if aimed && on_face && a.placed > 0.22 {
        c.place_pressed = true;
        a.placed = 0.0;
    } else if aimed && !on_face && a.placed > 1.5 {
        // can't be placed from here: give it up
        a.cells.remove(0);
        a.placed = 0.0;
    }
    false
}

/// A walk to within `within` of a point, by a route when there is one and
/// plainly when the blocks there aren't known.
pub fn walk_near(a: &mut Auto, cx: &Ctx, c: &mut Controls, to: Vec3, within: f32, dt: f32) -> Walk {
    if flat(cx.me.pos, to) <= within {
        return Walk::Arrived;
    }
    match walk(a, cx, c, to, within, dt) {
        Walk::Stranded if blocks::is_solid(cx.v.get(cell(to).x, cell(to).y - 1, cell(to).z)) => {
            go_ahead(cx.me, c, cx.v, &to, dt);
            Walk::Moving
        }
        w => w,
    }
}

/// A small house to build round `centre` (the cell the builder stands in):
/// walls a layer at a time, then the roof.
pub fn house(centre: IVec3) -> Vec<IVec3> {
    let mut out = vec![];
    for layer in 0..3 {
        for x in -2i32..=2 {
            for z in -2i32..=2 {
                if x.abs() == 2 || z.abs() == 2 {
                    // a gap in the front for a door on the first two layers
                    if z == 2 && x == 0 && layer < 2 {
                        continue;
                    }
                    out.push(centre + IVec3::new(x, layer, z));
                }
            }
        }
    }
    for x in -2i32..=2 {
        for z in -2i32..=2 {
            out.push(centre + IVec3::new(x, 3, z));
        }
    }
    out
}

/// A wall across the way ahead, `width` wide and `height` high.
pub fn wall(from: IVec3, width: i32, height: i32) -> Vec<IVec3> {
    let mut out = vec![];
    for y in 0..height {
        for x in -(width / 2)..=(width / 2) {
            out.push(from + IVec3::new(x, y, 0));
        }
    }
    out
}

/// A pillar of blocks up from a cell.
pub fn tower(from: IVec3, height: i32) -> Vec<IVec3> {
    (0..height).map(|y| from + IVec3::Y * y).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn houses_have_a_door_and_a_roof() {
        let h = house(IVec3::ZERO);
        assert!(!h.contains(&IVec3::new(0, 0, 2)) && !h.contains(&IVec3::new(0, 1, 2)), "a doorway");
        assert!(h.contains(&IVec3::new(0, 2, 2)), "over the door");
        assert!(h.contains(&IVec3::new(0, 3, 0)), "a roof over the middle");
        // a layer is put down before the one above it
        assert!(h.windows(2).all(|w| w[0].y <= w[1].y));
    }

    #[test]
    fn walls_and_towers() {
        assert_eq!(wall(IVec3::ZERO, 4, 2).len(), 10);
        assert_eq!(tower(IVec3::new(1, 5, 1), 3).last(), Some(&IVec3::new(1, 7, 1)));
    }

    #[test]
    fn angles_wrap() {
        assert!((wrap(3.0 * PI) - PI).abs() < 1e-4 || (wrap(3.0 * PI) + PI).abs() < 1e-4);
        assert!(wrap(0.1).abs() - 0.1 < 1e-6);
    }
}
