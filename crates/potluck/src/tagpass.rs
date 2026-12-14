//! Tags on people's backs. The market signs a **tag pass** for each player
//! (`/api/tagpass`): which own tag is theirs and whether the house tags are,
//! for a day. A game sends the pass and the tag it wants to wear to the host;
//! the host checks the signature and the expiry with the market's key and
//! tells everyone only the result (`PlayerSnap::tag`): `own:ID`,
//! `house:linuxgroove` or `house:potluck`. A game that makes up a claim has
//! no pass to back it, so the host shows nothing.
//!
//! Choices, as settings keep them: `""` (none), `own`, `linuxgroove` and
//! `potluck`. A tag is a flat picture on the back of the torso (`decal`):
//! the house tags go on any shirt, an own tag only on the hoodie.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::creatures::{Painted, Part};
use bevy::prelude::Vec3;

/// The signed statement the market makes (`tags.rs` in the market).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TagPass {
    pub handle: String,
    #[serde(default)]
    pub own: String,
    #[serde(default)]
    pub house: bool,
    pub exp: i64,
}

/// What `Painted::file` starts with for a tag's picture (then the resolved
/// tag: `own:ID` or `house:NAME`).
pub const PREFIX: &str = "tag:";

/// The house tags a team member may wear, by the name settings keep.
pub const HOUSE: [&str; 2] = ["linuxgroove", "potluck"];

/// The market's key to check passes with, set by whatever hosts: the server,
/// a world shared from home, a game that has used the market.
static KEY: RwLock<Option<String>> = RwLock::new(None);

pub fn set_key(key: &str) {
    if !key.is_empty() {
        *KEY.write().unwrap_or_else(|e| e.into_inner()) = Some(key.to_string());
    }
}

pub fn key() -> Option<String> {
    KEY.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Opens a signed text (`BASE64(json).BASE64(signature)`), the market's way.
pub fn open_signed(text: &str, key: &str) -> Result<String, &'static str> {
    let (body, sig) = text.rsplit_once('.').ok_or("that isn't signed")?;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let json = String::from_utf8(b64.decode(body).map_err(|_| "that isn't signed")?).map_err(|_| "that isn't signed")?;
    let sig = base64::engine::general_purpose::STANDARD.encode(b64.decode(sig).map_err(|_| "that isn't signed")?);
    if !crate::share::verify(key, &json, &sig) {
        return Err("the market didn't sign that");
    }
    Ok(json)
}

/// What a tag pass says, for the game's own menus (the pass was the
/// market's to give; hosts check it with `resolve`).
pub fn read(pass: &str) -> Option<TagPass> {
    let (body, _) = pass.rsplit_once('.')?;
    let json = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(body).ok()?;
    serde_json::from_slice(&json).ok()
}

/// Which tags a pass lets its player wear, by the names settings keep.
pub fn choices(pass: &str) -> Vec<String> {
    let Some(p) = read(pass).filter(|p| p.exp > crate::hosting::now()) else { return vec![] };
    let mut out = vec![];
    if !p.own.is_empty() {
        out.push("own".to_string());
    }
    if p.house {
        out.extend(HOUSE.iter().map(|h| h.to_string()));
    }
    out
}

/// What the tag row calls a choice.
pub fn choice_name(choice: &str) -> String {
    match choice {
        "" => "None".into(),
        "own" => "My tag".into(),
        "linuxgroove" => "LinuxGroove".into(),
        "potluck" => "Potluck".into(),
        other => other.into(),
    }
}

