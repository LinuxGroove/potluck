//! Arrange the HUD: a maker moves, restyles or turns off the parts of
//! Potluck's HUD in their own creation's `[hud]`, from the running game, and
//! sees each change at once. It writes the same lines in potluck.toml a
//! person would, leaving the rest of the file as it is, so changing it here
//! and in an editor never fight.

use std::collections::BTreeMap;

use bevy::prelude::*;
use potluck_hud::{Change, Kind as PieceKind, Piece, Place, FONTS, MARGIN, PARTS, TALL};
use serde_json::Value as Json;

use crate::creations::Library;
use crate::ui::{button, note, Act, Focus, Item, Kind, Screen, Toasts};

/// Colors to go through, by name. The color picker's own are for looks; a
/// HUD wants a few that read over a world.
const COLORS: &[(&str, &str)] = &[
    ("White", "#f5f7fa"),
    ("Gold", "#ffd84a"),
    ("Orange", "#ffa04a"),
    ("Red", "#e64a4a"),
    ("Pink", "#ff8fc0"),
    ("Purple", "#b28cff"),
    ("Blue", "#5aa9ff"),
    ("Teal", "#4ad9c8"),
    ("Mint", "#8df0a8"),
    ("Green", "#75c850"),
    ("Brown", "#b08050"),
    ("Dark", "#22262e"),
];

type Table = BTreeMap<String, Json>;

/// What's being arranged, while its screen is up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The creation, and its `[hud]` as it is on disk.
    pub on: Option<(String, Table)>,
    /// Everything (its font and color), or a part (one more than its place
    /// in `movable`).
    part: usize,
    /// Parts this game draws in its own code, which stand in place of what's
    /// said here (`hud::decide` says).
    pub drawn: std::collections::BTreeSet<String>,
    /// A part being carried, and how it was, for B.
    pub moving: Option<Change>,
}

/// The parts that can be moved and drawn otherwise, then those that are
/// only on or off.
fn parts() -> Vec<&'static potluck_hud::Part> {
    let (a, b): (Vec<_>, Vec<_>) = PARTS.iter().partition(|p| !p.styles.is_empty());
    a.into_iter().chain(b).collect()
}

/// A part's name as a player reads it.
fn title(name: &str) -> String {
    let words = match name {
        "xp" => "XP and level",
        "hunger" => "Food",
        "air" => "Breath",
        "held" => "Name of what's in hand",
        "effects" => "What's working on you",
        "meters" => "Others' meters",
        "map" => "Full map",
        "prompts" => "What you look at",
        "goal" => "Next goal",
        "world" => "World's name",
        "names" => "Name tags",
        "messages" => "Pop-up messages",
        _ => return name[..1].to_uppercase() + &name[1..],
    };
    words.into()
}

impl State {
    /// The part chosen, or none for everything.
    pub fn part(&self) -> Option<&'static str> {
        self.part.checked_sub(1).and_then(|i| parts().get(i).map(|p| p.name))
    }
}

fn change(table: &Table, part: &str) -> Change {
    table.get(part).and_then(|v| Change::read(part, v).ok()).unwrap_or_default()
}

/// The piece a part is now, for its size and place: how it would be drawn if
/// it were touched, when Potluck still draws it.
fn piece(c: &Change, part: &str) -> Option<Piece> {
    let mut c = c.clone();
    c.off = false;
    c.at = c.at.or(potluck_hud::part(part).map(|p| p.at));
    c.piece(part, None, None)
}

fn size(p: &Piece) -> Option<f32> {
    match p.kind {
        PieceKind::Slots => None,
        PieceKind::Text => Some(p.text_size),
        _ => p.size[0].or(Some(p.measure()[0])),
    }
}

fn color_name(c: Option<&str>) -> String {
    c.map_or("As it is".into(), |c| COLORS.iter().find(|k| k.1.eq_ignore_ascii_case(c)).map_or(c.to_string(), |k| k.0.to_string()))
}

fn swatch(c: Option<&str>) -> Option<[f32; 3]> {
    c.and_then(potluck_hud::color).map(|c| [c[0], c[1], c[2]].map(|v| v as f32 / 255.0))
}

