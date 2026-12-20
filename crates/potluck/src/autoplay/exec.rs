//! Doing a goal, a frame at a time, and answering the creation's questions.

use bevy::prelude::*;

use super::goal::Goal;
use super::nav;
use super::sense;
use super::skills::*;
use super::{Auto, Ctx, Status};
use crate::input::Controls;
use crate::items;
use crate::script::Panel;

/// How long a goal may take before it's called failed, in seconds.
const LONG: f32 = 120.0;

/// Does one frame of a goal.
pub fn run(a: &mut Auto, goal: &Goal, cx: &Ctx, c: &mut Controls, dt: f32) -> Status {
    let me = cx.me;
    match goal {
        Goal::Auto => {
            a.auto = true;
            Status::Done
        }
        Goal::Idle => {
            c.look.x = 0.02;
            Status::Running
        }
        Goal::Wait { seconds } => {
            if a.since >= *seconds {
                Status::Done
            } else {
                Status::Running
            }
        }
        Goal::GoTo { at, within } => go_to(a, cx, c, Vec3::from(*at), within.unwrap_or(1.2), dt),
        Goal::BridgeTo { at, within } => {
            let to = Vec3::from(*at);
            if bridge(a, cx, c, &to, within.unwrap_or(1.5), dt) {
                Status::Done
            } else if block_slot(me).is_none() {
                Status::Failed("no blocks to bridge with".into())
            } else {
                Status::Running
            }
        }
        Goal::Follow { player } => match sense::players(cx.net).into_iter().find(|(n, _)| n.eq_ignore_ascii_case(player)) {
            Some((_, p)) => {
                if flat(me.pos, p) > 3.0 {
                    go_to(a, cx, c, p, 2.5, dt);
                }
                Status::Running
            }
            None => Status::Failed(format!("nobody called {player} here")),
        },
        Goal::Hunt { player } => hunt(a, cx, c, player.as_deref(), dt),
        Goal::BreakBed { team } => break_bed(a, cx, c, team.as_deref(), dt),
        Goal::Collect { item, count } => collect(a, cx, c, item, *count, dt),
        Goal::Buy { items } => buy(a, cx, c, items, dt),
        Goal::Loot => loot(a, cx, c, dt),
        Goal::HoldZone => hold_zone(a, cx, c, dt),
        Goal::Wrangle { count } => super::wrangle::run(a, cx, c, *count, dt),
        Goal::Build { plan } => super::course::build(a, cx, c, plan.as_deref(), dt),
        Goal::Race => super::course::race(a, cx, c, dt),
    }
}

/// Walks to a point by a route, and bridges where the route runs out.
pub fn go_to(a: &mut Auto, cx: &Ctx, c: &mut Controls, to: Vec3, within: f32, dt: f32) -> Status {
    if flat(cx.me.pos, to) <= within && (cx.me.pos.y - to.y).abs() < 4.0 {
        return Status::Done;
    }
    if a.since > LONG {
        return Status::Failed(format!("took over {LONG:.0} s to get to {to:.0}"));
    }
    match walk(a, cx, c, to, within, dt) {
        Walk::Moving => {
            a.axis = IVec3::ZERO;
            Status::Running
        }
        Walk::Arrived => Status::Done,
        Walk::Stranded => {
            if block_slot(cx.me).is_none() {
                // nothing to bridge with: look about for a way, and say so
                if a.since > 20.0 {
                    return Status::Failed(format!("no way on foot to {to:.0} and no blocks to bridge with"));
                }
                return Status::Running;
            }
            bridge(a, cx, c, &to, within, dt);
            Status::Running
        }
    }
}

