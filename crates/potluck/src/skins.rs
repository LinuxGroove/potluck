//! Players' skins: how a player looks to everyone else, to themselves from
//! behind, and in the mirror while they choose (`Screen::Look`). A skin is
//! named by where it comes from and which one it is (`SkinId`). Today
//! there are the game's own four looks (`LOOKS`), people of boxes in their
//! own clothes; the names leave room for skins players upload and skins
//! made for them, which docs/skins.md plans. (Not the painted textures each
//! part wears: those are `textures::skins`.)
//!
//! Every look keeps the parts armor hangs on (`worn`) and the right hand
//! things are held in (`held`) by the same names and in the same places,
//! and adds its own hair, faces and clothes round them.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::creatures::Part;

/// Where a skin comes from.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// One of the game's own looks, by its key in `LOOKS`.
    #[default]
    Builtin,
    /// A picture a player made and uploaded (not yet: docs/skins.md).
    Uploaded,
    /// A picture made for a player (not yet: docs/skins.md).
    Generated,
    /// Somewhere a newer game knows and this one doesn't.
    #[serde(other)]
    Unknown,
}

/// A player's skin, as settings keep it and games tell each other: where
/// it comes from and which one. A built-in look's id is its key
/// ("rambler"); an uploaded or generated skin's will be the SHA-256 of its
/// picture, so any game can fetch it and check what it got.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SkinId {
    #[serde(default)]
    pub source: Source,
    pub id: String,
}

/// The longest id a game passes on: a SHA-256 in hex, with room to spare.
const LONGEST: usize = 72;

impl SkinId {
    pub fn builtin(key: &str) -> Self {
        Self { source: Source::Builtin, id: key.to_string() }
    }

    /// What a host keeps of the skin a player says they wear: none for an
    /// id that's too long or has more than letters, digits, `-` and `_`,
    /// and only the game's own looks for a player under 13 (who never
    /// uploads, docs/skins.md).
    pub fn cleaned(self, young: bool) -> Option<SkinId> {
        let fine = !self.id.is_empty() && self.id.len() <= LONGEST && self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        (fine && (!young || self.source == Source::Builtin)).then_some(self)
    }

    /// The look this skin draws as: a built-in one by its key. Anything
    /// this game can't draw (yet) draws as the look `pick(fallback)` gives.
    /// Only the game's own looks draw today, so younger players see nothing
    /// else; when uploads come, this is where their games skip them.
    pub fn look(&self, fallback: u64) -> &'static Look {
        match self.source {
            Source::Builtin => by_key(&self.id).unwrap_or_else(|| pick(fallback)),
            Source::Uploaded | Source::Generated | Source::Unknown => pick(fallback),
        }
    }
}

/// The look a player wears who hasn't chosen one, or whose skin can't be
/// drawn: one of the four, the same on every game for the same number.
pub fn pick(n: u64) -> &'static Look {
    let h = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    &LOOKS[(h >> 32) as usize % LOOKS.len()]
}

/// A number for picking a look from this device's id (its first 16 hex
/// digits), so a player who never chose keeps the same one.
pub fn device_number(device: &str) -> u64 {
    u64::from_str_radix(&device.chars().take(16).collect::<String>(), 16).unwrap_or(0)
}

pub fn by_key(key: &str) -> Option<&'static Look> {
    LOOKS.iter().find(|l| l.key == key)
}

/// One of the game's own looks.
pub struct Look {
    /// What settings keep and games send (`SkinId::id`): never changes.
    pub key: &'static str,
    /// What the picker calls it.
    pub name: &'static str,
    dress: fn() -> Vec<Part>,
}

impl Look {
    /// A person's parts in this look, feet at the origin, facing -z; legs,
    /// arms and everything on them are marked `leg`, to swing.
    pub fn parts(&self) -> Vec<Part> {
        (self.dress)()
    }

    pub fn skin(&self) -> SkinId {
        SkinId::builtin(self.key)
    }
}

/// The game's own looks, in the picker's order: two read as men (short
/// hair and a scarf; a beard and overalls) and two as women (long hair
/// with a flower; a ponytail and a striped top). The picker names them by
/// what they wear.
pub static LOOKS: [Look; 4] = [
    Look { key: "rambler", name: "Rambler", dress: rambler },
    Look { key: "tinker", name: "Tinker", dress: tinker },
    Look { key: "gardener", name: "Gardener", dress: gardener },
    Look { key: "skipper", name: "Skipper", dress: skipper },
];

