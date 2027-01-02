//! The rules that tie it together: what menu choices do, using creatures,
//! running creations on the host, reloading them when they change.

use bevy::prelude::*;

use crate::creations::{open_folder, open_link, Creation, Library, Mark, Origin};
use crate::creatures::{self, Herd};
use crate::green::{self, Green, Shows};
use crate::input::{glyph, Controls};
use crate::net::{Net, Role};
use crate::noise::Rng;
use crate::player::Me;
use crate::script::{KnobValue, PlayerInfo, Scripts};
use crate::settings::Settings;
use crate::share::{Done, ShareJobs, Who};
use crate::hosting::{Join, Rules};
use crate::items;
use crate::ui::{Act, Acts, Focus, Labels, Screen, SharedWorld, Spot, Toasts, WorldInfo};
use crate::world::Voxels;
use crate::KnobEdits;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum Action {
    Use(u64),
    /// Crouch and Interact on a creature: pick it to hitch, hitch the picked
    /// one to it, or let it go (PROTOCOL 86).
    Hitch(u64),
    /// A blow at a creature; the flag is a critical hit, struck while falling.
    Hit(u64, bool),
    Dismount,
    Ride(Vec2, f32),
    /// One of a creation's actions (`@potluck/input`), pressed or let go.
    Press { creation: String, action: String, down: bool },
    /// An answer to a creation's question (`ui.ask`): a choice from 0, or
    /// None for closing it.
    Answer { ask: u32, choice: Option<u32> },
    /// A message from this player's client half to its creation (`@potluck/net`).
    Net(crate::script::Note),
    /// What the market says this player has in a creation (`shop`).
    Owns { creation: String, note: String },
    /// Something got in a game that isn't shared yet, for practice.
    Practice { creation: String, product: String },
    /// What this player carries now (survival): the slots with something
    /// in, as (slot, thing, how many); and how many lots of the host's
    /// changes they've had (`world.pockets`).
    Pockets { survival: bool, slots: Vec<(u8, crate::items::Thing, u32)>, seen: u32 },
    /// Interact on a block, for creations' `block_used`.
    UseBlock([i32; 3]),
    /// Place with a seed in hand, at the block aimed at: creations' `item_placed`
    /// (PROTOCOL 80).
    Sow([i32; 3]),
    /// Put the tag in hand on a wall, or take one off: the aimed block, which side
    /// (`tagpass::face_of`) and the picture's size in blocks (PROTOCOL 65).
    PlaceTag { at: [i32; 3], face: u8, w: u8, h: u8 },
    /// Writing on a sign (`holders`): its lines, top first.
    Write { at: [i32; 3], lines: Vec<String> },
    /// What this player has in hand now (`world.held`); 0 for nothing.
    Held(crate::items::Thing),
    /// Interact on nothing in reach, for creations' `item_used`: the way
    /// they looked.
    UseItem([f32; 3]),
    /// Hurt too badly in survival, from here, and back to the hill now
    /// (creations' `player_fell`).
    Fell([f32; 3]),
    /// What this player has exerted since they last said: sprinting,
    /// jumping and fighting (`world.effort`).
    Effort(f32),
    /// Hit another player, by their id (creations' `player_hit`).
    HitPlayer(u32),
    /// Toss what's in a hotbar slot (one, or all of it) the way they look:
    /// it lies on the ground in front of them (PROTOCOL 66).
    Toss {
        slot: u8,
        all: bool,
        dir: [f32; 3],
    },
    /// Throw away what a player was holding on the cursor, which the host's
    /// copy of their pockets still has: it's taken from there, and lies in
    /// front of them (PROTOCOL 81).
    TossThing { thing: u16, n: u32, dir: [f32; 3] },
    /// Make a recipe from the item guide at a table: the creation and
    /// station that keep it, and its place there.
    UseRecipe { creation: String, station: String, index: u16 },
    /// Take what the crafting grid makes: `size` is 2 (the backpack's grid) or
    /// 3 (a table's), `cells` are the squares in use (square, name, how many),
    /// `pick` which of the recipes that fit it, and `times` how many times over.
    CraftGrid { size: u8, cells: Vec<(u8, String, u32)>, pick: u8, times: u8 },
    /// Search the containers near the player (creations hear `command` "find").
    Find,
    /// Put on a piece of armor (`wear NAME`) or take off a place (`off head`): creations hear `command`.
    Gear(String),
    /// Through a portal of a server of many worlds, by its id ("lobby" for
    /// the Lobby): the host sends them on (`travel`, PROTOCOL 77).
    Portal(String),
}

/// How far from a player a table counts as theirs to craft at.
pub const TABLE_REACH: i32 = 5;

/// Whether a table stands within reach of someone at `pos`.
pub fn table_near(voxels: &Voxels, pos: Vec3) -> bool {
    let c = pos.floor().as_ivec3();
    for x in -TABLE_REACH..=TABLE_REACH {
        for y in -2..=3 {
            for z in -TABLE_REACH..=TABLE_REACH {
                if voxels.at(c + IVec3::new(x, y, z)) == crate::blocks::TABLE {
                    return true;
                }
            }
        }
    }
    false
}

/// How far from a player another they hit can be: arm's reach, and a
/// little more for what the host last heard of where each was.
const HIT_REACH: f32 = 6.0;

/// How far along a ray from `eye` the way `dir` goes (a unit vector)
/// before it meets a player standing at `feet`, if it does (their box,
/// 0.8 across and 1.9 high).
pub fn ray_player(feet: Vec3, eye: Vec3, dir: Vec3) -> Option<f32> {
    let lo = feet - Vec3::new(0.4, 0.0, 0.4);
    let hi = feet + Vec3::new(0.4, 1.9, 0.4);
    let inv = dir.recip();
    let (a, b) = ((lo - eye) * inv, (hi - eye) * inv);
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (far >= near.max(0.0)).then_some(near.max(0.0))
}

/// How far from a player a block they use can be.
const USE_REACH: f32 = 8.0;

/// How far from a player a creature they use or hit can be, past its own
/// size: arm's reach, and a little more for where the host last heard each was.
const BODY_REACH: f32 = 6.0;

/// Uses, hits and shots a player's hands manage at most: so many a second,
/// with a few more at once.
const PRESSES_A_SECOND: f32 = 12.0;
const PRESSES_AT_ONCE: f32 = 6.0;

/// Whether a creature is near enough a player standing at `feet` to use or hit.
pub fn body_in_reach(b: &crate::creatures::Body, feet: Vec3) -> bool {
    let (lo, hi) = b.bounds();
    let size = (hi - lo).max_element() * 0.5;
    (b.pos + Vec3::Y * (lo.y + hi.y) * 0.5).distance(feet + Vec3::Y * 0.9) <= BODY_REACH + size
}

/// Takes one of a player's presses (a token bucket), if they have one left.
pub fn press_allowed(presses: &mut std::collections::HashMap<u32, (f32, f64)>, pid: u32, now: f64) -> bool {
    let (left, at) = presses.entry(pid).or_insert((PRESSES_AT_ONCE, now));
    *left = (*left + (now - *at) as f32 * PRESSES_A_SECOND).min(PRESSES_AT_ONCE);
    *at = now;
    if *left < 1.0 {
        return false;
    }
    *left -= 1.0;
    true
}

/// What players did this frame: (player id, action).
#[derive(Resource, Default)]
pub struct Actions(pub Vec<(u32, Action)>);

#[derive(Resource)]
pub struct HerdRng(pub Rng);

/// Who's lying in bed, on the host, and where they lay down: once everyone
/// in the world is, at night, it's morning. Walking off gets them up.
#[derive(Resource, Default)]
pub struct Beds(
    pub std::collections::HashMap<u32, Vec3>,
    pub std::collections::HashSet<u32>,
    pub std::collections::HashSet<u32>,
);

/// The time of day everyone wakes at (just after sunrise).
pub const MORNING: f32 = 0.26;

/// Whether beds can be slept in: from just before sunset to just before sunrise.
pub fn night(time: f32) -> bool {
    !(0.24..0.76).contains(&time)
}

/// Aiming at creatures, getting on and off, and the pause button.
#[allow(clippy::too_many_arguments)]
/// Whether a world has the Green's four showcase arches (the Lobby's plaza
/// doesn't, so their labels and look prompt stay away from it).
pub fn shows_arches(seed: u32) -> bool {
    !crate::world::is_plaza(seed)
}

pub fn interact(
    c: Res<Controls>,
    mut focus: ResMut<Focus>,
    herd: Res<Herd>,
    mut me: ResMut<Me>,
    net: Res<Net>,
    mut actions: ResMut<Actions>,
    mut acts: ResMut<Acts>,
    green: Res<Green>,
    lib: Res<Library>,
    settings: Res<Settings>,
    voxels: Res<Voxels>,
    mut toasts: ResMut<Toasts>,
    time: Res<Time>,
) {
    me.hit_wait = (me.hit_wait - time.delta_secs()).max(0.0);
    focus.worn = net.worn;
    if focus.screen == Screen::Backpack && focus.craft_size == 2 && settings.survival {
        focus.holding = me.held(settings.survival);
        if focus.figure.is_empty() {
            focus.figure = settings.look_worn().parts();
        }
    }
    // a sign just put down opens to write on
    if let Some(at) = me.write.take() {
        open_sign(&mut focus, &voxels, &settings, &mut toasts, at);
        return;
    }
    me.aim_body = None;
    me.aim_player = None;
    me.aim_ai = None;
    me.aim_arch = None;
    // a creation's actions: tell the host what was pressed and let go
    let live = if focus.playing() { c.live.clone() } else { None };
    let now: Vec<String> = if live.is_some() { c.actions.clone() } else { vec![] };
    let (was_live, was) = std::mem::take(&mut me.pressing);
    for a in &was {
        if was_live != live || !now.contains(a) {
            actions.0.push((net.my_id, Action::Press { creation: was_live.clone().unwrap_or_default(), action: a.clone(), down: false }));
        }
    }
    for a in &now {
        if was_live != live || !was.contains(a) {
            actions.0.push((net.my_id, Action::Press { creation: live.clone().unwrap_or_default(), action: a.clone(), down: true }));
        }
    }
    // buttons that work with nothing live (the vein miner's)
    let always = if focus.playing() { c.always.clone() } else { vec![] };
    let was_always = std::mem::take(&mut me.pressing_always);
    for (cr, a) in &was_always {
        if !always.iter().any(|(c2, a2)| c2 == cr && a2 == a) {
            actions.0.push((net.my_id, Action::Press { creation: cr.clone(), action: a.clone(), down: false }));
        }
    }
    for (cr, a) in &always {
        if !was_always.iter().any(|(c2, a2)| c2 == cr && a2 == a) {
            actions.0.push((net.my_id, Action::Press { creation: cr.clone(), action: a.clone(), down: true }));
        }
    }
    me.pressing_always = always;
    me.live_prompt = live.as_ref().and_then(|id| lib.list.get(id)).map(|cr| {
        let what: Vec<String> = cr
            .manifest
            .actions
            .iter()
            .filter_map(|(id, a)| {
                let (pad, key) = settings.binding(&cr.id, id, a);
                let b = if c.pad && !pad.is_empty() { crate::input::button_name(&pad) } else if !key.is_empty() { key } else { crate::input::button_name(&pad) };
                (!b.is_empty()).then(|| format!("{b} {}", a.name))
            })
            .collect();
        what.join("   ")
    }).filter(|p| !p.is_empty());
    me.pressing = (live, now);
    // a creation's question: it opens once nothing else is on the screen,
    // and goes when the creation takes it back
    if matches!(focus.screen, Screen::Panel | Screen::Chest | Screen::Find) {
        match &me.panel {
            Some(p) if focus.panel.as_ref().map(|q| q.ask) != Some(p.ask) => {
                focus.panel = Some(p.clone());
                focus.chest_grace = 0;
                // a container gets the backpack beside it
                let now = if p.find { Screen::Find } else if p.slots > 0 { Screen::Chest } else { Screen::Panel };
                if focus.screen != now {
                    focus.go(now);
                }
                if p.slots > 0 {
                    focus.pockets = me.pockets;
                }
            }
            Some(_) => {}
            // between one answer and the next question, a chest stays up
            None if matches!(focus.screen, Screen::Chest | Screen::Find) && focus.chest_grace > 0 => focus.chest_grace -= 1,
            None => {
                focus.panel = None;
                focus.go(Screen::Playing);
            }
        }
    } else if focus.playing() {
        if let Some(p) = &me.panel {
            focus.panel = Some(p.clone());
            if p.find {
                focus.go(Screen::Find);
            } else if p.slots > 0 {
                focus.pockets = me.pockets;
                focus.go(Screen::Chest);
            } else {
                focus.go(Screen::Panel);
            }
        }
    }
    if !focus.playing() {
        // a menu open while riding: the creature stands and waits
        if me.riding.is_some() {
            actions.0.push((net.my_id, Action::Ride(Vec2::ZERO, me.yaw)));
        }
        return;
    }
    if c.pause {
        focus.go(Screen::Pause);
        return;
    }
    if c.blocks {
        acts.0.push(Act::OpenBlocks);
        return;
    }
    if c.goals {
        acts.0.push(Act::OpenGoals);
        return;
    }
    let eye = me.eye();
    let dir = me.forward();
    let block_t = me.target.map(|h| (h.block.as_vec3() + Vec3::splat(0.5) - eye).length() - 0.5).unwrap_or(f32::MAX);
    let riding = me.riding;
    let pick = herd.bodies.values().filter(|b| Some(b.id) != riding).filter_map(|b| b.ray(eye, dir).map(|t| (b.id, t))).filter(|(_, t)| *t < 4.5 && *t < block_t).min_by(|a, b| a.1.total_cmp(&b.1));
    // another player, nearer than any creature or block
    let near = pick.map(|(_, t)| t).unwrap_or(f32::MAX).min(block_t);
    let other = net.remote_players().into_iter().filter_map(|p| ray_player(p.pos, eye, dir).map(|t| (p.id, t))).filter(|(_, t)| *t < 4.5 && *t < near).min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((id, _)) = other.filter(|_| riding.is_none()) {
        me.aim_player = Some(id);
        me.aim_ai = net.remote_players().into_iter().find(|p| p.id == id && p.ai).map(|p| p.name.clone());
    } else if let Some((id, _)) = pick {
        me.aim_body = Some(id);
    } else if riding.is_none() {
        // one of the Green's arches
        if let Some(i) = green::aimed(eye, dir, block_t).filter(|_| shows_arches(voxels.seed)) {
            let text = match &green.arches(&lib)[i] {
                Some(s @ Shows::Here(_)) => format!("{}\n{} Look inside", green::describe(s, &lib).1, glyph(c.pad, "interact")),
                Some(s @ Shows::Pick(_)) => format!("{}\n{} Bring it into this world", green::describe(s, &lib).1, glyph(c.pad, "interact")),
                None => "An arch for creations\nBring one into this world and it shows here".to_string(),
            };
            me.aim_arch = Some((i, text));
        }
    }
    // a spectator only looks
    if settings.spectator {
        return;
    }
    // the middle button: the block you aim at, into your hand
    if let Some(hit) = me.target.filter(|_| c.pick && !settings.survival && me.aim_body.is_none()) {
        acts.0.push(Act::Hold(crate::items::of_block(crate::blocks::base(hit.id))));
    }
    let pid = net.my_id;
    // Share: what you ride or aim at, straight to a code
    if c.share {
        if let Some(b) = me.riding.or(me.aim_body).and_then(|id| herd.bodies.get(&id)) {
            acts.0.push(Act::Share(b.creation.clone()));
        }
    }
    if me.riding.is_some() {
        if c.interact || c.crouch {
            actions.0.push((pid, Action::Dismount));
        } else {
            actions.0.push((pid, Action::Ride(c.mv, me.yaw)));
        }
        if c.look_inside {
            if let Some(b) = me.riding.and_then(|id| herd.bodies.get(&id)) {
                focus.go(Screen::Inside(b.creation.clone()));
            }
        }
        return;
    }
    // Interact and Place are one button for everything but putting a block down:
    // right click talks, sits, opens and uses, and still places what's in hand
    // when there's nothing to use
    let go = c.interact || (c.place_pressed && !c.crouch);
    let go_item = c.interact || (c.place_pressed && !c.crouch && me.held(settings.survival) != 0 && crate::items::block(me.pockets.0[me.slot].thing).is_none());
    // carrying something (`world.carry`), Interact uses it, whatever's aimed at
    if go && net.carried.contains_key(&pid) {
        me.swing(crate::held::Swing::Use);
        actions.0.push((pid, Action::UseItem(dir.to_array())));
    } else if let Some(id) = me.aim_player {
        // Interact on an AI player starts talking to it: chat opens with its name typed
        if go {
            if let Some(p) = net.remote_players().into_iter().find(|p| p.id == id && p.ai) {
                // a private line to just this player, so other AI players don't answer too;
                // younger players write privately only to friends, so theirs is said aloud
                let line = if settings.young { format!("{}, ", p.name.trim_end_matches(" (Agent)").trim_end_matches(" (AI)")) } else { format!("/msg {} ", p.name) };
                crate::chat::open(&mut focus, &settings, &mut toasts);
                if focus.screen == Screen::Chat {
                    focus.fields.insert("say".into(), line);
                }
                return;
            }
        }
        // creations hear it; the world's rules say whether it hurts
        if c.break_pressed && me.hit_wait <= 0.0 {
            me.hit_wait = crate::player::HIT_WAIT;
            me.swing(crate::held::Swing::Strike);
            actions.0.push((pid, Action::HitPlayer(id)));
            if settings.survival {
                me.effort += 0.1;
            }
            // they turn red, as a creature does
            me.struck.push(id);
        }
    } else if let Some(id) = me.aim_body {
        // crouching, Interact hitches (picks, joins or lets go) what can be
        let hitchable = herd.bodies.get(&id).is_some_and(|b| b.hitch_front.is_some() || b.hitch_back.is_some());
        if go && c.crouch && hitchable {
            actions.0.push((pid, Action::Hitch(id)));
        } else if go {
            me.swing(crate::held::Swing::Use);
            actions.0.push((pid, Action::Use(id)));
        }
        // each blow takes a new press: holding the button keeps digging a
        // block but never keeps hitting, so breaking a block and then
        // aiming at a creature behind it doesn't start a fight
        if c.break_pressed && me.hit_wait <= 0.0 {
            me.hit_wait = crate::player::HIT_WAIT;
            me.swing(crate::held::Swing::Strike);
            actions.0.push((pid, Action::Hit(id, !me.on_ground && me.vel.y < -0.5 && !me.flying && !me.in_water)));
            if settings.survival {
                me.effort += 0.1;
            }
            if let Some(b) = herd.bodies.get(&id) {
                let (lo, hi) = b.hit_box();
                me.strikes.push((b.pos + Quat::from_rotation_y(b.yaw) * ((lo + hi) / 2.0), hi - lo, b.yaw, Some(id)));
            }
        }
        if c.look_inside {
            if let Some(b) = herd.bodies.get(&id) {
                focus.go(Screen::Inside(b.creation.clone()));
            }
        }
    } else if let Some((i, _)) = me.aim_arch.as_ref().filter(|_| go) {
        acts.0.push(Act::Arch(*i));
    } else if let Some(at) = me.water.filter(|_| go && crate::items::is_item(me.held(settings.survival))) {
        // water, with an item in hand: a bucket to fill, a rod to cast
        me.swing(crate::held::Swing::Use);
        actions.0.push((pid, Action::UseBlock(at.to_array())));
    } else if let Some(hit) = me.target.filter(|_| go && crate::items::by_name("Tag") == Some(me.held(settings.survival))) {
        // a tag in hand goes on the wall it's aimed at
        me.swing(crate::held::Swing::Use);
        if let Some(face) = crate::tagpass::face_of(hit.normal) {
            let own = net.own_tag_of(pid);
            let size = crate::tagpass::picture(&own).map(|p| (p.width, p.height)).unwrap_or((3, 2));
            let covered = crate::tagpass::covering_on(&voxels, hit.block, Some(face)).is_some();
            if covered || crate::tagpass::fit(&voxels, hit.block, face, size.0, size.1).is_some() {
                actions.0.push((pid, Action::PlaceTag { at: hit.block.to_array(), face, w: size.0 as u8, h: size.1 as u8 }));
            } else {
                toasts.push("Not enough flat wall for your tag");
            }
        }
    } else if let Some(hit) = me.target.filter(|h| go && crate::blocks::is_seat(h.id)) {
        // a stool or chair: sit on it
        me.seat = Some(hit.block);
        me.vel = Vec3::ZERO;
    } else if let Some(hit) = me.target.filter(|h| c.interact || c.place_pressed && !c.crouch && crate::blocks::use_verb(crate::blocks::block(h.id).name).is_some()) {
        // a block: creations may answer it (a table to craft at, say), and a
        // sign opens to write on
        me.swing(crate::held::Swing::Use);
        actions.0.push((pid, Action::UseBlock(hit.block.to_array())));
        // a table is a grid to lay things out on, in survival
        if settings.survival && crate::recipes::grid_block(crate::blocks::block(hit.id).name) {
            acts.0.push(Act::OpenTable);
        }
        if crate::holders::is_sign(hit.id) {
            open_sign(&mut focus, &voxels, &settings, &mut toasts, hit.block);
        }
        // a bed: this player wakes by it from now on
        if let Some((_, head, q)) = crate::blocks::bed(hit.id) {
            me.bed = Some(if head { hit.block - IVec3::from_array(crate::blocks::step_of(q)) } else { hit.block });
        }
    } else if go_item {
        // nothing in reach: what's in hand is used (armor put on, a bow drawn)
        if me.held(settings.survival) != 0 {
            me.swing(crate::held::Swing::Use);
        }
        actions.0.push((pid, Action::UseItem(dir.to_array())));
    } else if c.look_inside {
        focus.go(Screen::Library);
    }
    if c.camera {
        me.view = me.view.next();
    }
}

