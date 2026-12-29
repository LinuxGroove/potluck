//! Creatures: bodies made of boxes that creations define, walking, hopping
//! and being ridden. The host moves them; everyone draws them.

use std::collections::{BTreeMap, HashMap, VecDeque};

use bevy::prelude::*;

use crate::noise::Rng;
use crate::player::{move_body, Me};
use crate::script::KindDef;
use crate::textures::skins::{paint, Skin};
use crate::world::Voxels;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Part {
    pub name: String,
    pub size: Vec3,
    pub at: Vec3,
    pub color: [f32; 3],
    pub leg: bool,
    pub head: bool,
    pub glow: bool,
    /// How much it lights what's round it (world 0.27): 0 not at all, 1 as
    /// much as a lantern.
    #[serde(default, skip_serializing_if = "unlit")]
    pub light: f32,
    /// Burns (world 0.45): drawn flickering, taller and shorter and out of step
    /// with its neighbours, as fire does. It glows too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flame: bool,
    /// Its picture from a Blockbench model (world 0.11), drawn in place of
    /// its colour and skin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<Box<Painted>>,
}

fn unlit(light: &f32) -> bool {
    *light <= 0.0
}

/// Where a part's picture is: a texture of one of its creation's Blockbench
/// models, and the rectangle of it on each face (0 to 1 across the texture;
/// none where the model leaves a face bare). Every game has the creation's
/// files, so only this goes between games, never the picture.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Painted {
    pub file: String,
    pub texture: u32,
    /// East, west, south, north, up, down: (u0, v0, u1, v1), u0 on the
    /// left and v0 at the top as the face is seen from outside.
    pub faces: [Option<[f32; 4]>; 6],
    /// What its colour was changed by, channel by channel (1 as the model
    /// has it), so a part given another colour keeps its picture's detail.
    pub tint: [f32; 3],
    /// Changes with the model's file, so a model saved again is drawn again.
    pub stamp: u32,
}

/// The faces in `Painted::faces`' order, as Blockbench names them.
pub const FACES: [&str; 6] = ["east", "west", "south", "north", "up", "down"];

#[derive(Clone, Debug)]
pub struct Body {
    pub id: u64,
    pub creation: String,
    pub kind: String,
    /// The kind it came as: `count` keeps these up, whatever they've
    /// become since, so a sheared sheep doesn't bring another.
    pub born: String,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    /// Half width, height, half depth.
    pub half: Vec3,
    pub goal: Option<Vec3>,
    pub wander: bool,
    pub wander_in: f32,
    pub home: Vec3,
    pub speed: f32,
    pub rider: Option<u32>,
    pub rideable: bool,
    pub seat: f32,
    /// Floats with no gravity, rising or sinking at `climb` (world 0.9).
    pub flies: bool,
    /// Swims under water with no gravity, and never leaves it (world 0.31).
    pub swims: bool,
    /// Rides the water's surface (a kind's `floats`, world 0.35).
    pub floats: bool,
    /// Walks on land, paddles on the water's top (a kind's `paddles`, world 0.53).
    pub paddles: bool,
    /// Walks on the bottom under water (a kind's `wades`, world 0.53).
    pub wades: bool,
    /// How fast a flier or swimmer wants to rise (or sink, below 0), in
    /// blocks a second.
    pub climb: f32,
    pub says: Option<(String, f32)>,
    /// An attack it's in the middle of showing (`self:animate`, world 0.48).
    pub act: Option<Act>,
    pub on_ground: bool,
    pub face: Option<f32>,
    pub parts: Vec<Part>,
    /// Bumped when the look changes, so views rebuild.
    pub rev: u32,
    pub phase: f32,
    /// Points it goes through in turn (`creature:follow`, world 0.23), with
    /// no gravity, as a cart on rails.
    pub path: VecDeque<Vec3>,
    /// A blow's push along the ground, easing off in a moment (`knock`).
    pub shove: Vec2,
    /// The speed it was told to go along its path, and the speed it's
    /// going, which eases toward it.
    pub path_speed: f32,
    pub along: f32,
    /// Whether a rider steers it (a kind's `steer`, world 0.23).
    pub steer: bool,
    /// Whether doors it walks into open for it (a kind's `doors`, world 0.31).
    pub doors: bool,
    /// The clip its look plays once when it's drawn anew (a kind's `clip`,
    /// world 0.40).
    pub clip: Option<String>,
    /// What this one is hitched to, pulling it along (`creature:hitch`, world 0.49).
    pub hitch: Option<Hitch>,
    /// Where along its facing something hitches to it (its tongue) and where it
    /// hitches something of its own (its harness), from a kind's `hitch`.
    pub hitch_front: Option<f32>,
    pub hitch_back: Option<f32>,
}

/// The line from a follower to what pulls it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hitch {
    pub to: u64,
    /// How much line there is between the two points; none for a rigid hitch.
    pub slack: f32,
    pub rigid: bool,
}

/// Longest chain of hitched creatures, and the farthest apart a hitch holds.
pub const MAX_HITCH_CHAIN: usize = 4;
pub const HITCH_SNAP: f32 = 24.0;
pub const MAX_SLACK: f32 = 4.0;

/// The moves a creature can be told to show (`self:animate`).
pub const ACTS: [&str; 4] = ["dive", "claw", "breathe", "slam"];

/// One showing of a move: which, a count so the same one twice plays twice,
/// how long it lasts and has left, and what it's aimed at.
#[derive(Clone, Debug, PartialEq)]
pub struct Act {
    pub name: String,
    pub n: u32,
    pub secs: f32,
    pub left: f32,
    pub at: Option<Vec3>,
}

impl Act {
    /// A new showing of a move.
    pub fn new(name: &str, secs: f32, at: Option<Vec3>) -> Act {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Act { name: name.into(), n, secs, left: secs, at }
    }
}

impl Body {
    pub fn restyle(&mut self, k: &KindDef) {
        if self.parts != k.parts || self.clip != k.clip {
            self.parts = k.parts.clone();
            self.clip = k.clip.clone();
            self.rev += 1;
        }
        self.half = k.half;
        self.speed = k.speed;
        self.rideable = k.rideable;
        self.seat = k.seat;
        self.flies = k.flies;
        self.swims = k.swims;
        self.floats = k.floats;
        self.paddles = k.paddles;
        self.wades = k.wades;
        self.steer = k.steer;
        self.doors = k.doors;
        self.hitch_front = k.hitch_front;
        self.hitch_back = k.hitch_back;
        if k.hitch_front.is_none() {
            self.hitch = None;
        }
        if !k.home_here {
            self.home = k.home;
        }
        if !k.rideable {
            self.rider = None;
        }
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos())
    }

    /// Where a rider's feet go.
    pub fn saddle(&self) -> Vec3 {
        self.pos + Vec3::Y * (self.seat - 0.55) + self.forward() * 0.1
    }

    /// The box round all of it, in its own space (from its feet, facing -z):
    /// its parts and its collision box, which a long body's head and tail
    /// reach past.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::new(-self.half.x, 0.0, -self.half.z);
        let mut hi = Vec3::new(self.half.x, self.half.y, self.half.z);
        for p in &self.parts {
            lo = lo.min(p.at - p.size / 2.0);
            hi = hi.max(p.at + p.size / 2.0);
        }
        (lo, hi)
    }

    /// The box a hit or a use is aimed at, in its own space: what you see
    /// of it (its parts, or its collision box with none), pulled in a little
    /// at the sides so a body's loose edges don't catch a ray that missed.
    pub fn hit_box(&self) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = if self.parts.is_empty() {
            (Vec3::new(-self.half.x, 0.0, -self.half.z), Vec3::new(self.half.x, self.half.y, self.half.z))
        } else {
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for p in &self.parts {
                lo = lo.min(p.at - p.size / 2.0);
                hi = hi.max(p.at + p.size / 2.0);
            }
            (lo, hi)
        };
        let shrink = Vec3::new(0.12, 0.0, 0.12);
        let mid = (lo + hi) / 2.0;
        lo = (lo + shrink).min(mid);
        hi = (hi - shrink).max(mid);
        (lo, hi)
    }

    /// How far from its middle it reaches along the ground (to its nose, say).
    pub fn reach(&self) -> f32 {
        let (lo, hi) = self.bounds();
        lo.abs().max(hi.abs()).xz().max_element()
    }

    /// Where a ray from `from` along `dir` first meets this body, if it
    /// does: anywhere on it, turned the way it faces.
    pub fn ray(&self, from: Vec3, dir: Vec3) -> Option<f32> {
        let (lo, hi) = self.hit_box();
        let back = Quat::from_rotation_y(-self.yaw);
        let from = back * (from - self.pos);
        let dir = back * dir;
        let inv = dir.recip();
        let t1 = (lo - from) * inv;
        let t2 = (hi - from) * inv;
        let tmin = t1.min(t2).max_element();
        let tmax = t1.max(t2).min_element();
        // a ray that starts inside a body hits nothing: it's behind you
        if tmin > 0.0 && tmax >= tmin { Some(tmin) } else { None }
    }
}

#[derive(Resource, Default)]
pub struct Herd {
    pub bodies: BTreeMap<u64, Body>,
    pub next: u64,
    /// What each rider's controls say: (move, yaw).
    pub riders: HashMap<u32, (Vec2, f32)>,
    /// Shut doors creatures that open doors walked into this step.
    pub knocks: Vec<IVec3>,
    /// Doors creatures opened (their lower halves), and how long till they
    /// shut again once nobody's in the doorway.
    pub opened: HashMap<IVec3, f32>,
    /// Where each body was before the last step, so a fast pair that
    /// crossed in one step is caught (`separate`).
    pub last: HashMap<u64, Vec3>,
    /// The creature each player has picked to hitch (Crouch and Interact).
    pub hitching: HashMap<u32, u64>,
}

/// How hard a blow pushes a creature along the ground, and the little lift.
pub const KNOCK: f32 = 5.0;

impl Body {
    /// Pushes this creature away from `from` (where the blow came from) a
    /// little: short and low, never on a rider's mount or one on a path.
    pub fn knock(&mut self, from: Vec3) {
        if self.rider.is_some() || !self.path.is_empty() {
            return;
        }
        let away = Vec2::new(self.pos.x - from.x, self.pos.z - from.z).normalize_or_zero();
        if away == Vec2::ZERO {
            return;
        }
        let scale = (1.0 / self.half.max_element().max(0.5)).clamp(0.4, 1.0);
        self.shove = away * KNOCK * scale;
        if self.on_ground && !self.flies && !self.swims {
            self.vel.y = self.vel.y.max(2.2);
        }
    }
}

impl Herd {
    pub fn spawn(&mut self, creation: &str, k: &KindDef, at: Vec3) -> u64 {
        self.next += 1;
        let id = self.next;
        let mut b = Body {
            id,
            creation: creation.to_string(),
            kind: k.name.clone(),
            born: k.name.clone(),
            pos: at,
            vel: Vec3::ZERO,
            yaw: (id as f32 * 2.1) % 6.28,
            half: k.half,
            goal: None,
            wander: true,
            wander_in: 0.0,
            home: k.home,
            speed: k.speed,
            rider: None,
            rideable: k.rideable,
            seat: k.seat,
            flies: k.flies,
            swims: k.swims,
            floats: k.floats,
            paddles: k.paddles,
            wades: k.wades,
            climb: 0.0,
            says: None,
            act: None,
            on_ground: false,
            face: None,
            parts: vec![],
            rev: 0,
            phase: 0.0,
            path: VecDeque::new(),
            shove: Vec2::ZERO,
            path_speed: 0.0,
            along: 0.0,
            steer: true,
            doors: false,
            clip: k.clip.clone(),
            hitch: None,
            hitch_front: None,
            hitch_back: None,
        };
        b.restyle(k);
        if k.home_here {
            b.home = at;
        }
        self.bodies.insert(id, b);
        id
    }

