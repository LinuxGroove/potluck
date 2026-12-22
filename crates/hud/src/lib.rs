//! What a creation may do with a player's screen (`@potluck/hud` and
//! `[hud]` in potluck.toml): the parts of Potluck's own HUD by name, the
//! pieces a maker builds their own from, and the checks that say whether it
//! all fits every screen. The game draws from these types and the market
//! checks with them, so both always agree.
//!
//! Sizes are for a screen 720 lines tall and scale with its height, as the
//! game's menus do, so a piece takes the same share of a handheld as of 4K.

pub mod tunes;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// A part of Potluck's own HUD.
pub struct Part {
    pub name: &'static str,
    pub about: &'static str,
    /// How it can be drawn instead, the first being what it is unless said.
    /// None: it's on or off, and stays where it is.
    pub styles: &'static [&'static str],
    /// Where it goes when it's restyled and nothing says where.
    pub at: Place,
}

/// Every part a game can turn off, move or restyle on its own. Names never
/// change and are only ever added to; a part added later stays as it is in
/// games that don't name it.
pub const PARTS: &[Part] = &[
    Part { name: "hotbar", about: "The nine slots along the bottom", styles: &["slots", "held"], at: Place::Bottom },
    Part { name: "health", about: "Health", styles: &["bar", "orb", "ring", "segments", "number"], at: Place::BottomLeft },
    Part { name: "hunger", about: "Food", styles: &["bar", "orb", "ring", "segments", "number"], at: Place::BottomRight },
    Part { name: "armor", about: "How much of a hit armor takes", styles: &["bar", "orb", "ring", "segments", "number"], at: Place::BottomLeft },
    Part { name: "air", about: "Breath under water", styles: &["bar", "orb", "ring", "segments", "number"], at: Place::Bottom },
    Part { name: "xp", about: "XP and the level", styles: &["bar", "orb", "ring", "segments", "number"], at: Place::Bottom },
    Part { name: "effects", about: "What's working on you, at the bottom left", styles: &[], at: Place::BottomLeft },
    Part { name: "meters", about: "Bars other creations show beside health", styles: &[], at: Place::Bottom },
    Part { name: "minimap", about: "The little map", styles: &["round", "square", "parchment"], at: Place::TopRight },
    Part { name: "coordinates", about: "Where you are, in numbers", styles: &["number"], at: Place::TopRight },
    Part { name: "waypoints", about: "Waypoints' names over the world", styles: &[], at: Place::Center },
    Part { name: "map", about: "The full map's screen", styles: &[], at: Place::Center },
    Part { name: "crosshair", about: "The mark in the middle", styles: &["plus", "dot", "circle"], at: Place::Center },
    Part { name: "held", about: "The name of what's in hand", styles: &["text"], at: Place::Bottom },
    Part { name: "prompts", about: "The name of what you look at, and what a button does", styles: &[], at: Place::Top },
    Part { name: "goal", about: "The next goal", styles: &[], at: Place::TopLeft },
    Part { name: "world", about: "The world's name and who's in it", styles: &[], at: Place::TopLeft },
    Part { name: "names", about: "Names over players and creatures", styles: &[], at: Place::Center },
    Part { name: "messages", about: "Short messages that pop up", styles: &[], at: Place::Top },
    Part { name: "backpack", about: "The backpack's and the Blocks' screens", styles: &[], at: Place::Center },
    Part { name: "hand", about: "The hand and what it holds, in first person", styles: &[], at: Place::BottomRight },
];

pub fn part(name: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| p.name == name)
}

/// The most pieces one creation's HUD and screens hold altogether, how many
/// stand on their own, and how deep they go in each other.
pub const MAX_PIECES: usize = 400;
pub const MAX_ROOTS: usize = 24;
pub const MAX_SCREENS: usize = 16;
pub const MAX_DEPTH: usize = 10;
/// How long a piece's text may be.
pub const MAX_TEXT: usize = 400;
/// The smallest text that reads on a handheld, at 720 lines.
pub const SMALLEST_TEXT: f32 = 12.0;
/// Pictures a creation may draw for its screens, and how big.
pub const MAX_PICTURES: usize = 32;
pub const MAX_PICTURE: usize = 64;

/// The fonts a game can use, by the name makers write.
pub const FONTS: &[&str] = &["Plain", "Bold", "Block", "Round", "Old book", "Carved", "Handwritten", "Cartoon", "Spooky", "Terminal", "Space", "Stencil"];

/// How wide a font's letters are for their size: a little over, since what
/// fits is worked out from it.
pub fn letters(font: Option<&str>) -> f32 {
    match font {
        Some("Block") => 0.68,
        Some("Space") => 0.67,
        Some("Stencil") => 0.64,
        Some("Round") => 0.58,
        Some("Handwritten" | "Cartoon" | "Spooky" | "Terminal") => 0.45,
        _ => 0.55,
    }
}

