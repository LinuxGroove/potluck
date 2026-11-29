//! The Long Dusk: a second place, where the sun never finishes setting. It
//! lies in its own band of the world, east of home past a gap that's never
//! made (land that isn't made is solid, so nobody walks from one to the
//! other), and players go there and back through dusk mirrors (the Long
//! Dusk creation). Nothing here runs on the clock: the sun stands still,
//! low in the west, and how high it stands goes by how far east you are.
//! Walk west and it climbs into the Glare, a white salt pan under a sun
//! that never moves, with banded mesas full of sunstone; walk east and it
//! sinks through the Gold (amber grass, duskwood and still pools) and the
//! Gloaming (violet grass and lamp lilies) into the Long Night, frost and
//! black nightglass spires with starglass growing among them.
//!
//! Every column comes from pure functions of (seed, x, z), as the wild's
//! do (`wild`): the band, the ground's height and the land. Trees, spires
//! and standing stones reach over a column's edge, so a column is laid out
//! with a margin and every one whose foot is in the margin is put up too.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{Area, Column, CHUNK, MIN_Y, SEA, WY};
use crate::blocks::*;
use crate::noise::{fbm, hash2, smooth, Rng};
use crate::world::wild::Biome;

/// The first block (west to east) of the Long Dusk: it runs from here to
/// the world's border.
pub const X0: i32 = 20_480;
/// The first block of the gap between home and the Long Dusk: its columns
/// are never made, so they're solid to anyone who reaches them.
pub const GAP: i32 = 20_352;
/// Where the sun sits low over the Gold, east to west: the middle of the
/// Long Dusk, where mirrors bring travellers.
pub const MID: i32 = 25_000;
/// How far past a column's edge trees, spires and stones are put up.
const MARGIN: i32 = 12;

/// Whether a block (by x) is in the Long Dusk.
#[inline]
pub fn contains(x: i32) -> bool {
    x >= X0
}

/// Whether a block (by x) is in the gap that's never made.
#[inline]
pub fn in_gap(x: i32) -> bool {
    (GAP..X0).contains(&x)
}

/// Where (blocks east of the middle) the Long Dusk's sun touches the
/// horizon, near the Gold's far side.
const SUNSET: f32 = 240.0;
/// Where it has sunk as far as it can and still light the sky's afterglow
/// (`render::sky` hands over to the moon just under 2.9 degrees down): the
/// nearest the Long Night's frost comes, as `band` wanders.
const AFTERGLOW: f32 = 1140.0;
/// And where the moon has the sky, the Long Night's own middle edge.
const MOONLIT: f32 = 1300.0;

/// How high the sun stands over a spot in the Long Dusk, in degrees: a
/// degree higher for every 40 blocks west of `SUNSET`, up to the Glare's
/// 70. East of it, through the Gloaming, it hangs just under the horizon,
/// so its glow stays low in the west while the first stars come out; past
/// the Gloaming it drops quickly to full night, a degree lower for every 40
/// blocks east, down to 40 under.
pub fn sun_degrees(x: f32) -> f32 {
    let s = x - MID as f32;
    let deg = if s < SUNSET {
        (SUNSET - s) / 40.0
    } else if s < AFTERGLOW {
        -2.8 * (s - SUNSET) / (AFTERGLOW - SUNSET)
    } else if s < MOONLIT {
        -2.8 - 9.2 * (s - AFTERGLOW) / (MOONLIT - AFTERGLOW)
    } else {
        -12.0 - (s - MOONLIT) / 40.0
    };
    deg.clamp(-40.0, 70.0)
}

/// The time of day (as `render::Clock` counts it, 0.75 at sunset) whose sky
/// stands over a spot in the Long Dusk: the sun in the west, as high as
/// `sun_degrees` says, or as far under the horizon.
pub fn sky_time(x: f32) -> f32 {
    0.75 - sun_degrees(x).to_radians() / TAU
}

