//! Tags: sprayed pictures on walls, found while exploring.
//!
//! A tag turns up on a flat, solid wall with open air in front of it, big
//! enough for the whole picture: a cave wall, a cliff, the inside of an old
//! working, now and then a built wall. Where the house tag's 6 x 3 picture
//! doesn't fit, its 3 x 2 one (then a 2 x 2) is tried at the same spot
//! (`TagDef::smaller`). Where one is found is worked out from the seed and
//! the blocks alone (`place`), so every game sees the same ones, nothing is
//! saved or sent, and a tag goes when its wall does and returns with a new
//! one.
//!
//! The list of tags is data (`assets/tags/tags.toml`, read into a
//! `Registry`). The **LinuxGroove tag** is the house tag: it belongs to
//! nobody, and finds are weighted toward it. Players may one day be granted
//! a tag of their own; each may have exactly one (`Registry::grant`), and it
//! is spawned the same way as the house tag. What earns a grant, how a
//! tag is approved and where a granted tag comes from are not built yet:
//! the market would hand the game a list of `Granted` tags at start (see
//! docs/tags.md) and call `grant` for each.

use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::RwLock;

use crate::blocks::{self, AIR};
use crate::world::Voxels;

/// How many positions there are for each one tried as a tag's lower left
/// corner (a chunk tries about 2.7): a tag is rare, and most tries fail (no
/// wall, no room).
pub const ONE_IN: u32 = 12_000;

/// The most blocks a tag may be wide or tall.
pub const MAX_BLOCKS: i32 = 9;

/// How far a tag stands off its wall, so it never fights the wall's faces
/// for the depth buffer.
pub const OFF_WALL: f32 = 0.004;

/// One tag in the list.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TagDef {
    /// Letters, digits, `-` and `_`; kept for as long as the tag exists.
    pub id: String,
    /// What the tag is called, for the credits.
    pub name: String,
    /// The picture in `assets/tags` (a PNG with see-through edges, drawn as
    /// pixels, not smoothed).
    pub image: String,
    /// How many blocks wide and tall it is on the wall.
    pub width: i32,
    pub height: i32,
    /// How often it's found next to the others (1 for a player's tag).
    #[serde(default = "one")]
    pub weight: u32,
    /// Who the tag belongs to, by the market's handle. `None` is the house
    /// tag (LinuxGroove's), which belongs to nobody.
    #[serde(default)]
    pub owner: Option<String>,
    /// A smaller picture of the same tag (its id), tried at the same spot
    /// where this one doesn't fit. A tag found only that way has weight 0.
    #[serde(default)]
    pub smaller: Option<String>,
}

fn one() -> u32 {
    1
}

#[derive(Deserialize)]
struct File {
    tag: Vec<TagDef>,
}

/// Why a tag wasn't added.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// That player has a tag already: one each.
    OwnerHasOne,
    /// A tag with that id is in the list.
    IdTaken,
    /// A granted tag needs its owner.
    NoOwner,
    /// The id, size or weight isn't allowed.
    Bad,
}

/// Every tag the world may show. Only grows (a tag's place in the list is
/// what a spot refers to while a chunk is drawn), and is the same on every
/// game that has the same tags.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    pub tags: Vec<TagDef>,
}

fn allowed(t: &TagDef) -> bool {
    !t.id.is_empty()
        && t.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && (1..=MAX_BLOCKS).contains(&t.width)
        && (1..=MAX_BLOCKS).contains(&t.height)
}

impl Registry {
    /// The tags that come with the game.
    pub fn base() -> Self {
        let file: File = toml::from_str(include_str!("../../../assets/tags/tags.toml")).expect("assets/tags/tags.toml");
        let mut r = Registry::default();
        for t in &file.tag {
            assert!(allowed(t) && t.owner.is_none(), "base tag {}", t.id);
            // found by weight, or only as another's smaller picture
            assert!(t.weight >= 1 || file.tag.iter().any(|o| o.smaller.as_deref() == Some(t.id.as_str())), "base tag {} is never found", t.id);
            if let Some(s) = &t.smaller {
                let s = file.tag.iter().find(|o| &o.id == s).unwrap_or_else(|| panic!("{}'s smaller tag {s} isn't listed", t.id));
                assert!(s.width <= t.width && s.height <= t.height && s.width * s.height < t.width * t.height, "{}'s smaller tag is smaller", t.id);
            }
        }
        r.tags = file.tag;
        r
    }

