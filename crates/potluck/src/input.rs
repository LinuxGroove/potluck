//! The player's controls as actions, from a pad or a keyboard and mouse,
//! read once a frame so the rest of the game never asks which device.

use bevy::input::gamepad::Gamepad;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::input::ButtonState;
use bevy::prelude::*;

use crate::creations::{ActionDef, Library};
use crate::creatures::Herd;
use crate::player::Me;
use crate::settings::Settings;

/// Pad buttons a creation's action can ask for. B, Menu, View and the
/// sticks stay the game's, so B always gets you off a ride.
pub const PAD_BUTTONS: &[(&str, GamepadButton)] = &[
    ("A", GamepadButton::South),
    ("X", GamepadButton::West),
    ("Y", GamepadButton::North),
    ("LB", GamepadButton::LeftTrigger),
    ("RB", GamepadButton::RightTrigger),
    ("LT", GamepadButton::LeftTrigger2),
    ("RT", GamepadButton::RightTrigger2),
    ("Up", GamepadButton::DPadUp),
    ("Down", GamepadButton::DPadDown),
    ("Left", GamepadButton::DPadLeft),
    ("Right", GamepadButton::DPadRight),
];

/// Keys a creation's action can ask for: Space and the letters but W, A, S
/// and D. Shift, Esc, Tab and the number row stay the game's.
const KEYS: &[(&str, KeyCode)] = &[
    ("Space", KeyCode::Space),
    ("B", KeyCode::KeyB), ("C", KeyCode::KeyC), ("E", KeyCode::KeyE), ("F", KeyCode::KeyF), ("G", KeyCode::KeyG),
    ("H", KeyCode::KeyH), ("I", KeyCode::KeyI), ("J", KeyCode::KeyJ), ("K", KeyCode::KeyK), ("L", KeyCode::KeyL),
    ("M", KeyCode::KeyM), ("N", KeyCode::KeyN), ("O", KeyCode::KeyO), ("P", KeyCode::KeyP), ("Q", KeyCode::KeyQ),
    ("R", KeyCode::KeyR), ("T", KeyCode::KeyT), ("U", KeyCode::KeyU), ("V", KeyCode::KeyV), ("X", KeyCode::KeyX),
    ("Y", KeyCode::KeyY), ("Z", KeyCode::KeyZ),
];

/// Actions a creation can have.
pub const MAX_ACTIONS: usize = 8;

pub fn pad_ok(b: &str) -> bool {
    PAD_BUTTONS.iter().any(|(n, _)| *n == b)
}

pub fn key_ok(k: &str) -> bool {
    KEYS.iter().any(|(n, _)| *n == k)
}

/// What's wrong with one of a creation's actions, if anything.
pub fn action_problem(id: &str, a: &ActionDef) -> Option<String> {
    if id.is_empty() || id.len() > 24 || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Some(format!("an action's id is 1 to 24 small letters, numbers or _ (not \"{id}\")"));
    }
    if a.name.trim().is_empty() || a.name.chars().count() > 24 {
        return Some(format!("action {id} needs a name of 1 to 24 letters"));
    }
    if a.pad.is_empty() && a.keys.is_empty() {
        return Some(format!("action {id} needs a pad button or a key"));
    }
    if !a.pad.is_empty() && !pad_ok(&a.pad) {
        let all: Vec<&str> = PAD_BUTTONS.iter().map(|b| b.0).collect();
        return Some(format!("action {id} can't have the pad's {} (it can have: {})", a.pad, all.join(", ")));
    }
    if !a.keys.is_empty() && !key_ok(&a.keys) {
        return Some(format!("action {id} can't have the {} key (it can have Space or a letter but W, A, S and D)", a.keys));
    }
    None
}

/// How a button shows in prompts.
pub fn button_name(b: &str) -> String {
    match b {
        "Up" | "Down" | "Left" | "Right" => format!("D-pad {}", b.to_lowercase()),
        _ => b.to_string(),
    }
}

/// The creation whose actions are live for this player: the one whose
/// creature they ride, or the one that has their controls.
pub fn live_creation(me: &Me, herd: &Herd) -> Option<String> {
    me.riding.and_then(|id| herd.bodies.get(&id)).map(|b| b.creation.clone()).or_else(|| me.focus.clone())
}