fn salt(seed: u32) -> i32 {
    (seed % 100_003) as i32 * 173 + 11
}

/// Where a spot is across the Long Dusk's lands: blocks east of the middle,
/// wandering a little so the lands' edges aren't straight lines.
fn band(x: f32, z: f32, s: i32) -> f32 {
    x - MID as f32 + (fbm(x / 520.0, z / 520.0, s + 501, 3) - 0.5) * 320.0
}

/// How much of each land a spot is: the Glare, the Gold, the Gloaming and
/// the Long Night, adding to one, blending over a couple of hundred blocks.
fn shares(w: f32) -> [f32; 4] {
    let glare = smooth(-1180.0, -1420.0, w);
    let night = smooth(1180.0, 1420.0, w);
    let gloam = smooth(330.0, 570.0, w) * (1.0 - night);
    [glare, (1.0 - glare - gloam - night).max(0.0), gloam, night]
}

/// The land at a spot.
pub fn biome(seed: u32, x: f32, z: f32) -> Biome {
    let w = band(x, z, salt(seed));
    if w < -1300.0 {
        Biome::Glare
    } else if w < 450.0 {
        Biome::Gold
    } else if w < 1300.0 {
        Biome::Gloaming
    } else {
        Biome::LongNight
    }
}

/// The Glare's flats and, out of them, its mesas, cut in steps.
fn glare_height(x: f32, z: f32, s: i32) -> f32 {
    let sea = SEA as f32;
    // brine pools in the odd hollow
    let pool = smooth(0.7, 0.78, fbm(x / 130.0, z / 130.0, s + 522, 3));
    let flat = sea + 2.2 + (fbm(x / 60.0, z / 60.0, s + 521, 3) - 0.5) * 2.5 - 4.5 * pool;
    let mesa = smooth(0.6, 0.635, fbm(x / 260.0, z / 260.0, s + 520, 4));
    if mesa <= 0.0 {
        return flat;
    }
    let tall = 20.0 + 16.0 * fbm(x / 90.0, z / 90.0, s + 523, 3);
    flat + ((mesa * tall) / 5.0).floor() * 5.0
}

/// The ground's height in the Long Dusk.
pub fn height(seed: u32, x: f32, z: f32) -> f32 {
    let s = salt(seed);
    let sea = SEA as f32;
    let [glare, gold, gloam, night] = shares(band(x, z, s));
    let detail = (fbm(x / 38.0, z / 38.0, s + 511, 3) - 0.5) * 6.0;
    let mut h = 0.0;
    if gold > 0.0 {
        h += gold * (sea + 6.0 + (fbm(x / 170.0, z / 170.0, s + 510, 4) - 0.45) * 34.0 + detail);
    }
    if gloam > 0.0 {
        h += gloam * (sea + 3.0 + (fbm(x / 200.0, z / 200.0, s + 530, 4) - 0.45) * 18.0 + detail * 0.6);
    }
    if night > 0.0 {
        // rolling, with long ridges
        let ridge = 1.0 - (fbm(x / 240.0, z / 240.0, s + 541, 4) * 2.0 - 1.0).abs();
        h += night * (sea + 5.0 + (fbm(x / 150.0, z / 150.0, s + 540, 4) - 0.45) * 26.0 + ridge * ridge * 18.0 + detail);
    }
    if glare > 0.0 {
        h += glare * glare_height(x, z, s);
    }
    h
}

/// Whether a column's ground is a mesa's (high over the Glare's flats).
fn mesa(x: i32, z: i32, s: i32, h: i32) -> bool {
    h > SEA + 6 && fbm(x as f32 / 260.0, z as f32 / 260.0, s + 520, 4) > 0.6
}