// ---------- dressing people ----------

/// Broad shoulders and arms, or slim ones. Either way the parts armor
/// hangs on keep their names, and the hips, head and legs their places.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Build {
    Broad,
    Slim,
}

/// A body's sizes: the chest's width and depth, the arms' width and depth
/// and how far out they hang, and the hands.
struct Frame {
    chest: [f32; 2],
    arm: [f32; 2],
    out: f32,
    hand: [f32; 3],
}

impl Build {
    fn frame(self) -> Frame {
        match self {
            Build::Broad => Frame { chest: [0.54, 0.3], arm: [0.18, 0.2], out: 0.375, hand: [0.16, 0.16, 0.18] },
            Build::Slim => Frame { chest: [0.5, 0.28], arm: [0.15, 0.18], out: 0.34, hand: [0.13, 0.15, 0.15] },
        }
    }
}

/// A look's colours, in sRGB.
struct Colours {
    skin: [f32; 3],
    hair: [f32; 3],
    /// The middle of the eyes.
    iris: [f32; 3],
    mouth: [f32; 3],
    shirt: [f32; 3],
    sleeves: [f32; 3],
    trousers: [f32; 3],
    belt: [f32; 3],
    shoes: [f32; 3],
}

const HEAD_Y: f32 = 1.7;
/// The front of the face (people face -z).
const FRONT: f32 = -0.21;
/// The parts on the face sit just in front of it.
const ON_FACE: f32 = -0.215;

fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| (v * k).min(1.0))
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// A person being dressed, part by part.
struct Dress {
    parts: Vec<Part>,
    frame: Frame,
}

impl Dress {
    fn part(&mut self, name: &str, size: [f32; 3], at: [f32; 3], color: [f32; 3], leg: bool) {
        self.parts.push(Part {
            name: name.into(),
            size: Vec3::from_array(size),
            at: Vec3::from_array(at),
            color,
            leg,
            head: false,
            glow: false,
            light: 0.0,
            paint: None,
        });
    }

    /// Still parts (hair, faces, the chest's clothes).
    fn add(&mut self, name: &str, size: [f32; 3], at: [f32; 3], color: [f32; 3]) {
        self.part(name, size, at, color, false);
    }

    /// The same part on both sides, `at` on the right (+x).
    fn pair(&mut self, name: &str, size: [f32; 3], at: [f32; 3], color: [f32; 3], leg: bool) {
        for side in [1.0, -1.0] {
            self.part(name, size, [at[0] * side, at[1], at[2]], color, leg);
        }
    }

    /// Something round each arm (a cuff, a stripe), swinging with it.
    fn round_arms(&mut self, name: &str, tall: f32, y: f32, color: [f32; 3]) {
        let (arm, out) = (self.frame.arm, self.frame.out);
        self.pair(name, [arm[0] + 0.01, tall, arm[1] + 0.01], [out, y, 0.0], color, true);
    }

    /// Something round the chest (a stripe), a little bigger than it.
    fn round_chest(&mut self, name: &str, tall: f32, y: f32, color: [f32; 3]) {
        let c = self.frame.chest;
        self.add(name, [c[0] + 0.008, tall, c[1] + 0.008], [0.0, y, 0.0], color);
    }

    /// On the front of the chest, `x` across and `y` up.
    fn on_chest(&mut self, name: &str, size: [f32; 2], x: f32, y: f32, color: [f32; 3]) {
        let z = -self.frame.chest[1] / 2.0 - 0.01;
        self.add(name, [size[0], size[1], 0.022], [x, y, z], color);
    }

    /// On the back of the chest.
    fn on_back(&mut self, name: &str, size: [f32; 2], x: f32, y: f32, color: [f32; 3]) {
        let z = self.frame.chest[1] / 2.0 + 0.01;
        self.add(name, [size[0], size[1], 0.022], [x, y, z], color);
    }

    /// On the face, `x` across from the middle and `y` up from the ground.
    fn on_face(&mut self, name: &str, size: [f32; 2], x: f32, y: f32, color: [f32; 3]) {
        self.add(name, [size[0], size[1], 0.02], [x, y, ON_FACE], color);
    }
}

