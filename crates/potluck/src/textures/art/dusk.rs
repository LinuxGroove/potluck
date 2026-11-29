//! The Long Dusk's ground and stone (`world::dusk`): the Gold's amber
//! grass, the Gloaming's violet grass, the Long Night's frost over dark
//! soil, the Glare's salt crust over banded glarestone, the duskstone under
//! them all, sunstone glowing in the glarestone, black nightglass, and
//! duskwood. Painted like the rest (`art.rs`): the grasses as the island's
//! grass is, from palettes of their own.

use super::*;

const DUSK_GRASS: &[u32] = &[0x4a2c10, 0x643c14, 0x80521a, 0x9c6a22, 0xb6822c, 0xcc9a3a, 0xe0b44e];
const GLOAM_GRASS: &[u32] = &[0x221a3e, 0x2e2452, 0x3b2f68, 0x4a3d7e, 0x5c4f93, 0x7064a8, 0x887cbc];
const NIGHT_SOIL: &[u32] = &[0x0b0c14, 0x12141f, 0x1a1d2b, 0x232738, 0x2d3246];
const FROST: &[u32] = &[0x5c7194, 0x7d93b6, 0xa2b8d6, 0xc8d8ee, 0xe8f0fb];
const SALT: &[u32] = &[0x9a938a, 0xb2aca2, 0xc8c2b8, 0xdad5cc, 0xe9e5de, 0xf5f3ee];
const DUSKSTONE: &[u32] = &[0x29232d, 0x37303d, 0x463e4d, 0x574d5e, 0x695e70, 0x7c7082, 0x8f8394];
const GLARESTONE: &[u32] = &[0x87675a, 0x9f7d6c, 0xb59381, 0xc8a895, 0xd8bdaa, 0xe6d1c0, 0xf0e2d6];
// glows where red and green add to more than 300 (`ores.rs`): the rock
// round it stops short of that
const SUNSTONE_ROCK: &[u32] = &[0x87675a, 0x9f7d6c, 0xb59381, 0xc0a08c];
const SUNSTONE: &[u32] = &[0x6a2806, 0x98400c, 0xc86014, 0xee8a22, 0xffb240, 0xffd67c, 0xfff2c4];
const NIGHTGLASS: &[u32] = &[0x060509, 0x0d0b14, 0x161321, 0x201b30, 0x2c2544, 0x3c335c, 0x564a80];
const DUSKWOOD_BARK: &[u32] = &[0x1a1013, 0x28191c, 0x372326, 0x472d30, 0x58393b, 0x6a4747];
const DUSKWOOD_RING: &[u32] = &[0x86563a, 0x9c6846, 0xb07a54, 0xc28c62, 0xd29e72, 0xe0b084];
pub(super) const DUSKWOOD_PLANK: &[u32] = &[0x4a2218, 0x632f20, 0x7a3d2a, 0x904c34, 0xa35c40, 0xb46c4d, 0xc37c5c];
const DUSK_MORTAR: &[u32] = &[0x17131a, 0x201a24, 0x2b2430];

/// Grass seen from above, in `pal`: soft mottling with blades lying across
/// it, as the island's is (`grass_top`).
fn grass_top_in(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let low = fbm(x, y, 4, 2, s);
        let mid = fbm(x, y, 8, 2, s ^ 1);
        px(0, 0.42 + 0.55 * (low - 0.5) + 0.35 * (mid - 0.5), 0.3 + 0.4 * low + 0.2 * mid, 0.9)
    });
    for _ in 0..190 {
        let p = Vec2::new(a.r.next() * 64.0, a.r.next() * 64.0);
        let d = Vec2::from_angle(-1.9 + a.r.next() * 0.8 + if a.r.next() < 0.3 { 3.14 } else { 0.0 }) * (2.0 + a.r.next() * 3.5);
        let lift = 0.15 + a.r.next() * 0.22;
        a.line(p + Vec2::new(1.0, 1.0), p + d + Vec2::new(1.0, 1.0), |_, q| {
            q.t -= 0.12;
            q.h -= 0.05;
        });
        a.line(p, p + d, |f, q| {
            q.t += lift * (0.5 + f);
            q.h = (q.h + 0.25).min(1.0);
        });
    }
    a.finish(2.0, 0.5)
}

/// Soil under a cap of grass in `pal`, hanging over its top edge.
fn grass_side_in(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of("dirt2");
    let g = seed_of(name);
    let mut a = Art::new(name, &[DIRT, PEBBLE, pal]);
    let edge: Vec<f32> = (0..N).map(|x| 8.0 + 5.0 * vn(x as f32, 0.0, 8, 1, g ^ 21) + if hash(x, 0, g ^ 22) < 0.3 { 2.0 + 6.0 * hash(x, 1, g) } else { 0.0 }).collect();
    a.fill(|x, y, _| {
        let e = edge[x as usize];
        if y < e {
            let m = fbm(x, y, 8, 2, g ^ 1);
            return px(2, 0.62 + 0.3 * (m - 0.5) - 0.45 * (y / e).powf(1.5), 0.85 - 0.3 * (y / e), 0.9);
        }
        let mut p = dirt_px(x, y, s);
        if y < e + 2.0 {
            p.t -= 0.35;
            p.h *= 0.6;
        }
        p
    });
    a.finish(2.5, 0.6)
}

