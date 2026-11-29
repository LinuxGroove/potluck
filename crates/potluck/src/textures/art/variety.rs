//! The woods, stones and colors added to fill out the building blocks:
//! each new log, plank and stone is painted with the same shapes as the
//! first ones (`bark`, `rings`, `boards`), or a few new ones (granite's
//! grains, marble's veins, basalt's columns, polished faces), from palettes
//! of its own. Dyed wool, plaster and the dyes themselves come in the
//! sixteen colors of `DYES`, and every wood has a door and a trapdoor.

use super::*;

/// A palette of `n` shades of one color, dark to light, with shadows a
/// little cooler and lights a little warmer, as the hand-picked ones are.
/// `spread` is how far the ends go from it (0.4 is about the others').
pub(super) fn shades(base: u32, n: usize, spread: f32) -> &'static [u32] {
    let c = hex(base);
    let out: Vec<u32> = (0..n)
        .map(|i| {
            let k = -1.0 + 2.0 * i as f32 / (n - 1) as f32;
            let f = 1.0 + k * spread;
            let warm = k * 9.0;
            let ch = |v: f32, w: f32| (v * f + w).clamp(0.0, 255.0).round() as u32;
            (ch(c[0], warm) << 16) | (ch(c[1], warm * 0.4) << 8) | ch(c[2], -warm)
        })
        .collect();
    Box::leak(out.into_boxed_slice())
}

// woods: bark, the sawn end's rings, and planks
const PINE_BARK: &[u32] = &[0x24130c, 0x351c12, 0x47271a, 0x5a3322, 0x6c402b, 0x7f4f36];
const PINE_RING: &[u32] = &[0x8a6a3c, 0xa07e49, 0xb69357, 0xc8a766, 0xd8b977, 0xe5c98a];
const PINE_PLANK: &[u32] = &[0x5a3c1e, 0x76522a, 0x8d6535, 0xa27841, 0xb58a4e, 0xc69c5d, 0xd5ad6d];
const BIRCH_RING: &[u32] = &[0xa6916c, 0xb9a47c, 0xcab78d, 0xd8c79d, 0xe4d5ae, 0xefe2c0];
const BIRCH_BARK: &[u32] = &[0x9d978a, 0xb4aea1, 0xc8c3b7, 0xd9d5cb, 0xe8e5dd, 0xf4f2ec];
const BIRCH_PLANK: &[u32] = &[0x7d6a48, 0x9a8559, 0xb19b6a, 0xc4ae7b, 0xd3bf8c, 0xdfcd9c, 0xe9dbad];
const MAPLE_BARK: &[u32] = &[0x2a2520, 0x3a332c, 0x4b4239, 0x5d5247, 0x6f6356, 0x837566];
const MAPLE_RING: &[u32] = &[0x9a6f55, 0xae8266, 0xc19578, 0xd1a78a, 0xdeb89c, 0xe9c8ad];
const MAPLE_PLANK: &[u32] = &[0x6b4232, 0x87563f, 0x9e684c, 0xb27a5a, 0xc38b69, 0xd29c79, 0xdeae8a];
const WILLOW_BARK: &[u32] = &[0x1f1f18, 0x2c2c22, 0x3b3a2d, 0x4b4938, 0x5c5944, 0x6e6a52];
const WILLOW_RING: &[u32] = &[0x8c8566, 0xa09877, 0xb3ab88, 0xc4bc99, 0xd3cbaa, 0xe0d9bb];
const WILLOW_PLANK: &[u32] = &[0x534c38, 0x6c6449, 0x817858, 0x958b67, 0xa79d77, 0xb8ae87, 0xc7be98];
const PALM_BARK: &[u32] = &[0x3a2c1c, 0x4f3d27, 0x655033, 0x7b6440, 0x91784f, 0xa68c60];
const PALM_RING: &[u32] = &[0x9d8458, 0xb19867, 0xc3aa78, 0xd2bb89, 0xdfca9a, 0xe9d7ab];
const PALM_PLANK: &[u32] = &[0x6e5228, 0x8b6a34, 0xa37f41, 0xb8924f, 0xcaa45e, 0xd9b56f, 0xe5c582];
const REDWOOD_BARK: &[u32] = &[0x2e130c, 0x441c11, 0x5b2717, 0x72331e, 0x893f26, 0x9e4d31];
const REDWOOD_RING: &[u32] = &[0x8a4a30, 0xa05a3b, 0xb46b48, 0xc57c57, 0xd38d67, 0xdf9e79];
const REDWOOD_PLANK: &[u32] = &[0x4c2016, 0x672d1d, 0x7e3a25, 0x93482e, 0xa65738, 0xb76743, 0xc6784f];

