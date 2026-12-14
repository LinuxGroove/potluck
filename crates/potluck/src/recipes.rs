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

/// One recipe: what it makes, how many, and what it takes. A recipe with a
/// `shape` is laid out in the crafting grid as drawn (rows of names, "" for
/// an empty square, never more than 3 by 3, trimmed of empty edges, and
/// mirrored left to right works too); one without is shapeless, and takes
/// what `want` says in any squares. At a station with a `block` the grid is
/// how it's made. `exact` recipes (cuts) take exactly the named blocks, where
/// "Planks" in any other takes any wood's planks, and `hand` ones fit the
/// 2 by 2 grid in the backpack.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub give: String,
    pub n: u32,
    pub want: Vec<(String, u32)>,
    pub note: String,
    #[serde(default)]
    pub shape: Vec<Vec<String>>,
    #[serde(default)]
    pub exact: bool,
    #[serde(default)]
    pub hand: bool,
}

/// One creation's recipes for one station ("Table", "Anvil", "Furnace"). A
/// `block` (say "Table") means the station is a crafting grid, opened by
/// using that block, and its recipes are laid out there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub creation: String,
    pub station: String,
    pub rows: Vec<Row>,
    #[serde(default)]
    pub block: String,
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
    set_at(creation, station, rows, "");
}

