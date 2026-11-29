//! The LinuxGroove splash: the picture every LinuxGroove game shows first,
//! filling the screen (cropped to fit, never stretched) for a moment, then
//! fading away to the title. Any button skips it once it has been up for a
//! little while.

use bevy::prelude::*;

/// How long it stays at full strength, then how long it takes to fade.
pub const HOLD: f32 = 1.5;
pub const FADE: f32 = 0.5;
/// How soon a button may skip it.
pub const SKIP_AFTER: f32 = 0.4;
/// The picture's own shape.
const SIZE: Vec2 = Vec2::new(1600.0, 1000.0);
/// What shows round it, and behind it while it loads.
const BACK: Color = Color::srgb(0.0706, 0.0627, 0.0941);

#[derive(Component)]
pub struct Splash {
    age: f32,
}

#[derive(Component)]
pub struct SplashPicture;

/// The size the picture is drawn at to cover a window of this size (the
/// same shape cropped by the window, as Godot's cover mode does).
pub fn cover(window: Vec2) -> Vec2 {
    let k = (window.x / SIZE.x).max(window.y / SIZE.y);
    SIZE * k
}

/// How strong the splash is after `age` seconds, from 1 down to 0.
pub fn strength(age: f32) -> f32 {
    (1.0 - (age - HOLD) / FADE).clamp(0.0, 1.0)
}

pub fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    let png = include_bytes!("../../../assets/splash/linuxgroove.png");
    let picture = Image::from_buffer(png, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::linear(), RenderAssetUsages::RENDER_WORLD)
        .map(|i| images.add(i))
        .unwrap_or_default();
    commands
        .spawn((
            Splash { age: 0.0 },
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), overflow: Overflow::clip(), ..default() },
            BackgroundColor(BACK),
            GlobalZIndex(100),
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((SplashPicture, ImageNode::new(picture), Node { position_type: PositionType::Absolute, left: percent(50), top: percent(50), ..default() }, Pickable::IGNORE));
        });
}

/// Sizes the picture to the window, ages the splash, fades it and takes it
/// away; a button, key or click skips it.
pub fn show(
    mut commands: Commands,
    time: Res<Time<Real>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut splash: Query<(Entity, &mut Splash, &mut BackgroundColor)>,
    mut picture: Query<(&mut Node, &mut ImageNode), With<SplashPicture>>,
) {
    let Ok((e, mut s, mut back)) = splash.single_mut() else { return };
    s.age += time.delta_secs();
    let pressed = keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() || pads.iter().any(|p| p.get_just_pressed().next().is_some());
    if pressed && s.age > SKIP_AFTER && s.age < HOLD {
        s.age = HOLD;
    }
    let k = strength(s.age);
    if k <= 0.0 {
        commands.entity(e).despawn();
        return;
    }
    back.0 = BACK.with_alpha(k);
    if let (Ok((mut node, mut image)), Ok(w)) = (picture.single_mut(), windows.single()) {
        let size = cover(Vec2::new(w.width(), w.height()));
        node.width = px(size.x);
        node.height = px(size.y);
        node.margin = UiRect { left: px(-size.x / 2.0), top: px(-size.y / 2.0), ..default() };
        image.color = Color::WHITE.with_alpha(k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_covers_every_window_shape_without_stretching() {
        for w in [Vec2::new(1280.0, 800.0), Vec2::new(1920.0, 1080.0), Vec2::new(800.0, 1280.0), Vec2::new(3840.0, 1600.0)] {
            let c = cover(w);
            assert!(c.x >= w.x - 0.01 && c.y >= w.y - 0.01, "{w} is covered by {c}");
            assert!((c.x / c.y - SIZE.x / SIZE.y).abs() < 1e-4, "same shape");
        }
    }

    #[test]
    fn it_holds_then_fades_then_goes() {
        assert_eq!(strength(0.0), 1.0);
        assert_eq!(strength(HOLD), 1.0);
        assert!(strength(HOLD + FADE / 2.0) < 1.0);
        assert_eq!(strength(HOLD + FADE), 0.0);
    }
}
