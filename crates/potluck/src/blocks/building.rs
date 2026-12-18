//! The game's last blocks, from `FIRST_MORE` to `GAME_BLOCKS`: concrete and terracotta in every color, glass panes
//! (clear and stained) and iron bars, ladders, blocks that hold things
//! (signs, flower pots, item frames and shelves: `holders`), banners in
//! every color, and a fence and a fence gate for every wood. Each set's place is fixed: add
//! sets at the end only, in the room left.

use super::*;

/// How many ids the game's last blocks have, from `FIRST_MORE`.
pub const MORE: usize = 256;

/// Concrete in each of `COLORS`, then terracotta fired in each.
pub const CONCRETE: BlockId = FIRST_MORE;
pub const COLORED_TERRACOTTA: BlockId = FIRST_MORE + 16;
/// A pane of clear glass, iron bars, then a stained pane in each color.
pub const GLASS_PANE: BlockId = FIRST_MORE + 32;
pub const IRON_BARS: BlockId = FIRST_MORE + 33;
pub const STAINED_PANE: BlockId = FIRST_MORE + 34;
/// A ladder facing each of `QUARTERS`, against the wall that way.
pub const LADDER: BlockId = FIRST_MORE + 50;
/// Blocks that hold things (`holders`): a sign on a post and one on a
/// wall, each facing every way, a flower pot, then an item frame and a
/// shelf against a wall each way.
pub const SIGN: BlockId = FIRST_MORE + 54;
pub const WALL_SIGN: BlockId = FIRST_MORE + 58;
pub const FLOWER_POT: BlockId = FIRST_MORE + 62;
pub const ITEM_FRAME: BlockId = FIRST_MORE + 64;
pub const SHELF: BlockId = FIRST_MORE + 68;
/// Banners: in each color, one facing each way.
pub const FIRST_BANNER: BlockId = FIRST_MORE + 72;
/// The fences of the woods after oak (whose fence is `FENCE`), one each.
pub const FIRST_FENCE: BlockId = FIRST_MORE + 136;
/// Fence gates, eight for each wood: shut then open, facing each way.
pub const FIRST_GATE: BlockId = FIRST_MORE + 148;
/// A torch on the side of a block, facing each of `QUARTERS`: leaning out
/// from the wall to the north, turned `q` (it carries as `TORCH`).
pub const WALL_TORCH: BlockId = FIRST_MORE + 252;
/// How many woods there's room for the fences and gates of.
pub const FENCE_WOODS: usize = 13;

/// Each wood in `DOORS`' order: its planks and its log.
pub const WOODS: [(BlockId, BlockId); 11] = [
    (PLANKS, LOG),
    (BIRCH_PLANKS, BIRCH),
    (PINE_PLANKS, PINE_LOG),
    (MAPLE_PLANKS, MAPLE_LOG),
    (WILLOW_PLANKS, WILLOW_LOG),
    (PALM_PLANKS, PALM_LOG),
    (REDWOOD_PLANKS, REDWOOD_LOG),
    (MAHOGANY_PLANKS, MAHOGANY_LOG),
    (CYPRESS_PLANKS, CYPRESS_LOG),
    (PLUM_PLANKS, PLUM_LOG),
    (DUSKWOOD_PLANKS, DUSKWOOD_LOG),
];

const _: () = assert!(WOODS.len() == DOORS.len() && DOORS.len() <= FENCE_WOODS);
const _: () = assert!(FIRST_FENCE + FENCE_WOODS as BlockId - 1 <= FIRST_GATE);
const _: () = assert!(FIRST_GATE as usize + FENCE_WOODS * 8 <= FIRST_MORE as usize + MORE);
const _: () = assert!(FIRST_BANNER as usize + COLORS.len() * 4 <= FIRST_FENCE as usize);
const _: () = assert!(FIRST_GATE as usize + FENCE_WOODS * 8 <= WALL_TORCH as usize && WALL_TORCH as usize + 4 <= FIRST_MORE as usize + MORE);
const _: () = assert!(LADDER + 4 <= SIGN && SHELF + 4 <= FIRST_BANNER);

/// A wood's fence (an index into `DOORS`).
pub fn fence_id(wood: usize) -> BlockId {
    if wood == 0 { FENCE } else { FIRST_FENCE + wood as BlockId - 1 }
}

/// Whether a block is a fence, of any wood: fences join each other, and
/// nothing steps up onto one.
pub fn is_fence(id: BlockId) -> bool {
    id == FENCE || (FIRST_FENCE..FIRST_FENCE + WOODS.len() as BlockId - 1).contains(&id)
}

