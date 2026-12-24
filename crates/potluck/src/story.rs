//! Ground arrows for story goals (story mode): a trail of flat chevrons on
//! the ground, from the player to a goal's place, updated as both move. A
//! goal gets a place in `potluck.toml`'s story creation with `world.goals`'
//! `at = ...`; the game draws the arrows when the goal is open (its `after`
//! done or nothing to come after) and the player hasn't done it yet.
//!
//! The trail is the straight line to the goal (story mode's towns are on the
//! island, near enough that straight is fair); each chevron sits on
//! `voxels.top` where it lands, a little above the grass, pulsing in turn.
//! Off in Settings, Map (Story arrows: main story only / all quests / off).

use bevy::prelude::*;

use crate::goals;
use crate::player::Me;
use crate::settings::Settings;
use crate::ui::{Focus, Screen};
use crate::world::Voxels;

/// How many chevrons the trail has.
const ARROWS: usize = 24;
/// Blocks between chevrons.
const GAP: f32 = 2.0;
/// How far above the ground they sit.
const ABOVE: f32 = 0.12;
/// Seconds a pulse takes to walk the trail.
const PULSE: f32 = 1.6;

#[derive(Component)]
pub struct Arrow;

/// One set of chevrons, made once and reused.
fn make(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
    // a flat chevron: a block-flat plate the game squashes to a short band
    let mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let mat = mats.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.75, 0.2, 0.45),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for _ in 0..ARROWS {
        commands.spawn((Arrow, Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::default(), Visibility::Hidden));
    }
    mat
}

/// Which open goal, if any, leads the arrows on: the first undone, open
/// goal with a place, in the book's order (so the story's list order rules).
/// `all` takes guild quests' too (a goal whose group isn't Story).
fn target(me: &Me, story_arrows: &str) -> Option<(Vec3, f32)> {
    let done = me.done.as_ref()?;
    for l in goals::all() {
        let Some((at, spread)) = l.goal.at else { continue };
        if done.contains(&l.key) {
            continue;
        }
        if story_arrows != "all" && !l.goal.group.starts_with("Story") {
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
    let Some((to, spread)) = target(&me, &settings.story_arrows) else {
        for (_, _, mut v) in &mut arrows {
            *v = Visibility::Hidden;
        }
        return;
    };
    let from = me.pos;
    let len = (to - from).length();
    let n = (len / GAP).floor().clamp(1.0, ARROWS as f32) as usize;
    let now = time.elapsed_secs();
    let mut seen = 0;
    for (_e, mut t, mut v) in &mut arrows {
        if seen >= n {
            *v = Visibility::Hidden;
            continue;
        }
        let i = seen;
        seen += 1;
        // a pulse runs down the trail; chevrons brighten as it passes
        let along = (i as f32 + 0.5) / n as f32;
        let p = from + (to - from) * along;
        let ground = Vec3::new(p.x.floor() as f32 + 0.5, voxels.top(p.x as i32, p.z as i32) as f32 + 1.0 + ABOVE, p.z.floor() as f32 + 0.5);
        t.translation = ground;
        t.scale = Vec3::new(0.9 + spread * 0.06, 0.06, 1.4);
        let wave = ((now / PULSE + 1.0 - along) % 1.0 - 0.5).abs() * 2.0;
        t.scale.z *= 0.7 + wave * 0.5;
        t.look_at(to, Vec3::Y);
        *v = Visibility::Inherited;
    }
    // keep the count straight when the query outlives the local
    let listed: Vec<_> = arrows.iter().map(|(e, _, _)| e).collect();
    made.as_mut().unwrap().1 = listed;
}

/// The goals screen says which open goal the arrows point at, if any.
pub fn hint(me: &Me, settings: &Settings) -> Option<String> {
    target(me, &settings.story_arrows).map(|_| "Follow the arrows on the ground.".to_string())
}
