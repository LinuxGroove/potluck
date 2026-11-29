//! The night sky: a few thousand stars, a band where they crowd together,
//! and the moon, on a sphere round the camera that turns with the sun, so
//! they rise in the east and set in the west through the night. They come
//! out as the sun goes down and fade behind cloud, fog and storms; in the
//! Long Dusk they stand still, as its sun does, so the Long Night is always
//! starlit. They're drawn adding light before anything else see-through,
//! so clouds pass in front of them, and the land, the far land and the sea
//! hide them by depth. Nothing twinkles or flashes.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{Clock, Gloom, NotRaytraced, Tier};
use crate::noise::{smooth, Rng};
use crate::player::{MainCamera, Me};

/// How many stars are scattered over the sky, and how many more crowd into
/// the band across it.
const STARS: usize = 2600;
const BAND: usize = 1800;
/// How far off they are: past the open sea where the atmosphere draws the
/// sky, and inside Low's dome (870) where it doesn't.
const FAR: f32 = 16_000.0;
const INSIDE_DOME: f32 = 600.0;
/// A star's size across, as an angle (radians): the faintest about two
/// pixels at 1080p, the brightest about five.
const SIZE: (f32, f32) = (0.0019, 0.005);
/// The moon's size across, its glow round it included.
const MOON: f32 = 0.11;
/// Ahead of everything else see-through when Bevy sorts them, so clouds and
/// water draw over the sky (it nudges their depth a hair further off too).
const FIRST: f32 = -100_000.0;
/// Where the band of stars runs: the great circle round this.
const BAND_POLE: Vec3 = Vec3::new(0.42, 0.55, 0.72);

/// The sky turns about the north-south line, as the sun's path does (it
/// crosses from east to south to west, `render::sky`), so the moon, which
/// is always opposite the sun, sits still on the turning sphere here.
pub(crate) fn moon_at() -> Vec3 {
    Vec3::new(-1.0, 0.0, 0.35).normalize()
}

#[derive(Component)]
pub struct Stars {
    moon: bool,
}

#[derive(Resource)]
pub struct StarLook {
    stars: Handle<StandardMaterial>,
    moon: Handle<StandardMaterial>,
    /// How bright they were last set, so the materials change only as that does.
    shown: (f32, f32),
}

/// One star: which way, how bright (linear, before the night fades it) and
/// its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Star {
    pub at: Vec3,
    pub bright: f32,
    pub colour: Vec3,
}

/// The sky's stars, the same every time.
pub(crate) fn sky() -> Vec<Star> {
    let mut rng = Rng::new(0x57A2);
    let mut out = Vec::with_capacity(STARS + BAND);
    let pole = BAND_POLE.normalize();
    let (b1, b2) = pole.any_orthonormal_pair();
    for i in 0..STARS + BAND {
        let at = if i < STARS {
            let z = rng.next() * 2.0 - 1.0;
            let a = rng.next() * std::f32::consts::TAU;
            let r = (1.0 - z * z).max(0.0).sqrt();
            Vec3::new(r * a.cos(), r * a.sin(), z)
        } else {
            // round the band, thickest along its middle
            let a = rng.next() * std::f32::consts::TAU;
            let off = (rng.next() + rng.next() + rng.next() - 1.5) * 0.16;
            (b1 * a.cos() + b2 * a.sin() + pole * off).normalize()
        };
        // most are faint and a few bright, the band's fainter still
        let u = rng.next();
        let bright = if i < STARS { 0.1 + 1.3 * u.powi(5) } else { 0.07 + 0.25 * u.powi(3) };
        let warm = rng.next();
        let colour = if warm < 0.25 {
            Vec3::new(0.78, 0.86, 1.0)
        } else if warm < 0.8 {
            Vec3::new(1.0, 0.98, 0.95)
        } else if warm < 0.95 {
            Vec3::new(1.0, 0.88, 0.72)
        } else {
            Vec3::new(1.0, 0.72, 0.52)
        };
        out.push(Star { at, bright, colour });
    }
    // the moon and the stars turn together, so none is ever behind the moon
    let moon = moon_at();
    out.retain(|s| s.at.dot(moon) < (MOON * 0.6).cos());
    out
}

