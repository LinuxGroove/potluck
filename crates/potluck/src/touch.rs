//! Playing by touch: two sticks as on a pad, moving under the left thumb and
//! looking under the right, buttons round them, and menus that scroll with a
//! drag and choose on a tap. On for phones and tablets (Android), and anywhere with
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
use bevy::ui::{ComputedNode, ScrollPosition, UiGlobalTransform};
use bevy::window::{AppLifecycle, PrimaryWindow};

use crate::input::Controls;
use crate::settings::Settings;
use crate::ui::{Focus, Fonts, Kind, MenuButton, Screen, TouchBar, TouchView, WorldInfo};

/// How tall the screen counts as, whatever its pixels: menus and the HUD are
/// drawn for a 720-line window, and on a phone 720 lines of its own small
/// points would be most of a tablet.
const LINES: f32 = 720.0;
/// How far a stick goes from its middle.
const STICK: f32 = 95.0;
/// How far from its screen edge and the bottom each stick's middle is: clear
/// of the hotbar, on a tablet too.
const REST: Vec2 = Vec2::new(230.0, 190.0);
/// How far from the Look stick's middle the buttons round it are.
const ROUND: f32 = 195.0;
/// Holding Crouch this long lets go of it with the finger; a tap keeps it.
const TAP: f32 = 0.35;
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
        // round a stick, from straight out toward the middle of the screen (0)
        // by way of straight up (90)
        let round = |middle: Vec2, side: f32, degrees: f32, r: f32| {
            let a = degrees.to_radians();
            (middle + Vec2::new(side * a.cos(), -a.sin()) * ROUND, r)
        };
        let [left, right] = rests(win);
        // the row along the top, clear of the minimap and the world's line
        let top = |n: f32| (Vec2::new(win.x / 2.0 + (n - 2.0) * 92.0, 46.0), 38.0);
        match self {
            Button::Jump => round(right, -1.0, 0.0, 54.0),
            Button::Use => round(right, -1.0, 45.0, 50.0),
            Button::Place => round(right, -1.0, 90.0, 54.0),
            Button::Break => round(right, -1.0, 135.0, 58.0),
            Button::Crouch => round(left, 1.0, 45.0, 46.0),
            Button::Run => round(left, 1.0, 90.0, 46.0),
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

/// Where the sticks rest: Move, then Look.
fn rests(win: Vec2) -> [Vec2; 2] {
    [Vec2::new(REST.x, win.y - REST.y), win - REST]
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
    /// Moving the player, from the stick's middle: where it rests, or where
    /// the thumb came down if that was elsewhere on the left.
    Stick(Vec2),
    /// On the Look stick: the view turns for as long as it's pushed.
    Turn(Vec2),
    /// Dragging the view round, on the right clear of the stick.
    Look,
    /// On a button; a drag from one turns the view too, to aim while digging.
    Press(Button),
    /// In a menu: where it came down, how far it has gone since the last
    /// notch, whether it's a drag by now, and whether it scrolls (not on the
    /// map, which it moves), and once it's a drag, whether it goes across (a
    /// slider's) rather than up and down (the list's).
    Menu { from: Vec2, gone: f32, dragged: bool, scrolls: bool, across: Option<bool> },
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
    /// A tap passed on to the menus this frame.
    pub tapped: Option<Vec2>,
    /// How far the list was pulled down since `scroll` last looked, and how
    /// fast it's going (it glides on when let go).
    pull: f32,
    speed: f32,
    /// Taps to let go of next frame, so a press lasts one.
    letting_go: Vec<TouchInput>,
    /// Crouching since a tap on Crouch, until another, and how long a finger
    /// has been on it.
    low: bool,
    crouched: f32,
    playing: bool,
    /// What a finger does on the squares of a backpack or a chest.
    hand: Hand,
}

/// A finger on the squares things are kept in (`carry`).
#[derive(Default, Debug, PartialEq)]
enum Hand {
    #[default]
    Free,
    /// Resting on a square (its place in the list), for so long.
    Rests(usize, f32),
    /// It rested long enough: what that did is done, and it chooses no more.
    Held,
    /// Carrying what was in the first square, over the second.
    Carries(usize, Option<usize>),
    /// Let go over a square. What was picked up may still be on its way from
    /// a chest, so it waits a while for it.
    Drops(usize, Option<usize>, f32),
    /// Put down: what was there and came up in its place goes back to where
    /// the first came from.
    Swaps(usize, u8),
}

/// How long a finger rests on a square to take half, or put down one.
const LINGER: f32 = 0.4;

/// How far a stick is pushed from its middle to a thumb, y up.
fn pushed((from, at): (Vec2, Vec2)) -> Vec2 {
    let d = (at - from) / STICK;
    let d = Vec2::new(d.x, -d.y).clamp_length_max(1.0);
    if d.length() < 0.12 { Vec2::ZERO } else { d }
}

impl Fingers {
    /// A finger dragging across a menu: where it came down and where it is.
    pub fn across(&self) -> Option<(Vec2, Vec2)> {
        self.down.values().find_map(|(j, at)| if let Job::Menu { from, across: Some(true), .. } = j { Some((*from, *at)) } else { None })
    }

    /// Where a finger is that carries something from square to square.
    pub fn carrying(&self) -> Option<Vec2> {
        matches!(self.hand, Hand::Carries(..)).then(|| self.down.values().find(|(j, _)| matches!(j, Job::Menu { .. })).map(|(_, at)| *at)).flatten()
    }

    /// Which way the Move stick is pushed, -1 to 1, y forward.
    pub fn stick(&self) -> Vec2 {
        self.stick_at().map_or(Vec2::ZERO, pushed)
    }

    /// Which way the Look stick is pushed, -1 to 1, y up.
    pub fn look_stick(&self) -> Vec2 {
        self.turn_at().map_or(Vec2::ZERO, pushed)
    }

    pub fn holds(&self, b: Button) -> bool {
        self.down.values().any(|(j, _)| *j == Job::Press(b))
    }

    fn stick_at(&self) -> Option<(Vec2, Vec2)> {
        self.down.values().find_map(|(j, at)| if let Job::Stick(from) = j { Some((*from, *at)) } else { None })
    }

    fn turn_at(&self) -> Option<(Vec2, Vec2)> {
        self.down.values().find_map(|(j, at)| if let Job::Turn(from) = j { Some((*from, *at)) } else { None })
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
                    // a finger that stops a gliding list chooses nothing
                    let stops = std::mem::take(&mut self.speed).abs() > 60.0;
                    Job::Menu { from: p, gone: 0.0, dragged: stops, scrolls: !map, across: None }
                } else if let Some(b) = Button::at(win, p) {
                    self.pressed.push(b);
                    Job::Press(b)
                } else if let Some(s) = slot_at(win, p) {
                    self.slot = Some(s);
                    Job::Idle
                } else if p.x < win.x * 0.42 && self.stick_at().is_none() {
                    let rest = rests(win)[0];
                    Job::Stick(if rest.distance(p) <= STICK + SLOP { rest } else { p })
                } else if rests(win)[1].distance(p) <= STICK + SLOP && self.turn_at().is_none() {
                    Job::Turn(rests(win)[1])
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
                    Job::Menu { from, gone, dragged, scrolls, across } => {
                        if from.distance(t.position) > SLOP {
                            *dragged = true;
                            let far = (t.position - *from).abs();
                            across.get_or_insert(far.x > far.y);
                        }
                        if *across == Some(true) && *scrolls {
                            // a slider's, not the list's
                        } else if *scrolls {
                            if across.is_some() {
                                self.pull += d.y;
                            }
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
                    Job::Stick(_) | Job::Turn(_) | Job::Idle => {}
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

    /// Whether the player crouches: while a finger is on Crouch, and after a
    /// tap on it until the next, so the left thumb can go back to moving.
    fn crouch(&mut self, on: bool, dt: f32) -> bool {
        if on {
            self.crouched += dt;
        } else if self.crouched > 0.0 {
            self.low = !self.low && self.crouched < TAP;
            self.crouched = 0.0;
        }
        on || self.low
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
            (self.pull, self.speed) = (0.0, 0.0);
            (self.low, self.crouched) = (false, 0.0);
        }
    }
}

/// Takes the fingers before Bevy reads them.
pub fn fingers(mut f: ResMut<Fingers>, mut news: ResMut<Messages<TouchInput>>, windows: Query<&Window, With<PrimaryWindow>>, focus: Res<Focus>) {
    f.turn_over(focus.playing());
    f.tapped = None;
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
            f.tapped = Some(tap.position);
            news.write(tap);
        }
    }
}

/// Moves things between squares with a finger: dragging takes a stack where
/// it's let go, and resting on one takes half of it (or puts down one, or
/// makes all there is to make). A tap is `ui::menu_input`'s, as a click is.
pub fn carry(mut f: ResMut<Fingers>, mut focus: ResMut<Focus>, buttons: Query<(&MenuButton, &ComputedNode, &UiGlobalTransform)>, mut acts: ResMut<crate::ui::Acts>, mut heard: ResMut<crate::sound::Heard>, time: Res<Time<Real>>) {
    use crate::ui::Act;
    if !matches!(focus.screen, Screen::Backpack | Screen::Chest) {
        f.hand = Hand::Free;
        return;
    }
    let under = |p: Vec2| buttons.iter().find(|(_, n, t)| Rect::from_center_size(t.translation, n.size()).contains(p / n.inverse_scale_factor.max(0.01))).map(|b| b.0.0);
    let kind = |n: usize| focus.items.get(n).map(|i| i.kind.clone());
    let full = |n: usize| match kind(n) {
        Some(Kind::Slot(i)) => !focus.shown().0[i].empty(),
        Some(Kind::Cell(k)) => focus.cells[focus.cell_of(k)].1 > 0,
        Some(Kind::Stash(i)) => focus.panel.as_ref().is_some_and(|p| p.things.get(i).is_some()),
        _ => false,
    };
    // picking up from a square with nothing in hand, or putting down there
    let at = |n: usize, some: bool| match kind(n)? {
        Kind::Slot(i) => Some(Act::Slot(i, some)),
        Kind::Cell(k) => Some(Act::Cell(k, some)),
        Kind::Stash(i) if focus.cursor.is_none() => Some(Act::StashTake(i, some)),
        Kind::Stash(_) => Some(Act::StashDrop(some)),
        _ => None,
    };
    let dt = time.delta_secs().min(0.1);
    let finger = f.down.iter().find_map(|(id, (j, p))| if let Job::Menu { from, dragged, .. } = j { Some((*id, *from, *p, *dragged)) } else { None });
    let mut act = None;
    let mut sel = None;
    f.hand = match (std::mem::take(&mut f.hand), finger) {
        (Hand::Free, Some((_, from, _, _))) => under(from).map_or(Hand::Held, |n| Hand::Rests(n, 0.0)),
        (Hand::Rests(n, _), Some((_, _, p, true))) => {
            if focus.cursor.is_some() {
                Hand::Carries(n, under(p))
            } else if full(n) {
                act = at(n, false);
                Hand::Carries(n, under(p))
            } else {
                Hand::Held
            }
        }
        (Hand::Rests(n, t), Some((id, ..))) if t + dt >= LINGER => {
            act = match kind(n) {
                Some(Kind::Result) => Some(Act::Result(true)),
                _ if focus.cursor.is_some() || full(n) => at(n, true),
                _ => None,
            };
            if act.is_some() {
                sel = Some(n);
                if let Some((Job::Menu { dragged, .. }, _)) = f.down.get_mut(&id) {
                    *dragged = true;
                }
                Hand::Held
            } else {
                Hand::Rests(n, 0.0)
            }
        }
        (Hand::Rests(n, t), Some(_)) => Hand::Rests(n, t + dt),
        (Hand::Held, Some(_)) => Hand::Held,
        (Hand::Carries(n, was), Some((_, _, p, _))) => {
            // (a menu just drawn again has no sizes yet)
            let over = if buttons.iter().any(|b| b.1.size().x > 0.0) { under(p) } else { was };
            sel = over.filter(|&o| over != was && at(o, false).is_some());
            Hand::Carries(n, over)
        }
        (Hand::Carries(n, over), None) => Hand::Drops(n, over, 0.0),
        (Hand::Drops(n, over, t), None) if focus.cursor.is_some() => {
            let _ = t;
            // off the squares it goes back to where it was; a piece of armor
            // let go over what's worn is put on from there
            act = over.and_then(|o| at(o, false)).or_else(|| at(n, false));
            sel = over.filter(|&o| at(o, false).is_some()).or(Some(n));
            if let (Some(Kind::Gear(_)), Some((t, _))) = (over.and_then(kind), focus.cursor) {
                acts.0.extend(act.take());
                act = Some(Act::PutOn(crate::items::name(t).to_string()));
                Hand::Free
            } else if over.is_some_and(|o| o != n && matches!(kind(o), Some(Kind::Slot(_) | Kind::Cell(_)))) && matches!(kind(n), Some(Kind::Slot(_) | Kind::Cell(_))) {
                Hand::Swaps(n, 0)
            } else {
                Hand::Free
            }
        }
        (Hand::Drops(n, over, t), None) if t < 2.0 => Hand::Drops(n, over, t + dt),
        (Hand::Swaps(n, 0), None) => Hand::Swaps(n, 1),
        (Hand::Swaps(n, _), None) => {
            if focus.cursor.is_some() {
                act = at(n, false);
            }
            Hand::Free
        }
        _ => Hand::Free,
    };
    if let Some(a) = act {
        heard.click();
        acts.0.push(a);
    }
    if let Some(n) = sel {
        focus.sel = n;
    }
}

/// Moves the menu's list with the finger, and lets it glide on after.
pub fn scroll(
    mut f: ResMut<Fingers>,
    mut focus: ResMut<Focus>,
    mut lists: Query<(&mut ScrollPosition, &ComputedNode, &UiGlobalTransform), With<TouchView>>,
    mut bars: Query<&mut Node, With<TouchBar>>,
    buttons: Query<(&MenuButton, &ComputedNode, &UiGlobalTransform)>,
    time: Res<Time<Real>>,
) {
    let pull = std::mem::take(&mut f.pull);
    let Ok((mut pos, node, at)) = lists.single_mut() else {
        f.speed = 0.0;
        return;
    };
    // not laid out yet
    if node.size().y <= 0.0 {
        return;
    }
    let k = node.inverse_scale_factor;
    let (view, all) = (node.size().y * k, node.content_size().y * k);
    let most = (all - view).max(0.0);
    let dt = time.delta_secs().clamp(0.001, 0.05);
    let mut y = focus.touch.y;
    if focus.touch.find {
        focus.touch.find = false;
        // opened with the choice further down: far enough to show it
        if let Some((_, n, t)) = buttons.iter().find(|b| b.0.0 == focus.sel) {
            let top = at.translation.y - node.size().y / 2.0;
            let low = (t.translation.y + n.size().y / 2.0 - top) * k;
            y += (low - view).max(0.0);
        }
    } else if f.down.values().any(|(j, _)| matches!(j, Job::Menu { .. })) {
        y -= pull;
        f.speed = f.speed.lerp(-pull / dt, 0.4);
    } else {
        y += -pull + f.speed * dt;
        f.speed *= (-4.0 * dt).exp();
    }
    let to = y.clamp(0.0, most);
    if to != y || f.speed.abs() < 20.0 && f.down.is_empty() {
        f.speed = 0.0;
    }
    if to != focus.touch.y {
        focus.touch.y = to;
    }
    if pos.y != to {
        pos.y = to;
    }
    for mut n in &mut bars {
        let long = if most > 1.0 { view * view / all } else { 0.0 };
        n.top = px(if most > 1.0 { to / most * (view - long) } else { 0.0 });
        n.height = px(long);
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
pub fn controls(mut f: ResMut<Fingers>, mut c: ResMut<Controls>, focus: Res<Focus>, settings: Res<Settings>, keys: Res<ButtonInput<KeyCode>>, me: Res<crate::player::Me>, time: Res<Time<Real>>, lists: Query<(&ComputedNode, &UiGlobalTransform), With<TouchView>>, windows: Query<&Window, With<PrimaryWindow>>) {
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
        // a list that follows the finger needs no steps down it; beside the
        // one in Look inside is the code, which does
        let scale = windows.single().map(|w| w.scale_factor()).unwrap_or(1.0);
        let on_list = lists.iter().any(|(n, t)| {
            !matches!(focus.screen, Screen::Inside(_)) || f.down.values().any(|(j, _)| matches!(j, Job::Menu { from, .. } if from.x <= (t.translation.x + n.size().x / 2.0) / scale))
        });
        if on_list || matches!(focus.screen, Screen::Backpack | Screen::Chest) {
            return;
        }
        f.pull = 0.0;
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
    let push = f.look_stick();
    if push != Vec2::ZERO {
        // gentle near the middle, to aim; by touch, Look sensitivity in Settings
        // is the mouse's, as it is for a drag
        let speed = 3.2 * settings.mouse_sensitivity * push.length();
        c.look += Vec2::new(push.x, if settings.invert_y { push.y } else { -push.y }) * speed * time.delta_secs().min(0.05);
    }
    if slot.is_some() {
        c.hotbar_slot = slot;
    }
    // a tap can begin and end between two frames, so a press counts as held too
    let held = |b| f.holds(b) || pressed.contains(&b);
    c.jump |= held(Button::Jump);
    c.break_held |= held(Button::Break);
    c.place_held |= held(Button::Place);
    c.interact_held |= held(Button::Use);
    c.sprint |= held(Button::Run);
    let on = held(Button::Crouch);
    // flying, it goes down only while it's held, and a jump stands up
    if me.flying || pressed.contains(&Button::Jump) {
        f.low = false;
        f.crouched = if on { TAP } else { 0.0 };
    }
    c.crouch |= f.crouch(on, time.delta_secs());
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
/// A stick: its ring, or the knob in it, which says what it does.
#[derive(Component)]
struct StickPart {
    look: bool,
    knob: bool,
}

const LINE: Color = Color::srgba(1.0, 1.0, 1.0, 0.45);
const FILL: Color = Color::srgba(0.0, 0.0, 0.0, 0.22);
const KNOB: Color = Color::srgba(0.3, 0.3, 0.3, 0.5);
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
            for look in [false, true] {
                p.spawn((StickPart { look, knob: false }, circle(Vec2::ZERO, 40.0), BorderColor::all(LINE), BackgroundColor(FILL), Pickable::IGNORE));
                p.spawn((StickPart { look, knob: true }, circle(Vec2::ZERO, 40.0), BorderColor::all(LINE), BackgroundColor(KNOB), Pickable::IGNORE)).with_children(|t| {
                    t.spawn((Text::new(if look { "Look" } else { "Move" }), TextFont { font: fonts.lines.clone().into(), font_size: FontSize::Px(19.0), ..default() }, TextColor(Color::srgba(1.0, 1.0, 1.0, 0.92)), crate::map::shadow(), Pickable::IGNORE));
                });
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
    me: Res<crate::player::Me>,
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
        // Run and Crouch stay lit while they're on
        let on = f.holds(b.0) || b.0 == Button::Run && me.sprint || b.0 == Button::Crouch && f.low;
        bg.set_if_neq(BackgroundColor(if on { HELD } else { FILL }));
    }
    for (part, mut node) in &mut stick {
        let rest = rests(win)[part.look as usize];
        let (from, at) = if part.look { f.turn_at() } else { f.stick_at() }.unwrap_or((rest, rest));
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
fn first_pictures(time: Res<Time<Real>>, mut frames: Local<(u32, u32, f32)>, settings: Res<Settings>, let_go: Option<Res<crate::render::LetGo>>, mut toasts: ResMut<crate::ui::Toasts>) {
    let (all, since, at) = &mut *frames;
    *all += 1;
    *since += 1;
    // the first few may still be waiting for their shaders
    if *all == 10 {
        let _ = std::fs::write(crate::settings::data_dir().join("drawn"), "");
        info!("Drawing after {:.1} s", time.elapsed_secs());
        if let Some(l) = &let_go {
            toasts.push(format!("{} lighting stopped the game last time, so it's back on Low", crate::ui::cap(&l.0)));
        }
    }
    let now = time.elapsed_secs();
    // it runs well on this lighting (`render::recover`)
    if now >= 90.0 && now - time.delta_secs() < 90.0 {
        let _ = std::fs::write(crate::settings::data_dir().join("lighting-ok"), &settings.lighting_running);
    }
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
    // for fingers from the first screen, before one has touched it
    let mut c = app.world_mut().get_resource_or_init::<Controls>();
    c.pad = false;
    app.init_resource::<Fingers>()
        .add_systems(Startup, spawn.after(crate::ui::fonts))
        .add_systems(PreUpdate, fingers.before(bevy::input::InputSystems))
        .add_systems(Update, controls.after(crate::input::read).before(crate::keyboard::input))
        .add_systems(Update, away.before(crate::ui::menu_input))
        .add_systems(Update, (scroll, carry).after(controls).before(crate::ui::menu_input))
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
        assert!(f.hear(&touch(TouchPhase::Started, 1, 420.0, 300.0), WIN, &Screen::Playing).is_none());
        f.hear(&touch(TouchPhase::Started, 2, 1000.0, 300.0), WIN, &Screen::Playing);
        f.hear(&touch(TouchPhase::Moved, 1, 420.0, 150.0), WIN, &Screen::Playing);
        f.hear(&touch(TouchPhase::Moved, 2, 1040.0, 300.0), WIN, &Screen::Playing);
        assert_eq!(f.stick(), Vec2::new(0.0, 1.0));
        assert_eq!(f.turned, Vec2::new(40.0, 0.0));
        f.hear(&touch(TouchPhase::Ended, 1, 420.0, 150.0), WIN, &Screen::Playing);
        assert_eq!(f.stick(), Vec2::ZERO);
    }

    #[test]
    fn the_sticks_are_apart_and_clear_of_everything() {
        for w in [960.0, 1152.0, 1280.0, 1600.0, 1680.0] {
            let win = Vec2::new(w, 720.0);
            let [left, right] = rests(win);
            assert!(right.x - left.x >= w - 2.0 * REST.x - 0.1 && right.x - left.x > 4.0 * STICK, "{w}");
            for at in [left, right] {
                assert_eq!(slot_at(win, at + Vec2::Y * STICK), None, "a stick is over the hotbar on a {w} wide screen");
                for b in Button::ALL {
                    let (bt, r) = b.place(win);
                    assert!(at.distance(bt) >= STICK + r, "{b:?} is on a stick on a {w} wide screen");
                }
            }
        }
    }

    #[test]
    fn the_right_stick_turns_while_it_is_pushed() {
        let mut f = Fingers::default();
        let [left, right] = rests(WIN);
        f.hear(&touch(TouchPhase::Started, 1, right.x, right.y), WIN, &Screen::Playing);
        f.hear(&touch(TouchPhase::Moved, 1, right.x + 200.0, right.y), WIN, &Screen::Playing);
        // both at once, and a thumb on the left stick pushes it from its middle
        f.hear(&touch(TouchPhase::Started, 2, left.x, left.y - STICK / 2.0), WIN, &Screen::Playing);
        assert_eq!(f.look_stick(), Vec2::new(1.0, 0.0));
        assert_eq!(f.turned, Vec2::ZERO);
        assert_eq!(f.stick(), Vec2::new(0.0, 0.5));
        f.hear(&touch(TouchPhase::Ended, 1, right.x, right.y), WIN, &Screen::Playing);
        assert_eq!(f.look_stick(), Vec2::ZERO);
    }

    #[test]
    fn a_tap_on_crouch_stays_and_a_hold_does_not() {
        let mut f = Fingers::default();
        assert!(f.crouch(true, 0.1) && f.crouch(false, 0.1) && f.crouch(false, 0.1), "a tap stays down");
        assert!(f.crouch(true, 0.1) && !f.crouch(false, 0.1), "until another");
        assert!(f.crouch(true, 0.3) && f.crouch(true, 0.3) && !f.crouch(false, 0.1), "a hold ends with the finger");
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

    /// The menus with fingers on them, laid out for real.
    struct Table(App);

    impl Table {
        fn on(screen: Screen, page: usize) -> Table {
            crate::tests::home();
            let mut app = crate::ui::fits::app((1600, 720));
            app.init_resource::<Fingers>()
                .init_resource::<crate::ui::Acts>()
                .init_resource::<crate::KnobEdits>()
                .init_resource::<crate::sound::Heard>()
                .init_resource::<crate::player::Me>()
                .add_systems(PreUpdate, fingers.before(bevy::input::InputSystems))
                .add_systems(Update, (controls, scroll, crate::ui::menu_input, clear).chain().before(crate::ui::draw_menu));
            fn clear(mut c: ResMut<Controls>) {
                *c = Controls::default();
                c.pad = false;
            }
            let mut f = app.world_mut().resource_mut::<Focus>();
            f.go(screen);
            f.settings_page = page;
            f.touch.always = true;
            app.world_mut().resource_mut::<Controls>().pad = false;
            let mut hand = Table(app);
            hand.wait(4);
            hand
        }
        fn wait(&mut self, frames: usize) {
            for _ in 0..frames {
                std::thread::sleep(std::time::Duration::from_millis(5));
                self.0.update();
            }
        }
        fn send(&mut self, phase: TouchPhase, at: Vec2) {
            let window = self.0.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(self.0.world()).unwrap();
            self.0.world_mut().write_message(TouchInput { phase, position: at, window, force: None, id: 1 });
            self.wait(1);
        }
        fn drag(&mut self, from: Vec2, to: Vec2) {
            self.send(TouchPhase::Started, from);
            for n in 1..=10 {
                self.send(TouchPhase::Moved, from.lerp(to, n as f32 / 10.0));
            }
            self.send(TouchPhase::Ended, to);
        }
        fn tap(&mut self, at: Vec2) {
            self.send(TouchPhase::Started, at);
            self.send(TouchPhase::Ended, at);
            self.wait(2);
        }
        fn item(&self, label: &str) -> usize {
            self.focus().items.iter().position(|i| i.label == label).unwrap()
        }
        fn focus(&self) -> &Focus {
            self.0.world().resource()
        }
        fn settings(&self) -> &Settings {
            self.0.world().resource()
        }
        /// Where a row is, and the slider or the choice on it.
        fn row(&mut self, label: &str) -> Rect {
            let n = self.item(label);
            let w = self.0.world_mut();
            w.query::<(&MenuButton, &ComputedNode, &UiGlobalTransform)>().iter(w).find(|b| b.0.0 == n).map(|(_, n, t)| Rect::from_center_size(t.translation, n.size())).unwrap()
        }
        fn track(&mut self, label: &str) -> Rect {
            let n = self.item(label);
            let w = self.0.world_mut();
            w.query::<(&crate::ui::SliderTrack, &ComputedNode, &UiGlobalTransform)>().iter(w).find(|b| b.0.0 == n).map(|(_, n, t)| Rect::from_center_size(t.translation, n.size())).unwrap()
        }
    }

    #[test]
    fn a_list_follows_the_finger_and_glides_to_its_end() {
        let mut h = Table::on(Screen::Settings, 0);
        let sel = h.focus().sel;
        let was = h.row("Link a device");
        h.drag(Vec2::new(700.0, 600.0), Vec2::new(700.0, 500.0));
        let y = h.focus().touch.y;
        assert!(y > 60.0, "the list came along: {y}");
        assert!(h.row("Link a device").min.y < was.min.y - 60.0, "and is drawn there");
        assert_eq!(h.focus().sel, sel, "dragging chooses nothing");
        for _ in 0..3 {
            h.drag(Vec2::new(700.0, 600.0), Vec2::new(700.0, 200.0));
        }
        h.wait(3);
        // its last row is in view, and no further
        let last = h.row("About Potluck");
        assert!(last.max.y <= 720.0 && last.max.y > 600.0, "{last:?}");
        for _ in 0..4 {
            h.drag(Vec2::new(700.0, 200.0), Vec2::new(700.0, 600.0));
        }
        h.wait(3);
        assert_eq!(h.focus().touch.y, 0.0, "and back to the top");
    }

    #[test]
    fn a_slider_goes_where_the_finger_does() {
        let mut h = Table::on(Screen::Settings, 2);
        let t = h.track("Sound volume");
        h.drag(Vec2::new(t.max.x - 60.0, t.center().y), Vec2::new(t.min.x + t.width() * 0.25, t.center().y + 6.0));
        assert_eq!(h.settings().volume, 0.25);
        assert_eq!(h.focus().touch.y, 0.0, "the list stays");
        // a tap on it goes there, and one on its name changes nothing
        h.tap(Vec2::new(t.min.x + t.width() * 0.6, t.center().y));
        assert_eq!(h.settings().volume, 0.6);
        h.tap(Vec2::new(t.min.x - 200.0, t.center().y));
        assert_eq!(h.settings().volume, 0.6);
        // past its end is its end
        h.drag(t.center(), Vec2::new(t.max.x + 200.0, t.center().y));
        assert_eq!(h.settings().volume, 1.0);
    }

    #[test]
    fn a_choice_has_an_arrow_each_way() {
        let mut h = Table::on(Screen::Maker, 0);
        let made = |h: &Table| h.0.world().resource::<crate::ui::Acts>().0.iter().filter_map(|a| if let crate::ui::Act::Make(_, by) = a { Some(*by) } else { None }).collect::<Vec<_>>();
        let r = h.row("Body");
        let (left, right) = {
            let w = h.0.world_mut();
            let c = w.query::<(&crate::ui::ChoiceBox, &ComputedNode, &UiGlobalTransform)>().iter(w).map(|(_, n, t)| Rect::from_center_size(t.translation, n.size())).find(|c| r.contains(c.center())).unwrap();
            (Vec2::new(c.min.x + 27.0, c.center().y), Vec2::new(c.max.x - 27.0, c.center().y))
        };
        h.tap(left);
        assert_eq!(made(&h), [-1]);
        h.tap(right);
        assert_eq!(made(&h), [-1, 1]);
    }

    #[test]
    fn back_is_at_the_top_left_and_goes_back_once() {
        let mut h = Table::on(Screen::Settings, 0);
        let r = h.row("Back");
        assert!(r.min.y < 60.0 && r.min.x < 120.0 && r.height() >= 60.0, "{r:?}");
        h.tap(r.center());
        assert_eq!(h.0.world().resource::<crate::ui::Acts>().0.iter().filter(|a| matches!(a, crate::ui::Act::Back)).count(), 1);
    }

    /// The backpack with planks in its first slot, coal in its second, and
    /// what's done to it done.
    fn pockets() -> Table {
        let mut h = Table::on(Screen::Backpack, 0);
        fn done(mut acts: ResMut<crate::ui::Acts>, mut me: ResMut<crate::player::Me>, mut focus: ResMut<Focus>) {
            for a in acts.0.drain(..) {
                let crate::ui::Act::Slot(i, some) = a else { continue };
                let spot = crate::ui::Spot::Slot(i);
                if me.cursor.is_some() { crate::game::put_down(&mut me, &mut focus, spot, some) } else { crate::game::pick_up(&mut me, &mut focus, spot, some) }
            }
            focus.pockets = me.pockets;
            focus.cursor = me.cursor;
        }
        h.0.add_systems(Update, (carry.before(crate::ui::menu_input).after(controls), done.after(crate::ui::menu_input).before(crate::ui::draw_menu)));
        let mut me = h.0.world_mut().resource_mut::<crate::player::Me>();
        me.pockets = crate::items::Slots::default();
        for (i, name) in [(0, "Planks"), (1, "Coal")] {
            me.pockets.0[i] = crate::items::Slot { thing: crate::items::by_name(name).unwrap(), count: 12 };
        }
        h.wait(4);
        h
    }

    impl Table {
        fn slot(&mut self, i: usize) -> Vec2 {
            let n = self.focus().items.iter().position(|it| it.kind == Kind::Slot(i)).unwrap();
            let w = self.0.world_mut();
            w.query::<(&MenuButton, &UiGlobalTransform)>().iter(w).find(|b| b.0.0 == n).map(|(_, t)| t.translation).unwrap()
        }
        fn has(&self, i: usize) -> (&str, u32) {
            let s = self.0.world().resource::<crate::player::Me>().pockets.0[i];
            if s.empty() { ("", 0) } else { (crate::items::name(s.thing), s.count) }
        }
        fn held(&self) -> Option<u32> {
            self.0.world().resource::<crate::player::Me>().cursor.map(|c| c.1)
        }
        fn rest(&mut self, at: Vec2) {
            self.send(TouchPhase::Started, at);
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                self.0.update();
            }
            self.send(TouchPhase::Ended, at);
            self.wait(4);
        }
    }

    #[test]
    fn a_stack_goes_where_its_dragged() {
        let mut h = pockets();
        let (a, b, c) = (h.slot(0), h.slot(1), h.slot(20));
        h.drag(a, c);
        h.wait(6);
        assert_eq!((h.has(0), h.has(20), h.held()), (("", 0), ("Planks", 12), None));
        // onto something else, they trade places
        h.drag(c, b);
        h.wait(6);
        assert_eq!((h.has(1), h.has(20), h.held()), (("Planks", 12), ("Coal", 12), None));
        // let go over nothing, it goes back
        h.drag(b, Vec2::new(4.0, 716.0));
        h.wait(6);
        assert_eq!((h.has(1), h.held()), (("Planks", 12), None));
        // an empty square has nothing to drag
        h.drag(a, c);
        h.wait(6);
        assert_eq!((h.has(0), h.has(20)), (("", 0), ("Coal", 12)));
    }

    #[test]
    fn resting_on_a_stack_takes_half_and_puts_down_one() {
        let mut h = pockets();
        let (a, c, d) = (h.slot(0), h.slot(20), h.slot(21));
        h.rest(a);
        assert_eq!((h.has(0), h.held()), (("Planks", 6), Some(6)));
        h.rest(c);
        assert_eq!((h.has(20), h.held()), (("Planks", 1), Some(5)));
        h.tap(d);
        h.wait(4);
        assert_eq!((h.has(21), h.held()), (("Planks", 5), None));
        // and a tap picks one up, whole
        h.tap(a);
        h.wait(4);
        assert_eq!((h.has(0), h.held()), (("", 0), Some(6)));
    }
}
