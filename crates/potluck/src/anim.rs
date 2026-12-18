//! Baked humanoid animation: clips from Kay Lousberg's KayKit Character
//! Animations (CC0), kept as per-joint rotations, drive the box parts of
//! people and of humanoid creatures.
//!
//! A body stays what it always was, a list of painted boxes, except that
//! `Rig::rigged` cuts its arms and legs in two at the elbows and knees and
//! sorts the parts into ten joints (spine, head, upper and lower arms and
//! legs), working out their pivots from where the parts are, so any look,
//! build or creature with arms and legs can share the clips. A clip gives
//! the spine and head's turn from standing, and each limb segment's turn
//! from hanging straight down, in the body's own axes, so a part moves by
//! turning about its pivot: `pivot + turn * (at - pivot)`. The clips come
//! from `tools/anim/bake_kaykit.py`.

pub mod beast;

use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::creatures::Part;

/// The joints a clip turns, in the order the clip file keeps them.
pub const SPINE: usize = 0;
pub const HEAD: usize = 1;
pub const ARM_L: usize = 2;
pub const ARM_R: usize = 3;
pub const LEG_L: usize = 4;
pub const LEG_R: usize = 5;
/// The lower arms and legs (elbows and knees bend between them and the
/// upper ones).
pub const FORE_L: usize = 6;
pub const FORE_R: usize = 7;
pub const SHIN_L: usize = 8;
pub const SHIN_R: usize = 9;
const JOINTS: usize = 10;
const NAMES: [&str; JOINTS] = ["spine", "head", "arm_l", "arm_r", "leg_l", "leg_r", "fore_l", "fore_r", "shin_l", "shin_r"];

/// How long one clip fades into the next, in seconds.
const FADE: f32 = 0.18;
/// The ground speed (blocks a second) the walk and run clips cover at
/// their own pace; the clips play faster or slower to keep a body's feet
/// on the ground.
const WALK_SPEED: f32 = 1.05;
const RUN_SPEED: f32 = 3.2;
/// Above this ground speed a body runs, below it walks, and under
/// `STILL` it stands.
const RUN_AT: f32 = 2.4;
const STILL: f32 = 0.15;
/// How far the arms are pulled in toward the body, in radians: KayKit's
/// wide shoulders hold them well out, and these bodies are narrower.
const ARMS_IN: f32 = 0.5;
/// A rider's seat (radians, and how far the hips stay above the saddle):
/// thighs forward, the knee bent back, arms forward and the forearms up.
const SIT_THIGH: f32 = 1.35;
const SIT_KNEE: f32 = 1.25;
const SIT_ARM: f32 = 0.5;
const SIT_FORE: f32 = 0.5;
const SIT_HIGH: f32 = 0.12;
const CROUCH_THIGH: f32 = 0.5;
const CROUCH_KNEE: f32 = 1.0;
const CROUCH_LEAN: f32 = 0.3;
/// How far a swimmer pitches forward when stretched out (radians), and how
/// far the hips drop so the body floats at the surface.
const SWIM_LEAN: f32 = 1.4;
const SWIM_SINK: f32 = 0.25;

#[derive(Deserialize)]
struct RawClip {
    #[serde(rename = "loop")]
    looped: bool,
    frames: usize,
    root: Vec<[f32; 3]>,
    rot: HashMap<String, Vec<[f32; 4]>>,
}

#[derive(Deserialize)]
struct Raw {
    fps: f32,
    clips: HashMap<String, RawClip>,
}

/// One baked clip.
pub struct Clip {
    pub looped: bool,
    fps: f32,
    root: Vec<Vec3>,
    rot: [Vec<Quat>; JOINTS],
}

/// Every joint's turn, and how far the hips moved, at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub root: Vec3,
    pub rot: [Quat; JOINTS],
}

impl Pose {
    pub const REST: Pose = Pose { root: Vec3::ZERO, rot: [Quat::IDENTITY; JOINTS] };

    pub fn mix(&self, other: &Pose, t: f32) -> Pose {
        let mut rot = self.rot;
        for (r, o) in rot.iter_mut().zip(other.rot) {
            *r = r.slerp(o, t);
        }
        Pose { root: self.root.lerp(other.root, t), rot }
    }
}

impl Clip {
    /// How long it lasts, in seconds (a loop's last frame leads into its
    /// first).
    pub fn length(&self) -> f32 {
        let n = self.root.len() as f32;
        if self.looped {
            n / self.fps
        } else {
            (n - 1.0).max(0.0) / self.fps
        }
    }

