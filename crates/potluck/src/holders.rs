//! Blocks that hold things (`blocks::building`): signs players write on,
//! flower pots, item frames and shelves. What each holds is a `Note` the
//! world keeps by place (`Voxels::notes`), saved with the world and sent
//! to every game as `Msg::Notes`; the host decides what goes on and comes
//! off (`use_holder`, `write`), and a holder that's broken gives what it
//! held back to whoever broke it. Each game draws them (`draw`).

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use serde::{Deserialize, Serialize};

use crate::blocks::{self, BlockId, Shape};
use crate::items::{self, Thing};
use crate::render::NotRaytraced;
use crate::world::Voxels;

/// How many lines a sign has, and how many letters fit on each.
pub const LINES: usize = 4;
pub const LINE_LEN: usize = 15;

/// What a block that holds things holds: a sign's lines, or the things on
/// it, by name (the ids of creations' things can change between saves).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub things: Vec<String>,
}

impl Note {
    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|l| l.trim().is_empty()) && self.things.is_empty()
    }
}

/// The kinds of block that hold things.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Holder {
    /// On a post, its board across the block.
    Sign,
    /// Against a wall.
    WallSign,
    Pot,
    Frame,
    Shelf,
}

/// What a block holds, if it's one that does.
pub fn holder(id: BlockId) -> Option<Holder> {
    use blocks::{FLOWER_POT, ITEM_FRAME, SHELF, SIGN, WALL_SIGN};
    Some(match id {
        _ if (SIGN..SIGN + 4).contains(&id) => Holder::Sign,
        _ if (WALL_SIGN..WALL_SIGN + 4).contains(&id) => Holder::WallSign,
        FLOWER_POT => Holder::Pot,
        _ if (ITEM_FRAME..ITEM_FRAME + 4).contains(&id) => Holder::Frame,
        _ if (SHELF..SHELF + 4).contains(&id) => Holder::Shelf,
        _ => return None,
    })
}

/// Whether a block is a sign, on a post or a wall.
pub fn is_sign(id: BlockId) -> bool {
    matches!(holder(id), Some(Holder::Sign | Holder::WallSign))
}

impl Holder {
    /// How many things it holds.
    pub fn room(self) -> usize {
        match self {
            Holder::Sign | Holder::WallSign => 0,
            Holder::Pot | Holder::Frame => 1,
            Holder::Shelf => 3,
        }
    }

    /// Whether it takes `t`: a pot takes plants, frames and shelves
    /// anything that's carried.
    pub fn takes(self, t: Thing) -> bool {
        match self {
            Holder::Sign | Holder::WallSign => false,
            Holder::Pot => items::block(t).is_some_and(|b| blocks::shape(b) == Shape::Cross && !blocks::is_water(b)),
            Holder::Frame | Holder::Shelf => t != 0 && items::carriable(t),
        }
    }
}

/// What using a holder did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Used {
    /// Put one of this on it.
    Put(Thing),
    /// Took this off it.
    Took(Thing),
    Nothing,
}

/// Using a holder with `held` in hand: one of it goes on if it takes it
/// and there's room, else the last thing put on comes off. Signs aren't
/// used here: their game opens them to write on.
pub fn use_holder(voxels: &mut Voxels, at: IVec3, held: Thing) -> Used {
    let Some(h) = holder(voxels.at(at)) else { return Used::Nothing };
    let mut note = voxels.notes.get(&at).cloned().unwrap_or_default();
    if h.takes(held) && note.things.len() < h.room() {
        note.things.push(items::name(held).to_string());
        voxels.set_note(at, note);
        return Used::Put(held);
    }
    let Some(name) = note.things.pop() else { return Used::Nothing };
    voxels.set_note(at, note);
    items::by_name(&name).map_or(Used::Nothing, Used::Took)
}

/// A sign's lines as they're kept: four at most, each trimmed to what fits,
/// with nothing but letters, marks and spaces.
pub fn tidy(lines: &[String]) -> Vec<String> {
    let mut v: Vec<String> = lines.iter().take(LINES).map(|l| l.trim().chars().filter(|c| !c.is_control()).take(LINE_LEN).collect::<String>().trim_end().to_string()).collect();
    while v.last().is_some_and(|l| l.is_empty()) {
        v.pop();
    }
    v
}