/// The next of a list from where it is, round from the last to the first.
/// Something of the maker's own that's in no list steps to its start.
fn turn<'a>(list: &[&'a str], now: Option<&str>, way: i32) -> &'a str {
    let i = now.and_then(|n| list.iter().position(|l| l.eq_ignore_ascii_case(n))).unwrap_or(0) as i32;
    list[(i + way).rem_euclid(list.len() as i32) as usize]
}

pub fn page(focus: &Focus, lib: &Library) -> (String, Vec<Item>) {
    let name = "Arrange the HUD".to_string();
    let Some(c) = focus.arrange.on.as_ref().and_then(|(id, _)| lib.list.get(id)) else { return (name, vec![button("Back", Act::Back)]) };
    let hud = &c.manifest.hud;
    let row = |label: &str, key: &'static str, value: String, colour| Item { label: label.into(), kind: Kind::Choice { act: Act::ArrangeTurn(key, 1), value, colour } };
    let said = |k: &str| hud.get(k).and_then(Json::as_str);
    let part = focus.arrange.part();
    if let Some(part) = part.filter(|_| focus.arrange.moving.is_some()) {
        return (title(part), vec![note("Move it with the stick, the arrows or the mouse."), button("Put it here", Act::ArrangePut(true)), button("Back where it was", Act::ArrangePut(false))]);
    }
    let mut v = vec![];
    match part {
        None => {
            v.push(note(format!("How {} looks to everyone who plays it. Changes show at once.", c.manifest.name)));
            v.push(row("Part", "part", "Everything".into(), None));
            v.push(row("Font", "font", said("font").unwrap_or("Plain").into(), None));
            v.push(row("Color", "accent", color_name(said("accent")), swatch(said("accent"))));
        }
        Some(part) => {
            let ch = change(hud, part);
            let def = potluck_hud::part(part).unwrap();
            let p = piece(&ch, part);
            // what the market would say of it, or else what it is
            let wrong = p.as_ref().filter(|_| !ch.untouched() && !ch.off).map(|p| potluck_hud::problems(&[(title(part), p)])).unwrap_or_default();
            v.push(note(if focus.arrange.drawn.contains(part) {
                "This game draws its own in its code (client.luau), so change it there.".to_string()
            } else {
                wrong.first().cloned().unwrap_or_else(|| def.about.to_string())
            }));
            v.push(row("Part", "part", title(part), None));
            let style = if ch.off { "Off".into() } else if ch.untouched() { "As Potluck draws it".into() } else { title(ch.style.as_deref().unwrap_or(def.styles.first().unwrap_or(&"on"))) };
            v.push(row("Shown as", "style", style, None));
            if let Some(p) = p.filter(|_| !ch.off) {
                v.push(row("Place", "at", title(p.at.name()), None));
                v.push(button("Move it", Act::ArrangeMove));
                if let Some(s) = size(&p) {
                    v.push(row("Size", "size", format!("{}", s.round()), None));
                }
                let color = ch.write().and_then(|j| j.get("color").and_then(Json::as_str).map(String::from));
                v.push(row("Color", "color", color_name(color.as_deref()), swatch(color.as_deref())));
            }
        }
    }
    if focus.arrange.on.as_ref().is_some_and(|(_, was)| was != hud) {
        v.push(button("Undo all of it", Act::ArrangeUndo));
    }
    v.push(button("Done", Act::Back));
    (name, v)
}

