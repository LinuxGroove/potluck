//! What's in hand, drawn: the thing in the hotbar's chosen slot at the
//! bottom right of the view in first person, and in the right hand of
//! people's bodies (`Holds`: yours seen from behind, and other players'
//! once their games say what they hold). A block is a small cube in its
//! own faces, and a model (a torch, a lantern) is itself; a tool or a
//! weapon is built of boxes (`models`), held by its handle, with your own
//! arm holding it in the view; anything else (food, materials, a plant) is
//! its icon cut out and given a pixel's thickness. A flame in hand lights the way round the player. An empty hand shows the
//! player's own arm in the view. What's in hand swings as it's used (a
//! blow for digging, chopping and striking, a push for placing and using),
//! in the view and on bodies; otherwise it never sways or bobs, and only
//! dips out and back as it changes. Nothing here moves the camera.

pub mod models;

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::blocks::{self, Shape};
use models::{Finish, Hold};
use serde::{Deserialize, Serialize};

use crate::items::{self, Thing};
use crate::player::{MainCamera, Me};
use crate::render::{Clock, Eye, LanternLight, NotRaytraced};
use crate::textures::{BlockAtlas, Outline};

/// What a person holds (`items::Thing`, 0 for nothing).
#[derive(Component, Default, Clone, Copy, PartialEq, Debug)]
pub struct Holds(pub Thing);

/// One box of something a creation has a player carry (`world.carry`), in
/// the space of a creature's body: blocks, `at` its middle.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct CarryBox {
    pub size: [f32; 3],
    pub at: [f32; 3],
    pub color: [f32; 3],
}

/// The most boxes a carried thing has.
pub const CARRY_BOXES: usize = crate::model::MAX_PARTS;

/// Numbers past every block and item, standing for carried things in
/// `Holds` and `InHand`.
const CARRIED: Thing = 0xF000;

/// The number a carried thing goes by while it's drawn: the same boxes
/// always give the same one.
pub fn carry_thing(boxes: &[CarryBox]) -> Thing {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for b in boxes {
        for v in b.size.iter().chain(&b.at).chain(&b.color) {
            v.to_bits().hash(&mut h);
        }
    }
    CARRIED + (h.finish() % 0x0fff) as Thing
}

/// A thing drawn in a hand, and what it is.
#[derive(Component)]
pub struct InHand(pub Thing);

/// The first person view's hold on its thing: what's drawn (and the look
/// its arm is in), how it's held, how far it's dipped
/// out of view (0 up, 1 gone) while it changes, and its swing.
#[derive(Component)]
pub struct InView {
    shown: Option<(Thing, String)>,
    grip: Grip,
    dip: f32,
    swing: Swinging,
    /// How much the arms pump as the player sprints (eased 0 to 1), and
    /// where in the stride they are.
    pump: f32,
    phase: f32,
}

/// The left arm, seen only while sprinting, pumping against the right.
#[derive(Component)]
pub struct LeftArm(String);

/// Blocks run for one whole pump of the arms (two strides).
const PUMP_STRIDE: f32 = 4.8;

/// How far the view's things move as the arms pump, `w` (0 to 1) of the way
/// in and at `phase` through a stride: the arm reaches forward and up, then
/// draws back and down, the left arm (`side` -1) against the right (1),
/// with a little turn at the shoulder. The shoulder moves only along the
/// arm's own length (`PUMP_REACH`), so it stays below the bottom edge of the
/// view and the arm never comes away from the screen's edge. Only the arms
/// move: the camera never does.
pub fn pump(phase: f32, w: f32, side: f32) -> Transform {
    let s = phase.sin() * side * w;
    let rest = in_view(Grip::Arm);
    let shoulder = rest.translation;
    // along the arm, from the shoulder toward the hand (it hangs down -y
    // from the shoulder on a body; the view turns it to reach ahead)
    let along = (rest.rotation * Vec3::NEG_Y).normalize();
    let turn = Quat::from_rotation_x(-0.12 * s);
    Transform { translation: along * (PUMP_REACH * CLOSE * s) + shoulder - turn * shoulder, rotation: turn, scale: Vec3::ONE }
}

/// How far the arm reaches along itself at the height of a pump, before
/// `CLOSE`.
pub const PUMP_REACH: f32 = 0.11;

/// Where the arm's shoulder is in the view (its rest place): below the
/// bottom right corner.
pub fn shoulder_in_view() -> Vec3 {
    in_view(Grip::Arm).translation
}

/// Holds the arms that far (0 to 1) through a pump, for pictures
/// (`--pump=0.25`), as if sprinting.
#[derive(Resource, Clone, Copy)]
pub struct StillPump(pub f32);

/// The sign of the view's x for the player's main arm: 1 on the right, -1 on
/// the left (`Settings::left_handed`).
fn handed(left: bool) -> f32 {
    if left { -1.0 } else { 1.0 }
}

/// The empty arm's place in the view, mirrored to the left.
fn left_in_view() -> Transform {
    let t = in_view(Grip::Arm);
    let r = t.rotation;
    Transform { translation: Vec3::new(-t.translation.x, t.translation.y, t.translation.z), rotation: Quat::from_xyzw(r.x, -r.y, -r.z, r.w), scale: Vec3::new(-t.scale.x, t.scale.y, t.scale.z) }
}

/// How the view's thing is held, which says where it rests and how it
/// swings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grip {
    /// An empty hand: the arm itself.
    Arm,
    /// A block, or a model (a torch, a lantern), in the palm.
    Cube,
    /// A picture cut out (an item), held by its bottom left corner.
    Picture,
    /// A tool or a weapon's model, in the arm's hand.
    Model(Hold),
    /// Something a creation has them carry, on top of the hand.
    Carried,
}

/// A swing of what's in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Swing {
    /// Digging, chopping, striking a creature or a player, or the air.
    Strike,
    /// Placing a block, or using a creature, a block or what's in hand.
    Use,
}

impl Swing {
    /// How long it takes: a blow as long as the gap between breaks while
    /// Break is held (a knock in survival comes a little after), so blows
    /// keep time with digging and one lands with each.
    pub fn length(self) -> f32 {
        match self {
            Swing::Strike => crate::player::BREAK_EVERY,
            Swing::Use => 0.18,
        }
    }
}

/// A swing under way, and the next one asked for while it was (one is
/// kept, a blow over a push), so swings run one after another and never
/// jump back to the start.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Swinging {
    now: Option<(Swing, f32)>,
    next: Option<Swing>,
}

