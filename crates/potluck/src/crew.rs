//! The camera crew: a camera that follows the player the way an operator with
//! a good eye would, for watching and for recording (`record.rs`).
//!
//! A director (`Director`, no nodes) reads what's happening to the player and
//! picks a shot (`Shot`); `frame` says where each shot stands and what it
//! looks at; `Crew` eases the camera there, never rolling, never faster than
//! `MOST_SPEED`, and never through a wall. Everything is the player's own
//! view of the world: nothing here reads a block or creature the player's own
//! game doesn't have, and in a mini game that hasn't said `film = true` the
//! shots stay close (`Beat::close`), so the crew is never a way to look over
//! walls.

use bevy::prelude::*;

use crate::creatures::Herd;
use crate::creations::Library;
use crate::film::Eye;
use crate::player::Me;
use crate::settings::Settings;
use crate::ui::WorldInfo;
use crate::world::Voxels;

/// How the crew shoots.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Style {
    /// Behind, in front and slowly round; no cuts for events.
    Calm,
    /// Everything, with cuts held a few seconds.
    #[default]
    Cinematic,
    /// Everything, cutting quickly with the action.
    Action,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Calm => "Calm",
            Style::Cinematic => "Cinematic",
            Style::Action => "Action",
        }
    }
    pub fn next(self) -> Style {
        match self {
            Style::Calm => Style::Cinematic,
            Style::Cinematic => Style::Action,
            Style::Action => Style::Calm,
        }
    }
    /// The least a shot is held, in seconds.
    pub fn least(self) -> f32 {
        match self {
            Style::Calm => 4.0,
            Style::Cinematic => 2.5,
            Style::Action => 1.5,
        }
    }
    fn events(self) -> bool {
        self != Style::Calm
    }
}

/// Where the camera stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shot {
    /// Behind and above, following.
    Chase,
    /// In front and to one side, looking back at the player.
    Lead,
    /// Close behind, over the shoulder, for what's being fought or used.
    Shoulder,
    /// High and far, for a new place.
    Wide,
    /// Low and fast, for moving quickly.
    Low,
    /// Slowly round the player, for building or standing about.
    Orbit,
}

/// What's going on, as the director sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mood {
    Calm,
    Action,
    Build,
}

/// What the director is told each frame.
#[derive(Clone, Copy, Default, Debug)]
pub struct Beat {
    /// Blocks a second along the ground.
    pub speed: f32,
    /// Sprinting, falling, riding, flying or swimming fast.
    pub fast: bool,
    /// A blow struck, or one about to be.
    pub fighting: bool,
    /// Hurt just now.
    pub hurt: bool,
    /// Digging or putting blocks down.
    pub building: bool,
    /// A new place: a trip, or the other side of the world.
    pub arrived: bool,
    /// Only shots near the player (a mini game that hasn't said it's for filming).
    pub close: bool,
}

/// Picks the shot, with the rules an editor keeps: a shot is held a while,
/// never cut to itself, and a long one goes back to the chase.
#[derive(Clone, Debug)]
pub struct Director {
    pub shot: Shot,
    pub mood: Mood,
    pub style: Style,
    /// Seconds in this shot.
    pub held: f32,
    /// Which side of the player the cross-shots stand: kept through a fight,
    /// so the player stays on one side of the screen across cuts.
    pub side: f32,
    pub cuts: u32,
    fight: f32,
    build: f32,
    still: f32,
}

/// The longest a shot other than the chase is held.
pub const MOST_HELD: f32 = 12.0;

impl Director {
    pub fn new(style: Style) -> Self {
        Director { shot: Shot::Chase, mood: Mood::Calm, style, held: 0.0, side: 1.0, cuts: 0, fight: 99.0, build: 99.0, still: 0.0 }
    }

    fn allowed(&self, shot: Shot, b: &Beat) -> bool {
        match shot {
            Shot::Chase | Shot::Lead | Shot::Shoulder => true,
            Shot::Orbit => !b.close,
            Shot::Wide | Shot::Low => self.style.events() && !b.close,
        }
    }

