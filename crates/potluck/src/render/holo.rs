//! Holograms creations put in the world, drawn: gates (a glowing opening in
//! a rift, glyph or voxel style, with a frame, a floor glow, motes and
//! turning rings or orbiting cubes) and titles that turn to face whoever
//! looks. The data is `Voxels::holos` (`holo`); the pictures are made by
//! `holo_text`, once for each distinct text. A gate's opening, glow, motes
//! and rune rings are flat quads drawn by `holo.wesl` (the time comes from
//! the engine, so they cost the processor nothing each frame); a title's
//! letters are `holo_title.wesl`, or a plain unlit picture for graffiti.
//! All of it stays out of the shadows and the ray traced scene, and nothing
//! moves the camera.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::{FRAC_PI_2, PI};

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;

use super::{NotRaytraced, Tier};
use crate::holo::{self, Gate, GateStyle, Rgb, Title, TitleStyle};
use crate::holo_text;
use crate::player::MainCamera;

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("5b9e2f7c-1d44-4a68-93c0-e6a1f8d27b35");
const TITLE_SHADER: Handle<Shader> = bevy::asset::uuid_handle!("c3d70a19-8e52-4b1f-a6d4-2f95b0c8e741");

/// How far off a title is drawn, and how far it goes before it's taken down
/// again (so one at the edge doesn't flicker in and out).
const TITLE_NEAR: f32 = 120.0;
const TITLE_FAR: f32 = 140.0;
/// The same for gates.
const GATE_NEAR: f32 = 300.0;
const GATE_FAR: f32 = 340.0;
/// How many pictures are kept before they're made again as needed.
const MOST_IMAGES: usize = 256;
/// How bright the light of a gate is, before the frame's bloom.
const GAIN: f32 = 1.0;
/// How much an opening darkens what's behind it, so it reads by day.
const DARKEN: f32 = 0.4;

// ---------------------------------------------------------------------------
// Materials.

/// What `holo.wesl` is told. `c1.w` says which picture it draws.
#[derive(Clone, Copy, Default, ShaderType, Debug, PartialEq)]
pub struct HoloUniform {
    pub c1: Vec4,
    pub c2: Vec4,
    pub size: Vec4,
    pub extra: Vec4,
}

const OPENING: [f32; 3] = [0.0, 1.0, 2.0];
const FLOOR: f32 = 3.0;
const MOTES: f32 = 4.0;
const RING: f32 = 5.0;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct HoloMaterial {
    #[uniform(0)]
    pub u: HoloUniform,
}

