//! The piece painter: while a piece is open in the maker (`Focus::draft`),
//! the person in the mirror wears it, and the mouse, or the right stick on a
//! pad, aims a dot at it from the camera: the pixel under the dot is marked
//! and painting changes it, wrapped round the corners of the boxes.

use crate::creatures::Person;
use crate::player::{MainCamera, Me};
use crate::skins::Mirror;
use crate::ui::Focus;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// The square that shows the pixel under the dot.
#[derive(Component)]
pub struct PaintCursor;

/// How fast the right stick moves the dot, in screen heights a second.
const STICK_SPEED: f32 = 0.9;

#[allow(clippy::too_many_arguments)]
pub fn paint(
    mut commands: Commands,
    mut focus: ResMut<Focus>,
    me: Res<Me>,
    mirror: Res<Mirror>,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    pads: Query<&Gamepad>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut cursor: Query<(&mut Node, &mut Visibility), With<PaintCursor>>,
    mut last: Local<Option<Vec2>>,
    mut person: Query<&Person>,
) {
    let _ = &mut person;
    let painting = focus.painting_piece().is_some();
    // the color picker is open over the mirror: clicks are its own
    let painting = painting && focus.picking.is_none() && !focus.shaping;
    if !painting {
        for (_, mut v) in &mut cursor {
            *v = Visibility::Hidden;
        }
        return;
    }
    let Ok(window) = windows.single() else { return };
    let size = window.size();
    // the dot follows the mouse when it moves, else the right stick
    let at = window.cursor_position();
    if at.is_some() && at != *last {
        focus.reticle = at.unwrap_or_default();
    } else {
        let rs = pads.iter().next().map(|p| p.right_stick()).unwrap_or(Vec2::ZERO);
        if rs.length() > 0.15 {
            let r = focus.reticle;
            let r = if r.x < 0.0 { size * Vec2::new(0.7, 0.5) } else { r };
            focus.reticle = (r + Vec2::new(rs.x, -rs.y) * rs.length() * STICK_SPEED * size.y * time.delta_secs()).clamp(Vec2::ZERO, size);
        } else if focus.reticle.x < 0.0 {
            focus.reticle = size * Vec2::new(0.7, 0.5);
        }
    }
    *last = at;
    let Ok((camera, gt)) = cam.single() else { return };
    // the person stands where the mirror has them, turned round
    let body = Transform::from_translation(me.pos).with_rotation(Quat::from_rotation_y(mirror.way + mirror.turn));
    let ray = camera.viewport_to_world(gt, focus.reticle).ok();
    let hit = ray.and_then(|ray| {
        let inv = body.compute_affine().inverse();
        let from = inv.transform_point3(ray.origin);
        let dir = inv.transform_vector3(*ray.direction);
        focus.draft.as_ref()?.hit_on(from, dir, focus.over)
    });
    // the marked pixel: the box round its projected corners
    let mut shown = false;
    if let (Some(hit), Some(d)) = (hit, focus.draft.as_ref()) {
        let pts: Vec<Vec2> = d.pixel_corners(hit).iter().filter_map(|p| camera.world_to_viewport(gt, body.transform_point(*p)).ok()).collect();
        if pts.len() == 4 {
            let lo = pts.iter().fold(Vec2::MAX, |a, p| a.min(*p));
            let hi = pts.iter().fold(Vec2::MIN, |a, p| a.max(*p));
            let w = (hi - lo).max(Vec2::splat(6.0));
            let mut spawned = false;
            for (mut n, mut v) in &mut cursor {
                n.left = Val::Px(lo.x);
                n.top = Val::Px(lo.y);
                n.width = Val::Px(w.x);
                n.height = Val::Px(w.y);
                *v = Visibility::Inherited;
                spawned = true;
            }
            if !spawned {
                commands.spawn((
                    PaintCursor,
                    Node { position_type: PositionType::Absolute, left: Val::Px(lo.x), top: Val::Px(lo.y), width: Val::Px(w.x), height: Val::Px(w.y), border: UiRect::all(Val::Px(2.0)), ..default() },
                    BorderColor::all(Color::WHITE),
                    GlobalZIndex(40),
                    Pickable::IGNORE,
                ));
            }
            shown = true;
        }
    }
    if !shown {
        for (_, mut v) in &mut cursor {
            *v = Visibility::Hidden;
        }
    }
    // paint, or rub out
    let Some(hit) = hit else { return };
    let trigger = |b| pads.iter().any(|p| p.pressed(b));
    let rub = mouse.pressed(MouseButton::Right) || trigger(GamepadButton::LeftTrigger2);
    let paint = mouse.pressed(MouseButton::Left) || trigger(GamepadButton::RightTrigger2);
    if !(rub || paint) {
        return;
    }
    let letter = if rub || focus.erase {
        b'.'
    } else {
        let rgb = crate::skins::hsv_to_rgb(focus.brush[0], focus.brush[1], focus.brush[2]);
        match focus.draft.as_mut().and_then(|d| d.letter_for(rgb)) {
            Some(l) => l,
            None => {
                focus.status = "That piece has all 32 colors it can use.".into();
                return;
            }
        }
    };
    if let Some(d) = focus.draft.as_mut() {
        d.paint(hit, letter);
    }
}

/// The frame round the box the Shape page works on, so it's plain which one
/// that is.
#[derive(Component)]
pub struct BoxMark;

pub fn mark_box(
    mut commands: Commands,
    focus: Res<Focus>,
    me: Res<Me>,
    mirror: Res<Mirror>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut mark: Query<(&mut Node, &mut Visibility), With<BoxMark>>,
) {
    let draft = focus.painting_piece().filter(|_| focus.shaping && focus.picking.is_none());
    let frame = draft.and_then(|d| {
        let (camera, gt) = cam.single().ok()?;
        let body = Transform::from_translation(me.pos).with_rotation(Quat::from_rotation_y(mirror.way + mirror.turn));
        let pts: Vec<Vec2> = d.box_corners(focus.box_sel.min(d.boxes.len() - 1)).iter().filter_map(|p| camera.world_to_viewport(gt, body.transform_point(*p)).ok()).collect();
        if pts.len() < 8 {
            return None;
        }
        let lo = pts.iter().fold(Vec2::MAX, |a, p| a.min(*p));
        let hi = pts.iter().fold(Vec2::MIN, |a, p| a.max(*p));
        Some((lo, (hi - lo).max(Vec2::splat(8.0))))
    });
    let Some((lo, size)) = frame else {
        for (_, mut v) in &mut mark {
            *v = Visibility::Hidden;
        }
        return;
    };
    let mut found = false;
    for (mut n, mut v) in &mut mark {
        n.left = Val::Px(lo.x);
        n.top = Val::Px(lo.y);
        n.width = Val::Px(size.x);
        n.height = Val::Px(size.y);
        *v = Visibility::Inherited;
        found = true;
    }
    if !found {
        commands.spawn((
            BoxMark,
            Node { position_type: PositionType::Absolute, left: Val::Px(lo.x), top: Val::Px(lo.y), width: Val::Px(size.x), height: Val::Px(size.y), border: UiRect::all(Val::Px(2.0)), ..default() },
            BorderColor::all(Color::srgb(1.0, 0.85, 0.3)),
            GlobalZIndex(40),
            Pickable::IGNORE,
        ));
    }
}