    /// The chain `id` is hitched into, leader first: who pulls it, who pulls that, and so on.
    pub fn leaders(&self, id: u64) -> Vec<u64> {
        let mut out = vec![];
        let mut at = id;
        while let Some(h) = self.bodies.get(&at).and_then(|b| b.hitch) {
            if out.len() > MAX_HITCH_CHAIN * 2 || h.to == id {
                break;
            }
            out.push(h.to);
            at = h.to;
        }
        out
    }

    /// Who is hitched behind `id`, a line of followers.
    pub fn followers(&self, id: u64) -> Vec<u64> {
        let mut out = vec![];
        let mut at = id;
        while let Some(f) = self.bodies.values().find(|b| b.hitch.is_some_and(|h| h.to == at)).map(|b| b.id) {
            if out.len() > MAX_HITCH_CHAIN * 2 || f == id {
                break;
            }
            out.push(f);
            at = f;
        }
        out
    }

    /// Hitches `follower` behind `leader`, or says why it can't.
    pub fn hitch(&mut self, follower: u64, leader: u64, slack: f32, rigid: bool) -> Result<(), &'static str> {
        if follower == leader {
            return Err("it can't be hitched to itself");
        }
        let (Some(f), Some(l)) = (self.bodies.get(&follower), self.bodies.get(&leader)) else { return Err("one of them is gone") };
        if f.hitch_front.is_none() {
            return Err("it has no hitch point on its front");
        }
        if l.hitch_back.is_none() {
            return Err("nothing can hitch behind it");
        }
        if f.pos.distance(l.pos) > HITCH_SNAP {
            return Err("they are too far apart");
        }
        // one thing pulls it, and one thing follows the leader
        if self.bodies.values().any(|b| b.id != follower && b.hitch.is_some_and(|h| h.to == leader)) {
            return Err("something is already hitched behind it");
        }
        if self.leaders(leader).contains(&follower) {
            return Err("that would make a loop");
        }
        if self.leaders(leader).len() + 1 + self.followers(follower).len() + 1 > MAX_HITCH_CHAIN {
            return Err("that chain would be too long");
        }
        let f = self.bodies.get_mut(&follower).unwrap();
        f.hitch = Some(Hitch { to: leader, slack: slack.clamp(0.0, MAX_SLACK), rigid });
        f.goal = None;
        f.wander = false;
        Ok(())
    }

    /// A player's Crouch + Interact on a creature: picks the first of a pair,
    /// hitches the second to it, or lets a hitched one go. What to tell them.
    pub fn hitch_press(&mut self, pid: u32, id: u64) -> String {
        let Some(b) = self.bodies.get(&id) else { return String::new() };
        if b.hitch_front.is_none() && b.hitch_back.is_none() {
            return "That can't be hitched".into();
        }
        let name = b.kind.clone();
        match self.hitching.remove(&pid) {
            None => {
                let behind = self.bodies.values().find(|x| x.hitch.is_some_and(|h| h.to == id)).map(|x| x.id);
                if let Some(b) = self.bodies.get_mut(&id).filter(|b| b.hitch.is_some()) {
                    b.hitch = None;
                    format!("{name} unhitched")
                } else if let Some(f) = behind {
                    self.bodies.get_mut(&f).unwrap().hitch = None;
                    format!("{name} let go")
                } else {
                    self.hitching.insert(pid, id);
                    format!("{name} picked. Crouch and Interact on what it hitches to")
                }
            }
            Some(first) if first == id => "Hitching canceled".into(),
            Some(first) => {
                let Some(a) = self.bodies.get(&first) else { return "That's gone".into() };
                let a_follows = a.hitch_front.is_some() && self.bodies[&id].hitch_back.is_some();
                let (f, l) = if a_follows { (first, id) } else { (id, first) };
                match self.hitch(f, l, 0.6, false) {
                    Ok(()) => format!("{} hitched to {}", self.bodies[&f].kind, self.bodies[&l].kind),
                    Err(e) => format!("Can't hitch: {e}"),
                }
            }
        }
    }

    /// Whether two bodies are hitched to each other.
    pub fn hitched_pair(&self, a: u64, b: u64) -> bool {
        self.bodies.get(&a).is_some_and(|x| x.hitch.is_some_and(|h| h.to == b)) || self.bodies.get(&b).is_some_and(|x| x.hitch.is_some_and(|h| h.to == a))
    }

    /// The nearest body a ray hits within reach.
    pub fn pick(&self, from: Vec3, dir: Vec3, reach: f32) -> Option<(u64, f32)> {
        self.bodies
            .values()
            .filter_map(|b| b.ray(from, dir).map(|t| (b.id, t)))
            .filter(|(_, t)| *t <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

fn turn_toward(from: f32, to: f32, max: f32) -> f32 {
    let mut d = (to - from) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    from + d.clamp(-max, max)
}

/// How quickly a flier's speed through the air follows what it wants (per second).
const FLIER_GRIP: f32 = 0.7;
/// How quickly a flier's climb follows what it was told (per second).
const FLIER_EASE: f32 = 0.8;
/// How far above the world's top a flier may go.
pub const FLY_ABOVE: f32 = 24.0;
/// The fastest a flier climbs or sinks (`creature:climb`).
pub const MAX_CLIMB: f32 = 4.0;
/// The most points a creature's path holds (`creature:follow`, world 0.23).
pub const MAX_PATH: usize = 128;
/// The fastest a creature goes along a path, in blocks a second.
pub const MAX_PATH_SPEED: f32 = 12.0;
/// How quickly it gathers or loses speed along one, in blocks a second each
/// second: gently, for whoever rides it.
pub const PATH_EASE: f32 = 2.5;
/// How quickly it slows to stop at the end of one: a little gentler, so it
/// can keep to it exactly.
const PATH_STOP: f32 = 2.0;

/// How far a body has still to go along its path.
pub fn path_left(b: &Body) -> f32 {
    let mut at = b.pos;
    let mut left = 0.0;
    for p in &b.path {
        left += at.distance(*p);
        at = *p;
    }
    left
}

/// Moves a body along its path (world 0.23): at the speed it was told,
/// gathering and losing speed gently and slowing to stop at the end, with
/// no gravity and nothing in its way, as a cart on rails. It rests on the
/// path's last point until it's given more, or let go (`follow({})`).
fn follow(b: &mut Body, dt: f32) {
    let from = b.pos;
    let ease = PATH_EASE * dt;
    b.along = (b.along + (b.path_speed - b.along).clamp(-ease, ease)).max(0.0);
    // never faster than it can stop in before the end
    b.along = b.along.min((2.0 * PATH_STOP * path_left(b)).sqrt());
    let mut go = b.along * dt;
    while go > 0.0 {
        let Some(&next) = b.path.front() else { break };
        let d = next.distance(b.pos);
        if d <= go {
            b.pos = next;
            go -= d;
            if b.path.len() == 1 {
                b.along = 0.0;
                break;
            }
            b.path.pop_front();
        } else {
            b.pos += (next - b.pos) / d * go;
            go = 0.0;
        }
    }
    b.vel = (b.pos - from) / dt.max(1e-4);
    b.on_ground = true;
    let flat = Vec2::new(b.vel.x, b.vel.z);
    if flat.length() > 0.3 {
        b.yaw = turn_toward(b.yaw, (-flat.x).atan2(-flat.y), dt * 12.0);
    }
}

/// How high a walking creature steps up onto what's in its way.
pub const STEP_UP: f32 = 1.0;

/// Where a body walking by `d` from `from` ends up if it steps up onto what
/// stopped it: lifted a block, moved on and settled onto the top. None when
/// there's no room above, it's taller than a block, or it's a fence, which
/// keeps creatures in as it would anywhere.
pub fn step_up(voxels: &Voxels, from: Vec3, d: Vec3, half: Vec3) -> Option<Vec3> {
    let mut p = from;
    if move_body(voxels, &mut p, Vec3::Y * STEP_UP, half.x, half.y).y {
        return None;
    }
    move_body(voxels, &mut p, Vec3::new(d.x, 0.0, d.z), half.x, half.y);
    let gone = Vec2::new(p.x - from.x, p.z - from.z).length();
    move_body(voxels, &mut p, Vec3::Y * -STEP_UP, half.x, half.y);
    if p.y < from.y + 0.5 || gone < 1e-4 {
        return None;
    }
    // what it would stand on
    let (lo, hi) = ((p - half).floor().as_ivec3(), (p + half - Vec3::splat(1e-4)).floor().as_ivec3());
    let y = p.y.round() as i32 - 1;
    for z in lo.z..=hi.z {
        for x in lo.x..=hi.x {
            if crate::blocks::is_fence(voxels.get(x, y, z)) || crate::blocks::gate(voxels.get(x, y, z)).is_some() {
                return None;
            }
        }
    }
    Some(p)
}

/// Half a player's width, and a player's height.
const PLAYER_R: f32 = 0.4;
const PLAYER_H: f32 = 1.8;
/// The most a body's footprint reaches round it, so one with a long wing or
/// antenna doesn't claim a whole yard.
const MAX_REACH: f32 = 2.0;
/// Bodies end up this much clear of each other, so rounding never leaves
/// them touching.
const GAP: f32 = 0.002;

/// A body's footprint on the ground: a capsule (a line and a radius), turned
/// the way it faces, round everything it's drawn with, so a long dog can't
/// pass nose first through another or through you.
#[derive(Clone, Copy)]
struct Foot {
    a: Vec2,
    b: Vec2,
    r: f32,
    lo: f32,
    hi: f32,
}

fn foot(body: &Body) -> Foot {
    foot_at(body, body.pos)
}

fn foot_at(body: &Body, pos: Vec3) -> Foot {
    let (lo, hi) = body.bounds();
    let mid = (lo + hi) / 2.0;
    let e = ((hi - lo) / 2.0).xz().min(Vec2::splat(MAX_REACH)).max(Vec2::splat(0.15));
    let (axis, r, len) = if e.x >= e.y { (Vec2::X, e.y, e.x - e.y) } else { (Vec2::Y, e.x, e.y - e.x) };
    // its own space to the world's (the way `ray` goes back)
    let (s, c) = body.yaw.sin_cos();
    let turn = |v: Vec2| Vec2::new(v.x * c + v.y * s, -v.x * s + v.y * c);
    let at = Vec2::new(pos.x, pos.z) + turn(Vec2::new(mid.x, mid.z));
    let d = turn(axis * len);
    Foot { a: at - d, b: at + d, r, lo: pos.y + lo.y, hi: pos.y + hi.y.max(body.half.y) }
}

/// The nearest points of two segments.
fn nearest(p1: Vec2, q1: Vec2, p2: Vec2, q2: Vec2) -> (Vec2, Vec2) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (s, t);
    if a < 1e-9 && e < 1e-9 {
        (s, t) = (0.0, 0.0);
    } else if a < 1e-9 {
        (s, t) = (0.0, (f / e).clamp(0.0, 1.0));
    } else {
        let c = d1.dot(r);
        if e < 1e-9 {
            (s, t) = ((-c / a).clamp(0.0, 1.0), 0.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s0 = if denom > 1e-9 { ((b * f - c * e) / denom).clamp(0.0, 1.0) } else { 0.0 };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t) = (s0, t0);
        }
    }
    (p1 + d1 * s, p2 + d2 * t)
}

/// How far two footprints overlap, and the way to push the first off the
/// second; None when they're clear of each other (or one's above the other).
fn overlap(f: &Foot, g: &Foot) -> Option<(f32, Vec2)> {
    if f.lo >= g.hi || g.lo >= f.hi {
        return None;
    }
    let (p, q) = nearest(f.a, f.b, g.a, g.b);
    let d = p - q;
    let len = d.length();
    let depth = f.r + g.r - len;
    if depth <= 0.0 {
        return None;
    }
    // right on top of each other: apart along the first's own line, or any way
    let out = if len > 1e-4 { d / len } else if (f.b - f.a).length() > 1e-4 { (f.b - f.a).perp().normalize() } else { Vec2::X };
    Some((depth, out))
}

/// Moves a body along the ground by `by` if the land lets it, and says how
/// far it got.
fn shove(voxels: &Voxels, b: &mut Body, by: Vec2) -> f32 {
    if !voxels.loaded(b.pos.x.floor() as i32, b.pos.z.floor() as i32) {
        return 0.0;
    }
    let from = b.pos;
    let mut p = b.pos;
    crate::player::move_body(voxels, &mut p, Vec3::new(by.x, 0.0, by.y), b.half.x, b.half.y);
    b.pos = p;
    Vec2::new(p.x - from.x, p.z - from.z).dot(by.normalize_or_zero())
}

/// Takes the speed out of a body that's going into what it's stopped by.
fn stop_toward(b: &mut Body, out: Vec2) {
    let toward = -(b.vel.x * out.x + b.vel.z * out.y);
    if toward > 0.0 {
        b.vel.x += out.x * toward;
        b.vel.z += out.y * toward;
    }
}

/// How far two bodies' footprints overlap (0 when clear).
pub fn foot_overlap(a: &Body, b: &Body) -> f32 {
    overlap(&foot(a), &foot(b)).map_or(0.0, |(d, _)| d)
}

/// How far a body's footprint overlaps a player standing at `p`.
pub fn player_overlap(a: &Body, p: Vec3) -> f32 {
    let me = Foot { a: Vec2::new(p.x, p.z), b: Vec2::new(p.x, p.z), r: PLAYER_R, lo: p.y, hi: p.y + PLAYER_H };
    overlap(&foot(a), &me).map_or(0.0, |(d, _)| d)
}

/// Keeps bodies out of each other and out of players (the host, every
/// step, after everything that moves them): any two that overlap on the
/// ground are moved apart, each by half and by more when the other is held
/// up by a wall, with the speed they had into each other taken out. A body
/// on a path or being ridden holds its place and the rest give way; a body
/// never goes into a block to do it; and players are never pushed: a
/// creature is the one that gives way, so none can shove you off a ledge.
/// Bodies are put in a grid first, so the cost grows with the herd, not its
/// square.
pub fn separate(herd: &mut Herd, voxels: &Voxels, players: &[Vec3]) {
    let ids: Vec<u64> = herd.bodies.keys().copied().collect();
    let mut feet: Vec<Foot> = ids.iter().map(|id| foot(&herd.bodies[id])).collect();
    let fixed: Vec<bool> = ids.iter().map(|id| !herd.bodies[id].path.is_empty() || herd.bodies[id].rider.is_some()).collect();
    // a grid of cells wider than two reaches, so a body's touching ones are in its own and the next
    const CELL: f32 = 2.0 * MAX_REACH + 0.5;
    let cell = |p: Vec2| ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32);
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, f) in feet.iter().enumerate() {
        grid.entry(cell((f.a + f.b) / 2.0)).or_default().push(i);
    }
    // pairs that crossed paths in one step, though clear of each other at its
    // end, go back to where they last were clear
    sweep(herd, &ids, &fixed, &grid, CELL);
    for (f, id) in feet.iter_mut().zip(&ids) {
        *f = foot(&herd.bodies[id]);
    }
    // each pair once, in order, a few rounds so a push into a third is settled
    const ROUNDS: usize = 12;
    for round in 0..ROUNDS {
        let mut moved = false;
        for i in 0..ids.len() {
            let c = cell((feet[i].a + feet[i].b) / 2.0);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let Some(near) = grid.get(&(c.0 + dx, c.1 + dz)) else { continue };
                    for &j in near {
                        if j <= i || (fixed[i] && fixed[j]) || herd.hitched_pair(ids[i], ids[j]) {
                            continue;
                        }
                        let (fi, fj) = (feet[i], feet[j]);
                        let Some((depth, out)) = overlap(&fi, &fj) else { continue };
                        let depth = depth + GAP;
                        // i goes along `out`, j the other way; one that holds its place gives nothing
                        let (wi, wj) = if fixed[i] { (0.0, 1.0) } else if fixed[j] { (1.0, 0.0) } else { (0.5, 0.5) };
                        let (mut gi, mut gj) = (0.0, 0.0);
                        if wi > 0.0 {
                            gi = shove(voxels, herd.bodies.get_mut(&ids[i]).unwrap(), out * depth * wi);
                        }
                        if wj > 0.0 {
                            gj = shove(voxels, herd.bodies.get_mut(&ids[j]).unwrap(), -out * depth * wj);
                        }
                        // one stopped by a wall: the other takes up what's left
                        let left = depth - gi - gj;
                        if left > 1e-3 {
                            if wj > 0.0 && gj >= depth * wj - 1e-3 {
                                gj += shove(voxels, herd.bodies.get_mut(&ids[j]).unwrap(), -out * left);
                            } else if wi > 0.0 && gi >= depth * wi - 1e-3 {
                                gi += shove(voxels, herd.bodies.get_mut(&ids[i]).unwrap(), out * left);
                            }
                        }
                        if gi + gj > 0.0 {
                            moved = true;
                            feet[i] = foot(&herd.bodies[&ids[i]]);
                            feet[j] = foot(&herd.bodies[&ids[j]]);
                        }
                        if wi > 0.0 {
                            stop_toward(herd.bodies.get_mut(&ids[i]).unwrap(), out);
                        }
                        if wj > 0.0 {
                            stop_toward(herd.bodies.get_mut(&ids[j]).unwrap(), -out);
                        }
                    }
                }
            }
        }
        keep_off(herd, voxels, players);
        if !moved || round == ROUNDS - 1 {
            break;
        }
    }
}

