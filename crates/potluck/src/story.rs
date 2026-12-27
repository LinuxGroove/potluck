//! Ground arrows for story goals (story mode): a trail of flat chevrons on
//! the ground, from the player to a goal's place, updated as both move. A
//! goal gets a place in `potluck.toml`'s story creation with `world.goals`'
//! `at = ...`; the game draws the arrows when the goal is open (its `after`
//! done or nothing to come after) and the player hasn't done it yet.
//!
//! The trail is the straight line to the goal (story mode's towns are on the
//! island, near enough that straight is fair); each chevron sits on
//! the ground where it lands, floating just over the grass, swelling in turn.
//! Off in Settings, Map (Story arrows: main story only / all quests / off).

use bevy::prelude::*;

use crate::blocks;
use crate::creations::Library;
use crate::goals;
use crate::player::Me;
use crate::settings::Settings;
use crate::ui::{Focus, Screen};
use crate::world::Voxels;

/// How many chevrons the trail has.
const ARROWS: usize = 24;
/// Blocks between chevrons.
const GAP: f32 = 2.0;
/// How far above the ground they float: clear of most grass, still down
/// where it's plain they mark the ground.
const ABOVE: f32 = 0.4;
/// How near the player and the goal they come.
const CLEAR: f32 = 1.6;
/// Seconds a pulse takes to walk the trail.
const PULSE: f32 = 1.6;

#[derive(Component)]
pub struct Arrow;

/// A chevron pointing along -z, in eighths of a block as the blocks'
/// pictures are: gold on a dark rim, so it reads on grass, sand and snow.
fn chevron() -> Mesh {
    let part = |x: i32, z: f32, size: Vec3, y: f32, c: [f32; 4]| {
        let m = Cuboid::from_size(size / 8.0).mesh().build().translated_by(Vec3::new(x as f32, y, z) / 8.0);
        let n = m.count_vertices();
        m.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![c; n])
    };
    let (gold, rim) = ([1.0, 0.62, 0.12, 1.0], [0.16, 0.07, 0.02, 1.0]);
    let mut out: Option<Mesh> = None;
    for x in -3..=3i32 {
        let z = x.abs() as f32 - 1.5;
        for m in [part(x, z, Vec3::new(1.0, 0.5, 2.0), 0.25, gold), part(x, z, Vec3::new(1.6, 0.4, 2.7), 0.0, rim)] {
            match &mut out {
                Some(o) => o.merge(&m).expect("the same kind of boxes"),
                None => out = Some(m),
            }
        }
    }
    out.unwrap()
}

/// One set of chevrons, made once and reused.
fn make(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
    let mesh = meshes.add(chevron());
    let mat = mats.add(StandardMaterial { unlit: true, ..default() });
    for _ in 0..ARROWS {
        commands.spawn((Arrow, bevy::light::NotShadowCaster, Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::default(), Visibility::Hidden));
    }
    mat
}

/// Which open goal, if any, leads the arrows on: the first undone, open
/// goal with a place, in the book's order (so the story's list order rules).
/// `all` takes guild quests' too (a goal whose group isn't Story). Only
/// goals of the world being played count (`goals::here`): in a mini game
/// that's its own, if it has any with a place.
fn target(me: &Me, lib: &Library, story_arrows: &str) -> Option<(Vec3, f32)> {
    if story_arrows == "off" {
        return None;
    }
    let done = me.done.as_ref()?;
    for l in goals::all() {
        let Some((at, spread)) = l.goal.at else { continue };
        if done.contains(&l.key) || !goals::here(&l, lib) {
            continue;
        }
        if story_arrows != "all" && !l.goal.group.starts_with("Story") && !lib.minigame_running() {
            continue;
        }
        if !goals::open(&l, done) {
            continue;
        }
        return Some((at, spread));
    }
    None
}

