//! Players' skins: how a player looks to everyone else, to themselves from
//! behind, and in the mirror while they choose (`Screen::Look`) or make
//! one (`Screen::Maker`). A skin is named by where it comes from and which
//! one it is (`SkinId`). Today every skin is built in: the game's own four
//! looks (`LOOKS`) or one made in the look maker from its lists
//! (`FIELDS`, `Made`), people of boxes in their own clothes; the names
//! leave room for skins players upload and skins made for them, which
//! docs/skins.md plans. (Not the painted textures each part wears: those
//! are `textures::skins`.)
//!
//! Every look keeps the parts armor hangs on (`worn`) and the right hand
//! things are held in (`held`) by the same names and in the same places,
//! and adds its own hair, faces and clothes round them.

use std::borrow::Cow;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::creatures::Part;

/// Where a skin comes from.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// One of the game's own looks, by its key in `LOOKS`, or one made in
    /// the look maker, by its code (`Made::code`).
    #[default]
    Builtin,
    /// A picture a player made and uploaded (not yet: docs/skins.md).
    Uploaded,
    /// A picture made for a player (not yet: docs/skins.md).
    Generated,
    /// Somewhere a newer game knows and this one doesn't.
    #[serde(other)]
    Unknown,
}

/// A player's skin, as settings keep it and games tell each other: where
/// it comes from and which one. A built-in look's id is its key
/// ("rambler") or a made look's code ("m1-0103..."); an uploaded or generated skin's will be the SHA-256 of its
/// picture, so any game can fetch it and check what it got.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SkinId {
    #[serde(default)]
    pub source: Source,
    pub id: String,
}

/// The longest id a game passes on: a SHA-256 in hex, with room to spare.
const LONGEST: usize = 72;

impl SkinId {
    pub fn builtin(key: &str) -> Self {
        Self { source: Source::Builtin, id: key.to_string() }
    }

    /// What a host keeps of the skin a player says they wear: none for an
    /// id that's too long or has more than letters, digits, `-` and `_`,
    /// and only the game's own looks for a player under 13 (who never
    /// uploads, docs/skins.md).
    pub fn cleaned(self, young: bool) -> Option<SkinId> {
        let fine = !self.id.is_empty() && self.id.len() <= LONGEST && self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        (fine && (!young || self.source == Source::Builtin)).then_some(self)
    }

    /// The look this skin draws as: a built-in one by its key or code.
    /// Anything this game can't draw (yet) draws as the look
    /// `pick(fallback)` gives. Only built-in looks draw today, so younger
    /// players see nothing else; when uploads come, this is where their
    /// games skip them.
    pub fn look(&self, fallback: u64) -> Look {
        match self.source {
            Source::Builtin => by_key(&self.id).unwrap_or_else(|| pick(fallback).clone()),
            Source::Uploaded | Source::Generated | Source::Unknown => pick(fallback).clone(),
        }
    }
}

/// The look a player wears who hasn't chosen one, or whose skin can't be
/// drawn: one of the four, the same on every game for the same number.
pub fn pick(n: u64) -> &'static Look {
    let h = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    &LOOKS[(h >> 32) as usize % LOOKS.len()]
}

/// A number for picking a look from this device's id (its first 16 hex
/// digits), so a player who never chose keeps the same one.
pub fn device_number(device: &str) -> u64 {
    u64::from_str_radix(&device.chars().take(16).collect::<String>(), 16).unwrap_or(0)
}

/// A built-in look by its id: one of the four by its key, or one made in
/// the look maker by its code (`Made::code`).
pub fn by_key(key: &str) -> Option<Look> {
    LOOKS.iter().find(|l| l.key == key).cloned().or_else(|| Made::parse(key).map(Look::of))
}

/// What a look made in the maker is called on the picker.
pub const OWN: &str = "Your own";

/// A look: the choices it's made of, and what it's called. The game's own
/// four are choices too, so the maker starts from any of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// What settings keep and games send (`SkinId::id`): one of the four's
    /// key, which never changes, or a made look's code.
    pub key: Cow<'static, str>,
    /// What the picker calls it.
    pub name: Cow<'static, str>,
    pub made: Made,
    /// Pieces worn over it (`pieces`): a hair piece takes the place of its hair.
    pub pieces: Vec<std::sync::Arc<crate::pieces::Piece>>,
    /// The tag on its back (`tagpass`: `own:ID` or `house:NAME`), empty for none.
    pub tag: String,
}

impl Look {
    /// This look with a tag on its back, when the tag may go on this torso
    /// and its picture is here (else it's plain, and a look made when the
    /// picture comes is a different one).
    pub fn tagged(mut self, tag: &str) -> Look {
        if !tag.is_empty() && crate::tagpass::allowed(tag, self.made.get(TOP) == HOODIE) && crate::tagpass::ready(tag) {
            self.key = format!("{}~{tag}", self.key).into();
            self.tag = tag.to_string();
        }
        self
    }

    /// This look wearing pieces, under a key that says which.
    pub fn wearing(mut self, pieces: Vec<(String, std::sync::Arc<crate::pieces::Piece>)>) -> Look {
        if !pieces.is_empty() {
            let ids: Vec<&str> = pieces.iter().map(|(id, _)| id.as_str()).collect();
            self.key = format!("{}+{}", self.key, ids.join("+")).into();
            self.pieces = pieces.into_iter().map(|(_, p)| p).collect();
        }
        self
    }

    /// A person's parts in this look, feet at the origin, facing -z; legs,
    /// arms and everything on them are marked `leg`, to swing.
    pub fn parts(&self) -> Vec<Part> {
        // a torso piece stands where the built-in top was
        let mut parts = if self.pieces.iter().any(|p| p.slot == crate::pieces::Slot::Torso) { self.made.bare_parts() } else { self.made.parts() };
        if self.pieces.iter().any(|p| p.slot == crate::pieces::Slot::Hair) {
            parts.retain(|p| !matches!(p.name.as_str(), "hair" | "petal" | "tie cloth"));
        }
        for piece in &self.pieces {
            parts.extend(crate::pieces::parts(piece));
        }
        if !self.tag.is_empty() {
            let depth = if self.made.get(BODY) == 1 { 0.28 } else { 0.3 };
            parts.extend(crate::tagpass::decal(&self.tag, depth));
        }
        parts
    }

    pub fn skin(&self) -> SkinId {
        SkinId::builtin(&self.key)
    }

    /// The look these choices make: one of the four when they're the same,
    /// else the player's own, by its code.
    pub fn of(made: Made) -> Look {
        LOOKS.iter().find(|l| l.made == made).cloned().unwrap_or_else(|| Look { key: made.code().into(), name: OWN.into(), made, pieces: Vec::new(), tag: String::new() })
    }
}

const fn preset(key: &'static str, name: &'static str, made: [u8; FIELDS.len()]) -> Look {
    Look { key: Cow::Borrowed(key), name: Cow::Borrowed(name), made: Made::of(made), pieces: Vec::new(), tag: String::new() }
}