/// A sign's lines with phone numbers and addresses starred out, also where
/// one goes on from line to line.
pub fn without_contacts(lines: &[String]) -> Vec<String> {
    use potluck_catalog::contact::mask;
    // starring keeps every letter's place
    let mut whole = mask(&lines.join(" ")).chars().collect::<Vec<_>>().into_iter();
    lines
        .iter()
        .map(|l| {
            let at: String = whole.by_ref().take(l.chars().count()).collect();
            whole.next();
            mask(&at)
        })
        .collect()
}

/// Writes on the sign at `at` (lines already tidied and checked by the
/// host); false if it isn't a sign.
pub fn write(voxels: &mut Voxels, at: IVec3, lines: Vec<String>) -> bool {
    if !is_sign(voxels.at(at)) {
        return false;
    }
    let mut note = voxels.notes.get(&at).cloned().unwrap_or_default();
    note.lines = lines;
    voxels.set_note(at, note);
    true
}

/// Where a holder's things go, from the middle of its block, before it's
/// turned (its back to the north): each thing's place, how big it's drawn
/// and whether it stands across (two pictures crossed, for a plant).
fn spots(h: Holder, n: usize, cube: bool) -> Vec<(Vec3, f32, bool)> {
    let p = |x: f32, y: f32, z: f32| Vec3::new(x / 16.0 - 0.5, y / 16.0 - 0.5, z / 16.0 - 0.5);
    match h {
        Holder::Sign | Holder::WallSign => vec![],
        Holder::Pot => vec![(p(8.0, 6.0 + 4.5, 8.0), 0.55, true)],
        Holder::Frame if cube => vec![(p(8.0, 8.0, 1.0 + 2.8), 0.35, false)],
        Holder::Frame => vec![(p(8.0, 8.0, 1.6), 0.6, false)],
        Holder::Shelf => {
            let xs: &[f32] = match n {
                1 => &[8.0],
                2 => &[5.0, 11.0],
                _ => &[3.0, 8.0, 13.0],
            };
            // standing on the board
            let size = if cube { 0.25 } else { 0.3 };
            xs.iter().map(|x| (p(*x, 7.0, 4.0) + Vec3::Y * size / 2.0, size, false)).collect()
        }
    }
}

/// Where a sign's writing goes, from the middle of its block before it's
/// turned, and how big it is (wide and high, in blocks).
fn writing(h: Holder) -> Option<(Vec3, Vec2)> {
    let size = Vec2::new(13.0, 6.5) / 16.0;
    match h {
        Holder::Sign => Some((Vec3::new(0.0, 11.0 / 16.0 - 0.5, 9.0 / 16.0 - 0.5 + 0.003), size)),
        Holder::WallSign => Some((Vec3::new(0.0, 8.0 / 16.0 - 0.5, 2.0 / 16.0 - 0.5 + 0.003), size)),
        _ => None,
    }
}

/// Where the writing of the sign `id` at `at` is in the world: its middle,
/// the way it faces, and its size.
pub fn face(id: u16, at: IVec3) -> Option<(Vec3, Vec3, Vec2)> {
    let (mid, size) = writing(holder(id)?)?;
    let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * blocks::block(id).quarter as f32);
    Some((at.as_vec3() + Vec3::splat(0.5) + turn * mid, turn * Vec3::Z, size))
}

/// How far from the player holders' things are drawn.
const DRAWN: f32 = 48.0;

/// The writing on signs, in the menus' own font.
static FONT: &[u8] = include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf");

/// A sign's lines drawn into a picture twice as wide as high, dark on
/// nothing, each line in the middle and squeezed to fit.
pub fn writing_image(lines: &[String]) -> Image {
    writing_image_in(lines, false, None)
}