/// What its choices do.
pub fn act(act: &Act, focus: &mut Focus, lib: &mut Library) {
    if let Act::Arrange(id) = act {
        if let Some(c) = lib.list.get(id).filter(|c| c.editable()) {
            focus.arrange = State { on: Some((id.clone(), c.manifest.hud.clone())), ..default() };
            focus.go(Screen::Arrange);
        }
        return;
    }
    let part = focus.arrange.part();
    let Some((id, was)) = focus.arrange.on.clone() else { return };
    let Some(c) = lib.list.get_mut(&id) else { return };
    let hud = &mut c.manifest.hud;
    let set = |hud: &mut Table, part: &str, c: Change| match c.write() {
        Some(v) => {
            hud.insert(part.into(), v);
        }
        None => {
            hud.remove(part);
        }
    };
    match act {
        Act::ArrangeTurn("part", way) => focus.arrange.part = (focus.arrange.part as i32 + way).rem_euclid(PARTS.len() as i32 + 1) as usize,
        Act::ArrangeTurn("font", way) => {
            let to = turn(FONTS, hud.get("font").and_then(Json::as_str), *way);
            hud.insert("font".into(), to.into());
        }
        Act::ArrangeTurn(key @ ("accent" | "color"), way) => {
            // the first is none: the color it has anyway
            let list: Vec<&str> = std::iter::once("").chain(COLORS.iter().map(|c| c.1)).collect();
            let ch = part.map(|p| change(hud, p));
            let now = match &ch {
                None => hud.get("accent").and_then(Json::as_str).map(String::from),
                Some(c) => c.write().and_then(|j| j.get("color").and_then(Json::as_str).map(String::from)),
            };
            let to = turn(&list, now.as_deref(), *way);
            match (ch, part) {
                (Some(mut ch), Some(part)) if *key == "color" && potluck_hud::part(part).is_some_and(|p| !p.styles.is_empty()) => {
                    ch.color = potluck_hud::color(to);
                    set(hud, part, ch);
                }
                (Some(_), _) => {}
                _ if to.is_empty() => {
                    hud.remove("accent");
                }
                _ => {
                    hud.insert("accent".into(), to.into());
                }
            }
        }
        Act::ArrangeTurn(key, way) => {
            let Some(part) = part else { return };
            let def = potluck_hud::part(part).unwrap();
            let mut ch = change(hud, part);
            if *key != "style" && def.styles.is_empty() {
                return;
            }
            match *key {
                "style" => {
                    let list: Vec<&str> = ["", "off"].into_iter().chain(def.styles.iter().copied()).collect();
                    let now = if ch.off { "off" } else if ch.untouched() { "" } else { ch.style.as_deref().unwrap_or(def.styles.first().copied().unwrap_or("")) };
                    ch = match turn(&list, Some(now), *way) {
                        "" => Change::default(),
                        "off" => Change { off: true, ..default() },
                        s => Change { style: Some(s.into()), off: false, ..ch },
                    };
                }
                "at" => {
                    let list: Vec<&str> = Place::ALL.iter().map(|p| p.0).collect();
                    let at = turn(&list, Some(ch.at.unwrap_or(def.at).name()), *way);
                    (ch.at, ch.offset) = (Place::read(at), None);
                }
                "size" => {
                    let Some(now) = piece(&ch, part).as_ref().and_then(size) else { return };
                    let step = if now < 40.0 { 2.0 } else { 10.0 };
                    ch.size = Some((((now + step * *way as f32) / step).round() * step).clamp(12.0, 600.0));
                }
                _ => return,
            }
            set(hud, part, ch);
        }
        Act::ArrangeMove => focus.arrange.moving = part.map(|p| change(hud, p)),
        Act::ArrangePut(here) => {
            if let (Some(was), false, Some(part)) = (focus.arrange.moving.take(), *here, part) {
                set(hud, part, was);
            }
            focus.sel = 0;
        }
        Act::ArrangeUndo => *hud = was,
        _ => {}
    }
}

/// Where a piece this big goes to have its middle at `to`: the nearest edge
/// or middle to hang from, so it's in the same place on wider screens too,
/// and how far from there. Near a middle it settles on it.
fn hang(to: Vec2, long: [f32; 2], wide: f32) -> (Place, [f32; 2]) {
    let mut side = [0; 2];
    let mut off = [0.0; 2];
    for (i, room) in [wide, TALL].into_iter().enumerate() {
        let half = long[i] / 2.0;
        let mid = to[i].clamp(half.min(room / 2.0), (room - half).max(room / 2.0));
        side[i] = if mid < room / 3.0 { -1 } else if mid > room * 2.0 / 3.0 { 1 } else { 0 };
        off[i] = match side[i] {
            -1 => mid - half - MARGIN,
            1 => room - mid - half - MARGIN,
            _ => mid - room / 2.0,
        };
        // the edges' own margin and the middle pull
        if off[i].abs() < 8.0 {
            off[i] = 0.0;
        }
    }
    let place = Place::ALL.iter().find(|p| p.1.sides() == (side[0], side[1])).unwrap().1;
    (place, off.map(f32::round))
}