/// Chests with their lids up: one opens when a player uses it and a
/// container's panel comes up, and shuts a moment after nobody has a panel
/// for it (or has gone off). Everyone's game draws it (`holders::lids`).
pub fn chest_lids(time: Res<Time>, net: Res<Net>, mut voxels: ResMut<Voxels>, mut scripts: ResMut<Scripts>, mut users: Local<std::collections::HashMap<u32, (IVec3, f32)>>) {
    let dt = time.delta_secs().min(0.05);
    voxels.step_lids(dt);
    if matches!(net.role, Role::Client(_)) {
        return;
    }
    for (pid, at) in scripts.take_lid_uses() {
        users.insert(pid, (at, 0.0));
    }
    let here: Vec<(u32, Vec3)> = scripts.players.iter().map(|p| (p.id, p.pos)).collect();
    users.retain(|pid, (at, idle)| {
        let Some((_, pos)) = here.iter().find(|(id, _)| id == pid) else { return false };
        if scripts.container_open(*pid) {
            *idle = 0.0;
        } else {
            *idle += dt;
        }
        *idle < 0.5 && (at.as_vec3() + Vec3::splat(0.5)).distance(*pos) <= USE_REACH + 3.0 && crate::holders::lid_of(voxels.at(*at)).is_some()
    });
    // the chests someone has open, and the ones whose last user has gone
    let wanted: std::collections::HashSet<IVec3> = users.values().filter(|(_, idle)| *idle < 0.5).map(|(at, _)| *at).collect();
    for at in &wanted {
        if !voxels.lids.get(at).is_some_and(|l| l.open) {
            voxels.set_lid(*at, true, true);
        }
    }
    let shut: Vec<IVec3> = voxels.lids.iter().filter(|(at, l)| l.open && !wanted.contains(*at)).map(|(at, _)| *at).collect();
    for at in shut {
        voxels.set_lid(at, false, true);
    }
}

/// Whether this frame is one to tell friends a held time of day again.
fn held_now(elapsed: f32, delta: f32) -> bool {
    (elapsed / HELD_TIME_EVERY).floor() != ((elapsed - delta) / HELD_TIME_EVERY).floor()
}

/// Seconds between those: their sun moves too little in it to see.
const HELD_TIME_EVERY: f32 = 2.0;

/// On the host (or alone): creatures move, actions happen, creations tick.
#[allow(clippy::too_many_arguments)]
pub fn host_step(
    time: Res<Time>,
    mut net: ResMut<Net>,
    mut voxels: ResMut<Voxels>,
    mut herd: ResMut<Herd>,
    mut scripts: ResMut<Scripts>,
    mut actions: ResMut<Actions>,
    mut me: Option<ResMut<Me>>,
    mut toasts: ResMut<Toasts>,
    mut rng: ResMut<HerdRng>,
    settings: Res<Settings>,
    mut heard: ResMut<crate::sound::Heard>,
    mut clock: ResMut<crate::render::Clock>,
    mut shots: ResMut<crate::shots::Shots>,
    mut beds: ResMut<Beds>,
    mut presses: Local<std::collections::HashMap<u32, (f32, f64)>>,
    (chat, info): (Res<crate::chat::Chat>, Option<Res<WorldInfo>>),
) {
    if matches!(net.role, Role::Client(_)) {
        // the host hears about this player's blocks from the blocks themselves
        if let Some(me) = me.as_mut() {
            me.built.clear();
        }
        return;
    }
    let dt = time.delta_secs().min(0.05);
    scripts.set_day(clock.time);
    // a held day is held for friends too: their clocks run on by themselves
    if !clock.running && held_now(time.elapsed_secs(), time.delta_secs()) {
        net.broadcast_time(clock.time);
    }
    scripts.tick_weather(dt);
    let my_id = net.my_id;
    let mut players = vec![];
    // behind the title nobody's playing yet: what greets a player (a story's
    // letter, its first goal) waits till they're in the world
    let playing = info.is_none_or(|i| i.in_world);
    if let Some(me) = me.as_ref().filter(|_| playing) {
        players.push(PlayerInfo { id: my_id, name: settings.name.clone(), pos: me.pos });
    }
    players.extend(net.remote_players().into_iter().map(|p| PlayerInfo { id: p.id, name: p.name.clone(), pos: p.pos }));
    scripts.players = players.clone();
    // a server's teleport setting, for the Hearths' `world.may_travel`
    scripts.set_travel(net.teleport_allowed(), players.iter().filter(|p| net.op_of(p.id)).map(|p| p.id).collect());
    // a player the market gave a tag to gets the Tag item once as they play, so survival has it too
    if let Some(tag_item) = crate::items::by_name("Tag") {
        for p in &players {
            if !beds.1.contains(&p.id) && !net.own_tag_of(p.id).is_empty() {
                beds.1.insert(p.id);
                scripts.give_to(p.id, tag_item, 1);
            }
        }
    }
    // each player's health, for `world.health`
    for p in &players {
        let health = if p.id == my_id { me.as_ref().map(|m| m.health) } else { net.health_of(p.id) };
        if let Some(h) = health {
            scripts.set_vitals(p.id, h);
        }
    }
    // blocks this game's own player placed and broke
    if let Some(me) = me.as_mut() {
        for (at, old, new) in std::mem::take(&mut me.built) {
            scripts.player_block(my_id, at, old, new);
            // what a block gives lies where it was
            if old != crate::blocks::AIR
                && !crate::blocks::is_water(old)
                && scripts.in_survival(my_id)
            {
                scripts.broke(
                    my_id,
                    old,
                    at,
                    crate::noise::hash2(
                        at.x ^ at.y.wrapping_mul(7919),
                        at.z,
                        (time.elapsed_secs() * 1000.0) as i32,
                    ),
                );
            }
            crate::holders::give_back(&mut voxels, &mut scripts, my_id, at);
        }
    }
    let now = time.elapsed_secs_f64();
    presses.retain(|pid, _| players.iter().any(|p| p.id == *pid));
    for (pid, a) in std::mem::take(&mut actions.0) {
        let Some(player) = players.iter().find(|p| p.id == pid).cloned() else { continue };
        // using, hitting and shooting go no faster than hands can
        if matches!(a, Action::Use(_) | Action::Hitch(_) | Action::Hit(..) | Action::HitPlayer(_) | Action::UseItem(_) | Action::Sow(_)) && pid != my_id && !press_allowed(&mut presses, pid, now) {
            continue;
        }
        // and only reach creatures near enough to touch
        if let Action::Use(id) | Action::Hitch(id) | Action::Hit(id, _) = a {
            if pid != my_id && !herd.bodies.get(&id).is_some_and(|b| body_in_reach(b, player.pos)) {
                continue;
            }
        }
        match a {
            Action::Use(id) if scripts.aims(pid) => {
                // a bow in hand shoots at it rather than using it
                if let Some(b) = herd.bodies.get(&id) {
                    scripts.use_item(pid, b.pos + Vec3::Y * b.half.y * 0.5 - (player.pos + Vec3::Y * 1.5));
                }
            }
            Action::Use(id) => {
                let already = herd.bodies.values().any(|b| b.rider == Some(pid));
                let Some(b) = herd.bodies.get_mut(&id) else { continue };
                if b.rideable && b.rider.is_none() && !already {
                    b.rider = Some(pid);
                    b.goal = None;
                    scripts.event(&mut voxels, &mut herd, id, "ridden", &player);
                } else if !b.rideable {
                    scripts.event(&mut voxels, &mut herd, id, "used", &player);
                }
            }
            Action::Hitch(id) => {
                let say = herd.hitch_press(pid, id);
                if !say.is_empty() {
                    if me.is_some() && pid == my_id {
                        toasts.push(say);
                    } else {
                        net.send_to(pid, crate::net::Msg::Toast(say));
                    }
                }
            }
            Action::Hit(id, crit) => {
                if let Some(b) = herd.bodies.get_mut(&id) {
                    b.knock(player.pos);
                }
                scripts.event(&mut voxels, &mut herd, id, "hit", &player);
                // a blow struck while falling lands twice
                if crit {
                    scripts.event(&mut voxels, &mut herd, id, "hit", &player);
                }
            }
            Action::Dismount => {
                for b in herd.bodies.values_mut() {
                    if b.rider == Some(pid) {
                        b.rider = None;
                    }
                }
                herd.riders.remove(&pid);
            }
            Action::Ride(mv, yaw) => {
                herd.riders.insert(pid, (mv, yaw));
            }
            Action::Press { creation, action, down } => {
                // only while it's live for them: riding its creature, or it has their controls
                let live = herd.bodies.values().any(|b| b.creation == creation && b.rider == Some(pid)) || scripts.focus_of(pid).as_deref() == Some(creation.as_str());
                if live || !down || scripts.is_always(&creation, &action) {
                    scripts.press(pid, &creation, &action, down);
                }
            }
            Action::Answer { ask, choice } => scripts.answer(pid, ask, choice),
            Action::Net(note) => scripts.hear(pid, note),
            // taken before this (`shop::take`)
            Action::Owns { .. } | Action::Practice { .. } => {}
            // a world that keeps them in a mode treats them by it, whatever their game says
            Action::Pockets { survival, slots, seen } => {
                // a guest's pockets are checked against what the host can account for
                let guest = (pid != my_id).then(|| player.name.clone());
                scripts.set_pockets(pid, net.kept_of(pid).unwrap_or(survival), &slots[..slots.len().min(crate::items::POCKETS)], seen, guest.as_deref())
            }
            Action::Held(b) => scripts.set_held(pid, b),
            Action::Effort(n) => scripts.add_effort(pid, n),
            Action::Fell(at) => {
                // they wake by their bed or the start, however far that is
                net.free_move(pid, crate::net::FREE_FOR);
                if pid == my_id || net.fell_here(pid) {
                    scripts.fell(pid, Vec3::from_array(at));
                }
            }
            Action::HitPlayer(id) => {
                if players.iter().any(|q| q.id == id && q.pos.distance(player.pos) <= HIT_REACH) {
                    scripts.player_hit(pid, id);
                }
            }
            Action::UseItem(aim) => {
                let aim = Vec3::from_array(aim);
                if aim.is_finite() {
                    scripts.use_item(pid, aim);
                }
            }
            Action::UseRecipe { creation, station, index } => {
                // only at a table, and only recipes a table makes
                if station == crate::recipes::TABLE && table_near(&voxels, player.pos) {
                    scripts.use_recipe(pid, &creation, &station, index as usize, player.pos);
                }
            }
            Action::CraftGrid { size, cells, pick, times } => {
                // the table's grid only at a table; the backpack's anywhere
                let size = if size == 2 { 2 } else { 3 };
                if size == 3 && !table_near(&voxels, player.pos) {
                    continue;
                }
                let mut grid: crate::recipes::Cells = Default::default();
                for (i, name, n) in cells.into_iter().take(9) {
                    if let Some(sq) = grid.get_mut(i as usize) {
                        *sq = Some((name.chars().take(60).collect(), n));
                    }
                }
                let found = crate::recipes::matches(size, &grid);
                if let Some(m) = found.get(pick as usize).or(found.first()) {
                    scripts.craft_grid(pid, &m.creation, &m.station, m.index, m.used.clone(), (times as u32).clamp(1, m.times.max(1)));
                }
            }
            Action::Gear(what) => {
                if (pid == my_id || press_allowed(&mut presses, pid, now)) && (what.starts_with("wear ") || what.starts_with("off ")) {
                    scripts.command(pid, &what);
                }
            }
            Action::Find => {
                if pid == my_id || press_allowed(&mut presses, pid, now) {
                    scripts.command(pid, "find");
                }
            }
            Action::Portal(to) => {
                if pid != my_id && press_allowed(&mut presses, pid, now) {
                    net.portal_asks.push((pid, to.chars().take(64).collect()));
                }
            }
            Action::Toss { slot, all, dir } => {
                let dir = Vec3::from_array(dir);
                if dir.is_finite() && (pid == my_id || press_allowed(&mut presses, pid, now)) {
                    if let Some((thing, n)) = scripts.toss_from(pid, slot as usize, all) {
                        let dir = dir.normalize_or_zero();
                        let at = player.pos + Vec3::Y * 1.3 + dir * 0.4;
                        shots.loot.put(
                            thing,
                            n,
                            at,
                            dir * 4.5 + Vec3::Y * 1.5,
                            crate::loot::TOSS_WAIT,
                        );
                    }
                }
            }
            Action::TossThing { thing, n, dir } => {
                let dir = Vec3::from_array(dir);
                if dir.is_finite() && n > 0 && (pid == my_id || press_allowed(&mut presses, pid, now)) {
                    if let Some(n) = scripts.toss_thing(pid, thing, n.min(crate::items::stack(thing))) {
                        let dir = dir.normalize_or_zero();
                        let at = player.pos + Vec3::Y * 1.3 + dir * 0.4;
                        shots.loot.put(thing, n, at, dir * 4.5 + Vec3::Y * 1.5, crate::loot::TOSS_WAIT);
                    }
                }
            }
            Action::UseBlock(at) if { let b = voxels.at(IVec3::from_array(at)); crate::blocks::hinged(b).is_some() || crate::blocks::gate(b).is_some() || crate::blocks::bed(b).is_some() } => {
                let at = IVec3::from_array(at);
                if (at.as_vec3() + Vec3::splat(0.5)).distance(player.pos) > USE_REACH {
                    continue;
                }
                let id = voxels.at(at);
                let open = crate::blocks::hinged(id).map(|(_, h)| h.open()).or(crate::blocks::gate(id).map(|(_, open, _)| open));
                if let Some(open) = open {
                    // a door, trapdoor or gate opens, or shuts
                    if voxels.set_open(at, !open) {
                        crate::net::block_sound(&mut heard, at, id, voxels.at(at));
                    }
                } else {
                    // a bed: lie down, if it's night
                    scripts.slept(pid);
                    let say = if night(clock.time) {
                        beds.0.insert(pid, player.pos);
                        if players.len() > 1 { "In bed. Morning comes once everyone's asleep" } else { "Good night" }
                    } else {
                        "You can only sleep at night, but you'll wake here now"
                    };
                    if me.is_some() && pid == my_id {
                        toasts.push(say);
                    } else {
                        net.send_to(pid, crate::net::Msg::Toast(say.into()));
                    }
                }
                // creations hear it too
                scripts.use_block(pid, at, id);
            }
            Action::Write { at, lines } => {
                let at = IVec3::from_array(at);
                if (at.as_vec3() + Vec3::splat(0.5)).distance(player.pos) > USE_REACH + 1.0 {
                    continue;
                }
                // younger players' signs stay blank, and everyone's words go
                // through chat's word list
                let young = if me.is_some() && pid == my_id { settings.young } else { net.young_of(pid) };
                if !young {
                    let lines: Vec<String> = crate::holders::without_contacts(&crate::holders::tidy(&lines)).iter().map(|l| chat.mask(l)).collect();
                    crate::holders::write(&mut voxels, at, lines);
                }
            }
            Action::PlaceTag { at, face, w, h } => {
                let at = IVec3::from_array(at);
                let centre = at.as_vec3() + Vec3::splat(0.5);
                // the tag in their hand, and a tag the market signed for them
                let tag = net.own_tag_of(pid);
                if face > 3 || centre.distance(player.pos) > USE_REACH || scripts.held_by(pid) != crate::items::by_name("Tag").unwrap_or(0) || voxels.at(at) == 0 {
                    continue;
                }
                match crate::tagpass::covering_on(&voxels, at, Some(face)) {
                    // a tag already there comes off if it's theirs, or they run the world
                    Some(t) => {
                        if t.by == player.name || net.op_of(pid) {
                            voxels.set_note(t.at, Default::default());
                            heard.game("place", centre, 0.4, 1.3);
                        }
                    }
                    None if tag.starts_with("own:") => {
                        // the picture's size, when this game knows it
                        let (w, h) = crate::tagpass::picture(&tag).map_or((w as i32, h as i32), |p| (p.width, p.height));
                        if let Some(anchor) = crate::tagpass::fit(&voxels, at, face, w, h) {
                            voxels.set_note(anchor, crate::tagpass::wall_note(&tag, face, &player.name, w, h));
                            heard.game("place", centre, 0.5, 1.0);
                        } else if me.is_none() || pid != my_id {
                            net.send_to(pid, crate::net::Msg::Toast("Not enough flat wall for your tag".into()));
                        }
                    }
                    None => {}
                }
            }
            Action::UseBlock(at) if crate::holders::holder(voxels.at(IVec3::from_array(at))).is_some_and(|h| h.room() > 0) => {
                let at = IVec3::from_array(at);
                if (at.as_vec3() + Vec3::splat(0.5)).distance(player.pos) > USE_REACH {
                    continue;
                }
                let id = voxels.at(at);
                let held = scripts.held_by(pid);
                // what goes on comes out of their pockets, in survival; with
                // nothing it takes, or no room, the last thing comes off
                let puts = crate::holders::room_for(&voxels, at, held);
                let centre = at.as_vec3() + Vec3::splat(0.5);
                if puts && scripts.take_from(pid, held, 1) {
                    crate::holders::use_holder(&mut voxels, at, held);
                    heard.game("place", centre, 0.5, 1.0);
                } else if !puts {
                    if let crate::holders::Used::Took(t) = crate::holders::use_holder(&mut voxels, at, 0) {
                        scripts.give_to(pid, t, 1);
                        heard.game("place", centre, 0.4, 1.3);
                    }
                }
                scripts.use_block(pid, at, id);
            }
            Action::Sow(at) => {
                let at = IVec3::from_array(at);
                if (at.as_vec3() + Vec3::splat(0.5)).distance(player.pos) <= USE_REACH {
                    scripts.sow(pid, at);
                }
            }
            Action::UseBlock(at) if scripts.aims(pid) => {
                let at = IVec3::from_array(at).as_vec3() + Vec3::splat(0.5);
                if at.is_finite() {
                    scripts.use_item(pid, at - (player.pos + Vec3::Y * 1.5));
                }
            }
            Action::UseBlock(at) => {
                let at = IVec3::from_array(at);
                if (at.as_vec3() + Vec3::splat(0.5)).distance(player.pos) <= USE_REACH {
                    scripts.use_block(pid, at, voxels.at(at));
                }
            }
        }
    }
    // what holders broken by anything but a player held is gone with them
    voxels.dropped.clear();
    // tags whose wall was broken come off with it
    for at in crate::tagpass::stale(&voxels) {
        voxels.set_note(at, Default::default());
    }
    // in bed: once everyone in the world is, at night, it's morning
    beds.0.retain(|pid, at| players.iter().any(|p| p.id == *pid && p.pos.distance(*at) < 1.0));
    if !night(clock.time) {
        beds.0.clear();
    } else if !players.is_empty() && players.iter().all(|p| beds.0.contains_key(&p.id)) {
        beds.0.clear();
        clock.time = MORNING;
        scripts.set_day(clock.time);
        net.broadcast_morning(MORNING);
        if let Some(me) = me.as_mut() {
            me.woke = true;
        }
    }
    let w = &*voxels;
    creatures::step(&mut herd, w, dt, &mut rng.0);
    // players a mini game confines don't push creatures about: the canes and
    // the ball stay where they are whoever walks into them
    let people: Vec<Vec3> = players
        .iter()
        .filter(|p| {
            // nor does anyone standing in an area where nothing may change
            let held = voxels.arena.deciding(p.pos.floor().as_ivec3()).is_some_and(|a| matches!(a.rule, crate::arena::Rule::All));
            net.confine_of(p.id).is_none() && !held
        })
        .map(|p| p.pos)
        .collect();
    // the host's own player stays in the box a mini game gives them
    if let (Some(me), Some((lo, hi))) = (me.as_mut(), net.confine_of(my_id)) {
        let to = me.pos.clamp(lo, hi);
        if to != me.pos {
            me.pos = to;
            me.vel = Vec3::ZERO;
        }
    }
    // doors open for folk who open them, and shut behind them
    for (at, was, now) in creatures::doors(&mut herd, &mut voxels, &people, dt) {
        crate::net::block_sound(&mut heard, at, was, now);
    }
    let (v, h) = (&mut *voxels, &mut *herd);
    scripts.tick(v, h, dt);
    // after everything that moves them, so nothing ends a step inside another
    creatures::separate(h, v, &people);
    for t in std::mem::take(&mut scripts.out.toasts) {
        net.broadcast_toast(&t);
        toasts.push(t);
    }
    // creations that took or gave back a player's controls
    for (pid, creation) in scripts.focus_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().focus = creation;
        } else {
            net.send_focus(pid, creation);
        }
    }
    // what creations show players, and ask them
    let here: Vec<u32> = players.iter().map(|p| p.id).collect();
    for (pid, change) in scripts.ui_changes(&here) {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().show(change);
        } else {
            net.send_ui(pid, change);
        }
    }
    // what lies on the ground: new things, falling, being picked up
    shots.loot.hosted = true;
    for d in scripts.take_loot() {
        shots.loot.put(d.thing, d.count, d.at, d.vel, d.wait);
    }
    shots.loot.step(&voxels, dt);
    let walkers: Vec<(u32, Vec3)> = players.iter().map(|p| (p.id, p.pos)).collect();
    // trees falling: new ones, who they fall on, and where they come to rest
    shots.trunks.hosted = true;
    for (pivot, dir, cells, hurt) in scripts.take_trunks() {
        shots.trunks.fell(pivot, dir, cells, hurt);
    }
    let landed = shots.trunks.step_host(&mut voxels, &walkers, dt);
    for (pid, amount) in landed.hurt {
        scripts.hurt_player(pid, amount);
    }
    scripts.mark_fallen(&landed.lying);
    for (id, at) in landed.loose {
        shots.loot.put(id as crate::items::Thing, 1, at + Vec3::Y * 0.5, Vec3::ZERO, crate::loot::BROKEN_WAIT);
    }
    let falling = std::mem::take(&mut shots.trunks.news);
    if !falling.is_empty() {
        net.broadcast_trunks(falling);
    }
    for at in shots.loot.pick_up(&walkers, |pid, t, n| {
        if scripts.in_survival(pid) {
            scripts.give_to(pid, t, n)
        } else {
            0
        }
    }) {
        heard.game("place", at, 0.3, 1.7);
    }
    let fresh: Vec<u32> = players
        .iter()
        .filter(|p| p.id != my_id && !beds.2.contains(&p.id))
        .map(|p| p.id)
        .collect();
    for id in fresh {
        net.send_loot_to(id, &shots.loot.list);
        beds.2.insert(id);
    }
    beds.2.retain(|id| players.iter().any(|p| p.id == *id));
    let news = std::mem::take(&mut shots.loot.news);
    if !news.is_empty() {
        net.broadcast_loot(news);
    }
    // new survival players get the world's starting kit, once
    for (pid, got) in scripts.give_new_kits() {
        if got.is_empty() {
            continue;
        }
        let line = format!("Your starting kit: {}.", crate::script::kit_words(&got));
        if pid == my_id && me.is_some() {
            toasts.push(line);
        } else {
            net.tell(pid, &line);
        }
    }
    // blocks creations gave players or took from them
    for (pid, seq, changes) in scripts.pocket_changes() {
        if pid == my_id && me.is_some() {
            let me = me.as_mut().unwrap();
            me.change_pockets(&changes);
            me.pockets_seen = seq;
        } else {
            net.send_pockets(pid, seq, changes);
        }
    }
    // where the blows came from, ahead of the hurts themselves
    for (pid, from) in scripts.hurt_sources() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().hurt_from = Some(from);
        } else {
            net.send_hurt_from(pid, from);
        }
    }
    // creations that hurt or healed players
    for (pid, change, down_to) in scripts.health_changes() {
        if pid == my_id && me.is_some() {
            let me = me.as_mut().unwrap();
            if down_to > 0.0 && change < 0.0 {
                me.hurts.push((-change, down_to));
            } else {
                me.health_due += change;
            }
        } else {
            let survival = net.kept_of(pid).unwrap_or_else(|| scripts.in_survival(pid));
            if let Some(at) = net.send_health(pid, change, down_to, survival) {
                scripts.fell(pid, at);
            }
        }
    }
    // players creations sent somewhere (`world.send`)
    for (pid, to, name, facing) in scripts.send_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().sent = Some((to, name, facing));
        } else {
            net.send_to(pid, crate::net::Msg::Sent { at: to.to_array(), name, facing: facing.map(|f| f.to_array()) });
        }
    }
    // how fast creations let players heal by themselves
    for (pid, rate) in scripts.healing_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().healing = rate;
        } else {
            net.send_healing(pid, rate);
        }
    }
    // absorption creations gave players
    for (pid, points, seconds) in scripts.absorb_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().absorbing(points, seconds);
        } else {
            net.send_absorb(pid, points, seconds);
        }
    }
    // XP, and how much faster charms dig, for each player's own game
    for (pid, xp) in scripts.xp_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().xp = Some(xp);
        } else {
            net.send_to(pid, crate::net::Msg::Xp(xp));
        }
    }
    for (pid, at) in scripts.wake_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().wake = at.map(Vec3::from_array);
        } else {
            net.send_to(pid, crate::net::Msg::Do(crate::commands::Do::Wake(at)));
        }
    }
    for (pid, done) in scripts.goal_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().done = Some(done.into_iter().collect());
        } else {
            net.send_to(pid, crate::net::Msg::Done(done));
        }
    }
    for (pid, n) in scripts.haste_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().haste = n;
        } else {
            net.send_to(pid, crate::net::Msg::Haste(n));
        }
    }
    // the camera, look, music, uniform and moves games give
    for (pid, s) in scripts.stage_changes() {
        net.set_stage(pid, &s);
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().stage = s;
        } else {
            net.send_to(pid, crate::net::Msg::Stage(Box::new(s)));
        }
    }
    for (pid, p) in scripts.pushes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().pushed(Vec3::from_array(p));
        } else {
            net.free_move(pid, 1.5);
            net.send_to(pid, crate::net::Msg::Push(p));
        }
    }
    // what perks a player has now, for their own game to apply
    for (pid, perks) in scripts.perk_changes() {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().perks = perks;
        } else {
            net.send_to(pid, crate::net::Msg::Perks(perks.to_vec()));
        }
    }
    // what creations have players carry, for every game here
    if let Some(carried) = scripts.carried_changes() {
        net.broadcast_carried(carried);
    }
    // what tools dig faster and what blocks give, for every game here
    if let Some(digging) = scripts.digging_changes() {
        if let Some(me) = me.as_mut() {
            me.rules.digging = digging.iter().copied().collect();
        }
        net.broadcast_digging(digging);
    }
    if let Some(drops) = scripts.drops_changes() {
        if let Some(me) = me.as_mut() {
            me.rules.drops = drops.iter().copied().collect();
        }
        net.broadcast_drops(drops);
    }
    // messages creations sent their client halves
    for (pid, note) in scripts.net_changes(&here) {
        if pid == my_id && me.is_some() {
            me.as_mut().unwrap().notes.push(note);
        } else {
            net.send_note(pid, note);
        }
    }
    // sounds creations played, to whoever's near
    for (pid, play) in scripts.sound_changes() {
        if pid == my_id && me.is_some() {
            heard.0.push(play);
        } else {
            net.send_sound(pid, play);
        }
    }
    // shots creations set off and that came down, for every game to draw
    for news in std::mem::take(&mut scripts.shot_news) {
        if me.is_some() {
            match &news {
                crate::script::ShotNews::Flew(f) => shots.add(f.clone()),
                crate::script::ShotNews::Gone(id) => shots.gone(*id),
            }
        }
        net.broadcast_shot(&news);
    }
    for (pid, v) in std::mem::take(&mut scripts.out.throws) {
        herd.riders.remove(&pid);
        if pid == my_id && me.is_some() {
            throw(me.as_mut().unwrap(), v);
        } else {
            net.throw(pid, v);
        }
    }
    let scores = std::mem::take(&mut scripts.out.scores);
    if !scores.is_empty() {
        let mut shared = scripts.shared.lock().unwrap();
        for (creation, board, lower, pid, value, add) in scores {
            let Some(p) = players.iter().find(|p| p.id == pid) else { continue };
            // a command changed this round
            if shared.rounds.get(&creation).is_some_and(|r| !r.counts()) {
                continue;
            }
            let handle = net.handle_of(pid);
            let kept = crate::portals::Scored { creation, board, lower, add, name: p.name.clone(), handle, value };
            shared.boards.take(&kept);
            if let Some(out) = shared.scores_out.as_mut() {
                if out.len() < 4096 {
                    out.push(kept);
                }
            }
        }
    }
    for (pid, link, note) in std::mem::take(&mut scripts.out.sends) {
        // the player at this screen is the world; they can't be sent away
        if pid == my_id && me.is_some() {
            continue;
        }
        let address = net.rules().and_then(|r| r.links.get(&link).cloned());
        if let Some(address) = address {
            net.send_away(pid, &address, &note);
        }
    }
}