/// Catches bodies that swept through each other in one step: checked along
/// the way they came, one that was clear and then isn't, at the end or
/// earlier, goes back to the last place it was clear, with the speed it had
/// into the other taken out.
fn sweep(herd: &mut Herd, ids: &[u64], fixed: &[bool], grid: &HashMap<(i32, i32), Vec<usize>>, cell_size: f32) {
    herd.last.retain(|id, _| herd.bodies.contains_key(id));
    let at = |herd: &Herd, i: usize, t: f32| -> Foot {
        let b = &herd.bodies[&ids[i]];
        let from = herd.last.get(&ids[i]).copied().unwrap_or(b.pos);
        foot_at(b, from.lerp(b.pos, t))
    };
    for i in 0..ids.len() {
        let bi = &herd.bodies[&ids[i]];
        let mid = Vec2::new(bi.pos.x, bi.pos.z);
        let c = ((mid.x / cell_size).floor() as i32, (mid.y / cell_size).floor() as i32);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let Some(near) = grid.get(&(c.0 + dx, c.1 + dz)) else { continue };
                for &j in near {
                    if j <= i || (fixed[i] && fixed[j]) || herd.hitched_pair(ids[i], ids[j]) {
                        continue;
                    }
                    let (bi, bj) = (&herd.bodies[&ids[i]], &herd.bodies[&ids[j]]);
                    let (li, lj) = (herd.last.get(&ids[i]).copied().unwrap_or(bi.pos), herd.last.get(&ids[j]).copied().unwrap_or(bj.pos));
                    let rel = ((bi.pos - li) - (bj.pos - lj)).length();
                    if rel < 0.4 {
                        continue; // too slow to jump over anything
                    }
                    let n = (rel / 0.25).ceil() as usize;
                    // the first sample at which they overlap
                    let Some(k) = (1..=n).find(|k| overlap(&at(herd, i, *k as f32 / n as f32), &at(herd, j, *k as f32 / n as f32)).is_some()) else { continue };
                    let back = (k - 1) as f32 / n as f32;
                    for (x, hold) in [(i, fixed[i]), (j, fixed[j])] {
                        if hold {
                            continue;
                        }
                        let from = herd.last.get(&ids[x]).copied().unwrap_or(herd.bodies[&ids[x]].pos);
                        let b = herd.bodies.get_mut(&ids[x]).unwrap();
                        b.pos = from.lerp(b.pos, back);
                        b.vel.x = 0.0;
                        b.vel.z = 0.0;
                    }
                }
            }
        }
    }
}

/// Keeps creatures out of the players standing among them: one that ends up
/// overlapping a player is moved out along the line between them, as far as
/// the land lets it, and stops moving toward them. Players aren't pushed,
/// and a creature being ridden stays with its rider.
pub fn keep_off(herd: &mut Herd, voxels: &Voxels, players: &[Vec3]) {
    for b in herd.bodies.values_mut() {
        if b.rider.is_some() || !b.path.is_empty() {
            continue;
        }
        for p in players {
            let f = foot(b);
            let me = Foot { a: Vec2::new(p.x, p.z), b: Vec2::new(p.x, p.z), r: PLAYER_R, lo: p.y, hi: p.y + PLAYER_H };
            let Some((depth, out)) = overlap(&f, &me) else { continue };
            let got = shove(voxels, b, out * (depth + GAP));
            // against a wall: along it, whichever way is open
            if got < depth - 1e-3 {
                let side = out.perp();
                for s in [side, -side] {
                    if shove(voxels, b, s * (depth - got)) > 0.0 {
                        break;
                    }
                }
            }
            stop_toward(b, out);
        }
    }
}

/// How quickly a swimmer takes up the speed it wants, a second.
pub const SWIM_GRIP: f32 = 3.0;

/// Whether a body standing at `pos` has its middle in water (`half.y` is
/// its height).
pub fn in_water(voxels: &Voxels, pos: Vec3, half: Vec3) -> bool {
    crate::blocks::is_water(voxels.at((pos + Vec3::Y * (half.y * 0.5)).floor().as_ivec3()))
}

