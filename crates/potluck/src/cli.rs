//! Checking creations from a terminal: `--test=` and `--typecheck=`, the same
//! on the game and on `potluck-server`. Each takes a creation's id, a folder
//! or `all`, and ends with 1 if anything failed (2 if there's no such one).

use crate::creations::{Creation, Library};
use crate::{testing, world};

/// Runs creations' own tests, each case in a fresh copy of the world from the
/// seed, and says how they went.
pub fn test(program: &str, what: &str, seed: u32) -> i32 {
    let lib = Library::load();
    let creations: Vec<Creation> = if what == "all" {
        lib.list.values().filter(|c| c.files.contains_key(testing::FILE)).cloned().map(|mut c| {
            c.knobs.clear();
            c
        }).collect()
    } else {
        match lib.to_test(what) {
            Ok(c) => vec![c],
            Err(e) => {
                eprintln!("{program}: {e}");
                return 2;
            }
        }
    };
    let world = world::generate(seed);
    let mut failed = 0;
    for c in &creations {
        let report = testing::run(c, &world);
        println!("{}", report.text());
        if !report.passed() {
            failed += 1;
        }
    }
    if creations.len() > 1 {
        println!("{} of {} creations passed their tests", creations.len() - failed, creations.len());
    }
    if failed > 0 { 1 } else { 0 }
}

/// What Luau's type checker is sure is wrong in creations.
pub fn typecheck(program: &str, what: &str) -> i32 {
    let lib = Library::load();
    let creations: Vec<Creation> = if what == "all" {
        lib.list.values().cloned().collect()
    } else {
        match lib.to_test(what) {
            Ok(c) => vec![c],
            Err(e) => {
                eprintln!("{program}: {e}");
                return 2;
            }
        }
    };
    let mut found = 0;
    for c in &creations {
        let hints = crate::check::check(c);
        if hints.is_empty() {
            println!("{}: nothing the type checker is sure is wrong", c.manifest.name);
        } else {
            found += 1;
            println!("{}:", c.manifest.name);
            for h in &hints {
                println!("  {h}");
            }
        }
    }
    if found > 0 { 1 } else { 0 }
}

/// Draws a world's web map into a folder (`z/x/y.png` and `index.json`), from
/// a saved world file or, with none, the island from the seed. For trying the
/// web map by hand and for servers that publish their own.
pub fn map(program: &str, out: &str, file: Option<&str>, seed: u32) -> i32 {
    let v = match file {
        Some(f) => match std::fs::read(f).ok().and_then(|b| crate::made::read_world(&b)) {
            Some(v) => v,
            None => {
                eprintln!("{program}: {f} isn't a saved world");
                return 2;
            }
        },
        None => world::generate(seed),
    };
    let mut m = crate::webmap::Mosaic::default();
    m.draw(&v, &crate::map::Palette::default(), &crate::webmap::all_columns(&v));
    let mut n = 0;
    for id in m.ids() {
        let Some(png) = m.png(id) else { continue };
        let path = std::path::Path::new(out).join(format!("{}/{}/{}.png", id.0, id.1, id.2));
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, png) {
            eprintln!("{program}: {}: {e}", path.display());
            return 2;
        }
        n += 1;
    }
    let (w, nn, e, s) = m.bounds().unwrap_or((0, 0, 0, 0));
    let index = serde_json::json!({ "tile": crate::webmap::TILE, "max_zoom": crate::webmap::MAX_ZOOM, "bounds": [w, nn, e, s], "tiles": n });
    let _ = std::fs::write(std::path::Path::new(out).join("index.json"), index.to_string());
    println!("{n} tiles in {out}");
    0
}