/// The same, pale with a dark edge for dark wood when `pale`, and with a
/// line under the letters of line `mark` and a caret after them, for typing.
pub fn writing_image_in(lines: &[String], pale: bool, mark: Option<usize>) -> Image {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    let (w, h) = (256usize, 128usize);
    let mut px = vec![0u8; w * h * 4];
    let Ok(font) = FontRef::try_from_slice(FONT) else {
        return Image::new(Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    };
    let size = 27.0;
    let scaled = font.as_scaled(PxScale::from(size));
    let ink = if pale { [0xf6, 0xea, 0xc8] } else { [0x1a, 0x10, 0x08] };
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for (i, line) in lines.iter().take(LINES).enumerate() {
        let width: f32 = line.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum();
        let squeeze = if width > w as f32 - 12.0 { (w as f32 - 12.0) / width } else { 1.0 };
        let mut x = (w as f32 - width * squeeze) / 2.0;
        spans.push((x, width * squeeze));
        let base = 4.0 + i as f32 * 30.5 + scaled.ascent();
        for c in line.chars() {
            let id = font.glyph_id(c);
            let glyph = id.with_scale_and_position(PxScale { x: size * squeeze, y: size }, ab_glyph::point(x, base));
            if let Some(o) = font.outline_glyph(glyph) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cover| {
                    let (px_x, px_y) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if px_x < 0 || px_y < 0 || px_x >= w as i32 || px_y >= h as i32 {
                        return;
                    }
                    let i = (px_y as usize * w + px_x as usize) * 4;
                    px[i..i + 3].copy_from_slice(&ink);
                    px[i + 3] = px[i + 3].max((cover.clamp(0.0, 1.0) * 255.0) as u8);
                });
            }
            x += scaled.h_advance(id) * squeeze;
        }
    }
    // the font's overlapping contours leave hairline gaps inside some letters; close them
    {
        let src = px.clone();
        let solid = |x: i32, y: i32| x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && src[(y as usize * w + x as usize) * 4 + 3] >= 200;
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let i = (y as usize * w + x as usize) * 4;
                if src[i + 3] >= 200 {
                    continue;
                }
                let across = |dx: i32, dy: i32| [(1, 1), (1, 2), (2, 1)].iter().any(|(a, b)| solid(x - dx * a, y - dy * a) && solid(x + dx * b, y + dy * b));
                if across(1, 0) || across(0, 1) {
                    px[i..i + 3].copy_from_slice(&ink);
                    px[i + 3] = 255;
                }
            }
        }
    }
    // an edge round the letters, so they read on any board
    let src = px.clone();
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let i = (y as usize * w + x as usize) * 4;
            if src[i + 3] >= 100 {
                continue;
            }
            let near = (-2i32..=2).any(|dy| (-2i32..=2).any(|dx| {
                let (nx, ny) = (x + dx, y + dy);
                nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 && src[(ny as usize * w + nx as usize) * 4 + 3] >= 200
            }));
            if near {
                // the edge goes under what's already there, so the letters' soft sides stay whole
                let (edge, ea): ([u8; 3], f32) = if pale { ([0x14, 0x0c, 0x06], 190.0 / 255.0) } else { ([0xf0, 0xdc, 0xb0], 150.0 / 255.0) };
                let a = src[i + 3] as f32 / 255.0;
                let oa = a + ea * (1.0 - a);
                for k in 0..3 {
                    px[i + k] = ((ink[k] as f32 * a + edge[k] as f32 * ea * (1.0 - a)) / oa) as u8;
                }
                px[i + 3] = (oa * 255.0) as u8;
            }
        }
    }
    if let Some(i) = mark.filter(|i| *i < LINES) {
        // typing: a line under what's written (or a stub when it's empty) and a caret after it
        let (x0, wd) = spans.get(i).copied().unwrap_or(((w as f32) / 2.0, 0.0));
        let y = 4.0 + i as f32 * 30.5 + scaled.ascent() + 6.0;
        let (a, b) = ((x0 - 1.0).max(2.0), (x0 + wd.max(18.0) + 1.0).min(w as f32 - 2.0));
        let mut put = |x: i32, y: i32, c: [u8; 3]| {
            if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
                let k = (y as usize * w + x as usize) * 4;
                px[k..k + 3].copy_from_slice(&c);
                px[k + 3] = 255;
            }
        };
        for x in a as i32..=b as i32 {
            put(x, y as i32, [0xf6, 0xea, 0xc8]);
            put(x, y as i32 + 1, [0xf6, 0xea, 0xc8]);
        }
        let cx = (x0 + wd + 3.0) as i32;
        for yy in (y as i32 - 26)..(y as i32 - 1) {
            for dx in 0..3 {
                put(cx + dx, yy, [0xff, 0xd2, 0x5a]);
            }
        }
    }
    Image::new(Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

/// What's drawn for the holder at `at`, and what it was drawn from.
#[derive(Component)]
pub struct NoteView {
    at: IVec3,
    stamp: u64,
}

#[derive(Default)]
pub struct Drawn {
    /// Which world, and how many changes to its notes, were drawn.
    world: u64,
    rev: u64,
    from: Option<IVec3>,
    /// Whether writing was shown (a parent can turn chat, and so signs, off).
    words: bool,
    /// The sign being typed on, whose old words are left off.
    typing: Option<IVec3>,
    /// The materials for each sign's writing, by its lines.
    inks: HashMap<Vec<String>, Handle<StandardMaterial>>,
}

/// What a holder looks like now, to know when to draw it again.
fn stamp_of(id: BlockId, note: &Note) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    id.hash(&mut h);
    note.hash(&mut h);
    h.finish()
}

