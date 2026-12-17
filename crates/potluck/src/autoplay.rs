//! `--autoplay=bedwars|skywars|buildbattle`: a real game window that plays
//! one of the mini games by itself, in real time, by feeding the same
//! `Controls` a person would. It only has to play plausibly, not well: for
//! recording what each player sees through a whole round.
//!
//! It knows each game's map (the constants in `creations/<game>/main.luau`)
//! and reads what the client knows: where it and the other players are, the
//! blocks round it, its pockets and the creation's panels.

use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

use bevy::prelude::*;

use crate::blocks;
use crate::input::Controls;
use crate::items;
use crate::net::Net;
use crate::player::Me;
use crate::settings::Settings;
use crate::ui::{Act, Acts, Focus, Screen};
use crate::world::Voxels;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Game {
    BedWars,
    SkyWars,
    BuildBattle,
}

/// One thing to do, in order.
#[derive(Clone, Debug)]
enum Step {
    /// Stand still for this long.
    Wait(f32),
    /// Walk to a point (never off an edge), within this far.
    Walk(Vec3, f32),
    /// Bridge to a point with blocks from the hotbar, within this far.
    Bridge(Vec3, f32),
    /// Look at a point and press Interact now and then, this many times.
    Use(Vec3, u32),
    /// Buy at the shopkeeper standing at this point (Bed Wars).
    Shop(Vec3),
    /// Dig through the block at a point (a bed).
    Break(Vec3, f32),
    /// Go for the nearest other player, and hit them.
    Hunt,
    /// Build a little house round a point (Build Battle).
    House(IVec3),
}

#[derive(Resource)]
pub struct Auto {
    game: Game,
    steps: Vec<Step>,
    at: usize,
    /// Seconds in the current step.
    since: f32,
    /// Where this player stood last frame (a jump means they came back).
    last: Vec3,
    started: bool,
    /// Bridging: which way, and when the last block went down.
    axis: IVec3,
    placed: f32,
    interacted: f32,
    answered: f32,
    /// Shop progress.
    buys: u32,
    sword: bool,
    /// Build Battle: flying round the plots, rating them.
    judge: bool,
    seen: Vec3,
    uses: u32,
    stage: u32,
    /// House: cells still to place.
    cells: Vec<IVec3>,
    seed: u32,
    /// Seconds since the last strike.
    swung: f32,
}

/// `--record=FILE.mp4`: the window's own pictures, in real time, piped to
/// ffmpeg for the whole run. Stops with the game, or when the file
/// `FILE.stop` appears. Both queues are short, so a slow encoder or readback
/// drops pictures instead of holding them.
#[derive(Resource)]
struct Rec {
    tx: std::sync::mpsc::SyncSender<Picture>,
    flying: Arc<AtomicU32>,
    every: f32,
    since: f32,
    file: String,
    checked: f32,
}

struct Picture {
    bytes: Vec<u8>,
    size: (u32, u32),
    at: Instant,
}

fn record(time: Res<Time>, mut rec: ResMut<Rec>, mut commands: Commands, mut exit: MessageWriter<AppExit>) {
    rec.since += time.delta_secs();
    rec.checked += time.delta_secs();
    if rec.checked > 1.0 {
        rec.checked = 0.0;
        if std::path::Path::new(&format!("{}.stop", rec.file)).exists() {
            exit.write(AppExit::Success);
        }
    }
    if rec.since < rec.every || rec.flying.load(Ordering::Relaxed) >= 2 {
        return;
    }
    rec.since = (rec.since - rec.every).min(rec.every);
    rec.flying.fetch_add(1, Ordering::Relaxed);
    let (tx, flying, at) = (rec.tx.clone(), rec.flying.clone(), Instant::now());
    commands.spawn(bevy::render::view::screenshot::Screenshot::primary_window()).observe(move |shot: On<bevy::render::view::screenshot::ScreenshotCaptured>| {
        flying.fetch_sub(1, Ordering::Relaxed);
        if let Ok(d) = shot.image.clone().try_into_dynamic() {
            let rgba = d.to_rgba8();
            let size = (rgba.width(), rgba.height());
            let _ = tx.try_send(Picture { bytes: rgba.into_raw(), size, at });
        }
    });
}