pub fn throw(me: &mut Me, v: Vec3) {
    me.riding = None;
    me.pos += Vec3::Y * 0.3;
    me.vel = v;
}

/// Keeps `me.riding` in step with who the creatures say is riding them.
pub fn riding(herd: Res<Herd>, net: Res<Net>, mut me: ResMut<Me>) {
    let now = herd.bodies.values().find(|b| b.rider == Some(net.my_id)).map(|b| b.id);
    if me.riding.is_some() && now.is_none() {
        // got off: step down beside it
        if let Some(b) = me.riding.and_then(|id| herd.bodies.get(&id)) {
            if me.vel.length() < 0.5 {
                let side = Vec3::new(b.forward().z, 0.0, -b.forward().x);
                me.pos = b.pos + side * (b.half.x + 0.7) + Vec3::Y * 0.3;
            }
        }
    }
    me.riding = now;
}

pub fn labels(herd: Res<Herd>, net: Res<Net>, green: Res<Green>, lib: Res<Library>, settings: Res<Settings>, me: Res<Me>, voxels: Res<crate::world::Voxels>, mut labels: ResMut<Labels>) {
    labels.0.clear();
    // names and speech show when asked for or when aimed at, and never through a wall
    let seen = |p: Vec3| {
        let eye = me.eye();
        let d = p - eye;
        let len = d.length();
        len < 1.0 || crate::player::raycast(&voxels, eye, d / len, len).is_none()
    };
    // the Lobby's plaza has none of the Green's arches
    let showcase = shows_arches(voxels.seed);
    for (i, s) in green.arches(&lib).iter().enumerate().filter(|_| showcase) {
        if let Some(s) = s {
            labels.0.push((green::arch_at(i) + Vec3::Y * 5.6, green::describe(s, &lib).0, None));
        }
    }
    for b in herd.bodies.values() {
        if let Some((text, _)) = b.says.as_ref().filter(|_| (settings.name_tags || me.aim_body == Some(b.id)) && seen(b.pos + Vec3::Y * (b.half.y + 0.7))) {
            labels.0.push((b.pos + Vec3::Y * (b.half.y + 0.7), text.clone(), None));
        }
    }
    // looking right at someone shows their name even with names off
    for p in net.remote_players().into_iter().filter(|p| settings.name_tags || me.aim_player == Some(p.id)) {
        if !seen(p.pos + Vec3::Y * 2.2) {
            continue;
        }
        labels.0.push((p.pos + Vec3::Y * 2.2, if settings.streamer && !p.ai { crate::streamer::name(p.id) } else { p.name.clone() }, crate::commands::marks::color(p.team)));
    }
}

/// Starts (or restarts) a creation in this world: on the host it runs here
/// and goes to everyone; a guest sends it to the host.
pub fn bring(id: &str, lib: &mut Library, scripts: &mut Scripts, herd: &mut Herd, net: &mut Net, toasts: &mut Toasts) {
    let _ = bring_checked(id, lib, scripts, herd, net, toasts);
}

/// As `bring`, saying why a creation didn't start (it keeps the last
/// version that did).
pub fn bring_checked(id: &str, lib: &mut Library, scripts: &mut Scripts, herd: &mut Herd, net: &mut Net, toasts: &mut Toasts) -> Result<(), String> {
    // as it is on disk now: it may have been edited while it wasn't running
    lib.refresh(id);
    let Some(c) = lib.list.get(id).cloned() else { return Err(format!("there's no creation called {id}")) };
    // a screen creation runs here alone, in any world: it never goes to the host
    if c.manifest.on_screen_only() {
        if c.manifest.client.is_none() {
            return Err("a screen creation needs a client file".into());
        }
        lib.set_screen(&c.id, true);
        return Ok(());
    }
    if let Role::Client(_) = net.role {
        net.send_creation(&c);
        return Ok(());
    }
    match scripts.start(&c, herd) {
        Ok(()) => {
            if !lib.running.contains(&c.id) {
                lib.running.push(c.id.clone());
            }
            if let Some(vm) = scripts.vms.get_mut(&c.id) {
                vm.error = None;
            }
            net.broadcast_creation(&c);
            Ok(())
        }
        Err(e) => {
            if let Some(vm) = scripts.vms.get_mut(&c.id) {
                vm.error = Some(e.clone());
                vm.log.push(format!("error: {e}"));
            }
            toasts.push(format!("{} has a problem: {e}", c.manifest.name));
            Err(e)
        }
    }
}

/// Hot reload: files saved in an editor, and knobs turned in Tweak.
#[allow(clippy::too_many_arguments)]
pub fn reloads(
    time: Res<Time>,
    mut lib: ResMut<Library>,
    mut scripts: ResMut<Scripts>,
    mut herd: ResMut<Herd>,
    mut net: ResMut<Net>,
    mut toasts: ResMut<Toasts>,
    mut edits: ResMut<KnobEdits>,
    mut focus: ResMut<Focus>,
) {
    lib.watch(time.delta_secs());
    for id in std::mem::take(&mut lib.changed) {
        let name = lib.list.get(&id).map(|c| c.manifest.name.clone()).unwrap_or_default();
        let before = crate::time::Instant::now();
        bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
        let ok = scripts.vms.get(&id).map(|v| v.error.is_none()).unwrap_or(false);
        if ok {
            toasts.push(format!("{name} reloaded in {} ms", before.elapsed().as_millis().max(1)));
        }
    }
    let now = time.elapsed_secs();
    for (id, key, v) in std::mem::take(&mut edits.0) {
        if let Some(c) = lib.list.get_mut(&id) {
            c.knobs.insert(key.clone(), v.clone());
        }
        // show the new value at once, then reload when the stick settles
        if let Some(vm) = scripts.vms.get_mut(&id) {
            if let Some(k) = vm.knobs.iter_mut().find(|k| k.key == key) {
                k.value = v;
            }
        }
        focus.reload_at = Some((id, now + 0.12));
    }
    if let Some((id, at)) = focus.reload_at.clone() {
        if now >= at {
            focus.reload_at = None;
            lib.save_knobs();
            if let Role::Client(_) = net.role {
                if let Some(c) = lib.list.get(&id) {
                    net.send_tweak(&id, &c.knobs);
                }
            } else {
                bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
            }
        }
    }
}

