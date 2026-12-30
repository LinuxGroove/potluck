//! The local player: walking, swimming, flying, looking, breaking and placing.

use bevy::prelude::*;

use crate::blocks::{self, BlockId, Shape, AIR, STARTER_HOTBAR, WATER};
use crate::items::{self, Slots, Thing, HOTBAR};
use crate::input::Controls;
use crate::held::Swing;
use crate::settings::Settings;
use crate::ui::Focus;
use crate::world::{Voxels, MIN_Y, START, WY};

pub const HALF_W: f32 = 0.3;
pub const HEIGHT: f32 = 1.8;
pub const EYE: f32 = 1.62;
const GRAVITY: f32 = 30.0;
const JUMP: f32 = 8.7;
pub const WALK_SPEED: f32 = WALK;
pub const SPRINT_SPEED: f32 = SPRINT;
const WALK: f32 = 4.3;
const SPRINT: f32 = 7.8;
/// The most speed hopping builds on top of a sprint, what each hop adds and
/// how much of it a second on the ground spends: it builds over five or six
/// hops and fades over a few seconds of running.
const HOP_MAX: f32 = 0.3;
const HOP_ADD: f32 = 0.06;
const HOP_FADE: f32 = 0.1;
/// How quickly the feet take speed to what's wished for: on the ground, in
/// the air, and on landing faster than a run, where it bleeds off over about
/// half a second rather than stopping at once.
const GRIP_GROUND: f32 = 14.0;
const GRIP_AIR: f32 = 3.0;
const GRIP_LANDING: f32 = 3.0;
const SNEAK: f32 = 1.6;
/// Up a ladder or vines while moving or jumping, and down them, slowly,
/// with neither.
const CLIMB: f32 = 3.2;
const CLIMB_DOWN: f32 = 2.2;
const FLY: f32 = 11.0;
const REACH: f32 = 6.0;
/// Swimming: how fast up and down, along, and how quickly the water takes
/// the player to where they're going (no bobbing: it eases there).
const SWIM_UP: f32 = 3.6;
const SWIM: f32 = 3.0;
const SWIM_FAST: f32 = 4.6;
/// How fast someone not swimming sinks.
const SINK: f32 = 1.2;
const WATER_GRIP: f32 = 5.0;
/// Where a floating player's feet rest under the surface, so the eyes are
/// just above it.
const FLOAT: f32 = 1.35;
pub const MAX_HEALTH: f32 = 20.0;
/// How long a survival player can stay under water before they start to
/// drown, in seconds (`world.perk` gills lets them breathe).
pub const BREATH: f32 = 25.0;
/// Perks the player's own game applies (`script::PERKS` order).
pub const NIGHT_SIGHT: usize = 0;
pub const LEAP: usize = 1;
pub const GILLS: usize = 2;
pub const FEATHER: usize = 3;
pub const STRIDE: usize = 6;
/// A level of leap adds this much to the jump's speed (so about 2 blocks
/// high at level 1 and 3 at level 2), a level of stride this much to the
/// walk, and slow falling never falls faster than this.
const LEAP_STEP: f32 = 0.28;
const STRIDE_STEP: f32 = 0.3;
const SLOW_FALL: f32 = 4.0;
/// Food at or under this (of 20) is too little to sprint on.
pub const WINDED_AT: f32 = 6.0;
/// What a block of ground covered costs in effort (`world.effort`) walking
/// and sprinting: running tires about seven times as fast.
const WALK_EFFORT: f32 = 0.02;
const SPRINT_EFFORT: f32 = 0.14;

/// How often a block knocks while it gives in survival, and how often
/// holding Break breaks the next in creative: each is a swing of what's in
/// hand (`held::Swing`).
pub const KNOCK: f32 = 0.25;
pub const BREAK_EVERY: f32 = 0.22;
/// The least time between one blow at a creature or a player and the
/// next (breaking blocks has none).
pub const HIT_WAIT: f32 = 0.5;

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub block: IVec3,
    pub normal: IVec3,
    pub id: BlockId,
}

#[derive(Resource)]
pub struct Me {
    /// Feet, in the middle of the body.
    pub pos: Vec3,
    /// How far the eye still has to catch up after stepping up onto a slab
    /// or a stair, so the view climbs smoothly rather than jumping.
    pub step_lag: f32,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    /// How far into a crouch the eye has sunk, 0 to 1, eased.
    pub sneak: f32,
    pub flying: bool,
    /// Whether this player may fly now (`Net::may_fly`, set by chat's acts).
    pub can_fly: bool,
    pub sprint: bool,
    pub in_water: bool,
    /// The eye is under water (for how the world looks from there).
    pub under_water: bool,
    /// The hotbar's chosen slot.
    pub slot: usize,
    /// What the player carries: the hotbar's nine slots, then the
    /// backpack's 27. In creative the hotbar holds what they chose and
    /// nothing is counted.
    pub pockets: Slots,
    /// Moved by `place` since the host last heard where they are.
    pub jumped: bool,
    pub health: f32,
    /// Extra hearts that take hurts before health does (`world.absorb`),
    /// and the seconds they last.
    pub absorb: f32,
    pub absorb_left: f32,
    /// Exertion since it was last reported to the host (`world.effort`):
    /// sprinting, jumping and fighting, for the hunger bar.
    pub effort: f32,
    /// Speed built up by hopping while sprinting (0 to `HOP_MAX`): each jump
    /// adds some, the ground and stopping spend it.
    pub hop: f32,
    pub(crate) fall_from: f32,
    last_jump: f64,
    pub breaking: Option<(IVec3, f32)>,
    /// Seconds left before a let-go Break forgets how far the block got, so a
    /// trigger that flickers at the edge doesn't start the block over.
    pub break_grace: f32,
    repeat: f32,
    /// Seconds before the next blow at a creature or a player may land.
    pub hit_wait: f32,
    /// The creature being ridden.
    pub riding: Option<u64>,
    /// The stool or chair block being sat on (on this game only).
    pub seat: Option<IVec3>,
    /// Where the camera is: F5 (the right stick) cycles it, as Minecraft does.
    pub view: View,
    /// What games change besides the screen (`stage`), as the host says.
    pub stage: crate::stage::Stage,
    /// Its camera, when it holds (`stage::view::settle`).
    pub shot: Option<crate::stage::Camera>,
    /// The free camera, while filming (`film`).
    pub film: Option<crate::film::Eye>,
    /// The camera crew's camera while it's on (`crew::step`).
    pub crew: Option<crate::film::Eye>,
    /// Its colors, when they hold.
    pub air_now: Option<crate::stage::Air>,
    /// Jumps taken since the ground.
    pub hops: u8,
    pub target: Option<Hit>,
    /// Water in the crosshair, nearer than any block: Interact with an
    /// item in hand uses it (a bucket filling, a rod cast).
    pub water: Option<IVec3>,
    /// The creature in the crosshair, nearer than any block.
    pub aim_body: Option<u64>,
    /// Another player in the crosshair, within reach.
    pub aim_player: Option<u32>,
    /// The name of the AI player in the crosshair, for the Talk prompt.
    pub aim_ai: Option<String>,
    /// The Green's arch in the crosshair, and what the HUD says about it.
    pub aim_arch: Option<(usize, String)>,
    /// The creation that has this player's controls (`input.focus`), as
    /// the host said.
    pub focus: Option<String>,
    /// The creation whose actions were live last frame, and those held.
    pub pressing: (Option<String>, Vec<String>),
    /// Actions held that work without being live (`always`), by creation.
    pub pressing_always: Vec<(String, String)>,
    /// What the live creation's buttons do, for the HUD.
    pub live_prompt: Option<String>,
    /// Lines creations show on this screen (`ui.show`), by (creation, id).
    pub pieces: std::collections::BTreeMap<(String, String), crate::script::Piece>,
    /// The question a creation asks this player now (`ui.ask`), as the host said.
    pub panel: Option<crate::script::Panel>,
    /// Subtitles for sounds just heard, and the seconds each has left.
    pub captions: Vec<(String, f32)>,
    /// Messages creations sent their client halves on this game, for
    /// `halves::run` to hand over.
    pub notes: Vec<crate::script::Note>,
    /// What the world told this game about the shop.
    pub shop: Vec<crate::shop::Tell>,
    /// How many lots of changes to the pockets creations have made here
    /// (`world.give`, `world.take`), for the host to know a report is new.
    pub pockets_seen: u32,
    /// What the player holds on the cursor over the backpack or a chest
    /// (a thing and how many). It's out of `pockets` while it's held, but
    /// still counts as theirs: pocket reports wait until it's put down, and
    /// what the host takes from them comes out of it as well.
    pub cursor: Option<(Thing, u32)>,
    /// What the player is waiting for to arrive in their pockets, so it lands
    /// on the cursor instead: (thing, how many).
    pub fetching: Option<(Thing, u32)>,
    /// Hurts (less than 0) and heals creations sent, for `walk` to apply
    /// in survival.
    pub health_due: f32,
    /// Where the latest hurt came from (`world.hurt`'s `from`), which
    /// `walk` pushes you away from; none for falls, fire and hunger.
    pub hurt_from: Option<Vec3>,
    /// Hurts creations sent that stop at some health (`world.hurt`'s
    /// `down_to`): (how much, the least it leaves), for `walk`.
    pub hurts: Vec<(f32, f32)>,
    /// How fast creations let this player heal by themselves
    /// (`world.healing`): 1 as usual, 0 not at all.
    pub healing: f32,
    /// How much faster what's in hand digs each kind of block
    /// and how hard a block it reaches (`world.digging`), and what breaking
    /// each block gives (`world.drops`), as the host last said.
    pub rules: items::Rules,
    /// Blocks this player placed and broke since the host last looked:
    /// (where, what it was, what it is now), for creations' block events.
    pub built: Vec<(IVec3, BlockId, BlockId)>,
    /// A sign this player just put down, to write on (`holders`).
    pub write: Option<IVec3>,
    /// Blocks walked since the last step's sound.
    stride: f32,
    regen: f32,
    /// Seconds since the last hurt, for the HUD's flash.
    pub hurt: f32,
    /// How red the screen's edges are from a hurt, 1 down to 0 (`hitfx`).
    pub vignette: f32,
    /// Strikes this player made since the last frame, for the red flash:
    /// (middle, size, yaw).
    pub strikes: Vec<crate::hitfx::Strike>,
    /// Other players this player struck since the last frame, to turn them
    /// red as a struck creature turns.
    pub struck: Vec<u32>,
    /// Where the player was last hurt too badly, for the map's marker.
    pub fell_at: Option<Vec3>,
    /// The same, for telling the host (creations' `player_fell`).
    pub fell: Option<Vec3>,
    /// XP in this world, as the host last said (none till it has).
    pub xp: Option<u32>,
    /// The level shown last, for saying when it goes up.
    pub level_seen: Option<u32>,
    /// The goals done in this world, as the host last said (none till it has),
    /// and which of them have been announced (none until the first list, so
    /// arriving with goals done announces nothing).
    pub done: Option<std::collections::BTreeSet<String>>,
    pub done_seen: Option<std::collections::BTreeSet<String>>,
    /// How much faster than usual this player digs (`world.haste`).
    pub haste: f32,
    /// What perks creations grant this player now (`world.perk`), in
    /// `script::PERKS` order.
    pub perks: [f32; crate::script::PERKS.len()],
    /// Breath left under water, in seconds (survival).
    pub air: f32,
    /// The foot of the bed this player last lay in, where they wake.
    pub bed: Option<IVec3>,
    /// Where a command has them wake instead (`/spawnpoint`), till they lie
    /// in a bed: the host says.
    pub wake: Option<Vec3>,
    /// Where this world starts players when it isn't the hill: the column
    /// (x, z) its starting biome is nearest.
    pub spawn: Option<(f32, f32)>,
    /// Morning came while everyone slept: the screen fades up from dark.
    pub woke: bool,
    /// Where a creation sent this player (`world.send`), and what it called
    /// the place, for `waypoints::travel` to go at once.
    pub sent: Option<(Vec3, String, Option<Vec3>)>,
    /// The swing asked for since the view last looked (`held::mine`): a
    /// blow wins over a push.
    pub swung: Option<crate::held::Swing>,
    /// Swings so far, counting round, for other players' games to swing
    /// this player's arm (`net::PlayerSnap::swings`).
    pub swings: u8,
}

