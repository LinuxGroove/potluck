//! The grass and the leaves of every tree: storybook grass, a few broad
//! blades to a clump drawn in big pixels, and wild leaves, loose bunches of
//! little ones that `mesh::foliage` crosses inside each leaf block.

use super::{hex, ramp, seed_of, Canvas, Rng, Tex, Vec2, ART};
use super::{BIRCH_GOLD, BLOSSOM, BLOSSOM_WHITE, BROWN, GOLD, ORANGE, RED, SNOW};
use crate::noise::tnoise;

/// The grass, from its roots to the tips.
const BLADE: &[u32] = &[0x2b5535, 0x386439, 0x4b773d, 0x638a44, 0x7ea053];
const FERN: &[u32] = &[0x1f5a3a, 0x327240, 0x4f9247, 0x7fb552];
/// Each wood's own green. The palest is a leaf's lit edge, kept close to the
/// rest: paler tips went to blotches of gold over a whole forest.
const OAK: &[u32] = &[0x24482a, 0x33602f, 0x477a36, 0x5e8f40, 0x7da552];
const BIRCH: &[u32] = &[0x46642a, 0x5f8033, 0x7a9740, 0x98af53, 0xb3c470];
const PINE: &[u32] = &[0x1a3626, 0x264a32, 0x35603e, 0x4a774b, 0x688f5d];
const WILLOW: &[u32] = &[0x3a5626, 0x506f2e, 0x698939, 0x84a148, 0x9fb85e];
const PALM: &[u32] = &[0x264c24, 0x34632a, 0x477c33, 0x5f9440, 0x7cab52];
const REDWOOD: &[u32] = &[0x132c25, 0x1b3d30, 0x26503c, 0x376549, 0x4f7c5a];
const MAHOGANY: &[u32] = &[0x17361d, 0x214a25, 0x2f612e, 0x427a39, 0x5b9148];
const CYPRESS: &[u32] = &[0x30482a, 0x415f31, 0x567839, 0x6e9046, 0x89a65a];
const COPPER: &[u32] = super::dusk_plants::COPPER;
const AMBER: &[u32] = super::dusk_plants::AMBER;

/// How a kind of leaf is drawn: its colors by share, how many leaves to a
/// bunch, how long they are, how wide to their length, and how much snow
/// lies on them.
struct Leaves {
    tile: &'static str,
    bunches: [&'static str; 2],
    pals: &'static [(&'static [u32], f32)],
    n: usize,
    len: (f32, f32),
    fat: f32,
    /// How many twigs the bunch hangs on, with needles down both their sides
    /// (none: loose leaves).
    twigs: usize,
    snow: f32,
}

type Kind = (usize, (f32, f32), f32, usize);

/// The sizes the woods share: an oak's leaf, a birch's smaller one, needles
/// and the long, thin leaves of willows.
const BROAD: Kind = (120, (8.0, 13.0), 0.42, 0);
const SMALL: Kind = (150, (6.5, 10.5), 0.46, 0);
const NEEDLES: Kind = (240, (9.0, 15.5), 0.2, 13);
const LONG: Kind = (150, (13.0, 20.0), 0.2, 0);

const fn of(tile: &'static str, bunches: [&'static str; 2], pals: &'static [(&'static [u32], f32)], shape: Kind, snow: f32) -> Leaves {
    Leaves { tile, bunches, pals, n: shape.0, len: shape.1, fat: shape.2, twigs: shape.3, snow }
}