// stones
const STONE_GRAY: &[u32] = &[0x34373f, 0x464a53, 0x5a5e67, 0x6f747b, 0x868a90, 0x9ea1a5, 0xb5b7b8];
const SMOOTH: &[u32] = &[0x5b5f66, 0x6c7077, 0x7d8188, 0x8e9298, 0x9fa2a7, 0xb0b2b6];
const MORTAR_DARK: &[u32] = &[0x1f1f22, 0x2a2a2d, 0x37363a, 0x46443f];
const FELDSPAR: &[u32] = &[0x5e3a33, 0x7a4c41, 0x945e50, 0xab7060, 0xbf8371, 0xd09683];
const QUARTZ: &[u32] = &[0x5a5856, 0x76736f, 0x928e89, 0xaca8a2, 0xc4c0ba];
const MICA: &[u32] = &[0x141417, 0x1f1f24, 0x2c2c33, 0x3b3b44];
const MARBLE: &[u32] = &[0x9c9ea3, 0xb3b5b9, 0xc8c9cc, 0xd9dadc, 0xe7e7e8, 0xf3f2f0];
const VEIN: &[u32] = &[0x4f5560, 0x656b76, 0x7d838d, 0x969ba4];
const BASALT: &[u32] = &[0x18191c, 0x212327, 0x2b2d32, 0x36393f, 0x42454c, 0x4f535a];
const RED_SAND: &[u32] = &[0x8c4a24, 0x9f5a2e, 0xb06a39, 0xbf7a46, 0xcc8a55, 0xd89b66];
const RED_SANDSTONE: &[u32] = &[0x6b3418, 0x82421f, 0x985128, 0xab6033, 0xbb703f, 0xc9814e, 0xd59360];
const TERRACOTTA: &[u32] = &[0x6a3a2a, 0x7c4532, 0x8d503b, 0x9c5b44, 0xaa674e, 0xb7735a];

/// The sixteen colors dyes come in, as names and the color of their
/// middle shade: wool, plaster, rugs and the dyes themselves use them.
pub const DYES: [(&str, u32); 16] = [
    ("white", 0xe6e2d6),
    ("light_gray", 0xa3a4a6),
    ("gray", 0x5f6266),
    ("black", 0x26272b),
    ("brown", 0x7a5134),
    ("red", 0xae3934),
    ("orange", 0xd8782c),
    ("yellow", 0xd7a82f),
    ("lime", 0x84b83a),
    ("green", 0x4b6e2a),
    ("cyan", 0x2f8c92),
    ("light_blue", 0x5ea5d6),
    ("blue", 0x335693),
    ("purple", 0x7a3fa0),
    ("magenta", 0xb4479e),
    ("pink", 0xe58aa8),
];

/// Ring scars round a palm's trunk, a little aslant, with fibres between.
fn palm_bark(name: &str, s: u32, pal: &'static [u32]) -> Tex {
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let yy = y + 0.12 * x + 2.0 * (vn(x, y, 4, 2, s) - 0.5);
        let band = (yy / 8.0).floor() as i32;
        let within = yy.rem_euclid(8.0);
        let fibre = vn(x, y, 32, 4, s ^ 3);
        let m = fbm(x, y, 4, 2, s ^ 5);
        let mut t = 0.45 + 0.18 * (hash(band, 0, s) - 0.5) + 0.25 * (fibre - 0.5) + 0.15 * (m - 0.5);
        let mut h = 0.5 + 0.3 * smooth(1.0, 5.0, within);
        if within < 1.0 {
            t = 0.08 + 0.1 * m;
            h = 0.05;
        } else if within < 2.5 {
            t += 0.22;
            h += 0.2;
        } else if within > 6.5 {
            t -= 0.12;
        }
        px(0, t, h, 0.9)
    });
    a.finish(2.5, 1.0)
}