/// Rime from above: dark soil furred with frost, thickest in feathery
/// patches, with the odd bright crystal.
fn rime() -> Tex {
    let s = seed_of("rime");
    let mut a = Art::new("rime", &[NIGHT_SOIL, FROST]);
    a.fill(|x, y, _| {
        let lump = fbm(x, y, 6, 3, s);
        let fur = fbm(x, y, 16, 2, s ^ 3);
        let frost = lump * 0.6 + fur * 0.4;
        if frost > 0.47 {
            let t = 0.2 + 0.9 * (frost - 0.47) + if hash(x as i32, y as i32, s ^ 9) > 0.97 { 0.4 } else { 0.0 };
            return px(1, t, 0.55 + 0.4 * frost, 0.5);
        }
        px(0, 0.3 + 0.6 * (lump - 0.3), 0.2 + 0.3 * lump, 0.95)
    });
    a.finish(2.0, 0.7)
}

/// Rime's side: dark soil with a fringe of frost along the top.
fn rime_side() -> Tex {
    let s = seed_of("rime_side");
    let mut a = Art::new("rime_side", &[NIGHT_SOIL, FROST]);
    let edge: Vec<f32> = (0..N).map(|x| 5.0 + 4.0 * vn(x as f32, 0.0, 8, 1, s ^ 2) + if hash(x, 0, s) < 0.25 { 3.0 } else { 0.0 }).collect();
    a.fill(|x, y, _| {
        let m = fbm(x, y, 6, 3, s);
        if y < edge[x as usize] {
            return px(1, 0.55 + 0.4 * (m - 0.5) - 0.3 * (y / edge[x as usize]), 0.8, 0.5);
        }
        let speck = hash(x as i32, y as i32, s ^ 5);
        let t = 0.35 + 0.5 * (m - 0.5) + if speck > 0.985 { 0.4 } else { 0.0 };
        px(0, t, 0.3 + 0.3 * m, 0.95)
    });
    a.finish(2.2, 0.7)
}

/// Salt crust: white, cracked into plates whose edges curl up a little,
/// as a dry salt pan's do.
fn salt() -> Tex {
    let s = seed_of("salt");
    let mut a = Art::new("salt", &[SALT]);
    a.fill(|x, y, _| {
        let c = cell(x, y, 3, 3, 0.85, s);
        let m = fbm(x, y, 8, 2, s ^ 4);
        let mut t = 0.62 + 0.1 * (c.rand(1) - 0.5) + 0.25 * (m - 0.5);
        let mut h = 0.5 + 0.2 * m;
        if c.edge < 1.0 {
            // the crack between plates, in shade
            t = 0.15;
            h = 0.1;
        } else if c.edge < 2.5 {
            // its curled-up lip, catching the light
            t += 0.22;
            h += 0.3;
        }
        px(0, t, h, 0.85)
    });
    a.finish(2.0, 0.8)
}

/// Salt crust's side: a white cap over the glarestone under it.
fn salt_side() -> Tex {
    let s = seed_of("salt_side");
    let mut a = Art::new("salt_side", &[GLARESTONE, SALT]);
    let edge: Vec<f32> = (0..N).map(|x| 7.0 + 3.0 * vn(x as f32, 0.0, 6, 1, s ^ 2)).collect();
    a.fill(|x, y, _| {
        let m = fbm(x, y, 6, 2, s);
        if y < edge[x as usize] {
            return px(1, 0.75 + 0.2 * (m - 0.5) - 0.2 * (y / edge[x as usize]), 0.7, 0.85);
        }
        let band = ((y + 4.0 * fbm(x, y, 2, 2, s ^ 7)) / 9.0).floor();
        px(0, 0.45 + 0.25 * (hash(band as i32, 0, s) - 0.5) + 0.3 * (m - 0.5), 0.4 + 0.3 * m, 0.85)
    });
    a.finish(2.2, 0.8)
}

/// Duskstone: rock a little warmer and darker than the island's, in big
/// plates, with pale flecks.
fn duskstone() -> Tex {
    let s = seed_of("duskstone");
    let mut a = Art::new("duskstone", &[DUSKSTONE]);
    a.fill(|x, y, _| {
        let mut p = stone_px(x, y, s);
        if hash(x as i32, y as i32, s ^ 71) < 0.02 {
            p.t += 0.25;
        }
        p
    });
    a.finish(2.2, 0.9)
}

/// Glarestone: pale rose and cream in bands, as wind-cut cliffs show them.
fn glarestone() -> Tex {
    let s = seed_of("glarestone");
    let mut a = Art::new("glarestone", &[GLARESTONE]);
    a.fill(|x, y, _| {
        let bend = 4.0 * fbm(x, y, 2, 2, s ^ 3);
        let band = ((y + bend) / 8.0).floor();
        let within = ((y + bend) / 8.0).fract();
        let m = fbm(x, y, 8, 3, s);
        let mut t = 0.5 + 0.35 * (hash(band as i32, 0, s) - 0.5) + 0.3 * (m - 0.5);
        let mut h = 0.5 + 0.3 * m;
        if within < 0.12 {
            t -= 0.18;
            h = 0.2;
        }
        if hash(x as i32, y as i32, s ^ 11) < 0.02 {
            t += 0.2;
        }
        px(0, t, h, 0.8)
    });
    a.finish(2.4, 0.9)
}