    /// Adds a player's own tag. A player may have one, ever: a second is
    /// refused, whatever it's called.
    pub fn grant(&mut self, owner: &str, mut tag: TagDef) -> Result<(), Refused> {
        let owner = owner.trim();
        if owner.is_empty() {
            return Err(Refused::NoOwner);
        }
        tag.owner = Some(owner.to_string());
        tag.weight = 1;
        tag.smaller = None;
        if !allowed(&tag) {
            return Err(Refused::Bad);
        }
        if self.tags.iter().any(|t| t.owner.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(owner))) {
            return Err(Refused::OwnerHasOne);
        }
        if self.tags.iter().any(|t| t.id == tag.id) {
            return Err(Refused::IdTaken);
        }
        self.tags.push(tag);
        Ok(())
    }

    /// The smaller picture of tag `i`, if it has one (`TagDef::smaller`).
    pub fn smaller(&self, i: usize) -> Option<usize> {
        let id = self.tags.get(i)?.smaller.as_deref()?;
        self.tags.iter().position(|t| t.id == id)
    }

    /// The tag a hash picks, by weight.
    pub fn pick(&self, h: u32) -> usize {
        let total: u32 = self.tags.iter().map(|t| t.weight).sum();
        let mut k = h % total.max(1);
        for (i, t) in self.tags.iter().enumerate() {
            if k < t.weight {
                return i;
            }
            k -= t.weight;
        }
        0
    }

    /// The tag owned by this player, if there is one.
    pub fn of(&self, owner: &str) -> Option<&TagDef> {
        self.tags.iter().find(|t| t.owner.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(owner)))
    }
}

static REGISTRY: RwLock<Option<Registry>> = RwLock::new(None);

/// Looks at the list of tags in play.
pub fn with<R>(f: impl FnOnce(&Registry) -> R) -> R {
    if let Ok(r) = REGISTRY.read()
        && let Some(r) = r.as_ref()
    {
        return f(r);
    }
    let mut w = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    f(w.get_or_insert_with(Registry::base))
}

/// Adds a granted player's tag to the list in play (see `Registry::grant`).
pub fn grant(owner: &str, tag: TagDef) -> Result<(), Refused> {
    let mut w = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    w.get_or_insert_with(Registry::base).grant(owner, tag)
}

/// The pictures that come with the game, by file name.
const IMAGES: &[(&str, &[u8])] = &[
    ("linuxgroove.png", include_bytes!("../../../assets/tags/linuxgroove.png")),
    ("linuxgroove-penguin.png", include_bytes!("../../../assets/tags/linuxgroove-penguin.png")),
    ("linuxgroove-small.png", include_bytes!("../../../assets/tags/linuxgroove-small.png")),
    ("potluck.png", include_bytes!("../../../assets/tags/potluck.png")),
    ("potluck-small.png", include_bytes!("../../../assets/tags/potluck-small.png")),
];

/// A tag found on a wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The block at the tag's lower left, as the one looking at it sees it.
    pub at: IVec3,
    /// Which way the wall faces: a horizontal unit step toward the air.
    pub n: IVec3,
    /// The tag's place in the list.
    pub tag: usize,
}

fn hash(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for v in [x, y, z] {
        h = (h ^ v as u32).wrapping_mul(0x85eb_ca6b);
        h ^= h >> 15;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 13;
    }
    h
}

/// A tag found on a wall, with the share of sky each corner of its blocks
/// sees (`corners`), as the wall's own faces there see it (`mesh::Sky`): the
/// tag is lit as its wall is, so one deep in a cave doesn't glow.
#[derive(Clone, Debug)]
pub struct Found {
    pub placed: Placed,
    pub sky: Vec<f32>,
}

