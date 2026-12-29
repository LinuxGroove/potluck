//! The face of a notice board, painted from code: the title, the choices as
//! paper notes pinned on, the chosen one lifted. It goes on the board's
//! model (`signview`), so it's part of the board and nothing in the world
//! can come between them.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The picture's size: the board's face is 14 by 8 sixteenths.
pub const W: usize = 784;
pub const H: usize = 448;

static BARLOW: &[u8] = include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf");
static BUNGEE: &[u8] = include_bytes!("../../../assets/fonts/Bungee-Regular.ttf");

/// Where each of `n` notes goes on the face, as (left, top, width, height)
/// shares of it: rows of up to three, centred.
pub fn cells(n: usize) -> Vec<[f32; 4]> {
    let rows = n.div_ceil(3).max(1);
    let (cw, gap, rgap) = (0.27, 0.03, 0.05);
    let ch = (0.19f32).min((0.56 - (rows as f32 - 1.0) * rgap) / rows as f32);
    let block = rows as f32 * ch + (rows as f32 - 1.0) * rgap;
    let y0 = 0.37 + (0.56 - block) / 2.0;
    let mut out = Vec::new();
    for i in 0..n {
        let (row, col) = (i / 3, i % 3);
        let in_row = (n - row * 3).min(3);
        let x0 = (1.0 - (in_row as f32 * cw + (in_row as f32 - 1.0) * gap)) / 2.0;
        out.push([x0 + col as f32 * (cw + gap), y0 + row as f32 * (ch + rgap), cw, ch]);
    }
    out
}

fn grain(n: u32) -> f32 {
    let x = n.wrapping_mul(2654435761).rotate_left(13).wrapping_mul(40503);
    (x >> 8 & 0xffff) as f32 / 65535.0
}

struct Canvas {
    px: Vec<u8>,
}

impl Canvas {
    fn blend(&mut self, x: i32, y: i32, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 || a <= 0.0 {
            return;
        }
        let i = (y as usize * W + x as usize) * 4;
        let da = self.px[i + 3] as f32 / 255.0;
        let oa = a + da * (1.0 - a);
        for k in 0..3 {
            self.px[i + k] = ((c[k] as f32 * a + self.px[i + k] as f32 * da * (1.0 - a)) / oa) as u8;
        }
        self.px[i + 3] = (oa * 255.0) as u8;
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: [u8; 3], a: f32) {
        for yy in y.round() as i32..(y + h).round() as i32 {
            for xx in x.round() as i32..(x + w).round() as i32 {
                self.blend(xx, yy, c, a);
            }
        }
    }

    /// A box with a border of `b` dots.
    fn framed(&mut self, x: f32, y: f32, w: f32, h: f32, fill: [u8; 3], edge: [u8; 3], b: f32) {
        self.rect(x, y, w, h, edge, 1.0);
        self.rect(x + b, y + b, w - 2.0 * b, h - 2.0 * b, fill, 1.0);
    }

    fn text(&mut self, font: &FontRef, s: &str, size: f32, cx: f32, base: f32, c: [u8; 3], shadow: bool) {
        let scaled = font.as_scaled(PxScale::from(size));
        let width: f32 = s.chars().map(|ch| scaled.h_advance(font.glyph_id(ch))).sum();
        for pass in 0..2 {
            if pass == 0 && !shadow {
                continue;
            }
            let off = if pass == 0 { 2.0 } else { 0.0 };
            let mut x = cx - width / 2.0 + off;
            for ch in s.chars() {
                let id = font.glyph_id(ch);
                if let Some(o) = font.outline_glyph(id.with_scale_and_position(PxScale::from(size), ab_glyph::point(x, base + off))) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, cover| {
                        let col = if pass == 0 { [14, 8, 4] } else { c };
                        self.blend(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, col, cover * if pass == 0 { 0.7 } else { 1.0 });
                    });
                }
                x += scaled.h_advance(id);
            }
        }
    }
}

fn width(font: &FontRef, s: &str, size: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    s.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum()
}

/// `s` in as large a size as fits `room`, at most `size`.
fn fit(font: &FontRef, s: &str, size: f32, room: f32) -> f32 {
    let w = width(font, s, size);
    if w > room { size * room / w } else { size }
}