impl Material for HoloMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Clone, Copy, Default, ShaderType, Debug, PartialEq)]
pub struct TitleUniform {
    pub tint: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct TitleMaterial {
    #[uniform(0)]
    pub u: TitleUniform,
    #[texture(1)]
    #[sampler(2)]
    pub image: Handle<Image>,
}

impl Material for TitleMaterial {
    fn fragment_shader() -> ShaderRef {
        TITLE_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Their shaders, materials and drawing, for the game (not the server).
pub fn add(app: &mut App) {
    bevy::asset::load_internal_asset!(app, SHADER, "holo.wesl", Shader::from_wesl);
    bevy::asset::load_internal_asset!(app, TITLE_SHADER, "holo_title.wesl", Shader::from_wesl);
    app.add_plugins((MaterialPlugin::<HoloMaterial>::default(), MaterialPlugin::<TitleMaterial>::default()))
        .init_resource::<Live>()
        .add_systems(Update, (demo, show, orbit).chain().after(crate::Sim));
}

// ---------------------------------------------------------------------------
// Placement and keys: the numbers, with no graphics in them.

/// The turn about the vertical that puts a quad's front (+z) on the way a
/// gate faces (north -z, east +x, south +z, west -x).
pub fn gate_yaw(facing: u8) -> f32 {
    match facing % 4 {
        0 => PI,
        1 => FRAC_PI_2,
        2 => 0.0,
        _ => -FRAC_PI_2,
    }
}

/// The turn about the vertical that has a quad's front (+z) look from `at`
/// toward `eye`.
pub fn yaw_to(at: Vec3, eye: Vec3) -> f32 {
    let d = eye - at;
    if d.x.abs() + d.z.abs() < 1e-4 { 0.0 } else { d.x.atan2(d.z) }
}

/// How a title is laid out for a viewer `dist` blocks off, in blocks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TitleLayout {
    /// The main picture's width and height.
    pub w: f32,
    pub h: f32,
    /// How far its bottom edge is lifted so it clears the ground as it
    /// shrinks.
    pub lift: f32,
    /// The graffiti plaque's width and height, and how far above the slab
    /// picture's bottom edge its top is (tucked under the stone).
    pub plaque: Option<(f32, f32, f32)>,
}

pub fn title_layout(t: &Title, dist: f32) -> TitleLayout {
    let scale = holo::scale_at(dist);
    let w = t.width * scale;
    let h = w * holo_text::aspect(t.style);
    let lift = 0.25 * (1.0 - scale.min(1.0));
    let plaque = (t.style == TitleStyle::Graffiti && !t.line2.is_empty()).then(|| {
        let pw = w * holo_text::PLAQUE_WIDTH;
        let ph = pw * holo_text::plaque_aspect();
        (pw, ph, h * holo_text::SLAB_FOOT + 0.005 * w)
    });
    TitleLayout { w, h, lift, plaque }
}

/// Which picture something needs. Graffiti's slab is made from the name
/// alone and its plaque from the second line alone, so changing the second
/// line makes only the plaque again; holograms hold both lines and a tint.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ImageKey {
    Hologram { style: TitleStyle, text: String, line2: String, tint: Rgb },
    Slab { text: String },
    Plaque { line2: String },
}

/// The keys of a title's main picture and its plaque (graffiti with a second
/// line).
pub fn image_keys(t: &Title) -> (ImageKey, Option<ImageKey>) {
    if t.style == TitleStyle::Graffiti {
        (ImageKey::Slab { text: t.text.clone() }, (!t.line2.is_empty()).then(|| ImageKey::Plaque { line2: t.line2.clone() }))
    } else {
        (ImageKey::Hologram { style: t.style, text: t.text.clone(), line2: t.line2.clone(), tint: t.color }, None)
    }
}

fn make_image(key: &ImageKey) -> Image {
    let pic = match key {
        ImageKey::Hologram { style, text, line2, tint } => holo_text::title_image(*style, text, line2, *tint),
        ImageKey::Slab { text } => holo_text::title_image(TitleStyle::Graffiti, text, "", [0; 3]),
        ImageKey::Plaque { line2 } => holo_text::plaque_image(line2),
    };
    let mut image = Image::new(Extent3d { width: pic.w, height: pic.h, depth_or_array_layers: 1 }, TextureDimension::D2, pic.rgba, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::nearest();
    image
}

/// What's drawn that the world no longer wants or wants changed: the keys
/// in `have` that are gone from `want` or differ from it (they're taken
/// down, and put up again from `want` if they're still there).
pub fn stale<T: PartialEq>(want: &BTreeMap<String, T>, have: &HashMap<String, T>) -> Vec<String> {
    have.iter().filter(|(k, v)| want.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect()
}

/// A colour as linear light.
fn lin(c: Rgb) -> Vec3 {
    let l = Color::srgb_u8(c[0], c[1], c[2]).to_linear();
    Vec3::new(l.red, l.green, l.blue)
}

/// A small number from a key, so a gate keeps its look.
fn seed_of(key: &str) -> f32 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    key.hash(&mut h);
    (h.finish() % 1000) as f32 / 10.0
}

fn hash01(i: i32, j: i32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

// ---------------------------------------------------------------------------
// Meshes for frames.

/// Triangles with flat colour, normals and a little variety, for the stone
/// and trim round a gate.
#[derive(Default, Clone)]
pub struct Buf {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Buf {
    pub fn vertices(&self) -> usize {
        self.pos.len()
    }

    pub fn triangles(&self) -> usize {
        self.idx.len() / 3
    }

    /// The box all its points are in.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in &self.pos {
            lo = lo.min(Vec3::from(*p));
            hi = hi.max(Vec3::from(*p));
        }
        (lo, hi)
    }

    /// A face of four corners, counter clockwise seen from `n`.
    fn face(&mut self, c: [Vec3; 4], n: Vec3, col: [f32; 4]) {
        let k = self.pos.len() as u32;
        for (p, uv) in c.iter().zip([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]) {
            self.pos.push(p.to_array());
            self.nrm.push(n.to_array());
            self.uv.push(uv);
            self.col.push(col);
        }
        self.idx.extend_from_slice(&[k, k + 1, k + 2, k, k + 2, k + 3]);
    }

    pub fn cuboid(&mut self, centre: Vec3, size: Vec3, col: [f32; 4]) {
        let h = size / 2.0;
        // normal, then the two sides it's drawn between (u x v = normal)
        for (n, u, v) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::Y, Vec3::X),
        ] {
            let (nc, uc, vc) = (n * h, u * h, v * h);
            self.face([centre + nc - uc - vc, centre + nc + uc - vc, centre + nc + uc + vc, centre + nc - uc + vc], n, col);
        }
    }

    /// A half ring (the arch) from angle 0 (the +x side) round to PI,
    /// between two radii and two depths (z), in `segs` straight pieces.
    pub fn arch(&mut self, centre: Vec2, r_in: f32, r_out: f32, z0: f32, z1: f32, segs: usize, col: impl Fn(usize) -> [f32; 4]) {
        for i in 0..segs {
            let (a0, a1) = (PI * i as f32 / segs as f32, PI * (i + 1) as f32 / segs as f32);
            let at = |r: f32, a: f32, z: f32| Vec3::new(centre.x + r * a.cos(), centre.y + r * a.sin(), z);
            let mid = (a0 + a1) / 2.0;
            let radial = Vec3::new(mid.cos(), mid.sin(), 0.0);
            let c = col(i);
            self.face([at(r_in, a0, z1), at(r_out, a0, z1), at(r_out, a1, z1), at(r_in, a1, z1)], Vec3::Z, c);
            self.face([at(r_in, a1, z0), at(r_out, a1, z0), at(r_out, a0, z0), at(r_in, a0, z0)], Vec3::NEG_Z, c);
            self.face([at(r_out, a0, z0), at(r_out, a1, z0), at(r_out, a1, z1), at(r_out, a0, z1)], radial, c);
            self.face([at(r_in, a0, z1), at(r_in, a1, z1), at(r_in, a1, z0), at(r_in, a0, z0)], -radial, c);
        }
    }

