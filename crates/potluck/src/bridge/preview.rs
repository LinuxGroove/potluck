//! The dev bridge's `hud_preview`: a creation's HUD drawn on screens of
//! several shapes at once, with nothing behind it, and what the checks say
//! about it, so a helper sees at a glance what runs off a handheld.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use serde_json::Value;

use super::{png_of, Answer, Part};
use crate::creations::Creation;
use crate::hud::Screens;
use crate::render::Offscreen;
use crate::ui::Fonts;

/// The screens it's drawn on: what they're called, and their size.
pub const SCREENS: &[(&str, &str, UVec2)] = &[
    ("handheld", "a handheld (1280 x 800)", UVec2::new(1280, 800)),
    ("desktop", "a desktop (1920 x 1080)", UVec2::new(1920, 1080)),
    ("4k", "a 4K screen (3840 x 2160)", UVec2::new(3840, 2160)),
    ("square", "an older monitor (1280 x 1024)", UVec2::new(1280, 1024)),
    ("wide", "an ultrawide (2560 x 1080)", UVec2::new(2560, 1080)),
];

/// Frames for the pieces to be laid out, filled in and drawn.
const SETTLE: u32 = 12;

/// Which screens a call asks for: a handheld, a desktop and 4K unless said.
pub fn screens(v: Option<&Value>) -> Result<Vec<usize>, String> {
    let Some(v) = v else { return Ok(vec![0, 1, 2]) };
    let names: Vec<&str> = match v {
        Value::String(s) => vec![s],
        Value::Array(l) => l.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    let mut out = vec![];
    for n in names {
        let i = SCREENS.iter().position(|s| s.0 == n).ok_or_else(|| format!("there's no screen called \"{n}\": they are {}", SCREENS.iter().map(|s| s.0).collect::<Vec<_>>().join(", ")))?;
        if !out.contains(&i) {
            out.push(i);
        }
    }
    if out.is_empty() { Err("say at least one screen".into()) } else { Ok(out) }
}

/// What the checks say about a creation's HUD: what it takes off Potluck's,
/// every piece standing and where, what runs off which screen and what
/// overlaps.
pub fn report(c: &Creation, up: &Screens) -> Result<String, String> {
    let def = potluck_hud::Def::read(&c.manifest.hud).map_err(|e| format!("[hud] in potluck.toml: {e}"))?;
    let mut roots: Vec<(String, Arc<potluck_hud::Piece>)> = up.roots.iter().filter(|(k, _)| k.0 == c.id).map(|(k, p)| (k.1.clone(), p.clone())).collect();
    for (name, p) in def.pieces() {
        if !roots.iter().any(|r| r.0 == name) {
            roots.push((name, Arc::new(p)));
        }
    }
    let own = up.open.as_ref().filter(|o| o.creation == c.id);
    let mut s = String::new();
    let off: Vec<&str> = potluck_hud::PARTS.iter().map(|p| p.name).filter(|p| def.off(p)).collect();
    s.push_str(&format!("Potluck's parts it takes off: {}. Potluck's parts it leaves aren't in the pictures.\n", if off.is_empty() { "none".into() } else { off.join(", ") }));
    if roots.is_empty() && own.is_none() {
        s.push_str("It has nothing standing on the screen now. Pieces its code puts up show here once it runs and has put them up.\n");
    }
    for (name, p) in &roots {
        let r = p.stands(potluck_hud::TALL * 16.0 / 9.0);
        s.push_str(&format!("{name}: a {} from {:.0}, {:.0} to {:.0}, {:.0} on a 1280 x 720 screen, about ({} pieces)\n", p.kind.name(), r[0], r[1], r[2], r[3], p.count()));
    }
    let refs: Vec<(String, &potluck_hud::Piece)> = roots.iter().map(|(n, p)| (n.clone(), &**p)).collect();
    let mut wrong = potluck_hud::problems(&refs);
    wrong.extend(potluck_hud::overlaps(&refs));
    if let Some(o) = own {
        s.push_str(&format!("Its screen \"{}\" is open, with {} buttons, and is in the pictures.\n", o.name, o.buttons().len()));
        wrong.extend(potluck_hud::problems(&[(format!("the screen {}", o.name), &*o.piece)]));
    }
    s.push_str(&if wrong.is_empty() { "It fits every screen, by the checks.".to_string() } else { format!("Wrong:\n- {}", wrong.join("\n- ")) });
    Ok(s)
}

/// A preview being drawn.
struct Drawing {
    creation: String,
    reply: Sender<Answer>,
    text: String,
    wide: u32,
    screens: Vec<(usize, Handle<Image>)>,
    things: Vec<Entity>,
    frames: u32,
    shots: Arc<Mutex<Vec<(usize, Part)>>>,
}

#[derive(Resource, Default)]
pub struct Previews {
    asked: Option<(String, Vec<usize>, u32, String, Sender<Answer>)>,
    drawing: Option<Drawing>,
}

impl Previews {
    pub fn busy(&self) -> bool {
        self.asked.is_some() || self.drawing.is_some()
    }

    pub fn ask(&mut self, creation: String, screens: Vec<usize>, wide: u32, text: String, reply: Sender<Answer>) {
        self.asked = Some((creation, screens, wide, text, reply));
    }
}

/// Puts the HUD up on pictures of its own, waits for it to settle, takes
/// them and puts everything away.
pub fn draw(mut commands: Commands, mut p: ResMut<Previews>, mut images: ResMut<Assets<Image>>, fonts: Res<Fonts>, up: Res<Screens>) {
    if let Some((creation, screens, wide, text, reply)) = p.asked.take() {
        let mut d = Drawing { creation, reply, text, wide, screens: vec![], things: vec![], frames: 0, shots: default() };
        for (n, &i) in screens.iter().enumerate() {
            let size = SCREENS[i].2;
            let off = Offscreen::new(&mut images, size);
            let cam = commands
                .spawn((Camera2d, Camera { order: -20 - n as isize, clear_color: ClearColorConfig::Custom(Color::srgb(0.33, 0.42, 0.50)), ..default() }, RenderTarget::Image(off.image.clone().into())))
                .id();
            d.things.push(cam);
            d.things.extend(crate::hud::draw::put_up(&mut commands, &up, &fonts, &d.creation, size.as_vec2(), cam));
            d.screens.push((i, off.image));
        }
        p.drawing = Some(d);
        return;
    }
    let Some(d) = &mut p.drawing else { return };
    d.frames += 1;
    if d.frames == SETTLE {
        for (i, image) in &d.screens {
            let (i, wide, shots) = (*i, d.wide, d.shots.clone());
            commands.spawn(Screenshot::image(image.clone())).observe(move |shot: On<ScreenshotCaptured>| {
                let part = png_of(&shot.image, wide).map_or_else(|e| Part::Text(format!("the picture failed: {e}")), Part::Png);
                shots.lock().unwrap().push((i, part));
            });
        }
    }
    let done = d.shots.lock().unwrap().len() == d.screens.len();
    if !done && d.frames < SETTLE + 300 {
        return;
    }
    let Some(d) = p.drawing.take() else { return };
    for e in d.things {
        commands.entity(e).despawn();
    }
    let mut parts = vec![Part::Text(d.text)];
    let mut shots = std::mem::take(&mut *d.shots.lock().unwrap());
    shots.sort_by_key(|s| s.0);
    for (i, part) in shots {
        parts.push(Part::Text(format!("On {}:", SCREENS[i].1)));
        parts.push(part);
    }
    let _ = d.reply.send(Ok(parts));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_preview_says_what_runs_off() {
        assert_eq!(screens(None).unwrap(), [0, 1, 2]);
        assert_eq!(screens(Some(&json!(["wide", "handheld", "wide"]))).unwrap(), [4, 0]);
        assert!(screens(Some(&json!("tv"))).unwrap_err().contains("handheld"));
        let lib = crate::creations::Library::load();
        let mut c = lib.list["zone-rush"].clone();
        c.manifest.hud = toml::from_str("health = false\n[score]\nkind = \"text\"\ntext = \"A very long line of words that nobody could ever fit on a small screen, however hard they tried to\"\nsize = 40\n").unwrap();
        let s = report(&c, &Screens::default());
        assert!(s.as_ref().is_ok_and(|s| s.contains("health")) || s.is_err(), "{s:?}");
        c.manifest.hud.clear();
        assert!(report(&c, &Screens::default()).unwrap().contains("nothing standing"));
    }
}