fn hunt(a: &mut Auto, cx: &Ctx, c: &mut Controls, who: Option<&str>, dt: f32) -> Status {
    let me = cx.me;
    let list = sense::players(cx.net);
    let near = |p: &Vec3| p.y > 40.0 && (p.y - me.pos.y).abs() < 30.0;
    let target = match who {
        Some(w) => match list.iter().find(|(n, _)| n.eq_ignore_ascii_case(w)) {
            Some((_, p)) => Some(*p),
            None => return Status::Failed(format!("nobody called {w} here")),
        },
        None => list.iter().map(|(_, p)| *p).filter(near).min_by(|x, y| x.distance(me.pos).total_cmp(&y.distance(me.pos))),
    };
    let Some(p) = target else {
        // nobody in sight: look around
        c.look.x = 0.02;
        return Status::Running;
    };
    let d = p - me.pos;
    let near_flat = Vec2::new(d.x, d.z).length();
    if near_flat < 12.0 && d.y.abs() < 6.0 {
        let _ = face(me, c, p + Vec3::Y, dt);
        if let Some(s) = slot_named(me, "sword") {
            c.hotbar_slot = Some(s);
        }
        if near_flat > 2.2 {
            go_ahead(me, c, cx.v, &p, dt);
        }
        c.break_held = true;
        c.break_pressed = a.swung > 0.45;
        if c.break_pressed {
            a.swung = 0.0;
        }
    } else {
        go_to(a, cx, c, p, 2.0, dt);
    }
    Status::Running
}

/// Where a bed's blocks are and what it's called: the nearest enemy bed.
fn pick_bed(a: &mut Auto, cx: &Ctx, team: Option<&str>) -> Option<(String, IVec3)> {
    let mine = a.map.own_bed.clone();
    let found = sense::beds(cx.v, cell(a.spawn), 70);
    found
        .into_iter()
        .filter(|(n, _)| Some(n) != mine.as_ref())
        .filter(|(n, _)| team.is_none_or(|t| n.to_ascii_lowercase().starts_with(&t.to_ascii_lowercase())))
        .min_by(|(_, p), (_, q)| centre(*p).distance(cx.me.pos).total_cmp(&centre(*q).distance(cx.me.pos)))
}

fn break_bed(a: &mut Auto, cx: &Ctx, c: &mut Controls, team: Option<&str>, dt: f32) -> Status {
    let me = cx.me;
    if a.since > 150.0 {
        return Status::Failed("couldn't break the bed in time".into());
    }
    // keep the same bed until it's gone
    let (name, at) = match a.g.bed.clone() {
        Some(b) => b,
        None => match pick_bed(a, cx, team) {
            Some(b) => {
                info!("autoplay[{}]: going for the {} at {}", a.name, b.0, b.1);
                a.g.bed = Some(b.clone());
                b
            }
            None => return Status::Failed("no other bed to break".into()),
        },
    };
    if nav::name(cx.v, at) != name {
        // gone: any other block of it left? then that's the bed
        let rest = sense::beds(cx.v, at, 2).into_iter().find(|(n, _)| *n == name);
        match rest {
            Some((_, p)) => {
                a.g.bed = Some((name, p));
                return Status::Running;
            }
            None => return Status::Done,
        }
    }
    let to = centre(at) + Vec3::Y * 0.5;
    if me.eye().distance(to) > 3.8 {
        // stand beside it: the nearest standable cell round it
        let spot = a.g.cell.filter(|_| a.since < 200.0).unwrap_or_else(|| {
            let mut best = None;
            for dx in -3..=3 {
                for dz in -3..=3 {
                    let p = at + IVec3::new(dx, 0, dz);
                    if (dx != 0 || dz != 0) && nav::standable(cx.v, p) && (dx.abs() + dz.abs()) >= 2 {
                        let dist = centre(p).distance(me.pos);
                        if best.is_none_or(|(_, d)| dist < d) {
                            best = Some((p, dist));
                        }
                    }
                }
            }
            best.map(|(p, _)| p).unwrap_or(at)
        });
        a.g.cell = Some(spot);
        // closing in but making no headway: the bed is walled in, so dig a way to it
        let d = me.eye().distance(to);
        if a.g.lost <= 0.0 || d < a.g.lost - 0.5 {
            a.g.lost = d;
            a.g.t0 = a.since;
        }
        if d < 14.0 && a.since - a.g.t0 > 8.0 {
            if a.since - a.g.t0 < 8.2 {
                info!("autoplay[{}]: the bed is walled in; digging toward it", a.name);
            }
            let _ = face(me, c, to, dt);
            c.break_held = true;
            go_ahead(me, c, cx.v, &to, dt);
            return Status::Running;
        }
        return match go_to(a, cx, c, centre(spot), 1.0, dt) {
            Status::Failed(why) => Status::Failed(why),
            _ => Status::Running,
        };
    }
    let _ = face(me, c, to, dt);
    c.break_held = true;
    Status::Running
}