/// How wide a screen is for its height, narrowest first: 5:4, 4:3, 16:10
/// (handhelds and laptops), 16:9 and 21:9.
pub const SHAPES: &[(&str, f32)] = &[("5:4", 1.25), ("4:3", 4.0 / 3.0), ("16:10 (handhelds)", 1.6), ("16:9", 16.0 / 9.0), ("21:9", 21.0 / 9.0)];
pub const TALL: f32 = 720.0;

/// Where something hangs on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Place {
    pub const ALL: &'static [(&'static str, Place)] = &[
        ("top left", Place::TopLeft),
        ("top", Place::Top),
        ("top right", Place::TopRight),
        ("left", Place::Left),
        ("center", Place::Center),
        ("right", Place::Right),
        ("bottom left", Place::BottomLeft),
        ("bottom", Place::Bottom),
        ("bottom right", Place::BottomRight),
    ];

    pub fn read(s: &str) -> Option<Place> {
        let s = s.trim().to_lowercase().replace(['_', '-'], " ");
        Place::ALL.iter().find(|(n, _)| *n == s).map(|p| p.1)
    }

    pub fn name(self) -> &'static str {
        Place::ALL.iter().find(|(_, p)| *p == self).unwrap().0
    }

    /// Which way it hangs across and down: -1 at the left or top, 0 in the middle, 1 at the right or bottom.
    pub fn sides(self) -> (i32, i32) {
        let i = Place::ALL.iter().position(|(_, p)| *p == self).unwrap() as i32;
        (i % 3 - 1, i / 3 - 1)
    }
}

/// A color as makers write one: `#rrggbb` or `#rrggbbaa`.
pub fn color(s: &str) -> Option<[u8; 4]> {
    let h = s.trim().strip_prefix('#')?;
    if !h.is_ascii() || !(h.len() == 6 || h.len() == 8) {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?, if h.len() == 8 { b(6)? } else { 255 }])
}

/// Something shown: said outright, or tied to a value that changes
/// (`hud.bind("health")`), so the game redraws it only when it does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shown {
    Number(f64),
    Words(String),
    /// A value's name, and the words round it with `{}` where it goes.
    Bound(String, Option<String>),
}

impl Shown {
    fn read(v: &Json) -> Option<Shown> {
        match v {
            Json::Number(n) => n.as_f64().map(Shown::Number),
            Json::Bool(b) => Some(Shown::Number(*b as u8 as f64)),
            Json::String(s) => Some(Shown::Words(s.chars().filter(|c| *c == '\n' || !c.is_control()).take(MAX_TEXT).collect())),
            Json::Object(o) => {
                let name = o.get("bind")?.as_str()?;
                name_ok(name).then(|| Shown::Bound(name.to_string(), o.get("words").and_then(Json::as_str).map(|w| w.chars().take(80).collect())))
            }
            _ => None,
        }
    }
}

/// A name for a value, a screen or a piece: letters, numbers, `_`, `-`.
pub fn name_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// One thing behind others, all in the same place.
    Box,
    Row,
    Column,
    Grid,
    Text,
    /// A picture drawn in letters (`[pictures.name]`).
    Picture,
    /// A block's or an item's icon, by its name.
    Item,
    /// What a creature or a creation looks like, by the creation's id.
    Creature,
    Bar,
    /// A circle that fills round its edge.
    Ring,
    /// A round glass that fills from the bottom.
    Orb,
    /// A row of ticks that go out one by one.
    Segments,
    /// Seconds as minutes and seconds.
    Timer,
    /// The hotbar's slots.
    Slots,
    Map,
    Button,
    /// Room between things, taking what's left.
    Space,
}

pub const KINDS: &[(&str, Kind)] = &[
    ("box", Kind::Box),
    ("row", Kind::Row),
    ("column", Kind::Column),
    ("grid", Kind::Grid),
    ("text", Kind::Text),
    ("picture", Kind::Picture),
    ("item", Kind::Item),
    ("creature", Kind::Creature),
    ("bar", Kind::Bar),
    ("ring", Kind::Ring),
    ("orb", Kind::Orb),
    ("segments", Kind::Segments),
    ("timer", Kind::Timer),
    ("slots", Kind::Slots),
    ("map", Kind::Map),
    ("button", Kind::Button),
    ("space", Kind::Space),
];

impl Kind {
    pub fn name(self) -> &'static str {
        KINDS.iter().find(|(_, k)| *k == self).unwrap().0
    }
    pub fn holds(self) -> bool {
        matches!(self, Kind::Box | Kind::Row | Kind::Column | Kind::Grid | Kind::Button)
    }
}