/// The corners of a tag's blocks on the face of its wall, row by row from
/// the lower left as the one looking at it sees it: (width + 1) x
/// (height + 1) of them.
pub fn corners(p: &Placed) -> Vec<Vec3> {
    let (w, h) = with(|r| r.tags.get(p.tag).map_or((1, 1), |t| (t.width, t.height)));
    let r = right_of(p.n).as_vec3();
    let face = p.at.as_vec3() + Vec3::splat(0.5) + p.n.as_vec3() * 0.5;
    (0..=h).flat_map(|j| (0..=w).map(move |i| face + r * (i as f32 - 0.5) + Vec3::Y * (j as f32 - 0.5))).collect()
}

/// Where a tag looks from the left: with the wall's outward step `n`, the
/// viewer's right-hand step along the wall.
pub fn right_of(n: IVec3) -> IVec3 {
    // (-n) x up
    IVec3::new(n.z, 0, -n.x)
}

/// The tags in a chunk. Each stands wholly inside it (so changing a block
/// in a neighbour never leaves one floating), on blocks that fill their
/// cells with open air in front of every one.
pub fn place(w: &Voxels, chunk: IVec3) -> Vec<Placed> {
    place_with(w, chunk, one_in())
}

/// `ONE_IN`, or POTLUCK_TAG_ONE_IN for measuring and shots (a small number
/// finds tags everywhere).
fn one_in() -> u32 {
    static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("POTLUCK_TAG_ONE_IN").ok().and_then(|v| v.parse().ok()).filter(|n| *n > 0).unwrap_or(ONE_IN))
}

/// How many spots a chunk tries with one in `one_in` of its positions
/// tried, from the chunk's own hash `h`: the expected count, rounded up or
/// down at random.
pub fn tries(one_in: u32, h: u32) -> u32 {
    let n = crate::world::CHUNK as u64;
    let per = (n * n * n) as f64 / one_in.max(1) as f64;
    (per + (h >> 8) as f64 / (1u32 << 24) as f64) as u32
}

/// `place` with one in `one_in` positions tried (1 tries about as many as
/// there are, for the tests). The spots are picked straight from the seed
/// and the chunk's place, not by hashing every block in it, which took a
/// twentieth of the time meshing the chunk does.
fn place_with(w: &Voxels, chunk: IVec3, one_in: u32) -> Vec<Placed> {
    let o = chunk * crate::world::CHUNK;
    let n = crate::world::CHUNK;
    let mut out: Vec<Placed> = Vec::new();
    with(|reg| {
        if reg.tags.is_empty() {
            return;
        }
        let here = hash(w.seed ^ 0x7a65_7461, chunk.x, chunk.y, chunk.z);
        let span = n as u32;
        // each spot in the chunk, which way it faces and the tag it tries,
        // all from the spot
        let mut spots: Vec<(IVec3, IVec3, usize)> = (0..tries(one_in, here))
            .map(|nth| {
                let h = hash(here, nth as i32, 0x51, 0x7e);
                let at = IVec3::new(o.x + (h % span) as i32, o.y + (h / span % span) as i32, o.z + (h / span / span % span) as i32);
                let k = hash(w.seed ^ 0x55aa, at.x, at.y, at.z);
                (at, [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X][(k >> 20) as usize & 3], reg.pick(k))
            })
            .collect();
        // the wall by the start always has its two tags, if it still stands
        let (fx, fz) = crate::world::places::tag_wall_front();
        for (nth, (id, wall, face)) in crate::world::places::tag_wall_spots(w.top(fx, fz)).into_iter().enumerate() {
            if let Some(tag) = reg.tags.iter().position(|t| t.id == id && t.owner.is_none()) {
                if wall.cmpge(o).all() && wall.cmplt(o + n).all() {
                    spots.insert(nth, (wall, face, tag));
                }
            }
        }
        let inside = |p: IVec3| p.cmpge(o).all() && p.cmplt(o + n).all();
        // every spot tries its tag first, then where that didn't fit its
        // smaller picture, so a small one never takes a big one's wall
        while !spots.is_empty() {
            let mut again = Vec::new();
            for (at, step, tag) in spots {
                let t = &reg.tags[tag];
                let r = right_of(step);
                let far = at + r * (t.width - 1) + IVec3::Y * (t.height - 1);
                let wall = inside(at)
                    && inside(far)
                    && (0..t.width).all(|i| {
                        (0..t.height).all(|j| {
                            let p = at + r * i + IVec3::Y * j;
                            blocks::is_opaque(w.get(p.x, p.y, p.z)) && w.get(p.x + step.x, p.y, p.z + step.z) == AIR
                        })
                    });
                // never on top of another in the chunk
                let (lo, hi) = (at.min(far), at.max(far));
                let clash = || {
                    out.iter().any(|q| {
                        let qt = &reg.tags[q.tag];
                        let qf = q.at + right_of(q.n) * (qt.width - 1) + IVec3::Y * (qt.height - 1);
                        let (qlo, qhi) = (q.at.min(qf), q.at.max(qf));
                        lo.cmple(qhi).all() && qlo.cmple(hi).all()
                    })
                };
                if wall && !clash() {
                    out.push(Placed { at, n: step, tag });
                } else if let Some(smaller) = reg.smaller(tag) {
                    again.push((at, step, smaller));
                }
            }
            spots = again;
        }
    });
    out
}

