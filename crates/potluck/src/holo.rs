//! Holograms creations put in the world: gates (a glowing opening with a
//! frame, in one of three styles) and titles (a name that floats over a
//! gate and turns to face whoever looks). The host keeps them in
//! `Voxels::holos`, saves them with the world and sends them to every game
//! (`Msg::Holos`); each game draws them (`render::holo`, pictures from
//! `holo_text`). A creation places them with `@potluck/holo` and keeps
//! them by key (its own name and the key it gives).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The most gates, and the most titles, a world holds.
pub const MOST: usize = 256;
/// The most letters a title's name and second line have.
pub const NAME_LEN: usize = 24;
pub const LINE2_LEN: usize = 40;
/// The most letters a key has (the creation's name, a slash and its key).
pub const KEY_LEN: usize = 64;
/// How big a gate's opening may be, in blocks.
pub const MAX_SIDE: u8 = 16;

/// A colour, as red, green and blue bytes.
pub type Rgb = [u8; 3];

/// How a gate looks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GateStyle {
    /// A rising, twisting veil of light in a dark frame.
    Rift,
    /// A hex grid hologram in a stone arch, with two rings of runes behind.
    #[default]
    Glyph,
    /// Rising glowing blocks in a crumbled, stepped frame, with cubes
    /// orbiting.
    Voxel,
}

impl GateStyle {
    pub const ALL: [GateStyle; 3] = [GateStyle::Rift, GateStyle::Glyph, GateStyle::Voxel];

    pub fn name(self) -> &'static str {
        match self {
            GateStyle::Rift => "rift",
            GateStyle::Glyph => "glyph",
            GateStyle::Voxel => "voxel",
        }
    }

    pub fn by_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.name() == s)
    }
}

/// How a title looks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TitleStyle {
    /// Clean glowing letters with a scan beam.
    Rift,
    /// HUD brackets and a second line.
    #[default]
    Glyph,
    /// Chunky pixel letters with a block grid cut into them.
    Voxel,
    /// Sprayed, leaning letters on a mossy stone slab, with a small stone
    /// plaque hanging under it for the second line.
    Graffiti,
}

impl TitleStyle {
    pub const ALL: [TitleStyle; 4] = [TitleStyle::Rift, TitleStyle::Glyph, TitleStyle::Voxel, TitleStyle::Graffiti];

    pub fn name(self) -> &'static str {
        match self {
            TitleStyle::Rift => "rift",
            TitleStyle::Glyph => "glyph",
            TitleStyle::Voxel => "voxel",
            TitleStyle::Graffiti => "graffiti",
        }
    }

    pub fn by_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.name() == s)
    }

    /// Whether it's a hologram (scanlines, glitch and a beam) rather than a
    /// picture of stone and paint.
    pub fn is_hologram(self) -> bool {
        self != TitleStyle::Graffiti
    }
}

/// A gate: where it stands, which way its front looks, and how it's drawn.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Gate {
    /// The middle of the bottom edge of the opening, in blocks.
    pub at: [f32; 3],
    /// Which way its front faces (an index into `blocks::QUARTERS`: north
    /// is toward -z, east +x, south +z, west -x).
    pub facing: u8,
    /// A free turn about the vertical, in radians, that wins over `facing`
    /// (holo 0.2's `toward`): the front is (sin yaw, 0, cos yaw), so gates
    /// round a circle can each face its middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f32>,
    pub style: GateStyle,
    /// The opening's width and height, in blocks.
    pub w: u8,
    pub h: u8,
    /// Its two colours: the body of the light, and the glow at its rim.
    pub c1: Rgb,
    pub c2: Rgb,
    /// Whether it draws a frame of its own (the arch, the crumbled steps, or
    /// the rim's trim) round the opening, rather than blocks standing there.
    pub frame: bool,
}

impl Gate {
    pub fn tidy(mut self) -> Self {
        self.w = self.w.clamp(1, MAX_SIDE);
        self.h = self.h.clamp(1, MAX_SIDE);
        self.facing %= 4;
        self.yaw = self.yaw.filter(|y| y.is_finite()).map(|y| y.rem_euclid(std::f32::consts::TAU));
        for v in self.at.iter_mut().chain(std::iter::empty()) {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        self
    }

    /// The way its front points (a unit step along the ground).
    pub fn normal(&self) -> [f32; 3] {
        if let Some(y) = self.yaw {
            return [y.sin(), 0.0, y.cos()];
        }
        match self.facing % 4 {
            0 => [0.0, 0.0, -1.0],
            1 => [1.0, 0.0, 0.0],
            2 => [0.0, 0.0, 1.0],
            _ => [-1.0, 0.0, 0.0],
        }
    }
}

/// The quarter (`facing`) nearest a free turn: north is a yaw of half a turn,
/// east a quarter, south none and west three quarters.
pub fn quarter_of(yaw: f32) -> u8 {
    let q = (yaw.rem_euclid(std::f32::consts::TAU) / std::f32::consts::FRAC_PI_2).round() as i32 % 4;
    // yaw quarters 0..3 are south, east, north, west
    [2, 1, 0, 3][q as usize]
}

/// A title: a name over a gate (or on its own).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Title {
    /// The middle of its bottom edge, in blocks.
    pub at: [f32; 3],
    pub style: TitleStyle,
    pub text: String,
    pub line2: String,
    /// How wide it is in blocks when you're 20 blocks away (the game scales
    /// it by distance from there; see `scale_at`).
    pub width: f32,
    /// A tint for the holograms (graffiti takes its colours from the name).
    pub color: Rgb,
}