/// The body every look starts from: legs, shoes, arms, hands, the chest,
/// a belt, the head and its face (eyes, brows, a mouth), named as `worn`
/// and `held` look for them.
fn body(build: Build, c: &Colours) -> Dress {
    let f = build.frame();
    let (chest, arm, out, hand) = (f.chest, f.arm, f.out, f.hand);
    let mut d = Dress { parts: vec![], frame: f };
    d.pair("leg cloth", [0.25, 0.8, 0.27], [0.13, 0.4, 0.0], c.trousers, true);
    d.pair("shoe", [0.26, 0.12, 0.32], [0.13, 0.06, -0.025], c.shoes, true);
    d.pair("sleeve cloth", [arm[0], 0.5, arm[1]], [out, 1.22, 0.0], c.sleeves, true);
    d.pair("hand", hand, [out, 0.97 - hand[1] / 2.0, 0.0], c.skin, true);
    d.add("shirt cloth", [chest[0], 0.68, chest[1]], [0.0, 1.14, 0.0], c.shirt);
    d.add("belt", [chest[0] + 0.015, 0.07, chest[1] + 0.01], [0.0, 0.84, 0.0], c.belt);
    d.add("face", [0.44, 0.44, 0.42], [0.0, HEAD_Y, 0.0], c.skin);
    d.pair("eye", [0.1, 0.07, 0.02], [0.1, 1.74, ON_FACE], [0.95, 0.95, 0.92], false);
    d.pair("pupil", [0.05, 0.07, 0.02], [0.08, 1.74, ON_FACE - 0.01], c.iris, false);
    d.pair("brow", [0.12, 0.028, 0.02], [0.1, 1.8, ON_FACE], mul(c.hair, 0.8), false);
    d.on_face("face", [0.13, 0.03], 0.0, 1.6, c.mouth);
    d
}

/// Lashes over the eyes, flicked out at the ends.
fn lashes(d: &mut Dress) {
    let dark = [0.09, 0.07, 0.06];
    d.pair("lash", [0.12, 0.02, 0.02], [0.1, 1.78, ON_FACE - 0.008], dark, false);
    d.pair("lash", [0.03, 0.03, 0.02], [0.165, 1.79, ON_FACE - 0.008], dark, false);
}

/// Soft colour on the cheeks.
fn blush(d: &mut Dress, skin: [f32; 3]) {
    d.pair("blush face", [0.08, 0.04, 0.012], [0.15, 1.655, FRONT - 0.003], mix(skin, [0.95, 0.5, 0.52], 0.35), false);
}

/// The crown of the head and the hair down the back of it, which every
/// look has (`back` is how far down it goes).
fn crown(d: &mut Dress, hair: [f32; 3], back: f32) {
    d.add("hair", [0.47, 0.12, 0.45], [0.0, 1.94, 0.01], hair);
    d.add("hair", [0.47, back, 0.1], [0.0, 1.95 - back / 2.0, 0.2], hair);
}

/// Short tousled red-brown hair, a green field jacket over a cream shirt,
/// a rust scarf, tan trousers and brown boots.
fn rambler() -> Vec<Part> {
    let c = Colours {
        skin: [0.95, 0.79, 0.68],
        hair: [0.55, 0.27, 0.13],
        iris: [0.26, 0.38, 0.22],
        mouth: [0.68, 0.42, 0.36],
        shirt: [0.3, 0.45, 0.3],
        sleeves: [0.27, 0.41, 0.27],
        trousers: [0.66, 0.55, 0.38],
        belt: [0.33, 0.21, 0.12],
        shoes: [0.36, 0.22, 0.13],
    };
    let mut d = body(Build::Broad, &c);
    crown(&mut d, c.hair, 0.3);
    d.add("hair", [0.47, 0.08, 0.04], [0.0, 1.86, -0.215], c.hair);
    // a lock over one brow, and sideburns
    d.add("hair", [0.17, 0.06, 0.04], [0.11, 1.83, -0.219], c.hair);
    d.pair("hair", [0.04, 0.17, 0.1], [0.225, 1.8, -0.03], c.hair, false);
    // the shirt down the open front, and the jacket's pockets
    d.on_chest("undershirt cloth", [0.12, 0.5], 0.0, 1.2, [0.9, 0.86, 0.76]);
    d.on_chest("pocket cloth", [0.13, 0.09], 0.15, 1.0, mul(c.shirt, 0.8));
    d.on_chest("pocket cloth", [0.13, 0.09], -0.15, 1.0, mul(c.shirt, 0.8));
    // the scarf round the neck, one end down the front
    let scarf = [0.72, 0.26, 0.18];
    d.add("scarf", [0.5, 0.1, 0.36], [0.0, 1.46, 0.0], scarf);
    d.add("scarf", [0.1, 0.26, 0.03], [-0.13, 1.3, -0.168], scarf);
    d.add("scarf", [0.1, 0.03, 0.035], [-0.13, 1.16, -0.168], mul(scarf, 0.75));
    d.parts
}

