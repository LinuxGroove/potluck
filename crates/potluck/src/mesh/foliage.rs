//! Mock-ups of new grass and leaves (`POTLUCK_FOLIAGE`): how they're built.
//! The pictures are `textures::foliage`'s.

use std::sync::OnceLock;

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Now,
    /// Today's, lit the same from both sides.
    Fix,
    Soft,
    Bold,
    Wild,
}

/// The grass's look and the leaves': `b` is both, `bc` is b's grass with
/// c's leaves.
fn picked() -> (Style, Style) {
    static S: OnceLock<(Style, Style)> = OnceLock::new();
    *S.get_or_init(|| {
        let v = std::env::var("POTLUCK_FOLIAGE").unwrap_or_default();
        let one = |c: Option<char>| match c {
            Some('a') => Style::Soft,
            Some('b') => Style::Bold,
            Some('c') => Style::Wild,
            _ => Style::Now,
        };
        if v == "fix" {
            return (Style::Fix, Style::Fix);
        }
        (one(v.chars().next()), one(v.chars().last()))
    })
}

pub fn style() -> Style {
    picked().0
}

pub fn leaf_style() -> Style {
    picked().1
}

pub fn drawn() -> bool {
    !matches!(style(), Style::Now | Style::Fix)
}

/// How high the grass stands, 0 to 1: lawns and long drifts, not a dice roll
/// for each block.
fn drift(x: f32, z: f32) -> f32 {
    smooth(0.3, 0.68, fbm(x / 11.0, z / 11.0, 611, 3))
}

/// Broad patches of warmer, paler grass and cooler, deeper grass.
pub fn drift_tint(x: f32, z: f32) -> Vec3 {
    let k = (fbm(x / 17.0, z / 17.0, 621, 3) - 0.5) * 2.0;
    Vec3::new(1.0 + 0.3 * k, 1.0 + 0.13 * k, 1.0 - 0.1 * k)
}

pub fn turf(m: &mut MeshData, atlas: &BlockAtlas, x: i32, y: i32, z: i32, keep: f32, near: bool, tints: &Tints) {
    let r = |s: i32| hash2(x.wrapping_add(y * 7919), z, s);
    let s = style();
    let (n, sheets) = match s {
        Style::Soft => (if near { 5 } else { 2 }, if near { 3 } else { 2 }),
        Style::Bold => (if near { 4 } else { 2 }, if near { 3 } else { 2 }),
        _ => (if near { 4 } else { 2 }, if near { 3 } else { 2 }),
    };
    for i in 0..n {
        // one to each corner of the block, moved about in it
        let (qx, qz) = match n {
            5 if i == 4 => (0.5, 0.5),
            4 | 5 => ((i % 2) as f32 * 0.5 + 0.25, (i / 2) as f32 * 0.5 + 0.25),
            _ => (0.3 + 0.4 * i as f32, 0.3 + 0.4 * ((i + (r(7) > 0.5) as i32) % 2) as f32),
        };
        let k = 700 + i * 30;
        let (px, pz) = (x as f32 + qx + (r(k) - 0.5) * 0.4, z as f32 + qz + (r(k + 1) - 0.5) * 0.4);
        let d = drift(px, pz);
        let (chance, size) = match s {
            Style::Soft => (1.0, 0.46 + 0.6 * d),
            Style::Bold => (0.5 + 0.5 * smooth(0.1, 0.6, d), 0.36 + 0.58 * d),
            _ => (0.85 + 0.15 * d, 0.46 + 0.68 * d),
        };
        if r(k + 2) > chance * keep.max(0.45) {
            continue;
        }
        let size = size * (0.85 + 0.3 * r(k + 3)) * (1.0 / keep).sqrt().min(1.4);
        clump(m, atlas, Vec3::new(px, y as f32 + 0.985, pz), size, d > 0.62, sheets, tints, |q| r(k + q));
    }
}

