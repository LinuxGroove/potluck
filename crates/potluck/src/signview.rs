//! Reading and writing a sign: the camera eases in to stand in front of it,
//! so the words are on the sign itself, in the world, as everyone else sees
//! them.

use bevy::prelude::*;

use crate::blocks;
use crate::world::Voxels;

/// How much of the picture's width the writing takes.
pub const SHARE: f32 = 0.5;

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
    let mut d = 1.5;
    let mut s = 0.1;
    while s < 1.5 {
        if blocks::is_solid(voxels.at((mid + normal * s).floor().as_ivec3())) {
            d = (s - 0.25).max(0.45);
            break;
        }
        s += 0.1;
    }
    // a little above, so the grass in front stays below the writing
    let from = mid + normal * d + Vec3::Y * 0.4;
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