impl Swinging {
    pub fn ask(&mut self, s: Swing) {
        if self.now.is_none() {
            self.now = Some((s, 0.0));
        } else if self.next != Some(Swing::Strike) {
            self.next = Some(s);
        }
    }

    /// Moves it on by `dt`: which swing, and how far through it (0 to 1).
    pub fn step(&mut self, dt: f32) -> Option<(Swing, f32)> {
        if let Some((s, t)) = &mut self.now {
            *t += dt;
            if *t >= s.length() {
                self.now = self.next.take().map(|s| (s, 0.0));
            }
        }
        self.now.map(|(s, t)| (s, (t / s.length()).clamp(0.0, 1.0)))
    }
}

/// Out and back over a swing (`p` 0 to 1): from nothing to the most at
/// `peak`, going at once (so a blow lands with the press) and slowing to
/// it, then easing back, still at the end.
pub fn hump(p: f32, peak: f32) -> f32 {
    if p < peak {
        1.0 - (1.0 - p / peak).powi(3)
    } else {
        let x = ((p - peak) / (1.0 - peak)).clamp(0.0, 1.0);
        1.0 - x * x * (3.0 - 2.0 * x)
    }
}

/// How a person's right arm turns `p` through a swing, on top of its
/// walk: raised forward (radians about x) and across the chest (about y).
/// A blow lifts it and brings it down; a push reaches out a little.
pub fn arm_swing(kind: Swing, p: f32) -> (f32, f32) {
    match kind {
        Swing::Strike => {
            // up to the most by 0.4, down fast through the blow, then
            // easing back to hang
            let up = smooth(p / 0.4) - 0.8 * smooth((p - 0.4) / 0.25) - 0.2 * smooth((p - 0.65) / 0.35);
            (1.9 * up, 0.35 * hump(p, 0.5))
        }
        Swing::Use => (0.8 * hump(p, 0.35), 0.15 * hump(p, 0.35)),
    }
}

/// A swing held still, for a shot (`--swing=strike:0.3`): every view and
/// body poses that far through it.
#[derive(Resource, Clone, Copy)]
pub struct StillSwing(pub Swing, pub f32);

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The light a flame in hand gives (one, for this player), and which
/// block's.
#[derive(Component)]
pub struct HandLight(pub blocks::BlockId);

/// How a thing in hand is drawn, made once per thing (and again when a
/// creation's block gets a new picture).
#[derive(Clone)]
pub struct Look {
    /// Its meshes and their materials: a model's flame glows apart from
    /// the rest.
    pub parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>)>,
    /// A block (a cube or a model), rather than a cut out picture.
    pub cube: bool,
    /// How a tool or weapon's model is held; None for anything else.
    pub hold: Option<Hold>,
    /// The picture's pixels that show, for a cut out one: when a
    /// creation's block is drawn again they may change.
    stamp: u64,
}

/// What the material of a thing in hand does: as the chunks' layers, but
/// with no sky light (it's held up in the air), and pictures show both
/// sides.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Solid,
    Cut,
    /// A flame: as bright as one set down (`mesh::GLOW`).
    Glow,
    /// A light a creation made, as one set down (`mesh::LAMP`).
    Lamp,
    /// Glowing a little, as crystal does (`mesh::FAINT`).
    Faint,
}

#[derive(Resource, Default)]
pub struct HeldLooks {
    looks: HashMap<Thing, Option<Look>>,
    mats: HashMap<(Kind, bool), Handle<StandardMaterial>>,
    /// Tools' and weapons' models, with the made items' list they're from
    /// (None for things that have none).
    models: HashMap<Thing, (u64, Option<Look>)>,
    model_mats: HashMap<bool, Handle<StandardMaterial>>,
    /// Carried things' looks, by what they go by (`carry_thing`).
    carried: HashMap<Thing, Look>,
    /// The first person view's own copies of a flame's materials
    /// (`Making::for_view`).
    view: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
}

/// How bright a flame in the view's hand lights its own stick (or the
/// lantern's frame), on the screen: the view's thing is drawn small and
/// close (`CLOSE`), too close for the light round the hand to light it as
/// it would at arm's length.
const FLAME_FILL: f32 = 0.3;

/// How bright a flame in the view's hand burns: at most this share of one
/// set down, and no brighter on the screen than `VIEW_PEAK` at its hottest
/// texel. Up at the eye a lantern's panes fill a fair part of the view, and
/// at a set-down flame's brightness they burned out white.
const VIEW_GLOW: f32 = 0.4;
const VIEW_PEAK: f32 = 3.0;

/// What making how a thing in hand looks needs.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Making<'w> {
    atlas: Res<'w, BlockAtlas>,
    looks: ResMut<'w, HeldLooks>,
    meshes: ResMut<'w, Assets<Mesh>>,
    mats: ResMut<'w, Assets<StandardMaterial>>,
    blocks: Option<Res<'w, crate::mesh::BlockMaterials>>,
    rt: Option<Res<'w, crate::render::Raytraced>>,
    images: ResMut<'w, Assets<Image>>,
    parts: ResMut<'w, crate::creatures::PartMaterials>,
}