/// Moves every creature one frame (on the host, or alone).
pub fn step(herd: &mut Herd, voxels: &Voxels, dt: f32, rng: &mut Rng) {
    let riders = herd.riders.clone();
    let mut knocks = vec![];
    herd.last.clear();
    herd.last.extend(herd.bodies.iter().map(|(id, b)| (*id, b.pos)));
    for b in herd.bodies.values_mut() {
        // where the land isn't made (nobody's near), it waits for it
        if !voxels.loaded(b.pos.x.floor() as i32, b.pos.z.floor() as i32) {
            continue;
        }
        // on a path: along it, and nothing else moves it
        if let Some(a) = &mut b.act {
            a.left -= dt;
            if a.left <= 0.0 {
                b.act = None;
            }
        }
        if !b.path.is_empty() {
            follow(b, dt);
            b.phase += Vec2::new(b.vel.x, b.vel.z).length() * dt * 3.5;
            if let Some((_, t)) = &mut b.says {
                *t -= dt;
                if *t <= 0.0 {
                    b.says = None;
                }
            }
            continue;
        }
        let mut want = Vec3::ZERO;
        if let Some(r) = b.rider.filter(|_| b.steer) {
            // a flier is steered in the air; on the ground it stays put
            if let Some((mv, yaw)) = riders.get(&r).filter(|_| !(b.flies && b.on_ground)) {
                let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
                let right = Vec3::new(-fwd.z, 0.0, fwd.x);
                want = (fwd * mv.y + right * mv.x) * b.speed.max(1.0) * 1.6;
            }
        } else {
            if b.wander && b.goal.is_none() {
                b.wander_in -= dt;
                if b.wander_in <= 0.0 {
                    b.wander_in = 3.0 + rng.next() * 5.0;
                    if rng.next() < 0.7 {
                        let a = rng.next() * std::f32::consts::TAU;
                        let r = 2.0 + rng.next() * 5.0;
                        // a swimmer wanders up and down too
                        let dy = if b.swims && !b.floats { (rng.next() - 0.5) * 3.0 } else { 0.0 };
                        let mut g = b.pos + Vec3::new(a.cos() * r, dy, a.sin() * r);
                        // stay within reach of home
                        let off = g - b.home;
                        if Vec2::new(off.x, off.z).length() > 14.0 {
                            g = b.home + (b.pos - b.home) * 0.5;
                        }
                        b.goal = Some(g);
                    }
                }
            }
            if let Some(g) = b.goal {
                // a swimmer goes up and down to it too, unless it was told to climb
                let d = Vec3::new(g.x - b.pos.x, if b.swims && !b.floats && b.climb == 0.0 { g.y - b.pos.y } else { 0.0 }, g.z - b.pos.z);
                if d.length() > 0.7 {
                    let s = if b.wander { b.speed * 0.55 } else { b.speed };
                    want = d.normalize() * s;
                } else {
                    b.goal = None;
                }
            }
        }
        // a hitched creature goes where what pulls it goes
        if b.hitch.is_some() {
            want.x = 0.0;
            want.z = 0.0;
        }
        let feet = b.pos.floor().as_ivec3();
        let wet = crate::blocks::is_water(voxels.at(feet + IVec3::Y * (b.half.y * 0.5) as i32)) || crate::blocks::is_water(voxels.at(feet));
        // a swimmer swims while its middle is in the water (world 0.31)
        let swimming = b.swims && in_water(voxels, b.pos, b.half);
        if b.swims && !swimming {
            // out of the water it can't get about: it only flops
            want = Vec3::ZERO;
        }
        // a paddler on the water rides it low, like a duck, and walks out
        // onto the bank (world 0.53)
        let paddling = b.paddles && !b.flies && !swimming && crate::blocks::is_water(voxels.at(feet));
        if paddling {
            let mut top = feet;
            let mut n = 0;
            while n < 8 && crate::blocks::is_water(voxels.at(top)) {
                top.y += 1;
                n += 1;
            }
            want.y = ((top.y as f32 - 0.35 * b.half.y - b.pos.y) * 0.9).clamp(-1.5, 1.5);
        }
        if swimming && b.floats {
            // a boat rides the top: it settles to where its middle is just
            // under the surface, gently and never with a bob
            let mut top = b.pos.floor().as_ivec3();
            let mut n = 0;
            while n < 8 && crate::blocks::is_water(voxels.at(top)) {
                top.y += 1;
                n += 1;
            }
            want.y = if n < 8 { ((top.y as f32 - b.half.y * 0.5 - 0.06 - b.pos.y) * 0.9).clamp(-1.5, 1.5) } else { 0.0 };
        } else if swimming && b.rider.is_some() {
            // ridden, it keeps to the top of the water so its rider can breathe
            let over = b.pos + Vec3::Y * (b.half.y + 0.4);
            want.y = if crate::blocks::is_water(voxels.at(over.floor().as_ivec3())) { 1.2 } else { 0.0 };
        }
        // a blow's push: added to where it wants to go, then it fades
        if b.shove != Vec2::ZERO {
            want.x += b.shove.x;
            want.z += b.shove.y;
            b.shove *= (1.0 - 7.0 * dt).max(0.0);
            if b.shove.length() < 0.15 {
                b.shove = Vec2::ZERO;
            }
        }
        // a flier in the air drifts: it gathers speed and slows down gently
        let grip = if b.on_ground { 8.0 } else if b.flies { FLIER_GRIP } else if swimming { SWIM_GRIP } else { 2.0 };
        b.vel.x += (want.x - b.vel.x) * (dt * grip).min(1.0);
        b.vel.z += (want.z - b.vel.z) * (dt * grip).min(1.0);
        if swimming {
            // no gravity: it eases toward the climb it was told, or else
            // the way it's going, up or down
            let to = if b.rider.is_some() || b.floats || b.climb == 0.0 { want.y } else { b.climb };
            b.vel.y += (to - b.vel.y) * (dt * SWIM_GRIP).min(1.0);
        } else if paddling {
            // no gravity and no bob: it settles to its place on the water
            b.vel.y += (want.y - b.vel.y) * (dt * SWIM_GRIP).min(1.0);
        } else if b.swims && wet {
            // half out at the top: it slips back under
            b.vel.y = (b.vel.y - 10.0 * dt).max(-2.0);
        } else if b.flies {
            // no gravity: it eases toward the climb it was told, so a rider's
            // view rises and settles smoothly, never with a jolt
            // and slows as it nears the top of the sky, so it stops there gently too
            let to = b.climb.min((crate::world::WY as f32 + FLY_ABOVE - b.pos.y) * 0.5);
            b.vel.y += (to - b.vel.y) * (dt * FLIER_EASE).min(1.0);
            if wet {
                b.vel.y = b.vel.y.max(0.0); // it floats
            }
        } else if wet && b.wades {
            // it walks on the bottom: slowly down, never floating up
            b.vel.y = (b.vel.y - 12.0 * dt).max(-2.5);
        } else if wet {
            b.vel.y = (b.vel.y + 14.0 * dt).min(2.0);
        } else {
            b.vel.y = (b.vel.y - 30.0 * dt).max(-50.0);
        }
        let mut pos = b.pos;
        let mut hit = move_body(voxels, &mut pos, b.vel * dt, b.half.x, b.half.y);
        if swimming && !in_water(voxels, pos, b.half) {
            // it doesn't swim out of the water: along the top of it, or not at all
            let level = Vec3::new(pos.x, b.pos.y, pos.z);
            let upright = Vec3::new(b.pos.x, pos.y, b.pos.z);
            if in_water(voxels, level, b.half) {
                pos = level;
                b.vel.y = b.vel.y.min(0.0);
            } else {
                pos = if in_water(voxels, upright, b.half) { upright } else { b.pos };
                b.vel.x = 0.0;
                b.vel.z = 0.0;
                if b.wander {
                    b.goal = None;
                }
            }
        }
        let mut landed = hit.y && b.vel.y < 0.0;
        if (hit.x || hit.z) && b.doors && want.length() > 0.1 {
            // a shut door in the way (its leaf in this block or the next):
            // knocked on, so it opens (`doors`)
            let ahead = b.pos + want.normalize() * (b.half.x + 0.35);
            for c in [b.pos, ahead].map(|p| p.floor().as_ivec3()) {
                if crate::blocks::hinged(voxels.at(c)).is_some_and(|(_, h)| matches!(h, crate::blocks::Hinged::Door { open: false, .. })) && !knocks.contains(&c) {
                    knocks.push(c);
                }
            }
        }
        if (hit.x || hit.z) && (landed || b.on_ground || wet) && want.length() > 0.1 && !b.flies && !swimming {
            // walking into something one block high, it steps up onto it:
            // never a hop, so nothing bounces against a bank or a wall
            if let Some(up) = step_up(voxels, b.pos, b.vel * dt, b.half) {
                pos = up;
                hit = BVec3::new(false, true, false);
                landed = true;
            } else if b.wander {
                b.goal = None; // somewhere else, then
            }
        }
        if hit.y {
            b.vel.y = 0.0;
        }
        if hit.x { b.vel.x = 0.0 }
        if hit.z { b.vel.z = 0.0 }
        b.on_ground = landed;
        b.pos = pos;
        let flat = Vec2::new(b.vel.x, b.vel.z);
        if let Some(f) = b.face {
            b.yaw = turn_toward(b.yaw, f, dt * 4.0);
            if (b.yaw - f).abs() < 0.05 || flat.length() > 0.5 {
                b.face = None;
            }
        } else if flat.length() > 0.3 {
            b.yaw = turn_toward(b.yaw, (-flat.x).atan2(-flat.y), dt * 5.0);
        }
        b.phase += flat.length() * dt * 3.5;
        if let Some((_, t)) = &mut b.says {
            *t -= dt;
            if *t <= 0.0 {
                b.says = None;
            }
        }
        if b.pos.y < crate::world::MIN_Y as f32 - 10.0 {
            b.pos = b.home + Vec3::Y * 3.0;
            b.vel = Vec3::ZERO;
        }
    }
    herd.knocks.extend(knocks);
    drag(herd, voxels, dt);
}

/// How fast a hitched creature turns to face what pulls it, radians a second.
const HITCH_TURN: f32 = 4.0;

/// Where something hitched behind `b` is held: its harness point.
pub fn hitch_anchor(b: &Body) -> Vec3 {
    b.pos + b.forward() * b.hitch_back.unwrap_or(0.0)
}

/// Where `b` is held by what pulls it: its tongue.
pub fn hitch_point(b: &Body) -> Vec3 {
    b.pos + b.forward() * b.hitch_front.unwrap_or(0.0)
}

/// Pulls every hitched creature after what it's hitched to, nearest the
/// front first so a chain follows in order. A rope pulls only once it's
/// taut, a rigid hitch holds the points together; either goes through the
/// land's own rules (never into a block), and one that's let go (its leader
/// gone, a hitch point lost, too far away) is freed.
pub fn drag(herd: &mut Herd, voxels: &Voxels, dt: f32) {
    if herd.bodies.values().all(|b| b.hitch.is_none()) {
        return;
    }
    // free what can't hold
    let ids: Vec<u64> = herd.bodies.keys().copied().collect();
    for id in &ids {
        let Some(h) = herd.bodies[id].hitch else { continue };
        let ok = herd.bodies.get(&h.to).is_some_and(|l| l.hitch_back.is_some() && l.pos.distance(herd.bodies[id].pos) <= HITCH_SNAP);
        if !ok || herd.bodies[id].hitch_front.is_none() {
            herd.bodies.get_mut(id).unwrap().hitch = None;
        }
    }
    // leaders before followers: by how long the chain in front of each is
    let mut order: Vec<(usize, u64)> = ids.iter().filter(|id| herd.bodies[id].hitch.is_some()).map(|id| (herd.leaders(*id).len(), *id)).collect();
    order.sort();
    for (_, id) in order {
        let Some(h) = herd.bodies[&id].hitch else { continue };
        let Some(anchor) = herd.bodies.get(&h.to).map(hitch_anchor) else { continue };
        let b = herd.bodies.get_mut(&id).unwrap();
        let slack = if h.rigid { 0.0 } else { h.slack };
        let point = hitch_point(b);
        let d = Vec2::new(anchor.x - point.x, anchor.z - point.z);
        let n = d.length();
        let before = b.pos;
        if n > slack {
            let by = d / n * (n - slack);
            shove(voxels, b, by);
        }
        // faces its leader: from its middle to the harness
        let to = Vec2::new(anchor.x - b.pos.x, anchor.z - b.pos.z);
        if to.length() > 0.2 {
            let want = to.x.atan2(to.y) + std::f32::consts::PI;
            let rate = if h.rigid { HITCH_TURN * 3.0 } else { HITCH_TURN };
            b.yaw = turn_toward(b.yaw, want, rate * dt.max(0.0));
        }
        let moved = Vec2::new(b.pos.x - before.x, b.pos.z - before.z);
        if dt > 0.0 {
            b.vel.x = moved.x / dt;
            b.vel.z = moved.y / dt;
        }
        b.phase += moved.length() * 3.5;
    }
}