    pub fn into_mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

fn grey(base: f32, jitter: f32, k: f32, warm: [f32; 3]) -> [f32; 4] {
    let g = base + jitter * (k - 0.5);
    [g * warm[0], g * warm[1], g * warm[2], 1.0]
}

const GLYPH_STONE: [f32; 3] = [1.1, 1.0, 0.86];
const VOXEL_STONE: [f32; 3] = [1.08, 0.98, 0.86];
const RIFT_STONE: [f32; 3] = [0.9, 0.85, 1.1];

/// Where a glyph arch's circle is centred, up from the bottom of the
/// opening: its round top sits on straight sides.
pub fn arch_centre(w: f32, h: f32) -> f32 {
    (h - w / 2.0).max(0.0)
}

/// The stone arch round a glyph gate's opening (x across from the middle, y
/// up from the bottom, z toward the front): straight posts, a half ring on
/// top with a keystone, and a footing each side.
pub fn glyph_frame(w: f32, h: f32) -> Buf {
    let mut b = Buf::default();
    let (r_in, r_out) = (w / 2.0, w / 2.0 + 0.55);
    let cy = arch_centre(w, h);
    let d = 0.28;
    for s in [-1.0f32, 1.0] {
        let x = s * (r_in + r_out) / 2.0;
        b.cuboid(Vec3::new(x, cy / 2.0, 0.0), Vec3::new(r_out - r_in, cy, d * 2.0), grey(0.30, 0.08, hash01(s as i32, 1), GLYPH_STONE));
        b.cuboid(Vec3::new(s * (r_out - 0.2), 0.2, 0.0), Vec3::new(0.95, 0.4, d * 2.0 + 0.3), grey(0.27, 0.05, hash01(s as i32, 2), GLYPH_STONE));
    }
    b.arch(Vec2::new(0.0, cy), r_in, r_out, -d, d, 14, |i| grey(0.30, 0.10, hash01(i as i32, 3), GLYPH_STONE));
    b.cuboid(Vec3::new(0.0, cy + (r_in + r_out) / 2.0, 0.0), Vec3::new(0.8, 0.95, d * 2.0 + 0.2), grey(0.36, 0.04, 0.5, GLYPH_STONE));
    b
}

/// A thin strip of light, flat to the front, along the inside of the arch
/// and posts.
pub fn glyph_trim(w: f32, h: f32) -> Buf {
    let mut b = Buf::default();
    let r_in = w / 2.0;
    let cy = arch_centre(w, h);
    let white = [1.0; 4];
    b.arch(Vec2::new(0.0, cy), r_in - 0.02, r_in + 0.13, 0.0, 0.29, 14, |_| white);
    for s in [-1.0f32, 1.0] {
        b.cuboid(Vec3::new(s * (r_in + 0.055), cy / 2.0, 0.0), Vec3::new(0.15, cy, 0.58), white);
    }
    b
}

/// A dark frame of posts and a lintel for a rift, and its inner trim of
/// glowing runes.
pub fn rift_frame(w: f32, h: f32) -> (Buf, Buf) {
    let (mut stone, mut trim) = (Buf::default(), Buf::default());
    let t = 0.4;
    for s in [-1.0f32, 1.0] {
        stone.cuboid(Vec3::new(s * (w / 2.0 + t / 2.0), h / 2.0 + t / 2.0, 0.0), Vec3::new(t, h + t, 0.5), grey(0.12, 0.04, hash01(s as i32, 5), RIFT_STONE));
    }
    stone.cuboid(Vec3::new(0.0, h + t / 2.0, 0.0), Vec3::new(w + t * 2.0, t, 0.5), grey(0.12, 0.04, 0.4, RIFT_STONE));
    let white = [1.0; 4];
    let g = 0.1;
    for s in [-1.0f32, 1.0] {
        trim.cuboid(Vec3::new(s * (w / 2.0 + g / 2.0), h / 2.0, 0.0), Vec3::new(g, h, 0.56), white);
    }
    trim.cuboid(Vec3::new(0.0, h - g / 2.0 + g, 0.0), Vec3::new(w + g * 2.0, g, 0.56), white);
    // runes: little blocks standing out of the posts and the lintel
    let n = (h * 1.5) as i32;
    for i in 0..n {
        let y = 0.4 + (h - 0.6) * (i as f32 + 0.5) / n as f32;
        for s in [-1.0f32, 1.0] {
            if hash01(i, s as i32 + 9) < 0.7 {
                trim.cuboid(Vec3::new(s * (w / 2.0 + t / 2.0 + 0.02), y, 0.27), Vec3::new(0.14, 0.12 + 0.16 * hash01(i, s as i32 + 4), 0.06), white);
            }
        }
    }
    for i in 0..((w * 1.5) as i32) {
        if hash01(i, 77) < 0.7 {
            let x = -w / 2.0 + 0.4 + (w - 0.8) * (i as f32 + 0.5) / (w * 1.5);
            trim.cuboid(Vec3::new(x, h + t / 2.0, 0.27), Vec3::new(0.12 + 0.16 * hash01(i, 6), 0.14, 0.06), white);
        }
    }
    (stone, trim)
}

/// The blocks a voxel gate's crumbled frame is made of: centres (x from the
/// middle, y up from the bottom of the opening, z 0) of whole blocks
/// standing round the opening, some missing, with steps at the top corners.
pub fn voxel_cells(w: u8, h: u8) -> Vec<Vec3> {
    let (wf, hh) = (w as f32, h as i32);
    let x0 = -(wf / 2.0 + 0.5);
    let mut cells = Vec::new();
    // the posts, down to the ground (the bottom blocks never go)
    for j in 0..hh {
        for s in [0.0f32, wf + 1.0] {
            if j == 0 || hash01(j, s as i32) > 0.16 {
                cells.push(Vec3::new(x0 + s, j as f32 + 0.5, 0.0));
            }
        }
    }
    // the lintel, a block wider each side, with steps up at its ends
    for k in 0..(w as i32 + 2) {
        let top = k == 0 || k == w as i32 + 1;
        if top || hash01(k, 31) > 0.18 {
            cells.push(Vec3::new(x0 + k as f32, hh as f32 + 0.5, 0.0));
        }
        let step = k <= 1 || k >= w as i32;
        if step && hash01(k, 41) > 0.2 {
            cells.push(Vec3::new(x0 + k as f32, hh as f32 + 1.5, 0.0));
        }
    }
    cells.push(Vec3::new(x0, hh as f32 + 2.5, 0.0));
    cells.push(Vec3::new(x0 + wf + 1.0, hh as f32 + 2.5, 0.0));
    cells
}

pub fn voxel_frame(w: u8, h: u8) -> Buf {
    let mut b = Buf::default();
    for c in voxel_cells(w, h) {
        let k = hash01((c.x * 4.0) as i32, (c.y * 4.0) as i32);
        b.cuboid(c, Vec3::splat(0.97), grey(0.34, 0.14, k, VOXEL_STONE));
    }
    b
}

/// A flat square standing with its bottom edge on the origin, 1 across and
/// 1 high, facing +z; `up` has the picture's v from the bottom (gates) and
/// otherwise from the top (title pictures).
fn unit_quad(up: bool) -> Mesh {
    let v = |t: f32| if up { t } else { 1.0 - t };
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-0.5, 0.0, 0.0], [0.5, 0.0, 0.0], [0.5, 1.0, 0.0], [-0.5, 1.0, 0.0]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, v(0.0)], [1.0, v(0.0)], [1.0, v(1.0)], [0.0, v(1.0)]])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