/// Cropped black hair and a full beard, denim overalls over a mustard
/// shirt with its sleeves rolled, and dark work boots.
fn tinker() -> Vec<Part> {
    let denim = [0.24, 0.35, 0.55];
    let c = Colours {
        skin: [0.42, 0.28, 0.19],
        hair: [0.09, 0.07, 0.06],
        iris: [0.12, 0.08, 0.05],
        mouth: [0.3, 0.18, 0.14],
        shirt: [0.86, 0.66, 0.25],
        sleeves: [0.82, 0.62, 0.23],
        trousers: denim,
        belt: mul(denim, 0.85),
        shoes: [0.19, 0.17, 0.16],
    };
    let mut d = body(Build::Broad, &c);
    // thicker brows
    d.pair("brow", [0.13, 0.036, 0.022], [0.1, 1.8, ON_FACE - 0.002], mul(c.hair, 0.9), false);
    d.add("hair", [0.47, 0.1, 0.45], [0.0, 1.93, 0.01], c.hair);
    d.add("hair", [0.47, 0.26, 0.08], [0.0, 1.79, 0.2], c.hair);
    d.add("hair", [0.47, 0.04, 0.03], [0.0, 1.875, -0.214], c.hair);
    // the beard: round the jaw, under the chin and a moustache over the mouth
    let beard = mul(c.hair, 1.25);
    d.add("beard", [0.44, 0.13, 0.05], [0.0, 1.545, -0.225], beard);
    d.pair("beard", [0.05, 0.2, 0.26], [0.228, 1.6, -0.06], beard, false);
    d.add("beard", [0.44, 0.05, 0.3], [0.0, 1.47, -0.07], beard);
    d.add("moustache beard", [0.22, 0.045, 0.035], [0.0, 1.63, -0.228], beard);
    // the overalls' bib, its pocket and brass buttons, and the straps
    d.on_chest("bib cloth", [0.34, 0.32], 0.0, 1.03, denim);
    d.add("pocket cloth", [0.14, 0.1, 0.02], [0.0, 1.07, -0.176], mul(denim, 0.82));
    d.on_chest("strap", [0.06, 0.29], 0.12, 1.335, denim);
    d.on_chest("strap", [0.06, 0.29], -0.12, 1.335, denim);
    d.on_back("strap", [0.06, 0.6], 0.12, 1.18, denim);
    d.on_back("strap", [0.06, 0.6], -0.12, 1.18, denim);
    d.pair("button", [0.045, 0.045, 0.02], [0.12, 1.17, -0.178], [0.85, 0.68, 0.3], false);
    // rolled sleeves
    d.round_arms("cuff cloth", 0.06, 1.06, mul(c.sleeves, 0.85));
    d.parts
}