/// One piece of a maker's HUD or screen, and what's in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub kind: Kind,
    pub at: Place,
    /// How far from there, in from the edges.
    pub offset: [f32; 2],
    /// Width and height; none is as big as it needs.
    pub size: [Option<f32>; 2],
    pub pad: f32,
    pub gap: f32,
    pub columns: u32,
    /// What it's drawn in: words, a bar's fill.
    pub color: Option<[u8; 4]>,
    /// What's behind it.
    pub back: Option<[u8; 4]>,
    pub border: f32,
    pub border_color: Option<[u8; 4]>,
    pub round: f32,
    /// Its words, or a label in the middle of a ring.
    pub text: Option<Shown>,
    pub text_size: f32,
    pub font: Option<String>,
    /// "left", "center" or "right": how words sit, and things across a column.
    pub align: i8,
    pub value: Option<Shown>,
    pub max: Option<Shown>,
    /// An item's, a picture's or a creature's name.
    pub name: Option<Shown>,
    pub style: String,
    /// Shown only while this is neither 0 nor empty.
    pub show: Option<Shown>,
    /// A map's marks: a value holding a list of places (`hud.bind("marks")`).
    pub marks: Option<Shown>,
    /// Whether a map shows the players and creatures near: only when asked,
    /// so a hiding game gives nobody away.
    pub players: bool,
    /// Blocks across each pixel of a map.
    pub zoom: f32,
    /// A button's number among the creation's functions.
    pub press: Option<u32>,
    pub children: Vec<Piece>,
}

impl Piece {
    pub fn new(kind: Kind) -> Piece {
        Piece {
            kind,
            at: Place::Center,
            offset: [0.0; 2],
            size: [None; 2],
            pad: 0.0,
            gap: 6.0,
            columns: 4,
            color: None,
            back: None,
            border: 0.0,
            border_color: None,
            round: 0.0,
            text: None,
            text_size: 18.0,
            font: None,
            align: 0,
            value: None,
            max: None,
            name: None,
            style: String::new(),
            show: None,
            marks: None,
            players: false,
            zoom: 1.0,
            press: None,
            children: vec![],
        }
    }