/// The same, for a station that's a crafting grid opened by using `block`
/// (empty for one that isn't).
pub fn set_at(creation: &str, station: &str, rows: Vec<Row>, block: &str) {
    let mut b = book();
    if let Some(e) = b.iter_mut().find(|e| e.creation == creation && e.station == station) {
        if e.rows != rows || e.block != block {
            e.rows = rows;
            e.block = block.to_string();
            GENERATION.fetch_add(1, Ordering::AcqRel);
        }
        return;
    }
    if b.iter().filter(|e| e.creation == creation).count() >= MAX_STATIONS {
        return;
    }
    b.push(Entry { creation: creation.to_string(), station: station.to_string(), rows, block: block.to_string() });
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

/// Whether using this block opens a crafting grid: some station's block.
pub fn grid_block(block: &str) -> bool {
    book().iter().any(|e| !e.block.is_empty() && e.block == block)
}

/// Whether any crafting grid is in the book (the backpack has its 2 by 2).
pub fn has_grid() -> bool {
    book().iter().any(|e| !e.block.is_empty())
}

/// The grid's squares, row by row, 3 by 3 (a 2 by 2 uses the top left): a
/// thing's name and how many of it.
pub type Cells = [Option<(String, u32)>; 9];

/// A recipe the grid makes: where it's kept, the recipe, what one making
/// takes (by what's really in the squares), and how many times over the
/// squares have enough for.
#[derive(Clone, Debug, PartialEq)]
pub struct Matched {
    pub creation: String,
    pub station: String,
    pub index: usize,
    pub row: Row,
    pub used: Vec<(String, u32)>,
    pub times: u32,
}

/// Whether a thing in a square is what a recipe names: the name itself, or
/// for "Planks" (in a recipe that isn't a cut) any wood's planks.
pub fn fits(want: &str, have: &str, exact: bool) -> bool {
    want == have || (!exact && want == "Planks" && have.ends_with(" planks"))
}

/// Every recipe the grid's squares make, in the book's order. `size` is 2 for
/// the backpack's grid (only `hand` recipes that fit it) or 3 for a table's.
pub fn matches(size: usize, cells: &Cells) -> Vec<Matched> {
    let size = size.clamp(2, 3);
    // what's in the squares, inside the grid's size
    let at = |r: usize, c: usize| if r < size && c < size { cells[r * 3 + c].as_ref().filter(|(_, n)| *n > 0) } else { None };
    let mut any = false;
    let (mut r0, mut r1, mut c0, mut c1) = (3, 0, 3, 0);
    for r in 0..3 {
        for c in 0..3 {
            if at(r, c).is_some() {
                any = true;
                (r0, r1, c0, c1) = (r0.min(r), r1.max(r), c0.min(c), c1.max(c));
            }
        }
    }
    let mut out = vec![];
    if !any {
        return out;
    }
    let (h, w) = (r1 - r0 + 1, c1 - c0 + 1);
    let mut have: Vec<(String, u32)> = vec![];
    for r in 0..size {
        for c in 0..size {
            if let Some((name, n)) = at(r, c) {
                match have.iter_mut().find(|(k, _)| k == name) {
                    Some(e) => e.1 += n,
                    None => have.push((name.clone(), *n)),
                }
            }
        }
    }
    let known = |r: &Row| crate::items::by_name(&r.give).is_some() && r.want.iter().all(|(w, _)| crate::items::by_name(w).is_some());
    for e in book().iter().filter(|e| !e.block.is_empty()) {
        for (index, row) in e.rows.iter().enumerate() {
            if (size == 2 && !row.hand) || !known(row) {
                continue;
            }
            let used = if row.shape.is_empty() {
                shapeless(row, &have)
            } else if row.shape.len() == h && row.shape[0].len() == w {
                shaped(row, |r, c| at(r0 + r, c0 + c).map(|(n, _)| n.as_str()), w).or_else(|| shaped(row, |r, c| at(r0 + r, c0 + w - 1 - c).map(|(n, _)| n.as_str()), w))
            } else {
                None
            };
            let Some(used) = used else { continue };
            let mut times = used.iter().map(|(name, k)| have.iter().find(|(h, _)| h == name).map_or(0, |(_, n)| n / k)).min().unwrap_or(0);
            if row.shape.is_empty() {
                // a shapeless recipe takes everything laid out, a whole number of
                // times over: a spare pile of one thing makes it another recipe
                let whole = have.iter().all(|(name, n)| used.iter().find(|(u, _)| u == name).map_or(0, |(_, k)| k * times) == *n);
                if !whole {
                    continue;
                }
            } else {
                // a shaped recipe takes one from each square it covers, so the
                // thinnest square says how many times
                let thinnest = (0..size).flat_map(|r| (0..size).map(move |c| (r, c))).filter_map(|(r, c)| at(r, c).map(|(_, n)| *n)).min().unwrap_or(0);
                times = times.min(thinnest);
            }
            if times > 0 {
                out.push(Matched { creation: e.creation.clone(), station: e.station.clone(), index, row: row.clone(), used, times });
            }
        }
    }
    out
}

/// What a shaped recipe takes from squares laid out as it is, or None when
/// they differ.
fn shaped<'a>(row: &Row, square: impl Fn(usize, usize) -> Option<&'a str>, w: usize) -> Option<Vec<(String, u32)>> {
    let mut used: Vec<(String, u32)> = vec![];
    for (r, line) in row.shape.iter().enumerate() {
        for c in 0..w {
            let want = line.get(c).map(|s| s.as_str()).unwrap_or("");
            match (want, square(r, c)) {
                ("", None) => {}
                (want, Some(have)) if !want.is_empty() && fits(want, have, row.exact) => match used.iter_mut().find(|(k, _)| k == have) {
                    Some(e) => e.1 += 1,
                    None => used.push((have.to_string(), 1)),
                },
                _ => return None,
            }
        }
    }
    Some(used)
}