impl Title {
    pub fn tidy(mut self) -> Self {
        self.text = clean(&self.text, NAME_LEN);
        self.line2 = clean(&self.line2, LINE2_LEN);
        self.width = if self.width.is_finite() { self.width.clamp(1.0, 64.0) } else { 9.0 };
        for v in self.at.iter_mut() {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        self
    }
}

/// A line as it's kept: no control characters, trimmed, at most `n` letters.
pub fn clean(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect::<String>().trim().to_string()
}

/// Every gate and title in a world, by key.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Holos {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gates: BTreeMap<String, Gate>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub titles: BTreeMap<String, Title>,
}

impl Holos {
    pub fn is_empty(&self) -> bool {
        self.gates.is_empty() && self.titles.is_empty()
    }
}

/// How big a title is drawn, as a share of the size it has 20 blocks away
/// (`Title::width`), for a viewer `distance` blocks off: it grows as you
/// back off so it stays readable from the start, and shrinks as you walk
/// up. At 34 blocks it's about 11% of the screen's height, near 8%.
pub fn scale_at(distance: f32) -> f32 {
    (distance / 20.0).powf(1.25).clamp(0.1, 1.75)
}

/// A colour from `#rrggbb` (or `rrggbb`).
pub fn parse_colour(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// A colour as `#rrggbb`.
pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// A colour for each of a world's gates when a creation names none: from a
/// hash of the key, so a gate keeps its colours.
pub fn colours_for(key: &str, style: GateStyle) -> (Rgb, Rgb) {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    key.hash(&mut h);
    let hue = (h.finish() % 360) as f32;
    let a = hsv(hue, 0.55, 1.0);
    let b = hsv((hue + if style == GateStyle::Rift { 70.0 } else { 150.0 }) % 360.0, 0.5, 1.0);
    (a, b)
}

fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_colours_round_trip() {
        for s in GateStyle::ALL {
            assert_eq!(GateStyle::by_name(s.name()), Some(s));
        }
        for s in TitleStyle::ALL {
            assert_eq!(TitleStyle::by_name(s.name()), Some(s));
        }
        assert_eq!(parse_colour("#33cc99"), Some([0x33, 0xcc, 0x99]));
        assert_eq!(hex([0x33, 0xcc, 0x99]), "#33cc99");
        assert_eq!(parse_colour("nope"), None);
        assert_eq!(colours_for("a", GateStyle::Glyph), colours_for("a", GateStyle::Glyph));
    }

    #[test]
    fn titles_are_tidied() {
        let t = Title { at: [0.0; 3], style: TitleStyle::Graffiti, text: "  A very very very long name indeed\u{7} ".into(), line2: "x".repeat(99), width: f32::NAN, color: [0; 3] }.tidy();
        assert!(t.text.chars().count() <= NAME_LEN && !t.text.contains('\u{7}'));
        assert_eq!(t.line2.chars().count(), LINE2_LEN);
        assert_eq!(t.width, 9.0);
    }

    #[test]
    fn titles_read_from_spawn_and_shrink_up_close() {
        // a little over 1.7 times from 34 blocks, about a tenth very close
        assert!((scale_at(34.0) - 1.75).abs() < 1e-3 || scale_at(34.0) > 1.6);
        assert!(scale_at(7.0) < scale_at(34.0));
        assert_eq!(scale_at(0.5), 0.1);
        assert_eq!(scale_at(500.0), 1.75);
    }

    #[test]
    fn gates_keep_to_their_limits() {
        let g = Gate { at: [f32::NAN, 1.0, 2.0], facing: 7, style: GateStyle::Rift, w: 0, h: 200, c1: [0; 3], c2: [0; 3], frame: false, yaw: None }.tidy();
        assert_eq!((g.w, g.h, g.facing), (1, MAX_SIDE, 3));
        assert_eq!(g.at[0], 0.0);
        assert_eq!(g.normal(), [-1.0, 0.0, 0.0]);
        for f in 0..4u8 {
            let yaw = crate::render::holo::gate_yaw(f);
            assert_eq!(quarter_of(yaw), f, "yaw {yaw}");
            let free = Gate { yaw: Some(yaw), ..g.clone() }.tidy();
            let by_quarter = Gate { facing: f, ..g.clone() };
            let (a, b) = (free.normal(), by_quarter.normal());
            assert!((a[0] - b[0]).abs() < 1e-5 && (a[2] - b[2]).abs() < 1e-5, "{f}: {a:?} {b:?}");
        }
    }
}