/// Draws the trail each frame.
pub fn draw(
    mut commands: Commands,
    me: Res<Me>,
    focus: Res<Focus>,
    settings: Res<Settings>,
    lib: Res<Library>,
    voxels: Option<Res<Voxels>>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut made: Local<Option<(Handle<StandardMaterial>, Vec<Entity>)>>,
    mut arrows: Query<(Entity, &mut Transform, &mut Visibility), With<Arrow>>,
) {
    if !focus.playing() || !matches!(focus.screen, Screen::Playing | Screen::Panel | Screen::Chat) {
        for (_, _, mut v) in &mut arrows {
            *v = Visibility::Hidden;
        }
        return;
    }
    let mat = made.get_or_insert_with(|| (make(&mut commands, &mut meshes, &mut mats), vec![])).0.clone();
    let _ = mat;
    let Some(voxels) = voxels else { return };
    let Some((to, spread)) = target(&me, &lib, &settings.story_arrows) else {
        for (_, _, mut v) in &mut arrows {
            *v = Visibility::Hidden;
        }
        return;
    };
    // counted from the goal, so each stays where it is as the player walks
    let way = Vec2::new(to.x - me.pos.x, to.z - me.pos.z);
    let len = way.length();
    let way = way.normalize_or_zero();
    let last = ((len - CLEAR) / GAP).floor().max(0.0) as usize;
    let n = last.min(ARROWS);
    let now = time.elapsed_secs();
    let mut seen = 0;
    for (_e, mut t, mut v) in &mut arrows {
        if seen >= n {
            *v = Visibility::Hidden;
            continue;
        }
        let i = seen;
        seen += 1;
        let p = Vec2::new(to.x, to.z) - way * ((last - i) as f32 * GAP);
        // on the ground, not up in a tree over it
        let (x, z) = (p.x.floor() as i32, p.y.floor() as i32);
        let mut y = voxels.top(x, z);
        for _ in 0..40 {
            let b = voxels.get(x, y, z);
            if !(blocks::is_leaves(b) || blocks::is_log(b) || b == blocks::AIR) {
                break;
            }
            y -= 1;
        }
        t.translation = Vec3::new(p.x, y as f32 + 1.0 + ABOVE, p.y);
        t.rotation = Quat::from_rotation_y((-way.x).atan2(-way.y));
        // each swells gently in turn, one after the other toward the goal
        let wave = 0.5 + 0.5 * ((now / PULSE - i as f32 / 8.0) * std::f32::consts::TAU).cos();
        t.scale = Vec3::splat((1.0 + spread * 0.06) * (0.92 + 0.16 * wave * wave * wave));
        *v = Visibility::Inherited;
    }
    // keep the count straight when the query outlives the local
    let listed: Vec<_> = arrows.iter().map(|(e, _, _)| e).collect();
    made.as_mut().unwrap().1 = listed;
}

/// The goals screen says which open goal the arrows point at, if any.
pub fn hint(me: &Me, lib: &Library, settings: &Settings) -> Option<String> {
    target(me, lib, &settings.story_arrows).map(|_| "Follow the arrows on the ground.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_keep_to_the_story_and_out_of_mini_games() {
        let goal = |group: &str| goals::Goal { id: "a".into(), title: "A".into(), text: String::new(), group: group.into(), after: String::new(), xp: 0, at: Some((Vec3::ONE, 0.0)) };
        goals::set("story-arrows-test", vec![goal("Story")]);
        let mut me = Me::default();
        me.done = Some(Default::default());
        let mut lib = Library::default();
        assert!(target(&me, &lib, "main").is_none(), "the story isn't in this world");
        lib.running = vec!["story-arrows-test".into()];
        assert!(target(&me, &lib, "main").is_some());
        assert!(target(&me, &lib, "off").is_none());
        lib.running.push("bedwars".into());
        assert!(target(&me, &lib, "all").is_none(), "a mini game with nowhere to point");
        // a game that points somewhere itself has its arrows
        goals::set("bedwars", vec![goal("Rounds")]);
        assert!(target(&me, &lib, "main").is_some());
        goals::forget("bedwars");
        goals::forget("story-arrows-test");
    }
}
