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
const MAHOGANY_BARK: &[u32] = &[0x2a1610, 0x3a1f16, 0x4b291d, 0x5d3424, 0x70402c, 0x834d35];
const MAHOGANY_RING: &[u32] = &[0x7a3a26, 0x8f4630, 0xa3533a, 0xb56246, 0xc47254, 0xd18363];
const MAHOGANY_PLANK: &[u32] = &[0x4a1c12, 0x612619, 0x763121, 0x8a3c29, 0x9c4832, 0xad553c, 0xbc6347];
const CYPRESS_BARK: &[u32] = &[0x2f2622, 0x40342e, 0x52443c, 0x65564b, 0x78685b, 0x8c7b6c];
const CYPRESS_RING: &[u32] = &[0xa58a66, 0xb69a75, 0xc5a984, 0xd3b893, 0xdfc6a3, 0xead3b3];
const CYPRESS_PLANK: &[u32] = &[0x6d5136, 0x846443, 0x997650, 0xab875e, 0xbb986c, 0xc9a87b, 0xd6b78b];
const PLUM_BARK: &[u32] = &[0x231a1d, 0x312429, 0x403036, 0x503c43, 0x604951, 0x71575f];
const PLUM_RING: &[u32] = &[0xb07a6a, 0xc08a79, 0xce9a88, 0xdaa997, 0xe4b8a6, 0xedc7b6];
const PLUM_PLANK: &[u32] = &[0x7a4a44, 0x925a52, 0xa66b61, 0xb87c70, 0xc78c7f, 0xd49d8f, 0xdfad9f];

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
const MUD: &[u32] = &[0x1c140f, 0x271b14, 0x33241a, 0x402e21, 0x4e3929, 0x5d4532];
const MUD_BRICK: &[u32] = &[0x5a4330, 0x6e523b, 0x826247, 0x947252, 0xa6835f, 0xb6936d];
const MUD_MORTAR: &[u32] = &[0x2b2018, 0x3a2b20, 0x4a382a];
const SLATE: &[u32] = &[0x1d1f26, 0x272a33, 0x323641, 0x3e434f, 0x4b515e, 0x5a606d];
const SMOOTH_SAND: &[u32] = &[0xa8915e, 0xb79f6c, 0xc4ad7b, 0xd0ba8a, 0xdbc79a, 0xe5d4ab];
const SNOW_BLOCK: &[u32] = &[0xa9bbd2, 0xbccce0, 0xcedbeb, 0xdfe8f3, 0xedf3f9, 0xf9fbfe];
const SNOW_MORTAR: &[u32] = &[0x7d90a8, 0x8ea1b8, 0x9fb1c6];
const CORALS: [(&str, &[u32]); 4] = [
    ("pink", &[0x6e2a3e, 0x92384f, 0xb34a63, 0xd06279, 0xe47f93, 0xf2a2b2]),
    ("orange", &[0x7a2e12, 0xa3431a, 0xc75b24, 0xe27632, 0xf29447, 0xfbb565]),
    ("purple", &[0x3a1f52, 0x4f2a6e, 0x66378b, 0x7e47a5, 0x9660bb, 0xae7ccf]),
    ("yellow", &[0x6e5214, 0x957019, 0xb98c22, 0xd6a82f, 0xe9c246, 0xf5da6c]),
];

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
    bricks_in(name, s, pal, MORTAR_DARK, w, h)
}

/// Bricks set in a mortar of their own (pale between snow bricks).
pub(super) fn bricks_in(name: &str, s: u32, pal: &'static [u32], mortar: &'static [u32], w: i32, h: i32) -> Tex {
    let mut a = Art::new(name, &[pal, mortar]);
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

/// Mud: dark, soft and wet, in lumps, with a shine where water stands.
fn mud(name: &str) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[MUD]);
    a.fill(|x, y, _| {
        let lump = fbm(x, y, 6, 3, s);
        let fine = vn(x, y, 32, 32, s ^ 5);
        let wet = fbm(x, y, 3, 2, s ^ 9);
        let mut t = 0.45 + 0.35 * (lump - 0.5) + 0.1 * (fine - 0.5);
        let mut rough = 0.8;
        if wet > 0.62 {
            // a film of water in the hollows: darker and glossy
            t -= 0.12;
            rough = 0.2;
        }
        px(0, t, 0.3 + 0.5 * lump, rough)
    });
    a.finish(2.0, 0.8)
}

/// Coral: a crust of little polyps, each a ring round a dark pit, with
/// pale tips where they stand out.
fn coral(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let c = cell(x, y, 9, 9, 0.9, s);
        let m = fbm(x, y, 4, 2, s ^ 3);
        let rim = smooth(0.8, 2.6, c.edge);
        let pit = c.d < 1.4;
        let mut t = 0.4 + 0.3 * rim + 0.2 * (m - 0.5) + 0.1 * (c.rand(1) - 0.5);
        let mut h = 0.3 + 0.6 * rim;
        if pit {
            t = 0.08 + 0.1 * m;
            h = 0.05;
        } else if c.edge < 0.8 {
            t -= 0.25;
            h = 0.1;
        }
        px(0, t, h, 0.85)
    });
    a.finish(2.5, 1.0)
}