/// Every leaf there is: each wood's own, then the seasons' (`mesh::leaf_tile`
/// picks them): turned in autumn, an oak's brown through winter, and snow
/// lying on the tops.
const LEAVES: &[Leaves] = &[
    of("leaves", ["leaves_0", "leaves_1"], &[(OAK, 1.0)], BROAD, 0.0),
    of("birch_leaves", ["birch_leaves_0", "birch_leaves_1"], &[(BIRCH, 1.0)], SMALL, 0.0),
    of("pine", ["pine_0", "pine_1"], &[(PINE, 1.0)], NEEDLES, 0.0),
    of("maple_leaves", ["maple_leaves_0", "maple_leaves_1"], &[(RED, 0.5), (ORANGE, 0.38), (GOLD, 0.12)], (100, (9.0, 14.0), 0.56, 0), 0.0),
    of("willow_leaves", ["willow_leaves_0", "willow_leaves_1"], &[(WILLOW, 1.0)], LONG, 0.0),
    of("palm_fronds", ["palm_fronds_0", "palm_fronds_1"], &[(PALM, 1.0)], (90, (20.0, 30.0), 0.15, 0), 0.0),
    of("redwood_needles", ["redwood_needles_0", "redwood_needles_1"], &[(REDWOOD, 1.0)], (260, (7.0, 12.0), 0.22, 14), 0.0),
    of("mahogany_leaves", ["mahogany_leaves_0", "mahogany_leaves_1"], &[(MAHOGANY, 1.0)], (80, (12.0, 18.0), 0.44, 0), 0.0),
    of("cypress_leaves", ["cypress_leaves_0", "cypress_leaves_1"], &[(CYPRESS, 1.0)], (260, (6.0, 11.0), 0.24, 15), 0.0),
    of("plum_blossom", ["plum_blossom_0", "plum_blossom_1"], &[(BLOSSOM, 0.7), (BLOSSOM_WHITE, 0.16), (OAK, 0.14)], (170, (6.0, 9.5), 0.62, 0), 0.0),
    of("duskwood_leaves", ["duskwood_leaves_0", "duskwood_leaves_1"], &[(COPPER, 0.6), (AMBER, 0.4)], BROAD, 0.0),
    of("leaves_autumn", ["leaves_autumn_0", "leaves_autumn_1"], &[(ORANGE, 0.45), (GOLD, 0.3), (RED, 0.2), (OAK, 0.05)], BROAD, 0.0),
    of("leaves_gold", ["leaves_gold_0", "leaves_gold_1"], &[(GOLD, 0.7), (ORANGE, 0.2), (OAK, 0.1)], BROAD, 0.0),
    of("leaves_red", ["leaves_red_0", "leaves_red_1"], &[(RED, 0.6), (ORANGE, 0.3), (BROWN, 0.1)], BROAD, 0.0),
    // an oak's dead leaves hang thinner than its living ones
    of("leaves_brown", ["leaves_brown_0", "leaves_brown_1"], &[(BROWN, 0.8), (ORANGE, 0.12), (GOLD, 0.08)], (75, (8.0, 13.0), 0.38, 0), 0.0),
    of("leaves_snow", ["leaves_snow_0", "leaves_snow_1"], &[(BROWN, 0.85), (GOLD, 0.15)], (75, (8.0, 13.0), 0.38, 0), 0.6),
    of("birch_gold", ["birch_gold_0", "birch_gold_1"], &[(BIRCH_GOLD, 0.85), (BIRCH, 0.15)], SMALL, 0.0),
    of("birch_snow", ["birch_snow_0", "birch_snow_1"], &[(BIRCH_GOLD, 0.7), (BROWN, 0.3)], SMALL, 0.6),
    of("pine_snow", ["pine_snow_0", "pine_snow_1"], &[(PINE, 1.0)], NEEDLES, 0.55),
];

/// The pictures of the bunches that go with a leaf tile.
pub fn bunches(tile: &str) -> Option<[&'static str; 2]> {
    LEAVES.iter().find(|l| l.tile == tile).map(|l| l.bunches)
}

/// How many texels wide a pixel of the grass is drawn.
const PX: usize = 4;

/// The middle of the drawn pixel texel `v` is in.
fn cell(v: usize) -> f32 {
    (v / PX * PX) as f32 + PX as f32 * 0.5
}

/// A clump of `n` broad blades, the tallest in the middle, so it stands as a
/// dome and not a strip.
fn turf(name: &str, n: usize, tall: (f32, f32), wide: (f32, f32), lean: f32) -> Canvas {
    let mut r = Rng::new(seed_of(name));
    let mut cv = Canvas::new();
    for i in 0..n {
        let u = (i as f32 + 0.5 + (r.next() - 0.5) * 0.8) / n as f32 * 2.0 - 1.0;
        let u = if i % 2 == 0 { u } else { -u };
        let h = (tall.0 + (tall.1 - tall.0) * r.next()) * (1.0 - 0.5 * u * u);
        let l = lean * (u * 0.8 + (r.next() - 0.5) * 0.7) * h / 40.0;
        let w = wide.0 + (wide.1 - wide.0) * r.next();
        blade(&mut cv, 32.0 + u * 23.0, h, l, w, 0.7 + 0.35 * r.next());
    }
    cv
}