/// The game's own looks, in the picker's order: two read as men (short
/// hair and a scarf; a beard and overalls) and two as women (long hair
/// with a flower; a ponytail and a striped top). The picker names them by
/// what they wear. Each is a set of the maker's choices (`FIELDS`).
pub static LOOKS: [Look; 4] = [
    // short tousled red-brown hair, a green field jacket over a cream
    // shirt, a rust scarf, tan trousers and brown boots
    preset("rambler", "Rambler", [0, 1, 0, 3, 0, 3, 0, 0, 8, 13, 11, 1, 12]),
    // cropped black hair and a full beard, denim overalls over a mustard
    // shirt with its sleeves rolled, and dark work boots
    preset("tinker", "Tinkerer", [0, 6, 1, 0, 4, 0, 0, 1, 10, 17, 5, 1, 3]),
    // long dark hair with a flower in it, a rose blouse with a cream
    // collar, sage trousers and yellow wellies
    preset("gardener", "Gardener", [1, 4, 3, 1, 0, 1, 3, 2, 15, 1, 9, 2, 18]),
    // a honey ponytail with a red tie and a few freckles, a striped top
    // with a red neckerchief, navy trousers and red shoes
    preset("skipper", "Skipper", [1, 2, 4, 5, 0, 4, 7, 3, 1, 4, 4, 0, 14]),
];

// ---------- the look maker's lists ----------

/// One of the look maker's rows: what it's called, which of the maker's
/// pages it's on, and what it chooses from.
pub struct Field {
    pub label: &'static str,
    pub page: usize,
    pub options: Options,
}

/// What a row chooses from: kinds of thing by name, or colours.
pub enum Options {
    Styles(&'static [&'static str]),
    Colours(&'static [(&'static str, [f32; 3])]),
}

impl Options {
    pub fn len(&self) -> usize {
        match self {
            Options::Styles(s) => s.len(),
            Options::Colours(c) => c.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn name(&self, i: usize) -> &'static str {
        match self {
            Options::Styles(s) => s[i.min(s.len() - 1)],
            Options::Colours(c) => c[i.min(c.len() - 1)].0,
        }
    }

    /// The colour, for a row of colours (shown beside its name).
    pub fn colour(&self, i: usize) -> Option<[f32; 3]> {
        match self {
            Options::Styles(_) => None,
            Options::Colours(c) => Some(c[i.min(c.len() - 1)].1),
        }
    }
}

/// The maker's pages.
pub const MAKER_PAGES: &[&str] = &["Body and face", "Clothes", "Pieces", "My pieces", "Library", "Look code"];

/// A place on a person a piece goes, as the look is made of them. The
/// built-in hair, faces, tops and shoes are the first pieces; pieces
/// players make come later and fill the same slots.
pub struct Slot {
    pub key: &'static str,
    pub label: &'static str,
    /// Every person has one.
    pub required: bool,
    /// The maker's row whose choices are this slot's built-in pieces, if any yet.
    pub field: Option<usize>,
}

pub static SLOTS: [Slot; 11] = [
    Slot { key: "head", label: "Head", required: true, field: None },
    Slot { key: "hair", label: "Hair", required: false, field: Some(HAIR) },
    Slot { key: "face", label: "Eyes and face", required: true, field: Some(FACE) },
    Slot { key: "torso", label: "Torso", required: true, field: Some(TOP) },
    Slot { key: "arms", label: "Arms", required: true, field: None },
    Slot { key: "legs", label: "Legs", required: true, field: None },
    Slot { key: "shoes", label: "Shoes", required: true, field: Some(SHOES) },
    Slot { key: "hat", label: "Hat", required: false, field: None },
    Slot { key: "glasses", label: "Glasses", required: false, field: None },
    Slot { key: "back", label: "Back", required: false, field: None },
    Slot { key: "neck", label: "Neck", required: false, field: None },
];

/// Red, green and blue (0 to 1) as hue (0 to 360), saturation and brightness.
pub fn rgb_to_hsv(c: [f32; 3]) -> [f64; 3] {
    let [r, g, b] = c.map(|v| v as f64);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    [h, if max == 0.0 { 0.0 } else { d / max }, max]
}

/// The other way round: hue (0 to 360), saturation and brightness to bytes.
pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m].map(|k| (k * 255.0).round().clamp(0.0, 255.0) as u8)
}

pub const BODY: usize = 0;
pub const SKIN: usize = 1;
pub const HAIR: usize = 2;
pub const HAIR_COLOUR: usize = 3;
pub const BEARD: usize = 4;
pub const EYES: usize = 5;
pub const FACE: usize = 6;
pub const TOP: usize = 7;
/// The hoodie's place in the tops (`TOPS`): the only torso an own tag goes on.
pub const HOODIE: usize = 5;
pub const TOP_COLOUR: usize = 8;
pub const TRIM: usize = 9;
pub const TROUSERS: usize = 10;
pub const SHOES: usize = 11;
pub const SHOE_COLOUR: usize = 12;

const TONES: &[(&str, [f32; 3])] = &[
    ("Tone 1", [0.98, 0.86, 0.78]),
    ("Tone 2", [0.95, 0.79, 0.68]),
    ("Tone 3", [0.9, 0.72, 0.58]),
    ("Tone 4", [0.82, 0.62, 0.46]),
    ("Tone 5", [0.7, 0.5, 0.36]),
    ("Tone 6", [0.56, 0.38, 0.26]),
    ("Tone 7", [0.42, 0.28, 0.19]),
    ("Tone 8", [0.3, 0.2, 0.14]),
];

const HAIR_COLOURS: &[(&str, [f32; 3])] = &[
    ("Black", [0.09, 0.07, 0.06]),
    ("Dark brown", [0.2, 0.12, 0.08]),
    ("Brown", [0.36, 0.22, 0.12]),
    ("Auburn", [0.55, 0.27, 0.13]),
    ("Ginger", [0.8, 0.42, 0.16]),
    ("Honey", [0.85, 0.66, 0.36]),
    ("Blonde", [0.94, 0.85, 0.6]),
    ("Gray", [0.6, 0.6, 0.6]),
    ("White", [0.93, 0.92, 0.9]),
    ("Blue", [0.25, 0.45, 0.85]),
    ("Pink", [0.93, 0.52, 0.72]),
    ("Green", [0.3, 0.66, 0.42]),
    ("Purple", [0.56, 0.36, 0.78]),
];

const EYE_COLOURS: &[(&str, [f32; 3])] = &[
    ("Dark brown", [0.12, 0.08, 0.05]),
    ("Brown", [0.2, 0.12, 0.06]),
    ("Hazel", [0.4, 0.3, 0.12]),
    ("Green", [0.26, 0.38, 0.22]),
    ("Blue", [0.2, 0.36, 0.6]),
    ("Gray", [0.45, 0.5, 0.55]),
];

/// Cloth, for tops, their trim, trousers and shoes.
const CLOTH: &[(&str, [f32; 3])] = &[
    ("White", [0.95, 0.95, 0.93]),
    ("Cream", [0.94, 0.92, 0.86]),
    ("Gray", [0.55, 0.56, 0.58]),
    ("Charcoal", [0.2, 0.2, 0.22]),
    ("Navy", [0.17, 0.22, 0.38]),
    ("Denim", [0.24, 0.35, 0.55]),
    ("Sky", [0.45, 0.65, 0.85]),
    ("Teal", [0.18, 0.5, 0.5]),
    ("Green", [0.3, 0.45, 0.3]),
    ("Sage", [0.48, 0.57, 0.41]),
    ("Mustard", [0.86, 0.66, 0.25]),
    ("Tan", [0.66, 0.55, 0.38]),
    ("Brown", [0.4, 0.26, 0.15]),
    ("Rust", [0.72, 0.26, 0.18]),
    ("Red", [0.8, 0.2, 0.18]),
    ("Rose", [0.86, 0.45, 0.52]),
    ("Plum", [0.5, 0.25, 0.45]),
    ("Brass", [0.85, 0.68, 0.3]),
    ("Yellow", [0.95, 0.76, 0.2]),
    ("Black", [0.12, 0.11, 0.11]),
];