/// Bricks of a size in a running bond, set in dark mortar, each its own shade.
fn bricks(name: &str, s: u32, pal: &'static [u32], w: i32, h: i32) -> Tex {
    let mut a = Art::new(name, &[pal, MORTAR_DARK]);
    a.fill(|x, y, _| {
        let (xi, yi) = (x as i32, y as i32);
        let row = yi / h;
        let shift = (row % 2) * w / 2;
        let bx = (xi + shift).rem_euclid(w);
        let by = yi % h;
        let brick = hash((xi + shift).div_euclid(w).rem_euclid(N / w), row, s);
        let m = fbm(x, y, 8, 2, s ^ 1);
        if bx == 0 || by == 0 {
            return px(1, 0.4 + 0.3 * m, 0.0, 1.0);
        }
        let mut t = 0.52 + 0.24 * (brick - 0.5) + 0.25 * (m - 0.5);
        if bx == 1 || by == 1 {
            t += 0.14;
        } else if bx == w - 1 || by == h - 1 {
            t -= 0.14;
        }
        if hash(xi, yi, s ^ 4) < 0.035 {
            t -= 0.16;
        }
        px(0, t, 0.7 + 0.15 * m, 0.85)
    });
    a.finish(2.5, 0.7)
}

/// A polished face: a quiet mottle under a bevelled rim, one slab of it to
/// a block, so a wall of them reads as dressed stone.
fn polished(name: &str, s: u32, pals: &[&'static [u32]], grains: bool) -> Tex {
    let mut a = Art::new(name, pals);
    a.fill(|x, y, _| {
        let (xi, yi) = (x as i32, y as i32);
        let m = fbm(x, y, 4, 3, s);
        let mut pal = 0;
        let mut t = 0.55 + 0.2 * (m - 0.5);
        if grains {
            // granite polished shows its grains flat
            let c = cell(x, y, 10, 10, 0.95, s ^ 0x33);
            let k = c.rand(1);
            pal = if k < 0.55 { 0 } else if k < 0.85 { 1 } else { 2 };
            t = 0.5 + 0.3 * (c.rand(2) - 0.5) + 0.15 * (m - 0.5);
        }
        let mut h = 0.7;
        if xi == 0 || yi == 0 {
            t += 0.2;
            h = 0.9;
        } else if xi == N - 1 || yi == N - 1 {
            t -= 0.25;
            h = 0.2;
        } else if xi == 1 || yi == 1 {
            t += 0.08;
        }
        px(pal, t, h, 0.45 + 0.1 * m)
    });
    a.finish(1.5, 0.6)
}

/// Granite: grains of pink feldspar, gray quartz and black mica.
fn granite(name: &str, s: u32) -> Tex {
    let mut a = Art::new(name, &[FELDSPAR, QUARTZ, MICA]);
    a.fill(|x, y, _| {
        let c = cell(x, y, 12, 12, 0.95, s);
        let m = fbm(x, y, 4, 2, s ^ 2);
        let k = c.rand(1) + 0.2 * (m - 0.5);
        let pal = if k < 0.5 { 0 } else if k < 0.84 { 1 } else { 2 };
        let dome = smooth(0.0, 2.5, c.edge);
        px(pal, 0.4 + 0.35 * (c.rand(2) - 0.5) + 0.2 * (m - 0.5) + 0.12 * dome, 0.35 + 0.5 * dome, 0.8)
    });
    a.finish(2.0, 0.9)
}

/// Marble: white stone with soft gray veins running across it.
fn marble(name: &str, s: u32) -> Tex {
    let mut a = Art::new(name, &[MARBLE, VEIN]);
    a.fill(|x, y, _| {
        let m = fbm(x, y, 4, 3, s);
        let warp = 26.0 * fbm(x, y, 2, 3, s ^ 4);
        let v = ((x * 0.6 + y + warp) * std::f32::consts::TAU / 32.0).sin().abs();
        let fine = ((x - y * 0.4 + 18.0 * fbm(x, y, 4, 2, s ^ 9)) * std::f32::consts::TAU / 21.0).sin().abs();
        if v < 0.06 {
            return px(1, 0.35 + 0.4 * m, 0.45, 0.4);
        }
        if fine < 0.03 && fbm(x, y, 4, 2, s ^ 12) > 0.5 {
            return px(1, 0.7 + 0.3 * m, 0.5, 0.4);
        }
        px(0, 0.62 + 0.3 * (m - 0.5) - 0.12 * (1.0 - smooth(0.06, 0.3, v)), 0.55 + 0.1 * m, 0.4)
    });
    a.finish(1.0, 0.4)
}

/// Basalt from the side: columns standing in rows, with dark joints
/// between and the odd break across one.
fn basalt_side(name: &str, s: u32) -> Tex {
    let mut a = Art::new(name, &[BASALT]);
    a.fill(|x, y, _| {
        let wx = x + 1.5 * (vn(x, y, 2, 4, s) - 0.5);
        let col = (wx / 8.0).floor() as i32;
        let across = wx.rem_euclid(8.0);
        let m = fbm(x, y, 8, 2, s ^ 3);
        let cut = (hash(col.rem_euclid(8), 7, s) * 64.0) as i32;
        let mut t = 0.45 + 0.2 * (hash(col.rem_euclid(8), 0, s) - 0.5) + 0.25 * (m - 0.5);
        let mut h = 0.5 + 0.3 * smooth(0.0, 3.0, across.min(8.0 - across));
        if across < 1.0 || (y as i32 - cut).rem_euclid(N) == 0 {
            t = 0.05;
            h = 0.0;
        } else if across < 2.0 {
            t += 0.14;
        } else if across > 6.5 {
            t -= 0.12;
        }
        px(0, t, h, 0.8)
    });
    a.finish(2.5, 1.0)
}

/// Basalt from above: the columns' tops, five and six sided.
fn basalt_top(name: &str, s: u32) -> Tex {
    let mut a = Art::new(name, &[BASALT]);
    a.fill(|x, y, _| {
        let c = cell(x, y, 5, 5, 0.6, s);
        let m = fbm(x, y, 8, 2, s ^ 1);
        if c.edge < 1.1 {
            return px(0, 0.04, 0.0, 1.0);
        }
        let dome = smooth(1.1, 5.0, c.edge);
        px(0, 0.42 + 0.25 * (c.rand(1) - 0.5) + 0.2 * (m - 0.5) + 0.15 * dome, 0.3 + 0.6 * dome, 0.8)
    });
    a.finish(2.5, 1.2)
}

/// Fine sand in soft ripples (`sand`'s), in a color of its own.
fn grains(name: &str, s: u32, pal: &'static [u32]) -> Tex {
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let m = fbm(x, y, 4, 3, s);
        let w = (std::f32::consts::TAU * (y / 10.0 + 1.6 * fbm(x, y, 2, 2, s ^ 4))).sin();
        let mut t = 0.52 + 0.4 * (m - 0.5) + 0.08 * w;
        let k = hash(x as i32, y as i32, s ^ 8);
        if k < 0.03 {
            t -= 0.25;
        } else if k > 0.975 {
            t += 0.2;
        }
        px(0, t, 0.5 + 0.08 * w + 0.3 * (m - 0.5), 0.95)
    });
    a.finish(1.0, 0.5)
}