/// The id of a wood's fence gate, open or shut, facing `q`.
pub fn gate_id(wood: usize, open: bool, q: u8) -> BlockId {
    FIRST_GATE + wood as BlockId * 8 + open as BlockId * 4 + q as BlockId % 4
}

/// A fence gate's wood, whether it's open, and which way it faces: one
/// facing north or south runs east to west.
pub fn gate(id: BlockId) -> Option<(usize, bool, u8)> {
    if !(FIRST_GATE..FIRST_GATE + WOODS.len() as BlockId * 8).contains(&id) {
        return None;
    }
    let i = id - FIRST_GATE;
    Some(((i / 8) as usize, i % 8 >= 4, (i % 4) as u8))
}

/// Whether a block is a pane: glass, stained glass or iron bars.
pub fn is_pane(id: BlockId) -> bool {
    id == GLASS_PANE || id == IRON_BARS || is_stained_pane(id)
}

/// Whether a block is a stained glass pane, drawn see-through in its color.
pub fn is_stained_pane(id: BlockId) -> bool {
    (STAINED_PANE..STAINED_PANE + COLORS.len() as BlockId).contains(&id)
}

/// A banner's id: a color (an index into `COLORS`), facing `q`.
pub fn banner_id(color: usize, q: u8) -> BlockId {
    FIRST_BANNER + color as BlockId * 4 + q as BlockId % 4
}

/// Whether a block is a ladder (of any of its four turns).
pub fn is_ladder(id: BlockId) -> bool {
    (LADDER..LADDER + 4).contains(&id)
}

/// Which way a wall torch faces (`WALL_TORCH`'s turn), if it is one.
pub fn wall_torch_turn(id: BlockId) -> Option<u8> {
    (WALL_TORCH..WALL_TORCH + 4).contains(&id).then(|| (id - WALL_TORCH) as u8)
}

/// Which way a wall torch of turn `q` leans out from its wall: north's
/// leans south, and so on round.
pub fn wall_torch_lean(q: u8) -> IVec3 {
    [IVec3::Z, IVec3::NEG_X, IVec3::NEG_Z, IVec3::X][q as usize % 4]
}

/// The block a wall torch at `at` hangs on, if `id` is one.
pub fn wall_torch_support(id: BlockId, at: IVec3) -> Option<IVec3> {
    wall_torch_turn(id).map(|q| at - wall_torch_lean(q))
}

/// Whether a block is climbed rather than walked through: ladders and vines.
pub fn is_climbable(id: BlockId) -> bool {
    id == VINES || (LADDER..LADDER + 4).contains(&id)
}

/// Whether a block is one of the colors of concrete, terracotta, stained
/// panes or banners (for the Colors page of Blocks).
pub fn is_colored_more(id: BlockId) -> bool {
    (CONCRETE..COLORED_TERRACOTTA + COLORS.len() as BlockId).contains(&id) || is_stained_pane(id) || (FIRST_BANNER..FIRST_BANNER + COLORS.len() as BlockId * 4).contains(&id)
}

/// Whether a fence, pane or wall reaches toward `n`, its neighbour that
/// way (`d`, an index into `SIDES`), when it isn't the same block or a
/// full one: fences join fences of any wood and gates across their line,
/// panes join panes and bars, and walls join walls of any stone.
pub(super) fn joins(id: BlockId, n: BlockId, d: usize) -> bool {
    if is_fence(id) {
        return is_fence(n) || gate(n).is_some_and(|(_, _, q)| (q % 2 == 0) == (d < 2));
    }
    if is_pane(id) {
        return is_pane(n);
    }
    matches!(form(id), Some((_, Form::Wall))) && matches!(form(n), Some((_, Form::Wall)))
}

// a pane is a sheet two sixteenths thick through the middle, reaching out
// to what it joins; standing alone it's a post. Its arms meet in the
// middle, so each side of a straight run shows the whole tile
const PANE_BOXES: &[Cuboid] = &[
    bx([7, 0, 7], [9, 16, 9]),
    bx([8, 0, 7], [16, 16, 9]).when(When::Joins(0)),
    bx([0, 0, 7], [8, 16, 9]).when(When::Joins(1)),
    bx([7, 0, 8], [9, 16, 16]).when(When::Joins(4)),
    bx([7, 0, 0], [9, 16, 8]).when(When::Joins(5)),
];

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn boxes(v: Vec<Cuboid>) -> &'static [Cuboid] {
    Box::leak(v.into_boxed_slice())
}