const HAIRS: &[&str] = &["Tousled", "Cropped", "Long", "Long, with a daisy", "Ponytail", "Bun", "Bob", "Shaved"];
const BEARDS: &[&str] = &["None", "Stubble", "Moustache", "Short beard", "Full beard"];
/// Lashes, blush and freckles, all the ways round (one bit each).
const FACES: &[&str] = &["Plain", "Lashes", "Blush", "Lashes and blush", "Freckles", "Freckles and lashes", "Freckles and blush", "Freckles, lashes, blush"];
const TOPS: &[&str] = &["Jacket and scarf", "Overalls", "Blouse", "Striped top", "Sweater", "Hoodie"];
const FEET: &[&str] = &["Shoes", "Boots", "Rain boots"];

/// The page of a row the maker doesn't list.
pub const HIDDEN: usize = usize::MAX;
/// The face's touches the maker shows as rows of their own, each on or off.
pub const FACE_ROWS: [&str; 3] = ["Lashes", "Blush", "Freckles"];

/// The look maker's rows, in the order a made look's code spells them.
/// Lists only grow at their ends and new rows go after the old ones, so a
/// look made once draws the same in every later game; a code from a newer
/// game with a choice this one hasn't got draws as the player's fallback.
pub static FIELDS: [Field; 13] = [
    Field { label: "Body", page: 0, options: Options::Styles(&["Broad", "Slim"]) },
    Field { label: "Skin", page: 0, options: Options::Colours(TONES) },
    Field { label: "Hair", page: 0, options: Options::Styles(HAIRS) },
    Field { label: "Hair color", page: 0, options: Options::Colours(HAIR_COLOURS) },
    Field { label: "Beard", page: 0, options: Options::Styles(BEARDS) },
    Field { label: "Eyes", page: 0, options: Options::Colours(EYE_COLOURS) },
    // the three touches are chosen apart in the maker (`FACE_ROWS`), so this row isn't on a page
    Field { label: "Face", page: HIDDEN, options: Options::Styles(FACES) },
    Field { label: "Top", page: 1, options: Options::Styles(TOPS) },
    Field { label: "Top color", page: 1, options: Options::Colours(CLOTH) },
    Field { label: "Trim", page: 1, options: Options::Colours(CLOTH) },
    Field { label: "Pants", page: 1, options: Options::Colours(CLOTH) },
    Field { label: "Shoes", page: 1, options: Options::Styles(FEET) },
    Field { label: "Shoe color", page: 1, options: Options::Colours(CLOTH) },
];

/// What a look is made of: one choice from each of the maker's rows
/// (`FIELDS`), in order, and for a row of colours that chose Custom, the
/// color picked (red, green, blue). Any game draws it from code, so it
/// needs no pictures, nothing in it needs moderating and younger players
/// can make one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Made(pub [u8; FIELDS.len()], pub [[u8; 3]; FIELDS.len()]);

impl Default for Made {
    fn default() -> Self {
        LOOKS[0].made
    }
}

/// How a made look's code starts: the maker's first set of rows.
const CODE: &str = "m1-";
/// How a code starts when some color is Custom: the same digits, then the
/// custom colors in hex, in row order (at most 58 letters in all).
const CODE_CUSTOM: &str = "m2-";
const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

impl Made {
    /// A look of built-in choices only.
    pub const fn of(v: [u8; FIELDS.len()]) -> Made {
        Made(v, [[0; 3]; FIELDS.len()])
    }

    /// Whether a row of colours is on its last choice, Custom.
    pub fn is_custom(&self, field: usize) -> bool {
        matches!(FIELDS[field].options, Options::Colours(_)) && self.get(field) == FIELDS[field].options.len()
    }

    /// How many choices a row has: its list, and Custom after a list of colours.
    pub fn choices(field: usize) -> usize {
        FIELDS[field].options.len() + matches!(FIELDS[field].options, Options::Colours(_)) as usize
    }

    /// Sets a row to Custom with this color.
    pub fn set_custom(&mut self, field: usize, rgb: [u8; 3]) {
        if matches!(FIELDS[field].options, Options::Colours(_)) {
            self.0[field] = FIELDS[field].options.len() as u8;
            self.1[field] = rgb;
        }
    }

    /// A short id that spells out the choices, one letter or digit a row:
    /// "m1-0103030..." (16 letters, well inside what hosts pass on). With a
    /// custom color it is "m2-", the digits and each custom color in hex.
    pub fn code(&self) -> String {
        let custom: Vec<usize> = (0..FIELDS.len()).filter(|&f| self.is_custom(f)).collect();
        let mut s = String::from(if custom.is_empty() { CODE } else { CODE_CUSTOM });
        s.extend(self.0.iter().map(|&v| DIGITS[(v as usize).min(35)] as char));
        for f in custom {
            let [r, g, b] = self.1[f];
            s.push_str(&format!("{r:02x}{g:02x}{b:02x}"));
        }
        s
    }

    /// The choices a code spells, when every one is on this game's lists.
    pub fn parse(code: &str) -> Option<Made> {
        let (rest, custom) = match code.strip_prefix(CODE) {
            Some(r) => (r, false),
            None => (code.strip_prefix(CODE_CUSTOM)?, true),
        };
        let bytes = rest.as_bytes();
        if bytes.len() < FIELDS.len() || !rest.is_ascii() {
            return None;
        }
        let (digits, hex) = bytes.split_at(FIELDS.len());
        let mut m = Made::of([0; FIELDS.len()]);
        let mut hex = std::str::from_utf8(hex).ok()?;
        for (i, b) in digits.iter().enumerate() {
            let d = DIGITS.iter().position(|d| d == b)?;
            if d >= Made::choices(i) {
                return None;
            }
            m.0[i] = d as u8;
            if m.is_custom(i) {
                if !custom || hex.len() < 6 || !hex[..6].chars().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                let n = u32::from_str_radix(&hex[..6], 16).ok()?;
                m.1[i] = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
                hex = &hex[6..];
            }
        }
        // m1 codes have no colors, and m2 codes have at least one and nothing over
        (hex.is_empty() && custom == (0..FIELDS.len()).any(|f| m.is_custom(f))).then_some(m)
    }

    /// Turns one of the face's touches (0 lashes, 1 blush, 2 freckles) on or
    /// off, leaving the others as they are. The face row spells them all, one
    /// bit each, so codes stay the same.
    pub fn toggle_face(&mut self, bit: usize) {
        self.0[FACE] ^= 1 << bit.min(2);
    }

    /// Whether a touch of the face (0 lashes, 1 blush, 2 freckles) is on.
    pub fn face_on(&self, bit: usize) -> bool {
        self.get(FACE) >> bit.min(2) & 1 == 1
    }

    /// The choice on a row, as its index.
    pub fn get(&self, field: usize) -> usize {
        self.0[field] as usize
    }

    /// Moves a row's choice on (or back), round to the other end.
    pub fn step(&mut self, field: usize, by: i32) {
        let Some(f) = FIELDS.get(field) else { return };
        let _ = f;
        let n = Made::choices(field) as i32;
        let before = self.colour(field);
        self.0[field] = (self.0[field] as i32 + by).rem_euclid(n) as u8;
        // arriving on Custom starts from the color just left
        if self.is_custom(field) {
            self.1[field] = before.map(|v| (v * 255.0).round() as u8);
        } else {
            self.1[field] = [0; 3];
        }
    }

