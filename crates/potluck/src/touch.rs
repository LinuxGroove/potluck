//! Playing by touch: two sticks as on a pad, moving under the left thumb and
//! looking under the right, a ring of glass buttons round each, and menus that scroll with a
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
use crate::items::Thing;
use crate::settings::Settings;
use crate::ui::{Focus, Fonts, Kind, MenuButton, Screen, TouchBar, TouchView, WorldInfo};

/// How tall the screen counts as, whatever its pixels: menus and the HUD are
/// drawn for a 720-line window, and on a phone 720 lines of its own small
/// points would be most of a tablet.
const LINES: f32 = 720.0;
/// How far a thumb goes from a stick's middle to push it all the way, and how
/// far the knob is drawn from there, which keeps it inside its ring.
const STICK: f32 = 64.0;
const KNOB: f32 = 46.0;
/// A stick's ring, and how near its middle a finger is on it.
const RING: f32 = 77.0;
const ON_STICK: f32 = 84.0;
/// The buttons round a stick: from this far from its middle to this far, a
/// little further while pressed, and further again for a finger.
const PIECE: [f32; 2] = [86.0, 176.0];
const SWELL: f32 = 8.0;
const REACH: f32 = 26.0;
/// Pushed this far, a thumb on a stick has slid onto the button there.
const SLID: f32 = 116.0;
/// How far from its screen edge and the bottom each stick's middle is.
const REST: Vec2 = Vec2::new(196.0, 168.0);
/// The hotbar: how wide a slot is, from one to the next, and how far its
/// bottom is from the screen's. The bag is its tenth.
pub const SLOT: f32 = 70.0;
pub const PITCH: f32 = 76.0;
pub const SLOTS_UP: f32 = 10.0;
/// Holding Sneak this long lets go of it with the finger; a tap keeps it.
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

mod glass;
pub use glass::next as next_glass;

static ON: AtomicBool = AtomicBool::new(cfg!(target_os = "android"));

/// Whether the game is played by touch.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// How much higher things over the hotbar stand, since its slots are bigger.
pub fn up() -> f32 {
    if on() { 16.0 } else { 0.0 }
}

/// What a button on the screen is called, for prompts ("Use" to ride).
pub fn label(action: &str) -> Option<&'static str> {
    Some(match action {
        "break" => "Break",
        "place" => "Place",
        "interact" => "Use",
        "jump" => "Jump",
        "crouch" => "Sneak",
        "sprint" => "Run",
        "inside" => "Look inside",
        "blocks" => "Bag",
        "map" => "Map",
        "chat" => "Chat",
        "pause" => "Menu",
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Jump,
    Break,
    /// Puts down what's in hand, or uses it or what's ahead: it says which.
    Do,
    Sneak,
    Run,
    Menu,
    Bag,
    Map,
    Chat,
    /// Beside the name of what's ahead: Look inside, or Use.
    Name,
}

/// Where a button is.
#[derive(Clone, Copy, Debug)]
enum Spot {
    /// Round a stick's middle, between two angles (0 to the right, 90 up).
    Piece(Vec2, [f32; 2]),
    Round(Vec2, f32),
    Box(Rect),
}

impl Spot {
    /// How far outside it a finger is (less than 0 inside).
    fn off(&self, p: Vec2) -> f32 {
        match *self {
            Spot::Piece(c, [a, b]) => glass::piece_at(p - c, [PIECE[0], PIECE[1] + REACH], [a - 3.0, b + 3.0]),
            Spot::Round(c, r) => c.distance(p) - r - 8.0,
            Spot::Box(r) => (p - p.clamp(r.min, r.max)).length() - 8.0,
        }
    }

    /// The middle of what's drawn.
    fn mid(&self) -> Vec2 {
        match *self {
            Spot::Piece(c, [a, b]) => {
                let m = ((a + b) / 2.0).to_radians();
                c + Vec2::new(m.cos(), -m.sin()) * (PIECE[0] + PIECE[1]) / 2.0
            }
            Spot::Round(c, _) => c,
            Spot::Box(r) => r.center(),
        }
    }
}

/// What the one button for using and putting down would do now.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Doing {
    word: &'static str,
    /// What's in hand, if that's what it's done with.
    thing: Option<Thing>,
    /// Puts down or uses what's in hand, as Place does, rather than using
    /// what's ahead, as Use does.
    place: bool,
}

/// Which buttons there are at the moment.
#[derive(Clone, Copy, Default, Debug)]
struct View {
    doing: Option<Doing>,
    /// The button beside a name, and whether it looks inside or uses.
    name: Option<(Rect, bool)>,
    /// The minimap shows, or else a button in its place opens the map.
    mini: bool,
    no_map: bool,
}