/// One blade up from the bottom edge, bending over by `lean`.
fn blade(cv: &mut Canvas, x0: f32, tall: f32, lean: f32, wide: f32, tone: f32) {
    for y in 0..ART {
        let t = (64.0 - cell(y)) / tall;
        if t > 1.0 {
            continue;
        }
        let mid = x0 + lean * t * t;
        let half = (wide * 0.5 * (1.0 - t.powf(2.2)).max(0.0) + 0.9).max(PX as f32 * 0.5);
        for x in 0..ART {
            let d = cell(x) - mid;
            if d.abs() <= half {
                let side = if d < 0.0 { 0.05 } else { -0.05 };
                put(cv, x, y, ramp(BLADE, 0.35 + 0.65 * t.powf(0.8) * tone + side), 0.5);
            }
        }
    }
}

fn put(cv: &mut Canvas, x: usize, y: usize, c: [f32; 3], height: f32) {
    cv.rgba[y * ART + x] = [c[0], c[1], c[2], 255.0];
    cv.height[y * ART + x] = height;
}

/// A clump with three little wildflowers standing over it on their stems.
fn wildflowers(name: &str, petal: u32, heart: u32) -> Tex {
    let mut cv = turf(name, 5, (18.0, 34.0), (9.0, 12.0), 12.0);
    let mut r = Rng::new(seed_of(name));
    for i in 0..3 {
        let at = |v: f32| cell(v as usize);
        let (cx, cy) = (at(12.0 + i as f32 * 19.0 + (r.next() - 0.5) * 8.0), at(8.0 + r.next() * 20.0));
        for y in 0..ART {
            for x in 0..ART {
                let (dx, dy) = ((cell(x) - cx).abs(), cell(y) - cy);
                let step = PX as f32 + 0.5;
                if dx < 1.0 && dy.abs() < 1.0 {
                    put(&mut cv, x, y, hex(heart), 0.9);
                } else if dx < 1.0 && dy.abs() < step || dy.abs() < 1.0 && dx < step {
                    let c = hex(petal);
                    // the lower petal is in the flower's own shade
                    put(&mut cv, x, y, if dy > 1.0 { c.map(|v| v * 0.84) } else { c }, 0.8);
                } else if dx < 1.0 && dy > 0.0 && (dy < 26.0 || cv.rgba[y * ART + x][3] == 0.0) {
                    put(&mut cv, x, y, ramp(BLADE, 0.5), 0.4);
                }
            }
        }
    }
    cv.tex(0.25)
}

/// The ground under it, quiet, so the grass on it is what's seen.
fn ground() -> Tex {
    let s = seed_of("quiet") as i32;
    let mut r = Rng::new(7);
    let mut cv = Canvas::new();
    for y in 0..ART {
        for x in 0..ART {
            let v = 0.6 * tnoise(cell(x), cell(y), 4, s) + 0.4 * tnoise(cell(x), cell(y), 10, s + 1);
            put(&mut cv, x, y, ramp(BLADE, 0.44 + 0.16 * (v - 0.5)), v);
        }
    }
    // short blades lying in the turf, a shade lighter or darker than it
    for k in 0..20 {
        let at = |v: f32| (v * 64.0) as usize / PX * PX;
        let (x, y) = (at(r.next()), at(r.next()));
        let c = ramp(BLADE, 0.44 + if k % 2 == 0 { 0.11 } else { -0.1 });
        for d in 0..PX * 2 {
            for j in 0..PX {
                cv.rgba[((y + d) % ART) * ART + (x + j) % ART] = [c[0], c[1], c[2], 255.0];
            }
        }
    }
    cv.tex(0.6)
}