#[derive(Resource, Default)]
pub struct Controls {
    /// x is right, y is forward, each -1..1.
    pub mv: Vec2,
    /// How far to turn this frame, in radians (x yaw, y pitch).
    pub look: Vec2,
    pub jump: bool,
    pub jump_pressed: bool,
    pub crouch: bool,
    pub sprint_pressed: bool,
    /// Sprint held down (for the hold-to-sprint setting).
    pub sprint: bool,
    pub break_held: bool,
    pub break_pressed: bool,
    /// A menu was up: its click isn't a swing or a block put down, until the
    /// buttons are let go.
    pub eat_clicks: bool,
    pub place_pressed: bool,
    /// Place (the right button) held, and A and X on a pad, for dragging
    /// things across the backpack.
    pub place_held: bool,
    pub accept_held: bool,
    pub interact_held: bool,
    pub hotbar_step: i32,
    pub hotbar_slot: Option<usize>,
    pub interact: bool,
    pub look_inside: bool,
    /// Every block to choose from (I, or a tap of Y in creative).
    pub blocks: bool,
    /// The block aimed at into your hand (the middle mouse button, creative).
    pub pick: bool,
    pub pause: bool,
    pub share: bool,
    pub camera: bool,
    /// Zoom held (C): the view narrows to see far (`render::zoom`).
    pub zoom: bool,
    /// The map (M, View), a waypoint where you are (B, D-pad down), the
    /// minimap's zoom (N, D-pad right) and chat (T or Enter, D-pad up).
    pub map: bool,
    /// The Goals screen (J).
    pub goals: bool,
    pub mark: bool,
    pub minimap: bool,
    pub chat: bool,
    /// A slash: chat, with one typed for a command.
    pub slash: bool,
    // menus
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub accept: bool,
    pub back: bool,
    /// Typed this frame (for code and address fields).
    pub typed: String,
    pub backspace: bool,
    /// The last thing pressed was on a pad (for prompts).
    pub pad: bool,
    /// A finger touched the screen this frame (a tap on a text field raises
    /// the keyboard on the screen).
    pub touched: bool,
    /// A pad is connected (a handheld): a click on a field there may be a
    /// finger that reached the game as a mouse click.
    pub handheld: bool,
    /// Right stick held left or right, for sliders.
    pub slide: f32,
    /// A menu's next page (1) or the one before (-1): RB and LB, or Tab and
    /// Shift+Tab.
    pub page: i32,
    /// Mouse wheel notches this frame (down is more), for scrolling menus.
    pub wheel: i32,
    /// By touch (`touch`): how far a finger dragged the map, how much two
    /// fingers spread over it (1 is not at all), and where one tapped it.
    pub drag: Vec2,
    pub pinch: f32,
    pub tap: Option<Vec2>,
    /// Q: throw away one of what's in hand (with Ctrl, all of it).
    pub drop: bool,
    stick_latch: bool,
    y_held: f32,
    /// Buttons a creation could ask for, held now and pressed this frame:
    /// `pad:X`, `key:F`.
    pub held: Vec<String>,
    pub just: Vec<String>,
    /// Every key and mouse button that went down this frame, by name, for
    /// choosing a new one for a control.
    pub raw: Vec<String>,
    /// Every pad button that went down this frame, by name, for choosing a
    /// new one for a control.
    pub raw_pad: Vec<String>,
    /// The creation whose actions are live, and its actions held now.
    pub live: Option<String>,
    pub actions: Vec<String>,
    /// Held actions that need nothing live (`always`), as (creation, action).
    pub always: Vec<(String, String)>,
}