/// A square facing the middle, `size` across (radians), `r` out along `at`.
fn square(pos: &mut Vec<[f32; 3]>, normals: &mut Vec<[f32; 3]>, uvs: &mut Vec<[f32; 2]>, idx: &mut Vec<u32>, at: Vec3, r: f32, size: f32) {
    let (t1, t2) = at.any_orthonormal_pair();
    let h = size * 0.5 * r;
    let c = at * r;
    let n = pos.len() as u32;
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let p = c + t1 * (u * 2.0 - 1.0) * h + t2 * (v * 2.0 - 1.0) * h;
        pos.push(p.into());
        normals.push((-at).into());
        uvs.push([u, v]);
    }
    idx.extend_from_slice(&[n, n + 1, n + 2, n, n + 2, n + 3]);
}

fn star_mesh(r: f32) -> Mesh {
    let (mut pos, mut normals, mut uvs, mut idx, mut colours) = (vec![], vec![], vec![], vec![], vec![]);
    for s in sky() {
        let size = SIZE.0 + (SIZE.1 - SIZE.0) * (s.bright / 1.4).clamp(0.0, 1.0).sqrt();
        square(&mut pos, &mut normals, &mut uvs, &mut idx, s.at, r, size);
        let c = s.colour * s.bright;
        colours.extend([[c.x, c.y, c.z, 1.0]; 4]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(Indices::U32(idx))
}

fn moon_mesh(r: f32) -> Mesh {
    let (mut pos, mut normals, mut uvs, mut idx) = (vec![], vec![], vec![], vec![]);
    square(&mut pos, &mut normals, &mut uvs, &mut idx, moon_at(), r, MOON);
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(idx))
}

/// A soft round dot, small, so a star a few pixels across isn't a
/// shrunk-down picture that shimmers as the sky turns.
fn dot() -> Image {
    const N: u32 = 8;
    let mut data = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let d = Vec2::new(x as f32 + 0.5 - N as f32 / 2.0, y as f32 + 0.5 - N as f32 / 2.0).length() / (N as f32 / 2.0);
            let a = (-(d * d) * 5.0).exp() * (1.0 - smooth(0.85, 1.0, d));
            data.extend([255, 255, 255, (a * 255.0).round() as u8]);
        }
    }
    image(N, data)
}

/// The moon: a pale disc with darker seas, and a faint glow round it (the
/// glow for Low, which has no bloom).
pub(crate) fn moon_picture() -> Image {
    const N: u32 = 64;
    // the disc fills this much of the square; the rest is glow
    const DISC: f32 = 0.3;
    let mut data = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / N as f32 - 0.5;
            let d = p.length() / DISC;
            // a few soft seas, and a little grain
            let seas = [(Vec2::new(-0.29, -0.19), 0.31), (Vec2::new(0.24, -0.29), 0.21), (Vec2::new(0.1, 0.29), 0.26), (Vec2::new(-0.38, 0.33), 0.14)];
            let sea = seas.iter().map(|&(c, r)| 1.0 - smooth(r * 0.55, r, (p / DISC - c).length())).fold(0.0f32, f32::max);
            let grain = crate::noise::hash2(x as i32, y as i32, 77) * 0.06;
            let shade = (1.0 - 0.38 * sea - grain) * (1.0 - 0.18 * smooth(0.6, 1.0, d));
            let disc = 1.0 - smooth(0.94, 1.0, d);
            // gone before the square's edge, so no edge shows
            let glow = (1.0 - smooth(1.0, 1.6, d)).powi(2) * 0.16;
            let a = disc.max(glow);
            let c = if a > 0.0 { (shade * disc + 0.9 * glow * (1.0 - disc)) / a } else { 0.0 };
            let c = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
            data.extend([c, c, ((c as f32) * 0.96) as u8, (a.clamp(0.0, 1.0) * 255.0).round() as u8]);
        }
    }
    image(N, data)
}

