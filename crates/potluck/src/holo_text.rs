//! The pictures for floating world titles, in four styles.
//!
//! Three are holograms (lettering on nothing, which the renderer adds
//! scanlines, a glitch and a moving beam to), and one is graffiti: sprayed,
//! leaning letters on a mossy stone slab, with a small stone plaque for the
//! second line made as a picture of its own so only it is drawn again when the
//! line changes. Every picture is made from the text alone (the graffiti's
//! colors, bounce and lean from a hash of the name), so the same words always
//! give the same bytes. Pictures are drawn with nearest filtering, so the pixel
//! styles are made in whole pixels.

use std::sync::OnceLock;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

use crate::holo::{Rgb, TitleStyle, LINE2_LEN, NAME_LEN};

static BUNGEE: &[u8] = include_bytes!("../../../assets/fonts/Bungee-Regular.ttf");
static BARLOW: &[u8] = include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf");

fn bungee() -> Option<&'static FontRef<'static>> {
    static F: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    F.get_or_init(|| FontRef::try_from_slice(BUNGEE).ok()).as_ref()
}

fn barlow() -> Option<&'static FontRef<'static>> {
    static F: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    F.get_or_init(|| FontRef::try_from_slice(BARLOW).ok()).as_ref()
}

/// A picture: straight (not premultiplied) RGBA8 in sRGB, rows from the top.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TitleImage {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// The holograms' picture size.
pub const HOLO_SIZE: (u32, u32) = (512, 160);
/// The slab's picture size (made in half-size pixels and doubled).
pub const SLAB_SIZE: (u32, u32) = (512, 192);
/// The plaque's picture size.
pub const PLAQUE_SIZE: (u32, u32) = (256, 64);
/// How wide the plaque is, as a share of the slab's width.
pub const PLAQUE_WIDTH: f32 = 0.75;
/// How much of the slab picture's height is below its stone (vines only),
/// so the plaque can tuck up under the stone.
pub const SLAB_FOOT: f32 = 16.0 / 96.0;

/// Height over width of the main picture for a style, so a quad can be sized.
pub fn aspect(style: TitleStyle) -> f32 {
    let (w, h) = if style == TitleStyle::Graffiti { SLAB_SIZE } else { HOLO_SIZE };
    h as f32 / w as f32
}

/// Height over width of the plaque's picture.
pub fn plaque_aspect() -> f32 {
    PLAQUE_SIZE.1 as f32 / PLAQUE_SIZE.0 as f32
}

/// The main picture. Holograms are the name and (when there is one) the
/// second line, small, on nothing, tinted by `tint`. Graffiti is the name
/// alone on the slab; its second line goes in `plaque_image`.
pub fn title_image(style: TitleStyle, text: &str, line2: &str, tint: Rgb) -> TitleImage {
    let name = clean(text, NAME_LEN);
    let sub = clean(line2, LINE2_LEN);
    let tint = lift(tint);
    match style {
        TitleStyle::Rift => rift(&name, &sub, tint),
        TitleStyle::Glyph => glyph(&name, &sub, tint),
        TitleStyle::Voxel => voxel(&name, &sub, tint),
        TitleStyle::Graffiti => slab(&name),
    }
}

/// The graffiti's small stone plaque, lettered in chalk white pixels.
pub fn plaque_image(line2: &str) -> TitleImage {
    plaque(&clean(line2, LINE2_LEN))
}

// ---------------------------------------------------------------------------
// Small helpers.

/// Capitals, single spaces, no control characters, at most `max` letters.
fn clean(s: &str, max: usize) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    for c in s.chars().flat_map(|c| c.to_uppercase()) {
        let c = if c.is_whitespace() { ' ' } else { c };
        if c.is_control() || (c == ' ' && (out.last() == Some(&' ') || out.is_empty())) {
            continue;
        }
        out.push(c);
    }
    while out.last() == Some(&' ') {
        out.pop();
    }
    out.truncate(max);
    out
}

/// A tint too dark to see is lifted to something a hologram can use.
fn lift(t: Rgb) -> [f32; 3] {
    let m = t.iter().copied().max().unwrap_or(0);
    if m == 0 {
        return [0.62, 0.86, 1.0];
    }
    let k = if m < 150 { 150.0 / m as f32 } else { 1.0 };
    [0, 1, 2].map(|i| (t[i] as f32 * k / 255.0).min(1.0))
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn hex(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let (s, l) = (s / 100.0, l / 100.0);
    let h = h.rem_euclid(360.0);
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}

/// The same small random numbers every time (mulberry32).
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f32) / 4294967296.0
    }
}