pub fn read(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    pads: Query<&Gamepad>,
    touches: Option<Res<bevy::input::touch::Touches>>,
    mut typed: MessageReader<KeyboardInput>,
    mut back_held: Local<f32>,
    settings: Res<Settings>,
    time: Res<Time>,
    mut c: ResMut<Controls>,
    me: Res<Me>,
    herd: Res<Herd>,
    lib: Res<Library>,
    focus: Res<crate::ui::Focus>,
) {
    let dt = time.delta_secs();
    let y_held = c.y_held;
    let latch = c.stick_latch;
    let eat = c.eat_clicks;
    let pad_before = c.pad;
    *c = Controls::default();
    c.pad = pad_before;
    c.y_held = y_held;
    c.stick_latch = latch;
    c.eat_clicks = eat;
    c.handheld = pads.iter().next().is_some();
    c.touched = touches.is_some_and(|t| t.iter_just_pressed().next().is_some());

    // keyboard and mouse
    let kp = |code| keys.just_pressed(code);
    let mut mv = Vec2::ZERO;
    if settings.is_changed() {
        crate::keymap::install(&settings.keys);
        crate::keymap::install_pad(&settings.pad_keys);
    }
    let held_key = |id: &str| crate::keymap::down(id, &keys, &mouse, false);
    let just_key = |id: &str| crate::keymap::down(id, &keys, &mouse, true);
    if held_key("forward") { mv.y += 1.0 }
    if held_key("backward") { mv.y -= 1.0 }
    if held_key("right") { mv.x += 1.0 }
    if held_key("left") { mv.x -= 1.0 }
    let sens = 0.0022 * settings.mouse_sensitivity;
    let mut look = motion.delta * sens;
    if settings.invert_y {
        look.y = -look.y;
    }
    c.jump = held_key("jump");
    c.jump_pressed = just_key("jump");
    c.crouch = held_key("crouch");
    c.sprint_pressed = just_key("sprint");
    c.sprint = held_key("sprint");
    c.break_held = held_key("break");
    c.break_pressed = just_key("break");
    c.place_pressed = just_key("place");
    c.place_held = held_key("place");
    c.accept_held = keys.pressed(KeyCode::Enter) || keys.pressed(KeyCode::NumpadEnter);
    c.interact_held = held_key("interact");
    c.wheel = if scroll.delta.y > 0.0 { -1 } else if scroll.delta.y < 0.0 { 1 } else { 0 };
    if scroll.delta.y > 0.0 { c.hotbar_step -= 1 }
    if scroll.delta.y < 0.0 { c.hotbar_step += 1 }
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
    for (i, d) in digits.iter().enumerate() {
        if kp(*d) {
            c.hotbar_slot = Some(i);
        }
    }
    c.interact = just_key("interact");
    c.look_inside = just_key("inside");
    c.blocks = just_key("blocks");
    c.pick = just_key("pick");
    c.pause = kp(KeyCode::Escape);
    c.share = just_key("share");
    c.drop = just_key("drop");
    c.camera = just_key("camera");
    c.zoom = held_key("zoom");
    c.map = just_key("map");
    c.goals = just_key("goals");
    c.mark = just_key("mark");
    c.minimap = just_key("minimap");
    c.chat = just_key("chat") || kp(KeyCode::NumpadEnter);
    c.slash = kp(KeyCode::Slash) || kp(KeyCode::NumpadDivide);
    c.up = kp(KeyCode::ArrowUp);
    c.down = kp(KeyCode::ArrowDown);
    c.left = kp(KeyCode::ArrowLeft);
    c.right = kp(KeyCode::ArrowRight);
    c.accept = kp(KeyCode::Enter) || kp(KeyCode::NumpadEnter);
    c.back = kp(KeyCode::Escape);
    // holding Backspace repeats after a short wait
    c.backspace = kp(KeyCode::Backspace);
    if keys.pressed(KeyCode::Backspace) {
        *back_held += dt;
        if *back_held > 0.45 {
            *back_held -= 0.04;
            c.backspace = true;
        }
    } else {
        *back_held = 0.0;
    }
    if kp(KeyCode::Tab) {
        c.page += if c.crouch { -1 } else { 1 };
    }
    if keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() || motion.delta.length() > 2.0 {
        c.pad = false;
    }
    c.raw = crate::keymap::just_pressed(&keys, &mouse);
    for (name, code) in KEYS {
        if keys.pressed(*code) {
            c.held.push(format!("key:{name}"));
        }
        if keys.just_pressed(*code) {
            c.just.push(format!("key:{name}"));
        }
    }
    // Ctrl+V, Cmd+V and Shift+Insert paste
    let held = |a: KeyCode, b: KeyCode| keys.pressed(a) || keys.pressed(b);
    let modifier = held(KeyCode::ControlLeft, KeyCode::ControlRight) || held(KeyCode::SuperLeft, KeyCode::SuperRight);
    let pasting = modifier && kp(KeyCode::KeyV) || held(KeyCode::ShiftLeft, KeyCode::ShiftRight) && kp(KeyCode::Insert);
    if pasting {
        c.typed.push_str(&crate::clipboard::paste());
    }
    for ev in typed.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if pasting {
            // Ctrl+V's own letter isn't typed; the paste below is
        } else if let Key::Character(s) = &ev.logical_key {
            c.typed.push_str(s);
        } else if let Key::Space = &ev.logical_key {
            c.typed.push(' ');
        }
    }

    // pads
    for pad in &pads {
        let dead = |v: Vec2| if v.length() < 0.18 { Vec2::ZERO } else { v * ((v.length() - 0.18) / 0.82 / v.length()) };
        let ls = dead(pad.left_stick());
        let rs = dead(pad.right_stick());
        if ls != Vec2::ZERO {
            mv = ls;
        }
        if rs != Vec2::ZERO {
            // a curve so small moves aim finely and full tilt turns fast
            let speed = 3.2 * settings.stick_sensitivity;
            let mut d = Vec2::new(rs.x, -rs.y) * rs.length() * speed * dt;
            if settings.invert_y {
                d.y = -d.y;
            }
            look += d;
            c.slide = rs.x;
        }
        let p = |b| pad.pressed(b);
        let jp = |b| pad.just_pressed(b);
        // the game's own controls on the pad buttons the player chose
        let held_pad = |id: &str| crate::keymap::pad_down(id, pad, false);
        let just_pad = |id: &str| crate::keymap::pad_down(id, pad, true);
        c.jump |= held_pad("jump");
        c.jump_pressed |= just_pad("jump");
        c.crouch |= held_pad("crouch");
        c.sprint_pressed |= just_pad("sprint");
        c.sprint |= held_pad("sprint");
        // a trigger counts as held by how far it's pulled too (`pad_down`), so a
        // pad whose trigger doesn't reach the button threshold still digs
        c.break_held |= held_pad("break");
        c.break_pressed |= just_pad("break");
        c.place_pressed |= just_pad("place");
        c.place_held |= held_pad("place");
        c.accept_held |= p(GamepadButton::South);
        c.interact_held |= held_pad("interact");
        if jp(GamepadButton::LeftTrigger) { c.hotbar_step -= 1; c.page -= 1 }
        if jp(GamepadButton::RightTrigger) { c.hotbar_step += 1; c.page += 1 }
        c.interact |= just_pad("interact");
        c.pause |= jp(GamepadButton::Start);
        c.camera |= just_pad("camera");
        c.zoom |= held_pad("zoom");
        c.share |= just_pad("share");
        c.map |= just_pad("map");
        c.chat |= just_pad("chat");
        c.mark |= just_pad("mark");
        c.minimap |= just_pad("minimap");
        c.pick |= just_pad("pick");
        c.drop |= just_pad("drop");
        c.goals |= just_pad("goals");
        // Look inside and the backpack: on one button, a tap opens the backpack
        // (every block in creative) and a hold looks inside; on their own
        // buttons each is a press
        match (crate::keymap::pad_button("blocks"), crate::keymap::pad_button("inside")) {
            (Some(b), Some(i)) if b == i => {
                if p(b) {
                    c.y_held += dt;
                    if c.y_held >= 0.35 && c.y_held - dt < 0.35 {
                        c.look_inside = true;
                    }
                } else {
                    if c.y_held > 0.0 && c.y_held < 0.35 {
                        c.blocks = true;
                    }
                    c.y_held = 0.0;
                }
            }
            (b, i) => {
                c.y_held = 0.0;
                c.blocks |= b.is_some_and(|b| jp(b));
                c.look_inside |= i.is_some_and(|i| jp(i));
            }
        }
        // menus: the d-pad, or the left stick flicked (but on the map, where
        // the stick moves the map)
        c.up |= jp(GamepadButton::DPadUp);
        c.down |= jp(GamepadButton::DPadDown);
        c.left |= jp(GamepadButton::DPadLeft);
        c.right |= jp(GamepadButton::DPadRight);
        let raw = if focus.screen == crate::ui::Screen::Map { Vec2::ZERO } else { pad.left_stick() };
        if raw.length() > 0.6 {
            if !c.stick_latch {
                c.stick_latch = true;
                if raw.y.abs() > raw.x.abs() {
                    if raw.y > 0.0 { c.up = true } else { c.down = true }
                } else if raw.x > 0.0 {
                    c.right = true
                } else {
                    c.left = true
                }
            }
        } else if raw.length() < 0.3 {
            c.stick_latch = false;
        }
        for (name, b) in PAD_BUTTONS {
            if p(*b) {
                c.held.push(format!("pad:{name}"));
            }
            if jp(*b) {
                c.just.push(format!("pad:{name}"));
            }
        }
        c.raw_pad.extend(crate::keymap::pad_just_pressed(pad));
        c.accept |= jp(GamepadButton::South);
        c.back |= jp(GamepadButton::East);
        if pad.get_just_pressed().next().is_some() || ls != Vec2::ZERO || rs != Vec2::ZERO {
            c.pad = true;
        }
    }
    c.mv = if mv.length() > 1.0 { mv.normalize() } else { mv };
    c.look = look;
    eat_clicks(&mut c, focus.playing());
    if focus.playing() {
        claim(&mut c, live_creation(&me, &herd), &lib, &settings);
        claim_always(&mut c, &lib, &settings);
    }
    // POTLUCK_PADLOG=1: what the right trigger does on its way to digging,
    // one line each time any of it changes
    if std::env::var_os("POTLUCK_PADLOG").is_some() {
        for pad in &pads {
            let rt = pad.get(GamepadButton::RightTrigger2);
            let now = (
                rt.map(|v| (v * 100.0) as i32),
                pad.pressed(GamepadButton::RightTrigger2),
                crate::keymap::pad_down("break", pad, false),
                c.break_held,
                c.break_pressed,
                focus.playing(),
            );
            if padlog_last().replace(now) != Some(now) {
                eprintln!("padlog rt={:?} pressed={} pad_down={} break_held={} break_pressed={} playing={}", rt, now.1, now.2, now.3, now.4, now.5);
            }
        }
    }
}