impl Default for Me {
    fn default() -> Self {
        Self {
            pos: Vec3::new(START.x + 0.5, 60.0, START.z + 0.5),
            step_lag: 0.0,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: -0.12,
            on_ground: false,
            sneak: 0.0,
            flying: false,
            can_fly: true,
            sprint: false,
            hop: 0.0,
            in_water: false,
            under_water: false,
            slot: 0,
            pockets: Slots::starting(STARTER_HOTBAR),
            jumped: false,
            health: MAX_HEALTH,
            absorb: 0.0,
            absorb_left: 0.0,
            effort: 0.0,
            fall_from: 0.0,
            last_jump: -10.0,
            breaking: None,
            break_grace: 0.0,
            repeat: 0.0,
            hit_wait: 0.0,
            riding: None,
            seat: None,
            view: View::First,
            stage: Default::default(),
            shot: None,
            film: None,
            crew: None,
            air_now: None,
            hops: 0,
            target: None,
            water: None,
            aim_body: None,
            aim_player: None,
            aim_ai: None,
            aim_arch: None,
            focus: None,
            pressing: (None, vec![]),
            pressing_always: vec![],
            live_prompt: None,
            pieces: Default::default(),
            panel: None,
            captions: vec![],
            notes: vec![],
            shop: vec![],
            pockets_seen: 0,
            cursor: None,
            fetching: None,
            health_due: 0.0,
            hurt_from: None,
            hurts: vec![],
            healing: 1.0,
            rules: Default::default(),
            built: vec![],
            write: None,
            stride: 0.0,
            regen: 0.0,
            hurt: 9.0,
            vignette: 0.0,
            strikes: vec![],
            struck: vec![],
            fell_at: None,
            fell: None,
            xp: None,
            level_seen: None,
            done: None,
            done_seen: None,
            haste: 1.0,
            perks: [0.0; crate::script::PERKS.len()],
            air: BREATH,
            bed: None,
            wake: None,
            spawn: None,
            woke: false,
            sent: None,
            swung: None,
            swings: 0,
        }
    }
}

impl Me {
    /// A creation has taken the hotbar away (`ui.hotbar`): no slots to
    /// choose, nothing dropped, no backpack.
    pub fn no_hotbar(&self) -> bool {
        self.pieces.values().any(|p| p.at == crate::script::NO_HOTBAR)
    }

    /// Whether a creation has taken this player's map away (`ui.map`).
    pub fn map_hidden(&self) -> bool {
        self.pieces.values().any(|p| p.at == crate::script::NO_MAP)
    }

    /// What a creation shows this player, or asks them, from the host.
    pub fn show(&mut self, change: crate::script::UiChange) {
        match change {
            crate::script::UiChange::Piece { creation, id, piece: Some(p) } => {
                self.pieces.insert((creation, id), p);
            }
            crate::script::UiChange::Piece { creation, id, piece: None } => {
                self.pieces.remove(&(creation, id));
            }
            crate::script::UiChange::Panel(p) => self.panel = p,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * (EYE - 0.25 * self.sneak)
    }

    pub fn forward(&self) -> Vec3 {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0) * Vec3::NEG_Z
    }

    /// Puts the player on the ground at the start, or standing at a given
    /// spot (beside their bed).
    pub fn respawn(&mut self, w: &Voxels, at: Option<Vec3>) {
        self.pos = match at {
            Some(p) => p,
            None => {
                let p = match self.spawn {
                    Some((x, z)) => Vec3::new(x, 0.0, z),
                    None => Vec3::new(START.x + 0.5, 0.0, START.z + 0.5),
                };
                let top = w.top(p.x.floor() as i32, p.z.floor() as i32);
                Vec3::new(p.x, top as f32 + 1.01, p.z)
            }
        };
        self.vel = Vec3::ZERO;
        self.yaw = 0.0;
        self.pitch = -0.12;
        self.health = MAX_HEALTH;
        self.fall_from = self.pos.y;
        self.riding = None;
        self.flying = false;
        self.air = BREATH;
    }

    /// Puts the player at a spot as it is (a trip to a waypoint), keeping
    /// which way they face.
    pub fn place(&mut self, at: Vec3) {
        // the host hears it's a jump, not a run (it takes one only where
        // the world lets players teleport)
        self.jumped = true;
        self.pos = at;
        self.vel = Vec3::ZERO;
        self.fall_from = at.y;
        self.flying = false;
        self.breaking = None;
    }

    /// Puts one of a thing in the pockets (survival), if there's room.
    pub fn give(&mut self, t: Thing) -> bool {
        self.pockets.give(t, 1) == 1
    }

    /// What's carried, by thing (survival).
    pub fn carried(&self) -> Vec<(Thing, u32)> {
        self.pockets.carried()
    }

    /// Things a creation gave (more) or took (fewer), as the host worked
    /// them out on its copy of these pockets.
    pub fn change_pockets(&mut self, changes: &[(Thing, i32)]) {
        for &(t, d) in changes {
            if d > 0 {
                let mut n = (d as u32).min(crate::script::MAX_GIVE);
                // what's been asked for goes to the cursor
                if let Some((want, left)) = self.fetching.filter(|f| f.0 == t) {
                    let room = match self.cursor {
                        None => items::stack(t),
                        Some((c, k)) if c == t => items::stack(t).saturating_sub(k),
                        Some(_) => 0,
                    };
                    let k = n.min(left).min(room);
                    if k > 0 {
                        self.cursor = Some((t, self.cursor.map_or(0, |c| c.1) + k));
                        n -= k;
                    }
                    self.fetching = (k > 0 && left > k).then_some((want, left - k));
                }
                self.pockets.give(t, n);
            } else if d < 0 {
                let mut n = d.unsigned_abs();
                let k = n.min(self.pockets.count(t));
                self.pockets.take(t, k);
                n -= k;
                // what's on the cursor is still theirs to lose
                if let (Some((c, held)), true) = (self.cursor, n > 0) {
                    if c == t {
                        let k = n.min(held);
                        self.cursor = (held > k).then_some((c, held - k));
                    }
                }
            }
        }
        self.pockets.refill(self.slot);
    }

    /// Puts what's on the cursor back in the pockets, as far as it fits;
    /// what doesn't is the number returned.
    pub fn put_cursor_away(&mut self) -> u32 {
        self.fetching = None;
        let Some((t, n)) = self.cursor.take() else { return 0 };
        let k = self.pockets.give(t, n);
        n - k
    }

    /// Swings what's in hand: a blow (digging, chopping, striking) or a
    /// push (placing, using). Only what's in hand and the arm move.
    pub fn swing(&mut self, kind: Swing) {
        self.swings = self.swings.wrapping_add(1);
        if self.swung != Some(Swing::Strike) {
            self.swung = Some(kind);
        }
    }

    /// While Break is held: true once every `every` seconds, from the press.
    fn knock(&mut self, dt: f32, every: f32) -> bool {
        self.repeat -= dt;
        let now = self.repeat <= 0.0;
        if now {
            self.repeat = every;
        }
        now
    }

