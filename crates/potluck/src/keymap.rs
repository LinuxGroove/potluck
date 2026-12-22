//! The game's own keyboard and mouse controls, which players can move to
//! other keys and mouse buttons (Settings, Controls, Keys and mouse). A
//! creation's buttons are separate (`input`), and menus keep the arrows,
//! Enter, Esc and Backspace; the number row stays the hotbar.

use bevy::input::mouse::MouseButton;
use bevy::prelude::KeyCode;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// One thing the game does with a key or a mouse button.
pub struct GameAction {
    pub id: &'static str,
    pub name: &'static str,
    /// What it's on until the player moves it. The first is the one shown;
    /// the rest also work while it hasn't been moved.
    pub defaults: &'static [&'static str],
}

pub const ACTIONS: &[GameAction] = &[
    GameAction { id: "forward", name: "Move forward", defaults: &["W"] },
    GameAction { id: "backward", name: "Move backward", defaults: &["S"] },
    GameAction { id: "left", name: "Move left", defaults: &["A"] },
    GameAction { id: "right", name: "Move right", defaults: &["D"] },
    GameAction { id: "jump", name: "Jump (swim up, fly up)", defaults: &["Space"] },
    GameAction { id: "crouch", name: "Crouch (sneak, swim down, fly down)", defaults: &["Left Shift", "Right Shift"] },
    GameAction { id: "sprint", name: "Sprint (run faster)", defaults: &["Left Ctrl"] },
    GameAction { id: "break", name: "Attack and break blocks", defaults: &["Left click"] },
    GameAction { id: "place", name: "Place a block or use what you hold", defaults: &["Right click"] },
    GameAction { id: "pick", name: "Pick the block you are looking at", defaults: &["Middle click"] },
    GameAction { id: "interact", name: "Interact (open, sit, talk, use)", defaults: &["F"] },
    GameAction { id: "blocks", name: "Open the backpack or block list", defaults: &["E", "I"] },
    GameAction { id: "inside", name: "Look inside a creation you aim at", defaults: &["L", "Tab"] },
    GameAction { id: "drop", name: "Throw away one of what you hold", defaults: &["Q"] },
    GameAction { id: "map", name: "Open the map", defaults: &["M"] },
    GameAction { id: "goals", name: "Open your goals", defaults: &["J"] },
    GameAction { id: "mark", name: "Mark a waypoint", defaults: &["B"] },
    GameAction { id: "minimap", name: "Zoom the minimap", defaults: &["N"] },
    GameAction { id: "chat", name: "Open chat", defaults: &["T", "Enter"] },
    GameAction { id: "share", name: "Share this world", defaults: &["P"] },
    GameAction { id: "camera", name: "Change the camera view", defaults: &["F5"] },
    GameAction { id: "zoom", name: "Zoom in to see far (hold)", defaults: &["C"] },
];

