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

fn at(x: f64, y: f64, z: f64) -> serde_json::Value {
    serde_json::json!({ "__vector": [x, y, z] })
}

#[test]
fn the_map_marks_what_is_built_and_found_and_nothing_else() {
    let mut store = potluck::script::Store::default();
    store.data.entry("villagers".into()).or_default().insert(
        "villages".into(),
        serde_json::json!([
            { "name": "Oakbridge", "at": at(500.0, 30.0, -300.0), "built": true },
            { "name": "Not yet", "at": at(900.0, 30.0, 900.0), "built": false },
        ]),
    );
    let ruins = store.data.entry("far-ruins".into()).or_default();
    ruins.insert(
        "ruins".into(),
        serde_json::json!([
            { "land": "gold", "at": at(2000.0, 40.0, 100.0), "built": true },
            { "land": "swamp", "at": at(-800.0, 40.0, 700.0), "built": true },
            { "land": "glare", "at": at(3000.0, 40.0, 0.0), "built": false },
        ]),
    );
    // the swamp's cache is still shut, near its ruin
    ruins.insert("caches".into(), serde_json::json!({ "-795,41,705": "swamp" }));
    let m = potluck::webmap::markers(&store);
    let kinds: Vec<(&str, &str)> = m.iter().map(|m| (m.kind, m.name.as_str())).collect();
    assert_eq!(kinds, [("green", "The Green"), ("arch", "The arches"), ("village", "Oakbridge"), ("ruin", "Lamplighter's rest")]);
    let v = m.iter().find(|m| m.kind == "village").unwrap();
    assert_eq!((v.x, v.z), (500, -300));
    // another creation's store, even one that looks the same, marks nothing
    store.data.entry("somebody-elses".into()).or_default().insert("villages".into(), serde_json::json!([{ "name": "Spam", "at": at(1.0, 1.0, 1.0), "built": true }]));
    assert_eq!(potluck::webmap::markers(&store).len(), 4);
}

#[test]
fn players_show_five_minutes_late_rounded_and_only_while_here() {
    use potluck::webmap::{Dots, DOT_DELAY, DOT_GRID};
    let mut d = Dots::default();
    let at = |x: f32| vec![("ann".to_string(), x, -13.0)];
    assert!(d.step(0.0, at(100.0)).is_empty(), "nothing shows at once");
    assert!(d.step(100.0, at(200.0)).is_empty());
    // five minutes on, the first place is shown, not the newest, and roughly
    let shown = d.step(DOT_DELAY, at(300.0));
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].kind, "player");
    assert_eq!((shown[0].x, shown[0].z), (100 / DOT_GRID * DOT_GRID + DOT_GRID / 2, -16 + DOT_GRID / 2));
    // they turn it off or leave: gone at once
    assert!(d.step(DOT_DELAY + 30.0, vec![]).is_empty());
}

#[test]
fn a_younger_players_dot_has_no_name() {
    use potluck::webmap::{Dots, DOT_DELAY};
    let mut d = Dots::default();
    let here = || vec![("~7".to_string(), 50.0, 50.0)];
    d.step(0.0, here());
    let shown = d.step(DOT_DELAY, here());
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "");
}

#[test]
fn tiles_drawn_with_the_old_snow_are_repainted_once_when_opened() {
    let dir = std::env::temp_dir().join(format!("potluck-webmap-look-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("0/0")).unwrap();
    // a tile of the old flat white snow, and a pixel of grass, in an index with no look
    let mut img = image::RgbaImage::new(TILE as u32, TILE as u32);
    for (i, p) in img.pixels_mut().enumerate() {
        *p = if i == 0 { image::Rgba([60, 140, 60, 255]) } else { image::Rgba([255, 255, 255, 255]) };
    }
    img.save(dir.join("0/0/0.png")).unwrap();
    std::fs::write(dir.join("index.json"), r#"{"rev":5,"tile":256,"max_zoom":4,"bounds":[0,0,256,256],"tiles":{"0/0/0":5}}"#).unwrap();
    let _k = potluck::webmap::Keeper::open(&dir);
    let done = index(&dir);
    assert_eq!(done["look"], potluck::webmap::LOOK);
    assert_eq!(done["rev"], 6, "the node sends the repainted tile again");
    assert_eq!(done["tiles"]["0/0/0"], 6);
    let out = image::open(dir.join("0/0/0.png")).unwrap().to_rgba8();
    assert_eq!(out.get_pixel(0, 0).0, [60, 140, 60, 255], "grass is left alone");
    let snow = out.get_pixel(5, 5).0;
    assert!(snow[0] < 235 && snow[2] > snow[0], "snow is bluer and darker: {snow:?}");
    // opened again: nothing more to do
    let _again = potluck::webmap::Keeper::open(&dir);
    assert_eq!(index(&dir)["rev"], 6);
    let _ = std::fs::remove_dir_all(&dir);
}