/// Whether a block deep in the glarestone holds sunstone: veins in cells
/// of 4 blocks, a few to a column, more in the mesas.
fn sunstone(x: i32, y: i32, z: i32, s: i32, high: bool) -> bool {
    let (cx, cy, cz) = (x.div_euclid(4), y.div_euclid(4), z.div_euclid(4));
    let k = cx.wrapping_mul(92821) ^ cy.wrapping_mul(68917);
    if hash2(k, cz, s + 560) >= if high { 0.022 } else { 0.01 } {
        return false;
    }
    let mid = Vec3::new(
        cx as f32 * 4.0 + 0.5 + 3.0 * hash2(k, cz, s + 561),
        cy as f32 * 4.0 + 0.5 + 3.0 * hash2(k, cz, s + 562),
        cz as f32 * 4.0 + 0.5 + 3.0 * hash2(k, cz, s + 563),
    );
    mid.distance(Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5)) < 1.25 + 0.5 * hash2(k, cz, s + 564)
}

/// What a column's ground is made of from its top down to the bedrock.
fn lay(a: &mut Area, seed: u32, x: i32, z: i32, h: i32, slope: i32, b: Biome, from: i32) {
    let s = salt(seed);
    let h = h.clamp(MIN_Y + 2, WY - 8);
    let high = b == Biome::Glare && mesa(x, z, s, h);
    for y in from.max(MIN_Y)..=h {
        let depth = h - y;
        let id = if y == MIN_Y || (y < MIN_Y + 4 && hash2(x ^ (y * 7919), z, s + 300) < 0.75 - (y - MIN_Y) as f32 * 0.22) {
            BEDROCK
        } else if h < SEA && depth < 3 {
            // the floors of pools
            if h >= SEA - 2 && b != Biome::LongNight { SAND } else { GRAVEL }
        } else {
            match b {
                Biome::Glare => {
                    if depth == 0 && !high {
                        SALT_CRUST
                    } else if y > SEA - 36 {
                        if sunstone(x, y, z, s, high) { SUNSTONE_ORE } else { GLARESTONE }
                    } else {
                        DUSKSTONE
                    }
                }
                Biome::Gold | Biome::Gloaming => {
                    if depth == 0 && slope < 3 {
                        if b == Biome::Gold { DUSK_GRASS } else { GLOAM_GRASS }
                    } else if depth < 4 && slope < 3 {
                        DIRT
                    } else {
                        DUSKSTONE
                    }
                }
                _ => {
                    if depth == 0 && slope < 4 {
                        RIME
                    } else {
                        DUSKSTONE
                    }
                }
            }
        };
        a.put(x, y, z, id);
    }
    // still pools, frozen over in the Long Night
    for y in h + 1..=SEA {
        a.put(x, y, z, if y == SEA && b == Biome::LongNight { ICE } else { WATER });
    }
}

/// A duskwood: a short dark trunk leaning a little, under a broad, flat
/// crown of copper leaves, with ember fruit hanging beneath it.
fn duskwood(a: &mut Area, x: i32, y0: i32, z: i32, r: &mut Rng) {
    let tall = 4 + (r.next() * 3.0) as i32;
    let lean = IVec2::new((r.next() * 3.0) as i32 - 1, (r.next() * 3.0) as i32 - 1);
    let mut top = IVec3::new(x, y0, z);
    for i in 0..tall {
        if i == tall / 2 + 1 {
            top.x += lean.x;
            top.z += lean.y;
        }
        top.y = y0 + i;
        if matches!(a.get(top.x, top.y, top.z), AIR | DUSKWOOD_LEAVES | SUNREED) {
            a.put(top.x, top.y, top.z, DUSKWOOD_LOG);
        }
    }
    let rx = 3 + (r.next() * 2.0) as i32;
    let rz = 3 + (r.next() * 2.0) as i32;
    let cy = top.y + 1;
    for dy in -1..=1 {
        for dz in -rz..=rz {
            for dx in -rx..=rx {
                let k = (dx * dx) as f32 / (rx * rx) as f32 + (dz * dz) as f32 / (rz * rz) as f32 + if dy == 1 { 0.45 } else if dy == -1 { 0.2 } else { 0.0 };
                if k > 1.0 - r.next() * 0.2 {
                    continue;
                }
                let p = IVec3::new(top.x + dx, cy + dy, top.z + dz);
                if a.get(p.x, p.y, p.z) == AIR {
                    a.put(p.x, p.y, p.z, DUSKWOOD_LEAVES);
                }
            }
        }
    }
    // the fruit, under the crown's rim where nothing's in the way
    for _ in 0..3 + (r.next() * 3.0) as i32 {
        let (dx, dz) = ((r.next() * (2 * rx - 1) as f32) as i32 - rx + 1, (r.next() * (2 * rz - 1) as f32) as i32 - rz + 1);
        let p = IVec3::new(top.x + dx, cy - 2, top.z + dz);
        if a.get(p.x, p.y + 1, p.z) == DUSKWOOD_LEAVES && a.get(p.x, p.y, p.z) == AIR {
            a.put(p.x, p.y, p.z, EMBER_FRUIT);
        }
    }
}