    /// The pose `t` seconds in.
    pub fn sample(&self, t: f32) -> Pose {
        let n = self.root.len();
        if n == 0 {
            return Pose::REST;
        }
        let f = if self.looped { (t * self.fps).rem_euclid(n as f32) } else { (t * self.fps).clamp(0.0, (n - 1) as f32) };
        let a = f.floor() as usize % n;
        let b = if self.looped { (a + 1) % n } else { (a + 1).min(n - 1) };
        let k = f - f.floor();
        let mut rot = [Quat::IDENTITY; JOINTS];
        for (j, r) in rot.iter_mut().enumerate() {
            let q = &self.rot[j];
            if q.len() == n {
                *r = q[a].slerp(q[b], k);
            }
        }
        Pose { root: self.root[a].lerp(self.root[b], k), rot }
    }
}

/// The baked clips, by name (`idle`, `walk`, `run`, `jump`, ...).
pub struct Clips(HashMap<String, Clip>);

impl Clips {
    pub fn get(&self, name: &str) -> Option<&Clip> {
        self.0.get(name)
    }
}

const DATA: &str = include_str!("../../../assets/anim/humanoid_clips.json");
/// The big characters' clips (KayKit's Rig_Large: slam, slash, punch, flex,
/// transform, death), baked at the medium body's size for bosses to use.
const LARGE_DATA: &str = include_str!("../../../assets/anim/humanoid_clips_large.json");

/// A body at least this tall (blocks) with arms and legs plays the large
/// set, scaled to its own hip height.
pub const LARGE_FROM: f32 = 3.0;
/// The hip height the clips were baked at.
const BAKED_HIP: f32 = 0.6;

/// The clips, read once.
pub fn clips() -> &'static Clips {
    static CLIPS: OnceLock<Clips> = OnceLock::new();
    CLIPS.get_or_init(|| read(DATA))
}

/// The large set, read once.
pub fn large_clips() -> &'static Clips {
    static CLIPS: OnceLock<Clips> = OnceLock::new();
    CLIPS.get_or_init(|| read(LARGE_DATA))
}

impl Clips {
    /// A clip's name as kept here, for a player's or a kind's word for it.
    pub fn name(&'static self, name: &str) -> Option<&'static str> {
        self.0.get_key_value(name).map(|(k, _)| k.as_str())
    }
}

fn read(data: &str) -> Clips {
    {
        let raw: Raw = serde_json::from_str(data).expect("a clip file");
        let quats = |v: Option<&Vec<[f32; 4]>>| v.map(|v| v.iter().map(|q| Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()).collect::<Vec<_>>()).unwrap_or_default();
        Clips(
            raw.clips
                .into_iter()
                .map(|(name, c)| {
                    let mut rot: [Vec<Quat>; JOINTS] = std::array::from_fn(|j| quats(c.rot.get(NAMES[j])));
                    // a clip with no lower limbs keeps them straight
                    for j in FORE_L..JOINTS {
                        if rot[j].is_empty() {
                            rot[j] = rot[j - 4].clone();
                        }
                    }
                    debug_assert!(c.frames == c.root.len());
                    (name, Clip { looped: c.looped, fps: raw.fps, root: c.root.iter().map(|v| Vec3::from_array(*v)).collect(), rot })
                })
                .collect(),
        )
    }
}

/// Which joint a part belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Joint {
    Spine,
    Head,
    /// An arm (right?) and whether it's the lower half, below the elbow.
    Arm(bool, bool),
    Leg(bool, bool),
}

/// Where a limb part came from when it was cut at the elbow or knee: the
/// whole part's middle, and the height it was cut at. What's hung on the
/// whole part (armor) is shared out between the halves by this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    pub at: Vec3,
    pub cut: f32,
    pub lower: bool,
}

/// A body's parts sorted into joints, and where each joint turns.
#[derive(Clone, Debug)]
pub struct Rig {
    joints: Vec<Joint>,
    hip: Vec3,
    neck: Vec3,
    /// Each side's shoulder, elbow, hip and knee, left (x below 0) then right.
    shoulder: [Vec3; 2],
    elbow: [Vec3; 2],
    leg: [Vec3; 2],
    knee: [Vec3; 2],
}

/// A body's parts with its limbs cut in two, and the rig that turns them.
pub struct Rigged {
    pub rig: Rig,
    pub parts: Vec<Part>,
    /// For each part, where it was cut from (none when it wasn't cut).
    pub origins: Vec<Option<Origin>>,
}

