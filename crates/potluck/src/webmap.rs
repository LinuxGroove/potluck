//! The web map's pictures (docs/public-maps-plan.md): a world seen from
//! above, cut into 256 x 256 pixel tiles that a web page can pan and zoom,
//! drawn with the same `map::surface` and `map::shade` as the map in the game.
//!
//! It needs no window and no graphics card, so a server can draw its own
//! world. Zoom 0 is a pixel a block; each zoom out halves that. Only land
//! that's here is drawn (a pixel nobody has explored stays see-through),
//! and only the surface: caves, ores, signs and what's written on them,
//! creatures and players never reach a tile, since nothing here reads them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::math::IVec2;

use crate::map::{shade, surface, Palette};
use crate::world::{key_of, Voxels, CHUNK, WY};

/// A tile is this many pixels each way.
pub const TILE: i32 = 256;
/// The furthest zoom out: a pixel is 2^MAX_ZOOM blocks (16), so one tile is 4,096 blocks across.
pub const MAX_ZOOM: i32 = 4;
/// A pixel nobody has explored.
const NONE: [u8; 4] = [0, 0, 0, 0];

/// Where a tile is: its zoom, and its place in the grid of that zoom
/// (x east, y south, from block 0).
pub type TileId = (i32, i32, i32);

/// The world's tiles, kept as pixels so a few columns changing redraws only
/// the tiles they touch.
#[derive(Default)]
pub struct Mosaic {
    tiles: HashMap<TileId, Vec<[u8; 4]>>,
}

impl Mosaic {
    /// Draws these columns (the world's own 32 x 32 columns, as `Voxels::keys`
    /// gives them) from above, and the zoom levels over them. Returns the
    /// tiles that changed, for sending only those.
    pub fn draw(&mut self, v: &Voxels, palette: &Palette, columns: &[IVec2]) -> BTreeSet<TileId> {
        let mut touched = BTreeSet::new();
        for k in columns {
            if !v.has(*k) {
                continue;
            }
            for z in k.y * CHUNK..(k.y + 1) * CHUNK {
                for x in k.x * CHUNK..(k.x + 1) * CHUNK {
                    let c = surface(v, x, z, WY);
                    // light from the north, which may be the next column over
                    let north = if v.loaded(x, z - 1) { surface(v, x, z - 1, WY).top() } else { c.top() };
                    let px = shade(palette, c, north);
                    let id = (0, x.div_euclid(TILE), z.div_euclid(TILE));
                    let tile = self.tiles.entry(id).or_insert_with(|| vec![NONE; (TILE * TILE) as usize]);
                    let at = (z.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize;
                    if tile[at] != px {
                        tile[at] = px;
                        touched.insert(id);
                    }
                }
            }
        }
        // each zoom out from the tiles that changed below it
        let mut level: BTreeSet<TileId> = touched.clone();
        for z in 1..=MAX_ZOOM {
            let parents: BTreeSet<TileId> = level.iter().map(|&(_, x, y)| (z, x.div_euclid(2), y.div_euclid(2))).collect();
            for &p in &parents {
                self.zoom_out(p);
            }
            touched.extend(parents.iter().copied());
            level = parents;
        }
        touched
    }

    /// A tile of zoom `z` from the four under it: each pixel the mean of the
    /// explored pixels of its four, see-through only where all four are.
    fn zoom_out(&mut self, (z, tx, ty): TileId) {
        let mut out = vec![NONE; (TILE * TILE) as usize];
        for (qx, qy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let Some(child) = self.tiles.get(&(z - 1, tx * 2 + qx, ty * 2 + qy)) else { continue };
            for y in 0..TILE / 2 {
                for x in 0..TILE / 2 {
                    let (mut sum, mut n) = ([0u32; 3], 0u32);
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let p = child[((y * 2 + dy) * TILE + x * 2 + dx) as usize];
                        if p[3] > 0 {
                            for i in 0..3 {
                                sum[i] += p[i] as u32;
                            }
                            n += 1;
                        }
                    }
                    if n > 0 {
                        let (ox, oy) = (qx * TILE / 2 + x, qy * TILE / 2 + y);
                        out[(oy * TILE + ox) as usize] = [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255];
                    }
                }
            }
        }
        if out.iter().any(|p| p[3] > 0) {
            self.tiles.insert((z, tx, ty), out);
        } else {
            self.tiles.remove(&(z, tx, ty));
        }
    }

    /// Every tile there is.
    pub fn ids(&self) -> impl Iterator<Item = TileId> + '_ {
        self.tiles.keys().copied()
    }

    /// One tile's pixels, row by row, if it has any land.
    pub fn pixels(&self, id: TileId) -> Option<&[[u8; 4]]> {
        self.tiles.get(&id).map(|t| t.as_slice())
    }

    /// One tile as a PNG, if it has any land.
    pub fn png(&self, id: TileId) -> Option<Vec<u8>> {
        let t = self.tiles.get(&id)?;
        let mut img = image::RgbaImage::new(TILE as u32, TILE as u32);
        for (i, p) in t.iter().enumerate() {
            img.put_pixel(i as u32 % TILE as u32, i as u32 / TILE as u32, image::Rgba(*p));
        }
        let mut out = vec![];
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
        Some(out)
    }

    /// The land drawn, in blocks: (west, north, east, south), the east and
    /// south ends not included.
    pub fn bounds(&self) -> Option<(i32, i32, i32, i32)> {
        let mut it = self.tiles.keys().filter(|k| k.0 == 0);
        let first = it.next()?;
        let mut b = (first.1, first.2, first.1, first.2);
        for k in it {
            b = (b.0.min(k.1), b.1.min(k.2), b.2.max(k.1), b.3.max(k.2));
        }
        Some((b.0 * TILE, b.1 * TILE, (b.2 + 1) * TILE, (b.3 + 1) * TILE))
    }
}

/// Every column the world has now, for the first drawing.
pub fn all_columns(v: &Voxels) -> Vec<IVec2> {
    v.keys().collect()
}

/// The columns holding these blocks (`Voxels::map_dirty` is in blocks).
pub fn columns_of(blocks: impl IntoIterator<Item = IVec2>) -> Vec<IVec2> {
    let set: BTreeSet<(i32, i32)> = blocks.into_iter().map(|p| { let k = key_of(p.x, p.y); (k.x, k.y) }).collect();
    set.into_iter().map(|(x, y)| IVec2::new(x, y)).collect()
}

/// Draws a whole world and says which tiles there are, as `z/x/y` names with
/// their PNGs.
pub fn render(v: &Voxels, palette: &Palette) -> BTreeMap<String, Vec<u8>> {
    let mut m = Mosaic::default();
    m.draw(v, palette, &all_columns(v));
    m.ids().filter_map(|id| m.png(id).map(|b| (format!("{}/{}/{}", id.0, id.1, id.2), b))).collect()
}