/// The keys that can be given to an action. Digits (the hotbar), the arrows,
/// Enter, Esc, Backspace and F11 stay the game's.
const KEYS: &[(&str, KeyCode)] = &[
    ("A", KeyCode::KeyA), ("B", KeyCode::KeyB), ("C", KeyCode::KeyC), ("D", KeyCode::KeyD), ("E", KeyCode::KeyE),
    ("F", KeyCode::KeyF), ("G", KeyCode::KeyG), ("H", KeyCode::KeyH), ("I", KeyCode::KeyI), ("J", KeyCode::KeyJ),
    ("K", KeyCode::KeyK), ("L", KeyCode::KeyL), ("M", KeyCode::KeyM), ("N", KeyCode::KeyN), ("O", KeyCode::KeyO),
    ("P", KeyCode::KeyP), ("Q", KeyCode::KeyQ), ("R", KeyCode::KeyR), ("S", KeyCode::KeyS), ("T", KeyCode::KeyT),
    ("U", KeyCode::KeyU), ("V", KeyCode::KeyV), ("W", KeyCode::KeyW), ("X", KeyCode::KeyX), ("Y", KeyCode::KeyY),
    ("Z", KeyCode::KeyZ),
    ("Space", KeyCode::Space), ("Tab", KeyCode::Tab), ("Enter", KeyCode::Enter),
    ("Left Shift", KeyCode::ShiftLeft), ("Right Shift", KeyCode::ShiftRight),
    ("Left Ctrl", KeyCode::ControlLeft), ("Right Ctrl", KeyCode::ControlRight),
    ("Left Alt", KeyCode::AltLeft), ("Right Alt", KeyCode::AltRight),
    ("`", KeyCode::Backquote), ("-", KeyCode::Minus), ("=", KeyCode::Equal), ("[", KeyCode::BracketLeft),
    ("]", KeyCode::BracketRight), (";", KeyCode::Semicolon), ("'", KeyCode::Quote), (",", KeyCode::Comma),
    (".", KeyCode::Period), ("/", KeyCode::Slash), ("\\", KeyCode::Backslash),
    ("Insert", KeyCode::Insert), ("Delete", KeyCode::Delete), ("Home", KeyCode::Home), ("End", KeyCode::End),
    ("Page up", KeyCode::PageUp), ("Page down", KeyCode::PageDown),
    ("F1", KeyCode::F1), ("F2", KeyCode::F2), ("F3", KeyCode::F3), ("F4", KeyCode::F4), ("F5", KeyCode::F5),
    ("F6", KeyCode::F6), ("F7", KeyCode::F7), ("F9", KeyCode::F9), ("F10", KeyCode::F10),
];

const MOUSE: &[(&str, MouseButton)] = &[
    ("Left click", MouseButton::Left),
    ("Right click", MouseButton::Right),
    ("Middle click", MouseButton::Middle),
    ("Mouse back", MouseButton::Back),
    ("Mouse forward", MouseButton::Forward),
];

/// What players have changed, by action id, as the key's or button's name.
static CUSTOM: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());

/// Whether a name is a key or mouse button an action can be given.
pub fn allowed(name: &str) -> bool {
    KEYS.iter().any(|(n, _)| *n == name) || MOUSE.iter().any(|(n, _)| *n == name)
}

/// The action with this id.
pub fn action(id: &str) -> Option<&'static GameAction> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// Takes in the player's changes (dropping any that mean nothing).
pub fn install(keys: &BTreeMap<String, String>) {
    let clean = keys.iter().filter(|(id, k)| action(id).is_some() && allowed(k)).map(|(a, b)| (a.clone(), b.clone())).collect();
    if let Ok(mut c) = CUSTOM.write() {
        *c = clean;
    }
}

/// The names an action answers to now: the player's one, or the defaults.
pub fn names(keys: &BTreeMap<String, String>, id: &str) -> Vec<String> {
    match keys.get(id).filter(|k| allowed(k)) {
        Some(k) => vec![k.clone()],
        None => action(id).map(|a| a.defaults.iter().map(|d| d.to_string()).collect()).unwrap_or_default(),
    }
}

/// The name shown for an action: its first.
pub fn shown(keys: &BTreeMap<String, String>, id: &str) -> String {
    names(keys, id).into_iter().next().unwrap_or_default()
}

/// The same from what `install` took in, for prompts anywhere.
pub fn label(id: &str) -> Option<&'static str> {
    let custom = CUSTOM.read().ok()?.get(id).cloned();
    let want = match custom {
        Some(k) => k,
        None => action(id)?.defaults.first()?.to_string(),
    };
    KEYS.iter().map(|(n, _)| *n).chain(MOUSE.iter().map(|(n, _)| *n)).find(|n| *n == want)
}