/// Long dark hair with a flower in it, a rose blouse with a cream collar,
/// sage trousers and yellow wellies.
fn gardener() -> Vec<Part> {
    let c = Colours {
        skin: [0.7, 0.5, 0.36],
        hair: [0.2, 0.12, 0.08],
        iris: [0.2, 0.12, 0.06],
        mouth: [0.62, 0.3, 0.3],
        shirt: [0.86, 0.45, 0.52],
        sleeves: [0.81, 0.41, 0.48],
        trousers: [0.48, 0.57, 0.41],
        belt: [0.78, 0.65, 0.4],
        shoes: [0.95, 0.76, 0.2],
    };
    let mut d = body(Build::Slim, &c);
    lashes(&mut d);
    blush(&mut d, c.skin);
    crown(&mut d, c.hair, 0.66);
    // a fringe swept to one side, and hair down by the face
    d.add("hair", [0.47, 0.07, 0.04], [0.0, 1.875, -0.215], c.hair);
    d.add("hair", [0.2, 0.06, 0.04], [-0.12, 1.83, -0.218], c.hair);
    d.pair("hair", [0.04, 0.36, 0.22], [0.228, 1.7, 0.08], c.hair, false);
    // a daisy over the right ear
    for (dy, dz) in [(0.05, 0.0), (-0.05, 0.0), (0.0, 0.05), (0.0, -0.05)] {
        d.add("petal", [0.025, 0.055, 0.055], [0.262, 1.84 + dy, -0.02 + dz], [0.97, 0.95, 0.9]);
    }
    d.add("petal", [0.03, 0.05, 0.05], [0.268, 1.84, -0.02], [0.98, 0.78, 0.22]);
    // the blouse's collar and buttons
    let cream = [0.96, 0.92, 0.84];
    d.on_chest("collar cloth", [0.13, 0.06], 0.075, 1.45, cream);
    d.on_chest("collar cloth", [0.13, 0.06], -0.075, 1.45, cream);
    for y in [1.32, 1.17, 1.02] {
        d.on_chest("button", [0.035, 0.035], 0.0, y, cream);
    }
    // wellies to the shin, with round toes
    d.pair("welly", [0.26, 0.26, 0.29], [0.13, 0.13, -0.005], c.shoes, true);
    d.pair("welly", [0.26, 0.1, 0.05], [0.13, 0.05, -0.165], c.shoes, true);
    d.round_arms("cuff cloth", 0.05, 1.0, mul(c.sleeves, 0.86));
    d.parts
}

/// A honey ponytail with a red tie and a few freckles, a striped top with a
/// red neckerchief, navy trousers and red shoes.
fn skipper() -> Vec<Part> {
    let navy = [0.17, 0.22, 0.38];
    let red = [0.8, 0.2, 0.18];
    let c = Colours {
        skin: [0.9, 0.72, 0.58],
        hair: [0.85, 0.66, 0.36],
        iris: [0.2, 0.36, 0.6],
        mouth: [0.72, 0.38, 0.36],
        shirt: [0.94, 0.92, 0.86],
        sleeves: [0.92, 0.9, 0.84],
        trousers: navy,
        belt: [0.4, 0.26, 0.15],
        shoes: [0.72, 0.18, 0.16],
    };
    let mut d = body(Build::Slim, &c);
    lashes(&mut d);
    blush(&mut d, c.skin);
    for (x, y) in [(0.13, 1.69), (0.17, 1.675), (0.15, 1.7)] {
        d.pair("freckle face", [0.018, 0.018, 0.01], [x, y, FRONT - 0.005], mix(c.skin, [0.55, 0.32, 0.2], 0.45), false);
    }
    crown(&mut d, c.hair, 0.3);
    d.add("hair", [0.47, 0.08, 0.04], [0.0, 1.86, -0.215], c.hair);
    d.pair("hair", [0.04, 0.16, 0.1], [0.23, 1.8, -0.1], c.hair, false);
    // the ponytail, out of a red tie at the back
    d.add("tie cloth", [0.12, 0.08, 0.06], [0.0, 1.83, 0.28], red);
    d.add("hair", [0.14, 0.36, 0.09], [0.0, 1.61, 0.3], c.hair);
    d.add("hair", [0.1, 0.1, 0.07], [0.0, 1.39, 0.3], c.hair);
    // navy stripes round the top and the sleeves
    for y in [0.95, 1.08, 1.21, 1.34] {
        d.round_chest("stripe cloth", 0.05, y, navy);
    }
    for y in [1.04, 1.17, 1.3] {
        d.round_arms("stripe cloth", 0.05, y, navy);
    }
    // the neckerchief, tied in front
    for (w, y) in [(0.24, 1.45), (0.16, 1.41), (0.08, 1.37)] {
        d.on_chest("scarf", [w, 0.04], 0.0, y, red);
    }
    d.parts
}

// ---------- the mirror ----------