/// Carries the part along with the stick, the arrows or the pointer.
#[allow(clippy::too_many_arguments)]
pub fn carry(
    c: Res<crate::input::Controls>,
    focus: Res<Focus>,
    mut lib: ResMut<Library>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    time: Res<Time>,
    // the part's middle, kept between frames so settling on an edge doesn't hold it there
    mut at: Local<Option<Vec2>>,
    mut pointer: Local<Option<Vec2>>,
) {
    let cursor = windows.single().ok().and_then(|w| w.cursor_position());
    let pointed = cursor.filter(|c| pointer.is_some_and(|p| p != *c));
    *pointer = cursor;
    let (Some(part), Some((id, _)), true) = (focus.arrange.part(), &focus.arrange.on, focus.screen == Screen::Arrange && focus.arrange.moving.is_some()) else {
        *at = None;
        return;
    };
    let (Ok(w), Some(cr)) = (windows.single(), lib.list.get(id)) else { return };
    let wide = w.width() / w.height().max(1.0) * TALL;
    let mut ch = change(&cr.manifest.hud, part);
    let Some(p) = piece(&ch, part) else { return };
    let s = p.stands(wide);
    let from = at.unwrap_or(Vec2::new(s[0] + s[2], s[1] + s[3]) / 2.0);
    let nudge = Vec2::new(c.right as i32 as f32 - c.left as i32 as f32, c.down as i32 as f32 - c.up as i32 as f32) * 4.0;
    let glide = Vec2::new(c.mv.x, -c.mv.y) * 320.0 * time.delta_secs().min(0.05);
    let to = match pointed {
        Some(p) => p * TALL / w.height().max(1.0),
        None => from + if glide == Vec2::ZERO { nudge } else { glide },
    };
    let long = p.measure();
    let to = to.clamp(Vec2::ZERO, Vec2::new(wide, TALL));
    *at = Some(to);
    if to == from {
        return;
    }
    let (place, off) = hang(to, long, wide);
    if (ch.at, ch.offset) != (Some(place), Some(off)) {
        (ch.at, ch.offset, ch.off) = (Some(place), Some(off), false);
        if let (Some(v), Some(c)) = (ch.write(), lib.list.get_mut(id)) {
            c.manifest.hud.insert(part.into(), v);
        }
    }
}

/// Once the screen's left, by whatever way, what changed is written.
pub fn keep(mut focus: ResMut<Focus>, mut lib: ResMut<Library>, mut toasts: ResMut<Toasts>) {
    if focus.screen == Screen::Arrange || focus.arrange.on.is_none() {
        return;
    }
    let Some((id, was)) = std::mem::take(&mut focus.arrange).on else { return };
    let Some(c) = lib.list.get_mut(&id).filter(|c| c.manifest.hud != was) else { return };
    let Some(path) = c.dir.as_ref().map(|d| d.join("potluck.toml")) else { return };
    let done = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| written(&text, &was, &c.manifest.hud)).and_then(|text| {
        std::fs::write(&path, &text).map_err(|e| e.to_string())?;
        c.files.insert("potluck.toml".into(), text);
        Ok(())
    });
    toasts.push(match done {
        Ok(()) => format!("Kept in {}'s potluck.toml.", c.manifest.name),
        Err(e) => {
            c.manifest.hud = was;
            format!("Couldn't keep the HUD: {e}")
        }
    });
}