/// Whether any of an action's keys or buttons is held (`pressed`) or went
/// down this frame (`just`), by the names `install` took in.
pub fn down(id: &str, keys: &bevy::input::ButtonInput<KeyCode>, mouse: &bevy::input::ButtonInput<MouseButton>, just: bool) -> bool {
    let names = {
        let Ok(c) = CUSTOM.read() else { return false };
        match c.get(id) {
            Some(k) => vec![k.clone()],
            None => action(id).map(|a| a.defaults.iter().map(|d| d.to_string()).collect()).unwrap_or_default(),
        }
    };
    names.iter().any(|n| {
        if let Some((_, code)) = KEYS.iter().find(|(k, _)| k == n) {
            if just { keys.just_pressed(*code) } else { keys.pressed(*code) }
        } else if let Some((_, b)) = MOUSE.iter().find(|(k, _)| k == n) {
            if just { mouse.just_pressed(*b) } else { mouse.pressed(*b) }
        } else {
            false
        }
    })
}

/// Every key and mouse button that went down this frame, by name, for
/// choosing a new one.
pub fn just_pressed(keys: &bevy::input::ButtonInput<KeyCode>, mouse: &bevy::input::ButtonInput<MouseButton>) -> Vec<String> {
    let mut v: Vec<String> = KEYS.iter().filter(|(_, c)| keys.just_pressed(*c)).map(|(n, _)| n.to_string()).collect();
    v.extend(MOUSE.iter().filter(|(_, b)| mouse.just_pressed(*b)).map(|(n, _)| n.to_string()));
    v
}

/// Gives `key` to `id`. Whatever else was on that key takes the one `id`
/// had, so nothing is left with two jobs. A key back on an action's own
/// first default is just forgotten.
pub fn assign(keys: &mut BTreeMap<String, String>, id: &str, key: &str) {
    if action(id).is_none() || !allowed(key) {
        return;
    }
    let old = shown(keys, id);
    let others: Vec<&'static str> = ACTIONS.iter().map(|a| a.id).filter(|a| *a != id && names(keys, a).iter().any(|n| n == key)).collect();
    for other in others {
        set(keys, other, &old);
    }
    set(keys, id, key);
}

fn set(keys: &mut BTreeMap<String, String>, id: &str, key: &str) {
    if action(id).is_some_and(|a| a.defaults.len() == 1 && a.defaults[0] == key) {
        keys.remove(id);
    } else {
        keys.insert(id.to_string(), key.to_string());
    }
}

// ---------- pad buttons ----------

use bevy::input::gamepad::{Gamepad, GamepadButton};

/// The pad buttons a control can be given. The bumpers (the hotbar), Menu and
/// the sticks' movement stay the game's.
const PAD: &[(&str, GamepadButton)] = &[
    ("A", GamepadButton::South),
    ("B", GamepadButton::East),
    ("X", GamepadButton::West),
    ("Y", GamepadButton::North),
    ("LT", GamepadButton::LeftTrigger2),
    ("RT", GamepadButton::RightTrigger2),
    ("Left stick click", GamepadButton::LeftThumb),
    ("Right stick click", GamepadButton::RightThumb),
    ("View", GamepadButton::Select),
    ("D-pad up", GamepadButton::DPadUp),
    ("D-pad down", GamepadButton::DPadDown),
    ("D-pad left", GamepadButton::DPadLeft),
    ("D-pad right", GamepadButton::DPadRight),
];

/// The controls that have a pad button, with the one they start on ("" for
/// none), in the order the pad page lists them.
pub const PAD_ACTIONS: &[(&str, &str)] = &[
    ("break", "RT"),
    ("place", "LT"),
    ("jump", "A"),
    ("crouch", "B"),
    ("sprint", "Left stick click"),
    ("interact", "X"),
    ("blocks", "Y"),
    ("inside", "D-pad left"),
    ("pick", ""),
    ("drop", ""),
    ("map", "View"),
    ("goals", ""),
    ("mark", "D-pad down"),
    ("minimap", "D-pad right"),
    ("chat", "D-pad up"),
    ("share", ""),
    ("camera", ""),
    ("zoom", "Right stick click"),
];

/// What a pad control has been moved to ("None" when its button went to another).
static PAD_CUSTOM: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());