/// What the menus' buttons do.
#[allow(clippy::too_many_arguments)]
pub fn do_acts(
    mut acts: ResMut<Acts>,
    mut focus: ResMut<Focus>,
    mut lib: ResMut<Library>,
    mut scripts: ResMut<Scripts>,
    mut herd: ResMut<Herd>,
    mut net: ResMut<Net>,
    mut toasts: ResMut<Toasts>,
    mut settings: ResMut<Settings>,
    mut me: ResMut<Me>,
    mut voxels: ResMut<Voxels>,
    mut info: ResMut<WorldInfo>,
    shares: Res<ShareJobs>,
    mut green: ResMut<Green>,
    mut actions: ResMut<Actions>,
    mut exit: MessageWriter<AppExit>,
    (mut boxes, mut shots, mut huds): (Option<ResMut<crate::hitfx::HitBoxes>>, Option<ResMut<crate::shots::Shots>>, Option<ResMut<crate::hud::Screens>>),
) {
    // what the Green's arches can offer, asked for now and then while playing
    if info.in_world && green.asked.is_none_or(|t| t.elapsed().as_secs_f32() > green::ASK_EVERY) {
        green.asked = Some(crate::time::Instant::now());
        // until a player says how old they are, only what's for all ages
        shares.green(&Who { young: settings.young || !settings.age_asked, ..Who::of(&settings) });
        // whether this account is a play tester's, for Send feedback
        if focus.account.is_none() && settings.age_asked {
            shares.account_quietly(&Who::of(&settings));
        }
        if !settings.young && settings.age_asked {
            shares.tag_pass(&Who::of(&settings));
        }
    }
    // what's on the cursor goes back in the pockets when no screen of squares is open
    if !matches!(focus.screen, Screen::Backpack | Screen::Chest | Screen::Find) {
        if me.cursor.is_some() || me.fetching.is_some() {
            if me.put_cursor_away() > 0 {
                toasts.push("No room to put away what you were holding");
            }
        }
        focus.drag = None;
    }
    if focus.cursor != me.cursor {
        focus.cursor = me.cursor;
    }
    // the backpack shows what's carried now (a creation may give or take while it's open)
    if matches!(focus.screen, Screen::Backpack | Screen::Chest | Screen::Find) && focus.pockets != me.pockets {
        focus.pockets = me.pockets;
    }
    // what's laid in the grid is no more than what's carried
    if focus.screen == Screen::Backpack && focus.craft_size > 0 {
        focus.trim_grid();
    }
    // the goals show what's done now
    if focus.screen == Screen::Goals {
        let done = me.done.clone().unwrap_or_default();
        if focus.goals_done != done {
            focus.goals_done = done;
        }
    }
    // the item guide's + shows while a table is in reach
    if focus.screen == Screen::Guide {
        let near = table_near(&voxels, me.pos);
        if near != focus.near_table {
            focus.near_table = near;
        }
    }
    let mut later = vec![];
    // a helper's publish the player already said yes to, in the helper's chat
    if focus.agent_share.as_ref().is_some_and(|a| a.confirmed && !a.sharing) {
        acts.0.push(Act::AgentShare(true));
    }
    for act in std::mem::take(&mut acts.0) {
        // the first time anything goes online, ask who's playing
        if !settings.age_asked && goes_online(&act) {
            focus.status.clear();
            focus.go(Screen::Age(Box::new(act)));
            continue;
        }
        // a younger player's new friends wait for a parent's OK
        let (act, approved) = match act {
            Act::Approved(a) => (*a, true),
            a => (a, false),
        };
        if !approved && settings.young && settings.friends_ok && matches!(act, Act::AddFriend(_) | Act::AnswerFriend(_, true)) {
            if settings.parent_pin.is_empty() {
                focus.status = "New friends need a parent's OK: ask a parent to set a PIN, under Settings, Family.".into();
            } else {
                focus.fields.remove("okpin");
                focus.status.clear();
                focus.go(Screen::ParentOk(Box::new(act)));
            }
            continue;
        }
        if !approved && settings.young && act == Act::HelperOn(true) {
            if settings.parent_pin.is_empty() {
                focus.status = "This needs a parent's OK: ask a parent to set a PIN, under Settings, Family.".into();
            } else {
                focus.fields.remove("okpin");
                focus.status.clear();
                focus.go(Screen::ParentOk(Box::new(act)));
            }
            continue;
        }
        match act {
            Act::Resume => focus.go(Screen::Playing),
            Act::ThrowAway => {
                let (said, toss) = me.throw_away(false, settings.survival);
                toasts.push(said);
                if let Some(slot) = toss {
                    actions.0.push((
                        net.my_id,
                        Action::Toss {
                            slot,
                            all: false,
                            dir: me.forward().to_array(),
                        },
                    ));
                }
                focus.go(Screen::Playing);
            }
            Act::HitBoxes => {
                if let Some(b) = boxes.as_mut() {
                    b.0 = !b.0;
                    toasts.push(if b.0 { "Hit boxes shown".to_string() } else { "Hit boxes hidden".to_string() });
                }
                focus.go(Screen::Playing);
            }
            Act::CycleMode | Act::Spectate if !net.cheats_here() => toasts.push("Cheats are off in this world."),
            Act::CycleMode => {
                // creative, then survival, then spectator
                let (survival, spectator) = if settings.spectator { (false, false) } else if settings.survival { (true, true) } else { (true, false) };
                settings.survival = survival;
                settings.spectator = spectator;
                settings.save();
                toasts.push(format!("Game mode: {}", crate::commands::mode_name(&settings)));
            }
            Act::Spectate => {
                settings.spectator = !settings.spectator;
                toasts.push(if settings.spectator { "Spectator: you float and watch".to_string() } else { "You're back in the game".to_string() });
                focus.go(Screen::Playing);
            }
            Act::SetAge(young) => {
                settings.age_asked = true;
                settings.young = young;
                // younger players' friends never see their address
                settings.through_relay |= young;
                settings.save();
                let back = if info.in_world { Screen::Pause } else { Screen::Title };
                if let Screen::Age(next) = std::mem::replace(&mut focus.screen, back) {
                    later.push(*next);
                }
            }
            Act::OpenParents => {
                focus.parents_open = settings.parent_pin.is_empty();
                focus.fields.remove("pin");
                focus.fields.remove("newpin");
                focus.status.clear();
                focus.go(Screen::Parents);
            }
            Act::UnlockParents(pin) => {
                let now = crate::time::Instant::now();
                focus.pin_misses.retain(|t| now.duration_since(*t).as_secs() < 300);
                focus.fields.remove("pin");
                if focus.pin_misses.len() >= 5 {
                    focus.status = "That's a lot of tries: wait a few minutes.".into();
                } else if settings.pin_matches(&pin) {
                    focus.parents_open = true;
                    focus.parents_page = 0;
                    focus.status.clear();
                } else {
                    focus.pin_misses.push(now);
                    focus.status = "That isn't the PIN.".into();
                }
            }
            Act::SetPin(pin) => {
                let pin = pin.trim().to_string();
                if !focus.parents_open {
                    continue;
                }
                if (4..=8).contains(&pin.len()) && pin.chars().all(|c| c.is_ascii_digit()) {
                    settings.parent_pin = settings.pin_hash(&pin);
                    settings.save();
                    focus.fields.remove("newpin");
                    focus.status = "PIN set. Only someone who knows it can change these now.".into();
                } else {
                    focus.status = "A PIN is 4 to 8 numbers.".into();
                }
            }
            Act::PlayAlone => {
                info.in_world = true;
                focus.go(Screen::Playing);
            }
            Act::Host => {
                match net.host(&settings.name) {
                    Ok(addr) => {
                        toasts.push(format!("Your world is open. Friends on this network can join; or give them {addr}"));
                        info.in_world = true;
                        focus.go(Screen::Playing);
                    }
                    Err(e) => toasts.push(format!("Couldn't open the world to friends: {e}")),
                }
            }
            Act::PlayOfficial => {
                net.going = None;
                focus.status = "Finding the official server...".into();
                shares.official(&Who::of(&settings));
            }
            Act::JoinOfficialGame(address, world) => {
                // the server there sends a player on to a copy by the game's name
                let arcade = crate::arcade::code_of(&world);
                let name = focus.seat.as_ref().filter(|s| Some(&s.code) == arcade.as_ref()).map(|s| s.name.clone()).unwrap_or_else(|| official_name(&focus, &address, &world));
                focus.discover.going = Some(crate::discover::Recent { what: "official".into(), id: address.clone(), name, world: world.clone(), key: arcade.clone().unwrap_or_default(), ..Default::default() });
                net.going = Some((world, None));
                focus.status = "Joining...".into();
                if arcade.is_none() {
                    toasts.push("The official worlds are being play tested: they may be reset now and then.".to_string());
                }
                shares.pass(&Who::of(&settings), &address);
            }
            Act::OpenPortals => {
                focus.status.clear();
                focus.go(Screen::Portals);
            }
            Act::Portal(to) => {
                actions.0.push((net.my_id, Action::Portal(to)));
                focus.go(Screen::Playing);
            }
            Act::OpenServers => {
                focus.servers.clear();
                focus.status.clear();
                focus.go(Screen::Servers);
                if settings.servers {
                    shares.servers(&Who::of(&settings));
                }
            }
            Act::JoinLink(addr) => {
                focus.fields.insert("address".into(), addr);
                net.listen_lan();
                focus.status.clear();
                focus.go(Screen::Join);
            }
            Act::OpenJoin => {
                net.listen_lan();
                focus.status.clear();
                focus.go(Screen::Join);
                // friends' worlds open now, once it's known who's playing
                if settings.age_asked && settings.join_worlds {
                    shares.worlds(&Who::of(&settings));
                }
            }
            Act::JoinCode(code) => {
                let code = crate::share::clean_code(&code);
                if !settings.join_worlds {
                    focus.status = "A parent turned off joining friends' worlds.".into();
                } else if code.len() == 8 {
                    // 8 letters is a creation, world or game from the market, not a world someone has open
                    focus.status = format!("{} is a code from the market, not a world a friend has open. Loading it into My worlds...", crate::ui::pretty_code(&code));
                    toasts.push(focus.status.clone());
                    shares.load(&Who::of(&settings), &code, None);
                } else if code.len() != 6 {
                    focus.status = "A world code is 6 letters and numbers, like K7F-Q2M. Codes from a world's page on the market are 8; use Load a code for those.".into();
                    toasts.push(focus.status.clone());
                } else {
                    focus.status = format!("Asking the market for {}...", crate::ui::pretty_world_code(&code));
                    shares.join_world(&Who::of(&settings), &code);
                }
            }
            Act::OpenShareWorld => {
                focus.status.clear();
                focus.go(Screen::ShareWorld);
            }
            Act::ShareWorld => {
                if !settings.share_worlds || info.joined || focus.shared.is_some() {
                    continue;
                }
                // only a party there is can be shared with
                if settings.world_who == "party" && focus.live.with_others().is_none() {
                    settings.world_who = "friends".into();
                }
                focus.status = "Sharing...".into();
                let secret = crate::p2p::new_key();
                let beat = world_beat(&net, &settings, &voxels, &crate::p2p::key_text(&secret), false);
                shares.share_world(&Who::of(&settings), beat, Some(secret));
            }
            Act::WorldWho => {
                let party = focus.live.with_others().is_some();
                settings.world_who = match settings.world_who.as_str() {
                    "friends" if party => "party",
                    "code" => "friends",
                    _ => "code",
                }
                .into();
                settings.save();
                // the market keeps who may join: tell it now
                if let Some((_, key, _)) = net.shared() {
                    let beat = world_beat(&net, &settings, &voxels, key, false);
                    shares.share_world(&Who::of(&settings), beat, None);
                }
            }
            Act::NewWorldCode => {
                if let Some((_, key, _)) = net.shared() {
                    focus.status = "Asking for a new code...".into();
                    let beat = world_beat(&net, &settings, &voxels, key, true);
                    shares.share_world(&Who::of(&settings), beat, None);
                }
            }
            Act::StopSharing => {
                if let Some(w) = focus.shared.take() {
                    shares.stop_world(&Who::of(&settings), &w.code);
                }
                net.stop_sharing();
                focus.status = "Your world isn't shared any more. Friends who came with its code have left.".into();
            }
            Act::OpenInvite => {
                focus.status.clear();
                focus.go(Screen::Invite);
                shares.friends(&Who::of(&settings));
            }
            Act::InviteFriend(handle) => {
                if let Some(code) = focus.shared.as_ref().map(|w| w.code.clone()) {
                    focus.status = "Inviting...".into();
                    shares.invite(&Who::of(&settings), &code, &handle);
                }
            }
            Act::OpenFriends => {
                focus.status.clear();
                focus.fields.remove("friendcode");
                focus.more_asking = false;
                focus.go(Screen::Friends);
                shares.friends(&Who::of(&settings));
                shares.follows(&Who::of(&settings));
                if settings.join_worlds {
                    shares.worlds(&Who::of(&settings));
                }
            }
            Act::OpenFriendsMade => {
                focus.status.clear();
                focus.made_at = 0;
                focus.go(Screen::FriendsMade);
                // what's here stays while the market is asked again
                shares.friends_made(&Who::of(&settings), 0);
                if focus.friends.is_none() {
                    shares.friends(&Who::of(&settings));
                }
            }
            Act::OpenFriendMade(code) => {
                focus.status.clear();
                focus.go(Screen::FriendMade(code));
            }
            Act::MadeWho(way) => {
                let makers = focus.friends_made.as_deref().map(crate::ui::made_makers).map_or(0, |m| m.len());
                focus.made_who = (focus.made_who as i64 + way as i64).rem_euclid(makers as i64 + 1) as usize;
                focus.made_at = 0;
            }
            Act::MadePage(way) => {
                let shown = crate::ui::made_shown(&focus).len();
                let step = crate::ui::MADE_PER_SCREEN;
                let to = if way < 0 { focus.made_at.saturating_sub(step) } else { focus.made_at + step };
                if to < shown {
                    focus.made_at = to;
                }
            }
            Act::MadeMore => {
                let have = focus.friends_made.as_ref().map_or(0, |l| l.len());
                focus.status = "Asking the market...".into();
                shares.friends_made(&Who::of(&settings), have);
            }
            Act::AddMade(code) => {
                let code = crate::share::clean_code(&code);
                focus.status = "Adding...".into();
                focus.quiet.push(code.clone());
                shares.load(&Who::of(&settings), &code, None);
            }
            Act::AddFriend(code) => {
                if settings.young && crate::share::clean_code(&code).len() != 8 {
                    focus.status = "A friend code is 8 letters and numbers, like N8GT-3WFA.".into();
                    continue;
                }
                if code.trim().is_empty() {
                    focus.status = "Type their username, like @sam, or their friend code.".into();
                    continue;
                }
                focus.fields.remove("friendcode");
                focus.status = "Sending...".into();
                shares.add_friend(&Who::of(&settings), &code);
                if focus.screen != Screen::Friends {
                    focus.go(Screen::Friends);
                }
            }
            Act::MoreAsking => focus.more_asking = true,
            Act::NoToMore => shares.no_to_more(&Who::of(&settings)),
            Act::AnswerFriend(id, yes) => {
                shares.answer_friend(&Who::of(&settings), id, yes);
                if focus.screen != Screen::Friends {
                    focus.go(Screen::Friends);
                }
            }
            Act::ParentOk(pin) => {
                let now = crate::time::Instant::now();
                focus.pin_misses.retain(|t| now.duration_since(*t).as_secs() < 300);
                focus.fields.remove("okpin");
                if focus.pin_misses.len() >= 5 {
                    focus.status = "That's a lot of tries: wait a few minutes.".into();
                } else if settings.pin_matches(&pin) {
                    focus.status.clear();
                    if let Screen::ParentOk(next) = std::mem::replace(&mut focus.screen, Screen::Friends) {
                        later.push(Act::Approved(next));
                    }
                } else {
                    focus.pin_misses.push(now);
                    focus.status = "That isn't the PIN.".into();
                }
            }
            Act::OpenFriend(handle) => {
                focus.status.clear();
                focus.go(Screen::Friend(handle));
            }
            Act::RemoveFriend(handle) => {
                focus.status = "Removing...".into();
                shares.unfriend(&Who::of(&settings), &handle, false);
                focus.go(Screen::Friends);
            }
            Act::BlockFriend(handle) => {
                focus.status = "Blocking...".into();
                shares.unfriend(&Who::of(&settings), &handle, true);
                focus.go(Screen::Friends);
            }
            Act::Unblock(handle) => shares.unblock(&Who::of(&settings), &handle),
            Act::NewFriendCode => {
                focus.status = "Making a new code...".into();
                shares.new_friend_code(&Who::of(&settings));
            }
            Act::JoinAddress(addr) => {
                let addr = addr.trim().to_string();
                if addr.is_empty() {
                    focus.status = "Type an address first, like 192.168.1.20".into();
                    continue;
                }
                let named = focus.servers.iter().find(|s| s.address == addr).map(|s| s.name.clone());
                focus.discover.going = Some(crate::discover::Recent { what: "server".into(), id: addr.clone(), name: named.unwrap_or_else(|| crate::ui::host(&addr).to_string()), ..Default::default() });
                // the market vouches for who we are, for worlds that ask
                focus.status = format!("Joining {addr}...");
                shares.pass(&Who::of(&settings), &addr);
            }
            Act::OpenCode => {
                focus.status.clear();
                focus.go(Screen::Code);
            }
            Act::LoadCode(code) => {
                if let Some(name) = code.trim().to_ascii_lowercase().strip_prefix("v/").and_then(crate::share::video_name) {
                    acts.0.push(Act::Video(crate::video::Ask::From(name)));
                    continue;
                }
                let code = crate::share::clean_code(&code);
                if code.len() == 6 {
                    // 6 is a world a friend has open: join it, as Join a world does
                    acts.0.push(Act::JoinCode(code));
                    continue;
                }
                if code.len() != 8 {
                    focus.status = "A code is 8 letters and numbers (a friend's open world is 6: Join a world).".into();
                    continue;
                }
                focus.status = format!("Fetching {}...", crate::ui::pretty_code(&code));
                shares.load(&Who::of(&settings), &code, None);
            }
            Act::OpenLibrary => {
                // creations made by a tool since the game started
                lib.rescan_mine();
                // the player's own on the market: what was kept shows at once,
                // and the market is asked again (only once anything has gone online)
                if focus.my_made.is_none() {
                    focus.my_made = crate::share::cached_mine(&Who::of(&settings));
                }
                if settings.age_asked {
                    shares.my_made(&Who::of(&settings));
                }
                focus.go(Screen::Library)
            }
            Act::OpenUnpublish(id) => {
                focus.status.clear();
                focus.uses = None;
                if let Some(m) = lib.marks.get(&id) {
                    shares.uses(&Who::of(&settings), &m.code);
                }
                focus.go(Screen::Unpublish(id));
            }
            Act::UnpublishDo(id, mode) => {
                if let Some(m) = lib.marks.get(&id) {
                    focus.status = "Asking the market...".into();
                    shares.unpublish(&Who::of(&settings), &m.code, &mode);
                }
            }
            Act::DraftOut(id) => {
                if !settings.sharing {
                    focus.status = "A parent turned sharing off.".into();
                } else if let Some(c) = lib.list.get(&id).filter(|c| c.editable()) {
                    focus.status = "Sending it...".into();
                    shares.draft(&Who::of(&settings), c.payload(), lib.drafts.get(&id).map(|d| d.code.clone()), c.manifest.from.clone(), c.cover());
                }
            }
            Act::DraftEnd(id) => {
                if let Some(d) = lib.drafts.get(&id) {
                    focus.status = "Asking the market...".into();
                    shares.unpublish(&Who::of(&settings), &d.code, "withdraw");
                }
            }
            Act::OpenGoBack(id) => {
                focus.status.clear();
                focus.go(Screen::GoBack(id));
            }
            Act::OpenDraft(id) => {
                focus.status.clear();
                focus.go(Screen::TestDraft(id));
            }
            Act::OpenUndo(id) => {
                focus.status.clear();
                focus.go(Screen::Undo(id));
            }
            Act::GoBackDo(id) => {
                if let Some(m) = lib.marks.get(&id) {
                    focus.status = "Asking the market...".into();
                    shares.go_back(&Who::of(&settings), &m.code);
                }
            }
            Act::OpenMyMade(code) => {
                focus.status.clear();
                focus.go(Screen::MyMade(code));
            }
            Act::GetMine(code, bring) => {
                let code = crate::share::clean_code(&code);
                focus.status = "Getting it...".into();
                focus.mine_get.push((code.clone(), bring));
                shares.load(&Who::of(&settings), &code, None);
            }
            Act::OpenBlocks if me.no_hotbar() || info.backpack_off => {}
            Act::OpenBlocks if settings.survival => {
                // in survival, the backpack: on the slot in hand
                focus.pockets = me.pockets;
                // a search left from last time would hide the squares
                focus.fields.remove("pack_search");
                focus.go(Screen::Backpack);
                // with a grid to make things on, when something here says how
                focus.craft_size = if crate::recipes::has_grid() { 2 } else { 0 };
                let (_, items) = crate::ui::menu_items(&focus, &lib, &scripts, &settings, &info);
                focus.sel = items.iter().position(|i| i.kind == crate::ui::Kind::Slot(me.slot)).unwrap_or(0);
            }
            Act::Slot(i, one) => {
                if me.cursor.is_some() {
                    put_down(&mut me, &mut focus, Spot::Slot(i), one);
                } else {
                    pick_up(&mut me, &mut focus, Spot::Slot(i), one);
                }
                focus.pockets = me.pockets;
            }
            Act::OpenTable => {
                focus.pockets = me.pockets;
                focus.fields.remove("pack_search");
                focus.go(Screen::Backpack);
                focus.craft_size = 3;
                focus.sel = 0;
            }
            Act::Cell(k, one) if focus.craft_size > 0 => {
                if me.cursor.is_some() {
                    put_down(&mut me, &mut focus, Spot::Cell(k), one);
                } else {
                    pick_up(&mut me, &mut focus, Spot::Cell(k), one);
                }
                focus.pockets = me.pockets;
            }
            Act::Spread(spots) => {
                spread(&mut me, &mut focus, &spots);
                focus.pockets = me.pockets;
            }
            Act::DropCursor => {
                // a click outside the menu throws away what's held
                if let Some((t, n)) = me.cursor.take() {
                    me.fetching = None;
                    if settings.survival {
                        toasts.push(format!("Dropped {}", crate::items::name(t)));
                        actions.0.push((net.my_id, Action::TossThing { thing: t, n, dir: me.forward().to_array() }));
                    }
                }
                focus.pockets = me.pockets;
            }
            Act::PutAway => {
                if me.put_cursor_away() > 0 {
                    toasts.push("No room to put it away");
                }
                focus.pockets = me.pockets;
            }
            Act::ToGrid(i) if focus.craft_size > 0 => {
                let s = focus.shown().0[i];
                let size = focus.craft_size as usize;
                if !s.empty() {
                    let most = crate::items::stack(s.thing).max(1);
                    let squares: Vec<usize> = (0..size * size).map(|k| focus.cell_of(k)).collect();
                    let at = squares.iter().copied().find(|&c| focus.cells[c].1 > 0 && focus.cells[c].0 == s.thing && focus.cells[c].1 < most).or_else(|| squares.iter().copied().find(|&c| focus.cells[c].1 == 0));
                    if let Some(c) = at {
                        let held = if focus.cells[c].1 > 0 { focus.cells[c].1 } else { 0 };
                        focus.cells[c] = (s.thing, held + s.count.min(most - held));
                        focus.grid_pick = 0;
                    }
                }
            }
            Act::FromGrid(k) if focus.craft_size > 0 => {
                // what lies on a square is only set aside from the pockets
                let c = focus.cell_of(k);
                focus.cells[c] = (0, 0);
                focus.grid_pick = 0;
            }
            Act::ClearGrid => {
                focus.cells = [(0, 0); 9];
                focus.grid_pick = 0;
            }
            Act::ResultNext => {
                let n = focus.grid_matches().len().max(1);
                focus.grid_pick = (focus.grid_pick + 1) % n;
            }
            Act::Result(all) if focus.craft_size > 0 => {
                let found = focus.grid_matches();
                if !found.is_empty() {
                    let pick = focus.grid_pick % found.len();
                    let m = &found[pick];
                    let times = if all { m.times.min(crate::script::MAX_GRID_TIMES) } else { 1 };
                    if !all {
                        // one made, held on the cursor to put where it's wanted
                        let Some(t) = crate::items::by_name(&m.row.give) else { continue };
                        let held = match me.cursor {
                            None => 0,
                            Some((c, k)) if c == t => k,
                            Some(_) => {
                                toasts.push("Put down what you're holding first");
                                continue;
                            }
                        };
                        let coming = match me.fetching {
                            None => 0,
                            Some((f, k)) if f == t => k,
                            Some(_) => continue,
                        };
                        if held + coming + m.row.n > crate::items::stack(t) {
                            toasts.push("There's no room on the cursor for more");
                            continue;
                        }
                        me.fetching = Some((t, coming + m.row.n));
                    }
                    let cells: Vec<(u8, String, u32)> = focus.cells.iter().enumerate().filter(|(_, c)| c.1 > 0).map(|(i, c)| (i as u8, crate::items::name(c.0).to_string(), c.1)).collect();
                    actions.0.push((net.my_id, Action::CraftGrid { size: focus.craft_size, cells, pick: pick as u8, times: times as u8 }));
                    // what it took leaves the squares at once, the pockets when the host says
                    for (name, k) in &m.used {
                        let Some(t) = crate::items::by_name(name) else { continue };
                        let mut left = k * times;
                        for c in focus.cells.iter_mut().filter(|c| c.0 == t && c.1 > 0) {
                            let take = left.min(c.1);
                            c.1 -= take;
                            left -= take;
                            if c.1 == 0 {
                                *c = (0, 0);
                            }
                        }
                    }
                    focus.grid_pick = 0;
                }
            }
            Act::OpenGuide => {
                focus.guide_page = 0;
                focus.near_table = table_near(&voxels, me.pos);
                focus.go(Screen::Guide);
                // ready to type a search
                let (_, items) = crate::ui::menu_items(&focus, &lib, &scripts, &settings, &info);
                focus.sel = items.iter().position(|i| matches!(i.kind, crate::ui::Kind::Field { .. })).unwrap_or(0);
            }
            Act::Guide(t, used) => {
                focus.guide = Some((t, used));
                focus.guide_page = 0;
            }
            Act::GuideMore => {
                let pages = crate::ui::guide_recipes(&focus).len().div_ceil(crate::ui::GUIDE_RECIPES).max(1);
                focus.guide_page = (focus.guide_page + 1) % pages;
            }
            Act::UseRecipe(creation, station, index) => {
                if focus.near_table {
                    actions.0.push((net.my_id, Action::UseRecipe { creation, station, index: index as u16 }));
                }
            }
            Act::StashTake(i, half) | Act::StashQuick(i, half) => {
                let to_cursor = matches!(act, Act::StashTake(..));
                if let Some(p) = focus.panel.clone() {
                    if let Some((name, count)) = p.things.get(i) {
                        let thing = crate::items::by_name(name);
                        let most = thing.map(crate::items::stack).unwrap_or(1).max(1) as u32;
                        let mut n = (*count).min(most);
                        n = if half { n.div_ceil(2) } else { n };
                        if to_cursor {
                            // it lands on the cursor, if that's empty or holds the same
                            let Some(t) = thing else { continue };
                            let held = match me.cursor {
                                None => 0,
                                Some((c, k)) if c == t => k,
                                Some(_) => {
                                    toasts.push("Put down what you're holding first");
                                    continue;
                                }
                            };
                            let coming = match me.fetching {
                                None => 0,
                                Some((f, k)) if f == t => k,
                                Some(_) => continue,
                            };
                            n = n.min(most.saturating_sub(held + coming));
                            if n > 0 {
                                me.fetching = Some((t, coming + n));
                            }
                        }
                        if n > 0 {
                            actions.0.push((net.my_id, Action::Answer { ask: p.ask, choice: Some(crate::script::take_choice(i, n)) }));
                            focus.chest_grace = 90;
                        }
                    }
                }
            }
            Act::PutOn(name) => {
                actions.0.push((net.my_id, Action::Gear(format!("wear {name}"))));
            }
            Act::TakeOff(place) => {
                actions.0.push((net.my_id, Action::Gear(format!("off {place}"))));
            }
            Act::OpenFind => {
                // the host looks in the containers near the player and asks
                me.put_cursor_away();
                focus.panel = None;
                focus.chest_grace = 120;
                focus.fields.insert("find".into(), String::new());
                focus.go(Screen::Find);
                actions.0.push((net.my_id, Action::Find));
            }
            Act::FoundTake(i) => {
                if let Some(p) = focus.panel.clone() {
                    if let Some((name, count)) = p.things.get(i) {
                        let most = crate::items::by_name(name).map(crate::items::stack).unwrap_or(1).max(1);
                        actions.0.push((net.my_id, Action::Answer { ask: p.ask, choice: Some(crate::script::take_choice(i, (*count).min(most))) }));
                        focus.chest_grace = 90;
                    }
                }
            }
            Act::FoundPut(j) => {
                if let Some(p) = focus.panel.clone() {
                    let have = p.choices.get(j).and_then(|n| crate::items::by_name(n)).map_or(0, |t| me.pockets.count(t));
                    if have > 0 {
                        actions.0.push((net.my_id, Action::Answer { ask: p.ask, choice: Some(crate::script::put_choice(j, have)) }));
                        focus.chest_grace = 90;
                    }
                }
            }
            Act::FoundAll => {
                if let Some(p) = focus.panel.clone() {
                    actions.0.push((net.my_id, Action::Answer { ask: p.ask, choice: Some(crate::script::FIND_ALL) }));
                    focus.chest_grace = 90;
                }
            }
            Act::StashDrop(one) => {
                if let (Some(p), Some((t, n))) = (focus.panel.clone(), me.cursor) {
                    match p.choices.iter().position(|c| *c == crate::items::name(t)) {
                        Some(j) => {
                            // back to the pockets, which the host takes it from
                            let k = if one { 1 } else { n };
                            if me.put_cursor_away() > 0 {
                                toasts.push("No room to put it away");
                            }
                            actions.0.push((net.my_id, Action::Answer { ask: p.ask, choice: Some(crate::script::put_choice(j, k)) }));
                            focus.chest_grace = 90;
                            focus.pockets = me.pockets;
                        }
                        None => toasts.push("That can't go in just now"),
                    }
                }
            }
            Act::StashPut(slot, half) => {
                let s = me.pockets.0.get(slot).copied().filter(|s| !s.empty());
                if let (Some(p), Some(s)) = (focus.panel.clone(), s) {
                    let name = crate::items::name(s.thing);
                    match p.choices.iter().position(|c| *c == name) {
                        Some(j) => {
                            let n = if half { (s.count as u32).div_ceil(2) } else { s.count as u32 };
                            actions.0.push((net.my_id, Action::Answer { ask: p.ask, choice: Some(crate::script::put_choice(j, n)) }));
                            focus.chest_grace = 90;
                        }
                        None => toasts.push("That can't go in just now"),
                    }
                }
            }
            Act::Tidy => {
                me.pockets.tidy();
                focus.pockets = me.pockets;
            }
            Act::OpenBlocks => {
                focus.go(Screen::Blocks);
                // on the block in your hand, when it's on the page open
                let page = crate::ui::pages(&focus, &info).map(|(list, n)| list[n]).unwrap_or("");
                let held = me.pockets.0[me.slot].thing;
                if !crate::ui::thing_shelf(page).contains(&held) {
                    if let Some(n) = crate::ui::BLOCK_PAGES.iter().position(|p| crate::ui::thing_shelf(p).contains(&held)) {
                        focus.blocks_page = n;
                    }
                }
                let (_, items) = crate::ui::menu_items(&focus, &lib, &scripts, &settings, &info);
                focus.sel = items.iter().position(|i| i.kind == crate::ui::Kind::Tile(held)).or_else(|| items.iter().position(|i| matches!(i.kind, crate::ui::Kind::Tile(_)))).unwrap_or(0);
            }
            Act::Hold(id) => {
                // already in the hotbar: that slot; or in the one chosen
                if !settings.survival && (crate::items::block(id).is_some() || crate::items::item(id).is_some()) {
                    let t = id;
                    match me.pockets.0[..crate::items::HOTBAR].iter().position(|s| s.thing == t) {
                        Some(i) => me.slot = i,
                        None => {
                            // survival's stacks are the same pockets: pick a slot that
                            // holds nothing there, never one that does
                            let free = |me: &Me, i: usize| me.pockets.0[i].count == 0 || me.pockets.0[i].thing == t;
                            let me = &mut *me;
                            let pick = if free(&*me, me.slot) { Some(me.slot) } else { (0..crate::items::HOTBAR).find(|&i| free(&*me, i)) };
                            match pick {
                                Some(i) => {
                                    me.pockets.0[i].thing = t;
                                    me.slot = i;
                                }
                                None => toasts.push("The hotbar is full of items from survival".to_string()),
                            }
                        }
                    }
                }
                if focus.screen == Screen::Blocks {
                    focus.go(Screen::Playing);
                }
            }
            Act::OpenSettings => {
                focus.parents_open = false;
                focus.fields.insert("name".into(), settings.name.clone());
                focus.fields.insert("server".into(), settings.server.clone());
                focus.fields.insert("market".into(), settings.market.clone());
                focus.go(Screen::Settings);
            }
            Act::OpenAbout => focus.go(Screen::About),
            Act::Follow(handle, on) => shares.follow(&Who::of(&settings), &handle, on),
            Act::OpenFollowing(handle) => {
                focus.status.clear();
                focus.go(Screen::Following(handle));
            }
            Act::Favorite(key, on) => shares.favorite(&Who::of(&settings), &key, on),
            Act::Vote(key, up, says) => {
                focus.fields.insert("says".into(), says.join(" "));
                shares.vote(&Who::of(&settings), &key, up, says);
            }
            Act::OpenReportCode(code) => {
                focus.status.clear();
                focus.go(Screen::ReportCode(code));
            }
            Act::ReportCode(code, reason) => {
                shares.report(&Who::of(&settings), &code, &reason);
                acts.0.push(Act::Back);
            }
            Act::GetGame(code, host) => {
                focus.status = "Getting it...".into();
                focus.games_wanted = Some((code.clone(), host));
                shares.load(&Who::of(&settings), &code, None);
            }
            Act::OpenGoals => {
                focus.goals_done = me.done.clone().unwrap_or_default();
                focus.goals_group = 0;
                focus.goals_pan = Vec2::ZERO;
                focus.go(Screen::Goals);
                let items = crate::ui::goalweb::items(0, &focus.goals_done);
                focus.sel = items.iter().position(|i| matches!(&i.kind, crate::ui::Kind::Node(n) if n.state != crate::ui::goalweb::State::Hub)).unwrap_or(0);
                focus.goals_at = focus.sel;
            }
            Act::GoalInfo => {}
            Act::Inside(id) => focus.enter_inside(id),
            Act::Tweak(id) => focus.go(Screen::Tweak(id)),
            Act::Remix(id) => match lib.remix(&id, &settings.name) {
                Ok(new_id) => {
                    // the remix takes over from the original in this world
                    if lib.running.contains(&id) {
                        for b in herd.bodies.values_mut().filter(|b| b.creation == id) {
                            b.creation = new_id.clone();
                        }
                        lib.running.retain(|r| *r != id);
                        scripts.vms.remove(&id);
                        bring(&new_id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                    }
                    if let Some(dir) = lib.list.get(&new_id).and_then(|c| c.dir.clone()) {
                        toasts.push(format!("Your remix is in {}. Change main.luau in any editor and save: the world reloads it.", short_path(&dir)));
                        open_folder(&dir);
                    }
                    focus.enter_inside(new_id);
                }
                Err(e) => toasts.push(format!("Couldn't remix it: {e}")),
            },
            Act::EditFolder(id) => {
                if let Some(dir) = lib.list.get(&id).and_then(|c| c.dir.clone()) {
                    open_folder(&dir);
                    toasts.push(format!("Opened {}", dir.display()));
                }
            }
            Act::Share(id) => {
                focus.status.clear();
                focus.go(Screen::Share(id));
            }
            Act::ShareTo(id, everyone) => {
                // younger players share with friends, by code
                let everyone = everyone && !settings.young;
                if !settings.sharing {
                    focus.status = "A parent turned sharing off.".into();
                } else if let Some(c) = lib.list.get(&id).filter(|c| c.editable()) {
                    focus.status = "Sharing...".into();
                    let code = lib.marks.get(&id).filter(|m| m.version > 0).map(|m| m.code.clone());
                    focus.unchanged = None;
                    shares.share_with_cover(&Who::of(&settings), c.payload(), everyone, code, c.manifest.from.clone(), c.cover(), false);
                }
            }
            Act::ShareForce(id, everyone) => {
                let everyone = everyone && !settings.young;
                if let (true, Some(c)) = (settings.sharing, lib.list.get(&id).filter(|c| c.editable())) {
                    focus.status = "Sharing...".into();
                    focus.unchanged = None;
                    let code = lib.marks.get(&id).filter(|m| m.version > 0).map(|m| m.code.clone());
                    shares.share_with_cover(&Who::of(&settings), c.payload(), everyone, code, c.manifest.from.clone(), c.cover(), true);
                }
            }
            Act::AgentShare(yes) => {
                let Some(ask) = focus.agent_share.take() else {
                    focus.go(Screen::Playing);
                    continue;
                };
                let answered = |ask: crate::bridge::Publishing, r: Result<Vec<crate::bridge::Part>, String>| {
                    let _ = ask.reply.send(r);
                };
                if !yes {
                    let from = ask.from.clone();
                    answered(ask, Err("The player said no, so nothing was shared. Ask them what they'd like changed.".into()));
                    focus.go(from);
                } else if ask.until < crate::time::Instant::now() {
                    let from = ask.from.clone();
                    focus.status.clear();
                    toasts.push("That request ran out: ask your helper again");
                    answered(ask, Err("The player took too long, so nothing was shared. Try again.".into()));
                    focus.go(from);
                } else if let Some(c) = lib.list.get(&ask.id).filter(|c| c.editable()) {
                    focus.status = "Sharing...".into();
                    let code = lib.marks.get(&ask.id).filter(|m| m.version > 0).map(|m| m.code.clone());
                    shares.share_with_cover(&Who::of(&settings), c.payload(), ask.everyone && !settings.young, code, c.manifest.from.clone(), c.cover(), ask.force);
                    focus.agent_share = Some(crate::bridge::Publishing { sharing: true, ..ask });
                } else {
                    let from = ask.from.clone();
                    answered(ask, Err("That creation isn't there any more.".into()));
                    focus.go(from);
                }
            }
            Act::Suggest(_) if settings.young || !settings.sharing => {
                toasts.push("Younger players share with friends, by code");
            }
            Act::Suggest(id) => {
                focus.status.clear();
                focus.fields.remove("suggest");
                focus.go(Screen::Suggest(id));
            }
            Act::SendSuggestion(id) => {
                if let Some(c) = lib.list.get(&id).filter(|c| c.editable()) {
                    focus.status = "Sending it...".into();
                    let mark = lib.marks.get(&id).filter(|m| m.version > 0);
                    let title = focus.fields.get("suggest").cloned().unwrap_or_default();
                    shares.suggest(&Who::of(&settings), c.payload(), mark.is_some_and(|m| m.everyone), mark.map(|m| m.code.clone()), c.manifest.from.clone(), title);
                }
            }
            Act::OpenSuggestions(id) => {
                focus.suggestions.clear();
                if let Some(m) = lib.marks.get(&id) {
                    focus.status = "Looking...".into();
                    shares.suggestions(&Who::of(&settings), &id, &m.code);
                }
                focus.go(Screen::Suggestions(id));
            }
            Act::TrySuggestion(code, version) => {
                focus.status = format!("Fetching {}...", crate::ui::pretty_code(&code));
                shares.load(&Who::of(&settings), &code, Some(version));
            }
            Act::Merge(id, suggestion) => {
                focus.status = "Merging...".into();
                shares.merge(&Who::of(&settings), &id, suggestion);
            }
            Act::CloseSuggestion(_, suggestion) => {
                focus.suggestions.retain(|s| s.id != suggestion);
                shares.close_suggestion(&Who::of(&settings), suggestion);
            }
            Act::Report(id) => focus.go(Screen::Report(id)),
            Act::OpenFeedback => {
                focus.status.clear();
                focus.fields.remove("fb_title");
                focus.fields.remove("fb_body");
                focus.go(Screen::Feedback);
            }
            Act::SendFeedback => {
                let title = focus.fields.get("fb_title").cloned().unwrap_or_default();
                let body = focus.fields.get("fb_body").cloned().unwrap_or_default();
                if title.trim().is_empty() || body.trim().is_empty() {
                    focus.status = "Add a brief title and a description.".into();
                } else {
                    let here = if info.line.is_empty() { "Playing alone".to_string() } else { info.line.clone() };
                    let place = format!("{here}, at {:.0} {:.0} {:.0}", me.pos.x, me.pos.y, me.pos.z);
                    focus.status = "Sending it...".into();
                    shares.feedback(&Who::of(&settings), &title, &body, &place);
                    focus.fields.remove("fb_title");
                    focus.fields.remove("fb_body");
                }
            }
            Act::SendReport(id, reason) => {
                if let Some(code) = lib.list.get(&id).and_then(|c| c.code.clone()) {
                    shares.report(&Who::of(&settings), &code, &reason);
                }
                focus.status.clear();
                focus.go(Screen::Inside(id));
            }
            Act::Market(next, title) => {
                focus.link = None;
                focus.status.clear();
                shares.link(&Who::of(&settings), &next, &title);
                focus.go(Screen::Link);
            }
            Act::FirstRun => {
                focus.first_run = true;
                let (year, month) = today();
                focus.birth = [month - 1, year];
                focus.fields.remove("birthyear");
                if settings.age_asked {
                    acts.0.push(Act::AskLink);
                } else {
                    focus.go(Screen::Age(Box::new(Act::AskLink)));
                }
            }
            Act::SyncSkin => shares.account(&Who::of(&settings)),
            Act::AskLink => {
                focus.status.clear();
                focus.go(Screen::FirstLink);
            }
            Act::AskName => {
                // a name saved from the computer's user name (older versions) is swapped for a pet name
                let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
                if settings.name.is_empty() || settings.name.eq_ignore_ascii_case(&user) || settings.name == "builder" {
                    settings.name = crate::settings::petname(&crate::settings::random_hex(6));
                    settings.save();
                }
                focus.status.clear();
                focus.fields.insert("name".into(), settings.name.clone());
                focus.go(Screen::FirstName);
            }
            Act::Birth(field, by) => {
                let (this_year, _) = today();
                let by = by as i32;
                focus.fields.remove("birthyear");
                match field {
                    0 => focus.birth[0] = (focus.birth[0] + by).rem_euclid(12),
                    _ => focus.birth[1] += by,
                }
                focus.birth[1] = focus.birth[1].clamp(this_year - 100, this_year);
            }
            Act::SetBirthday => {
                let (year, month) = today();
                let [m, y] = focus.birth;
                // only the month is known, so the birthday counts as not yet
                // come in the month itself: never older than they are
                let age = year - y - if month - 1 <= m { 1 } else { 0 };
                acts.0.push(Act::SetAge(age < 13));
            }
            Act::OpenLook | Act::FirstLook => {
                if act == Act::FirstLook {
                    if settings.name.trim().is_empty() {
                        settings.name = crate::settings::petname(&crate::settings::random_hex(6));
                        settings.save();
                    }
                    focus.first_look = true;
                }
                focus.go(Screen::Look);
                // the cursor on what you wear now
                let wearing = settings.look().key;
                let (_, items) = crate::ui::menu_items(&focus, &lib, &scripts, &settings, &info);
                focus.sel = items.iter().position(|i| i.kind == crate::ui::Kind::Button(Act::Wear(wearing.to_string()))).unwrap_or(1);
            }
            Act::Wear(key) => {
                if let Some(l) = crate::skins::by_key(&key) {
                    settings.skin = Some(l.skin());
                    settings.save();
                    // chosen the first time: on to the title
                    if focus.first_look {
                        focus.first_look = false;
                        focus.first_run = false;
                        focus.go(Screen::Title);
                    }
                    // an account the look is kept with wears it on its other devices
                    if settings.skin_sync {
                        if let Some(skin) = settings.skin.as_ref() {
                            shares.set_skin(&Who::of(&settings), skin);
                        }
                    }
                }
            }
            Act::OpenMaker => {
                focus.draft = None;
                focus.drafts = crate::pieces::drafts();
                focus.maker = settings.look().made;
                focus.maker_page = 0;
                focus.go(Screen::Maker);
            }
            Act::Make(field, by) => {
                let f = field as usize;
                if f >= crate::skins::FIELDS.len() {
                    // lashes, blush and freckles are each their own choice
                    focus.maker.toggle_face(f - crate::skins::FIELDS.len());
                    return;
                }
                // A on a picked color picks again; moving onto Custom starts picking
                if focus.maker.is_custom(f) && by > 0 {
                    focus.start_picking(f);
                } else {
                    focus.maker.step(f, by as i32);
                    if focus.maker.is_custom(f) {
                        focus.start_picking(f);
                    }
                }
            }
            Act::TagChoice(by) => {
                let mut all = vec![String::new()];
                all.extend(crate::tagpass::choices(&settings.tag_pass));
                let at = all.iter().position(|c| *c == settings.tag_choice).unwrap_or(0) as i32;
                settings.tag_choice = all[(at + by as i32).rem_euclid(all.len() as i32) as usize].clone();
                settings.save();
            }
            Act::PieceSlot(by) => {
                let n = crate::pieces::SLOTS.len() as i32;
                focus.new_slot = (focus.new_slot as i32 + by as i32).rem_euclid(n) as usize;
            }
            Act::NewPiece => {
                let slot = crate::pieces::SLOTS[focus.new_slot % crate::pieces::SLOTS.len()];
                let rgb = crate::skins::hsv_to_rgb(focus.brush[0], focus.brush[1], focus.brush[2]);
                focus.fields.remove("piece_name");
                focus.shaping = false;
                focus.box_sel = 0;
                focus.draft = Some(crate::pieces::Piece::blank(slot, &format!("My {}", slot.label().to_lowercase()), rgb));
            }
            Act::EditPiece(i) => {
                focus.fields.remove("piece_name");
                if let Some(d) = focus.drafts.get(i as usize).map(|(_, d)| d.clone()) {
                    focus.shaping = false;
                    focus.box_sel = 0;
                    focus.draft = Some(d);
                }
            }
            Act::BrushNext => {
                if let Some(d) = focus.draft.as_ref() {
                    let rgb = crate::skins::hsv_to_rgb(focus.brush[0], focus.brush[1], focus.brush[2]);
                    let now = format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                    let i = d.palette.iter().position(|c| *c == now).map_or(0, |i| i + 1) % d.palette.len();
                    if let Ok(n) = u32::from_str_radix(&d.palette[i], 16) {
                        focus.brush = crate::skins::rgb_to_hsv([(n >> 16) as u8, (n >> 8) as u8, n as u8].map(|b| b as f32 / 255.0));
                    }
                }
            }
            Act::PaintLayer => focus.over = !focus.over,
            Act::Shape => focus.shaping = !focus.shaping,
            Act::BoxNext(by) => {
                if let Some(d) = focus.draft.as_ref() {
                    focus.box_sel = (focus.box_sel as i32 + by as i32).rem_euclid(d.boxes.len() as i32) as usize;
                }
            }
            Act::BoxAdd => {
                let rgb = crate::skins::hsv_to_rgb(focus.brush[0], focus.brush[1], focus.brush[2]);
                if let Some(d) = focus.draft.as_mut() {
                    match d.letter_for(rgb).and_then(|l| d.add_box(l)) {
                        Some(n) => focus.box_sel = n,
                        None => focus.status = "That piece has all the boxes or colors it can use.".into(),
                    }
                }
            }
            Act::BoxFill => {
                let rgb = crate::skins::hsv_to_rgb(focus.brush[0], focus.brush[1], focus.brush[2]);
                let n = focus.box_sel;
                if let Some(d) = focus.draft.as_mut() {
                    match d.letter_for(rgb) {
                        Some(l) => {
                            d.fill_box(n, l);
                        }
                        None => focus.status = "That piece has all 32 colors it can use.".into(),
                    }
                }
            }
            Act::BoxRemove => {
                let n = focus.box_sel;
                if let Some(d) = focus.draft.as_mut() {
                    if d.remove_box(n) {
                        focus.box_sel = n.saturating_sub(1);
                    }
                }
            }
            Act::BoxMove(axis, by) => {
                let n = focus.box_sel;
                if let Some(d) = focus.draft.as_mut() {
                    d.move_box(n, axis as usize, by as i32);
                }
            }
            Act::BoxSize(axis, by) => {
                let n = focus.box_sel;
                if let Some(d) = focus.draft.as_mut() {
                    d.size_box(n, axis as usize, by as i32);
                }
            }
            Act::PaintTool => focus.erase = !focus.erase,
            Act::SavePiece | Act::PaintDone => {
                if let Some(mut d) = focus.draft.clone() {
                    d.tidy();
                    match d.check().and_then(|_| crate::pieces::save(&d).map_err(|e| e.to_string())) {
                        Ok(_) => focus.status = "Saved.".into(),
                        Err(e) => focus.status = e,
                    }
                    focus.draft = Some(d);
                    focus.drafts = crate::pieces::drafts();
                }
                if act == Act::PaintDone {
                    focus.draft = None;
                    focus.fields.remove("piece_name");
                }
            }
            Act::SharePiece | Act::ShareDraft(_) => {
                let draft = match act {
                    Act::ShareDraft(i) => focus.drafts.get(i as usize).map(|d| d.1.clone()),
                    _ => focus.draft.clone().map(|mut d| {
                        d.tidy();
                        d
                    }),
                };
                match draft.map(|d| d.check().and_then(|_| crate::pieces::save(&d).map_err(|e| e.to_string())).map(|id| (id, d))) {
                    Some(Ok((id, _))) => match std::fs::read_to_string(crate::pieces::folder().join(format!("{id}.json"))) {
                        Ok(file) => {
                            shares.share_piece(&Who::of(&settings), &id, file);
                            focus.status = "Sending it...".into();
                            focus.drafts = crate::pieces::drafts();
                        }
                        Err(e) => focus.status = format!("Couldn't read it back: {e}"),
                    },
                    Some(Err(e)) => focus.status = e,
                    None => {}
                }
            }
            Act::LibrarySlot(by) => {
                let n = crate::pieces::SLOTS.len() as i32 + 1;
                focus.lib_slot = (focus.lib_slot as i32 + by as i32).rem_euclid(n) as usize;
                focus.library.clear();
                let slot = if focus.lib_slot == 0 { "" } else { crate::pieces::SLOTS[focus.lib_slot - 1].key() };
                shares.library(&Who::of(&settings), slot, "popular", false);
            }
            Act::LibraryFetch => {
                let slot = if focus.lib_slot == 0 { "" } else { crate::pieces::SLOTS[focus.lib_slot - 1].key() };
                shares.library(&Who::of(&settings), slot, "popular", false);
            }
            Act::WearLibrary(i) => {
                if let Some(id) = focus.library.get(i as usize).map(|p| p.id.clone()) {
                    focus.lib_pick = Some(i as usize);
                    focus.status = "Fetching it...".into();
                    shares.fetch_piece(&Who::of(&settings), &id);
                }
            }
            Act::StarLibrary => {
                if let Some(p) = focus.lib_pick.and_then(|i| focus.library.get(i)) {
                    shares.star_piece(&Who::of(&settings), &p.id, true);
                }
            }
            Act::ReportLibrary => {
                if let Some(p) = focus.lib_pick.and_then(|i| focus.library.get(i)) {
                    shares.report_piece(&Who::of(&settings), &p.id);
                }
            }
            Act::WearPiece => {
                if let Some(mut d) = focus.draft.clone() {
                    d.tidy();
                    if d.check().is_ok() {
                        if let Ok(id) = crate::pieces::save(&d) {
                            // one piece to a slot
                            let id_slot = |i: &String| crate::pieces::cached(i).map(|p| p.slot);
                            if settings.pieces.contains(&id) {
                                settings.pieces.retain(|i| *i != id);
                            } else {
                                settings.pieces.retain(|i| id_slot(i) != Some(d.slot));
                                settings.pieces.push(id);
                            }
                            settings.save();
                            focus.drafts = crate::pieces::drafts();
                        }
                    }
                }
            }
            Act::PickDone => {
                // the color goes to the top of the ones picked lately
                if focus.picking.is_some() {
                    let rgb = focus.pick_rgb();
                    let hex = crate::ui::draw::picker::hex(rgb);
                    settings.recent_colours.retain(|h| *h != hex);
                    settings.recent_colours.insert(0, hex);
                    settings.recent_colours.truncate(crate::ui::draw::picker::RECENT);
                    settings.save();
                }
                focus.picking = None;
                focus.pick_before = None;
                focus.fields.remove("pick_hex");
            }
            Act::PickBrush => focus.start_brush_picking(),
            Act::PickCancel => {
                if focus.picking == Some(crate::ui::BRUSH_ROW) {
                    focus.brush = focus.brush_before;
                } else if let Some(before) = focus.pick_before.take() {
                    focus.maker = before;
                }
                focus.picking = None;
                focus.fields.remove("pick_hex");
            }
            Act::UseLookCode(code) => match crate::skins::Made::parse(code.trim()) {
                Some(made) => {
                    focus.maker = made;
                    focus.fields.remove("lookcode");
                    focus.status = "That look is in the mirror. Wear this keeps it.".into();
                }
                None => focus.status = "That isn't a look code.".into(),
            },
            Act::WearMade => {
                let l = crate::skins::Look::of(focus.maker);
                // one of the four, made again, doesn't take the place of your own
                if l.name == crate::skins::OWN {
                    settings.made = Some(l.key.to_string());
                }
                // the first time, wearing it goes on to the title; else back to Your look
                acts.0.push(Act::Wear(l.key.to_string()));
                if !focus.first_look {
                    acts.0.push(Act::OpenLook);
                }
            }
            Act::OpenDevices => {
                focus.status.clear();
                focus.link_code = None;
                focus.fields.remove("link");
                shares.account(&Who::of(&settings));
                focus.go(Screen::Devices);
            }
            Act::MakeLinkCode => {
                focus.status = "Asking the market for a code...".into();
                // the account keeps the look, for the device that links
                settings.skin_sync = true;
                settings.save();
                if let Some(skin) = settings.skin.as_ref() {
                    shares.set_skin(&Who::of(&settings), skin);
                }
                shares.link_code(&Who::of(&settings));
            }
            Act::LinkDevice(code) => {
                let n = crate::share::clean_code(&code).len();
                if n != 8 && n != 20 {
                    focus.status = "A code from another device is 8 letters and numbers; a recovery code is 20.".into();
                    continue;
                }
                focus.status = "Linking...".into();
                shares.link_device(&Who::of(&settings), &code);
            }
            Act::UnlinkDevice => {
                focus.status = "Unlinking...".into();
                shares.unlink(&Who::of(&settings));
            }
            Act::OpenUrl(url) => {
                open_link(&url);
                // a link works once: opening it here uses it up
                focus.link = None;
                focus.status = "Opened in your browser.".into();
            }
            Act::Run(id) => {
                bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
            }
            Act::Arch(i) => match green.arches(&lib).get(i).cloned().flatten() {
                Some(Shows::Here(id)) => focus.go(Screen::Inside(id)),
                Some(Shows::Pick(p)) => {
                    let had = lib.list.values().find(|c| c.code.as_deref() == Some(p.code.as_str())).map(|c| c.id.clone());
                    match had {
                        Some(id) => {
                            bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                            toasts.push(format!("{} is in your world", p.name));
                        }
                        None if green.fetching.is_none() => {
                            green.fetching = Some(p.code.clone());
                            toasts.push(format!("Fetching {}...", p.name));
                            shares.load(&Who::of(&settings), &p.code, None);
                        }
                        None => {}
                    }
                }
                None => {}
            },
            Act::OpenControls => {
                focus.rebinding = None;
                focus.go(Screen::Controls);
            }
            Act::Rebind(creation, action) => focus.rebinding = Some((creation, action)),
            Act::OpenKeys => {
                focus.rebinding_key = None;
                focus.rebinding_pad = None;
                focus.go(Screen::Keys);
            }
            Act::RebindKey(id) => {
                focus.rebinding_key = Some(id);
                focus.key_wait = 2;
            }
            Act::RebindPad(id) => {
                focus.rebinding_pad = Some(id);
                focus.key_wait = 2;
            }
            Act::ResetPad => {
                settings.pad_keys.clear();
                crate::keymap::install_pad(&settings.pad_keys);
                settings.save();
            }
            Act::KeysDevice => focus.keys_pad = !focus.keys_pad,
            Act::ResetKeys => {
                settings.keys.clear();
                crate::keymap::install(&settings.keys);
                settings.save();
            }
            Act::SaveSettings => {
                settings.save();
                toasts.push("Saved");
            }
            Act::ResetControls => {
                settings.bindings.clear();
                settings.save();
            }
            Act::EnterJam(id) => {
                let code = lib.marks.get(&id).filter(|m| m.everyone && m.version > 0).map(|m| m.code.clone());
                match (focus.jam.clone(), code) {
                    (Some(jam), Some(code)) => {
                        focus.status = format!("Entering it in the {} jam...", jam.theme);
                        shares.enter_jam(&Who::of(&settings), &jam, &code);
                    }
                    _ => focus.status = "Share it to Everyone first: jam entries are on the market for anyone to try.".into(),
                }
            }
            Act::Stop(id) if lib.screens.contains(&id) => lib.set_screen(&id, false),
            Act::Stop(id) => {
                if !matches!(net.role, Role::Client(_)) {
                    scripts.stop(&id, &mut herd);
                    lib.running.retain(|r| *r != id);
                    net.broadcast_stop(&id);
                }
            }
            Act::ResetKnobs(id) => {
                if let Some(c) = lib.list.get_mut(&id) {
                    c.knobs.clear();
                }
                focus.reload_at = Some((id, 0.0));
            }
            Act::Back if matches!(focus.screen, Screen::Inside(_)) && focus.leave_inside() => settings.save(),
            Act::Back => {
                settings.save();
                // up one level: the screen this one was opened from, at the line left
                let was = focus.screen.clone();
                let to = focus.up().unwrap_or_else(|| {
                    let to = crate::ui::back_default(&was, info.in_world);
                    crate::ui::Crumb { screen: to, sel: 0, scroll: 0, first: 0 }
                });
                match crate::ui::reopen(&to.screen) {
                    // opening it does more than show it: its own act, which finds it already on the trail
                    Some(open) => {
                        focus.restore_for(to);
                        acts.0.push(open);
                    }
                    None => focus.go_back(to),
                }
            }
            act @ (Act::Arrange(_) | Act::ArrangeTurn(..) | Act::ArrangeMove | Act::ArrangePut(_) | Act::ArrangeUndo) => crate::arrange::act(&act, &mut focus, &mut lib),
            act @ (Act::OpenNewGame | Act::PickShape(_) | Act::MakeGame(..)) => {
                let mut next = vec![];
                crate::shapes::acts(&act, &mut focus, &mut lib, &settings.name, info.in_world, &mut toasts, &mut next);
                acts.0.extend(next);
            }
            Act::OpenHelper => {
                focus.status.clear();
                focus.go(Screen::Helper);
            }
            Act::HelperOn(on) => {
                settings.dev_bridge = on;
                settings.save();
                focus.helper = None;
                focus.status.clear();
                if focus.screen != Screen::Helper {
                    focus.go(Screen::Helper);
                }
                // its lines changed: start at the first of them
                focus.sel = 0;
            }
            Act::CopyText(text) => {
                focus.status = if crate::clipboard::copy(&text) { "Copied.".into() } else { format!("This computer has nowhere to copy to. Type it: {text}") };
            }
            Act::HudPress(id) => {
                if let Some(s) = huds.as_mut() {
                    s.press(id);
                }
            }
            Act::HudClose => {
                if let Some(s) = huds.as_mut() {
                    s.close();
                }
                focus.own = None;
                focus.go(Screen::Playing);
            }
            Act::Answer(choice) => {
                // the one on the screen; the host says what's next
                if let Some(p) = focus.panel.take() {
                    actions.0.push((net.my_id, Action::Answer { ask: p.ask, choice }));
                    if me.panel.as_ref().is_some_and(|q| q.ask == p.ask) {
                        me.panel = None;
                    }
                }
                if matches!(focus.screen, Screen::Panel | Screen::Chest | Screen::Find) {
                    focus.go(Screen::Playing);
                }
            }
            Act::Leave => {
                me.focus = None;
                if let Some(shots) = shots.as_mut() {
                    **shots = Default::default();
                }
                me.pockets = crate::items::Slots::starting(crate::blocks::STARTER_HOTBAR);
                me.cursor = None;
                me.fetching = None;
                me.pieces.clear();
                me.panel = None;
                net.leave();
                // the title's own island again (a kept world saved first, `worlds::acts`)
                *voxels = crate::world::generate(crate::SEED);
                herd.bodies.clear();
                // what creations kept was the old world's, which is gone, and
                // the title's island has the usual danger and rules
                {
                    let mut sh = scripts.shared.lock().unwrap();
                    sh.store = Default::default();
                    sh.danger = Default::default();
                    sh.rules = Default::default();
                    sh.kit.clear();
                }
                start_world(&mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                me.bed = None;
                me.respawn(&voxels, None);
                info.in_world = false;
                focus.go(Screen::Title);
            }
            Act::Quit => {
                if settings.age_asked && !focus.live.friends.is_empty() {
                    shares.leaving(&Who::of(&settings));
                }
                exit.write(AppExit::Success);
            }
            Act::EditSign => {
                focus.fields.insert("sign_edit".into(), "1".into());
                focus.sel = 0;
            }
            Act::WriteSign => {
                focus.fields.remove("sign_edit");
                if let Screen::Sign(at) = focus.screen {
                    let lines: Vec<String> = (1..=crate::holders::LINES).map(|i| focus.fields.remove(&format!("sign{i}")).unwrap_or_default()).collect();
                    actions.0.push((net.my_id, Action::Write { at, lines }));
                }
                focus.go(Screen::Playing);
            }
            Act::Survival => settings.survival = !settings.survival,
            Act::InvertY => settings.invert_y = !settings.invert_y,
            Act::Lighting => {
                settings.lighting = crate::render::Tier::next(&settings.lighting).into();
                settings.lighting_chosen = true;
                settings.save();
            }
            Act::TouchGlass => {
                settings.touch_glass = crate::touch::next_glass(&settings.touch_glass).into();
                settings.save();
            }
            Act::Vitals => {
                settings.vitals = crate::vitals::next_style(&settings.vitals).into();
                settings.save();
            }
            // the map's and chat's own, done before this (`map::map_acts`,
            // `chat::acts`); one left over had nothing to do
            _ => {}
        }
    }
    // the screens of squares see what's on the cursor at once
    if focus.cursor != me.cursor {
        focus.cursor = me.cursor;
    }
    acts.0.extend(later);
}

/// Opens the sign at `at` to write on, with what it says now; younger
/// players and those whose chat is off can't.
fn open_sign(focus: &mut Focus, voxels: &Voxels, settings: &Settings, toasts: &mut Toasts, at: IVec3) {
    if settings.young || !settings.chat {
        toasts.push("Signs can't be written on here");
        return;
    }
    let lines = voxels.notes.get(&at).map(|n| n.lines.clone()).unwrap_or_default();
    for i in 0..crate::holders::LINES {
        focus.fields.insert(format!("sign{}", i + 1), lines.get(i).cloned().unwrap_or_default());
    }
    // a sign with nothing on it opens ready to write; one with words opens to read
    focus.fields.remove("sign_edit");
    if lines.iter().all(|l| l.trim().is_empty()) {
        focus.fields.insert("sign_edit".into(), "1".into());
    }
    focus.go(Screen::Sign(at.to_array()));
}

/// Wear the look an account keeps, if this game can draw it (the game's
/// own looks only, and only those for a younger player). True when it did.
fn adopt_skin(settings: &mut Settings, skin: Option<crate::skins::SkinId>) -> bool {
    let Some(s) = skin.and_then(|s| s.cleaned(settings.young)).filter(|s| s.source == crate::skins::Source::Builtin) else { return false };
    let Some(l) = crate::skins::by_key(&s.id) else { return false };
    if l.name == crate::skins::OWN {
        settings.made = Some(s.id.clone());
    }
    settings.skin = Some(s);
    true
}

/// This year and month (1 to 12), by the clock, in UTC.
pub fn today() -> (i32, i32) {
    let days = crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0) as i64;
    // days since 1970 to a civil date
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year as i32, month as i32)
}

