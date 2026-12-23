//! Filming (This world, Stream and film): hiding everything drawn over the
//! world, and a free camera with a slow flight between two spots. The free
//! camera sees round corners, so it's for a player's own world, for anyone
//! watching a round, and for games that say so (`film = true` in `[game]`).

use bevy::prelude::*;

use crate::creations::Library;
use crate::crew::Crew;
use crate::record::Record;
use crate::input::Controls;
use crate::net::Net;
use crate::player::Me;
use crate::settings::Settings;
use crate::ui::{button, go, note, toggle, Act, Acts, Focus, Item, Screen, WorldInfo};

/// What the menus ask of this file (`Act::Film`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Open,
    /// Play on with nothing drawn over the world, until a menu opens.
    Hide,
    /// The free camera.
    Fly,
    /// The camera crew's page.
    Options,
    /// The camera crew on or off.
    Crew,
    /// Start or stop recording.
    Record,
    /// The next style, the next size, the HUD in or out of the film, stepping
    /// every frame or not, and the folder the videos are in.
    Style,
    Quality,
    Hud,
    Cinematic,
    Folder,
}

/// Blocks from the player the camera may go: past that the land may not be here.
const REACH: f32 = 64.0;
/// How fast it flies, in blocks a second, and which it starts at.
const SPEEDS: [f32; 6] = [0.5, 1.0, 2.0, 4.0, 8.0, 14.0];
const USUAL: usize = 3;
/// How quickly it gets going and stops, a second.
const EASE: f32 = 3.0;

/// Where the free camera is.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Eye {
    pub at: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Resource, Default)]
pub struct Film {
    /// Nothing is drawn over the world while playing.
    pub hidden: bool,
    speed: usize,
    vel: Vec3,
    /// A flight: where it starts, where it ends once that's set, and how far
    /// along it is.
    from: Option<Eye>,
    flight: Option<(Eye, Eye, f32)>,
    /// What to say at the foot of the screen, and for how much longer.
    pub(crate) says: (String, f32),
}

/// Whether the free camera may be used here, or why not.
pub fn may(info: &WorldInfo, watching: bool, lib: &Library) -> Result<(), &'static str> {
    let says_so = || lib.running.iter().any(|id| lib.is_minigame(id) && lib.list.get(id).is_some_and(|c| c.manifest.game.film));
    if !info.in_world {
        Err("There's no world to film yet.")
    } else if !info.joined || watching || says_so() {
        Ok(())
    } else {
        Err("The free camera is for your own worlds, for watching a round, and for games that allow it.")
    }
}

/// What the camera crew and the recorder are doing, for the menus.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Panel {
    pub crew: bool,
    /// Seconds recorded and frames that came late.
    pub recording: Option<(u32, u32)>,
    pub style: &'static str,
    pub quality: &'static str,
    pub keep_hud: bool,
    pub cinematic: bool,
}

/// Keeps `WorldInfo.film` up to date.
pub fn sync(crew: Res<Crew>, rec: Res<Record>, mut info: ResMut<WorldInfo>) {
    let now = Panel {
        crew: crew.on,
        recording: rec.progress().map(|(s, d)| (s as u32, d)),
        style: crew.style.name(),
        quality: rec.quality.name(),
        keep_hud: crew.keep_hud,
        cinematic: rec.cinematic,
    };
    if info.film != now {
        info.film = now;
    }
}

/// Opens a folder in the system's file manager.
fn open_folder(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(dir).spawn().map(|_| ()).map_err(|_| format!("The videos are in {}", dir.display()))
}

pub fn page(focus: &Focus, settings: &Settings, info: &WorldInfo) -> (String, Vec<Item>) {
    let mut v = vec![];
    match info.film.recording {
        Some((s, late)) => {
            v.push(button("Stop recording", Act::Film(Ask::Record)));
            v.push(note(format!("Recording {}:{:02}{}", s / 60, s % 60, if late > 0 { format!(", {late} frames came late") } else { String::new() })));
        }
        None => v.push(button("Record with a camera crew", Act::Film(Ask::Record))),
    }
    v.extend([
        go("Camera crew", Act::Film(Ask::Options), if info.film.crew { "On" } else { "" }),
        button("Free camera", Act::Film(Ask::Fly)),
        button("Hide everything but the world", Act::Film(Ask::Hide)),
        toggle("Streamer mode", "streamer", settings.streamer),
        note("Streamer mode keeps names, codes and private messages off your screen."),
        button("Back", Act::Back),
    ]);
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    ("Stream and film".into(), v)
}