    /// What the shot should be now, before the rules about holding.
    fn want(&self, b: &Beat) -> Shot {
        if b.arrived && self.style.events() {
            return Shot::Wide;
        }
        // a new place is looked at a while
        if self.shot == Shot::Wide && self.held < 4.0 && self.mood == Mood::Calm {
            return Shot::Wide;
        }
        match self.mood {
            Mood::Action if self.style.events() => match self.shot {
                Shot::Shoulder if self.held > 3.5 => Shot::Chase,
                Shot::Chase if self.held > 3.0 => Shot::Shoulder,
                Shot::Shoulder | Shot::Chase => self.shot,
                _ => Shot::Shoulder,
            },
            Mood::Build => Shot::Orbit,
            _ => {
                if b.fast && self.style.events() {
                    Shot::Low
                } else if self.still > 6.0 {
                    Shot::Orbit
                } else if self.still > 2.5 {
                    Shot::Lead
                } else {
                    Shot::Chase
                }
            }
        }
    }

    /// One frame. Gives the new shot when it cuts.
    pub fn step(&mut self, dt: f32, b: &Beat) -> Option<Shot> {
        self.held += dt;
        self.fight += dt;
        self.build += dt;
        self.still = if b.speed < 0.5 { self.still + dt } else { 0.0 };
        if b.fighting || b.hurt {
            self.fight = 0.0;
        }
        if b.building {
            self.build = 0.0;
        }
        let was = self.mood;
        self.mood = if self.fight < 4.0 {
            Mood::Action
        } else if self.build < 3.0 {
            Mood::Build
        } else {
            Mood::Calm
        };
        // the player's side of the screen only changes once the fight's over
        if was == Mood::Action && self.mood != Mood::Action {
            self.side = -self.side;
        }
        let mut want = self.want(b);
        if want == self.shot && self.shot != Shot::Chase && self.held > MOST_HELD && self.mood == Mood::Calm {
            want = Shot::Chase;
        }
        if !self.allowed(want, b) {
            want = if self.allowed(self.shot, b) { self.shot } else { Shot::Chase };
        }
        if want == self.shot {
            return None;
        }
        // being hurt or arriving may cut sooner than the style's usual hold
        let urgent = b.hurt || b.arrived;
        let least = if urgent { 1.0 } else { self.style.least() };
        if self.held < least {
            return None;
        }
        self.shot = want;
        self.held = 0.0;
        self.cuts += 1;
        Some(want)
    }
}

/// Where the player is and what they're looking at.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
    /// What a fight or a tool is at, when there is one.
    pub subject: Option<Vec3>,
}

/// How tall the player's head is above their feet, for where to look.
const HEAD: f32 = 1.5;

fn ahead(yaw: f32) -> Vec3 {
    Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
}

fn right(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, -yaw.sin())
}

/// Where a shot stands and what it looks at (before walls are minded).
pub fn frame(shot: Shot, g: &Geo, side: f32, orbit: f32) -> (Vec3, Vec3) {
    let fwd = ahead(g.yaw);
    let rt = right(g.yaw) * side;
    let head = g.feet + Vec3::Y * HEAD;
    // with something to keep in frame, stand back far enough to hold both
    let extra = g.subject.map_or(0.0, |s| (s.distance(head) * 0.4).min(4.0));
    let mid = g.subject.map_or(head + fwd * 2.5, |s| head.lerp(s, 0.5));
    match shot {
        Shot::Chase => (head - fwd * (3.4 + (g.speed * 0.2).min(2.5) + extra) + Vec3::Y * (1.1 + extra * 0.3) + rt * 0.4, mid),
        Shot::Lead => (head + fwd * 3.2 + rt * 1.4 + Vec3::Y * 0.2, head),
        Shot::Shoulder => (head - fwd * (1.9 + extra) + rt * 0.9 + Vec3::Y * 0.4, g.subject.map_or(head + fwd * 8.0 + Vec3::Y * (g.pitch.tan() * 8.0), |s| head.lerp(s, 0.6))),
        Shot::Wide => (head - fwd * 8.0 + Vec3::Y * 7.0 + rt * 2.0, head),
        Shot::Low => (g.feet - fwd * 3.6 + Vec3::Y * 0.6 + rt * 0.9, g.feet + Vec3::Y * 1.2 + fwd * 3.0),
        Shot::Orbit => (head + Vec3::new(orbit.cos(), 0.0, orbit.sin()) * 5.0 + Vec3::Y * 0.9, head),
    }
}

/// Pulls a camera spot in along the way from the player's head until nothing
/// is between, and never lets it stand inside a block.
pub fn fit(voxels: &Voxels, head: Vec3, want: Vec3) -> Vec3 {
    let d = want - head;
    let len = d.length();
    if len < 0.05 {
        return head;
    }
    let way = d / len;
    let mut s = crate::stage::view::clear(voxels, head, way, len);
    // room for the lens as well as the camera: a leaf a hand away fills the screen
    while s > 0.3 && !roomy(voxels, head + way * s) {
        s -= 0.25;
    }
    head + way * s.max(0.3)
}

