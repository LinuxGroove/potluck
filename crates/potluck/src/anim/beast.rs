//! Creatures that aren't people: animals, birds, bugs, fish and stranger
//! things. There are no baked clips for them, so their boxes are moved by
//! rule, from what each part is called (`leg_front_left`, `wing_right`,
//! `tail`) and where it is.
//!
//! `Rig::new` sorts a body's parts into limbs, wings, tails and so on, and
//! cuts long legs in two at the knee. `Animator` turns how a body is moving
//! into a `Pose`, and `Rig::place` puts each part where the pose has it.
//! Legs step in a gait that suits their number (four walk, trot or gallop,
//! two take turns, six or more ripple), at a pace that keeps a planted foot
//! on the same bit of ground. A body with nothing to move gets no rig.
//!
//! A creature faces -Z. Turning a part by a positive angle about X swings
//! what hangs below its pivot forward.

use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

use crate::creatures::Part;

/// A leg at least this tall bends at a knee.
const KNEE_FROM: f32 = 0.25;
/// How far a leg swings each way at an easy pace, and the furthest it
/// stretches when hurrying, in radians.
const SWING: f32 = 0.42;
const SWING_MOST: f32 = 0.7;
/// The slowest and quickest a gait steps, in strides a second.
const STRIDES: (f32, f32) = (0.7, 3.2);
/// How far a knee folds as its foot comes forward.
const FOLD: f32 = 0.85;
/// Under this ground speed (blocks a second) a body is standing.
const STILL: f32 = 0.15;

/// A leg: its hip, how long it is, where its knee is (if it has one), and
/// where it stands among the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Limb {
    pub hip: Vec3,
    pub knee: Option<Vec3>,
    pub length: f32,
    pub right: bool,
    /// In the front half of the body.
    pub front: bool,
    /// Counted from the front on its own side.
    pub row: usize,
    /// Reaches out sideways, as a spider's does, rather than down.
    pub splayed: bool,
}

/// How a body's legs go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gait {
    None,
    /// Four legs: a walk, a trot, a gallop.
    Four,
    /// Two legs taking turns.
    Two,
    /// Back legs that push together (a frog's).
    Hop,
    /// Six legs or more, rippling.
    Many,
}

/// Which way a wing is thinnest, and so how it flaps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wing {
    /// Flat: it beats up and down.
    Flat,
    /// Upright, facing ahead: it fans forward and back.
    Fan,
    /// Folded along the side (a hen's): it only flutters now and then.
    Folded,
}

/// What a part is, as far as moving it goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Body,
    /// The head and what's on it, turning at the neck.
    Head,
    /// An ear, on the head, that twitches about its root.
    Ear { right: bool, root: Vec3 },
    /// A jointed leg, or the half of one below the knee.
    Leg { limb: usize, lower: bool },
    /// One slab standing for a whole side's legs (a crab's).
    Slab { root: Vec3 },
    /// An arm that swings from its shoulder, on a body with no humanoid legs.
    Arm { right: bool, root: Vec3 },
    Wing { right: bool, kind: Wing, root: Vec3 },
    /// A tail, swaying from its front, or one hanging down, swishing.
    Tail { hangs: bool, root: Vec3 },
    /// A fish's fin or a turtle's flipper.
    Fin { right: bool, front: bool, root: Vec3 },
    /// Something trailing underneath, waving.
    Trail { root: Vec3, n: u32 },
    Claw { right: bool, root: Vec3 },
    Wheel { radius: f32 },
    /// Floating beside the body (a frost wisp's shards).
    Drift { right: bool },
}

/// A body's parts sorted into what moves, and how.
#[derive(Clone, Debug)]
pub struct Rig {
    pub roles: Vec<Role>,
    pub limbs: Vec<Limb>,
    pub gait: Gait,
    /// Where the head turns.
    pub neck: Vec3,
    /// It has a beak or a bill: it pecks, and its head bobs as it walks.
    pub bird: bool,
    /// Wobbles as it goes (a jelly), or pulses (a jellyfish's bell).
    pub soft: bool,
    /// Snakes through the water, head to tail.
    pub winds: bool,
    /// Has fins or flippers, and swims.
    pub swimmer: bool,
    /// Hangs in the air, bobbing (told by the creature's kind).
    pub flies: bool,
    /// A bird that flies: its legs fold back under it in the air and stop
    /// walking (set by the creature's kind, as `flies` is).
    pub tucks: bool,
    /// How far the wings reach across, tip to tip (0 with none): bigger
    /// wings beat slower.
    pub span: f32,
    /// What the whole body pitches about in an attack.
    pub middle: Vec3,
}

/// A body's parts with its long legs cut at the knee, and their rig.
pub struct Rigged {
    pub rig: Rig,
    pub parts: Vec<Part>,
}

/// Whether one of a part name's words (`leg_front_left`) is one of these.
fn word(name: &str, any: &[&str]) -> bool {
    name.split(['_', ' ']).any(|w| any.contains(&w))
}

/// A part that steps: one marked as a leg that isn't named as something
/// else that moves (wings, tails and fins are often marked too, as are the
/// pieces of a body that winds).
fn is_leg(p: &Part) -> bool {
    const OTHERS: [&str; 12] = ["wing", "wings", "tail", "fin", "flipper", "claw", "pincer", "trail", "weed", "arm", "shard", "wheel"];
    p.leg && !word(&p.name, &OTHERS) && !matches!(p.name.as_str(), "arms" | "neck" | "back")
}

/// The highest and lowest points of a part.
fn top(p: &Part) -> f32 {
    p.at.y + p.size.y / 2.0
}

fn bottom(p: &Part) -> f32 {
    p.at.y - p.size.y / 2.0
}