/// The camera crew: a camera that follows like an operator, to watch or record.
pub fn crew_page(focus: &Focus, info: &WorldInfo) -> (String, Vec<Item>) {
    let f = &info.film;
    let mut v = vec![
        button(if f.crew { "Stop the camera crew" } else { "Watch with a camera crew" }, Act::Film(Ask::Crew)),
        go("Style", Act::Film(Ask::Style), f.style),
        go("Size of the video", Act::Film(Ask::Quality), f.quality),
        go("Keep the screen in the film", Act::Film(Ask::Hud), if f.keep_hud { "Yes" } else { "No" }),
        go("Step every frame", Act::Film(Ask::Cinematic), if f.cinematic { "On" } else { "Off" }),
        button("Open the videos folder", Act::Film(Ask::Folder)),
        note("Stepping every frame is slower but never drops one, and has no sound."),
        button("Back", Act::Back),
    ];
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    ("Camera crew".into(), v)
}

#[allow(clippy::too_many_arguments)]
pub fn acts(mut acts: ResMut<Acts>, mut focus: ResMut<Focus>, mut film: ResMut<Film>, mut me: ResMut<Me>, info: Res<WorldInfo>, net: Res<Net>, lib: Res<Library>, c: Res<Controls>, voxels: Res<crate::world::Voxels>, mut crew: ResMut<Crew>, mut rec: ResMut<Record>, mut settings: ResMut<Settings>, tracks: Option<Res<crate::music::Tracks>>) {
    if !acts.0.iter().any(|a| matches!(a, Act::Film(_))) {
        return;
    }
    let pad = c.pad;
    acts.0.retain(|a| {
        let Act::Film(ask) = a else { return true };
        focus.status.clear();
        match ask {
            Ask::Open => focus.go(Screen::Film),
            Ask::Options => focus.go(Screen::Crew),
            Ask::Crew => {
                if crew.on {
                    crew.stop();
                    film.hidden = false;
                } else if info.in_world {
                    crew.start();
                    film.says = ("The camera crew follows you. Any menu brings everything back".into(), 4.0);
                    focus.go(Screen::Playing);
                } else {
                    focus.status = "There's no world to film yet.".into();
                }
            }
            Ask::Style => crew.style = crew.style.next(),
            Ask::Quality => rec.quality = rec.quality.next(crate::record::handheld(&settings)),
            Ask::Hud => crew.keep_hud = !crew.keep_hud,
            Ask::Cinematic => {
                if info.joined {
                    focus.status = "Stepping every frame is for your own worlds: others can't wait.".into();
                } else {
                    rec.cinematic = !rec.cinematic;
                }
            }
            Ask::Folder => {
                if let Err(e) = open_folder(&crate::record::folder()) {
                    focus.status = e;
                }
            }
            Ask::Record if rec.on() => {
                rec.stop();
                if !rec.crew_before {
                    crew.stop();
                    film.hidden = false;
                }
                focus.status = "Finishing the file...".into();
            }
            Ask::Record => {
                if !info.in_world {
                    focus.status = "There's no world to film yet.".into();
                } else if settings.young {
                    focus.status = "Recording is off for younger players.".into();
                } else {
                    let credits = tracks.as_ref().map(|t| t.credits()).unwrap_or_default();
                    let fixed = rec.cinematic && !info.joined;
                    match rec.start(&settings, fixed, &credits) {
                        Ok(_) => {
                            rec.crew_before = crew.on;
                            if !crew.on {
                                crew.start();
                            }
                            // other players' names and codes stay off what's filmed
                            if !crate::streamer::names(&net).is_empty() {
                                settings.streamer = true;
                            }
                            film.hidden = !crew.keep_hud;
                            focus.go(Screen::Playing);
                        }
                        Err(why) => focus.status = why,
                    }
                }
            }
            Ask::Hide => {
                film.hidden = true;
                film.says = ("Any menu brings everything back".into(), 3.0);
                focus.go(Screen::Playing);
            }
            Ask::Fly => match may(&info, net.watching(), &lib) {
                Ok(()) => {
                    let hint = if pad {
                        "Sticks fly and look, A and the crouch button go up and down, LB and RB change speed, X sets a flight, B stops"
                    } else {
                        "Move and look to fly, Jump and Crouch go up and down, the wheel changes speed, Interact sets a flight, Esc stops"
                    };
                    *film = Film { speed: USUAL, says: (hint.into(), 7.0), ..default() };
                    // never from inside a block (seen from behind, or pressed to a wall)
                    let mut at = me.eye();
                    for _ in 0..8 {
                        if !crate::player::blocked(&voxels, at - Vec3::splat(0.2), Vec3::splat(0.4)) {
                            break;
                        }
                        at.y += 0.5;
                    }
                    me.film = Some(Eye { at, yaw: me.yaw, pitch: me.pitch });
                    focus.go(Screen::Shooting);
                }
                Err(why) => focus.status = why.into(),
            },
        }
        false
    });
}

