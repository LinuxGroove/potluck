//! The northern lights: three long curtains of green, blue and violet over
//! the north horizon, on a few clear nights. The host throws a die as each
//! night falls (`sky::Sky::lights`), the same for everyone in the world;
//! how high it has to be depends on where the player stands, so the snowy
//! lands see them often and the island now and then. They drift slowly,
//! come and go over many seconds, and never flicker.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::Affine2;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{Clock, Gloom, NotRaytraced, Tier};
use crate::noise::{smooth, tnoise};
use crate::player::{MainCamera, Me};
use crate::sky::Weather;

/// How bright they are at their best.
const BRIGHT: f32 = 0.36;
/// Seconds they take to come in or go.
const OVER: f32 = 25.0;
/// How far off the farthest is, and how far that is brought in on Low,
/// whose sky is a dome (`dome::RADIUS`) that would hide it.
const FAR: f32 = 14_500.0;

#[derive(Component)]
pub struct Aurora {
    mat: Handle<StandardMaterial>,
    /// How fast its rays drift along it, in copies of its picture a second.
    drift: f32,
}

/// How much of the lights a die of `lights` shows somewhere this cold (0 to
/// 1, `cold`) and this far into winter: about one night in seven on the
/// island in summer, one in two in the snowfields.
pub fn showing(lights: f32, cold: f32, winter: f32) -> f32 {
    let chance = 0.14 + 0.32 * cold + 0.12 * winter;
    let over = lights - (1.0 - chance);
    if over <= 0.0 { 0.0 } else { 0.55 + 0.45 * smooth(0.0, 0.1, over) }
}

/// How cold a place is, for the lights: 0 on the island, 1 in the snowfields.
pub fn cold(seed: u32, at: Vec3) -> f32 {
    1.0 - smooth(0.18, 0.42, crate::world::climate(seed, at.x, at.z).warm)
}