/// What a shapeless recipe takes from what's in the squares: every kind it
/// wants in the amounts it says, and nothing else in the grid.
fn shapeless(row: &Row, have: &[(String, u32)]) -> Option<Vec<(String, u32)>> {
    let mut left: Vec<(String, u32)> = have.to_vec();
    let mut used: Vec<(String, u32)> = vec![];
    for (want, k) in &row.want {
        let mut need = *k;
        // the name itself first, then anything that does for it
        let order: Vec<usize> = left.iter().enumerate().filter(|(_, (n, _))| n == want).map(|(i, _)| i).chain(left.iter().enumerate().filter(|(_, (n, _))| n != want && fits(want, n, row.exact)).map(|(i, _)| i)).collect();
        for i in order {
            let take = need.min(left[i].1);
            if take > 0 {
                left[i].1 -= take;
                need -= take;
                match used.iter_mut().find(|(n, _)| *n == left[i].0) {
                    Some(e) => e.1 += take,
                    None => used.push((left[i].0.clone(), take)),
                }
            }
        }
        if need > 0 {
            return None;
        }
    }
    // anything in the grid the recipe doesn't take spoils it
    let extra = have.iter().any(|(n, _)| !used.iter().any(|(u, _)| u == n));
    if extra || used.is_empty() {
        return None;
    }
    Some(used)
}

/// Whether a thing is in any recipe, as what it makes or what it takes.
pub fn is_in_book(name: &str) -> (bool, bool) {
    let b = book();
    let made = b.iter().any(|e| e.rows.iter().any(|r| r.give == name));
    let used = b.iter().any(|e| e.rows.iter().any(|r| r.want.iter().any(|(w, _)| w == name)));
    (made, used)
}

