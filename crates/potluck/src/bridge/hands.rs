//! A helper's hands: the dev bridge's `play` presses the game's own buttons
//! for a few seconds, as the player would, and takes pictures on the way, so
//! a helper can tell whether what it made works. It only ever plays: it
//! presses nothing on Potluck's own menus (so it can't answer the game's
//! question about sharing, or change a setting), and stops when one opens.

use std::sync::mpsc::Sender;

use bevy::prelude::*;
use bevy::render::view::screenshot::ScreenshotCaptured;
use serde_json::Value;

use super::{png_of, Answer, Part};
use crate::creations::Library;
use crate::input::Controls;
use crate::player::Me;
use crate::ui::{Focus, Screen, Toasts, WorldInfo};

/// The most one call plays for, under how long the bridge waits.
const LONGEST: f32 = 20.0;
const MOST_STEPS: usize = 40;
const MOST_PICTURES: usize = 4;

/// The game's buttons a step can hold, beside a creation's own actions.
const PRESSES: &[&str] = &["jump", "crouch", "sprint", "break", "place", "interact", "up", "down", "left", "right", "accept", "back"];
/// Those that work a creation's screen or question, and nothing else.
const ON_SCREENS: &[&str] = &["up", "down", "left", "right", "accept", "back"];

/// One step: everything in it held together for its time.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Step {
    pub press: Vec<String>,
    /// Right and forward, each -1 to 1.
    pub walk: Vec2,
    /// Degrees over the step: right and up.
    pub turn: Vec2,
    pub slot: Option<usize>,
    pub seconds: f32,
    pub picture: bool,
}

/// Reads a `play` call's steps, or says what's wrong with them.
pub fn steps(v: &Value) -> Result<Vec<Step>, String> {
    let list = v.as_array().filter(|l| !l.is_empty()).ok_or("steps is a list, such as [{\"walk\":[0,1],\"seconds\":2},{\"press\":[\"jump\"]},{\"picture\":true}]; or say bots to have bots play it")?;
    if list.len() > MOST_STEPS {
        return Err(format!("at most {MOST_STEPS} steps in one call"));
    }
    let two = |v: &Value, what: &str, most: f64| -> Result<Vec2, String> {
        match v.get(what) {
            None => Ok(Vec2::ZERO),
            Some(l) => {
                let n: Vec<f64> = l.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
                if n.len() != 2 {
                    return Err(format!("{what} is two numbers"));
                }
                Ok(Vec2::new(n[0].clamp(-most, most) as f32, n[1].clamp(-most, most) as f32))
            }
        }
    };
    let mut out = vec![];
    for s in list {
        let press = match s.get("press") {
            None => vec![],
            Some(Value::String(p)) => vec![p.clone()],
            Some(Value::Array(l)) => l.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            Some(_) => return Err("press is a button's name, or a list of them".into()),
        };
        let slot = match s.get("slot").and_then(Value::as_u64) {
            Some(n @ 1..=9) => Some(n as usize - 1),
            Some(_) => return Err("slot is 1 to 9".into()),
            None => None,
        };
        let picture = s.get("picture").and_then(Value::as_bool).unwrap_or(false);
        let seconds = s.get("seconds").and_then(Value::as_f64).unwrap_or(0.2).clamp(0.05, LONGEST as f64) as f32;
        out.push(Step { press, walk: two(s, "walk", 1.0)?, turn: two(s, "turn", 360.0)?, slot, seconds, picture });
    }
    if out.iter().map(|s| s.seconds).sum::<f32>() > LONGEST {
        return Err(format!("one call plays at most {LONGEST:.0} s: use several"));
    }
    if out.iter().filter(|s| s.picture).count() > MOST_PICTURES {
        return Err(format!("at most {MOST_PICTURES} pictures in one call"));
    }
    Ok(out)
}

/// A creation's actions, by name, that steps may press while they're live.
pub fn unknown(steps: &[Step], lib: &Library) -> Result<(), String> {
    let actions: std::collections::BTreeSet<&str> = lib.running.iter().filter_map(|id| lib.list.get(id)).flat_map(|c| c.manifest.actions.keys().map(String::as_str)).collect();
    for p in steps.iter().flat_map(|s| &s.press) {
        if !PRESSES.contains(&p.as_str()) && !actions.contains(p.as_str()) {
            return Err(format!("there's no button called \"{p}\": the game's are {}, and the running creations' actions are {}", PRESSES.join(", "), if actions.is_empty() { "none".to_string() } else { actions.into_iter().collect::<Vec<_>>().join(", ") }));
        }
    }
    Ok(())
}