    /// How many pieces it is, itself and everything in it.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Piece::count).sum::<usize>()
    }

    pub fn each(&self, f: &mut impl FnMut(&Piece)) {
        f(self);
        self.children.iter().for_each(|c| c.each(f));
    }

    /// Reads one as a maker wrote it, with plain words for what's wrong.
    /// `path` says which it is.
    pub fn read(v: &Json, path: &str) -> Result<Piece, String> {
        Self::read_in(v, path, 0)
    }

    fn read_in(v: &Json, path: &str, depth: usize) -> Result<Piece, String> {
        if depth >= MAX_DEPTH {
            return Err(format!("{path} has pieces in pieces more than {MAX_DEPTH} deep"));
        }
        let Json::Object(t) = v else { return Err(format!("{path} is a table, like hud.text {{ text = \"Hello\" }}")) };
        let kind = t.get("kind").and_then(Json::as_str).unwrap_or("box");
        let Some((_, kind)) = KINDS.iter().find(|(n, _)| *n == kind) else {
            return Err(format!("{path} has no piece called \"{kind}\" (there are: {})", KINDS.iter().map(|k| k.0).collect::<Vec<_>>().join(", ")));
        };
        let mut p = Piece::new(*kind);
        let what = |k: &str| format!("{path}'s {k}");
        for (k, v) in t {
            let num = |least: f64, most: f64| -> Result<f32, String> {
                let n = v.as_f64().ok_or_else(|| format!("{} is a number", what(k)))?;
                if !n.is_finite() || n < least || n > most {
                    return Err(format!("{} is from {least} to {most}", what(k)));
                }
                Ok(n as f32)
            };
            let word = || v.as_str().ok_or_else(|| format!("{} is words in quotes", what(k)));
            let shade = || -> Result<Option<[u8; 4]>, String> { color(word()?).map(Some).ok_or_else(|| format!("{} is a color like \"#ffd98a\"", what(k))) };
            let shown = || Shown::read(v).map(Some).ok_or_else(|| format!("{} is a number, words or hud.bind(\"name\")", what(k)));
            match k.as_str() {
                "kind" => {}
                "at" => p.at = place(word()?, &what(k))?,
                "offset" => {
                    let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| format!("{} is two numbers, like {{ 20, 0 }}", what(k)))?;
                    for (i, n) in a.iter().enumerate() {
                        p.offset[i] = n.as_f64().filter(|n| n.abs() <= 1000.0).ok_or_else(|| format!("{} is two numbers up to 1000", what(k)))? as f32;
                    }
                }
                "size" => {
                    let n = num(1.0, 1600.0)?;
                    p.size = match kind {
                        Kind::Bar | Kind::Segments => [Some(n), p.size[1]],
                        Kind::Text | Kind::Button | Kind::Timer => {
                            p.text_size = n.min(200.0);
                            p.size
                        }
                        _ => [Some(n), Some(n)],
                    };
                }
                "width" => p.size[0] = Some(num(1.0, 1600.0)?),
                "height" => p.size[1] = Some(num(1.0, TALL as f64)?),
                "pad" => p.pad = num(0.0, 200.0)?,
                "gap" => p.gap = num(0.0, 200.0)?,
                "columns" => p.columns = num(1.0, 20.0)? as u32,
                "color" => p.color = shade()?,
                "back" => p.back = shade()?,
                "border" => p.border = num(0.0, 40.0)?,
                "border_color" => p.border_color = shade()?,
                "round" => p.round = num(0.0, 400.0)?,
                "text" | "label" => p.text = shown()?,
                "text_size" => p.text_size = num(6.0, 200.0)?,
                "font" => p.font = Some(font(word()?, &what(k))?),
                "align" => {
                    p.align = match word()? {
                        "left" => -1,
                        "center" => 0,
                        "right" => 1,
                        _ => return Err(format!("{} is \"left\", \"center\" or \"right\"", what(k))),
                    }
                }
                "value" => p.value = shown()?,
                "max" => p.max = shown()?,
                "name" => p.name = shown()?,
                "style" => p.style = word()?.chars().take(24).collect(),
                "show" => p.show = shown()?,
                "marks" => p.marks = shown()?,
                "players" => p.players = v.as_bool().ok_or_else(|| format!("{} is true or false", what(k)))?,
                "zoom" => p.zoom = num(0.25, 8.0)?,
                "press" => p.press = Some(v.as_u64().ok_or_else(|| format!("{} is a function", what(k)))? as u32),
                "children" => {
                    if !kind.holds() {
                        return Err(format!("{path} is a {}, which holds no other pieces: put them in a row, column, grid or box", kind.name()));
                    }
                    let list: Vec<&Json> = match v {
                        Json::Array(a) => a.iter().collect(),
                        Json::Object(o) if o.is_empty() => vec![],
                        _ => return Err(format!("{} is a list of pieces", what(k))),
                    };
                    for (i, c) in list.into_iter().enumerate() {
                        p.children.push(Self::read_in(c, &format!("{path}, piece {}", i + 1), depth + 1)?);
                    }
                }
                _ => return Err(format!("{path} has \"{k}\", which means nothing here")),
            }
        }
        if p.kind == Kind::Button && p.press.is_none() {
            return Err(format!("{path} is a button with nothing to do: give it press = function() ... end"));
        }
        if matches!(p.kind, Kind::Bar | Kind::Ring | Kind::Orb | Kind::Segments | Kind::Timer) && p.value.is_none() {
            return Err(format!("{path} is a {} with no value: value = hud.bind(\"health\"), or a number", p.kind.name()));
        }
        if matches!(p.kind, Kind::Picture | Kind::Item | Kind::Creature) && p.name.is_none() {
            return Err(format!("{path} is a {} with no name", p.kind.name()));
        }
        Ok(p)
    }

    /// About how big it is, at 720 lines: what the checks go by. Words are
    /// taken as a little wider than the game's fonts draw them.
    pub fn measure(&self) -> [f32; 2] {
        let words = |s: &str, size: f32| -> [f32; 2] {
            let wide = s.lines().map(|l| l.chars().count()).max().unwrap_or(0);
            [wide as f32 * size * letters(self.font.as_deref()), s.lines().count().max(1) as f32 * size * 1.25]
        };
        let said = |s: &Option<Shown>| match s {
            Some(Shown::Words(w)) => w.clone(),
            Some(Shown::Number(n)) => format!("{n}"),
            // a value's length isn't known, so a usual one is taken
            Some(Shown::Bound(_, w)) => w.clone().unwrap_or_else(|| "{}".into()).replace("{}", "00000"),
            None => String::new(),
        };
        let kids: Vec<[f32; 2]> = self.children.iter().map(Piece::measure).collect();
        let sum = |i: usize| kids.iter().map(|k| k[i]).sum::<f32>() + self.gap * kids.len().saturating_sub(1) as f32;
        let most = |i: usize| kids.iter().map(|k| k[i]).fold(0.0, f32::max);
        let own = match self.kind {
            Kind::Box => [most(0), most(1)],
            Kind::Row => [sum(0), most(1)],
            Kind::Column => [most(0), sum(1)],
            Kind::Grid => {
                let across = (self.columns as usize).min(kids.len().max(1));
                let down = kids.len().div_ceil(self.columns.max(1) as usize);
                [most(0) * across as f32 + self.gap * across.saturating_sub(1) as f32, most(1) * down as f32 + self.gap * down.saturating_sub(1) as f32]
            }
            Kind::Text => words(&said(&self.text), self.text_size),
            Kind::Timer => words("00:00", self.text_size),
            Kind::Button => {
                let t = if self.text.is_some() { words(&said(&self.text), self.text_size) } else { [0.0; 2] };
                [t[0].max(sum(0)), t[1].max(most(1))]
            }
            Kind::Picture | Kind::Item | Kind::Creature => [48.0, 48.0],
            Kind::Bar | Kind::Segments => [220.0, 14.0],
            Kind::Ring | Kind::Orb => [96.0, 96.0],
            Kind::Slots => {
                let n = if self.style == "held" { 1.0 } else { 9.0 };
                [n * SLOT + (n - 1.0) * self.gap, SLOT]
            }
            Kind::Map => [168.0, 168.0],
            Kind::Space => [0.0, 0.0],
        };
        let edge = 2.0 * (self.pad + self.border);
        [self.size[0].unwrap_or(own[0] + edge), self.size[1].unwrap_or(own[1] + edge)]
    }

    /// Where it stands on a screen this wide (at 720 lines): left, top,
    /// right, bottom.
    pub fn stands(&self, wide: f32) -> [f32; 4] {
        let [w, h] = self.measure();
        let (sx, sy) = self.at.sides();
        let along = |side: i32, room: f32, long: f32, off: f32| match side {
            -1 => MARGIN + off,
            1 => room - MARGIN - long - off,
            _ => (room - long) / 2.0 + off,
        };
        let (x, y) = (along(sx, wide, w, self.offset[0]), along(sy, TALL, h, self.offset[1]));
        [x, y, x + w, y + h]
    }
}