/// The legs these parts make, and which leg each part is on: parts on the
/// same side at about the same place front to back are one leg.
fn limbs(parts: &[Part]) -> (Vec<Limb>, Vec<Option<usize>>) {
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut of = vec![None; parts.len()];
    for (i, p) in parts.iter().enumerate() {
        if !is_leg(p) || word(&p.name, &["legs"]) || p.at.x.abs() <= 0.03 {
            continue;
        }
        let near = |g: &Vec<usize>| g.iter().any(|&j| (parts[j].at.x > 0.0) == (p.at.x > 0.0) && (parts[j].at.z - p.at.z).abs() < 0.12 && (parts[j].at.x - p.at.x).abs() < 0.35);
        let g = match groups.iter().position(near) {
            Some(g) => g,
            None => {
                groups.push(vec![]);
                groups.len() - 1
            }
        };
        groups[g].push(i);
        of[i] = Some(g);
    }
    let mid = {
        let z = groups.iter().map(|g| parts[g[0]].at.z);
        (z.clone().fold(f32::MAX, f32::min) + z.fold(f32::MIN, f32::max)) / 2.0
    };
    let mut out: Vec<Limb> = groups
        .iter()
        .map(|g| {
            let high = g.iter().map(|&i| top(&parts[i])).fold(f32::MIN, f32::max);
            let low = g.iter().map(|&i| bottom(&parts[i])).fold(f32::MAX, f32::min);
            // the part that reaches highest is the leg's upper end
            let upper = &parts[*g.iter().max_by(|&&a, &&b| top(&parts[a]).total_cmp(&top(&parts[b])).then(parts[b].at.x.abs().total_cmp(&parts[a].at.x.abs()))).expect("a limb has parts")];
            let right = upper.at.x > 0.0;
            // reaching out sideways: wider than it's tall, or a thin one
            // joined to a foot further out
            let splayed = upper.size.x > upper.size.y * 2.0 && upper.size.x > upper.size.z * 2.0;
            let hip = if splayed {
                Vec3::new(upper.at.x - upper.at.x.signum() * upper.size.x / 2.0, upper.at.y, upper.at.z)
            } else {
                Vec3::new(upper.at.x, high, upper.at.z)
            };
            let length = (high - low).max(0.02);
            // a painted model's picture is of the whole box, so it isn't cut
            let painted = g.iter().any(|&i| parts[i].paint.is_some());
            let knee = (!splayed && !painted && length >= KNEE_FROM).then(|| Vec3::new(hip.x, (high + low) / 2.0, hip.z));
            Limb { hip, knee, length, right, front: upper.at.z < mid, row: 0, splayed }
        })
        .collect();
    for i in 0..out.len() {
        out[i].row = out.iter().filter(|o| o.right == out[i].right && o.hip.z < out[i].hip.z).count();
    }
    (out, of)
}