fn image(n: u32, data: Vec<u8>) -> Image {
    Image::new(Extent3d { width: n, height: n, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD)
}

pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, tier: Tier) {
    if std::env::var("POTLUCK_OFF").unwrap_or_default().split(',').any(|o| o.trim() == "stars") {
        return;
    }
    let r = if tier == Tier::Low { INSIDE_DOME } else { FAR };
    let mat = |texture: Image, images: &mut Assets<Image>, bias: f32| StandardMaterial {
        base_color: Color::BLACK,
        base_color_texture: Some(images.add(texture)),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        fog_enabled: false,
        double_sided: true,
        cull_mode: None,
        depth_bias: bias,
        ..default()
    };
    let stars = mats.add(mat(dot(), images, FIRST));
    let moon = mats.add(mat(moon_picture(), images, FIRST + 1.0));
    for (mesh, m, is_moon) in [(star_mesh(r), &stars, false), (moon_mesh(r), &moon, true)] {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(m.clone()),
            Transform::default(),
            Visibility::Hidden,
            Stars { moon: is_moon },
            NotShadowCaster,
            bevy::light::NotShadowReceiver,
            bevy::camera::visibility::NoFrustumCulling,
            NotRaytraced,
        ));
    }
    commands.insert_resource(StarLook { stars, moon, shown: (-1.0, -1.0) });
}

/// How much the stars show (0 to 1) with the sun `up` (the sine of how high
/// it is) under the weather: the brightest first as the sun goes under,
/// all of them by 8 degrees down, gone behind cloud, fog and storms.
pub(crate) fn shown(up: f32, gloom: &Gloom) -> f32 {
    let night = 1.0 - smooth(-0.14, 0.0, up);
    night * weathered(gloom)
}

/// And the moon, which shows a little earlier in the dusk.
pub(crate) fn moon_shown(up: f32, gloom: &Gloom) -> f32 {
    (1.0 - smooth(-0.12, 0.06, up)) * weathered(gloom)
}

fn weathered(gloom: &Gloom) -> f32 {
    (1.0 - smooth(0.2, 0.85, gloom.cover)) * (1.0 - smooth(0.05, 0.6, gloom.fog)) * (1.0 - gloom.storm.clamp(0.0, 1.0))
}

