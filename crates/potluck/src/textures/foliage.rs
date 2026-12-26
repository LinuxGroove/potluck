//! Mock-ups of new grass and leaves, picked by `POTLUCK_FOLIAGE` (`a`, `b`,
//! `c`, or `fix` for today's look with its lighting put right).

use super::{hex, ramp, seed_of, shade, Canvas, Rng, Tex, Vec2, ART};
use crate::mesh::foliage::{style, Style};
use crate::noise::tnoise;

const SOFT: &[u32] = &[0x3f7a38, 0x4c893c, 0x5a9842, 0x6ba84a, 0x82ba58, 0x9fcb6e];
const BOLD: &[u32] = &[0x2b6638, 0x387a3a, 0x4d923e, 0x72ad47, 0xa3c95a];
const WILD: &[u32] = &[0x2b4d22, 0x3b632b, 0x4f7b34, 0x699341, 0x8bac55, 0xb4c574];

fn cell(px: usize, v: usize) -> f32 {
    (v / px * px) as f32 + px as f32 * 0.5
}

/// One blade from the bottom edge, `px` texels to a drawn pixel.
#[allow(clippy::too_many_arguments)]
fn blade(cv: &mut Canvas, px: usize, x0: f32, tall: f32, lean: f32, w: f32, pal: &[u32], tone: f32, root: f32) {
    for y in 0..ART {
        let up = 64.0 - cell(px, y);
        if up > tall {
            continue;
        }
        let t = up / tall;
        let mid = x0 + lean * t * t;
        let half = w * 0.5 * (1.0 - t.powf(1.8)).max(0.0) + 0.35;
        for x in 0..ART {
            let d = cell(px, x) - mid;
            if d.abs() <= half.max(px as f32 * 0.5) {
                let side = if d < 0.0 { 0.05 } else { -0.05 };
                let c = ramp(pal, root + (1.0 - root) * t.powf(0.8) * tone + side);
                cv.rgba[y * ART + x] = [c[0], c[1], c[2], 255.0];
                cv.height[y * ART + x] = 0.5;
            }
        }
    }
}

fn turf(name: &str, px: usize, n: usize, tall: (f32, f32), w: (f32, f32), lean: f32, pal: &[u32], root: f32, seeds: usize) -> Tex {
    let mut r = Rng::new(seed_of(name));
    let mut cv = Canvas::new();
    for i in 0..n {
        // the tallest stand in the middle, so a tuft is a dome and not a strip
        let u = (i as f32 + 0.5 + (r.next() - 0.5) * 0.8) / n as f32 * 2.0 - 1.0;
        let u = if i % 2 == 0 { u } else { -u };
        let h = (tall.0 + (tall.1 - tall.0) * r.next()) * (1.0 - 0.5 * u * u);
        let l = lean * (u * 0.8 + (r.next() - 0.5) * 0.7) * h / 40.0;
        let x0 = 32.0 + u * 23.0;
        blade(&mut cv, px, x0, h, l, w.0 + (w.1 - w.0) * r.next(), pal, 0.7 + 0.35 * r.next(), root);
        if i < seeds {
            for k in 0..8 {
                let c = ramp(&[0xa58a4a, 0xcdb878, 0xe6d9a4], r.next());
                cv.dot(x0 + l + (k % 2) as f32 * 1.6 - 0.8, 64.0 - h + k as f32 * 1.3, 1.1, c, 1.0);
            }
        }
    }
    cv.tex(0.25)
}