/// Rock in thick layers, worn soft along each one (sandstone's).
fn layers(name: &str, s: u32, pal: &'static [u32]) -> Tex {
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let wave = 2.0 * fbm(x, y, 2, 2, s);
        let band = ((y + wave) / 8.0).floor();
        let within = (y + wave).rem_euclid(8.0);
        let m = fbm(x, y, 8, 2, s ^ 1);
        let mut t = 0.55 + 0.25 * (hash(band as i32, 0, s) - 0.5) + 0.2 * (m - 0.5);
        if within < 1.0 && fbm(x, y, 4, 2, s ^ 7) > 0.45 {
            t -= 0.16;
        } else if within < 2.0 {
            t += 0.08;
        }
        if hash(x as i32, y as i32, s ^ 5) < 0.05 {
            t -= 0.15;
        }
        px(0, t, 0.5 + 0.3 * smooth(0.0, 3.0, within) + 0.1 * m, 0.92)
    });
    a.finish(2.0, 0.6)
}

/// A flat face of fine grain (a sandstone's top, fired clay).
fn flat(name: &str, s: u32, pal: &'static [u32], specks: f32) -> Tex {
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let m = fbm(x, y, 4, 3, s);
        let speck = hash(x as i32, y as i32, s ^ 2);
        let t = 0.55 + 0.25 * (m - 0.5) + if speck < specks { -0.16 } else if speck > 1.0 - specks * 0.7 { 0.12 } else { 0.0 };
        px(0, t, 0.5 + 0.2 * m, 0.92)
    });
    a.finish(1.5, 0.4)
}