/// The tag a player may show: their choice, backed by a pass that the key
/// signed, that hasn't run out and that is theirs (`bound` is the handle the
/// host knows them by, when it knows one). Returns `own:ID`,
/// `house:NAME`, or an empty string for none.
pub fn resolve(pass: &str, key: &str, choice: &str, bound: Option<&str>) -> Result<String, &'static str> {
    if choice.is_empty() {
        return Ok(String::new());
    }
    let json = open_signed(pass, key)?;
    let p: TagPass = serde_json::from_str(&json).map_err(|_| "that isn't a tag pass")?;
    if p.exp < crate::hosting::now() {
        return Err("that tag pass ran out");
    }
    if bound.is_some_and(|h| !h.eq_ignore_ascii_case(&p.handle)) {
        return Err("that tag pass is someone else's");
    }
    match choice {
        "own" if !p.own.is_empty() && p.own.len() <= 40 && p.own.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => Ok(format!("own:{}", p.own)),
        c if p.house && HOUSE.contains(&c) => Ok(format!("house:{c}")),
        _ => Err("that tag isn't theirs to wear"),
    }
}

/// The same for a player's own game, which reads its own pass without a key
/// (it is the one asking for it).
pub fn resolve_own(pass: &str, choice: &str) -> String {
    match key() {
        Some(k) => resolve(pass, &k, choice, None).unwrap_or_default(),
        None => {
            let Some(p) = read(pass).filter(|p| p.exp > crate::hosting::now()) else { return String::new() };
            match choice {
                "own" if !p.own.is_empty() => format!("own:{}", p.own),
                c if p.house && HOUSE.contains(&c) => format!("house:{c}"),
                _ => String::new(),
            }
        }
    }
}

// ---------- the pictures ----------

/// A tag's picture and its size in blocks.
#[derive(Clone)]
pub struct Picture {
    pub image: Arc<image::RgbaImage>,
    pub width: i32,
    pub height: i32,
}

static OWN: RwLock<Option<HashMap<String, Picture>>> = RwLock::new(None);

/// Keeps a player's own tag picture the market sent, by its id, once it's a
/// PNG of whole blocks within the largest tag.
pub fn keep_own(id: &str, png: &[u8]) -> Result<(), String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|_| "that isn't a PNG".to_string())?.to_rgba8();
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || w % 32 != 0 || h % 32 != 0 || w / 32 > crate::tags::MAX_BLOCKS as u32 || h / 32 > 3 {
        return Err("that isn't the size of a tag".into());
    }
    let pic = Picture { image: Arc::new(img), width: (w / 32) as i32, height: (h / 32) as i32 };
    OWN.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id.to_string(), pic);
    Ok(())
}

/// The picture for a resolved tag (`own:ID`, `house:NAME`), when this game
/// has it.
pub fn picture(tag: &str) -> Option<Picture> {
    if let Some(id) = tag.strip_prefix("own:") {
        return OWN.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(id).cloned();
    }
    let name = tag.strip_prefix("house:")?;
    static HOUSE_PICTURES: RwLock<Option<HashMap<String, Picture>>> = RwLock::new(None);
    if let Some(p) = HOUSE_PICTURES.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(name)) {
        return Some(p.clone());
    }
    let (file, width, height) = crate::tags::with(|r| r.tags.iter().find(|t| t.id == name && t.owner.is_none()).map(|t| (t.image.clone(), t.width, t.height)))?;
    let bytes = crate::tags::embedded(&file)?;
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    let pic = Picture { image: Arc::new(image), width, height };
    HOUSE_PICTURES.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(name.to_string(), pic.clone());
    Some(pic)
}

/// A tag's picture as `Part::paint`'s file names it (`tag:own:ID`).
pub fn sheet(file: &str) -> Option<Arc<image::RgbaImage>> {
    picture(file.strip_prefix(PREFIX)?).map(|p| p.image)
}

/// Whether a resolved tag's picture is here to draw.
pub fn ready(tag: &str) -> bool {
    tag.is_empty() || picture(tag).is_some()
}

// ---------- on the back ----------

/// How wide the picture is across the back, and how tall at most.
const WIDE: f32 = 0.4;
const HIGH: f32 = 0.4;
/// Where the picture's middle is above the feet, below the hoodie's hood.
const MIDDLE: f32 = 0.9;
/// How thin the quad is, and how far it stands off the back.
const THICK: f32 = 0.01;

/// Whether a tag may go on a torso: house tags on any, an own tag only on
/// the hoodie.
pub fn allowed(tag: &str, hoodie: bool) -> bool {
    tag.starts_with("house:") || (tag.starts_with("own:") && hoodie)
}

