//! What grows and glints in the Long Dusk (`world::dusk`), drawn as the
//! island's plants are (64 px, stamped shapes): duskwood's copper leaves,
//! the ember fruit hanging under them, lamp lilies by the pools, the Gold's
//! sunreeds, and starglass growing out of the Long Night's frost. Ember
//! fruit, lamp lilies and starglass glow.

use bevy::math::Vec2;

use super::{hex, leaf_mix, ramp, shade, tuft_in, Canvas, Tex};
use crate::noise::{seed_of, Rng};

const COPPER: &[u32] = &[0x4e180a, 0x6e260e, 0x904012, 0xb05818, 0xcc7222, 0xe29032, 0xf2b04a];
const AMBER: &[u32] = &[0x6a3a0c, 0x8e5412, 0xb4701a, 0xd28e26, 0xeab03c, 0xf8d066];
const EMBER: &[u32] = &[0x6a1406, 0xa0260a, 0xd84212, 0xff6a20, 0xff9a40, 0xffc878, 0xffecb8];
const STALK: &[u32] = &[0x2a1a14, 0x3e2a1e, 0x56402a];
const LILY_LEAF: &[u32] = &[0x1e2a40, 0x2a3c5a, 0x384f74, 0x48648e];
const LILY: &[u32] = &[0x3a2c6a, 0x5c48a0, 0x8a74cc, 0xbcaaf0, 0xe4daff, 0xfaf6ff];
const REED: &[u32] = &[0x4e3412, 0x6c4a18, 0x8c6420, 0xae802c, 0xcca03c, 0xe6c058];
const STARGLASS: &[u32] = &[0x18264a, 0x28447c, 0x4468aa, 0x7098d6, 0xa4c4f2, 0xd2e6ff, 0xf6fcff];

/// Ember fruit: two or three round fruits hanging on short stalks from the
/// top of the tile (the leaves above), each glowing from inside.
fn ember_fruit() -> Tex {
    let mut r = Rng::new(seed_of("ember_fruit"));
    let mut cv = Canvas::new();
    for (x, len, size) in [(20.0, 18.0, 6.5), (40.0, 26.0, 7.5), (31.0, 10.0, 5.0)] {
        let top = Vec2::new(x, 0.0);
        let end = Vec2::new(x + (r.next() - 0.5) * 4.0, len);
        cv.stroke(top, top.lerp(end, 0.5) + Vec2::new(1.5, 0.0), end, (1.0, 0.8), ramp(STALK, 0.3), ramp(STALK, 0.7));
        // the fruit: brightest a little up and left of its middle
        let c = end + Vec2::new(0.0, size);
        for k in (0..10).rev() {
            let f = k as f32 / 9.0;
            let at = c - Vec2::new(1.2, 1.4) * (1.0 - f);
            cv.dot(at.x, at.y, size * (0.35 + 0.65 * f), ramp(EMBER, 0.95 - 0.75 * f), 0.5 + 0.4 * (1.0 - f));
        }
    }
    let mut t = cv.tex(1.0);
    t.glow = true;
    t
}

