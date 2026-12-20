//! Wrangle Wars: rope an animal, lead it to the team's own pen and throw it in.

use bevy::prelude::*;

use super::exec::go_to;
use super::sense;
use super::skills::*;
use super::{Auto, Ctx, Status};
use crate::input::Controls;

/// The pen the team's own: the floor of wool nearest where this player started.
fn own_pen(a: &mut Auto, cx: &Ctx) -> Option<(Vec3, IVec3, IVec3)> {
    if a.map.pen.is_some() {
        return a.map.pen;
    }
    let here = cell(a.spawn);
    let mut best: Option<(Vec3, IVec3, IVec3)> = None;
    for wool in ["Red wool", "Blue wool"] {
        let cells = sense::find_blocks(cx.v, here, 45, (-4, 3), |n| n == wool);
        if let Some((mid, lo, hi)) = sense::extent(&sense::biggest_group(&cells)) {
            if best.is_none_or(|(m, ..)| mid.distance(a.spawn) < m.distance(a.spawn)) {
                best = Some((mid, lo, hi));
            }
        }
    }
    a.map.pen = best;
    best
}

fn in_pen(p: Vec3, lo: IVec3, hi: IVec3) -> bool {
    p.x >= lo.x as f32 - 0.5 && p.x <= hi.x as f32 + 1.5 && p.z >= lo.z as f32 - 0.5 && p.z <= hi.z as f32 + 1.5
}

pub fn run(a: &mut Auto, cx: &Ctx, c: &mut Controls, count: Option<u32>, dt: f32) -> Status {
    let me = cx.me;
    let Some((mid, lo, hi)) = own_pen(a, cx) else {
        return if a.since > 20.0 { Status::Failed("no pen of wool in sight".into()) } else { Status::Running };
    };
    if count.is_some_and(|n| a.g.uses >= n) {
        return Status::Done;
    }
    let Some(lasso) = slot_named(me, "lasso") else {
        // a round's gear arrives a moment after its start
        return if a.since < 30.0 { Status::Running } else { Status::Failed("no lasso in the hotbar".into()) };
    };
    c.hotbar_slot = Some(lasso);
    match a.g.phase {
        // looking for an animal outside the pen, and roping it
        0 => {
            let mut animals: Vec<_> = sense::bodies(cx.herd, me.pos, "wrangle").into_iter().chain(sense::bodies(cx.herd, me.pos, "golden alpaca")).filter(|b| !in_pen(b.pos, lo, hi) && b.pos.y < mid.y + 4.0).collect();
            // a golden one is worth three
            animals.sort_by(|x, y| {
                let score = |b: &crate::creatures::Body| b.pos.distance(me.pos) - if b.kind.to_ascii_lowercase().contains("golden") { 15.0 } else { 0.0 };
                score(x).total_cmp(&score(y))
            });
            let Some(b) = animals.first() else {
                // none in sight (they're only known from near): wander the meadow about the pen to find some
                if a.status_t > 9.9 {
                    info!("autoplay[{}]: no animal outside the pen in sight", a.name);
                }
                let leg = (a.since / 8.0) as u32;
                let ang = (leg as f32 + (a.seed % 7) as f32) * 2.4;
                let to = mid + Vec3::new(ang.cos(), 0.0, ang.sin()) * (10.0 + (leg % 4) as f32 * 8.0);
                if flat(me.pos, to) > 2.5 {
                    if let Status::Failed(w) = go_to(a, cx, c, to, 2.0, dt) {
                        return Status::Failed(w);
                    }
                } else {
                    c.look.x = 0.02;
                }
                return Status::Running;
            };
            let (id, at) = (b.id, b.pos);
            if flat(me.pos, at) > 4.2 {
                if let Status::Failed(w) = go_to(a, cx, c, at, 3.4, dt) {
                    return Status::Failed(w);
                }
                return Status::Running;
            }
            let ready = face(me, c, at + Vec3::Y * 0.5, dt);
            if ready && me.aim_body == Some(id) && a.interacted > 0.9 {
                a.interacted = 0.0;
                c.interact = true;
                a.g.body = Some(id);
                a.g.phase = 1;
                info!("autoplay[{}]: roping {} {id} at {:.0}", a.name, b.kind, at);
                a.g.t0 = a.since;
            }
            Status::Running
        }
        // leading it home
        1 => {
            let Some(id) = a.g.body else {
                a.g.phase = 0;
                return Status::Running;
            };
            let Some(b) = cx.herd.bodies.get(&id) else {
                a.g.phase = 0;
                return Status::Running;
            };
            // it follows at heels; one that's far behind got away (or was never roped)
            if b.pos.distance(me.pos) > 7.0 {
                a.g.lost += dt;
                if a.g.lost > 2.5 {
                    info!("autoplay[{}]: lost the animal", a.name);
                    a.g.lost = 0.0;
                    a.g.phase = 0;
                }
            } else {
                a.g.lost = 0.0;
            }
            if a.since - a.g.t0 > 40.0 {
                a.g.phase = 0;
                return Status::Running;
            }
            let inside = flat(me.pos, mid) < 2.5;
            if !inside {
                if let Status::Failed(w) = go_to(a, cx, c, mid, 2.0, dt) {
                    a.g.phase = 0;
                    return Status::Failed(w);
                }
                return Status::Running;
            }
            // in the pen: throw it further in, away from the gate
            let way = (mid - me.pos).normalize_or_zero();
            let deeper = me.pos + (if way == Vec3::ZERO { Vec3::X } else { way }) * 4.0;
            let ready = face(me, c, Vec3::new(deeper.x, me.eye().y, deeper.z), dt);
            if ready && a.interacted > 0.9 {
                a.interacted = 0.0;
                c.interact = true;
                a.g.uses += 1;
                info!("autoplay[{}]: threw one into the pen ({} so far)", a.name, a.g.uses);
                a.g.phase = 2;
                a.g.t0 = a.since;
            }
            Status::Running
        }
        // let it land, then the next
        _ => {
            if a.since - a.g.t0 > 1.2 {
                a.g.body = None;
                a.g.phase = 0;
            }
            Status::Running
        }
    }
}