/// How far pieces hang in from the screen's edges.
pub const MARGIN: f32 = 18.0;
/// A hotbar slot's width.
pub const SLOT: f32 = 56.0;

fn place(s: &str, what: &str) -> Result<Place, String> {
    Place::read(s).ok_or_else(|| format!("{what} is one of: {}", Place::ALL.iter().map(|p| p.0).collect::<Vec<_>>().join(", ")))
}

fn font(s: &str, what: &str) -> Result<String, String> {
    FONTS.iter().find(|f| f.eq_ignore_ascii_case(s.trim())).map(|f| f.to_string()).ok_or_else(|| format!("{what} is one of: {}", FONTS.join(", ")))
}

/// What a creation says about one part of the HUD.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Change {
    pub off: bool,
    pub style: Option<String>,
    pub at: Option<Place>,
    pub offset: Option<[f32; 2]>,
    pub color: Option<[u8; 4]>,
    pub back: Option<[u8; 4]>,
    pub size: Option<f32>,
    pub label: Option<bool>,
}

impl Change {
    pub fn read(name: &str, v: &Json) -> Result<Change, String> {
        let Some(part) = part(name) else {
            return Err(format!("the HUD has no part called \"{name}\" (there are: {})", PARTS.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")));
        };
        let on_off = |off: bool| Ok(Change { off, ..Default::default() });
        match v {
            Json::Bool(b) => return on_off(!b),
            Json::String(s) if s == "off" => return on_off(true),
            Json::String(s) if s == "on" => return on_off(false),
            Json::String(s) if part.styles.contains(&s.as_str()) => return Ok(Change { style: Some(s.clone()), ..Default::default() }),
            _ => {}
        }
        let Json::Object(t) = v else { return Err(format!("{name} is \"on\", \"off\" or a table with a style, a color and where it goes")) };
        if part.styles.is_empty() {
            return Err(format!("{name} can only be \"on\" or \"off\""));
        }
        let mut c = Change::default();
        for (k, v) in t {
            let what = format!("{name}'s {k}");
            let word = || v.as_str().ok_or_else(|| format!("{what} is words in quotes"));
            match k.as_str() {
                "style" => {
                    let s = word()?;
                    if s == "off" {
                        c.off = true;
                    } else if part.styles.contains(&s) {
                        c.style = Some(s.to_string());
                    } else {
                        return Err(format!("{what} is one of: {}", part.styles.join(", ")));
                    }
                }
                "at" => c.at = Some(place(word()?, &what)?),
                "color" => c.color = Some(color(word()?).ok_or_else(|| format!("{what} is a color like \"#ffd98a\""))?),
                "back" => c.back = Some(color(word()?).ok_or_else(|| format!("{what} is a color like \"#00000080\""))?),
                "size" => c.size = Some(v.as_f64().filter(|n| (10.0..=600.0).contains(n)).ok_or_else(|| format!("{what} is from 10 to 600"))? as f32),
                "label" => c.label = Some(v.as_bool().ok_or_else(|| format!("{what} is true or false"))?),
                "offset" => {
                    let a: Vec<f32> = v.as_array().into_iter().flatten().filter_map(Json::as_f64).filter(|n| n.abs() <= 1000.0).map(|n| n as f32).collect();
                    let [x, y] = a[..] else { return Err(format!("{what} is two numbers up to 1000, like [20, 0]")) };
                    c.offset = Some([x, y]);
                }
                _ => return Err(format!("{name} has \"{k}\", which means nothing here (style, at, offset, size, color, back, label)")),
            }
        }
        Ok(c)
    }

    /// The change as a maker writes it in `[hud]`, only what it says. None:
    /// nothing, so the part needs no line.
    pub fn write(&self) -> Option<Json> {
        if self.untouched() {
            return None;
        }
        let hex = |c: [u8; 4]| if c[3] == 255 { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) } else { format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3]) };
        // whole numbers read better, and a pixel's part is nothing to see
        let whole = |n: f32| Json::from(n.round() as i64);
        let mut t = serde_json::Map::new();
        if let Some(s) = &self.style {
            t.insert("style".into(), s.clone().into());
        }
        if let Some(p) = self.at {
            t.insert("at".into(), p.name().into());
        }
        if let Some([x, y]) = self.offset.filter(|o| o.iter().any(|n| n.round() != 0.0)) {
            t.insert("offset".into(), Json::Array(vec![whole(x), whole(y)]));
        }
        if let Some(n) = self.size {
            t.insert("size".into(), whole(n));
        }
        if let Some(c) = self.color {
            t.insert("color".into(), hex(c).into());
        }
        if let Some(c) = self.back {
            t.insert("back".into(), hex(c).into());
        }
        if let Some(l) = self.label {
            t.insert("label".into(), l.into());
        }
        Some(if self.off || t.is_empty() { "off".into() } else { Json::Object(t) })
    }

    /// Whether Potluck's own drawing of it stays: nothing about it changed.
    pub fn untouched(&self) -> bool {
        *self == Change::default()
    }

    /// The piece that takes the part's place, when it's still shown but
    /// moved or restyled.
    pub fn piece(&self, name: &str, accent: Option<[u8; 4]>, fontname: Option<&String>) -> Option<Piece> {
        let part = part(name)?;
        if self.off || self.untouched() || part.styles.is_empty() {
            return None;
        }
        let style = self.style.as_deref().unwrap_or(part.styles[0]);
        let bound = |n: &str, w: Option<&str>| Some(Shown::Bound(n.into(), w.map(Into::into)));
        let vital = |value: &str, max: Option<Shown>, shade: [u8; 4]| -> Piece {
            let kind = match style {
                "orb" => Kind::Orb,
                "ring" => Kind::Ring,
                "segments" => Kind::Segments,
                "number" => Kind::Text,
                _ => Kind::Bar,
            };
            let mut p = Piece::new(kind);
            p.color = Some(shade);
            p.value = bound(value, None);
            p.max = max;
            if kind == Kind::Text {
                p.text = bound(value, None);
                p.text_size = 28.0;
            } else if matches!(kind, Kind::Orb | Kind::Ring) {
                p.text = bound(value, None);
                p.text_size = 24.0;
            }
            p
        };
        let twenty = || Some(Shown::Number(20.0));
        let mut p = match name {
            "health" => vital("health", twenty(), [230, 50, 50, 255]),
            "hunger" => vital("food", twenty(), [224, 160, 64, 255]),
            "armor" => vital("armor", twenty(), [150, 190, 225, 255]),
            "air" => vital("air", twenty(), [115, 190, 255, 255]),
            "xp" => {
                let mut p = vital("xp", Some(Shown::Number(1.0)), [117, 219, 92, 255]);
                if p.text.is_some() {
                    p.text = bound("level", None);
                }
                p
            }
            "hotbar" => {
                let mut p = Piece::new(Kind::Slots);
                p.style = style.into();
                p
            }
            "minimap" => {
                let mut p = Piece::new(Kind::Map);
                p.style = style.into();
                p.players = true;
                p
            }
            "coordinates" => {
                let mut p = Piece::new(Kind::Text);
                p.text = bound("coordinates", None);
                p.text_size = 15.0;
                p
            }
            "held" => {
                let mut p = Piece::new(Kind::Text);
                p.text = bound("held", None);
                p.text_size = 17.0;
                p
            }
            "crosshair" => {
                let mut p = Piece::new(Kind::Box);
                p.size = match style {
                    "circle" => [Some(18.0); 2],
                    _ => [Some(6.0); 2],
                };
                p.round = 40.0;
                match style {
                    "circle" => {
                        p.border = 2.0;
                        p.border_color = Some([255, 255, 255, 220]);
                    }
                    "dot" => p.back = Some([255, 255, 255, 230]),
                    _ => {
                        p = Piece::new(Kind::Text);
                        p.text = Some(Shown::Words("+".into()));
                        p.text_size = 28.0;
                    }
                }
                p
            }
            _ => return None,
        };
        // shown as Potluck's own is: vitals only in survival, breath only while it's going
        p.show = match name {
            "health" | "xp" => bound("survival", None),
            "hunger" => bound("has_food", None),
            "armor" => bound("armor", None),
            "air" => bound("short_of_air", None),
            "coordinates" | "minimap" => bound("has_map", None),
            _ => None,
        };
        p.at = self.at.unwrap_or(part.at);
        p.offset = self.offset.unwrap_or_default();
        if let Some(c) = self.color.or(if matches!(name, "coordinates" | "held" | "hotbar" | "crosshair") { accent } else { None }) {
            if name == "crosshair" && p.kind == Kind::Box {
                if p.border > 0.0 { p.border_color = Some(c) } else { p.back = Some(c) }
            } else {
                p.color = Some(c);
            }
        }
        if self.back.is_some() {
            p.back = self.back;
        }
        if let Some(s) = self.size {
            match p.kind {
                Kind::Bar | Kind::Segments => p.size[0] = Some(s),
                Kind::Text => p.text_size = s.min(200.0),
                Kind::Slots => {}
                _ => p.size = [Some(s), Some(s)],
            }
        }
        if self.label == Some(false) && p.kind != Kind::Text {
            p.text = None;
        }
        p.font = fontname.cloned();
        Some(p)
    }
}