/// A painted box's picture for one half of it, cut across at `upper` (the
/// share of its height above the cut, 0 to 1): the sides show their top or
/// bottom part, the top only the upper half and the bottom only the lower.
fn cut_paint(paint: &crate::creatures::Painted, upper: f32, lower: bool) -> crate::creatures::Painted {
    let mut out = paint.clone();
    for (i, face) in out.faces.iter_mut().enumerate() {
        match (i, face.as_mut()) {
            (4, _) if lower => *face = None,
            (5, _) if !lower => *face = None,
            (4 | 5, _) | (_, None) => {}
            (_, Some(r)) => {
                let at = r[1] + (r[3] - r[1]) * upper;
                if lower {
                    r[1] = at;
                } else {
                    r[3] = at;
                }
            }
        }
    }
    out
}

fn is_arm(name: &str) -> bool {
    ["arm", "sleeve", "hand", "glove", "cuff"].iter().any(|w| name.contains(w))
}

impl Rig {
    /// Sorts a body's parts and cuts its limbs at the elbows and knees, or
    /// says it isn't a humanoid: it needs a leg and an arm on each side.
    /// Legs and arms are the parts marked `leg` (arms by their names: arm,
    /// sleeve, hand, glove or cuff). One by another name that lies on an arm
    /// (a stripe round a sleeve) goes with that arm and says nothing about
    /// where the joints are.
    pub fn rigged(parts: &[Part]) -> Option<Rigged> {
        let side = |p: &Part| (p.at.x.abs() > 0.03).then_some(p.at.x > 0.0);
        let mut kind: Vec<Option<(bool, bool)>> = vec![None; parts.len()]; // (arm, right)
        let mut top = [[f32::MIN; 2]; 2]; // [arm/leg][side]
        let mut bottom = [[f32::MAX; 2]; 2];
        let mut x_sum = [[0.0f32; 2]; 2];
        let mut n = [[0u32; 2]; 2];
        // whether a part sits on one of its side's arms, by that arm's parts
        let on_an_arm = |p: &Part, s: bool| {
            parts.iter().any(|a| a.leg && is_arm(&a.name) && side(a) == Some(s) && (a.at.x - p.at.x).abs() < 0.03 && (p.at.y - a.at.y).abs() <= a.size.y / 2.0 + 0.05)
        };
        for (i, p) in parts.iter().enumerate() {
            let (Some(s), true) = (side(p), p.leg) else { continue };
            let arm = is_arm(&p.name);
            if !arm && on_an_arm(p, s) {
                kind[i] = Some((true, s));
                continue;
            }
            let (k, si) = (arm as usize, s as usize);
            kind[i] = Some((arm, s));
            top[k][si] = top[k][si].max(p.at.y + p.size.y / 2.0);
            bottom[k][si] = bottom[k][si].min(p.at.y - p.size.y / 2.0);
            x_sum[k][si] += p.at.x;
            n[k][si] += 1;
        }
        if n.iter().flatten().any(|&c| c == 0) {
            return None;
        }
        let shoulder_y = top[1][0].max(top[1][1]);
        let hip_y = top[0][0].max(top[0][1]);
        let mean = |k: usize, s: usize| x_sum[k][s] / n[k][s] as f32;
        let at = |k: usize, s: usize, y: f32| Vec3::new(mean(k, s), y, 0.0);
        let elbow_y = |s: usize| (shoulder_y + bottom[1][s]) / 2.0;
        let knee_y = |s: usize| (hip_y + bottom[0][s]) / 2.0;
        let mut out = vec![];
        let mut joints = vec![];
        let mut origins = vec![];
        for (i, p) in parts.iter().enumerate() {
            let Some((arm, right)) = kind[i] else {
                let head = p.head || p.name == "hair" || p.at.y >= shoulder_y - 0.02;
                out.push(p.clone());
                joints.push(if head { Joint::Head } else { Joint::Spine });
                origins.push(None);
                continue;
            };
            let s = right as usize;
            let cut = if arm { elbow_y(s) } else { knee_y(s) };
            let (t, b) = (p.at.y + p.size.y / 2.0, p.at.y - p.size.y / 2.0);
            let joint = |lower: bool| if arm { Joint::Arm(right, lower) } else { Joint::Leg(right, lower) };
            if b >= cut - 0.01 {
                out.push(p.clone());
                joints.push(joint(false));
                origins.push(None);
            } else if t <= cut + 0.01 {
                out.push(p.clone());
                joints.push(joint(true));
                origins.push(None);
            } else {
                for lower in [false, true] {
                    let (hi, lo) = if lower { (cut, b) } else { (t, cut) };
                    let mut half = p.clone();
                    half.size.y = hi - lo;
                    half.at.y = (hi + lo) / 2.0;
                    // a painted model's picture goes with the half it's on
                    if let Some(paint) = &p.paint {
                        half.paint = Some(Box::new(cut_paint(paint, (t - cut) / (t - b), lower)));
                    }
                    out.push(half);
                    joints.push(joint(lower));
                    origins.push(Some(Origin { at: p.at, cut, lower }));
                }
            }
        }
        let rig = Rig {
            joints,
            hip: Vec3::new(0.0, hip_y, 0.0),
            neck: Vec3::new(0.0, shoulder_y, 0.0),
            shoulder: [at(1, 0, shoulder_y), at(1, 1, shoulder_y)],
            elbow: [at(1, 0, elbow_y(0)), at(1, 1, elbow_y(1))],
            leg: [at(0, 0, hip_y), at(0, 1, hip_y)],
            knee: [at(0, 0, knee_y(0)), at(0, 1, knee_y(1))],
        };
        Some(Rigged { rig, parts: out, origins })
    }