impl Making<'_> {
    /// The meshes, materials and pictures it makes into, for things drawn
    /// beside what's held (a sign's writing: `holders`).
    pub fn assets(&mut self) -> (&mut Assets<Mesh>, &mut Assets<StandardMaterial>, &mut Assets<Image>) {
        (&mut self.meshes, &mut self.mats, &mut self.images)
    }

    /// The right arm of a look, as bodies draw it, for the view's empty
    /// hand: each part's mesh, material and where it is from the shoulder.
    fn arm(&mut self, look: &crate::skins::Look) -> Vec<(Handle<Mesh>, Handle<StandardMaterial>, Vec3)> {
        let rt = self.rt.as_ref().is_some_and(|r| r.0);
        crate::creatures::right_arm(look, &mut self.meshes, &mut self.mats, &mut self.images, &mut self.parts, rt)
    }

    /// A chest block's lid on its own, its hinge at the origin (`holders::lids`).
    pub fn lid(&mut self, id: crate::blocks::BlockId, index: usize, hinge: Vec3) -> Option<(Handle<Mesh>, Handle<StandardMaterial>)> {
        let data = crate::mesh::lid_alone(&self.atlas, -hinge, id, index);
        if data.is_empty() {
            return None;
        }
        let mesh = self.meshes.add(data.into_mesh(true));
        Some((mesh, self.material(Kind::Cut, false)))
    }

    /// How `thing` looks in hand: None for nothing, or a thing with no
    /// picture.
    pub fn look(&mut self, thing: Thing) -> Option<Look> {
        if thing == 0 {
            return None;
        }
        let stamp = self.atlas.outlines.get(items::icon(thing)).map(|o| {
            use std::hash::{Hash, Hasher};
            let mut h = std::hash::DefaultHasher::new();
            o.solid.hash(&mut h);
            h.finish()
        });
        if let Some(l) = self.looks.looks.get(&thing) {
            if l.as_ref().is_none_or(|l| l.cube || Some(l.stamp) == stamp) {
                return l.clone();
            }
        }
        let look = self.make(thing, stamp.unwrap_or(0));
        self.looks.looks.insert(thing, look.clone());
        look
    }

    /// How `thing` looks held in a hand: a tool or a weapon is its model,
    /// in three dimensions, and anything else is as `look` draws it (as
    /// frames and shelves show everything).
    pub fn hand_look(&mut self, thing: Thing) -> Option<Look> {
        if thing >= CARRIED {
            return self.looks.carried.get(&thing).cloned();
        }
        let list = if thing >= items::FIRST_MADE_ITEM { crate::made::items::generation() } else { 0 };
        let model = match self.looks.models.get(&thing) {
            Some((from, look)) if *from == list => look.clone(),
            _ => {
                let look = self.model(thing);
                self.looks.models.insert(thing, (list, look.clone()));
                look
            }
        };
        model.or_else(|| self.look(thing))
    }

    /// Makes the look of a carried thing, once, and says what it goes by.
    fn carried(&mut self, boxes: &[CarryBox]) -> Thing {
        let thing = carry_thing(boxes);
        if self.looks.carried.contains_key(&thing) {
            return thing;
        }
        // round its own middle, and no bigger than a block in the hand
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for b in boxes {
            let (size, at) = (Vec3::from_array(b.size), Vec3::from_array(b.at));
            lo = lo.min(at - size / 2.0);
            hi = hi.max(at + size / 2.0);
        }
        let fit = (1.0 / (hi - lo).max_element().max(0.01)).min(1.0);
        let bits: Vec<models::Bit> = boxes
            .iter()
            .map(|b| {
                let [r, g, bl] = b.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                models::Bit { at: (Vec3::from_array(b.at) - (lo + hi) / 2.0) * fit, size: Vec3::from_array(b.size) * fit, color: u32::from_be_bytes([0, r, g, bl]), finish: Finish::Matte, lean: 0.0 }
            })
            .collect();
        if let Some(mesh) = models::mesh(&bits, Finish::Matte) {
            let part = (self.meshes.add(mesh), self.model_material(false));
            self.looks.carried.insert(thing, Look { parts: vec![part], cube: true, hold: None, stamp: 0 });
        }
        thing
    }

    /// Flat colors (the mesh's own), metal catching more light.
    fn model_material(&mut self, metal: bool) -> Handle<StandardMaterial> {
        if let Some(m) = self.looks.model_mats.get(&metal) {
            return m.clone();
        }
        let m = self.mats.add(StandardMaterial { perceptual_roughness: if metal { 0.38 } else { 0.85 }, metallic: if metal { 0.35 } else { 0.0 }, reflectance: if metal { 0.5 } else { 0.25 }, ..default() });
        self.looks.model_mats.insert(metal, m.clone());
        m
    }

    fn model(&mut self, thing: Thing) -> Option<Look> {
        let model = match crate::made::items::tool(thing) {
            Some((name, picture)) => models::of_made(name, &picture),
            None => items::item(thing).and_then(|i| models::of_icon(i.icon)),
        }?;
        let mut parts = Vec::new();
        for finish in [Finish::Matte, Finish::Metal] {
            if let Some(mesh) = models::mesh(&model.bits, finish) {
                let metal = finish == Finish::Metal;
                let material = self.model_material(metal);
                parts.push((self.meshes.add(mesh), material));
            }
        }
        Some(Look { parts, cube: false, hold: Some(model.hold), stamp: 0 })
    }

    fn make(&mut self, thing: Thing, stamp: u64) -> Option<Look> {
        let atlas = &self.atlas;
        let block = items::block(thing).map(blocks::block);
        // a flame glows as one set down does, an ore that glows a little as
        // it does in the rock
        let glows = |names: &[&str]| names.iter().any(|n| atlas.has(n) && atlas.glows(atlas.tile(n)));
        let light = if items::block(thing).is_some_and(blocks::is_made) { Kind::Lamp } else { Kind::Glow };
        let lit = |cut: Kind| match block {
            Some(b) if glows(&b.faces) => {
                if b.light {
                    light
                } else {
                    Kind::Faint
                }
            }
            _ => cut,
        };
        if let Some(b) = block.filter(|b| matches!(b.shape, Shape::Solid | Shape::Cutout)) {
            let faces = b.faces.map(|f| BlockAtlas::uv(atlas.tile(f)));
            let kind = lit(if b.shape == Shape::Cutout { Kind::Cut } else { Kind::Solid });
            let mesh = cube(faces).with_generated_tangents().expect("a cube has UVs and normals");
            return Some(Look { parts: vec![(self.meshes.add(mesh), self.material(kind, false))], cube: true, hold: None, stamp });
        }
        // a model (a torch, a lantern, a fence) is itself, small, its flame
        // glowing as one set down does
        if let (Some(b), Some(id)) = (block.filter(|b| b.shape == Shape::Model), items::block(thing)) {
            let (plain, glow) = crate::mesh::model_alone(atlas, Vec3::splat(-0.5), id);
            let mut parts = Vec::new();
            for (data, kind) in [(plain, Kind::Cut), (glow, if b.light { light } else { Kind::Faint })] {
                if !data.is_empty() {
                    parts.push((self.meshes.add(data.into_mesh(true)), self.material(kind, false)));
                }
            }
            return (!parts.is_empty()).then_some(Look { parts, cube: true, hold: None, stamp });
        }
        let name = items::icon(thing);
        let outline = atlas.outlines.get(name)?;
        let mesh = sprite(outline, BlockAtlas::uv(atlas.tile(name)));
        let kind = lit(Kind::Cut);
        Some(Look { parts: vec![(self.meshes.add(mesh), self.material(kind, true))], cube: false, hold: None, stamp })
    }

    /// How `look` is drawn in the first person view: a flame's stick (or
    /// frame) lit by its flame, and the flame no brighter than the eye can
    /// take so near. Anything else is as it is.
    pub fn for_view(&mut self, look: &Look) -> Look {
        let glows: Vec<AssetId<StandardMaterial>> = self.looks.mats.iter().filter(|((k, _), _)| matches!(k, Kind::Glow | Kind::Lamp)).map(|(_, h)| h.id()).collect();
        if !look.parts.iter().any(|(_, m)| glows.contains(&m.id())) {
            return look.clone();
        }
        let rt = self.rt.as_ref().is_some_and(|r| r.0);
        let mut l = look.clone();
        for (_, m) in &mut l.parts {
            if let Some(v) = self.looks.view.get(&m.id()) {
                *m = v.clone();
                continue;
            }
            let Some(mut copy) = self.mats.get(&*m).cloned() else { continue };
            if glows.contains(&m.id()) {
                // ray traced, the eye's exposure takes care of it
                if !rt {
                    let e = copy.emissive;
                    let most = e.red.max(e.green).max(e.blue).max(1e-6);
                    copy.emissive = e * (VIEW_PEAK / most).min(VIEW_GLOW);
                }
            } else {
                // warm light on its own colours: on the screen drawn
                // normally, and ray traced as bright at night as that
                // (the tracer's glow goes through the eye's exposure)
                copy.emissive_texture = copy.base_color_texture.clone();
                copy.emissive = LinearRgba::rgb(1.0, 0.72, 0.42) * FLAME_FILL * if rt { 290.0 } else { 1.0 };
            }
            let h = self.mats.add(copy);
            self.looks.view.insert(m.id(), h.clone());
            *m = h;
        }
        l
    }

    /// The chunks' own material for `kind` (so flames are as bright as
    /// they are set down, on every tier), without the sky light, and for a
    /// picture both sides and no bumps.
    fn material(&mut self, kind: Kind, picture: bool) -> Handle<StandardMaterial> {
        if let Some(m) = self.looks.mats.get(&(kind, picture)) {
            return m.clone();
        }
        let layer = match kind {
            Kind::Solid => 0,
            Kind::Cut => 1,
            Kind::Glow => 3,
            Kind::Faint => 5,
            Kind::Lamp => 7,
        };
        let glows = matches!(kind, Kind::Glow | Kind::Faint | Kind::Lamp);
        let mut m = self.blocks.as_ref().and_then(|b| self.mats.get(&b.layers[layer]).cloned()).unwrap_or_else(|| StandardMaterial {
            base_color_texture: Some(self.atlas.color.clone()),
            emissive_texture: glows.then(|| self.atlas.glow.clone()),
            emissive: if glows { LinearRgba::WHITE } else { LinearRgba::BLACK },
            perceptual_roughness: 0.9,
            reflectance: 0.3,
            alpha_mode: if kind == Kind::Solid { AlphaMode::Opaque } else { AlphaMode::Mask(0.5) },
            ..default()
        });
        m.occlusion_texture = None;
        if picture {
            // its edges are a pixel thick, too thin for bumps
            m.normal_map_texture = None;
            m.alpha_mode = AlphaMode::Mask(0.5);
            m.double_sided = true;
            m.cull_mode = None;
        }
        let h = self.mats.add(m);
        self.looks.mats.insert((kind, picture), h.clone());
        h
    }
}