/// `[hud]` in potluck.toml: what it changes about Potluck's own HUD, and the
/// font and color its own pieces take unless they say.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Def {
    pub parts: BTreeMap<String, Change>,
    pub font: Option<String>,
    pub accent: Option<[u8; 4]>,
}

impl Def {
    pub fn read(t: &BTreeMap<String, Json>) -> Result<Def, String> {
        let mut d = Def::default();
        for (k, v) in t {
            match k.as_str() {
                "font" => d.font = Some(font(v.as_str().unwrap_or(""), "hud's font")?),
                "accent" => d.accent = Some(v.as_str().and_then(color).ok_or("hud's accent is a color like \"#ffd98a\"")?),
                _ => {
                    d.parts.insert(k.clone(), Change::read(k, v)?);
                }
            }
        }
        Ok(d)
    }

    pub fn off(&self, part: &str) -> bool {
        self.parts.get(part).is_some_and(|c| c.off)
    }

    /// Whether Potluck draws this part itself.
    pub fn ours(&self, part: &str) -> bool {
        self.parts.get(part).is_none_or(Change::untouched)
    }

    /// The pieces that stand in for the parts it moved or restyled.
    pub fn pieces(&self) -> Vec<(String, Piece)> {
        self.parts.iter().filter_map(|(n, c)| Some((n.clone(), c.piece(n, self.accent, self.font.as_ref())?))).collect()
    }
}

