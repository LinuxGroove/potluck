//! Playing by touch: a stick under the left thumb, looking with a drag of
//! the right, buttons for the rest, and menus that scroll with a drag and
//! choose on a tap. On for phones and tablets (Android), and anywhere with
//! `--touch`, which also lets a mouse stand in for one finger.
//!
//! Fingers are taken before Bevy sees them (`fingers`), so a finger moving
//! the player never presses a menu, and one scrolling a list never chooses
//! what it began on. What they come to goes into `Controls` (`controls`), as
//! the keyboard's, the mouse's and the pad's do, so nothing past there knows
//! about touch.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::ecs::message::Messages;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::{AppLifecycle, PrimaryWindow};

use crate::input::Controls;
use crate::settings::Settings;
use crate::ui::{Focus, Fonts, Screen, WorldInfo};

/// How tall the screen counts as, whatever its pixels: menus and the HUD are
/// drawn for a 720-line window, and on a phone 720 lines of its own small
/// points would be most of a tablet.
const LINES: f32 = 720.0;
/// How far the stick goes from where the thumb came down.
const STICK: f32 = 95.0;
/// A finger that moves less than this is a tap.
const SLOP: f32 = 18.0;
/// A drag this long is one notch of the wheel.
const NOTCH: f32 = 52.0;
/// Set in the ids of the taps passed on to Bevy. They stay among the news for
/// another frame, and without a mark each would be heard again as a new tap.
const PASSED_ON: u64 = 1 << 63;
/// Radians turned for each line dragged.
const TURN: f32 = 0.0042;

/// Where the name of what the player looks at goes, under the top buttons.
pub const TOP: f32 = 94.0;

static ON: AtomicBool = AtomicBool::new(cfg!(target_os = "android"));

/// Whether the game is played by touch.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// What a button on the screen is called, for prompts ("Use" to ride).
pub fn label(action: &str) -> Option<&'static str> {
    let b = match action {
        "break" => Button::Break,
        "place" => Button::Place,
        "interact" => Button::Use,
        "jump" => Button::Jump,
        "crouch" => Button::Crouch,
        "sprint" => Button::Run,
        "inside" => Button::Inside,
        "blocks" => Button::Bag,
        "map" => Button::Map,
        "chat" => Button::Chat,
        "pause" => Button::Menu,
        _ => return None,
    };
    Some(b.name())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Jump,
    Break,
    Place,
    Use,
    Crouch,
    Run,
    Menu,
    Bag,
    Inside,
    Map,
    Chat,
}

impl Button {
    pub const ALL: [Button; 11] = [Button::Jump, Button::Break, Button::Place, Button::Use, Button::Crouch, Button::Run, Button::Menu, Button::Bag, Button::Inside, Button::Map, Button::Chat];

    pub fn name(self) -> &'static str {
        match self {
            Button::Jump => "Jump",
            Button::Break => "Break",
            Button::Place => "Place",
            Button::Use => "Use",
            Button::Crouch => "Crouch",
            Button::Run => "Run",
            Button::Menu => "Menu",
            Button::Bag => "Bag",
            Button::Inside => "Inside",
            Button::Map => "Map",
            Button::Chat => "Chat",
        }
    }

    /// Its middle and half its width, on a screen this big.
    pub fn place(self, win: Vec2) -> (Vec2, f32) {
        let right = |x: f32, y: f32, r: f32| (Vec2::new(win.x - x, win.y - y), r);
        // the row along the top, clear of the minimap and the world's line
        let top = |n: f32| (Vec2::new(win.x / 2.0 + (n - 2.0) * 92.0, 46.0), 38.0);
        match self {
            Button::Jump => right(105.0, 110.0, 58.0),
            Button::Break => right(110.0, 250.0, 62.0),
            Button::Place => right(240.0, 200.0, 54.0),
            Button::Use => right(250.0, 82.0, 46.0),
            Button::Crouch => right(362.0, 140.0, 42.0),
            Button::Run => (Vec2::new(70.0, win.y - 350.0), 44.0),
            Button::Menu => top(0.0),
            Button::Bag => top(1.0),
            Button::Inside => top(2.0),
            Button::Map => top(3.0),
            Button::Chat => top(4.0),
        }
    }

    /// The button under a finger, with a little room round each.
    pub fn at(win: Vec2, p: Vec2) -> Option<Button> {
        Button::ALL.into_iter().filter(|b| { let (c, r) = b.place(win); c.distance(p) <= r + 8.0 }).min_by(|a, b| {
            let d = |b: &Button| { let (c, r) = b.place(win); c.distance(p) - r };
            d(a).total_cmp(&d(b))
        })
    }
}

