//! The glass the touch controls are made of, drawn from numbers when the game
//! starts: pieces of a ring round a stick, and the marks on them. A white edge
//! over a thin dark one shows on snow and in a cave alike, so the glass
//! itself can stay clear.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// How much of the glass shows, as the setting names it.
pub const NAMES: [&str; 3] = ["faint", "clear", "bold"];

pub fn next(name: &str) -> &'static str {
    let at = NAMES.iter().position(|n| *n == name).unwrap_or(2);
    NAMES[(at + 1) % 3]
}

/// How solid each part is: its edge, its tint, and a stick's knob.
#[derive(Clone, Copy)]
pub struct Glass {
    pub edge: f32,
    pub tint: f32,
    pub knob: f32,
}

pub fn of(name: &str) -> Glass {
    let (edge, tint, knob) = match name {
        "faint" => (0.34, 0.04, 0.16),
        "clear" => (0.6, 0.1, 0.26),
        _ => (0.85, 0.24, 0.42),
    };
    Glass { edge, tint, knob }
}

pub const INK: Color = Color::srgb(1.0, 0.976, 0.925);
pub const MINT: Color = Color::srgb(0.357, 0.89, 0.753);
pub const DARK: Color = Color::srgb(0.055, 0.075, 0.114);
/// Behind every white line.
pub const EDGE: Color = Color::srgb(0.02, 0.027, 0.047);

/// Pixels drawn for each line of the screen.
const FINE: f32 = 2.0;