fn hash_of(s: &[char]) -> u32 {
    let mut h: u32 = 2166136261;
    for c in s {
        h ^= *c as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

/// A picture being painted: premultiplied floats, 0 to 1.
struct Canvas {
    w: usize,
    h: usize,
    d: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, d: vec![[0.0; 4]; w * h] }
    }

    fn over(&mut self, i: usize, c: [f32; 3], a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.d[i];
        let k = 1.0 - a;
        p[0] = c[0] * a + p[0] * k;
        p[1] = c[1] * a + p[1] * k;
        p[2] = c[2] * a + p[2] * k;
        p[3] = a + p[3] * k;
    }

    fn px(&mut self, x: i32, y: i32, c: [f32; 3], a: f32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.over(y as usize * self.w + x as usize, c, a);
        }
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: [f32; 3], a: f32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.px(xx, yy, c, a);
            }
        }
    }

    /// A mask painted in a color (which may depend on the place).
    fn paint(&mut self, mask: &[f32], k: f32, f: impl Fn(usize, usize) -> [f32; 3]) {
        for y in 0..self.h {
            for x in 0..self.w {
                let a = mask[y * self.w + x] * k;
                if a > 0.004 {
                    self.over(y * self.w + x, f(x, y), a);
                }
            }
        }
    }

    /// A blurred mask as a glow.
    fn glow(&mut self, mask: &[f32], radius: usize, k: f32, c: [f32; 3]) {
        let b = blur(mask, self.w, self.h, radius);
        self.paint(&b, k, |_, _| c);
    }

    /// Straight RGBA8, each pixel repeated `scale` times each way.
    fn finish(&self, scale: usize) -> TitleImage {
        let (ow, oh) = (self.w * scale, self.h * scale);
        let mut rgba = vec![0u8; ow * oh * 4];
        for y in 0..self.h {
            for x in 0..self.w {
                let p = self.d[y * self.w + x];
                if p[3] <= 0.002 {
                    continue;
                }
                let q = [0, 1, 2].map(|i| ((p[i] / p[3]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                let px = [q[0], q[1], q[2], (p[3].min(1.0) * 255.0 + 0.5) as u8];
                for sy in 0..scale {
                    for sx in 0..scale {
                        let o = ((y * scale + sy) * ow + x * scale + sx) * 4;
                        rgba[o..o + 4].copy_from_slice(&px);
                    }
                }
            }
        }
        TitleImage { w: ow as u32, h: oh as u32, rgba }
    }
}

/// A soft blur: three box blurs each way.
fn blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let r = (r * 3 / 5).max(1);
    let mut a = src.to_vec();
    let mut b = vec![0.0; a.len()];
    let mut sum = vec![0.0f32; w.max(h) + 1];
    let norm = 1.0 / (2 * r + 1) as f32;
    for _ in 0..3 {
        for y in 0..h {
            for x in 0..w {
                sum[x + 1] = sum[x] + a[y * w + x];
            }
            for x in 0..w {
                let (lo, hi) = (x.saturating_sub(r), (x + r + 1).min(w));
                b[y * w + x] = (sum[hi] - sum[lo]) * norm;
            }
        }
        for x in 0..w {
            for y in 0..h {
                sum[y + 1] = sum[y] + b[y * w + x];
            }
            for y in 0..h {
                let (lo, hi) = (y.saturating_sub(r), (y + r + 1).min(h));
                a[y * w + x] = (sum[hi] - sum[lo]) * norm;
            }
        }
    }
    a
}

fn mask_rect(m: &mut [f32], w: usize, h: usize, x: i32, y: i32, rw: i32, rh: i32) {
    for yy in y.max(0)..(y + rh).min(h as i32) {
        for xx in x.max(0)..(x + rw).min(w as i32) {
            m[yy as usize * w + xx as usize] = 1.0;
        }
    }
}

/// A triangle pointing right (or left), `size` high.
fn mask_tri(m: &mut [f32], w: usize, h: usize, x: i32, cy: i32, size: i32, right: bool) {
    for i in 0..size {
        let span = (size / 2) * (size - i) / size;
        let col = if right { x + i } else { x + size - 1 - i };
        mask_rect(m, w, h, col, cy - span, 1, span * 2 + 1);
    }
}

// ---------------------------------------------------------------------------
// Vector lettering (ab_glyph) into masks.

/// The letters the font has (and spaces).
fn known(font: &FontRef<'static>, text: &[char]) -> Vec<char> {
    text.iter().copied().filter(|&c| c == ' ' || font.glyph_id(c).0 != 0).collect()
}

fn line_width(font: &FontRef<'static>, text: &[char], size: f32, track: f32) -> f32 {
    let sc = font.as_scaled(PxScale::from(size));
    let n = text.len() as f32;
    text.iter().map(|&c| sc.h_advance(font.glyph_id(c))).sum::<f32>() + track * (n - 1.0).max(0.0)
}

fn cap_height(font: &FontRef<'static>, size: f32) -> f32 {
    font.outline_glyph(font.glyph_id('H').with_scale_and_position(PxScale::from(size), point(0.0, 0.0)))
        .map(|o| o.px_bounds().height())
        .unwrap_or(size * 0.7)
}

/// The size (down to half of `size_max`) and then the squeeze across that make
/// the line fit `max_w`.
fn fit(font: &FontRef<'static>, text: &[char], size_max: f32, track: f32, max_w: f32) -> (f32, f32) {
    let w = line_width(font, text, size_max, track * size_max / 24.0);
    if w <= max_w || w <= 0.0 {
        return (size_max, 1.0);
    }
    let k = max_w / w;
    if k >= 0.5 {
        (size_max * k, 1.0)
    } else {
        (size_max * 0.5, k / 0.5)
    }
}

/// Draws a line in the middle at `cx` with its capitals centered on `cy`.
/// Returns (left, right) of what was drawn.
#[allow(clippy::too_many_arguments)]
fn draw_line(mask: &mut [f32], w: usize, h: usize, font: &FontRef<'static>, text: &[char], size_max: f32, track: f32, max_w: f32, cx: f32, cy: f32) -> (f32, f32) {
    if text.is_empty() {
        return (cx, cx);
    }
    let (size, sq) = fit(font, text, size_max, track, max_w);
    let track = track * size / 24.0;
    let scale = PxScale { x: size * sq, y: size };
    let sc = font.as_scaled(scale);
    let total = text.iter().map(|&c| sc.h_advance(font.glyph_id(c))).sum::<f32>() + track * sq * (text.len() as f32 - 1.0);
    let base = cy + cap_height(font, size) / 2.0;
    let mut x = cx - total / 2.0;
    let left = x;
    for &c in text {
        let id = font.glyph_id(c);
        if let Some(o) = font.outline_glyph(id.with_scale_and_position(scale, point(x, base))) {
            let b = o.px_bounds();
            o.draw(|gx, gy, cov| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let i = py as usize * w + px as usize;
                    mask[i] = mask[i].max(cov.clamp(0.0, 1.0));
                }
            });
        }
        x += sc.h_advance(id) + track * sq;
    }
    (left, x - track * sq)
}

// ---------------------------------------------------------------------------
// The holograms.