impl Button {
    const PIECES: [Button; 5] = [Button::Jump, Button::Break, Button::Do, Button::Sneak, Button::Run];
    const ALL: [Button; 10] = [Button::Jump, Button::Break, Button::Do, Button::Sneak, Button::Run, Button::Menu, Button::Bag, Button::Map, Button::Chat, Button::Name];

    /// Where it is on a screen this big, if it's there.
    fn spot(self, win: Vec2, view: &View) -> Option<Spot> {
        let [left, right] = rests(win);
        Some(match self {
            Button::Break => Spot::Piece(right, [34.0, 92.0]),
            Button::Do => Spot::Piece(right, [97.0, 151.0]),
            Button::Jump => Spot::Piece(right, [156.0, 210.0]),
            Button::Run => Spot::Piece(left, [58.0, 122.0]),
            Button::Sneak => Spot::Piece(left, [-28.0, 34.0]),
            Button::Menu => Spot::Round(Vec2::new(50.0, 46.0), 28.0),
            Button::Chat => Spot::Round(Vec2::new(116.0, 46.0), 28.0),
            Button::Bag => Spot::Box(slot(win, 9)),
            Button::Map if view.no_map => return None,
            Button::Map if view.mini => Spot::Round(Vec2::new(win.x - 16.0 - crate::map::mini() / 2.0, 12.0 + crate::map::mini() / 2.0), crate::map::mini() / 2.0),
            Button::Map => Spot::Round(Vec2::new(win.x - 50.0, 46.0), 28.0),
            Button::Name => Spot::Box(view.name?.0),
        })
    }

    /// The button under a finger, with a little room round each.
    fn at(win: Vec2, p: Vec2, view: &View) -> Option<Button> {
        let off = |b: &Button| b.spot(win, view).map_or(f32::MAX, |s| s.off(p));
        // with nothing to use or put down, that button isn't there
        Button::ALL.into_iter().filter(|b| *b != Button::Do || view.doing.is_some()).filter(|b| off(b) <= 0.0).min_by(|a, b| off(a).total_cmp(&off(b)))
    }
}

/// Where the sticks rest: Move, then Look. On a squarer screen they're nearer
/// the hotbar's ends, so they're higher.
fn rests(win: Vec2) -> [Vec2; 2] {
    let y = win.y - REST.y - ((1400.0 - win.x) * 0.15).clamp(0.0, 60.0);
    [Vec2::new(REST.x, y), Vec2::new(win.x - REST.x, y)]
}

/// Where a slot of the hotbar is; the tenth is the bag.
fn slot(win: Vec2, n: usize) -> Rect {
    let min = Vec2::new(win.x / 2.0 - (10.0 * PITCH - 6.0) / 2.0 + n as f32 * PITCH, win.y - SLOTS_UP - SLOT);
    Rect::from_corners(min, min + SLOT)
}

/// The hotbar slot under a finger.
fn slot_at(win: Vec2, p: Vec2) -> Option<usize> {
    let x = p.x - slot(win, 0).min.x + 3.0;
    (p.y > win.y - SLOTS_UP - SLOT - 8.0 && x >= 0.0 && x < 9.0 * PITCH).then_some((x / PITCH) as usize)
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
    /// What's on the screen to press, as last drawn.
    view: View,
    /// What Do does for as long as it's held: what it did when pressed.
    doing: Option<Doing>,
    /// Crouching since a tap on Sneak, until another, and how long a finger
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
                } else if let Some(b) = Button::at(win, p, &self.view) {
                    self.press(b);
                    Job::Press(b)
                } else if let Some(s) = slot_at(win, p) {
                    self.slot = Some(s);
                    Job::Idle
                } else if p.x < win.x * 0.42 && self.stick_at().is_none() {
                    let rest = rests(win)[0];
                    Job::Stick(if rest.distance(p) <= ON_STICK { rest } else { p })
                } else if rests(win)[1].distance(p) <= ON_STICK && self.turn_at().is_none() {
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
                // a thumb pushed out from the Look stick onto Break or the one
                // beside it presses that, and aims with it from there; not
                // onto Jump, which is where turning left goes
                if let Job::Turn(from) = *job {
                    if from.distance(t.position) > SLID {
                        if let Some(b) = Button::at(win, t.position, &self.view).filter(|b| matches!(b, Button::Break | Button::Do)) {
                            *job = Job::Press(b);
                            self.press(b);
                            return None;
                        }
                    }
                }
                let (job, _) = self.down.get_mut(&t.id)?;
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

    fn press(&mut self, b: Button) {
        self.pressed.push(b);
        if b == Button::Do {
            self.doing = self.view.doing;
        }
    }

    /// Whether the Move stick is pushed out onto Run, which starts a run
    /// without lifting the thumb.
    fn pushed_to_run(&self) -> bool {
        let Some(Spot::Piece(_, angles)) = Button::Run.spot(Vec2::ZERO, &self.view) else { return false };
        self.stick_at().is_some_and(|(from, at)| from.distance(at) > SLID && glass::piece_at(at - from, [PIECE[0], 1000.0], angles) <= 0.0)
    }

    /// Whether the player crouches: while a finger is on Sneak, and after a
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
    let place = f.doing.is_some_and(|d| d.place);
    c.place_held |= held(Button::Do) && place;
    c.interact_held |= held(Button::Do) && !place || held(Button::Name) && f.view.name.is_some_and(|n| !n.1);
    c.sprint |= held(Button::Run);
    let on = held(Button::Sneak);
    if f.pushed_to_run() {
        c.sprint = true;
        c.sprint_pressed |= !me.sprint;
    }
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
            Button::Do if place => c.place_pressed = true,
            Button::Do => c.interact = true,
            Button::Name if f.view.name.is_some_and(|n| n.1) => c.look_inside = true,
            Button::Name => c.interact = true,
            Button::Run => c.sprint_pressed = true,
            Button::Menu => c.pause = true,
            Button::Bag => c.blocks = true,
            Button::Map => c.map = true,
            Button::Chat => c.chat = true,
            Button::Sneak => {}
        }
    }
}