/// The tag as a part on the back of the torso, `depth` the torso's depth
/// (people face -z, so the back is +z), or None when the picture isn't here
/// yet. Nothing a player can make can look like it: a piece's part is
/// painted from a `piece:` sheet and this one from the tag's own.
pub fn decal(tag: &str, depth: f32) -> Option<Part> {
    let pic = picture(tag)?;
    let w = WIDE;
    let mut h = w * pic.height as f32 / pic.width as f32;
    let k = if h > HIGH { HIGH / h } else { 1.0 };
    h *= k;
    let w = w * k;
    Some(Part {
        name: "tag decal".into(),
        size: Vec3::new(w, h, THICK),
        at: Vec3::new(0.0, MIDDLE, depth / 2.0 + THICK / 2.0 + 0.002),
        color: [1.0; 3],
        leg: false,
        head: false,
        glow: false,
        light: 0.0,
        flame: false,
        paint: Some(Box::new(Painted { file: format!("{PREFIX}{tag}"), texture: 0, faces: [None, None, Some([0.0, 0.0, 1.0, 1.0]), None, None, None], tint: [1.0; 3], stamp: 0 })),
    })
}

// ---------- on walls ----------

/// The sides a tag goes on, as the aimed face's normal says (not up or down).
pub fn face_of(normal: bevy::prelude::IVec3) -> Option<u8> {
    match (normal.x, normal.y, normal.z) {
        (0, 0, 1) => Some(0),
        (0, 0, -1) => Some(1),
        (1, 0, 0) => Some(2),
        (-1, 0, 0) => Some(3),
        _ => None,
    }
}

/// A tag put on a wall by a player, as its note keeps it: the block at its
/// lower left (as the one looking at it sees it) and how many blocks it
/// covers across and up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallTag {
    pub at: bevy::prelude::IVec3,
    pub tag: String,
    pub face: u8,
    pub by: String,
    pub w: i32,
    pub h: i32,
}

/// The note a wall keeps for a tag put on it: the marker, which tag
/// (`own:ID`, `house:NAME`), the side, who put it there and its size in
/// blocks.
pub fn wall_note(tag: &str, face: u8, by: &str, w: i32, h: i32) -> crate::holders::Note {
    let (w, h) = (w.clamp(1, crate::tags::MAX_BLOCKS), h.clamp(1, 3));
    crate::holders::Note { lines: vec!["tag".into(), tag.into(), face.min(3).to_string(), by.into(), w.to_string(), h.to_string()], things: vec![] }
}

/// What a note at `at` says if it's a tag on a wall. A note from before tags
/// had a size covers one block.
pub fn wall_tag(at: bevy::prelude::IVec3, note: &crate::holders::Note) -> Option<WallTag> {
    let (mark, tag, face, by, size) = match note.lines.as_slice() {
        [mark, tag, face, by] => (mark, tag, face, by, (1, 1)),
        [mark, tag, face, by, w, h] => (mark, tag, face, by, (w.parse().ok()?, h.parse().ok()?)),
        _ => return None,
    };
    if mark != "tag" || !(tag.starts_with("own:") || tag.starts_with("house:")) || !(1..=crate::tags::MAX_BLOCKS).contains(&size.0) || !(1..=3).contains(&size.1) {
        return None;
    }
    Some(WallTag { at, tag: tag.clone(), face: face.parse().unwrap_or(0).min(3), by: by.clone(), w: size.0, h: size.1 })
}

/// The way a wall's face points, from the side number (`face_of`'s inverse).
pub fn normal_of(face: u8) -> bevy::prelude::IVec3 {
    use bevy::prelude::IVec3;
    [IVec3::Z, IVec3::NEG_Z, IVec3::X, IVec3::NEG_X][face.min(3) as usize]
}