    /// How high its hips stand, in blocks.
    pub fn hip_height(&self) -> f32 {
        self.hip.y
    }

    /// Sitting astride a saddle: thighs forward, shins hanging, hands
    /// forward on the reins, the hips lowered to sit where the feet stood.
    pub fn seated(&self) -> Pose {
        let mut pose = Pose::REST;
        for s in 0..2 {
            pose.rot[LEG_L + s] = Quat::from_rotation_x(SIT_THIGH);
            pose.rot[SHIN_L + s] = Quat::from_rotation_x(SIT_THIGH - SIT_KNEE);
            pose.rot[ARM_L + s] = Quat::from_rotation_x(SIT_ARM);
            pose.rot[FORE_L + s] = Quat::from_rotation_x(SIT_ARM + SIT_FORE);
        }
        pose.root = Vec3::new(0.0, -(self.hip.y - SIT_HIGH), 0.0);
        pose
    }

    /// Crouching: knees bent, the hips lowered and the back leaning forward,
    /// the head kept up.
    pub fn crouch(&self) -> Pose {
        let mut pose = Pose::REST;
        for s in 0..2 {
            pose.rot[LEG_L + s] = Quat::from_rotation_x(CROUCH_THIGH);
            pose.rot[SHIN_L + s] = Quat::from_rotation_x(CROUCH_THIGH - CROUCH_KNEE);
        }
        pose.rot[SPINE] = Quat::from_rotation_x(-CROUCH_LEAN);
        pose.rot[HEAD] = Quat::from_rotation_x(CROUCH_LEAN * 0.7);
        pose.root = Vec3::new(0.0, -self.hip.y * 0.17, 0.0);
        pose
    }

    /// Swimming: `lean` (0 treading water upright, 1 stretched out
    /// face down) and `phase` (a stroke is one turn of 2 pi). Out flat the
    /// arms reach over the head in turn, as a crawl does, and the legs
    /// flutter; upright the arms scull out to the sides and the legs
    /// pedal slowly. The body turns about the hips, so the head, arms and
    /// legs all go with the tilt.
    pub fn swim(&self, phase: f32, lean: f32) -> Pose {
        let lean = lean.clamp(0.0, 1.0);
        let tilt = Quat::from_rotation_x(-SWIM_LEAN * lean);
        let mut pose = Pose::REST;
        pose.rot[SPINE] = tilt;
        // the head lifts back toward the way it's going
        pose.rot[HEAD] = tilt * Quat::from_rotation_x(SWIM_LEAN * 0.55 * lean);
        for s in 0..2 {
            // left and right a half stroke apart
            let p = phase + s as f32 * std::f32::consts::PI;
            let (sin, cos) = p.sin_cos();
            // out flat: an arm goes from hanging back (0.3) to reaching over the head (2.9)
            let crawl = 1.6 + 1.3 * sin;
            // upright: sculling out and in, a little forward
            let scull = Quat::from_rotation_z((if s == 0 { 1.0 } else { -1.0 }) * (0.7 + 0.3 * cos)) * Quat::from_rotation_x(0.5);
            let arm = scull.slerp(Quat::from_rotation_x(crawl), lean);
            pose.rot[ARM_L + s] = tilt * arm;
            pose.rot[FORE_L + s] = tilt * arm * Quat::from_rotation_x(0.5 * (1.0 + cos) * (0.3 + 0.7 * lean) + 0.2);
            // legs: a flutter kick out flat, a slow pedal upright
            let kick = 0.35 * (2.0 * p).sin() * lean + (0.7 * sin + 0.5) * (1.0 - lean) * 0.6;
            pose.rot[LEG_L + s] = tilt * Quat::from_rotation_x(kick);
            pose.rot[SHIN_L + s] = tilt * Quat::from_rotation_x(kick - 0.3 - 0.35 * (1.0 - sin) * (1.0 - lean));
        }
        pose.root = Vec3::new(0.0, -SWIM_SINK * lean, 0.0);
        pose
    }