/// Blocks of the game's own that creations answer Use on, with nothing else
/// about them to say so.
const ANSWERS: [&str; 6] = ["Clay pot", "Old chest", "Brazier", "Hay", "Bookshelf", "Fern"];

/// What the one button for using and putting down would do, in the order
/// `game::interact` and `player::build` go through it.
fn doing(me: &crate::player::Me, herd: &crate::creatures::Herd, settings: &Settings, carrying: bool, low: bool) -> Option<Doing> {
    use crate::{blocks, items};
    let uses = |word| Some(Doing { word, thing: None, place: false });
    let held = me.held(settings.survival);
    if settings.spectator {
        return None;
    }
    if me.riding.is_some() {
        return uses("Get off");
    }
    if carrying || me.aim_arch.is_some() {
        return uses("Use");
    }
    if me.aim_player.is_some() {
        return me.aim_ai.as_ref().and_then(|_| uses("Talk"));
    }
    if let Some(b) = me.aim_body.and_then(|id| herd.bodies.get(&id)) {
        return uses(match () {
            _ if low && b.hitch.is_some() => "Unhitch",
            _ if low && (b.hitch_front.is_some() || b.hitch_back.is_some()) => "Hitch",
            _ if b.rideable && b.rider.is_none() => "Ride",
            _ => "Use",
        });
    }
    let own = items::is_item(held);
    if me.water.is_some() && own {
        return uses("Use").map(|d| Doing { thing: Some(held), ..d });
    }
    let block = items::block(held).filter(|_| held != 0);
    if let Some(hit) = me.target {
        let b = blocks::block(hit.id);
        if blocks::is_seat(hit.id) && !low {
            return uses("Sit");
        }
        if let Some(verb) = blocks::use_verb(b.name).filter(|_| !low) {
            return uses(verb);
        }
        if block.is_some() {
            return Some(Doing { word: "Place", thing: Some(held), place: true });
        }
        if items::is_seed(held) {
            return Some(Doing { word: "Plant", thing: Some(held), place: true });
        }
        // some things are for the block ahead rather than the hand
        let name = items::name(held);
        if own && [" hoe", "ucket", " can", "lint and steel", "Ember", "Shears", "ickle", "laque"].iter().any(|w| name.ends_with(w)) {
            return Some(Doing { word: "Use", thing: Some(held), place: false });
        }
        if answers(b) {
            return uses("Use");
        }
    }
    // what only digs and hits has Break
    let digs = [" pickaxe", " axe", " shovel", " sword"].iter().any(|w| items::name(held).ends_with(w));
    // (sneaking, what's in hand is only used by Use)
    (own && !digs).then_some(Doing { word: "Use", thing: Some(held), place: !low })
}

/// Whether a creation may do something when this block's used.
fn answers(b: &crate::blocks::Block) -> bool {
    b.kin != 0 || ANSWERS.contains(&b.name)
}