/// Draws what holders near the player hold: signs' writing and the things
/// on pots, frames and shelves. Drawn again only when a note changes or
/// the player has gone a fair way.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    voxels: Res<Voxels>,
    me: Option<Res<crate::player::Me>>,
    settings: Res<crate::settings::Settings>,
    focus: Res<crate::ui::Focus>,
    mut making: crate::held::Making,
    views: Query<(Entity, &NoteView)>,
    mut drawn: Local<Drawn>,
) {
    let Some(me) = me else { return };
    let here = me.pos.floor().as_ivec3();
    // younger players see no one's writing, which stays up with nobody
    // there to answer for it, and a parent's chat off hides it too
    let words = settings.chat && !settings.young;
    let moved = drawn.from.is_none_or(|f| (f - here).abs().max_element() > 8);
    // a sign being read or typed on shows its words on the screen, laid over it, not on the sign itself
    let typing = match focus.screen {
        crate::ui::Screen::Sign(a) => Some(IVec3::from_array(a)),
        _ => None,
    };
    if drawn.world == voxels.id && drawn.rev == voxels.notes_rev && !moved && drawn.words == words && drawn.typing == typing {
        return;
    }
    drawn.world = voxels.id;
    drawn.rev = voxels.notes_rev;
    drawn.from = Some(here);
    drawn.words = words;
    drawn.typing = typing;
    let near = |at: &IVec3| (at.as_vec3() + Vec3::splat(0.5)).distance(me.pos) <= DRAWN;
    let mut want: HashMap<IVec3, u64> = voxels.notes.iter().filter(|(at, _)| near(at)).filter_map(|(at, n)| holder(voxels.at(*at)).map(|_| (*at, stamp_of(voxels.at(*at), n) ^ words as u64 ^ ((typing == Some(*at)) as u64) << 1))).collect();
    for (e, v) in &views {
        if want.get(&v.at) == Some(&v.stamp) {
            want.remove(&v.at);
        } else {
            commands.entity(e).despawn();
        }
    }
    for (at, stamp) in want {
        let id = voxels.at(at);
        let (Some(h), Some(note)) = (holder(id), voxels.notes.get(&at)) else { continue };
        let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * blocks::block(id).quarter as f32);
        let root = commands.spawn((NoteView { at, stamp }, Transform::from_translation(at.as_vec3() + Vec3::splat(0.5)).with_rotation(turn), Visibility::Visible)).id();
        if let Some((mid, size)) = writing(h).filter(|_| words && typing != Some(at) && note.lines.iter().any(|l| !l.is_empty())) {
            let ink = match drawn.inks.get(&note.lines) {
                Some(m) => m.clone(),
                None => {
                    let (_, mats, images) = making.assets();
                    let image = images.add(writing_image(&note.lines));
                    let m = mats.add(StandardMaterial { base_color_texture: Some(image), alpha_mode: AlphaMode::Mask(0.4), perceptual_roughness: 0.95, reflectance: 0.2, ..default() });
                    // a few hundred signs at most are near anyone
                    if drawn.inks.len() > 512 {
                        drawn.inks.clear();
                    }
                    drawn.inks.insert(note.lines.clone(), m.clone());
                    m
                }
            };
            let (meshes, ..) = making.assets();
            let quad = meshes.add(Rectangle::new(size.x, size.y));
            commands.spawn((Mesh3d(quad), MeshMaterial3d(ink), Transform::from_translation(mid), NotShadowCaster, NotRaytraced, ChildOf(root)));
        }
        let things: Vec<Thing> = note.things.iter().filter_map(|n| items::by_name(n)).collect();
        for (i, t) in things.iter().enumerate() {
            let Some(look) = making.look(*t) else { continue };
            let Some(&(at, size, across)) = spots(h, things.len(), look.cube).get(i) else { continue };
            let turns: &[f32] = if across && !look.cube { &[std::f32::consts::FRAC_PI_4, -std::f32::consts::FRAC_PI_4] } else { &[0.0] };
            for r in turns {
                let t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(*r)).with_scale(Vec3::splat(size));
                let thing = commands.spawn((t, Visibility::Inherited, ChildOf(root))).id();
                crate::held::draw(&mut commands, thing, &look, false);
            }
        }
    }
}