/// Whether the way from the camera to what it looks at is clear for its first
/// two blocks, so no wall or branch fills the picture.
pub fn open_ahead(voxels: &Voxels, at: Vec3, look: Vec3) -> bool {
    let Some(way) = (look - at).try_normalize() else { return true };
    crate::stage::view::clear(voxels, at, way, 2.0) >= 2.0
}

/// Whether the camera has some room round it, not just room for a point.
pub fn roomy(voxels: &Voxels, at: Vec3) -> bool {
    !crate::player::blocked(voxels, at - Vec3::splat(0.4), Vec3::splat(0.8))
}

/// The fastest the camera ever moves between shots, blocks a second.
pub const MOST_SPEED: f32 = 14.0;

/// The crew's state: on or off, how it shoots, and where the camera is.
#[derive(Resource)]
pub struct Crew {
    pub on: bool,
    pub style: Style,
    /// Keep the screen's furniture in what's filmed.
    pub keep_hud: bool,
    pub dir: Director,
    pos: Vec3,
    look: Vec3,
    orbit: f32,
    ready: bool,
    health: f32,
    place: Option<crate::world::Place>,
    feet: Vec3,
}

impl Default for Crew {
    fn default() -> Self {
        Crew { on: false, style: Style::default(), keep_hud: false, dir: Director::new(Style::default()), pos: Vec3::ZERO, look: Vec3::ZERO, orbit: 0.0, ready: false, health: 0.0, place: None, feet: Vec3::ZERO }
    }
}

impl Crew {
    pub fn start(&mut self) {
        self.on = true;
        self.ready = false;
        self.dir = Director::new(self.style);
    }
    pub fn stop(&mut self) {
        self.on = false;
        self.ready = false;
    }

    /// One frame of the camera: eases toward the shot, or cuts to it.
    pub fn follow(&mut self, voxels: &Voxels, g: &Geo, b: &Beat, dt: f32, gentle: bool) -> Eye {
        self.dir.style = self.style;
        let cut = self.dir.step(dt, b);
        self.orbit += dt * 0.25;
        let head = g.feet + Vec3::Y * HEAD;
        let (want, look) = frame(self.dir.shot, g, self.dir.side, self.orbit);
        let mut goal = fit(voxels, head, want);
        // something filling the view just ahead of the lens: try again from higher up
        if !open_ahead(voxels, goal, look) {
            let up = fit(voxels, head, want + Vec3::Y * 3.0);
            if open_ahead(voxels, up, look) {
                goal = up;
            }
        }
        let far = self.pos.distance(goal) > 60.0;
        if !self.ready || far || (cut.is_some() && !gentle) || !roomy(voxels, self.pos) {
            self.pos = goal;
            self.look = look;
            self.ready = true;
        } else {
            let k = 1.0 - (-dt * if gentle { 1.5 } else { 3.5 }).exp();
            let step = (goal - self.pos) * k;
            self.pos += step.clamp_length_max(MOST_SPEED * dt);
            self.look = self.look.lerp(look, 1.0 - (-dt * if gentle { 2.0 } else { 5.0 }).exp());
            // easing past the wall's edge: stay out of it
            if !roomy(voxels, self.pos) {
                self.pos = goal;
            }
        }
        eye_to(self.pos, self.look)
    }
}

/// A camera at `at` looking at `look`, level.
pub fn eye_to(at: Vec3, look: Vec3) -> Eye {
    let d = (look - at).try_normalize().unwrap_or(Vec3::NEG_Z);
    Eye { at, yaw: (-d.x).atan2(-d.z), pitch: d.y.clamp(-0.999, 0.999).asin() }
}