/// Collects quads: positions, normals and UVs, two triangles each.
#[derive(Default)]
struct Quads {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    index: Vec<u32>,
}

impl Quads {
    /// A `w` by `h` quad round `c` facing `n`, its picture upright along
    /// `up` as seen from in front; `uv` for its corners from the bottom
    /// left, counterclockwise.
    fn push(&mut self, c: Vec3, n: Vec3, up: Vec3, w: f32, h: f32, uv: [[f32; 2]; 4]) {
        let r = up.cross(n) * w * 0.5;
        let u = up * h * 0.5;
        let i = self.pos.len() as u32;
        for (p, t) in [c - r - u, c + r - u, c + r + u, c - r + u].into_iter().zip(uv) {
            self.pos.push(p.to_array());
            self.normal.push(n.to_array());
            self.uv.push(t);
        }
        self.index.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_indices(Indices::U32(self.index))
    }
}

/// The corners' UVs of an atlas tile's rectangle, from the bottom left.
fn corners([u0, v0, u1, v1]: [f32; 4]) -> [[f32; 2]; 4] {
    [[u0, v1], [u1, v1], [u1, v0], [u0, v0]]
}

/// A block a unit across round the origin, in its faces' tiles (top,
/// side, bottom, as `Block::faces`).
pub fn cube(faces: [[f32; 4]; 3]) -> Mesh {
    let mut q = Quads::default();
    for n in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        q.push(n * 0.5, n, Vec3::Y, 1.0, 1.0, corners(faces[1]));
    }
    q.push(Vec3::Y * 0.5, Vec3::Y, Vec3::NEG_Z, 1.0, 1.0, corners(faces[0]));
    q.push(Vec3::NEG_Y * 0.5, Vec3::NEG_Y, Vec3::Z, 1.0, 1.0, corners(faces[2]));
    q.mesh()
}

/// A picture a unit across round the origin in the XY plane, a pixel
/// thick, from the atlas tile at `rect`: its front and back show the
/// whole picture (cut out by the material), and every edge between a
/// pixel that shows and one that doesn't is a strip in that pixel's
/// colour.
pub fn sprite(o: &Outline, rect: [f32; 4]) -> Mesh {
    let n = o.n as f32;
    let t = 1.0 / n;
    let [u0, v0, u1, v1] = rect;
    let mut q = Quads::default();
    q.push(Vec3::Z * t * 0.5, Vec3::Z, Vec3::Y, 1.0, 1.0, corners(rect));
    // seen from behind it's the same picture through the thing
    q.push(Vec3::NEG_Z * t * 0.5, Vec3::NEG_Z, Vec3::Y, 1.0, 1.0, [[u1, v1], [u0, v1], [u0, v0], [u1, v0]]);
    for y in 0..o.n as i32 {
        for x in 0..o.n as i32 {
            if !o.at(x, y) {
                continue;
            }
            let (x0, y1) = (-0.5 + x as f32 / n, 0.5 - y as f32 / n);
            let mid = Vec3::new(x0 + t * 0.5, y1 - t * 0.5, 0.0);
            let uv = [u0 + (u1 - u0) * (x as f32 + 0.5) / n, v0 + (v1 - v0) * (y as f32 + 0.5) / n];
            let uv = [uv; 4];
            if !o.at(x - 1, y) {
                q.push(mid - Vec3::X * t * 0.5, Vec3::NEG_X, Vec3::Y, t, t, uv);
            }
            if !o.at(x + 1, y) {
                q.push(mid + Vec3::X * t * 0.5, Vec3::X, Vec3::Y, t, t, uv);
            }
            if !o.at(x, y - 1) {
                q.push(mid + Vec3::Y * t * 0.5, Vec3::Y, Vec3::NEG_Z, t, t, uv);
            }
            if !o.at(x, y + 1) {
                q.push(mid - Vec3::Y * t * 0.5, Vec3::NEG_Y, Vec3::Z, t, t, uv);
            }
        }
    }
    q.mesh()
}

