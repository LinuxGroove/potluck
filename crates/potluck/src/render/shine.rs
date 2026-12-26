//! Mock-ups of a sunnier, more storybook light (`POTLUCK_SHINE`, a comma
//! list of `leaves`, `light`, `clouds`, `water`, `night` and `glow`, or
//! `all`), each on its own so they can be judged apart.

use std::sync::OnceLock;

use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{Clock, Gloom, NotRaytraced};
use crate::noise::{fbm, smooth};
use crate::player::{MainCamera, Me};

pub fn on(what: &str) -> bool {
    static S: OnceLock<String> = OnceLock::new();
    let s = S.get_or_init(|| std::env::var("POTLUCK_SHINE").unwrap_or_default());
    s.split(',').any(|o| o == what || o == "all")
}

/// One of `POTLUCK_TUNE`'s numbers (a comma list), for trying values without
/// building again.
pub fn tune(i: usize, or: f32) -> f32 {
    static S: OnceLock<Vec<Option<f32>>> = OnceLock::new();
    S.get_or_init(|| std::env::var("POTLUCK_TUNE").unwrap_or_default().split(',').map(|n| n.trim().parse().ok()).collect()).get(i).copied().flatten().unwrap_or(or)
}

pub type LeafMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, LeafLight>;

const LEAF_LIGHT: Handle<Shader> = bevy::asset::uuid_handle!("7d1c52b8-0f3e-4a6d-8b27-94c1e6a5f013");

/// Bindless like the material it extends, as `Rim` is.
#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone, Default)]
#[bindless(index_table(range(50..51), binding(100)))]
pub struct LeafLight {}

impl bevy::pbr::MaterialExtension for LeafLight {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        LEAF_LIGHT.into()
    }
}

pub fn add(app: &mut App) {
    if on("leaves") {
        bevy::asset::load_internal_asset!(app, LEAF_LIGHT, "leaf_light.wesl", Shader::from_wesl);
        app.add_plugins(MaterialPlugin::<LeafMaterial>::default());
    }
    app.add_systems(Update, (drift, aurora));
}

/// Makes what's switched on, once the blocks' materials are there.
pub fn spawn(world: &mut World) {
    if on("leaves") {
        let base = world.resource::<crate::mesh::BlockMaterials>().layers[8].clone();
        let mut base = world.resource::<Assets<StandardMaterial>>().get(&base).unwrap().clone();
        let mut all = world.resource_mut::<Assets<LeafMaterial>>();
        let grass = all.add(LeafMaterial { base: base.clone(), extension: LeafLight {} });
        base.diffuse_transmission = 0.25;
        let leaves = all.add(LeafMaterial { base, extension: LeafLight {} });
        world.resource_mut::<crate::mesh::BlockMaterials>().leaf_light = Some([grass, leaves]);
    }
    if on("clouds") {
        let mesh = world.resource_mut::<Assets<Mesh>>().add(cloud_mesh());
        let mat = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: Color::linear_rgb(tune(7, 2.2), tune(7, 2.2) * 0.96, tune(7, 2.2) * 0.93),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            // what the ground and the rest of the cloud throw back up
            emissive: LinearRgba::BLACK,
            ..default()
        });
        for i in -2..=2 {
            for j in -2..=2 {
                world.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::default(), BlockClouds(IVec2::new(i, j)), NotShadowCaster, NotShadowReceiver, NotRaytraced));
            }
        }
        world.insert_resource(CloudMat(mat));
    }
    if on("night") {
        let img = world.resource_mut::<Assets<Image>>().add(curtain());
        let mat = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: Color::BLACK,
            base_color_texture: Some(img),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            depth_bias: -90_000.0,
            ..default()
        });
        let mesh = world.resource_mut::<Assets<Mesh>>().add(aurora_mesh());
        world.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::default(), Visibility::Hidden, Aurora(mat), NotShadowCaster, NotShadowReceiver, NotRaytraced, bevy::camera::visibility::NoFrustumCulling));
    }
}

/// One copy of the clouds' pattern in the grid round the player.
#[derive(Component)]
struct BlockClouds(IVec2);
#[derive(Resource)]
struct CloudMat(Handle<StandardMaterial>);

/// Cells along one copy of the pattern, how wide each is, how tall a step.
const CELLS: i32 = 112;
const CELL: f32 = 9.0;
const STEP: f32 = 5.0;
const BASE: f32 = 178.0;

