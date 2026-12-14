//! What a block's hit boxes are: the part of the cell that's really there.
//! The box you aim at, the box that stops a body and the box F4 draws are all
//! these, so a flower is a thin stalk and a fence is its posts and rails.

use bevy::prelude::*;

use super::*;
use super::Cuboid;

/// How tall a fence or wall stands for bodies: nothing jumps over one.
pub const TALL: f32 = 1.5;

/// A box in block units, from its low corner to its high corner.
pub type Box3 = (Vec3, Vec3);

/// The box of a plant (`Shape::Cross`) as half width and height: bodies
/// don't bump into plants, but what you aim at is the plant, not the cell.
pub fn plant_size(id: BlockId) -> (f32, f32) {
    let name = block(id).name.to_ascii_lowercase();
    let has = |w: &str| name.contains(w);
    if is_water(id) && !has("lily") {
        // kelp, sea grass and coral branches fill their cell upward
        return (0.35, 1.0);
    }
    if has("lily") {
        return (0.45, 0.1);
    }
    if has("vines") || has("hanging") {
        return (0.45, 1.0);
    }
    if has("mushroom") || has("glowcap") || has("clover") {
        return (0.2, 0.4);
    }
    if has("reeds") || has("bluebells") || has("lavender") || has("wheat") || has("heather") {
        return (0.3, 0.9);
    }
    if has("grass") || has("fern") || has("bush") || has("carrots") {
        return (0.4, 0.75);
    }
    // flowers
    (0.25, 0.65)
}

/// The boxes of a block that you can aim at, in block units, given what is
/// beside it (indices into `SIDES`). Full blocks give the whole cell.
pub fn select_boxes(id: BlockId, next: impl Fn(usize) -> BlockId) -> Vec<Box3> {
    let b = block(id);
    match b.shape {
        Shape::Cross => {
            let (h, tall) = plant_size(id);
            // a hanging plant hangs from the top of its cell
            let y0 = if b.name.to_ascii_lowercase().contains("hanging") { 1.0 - tall } else { 0.0 };
            vec![(Vec3::new(0.5 - h, y0, 0.5 - h), Vec3::new(0.5 + h, y0 + tall, 0.5 + h))]
        }
        Shape::Model => {
            let v: Vec<Box3> = b.model.iter().filter(|c| c.when.holds(id, &next)).map(|c| corner(c)).collect();
            if v.is_empty() { vec![(Vec3::ZERO, Vec3::ONE)] } else { v }
        }
        _ => vec![(Vec3::ZERO, Vec3::ONE)],
    }
}

/// The boxes that stop a body (`Collide::Boxes`), in block units; fences and
/// walls stand `TALL` so nothing hops over them.
pub fn collide_boxes(id: BlockId, next: impl Fn(usize) -> BlockId) -> Vec<Box3> {
    let tall = is_fence(id) || matches!(form(id), Some((_, Form::Wall))) || gate(id).is_some_and(|(_, open, _)| !open);
    block(id)
        .model
        .iter()
        .filter(|c| c.when.holds(id, &next))
        .map(|c| {
            let (mut lo, mut hi) = corner(c);
            // rails and panels stop a body from the ground up, too
            if tall && hi.y >= 0.5 {
                lo.y = lo.y.min(0.0);
                hi.y = TALL;
            }
            (lo, hi)
        })
        .collect()
}

fn corner(c: &Cuboid) -> Box3 {
    (Vec3::from(c.from.map(|v| v as f32 / 16.0)), Vec3::from(c.to.map(|v| v as f32 / 16.0)))
}

/// Where a ray from `from` (in the block's own units) along `dir` first
/// enters a box within `reach`: how far, and the normal of the face it came
/// through (zero when it starts inside).
pub fn ray_box(b: Box3, from: Vec3, dir: Vec3, reach: f32) -> Option<(f32, IVec3)> {
    let mut near = f32::MIN;
    let mut far = f32::MAX;
    let mut normal = IVec3::ZERO;
    for i in 0..3 {
        if dir[i].abs() < 1e-9 {
            if from[i] < b.0[i] || from[i] > b.1[i] {
                return None;
            }
            continue;
        }
        let (mut t0, mut t1) = ((b.0[i] - from[i]) / dir[i], (b.1[i] - from[i]) / dir[i]);
        let n = -(dir[i].signum() as i32);
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        if t0 > near {
            near = t0;
            normal = IVec3::ZERO;
            normal[i] = n;
        }
        far = far.min(t1);
        if near > far {
            return None;
        }
    }
    if far < 0.0 || near > reach {
        return None;
    }
    if near < 0.0 {
        return Some((0.0, IVec3::ZERO));
    }
    Some((near, normal))
}