/// How much nearer the eye than it looks the view's thing is drawn, and
/// smaller by as much, so it looks the same but stays closer than a wall
/// the player stands against (`player::HALF_W` from the eye).
const CLOSE: f32 = 0.35;

/// Where a thing sits in the first person view (the camera looks down -z).
fn in_view(grip: Grip) -> Transform {
    let t = match grip {
        Grip::Cube => Transform::from_xyz(0.4, -0.33, -0.68).with_rotation(Quat::from_rotation_y(0.6)).with_scale(Vec3::splat(0.27)),
        // seen from behind, turned so the top of the picture (a tool's
        // head) reaches up, left and away, and its bottom (the handle)
        // comes down to the hand at the bottom right
        Grip::Picture => Transform::from_xyz(0.42, -0.3, -0.62).with_rotation(Quat::from_rotation_y(std::f32::consts::PI - 0.7)).with_scale(Vec3::splat(0.42)),
        // the shoulder below the bottom right corner, the arm reaching
        // forward, up and a little in, so the hand shows (smaller than
        // life, as the other things are, so it doesn't fill the corner)
        Grip::Arm => Transform::from_xyz(0.44, -0.33, -0.08).with_rotation(Quat::from_rotation_y(0.35) * Quat::from_rotation_x(1.95)).with_scale(Vec3::splat(0.55)),
        // out in front and a little to the right, big enough to see it's round
        Grip::Carried => Transform::from_xyz(0.34, -0.215, -0.74).with_rotation(Quat::from_rotation_y(0.6) * Quat::from_rotation_x(0.15)).with_scale(Vec3::splat(0.25)),
        // the grip at the bottom right, the rest leaning up, ahead and in:
        // `roll` toward the middle, `tip` away from the eye, and `turn`
        // about the handle, so what works faces ahead, the way it strikes,
        // a little toward the middle so its side shows
        Grip::Model(hold) => {
            let (at, roll, tip, turn, size) = match hold {
                Hold::Blade => ([0.36, -0.30, -0.64], 0.45, -0.75, 0.5, 0.6),
                Hold::Tool => ([0.38, -0.32, -0.64], 0.4, -0.45, 0.6, 0.6),
                Hold::Rod => ([0.38, -0.32, -0.64], 0.55, -0.7, 0.6, 0.55),
                Hold::Bow => ([0.28, -0.16, -0.7], 0.25, -0.15, 0.7, 0.6),
                Hold::Shield => ([0.38, -0.27, -0.66], 0.1, 0.0, 0.45, 0.6),
                Hold::Hang => ([0.25, -0.12, -0.7], 0.0, 0.1, 0.6, 0.55),
            };
            let turn = Quat::from_rotation_z(roll) * Quat::from_rotation_x(tip) * Quat::from_rotation_y(turn);
            Transform::from_translation(Vec3::from_array(at)).with_rotation(turn).with_scale(Vec3::splat(size))
        }
    };
    Transform { translation: t.translation * CLOSE, scale: t.scale * CLOSE, ..t }
}

/// Where the view's thing is, resting or `p` through a swing: it turns
/// round where it's held and reaches in toward the middle of the view, a
/// blow tipping its head down through the crosshair. Only the thing moves.
fn posed(grip: Grip, swing: Option<(Swing, f32)>) -> Transform {
    let rest = in_view(grip);
    let Some((kind, p)) = swing else { return rest };
    let (out, over) = (hump(p, 0.3), hump(p, 0.45));
    // where it's held (in its own space), how it turns there and how far
    // it reaches (in the view's), all at the most
    let (at, turn, reach) = match (grip, kind) {
        // swept across toward the left as it tips ahead, so it stays in sight
        (Grip::Model(_), Swing::Strike) => (Vec3::ZERO, Quat::from_rotation_z(0.65 * over) * Quat::from_rotation_x(-0.55 * over), Vec3::new(-0.16, 0.1, -0.08)),
        (Grip::Model(_), Swing::Use) => (Vec3::ZERO, Quat::from_rotation_x(-0.3 * over), Vec3::new(-0.04, 0.03, -0.12)),
        (Grip::Picture, Swing::Strike) => (Vec3::new(-0.3, -0.3, 0.0), Quat::from_rotation_y(0.3 * over) * Quat::from_rotation_x(-0.9 * over), Vec3::new(-0.22, 0.2, -0.06)),
        (Grip::Picture, Swing::Use) => (Vec3::new(-0.3, -0.3, 0.0), Quat::from_rotation_x(-0.3 * over), Vec3::new(-0.04, 0.03, -0.12)),
        (Grip::Cube, Swing::Strike) => (Vec3::ZERO, Quat::from_rotation_x(-0.6 * over), Vec3::new(-0.15, 0.03, -0.12)),
        (Grip::Cube, Swing::Use) => (Vec3::ZERO, Quat::from_rotation_x(-0.2 * over), Vec3::new(-0.05, 0.03, -0.1)),
        (Grip::Arm, Swing::Strike) => (Vec3::ZERO, Quat::from_rotation_y(0.2 * over) * Quat::from_rotation_x(0.1 * over), Vec3::new(-0.07, 0.05, -0.14)),
        (Grip::Carried, Swing::Strike) => (Vec3::ZERO, Quat::from_rotation_x(-0.6 * over), Vec3::new(-0.15, 0.03, -0.12)),
        (Grip::Carried, Swing::Use) => (Vec3::ZERO, Quat::from_rotation_x(-0.3 * over), Vec3::new(-0.08, 0.05, -0.2)),
        (Grip::Arm, Swing::Use) => (Vec3::ZERO, Quat::from_rotation_y(0.08 * over), Vec3::new(-0.03, 0.02, -0.08)),
    };
    let g = rest.transform_point(at);
    Transform { translation: g + reach * CLOSE * out + turn * (rest.translation - g), rotation: turn * rest.rotation, scale: rest.scale }
}