/// The blocks a tag of `w` x `h` covers from its lower left, across the wall.
pub fn footprint(at: bevy::prelude::IVec3, face: u8, w: i32, h: i32) -> Vec<bevy::prelude::IVec3> {
    let r = crate::tags::right_of(normal_of(face));
    (0..h).flat_map(|j| (0..w).map(move |i| at + r * i + bevy::prelude::IVec3::Y * j)).collect()
}

impl WallTag {
    pub fn blocks(&self) -> Vec<bevy::prelude::IVec3> {
        footprint(self.at, self.face, self.w, self.h)
    }
}

/// The tag on a wall that covers block `p` on any side, if one does.
pub fn covering(voxels: &crate::world::Voxels, p: bevy::prelude::IVec3) -> Option<WallTag> {
    covering_on(voxels, p, None)
}

/// `covering`, only tags on side `face` when one is given.
pub fn covering_on(voxels: &crate::world::Voxels, p: bevy::prelude::IVec3, face: Option<u8>) -> Option<WallTag> {
    use bevy::prelude::IVec3;
    if voxels.notes.is_empty() {
        return None;
    }
    let m = crate::tags::MAX_BLOCKS - 1;
    for dy in -2..=0 {
        for dx in -m..=m {
            for dz in -m..=m {
                let at = p + IVec3::new(dx, dy, dz);
                if let Some(t) = voxels.notes.get(&at).and_then(|n| wall_tag(at, n)) {
                    if face.is_none_or(|f| f == t.face) && t.blocks().contains(&p) {
                        return Some(t);
                    }
                }
            }
        }
    }
    None
}

/// Where a tag of `w` x `h` goes when the block `hit` on its side `face` is
/// aimed at: the lower left of a place the whole picture lies on, flat. Every
/// block it covers must be a whole solid block in the same wall with open air
/// in front, and no other tag may be under it. The nearest to centered on the
/// aimed block wins; None when the wall is too small or in the way.
pub fn fit(voxels: &crate::world::Voxels, hit: bevy::prelude::IVec3, face: u8, w: i32, h: i32) -> Option<bevy::prelude::IVec3> {
    use bevy::prelude::IVec3;
    if !(1..=crate::tags::MAX_BLOCKS).contains(&w) || !(1..=3).contains(&h) {
        return None;
    }
    let n = normal_of(face);
    let r = crate::tags::right_of(n);
    let mut options: Vec<(i32, IVec3)> = vec![];
    for i in 0..w {
        for j in 0..h {
            // the aimed block is column i, row j of the picture
            let at = hit - r * i - IVec3::Y * j;
            let off = (2 * i - (w - 1)).abs() + (2 * j - (h - 1)).abs();
            options.push((off, at));
        }
    }
    options.sort_by_key(|(off, at)| (*off, at.to_array()));
    options.into_iter().map(|(_, at)| at).find(|at| {
        footprint(*at, face, w, h).into_iter().all(|p| crate::blocks::is_opaque(voxels.at(p)) && voxels.at(p + n) == crate::blocks::AIR && covering_on(voxels, p, Some(face)).is_none())
    })
}

/// Whether a player may change block `p`: not while a tag someone else put
/// on a wall sits on it (ops may, the tag then comes off with the block).
pub fn may_change(voxels: &crate::world::Voxels, p: bevy::prelude::IVec3, name: &str, op: bool) -> bool {
    op || covering(voxels, p).is_none_or(|t| t.by == name)
}

/// The lower left blocks of tags whose wall isn't whole any more (a block it
/// lay on was broken or changed).
pub fn stale(voxels: &crate::world::Voxels) -> Vec<bevy::prelude::IVec3> {
    voxels
        .notes
        .iter()
        .filter_map(|(at, n)| wall_tag(*at, n))
        .filter(|t| !t.blocks().into_iter().all(|p| crate::blocks::is_opaque(voxels.at(p))))
        .map(|t| t.at)
        .collect()
}

/// Takes those tags off. Returns how many came off.
pub fn prune(voxels: &mut crate::world::Voxels) -> usize {
    let gone = stale(voxels);
    for at in &gone {
        voxels.set_note(*at, Default::default());
    }
    gone.len()
}