impl Rig {
    /// Sorts a body's parts and cuts its long legs at the knees, or says
    /// there's nothing on it to move.
    pub fn new(parts: &[Part], flies: bool) -> Option<Rigged> {
        let (limbs, of) = limbs(parts);
        let gait = match limbs.len() {
            0 => Gait::None,
            2 if parts.iter().any(|p| is_leg(p) && word(&p.name, &["back"])) => Gait::Hop,
            4 => Gait::Four,
            n if n >= 6 => Gait::Many,
            _ => Gait::Two,
        };
        // a head is a part that's called one; eyes on a jelly or the claws
        // of a crab are marked as head too, and stay where they are
        let heads = |w: &[&str]| parts.iter().filter(|p| p.head && word(&p.name, w)).max_by(|a, b| a.size.element_product().total_cmp(&b.size.element_product()));
        let (neck_part, head_part) = (heads(&["neck"]), heads(&["head", "face"]));
        let neck = match (neck_part, head_part) {
            (Some(n), _) => Vec3::new(0.0, bottom(n) + 0.08, n.at.z + n.size.z * 0.2),
            (None, Some(h)) => Vec3::new(0.0, h.at.y - h.size.y * 0.2, h.at.z + h.size.z * 0.35),
            _ => Vec3::ZERO,
        };
        let has_head = neck_part.is_some() || head_part.is_some();
        // the front end of the tail, which all of it turns about
        let tails = || parts.iter().filter(|p| word(&p.name, &["tail"]));
        let tail_root = tails().min_by(|a, b| (a.at.z - a.size.z / 2.0).total_cmp(&(b.at.z - b.size.z / 2.0))).map(|p| {
            let hangs = p.size.y > p.size.z * 1.5;
            let at = if hangs { Vec3::new(0.0, top(p), p.at.z) } else { Vec3::new(0.0, p.at.y, p.at.z - p.size.z / 2.0) };
            (hangs, at)
        });
        let mut trails = 0;
        let mut out = vec![];
        let mut roles = vec![];
        for (i, p) in parts.iter().enumerate() {
            let right = p.at.x > 0.0;
            let side = if p.at.x.abs() <= 0.03 { 0.0 } else { p.at.x.signum() };
            // the edge of a part nearest the body
            let inner = Vec3::new(p.at.x - side * p.size.x / 2.0, p.at.y, p.at.z);
            let high = Vec3::new(p.at.x, top(p), p.at.z);
            if let Some(l) = of[i] {
                let limb = &limbs[l];
                match limb.knee {
                    Some(k) if top(p) > k.y + 0.01 && bottom(p) < k.y - 0.01 => {
                        for lower in [false, true] {
                            let (hi, lo) = if lower { (k.y, bottom(p)) } else { (top(p), k.y) };
                            let mut half = p.clone();
                            half.size.y = hi - lo;
                            half.at.y = (hi + lo) / 2.0;
                            out.push(half);
                            roles.push(Role::Leg { limb: l, lower });
                        }
                    }
                    k => {
                        out.push(p.clone());
                        roles.push(Role::Leg { limb: l, lower: k.is_some_and(|k| top(p) <= k.y + 0.01) });
                    }
                }
                continue;
            }
            let role = if word(&p.name, &["wing", "wings"]) && side != 0.0 {
                let s = p.size;
                let kind = if p.flame || (s.y <= s.x && s.y <= s.z) {
                    Wing::Flat
                } else if s.z <= s.x {
                    Wing::Fan
                } else {
                    Wing::Folded
                };
                // a flame burning on a wing turns about the wing's own shoulder, not its own edge
                let shoulder = parts.iter().filter(|q| !q.flame && word(&q.name, &["wing", "wings"]) && q.at.x * side > 0.0).map(|q| (q.at.x.abs() - q.size.x / 2.0).max(0.0)).fold(f32::MAX, f32::min);
                let root = if kind == Wing::Folded {
                    Vec3::new(p.at.x - side * p.size.x / 2.0, top(p), p.at.z)
                } else if p.flame && shoulder < f32::MAX {
                    Vec3::new(side * shoulder, p.at.y, p.at.z)
                } else if kind != Wing::Folded && shoulder < f32::MAX {
                    // a wing made of several panels (an arm bone and its
                    // membrane) beats as one, all of it about the shoulder,
                    // not each panel about its own edge, which tears it apart
                    let group: Vec<&Part> = parts.iter().filter(|q| !q.flame && word(&q.name, &["wing", "wings"]) && q.at.x * side > 0.0).collect();
                    let n = group.len() as f32;
                    Vec3::new(side * shoulder, group.iter().map(|q| q.at.y).sum::<f32>() / n, group.iter().map(|q| q.at.z).sum::<f32>() / n)
                } else {
                    inner
                };
                Role::Wing { right, kind, root }
            } else if (word(&p.name, &["flipper"]) || (p.leg && word(&p.name, &["fin"]))) && side != 0.0 {
                Role::Fin { right, front: p.at.z < 0.1, root: inner }
            } else if let (true, Some((hangs, root))) = (word(&p.name, &["tail"]), tail_root) {
                Role::Tail { hangs, root }
            } else if word(&p.name, &["wheel"]) {
                Role::Wheel { radius: (p.size.y / 2.0).max(0.05) }
            } else if p.leg && word(&p.name, &["legs"]) && side != 0.0 {
                Role::Slab { root: Vec3::new(inner.x, top(p), p.at.z) }
            } else if word(&p.name, &["trail", "weed"]) || (p.leg && word(&p.name, &["arms"])) {
                trails += 1;
                Role::Trail { root: high, n: trails }
            } else if word(&p.name, &["claw", "pincer"]) && side != 0.0 && (p.leg || p.head) {
                // both pieces of a claw turn about where it joins
                let root = parts.iter().filter(|q| word(&q.name, &["claw"]) && (q.at.x > 0.0) == right).map(|q| Vec3::new(q.at.x, q.at.y, q.at.z + q.size.z / 2.0)).next();
                Role::Claw { right, root: root.unwrap_or(p.at) }
            } else if p.leg && word(&p.name, &["arm"]) && side != 0.0 {
                Role::Arm { right, root: high }
            } else if p.leg && word(&p.name, &["shard"]) {
                Role::Drift { right }
            } else if p.head && has_head && word(&p.name, &["ear"]) && side != 0.0 {
                Role::Ear { right, root: Vec3::new(inner.x, bottom(p), p.at.z) }
            } else if p.head && has_head {
                Role::Head
            } else {
                Role::Body
            };
            out.push(p.clone());
            roles.push(role);
        }
        let any = |w: &[&str]| parts.iter().any(|p| word(&p.name, w));
        let soft = any(&["jelly", "bell"]);
        let swimmer = roles.iter().any(|r| matches!(r, Role::Fin { .. }));
        let winds = parts.iter().any(|p| p.leg && p.name == "neck") && any(&["tail"]);
        let moves = soft || winds || flies || roles.iter().any(|r| !matches!(r, Role::Body));
        let bird = gait == Gait::Two && any(&["beak", "bill"]);
        let span = 2.0 * parts.iter().filter(|p| word(&p.name, &["wing", "wings"])).map(|p| p.at.x.abs() + p.size.x / 2.0).fold(0.0, f32::max);
        let body = parts.iter().filter(|p| word(&p.name, &["body"])).map(|p| p.at).next();
        let tall = parts.iter().map(top).fold(0.0, f32::max);
        let middle = body.unwrap_or(Vec3::new(0.0, tall / 2.0, 0.0));
        moves.then(|| Rigged { rig: Rig { roles, limbs, gait, neck, bird, soft, winds, swimmer, flies, tucks: false, span, middle }, parts: out })
    }

