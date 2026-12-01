//! Pieces: things a player makes to wear in a slot of their look (hair, a
//! hat, glasses, something on the back, something round the neck). A piece
//! is a few boxes, each painted on every face, kept as one small JSON file
//! whose id is its SHA-256, so any game can fetch one by its hash and check
//! what it got. The market and the game run the same `check`.
//!
//! Every pixel is the same size on every part (`PIXELS` to a sixteenth of a
//! block), so a big box has more of them. A piece is drawn through
//! `Part::paint` like a Blockbench model: its pictures are packed into one
//! image (`Piece::sheet`) that the game keeps by the piece's id (`keep`).
//! See docs/skins.md for the plan this is step 2 of.

use crate::creatures::{Painted, Part, FACES};
use bevy::prelude::Vec3;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

/// Pixels to a sixteenth of a block, the same on every part.
pub const PIXELS: u32 = 2;
/// A sixteenth of a block.
pub const SIXTEENTH: f32 = 1.0 / 16.0;
/// The most boxes in a piece.
pub const MAX_BOXES: usize = 12;
/// The most a face is across, in pixels.
pub const MAX_FACE: u32 = 64;
/// The most colors in a piece's palette.
pub const MAX_COLOURS: usize = 32;
/// The biggest a piece's file may be.
pub const MAX_BYTES: usize = 24 * 1024;
/// How far a layer over a box (`Face::over`) stands out, in sixteenths.
pub const OVER: i32 = 1;
const LONGEST_NAME: usize = 24;
const MOST_TAGS: usize = 5;
/// What a picture's letters stand for, in order; `.` is see-through.
const LETTERS: &[u8; MAX_COLOURS] = b"0123456789abcdefghijklmnopqrstuv";
/// How far a layer over a box may reach past its slot's outline.
const REACH: i32 = 2 * OVER;

/// Where a piece is worn. Only the slots drawn on top of the look are here
/// so far; the body's own (torso, arms, legs, shoes) come with the box editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    Hair,
    Hat,
    Glasses,
    Back,
    Neck,
}

pub const SLOTS: [Slot; 5] = [Slot::Hair, Slot::Hat, Slot::Glasses, Slot::Back, Slot::Neck];

impl Slot {
    pub fn key(self) -> &'static str {
        match self {
            Slot::Hair => "hair",
            Slot::Hat => "hat",
            Slot::Glasses => "glasses",
            Slot::Back => "back",
            Slot::Neck => "neck",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Slot::Hair => "Hair",
            Slot::Hat => "Hat",
            Slot::Glasses => "Glasses",
            Slot::Back => "Back",
            Slot::Neck => "Neck",
        }
    }

    pub fn of(key: &str) -> Option<Slot> {
        SLOTS.into_iter().find(|s| s.key() == key)
    }

    /// Whether a piece here may have see-through pixels: only hair (strands)
    /// and glasses (frames), so nobody can make an invisible character.
    pub fn see_through(self) -> bool {
        matches!(self, Slot::Hair | Slot::Glasses)
    }

    /// Where the slot's boxes are measured from, in blocks on a person
    /// standing at the origin: the middle of the head, the middle of the
    /// torso, or the top of it (the neck).
    pub fn anchor(self) -> Vec3 {
        match self {
            Slot::Hair | Slot::Hat | Slot::Glasses => Vec3::new(0.0, crate::skins::HEAD_CENTRE, 0.0),
            Slot::Back => Vec3::new(0.0, crate::skins::TORSO_CENTRE, 0.0),
            Slot::Neck => Vec3::new(0.0, crate::skins::NECK_TOP, 0.0),
        }
    }

    /// The box in sixteenths round the anchor that a piece must stay inside:
    /// its lowest corner and its highest. People face -z, so the back is +z.
    pub fn outline(self) -> ([i32; 3], [i32; 3]) {
        match self {
            Slot::Hair => ([-7, -4, -7], [7, 10, 7]),
            Slot::Hat => ([-9, 2, -9], [9, 12, 9]),
            Slot::Glasses => ([-6, -2, -7], [6, 4, -4]),
            Slot::Back => ([-7, -7, 2], [7, 7, 9]),
            Slot::Neck => ([-6, -2, -6], [6, 2, 6]),
        }
    }

    /// The box a new piece starts as.
    fn blank(self) -> ([i32; 3], [u32; 3]) {
        match self {
            Slot::Hair => ([-5, 2, -5], [10, 5, 10]),
            Slot::Hat => ([-5, 4, -5], [10, 4, 10]),
            Slot::Glasses => ([-5, 0, -6], [10, 3, 1]),
            Slot::Back => ([-4, -4, 3], [8, 8, 3]),
            Slot::Neck => ([-5, -1, -5], [10, 2, 10]),
        }
    }

    /// Whether it sits on the head, so it moves with it.
    pub fn on_head(self) -> bool {
        matches!(self, Slot::Hair | Slot::Hat | Slot::Glasses)
    }
}