/// Glarestone cut across: its bands seen from above, as fine ripples.
fn glarestone_top() -> Tex {
    let s = seed_of("glarestone_top");
    let mut a = Art::new("glarestone_top", &[GLARESTONE]);
    a.fill(|x, y, _| {
        let m = fbm(x, y, 4, 3, s);
        let w = (std::f32::consts::TAU * (x / 14.0 + 1.4 * fbm(x, y, 2, 2, s ^ 4))).sin();
        px(0, 0.55 + 0.3 * (m - 0.5) + 0.08 * w, 0.5 + 0.1 * w, 0.85)
    });
    a.finish(1.8, 0.7)
}

/// Sunstone in glarestone: knots of it, orange and gold, glowing.
fn ore_sunstone() -> Tex {
    let s = seed_of("ore_sunstone");
    let rock = seed_of("glarestone");
    let mut a = Art::new("ore_sunstone", &[SUNSTONE_ROCK, SUNSTONE]);
    a.fill(|x, y, _| {
        let bend = 4.0 * fbm(x, y, 2, 2, rock ^ 3);
        let band = ((y + bend) / 8.0).floor();
        let m = fbm(x, y, 8, 3, rock);
        let base = px(0, 0.45 + 0.35 * (hash(band as i32, 0, rock) - 0.5) + 0.3 * (m - 0.5), 0.45 + 0.3 * m, 0.85);
        let c = cell(x, y, 5, 5, 0.8, s);
        if c.rand(1) >= 0.6 {
            return base;
        }
        let r = 4.8 * (0.7 + 0.6 * c.rand(2)) * (0.75 + 0.5 * fbm(x, y, 8, 2, s ^ 5));
        if c.d > r {
            return base;
        }
        let d = c.d / r;
        if d > 0.86 {
            return Px { pal: 1, t: 0.05, h: 0.45, rough: 0.6, alpha: 1.0 };
        }
        let sparkle = if hash(x as i32, y as i32, s ^ 41) > 0.93 { 0.35 } else { 0.0 };
        Px { pal: 1, t: 0.4 + 0.5 * (1.0 - d) + sparkle, h: 0.6 + 0.35 * (1.0 - d * d), rough: 0.35, alpha: 1.0 }
    });
    let mut t = a.finish(2.0, 0.9);
    t.glow = true;
    t
}

/// Nightglass: black glass in broad facets, each with a faint violet
/// sheen along one edge.
fn nightglass() -> Tex {
    let s = seed_of("nightglass");
    let mut a = Art::new("nightglass", &[NIGHTGLASS]);
    a.fill(|x, y, _| {
        let c = cell(x, y, 3, 3, 0.9, s);
        let ang = c.rand(3) * std::f32::consts::TAU;
        let sheen = ((x * ang.cos() + y * ang.sin()) / 9.0).fract();
        let mut t = 0.2 + 0.2 * c.rand(1) + 0.5 * smooth(0.75, 1.0, sheen);
        if c.edge < 0.9 {
            t = 0.55;
        }
        px(0, t, 0.4 + 0.3 * c.rand(2), 0.15)
    });
    a.finish(1.6, 0.5)
}

/// Every tile of the Long Dusk's ground, stone and wood.
pub(super) fn tiles() -> Vec<(&'static str, Tex)> {
    vec![
        ("dusk_grass_top", grass_top_in("dusk_grass_top", DUSK_GRASS)),
        ("dusk_grass_side", grass_side_in("dusk_grass_side", DUSK_GRASS)),
        ("gloam_grass_top", grass_top_in("gloam_grass_top", GLOAM_GRASS)),
        ("gloam_grass_side", grass_side_in("gloam_grass_side", GLOAM_GRASS)),
        ("rime", rime()),
        ("rime_side", rime_side()),
        ("salt", salt()),
        ("salt_side", salt_side()),
        ("duskstone", duskstone()),
        ("glarestone", glarestone()),
        ("glarestone_top", glarestone_top()),
        ("ore_sunstone", ore_sunstone()),
        ("nightglass", nightglass()),
        ("duskwood_log_side", bark("duskwood_log_side", seed_of("duskwood_bark"), DUSKWOOD_BARK)),
        ("duskwood_log_top", rings("duskwood_log_top", seed_of("duskwood_rings"), DUSKWOOD_RING, DUSKWOOD_BARK)),
        ("duskwood_planks", boards("duskwood_planks", seed_of("duskwood_planks"), DUSKWOOD_PLANK)),
        ("duskstone_bricks", super::variety::bricks_in("duskstone_bricks", seed_of("duskstone_bricks"), DUSKSTONE, DUSK_MORTAR, 16, 16)),
    ]
}
