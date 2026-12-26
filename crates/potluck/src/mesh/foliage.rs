//! Grass in clumps and leaves in bunches: how they stand. The pictures are
//! `textures::foliage`'s.

use super::*;
use crate::textures::foliage::bunches;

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

/// One clump of grass: where its foot is, how tall it stands, whether it's
/// one of the long ones, and where its dice start.
struct Clump {
    foot: Vec3,
    size: f32,
    long: bool,
    dice: i32,
}

fn dice(x: i32, y: i32, z: i32, k: i32) -> f32 {
    hash2(x.wrapping_add(y.wrapping_mul(7919)), z, k)
}

/// The clumps on a grass block, of the `most` there could be (four near the
/// player, two further out), each with a `keep` in 1 chance of standing.
fn clumps(x: i32, y: i32, z: i32, most: i32, keep: f32) -> impl Iterator<Item = Clump> {
    (0..most).filter_map(move |i| {
        let dice = 700 + i * 30;
        let r = |k: i32| self::dice(x, y, z, dice + k);
        // one to each corner of the block, moved about in it
        let (qx, qz) = if most == 4 {
            ((i % 2) as f32 * 0.5 + 0.25, (i / 2) as f32 * 0.5 + 0.25)
        } else {
            (0.3 + 0.4 * i as f32, if (i == 0) == (self::dice(x, y, z, 7) > 0.5) { 0.3 } else { 0.7 })
        };
        let (px, pz) = (x as f32 + qx + (r(0) - 0.5) * 0.48, z as f32 + qz + (r(1) - 0.5) * 0.48);
        let d = drift(px, pz);
        // on a lawn they stand in loose groups with mown ground between, not
        // one to a block
        let group = smooth(0.42, 0.6, vnoise(px / 2.7, pz / 2.7, 643));
        let lush = smooth(0.1, 0.6, d);
        if r(2) > (0.12 + 0.6 * group).max(lush) * keep {
            return None;
        }
        // fewer further out, so each is bigger and the ground looks as covered
        let size = (0.34 + 0.58 * d + 0.1 * group) * (0.78 + 0.44 * r(3)) * if most == 4 { 1.0 } else { 1.3 };
        Some(Clump { foot: Vec3::new(px, y as f32 + 0.985, pz), size, long: d > 0.62, dice })
    })
}

/// Whether anything grows on a grass block near the player, on the best
/// lighting (what can be cleared by hand).
pub fn grows(x: i32, y: i32, z: i32) -> bool {
    clumps(x, y, z, 4, 1.0).next().is_some()
}

/// The grass standing on a grass block.
pub fn turf(m: &mut MeshData, atlas: &BlockAtlas, x: i32, y: i32, z: i32, density: f32, detail: Detail, tints: &Tints) {
    let rich = density >= 0.8;
    let (most, sheets) = if detail == Detail::Near && rich { (4, 3) } else { (2, 2) };
    let keep = match detail {
        Detail::Near => 1.0,
        Detail::Mid => 0.85,
        Detail::Far => 0.45,
        Detail::Distant => return,
    };
    // far tips are kept nearer the ground's own shade: bright ones a pixel or
    // two across speckle a hillside
    let calm = match detail {
        Detail::Near if rich => 0.0,
        Detail::Near | Detail::Mid => 0.35,
        _ => 0.8,
    };
    for c in clumps(x, y, z, most, keep * (0.5 + 0.5 * density)) {
        clump(m, atlas, &c, sheets, calm, tints, |k| dice(x, y, z, c.dice + k));
    }
}

/// A plant of tall grass (the block): three clumps in the turf's look.
pub fn tall_grass(m: &mut MeshData, atlas: &BlockAtlas, x: i32, y: i32, z: i32, tints: &Tints) {
    for i in 0..3 {
        let dice = 900 + i * 30;
        let r = |k: i32| self::dice(x, y, z, dice + k);
        let foot = Vec3::new(x as f32 + 0.2 + 0.6 * r(0), y as f32 - 0.015, z as f32 + 0.2 + 0.6 * r(1));
        clump(m, atlas, &Clump { foot, size: 0.95 + 0.35 * r(3), long: true, dice }, 3, 0.0, tints, r);
    }
}

