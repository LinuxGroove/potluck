//! Clouds: small blocky ones high over the island, drifting with the wind.
//! They're real blocks a cloud's own size, lit by the sun, with a soft blue
//! underside, broken up into islets with open sky between, so none hangs
//! over the player like a ceiling. One mesh, repeated round the player on
//! every tier, and left out of the ray traced scene.
//!
//! As the weather (`sky::Weather`) clouds over, a lower deck comes in under
//! them: heavy billows, then a grey sheet behind them reaching out to the
//! horizon, where the fog takes it. Both are drawn only while there's any
//! cloud, and both grey with the fog and darken in a storm (`Gloom`).

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::Affine2;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{Clock, Gloom, NotRaytraced};
use crate::noise::{smooth, tnoise};
use crate::player::Me;
use crate::sky::Weather;

/// How high the clouds' undersides float (the world is 128 tall, and a
/// player flies no higher than 168, so nobody sees one from above).
const HEIGHT: f32 = 206.0;
/// The pattern's cells along one side, how many blocks wide each is and how
/// many tall a step of cloud is.
const CELLS: i32 = 144;
const CELL: f32 = 7.0;
const STEP: f32 = 4.0;
/// Blocks one copy of the pattern covers.
const TILE: f32 = CELLS as f32 * CELL;
/// The wind, in blocks a second.
const WIND: Vec2 = Vec2::new(2.2, 0.9);
/// The deck's texture's size.
const SIZE: u32 = 512;

/// The deck under the clouds: the grey sheet, and the billows under it.
const SHEET_HEIGHT: f32 = 190.0;
const BILLOWS_HEIGHT: f32 = 180.0;
/// The deck's radius: far enough that its rim is near the horizon (the
/// fog has it long before).
const DECK_RADIUS: f32 = 6000.0;
/// Blocks one copy of the billows' texture covers.
const BILLOWS_TILE: f32 = 1600.0;

/// One copy of the clouds, by where it is in the grid of them round the
/// player.
#[derive(Component)]
pub struct Clouds(IVec2);

/// The grey sheet (false) or the billows (true) of the deck.
#[derive(Component)]
pub struct Deck(bool);

#[derive(Resource)]
pub struct CloudLook {
    mat: Handle<StandardMaterial>,
    /// The deck's sheet and billows.
    sheet: Handle<StandardMaterial>,
    billows: Handle<StandardMaterial>,
    /// How far the high clouds and the billows have drifted.
    drift: (Vec2, Vec2),
    /// The high clouds' mesh, how far they've cleared for the northern lights
    /// (0 to 1) and which of the `CLEARINGS` the mesh shows.
    mesh: Handle<Mesh>,
    pub clear: f32,
    cleared: u32,
}

/// Steps the clouds clear in, each only a few blocks off their edges.
const CLEARINGS: u32 = 24;

/// How cloudy a cell of the pattern is, 0 to 1. It repeats every `CELLS`:
/// islets and scraps, gathered in some parts of the sky and few in others.
pub fn cover(i: i32, j: i32) -> f32 {
    let (x, y) = (i.rem_euclid(CELLS) as f32 / CELLS as f32 * 32.0, j.rem_euclid(CELLS) as f32 / CELLS as f32 * 32.0);
    let n = 0.48 * tnoise(x, y, 13, 71) + 0.3 * tnoise(x, y, 26, 72) + 0.22 * tnoise(x, y, 48, 73);
    let gathered = tnoise(x, y, 3, 74);
    smooth(0.5, 0.74, n + 0.24 * (gathered - 0.5))
}

/// Where the cloud over a cell starts and ends, in steps; the same for sky.
/// The edges are thin and lifted, so a cloud is round underneath too. `clear`
/// (0 to 1) eats them away from the edges in.
fn steps(i: i32, j: i32, clear: f32) -> (i32, i32) {
    static COVER: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    let all = COVER.get_or_init(|| (0..CELLS * CELLS).map(|n| cover(n % CELLS, n / CELLS)).collect());
    let cover = |i: i32, j: i32| all[(j.rem_euclid(CELLS) * CELLS + i.rem_euclid(CELLS)) as usize] - 0.68 * clear;
    let c = cover(i, j);
    // crumbs with too little cloud round them go
    let round = || (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))).filter(|&(a, b)| cover(i + a, j + b) > 0.3).count();
    if c <= 0.3 || round() < 5 {
        return (0, 0);
    }
    ((c < 0.62) as i32, 2 + (c > 0.5) as i32 + (c > 0.75) as i32 + (c > 0.95) as i32)
}

