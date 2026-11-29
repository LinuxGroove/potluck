//! The recipe book (world 0.29): what creations say they make, so the item
//! guide can show it. A creation that crafts (the Workbench, the anvil, the
//! furnace, the kiln) tells the game its recipes with `world.recipes`, as the
//! same table its own code crafts from, so the book can't drift from the
//! game. The host sends the book to everyone who joins and whenever it
//! changes (`table`, `adopt`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// The most recipes one creation may put on one station, and the most
/// stations it may name.
pub const MAX_ROWS: usize = 1024;
pub const MAX_STATIONS: usize = 12;
/// The most kinds of thing one recipe takes.
pub const MAX_WANT: usize = 8;

/// The station whose recipes can be made from the item guide at any table.
pub const TABLE: &str = "Table";

/// One recipe: what it makes, how many, and what it takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub give: String,
    pub n: u32,
    pub want: Vec<(String, u32)>,
    pub note: String,
}

/// One creation's recipes for one station ("Table", "Anvil", "Furnace").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub creation: String,
    pub station: String,
    pub rows: Vec<Row>,
}

static BOOK: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn book() -> std::sync::MutexGuard<'static, Vec<Entry>> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Changes each time the book does.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

/// A creation's recipes for a station, as it said them. Saying the same
/// again changes nothing.
pub fn set(creation: &str, station: &str, rows: Vec<Row>) {
    let mut b = book();
    if let Some(e) = b.iter_mut().find(|e| e.creation == creation && e.station == station) {
        if e.rows != rows {
            e.rows = rows;
            GENERATION.fetch_add(1, Ordering::AcqRel);
        }
        return;
    }
    if b.iter().filter(|e| e.creation == creation).count() >= MAX_STATIONS {
        return;
    }
    b.push(Entry { creation: creation.to_string(), station: station.to_string(), rows });
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// A creation stopped: its recipes go with it.
pub fn forget(creation: &str) {
    let mut b = book();
    let n = b.len();
    b.retain(|e| e.creation != creation);
    if b.len() != n {
        GENERATION.fetch_add(1, Ordering::AcqRel);
    }
}

/// The whole book, for sending.
pub fn table() -> Vec<Entry> {
    book().clone()
}

/// Takes a host's book as it is (a guest's world is the host's).
pub fn adopt(entries: &[Entry]) {
    let mut b = book();
    if *b != entries {
        *b = entries.to_vec();
        GENERATION.fetch_add(1, Ordering::AcqRel);
    }
}

/// One recipe found in the book: which creation and station keep it, its
/// place there (from 0) and the recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub creation: String,
    pub station: String,
    pub index: usize,
    pub row: Row,
}

/// A recipe in the book, by where it's kept.
pub fn get(creation: &str, station: &str, index: usize) -> Option<Row> {
    book().iter().find(|e| e.creation == creation && e.station == station).and_then(|e| e.rows.get(index).cloned())
}

/// Every recipe that makes a thing (`used` false), or takes it (true), in the
/// order the book keeps them. Recipes naming something this game doesn't
/// have (a creation that isn't here) are left out.
pub fn find(name: &str, used: bool) -> Vec<Found> {
    let known = |r: &Row| crate::items::by_name(&r.give).is_some() && r.want.iter().all(|(w, _)| crate::items::by_name(w).is_some());
    let mut out = vec![];
    for e in book().iter() {
        for (index, row) in e.rows.iter().enumerate() {
            let hit = if used { row.want.iter().any(|(w, _)| w == name) } else { row.give == name };
            if hit && known(row) {
                out.push(Found { creation: e.creation.clone(), station: e.station.clone(), index, row: row.clone() });
            }
        }
    }
    out
}

/// Whether a thing is in any recipe, as what it makes or what it takes.
pub fn is_in_book(name: &str) -> (bool, bool) {
    let b = book();
    let made = b.iter().any(|e| e.rows.iter().any(|r| r.give == name));
    let used = b.iter().any(|e| e.rows.iter().any(|r| r.want.iter().any(|(w, _)| w == name)));
    (made, used)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(give: &str, want: &[(&str, u32)]) -> Row {
        Row { give: give.into(), n: 1, want: want.iter().map(|(w, n)| (w.to_string(), *n)).collect(), note: String::new() }
    }

    #[test]
    fn the_book_finds_what_makes_and_uses_a_thing() {
        set("recipes-test", "Test bench", vec![row("Planks", &[("Oak log", 1)]), row("Table", &[("Planks", 6)]), row("Nothing here", &[("Planks", 1)])]);
        let made = find("Planks", false);
        assert!(made.iter().any(|f| f.creation == "recipes-test" && f.index == 0));
        let used: Vec<_> = find("Planks", true).into_iter().filter(|f| f.creation == "recipes-test").collect();
        // the recipe for something the game hasn't is left out
        assert_eq!(used.len(), 1);
        assert_eq!(used[0].row.give, "Table");
        assert_eq!(get("recipes-test", "Test bench", 1).map(|r| r.give), Some("Table".into()));
        let g = generation();
        set("recipes-test", "Test bench", vec![row("Planks", &[("Oak log", 1)]), row("Table", &[("Planks", 6)]), row("Nothing here", &[("Planks", 1)])]);
        assert_eq!(generation(), g, "saying the same again changes nothing");
        forget("recipes-test");
        assert!(find("Table", false).iter().all(|f| f.creation != "recipes-test"));
    }
}
