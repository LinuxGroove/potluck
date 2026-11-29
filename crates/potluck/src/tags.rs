//! Tags: sprayed pictures on walls, found while exploring.
//!
//! A tag turns up on a flat, solid wall with open air in front of it, big
//! enough for the whole picture: a cave wall, a cliff, the inside of an old
//! working, now and then a long built wall. Where one is found is worked out from the seed and the blocks
//! alone (`place`), so every game sees the same ones, nothing is saved or
//! sent, and a tag goes when its wall does and returns with a new one.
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
pub const MAX_BLOCKS: i32 = 8;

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
        && t.weight >= 1
}

impl Registry {
    /// The tags that come with the game.
    pub fn base() -> Self {
        let file: File = toml::from_str(include_str!("../../../assets/tags/tags.toml")).expect("assets/tags/tags.toml");
        let mut r = Registry::default();
        for t in file.tag {
            assert!(allowed(&t) && t.owner.is_none(), "base tag {}", t.id);
            r.tags.push(t);
        }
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
        for nth in 0..tries(one_in, here) {
            // a spot in the chunk, and which way and which tag from the spot
            let h = hash(here, nth as i32, 0x51, 0x7e);
            let (x, y, z) = (o.x + (h % span) as i32, o.y + (h / span % span) as i32, o.z + (h / span / span % span) as i32);
            let k = hash(w.seed ^ 0x55aa, x, y, z);
            let tag = reg.pick(k);
            let t = &reg.tags[tag];
            let step = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X][(k >> 20) as usize & 3];
            let r = right_of(step);
            let at = IVec3::new(x, y, z);
            let far = at + r * (t.width - 1) + IVec3::Y * (t.height - 1);
            let inside = |p: IVec3| p.cmpge(o).all() && p.cmplt(o + n).all();
            if !inside(at) || !inside(far) {
                continue;
            }
            let wall = (0..t.width).all(|i| {
                (0..t.height).all(|j| {
                    let p = at + r * i + IVec3::Y * j;
                    blocks::is_opaque(w.get(p.x, p.y, p.z)) && w.get(p.x + step.x, p.y, p.z + step.z) == AIR
                })
            });
            if !wall {
                continue;
            }
            // never on top of another in the chunk
            let (lo, hi) = (at.min(far), at.max(far));
            let clash = out.iter().any(|q| {
                let qt = &reg.tags[q.tag];
                let qf = q.at + right_of(q.n) * (qt.width - 1) + IVec3::Y * (qt.height - 1);
                let (qlo, qhi) = (q.at.min(qf), q.at.max(qf));
                lo.cmple(qhi).all() && qlo.cmple(hi).all()
            });
            if !clash {
                out.push(Placed { at, n: step, tag });
            }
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
        TagDef { id: id.into(), name: id.into(), image: "linuxgroove.png".into(), width: 4, height: 2, weight: 9, owner: None }
    }

    #[test]
    fn the_house_tag_belongs_to_nobody_and_has_its_picture() {
        let r = Registry::base();
        assert!(r.tags.iter().any(|t| t.id == "linuxgroove"), "the LinuxGroove tag");
        for t in &r.tags {
            assert!(t.owner.is_none(), "{} is the house's, with no owner", t.id);
            assert!(embedded(&t.image).is_some(), "{}'s picture ships with the game", t.id);
            let img = image::load_from_memory(embedded(&t.image).unwrap()).unwrap();
            assert_eq!(img.width() * t.height as u32, img.height() * t.width as u32, "{}'s picture has its tag's shape, so its pixels stay square", t.id);
        }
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
        assert!(r.tags.iter().filter(|t| t.owner.is_none()).all(|t| t.id.starts_with("linuxgroove")), "the only tags without an owner are LinuxGroove's");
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
    fn a_chunk_tries_a_few_spots() {
        let per = (crate::world::CHUNK as f64).powi(3) / ONE_IN as f64;
        let all: Vec<u32> = (0..20_000).map(|i| tries(ONE_IN, hash(7, i, 0, 0))).collect();
        assert!(all.iter().all(|n| *n == per.floor() as u32 || *n == per.ceil() as u32), "{per:.2} a chunk, give or take one");
        let mean = all.iter().sum::<u32>() as f64 / all.len() as f64;
        assert!((mean - per).abs() < 0.02, "as many as one in ONE_IN of its positions: {mean:.3} for {per:.3}");
        assert_eq!(tries(1, 0), (crate::world::CHUNK as u32).pow(3), "one in one tries as many as there are");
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