/// How a box is lit, as `textures::skins` has it; a piece keeps the game's
/// own look for each kind of thing.
pub const SHADES: [&str; 4] = ["cloth", "skin", "hair", "smooth"];

/// One face of a box: its picture, and the picture of a layer over it. A
/// picture is rows of letters (`LETTERS`, `.` for see-through), as many rows
/// as the face has pixels high and letters as it has across.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub base: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over: Vec<String>,
}

/// A box of a piece, in sixteenths round its slot's anchor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Boxed {
    pub min: [i32; 3],
    pub size: [u32; 3],
    pub shade: String,
    /// East, west, south, north, up, down (`creatures::FACES`).
    pub faces: Vec<Face>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub v: u32,
    pub slot: Slot,
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Colors as `rrggbb`, which the letters in the pictures pick from.
    pub palette: Vec<String>,
    pub boxes: Vec<Boxed>,
}

/// How many pixels a face of a box is across and high, for each of the six
/// faces: the east and west faces show its depth by its height, south and
/// north its width by its height, up and down its width by its depth.
pub fn face_pixels(size: [u32; 3]) -> [(u32, u32); 6] {
    let [w, h, d] = size.map(|s| s * PIXELS);
    [(d, h), (d, h), (w, h), (w, h), (w, d), (w, d)]
}

/// A box a layer over it covers: a sixteenth larger all round.
pub fn over_box(min: [i32; 3], size: [u32; 3]) -> ([i32; 3], [u32; 3]) {
    (min.map(|m| m - OVER), size.map(|s| s + 2 * OVER as u32))
}

impl Piece {
    /// A new piece: one plain box filling a good part of its slot, all in
    /// one color.
    pub fn blank(slot: Slot, name: &str, colour: [u8; 3]) -> Piece {
        let (min, size) = slot.blank();
        let px = face_pixels(size);
        let faces = px.iter().map(|&(w, h)| Face { base: vec!["0".repeat(w as usize); h as usize], over: vec![] }).collect();
        Piece {
            v: 1,
            slot,
            name: name.into(),
            tags: vec![],
            palette: vec![format!("{:02x}{:02x}{:02x}", colour[0], colour[1], colour[2])],
            boxes: vec![Boxed { min, size, shade: default_shade(slot).into(), faces }],
        }
    }

    /// The file: tidy JSON, the same bytes every time for the same piece.
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// The piece's id: the SHA-256 of its file, in hex.
    pub fn id(&self) -> String {
        id_of(&self.to_bytes())
    }

    /// Reads a file and checks it (`check`): every piece anyone loads has
    /// passed.
    pub fn from_bytes(bytes: &[u8]) -> Result<Piece, String> {
        if bytes.len() > MAX_BYTES {
            return Err(format!("It is {} KB; a piece may be at most {} KB.", bytes.len().div_ceil(1024), MAX_BYTES / 1024));
        }
        let piece: Piece = serde_json::from_slice(bytes).map_err(|e| format!("It isn't a piece: {e}"))?;
        piece.check()?;
        Ok(piece)
    }