const NAME_Y: f32 = 62.0;
const SUB_Y: f32 = 133.0;

fn rift(name: &[char], sub: &[char], tint: [f32; 3]) -> TitleImage {
    let (w, h) = (HOLO_SIZE.0 as usize, HOLO_SIZE.1 as usize);
    let mut cv = Canvas::new(w, h);
    let (Some(bungee), Some(barlow)) = (bungee(), barlow()) else { return cv.finish(1) };
    let (name, sub) = (known(bungee, name), known(barlow, sub));
    let has_sub = !sub.is_empty();
    let cy = if has_sub { NAME_Y } else { h as f32 / 2.0 };
    let light = mix(tint, [1.0; 3], 0.45);
    let white = [1.0, 1.0, 1.0];

    let mut m = vec![0.0; w * h];
    draw_line(&mut m, w, h, bungee, &name, 84.0, 1.5, 452.0, w as f32 / 2.0, cy);
    cv.glow(&m, 22, 1.5, tint);
    cv.glow(&m, 8, 1.1, tint);
    cv.glow(&m, 3, 1.0, light);
    // The letters: white hot in the middle, tinted toward their feet.
    let top = cy - 36.0;
    cv.paint(&m, 1.0, |_, y| mix(white, light, (0.1 + (y as f32 - top) / 100.0).clamp(0.0, 0.5)));
    // A bright edge line along the tops.
    let mut rim = vec![0.0; w * h];
    for y in 1..h {
        for x in 0..w {
            let d = m[y * w + x] - m[(y - 1) * w + x];
            if d > 0.0 {
                rim[y * w + x] = d;
            }
        }
    }
    cv.paint(&rim, 0.8, |_, _| white);

    if has_sub {
        let mut line = vec![0.0; w * h];
        mask_rect(&mut line, w, h, 118, 106, 276, 2);
        for i in 0..14 {
            // The rule thins out toward its ends.
            let f = 1.0 - i as f32 / 14.0;
            for dy in 0..2 {
                line[(106 + dy) * w + 118 + i] *= f;
                line[(106 + dy) * w + 393 - i] *= f;
            }
        }
        cv.glow(&line, 5, 1.2, tint);
        cv.paint(&line, 0.95, |_, _| light);

        let mut s = vec![0.0; w * h];
        draw_line(&mut s, w, h, barlow, &sub, 25.0, 2.6, 450.0, w as f32 / 2.0, SUB_Y);
        cv.glow(&s, 5, 0.9, tint);
        cv.paint(&s, 1.0, |_, _| mix(light, white, 0.4));
    }
    cv.finish(1)
}

fn glyph(name: &[char], sub: &[char], tint: [f32; 3]) -> TitleImage {
    let (w, h) = (HOLO_SIZE.0 as usize, HOLO_SIZE.1 as usize);
    let mut cv = Canvas::new(w, h);
    let Some(barlow) = barlow() else { return cv.finish(1) };
    let (name, sub) = (known(barlow, name), known(barlow, sub));
    let has_sub = !sub.is_empty();
    let (top, bottom) = (14, if has_sub { 116 } else { 146 });
    let cy = (top + bottom) as f32 / 2.0 + 1.0;
    let light = mix(tint, [1.0; 3], 0.5);
    let white = [1.0, 1.0, 1.0];

    // The HUD: corner brackets, a rule and ticks.
    let mut hud = vec![0.0; w * h];
    let (l, r, arm, t) = (20, 492, 26, 3);
    for (x, y, dx, dy) in [(l, top, 1, 1), (r, top, -1, 1), (l, bottom, 1, -1), (r, bottom, -1, -1)] {
        let (hx, vy) = (if dx > 0 { x } else { x - arm }, if dy > 0 { y } else { y - arm });
        mask_rect(&mut hud, w, h, hx, if dy > 0 { y } else { y - t + 1 }, arm + 1, t);
        mask_rect(&mut hud, w, h, if dx > 0 { x } else { x - t + 1 }, vy, t, arm + 1);
    }
    mask_rect(&mut hud, w, h, 64, bottom - 1, 384, 2);
    for i in 0..9 {
        let x = 64 + i * 48;
        mask_rect(&mut hud, w, h, x, bottom - 6, 2, 5);
    }
    mask_rect(&mut hud, w, h, 236, top - 1, 40, 2);
    mask_rect(&mut hud, w, h, 248, top + 4, 16, 2);
    cv.glow(&hud, 7, 1.2, tint);
    cv.paint(&hud, 0.95, |_, _| mix(tint, white, 0.2));

    if !name.is_empty() {
        let mut m = vec![0.0; w * h];
        draw_line(&mut m, w, h, barlow, &name, 82.0, 6.0, 400.0, w as f32 / 2.0, cy);
        cv.glow(&m, 18, 1.2, tint);
        cv.glow(&m, 6, 1.0, tint);
        cv.paint(&m, 1.0, |_, y| mix(white, light, ((y as f32 - cy) / 90.0 + 0.2).clamp(0.0, 0.45)));
    }

    if has_sub {
        let mut s = vec![0.0; w * h];
        let (a, b) = draw_line(&mut s, w, h, barlow, &sub, 24.0, 3.0, 400.0, w as f32 / 2.0, SUB_Y);
        let ty = SUB_Y as i32;
        mask_tri(&mut s, w, h, a as i32 - 22, ty, 12, true);
        mask_tri(&mut s, w, h, b as i32 + 10, ty, 12, false);
        cv.glow(&s, 5, 0.9, tint);
        cv.paint(&s, 1.0, |_, _| light);
    }
    cv.finish(1)
}

// ---------------------------------------------------------------------------
// A 5 by 7 pixel font (capitals, digits and a little punctuation).