/// Keeps the sky round the camera, turned for the time of day it shows,
/// and as bright as the night and the weather say.
#[allow(clippy::too_many_arguments)]
pub fn turn(
    clock: Res<Clock>,
    me: Res<Me>,
    look: Option<ResMut<StarLook>>,
    weather: Res<crate::sky::Weather>,
    settings: Res<crate::settings::Settings>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&GlobalTransform, With<MainCamera>>,
    mut sky: Query<(&Stars, &mut Transform, &mut Visibility)>,
) {
    let Some(mut look) = look else { return };
    let Ok(cam) = cam.single() else { return };
    let a = std::f32::consts::TAU * (clock.shown() - 0.25);
    let up = a.sin();
    let gloom = Gloom::of(&weather, settings.reduce_flashing);
    let now = if me.under_water { (0.0, 0.0) } else { (shown(up, &gloom), moon_shown(up, &gloom)) };
    for (s, mut t, mut v) in &mut sky {
        t.translation = cam.translation();
        t.rotation = Quat::from_rotation_z(a);
        let k = if s.moon { now.1 } else { now.0 };
        v.set_if_neq(if k > 0.002 { Visibility::Inherited } else { Visibility::Hidden });
    }
    if (now.0 - look.shown.0).abs() > 0.004 || (now.1 - look.shown.1).abs() > 0.004 || (now.0 == 0.0) != (look.shown.0 == 0.0) {
        look.shown = now;
        if let Some(mut m) = mats.get_mut(&look.stars) {
            m.base_color = Color::linear_rgb(now.0, now.0, now.0);
        }
        if let Some(mut m) = mats.get_mut(&look.moon) {
            // brighter than white, so bloom gives it a halo where there's bloom
            let k = now.1 * 1.15;
            m.base_color = Color::linear_rgb(k, k, k * 0.97);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stars_are_the_same_every_time_and_all_over_the_sky() {
        let a = sky();
        assert_eq!(a, sky(), "the same sky every time");
        assert!(a.len() <= STARS + BAND && a.len() > STARS + BAND - 20, "{} stars", a.len());
        assert!(a.iter().all(|s| s.at.dot(moon_at()) < (MOON * 0.5).cos()), "none behind the moon");
        assert!(a.iter().all(|s| (s.at.length() - 1.0).abs() < 1e-3 && s.bright > 0.0 && s.bright < 1.5));
        // all round the sky, not bunched on one side
        for d in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
            let near = a.iter().filter(|s| s.at.dot(d) > 0.9).count();
            assert!(near > 60, "{near} stars toward {d}");
        }
        // a few bright ones, most faint
        let bright = a.iter().filter(|s| s.bright > 1.0).count();
        assert!(bright > 20 && bright < 300, "{bright} bright stars");
        // and the band crowded
        let pole = BAND_POLE.normalize();
        let in_band = a.iter().filter(|s| s.at.dot(pole).abs() < 0.1).count() as f32 / a.len() as f32;
        assert!(in_band > 0.3, "{in_band} of the stars in the band");
    }

    #[test]
    fn stars_come_out_at_night_and_hide_behind_cloud() {
        let clear = Gloom::default();
        let at = |t: f32| (std::f32::consts::TAU * (t - 0.25)).sin();
        assert_eq!(shown(at(0.5), &clear), 0.0, "none at noon");
        assert_eq!(shown(at(0.25), &clear), 0.0, "none at sunrise");
        assert!(shown(at(0.0), &clear) > 0.99, "all at midnight");
        assert!(shown(at(0.755), &clear) > 0.0 && shown(at(0.755), &clear) < shown(at(0.77), &clear), "coming out through the dusk");
        let overcast = Gloom { cover: 1.0, ..Gloom::default() };
        assert_eq!(shown(at(0.0), &overcast), 0.0, "none under cloud");
        let foggy = Gloom { fog: 0.8, ..Gloom::default() };
        assert_eq!(shown(at(0.0), &foggy), 0.0, "or in fog");
        assert!(moon_shown(at(0.0), &clear) > 0.99 && moon_shown(at(0.5), &clear) == 0.0);
        // the moon is opposite the sun, as the moonlight is
        let a = std::f32::consts::TAU * (0.0 - 0.25);
        let moon = Quat::from_rotation_z(a) * moon_at();
        let light = Vec3::new(-a.cos(), -a.sin(), 0.35).normalize();
        assert!(moon.dot(light) > 0.999, "the moon is where its light comes from: {moon} {light}");
        assert!(moon.y > 0.9, "and high at midnight");
    }

    #[test]
    fn the_long_night_is_starlit_and_the_gold_is_not() {
        use crate::world::dusk;
        let clear = Gloom::default();
        let up = |x: f32| (std::f32::consts::TAU * (dusk::sky_time(x) - 0.25)).sin();
        assert!(shown(up(29_500.0), &clear) > 0.9, "stars over the Long Night");
        let gloaming = shown(up(25_950.0), &clear);
        assert!(gloaming > 0.05 && gloaming < 0.5, "a few over the Gloaming: {gloaming}");
        assert_eq!(shown(up(24_700.0), &clear), 0.0, "none in the Gold");
    }

    #[test]
    fn the_moon_is_a_round_picture() {
        let m = moon_picture();
        let data = m.data.as_ref().unwrap();
        let alpha = |x: usize, y: usize| data[(y * 64 + x) * 4 + 3];
        assert_eq!(alpha(32, 32), 255, "solid in the middle");
        assert_eq!(alpha(0, 0), 0, "clear in the corners");
        assert!(alpha(32, 32 + 22) < 255 && alpha(32, 32 + 22) > 0, "a glow round the edge");
        assert!((0..64).all(|i| alpha(i, 0) == 0 && alpha(0, i) == 0 && alpha(i, 63) == 0 && alpha(63, i) == 0), "and none at the square's edge");
    }
}