/// What's being played for a helper now.
#[derive(Resource, Default)]
pub struct Hands {
    pub steps: std::collections::VecDeque<Step>,
    /// How far into the first step, and whether its buttons went down.
    into: f32,
    begun: bool,
    reply: Option<Sender<Answer>>,
    parts: std::sync::Arc<std::sync::Mutex<Vec<Part>>>,
    said: Vec<String>,
    /// Pictures asked for and not here yet, and how long to wait for them.
    waiting: usize,
    patience: f32,
    played: f32,
    /// How much of the log each creation had when it began.
    logs: Vec<(String, usize)>,
}

impl Hands {
    pub fn busy(&self) -> bool {
        self.reply.is_some()
    }

    pub fn begin(&mut self, steps: Vec<Step>, reply: Sender<Answer>, scripts: &crate::script::Scripts, me: Option<&Me>) {
        *self = Hands { steps: steps.into(), reply: Some(reply), logs: scripts.vms.iter().map(|(id, vm)| (id.clone(), vm.log.len())).collect(), ..default() };
        if let Some(me) = me {
            self.said.push(format!("Began at {}.", place(me)));
        }
    }
}

fn place(me: &Me) -> String {
    format!("{:.1}, {:.1}, {:.1} facing {:.0} degrees, health {:.0}", me.pos.x, me.pos.y, me.pos.z, me.yaw.to_degrees().rem_euclid(360.0), me.health)
}

/// Where a helper may press buttons: in the world, and on creations' own
/// screens and questions.
pub fn may(screen: &Screen) -> bool {
    matches!(screen, Screen::Playing | Screen::Own | Screen::Panel)
}