/// Where a tag is drawn: the middle of its picture, and the turn that faces
/// the picture along `n`.
pub fn pose(p: &Placed, width: i32, height: i32) -> Transform {
    let r = right_of(p.n).as_vec3();
    let centre = p.at.as_vec3() + Vec3::splat(0.5) + r * ((width - 1) as f32 / 2.0) + Vec3::Y * ((height - 1) as f32 / 2.0) + p.n.as_vec3() * (0.5 + OFF_WALL);
    Transform {
        translation: centre,
        rotation: Quat::from_rotation_y((p.n.x as f32).atan2(p.n.z as f32)),
        scale: Vec3::new(width as f32, height as f32, 1.0),
    }
}

/// One tag's picture, ready to draw.
pub struct Look {
    pub material: Handle<StandardMaterial>,
}

/// Every tag's picture.
#[derive(Resource, Default)]
pub struct Looks {
    pub by_id: HashMap<String, Look>,
}

/// A tag's square, facing +Z one unit across (as `Rectangle`, scaled by
/// `pose`): a quad for each of its blocks, so each corner carries the sky it
/// sees in its second UVs, read through the chunks' ambient curve as the
/// material's occlusion, as the chunks' faces are.
pub fn square(width: i32, height: i32, sky: &[f32]) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    let (mut pos, mut uv, mut uv1) = (Vec::new(), Vec::new(), Vec::new());
    for j in 0..=h {
        for i in 0..=w {
            let (u, v) = (i as f32 / w as f32, j as f32 / h as f32);
            pos.push([u - 0.5, v - 0.5, 0.0]);
            uv.push([u, 1.0 - v]);
            uv1.push([crate::mesh::sky_u(sky.get(j * (w + 1) + i).copied().unwrap_or(1.0)), 0.5]);
        }
    }
    let mut idx = Vec::with_capacity(w * h * 6);
    for j in 0..h {
        for i in 0..w {
            let a = (j * (w + 1) + i) as u32;
            let d = a + (w + 1) as u32;
            idx.extend([a, a + 1, d + 1, a, d + 1, d]);
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv1)
        .with_inserted_indices(Indices::U32(idx))
}

/// Marks a tag's square in the world.
#[derive(Component)]
pub struct Tag;