/// Whether a name is a pad button a control can be given.
pub fn pad_allowed(name: &str) -> bool {
    PAD.iter().any(|(n, _)| *n == name)
}

fn pad_default(id: &str) -> &'static str {
    PAD_ACTIONS.iter().find(|(a, _)| *a == id).map(|(_, d)| *d).unwrap_or("")
}

/// Takes in the player's pad changes.
pub fn install_pad(pads: &BTreeMap<String, String>) {
    let clean = pads
        .iter()
        .filter(|(id, b)| PAD_ACTIONS.iter().any(|(a, _)| a == id) && (pad_allowed(b) || *b == "None"))
        .map(|(a, b)| (a.clone(), b.clone()))
        .collect();
    if let Ok(mut c) = PAD_CUSTOM.write() {
        *c = clean;
    }
}

/// The pad button a control is on now: the player's, else its own. Empty when
/// it has none.
pub fn pad_name(pads: &BTreeMap<String, String>, id: &str) -> String {
    match pads.get(id).filter(|b| pad_allowed(b) || *b == "None") {
        Some(b) if b == "None" => String::new(),
        Some(b) => b.clone(),
        None => pad_default(id).to_string(),
    }
}

/// The same from what `install_pad` took in, for prompts anywhere.
pub fn pad_label(id: &str) -> Option<&'static str> {
    PAD_ACTIONS.iter().find(|(a, _)| *a == id)?;
    let want = {
        let c = PAD_CUSTOM.read().ok()?;
        match c.get(id) {
            Some(b) if b == "None" => String::new(),
            Some(b) => b.clone(),
            None => pad_default(id).to_string(),
        }
    };
    Some(PAD.iter().map(|(n, _)| *n).find(|n| *n == want).unwrap_or("none"))
}

/// The button a control is on, as the pad reports it.
pub fn pad_button(id: &str) -> Option<GamepadButton> {
    let name = pad_label(id)?;
    PAD.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// The controls on a button a creation also asks for (by its name there).
pub fn pad_actions_on(creation_button: &str) -> Vec<&'static str> {
    let name = match creation_button {
        "Up" => "D-pad up",
        "Down" => "D-pad down",
        "Left" => "D-pad left",
        "Right" => "D-pad right",
        b => b,
    };
    PAD_ACTIONS.iter().map(|(a, _)| *a).filter(|a| pad_label(a) == Some(name)).collect()
}

/// A trigger pulled this far counts as held, for pads that never reach the
/// button's own threshold.
pub const TRIGGER_PULL: f32 = 0.4;

/// Whether a control's pad button is held (`just`: went down this frame).
pub fn pad_down(id: &str, pad: &Gamepad, just: bool) -> bool {
    let Some(b) = pad_button(id) else { return false };
    if just {
        return pad.just_pressed(b);
    }
    let trigger = matches!(b, GamepadButton::LeftTrigger2 | GamepadButton::RightTrigger2);
    pad.pressed(b) || (trigger && pad.get(b).is_some_and(|v| v.abs() > TRIGGER_PULL))
}

/// Every pad button that went down this frame, by name, for choosing a new one.
pub fn pad_just_pressed(pad: &Gamepad) -> Vec<String> {
    PAD.iter().filter(|(_, b)| pad.just_pressed(*b)).map(|(n, _)| n.to_string()).collect()
}

/// Gives `button` to `id`. Whatever else was on it takes the one `id` had
/// (blocks and Look inside may share a button, which is then a tap and a hold).
pub fn assign_pad(pads: &mut BTreeMap<String, String>, id: &str, button: &str) {
    if !PAD_ACTIONS.iter().any(|(a, _)| *a == id) || !pad_allowed(button) {
        return;
    }
    let old = pad_name(pads, id);
    let pair = |a: &str, b: &str| matches!((a, b), ("blocks", "inside") | ("inside", "blocks"));
    let others: Vec<&'static str> = PAD_ACTIONS
        .iter()
        .map(|(a, _)| *a)
        .filter(|a| *a != id && !pair(a, id) && pad_name(pads, a) == button)
        .collect();
    for other in others {
        set_pad(pads, other, &old);
    }
    set_pad(pads, id, button);
}