/// A nightglass spire: a black shard of glass out of the frost, tapering to
/// a point and leaning a little, with starglass at its foot.
fn spire(a: &mut Area, x: i32, y0: i32, z: i32, r: &mut Rng) {
    let tall = 5 + (r.next() * r.next() * 13.0) as i32;
    let wide = if tall > 11 { 2 } else { 1 };
    let lean = Vec2::new(r.next() - 0.5, r.next() - 0.5) * 0.35;
    for i in -2..tall {
        let f = (i.max(0)) as f32 / tall as f32;
        let r_here = wide as f32 * (1.0 - f) + 0.45;
        let c = Vec2::new(x as f32, z as f32) + lean * i.max(0) as f32;
        let n = r_here.ceil() as i32;
        for dz in -n..=n {
            for dx in -n..=n {
                let p = IVec2::new(c.x.round() as i32 + dx, c.y.round() as i32 + dz);
                if Vec2::new(p.x as f32, p.y as f32).distance(c) <= r_here {
                    a.put(p.x, y0 + i, p.y, NIGHTGLASS);
                }
            }
        }
    }
    for _ in 0..2 + (r.next() * 3.0) as i32 {
        let (dx, dz) = ((r.next() * 5.0) as i32 - 2, (r.next() * 5.0) as i32 - 2);
        let (px, pz) = (x + dx * 1 + dx.signum() * wide, z + dz + dz.signum() * wide);
        let top = a.top(px, pz);
        if a.get(px, top, pz) == RIME && a.get(px, top + 1, pz) == AIR {
            a.put(px, top + 1, pz, STARGLASS);
        }
    }
}

/// A ring of standing stones: eight duskstone pillars round a flat stone,
/// left by whoever came through before.
fn ring(a: &mut Area, x: i32, y0: i32, z: i32, r: &mut Rng) {
    let rad = 5.0 + r.next() * 1.5;
    for k in 0..8 {
        let ang = k as f32 / 8.0 * TAU + r.next() * 0.15;
        let (px, pz) = (x + (ang.cos() * rad).round() as i32, z + (ang.sin() * rad).round() as i32);
        let foot = a.top(px, pz);
        // the odd one has fallen
        if r.next() < 0.15 {
            continue;
        }
        let tall = 2 + (r.next() * 3.0) as i32;
        for y in 1..=tall {
            a.put(px, foot + y, pz, if y == tall && r.next() < 0.5 { DUSKSTONE_BRICKS } else { DUSKSTONE });
        }
    }
    for dz in -1..=1 {
        for dx in -1..=1 {
            if dx * dz == 0 {
                a.put(x + dx, y0, z + dz, DUSKSTONE_BRICKS);
            }
        }
    }
}