/// Loads the pictures of the tags in play (after the block atlas, whose
/// ambient curve they share).
pub fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    atlas: Res<crate::textures::BlockAtlas>,
    rt: Res<crate::render::Raytraced>,
) {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    let mut looks = Looks::default();
    with(|reg| {
        for t in &reg.tags {
            let Some((_, bytes)) = IMAGES.iter().find(|(name, _)| *name == t.image) else {
                warn!("tag {}: no picture called {}", t.id, t.image);
                continue;
            };
            // the spray is pixels, so they stay pixels up close
            let Ok(img) = Image::from_buffer(bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::nearest(), RenderAssetUsages::RENDER_WORLD) else {
                warn!("tag {}: {} isn't a picture", t.id, t.image);
                continue;
            };
            let material = materials.add(StandardMaterial {
                base_color_texture: Some(images.add(img)),
                alpha_mode: AlphaMode::Mask(0.5),
                perceptual_roughness: 1.0,
                reflectance: 0.0,
                metallic: 0.0,
                // as dark as its wall where little sky reaches (the chunks'
                // own curve; ray tracing finds that out for itself)
                occlusion_texture: if rt.0 { None } else { Some(atlas.sky.clone()) },
                occlusion_channel: bevy::mesh::UvChannel::Uv1,
                ..default()
            });
            looks.by_id.insert(t.id.clone(), Look { material });
        }
    });
    commands.insert_resource(looks);
}

/// Draws a chunk's tags, and says which entities they are.
pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, looks: &Looks, found: &[Found]) -> Vec<Entity> {
    let mut out = Vec::new();
    with(|reg| {
        for f in found {
            let p = &f.placed;
            let Some(t) = reg.tags.get(p.tag) else { continue };
            let Some(look) = looks.by_id.get(&t.id) else { continue };
            out.push(
                commands
                    .spawn((
                        Tag,
                        Mesh3d(meshes.add(square(t.width, t.height, &f.sky))),
                        MeshMaterial3d(look.material.clone()),
                        pose(p, t.width, t.height),
                        bevy::light::NotShadowCaster,
                        crate::render::NotRaytraced,
                    ))
                    .id(),
            );
        }
    });
    out
}