fn start_recording(app: &mut App, file: String, fps: u32) {
    let (tx, rx) = std::sync::mpsc::sync_channel::<Picture>(3);
    let path = file.clone();
    std::thread::spawn(move || {
        use std::io::Write;
        // the encoder, the pictures' size, when the first was taken, and how many are in
        let mut out: Option<(std::process::Child, (u32, u32), Instant, u64)> = None;
        while let Ok(p) = rx.recv() {
            if out.is_none() {
                let child = std::process::Command::new("ffmpeg")
                    .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", p.size.0, p.size.1), "-r", &fps.to_string(), "-i", "-"])
                    .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-g", "60", "-movflags", "frag_keyframe+empty_moov+default_base_moof"])
                    .arg(&path)
                    .stdin(std::process::Stdio::piped())
                    .spawn();
                let Ok(child) = child else { break };
                out = Some((child, p.size, p.at, 0));
            }
            let Some((child, size, first, written)) = out.as_mut() else { break };
            if p.size != *size {
                continue;
            }
            // as many copies as keep the film on the clock
            let due = (p.at.saturating_duration_since(*first).as_secs_f64() * fps as f64) as u64 + 1;
            let copies = due.saturating_sub(*written).min(fps as u64 * 5);
            let Some(pipe) = child.stdin.as_mut() else { break };
            for _ in 0..copies {
                if pipe.write_all(&p.bytes).is_err() {
                    return;
                }
            }
            *written = due;
        }
        if let Some((mut child, ..)) = out {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    });
    app.insert_resource(Rec { tx, flying: Arc::new(AtomicU32::new(0)), every: 1.0 / fps as f32, since: 0.0, file, checked: 0.0 });
    app.add_systems(Update, record);
}

pub fn add(app: &mut App, game: &str, name: String, record: Option<String>) {
    if let Some(f) = record {
        start_recording(app, f, 30);
    }
    let game = match game {
        "bedwars" => Game::BedWars,
        "skywars" => Game::SkyWars,
        _ => Game::BuildBattle,
    };
    let seed = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    app.insert_resource(Auto { game, steps: vec![], at: 0, since: 0.0, last: Vec3::ZERO, started: false, axis: IVec3::ZERO, placed: 0.0, interacted: 0.0, answered: 0.0, buys: 0, sword: false, judge: false, seen: Vec3::ZERO, uses: 0, stage: 0, cells: vec![], seed, swung: 0.0 });
    let world_name = match game {
        Game::BedWars => "bedwars",
        Game::SkyWars => "skywars",
        Game::BuildBattle => "buildbattle",
    };
    let (n, w) = (name, world_name.to_string());
    app.add_systems(Startup, move |mut settings: ResMut<Settings>, mut net: ResMut<Net>| {
        settings.name = n.clone();
        settings.age_asked = true;
        net.going = Some((w.clone(), None));
    });
    // a window behind the others still plays, at full rate
    app.insert_resource(bevy::winit::WinitSettings::continuous());
    app.add_systems(Update, drive.after(crate::input::read).before(crate::ui::menu_input));
}

const MAP: Vec3 = Vec3::new(192.0, 0.0, -560.0);

fn wrap(a: f32) -> f32 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    }
    if a < -PI {
        a += TAU;
    }
    a
}

fn yaw_for(dir: Vec3) -> f32 {
    (-dir.x).atan2(-dir.z)
}

/// Turns toward a point; true once it's near enough.
fn face(me: &Me, c: &mut Controls, at: Vec3, dt: f32) -> bool {
    let d = at - me.eye();
    let want_yaw = yaw_for(Vec3::new(d.x, 0.0, d.z));
    let flat = (d.x * d.x + d.z * d.z).sqrt().max(0.001);
    let want_pitch = d.y.atan2(flat).clamp(-1.5, 1.5);
    turn(me, c, want_yaw, want_pitch, dt)
}

