//! A scripted play-through for testing and for showing the game: it plays
//! with the same controls a player has, at a fixed 30 frames a second
//! however slowly the machine draws, and records every frame to a video
//! (through ffmpeg) with stills along the way.
//!
//! ```sh
//! potluck --demo=DIR [--size=1280x720]
//! ```
//!
//! DIR gets `potluck-test-run.mp4` and numbered PNG stills.
//!
//! Recording starts once the world is drawn: its chunks meshed and the
//! graphics card's pipelines compiled, which carries on in the background
//! while the first frames show an empty or half-drawn world.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::view::screenshot::ScreenshotCaptured;
use bevy::render::{Render, RenderApp, RenderSystems};

use crate::blocks;
use crate::creations::Library;
use crate::creatures::Herd;
use crate::input::Controls;
use crate::player::Me;
use crate::render::Clock;
use crate::script::Scripts;
use crate::settings::Settings;
use crate::ui::{self, Acts, Focus, Kind, Screen, WorldInfo};
use crate::world::{self, Voxels};

pub const FPS: f64 = 30.0;

/// Frames a second for this recording (`--fps=60`; 30 unless said).
static RATE: AtomicU32 = AtomicU32::new(30);

fn fps() -> f64 {
    RATE.load(Ordering::Relaxed) as f64
}

/// How many frames in a row the world has had every pipeline it needs before
/// recording starts, and how long to wait for that at most.
const DRAWN_FRAMES: u32 = 15;
const DRAWN_WAIT: std::time::Duration = std::time::Duration::from_secs(600);

/// Frames in a row drawn with no pipeline still compiling, counted in the
/// render world.
#[derive(Resource, Clone, Default)]
struct Drawn(Arc<AtomicU32>);

fn count_drawn(pipelines: Res<PipelineCache>, drawn: Res<Drawn>) {
    if pipelines.waiting_pipelines().next().is_none() {
        drawn.0.fetch_add(1, Ordering::Relaxed);
    } else {
        drawn.0.store(0, Ordering::Relaxed);
    }
}

/// Where the other players are, on average (for a film that follows a crowd).
static CROWD: Mutex<Option<Vec3>> = Mutex::new(None);

fn watch_crowd(people: Query<&GlobalTransform, With<crate::creatures::Person>>) {
    if CAST.lock().unwrap().is_some() {
        return;
    }
    // follow one of them: the one nearest where the last was seen (the Green, to begin with)
    let from = (*CROWD.lock().unwrap()).unwrap_or(Vec3::new(world::GREEN.x as f32, 0.0, world::GREEN.z as f32));
    let near = people.iter().map(|t| t.translation()).min_by(|a, b| a.xz().distance(from.xz()).total_cmp(&b.xz().distance(from.xz())));
    let mut held = CROWD.lock().unwrap();
    *held = near.or(*held);
}

/// People for a film to walk and run: looks, lanes and speeds from the plan's "cast".
struct Walker {
    look: String,
    lane: f32,
    start: f32,
    walk: f32,
    run: f32,
    hold: String,
}
struct FilmCast {
    walkers: Vec<Walker>,
    run_at: f32,
}
static CAST: Mutex<Option<FilmCast>> = Mutex::new(None);
/// Seconds into the film, and whether it has begun.
static FILM_T: Mutex<Option<f32>> = Mutex::new(None);

#[derive(Default)]
struct CastState {
    spawned: Vec<(Entity, f32)>,
    x: Vec<f32>,
    last: f32,
}

fn film_cast(mut commands: Commands, mut st: Local<CastState>, mut people: Query<&mut Transform, With<crate::creatures::Person>>, mut voxels: ResMut<Voxels>, time: Res<Time>) {
    let guard = CAST.lock().unwrap();
    let Some(cast) = guard.as_ref() else { return };
    let y = (world::GREEN_Y + 1) as f32;
    if st.spawned.is_empty() {
        if time.elapsed_secs() < 1.0 {
            return;
        }
        let lo = cast.walkers.iter().map(|w| w.start).fold(f32::MAX, f32::min);
        let lane = CAST_LANE.floor() as i32;
        for x in (lo - 12.0) as i32..=(lo + 90.0) as i32 {
            for z in lane - 6..=lane + 8 {
                voxels.set(IVec3::new(x, world::GREEN_Y, z), blocks::PLANKS);
                for h in world::GREEN_Y + 1..=world::GREEN_Y + 6 {
                    voxels.set(IVec3::new(x, h, z), blocks::AIR);
                }
            }
        }
        for w in &cast.walkers {
            let Some(look) = crate::skins::by_key(&w.look) else { continue };
            let hold = crate::items::by_name(&w.hold).unwrap_or(0);
            let at = Vec3::new(w.start, y, CAST_LANE + w.lane);
            let e = commands.spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)), Visibility::default(), crate::creatures::Person::new(&look), crate::held::Holds(hold), crate::worn::Wears::default())).id();
            st.spawned.push((e, w.start));
            st.x.push(w.start);
        }
        return;
    }
    let t = FILM_T.lock().unwrap().unwrap_or(-1.0);
    let dt = if t >= 0.0 { (t - st.last).max(0.0) } else { 0.0 };
    if t >= 0.0 {
        st.last = t;
    }
    let mut sum = Vec3::ZERO;
    for i in 0..st.spawned.len() {
        let w = &cast.walkers[i];
        let speed = if t >= cast.run_at { w.run } else { w.walk };
        st.x[i] += speed * dt;
        let at = Vec3::new(st.x[i], y, CAST_LANE + w.lane);
        if let Ok(mut tr) = people.get_mut(st.spawned[i].0) {
            tr.translation = at;
        }
        sum += at;
    }
    if !st.spawned.is_empty() {
        *CROWD.lock().unwrap() = Some(sum / st.spawned.len() as f32);
    }
}

/// What the steps share: the creature being ridden, the remix's id.
#[derive(Default)]
pub struct Mem {
    pub mount: Option<u64>,
    pub remix: Option<String>,
    pub stuck: f32,
    pub placed: u32,
    pub from: f32,
    /// Where to build from, and frames spent building.
    pub spot: Vec2,
    pub built: u32,
    /// Whether the walk has reached the gap in the paddock's hay bales.
    pub in_gap: bool,
}

pub struct Ctx<'a> {
    pub c: &'a mut Controls,
    pub me: &'a mut Me,
    pub focus: &'a mut Focus,
    pub acts: &'a mut Acts,
    pub clock: &'a mut Clock,
    pub herd: &'a Herd,
    pub lib: &'a Library,
    pub scripts: &'a Scripts,
    pub settings: &'a Settings,
    pub info: &'a WorldInfo,
    pub voxels: &'a Voxels,
    pub mem: &'a mut Mem,
    pub dt: f32,
    /// Seconds and frames since the step began.
    pub t: f32,
    pub frame: u32,
    pub still: Option<String>,
    /// Blocks to put down after this frame's step.
    pub puts: Vec<(IVec3, blocks::BlockId)>,
    /// A film's events that need what a step can't change itself.
    pub extra: Vec<serde_json::Value>,
}

type Run = Box<dyn FnMut(&mut Ctx) -> bool + Send + Sync>;

pub struct Step {
    /// Not recorded: the world catches up first.
    quiet: bool,
    caption: &'static str,
    secs: f32,
    run: Run,
}

fn step(caption: &'static str, secs: f32, run: impl FnMut(&mut Ctx) -> bool + Send + Sync + 'static) -> Step {
    Step { quiet: false, caption, secs, run: Box::new(run) }
}