// ---------------------------------------------------------------------------
// What's in the world.

/// Marks everything drawn here.
#[derive(Component)]
pub struct HoloPart;

/// A small glowing cube circling a voxel gate's opening.
#[derive(Component)]
pub struct Orbiter {
    at: Vec3,
    rot: Quat,
    middle: f32,
    rx: f32,
    ry: f32,
    phase: f32,
    rate: f32,
}

struct LiveGate {
    gate: Gate,
    parts: Vec<Entity>,
}

struct LiveTitle {
    title: Title,
    main: Entity,
    plaque: Option<Entity>,
}

struct Shared {
    up: Handle<Mesh>,
    down: Handle<Mesh>,
    cube: Handle<Mesh>,
}

/// What's drawn now, so only what changed is drawn again.
#[derive(Resource, Default)]
pub struct Live {
    world: u64,
    rev: u64,
    tier: Option<Tier>,
    calm: Option<bool>,
    gates: HashMap<String, LiveGate>,
    titles: HashMap<String, LiveTitle>,
    images: HashMap<ImageKey, Handle<Image>>,
    shared: Option<Shared>,
}

impl Live {
    fn clear(&mut self, commands: &mut Commands) {
        for (_, g) in self.gates.drain() {
            for e in g.parts {
                commands.entity(e).despawn();
            }
        }
        for (_, t) in self.titles.drain() {
            commands.entity(t.main).despawn();
            if let Some(p) = t.plaque {
                commands.entity(p).despawn();
            }
        }
        self.rev = 0;
    }

    fn image(&mut self, images: &mut Assets<Image>, key: &ImageKey) -> Handle<Image> {
        if let Some(h) = self.images.get(key) {
            return h.clone();
        }
        if self.images.len() >= MOST_IMAGES {
            self.images.clear();
        }
        let h = images.add(make_image(key));
        self.images.insert(key.clone(), h.clone());
        h
    }
}

/// Everything spawning needs, so the pieces needn't each be passed.
struct Make<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    hmats: &'a mut Assets<HoloMaterial>,
    smats: &'a mut Assets<StandardMaterial>,
    tmats: &'a mut Assets<TitleMaterial>,
    layered: bool,
    low: bool,
    calm: bool,
}

impl Make<'_, '_, '_> {
    fn put<M: Material>(&mut self, mesh: Handle<Mesh>, mat: Handle<M>, tf: Transform) -> Entity {
        let mut e = self.commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), tf, HoloPart, NotShadowCaster, NotRaytraced));
        // over the ray traced picture, drawn by the overlay camera as rain is
        if self.layered {
            e.insert(bevy::camera::visibility::RenderLayers::layer(super::fall::LAYER));
        }
        e.id()
    }

    fn holo(&mut self, mode: f32, g: &Gate, size: Vec2, seed: f32, extra: Vec4, swap: bool) -> Handle<HoloMaterial> {
        let (a, b) = if swap { (g.c2, g.c1) } else { (g.c1, g.c2) };
        self.hmats.add(HoloMaterial {
            u: HoloUniform {
                c1: lin(a).extend(mode),
                c2: lin(b).extend(if self.calm { 1.0 } else { 0.0 }),
                size: Vec4::new(size.x, size.y, if self.low { 1.0 } else { 0.0 }, seed),
                extra: Vec4::new(extra.x, extra.y, GAIN, if mode < 3.0 { DARKEN } else { 0.0 }),
            },
        })
    }

    fn glow(&mut self, c: Rgb, k: f32) -> Handle<StandardMaterial> {
        let c = lin(c) * k;
        self.smats.add(StandardMaterial { base_color: Color::linear_rgb(c.x, c.y, c.z), unlit: true, double_sided: true, cull_mode: None, ..default() })
    }

    fn stone(&mut self) -> Handle<StandardMaterial> {
        self.smats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.95, reflectance: 0.1, double_sided: true, cull_mode: None, ..default() })
    }
}