fn turn(me: &Me, c: &mut Controls, want_yaw: f32, want_pitch: f32, dt: f32) -> bool {
    let dy = wrap(want_yaw - me.yaw);
    let dp = want_pitch - me.pitch;
    let step = 9.0 * dt;
    c.look.x = -dy.clamp(-step, step);
    c.look.y = -dp.clamp(-step, step);
    dy.abs() < 0.06 && dp.abs() < 0.08
}

fn cell(p: Vec3) -> IVec3 {
    IVec3::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
}

fn solid(v: &Voxels, p: IVec3) -> bool {
    blocks::is_solid(v.get(p.x, p.y, p.z))
}

/// The hotbar slot with something placeable (and counted), if any.
fn block_slot(me: &Me) -> Option<usize> {
    (0..items::HOTBAR).find(|&i| {
        let s = me.pockets.0[i];
        !s.empty() && s.thing < items::FIRST_ITEM && !items::name(s.thing).to_ascii_lowercase().contains("bed")
    })
}

fn slot_named(me: &Me, word: &str) -> Option<usize> {
    (0..items::HOTBAR).find(|&i| {
        let s = me.pockets.0[i];
        !s.empty() && items::name(s.thing).to_ascii_lowercase().contains(word)
    })
}

fn others<'a>(net: &'a Net) -> Vec<(String, Vec3)> {
    net.remote_players().iter().map(|r| (r.name.clone(), r.pos)).collect()
}

fn nearest(me: &Me, net: &Net) -> Option<Vec3> {
    others(net).into_iter().map(|(_, p)| p).filter(|p| p.y > 40.0 && (p.y - me.pos.y).abs() < 30.0).min_by(|a, b| a.distance(me.pos).total_cmp(&b.distance(me.pos)))
}

