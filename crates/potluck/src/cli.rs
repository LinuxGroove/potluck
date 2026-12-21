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