/// A plant of tall grass (the block): two or three clumps in the turf's look.
pub fn tall_grass(m: &mut MeshData, atlas: &BlockAtlas, x: i32, y: i32, z: i32, tints: &Tints) {
    let r = |s: i32| hash2(x.wrapping_add(y * 7919), z, s);
    for i in 0..3 {
        let k = 900 + i * 30;
        let (px, pz) = (x as f32 + 0.2 + 0.6 * r(k), z as f32 + 0.2 + 0.6 * r(k + 1));
        clump(m, atlas, Vec3::new(px, y as f32 - 0.015, pz), 0.95 + 0.35 * r(k + 3), true, 3, tints, |q| r(k + q));
    }
}

#[allow(clippy::too_many_arguments)]
fn clump(m: &mut MeshData, atlas: &BlockAtlas, c: Vec3, size: f32, tall: bool, sheets: i32, tints: &Tints, r: impl Fn(i32) -> f32) {
    let s = style();
    let (px, pz) = (c.x, c.z);
    let tile = match (s, tall, r(4)) {
        // small wildflowers come in drifts of their own
        _ if r(7) < 0.3 * smooth(0.52, 0.7, fbm(px / 7.0, pz / 7.0, 617, 2)) => "turf_flowers",
        (Style::Wild, true, q) if q < 0.75 * smooth(0.5, 0.68, fbm(px / 15.0, pz / 15.0, 619, 2)) => "turf_2",
        (Style::Wild, _, q) => if q < 0.6 { "turf_0" } else { "turf_1" },
        (_, true, q) if q < 0.5 => "turf_2",
        (_, _, q) => if q < 0.5 { "turf_0" } else { "turf_1" },
    };
    let rect = BlockAtlas::uv(atlas.tile(tile));
    let t = grass_tint(tints.at(px, pz), px, pz) * tints.grass;
    // the whole field leans the same way, turning slowly over it
    let way = fbm(px / 23.0, pz / 23.0, 613, 2) * TAU * 1.5;
    let lean = Vec3::new(way.cos(), 0.0, way.sin()) * size * 0.22;
    let (root, tip) = match s {
        Style::Soft => (0.7, 0.98 + 0.14 * r(5)),
        Style::Bold => (0.8, 0.92),
        _ => (0.72, 1.0 + 0.2 * r(5)),
    };
    let a0 = r(6) * PI;
    for j in 0..sheets {
        // round a small ring, each leaning out: a tuft opens like a tuft, and
        // there's no X to see from above
        let a = a0 + j as f32 * TAU / sheets as f32 + (r(10 + j) - 0.5) * 0.7;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let w = Vec3::new(-a.sin(), 0.0, a.cos()) * size * 0.5;
        let c = c + out * size * 0.13;
        let top = Vec3::Y * size * (0.8 + 0.25 * r(14 + j)) + lean + out * size * (0.12 + 0.22 * r(17 + j));
        let rect = if r(20 + j) < 0.5 { rect } else { [rect[2], rect[1], rect[0], rect[3]] };
        m.quad_tinted([c - w, c + w, c + w + top, c - w + top].map(|p| p.into()), [0.0, 1.0, 0.0], rect, [rgba(t * root), rgba(t * root), rgba(t * tip), rgba(t * tip)], false);
        m.sway_top(WIND * size * 0.1);
    }
}

/// Which way out of its tree a leaf block is, so a crown is lit as one round
/// mass, and how deep inside it is (0 at the edge).
fn crown(w: &Voxels, x: i32, y: i32, z: i32) -> (Vec3, f32) {
    let (mut out, mut n, mut all) = (Vec3::ZERO, 0.0, 0.0);
    for dy in -3i32..=3 {
        for dz in -3i32..=3 {
            for dx in -3i32..=3 {
                let d = Vec3::new(dx as f32, dy as f32, dz as f32);
                let l = d.length();
                if l > 3.3 || l < 0.5 {
                    continue;
                }
                all += 1.0;
                if blocks::is_leaves(w.get(x + dx, y + dy, z + dz)) {
                    out -= d / l;
                    n += 1.0;
                }
            }
        }
    }
    ((out / 14.0 + Vec3::Y * 0.2).normalize_or(Vec3::Y), n / all)
}

