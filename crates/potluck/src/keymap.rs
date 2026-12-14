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
    GameAction { id: "forward", name: "Walk forward", defaults: &["W"] },
    GameAction { id: "backward", name: "Walk back", defaults: &["S"] },
    GameAction { id: "left", name: "Step left", defaults: &["A"] },
    GameAction { id: "right", name: "Step right", defaults: &["D"] },
    GameAction { id: "jump", name: "Jump", defaults: &["Space"] },
    GameAction { id: "crouch", name: "Crouch", defaults: &["Left Shift", "Right Shift"] },
    GameAction { id: "sprint", name: "Sprint", defaults: &["Left Ctrl"] },
    GameAction { id: "break", name: "Break and hit", defaults: &["Left click"] },
    GameAction { id: "place", name: "Place and use", defaults: &["Right click"] },
    GameAction { id: "pick", name: "Pick the block you aim at", defaults: &["Middle click"] },
    GameAction { id: "interact", name: "Interact", defaults: &["F", "E"] },
    GameAction { id: "blocks", name: "Backpack and blocks", defaults: &["I"] },
    GameAction { id: "inside", name: "Look inside", defaults: &["L", "Tab"] },
    GameAction { id: "drop", name: "Throw one away", defaults: &["Q"] },
    GameAction { id: "map", name: "Map", defaults: &["M"] },
    GameAction { id: "goals", name: "Goals", defaults: &["J"] },
    GameAction { id: "mark", name: "Mark a waypoint", defaults: &["B"] },
    GameAction { id: "minimap", name: "Minimap zoom", defaults: &["N"] },
    GameAction { id: "chat", name: "Chat", defaults: &["T", "Enter"] },
    GameAction { id: "share", name: "Share this world", defaults: &["P"] },
    GameAction { id: "camera", name: "Change the camera", defaults: &["F5"] },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_moved_to_another_control_swaps_and_resets_cleanly() {
        let mut keys = BTreeMap::new();
        assert_eq!(shown(&keys, "jump"), "Space");
        // jump onto F: interact (on F and E) takes Space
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
    fn every_default_is_a_key_that_can_be_given() {
        for a in ACTIONS {
            for d in a.defaults {
                assert!(allowed(d), "{} default {d}", a.id);
            }
        }
    }
}