struct Recorder {
    ffmpeg: Option<Child>,
    size: UVec2,
    out: PathBuf,
    file: String,
    /// Frames that came back early, until the ones before them arrive.
    waiting: BTreeMap<u32, Vec<u8>>,
    next: u32,
    failed: bool,
}

impl Recorder {
    fn frame(&mut self, n: u32, img: &Image, still: Option<PathBuf>) {
        let Ok(dynamic) = img.clone().try_into_dynamic() else {
            self.failed = true;
            return;
        };
        let rgba = dynamic.to_rgba8();
        if let Some(p) = still {
            let _ = rgba.save(&p);
        }
        // every frame has to go in, or the ones after it wait for it forever
        let bytes = if rgba.width() != self.size.x || rgba.height() != self.size.y {
            warn!("Demo: frame {n} is {}x{}, not {}x{}", rgba.width(), rgba.height(), self.size.x, self.size.y);
            vec![0; (self.size.x * self.size.y * 4) as usize]
        } else {
            rgba.into_raw()
        };
        self.waiting.insert(n, bytes);
        if self.ffmpeg.is_none() && !self.failed {
            let video = self.out.join(&self.file);
            let child = Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
                .arg(format!("{}x{}", self.size.x, self.size.y))
                .args(["-r", &fps().to_string(), "-i", "-", "-c:v", "libx264", "-preset", "medium"])
                // POTLUCK_FILM_LOSSLESS=1: every frame exactly, for comparing neighbours
                .args(if std::env::var_os("POTLUCK_FILM_LOSSLESS").is_some() { ["-crf", "0", "-pix_fmt", "yuv444p"] } else { ["-crf", "20", "-pix_fmt", "yuv420p"] })
                .args(["-movflags", "+faststart"])
                .arg(&video)
                .stdin(Stdio::piped())
                .spawn();
            match child {
                Ok(c) => self.ffmpeg = Some(c),
                Err(e) => {
                    error!("Couldn't start ffmpeg: {e}");
                    self.failed = true;
                }
            }
        }
        while let Some(bytes) = self.waiting.remove(&self.next) {
            if let Some(stdin) = self.ffmpeg.as_mut().and_then(|c| c.stdin.as_mut()) {
                if stdin.write_all(&bytes).is_err() {
                    self.failed = true;
                }
            }
            self.next += 1;
        }
    }

    fn finish(&mut self) {
        if let Some(mut c) = self.ffmpeg.take() {
            drop(c.stdin.take());
            let _ = c.wait();
        }
    }
}

#[derive(Resource)]
pub struct Demo {
    steps: Vec<Step>,
    at: usize,
    since: f32,
    frames: u32,
    /// Frames asked for and frames written.
    shot: u32,
    rec: Arc<Mutex<Recorder>>,
    dir: PathBuf,
    stills: u32,
    started: bool,
    ended: f32,
    wall: std::time::Instant,
}

#[derive(Component)]
pub struct Caption;

pub fn add(app: &mut App, dir: PathBuf, size: UVec2, cast: bool, film: Option<(String, String)>, rate: u32) {
    RATE.store(rate.max(1), Ordering::Relaxed);
    let video = film.as_ref().map(|f| f.0.clone()).unwrap_or_else(|| "potluck-test-run.mp4".into());
    let _ = std::fs::create_dir_all(&dir);
    let rec = Recorder { ffmpeg: None, size, out: dir.clone(), file: video.into(), waiting: BTreeMap::new(), next: 0, failed: false };
    let drawn = Drawn::default();
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(drawn.clone()).add_systems(Render, count_drawn.in_set(RenderSystems::Cleanup));
    }
    app.insert_resource(drawn);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / fps())))
        .insert_resource(Demo { steps: match &film { Some((_, plan)) => film_script(plan), None if cast => cast_script(), None => script() }, at: 0, since: 0.0, frames: 0, shot: 0, rec: Arc::new(Mutex::new(rec)), dir, stills: 0, started: false, ended: 0.0, wall: std::time::Instant::now() })
        .add_systems(PostStartup, spawn_caption)
        .add_systems(Update, (drive.after(crate::input::read).before(ui::menu_input), toasts_below_caption, watch_crowd, film_cast))
        .init_resource::<Hands>()
        .add_systems(PreUpdate, hands.after(bevy::input::InputSystems));
    if cast {
        app.init_resource::<Cast>().add_systems(Update, cast_drive);
    }
}

/// A film's "hw" events: real keys, mouse buttons, movement, the wheel, the
/// cursor and the window's focus, so the game's own input code does the rest.
#[derive(Resource, Default)]
struct Hands {
    /// (seconds left, the event, whether it has started)
    live: Vec<(f32, serde_json::Value, bool)>,
}

fn key_of(name: &str) -> Option<KeyCode> {
    Some(match name {
        "W" => KeyCode::KeyW,
        "A" => KeyCode::KeyA,
        "S" => KeyCode::KeyS,
        "D" => KeyCode::KeyD,
        "E" => KeyCode::KeyE,
        "F" => KeyCode::KeyF,
        "Q" => KeyCode::KeyQ,
        "V" => KeyCode::KeyV,
        "F4" => KeyCode::F4,
        "F5" => KeyCode::F5,
        "Space" => KeyCode::Space,
        "Shift" => KeyCode::ShiftLeft,
        "Ctrl" => KeyCode::ControlLeft,
        _ => return None,
    })
}

fn hands(
    time: Res<Time>,
    mut h: ResMut<Hands>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<bevy::input::mouse::AccumulatedMouseMotion>,
    mut wheel: ResMut<bevy::input::mouse::AccumulatedMouseScroll>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    let dt = time.delta_secs();
    for (left, e, started) in &mut h.live {
        let first = !*started;
        *started = true;
        *left -= dt;
        let over = *left <= 0.0;
        for k in e["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).filter_map(key_of) {
            if over { keys.release(k) } else { keys.press(k) }
        }
        for b in e["mouse"].as_array().into_iter().flatten().filter_map(|k| k.as_str()) {
            let b = if b == "Right" { MouseButton::Right } else { MouseButton::Left };
            if over { mouse.release(b) } else { mouse.press(b) }
        }
        if let Some(v) = e["move"].as_array() {
            motion.delta = Vec2::new(v[0].as_f64().unwrap_or(0.0) as f32, v[1].as_f64().unwrap_or(0.0) as f32) * dt;
        }
        if first {
            if let Some(n) = e["wheel"].as_f64() {
                wheel.delta.y = n as f32;
            }
        }
        if let Ok(mut w) = windows.single_mut() {
            if let Some(v) = e["cursor"].as_array() {
                // as a share of the window
                let (sx, sy) = (w.width(), w.height());
                w.set_cursor_position(Some(Vec2::new(v[0].as_f64().unwrap_or(0.5) as f32 * sx, v[1].as_f64().unwrap_or(0.5) as f32 * sy)));
            }
            if let Some(f) = e["focus"].as_bool() {
                w.focused = f;
            }
        }
    }
    h.live.retain(|l| l.0 > 0.0);
}

/// Messages show under the caption rather than behind it.
fn toasts_below_caption(mut toast: Query<&mut Node, Added<ui::ToastBox>>) {
    for mut n in &mut toast {
        n.top = px(84);
    }
}