/// Where the cloud over a cell starts and ends, in steps; the same for sky.
/// The edges are thin and lifted, so a cloud is round underneath too.
fn steps(i: i32, j: i32) -> (i32, i32) {
    let thick = |i: i32, j: i32| {
        let (u, v) = (i.rem_euclid(CELLS) as f32 / CELLS as f32, j.rem_euclid(CELLS) as f32 / CELLS as f32);
        super::clouds::cover(u, v)
    };
    let c = thick(i, j);
    // crumbs with too little cloud round them go
    let round = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))).filter(|&(a, b)| thick(i + a, j + b) > 0.5).count();
    if c <= 0.5 || round < 5 {
        return (0, 0);
    }
    let puff = smooth(0.35, 0.7, crate::noise::hash2(i.rem_euclid(CELLS) / 3, j.rem_euclid(CELLS) / 3, 57));
    (if c < 0.8 { 1 } else { 0 }, 2 + (c > 0.75) as i32 + (c > 0.93) as i32 + (c > 0.985 && puff > 0.5) as i32)
}

fn cloud_mesh() -> Mesh {
    let (mut pos, mut nor, mut col, mut idx) = (vec![], vec![], vec![], vec![]);
    let mut quad = |p: [Vec3; 4], n: Vec3, c: [Vec3; 4]| {
        let k = pos.len() as u32;
        for (p, c) in p.into_iter().zip(c) {
            pos.push(p.to_array());
            nor.push(n.to_array());
            col.push([c.x, c.y, c.z, 1.0]);
        }
        idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
    };
    // the underside takes a soft blue, the sides fade down to it
    let under = Vec3::new(0.7, 0.78, 0.92);
    let shade = |h: f32| under.lerp(Vec3::ONE, smooth(0.0, 3.0, h));
    for j in 0..CELLS {
        for i in 0..CELLS {
            let (lo, hi) = steps(i, j);
            if hi == 0 {
                continue;
            }
            let (x0, z0) = (i as f32 * CELL, j as f32 * CELL);
            let (x1, z1) = (x0 + CELL, z0 + CELL);
            let (y0, y1) = (lo as f32 * STEP, hi as f32 * STEP);
            quad([Vec3::new(x0, y1, z1), Vec3::new(x1, y1, z1), Vec3::new(x1, y1, z0), Vec3::new(x0, y1, z0)], Vec3::Y, [Vec3::ONE; 4]);
            quad([Vec3::new(x0, y0, z0), Vec3::new(x1, y0, z0), Vec3::new(x1, y0, z1), Vec3::new(x0, y0, z1)], Vec3::NEG_Y, [shade(lo as f32 * 0.8); 4]);
            for (dx, dz, a, b) in [(1, 0, Vec2::new(x1, z1), Vec2::new(x1, z0)), (-1, 0, Vec2::new(x0, z0), Vec2::new(x0, z1)), (0, 1, Vec2::new(x0, z1), Vec2::new(x1, z1)), (0, -1, Vec2::new(x1, z0), Vec2::new(x0, z0))] {
                let (l, h) = steps(i + dx, j + dz);
                let open = if h == 0 { [(lo, hi), (0, 0)] } else { [(lo, l), (h, hi)] };
                for (from, to) in open.into_iter().filter(|(a, b)| b > a) {
                    let (f, t) = (from as f32, to as f32);
                    let at = |p: Vec2, h: f32| Vec3::new(p.x, h * STEP, p.y);
                    quad([at(a, f), at(b, f), at(b, t), at(a, t)], Vec3::new(dx as f32, 0.0, dz as f32), [shade(f), shade(f), shade(t), shade(t)]);
                }
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

fn drift(
    time: Res<Time>,
    clock: Res<Clock>,
    me: Res<Me>,
    weather: Res<crate::sky::Weather>,
    settings: Res<crate::settings::Settings>,
    mat: Option<Res<CloudMat>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut clouds: Query<(&BlockClouds, &mut Transform, &mut Visibility), Without<super::clouds::Clouds>>,
    mut flat: Query<&mut Visibility, With<super::clouds::Clouds>>,
    mut gone: Local<Vec2>,
) {
    let Some(mat) = mat else { return };
    let wide = CELLS as f32 * CELL;
    *gone = (*gone + (Vec2::new(2.2, 0.9) + weather.wind * 1.5) * time.delta_secs()) % wide;
    for mut v in &mut flat {
        v.set_if_neq(Visibility::Hidden);
    }
    let gloom = Gloom::of(&weather, settings.reduce_flashing);
    let shown = gloom.cover < 0.7 && gloom.fog < 0.3;
    let home = ((Vec2::new(me.pos.x, me.pos.z) - *gone) / wide).floor();
    for (c, mut t, mut v) in &mut clouds {
        let at = (home + c.0.as_vec2()) * wide + *gone;
        t.translation = Vec3::new(at.x, BASE, at.y);
        v.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
    // shade inside a cloud is bright with light bounced round in it
    let (_, day, low) = super::sun_now(&clock);
    if let Some(mut m) = mats.get_mut(&mat.0) {
        let c = Vec3::new(0.72, 0.76, 1.0).lerp(Vec3::new(0.78, 0.42, 0.52), 0.85 * low * day) * (0.004 + day * (1.0 - 0.6 * low));
        m.emissive = LinearRgba::rgb(c.x, c.y, c.z) * tune(8, 1.3);
        m.emissive_exposure_weight = 0.0;
        // white enough to stand out by day, plain by moonlight
        let lit = 0.9 + (tune(7, 2.2) - 0.9) * day;
        m.base_color = Color::linear_rgb(lit, lit * 0.96, lit * 0.93);
    }
}

/// The northern lights, over the north horizon at night.
#[derive(Component)]
struct Aurora(Handle<StandardMaterial>);

/// Fine upright rays, brightest near the foot, gone at the top and the ends.
fn curtain() -> Image {
    const W: u32 = 512;
    const H: u32 = 128;
    let mut data = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 / W as f32, 1.0 - y as f32 / H as f32);
            let ray = 0.45 + 0.55 * smooth(0.25, 0.75, fbm(u * 60.0, 0.0, 41, 3));
            let part = smooth(0.28, 0.62, fbm(u * 7.0, 3.0, 43, 2));
            let foot = smooth(0.0, 0.1, v);
            let up = (1.0 - v).powf(1.6 + 1.5 * fbm(u * 24.0, 9.0, 47, 2));
            let ends = smooth(0.0, 0.12, u) * (1.0 - smooth(0.88, 1.0, u));
            let a = ray * part * foot * up * ends;
            data.extend([255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let mut i = Image::new(Extent3d { width: W, height: H, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    i.sampler = bevy::image::ImageSampler::linear();
    i
}

fn aurora_mesh() -> Mesh {
    let (mut pos, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![]);
    const N: u32 = 96;
    const TALL: u32 = 8;
    for (k, (far, foot, tall, turn)) in [(9000.0f32, 1700.0f32, 3400.0f32, 0.1f32), (11000.0, 2600.0, 4600.0, -0.35), (12500.0, 2200.0, 5200.0, 0.55)].into_iter().enumerate() {
        let start = pos.len() as u32;
        for i in 0..=N {
            let u = i as f32 / N as f32;
            // folds along the ribbon
            let a = -std::f32::consts::FRAC_PI_2 + turn + (u - 0.5) * 1.7 + 0.05 * (u * 21.0 + k as f32 * 2.0).sin();
            let r = far * (1.0 + 0.16 * (u * 13.0 + k as f32).sin() + 0.06 * (u * 34.0).sin());
            for t in 0..=TALL {
                let v = t as f32 / TALL as f32;
                pos.push([a.cos() * r, foot + tall * v + 260.0 * (u * 9.0 + k as f32).sin(), a.sin() * r]);
                uv.push([u, 1.0 - v]);
                let c = Vec3::new(0.12, 1.0, 0.55).lerp(Vec3::new(0.1, 0.55, 0.95), smooth(0.1, 0.5, v)).lerp(Vec3::new(0.75, 0.22, 0.95), smooth(0.35, 0.95, v));
                let c = c * [1.0, 0.7, 0.5][k];
                col.push([c.x, c.y, c.z, 1.0]);
            }
        }
        for i in 0..N {
            for t in 0..TALL {
                let a = start + i * (TALL + 1) + t;
                let b = a + TALL + 1;
                idx.extend([a, b, b + 1, a, b + 1, a + 1]);
            }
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

fn aurora(clock: Res<Clock>, me: Res<Me>, weather: Res<crate::sky::Weather>, settings: Res<crate::settings::Settings>, cam: Query<&GlobalTransform, With<MainCamera>>, mut mats: ResMut<Assets<StandardMaterial>>, mut sky: Query<(&Aurora, &mut Transform, &mut Visibility)>) {
    let Ok(cam) = cam.single() else { return };
    let up = (std::f32::consts::TAU * (clock.shown() - 0.25)).sin();
    let k = if me.under_water { 0.0 } else { super::stars::shown(up, &Gloom::of(&weather, settings.reduce_flashing)) };
    for (a, mut t, mut v) in &mut sky {
        t.translation = cam.translation();
        v.set_if_neq(if k > 0.002 { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(mut m) = mats.get_mut(&a.0) {
            m.base_color = Color::linear_rgb(k * 0.55, k * 0.55, k * 0.55);
        }
    }
}