fn spawn_gate(m: &mut Make, sh: &Shared, key: &str, g: &Gate) -> Vec<Entity> {
    let mut parts = Vec::new();
    let at = Vec3::from(g.at);
    let rot = Quat::from_rotation_y(g.yaw.unwrap_or_else(|| gate_yaw(g.facing)));
    let (w, h) = (g.w as f32, g.h as f32);
    let seed = seed_of(key);
    let place = |off: Vec3, scale: Vec3| Transform { translation: at + rot * off, rotation: rot, scale };
    let style_mode = match g.style {
        GateStyle::Rift => OPENING[0],
        GateStyle::Glyph => OPENING[1],
        GateStyle::Voxel => OPENING[2],
    };
    // the opening
    let mat = m.holo(style_mode, g, Vec2::new(w, h), seed, Vec4::ZERO, false);
    parts.push(m.put(sh.up.clone(), mat, place(Vec3::ZERO, Vec3::new(w, h, 1.0))));
    // the glow on the ground in front, a flat quad laid down
    let (gw, gd) = (w * 2.2 + 1.0, w * 1.5 + 1.0);
    let mat = m.holo(FLOOR, g, Vec2::new(gw, gd), seed, Vec4::ZERO, false);
    let lay = Transform { translation: at + rot * Vec3::new(0.0, 0.04, w * 0.3 + gd / 2.0), rotation: rot * Quat::from_rotation_x(-FRAC_PI_2), scale: Vec3::new(gw, gd, 1.0) };
    parts.push(m.put(sh.up.clone(), mat, lay));
    if m.low {
        if g.frame {
            parts.extend(frame_parts(m, sh, g, at, rot));
        }
        return parts;
    }
    // motes rising out of it
    let (mw, mh) = (w + 1.6, h + 1.0);
    let mat = m.holo(MOTES, g, Vec2::new(mw, mh), seed, Vec4::ZERO, false);
    parts.push(m.put(sh.up.clone(), mat, place(Vec3::new(0.0, 0.0, 0.25), Vec3::new(mw, mh, 1.0))));
    if g.frame {
        parts.extend(frame_parts(m, sh, g, at, rot));
        match g.style {
            GateStyle::Glyph => {
                // two rings of runes turning against each other, behind
                let cy = arch_centre(w, h);
                let r = w * 0.95;
                for (k, (radius, rate, swap)) in [(r, 0.18, false), (r * 0.6, -0.3, true)].into_iter().enumerate() {
                    let mat = m.holo(RING, g, Vec2::new(2.0, 2.0), seed, Vec4::new(rate, seed + k as f32 * 5.0, 0.0, 0.0), swap);
                    parts.push(m.put(sh.up.clone(), mat, place(Vec3::new(0.0, cy - radius, -0.5 - 0.02 * k as f32), Vec3::new(radius * 2.0, radius * 2.0, 1.0))));
                }
            }
            GateStyle::Voxel => {
                let (ma, mb) = (m.glow(g.c1, 2.4), m.glow(g.c2, 2.4));
                for i in 0..12 {
                    let phase = i as f32 / 12.0 * 2.0 * PI;
                    let o = Orbiter { at, rot, middle: h / 2.0 + 0.4, rx: w * 0.75 + 1.0 + 0.4 * (i % 3) as f32, ry: h * 0.6 + 0.8, phase, rate: if i % 2 == 0 { 0.55 } else { -0.4 } };
                    let e = m.put(sh.cube.clone(), if i % 2 == 0 { ma.clone() } else { mb.clone() }, Transform::from_translation(at).with_scale(Vec3::splat(0.2)));
                    m.commands.entity(e).insert(o);
                    parts.push(e);
                }
            }
            GateStyle::Rift => {}
        }
    }
    parts
}

/// The stone (and trim) round a gate's opening.
fn frame_parts(m: &mut Make, _sh: &Shared, g: &Gate, at: Vec3, rot: Quat) -> Vec<Entity> {
    let (w, h) = (g.w as f32, g.h as f32);
    let tf = Transform { translation: at, rotation: rot, scale: Vec3::ONE };
    let mut parts = Vec::new();
    let (stone, trim) = match g.style {
        GateStyle::Glyph => (glyph_frame(w, h), Some(glyph_trim(w, h))),
        GateStyle::Voxel => (voxel_frame(g.w, g.h), None),
        GateStyle::Rift => {
            let (s, t) = rift_frame(w, h);
            (s, Some(t))
        }
    };
    let mat = m.stone();
    let mesh = m.meshes.add(stone.into_mesh());
    parts.push(m.put(mesh, mat, tf));
    if let Some(t) = trim {
        let mat = m.glow(g.c1, 2.2);
        let mesh = m.meshes.add(t.into_mesh());
        parts.push(m.put(mesh, mat, tf));
    }
    parts
}

fn spawn_title(m: &mut Make, live_images: &mut Live, images: &mut Assets<Image>, sh: &Shared, t: &Title, eye: Vec3) -> LiveTitle {
    let at = Vec3::from(t.at);
    let lay = title_layout(t, eye.distance(at));
    let yaw = Quat::from_rotation_y(yaw_to(at, eye));
    let (main_key, plaque_key) = image_keys(t);
    let image = live_images.image(images, &main_key);
    let tf = Transform { translation: at + Vec3::Y * lay.lift, rotation: yaw, scale: Vec3::new(lay.w, lay.h, 1.0) };
    let main = if t.style.is_hologram() {
        let tint = lin(t.color);
        let mat = m.tmats.add(TitleMaterial { u: TitleUniform { tint: tint.extend(1.0), params: Vec4::new(if m.calm { 1.0 } else { 0.0 }, 1.5, 0.3, 0.0) }, image });
        m.put(sh.down.clone(), mat, tf)
    } else {
        let mat = picture(m.smats, image);
        m.put(sh.down.clone(), mat, tf)
    };
    let plaque = match (plaque_key, lay.plaque) {
        (Some(k), Some((pw, ph, top))) => {
            let image = live_images.image(images, &k);
            let mat = picture(m.smats, image);
            let tf = plaque_transform(at, lay, yaw, pw, ph, top);
            Some(m.put(sh.down.clone(), mat, tf))
        }
        _ => None,
    };
    LiveTitle { title: t.clone(), main, plaque }
}