/// Up to two lines of `s` that each fit `room`.
fn wrap(font: &FontRef, s: &str, size: f32, room: f32) -> Vec<String> {
    let mut lines: Vec<String> = vec![String::new()];
    for word in s.split_whitespace() {
        let cur = lines.last().unwrap();
        let tried = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if width(font, &tried, size) <= room || cur.is_empty() {
            *lines.last_mut().unwrap() = tried;
        } else {
            lines.push(word.to_string());
        }
    }
    lines.truncate(2);
    lines
}

/// The board's face: a kicker, a title, a line under it and the notes.
pub fn board_image(kicker: Option<&str>, title: &str, sub: Option<&str>, notes: &[String], picked: Option<usize>) -> Image {
    let mut c = Canvas { px: vec![0u8; W * H * 4] };
    let (Ok(barlow), Ok(bungee)) = (FontRef::try_from_slice(BARLOW), FontRef::try_from_slice(BUNGEE)) else {
        return Image::new(Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 }, TextureDimension::D2, c.px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    };
    let (wf, hf) = (W as f32, H as f32);
    let chalk = [246, 238, 214];
    if let Some(k) = kicker {
        let k = k.to_uppercase();
        c.text(&bungee, &k, fit(&bungee, &k, 17.0, wf * 0.9), wf / 2.0, hf * 0.095, [231, 205, 153], true);
    }
    let t = title.to_uppercase();
    c.text(&bungee, &t, fit(&bungee, &t, 50.0, wf * 0.9), wf / 2.0, hf * 0.22, chalk, true);
    if let Some(s) = sub {
        c.text(&barlow, s, fit(&barlow, s, 23.0, wf * 0.92), wf / 2.0, hf * 0.315, chalk, true);
    }
    for (i, (cell, label)) in cells(notes.len()).iter().zip(notes).enumerate() {
        let on = picked == Some(i);
        let (x, y0, w, h) = (cell[0] * wf, cell[1] * hf, cell[2] * wf, cell[3] * hf);
        let drop = ((grain(i as u32 * 9 + 4) * 3.0).floor() - 1.0) * 3.0;
        let y = y0 + if on { -10.0 } else { drop };
        let tint = 0.94 + 0.08 * grain(i as u32 * 3 + 7);
        // its shadow on the board
        let s = if on { 9.0 } else { 5.0 };
        c.rect(x + s, y + s, w, h, [8, 4, 2], if on { 0.5 } else { 0.4 });
        let fill = if on { [255, 247, 214] } else { [(224.0 * tint) as u8, (209.0 * tint) as u8, (171.0 * tint) as u8] };
        c.framed(x, y, w, h, fill, if on { [250, 204, 89] } else { [92, 64, 33] }, if on { 5.0 } else { 3.5 });
        // the pin
        c.framed(x + w / 2.0 - 8.0, y + 11.0, 16.0, 16.0, [220, 56, 41], [102, 18, 13], 3.0);
        let room = w - 28.0;
        let size = 23.0;
        let lines = wrap(&barlow, label, size, room);
        let top = y + 30.0 + (h - 30.0 - lines.len() as f32 * 25.0) / 2.0;
        for (j, l) in lines.iter().enumerate() {
            c.text(&barlow, l, fit(&barlow, l, size, room), x + w / 2.0, top + 19.0 + j as f32 * 25.0, [43, 26, 13], false);
        }
    }
    Image::new(Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 }, TextureDimension::D2, c.px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_sit_inside_the_board() {
        for n in 1..=9 {
            for [x, y, w, h] in cells(n) {
                assert!(x >= 0.0 && x + w <= 1.0 && y >= 0.35 && y + h <= 0.97, "{n} notes: {x} {y} {w} {h}");
            }
        }
    }

    #[test]
    fn a_board_paints() {
        let img = board_image(Some("From here"), "The Posted Board", Some("Errands"), &["Herb needs a hatchet".into(), "Soup night".into()], Some(1));
        assert!(img.data.as_ref().is_some_and(|d| d.chunks(4).any(|p| p[3] > 0)));
    }
}
