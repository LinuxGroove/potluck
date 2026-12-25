//! The LinuxGroove splash: the picture every LinuxGroove game shows first,
//! filling the screen (cropped to fit, never stretched) for a moment, then
//! fading away to the title. Any button skips it once it has been up for a
//! little while.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};

/// How long it stays at full strength, then how long it takes to fade.
pub const HOLD: f32 = 1.5;
pub const FADE: f32 = 0.5;
/// How soon a button may skip it.
pub const SKIP_AFTER: f32 = 0.4;
/// The most one frame counts toward its age, so a hitch while it's up
/// doesn't eat the hold.
pub const LONGEST_FRAME: f32 = 1.0 / 15.0;
/// The longest it waits to be seen before its clock starts anyway.
pub const WAIT_AT_MOST: f32 = 3.0;
/// The picture's own shape.
const SIZE: Vec2 = Vec2::new(1600.0, 1000.0);
/// What shows round it, and behind it while it loads.
const BACK: Color = Color::srgb(0.0706, 0.0627, 0.0941);

#[derive(Component)]
pub struct Splash {
    age: f32,
    /// How long it has waited to be seen.
    waited: f32,
    /// Whether a frame has shown it yet: the first frames, while pipelines
    /// compile, show nothing at all (most of a second at the start, which
    /// ate most of the hold), so its clock waits until a picture of the
    /// window shows something. On Android the app's own loading screen covers
    /// those frames, so it starts seen.
    seen: bool,
    /// Pictures of the window on their way (each takes a while to come back
    /// at the start), and when the last was asked for.
    looking: u8,
    last_look: f32,
}

impl Splash {
    /// Whether the splash has been drawn on the screen.
    pub fn seen(&self) -> bool {
        self.seen || self.waited >= WAIT_AT_MOST
    }
}

/// How many pictures of the window may be on their way at once, and how
/// far apart they're asked for.
const LOOKS: u8 = 3;
const LOOK_EVERY: f32 = 0.1;

/// The splash, for a game with a window.
pub fn add(app: &mut App) {
    app.insert_resource(crate::boot::LateStart).add_systems(Startup, spawn).add_systems(PostStartup, hold_world).add_systems(Update, (release, show).chain());
}

/// Whether a picture of the window shows anything but black: the splash's
/// own background isn't quite.
pub fn shows_something(image: &Image) -> bool {
    let Some(data) = image.data.as_deref() else { return false };
    let px = data.len() / 4;
    (0..64).any(|k| {
        let i = (k * px / 64 + px / 128) * 4;
        data.get(i..i + 3).is_some_and(|c| c.iter().any(|&v| v > 0))
    })
}

#[derive(Component)]
pub struct SplashPicture;

/// The splash's own camera, drawing only it, so the first frames needn't
/// draw the world as well.
#[derive(Component)]
pub struct SplashCamera;

/// The cameras switched off until the splash has been seen: the first frame
/// drew nothing but the splash and still took seconds, most of them the
/// world's pipelines and textures, which wait until the splash is up.
#[derive(Resource)]
struct Held(Vec<Entity>);

fn hold_world(mut commands: Commands, mut cameras: Query<(Entity, &mut Camera), Without<SplashCamera>>, splash: Query<&Splash>) {
    // (Android's own loading screen covers the first frames, so nothing waits there)
    if splash.single().is_ok_and(|s| s.seen()) {
        return;
    }
    let mut held = vec![];
    for (e, mut c) in &mut cameras {
        if c.is_active {
            c.is_active = false;
            held.push(e);
        }
    }
    commands.insert_resource(Held(held));
}

/// Switches the world's cameras on once the splash is on the screen.
fn release(mut commands: Commands, held: Option<Res<Held>>, splash: Query<&Splash>, mut cameras: Query<(&mut Camera, Has<SplashCamera>)>) {
    let Some(held) = held else { return };
    if !splash.single().map_or(true, |s| s.seen()) {
        return;
    }
    for e in &held.0 {
        if let Ok((mut c, _)) = cameras.get_mut(*e) {
            c.is_active = true;
        }
    }
    // the world is drawn under the splash from here, which fades over it
    for (mut c, own) in &mut cameras {
        if own {
            c.clear_color = ClearColorConfig::None;
        }
    }
    commands.remove_resource::<Held>();
    crate::boot::mark("world cameras on");
}

