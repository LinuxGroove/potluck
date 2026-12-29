//! Goals (world 0.35): things worth doing, shown on the Goals screen and
//! announced when a player does one, as Minecraft's advancements are. A
//! creation lists its goals with `world.goals` and hands one to a player with
//! `world.achieve`; the game keeps who has done what (`Store.goals`, by
//! name), sends each player their own list, and the host sends the book of
//! goals to everyone who joins and whenever it changes (`table`, `adopt`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use bevy::prelude::*;
use bevy::math::Vec3;

/// The most goals one creation may list, and the longest of each part.
pub const MAX_GOALS: usize = 128;
pub const MAX_TITLE: usize = 40;
pub const MAX_TEXT: usize = 120;
pub const MAX_GROUP: usize = 24;
/// The most XP one goal gives.
pub const MAX_XP: u32 = 100;

/// One goal. `after` is the id (in the same creation) of the goal that opens
/// this one: until it's done this one shows only as "Locked".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub id: String,
    pub title: String,
    pub text: String,
    pub group: String,
    pub after: String,
    pub xp: u32,
    /// Where the story points (story mode, PROTOCOL 73): the middle of the
    /// block on the ground to walk to, and how wide the ground arrows spread
    /// there (0 for none). None for an ordinary goal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<(Vec3, f32)>,
}

/// One creation's goals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub creation: String,
    pub goals: Vec<Goal>,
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

/// What a goal is called everywhere: its creation and its own id.
pub fn key(creation: &str, id: &str) -> String {
    format!("{creation}/{id}")
}

/// A creation's goals, as it said them. Saying the same again changes nothing.
pub fn set(creation: &str, goals: Vec<Goal>) {
    let mut b = book();
    if let Some(e) = b.iter_mut().find(|e| e.creation == creation) {
        if e.goals != goals {
            e.goals = goals;
            GENERATION.fetch_add(1, Ordering::AcqRel);
        }
        return;
    }
    b.push(Entry { creation: creation.to_string(), goals });
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// A creation stopped: its goals go with it.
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

/// Takes a host's book as it is.
pub fn adopt(entries: &[Entry]) {
    let mut b = book();
    if *b != entries {
        *b = entries.to_vec();
        GENERATION.fetch_add(1, Ordering::AcqRel);
    }
}

/// One goal with its full key.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub key: String,
    pub goal: Goal,
}

/// Every goal, creation by creation in the order they were listed.
pub fn all() -> Vec<Listed> {
    book().iter().flat_map(|e| e.goals.iter().map(|g| Listed { key: key(&e.creation, &g.id), goal: g.clone() })).collect()
}

/// Whether a goal belongs where the player is: its creation runs in this
/// world and, while a mini game is played, it's that game's own.
pub fn here(l: &Listed, lib: &crate::creations::Library) -> bool {
    let by = l.key.split('/').next().unwrap_or("");
    lib.running.iter().any(|r| r == by) && (!lib.minigame_running() || lib.is_minigame(by))
}

/// A goal by its full key.
pub fn find(k: &str) -> Option<Listed> {
    let (creation, id) = k.split_once('/')?;
    book().iter().find(|e| e.creation == creation).and_then(|e| e.goals.iter().find(|g| g.id == id)).map(|g| Listed { key: k.to_string(), goal: g.clone() })
}

/// The groups goals are in, in the order they first appear.
pub fn groups(list: &[Listed]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in list {
        if !out.contains(&l.goal.group) {
            out.push(l.goal.group.clone());
        }
    }
    out
}

/// Whether a goal is open to a player who has done `done`: it needs nothing,
/// or what it comes after is done.
pub fn open(l: &Listed, done: &std::collections::BTreeSet<String>) -> bool {
    l.goal.after.is_empty() || done.contains(&after_key(l))
}

/// The full key of the goal this one comes after: `after` is an id in the
/// same creation, or (world 0.36) another creation's goal as `creation/id`,
/// so a creation can hang its goals on the base goals' chains.
pub fn after_key(l: &Listed) -> String {
    if l.goal.after.contains('/') {
        l.goal.after.clone()
    } else {
        key(l.key.split('/').next().unwrap_or(""), &l.goal.after)
    }
}

/// How many goals of a group are done, and how many there are.
pub fn progress(list: &[Listed], group: &str, done: &std::collections::BTreeSet<String>) -> (usize, usize) {
    let all = list.iter().filter(|l| l.goal.group == group);
    let total = all.clone().count();
    (all.filter(|l| done.contains(&l.key)).count(), total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(id: &str, after: &str) -> Goal {
        Goal { id: id.into(), title: id.into(), text: String::new(), group: "G".into(), after: after.into(), xp: 0, at: None }
    }

    #[test]
    fn goals_open_when_what_they_follow_is_done() {
        set("goals-test", vec![goal("a", ""), goal("b", "a")]);
        let list: Vec<_> = all().into_iter().filter(|l| l.key.starts_with("goals-test/")).collect();
        let mut done = std::collections::BTreeSet::new();
        assert!(open(&list[0], &done));
        assert!(!open(&list[1], &done));
        done.insert("goals-test/a".to_string());
        assert!(open(&list[1], &done));
        assert_eq!(find("goals-test/b").unwrap().goal.after, "a");
        let (d, t) = progress(&list, "G", &done);
        assert_eq!((d, t), (1, 2));
        forget("goals-test");
        assert!(find("goals-test/b").is_none());
    }

    #[test]
    fn a_mini_game_shows_only_its_own_goals() {
        let l = |by: &str| Listed { key: key(by, "a"), goal: goal("a", "") };
        let mut lib = crate::creations::Library::default();
        assert!(!here(&l("luck-of-the-pot"), &lib), "not running here");
        lib.running = vec!["luck-of-the-pot".into()];
        assert!(here(&l("luck-of-the-pot"), &lib));
        lib.running.push("bedwars".into());
        assert!(!here(&l("luck-of-the-pot"), &lib) && here(&l("bedwars"), &lib));
    }
}