    /// What the market and the game both check, with a plain reason for
    /// the first thing wrong: boxes inside the slot's outline, at most
    /// `MAX_BOXES`, a palette of at most `MAX_COLOURS`, faces the size their
    /// box says and no bigger than `MAX_FACE`, an opaque base layer, and
    /// see-through pixels only where the slot allows them.
    pub fn check(&self) -> Result<(), String> {
        if self.v != 1 {
            return Err("This piece is from a newer game.".into());
        }
        let name_ok = !self.name.trim().is_empty() && self.name.chars().count() <= LONGEST_NAME && self.name.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '\'' || c == '-');
        if !name_ok {
            return Err(format!("Its name must be 1 to {LONGEST_NAME} letters, numbers and spaces."));
        }
        if self.tags.len() > MOST_TAGS || self.tags.iter().any(|t| t.is_empty() || t.len() > 16 || !t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')) {
            return Err(format!("Tags: at most {MOST_TAGS}, each up to 16 lowercase letters or numbers."));
        }
        if self.palette.is_empty() || self.palette.len() > MAX_COLOURS {
            return Err(format!("It uses {} colors; a piece may use 1 to {MAX_COLOURS}.", self.palette.len()));
        }
        if self.palette.iter().any(|c| c.len() != 6 || !c.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err("A color in its palette isn't a color.".into());
        }
        if self.boxes.is_empty() || self.boxes.len() > MAX_BOXES {
            return Err(format!("It has {} boxes; a piece may have 1 to {MAX_BOXES}.", self.boxes.len()));
        }
        let (lo, hi) = self.slot.outline();
        for (n, b) in self.boxes.iter().enumerate() {
            let at = |what: &str| format!("Box {}: {what}", n + 1);
            if !SHADES.contains(&b.shade.as_str()) {
                return Err(at("it isn't cloth, skin, hair or smooth."));
            }
            if b.size.iter().any(|&s| s == 0 || s > 32) {
                return Err(at("each side must be 1 to 32 sixteenths."));
            }
            let inside = |min: [i32; 3], size: [u32; 3], reach: i32| (0..3).all(|k| min[k] >= lo[k] - reach && min[k] + size[k] as i32 <= hi[k] + reach);
            if !inside(b.min, b.size, 0) {
                return Err(at(&format!("it goes outside the {} outline.", self.slot.label().to_lowercase())));
            }
            if b.faces.len() != 6 {
                return Err(at("it needs a picture for each of its six faces."));
            }
            let (omin, osize) = over_box(b.min, b.size);
            let layers = [(b.size, false), (osize, true)];
            for (f, face) in b.faces.iter().enumerate() {
                for (size, over) in layers {
                    let rows = if over { &face.over } else { &face.base };
                    if over && rows.is_empty() {
                        continue;
                    }
                    let (w, h) = face_pixels(size)[f];
                    if w > MAX_FACE || h > MAX_FACE {
                        return Err(at(&format!("the {} face is {w} by {h} pixels; at most {MAX_FACE} by {MAX_FACE}.", FACES[f])));
                    }
                    if over && !inside(omin, osize, REACH) {
                        return Err(at("its top layer reaches too far out."));
                    }
                    if rows.len() != h as usize || rows.iter().any(|r| r.len() != w as usize) {
                        return Err(at(&format!("the {} face's picture isn't {w} by {h} pixels.", FACES[f])));
                    }
                    for c in rows.iter().flat_map(|r| r.bytes()) {
                        match LETTERS.iter().position(|&l| l == c) {
                            Some(i) if i < self.palette.len() => {}
                            Some(_) => return Err(at("a picture uses a color that isn't in the palette.")),
                            None if c == b'.' && (over || self.slot.see_through()) => {}
                            None if c == b'.' => return Err(at("only hair and glasses may have see-through pixels in their main picture.")),
                            None => return Err(at("a picture has a letter that isn't a color.")),
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn colour(&self, c: u8) -> Option<[u8; 4]> {
        let i = LETTERS.iter().position(|&l| l == c)?;
        let hex = self.palette.get(i)?;
        let n = u32::from_str_radix(hex, 16).ok()?;
        Some([(n >> 16) as u8, (n >> 8) as u8, n as u8, 255])
    }

    /// Every picture of the piece packed into one image (rows of pictures,
    /// left to right), and where each box's faces are in it as fractions of
    /// it (`Painted::faces`): for each box its base, then its layer over it
    /// if it has one.
    pub fn sheet(&self) -> (image::RgbaImage, Vec<(Option<Layer>, Option<Layer>)>) {
        let mut tiles: Vec<(usize, bool, usize)> = vec![];
        for (n, b) in self.boxes.iter().enumerate() {
            for f in 0..6 {
                tiles.push((n, false, f));
                if !b.faces[f].over.is_empty() {
                    tiles.push((n, true, f));
                }
            }
        }
        // shelves 128 wide, filled in order
        const ACROSS: u32 = 128;
        let (mut x, mut y, mut shelf) = (0u32, 0u32, 0u32);
        let mut at: Vec<(u32, u32, u32, u32)> = vec![];
        for &(n, over, f) in &tiles {
            let b = &self.boxes[n];
            let size = if over { over_box(b.min, b.size).1 } else { b.size };
            let (w, h) = face_pixels(size)[f];
            if x + w > ACROSS {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            at.push((x, y, w, h));
            x += w;
            shelf = shelf.max(h);
        }
        let height = (y + shelf).max(1);
        let mut img = image::RgbaImage::new(ACROSS, height);
        let mut out = vec![(None, None); self.boxes.len()];
        for (&(n, over, f), &(x, y, w, h)) in tiles.iter().zip(&at) {
            let face = &self.boxes[n].faces[f];
            let rows = if over { &face.over } else { &face.base };
            for (j, row) in rows.iter().enumerate() {
                for (i, c) in row.bytes().enumerate() {
                    let px = self.colour(c).unwrap_or([0, 0, 0, 0]);
                    img.put_pixel(x + i as u32, y + j as u32, image::Rgba(px));
                }
            }
            let rect = [x as f32 / ACROSS as f32, y as f32 / height as f32, (x + w) as f32 / ACROSS as f32, (y + h) as f32 / height as f32];
            let slot = if over { &mut out[n].1 } else { &mut out[n].0 };
            slot.get_or_insert_with(Layer::default).faces[f] = Some(rect);
        }
        (img, out)
    }

    /// The piece as parts to put on a person, painted from its sheet (kept
    /// under its id with `keep`, so drawing finds it): a part for each box,
    /// and one over it for a layer over it.
    pub fn parts(&self) -> Vec<Part> {
        let (img, layers) = self.sheet();
        let id = self.id();
        keep(&id, img);
        let anchor = self.slot.anchor();
        let mut parts = vec![];
        for (b, (base, over)) in self.boxes.iter().zip(layers) {
            for (layer, is_over) in [(base, false), (over, true)] {
                let Some(layer) = layer else { continue };
                let (min, size) = if is_over { over_box(b.min, b.size) } else { (b.min, b.size) };
                let size3 = Vec3::new(size[0] as f32, size[1] as f32, size[2] as f32) * SIXTEENTH;
                let mid = Vec3::new(min[0] as f32, min[1] as f32, min[2] as f32) * SIXTEENTH + size3 / 2.0;
                parts.push(Part {
                    name: format!("{} piece", self.slot.key()),
                    size: size3,
                    at: anchor + mid,
                    color: [1.0; 3],
                    leg: false,
                    head: self.slot.on_head(),
                    glow: false,
                    light: 0.0,
                    paint: Some(Box::new(Painted { file: format!("{PREFIX}{id}"), texture: 0, faces: layer.faces, tint: [1.0; 3], stamp: 0 })),
                });
            }
        }
        parts
    }

    /// Like `hit`, for one layer only (the box's layer over it counts even
    /// before anything is painted on it): where the painter aims.
    pub fn hit_on(&self, from: Vec3, dir: Vec3, over: bool) -> Option<Hit> {
        let anchor = self.slot.anchor();
        let mut best: Option<(f32, Hit)> = None;
        for (n, b) in self.boxes.iter().enumerate() {
            let (min, size) = if over { over_box(b.min, b.size) } else { (b.min, b.size) };
            let lo = anchor + Vec3::new(min[0] as f32, min[1] as f32, min[2] as f32) * SIXTEENTH;
            let hi = lo + Vec3::new(size[0] as f32, size[1] as f32, size[2] as f32) * SIXTEENTH;
            let Some((t, face, p)) = ray_box(from, dir, lo, hi) else { continue };
            if best.as_ref().is_some_and(|(bt, _)| *bt <= t) {
                continue;
            }
            let (w, h) = face_pixels(size)[face];
            let (a, v) = face_uv(face, p, lo, hi);
            best = Some((t, Hit { boxed: n, face, over, x: ((a * w as f32) as u32).min(w - 1), y: ((v * h as f32) as u32).min(h - 1) }));
        }
        best.map(|(_, h)| h)
    }

    /// What a ray hits: the nearest face of the piece's boxes, and the pixel
    /// on it, as `(box, face, layer is over, x, y)`. The ray is in blocks,
    /// on a person standing at the origin facing -z.
    pub fn hit(&self, from: Vec3, dir: Vec3) -> Option<Hit> {
        let anchor = self.slot.anchor();
        let mut best: Option<(f32, Hit)> = None;
        for (n, b) in self.boxes.iter().enumerate() {
            for over in [true, false] {
                if over && b.faces.iter().all(|f| f.over.is_empty()) {
                    continue;
                }
                let (min, size) = if over { over_box(b.min, b.size) } else { (b.min, b.size) };
                let lo = anchor + Vec3::new(min[0] as f32, min[1] as f32, min[2] as f32) * SIXTEENTH;
                let hi = lo + Vec3::new(size[0] as f32, size[1] as f32, size[2] as f32) * SIXTEENTH;
                let Some((t, face, p)) = ray_box(from, dir, lo, hi) else { continue };
                // a layer over a face that has none is passed through
                if over && b.faces[face].over.is_empty() {
                    continue;
                }
                if best.as_ref().is_some_and(|(bt, _)| *bt <= t) {
                    continue;
                }
                let (w, h) = face_pixels(size)[face];
                let (a, v) = face_uv(face, p, lo, hi);
                let x = ((a * w as f32) as u32).min(w - 1);
                let y = ((v * h as f32) as u32).min(h - 1);
                best = Some((t, Hit { boxed: n, face, over, x, y }));
            }
        }
        best.map(|(_, h)| h)
    }

    /// The letter of a pixel's color in the palette, adding the color when
    /// it's new (None when the palette is full).
    pub fn letter_for(&mut self, rgb: [u8; 3]) -> Option<u8> {
        let hex = format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
        if let Some(i) = self.palette.iter().position(|c| *c == hex) {
            return Some(LETTERS[i]);
        }
        if self.palette.len() >= MAX_COLOURS {
            return None;
        }
        self.palette.push(hex);
        Some(LETTERS[self.palette.len() - 1])
    }

    /// Paints a pixel (`.` rubs it out, on a layer over a face, and on a
    /// base layer of a slot that allows see-through pixels; a layer over a face is see-through where nothing is painted, since the opaque picture under it keeps everyone visible). A layer over a
    /// face starts when it's first painted. Returns whether anything changed.
    pub fn paint(&mut self, hit: Hit, letter: u8) -> bool {
        let see = self.slot.see_through();
        let Some(b) = self.boxes.get_mut(hit.boxed) else { return false };
        let (_, osize) = over_box(b.min, b.size);
        let (w, h) = face_pixels(if hit.over { osize } else { b.size })[hit.face];
        if hit.x >= w || hit.y >= h || (letter == b'.' && !hit.over && !see) {
            return false;
        }
        let face = &mut b.faces[hit.face];
        if hit.over && face.over.is_empty() {
            face.over = vec![".".repeat(w as usize); h as usize];
        }
        let rows = if hit.over { &mut face.over } else { &mut face.base };
        let row = &mut rows[hit.y as usize];
        if row.as_bytes()[hit.x as usize] == letter {
            return false;
        }
        row.replace_range(hit.x as usize..hit.x as usize + 1, std::str::from_utf8(&[letter]).unwrap_or("0"));
        true
    }

    /// Takes a layer off a face again when it has nothing left on it.
    pub fn tidy(&mut self) {
        for b in &mut self.boxes {
            for f in &mut b.faces {
                if f.over.iter().all(|r| r.bytes().all(|c| c == b'.')) {
                    f.over.clear();
                }
            }
        }
    }
}

/// A face of a box and a pixel on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub boxed: usize,
    pub face: usize,
    pub over: bool,
    pub x: u32,
    pub y: u32,
}

/// The rectangles of a box's six faces on a piece's sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layer {
    pub faces: [Option<[f32; 4]>; 6],
}

fn default_shade(slot: Slot) -> &'static str {
    match slot {
        Slot::Hair => "hair",
        Slot::Glasses => "smooth",
        _ => "cloth",
    }
}

/// Where a ray first meets a box: how far along, which face (in `FACES`'
/// order) and the point, or None.
fn ray_box(from: Vec3, dir: Vec3, lo: Vec3, hi: Vec3) -> Option<(f32, usize, Vec3)> {
    let (mut t0, mut t1, mut face) = (0.0f32, f32::MAX, None);
    for k in 0..3 {
        let (o, d, a, b) = (from[k], dir[k], lo[k], hi[k]);
        if d.abs() < 1e-9 {
            if o < a || o > b {
                return None;
            }
            continue;
        }
        let (mut ta, mut tb) = ((a - o) / d, (b - o) / d);
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        // the face it comes in through: moving up x it enters the west face
        let enter = match (k, d > 0.0) {
            (0, true) => 1,
            (0, false) => 0,
            (1, true) => 5,
            (1, false) => 4,
            (2, true) => 3,
            _ => 2,
        };
        if ta > t0 {
            t0 = ta;
            face = Some(enter);
        }
        t1 = t1.min(tb);
        if t0 > t1 {
            return None;
        }
    }
    face.map(|f| (t0, f, from + dir * t0))
}

/// How far across (0 to 1, from the left as the face is seen from outside)
/// and down a point on a face is.
fn face_uv(face: usize, p: Vec3, lo: Vec3, hi: Vec3) -> (f32, f32) {
    let u = |v: f32, a: f32, b: f32| ((v - a) / (b - a)).clamp(0.0, 1.0);
    match face {
        // seen from +x the right is -z
        0 => (1.0 - u(p.z, lo.z, hi.z), 1.0 - u(p.y, lo.y, hi.y)),
        1 => (u(p.z, lo.z, hi.z), 1.0 - u(p.y, lo.y, hi.y)),
        2 => (u(p.x, lo.x, hi.x), 1.0 - u(p.y, lo.y, hi.y)),
        3 => (1.0 - u(p.x, lo.x, hi.x), 1.0 - u(p.y, lo.y, hi.y)),
        // up: right is +x, the top of the picture is -z
        4 => (u(p.x, lo.x, hi.x), u(p.z, lo.z, hi.z)),
        _ => (u(p.x, lo.x, hi.x), 1.0 - u(p.z, lo.z, hi.z)),
    }
}

// ---------- the pictures the game keeps ----------

/// What `Painted::file` starts with for a piece's picture.
pub const PREFIX: &str = "piece:";

static SHEETS: RwLock<Option<HashMap<String, Arc<image::RgbaImage>>>> = RwLock::new(None);

/// Keeps a piece's picture by its id, for drawing.
pub fn keep(id: &str, img: image::RgbaImage) {
    let mut s = SHEETS.write().unwrap_or_else(|e| e.into_inner());
    s.get_or_insert_with(HashMap::new).entry(id.to_string()).or_insert_with(|| Arc::new(img));
}

/// A piece's picture, as `Part::paint`'s file names it (`piece:<id>`).
pub fn sheet(file: &str) -> Option<Arc<image::RgbaImage>> {
    let id = file.strip_prefix(PREFIX)?;
    SHEETS.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(id).cloned()
}

pub fn id_of(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

// ---------- drafts on this computer ----------

/// Where a player's pieces are kept: `pieces/` in the data folder.
pub fn folder() -> PathBuf {
    crate::settings::data_dir().join("pieces")
}

/// Saves a draft by its id (the same piece is the same file); returns the id.
pub fn save(piece: &Piece) -> std::io::Result<String> {
    let dir = folder();
    std::fs::create_dir_all(&dir)?;
    let bytes = piece.to_bytes();
    let id = id_of(&bytes);
    std::fs::write(dir.join(format!("{id}.json")), bytes)?;
    Ok(id)
}

/// The drafts saved here, newest first, each checked as it's read (a file
/// that fails is left out).
pub fn drafts() -> Vec<(String, Piece)> {
    let Ok(rd) = std::fs::read_dir(folder()) else { return vec![] };
    let mut v: Vec<_> = rd
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let id = path.file_stem()?.to_str()?.to_string();
            let bytes = std::fs::read(&path).ok()?;
            let when = e.metadata().ok()?.modified().ok()?;
            (id_of(&bytes) == id).then_some(())?;
            Some((when, id, Piece::from_bytes(&bytes).ok()?))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, id, p)| (id, p)).collect()
}

static CACHED: RwLock<Option<HashMap<String, Option<Arc<Piece>>>>> = RwLock::new(None);

/// A saved piece by its id, read from `pieces/` once and checked (None for
/// one that's gone or fails the checks).
pub fn cached(id: &str) -> Option<Arc<Piece>> {
    if let Some(p) = CACHED.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(id)) {
        return p.clone();
    }
    let ok = id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit());
    let piece = ok
        .then(|| std::fs::read(folder().join(format!("{id}.json"))).ok())
        .flatten()
        .filter(|b| id_of(b) == id)
        .and_then(|b| Piece::from_bytes(&b).ok())
        .map(Arc::new);
    CACHED.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id.to_string(), piece.clone());
    piece
}

