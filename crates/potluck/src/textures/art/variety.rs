//! The woods, stones and colours added to fill out the building blocks:
//! each new log, plank and stone is painted with the same shapes as the
//! first ones (`bark`, `rings`, `boards`), or a few new ones (granite's
//! grains, marble's veins, basalt's columns, polished faces), from palettes
//! of its own. Dyed wool and plaster come in the sixteen colours of `DYES`.

use super::*;

/// A palette of `n` shades of one colour, dark to light, with shadows a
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
const STONE_GREY: &[u32] = &[0x34373f, 0x464a53, 0x5a5e67, 0x6f747b, 0x868a90, 0x9ea1a5, 0xb5b7b8];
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

/// The sixteen colours dyes come in, as names and the colour of their
/// middle shade: wool, plaster, rugs and the dyes themselves use them.
pub const DYES: [(&str, u32); 16] = [
    ("white", 0xe6e2d6),
    ("light_grey", 0xa3a4a6),
    ("grey", 0x5f6266),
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

/// Granite: grains of pink feldspar, grey quartz and black mica.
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

/// Marble: white stone with soft grey veins running across it.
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

/// Fine sand in soft ripples (`sand`'s), in a colour of its own.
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
        ("stone_bricks", bricks("stone_bricks", seed_of("stone_bricks"), STONE_GREY, 32, 16)),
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
    for (colour, base) in DYES {
        let wool_name: &'static str = Box::leak(format!("wool_{colour}").into_boxed_str());
        let plaster_name: &'static str = Box::leak(format!("plaster_{colour}").into_boxed_str());
        // the first four wools keep their own hand-picked colours
        if !matches!(colour, "red" | "blue" | "yellow" | "white") {
            v.push((wool_name, wool(wool_name, shades(base, 6, 0.42))));
        }
        v.push((plaster_name, plaster(plaster_name, shades(base, 6, 0.25))));
    }
    v
}