/// A glazed tile: a glossy face in its color with a pattern pressed in
/// before firing (a four-petalled flower in a lozenge, darker and lighter),
/// a raised rim, and the glaze pooling darker at the edges.
fn glazed(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|x, y, _| {
        let (u, v) = ((x + 0.5) / 32.0 - 1.0, (y + 0.5) / 32.0 - 1.0);
        let (au, av) = (u.abs(), v.abs());
        let m = fbm(x, y, 4, 2, s);
        let edge = au.max(av);
        let mut t = 0.55 + 0.06 * (m - 0.5);
        let mut h = 0.6;
        if edge > 0.94 {
            // the rim
            t = 0.3;
            h = 0.9;
        } else if edge > 0.88 {
            t = 0.75;
            h = 0.8;
        } else {
            let diamond = au + av;
            let petal = (au - av).abs() < 0.12 && diamond < 0.62 || ((au - 0.42).powi(2) + (av - 0.42).powi(2)).sqrt() < 0.12;
            if (diamond - 0.78).abs() < 0.05 {
                t = 0.2;
                h = 0.4;
            } else if petal {
                t = 0.9;
                h = 0.75;
            } else if diamond < 0.16 {
                t = 0.25;
                h = 0.5;
            } else if diamond > 0.83 {
                t = 0.42;
            }
            // the glaze pools a little darker toward the rim
            t -= 0.1 * smooth(0.6, 0.88, edge);
        }
        px(0, t, h, 0.18 + 0.1 * m)
    });
    a.finish(1.0, 0.4)
}

/// Cobblestone with moss grown over it: in the gaps first, then over the
/// stones' tops in patches.
fn mossy_cobble(name: &str) -> Tex {
    const COBBLE: &[u32] = &[0x3a3c42, 0x4d5057, 0x62656b, 0x787b80, 0x8f9195, 0xa6a8a9];
    const MOSS: &[u32] = &[0x2a4220, 0x385726, 0x486d2e, 0x5a8337, 0x6f9a42, 0x86b04f];
    let s = seed_of(name);
    let mut a = Art::new(name, &[COBBLE, MOSS, MORTAR_DARK]);
    a.fill(|x, y, r| {
        let c = cell(x, y, 5, 5, 0.8, s);
        let m = fbm(x, y, 8, 2, s ^ 3);
        let moss = fbm(x, y, 4, 3, s ^ 9) + if c.edge < 1.6 { 0.16 } else { 0.0 };
        if moss > 0.7 + 0.08 * r.next() {
            return px(1, 0.25 + (moss - 0.7) * 2.4 + 0.25 * (m - 0.5), 0.75 + 0.2 * m, 0.95);
        }
        if c.edge < 1.3 {
            return px(2, 0.3 + 0.4 * m, 0.0, 1.0);
        }
        let dome = smooth(1.3, 6.0, c.edge).sqrt();
        px(0, 0.42 + 0.3 * (c.rand(4) - 0.5) + 0.3 * (m - 0.5) + 0.18 * dome, 0.25 + 0.75 * dome, 0.7 + 0.2 * (1.0 - dome))
    });
    a.finish(3.0, 1.6)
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
        ("mahogany_log_side", bark("mahogany_log_side", seed_of("mahogany_bark"), MAHOGANY_BARK)),
        ("mahogany_log_top", rings("mahogany_log_top", seed_of("mahogany_rings"), MAHOGANY_RING, MAHOGANY_BARK)),
        ("mahogany_planks", boards("mahogany_planks", seed_of("mahogany_planks"), MAHOGANY_PLANK)),
        ("cypress_log_side", bark("cypress_log_side", seed_of("cypress_bark"), CYPRESS_BARK)),
        ("cypress_log_top", rings("cypress_log_top", seed_of("cypress_rings"), CYPRESS_RING, CYPRESS_BARK)),
        ("cypress_planks", boards("cypress_planks", seed_of("cypress_planks"), CYPRESS_PLANK)),
        ("plum_log_side", bark("plum_log_side", seed_of("plum_bark"), PLUM_BARK)),
        ("plum_log_top", rings("plum_log_top", seed_of("plum_rings"), PLUM_RING, PLUM_BARK)),
        ("plum_planks", boards("plum_planks", seed_of("plum_planks"), PLUM_PLANK)),
        ("mud", mud("mud")),
        ("mud_bricks", bricks_in("mud_bricks", seed_of("mud_bricks"), MUD_BRICK, MUD_MORTAR, 32, 16)),
        ("slate_bricks", bricks("slate_bricks", seed_of("slate_bricks"), SLATE, 32, 8)),
        ("polished_slate", polished("polished_slate", seed_of("polished_slate"), &[SLATE], false)),
        ("smooth_sandstone", polished("smooth_sandstone", seed_of("smooth_sandstone"), &[SMOOTH_SAND], false)),
        ("basalt_bricks", bricks("basalt_bricks", seed_of("basalt_bricks"), BASALT, 16, 16)),
        ("snow_bricks", bricks_in("snow_bricks", seed_of("snow_bricks"), SNOW_BLOCK, SNOW_MORTAR, 32, 16)),
        ("mossy_cobblestone", mossy_cobble("mossy_cobblestone")),
    ];
    for (color, pal) in CORALS {
        let name: &'static str = Box::leak(format!("coral_{color}").into_boxed_str());
        v.push((name, coral(name, pal)));
        let branch: &'static str = Box::leak(format!("coral_branch_{color}").into_boxed_str());
        v.push((branch, coral_branch(branch, pal)));
    }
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
        let glazed_name: &'static str = Box::leak(format!("glazed_{color}").into_boxed_str());
        v.push((glazed_name, glazed(glazed_name, shades(base, 6, 0.4))));
        let candle_name: &'static str = Box::leak(format!("candle_{color}").into_boxed_str());
        v.push((candle_name, props::candle_in(candle_name, shades(base, 7, 0.34))));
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
/// Every wood's planks' palette, in `blocks::DOORS`' order, by its key.
pub(super) const WOODS: [(&str, &[u32]); 11] = [
    ("oak", PLANK),
    ("birch", BIRCH_PLANK),
    ("pine", PINE_PLANK),
    ("maple", MAPLE_PLANK),
    ("willow", WILLOW_PLANK),
    ("palm", PALM_PLANK),
    ("redwood", REDWOOD_PLANK),
    ("mahogany", MAHOGANY_PLANK),
    ("cypress", CYPRESS_PLANK),
    ("plum", PLUM_PLANK),
    ("duskwood", super::dusk::DUSKWOOD_PLANK),
];