/// What Break does with this in hand, and whether to show the thing itself.
fn breaks(name: &str, at_someone: bool) -> (&'static str, bool) {
    let tool = [("pickaxe", "Mine"), ("axe", "Chop"), ("shovel", "Dig")].into_iter().find(|t| name.ends_with(t.0));
    match tool {
        _ if at_someone => ("Hit", tool.is_some() || name.ends_with("sword")),
        Some((_, word)) => (word, true),
        None => ("Break", name.ends_with("sword")),
    }
}

/// All the controls, over the HUD.
#[derive(Component)]
struct Pad;
/// A piece of a ring: its glass, what's on it in the middle, and its word.
#[derive(Component)]
struct Piece(Button);
#[derive(Component)]
struct Mark(Button);
#[derive(Component)]
struct Word(Button);
/// Menu, Chat and Map: round, with a mark in them.
#[derive(Component)]
struct Dot(Button);
/// A stick: its ring, or the knob in it.
#[derive(Component)]
struct StickPart {
    look: bool,
    knob: bool,
}
/// How far digging has got, along the outside of Break.
#[derive(Component)]
struct DigDot(usize);
const DIG_DOTS: usize = 17;
/// The button beside a name, its word, and its mark.
#[derive(Component)]
pub struct NameButton;
#[derive(Component)]
struct NameWord;

/// The pictures the controls are made of.
#[derive(Resource, Default)]
struct Pictures {
    /// Which glass the pieces were made of.
    made: String,
    /// Each piece as it is, and pressed.
    pieces: Vec<[Handle<Image>; 2]>,
    marks: std::collections::HashMap<&'static str, Handle<Image>>,
}

impl Pictures {
    fn make(&mut self, setting: &str, images: &mut Assets<Image>) {
        if self.made == setting {
            return;
        }
        self.made = setting.to_string();
        self.pieces = Button::PIECES
            .iter()
            .map(|b| {
                let Some(spot @ Spot::Piece(c, angles)) = b.spot(Vec2::ZERO, &View::default()) else { return default() };
                [false, true].map(|lit| images.add(glass::piece([PIECE[0], PIECE[1] + if lit { SWELL } else { 0.0 }], angles, spot.mid() - c, glass::of(setting), lit)))
            })
            .collect();
    }
}

fn round(at: Vec2, r: f32) -> Node {
    Node { border: UiRect::all(px(2.4)), border_radius: BorderRadius::all(px(r)), ..square(at, r) }
}