fn clump(m: &mut MeshData, atlas: &BlockAtlas, c: &Clump, sheets: i32, calm: f32, tints: &Tints, r: impl Fn(i32) -> f32) {
    let (px, pz, size) = (c.foot.x, c.foot.z, c.size);
    // small wildflowers come in drifts of their own
    let flowers = r(7) < 0.3 * smooth(0.52, 0.7, fbm(px / 7.0, pz / 7.0, 617, 2));
    let tile = if flowers {
        // a drift is mostly one color
        ["turf_white", "turf_yellow", "turf_pink"][((vnoise(px / 6.0, pz / 6.0, 619) * 3.6 - 0.3 + 0.5 * (r(8) - 0.5)) as usize).min(2)]
    } else if c.long && r(4) < 0.5 {
        "turf_2"
    } else if r(5) < 0.5 {
        "turf_0"
    } else {
        "turf_1"
    };
    let rect = BlockAtlas::uv(atlas.tile(tile));
    let t = grass_tint(tints.at(px, pz), px, pz) * tints.grass;
    let (root, tip) = (rgba(t * (0.8 + 0.1 * calm)), rgba(t * (0.92 - 0.12 * calm)));
    // the whole field leans the same way, turning slowly over it
    let way = fbm(px / 23.0, pz / 23.0, 613, 2) * TAU * 1.5;
    let lean = Vec3::new(way.cos(), 0.0, way.sin()) * size * 0.22;
    let a0 = r(6) * PI;
    for j in 0..sheets {
        // round a small ring, each leaning out: a tuft opens like a tuft, and
        // there's no X to see from above
        let a = a0 + j as f32 * TAU / sheets as f32 + (r(10 + j) - 0.5) * 0.7;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let w = Vec3::new(-a.sin(), 0.0, a.cos()) * size * 0.5;
        let foot = c.foot + out * size * 0.13;
        let top = Vec3::Y * size * (0.8 + 0.25 * r(14 + j)) + lean + out * size * (0.12 + 0.22 * r(17 + j));
        // (flowers on one sheet of a clump: more is a cloud of dots)
        let rect = if flowers && j > 0 { BlockAtlas::uv(atlas.tile("turf_0")) } else { rect };
        let rect = if r(20 + j) < 0.5 { rect } else { mirrored(rect) };
        m.quad_tinted([foot - w, foot + w, foot + w + top, foot - w + top].map(|p| p.into()), [0.0, 1.0, 0.0], rect, [root, root, tip, tip], false);
        m.sway_top(WIND * size * 0.1);
    }
}

fn mirrored([u0, v0, u1, v1]: [f32; 4]) -> [f32; 4] {
    [u1, v0, u0, v1]
}

/// Which way out of its tree a leaf block is, so a crown is lit as one round
/// mass, and how deep inside it is (0 at the edge). It looks at every other
/// block within three, which finds the same as looking at them all.
fn crown(w: &Voxels, x: i32, y: i32, z: i32) -> (Vec3, f32) {
    static ROUND: std::sync::OnceLock<Vec<(IVec3, Vec3)>> = std::sync::OnceLock::new();
    let round = ROUND.get_or_init(|| {
        let mut v = vec![];
        for i in 0..343 {
            let d = IVec3::new(i % 7 - 3, i / 7 % 7 - 3, i / 49 - 3);
            let l = d.as_vec3().length();
            if (d.x + d.y + d.z) % 2 == 0 && l > 0.5 && l < 3.3 {
                v.push((d, d.as_vec3() / l));
            }
        }
        v
    });
    let (mut out, mut n) = (Vec3::ZERO, 0);
    for (d, dir) in round {
        if blocks::is_leaves(w.get(x + d.x, y + d.y, z + d.z)) {
            out -= *dir;
            n += 1;
        }
    }
    ((out / 7.0 + Vec3::Y * 0.2).normalize_or(Vec3::Y), n as f32 / round.len() as f32)
}