/// Where a thing sits in a person's right hand (a body faces -z): a block
/// in the palm, a tool gripped near its picture's bottom left corner,
/// pointing forward and up.
fn in_a_hand(cube: bool) -> Transform {
    if cube {
        Transform::from_xyz(0.0, -0.08, -0.14).with_rotation(Quat::from_rotation_y(0.3)).with_scale(Vec3::splat(0.25))
    } else {
        // turned a little out from the body, so it shows from in front too
        let s = 0.55;
        Transform::from_xyz(0.0, -0.03 + 0.3 * s, -0.3 * s).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 - 0.5)).with_scale(Vec3::splat(s))
    }
}

/// What hangs or stands from a hand (a pail, a can, a sling, a shield, a
/// bow): it stays upright however the arm is held.
#[derive(Component, Clone, Copy)]
pub struct Upright(Hold);

fn stays_upright(hold: Hold) -> bool {
    matches!(hold, Hold::Hang | Hold::Shield | Hold::Bow)
}

/// Where a tool or weapon's model sits in a person's right hand, from the
/// middle of the hand: leaning forward from the arm, by how it's held, or,
/// for what stays upright, from the body, undoing the arm's own turn
/// (`arm`).
fn model_in_a_hand(hold: Hold, arm: Quat) -> Transform {
    let lean: f32 = match hold {
        Hold::Blade => -95.0,
        Hold::Rod => -73.0,
        Hold::Tool => -68.0,
        Hold::Bow => -15.0,
        Hold::Shield | Hold::Hang => 0.0,
    };
    // a shield stands off the knuckles, and a bow clear of the forearm
    let off = match hold {
        Hold::Shield => Vec3::new(0.03, 0.0, -0.06),
        Hold::Bow => Vec3::new(0.02, 0.0, -0.09),
        // a pail hangs clear of the leg
        Hold::Hang => Vec3::new(0.06, 0.0, 0.0),
        _ => Vec3::ZERO,
    };
    let upright = if stays_upright(hold) { arm.inverse() } else { Quat::IDENTITY };
    Transform::from_translation(off).with_rotation(upright * Quat::from_rotation_x(lean.to_radians()))
}

/// The view's arm holding a tool or weapon's model: how the model's held,
/// and where its hand is from its shoulder.
#[derive(Component, Clone, Copy)]
pub struct HoldingArm {
    hold: Hold,
    hand: Vec3,
}

impl HoldingArm {
    /// Where the arm goes, resting or `p` through a swing: its hand stays at
    /// the grip wherever the model goes, and it turns only a little with it,
    /// so the shoulder never swings up into view.
    fn posed(&self, swing: Option<(Swing, f32)>) -> Transform {
        let grip = Grip::Model(self.hold);
        let (model, rest) = (posed(grip, swing), in_view(grip));
        let arm = in_view(Grip::Arm);
        // from the corner, as the empty arm reaches; from further to the
        // side for what hangs below the hand or stands up from it, so the
        // arm doesn't cross it
        let reach = match self.hold {
            Hold::Hang | Hold::Bow => Quat::from_rotation_y(1.05) * Quat::from_rotation_x(1.72),
            _ => arm.rotation,
        };
        let rotation = Quat::IDENTITY.slerp(model.rotation * rest.rotation.inverse(), 0.2) * reach;
        Transform { translation: model.translation - rotation * (self.hand * arm.scale), rotation, scale: arm.scale }
    }
}

/// How long the view's thing takes to dip out, and again to come back.
const DIP: f32 = 0.12;