/// Rows from the top, the top bit of five the left.
fn bits(c: char) -> Option<[u8; 7]> {
    let c = match c {
        'À'..='Å' => 'A',
        'Ç' => 'C',
        'È'..='Ë' => 'E',
        'Ì'..='Ï' => 'I',
        'Ñ' => 'N',
        'Ò'..='Ö' | 'Ø' => 'O',
        'Ù'..='Ü' => 'U',
        'Ý' => 'Y',
        'ß' => 'S',
        c => c.to_ascii_uppercase(),
    };
    Some(match c {
        ' ' => [0; 7],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        ',' => [0, 0, 0, 0, 0b01100, 0b00100, 0b01000],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        ';' => [0, 0b01100, 0b01100, 0, 0b01100, 0b00100, 0b01000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
        '\'' => [0b00100, 0b00100, 0b01000, 0, 0, 0, 0],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        '/' => [0b00001, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b10000],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        _ => return None,
    })
}

/// The letters the pixel font has.
fn pixel_known(text: &[char]) -> Vec<char> {
    text.iter().copied().filter(|&c| bits(c).is_some()).collect()
}

/// Lit pixels of a line, as (column, row) from its top left, and its width.
fn pixel_line(text: &[char]) -> (Vec<(i32, i32)>, i32) {
    let mut out = Vec::new();
    for (i, &c) in text.iter().enumerate() {
        if let Some(rows) = bits(c) {
            for (y, row) in rows.iter().enumerate() {
                for x in 0..5 {
                    if row >> (4 - x) & 1 == 1 {
                        out.push((i as i32 * 6 + x, y as i32));
                    }
                }
            }
        }
    }
    (out, (text.len() as i32 * 6 - 1).max(0))
}

/// The biggest pixel size (up to `most`) a line fits `max_w` at.
fn pixel_size(len: usize, most: i32, max_w: i32) -> i32 {
    let cells = (len as i32 * 6 - 1).max(1);
    (1..=most).rev().find(|p| cells * p <= max_w).unwrap_or(1)
}

fn voxel(name: &[char], sub: &[char], tint: [f32; 3]) -> TitleImage {
    let (w, h) = (HOLO_SIZE.0 as usize, HOLO_SIZE.1 as usize);
    let mut cv = Canvas::new(w, h);
    let (name, sub) = (pixel_known(name), pixel_known(sub));
    let has_sub = !sub.is_empty();
    let cy = if has_sub { NAME_Y } else { h as f32 / 2.0 };
    let light = mix(tint, [1.0; 3], 0.55);

    // (lit pixels, size, left, top, what the blocks are made of)
    let mut lines = Vec::new();
    if !name.is_empty() {
        let (px, cells) = pixel_line(&name);
        let p = pixel_size(name.len(), 8, 468);
        lines.push((px, p, (w as i32 - cells * p) / 2, (cy as i32 - 7 * p / 2).max(4), tint, true));
    }
    if has_sub {
        let (px, cells) = pixel_line(&sub);
        let p = pixel_size(sub.len(), 2, 468);
        lines.push((px, p, (w as i32 - cells * p) / 2, SUB_Y as i32 - 7 * p / 2, light, false));
    }
    // A glow under the blocks first.
    let mut m = vec![0.0; w * h];
    for (px, p, x0, y0, _, _) in &lines {
        for &(cx, cy) in px {
            mask_rect(&mut m, w, h, x0 + cx * p, y0 + cy * p, *p, *p);
        }
    }
    cv.glow(&m, 14, 0.9, tint);
    cv.glow(&m, 5, 0.5, tint);

    for (px, p, x0, y0, color, big) in &lines {
        let t = if *big { (*p / 2).max(2) } else { 1 };
        for &(cx, cy) in px {
            for dy in 0..*p {
                for dx in 0..*p {
                    let (x, y) = (x0 + cx * p + dx, y0 + cy * p + dy);
                    let (lx, ly) = (x - x0, y - y0);
                    let (tx, ty) = (lx / t, ly / t);
                    // Each block has its own small difference, a lit top left
                    // and a shaded bottom right, like a cube.
                    let hv = ((tx * 7 + ty * 13 + cx * 3) as u32).wrapping_mul(2654435761) >> 28;
                    let mut c = mix(*color, [1.0; 3], 0.05 + hv as f32 * 0.008);
                    c = mix(c, [1.0; 3], (0.22 - ly as f32 / (7 * p) as f32 * 0.3).max(0.0));
                    let (ix, iy) = (lx % t, ly % t);
                    if t >= 3 {
                        if ix == 1 || iy == 1 {
                            if ix <= 1 && iy <= 1 {
                                c = mix(c, [1.0; 3], 0.3);
                            }
                        } else if ix == t - 1 || iy == t - 1 {
                            c = mix(c, [0.0; 3], 0.22);
                        }
                    }
                    // The block grid, cut right through.
                    let cut = *big && (ix == 0 || iy == 0);
                    cv.px(x, y, c, if cut { 0.4 } else { 1.0 });
                }
            }
        }
    }
    cv.finish(1)
}

// ---------------------------------------------------------------------------
// Graffiti.

/// A coverage picture with a place (pixels, from its own corner).
struct Layer {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    d: Vec<f32>,
}

impl Layer {
    fn get(&self, x: i32, y: i32) -> f32 {
        let (x, y) = (x - self.x0, y - self.y0);
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            0.0
        } else {
            self.d[y as usize * self.w + x as usize]
        }
    }

    fn bilinear(&self, fx: f32, fy: f32) -> f32 {
        let (u, v) = (fx - 0.5, fy - 0.5);
        let (ix, iy) = (u.floor(), v.floor());
        let (ax, ay) = (u - ix, v - iy);
        let (ix, iy) = (ix as i32, iy as i32);
        let top = self.get(ix, iy) * (1.0 - ax) + self.get(ix + 1, iy) * ax;
        let bot = self.get(ix, iy + 1) * (1.0 - ax) + self.get(ix + 1, iy + 1) * ax;
        top * (1.0 - ay) + bot * ay
    }
}