/// The click (or trigger) that closed a menu stays the menu's: without this
/// the same press went on to punch or place in the world behind it.
pub fn eat_clicks(c: &mut Controls, playing: bool) {
    if !playing {
        c.eat_clicks = true;
    } else if c.eat_clicks {
        if c.break_held || c.break_pressed || c.place_held || c.place_pressed {
            (c.break_held, c.break_pressed, c.place_held, c.place_pressed) = (false, false, false, false);
        } else {
            c.eat_clicks = false;
        }
    }
}

type PadLog = (Option<i32>, bool, bool, bool, bool, bool);

fn padlog_last() -> std::sync::MutexGuard<'static, Option<PadLog>> {
    static LAST: std::sync::Mutex<Option<PadLog>> = std::sync::Mutex::new(None);
    LAST.lock().unwrap()
}

/// A creation's actions while they're live: which are held, and the game's
/// own use of their buttons set aside (so X bucks rather than gets you off).
pub fn claim(c: &mut Controls, live: Option<String>, lib: &Library, settings: &Settings) {
    let Some(creation) = live.and_then(|id| lib.list.get(&id)) else { return };
    let mut claimed: Vec<String> = vec![];
    for (id, a) in &creation.manifest.actions {
        let (pad, key) = settings.binding(&creation.id, id, a);
        let mine = [(!pad.is_empty()).then(|| format!("pad:{pad}")), (!key.is_empty()).then(|| format!("key:{key}"))];
        if mine.iter().flatten().any(|b| c.held.contains(b)) {
            c.actions.push(id.clone());
        }
        claimed.extend(mine.into_iter().flatten());
    }
    for b in &claimed {
        match b.as_str() {
            "key:Space" => (c.jump, c.jump_pressed) = (false, false),
            "key:F" | "key:E" => c.interact = false,
            "key:L" => c.look_inside = false,
            "pad:LB" | "pad:RB" => c.hotbar_step = 0,
            "key:P" => c.share = false,
            "key:T" => c.chat = false,
            "key:B" => c.mark = false,
            "key:N" => c.minimap = false,
            "key:M" => c.map = false,
            "key:J" => c.goals = false,
            _ => {}
        }
    }
    // the game's own controls on a pad button a creation's action took
    for b in &claimed {
        let Some(name) = b.strip_prefix("pad:") else { continue };
        for id in crate::keymap::pad_actions_on(name) {
            match id {
                "jump" => (c.jump, c.jump_pressed) = (false, false),
                "interact" => c.interact = false,
                "inside" => c.look_inside = false,
                "blocks" => c.blocks = false,
                "place" => (c.place_pressed, c.place_held) = (false, false),
                "break" => (c.break_held, c.break_pressed) = (false, false),
                "share" => c.share = false,
                "chat" => c.chat = false,
                "mark" => c.mark = false,
                "minimap" => c.minimap = false,
                "map" => c.map = false,
                "goals" => c.goals = false,
                "pick" => c.pick = false,
                "drop" => c.drop = false,
                "camera" => c.camera = false,
                "zoom" => c.zoom = false,
                "crouch" => c.crouch = false,
                "sprint" => (c.sprint, c.sprint_pressed) = (false, false),
                _ => {}
            }
        }
    }
    c.live = Some(creation.id.clone());
}

