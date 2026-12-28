//! Reading and writing a sign: the camera eases in to stand in front of it,
//! so the words are on the sign itself, in the world, as everyone else sees
//! them.

use bevy::prelude::*;

use crate::blocks;
use crate::world::Voxels;

/// How much of the picture's width the writing takes.
pub const SHARE: f32 = 0.5;

/// How much of the picture's width a notice board takes.
pub const BOARD_SHARE: f32 = 0.7;

/// How far above level the camera stands to look at a sign: the angle.
const PITCH_DEG: f32 = 0.0;

/// How much shorter the writing looks, seen from above.
pub fn squash() -> f32 {
    PITCH_DEG.to_radians().cos()
}

/// Where the camera is for the sign being read, and how far it has got.
#[derive(Resource, Default)]
pub struct SignView {
    /// 0 away, 1 in front of the sign.
    pub k: f32,
    last: Option<Goal>,
}

#[derive(Clone, Copy)]
struct Goal {
    at: Vec3,
    turn: Quat,
    /// Tangent of half the picture's width, which puts the writing at `SHARE`.
    tan_h: f32,
}

/// Where to stand to face the writing of the sign at `at`, a step back from
/// anything in the way.
fn goal(voxels: &Voxels, at: IVec3) -> Option<Goal> {
    let (mid, normal, size) = crate::holders::face(voxels.at(at), at)?;
    let mut d = 2.2;
    let mut s = 0.1;
    while s < 2.2 {
        if blocks::is_solid(voxels.at((mid + normal * s).floor().as_ivec3())) {
            d = (s - 0.25).max(0.6);
            break;
        }
        s += 0.1;
    }
    // a little above, so the grass in front stays below the writing
    let from = mid + normal * d + Vec3::Y * d * PITCH_DEG.to_radians().tan();
    Some(Goal { at: from, turn: Transform::from_translation(from).looking_at(mid, Vec3::Y).rotation, tan_h: size.x / (2.0 * d * SHARE) })
}

fn smooth(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}

/// Moves the camera toward the sign (or back), easing so it never cuts.
pub fn place(view: &mut SignView, voxels: &Voxels, sign: Option<IVec3>, dt: f32, t: &mut Transform) {
    if let Some(at) = sign {
        if let Some(g) = goal(voxels, at) {
            view.last = Some(g);
        }
    }
    let want = sign.is_some() && view.last.is_some();
    view.k = (view.k + if want { dt } else { -dt } / 0.45).clamp(0.0, 1.0);
    if view.k <= 0.0 {
        view.last = None;
        return;
    }
    let Some(g) = view.last else { return };
    let k = smooth(view.k);
    t.translation = t.translation.lerp(g.at, k);
    t.rotation = t.rotation.slerp(g.turn, k);
}

/// The picture's lens, narrowed so the writing fills its share, after
/// `render::sky` sets the usual one.
pub fn lens(view: Res<SignView>, mut cam: Query<&mut Projection, With<crate::player::MainCamera>>) {
    let (true, Some(g)) = (view.k > 0.0, view.last) else { return };
    let Ok(mut proj) = cam.single_mut() else { return };
    if let Projection::Perspective(p) = &mut *proj {
        let fov = 2.0 * (g.tan_h / p.aspect_ratio.max(0.5)).atan();
        p.fov = p.fov + (fov - p.fov) * smooth(view.k);
    }
}

/// A notice board's wooden board, held up in front of the camera.
#[derive(Component)]
pub struct BoardModel;

/// How far in front of the camera the board is held.
const HELD: f32 = 0.3;

/// While a notice board is open, the game's own wall sign hangs in front of
/// the picture, as wide as `BOARD_SHARE` of it, lit by the world, and the
/// choices are laid over its face (`ui::draw::board`).
pub fn board_model(
    mut commands: Commands,
    focus: Res<crate::ui::Focus>,
    mut making: crate::held::Making,
    cam: Query<(Entity, &Projection), With<crate::player::MainCamera>>,
    mut model: Query<(Entity, &mut Transform), With<BoardModel>>,
) {
    let want = focus.screen == crate::ui::Screen::Panel && focus.panel.as_ref().is_some_and(|p| p.readable);
    if !want {
        for (e, _) in &model {
            commands.entity(e).despawn();
        }
        return;
    }
    let Ok((camera, Projection::Perspective(p))) = cam.single() else { return };
    // the sign's board is 14 sixteenths wide; its writing side is 6 sixteenths in front of the block's middle
    let scale = 2.0 * HELD * (p.fov / 2.0).tan() * p.aspect_ratio * BOARD_SHARE / (14.0 / 16.0);
    let at = Transform::from_xyz(0.0, 0.0, -HELD + 0.375 * scale).with_scale(Vec3::splat(scale));
    if let Ok((_, mut t)) = model.single_mut() {
        *t = at;
        return;
    }
    let Some(look) = making.look(blocks::WALL_SIGN as crate::items::Thing) else { return };
    let e = commands.spawn((BoardModel, at, Visibility::Inherited, ChildOf(camera))).id();
    crate::held::draw(&mut commands, e, &look, false);
}

/// The sign being read or written, held up close the same way, so nothing
/// in the world (grass, a trunk) can come between it and the words laid
/// over its face (`ui::draw::sign_view`).
pub fn sign_model(
    mut commands: Commands,
    focus: Res<crate::ui::Focus>,
    voxels: Res<Voxels>,
    mut making: crate::held::Making,
    cam: Query<(Entity, &Projection), With<crate::player::MainCamera>>,
    mut model: Query<(Entity, &mut Transform), With<SignModel>>,
) {
    let crate::ui::Screen::Sign(a) = focus.screen else {
        for (e, _) in &model {
            commands.entity(e).despawn();
        }
        return;
    };
    let Ok((camera, Projection::Perspective(p))) = cam.single() else { return };
    let id = voxels.at(IVec3::from_array(a));
    let wall = (blocks::WALL_SIGN..blocks::WALL_SIGN + 4).contains(&id);
    // where the writing is on the block, in the block's own units
    let (up, out) = if wall { (0.0, -0.375) } else { (11.0 / 16.0 - 0.5, 9.0 / 16.0 - 0.5) };
    let scale = 2.0 * HELD * (p.fov / 2.0).tan() * p.aspect_ratio * SHARE / (13.0 / 16.0);
    let at = Transform::from_xyz(0.0, -up * scale, -HELD - out * scale).with_scale(Vec3::splat(scale));
    if let Ok((_, mut t)) = model.single_mut() {
        *t = at;
        return;
    }
    let thing = if wall { blocks::WALL_SIGN } else { blocks::SIGN };
    let Some(look) = making.look(thing as crate::items::Thing) else { return };
    let e = commands.spawn((SignModel, at, Visibility::Inherited, ChildOf(camera))).id();
    crate::held::draw(&mut commands, e, &look, false);
}

/// A sign held up to the camera.
#[derive(Component)]
pub struct SignModel;
