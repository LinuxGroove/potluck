//! The Goals screen as a web to move about in, much as Minecraft shows its
//! advancements: a tab for each kind of thing to do (Getting started first),
//! and on each a tree per group, every goal joined to the one it comes
//! after. The arrows (or a pad's D-pad and left stick) go from goal to goal
//! and the view follows; the right stick, the wheel or a drag looks about.

use std::collections::{BTreeSet, HashMap};

use bevy::prelude::*;

use super::{button, note, Act, Item, Kind};
use crate::goals::Listed;

/// The tabs, by the kinds of things they hold.
pub const TABS: &[&str] = &["Getting started", "Crafting", "Homestead", "Exploring", "Battles", "More"];

/// Which tab a creation's group of goals is under; groups of players' own
/// creations go under More.
fn tab_of(group: &str) -> usize {
    match group {
        "Getting started" | "The island's story" | "Levels" => 0,
        "Tools and weapons" | "Mining" | "Smithing and cooking" | "Brewing" => 1,
        "Farming" | "Creatures" | "Building" | "Power" => 2,
        "Exploring" | "Travel" | "The deep" | "The Long Dusk" => 3,
        "Bosses" | "The Phoenix" => 4,
        _ => 5,
    }
}

/// The next goal to do: the first open goal not done, tab by tab, Getting
/// started first, then the island's story, then the rest in the order listed.
pub fn next(done: &BTreeSet<String>, lib: &crate::creations::Library) -> Option<Listed> {
    let mut all: Vec<Listed> = crate::goals::all().into_iter().filter(|l| crate::goals::here(l, lib)).collect();
    let first = |group: &str| match group {
        "Getting started" => 0,
        "The island's story" => 1,
        _ => 2,
    };
    // stable: the order within each stays the order listed
    all.sort_by_key(|l| (tab_of(&l.goal.group), first(&l.goal.group)));
    all.into_iter().find(|l| !done.contains(&l.key) && crate::goals::open(l, done))
}

/// The tabs there are goals for (More only when something is in it).
pub fn tabs() -> &'static [&'static str] {
    let more = crate::goals::all().iter().any(|l| tab_of(&l.goal.group) == TABS.len() - 1);
    if more { TABS } else { &TABS[..TABS.len() - 1] }
}

/// A goal (or the name a group's goals hang from) as it sits on the web.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub col: u16,
    pub row: u16,
    /// The item it hangs from.
    pub from: Option<usize>,
    pub state: State,
    /// What the panel under the web says of it.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// A group's name, not a goal.
    Hub,
    Locked,
    Open,
    Done,
}

/// The size of a goal on the web and the room between them, at 720 lines.
pub const NODE: Vec2 = Vec2::new(176.0, 54.0);
pub const PITCH: Vec2 = Vec2::new(216.0, 68.0);

/// What the screen says in a world that lists no goals, as a mini game's does
/// (goals come from the creations a world runs, and each world keeps its own).
pub fn no_goals() -> Vec<Item> {
    vec![
        note("This world has no goals."),
        note("Goals come from the creations a world runs, and each world keeps its own. Games run only their own game."),
        button("Back", Act::Back),
    ]
}

/// The screen's items: a line on how far along, the tab's web, and Back.
pub fn items(tab: usize, done: &BTreeSet<String>) -> Vec<Item> {
    let all = crate::goals::all();
    let tab = tab.min(tabs().len() - 1);
    let mine: Vec<&Listed> = all.iter().filter(|l| tab_of(&l.goal.group) == tab).collect();
    let did = |list: &[&Listed]| list.iter().filter(|l| done.contains(&l.key)).count();
    let everything: Vec<&Listed> = all.iter().collect();
    if all.is_empty() {
        return no_goals();
    }
    let mut v = vec![note(format!("{} of {} done here, {} of {} in all.", did(&mine), mine.len(), did(&everything), everything.len()))];
    if mine.is_empty() {
        v.push(note("No goals here yet. Creations can list their own."));
    }
    let here: HashMap<&str, usize> = mine.iter().enumerate().map(|(n, l)| (l.key.as_str(), n)).collect();
    let parent: Vec<Option<usize>> = mine.iter().map(|l| (!l.goal.after.is_empty()).then(|| here.get(crate::goals::after_key(l).as_str()).copied()).flatten()).collect();
    let mut children = vec![vec![]; mine.len()];
    for (n, p) in parent.iter().enumerate() {
        if let Some(p) = p {
            children[*p].push(n);
        }
    }
    let mut groups: Vec<&str> = vec![];
    for l in &mine {
        if !groups.contains(&l.goal.group.as_str()) {
            groups.push(&l.goal.group);
        }
    }
    // Getting started leads its tab
    let mut row = 0u16;
    let mut placed = vec![false; mine.len()];
    for group in groups {
        let hub = v.len();
        v.push(Item { label: group.to_string(), kind: Kind::Node(Node { col: 0, row, from: None, state: State::Hub, text: String::new() }) });
        // depth first, so a chain runs along its row and branches go under
        let mut stack: Vec<(usize, u16, usize)> = (0..mine.len()).rev().filter(|&n| parent[n].is_none() && mine[n].goal.group == group).map(|n| (n, 1, hub)).collect();
        // whether the goal before ended its branch
        let mut ended = false;
        while let Some((n, col, from)) = stack.pop() {
            if std::mem::replace(&mut placed[n], true) {
                continue;
            }
            if ended {
                row += 1;
            }
            let l = mine[n];
            let is_done = done.contains(&l.key);
            let (state, label, text) = if is_done {
                (State::Done, l.goal.title.clone(), format!("{}  (done)", l.goal.text))
            } else if crate::goals::open(l, done) {
                let xp = if l.goal.xp > 0 { format!("  ({} XP)", l.goal.xp) } else { String::new() };
                (State::Open, l.goal.title.clone(), format!("{}{xp}", l.goal.text))
            } else {
                let before = crate::goals::find(&crate::goals::after_key(l)).map(|b| b.goal.title).unwrap_or_default();
                (State::Locked, "Locked".to_string(), format!("Do \"{before}\" first."))
            };
            let at = v.len();
            v.push(Item { label, kind: Kind::Node(Node { col, row, from: Some(from), state, text }) });
            ended = children[n].is_empty();
            for &c in children[n].iter().rev() {
                stack.push((c, col + 1, at));
            }
        }
        row += 1;
    }
    v.push(button("Back", Act::Back));
    v
}