/// Lime plaster, smoothed on with a trowel: broad soft sweeps, a fine
/// grain and the odd tiny pit.
fn plaster(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let sweep = fbm(x + 0.5 * y, y, 2, 3, s);
        let fine = vn(x, y, 32, 32, s ^ 3);
        let mut t = 0.55 + 0.22 * (sweep - 0.5) + 0.08 * (fine - 0.5);
        let mut h = 0.5 + 0.2 * sweep;
        if hash(x as i32, y as i32, s ^ 6) < 0.008 {
            t -= 0.2;
            h = 0.2;
        }
        px(0, t, h, 0.75)
    });
    a.finish(1.0, 0.3)
}

/// The woods' and stones' tiles.
pub(super) fn tiles() -> Vec<(&'static str, Tex)> {
    let mut v = vec![
        ("pine_log_side", bark("pine_log_side", seed_of("pine_bark"), PINE_BARK)),
        ("pine_log_top", rings("pine_log_top", seed_of("pine_rings"), PINE_RING, PINE_BARK)),
        ("pine_planks", boards("pine_planks", seed_of("pine_planks"), PINE_PLANK)),
        ("birch_log_top", rings("birch_log_top", seed_of("birch_rings"), BIRCH_RING, BIRCH_BARK)),
        ("birch_planks", boards("birch_planks", seed_of("birch_planks"), BIRCH_PLANK)),
        ("maple_log_side", bark("maple_log_side", seed_of("maple_bark"), MAPLE_BARK)),
        ("maple_log_top", rings("maple_log_top", seed_of("maple_rings"), MAPLE_RING, MAPLE_BARK)),
        ("maple_planks", boards("maple_planks", seed_of("maple_planks"), MAPLE_PLANK)),
        ("willow_log_side", bark("willow_log_side", seed_of("willow_bark"), WILLOW_BARK)),
        ("willow_log_top", rings("willow_log_top", seed_of("willow_rings"), WILLOW_RING, WILLOW_BARK)),
        ("willow_planks", boards("willow_planks", seed_of("willow_planks"), WILLOW_PLANK)),
        ("palm_log_side", palm_bark("palm_log_side", seed_of("palm_bark"), PALM_BARK)),
        ("palm_log_top", rings("palm_log_top", seed_of("palm_rings"), PALM_RING, PALM_BARK)),
        ("palm_planks", boards("palm_planks", seed_of("palm_planks"), PALM_PLANK)),
        ("redwood_log_side", bark("redwood_log_side", seed_of("redwood_bark"), REDWOOD_BARK)),
        ("redwood_log_top", rings("redwood_log_top", seed_of("redwood_rings"), REDWOOD_RING, REDWOOD_BARK)),
        ("redwood_planks", boards("redwood_planks", seed_of("redwood_planks"), REDWOOD_PLANK)),
        ("stone_bricks", bricks("stone_bricks", seed_of("stone_bricks"), STONE_GRAY, 32, 16)),
        ("smooth_stone", polished("smooth_stone", seed_of("smooth_stone"), &[SMOOTH], false)),
        ("granite", granite("granite", seed_of("granite"))),
        ("polished_granite", polished("polished_granite", seed_of("polished_granite"), &[FELDSPAR, QUARTZ, MICA], true)),
        ("marble", marble("marble", seed_of("marble"))),
        ("marble_bricks", bricks("marble_bricks", seed_of("marble_bricks"), MARBLE, 32, 16)),
        ("basalt_side", basalt_side("basalt_side", seed_of("basalt_side"))),
        ("basalt_top", basalt_top("basalt_top", seed_of("basalt_top"))),
        ("polished_basalt", polished("polished_basalt", seed_of("polished_basalt"), &[BASALT], false)),
        ("red_sand", grains("red_sand", seed_of("red_sand"), RED_SAND)),
        ("red_sandstone", layers("red_sandstone", seed_of("red_sandstone"), RED_SANDSTONE)),
        ("red_sandstone_top", flat("red_sandstone_top", seed_of("red_sandstone_top"), RED_SANDSTONE, 0.04)),
        ("terracotta", flat("terracotta", seed_of("terracotta"), TERRACOTTA, 0.015)),
    ];
    for (color, base) in DYES {
        let wool_name: &'static str = Box::leak(format!("wool_{color}").into_boxed_str());
        let plaster_name: &'static str = Box::leak(format!("plaster_{color}").into_boxed_str());
        // the first four wools keep their own hand-picked colors
        if !matches!(color, "red" | "blue" | "yellow" | "white") {
            v.push((wool_name, wool(wool_name, shades(base, 6, 0.42))));
        }
        v.push((plaster_name, plaster(plaster_name, shades(base, 6, 0.25))));
        let dye_name: &'static str = Box::leak(format!("dye_{color}").into_boxed_str());
        v.push((dye_name, dye(dye_name, shades(base, 6, 0.38))));
    }
    v.extend(hinged_tiles());
    v
}