/// One letter drawn `up` times too big, its middle and baseline at the origin.
fn glyph_layer(font: &FontRef<'static>, c: char, size: f32, sq: f32, up: f32) -> Option<(Layer, f32)> {
    let scale = PxScale { x: size * sq * up, y: size * up };
    let id = font.glyph_id(c);
    let adv = font.as_scaled(scale).h_advance(id) / up;
    let o = font.outline_glyph(id.with_scale_and_position(scale, point(-adv * up / 2.0, 0.0)))?;
    let b = o.px_bounds();
    let (w, h) = (b.width().ceil() as usize + 1, b.height().ceil() as usize + 1);
    let mut d = vec![0.0; w * h];
    o.draw(|gx, gy, cov| {
        let (x, y) = (gx as usize, gy as usize);
        if x < w && y < h {
            d[y * w + x] = cov.clamp(0.0, 1.0);
        }
    });
    Some((Layer { x0: b.min.x as i32, y0: b.min.y as i32, w, h, d }, adv))
}

/// A letter turned and leaned, put at (cx, cy) in the picture.
fn place(l: &Layer, up: f32, cx: f32, cy: f32, rot: f32, shear: f32) -> Layer {
    let (s, c) = rot.sin_cos();
    let fwd = |x: f32, y: f32| {
        let (x, y) = (x + shear * y, y);
        (cx + x * c - y * s, cy + x * s + y * c)
    };
    let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for (x, y) in [(l.x0, l.y0), (l.x0 + l.w as i32, l.y0), (l.x0, l.y0 + l.h as i32), (l.x0 + l.w as i32, l.y0 + l.h as i32)] {
        let (px, py) = fwd(x as f32 / up, y as f32 / up);
        lo = (lo.0.min(px), lo.1.min(py));
        hi = (hi.0.max(px), hi.1.max(py));
    }
    let (x0, y0) = (lo.0.floor() as i32, lo.1.floor() as i32);
    let (w, h) = ((hi.0.ceil() as i32 - x0 + 1).max(1) as usize, (hi.1.ceil() as i32 - y0 + 1).max(1) as usize);
    let mut d = vec![0.0; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (qx, qy) = ((x0 + x as i32) as f32 + ox - cx, (y0 + y as i32) as f32 + oy - cy);
                let (rx, ry) = (qx * c + qy * s, -qx * s + qy * c);
                let (px, py) = (rx - shear * ry, ry);
                sum += l.bilinear(px * up, py * up);
            }
            d[y * w + x] = sum / 4.0;
        }
    }
    Layer { x0, y0, w, h, d }
}

/// A letter grown by `r` pixels all round.
fn grow(l: &Layer, r: f32) -> Layer {
    let n = r.ceil() as i32;
    let mut offs = Vec::new();
    for dy in -n..=n {
        for dx in -n..=n {
            if ((dx * dx + dy * dy) as f32) <= r * r + 0.25 {
                offs.push((dx, dy));
            }
        }
    }
    let (w, h) = (l.w + 2 * n as usize, l.h + 2 * n as usize);
    let mut d = vec![0.0; w * h];
    let (x0, y0) = (l.x0 - n, l.y0 - n);
    for y in 0..h {
        for x in 0..w {
            let mut best = 0.0f32;
            for &(dx, dy) in &offs {
                best = best.max(l.get(x0 + x as i32 + dx, y0 + y as i32 + dy));
            }
            d[y * w + x] = best;
        }
    }
    Layer { x0, y0, w, h, d }
}

fn blit(cv: &mut Canvas, l: &Layer, dx: i32, dy: i32, c: [f32; 3], k: f32) {
    for y in 0..l.h {
        for x in 0..l.w {
            let a = l.d[y * l.w + x] * k;
            if a > 0.01 {
                cv.px(l.x0 + x as i32 + dx, l.y0 + y as i32 + dy, c, a);
            }
        }
    }
}

const SLAB_LW: usize = 256;
const SLAB_LH: usize = 96;
const VINES: [u32; 4] = [0x3f9d3a, 0x5cc44a, 0x2c7a30, 0x8be05a];

