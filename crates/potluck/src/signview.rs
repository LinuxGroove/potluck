//! Reading and writing a sign, or a creation's notice board: the sign is
//! held up close to the camera, tilted a little so its top and side show,
//! with its words (or the board's notes) on its face as part of it. It's
//! nearer than anything in the world, so nothing can come between.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::blocks;
use crate::world::Voxels;

/// How much of the picture's width a sign's writing takes.
pub const SHARE: f32 = 0.5;

/// How much of the picture's width a notice board takes.
pub const BOARD_SHARE: f32 = 0.66;

/// How far up the board is held, as a share of half the picture's height,
/// leaving room under it for Close.
pub const LIFT: f32 = 0.14;

/// How far in front of the camera it's held.
const HELD: f32 = 0.3;

/// What's on the face of what's held, kept by the screen that draws the
/// menu (`Focus::art`) for `held_board` to put on the model.
#[derive(Clone, Debug, PartialEq)]
pub enum Art {
    /// A sign's lines, and the one being typed on.
    Sign { lines: Vec<String>, mark: Option<usize> },
    /// A notice board.
    Board { kicker: Option<String>, title: String, sub: Option<String>, notes: Vec<String>, picked: Option<usize> },
}

/// A sign or board held up to the camera.
#[derive(Component)]
pub struct Held {
    art: Art,
    at: Option<IVec3>,
}

/// Where the face is in the model and how big, in blocks: the wood's
/// middle and size, and the middle of what's written on it.
struct Spot {
    thing: u16,
    wood: Vec3,
    wood_size: Vec2,
    ink: Vec3,
    ink_size: Vec2,
    /// What share of the picture's width the ink takes.
    share: f32,
}

fn spot(art: &Art, voxels: &Voxels, at: Option<IVec3>) -> Spot {
    match art {
        Art::Board { .. } => Spot { thing: blocks::WALL_SIGN, wood: Vec3::new(0.0, 0.0, -0.375), wood_size: Vec2::new(14.0, 8.0) / 16.0, ink: Vec3::new(0.0, 0.0, -0.375), ink_size: Vec2::new(14.0, 8.0) / 16.0, share: BOARD_SHARE },
        Art::Sign { .. } => {
            let wall = at.is_some_and(|a| (blocks::WALL_SIGN..blocks::WALL_SIGN + 4).contains(&voxels.at(a)));
            if wall {
                Spot { thing: blocks::WALL_SIGN, wood: Vec3::new(0.0, 0.0, -0.375), wood_size: Vec2::new(14.0, 8.0) / 16.0, ink: Vec3::new(0.0, 0.0, -0.375), ink_size: Vec2::new(13.0, 6.5) / 16.0, share: SHARE }
            } else {
                Spot { thing: blocks::SIGN, wood: Vec3::new(0.0, 11.5 / 16.0 - 0.5, 9.0 / 16.0 - 0.5), wood_size: Vec2::new(14.0, 7.0) / 16.0, ink: Vec3::new(0.0, 11.0 / 16.0 - 0.5, 9.0 / 16.0 - 0.5), ink_size: Vec2::new(13.0, 6.5) / 16.0, share: SHARE }
            }
        }
    }
}

/// While a sign or notice board is open, its model hangs in front of the
/// picture, as wide as `Spot::share` of it, tilted so its top and a side
/// show, with a clean plank face and the words or notes on it.
pub fn held_board(
    mut commands: Commands,
    focus: Res<crate::ui::Focus>,
    voxels: Res<Voxels>,
    fonts: Res<crate::ui::Fonts>,
    mut making: crate::held::Making,
    cam: Query<(Entity, &Projection), With<crate::player::MainCamera>>,
    mut held: Query<(Entity, &mut Transform, &Held)>,
) {
    let at = match focus.screen {
        crate::ui::Screen::Sign(a) => Some(IVec3::from_array(a)),
        _ => None,
    };
    let art = focus.art.clone().filter(|_| crate::ui::draw::board_of(&focus));
    let Some(art) = art else {
        for (e, ..) in &held {
            commands.entity(e).despawn();
        }
        return;
    };
    let Ok((camera, Projection::Perspective(p))) = cam.single() else { return };
    let sp = spot(&art, &voxels, at);
    let half_h = HELD * (p.fov / 2.0).tan();
    let scale = 2.0 * half_h * p.aspect_ratio * sp.share / sp.ink_size.x;
    // tilted a little: the top and the left side show
    let turn = if matches!(art, Art::Board { .. }) { Quat::from_euler(EulerRot::YXZ, 0.16, 0.2, 0.0) } else { Quat::from_euler(EulerRot::YXZ, 0.3, 0.32, 0.0) };
    let lift = if matches!(art, Art::Board { .. }) { LIFT * half_h } else { 0.0 };
    let at_t = Transform { translation: Vec3::new(0.0, lift, -HELD) - turn * (sp.ink * scale), rotation: turn, scale: Vec3::splat(scale) };
    if let Some((e, mut t, h)) = held.iter_mut().next().map(|(e, t, h)| (e, t, h)) {
        if h.art == art && h.at == at {
            *t = at_t;
            return;
        }
        commands.entity(e).despawn();
    }
    let Some(look) = making.look(sp.thing as crate::items::Thing) else { return };
    let (meshes, mats, images) = making.assets();
    let root = commands.spawn((Held { art: art.clone(), at }, at_t, Visibility::Inherited, ChildOf(camera))).id();
    crate::held::draw(&mut commands, root, &look, false);
    // a clean face of planks over the block's own texture, so no seam runs through the words
    let wood = mats.add(StandardMaterial { base_color_texture: Some(fonts.dark_wide.clone()), unlit: true, ..default() });
    commands.spawn((Mesh3d(meshes.add(Rectangle::new(sp.wood_size.x, sp.wood_size.y))), MeshMaterial3d(wood), Transform::from_translation(sp.wood + Vec3::Z * 0.002), NotShadowCaster, ChildOf(root)));
    let image = match &art {
        Art::Sign { lines, mark } => crate::holders::writing_image_in(lines, true, *mark),
        Art::Board { kicker, title, sub, notes, picked } => crate::signart::board_image(kicker.as_deref(), title, sub.as_deref(), notes, *picked),
    };
    let ink = mats.add(StandardMaterial { base_color_texture: Some(images.add(image)), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    commands.spawn((Mesh3d(meshes.add(Rectangle::new(sp.ink_size.x, sp.ink_size.y))), MeshMaterial3d(ink), Transform::from_translation(sp.ink + Vec3::Z * 0.004), NotShadowCaster, ChildOf(root)));
}