    /// What a row is called: the trim is named for what it is on the top
    /// chosen.
    pub fn label(&self, field: usize) -> &'static str {
        if field == TRIM {
            return ["Scarf", "Buttons", "Collar", "Stripes", "Bands", "Strings"].get(self.get(TOP)).copied().unwrap_or("Trim");
        }
        FIELDS[field].label
    }

    /// The built-in piece worn in a slot, by its key like "hair/tousled": the
    /// slot and the choice's name, which never change once a game has shipped
    /// them. None for a slot with no built-in pieces yet.
    pub fn piece(&self, slot: &Slot) -> Option<String> {
        let name = self.choice_name(slot.field?).to_lowercase();
        let words: Vec<String> = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
        Some(format!("{}/{}", slot.key, words.join("-")))
    }

    /// A row's color, from its list or what was picked.
    pub fn colour(&self, field: usize) -> [f32; 3] {
        if self.is_custom(field) {
            return self.1[field].map(|v| v as f32 / 255.0);
        }
        FIELDS[field].options.colour(self.get(field)).unwrap_or([1.0; 3])
    }

    /// What a row's choice is called: Custom for a picked color.
    pub fn choice_name(&self, field: usize) -> &'static str {
        if self.is_custom(field) {
            "Custom..."
        } else {
            FIELDS[field].options.name(self.get(field))
        }
    }

    /// A person's parts in this look (`Look::parts`).
    pub fn parts(&self) -> Vec<Part> {
        self.build(false)
    }

    /// The parts with the top taken off, bare chest and arms in the skin's
    /// color, for a torso piece to stand in its place.
    pub fn bare_parts(&self) -> Vec<Part> {
        self.build(true)
    }

    fn build(&self, bare: bool) -> Vec<Part> {
        let skin = self.colour(SKIN);
        let hair = self.colour(HAIR_COLOUR);
        let top = self.colour(TOP_COLOUR);
        let trim = self.colour(TRIM);
        let trousers = self.colour(TROUSERS);
        let (style, top_kind, beard, face) = (self.get(HAIR), self.get(TOP), self.get(BEARD), self.get(FACE));
        let c = Colours {
            skin,
            hair,
            iris: self.colour(EYES),
            mouth: [skin[0] * 0.72, skin[1] * 0.55, skin[2] * 0.6],
            shirt: top,
            sleeves: mul(top, if top_kind == 3 { 0.98 } else { 0.92 }),
            trousers,
            belt: if top_kind == 1 { mul(trousers, 0.85) } else { [0.33, 0.21, 0.12] },
            shoes: self.colour(SHOE_COLOUR),
        };
        let mut d = body(if self.get(BODY) == 1 { Build::Slim } else { Build::Broad }, &c);
        if face & 1 != 0 {
            lashes(&mut d);
        }
        if face & 2 != 0 {
            blush(&mut d, skin);
        }
        if face & 4 != 0 {
            freckles(&mut d, skin);
        }
        hair_style(&mut d, style, hair, skin);
        beard_style(&mut d, beard, hair, skin);
        if bare {
            d.parts.retain(|p| p.name != "belt");
            for p in d.parts.iter_mut() {
                match p.name.as_str() {
                    "shirt cloth" => (p.name, p.color) = ("bare chest".into(), skin),
                    "sleeve cloth" => (p.name, p.color) = ("bare arm".into(), skin),
                    _ => {}
                }
            }
        } else {
            dress_top(&mut d, top_kind, &c, trim);
        }
        shoes(&mut d, self.get(SHOES), c.shoes);
        chunky(&mut d.parts);
        d.parts
    }
}

// ---------- dressing people ----------

/// Where the legs meet the body as the looks are written, before `chunky`.
const WAIST: f32 = 0.82;
/// Where the head sits on the body as the looks are written.
const NECK: f32 = 1.48;
/// How long the legs are kept, and how much bigger the head is drawn.
pub const LEGS: f32 = 0.75;
pub const HEAD: f32 = 1.3;
/// How far everything over the legs comes down.
pub const DROP: f32 = WAIST * (1.0 - LEGS);
/// The hips and shoulders, as people are drawn (`Person` swings from them).
pub const HIP: f32 = 0.8 - DROP;
pub const SHOULDER: f32 = 1.47 - DROP;

/// Turns the looks, written tall, into chunky, friendly people: shorter
/// legs, and a bigger head (with its face, hair and anything on it) set on
/// the same shoulders.
fn chunky(parts: &mut [Part]) {
    for p in parts {
        if p.at.y - p.size.y / 2.0 >= NECK - 0.03 {
            let neck = Vec3::new(0.0, NECK, 0.0);
            p.at = neck + (p.at - neck) * HEAD;
            p.size *= HEAD;
            p.at.y -= DROP;
        } else if p.at.y < WAIST {
            p.at.y *= LEGS;
            p.size.y *= LEGS;
        } else {
            p.at.y -= DROP;
        }
    }
}

/// Broad shoulders and arms, or slim ones. Either way the parts armor
/// hangs on keep their names, and the hips, head and legs their places.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Build {
    Broad,
    Slim,
}

/// A body's sizes: the chest's width and depth, the arms' width and depth
/// and how far out they hang, and the hands.
struct Frame {
    chest: [f32; 2],
    arm: [f32; 2],
    out: f32,
    hand: [f32; 3],
}

impl Build {
    fn frame(self) -> Frame {
        match self {
            Build::Broad => Frame { chest: [0.54, 0.3], arm: [0.18, 0.2], out: 0.375, hand: [0.16, 0.16, 0.18] },
            Build::Slim => Frame { chest: [0.5, 0.28], arm: [0.15, 0.18], out: 0.34, hand: [0.13, 0.15, 0.15] },
        }
    }
}

/// A look's colours, in sRGB.
struct Colours {
    skin: [f32; 3],
    hair: [f32; 3],
    /// The middle of the eyes.
    iris: [f32; 3],
    mouth: [f32; 3],
    shirt: [f32; 3],
    sleeves: [f32; 3],
    trousers: [f32; 3],
    belt: [f32; 3],
    shoes: [f32; 3],
}

const HEAD_Y: f32 = 1.7;
/// Where a person's head, torso and the top of it are, in blocks, as pieces
/// are measured from (feet at the origin, after `chunky`).
pub const HEAD_CENTRE: f32 = NECK + (HEAD_Y - NECK) * HEAD - DROP;
pub const TORSO_CENTRE: f32 = 1.14 - DROP;
pub const NECK_TOP: f32 = 1.14 + 0.34 - DROP;
/// The front of the face (people face -z).
const FRONT: f32 = -0.21;
/// The parts on the face sit just in front of it.
const ON_FACE: f32 = -0.215;
/// A red that ties ponytails and neckerchiefs, whatever else is chosen.
const RED: [f32; 3] = [0.8, 0.2, 0.18];
/// Cream, for the shirt under a jacket.
const CREAM: [f32; 3] = [0.9, 0.86, 0.76];

fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| (v * k).min(1.0))
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// How light a colour looks, 0 to 1.
fn light(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// A person being dressed, part by part.
struct Dress {
    parts: Vec<Part>,
    frame: Frame,
}

impl Dress {
    fn part(&mut self, name: &str, size: [f32; 3], at: [f32; 3], color: [f32; 3], leg: bool) {
        self.parts.push(Part {
            name: name.into(),
            size: Vec3::from_array(size),
            at: Vec3::from_array(at),
            color,
            leg,
            head: false,
            glow: false,
            light: 0.0,
            flame: false,
            paint: None,
        });
    }

    /// Still parts (hair, faces, the chest's clothes).
    fn add(&mut self, name: &str, size: [f32; 3], at: [f32; 3], color: [f32; 3]) {
        self.part(name, size, at, color, false);
    }

    /// The same part on both sides, `at` on the right (+x).
    fn pair(&mut self, name: &str, size: [f32; 3], at: [f32; 3], color: [f32; 3], leg: bool) {
        for side in [1.0, -1.0] {
            self.part(name, size, [at[0] * side, at[1], at[2]], color, leg);
        }
    }

    /// Something round each arm (a cuff, a stripe), swinging with it.
    fn round_arms(&mut self, name: &str, tall: f32, y: f32, color: [f32; 3]) {
        let (arm, out) = (self.frame.arm, self.frame.out);
        self.pair(name, [arm[0] + 0.01, tall, arm[1] + 0.01], [out, y, 0.0], color, true);
    }

    /// Something round the chest (a stripe), a little bigger than it.
    fn round_chest(&mut self, name: &str, tall: f32, y: f32, color: [f32; 3]) {
        let c = self.frame.chest;
        self.add(name, [c[0] + 0.008, tall, c[1] + 0.008], [0.0, y, 0.0], color);
    }

    /// On the front of the chest, `x` across and `y` up.
    fn on_chest(&mut self, name: &str, size: [f32; 2], x: f32, y: f32, color: [f32; 3]) {
        let z = -self.frame.chest[1] / 2.0 - 0.01;
        self.add(name, [size[0], size[1], 0.022], [x, y, z], color);
    }

    /// On the back of the chest.
    fn on_back(&mut self, name: &str, size: [f32; 2], x: f32, y: f32, color: [f32; 3]) {
        let z = self.frame.chest[1] / 2.0 + 0.01;
        self.add(name, [size[0], size[1], 0.022], [x, y, z], color);
    }

    /// On the face, `x` across from the middle and `y` up from the ground.
    fn on_face(&mut self, name: &str, size: [f32; 2], x: f32, y: f32, color: [f32; 3]) {
        self.add(name, [size[0], size[1], 0.02], [x, y, ON_FACE], color);
    }
}

/// The body every look starts from: legs, shoes, arms, hands, the chest,
/// a belt, the head and its face (eyes, brows, a mouth), named as `worn`
/// and `held` look for them.
fn body(build: Build, c: &Colours) -> Dress {
    let f = build.frame();
    let (chest, arm, out, hand) = (f.chest, f.arm, f.out, f.hand);
    let mut d = Dress { parts: vec![], frame: f };
    d.pair("leg cloth", [0.25, 0.8, 0.27], [0.13, 0.4, 0.0], c.trousers, true);
    d.pair("shoe", [0.26, 0.12, 0.32], [0.13, 0.06, -0.025], c.shoes, true);
    d.pair("sleeve cloth", [arm[0], 0.5, arm[1]], [out, 1.22, 0.0], c.sleeves, true);
    d.pair("hand", hand, [out, 0.97 - hand[1] / 2.0, 0.0], c.skin, true);
    d.add("shirt cloth", [chest[0], 0.68, chest[1]], [0.0, 1.14, 0.0], c.shirt);
    d.add("belt", [chest[0] + 0.015, 0.07, chest[1] + 0.01], [0.0, 0.84, 0.0], c.belt);
    d.add("face", [0.44, 0.44, 0.42], [0.0, HEAD_Y, 0.0], c.skin);
    // big eyes: a white, the iris to the inside, a dark middle and a glint
    // (matte, as skin is, so they don't mirror the sky; only the glint shines)
    d.pair("white face", [0.11, 0.12, 0.02], [0.1, 1.72, ON_FACE], [0.97, 0.97, 0.95], false);
    d.pair("iris face", [0.075, 0.1, 0.02], [0.085, 1.715, ON_FACE - 0.006], c.iris, false);
    d.pair("dark face", [0.045, 0.065, 0.02], [0.08, 1.71, ON_FACE - 0.012], [0.06, 0.05, 0.05], false);
    d.pair("eye", [0.024, 0.024, 0.02], [0.1, 1.745, ON_FACE - 0.018], [1.0, 1.0, 1.0], false);
    d.pair("brow", [0.12, 0.028, 0.02], [0.1, 1.805, ON_FACE], mul(c.hair, 0.8), false);
    d.on_face("face", [0.09, 0.025], 0.0, 1.6, c.mouth);
    d
}

/// Lashes over the eyes, flicked out at the ends.
fn lashes(d: &mut Dress) {
    let dark = [0.09, 0.07, 0.06];
    d.pair("lash", [0.12, 0.02, 0.02], [0.1, 1.785, ON_FACE - 0.008], dark, false);
    d.pair("lash", [0.03, 0.03, 0.02], [0.165, 1.795, ON_FACE - 0.008], dark, false);
}

/// Soft colour on the cheeks.
fn blush(d: &mut Dress, skin: [f32; 3]) {
    d.pair("blush face", [0.08, 0.04, 0.012], [0.15, 1.655, FRONT - 0.003], mix(skin, [0.95, 0.5, 0.52], 0.35), false);
}

/// A few freckles over the cheeks.
fn freckles(d: &mut Dress, skin: [f32; 3]) {
    for (x, y) in [(0.13, 1.69), (0.17, 1.675), (0.15, 1.7)] {
        d.pair("freckle face", [0.018, 0.018, 0.01], [x, y, FRONT - 0.005], mix(skin, [0.55, 0.32, 0.2], 0.45), false);
    }
}

/// The crown of the head and the hair down the back of it (`back` is how
/// far down it goes).
fn crown(d: &mut Dress, hair: [f32; 3], back: f32) {
    d.add("hair", [0.47, 0.12, 0.45], [0.0, 1.94, 0.01], hair);
    d.add("hair", [0.47, back, 0.1], [0.0, 1.95 - back / 2.0, 0.2], hair);
}

/// A fringe across the brow, in locks of different lengths that stand a
/// little apart, so it reads as hair rather than a slab; and a few soft
/// tufts over the crown (all under a cap's rim).
fn fringe(d: &mut Dress, hair: [f32; 3], tall: f32, y: f32) {
    let top = y + tall / 2.0;
    for (x, long, out, shade) in [(-0.176, 1.0, 0.0, 1.0), (-0.059, 1.35, 0.006, 0.92), (0.059, 0.85, 0.0, 1.0), (0.176, 1.2, 0.005, 0.92)] {
        let t = tall * long;
        d.add("hair", [0.118, t, 0.04], [x, top - t / 2.0, -0.215 - out], mul(hair, shade));
    }
    for (x, z, w, shade) in [(-0.1, -0.08, 0.16, 0.92), (0.09, 0.0, 0.18, 1.06), (-0.05, 0.12, 0.17, 0.95)] {
        d.add("hair", [w, 0.03, w * 0.9], [x, 2.004, z], mul(hair, shade));
    }
}

/// The hair (`HAIRS`). Everything over a cap's rim stays inside it.
fn hair_style(d: &mut Dress, style: usize, hair: [f32; 3], skin: [f32; 3]) {
    match style {
        // short and tousled: a lock over one brow, and sideburns
        0 => {
            crown(d, hair, 0.3);
            fringe(d, hair, 0.08, 1.86);
            d.add("hair", [0.17, 0.06, 0.04], [0.11, 1.83, -0.219], hair);
            d.pair("hair", [0.04, 0.17, 0.1], [0.225, 1.8, -0.03], hair, false);
        }
        // cropped close
        1 => {
            d.add("hair", [0.47, 0.1, 0.45], [0.0, 1.93, 0.01], hair);
            d.add("hair", [0.47, 0.26, 0.08], [0.0, 1.79, 0.2], hair);
            d.add("hair", [0.47, 0.04, 0.03], [0.0, 1.875, -0.214], hair);
        }
        // long, a fringe swept to one side and hair down by the face; with
        // a daisy over the right ear
        2 | 3 => {
            crown(d, hair, 0.66);
            fringe(d, hair, 0.07, 1.875);
            d.add("hair", [0.2, 0.06, 0.04], [-0.12, 1.83, -0.218], hair);
            d.pair("hair", [0.04, 0.36, 0.22], [0.228, 1.7, 0.08], hair, false);
            if style == 3 {
                for (dy, dz) in [(0.05, 0.0), (-0.05, 0.0), (0.0, 0.05), (0.0, -0.05)] {
                    d.add("petal", [0.025, 0.055, 0.055], [0.262, 1.84 + dy, -0.02 + dz], [0.97, 0.95, 0.9]);
                }
                d.add("petal", [0.03, 0.05, 0.05], [0.268, 1.84, -0.02], [0.98, 0.78, 0.22]);
            }
        }
        // a ponytail out of a red tie at the back
        4 => {
            crown(d, hair, 0.3);
            fringe(d, hair, 0.08, 1.86);
            d.pair("hair", [0.04, 0.16, 0.1], [0.23, 1.8, -0.1], hair, false);
            d.add("tie cloth", [0.12, 0.08, 0.06], [0.0, 1.83, 0.28], RED);
            d.add("hair", [0.14, 0.36, 0.09], [0.0, 1.61, 0.3], hair);
            d.add("hair", [0.1, 0.1, 0.07], [0.0, 1.39, 0.3], hair);
        }
        // a bun low at the back, under a cap's rim
        5 => {
            crown(d, hair, 0.3);
            fringe(d, hair, 0.06, 1.87);
            d.pair("hair", [0.04, 0.14, 0.1], [0.23, 1.81, -0.08], hair, false);
            d.add("hair", [0.2, 0.18, 0.13], [0.0, 1.73, 0.29], hair);
        }
        // a bob to the chin
        6 => {
            crown(d, hair, 0.42);
            fringe(d, hair, 0.09, 1.855);
            d.pair("hair", [0.04, 0.3, 0.34], [0.229, 1.72, 0.04], hair, false);
        }
        // shaved: a shadow of hair over the crown
        _ => {
            let shade = mix(hair, skin, 0.45);
            d.add("hair", [0.45, 0.02, 0.43], [0.0, 1.925, 0.0], shade);
            d.add("hair", [0.45, 0.22, 0.02], [0.0, 1.81, 0.215], shade);
            d.add("hair", [0.44, 0.04, 0.012], [0.0, 1.9, -0.213], shade);
        }
    }
}

/// Beards and moustaches (`BEARDS`), and the thicker brows that go with a
/// beard.
fn beard_style(d: &mut Dress, style: usize, hair: [f32; 3], skin: [f32; 3]) {
    // a dark beard shows lighter than the hair, a light one darker
    let beard = mul(hair, if light(hair) < 0.25 { 1.25 } else { 0.9 });
    match style {
        // a shadow round the jaw
        1 => {
            let shade = mix(skin, beard, 0.4);
            d.add("stubble beard", [0.4, 0.1, 0.012], [0.0, 1.535, FRONT - 0.003], shade);
            d.pair("stubble beard", [0.012, 0.14, 0.26], [0.221, 1.56, -0.06], shade, false);
        }
        2 => d.add("moustache beard", [0.22, 0.045, 0.035], [0.0, 1.63, -0.228], beard),
        3 | 4 => {
            d.pair("brow", [0.13, 0.036, 0.022], [0.1, 1.8, ON_FACE - 0.002], mul(hair, 0.9), false);
            // round the jaw and under the chin, and a moustache over the mouth
            d.add("beard", [0.44, 0.13, 0.05], [0.0, 1.545, -0.225], beard);
            d.pair("beard", [0.05, 0.2, 0.26], [0.228, 1.6, -0.06], beard, false);
            d.add("beard", [0.44, 0.05, 0.3], [0.0, 1.47, -0.07], beard);
            if style == 4 {
                d.add("moustache beard", [0.22, 0.045, 0.035], [0.0, 1.63, -0.228], beard);
            }
        }
        _ => {}
    }
}

/// The top (`TOPS`), with its trim in the trim's colour.
fn dress_top(d: &mut Dress, kind: usize, c: &Colours, trim: [f32; 3]) {
    match kind {
        // a field jacket open over a cream shirt, with pockets, and a scarf
        // round the neck, one end down the front
        0 => {
            d.on_chest("undershirt cloth", [0.12, 0.5], 0.0, 1.2, CREAM);
            d.on_chest("pocket cloth", [0.13, 0.09], 0.15, 1.0, mul(c.shirt, 0.8));
            d.on_chest("pocket cloth", [0.13, 0.09], -0.15, 1.0, mul(c.shirt, 0.8));
            d.add("scarf", [0.5, 0.1, 0.36], [0.0, 1.46, 0.0], trim);
            d.add("scarf", [0.1, 0.26, 0.03], [-0.13, 1.3, -0.168], trim);
            d.add("scarf", [0.1, 0.03, 0.035], [-0.13, 1.16, -0.168], mul(trim, 0.75));
        }
        // overalls in the trousers' colour, a bib with a pocket and buttons,
        // straps over the shoulders, and the shirt's sleeves rolled
        1 => {
            let denim = c.trousers;
            d.on_chest("bib cloth", [0.34, 0.32], 0.0, 1.03, denim);
            d.add("pocket cloth", [0.14, 0.1, 0.02], [0.0, 1.07, -0.176], mul(denim, 0.82));
            d.on_chest("strap", [0.06, 0.29], 0.12, 1.335, denim);
            d.on_chest("strap", [0.06, 0.29], -0.12, 1.335, denim);
            d.on_back("strap", [0.06, 0.6], 0.12, 1.18, denim);
            d.on_back("strap", [0.06, 0.6], -0.12, 1.18, denim);
            d.pair("button", [0.045, 0.045, 0.02], [0.12, 1.17, -0.178], trim, false);
            d.round_arms("cuff cloth", 0.06, 1.06, mul(c.sleeves, 0.85));
        }
        // a blouse with a collar and buttons
        2 => {
            d.on_chest("collar cloth", [0.13, 0.06], 0.075, 1.45, trim);
            d.on_chest("collar cloth", [0.13, 0.06], -0.075, 1.45, trim);
            for y in [1.32, 1.17, 1.02] {
                d.on_chest("button", [0.035, 0.035], 0.0, y, trim);
            }
            d.round_arms("cuff cloth", 0.05, 1.0, mul(c.sleeves, 0.86));
        }
        // stripes round the top and the sleeves, and a red neckerchief
        3 => {
            for y in [0.95, 1.08, 1.21, 1.34] {
                d.round_chest("stripe cloth", 0.05, y, trim);
            }
            for y in [1.04, 1.17, 1.3] {
                d.round_arms("stripe cloth", 0.05, y, trim);
            }
            for (w, y) in [(0.24, 1.45), (0.16, 1.41), (0.08, 1.37)] {
                d.on_chest("scarf", [w, 0.04], 0.0, y, RED);
            }
        }
        // a jumper with bands at the neck, across the chest, at the hem and the cuffs
        4 => {
            d.on_chest("rib cloth", [0.22, 0.05], 0.0, 1.455, trim);
            d.round_chest("band cloth", 0.08, 1.24, trim);
            d.round_chest("band cloth", 0.05, 0.9, trim);
            d.round_arms("cuff cloth", 0.05, 1.0, trim);
        }
        // a hoodie: the hood down the back, drawstrings and a pocket in front
        _ => {
            let z = d.frame.chest[1] / 2.0 + 0.04;
            d.add("hood cloth", [0.42, 0.2, 0.08], [0.0, 1.4, z], mul(c.shirt, 0.9));
            d.on_chest("hood cloth", [0.3, 0.05], 0.0, 1.455, mul(c.shirt, 0.9));
            d.on_chest("string cloth", [0.025, 0.16], 0.06, 1.34, trim);
            d.on_chest("string cloth", [0.025, 0.16], -0.06, 1.34, trim);
            d.on_chest("pocket cloth", [0.32, 0.13], 0.0, 1.0, mul(c.shirt, 0.85));
            d.round_arms("cuff cloth", 0.05, 1.0, mul(c.sleeves, 0.86));
        }
    }
}

/// Shoes (`FEET`): the body's own, boots up the ankle, or wellies to the
/// shin with round toes.
fn shoes(d: &mut Dress, kind: usize, colour: [f32; 3]) {
    match kind {
        1 => d.pair("shoe", [0.27, 0.12, 0.29], [0.13, 0.17, 0.0], colour, true),
        2 => {
            d.pair("welly", [0.26, 0.26, 0.29], [0.13, 0.13, -0.005], colour, true);
            d.pair("welly", [0.26, 0.1, 0.05], [0.13, 0.05, -0.165], colour, true);
        }
        _ => {}
    }
}

// ---------- the mirror ----------

/// While the player chooses their look (`Screen::Look`) or makes one
/// (`Screen::Maker`) they see their body from in front, standing on the
/// right of the picture: how far round it's turned and where it's turning
/// to (so they can see it from every side), and where the camera looks
/// from. The camera keeps still while it turns.
#[derive(Resource)]
pub struct Mirror {
    pub turn: f32,
    pub want: f32,
    /// The direction from the body to the camera (a yaw, as bodies face),
    /// and how far.
    pub way: f32,
    pub far: f32,
    /// How far the wheel has zoomed in (1 is the whole body).
    pub zoom: f32,
    /// The look under the picker's cursor, or the one being made.
    pub preview: Option<Look>,
}

/// How far round a body first stands: three quarters on, so its face and
/// side both show.
pub const THREE_QUARTERS: f32 = 0.45;
/// The field of view the mirror is seen through (degrees, up and down)
/// with room to stand back: a portrait's, so the body isn't stretched at
/// the side of the picture. Closer in, it widens to keep head and toes in.
const FOV: f32 = 32.0;
/// How much of a body's height the picture shows, top to bottom.
const SHOWN: f32 = 2.7;
/// How far across the picture the body stands, from the middle to the
/// right edge: clear of the menu on the left.
const ACROSS: f32 = 0.42;

impl Default for Mirror {
    fn default() -> Self {
        Self { turn: THREE_QUARTERS, want: THREE_QUARTERS, way: 0.0, far: 0.0, zoom: 1.0, preview: None }
    }
}

/// How far from a body the mirror would stand, to show it head to toe.
fn standing_back() -> f32 {
    SHOWN / (2.0 * (FOV.to_radians() / 2.0).tan())
}

/// Where to look at a body standing at `feet` facing `yaw` from: the first
/// of a few ways round from its front with room for the camera, or the one
/// with the most. A direction (as `Mirror::way`) and how far.
pub fn mirror_spot(voxels: &crate::world::Voxels, feet: Vec3, yaw: f32) -> (f32, f32) {
    let want = standing_back();
    // clear at the knees, the hands and the head, so no block stands in front
    let room = |a: f32| {
        let dir = Vec3::new(-a.sin(), 0.0, -a.cos());
        let mut s = 0.0;
        while s < want {
            s += 0.2;
            if [0.5, 1.2, 1.9].iter().any(|h| crate::blocks::is_solid(voxels.at((feet + Vec3::Y * *h + dir * s).floor().as_ivec3()))) {
                return (s - 0.35).max(0.5);
            }
        }
        want
    };
    let mut best = (yaw, 0.0);
    for t in [0.0, 0.7, -0.7, 1.4, -1.4, std::f32::consts::PI] {
        let d = room(yaw + t);
        if d >= want {
            return (yaw + t, d);
        }
        if d > best.1 {
            best = (yaw + t, d);
        }
    }
    best
}

/// The mirror's field of view (degrees, up and down), `far` from the body.
pub fn mirror_fov(far: f32) -> f32 {
    (2.0 * (SHOWN / (2.0 * far.max(0.1))).atan()).to_degrees().clamp(FOV, 80.0)
}

/// How far the wheel can zoom in and out.
pub const ZOOM: (f32, f32) = (0.8, 2.6);

/// `mirror_fov` narrowed by the wheel's zoom.
pub fn mirror_fov_zoomed(far: f32, zoom: f32) -> f32 {
    mirror_fov(far) / zoom.clamp(ZOOM.0, ZOOM.1)
}

/// Whether a pointer is over the picture of the body, right of the menu,
/// where dragging turns it and the wheel zooms.
pub fn over_body(cursor: Vec2, window: Vec2) -> bool {
    cursor.x > 640.0 * window.y / 720.0
}

/// The camera looking at a body standing at `feet` from `way`, `far` off,
/// with the body a little right of the middle of a picture `aspect` wide.
pub fn mirror_camera(feet: Vec3, way: f32, far: f32, aspect: f32, zoom: f32) -> Transform {
    let dir = Vec3::new(-way.sin(), 0.0, -way.cos());
    let at = feet + dir * far + Vec3::Y * 1.2;
    // zooming in closes on the face
    let aim = 1.0 + 0.5 * ((zoom - 1.0) / 1.5).clamp(0.0, 1.0);
    let look = Transform::from_translation(at).looking_at(feet + Vec3::Y * aim, Vec3::Y);
    // turned left until the body stands ACROSS of the way to the right edge
    let half_across = (mirror_fov_zoomed(far, zoom).to_radians() / 2.0).tan() * aspect.max(0.5);
    // further right on squarer screens, where the menu takes more of the width
    let across = (ACROSS * 1.78 / aspect.max(0.5)).clamp(ACROSS, 0.6);
    let off = (across * half_across).atan();
    Transform { rotation: Quat::from_rotation_y(off) * look.rotation, ..look }
}

/// Turns the body in the mirror an eighth of the way round at a time (left
/// and right on the picker; X or F in the maker, where left and right
/// change what's chosen; a click on the Turn prompt on either) or with the
/// right stick, eased so it never jumps; and keeps the look under the
/// picker's cursor, or the one being made, to show. Away from both it
/// stands three quarters on again.
#[allow(clippy::too_many_arguments)]
pub fn mirror(
    c: Res<crate::input::Controls>,
    focus: Res<crate::ui::Focus>,
    lib: Res<crate::creations::Library>,
    scripts: Res<crate::script::Scripts>,
    settings: Res<crate::settings::Settings>,
    info: Res<crate::ui::WorldInfo>,
    time: Res<Time>,
    clicks: Query<(&Interaction, &crate::ui::MenuPrompt), Changed<Interaction>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<bevy::input::mouse::AccumulatedMouseMotion>,
    mut dragging: Local<bool>,
    mut mirror: ResMut<Mirror>,
) {
    use crate::ui::{Act, Kind, Screen};
    if !focus.screen.mirror() {
        if mirror.want != THREE_QUARTERS || mirror.preview.is_some() || mirror.zoom != 1.0 {
            *mirror = Mirror::default();
        }
        return;
    }
    let maker = focus.screen == Screen::Maker;
    let preview = if maker {
        Some(Look::of(focus.maker).wearing(maker_pieces(&focus, &settings)))
    } else {
        let (_, items) = crate::ui::menu_items(&focus, &lib, &scripts, &settings, &info);
        match items.get(focus.sel).map(|i| &i.kind) {
            Some(Kind::Button(Act::Wear(key))) => by_key(key),
            _ => None,
        }
    };
    if mirror.preview != preview {
        mirror.preview = preview;
    }
    let dt = time.delta_secs();
    let step = std::f32::consts::FRAC_PI_4;
    let clicked = clicks.iter().any(|(i, p)| *i == Interaction::Pressed && *p == crate::ui::MenuPrompt::Turn);
    // F (or X on a pad) turns the body wherever you are; left and right do too
    // where they don't change a row
    let sides = if maker { 0 } else { c.right as i32 - c.left as i32 };
    let keys = sides + (c.interact && focus.picking.is_none()) as i32;
    let slide = if focus.painting_piece().is_some() { 0.0 } else { c.slide };
    mirror.want += (keys + clicked as i32) as f32 * step + slide * dt * 2.5;
    // dragging across the picture with the mouse turns it by hand; the wheel zooms
    let over = windows.single().ok().and_then(|w| w.cursor_position().map(|p| over_body(p, w.size()))).unwrap_or(false);
    let painting = focus.painting_piece().is_some();
    if mouse.just_pressed(MouseButton::Left) {
        *dragging = over && focus.picking.is_none() && !painting;
    }
    if !mouse.pressed(MouseButton::Left) {
        *dragging = false;
    }
    if *dragging {
        mirror.want -= motion.delta.x * 0.012;
        mirror.turn = mirror.want;
    }
    if over && c.wheel != 0 && focus.picking.is_none() && !painting {
        mirror.zoom = (mirror.zoom * (1.0 - 0.12 * c.wheel as f32)).clamp(ZOOM.0, ZOOM.1);
    }
    let k = (dt * 6.0).min(1.0);
    mirror.turn += (mirror.want - mirror.turn) * k;
}

/// The pieces worn in the maker's mirror: the ones worn, and the one being
/// painted in place of any worn in its slot.
fn maker_pieces(focus: &crate::ui::Focus, settings: &crate::settings::Settings) -> Vec<(String, std::sync::Arc<crate::pieces::Piece>)> {
    let mut worn: Vec<_> = settings.pieces.iter().filter_map(|id| crate::pieces::cached(id).map(|p| (id.clone(), p))).collect();
    if let Some(d) = focus.painting_piece() {
        worn.retain(|(_, p)| p.slot != d.slot);
        worn.push((d.id(), std::sync::Arc::new(d.clone())));
    }
    worn
}

/// What this player wears, for the hello and the host (`Net::skin`), kept
/// as settings say.
pub fn keep(settings: Res<crate::settings::Settings>, mut net: ResMut<crate::net::Net>) {
    dress(&settings, &mut net);
}

/// `keep`, at once: what a hello says is right from the start.
pub fn dress(settings: &crate::settings::Settings, net: &mut crate::net::Net) {
    let hidden = settings.mask.is_some();
    let now = Some(settings.skin_id());
    if net.skin != now {
        net.skin = now;
    }
    if net.name != settings.shown_name() {
        net.name = settings.shown_name().to_string();
    }
    let on_map = settings.on_map && !settings.young && !hidden;
    if net.on_map != on_map {
        net.on_map = on_map;
    }
    let pieces: &[String] = if hidden { &[] } else { &settings.pieces };
    if net.pieces != pieces {
        net.pieces = pieces.to_vec();
    }
    let (pass, choice) = if hidden { ("", "") } else { (settings.tag_pass.as_str(), settings.tag_choice.as_str()) };
    if net.tag_pass != pass || net.tag_choice != choice {
        net.tag_pass = pass.to_string();
        net.tag_choice = choice.to_string();
    }
}

/// A soft light by the mirror, so a body shows at night and in caves too:
/// as bright as a lantern held near (and, ray traced, a lantern's stand-in
/// that only the tracer sees, as `held::hand_light` does).
#[derive(Component)]
pub struct MirrorLight;

#[allow(clippy::too_many_arguments)]
pub fn mirror_light(
    mut commands: Commands,
    focus: Res<crate::ui::Focus>,
    me: Res<crate::player::Me>,
    mirror: Res<Mirror>,
    clock: Res<crate::render::Clock>,
    eye: Res<crate::render::Eye>,
    rt: Option<Res<crate::render::Raytraced>>,
    blocks_mats: Option<Res<crate::mesh::BlockMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut light: Query<(Entity, &mut Transform, &mut PointLight), With<MirrorLight>>,
) {
    if !focus.screen.mirror() {
        for (e, ..) in &light {
            commands.entity(e).despawn();
        }
        return;
    }
    // over the camera's shoulder, a little above the body's head
    let dir = Vec3::new(-mirror.way.sin(), 0.0, -mirror.way.cos());
    let side = Vec3::new(dir.z, 0.0, -dir.x);
    let at = me.pos + dir * (mirror.far * 0.45).min(1.6) + side * 0.8 + Vec3::Y * 2.3;
    let lantern = crate::blocks::LANTERN;
    let (k, ..) = crate::render::lamp(lantern);
    let lumens = crate::render::flame_lumens(&clock, &eye) * k * 0.6;
    if let Ok((_, mut t, mut l)) = light.single_mut() {
        t.translation = at;
        l.intensity = lumens;
        return;
    }
    let mut e = commands.spawn((MirrorLight, PointLight { intensity: lumens, range: 10.0, color: Color::srgb(1.0, 0.93, 0.84), shadow_maps_enabled: false, ..default() }, Transform::from_translation(at)));
    if let (true, Some(m)) = (rt.is_some_and(|r| r.0), blocks_mats) {
        let mut data = crate::mesh::MeshData::default();
        crate::mesh::stand_in_round(&mut data, Vec3::ZERO, lantern);
        crate::render::trace_only(&mut e, meshes.add(data.into_mesh(true)), m.lamps.clone());
    }
}

/// The mirror's narrower lens, after `render::sky` sets the usual one.
pub fn mirror_lens(focus: Res<crate::ui::Focus>, mirror: Res<Mirror>, mut cam: Query<&mut Projection, With<crate::player::MainCamera>>) {
    if !focus.screen.mirror() {
        return;
    }
    if let Ok(mut proj) = cam.single_mut() {
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = mirror_fov_zoomed(mirror.far, mirror.zoom).to_radians();
        }
    }
}