/// Gives whoever broke the holder at `at` what it held, as the host hears
/// the block go.
pub fn give_back(voxels: &mut Voxels, scripts: &mut crate::script::Scripts, pid: u32, at: IVec3) {
    let mut i = 0;
    while i < voxels.dropped.len() {
        if voxels.dropped[i].0 != at {
            i += 1;
            continue;
        }
        let (_, note) = voxels.dropped.swap_remove(i);
        for t in note.things.iter().filter_map(|n| items::by_name(n)) {
            scripts.give_to(pid, t, 1);
        }
    }
}

/// Whether the holder at `at` would take `t` now: it takes that kind of
/// thing and has room.
pub fn room_for(voxels: &Voxels, at: IVec3, t: Thing) -> bool {
    holder(voxels.at(at)).is_some_and(|h| h.takes(t) && voxels.notes.get(&at).map_or(0, |n| n.things.len()) < h.room())
}

// ---- chests' lids ----

/// The lid of a block that opens: which of its boxes is the lid, and where
/// it turns (the top of its back edge). A chest's lid is its second box, 10
/// to 14 sixteenths high and 1 to 15 deep; a barrel's is the third, a cap
/// on its top.
pub fn lid_of(id: BlockId) -> Option<(usize, Vec3)> {
    match id {
        blocks::CHEST => Some((1, Vec3::new(0.0, 10.0 / 16.0, 1.0 / 16.0))),
        _ if id == blocks::BARREL => Some((2, Vec3::new(0.0, 15.0 / 16.0, 2.0 / 16.0))),
        _ => None,
    }
}
/// How far up a lid swings (radians).
const LID_UP: f32 = 1.75;

/// A lid drawn for the chest at `at`.
#[derive(Component)]
pub struct LidView {
    at: IVec3,
    id: BlockId,
}

/// Swings the lids of chests someone has open (`Voxels::lids`): each chest's
/// block leaves its own lid out while it's here and this draws one on a
/// hinge, easing up and back down, for every player who can see the chest.
pub fn lids(mut commands: Commands, voxels: Res<Voxels>, mut making: crate::held::Making, mut views: Query<(Entity, &LidView, &mut Transform)>, mut looks: Local<HashMap<BlockId, Option<(Handle<Mesh>, Handle<StandardMaterial>)>>>) {
    let mut seen = std::collections::HashSet::new();
    for (e, v, mut t) in &mut views {
        match voxels.lids.get(&v.at) {
            Some(l) if voxels.at(v.at) == v.id => {
                seen.insert(v.at);
                // smooth at both ends
                let a = l.angle * l.angle * (3.0 - 2.0 * l.angle);
                t.rotation = Quat::from_rotation_x(-a * LID_UP);
            }
            _ => commands.entity(e).despawn(),
        }
    }
    for p in voxels.lids.keys().filter(|p| !seen.contains(*p)) {
        let id = voxels.at(*p);
        let Some((index, hinge)) = lid_of(id) else { continue };
        let look = looks.entry(id).or_insert_with(|| making.lid(id, index, hinge)).clone();
        let Some((mesh, mat)) = look else { continue };
        commands.spawn((LidView { at: *p, id }, Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(p.as_vec3() + hinge), NotRaytraced));
    }
}