/// A block that faces `q`, as the `q` turn of the block `base`.
fn facing_from(b: Block, base: BlockId, q: u8) -> Block {
    Block { turn_of: base, quarter: q, ..b }
}

/// A ladder against the north side of its block: two rails and four rungs.
fn ladder(q: u8) -> Block {
    let wood = ["planks"; 3];
    let mut v = vec![bx([2, 0, 0], [4, 16, 2]).tex(wood), bx([12, 0, 0], [14, 16, 2]).tex(wood)];
    for y in [2, 6, 10, 14] {
        v.push(bx([4, y, 0], [12, y + 1, 1]).tex(wood));
    }
    let model = boxes(v.iter().map(|c| turn_box(*c, q)).collect());
    facing_from(m("Ladder", ["planks", "ladder", "planks"], model, false, 0.4), LADDER, q)
}

/// A banner on a pole, its cloth across the block east to west (facing
/// north or south), turned `q`.
fn banner(color: usize, q: u8) -> Block {
    let (stem, key) = COLORS[color];
    let wool = wool_tile(key);
    let pole = ["log_top", "log_side", "log_top"];
    let v = [
        bx([7, 0, 7], [9, 16, 9]).tex(pole),
        bx([1, 14, 8], [15, 15, 10]).tex(["planks"; 3]),
        // the cloth shows the banner's picture, which is its icon too
        bx([2, 2, 9], [14, 14, 10]),
    ];
    let model = boxes(v.iter().map(|c| turn_box(*c, q)).collect());
    let picture = leak(format!("banner_{key}"));
    facing_from(m(leak(format!("{stem} banner")), [wool, picture, wool], model, false, 0.3), banner_id(color, 0), q)
}

/// A wood's fence: oak's, with that wood's planks and the top of its log.
fn fence(wood: usize) -> Block {
    let (stem, key) = DOORS[wood];
    let (planks, log) = WOODS[wood];
    let (top, post) = (BLOCKS[planks as usize].faces[0], BLOCKS[log as usize].faces[0]);
    let mut v = FENCE_BOXES.to_vec();
    v[0] = v[0].tex([post, "", post]);
    m(leak(format!("{stem} fence")), [top, leak(format!("fence_{key}")), top], boxes(v), true, 0.6)
}

/// A wood's fence gate, shut or open, facing `q`: two posts with a pair of
/// rails between them that swing away from whoever put it down.
fn fence_gate(wood: usize, open: bool, q: u8) -> Block {
    let (stem, key) = DOORS[wood];
    let (planks, log) = WOODS[wood];
    let top = BLOCKS[planks as usize].faces[0];
    let side = BLOCKS[log as usize].faces[1];
    let post = [BLOCKS[log as usize].faces[0], side, BLOCKS[log as usize].faces[0]];
    let board = [top; 3];
    let mut v = vec![bx([0, 5, 7], [2, 16, 9]).tex(post), bx([14, 5, 7], [16, 16, 9]).tex(post)];
    if open {
        for x in [0, 14] {
            v.push(bx([x, 6, 1], [x + 2, 9, 7]).tex(board));
            v.push(bx([x, 12, 1], [x + 2, 15, 7]).tex(board));
            v.push(bx([x, 9, 1], [x + 2, 12, 3]).tex(board));
        }
    } else {
        v.push(bx([2, 6, 7], [14, 9, 9]).tex(board));
        v.push(bx([2, 12, 7], [14, 15, 9]).tex(board));
        v.push(bx([6, 9, 7], [10, 12, 9]).tex(board));
    }
    let model = boxes(v.iter().map(|c| turn_box(*c, q)).collect());
    let name = if wood == 0 { "Fence gate" } else { leak(format!("{stem} fence gate")) };
    let base = gate_id(wood, false, 0);
    Block { carried: if open { base } else { 0 }, ..facing_from(m(name, [top, leak(format!("gate_{key}")), top], model, !open, 0.6), base, q) }
}

/// A sign: on a post, its board across the block, or on the wall to the
/// north, its writing on the south (turned `q`). Both carry as the sign.
fn sign(wall: bool, q: u8) -> Block {
    let wood = ["planks"; 3];
    let v = if wall {
        vec![bx([1, 4, 0], [15, 12, 2]).tex(wood)]
    } else {
        vec![bx([7, 0, 7], [9, 8, 9]).tex(["log_top", "log_side", "log_top"]), bx([1, 8, 7], [15, 15, 9]).tex(wood)]
    };
    let model = boxes(v.iter().map(|c| turn_box(*c, q)).collect());
    let base = if wall { WALL_SIGN } else { SIGN };
    Block { carried: if wall { SIGN } else { 0 }, ..facing_from(m("Sign", ["planks", "sign", "planks"], model, false, 0.5), base, q) }
}

