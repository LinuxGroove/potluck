//! The web map's tiles (docs/public-maps-plan.md): they match the in-game map,
//! meet at their edges, zoom out by averaging and never show what's under the
//! surface.

use bevy::math::{IVec2, IVec3};
use potluck::blocks::AIR;
use potluck::map::{shade, surface, Palette};
use potluck::webmap::{Mosaic, MAX_ZOOM, TILE};
use potluck::world::{generate, WY};

fn island() -> potluck::world::Voxels {
    generate(7)
}

fn drawn(v: &potluck::world::Voxels) -> Mosaic {
    let mut m = Mosaic::default();
    m.draw(v, &Palette::default(), &potluck::webmap::all_columns(v));
    m
}

#[test]
fn a_pixel_is_what_the_game_map_draws() {
    let v = island();
    let m = drawn(&v);
    let p = Palette::default();
    // across a tile edge too: blocks 255 and 256 are in different tiles
    for (x, z) in [(10, 10), (255, 100), (256, 100), (300, 380), (100, 255), (100, 256)] {
        let c = surface(&v, x, z, WY);
        let north = surface(&v, x, z - 1, WY).top();
        let want = shade(&p, c, north);
        let tile = m.pixels((0, x.div_euclid(TILE), z.div_euclid(TILE))).expect("tile");
        assert_eq!(tile[(z.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize], want, "block {x},{z}");
    }
}

#[test]
fn a_zoom_out_is_the_mean_of_the_four_under_it() {
    let v = island();
    let m = drawn(&v);
    let (a, b, c, d) = (
        m.pixels((0, 0, 0)).unwrap()[(40 * TILE + 60) as usize],
        m.pixels((0, 0, 0)).unwrap()[(40 * TILE + 61) as usize],
        m.pixels((0, 0, 0)).unwrap()[(41 * TILE + 60) as usize],
        m.pixels((0, 0, 0)).unwrap()[(41 * TILE + 61) as usize],
    );
    let up = m.pixels((1, 0, 0)).unwrap()[(20 * TILE + 30) as usize];
    for i in 0..3 {
        assert_eq!(up[i] as u32, (a[i] as u32 + b[i] as u32 + c[i] as u32 + d[i] as u32) / 4);
    }
    assert!(m.pixels((MAX_ZOOM, 0, 0)).is_some(), "the island is in one tile at the top");
}

#[test]
fn land_nobody_has_here_is_left_empty() {
    let v = island();
    let m = drawn(&v);
    assert!(m.pixels((0, 40, 40)).is_none());
    let (w, n, e, s) = m.bounds().unwrap();
    assert!(w >= -TILE && n >= -TILE && e <= 3 * TILE && s <= 3 * TILE, "{w} {n} {e} {s}");
    // past the island's far edge is see-through
    let corner = m.pixels((0, 1, 1)).unwrap();
    assert_eq!(corner[(TILE * TILE - 1) as usize][3], 0);
}

#[test]
fn nothing_under_the_surface_changes_a_pixel() {
    let mut v = island();
    let before = drawn(&v).png((0, 0, 0)).unwrap();
    // hollow out a cave well under the ground at a few places
    for (x, z) in [(120, 120), (200, 90), (64, 200)] {
        let top = surface(&v, x, z, WY).y;
        for y in (top - 12)..(top - 3) {
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                v.set(IVec3::new(x + dx, y, z + dz), AIR);
            }
        }
    }
    assert_eq!(drawn(&v).png((0, 0, 0)).unwrap(), before);
}

#[test]
fn drawing_again_changes_only_the_tiles_that_moved() {
    let mut v = island();
    let mut m = Mosaic::default();
    m.draw(&v, &Palette::default(), &potluck::webmap::all_columns(&v));
    let top = surface(&v, 100, 100, WY).y;
    v.set(IVec3::new(100, top + 1, 100), potluck::blocks::PLANKS);
    let touched = m.draw(&v, &Palette::default(), &potluck::webmap::columns_of([IVec2::new(100, 100)]));
    let want: std::collections::BTreeSet<_> = (0..=MAX_ZOOM).map(|z| (z, 0, 0)).collect();
    assert_eq!(touched, want);
}

fn index(dir: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join("index.json")).unwrap()).unwrap()
}

#[test]
fn the_keeper_writes_tiles_and_says_which_moved() {
    let dir = std::env::temp_dir().join(format!("potluck-webmap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut v = island();
    let p = Palette::default();
    let mut k = potluck::webmap::Keeper::open(&dir);
    assert!(k.step(&mut v, &p) > 0);
    let first = index(&dir);
    assert_eq!(first["rev"], 1);
    assert!(dir.join("0/0/0.png").exists());
    // nothing changed: nothing written
    assert_eq!(k.step(&mut v, &p), 0);
    assert_eq!(index(&dir)["rev"], 1);
    // one block: only the tiles over it get the new revision
    let top = surface(&v, 100, 100, WY).y;
    v.set(IVec3::new(100, top + 1, 100), potluck::blocks::PLANKS);
    assert!(k.step(&mut v, &p) > 0);
    let now = index(&dir);
    assert_eq!(now["rev"], 2);
    for (name, rev) in now["tiles"].as_object().unwrap() {
        let over = (0..=MAX_ZOOM).any(|z| *name == format!("{z}/0/0"));
        assert_eq!(rev.as_u64().unwrap(), if over { 2 } else { 1 }, "{name}");
    }
    // a server starting again reads what it drew and finds nothing new
    let mut again = potluck::webmap::Keeper::open(&dir);
    assert_eq!(again.step(&mut v, &p), 0);
    assert_eq!(index(&dir)["tiles"], now["tiles"]);
    let _ = std::fs::remove_dir_all(&dir);
}