/// Held actions of any creation that asks for them always (`always`): the
/// vein miner's button works while digging, with nothing live. The game's own
/// use of the D-pad's down (marking) is set aside only while a block is broken.
pub fn claim_always(c: &mut Controls, lib: &Library, settings: &Settings) {
    for creation in lib.list.values() {
        for (id, a) in creation.manifest.actions.iter().filter(|(_, a)| a.always) {
            if c.live.as_deref() == Some(creation.id.as_str()) {
                continue;
            }
            let (pad, key) = settings.binding(&creation.id, id, a);
            let mine = [(!pad.is_empty()).then(|| format!("pad:{pad}")), (!key.is_empty()).then(|| format!("key:{key}"))];
            if mine.iter().flatten().any(|b| c.held.contains(b)) {
                c.always.push((creation.id.clone(), id.clone()));
                if c.break_held && mine.iter().flatten().any(|b| b == "pad:Down" || b == "key:B") {
                    c.mark = false;
                }
            }
        }
    }
}

/// The name of a button for prompts, on the device last used.
pub fn glyph(pad: bool, action: &str) -> &'static str {
    // by touch, the button on the screen
    if !pad && crate::touch::on() {
        if let Some(l) = crate::touch::label(action) {
            return l;
        }
    }
    if !pad {
        // the key or button the player gave it, if they did
        let id = if action == "inside" { "inside" } else { action };
        if let Some(l) = crate::keymap::label(id) {
            return l;
        }
    }
    if pad {
        if let Some(l) = crate::keymap::pad_label(action) {
            return if action == "inside" && l == "Y" { "Hold Y" } else { l };
        }
    }
    match (pad, action) {
        (true, "break") => "RT",
        (true, "place") => "LT",
        (true, "interact") => "X",
        (true, "inside") => "D-pad left",
        (true, "blocks") => "Y",
        (true, "jump") => "A",
        (true, "back") => "B",
        (true, "accept") => "A",
        (true, "share") => "none",
        (true, "pause") => "Menu",
        (true, "map") => "View",
        (true, "chat") => "D-pad up",
        (true, "mark") => "D-pad down",
        (true, "camera") => "Right stick click",
        (false, "break") => "Left click",
        (false, "place") => "Right click",
        (false, "interact") => "F",
        (false, "inside") => "L",
        (false, "blocks") => "I",
        (false, "jump") => "Space",
        (false, "back") => "Esc",
        (false, "accept") => "Enter",
        (false, "share") => "P",
        (false, "pause") => "Esc",
        (false, "map") => "M",
        (false, "goals") => "J",
        (false, "chat") => "T",
        (false, "mark") => "B",
        (false, "camera") => "F5",
        _ => "?",
    }
}