/// Draws what this player holds: in the view in first person (their arm
/// when the hand is empty), swinging as they dig, strike and use it, and on
/// their body when the camera's behind them (`net::MyView`).
#[allow(clippy::too_many_arguments)]
pub fn mine(
    mut commands: Commands,
    mut me: ResMut<Me>,
    settings: Res<crate::settings::Settings>,
    focus: Res<crate::ui::Focus>,
    info: Res<crate::ui::WorldInfo>,
    time: Res<Time>,
    (still, still_pump, zoom): (Option<Res<StillSwing>>, Option<Res<StillPump>>, Option<Res<crate::render::Zoom>>),
    mut making: Making,
    cam: Query<Entity, With<MainCamera>>,
    mut view: Query<(Entity, &mut InView, &mut Transform, &mut Visibility, Option<&Children>)>,
    mut things: Query<&mut Transform, (With<InHand>, Without<InView>, Without<UnderArm>)>,
    mut arms: Query<(&HoldingArm, &mut Transform), (Without<InHand>, Without<InView>, Without<UnderArm>)>,
    mut left: Query<(Entity, &LeftArm, &mut Transform, &mut Visibility), (Without<InHand>, Without<InView>, Without<HoldingArm>, Without<UnderArm>)>,
    mut body: Query<&mut Holds, With<crate::net::MyView>>,
    net: Option<Res<crate::net::Net>>,
    mut unders: Query<(&UnderArm, &mut Transform), (Without<InHand>, Without<InView>, Without<HoldingArm>, Without<LeftArm>)>,
) {
    let carried = net.as_ref().and_then(|n| n.carried.get(&n.my_id)).map(|b| making.carried(b));
    // a spectator holds nothing, and shows no hand
    let held = if settings.spectator || info.hides("hand") { 0 } else { carried.unwrap_or_else(|| me.held(settings.survival)) };
    if let Ok(mut h) = body.single_mut() {
        // empty hands in Your look's mirror, so nothing hides the look
        h.set_if_neq(Holds(if focus.screen.mirror() { 0 } else { held }));
    }
    let swung = me.swung.take();
    let Ok(cam) = cam.single() else { return };
    let Ok((e, mut v, mut t, mut vis, children)) = view.single_mut() else {
        commands.entity(cam).with_child((InView { shown: None, grip: Grip::Arm, dip: 1.0, swing: Swinging::default(), pump: 0.0, phase: 0.0 }, Transform::default(), Visibility::Hidden));
        return;
    };
    let show = !settings.spectator && me.first_person() && focus.screen != crate::ui::Screen::Title && !focus.screen.mirror() && info.in_world && !crate::ui::draw::blurs(&focus.screen) && !matches!(focus.screen, crate::ui::Screen::Sign(_))
        // the hand hangs off the camera, so a narrowed view would blow it up: it waits out a zoom
        && zoom.is_none_or(|z| z.0 < 0.05);
    vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    if let Some(s) = swung.filter(|_| show) {
        v.swing.ask(s);
    }
    let swing = v.swing.step(time.delta_secs());
    let swing = still.map_or(swing, |s| Some((s.0, s.1)));
    let step = time.delta_secs() / DIP;
    // an empty hand is the arm, in the look worn
    let look = (held == 0).then(|| settings.look());
    // (the look too: the arm's drawn in it, empty or holding a tool)
    let want = (held, settings.look().key.to_string());
    let under: Vec<Entity> = children.map(|c| c.iter().filter(|c| unders.contains(*c)).collect()).unwrap_or_default();
    let drawn: Vec<Entity> = children.map(|c| c.iter().filter(|c| things.contains(*c)).collect()).unwrap_or_default();
    let holding: Vec<Entity> = children.map(|c| c.iter().filter(|c| arms.contains(*c)).collect()).unwrap_or_default();
    if v.shown.as_ref() != Some(&want) || (held != 0 && drawn.is_empty()) {
        // dip out, change, come back
        v.dip = (v.dip + step).min(1.0);
        if v.dip >= 1.0 || !show {
            for c in drawn.iter().chain(&holding).chain(&under) {
                commands.entity(*c).despawn();
            }
            v.shown = Some(want);
            if let Some(look) = look {
                v.grip = Grip::Arm;
                let thing = commands.spawn((posed(Grip::Arm, swing), Visibility::Inherited, InHand(0), ChildOf(e))).id();
                draw_arm(&mut commands, thing, making.arm(&look));
            } else if let Some(l) = making.hand_look(held) {
                let l = making.for_view(&l);
                v.grip = match l.hold {
                    _ if carried.is_some() => Grip::Carried,
                    Some(hold) => Grip::Model(hold),
                    None if l.cube => Grip::Cube,
                    None => Grip::Picture,
                };
                let thing = commands.spawn((posed(v.grip, swing), Visibility::Inherited, InHand(held), ChildOf(e))).id();
                draw(&mut commands, thing, &l, true);
                // your arm reaches under what you carry, and under a block or
                // an item in your hand
                if matches!(v.grip, Grip::Carried | Grip::Cube | Grip::Picture) {
                    let arm = making.arm(&settings.look());
                    let under = UnderArm::new(v.grip, &arm);
                    let on = commands.spawn((under.posed(swing), Visibility::Inherited, ChildOf(e), under)).id();
                    draw_arm(&mut commands, on, arm);
                }
                // your arm holds a tool or weapon
                if let Some(hold) = l.hold {
                    let arm = making.arm(&settings.look());
                    if let Some(hand) = arm.iter().map(|a| a.2).min_by(|a, b| a.y.total_cmp(&b.y)) {
                        let holding = HoldingArm { hold, hand };
                        let on = commands.spawn((holding.posed(swing), Visibility::Inherited, holding, ChildOf(e))).id();
                        draw_arm(&mut commands, on, arm);
                    }
                }
            }
        }
    } else {
        v.dip = (v.dip - step).max(0.0);
    }
    // sprinting on the ground, the arms pump with the stride
    let dt = time.delta_secs();
    let speed = Vec2::new(me.vel.x, me.vel.z).length();
    let running = show && me.sprint && me.on_ground && !me.flying && !me.in_water && speed > 2.0;
    v.pump += (if running { 1.0 } else { 0.0 } - v.pump) * (dt * 8.0).min(1.0);
    if v.pump > 0.001 {
        v.phase = (v.phase + dt * speed / PUMP_STRIDE * std::f32::consts::TAU) % std::f32::consts::TAU;
    } else {
        v.phase = 0.0;
    }
    if let Some(p) = still_pump.filter(|_| show) {
        (v.pump, v.phase) = (1.0, p.0 * std::f32::consts::TAU);
    }
    let pumped = pump(v.phase, v.pump, 1.0);
    let k = v.dip * v.dip * (3.0 - 2.0 * v.dip);
    t.translation = Vec3::new(0.0, -0.35 * CLOSE * k, 0.0) + pumped.translation;
    t.rotation = pumped.rotation;
    // the main arm is the other side's, turned about the middle of the view
    let side = handed(settings.left_handed);
    t.scale = Vec3::new(side, 1.0, 1.0);
    // the left arm, while they pump
    // (the other arm, which is on the right when the main one is on the left)
    let key = format!("{}{}", settings.look().key, settings.left_handed as u8);
    let offhand = if settings.left_handed { in_view(Grip::Arm) } else { left_in_view() };
    match left.single_mut() {
        Ok((le, l, mut lt, mut lv)) => {
            if l.0 != key {
                commands.entity(le).despawn();
            } else {
                lv.set_if_neq(if show && v.pump > 0.02 { Visibility::Inherited } else { Visibility::Hidden });
                let p = pump(v.phase, v.pump, -1.0);
                *lt = p.mul_transform(offhand);
            }
        }
        Err(_) if show => {
            let on = commands.spawn((offhand, Visibility::Hidden, LeftArm(key), ChildOf(cam))).id();
            draw_arm(&mut commands, on, making.arm(&settings.look()));
        }
        Err(_) => {}
    }
    for c in &drawn {
        if let Ok(mut ct) = things.get_mut(*c) {
            *ct = posed(v.grip, swing);
        }
    }
    for c in &holding {
        if let Ok((a, mut at)) = arms.get_mut(*c) {
            *at = a.posed(swing);
        }
    }
    for c in &under {
        if let Ok((a, mut at)) = unders.get_mut(*c) {
            *at = a.posed(swing);
        }
    }
}

/// The view's arm under something carried, a block or a picture held: it
/// goes where the thing goes, through a swing and while the arms pump.
#[derive(Component)]
pub struct UnderArm {
    grip: Grip,
    hand: Vec3,
}

impl UnderArm {
    fn new(grip: Grip, arm: &[(Handle<Mesh>, Handle<StandardMaterial>, Vec3)]) -> Self {
        let hand = arm.iter().map(|a| a.2).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_default();
        UnderArm { grip, hand }
    }

