//! The game's last blocks' pictures (`blocks::building`): concrete and
//! terracotta in the sixteen colors of `DYES`, banners in them, iron bars,
//! a ladder, and every wood's fence and fence gate. Ladders, gates and
//! banners are made of boxes in the woods' own tiles, so their pictures
//! here are mostly their icons.

use super::*;

const IRON: &[u32] = &[0x16171a, 0x23252a, 0x33363c, 0x464a51, 0x5d6168, 0x777b82, 0x92969c];
/// The terracotta every color is fired over.
const CLAY: u32 = 0x9c5b44;

/// Nothing: a texel no box shows (but the icon does).
fn clear() -> Px {
    Px { pal: 0, t: 0.0, h: 0.0, rough: 1.0, alpha: 0.0 }
}

/// Whether `(x, y)` is inside the box `x0..x1` by `y0..y1`, in pixels.
fn inside(x: f32, y: f32, x0: i32, x1: i32, y0: i32, y1: i32) -> bool {
    let (x, y) = (x as i32, y as i32);
    x >= x0 && x < x1 && y >= y0 && y < y1
}

/// A color part of the way to another, `t` from 0 (all `a`) to 1.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xff) as f32;
    let one = |s: u32| ((ch(a, s) * (1.0 - t) + ch(b, s) * t).round() as u32) << s;
    one(16) | one(8) | one(0)
}

/// Concrete: smooth and matte, faintly mottled, with the odd pit.
fn concrete(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let m = fbm(x, y, 3, 3, s);
        let fine = vn(x, y, 32, 32, s ^ 4);
        let pit = hash(x as i32, y as i32, s ^ 9);
        let t = 0.55 + 0.12 * (m - 0.5) + 0.06 * (fine - 0.5) + if pit < 0.012 { -0.14 } else if pit > 0.994 { 0.08 } else { 0.0 };
        px(0, t, 0.5 + 0.08 * m, 0.88)
    });
    a.finish(0.6, 0.2)
}

/// Terracotta fired in a color: the clay's warmth under it, faint bands
/// from the kiln and a few specks.
fn fired(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let m = fbm(x, y, 4, 3, s);
        let band = (y / 64.0 * std::f32::consts::TAU * 3.0 + 1.5 * fbm(x, y, 2, 2, s ^ 3)).sin();
        let speck = hash(x as i32, y as i32, s ^ 2);
        let t = 0.55 + 0.18 * (m - 0.5) + 0.04 * band + if speck < 0.02 { -0.15 } else if speck > 0.99 { 0.1 } else { 0.0 };
        px(0, t, 0.5 + 0.2 * m, 0.92)
    });
    a.finish(1.2, 0.35)
}

/// A banner on its pole: cloth in its color with a hemmed edge, a band
/// across and a round sun in the middle, hung from a crossbar. The cloth
/// fills the part its box shows (columns 8 to 56, rows 8 to 56).
fn banner(name: &str, pal: &'static [u32], light: bool) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal, PLANK]);
    // the sun and band are paler on dark cloth, darker on pale
    let mark = if light { 0.15 } else { 0.92 };
    a.fill(|x, y, _| {
        if inside(x, y, 8, 56, 8, 56) {
            let (xi, yi) = (x as i32, y as i32);
            let weave = 0.05 * (((xi + yi) % 2) as f32 - 0.5) + 0.08 * (fbm(x, y, 4, 2, s) - 0.5);
            // the cloth hangs in soft folds
            let fold = 0.08 * ((x - 8.0) / 48.0 * std::f32::consts::TAU * 2.0).sin();
            let hem = !inside(x, y, 11, 53, 11, 53);
            let sun = ((x - 31.5).powi(2) + (y - 34.5).powi(2)).sqrt();
            let t = if hem {
                0.3 + weave
            } else if sun < 7.0 || (inside(x, y, 11, 53, 18, 21) && sun > 9.0) {
                mark + weave * 0.5
            } else {
                0.58 + fold + weave
            };
            return px(0, t, if hem { 0.7 } else { 0.5 + fold }, 0.95);
        }
        if inside(x, y, 4, 60, 4, 8) || inside(x, y, 28, 36, 0, 64) {
            let grain = 0.1 * (fbm(x, y * 0.2, 4, 2, s ^ 5) - 0.5);
            return px(1, 0.5 + grain, 0.6, 0.7);
        }
        clear()
    });
    a.finish(1.0, 0.3)
}