/// A recipe laid out on the grid as a player would: a shaped one as drawn
/// (one of each thing a square), a shapeless one with a pile of each thing
/// it takes in a square of its own.
pub fn laid_out(row: &Row) -> Cells {
    let mut cells: Cells = Default::default();
    if row.shape.is_empty() {
        // the backpack's grid is the top left two by two
        let spots: &[usize] = if row.hand { &[0, 1, 3, 4] } else { &[0, 1, 2, 3, 4, 5, 6, 7, 8] };
        for (name_k, &i) in row.want.iter().zip(spots) {
            cells[i] = Some((name_k.0.clone(), name_k.1));
        }
    } else {
        for (r, line) in row.shape.iter().enumerate() {
            for (c, name) in line.iter().enumerate() {
                if !name.is_empty() {
                    cells[r * 3 + c] = Some((name.clone(), 1));
                }
            }
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(give: &str, want: &[(&str, u32)]) -> Row {
        Row { give: give.into(), n: 1, want: want.iter().map(|(w, n)| (w.to_string(), *n)).collect(), ..Default::default() }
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

    fn shaped_row(give: &str, rows: &[&[&str]], exact: bool) -> Row {
        let shape: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect();
        let mut want: Vec<(String, u32)> = vec![];
        for n in shape.iter().flatten().filter(|n| !n.is_empty()) {
            match want.iter_mut().find(|(k, _)| k == n) {
                Some(e) => e.1 += 1,
                None => want.push((n.clone(), 1)),
            }
        }
        Row { give: give.into(), n: 1, want, shape, exact, hand: false, ..Default::default() }
    }

    fn cells(list: &[(usize, &str, u32)]) -> Cells {
        let mut c: Cells = Default::default();
        for (i, n, k) in list {
            c[*i] = Some((n.to_string(), *k));
        }
        c
    }

    #[test]
    fn the_grid_matches_shapes_anywhere_mirrored_and_shapeless_in_any_squares() {
        set_at(
            "grid-test",
            "Test table",
            vec![
                shaped_row("Wooden pickaxe", &[&["Planks", "Planks", "Planks"], &["", "Stick", ""], &["", "Stick", ""]], false),
                shaped_row("Stone axe", &[&["Stone", "Stone"], &["Stone", "Stick"], &["", "Stick"]], false),
                Row { give: "Torch".into(), n: 4, want: vec![("Coal".into(), 1), ("Stick".into(), 1)], hand: true, ..Default::default() },
                Row { give: "Table".into(), n: 1, want: vec![("Planks".into(), 4)], hand: true, shape: vec![vec!["Planks".into(); 2]; 2], ..Default::default() },
            ],
            "Table",
        );
        let find = |m: Vec<Matched>| m.into_iter().filter(|m| m.creation == "grid-test").map(|m| (m.row.give, m.times, m.used)).collect::<Vec<_>>();
        // the pickaxe, laid out as it is, with a stack of sticks for four
        let laid = cells(&[(0, "Planks", 9), (1, "Birch planks", 2), (2, "Planks", 1), (4, "Stick", 4), (7, "Stick", 8)]);
        let m = find(matches(3, &laid));
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].0, "Wooden pickaxe");
        assert_eq!(m[0].1, 1, "the one of planks in the last square, and of birch, is all there are of those");
        assert!(m[0].2.contains(&("Birch planks".to_string(), 1)), "any wood's planks do: {:?}", m[0].2);
        // the same, somewhere else on the grid and mirrored, is the same
        let moved = cells(&[(0, "Stick", 3), (3, "Stick", 3), (6, "Planks", 3), (7, "Planks", 3), (8, "Planks", 3)]);
        assert!(find(matches(3, &moved)).is_empty(), "upside down isn't the pickaxe");
        let low = cells(&[(3, "Planks", 1), (4, "Planks", 1), (5, "Planks", 1), (7, "Stick", 1), (8 - 0, "Stick", 1)]);
        assert!(find(matches(3, &low)).is_empty(), "a stick under the corner isn't under the middle");
        let right = cells(&[(0, "Planks", 1), (1, "Planks", 1), (2, "Planks", 1), (4, "Stick", 1), (7, "Stick", 1)]);
        assert_eq!(find(matches(3, &right)).len(), 1);
        // the axe, and its mirror
        let axe = cells(&[(0, "Stone", 1), (1, "Stone", 1), (3, "Stone", 1), (4, "Stick", 1), (7, "Stick", 1)]);
        assert_eq!(find(matches(3, &axe)).first().map(|m| m.0.as_str()), Some("Stone axe"));
        let flipped = cells(&[(0, "Stone", 1), (1, "Stone", 1), (4, "Stone", 1), (3, "Stick", 1), (6, "Stick", 1)]);
        assert_eq!(find(matches(3, &flipped)).first().map(|m| m.0.as_str()), Some("Stone axe"), "mirrored left to right");
        // an extra thing in the grid spoils it
        let extra = cells(&[(0, "Stone", 1), (1, "Stone", 1), (3, "Stone", 1), (4, "Stick", 1), (7, "Stick", 1), (8, "Coal", 1)]);
        assert!(find(matches(3, &extra)).is_empty());
        // shapeless: any squares, piles allowed, nothing else
        let torch = cells(&[(8, "Stick", 3), (2, "Coal", 3)]);
        let m = find(matches(3, &torch));
        assert_eq!((m[0].0.as_str(), m[0].1), ("Torch", 3));
        let spare = find(matches(3, &cells(&[(0, "Stick", 1), (1, "Coal", 1), (2, "Coal", 1)])));
        assert!(spare.is_empty(), "a spare thing in the squares makes it something else: {spare:?}");
        // the backpack's 2 by 2 takes only what's `hand`, and only its own squares
        assert!(find(matches(2, &laid)).is_empty());
        let table = cells(&[(0, "Planks", 4), (1, "Planks", 4), (3, "Planks", 4), (4, "Planks", 4)]);
        assert_eq!(find(matches(2, &table)).first().map(|m| m.0.as_str()), Some("Table"));
        assert_eq!(find(matches(3, &table)).first().map(|m| (m.0.as_str(), m.1)), Some(("Table", 4)));
        let wide = cells(&[(0, "Planks", 1), (1, "Planks", 1), (2, "Planks", 1), (3, "Planks", 1)]);
        assert!(find(matches(2, &wide)).is_empty(), "the third square isn't in a 2 by 2");
        assert!(find(matches(3, &Default::default())).is_empty());
        forget("grid-test");
    }
}