    /// Where part `i` (of the rigged parts) goes in `pose`, how it turns
    /// and how it's stretched.
    pub fn place(&self, i: usize, part: &Part, pose: &Pose) -> (Vec3, Quat, Vec3) {
        let about = |root: Vec3, turn: Quat| (root + turn * (part.at - root), turn);
        let side = |right: bool| if right { 1.0 } else { -1.0 };
        let head = || {
            let turn = Quat::from_rotation_y(pose.look) * Quat::from_rotation_x(pose.nod);
            (self.neck + turn * (part.at - self.neck) + Vec3::Z * pose.bob_head, turn)
        };
        let (mut at, mut turn) = match self.roles[i] {
            Role::Body => (part.at, Quat::IDENTITY),
            Role::Head => head(),
            Role::Ear { right, root } => {
                let (at, turn) = head();
                let twitch = Quat::from_rotation_z(-side(right) * pose.ear);
                let root = self.neck + turn * (root - self.neck) + Vec3::Z * pose.bob_head;
                (root + turn * twitch * turn.inverse() * (at - root), turn * twitch)
            }
            Role::Leg { limb, lower } => {
                let l = &self.limbs[limb];
                let p = pose.legs.get(limb).copied().unwrap_or_default();
                let lift = Vec3::Y * p.lift;
                if l.splayed || (self.gait == Gait::Many && l.knee.is_none()) {
                    // a spider's leg sweeps fore and aft and lifts at the end
                    let turn = Quat::from_rotation_y(side(l.right) * p.upper) * Quat::from_rotation_z(side(l.right) * p.sweep_up);
                    about(l.hip, turn)
                } else {
                    let upper = Quat::from_rotation_x(p.upper);
                    match l.knee.filter(|_| lower) {
                        Some(k) => {
                            let low = Quat::from_rotation_x(p.lower);
                            let knee = l.hip + upper * (k - l.hip);
                            (knee + low * (part.at - k) + lift, low)
                        }
                        None => (l.hip + upper * (part.at - l.hip) + lift, upper),
                    }
                }
            }
            Role::Slab { root, .. } => about(root, Quat::from_rotation_z(pose.slab)),
            Role::Arm { right, root } => about(root, Quat::from_rotation_x(side(right) * pose.arm)),
            Role::Wing { right, kind, root } => about(
                root,
                match kind {
                    // swept back toward the tail, then beating
                    Wing::Flat => Quat::from_rotation_y(-side(right) * pose.sweep) * Quat::from_rotation_z(side(right) * pose.flap),
                    Wing::Fan => Quat::from_rotation_y(side(right) * pose.flap),
                    Wing::Folded => Quat::from_rotation_z(side(right) * pose.flutter),
                },
            ),
            Role::Tail { hangs, root } => about(root, if hangs { Quat::from_rotation_z(pose.wag * 0.7) } else { Quat::from_rotation_y(pose.wag) }),
            Role::Fin { right, front, root } => {
                let beat = if front { pose.fin } else { -pose.fin };
                about(root, Quat::from_rotation_y(side(right) * beat * 0.7) * Quat::from_rotation_z(side(right) * beat))
            }
            Role::Trail { root, n } => {
                let t = pose.drift + n as f32 * 1.7;
                about(root, Quat::from_rotation_x(t.sin() * pose.wave) * Quat::from_rotation_z((t * 0.8).cos() * pose.wave))
            }
            Role::Claw { right, root } => about(root, Quat::from_rotation_y(side(right) * pose.pinch)),
            Role::Wheel { .. } => (part.at, Quat::from_rotation_x(pose.wheel)),
            Role::Drift { right } => (part.at + Vec3::Y * (pose.drift * 1.3 + if right { PI } else { 0.0 }).sin() * pose.wave * 0.2, Quat::IDENTITY),
        };
        let scale = Vec3::new(pose.wide, pose.tall, pose.wide);
        at *= scale;
        if pose.wind != 0.0 {
            // a wave running down the body, bigger toward the tail
            let k = ((at.z + 0.7) * 0.8).clamp(0.1, 1.4);
            let phase = pose.wind_phase - at.z * 4.5;
            at.x += phase.sin() * pose.wind * k;
            turn = Quat::from_rotation_y(-phase.cos() * pose.wind * k * 3.0) * turn;
        }
        if pose.pitch != 0.0 {
            let pitch = Quat::from_rotation_x(pose.pitch);
            at = self.middle + pitch * (at - self.middle);
            turn = pitch * turn;
        }
        let yaw = Quat::from_rotation_y(pose.yaw);
        (yaw * at + pose.root, yaw * turn, scale)
    }
}

/// One leg's moment: the swing at the hip and of the shin, how far it's
/// lifted, and (a spider's) how far it's raised.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct LegPose {
    pub upper: f32,
    pub lower: f32,
    pub lift: f32,
    pub sweep_up: f32,
}

/// Where everything is at one moment. `Pose::default()` is the body as
/// built.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub root: Vec3,
    pub yaw: f32,
    pub legs: Vec<LegPose>,
    pub look: f32,
    pub nod: f32,
    pub bob_head: f32,
    pub ear: f32,
    pub slab: f32,
    pub arm: f32,
    pub flap: f32,
    pub flutter: f32,
    pub wag: f32,
    pub fin: f32,
    pub drift: f32,
    pub wave: f32,
    pub pinch: f32,
    pub wheel: f32,
    pub tall: f32,
    pub wide: f32,
    pub wind: f32,
    pub wind_phase: f32,
    /// The nose up (or, less than 0, down), in an attack.
    pub pitch: f32,
    /// Flat wings swept back toward the tail.
    pub sweep: f32,
}

impl Default for Pose {
    fn default() -> Pose {
        Pose { root: Vec3::ZERO, yaw: 0.0, legs: vec![], look: 0.0, nod: 0.0, bob_head: 0.0, ear: 0.0, slab: 0.0, arm: 0.0, flap: 0.0, flutter: 0.0, wag: 0.0, fin: 0.0, drift: 0.0, wave: 0.0, pinch: 0.0, wheel: 0.0, tall: 1.0, wide: 1.0, wind: 0.0, wind_phase: 0.0, pitch: 0.0, sweep: 0.0 }
    }
}