const BOWL: &[u32] = &[0x2e1c10, 0x462c1a, 0x5e3c24, 0x774e30, 0x8f613e, 0xa6744e];
const LINE: &[u32] = &[0x121014, 0x1c1a1e];

/// A dye's icon: a little clay bowl heaped with its powder, lit from the
/// upper left, with an outline like the other items'.
fn dye(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal, BOWL, LINE]);
    a.fill(|x, y, _| {
        let (x, y) = (x + 0.5, y + 0.5);
        let rim = 36.0;
        // the bowl, a half ellipse under its rim
        let bx = (x - 32.0) / 22.0;
        if bx.abs() <= 1.0 && y >= rim && y <= rim + 16.0 * (1.0 - bx * bx).sqrt() {
            let down = (y - rim) / 16.0;
            let t = 0.7 - 0.3 * bx - 0.3 * down + if y < rim + 2.0 { 0.2 } else { 0.0 } + 0.08 * (vn(x, y, 8, 4, s) - 0.5);
            return Px { pal: 1, t: t.clamp(0.0, 1.0), h: 0.6, rough: 0.8, alpha: 1.0 };
        }
        // the powder, a mound over the rim
        let mx = (x - 32.0) / 19.0;
        if mx.abs() <= 1.0 {
            let top = rim - 13.0 * (1.0 - mx * mx).sqrt() + 2.0 * (vn(x, 0.0, 6, 1, s ^ 3) - 0.5);
            if y >= top && y < rim {
                let lit = 0.75 - 0.35 * mx - 0.25 * ((y - top) / (rim - top).max(1.0));
                let grain = 0.12 * (hash(x as i32, y as i32, s) - 0.5);
                return Px { pal: 0, t: (lit + grain).clamp(0.0, 1.0), h: 0.4, rough: 0.95, alpha: 1.0 };
            }
        }
        ores::clear()
    });
    ores::outline(&mut a, 2);
    a.finish(1.2, 0.5)
}

// doors' glass and iron
const PANE: &[u32] = &[0x3d5866, 0x557482, 0x6f8f9c, 0x8eabb5, 0xb3cbd2, 0xdbe9ec];
const IRON: &[u32] = &[0x1d1e21, 0x34363a, 0x55585d, 0x7c8086, 0xa9adb2];