/// Pads that report their triggers only as analog axes (the Legion Go S's are
/// ABS_Z and ABS_RZ, resting at -1) give Bevy `LeftZ` and `RightZ` and no
/// `LeftTrigger2` or `RightTrigger2`. Turn those axes into the trigger buttons
/// so everything that reads triggers works unchanged.
pub fn triggers_from_axes(
    pads: Query<(Entity, &Gamepad)>,
    mut raw: MessageWriter<bevy::input::gamepad::RawGamepadEvent>,
    mut negative: Local<std::collections::HashSet<(Entity, bool)>>,
    mut moved: Local<std::collections::HashSet<(Entity, bool)>>,
) {
    use bevy::input::gamepad::{GamepadAxis, RawGamepadButtonChangedEvent, RawGamepadEvent};
    for (entity, pad) in &pads {
        for (right, axis, button) in [
            (false, GamepadAxis::LeftZ, GamepadButton::LeftTrigger2),
            (true, GamepadAxis::RightZ, GamepadButton::RightTrigger2),
        ] {
            let Some(v) = pad.get_unclamped(axis) else { continue };
            if v < -0.05 {
                negative.insert((entity, right));
            }
            // an axis that has never moved is one this pad doesn't use for its
            // trigger (an Xbox pad sends the trigger as a button and Bevy
            // still has the axis at 0): turning it into the button would set
            // that to 0 every frame, so a trigger held still read as let go
            if v.abs() > 0.05 {
                moved.insert((entity, right));
            }
            if !moved.contains(&(entity, right)) {
                continue;
            }
            // a trigger that rests at -1 runs -1 to 1; one at 0 runs 0 to 1
            let value = if negative.contains(&(entity, right)) { (v + 1.0) / 2.0 } else { v.max(0.0) };
            let value = value.clamp(0.0, 1.0);
            if (pad.get(button).unwrap_or(0.0) - value).abs() > 0.01 {
                raw.write(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(entity, button, value)));
            }
        }
    }
}