/// potluck.toml with what changed in `[hud]`, every other line, comment and
/// space as it was.
fn written(text: &str, was: &Table, now: &Table) -> Result<String, String> {
    use toml_edit::{DocumentMut, InlineTable, Item as Toml, Table as TomlTable, Value};
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| format!("potluck.toml: {}", e.message()))?;
    fn value(j: &Json) -> Value {
        match j {
            Json::Bool(b) => (*b).into(),
            Json::Number(n) => n.as_i64().map_or_else(|| n.as_f64().unwrap_or(0.0).into(), Value::from),
            Json::Array(a) => Value::Array(a.iter().map(value).collect()),
            Json::Object(o) => Value::InlineTable(o.iter().map(|(k, v)| (k.as_str(), value(v))).collect::<InlineTable>()),
            _ => j.as_str().unwrap_or("").into(),
        }
    }
    let hud = doc.entry("hud").or_insert_with(|| Toml::Table(TomlTable::new())).as_table_like_mut().ok_or("[hud] in potluck.toml isn't a table")?;
    for k in was.keys().filter(|k| !now.contains_key(*k)) {
        hud.remove(k);
    }
    for (k, v) in now.iter().filter(|(k, v)| was.get(*k) != Some(v)) {
        let mut new = value(v);
        // a comment after it stays
        match hud.get(k).and_then(Toml::as_value) {
            Some(old) => *new.decor_mut() = old.decor().clone(),
            None => {
                hud.remove(k);
            }
        }
        match hud.get_mut(k) {
            Some(old) => *old = Toml::Value(new),
            None => {
                hud.insert(k, Toml::Value(new));
            }
        }
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(toml: &str) -> Table {
        toml::from_str::<BTreeMap<String, Table>>(toml).unwrap().remove("hud").unwrap_or_default()
    }

    /// Changing the HUD leaves the rest of a maker's file alone.
    #[test]
    fn arranging_writes_only_what_changed() {
        let text = "name = \"Mine\" # my game\n\n[hud]\n# the game's own\nfont = \"Block\"  # big\nhealth = \"off\" # nobody dies\nxp = \"off\"\n\n[knobs]\nspeed = 2\n";
        let was = table("[hud]\nfont = \"Block\"\nhealth = \"off\"\nxp = \"off\"");
        let mut now = was.clone();
        now.insert("health".into(), Change { style: Some("orb".into()), at: Some(Place::BottomLeft), offset: Some([12.4, 0.0]), ..default() }.write().unwrap());
        now.remove("xp");
        now.insert("minimap".into(), "off".into());
        let out = written(text, &was, &now).unwrap();
        assert!(out.starts_with("name = \"Mine\" # my game\n\n[hud]\n# the game's own\nfont = \"Block\"  # big\nhealth = {") && out.contains("} # nobody dies\n") && out.contains("[knobs]\nspeed = 2\n") && !out.contains("xp"), "{out}");
        assert_eq!(table(&out.split("[knobs]").next().unwrap().replace("name = \"Mine\" # my game", "")), now);
        // and a file with no [hud] gets one
        let out = written("name = \"Mine\"\n", &Table::new(), &now).unwrap();
        assert!(out.starts_with("name = \"Mine\"\n") && out.contains("[hud]\n"), "{out}");
    }

    /// A part carried somewhere stands there, on screens of any shape.
    #[test]
    fn a_part_stays_where_it_was_put() {
        for wide in [900.0, 1280.0, 1680.0] {
            for to in [[120.0, 90.0], [wide - 80.0, 400.0], [wide / 2.0 + 60.0, 650.0], [2.0, 719.0]] {
                let mut p = Piece::new(PieceKind::Ring);
                (p.at, p.offset) = hang(Vec2::from(to), p.measure(), wide);
                let s = p.stands(wide);
                assert!(s[0] >= 0.0 && s[1] >= 0.0 && s[2] <= wide && s[3] <= TALL, "{to:?} {s:?}");
                let mid = [(s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0];
                assert!((mid[0] - to[0].clamp(48.0, wide - 48.0)).abs() <= 8.5 && (mid[1] - to[1].clamp(48.0, TALL - 48.0)).abs() <= 8.5, "{to:?} {mid:?}");
            }
        }
    }

    /// Every part can be gone through by hand, each change being one the
    /// game reads back.
    #[test]
    fn every_part_turns_through_what_it_can_be() {
        let mut lib = Library::load();
        let mut c = crate::shapes::SHAPES[0].creation();
        c.origin = crate::creations::Origin::Mine;
        c.id = "arranged".into();
        lib.list.insert(c.id.clone(), c);
        let mut focus = Focus::default();
        act(&Act::Arrange("arranged".into()), &mut focus, &mut lib);
        assert!(focus.screen == Screen::Arrange);
        for _ in 0..=PARTS.len() {
            for key in ["style", "at", "size", "color", "accent", "font"] {
                for way in [1, 1, 1, -1] {
                    act(&Act::ArrangeTurn(key, way), &mut focus, &mut lib);
                    potluck_hud::Def::read(&lib.list["arranged"].manifest.hud).unwrap();
                    let items = page(&focus, &lib).1;
                    assert!(items.iter().filter(|i| i.selectable()).count() <= 9);
                }
            }
            act(&Act::ArrangeTurn("part", 1), &mut focus, &mut lib);
        }
        assert_eq!(focus.arrange.part(), None, "round to everything again");
        act(&Act::ArrangeUndo, &mut focus, &mut lib);
        assert_eq!(lib.list["arranged"].manifest.hud, focus.arrange.on.as_ref().unwrap().1);
    }
}
