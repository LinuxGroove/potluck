//! What a hit looks like: a creature or another player you strike turns red
//! for a moment (their own parts, never a box; the camera never moves), and
//! a key shows every hit box.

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
pub type Strike = (Vec3, Vec3, f32, Option<u64>);

/// Creatures that are red from a blow, and for how long yet.
#[derive(Resource, Default)]
pub struct Hurt(pub std::collections::HashMap<u64, f32>);

/// Other players that are red from your blow, and for how long yet.
#[derive(Resource, Default)]
pub struct HurtPeople(pub std::collections::HashMap<u32, f32>);

/// The material a part had before it turned red.
#[derive(Component)]
pub struct Unhurt(Handle<StandardMaterial>);

/// The same for a person's part, which wears a rim of light.
#[derive(Component)]
pub struct UnhurtRim(Handle<crate::render::RimMaterial>);

/// Red copies of materials, by the original's id.
#[derive(Resource, Default)]
pub struct Reds(std::collections::HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>);

/// Red copies of people's rimmed materials, by the original's id.
#[derive(Resource, Default)]
pub struct RedRims(std::collections::HashMap<AssetId<crate::render::RimMaterial>, Handle<crate::render::RimMaterial>>);

/// A material turned red by a blow, as much as `strength` (0 to 1).
pub fn reddened(mat: &StandardMaterial, strength: f32) -> StandardMaterial {
    let mut mat = mat.clone();
    let col = mat.base_color.to_srgba();
    mat.base_color = Color::srgba(col.red + (1.0 - col.red) * strength, col.green * (1.0 - strength), col.blue * (1.0 - strength), col.alpha);
    mat.emissive += LinearRgba::rgb(0.35 * strength, 0.0, 0.0);
    mat
}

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
    mut hurt: ResMut<Hurt>,
    mut people: ResMut<HurtPeople>,
) {
    let alpha = if settings.reduce_flashing { 0.25 } else { 0.55 };
    for id in std::mem::take(&mut me.struck) {
        people.0.insert(id, LIFE);
    }
    for (at, size, yaw, body) in std::mem::take(&mut me.strikes) {
        if let Some(id) = body {
            hurt.0.insert(id, LIFE);
            continue;
        }
        let mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
        let mat = mats.add(StandardMaterial { base_color: Color::srgba(1.0, 0.1, 0.05, alpha), unlit: true, alpha_mode: AlphaMode::Blend, depth_bias: 4.0, ..default() });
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

/// Turns the parts of creatures that were just struck red, and back.
pub fn tint_hurt(
    mut commands: Commands,
    mut hurt: ResMut<Hurt>,
    mut reds: ResMut<Reds>,
    time: Res<Time>,
    settings: Res<Settings>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    views: Query<(&crate::creatures::BodyView, &Children)>,
    mut parts: Query<(Entity, &mut MeshMaterial3d<StandardMaterial>, Option<&Unhurt>)>,
) {
    let dt = time.delta_secs();
    for t in hurt.0.values_mut() {
        *t -= dt;
    }
    let strength = if settings.reduce_flashing { 0.4 } else { 0.8 };
    for (v, children) in &views {
        let red = hurt.0.get(&v.id).is_some_and(|t| *t > 0.0);
        for c in children.iter() {
            let Ok((e, mut m, was)) = parts.get_mut(c) else { continue };
            match (red, was) {
                (true, None) => {
                    let from = m.0.clone();
                    let to = reds
                        .0
                        .entry(from.id())
                        .or_insert_with(|| {
                            let mat = mats.get(&from).cloned().unwrap_or_default();
                            mats.add(reddened(&mat, strength))
                        })
                        .clone();
                    commands.entity(e).insert(Unhurt(from));
                    m.0 = to;
                }
                (false, Some(u)) => {
                    m.0 = u.0.clone();
                    commands.entity(e).remove::<Unhurt>();
                }
                _ => {}
            }
        }
    }
    hurt.0.retain(|_, t| *t > -0.5);
}

/// Turns the parts of other players you just struck red, and back, just as
/// `tint_hurt` does a creature's: a person's parts wear a rim of light, or
/// plain materials when ray traced.
#[allow(clippy::too_many_arguments)]
pub fn tint_people(
    mut commands: Commands,
    mut hurt: ResMut<HurtPeople>,
    mut reds: ResMut<Reds>,
    mut red_rims: ResMut<RedRims>,
    time: Res<Time>,
    settings: Res<Settings>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut rims: Option<ResMut<Assets<crate::render::RimMaterial>>>,
    views: Query<(&crate::net::PlayerView, &Children)>,
    mut plain: Query<(Entity, &mut MeshMaterial3d<StandardMaterial>, Option<&Unhurt>), With<crate::creatures::PartView>>,
    mut rimmed: Query<(Entity, &mut MeshMaterial3d<crate::render::RimMaterial>, Option<&UnhurtRim>), With<crate::creatures::PartView>>,
) {
    let dt = time.delta_secs();
    for t in hurt.0.values_mut() {
        *t -= dt;
    }
    let strength = if settings.reduce_flashing { 0.4 } else { 0.8 };
    for (v, children) in &views {
        let red = hurt.0.get(&v.id()).is_some_and(|t| *t > 0.0);
        for c in children.iter() {
            if let Ok((e, mut m, was)) = plain.get_mut(c) {
                match (red, was) {
                    (true, None) => {
                        let from = m.0.clone();
                        let to = reds
                            .0
                            .entry(from.id())
                            .or_insert_with(|| {
                                let mat = mats.get(&from).cloned().unwrap_or_default();
                                mats.add(reddened(&mat, strength))
                            })
                            .clone();
                        commands.entity(e).insert(Unhurt(from));
                        m.0 = to;
                    }
                    (false, Some(u)) => {
                        m.0 = u.0.clone();
                        commands.entity(e).remove::<Unhurt>();
                    }
                    _ => {}
                }
            } else if let (Ok((e, mut m, was)), Some(rims)) = (rimmed.get_mut(c), rims.as_deref_mut()) {
                match (red, was) {
                    (true, None) => {
                        let from = m.0.clone();
                        let to = match red_rims.0.get(&from.id()) {
                            Some(to) => to.clone(),
                            None => {
                                let Some(mut mat) = rims.get(&from).cloned() else { continue };
                                mat.base = reddened(&mat.base, strength);
                                let to = rims.add(mat);
                                red_rims.0.insert(from.id(), to.clone());
                                to
                            }
                        };
                        commands.entity(e).insert(UnhurtRim(from));
                        m.0 = to;
                    }
                    (false, Some(u)) => {
                        m.0 = u.0.clone();
                        commands.entity(e).remove::<UnhurtRim>();
                    }
                    _ => {}
                }
            }
        }
    }
    hurt.0.retain(|_, t| *t > -0.5);
}

/// How many pictures of a block cracking there are.
const CRACKS: usize = 10;

#[derive(Component)]
pub struct Crack;

/// Cracks that spread over the block being dug as its progress goes up: ten
/// pictures drawn from code, laid on a box a hair bigger than the block.
pub fn cracks(
    mut commands: Commands,
    me: Res<Me>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut made: Local<Option<(Entity, Vec<Handle<StandardMaterial>>)>>,
    mut views: Query<(&mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>), With<Crack>>,
) {
    if made.is_none() {
        let handles: Vec<_> = (0..CRACKS)
            .map(|s| {
                let img = Image::new(
                    bevy::render::render_resource::Extent3d { width: 16, height: 16, depth_or_array_layers: 1 },
                    bevy::render::render_resource::TextureDimension::D2,
                    crack_pixels(s),
                    bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                    bevy::asset::RenderAssetUsages::RENDER_WORLD,
                );
                let mut img = img;
                img.sampler = bevy::image::ImageSampler::nearest();
                mats.add(StandardMaterial { base_color_texture: Some(images.add(img)), unlit: true, alpha_mode: AlphaMode::Blend, depth_bias: 4.0, ..default() })
            })
            .collect();
        let e = commands.spawn((Crack, Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))), MeshMaterial3d(handles[0].clone()), Transform::default(), Visibility::Hidden)).id();
        *made = Some((e, handles));
        return;
    }
    let Some((_, handles)) = made.as_ref() else { return };
    for (mut t, mut v, mut m) in &mut views {
        match me.breaking.filter(|(_, p)| *p > 0.0) {
            Some((at, p)) => {
                t.translation = at.as_vec3() + Vec3::splat(0.5);
                t.scale = Vec3::splat(1.01);
                m.0 = handles[((p * CRACKS as f32) as usize).min(CRACKS - 1)].clone();
                *v = Visibility::Inherited;
            }
            None => *v = Visibility::Hidden,
        }
    }
}