/// What the checks found wrong with a HUD or a screen: things that run off
/// a screen people have, words too small to read, a button a pad can't
/// reach and too many pieces. Empty is fine.
pub fn problems(roots: &[(String, &Piece)]) -> Vec<String> {
    let mut out = vec![];
    let total: usize = roots.iter().map(|r| r.1.count()).sum();
    if total > MAX_PIECES {
        out.push(format!("{total} pieces, and the most is {MAX_PIECES}"));
    }
    for (name, p) in roots {
        // the narrowest screen it runs off is the one to say
        if let Some((shape, s)) = SHAPES.iter().map(|(n, a)| (n, p.stands(a * TALL), a * TALL)).find(|(_, s, wide)| s[0] < -0.5 || s[1] < -0.5 || s[2] > wide + 0.5 || s[3] > TALL + 0.5).map(|(n, s, wide)| (*n, (s, wide))) {
            let (s, wide) = s;
            let side = if s[0] < -0.5 { "left" } else if s[2] > wide + 0.5 { "right" } else if s[1] < -0.5 { "top" } else { "bottom" };
            out.push(format!("{name} runs off the {side} of a {shape} screen"));
        }
        let mut small = false;
        p.each(&mut |c| small |= matches!(c.kind, Kind::Text | Kind::Button | Kind::Timer) && c.text_size < SMALLEST_TEXT);
        if small {
            out.push(format!("{name} has words smaller than {SMALLEST_TEXT}, which are hard to read on a handheld"));
        }
    }
    out
}

/// Pieces of a HUD that sit on top of each other on some screen: worth a
/// word, though a maker may mean it.
pub fn overlaps(roots: &[(String, &Piece)]) -> Vec<String> {
    let mut out = vec![];
    for (i, (a, p)) in roots.iter().enumerate() {
        for (b, q) in &roots[i + 1..] {
            // two that take turns (`show`) are often meant to share a place
            if p.show.is_some() && q.show.is_some() && p.show != q.show {
                continue;
            }
            let hit = SHAPES.iter().find(|(_, shape)| {
                let (r, s) = (p.stands(shape * TALL), q.stands(shape * TALL));
                r[0] + 1.0 < s[2] && s[0] + 1.0 < r[2] && r[1] + 1.0 < s[3] && s[1] + 1.0 < r[3]
            });
            if let Some((shape, _)) = hit {
                out.push(format!("{a} and {b} overlap on a {shape} screen"));
            }
        }
    }
    out
}

/// The words a creation's HUD table and pictures hold, for the market's
/// word check.
pub fn words(p: &Piece) -> Vec<String> {
    let mut out = vec![];
    p.each(&mut |c| {
        for s in [&c.text, &c.name].into_iter().flatten() {
            match s {
                Shown::Words(w) => out.push(w.clone()),
                Shown::Bound(_, Some(w)) => out.push(w.clone()),
                _ => {}
            }
        }
    });
    out
}

/// A picture drawn in letters for a screen (`[pictures.shield]`): `colors`
/// maps a letter to a color, `rows` draws it, a space or `.` being clear.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Four bytes a pixel, a row at a time from the top.
    pub rgba: Vec<u8>,
}