/// A bunch of leaves with an open outline: big ones that can each be made
/// out, the dark ones behind and the light ones in front.
#[allow(clippy::too_many_arguments)]
fn bunch(name: &str, px: usize, n: usize, len: (f32, f32), fat: f32, pal: &[u32], full: bool, round: f32) -> Tex {
    let mut r = Rng::new(seed_of(name));
    let mut cv = Canvas::new();
    for i in 0..n {
        let back = i as f32 / n as f32;
        let p = if full {
            Vec2::new(r.next() * 64.0, r.next() * 64.0)
        } else {
            let a = r.next() * std::f32::consts::TAU;
            let rad = 25.0 * r.next().sqrt() * (0.86 + 0.14 * (a * 3.0 + round).sin());
            Vec2::new(32.0 + a.cos() * rad, 32.0 + a.sin() * rad)
        };
        let l = len.0 + (len.1 - len.0) * r.next();
        // leaves lie outward from the middle of the bunch and droop
        let out = if full { Vec2::from_angle(r.next() * 6.283) } else { ((p - Vec2::splat(32.0)) + Vec2::new(r.next() - 0.5, r.next() * 0.7) * 22.0).normalize_or_zero() };
        let across = Vec2::new(-out.y, out.x);
        let tone = (0.05 + 0.75 * back + 0.2 * r.next() + if full { 0.0 } else { (32.0 - p.y) / 200.0 }).clamp(0.0, 0.95);
        let (lo, hi) = ((p - Vec2::splat(l)).max(Vec2::ZERO), (p + Vec2::splat(l)).min(Vec2::splat(63.0)));
        let wrap = |v: i32| v.rem_euclid(ART as i32) as usize;
        let (x0, x1, y0, y1) = if full {
            ((p.x - l) as i32, (p.x + l) as i32, (p.y - l) as i32, (p.y + l) as i32)
        } else {
            (lo.x as i32, hi.x as i32, lo.y as i32, hi.y as i32)
        };
        for y in y0..=y1 {
            for x in x0..=x1 {
                let snap = |v: i32| (v.div_euclid(px as i32) * px as i32) as f32 + px as f32 * 0.5;
                let q = Vec2::new(snap(x), snap(y)) - p;
                let (u, v) = (q.dot(out) / (l * 0.5), q.dot(across) / (l * 0.5 * fat));
                if u.abs() > 1.0 {
                    continue;
                }
                // widest a third along, running to a point
                let edge = if u < -0.3 { (1.0 - ((u + 0.3) / 0.7).powi(2)).max(0.0).sqrt() } else { (1.0 - ((u + 0.3) / 1.3).powf(1.7)).max(0.0) };
                if v.abs() > edge {
                    continue;
                }
                let mut t = tone + if v < 0.0 { 0.07 } else { -0.05 };
                if v.abs() > edge - 0.28 && v > 0.0 {
                    t -= 0.14;
                }
                let c = ramp(pal, t);
                let i = wrap(y) * ART + wrap(x);
                cv.rgba[i] = [c[0], c[1], c[2], 255.0];
                cv.height[i] = back;
            }
        }
    }
    cv.tex(if full { 1.0 } else { 0.4 })
}

/// Ground that's quiet, so the grass on it is what you see.
fn ground(px: usize, pal: &[u32], mid: f32, swing: f32, flecks: usize) -> Tex {
    let s = seed_of("quiet") as i32;
    let mut r = Rng::new(7);
    let mut cv = Canvas::new();
    for y in 0..ART {
        for x in 0..ART {
            let (fx, fy) = (cell(px, x), cell(px, y));
            let v = 0.6 * tnoise(fx, fy, 4, s) + 0.4 * tnoise(fx, fy, 10, s + 1);
            let c = ramp(pal, mid + swing * (v - 0.5));
            cv.rgba[y * ART + x] = [c[0], c[1], c[2], 255.0];
            cv.height[y * ART + x] = v;
        }
    }
    for _ in 0..flecks {
        let (x, y) = ((r.next() * 62.0) as usize / px * px, (r.next() * 58.0) as usize / px * px);
        let c = ramp(pal, mid + swing * 0.9);
        for k in 0..px * 3 {
            for j in 0..px {
                let i = (y + k).min(63) * ART + (x + j).min(63);
                cv.rgba[i] = [c[0], c[1], c[2], 255.0];
            }
        }
    }
    cv.tex(0.6)
}

fn mixed(pal: &[u32], warm: f32) -> Vec<u32> {
    pal.iter()
        .map(|&c| {
            let c = shade(hex(c), 1.0);
            let g = |v: f32| v.clamp(0.0, 255.0) as u32;
            (g(c[0] * (1.0 + 0.16 * warm)) << 16) | (g(c[1]) << 8) | g(c[2] * (1.0 - 0.2 * warm))
        })
        .collect()
}