#[derive(bevy::prelude::Component)]
pub struct WallTagView {
    at: bevy::prelude::IVec3,
    stamp: u64,
}

/// Draws the tags on walls near the player, again when a note changes, a
/// picture arrives or they've gone a fair way.
#[allow(clippy::too_many_arguments)]
pub fn draw_walls(
    mut commands: bevy::prelude::Commands,
    voxels: bevy::prelude::Res<crate::world::Voxels>,
    me: Option<bevy::prelude::Res<crate::player::Me>>,
    mut meshes: bevy::prelude::ResMut<bevy::prelude::Assets<bevy::prelude::Mesh>>,
    mut mats: bevy::prelude::ResMut<bevy::prelude::Assets<bevy::prelude::StandardMaterial>>,
    mut images: bevy::prelude::ResMut<bevy::prelude::Assets<bevy::prelude::Image>>,
    views: bevy::prelude::Query<(bevy::prelude::Entity, &WallTagView)>,
    mut seen: bevy::prelude::Local<(u64, u64, Option<bevy::prelude::IVec3>, usize)>,
) {
    use bevy::prelude::*;
    let Some(me) = me else { return };
    let here = me.pos.floor().as_ivec3();
    let pictures = OWN.read().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |m| m.len());
    let moved = seen.2.is_none_or(|f| (f - here).abs().max_element() > 8);
    if seen.0 == voxels.id && seen.1 == voxels.notes_rev && !moved && seen.3 == pictures {
        return;
    }
    *seen = (voxels.id, voxels.notes_rev, Some(here), pictures);
    let mut want: HashMap<IVec3, (u64, String, u8, i32, i32)> = HashMap::new();
    for (at, note) in &voxels.notes {
        let Some(WallTag { tag, face, w, h, .. }) = wall_tag(*at, note) else { continue };
        if (at.as_vec3() + Vec3::splat(0.5)).distance(me.pos) > 64.0 || voxels.at(*at) == 0 {
            continue;
        }
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        (&tag, face, w, h, ready(&tag) && picture(&tag).is_some()).hash(&mut hasher);
        want.insert(*at, (hasher.finish(), tag, face, w, h));
    }
    for (e, v) in &views {
        if want.get(&v.at).is_some_and(|w| w.0 == v.stamp) {
            want.remove(&v.at);
        } else {
            commands.entity(e).despawn();
        }
    }
    for (at, (stamp, tag, face, bw, bh)) in want {
        let Some(pic) = picture(&tag) else { continue };
        let (w, h) = (bw as f32, bh as f32);
        let image = Image::new(
            bevy::render::render_resource::Extent3d { width: pic.image.width(), height: pic.image.height(), depth_or_array_layers: 1 },
            bevy::render::render_resource::TextureDimension::D2,
            pic.image.as_raw().clone(),
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        );
        let mat = mats.add(StandardMaterial { base_color_texture: Some(images.add(image)), alpha_mode: AlphaMode::Mask(0.4), perceptual_roughness: 0.9, reflectance: 0.1, ..default() });
        let (yaw, normal) = match face {
            0 => (0.0, Vec3::Z),
            1 => (std::f32::consts::PI, -Vec3::Z),
            2 => (std::f32::consts::FRAC_PI_2, Vec3::X),
            _ => (-std::f32::consts::FRAC_PI_2, -Vec3::X),
        };
        let right = crate::tags::right_of(normal.as_ivec3()).as_vec3();
        let middle = at.as_vec3() + Vec3::splat(0.5) + right * ((bw - 1) as f32 / 2.0) + Vec3::Y * ((bh - 1) as f32 / 2.0);
        let t = Transform::from_translation(middle + normal * 0.505).with_rotation(Quat::from_rotation_y(yaw));
        commands.spawn((WallTagView { at, stamp }, Mesh3d(meshes.add(Rectangle::new(w, h))), MeshMaterial3d(mat), t, bevy::light::NotShadowCaster, crate::render::NotRaytraced));
    }
}