/// How long a door creatures opened stays open once nobody's in its
/// doorway, in seconds.
pub const SHUT_AFTER: f32 = 1.5;
/// How near a door's middle counts as in its doorway.
const DOORWAY: f32 = 1.3;

/// Doors creatures knocked on open for them (a kind's `doors`), and shut
/// again behind them once nobody (creature or player, at `people`) is in
/// the doorway. Gives every cell it changed, with what was there and what
/// is now, for sounds.
pub fn doors(herd: &mut Herd, voxels: &mut Voxels, people: &[Vec3], dt: f32) -> Vec<(IVec3, crate::blocks::BlockId, crate::blocks::BlockId)> {
    use crate::blocks::{hinged, Hinged};
    let mut changed = vec![];
    for at in std::mem::take(&mut herd.knocks) {
        let low = if matches!(hinged(voxels.at(at)), Some((_, Hinged::Door { top: true, .. }))) { at - IVec3::Y } else { at };
        let was = voxels.at(low);
        if voxels.set_open(low, true) {
            changed.push((low, was, voxels.at(low)));
            herd.opened.insert(low, SHUT_AFTER);
        }
    }
    if herd.opened.is_empty() {
        return changed;
    }
    let bodies: Vec<Vec3> = herd.bodies.values().map(|b| b.pos).collect();
    herd.opened.retain(|at, left| {
        // one someone shut, or broke, is no longer ours to shut
        let id = voxels.at(*at);
        if !hinged(id).is_some_and(|(_, h)| h.open()) {
            return false;
        }
        let mid = at.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        if bodies.iter().chain(people).any(|p| (p.y - mid.y).abs() < 2.0 && Vec2::new(p.x - mid.x, p.z - mid.z).length() < DOORWAY) {
            *left = SHUT_AFTER;
            return true;
        }
        *left -= dt;
        if *left > 0.0 {
            return true;
        }
        if voxels.set_open(*at, false) {
            changed.push((*at, id, voxels.at(*at)));
        }
        false
    });
    changed
}

// ---------- drawing ----------

#[derive(Component)]
pub struct BodyView {
    pub id: u64,
    rev: u32,
}

#[derive(Component)]
pub struct PartView {
    index: usize,
}

/// A skin's textures (colour, bumps, roughness), painted the first time
/// anything wears it.
pub fn skin_textures(cache: &mut PartMaterials, images: &mut Assets<Image>, skin: Skin) -> [Handle<Image>; 3] {
    cache
        .skins
        .entry(skin)
        .or_insert_with(|| {
            let s = paint(skin);
            [images.add(s.color), images.add(s.normal), images.add(s.rough)]
        })
        .clone()
}

/// The looks parts share: a material for each colour, glow and skin, the
/// skins' textures, and a mesh for each size and skin.
#[derive(Resource, Default)]
pub struct PartMaterials {
    mats: HashMap<([u8; 3], bool, Skin), Handle<StandardMaterial>>,
    skins: HashMap<Skin, [Handle<Image>; 3]>,
    meshes: HashMap<([u16; 3], Skin), Handle<Mesh>>,
    /// The catchlight dark eyes wear: a unit box and its glossy white.
    glint: Option<(Handle<Mesh>, Handle<StandardMaterial>)>,
    /// Models' pictures, by (creation, file, texture, stamp); none when the
    /// game hasn't the file or can't read it.
    pictures: HashMap<(String, String, u32, u32), Option<Handle<Image>>>,
    painted_mats: HashMap<(AssetId<Image>, [u16; 3], bool), Handle<StandardMaterial>>,
    painted_meshes: HashMap<([u16; 3], [[u16; 4]; 6]), Handle<Mesh>>,
    /// The soft flame every flame part burns in (`flame_mesh`): one material, whose picture slides up.
    flame: Option<Handle<StandardMaterial>>,
    /// People's rimmed materials, by the plain one they're made from.
    rims: HashMap<AssetId<StandardMaterial>, Handle<crate::render::RimMaterial>>,
}

/// A part's box, `size` across, showing each face's rectangle of a model's
/// picture (as `Painted::faces` has them), with no face where the model
/// leaves one bare. Drawn normally, the sides are a little darker than the
/// top, as Blockbench shows them.
pub fn painted_mesh(size: Vec3, faces: &[Option<[f32; 4]>; 6], colours: bool) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let h = size / 2.0;
    let sides = [
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ];
    let (mut pos, mut norm, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for ((n, r, up), rect) in sides.into_iter().zip(faces) {
        let Some([u0, v0, u1, v1]) = *rect else { continue };
        let (hn, hr, hu) = ((n * h).length(), (r * h).length(), (up * h).length());
        let base = pos.len() as u32;
        let k = if n.y > 0.5 { 1.0 } else if n.y < -0.5 { 0.8 } else { 0.92 };
        for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push((n * hn + r * hr * a + up * hu * b).to_array());
            norm.push(n.to_array());
            uv.push([u0 + (u1 - u0) * (a + 1.0) / 2.0, v0 + (v1 - v0) * (1.0 - b) / 2.0]);
            col.push([k, k, k, 1.0]);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, norm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx));
    if colours {
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    }
    m
}

/// A part's box, `size` across, with its skin tiling at the same scale on
/// every face (strands running down the sides) and, drawn normally, shading
/// that darkens toward its underside like a painted model. Ray traced
/// meshes carry no colours, so there the light does that alone.
pub fn part_mesh(size: Vec3, skin: Skin, colours: bool) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let h = size / 2.0;
    let tile = skin.tile();
    // each face: its normal, the way across it and the way up it
    let faces = [
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ];
    let (mut pos, mut norm, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for (n, r, up) in faces {
        let (hn, hr, hu) = ((n * h).length(), (r * h).length(), (up * h).length());
        let base = pos.len() as u32;
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = n * hn + r * hr * a + up * hu * b;
            pos.push(p.to_array());
            // normals lean out toward the corners, so the light rolls round
            // a box's edges as if they were rounded (not on thin pieces
            // like eyes, which would shade unevenly)
            let soft = if size.min_element() > 0.06 { 0.3 } else { 0.0 };
            norm.push((n + (r * a + up * b) * soft).normalize().to_array());
            uv.push([(a + 1.0) * hr / tile, (1.0 - b) * hu / tile]);
            // lighter on top, darker underneath, and the sides a little
            // darker than the top, so a body keeps its shape in the shade
            // and far off
            let face = if n.y > 0.5 { 1.0 } else if n.y < -0.5 { 0.8 } else { 0.92 };
            let k = if skin.shaded() { face * (0.66 + 0.34 * ((p.y + h.y) / size.y.max(1e-3)).clamp(0.0, 1.0)) } else { 1.0 };
            col.push([k, k, k, 1.0]);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, norm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx));
    if colours {
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    }
    m.with_generated_tangents().expect("a box has UVs and normals")
}

/// Creatures stay out of the mirror, where you choose or make your look:
/// nothing walks into the shot.
pub fn hide_for_mirror(focus: Res<crate::ui::Focus>, mut views: Query<&mut Visibility, With<BodyView>>) {
    let want = if focus.screen.mirror() { Visibility::Hidden } else { Visibility::Inherited };
    for mut v in &mut views {
        if *v != want {
            *v = want;
        }
    }
}

pub fn draw(
    mut commands: Commands,
    herd: Res<Herd>,
    mut views: Query<(Entity, &mut BodyView, &mut Transform, Option<&Children>, Option<&mut Walker>, Option<&mut Critter>)>,
    mut parts: Query<(&PartView, &mut Transform), Without<BodyView>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<PartMaterials>,
    rt: Option<Res<crate::render::Raytraced>>,
    lib: Res<crate::creations::Library>,
    time: Res<Time>,
    held_clip: Option<Res<crate::anim::StillClip>>,
    mut bounce: Option<ResMut<Bounce>>,
    settings: Option<Res<crate::settings::Settings>>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs_wrapped();
    let still = settings.is_some_and(|s| s.reduce_flashing);
    let mut looks = Looks { meshes: &mut meshes, mats: &mut mats, images: &mut images, cache: &mut cache, rt: rt.is_some_and(|r| r.0), lib: Some(&lib) };
    // the flames' picture slides up (and holds still with Reduce flashing)
    if let Some(mut m) = looks.cache.flame.as_ref().and_then(|h| looks.mats.get_mut(h)) {
        m.uv_transform = bevy::math::Affine2::from_translation(Vec2::new(0.0, if still { 0.0 } else { now * 0.55 }));
    }
    let mut seen = std::collections::HashSet::new();
    for (e, mut v, mut t, children, mut walker, mut critter) in &mut views {
        let Some(b) = herd.bodies.get(&v.id) else {
            commands.entity(e).despawn();
            continue;
        };
        seen.insert(b.id);
        let was = t.translation;
        t.translation = shown_at(t.translation, b.pos, dt);
        t.rotation = Quat::from_rotation_y(b.yaw);
        if v.rev != b.rev {
            v.rev = b.rev;
            commands.entity(e).remove::<(Walker, Critter)>();
            if let Some(ch) = children {
                for c in ch.iter() {
                    commands.entity(c).despawn();
                }
            }
            dress(&mut commands, e, b, &mut looks);
            continue;
        }
        // how it's moving, as it's drawn (a jump across the world isn't)
        let moved = (t.translation - was) / dt.max(1e-4);
        let moved = if moved.length() > 20.0 { Vec3::ZERO } else { moved };
        let flat = moved.xz().length();
        // a body with arms and legs plays the baked clips for how it moves
        let walk = walker.as_deref_mut().map(|w| {
            let pose = w.anim.step(dt, flat, 0.0, false);
            held_clip.as_ref().and_then(|c| c.pose()).unwrap_or(pose)
        });
        let walker = walker.as_deref();
        // and any other creature moves by rule
        let pose_of = critter.as_deref_mut().map(|c| {
            c.anim.set_aloft(b.flies && !b.on_ground, dt);
            let mut pose = c.anim.step(&c.rig, dt, flat, moved.y);
            if let Some(a) = &b.act {
                c.act = if c.act.0 == a.n { (a.n, c.act.1 + dt) } else { (a.n, 0.0) };
                pose.attack(&a.name, c.act.1, a.secs);
            }
            match held_clip.as_ref() {
                Some(h) => {
                    let mut pose = crate::anim::beast::Animator::still(&c.rig, &h.0, h.1, b.speed);
                    // a move, held that far through a second of it
                    pose.attack(&h.0, h.1, 1.0);
                    pose
                }
                None => pose,
            }
        });
        let critter = critter.as_deref();
        if let (true, Some(bounce)) = (b.rideable, bounce.as_deref_mut()) {
            bounce.0.insert(b.id, pose_of.as_ref().map_or(0.0, |p| p.root.y));
        }
        if let Some(ch) = children {
            for c in ch.iter() {
                if let Ok((pv, mut pt)) = parts.get_mut(c) {
                    // a flame starts each frame from where it stands, so its flicker never builds up
                    if let Some(p) = b.parts.get(pv.index).filter(|p| p.flame) {
                        pt.translation = p.at;
                        pt.scale = Vec3::ONE;
                    }
                    match (&walk, walker, &pose_of, critter) {
                        (Some(pose), Some(w), ..) => {
                            let Some(p) = w.parts.get(pv.index) else { continue };
                            let (at, rot) = w.rig.place(pv.index, p, pose, Quat::IDENTITY);
                            pt.translation = at;
                            pt.rotation = rot;
                        }
                        (_, _, Some(pose), Some(c)) => {
                            let Some(p) = c.parts.get(pv.index) else { continue };
                            let (at, rot, scale) = c.rig.place(pv.index, p, pose);
                            pt.translation = at;
                            pt.rotation = rot;
                            pt.scale = scale;
                        }
                        _ => {
                            let Some(p) = b.parts.get(pv.index) else { continue };
                            pose(p, pv.index, b.phase, &mut pt)
                        }
                    }
                    if let Some(p) = b.parts.get(pv.index).filter(|p| p.flame) {
                        flicker(p, pv.index, now, still, &mut pt);
                    }
                }
            }
        }
    }
    for b in herd.bodies.values() {
        if !seen.contains(&b.id) {
            let e = commands.spawn((BodyView { id: b.id, rev: b.rev }, Transform::from_translation(b.pos), Visibility::default())).id();
            dress(&mut commands, e, b, &mut looks);
        }
    }
}