    /// Where part `i` (of the cut parts) goes in `pose`, and how it turns.
    /// `right_arm` is a further turn of the whole right arm about the
    /// shoulder (what a player's blow adds).
    pub fn place(&self, i: usize, part: &Part, pose: &Pose, right_arm: Quat) -> (Vec3, Quat) {
        let spine = pose.rot[SPINE];
        let up = |v: Vec3| self.hip + spine * (v - self.hip);
        let (at, turn) = match self.joints[i] {
            Joint::Spine => (self.hip + spine * (part.at - self.hip), spine),
            Joint::Head => (up(self.neck) + pose.rot[HEAD] * (part.at - self.neck), pose.rot[HEAD]),
            Joint::Arm(r, lower) => {
                let s = r as usize;
                let tuck = Quat::from_rotation_z(if r { -ARMS_IN } else { ARMS_IN });
                let extra = if r { right_arm * tuck } else { tuck };
                let upper = extra * pose.rot[ARM_L + s];
                let shoulder = up(self.shoulder[s]);
                if lower {
                    let fore = extra * pose.rot[FORE_L + s];
                    let elbow = shoulder + upper * (self.elbow[s] - self.shoulder[s]);
                    (elbow + fore * (part.at - self.elbow[s]), fore)
                } else {
                    (shoulder + upper * (part.at - self.shoulder[s]), upper)
                }
            }
            Joint::Leg(r, lower) => {
                let s = r as usize;
                let upper = pose.rot[LEG_L + s];
                if lower {
                    let shin = pose.rot[SHIN_L + s];
                    let knee = self.leg[s] + upper * (self.knee[s] - self.leg[s]);
                    (knee + shin * (part.at - self.knee[s]), shin)
                } else {
                    (self.leg[s] + upper * (part.at - self.leg[s]), upper)
                }
            }
        };
        (at + pose.root, turn)
    }
}

/// A clip held at one moment, for a shot (`--clip=run:0.4`: that far through
/// it): every person stands in that pose.
#[derive(Resource)]
pub struct StillClip(pub String, pub f32);

impl StillClip {
    pub fn pose(&self) -> Option<Pose> {
        let c = clips().get(&self.0)?;
        Some(c.sample(self.1.clamp(0.0, 1.0) * c.length()))
    }
}

/// Plays the right clip for how a body is moving, fading between them.
#[derive(Clone, Debug, Default)]
pub struct Animator {
    name: &'static str,
    time: f32,
    fade: Option<(Pose, f32)>,
    last: Option<Pose>,
    once: Option<&'static str>,
    air: bool,
    /// For a big body: its hip height over the baked one, which scales the
    /// hips' travel and the pace of its walk, and plays the large clips.
    big: Option<f32>,
}

impl Animator {
    /// An animator for a body whose hips stand `hip` blocks up: the large
    /// clips if it's a tall one, the usual ones if not.
    pub fn for_body(height: f32, hip: f32) -> Animator {
        Animator { big: (height >= LARGE_FROM && hip > 0.1).then(|| hip / BAKED_HIP), ..Default::default() }
    }