fn plaque_transform(at: Vec3, lay: TitleLayout, yaw: Quat, pw: f32, ph: f32, top: f32) -> Transform {
    // a quad stands on its bottom edge; a hair in front of the slab
    Transform { translation: at + Vec3::Y * (lay.lift + top - ph) + yaw * Vec3::Z * 0.01, rotation: yaw, scale: Vec3::new(pw, ph, 1.0) }
}

/// A plain picture: unlit, cut out where it's clear, no fog.
fn picture(mats: &mut Assets<StandardMaterial>, image: Handle<Image>) -> Handle<StandardMaterial> {
    mats.add(StandardMaterial { base_color_texture: Some(image), alpha_mode: AlphaMode::Mask(0.5), unlit: true, fog_enabled: false, cull_mode: None, double_sided: true, ..default() })
}

/// Draws the world's gates and titles, taking down what's gone or changed
/// and standing up what's near; turns each title to face the eye and sizes
/// it by how far off it is.
#[allow(clippy::too_many_arguments)]
pub fn show(
    mut commands: Commands,
    voxels: Res<crate::world::Voxels>,
    info: Res<crate::ui::WorldInfo>,
    settings: Res<crate::settings::Settings>,
    cam: Query<&GlobalTransform, With<MainCamera>>,
    overlay: Query<(), With<super::fall::Overlay>>,
    mut live: ResMut<Live>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut hmats: ResMut<Assets<HoloMaterial>>,
    mut smats: ResMut<Assets<StandardMaterial>>,
    mut tmats: ResMut<Assets<TitleMaterial>>,
    mut tfs: Query<&mut Transform>,
) {
    let Ok(cam) = cam.single() else { return };
    let eye = cam.translation();
    if !info.in_world {
        if !live.gates.is_empty() || !live.titles.is_empty() {
            live.clear(&mut commands);
        }
        return;
    }
    let tier = Tier::drawn(&settings.lighting);
    let calm = settings.reduce_flashing;
    // another world, or another tier (what's drawn differs): start again
    if live.world != voxels.id || live.tier.is_some_and(|t| t != tier) {
        live.clear(&mut commands);
        live.world = voxels.id;
    }
    live.tier = Some(tier);
    if live.calm != Some(calm) {
        live.calm = Some(calm);
        for (_, m) in hmats.iter_mut() {
            m.u.c2.w = if calm { 1.0 } else { 0.0 };
        }
        for (_, m) in tmats.iter_mut() {
            m.u.params.x = if calm { 1.0 } else { 0.0 };
        }
    }
    if live.shared.is_none() {
        live.shared = Some(Shared { up: meshes.add(unit_quad(true)), down: meshes.add(unit_quad(false)), cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)) });
    }
    let sh = {
        let s = live.shared.as_ref().unwrap();
        Shared { up: s.up.clone(), down: s.down.clone(), cube: s.cube.clone() }
    };
    // what's gone or changed comes down
    if live.rev != voxels.holos_rev {
        live.rev = voxels.holos_rev;
        let have: HashMap<String, Gate> = live.gates.iter().map(|(k, v)| (k.clone(), v.gate.clone())).collect();
        for k in stale(&voxels.holos.gates, &have) {
            if let Some(g) = live.gates.remove(&k) {
                for e in g.parts {
                    commands.entity(e).despawn();
                }
            }
        }
        let have: HashMap<String, Title> = live.titles.iter().map(|(k, v)| (k.clone(), v.title.clone())).collect();
        for k in stale(&voxels.holos.titles, &have) {
            if let Some(t) = live.titles.remove(&k) {
                commands.entity(t.main).despawn();
                if let Some(p) = t.plaque {
                    commands.entity(p).despawn();
                }
            }
        }
    }
    // what's out of range goes
    let far: Vec<String> = live.gates.iter().filter(|(_, g)| Vec3::from(g.gate.at).distance(eye) > GATE_FAR).map(|(k, _)| k.clone()).collect();
    for k in far {
        if let Some(g) = live.gates.remove(&k) {
            for e in g.parts {
                commands.entity(e).despawn();
            }
        }
    }
    let far: Vec<String> = live.titles.iter().filter(|(_, t)| Vec3::from(t.title.at).distance(eye) > TITLE_FAR).map(|(k, _)| k.clone()).collect();
    for k in far {
        if let Some(t) = live.titles.remove(&k) {
            commands.entity(t.main).despawn();
            if let Some(p) = t.plaque {
                commands.entity(p).despawn();
            }
        }
    }
    let mut make = Make { commands: &mut commands, meshes: &mut meshes, hmats: &mut hmats, smats: &mut smats, tmats: &mut tmats, layered: !overlay.is_empty(), low: tier == Tier::Low, calm };
    // what's near goes up
    for (k, g) in &voxels.holos.gates {
        if !live.gates.contains_key(k) && Vec3::from(g.at).distance(eye) <= GATE_NEAR {
            let parts = spawn_gate(&mut make, &sh, k, g);
            live.gates.insert(k.clone(), LiveGate { gate: g.clone(), parts });
        }
    }
    let mut fresh = Vec::new();
    for (k, t) in &voxels.holos.titles {
        if !live.titles.contains_key(k) && Vec3::from(t.at).distance(eye) <= TITLE_NEAR {
            fresh.push((k.clone(), t.clone()));
        }
    }
    for (k, t) in fresh {
        let lt = spawn_title(&mut make, &mut live, &mut images, &sh, &t, eye);
        live.titles.insert(k, lt);
    }
    // each title turns to the eye and grows or shrinks with the distance
    for lt in live.titles.values() {
        let at = Vec3::from(lt.title.at);
        let lay = title_layout(&lt.title, eye.distance(at));
        let yaw = Quat::from_rotation_y(yaw_to(at, eye));
        if let Ok(mut tf) = tfs.get_mut(lt.main) {
            *tf = Transform { translation: at + Vec3::Y * lay.lift, rotation: yaw, scale: Vec3::new(lay.w, lay.h, 1.0) };
        }
        if let (Some(p), Some((pw, ph, top))) = (lt.plaque, lay.plaque)
            && let Ok(mut tf) = tfs.get_mut(p)
        {
            *tf = plaque_transform(at, lay, yaw, pw, ph, top);
        }
    }
}