/// Moves the crew's camera while it's on: `Me.crew`, which `place_camera` uses.
#[allow(clippy::too_many_arguments)]
pub fn step(mut crew: ResMut<Crew>, mut film: ResMut<crate::film::Film>, focus: Res<crate::ui::Focus>, mut me: ResMut<Me>, voxels: Res<Voxels>, herd: Res<Herd>, lib: Res<Library>, info: Res<WorldInfo>, settings: Res<Settings>, time: Res<Time>) {
    if crew.on && !crew.keep_hud && focus.screen == crate::ui::Screen::Playing && !film.hidden {
        film.hidden = true;
    }
    // a game's own camera is the game's to keep, and the free camera is the player's
    if !crew.on || !info.in_world || me.film.is_some() || me.shot.is_some() {
        if me.crew.is_some() {
            me.crew = None;
        }
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let hurt = me.health + 0.01 < crew.health;
    crew.health = me.health;
    let flat = Vec2::new(me.vel.x, me.vel.z).length();
    let place = crate::world::Place::at(me.pos);
    let arrived = crew.place.is_some_and(|p| p != place) || me.pos.distance(crew.feet) > 24.0 && crew.ready;
    crew.place = Some(place);
    crew.feet = me.pos;
    let minigame = lib.running.iter().any(|id| lib.is_minigame(id));
    let says_film = lib.running.iter().any(|id| lib.is_minigame(id) && lib.list.get(id).is_some_and(|c| c.manifest.game.film));
    let subject = me.aim_body.and_then(|id| herd.bodies.get(&id)).map(|b| b.pos + Vec3::Y * b.half.y).filter(|s| s.distance(me.pos) < 14.0);
    let b = Beat {
        speed: flat,
        fast: (me.sprint && flat > 4.0) || (me.flying && flat > 6.0) || me.vel.y < -14.0 || me.riding.is_some() || (me.in_water && flat > 3.0),
        fighting: me.hit_wait > 0.0 || me.swung.is_some(),
        hurt,
        building: me.breaking.is_some() || !me.built.is_empty(),
        arrived,
        close: minigame && !says_film,
    };
    let g = Geo { feet: me.pos - Vec3::Y * me.step_lag, yaw: me.yaw, pitch: me.pitch, speed: flat, subject };
    let eye = crew.follow(&voxels, &g, &b, dt, settings.reduce_flashing);
    me.crew = Some(eye);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geo() -> Geo {
        Geo { feet: Vec3::new(100.5, 101.0, 100.5), yaw: 0.7, pitch: 0.1, speed: 0.0, subject: None }
    }

    /// Open sky over a stone floor at y = 100, where the player stands.
    fn air() -> Voxels {
        let mut v = crate::tests::world();
        let stone = crate::blocks::by_name("Stone").unwrap();
        for x in 60..140 {
            for z in 60..140 {
                for y in 100..130 {
                    v.set(IVec3::new(x, y, z), if y == 100 { stone } else { crate::blocks::AIR });
                }
            }
        }
        v
    }

    #[test]
    fn every_shot_is_level_and_looks_at_the_player_or_what_they_do() {
        let g = geo();
        for shot in [Shot::Chase, Shot::Lead, Shot::Shoulder, Shot::Wide, Shot::Low, Shot::Orbit] {
            let (at, look) = frame(shot, &g, 1.0, 0.3);
            let eye = eye_to(at, look);
            assert!(eye.pitch.abs() < 1.2, "{shot:?} looks at the sky or the ground: {eye:?}");
            assert!(look.distance(g.feet + Vec3::Y * 1.5) < 9.0, "{shot:?} looks away from the player");
            assert!(at.distance(g.feet) < 12.0, "{shot:?} stands too far off");
        }
        // behind means behind: the chase stands on the side the player looks away from
        let (at, _) = frame(Shot::Chase, &g, 1.0, 0.0);
        assert!((at - g.feet).dot(ahead(g.yaw)) < -2.0);
        let (at, _) = frame(Shot::Lead, &g, 1.0, 0.0);
        assert!((at - g.feet).dot(ahead(g.yaw)) > 2.0);
    }

    #[test]
    fn a_wall_pulls_the_camera_in_and_it_never_stands_in_a_block() {
        let mut v = air();
        let stone = crate::blocks::by_name("Stone").unwrap();
        let g = geo();
        // a wall behind the player
        let back = -ahead(g.yaw);
        for t in 2..4 {
            for y in 101..107 {
                for s in -4..=4 {
                    let p = g.feet + back * t as f32 + right(g.yaw) * s as f32;
                    v.set(IVec3::new(p.x.floor() as i32, y, p.z.floor() as i32), stone);
                }
            }
        }
        let head = g.feet + Vec3::Y * HEAD;
        let (want, _) = frame(Shot::Chase, &g, 1.0, 0.0);
        let at = fit(&v, head, want);
        assert!(at.distance(head) < want.distance(head) - 0.5, "pulled in: {at:?}");
        assert!(!crate::player::blocked(&v, at - Vec3::splat(0.15), Vec3::splat(0.3)), "inside a block at {at:?}");
    }

    #[test]
    fn the_camera_eases_and_never_goes_faster_than_its_limit() {
        let v = air();
        let mut crew = Crew::default();
        crew.start();
        let mut g = geo();
        let b = Beat::default();
        let first = crew.follow(&v, &g, &b, 1.0 / 60.0, false);
        // the player is thrown 40 blocks: the camera follows no faster than it may
        g.feet.x += 40.0;
        let mut last = first.at;
        for _ in 0..30 {
            let e = crew.follow(&v, &g, &b, 1.0 / 60.0, false);
            assert!(e.at.distance(last) <= MOST_SPEED / 60.0 + 0.001, "{} in a frame", e.at.distance(last));
            last = e.at;
        }
        // it never rolls: the same yaw and pitch rebuild the same level turn
        let e = crew.follow(&v, &g, &b, 1.0 / 60.0, false);
        let q = Quat::from_euler(EulerRot::YXZ, e.yaw, e.pitch, 0.0);
        let (_, _, roll) = q.to_euler(EulerRot::YXZ);
        assert!(roll.abs() < 1e-4);
    }

    #[test]
    fn the_director_holds_shots_and_cuts_with_the_action() {
        let mut d = Director::new(Style::Cinematic);
        let calm = Beat { speed: 3.0, ..default() };
        let mut t = 0.0;
        let mut run = |d: &mut Director, b: &Beat, secs: f32, cuts: &mut Vec<(f32, Shot)>| {
            for _ in 0..(secs * 60.0) as i32 {
                t += 1.0 / 60.0;
                if let Some(s) = d.step(1.0 / 60.0, b) {
                    cuts.push((t, s));
                }
            }
        };
        let mut cuts = vec![];
        run(&mut d, &calm, 10.0, &mut cuts);
        assert!(cuts.is_empty(), "walking calmly stays on the chase: {cuts:?}");
        // a fight: the shoulder, then back and forth, never closer together than a hold
        let fight = Beat { speed: 1.0, fighting: true, ..default() };
        run(&mut d, &fight, 10.0, &mut cuts);
        assert_eq!(cuts[0].1, Shot::Shoulder);
        for w in cuts.windows(2) {
            assert!(w[1].0 - w[0].0 >= 1.5, "a cut too soon after another: {cuts:?}");
            assert_ne!(w[0].1, w[1].1, "cut to the same shot: {cuts:?}");
        }
        // a fight keeps the player on one side, and it changes after
        let side = d.side;
        run(&mut d, &calm, 9.0, &mut cuts);
        assert_ne!(d.side, side);
        assert_eq!(d.shot, Shot::Chase);
        // standing about ends in a slow orbit, which is left again after the longest hold
        let idle = Beat::default();
        let mut more = vec![];
        run(&mut d, &idle, 7.0, &mut more);
        assert_eq!(d.shot, Shot::Orbit, "{more:?}");
        run(&mut d, &idle, MOST_HELD + 1.0, &mut more);
        assert!(more.iter().any(|c| c.1 == Shot::Chase), "a long shot goes back: {more:?}");
    }

    #[test]
    fn calm_never_cuts_for_events_and_a_mini_game_stays_close() {
        let mut d = Director::new(Style::Calm);
        let b = Beat { speed: 9.0, fast: true, fighting: true, arrived: true, ..default() };
        for _ in 0..600 {
            d.step(1.0 / 60.0, &b);
        }
        assert!(matches!(d.shot, Shot::Chase | Shot::Lead), "{:?}", d.shot);
        let mut d = Director::new(Style::Action);
        let b = Beat { speed: 9.0, fast: true, arrived: true, close: true, ..default() };
        for _ in 0..600 {
            d.step(1.0 / 60.0, &b);
            assert!(matches!(d.shot, Shot::Chase | Shot::Lead | Shot::Shoulder), "{:?} is no way to look over a wall", d.shot);
        }
    }

    #[test]
    fn arriving_somewhere_new_cuts_wide_and_the_view_comes_back() {
        let mut d = Director::new(Style::Cinematic);
        let calm = Beat { speed: 3.0, ..default() };
        for _ in 0..200 {
            d.step(1.0 / 60.0, &calm);
        }
        assert_eq!(d.step(1.0 / 60.0, &Beat { arrived: true, ..calm }), Some(Shot::Wide));
        for _ in 0..(6.0 * 60.0) as i32 {
            d.step(1.0 / 60.0, &calm);
        }
        assert_eq!(d.shot, Shot::Chase);
    }
}