/// While the player chooses their look (`Screen::Look`) they see their
/// body from in front, standing on the right of the picture: how far round
/// it's turned and where it's turning to (left and right turn it, so they
/// can see it from every side), and where the camera looks from. The
/// camera keeps still while it turns.
#[derive(Resource)]
pub struct Mirror {
    pub turn: f32,
    pub want: f32,
    /// The direction from the body to the camera (a yaw, as bodies face),
    /// and how far.
    pub way: f32,
    pub far: f32,
    /// The look under the picker's cursor.
    pub preview: Option<&'static Look>,
}

/// How far round a body first stands: three quarters on, so its face and
/// side both show.
pub const THREE_QUARTERS: f32 = 0.45;
/// The field of view the mirror is seen through (degrees, up and down)
/// with room to stand back: a portrait's, so the body isn't stretched at
/// the side of the picture. Closer in, it widens to keep head and toes in.
const FOV: f32 = 32.0;
/// How much of a body's height the picture shows, top to bottom.
const SHOWN: f32 = 2.7;
/// How far across the picture the body stands, from the middle to the
/// right edge: clear of the menu on the left.
const ACROSS: f32 = 0.42;

impl Default for Mirror {
    fn default() -> Self {
        Self { turn: THREE_QUARTERS, want: THREE_QUARTERS, way: 0.0, far: 0.0, preview: None }
    }
}

/// How far from a body the mirror would stand, to show it head to toe.
fn standing_back() -> f32 {
    SHOWN / (2.0 * (FOV.to_radians() / 2.0).tan())
}

/// Where to look at a body standing at `feet` facing `yaw` from: the first
/// of a few ways round from its front with room for the camera, or the one
/// with the most. A direction (as `Mirror::way`) and how far.
pub fn mirror_spot(voxels: &crate::world::Voxels, feet: Vec3, yaw: f32) -> (f32, f32) {
    let want = standing_back();
    // clear at the knees, the hands and the head, so no block stands in front
    let room = |a: f32| {
        let dir = Vec3::new(-a.sin(), 0.0, -a.cos());
        let mut s = 0.0;
        while s < want {
            s += 0.2;
            if [0.5, 1.2, 1.9].iter().any(|h| crate::blocks::is_solid(voxels.at((feet + Vec3::Y * *h + dir * s).floor().as_ivec3()))) {
                return (s - 0.35).max(0.5);
            }
        }
        want
    };
    let mut best = (yaw, 0.0);
    for t in [0.0, 0.7, -0.7, 1.4, -1.4, std::f32::consts::PI] {
        let d = room(yaw + t);
        if d >= want {
            return (yaw + t, d);
        }
        if d > best.1 {
            best = (yaw + t, d);
        }
    }
    best
}

/// The mirror's field of view (degrees, up and down), `far` from the body.
pub fn mirror_fov(far: f32) -> f32 {
    (2.0 * (SHOWN / (2.0 * far.max(0.1))).atan()).to_degrees().clamp(FOV, 80.0)
}

/// The camera looking at a body standing at `feet` from `way`, `far` off,
/// with the body a little right of the middle of a picture `aspect` wide.
pub fn mirror_camera(feet: Vec3, way: f32, far: f32, aspect: f32) -> Transform {
    let dir = Vec3::new(-way.sin(), 0.0, -way.cos());
    let at = feet + dir * far + Vec3::Y * 1.2;
    let look = Transform::from_translation(at).looking_at(feet + Vec3::Y * 1.0, Vec3::Y);
    // turned left until the body stands ACROSS of the way to the right edge
    let half_across = (mirror_fov(far).to_radians() / 2.0).tan() * aspect.max(0.5);
    let off = (ACROSS * half_across).atan();
    Transform { rotation: Quat::from_rotation_y(off) * look.rotation, ..look }
}