/// Holds the current step's buttons down, over the player's own.
pub fn press(time: Res<Time>, focus: Res<Focus>, mut hands: ResMut<Hands>, mut c: ResMut<Controls>, lib: Res<Library>) {
    if !hands.busy() || hands.steps.is_empty() {
        return;
    }
    if !may(&focus.screen) {
        hands.steps.clear();
        hands.said.push("Stopped: one of Potluck's own menus opened, which only the player may use.".into());
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let first = !std::mem::replace(&mut hands.begun, true);
    let step = hands.steps[0].clone();
    hands.into += dt;
    hands.played += dt;
    let playing = focus.playing();
    if playing {
        c.mv = (c.mv + step.walk).clamp(Vec2::NEG_ONE, Vec2::ONE);
        // the whole turn over the whole step
        let share = (dt / step.seconds).min(1.0);
        c.look += Vec2::new(-step.turn.x, step.turn.y) * share * std::f32::consts::PI / 180.0;
        if step.slot.is_some() {
            c.hotbar_slot = step.slot;
        }
    }
    for p in &step.press {
        if ON_SCREENS.contains(&p.as_str()) {
            if first && !playing {
                match p.as_str() {
                    "up" => c.up = true,
                    "down" => c.down = true,
                    "left" => c.left = true,
                    "right" => c.right = true,
                    "accept" => c.accept = true,
                    _ => c.back = true,
                }
            }
            continue;
        }
        if !playing {
            continue;
        }
        match p.as_str() {
            "jump" => (c.jump, c.jump_pressed) = (true, first),
            "crouch" => c.crouch = true,
            "sprint" => (c.sprint, c.sprint_pressed) = (true, first),
            "break" => (c.break_held, c.break_pressed) = (true, first),
            "place" => (c.place_held, c.place_pressed) = (true, first),
            "interact" => (c.interact_held, c.interact) = (true, first),
            // a creation's own work only while they would for a player
            action => {
                let mut worked = false;
                for (id, a) in lib.running.iter().filter_map(|id| Some((id, lib.list.get(id)?.manifest.actions.get(action)?))) {
                    if c.live.as_ref() == Some(id) {
                        c.actions.push(action.to_string());
                        worked = true;
                    } else if a.always {
                        c.always.push((id.clone(), action.to_string()));
                        worked = true;
                    }
                }
                if first && !worked {
                    hands.said.push(format!("Pressed {action}, but it wasn't live (input.focus, or riding its creature, makes a creation's actions live)."));
                }
            }
        }
    }
}

/// Goes on to the next step, takes the pictures, and answers at the end.
#[allow(clippy::too_many_arguments)]
pub fn follow(
    time: Res<Time>,
    mut hands: ResMut<Hands>,
    me: Option<Res<Me>>,
    focus: Res<Focus>,
    info: Res<WorldInfo>,
    scripts: Res<crate::script::Scripts>,
    toasts: Res<Toasts>,
    off: Option<Res<crate::render::Offscreen>>,
    mut commands: Commands,
) {
    if !hands.busy() {
        return;
    }
    if !info.in_world {
        hands.steps.clear();
    }
    if hands.steps.front().is_some_and(|s| hands.into >= s.seconds) {
        let done = hands.steps.pop_front().unwrap_or_default();
        hands.into = 0.0;
        hands.begun = false;
        if done.picture {
            hands.waiting += 1;
            let parts = hands.parts.clone();
            commands.spawn(crate::render::screenshot(off.as_deref())).observe(move |shot: On<ScreenshotCaptured>| {
                let part = png_of(&shot.image, 960).map_or_else(|e| Part::Text(format!("a picture failed: {e}")), Part::Png);
                parts.lock().unwrap().push(part);
            });
        }
    }
    if !hands.steps.is_empty() {
        return;
    }
    hands.patience += time.delta_secs();
    if hands.parts.lock().unwrap().len() < hands.waiting && hands.patience < 6.0 {
        return;
    }
    let Some(reply) = hands.reply.take() else { return };
    let mut said = std::mem::take(&mut hands.said);
    said.push(format!("Played {:.1} s.", hands.played));
    if let Some(me) = &me {
        said.push(format!("Now at {}.", place(me)));
    }
    match &focus.screen {
        Screen::Own => {
            if let Some(o) = &focus.own {
                let buttons: Vec<String> = o.buttons().into_iter().map(|b| b.0).collect();
                said.push(format!("The screen \"{}\" of {} is open. Its buttons: {}.", o.name, o.creation, if buttons.is_empty() { "none".into() } else { buttons.join(", ") }));
            }
        }
        Screen::Panel => said.push("A creation's question is open: up, down and accept answer it.".into()),
        _ => {}
    }
    let news = toasts.0.iter().map(|t| t.0.clone()).collect::<Vec<_>>();
    if !news.is_empty() {
        said.push(format!("Lines on the screen: {}", news.join(" / ")));
    }
    for (id, from) in std::mem::take(&mut hands.logs) {
        if let Some(vm) = scripts.vms.get(&id) {
            let new = &vm.log[from.min(vm.log.len())..];
            for l in new.iter().take(20) {
                said.push(format!("{id}: {l}"));
            }
            if vm.paused {
                said.push(format!("{id} is paused after too many errors."));
            }
        }
    }
    let mut parts = vec![Part::Text(said.join("\n"))];
    parts.append(&mut hands.parts.lock().unwrap());
    let _ = reply.send(Ok(parts));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn steps_are_read_and_kept_short() {
        let s = steps(&json!([{ "walk": [0, 1], "seconds": 2 }, { "press": "jump" }, { "press": ["dash"], "turn": [90, 0], "picture": true }])).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].walk, Vec2::new(0.0, 1.0));
        assert_eq!(s[1].press, ["jump"]);
        assert!(s[2].picture && s[2].turn.x == 90.0);
        assert!(steps(&json!([{ "seconds": 15 }, { "seconds": 15 }])).unwrap_err().contains("20 s"));
        assert!(steps(&json!([])).unwrap_err().contains("bots"));
        assert!(steps(&json!([{ "slot": 12 }])).is_err());
        assert!(unknown(&s, &Library::default()).unwrap_err().contains("dash"));
    }

    #[test]
    fn a_helper_never_presses_on_potlucks_menus() {
        assert!(may(&Screen::Playing) && may(&Screen::Own) && may(&Screen::Panel));
        for s in [Screen::AgentShare("a".into(), true), Screen::Pause, Screen::Title, Screen::Share("a".into())] {
            assert!(!may(&s));
        }
    }
}