/// The hotbar slot under a finger: nine, 56 wide and 6 apart, 16 from the
/// bottom (`ui::spawn_hud`).
pub fn slot_at(win: Vec2, p: Vec2) -> Option<usize> {
    let x = p.x - (win.x / 2.0 - (9.0 * 62.0 - 6.0) / 2.0) + 3.0;
    (p.y > win.y - 80.0 && x >= 0.0 && x < 9.0 * 62.0).then_some((x / 62.0) as usize)
}

/// What a finger is doing, from where it came down until it lifts.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Job {
    /// Moving the player, from where it came down.
    Stick(Vec2),
    /// Turning the view.
    Look,
    /// On a button; a drag from one turns the view too, to aim while digging.
    Press(Button),
    /// In a menu: where it came down, how far it has gone since the last
    /// notch, whether it's a drag by now, and whether it scrolls (not on the
    /// map, which it moves).
    Menu { from: Vec2, gone: f32, dragged: bool, scrolls: bool },
    /// Nothing (a slot already chosen, or a menu that closed under it).
    Idle,
}

#[derive(Resource, Default)]
pub struct Fingers {
    down: BTreeMap<u64, (Job, Vec2)>,
    /// Buttons pressed since `controls` last looked.
    pressed: Vec<Button>,
    slot: Option<usize>,
    /// How far the view was dragged.
    turned: Vec2,
    wheel: i32,
    drag: Vec2,
    pinch: f32,
    tap: Option<Vec2>,
    /// Taps to let go of next frame, so a press lasts one.
    letting_go: Vec<TouchInput>,
    playing: bool,
}

impl Fingers {
    /// Which way the stick is pushed, -1 to 1, y forward.
    pub fn stick(&self) -> Vec2 {
        self.down.values().find_map(|(j, at)| match j {
            Job::Stick(from) => {
                let d = (*at - *from) / STICK;
                let d = Vec2::new(d.x, -d.y).clamp_length_max(1.0);
                Some(if d.length() < 0.12 { Vec2::ZERO } else { d })
            }
            _ => None,
        }).unwrap_or(Vec2::ZERO)
    }

    pub fn holds(&self, b: Button) -> bool {
        self.down.values().any(|(j, _)| *j == Job::Press(b))
    }

    fn stick_at(&self) -> Option<(Vec2, Vec2)> {
        self.down.values().find_map(|(j, at)| if let Job::Stick(from) = j { Some((*from, *at)) } else { None })
    }

    /// One finger's news. Gives back what Bevy should hear: only taps in
    /// menus, once the finger lifts where it came down.
    fn hear(&mut self, t: &TouchInput, win: Vec2, screen: &Screen) -> Option<TouchInput> {
        let playing = *screen == Screen::Playing;
        match t.phase {
            TouchPhase::Started => {
                let p = t.position;
                let job = if !playing {
                    let map = *screen == Screen::Map && p.x < win.x - crate::map::panel(win.y);
                    Job::Menu { from: p, gone: 0.0, dragged: false, scrolls: !map }
                } else if let Some(b) = Button::at(win, p) {
                    self.pressed.push(b);
                    Job::Press(b)
                } else if let Some(s) = slot_at(win, p) {
                    self.slot = Some(s);
                    Job::Idle
                } else if p.x < win.x * 0.42 && self.stick_at().is_none() {
                    Job::Stick(p)
                } else {
                    Job::Look
                };
                self.down.insert(t.id, (job, p));
                None
            }
            TouchPhase::Moved => {
                // two fingers on the map: nearer or further
                let other = self.down.iter().find(|(id, (j, _))| **id != t.id && matches!(j, Job::Menu { scrolls: false, .. })).map(|(_, (_, at))| *at);
                let (job, at) = self.down.get_mut(&t.id)?;
                let was = std::mem::replace(at, t.position);
                let d = t.position - was;
                match job {
                    Job::Look | Job::Press(_) => self.turned += d,
                    Job::Menu { from, gone, dragged, scrolls } => {
                        if from.distance(t.position) > SLOP {
                            *dragged = true;
                        }
                        if *scrolls {
                            // the list follows the finger: up is further down it
                            *gone -= d.y;
                            let n = (*gone / NOTCH).trunc();
                            *gone -= n * NOTCH;
                            self.wheel += n as i32;
                        } else if let Some(o) = other {
                            self.pinch *= (o.distance(t.position) / o.distance(was).max(1.0)).clamp(0.5, 2.0);
                            *dragged = true;
                        } else if *dragged {
                            self.drag += d;
                        }
                    }
                    Job::Stick(_) | Job::Idle => {}
                }
                None
            }
            TouchPhase::Ended => {
                let (job, _) = self.down.remove(&t.id)?;
                let Job::Menu { from, dragged: false, scrolls, .. } = job else { return None };
                if !scrolls {
                    self.tap = Some(from);
                }
                let tap = TouchInput { phase: TouchPhase::Started, position: from, id: t.id | PASSED_ON, ..*t };
                self.letting_go.push(TouchInput { phase: TouchPhase::Ended, ..tap });
                Some(tap)
            }
            TouchPhase::Canceled => {
                self.down.remove(&t.id);
                None
            }
        }
    }