/// Flies the free camera.
pub fn fly(mut c: ResMut<Controls>, time: Res<Time>, mut focus: ResMut<Focus>, mut film: ResMut<Film>, mut me: ResMut<Me>, info: Res<WorldInfo>, net: Res<Net>, lib: Res<Library>) {
    let film = &mut *film;
    let dt = time.delta_secs().min(0.1);
    film.says.1 = (film.says.1 - dt).max(0.0);
    if film.hidden && focus.screen != Screen::Playing {
        film.hidden = false;
    }
    if focus.screen != Screen::Shooting {
        if me.film.is_some() {
            me.film = None;
        }
        return;
    }
    let Some(eye) = me.film.filter(|_| may(&info, net.watching(), &lib).is_ok()) else {
        me.film = None;
        focus.go(Screen::Playing);
        return;
    };
    // on a keyboard Backspace is for typing: only Esc and the pad's B stop it
    if c.pause || (c.back && c.pad) {
        // the press was for this: it opens no menu after
        (c.pause, c.back) = (false, false);
        me.film = None;
        focus.go(Screen::Playing);
        return;
    }
    let home = me.eye();
    me.film = Some(film.step(eye, &c, home, dt));
}

impl Film {
    fn step(&mut self, mut eye: Eye, c: &Controls, home: Vec3, dt: f32) -> Eye {
        if c.hotbar_step != 0 {
            self.speed = (self.speed as i32 - c.hotbar_step.signum() * if c.pad { -1 } else { 1 }).clamp(0, SPEEDS.len() as i32 - 1) as usize;
            self.says = (format!("Speed {} of {}", self.speed + 1, SPEEDS.len()), 1.5);
        }
        let speed = SPEEDS[self.speed];
        if let Some((a, b, t)) = &mut self.flight {
            // any push of the controls takes the camera back
            if c.mv.length() < 0.3 && !c.interact {
                let long = (a.at.distance(b.at) / speed).max(4.0);
                *t = (*t + dt / long).min(1.0);
                let k = *t * *t * (3.0 - 2.0 * *t);
                let turn = (b.yaw - a.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                return Eye { at: a.at.lerp(b.at, k), yaw: a.yaw + turn * k, pitch: a.pitch + (b.pitch - a.pitch) * k };
            }
            self.flight = None;
            self.vel = Vec3::ZERO;
            return eye;
        }
        if c.interact {
            match self.from.take() {
                None => {
                    self.from = Some(eye);
                    self.says = ("The flight starts here. Go to where it ends and press again".into(), 4.0);
                }
                Some(from) => {
                    self.flight = Some((from, eye, 0.0));
                    self.says.1 = 0.0;
                    return from;
                }
            }
        }
        eye.yaw -= c.look.x;
        eye.pitch = (eye.pitch - c.look.y).clamp(-1.54, 1.54);
        let level = Quat::from_rotation_y(eye.yaw);
        let ahead = level * Vec3::new(c.mv.x, 0.0, -c.mv.y) + Vec3::Y * (c.jump as i32 - c.crouch as i32) as f32;
        self.vel = self.vel.lerp(ahead.clamp_length_max(1.0) * speed, 1.0 - (-EASE * dt).exp());
        eye.at = home + (eye.at + self.vel * dt - home).clamp_length_max(REACH);
        eye
    }
}

/// The line that says how, the one thing drawn while filming.
#[derive(Component)]
pub struct Says;

pub fn says(mut commands: Commands, fonts: Res<crate::ui::Fonts>, film: Res<Film>, focus: Res<Focus>, mut q: Query<(&mut Text, &mut Visibility), With<Says>>) {
    let show = film.says.1 > 0.0 && (film.hidden || focus.screen == Screen::Shooting);
    let Ok((mut text, mut vis)) = q.single_mut() else {
        if show {
            commands.spawn((
                Says,
                Text::new(film.says.0.clone()),
                TextFont { font: fonts.ui.clone().into(), font_size: FontSize::Px(16.0), ..default() },
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
                TextLayout::justify(Justify::Center),
                Node { position_type: PositionType::Absolute, left: percent(10), right: percent(10), bottom: px(28), ..default() },
                Pickable::IGNORE,
            ));
        }
        return;
    };
    vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    if show && text.0 != film.says.0 {
        text.0 = film.says.0.clone();
    }
}

/// How a root was laid out before filming hid it.
#[derive(Component)]
pub struct Was(Display);

/// Takes everything else off the screen while filming, after every part of it
/// has said how it's laid out, and puts it back.
pub fn hide(mut commands: Commands, film: Res<Film>, focus: Res<Focus>, mut roots: Query<(Entity, &mut Node, Option<&mut Was>), (Without<ChildOf>, Without<Says>)>) {
    let off = (film.hidden && focus.screen == Screen::Playing) || focus.screen == Screen::Shooting;
    for (e, mut node, was) in &mut roots {
        match (off, was) {
            (true, None) => {
                commands.entity(e).insert(Was(node.display));
                node.display = Display::None;
            }
            // something laid it out again meanwhile: that's what comes back
            (true, Some(mut w)) if node.display != Display::None => {
                w.0 = node.display;
                node.display = Display::None;
            }
            (false, Some(w)) => {
                node.display = w.0;
                commands.entity(e).remove::<Was>();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_camera_flies_gently_and_never_far() {
        let mut f = Film { speed: USUAL, ..default() };
        let home = Vec3::new(10.0, 60.0, 10.0);
        let start = Eye { at: home, ..default() };
        let mut ahead = Controls::default();
        ahead.mv = Vec2::Y;
        let one = f.step(start, &ahead, home, 1.0 / 60.0);
        assert!(one.at.z < home.z && one.at.distance(home) < 0.02, "it eases off: {one:?}");
        let mut eye = one;
        for _ in 0..3000 {
            eye = f.step(eye, &ahead, home, 1.0 / 60.0);
        }
        assert!((eye.at.distance(home) - REACH).abs() < 0.1, "{eye:?}");
        // a flight from one spot to the other, slowly, the short way round
        let mut press = Controls::default();
        press.interact = true;
        let still = Controls::default();
        let mut f = Film { speed: USUAL, ..default() };
        let (a, b) = (Eye { yaw: 3.0, ..start }, Eye { at: home + Vec3::X * 40.0, yaw: -3.0, pitch: 0.2 });
        f.step(a, &press, home, 0.016);
        assert_eq!(f.step(b, &press, home, 0.016), a, "back to the start");
        let mut eye = a;
        for _ in 0..(5.0 * 60.0) as i32 {
            eye = f.step(eye, &still, home, 1.0 / 60.0);
        }
        assert!((eye.at.x - (home.x + 20.0)).abs() < 0.5 && eye.yaw > 3.0, "half way after five seconds: {eye:?}");
        for _ in 0..400 {
            eye = f.step(eye, &still, home, 1.0 / 60.0);
        }
        assert!(eye.at.distance(b.at) < 0.01);
        // a push takes it back
        f.step(eye, &ahead, home, 0.016);
        assert!(f.flight.is_none());
    }

    #[test]
    fn everything_leaves_the_screen_and_comes_back_as_it_was() {
        let mut app = App::new();
        app.insert_resource(Focus::default()).insert_resource(Film { hidden: true, ..default() }).add_systems(Update, hide);
        app.world_mut().resource_mut::<Focus>().go(Screen::Playing);
        let grid = app.world_mut().spawn(Node { display: Display::Grid, ..default() }).id();
        let gone = app.world_mut().spawn(Node { display: Display::None, ..default() }).id();
        let show = |app: &App, e| app.world().get::<Node>(e).unwrap().display;
        app.update();
        assert_eq!((show(&app, grid), show(&app, gone)), (Display::None, Display::None));
        // a part that wants showing meanwhile stays off, and shows after
        app.world_mut().get_mut::<Node>(gone).unwrap().display = Display::Flex;
        app.update();
        assert_eq!(show(&app, gone), Display::None);
        app.world_mut().resource_mut::<Film>().hidden = false;
        app.update();
        assert_eq!((show(&app, grid), show(&app, gone)), (Display::Grid, Display::Flex));
    }

    #[test]
    fn a_free_camera_is_for_ones_own_worlds_and_games_that_say_so() {
        let mut lib = Library::default();
        let mut info = WorldInfo { in_world: true, joined: true, ..default() };
        assert!(may(&info, false, &lib).is_err() && may(&info, true, &lib).is_ok());
        info.joined = false;
        assert!(may(&info, false, &lib).is_ok());
        info.joined = true;
        let mut c = crate::shapes::find("lost-kite").unwrap().creation();
        c.manifest.game.film = true;
        lib.running.push(c.id.clone());
        lib.list.insert(c.id.clone(), c);
        assert!(may(&info, false, &lib).is_ok());
    }
}