/// Turns the body in the mirror: left and right an eighth of the way round
/// at a time (or the right stick, or a click on the Turn prompt), eased so
/// it never jumps; and keeps the look under the picker's cursor to show.
/// Away from the picker it stands three quarters on again.
#[allow(clippy::too_many_arguments)]
pub fn mirror(
    c: Res<crate::input::Controls>,
    focus: Res<crate::ui::Focus>,
    lib: Res<crate::creations::Library>,
    scripts: Res<crate::script::Scripts>,
    settings: Res<crate::settings::Settings>,
    info: Res<crate::ui::WorldInfo>,
    time: Res<Time>,
    clicks: Query<(&Interaction, &crate::ui::MenuPrompt), Changed<Interaction>>,
    mut mirror: ResMut<Mirror>,
) {
    use crate::ui::{Act, Kind, Screen};
    if focus.screen != Screen::Look {
        if mirror.want != THREE_QUARTERS || mirror.preview.is_some() {
            *mirror = Mirror::default();
        }
        return;
    }
    let (_, items) = crate::ui::menu_items(&focus, &lib, &scripts, &settings, &info);
    mirror.preview = match items.get(focus.sel).map(|i| &i.kind) {
        Some(Kind::Button(Act::Wear(key))) => by_key(key),
        _ => None,
    };
    let dt = time.delta_secs();
    let step = std::f32::consts::FRAC_PI_4;
    let clicked = clicks.iter().any(|(i, p)| *i == Interaction::Pressed && *p == crate::ui::MenuPrompt::Turn);
    mirror.want += (c.right as i32 - c.left as i32 + clicked as i32) as f32 * step + c.slide * dt * 2.5;
    let k = (dt * 6.0).min(1.0);
    mirror.turn += (mirror.want - mirror.turn) * k;
}

/// What this player wears, for the hello and the host (`Net::skin`), kept
/// as settings say.
pub fn keep(settings: Res<crate::settings::Settings>, mut net: ResMut<crate::net::Net>) {
    let now = Some(settings.skin_id());
    if net.skin != now {
        net.skin = now;
    }
}

/// A soft light by the mirror, so a body shows at night and in caves too:
/// as bright as a lantern held near (and, ray traced, a lantern's stand-in
/// that only the tracer sees, as `held::hand_light` does).
#[derive(Component)]
pub struct MirrorLight;

#[allow(clippy::too_many_arguments)]
pub fn mirror_light(
    mut commands: Commands,
    focus: Res<crate::ui::Focus>,
    me: Res<crate::player::Me>,
    mirror: Res<Mirror>,
    clock: Res<crate::render::Clock>,
    eye: Res<crate::render::Eye>,
    rt: Option<Res<crate::render::Raytraced>>,
    blocks_mats: Option<Res<crate::mesh::BlockMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut light: Query<(Entity, &mut Transform, &mut PointLight), With<MirrorLight>>,
) {
    if focus.screen != crate::ui::Screen::Look {
        for (e, ..) in &light {
            commands.entity(e).despawn();
        }
        return;
    }
    // over the camera's shoulder, a little above the body's head
    let dir = Vec3::new(-mirror.way.sin(), 0.0, -mirror.way.cos());
    let side = Vec3::new(dir.z, 0.0, -dir.x);
    let at = me.pos + dir * (mirror.far * 0.45).min(1.6) + side * 0.8 + Vec3::Y * 2.3;
    let lantern = crate::blocks::LANTERN;
    let (k, ..) = crate::render::lamp(lantern);
    let lumens = crate::render::flame_lumens(&clock, &eye) * k * 0.6;
    if let Ok((_, mut t, mut l)) = light.single_mut() {
        t.translation = at;
        l.intensity = lumens;
        return;
    }
    let mut e = commands.spawn((MirrorLight, PointLight { intensity: lumens, range: 10.0, color: Color::srgb(1.0, 0.93, 0.84), shadow_maps_enabled: false, ..default() }, Transform::from_translation(at)));
    if let (true, Some(m)) = (rt.is_some_and(|r| r.0), blocks_mats) {
        let mut data = crate::mesh::MeshData::default();
        crate::mesh::stand_in_round(&mut data, Vec3::ZERO, lantern);
        crate::render::trace_only(&mut e, meshes.add(data.into_mesh(true)), m.lamps.clone());
    }
}

/// The mirror's narrower lens, after `render::sky` sets the usual one.
pub fn mirror_lens(focus: Res<crate::ui::Focus>, mirror: Res<Mirror>, mut cam: Query<&mut Projection, With<crate::player::MainCamera>>) {
    if focus.screen != crate::ui::Screen::Look {
        return;
    }
    if let Ok(mut proj) = cam.single_mut() {
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = mirror_fov(mirror.far).to_radians();
        }
    }
}