/// A leaf block as bunches of leaves crossing inside it, turned at random,
/// over a dark heart. False when it isn't a wood the mock-ups draw.
pub fn leaves(layers: &mut [MeshData; LAYERS], w: &Voxels, atlas: &BlockAtlas, x: i32, y: i32, z: i32, id: BlockId, tint: Vec3, sheets_too: bool) -> bool {
    let tiles = match id {
        blocks::LEAVES => ["bunch_oak_0", "bunch_oak_1", "bunch_oak_2"],
        BIRCH_LEAVES => ["bunch_birch_0", "bunch_birch_1", "bunch_birch_2"],
        PINE => ["bunch_pine_0", "bunch_pine_1", "bunch_pine_2"],
        _ => return false,
    };
    let open: Vec<&Face> = FACES.iter().filter(|f| { let b = w.get(x + f.n[0], y + f.n[1], z + f.n[2]); !blocks::is_opaque(b) && !blocks::is_leaves(b) }).collect();
    if open.is_empty() {
        return true;
    }
    let s = leaf_style();
    let (out, deep) = crown(w, x, y, z);
    let r = |k: i32| hash2(x * 31 + k * 7, z * 17 - y * 5 + k, 811 + y);
    let o = Vec3::new(x as f32, y as f32, z as f32);
    let shade = 1.0 - 0.55 * smooth(0.45, 0.95, deep);
    // every clump of blocks its own shade, so a crown has parts
    let patch = 0.86 + 0.28 * vnoise(x as f32 / 2.6 + y as f32 * 0.7, z as f32 / 2.6 - y as f32 * 0.5, 823);
    let t = tint * shade * patch;
    let heart = BlockAtlas::uv(atlas.tile(blocks::block(id).faces[1]));
    let (inset, dark) = if sheets_too { (if s == Style::Bold { 0.3 } else { 0.4 }, if s == Style::Bold { 0.78 } else { 0.66 }) } else { (0.0, 0.92) };
    // the heart is drawn in from its open sides only, so hearts side by side
    // meet with no seam
    let (mut lo, mut hi) = (Vec3::ZERO, Vec3::ONE);
    for f in &open {
        for i in 0..3 {
            match f.n[i] {
                1 => hi[i] = 1.0 - inset,
                -1 => lo[i] = inset,
                _ => {}
            }
        }
    }
    for f in &open {
        let c = f.c.map(|c| (o + lo + (hi - lo) * Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)).to_array());
        let n = (out + Vec3::new(f.n[0] as f32, f.n[1] as f32, f.n[2] as f32) * 0.6).normalize();
        layers[1].quad_tinted(c, n.into(), heart, [rgba(t * dark); 4], false);
    }
    if !sheets_too {
        return true;
    }
    let (n, half, about) = match s {
        Style::Soft => (4, 0.86, 0.3),
        Style::Bold => (3, 0.8, 0.12),
        _ => (5, 0.82, 0.45),
    };
    for k in 0..n {
        let mid = o + Vec3::splat(0.5) + (Vec3::new(r(k * 9), r(k * 9 + 1), r(k * 9 + 2)) - 0.5) * about + out * 0.12;
        // planes spread evenly round the block, then turned by its dice
        let a = r(90) * PI + k as f32 * PI / n as f32;
        let tip = (r(k * 9 + 3) - 0.5) * if s == Style::Bold { 0.7 } else { 1.3 };
        let u = Vec3::new(a.cos(), 0.0, a.sin());
        let v = (Vec3::Y * tip.cos() + Vec3::new(-a.sin(), 0.0, a.cos()) * tip.sin()).normalize();
        // a bush's leaves are smaller than a tree's
        let size = half * (0.85 + 0.3 * r(k * 9 + 4)) * (0.66 + 0.34 * smooth(0.12, 0.32, deep));
        let (u, v) = (u * size, v * size);
        let rect = BlockAtlas::uv(atlas.tile(tiles[(r(k * 9 + 5) * 3.0) as usize % 3]));
        let [u0, v0, u1, v1] = rect;
        let rect = if r(k * 9 + 6) < 0.5 { rect } else { [u1, v0, u0, v1] };
        let t = t * (0.92 + 0.16 * r(k * 9 + 7));
        layers[LEAF].quad_tinted([mid - u - v, mid + u - v, mid + u + v, mid - u + v].map(|p| p.into()), out.into(), rect, [rgba(t * 0.86), rgba(t * 0.86), rgba(t * 1.06), rgba(t * 1.06)], false);
    }
    true
}