/// Iron bars: upright bars with a band across the top and bottom, the rest
/// see-through. One bar falls in the middle, where a lone post stands.
fn iron_bars(name: &str) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[IRON]);
    a.fill(|x, y, _| {
        let xi = x as i32;
        let bar = (xi + 2).rem_euclid(16) < 4;
        let band = inside(x, y, 0, 64, 2, 5) || inside(x, y, 0, 64, 59, 62);
        if !(bar || band) {
            return clear();
        }
        // round bars: lit on the left, a little rust here and there
        let across = ((xi + 2).rem_euclid(16)) as f32 / 3.0;
        let t = if band { 0.55 } else { 0.75 - 0.5 * across } + 0.08 * (vn(x, y, 8, 16, s) - 0.5);
        Px { pal: 0, t, h: if band { 0.7 } else { 0.9 - 0.3 * across }, rough: 0.45, alpha: 1.0 }
    });
    a.finish(1.5, 0.4)
}

/// A wooden ladder: two rails and four rungs.
fn ladder(name: &str) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[PLANK]);
    a.fill(|x, y, _| {
        let rail = inside(x, y, 8, 16, 0, 64) || inside(x, y, 48, 56, 0, 64);
        let rung = [6, 22, 38, 54].iter().any(|&r| inside(x, y, 16, 48, r, r + 4));
        if !(rail || rung) {
            return clear();
        }
        let grain = 0.1 * (fbm(if rail { x * 0.3 } else { x }, if rail { y } else { y * 0.3 }, 4, 2, s) - 0.5);
        let edge = if rail { (x as i32 % 8 == 0) as i32 as f32 * 0.12 } else { 0.0 };
        px(0, 0.52 + grain + edge, 0.7, 0.7)
    });
    a.finish(1.5, 0.5)
}

/// A fence gate, for its icon: two posts and the rails and middle board
/// between them.
fn gate(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let post = inside(x, y, 0, 8, 8, 56) || inside(x, y, 56, 64, 8, 56);
        let rail = inside(x, y, 8, 56, 12, 24) || inside(x, y, 8, 56, 36, 48);
        let board = inside(x, y, 26, 38, 24, 36);
        if !(post || rail || board) {
            return clear();
        }
        let (along, over) = if rail { (x, y) } else { (y, x) };
        let grain = 0.1 * ((over * 1.3 + 2.0 * fbm(x, y, 4, 2, s)).sin()) + 0.06 * (vn(along, over, 16, 4, s ^ 3) - 0.5);
        let shade = if post { -0.05 } else { 0.05 };
        px(0, 0.5 + shade + grain, 0.7, 0.72)
    });
    a.finish(2.0, 0.6)
}

/// Leather, for an item frame's back.
const LEATHER: &[u32] = &[0x2e1a10, 0x3d2416, 0x4f301d, 0x623d25, 0x774c2f, 0x8c5c3a];
/// A flower pot's fired clay.
const POT: &[u32] = &[0x4a2416, 0x5f2f1d, 0x763c25, 0x8c4a2e, 0xa35a39, 0xb86c47, 0xcb8058];

/// Plank grain along x, for the pictures of wooden things.
fn grain(x: f32, y: f32, s: u32) -> f32 {
    0.1 * ((y * 1.7 + 2.0 * fbm(x, y, 4, 2, s)).sin()) + 0.05 * (vn(x * 0.25, y, 16, 8, s ^ 3) - 0.5)
}

/// A sign, for its icon: a board on a post.
fn sign_icon(name: &str) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[PLANK]);
    a.fill(|x, y, _| {
        let board = inside(x, y, 4, 60, 10, 40);
        let post = inside(x, y, 28, 36, 40, 62);
        if !(board || post) {
            return clear();
        }
        let edge = board && !inside(x, y, 6, 58, 12, 38);
        let t = 0.52 + grain(if post { y } else { x }, if post { x } else { y }, s) + if edge { -0.12 } else { 0.0 } + if post { -0.08 } else { 0.0 };
        px(0, t, if edge { 0.6 } else { 0.7 }, 0.75)
    });
    a.finish(1.5, 0.5)
}