/// What an official world or game is called: as the market told it.
fn official_name(focus: &Focus, address: &str, world: &str) -> String {
    let told = focus.discover.page(false).and_then(|p| p.rows.iter().flat_map(|r| &r.items).find(|i| i.address == address && i.world == world).map(|i| i.name.clone()));
    let hosted = || match &focus.games_heard {
        crate::games::Heard::Said(l) => l.hosted.iter().find(|h| h.address == address && h.world == world).map(|h| h.name.clone()),
        _ => None,
    };
    let again = || focus.discover.recent.iter().find(|r| r.id == address && r.world == world).map(|r| r.name.clone());
    told.or_else(hosted).or_else(again).unwrap_or_else(|| "The official worlds".into())
}

/// Changes what a menu shows and keeps the same thing chosen on it, when
/// it's still there: the market's answers come in while the player moves about.
fn keep_choice(focus: &mut Focus, change: impl FnOnce(&mut Focus)) {
    let was = focus.items.get(focus.sel).cloned();
    change(focus);
    focus.hold = was;
}

/// Acts that reach other people: the first one asks who's playing.
fn goes_online(act: &Act) -> bool {
    matches!(
        act,
        Act::Share(_) | Act::SharePiece | Act::ShareDraft(_) | Act::LibraryFetch | Act::WearLibrary(_) | Act::StarLibrary | Act::ReportLibrary | Act::ShareTo(..) | Act::ShareForce(..) | Act::AgentShare(_) | Act::Suggest(_) | Act::OpenServers | Act::JoinAddress(_) | Act::JoinLink(_) | Act::LoadCode(_) | Act::PlayOfficial | Act::GetGame(..) | Act::Favorite(..) | Act::Follow(..) | Act::Arcade(_) | Act::Vote(..) | Act::OpenReportCode(_) | Act::JoinOfficialGame(..) | Act::Market(..) | Act::OpenDevices | Act::EnterJam(_) | Act::OpenShareWorld | Act::JoinCode(_) | Act::OpenFriends | Act::Video(_) | Act::OpenFriendsMade | Act::AddMade(_) | Act::GetMine(..) | Act::OpenUnpublish(_) | Act::UnpublishDo(..) | Act::DraftOut(_) | Act::DraftEnd(_) | Act::GoBackDo(_)
    )
}