/// One crack picture: dark lines across a 16 by 16 tile, more of them at
/// each stage, as Minecraft's break stages are.
pub(crate) fn crack_pixels(stage: usize) -> Vec<u8> {
    let mut px = vec![0u8; 16 * 16 * 4];
    let reach = 0.3 + 0.7 * stage as f32 / (CRACKS - 1) as f32;
    for y in 0..16i32 {
        for x in 0..16i32 {
            // the lines run from the middle, so the early ones are short
            let (dx, dy) = ((x - 8) as f32, (y - 8) as f32);
            let near = (dx * dx + dy * dy).sqrt() / 11.3;
            let on_line = (x + 2 * y).rem_euclid(7) == 0 || (2 * x - y).rem_euclid(9) == 0 || (x - 3 * y).rem_euclid(11) == 0;
            let h = ((x * 73856093) ^ (y * 19349663)).rem_euclid(97) as f32 / 97.0;
            if on_line && near < reach * 1.1 && h < 0.55 + reach * 0.45 {
                let i = ((y * 16 + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[10, 8, 8, (200.0 + reach * 55.0) as u8]);
            }
        }
    }
    px
}

/// The red edges of the screen after a hurt.
#[derive(Component)]
pub struct Vignette;

/// A square picture that is clear in the middle and red toward the edges,
/// darkest in the corners, stretched over the screen.
fn vignette_image() -> Image {
    const N: usize = 64;
    let mut data = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = ((x as f32 + 0.5) / N as f32 * 2.0 - 1.0, (y as f32 + 0.5) / N as f32 * 2.0 - 1.0);
            let t = (Vec2::new(dx, dy).length() / 1.414).clamp(0.0, 1.0);
            let a = ((t - 0.3) / 0.7).clamp(0.0, 1.0).powf(1.7);
            data.extend_from_slice(&[200, 8, 8, (a * 255.0) as u8]);
        }
    }
    Image::new(
        bevy::render::render_resource::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

pub fn spawn_vignette(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.spawn((
        Vignette,
        // stretched over the whole node, whatever its shape: left on Auto, the
        // square picture drew as a square the height of the screen
        ImageNode { image_mode: NodeImageMode::Stretch, ..ImageNode::new(images.add(vignette_image())).with_color(Color::srgba(1.0, 1.0, 1.0, 0.0)) },
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        GlobalZIndex(20),
        Pickable::IGNORE,
    ));
}

/// How strong the red edges are `fade` (1 to 0) after a hurt: it fades out
/// fast, less strong with Reduce flashing, and not at all if turned off.
pub fn vignette_alpha(fade: f32, on: bool, reduce_flashing: bool) -> f32 {
    if !on {
        return 0.0;
    }
    fade.clamp(0.0, 1.0) * if reduce_flashing { 0.3 } else { 0.6 }
}

pub fn vignette(time: Res<Time>, mut me: ResMut<Me>, settings: Res<Settings>, mut q: Query<&mut ImageNode, With<Vignette>>) {
    me.vignette = (me.vignette - time.delta_secs() / 0.7).max(0.0);
    for mut img in &mut q {
        img.color = Color::srgba(1.0, 1.0, 1.0, vignette_alpha(me.vignette, settings.hurt_flash, settings.reduce_flashing));
    }
}