impl Pose {
    /// Lays one of a creature's moves (`creatures::ACTS`) over how it's
    /// going, `t` seconds into `secs` of it; any other name changes nothing.
    pub fn attack(&mut self, name: &str, t: f32, secs: f32) {
        if t < 0.0 || t > secs {
            return;
        }
        // eased in at once and out at the end
        let k = (t / 0.18).min((secs - t) / 0.22).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let to = |v: &mut f32, goal: f32| *v += (goal - *v) * k;
        match name {
            // nose down, wings laid back, talons reaching forward
            "dive" => {
                to(&mut self.pitch, -0.75);
                to(&mut self.sweep, 1.05);
                to(&mut self.flap, 0.35 + 0.04 * (t * 26.0).sin());
                to(&mut self.nod, 0.45);
                to(&mut self.wag, 0.0);
                for l in &mut self.legs {
                    to(&mut l.upper, 0.85);
                    to(&mut l.lower, 0.55);
                }
            }
            // rears back with wings high, then rakes down and forward
            "claw" => {
                let u = (t / secs.max(0.01)).clamp(0.0, 1.0);
                let strike = ((u - 0.35) / 0.25).clamp(0.0, 1.0);
                to(&mut self.pitch, 0.6 - 0.9 * strike);
                to(&mut self.flap, 0.95 - 1.5 * strike);
                to(&mut self.nod, 0.25 - 0.9 * strike);
                to(&mut self.pinch, 0.9 - 1.1 * strike);
                to(&mut self.arm, 1.3 - 2.4 * strike);
                for (i, l) in self.legs.iter_mut().enumerate() {
                    let each = 1.0 - 0.25 * (i % 2) as f32;
                    to(&mut l.upper, (1.5 - 1.2 * strike) * each);
                    to(&mut l.lower, (0.4 + 0.5 * strike) * each);
                }
            }
            // braced, wings held wide, head thrust out and down
            "breathe" => {
                to(&mut self.pitch, 0.22);
                to(&mut self.flap, 0.4 + 0.12 * (t * 9.0).sin());
                to(&mut self.sweep, -0.2);
                to(&mut self.nod, -0.55 + 0.04 * (t * 31.0).sin());
                to(&mut self.bob_head, -0.35);
                to(&mut self.look, 0.0);
            }
            // lands hard: wings thrown down and forward, body squashed
            "slam" => {
                to(&mut self.pitch, -0.25);
                to(&mut self.flap, -0.7);
                to(&mut self.sweep, -0.55);
                to(&mut self.tall, 0.85);
                to(&mut self.wide, 1.08);
                for l in &mut self.legs {
                    to(&mut l.upper, 0.45);
                    to(&mut l.lower, -0.5);
                }
            }
            _ => {}
        }
    }
}

/// Where a leg is `u` of the way through its stride (0 to 1), on the ground
/// for the first `duty` of it: how far forward (-1 to 1), and how high it's
/// brought as it comes forward again (0 to 1).
pub fn step_at(u: f32, duty: f32) -> (f32, f32) {
    let u = u.rem_euclid(1.0);
    if u < duty {
        // planted, going back at one speed
        (1.0 - 2.0 * u / duty, 0.0)
    } else {
        let s = (u - duty) / (1.0 - duty);
        (-1.0 + 2.0 * s * s * (3.0 - 2.0 * s), (PI * s).sin())
    }
}

/// When each of four legs starts its stride (back left, front left, back
/// right, front right) and how much of it each is on the ground, for a
/// walk (0), a trot (1) and a gallop (2), and between them.
fn four(pace: f32) -> ([f32; 4], f32) {
    const GAITS: [([f32; 4], f32); 3] = [([0.0, 0.25, 0.5, 0.75], 0.68), ([0.0, 0.5, 0.5, 1.0], 0.52), ([0.0, 0.5, 0.12, 0.62], 0.42)];
    let a = (pace.floor() as usize).min(1);
    let k = (pace - a as f32).clamp(0.0, 1.0);
    let (x, y) = (GAITS[a], GAITS[a + 1]);
    (std::array::from_fn(|i| x.0[i] + (y.0[i] - x.0[i]) * k), x.1 + (y.1 - x.1) * k)
}

/// A smooth wandering number from -1 to 1 that never quite repeats.
fn wander(t: f32) -> f32 {
    (t.sin() + (t * 0.43 + 1.3).sin() + (t * 0.21 + 4.1).sin()) / 3.0
}

/// 0 to 1 and back over `long` seconds, once every `every`.
fn now_and_then(t: f32, every: f32, long: f32) -> f32 {
    let u = t.rem_euclid(every) / long;
    if u < 1.0 {
        (PI * u).sin()
    } else {
        0.0
    }
}

/// Moves a body on from how it's going.
#[derive(Clone, Debug, Default)]
pub struct Animator {
    /// Seconds it's been going, from a start of its own, so two alike don't
    /// move as one.
    time: f32,
    /// How far through its stride it is.
    stride: f32,
    speed: f32,
    rise: f32,
    /// How much it's walking (0 standing, 1 under way).
    going: f32,
    /// How long it's stood.
    stood: f32,
    pace: f32,
    wheel: f32,
    swim: f32,
    /// How far off the ground it is (0 on it, 1 aloft), eased.
    aloft: f32,
}

impl Animator {
    pub fn new(seed: u64) -> Animator {
        let u = (seed as f64 * 0.618_033_988_75).fract() as f32;
        Animator { time: u * 60.0, stride: u, ..Default::default() }
    }

    /// Says whether the body is off the ground, for fliers that tuck their
    /// legs; it eases in and out over a moment.
    pub fn set_aloft(&mut self, aloft: bool, dt: f32) {
        self.aloft += (f32::from(aloft) - self.aloft) * (dt * 6.0).min(1.0);
    }