#[allow(clippy::too_many_arguments)]
fn drive(
    time: Res<Time>,
    mut a: ResMut<Auto>,
    mut c: ResMut<Controls>,
    mut me: ResMut<Me>,
    focus: Res<Focus>,
    mut acts: ResMut<Acts>,
    voxels: Res<Voxels>,
    net: Res<Net>,
) {
    let dt = time.delta_secs().min(0.1);
    a.since += time.delta_secs().min(1.0);
    a.placed += dt;
    a.interacted += dt;
    a.answered += dt;
    a.swung += dt;
    // Build Battle starts creative with an empty hotbar: take some blocks,
    // as the block picker would
    if a.game == Game::BuildBattle && a.started && !(0..items::HOTBAR).any(|i| me.pockets.0[i].thing != 0 && !me.pockets.0[i].empty()) {
        let names = ["Stone bricks", "Cobblestone", "Planks", "Glass", "Red wool", "Orange wool", "Yellow wool"];
        let first = a.seed as usize;
        for (i, slot) in (0..names.len()).zip(1..) {
            if let Some(thing) = items::by_name(names[(first + i) % names.len()]) {
                me.pockets.0[slot] = items::Slot { thing, count: 64 };
            }
        }
    }
    // while judging, stay up in the air as a player who flies would (from the
    // first frame there: the rating panel opens as they're carried over)
    if a.game == Game::BuildBattle && a.started && me.pos.y < 100.0 && me.pos.distance(a.seen) > 12.0 && a.seen != Vec3::ZERO {
        info!("autoplay: judging");
        a.judge = true;
    }
    a.seen = me.pos;
    // the rating panel, or having dropped under the plots, is judging too
    let rating = focus.panel.as_ref().is_some_and(|p| p.title == "Rate this build");
    if a.game == Game::BuildBattle && (rating || a.started && me.pos.y < 60.0) {
        a.judge = true;
    }
    if a.judge {
        me.flying = true;
        if me.pos.y >= 85.0 {
            me.vel = Vec3::ZERO;
        }
    }
    let me = &*me;

    // the creation's questions
    if focus.screen == Screen::Panel {
        if let Some(p) = &focus.panel {
            if a.answered > 0.7 {
                a.answered = 0.0;
                let n = p.choices.len() as u32;
                let title = p.title.as_str();
                let pick = if title == "Pick a theme" {
                    Some(a.seed % n.max(1))
                } else if title == "Rate this build" {
                    Some(3 + (a.seed.wrapping_add(n) % 3).min(n.saturating_sub(2)))
                } else if title == "Shop" {
                    match a.stage {
                        0 => Some(0),
                        1 => Some(1),
                        _ => None,
                    }
                } else if title == "Blocks" {
                    if a.buys < 4 {
                        a.buys += 1;
                        Some(0)
                    } else {
                        a.stage = 1;
                        Some(n.saturating_sub(1))
                    }
                } else if title == "Swords" {
                    if !a.sword {
                        a.sword = true;
                        Some(0)
                    } else {
                        a.stage = 2;
                        Some(n.saturating_sub(1))
                    }
                } else {
                    None
                };
                acts.0.push(Act::Answer(pick));
                if title == "Shop" && pick.is_none() {
                    a.stage = 3;
                }
            }
        }
        return;
    }
    if !focus.playing() {
        // a window without the keyboard pauses; this one plays on
        if focus.screen == Screen::Pause && a.answered > 0.5 {
            a.answered = 0.0;
            acts.0.push(Act::Resume);
        }
        return;
    }

    // where we are: not in the game's world yet, waiting in its room, or in the round
    let near_map = Vec3::new(me.pos.x - MAP.x, 0.0, me.pos.z - MAP.z).length() < 130.0;
    if !near_map {
        return;
    }
    let in_room = me.pos.y > 100.0;
    let came_back = me.pos.distance(a.last) > 12.0 && a.last != Vec3::ZERO;
    a.last = me.pos;
    if in_room {
        a.judge = false;
        a.started = false;
        a.steps.clear();
        // look about while waiting
        c.look.x = 0.01;
        return;
    }
    if a.judge {
        // carried to in front of each plot: look back at it
        if me.pos.y < 85.0 {
            // fly back up, as a player would with jump
            c.jump = true;
        }
        face(me, &mut c, Vec3::new(me.pos.x, 72.0, me.pos.z - 14.0), dt);
        return;
    }
    if !a.started || came_back {
        a.started = true;
        let steps = plan(&a, me, came_back && !a.steps.is_empty());
        a.steps = steps;
        a.at = 0;
        a.since = 0.0;
        a.buys = 0;
        a.uses = 0;
        a.sword = false;
        a.stage = 0;
        a.cells.clear();
        if let Step::House(centre) = a.steps.last().cloned().unwrap_or(Step::Wait(1.0)) {
            a.cells = house(centre);
        }
    }
    if a.at >= a.steps.len() {
        // nothing left: hunt
        a.steps.push(Step::Hunt);
    }
    let step = a.steps[a.at].clone();
    let done = run(&mut a, &step, me, &mut c, &voxels, &net, dt);
    if done {
        a.at += 1;
        a.since = 0.0;
        a.uses = 0;
        a.axis = IVec3::ZERO;
    }
}

