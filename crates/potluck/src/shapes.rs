//! Starting shapes: small whole games a player begins one of their own from
//! (New game in the Workshop, the dev bridge's `new_game`). They live in
//! `creations/shapes/`, apart from the base creations, so they're never
//! listed, run or shared as games of Potluck's.

use crate::creations::{Creation, Library, Manifest, Origin};
use crate::ui::{Act, Focus, Item, Kind, Screen};

pub struct Shape {
    pub id: &'static str,
    /// What kind of game it is, as New game lists it.
    pub name: &'static str,
    /// The game it is before anyone changes it.
    pub game: &'static str,
    pub about: &'static str,
    files: &'static [(&'static str, &'static str)],
}

/// The helper every game played in rounds carries, from Zone Rush.
const ROUND: &str = include_str!("../../../creations/zone-rush/round.luau");

macro_rules! files {
    ($dir:literal) => {
        &[
            ("potluck.toml", include_str!(concat!("../../../creations/", $dir, "/potluck.toml"))),
            ("main.luau", include_str!(concat!("../../../creations/", $dir, "/main.luau"))),
            ("client.luau", include_str!(concat!("../../../creations/", $dir, "/client.luau"))),
            ("test.luau", include_str!(concat!("../../../creations/", $dir, "/test.luau"))),
        ]
    };
}

pub const SHAPES: &[Shape] = &[
    Shape { id: "team-arena", name: "Team arena", game: "Zone Rush", about: "Two teams race to hold the middle of a platform. Rounds, teams, a score at the top of the screen.", files: files!("zone-rush") },
    Shape { id: "obstacle-run", name: "Obstacle run", game: "Sky Hop", about: "A course in the sky against the clock. The course is a list of pieces you can put in any order.", files: files!("shapes/obstacle-run") },
    Shape { id: "gem-garden", name: "Collect and upgrade", game: "Gem Garden", about: "Pick gems, sell them, buy upgrades. It has a shop, and keeps what each player earned.", files: files!("shapes/gem-garden") },
    Shape { id: "lantern-watch", name: "Co-op defense", game: "Lantern Watch", about: "Everyone on one side against waves of gloops. The waves are a list, one line each.", files: files!("shapes/lantern-watch") },
    Shape { id: "hush-hour", name: "Hide and seek", game: "Hush Hour", about: "Some hide in a garden, some seek. The garden is a map drawn in letters.", files: files!("shapes/hush-hour") },
    Shape { id: "holiday-hunt", name: "Holiday hunt", game: "Holiday Hunt", about: "Everyone finds the hidden treats together. The village dresses up for the holiday by itself, and holiday games get a row and a jam of their own.", files: files!("shapes/holiday-hunt") },
    Shape { id: "lost-kite", name: "Story walk", game: "The Lost Kite", about: "People to talk to, a path to follow and a story told in pages, with a camera for each scene.", files: files!("shapes/lost-kite") },
];

pub fn find(id: &str) -> Option<&'static Shape> {
    SHAPES.iter().find(|s| s.id == id)
}

impl Shape {
    /// Its files as a game of the player's own: under their name for it, and
    /// theirs, with the notes in potluck.toml left as they are.
    pub fn files(&self, name: &str, by: &str, about: &str) -> std::collections::BTreeMap<String, String> {
        let mut out: std::collections::BTreeMap<String, String> = self.files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect();
        if self.files.iter().any(|(_, t)| t.contains("require(\"./round\")")) {
            out.insert("round.luau".into(), ROUND.into());
        }
        let quoted = |s: &str| toml::Value::String(s.chars().filter(|c| !c.is_control()).collect()).to_string();
        let mut head = true;
        let text: String = out["potluck.toml"]
            .lines()
            .map(|l| {
                head &= !l.starts_with('[');
                let line = match l.split_once(" = ").filter(|_| head) {
                    Some(("name", _)) => format!("name = {}", quoted(name)),
                    Some(("by", _)) => format!("by = {}", quoted(by)),
                    Some(("about", _)) if !about.is_empty() => format!("about = {}", quoted(about)),
                    _ => l.to_string(),
                };
                line + "\n"
            })
            .collect();
        out.insert("potluck.toml".into(), text);
        // and what it says of itself on the screen, where the code spells it out
        let plain: String = name.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"");
        for text in out.iter_mut().filter(|(n, _)| n.ends_with(".luau")).map(|(_, t)| t) {
            *text = text.lines().map(|l| if l.trim_start().starts_with("--") { l.to_string() } else { l.replace(self.game, &plain) } + "\n").collect();
        }
        out
    }

    /// The shape as it is, to run or read.
    pub fn creation(&self) -> Creation {
        let files = self.files(self.game, "Potluck", "");
        let manifest: Manifest = toml::from_str(&files["potluck.toml"]).unwrap_or_default();
        Creation { id: self.id.into(), manifest, files, dir: None, origin: Origin::Base, stamp: Default::default(), knobs: Default::default(), code: None, all_ages: true }
    }
}

