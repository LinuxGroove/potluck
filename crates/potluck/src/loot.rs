//! Things lying on the ground: what a broken block gave, and what a player
//! tossed. The host makes each one (`Loot::drop`), picks it up for whoever
//! walks over it (`Loot::pick_up`) and tells every game (`Msg::Loose`,
//! `Msg::LooseCount`, `Msg::LooseGone`); every game falls and rests its own
//! copy the same way, and draws it (`draw`). A thing tumbles as it flies,
//! turning by how hard and which way it was thrown or broken out, bounces
//! a little on landing, and then comes to rest and stops turning. The turn
//! is worked out from the thing's id and speed, so every game's copy turns
//! alike and nothing about it is sent.

use bevy::prelude::*;

use crate::items::Thing;
use crate::world::Voxels;

/// The most things lying about at once; past it the oldest go.
pub const MOST: usize = 256;

/// How long a thing lies there, in seconds.
pub const LIFE: f32 = 300.0;

/// How near a player has to be to pick a thing up, across and up.
pub const REACH: f32 = 1.5;
const REACH_UP: f32 = 2.0;

/// How long after it drops a thing can be picked up: a block's drops
/// at once, a toss a moment later so the thrower doesn't catch it.
pub const BROKEN_WAIT: f32 = 0.25;
pub const TOSS_WAIT: f32 = 1.2;

const GRAVITY: f32 = 22.0;
const HALF: f32 = 0.12;
const HEIGHT: f32 = 0.25;
/// Landing faster than this (blocks a second) bounces.
const BOUNCE_FROM: f32 = 5.0;
/// How fast sliding stops on the ground, a second.
const FRICTION: f32 = 9.0;

/// The little hop a broken block's or a beaten creature's drop makes, out
/// and up, so it tumbles down instead of hanging where it came from. `n`
/// tells drops made together apart.
pub fn pop(at: Vec3, n: usize) -> Vec3 {
    let a = at.x * 12.9898 + at.z * 78.233 + at.y * 37.719 + n as f32 * 2.4;
    Vec3::new(a.cos() * 1.4, 3.2, a.sin() * 1.4)
}

/// One thing on the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Loose {
    pub id: u32,
    pub thing: Thing,
    pub count: u32,
    /// The bottom middle of it.
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    /// Seconds before it can be picked up.
    pub wait: f32,
    /// How it's turned, and how fast it's turning (an axis times radians a
    /// second): drawn only, never sent.
    pub rot: Quat,
    pub spin: Vec3,
    /// It has come to rest on something.
    pub landed: bool,
}

impl Loose {
    /// A thing just let go, tumbling by how it was thrown.
    pub fn fresh(id: u32, thing: Thing, count: u32, pos: Vec3, vel: Vec3, wait: f32) -> Self {
        let h = (id as f32 * 12.9898).sin() * 43758.547;
        let (a, b, c) = (h.fract(), (h * 1.7).fract(), (h * 2.9).fract());
        // flying sideways turns it end over end about the way across; a
        // little of each id's own wobble keeps drops from turning in step
        let across = Vec3::new(vel.z, 0.0, -vel.x);
        let speed = vel.length();
        let axis = (across + Vec3::new(a - 0.5, b - 0.5, c - 0.5) * (1.0 + speed * 0.3)).normalize_or_zero();
        let axis = if axis == Vec3::ZERO { Vec3::Y } else { axis };
        let rate = (3.0 + speed * 1.6).min(14.0);
        Self {
            id,
            thing,
            count,
            pos,
            vel,
            age: 0.0,
            wait,
            rot: Quat::from_euler(EulerRot::YXZ, a * 6.28, (b - 0.5) * 1.2, 0.0),
            spin: axis * rate,
            landed: false,
        }
    }
}

/// What the host tells every game about the ground.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Added(Loose),
    Count(u32, u32),
    Gone(u32),
}

/// The things on the ground in this game. Only the host decides what's
/// there (`next` and `news` are the host's).
#[derive(Default)]
pub struct Loot {
    pub list: Vec<Loose>,
    next: u32,
    pub news: Vec<News>,
    /// This game runs the world (so it steps the list in `host_step`, and
    /// the drawing needn't).
    pub hosted: bool,
}

impl Loot {
    /// Puts something down (host).
    pub fn put(&mut self, thing: Thing, count: u32, pos: Vec3, vel: Vec3, wait: f32) {
        if count == 0 || thing == 0 || !pos.is_finite() || !vel.is_finite() {
            return;
        }
        // on top of its own kind that lies still, it joins it
        let room = crate::items::stack(thing);
        if let Some(l) = self.list.iter_mut().find(|l| {
            l.thing == thing
                && l.vel.length_squared() < 0.01
                && l.pos.distance(pos) < 0.6
                && l.count + count <= room
        }) {
            l.count += count;
            l.age = 0.0;
            self.news.push(News::Count(l.id, l.count));
            return;
        }
        while self.list.len() >= MOST {
            let old = self.list.remove(0);
            self.news.push(News::Gone(old.id));
        }
        self.next = self.next.wrapping_add(1);
        let l = Loose::fresh(self.next, thing, count, pos, vel, wait);
        self.news.push(News::Added(l.clone()));
        self.list.push(l);
    }

    /// A thing the host told this game of.
    pub fn add(&mut self, l: Loose) {
        if self.list.len() < MOST * 2 {
            self.list.retain(|o| o.id != l.id);
            self.list.push(l);
        }
    }

    pub fn set_count(&mut self, id: u32, n: u32) {
        if let Some(l) = self.list.iter_mut().find(|l| l.id == id) {
            l.count = n;
        }
    }

    pub fn gone(&mut self, id: u32) {
        self.list.retain(|l| l.id != id);
    }