/// Moves the little cubes round their gates.
pub fn orbit(time: Res<Time>, mut cubes: Query<(&Orbiter, &mut Transform)>) {
    let t = (time.elapsed_secs_f64() % 3600.0) as f32;
    for (o, mut tf) in &mut cubes {
        let a = o.phase + t * o.rate;
        let local = Vec3::new(a.cos() * o.rx, o.middle + a.sin() * o.ry, 0.5 * (2.0 * a + o.phase).sin());
        tf.translation = o.at + o.rot * local;
        tf.rotation = o.rot * Quat::from_euler(EulerRot::XYZ, t * 1.3 + o.phase, t * 0.9, 0.0);
    }
}

/// A set of gates and titles near the start, for looking at them in shots:
/// with POTLUCK_HOLO_DEMO=1, put in once the world is up and has none.
pub fn demo(mut voxels: ResMut<crate::world::Voxels>, info: Res<crate::ui::WorldInfo>, mut on: Local<Option<bool>>) {
    let on = *on.get_or_insert_with(|| std::env::var("POTLUCK_HOLO_DEMO").is_ok_and(|v| v == "1"));
    if !on || !info.in_world || !voxels.holos.is_empty() {
        return;
    }
    let seed = voxels.seed;
    let ground = |x: f32, z: f32, half: f32| -> f32 {
        let mut y = 0;
        for dx in [-half, 0.0, half] {
            y = y.max(crate::world::ground_height(seed, (x + dx).floor() as i32, z.floor() as i32));
        }
        y as f32 + 1.0
    };
    let mut holos = holo::Holos::default();
    let z = 274.0;
    let pairs: [(f32, GateStyle, Rgb, Rgb); 3] = [
        (180.0, GateStyle::Rift, [0x6a, 0x7c, 0xff], [0xff, 0x6e, 0xd0]),
        (192.0, GateStyle::Glyph, [0x32, 0xf0, 0xd2], [0xff, 0xe0, 0x7a]),
        (204.0, GateStyle::Voxel, [0xff, 0x92, 0x38], [0xff, 0xe8, 0x9c]),
    ];
    for (x, style, c1, c2) in pairs {
        // the voxel gate stands a little further back, clear of the trees
        let z = if style == GateStyle::Voxel { z - 6.0 } else { z };
        let y = ground(x, z, 3.0);
        holos.gates.insert(format!("demo/gate-{}", style.name()), Gate { at: [x, y, z], facing: 2, style, w: 5, h: 7, c1, c2, frame: true, yaw: None });
        let ts = match style {
            GateStyle::Rift => TitleStyle::Rift,
            GateStyle::Glyph => TitleStyle::Glyph,
            GateStyle::Voxel => TitleStyle::Voxel,
        };
        holos.titles.insert(format!("demo/over-{}", style.name()), Title { at: [x, y + 10.5, z], style: ts, text: style.name().to_uppercase(), line2: "PLAY NOW".into(), width: 9.0, color: c1 });
    }
    let z = 262.0;
    for (i, style) in TitleStyle::ALL.into_iter().enumerate() {
        let x = 160.0 + i as f32 * 16.0;
        let y = ground(x, z, 0.0) + 5.0;
        let color = [[0x6a, 0xd0, 0xff], [0x32, 0xf0, 0xd2], [0xff, 0x92, 0x38], [0xff, 0xff, 0xff]][i];
        holos.titles.insert(format!("demo/row-{}", style.name()), Title { at: [x, y, z], style, text: "CREATIVE".into(), line2: "SURVIVAL - 12 PLAYING".into(), width: 8.0, color });
    }
    voxels.set_holos(holos);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(style: TitleStyle, text: &str, line2: &str) -> Title {
        Title { at: [10.0, 5.0, 20.0], style, text: text.into(), line2: line2.into(), width: 9.0, color: [200, 100, 50] }
    }

    #[test]
    fn gates_face_the_way_they_say() {
        for (f, n) in [(0u8, [0.0, 0.0, -1.0]), (1, [1.0, 0.0, 0.0]), (2, [0.0, 0.0, 1.0]), (3, [-1.0, 0.0, 0.0])] {
            let v = Quat::from_rotation_y(gate_yaw(f)) * Vec3::Z;
            assert!((v - Vec3::from(n)).length() < 1e-5, "facing {f}: {v}");
        }
    }

    #[test]
    fn titles_turn_to_the_eye_about_the_vertical_only() {
        let at = Vec3::new(10.0, 5.0, 20.0);
        for eye in [Vec3::new(10.0, 80.0, 60.0), Vec3::new(-30.0, 1.0, 20.0), Vec3::new(50.0, 5.0, -3.0)] {
            let front = Quat::from_rotation_y(yaw_to(at, eye)) * Vec3::Z;
            let want = Vec3::new(eye.x - at.x, 0.0, eye.z - at.z).normalize();
            assert!((front - want).length() < 1e-4);
            assert_eq!(front.y, 0.0);
        }
        // right over it there's no way to turn
        assert_eq!(yaw_to(at, at + Vec3::Y * 9.0), 0.0);
    }

    #[test]
    fn titles_are_sized_by_distance_and_aspect() {
        let t = title(TitleStyle::Glyph, "A", "B");
        let far = title_layout(&t, 34.0);
        assert!((far.w - 9.0 * holo::scale_at(34.0)).abs() < 1e-4);
        assert!((far.h / far.w - holo_text::aspect(TitleStyle::Glyph)).abs() < 1e-5);
        assert_eq!(far.lift, 0.0);
        assert!(far.plaque.is_none());
        let near = title_layout(&t, 2.0);
        assert!((near.w - 0.9).abs() < 1e-4);
        assert!((near.lift - 0.225).abs() < 1e-4);
        let g = title_layout(&title(TitleStyle::Graffiti, "A", "B"), 20.0);
        let (pw, ph, top) = g.plaque.unwrap();
        assert!((pw - 9.0 * holo_text::PLAQUE_WIDTH).abs() < 1e-4);
        assert!((ph / pw - holo_text::plaque_aspect()).abs() < 1e-5);
        assert!(top > 0.0 && top < g.h * 0.25, "tucked under the stone, not hung below");
        // no second line, no plaque
        assert!(title_layout(&title(TitleStyle::Graffiti, "A", ""), 20.0).plaque.is_none());
    }

    #[test]
    fn graffiti_redraws_only_the_plaque_for_a_new_second_line() {
        let a = title(TitleStyle::Graffiti, "CREATIVE", "12 PLAYING");
        let b = title(TitleStyle::Graffiti, "CREATIVE", "13 PLAYING");
        let (ka, pa) = image_keys(&a);
        let (kb, pb) = image_keys(&b);
        assert_eq!(ka, kb);
        assert_ne!(pa, pb);
        assert!(image_keys(&title(TitleStyle::Graffiti, "X", "")).1.is_none());
        // a hologram holds both lines and the tint
        let (h1, none) = image_keys(&title(TitleStyle::Rift, "CREATIVE", "12"));
        let (h2, _) = image_keys(&title(TitleStyle::Rift, "CREATIVE", "13"));
        assert!(none.is_none());
        assert_ne!(h1, h2);
        let mut tinted = title(TitleStyle::Rift, "CREATIVE", "12");
        tinted.color = [1, 2, 3];
        assert_ne!(image_keys(&tinted).0, h1);
    }

    #[test]
    fn what_changed_or_went_comes_down() {
        let want: BTreeMap<String, i32> = [("a".to_string(), 1), ("b".to_string(), 2)].into();
        let have: HashMap<String, i32> = [("a".to_string(), 1), ("b".to_string(), 5), ("c".to_string(), 3)].into();
        let mut s = stale(&want, &have);
        s.sort();
        assert_eq!(s, ["b", "c"]);
        assert!(stale(&want, &[("a".to_string(), 1)].into()).is_empty());
    }

    #[test]
    fn arch_frames_have_sane_bounds() {
        let (w, h) = (5.0, 7.0);
        let b = glyph_frame(w, h);
        assert!(b.vertices() > 100 && b.triangles() * 3 == b.idx.len());
        let (lo, hi) = b.bounds();
        // a half block wider each side, and over the top of the round
        assert!(lo.x < -w / 2.0 - 0.5 && lo.x > -w / 2.0 - 1.2);
        assert!(hi.x > w / 2.0 + 0.5 && hi.x < w / 2.0 + 1.2);
        assert!(lo.y >= -1e-4 && hi.y > h && hi.y < h + 1.5);
        assert!(lo.z < 0.0 && hi.z > 0.0 && hi.z < 0.6);
        // normals are unit
        assert!(b.nrm.iter().all(|n| (Vec3::from(*n).length() - 1.0).abs() < 1e-3));
        let t = glyph_trim(w, h);
        assert!(t.vertices() > 0 && t.bounds().1.y <= hi.y);
        assert_eq!(arch_centre(5.0, 7.0), 4.5);
        assert_eq!(arch_centre(8.0, 3.0), 0.0);
    }

    #[test]
    fn voxel_frames_stand_round_the_opening() {
        let cells = voxel_cells(5, 7);
        assert!(cells.len() > 20);
        // none in the opening, the bottom blocks are all there, and steps rise past the lintel
        assert!(cells.iter().all(|c| !(c.x.abs() < 2.5 && c.y < 7.0)));
        assert_eq!(cells.iter().filter(|c| c.y == 0.5).count(), 2);
        assert!(cells.iter().any(|c| c.y > 8.0));
        let b = voxel_frame(5, 7);
        assert_eq!(b.vertices(), cells.len() * 24);
        let (lo, hi) = b.bounds();
        assert!(lo.x < -3.0 && hi.x > 3.0 && lo.y >= 0.0);
        // a little different every size
        assert_ne!(voxel_cells(5, 7), voxel_cells(6, 7));
    }

    #[test]
    fn rift_frames_have_stone_and_trim() {
        let (stone, trim) = rift_frame(5.0, 7.0);
        assert!(stone.vertices() == 72 && trim.vertices() > 72);
        assert!(trim.bounds().1.z < 0.4);
    }

    #[test]
    fn quads_stand_on_their_bottom_edge() {
        for up in [true, false] {
            let q = unit_quad(up);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = q.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no positions") };
            assert!(p.iter().all(|v| v[1] >= 0.0 && v[1] <= 1.0 && v[0].abs() <= 0.5));
        }
    }
}