    /// Notes a block this player changed, for the host to tell creations.
    fn note_built(&mut self, at: IVec3, old: BlockId, new: BlockId) {
        if self.built.len() < 256 {
            self.built.push((at, old, new));
        }
    }

    /// Tosses one of what's in hand, or all of it: says what happened and
    /// which slot to toss. The host takes it out of their pockets and puts
    /// it on the ground in front of them.
    pub fn throw_away(&self, all: bool, survival: bool) -> (String, Option<u8>) {
        let slot = self.slot.min(HOTBAR - 1);
        let s = self.pockets.0[slot];
        if !survival {
            (
                "In creative you have everything, so there's nothing to throw away".to_string(),
                None,
            )
        } else if s.empty() {
            ("Nothing in hand to throw away".to_string(), None)
        } else {
            let n = if all { s.count } else { 1 };
            (
                format!(
                    "Tossed {}{}",
                    if n > 1 {
                        format!("{n} ")
                    } else {
                        String::new()
                    },
                    crate::items::name(s.thing)
                ),
                Some(slot as u8),
            )
        }
    }

    /// What's in hand: the hotbar's chosen slot, or nothing (0) when it's
    /// an empty one in survival.
    pub fn held(&self, survival: bool) -> Thing {
        let s = self.pockets.0[self.slot.min(HOTBAR - 1)];
        if survival && s.empty() { 0 } else { s.thing }
    }

    /// How much faster than by hand the thing in hand breaks a block in
    /// survival, as creations' `world.digging` said: 0 when it needs
    /// something better in hand (`world.drops`).
    pub fn dig_speed(&self, block: BlockId) -> f32 {
        let held = self.held(true);
        if !self.rules.can_break(held, block) {
            return 0.0;
        }
        self.rules.speed(held, block) * self.haste
    }

    /// A hurt: absorption takes what it can first, then health.
    pub fn hurt(&mut self, amount: f32) {
        let soaked = amount.min(self.absorb).max(0.0);
        self.absorb -= soaked;
        if self.absorb <= 0.0 {
            self.absorb = 0.0;
            self.absorb_left = 0.0;
        }
        self.health -= amount - soaked;
        self.hurt = 0.0;
        self.vignette = 1.0;
    }

    /// Absorption from a creation: at least `points` for `seconds` (0 takes
    /// it away).
    pub fn absorbing(&mut self, points: f32, seconds: f32) {
        if points <= 0.0 {
            self.absorb = 0.0;
            self.absorb_left = 0.0;
        } else if points >= self.absorb {
            self.absorb = points.min(crate::script::MAX_ABSORB as f32);
            self.absorb_left = seconds.clamp(1.0, crate::script::MAX_ABSORB_SECONDS as f32);
        }
    }
}

/// Whether the body standing at `pos` is in water (feet or middle).
pub fn wet(w: &Voxels, pos: Vec3) -> bool {
    blocks::is_water(w.at(pos.floor().as_ivec3())) || blocks::is_water(w.at((pos + Vec3::Y * 0.9).floor().as_ivec3()))
}

/// Whether an eye at `eye` is under the water's surface.
pub fn under_water(w: &Voxels, eye: Vec3) -> bool {
    let p = eye.floor().as_ivec3();
    blocks::is_water(w.at(p)) && (blocks::is_water(w.at(p + IVec3::Y)) || eye.y.fract() < 0.88)
}

/// Where the water's surface is above a spot that's in water: the top of
/// the water there (as drawn, a little under the block's top).
pub fn surface(w: &Voxels, at: Vec3) -> f32 {
    let mut p = at.floor().as_ivec3();
    let mut n = 0;
    while blocks::is_water(w.at(p + IVec3::Y)) && n < 256 {
        p.y += 1;
        n += 1;
    }
    p.y as f32 + 0.88
}

/// Whether a body standing at `pos` is on a ladder or vines.
pub fn on_ladder(w: &Voxels, pos: Vec3) -> bool {
    [0.1, 1.0].iter().any(|&up| blocks::is_climbable(w.at((pos + Vec3::Y * up).floor().as_ivec3())))
}

/// How quickly speed goes toward what's wished for. Landing from a sprint
/// jump still going the same way, faster than the ground's speed, eases the
/// extra off instead of stopping it short; turning or letting go grips at once.
pub fn ground_grip(on_ground: bool, now: Vec2, target: Vec2) -> f32 {
    if !on_ground {
        return GRIP_AIR;
    }
    let ahead = now.dot(target.normalize_or_zero());
    if target.length() > 0.5 && now.length() > target.length() && ahead > now.length() * 0.9 {
        GRIP_LANDING
    } else {
        GRIP_GROUND
    }
}

/// One frame of swimming: jump swims up, crouch down, and with neither the
/// player floats up to rest with their eyes just over the surface. Under
/// water, swimming forward goes the way they look. Every speed eases to
/// where it's going, so the view never bobs.
fn swim(vel: &mut Vec3, me: &Me, w: &Voxels, wish: Vec3, up: bool, down: bool, dt: f32) {
    let speed = if me.sprint { SWIM_FAST } else { SWIM };
    let grip = (dt * WATER_GRIP).min(1.0);
    let mut target = wish * speed;
    let along = wish.length();
    let rise = if up {
        SWIM_UP
    } else if down {
        -SWIM_UP
    } else if me.under_water && along > 0.1 && me.pitch.abs() > 0.2 {
        // diving or coming up the way they look
        let look = me.forward();
        target = (Vec3::new(look.x, 0.0, look.z).normalize_or_zero() * me.pitch.cos() * along) * speed;
        me.pitch.sin() * along * speed
    } else if along > 0.1 {
        // swimming along: stay up at the surface, easing in (critically
        // damped with the grip below) so there's no bounce
        let rest = surface(w, me.pos) - FLOAT;
        ((rest - me.pos.y) * WATER_GRIP / 4.0).clamp(-1.5, 3.0)
    } else {
        // treading water takes swimming up: let go and you sink, gently
        -SINK
    };
    vel.x += (target.x - vel.x) * grip;
    vel.z += (target.z - vel.z) * grip;
    vel.y += (rise - vel.y) * grip;
}

/// Whether a swimmer at `pos` pushing `wish` is against a bank they can
/// climb out onto: a block at the water's height with room above it.
fn can_climb_out(w: &Voxels, pos: Vec3, wish: Vec3) -> bool {
    let ahead = pos + wish.normalize_or_zero() * (HALF_W + 0.4);
    let foot = ahead.floor().as_ivec3();
    // the bank's top is within reach of the surface
    (0..=1).any(|dy| {
        let bank = foot + IVec3::Y * dy;
        blocks::is_solid(w.at(bank)) && !blocks::is_solid(w.at(bank + IVec3::Y)) && !blocks::is_solid(w.at(bank + IVec3::Y * 2)) && (bank.y + 1) as f32 - pos.y < 1.7
    })
}

/// How high a walker steps up without jumping: a slab or a stair.
pub const STEP: f32 = 0.55;

/// Whether a box (min corner, size) overlaps anything solid.
pub fn blocked(w: &Voxels, min: Vec3, size: Vec3) -> bool {
    let mut any = false;
    solids(w, min, size, |_, _| {
        any = true;
        true
    });
    any
}