    /// A menu opened or closed: what fingers were doing is over.
    fn turn_over(&mut self, playing: bool) {
        if self.playing != playing {
            self.playing = playing;
            for (job, _) in self.down.values_mut() {
                *job = Job::Idle;
            }
            self.pressed.clear();
            self.turned = Vec2::ZERO;
        }
    }
}

/// Takes the fingers before Bevy reads them.
pub fn fingers(mut f: ResMut<Fingers>, mut news: ResMut<Messages<TouchInput>>, windows: Query<&Window, With<PrimaryWindow>>, focus: Res<Focus>) {
    f.turn_over(focus.playing());
    let Ok(win) = windows.single().map(|w| w.size()) else { return };
    let heard: Vec<TouchInput> = news.drain().filter(|t| t.id & PASSED_ON == 0).collect();
    for t in std::mem::take(&mut f.letting_go) {
        news.write(t);
    }
    if f.pinch == 0.0 {
        f.pinch = 1.0;
    }
    for t in heard {
        if let Some(tap) = f.hear(&t, win, &focus.screen) {
            news.write(tap);
        }
    }
}

/// A mouse as one finger, to try all this at a desk (`--touch`).
fn mouse_finger(buttons: Res<ButtonInput<MouseButton>>, windows: Query<(Entity, &Window), With<PrimaryWindow>>, mut news: MessageWriter<TouchInput>, mut last: Local<Option<Vec2>>) {
    let Ok((window, w)) = windows.single() else { return };
    let send = |phase, position| TouchInput { phase, position, window, force: None, id: 99 };
    match (*last, w.cursor_position(), buttons.pressed(MouseButton::Left)) {
        (None, Some(p), true) => {
            news.write(send(TouchPhase::Started, p));
            *last = Some(p);
        }
        (Some(was), Some(p), true) if was != p => {
            news.write(send(TouchPhase::Moved, p));
            *last = Some(p);
        }
        (Some(p), _, false) => {
            news.write(send(TouchPhase::Ended, p));
            *last = None;
        }
        _ => {}
    }
}

/// What the fingers come to, on top of the keyboard, the mouse and the pad.
pub fn controls(mut f: ResMut<Fingers>, mut c: ResMut<Controls>, focus: Res<Focus>, settings: Res<Settings>, keys: Res<ButtonInput<KeyCode>>) {
    if !f.down.is_empty() || f.tap.is_some() || !f.letting_go.is_empty() {
        c.pad = false;
    }
    // Android's own Back
    if keys.just_pressed(KeyCode::BrowserBack) {
        if focus.playing() {
            c.pause = true;
        } else {
            c.back = true;
        }
    }
    let wheel = std::mem::take(&mut f.wheel);
    c.drag = std::mem::take(&mut f.drag);
    c.pinch = std::mem::replace(&mut f.pinch, 1.0);
    c.tap = f.tap.take();
    let turned = std::mem::take(&mut f.turned);
    let pressed = std::mem::take(&mut f.pressed);
    let slot = f.slot.take();
    if !focus.playing() {
        c.wheel += wheel;
        // Look inside scrolls its code by the hotbar's step
        c.hotbar_step += wheel;
        return;
    }
    let stick = f.stick();
    if stick != Vec2::ZERO {
        c.mv = stick;
    }
    let mut look = turned * TURN * settings.mouse_sensitivity;
    if settings.invert_y {
        look.y = -look.y;
    }
    c.look += look;
    if slot.is_some() {
        c.hotbar_slot = slot;
    }
    // a tap can begin and end between two frames, so a press counts as held too
    let held = |b| f.holds(b) || pressed.contains(&b);
    c.jump |= held(Button::Jump);
    c.break_held |= held(Button::Break);
    c.place_held |= held(Button::Place);
    c.interact_held |= held(Button::Use);
    c.crouch |= held(Button::Crouch);
    c.sprint |= held(Button::Run);
    for b in pressed {
        match b {
            Button::Jump => c.jump_pressed = true,
            Button::Break => c.break_pressed = true,
            Button::Place => c.place_pressed = true,
            Button::Use => c.interact = true,
            Button::Run => c.sprint_pressed = true,
            Button::Menu => c.pause = true,
            Button::Bag => c.blocks = true,
            Button::Inside => c.look_inside = true,
            Button::Map => c.map = true,
            Button::Chat => c.chat = true,
            Button::Crouch => {}
        }
    }
}