impl Piece {
    /// The four corners of a pixel on a face, in blocks on a person standing
    /// at the origin, a little off the face so they show.
    pub fn pixel_corners(&self, hit: Hit) -> [Vec3; 4] {
        let b = &self.boxes[hit.boxed];
        let (min, size) = if hit.over { over_box(b.min, b.size) } else { (b.min, b.size) };
        let lo = self.slot.anchor() + Vec3::new(min[0] as f32, min[1] as f32, min[2] as f32) * SIXTEENTH;
        let hi = lo + Vec3::new(size[0] as f32, size[1] as f32, size[2] as f32) * SIXTEENTH;
        let (w, h) = face_pixels(size)[hit.face];
        let at = |i: f32, j: f32| {
            let (u, v) = (i / w as f32, j / h as f32);
            let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
            const OUT: f32 = 0.004;
            match hit.face {
                0 => Vec3::new(hi.x + OUT, l(hi.y, lo.y, v), l(hi.z, lo.z, u)),
                1 => Vec3::new(lo.x - OUT, l(hi.y, lo.y, v), l(lo.z, hi.z, u)),
                2 => Vec3::new(l(lo.x, hi.x, u), l(hi.y, lo.y, v), hi.z + OUT),
                3 => Vec3::new(l(hi.x, lo.x, u), l(hi.y, lo.y, v), lo.z - OUT),
                4 => Vec3::new(l(lo.x, hi.x, u), hi.y + OUT, l(lo.z, hi.z, v)),
                _ => Vec3::new(l(lo.x, hi.x, u), lo.y - OUT, l(hi.z, lo.z, v)),
            }
        };
        let (x, y) = (hit.x as f32, hit.y as f32);
        [at(x, y), at(x + 1.0, y), at(x + 1.0, y + 1.0), at(x, y + 1.0)]
    }
}
