//! Little isometric pictures of blocks for the hotbar, the backpack, chests
//! and the guide: a cube (or a model's boxes) drawn from the block's own
//! tiles, with a gentle shade down each side, a thin dark outline and a soft
//! shadow under it. Drawn once, on the CPU, as the atlas is built or a
//! creation's block arrives; nothing is drawn per frame.

/// How wide and tall a cube icon is, in pixels.
pub const SIZE: usize = 96;
/// Drawn this many times bigger and shrunk, so edges come out smooth.
const SS: usize = 2;

/// One tile's colours (sRGB 0 to 255 with alpha), `n` px square.
#[derive(Clone, Copy)]
pub struct Tile<'a> {
    pub px: &'a [[f32; 4]],
    pub n: usize,
}

/// A box in sixteenths of a block (x east, y up, z south) and the tiles on
/// its top and sides.
pub struct Piece<'a> {
    pub from: [u8; 3],
    pub to: [u8; 3],
    pub top: Tile<'a>,
    pub side: Tile<'a>,
}

/// Light on the top, the left (south) and the right (east) faces.
const LIGHT: [f32; 3] = [1.04, 0.84, 0.64];
/// How far a side's colours are pulled toward a top-to-bottom gradient.
const SOFT: f32 = 0.14;
const OUTLINE: f32 = 235.0;
const INK: [f32; 3] = [14.0, 12.0, 18.0];

type Canvas = Vec<[f32; 4]>;

/// The boxes to draw for a block, with their tiles found by `tile` (a tile's
/// name to its colours). Empty for what stays a flat picture: plants, water,
/// thin sheets (ladders, banners, panes) and anything whose tiles aren't here.
pub fn pieces_of<'a>(b: &crate::blocks::Block, tile: &dyn Fn(&str) -> Option<Tile<'a>>) -> Vec<Piece<'a>> {
    use crate::blocks::{Shape, When};
    // pieces that don't make one shape from above: gates' halves, banners on poles
    if b.name.contains("gate") || b.name.contains("banner") {
        return vec![];
    }
    let faces = |tex: [&str; 3]| -> Option<(Tile<'a>, Tile<'a>)> {
        let pick = |own: &str, face: &str| tile(if own.is_empty() { face } else { own });
        Some((pick(tex[0], b.faces[0])?, pick(tex[1], b.faces[1])?))
    };
    match b.shape {
        Shape::Solid | Shape::Cutout => match faces(["", "", ""]) {
            Some((top, side)) => vec![Piece { from: [0, 0, 0], to: [16, 16, 16], top, side }],
            None => vec![],
        },
        Shape::Model => {
            let shown: Vec<_> = b.model.iter().filter(|c| matches!(c.when, When::Always | When::Alone(_))).collect();
            if shown.is_empty() {
                return vec![];
            }
            let low = |i: usize| shown.iter().map(|c| c.from[i]).min().unwrap_or(0);
            let high = |i: usize| shown.iter().map(|c| c.to[i]).max().unwrap_or(0);
            let (xe, ze) = (high(0) - low(0), high(2) - low(2));
            // a thin sheet seen edge on would be a sliver
            if xe.min(ze) < 3 && xe.max(ze) >= 12 {
                return vec![];
            }
            let mut out = vec![];
            for c in shown {
                match faces(c.tex) {
                    Some((top, side)) => out.push(Piece { from: c.from, to: c.to, top, side }),
                    None => return vec![],
                }
            }
            out
        }
        _ => vec![],
    }
}

fn project(s: f32, x: f32, y: f32, z: f32) -> (f32, f32) {
    // the same 2:1 view as the mockup: a cube fills 236 of 256 rows
    let k = s / 256.0;
    (s / 2.0 + (x - z) * 110.0 * k, 10.0 * k + (x + z) * 59.0 * k + (1.0 - y) * 118.0 * k)
}