/// A flower pot, for its icon: a clay pot with earth showing at its rim.
fn pot_icon(name: &str) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[POT, DIRT]);
    a.fill(|x, y, _| {
        let (xi, yi) = (x as i32, y as i32);
        if !(yi >= 22 && yi < 62) {
            return clear();
        }
        // narrower toward its foot, with a rim round the top
        let half = if yi < 30 { 22 } else { 20 - (yi - 30) / 8 };
        if (xi - 32).abs() >= half {
            return clear();
        }
        if yi < 26 && (xi - 32).abs() < half - 3 {
            return px(1, 0.4 + 0.2 * (hash(xi, yi, s) - 0.5), 0.4, 0.95);
        }
        let rim = yi < 30;
        let round = 1.0 - ((xi - 32) as f32 / half as f32).powi(2);
        let t = 0.35 + 0.35 * round + 0.06 * (fbm(x, y, 4, 2, s) - 0.5) + if rim { 0.08 } else { 0.0 };
        px(0, t, if rim { 0.8 } else { 0.5 + 0.2 * round }, 0.85)
    });
    a.finish(1.2, 0.4)
}

/// An item frame: wood round a leather back, the whole tile (the block's
/// board shows its middle, and its thin edges the margin).
fn frame_picture(name: &str) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[PLANK, LEATHER]);
    a.fill(|x, y, _| {
        if inside(x, y, 16, 48, 16, 48) {
            let t = 0.5 + 0.1 * (fbm(x, y, 6, 3, s) - 0.5) + 0.04 * (hash(x as i32, y as i32, s ^ 5) - 0.5);
            return px(1, t, 0.4, 0.8);
        }
        let across = inside(x, y, 0, 64, 8, 16) || inside(x, y, 0, 64, 48, 56) || y < 8.0 || y >= 56.0;
        let (along, over) = if across { (x, y) } else { (y, x) };
        // a darker line where the frame meets the back
        let inner = inside(x, y, 14, 50, 14, 50);
        let t = 0.55 + grain(along, over, s) + if inner { -0.15 } else { 0.0 };
        px(0, t, if inner { 0.5 } else { 0.75 }, 0.7)
    });
    a.finish(1.5, 0.5)
}

/// A shelf, for its icon: a board on two brackets.
fn shelf_icon(name: &str) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[PLANK]);
    a.fill(|x, y, _| {
        let board = inside(x, y, 2, 62, 22, 30);
        let bracket = inside(x, y, 8, 16, 30, 50) || inside(x, y, 48, 56, 30, 50);
        if !(board || bracket) {
            return clear();
        }
        let t = 0.52 + grain(if board { x } else { y }, if board { y } else { x }, s) + if bracket { -0.08 } else { 0.0 } + if board && y < 24.0 { 0.1 } else { 0.0 };
        px(0, t, 0.7, 0.72)
    });
    a.finish(1.5, 0.5)
}

pub(super) fn tiles() -> Vec<(&'static str, Tex)> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut v = vec![
        ("iron_bars", iron_bars("iron_bars")),
        ("ladder", ladder("ladder")),
        ("sign", sign_icon("sign")),
        ("flower_pot", pot_icon("flower_pot")),
        ("item_frame", frame_picture("item_frame")),
        ("shelf", shelf_icon("shelf")),
    ];
    for (color, base) in DYES {
        let concrete_name = leak(format!("concrete_{color}"));
        v.push((concrete_name, concrete(concrete_name, variety::shades(base, 6, 0.18))));
        let fired_name = leak(format!("terracotta_{color}"));
        v.push((fired_name, fired(fired_name, variety::shades(mix(base, CLAY, 0.45), 6, 0.3))));
        let banner_name = leak(format!("banner_{color}"));
        let light = matches!(color, "white" | "light_gray" | "yellow" | "pink" | "lime" | "light_blue");
        v.push((banner_name, banner(banner_name, variety::shades(base, 6, 0.4), light)));
    }
    for (i, (key, pal)) in variety::WOODS.iter().enumerate() {
        // oak's fence is the first one
        if i > 0 {
            let fence_name = leak(format!("fence_{key}"));
            v.push((fence_name, props::fence_in(fence_name, pal)));
        }
        let gate_name = leak(format!("gate_{key}"));
        v.push((gate_name, gate(gate_name, pal)));
    }
    v
}