/// A game's name as typed, tidied, or why it won't do.
pub fn name(typed: &str) -> Result<String, String> {
    let name = typed.trim();
    if !(2..=40).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err("A game's name is 2 to 40 letters.".into());
    }
    Ok(name.to_string())
}

/// What New game's choices do. `by` is the player's name; what comes next
/// (playing it) goes in `queue`.
pub fn acts(act: &Act, focus: &mut Focus, lib: &mut Library, by: &str, in_world: bool, toasts: &mut crate::ui::Toasts, queue: &mut Vec<Act>) {
    match act {
        Act::OpenNewGame => {
            focus.status.clear();
            focus.fields.remove("game_name");
            focus.go(Screen::NewGame);
        }
        Act::PickShape(id) => {
            focus.status.clear();
            focus.go(Screen::NameGame(id.clone()));
            focus.to_field = true;
        }
        Act::MakeGame(id, play) => {
            let Some(shape) = find(id) else { return };
            let typed = focus.fields.get("game_name").cloned().unwrap_or_default();
            match name(&typed).and_then(|n| lib.start_from(shape, &n, by, "")) {
                Ok(new) => {
                    focus.fields.remove("game_name");
                    focus.status.clear();
                    if let Some(dir) = lib.list.get(&new).and_then(|c| c.dir.as_deref()) {
                        toasts.push(format!("Your game is in {}. Change its files in any editor and save: it reloads as you play.", crate::game::short_path(dir)));
                    }
                    if *play && !in_world {
                        queue.push(Act::SoloGame(new));
                    } else {
                        // B goes back to the Workshop, not to naming it again
                        focus.go(Screen::Library);
                        focus.enter_inside(new);
                    }
                }
                Err(e) => focus.status = e,
            }
        }
        _ => {}
    }
}

/// New game: the shapes, by what kind of game each is.
pub fn list_page() -> (String, Vec<Item>) {
    let mut v: Vec<Item> = SHAPES.iter().map(|s| Item { label: s.name.into(), kind: Kind::Go(Act::PickShape(s.id.into()), format!("like {}", s.game)) }).collect();
    v.push(crate::ui::button("Make with an AI helper", Act::OpenHelper));
    v.push(crate::ui::button("Back", Act::Back));
    ("New game".into(), v)
}

/// One shape: what it is, a name for the player's own, and making it.
pub fn name_page(focus: &Focus, id: &str, in_world: bool) -> (String, Vec<Item>) {
    let Some(s) = find(id) else { return ("New game".into(), vec![crate::ui::button("Back", Act::Back)]) };
    let typed = focus.fields.get("game_name").cloned().unwrap_or_default();
    let mut v = vec![crate::ui::note(s.about), Item { label: "What's your game called?".into(), kind: Kind::Field { key: "game_name".into(), value: typed } }];
    if !in_world {
        v.push(crate::ui::button("Make it and play", Act::MakeGame(id.into(), true)));
    }
    v.push(crate::ui::button("Make it and look inside", Act::MakeGame(id.into(), false)));
    v.push(crate::ui::note(if focus.status.is_empty() { "It's a whole game from the start. Change anything while it runs." } else { focus.status.as_str() }));
    v.push(crate::ui::button("Back", Act::Back));
    (s.name.into(), v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each shape is a mini game with a look of its own that keeps its notes
    /// and passes its tests as someone's own game.
    #[test]
    fn every_starting_shape_is_a_whole_game_with_its_own_screen() {
        for s in SHAPES {
            let files = s.files("Ada's \"Game\"", "Ada", "About it");
            let m: Manifest = toml::from_str(&files["potluck.toml"]).unwrap_or_else(|e| panic!("{}: {e}", s.id));
            assert_eq!((m.name.as_str(), m.by.as_str(), m.about.as_str()), ("Ada's \"Game\"", "Ada", "About it"));
            assert!(m.minigame && m.client.is_some() && !m.hud.is_empty(), "{} has a screen of its own", s.id);
            let c = s.creation();
            assert_eq!(c.manifest.name, s.game);
            // renamed, no code still says the example's name, and it all still reads
            let left: Vec<&str> = files.iter().filter(|(n, _)| n.ends_with(".luau")).flat_map(|(_, t)| t.lines()).filter(|l| !l.trim_start().starts_with("--") && l.contains(s.game)).collect();
            assert!(left.is_empty(), "{}: {left:?}", s.id);
            let renamed = Creation { files: files.clone(), manifest: m, ..c.clone() };
            assert!(crate::check::check(&renamed).is_empty(), "{}: {:?}", s.id, crate::check::check(&renamed));
            assert!(crate::check::check(&c).is_empty(), "{}: {:?}", s.id, crate::check::check(&c));
            let report = crate::testing::run(&c, &crate::world::generate(crate::SEED));
            assert!(report.passed(), "{}", report.text());
        }
    }
}