/// A finger on the screen is where bevy_ui looks for the pointer. Under Mir a
/// stray `CursorMoved` (to 0,0, when the keyboard on the screen closes) leaves
/// the window with a cursor position, and bevy_ui prefers that to any touch,
/// so every tap after it landed in the corner. Putting the cursor under the
/// finger keeps taps working.
pub fn touch_moves_cursor(touches: Res<Touches>, mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>) {
    let Some(pos) = touches.first_pressed_position() else { return };
    for mut w in &mut windows {
        // Android has no cursor to move: only what the game looks at changes
        #[cfg(target_os = "android")]
        let w = w.bypass_change_detection();
        w.set_cursor_position(Some(pos));
    }
}

/// Logs the first few pointer, touch and button events and every `Interaction`
/// that becomes pressed, so a device where taps do nothing shows what reaches
/// the game (and what bevy_ui makes of it).
pub fn trace_pointer(
    mut touch: MessageReader<bevy::input::touch::TouchInput>,
    mut cursor: MessageReader<bevy::window::CursorMoved>,
    mut buttons: MessageReader<bevy::input::mouse::MouseButtonInput>,
    pressed: Query<(Entity, &Interaction), Changed<Interaction>>,
    mut seen: Local<(u32, u32, u32)>,
) {
    for t in touch.read() {
        if seen.0 < 30 {
            seen.0 += 1;
            info!("touch event {:?} at {:?} (id {})", t.phase, t.position, t.id);
        }
    }
    for c in cursor.read() {
        if seen.1 < 10 {
            seen.1 += 1;
            info!("cursor moved to {:?}", c.position);
        }
    }
    for b in buttons.read() {
        if seen.2 < 30 {
            seen.2 += 1;
            info!("mouse button {:?} {:?}", b.button, b.state);
        }
    }
    for (e, i) in &pressed {
        if *i == Interaction::Pressed && seen.0 + seen.2 < 80 {
            info!("ui {e:?} pressed");
        }
    }
}