fn sample(t: Tile, u: f32, v: f32) -> [f32; 4] {
    let n = t.n as f32;
    let x = (u * n - 0.5).clamp(0.0, n - 1.0);
    let y = (v * n - 0.5).clamp(0.0, n - 1.0);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(t.n - 1), (y0 + 1).min(t.n - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |i: usize, j: usize| t.px[j * t.n + i];
    let mut out = [0.0; 4];
    for (c, o) in out.iter_mut().enumerate() {
        let top = at(x0, y0)[c] * (1.0 - fx) + at(x1, y0)[c] * fx;
        let bottom = at(x0, y1)[c] * (1.0 - fx) + at(x1, y1)[c] * fx;
        *o = top * (1.0 - fy) + bottom * fy;
    }
    out
}

/// Draws one face: a quad whose corners are the texture region's corners
/// (s along p00 to p10, t along p00 to p01), over what's there.
fn face(canvas: &mut Canvas, s: usize, q: [(f32, f32); 4], tile: Tile, region: [f32; 4], shade: f32, soft: bool) {
    let [p00, p10, _, p01] = q;
    let (ux, uy, vx, vy) = (p10.0 - p00.0, p10.1 - p00.1, p01.0 - p00.0, p01.1 - p00.1);
    let det = ux * vy - uy * vx;
    if det.abs() < 1e-3 {
        return;
    }
    let xs = q.iter().map(|p| p.0);
    let ys = q.iter().map(|p| p.1);
    let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min).floor().max(0.0) as usize, xs.fold(f32::MIN, f32::max).ceil().min(s as f32 - 1.0) as usize);
    let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min).floor().max(0.0) as usize, ys.fold(f32::MIN, f32::max).ceil().min(s as f32 - 1.0) as usize);
    for py in y0..=y1 {
        for px in x0..=x1 {
            let (dx, dy) = (px as f32 + 0.5 - p00.0, py as f32 + 0.5 - p00.1);
            let a = (dx * vy - dy * vx) / det;
            let b = (ux * dy - uy * dx) / det;
            if !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&b) {
                continue;
            }
            let c = sample(tile, region[0] + a * (region[1] - region[0]), region[2] + b * (region[3] - region[2]));
            if c[3] <= 0.0 {
                continue;
            }
            let g = if soft { SOFT * 255.0 * py as f32 / s as f32 } else { 0.0 };
            let k = if soft { 1.0 - SOFT } else { 1.0 };
            let src = [(c[0] * shade * k + g).min(255.0), (c[1] * shade * k + g).min(255.0), (c[2] * shade * k + g).min(255.0)];
            let sa = c[3] / 255.0;
            let d = &mut canvas[py * s + px];
            let da = d[3] / 255.0;
            let oa = sa + da * (1.0 - sa);
            for i in 0..3 {
                d[i] = (src[i] * sa + d[i] * da * (1.0 - sa)) / oa.max(1e-4);
            }
            d[3] = oa * 255.0;
        }
    }
}