/// The steps for this game from where the round found us.
fn plan(a: &Auto, me: &Me, again: bool) -> Vec<Step> {
    let y = me.pos.y;
    match a.game {
        Game::BedWars => {
            let c = Vec3::new(192.0, 76.0, -560.0);
            // which island: the nearest of the four
            let dirs = [Vec3::new(0.0, 0.0, -1.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), Vec3::new(-1.0, 0.0, 0.0)];
            let (mine, _) = dirs.iter().enumerate().min_by(|(_, p), (_, q)| (c + **p * 46.0).distance(me.pos).total_cmp(&(c + **q * 46.0).distance(me.pos))).unwrap();
            let dir = dirs[mine];
            let centre = c + dir * 46.0;
            let side = Vec3::new(dir.z, 0.0, -dir.x);
            let foe_dir = side;
            let foe = c + foe_dir * 46.0;
            let up = Vec3::Y;
            vec![
                Step::Walk(centre + dir * 5.0 + up, 0.6),
                Step::Wait(if again { 14.0 } else { 34.0 }),
                Step::Walk(centre + side * 3.0 + up, 1.2),
                Step::Shop(centre + side * 4.0 + up + Vec3::new(0.0, 0.0, 0.0)),
                Step::Walk(centre - dir * 2.0 + up, 1.0),
                Step::Bridge(c + up, 6.0),
                Step::Walk(c + foe_dir * 8.0 + up, 1.0),
                Step::Bridge(foe + up - foe_dir * 2.0, 5.0),
                Step::Walk(foe - foe_dir * 3.0 + up, 1.5),
                Step::Break(foe - foe_dir * 4.0 + up, 14.0),
                Step::Hunt,
            ]
        }
        Game::SkyWars => {
            let c = Vec3::new(192.0, 80.0, -560.0);
            let up = Vec3::Y;
            // our seat: the nearest of the eight round the ring
            let seat = (0..8)
                .map(|i| {
                    let t = i as f32 / 8.0 * TAU;
                    c + Vec3::new((t.sin() * 34.0 + 0.5).floor(), 0.0, (-t.cos() * 34.0 + 0.5).floor())
                })
                .min_by(|p, q| p.distance(me.pos).total_cmp(&q.distance(me.pos)))
                .unwrap();
            let d = c - seat;
            let inward = if d.x.abs() > d.z.abs() { Vec3::new(d.x.signum(), 0.0, 0.0) } else { Vec3::new(0.0, 0.0, d.z.signum()) };
            let side = Vec3::new(inward.z, 0.0, -inward.x);
            let _ = y;
            vec![
                Step::Wait(if again { 1.0 } else { 6.0 }),
                Step::Use(seat + side * 3.0 + up, 2),
                Step::Use(seat - side * 3.0 + up, 2),
                Step::Bridge(c + up * 2.0, 7.0),
                Step::Hunt,
            ]
        }
        Game::BuildBattle => {
            let centre = IVec3::new(me.pos.x.floor() as i32, me.pos.y.floor() as i32, me.pos.z.floor() as i32);
            vec![Step::Wait(1.0), Step::House(centre)]
        }
    }
}