/// The size the picture is drawn at to cover a window of this size (the
/// same shape cropped by the window, as Godot's cover mode does).
pub fn cover(window: Vec2) -> Vec2 {
    let k = (window.x / SIZE.x).max(window.y / SIZE.y);
    SIZE * k
}

/// Its age and how long it has waited after a frame `dt` seconds long: the
/// clock starts once it has been seen, or after `WAIT_AT_MOST` regardless.
pub fn tick(age: f32, waited: f32, dt: f32, seen: bool) -> (f32, f32) {
    if seen || waited >= WAIT_AT_MOST {
        (age + dt.clamp(0.0, LONGEST_FRAME), waited)
    } else {
        (age, waited + dt.max(0.0))
    }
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
    let camera = commands.spawn((SplashCamera, Camera2d, Camera { order: 100, clear_color: ClearColorConfig::Custom(BACK), ..default() })).id();
    commands
        .spawn((
            UiTargetCamera(camera),
            Splash { age: 0.0, waited: 0.0, seen: cfg!(target_os = "android"), looking: 0, last_look: -LOOK_EVERY },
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
    cameras: Query<Entity, With<SplashCamera>>,
) {
    let Ok((e, mut s, mut back)) = splash.single_mut() else { return };
    (s.age, s.waited) = tick(s.age, s.waited, time.delta_secs(), s.seen);
    // pictures of the window until one shows the splash, which has been up
    // since the frame that one is of
    if !s.seen && s.looking < LOOKS && s.waited < WAIT_AT_MOST && s.waited - s.last_look >= LOOK_EVERY {
        s.looking += 1;
        s.last_look = s.waited;
        let asked = s.waited;
        commands.spawn(Screenshot::primary_window()).observe(move |shot: On<ScreenshotCaptured>, mut splash: Query<&mut Splash>| {
            if let Ok(mut s) = splash.single_mut() {
                s.looking = s.looking.saturating_sub(1);
                if !s.seen && shows_something(&shot.image) {
                    s.seen = true;
                    s.age = (s.waited - asked).clamp(0.0, HOLD);
                    crate::boot::mark("splash seen");
                }
            }
        });
    }
    let pressed = keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() || pads.iter().any(|p| p.get_just_pressed().next().is_some());
    if pressed && s.age > SKIP_AFTER && s.age < HOLD {
        s.age = HOLD;
    }
    let k = strength(s.age);
    if k <= 0.0 {
        commands.entity(e).despawn();
        for c in &cameras {
            commands.entity(c).despawn();
        }
        info!("Startup: {}", crate::boot::report());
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

    #[test]
    fn black_is_nothing_and_the_splash_is_something() {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        let size = Extent3d { width: 64, height: 40, depth_or_array_layers: 1 };
        let black = Image::new_fill(size, TextureDimension::D2, &[0, 0, 0, 255], TextureFormat::Bgra8UnormSrgb, default());
        assert!(!shows_something(&black));
        let back = BACK.to_srgba();
        let (r, g, b) = ((back.red * 255.0) as u8, (back.green * 255.0) as u8, (back.blue * 255.0) as u8);
        let splash = Image::new_fill(size, TextureDimension::D2, &[b, g, r, 255], TextureFormat::Bgra8UnormSrgb, default());
        assert!(shows_something(&splash), "its background is dark but not black");
    }

    #[test]
    fn its_clock_starts_when_it_is_drawn() {
        // as measured: two slow frames and a dozen quick ones drawing
        // nothing while pipelines compile
        let (mut age, mut waited) = (0.0, 0.0);
        for dt in [0.0, 0.36, 0.18].into_iter().chain([0.055; 12]) {
            (age, waited) = tick(age, waited, dt, false);
        }
        assert_eq!(age, 0.0, "not a moment of the hold goes unseen");
        assert!(waited > 1.0);
        (age, _) = tick(age, waited, 1.0 / 60.0, true);
        assert_eq!(age, 1.0 / 60.0, "ordinary frames count as they are");
        assert_eq!(tick(0.5, 0.0, 0.4, true).0, 0.5 + LONGEST_FRAME, "a hitch counts as a short frame");
        assert!(tick(0.0, WAIT_AT_MOST, 0.02, false).0 > 0.0, "it doesn't wait for ever");
    }
}