/// The mossy stone slab with the name sprayed on it, in pixels of two.
fn slab(name: &[char]) -> TitleImage {
    let (w, h) = (SLAB_LW, SLAB_LH);
    let mut cv = Canvas::new(w, h);
    let mut rng = Rng(hash_of(name));
    let (l, c, ht, hb) = (14i32, 242i32, 12i32, 80i32);
    let stone = |rng: &mut Rng, mossy: bool, lift: f32| {
        let v = rng.next();
        if mossy {
            hsl(98.0 + v * 20.0, 32.0, 24.0 + v * 9.0 + lift)
        } else {
            hsl(265.0, 8.0, 36.0 + v * 10.0 + lift)
        }
    };

    // The stone: dark mortar, then bricks.
    let mortar = hex(0x2b2630);
    cv.rect(l - 2, ht + 2, c - l + 4, hb - ht - 4, mortar, 1.0);
    cv.rect(l, ht, c - l, hb - ht, mortar, 1.0);
    let mut row = 0;
    let mut y = ht + 2;
    while y < hb - 2 {
        let mut x = l + 2 + (row % 2) * 6;
        while x < c - 6 {
            let edge = x < l + 18 || x > c - 30 || y < ht + 10 || y > hb - 14;
            let mossy = edge && rng.next() < 0.5;
            let col = stone(&mut rng, mossy, 0.0);
            cv.rect(x, y, 12, 6, col, 1.0);
            let up = stone(&mut rng, mossy, 8.0);
            cv.rect(x, y, 12, 1, up, 1.0);
            let dark = mix(col, [0.0; 3], 0.25);
            cv.rect(x, y + 5, 12, 1, dark, 1.0);
            x += 14;
        }
        y += 8;
        row += 1;
    }
    // A worn rim on the slab.
    let rim = hsl(265.0, 8.0, 54.0);
    cv.rect(l, ht, c - l, 1, rim, 0.8);
    cv.rect(l, ht, 1, hb - ht, rim, 0.5);
    cv.rect(l, hb - 1, c - l, 1, [0.0; 3], 0.5);
    cv.rect(c - 1, ht, 1, hb - ht, [0.0; 3], 0.4);
    for _ in 0..10 {
        let (x, y) = (l + 6 + (rng.next() * (c - l - 12) as f32) as i32, ht + 4 + (rng.next() * (hb - ht - 8) as f32) as i32);
        for i in 0..4 {
            cv.px(x + i, y + (i % 2), [0.0; 3], 0.35);
        }
    }

    // The letters.
    let letters: Vec<char> = bungee().map(|f| known(f, name)).unwrap_or_default();
    let mut ink = vec![0.0f32; w * h];
    if let (Some(font), false) = (bungee(), letters.is_empty()) {
        let mid = (ht + hb) as f32 / 2.0;
        let max_w = (c - l - 34) as f32;
        let (size, sq) = fit(font, &letters, 54.0, 0.0, max_w);
        let sc = font.as_scaled(PxScale { x: size * sq, y: size });
        let advs: Vec<f32> = letters.iter().map(|&ch| sc.h_advance(font.glyph_id(ch)) + 1.0).collect();
        let total: f32 = advs.iter().sum();
        let cap = cap_height(font, size);
        let base0 = mid + cap / 2.0;
        let hue0 = (hash_of(name) % 360) as f32;
        let step = 360.0 / (letters.len().max(5)) as f32;
        let mut pen = (w as f32 - total) / 2.0;
        struct Item {
            fill: Layer,
            hue: f32,
            x: f32,
            y: f32,
            ch: char,
        }
        let mut items = Vec::new();
        for (i, &ch) in letters.iter().enumerate() {
            let (x, y) = (pen + advs[i] / 2.0, base0 + (rng.next() - 0.5) * 6.0);
            let rot = (rng.next() - 0.5) * 0.18;
            let hue = hue0 + i as f32 * step * 0.85;
            pen += advs[i];
            if let Some((g, _)) = glyph_layer(font, ch, size, sq, 2.0) {
                items.push(Item { fill: place(&g, 2.0, x, y, rot, -0.14), hue, x, y, ch });
            }
        }
        let dark = hex(0x150f1c);
        let chalk = hex(0xfaf3e6);
        let (r_shadow, r_chalk, r_dark) = (4.5, 3.5, 2.0);
        let grown: Vec<[Layer; 3]> = items.iter().map(|it| [grow(&it.fill, r_shadow), grow(&it.fill, r_chalk), grow(&it.fill, r_dark)]).collect();
        for g in &grown {
            blit(&mut cv, &g[0], 2, 2, dark, 1.0);
        }
        for g in &grown {
            blit(&mut cv, &g[1], 0, 0, chalk, 1.0);
        }
        for g in &grown {
            blit(&mut cv, &g[2], 0, 0, dark, 1.0);
        }
        for it in &items {
            let col = hsl(it.hue, 95.0, 55.0);
            blit(&mut cv, &it.fill, 0, 0, col, 1.0);
            // Facets: a lit top left edge and a shaded bottom right one.
            let f = &it.fill;
            let mut lit = Layer { x0: f.x0, y0: f.y0, w: f.w, h: f.h, d: vec![0.0; f.w * f.h] };
            let mut shade = Layer { x0: f.x0, y0: f.y0, w: f.w, h: f.h, d: vec![0.0; f.w * f.h] };
            for y in 0..f.h {
                for x in 0..f.w {
                    let a = f.d[y * f.w + x];
                    if a < 0.5 {
                        continue;
                    }
                    let (ax, ay) = (f.x0 + x as i32, f.y0 + y as i32);
                    if f.get(ax - 2, ay - 2) < 0.3 {
                        lit.d[y * f.w + x] = a;
                    } else if f.get(ax + 2, ay + 2) < 0.3 {
                        shade.d[y * f.w + x] = a;
                    } else if f.get(ax + 3, ay) < 0.3 && f.get(ax - 3, ay - 3) < 0.5 {
                        shade.d[y * f.w + x] = a * 0.5;
                    }
                }
            }
            blit(&mut cv, &lit, 0, 0, [1.0; 3], 0.4);
            blit(&mut cv, &shade, 0, 0, [0.0; 3], 0.3);
            for (i, v) in f.d.iter().enumerate() {
                let (x, y) = (f.x0 + (i % f.w) as i32, f.y0 + (i / f.w) as i32);
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    let k = &mut ink[y as usize * w + x as usize];
                    *k = k.max(*v);
                }
            }
        }
        // A shine along the tops, a shaded belly and a few cracks, only on paint.
        let at = |cv: &mut Canvas, x: i32, y: i32, c: [f32; 3], a: f32| {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                let k = ink[y as usize * w + x as usize];
                if k > 0.0 {
                    cv.px(x, y, c, a * k);
                }
            }
        };
        for it in &items {
            let half = advs[0].max(size * 0.5) / 2.0 + 2.0;
            let _ = it.ch;
            for x in (it.x - half) as i32..(it.x + half) as i32 {
                for dy in 0..2 {
                    at(&mut cv, x, (base0 - size * 0.78) as i32 + dy, [1.0; 3], 0.5);
                }
                for dy in 0..(size * 0.3) as i32 {
                    at(&mut cv, x, (base0 - size * 0.25) as i32 + dy, [0.0; 3], 0.18);
                }
            }
            for _ in 0..3 {
                let px = it.x - half + rng.next() * half * 2.0;
                for d in 0..10 {
                    at(&mut cv, (px + d as f32) as i32, (it.y - size * 0.7) as i32 + d * 2, [0.0; 3], 0.22);
                    at(&mut cv, (px + d as f32) as i32, (it.y - size * 0.7) as i32 + d * 2 + 1, [0.0; 3], 0.22);
                }
            }
        }
    }

    // Vines and leaves over the edges.
    let green = VINES.map(hex);
    for _ in 0..90 {
        let top = rng.next() < 0.5;
        // Thicker toward the corners.
        let t = rng.next();
        let fx = if rng.next() < 0.6 { t * t * 0.5 } else { 1.0 - t * t * 0.5 };
        let x = l + (fx * (c - l) as f32) as i32;
        let y = if top { ht - 2 } else { hb - 3 };
        let (rw, rh) = (3 + (rng.next() * 5.0) as i32, 3 + (rng.next() * 2.0) as i32);
        let col = green[(rng.next() * 4.0) as usize % 4];
        cv.rect(x, y, rw, rh, col, 1.0);
        cv.rect(x, y, rw, 1, green[3], 1.0);
    }
    for a in 0..10 {
        let x = l + 4 + (rng.next() * (c - l - 10) as f32) as i32;
        let len = if x > 48 && x < 208 { 4 } else { 6 + (rng.next() * 12.0) as i32 };
        for p in 0..len {
            cv.rect(x + (p >> 2) % 2, hb - 3 + p, 3, 2, green[(p + a) as usize % 3], 1.0);
            if p % 5 == 3 {
                cv.rect(x + 3, hb - 3 + p, 3, 2, green[3], 1.0);
            }
        }
    }
    for a in 0..6 {
        let x = l + 6 + (rng.next() * (c - l - 20) as f32) as i32;
        for k in 0..3 {
            cv.rect(x + k * 3 - 1, ht - 7 + (k % 2) * 2, 4, 5, green[(k + a) as usize % 4], 1.0);
            cv.rect(x + k * 3 - 1, ht - 7 + (k % 2) * 2, 4, 1, green[3], 1.0);
        }
    }
    // Lanterns.
    for lx in [6, c] {
        let y = ht + 16;
        for (gy, gx) in [(y + 12, lx + 4)] {
            for yy in -14i32..=14 {
                for xx in -14i32..=14 {
                    let d = ((xx * xx + yy * yy) as f32).sqrt();
                    if d < 14.0 {
                        cv.px(gx + xx, gy + yy, hex(0xffb02e), 0.16 * (1.0 - d / 14.0));
                    }
                }
            }
        }
        cv.rect(lx + 3, y, 2, 6, hex(0x2b2630), 1.0);
        cv.rect(lx, y + 6, 8, 2, hex(0x3a3238), 1.0);
        cv.rect(lx + 1, y + 8, 6, 11, hex(0xffb02e), 1.0);
        cv.rect(lx + 2, y + 9, 4, 9, hex(0xffe27a), 1.0);
        cv.rect(lx, y + 19, 8, 2, hex(0x3a3238), 1.0);
    }
    cv.finish(2)
}

