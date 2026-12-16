//! The giant Potluck tag in the sky over the Lobby's plaza: the same
//! graffiti picture as the tag wall by the start (`assets/tags/potluck.png`),
//! drawn as one big unlit square past the arches, facing the start. It is only
//! a picture each game draws for itself (nothing is saved or sent), so it
//! needs no blocks and no lights, and glows by night as by day.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;

use crate::world::{self, Voxels};

/// Where it hangs: over the sea past the arches' rows, high enough to clear
/// them from the start.
const MIDDLE: Vec3 = Vec3::new(192.0, 74.0, 160.0);
/// Its width in blocks; the picture is 440 x 150.
const WIDTH: f32 = 140.0;

/// Marks the tag's square.
#[derive(Component)]
pub struct SkyTag;

/// Hangs the tag while the world is the Lobby's plaza and takes it down in
/// any other.
pub fn show(
    mut commands: Commands,
    voxels: Res<Voxels>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut hung: Local<Option<Entity>>,
) {
    let plaza = world::is_plaza(voxels.seed);
    if plaza == hung.is_some() {
        return;
    }
    if !plaza {
        if let Some(e) = hung.take() {
            commands.entity(e).despawn();
        }
        return;
    }
    let Some(bytes) = crate::tags::embedded("potluck.png") else { return };
    let Ok(img) = Image::from_buffer(bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::nearest(), RenderAssetUsages::RENDER_WORLD) else { return };
    let (w, h) = (img.width() as f32, img.height() as f32);
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(img)),
        alpha_mode: AlphaMode::Mask(0.5),
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    *hung = Some(
        commands
            .spawn((
                SkyTag,
                Mesh3d(meshes.add(Rectangle::new(1.0, 1.0))),
                MeshMaterial3d(material),
                Transform { translation: MIDDLE, scale: Vec3::new(WIDTH, WIDTH * h / w, 1.0), ..default() },
                bevy::light::NotShadowCaster,
                crate::render::NotRaytraced,
            ))
            .id(),
    );
}