/// Leaves, the dark ones behind and the light ones in front: a bunch with an
/// open outline, or (`face`) a whole tile of them that repeats, for the dark
/// heart of a leaf block, a crown far off and the block's own picture.
fn bunch(name: &str, l: &Leaves, face: bool) -> Tex {
    let mut r = Rng::new(seed_of(name));
    let mut cv = Canvas::new();
    let n = if face { l.n * 5 / 2 } else { l.n };
    let total: f32 = l.pals.iter().map(|p| p.1).sum();
    let round = r.next() * 6.0;
    let mid = Vec2::splat(32.0);
    if l.twigs > 0 && !face {
        sprays(&mut cv, &mut r, l);
        if l.snow > 0.0 {
            snow_on(&mut cv, l.snow, seed_of(name) as i32, face);
        }
        return cv.tex(0.4);
    }
    for i in 0..n {
        let back = i as f32 / n as f32;
        let len = l.len.0 + (l.len.1 - l.len.0) * r.next();
        let (p, out) = if face {
            (Vec2::new(r.next(), r.next()) * 64.0, Vec2::from_angle(r.next() * std::f32::consts::TAU))
        } else {
            let a = r.next() * std::f32::consts::TAU;
            // long leaves stay in, so the picture's edge doesn't cut them
            let reach = (32.0 - len * 0.5).min(25.0);
            let p = mid + Vec2::from_angle(a) * reach * r.next().sqrt() * (0.86 + 0.14 * (a * 3.0 + round).sin());
            // leaves lie outward from the middle of the bunch and droop
            (p, (p - mid + Vec2::new(r.next() - 0.5, r.next() * 0.7) * 22.0).normalize_or(Vec2::Y))
        };
        let mut pick = r.next() * total;
        let pal = l.pals.iter().find(|q| { pick -= q.1; pick <= 0.0 }).unwrap_or(&l.pals[0]).0;
        let tone = (0.05 + 0.75 * back + 0.2 * r.next() + if face { 0.0 } else { (32.0 - p.y) / 200.0 }).clamp(0.0, 0.95);
        leaf(&mut cv, p, out * len * 0.5, l.fat, pal, tone, back, face);
    }
    if l.snow > 0.0 {
        snow_on(&mut cv, l.snow, seed_of(name) as i32, face);
    }
    cv.tex(if face { 1.0 } else { 0.4 })
}

/// Needles: twigs from the middle outward, bending down with their weight,
/// each a feather of needles, dark along the twig and pale at the tips.
fn sprays(cv: &mut Canvas, r: &mut Rng, l: &Leaves) {
    let mid = Vec2::new(32.0, 30.0);
    for i in 0..l.twigs {
        // each a golden turn on from the last, so none lie side by side
        let a = i as f32 * 2.4 + r.next() * 0.5;
        let back = i as f32 / l.twigs as f32;
        let long = 22.0 + 7.0 * r.next();
        let mut p = mid + Vec2::from_angle(a) * 2.0;
        let mut dir = Vec2::from_angle(a);
        let step = 2.2;
        let steps = (long / step) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            dir = (dir + Vec2::Y * 0.05).normalize();
            p += dir * step;
            let len = (l.len.0 + (l.len.1 - l.len.0) * r.next()) * (1.0 - 0.5 * t);
            for side in [-1.0, 1.0] {
                let out = Vec2::from_angle(side * (0.75 - 0.35 * t)).rotate(dir);
                let tone = (0.08 + 0.42 * back + 0.36 * t + 0.12 * r.next()).min(0.95);
                leaf(cv, p + out * len * 0.45, out * len * 0.5, l.fat, l.pals[0].0, tone, back, false);
            }
        }
    }
}