fn spawn_caption(mut commands: Commands, fonts: Res<ui::Fonts>) {
    commands
        .spawn((Node { position_type: PositionType::Absolute, top: px(18), width: percent(100), justify_content: JustifyContent::Center, ..default() }, GlobalZIndex(50)))
        .with_children(|p| {
            p.spawn((
                Caption,
                Text::new(""),
                TextFont { font: fonts.lines.clone().into(), font_size: FontSize::Px(30.0), ..default() },
                TextColor(Color::srgb(1.0, 0.95, 0.85)),
                Node { padding: UiRect::axes(px(22), px(8)), border_radius: BorderRadius::all(px(14)), ..default() },
                BackgroundColor(Color::srgba(0.07, 0.08, 0.1, 0.72)),
                Visibility::Hidden,
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    mut demo: ResMut<Demo>,
    time: Res<Time>,
    mut c: ResMut<Controls>,
    mut me: ResMut<Me>,
    mut focus: ResMut<Focus>,
    mut acts: ResMut<Acts>,
    mut clock: ResMut<Clock>,
    world: (ResMut<Herd>, Res<Library>, Res<Scripts>, ResMut<Settings>, Res<WorldInfo>, ResMut<Voxels>),
    ready: (Res<Drawn>, Option<Res<Cast>>),
    mut caption: Query<(&mut Text, &mut Visibility), With<Caption>>,
    mut mem: Local<Mem>,
    off: Option<Res<crate::render::Offscreen>>,
    mut exit: MessageWriter<AppExit>,
    mut hw: ResMut<Hands>,
) {
    let (mut herd, lib, scripts, mut settings, info, mut voxels) = world;
    let dt = time.delta_secs();
    // wait for the world to be drawn before the first frame, and for the
    // walk cast to take its places
    if !demo.started {
        let (drawn, cast) = ready;
        let drawn = drawn.0.load(Ordering::Relaxed) >= DRAWN_FRAMES || demo.wall.elapsed() > DRAWN_WAIT;
        let placed = cast.is_none_or(|c| c.ready(time.elapsed_secs()));
        if time.elapsed_secs() > 2.0 && voxels.dirty.is_empty() && drawn && placed {
            demo.started = true;
            demo.wall = std::time::Instant::now();
            info!("Demo: the world is ready; recording");
        }
        return;
    }
    if demo.at >= demo.steps.len() {
        // let the last frames come back, then stop
        demo.ended += dt;
        let written = demo.rec.lock().unwrap().next;
        if written >= demo.shot || demo.ended > 20.0 {
            demo.rec.lock().unwrap().finish();
            info!("Demo: {} frames written to {}", written, demo.dir.display());
            exit.write(AppExit::Success);
        }
        return;
    }
    let at = demo.at;
    let since = demo.since;
    let frame = demo.frames;
    let mut ctx = Ctx {
        c: &mut c,
        me: &mut me,
        focus: &mut focus,
        acts: &mut acts,
        clock: &mut clock,
        herd: &herd,
        lib: &lib,
        scripts: &scripts,
        settings: &settings,
        info: &info,
        voxels: &*voxels,
        mem: &mut mem,
        dt,
        t: since,
        frame,
        still: None,
        puts: Vec::new(),
        extra: Vec::new(),
    };
    let s = &mut demo.steps[at];
    let done = (s.run)(&mut ctx) || since >= s.secs;
    let cap = s.caption;
    let still = ctx.still.take();
    let puts = std::mem::take(&mut ctx.puts);
    let extra = std::mem::take(&mut ctx.extra);
    for e in extra {
        if e["hw"].is_object() {
            hw.live.push((e["hw"]["for"].as_f64().unwrap_or(0.05) as f32, e["hw"].clone(), false));
        }
        if let Some(n) = e["name"].as_str() {
            settings.name = n.to_string();
        }
        if let (Some(creation), Some(kind)) = (e["spawn"]["creation"].as_str(), e["spawn"]["kind"].as_str()) {
            let at = |i: usize| e["spawn"]["at"][i].as_f64().unwrap_or(0.0) as f32;
            if let Some(def) = scripts.vms.get(creation).and_then(|vm| vm.kinds.iter().find(|k| k.name == kind)) {
                // "above": that far over the ground at x, z (a flyer), in place of a height
                let y = match e["spawn"]["above"].as_f64() {
                    Some(h) => voxels.top(at(0).floor() as i32, at(2).floor() as i32) as f32 + 1.0 + h as f32,
                    None => at(1),
                };
                let id = herd.spawn(creation, def, Vec3::new(at(0), y, at(2)));
                info!("Film: spawned {kind} as {id}");
            } else {
                info!("Film: no kind {kind} in {creation}");
            }
        }
    }
    for (p, b) in puts {
        if voxels.has(world::key_of(p.x, p.z)) && voxels.at(p) != b {
            voxels.set(p, b);
        }
    }
    if let Ok((mut text, mut vis)) = caption.single_mut() {
        if text.0 != cap {
            text.0 = cap.to_string();
        }
        *vis = if cap.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    }
    // this frame goes in the video, unless it's the world catching up
    let quiet = demo.steps[at].quiet;
    let n = demo.shot;
    if quiet {
        if done {
            demo.at += 1;
            demo.since = 0.0;
            demo.frames = 0;
        } else {
            demo.since += dt;
            demo.frames += 1;
        }
        return;
    }
    demo.shot += 1;
    let still_path = still.map(|name| {
        demo.stills += 1;
        demo.dir.join(format!("{:02}-{name}.png", demo.stills))
    });
    let rec = demo.rec.clone();
    commands.spawn(crate::render::screenshot(off.as_deref())).observe(move |shot: On<ScreenshotCaptured>| {
        rec.lock().unwrap().frame(n, &shot.image, still_path.clone());
    });
    if n % 60 == 0 {
        let secs = demo.wall.elapsed().as_secs_f32();
        info!("Demo: frame {n}, step {} ({cap}), {:.2} s a frame", at + 1, if n > 0 { secs / n as f32 } else { 0.0 });
    }
    if done {
        demo.at += 1;
        demo.since = 0.0;
        demo.frames = 0;
    } else {
        demo.since += dt;
        demo.frames += 1;
    }
}

// ---------- helpers the steps use ----------

fn angle_to(from: f32, to: f32) -> f32 {
    (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Turns the view smoothly toward a point, through the look control.
fn aim(x: &mut Ctx, at: Vec3, rate: f32) -> f32 {
    let d = at - x.me.eye();
    let yaw = (-d.x).atan2(-d.z);
    let pitch = (d.y / d.length().max(0.01)).asin();
    let dy = angle_to(x.me.yaw, yaw);
    let dp = pitch - x.me.pitch;
    let k = (x.dt * rate).min(1.0);
    x.c.look.x = -dy * k;
    x.c.look.y = -dp * k;
    dy.abs() + dp.abs()
}

/// Turns toward a spot on the ground and walks there, hopping up steps.
fn walk_to(x: &mut Ctx, to: Vec2, pitch: f32, sprint: bool) -> bool {
    let d = to - Vec2::new(x.me.pos.x, x.me.pos.z);
    if d.length() < 1.2 {
        return true;
    }
    let yaw = (-d.x).atan2(-d.y);
    let dy = angle_to(x.me.yaw, yaw);
    let k = (x.dt * 4.0).min(1.0);
    x.c.look.x = -dy * k;
    x.c.look.y = -(pitch - x.me.pitch) * k;
    if dy.abs() < 0.7 {
        x.c.mv.y = 1.0;
        if sprint && !x.me.sprint && x.frame > 3 {
            x.c.sprint_pressed = true;
        }
    }
    let flat = Vec2::new(x.me.vel.x, x.me.vel.z).length();
    if x.c.mv.y > 0.0 && flat < 1.5 && x.frame > 8 {
        x.mem.stuck += x.dt;
    } else {
        x.mem.stuck = 0.0;
    }
    x.c.jump = x.mem.stuck > 0.12;
    false
}

/// The nearest free mossback.
fn nearest_free(x: &Ctx) -> Option<(u64, Vec3)> {
    x.herd.bodies.values().filter(|b| b.rideable && b.rider.is_none()).map(|b| (b.id, b.pos)).min_by(|a, b| a.1.distance(x.me.pos).total_cmp(&b.1.distance(x.me.pos)))
}

/// Gets on a mossback: walks over, looks at it and presses Interact.
fn mount(x: &mut Ctx) -> bool {
    if x.me.riding.is_some() {
        return true;
    }
    let Some((id, pos)) = nearest_free(x) else { return false };
    x.mem.mount = Some(id);
    let far = Vec2::new(pos.x - x.me.pos.x, pos.z - x.me.pos.z).length();
    if far > 2.6 {
        walk_to(x, Vec2::new(pos.x, pos.z), -0.25, false);
        return false;
    }
    let off = aim(x, pos + Vec3::Y * 0.9, 8.0);
    if off < 0.25 && x.me.aim_body == Some(id) {
        x.c.interact = true;
    }
    false
}

/// Rides along, steering gently; gets back on if thrown.
fn ride(x: &mut Ctx, turn: f32) {
    if x.me.riding.is_none() {
        mount(x);
        return;
    }
    x.c.mv.y = 1.0;
    x.c.look.x = turn * x.dt;
    // look down a little so the Mossback under you is in the picture
    x.c.look.y = -(-0.3 - x.me.pitch) * (x.dt * 3.0).min(1.0);
}

/// Moves the menu's selection down to an item, one press at a time.
fn menu_to(x: &mut Ctx, label: &str) -> bool {
    let (_, items) = ui::menu_items(x.focus, x.lib, x.scripts, x.settings, x.info);
    let Some(cur) = items.get(x.focus.sel) else { return false };
    if cur.label.contains(label) {
        return true;
    }
    if x.frame % 7 == 3 {
        x.c.down = true;
    }
    false
}

fn slider(x: &Ctx, label: &str) -> Option<(f64, f64)> {
    let (_, items) = ui::menu_items(x.focus, x.lib, x.scripts, x.settings, x.info);
    items.iter().find(|i| i.label.contains(label)).and_then(|i| match i.kind {
        Kind::Slider { value, max, .. } => Some((value, max)),
        _ => None,
    })
}

/// What an editor would save: the remix's main.luau, changed.
fn edit_remix(x: &mut Ctx) -> bool {
    let Some(id) = x.mem.remix.clone() else { return false };
    let Some(dir) = x.lib.list.get(&id).and_then(|c| c.dir.clone()) else { return false };
    let path = dir.join("main.luau");
    let Ok(code) = std::fs::read_to_string(&path) else { return false };
    let code = code
        .replace("color = \"#6fa64a\"", "color = \"#ff7ab8\"")
        .replace("{ \"Hrrmf!\", \"Mmmf.\", \"Off you get!\", \"Blrrp.\" }", "{ \"Wheee!\", \"Up you go!\", \"Fly, friend!\" }")
        .replace("world.random() < 0.5", "world.random() < 0.9")
        .replace("self.patience = world.random(2, 6)", "self.patience = world.random(1, 3)");
    std::fs::write(&path, code).is_ok()
}

// ---------- the play-through ----------

fn script() -> Vec<Step> {
    let green = Vec3::new(world::GREEN.x + 0.5, world::GREEN_Y as f32 + 1.0, world::GREEN.z + 0.5);
    let paddock = world::paddock();
    vec![
        step("Potluck: a test build of M0 and M1", 3.5, |x| {
            if x.frame == 45 {
                x.still = Some("title".into());
            }
            if x.t > 3.2 {
                x.c.accept = true;
            }
            false
        }),
        step("Walk down the hill to the Green", 16.0, move |x| {
            if x.frame == 70 {
                x.still = Some("the-green".into());
            }
            // in through a gap in the ring of hay, not into a bale
            if !x.mem.in_gap {
                x.mem.in_gap = walk_to(x, Vec2::new(paddock.x - 9.0, paddock.z + 1.5), -0.06, true);
                return false;
            }
            walk_to(x, Vec2::new(paddock.x - 3.5, paddock.z + 1.5), -0.06, true)
        }),
        step("Mossbacks live in the paddock", 3.0, move |x| {
            if x.frame == 60 {
                x.still = Some("paddock".into());
            }
            let at = nearest_free(x).map(|(_, p)| p + Vec3::Y * 0.7).unwrap_or(paddock);
            aim(x, at, 2.5);
            false
        }),
        step("Climb on with Interact", 10.0, |x| {
            x.me.view = crate::player::View::Back;
            mount(x)
        }),
        step("Ride it: a Mossback is a creation written in Luau", 7.0, |x| {
            if x.frame == 120 {
                x.still = Some("riding".into());
            }
            ride(x, if x.t < 3.5 { 0.25 } else { -0.3 });
            false
        }),
        step("Look inside: anyone can read the code that runs it", 6.0, |x| {
            if x.frame == 0 {
                if x.me.riding.is_some() {
                    x.c.look_inside = true;
                } else if let Some(b) = x.herd.bodies.values().next() {
                    x.focus.go(Screen::Inside(b.creation.clone()));
                }
            }
            if x.frame == 75 {
                x.still = Some("look-inside".into());
            }
            if x.frame > 100 && x.frame % 12 == 0 {
                x.c.hotbar_step = 1;
            }
            false
        }),
        step("Remix it: make your own copy to change", 4.0, |x| {
            if let Screen::Inside(id) = &x.focus.screen {
                if id != "mossback" {
                    x.mem.remix = Some(id.clone());
                }
            }
            // once the copy is made its menu has no Remix, so stop looking
            if x.frame < 40 && x.mem.remix.is_none() {
                if menu_to(x, "Remix") && x.frame > 20 {
                    x.c.accept = true;
                }
            }
            if x.frame == 100 {
                x.still = Some("remix".into());
            }
            false
        }),
        step("Change it in any editor: the world reloads it as you save", 6.0, |x| {
            if x.frame == 20 {
                edit_remix(x);
            }
            if x.frame == 30 {
                x.focus.scroll = 0;
            }
            if x.frame == 150 {
                x.still = Some("hot-reload".into());
            }
            false
        }),
        step("Tweak: turn Buck force all the way up", 7.0, |x| {
            if x.frame == 0 {
                x.focus.sel = 0;
            }
            if !matches!(x.focus.screen, Screen::Tweak(_)) {
                if menu_to(x, "Tweak") && x.frame % 7 == 0 {
                    x.c.accept = true;
                }
                return false;
            }
            if let Some((v, max)) = slider(x, "Buck") {
                if menu_to(x, "Buck") {
                    if v < max {
                        if x.frame % 3 == 0 {
                            x.c.right = true;
                        }
                    } else if x.t > 5.0 {
                        x.still = if x.mem.placed == 0 { Some("tweak".into()) } else { None };
                        x.mem.placed = 1;
                    }
                }
            }
            false
        }),
        step("", 1.2, |x| {
            if menu_to(x, "Done") && x.frame % 7 == 0 {
                x.c.accept = true;
            }
            x.mem.placed = 0;
            x.focus.screen == Screen::Playing
        }),
        step("Pink moss, and it bucks hard now. Hold on...", 16.0, |x| {
            let thrown = x.mem.placed == 1;
            if x.me.riding.is_some() && !thrown {
                ride(x, 0.2);
            } else if !thrown && x.mem.mount.is_some() && x.t > 1.0 && x.me.riding.is_none() && x.me.vel.y.abs() > 3.0 {
                // off we go
                x.mem.placed = 1;
                x.mem.from = x.t;
            } else if !thrown {
                mount(x);
            }
            if thrown && x.t - x.mem.from > 0.5 && x.t - x.mem.from < 0.55 {
                x.still = Some("thrown".into());
            }
            thrown && x.me.on_ground && x.t - x.mem.from > 2.0
        }),
        step("Build: every block is yours to place", 11.0, |x| {
            x.me.view = crate::player::View::First;
            if x.frame == 0 {
                x.mem.placed = 0;
                x.mem.built = 0;
                x.mem.from = -1.0;
                // a few steps away from the nearest creature, so the blocks go on open ground
                let me = Vec2::new(x.me.pos.x, x.me.pos.z);
                let ahead = Vec2::new(-x.me.yaw.sin(), -x.me.yaw.cos());
                let away = x.herd.bodies.values().map(|b| me - Vec2::new(b.pos.x, b.pos.z)).min_by(|a, b| a.length().total_cmp(&b.length()));
                let away = away.filter(|d| d.length() < 8.0).map(|d| d.normalize_or(ahead)).unwrap_or(ahead);
                x.mem.spot = me + away * 4.0;
            }
            if x.mem.from < 0.0 {
                let spot = x.mem.spot;
                if walk_to(x, spot, -0.5, false) || x.t > 3.0 {
                    x.mem.from = x.t;
                }
                return false;
            }
            x.mem.built += 1;
            let f = x.mem.built;
            let k = (x.dt * 5.0).min(1.0);
            x.c.look.y = -((-0.75 + x.mem.placed as f32 * 0.09) - x.me.pitch) * k;
            x.c.hotbar_slot = Some(match x.mem.placed {
                0..=3 => 1,
                4 => 4,
                _ => 3,
            });
            if f > 20 && f % 14 == 0 && x.mem.placed < 7 {
                x.c.place_pressed = true;
                x.mem.placed += 1;
            }
            if f > 20 && f <= 125 {
                x.c.look.x = 0.35 * x.dt * if x.mem.placed > 4 { -1.0 } else { 1.0 };
            }
            if f > 125 {
                // step back to take in what's built
                x.c.look.y = -(-0.32 - x.me.pitch) * k;
                if f < 160 {
                    x.c.mv.y = -1.0;
                }
            }
            if f == 200 {
                x.still = Some("building".into());
            }
            false
        }),
        step("Evening on the Green: the lanterns come on", 11.0, move |x| {
            if x.frame == 0 {
                x.mem.from = x.clock.time;
                x.clock.running = false;
                x.me.flying = true;
            }
            x.c.jump = x.t < 1.6;
            aim(x, green + Vec3::Y * 2.0, 2.0);
            let f = (x.t / 9.0).min(1.0);
            let f = f * f * (3.0 - 2.0 * f);
            x.clock.time = x.mem.from + (0.83 - x.mem.from) * f;
            if x.frame == 300 {
                x.still = Some("night".into());
            }
            false
        }),
        step("Potluck: everything here is made by someone you know", 3.0, |x| {
            x.c.look.x = 0.05 * x.dt;
            false
        }),
    ]
}

// ---------- the walk cast ----------

/// `--demo=DIR --walkcast --play`: a short film of a player and a villager
/// walking, then running, side on, along a boardwalk laid for them on the
/// grass south of the Green.
fn cast_script() -> Vec<Step> {
    vec![
        step("Walking", 6.0, |_| false),
        step("Running", 5.0, |_| false),
        step("Walking again", 3.0, |_| false),
    ]
}

/// Where the cast starts, west to east, and how far they go in the film.
const CAST_FROM: f32 = world::GREEN.x - 14.0;
const CAST_FAR: f32 = 32.0;
/// The player's line, and how far behind it and behind the player the
/// villager walks.
const CAST_LANE: f32 = world::GREEN.z + 15.0;
const VILLAGER_ASIDE: Vec2 = Vec2::new(-1.6, -1.3);
/// Where the camera keeps, from the player: between the two, a few blocks off.
const CAMERA_ASIDE: Vec2 = Vec2::new(-0.8, 3.0);

#[derive(Resource, Default)]
struct Cast {
    person: Option<Entity>,
    /// The villager that has come out, and when it was first seen.
    seen: Option<(u64, f32)>,
    /// The one filmed, and when it took its place.
    villager: Option<(u64, f32)>,
    x: f32,
}

impl Cast {
    /// Whether filming can start: the villager has stood in its place long
    /// enough to be drawn there (or none has come, and none will).
    fn ready(&self, now: f32) -> bool {
        self.villager.map_or(now > 30.0, |(_, since)| now - since > 0.5)
    }
}

/// A flat plank floor along the cast's way with nothing over it, so no grass,
/// step or hay hides their feet. Only in the film's own world.
fn lay_boardwalk(voxels: &mut Voxels) {
    let lane = CAST_LANE.floor() as i32;
    for x in (CAST_FROM - 9.0) as i32..=(CAST_FROM + CAST_FAR + 9.0) as i32 {
        for z in lane - 3..=lane + 4 {
            voxels.set(IVec3::new(x, world::GREEN_Y, z), blocks::PLANKS);
            for y in world::GREEN_Y + 1..=world::GREEN_Y + 6 {
                voxels.set(IVec3::new(x, y, z), blocks::AIR);
            }
        }
    }
}

fn cast_drive(
    mut commands: Commands,
    demo: Res<Demo>,
    time: Res<Time>,
    mut cast: ResMut<Cast>,
    mut herd: ResMut<Herd>,
    mut me: ResMut<Me>,
    mut people: Query<&mut Transform, With<crate::creatures::Person>>,
    mut voxels: ResMut<Voxels>,
) {
    let now = time.elapsed_secs();
    // they take their places before the film starts, once the world is open
    if now < 1.0 || demo.at >= demo.steps.len() {
        return;
    }
    let y = (world::GREEN_Y + 1) as f32;
    let east = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    if cast.person.is_none() {
        lay_boardwalk(&mut voxels);
        cast.x = CAST_FROM;
        let at = Vec3::new(cast.x, y, CAST_LANE);
        cast.person = Some(commands.spawn((Transform::from_translation(at).with_rotation(east), Visibility::default(), crate::creatures::Person::new(&crate::skins::LOOKS[0]), crate::held::Holds(0), crate::worn::Wears::default())).id());
    }
    // the Green's villagers come out a moment after the world opens, and one
    // moved before its creation has greeted it is taken for a stray and
    // removed, so it stands a second first
    if cast.villager.is_none_or(|(id, _)| !herd.bodies.contains_key(&id)) {
        cast.villager = None;
        let out = herd.bodies.values().filter(|b| b.kind == "Carpenter").map(|b| b.id).max();
        if out != cast.seen.map(|s| s.0) {
            cast.seen = out.map(|id| (id, now));
        }
        if let Some((id, since)) = cast.seen {
            if now - since > 1.0 {
                cast.villager = Some((id, now));
            }
        }
    }
    if demo.started {
        let speed = if demo.at == 1 { 4.0 } else { 1.3 };
        cast.x += speed * time.delta_secs();
    }
    let at = Vec3::new(cast.x, y, CAST_LANE);
    if let Some(mut t) = cast.person.and_then(|e| people.get_mut(e).ok()) {
        t.translation = at;
    }
    if let Some(b) = cast.villager.and_then(|(id, _)| herd.bodies.get_mut(&id)) {
        b.pos = at + Vec3::new(VILLAGER_ASIDE.x, 0.0, VILLAGER_ASIDE.y);
        b.vel = Vec3::ZERO;
        b.goal = None;
        b.wander = false;
        b.yaw = -std::f32::consts::FRAC_PI_2;
    }
    // the camera keeps level with them, at about a player's own height
    me.pos = at + Vec3::new(CAMERA_ASIDE.x, 0.0, CAMERA_ASIDE.y);
    me.vel = Vec3::ZERO;
    me.yaw = 0.0;
    me.pitch = -0.2;
}

// ---------- the film ----------

/// `--demo=DIR --film=NAME.mp4:PLAN.json`: one clip from a plan, a camera path
/// and a list of things that happen, for filming the game rather than
/// testing it. The plan is JSON:
///
/// ```json
/// { "secs": 20, "hud": false, "hand": false,
///   "cam": [{ "t": 0, "at": [186, -3, 293], "yaw": -8, "pitch": -7 }, ...],
///   "clock": [{ "t": 0, "v": 0.68 }, { "t": 20, "v": 0.75 }],
///   "events": [{ "t": 0, "cmd": "/weather rain" }, { "t": 1, "put": [x, y, z, "Planks"] },
///              { "t": 2, "fill": [x0, y0, z0, x1, y1, z1, "Stone"] }, { "t": 3, "hold": "Torch" },
///              { "t": 4, "press": "place" }, { "t": 5, "screen": "backpack" }, { "t": 6, "answer": 0 }] }
/// ```
///
/// A camera height of 0 or less is that far above the ground there (as
/// `--shot`'s `--at`). The camera glides along the path on smooth curves.
fn film_script(plan: &str) -> Vec<Step> {
    let json: serde_json::Value = std::fs::read_to_string(plan).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| panic!("film: can't read the plan {plan}"));
    let secs = json["secs"].as_f64().unwrap_or(10.0) as f32;
    // with an origin [x, z], every place in the plan is an offset from the ground there
    let origin: Option<(i32, i32)> = json["origin"].as_array().map(|o| (o[0].as_f64().unwrap_or(0.0) as i32, o[1].as_f64().unwrap_or(0.0) as i32));
    let num = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
    // time, eye (y of 0 or less: that far above the ground), yaw, pitch
    let mut cam: Vec<(f32, Vec3, f32, f32)> = Vec::new();
    let mut rel = false;
    for k in json["cam"].as_array().cloned().unwrap_or_default() {
        let at: Vec<f32> = k["at"].as_array().map(|v| v.iter().map(|n| n.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_default();
        let at = Vec3::new(*at.first().unwrap_or(&0.0), *at.get(1).unwrap_or(&0.0), *at.get(2).unwrap_or(&0.0));
        rel = at.y <= 0.0 && !k["abs"].as_bool().unwrap_or(false);
        // yaw runs the short way round from key to key
        let prev = cam.last().map_or(0.0, |c| c.2);
        let yaw = k["yaw"].as_f64().unwrap_or(0.0) as f32;
        let yaw = if cam.is_empty() { yaw.to_radians() } else { prev + angle_to(prev, yaw.to_radians()) };
        cam.push((num(&k, "t"), at, yaw, num(&k, "pitch").to_radians()));
    }
    let clock: Vec<(f32, f32)> = json["clock"].as_array().map(|a| a.iter().map(|k| (num(k, "t"), num(k, "v"))).collect()).unwrap_or_default();
    let events: Vec<serde_json::Value> = json["events"].as_array().cloned().unwrap_or_default();
    let scan: Vec<String> = json["scan"].as_array().map(|a| a.iter().filter_map(|n| n.as_str()).map(String::from).collect()).unwrap_or_default();
    // "orbit": {radius, height, deg_per_s, start}: circle whoever else is in the world
    let orbit = json["orbit"].as_object().map(|o| { let g = |k: &str, d: f64| o.get(k).and_then(|v| v.as_f64()).unwrap_or(d) as f32; (g("radius", 6.0), g("height", 2.0), g("deg_per_s", 6.0), g("start", 0.0)) });
    // "dump": [x, z, y0, y1] logs the names of the blocks in that column, now and then
    let dump_row: Option<(i32, i32, i32)> = json["row"].as_array().map(|a| { let n = |i: usize| a[i].as_f64().unwrap_or(0.0) as i32; (n(0), n(1), n(2)) });
    let dump: Option<(i32, i32, i32, i32)> = json["dump"].as_array().map(|a| { let n = |i: usize| a[i].as_f64().unwrap_or(0.0) as i32; (n(0), n(1), n(2), n(3)) });
    // "cast": [{look, lane, start, walk, run, hold}], "run_at": seconds: people who walk, then run, along a boardwalk south of the Green
    if let Some(list) = json["cast"].as_array() {
        let g = |w: &serde_json::Value, k: &str, d: f64| w[k].as_f64().unwrap_or(d) as f32;
        let walkers = list.iter().map(|w| Walker { look: w["look"].as_str().unwrap_or("rambler").to_string(), lane: g(w, "lane", 0.0), start: g(w, "start", CAST_FROM as f64), walk: g(w, "walk", 1.3), run: g(w, "run", 4.0), hold: w["hold"].as_str().unwrap_or("").to_string() }).collect();
        *CAST.lock().unwrap() = Some(FilmCast { walkers, run_at: json["run_at"].as_f64().unwrap_or(1.0e9) as f32 });
        *FILM_T.lock().unwrap() = None;
    }
    let god = json["god"].as_bool().unwrap_or(false);
    let warm_secs = json["warm"].as_f64().unwrap_or(8.0) as f32;
    let mut next = 0usize;
    let mut ground = 0i32;
    // "free": true: after warming up the camera is let go, and the player
    // walks, falls and swims as in play
    let free = json["free"].as_bool().unwrap_or(false);
    // "drive" events that still hold: (until when, what)
    let mut held: Vec<(f32, serde_json::Value)> = Vec::new();
    let mut placed_at = -1.0f32;
    let mut said = -1.0f32;
    // the ground height under a free camera, followed slowly so treetops don't bob it
    let mut smooth: Option<f32> = None;
    let first = cam.first().cloned();
    let before: Vec<String> = events.iter().filter(|e| num(e, "t") < 0.0).filter_map(|e| e["cmd"].as_str().map(String::from)).collect();
    let mut warm = step("", 120.0, {
        let began = std::time::Instant::now();
        move |x| {
            if x.frame == 0 {
                for c in &before {
                    x.acts.0.push(ui::Act::Say(c.clone()));
                }
            }
            if let Some((_, at, yaw, pitch)) = first {
                let (at, y) = match origin {
                    Some((ox, oz)) => (at + Vec3::new(ox as f32, 0.0, oz as f32), x.voxels.top(ox, oz) as f32 + 1.0 + at.y),
                    None if rel => (at, x.voxels.top(at.x.floor() as i32, at.z.floor() as i32) as f32 + 1.0 - at.y),
                    None => (at, at.y),
                };
                x.me.pos = Vec3::new(at.x, y - crate::player::EYE, at.z);
                x.me.vel = Vec3::ZERO;
                x.me.yaw = yaw;
                x.me.pitch = pitch;
                x.me.flying = true;
            }
            // chunks come in on other threads, in real time: wait for them to settle
            x.t > 6.0 && began.elapsed().as_secs_f32() > warm_secs && x.voxels.dirty.is_empty()
        }
    });
    warm.quiet = true;
    vec![warm, step("", secs, move |x| {
        if x.frame == 0 {
            next = events.iter().position(|e| num(e, "t") >= 0.0).unwrap_or(events.len());
            x.me.flying = !free;
            if let Some((ox, oz)) = origin {
                ground = x.voxels.top(ox, oz) + 1;
            }
        }
        let t = x.t;
        *FILM_T.lock().unwrap() = Some(t);
        if god {
            x.me.health = 20.0;
            x.me.hurt = 0.0;
            // soaks a boss's single big hit before it can empty the hearts
            x.me.absorb = 1.0e6;
            x.me.absorb_left = 1.0e6;
        }
        if let (Some((r, h, rate, start)), Some(c)) = (orbit, *CROWD.lock().unwrap()) {
            let a = (start + rate * t).to_radians();
            let eye = c + Vec3::new(r * a.sin(), h + 0.8, r * a.cos());
            let d = (c + Vec3::Y * 1.0) - eye;
            x.me.pos = eye - Vec3::Y * crate::player::EYE;
            x.me.vel = Vec3::ZERO;
            x.me.yaw = (-d.x).atan2(-d.z);
            x.me.pitch = (d.y / d.length().max(0.01)).asin();
            x.me.flying = true;
        } else if !cam.is_empty() && !free {
            let i = cam.iter().rposition(|k| k.0 <= t).unwrap_or(0);
            let j = (i + 1).min(cam.len() - 1);
            let dt = (cam[j].0 - cam[i].0).max(0.001);
            let u = if j > i { ((t - cam[i].0) / dt).clamp(0.0, 1.0) } else { 1.0 };
            // a slope at each key from its neighbours, so the path never stops and starts there
            let slope = |k: usize| -> Vec4 {
                if k == 0 || k + 1 >= cam.len() {
                    return Vec4::ZERO;
                }
                let d = |a: usize, b: usize| Vec4::new(cam[b].1.x - cam[a].1.x, cam[b].1.y - cam[a].1.y, cam[b].1.z - cam[a].1.z, cam[b].2 - cam[a].2);
                d(k - 1, k + 1) / (cam[k + 1].0 - cam[k - 1].0).max(0.001)
            };
            let pitch_slope = |k: usize| -> f32 {
                if k == 0 || k + 1 >= cam.len() {
                    return 0.0;
                }
                (cam[k + 1].3 - cam[k - 1].3) / (cam[k + 1].0 - cam[k - 1].0).max(0.001)
            };
            let (u2, u3) = (u * u, u * u * u);
            let (h00, h10, h01, h11) = (2.0 * u3 - 3.0 * u2 + 1.0, u3 - 2.0 * u2 + u, -2.0 * u3 + 3.0 * u2, u3 - u2);
            let (m0, m1) = (slope(i), slope(j));
            let p0 = Vec4::new(cam[i].1.x, cam[i].1.y, cam[i].1.z, cam[i].2);
            let p1 = Vec4::new(cam[j].1.x, cam[j].1.y, cam[j].1.z, cam[j].2);
            let v = p0 * h00 + m0 * (h10 * dt) + p1 * h01 + m1 * (h11 * dt);
            let pitch = cam[i].3 * h00 + pitch_slope(i) * (h10 * dt) + cam[j].3 * h01 + pitch_slope(j) * (h11 * dt);
            let (vx, vz, y) = match origin {
                Some((ox, oz)) => (v.x + ox as f32, v.z + oz as f32, ground as f32 + v.y),
                None if rel => {
                    // the highest ground within a few blocks, then eased toward over a couple of seconds
                    let (cx, cz) = (v.x.floor() as i32, v.z.floor() as i32);
                    let mut top = i32::MIN;
                    for dx in (-8..=8).step_by(4) {
                        for dz in (-8..=8).step_by(4) {
                            top = top.max(x.voxels.top(cx + dx, cz + dz));
                        }
                    }
                    let target = top as f32 + 1.0;
                    let g = smooth.get_or_insert(target);
                    *g += (target - *g) * (1.0 - (-x.dt * 0.6).exp());
                    (v.x, v.z, *g - v.y)
                }
                None => (v.x, v.z, v.y),
            };
            // the camera is an eye: the player stands an eye's height below it
            x.me.pos = Vec3::new(vx, y - crate::player::EYE, vz);
            x.me.vel = Vec3::ZERO;
            x.me.yaw = v.w;
            x.me.pitch = pitch;
            x.me.flying = true;
            if x.frame % 90 == 0 {
                info!("Film: {:.1} s, the player is at {:.1}", x.t, x.me.pos);
            }
            if let (Some((y, z, x0)), true) = (dump_row, x.frame % 150 == 0) {
                let row: Vec<String> = (x0..x0 + 12).map(|px| format!("{px}:{}", crate::blocks::block(x.voxels.at(IVec3::new(px, y, z))).name)).collect();
                info!("Film: row y{y} z{z}: {}", row.join(" "));
                let zs: Vec<String> = (z - 6..z + 6).map(|pz| format!("{pz}:{}", crate::blocks::block(x.voxels.at(IVec3::new(178, y, pz))).name)).collect();
                info!("Film: z-line y{y} x178: {}", zs.join(" "));
            }
            if let (Some((dx, dz, y0, y1)), true) = (dump, x.frame % 150 == 0) {
                let col: Vec<String> = (y0..=y1).map(|y| format!("{y}:{}", crate::blocks::block(x.voxels.at(IVec3::new(dx, y, dz))).name)).collect();
                info!("Film: column {dx},{dz}: {}", col.join(" "));
            }
            if x.frame % 150 == 0 {
                let c = x.me.pos.floor().as_ivec3();
                for name in &scan {
                    let Some(id) = blocks::by_name(name) else {
                        info!("Film: no block called {name}");
                        continue;
                    };
                    let mut found = Vec::new();
                    for dx in -48..=48 {
                        for dz in -48..=48 {
                            for dy in -24..=24 {
                                let p = c + IVec3::new(dx, dy, dz);
                                if x.voxels.has(world::key_of(p.x, p.z)) && x.voxels.at(p) == id && found.len() < 5 {
                                    found.push(p);
                                }
                            }
                        }
                    }
                    info!("Film: {name} at {found:?}");
                }
            }
        }
        if let Some(&(_, only)) = clock.first().filter(|_| clock.len() == 1) {
            x.clock.time = only;
            x.clock.running = false;
        } else if clock.len() > 1 {
            let i = clock.iter().rposition(|k| k.0 <= t).unwrap_or(0);
            let j = (i + 1).min(clock.len() - 1);
            let u = if j > i { ((t - clock[i].0) / (clock[j].0 - clock[i].0).max(0.001)).clamp(0.0, 1.0) } else { 1.0 };
            x.clock.time = clock[i].1 + (clock[j].1 - clock[i].1) * u;
            x.clock.running = false;
        }
        while next < events.len() && num(&events[next], "t") <= t {
            let e = events[next].clone();
            next += 1;
            if let Some(c) = e["cmd"].as_str() {
                x.acts.0.push(ui::Act::Say(c.to_string()));
            }
            if let Some(a) = e["answer"].as_u64() {
                // answers the question or panel on the screen (a creation's boss ask, say)
                x.acts.0.push(ui::Act::Answer(Some(a as u32)));
            }
            let n = |v: &serde_json::Value, i: usize| v[i].as_f64().unwrap_or(0.0) as i32;
            let base = origin.map_or(IVec3::ZERO, |(ox, oz)| IVec3::new(ox, ground, oz));
            if let Some(b) = e["put"][3].as_str().and_then(blocks::by_name) {
                x.puts.push((base + IVec3::new(n(&e["put"], 0), n(&e["put"], 1), n(&e["put"], 2)), b));
            }
            if let Some(b) = e["fill"][6].as_str().and_then(blocks::by_name) {
                let (a, z) = (base + IVec3::new(n(&e["fill"], 0), n(&e["fill"], 1), n(&e["fill"], 2)), base + IVec3::new(n(&e["fill"], 3), n(&e["fill"], 4), n(&e["fill"], 5)));
                for px in a.x.min(z.x)..=a.x.max(z.x) {
                    for py in a.y.min(z.y)..=a.y.max(z.y) {
                        for pz in a.z.min(z.z)..=a.z.max(z.z) {
                            x.puts.push((IVec3::new(px, py, pz), b));
                        }
                    }
                }
            }
            if let Some(h) = e["hold"].as_str() {
                x.me.slot = 0;
                x.me.pockets.0[0] = crate::items::Slot { thing: crate::items::by_name(h).unwrap_or(0), count: 1 };
            }
            if let Some(g) = e["give"].as_array() {
                let slot = g.get(2).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                match g[0].as_str().and_then(crate::items::by_name) {
                    Some(t) => x.me.pockets.0[slot] = crate::items::Slot { thing: t, count: g.get(1).and_then(|v| v.as_u64()).unwrap_or(1) as _ },
                    None => info!("Film: no thing called {}", g[0]),
                }
            }
            if e["drive"].is_object() {
                let d = e["drive"].clone();
                held.push((t + d["for"].as_f64().unwrap_or(0.1) as f32, d));
            }
            if let Some(n) = e["sel"].as_u64() {
                x.focus.sel = n as usize;
            }
            if let Some(v) = e["aim"].as_array() {
                let g = |i: usize| v[i].as_f64().unwrap_or(0.0) as f32;
                let d = Vec3::new(g(0), g(1), g(2)) - x.me.eye();
                x.me.yaw = (-d.x).atan2(-d.z);
                x.me.pitch = (d.y / d.length().max(0.01)).asin();
            }
            if let Some(w) = e["type"].as_str() {
                x.c.typed.push_str(w);
            }
            if e["name"].is_string() || e["spawn"].is_object() || e["hw"].is_object() {
                x.extra.push(e.clone());
            }
            if let Some(s) = e["slot"].as_u64() {
                x.c.hotbar_slot = Some(s as usize);
            }
            if let Some(pr) = e["press"].as_str() {
                info!("Film: {pr} at {:.1}: aiming at {:?}", x.t, x.me.target.map(|h| (h.block, crate::blocks::block(h.id).name)));
            }
            match e["press"].as_str() {
                Some("place") => x.c.place_pressed = true,
                Some("attack") => {
                    x.c.break_pressed = true;
                    x.c.break_held = true;
                }
                Some("interact") => x.c.interact = true,
                Some("drop") => x.c.drop = true,
                Some("hitboxes") => x.acts.0.push(ui::Act::HitBoxes),
                Some("accept") => x.c.accept = true,
                Some("back") => x.c.back = true,
                Some("up") => x.c.up = true,
                Some("down") => x.c.down = true,
                Some("left") => x.c.left = true,
                Some("right") => x.c.right = true,
                Some("inside") => x.c.look_inside = true,
                _ => {}
            }
            if let Some(sc) = e["screen"].as_str() {
                let (sc, arg) = sc.split_once(':').unwrap_or((sc, ""));
                x.focus.go(match sc {
                    "inside" => Screen::Inside(arg.to_string()),
                    "tweak" => Screen::Tweak(arg.to_string()),
                    "market" => Screen::Link,
                    "pause" => Screen::Pause,
                    "worlds" => Screen::Worlds(false),
                    "friends" => Screen::Friends,
                    "map" => Screen::Map,
                    "settings" => Screen::Settings,
                    "creations" => Screen::Library,
                    "blocks" => Screen::Blocks,
                    "backpack" => Screen::Backpack,
                    "goals" => Screen::Goals,
                    "maker" => Screen::Maker,
                    "look" => Screen::Look,
                    "birthday" => Screen::Age(Box::new(ui::Act::Resume)),
                    // the backpack as the key opens it, with its crafting grid
                    "bag" => {
                        x.acts.0.push(ui::Act::OpenBlocks);
                        Screen::Playing
                    }
                    // a table's 3x3 grid, as using the table opens it
                    "table" => {
                        x.acts.0.push(ui::Act::OpenTable);
                        Screen::Playing
                    }
                    "keys" => {
                        x.acts.0.push(ui::Act::OpenKeys);
                        Screen::Settings
                    }
                    _ => Screen::Playing,
                });
            }
        }
        held.retain(|h| h.0 > t);
        for (_, d) in &held {
            if d["break"].as_bool().unwrap_or(false) {
                x.c.break_held = true;
            }
            if let Some(mv) = d["mv"].as_array() {
                x.c.mv = Vec2::new(mv[0].as_f64().unwrap_or(0.0) as f32, mv[1].as_f64().unwrap_or(0.0) as f32);
            }
            if d["jump"].as_bool().unwrap_or(false) {
                x.c.jump = true;
            }
            if d["sprint"].as_bool().unwrap_or(false) {
                x.c.sprint = true;
                if !x.me.sprint {
                    x.c.sprint_pressed = true;
                }
            }
            if d["crouch"].as_bool().unwrap_or(false) {
                x.c.crouch = true;
            }
            // attack again and again, this many seconds apart
            if let Some(every) = d["attack_every"].as_f64() {
                if t - said >= every as f32 {
                    said = t;
                    x.c.break_pressed = true;
                    x.c.break_held = true;
                }
            }
            if let Some(every) = d["place_every"].as_f64() {
                if t - placed_at >= every as f32 {
                    placed_at = t;
                    x.c.place_pressed = true;
                }
            }
            // a creation's button held (a key's name, "V")
            if let Some(k) = d["key"].as_str() {
                x.c.held.push(format!("key:{k}"));
            }
            // getting tired: hunger wears down fast
            if let Some(e) = d["tire"].as_f64() {
                x.me.effort += e as f32 * x.dt;
            }
            // a block put back whenever it's gone
            if let Some(v) = d["refill"].as_array() {
                let n = |i: usize| v[i].as_f64().unwrap_or(0.0) as i32;
                let p = IVec3::new(n(0), n(1), n(2));
                if x.voxels.at(p) == blocks::AIR {
                    if let Some(b) = v[3].as_str().and_then(blocks::by_name) {
                        x.puts.push((p, b));
                    }
                }
            }
            // eyes on the nearest creature ("of": the nearest of that creation's)
            if let Some(dist) = d["watch"].as_f64() {
                let me = x.me.pos;
                let only = d["of"].as_str();
                if let Some(b) = x.herd.bodies.values().filter(|b| b.pos.distance(me) < dist as f32 && only.is_none_or(|c| b.creation == c)).min_by(|a, b| a.pos.distance(me).total_cmp(&b.pos.distance(me))) {
                    let (lo, hi) = b.hit_box();
                    let d = b.pos + Quat::from_rotation_y(b.yaw) * ((lo + hi) / 2.0) - x.me.eye();
                    x.me.yaw = (-d.x).atan2(-d.z);
                    x.me.pitch = (d.y / d.length().max(0.01)).asin();
                }
            }
        }
        if t.fract() < x.dt {
            info!("Film: {t:.0} s: at {:.1}, target {:?}, creature {:?}, hand {:?}, food {:?}", x.me.pos, x.me.target.map(|h| (h.block, blocks::block(h.id).name)), x.me.aim_body, crate::items::name(x.me.pockets.0[x.me.slot].thing), crate::vitals::food_of(x.me));
        }
        false
    })]
}