/// Calls `f` with each solid box (its min and max corners) that a box (min
/// corner, size) overlaps, until `f` says to stop: whole blocks, and the
/// boxes of stairs and slabs.
fn solids(w: &Voxels, min: Vec3, size: Vec3, mut f: impl FnMut(Vec3, Vec3) -> bool) {
    let max = min + size;
    let a = min.floor().as_ivec3();
    let b = (max - Vec3::splat(1e-4)).floor().as_ivec3();
    // one cell lower too: a fence stands taller than its own cell
    for y in a.y - 1..=b.y {
        for z in a.z..=b.z {
            for x in a.x..=b.x {
                let at = Vec3::new(x as f32, y as f32, z as f32);
                if y < a.y && (y < MIN_Y || !w.loaded(x, z) || !matches!(blocks::collide(w.get(x, y, z)), blocks::Collide::Boxes)) {
                    continue;
                }
                // bedrock's floor, and land that isn't made yet
                if y < MIN_Y || !w.loaded(x, z) {
                    if f(at, at + Vec3::ONE) {
                        return;
                    }
                    continue;
                }
                match blocks::collide(w.get(x, y, z)) {
                    blocks::Collide::None => {}
                    blocks::Collide::Full => {
                        if f(at, at + Vec3::ONE) {
                            return;
                        }
                    }
                    blocks::Collide::Boxes => {
                        let id = w.get(x, y, z);
                        for (l, h) in blocks::collide_boxes(id, |d| w.at(IVec3::new(x, y, z) + IVec3::from(blocks::SIDES[d]))) {
                            let (lo, hi) = (at + l, at + h);
                            if lo.cmplt(max).all() && hi.cmpgt(min).all() && f(lo, hi) {
                                return;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// How hard a hurt pushes you back (blocks a second; a step or less).
pub const KNOCKBACK: f32 = 4.0;

/// Moves a body of the given half width and height by `d`, one axis at a
/// time, stopping at blocks. Returns which axes hit something.
pub fn move_body(w: &Voxels, pos: &mut Vec3, d: Vec3, half: f32, height: f32) -> BVec3 {
    let mut hit = BVec3::FALSE;
    let steps = (d.abs().max_element() / 0.35).ceil().max(1.0) as i32;
    let s = d / steps as f32;
    for _ in 0..steps {
        for axis in [1usize, 0, 2] {
            if s[axis] == 0.0 {
                continue;
            }
            let mut p = *pos;
            p[axis] += s[axis];
            let min = Vec3::new(p.x - half, p.y, p.z - half);
            let size = Vec3::new(half * 2.0, height, half * 2.0);
            if blocked(w, min, size) {
                match axis {
                    0 => hit.x = true,
                    1 => hit.y = true,
                    _ => hit.z = true,
                }
                // slide up to the face of what it hit
                let mut face = if s[axis] > 0.0 { f32::MAX } else { f32::MIN };
                solids(w, min, size, |lo, hi| {
                    face = if s[axis] > 0.0 { face.min(lo[axis]) } else { face.max(hi[axis]) };
                    false
                });
                let reach = if axis == 1 { height } else { half };
                p[axis] = if s[axis] > 0.0 {
                    face - reach - 1e-3
                } else if axis != 1 {
                    face + half + 1e-3
                } else {
                    face
                };
                let min2 = Vec3::new(p.x - half, p.y, p.z - half);
                if blocked(w, min2, size) || (p[axis] - pos[axis]) * s[axis] < 0.0 {
                    p[axis] = pos[axis];
                }
            }
            *pos = p;
        }
    }
    hit
}

/// Walks a ray through the blocks (Amanatides and Woo) to the first one that
/// can be broken.
pub fn raycast(w: &Voxels, from: Vec3, dir: Vec3, reach: f32) -> Option<Hit> {
    ray(w, from, dir, reach, |id| id != AIR && id != WATER)
}

/// The water a ray reaches before any block, if it does.
pub fn water_ahead(w: &Voxels, from: Vec3, dir: Vec3, reach: f32) -> Option<IVec3> {
    ray(w, from, dir, reach, |id| id != AIR).filter(|h| h.id == WATER).map(|h| h.block)
}

/// Where a ray first meets any of a block's boxes (in sixteenths of the
/// block at `p`): the side it comes in by, if it does within `reach`.
fn ray_boxes(from: Vec3, dir: Vec3, p: IVec3, boxes: &[blocks::Cuboid], reach: f32) -> Option<IVec3> {
    let base = p.as_vec3();
    let mut best: Option<(f32, IVec3)> = None;
    for b in boxes {
        let lo = base + Vec3::new(b.from[0] as f32, b.from[1] as f32, b.from[2] as f32) / 16.0;
        let hi = base + Vec3::new(b.to[0] as f32, b.to[1] as f32, b.to[2] as f32) / 16.0;
        let (mut near, mut far, mut side) = (0.0f32, reach, IVec3::ZERO);
        let mut ok = true;
        for axis in 0..3 {
            let (o, d, l, h) = (from[axis], dir[axis], lo[axis], hi[axis]);
            if d.abs() < 1e-9 {
                if o < l || o > h {
                    ok = false;
                    break;
                }
                continue;
            }
            let (t0, t1) = ((l - o) / d, (h - o) / d);
            let (t_in, t_out) = if t0 < t1 { (t0, t1) } else { (t1, t0) };
            if t_in > near {
                near = t_in;
                side = IVec3::ZERO;
                side[axis] = if d > 0.0 { -1 } else { 1 };
            }
            far = far.min(t_out);
            if near > far {
                ok = false;
                break;
            }
        }
        if ok && best.is_none_or(|(t, _)| near < t) {
            best = Some((near, side));
        }
    }
    best.map(|(_, n)| n)
}

/// Walks a ray to the first block `stop` says.
fn ray(w: &Voxels, from: Vec3, dir: Vec3, reach: f32, stop: impl Fn(BlockId) -> bool) -> Option<Hit> {
    let mut p = from.floor().as_ivec3();
    let step = dir.signum().as_ivec3();
    let next = |v: f32, s: i32, p: i32| {
        if s > 0 { p as f32 + 1.0 - v } else { v - p as f32 }
    };
    let inv = Vec3::new(1.0 / dir.x.abs().max(1e-9), 1.0 / dir.y.abs().max(1e-9), 1.0 / dir.z.abs().max(1e-9));
    let mut t_max = Vec3::new(next(from.x, step.x, p.x) * inv.x, next(from.y, step.y, p.y) * inv.y, next(from.z, step.z, p.z) * inv.z);
    let mut normal = IVec3::ZERO;
    let mut t = 0.0;
    while t <= reach {
        let id = w.at(p);
        if stop(id) {
            // only the part of the cell that's there can be aimed at
            match blocks::shape(id) {
                Shape::Cross | Shape::Model => {
                    let boxes = blocks::select_boxes(id, |d| w.at(p + IVec3::from(blocks::SIDES[d])));
                    let local = from - p.as_vec3();
                    let best = boxes.into_iter().filter_map(|b| blocks::ray_box(b, local, dir, reach)).min_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some((_, n)) = best {
                        return Some(Hit { block: p, normal: if n == IVec3::ZERO { normal } else { n }, id });
                    }
                }
                _ => return Some(Hit { block: p, normal, id }),
            }
        }
        if t_max.x < t_max.y && t_max.x < t_max.z {
            p.x += step.x;
            t = t_max.x;
            t_max.x += inv.x;
            normal = IVec3::new(-step.x, 0, 0);
        } else if t_max.y < t_max.z {
            p.y += step.y;
            t = t_max.y;
            t_max.y += inv.y;
            normal = IVec3::new(0, -step.y, 0);
        } else {
            p.z += step.z;
            t = t_max.z;
            t_max.z += inv.z;
            normal = IVec3::new(0, 0, -step.z);
        }
    }
    None
}

pub fn look(c: Res<Controls>, focus: Res<Focus>, mut me: ResMut<Me>, zoom: Option<Res<crate::render::Zoom>>) {
    if !focus.playing() {
        return;
    }
    // zoomed in, the same turn of the mouse or stick moves the view as far
    // across the picture as it does out (the field of view's share)
    let k = zoom.map_or(1.0, |z| crate::render::zoomed(z.0));
    // a game's top, side or fixed view: the picture stands still, and looking
    // round turns the player in it
    if me.shot.as_ref().is_some_and(|s| s.steers()) {
        me.yaw -= c.look.x * k;
        me.pitch = (me.pitch - c.look.y * k).clamp(-1.2, 0.6);
        return;
    }
    me.yaw -= c.look.x * k;
    me.pitch = (me.pitch - c.look.y * k).clamp(-1.55, 1.55);
}

/// The item that stands in for dying when it's in hand, and what it leaves.
pub const TOTEM: &str = "Totem of undying";
const TOTEM_HEALTH: f32 = 2.0;
const TOTEM_GOLD: f32 = 4.0;
const TOTEM_SECONDS: f32 = 8.0;

/// `from` turned toward `to` by at most a share of the way, the short way
/// round.
pub fn turned(from: f32, to: f32, share: f32) -> f32 {
    let d = (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    from + d * share.clamp(0.0, 1.0)
}

pub fn walk(
    c: Res<Controls>,
    focus: Res<Focus>,
    settings: Res<Settings>,
    voxels: Res<Voxels>,
    time: Res<Time>,
    mut me: ResMut<Me>,
    mut toasts: ResMut<crate::ui::Toasts>,
    mut heard: ResMut<crate::sound::Heard>,
    lib: Option<Res<crate::creations::Library>>,
) {
    let dt = time.delta_secs().min(0.05);
    let now = time.elapsed_secs_f64();
    me.hurt += dt;
    // a new level, said once (not the one a player arrives with)
    if let Some(xp) = me.xp {
        let level = crate::script::xp_level(xp).0;
        if me.level_seen.is_some_and(|l| level > l) && settings.survival {
            toasts.push(format!("Level {level}"));
            heard.game("chime", me.pos + Vec3::Y * 1.6, 0.5, 1.2);
        }
        me.level_seen = Some(level);
    }
    // a goal done, said once
    if let Some(done) = &me.done {
        if let Some(seen) = &me.done_seen {
            let fresh: Vec<_> = done.difference(seen).cloned().collect();
            for k in &fresh {
                if let Some(l) = crate::goals::find(k) {
                    toasts.push(format!("Goal: {}", l.goal.title));
                    heard.game("chime", me.pos + Vec3::Y * 1.6, 0.5, 1.5);
                }
            }
        }
        if me.done_seen.as_ref() != Some(done) {
            me.done_seen = Some(done.clone());
        }
    }
    // absorption wears off
    if me.absorb > 0.0 {
        me.absorb_left -= dt;
        if me.absorb_left <= 0.0 {
            me.absorb = 0.0;
        }
    }
    // what creations did to your health, in survival
    let due = std::mem::take(&mut me.health_due);
    let before = me.health;
    if settings.survival && due < 0.0 {
        me.hurt(-due);
    } else if settings.survival && due > 0.0 {
        me.health = (me.health + due).min(MAX_HEALTH);
    }
    let had_hurts = !me.hurts.is_empty();
    for (n, down_to) in std::mem::take(&mut me.hurts) {
        if settings.survival && me.health > down_to {
            let n = n.min(me.health - down_to);
            me.hurt(n);
        }
    }
    // a blow pushes you back a little, short and low (Settings, Knockback)
    // the source goes with the hurt it came for, even one armor soaked up
    let from = if me.health < before || due != 0.0 || had_hurts { me.hurt_from.take() } else { None };
    if settings.survival && settings.knockback && me.health < before && me.riding.is_none() && me.seat.is_none() && !me.flying && !settings.spectator {
        if let Some(back) = knock_away(me.pos, from) {
            me.vel.x += back.x * KNOCKBACK;
            me.vel.z += back.z * KNOCKBACK;
            if me.on_ground {
                me.vel.y = me.vel.y.max(2.0);
            }
        }
    }
    if me.riding.is_some() {
        me.vel = Vec3::ZERO;
        me.fall_from = me.pos.y;
        return;
    }
    // sitting: still, a little lower, until a move, a jump or crouching, or
    // the seat going
    if let Some(seat) = me.seat {
        let gone = !blocks::is_seat(voxels.at(seat));
        if gone || c.jump_pressed || c.crouch || (focus.playing() && c.mv.length() > 0.3) {
            me.seat = None;
            me.pos = seat.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
            me.vel = Vec3::ZERO;
        } else {
            me.pos = blocks::seat_spot(seat);
            me.vel = Vec3::ZERO;
            me.fall_from = me.pos.y;
            return;
        }
    }
    let playing = focus.playing();
    let mv = if playing { c.mv } else { Vec2::ZERO };
    // a game's own camera that stands still: up on the stick is up the
    // picture, and the player turns to where they walk
    let steer = me.shot.as_ref().filter(|s| s.steers()).map(|s| (s.heading(me.pos), s.lane && s.view == crate::stage::View::Side));
    let mv = if steer.is_some_and(|s| s.1) { Vec2::new(mv.x, 0.0) } else { mv };
    let way = steer.map_or(me.yaw, |s| s.0);
    let fwd = Vec3::new(-way.sin(), 0.0, -way.cos());
    let right = Vec3::new(fwd.z * -1.0, 0.0, fwd.x);
    let wish = (fwd * mv.y + right * mv.x).clamp_length_max(1.0);
    if steer.is_some() && wish.length() > 0.2 && c.look.length() < 0.002 {
        me.yaw = turned(me.yaw, (-wish.x).atan2(-wish.z), dt * 12.0);
    }
    let moves = me.stage.moves();

    if settings.sprint_hold {
        me.sprint = playing && c.sprint;
    } else if playing && c.sprint_pressed {
        me.sprint = !me.sprint;
    }
    // a spectator floats through everything
    if settings.spectator {
        me.flying = true;
    } else if !me.can_fly && !moves.fly {
        me.flying = false;
    }
    if steer.map_or(mv.y <= 0.1, |_| wish.length() <= 0.1) {
        me.sprint = false;
    }
    // too hungry to run
    if settings.survival && crate::vitals::food_of(&me).is_some_and(|(food, _)| food <= WINDED_AT) {
        me.sprint = false;
    }
    if playing && c.jump_pressed {
        if (me.can_fly || moves.fly) && now - me.last_jump < 0.3 && moves.jumps < 2 {
            me.flying = !me.flying;
            me.vel.y = 0.0;
            me.last_jump = -10.0;
        } else {
            me.last_jump = now;
        }
    }
    // somewhere made since the player got there (a trip or a respawn out
    // past the island): up out of whatever's grown there
    let body = |p: Vec3| (Vec3::new(p.x - HALF_W, p.y, p.z - HALF_W), Vec3::new(HALF_W * 2.0, HEIGHT, HALF_W * 2.0));
    if !settings.spectator && voxels.loaded(me.pos.x.floor() as i32, me.pos.z.floor() as i32) {
        let mut p = me.pos;
        while p.y < WY as f32 && { let (a, b) = body(p); blocked(&voxels, a, b) } {
            p.y = p.y.floor() + 1.0;
        }
        if p.y != me.pos.y {
            me.pos = p;
            me.fall_from = p.y;
        }
    }
    let was_wet = me.in_water;
    me.in_water = wet(&voxels, me.pos);
    me.under_water = under_water(&voxels, me.eye());
    let deep = blocks::is_water(voxels.at((me.pos + Vec3::Y * 0.9).floor().as_ivec3()));
    // breath: in survival the air under water runs down (gills hold it) and
    // comes back in a few seconds at the top; once it's gone, drowning hurts
    if settings.survival && !settings.spectator && !me.flying && me.under_water && me.perks[GILLS] <= 0.0 {
        me.air -= dt;
        if me.air < -1.0 {
            me.air = 0.0;
            me.hurt(2.0);
        }
    } else {
        me.air = (me.air + dt * 8.0).min(BREATH);
    }
    if me.in_water && !was_wet && me.vel.y < -3.0 {
        heard.game("splash", me.pos, 0.5, 1.0);
    }

    let mut vel = me.vel;
    let climbing = !me.flying && !settings.spectator && !me.in_water && on_ladder(&voxels, me.pos);
    if me.flying {
        let speed = if me.sprint { FLY * 1.8 } else { FLY } * moves.speed;
        let target = wish * speed;
        vel.x += (target.x - vel.x) * (dt * 10.0).min(1.0);
        vel.z += (target.z - vel.z) * (dt * 10.0).min(1.0);
        let up = if playing && c.jump { 1.0 } else { 0.0 } - if playing && c.crouch { 1.0 } else { 0.0 };
        vel.y += (up * speed * 0.8 - vel.y) * (dt * 10.0).min(1.0);
    } else if me.in_water && (!me.on_ground || me.under_water || deep && playing && (c.jump || c.crouch)) {
        swim(&mut vel, &me, &voxels, wish, playing && c.jump, playing && c.crouch, dt);
    } else {
        let speed = if playing && c.crouch { SNEAK } else if me.sprint { SPRINT } else { WALK };
        // hopping while sprinting builds momentum; walking or stopping loses it
        if !me.sprint || me.in_water || climbing {
            me.hop = 0.0;
        } else if me.on_ground {
            me.hop = (me.hop - dt * HOP_FADE).max(0.0);
        }
        let speed = if me.sprint && me.hop > 0.0 { speed * (1.0 + me.hop) } else { speed };
        // in the air a sprint jump is a little quicker than running
        let speed = if me.sprint && !me.on_ground { speed * 1.1 } else { speed };
        let speed = if me.in_water { speed * 0.6 } else { speed };
        let speed = speed * (1.0 + STRIDE_STEP * me.perks[STRIDE].min(3.0)) * moves.speed;
        let target = wish * speed;
        let grip = ground_grip(me.on_ground, Vec2::new(vel.x, vel.z), Vec2::new(target.x, target.z));
        vel.x += (target.x - vel.x) * (dt * grip).min(1.0);
        vel.z += (target.z - vel.z) * (dt * grip).min(1.0);
        if climbing {
            // on a ladder: moving or jumping climbs, crouching holds on,
            // and letting go slides gently down
            let target = if playing && c.crouch {
                0.0
            } else if playing && (c.jump || wish.length() > 0.3) {
                CLIMB
            } else {
                -CLIMB_DOWN
            };
            vel.y += (target - vel.y) * (dt * 12.0).min(1.0);
        } else {
            vel.y -= GRAVITY * moves.gravity * dt;
            vel.y = vel.y.max(if me.perks[FEATHER] > 0.0 { -SLOW_FALL } else { -60.0 });
            // a second jump in the air, where a game gives one
            let again = !me.on_ground && playing && c.jump_pressed && me.hops < moves.jumps && moves.jumps > 1;
            if (playing && c.jump && me.on_ground || again) && moves.jump > 0.0 {
                vel.y = JUMP * (1.0 + LEAP_STEP * me.perks[LEAP].min(3.0)) * moves.jump;
                me.hops = if me.on_ground { 1 } else { me.hops.max(1) + 1 };
                if me.sprint {
                    me.hop = (me.hop + HOP_ADD).min(HOP_MAX);
                }
                if settings.survival {
                    me.effort += if me.sprint { 0.2 } else { 0.05 };
                }
            }
        }
    }
    // crouching: the eye sinks a little, and the edge of a block holds you
    let sneaking = playing && c.crouch && me.on_ground && !me.flying && !me.in_water && !climbing && !settings.spectator;
    me.sneak += ((sneaking as i32 as f32) - me.sneak) * (dt * 12.0).min(1.0);
    let mut pos = me.pos;
    let hit = if settings.spectator {
        pos += vel * dt;
        BVec3::FALSE
    } else {
        move_body(&voxels, &mut pos, vel * dt, HALF_W, HEIGHT)
    };
    // walking into a slab or a stair: up onto it, the eye easing after
    let mut hit = hit;
    if (hit.x || hit.z) && me.on_ground && !me.flying && !settings.spectator && !me.in_water {
        let d = vel * dt;
        let mut up = me.pos;
        if !move_body(&voxels, &mut up, Vec3::Y * STEP, HALF_W, HEIGHT).y {
            let across = move_body(&voxels, &mut up, Vec3::new(d.x, 0.0, d.z), HALF_W, HEIGHT);
            let down = move_body(&voxels, &mut up, Vec3::Y * -(STEP + 0.05), HALF_W, HEIGHT);
            let went = |p: Vec3| Vec2::new(p.x - me.pos.x, p.z - me.pos.z).length();
            if down.y && up.y > pos.y + 0.01 && went(up) > went(pos) + 1e-3 {
                me.step_lag = (me.step_lag + up.y - pos.y).min(1.0);
                pos = up;
                hit = BVec3::new(across.x, true, across.z);
            }
        }
    }
    // crouching at an edge: a step that would leave nothing underfoot isn't taken
    if sneaking && vel.y <= 0.0 {
        let supported = |p: Vec3| {
            let mut q = p;
            move_body(&voxels, &mut q, Vec3::NEG_Y * 0.6, HALF_W, HEIGHT).y
        };
        if supported(me.pos) && !supported(pos) {
            let (x_only, z_only) = (Vec3::new(pos.x, pos.y, me.pos.z), Vec3::new(me.pos.x, pos.y, pos.z));
            if supported(x_only) {
                pos = x_only;
                vel.z = 0.0;
            } else if supported(z_only) {
                pos = z_only;
                vel.x = 0.0;
            } else {
                pos = Vec3::new(me.pos.x, pos.y, me.pos.z);
                vel.x = 0.0;
                vel.z = 0.0;
            }
        }
    }
    me.step_lag *= (-dt * 14.0).exp();
    let landed = hit.y && vel.y < 0.0;
    // swimming into a bank one block high: up and out over it
    if me.in_water && !me.flying && (hit.x || hit.z) && wish.length() > 0.3 && can_climb_out(&voxels, pos, wish) {
        vel.y = vel.y.max(4.4);
    }
    if hit.x { vel.x = 0.0 }
    if hit.z { vel.z = 0.0 }
    if hit.y { vel.y = 0.0 }
    // water breaks a fall even when it's the frame it lands in
    let wet_now = me.in_water || wet(&voxels, pos);
    // a little variety in each step
    let wobble = 0.92 + (now * 7.3).fract() as f32 * 0.16;
    let under = crate::sound::material(voxels.at((pos - Vec3::Y * 0.1).floor().as_ivec3()));
    // fall damage, in survival
    if landed {
        let fell = me.fall_from - pos.y;
        if fell > 1.2 && !wet_now {
            if let Some(n) = under.step() {
                heard.game(n, pos, 0.55, wobble * 0.85);
            }
        }
        if settings.survival && !wet_now && fell >= 4.0 && me.perks[FEATHER] <= 0.0 {
            // no one's hurt by landing their own jump
            let own = (JUMP * moves.jump).powi(2) / (2.0 * GRAVITY * moves.gravity) * moves.jumps as f32;
            let past = (fell - own.max(3.0)).floor();
            if past > 0.0 {
                me.hurt(past);
            }
        }
    }
    // sprinting and swimming tire, in survival
    if settings.survival && playing && !me.flying && !settings.spectator {
        let went = Vec2::new(pos.x - me.pos.x, pos.z - me.pos.z).length().min(1.0);
        if me.sprint && me.on_ground {
            me.effort += went * SPRINT_EFFORT;
        } else if me.on_ground {
            me.effort += went * WALK_EFFORT;
        } else if me.in_water {
            me.effort += went * 0.01;
        }
    }
    me.on_ground = landed;
    if landed || me.in_water || me.flying {
        me.hops = 0;
    }
    if landed && me.flying && !settings.spectator {
        me.flying = false;
    }
    if me.on_ground || wet_now || me.flying || climbing || vel.y > 0.0 {
        me.fall_from = pos.y;
    }
    me.pos = pos;
    me.vel = vel;
    // footsteps, by what's underfoot
    if me.on_ground && !me.flying && !me.in_water {
        me.stride += Vec2::new(vel.x, vel.z).length() * dt;
        if me.stride > if me.sprint { 2.4 } else { 1.9 } {
            me.stride = 0.0;
            if let Some(n) = under.step() {
                // grass is quiet underfoot: the plants' soft brush, not the thud of earth
                let grassy = crate::blocks::block(voxels.at((pos - Vec3::Y * 0.1).floor().as_ivec3())).name.to_lowercase().contains("grass");
                let (n, loud) = if grassy { ("step_plant", 0.7) } else { (n, 1.0) };
                heard.game(n, pos, loud * if playing && c.crouch { 0.07 } else { 0.17 }, wobble);
            }
        }
    }
    // health comes back slowly
    if me.health < MAX_HEALTH {
        me.regen += dt * me.healing;
        if me.regen > 4.0 {
            me.regen = 0.0;
            me.health = (me.health + 1.0).min(MAX_HEALTH);
        }
    }
    // a totem of undying in hand is used up instead of dying: one heart,
    // and a little gold for a few seconds
    if me.health <= 0.0 && settings.survival && me.pos.y >= MIN_Y as f32 - 20.0 {
        let at = me.slot.min(HOTBAR - 1);
        let held = me.pockets.0[at];
        if !held.empty() && crate::items::item(held.thing).is_some_and(|i| i.name == TOTEM) {
            me.pockets.0[at].count -= 1;
            me.health = TOTEM_HEALTH;
            me.absorbing(TOTEM_GOLD, TOTEM_SECONDS);
            me.fall_from = me.pos.y;
            toasts.push("Your totem crumbles. You live.".to_string());
        }
    }
    if me.pos.y < MIN_Y as f32 - 20.0 || me.health <= 0.0 {
        let w = &*voxels;
        // land that isn't here yet holds them where the host found it clear
        let wake = me.wake.map(|p| if w.known(p.floor().as_ivec3()).is_some() { crate::waypoints::landing(w, p, true) } else { p });
        let bed = wake.or(me.bed.and_then(|b| by_bed(w, b)));
        let back = match (wake, bed) {
            (Some(_), _) => "Back to your spawn point.",
            (None, Some(_)) => "Back to your bed.",
            _ => "Back to the hill.",
        };
        let msg = if me.health <= 0.0 { format!("You were hurt too badly. {back}") } else { format!("You fell out of the world. {back}") };
        // a mini game brings its players back itself (`player_fell`), where its
        // own map is: no trip to the hill, no mark where they fell
        let minigame = lib.as_ref().is_some_and(|l| l.minigame_running());
        if me.health <= 0.0 && settings.survival {
            if !minigame {
                me.fell_at = Some(me.pos);
            }
            me.fell = Some(me.pos);
        }
        if minigame {
            me.health = MAX_HEALTH;
            me.vel = Vec3::ZERO;
            me.fall_from = me.pos.y;
            me.riding = None;
            me.flying = true;
        } else {
            me.respawn(w, bed);
            toasts.push(msg);
        }
    }
    if me.pos.y > WY as f32 + 40.0 {
        me.pos.y = WY as f32 + 40.0;
    }
}

/// Where to wake by a bed whose foot is at `foot`: standing on a clear
/// spot beside it, or on it when there's none; None when the bed's gone.
pub fn by_bed(w: &Voxels, foot: IVec3) -> Option<Vec3> {
    let (_, _, q) = blocks::bed(w.at(foot)).filter(|b| !b.1)?;
    let step = IVec3::from_array(blocks::step_of(q));
    let head_at = foot + step;
    let side = IVec3::new(-step.z, 0, step.x);
    let clear = |c: IVec3| !blocks::is_solid(w.at(c)) && !blocks::is_solid(w.at(c + IVec3::Y)) && blocks::is_solid(w.at(c - IVec3::Y));
    let spots = [foot + side, foot - side, head_at + side, head_at - side, foot - step];
    let stand = |c: IVec3| Vec3::new(c.x as f32 + 0.5, c.y as f32 + 0.01, c.z as f32 + 0.5);
    match spots.into_iter().find(|&c| clear(c)) {
        Some(c) => Some(stand(c)),
        // on the bed itself, which comes up 9/16 of a block
        None => Some(Vec3::new(foot.x as f32 + 0.5, foot.y as f32 + 0.6, foot.z as f32 + 0.5)),
    }
}

/// What to tell a player whose hand can't break a block yet.
/// How long a let-go Break keeps the block's progress, in seconds.
const BREAK_GRACE: f32 = 0.35;

pub fn needs(rules: &items::Rules, b: BlockId) -> String {
    let name = blocks::block(b).name;
    match rules.tool_for(b) {
        Some(t) => format!("{name} needs a {} or better", items::name(t).to_lowercase()),
        None => format!("{name} needs a better tool"),
    }
}

/// Breaking and placing blocks, and choosing what's in hand.
pub fn build(
    c: Res<Controls>,
    focus: Res<Focus>,
    settings: Res<Settings>,
    time: Res<Time>,
    mut voxels: ResMut<Voxels>,
    mut me: ResMut<Me>,
    herd: Res<crate::creatures::Herd>,
    mut heard: ResMut<crate::sound::Heard>,
    mut toasts: ResMut<crate::ui::Toasts>,
    mut actions: ResMut<crate::game::Actions>,
    net: Res<crate::net::Net>,
) {
    let dt = time.delta_secs();
    let dir = me.forward();
    me.target = raycast(&voxels, me.eye(), dir, REACH);
    me.water = water_ahead(&voxels, me.eye(), dir, REACH);
    if !focus.playing() || settings.spectator {
        me.breaking = None;
        return;
    }
    // riding, you still choose what's in hand and place blocks; digging and
    // striking wait until you get off
    let riding = me.riding.is_some();
    // nothing is thrown away where a game has taken the hotbar
    if c.drop && !me.no_hotbar() {
        let (said, toss) = me.throw_away(c.sprint, settings.survival);
        toasts.push(said);
        if let Some(slot) = toss {
            actions.0.push((
                net.my_id,
                crate::game::Action::Toss {
                    slot,
                    all: c.sprint,
                    dir: me.forward().to_array(),
                },
            ));
        }
    }
    if me.no_hotbar() {
        // whatever they've been handed is what's in their hand
        if me.pockets.0[me.slot].empty() {
            if let Some(i) = (0..HOTBAR).find(|i| !me.pockets.0[*i].empty()) {
                me.slot = i;
            }
        }
    } else if c.hotbar_step != 0 {
        me.slot = (me.slot as i32 + c.hotbar_step).rem_euclid(HOTBAR as i32) as usize;
    }
    if let Some(s) = c.hotbar_slot.filter(|_| !me.no_hotbar()) {
        me.slot = s;
    }
    let Some(hit) = me.target else {
        me.breaking = None;
        // a swing at the air (creatures and players swing in `game::interact`)
        if c.break_pressed && me.aim_body.is_none() && me.aim_player.is_none() {
            me.swing(Swing::Strike);
        }
        return;
    };
    if !riding && (me.aim_body.is_some() || me.aim_player.is_some()) {
        me.breaking = None;
        return;
    }
    // breaking
    let centre = hit.block.as_vec3() + Vec3::splat(0.5);
    let stuff = crate::sound::material(hit.id);
    // a mini game's areas hold the host's own player as they do its guests
    // (`arena.area`; a guest's game has no areas, and hears from the host)
    let kept = voxels.arena.may(net.my_id, hit.block, hit.id, AIR).err();
    if riding {
        me.breaking = None;
    } else if let Some(why) = kept.filter(|_| c.break_held || c.break_pressed) {
        me.breaking = None;
        if c.break_pressed {
            toasts.push(why);
        }
        if me.knock(dt, KNOCK) {
            me.swing(Swing::Strike);
        }
    } else if c.break_held && hit.normal.y == 1 && hit.id == blocks::GRASS && !crate::mesh::is_bare(&voxels, hit.block) && voxels.at(hit.block + IVec3::Y) == AIR && crate::mesh::foliage::grows(hit.block.x, hit.block.y, hit.block.z) {
        // the grass and snow lying on top break at once, and the block under
        // them takes another go; the tuft now and then gives a seed
        let mut note = voxels.notes.get(&hit.block).cloned().unwrap_or_default();
        note.things.push("bare".to_string());
        voxels.set_note(hit.block, note);
        voxels.dirty.insert(IVec3::new(hit.block.x.div_euclid(32), hit.block.y.div_euclid(32), hit.block.z.div_euclid(32)));
        me.breaking = None;
        me.swing(Swing::Strike);
        heard.game("rustle", centre, 0.4, 1.0);
        if crate::noise::hash2(hit.block.x ^ (time.elapsed_secs() * 1000.0) as i32, hit.block.z, 5) < 0.2 {
            if let Some(seeds) = items::by_name("Seeds") {
                if settings.survival {
                    me.pockets.give(seeds, 1);
                }
            }
        }
    } else if c.break_held {
        let hardness = blocks::block(hit.id).hardness;
        if hardness < 0.0 {
            // it won't give, but the swings show it's being tried
            if me.knock(dt, KNOCK) {
                me.swing(Swing::Strike);
            }
        } else if settings.survival && !me.rules.can_break(me.held(true), hit.id) {
            // some blocks need a better tool in hand first: say so once
            // for each block tried
            if me.breaking.is_none_or(|(b, _)| b != hit.block) {
                toasts.push(needs(&me.rules, hit.id));
                me.breaking = Some((hit.block, 0.0));
            }
            if me.knock(dt, KNOCK) {
                me.swing(Swing::Strike);
            }
        } else if settings.survival {
            // a tool in hand digs its kind of block faster
            let step = dt * me.dig_speed(hit.id) / (hardness.max(0.05) * items::DIG_SCALE);
            let progress = match me.breaking {
                Some((b, p)) if b == hit.block => p + step,
                _ => step,
            };
            // a knock and a swing now and then while it gives
            if me.knock(dt, KNOCK) {
                me.swing(Swing::Strike);
                if progress < 1.0 {
                    if let Some(n) = stuff.step() {
                        heard.game(n, centre, 0.4, 0.8);
                    }
                }
            }
            if progress >= 1.0 {
                put(&mut voxels, &mut me, hit.block, AIR);
                // what it gives lies where it was, for the host to put there
                me.breaking = None;
                if settings.survival {
                    me.effort += 0.005;
                }
                if let Some(n) = stuff.breaks() {
                    heard.game(n, centre, 0.7, 1.0);
                }
            } else {
                me.breaking = Some((hit.block, progress));
                me.break_grace = BREAK_GRACE;
            }
        } else if me.knock(dt, BREAK_EVERY) || c.break_pressed {
            if c.break_pressed {
                me.repeat = BREAK_EVERY;
            }
            put(&mut voxels, &mut me, hit.block, AIR);
            me.swing(Swing::Strike);
            if let Some(n) = stuff.breaks() {
                heard.game(n, centre, 0.6, 1.0);
            }
        }
    } else {
        me.break_grace -= dt;
        if me.break_grace <= 0.0 {
            me.breaking = None;
        }
        me.repeat = 0.0;
    }
    // a seed in hand goes into the ground with Place; creations plant it
    if c.place_pressed && items::is_seed(me.held(settings.survival)) && !(blocks::use_verb(blocks::block(hit.id).name).is_some() && !c.crouch) {
        me.swing(Swing::Use);
        actions.0.push((net.my_id, crate::game::Action::Sow(hit.block.to_array())));
        return;
    }
    // placing (aimed at something usable, the click uses it instead; sneak to place)
    if c.place_pressed && !(blocks::use_verb(blocks::block(hit.id).name).is_some() && !c.crouch) {
        let slot = me.pockets.0[me.slot];
        let Some(id) = items::block(slot.thing) else { return };
        if settings.survival && slot.empty() {
            return;
        }
        // a block that turns faces the way the player looks
        let id = blocks::turned(id, blocks::quarter_looking(-me.yaw.sin(), -me.yaw.cos()));
        let mut at = if blocks::shape(hit.id) == Shape::Cross { hit.block } else { hit.block + hit.normal };
        let id = match blocks::form(id) {
            Some((_, blocks::Form::Slab)) => {
                let top = id + 1;
                // a slab on its other half makes the whole block
                let whole = blocks::cut_from(id).unwrap_or(id);
                if (hit.id == id && hit.normal == IVec3::Y) || (hit.id == top && hit.normal == IVec3::NEG_Y) {
                    at = hit.block;
                    whole
                } else if voxels.at(at) == id || voxels.at(at) == top {
                    whole
                } else if hit.normal == IVec3::NEG_Y || (hit.normal.y == 0 && aimed_high(me.eye(), me.forward(), hit.block, hit.normal)) {
                    top
                } else {
                    id
                }
            }
            // a trapdoor put on a block's underside, or high on its side,
            // lies in the top of its block
            _ if blocks::hinged(id).is_some_and(|(_, h)| matches!(h, blocks::Hinged::Trapdoor { .. })) => {
                if hit.normal == IVec3::NEG_Y || (hit.normal.y == 0 && aimed_high(me.eye(), me.forward(), hit.block, hit.normal)) {
                    blocks::trapdoor_high(id)
                } else {
                    id
                }
            }
            // a torch put on a block's side hangs on it, leaning out
            _ if hit.normal.y == 0 && id == blocks::TORCH => {
                if !blocks::is_solid(hit.id) {
                    toasts.push("A torch needs a solid wall");
                    return;
                }
                blocks::WALL_TORCH + blocks::quarter_looking(-hit.normal.x as f32, -hit.normal.z as f32) as BlockId
            }
            // a sign put on a block's side hangs on it, and an item frame
            // or shelf put there backs onto it
            _ if hit.normal.y == 0 && (blocks::base(id) == blocks::SIGN || matches!(crate::holders::holder(id), Some(crate::holders::Holder::Frame | crate::holders::Holder::Shelf))) => {
                let q = blocks::quarter_looking(-hit.normal.x as f32, -hit.normal.z as f32);
                blocks::turned(if blocks::base(id) == blocks::SIGN { blocks::WALL_SIGN } else { id }, q)
            }
            _ => id,
        };
        let here = voxels.at(at);
        let here = if blocks::form(here).is_some_and(|(_, f)| matches!(f, blocks::Form::Slab | blocks::Form::TopSlab)) && blocks::cut_from(here) == Some(id) { AIR } else { here };
        if here != AIR && here != WATER && blocks::shape(here) != Shape::Cross {
            return;
        }
        // a door's upper half and a bed's head need room too
        let other = blocks::partner(id).map(|(o, _)| at + IVec3::from_array(o));
        if other.is_some_and(|o| !blocks::replaceable(voxels.at(o))) {
            toasts.push(if blocks::bed(id).is_some() { "No room for the bed's head there" } else { "No room for the door there" });
            return;
        }
        let mut raise: Option<f32> = None;
        if blocks::is_solid(id) {
            let pmin = Vec3::new(me.pos.x - HALF_W, me.pos.y, me.pos.z - HALF_W);
            let psize = Vec3::new(HALF_W * 2.0, HEIGHT, HALF_W * 2.0);
            for min in std::iter::once(at).chain(other).map(|c| c.as_vec3()) {
                let overlap = |amin: Vec3, asize: Vec3| (amin.cmplt(min + Vec3::ONE) & (amin + asize).cmpgt(min)).all();
                if overlap(pmin, psize) {
                    // jumping up and placing under your feet (a pillar): the block
                    // lifts you the last little bit, as it does in other sandboxes
                    let lift = min.y + 1.0 - pmin.y;
                    if me.vel.y > 0.0 && lift > 0.0 && lift <= 0.35 && !me.flying {
                        raise = Some(min.y + 1.0);
                    } else {
                        return;
                    }
                }
                for b in herd.bodies.values() {
                    if overlap(b.pos - Vec3::new(b.half.x, 0.0, b.half.z), b.half * Vec3::new(2.0, 1.0, 2.0)) {
                        return;
                    }
                }
            }
        }
        // plants need ground under them
        if blocks::shape(id) == Shape::Cross && !blocks::is_opaque(voxels.at(at - IVec3::Y)) {
            return;
        }
        if let Err(why) = voxels.arena.may(net.my_id, at, voxels.at(at), id) {
            if c.place_pressed {
                toasts.push(why);
            }
            return;
        }
        if put(&mut voxels, &mut me, at, id) {
            if let Some(y) = raise {
                me.pos.y = y;
            }
            if crate::holders::is_sign(id) {
                me.write = Some(at);
            }
            me.swing(Swing::Use);
            heard.game("place", at.as_vec3() + Vec3::splat(0.5), 0.6, crate::sound::material(id).knock());
            if settings.survival {
                let s = me.slot;
                me.pockets.0[s].count -= 1;
                // the backpack's next lot of it comes to hand
                me.pockets.refill(s);
            }
        }
    }
}

/// Puts a block down (`Voxels::place`, so doors and beds stay whole) and
/// notes each cell it changed, for the host to tell creations. Says
/// whether anything changed.
fn put(voxels: &mut Voxels, me: &mut Me, at: IVec3, id: BlockId) -> bool {
    let mut done = voxels.place(at, id);
    // tunnelling into water lets it in
    if id == AIR {
        done.extend(voxels.flood_after_break(at));
    }
    // sand and gravel with nothing under them drop
    done.extend(voxels.settle_falling(at));
    // wall torches left with nothing to hang on come away too
    let mut fell = vec![];
    for &(p, _, now) in &done {
        if !blocks::is_solid(now) {
            fell.extend(unhung_torches(voxels, p));
        }
    }
    for t in fell {
        done.extend(voxels.place(t, AIR));
    }
    for &(p, was, now) in &done {
        me.note_built(p, was, now);
    }
    !done.is_empty()
}

/// The wall torches beside `p` that hang on it, which has just stopped
/// being solid.
pub fn unhung_torches(voxels: &Voxels, p: IVec3) -> Vec<IVec3> {
    [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z].into_iter().map(|d| p + d).filter(|n| blocks::wall_torch_support(voxels.at(*n), *n) == Some(p)).collect()
}

/// Wall torches whose block went (broken by a creation, or a friend's
/// change heard late) fall away.
pub fn settle_torches(mut voxels: ResMut<Voxels>) {
    let gone: Vec<IVec3> = voxels.changes.iter().filter(|(_, id)| !blocks::is_solid(*id)).flat_map(|(p, _)| unhung_torches(&voxels, *p)).collect();
    for t in gone {
        voxels.set(t, AIR);
    }
}

/// Whether a ray from `eye` along `dir` meets a block's side (`normal`
/// across) in its upper half: where a slab put on that side goes to the top.
fn aimed_high(eye: Vec3, dir: Vec3, block: IVec3, normal: IVec3) -> bool {
    let axis = if normal.x != 0 { 0 } else { 2 };
    let plane = block[axis] as f32 + if normal[axis] > 0 { 1.0 } else { 0.0 };
    if dir[axis].abs() < 1e-6 {
        return false;
    }
    let t = (plane - eye[axis]) / dir[axis];
    eye.y + dir.y * t - block.y as f32 > 0.5
}

/// Plants with nothing under them fall away.
pub fn settle_plants(mut voxels: ResMut<Voxels>) {
    let changed: Vec<IVec3> = voxels.changes.iter().filter(|(_, id)| *id == AIR).map(|(p, _)| *p).collect();
    for p in changed {
        let up = p + IVec3::Y;
        if blocks::shape(voxels.at(up)) == Shape::Cross {
            voxels.set(up, AIR);
        }
    }
}

#[derive(Component)]
pub struct MainCamera;

pub fn place_camera(
    me: Res<Me>,
    voxels: Res<Voxels>,
    focus: Res<crate::ui::Focus>,
    mut mirror: ResMut<crate::skins::Mirror>,
    mut blend: ResMut<crate::stage::view::Blend>,
    time: Res<Time>,
    mut cam: Query<(&mut Transform, &Projection), With<MainCamera>>,
) {
    let Ok((mut t, proj)) = cam.single_mut() else { return };
    // choosing your look: the camera stands in front of you, still
    if focus.screen.mirror() {
        let (way, far) = crate::skins::mirror_spot(&voxels, me.pos, me.yaw);
        (mirror.way, mirror.far) = (way, far);
        let aspect = match proj {
            Projection::Perspective(p) => p.aspect_ratio,
            _ => 16.0 / 9.0,
        };
        *t = crate::skins::mirror_camera(me.pos, way, far, aspect, mirror.zoom);
        return;
    }
    // filming: the camera is where the player flew it
    if let Some(eye) = me.film.or(me.crew) {
        *t = Transform::from_translation(eye.at).with_rotation(Quat::from_euler(EulerRot::YXZ, eye.yaw, eye.pitch, 0.0));
        return;
    }
    let eye = me.eye() - Vec3::Y * me.step_lag;
    let goal = match &me.shot {
        Some(s) => crate::stage::view::place(s, &voxels, me.pos - Vec3::Y * me.step_lag, eye, me.yaw, me.pitch),
        None => third_camera(&voxels, eye, me.yaw, me.pitch, me.view),
    };
    let (pos, rotation) = crate::stage::view::shoot(&mut blend, me.shot.as_ref(), goal, (t.translation, t.rotation), time.delta_secs().min(0.1));
    t.translation = pos;
    t.rotation = rotation;
}

/// How far the camera stands from the player's eye in the third person views.
pub const VIEW_DISTANCE: f32 = 4.0;

/// Which way the camera looks: from the eyes, from behind the player, or from
/// in front of them looking back at their face (Minecraft's F5 views).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    First,
    Back,
    Front,
}

impl View {
    /// The next view when F5 or the right stick is pressed.
    pub fn next(self) -> View {
        match self {
            View::First => View::Back,
            View::Back => View::Front,
            View::Front => View::First,
        }
    }
}

impl Me {
    /// Seen through the player's own eyes (what's in hand is drawn, the body is hidden).
    pub fn first_person(&self) -> bool {
        self.film.is_none() && self.crew.is_none() && self.shot.as_ref().map_or(self.view == View::First, |s| !s.shows_body())
    }
    /// A game's push (`stage.push`): off the ground, unless it's flat.
    pub fn pushed(&mut self, by: Vec3) {
        if by.is_finite() && self.riding.is_none() && self.seat.is_none() {
            self.vel += by.clamp_length_max(crate::stage::PUSH_MOST);
            if by.y > 0.0 {
                self.on_ground = false;
                self.fall_from = self.pos.y;
            }
        }
    }
    pub fn third_person(&self) -> bool {
        !self.first_person()
    }
}

/// Where the camera goes and how it turns. Never closer than `0.3` and always
/// stopping short of blocks, so it never looks out of the inside of a wall.
/// The horizon stays level in every view.
pub fn third_camera(voxels: &Voxels, eye: Vec3, yaw: f32, pitch: f32, view: View) -> (Vec3, Quat) {
    let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    if view == View::First {
        return (eye, rot);
    }
    // front: stand where the player looks and face back at them, so the
    // pitch turns the other way
    let (way, look) = if view == View::Front {
        (rot * Vec3::NEG_Z, Quat::from_euler(EulerRot::YXZ, yaw + std::f32::consts::PI, -pitch, 0.0))
    } else {
        (rot * Vec3::Z, rot)
    };
    let mut d = VIEW_DISTANCE;
    let mut s = 0.0;
    while s < VIEW_DISTANCE {
        s += 0.1;
        if blocks::is_solid(voxels.at((eye + way * s).floor().as_ivec3())) {
            d = (s - 0.4).max(0.3);
            break;
        }
    }
    (eye + way * d, look)
}

/// Tells the host what this player carries whenever it changes, for
/// creations' `world.pockets`, `has`, `give` and `take`.
pub fn report_pockets(
    me: Option<ResMut<Me>>,
    settings: Res<Settings>,
    info: Res<crate::ui::WorldInfo>,
    lib: Res<crate::creations::Library>,
    net: Res<crate::net::Net>,
    mut actions: ResMut<crate::game::Actions>,
    mut last: Local<Option<(u32, bool, Vec<(u8, Thing, u32)>, u32)>>,
    mut held: Local<Option<(u32, Thing)>>,
) {
    let Some(mut me) = me else { return };
    if !info.in_world {
        return;
    }
    if last.as_ref().is_some_and(|l| l.0 != lib.world) && !matches!(net.role, crate::net::Role::Client(_)) {
        // a new world counts the host's changes from nothing (joining one,
        // the welcome does, before the host says what you carry there)
        me.pockets_seen = 0;
    }
    let now = (lib.world, settings.survival, if settings.survival { me.pockets.filled() } else { vec![] }, me.pockets_seen);
    // what's on the cursor is out of the pockets, but not gone: the host's
    // copy waits until it's put down
    if me.cursor.is_none() && last.as_ref() != Some(&now) {
        actions.0.push((net.my_id, crate::game::Action::Pockets { survival: now.1, slots: now.2.clone(), seen: now.3 }));
        *last = Some(now);
    }
    // where they fell, for `player_fell`, before what they carry changes
    if let Some(at) = me.fell.take() {
        actions.0.push((net.my_id, crate::game::Action::Fell(at.to_array())));
    }
    // what they've exerted, for `world.effort`
    if me.effort >= 0.25 {
        actions.0.push((net.my_id, crate::game::Action::Effort(std::mem::take(&mut me.effort))));
    }
    // what's in hand, for `world.held`
    let hand = (lib.world, me.held(settings.survival));
    if *held != Some(hand) {
        actions.0.push((net.my_id, crate::game::Action::Held(hand.1)));
        *held = Some(hand);
    }
}

/// Whether a body standing at `pos` is swimming: the water is up to its chest.
pub fn swimming_at(w: &Voxels, pos: Vec3) -> bool {
    blocks::is_water(w.at((pos + Vec3::Y * 1.1).floor().as_ivec3()))
}

/// Which way a blow from `from` pushes someone standing at `pos`: level,
/// straight away from it. None when nothing hit them (a fall, fire,
/// hunger) or the blow came from right on top of them.
pub fn knock_away(pos: Vec3, from: Option<Vec3>) -> Option<Vec3> {
    let d = pos - from?;
    let d = Vec3::new(d.x, 0.0, d.z);
    (d.length() > 0.01).then(|| d.normalize())
}