/// A picture `size` lines square, from what's at each spot off its middle.
fn drawn(size: f32, at: impl Fn(Vec2) -> [f32; 4]) -> Image {
    let n = (size * FINE) as u32;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let p = (Vec2::new(x as f32, y as f32) + 0.5) / FINE - size / 2.0;
            data.extend(at(p).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
    }
    let mut img = Image::new(Extent3d { width: n, height: n, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    img.sampler = ImageSampler::linear();
    img
}

/// One colour, this solid, over another.
fn over(under: [f32; 4], c: Color, a: f32) -> [f32; 4] {
    let c = c.to_srgba();
    let all = a + under[3] * (1.0 - a);
    if all <= 0.0 {
        return [0.0; 4];
    }
    let mix = |new: f32, old: f32| (new * a + old * under[3] * (1.0 - a)) / all;
    [mix(c.red, under[0]), mix(c.green, under[1]), mix(c.blue, under[2]), all]
}

/// How much of a pixel a line this wide covers, this far from its middle.
fn cover(d: f32, wide: f32) -> f32 {
    ((wide / 2.0 - d) * FINE + 0.5).clamp(0.0, 1.0)
}

/// How round a piece's corners are.
const CORNER: f32 = 14.0;

/// How far a spot is inside (less than 0) or outside a piece of a ring: from
/// the ring's middle, between two distances and two angles in degrees.
pub fn piece_at(p: Vec2, [near, far]: [f32; 2], [from, to]: [f32; 2]) -> f32 {
    let r = p.length();
    let off = ((-p.y).atan2(p.x) - ((from + to) / 2.0).to_radians() + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let half = ((to - from) / 2.0).to_radians();
    let q = Vec2::new((r - (near + far) / 2.0).abs() - (far - near) / 2.0, (off.abs() - half) * r) + CORNER;
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - CORNER
}

/// How big a piece's picture is.
pub const PIECE: f32 = 220.0;

/// A piece of a ring, its picture's middle at `mid` from the ring's.
pub fn piece(rings: [f32; 2], angles: [f32; 2], mid: Vec2, glass: Glass, lit: bool) -> Image {
    let (edge, tint, line, fill) = if lit { (1.0, 0.34, MINT, MINT) } else { (glass.edge, glass.tint, Color::WHITE, DARK) };
    drawn(PIECE, |p| {
        let d = piece_at(p + mid, rings, angles);
        let c = over([0.0; 4], fill, tint * (0.5 - d * FINE).clamp(0.0, 1.0));
        let c = over(c, EDGE, edge * 0.5 * cover(d.abs(), 5.0));
        over(c, line, edge * cover(d.abs(), 2.4))
    })
}

/// The marks, on a 48 by 48 sheet: M starts a line, L, H and V go on, Q
/// bends and T bends on, Z closes and O is a circle.
pub const MARKS: [(&str, &str); 12] = [
    ("jump", "O24 8 4.5M24 18V28M24 19L12 13M24 19L36 13M24 28L14 32L17 41M24 28L34 32L31 41"),
    ("sneak", "M17 2L24 7.5L31 2O32.5 19 5M26 26L12 33M26 27L31 34L38 34M12 33L27 36L22 45H29M12 33L11 45H17"),
    ("stand", "M17 7.5L24 2L31 7.5O32.5 19 5M26 26L12 33M26 27L31 34L38 34M12 33L27 36L22 45H29M12 33L11 45H17"),
    ("run", "O32 8 4.5M27 17L20 29M27 18L32 25L40 24M26 17L15 17L11 24M20 29L29 34L26 43M20 29L15 37L6 37"),
    ("menu", "M10 14H38M10 24H38M10 34H38"),
    ("chat", "M9 11H39V32H24L15 40V32H9Z"),
    ("bag", "M12 20Q12 12 24 12T36 20V39H12ZM18 12V9Q18 6 24 6T30 9V12M18 39V29H30V39M12 24H36"),
    ("look", "O21 21 12M30 30L40 40"),
    ("hand", "M17 27V12Q17 8.5 20 8.5T23 12V22M23 21Q23 18 26 18T29 21V24M29 23Q29 20.5 32 20.5T35 23V31Q35 41 25 41Q19 41 16 36L11 28.5Q10 25.5 13 25Q15 25 17 28"),
    ("pick", "M10 40L30 18M13 12Q30 6 38 14Q44 22 37 36Q36 24 30 18Q24 13 13 12Z"),
    ("pow", "M24 6L28 17L39 12L34 23L43 30L31 31L29 42L21 33L10 38L14 27L5 19L17 18Z"),
    ("map", "M7 13L18 8L30 13L41 8V35L30 40L18 35L7 40ZM18 8V35M30 13V40"),
];

/// A mark's lines, end to end.
fn lines(marks: &str) -> Vec<(Vec2, Vec2)> {
    let mut out = vec![];
    let (mut at, mut start, mut bend) = (Vec2::ZERO, Vec2::ZERO, Vec2::ZERO);
    let mut rest = marks;
    while let Some(what) = rest.chars().next() {
        let end = rest[1..].find(|c: char| c.is_ascii_uppercase()).map_or(rest.len(), |i| i + 1);
        let n: Vec<f32> = rest[1..end].split_whitespace().map(|n| n.parse().expect("a number in a mark")).collect();
        rest = &rest[end..];
        let to = match what {
            'H' => Vec2::new(n[0], at.y),
            'V' => Vec2::new(at.x, n[0]),
            'Q' => Vec2::new(n[2], n[3]),
            'Z' => start,
            _ => Vec2::new(n[0], n[1]),
        };
        match what {
            'M' => start = to,
            'O' => {
                let spot = |i: u32| to + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 20.0) * n[2];
                out.extend((0..20).map(|i| (spot(i), spot(i + 1))));
            }
            'Q' | 'T' => {
                bend = if what == 'Q' { Vec2::new(n[0], n[1]) } else { at * 2.0 - bend };
                let spot = |i: u32| {
                    let t = i as f32 / 8.0;
                    at.lerp(bend, t).lerp(bend.lerp(to, t), t)
                };
                out.extend((0..8).map(|i| (spot(i), spot(i + 1))));
            }
            _ => out.push((at, to)),
        }
        at = to;
    }
    out
}

/// A mark's picture is this much bigger than its sheet, for its dark edge.
pub const ROOM: f32 = 56.0 / 48.0;

/// A mark, white with a thin dark edge.
pub fn mark(marks: &str) -> Image {
    let lines = lines(marks);
    drawn(48.0 * ROOM, |p| {
        let p = p + 24.0;
        let d = lines.iter().map(|(a, b)| {
            let along = ((p - a).dot(b - a) / (b - a).length_squared().max(0.001)).clamp(0.0, 1.0);
            p.distance(a.lerp(*b, along))
        }).fold(f32::MAX, f32::min);
        over(over([0.0; 4], EDGE, 0.5 * cover(d, 7.8)), INK, cover(d, 4.2))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_lines_on_their_sheet() {
        for (name, m) in MARKS {
            let l = lines(m);
            assert!(l.len() > 2, "{name}");
            for p in l.iter().flat_map(|(a, b)| [a, b]) {
                assert!(p.min_element() >= 0.0 && p.max_element() <= 48.0, "{name} goes off its sheet at {p}");
            }
        }
        assert_eq!(lines("M1 2H5V9Z").last(), Some(&(Vec2::new(5.0, 9.0), Vec2::new(1.0, 2.0))));
    }

    #[test]
    fn the_setting_goes_round() {
        assert_eq!([next("faint"), next("clear"), next("bold"), next("nonsense")], ["clear", "bold", "faint", "faint"]);
        assert!(of("faint").edge < of("clear").edge && of("clear").edge < of("bold").edge);
    }
}