/// Players a world shared from home takes at once: the host and eight
/// friends, each friend about 20 KB/s of the host's upload.
pub const HOME_PLAYERS: usize = 9;
/// How often a world shared from home tells the market it's still open
/// (the market forgets it after two and a half minutes).
const BEAT_EVERY: f32 = 60.0;

/// Games hold their countdowns while the host is on the share screen.
pub fn share_hold(focus: Option<Res<Focus>>, net: Res<Net>, mut scripts: ResMut<Scripts>) {
    let on = !matches!(net.role, Role::Client(_)) && focus.is_some_and(|f| f.screen == Screen::ShareWorld);
    scripts.set_sharing(on);
}

/// While the world's shared from home: who's here and which way they
/// came, a heartbeat to the market every minute, and closing it on the
/// market once it's no longer shared (the player left the world).
pub fn share_heartbeat(time: Res<Time>, net: Res<Net>, settings: Res<Settings>, voxels: Res<Voxels>, shares: Res<ShareJobs>, mut focus: ResMut<Focus>) {
    let Some(s) = focus.shared.as_mut() else { return };
    let Some((_, key, addrs)) = net.shared() else {
        shares.stop_world(&Who::of(&settings), &s.code);
        focus.shared = None;
        return;
    };
    s.players = net.remote_players().iter().map(|p| (p.name.clone(), p.link.as_ref().is_some_and(|l| l.relayed))).collect();
    s.since_beat += time.delta_secs();
    // the first beat goes before the game listens, so it has no addresses:
    // tell the market as soon as there are some, or they change
    if s.since_beat >= BEAT_EVERY || (addrs != s.sent_addrs && s.since_beat >= 2.0) {
        s.since_beat = 0.0;
        s.sent_addrs = addrs;
        let key = key.to_string();
        shares.share_world(&Who::of(&settings), world_beat(&net, &settings, &voxels, &key, false), None);
    }
}

