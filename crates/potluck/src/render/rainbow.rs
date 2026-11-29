//! The rainbow: a double bow of soft colour standing on the ground where a
//! creation says (`sky.set_rainbow`), the same on every game in the world.
//! It's a flat arch in a vertical plane, drawn unlit with no depth writes,
//! so trees and hills stand in front of it, and it comes and goes over a
//! few seconds as `Weather::bow` eases. Nothing about it moves the camera
//! or flashes.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::NotRaytraced;
use crate::noise::smooth;
use crate::player::Me;

/// Half the bow's width across the ground, in blocks: the top stands this
/// high over the foot, and its far foot is twice this away.
pub const RADIUS: f32 = 30.0;
/// How opaque the brightest part of the main bow is.
const MAIN_ALPHA: f32 = 0.6;
const SEGMENTS: usize = 96;
const ROWS: usize = 14;

#[derive(Component)]
pub struct Rainbow;

#[derive(Resource)]
pub struct RainbowLook {
    material: Handle<StandardMaterial>,
    shown: f32,
}

/// Violet, blue, green, yellow, orange, red: `t` from 0 (inside) to 1.
fn spectrum(t: f32) -> Vec3 {
    const STOPS: [Vec3; 7] = [
        Vec3::new(0.55, 0.30, 0.90),
        Vec3::new(0.28, 0.36, 0.95),
        Vec3::new(0.25, 0.70, 0.95),
        Vec3::new(0.35, 0.90, 0.45),
        Vec3::new(0.98, 0.92, 0.30),
        Vec3::new(1.0, 0.60, 0.22),
        Vec3::new(1.0, 0.30, 0.26),
    ];
    let x = t.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (x.floor() as usize).min(STOPS.len() - 2);
    STOPS[i].lerp(STOPS[i + 1], x - i as f32)
}

/// The two arches in a unit space: x along the ground, y up, the near foot
/// at (-1, 0) and the top at (0, 1). The main bow has red outside, the
/// fainter second one outside it has them the other way round.
pub(crate) fn bow_mesh() -> Mesh {
    let (mut pos, mut normals, mut uvs, mut cols, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for (inner, outer, flip, strength) in [(0.84f32, 1.0f32, false, MAIN_ALPHA), (1.17, 1.27, true, MAIN_ALPHA * 0.45)] {
        let base = pos.len() as u32;
        for row in 0..=ROWS {
            let t = row as f32 / ROWS as f32;
            let r = inner + (outer - inner) * t;
            let c = spectrum(if flip { 1.0 - t } else { t });
            // soft at both edges of the band
            let across = (std::f32::consts::PI * t).sin().max(0.0).powf(0.7);
            for seg in 0..=SEGMENTS {
                let u = seg as f32 / SEGMENTS as f32;
                let a = std::f32::consts::PI * (1.0 - u);
                pos.push([a.cos() * r, a.sin() * r, 0.0]);
                normals.push([0.0, 0.0, 1.0]);
                uvs.push([u, t]);
                // dissolves into the ground at the feet
                let feet = smooth(0.0, 0.1, u.min(1.0 - u));
                cols.push([c.x, c.y, c.z, across * feet * strength]);
            }
        }
        for row in 0..ROWS as u32 {
            for seg in 0..SEGMENTS as u32 {
                let a = base + row * (SEGMENTS as u32 + 1) + seg;
                let b = a + SEGMENTS as u32 + 1;
                idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, cols)
        .with_inserted_indices(Indices::U32(idx))
}

pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) {
    let material = mats.add(StandardMaterial {
        base_color: Color::linear_rgba(1.0, 1.0, 1.0, 0.0),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        fog_enabled: false,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(bow_mesh())),
        MeshMaterial3d(material.clone()),
        Transform::default(),
        Visibility::Hidden,
        Rainbow,
        NotShadowCaster,
        bevy::light::NotShadowReceiver,
        bevy::camera::visibility::NoFrustumCulling,
        NotRaytraced,
    ));
    commands.insert_resource(RainbowLook { material, shown: -1.0 });
}

/// Stands the bow where the sky says, as faint or strong as it has come.
pub fn follow(
    me: Res<Me>,
    weather: Res<crate::sky::Weather>,
    look: Option<ResMut<RainbowLook>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut bow: Query<(&mut Transform, &mut Visibility), With<Rainbow>>,
) {
    let Some(mut look) = look else { return };
    let Ok((mut t, mut v)) = bow.single_mut() else { return };
    let amount = if me.under_water { 0.0 } else { weather.bow };
    v.set_if_neq(if amount > 0.004 { Visibility::Inherited } else { Visibility::Hidden });
    let [x, y, z, facing, _] = weather.sky.bow;
    let dir = Vec3::new(facing.cos(), 0.0, facing.sin());
    // the arch's far side leans over the ground, the foot a little in it
    t.translation = Vec3::new(x, y - 0.5, z) + dir * RADIUS;
    t.rotation = Quat::from_rotation_arc(Vec3::X, dir);
    t.scale = Vec3::splat(RADIUS);
    if (amount - look.shown).abs() > 0.004 {
        look.shown = amount;
        if let Some(mut m) = mats.get_mut(&look.material) {
            m.base_color = Color::linear_rgba(1.0, 1.0, 1.0, amount);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bow_is_an_arch_standing_on_the_ground() {
        let m = bow_mesh();
        let pos = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
        assert!(pos.iter().all(|p| p[1] >= -1e-4 && p[2] == 0.0), "above the ground, flat");
        assert!(pos.iter().any(|p| p[1] > 1.2), "the second bow stands higher");
        let near = pos.iter().filter(|p| p[1] < 0.01).map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!(near < -0.8, "the near foot is at -1: {near}");
        let cols = m.attribute(Mesh::ATTRIBUTE_COLOR).unwrap();
        assert_eq!(cols.len(), pos.len());
    }

    #[test]
    fn the_spectrum_runs_violet_to_red() {
        assert!(spectrum(0.0).z > spectrum(0.0).x, "blue-violet inside");
        assert!(spectrum(1.0).x > 0.9 && spectrum(1.0).z < 0.4, "red outside");
        assert!(spectrum(0.5).y > spectrum(0.5).x, "green in the middle");
    }
}