/// The forge: where the Bed Wars island's iron comes from, found from the bed.
fn collect(a: &mut Auto, cx: &Ctx, c: &mut Controls, item: &str, count: u32, dt: f32) -> Status {
    let me = cx.me;
    if have(me, item) >= count {
        return Status::Done;
    }
    if a.since > 60.0 {
        warn!("autoplay[{}]: only {} {item} after a minute", a.name, have(me, item));
        return Status::Done;
    }
    let Some(forge) = a.map.forge else {
        return Status::Failed("no forge found: no bed near the start to work it out from".into());
    };
    if flat(me.pos, forge) > 0.9 {
        return go_to(a, cx, c, forge, 0.6, dt);
    }
    c.look.x = 0.01;
    Status::Running
}

/// Which category of the shop an offer is in, by the words of its name.
fn category_of(word: &str) -> Option<&'static str> {
    let w = word.to_ascii_lowercase();
    let any = |list: &[&str]| list.iter().any(|k| w.contains(k));
    if any(&["wool", "terracotta", "glass", "duskstone", "plank", "ladder"]) {
        Some("Blocks")
    } else if any(&["sword"]) {
        Some("Swords")
    } else if any(&["armor"]) {
        Some("Armor")
    } else if any(&["pickaxe", "axe", "shears"]) {
        Some("Tools")
    } else if any(&["apple", "fireball", "egg", "alarm"]) {
        Some("Handy")
    } else {
        None
    }
}

fn buy(a: &mut Auto, cx: &Ctx, c: &mut Controls, items: &[String], dt: f32) -> Status {
    let me = cx.me;
    if a.g.phase == 0 {
        a.shop.wants = items.to_vec();
        a.shop.visits = 0;
        a.shop.bought = 0;
        a.g.phase = 1;
    }
    if a.shop.wants.is_empty() || a.shop.visits > 40 {
        let held: Vec<String> = (0..items::HOTBAR).filter(|&i| !me.pockets.0[i].empty()).map(|i| format!("{} {}", me.pockets.0[i].count, items::name(me.pockets.0[i].thing))).collect();
        info!("autoplay[{}]: shopped: bought {} offers, carrying {}", a.name, a.shop.bought, held.join(", "));
        return Status::Done;
    }
    if a.since > 90.0 {
        return Status::Failed(format!("couldn't finish shopping: still wanted {:?}", a.shop.wants));
    }
    let keepers = sense::bodies(cx.herd, me.pos, "shopkeeper");
    let Some(k) = keepers.first() else {
        return Status::Failed("no shopkeeper in sight".into());
    };
    let at = k.pos;
    if flat(me.pos, at) > 2.4 {
        return match go_to(a, cx, c, at, 2.0, dt) {
            Status::Failed(w) => Status::Failed(w),
            _ => Status::Running,
        };
    }
    let ready = face(me, c, at + Vec3::new(0.0, 0.9, 0.0), dt);
    if ready && a.interacted > 1.2 {
        a.interacted = 0.0;
        c.interact = true;
    }
    Status::Running
}