#[derive(Component)]
struct Pad;
#[derive(Component)]
struct Shown(Button);
/// The stick: its ring, or the knob in it.
#[derive(Component)]
struct StickPart {
    knob: bool,
}

const LINE: Color = Color::srgba(1.0, 1.0, 1.0, 0.45);
const FILL: Color = Color::srgba(0.0, 0.0, 0.0, 0.22);
const HELD: Color = Color::srgba(0.62, 0.89, 0.75, 0.45);

fn circle(at: Vec2, r: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(at.x - r),
        top: px(at.y - r),
        width: px(r * 2.0),
        height: px(r * 2.0),
        border: UiRect::all(px(2)),
        border_radius: BorderRadius::all(px(r)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn spawn(mut commands: Commands, fonts: Res<Fonts>) {
    commands
        .spawn((Pad, Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, ..default() }, Pickable::IGNORE, Visibility::Hidden))
        .with_children(|p| {
            for knob in [false, true] {
                p.spawn((StickPart { knob }, circle(Vec2::ZERO, 40.0), BorderColor::all(LINE), BackgroundColor(if knob { LINE } else { FILL }), Pickable::IGNORE));
            }
            for b in Button::ALL {
                let size = if b.place(Vec2::ZERO).1 > 50.0 { 21.0 } else { 17.0 };
                p.spawn((Shown(b), circle(Vec2::ZERO, 40.0), BorderColor::all(LINE), BackgroundColor(FILL), Pickable::IGNORE)).with_children(|t| {
                    t.spawn((Text::new(b.name()), TextFont { font: fonts.lines.clone().into(), font_size: FontSize::Px(size), ..default() }, TextColor(Color::srgba(1.0, 1.0, 1.0, 0.92)), crate::map::shadow(), Pickable::IGNORE));
                });
            }
        });
}

/// Lays the buttons out for the screen, and shows which are held.
fn draw(
    f: Res<Fingers>,
    focus: Res<Focus>,
    info: Res<WorldInfo>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut root: Query<&mut Visibility, With<Pad>>,
    mut buttons: Query<(&Shown, &mut Node, &mut BackgroundColor), Without<StickPart>>,
    mut stick: Query<(&StickPart, &mut Node), Without<Shown>>,
) {
    let (Ok(win), Ok(mut vis)) = (windows.single().map(|w| w.size()), root.single_mut()) else { return };
    let show = info.in_world && focus.playing();
    vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    if !show {
        return;
    }
    for (b, mut node, mut bg) in &mut buttons {
        let (at, r) = b.0.place(win);
        node.set_if_neq(circle(at, r));
        bg.set_if_neq(BackgroundColor(if f.holds(b.0) { HELD } else { FILL }));
    }
    // resting where a thumb would find it until one comes down
    let rest = Vec2::new(190.0, win.y - 190.0);
    let (from, at) = f.stick_at().unwrap_or((rest, rest));
    for (part, mut node) in &mut stick {
        node.set_if_neq(if part.knob { circle(from + (at - from).clamp_length_max(STICK), 42.0) } else { circle(from, STICK) });
    }
}

/// Counts the screen as `LINES` tall.
fn fit(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    let Ok(mut w) = windows.single_mut() else { return };
    let tall = w.physical_height().min(w.physical_width()) as f32;
    if tall > 0.0 && w.resolution.scale_factor_override() != Some(tall / LINES) {
        w.resolution.set_scale_factor_override(Some(tall / LINES));
    }
}

/// Going to the background, where the system may close the game without a
/// word: the pause menu opens, which saves the world, and sound stops.
fn away(mut news: MessageReader<AppLifecycle>, mut focus: ResMut<Focus>, mut current: ResMut<crate::worlds::Current>, sinks: Query<(Entity, &AudioSink)>, mut hushed: Local<Vec<Entity>>) {
    for n in news.read() {
        match n {
            // Bevy's window code goes straight past the "will" ones, and runs
            // one last frame with this news before it stops
            AppLifecycle::WillSuspend | AppLifecycle::Suspended => {
                info!("Off the screen");
                current.since = f32::MAX;
                if focus.playing() {
                    focus.go(Screen::Pause);
                }
                for (e, s) in &sinks {
                    if !s.is_paused() {
                        s.pause();
                        hushed.push(e);
                    }
                }
            }
            AppLifecycle::WillResume | AppLifecycle::Running => {
                info!("On the screen");
                for e in hushed.drain(..) {
                    if let Ok((_, s)) = sinks.get(e) {
                        s.play();
                    }
                }
            }
            _ => {}
        }
    }
}

/// Tells the app round the game that there's something to see, so it takes its
/// loading screen away (mobile/android's Loading), and writes down how fast it
/// goes for the first two minutes: a phone has no other way to say.
fn first_pictures(time: Res<Time<Real>>, mut frames: Local<(u32, u32, f32)>) {
    let (all, since, at) = &mut *frames;
    *all += 1;
    *since += 1;
    // the first few may still be waiting for their shaders
    if *all == 10 {
        let _ = std::fs::write(crate::settings::data_dir().join("drawn"), "");
        info!("Drawing after {:.1} s", time.elapsed_secs());
    }
    let now = time.elapsed_secs();
    if now - *at >= 10.0 && now < 130.0 {
        info!("{:.1} frames a second", *since as f32 / (now - *at));
        *at = now;
        *since = 0;
    }
}

/// Adds touch to the game: always on Android, with `--touch` elsewhere.
pub fn add(app: &mut App, args: &[String]) {
    if args.iter().any(|a| a == "--touch") {
        ON.store(true, Ordering::Relaxed);
    }
    if !on() {
        return;
    }
    app.init_resource::<Fingers>()
        .add_systems(Startup, spawn.after(crate::ui::fonts))
        .add_systems(PreUpdate, fingers.before(bevy::input::InputSystems))
        .add_systems(Update, controls.after(crate::input::read).before(crate::keyboard::input))
        .add_systems(Update, away.before(crate::ui::menu_input))
        .add_systems(Update, draw.after(crate::Sim));
    if cfg!(target_os = "android") {
        app.add_systems(First, fit).add_systems(Last, first_pictures);
    } else {
        app.add_systems(PreUpdate, mouse_finger.before(fingers));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: Vec2 = Vec2::new(1600.0, 720.0);

    fn touch(phase: TouchPhase, id: u64, x: f32, y: f32) -> TouchInput {
        TouchInput { phase, position: Vec2::new(x, y), window: Entity::PLACEHOLDER, force: None, id }
    }

    #[test]
    fn touch_buttons_fit_and_never_overlap() {
        // a 4:3 tablet, 16:10, 16:9 and long phones
        for w in [960.0, 1152.0, 1280.0, 1600.0, 1680.0] {
            let win = Vec2::new(w, 720.0);
            for (n, a) in Button::ALL.into_iter().enumerate() {
                let (at, r) = a.place(win);
                assert!(at.x - r >= 0.0 && at.y - r >= 0.0 && at.x + r <= win.x && at.y + r <= win.y, "{a:?} is off a {w} wide screen");
                assert_eq!(slot_at(win, at), None, "{a:?} is over the hotbar on a {w} wide screen");
                assert_eq!(Button::at(win, at), Some(a));
                for b in &Button::ALL[n + 1..] {
                    let (bt, br) = b.place(win);
                    assert!(at.distance(bt) >= r + br, "{a:?} and {b:?} overlap on a {w} wide screen");
                }
            }
        }
    }

    #[test]
    fn two_thumbs_walk_and_look() {
        let mut f = Fingers::default();
        assert!(f.hear(&touch(TouchPhase::Started, 1, 200.0, 500.0), WIN, &Screen::Playing).is_none());
        f.hear(&touch(TouchPhase::Started, 2, 1100.0, 300.0), WIN, &Screen::Playing);
        f.hear(&touch(TouchPhase::Moved, 1, 200.0, 350.0), WIN, &Screen::Playing);
        f.hear(&touch(TouchPhase::Moved, 2, 1140.0, 300.0), WIN, &Screen::Playing);
        assert_eq!(f.stick(), Vec2::new(0.0, 1.0));
        assert_eq!(f.turned, Vec2::new(40.0, 0.0));
        f.hear(&touch(TouchPhase::Ended, 1, 200.0, 350.0), WIN, &Screen::Playing);
        assert_eq!(f.stick(), Vec2::ZERO);
    }

    #[test]
    fn a_drag_from_break_digs_and_aims() {
        let mut f = Fingers::default();
        let (at, _) = Button::Break.place(WIN);
        f.hear(&touch(TouchPhase::Started, 1, at.x, at.y), WIN, &Screen::Playing);
        f.hear(&touch(TouchPhase::Moved, 1, at.x - 30.0, at.y), WIN, &Screen::Playing);
        assert!(f.holds(Button::Break));
        assert_eq!(f.turned.x, -30.0);
        f.hear(&touch(TouchPhase::Ended, 1, at.x, at.y), WIN, &Screen::Playing);
        assert!(!f.holds(Button::Break));
    }

    #[test]
    fn one_tap_presses_a_menu_once() {
        #[derive(Resource, Default)]
        struct Said(Vec<TouchPhase>);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_message::<TouchInput>().init_resource::<Fingers>().init_resource::<Said>();
        let mut focus = Focus::default();
        focus.screen = Screen::Title;
        app.insert_resource(focus);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.add_systems(PreUpdate, (fingers, |mut news: MessageReader<TouchInput>, mut said: ResMut<Said>| said.0.extend(news.read().map(|t| t.phase))).chain());
        app.world_mut().write_message(touch(TouchPhase::Started, 0, 300.0, 400.0));
        app.update();
        app.world_mut().write_message(touch(TouchPhase::Ended, 0, 300.0, 400.0));
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(app.world().resource::<Said>().0, [TouchPhase::Started, TouchPhase::Ended]);
    }

    #[test]
    fn a_tap_chooses_and_a_drag_scrolls() {
        let mut f = Fingers::default();
        assert!(f.hear(&touch(TouchPhase::Started, 1, 300.0, 400.0), WIN, &Screen::Title).is_none(), "nothing's chosen until the finger lifts");
        let tap = f.hear(&touch(TouchPhase::Ended, 1, 302.0, 401.0), WIN, &Screen::Title).expect("a tap");
        assert_eq!((tap.phase, tap.position), (TouchPhase::Started, Vec2::new(300.0, 400.0)));
        assert_eq!(f.letting_go.len(), 1);
        f.hear(&touch(TouchPhase::Started, 2, 300.0, 600.0), WIN, &Screen::Title);
        f.hear(&touch(TouchPhase::Moved, 2, 300.0, 600.0 - NOTCH * 2.5), WIN, &Screen::Title);
        assert_eq!(f.wheel, 2, "a finger going up goes down the list");
        assert!(f.hear(&touch(TouchPhase::Ended, 2, 300.0, 400.0), WIN, &Screen::Title).is_none(), "a drag chooses nothing");
    }

    #[test]
    fn a_menu_opening_lets_go_of_everything() {
        let mut f = Fingers { playing: true, ..default() };
        let (at, _) = Button::Break.place(WIN);
        f.hear(&touch(TouchPhase::Started, 1, at.x, at.y), WIN, &Screen::Playing);
        f.turn_over(false);
        assert!(!f.holds(Button::Break) && f.pressed.is_empty());
        assert!(f.hear(&touch(TouchPhase::Ended, 1, at.x, at.y), WIN, &Screen::Pause).is_none(), "nor is it a tap in the menu");
    }

    #[test]
    fn hotbar_slots_are_where_they_are_drawn() {
        let left = WIN.x / 2.0 - 276.0;
        assert_eq!(slot_at(WIN, Vec2::new(left + 28.0, 676.0)), Some(0));
        assert_eq!(slot_at(WIN, Vec2::new(left + 8.0 * 62.0 + 28.0, 676.0)), Some(8));
        assert_eq!(slot_at(WIN, Vec2::new(left - 20.0, 676.0)), None);
    }
}