/// What the market hears about a world shared from home: the first time,
/// and once a minute while it stays shared.
pub fn world_beat(net: &Net, settings: &Settings, voxels: &Voxels, key: &str, new_code: bool) -> crate::share::WorldBeat {
    let rules = net.shared_rules();
    crate::share::WorldBeat {
        slot: format!("seed {}", voxels.seed),
        name: format!("{}'s world", settings.name),
        who: if settings.young { "friends".into() } else { settings.world_who.clone() },
        key: key.to_string(),
        addrs: net.shared().map(|(_, _, a)| a).unwrap_or_default(),
        players: net.remote_players().len() as i64 + 1,
        max_players: rules.map(|r| r.max_players as i64).unwrap_or(HOME_PLAYERS as i64),
        new_code,
    }
}

/// The creations a fresh world starts with: the base game's.
/// When present, the only base creations a world starts with (a plaza
/// Lobby runs the Lobby creation and nothing else).
#[derive(Resource, Clone, Debug, Default)]
pub struct OnlyBase(pub Vec<String>);

/// Knobs a server sets its creations to as the world starts (`[knobs]` in
/// server.toml), by creation id.
#[derive(Resource, Clone, Debug, Default)]
pub struct StartKnobs(pub std::collections::BTreeMap<String, std::collections::BTreeMap<String, crate::script::KnobValue>>);

pub fn start_world(lib: &mut Library, scripts: &mut Scripts, herd: &mut Herd, net: &mut Net, toasts: &mut Toasts) {
    start_world_without(lib, scripts, herd, net, toasts, &[], &[]);
    scripts.set_own(Default::default());
}

/// Starts a world's creations, but not the ones its settings turned off.
/// Base creations that run only on request (`creations::ON_REQUEST`) run
/// when `wanted` names them.
pub fn start_world_without(lib: &mut Library, scripts: &mut Scripts, herd: &mut Herd, net: &mut Net, toasts: &mut Toasts, disabled: &[String], wanted: &[String]) {
    lib.running.clear();
    lib.world += 1;
    scripts.vms.clear();
    {
        // what creations held of players' controls and screens goes with them
        let mut sh = scripts.shared.lock().unwrap();
        sh.input = Default::default();
        sh.ui = Default::default();
        // everyone here hears their XP in this world, and digs as usual
        // till its creations say otherwise
        let here: Vec<u32> = sh.names.keys().copied().collect();
        sh.end_effects();
        sh.new_herd();
        sh.xp_changed.extend(here.iter().copied());
        sh.wakes_changed.extend(here.iter().copied());
        sh.haste.clear();
        sh.haste_changed.extend(here.iter().copied());
        sh.perks.clear();
        sh.perks_changed.extend(here);
        sh.stages.clear();
        sh.might.clear();
        sh.xp_left.clear();
        sh.worn.clear();
        // and the sky's clear till its creations say otherwise
        sh.sky = Default::default();
        sh.sky_changed = true;
        sh.strikes.clear();
    }
    let base: Vec<String> = lib.list.values().filter(|c| c.origin == Origin::Base && !disabled.contains(&c.id) && (!lib.waits(&c.id) || wanted.contains(&c.id))).map(|c| c.id.clone()).collect();
    for id in base {
        bring(&id, lib, scripts, herd, net, toasts);
    }
}

/// Fetches what creations that couldn't start use (`[uses]`), once each.
pub fn fetch_uses(settings: Res<Settings>, shares: Res<ShareJobs>, lib: Res<Library>, mut asked: Local<std::collections::HashSet<String>>) {
    if !settings.age_asked {
        return;
    }
    let waiting: Vec<String> = crate::uses::waiting().lock().unwrap().iter().filter(|id| !asked.contains(*id)).cloned().collect();
    for id in waiting {
        let Some(c) = lib.list.get(&id) else { continue };
        shares.fetch_used(&crate::share::Who::of(&settings), c.manifest.clone());
        asked.insert(id);
    }
}

