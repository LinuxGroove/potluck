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

/// Bumped when the palette changes how land looks. A folder drawn with an
/// older one is repainted once, from its own tiles, when it is opened.
/// 2: snow went from near-white to a light blue.
pub const LOOK: u64 = 2;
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

    /// Puts a tile back from its PNG (a server starting up with the tiles it
    /// drew last time, so land nobody has loaded since isn't forgotten).
    pub fn set_png(&mut self, id: TileId, bytes: &[u8]) -> bool {
        let Ok(img) = image::load_from_memory_with_format(bytes, image::ImageFormat::Png) else { return false };
        let img = img.to_rgba8();
        if img.width() != TILE as u32 || img.height() != TILE as u32 {
            return false;
        }
        self.tiles.insert(id, img.pixels().map(|p| p.0).collect());
        true
    }

    /// Recolors what an older look drew, from the tiles alone (land nobody has
    /// loaded since can't be drawn again): near-white snow takes the new
    /// snow's tint, keeping its shading.
    pub fn repaint_snow(&mut self) {
        for t in self.tiles.values_mut() {
            for p in t.iter_mut() {
                if p[3] > 0 && p[0] >= 225 && p[1] >= 230 && p[2] >= 235 {
                    p[0] = (p[0] as f32 * 206.0 / 238.0).round() as u8;
                    p[1] = (p[1] as f32 * 220.0 / 242.0).round() as u8;
                    p[2] = (p[2] as f32 * 238.0 / 248.0).round().min(255.0) as u8;
                }
            }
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

/// A world's tiles on disk (`<dir>/z/x/y.png` and `index.json`), kept up to
/// date as the world changes. A server steps it now and then; `index.json`
/// says each tile's revision, so whatever sends the tiles on (the fleet
/// node) knows which have changed.
pub struct Keeper {
    mosaic: Mosaic,
    dir: std::path::PathBuf,
    /// Columns loaded up to this count are drawn.
    seen: u64,
    rev: u64,
    revs: BTreeMap<String, u64>,
}

impl Keeper {
    /// Opens the folder, reading what an earlier run left in it.
    pub fn open(dir: &std::path::Path) -> Keeper {
        let mut k = Keeper { mosaic: Mosaic::default(), dir: dir.to_path_buf(), seen: 0, rev: 0, revs: BTreeMap::new() };
        let Some(index) = std::fs::read_to_string(dir.join("index.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return k };
        k.rev = index["rev"].as_u64().unwrap_or(0);
        let old_look = index["look"].as_u64().unwrap_or(1);
        for (name, rev) in index["tiles"].as_object().into_iter().flatten() {
            let parts: Vec<i32> = name.split('/').filter_map(|p| p.parse().ok()).collect();
            if let [z, x, y] = parts[..] {
                if std::fs::read(dir.join(format!("{name}.png"))).is_ok_and(|b| k.mosaic.set_png((z, x, y), &b)) {
                    k.revs.insert(name.clone(), rev.as_u64().unwrap_or(0));
                }
            }
        }
        if old_look < LOOK && !k.revs.is_empty() {
            k.mosaic.repaint_snow();
            k.rev += 1;
            let all: Vec<TileId> = k.mosaic.ids().collect();
            k.write(&all);
        }
        k
    }

    /// Whether anything has been drawn.
    pub fn has_tiles(&self) -> bool {
        !self.revs.is_empty()
    }

    /// Draws what's new or changed since the last step and writes the tiles
    /// that moved. Returns how many.
    pub fn step(&mut self, v: &mut Voxels, palette: &Palette) -> usize {
        let mut columns: Vec<IVec2> = v.since(self.seen).collect();
        if v.map_dirty.len() >= 65536 {
            columns = all_columns(v);
        } else {
            columns.extend(columns_of(v.map_dirty.iter().copied()));
        }
        v.map_dirty.clear();
        self.seen = v.serial;
        if columns.is_empty() {
            return 0;
        }
        columns.sort_by_key(|k| (k.y, k.x));
        columns.dedup();
        let touched = self.mosaic.draw(v, palette, &columns);
        if touched.is_empty() {
            return 0;
        }
        self.rev += 1;
        let touched: Vec<TileId> = touched.into_iter().collect();
        self.write(&touched);
        touched.len()
    }

    /// Writes these tiles (at the current revision) and the index.
    fn write(&mut self, touched: &[TileId]) {
        for id in touched {
            let name = format!("{}/{}/{}", id.0, id.1, id.2);
            let path = self.dir.join(format!("{name}.png"));
            match self.mosaic.png(*id) {
                Some(png) => {
                    if let Some(d) = path.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let tmp = path.with_extension("tmp");
                    if std::fs::write(&tmp, png).and_then(|_| std::fs::rename(&tmp, &path)).is_ok() {
                        self.revs.insert(name, self.rev);
                    }
                }
                None => {
                    let _ = std::fs::remove_file(&path);
                    self.revs.remove(&name);
                }
            }
        }
        let (w, n, e, s) = self.mosaic.bounds().unwrap_or((0, 0, 0, 0));
        let index = serde_json::json!({ "rev": self.rev, "tile": TILE, "max_zoom": MAX_ZOOM, "bounds": [w, n, e, s], "tiles": self.revs, "look": LOOK });
        let tmp = self.dir.join("index.json.tmp");
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(&tmp, index.to_string()).and_then(|_| std::fs::rename(&tmp, self.dir.join("index.json")));
    }
}

/// A place on the map: what the layer panel counts and the page marks.
/// Only what is public by its nature (the Green, the arches) or has been
/// found (a ruin whose cache someone opened); never a name a player typed.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Marker {
    pub kind: &'static str,
    pub name: String,
    pub x: i32,
    pub z: i32,
}

/// The ruins' lands as players know them (`creations/far-ruins`).
const RUIN_NAMES: &[(&str, &str)] = &[
    ("glare", "Sun shrine"),
    ("gold", "Lamplighter's rest"),
    ("gloaming", "Starwatch"),
    ("long_night", "Frozen cairn"),
    ("rainforest", "Vine shrine"),
    ("swamp", "Bog hut"),
];

fn vector(v: &serde_json::Value) -> Option<(i32, i32, i32)> {
    let a = v.get("__vector")?.as_array()?;
    let n = |i: usize| a.get(i).and_then(|x| x.as_f64()).map(|f| f.floor() as i32);
    Some((n(0)?, n(1)?, n(2)?))
}

/// What the map marks in a world: the Green and the arches, the villages
/// that have been built, and the ruins somebody has found, read from the base
/// creations' own stores (`villagers`, `far-ruins`). Ruins not yet found, and
/// villages only planned, are left out, so the map can't point at what
/// nobody has reached.
pub fn markers(store: &crate::script::Store) -> Vec<Marker> {
    let g = crate::world::GREEN;
    let mut out = vec![
        Marker { kind: "green", name: "The Green".into(), x: g.x as i32, z: g.z as i32 },
        Marker { kind: "arch", name: "The arches".into(), x: g.x as i32, z: crate::world::PORTAL_Z },
    ];
    if let Some(list) = store.data.get("villagers").and_then(|d| d.get("villages")).and_then(|v| v.as_array()) {
        for v in list {
            if v["built"] != true {
                continue;
            }
            let (Some((x, _, z)), Some(name)) = (vector(&v["at"]), v["name"].as_str()) else { continue };
            out.push(Marker { kind: "village", name: name.chars().take(40).collect(), x, z });
        }
    }
    if let Some(d) = store.data.get("far-ruins") {
        // a ruin's cache goes when it's opened, so one with no shut cache near it has been found
        let shut: Vec<(i32, i32)> = d.get("caches").and_then(|c| c.as_object()).into_iter().flatten().filter_map(|(k, _)| {
            let p: Vec<i32> = k.split(',').filter_map(|n| n.parse().ok()).collect();
            (p.len() == 3).then(|| (p[0], p[2]))
        }).collect();
        for r in d.get("ruins").and_then(|r| r.as_array()).into_iter().flatten() {
            if r["built"] != true {
                continue;
            }
            let (Some((x, _, z)), Some(land)) = (vector(&r["at"]), r["land"].as_str()) else { continue };
            if shut.iter().any(|(sx, sz)| (sx - x).abs() <= 16 && (sz - z).abs() <= 16) {
                continue;
            }
            let Some((_, name)) = RUIN_NAMES.iter().find(|(l, _)| *l == land) else { continue };
            out.push(Marker { kind: "ruin", name: (*name).into(), x, z });
        }
    }
    out
}

/// How late a player shows on the public map, and how coarsely.
pub const DOT_DELAY: f64 = 300.0;
pub const DOT_GRID: i32 = 8;

/// Where adults who asked to be on the public map were, kept so they can be
/// shown late: a place is given out only once it is `DOT_DELAY` seconds
/// old, and rounded to `DOT_GRID` blocks. Someone who has left or turned it off is
/// dropped at once, whatever the old samples say. A key starting with `~` is a younger player: shown as a dot with no
/// name. Adults come in by handle only when they opted in.
#[derive(Default)]
pub struct Dots {
    seen: std::collections::VecDeque<(f64, Vec<(String, i32, i32)>)>,
}

impl Dots {
    /// Notes who is where at `now` (seconds) and returns who to show.
    pub fn step(&mut self, now: f64, here: Vec<(String, f32, f32)>) -> Vec<Marker> {
        let now_here: Vec<String> = here.iter().map(|(h, _, _)| h.clone()).collect();
        let here = here.into_iter().map(|(h, x, z)| (h, x.floor() as i32, z.floor() as i32)).collect();
        self.seen.push_back((now, here));
        // the newest sample that is old enough; older ones can go
        while self.seen.len() > 1 && self.seen[1].0 <= now - DOT_DELAY {
            self.seen.pop_front();
        }
        let Some((at, list)) = self.seen.front() else { return vec![] };
        if *at > now - DOT_DELAY {
            return vec![];
        }
        let round = |v: i32| v.div_euclid(DOT_GRID) * DOT_GRID + DOT_GRID / 2;
        list.iter().filter(|(h, _, _)| now_here.contains(h)).map(|(h, x, z)| Marker { kind: "player", name: if h.starts_with('~') { String::new() } else { h.clone() }, x: round(*x), z: round(*z) }).collect()
    }
}