/// What stands on a grid cell of `cell` blocks, from its seed: whether
/// anything does, and where in the cell its foot is.
fn feature(x0: i32, z0: i32, cell: i32, chance: f32, s: i32) -> Option<IVec2> {
    let (cx, cz) = (x0.div_euclid(cell), z0.div_euclid(cell));
    (hash2(cx, cz, s) < chance).then(|| IVec2::new(cx * cell + (hash2(cx, cz, s + 1) * (cell - 2) as f32) as i32 + 1, cz * cell + (hash2(cx, cz, s + 2) * (cell - 2) as f32) as i32 + 1))
}

/// A column of the Long Dusk.
pub fn column(seed: u32, key: IVec2) -> Column {
    make(seed, key).column(key)
}

/// Lays out a column with the margin round it that what stands over its
/// edges reaches in from.
fn make(seed: u32, key: IVec2) -> Area {
    let s = salt(seed);
    let (x0, z0) = (key.x * CHUNK, key.y * CHUNK);
    let (ax, az, w, d) = (x0 - MARGIN, z0 - MARGIN, CHUNK + 2 * MARGIN, CHUNK + 2 * MARGIN);
    let hw = w + 2;
    let hs: Vec<i32> = (0..hw * (d + 2)).map(|i| height(seed, (ax - 1 + i % hw) as f32, (az - 1 + i / hw) as f32).floor() as i32).collect();
    let h_at = |x: i32, z: i32| hs[((z - az + 1) * hw + (x - ax + 1)) as usize];
    let mut a = Area::new(ax, az, w, d);
    let mut biomes = vec![Biome::Gold; (w * d) as usize];
    for z in az..az + d {
        for x in ax..ax + w {
            let h = h_at(x, z);
            let slope = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dz)| (h_at(x + dx, z + dz) - h).abs()).max().unwrap();
            let b = biome(seed, x as f32, z as f32);
            biomes[((z - az) * w + (x - ax)) as usize] = b;
            let inside = x >= x0 && x < x0 + CHUNK && z >= z0 && z < z0 + CHUNK;
            lay(&mut a, seed, x, z, h, slope, b, if inside { MIN_Y } else { h - 4 });
        }
    }
    let biome_of = |x: i32, z: i32| biomes[((z - az) * w + (x - ax)) as usize];
    // what stands up over the ground: each from its own seed, found on its
    // grid cell, so it's the same whichever column it's laid out in
    let stands = |cell: i32, chance: f32, salt: i32| {
        let mut out = vec![];
        for cz in (az - cell).div_euclid(cell)..=(az + d).div_euclid(cell) {
            for cx in (ax - cell).div_euclid(cell)..=(ax + w).div_euclid(cell) {
                if let Some(p) = feature(cx * cell, cz * cell, cell, chance, salt) {
                    if p.x >= ax && p.x < ax + w && p.y >= az && p.y < az + d {
                        out.push(p);
                    }
                }
            }
        }
        out
    };
    for p in stands(96, 0.3, s + 570) {
        let h = h_at(p.x, p.y);
        if biome_of(p.x, p.y) == Biome::Gold && h > SEA + 1 && a.get(p.x, h, p.y) == DUSK_GRASS {
            ring(&mut a, p.x, h, p.y, &mut Rng::new((hash2(p.x, p.y, s + 571) * 4e9) as u32));
        }
    }
    for p in stands(7, 0.22, s + 580) {
        let (h, b) = (h_at(p.x, p.y), biome_of(p.x, p.y));
        let chance = match b {
            Biome::Gold => 1.0,
            Biome::Gloaming => 0.25,
            _ => 0.0,
        };
        let ground = a.get(p.x, h, p.y);
        if hash2(p.x, p.y, s + 581) < chance && matches!(ground, DUSK_GRASS | GLOAM_GRASS) && a.get(p.x, h + 1, p.y) == AIR {
            duskwood(&mut a, p.x, h + 1, p.y, &mut Rng::new((hash2(p.x, p.y, s + 582) * 4e9) as u32));
        }
    }
    for p in stands(9, 0.3, s + 590) {
        let (h, b) = (h_at(p.x, p.y), biome_of(p.x, p.y));
        if b == Biome::LongNight && a.get(p.x, h, p.y) == RIME {
            spire(&mut a, p.x, h + 1, p.y, &mut Rng::new((hash2(p.x, p.y, s + 591) * 4e9) as u32));
        }
    }
    // what grows on the column's own ground
    for z in z0..z0 + CHUNK {
        for x in x0..x0 + CHUNK {
            let h = h_at(x, z);
            let b = biome_of(x, z);
            let top = a.get(x, h, z);
            if a.get(x, h + 1, z) != AIR {
                continue;
            }
            let v = hash2(x, z, s + 600);
            let by_water = [(1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)].iter().any(|(dx, dz)| h_at(x + dx, z + dz) < SEA);
            let patch = fbm(x as f32 / 9.0, z as f32 / 9.0, s + 601, 3);
            let id = match (b, top) {
                (Biome::Gold, DUSK_GRASS) => {
                    if by_water && v < 0.3 {
                        Some(LAMP_LILY)
                    } else if v < 0.12 + 0.3 * smooth(0.45, 0.7, patch) {
                        Some(SUNREED)
                    } else {
                        None
                    }
                }
                (Biome::Gloaming, GLOAM_GRASS) => {
                    if v < if by_water { 0.35 } else { 0.03 + 0.12 * smooth(0.55, 0.75, patch) } {
                        Some(LAMP_LILY)
                    } else if v < 0.4 && v > 0.36 {
                        Some(SUNREED)
                    } else if v > 0.997 {
                        Some(STARGLASS)
                    } else {
                        None
                    }
                }
                (Biome::LongNight, RIME) => (v < 0.012 + 0.03 * smooth(0.6, 0.8, patch)).then_some(STARGLASS),
                (Biome::Glare, SALT_CRUST) => (v < 0.004).then_some(DRY_BUSH),
                _ => None,
            };
            if let Some(id) = id {
                a.put(x, h + 1, z, id);
            }
        }
    }
    a
}