fn set_pad(pads: &mut BTreeMap<String, String>, id: &str, button: &str) {
    if pad_default(id) == button {
        pads.remove(id);
    } else {
        pads.insert(id.to_string(), if button.is_empty() { "None".into() } else { button.to_string() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_moved_to_another_control_swaps_and_resets_cleanly() {
        let mut keys = BTreeMap::new();
        assert_eq!(shown(&keys, "jump"), "Space");
        // jump onto F: interact (on F) takes Space
        assign(&mut keys, "jump", "F");
        assert_eq!(shown(&keys, "jump"), "F");
        assert_eq!(names(&keys, "interact"), vec!["Space".to_string()]);
        // nothing is left on two controls
        for a in ACTIONS {
            let on = names(&keys, a.id);
            for b in ACTIONS.iter().filter(|b| b.id != a.id) {
                assert!(!names(&keys, b.id).iter().any(|k| on.contains(k) && a.id != "crouch" && b.id != "crouch"), "{} and {} share a key", a.id, b.id);
            }
        }
        // a mouse button works and a key that isn't offered doesn't
        assign(&mut keys, "place", "Mouse back");
        assert_eq!(shown(&keys, "place"), "Mouse back");
        assign(&mut keys, "map", "Escape");
        assert_eq!(shown(&keys, "map"), "M");
        // back on its own key, it's forgotten
        assign(&mut keys, "place", "Right click");
        assert!(!keys.contains_key("place"));
        install(&keys);
        assert_eq!(label("jump"), Some("F"));
        install(&BTreeMap::new());
        assert_eq!(label("jump"), Some("Space"));
    }

    #[test]
    fn pad_buttons_move_and_swap() {
        let mut pads = BTreeMap::new();
        assert_eq!(pad_name(&pads, "break"), "RT");
        // break onto RB-less X: interact takes RT, nothing shares a button
        assign_pad(&mut pads, "break", "X");
        assert_eq!(pad_name(&pads, "break"), "X");
        assert_eq!(pad_name(&pads, "interact"), "RT");
        // a button that isn't offered does nothing
        assign_pad(&mut pads, "break", "Menu");
        assert_eq!(pad_name(&pads, "break"), "X");
        // a control with no button can be given one, and moving it away leaves none
        assign_pad(&mut pads, "pick", "A");
        assert_eq!(pad_name(&pads, "pick"), "A");
        assert_eq!(pad_name(&pads, "jump"), "");
        install_pad(&pads);
        assert_eq!(pad_label("break"), Some("X"));
        assert_eq!(pad_label("jump"), Some("none"));
        // blocks and Look inside may be put together on Y
        let mut y = BTreeMap::new();
        assign_pad(&mut y, "inside", "Y");
        assert_eq!(pad_name(&y, "blocks"), "Y");
        assert_eq!(pad_name(&y, "inside"), "Y");
        install_pad(&BTreeMap::new());
        assert_eq!(pad_label("break"), Some("RT"));
    }

    #[test]
    fn no_two_pad_controls_start_on_one_button() {
        let on = |a: &str| pad_name(&BTreeMap::new(), a);
        for (a, _) in PAD_ACTIONS {
            for (b, _) in PAD_ACTIONS.iter().filter(|(b, _)| b != a) {
                assert!(on(a).is_empty() || on(a) != on(b), "{a} and {b} share {}", on(a));
            }
        }
        assert_eq!(on("blocks"), "Y");
        assert_eq!(on("inside"), "D-pad left");
    }

    #[test]
    fn every_default_is_a_key_that_can_be_given() {
        for a in ACTIONS {
            for d in a.defaults {
                assert!(allowed(d), "{} default {d}", a.id);
            }
        }
    }
}