/// The share of the sky that's cloud.
#[cfg(test)]
pub(crate) fn share() -> f32 {
    (0..CELLS * CELLS).filter(|n| steps(n % CELLS, n / CELLS, 0.0).1 > 0).count() as f32 / (CELLS * CELLS) as f32
}

/// The deepest a cloud's shade goes, as its corners' colors have it.
const DARKEST: f32 = 0.72;

/// The clouds' inner light by their shade: a corner's color dims only the
/// sun on it, so the light within goes by this picture, or an underside
/// would be one flat tone.
fn shading() -> Image {
    let data = (0..8).flat_map(|i| {
        let g = (255.0 * (0.42 + 0.58 * (i as f32 / 7.0).powf(1.3))) as u8;
        [g, g, g.saturating_add(8), 255]
    });
    let mut i = Image::new(Extent3d { width: 8, height: 1, depth_or_array_layers: 1 }, TextureDimension::D2, data.collect(), TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    i.sampler = ImageSampler::linear();
    i
}

/// One copy of the clouds: their undersides and sides (nobody is ever over
/// one), each row of cells alike in one long quad.
pub(crate) fn mesh(clear: f32) -> Mesh {
    let all: Vec<(i32, i32)> = (0..CELLS * CELLS).map(|n| steps(n % CELLS, n / CELLS, clear)).collect();
    let at = |i: i32, j: i32| all[(j.rem_euclid(CELLS) * CELLS + i.rem_euclid(CELLS)) as usize];
    let (mut pos, mut nor, mut col, mut uv, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    // the underside takes a soft blue, deeper toward the middle of a big
    // cloud, and the sides fade down to it
    let shade = |h: i32| Vec3::new(0.82, 0.87, 0.96).lerp(Vec3::ONE, smooth(0.0, 3.0, h as f32));
    let thick = |i: i32, j: i32| {
        let all = (-2..=2).flat_map(|a| (-2..=2).map(move |b| (a, b))).filter(|&(a, b)| at(i + a, j + b).1 > 0).count();
        (smooth(0.45, 1.0, all as f32 / 25.0) * 4.0).round() as i32
    };
    let mut quad = |p: [Vec3; 4], n: Vec3, c: [Vec3; 4]| {
        let k = pos.len() as u32;
        for (p, c) in p.into_iter().zip(c) {
            pos.push(p.to_array());
            nor.push(n.to_array());
            col.push([c.x, c.y, c.z, 1.0]);
            uv.push([((c.y - DARKEST) / (1.0 - DARKEST)).clamp(0.0, 1.0) * 0.875 + 0.0625, 0.5]);
        }
        idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
    };
    // runs of cells along a row that `what` says the same of
    let runs = |what: &dyn Fn(i32) -> Option<(i32, i32)>| {
        let mut out: Vec<(i32, i32, (i32, i32))> = vec![];
        for i in 0..CELLS {
            let Some(w) = what(i) else { continue };
            match out.last_mut() {
                Some(l) if l.1 == i && l.2 == w => l.1 += 1,
                _ => out.push((i, i + 1, w)),
            }
        }
        out
    };
    // the wall between a cell and the one beside it: what sticks out below
    // the other, and above
    let walls = |a: (i32, i32), b: (i32, i32)| -> [Option<(i32, i32)>; 2] {
        if a.1 == 0 {
            [None, None]
        } else if b.1 == 0 {
            [Some(a), None]
        } else {
            [(a.0 < b.0).then_some((a.0, b.0)), (a.1 > b.1).then_some((b.1, a.1))]
        }
    };
    for j in 0..CELLS {
        let at_row = |row: f32| row * CELL;
        for (a, b, (lo, deep)) in runs(&|i| Some(at(i, j)).filter(|s| s.1 > 0).map(|s| (s.0, thick(i, j)))) {
            let (x0, x1, z0, z1, y) = (at_row(a as f32), at_row(b as f32), at_row(j as f32), at_row(j as f32 + 1.0), lo as f32 * STEP);
            quad([Vec3::new(x0, y, z0), Vec3::new(x1, y, z0), Vec3::new(x1, y, z1), Vec3::new(x0, y, z1)], Vec3::NEG_Y, [shade(lo) * Vec3::new(1.06, 1.05, 1.03).lerp(Vec3::new(0.84, 0.87, 0.92), deep as f32 / 4.0); 4]);
        }
        for part in 0..2 {
            for d in [-1, 1] {
                // facing north and south, along the row; then west and east,
                // down the column of the same number
                let edge = at_row(j as f32 + (d > 0) as i32 as f32);
                for (a, b, (lo, hi)) in runs(&|i| walls(at(i, j), at(i, j + d))[part]) {
                    let (a, b) = if d > 0 { (a, b) } else { (b, a) };
                    let (y0, y1) = (lo as f32 * STEP, hi as f32 * STEP);
                    let p = |i: i32, y: f32| Vec3::new(at_row(i as f32), y, edge);
                    quad([p(a, y0), p(b, y0), p(b, y1), p(a, y1)], Vec3::Z * d as f32, [shade(lo), shade(lo), shade(hi), shade(hi)]);
                }
                for (a, b, (lo, hi)) in runs(&|i| walls(at(j, i), at(j + d, i))[part]) {
                    let (a, b) = if d > 0 { (b, a) } else { (a, b) };
                    let (y0, y1) = (lo as f32 * STEP, hi as f32 * STEP);
                    let p = |i: i32, y: f32| Vec3::new(edge, y, at_row(i as f32));
                    quad([p(a, y0), p(b, y0), p(b, y1), p(a, y1)], Vec3::X * d as f32, [shade(lo), shade(lo), shade(hi), shade(hi)]);
                }
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// How thick the heavy billows of a cloudy day are at a point, 0 to 1:
/// bigger masses than `cover`, mostly joined up, with gaps between.
pub fn heavy(u: f32, v: f32) -> f32 {
    let (x, y) = (u * 32.0, v * 32.0);
    let (wx, wy) = (x + (tnoise(x, y, 4, 91) - 0.5) * 4.0, y + (tnoise(x, y, 4, 92) - 0.5) * 4.0);
    let n = 0.5 * tnoise(wx, wy, 4, 93) + 0.28 * tnoise(wx, wy, 8, 94) + 0.14 * tnoise(x, y, 16, 95) + 0.08 * tnoise(x, y, 32, 96);
    smooth(0.36, 0.6, n)
}

/// The billows' texture: darker where they're thickest, as rain clouds are
/// underneath.
fn heavy_texture() -> Image {
    painted(|u, v| {
        let c = heavy(u, v);
        (1.0 - 0.42 * smooth(0.3, 1.0, c), c.powf(0.7))
    })
}

/// A tiling cloud texture from (shade, cover) at each point.
fn painted(at: impl Fn(f32, f32) -> (f32, f32)) -> Image {
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for j in 0..SIZE {
        for i in 0..SIZE {
            let (shade, a) = at(i as f32 / SIZE as f32, j as f32 / SIZE as f32);
            let g = (shade * 255.0) as u8;
            data.extend_from_slice(&[g, g, (g as f32 * 1.02).min(255.0) as u8, (a.clamp(0.0, 1.0) * 255.0) as u8]);
        }
    }
    let mut image = Image::new(
        Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.label = Some("cloud");
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// A disc `radius` across in `rings`, its texture `tile` blocks a copy,
/// fading out from `fade` of the way to its rim.
fn disc_of(outer: f32, rings: u32, tile: f32, fade: f32) -> Mesh {
    let segs = 48u32;
    let mut pos = vec![[0.0, 0.0, 0.0]];
    let mut uv = vec![[0.0, 0.0]];
    let mut col = vec![[1.0, 1.0, 1.0, 1.0]];
    for r in 1..=rings {
        let t = r as f32 / rings as f32;
        let radius = outer * t * t.sqrt();
        // full overhead, gone at the rim, so the edge never shows
        let a = 1.0 - smooth(fade, 1.0, radius / outer);
        for s in 0..segs {
            let ang = s as f32 / segs as f32 * std::f32::consts::TAU;
            let (x, z) = (radius * ang.cos(), radius * ang.sin());
            pos.push([x, 0.0, z]);
            uv.push([x / tile, z / tile]);
            col.push([1.0, 1.0, 1.0, a]);
        }
    }
    let mut idx = Vec::new();
    for s in 0..segs {
        idx.extend_from_slice(&[0, 1 + (s + 1) % segs, 1 + s]);
    }
    for r in 0..rings - 1 {
        let (a, b) = (1 + r * segs, 1 + (r + 1) * segs);
        for s in 0..segs {
            let s1 = (s + 1) % segs;
            idx.extend_from_slice(&[a + s, a + s1, b + s, a + s1, b + s1, b + s]);
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, -1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
    if std::env::var("POTLUCK_OFF").unwrap_or_default().split(',').any(|o| o.trim() == "clouds") {
        return;
    }
    let mat = mats.add(StandardMaterial {
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        emissive_exposure_weight: 0.0,
        emissive_texture: Some(images.add(shading())),
        // never lit by the ray tracer, which doesn't know them
        opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
        ..default()
    });
    let one = meshes.add(mesh(0.0));
    for i in -2..=2 {
        for j in -2..=2 {
            commands.spawn((Mesh3d(one.clone()), MeshMaterial3d(mat.clone()), Transform::default(), Clouds(IVec2::new(i, j)), NotShadowCaster, NotShadowReceiver, NotRaytraced));
        }
    }
    // the deck: fogged like the land, so out toward the horizon it turns
    // into the fog the far hills fade into
    let deck = |texture: Option<Handle<Image>>| StandardMaterial {
        base_color_texture: texture,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    };
    let sheet = mats.add(deck(None));
    let billows = mats.add(deck(Some(images.add(heavy_texture()))));
    let deck_mesh = meshes.add(disc_of(DECK_RADIUS, 24, BILLOWS_TILE, 0.55));
    for (top, m, h) in [(false, &sheet, SHEET_HEIGHT), (true, &billows, BILLOWS_HEIGHT)] {
        commands.spawn((
            Mesh3d(deck_mesh.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_xyz(0.0, h, 0.0),
            Visibility::Hidden,
            Deck(top),
            bevy::camera::visibility::NoFrustumCulling,
            NotShadowCaster,
            NotRaytraced,
        ));
    }
    commands.insert_resource(CloudLook { mat, sheet, billows, drift: (Vec2::ZERO, Vec2::ZERO), mesh: one, clear: 0.0, cleared: 0 });
}

/// How much of the deck shows under this weather: the grey sheet, then the
/// billows. The billows come first, with gaps of sky between them; the
/// sheet fills those in as it clouds right over, or as fog comes down.
pub(crate) fn deck(gloom: &Gloom) -> (f32, f32) {
    let sheet = smooth(0.45, 0.95, gloom.cover);
    let billows = smooth(0.1, 0.6, gloom.cover) * (1.0 - 0.6 * smooth(0.2, 0.8, gloom.fog));
    (sheet, billows)
}

/// The clouds' own color under the sun, and the light thrown about inside
/// them, which keeps their shade bright (no less than the sky behind them):
/// blue by day, rose as the sun goes down, and next to nothing at night.
pub fn tint(day: f32, low: f32) -> (Vec3, Vec3) {
    // whiter than white by day, to stand out from the sky
    let lit = Vec3::new(1.0, 0.96, 0.93) * (0.9 + 1.3 * day);
    let within = Vec3::new(0.72, 0.76, 1.0).lerp(Vec3::new(0.78, 0.47, 0.58), 0.8 * low * day) * (0.004 + day * (1.0 - 0.6 * low)) * 1.65;
    (lit, within)
}

/// Keeps the clouds over the player and drifting.
pub fn drift(
    time: Res<Time>,
    clock: Res<Clock>,
    me: Res<Me>,
    look: Option<ResMut<CloudLook>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut clouds: Query<(&Clouds, &mut Transform, &mut Visibility), Without<Deck>>,
    mut decks: Query<(&Deck, &mut Transform, &mut Visibility), Without<Clouds>>,
    weather: Res<Weather>,
    settings: Res<crate::settings::Settings>,
) {
    let Some(mut look) = look else { return };
    let gloom = Gloom::of(&weather, settings.reduce_flashing);
    let (sheet, billows) = deck(&gloom);
    let shown = [sheet, billows];
    for (d, mut t, mut v) in &mut decks {
        t.translation = Vec3::new(me.pos.x, if d.0 { BILLOWS_HEIGHT } else { SHEET_HEIGHT }, me.pos.z);
        v.set_if_neq(if shown[d.0 as usize] > 0.003 { Visibility::Inherited } else { Visibility::Hidden });
    }
    let (_, day, low) = super::sun_now(&clock);
    // the northern lights get a clear sky
    let cleared = (look.clear * CLEARINGS as f32).round() as u32;
    if cleared != look.cleared {
        look.cleared = cleared;
        let _ = meshes.insert(&look.mesh, mesh(cleared as f32 / CLEARINGS as f32));
    }
    // the weather's wind blows the clouds along faster, with the high
    // ones going their own way a little
    let wind = WIND + weather.wind * 1.5;
    let drift = look_drift(&mut look, time.delta_secs(), wind);
    // the high clouds go once the deck has closed under them, or fog has
    // taken the sky
    let seen = sheet < 0.97 && gloom.fog < 0.6;
    let home = ((Vec2::new(me.pos.x, me.pos.z) - drift.0) / TILE).floor();
    for (c, mut t, mut v) in &mut clouds {
        let at = (home + c.0.as_vec2()) * TILE + drift.0;
        t.translation = Vec3::new(at.x, HEIGHT, at.y);
        v.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
    }
    if let Some(mut m) = mats.get_mut(&look.mat) {
        let flat = super::Tier::drawn(&settings.lighting) == super::Tier::Low;
        let (lit, within) = tint(day, low);
        // (Low draws straight to the screen, with no exposure to lift them)
        let (lit, within) = if flat { (lit * (0.4 + 0.6 * day), within * 0.62) } else { (lit, within) };
        let grey = linear(gloom.grey(day, low));
        m.base_color = Color::linear_rgb(lit.x, lit.y, lit.z);
        // at night a little moonlit blue, and the green of the northern lights
        let within = within + (Vec3::new(0.0016, 0.0024, 0.0055) + Vec3::new(0.002, 0.014, 0.01) * look.clear) * (1.0 - day);
        let c = within.lerp(grey, gloom.cover);
        m.emissive = LinearRgba::rgb(c.x, c.y, c.z);
        // Low's fog ends a few hundred blocks off, long before the clouds do
        m.fog_enabled = !flat || gloom.fog > 0.3;
    }
    // overhead the deck is brighter than its grey out toward the horizon,
    // as an overcast sky is
    let grey = linear(gloom.grey(day, low));
    if let Some(mut m) = mats.get_mut(&look.sheet) {
        let c = grey * 1.5;
        m.base_color = Color::linear_rgba(c.x, c.y, c.z, sheet);
    }
    if let Some(mut m) = mats.get_mut(&look.billows) {
        let off = (Vec2::new(me.pos.x, me.pos.z) - drift.1) / BILLOWS_TILE;
        m.uv_transform = Affine2::from_translation(off);
        let c = grey * 1.45;
        m.base_color = Color::linear_rgba(c.x, c.y, c.z, billows);
    }
}

/// How far the high clouds and the billows have drifted, blocks along x and
/// z: added up a frame at a time, so a change of wind never jumps them.
fn look_drift(look: &mut CloudLook, dt: f32, wind: Vec2) -> (Vec2, Vec2) {
    look.drift.0 += wind * dt;
    look.drift.1 += (wind * 1.4 + Vec2::new(0.4, -0.3)) * dt;
    // kept small, a whole number of tiles at a time, so they stay exact
    for (d, tile) in [(&mut look.drift.0, TILE), (&mut look.drift.1, BILLOWS_TILE)] {
        *d = (*d / tile).fract() * tile;
    }
    look.drift
}

fn linear(s: Vec3) -> Vec3 {
    Color::srgb(s.x, s.y, s.z).to_linear().to_vec3()
}