/// A small house to build round `centre` (the cell the builder stands in):
/// walls a layer at a time, then the roof.
fn house(centre: IVec3) -> Vec<IVec3> {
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

/// Walks one frame of a step; true when it's over.
fn run(a: &mut Auto, step: &Step, me: &Me, c: &mut Controls, v: &Voxels, net: &Net, dt: f32) -> bool {
    match step {
        Step::Wait(s) => a.since >= *s,
        Step::Walk(to, within) => {
            let d = Vec3::new(to.x - me.pos.x, 0.0, to.z - me.pos.z);
            if d.length() <= *within || a.since > 40.0 {
                return true;
            }
            go_ahead(me, c, v, to, dt);
            false
        }
        Step::Bridge(to, within) => bridge(a, me, c, v, to, *within, dt),
        Step::Use(at, times) => {
            let near = Vec3::new(at.x - me.pos.x, 0.0, at.z - me.pos.z).length();
            if near > 2.4 {
                go_ahead(me, c, v, at, dt);
                return a.since > 40.0;
            }
            let ready = face(me, c, *at + Vec3::splat(0.5), dt);
            if ready && a.interacted > 0.9 {
                a.interacted = 0.0;
                c.interact = true;
                a.uses += 1;
            }
            a.uses >= *times || a.since > 40.0
        }
        Step::Shop(at) => {
            // look at the shopkeeper and use it until the shopping has been done
            if a.stage >= 3 || a.since > 70.0 {
                return true;
            }
            let ready = face(me, c, *at + Vec3::new(0.0, 0.9, 0.0), dt);
            if ready && a.interacted > 1.2 {
                a.interacted = 0.0;
                c.interact = true;
            }
            false
        }
        Step::Break(at, secs) => {
            if v.get(cell(*at).x, cell(*at).y, cell(*at).z) == blocks::AIR || a.since > *secs {
                return true;
            }
            let near = Vec3::new(at.x - me.pos.x, 0.0, at.z - me.pos.z).length();
            if near > 2.5 {
                go_ahead(me, c, v, at, dt);
                return false;
            }
            face(me, c, *at + Vec3::new(0.5, 0.5, 0.5), dt);
            c.break_held = true;
            false
        }
        Step::Hunt => {
            if let Some(p) = nearest(me, net) {
                let d = p - me.pos;
                let flat = Vec3::new(d.x, 0.0, d.z).length();
                if flat < 12.0 && d.y.abs() < 6.0 {
                    let _ = face(me, c, p + Vec3::Y * 1.0, dt);
                    if let Some(s) = slot_named(me, "sword") {
                        c.hotbar_slot = Some(s);
                    }
                    if flat > 2.2 {
                        go_ahead(me, c, v, &p, dt);
                    }
                    c.break_held = true;
                    c.break_pressed = a.swung > 0.45;
                    if c.break_pressed {
                        a.swung = 0.0;
                    }
                } else {
                    go_ahead(me, c, v, &p, dt);
                }
            } else {
                // nobody in sight: look around
                c.look.x = 0.02;
            }
            false
        }
        Step::House(_) => build(a, me, c, v, dt),
    }
}

/// Walks toward a point, turning first, jumping up a step, and stopping at a drop.
fn go_ahead(me: &Me, c: &mut Controls, v: &Voxels, to: &Vec3, dt: f32) {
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
    let floor_ahead = (1..=3).any(|k| solid(v, IVec3::new(ahead.x, feet - k, ahead.z)));
    if !floor_ahead && me.on_ground {
        return;
    }
    if solid(v, IVec3::new(ahead.x, feet, ahead.z)) && me.on_ground {
        c.jump = true;
        c.jump_pressed = true;
    }
    c.mv = Vec2::new(0.0, 1.0);
}

/// Bridges backward along one axis: facing away from where it goes, drifting
/// back a little past the edge of the block it stands on, and putting the
/// next block against that block's side.
fn bridge(a: &mut Auto, me: &Me, c: &mut Controls, v: &Voxels, to: &Vec3, within: f32, dt: f32) -> bool {
    let d = Vec3::new(to.x - me.pos.x, 0.0, to.z - me.pos.z);
    if d.length() <= within || a.since > 90.0 {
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
    if !solid(v, s) {
        s -= axis;
    }
    if !solid(v, s) {
        s -= IVec3::Y * 0;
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
    let air = !solid(v, f);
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
        if over < 0.22 {
            c.mv = drift(1.0);
        } else {
            c.mv = drift(0.0);
        }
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

/// Puts the house's blocks down one by one against what's already there.
fn build(a: &mut Auto, me: &Me, c: &mut Controls, v: &Voxels, dt: f32) -> bool {
    if a.since > 100.0 {
        return false;
    }
    // choose a block from the hotbar (creative): a different one per layer
    let layer = a.cells.first().map(|p| p.y).unwrap_or(0);
    let blocks_ready: Vec<usize> = (0..items::HOTBAR).filter(|&i| me.pockets.0[i].thing != 0 && me.pockets.0[i].thing < items::FIRST_ITEM).collect();
    if let Some(s) = blocks_ready.get((layer.rem_euclid(7)) as usize % blocks_ready.len().max(1)) {
        c.hotbar_slot = Some(*s);
    }
    while let Some(first) = a.cells.first().copied() {
        if solid(v, first) {
            a.cells.remove(0);
        } else {
            break;
        }
    }
    let Some(target) = a.cells.first().copied() else {
        // done: stand and look at it
        c.look.x = 0.01;
        return false;
    };
    // an existing neighbour to put it against: below first, then a side
    let try_faces = [IVec3::NEG_Y, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
    let mut best: Option<(IVec3, IVec3)> = None;
    for f in try_faces {
        let n = target + f;
        if solid(v, n) {
            best = Some((n, -f));
            break;
        }
    }
    let Some((neighbour, normal)) = best else {
        // nothing to hold it yet: skip to the next
        a.cells.remove(0);
        return false;
    };
    let aim = Vec3::new(neighbour.x as f32 + 0.5, neighbour.y as f32 + 0.5, neighbour.z as f32 + 0.5) + Vec3::new(normal.x as f32, normal.y as f32, normal.z as f32) * 0.5;
    // stay in the middle of the plot, off the cell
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