    /// Falls and settles everything on `dt` seconds.
    pub fn step(&mut self, voxels: &Voxels, dt: f32) {
        for l in &mut self.list {
            l.age += dt;
            l.wait = (l.wait - dt).max(0.0);
            l.vel.y = (l.vel.y - GRAVITY * dt).max(-40.0);
            let mut pos = l.pos;
            let fell = l.vel.y;
            let hit = crate::player::move_body(voxels, &mut pos, l.vel * dt, HALF, HEIGHT);
            l.pos = pos;
            if hit.y && fell < 0.0 {
                if fell < -BOUNCE_FROM {
                    // hits hard: a small bounce, losing most of its turn
                    l.vel.y = -fell * 0.3;
                    l.vel.x *= 0.7;
                    l.vel.z *= 0.7;
                    l.spin *= 0.6;
                } else {
                    l.vel.y = 0.0;
                    l.landed = true;
                }
            } else if hit.y {
                l.vel.y = 0.0;
            }
            if l.landed {
                let slow = (1.0 - FRICTION * dt).max(0.0);
                l.vel.x *= slow;
                l.vel.z *= slow;
                if l.vel.x.abs() + l.vel.z.abs() < 0.05 {
                    l.vel.x = 0.0;
                    l.vel.z = 0.0;
                }
                // it stops turning and settles flat
                l.spin *= (1.0 - 10.0 * dt).max(0.0);
                let (yaw, _, _) = l.rot.to_euler(EulerRot::YXZ);
                let flat = Quat::from_rotation_y(yaw);
                l.rot = l.rot.slerp(flat, (12.0 * dt).min(1.0));
                if l.spin.length() < 0.05 {
                    l.spin = Vec3::ZERO;
                    if l.rot.angle_between(flat) < 0.02 {
                        l.rot = flat;
                    }
                }
            } else if l.vel.y != 0.0 || !hit.y {
                // in the air it keeps turning
                l.landed = false;
            }
            if l.spin != Vec3::ZERO {
                let w = l.spin.length();
                l.rot = (Quat::from_axis_angle(l.spin / w, w * dt) * l.rot).normalize();
            }
            if hit.x {
                l.vel.x = 0.0;
            }
            if hit.z {
                l.vel.z = 0.0;
            }
        }
    }

    /// The host lets players pick things up and lets old ones go: for each
    /// thing a survival player stands near, `give(player, thing, count)`
    /// says how many they took. Returns where things were picked up.
    pub fn pick_up(
        &mut self,
        players: &[(u32, Vec3)],
        mut give: impl FnMut(u32, Thing, u32) -> u32,
    ) -> Vec<Vec3> {
        let mut at = vec![];
        let mut news = vec![];
        self.list.retain_mut(|l| {
            let gone = l.age > LIFE || l.pos.y < -140.0;
            if gone {
                news.push(News::Gone(l.id));
                return false;
            }
            if l.wait > 0.0 {
                return true;
            }
            let near = players.iter().filter(|(_, p)| {
                let d = l.pos - *p;
                Vec2::new(d.x, d.z).length() <= REACH && d.y > -0.6 && d.y < REACH_UP
            });
            let Some((pid, _)) = near.min_by(|a, b| {
                a.1.distance_squared(l.pos)
                    .total_cmp(&b.1.distance_squared(l.pos))
            }) else {
                return true;
            };
            let took = give(*pid, l.thing, l.count).min(l.count);
            if took == 0 {
                return true;
            }
            at.push(l.pos);
            if took >= l.count {
                news.push(News::Gone(l.id));
                false
            } else {
                l.count -= took;
                news.push(News::Count(l.id, l.count));
                true
            }
        });
        self.news.extend(news);
        at
    }
}

/// What the host tells a guest who has just come: everything on the ground.
pub fn all(loot: &Loot) -> Vec<Loose> {
    loot.list.clone()
}

#[derive(Component)]
pub struct LooseView {
    id: u32,
    thing: Thing,
}

/// Draws what's on the ground, each as it looks in hand but small, and
/// steps it on a game that isn't the host.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    voxels: Res<Voxels>,
    mut shots: ResMut<crate::shots::Shots>,
    mut views: Query<(Entity, &LooseView, &mut Transform)>,
    mut making: crate::held::Making,
) {
    let dt = time.delta_secs().min(0.1);
    if !shots.loot.hosted {
        shots.loot.step(&voxels, dt);
        shots.loot.list.retain(|l| l.age < LIFE + 5.0);
    }
    let list = &shots.loot.list;
    let mut seen = std::collections::HashSet::new();
    for (e, v, mut t) in &mut views {
        match list.iter().find(|l| l.id == v.id && l.thing == v.thing) {
            Some(l) => {
                seen.insert(l.id);
                t.translation = resting(l);
                t.rotation = l.rot;
            }
            None => commands.entity(e).despawn(),
        }
    }
    for l in list {
        if seen.contains(&l.id) {
            continue;
        }
        let Some(look) = making.look(l.thing) else {
            continue;
        };
        let size = if look.cube { 0.28 } else { 0.42 };
        let t = Transform::from_translation(resting(l))
            .with_rotation(l.rot)
            .with_scale(Vec3::splat(size));
        let root = commands
            .spawn((
                LooseView {
                    id: l.id,
                    thing: l.thing,
                },
                t,
                Visibility::Visible,
            ))
            .id();
        crate::held::draw(&mut commands, root, &look, false);
    }
}

/// Where a thing is drawn: a little up from where it lies, so its picture
/// stands clear of the ground.
fn resting(l: &Loose) -> Vec3 {
    l.pos + Vec3::Y * 0.2
}