fn loot(a: &mut Auto, cx: &Ctx, c: &mut Controls, dt: f32) -> Status {
    let me = cx.me;
    if a.since > 100.0 {
        return Status::Done;
    }
    // wear what came out (armor goes on with Interact)
    if a.g.phase == 1 {
        let wearable = (0..items::HOTBAR).find(|&i| {
            let s = me.pockets.0[i];
            let n = items::name(s.thing).to_ascii_lowercase();
            !s.empty() && ["cap", "helmet", "coat", "leggings", "boots"].iter().any(|k| n.ends_with(k)) && a.g.tried < 12
        });
        match wearable {
            Some(i) => {
                c.hotbar_slot = Some(i);
                if me.slot == i && a.interacted > 0.7 {
                    a.interacted = 0.0;
                    a.g.tried += 1;
                    c.interact = true;
                }
                return Status::Running;
            }
            None => return Status::Done,
        }
    }
    let crates = sense::find_blocks(cx.v, cell(me.pos), 16, (-6, 8), |n| n == "Loot crate").into_iter().filter(|p| !a.g.skip.contains(p)).collect::<Vec<_>>();
    let Some(&crate_at) = crates.first() else {
        a.g.phase = 1;
        return Status::Running;
    };
    if a.g.cell != Some(crate_at) {
        a.g.cell = Some(crate_at);
        a.g.uses = 0;
        a.g.crate_since = a.since;
    }
    if a.since - a.g.crate_since > 14.0 {
        warn!("autoplay[{}]: gave up on the crate at {crate_at}", a.name);
        a.g.skip.push(crate_at);
        return Status::Running;
    }
    let to = centre(crate_at);
    if flat(me.pos, to) > 2.3 || (me.pos.y - crate_at.y as f32).abs() > 2.5 {
        if let Status::Failed(_) = go_to(a, cx, c, to, 1.8, dt) {
            a.g.skip.push(crate_at);
        }
        return Status::Running;
    }
    let ready = face(me, c, to + Vec3::Y * 0.5, dt);
    if ready && a.interacted > 0.9 {
        a.interacted = 0.0;
        c.interact = true;
    }
    Status::Running
}

fn hold_zone(a: &mut Auto, cx: &Ctx, c: &mut Controls, dt: f32) -> Status {
    let me = cx.me;
    // the zone is the yellow patch on the floor
    if a.map.zone.is_none() || a.since < 0.1 {
        let cells = sense::find_blocks(cx.v, cell(me.pos), 40, (-4, 3), |n| n == "Yellow wool");
        a.map.zone = sense::extent(&sense::biggest_group(&cells)).map(|(mid, lo, hi)| (mid, (hi - lo).as_vec3().max_element() * 0.5));
    }
    let Some((mid, radius)) = a.map.zone else {
        return if a.since > 20.0 { Status::Failed("no yellow zone in sight".into()) } else { Status::Running };
    };
    // the teams take turns, so both score: a spell each, by which side of the zone they started on
    let side = if a.spawn.x < mid.x { 0 } else { 1 };
    let turn_len = 14.0;
    let my_turn = (((a.round_t / turn_len) as u32) + side) % 2 == 0 || a.map.alone;
    if my_turn {
        if flat(me.pos, mid) > (radius - 1.0).max(0.8) {
            return match go_to(a, cx, c, mid, (radius - 1.0).max(0.8), dt) {
                Status::Failed(w) => Status::Failed(w),
                _ => Status::Running,
            };
        }
        // stand about in it
        c.look.x = 0.02;
        if (a.round_t * 0.7).sin() > 0.97 && me.on_ground {
            c.jump = true;
            c.jump_pressed = true;
        }
    } else if flat(me.pos, mid) < radius + 3.0 {
        // step out and give the other team their turn
        let out = mid + (me.pos - mid).normalize_or_zero() * (radius + 5.0);
        go_to(a, cx, c, Vec3::new(out.x, me.pos.y, out.z), 1.0, dt);
    } else {
        c.look.x = 0.03;
    }
    Status::Running
}