/// A wooden door, one half of it: stiles up the sides and rails across in
/// the planks' palette, the grain running along each piece; the lower half
/// has a raised panel and the handle, the upper half a window of four
/// panes. The two halves meet at the middle rail.
fn door(name: &str, pal: &'static [u32], top: bool) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal, PANE, IRON]);
    a.fill(|x, y, _| {
        let (xi, yi) = (x as i32, y as i32);
        let stile = !(7..57).contains(&xi);
        // rails: the lower half's bottom and the middle rail's lower part,
        // the upper half's top and the middle rail's upper part
        let rail = if top { yi < 8 || yi >= 58 } else { yi >= 55 || yi < 6 };
        let grain_v = (x * 0.9 + 3.0 * fbm(x, y, 2, 2, s)).sin();
        let grain_h = (y * 0.9 + 3.0 * fbm(x, y, 2, 2, s ^ 4)).sin();
        if stile || rail {
            let g = if stile { grain_v } else { grain_h };
            let mut t = 0.5 + 0.1 * g + 0.08 * (vn(x, y, 8, 8, s ^ 2) - 0.5);
            // a dark line where pieces meet, a light one along their edges
            if xi == 6 || xi == 57 || (!stile && (yi == 7 || yi == 54 || yi == 6 || yi == 57)) {
                t = 0.08;
            } else if xi == 0 || xi == 63 {
                t -= 0.12;
            }
            // the handle, on the middle rail across from the hinge
            if !top && (49..55).contains(&xi) && (0..5).contains(&yi) {
                let edge = xi == 49 || xi == 54 || yi == 4;
                return px(2, if edge { 0.2 } else { 0.75 }, 0.95, 0.35);
            }
            return px(0, t, 0.75, 0.75);
        }
        if top {
            // four panes in a frame
            let mullion = (30..34).contains(&xi) || (30..34).contains(&yi);
            let frame = !(11..53).contains(&xi) || !(12..54).contains(&yi);
            if mullion || frame {
                let t = 0.42 + 0.08 * if mullion && (30..34).contains(&xi) { grain_v } else { grain_h };
                return px(0, if xi == 10 || yi == 11 { 0.12 } else { t }, 0.6, 0.75);
            }
            let shine = ((x + y) as i32 % 23) < 3 && (x - y).abs() < 30.0;
            let t = 0.35 + 0.3 * (1.0 - y / 64.0) + if shine { 0.35 } else { 0.0 };
            return px(1, t, 0.4, 0.15);
        }
        // the raised panel: a bevel round a flat field
        let (dx, dy) = ((xi - 7).min(56 - xi), (yi - 6).min(54 - yi));
        let d = dx.min(dy);
        let t = if d < 3 {
            if dx < dy { if xi < 32 { 0.3 } else { 0.62 } } else if yi < 30 { 0.66 } else { 0.28 }
        } else {
            0.48 + 0.1 * grain_v + 0.06 * (vn(x, y, 6, 6, s ^ 5) - 0.5)
        };
        px(0, t, if d < 3 { 0.45 + 0.05 * d as f32 } else { 0.62 }, 0.75)
    });
    a.finish(2.0, 0.6)
}

/// A trapdoor: a frame and a cross of boards with four square holes, and
/// an iron ring to lift it by.
fn trapdoor(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal, IRON]);
    a.fill(|x, y, _| {
        let (xi, yi) = (x as i32, y as i32);
        let frame = !(6..58).contains(&xi) || !(6..58).contains(&yi);
        let cross = (29..35).contains(&xi) || (29..35).contains(&yi);
        if frame || cross {
            let along = if (29..35).contains(&xi) && !frame { x } else { y };
            let g = (along * 0.9 + 3.0 * fbm(x, y, 2, 2, s)).sin();
            let mut t = 0.5 + 0.1 * g + 0.08 * (vn(x, y, 8, 8, s ^ 2) - 0.5);
            if xi == 5 || xi == 58 || yi == 5 || yi == 58 || (!frame && (xi == 28 || xi == 35 || yi == 28 || yi == 35)) {
                t = 0.1;
            }
            // the ring, near the edge across from the hinge
            let ring = Vec2::new(x - 31.5, y - 49.5).length();
            if !frame && (2.0..3.6).contains(&ring) {
                return px(1, 0.7, 0.95, 0.35);
            }
            return px(0, t, 0.75, 0.75);
        }
        // the dark below, seen through the holes
        px(0, 0.02 + 0.04 * vn(x, y, 4, 4, s ^ 7), 0.1, 1.0)
    });
    a.finish(2.0, 0.6)
}

/// Every wood's door halves and trapdoor.
fn hinged_tiles() -> Vec<(&'static str, Tex)> {
    let woods: [(&str, &'static [u32]); 7] =
        [("oak", PLANK), ("birch", BIRCH_PLANK), ("pine", PINE_PLANK), ("maple", MAPLE_PLANK), ("willow", WILLOW_PLANK), ("palm", PALM_PLANK), ("redwood", REDWOOD_PLANK)];
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut v = Vec::new();
    for (key, pal) in woods {
        let (low, high, hatch) = (leak(format!("door_{key}")), leak(format!("door_{key}_top")), leak(format!("trapdoor_{key}")));
        v.push((low, door(low, pal, false)));
        v.push((high, door(high, pal, true)));
        v.push((hatch, trapdoor(hatch, pal)));
    }
    v
}