/// Finished share jobs: a code to show, or a creation to bring in.
#[allow(clippy::too_many_arguments)]
pub fn share_results(
    mut settings: ResMut<Settings>,
    shares: Res<ShareJobs>,
    mut focus: ResMut<Focus>,
    mut lib: ResMut<Library>,
    mut scripts: ResMut<Scripts>,
    mut herd: ResMut<Herd>,
    mut net: ResMut<Net>,
    mut toasts: ResMut<Toasts>,
    info: Res<WorldInfo>,
    mut green: ResMut<Green>,
    mut current: ResMut<crate::worlds::Current>,
    mut acts: ResMut<Acts>,
) {
    for done in shares.poll() {
        match done {
            Done::Quiet => {}
            Done::Games(heard) => {
                keep_choice(&mut focus, |f| f.games_heard = heard);
            }
            // what was chosen stays chosen as the market's things come in
            Done::Looked(path, answer) => keep_choice(&mut focus, |f| crate::discover::heard(&mut f.discover, path, answer)),
            Done::Shop(n) => crate::shop::heard(n, &mut focus, &mut acts),
            Done::Numbers(n) => {
                if let Some(code) = crate::numbers::heard(n, &mut focus) {
                    shares.numbers(&crate::share::Who::of(&settings), &code);
                }
            }
            Done::Arcade(n) => keep_choice(&mut focus, |f| crate::arcade::heard(n, f, &mut acts)),
            Done::Follows(l, n) => {
                focus.makers = Some(l);
                focus.followers = n;
            }
            Done::Followed(handle, on) => {
                focus.discover.follow(&handle, on);
                if !on {
                    if let Some(l) = &mut focus.makers {
                        l.retain(|m| m.handle != handle);
                    }
                    if focus.screen == Screen::Following(handle) {
                        focus.go(Screen::Friends);
                    }
                }
            }
            Done::Favorited(key, on) => {
                if let Some(t) = focus.discover.thing_mut(&key) {
                    t.me.favorite = on;
                    t.item.favorites = (t.item.favorites + if on { 1 } else { -1 }).max(0);
                }
            }
            Done::Voted(key, up, says) => {
                focus.fields.insert("says".into(), says.join(" "));
                keep_choice(&mut focus, |f| {
                    if let Some(t) = f.discover.thing_mut(&key) {
                        t.me.vote = up;
                    }
                });
            }
            // a game to play: kept, and loaded in its own world
            Done::Loaded { code, version, payload } if focus.games_wanted.as_ref().is_some_and(|w| w.0 == code) => {
                let host = focus.games_wanted.take().is_some_and(|w| w.1);
                match Creation::from_payload(payload, Origin::Code(code.clone())) {
                    Ok(mut c) => {
                        c.code = Some(code.clone());
                        let id = lib.add(c);
                        if version > 0 {
                            lib.marks.insert(id.clone(), Mark { code, version, everyone: false });
                        }
                        focus.status.clear();
                        acts.0.push(if host { Act::HostGame(id) } else { Act::SoloGame(id) });
                    }
                    Err(e) => focus.status = format!("Couldn't load it: {e}"),
                }
            }
            Done::Used(Some(e)) => {
                focus.status = format!("Sorry: {e}.");
                toasts.push(focus.status.clone());
            }
            Done::Used(None) => {
                // whatever couldn't start for want of them starts now
                let waiting: Vec<String> = crate::uses::waiting().lock().unwrap().drain().collect();
                for id in waiting {
                    if info.in_world && lib.list.contains_key(&id) {
                        bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                    }
                }
            }
            Done::Shared { id, code, message, .. } if id.starts_with("world:") => {
                let world = &id["world:".len()..];
                if let Err(e) = crate::worlds::set_shared(world, &code) {
                    warn!("{e}");
                }
                focus.worlds = crate::worlds::list();
                focus.status = message;
                toasts.push(format!("Shared as {}", crate::ui::pretty_code(&code)));
            }
            Done::Loaded { code, payload, .. } if payload.manifest.is_world() => match crate::worlds::unpack(&payload, &code) {
                Ok(k) => {
                    current.fetch(&k.id, &shares, &settings);
                    focus.worlds = crate::worlds::list();
                    focus.status = format!("{} is in My worlds{}", k.name, if k.story { " as a story" } else if k.game { " as a game" } else { "" });
                    toasts.push(focus.status.clone());
                    if !info.in_world {
                        focus.go(Screen::Worlds(false));
                    }
                }
                Err(e) => focus.status = format!("Couldn't load it: {e}"),
            },
            // one of the creations a world from the market runs
            Done::Loaded { code, version, payload } if current.fetching.contains_key(&crate::share::clean_code(&code)) => {
                let world = current.fetching.remove(&crate::share::clean_code(&code)).unwrap_or_default();
                let name = payload.manifest.name.clone();
                if let Err(e) = crate::worlds::fetched(&world, &payload) {
                    warn!("{e}");
                }
                if let Ok(mut c) = Creation::from_payload(payload, Origin::Code(code.clone())) {
                    c.code = Some(code.clone());
                    let id = lib.add(c);
                    if version > 0 {
                        lib.marks.insert(id.clone(), Mark { code: code.clone(), version, everyone: false });
                    }
                    // the world it's for is being played: it starts now
                    if info.in_world && current.id.as_deref() == Some(world.as_str()) {
                        bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                        toasts.push(format!("{name} is in your world"));
                    }
                }
            }
            Done::Shared { id, code, version, everyone, message } => {
                if version > 0 {
                    lib.mark(&id, Mark { code: code.clone(), version, everyone });
                } else if let Some(c) = lib.list.get_mut(&id) {
                    c.code = Some(code.clone());
                }
                focus.status = message.clone();
                toasts.push(format!("Shared as {}", crate::ui::pretty_code(&code)));
                // a coding helper's request: tell it, and put the player back
                if focus.agent_share.as_ref().is_some_and(|a| a.sharing && a.id == id) {
                    if let Some(ask) = focus.agent_share.take() {
                        let url = if version > 0 { format!(" {}/c/{code}", settings.market.trim_end_matches('/')) } else { String::new() };
                        let who = if everyone { "to Everyone (a moderator looks at it before it's listed)" } else { "by code only" };
                        let _ = ask.reply.send(Ok(vec![crate::bridge::Part::Text(format!(
                            "Shared {who}: code {code}, version {version}.{url} {message}"
                        ))]));
                        focus.go(ask.from);
                    }
                }
            }
            // one of the player's own from the market, onto this device
            Done::Loaded { code, version, payload } if focus.mine_get.iter().any(|(c, _)| *c == crate::share::clean_code(&code)) => {
                let key = crate::share::clean_code(&code);
                let bring_it = focus.mine_get.iter().any(|(c, b)| *c == key && *b);
                focus.mine_get.retain(|(c, _)| *c != key);
                let shared = focus.my_made.as_ref().and_then(|l| l.iter().find(|m| m.code == key)).map(|m| m.visibility.clone()).unwrap_or_default();
                match lib.install_mine(payload, &code, version, shared == "everyone", shared == "draft") {
                    Ok(id) => {
                        let name = lib.list.get(&id).map(|c| c.manifest.name.clone()).unwrap_or_default();
                        focus.status = format!("{name} is on this computer now.");
                        toasts.push(format!("{name} is in your creations"));
                        if bring_it && info.in_world {
                            bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                        }
                    }
                    Err(e) => focus.status = format!("Couldn't get it: {e}"),
                }
            }
            // added from a friend's listing: kept, not brought into the world
            Done::Loaded { code, version, payload } if focus.quiet.contains(&code) => {
                focus.quiet.retain(|c| *c != code);
                match Creation::from_payload(payload, Origin::Code(code.clone())) {
                    Ok(mut c) => {
                        c.code = Some(code.clone());
                        let name = c.manifest.name.clone();
                        let id = lib.add(c);
                        if version > 0 {
                            lib.marks.insert(id, Mark { code: code.clone(), version, everyone: false });
                        }
                        focus.status = format!("Added {name} to your creations.");
                        toasts.push(format!("{name} is in your creations"));
                    }
                    Err(e) => focus.status = format!("Couldn't add it: {e}"),
                }
            }
            Done::Loaded { code, version, payload } => match Creation::from_payload(payload, Origin::Code(code.clone())) {
                Ok(mut c) => {
                    c.code = Some(code.clone());
                    let name = c.manifest.name.clone();
                    let id = lib.add(c);
                    if version > 0 {
                        lib.marks.insert(id.clone(), Mark { code: code.clone(), version, everyone: false });
                    }
                    focus.status = String::new();
                    // a mini game is played in its own world: in an ordinary
                    // one monsters roam and the land digs up. Its page says
                    // how, since playing it may open a world to others
                    if lib.is_minigame(&id) && !lib.game_world() && !matches!(net.role, Role::Client(_)) {
                        green.fetching = None;
                        focus.go(Screen::GamePage(id));
                        continue;
                    }
                    if info.in_world {
                        bring(&id, &mut lib, &mut scripts, &mut herd, &mut net, &mut toasts);
                        toasts.push(format!("{name} is in your world"));
                    }
                    // from an arch: stay in the world with it
                    if green.fetching.as_ref() == Some(&code) && info.in_world {
                        green.fetching = None;
                    } else {
                        focus.enter_inside(id);
                    }
                }
                Err(e) => {
                    if green.fetching.take().is_some() {
                        toasts.push(format!("Couldn't load it: {e}"));
                    }
                    focus.status = format!("Couldn't load it: {e}");
                }
            },
            Done::Link { url, title } => {
                focus.status.clear();
                focus.link = Some((url, title));
            }
            // hidden, and the market didn't say who to be: never their own name by accident
            Done::Pass { address, pass: None } if focus.live.mask.is_some() => focus.status = format!("Didn't join {address}: the market couldn't be reached, so you'd have come under your own name."),
            Done::Pass { address, pass } => {
                settings.mask = pass.as_deref().and_then(crate::video::Mask::on_pass);
                if settings.mask.is_some() {
                    focus.live.mask = settings.mask.clone();
                }
                crate::skins::dress(&settings, &mut net);
                match net.join(&address, settings.shown_name(), pass, settings.young) {
                    Ok(()) => focus.status = format!("Joining {address}..."),
                    Err(e) => focus.status = format!("Couldn't join {address}: {e}"),
                }
            }
            // for the world they're in still, or not at all
            Done::Vouch { world, .. } if net.pass_for() != Some(&world) => {}
            Done::Vouch { pass, line, .. } => {
                match pass {
                    Some(pass) => net.vouch(pass),
                    None => toasts.push("The market couldn't be reached to say who you are."),
                }
                if !line.is_empty() {
                    net.command(&line, 0.0);
                }
            }
            Done::Video(news) => crate::video::heard(news, &mut focus, &mut acts),
            Done::Official(None) => focus.status = "This market has no official server right now.".into(),
            Done::Official(Some((address, name))) => {
                focus.status = format!("Joining {name}...");
                // said before anyone builds something they'd miss
                toasts.push("The official worlds are being play tested: they may be reset now and then.".to_string());
                shares.pass(&Who::of(&settings), &address);
            }
            Done::Servers(list) => {
                // asked for by other pages too, which have their own words
                if focus.screen == Screen::Servers {
                    focus.status = if list.is_empty() { "No servers are listed on the market right now.".into() } else { String::new() };
                }
                focus.servers = list;
            }
            Done::Suggested { id, code } => {
                if let Some(m) = lib.marks.get(&id).cloned().filter(|m| m.code == code) {
                    lib.mark(&id, m);
                }
                focus.status = "Sent. Its maker sees it under Changes others suggested, and you'll see their answer on the market.".into();
                toasts.push("Your change is on its way to the original's maker");
            }
            Done::Suggestions { id, list } => {
                if focus.screen == Screen::Suggestions(id) {
                    focus.status.clear();
                    focus.suggestions = list;
                }
            }
            Done::Merged { id, suggestion, code, version, files } => {
                let everyone = lib.marks.get(&id).is_some_and(|m| m.everyone);
                match lib.replace_files(&id, files) {
                    Ok(()) => {
                        lib.mark(&id, Mark { code, version, everyone });
                        focus.suggestions.retain(|s| s.id != suggestion);
                        focus.status = format!("Merged: version {version} is in your folder.");
                        toasts.push(format!("Merged: version {version} is in your folder"));
                    }
                    Err(e) => focus.status = format!("Merged on the market, but couldn't write it here: {e}."),
                }
            }
            Done::Account(a) => {
                // once a session, a device that keeps its look with the account wears the account's
                if settings.skin_sync && !focus.skin_pulled {
                    focus.skin_pulled = true;
                    if adopt_skin(&mut settings, a.skin.clone()) {
                        settings.save();
                    }
                }
                focus.account = Some(a);
            }
            Done::LinkCode(code) => {
                focus.status.clear();
                focus.link_code = Some(code);
            }
            Done::Linked { name, handle, recovery, young, skin } => {
                // never looser than either: an account under 13 keeps this device to that too
                if young && !settings.young {
                    settings.young = true;
                    settings.through_relay = true;
                }
                settings.age_asked = true;
                settings.skin_sync = true;
                // the look the account already wears, if this game can draw it
                let worn = adopt_skin(&mut settings, skin);
                // the account's name, as far as names in the game go
                let game_name: String = name.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == ' ').take(20).collect();
                if !game_name.trim().is_empty() {
                    settings.name = game_name.trim().to_string();
                    settings.save();
                }
                focus.fields.remove("link");
                focus.fields.insert("name".into(), settings.name.clone());
                focus.account = Some(crate::share::Account { handle, name: name.clone(), linked: true, skin: None, tester: false });
                focus.status = if recovery {
                    format!("This device plays as {name} now. Your recovery code still works.")
                } else {
                    format!("This device plays as {name} now.")
                };
                toasts.push(format!("Playing as {name}"));
                // the first time: wearing the account's look, on to the title; none yet, choose one
                if focus.first_run {
                    if worn {
                        focus.first_look = false;
                        focus.first_run = false;
                        focus.go(Screen::Title);
                    } else {
                        acts.0.push(Act::FirstLook);
                    }
                }
            }
            Done::TesterLinked => {
                focus.fields.remove("link");
                focus.status = "Your play test page is linked. Reload it to see.".into();
                toasts.push("Play test page linked".to_string());
            }
            Done::Unlinked => {
                focus.status = "Unlinked. This device starts an account of its own.".into();
                focus.account = None;
                shares.account(&Who::of(&settings));
            }
            Done::Said(s) => {
                focus.status = s.clone();
                toasts.push(s);
            }
            Done::Library(list) => {
                focus.status = if list.is_empty() { "Nothing here yet.".into() } else { String::new() };
                focus.library = list;
            }
            // one piece to a slot, as with the ones painted here
            Done::PieceReady { id } => match crate::pieces::cached(&id) {
                Some(p) => {
                    if settings.pieces.contains(&id) {
                        settings.pieces.retain(|i| *i != id);
                    } else {
                        settings.pieces.retain(|i| crate::pieces::cached(i).map(|q| q.slot) != Some(p.slot));
                        settings.pieces.push(id);
                    }
                    settings.save();
                    focus.status.clear();
                }
                None => focus.status = "That piece didn't pass the game's checks.".into(),
            },
            Done::TagPass { pass } => {
                if settings.tag_pass != pass {
                    settings.tag_pass = pass;
                    settings.save();
                }
            }
            Done::Green { picks, jam } => {
                green.picks = picks;
                focus.jam = jam;
            }
            Done::Entered { theme } => {
                focus.status = format!("Entered in the {theme} jam. Stars it gets until the jam ends count.");
                toasts.push(format!("Entered in the {theme} jam"));
            }
            Done::MyMade { list } => {
                crate::share::cache_mine(&Who::of(&settings), &list);
                focus.my_made = Some(list);
                focus.market_offline = false;
            }
            Done::MyMadeOffline => focus.market_offline = true,
            Done::Uses { code, worlds, remixes } => focus.uses = Some((code, worlds, remixes)),
            Done::Drafted { id, code, message } => {
                focus.status = message;
                toasts.push(format!("Your friends can load {}", crate::ui::pretty_code(&code)));
                lib.draft(&id, Some(crate::creations::Draft { code, sent: crate::ui::now_unix() }));
                shares.my_made(&Who::of(&settings));
            }
            // the mark keeps the version this copy came from, so its page
            // still says the market has moved on from it
            Done::WentBack { code, version, message } => {
                focus.status = if message.is_empty() { format!("Version {version} is out, the same as the one before.") } else { message };
                toasts.push(format!("Went back: {} is at version {version}", crate::ui::pretty_code(&code)));
                shares.my_made(&Who::of(&settings));
            }
            Done::Unpublished { code, message } if lib.drafts.values().any(|d| d.code == code) => {
                let id = lib.drafts.iter().find(|(_, d)| d.code == code).map(|(id, _)| id.clone()).unwrap_or_default();
                lib.draft(&id, None);
                focus.status = crate::share::sentence(&message);
                shares.my_made(&Who::of(&settings));
            }
            Done::Unpublished { code, message } => {
                // the mark stays: sharing it again lists it anew under the same code
                focus.status = format!("Done: {message}.");
                toasts.push("Taken off the market".to_string());
                if let Some(l) = focus.my_made.as_mut() {
                    for m in l.iter_mut().filter(|m| m.code == code) {
                        m.withdrawn = true;
                    }
                }
                shares.my_made(&Who::of(&settings));
            }
            Done::FriendsMade { list, more, offset } => {
                focus.status.clear();
                let mut all = if offset == 0 { vec![] } else { focus.friends_made.take().unwrap_or_default() };
                // a page asked twice adds nothing twice
                all.truncate(offset);
                all.extend(list);
                focus.friends_made = Some(all);
                focus.made_more = more;
            }
            Done::Social(n) => focus.live_news.push(n),
            Done::Friends { page, said } => {
                focus.friends = Some(page);
                if !said.is_empty() {
                    focus.status = said;
                }
            }
            Done::WorldShared(w) => match w.secret {
                // just opened on the market: start listening for friends
                Some(secret) => {
                    let key = crate::p2p::key_text(&secret);
                    let rules = Rules { max_players: HOME_PLAYERS, join: Join::SignedIn, address: format!("p2p:{key}"), market_key: Some(w.market_key.clone()), market: settings.market.clone(), ..Default::default() };
                crate::tagpass::set_key(&w.market_key);
                    match net.share_from_home(&settings.name, &w.code, secret, crate::p2p::Relay::parse(&w.relay), settings.through_relay, rules) {
                        Ok(()) => {
                            focus.status.clear();
                            toasts.push(format!("Your world is shared as {}", crate::ui::pretty_world_code(&w.code)));
                            focus.shared = Some(SharedWorld { code: w.code, url: w.url, who: w.who, name: w.name, ..Default::default() });
                        }
                        Err(e) => {
                            shares.stop_world(&Who::of(&settings), &w.code);
                            focus.status = format!("Couldn't share it: {e}.");
                        }
                    }
                }
                // a heartbeat, or who may come or the code changed
                None => {
                    if let Some(s) = focus.shared.as_mut() {
                        if s.code != w.code {
                            toasts.push(format!("Your world's new code is {}", crate::ui::pretty_world_code(&w.code)));
                        }
                        net.set_share_code(&w.code);
                        (s.code, s.url, s.who, s.name) = (w.code, w.url, w.who, w.name);
                    }
                }
            },
            Done::WorldWay(w) => {
                let shown = if w.name.is_empty() { "a friend's world".to_string() } else { w.name.clone() };
                match net.join_p2p(&w.code, &shown, &w.key, &w.addrs, w.secret, crate::p2p::Relay::parse(&w.relay), settings.through_relay, &settings.name, w.pass, settings.young) {
                    Ok(()) => focus.status = format!("Joining {shown}..."),
                    Err(e) => focus.status = format!("Couldn't join {shown}: {e}."),
                }
            }
            Done::Worlds(list) => focus.open_worlds = list,
            Done::Unchanged { id, everyone, version } => {
                focus.status = format!("Nothing has changed since version {version}, so the market has it already.");
                focus.unchanged = Some((id, everyone));
                toasts.push(focus.status.clone());
                if let Some(ask) = focus.agent_share.take_if(|a| a.sharing) {
                    let _ = ask.reply.send(Err(format!("Nothing has changed since version {version}, so nothing new was shared. Change something, or call publish again with force set to true to save a new version anyway.")));
                    focus.go(ask.from);
                }
            }
            Done::Failed(e) => {
                // the market's out of reach: play the copy that's here
                if let Some((code, host)) = focus.games_wanted.take() {
                    if let Some(c) = lib.list.values().find(|c| c.code.as_deref() == Some(code.as_str())) {
                        focus.status.clear();
                        acts.0.push(if host { Act::HostGame(c.id.clone()) } else { Act::SoloGame(c.id.clone()) });
                        continue;
                    }
                }
                // a code fetched for an arch: say so in the world
                if green.fetching.take().is_some() && focus.screen == Screen::Playing {
                    toasts.push(format!("Couldn't fetch it: {e}"));
                }
                focus.status = format!("Sorry: {e}.");
                if let Some(ask) = focus.agent_share.take_if(|a| a.sharing) {
                    let _ = ask.reply.send(Err(format!("The market didn't take it: {e}")));
                    focus.go(ask.from);
                }
                // the screen may not show the status line, so say it too
                toasts.push(focus.status.clone());
            }
        }
    }
}

/// Behind the title and the menus opened from it the view stands still over
/// the Green, from above the hill so no trunk or roof fills the picture (the
/// spot a new player stands on has trees and a deck beside it). It runs
/// after `player::walk`, whose pull down it undoes: before it, the view hung
/// a frame's fall lower, more on a slow frame than a quick one, and shook.
pub fn title_view(focus: Res<Focus>, info: Res<WorldInfo>, mut me: ResMut<Me>) {
    if !info.in_world {
        // the next world's goals and level are news of their own
        (me.done, me.done_seen, me.level_seen) = (None, None, None);
    }
    let behind = !info.in_world && focus.screen != Screen::Playing && !focus.screen.mirror();
    if focus.screen == Screen::Title || behind {
        let s = crate::world::START;
        me.pos = Vec3::new(s.x + 0.5, 36.0, s.z + 0.5);
        (me.vel, me.fall_from, me.step_lag) = (Vec3::ZERO, me.pos.y, 0.0);
        (me.in_water, me.under_water) = (false, false);
        (me.yaw, me.pitch) = (0.0, -0.14);
    }
}

pub fn knob_number(c: &Creation, key: &str) -> Option<f64> {
    match c.knobs.get(key) {
        Some(KnobValue::Number(n)) => Some(*n),
        _ => None,
    }
}

/// A folder as a player would type it, with their home folder as `~`.
pub fn short_path(dir: &std::path::Path) -> String {
    match std::env::var_os("HOME").map(std::path::PathBuf::from) {
        Some(home) if !home.as_os_str().is_empty() && dir.starts_with(&home) => {
            format!("~/{}", dir.strip_prefix(&home).unwrap_or(dir).display())
        }
        _ => dir.display().to_string(),
    }
}

/// A slider of the color picker moved: the row being picked takes the color.
pub fn picked(focus: &mut crate::ui::Focus) {
    focus.fields.remove("pick_hex");
    if focus.picking.is_some() {
        let [h, s, v] = focus.pick;
        focus.pick_set(crate::skins::hsv_to_rgb(h, s, v));
    }
}

/// Picks up what's in a slot of the pockets, or a square of the crafting
/// grid, onto the cursor (half of it, with `half`). What the grid holds
/// stays out of reach in the slots.
pub fn pick_up(me: &mut Me, focus: &mut Focus, spot: Spot, half: bool) {
    focus.pockets = me.pockets;
    let (thing, have) = match spot {
        Spot::Slot(i) => {
            let s = focus.shown().0[i];
            (s.thing, s.count)
        }
        Spot::Cell(k) => focus.cells[focus.cell_of(k)],
    };
    if have == 0 || me.cursor.is_some() {
        return;
    }
    let k = if half { have.div_ceil(2) } else { have };
    match spot {
        Spot::Slot(i) => me.pockets.0[i].count -= k,
        Spot::Cell(c) => {
            let idx = focus.cell_of(c);
            focus.cells[idx].1 -= k;
            if focus.cells[idx].1 == 0 {
                focus.cells[idx] = (0, 0);
            }
            focus.grid_pick = 0;
            me.pockets.take(thing, k);
        }
    }
    me.cursor = Some((thing, k));
}

/// How many more of `t` a square takes: what fits on top of what's there, or
/// none when it holds something else.
fn room_at(me: &Me, focus: &Focus, spot: Spot, t: items::Thing) -> u32 {
    let (thing, have) = match spot {
        Spot::Slot(i) => (me.pockets.0[i].thing, me.pockets.0[i].count),
        Spot::Cell(k) => focus.cells[focus.cell_of(k)],
    };
    if have == 0 {
        items::stack(t)
    } else if thing == t {
        items::stack(t).saturating_sub(have)
    } else {
        0
    }
}

/// Lays out the pockets again so that, with the grid's reservation of `t`
/// hidden from the last slots, they show `shown`: the reserved things sit
/// where `Focus::shown` takes them from, not in whichever slot got them.
fn settle(me: &mut Me, focus: &Focus, t: items::Thing, shown: items::Slots) {
    let mut left = focus.reserved(t);
    let mut s = shown;
    for slot in s.0.iter_mut().rev().filter(|x| x.thing == t && !x.empty()) {
        let room = items::stack(t).saturating_sub(slot.count).min(left);
        slot.count += room;
        left -= room;
    }
    if left > 0 {
        // no slot of it has room: the last empty one holds the rest
        if let Some(slot) = s.0.iter_mut().rev().find(|x| x.empty()) {
            *slot = items::Slot { thing: t, count: left };
        } else {
            return;
        }
    }
    me.pockets = s;
}

/// Puts `k` of what's on the cursor into a square that has room for it.
fn lay_in(me: &mut Me, focus: &mut Focus, spot: Spot, k: u32) {
    let Some((t, n)) = me.cursor else { return };
    let k = k.min(n).min(room_at(me, focus, spot, t));
    if k == 0 {
        return;
    }
    match spot {
        Spot::Slot(i) => {
            focus.pockets = me.pockets;
            let mut before = focus.shown();
            let d = &mut before.0[i];
            *d = items::Slot { thing: t, count: if d.empty() { k } else { d.count + k } };
            let s = &mut me.pockets.0[i];
            *s = if s.empty() { items::Slot { thing: t, count: k } } else { items::Slot { thing: t, count: s.count + k } };
            settle(me, focus, t, before);
        }
        Spot::Cell(c) => {
            // the grid's squares only reserve what's in the pockets
            let before = focus.shown();
            let k = me.pockets.give(t, k);
            let idx = focus.cell_of(c);
            let have = if focus.cells[idx].1 > 0 { focus.cells[idx].1 } else { 0 };
            focus.cells[idx] = (t, have + k);
            focus.grid_pick = 0;
            settle(me, focus, t, before);
            me.cursor = (n > k).then_some((t, n - k));
            return;
        }
    }
    me.cursor = (n > k).then_some((t, n - k));
}

/// Puts down what's on the cursor on a square: all of it, or one; onto the
/// same thing as far as it stacks, or, with all of it, swapped with
/// something else.
pub fn put_down(me: &mut Me, focus: &mut Focus, spot: Spot, one: bool) {
    focus.pockets = me.pockets;
    let Some((t, n)) = me.cursor else { return };
    if room_at(me, focus, spot, t) > 0 {
        lay_in(me, focus, spot, if one { 1 } else { n });
        return;
    }
    if one {
        return;
    }
    // something else is there: they trade places
    match spot {
        Spot::Slot(i) => {
            let real = me.pockets.0[i];
            // some of it is laid in the grid: leave it be
            if real.empty() || focus.shown().0[i].count != real.count {
                return;
            }
            me.pockets.0[i] = items::Slot { thing: t, count: n };
            me.cursor = Some((real.thing, real.count));
        }
        Spot::Cell(k) => {
            let idx = focus.cell_of(k);
            let (old, had) = focus.cells[idx];
            focus.cells[idx] = (0, 0);
            me.cursor = None;
            me.pockets.give(t, n);
            focus.cells[idx] = (t, n);
            me.pockets.take(old, had);
            me.cursor = Some((old, had));
            focus.grid_pick = 0;
        }
    }
}

/// Shares what's on the cursor evenly among the squares that were dragged
/// across, as far as each takes it; what's left stays on the cursor.
pub fn spread(me: &mut Me, focus: &mut Focus, spots: &[Spot]) {
    focus.pockets = me.pockets;
    let Some((t, _)) = me.cursor else { return };
    let spots: Vec<Spot> = spots.iter().copied().filter(|&s| room_at(me, focus, s, t) > 0).collect();
    if spots.is_empty() {
        return;
    }
    // one at a time round the squares, so the shares come out even
    let mut full = vec![false; spots.len()];
    while me.cursor.is_some() && full.iter().any(|f| !f) {
        for (j, &s) in spots.iter().enumerate() {
            if me.cursor.is_none() {
                break;
            }
            if full[j] || room_at(me, focus, s, t) == 0 {
                full[j] = true;
                continue;
            }
            lay_in(me, focus, s, 1);
        }
    }
}