// ---------------------------------------------------------------------------
// The plaque.

/// A plaque's words as one or two lines: split at a dash, or, when one line
/// would be small, at the space nearest the middle.
fn plaque_lines(text: &[char]) -> Vec<Vec<char>> {
    if text.is_empty() {
        return Vec::new();
    }
    let dash = text.windows(3).position(|w| w[0] == ' ' && w[1] == '-' && w[2] == ' ');
    if let Some(i) = dash {
        return vec![text[..i].to_vec(), text[i + 3..].to_vec()];
    }
    if pixel_size(text.len(), 3, 240) < 3 {
        let mid = text.len() / 2;
        let space = (0..text.len()).filter(|&i| text[i] == ' ').min_by_key(|&i| i.abs_diff(mid));
        if let Some(i) = space {
            return vec![text[..i].to_vec(), text[i + 1..].to_vec()];
        }
    }
    vec![text.to_vec()]
}

fn plaque(text: &[char]) -> TitleImage {
    let (w, h) = (PLAQUE_SIZE.0 as usize, PLAQUE_SIZE.1 as usize);
    let mut cv = Canvas::new(w, h);
    let text = pixel_known(text);
    let mut rng = Rng(hash_of(&text) ^ 0x9e3779b9);
    let (x0, y0, x1, y1) = (2i32, 1i32, 254i32, 63i32);
    let notch = |x: i32, y: i32| (x < x0 + 2 && y < y0 + 2 - (x - x0)) || (x > x1 - 3 && y < y0 + 2 - (x1 - 1 - x)) || (x < x0 + 2 && y > y1 - 3 + (x - x0)) || (x > x1 - 3 && y > y1 - 3 + (x1 - 1 - x));
    for y in y0..y1 {
        for x in x0..x1 {
            if notch(x, y) && (x - x0).min(x1 - 1 - x) + (y - y0).min(y1 - 1 - y) < 2 {
                continue;
            }
            let border = x < x0 + 3 || x >= x1 - 3 || y < y0 + 3 || y >= y1 - 3;
            let c = if border {
                hex(0x2b2630)
            } else {
                let v = (((x / 2) * 31 + (y / 2) * 17) as u32).wrapping_mul(2654435761) >> 29;
                let mut l = 38.0 + v as f32 * 1.6;
                if y == y0 + 3 {
                    l += 9.0;
                }
                if y == y1 - 4 {
                    l -= 8.0;
                }
                hsl(265.0, 8.0, l)
            };
            cv.px(x, y, c, 1.0);
        }
    }
    // Moss at the corners and a few cracks.
    for _ in 0..34 {
        let left = rng.next() < 0.5;
        let x = if left { x0 + 3 + (rng.next() * 18.0) as i32 } else { x1 - 22 + (rng.next() * 18.0) as i32 };
        let top = rng.next() < 0.5;
        let y = if top { y0 + 3 + (rng.next() * 5.0) as i32 } else { y1 - 8 + (rng.next() * 5.0) as i32 };
        cv.rect(x, y, 2, 2, hex(VINES[(rng.next() * 4.0) as usize % 4]), 0.9);
    }
    for _ in 0..3 {
        let x = x0 + 20 + (rng.next() * 200.0) as i32;
        let y = y0 + 6 + (rng.next() * 36.0) as i32;
        for i in 0..5 {
            cv.px(x + i, y + i / 2, [0.0; 3], 0.3);
        }
    }
    // The chalk writing, as big as it goes: "Survival - 3 playing" makes two
    // lines, so it can be read from across a plaza.
    let lines = plaque_lines(&text);
    let p = lines.iter().map(|l| pixel_size(l.len(), 3, 240)).min().unwrap_or(1);
    let gap = p + 1;
    let tall = lines.len() as i32 * 7 * p + (lines.len() as i32 - 1) * gap;
    let sh = (p / 2).max(1);
    for (i, line) in lines.iter().enumerate() {
        let (px, cells) = pixel_line(line);
        let (tx, ty) = ((w as i32 - cells * p) / 2, (y0 + y1 - tall) / 2 + i as i32 * (7 * p + gap));
        for &(cx, cy) in &px {
            cv.rect(tx + cx * p + sh, ty + cy * p + sh, p, p, hex(0x150f1c), 0.9);
        }
        for &(cx, cy) in &px {
            let v = ((cx * 5 + cy * 3) as u32).wrapping_mul(2654435761) >> 30;
            cv.rect(tx + cx * p, ty + cy * p, p, p, mix(hex(0xfffaee), [0.86, 0.84, 0.8], v as f32 * 0.06), 1.0);
        }
    }
    cv.finish(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINT: Rgb = [90, 200, 255];

    fn opaque_share(i: &TitleImage) -> f32 {
        i.rgba.chunks(4).filter(|p| p[3] > 48).count() as f32 / (i.w * i.h) as f32
    }

    #[test]
    fn a_plaques_words_break_into_two_big_lines() {
        let lines = |t: &str| plaque_lines(&clean(t, LINE2_LEN)).iter().map(|l| l.iter().collect::<String>()).collect::<Vec<_>>();
        assert_eq!(lines("Survival - 12 playing"), ["SURVIVAL", "12 PLAYING"]);
        assert_eq!(lines("Play now"), ["PLAY NOW"]);
        assert_eq!(lines("Come build something with us"), ["COME BUILD", "SOMETHING WITH US"]);
        assert!(lines("").is_empty());
    }

    #[test]
    fn the_same_words_give_the_same_bytes_and_other_words_differ() {
        for s in TitleStyle::ALL {
            let a = title_image(s, "The Wilds", "Hard - 3 playing", TINT);
            assert_eq!(a, title_image(s, "The Wilds", "Hard - 3 playing", TINT));
            assert_ne!(a, title_image(s, "Meadow", "Hard - 3 playing", TINT));
        }
        assert_eq!(plaque_image("Hard"), plaque_image("Hard"));
        assert_ne!(plaque_image("Hard"), plaque_image("Easy"));
    }

    #[test]
    fn the_plaque_is_drawn_apart_from_the_slab() {
        let a = title_image(TitleStyle::Graffiti, "Meadow", "one", TINT);
        let b = title_image(TitleStyle::Graffiti, "Meadow", "two words", [1, 2, 3]);
        assert_eq!(a, b);
        assert_ne!(plaque_image("one"), plaque_image("two words"));
    }

    #[test]
    fn sizes_match_the_constants() {
        for s in TitleStyle::ALL {
            let i = title_image(s, "Creative", "Creative - 5 playing", TINT);
            let (w, h) = if s == TitleStyle::Graffiti { SLAB_SIZE } else { HOLO_SIZE };
            assert_eq!((i.w, i.h), (w, h));
            assert_eq!(i.rgba.len(), (w * h * 4) as usize);
            assert!((aspect(s) - h as f32 / w as f32).abs() < 1e-6);
        }
        let p = plaque_image("x");
        assert_eq!((p.w, p.h), PLAQUE_SIZE);
        assert_eq!(p.rgba.len(), (p.w * p.h * 4) as usize);
        assert!((plaque_aspect() - 0.25).abs() < 1e-6);
        assert!(PLAQUE_WIDTH > 0.0 && PLAQUE_WIDTH < 1.0);
        assert!(aspect(TitleStyle::Graffiti) > aspect(TitleStyle::Rift));
    }

    #[test]
    fn odd_input_does_not_panic() {
        let long = "W".repeat(300);
        let weird = ["", " ", "\u{0}\n\t", "ÄÖ漢", "😀😀", long.as_str(), "a  b\u{7f}c", "ß"];
        for s in TitleStyle::ALL {
            for a in weird {
                for b in weird {
                    let i = title_image(s, a, b, [0, 0, 0]);
                    assert_eq!(i.rgba.len(), (i.w * i.h * 4) as usize);
                }
            }
        }
        for a in weird {
            plaque_image(a);
        }
    }

    #[test]
    fn graffiti_is_painted_and_holograms_are_mostly_clear() {
        let slab = title_image(TitleStyle::Graffiti, "", "", TINT);
        assert!(opaque_share(&slab) > 0.4, "an empty slab is still a slab");
        assert!(opaque_share(&title_image(TitleStyle::Graffiti, "Meadow", "", TINT)) > 0.4);
        assert!(opaque_share(&plaque_image("")) > 0.5);
        for s in [TitleStyle::Rift, TitleStyle::Glyph, TitleStyle::Voxel] {
            let i = title_image(s, "Meadow", "Survival - 12 playing", TINT);
            let share = opaque_share(&i);
            assert!(share > 0.01 && share < 0.5, "{s:?} covers {share}");
            assert!(opaque_share(&title_image(s, "", "", TINT)) < 0.12);
        }
    }
}