    /// Where the arm goes so its hand is just under what the grip holds,
    /// resting or `p` through a swing.
    fn posed(&self, swing: Option<(Swing, f32)>) -> Transform {
        let (thing, rest) = (posed(self.grip, swing), in_view(Grip::Arm));
        let palm = match self.grip {
            // a picture is held by its bottom corner
            Grip::Picture => thing.translation + Vec3::new(0.0, -0.01, 0.03 * CLOSE),
            _ => thing.translation + Vec3::new(0.03, -0.55 * thing.scale.y, 0.03 * CLOSE),
        };
        Transform { translation: palm - rest.rotation * (self.hand * rest.scale), rotation: rest.rotation, scale: rest.scale }
    }
}

/// Hangs the view's arm (`Making::arm`) on `on`.
fn draw_arm(commands: &mut Commands, on: Entity, arm: Vec<(Handle<Mesh>, Handle<StandardMaterial>, Vec3)>) {
    for (mesh, mat, at) in arm {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(at), NotRaytraced, NotShadowCaster, ChildOf(on)));
    }
}

/// Hangs a look's meshes on `thing`. Nothing in hand is ray traced (it's
/// too small to light anything), and the view's casts no shadow (it's
/// only drawn in front of the eye).
pub(crate) fn draw(commands: &mut Commands, thing: Entity, look: &Look, view: bool) {
    for (mesh, mat) in &look.parts {
        let mut e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::IDENTITY, NotRaytraced, ChildOf(thing)));
        if view {
            e.insert(NotShadowCaster);
        }
    }
}

/// Puts what each person holds in their right hand.
pub fn hands(
    mut commands: Commands,
    mut making: Making,
    people: Query<(&crate::creatures::Person, &Holds, &Children)>,
    parts: Query<(&crate::creatures::PartView, Option<&Children>, &Transform), Without<Upright>>,
    things: Query<&InHand>,
    mut upright: Query<(&Upright, &mut Transform)>,
    net: Option<Res<crate::net::Net>>,
) {
    for boxes in net.iter().flat_map(|n| n.carried.values()) {
        making.carried(boxes);
    }
    for (person, holds, children) in &people {
        let Some(hand) = children.iter().find(|c| parts.get(*c).is_ok_and(|(p, ..)| person.is_right_hand(p))) else { continue };
        let Ok((_, inside, arm)) = parts.get(hand) else { continue };
        let drawn: Vec<(Entity, Thing)> = inside.map(|c| c.iter().filter_map(|c| things.get(c).ok().map(|t| (c, t.0))).collect()).unwrap_or_default();
        if drawn.len() == usize::from(holds.0 != 0) && drawn.iter().all(|(_, t)| *t == holds.0) {
            for (c, _) in drawn {
                if let Ok((u, mut at)) = upright.get_mut(c) {
                    at.rotation = model_in_a_hand(u.0, arm.rotation).rotation;
                }
            }
            continue;
        }
        for (c, _) in drawn {
            commands.entity(c).despawn();
        }
        if let Some(l) = making.hand_look(holds.0) {
            let at = match l.hold {
                Some(h) => model_in_a_hand(h, arm.rotation),
                // something carried hangs from the hand at its own size
                None if holds.0 >= CARRIED => Transform::from_xyz(0.0, -0.22, -0.12).with_scale(Vec3::splat(0.6)),
                None => in_a_hand(l.cube),
            };
            let thing = commands.spawn((at, Visibility::Inherited, InHand(holds.0), ChildOf(hand))).id();
            if let Some(hold) = l.hold.filter(|h| stays_upright(*h)) {
                commands.entity(thing).insert(Upright(hold));
            }
            draw(&mut commands, thing, &l, false);
        }
    }
}

/// A flame in this player's hand (a torch, a lantern, a candle) lights
/// the way round them, as bright as one set down would be (and, ray
/// traced, through a stand-in as one set down does: `mesh::stand_in`).
#[allow(clippy::too_many_arguments)]
pub fn hand_light(
    mut commands: Commands,
    me: Res<Me>,
    settings: Res<crate::settings::Settings>,
    clock: Res<Clock>,
    eye: Res<Eye>,
    rt: Option<Res<crate::render::Raytraced>>,
    blocks_mats: Option<Res<crate::mesh::BlockMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut light: Query<(Entity, &HandLight, &mut Transform, &mut PointLight, &mut LanternLight)>,
) {
    let flame = items::block(me.held(settings.survival)).filter(|_| !settings.spectator).filter(|b| blocks::block(*b).light);
    for (e, h, ..) in &light {
        if Some(h.0) != flame {
            commands.entity(e).despawn();
        }
    }
    let Some(b) = flame else { return };
    let (k, _, color, flicker) = crate::render::lamp(b);
    // a little ahead of the eye and to the right, where the hand is
    let at = me.eye() + Quat::from_rotation_y(me.yaw) * Vec3::new(0.35, -0.3, -0.45);
    let lamp = LanternLight { base: crate::render::flame_lumens(&clock, &eye) * k, flicker, phase: 17.0 };
    let range = 14.0 * k.sqrt().max(0.5);
    if let Some((_, _, mut t, mut l, mut f)) = light.iter_mut().find(|(_, h, ..)| h.0 == b) {
        t.translation = at;
        l.range = range;
        *f = lamp;
        return;
    }
    let mut e = commands.spawn((HandLight(b), PointLight { intensity: lamp.base, range, color, shadow_maps_enabled: false, ..default() }, Transform::from_translation(at), lamp));
    if let (true, Some(m)) = (rt.is_some_and(|r| r.0), blocks_mats) {
        let mut data = crate::mesh::MeshData::default();
        crate::mesh::stand_in_round(&mut data, Vec3::ZERO, b);
        crate::render::trace_only(&mut e, meshes.add(data.into_mesh(true)), m.lamps.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_works_faces_ahead_in_the_view() {
        for hold in [Hold::Blade, Hold::Tool, Hold::Rod, Hold::Bow] {
            // what works is a model's -Z, and ahead is the view's
            let works = in_view(Grip::Model(hold)).rotation * Vec3::NEG_Z;
            assert!(works.z < -0.5, "{hold:?}: {works}");
        }
    }

    #[test]
    fn what_hangs_from_a_hand_stays_upright() {
        for turn in [-1.2f32, 0.0, 0.5, 2.0] {
            let arm = Quat::from_rotation_x(turn);
            for hold in [Hold::Hang, Hold::Shield] {
                let up = arm * model_in_a_hand(hold, arm).rotation * Vec3::Y;
                assert!(up.distance(Vec3::Y) < 1e-4, "{hold:?} {turn}: {up}");
            }
        }
    }
}