/// A torch on the wall to the north: a stick stepping out and up from it
/// (boxes can't tilt, so it climbs in steps of a pixel), the flame on its
/// top, turned `q`.
fn wall_torch(q: u8) -> Block {
    let stick = ["torch_top", "torch", "torch_top"];
    let mut v = vec![];
    for (y0, y1, z0, z1) in [(2, 5, 0, 2), (4, 7, 1, 3), (6, 9, 2, 4), (8, 11, 3, 5), (10, 12, 4, 6)] {
        v.push(bx([7, y0, z0], [9, y1, z1]).tex(stick));
    }
    v.push(bx([7, 11, 5], [9, 15, 7]).tex(["flame"; 3]).glow());
    let model = boxes(v.iter().map(|c| turn_box(*c, q)).collect());
    Block { carried: TORCH, light: true, ..facing_from(m("Torch", ["torch_top", "torch", "torch_top"], model, false, 0.0), WALL_TORCH, q) }
}

/// A clay flower pot with earth in its top; what's planted in it is drawn
/// over it (`holders`).
fn flower_pot() -> Block {
    let model = boxes(vec![bx([5, 0, 5], [11, 6, 11]).tex(["dirt", "terracotta", "terracotta"])]);
    m("Flower pot", ["dirt", "flower_pot", "terracotta"], model, false, 0.2)
}

/// An item frame on the wall to the north: a board a pixel deep in its
/// own picture (wood round leather), turned `q`.
fn item_frame(q: u8) -> Block {
    let model = boxes(vec![turn_box(bx([2, 2, 0], [14, 14, 1]), q)]);
    facing_from(m("Item frame", ["planks", "item_frame", "planks"], model, false, 0.3), ITEM_FRAME, q)
}

/// A shelf on the wall to the north: a board on two brackets, turned `q`.
fn shelf(q: u8) -> Block {
    let wood = ["planks"; 3];
    let v = [bx([0, 5, 0], [16, 7, 8]).tex(wood), bx([2, 1, 0], [4, 5, 6]).tex(wood), bx([12, 1, 0], [14, 5, 6]).tex(wood)];
    let model = boxes(v.iter().map(|c| turn_box(*c, q)).collect());
    facing_from(m("Shelf", ["planks", "shelf", "planks"], model, false, 0.6), SHELF, q)
}

/// The game's last blocks, by id less `FIRST_MORE`.
pub(super) fn more_set() -> Vec<Option<Block>> {
    let mut v: Vec<Option<Block>> = (0..MORE).map(|_| None).collect();
    let mut put = |id: BlockId, b: Block| v[(id - FIRST_MORE) as usize] = Some(b);
    for (i, (stem, key)) in COLORS.iter().enumerate() {
        let i = i as BlockId;
        let concrete = leak(format!("concrete_{key}"));
        put(CONCRETE + i, b(leak(format!("{stem} concrete")), [concrete; 3], Shape::Solid, 1.6));
        let fired = leak(format!("terracotta_{key}"));
        put(COLORED_TERRACOTTA + i, b(leak(format!("{stem} terracotta")), [fired; 3], Shape::Solid, 1.1));
        let glass = leak(format!("glass_{key}"));
        put(STAINED_PANE + i, m(leak(format!("{stem} stained glass pane")), [glass; 3], PANE_BOXES, true, 0.3));
    }
    put(GLASS_PANE, m("Glass pane", ["glass"; 3], PANE_BOXES, true, 0.3));
    put(IRON_BARS, m("Iron bars", ["iron_bars"; 3], PANE_BOXES, true, 1.5));
    put(FLOWER_POT, flower_pot());
    for q in 0..4 {
        put(LADDER + q as BlockId, ladder(q));
        put(WALL_TORCH + q as BlockId, wall_torch(q));
        put(SIGN + q as BlockId, sign(false, q));
        put(WALL_SIGN + q as BlockId, sign(true, q));
        put(ITEM_FRAME + q as BlockId, item_frame(q));
        put(SHELF + q as BlockId, shelf(q));
        for color in 0..COLORS.len() {
            put(banner_id(color, q), banner(color, q));
        }
    }
    for wood in 0..WOODS.len() {
        if wood > 0 {
            put(fence_id(wood), fence(wood));
        }
        for q in 0..4 {
            for open in [false, true] {
                put(gate_id(wood, open, q), fence_gate(wood, open, q));
            }
        }
    }
    v
}