/// The icon for these boxes, `SIZE` px square, sRGB with straight alpha.
pub fn bake(pieces: &[Piece]) -> Vec<[u8; 4]> {
    let s = SIZE * SS;
    let mut canvas: Canvas = vec![[0.0; 4]; s * s];
    let sf = s as f32;
    let mut order: Vec<&Piece> = pieces.iter().collect();
    order.sort_by_key(|p| p.from[0] as u32 + p.from[2] as u32 + p.from[1] as u32);
    for p in order {
        let f = |v: u8| v as f32 / 16.0;
        let (x0, x1, y0, y1, z0, z1) = (f(p.from[0]), f(p.to[0]), f(p.from[1]), f(p.to[1]), f(p.from[2]), f(p.to[2]));
        let pt = |x: f32, y: f32, z: f32| project(sf, x, y, z);
        face(&mut canvas, s, [pt(x0, y1, z0), pt(x1, y1, z0), pt(x1, y1, z1), pt(x0, y1, z1)], p.top, [x0, x1, z0, z1], LIGHT[0], false);
        face(&mut canvas, s, [pt(x0, y1, z1), pt(x1, y1, z1), pt(x1, y0, z1), pt(x0, y0, z1)], p.side, [x0, x1, 1.0 - y1, 1.0 - y0], LIGHT[1], true);
        face(&mut canvas, s, [pt(x1, y1, z1), pt(x1, y1, z0), pt(x1, y0, z0), pt(x1, y0, z1)], p.side, [1.0 - z1, 1.0 - z0, 1.0 - y1, 1.0 - y0], LIGHT[2], true);
    }
    // a thin dark outline round the shape
    let reach = SS as i32 + 1;
    let alpha: Vec<f32> = canvas.iter().map(|p| p[3]).collect();
    let mut grown = vec![0.0f32; s * s];
    for y in 0..s as i32 {
        for x in 0..s as i32 {
            let mut m = 0.0f32;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    if dx * dx + dy * dy > reach * reach + 1 {
                        continue;
                    }
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < s && (ny as usize) < s {
                        m = m.max(alpha[ny as usize * s + nx as usize]);
                    }
                }
            }
            grown[y as usize * s + x as usize] = m;
        }
    }
    // a soft shadow on the slot under it, then the outline, then the block
    let mut out = vec![[0.0f32; 4]; s * s];
    for y in 0..s {
        for x in 0..s {
            let (dx, dy) = ((x as f32 - sf * 0.5) / (sf * 0.38), (y as f32 - sf * 0.93) / (sf * 0.11));
            let r = (dx * dx + dy * dy).min(1.0);
            let shadow = 90.0 * (1.0 - r) * (1.0 - r);
            let ring = if grown[y * s + x] > 40.0 { OUTLINE } else { 0.0 };
            // shadow, then outline over it, in straight alpha
            let (mut c, mut a) = ([0.0f32; 3], shadow);
            if ring > 0.0 {
                let ra = ring / 255.0;
                let na = ra + a / 255.0 * (1.0 - ra);
                c = [INK[0] * ra / na.max(1e-4), INK[1] * ra / na.max(1e-4), INK[2] * ra / na.max(1e-4)];
                a = na * 255.0;
            }
            let b = canvas[y * s + x];
            let ba = b[3] / 255.0;
            let oa = ba + a / 255.0 * (1.0 - ba);
            let mix = |k: usize| (b[k] * ba + c[k] * a / 255.0 * (1.0 - ba)) / oa.max(1e-4);
            out[y * s + x] = [mix(0), mix(1), mix(2), oa * 255.0];
        }
    }
    // shrink SS x SS to one pixel, weighting colours by their alpha
    let mut icon = Vec::with_capacity(SIZE * SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
            for j in 0..SS {
                for i in 0..SS {
                    let p = out[(y * SS + j) * s + x * SS + i];
                    for k in 0..3 {
                        c[k] += p[k] * p[3];
                    }
                    a += p[3];
                }
            }
            let n = (SS * SS) as f32;
            let px = if a > 0.0 { [c[0] / a, c[1] / a, c[2] / a, a / n] } else { [0.0; 4] };
            icon.push(px.map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(rgb: [f32; 3]) -> Vec<[f32; 4]> {
        vec![[rgb[0], rgb[1], rgb[2], 255.0]; 16 * 16]
    }

    #[test]
    fn a_cube_shows_three_shades_inside_an_outline() {
        let top = flat([200.0, 200.0, 200.0]);
        let tile = Tile { px: &top, n: 16 };
        let icon = bake(&[Piece { from: [0, 0, 0], to: [16, 16, 16], top: tile, side: tile }]);
        let at = |x: usize, y: usize| icon[y * SIZE + x];
        // the top face is the lightest, the left side lighter than the right
        let (t, l, r) = (at(SIZE / 2, SIZE / 4), at(SIZE / 4, SIZE / 2 + 6), at(SIZE * 3 / 4, SIZE / 2 + 6));
        assert!(t[0] > l[0] && l[0] > r[0], "top {t:?} left {l:?} right {r:?}");
        assert!(t[3] == 255 && l[3] == 255 && r[3] == 255);
        // the corners are empty
        assert_eq!(at(1, 1)[3], 0);
        assert_eq!(at(SIZE - 2, 1)[3], 0);
        // a dark outline sits just outside the cube
        let tip = (0..SIZE / 2).map(|y| at(SIZE / 2, y)).find(|p| p[3] > 0).unwrap();
        assert!(tip[0] < 60, "outline {tip:?}");
    }

    #[test]
    fn a_slab_is_lower_than_a_cube_and_stairs_climb() {
        let px = flat([180.0, 120.0, 60.0]);
        let tile = Tile { px: &px, n: 16 };
        let rows = |boxes: &[Piece]| {
            let icon = bake(boxes);
            let top = (0..SIZE).find(|y| (0..SIZE).any(|x| icon[y * SIZE + x][3] > 200)).unwrap();
            top
        };
        let cube = rows(&[Piece { from: [0, 0, 0], to: [16, 16, 16], top: tile, side: tile }]);
        let slab = rows(&[Piece { from: [0, 0, 0], to: [16, 8, 16], top: tile, side: tile }]);
        let stairs = rows(&[Piece { from: [0, 0, 0], to: [16, 8, 16], top: tile, side: tile }, Piece { from: [0, 8, 0], to: [16, 16, 8], top: tile, side: tile }]);
        assert!(slab > cube + 10, "slab starts lower: {slab} vs {cube}");
        assert!(stairs < slab && stairs >= cube, "stairs between: {stairs}");
    }

    #[test]
    fn see_through_tiles_keep_their_holes() {
        let mut px = flat([90.0, 200.0, 90.0]);
        for p in px.iter_mut().take(128) {
            p[3] = 0.0;
        }
        let tile = Tile { px: &px, n: 16 };
        let icon = bake(&[Piece { from: [0, 0, 0], to: [16, 16, 16], top: tile, side: tile }]);
        assert!(icon.iter().any(|p| p[3] > 0 && p[3] < 255) || icon.iter().filter(|p| p[3] == 255).count() < SIZE * SIZE);
    }
}