/// How a leaf block is drawn: its tint, the tile it shows (its own, or the
/// season's), the tile on its top (snow, where it lies), and how many bunches
/// of leaves cross in it (none far off).
pub struct Leafy {
    pub tint: Vec3,
    pub tile: &'static str,
    pub top: &'static str,
    pub sheets: i32,
}

/// A leaf block as bunches of leaves crossing inside it, turned at random,
/// over a dark heart. `at` is what's beside it (nothing, where the film
/// camera has cleared leaves away). The hearts throw the crown's shadow; the
/// bunches throw none, or each would lay hard triangles on the next.
pub fn leaves(layers: &mut [MeshData; LAYERS], w: &Voxels, atlas: &BlockAtlas, [x, y, z]: [i32; 3], look: &Leafy, at: impl Fn(i32, i32, i32) -> BlockId) {
    let open: Vec<&Face> = FACES
        .iter()
        .filter(|f| {
            let b = at(x + f.n[0], y + f.n[1], z + f.n[2]);
            !blocks::is_opaque(b) && !blocks::is_leaves(b)
        })
        .collect();
    if open.is_empty() {
        return;
    }
    let (out, deep) = crown(w, x, y, z);
    let r = |k: i32| hash2(x * 31 + k * 7, z * 17 - y * 5 + k, 811 + y);
    let o = Vec3::new(x as f32, y as f32, z as f32);
    // every clump of blocks its own shade, so a crown has parts, and darker
    // the deeper in
    let patch = 0.86 + 0.28 * vnoise(x as f32 / 2.6 + y as f32 * 0.7, z as f32 / 2.6 - y as f32 * 0.5, 823);
    let t = look.tint * (1.0 - 0.55 * smooth(0.45, 0.95, deep)) * patch;
    let snowy = look.top != look.tile;
    // snow keeps its own white
    let white = Vec3::splat(0.95);
    let (inset, dark) = if look.sheets > 0 { (0.4, 0.66) } else { (0.0, 0.92) };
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
        let (tile, t) = if f.s == 0 && snowy { (look.top, white) } else { (look.tile, t * dark) };
        layers[1].quad_tinted(c, n.into(), BlockAtlas::uv(atlas.tile(tile)), [rgba(t); 4], false);
    }
    let Some(pictures) = bunches(if snowy { look.top } else { look.tile }) else { return };
    let t = if snowy { t.lerp(white, 0.6) } else { t };
    for k in 0..look.sheets {
        let r = |i: i32| r(k * 9 + i);
        let mid = o + Vec3::splat(0.5) + (Vec3::new(r(0), r(1), r(2)) - 0.5) * 0.45 + out * 0.12;
        // planes spread evenly round the block, then turned by its dice
        let a = hash2(x * 31 + 630, z * 17 - y * 5 + 90, 811 + y) * PI + k as f32 * PI / look.sheets as f32;
        let tip = (r(3) - 0.5) * 1.3;
        let u = Vec3::new(a.cos(), 0.0, a.sin());
        let v = (Vec3::Y * tip.cos() + Vec3::new(-a.sin(), 0.0, a.cos()) * tip.sin()).normalize();
        // a bush's leaves are smaller than a tree's
        let size = 0.82 * (0.85 + 0.3 * r(4)) * (0.66 + 0.34 * smooth(0.12, 0.32, deep));
        let (u, v) = (u * size, v * size);
        let rect = BlockAtlas::uv(atlas.tile(pictures[(r(5) < 0.5) as usize]));
        let rect = if r(6) < 0.5 { rect } else { mirrored(rect) };
        let t = t * (0.92 + 0.16 * r(7));
        let (low, high) = (rgba(t * 0.86), rgba(t * 1.04));
        layers[LEAF].quad_tinted([mid - u - v, mid + u - v, mid + u + v, mid - u + v].map(|p| p.into()), out.into(), rect, [low, low, high, high], false);
    }
}