/// How much duskwood covers a spot and how high its crown stands, for the
/// far land (`render::far`), as `wild::tree_cover` says for the wild's.
pub fn tree_cover(seed: u32, x: f32, z: f32) -> (f32, f32) {
    match biome(seed, x, z) {
        Biome::Gold => (0.22, 7.0),
        Biome::Gloaming => (0.06, 7.0),
        _ => (0.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{key_of, Place};

    #[test]
    fn the_long_dusk_runs_from_the_glare_to_the_long_night_past_a_gap() {
        let seed = crate::SEED;
        // nobody walks across: the gap is never made, the Long Dusk is
        assert!(in_gap(X0 - 1) && in_gap(GAP) && !in_gap(GAP - 1) && !in_gap(X0));
        assert_eq!(Place::of(X0 - 200), Place::Home);
        assert_eq!(Place::of(X0), Place::Dusk);
        let mut v = crate::world::Voxels::empty(seed);
        v.ensure(key_of(X0 - 40, 0));
        assert!(!v.has(key_of(X0 - 40, 0)), "the gap stays unmade");
        v.ensure(key_of(X0 + 40, 0));
        assert!(v.has(key_of(X0 + 40, 0)), "the Long Dusk is made");
        // its four lands, west to east, under a sun that stands still
        let lands: Vec<Biome> = (0..40).map(|i| biome(seed, (X0 + 100 + i * 230) as f32, 0.0)).collect();
        for b in [Biome::Glare, Biome::Gold, Biome::Gloaming, Biome::LongNight] {
            assert!(lands.contains(&b), "no {} anywhere", b.name());
        }
        let first = |b: Biome| lands.iter().position(|l| *l == b).unwrap();
        assert!(first(Biome::Glare) < first(Biome::Gold) && first(Biome::Gold) < first(Biome::Gloaming) && first(Biome::Gloaming) < first(Biome::LongNight));
        let light = |x: f32| crate::render::Clock::at(sky_time(x)).daylight();
        assert!(light(22_000.0) > 0.9, "the Glare is bright: {}", light(22_000.0));
        assert!(light(24_700.0) > 0.2, "the Gold is lit: {}", light(24_700.0));
        assert!(light(28_000.0) < 0.1, "the Long Night is dark: {}", light(28_000.0));
        assert!(sun_degrees(22_000.0) > sun_degrees(24_700.0) && sun_degrees(24_700.0) > sun_degrees(28_000.0));
        // the Gloaming keeps the sun's afterglow (it lights the sky down to
        // 2.9 degrees under), and the Long Night is past it wherever its frost begins
        for x in [25_300.0, 25_700.0, 26_000.0] {
            let d = sun_degrees(x);
            assert!(d < 0.0 && d > -2.86, "the Gloaming's sun just under the horizon at {x}: {d}");
        }
        assert!(sun_degrees(26_150.0) <= -2.8 && light(26_150.0) < 0.1, "dark from the frost's nearest edge");
        // and no jumps along the way
        let mut x = 21_000.0;
        while x < 30_000.0 {
            assert!((sun_degrees(x + 10.0) - sun_degrees(x)).abs() < 0.6, "the sun drops smoothly at {x}");
            x += 10.0;
        }
    }

    #[test]
    fn long_dusk_columns_are_its_own_and_join_up_at_their_edges() {
        let seed = crate::SEED;
        let mut found = std::collections::HashSet::new();
        for x in [21_000, 22_400, 24_400, 24_800, 25_700, 27_400, 28_600] {
            for zi in 0..3 {
                let k = key_of(x, zi * 1900 - 1900);
                let c = column(seed, k);
                for y in MIN_Y..WY {
                    for z in 0..CHUNK {
                        for x in 0..CHUNK {
                            found.insert(c.get(x, y, z));
                        }
                    }
                }
                // made twice, the same
                let again = column(seed, k);
                assert!((MIN_Y..WY).all(|y| (0..CHUNK).all(|z| (0..CHUNK).all(|x| c.get(x, y, z) == again.get(x, y, z)))));
                // what reaches over the east edge is the same seen from either side
                let a = make(seed, k);
                let east = column(seed, k + IVec2::X);
                let x0 = (k.x + 1) * CHUNK;
                for z in 0..CHUNK {
                    for dx in 0..6 {
                        // the margin is laid from a little under the ground
                        let h = height(seed, (x0 + dx) as f32, (k.y * CHUNK + z) as f32).floor() as i32;
                        for y in h - 4..WY {
                            let (here, there) = (a.get(x0 + dx, y, k.y * CHUNK + z), east.get(dx, y, z));
                            // plants stand in one cell, laid in their own column only
                            if here == AIR && [DRY_BUSH, SUNREED, LAMP_LILY, STARGLASS].contains(&there) && y == h + 1 {
                                continue;
                            }
                            assert_eq!(here, there, "column {k} east edge at {dx}, {y}, {z}");
                        }
                    }
                }
            }
        }
        for (b, what) in [
            (DUSK_GRASS, "dusk grass"), (GLOAM_GRASS, "gloam grass"), (RIME, "rime"), (SALT_CRUST, "salt"), (DUSKSTONE, "duskstone"),
            (GLARESTONE, "glarestone"), (DUSKWOOD_LOG, "duskwood"), (DUSKWOOD_LEAVES, "duskwood leaves"), (EMBER_FRUIT, "ember pods"),
        ] {
            assert!(found.contains(&b), "no {what}");
        }
        assert!(!found.contains(&GRASS) && !found.contains(&STONE), "none of home's grass or stone");
    }
}