/// A lamp lily: a few strap leaves, and pale bells on curved stems that
/// glow at their mouths.
fn lamp_lily() -> Tex {
    let mut r = Rng::new(seed_of("lamp_lily"));
    let mut cv = Canvas::new();
    for k in 0..4 {
        let x = 14.0 + k as f32 * 12.0 + (r.next() - 0.5) * 4.0;
        let a = Vec2::new(x, 64.0);
        let tip = Vec2::new(x + (r.next() - 0.5) * 16.0, 40.0 + r.next() * 8.0);
        cv.stroke(a, Vec2::new(x, 52.0), tip, (2.2, 0.7), ramp(LILY_LEAF, 0.3), ramp(LILY_LEAF, 0.8));
    }
    for (x, top, lean) in [(22.0, 16.0, -8.0), (38.0, 10.0, 7.0), (30.0, 24.0, 2.0)] {
        let (a, m, b) = (Vec2::new(x, 64.0), Vec2::new(x - lean * 0.3, 36.0), Vec2::new(x + lean, top));
        cv.stroke(a, m, b, (1.1, 0.8), ramp(LILY_LEAF, 0.4), ramp(LILY_LEAF, 0.7));
        // the bell hangs from the stem's tip, open downward
        for i in 0..8 {
            let f = i as f32 / 7.0;
            let w = 2.0 + 4.0 * f;
            let y = b.y + 1.0 + f * 7.0;
            for dx in [-1.0, 1.0] {
                cv.dot(b.x + dx * w * 0.5, y, 1.4, ramp(LILY, 0.35 + 0.45 * f), 0.6);
            }
            cv.dot(b.x, y, w * 0.45, ramp(LILY, 0.3 + 0.5 * f), 0.6);
        }
        cv.dot(b.x, b.y + 8.0, 2.4, hex(0xfffbe8), 0.8);
    }
    let mut t = cv.tex(1.0);
    t.glow = true;
    t
}

/// Starglass: a cluster of clear shards growing out of the ground, pale
/// blue and violet, each with a bright edge.
fn starglass() -> Tex {
    let mut r = Rng::new(seed_of("starglass"));
    let mut cv = Canvas::new();
    for (x, tall, lean, wide) in [(18.0, 34.0, -7.0, 4.5), (44.0, 30.0, 8.0, 4.0), (31.0, 54.0, 1.0, 6.0), (25.0, 22.0, -3.0, 3.0), (38.0, 20.0, 4.0, 3.0)] {
        let foot = Vec2::new(x, 64.0);
        let tip = Vec2::new(x + lean, 64.0 - tall);
        let steps = (tall * 1.5) as usize;
        for i in 0..=steps {
            let f = i as f32 / steps as f32;
            let at = foot.lerp(tip, f);
            let w = wide * (1.0 - f * 0.85);
            for k in -3..=3 {
                let side = k as f32 / 3.0;
                // the lit face on the left, the shaded one on the right
                let t = if side < 0.0 { 0.65 + 0.3 * f } else { 0.3 + 0.25 * f } + (r.next() - 0.5) * 0.06;
                cv.dot(at.x + side * w, at.y, 0.9, ramp(STARGLASS, t), 0.5 + 0.5 * (1.0 - side.abs()));
            }
            cv.dot(at.x - w * 0.15, at.y, 0.6, ramp(STARGLASS, 1.0), 0.9);
        }
    }
    let mut t = cv.tex(1.2);
    t.glow = true;
    t
}

/// The Long Dusk's plants and starglass.
pub(super) fn tiles() -> Vec<(&'static str, Tex)> {
    vec![
        ("duskwood_leaves", leaf_mix("duskwood_leaves", &[(COPPER, 0.6), (AMBER, 0.4)], 340, (5.0, 8.0), false, 0.0)),
        ("ember_fruit", ember_fruit()),
        ("lamp_lily", lamp_lily()),
        ("sunreed", tuft_in("sunreed", 26, (28.0, 60.0), 8, REED)),
        ("starglass", starglass()),
    ]
    .into_iter()
    .map(|(n, t)| (n, if n == "sunreed" { shaded(t) } else { t }))
    .collect()
}

/// Sunreeds catch the low sun: their tips a little brighter.
fn shaded(mut t: Tex) -> Tex {
    let n = t.size;
    for y in 0..n {
        let k = 1.0 + 0.25 * (1.0 - y as f32 / n as f32);
        for x in 0..n {
            let c = &mut t.rgba[y * n + x];
            let s = shade([c[0], c[1], c[2]], k);
            c[0] = s[0].min(255.0);
            c[1] = s[1].min(255.0);
            c[2] = s[2].min(255.0);
        }
    }
    t
}