impl Picture {
    pub fn read(name: &str, v: &Json) -> Result<Picture, String> {
        if !name_ok(name) {
            return Err(format!("a picture's name is up to 32 letters, numbers, _ or - (not \"{name}\")"));
        }
        let what = format!("picture {name}");
        let colors = v.get("colors").and_then(Json::as_object).ok_or_else(|| format!("{what} needs colors, like {{ r = \"#b3261e\" }}"))?;
        let mut shades: BTreeMap<char, [u8; 4]> = BTreeMap::new();
        for (k, c) in colors {
            let mut letters = k.chars();
            let (Some(l), None) = (letters.next(), letters.next()) else { return Err(format!("{what}'s colors are named by one letter each (not \"{k}\")")) };
            shades.insert(l, c.as_str().and_then(color).ok_or_else(|| format!("{what}'s color {k} is like \"#b3261e\""))?);
        }
        let rows: Vec<Vec<char>> = v.get("rows").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str).map(|r| r.chars().collect()).collect();
        let (width, height) = (rows.iter().map(Vec::len).max().unwrap_or(0), rows.len());
        if width == 0 || width > MAX_PICTURE || height > MAX_PICTURE {
            return Err(format!("{what} needs rows of letters, up to {MAX_PICTURE} each way"));
        }
        let mut rgba = Vec::with_capacity(width * height * 4);
        for r in &rows {
            for x in 0..width {
                let c = r.get(x).copied().unwrap_or(' ');
                let shade = match shades.get(&c) {
                    Some(s) => *s,
                    None if c == ' ' || c == '.' => [0; 4],
                    None => return Err(format!("{what} uses \"{c}\", which isn't one of its colors")),
                };
                rgba.extend(shade);
            }
        }
        Ok(Picture { width, height, rgba })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn def(v: Json) -> Result<Def, String> {
        Def::read(&serde_json::from_value(v).unwrap())
    }

    #[test]
    fn every_part_goes_off_on_its_own_or_moves() {
        for p in PARTS {
            let d = def(json!({ p.name: "off" })).unwrap();
            assert!(d.off(p.name) && !d.ours(p.name));
            assert!(PARTS.iter().filter(|q| q.name != p.name).all(|q| d.ours(q.name)), "only {} goes", p.name);
            assert!(d.pieces().is_empty());
            for s in p.styles {
                let d = def(json!({ p.name: { "style": s, "at": "bottom left" } })).unwrap();
                let list = d.pieces();
                assert_eq!(list.len(), 1, "{} as {s}", p.name);
                assert_eq!(list[0].1.at, Place::BottomLeft);
                let roots: Vec<(String, &Piece)> = list.iter().map(|(n, p)| (n.clone(), p)).collect();
                assert_eq!(problems(&roots), Vec::<String>::new());
            }
        }
        assert!(def(json!({ "health": "on" })).unwrap().ours("health"));
    }

    #[test]
    fn mistakes_are_told_plainly() {
        for (v, says) in [
            (json!({ "helth": "off" }), "no part called \"helth\""),
            (json!({ "health": { "style": "blob" } }), "bar, orb, ring"),
            (json!({ "health": { "at": "under" } }), "top left"),
            (json!({ "effects": { "at": "top" } }), "only be"),
            (json!({ "health": { "color": "red" } }), "#ffd98a"),
            (json!({ "font": "Comic" }), "Plain"),
        ] {
            let e = def(v).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
        let e = Piece::read(&json!({ "kind": "button", "text": "Buy" }), "shop").unwrap_err();
        assert!(e.contains("nothing to do"), "{e}");
        let e = Piece::read(&json!({ "kind": "row", "children": [{ "kind": "text", "txt": "Buy" }] }), "shop").unwrap_err();
        assert!(e.contains("shop, piece 1") && e.contains("txt"), "{e}");
        let mut deep = json!({ "kind": "text", "text": "x" });
        for _ in 0..MAX_DEPTH {
            deep = json!({ "kind": "box", "children": [deep] });
        }
        assert!(Piece::read(&deep, "it").unwrap_err().contains("deep"));
    }

    #[test]
    fn what_runs_off_a_screen_is_named() {
        let wide = Piece::read(&json!({ "kind": "bar", "value": 1, "size": 950, "at": "top" }), "it").unwrap();
        let p = problems(&[("The bar".into(), &wide)]);
        assert_eq!(p, vec!["The bar runs off the left of a 5:4 screen".to_string()]);
        let ok = Piece::read(&json!({ "kind": "bar", "value": 1, "size": 600, "at": "top" }), "it").unwrap();
        assert!(problems(&[("The bar".into(), &ok)]).is_empty());
        let tiny = Piece::read(&json!({ "kind": "text", "text": "hi", "size": 8 }), "it").unwrap();
        assert!(problems(&[("Hi".into(), &tiny)])[0].contains("hard to read"));
        let (a, b) = (ok.clone(), tiny.clone());
        assert!(overlaps(&[("a".into(), &a), ("b".into(), &b)]).is_empty(), "top and middle keep apart");
        assert_eq!(overlaps(&[("a".into(), &a), ("b".into(), &a)]).len(), 1);
    }

    #[test]
    fn pictures_are_drawn_in_letters() {
        let p = Picture::read("dot", &json!({ "colors": { "r": "#ff0000" }, "rows": ["r.", " r"] })).unwrap();
        assert_eq!((p.width, p.height), (2, 2));
        assert_eq!(p.rgba, [255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 255]);
        assert!(Picture::read("dot", &json!({ "colors": {}, "rows": ["x"] })).unwrap_err().contains("\"x\""));
    }
}