fn square(at: Vec2, r: f32) -> Node {
    Node { position_type: PositionType::Absolute, left: px(at.x - r), top: px(at.y - r), width: px(r * 2.0), height: px(r * 2.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }
}

/// The dark line round a white one.
fn rim(edge: f32) -> Outline {
    Outline::new(px(1.3), px(0), glass::EDGE.with_alpha(edge * 0.5))
}

fn spawn(mut commands: Commands, fonts: Res<Fonts>, mut images: ResMut<Assets<Image>>, names: Query<Entity, With<NameButton>>) {
    let mut pictures = Pictures::default();
    for (name, lines) in glass::MARKS {
        pictures.marks.insert(name, images.add(glass::mark(lines)));
    }
    let marks = &pictures.marks;
    let font = |size| TextFont { font: fonts.lines.clone().into(), font_size: FontSize::Px(size), ..default() };
    commands.spawn((Pad, Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, ..default() }, Pickable::IGNORE, Visibility::Hidden)).with_children(|p| {
        for b in Button::PIECES {
            p.spawn((Piece(b), ImageNode::default(), square(Vec2::ZERO, 1.0), Pickable::IGNORE)).with_children(|t| {
                t.spawn((Mark(b), ImageNode::default(), Node::default(), Pickable::IGNORE));
                t.spawn((Node { position_type: PositionType::Absolute, top: px(glass::PIECE / 2.0 + 18.0), width: percent(100), justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE)).with_child((Word(b), Text::new(""), font(20.0), TextColor(glass::INK), crate::map::shadow(), Pickable::IGNORE));
            });
        }
        for n in 0..DIG_DOTS {
            p.spawn((DigDot(n), square(Vec2::ZERO, 1.0), BackgroundColor(Color::NONE), Pickable::IGNORE));
        }
        for look in [false, true] {
            for knob in [false, true] {
                p.spawn((StickPart { look, knob }, round(Vec2::ZERO, 1.0), BorderColor::default(), BackgroundColor(Color::NONE), rim(1.0), Pickable::IGNORE));
            }
        }
        for (b, name) in [(Button::Menu, "menu"), (Button::Chat, "chat"), (Button::Map, "map")] {
            p.spawn((Dot(b), round(Vec2::ZERO, 1.0), BorderColor::default(), BackgroundColor(Color::NONE), rim(1.0), Pickable::IGNORE)).with_child((ImageNode::new(marks[name].clone()), Node { width: px(29.0 * glass::ROOM), ..default() }, Pickable::IGNORE));
        }
        p.spawn((Dot(Button::Bag), square(Vec2::ZERO, 1.0), BorderColor::default(), BackgroundColor(Color::NONE), rim(1.0), Pickable::IGNORE)).with_children(|t| {
            t.spawn((ImageNode::new(marks["bag"].clone()), Node { width: px(38.0 * glass::ROOM), margin: UiRect::bottom(px(15)), ..default() }, Pickable::IGNORE));
            t.spawn((Node { position_type: PositionType::Absolute, bottom: px(1), ..default() }, Text::new("Bag"), font(16.0), TextColor(glass::INK), crate::map::shadow(), Pickable::IGNORE));
        });
    });
    for e in &names {
        commands.entity(e).with_children(|n| {
            n.spawn((ImageNode::new(marks["look"].clone()), Node { width: px(24.0 * glass::ROOM), ..default() }, Pickable::IGNORE));
            n.spawn((NameWord, Text::new(""), font(19.0), TextColor(glass::INK), crate::map::shadow(), Pickable::IGNORE));
        });
    }
    commands.insert_resource(pictures);
}

/// The button beside a name, for the HUD's row (`ui::spawn_hud`).
pub fn name_button() -> impl Bundle {
    (
        NameButton,
        Node { display: Display::None, height: px(48), padding: UiRect::axes(px(16), px(0)), column_gap: px(6), align_items: AlignItems::Center, border: UiRect::all(px(2.4)), border_radius: BorderRadius::all(px(24)), ..default() },
        BorderColor::default(),
        BackgroundColor(Color::NONE),
        rim(1.0),
        Pickable::IGNORE,
    )
}

/// Works out which buttons there are.
#[allow(clippy::too_many_arguments)]
fn look(
    mut f: ResMut<Fingers>,
    (focus, info, settings, me, herd, net): (Res<Focus>, Res<WorldInfo>, Res<Settings>, Res<crate::player::Me>, Res<crate::creatures::Herd>, Res<crate::net::Net>),
    mut names: Query<(&mut Node, &ComputedNode, &UiGlobalTransform), With<NameButton>>,
    mut words: Query<&mut Text, With<NameWord>>,
) {
    if !focus.playing() || !info.in_world {
        return;
    }
    let low = f.low || f.holds(Button::Sneak);
    let doing = doing(&me, &herd, &settings, net.carried.contains_key(&net.my_id), low);
    let inside = me.riding.is_none() && me.aim_player.is_none() && me.aim_body.is_some();
    // a block in hand is put down against what could have been used instead
    let uses = doing.is_some_and(|d| d.place) && me.aim_body.is_none() && me.target.is_some_and(|h| { let b = crate::blocks::block(h.id); crate::blocks::use_verb(b.name).is_some() || answers(b) });
    let shows = !info.hides("prompts") && !settings.spectator && (inside || uses);
    let mut name = None;
    if let Ok((mut node, size, at)) = names.single_mut() {
        let k = size.inverse_scale_factor;
        if shows && size.size().x > 1.0 {
            name = Some((Rect::from_center_size(at.translation * k, size.size() * k), inside));
        }
        let want = if shows { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    if let Ok(mut t) = words.single_mut() {
        t.set_if_neq(Text::new(if inside { "Look inside" } else { "Use" }));
    }
    f.view = View { doing, name, mini: crate::map::mini_shows(&settings, &info), no_map: info.no_map || info.map_off };
}

/// Lays the controls out for the screen, and shows what's held and what each
/// would do.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn draw(
    (f, focus, info, me, herd, settings, atlas): (Res<Fingers>, Res<Focus>, Res<WorldInfo>, Res<crate::player::Me>, Res<crate::creatures::Herd>, Res<Settings>, Res<crate::textures::BlockAtlas>),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut pictures: ResMut<Pictures>,
    mut images: ResMut<Assets<Image>>,
    mut root: Query<&mut Visibility, With<Pad>>,
    mut pieces: ParamSet<(Query<(&Piece, &mut Node, &mut ImageNode)>, Query<(&Mark, &mut Node, &mut ImageNode)>, Query<(&Word, &mut Text)>, Query<(&DigDot, &mut Node, &mut BackgroundColor)>)>,
    mut glasses: Query<(AnyOf<(&StickPart, &Dot, &NameButton)>, &mut Node, &mut BorderColor, &mut BackgroundColor, &mut Outline), (Without<Piece>, Without<Mark>, Without<DigDot>)>,
) {
    let (Ok(win), Ok(mut vis)) = (windows.single().map(|w| w.size()), root.single_mut()) else { return };
    let show = info.in_world && focus.playing();
    vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    if !show {
        return;
    }
    pictures.make(&settings.touch_glass, &mut images);
    let g = glass::of(&settings.touch_glass);
    // Run and Sneak stay lit while they're on
    let lit = |b| f.holds(b) || b == Button::Run && me.sprint || b == Button::Sneak && f.low;
    // what it does stays on the button while it's held
    let doing = if f.holds(Button::Do) { f.doing } else { f.view.doing };
    let held = me.held(settings.survival);
    let someone = me.aim_player.is_some() || me.aim_body.is_some_and(|id| herd.bodies.contains_key(&id));
    let (break_word, tool) = breaks(crate::items::name(held), someone);
    for (p, mut node, mut img) in &mut pieces.p0() {
        let Some(spot) = p.0.spot(win, &f.view) else { continue };
        let mut n = square(spot.mid(), glass::PIECE / 2.0);
        if p.0 == Button::Do && doing.is_none() {
            n.display = Display::None;
        }
        node.set_if_neq(n);
        let which = Button::PIECES.iter().position(|b| *b == p.0).unwrap_or(0);
        let want = &pictures.pieces[which][lit(p.0) as usize];
        if img.image != *want {
            img.image = want.clone();
        }
    }
    for (m, mut node, mut img) in &mut pieces.p1() {
        let (mark, thing, size) = match m.0 {
            Button::Break => (if someone { "pow" } else { "pick" }, tool.then_some(held), 48.0),
            Button::Do => ("hand", doing.and_then(|d| d.thing), 50.0),
            Button::Jump => ("jump", None, 50.0),
            Button::Run => ("run", None, 50.0),
            _ => (if f.low { "stand" } else { "sneak" }, None, 50.0),
        };
        let icon = thing.and_then(|t| atlas.thing_icon(t));
        let size = if icon.is_some() { 56.0 } else { size * glass::ROOM };
        let want = icon.unwrap_or_else(|| pictures.marks[mark].clone());
        if img.image != want {
            img.image = want;
        }
        node.set_if_neq(Node { width: px(size), height: px(size), margin: UiRect::bottom(px(24)), ..default() });
    }
    for (w, mut t) in &mut pieces.p2() {
        t.set_if_neq(Text::new(match w.0 {
            Button::Break => break_word,
            Button::Do => doing.map_or("", |d| d.word),
            Button::Jump => "Jump",
            Button::Run => "Run",
            _ if f.low => "Stand",
            _ => "Sneak",
        }));
    }
    let dug = me.breaking.map(|b| b.1);
    let [_, right] = rests(win);
    for (d, mut node, mut bg) in &mut pieces.p3() {
        let along = d.0 as f32 / (DIG_DOTS - 1) as f32;
        let a = (89.0 - 52.0 * along).to_radians();
        let mut n = square(right + Vec2::new(a.cos(), -a.sin()) * (PIECE[1] + SWELL + 13.0), 3.5);
        n.border_radius = BorderRadius::all(px(3.5));
        if dug.is_none() {
            n.display = Display::None;
        }
        node.set_if_neq(n);
        bg.set_if_neq(BackgroundColor(if dug.is_some_and(|p| p > along) { glass::INK } else { glass::EDGE.with_alpha(0.4) }));
    }
    for ((stick, dot, name), mut node, mut line, mut bg, mut outline) in &mut glasses {
        let (mut edge, mut colour, mut fill) = (g.edge, Color::WHITE, glass::DARK.with_alpha(g.tint));
        let mut on = false;
        let shape = if let Some(part) = stick {
            let rest = rests(win)[part.look as usize];
            let held = if part.look { f.turn_at() } else { f.stick_at() };
            let (from, at) = held.unwrap_or((rest, rest));
            if part.knob {
                edge = (g.edge + 0.2).min(1.0);
                colour = if held.is_some() { glass::MINT } else { Color::WHITE };
                fill = colour.with_alpha(g.knob + if held.is_some() { 0.12 } else { 0.0 });
                round(from + ((at - from) / STICK).clamp_length_max(1.0) * KNOB, 33.0)
            } else {
                edge = g.edge * 0.62;
                fill = glass::DARK.with_alpha(g.tint * 0.8);
                round(from, RING)
            }
        } else if let Some(d) = dot {
            on = f.holds(d.0);
            match d.0.spot(win, &f.view) {
                // the minimap is its own button
                Some(Spot::Round(..)) if d.0 == Button::Map && f.view.mini => Node { display: Display::None, ..default() },
                Some(Spot::Round(c, r)) => round(c, r),
                Some(Spot::Box(r)) => {
                    edge = g.edge * 0.7;
                    fill = glass::DARK.with_alpha(g.tint + 0.06);
                    Node { display: if me.no_hotbar() { Display::None } else { Display::Flex }, border: UiRect::all(px(2.4)), border_radius: BorderRadius::all(px(18)), ..square(r.center(), SLOT / 2.0) }
                }
                _ => Node { display: Display::None, ..default() },
            }
        } else {
            on = name.is_some() && f.holds(Button::Name);
            node.clone()
        };
        if on {
            (edge, colour, fill) = (1.0, glass::MINT, glass::MINT.with_alpha(0.34));
        }
        node.set_if_neq(shape);
        line.set_if_neq(BorderColor::all(colour.with_alpha(edge)));
        bg.set_if_neq(BackgroundColor(fill));
        outline.set_if_neq(rim(edge));
    }
}

/// How a slot of the hotbar looks: its edge, what's behind it and the line
/// round it (`ui::update_hud`).
pub fn slot_look(settings: &Settings, chosen: bool) -> (Color, Color, Outline) {
    let g = glass::of(&settings.touch_glass);
    if chosen {
        (glass::MINT, glass::MINT.with_alpha(0.24), rim(1.0))
    } else {
        (Color::WHITE.with_alpha(g.edge * 0.7), glass::DARK.with_alpha(g.tint + 0.06), rim(g.edge * 0.7))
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

/// The systems that draw the controls, for the test that Bevy takes them.
#[cfg(test)]
pub fn check(mut with: impl FnMut(&mut dyn bevy::ecs::system::System<In = (), Out = ()>)) {
    with(&mut IntoSystem::into_system(spawn));
    with(&mut IntoSystem::into_system(look));
    with(&mut IntoSystem::into_system(draw));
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
        .add_systems(Startup, spawn.after(crate::ui::spawn_hud))
        .add_systems(PreUpdate, fingers.before(bevy::input::InputSystems))
        .add_systems(Update, controls.after(crate::input::read).before(crate::keyboard::input))
        .add_systems(Update, away.before(crate::ui::menu_input))
        .add_systems(Update, (scroll, carry).after(controls).before(crate::ui::menu_input))
        .add_systems(Update, (look, draw).chain().after(crate::Sim));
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

    const PLACE: Doing = Doing { word: "Place", thing: None, place: true };

    /// Everything there can be to press.
    fn full() -> View {
        View { doing: Some(PLACE), name: Some((Rect::new(900.0, 74.0, 1040.0, 122.0), true)), mini: true, no_map: false }
    }

    fn mid(b: Button) -> Vec2 {
        b.spot(WIN, &full()).unwrap().mid()
    }

    /// A 4:3 tablet, 16:10, 16:9 and long phones.
    const WIDE: [f32; 5] = [960.0, 1152.0, 1280.0, 1600.0, 1680.0];

    /// Spots along the edge of what's drawn of a button.
    fn edge(spot: Spot) -> Vec<Vec2> {
        match spot {
            Spot::Piece(c, [a, b]) => (0..=8).flat_map(|i| {
                let t = (a + (b - a) * i as f32 / 8.0).to_radians();
                PIECE.map(|r| c + Vec2::new(t.cos(), -t.sin()) * r)
            }).collect(),
            Spot::Round(c, r) => (0..16).map(|i| c + Vec2::from_angle(i as f32 * 0.3927) * r).collect(),
            Spot::Box(r) => vec![r.min, r.max, Vec2::new(r.min.x, r.max.y), Vec2::new(r.max.x, r.min.y)],
        }
    }

    #[test]
    fn touch_buttons_fit_and_never_overlap() {
        for w in WIDE {
            let win = Vec2::new(w, 720.0);
            for view in [View { name: None, ..full() }, View { name: None, mini: false, ..full() }] {
                for a in Button::ALL {
                    let Some(spot) = a.spot(win, &view) else { continue };
                    assert_eq!(Button::at(win, spot.mid(), &view), Some(a), "on a {w} wide screen");
                    for p in edge(spot) {
                        assert!(p.x >= 0.0 && p.y >= 0.0 && p.x <= win.x && p.y <= win.y, "{a:?} is off a {w} wide screen");
                        assert!(p.y < win.y - SLOTS_UP - SLOT - 6.0 || a == Button::Bag || slot_at(win, p).is_none(), "{a:?} is over the hotbar on a {w} wide screen");
                        for b in Button::ALL.into_iter().filter(|b| *b != a) {
                            let drawn = match b.spot(win, &view) {
                                Some(Spot::Piece(c, angles)) => glass::piece_at(p - c, PIECE, angles),
                                Some(Spot::Round(c, r)) => c.distance(p) - r,
                                Some(Spot::Box(r)) => (p - p.clamp(r.min, r.max)).length() - 0.1,
                                None => 1.0,
                            };
                            assert!(drawn > 0.0, "{a:?} and {b:?} overlap on a {w} wide screen");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_button_with_nothing_to_do_is_not_there() {
        let mut f = Fingers::default();
        let at = mid(Button::Do);
        f.hear(&touch(TouchPhase::Started, 1, at.x, at.y), WIN, &Screen::Playing);
        assert!(f.pressed.is_empty() && f.turn_at().is_none());
        f.view = full();
        f.hear(&touch(TouchPhase::Started, 2, at.x, at.y), WIN, &Screen::Playing);
        assert!(f.holds(Button::Do) && f.doing == Some(PLACE));
        // what it was pressed for is what it does until it's let go
        f.view.doing = None;
        assert_eq!(f.doing, Some(PLACE));
    }

    #[test]
    fn a_thumb_slides_from_look_onto_break_but_not_jump() {
        let look = rests(WIN)[1];
        for (to, b, pressed) in [(mid(Button::Break), Button::Break, true), (mid(Button::Do), Button::Do, true), (mid(Button::Jump), Button::Jump, false)] {
            let mut f = Fingers { view: full(), ..default() };
            f.hear(&touch(TouchPhase::Started, 1, look.x, look.y), WIN, &Screen::Playing);
            f.hear(&touch(TouchPhase::Moved, 1, to.x, to.y), WIN, &Screen::Playing);
            assert_eq!(f.holds(b), pressed, "{b:?}");
            assert_eq!(f.look_stick() == Vec2::ZERO, pressed, "the view keeps still on it");
            f.hear(&touch(TouchPhase::Moved, 1, to.x - 20.0, to.y), WIN, &Screen::Playing);
            assert_eq!(f.turned.x, if pressed { -20.0 } else { 0.0 }, "and goes on from there");
        }
    }

    #[test]
    fn pushing_move_out_onto_run_runs() {
        let mut f = Fingers::default();
        let at = rests(WIN)[0];
        f.hear(&touch(TouchPhase::Started, 1, at.x, at.y), WIN, &Screen::Playing);
        f.hear(&touch(TouchPhase::Moved, 1, at.x, at.y - 70.0), WIN, &Screen::Playing);
        assert!(!f.pushed_to_run() && f.stick() == Vec2::Y);
        f.hear(&touch(TouchPhase::Moved, 1, at.x, at.y - 130.0), WIN, &Screen::Playing);
        assert!(f.pushed_to_run() && f.stick() == Vec2::Y);
        f.hear(&touch(TouchPhase::Moved, 1, at.x + 130.0, at.y), WIN, &Screen::Playing);
        assert!(!f.pushed_to_run());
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
        for w in WIDE {
            let win = Vec2::new(w, 720.0);
            let [left, right] = rests(win);
            assert!(right.x - left.x > 6.0 * STICK, "{w}");
            for at in [left, right] {
                assert!(at.y + RING < win.y - SLOTS_UP - SLOT, "a stick is over the hotbar on a {w} wide screen");
                assert_eq!(Button::at(win, at, &full()), None);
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
        let at = mid(Button::Break);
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
        let at = mid(Button::Break);
        f.hear(&touch(TouchPhase::Started, 1, at.x, at.y), WIN, &Screen::Playing);
        f.turn_over(false);
        assert!(!f.holds(Button::Break) && f.pressed.is_empty());
        assert!(f.hear(&touch(TouchPhase::Ended, 1, at.x, at.y), WIN, &Screen::Pause).is_none(), "nor is it a tap in the menu");
    }

    #[test]
    fn hotbar_slots_are_where_they_are_drawn() {
        assert_eq!(slot_at(WIN, slot(WIN, 0).center()), Some(0));
        assert_eq!(slot_at(WIN, slot(WIN, 8).center()), Some(8));
        assert_eq!(slot_at(WIN, slot(WIN, 9).center()), None, "the bag");
        assert_eq!(slot_at(WIN, slot(WIN, 0).center() - Vec2::X * PITCH), None);
        // nine with 6 between them, moved over by half the bag's place (`ui::spawn_hud`)
        assert_eq!(slot(WIN, 0).min.x, (WIN.x - PITCH) / 2.0 - (9.0 * PITCH - 6.0) / 2.0);
        assert_eq!(slot(WIN, 0).max.y, WIN.y - SLOTS_UP);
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
