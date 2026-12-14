//! A felled tree falling: the logs of a trunk (and its branches) leave the
//! world as blocks and topple together as one thing about the stump,
//! slowly at first and faster as it goes, until some of it meets the ground.
//! Then each log becomes a block again where it lies, so there are logs to
//! break and gather, and anyone it fell on was hurt, once.
//!
//! The host makes a trunk (`Trunks::fell`, from a creation's `world.fell`),
//! steps it and settles it; every other game gets it as `Msg::Trunk`, falls
//! its own copy by the same rules (the fall depends only on the world and
//! the clock's steps) and drops it on `Msg::TrunkDown`.

use bevy::prelude::*;

use crate::blocks::{self, BlockId};
use crate::world::Voxels;

/// The most logs one tree brings down.
pub const MOST: usize = 120;
/// The most blocks (logs and leaves) one tree brings down.
pub const MOST_CELLS: usize = 420;
/// How many trunks fall at once.
pub const MOST_TRUNKS: usize = 16;

const GRAVITY: f32 = 15.0;
const FIRST_TURN: f32 = 0.12;
/// A body's reach round a log that hurts a player under it, across and up.
const HURTS_ACROSS: f32 = 0.95;
const HURTS_UP: f32 = 1.2;

/// One falling tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Trunk {
    pub id: u32,
    /// Where it turns: the middle of the stump's top.
    pub pivot: Vec3,
    /// Which way it falls, along the ground (a unit vector).
    pub dir: Vec3,
    /// Each log: where it stood from the pivot, and what it is.
    pub cells: Vec<(IVec3, BlockId)>,
    /// How far over it has gone (0 upright, a quarter turn lying flat) and how fast.
    pub angle: f32,
    pub turn: f32,
    /// How much a log landing on someone hurts.
    pub hurt: f32,
    hit: Vec<u32>,
}

impl Trunk {
    pub fn new(id: u32, pivot: Vec3, dir: Vec3, cells: Vec<(IVec3, BlockId)>, hurt: f32) -> Self {
        Self { id, pivot, dir, cells, angle: 0.0, turn: FIRST_TURN, hurt, hit: vec![] }
    }

    /// The turn so far, as the rotation of the whole trunk.
    pub fn rotation(&self) -> Quat {
        let axis = Vec3::Y.cross(self.dir).normalize_or_zero();
        if axis == Vec3::ZERO {
            Quat::IDENTITY
        } else {
            Quat::from_axis_angle(axis, self.angle)
        }
    }

    /// How long it is, from the pivot to its far end.
    fn length(&self) -> f32 {
        self.cells.iter().map(|(c, _)| c.as_vec3().length()).fold(1.0, f32::max)
    }

    /// Where a log's middle is now.
    pub fn centre(&self, rel: IVec3) -> Vec3 {
        self.pivot + self.rotation() * rel.as_vec3()
    }

    /// Whether any log is in something it can't pass through. Leaves and
    /// plants give way as it comes down.
    fn blocked(&self, voxels: &Voxels) -> bool {
        let q = self.rotation();
        self.cells.iter().any(|(rel, _)| {
            let p = self.pivot + q * rel.as_vec3();
            let id = voxels.at(p.floor().as_ivec3());
            id != blocks::AIR && blocks::is_solid(id) && !blocks::is_leaves(id)
        })
    }

    /// Falls on `dt` seconds. True once it has come to rest.
    pub fn step(&mut self, voxels: &Voxels, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        let k = 1.5 * GRAVITY / self.length().max(3.0);
        self.turn += k * self.angle.sin().max(0.1) * dt;
        let before = self.angle;
        self.angle = (self.angle + self.turn * dt).min(std::f32::consts::FRAC_PI_2);
        if self.angle >= std::f32::consts::FRAC_PI_2 {
            return true;
        }
        // met something: back to where it was clear, and that's where it lies
        if self.angle > 0.2 && self.blocked(voxels) {
            self.angle = before;
            return true;
        }
        false
    }

    /// The players a log has fallen on since the last call, by where they
    /// stand (feet): each only once.
    pub fn hurts(&mut self, players: &[(u32, Vec3)]) -> Vec<u32> {
        if self.angle < 0.15 || self.hurt <= 0.0 {
            return vec![];
        }
        let q = self.rotation();
        let mut out = vec![];
        for (pid, at) in players {
            if self.hit.contains(pid) {
                continue;
            }
            let under = self.cells.iter().any(|(rel, _)| {
                let c = self.pivot + q * rel.as_vec3();
                let d = c - (*at + Vec3::Y * 0.9);
                Vec2::new(d.x, d.z).length() < HURTS_ACROSS && d.y.abs() < HURTS_UP
            });
            if under {
                self.hit.push(*pid);
                out.push(*pid);
            }
        }
        out
    }