/// Where a creature's light is, how bright and in what colour, if it has
/// one (a part's `light`, world 0.27): its brightest lit part.
pub fn light_of(b: &Body) -> Option<(Vec3, f32, [f32; 3])> {
    let p = lit_part(b)?;
    Some((b.pos + Quat::from_rotation_y(b.yaw) * p.at, p.light, p.color))
}

fn lit_part(b: &Body) -> Option<&Part> {
    b.parts.iter().filter(|p| p.light > 0.0).max_by(|x, y| x.light.total_cmp(&y.light))
}

/// A real light for a creature's lit part, on a game that draws it: whose
/// it is, how bright it is at full, and how far it's faded in.
#[derive(Component)]
pub struct CreatureLight {
    pub id: u64,
    pub bright: f32,
    pub level: f32,
}

/// How many creatures' lights are real at once, the nearest the player's
/// first (fewer on Low, where each costs integrated graphics dearly); the
/// rest still glow.
const CREATURE_LIGHTS: usize = 4;
const CREATURE_LIGHTS_LOW: usize = 2;
const CREATURE_LIGHT_REACH: f32 = 48.0;
/// A lit part's light at 1 against a lantern's: a glow round it, not a torch.
const CREATURE_LUMENS: f32 = 0.3;
/// How fast a light fades in or out as its creature comes among the nearest
/// or leaves them, a share of its brightness a second, so none pops on.
const CREATURE_FADE: f32 = 2.0;

/// Real lights for the lit creatures nearest the player: steady (they don't
/// flicker), with no shadows and a short reach, at the part as it's drawn,
/// fading in and out as creatures come and go among the nearest. Ray
/// traced there are none: the glowing part is the light (the tracer
/// treats every glowing mesh as a lamp and doesn't see point lights).
#[allow(clippy::too_many_arguments)]
pub fn lights(
    mut commands: Commands,
    herd: Res<Herd>,
    me: Option<Res<Me>>,
    settings: Option<Res<crate::settings::Settings>>,
    clock: Res<crate::render::Clock>,
    eye: Option<Res<crate::render::Eye>>,
    rt: Option<Res<crate::render::Raytraced>>,
    time: Res<Time>,
    views: Query<(&BodyView, &Transform)>,
    mut have: Query<(Entity, &mut CreatureLight, &mut Transform, &mut PointLight), Without<BodyView>>,
) {
    let lumens = match eye.as_deref() {
        Some(e) => crate::render::flame_lumens(&clock, e),
        None => crate::render::flame_lumens(&clock, &crate::render::Eye::default()),
    } * CREATURE_LUMENS;
    let drawn: HashMap<u64, &Transform> = views.iter().map(|(v, t)| (v.id, t)).collect();
    // where each lit creature's light is: at the part as it's drawn, which
    // eases after where the host says
    let lit_at = |b: &Body| {
        let p = lit_part(b)?;
        let at = match drawn.get(&b.id) {
            Some(t) => t.translation + t.rotation * p.at,
            None => b.pos + Quat::from_rotation_y(b.yaw) * p.at,
        };
        Some((at, p.light, p.color))
    };
    let mut near: Vec<(u64, Vec3, f32, [f32; 3])> = Vec::new();
    if let (Some(me), false) = (me.as_deref(), rt.is_some_and(|r| r.0)) {
        for b in herd.bodies.values() {
            if let Some((at, light, color)) = lit_at(b).filter(|(at, ..)| at.distance(me.pos) < CREATURE_LIGHT_REACH) {
                near.push((b.id, at, light, color));
            }
        }
        near.sort_by(|a, b| a.1.distance(me.pos).total_cmp(&b.1.distance(me.pos)).then(a.0.cmp(&b.0)));
        let low = settings.is_some_and(|s| crate::render::Tier::drawn(&s.lighting) == crate::render::Tier::Low);
        near.truncate(if low { CREATURE_LIGHTS_LOW } else { CREATURE_LIGHTS });
    }
    let step = time.delta_secs() * CREATURE_FADE;
    let mut shown = std::collections::HashSet::new();
    for (e, mut c, mut t, mut l) in &mut have {
        if let Some((_, at, light, color)) = near.iter().find(|n| n.0 == c.id) {
            shown.insert(c.id);
            c.level = (c.level + step).min(1.0);
            c.bright = lumens * light;
            t.translation = *at;
            l.range = 6.0 + 2.0 * light;
            l.color = Color::srgb(color[0], color[1], color[2]);
        } else {
            c.level -= step;
            match herd.bodies.get(&c.id).and_then(|b| lit_at(b)) {
                Some((at, ..)) if c.level > 0.0 => t.translation = at,
                _ => {
                    commands.entity(e).despawn();
                    continue;
                }
            }
        }
        l.intensity = c.bright * c.level;
    }
    for (id, at, light, color) in near {
        if !shown.contains(&id) {
            let color = Color::srgb(color[0], color[1], color[2]);
            commands.spawn((
                CreatureLight { id, bright: lumens * light, level: 0.0 },
                PointLight { intensity: 0.0, range: 6.0 + 2.0 * light, color, shadow_maps_enabled: false, ..default() },
                Transform::from_translation(at),
            ));
        }
    }
}

/// How fast a step up is shown climbing, in blocks a second.
const CLIMB_SHOWN: f32 = 6.0;

/// Where a body is drawn this frame, following where it is: a step up a
/// block shows as a quick climb rather than a pop.
pub fn shown_at(was: Vec3, now: Vec3, dt: f32) -> Vec3 {
    let mut at = was.lerp(now, 0.6);
    let rise = now.y - was.y;
    if rise > 0.3 && rise < 2.0 {
        at.y = was.y + (CLIMB_SHOWN * dt).min(rise);
    }
    at
}

/// A flame part (world 0.45): taller and shorter, thinner when taller, and out
/// of step with the parts beside it, which is how each one's place in the body
/// (`i`) sets its beat. It never moves its base, and with Reduce flashing it
/// holds still.
fn flicker(p: &Part, i: usize, now: f32, still: bool, t: &mut Transform) {
    let f = if still { 1.0 } else { 1.0 + 0.12 * (now * 7.0 + i as f32 * 2.3).sin() + 0.07 * (now * 11.3 + i as f32 * 4.1).sin() };
    let sway = if still { 0.0 } else { 0.04 * (now * 3.5 + i as f32 * 1.3).sin() };
    t.scale = Vec3::new(t.scale.x * (1.0 - 0.3 * (f - 1.0)), t.scale.y * f, t.scale.z * (1.0 - 0.3 * (f - 1.0)));
    t.translation.y += (f - 1.0) * p.size.y / 2.0;
    t.translation.x += sway;
}

fn pose(p: &Part, i: usize, phase: f32, t: &mut Transform) {
    if p.leg {
        let swing = (phase + if i % 2 == 0 { 0.0 } else { std::f32::consts::PI }).sin() * 0.6;
        let rot = Quat::from_rotation_x(swing);
        let pivot = p.at + Vec3::Y * p.size.y / 2.0;
        t.translation = pivot + rot * Vec3::new(0.0, -p.size.y / 2.0, 0.0);
        t.rotation = rot;
    } else if p.head {
        t.translation = p.at + Vec3::Y * (phase * 2.0).sin() * 0.03;
    }
}

/// A creature with arms and legs, which plays the baked humanoid clips
/// (`anim`) in place of swinging its legs. Its limbs are cut at the elbows
/// and knees, so they bend: `parts` are what's drawn.
#[derive(Component)]
pub struct Walker {
    rig: crate::anim::Rig,
    pub parts: Vec<Part>,
    anim: crate::anim::Animator,
}

impl Walker {
    /// None for a body that can't move (a sleeping statue stays as built).
    pub fn new(b: &Body) -> Option<Walker> {
        if b.speed <= 0.0 {
            return None;
        }
        crate::anim::Rig::rigged(&b.parts).map(|r| {
            let mut anim = crate::anim::Animator::for_body(b.half.y, r.rig.hip_height());
            if let Some(clip) = &b.clip {
                anim.once(clip);
            }
            Walker { rig: r.rig, parts: r.parts, anim }
        })
    }
}

/// Any other creature with something to move, which `anim::beast` moves by
/// rule: `parts` are what's drawn, its long legs cut at the knees.
#[derive(Component)]
pub struct Critter {
    rig: crate::anim::beast::Rig,
    pub parts: Vec<Part>,
    anim: crate::anim::beast::Animator,
    /// The move being shown (its count) and how far into it this is.
    act: (u32, f32),
}

impl Critter {
    /// None for a body that can't move, or has nothing to move.
    pub fn new(b: &Body) -> Option<Critter> {
        if b.speed <= 0.0 {
            return None;
        }
        // one ridden through the air holds still under its rider
        let hovers = b.flies && !b.rideable;
        crate::anim::beast::Rig::new(&b.parts, hovers).map(|mut r| {
            // a bird in flight folds its legs back
            r.rig.tucks = b.flies && r.rig.bird;
            Critter { rig: r.rig, parts: r.parts, anim: crate::anim::beast::Animator::new(b.id), act: (0, 0.0) }
        })
    }
}

/// Draws a body's parts as whatever moves it wants them.
fn dress(commands: &mut Commands, e: Entity, b: &Body, looks: &mut Looks) {
    if let Some(w) = Walker::new(b) {
        spawn_parts(commands, e, b, &w.parts, looks);
        commands.entity(e).insert(w);
    } else if let Some(c) = Critter::new(b) {
        spawn_parts(commands, e, b, &c.parts, looks);
        commands.entity(e).insert(c);
    } else {
        spawn_parts(commands, e, b, &b.parts, looks);
    }
}

/// What drawing parts needs at hand.
struct Looks<'a> {
    meshes: &'a mut Assets<Mesh>,
    mats: &'a mut Assets<StandardMaterial>,
    images: &'a mut Assets<Image>,
    cache: &'a mut PartMaterials,
    rt: bool,
    /// The creations' files, for models' pictures (bodies only).
    lib: Option<&'a crate::creations::Library>,
}

