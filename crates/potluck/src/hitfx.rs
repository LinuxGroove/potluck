//! What a hit looks like: the target flashes red where you struck it (the
//! camera never moves), and a key shows every hit box.

use bevy::prelude::*;

use crate::creatures::Herd;
use crate::net::Net;
use crate::player::Me;
use crate::settings::Settings;
use crate::ui::{Focus, Toasts};

/// Whether hit boxes are drawn (F4).
#[derive(Resource, Default)]
pub struct HitBoxes(pub bool);

/// A red box that fades where something was struck: (middle, size, yaw).
pub type Strike = (Vec3, Vec3, f32);

#[derive(Component)]
pub struct Flash {
    age: f32,
}

const LIFE: f32 = 0.3;

/// F4 shows and hides hit boxes.
pub fn toggle_boxes(keys: Res<ButtonInput<KeyCode>>, mut boxes: ResMut<HitBoxes>, mut toasts: ResMut<Toasts>, focus: Res<Focus>) {
    if focus.playing() && keys.just_pressed(KeyCode::F4) {
        boxes.0 = !boxes.0;
        toasts.push(if boxes.0 { "Hit boxes shown (F4 hides them)".to_string() } else { "Hit boxes hidden".to_string() });
    }
}

/// Every creature's and player's hit box, while they're shown.
pub fn draw_boxes(boxes: Res<HitBoxes>, herd: Res<Herd>, net: Res<Net>, me: Res<Me>, voxels: Res<crate::world::Voxels>, mut gizmos: Gizmos) {
    if !boxes.0 {
        return;
    }
    // blocks near you that aren't whole cubes: what you aim at (white), and
    // what stops bodies (orange)
    let at = me.pos.floor().as_ivec3();
    for dy in -3..=4 {
        for dz in -5..=5 {
            for dx in -5..=5 {
                let p = at + IVec3::new(dx, dy, dz);
                let id = voxels.at(p);
                if !matches!(crate::blocks::shape(id), crate::blocks::Shape::Cross | crate::blocks::Shape::Model) {
                    continue;
                }
                let next = |d: usize| voxels.at(p + IVec3::from(crate::blocks::SIDES[d]));
                for (lo, hi) in crate::blocks::select_boxes(id, next) {
                    gizmos.cube(Transform::from_translation(p.as_vec3() + (lo + hi) / 2.0).with_scale(hi - lo), Color::srgb(0.95, 0.95, 0.95));
                }
                if matches!(crate::blocks::collide(id), crate::blocks::Collide::Boxes) {
                    for (lo, hi) in crate::blocks::collide_boxes(id, next) {
                        gizmos.cube(Transform::from_translation(p.as_vec3() + (lo + hi) / 2.0).with_scale(hi - lo), Color::srgb(1.0, 0.5, 0.1));
                    }
                }
            }
        }
    }
    for b in herd.bodies.values() {
        let (lo, hi) = b.hit_box();
        let mid = (lo + hi) / 2.0;
        let t = Transform::from_translation(b.pos + Quat::from_rotation_y(b.yaw) * mid).with_rotation(Quat::from_rotation_y(b.yaw)).with_scale(hi - lo);
        gizmos.cube(t, Color::srgb(1.0, 0.85, 0.2));
    }
    for p in net.remote_players() {
        let t = Transform::from_translation(p.pos + Vec3::Y * 0.95).with_scale(Vec3::new(0.8, 1.9, 0.8));
        gizmos.cube(t, Color::srgb(0.3, 0.9, 1.0));
    }
}

/// Red boxes for the strikes you made, fading out.
pub fn flashes(
    mut commands: Commands,
    mut me: ResMut<Me>,
    settings: Res<Settings>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut live: Query<(Entity, &mut Flash, &MeshMaterial3d<StandardMaterial>)>,
) {
    let alpha = if settings.reduce_flashing { 0.25 } else { 0.55 };
    for (at, size, yaw) in std::mem::take(&mut me.strikes) {
        let mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
        let mat = mats.add(StandardMaterial { base_color: Color::srgba(1.0, 0.1, 0.05, alpha), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(size * 1.04), Flash { age: 0.0 }));
    }
    for (e, mut f, m) in &mut live {
        f.age += time.delta_secs();
        if f.age >= LIFE {
            commands.entity(e).despawn();
        } else if let Some(mut mat) = mats.get_mut(&m.0) {
            mat.base_color = Color::srgba(1.0, 0.1, 0.05, alpha * (1.0 - f.age / LIFE));
        }
    }
}