    /// Where each log lies when it's down: a block in its own place if that
    /// is open (or leaves), dropped to the ground below it, and the ones
    /// that have nowhere to lie (their things, to be dropped as loot).
    pub fn settle(&self, voxels: &Voxels) -> (Vec<(IVec3, BlockId)>, Vec<BlockId>) {
        let q = self.rotation();
        let mut put: Vec<(IVec3, BlockId)> = vec![];
        let mut left = vec![];
        let free = |at: IVec3, put: &[(IVec3, BlockId)]| {
            let id = voxels.at(at);
            (id == blocks::AIR || blocks::is_leaves(id) || blocks::shape(id) == blocks::Shape::Cross) && !put.iter().any(|(p, _)| *p == at)
        };
        // nearest the stump first, so what lies on the ground goes down first
        let mut order: Vec<&(IVec3, BlockId)> = self.cells.iter().collect();
        order.sort_by(|a, b| a.0.as_vec3().length().total_cmp(&b.0.as_vec3().length()));
        for (rel, id) in order {
            // leaves come down with the tree and don't lie: they're gone
            if blocks::is_leaves(*id) {
                continue;
            }
            let mut at = (self.pivot + q * rel.as_vec3()).floor().as_ivec3();
            let mut n = 0;
            while free(at, &put) && n < 12 && !blocks::is_solid(voxels.at(at - IVec3::Y)) {
                at.y -= 1;
                n += 1;
            }
            let mut up = 0;
            while !free(at, &put) && up < 3 {
                at.y += 1;
                up += 1;
            }
            if free(at, &put) {
                put.push((at, *id));
            } else {
                left.push(*id);
            }
        }
        (put, left)
    }
}

/// The trunks falling in this game. Only the host decides what's falling
/// (`next` and `news` are the host's).
#[derive(Default)]
pub struct Trunks {
    pub list: Vec<Trunk>,
    next: u32,
    pub news: Vec<News>,
    pub hosted: bool,
}

/// What the host tells every game about falling trees.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Fell(Trunk),
    Down(u32),
}

impl Trunks {
    /// Starts a tree falling (host): the stump's top `pivot`, the way it goes
    /// and its logs by where they stood.
    pub fn fell(&mut self, pivot: Vec3, dir: Vec3, cells: Vec<(IVec3, BlockId)>, hurt: f32) -> bool {
        let dir = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
        if cells.is_empty() || dir == Vec3::ZERO || !pivot.is_finite() || self.list.len() >= MOST_TRUNKS {
            return false;
        }
        self.next = self.next.wrapping_add(1);
        let t = Trunk::new(self.next, pivot, dir, cells.into_iter().take(MOST_CELLS).collect(), hurt);
        self.news.push(News::Fell(t.clone()));
        self.list.push(t);
        true
    }

    /// A trunk the host told this game of.
    pub fn add(&mut self, t: Trunk) {
        if self.list.len() < MOST_TRUNKS * 2 {
            self.list.retain(|o| o.id != t.id);
            self.list.push(t);
        }
    }

    pub fn gone(&mut self, id: u32) {
        self.list.retain(|t| t.id != id);
    }

    /// Falls every trunk (host): returns who a log fell on, with how hard,
    /// and the logs that came to rest, as blocks to put down and things to
    /// drop (and where).
    pub fn step_host(&mut self, voxels: &mut Voxels, players: &[(u32, Vec3)], dt: f32) -> Landed {
        let mut out = Landed::default();
        let mut news = vec![];
        self.list.retain_mut(|t| {
            let down = t.step(voxels, dt);
            for pid in t.hurts(players) {
                out.hurt.push((pid, t.hurt));
            }
            if !down {
                return true;
            }
            let (put, left) = t.settle(voxels);
            for (at, id) in put {
                voxels.place(at, id);
                out.lying.push(at);
            }
            for id in left {
                out.loose.push((id, t.centre(IVec3::ZERO)));
            }
            news.push(News::Down(t.id));
            false
        });
        self.news.extend(news);
        out
    }

    /// Falls the copies a guest keeps; they go when the host says so, or
    /// lie flat and wait a moment if it's late.
    pub fn step_copy(&mut self, voxels: &Voxels, dt: f32) {
        for t in &mut self.list {
            t.step(voxels, dt);
        }
    }
}

/// What came of trunks falling.
#[derive(Default)]
pub struct Landed {
    /// Players a log fell on, and how much it takes.
    pub hurt: Vec<(u32, f32)>,
    /// Logs with nowhere to lie, and where to drop them.
    pub loose: Vec<(BlockId, Vec3)>,
    /// Where logs came to lie.
    pub lying: Vec<IVec3>,
}

#[derive(Component)]
pub struct TrunkView {
    id: u32,
}

/// Draws the falling trunks, each log as the block it is.
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    voxels: Res<Voxels>,
    mut shots: ResMut<crate::shots::Shots>,
    mut views: Query<(Entity, &TrunkView, &mut Transform)>,
    mut making: crate::held::Making,
) {
    if !shots.trunks.hosted {
        shots.trunks.step_copy(&voxels, time.delta_secs());
    }
    let mut seen = std::collections::HashSet::new();
    for (e, v, mut t) in &mut views {
        match shots.trunks.list.iter().find(|k| k.id == v.id) {
            Some(k) => {
                seen.insert(k.id);
                t.translation = k.pivot;
                t.rotation = k.rotation();
            }
            None => commands.entity(e).despawn(),
        }
    }
    for k in &shots.trunks.list {
        if seen.contains(&k.id) {
            continue;
        }
        let root = commands.spawn((TrunkView { id: k.id }, Transform::from_translation(k.pivot).with_rotation(k.rotation()), Visibility::Visible)).id();
        for (rel, id) in &k.cells {
            let Some(look) = making.look(*id) else { continue };
            let log = commands.spawn((Transform::from_translation(rel.as_vec3()), Visibility::Inherited, ChildOf(root))).id();
            crate::held::draw(&mut commands, log, &look, false);
        }
    }
}