    fn set(&self) -> &'static Clips {
        if self.big.is_some() {
            large_clips()
        } else {
            clips()
        }
    }

    /// Plays a clip once, over whatever the body was doing (a jump, a
    /// hit). Nothing happens when there's no such clip.
    pub fn once(&mut self, name: &str) {
        if let Some(name) = self.set().name(name) {
            self.once = Some(name);
            self.time = 0.0;
        }
    }

    /// Steps `dt` seconds for a body moving at `speed` blocks a second
    /// along the ground and `vy` up, and returns its pose.
    pub fn step(&mut self, dt: f32, speed: f32, vy: f32, jumps: bool) -> Pose {
        let clips = self.set();
        let scale = self.big.unwrap_or(1.0);
        if jumps {
            if vy > 3.0 && !self.air {
                self.air = true;
                self.once("jump");
            } else if vy.abs() < 0.5 {
                self.air = false;
            }
        }
        let want: &'static str = match (self.once, speed) {
            (Some(o), _) => o,
            (None, _) if vy < -7.0 && clips.get("fall").is_some() => "fall",
            (None, s) if s < STILL => "idle",
            (None, s) if s < RUN_AT => "walk",
            _ => "run",
        };
        let Some(clip) = clips.get(want) else { return self.last.unwrap_or(Pose::REST) };
        if want != self.name {
            let from = self.last.unwrap_or(Pose::REST);
            let ratio = clips.get(self.name).filter(|c| c.looped && clip.looped).map(|c| (self.time / c.length().max(1e-3)).fract());
            self.fade = Some((from, FADE));
            self.name = want;
            if self.once != Some(want) {
                self.time = ratio.map_or(0.0, |r| r * clip.length());
            }
        }
        let rate = match want {
            "walk" => (speed / (WALK_SPEED * scale)).clamp(0.6, 2.2),
            "run" => (speed / (RUN_SPEED * scale)).clamp(0.6, 1.8),
            _ => 1.0,
        };
        self.time += dt * rate;
        // a death is held where it ends: a body that has fallen stays down
        if self.once.is_some() && self.time >= clip.length() {
            if self.once == Some("death") {
                self.time = clip.length();
            } else {
                self.once = None;
            }
        }
        let mut pose = clip.sample(self.time);
        if let Some((from, left)) = &mut self.fade {
            *left -= dt;
            if *left <= 0.0 {
                self.fade = None;
            } else {
                let k = 1.0 - *left / FADE;
                pose = from.mix(&pose, k * k * (3.0 - 2.0 * k));
            }
        }
        self.last = Some(pose);
        // a big body's hips travel as far as it is big
        pose.root *= scale;
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clips_load_and_stand_at_rest() {
        let c = clips();
        for name in ["idle", "walk", "run", "jump", "swing", "hit", "death"] {
            assert!(c.get(name).is_some_and(|c| c.length() > 0.2), "{name} is a clip");
        }
        assert!(c.get("walk").unwrap().looped && c.get("run").unwrap().looped && c.get("idle").unwrap().looped);
        // standing: the body is upright and the limbs hang near straight down
        // (the baked limbs are aimed from straight down, not from a bent pose)
        let p = c.get("idle").unwrap().sample(0.0);
        for j in [SPINE, HEAD] {
            assert!(p.rot[j].angle_between(Quat::IDENTITY) < 0.02);
        }
        for j in [LEG_L, LEG_R, SHIN_L, SHIN_R] {
            assert!(p.rot[j].angle_between(Quat::IDENTITY) < 0.7, "limb {j} hangs: {:?}", p.rot[j].angle_between(Quat::IDENTITY));
        }
        assert!(p.root.length() < 0.01);
    }

    #[test]
    fn a_painted_limb_keeps_its_picture_across_the_cut() {
        let mut raw = crate::skins::LOOKS[0].parts();
        let leg = raw.iter().position(|p| p.leg && p.at.x > 0.0 && !p.name.contains("arm") && !p.name.contains("sleeve") && !p.name.contains("hand") && p.at.y < 0.5).expect("a leg");
        raw[leg].paint = Some(Box::new(crate::creatures::Painted { file: "m.bbmodel".into(), texture: 0, faces: [Some([0.0, 0.0, 0.5, 1.0]); 6], tint: [1.0; 3], stamp: 1 }));
        let r = Rig::rigged(&raw).expect("still a humanoid");
        let halves: Vec<_> = r.parts.iter().filter(|p| p.paint.is_some()).collect();
        assert_eq!(halves.len(), 2, "cut in two");
        let (up, down) = if halves[0].at.y > halves[1].at.y { (halves[0], halves[1]) } else { (halves[1], halves[0]) };
        let (up, down) = (up.paint.as_ref().unwrap(), down.paint.as_ref().unwrap());
        // the sides' picture is shared out down the cut, with no gap or overlap
        assert_eq!(up.faces[2].unwrap()[3], down.faces[2].unwrap()[1]);
        assert_eq!(up.faces[2].unwrap()[1], 0.0);
        assert_eq!(down.faces[2].unwrap()[3], 1.0);
        // and the top and bottom each go to the half they're on
        assert!(up.faces[4].is_some() && up.faces[5].is_none());
        assert!(down.faces[5].is_some() && down.faces[4].is_none());
    }

    #[test]
    fn a_rider_sits_with_thighs_forward_and_hips_low() {
        let r = Rig::rigged(&crate::skins::LOOKS[0].parts()).unwrap();
        let sat = r.rig.seated();
        assert!(sat.root.y < -0.3 && sat.root.y > -0.9, "the hips come down to the saddle: {}", sat.root.y);
        // a thigh points forward (a body faces -z), a shin down
        let thigh = sat.rot[LEG_R] * Vec3::NEG_Y;
        let shin = sat.rot[SHIN_R] * Vec3::NEG_Y;
        assert!(thigh.z < -0.9 && thigh.y.abs() < 0.3, "{thigh}");
        assert!(shin.y < -0.9, "{shin}");
    }

    #[test]
    fn every_look_is_a_rig_with_bending_limbs() {
        for look in crate::skins::LOOKS.iter() {
            let raw = look.parts();
            let r = Rig::rigged(&raw).expect("a look is a humanoid");
            assert!(r.parts.len() > raw.len(), "the limbs are cut in two");
            assert_eq!(r.parts.len(), r.rig.joints.len());
            // at rest every part but the arms (which are pulled in) stays where it is
            for (i, p) in r.parts.iter().enumerate().filter(|(i, _)| !matches!(r.rig.joints[*i], Joint::Arm(..))) {
                let (at, _) = r.rig.place(i, p, &Pose::REST, Quat::IDENTITY);
                assert!(at.distance(p.at) < 1e-4, "{} stays put at rest", p.name);
            }
            // the halves of a sleeve and a leg meet and cover what was one box
            for name in ["sleeve cloth", "leg cloth"] {
                let halves: Vec<_> = r.parts.iter().filter(|p| p.name == name && p.at.x > 0.0).collect();
                assert_eq!(halves.len(), 2, "{name} is cut in two");
                let whole: Vec<_> = raw.iter().filter(|p| p.name == name && p.at.x > 0.0).collect();
                assert!((halves[0].size.y + halves[1].size.y - whole[0].size.y).abs() < 1e-4);
            }
            // bending the right knee moves the shin and not the thigh
            let mut pose = Pose::REST;
            pose.rot[SHIN_R] = Quat::from_rotation_x(-1.0);
            for (i, p) in r.parts.iter().enumerate() {
                let (at, _) = r.rig.place(i, p, &pose, Quat::IDENTITY);
                if matches!(r.rig.joints[i], Joint::Arm(..)) {
                    continue;
                }
                let moved = at.distance(p.at) > 0.02;
                let shin = matches!(r.rig.joints[i], Joint::Leg(true, true));
                assert_eq!(moved, shin, "{} {:?}", p.name, r.rig.joints[i]);
            }
        }
        let quad = |name: &str, x: f32| Part { name: name.into(), size: Vec3::splat(0.2), at: Vec3::new(x, 0.3, 0.0), color: [1.0; 3], leg: true, head: false, glow: false, light: 0.0, flame: false, paint: None };
        assert!(Rig::rigged(&[quad("leg a", -0.2), quad("leg b", 0.2)]).is_none(), "legs alone are no humanoid");
    }

    #[test]
    fn the_walk_keeps_a_boot_on_the_ground_and_swings_gently() {
        let walk = clips().get("walk").unwrap();
        let rig = Rig::rigged(&crate::skins::LOOKS[0].parts()).unwrap();
        // how far each limb gets forward (-z) and back, in degrees from down
        let swing = |pose: &Pose, j: usize| {
            let d = pose.rot[j] * Vec3::NEG_Y;
            (-d.z).atan2(-d.y).to_degrees()
        };
        let (mut arm, mut thigh, mut knee) = ((0.0f32, 0.0f32), 0.0f32, 0.0f32);
        let n = 64;
        for k in 0..n {
            let t = k as f32 / n as f32 * walk.length();
            let pose = walk.sample(t);
            let a = swing(&pose, ARM_L);
            arm = (arm.0.min(a), arm.1.max(a));
            thigh = thigh.max(swing(&pose, LEG_L)).max(swing(&pose, LEG_R));
            knee = knee.max((pose.rot[LEG_L] * Vec3::NEG_Y).angle_between(pose.rot[SHIN_L] * Vec3::NEG_Y).to_degrees());
            // the lowest corner of either boot is at the ground, give or take
            // the other boot's toe as it leaves
            let mut low = f32::MAX;
            for (i, p) in rig.parts.iter().enumerate().filter(|(i, _)| matches!(rig.rig.joints[*i], Joint::Leg(_, true))) {
                let (at, turn) = rig.rig.place(i, p, &pose, Quat::IDENTITY);
                for c in 0..8 {
                    let corner = Vec3::new((c & 1) as f32, (c >> 1 & 1) as f32, (c >> 2 & 1) as f32) - 0.5;
                    low = low.min((at + turn * (p.size * corner)).y);
                }
            }
            assert!((-0.05..0.03).contains(&low), "at {t:.2} s the lower boot is {low} from the ground");
        }
        assert!(arm.0 < -20.0 && arm.1 > 20.0, "the arms swing both ways: {arm:?}");
        assert!(thigh < 45.0 && knee < 70.0, "no marching: thigh {thigh}, knee {knee}");
        // and the planted left ankle goes back at the speed the clip is played to
        let ankle = |t: f32| {
            let p = walk.sample(t);
            (p.rot[LEG_L] * Vec3::NEG_Y * 0.3 + p.rot[SHIN_L] * Vec3::NEG_Y * 0.3).z
        };
        let half = walk.length() / 2.0;
        let speed = (ankle(half * 0.95) - ankle(half * 0.05)) / (half * 0.9);
        assert!((speed - WALK_SPEED).abs() < 0.05, "the planted boot goes back at {speed}");
    }

    #[test]
    fn what_trims_a_sleeve_goes_with_its_arm() {
        use crate::skins::{Made, BODY, TOP};
        // every top on both bodies: nothing on an arm is taken for a leg
        for body in 0..2 {
            for top in 0..6 {
                let mut made = Made::default();
                made.0[BODY] = body;
                made.0[TOP] = top;
                let r = Rig::rigged(&made.parts()).expect("a look is a humanoid");
                assert!(r.rig.hip.y < 0.75, "body {body}, top {top}: the hips are at {}", r.rig.hip.y);
                for (p, joint) in r.parts.iter().zip(&r.rig.joints) {
                    // the arms are the limbs furthest out
                    match joint {
                        Joint::Leg(..) => assert!(p.at.x.abs() < 0.22, "body {body}, top {top}: {} at {} walks as a leg", p.name, p.at),
                        Joint::Arm(..) => assert!(p.at.x.abs() > 0.22, "body {body}, top {top}: {} at {} swings as an arm", p.name, p.at),
                        _ => {}
                    }
                }
            }
        }
        // the Skipper's striped sleeves bend with them, and its knees are
        // halfway down its legs
        let skipper = Rig::rigged(&crate::skins::LOOKS[3].parts()).unwrap();
        let stripes: Vec<_> = skipper.parts.iter().zip(&skipper.rig.joints).filter(|(p, _)| p.name == "stripe cloth" && p.at.x.abs() > 0.22).collect();
        assert!(!stripes.is_empty() && stripes.iter().all(|(_, j)| matches!(j, Joint::Arm(..))));
        let rambler = Rig::rigged(&crate::skins::LOOKS[0].parts()).unwrap();
        assert!((skipper.rig.knee[0].y - rambler.rig.knee[0].y).abs() < 0.02, "{} {}", skipper.rig.knee[0].y, rambler.rig.knee[0].y);
        assert!((skipper.rig.shoulder[0].y - rambler.rig.shoulder[0].y).abs() < 0.05);
    }

    #[test]
    fn hair_moves_with_the_head_whatever_its_length() {
        use crate::skins::{Made, HAIR};
        for style in 0..8 {
            let mut made = Made::default();
            made.0[HAIR] = style;
            let r = Rig::rigged(&made.parts()).expect("a look is a humanoid");
            for (p, joint) in r.parts.iter().zip(&r.rig.joints) {
                if p.name == "hair" {
                    assert!(matches!(joint, Joint::Head), "style {style}: hair at {} follows the chest", p.at);
                }
            }
        }
    }

    #[test]
    fn walking_moves_the_legs_and_arms() {
        let mut a = Animator::default();
        let mut max = [0.0f32; JOINTS];
        for _ in 0..120 {
            let p = a.step(1.0 / 60.0, 1.5, 0.0, true);
            for (m, r) in max.iter_mut().zip(p.rot) {
                *m = m.max(r.angle_between(Quat::IDENTITY));
            }
        }
        assert!(max[LEG_L] > 0.25 && max[LEG_R] > 0.25, "legs swing: {max:?}");
        assert!(max[SHIN_L] > 0.3 || max[SHIN_R] > 0.3, "knees bend: {max:?}");
        assert!(max[ARM_L] > 0.1 && max[ARM_R] > 0.1, "arms swing: {max:?}");
        // and a jump plays once, then it walks on
        a.step(1.0 / 60.0, 1.5, 6.0, true);
        assert_eq!(a.once, Some("jump"));
        for _ in 0..180 {
            a.step(1.0 / 60.0, 1.5, 0.0, true);
        }
        assert_eq!(a.once, None);
    }
}