impl Looks<'_> {
    fn material(&mut self, p: &Part, skin: Skin) -> Handle<StandardMaterial> {
        let key = (p.color.map(|v| (v * 255.0) as u8), p.glow, skin);
        if let Some(m) = self.cache.mats.get(&key) {
            return m.clone();
        }
        let [color, normal, rough] = skin_textures(self.cache, self.images, skin);
        let col = Color::srgb(p.color[0], p.color[1], p.color[2]);
        let textured = skin != Skin::Eye;
        let m = self.mats.add(StandardMaterial {
            base_color: col,
            base_color_texture: textured.then_some(color),
            normal_map_texture: textured.then_some(normal),
            metallic_roughness_texture: textured.then_some(rough),
            perceptual_roughness: skin.roughness(),
            reflectance: if skin == Skin::Eye { 0.6 } else { 0.4 },
            emissive: if p.glow { col.to_linear() * 4.0 } else { LinearRgba::BLACK },
            ..default()
        });
        self.cache.mats.insert(key, m.clone());
        m
    }

    /// A small glossy highlight for a dark eye, high on its front.
    fn glint(&mut self, p: &Part) -> Option<(Handle<Mesh>, Handle<StandardMaterial>, Transform)> {
        let dark = p.color[0] * 0.3 + p.color[1] * 0.59 + p.color[2] * 0.11 < 0.35;
        if Skin::of(&p.name) != Skin::Eye || !dark {
            return None;
        }
        let rt = self.rt;
        let (mesh, mat) = self
            .cache
            .glint
            .get_or_insert_with(|| {
                let mesh = self.meshes.add(part_mesh(Vec3::ONE, Skin::Eye, !rt));
                let mat = self.mats.add(StandardMaterial { base_color: Color::srgb(0.95, 0.95, 0.95), perceptual_roughness: 0.15, ..default() });
                (mesh, mat)
            })
            .clone();
        let s = p.size.x.min(p.size.y) * 0.34;
        let at = Vec3::new(p.size.x * 0.2, p.size.y * 0.2, -p.size.z / 2.0 - 0.003);
        Some((mesh, mat, Transform::from_translation(at).with_scale(Vec3::new(s, s, 0.004))))
    }

    /// A part's picture from its creation's model, as a mesh and material,
    /// when this game has the model and can read it.
    fn painted(&mut self, creation: &str, p: &Part) -> Option<(Handle<Mesh>, Handle<StandardMaterial>)> {
        let pic = p.paint.as_ref()?;
        let lib = self.lib;
        let images = &mut *self.images;
        let image = self
            .cache
            .pictures
            .entry((creation.to_string(), pic.file.clone(), pic.texture, pic.stamp))
            .or_insert_with(|| {
                // a player's piece keeps its picture by its id; a model's is in its creation's files
                let rgba = match crate::pieces::sheet(&pic.file).or_else(|| crate::tagpass::sheet(&pic.file)) {
                    Some(sheet) => (*sheet).clone(),
                    None => crate::model::image(lib?.list.get(creation)?.files.get(&pic.file)?, pic.texture)?,
                };
                let mut img = Image::new(
                    bevy::render::render_resource::Extent3d { width: rgba.width(), height: rgba.height(), depth_or_array_layers: 1 },
                    bevy::render::render_resource::TextureDimension::D2,
                    rgba.into_raw(),
                    bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                    bevy::asset::RenderAssetUsages::RENDER_WORLD,
                );
                img.sampler = bevy::image::ImageSampler::nearest();
                Some(images.add(img))
            })
            .clone()?;
        let tint = pic.tint.map(|t| (t * 1000.0).round() as u16);
        let mats = &mut *self.mats;
        let mat = self
            .cache
            .painted_mats
            .entry((image.id(), tint, p.glow))
            .or_insert_with(|| {
                let col = Color::srgb(pic.tint[0], pic.tint[1], pic.tint[2]);
                mats.add(StandardMaterial {
                    base_color: col,
                    base_color_texture: Some(image.clone()),
                    emissive: if p.glow { col.to_linear() * 2.0 } else { LinearRgba::BLACK },
                    emissive_texture: p.glow.then(|| image.clone()),
                    alpha_mode: AlphaMode::Mask(0.5),
                    perceptual_roughness: 0.85,
                    reflectance: 0.3,
                    ..default()
                })
            })
            .clone();
        let key = (p.size.to_array().map(|v| (v * 256.0).round().clamp(1.0, 65535.0) as u16), pic.faces.map(|f| f.map_or([u16::MAX; 4], |r| r.map(|x| (x * 4096.0).round() as u16))));
        let rt = self.rt;
        let meshes = &mut *self.meshes;
        let mesh = self.cache.painted_meshes.entry(key).or_insert_with(|| meshes.add(painted_mesh(p.size, &pic.faces, !rt))).clone();
        Some((mesh, mat))
    }

    /// A flame part's soft flame: crossed, tapering tongues in one animated
    /// material that blends in its light (the part's box is left to the ray tracer
    /// as the flame's light).
    fn flame(&mut self, p: &Part, i: usize) -> (Handle<Mesh>, Handle<StandardMaterial>) {
        let mesh = self.meshes.add(flame_mesh(p, i));
        let images = &mut *self.images;
        let mats = &mut *self.mats;
        let mat = self
            .cache
            .flame
            .get_or_insert_with(|| {
                let tex = images.add(flame_picture());
                mats.add(StandardMaterial {
                    base_color: Color::WHITE,
                    base_color_texture: Some(tex),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                })
            })
            .clone();
        (mesh, mat)
    }

    fn mesh(&mut self, p: &Part, skin: Skin) -> Handle<Mesh> {
        let key = (p.size.to_array().map(|v| (v * 256.0).round().clamp(1.0, 65535.0) as u16), skin);
        let rt = self.rt;
        let meshes = &mut *self.meshes;
        self.cache.meshes.entry(key).or_insert_with(|| meshes.add(part_mesh(p.size, skin, !rt))).clone()
    }
}

fn spawn_parts(commands: &mut Commands, e: Entity, b: &Body, drawn: &[Part], looks: &mut Looks) {
    let parts: Vec<_> = drawn
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut t = Transform::from_translation(p.at);
            pose(p, i, b.phase, &mut t);
            if let Some((mesh, mat)) = looks.painted(&b.creation, p) {
                return (mesh, mat, t, None, None);
            }
            let skin = Skin::of(&p.name);
            // a flame is drawn as soft tongues; ray traced, its box stays as the light
            if p.flame {
                let (mesh, mat) = looks.flame(p, i);
                let core = looks.rt.then(|| (looks.mesh(p, skin), looks.material(p, skin)));
                return (mesh, mat, t, None, Some(core));
            }
            (looks.mesh(p, skin), looks.material(p, skin), t, looks.glint(p), None)
        })
        .collect();
    commands.entity(e).with_children(|c| {
        for (i, (mesh, mat, t, glint, flame)) in parts.into_iter().enumerate() {
            let mut part = c.spawn((Mesh3d(mesh), MeshMaterial3d(mat), t, PartView { index: i }));
            if let Some((mesh, mat, t)) = glint {
                part.with_child((Mesh3d(mesh), MeshMaterial3d(mat), t));
            }
            if let Some(core) = flame {
                part.insert((bevy::light::NotShadowCaster, crate::render::NotRaytraced));
                if let Some((mesh, mat)) = core {
                    crate::render::trace_only(&mut part, mesh, mat);
                }
            }
        }
    });
}