fn hinged_tiles() -> Vec<(&'static str, Tex)> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut v = Vec::new();
    for (key, pal) in WOODS {
        let (low, high, hatch) = (leak(format!("door_{key}")), leak(format!("door_{key}_top")), leak(format!("trapdoor_{key}")));
        v.push((low, door(low, pal, false)));
        v.push((high, door(high, pal, true)));
        v.push((hatch, trapdoor(hatch, pal)));
    }
    v
}

/// A coral's branch: a few thick limbs from one foot, forking and
/// rounding off at pale tips, the gaps clear.
fn coral_branch(name: &str, pal: &'static [u32]) -> Tex {
    let s = seed_of(name);
    let mut a = Art::new(name, &[pal]);
    a.fill(|_, _, _| Px { pal: 0, t: 0.0, h: 0.0, rough: 1.0, alpha: 0.0 });
    let mut limbs = vec![(Vec2::new(32.0, 63.0), -std::f32::consts::FRAC_PI_2, 16.0, 0)];
    let mut n = 0u32;
    while let Some((p, ang, len, depth)) = limbs.pop() {
        n += 1;
        let q = p + Vec2::from_angle(ang) * len;
        let thick = (3.5 - depth as f32 * 0.7).max(1.2);
        let steps = (len * 2.0) as i32;
        for i in 0..=steps {
            let c = p.lerp(q, i as f32 / steps as f32);
            for dy in -3..=3 {
                for dx in -3..=3 {
                    let d = Vec2::new(dx as f32, dy as f32).length();
                    if d <= thick {
                        let lit = 0.35 + 0.12 * depth as f32 + 0.2 * (1.0 - d / thick) - 0.1 * dx as f32 / 3.0;
                        *a.at(c.x as i32 + dx, c.y as i32 + dy) = Px { pal: 0, t: lit.clamp(0.0, 1.0), h: 0.4 + 0.5 * (1.0 - d / thick), rough: 0.85, alpha: 1.0 };
                    }
                }
            }
        }
        if depth < 3 && n < 40 {
            for k in 0..2 {
                let turn = (hash(n as i32, k + 1, s) - 0.5) * 1.0 + if k == 0 { -0.5 } else { 0.5 };
                limbs.push((q, ang + turn, len * (0.6 + 0.2 * hash(n as i32, k + 3, s)), depth + 1));
            }
        } else {
            // a pale, rounded tip
            for dy in -2..=2 {
                for dx in -2..=2 {
                    if dx * dx + dy * dy <= 4 {
                        *a.at(q.x as i32 + dx, q.y as i32 + dy) = Px { pal: 0, t: 0.95, h: 0.9, rough: 0.8, alpha: 1.0 };
                    }
                }
            }
        }
    }
    a.finish(1.5, 0.5)
}