/// Puts a mock-up's pictures in place of today's, and adds its own.
pub fn restyle(t: &mut Vec<(&'static str, Tex)>) {
    let s = style();
    let leaf = |cols: [u32; 5]| cols;
    let (oak, birch, pine) = match s {
        Style::Now | Style::Fix => return,
        Style::Soft => (leaf([0x2f6a34, 0x3f8238, 0x57993f, 0x76b24b, 0x9ccb63]), leaf([0x5d8a34, 0x7aa53f, 0x99bf4e, 0xb8d563, 0xd4e584]), leaf([0x1f4d3a, 0x2b6246, 0x3a7852, 0x528f5f, 0x72a873])),
        Style::Bold => (leaf([0x1d5236, 0x2c7038, 0x4a933a, 0x7db63f, 0xb2d44e]), leaf([0x4f7f2c, 0x74a034, 0x9fc03f, 0xc8d94f, 0xe8ec78]), leaf([0x143f3a, 0x1f5847, 0x2f7353, 0x4a8f5a, 0x74ad62])),
        Style::Wild => (leaf([0x23401c, 0x355724, 0x4b702d, 0x678a39, 0x8ba64e]), leaf([0x46642a, 0x5f8033, 0x7f9b41, 0xa0b656, 0xbfcd78]), leaf([0x1a3626, 0x264a32, 0x35603e, 0x4a774b, 0x688f5d])),
    };
    let turfs = match s {
        Style::Soft => SOFT,
        Style::Bold => BOLD,
        _ => WILD,
    };
    // the grass hanging over a block's side takes the new greens
    for (name, tex) in t.iter_mut().filter(|(n, _)| matches!(*n, "grass_side" | "grass_lip")) {
        for c in tex.rgba.iter_mut().filter(|c| c[1] > c[0] * 1.08 && c[1] > c[2]) {
            let lit = ((c[1] - 70.0) / 130.0).clamp(0.0, 1.0);
            let n = ramp(turfs, if *name == "grass_side" { 0.05 } else { 0.0 } + lit * 0.5);
            *c = [n[0], n[1], n[2], c[3]];
        }
    }
    // ferns keep their fronds and take the shade's cooler green
    let ferns: &[u32] = match s {
        Style::Soft => &[0x2c6236, 0x3d7a40, 0x55944a, 0x74ae58],
        Style::Bold => &[0x1f5a3a, 0x327240, 0x4f9247, 0x7fb552],
        _ => &[0x264620, 0x37602c, 0x507b38, 0x719648],
    };
    for (_, tex) in t.iter_mut().filter(|(n, _)| *n == "fern") {
        for c in tex.rgba.iter_mut() {
            let lit = ((c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1 - 40.0) / 130.0).clamp(0.0, 1.0);
            let n = ramp(ferns, lit);
            *c = [n[0], n[1], n[2], c[3]];
        }
    }
    let mut put = |name: &'static str, tex: Tex| match t.iter_mut().find(|(n, _)| *n == name) {
        Some(slot) => slot.1 = tex,
        None => t.push((name, tex)),
    };
    // (texels a pixel, leaves in a bunch, leaves on a face, length, width to length)
    let (px, n, face, len, fat) = match s {
        Style::Soft => (1, 80, 150, (12.0, 18.0), 0.62),
        Style::Bold => (2, 46, 80, (17.0, 23.0), 0.66),
        _ => (1, 120, 300, (8.0, 13.0), 0.42),
    };
    for (bunched, faced, pal) in [
        (["bunch_oak_0", "bunch_oak_1", "bunch_oak_2"], "leaves", &oak),
        (["bunch_birch_0", "bunch_birch_1", "bunch_birch_2"], "birch_leaves", &birch),
        (["bunch_pine_0", "bunch_pine_1", "bunch_pine_2"], "pine", &pine),
    ] {
        let needles = faced == "pine";
        let (n, len, fat) = if needles { (n * 2, (len.0 * 1.1, len.1 * 1.2), 0.2) } else { (n, len, fat) };
        for (k, name) in bunched.into_iter().enumerate() {
            put(name, bunch(name, px, n, len, fat, pal, false, k as f32 * 2.0));
        }
        put(faced, bunch(faced, px, face, len, fat, pal, true, 0.0));
    }
    put("bush", bunch("bush", px, n, len, fat, &oak, false, 1.0));
    match s {
        Style::Soft => {
            put("grass_top", ground(1, SOFT, 0.3, 0.35, 0));
            put("turf_0", turf("turf_0", 1, 13, (22.0, 44.0), (4.0, 6.0), 14.0, SOFT, 0.25, 0));
            put("turf_1", turf("turf_1", 1, 15, (26.0, 50.0), (3.5, 5.5), 18.0, SOFT, 0.25, 0));
            put("turf_2", turf("turf_2", 1, 11, (34.0, 60.0), (3.5, 5.0), 20.0, SOFT, 0.25, 0));
        }
        Style::Bold => {
            put("grass_top", ground(4, BOLD, 0.44, 0.16, 0));
            put("turf_0", turf("turf_0", 4, 6, (22.0, 40.0), (8.0, 11.0), 16.0, BOLD, 0.35, 0));
            put("turf_1", turf("turf_1", 4, 7, (26.0, 50.0), (7.0, 10.0), 20.0, BOLD, 0.35, 0));
            put("turf_2", turf("turf_2", 4, 7, (34.0, 60.0), (7.0, 10.0), 22.0, BOLD, 0.35, 0));
        }
        _ => {
            let dry = mixed(WILD, 1.0);
            put("grass_top", ground(1, WILD, 0.32, 0.5, 0));
            put("turf_0", turf("turf_0", 1, 30, (18.0, 46.0), (1.8, 3.0), 24.0, WILD, 0.12, 0));
            put("turf_1", turf("turf_1", 1, 26, (24.0, 56.0), (1.8, 2.8), 30.0, WILD, 0.12, 0));
            put("turf_2", turf("turf_2", 1, 18, (36.0, 58.0), (1.4, 2.2), 26.0, &dry, 0.2, 8));
        }
    }
}