/// The flame's picture: tongues of noise that run up and slide upward as it
/// repeats (`draw` moves it), its alpha the flame's body. The edges and the
/// fade at the tip are the mesh's own.
fn flame_picture() -> Image {
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
    const W: usize = 64;
    const H: usize = 128;
    fn hash(x: i32, y: i32) -> f32 {
        let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263);
        h = (h ^ (h >> 13)).wrapping_mul(1274126177);
        ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
    }
    // value noise that repeats every (px, py) cells
    fn noise(x: f32, y: f32, px: i32, py: i32) -> f32 {
        let (xi, yi) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let v = |dx: i32, dy: i32| hash((xi + dx).rem_euclid(px), (yi + dy).rem_euclid(py));
        let top = v(0, 0) + (v(1, 0) - v(0, 0)) * sx;
        let bot = v(0, 1) + (v(1, 1) - v(0, 1)) * sx;
        top + (bot - top) * sy
    }
    let mut data = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
            // tongues: tall, narrow cells, finer ones laid over
            let n = 0.55 * noise(u * 4.0, v * 3.0, 4, 3) + 0.30 * noise(u * 8.0, v * 6.0 + 3.0, 8, 6) + 0.15 * noise(u * 16.0, v * 12.0 + 7.0, 16, 12);
            let a = ((n - 0.18) / 0.40).clamp(0.0, 1.0);
            let a = a * a * (3.0 - 2.0 * a);
            let k = (0.7 + 0.5 * n).min(1.0);
            data.extend_from_slice(&[(k * 255.0) as u8, (k * 255.0) as u8, (k * 255.0) as u8, (a * 255.0) as u8]);
        }
    }
    let mut img = Image::new(
        bevy::render::render_resource::Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// A flame part's mesh: three tapering planes crossed round the part's
/// middle, tall as the part and a half over, wider at the foot, the part's
/// colour brightening toward the base and reddening toward the tip, and
/// clearer toward the tip and the edges, so the tongues have no hard sides.
/// `i` sets where its picture starts, so neighbours burn out of step.
fn flame_mesh(p: &Part, i: usize) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    const ROWS: usize = 8;
    let width = (p.size.x.max(p.size.z) * 2.8).max(0.35);
    let height = p.size.y * 2.0;
    let base = -p.size.y / 2.0;
    let c = p.color;
    let core = [c[0] + (1.0 - c[0]) * 0.55, c[1] + (0.97 - c[1]) * 0.55, c[2] + (0.7 - c[2]) * 0.55];
    let tip = [c[0].max(0.9), c[1] * 0.35, c[2] * 0.1];
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let (mut pos, mut norm, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for plane in 0..3 {
        let turn = Quat::from_rotation_y(plane as f32 * std::f32::consts::PI / 3.0);
        let seed = (i * 3 + plane) as f32;
        let u0 = (seed * 0.37).fract();
        let v0 = (seed * 0.61).fract();
        let first = pos.len() as u32;
        for r in 0..=ROWS {
            let h = r as f32 / ROWS as f32;
            let half = width / 2.0 * (1.0 - 0.8 * h.powf(1.3));
            // leaning a little off the vertical, a different way for each
            let lean = (h * 2.4 + seed).sin() * 0.12 * width * h;
            let rgb = if h < 0.3 { mix(core, c, h / 0.3) } else { mix(c, tip, (h - 0.3) / 0.7) };
            let fade = if h < 0.2 { 1.0 } else { (1.0 - (h - 0.2) / 0.8).powf(1.2) };
            for (k, edge) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
                pos.push((turn * Vec3::new(edge * half + lean, base + h * height, 0.0)).to_array());
                norm.push((turn * Vec3::Z).to_array());
                uv.push([u0 + 0.25 * (k as f32), v0 + (1.0 - h) * 0.8]);
                let a = if k == 1 { fade } else { 0.0 };
                col.push([rgb[0] * 1.25, rgb[1] * 1.15, rgb[2] * 1.1, a * 0.95]);
            }
        }
        for r in 0..ROWS as u32 {
            for k in 0..2u32 {
                let a = first + r * 3 + k;
                idx.extend_from_slice(&[a, a + 1, a + 4, a, a + 4, a + 3]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, norm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// A player's body, for other players and for you seen from behind: `net`
/// places and turns it, and `people` dresses it in its look's painted
/// parts (`skins::LOOKS`: clothes, a face with eyes, hair) and swings its
/// arms and legs as it moves.
#[derive(Component)]
pub struct Person {
    /// The look's parts, its arms and legs cut at the elbows and knees.
    parts: Vec<Part>,
    /// Which joint each part turns about, and where (`anim`).
    rig: Option<crate::anim::Rig>,
    /// Where each cut part came from, for what's hung on it (`worn`).
    origins: Vec<Option<crate::anim::Origin>>,
    anim: crate::anim::Animator,
    dressed: bool,
    last: Option<Vec3>,
    /// The look it wears (`skins::Look::key`).
    look: String,
    /// The right arm's swing (`held::Swing`), as its player digs, strikes
    /// and uses things.
    swing: crate::held::Swinging,
    /// Sitting on a mount: the seated pose, not walking in the air.
    seated: bool,
    /// Crouching (sneaking along, or holding on at an edge).
    crouching: bool,
    crouch_w: f32,
    /// In the water: swimming, not walking on it.
    swimming: bool,
    /// How far into the swimming pose it is (eased 0 to 1), how stretched
    /// out it is, and where in its stroke.
    swim_w: f32,
    swim_lean: f32,
    stroke: f32,
}

/// Where arms swing from (their shoulders) and legs (their hips).
use crate::skins::SHOULDER;

impl Person {
    pub fn new(look: &crate::skins::Look) -> Self {
        let raw = look.parts();
        let (parts, rig, origins) = match crate::anim::Rig::rigged(&raw) {
            Some(r) => (r.parts, Some(r.rig), r.origins),
            None => (raw, None, vec![]),
        };
        Self { parts, rig, origins, anim: Default::default(), dressed: false, last: None, look: look.key.to_string(), swing: Default::default(), seated: false, crouching: false, crouch_w: 0.0, swimming: false, swim_w: 0.0, swim_lean: 0.0, stroke: 0.0 }
    }

    /// Puts on another look: `people` dresses the body again (and `worn`
    /// hangs its armor on the new parts), mid-stride as it was.
    pub fn wear(&mut self, look: &crate::skins::Look) {
        if self.look != look.key {
            let (last, anim) = (self.last, std::mem::take(&mut self.anim));
            *self = Self { last, anim, ..Self::new(look) };
        }
    }

    pub fn look(&self) -> &str {
        &self.look
    }

    /// Sits on a mount (or gets down).
    pub fn sit(&mut self, on: bool) {
        if self.seated != on {
            self.seated = on;
        }
    }

    /// Crouches (or stands up).
    pub fn crouch(&mut self, on: bool) {
        self.crouching = on;
    }

    /// Swims (or gets out): the body stretches out as it moves through the
    /// water and treads it when still.
    pub fn swim(&mut self, on: bool) {
        self.swimming = on;
    }

    /// Swings the right arm, and what's in its hand.
    pub fn swing(&mut self, s: crate::held::Swing) {
        self.swing.ask(s);
    }

    /// Whether this part is the person's right hand, where `held` puts what
    /// they hold (a person faces -z, so their right is +x).
    pub fn is_right_hand(&self, p: &PartView) -> bool {
        self.parts.get(p.index).is_some_and(|q| q.name == "hand" && q.at.x > 0.0)
    }

    /// The part a part's view draws (where `worn` hangs armor).
    pub fn part(&self, p: &PartView) -> Option<&Part> {
        self.parts.get(p.index)
    }

    /// Where the part came from, when its limb was cut in two.
    pub fn origin(&self, p: &PartView) -> Option<crate::anim::Origin> {
        self.origins.get(p.index).copied().flatten()
    }
}

/// A person's right arm, as `people` draws it (its sleeve, its hand and
/// what goes round them): each part's mesh, material and where it is from
/// the shoulder. The first person view shows it for an empty hand.
pub fn right_arm(look: &crate::skins::Look, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, cache: &mut PartMaterials, rt: bool) -> Vec<(Handle<Mesh>, Handle<StandardMaterial>, Vec3)> {
    let parts = look.parts();
    let Some(hand) = parts.iter().find(|q| q.name == "hand" && q.at.x > 0.0) else { return vec![] };
    let shoulder = Vec3::new(hand.at.x, SHOULDER, hand.at.z);
    let mut looks = Looks { meshes, mats, images, cache, rt, lib: None };
    parts
        .iter()
        .filter(|q| q.leg && q.at.x > 0.0 && (q.at.y > 0.9 - crate::skins::DROP || q.name.contains("hand")))
        .map(|q| (looks.mesh(q, Skin::of(&q.name)), looks.material(q, Skin::of(&q.name)), q.at - shoulder))
        .collect()
}

/// Dresses new people and walks the rest: arms and legs swing with the
/// distance moved, settling straight when they stand.
pub fn people(
    mut commands: Commands,
    time: Res<Time>,
    mut people: Query<(Entity, &mut Person, &Transform, Option<&Children>)>,
    mut limbs: Query<(&PartView, &mut Transform), Without<Person>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<PartMaterials>,
    rt: Option<Res<crate::render::Raytraced>>,
    mut rims: Option<ResMut<Assets<crate::render::RimMaterial>>>,
    still: Option<Res<crate::held::StillSwing>>,
    held_clip: Option<Res<crate::anim::StillClip>>,
) {
    let mut looks = Looks { meshes: &mut meshes, mats: &mut mats, images: &mut images, cache: &mut cache, rt: rt.is_some_and(|r| r.0), lib: None };
    let dt = time.delta_secs().max(1e-4);
    for (e, mut p, t, children) in &mut people {
        if !p.dressed {
            p.dressed = true;
            // another look: the old one's parts go, with what hangs on them
            for c in children.into_iter().flat_map(|c| c.iter()) {
                if limbs.contains(c) {
                    commands.entity(c).despawn();
                }
            }
            commands.entity(e).remove::<crate::worn::WornDrawn>();
            let parts: Vec<_> = p
                .parts
                .iter()
                .map(|q| match looks.painted("", q) {
                    Some((mesh, mat)) => (mesh, mat, Transform::from_translation(q.at), None),
                    None => (looks.mesh(q, Skin::of(&q.name)), looks.material(q, Skin::of(&q.name)), Transform::from_translation(q.at), looks.glint(q)),
                })
                .collect();
            // with a rim of light round them, unless ray traced
            let rimmed: Vec<_> = parts
                .iter()
                .map(|(_, mat, _, _)| {
                    let rims = rims.as_deref_mut().filter(|_| !looks.rt)?;
                    let base = looks.mats.get(mat)?.clone();
                    Some(looks.cache.rims.entry(mat.id()).or_insert_with(|| rims.add(crate::render::RimMaterial { base, extension: crate::render::Rim {} })).clone())
                })
                .collect();
            commands.entity(e).with_children(|c| {
                for (i, ((mesh, mat, t, glint), rim)) in parts.into_iter().zip(rimmed).enumerate() {
                    let mut part = c.spawn((Mesh3d(mesh), t, PartView { index: i }));
                    match rim {
                        Some(rim) => part.insert(MeshMaterial3d(rim)),
                        None => part.insert(MeshMaterial3d(mat)),
                    };
                    if let Some((mesh, mat, t)) = glint {
                        part.with_child((Mesh3d(mesh), MeshMaterial3d(mat), t));
                    }
                }
            });
            continue;
        }
        let (moved, rose) = p.last.map_or((0.0, 0.0), |l| ((t.translation - l).xz().length(), t.translation.y - l.y));
        p.last = Some(t.translation);
        // a teleport isn't a step
        let teleported = moved > 2.0 || rose.abs() > 2.0;
        let (speed, vy) = if teleported { (0.0, 0.0) } else { (moved / dt, rose / dt) };
        let swing = p.swing.step(dt);
        let swing = still.as_ref().map_or(swing, |s| Some((s.0, s.1)));
        let Some(children) = children else { continue };
        let pose = p.anim.step(dt, speed, vy, true);
        let pose = held_clip.as_ref().and_then(|c| c.pose()).unwrap_or(pose);
        let Some(rig) = p.rig.clone() else { continue };
        let pose = if p.seated { rig.seated() } else { pose };
        // crouching eases in and out
        let down = if p.crouching && !p.seated && !p.swimming { 1.0 } else { 0.0 };
        p.crouch_w += (down - p.crouch_w) * (dt * 12.0).min(1.0);
        let pose = if p.crouch_w > 0.01 { pose.mix(&rig.crouch(), p.crouch_w.min(1.0)) } else { pose };
        // in the water: strokes keep time with how fast they go, the body
        // easing out flat as they pick up speed and upright as they stop
        let wanted = if p.swimming && !p.seated { 1.0 } else { 0.0 };
        p.swim_w += (wanted - p.swim_w) * (dt * 5.0).min(1.0);
        let pose = if p.swim_w > 0.002 {
            let lean_to = (speed / 1.2).clamp(0.0, 1.0);
            p.swim_lean += (lean_to - p.swim_lean) * (dt * 3.0).min(1.0);
            p.stroke = (p.stroke + dt * (2.2 + speed * 1.6)) % std::f32::consts::TAU;
            pose.mix(&rig.swim(p.stroke, p.swim_lean), p.swim_w.min(1.0))
        } else {
            pose
        };
        for c in children.iter() {
            let Ok((v, mut lt)) = limbs.get_mut(c) else { continue };
            let Some(q) = p.parts.get(v.index) else { continue };
            // the right arm (a person faces -z, so +x) swings forward and
            // across as its player uses what's in hand
            let (up, across) = swing.map_or((0.0, 0.0), |(s, t)| crate::held::arm_swing(s, t));
            let extra = Quat::from_rotation_y(across) * Quat::from_rotation_x(up);
            let (at, rot) = rig.place(v.index, q, &pose, extra);
            lt.translation = at;
            lt.rotation = rot;
        }
    }
}

/// How far each creature's own movement lifts its back (a pony's
/// stride, a turtle's stroke), by creature, so its rider's body rides it.
/// Only drawn bodies use it: a rider's view never moves with it.
#[derive(Resource, Default)]
pub struct Bounce(pub HashMap<u64, f32>);

/// Keeps the local player in the saddle. A friend's game hears where its
/// ride is twenty times a second, so there the view glides after it rather
/// than stepping (a balloon's rider would feel every step).
pub fn ride(herd: Res<Herd>, net: Option<Res<crate::net::Net>>, time: Res<Time>, mut me: ResMut<Me>) {
    if let Some(id) = me.riding {
        match herd.bodies.get(&id) {
            Some(b) => {
                let to = b.saddle();
                let mirrored = net.is_some_and(|n| matches!(n.role, crate::net::Role::Client(_)));
                me.pos = if mirrored && me.pos.distance(to) < 3.0 { me.pos.lerp(to, (time.delta_secs() * 12.0).min(1.0)) } else { to };
            }
            None => me.riding = None,
        }
    }
}

/// Draws each hitch as a line, hanging a little where it's slack.
pub fn draw_ropes(herd: Res<Herd>, mut gizmos: Gizmos) {
    for b in herd.bodies.values() {
        let Some(h) = b.hitch else { continue };
        let Some(l) = herd.bodies.get(&h.to) else { continue };
        let (from, to) = (hitch_anchor(l) + Vec3::Y * (l.half.y * 0.4), hitch_point(b) + Vec3::Y * (b.half.y * 0.4));
        let sag = if h.rigid { 0.0 } else { (h.slack + 0.1 - Vec2::new(to.x - from.x, to.z - from.z).length()).max(0.0).min(1.0) * 0.5 };
        let steps = 6;
        let mut last = from;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let p = from.lerp(to, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t));
            gizmos.line(last, p, Color::srgb(0.62, 0.45, 0.25));
            last = p;
        }
    }
}