fn at(item: &Item) -> Option<Vec2> {
    match &item.kind {
        Kind::Node(n) if n.state != State::Hub => Some(Vec2::new(n.col as f32, n.row as f32) * PITCH),
        _ => None,
    }
}

/// Where the arrows go from `sel`: the nearest goal that way, or Back when
/// there's none below.
pub fn step(items: &[Item], sel: usize, way: IVec2) -> usize {
    if way == IVec2::ZERO {
        return sel;
    }
    let back = items.len().saturating_sub(1);
    let Some(from) = items.get(sel).and_then(at) else {
        // from Back, up to the last goal
        return if way.y < 0 { (0..items.len()).rev().find(|&i| at(&items[i]).is_some()).unwrap_or(sel) } else { sel };
    };
    let way_f = way.as_vec2();
    let across = Vec2::new(way_f.y, way_f.x).abs();
    (0..items.len())
        .filter_map(|i| {
            let d = at(&items[i])? - from;
            let ahead = d.dot(way_f);
            let aside = d.abs().dot(across);
            (ahead > 1.0).then(|| (i, ahead + aside * 3.0))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
        .unwrap_or(if way.y > 0 { back } else { sel })
}

/// The point of the web at the middle of the view: by the goal `anchor`, but
/// keeping the edges of the web from coming far in, then moved by `pan`.
pub fn middle(items: &[Item], anchor: usize, view: Vec2, pan: Vec2) -> Vec2 {
    let all: Vec<Vec2> = items.iter().filter_map(|i| match &i.kind {
        Kind::Node(n) => Some(Vec2::new(n.col as f32, n.row as f32) * PITCH),
        _ => None,
    }).collect();
    let lo = all.iter().copied().reduce(Vec2::min).unwrap_or_default() - NODE / 2.0 - 12.0;
    let hi = all.iter().copied().reduce(Vec2::max).unwrap_or_default() + NODE / 2.0 + 12.0;
    let want = items.get(anchor).and_then(at).unwrap_or(lo);
    // a web smaller than the view sits at its top left, where reading starts
    let hold = |v: f32, lo: f32, hi: f32, view: f32| if hi - lo <= view { lo + view / 2.0 } else { v.clamp(lo + view / 2.0, hi - view / 2.0) };
    let held = Vec2::new(hold(want.x, lo.x, hi.x, view.x), hold(want.y, lo.y, hi.y, view.y));
    (held + pan).clamp(lo, hi.max(lo))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_world_with_no_goals_says_so() {
        let v = no_goals();
        assert_eq!(v[0].label, "This world has no goals.");
        assert!(matches!(v.last().map(|i| &i.kind), Some(Kind::Button(_))));
    }

    #[test]
    fn goals_make_a_web_the_arrows_go_about() {
        let g = |id: &str, after: &str| crate::goals::Goal { id: id.into(), title: id.into(), text: String::new(), group: "Getting started".into(), after: after.into(), xp: 0, at: None };
        crate::goals::set("web-test", vec![g("web_a", ""), g("web_b", "web_a"), g("web_c", "web_a")]);
        let v = items(0, &["web-test/web_a".to_string()].into());
        let find = |name: &str| v.iter().position(|i| i.label == name && matches!(i.kind, Kind::Node(_))).unwrap();
        let (a, b, c) = (find("web_a"), find("web_b"), find("web_c"));
        assert_eq!(step(&v, a, IVec2::new(1, 0)), b);
        assert_eq!(step(&v, b, IVec2::new(0, 1)), c);
        assert_eq!(step(&v, c, IVec2::new(-1, 0)), a);
        let Kind::Node(n) = &v[c].kind else { panic!() };
        assert_eq!(n.from, Some(a));
        crate::goals::forget("web-test");
    }
}