    /// Steps `dt` seconds for a body going `speed` blocks a second along
    /// the ground and `rise` up, and returns its pose.
    pub fn step(&mut self, rig: &Rig, dt: f32, speed: f32, rise: f32) -> Pose {
        self.time += dt;
        let ease = |k: f32| (dt * k).min(1.0);
        self.speed += (speed - self.speed) * ease(8.0);
        self.rise += (rise - self.rise) * ease(12.0);
        let moving = self.speed > STILL;
        self.going += (f32::from(moving) - self.going) * ease(7.0);
        self.stood = if moving { 0.0 } else { self.stood + dt };
        // legs: how long they are sets the stride
        let length = rig.limbs.iter().map(|l| if l.splayed { 0.3 } else { l.length }).sum::<f32>() / rig.limbs.len().max(1) as f32;
        let want = if rig.gait == Gait::Four {
            if self.speed > 4.2 && length < 1.0 {
                2.0
            } else if self.speed > 1.2 + 2.5 * length {
                1.0
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.pace += (want - self.pace).clamp(-dt * 3.0, dt * 3.0);
        let (_, duty) = self.gait_at(rig);
        let (strides, swing) = cadence(self.speed, length.max(0.05), duty);
        if moving {
            self.stride = (self.stride + dt * strides).rem_euclid(1.0);
        }
        self.swim += dt * (2.5 + 3.0 * self.speed.min(4.0));
        let radius = rig.roles.iter().find_map(|r| if let Role::Wheel { radius } = r { Some(*radius) } else { None });
        if let Some(r) = radius {
            // no faster than a square wheel can be seen to turn
            self.wheel = (self.wheel - (self.speed / r).min(8.0) * dt).rem_euclid(TAU);
        }
        self.pose(rig, swing)
    }

    /// The pose held `t` of the way through a walk or a run, or `t` times
    /// twelve seconds into standing, for a shot (`--clip=walk:0.25`).
    pub fn still(rig: &Rig, name: &str, t: f32, top_speed: f32) -> Pose {
        let speed = match name {
            "walk" => top_speed * 0.55,
            "run" => top_speed,
            _ => 0.0,
        };
        let moving = speed > STILL;
        let mut a = Animator { time: if moving { t } else { t * 12.0 }, stride: t, speed, going: f32::from(moving), stood: if moving { 0.0 } else { 60.0 }, swim: t * TAU, ..Default::default() };
        let length = rig.limbs.iter().map(|l| if l.splayed { 0.3 } else { l.length }).sum::<f32>() / rig.limbs.len().max(1) as f32;
        a.pace = if rig.gait == Gait::Four && speed > 1.2 + 2.5 * length { 1.0 } else { 0.0 };
        let (_, duty) = a.gait_at(rig);
        let swing = cadence(speed, length.max(0.05), duty).1;
        a.pose(rig, swing)
    }

    /// When each leg's stride starts, and how much of it is on the ground.
    fn gait_at(&self, rig: &Rig) -> (Vec<f32>, f32) {
        let (offsets, duty) = match rig.gait {
            Gait::Four => {
                let (o, duty) = four(self.pace);
                // back left, front left, back right, front right
                (rig.limbs.iter().map(|l| o[usize::from(l.right) * 2 + usize::from(l.front)]).collect(), duty)
            }
            Gait::Many => (rig.limbs.iter().map(|l| if (l.row + usize::from(l.right)) % 2 == 0 { 0.0 } else { 0.5 }).collect(), 0.55),
            Gait::Hop => (vec![0.0; rig.limbs.len()], 0.5),
            _ => (rig.limbs.iter().map(|l| if l.right { 0.5 } else { 0.0 }).collect(), 0.62),
        };
        (offsets, duty)
    }

    fn pose(&self, rig: &Rig, swing: f32) -> Pose {
        let t = self.time;
        let (going, still) = (self.going, 1.0 - self.going);
        let air = ((self.rise.abs() - 0.8) / 2.0).clamp(0.0, 1.0);
        let mut p = Pose::default();
        let (offsets, duty) = self.gait_at(rig);
        let mut sunk = (0.0, 0);
        for (l, offset) in rig.limbs.iter().zip(offsets) {
            let (fore, up) = step_at(self.stride - offset, duty);
            let mut leg = LegPose::default();
            if rig.gait == Gait::Hop {
                // pushed out behind in the air, and a little paddle on foot
                leg.upper = -0.7 * air;
                leg.lift = 0.05 * up * going * (1.0 - air);
                leg.lower = leg.upper;
            } else if l.splayed || (rig.gait == Gait::Many && l.knee.is_none()) {
                leg.upper = 0.32 * fore * going;
                leg.sweep_up = 0.3 * up * going;
            } else {
                leg.upper = swing * fore * going;
                let fold = FOLD * (swing / SWING).min(1.0) * up * going;
                // a front leg and a bird's fold the foot back; a hind leg's
                // hock folds the other way
                leg.lower = leg.upper + if rig.gait == Gait::Four && !l.front { 0.6 * fold } else { -fold };
                if l.knee.is_none() {
                    leg.lift = up * going * (l.length * 0.6).min(0.07);
                } else if up == 0.0 {
                    sunk = (sunk.0 + l.length * (1.0 - leg.upper.cos()), sunk.1 + 1);
                }
            }
            if rig.tucks && self.aloft > 0.0 {
                // folded back under the tail, no stride in it
                let k = self.aloft;
                leg = LegPose { upper: leg.upper + (-0.95 - leg.upper) * k, lower: leg.lower + (-1.9 - leg.lower) * k, lift: leg.lift * (1.0 - k), sweep_up: 0.0 };
                sunk = (sunk.0 * (1.0 - k), sunk.1);
            }
            p.legs.push(leg);
        }
        // the body comes down so planted feet stay on the ground
        if sunk.1 > 0 {
            p.root.y -= sunk.0 / sunk.1 as f32;
        }
        let stride = self.stride * TAU;
        if rig.neck != Vec3::ZERO {
            p.look = 0.35 * wander(t * 0.7) * (0.3 + 0.7 * still);
            p.nod = 0.07 * wander(t * 0.9 + 7.0);
            if rig.bird {
                p.bob_head = 0.035 * (stride * 2.0).sin() * going;
                // pecking at the ground, a few dips at a time
                if self.stood > 1.0 && now_and_then(t, 5.3, 1.6) > 0.0 {
                    let dip = (t * 11.0).sin().max(0.0);
                    p.nod = -0.85 * dip * now_and_then(t, 5.3, 1.6).min(0.7) / 0.7;
                    p.look *= 0.3;
                }
            } else {
                p.nod += 0.05 * (stride * 2.0).sin() * going;
                // grazing: the head goes down for a while after standing
                if rig.gait == Gait::Four && self.stood > 2.0 {
                    let down = (now_and_then(t, 13.0, 5.0) * 2.5).min(1.0) * ((self.stood - 2.0).min(1.0));
                    p.nod += (-0.5 - p.nod) * down + 0.05 * (t * 9.0).sin() * down;
                    p.look *= 1.0 - down;
                }
            }
            p.ear = 0.45 * now_and_then(t * 1.0 + 1.7, 4.1, 0.25);
        }
        p.wag = if rig.swimmer || rig.winds {
            0.5 * self.swim.sin() * (0.4 + 0.6 * self.speed.min(1.0))
        } else {
            0.22 * (t * 2.6).sin() * still * (0.3 + 0.7 * wander(t * 0.5).abs()) + 0.3 * (t * 9.0).sin() * going
        };
        p.fin = 0.4 * (self.swim * 0.9).sin() * (0.5 + 0.5 * self.speed.min(1.0));
        if rig.swimmer && !rig.winds && rig.gait == Gait::None {
            p.yaw = -0.09 * self.swim.sin() * self.speed.min(1.0);
        }
        if rig.winds {
            p.wind = 0.05 + 0.05 * self.speed.min(1.0);
            p.wind_phase = self.swim;
        }
        // wings: quicker the smaller they are
        let wide = rig.roles.iter().zip(0..).find_map(|(r, i)| matches!(r, Role::Wing { kind: Wing::Flat | Wing::Fan, .. }).then_some(i));
        if wide.is_some() {
            // a songbird's beat is quick; big wings beat slowly, a little
            // deeper, and hang out between beats like a soaring bird's
            let big = ((rig.span - 1.5) / 4.5).clamp(0.0, 1.0);
            let beat = 7.5 - 6.2 * big;
            let soar = if big > 0.0 { big * 0.5 * (0.5 + 0.5 * (t * TAU * 0.11).sin()) } else { 0.0 };
            p.flap = (0.65 + 0.15 * big) * (t * TAU * beat).sin() * (1.0 - soar) + 0.1;
        }
        let startle = air.max(if self.speed > 2.4 { 1.0 } else { 0.0 }).max(if self.stood > 0.5 { now_and_then(t + 2.0, 8.7, 0.9) } else { 0.0 });
        p.flutter = startle * (0.55 + 0.55 * (t * TAU * 6.0).sin());
        p.slab = 0.28 * (stride * 2.0).sin() * going;
        p.arm = 0.55 * stride.sin() * going + 0.05 * (t * 1.6).sin() * still;
        p.drift = t * (2.2 + self.speed);
        p.wave = 0.22 + 0.12 * self.speed.min(1.0);
        p.pinch = 0.45 * now_and_then(t, 2.9, 0.35) + 0.45 * now_and_then(t + 0.5, 2.9, 0.35);
        p.wheel = self.wheel;
        if rig.soft {
            // a jelly wobbles, stretching as it leaves the ground and
            // squashing as it moves; its sides give what its height takes
            let wobble = 0.05 * (t * 5.0).sin() * (0.4 + going) + 0.07 * (stride * 2.0).sin() * going;
            p.tall = (1.0 + wobble + (self.rise * 0.05).clamp(-0.18, 0.18)).clamp(0.78, 1.25);
            p.wide = p.tall.sqrt().recip();
        }
        if rig.flies {
            p.root.y += 0.05 * (t * 2.3).sin();
        } else if rig.gait == Gait::None && !rig.soft && !rig.swimmer && !rig.winds {
            // sliding along with no legs: it sways as it goes
            p.root.y += 0.025 * (stride * 2.0).sin().abs() * going;
        }
        p
    }
}

/// How many strides a second a body takes at `speed`, and how far each leg
/// swings, so that a planted foot (on the ground for `duty` of a stride)
/// goes back as fast as the body goes on, as far as that can be kept to.
pub fn cadence(speed: f32, length: f32, duty: f32) -> (f32, f32) {
    // a foot covers 2 · length · sin(swing) while it's down
    let strides = (speed * duty / (2.0 * length * SWING.sin())).clamp(STRIDES.0, STRIDES.1);
    let swing = (speed * duty / (2.0 * length * strides)).clamp(0.0, SWING_MOST.sin()).asin();
    (strides, swing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, size: [f32; 3], at: [f32; 3], leg: bool, head: bool) -> Part {
        Part { name: name.into(), size: size.into(), at: at.into(), color: [1.0; 3], leg, head, glow: false, light: 0.0, flame: false, paint: None }
    }

    /// A plain animal: four legs, a body, a head and a tail.
    fn beast() -> Vec<Part> {
        let mut v = vec![part("body", [0.5, 0.4, 0.9], [0.0, 0.6, 0.0], false, false), part("head", [0.3, 0.3, 0.3], [0.0, 0.9, -0.6], false, true), part("tail", [0.1, 0.1, 0.3], [0.0, 0.7, 0.6], false, false)];
        for (name, x, z) in [("leg_front_left", -0.15, -0.3), ("leg_front_right", 0.15, -0.3), ("leg_back_left", -0.15, 0.35), ("leg_back_right", 0.15, 0.35)] {
            v.push(part(name, [0.12, 0.4, 0.12], [x, 0.2, z], true, false));
        }
        v
    }

    /// A bird: two legs, a body, a head with a beak, and wings.
    fn bird() -> Vec<Part> {
        vec![
            part("body", [0.3, 0.3, 0.5], [0.0, 0.5, 0.0], false, false),
            part("head", [0.2, 0.2, 0.2], [0.0, 0.7, -0.3], false, true),
            part("beak", [0.05, 0.05, 0.1], [0.0, 0.7, -0.45], false, true),
            part("wing_left", [0.3, 0.02, 0.3], [-0.3, 0.55, 0.0], false, false),
            part("wing_right", [0.3, 0.02, 0.3], [0.3, 0.55, 0.0], false, false),
            part("leg_left", [0.04, 0.35, 0.04], [-0.08, 0.17, 0.0], true, false),
            part("leg_right", [0.04, 0.35, 0.04], [0.08, 0.17, 0.0], true, false),
        ]
    }

    #[test]
    fn a_flying_bird_tucks_its_legs_and_stops_walking() {
        let mut r = Rig::new(&bird(), false).unwrap();
        assert!(r.rig.bird && !r.rig.tucks, "tucking is told by the kind");
        r.rig.tucks = true;
        let mut a = Animator::new(1);
        let mut walking = |a: &mut Animator, aloft: bool| {
            for _ in 0..60 {
                a.set_aloft(aloft, 1.0 / 30.0);
                a.step(&r.rig, 1.0 / 30.0, 3.0, 0.0);
            }
            a.set_aloft(aloft, 1.0 / 30.0);
            a.step(&r.rig, 1.0 / 30.0, 3.0, 0.0)
        };
        let ground = walking(&mut a, false);
        assert!(ground.legs.iter().any(|l| l.upper.abs() > 0.1), "it walks on the ground");
        let sky = walking(&mut a, true);
        assert!(sky.legs.iter().all(|l| l.upper < -0.9 && l.lower < -1.8 && l.lift == 0.0), "legs folded back: {:?}", sky.legs);
        assert!((sky.legs[0].upper - sky.legs[1].upper).abs() < 1e-3, "no stride between them");
    }

    #[test]
    fn an_attack_shows_and_then_lets_go() {
        for name in crate::creatures::ACTS {
            let mut p = Pose::default();
            p.attack(name, 0.5, 1.0);
            assert_ne!(p, Pose::default(), "{name} moves nothing");
            let mut p = Pose::default();
            p.attack(name, 1.0, 1.0);
            assert_eq!(p, Pose::default(), "{name} never lets go");
        }
    }

    #[test]
    fn at_rest_every_part_is_where_it_was_built() {
        let r = Rig::new(&beast(), false).unwrap();
        assert_eq!((r.rig.gait, r.rig.limbs.len(), r.parts.len()), (Gait::Four, 4, 3 + 8), "each leg is cut in two");
        let mut pose = Pose::default();
        pose.legs = vec![LegPose::default(); 4];
        for (i, p) in r.parts.iter().enumerate() {
            let (at, turn, scale) = r.rig.place(i, p, &pose);
            assert!(at.distance(p.at) < 1e-5 && turn.angle_between(Quat::IDENTITY) < 1e-3 && scale == Vec3::ONE, "{}", p.name);
        }
    }

    #[test]
    fn four_legs_walk_one_at_a_time_and_trot_in_pairs() {
        let r = Rig::new(&beast(), false).unwrap();
        for (speed, least_down) in [(0.9, 2), (3.0, 1)] {
            let mut a = Animator::new(3);
            let mut seen = 0.0f32;
            for k in 0..600 {
                let pose = a.step(&r.rig, 1.0 / 60.0, speed, 0.0);
                if k < 120 {
                    continue;
                }
                // how far each foot is off the ground
                let mut down = 0;
                for (i, p) in r.parts.iter().enumerate() {
                    if matches!(r.rig.roles[i], Role::Leg { lower: true, .. }) {
                        let (at, turn, _) = r.rig.place(i, p, &pose);
                        let low = (0..8).map(|c| (at + turn * (p.size * (Vec3::new((c & 1) as f32, (c >> 1 & 1) as f32, (c >> 2 & 1) as f32) - 0.5))).y).fold(f32::MAX, f32::min);
                        assert!(low > -0.08, "a foot sinks to {low} at {speed}");
                        down += usize::from(low < 0.04);
                    }
                }
                assert!(down >= least_down, "{down} feet down at speed {speed}");
                seen = seen.max(pose.legs[0].upper.abs());
            }
            assert!(seen > 0.2 && seen <= SWING_MOST + 1e-3, "the legs swing {seen}");
        }
    }

    #[test]
    fn a_planted_foot_goes_back_as_fast_as_the_body_goes_on() {
        for speed in [0.8f32, 1.4, 2.0] {
            let (length, duty) = (0.5, 0.65);
            let (strides, swing) = cadence(speed, length, duty);
            let back = 2.0 * length * swing.sin() * strides / duty;
            assert!((back - speed).abs() < 0.01, "{back} against {speed}");
        }
        let (fore, up) = step_at(0.0, 0.6);
        assert!(fore == 1.0 && up == 0.0);
        let (fore, up) = step_at(0.8, 0.6);
        assert!(fore.abs() < 1e-3 && (up - 1.0).abs() < 1e-3, "half way forward it's highest");
        assert!((step_at(0.999_99, 0.6).0 - 1.0).abs() < 1e-3, "and it comes down in front");
    }

    #[test]
    fn standing_still_the_feet_stay_put() {
        let r = Rig::new(&beast(), false).unwrap();
        let mut a = Animator::new(1);
        for _ in 0..900 {
            let pose = a.step(&r.rig, 1.0 / 60.0, 0.0, 0.0);
            assert!(pose.legs.iter().all(|l| *l == LegPose::default()) && pose.root.length() < 1e-4);
        }
    }

    #[test]
    fn a_box_with_nothing_to_move_has_no_rig() {
        assert!(Rig::new(&[part("hull", [1.0, 0.4, 2.0], [0.0, 0.2, 0.0], false, false)], false).is_none());
    }
}