/// The pictures that ship with the game, for the tests.
pub fn embedded(name: &str) -> Option<&'static [u8]> {
    IMAGES.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mine(id: &str) -> TagDef {
        TagDef { id: id.into(), name: id.into(), image: "linuxgroove.png".into(), width: 4, height: 2, weight: 9, owner: None, smaller: None }
    }

    #[test]
    fn the_house_tag_belongs_to_nobody_and_has_its_picture() {
        let r = Registry::base();
        let i = r.tags.iter().position(|t| t.id == "linuxgroove").expect("the LinuxGroove tag");
        assert!(r.tags[i].owner.is_none(), "the house tag has no owner");
        let small = r.smaller(i).expect("a 3 x 2 picture for smaller walls");
        assert_eq!((r.tags[small].width, r.tags[small].height, r.tags[small].owner.as_deref()), (3, 2, None));
        assert_eq!(r.tags[small].weight, 0, "found only where the big one doesn't fit");
        let penguin = r.smaller(small).expect("the penguin alone, 2 x 2, where even that doesn't fit");
        assert_eq!((r.tags[penguin].width, r.tags[penguin].height, r.tags[penguin].weight), (2, 2, 0));
        for t in &r.tags {
            assert!(embedded(&t.image).is_some(), "{}'s picture ships with the game", t.id);
            let img = image::load_from_memory(embedded(&t.image).unwrap()).unwrap();
            assert_eq!(img.width() * t.height as u32, img.height() * t.width as u32, "{}'s picture has the tag's shape, so its pixels stay square", t.id);
        }
    }

    #[test]
    fn a_wall_too_small_for_the_big_tag_gets_the_small_one() {
        // a wall 2 high (the big tag needs 3) and long enough to be found
        let mut w = Voxels::empty(3);
        let o = IVec3::new(2048, 32, 2048);
        for x in 4..28 {
            for y in 10..12 {
                w.set(o + IVec3::new(x, y, 10), blocks::COBBLE);
            }
        }
        let c = o / crate::world::CHUNK;
        let found = place_with(&w, c, 1);
        let ids: Vec<String> = found.iter().map(|t| with(|r| r.tags[t.tag].id.clone())).collect();
        assert!(!found.is_empty(), "a small wall has room for the small tag");
        assert!(ids.iter().all(|id| id == "linuxgroove-small" || id == "potluck-small"), "and only the small ones: {ids:?}");
        assert!(found.iter().all(|t| t.n.z != 0 && w.at(t.at) == blocks::COBBLE), "on the wall, facing out of it");
        // a wall the big one fits gets it there too
        for x in 0..32 {
            for y in 0..8 {
                w.set(o + IVec3::new(x, y, 20), blocks::COBBLE);
            }
        }
        assert!(place_with(&w, c, 1).iter().any(|t| with(|r| r.tags[t.tag].id == "linuxgroove")), "the big one where it fits");
    }

    #[test]
    fn a_house_wall_gets_the_penguin() {
        // walls 2 high with a window every third block, as a village house's
        // sides are: never three clear blocks in a row
        let mut w = Voxels::empty(5);
        let o = IVec3::new(3072, 32, 3072);
        for z in (4..28).step_by(4) {
            for x in (1..31).filter(|x| x % 3 != 0) {
                for y in 10..12 {
                    w.set(o + IVec3::new(x, y, z), blocks::COBBLE);
                }
            }
        }
        let found = place_with(&w, o / crate::world::CHUNK, 1);
        let ids: Vec<String> = found.iter().map(|t| with(|r| r.tags[t.tag].id.clone())).collect();
        assert!(!found.is_empty(), "a 2 x 2 patch has room for the penguin");
        assert!(ids.iter().all(|id| id == "linuxgroove-penguin"), "and only that: {ids:?}");
    }

    #[test]
    fn a_player_may_have_one_tag() {
        let mut r = Registry::base();
        assert_eq!(r.grant("Ada", mine("ada-1")), Ok(()));
        assert_eq!(r.grant("ada", mine("ada-2")), Err(Refused::OwnerHasOne), "a second, whatever the case or id");
        assert_eq!(r.grant("Bob", mine("ada-1")), Err(Refused::IdTaken));
        assert_eq!(r.grant("", mine("x")), Err(Refused::NoOwner));
        assert_eq!(r.grant("Cy", TagDef { width: 20, ..mine("big") }), Err(Refused::Bad));
        assert_eq!(r.grant("Cy", TagDef { id: "no spaces".into(), ..mine("x") }), Err(Refused::Bad));
        let t = r.of("ADA").expect("Ada's tag");
        assert_eq!((t.owner.as_deref(), t.weight), (Some("Ada"), 1), "a player's tag is theirs and counts once");
        assert_eq!(r.tags.iter().filter(|t| t.owner.is_none() && t.weight > 0).count(), 2, "still only the two house tags without an owner");
    }

    #[test]
    fn finds_lean_toward_the_house_tag() {
        let mut r = Registry::base();
        r.grant("Ada", mine("ada")).unwrap();
        let house = (0..10_000u32).filter(|h| r.tags[r.pick(h.wrapping_mul(2_654_435_761))].owner.is_none()).count();
        assert!(house > 6_000, "the house tag is most of what's found ({house} of 10000)");
        assert!(house < 10_000, "a player's tag is found too");
    }

    #[test]
    fn the_potluck_and_linuxgroove_tags_are_each_picked_on_their_own() {
        with(|r| {
            let mut count = std::collections::HashMap::new();
            for k in 0..10_000u32 {
                *count.entry(r.tags[r.pick(hash(5, k as i32, 1, 2))].id.clone()).or_insert(0u32) += 1;
            }
            for id in ["potluck", "linuxgroove"] {
                let n = count.get(id).copied().unwrap_or(0);
                assert!(n > 1_000, "{id} is picked on random walls: {n} of 10000");
            }
            assert!(!count.contains_key("potluck-small"), "the small one is only a fallback");
        });
    }

    #[test]
    fn a_chunk_tries_a_few_spots() {
        let per = (crate::world::CHUNK as f64).powi(3) / ONE_IN as f64;
        let all: Vec<u32> = (0..20_000).map(|i| tries(ONE_IN, hash(7, i, 0, 0))).collect();
        assert!(all.iter().all(|n| *n == per.floor() as u32 || *n == per.ceil() as u32), "{per:.2} a chunk, give or take one");
        let mean = all.iter().sum::<u32>() as f64 / all.len() as f64;
        assert!((mean - per).abs() < 0.02, "as many as one in ONE_IN of its positions: {mean:.3} for {per:.3}");
        assert_eq!(tries(1, 0), (crate::world::CHUNK as u32).pow(3), "one in one tries as many as there are");
    }

    #[test]
    fn the_wall_by_the_start_always_has_its_two_tags() {
        use crate::world::{places, CHUNK};
        for seed in [0u32, 1, 7, 12345] {
            let mut w = crate::world::generate(seed);
            let (fx, fz) = places::tag_wall_front();
            let spots = places::tag_wall_spots(w.top(fx, fz));
            assert_eq!(spots.len(), 2);
            for (id, want, face) in spots {
                let c = want.div_euclid(IVec3::splat(CHUNK));
                let found = place(&w, c);
                let tag = with(|r| r.tags.iter().position(|t| t.id == id).unwrap());
                assert!(found.iter().any(|t| t.at == want && t.n == face && t.tag == tag), "seed {seed}: no {id} at {want}");
                // it goes with its wall
                w.set(want + face, blocks::COBBLE);
                assert!(!place(&w, c).iter().any(|t| t.at == want), "a block in front takes it away");
                w.set(want + face, blocks::AIR);
            }
        }
    }

    #[test]
    fn a_tag_is_found_on_a_wall_and_goes_with_it() {
        // half a chunk of stone and half of air: a wall at x = 16 and nothing else
        let mut w = Voxels::empty(1);
        let o = IVec3::new(1024, 64, 1024);
        for x in 0..16 {
            for y in 0..32 {
                for z in 0..32 {
                    w.set(o + IVec3::new(x, y, z), blocks::COBBLE);
                }
            }
        }
        let c = IVec3::new(1024 / crate::world::CHUNK, 64 / crate::world::CHUNK, 1024 / crate::world::CHUNK);
        assert!(place(&w, c).len() <= 1, "tags are rare");
        let found = place_with(&w, c, 1).into_iter().find(|t| t.n == IVec3::X).map(|t| (c, t));
        let (c, t) = found.expect("a tag on some seed's wall");
        assert_eq!(t.n, IVec3::X, "it faces the air");
        let def = with(|r| r.tags[t.tag].clone());
        let r = right_of(t.n);
        for i in 0..def.width {
            for j in 0..def.height {
                let p = t.at + r * i + IVec3::Y * j;
                assert!(blocks::is_opaque(w.get(p.x, p.y, p.z)), "stone behind every part");
                assert_eq!(w.get(p.x + 1, p.y, p.z), AIR, "air in front of every part");
            }
        }
        // lit as its wall: most of the sky in the open, next to none once roofed and walled in
        let open = crate::mesh::tag_sky_alone(&w, &t);
        assert_eq!(open.len(), ((def.width + 1) * (def.height + 1)) as usize, "a corner each");
        assert!(open.iter().all(|s| *s > 0.4), "open air sees the sky: {open:?}");
        // a cave: rock all round a pocket of air in front of the wall (sky
        // light is looked for SKY_REACH blocks out, so a bigger hall counts
        // as open)
        let far = t.at + r * (def.width - 1) + IVec3::Y * (def.height - 1);
        let (lo, hi) = (t.at.min(far) - IVec3::new(0, 1, 1), t.at.max(far) + IVec3::new(4, 1, 1));
        for x in 0..44 {
            for y in -14..46 {
                for z in -14..46 {
                    let p = o + IVec3::new(x, y, z);
                    if p.x > t.at.x && !(p.cmpge(lo).all() && p.cmple(hi).all()) {
                        w.set(p, blocks::COBBLE);
                    }
                }
            }
        }
        assert!(place_with(&w, c, 1).contains(&t), "still a wall with air in front");
        let dark = crate::mesh::tag_sky_alone(&w, &t);
        assert!(dark.iter().all(|s| *s < 0.05), "a shut cave sees none: {dark:?}");
        let found = corners(&t);
        assert!(found.iter().all(|q| (q.x - (t.at.x as f32 + 1.0)).abs() < 1e-5), "the corners lie on the wall's face");
        // take the wall away and the tag goes with it
        let p = t.at;
        w.set(p, AIR);
        assert!(!place_with(&w, c, 1).contains(&t), "no wall, no tag");
    }
}
