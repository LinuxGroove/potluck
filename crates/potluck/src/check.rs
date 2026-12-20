//! Type checking creations as they're made. Luau's own type checker (its
//! new solver, from the luau-analysis crate, in Rust) reads a creation's
//! files with the API's types (`creations/types/potluck.d.luau`) standing
//! in for each `@potluck` module, and what it's sure of becomes a hint in
//! Look inside: a name the API doesn't have, a global that isn't one, the
//! wrong number of values, or a plain value of the wrong kind.
//!
//! It reports only those, in plain words. The checker finds much more in
//! code without type annotations (a creature's handlers have no type for
//! `self`, so it guesses one from how it's used), and none of that is sure
//! enough to put in front of someone making their first creature. Every
//! base creation checks with no hints; a test keeps it so. The checking
//! itself is the creation kit's `ck_check`; this is Potluck's types for it
//! and the thread that rechecks the player's own creations as they change.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;

pub use ck_check::Hint;

use crate::creations::{Creation, Library, Origin, TYPES};

/// Potluck's types for the kit's checker: each `@potluck` module and the
/// type in the types file that stands for it (a client half's `net` is
/// `ClientNet`).
pub const POTLUCK_TYPES: ck_check::Types = ck_check::Types {
    prefix: "potluck",
    source: TYPES,
    modules: &[("world", "World"), ("tweak", "Tweak"), ("game", "Game"), ("store", "Store"), ("input", "Input"), ("ui", "UI"), ("sound", "Sound"), ("net", "Net"), ("test", "Test"), ("sky", "Sky"), ("power", "Power"), ("portals", "Portals"), ("holo", "Holo"), ("arena", "Arena")],
    client: &[("net", "ClientNet")],
};

/// How many creations are checked at once.
const AT_ONCE: usize = 2;

/// The hints for each of a creation's Luau files (not its types folder).
pub fn check(creation: &Creation) -> Vec<Hint> {
    let (hints, gave_up) = ck_check::check(&POTLUCK_TYPES, &creation.files, creation.manifest.client.as_deref());
    for file in gave_up {
        warn!("the type checker gave up on {}'s {file}", creation.id);
    }
    hints
}

/// The hints for the player's own creations, checked on a thread of their
/// own whenever their files change.
#[derive(Resource, Default)]
pub struct Hints {
    /// By creation: a hash of the files checked, and what was found.
    pub by: BTreeMap<String, (u64, Vec<Hint>)>,
    /// Checks still running, by creation, with the hash they're for.
    running: Arc<Mutex<BTreeMap<String, (u64, Option<Vec<Hint>>)>>>,
}

impl Hints {
    /// A creation's hints, once its files as they are now were checked.
    pub fn of(&self, c: &Creation) -> Option<&[Hint]> {
        self.by.get(&c.id).filter(|(h, _)| *h == files_hash(c)).map(|(_, v)| v.as_slice())
    }
}

/// A hash of a creation's Luau files.
pub fn files_hash(c: &Creation) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (name, src) in c.files.iter().filter(|(n, _)| n.ends_with(".luau")) {
        name.hash(&mut h);
        src.hash(&mut h);
    }
    h.finish()
}

/// Starts a check of each of the player's own creations whose files
/// changed, and takes in the checks that finished.
pub fn keep_checking(lib: Res<Library>, mut hints: ResMut<Hints>) {
    let done: Vec<(String, u64, Vec<Hint>)> = {
        let mut running = hints.running.lock().unwrap();
        let ids: Vec<String> = running.iter().filter(|(_, (_, v))| v.is_some()).map(|(id, _)| id.clone()).collect();
        ids.into_iter().filter_map(|id| running.remove(&id).and_then(|(h, v)| Some((id, h, v?)))).collect()
    };
    for (id, hash, found) in done {
        for h in &found {
            info!("{id}: {h}");
        }
        hints.by.insert(id, (hash, found));
    }
    for c in lib.list.values().filter(|c| matches!(c.origin, Origin::Mine)) {
        let hash = files_hash(c);
        let mut running = hints.running.lock().unwrap();
        if hints.by.get(&c.id).is_some_and(|(h, _)| *h == hash) || running.get(&c.id).is_some_and(|(h, _)| *h == hash) {
            continue;
        }
        // a few at a time: the rest wait for a later frame
        if running.values().filter(|(_, v)| v.is_none()).count() >= AT_ONCE {
            break;
        }
        running.insert(c.id.clone(), (hash, None));
        drop(running);
        let (running, c) = (hints.running.clone(), c.clone());
        std::thread::spawn(move || {
            let found = check(&c);
            if let Some(slot) = running.lock().unwrap().get_mut(&c.id).filter(|(h, _)| *h == hash) {
                slot.1 = Some(found);
            }
        });
    }
}