/// One leaf, widest a third of the way along and running to a point, dark
/// down one side. `half` is half its length, the way it points.
#[allow(clippy::too_many_arguments)]
fn leaf(cv: &mut Canvas, p: Vec2, half: Vec2, fat: f32, pal: &[u32], tone: f32, height: f32, wrap: bool) {
    let l = half.length();
    let (along, across) = (half / l, Vec2::new(-half.y, half.x) / l);
    let (lo, hi) = ((p - l).floor().as_ivec2(), (p + l).ceil().as_ivec2());
    let size = ART as i32;
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            if !wrap && !(0..size).contains(&x) || !wrap && !(0..size).contains(&y) {
                continue;
            }
            let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - p;
            let (u, v) = (q.dot(along) / l, q.dot(across) / (l * fat));
            if u.abs() > 1.0 {
                continue;
            }
            let edge = if u < -0.3 { (1.0 - ((u + 0.3) / 0.7).powi(2)).max(0.0).sqrt() } else { (1.0 - ((u + 0.3) / 1.3).powf(1.7)).max(0.0) };
            if v.abs() > edge {
                continue;
            }
            let side = if v < 0.0 { 0.07 } else if v > edge - 0.28 { -0.19 } else { -0.05 };
            put(cv, x.rem_euclid(size) as usize, y.rem_euclid(size) as usize, ramp(pal, tone + side), height);
        }
    }
}

/// Snow lying over `much` of the leaves in soft drifts, bluer in their own
/// shade; on a bunch, mostly along the top.
fn snow_on(cv: &mut Canvas, much: f32, s: i32, face: bool) {
    let mut r = Rng::new(s as u32);
    for y in 0..ART {
        for x in 0..ART {
            let (fx, fy) = (x as f32, y as f32);
            let much = if face { much } else { (much * 1.7 * (1.0 - fy / 52.0)).clamp(0.0, 1.0) };
            let v = 0.7 * tnoise(fx, fy, 8, s) + 0.3 * tnoise(fx, fy, 16, s + 1);
            if v < 1.0 - much || cv.rgba[y * ART + x][3] == 0.0 {
                continue;
            }
            let deep = ((v - (1.0 - much)) / much.max(0.01)).min(1.0);
            put(cv, x, y, ramp(SNOW, 0.35 + 0.6 * deep + (r.next() - 0.5) * 0.15), 0.6 + 0.4 * deep);
        }
    }
}

/// Every grass and leaf tile of our own.
pub(super) fn tiles() -> Vec<(&'static str, Tex)> {
    let mut t = vec![
        ("turf_0", turf("turf_0", 6, (22.0, 40.0), (10.0, 13.0), 12.0).tex(0.25)),
        ("turf_1", turf("turf_1", 7, (26.0, 50.0), (9.0, 12.0), 14.0).tex(0.25)),
        ("turf_2", turf("turf_2", 7, (34.0, 60.0), (9.0, 12.0), 14.0).tex(0.25)),
        ("turf_white", wildflowers("turf_white", 0xf1ecdf, 0xe8b846)),
        ("turf_yellow", wildflowers("turf_yellow", 0xecc557, 0xc98a34)),
        ("turf_pink", wildflowers("turf_pink", 0xdb93ac, 0xf0d9a0)),
        ("bush", bunch("bush", &of("bush", ["", ""], &[(OAK, 1.0)], BROAD, 0.0), false)),
    ];
    for l in LEAVES {
        t.push((l.tile, bunch(l.tile, l, true)));
        t.extend(l.bunches.map(|name| (name, bunch(name, l, false))));
    }
    t
}

/// Brings the rest of the green things to the grass's colors: the ground,
/// and the grass over a block's side, keep their shapes, and ferns keep
/// their fronds.
pub(super) fn match_grass(t: &mut [(&'static str, Tex)]) {
    for (name, tex) in t {
        match *name {
            "grass_top" => *tex = ground(),
            "grass_side" | "grass_lip" => {
                let root = if *name == "grass_side" { 0.05 } else { 0.0 };
                for c in tex.rgba.iter_mut().filter(|c| c[1] > c[0] * 1.08 && c[1] > c[2]) {
                    let n = ramp(BLADE, root + ((c[1] - 70.0) / 130.0).clamp(0.0, 1.0) * 0.5);
                    *c = [n[0], n[1], n[2], c[3]];
                }
            }
            "fern" => {
                for c in tex.rgba.iter_mut() {
                    let n = ramp(FERN, ((c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1 - 40.0) / 130.0).clamp(0.0, 1.0));
                    *c = [n[0], n[1], n[2], c[3]];
                }
            }
            _ => {}
        }
    }
}