/// What to pick on a panel the creation opened, or None to close it.
pub fn answer(a: &mut Auto, p: &Panel) -> Option<u32> {
    let title = p.title.as_str();
    let n = p.choices.len() as u32;
    match title {
        "Pick a theme" => Some(a.seed % n.max(1)),
        "Rate this build" => Some(3 + (a.seed.wrapping_add(n) % 3).min(n.saturating_sub(2))),
        "Shop" => {
            a.shop.visits += 1;
            // "You have: 12 iron, 3 gold."
            a.shop.have.clear();
            for part in p.text.trim_start_matches("You have:").split(',') {
                let mut w = part.split_whitespace();
                if let (Some(num), Some(kind)) = (w.next().and_then(|x| x.parse::<u32>().ok()), w.next()) {
                    a.shop.have.insert(kind.trim_end_matches('.').to_string(), num);
                }
            }
            let want = a.shop.wants.first()?.clone();
            let Some(cat) = category_of(&want) else {
                warn!("autoplay[{}]: don't know where to buy {want}", a.name);
                a.shop.wants.remove(0);
                return None;
            };
            p.choices.iter().position(|ch| ch.starts_with(cat)).map(|i| i as u32)
        }
        t if ["Blocks", "Swords", "Armor (kept)", "Tools (kept)", "Handy things"].contains(&t) => {
            let back = n.saturating_sub(1);
            let Some(want) = a.shop.wants.first().cloned() else { return Some(back) };
            let word = want.to_ascii_lowercase();
            let Some(i) = p.choices.iter().position(|ch| ch.to_ascii_lowercase().contains(&word) && !ch.eq_ignore_ascii_case("back")) else {
                // not on this page
                if category_of(&want).is_some_and(|k| t.starts_with(k)) {
                    warn!("autoplay[{}]: no offer matching {want}", a.name);
                    a.shop.wants.remove(0);
                }
                return Some(back);
            };
            // "16 wool: 4 iron"
            let (cost, pay) = p.choices[i].rsplit(':').next().map(|t| {
                let mut w = t.split_whitespace();
                (w.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(u32::MAX), w.next().unwrap_or("").to_string())
            }).unwrap_or((u32::MAX, String::new()));
            let held = a.shop.have.get(&pay).copied().unwrap_or(0);
            a.shop.wants.remove(0);
            if held >= cost {
                a.shop.have.insert(pay, held - cost);
                a.shop.bought += 1;
                Some(i as u32)
            } else {
                info!("autoplay[{}]: can't afford {want} yet ({held}/{cost} {pay})", a.name);
                Some(back)
            }
        }
        // anything else it didn't ask for: close it
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::Panel;

    fn panel(title: &str, text: &str, choices: &[&str]) -> Panel {
        serde_json::from_value(serde_json::json!({ "creation": "bedwars", "ask": 1, "title": title, "text": text, "choices": choices })).unwrap()
    }

    #[test]
    fn shopping_goes_through_the_panels() {
        let mut a = Auto::for_test();
        a.shop.wants = vec!["wool".into(), "sword".into()];
        let shop = panel("Shop", "You have: 6 iron, 1 gold", &["Blocks", "Swords", "Armor (kept)", "Tools (kept)", "Handy things"]);
        assert_eq!(answer(&mut a, &shop), Some(0), "wool is in Blocks");
        let blocks = panel("Blocks", "", &["16 wool: 4 iron", "16 terracotta: 12 iron", "Back"]);
        assert_eq!(answer(&mut a, &blocks), Some(0));
        assert_eq!(a.shop.have.get("iron"), Some(&2), "paid for it");
        assert_eq!(a.shop.wants, vec!["sword".to_string()]);
        let shop = panel("Shop", "You have: 2 iron, 1 gold", &["Blocks", "Swords", "Armor (kept)", "Tools (kept)", "Handy things"]);
        assert_eq!(answer(&mut a, &shop), Some(1), "a sword is in Swords");
        let swords = panel("Swords", "", &["Stone sword: 10 iron", "Iron sword: 7 gold", "Back"]);
        // the first sword named in the offers: it can't be afforded, so back out and give up on it
        assert_eq!(answer(&mut a, &swords), Some(2));
        assert!(a.shop.wants.is_empty());
        assert_eq!(answer(&mut a, &shop), None, "nothing more to buy: close it");
    }

    #[test]
    fn other_panels_are_answered_or_closed() {
        let mut a = Auto::for_test();
        assert!(answer(&mut a, &panel("Pick a theme", "", &["Castle", "Farm", "Ship"])).is_some());
        assert!(answer(&mut a, &panel("Team upgrades", "", &["Sharp swords"])).is_none());
        let r = answer(&mut a, &panel("Rate this build", "", &["1", "2", "3", "4", "5"])).unwrap();
        assert!(r >= 3 && r < 5, "it's generous");
    }

    #[test]
    fn offers_belong_to_categories() {
        assert_eq!(category_of("Wool"), Some("Blocks"));
        assert_eq!(category_of("iron sword"), Some("Swords"));
        assert_eq!(category_of("copper armor"), Some("Armor"));
        assert_eq!(category_of("fireball"), Some("Handy"));
        assert_eq!(category_of("dragon"), None);
    }
}
