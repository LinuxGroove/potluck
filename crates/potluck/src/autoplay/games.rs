//! Each game's own plan: what to do first, what next, from what the map
//! says, once nobody has said anything else.

use bevy::prelude::*;

use super::goal::Goal;
use super::sense;
use super::skills::*;
use super::{Auto, Ctx, Game};

/// Works out what the map says about this player's place in it (their bed,
/// their forge) as soon as the blocks round them are here.
pub fn learn(a: &mut Auto, cx: &Ctx) {
    if a.game != Game::BedWars || a.map.own_bed.is_some() {
        return;
    }
    let beds = sense::beds(cx.v, cell(a.spawn), 12);
    let Some((name, at)) = beds.into_iter().min_by(|(_, p), (_, q)| centre(*p).distance(a.spawn).total_cmp(&centre(*q).distance(a.spawn))) else {
        return;
    };
    // the island's middle is where the player stands; its bed is four back from it, its forge five forward
    let back = Vec3::new(a.spawn.x - centre(at).x, 0.0, a.spawn.z - centre(at).z).normalize_or_zero();
    a.map.own_bed = Some(name.clone());
    a.map.forge = Some(Vec3::new(a.spawn.x + back.x * 5.0, a.spawn.y, a.spawn.z + back.z * 5.0));
    info!("autoplay[{}]: my bed is the {name} at {at}; the forge is at {:.0}", a.name, a.map.forge.unwrap());
}

/// The goals to do next, when there's nothing queued and nobody said what to do.
pub fn next(a: &mut Auto, cx: &Ctx) -> Vec<Goal> {
    // the blocks round the start take a moment to arrive: plans made before
    // then find no bed, no shopkeeper, no crates and burn their goals
    let need = if a.game == Game::BedWars && a.map.own_bed.is_none() { 25 } else { 3 };
    if a.map.waited < need {
        a.map.waited += 1;
        return vec![Goal::Wait { seconds: 1.0 }];
    }
    let stage = a.stage;
    a.stage += 1;
    let again = a.arrivals > 1;
    match a.game {
        Game::BedWars => {
            // the islands are ~55 blocks apart, a bridge takes a block a step: four stacks of wool, then more
            let iron = if stage == 1 { 24 } else if again { 8 } else { 16 };
            match stage {
                0 | 1 => vec![
                    Goal::Collect { item: "Iron ingot".into(), count: iron },
                    Goal::Buy { items: vec!["wool".into(), "wool".into(), "wool".into(), if stage == 1 { "sword".into() } else { "wool".into() }] },
                    Goal::BreakBed { team: None },
                ],
                _ => vec![Goal::Hunt { player: None }],
            }
        }
        Game::SkyWars => match stage {
            0 => vec![Goal::Wait { seconds: if again { 1.0 } else { 6.0 } }, Goal::Loot],
            1 => {
                // the middle's crates are the ones far from the start
                let far = sense::find_blocks(cx.v, cell(cx.me.pos), 48, (-10, 10), |n| n == "Loot crate").into_iter().find(|p| centre(*p).distance(a.spawn) > 14.0);
                match far {
                    Some(p) => vec![Goal::GoTo { at: [p.x as f32 + 0.5, p.y as f32, p.z as f32 + 0.5], within: Some(2.5) }, Goal::Loot],
                    None => vec![],
                }
            }
            _ => vec![Goal::Hunt { player: None }],
        },
        Game::BuildBattle => match stage {
            0 => vec![Goal::Wait { seconds: 1.0 }, Goal::Build { plan: Some("house".into()) }],
            _ => vec![Goal::Idle],
        },
        Game::ZoneRush => vec![Goal::HoldZone],
        Game::Wrangle => vec![Goal::Wrangle { count: None }],
        Game::Trapsmith => match stage {
            0 if a.arrivals <= 1 => vec![Goal::Build { plan: Some("course".into()) }, Goal::Race],
            _ => vec![Goal::Race],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_game_has_a_plan() {
        let world = crate::tests::world();
        let net = crate::net::Net::default();
        let herd = crate::creatures::Herd::default();
        let me = crate::player::Me::default();
        let cx = Ctx { me: &me, v: &world, net: &net, herd: &herd };
        for game in [Game::BedWars, Game::SkyWars, Game::BuildBattle, Game::ZoneRush, Game::Wrangle, Game::Trapsmith] {
            let mut a = Auto::for_test();
            a.game = game;
            assert!(!next(&mut a, &cx).is_empty() || game == Game::SkyWars, "{game:?} starts with something to do");
        }
    }

    #[test]
    fn bed_wars_learns_its_island_from_the_bed() {
        let mut world = crate::tests::world();
        let bed = crate::blocks::by_name("Orange bed");
        let Some(bed) = bed else { return };
        // an island's bed four blocks behind where the player stands, the forge five in front
        world.set(IVec3::new(200, 101, -540), bed);
        let net = crate::net::Net::default();
        let herd = crate::creatures::Herd::default();
        let me = crate::player::Me::default();
        let cx = Ctx { me: &me, v: &world, net: &net, herd: &herd };
        let mut a = Auto::for_test();
        a.game = Game::BedWars;
        a.spawn = Vec3::new(200.5, 101.0, -536.5);
        learn(&mut a, &cx);
        assert_eq!(a.map.own_bed.as_deref(), Some("Orange bed"));
        let f = a.map.forge.unwrap();
        assert!((f.z - -531.5).abs() < 1.0 && (f.x - 200.5).abs() < 1.0, "the forge is on the far side of the player from the bed: {f}");
    }
}