/// Fine upright rays, brightest near the foot and gone at the top. It
/// repeats along its length, so the rays can drift.
fn curtain(k: u32) -> Image {
    const W: u32 = 512;
    const H: u32 = 128;
    let s = 40 + k as i32 * 10;
    let mut data = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            // (`tnoise` repeats every 32)
            let (u, v) = (x as f32 / W as f32 * 32.0, 1.0 - y as f32 / H as f32);
            let ray = 0.45 + 0.55 * smooth(0.25, 0.75, 0.6 * tnoise(u, 0.0, 32, s) + 0.4 * tnoise(u, 8.0, 64, s + 1));
            let part = smooth(0.3, 0.62, tnoise(u, 16.0, 8, s + 2));
            let up = smooth(0.0, 0.1, v) * (1.0 - v).powf(1.6 + 1.5 * tnoise(u, 4.0, 16, s + 3));
            data.extend([255, 255, 255, (ray * part * up * 255.0) as u8]);
        }
    }
    let mut i = Image::new(Extent3d { width: W, height: H, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
    i
}

/// One curtain, folded along its length: how far off, how high its foot,
/// how tall, and how far round from north its middle is.
fn mesh(k: usize, [far, foot, tall, turn]: [f32; 4]) -> Mesh {
    const N: u32 = 96;
    const TALL: u32 = 8;
    let (mut pos, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![]);
    let p = k as f32;
    for i in 0..=N {
        let u = i as f32 / N as f32;
        let a = -FRAC_PI_2 + turn + (u - 0.5) * 1.7 + 0.05 * (u * 21.0 + p * 2.0).sin();
        let r = far * (1.0 + 0.16 * (u * 13.0 + p).sin() + 0.06 * (u * 34.0).sin());
        // no hard ends
        let ends = smooth(0.0, 0.14, u) * (1.0 - smooth(0.86, 1.0, u));
        for t in 0..=TALL {
            let v = t as f32 / TALL as f32;
            pos.push([a.cos() * r, foot + tall * v + 260.0 * (u * 9.0 + p).sin(), a.sin() * r]);
            uv.push([u, 1.0 - v]);
            let c = Vec3::new(0.12, 1.0, 0.55).lerp(Vec3::new(0.1, 0.55, 0.95), smooth(0.1, 0.5, v)).lerp(Vec3::new(0.75, 0.22, 0.95), smooth(0.35, 0.95, v));
            let c = c * [1.0, 0.7, 0.5][k];
            col.push([c.x, c.y, c.z, ends]);
        }
    }
    for i in 0..N {
        for t in 0..TALL {
            let a = i * (TALL + 1) + t;
            let b = a + TALL + 1;
            idx.extend([a, b, b + 1, a, b + 1, a + 1]);
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, tier: Tier) {
    if std::env::var("POTLUCK_OFF").unwrap_or_default().split(',').any(|o| o.trim() == "lights") {
        return;
    }
    let near = if tier == Tier::Low { Vec3::splat(super::dome::RADIUS * 0.96 / FAR) } else { Vec3::ONE };
    for (k, (shape, drift)) in [([9000.0, 1700.0, 3400.0, 0.1], 0.0016), ([11_000.0, 2600.0, 4600.0, -0.35], -0.0011), ([12_500.0, 2200.0, 5200.0, 0.55], 0.0008)].into_iter().enumerate() {
        let mat = mats.add(StandardMaterial {
            base_color: Color::BLACK,
            base_color_texture: Some(images.add(curtain(k as u32))),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            // with the stars, before everything else that's see-through
            depth_bias: -90_000.0,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(mesh(k, shape))),
            MeshMaterial3d(mat.clone()),
            Transform::from_scale(near),
            Visibility::Hidden,
            Aurora { mat, drift },
            NoFrustumCulling,
            NotShadowCaster,
            NotShadowReceiver,
            NotRaytraced,
        ));
    }
}

/// Keeps them round the camera, drifting, and as bright as the night, the
/// weather and the place say.
#[allow(clippy::too_many_arguments)]
pub fn glow(
    time: Res<Time>,
    clock: Res<Clock>,
    me: Res<Me>,
    voxels: Res<crate::world::Voxels>,
    weather: Res<Weather>,
    settings: Res<crate::settings::Settings>,
    cam: Query<&GlobalTransform, With<MainCamera>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut sky: Query<(&Aurora, &mut Transform, &mut Visibility)>,
    mut now: Local<Option<f32>>,
    clouds: Option<ResMut<super::clouds::CloudLook>>,
) {
    let Ok(cam) = cam.single() else { return };
    // (the Long Dusk's sky stands still, with none)
    let want = if weather.dusk { 0.0 } else { showing(weather.sky.lights, cold(voxels.seed, me.pos), weather.winter) };
    let step = time.delta_secs() / OVER;
    let k = now.map_or(want, |n| n + (want - n).clamp(-step, step));
    *now = Some(k);
    let up = (TAU * (clock.shown() - 0.25)).sin();
    if let Some(mut c) = clouds {
        // the sky clears for them as the sun goes under
        let clear = k * smooth(0.1, -0.1, up);
        if c.clear != clear {
            c.clear = clear;
        }
    }
    let k = if me.under_water { 0.0 } else { k * super::stars::shown(up, &Gloom::of(&weather, settings.reduce_flashing)) };
    for (a, mut t, mut v) in &mut sky {
        v.set_if_neq(if k > 0.002 { Visibility::Inherited } else { Visibility::Hidden });
        if k <= 0.002 {
            continue;
        }
        t.translation = cam.translation();
        if let Some(mut m) = mats.get_mut(&a.mat) {
            m.base_color = Color::linear_rgb(k * BRIGHT, k * BRIGHT, k * BRIGHT);
            m.uv_transform = Affine2::from_translation(Vec2::new((time.elapsed_secs() * a.drift).fract(), 0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lights_are_rare_on_the_island_and_common_in_the_cold() {
        let nights = |cold, winter| (0..1000).filter(|i| showing(*i as f32 / 1000.0, cold, winter) > 0.0).count();
        assert!((100..200).contains(&nights(0.0, 0.0)), "{}", nights(0.0, 0.0));
        assert!(nights(1.0, 0.0) > 400 && nights(0.0, 1.0) > nights(0.0, 0.0));
        assert_eq!(showing(0.0, 1.0, 1.0), 0.0, "never with no die thrown");
        assert_eq!(cold(7, Vec3::new(190.0, 0.0, 190.0)), 0.0, "the island isn't cold");
    }
}
