//! Tests that need no window: the world, creations running in the sandbox,
//! and connections between games and servers, plain and over TLS.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;

use crate::creations::{Creation, Library, Manifest, Origin};
use crate::creatures::{self, Herd};
use crate::noise::Rng;
use crate::script::{KnobValue, PlayerInfo, Scripts};
use crate::transport::{self, Wire};
use crate::world::{self, Voxels};

pub(crate) fn home() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("potluck-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // set once, before any test reads it
        unsafe { std::env::set_var("POTLUCK_HOME", dir) };
    });
}

fn mossback() -> Creation {
    home();
    Library::load().list.remove("mossback").expect("the base game has the mossback")
}

pub(crate) fn world() -> Voxels {
    static WORLD: Mutex<Option<Vec<u8>>> = Mutex::new(None);
    let mut w = WORLD.lock().unwrap();
    let bytes = w.get_or_insert_with(|| world::generate(crate::SEED).encode()).clone();
    Voxels::decode(crate::SEED, &bytes).unwrap()
}

pub(crate) fn run(scripts: &mut Scripts, voxels: &mut Voxels, herd: &mut Herd, secs: f32) {
    let mut rng = Rng::new(1);
    for _ in 0..(secs * 20.0) as usize {
        creatures::step(herd, voxels, 0.05, &mut rng);
        scripts.tick(voxels, herd, 0.05);
        // what lay on the ground is picked up at once
        for d in scripts.take_loot() {
            scripts.give_to(d.player, d.thing, d.count);
        }
    }
}

#[test]
fn the_world_is_the_same_every_time_and_survives_saving() {
    let a = world::generate(crate::SEED).encode();
    let b = world::generate(crate::SEED).encode();
    assert_eq!(a, b, "the same seed makes the same world");
    let mut w = Voxels::decode(crate::SEED, &a).unwrap();
    let top = w.top(world::GREEN.x as i32, world::GREEN.z as i32);
    assert!(top > world::SEA, "the Green is above the sea");
    w.set(IVec3::new(10, 100, 10), crate::blocks::LANTERN);
    let back = Voxels::decode(crate::SEED, &w.encode()).unwrap();
    assert_eq!(back.get(10, 100, 10), crate::blocks::LANTERN);
    assert!(back.lanterns.contains(&IVec3::new(10, 100, 10)), "lanterns are found again on loading");
    assert!(Voxels::decode(crate::SEED, &a[..a.len() / 2]).is_none(), "a damaged world is refused");
}

#[test]
fn the_plaza_has_none_of_the_greens_arch_labels() {
    assert!(!crate::game::shows_arches(world::PLAZA_SEED));
    assert!(crate::game::shows_arches(1));
}

#[test]
fn the_plaza_lobby_is_a_paved_ring_in_the_sea() {
    let seed = world::PLAZA_SEED;
    let w = world::generate(seed);
    let (sx, sz) = (world::START.x as i32, world::START.z as i32);
    assert_eq!(w.top(sx, sz), world::GREEN_Y, "players start on the plaza");
    assert_eq!(w.get(sx, world::GREEN_Y, sz), crate::blocks::SMOOTH_STONE);
    // the Lobby creation's arches stand on it
    assert_eq!(w.top(192, 206), world::GREEN_Y);
    assert_eq!(w.top(192, 182), world::GREEN_Y);
    // the island's corners and the wild past it are open sea
    assert!(w.top(10, 10) < world::SEA && w.get(10, world::SEA, 10) == crate::blocks::WATER);
    let far = world::column(seed, IVec2::new(40, 40));
    assert_eq!(far.get(5, world::SEA, 5), crate::blocks::WATER, "the sea goes on past the island");
    assert!(world::height(seed, 2000.0, -900.0) < world::SEA as f32);
}

#[test]
fn the_lobbys_plaques_follow_who_is_playing() {
    home();
    let lobby = Library::load().list.remove("lobby").expect("the base game has the Lobby");
    let mut voxels = world::generate(world::PLAZA_SEED);
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&lobby, &mut herd).unwrap();
    let portal = |id: &str, players: usize, here: bool| crate::script::PortalInfo {
        id: id.into(),
        name: id.into(),
        about: String::new(),
        state: "open".into(),
        players,
        max: 16,
        mode: "survival".into(),
        danger: "gentle".into(),
        all_ages: true,
        colour: String::new(),
        here,
        lobby: here,
        plaza: here,
        game: false,
    };
    for players in [0, 1, 0] {
        scripts.shared.lock().unwrap().portal_list = vec![portal("lobby", 1, true), portal("meadow", players, false)];
        run(&mut scripts, &mut voxels, &mut herd, 3.0);
        let line = voxels.holos.titles.get("lobby/title:meadow").map(|t| t.line2.clone());
        assert_eq!(line, Some(format!("Survival - {players} playing")));
    }
}

#[test]
fn the_lobbys_gates_stand_in_an_arc_worlds_left_games_right() {
    // the live set (3 worlds, 5 mini games), a bigger one, and a crowded one
    let names = |p: &str, n: usize| (0..n).map(|i| format!("{p}{i}")).collect::<Vec<_>>();
    lobby_arc(names("w", 3), names("g", 5));
    lobby_arc(names("w", 6), names("g", 6));
    lobby_arc(names("w", 1), names("g", 8));
    lobby_arc(vec!["meadow".into(), "creative".into(), "wilds".into(), "isles".into(), "fen".into(), "dunes".into(), "peaks".into()], vec!["bedwars".into(), "skywars".into(), "buildbattle".into(), "wrangle".into(), "trapsmith".into(), "parkour".into()]);
}

fn lobby_arc(worlds: Vec<String>, games: Vec<String>) {
    home();
    let lobby = Library::load().list.remove("lobby").expect("the base game has the Lobby");
    let mut voxels = world::generate(world::PLAZA_SEED);
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&lobby, &mut herd).unwrap();
    let portal = |id: &str, here: bool, game: bool| crate::script::PortalInfo {
        id: id.into(),
        name: id.into(),
        about: String::new(),
        state: "open".into(),
        players: 0,
        max: 16,
        mode: "survival".into(),
        danger: "gentle".into(),
        all_ages: true,
        colour: String::new(),
        here,
        lobby: here,
        plaza: here,
        game,
    };
    let mut list = vec![portal("lobby", true, false)];
    for w in &worlds {
        list.push(portal(w, false, false));
    }
    for g in &games {
        list.push(portal(g, false, true));
    }
    scripts.shared.lock().unwrap().portal_list = list;
    run(&mut scripts, &mut voxels, &mut herd, 3.0);
    let at = |id: &str| {
        let g = voxels.holos.gates.get(&format!("lobby/gate:{id}")).unwrap_or_else(|| panic!("a gate for {id}"));
        Vec2::new(g.at[0], g.at[2])
    };
    let middle = Vec2::new(world::PLAZA.x, world::PLAZA.z);
    let start = Vec2::new(world::START.x, world::START.z);
    let ids: Vec<&str> = worlds.iter().chain(&games).map(|s| s.as_str()).collect();
    for &id in &ids {
        let p = at(id);
        let game = games.iter().any(|g| g == id);
        assert!(if game { p.x > middle.x } else { p.x < middle.x }, "{id} is on its side: {p}");
        assert!(p.y < middle.y + 1.0, "{id} is ahead of the middle: {p}");
        assert!(p.distance(middle) < world::PLAZA_R - 3.0, "{id} is on the plaza: {p}");
    }
    // seen from where players arrive, no gate stands in front of another
    for &a in &ids {
        for &b in &ids {
            let (pa, pb) = (at(a), at(b));
            if a == b || pa.distance(start) >= pb.distance(start) {
                continue;
            }
            let d = (pb - start).normalize();
            let off = (pa - start) - d * (pa - start).dot(d);
            assert!(off.length() > 3.5, "{a} at {pa} stands in front of {b} at {pb}");
        }
    }
    // one arc, one row: every gate the same distance from the middle, and
    // neighbours far enough apart that their names don't overlap
    let r0 = at(ids[0]).distance(middle);
    for &id in &ids {
        assert!((at(id).distance(middle) - r0).abs() < 0.01, "{id} is on the one arc, not a second row");
    }
    for side in [&worlds, &games] {
        for pair in side.windows(2) {
            let gap = at(&pair[0]).distance(at(&pair[1]));
            assert!(gap > 7.5, "{} and {} are only {gap} apart", pair[0], pair[1]);
        }
    }
    // each gate faces the middle, its name hangs straight over it, and the
    // frame is the game's (it turns with the gate), not blocks on the grid
    let basalt = crate::blocks::by_name("Basalt bricks").unwrap();
    for &id in &ids {
        let g = &voxels.holos.gates[&format!("lobby/gate:{id}")];
        let n = Vec2::new(g.normal()[0], g.normal()[2]);
        let to_middle = (middle - at(id)).normalize();
        assert!(n.dot(to_middle) > 0.999, "{id} faces {n}, the middle is {to_middle} away");
        assert!(g.frame, "{id} has a frame drawn round it");
        let t = &voxels.holos.titles[&format!("lobby/title:{id}")];
        assert!((t.at[0] - g.at[0]).abs() < 1e-4 && (t.at[2] - g.at[2]).abs() < 1e-4, "{id}'s name is over it: {:?} {:?}", t.at, g.at);
        assert!(t.at[1] > g.at[1] + g.h as f32, "{id}'s name is above the opening");
        let (gx, gz) = (g.at[0].floor() as i32, g.at[2].floor() as i32);
        for x in gx - 3..=gx + 3 {
            for z in gz - 3..=gz + 3 {
                for y in 24..32 {
                    assert_ne!(voxels.get(x, y, z), basalt, "no block frame by {id}");
                }
            }
        }
    }
    let first = voxels.holos.titles.get(&format!("lobby/title:{}", games[0])).unwrap();
    assert!(first.line2.starts_with("Mini game"), "{}", first.line2);
}

#[test]
fn mossbacks_spawn_wander_and_buck_their_riders() {
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&mossback(), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 2.0);
    assert_eq!(herd.bodies.len(), 3, "count = 3 keeps three about");
    let home = world::paddock();
    assert!(herd.bodies.values().all(|b| b.pos.distance(home) < 12.0), "they start in the paddock");
    let start: Vec<Vec3> = herd.bodies.values().map(|b| b.pos).collect();
    run(&mut scripts, &mut voxels, &mut herd, 10.0);
    let moved = herd.bodies.values().zip(&start).any(|(b, s)| b.pos.distance(*s) > 0.5);
    assert!(moved, "they wander");

    let id = *herd.bodies.keys().next().unwrap();
    let me = PlayerInfo { id: 7, name: "Ken".into(), pos: herd.bodies[&id].pos };
    scripts.players = vec![me.clone()];
    herd.bodies.get_mut(&id).unwrap().rider = Some(7);
    scripts.event(&mut voxels, &mut herd, id, "ridden", &me);
    assert_eq!(herd.bodies[&id].says.as_ref().map(|s| s.0.as_str()), Some("Mmmf?"));
    let mut thrown = false;
    for _ in 0..120 {
        run(&mut scripts, &mut voxels, &mut herd, 1.0);
        if let Some((pid, v)) = scripts.out.throws.first() {
            assert_eq!(*pid, 7);
            assert!(v.y > 0.0, "a buck throws you up");
            thrown = true;
            break;
        }
    }
    assert!(thrown, "sooner or later a mossback bucks");
}

#[test]
fn knobs_and_hot_reload_change_creatures_but_keep_them() {
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let mut c = mossback();
    scripts.start(&c, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 1.0);
    let ids: Vec<u64> = herd.bodies.keys().copied().collect();
    let knobs = &scripts.vms["mossback"].knobs;
    assert!(knobs.iter().any(|k| k.key == "buck" && k.value == KnobValue::Number(6.0)));

    // Tweak: a new shell colour
    c.knobs.insert("shell".into(), KnobValue::Color("#c03030".into()));
    scripts.start(&c, &mut herd).unwrap();
    let shell = herd.bodies[&ids[0]].parts.iter().find(|p| p.name == "shell").unwrap().color;
    assert!(shell[0] > 0.5 && shell[1] < 0.3, "the shell takes the knob's color: {shell:?}");

    // an edit to the code: pink moss
    let code = c.files["main.luau"].replace("color = \"#6fa64a\"", "color = \"#ff7ab8\"");
    c.files.insert("main.luau".into(), code);
    scripts.start(&c, &mut herd).unwrap();
    let mut now: Vec<u64> = herd.bodies.keys().copied().collect();
    now.sort();
    let mut before = ids.clone();
    before.sort();
    assert_eq!(now, before, "the same creatures carry on after a reload");
    let moss = herd.bodies[&ids[0]].parts.iter().find(|p| p.name == "moss").unwrap().color;
    assert!(moss[0] > 0.9 && moss[1] < 0.6, "the moss is pink now: {moss:?}");
}

/// A player's pockets with these in, put in as their game would, as the
/// host last heard.
trait Carry {
    fn carry<T: Copy + Into<crate::items::Thing>>(&mut self, player: u32, survival: bool, list: &[(T, u32)], seen: u32);
    /// How many of a thing the host thinks a player carries.
    fn carried<T: Into<crate::items::Thing>>(&self, player: u32, thing: T) -> u32;
}

impl Carry for Scripts {
    fn carry<T: Copy + Into<crate::items::Thing>>(&mut self, player: u32, survival: bool, list: &[(T, u32)], seen: u32) {
        let mut slots = crate::items::Slots::default();
        for &(t, n) in list {
            slots.give(t.into(), n);
        }
        self.set_pockets(player, survival, &slots.filled(), seen, None);
    }
    fn carried<T: Into<crate::items::Thing>>(&self, player: u32, thing: T) -> u32 {
        self.shared.lock().unwrap().pockets.get(&player).map(|p| p.count(thing.into())).unwrap_or(0)
    }
}

fn creation(code: &str) -> Creation {
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    files.insert("potluck.toml".into(), "name = \"Test\"\nby = \"Tests\"\nkind = \"creature\"\nmain = \"main.luau\"\n".into());
    files.insert("main.luau".into(), code.into());
    let manifest: Manifest = toml::from_str(&files["potluck.toml"]).unwrap();
    Creation { id: "test".into(), manifest, files, dir: None, origin: Origin::Mine, stamp: 0, knobs: BTreeMap::new(), code: None, all_ages: false }
}

const BOX: &str = r##"
local world = require("@potluck/world")
local Thing = world.creature {
    name = "Thing", count = 1, home = "paddock",
    body = { { "box", size = { 1, 1, 1 }, at = { 0, 0.5, 0 }, color = "#ffffff" } },
}
"##;

#[test]
fn a_creature_used_before_its_first_step_is_spawned_first() {
    // spawned by a timer, and patted before its first tick: `spawned` comes
    // first, so `used` finds the field it sets (the soak caught Gloomlings
    // stopping over this)
    let code = r##"
local world = require("@potluck/world")
local Thing = world.creature {
    name = "Thing", count = 0, home = "paddock",
    body = { { "box", size = { 1, 1, 1 }, at = { 0, 0.5, 0 }, color = "#ffffff" } },
}
function Thing:spawned() self.pats = 0 end
function Thing:used(player) self.pats += 1; print("pats " .. self.pats) end
world.after(0.1, function() world.spawn(Thing, world.spot("paddock")) end)
"##;
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&creation(code), &mut herd).unwrap();
    for _ in 0..20 {
        scripts.tick(&mut voxels, &mut herd, 0.05);
        if !herd.bodies.is_empty() {
            break;
        }
    }
    let id = *herd.bodies.keys().next().expect("the timer spawns one");
    let ada = PlayerInfo { id: 1, name: "Ada".into(), pos: herd.bodies[&id].pos };
    scripts.players = vec![ada.clone()];
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    let vm = &scripts.vms["test"];
    assert_eq!(vm.error, None, "no error");
    assert!(vm.log.iter().any(|l| l.contains("pats 1")), "used once, after spawned: {:?}", vm.log);
}

#[test]
fn a_creation_that_never_stops_is_stopped() {
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&creation(&format!("{BOX}\nfunction Thing:tick(dt) while true do end end")), &mut herd).unwrap();
    let t = Instant::now();
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    assert!(t.elapsed() < Duration::from_secs(5), "the interrupt ends a loop that never stops");
    let vm = &scripts.vms["test"];
    assert!(vm.error.as_deref().unwrap_or("").contains("too long"), "the creator is told: {:?}", vm.error);
}

#[test]
fn worlds_are_kept_with_what_you_carry_and_where_you_stood() {
    use crate::ui::{Act, Acts, Focus, Screen, WorldInfo};
    use crate::worlds::{self, Current};
    home();
    let mut app = App::new();
    app.insert_resource(Library::load())
        .insert_resource(Scripts::default())
        .insert_resource(Herd::default())
        .insert_resource(crate::net::Net::default())
        .insert_resource(crate::ui::Toasts::default())
        .insert_resource(crate::settings::Settings::default())
        .insert_resource(crate::player::Me::default())
        .insert_resource(world())
        .insert_resource(WorldInfo::default())
        .insert_resource(Focus::default())
        .insert_resource(crate::render::Clock::default())
        .init_resource::<Acts>()
        .init_resource::<Current>()
        .init_resource::<crate::share::ShareJobs>()
        .add_systems(Update, worlds::acts);
    let act = |app: &mut App, a: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(a);
        // one frame is enough: a new world is entered in the frame it's made
        app.update();
        // what's left is `game::do_acts`'s, which this test hasn't got
        app.world_mut().resource_mut::<Acts>().0.clear();
    };
    // a new world, played straight away, from a seed of its own
    act(&mut app, Act::NewWorld(false));
    assert_eq!(app.world().resource::<Focus>().screen, Screen::NewWorld(false), "it asks first");
    act(&mut app, Act::MakeWorld(false));
    let id = app.world().resource::<Current>().id.clone().expect("it's being played");
    assert!(app.world().resource::<WorldInfo>().in_world);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Playing);
    let kept = worlds::list().into_iter().find(|k| k.id == id).expect("it's listed");
    assert!(kept.name.starts_with("World "), "{}", kept.name);
    assert_eq!(app.world().resource::<Voxels>().seed, kept.seed, "its own island");
    assert!(!app.world().resource::<Scripts>().vms.is_empty(), "the base game runs in it");
    // build, carry, move and get hurt
    let spot = IVec3::new(200, 70, 200);
    let planks = crate::blocks::by_name("Planks").unwrap();
    {
        let w = app.world_mut();
        w.resource_mut::<Voxels>().set(spot, planks);
        let mut me = w.resource_mut::<crate::player::Me>();
        me.pockets.0[2] = crate::items::Slot { thing: planks.into(), count: 17 };
        // and something in the backpack, and a tool
        me.pockets.0[30] = crate::items::Slot { thing: crate::items::STONE_AXE, count: 1 };
        me.slot = 2;
        me.pos = Vec3::new(205.5, 71.0, 190.5);
        me.yaw = 1.25;
        me.health = 13.0;
    }
    // the store is the world's own
    app.world().resource::<Scripts>().shared.lock().unwrap().store.set("test", "note", Some(serde_json::json!("kept"))).unwrap();
    act(&mut app, Act::Leave);
    assert!(app.world().resource::<Current>().id.is_none());
    // the title's island and a fresh player, as after leaving
    {
        let w = app.world_mut();
        *w.resource_mut::<Voxels>() = world();
        *w.resource_mut::<crate::player::Me>() = crate::player::Me::default();
        w.resource::<Scripts>().shared.lock().unwrap().store = Default::default();
        w.resource_mut::<WorldInfo>().in_world = false;
    }
    act(&mut app, Act::OpenWorlds(false));
    assert!(app.world().resource::<Focus>().worlds.iter().any(|k| k.id == id), "the list has it");
    {
        let w = app.world();
        let (title, items) = crate::ui::menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<crate::settings::Settings>(), w.resource::<WorldInfo>());
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(title, "My worlds");
        assert_eq!(labels[0], "New world");
        assert!(labels.contains(&kept.name.as_str()), "{labels:?}");
        assert!(labels.contains(&"Back"));
    }
    // the title island's gardeners asked something while the menu was up
    app.world_mut().resource_mut::<crate::player::Me>().panel = Some(crate::script::Panel { creation: "gnome".into(), ask: 1, title: "Welcome to the Green".into(), text: String::new(), choices: vec![], things: vec![], slots: 0, find: false, places: vec![], readable: false });
    act(&mut app, Act::PlayWorld(id.clone(), false));
    {
        let w = app.world();
        assert!(w.resource::<crate::player::Me>().panel.is_none(), "the title's welcome doesn't follow into a world");
        assert_eq!(w.resource::<Voxels>().at(spot), planks, "what was built is still there");
        let me = w.resource::<crate::player::Me>();
        assert_eq!((me.pockets.0[2], me.slot), (crate::items::Slot { thing: planks.into(), count: 17 }, 2), "and what was carried");
        assert_eq!(me.pockets.0[30], crate::items::Slot { thing: crate::items::STONE_AXE, count: 1 }, "in the backpack too");
        assert!(me.pos.distance(Vec3::new(205.5, 71.0, 190.5)) < 0.01 && (me.yaw - 1.25).abs() < 1e-4, "where they stood: {:?}", me.pos);
        assert_eq!(me.health, 13.0);
        assert_eq!(w.resource::<Scripts>().shared.lock().unwrap().store.get("test", "note").cloned(), Some(serde_json::json!("kept")));
    }
    // an open world can't be deleted; renamed, it keeps its folder
    act(&mut app, Act::ForgetWorld(id.clone()));
    assert!(worlds::list().iter().any(|k| k.id == id), "still there while it's open");
    act(&mut app, Act::Leave);
    app.world_mut().resource_mut::<Focus>().fields.insert("world_name".into(), "  Ada's island  ".into());
    act(&mut app, Act::RenameWorld(id.clone()));
    assert_eq!(worlds::list().iter().find(|k| k.id == id).map(|k| k.name.as_str()), Some("Ada's island"));
    act(&mut app, Act::ForgetWorld(id.clone()));
    assert!(!worlds::list().iter().any(|k| k.id == id), "deleted for good");
    // nothing outside the worlds folder can be named
    assert!(worlds::forget("../creations").is_err() && worlds::load("a/b").is_err());
}

#[test]
fn a_new_world_starts_with_its_own_pockets_not_the_last_worlds() {
    use crate::ui::{Act, Acts, Focus, WorldInfo};
    use crate::worlds::{self, Current};
    home();
    let mut app = App::new();
    app.insert_resource(Library::load())
        .insert_resource(Scripts::default())
        .insert_resource(Herd::default())
        .insert_resource(crate::net::Net::default())
        .insert_resource(crate::ui::Toasts::default())
        .insert_resource(crate::settings::Settings::default())
        .insert_resource(crate::player::Me::default())
        .insert_resource(world())
        .insert_resource(WorldInfo::default())
        .insert_resource(Focus::default())
        .insert_resource(crate::render::Clock::default())
        .init_resource::<Acts>()
        .init_resource::<Current>()
        .init_resource::<crate::share::ShareJobs>()
        .add_systems(Update, worlds::acts);
    let act = |app: &mut App, a: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(a);
        app.update();
        app.world_mut().resource_mut::<Acts>().0.clear();
    };
    act(&mut app, Act::NewWorld(false));
    act(&mut app, Act::MakeWorld(false));
    let first = app.world().resource::<Current>().id.clone().expect("playing");
    let planks = crate::blocks::by_name("Planks").unwrap();
    {
        let mut me = app.world_mut().resource_mut::<crate::player::Me>();
        me.pockets.0[2] = crate::items::Slot { thing: planks.into(), count: 17 };
        me.pockets.0[30] = crate::items::Slot { thing: crate::items::STONE_AXE, count: 1 };
        me.cursor = Some((planks.into(), 5));
        me.slot = 2;
    }
    // leaving keeps the player's body as the game does, and a second world is made
    act(&mut app, Act::Leave);
    act(&mut app, Act::NewWorld(false));
    act(&mut app, Act::MakeWorld(false));
    let second = app.world().resource::<Current>().id.clone().expect("playing");
    assert_ne!(first, second);
    {
        let me = app.world().resource::<crate::player::Me>();
        assert_eq!(me.pockets, crate::items::Slots::starting(crate::blocks::STARTER_HOTBAR), "the starting kit, nothing from the first world");
        assert!(me.cursor.is_none() && me.slot == 0);
    }
    // and each world keeps its own when they're played again
    act(&mut app, Act::Leave);
    act(&mut app, Act::PlayWorld(first.clone(), false));
    {
        let me = app.world().resource::<crate::player::Me>();
        assert_eq!(me.pockets.0[2].count, 17);
        assert_eq!(me.pockets.0[30].thing, crate::items::STONE_AXE);
    }
    act(&mut app, Act::Leave);
    act(&mut app, Act::PlayWorld(second.clone(), false));
    assert_eq!(app.world().resource::<crate::player::Me>().pockets.0[30].count, 0, "the second world never got the axe");
    act(&mut app, Act::Leave);
    for id in [first, second] {
        worlds::forget(&id).unwrap();
    }
}

#[test]
fn a_worlds_settings_file_says_what_the_world_is() {
    use crate::worldcfg::{self, WorldConfig};
    // every setting is written, and reads back the same
    let mut cfg = WorldConfig { name: "Ada's island".into(), seed: "banana".into(), ..Default::default() };
    cfg.game.mode = "survival".into();
    cfg.game.locked = true;
    cfg.game.difficulty = "hard".into();
    cfg.game.cheats = false;
    cfg.game.keep_inventory = true;
    cfg.rules.pvp = true;
    cfg.time.cycle = false;
    cfg.time.start = "noon".into();
    cfg.start.biome = "desert".into();
    cfg.creations.enable = vec!["pet".into()];
    cfg.creations.disable = vec!["fire".into(), "hunger".into()];
    let text = cfg.render();
    assert!(text.contains("# ") && text.contains("keep_inventory = true"), "{text}");
    assert_eq!(WorldConfig::parse(&text).unwrap(), cfg);
    // the usual settings are what a new world gets, and an empty file means them
    assert_eq!(WorldConfig::parse(&WorldConfig { name: "W".into(), ..Default::default() }.render()).unwrap().game, Default::default());
    assert_eq!(WorldConfig::parse("name = \"Just a name\"\n").unwrap().rules, Default::default());
    // a number is a seed as it is, and words are the same world every time
    assert_eq!(worldcfg::seed_of("4242"), Some(4242));
    assert_eq!(worldcfg::seed_of(" banana "), worldcfg::seed_of("banana"));
    assert_ne!(worldcfg::seed_of("banana"), worldcfg::seed_of("bananas"));
    assert_eq!(worldcfg::seed_of("  "), None);
    assert_eq!(worldcfg::seed_of(" Void "), Some(crate::world::VOID_SEED), "the word void is a world with no land");
    assert_eq!(WorldConfig::parse("name = \"W\"\nseed = 77\n").unwrap().seed, "77", "a number in the file is fine too");
    // mistakes are named, with their line
    let bad = |text: &str| WorldConfig::parse(text).unwrap_err();
    let e = bad("name = \"W\"\n\n[game]\nmodee = \"survival\"\n");
    assert!(e.contains("line 4") && e.contains("modee"), "{e}");
    let e = bad("name = \"W\"\n[game]\ndifficulty = \"brutal\"\n");
    assert!(e.contains("game.difficulty") && e.contains("brutal") && e.contains("gentle"), "{e}");
    let e = bad("name = \"W\"\n[game]\nlocked = true\n");
    assert!(e.contains("game.locked"), "locked needs a mode: {e}");
    let e = bad("name = \"W\"\n[start]\nbiome = \"moon\"\n");
    assert!(e.contains("start.biome") && e.contains("desert"), "{e}");
    let e = bad("name = \"W\"\n[time]\nstart = \"teatime\"\n");
    assert!(e.contains("time.start") && e.contains("teatime"), "{e}");
    let e = bad("name = \"W\"\n[creations]\nenable = [\"a\"]\ndisable = [\"a\"]\n");
    assert!(e.contains("both enable and disable"), "{e}");
    let e = bad("name = \"W\"\n[rules]\npvp = \"yes\"\n");
    assert!(e.contains("line 3"), "a word where a switch goes: {e}");
    assert!(bad("name = \"\"\n").contains("needs a name"));
    assert!(bad("name = \"W\"\nseed = -5\n").contains("seed"));
    // creations named have to be there
    let have = ["mine".to_string()];
    let all = ["mine".to_string(), "fire".to_string()];
    let mut c = WorldConfig { name: "W".into(), ..Default::default() };
    c.creations.enable = vec!["gone".into()];
    assert!(c.check_creations(&have, &all).unwrap_err().contains("no creation of yours called \"gone\""));
    c.creations.enable = vec!["mine".into()];
    c.creations.disable = vec!["fire".into()];
    assert!(c.check_creations(&have, &all).is_ok());
    c.creations.disable = vec!["nothing".into()];
    assert!(c.check_creations(&have, &all).unwrap_err().contains("creations.disable"));
}

#[test]
fn every_place_to_begin_has_a_spot_and_it_is_that_kind_of_land() {
    use crate::worldcfg::{self, BIOMES};
    let seed = 4242;
    for (id, label, biome) in BIOMES {
        assert!(!label.is_empty());
        let Some(biome) = biome else { continue };
        let (x, z) = worldcfg::find_start(seed, *biome).unwrap_or_else(|| panic!("no {id} anywhere"));
        assert_eq!(crate::world::biome(seed, x, z), *biome, "{id} at {x} {z}");
        assert!(crate::world::height(seed, x, z) > crate::world::SEA as f32, "{id} is above the sea ({})", crate::world::height(seed, x, z));
        // the same spot every time
        assert_eq!(worldcfg::find_start(seed, *biome), Some((x, z)));
    }
    assert_eq!(worldcfg::biome_of("green").unwrap(), None);
    assert!(worldcfg::biome_of("atlantis").is_err());
}

#[test]
fn a_new_world_asks_for_its_settings_and_plays_by_them() {
    use crate::creations::Origin;
    use crate::ui::{Act, Acts, Focus, Screen, WorldInfo};
    use crate::worlds::{self, Current};
    home();
    let mut app = App::new();
    let mut lib = Library::load();
    let mut own = creation("return {}");
    own.id = "pet-test".into();
    own.manifest.name = "Pet".into();
    own.origin = Origin::Mine;
    lib.list.insert(own.id.clone(), own);
    // a base creation to turn off
    let off = lib.list.values().find(|c| c.origin == Origin::Base && c.id == "fire").map(|c| c.id.clone()).expect("the base game has Fire");
    app.insert_resource(lib)
        .insert_resource(Scripts::default())
        .insert_resource(Herd::default())
        .insert_resource(crate::net::Net::default())
        .insert_resource(crate::ui::Toasts::default())
        .insert_resource(crate::settings::Settings::default())
        .insert_resource(crate::player::Me::default())
        .insert_resource(world())
        .insert_resource(WorldInfo::default())
        .insert_resource(Focus::default())
        .insert_resource(crate::render::Clock::default())
        .init_resource::<Acts>()
        .init_resource::<Current>()
        .init_resource::<crate::share::ShareJobs>()
        .add_systems(Update, worlds::acts);
    let act = |app: &mut App, a: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(a);
        app.update();
        app.world_mut().resource_mut::<Acts>().0.clear();
    };
    let opt = |app: &mut App, k: &str| act(app, Act::NewOpt(k.into(), 1));
    act(&mut app, Act::NewWorld(false));
    assert_eq!(app.world().resource::<Focus>().screen, Screen::NewWorld(false));
    // every page has something to show, and Back and a way to make it
    for page in 0..crate::ui::NEW_WORLD_PAGES.len() {
        app.world_mut().resource_mut::<Focus>().new_page = page;
        let w = app.world();
        let (title, items) = crate::ui::menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<crate::settings::Settings>(), w.resource::<WorldInfo>());
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(title, "A new world");
        assert!(labels.contains(&"Make the world") && labels.contains(&"Back"), "{page}: {labels:?}");
        if crate::ui::NEW_WORLD_PAGES[page] == "Creations" {
            assert!(labels.contains(&"Pet"), "your own creations are listed: {labels:?}");
        }
    }
    app.world_mut().resource_mut::<Focus>().new_page = 0;
    {
        let mut f = app.world_mut().resource_mut::<Focus>();
        f.fields.insert("nw_name".into(), "Dune camp".into());
        f.fields.insert("nw_seed".into(), "sandy words".into());
    }
    // survival, kept, hard, no cheats, keep what you carry, no day cycle, noon, a desert, Pet on and Fire off
    assert_eq!(app.world().resource::<Focus>().new_world.game.mode, "survival", "new worlds start in survival");
    opt(&mut app, "locked");
    opt(&mut app, "difficulty");
    assert_eq!(app.world().resource::<Focus>().new_world.game.difficulty, "normal");
    act(&mut app, Act::NewOpt("difficulty".into(), 1));
    assert_eq!(app.world().resource::<Focus>().new_world.game.difficulty, "hard");
    act(&mut app, Act::NewOpt("difficulty".into(), -1));
    act(&mut app, Act::NewOpt("difficulty".into(), 1));
    for k in ["cheats", "keep_inventory", "pvp", "cycle", "creation:pet-test"] {
        opt(&mut app, k);
    }
    while app.world().resource::<Focus>().new_world.time.start != "noon" {
        opt(&mut app, "time");
    }
    while app.world().resource::<Focus>().new_world.start.biome != "desert" {
        opt(&mut app, "biome");
    }
    app.world_mut().resource_mut::<Focus>().new_world.creations.disable.push(off.clone());
    // a mistake stays on the screen, with what's wrong
    app.world_mut().resource_mut::<Focus>().new_world.creations.enable.push("nothing-of-mine".into());
    act(&mut app, Act::MakeWorld(false));
    assert!(app.world().resource::<Current>().id.is_none(), "not made");
    assert!(app.world().resource::<Focus>().status.contains("nothing-of-mine"), "{}", app.world().resource::<Focus>().status);
    app.world_mut().resource_mut::<Focus>().new_world.creations.enable.retain(|c| c != "nothing-of-mine");
    act(&mut app, Act::MakeWorld(false));
    let id = app.world().resource::<Current>().id.clone().expect("made and played");
    let kept = worlds::list().into_iter().find(|k| k.id == id).unwrap();
    assert_eq!(kept.name, "Dune camp");
    assert_eq!(kept.seed, crate::worldcfg::seed_of("sandy words").unwrap());
    assert_eq!((kept.mode, kept.start_mode), (Some(true), Some(true)));
    assert_eq!(kept.danger, crate::script::Danger::Hard);
    assert!(!kept.cheats && kept.rules.keep_inventory && kept.rules.pvp && !kept.daylight);
    // and it plays by them
    {
        let w = app.world();
        assert!(w.resource::<crate::settings::Settings>().survival, "begins in survival");
        assert_eq!(w.resource::<crate::net::Net>().kept(), Some(true), "and stays there");
        assert!(!w.resource::<crate::net::Net>().cheats && !w.resource::<crate::net::Net>().op(), "no cheats, so no ops, the host's own player included");
        let clock = w.resource::<crate::render::Clock>();
        assert!(!clock.running && (clock.time - 0.5).abs() < 0.01, "noon, held: {} {}", clock.running, clock.time);
        let rules = w.resource::<Scripts>().world_rules();
        assert!(rules.keep_inventory && rules.pvp && rules.fire_spreads);
        assert_eq!(rules.get("keep_inventory"), Some(true));
        let lib = w.resource::<Library>();
        assert!(lib.running.contains(&"pet-test".to_string()), "Pet runs: {:?}", lib.running);
        assert!(!lib.running.contains(&off), "Fire doesn't");
        assert!(lib.running.len() > 5, "the rest of the base game does");
        let me = w.resource::<crate::player::Me>();
        let seed = kept.seed;
        assert_eq!(crate::world::biome(seed, me.pos.x, me.pos.z), crate::world::wild::Biome::Desert, "begins in a desert, at {:?}", me.pos);
        assert!(me.spawn.is_some());
    }
    // its settings file is there, and is what the world is
    let path = worlds::config_path(&id).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("name = \"Dune camp\"") && text.contains("biome = \"desert\"") && text.contains("difficulty = \"hard\""), "{text}");
    act(&mut app, Act::Leave);
    {
        let w = app.world();
        assert!(w.resource::<crate::net::Net>().cheats && w.resource::<crate::render::Clock>().running, "leaving puts the usual back");
        assert!(w.resource::<crate::player::Me>().spawn.is_none());
    }
    // editing the file changes the world; a mistake is named and the world isn't opened
    std::fs::write(&path, text.replace("difficulty = \"hard\"", "difficulty = \"peaceful\"").replace("cheats = false", "cheats = true")).unwrap();
    act(&mut app, Act::OpenWorlds(false));
    assert_eq!(app.world().resource::<Focus>().worlds.iter().find(|k| k.id == id).map(|k| k.danger), Some(crate::script::Danger::Peaceful), "the list follows the file");
    act(&mut app, Act::PlayWorld(id.clone(), false));
    assert!(app.world().resource::<Current>().id.is_some());
    assert!(app.world().resource::<crate::net::Net>().cheats);
    assert_eq!(app.world().resource::<Scripts>().shared.lock().unwrap().danger, crate::script::Danger::Peaceful);
    // a start time is where a new world begins; this one's day doesn't go by, so it holds every time
    act(&mut app, Act::Leave);
    std::fs::write(&path, text.replace("pvp = true", "pvp = maybe")).unwrap();
    act(&mut app, Act::PlayWorld(id.clone(), false));
    assert!(app.world().resource::<Current>().id.is_none());
    let status = app.world().resource::<Focus>().status.clone();
    assert!(status.contains("world.toml, line") && status.contains("pvp"), "{status}");
    // a played world keeps its seed
    std::fs::write(&path, text.replace(&format!("seed = {}", kept.seed), "seed = 12345")).unwrap();
    act(&mut app, Act::PlayWorld(id.clone(), false));
    assert!(app.world().resource::<Focus>().status.contains("seed can't change"), "{}", app.world().resource::<Focus>().status);
    // changes from the Change page are written to the file
    std::fs::write(&path, &text).unwrap();
    act(&mut app, Act::WorldSetting(id.clone(), "cheats".into()));
    act(&mut app, Act::WorldRule(id.clone(), "pvp".into()));
    let now = std::fs::read_to_string(&path).unwrap();
    assert!(now.contains("cheats = true") && now.contains("pvp = false"), "{now}");
    assert!(now.contains("biome = \"desert\""), "and nothing else moved");
    // the Change page has its pages, each with Back
    for page in 0..crate::ui::CHANGE_PAGES.len() {
        let mut f = app.world_mut().resource_mut::<Focus>();
        f.worlds = worlds::list();
        f.change_page = page;
        f.screen = Screen::Forget(id.clone());
        let w = app.world();
        let (_, items) = crate::ui::menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<crate::settings::Settings>(), w.resource::<WorldInfo>());
        assert!(items.iter().any(|i| i.label == "Back"), "{page}");
    }
    // Back out of a new world with its file written drops that world
    act(&mut app, Act::NewWorld(false));
    act(&mut app, Act::NewWorldFile);
    let draft = app.world().resource::<Focus>().draft_id.clone().expect("written");
    assert!(worlds::config_path(&draft).unwrap().exists());
    act(&mut app, Act::NewWorldCancel(false));
    assert!(!worlds::list().iter().any(|k| k.id == draft), "dropped");
    // and a file edited before it's made is what's made
    act(&mut app, Act::NewWorld(false));
    act(&mut app, Act::NewWorldFile);
    let draft = app.world().resource::<Focus>().draft_id.clone().unwrap();
    let p = worlds::config_path(&draft).unwrap();
    let t = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, t.replace("mode = \"survival\"", "mode = \"creative\"").replace("fire_spreads = true", "fire_spreads = false")).unwrap();
    act(&mut app, Act::NewWorldReload);
    assert_eq!(app.world().resource::<Focus>().new_world.game.mode, "creative");
    act(&mut app, Act::MakeWorld(false));
    let k = worlds::list().into_iter().find(|k| k.id == draft).unwrap();
    assert_eq!(k.start_mode, Some(false));
    assert!(!k.rules.fire_spreads);
    act(&mut app, Act::Leave);
    act(&mut app, Act::ForgetWorld(draft));
    act(&mut app, Act::ForgetWorld(id));
}

#[test]
fn a_world_without_cheats_has_no_commands_that_change_the_game() {
    use crate::commands::{host, Asked, Do, Player};
    let mut chat = crate::chat::Chat::default();
    let here = [Player { id: 1, name: "Ken".into(), op: true, trips: (false, true), ..Default::default() }];
    let mut ask = |text: &str| host(&mut chat, Asked { who: crate::chat::Speaker { id: 1, name: "Ken", young: false }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: false, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    for line in ["/gamemode survival", "/tp 1 2 3", "/time set noon", "/give Ada Planks", "/weather rain", "/gamemode spectator"] {
        assert_eq!(ask(line).unwrap_err(), "Cheats are off in this world.", "{line}");
    }
    // what isn't a cheat still works
    match ask("/help").unwrap().as_slice() {
        [crate::commands::Answer::Own { who: 1, what: Do::Lines(l) }] => assert!(l.len() > 8, "/help lists what there is: {}", l.len()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_server_can_turn_off_cheats_and_keep_what_players_carry() {
    let cfg: crate::hosting::ServerConfig = toml::from_str("cheats = false\nkeep_inventory = true\n").unwrap();
    assert!(!cfg.cheats && cfg.world_rules().keep_inventory);
    let usual = crate::hosting::ServerConfig::default();
    assert!(usual.cheats && !usual.world_rules().keep_inventory, "ops have their commands unless the server says");
    // the example file says both
    let example: crate::hosting::ServerConfig = toml::from_str(crate::hosting::ServerConfig::example()).unwrap();
    assert!(example.cheats && !example.keep_inventory);
    // and a net without cheats has no ops
    let mut net = crate::net::Net::default();
    assert!(net.op() && net.op_of(net.my_id));
    net.cheats = false;
    assert!(!net.op() && !net.op_of(net.my_id) && net.cheats_here() == false);
}

#[test]
fn a_world_shared_on_the_market_brings_its_blocks_and_creations() {
    use crate::creations::{Mark, Origin};
    use crate::worlds;
    home();
    let mut lib = Library::load();
    let mut c = creation("return {}");
    c.id = "hopper-share".into();
    c.manifest.name = "Hopper".into();
    c.origin = Origin::Mine;
    lib.list.insert(c.id.clone(), c.clone());
    lib.running.push(c.id.clone());
    // a world with something built, a creation's note and the creation running
    let kept = worlds::make(Some(4242)).unwrap();
    let mut voxels = crate::world::generate(4242);
    let spot = IVec3::new(150, 80, 150);
    let planks = crate::blocks::by_name("Planks").unwrap();
    voxels.set(spot, planks);
    let scripts = Scripts::default();
    scripts.shared.lock().unwrap().store.set("hopper", "note", Some(serde_json::json!("hi"))).unwrap();
    let mut me = crate::player::Me::default();
    me.pos = Vec3::new(151.5, 81.0, 149.5);
    worlds::save(&kept.id, &voxels, &lib, &scripts, &me).unwrap();
    worlds::set_mode(&kept.id, Some(false)).unwrap();
    // its creations go on the market first
    let e = worlds::package(&kept.id, &lib, false, "Ada").unwrap_err();
    assert!(e.contains("Share Hopper on the market first"), "{e}");
    lib.marks.insert(c.id.clone(), Mark { code: "HOPR2345".into(), version: 3, everyone: true });
    let p = worlds::package(&kept.id, &lib, true, "Ada").unwrap();
    assert_eq!(p.manifest.kind, "game");
    assert!(p.files.contains_key("world/0.txt") && p.files.contains_key("store.json"), "{:?}", p.files.keys());
    assert!(p.files.values().all(|f| f.len() <= 128 * 1024), "every file fits the market's limit");
    let plan: worlds::Plan = toml::from_str(&p.files["world.toml"]).unwrap();
    assert_eq!((plan.seed, plan.mode.as_str(), plan.game), (4242, "creative", true));
    assert_eq!(plan.creations, vec![worlds::Want { code: "HOPR2345".into(), version: Some(3), name: "Hopper".into() }]);
    // it loads as a creation would, then becomes a world of its own
    let p = Creation::from_payload(p, Origin::Code("WRLD2345".into())).map(|c| c.payload()).unwrap();
    // a server runs it too: the world's setup into the server's settings, its own word first
    let mut cfg = crate::hosting::ServerConfig::default();
    let applied = worlds::apply_to_server(&mut cfg, &p).unwrap();
    assert!(cfg.seed == 4242 && cfg.mode == crate::hosting::Mode::Creative, "the world's seed and mode");
    assert!(applied.blocks.is_some() && applied.store.is_some() && applied.wants.len() == 1);
    let mut own = crate::hosting::ServerConfig { seed: 7, ..Default::default() };
    worlds::apply_to_server(&mut own, &p).unwrap();
    assert_eq!(own.seed, 7, "a server that sets its own seed keeps it");
    let mut seasonal = p.clone();
    let plan = worlds::Plan { seed: 9, season: vec!["winter".into()], weather: vec!["snow".into(), "fog".into()], base: "none".into(), ..Default::default() };
    seasonal.files.insert("world.toml".into(), toml::to_string(&plan).unwrap());
    let mut xmas = crate::hosting::ServerConfig::default();
    worlds::apply_to_server(&mut xmas, &seasonal).unwrap();
    assert_eq!((xmas.season.as_slice(), xmas.weather.as_slice(), xmas.base.as_str()), (&["winter".to_string()][..], &["snow".to_string(), "fog".to_string()][..], "none"));
    assert_eq!(xmas.base_allowed().map(|a| a.len()), Some(crate::creations::ENGINE_BASE.len()));
    // what the console publishes for an official world (a seed, no blocks) loads the same way
    let mut official = p.clone();
    official.files.retain(|k, _| k == "potluck.toml");
    official.files.insert("world.toml".into(), "seed = 1225\ndanger = \"peaceful\"\nmode = \"survival\"\nseason = \"winter\"\nweather = \"snow\"\nbase = \"none\"\ncreations = [{ code = \"ABCD2345\", version = 3 }]\n\n[rules]\nfire_spreads = true\nmob_griefing = false\npvp = false\nkeep_inventory = false\n".into());
    official.manifest.kind = "world".into();
    let mut xcfg = crate::hosting::ServerConfig::default();
    let got = worlds::apply_to_server(&mut xcfg, &official).unwrap();
    assert!(xcfg.seed == 1225 && xcfg.season == ["winter"] && !xcfg.mob_griefing && xcfg.danger == crate::script::Danger::Peaceful);
    assert!(got.blocks.is_none() && got.wants.len() == 1 && got.wants[0].version == Some(3));
    plan_is_refused_when_wrong(&p);
    let got = worlds::unpack(&p, "WRLD2345").unwrap();
    assert!(got.game && got.mode == Some(false) && got.from.as_deref() == Some("WRLD2345"));
    assert_ne!(got.id, kept.id);
    assert_eq!(worlds::pending(&got.id).len(), 1, "Hopper still to fetch");
    let loaded = worlds::load(&got.id).unwrap();
    assert_eq!(loaded.voxels.as_ref().unwrap().at(spot), planks, "what was built came along");
    assert_eq!(loaded.store.get("hopper", "note").cloned(), Some(serde_json::json!("hi")));
    assert!(loaded.stood.as_ref().unwrap().pos[0] > 151.0, "players start where its maker stood");
    // fetched, it runs whenever the world is played
    let mut fetched = c.payload();
    fetched.code = Some("HOPR2345".into());
    worlds::fetched(&got.id, &fetched).unwrap();
    assert!(worlds::pending(&got.id).is_empty());
    // a game plays fresh: playing it doesn't change its blocks
    let mut changed = loaded.voxels.unwrap();
    changed.set(spot, crate::blocks::AIR);
    worlds::save(&got.id, &changed, &lib, &scripts, &me).unwrap();
    assert_eq!(worlds::load(&got.id).unwrap().voxels.unwrap().at(spot), planks, "a game starts fresh every time");
    // a story is the same package with a seed: survival, no cheats, and not for an older generator
    let mut story = p.clone();
    story.manifest.kind = "story".into();
    story.files.retain(|k, _| k == "potluck.toml");
    story.files.insert("world.toml".into(), toml::to_string(&worlds::Plan { seed: 31, mode: "creative".into(), generator: crate::world::GEN, ..Default::default() }).unwrap());
    assert!(story.manifest.is_world());
    let told = worlds::unpack(&story, "STRY2345").unwrap();
    assert!(told.story && !told.cheats && told.mode == Some(true) && told.seed == 31, "a story keeps survival and has no cheats");
    story.files.insert("world.toml".into(), toml::to_string(&worlds::Plan { seed: 31, generator: crate::world::GEN + 1, ..Default::default() }).unwrap());
    assert!(worlds::unpack(&story, "STRY2345").unwrap_err().contains("newer Potluck"));
    // its settings file can't turn cheats back on, and it can start over
    let mut again = worlds::flip_setting(&told.id, "cheats").unwrap();
    assert!(!again.cheats, "no cheats in a story");
    again = worlds::reread(&told.id).unwrap();
    assert!(!again.cheats && again.mode == Some(true));
    worlds::start_over(&told.id).unwrap();
    assert!(worlds::start_over(&kept.id).unwrap_err().contains("only a story"));
    for id in [kept.id, got.id, told.id] {
        worlds::forget(&id).unwrap();
    }
}

/// A world with a setting the server's own check refuses doesn't load.
fn plan_is_refused_when_wrong(p: &crate::creations::Payload) {
    let mut bad = p.clone();
    bad.files.insert("world.toml".into(), toml::to_string(&crate::worlds::Plan { season: vec!["monsoon".into()], ..Default::default() }).unwrap());
    let mut cfg = crate::hosting::ServerConfig::default();
    assert!(crate::worlds::apply_to_server(&mut cfg, &bad).is_err());
    let mut other = p.clone();
    other.manifest.kind = "creation".into();
    assert!(crate::worlds::apply_to_server(&mut cfg, &other).is_err(), "only a world loads as one");
}

#[test]
fn time_the_machine_gives_to_others_isnt_held_against_a_creation() {
    use crate::script::Slice;
    let ms = Duration::from_millis;
    // off the core past its slice, as when a busy machine runs something else
    let slice = Slice::new(ms(5));
    std::thread::sleep(ms(15));
    if cfg!(unix) {
        assert!(!slice.over(), "waiting isn't running");
    }
    // on it, the slice runs out
    let t = Instant::now();
    while !slice.over() {
        assert!(t.elapsed() < Duration::from_secs(5), "running uses it up");
    }
    // and however busy the machine, the wall has the last word
    let slice = Slice::new(ms(5));
    std::thread::sleep(ms(45));
    assert!(slice.over(), "eight slices of waiting is too long");
}

#[test]
fn a_creation_cannot_reach_outside_the_sandbox() {
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = format!(
        "{BOX}\nfunction Thing:spawned()\n  local ok = pcall(function() return io.open('/etc/passwd') end)\n  local ex = os.execute ~= nil or os.exit ~= nil or loadstring ~= nil or getfenv ~= nil or setfenv ~= nil\n  self:say((ok and 'io' or '') .. (ex and 'ex' or '') .. 'sealed')\nend"
    );
    scripts.start(&creation(&code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    let said: Vec<String> = herd.bodies.values().filter_map(|b| b.says.as_ref().map(|s| s.0.clone())).collect();
    let vm = &scripts.vms["test"];
    assert_eq!(said, vec!["sealed".to_string()], "no files, no programs, no loading code ({:?}, {:?})", vm.error, vm.log);
}

#[test]
fn addresses_players_type_become_websocket_urls() {
    assert_eq!(transport::url_for("192.168.1.20", 47126), "ws://192.168.1.20:47126");
    assert_eq!(transport::url_for("192.168.1.20:5000", 47126), "ws://192.168.1.20:5000");
    assert_eq!(transport::url_for("https://potluck.example.org/", 47126), "wss://potluck.example.org");
    assert_eq!(transport::url_for("http://box.lan:47126", 47126), "ws://box.lan:47126");
    assert_eq!(transport::url_for(" wss://p.example.org:8443 ", 47126), "wss://p.example.org:8443");
}

#[test]
fn a_name_works_with_or_without_https() {
    let w = |a: &str| transport::urls_for(a, 47126);
    // on the internet: secure first, then plain on the game's port
    assert_eq!(w("world.potluck.linuxgroove.com"), vec!["wss://world.potluck.linuxgroove.com", "ws://world.potluck.linuxgroove.com:47126"]);
    assert_eq!(w("  World.Example.org/ "), vec!["wss://World.Example.org", "ws://World.Example.org:47126"]);
    assert_eq!(w("https://world.example.org/"), vec!["wss://world.example.org"]);
    assert_eq!(w("HTTPS://world.example.org"), vec!["wss://world.example.org"]);
    // the home network and plain addresses stay plain
    assert_eq!(w("192.168.1.20"), vec!["ws://192.168.1.20:47126"]);
    assert_eq!(w("localhost"), vec!["ws://localhost:47126"]);
    assert_eq!(w("box.local"), vec!["ws://box.local:47126"]);
    assert_eq!(w("[::1]"), vec!["ws://[::1]:47126"]);
    // a typed port is tried as typed first; 443 means secure
    assert_eq!(w("play.example.org:5000"), vec!["ws://play.example.org:5000", "wss://play.example.org:5000"]);
    assert_eq!(w("play.example.org:443"), vec!["wss://play.example.org:443", "ws://play.example.org:443"]);
    // a pass written for one way works for the other
    assert!(crate::hosting::same_address("world.example.org", "https://world.example.org/"));
    assert!(crate::hosting::same_address("wss://world.example.org:443", "World.Example.org"));
    assert!(crate::hosting::same_address("box.lan", "ws://box.lan:47126"));
    assert!(!crate::hosting::same_address("box.lan:5000", "box.lan"));
}

#[test]
fn a_pasted_address_reaches_a_world_with_no_scheme() {
    // nothing listens: every way is tried, and the error names the host
    let port = free_port();
    let (tx, _rx) = std::sync::mpsc::channel();
    assert!(transport::connect(&format!("  localhost:{port}/ "), port, tx).unwrap_err().starts_with("Couldn't reach localhost:"));
}

#[test]
fn pasting_goes_into_fields_and_the_keyboard_on_the_screen() {
    use crate::clipboard;
    assert_eq!(clipboard::tidy(" world.example.org\r\n"), "world.example.org");
    assert_eq!(clipboard::tidy("a\tb\nc"), "a b c");
    clipboard::test::FAKE.with(|f| *f.borrow_mut() = Some("K7F-Q2M\n".into()));
    assert_eq!(clipboard::paste(), "K7F-Q2M");
    let mut k = crate::keyboard::Keys::new("worldcode", "A world code", "", 12);
    k.row = 4;
    k.col = 2; // Paste
    assert!(!k.press());
    assert_eq!(k.text, "K7F-Q2M");
    // a paste that wouldn't fit leaves the field as it was
    // an address can be typed with a pad: everything it needs is on the keys
    let typed: String = (0..4).flat_map(|row| (0..10).map(move |col| (row, col))).map(|(row, col)| {
        let mut k = crate::keyboard::Keys::new("address", "", "", 9);
        (k.row, k.col) = (row, col);
        k.press();
        k.text
    }).collect();
    assert!("wss://host-1.example.org:47126/w/2".chars().all(|c| typed.contains(c)), "{typed}");
    let mut sign = crate::keyboard::Keys::new("say", "", "", 9);
    (sign.row, sign.col, sign.capitals) = (0, 0, true);
    sign.press();
    assert_eq!(sign.text, "!");
    let mut full = crate::keyboard::Keys::new("worldcode", "", "ABCDEFGHIJK", 12);
    (full.row, full.col) = (4, 2);
    full.press();
    assert_eq!(full.text, "ABCDEFGHIJK");
    clipboard::test::FAKE.with(|f| *f.borrow_mut() = None);
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn wait<T>(rx: &Receiver<T>, what: &str) -> T {
    rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

fn status() -> Arc<Mutex<String>> {
    Arc::new(Mutex::new(r#"{"name":"Test <world>","players":["Ken"],"creations":["Mossback"],"version":"0.1"}"#.into()))
}

/// A server and a game pass messages both ways.
fn talk(server: &Receiver<Wire>, client: &Receiver<Wire>, to_server: &std::sync::mpsc::Sender<Vec<u8>>) {
    let Wire::Joined(id, to_client) = wait(server, "the join") else { panic!("expected a join first") };
    to_server.send(b"hello from the game".to_vec()).unwrap();
    match wait(server, "the game's message") {
        Wire::Data(from, b) => {
            assert_eq!(from, id);
            assert_eq!(b, b"hello from the game");
        }
        _ => panic!("expected data"),
    }
    to_client.send(vec![7; 300_000]).unwrap();
    match wait(client, "the world's message") {
        Wire::Data(_, b) => assert_eq!(b.len(), 300_000, "a whole world's worth arrives in one piece"),
        _ => panic!("expected data"),
    }
}

/// A game that leaves (or a host that lets someone go) closes its side even
/// when the other end never says another word, so no connection is left behind.
#[test]
fn leaving_closes_a_quiet_connection() {
    let port = free_port();
    let (stx, srx) = channel();
    transport::listen(port, None, stx, status(), Arc::new(Mutex::new(0))).unwrap();
    let (ctx, crx) = channel();
    let to_server = transport::connect(&format!("127.0.0.1:{port}"), port, ctx).unwrap();
    to_server.send(b"\x00last words".to_vec()).unwrap();
    drop((to_server, crx));
    let Wire::Joined(_, to_client) = wait(&srx, "a joiner") else { panic!("expected a joiner") };
    assert!(matches!(wait(&srx, "what was still to go"), Wire::Data(_, b) if b == b"\x00last words"));
    assert!(matches!(wait(&srx, "the end"), Wire::Gone(_)));
    drop(to_client);
}

/// Servers that send a player on to each other for ever (a world's address
/// that leads back to the Lobby) are given up on.
#[test]
fn a_player_sent_round_in_circles_comes_back() {
    sent_round_in_circles(false);
}

/// A server showing a leader the way isn't a portal they walked into: they
/// follow it like anyone, and the party isn't taken on a second trip.
#[test]
fn a_party_leader_follows_the_way_to_their_seat() {
    sent_round_in_circles(true);
    assert!(crate::net::bound_for("a-k7m2qx4p-1", "a-k7m2qx4p-1-2") && crate::net::bound_for("bedwars", "bedwars"));
    assert!(!crate::net::bound_for("", "bedwars-1") && !crate::net::bound_for("lobby", "bedwars-1") && !crate::net::bound_for("bed", "bed-room"));
}

fn sent_round_in_circles(leads: bool) {
    use crate::net::{self, Msg, Net, Role};
    home();
    let port = free_port();
    let (stx, srx) = channel();
    transport::listen(port, None, stx, status(), Arc::new(Mutex::new(0))).unwrap();
    let address = format!("ws://127.0.0.1:{port}");
    let round = address.clone();
    std::thread::spawn(move || {
        let mut outs = std::collections::HashMap::new();
        for w in srx {
            match w {
                Wire::Joined(id, out) => drop(outs.insert(id, out)),
                Wire::Data(id, _) => drop(outs[&id].send(net::frame_msg(&Msg::Go { address: round.clone(), note: "Off to Bed Wars...".into(), world: "bedwars".into(), ticket: None }))),
                _ => {}
            }
        }
    });
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.init_resource::<crate::player::Me>().init_resource::<crate::mesh::ChunkEntities>().init_resource::<crate::waypoints::Travel>().insert_resource(crate::KnobEdits::default()).add_systems(Update, net::client_net);
    app.insert_resource(crate::settings::Settings { name: "Ada".into(), market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), ..Default::default() });
    app.world_mut().resource_mut::<Net>().join(&address, "Ada", None, false).unwrap();
    app.world_mut().resource_mut::<Net>().leads = leads;
    let (t, mut joins) = (Instant::now(), 1);
    while matches!(app.world().resource::<Net>().role, Role::Client(_)) {
        app.update();
        for a in std::mem::take(&mut app.world_mut().resource_mut::<crate::ui::Acts>().0) {
            if let crate::ui::Act::JoinAddress(to) = a {
                joins += 1;
                app.world_mut().resource_mut::<Net>().join(&to, "Ada", None, false).unwrap();
            }
        }
        assert!(t.elapsed() < Duration::from_secs(20) && joins < 20, "still going round after {joins}");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(joins, 1 + net::SENT_ON_MOST as usize);
    assert!(app.world().resource::<crate::ui::Focus>().status.contains("round in circles"));
}

#[test]
fn games_join_a_server_and_browsers_see_its_status() {
    let port = free_port();
    let (stx, srx) = channel();
    transport::listen(port, None, stx, status(), Arc::new(Mutex::new(0))).unwrap();
    let (ctx, crx) = channel();
    let to_server = transport::connect(&format!("127.0.0.1:{port}"), port, ctx).unwrap();
    talk(&srx, &crx, &to_server);

    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut page = String::new();
    s.read_to_string(&mut page).unwrap();
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("Test &lt;world&gt;") && page.contains("1 playing"), "{page}");
    // anyone can open it, so it never says who
    assert!(!page.contains("Ken"), "{page}");
    assert_eq!(transport::players_in(&serde_json::json!({ "players": 3 })), 3);
    assert_eq!(transport::players_in(&serde_json::json!({ "players": ["Ken"] })), 1, "an older world lists them");
    assert_eq!(transport::players_in(&serde_json::json!({})), 0);
}

#[test]
fn games_join_over_tls_and_browsers_see_the_https_page() {
    let dir = std::env::temp_dir().join(format!("potluck-tls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let (cert_pem, key_pem) = (dir.join("fullchain.pem"), dir.join("privkey.pem"));
    std::fs::write(&cert_pem, cert.cert.pem()).unwrap();
    std::fs::write(&key_pem, cert.signing_key.serialize_pem()).unwrap();
    let cfg = transport::tls_config(&transport::TlsFiles { cert: &cert_pem, key: &key_pem }).unwrap();

    let port = free_port();
    let (stx, srx) = channel();
    transport::listen(port, Some(cfg), stx, status(), Arc::new(Mutex::new(0))).unwrap();

    // a client that trusts the test certificate
    let mut roots = rustls::RootCertStore::empty();
    roots.add(cert.cert.der().clone()).unwrap();
    let client = Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );

    // wss://
    let tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let url = format!("wss://localhost:{port}");
    let (mut ws, _) = tungstenite::client_tls_with_config(url.as_str(), tcp, None, Some(tungstenite::Connector::Rustls(client.clone()))).unwrap();
    let Wire::Joined(_, to_client) = wait(&srx, "the join over TLS") else { panic!("expected a join") };
    ws.send(tungstenite::Message::Binary(b"secret".to_vec().into())).unwrap();
    match wait(&srx, "the message over TLS") {
        Wire::Data(_, b) => assert_eq!(b, b"secret"),
        _ => panic!("expected data"),
    }
    to_client.send(b"welcome".to_vec()).unwrap();
    match ws.read().unwrap() {
        tungstenite::Message::Binary(b) => assert_eq!(&b[..], b"welcome"),
        m => panic!("expected binary, got {m:?}"),
    }

    // https://
    let tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let conn = rustls::ClientConnection::new(client, "localhost".try_into().unwrap()).unwrap();
    let mut tls = rustls::StreamOwned::new(conn, tcp);
    tls.write_all(b"GET /status.json HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let mut reply = Vec::new();
    let _ = tls.read_to_end(&mut reply);
    let reply = String::from_utf8_lossy(&reply);
    assert!(reply.starts_with("HTTP/1.1 200") && reply.contains("application/json") && reply.contains("\"Mossback\""), "{reply}");
}

#[test]
fn a_friend_joins_a_hosted_world_and_gets_it_with_its_creations() {
    use crate::net::{self, Event, Msg};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken's world".into(), ..Default::default() });
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();

    let (tx, rx) = channel();
    let to_host = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
    to_host.send(net::frame_msg(&Msg::Hello { name: "Drew".into(), protocol: net::PROTOCOL, pass: None, young: false, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();

    let (mut welcome, mut world, mut mossback, mut herd) = (None, None, false, std::collections::HashSet::new());
    let mut speeds = std::collections::HashMap::new();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && !(welcome.is_some() && world.is_some() && mossback && herd.len() == 3 && herd.iter().all(|id| speeds.contains_key(id))) {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
        for w in rx.try_iter() {
            match net::decode(w) {
                Some(Event::Msg(_, Msg::Welcome { id, seed, host, .. })) => welcome = Some((id, seed, host)),
                Some(Event::World(_, bytes)) => world = Voxels::decode(crate::SEED, &bytes),
                Some(Event::Msg(_, Msg::Creation(p))) => mossback |= p.manifest.name == "Mossback",
                Some(Event::Msg(_, Msg::Bodies { list, .. })) => herd.extend(list.iter().filter(|b| b.creation == "mossback").map(|b| b.id)),
                Some(Event::Msg(_, Msg::Looks(list))) => speeds.extend(list.iter().map(|l| (l.id, l.speed))),
                _ => {}
            }
        }
    }
    let (_, seed, host) = welcome.expect("the host says welcome");
    assert_eq!((seed, host.as_str()), (crate::SEED, "Ken's world"));
    let world = world.expect("the whole world arrives");
    assert!(world.encode() == app.world().resource::<Voxels>().encode(), "block for block the host's world");
    assert!(mossback, "the creations running in the world come with it");
    assert_eq!(herd.len(), 3, "and so do its creatures: the three mossbacks");
    // with how fast they go, so a friend's game animates them
    assert!(herd.iter().all(|id| speeds.get(id).is_some_and(|s| *s > 0.0)), "{speeds:?}");

    // a held day is said again and again: a friend's clock runs on by itself
    app.insert_resource(crate::render::Clock { time: 0.5, running: false, here: None });
    let (mut said, t) = (None, Instant::now());
    while t.elapsed() < Duration::from_secs(10) && said.is_none() {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
        said = rx.try_iter().find_map(|w| match net::decode(w) {
            Some(Event::Msg(_, Msg::Time(t))) => Some(t),
            _ => None,
        });
    }
    assert_eq!(said, Some(0.5));
}

#[test]
fn a_friend_with_the_same_base_creations_gets_only_their_knobs() {
    use crate::net::{self, Event, Msg};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken's world".into(), ..Default::default() });
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();
    let (tx, rx) = channel();
    let to_host = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
    let base = crate::creations::base_print().to_string();
    assert_eq!(base.len(), 64, "a SHA-256 in hex");
    to_host.send(net::frame_msg(&Msg::Hello { name: "Drew".into(), protocol: net::PROTOCOL, pass: None, young: false, skin: None, ai: None, world: String::new(), ticket: None, base })).unwrap();
    let (mut as_knobs, mut as_files) = (false, false);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && !as_knobs {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
        for w in rx.try_iter() {
            match net::decode(w) {
                Some(Event::Msg(_, Msg::Base { id, .. })) => as_knobs |= id == "mossback",
                Some(Event::Msg(_, Msg::Creation(p))) => as_files |= p.id == "mossback",
                _ => {}
            }
        }
    }
    assert!(as_knobs && !as_files, "the mossbacks come as their knobs, not their files");
    assert!(crate::creations::base_creation("mossback").is_some_and(|c| c.files.contains_key("main.luau")), "and the guest has them already");
}

/// With POTLUCK_DUMP_TEX=<dir>, writes every drawn texture there to look at.
#[test]
fn dump_textures_when_asked() {
    if let Some(dir) = std::env::var_os("POTLUCK_DUMP_TEX") {
        crate::textures::dump(std::path::Path::new(&dir)).unwrap();
    }
}

#[test]
fn every_baked_block_texture_is_read() {
    let (maps, size) = crate::textures::baked();
    assert_eq!(maps.len(), crate::textures::BAKED.len(), "some baked block textures couldn't be read");
    assert!(size.is_power_of_two() && size >= crate::textures::TILE);
}

#[test]
fn grass_grows_tufts_that_sway_and_hangs_over_edges() {
    use crate::mesh::Detail;
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let w = world();
    let (x, z) = (world::START.x as i32, world::START.z as i32);
    let c = IVec3::new(x, w.top(x, z), z) / world::CHUNK;
    let thick = crate::mesh::mesh_chunk(&w, &atlas, c, crate::mesh::Cover::default(), Detail::Near);
    // (tall grass is a block of its own, and sways on every tier)
    let mut mown = w;
    let o = c * world::CHUNK;
    for i in 0..world::CHUNK.pow(3) {
        let p = o + IVec3::new(i % world::CHUNK, i / world::CHUNK % world::CHUNK, i / world::CHUNK / world::CHUNK);
        if mown.get(p.x, p.y, p.z) == crate::blocks::TALLGRASS {
            mown.set(p, crate::blocks::AIR);
        }
    }
    let bare = crate::mesh::mesh_chunk(&mown, &atlas, c, crate::mesh::Cover { density: 0.0, shadows: false, ..default() }, Detail::Near);
    assert!(thick.varies);
    let cover = thick.layers.into_iter().nth(crate::mesh::COVER).unwrap();
    let lips = bare.layers.into_iter().nth(crate::mesh::COVER).unwrap();
    assert!(!lips.is_empty(), "grass hangs over the edges of terraces even with no tufts");
    assert!(cover.sways(), "tufts sway in the wind");
    assert!(!lips.sways(), "grass lips don't");
}

#[test]
fn the_film_camera_can_clear_leaves_from_a_chunk() {
    use crate::mesh::{Cover, Detail, Thin};
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let mut w = world();
    let (x, z) = (world::START.x as i32, world::START.z as i32);
    let base = IVec3::new(x, w.top(x, z) + 4, z);
    let o = (base / world::CHUNK) * world::CHUNK + IVec3::new(8, 8, 8);
    for d in 0..5 {
        w.set(o + IVec3::new(d, 0, 0), crate::blocks::LEAVES);
    }
    let c = o / world::CHUNK;
    let whole = crate::mesh::mesh_chunk(&w, &atlas, c, Cover::default(), Detail::Near);
    let around = Thin { camera: (o + IVec3::new(2, 0, 0)).as_vec3(), player: (o + IVec3::new(2, 0, 8)).as_vec3(), wide: 8.0, narrow: 8.0 };
    let cleared = crate::mesh::mesh_chunk(&w, &atlas, c, Cover { thin: Some(around), ..default() }, Detail::Near);
    let total = |m: &crate::mesh::ChunkMesh| m.layers.iter().map(|l| l.corners()).sum::<usize>();
    assert!(total(&whole) > 0 && total(&cleared) < total(&whole), "leaves are in the chunk's mesh, and gone with the clearing: {} then {}", total(&whole), total(&cleared));
}

#[test]
fn slots_show_blocks_as_little_cubes_and_leave_the_rest_flat() {
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let thing = |name: &str| crate::items::by_name(name).unwrap_or_else(|| panic!("no {name}"));
    let size = crate::cube_icon::SIZE as u32;
    for name in ["Grass", "Planks", "Oak log", "Glass"] {
        let h = atlas.thing_icon(thing(name)).unwrap_or_else(|| panic!("an icon for {name}"));
        assert!(atlas.cubes.values().any(|c| *c == h), "{name} is a cube");
        assert_eq!(images.get(&h).unwrap().width(), size);
    }
    // stairs and slabs get their own shapes, not the full block's picture
    for name in ["Oak stairs", "Oak slab"] {
        if let Some(t) = crate::items::by_name(name) {
            assert!(atlas.cubes.contains_key(crate::blocks::block(crate::items::block(t).unwrap()).name), "{name} has a cube");
        }
    }
    assert!(atlas.thing_icon(thing("Oak stairs")) != atlas.thing_icon(thing("Planks")), "stairs don't look like planks");
    // plants and tools stay flat tiles
    for name in ["Tall grass", "Wooden pickaxe"] {
        if let Some(t) = crate::items::by_name(name) {
            let h = atlas.thing_icon(t).unwrap();
            assert!(!atlas.cubes.values().any(|c| *c == h), "{name} stays flat");
        }
    }
    // every game block that draws as a cube has a cube made, and it isn't empty
    let mut cubes = 0;
    for id in crate::blocks::game_ids() {
        if let Some(h) = atlas.cubes.get(crate::blocks::block(id).name) {
            cubes += 1;
            let px = images.get(h).unwrap().data.as_ref().unwrap();
            assert!(px.chunks(4).any(|p| p[3] > 0), "{} has pixels", crate::blocks::block(id).name);
        }
    }
    assert!(cubes > 100, "{cubes} cubes");
    // POTLUCK_DUMP_ICONS=<dir> writes each cube as raw RGBA (96 x 96) to look at
    if let Ok(dir) = std::env::var("POTLUCK_DUMP_ICONS") {
        std::fs::create_dir_all(&dir).unwrap();
        for (name, h) in &atlas.cubes {
            let file = name.to_lowercase().replace(' ', "_");
            std::fs::write(format!("{dir}/{file}.rgba"), images.get(h).unwrap().data.as_ref().unwrap()).unwrap();
        }
    }
}

#[test]
fn far_chunks_keep_fewer_tufts_and_keep_still() {
    use crate::mesh::Detail;
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let w = world();
    let (x, z) = (world::START.x as i32, world::START.z as i32);
    let c = IVec3::new(x, w.top(x, z), z) / world::CHUNK;
    let quads = |d: Detail| {
        let m = crate::mesh::mesh_chunk(&w, &atlas, c, crate::mesh::Cover::default(), d);
        let mut l = m.layers.into_iter();
        let opaque = l.next().unwrap().into_mesh(false).count_vertices();
        let cover = l.nth(crate::mesh::COVER - 1).unwrap();
        let sways = cover.sways();
        (opaque, cover.into_mesh(false).count_vertices(), sways)
    };
    let (near, mid, far, distant) = (quads(Detail::Near), quads(Detail::Mid), quads(Detail::Far), quads(Detail::Distant));
    assert!(near.0 == distant.0, "the blocks themselves are the same at every distance");
    assert!(near.1 > mid.1 && mid.1 > far.1 && far.1 > distant.1, "{near:?} {mid:?} {far:?} {distant:?}");
    assert!(near.2 && !mid.2 && !far.2, "only near chunks sway");
    // a chunk at a boundary keeps its level until it's well past it
    let mid_of = |c: IVec3| (c * world::CHUNK).as_vec3() + Vec3::splat(world::CHUNK as f32 / 2.0);
    let at = mid_of(IVec3::new(2, 1, 2));
    let edge = at + Vec3::new(52.0, 0.0, 0.0);
    assert_eq!(Detail::of(IVec3::new(2, 1, 2), edge, Some(Detail::Near)), Detail::Near);
    assert_eq!(Detail::of(IVec3::new(2, 1, 2), edge, Some(Detail::Mid)), Detail::Mid);
    assert_eq!(Detail::of(IVec3::new(2, 1, 2), at, None), Detail::Near);
    assert_eq!(Detail::of(IVec3::new(2, 1, 2), at + Vec3::new(300.0, 0.0, 0.0), Some(Detail::Near)), Detail::Distant);
}

#[test]
fn every_block_has_its_textures() {
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    for b in crate::blocks::BLOCKS.iter().skip(1) {
        for name in b.faces.iter().chain(b.model.iter().flat_map(|c| c.tex.iter())).filter(|n| !n.is_empty()) {
            assert!(atlas.has(name), "{} has no {name} texture", b.name);
        }
    }
}

#[test]
fn models_are_boxes_that_join_their_neighbours() {
    use crate::blocks::*;
    use crate::mesh::{Detail, COVER};
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let quads = |w: &Voxels, layer: usize| {
        let m = crate::mesh::mesh_chunk(w, &atlas, IVec3::ZERO, crate::mesh::Cover::default(), Detail::Near);
        m.layers.into_iter().nth(layer).unwrap().into_mesh(false).count_vertices() / 4
    };
    // two columns share a shaft: no capital and base where they meet, only
    // at the foot and the top
    let mut w = Voxels::empty(1);
    w.set(IVec3::new(4, 4, 4), COLUMN);
    w.set(IVec3::new(4, 5, 4), COLUMN);
    let m = crate::mesh::mesh_chunk(&w, &atlas, IVec3::ZERO, crate::mesh::Cover::default(), Detail::Near);
    let mesh = m.layers.into_iter().next().unwrap().into_mesh(false);
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
    let wide: Vec<f32> = pos.iter().filter(|p| (p[0] - (4.0 + 1.0 / 16.0)).abs() < 1e-4).map(|p| p[1]).collect();
    assert!(!wide.is_empty() && wide.iter().all(|y| *y <= 4.0 + 3.0 / 16.0 + 1e-4 || *y >= 5.0 + 13.0 / 16.0 - 1e-4), "{wide:?}");
    // a candle's wax is solid, its flame glows on its own
    let mut w = Voxels::empty(1);
    w.set(IVec3::new(4, 4, 4), CANDLE);
    assert_eq!(quads(&w, 4), 6, "the flame is one box");
    assert!(quads(&w, 0) > 0);
    assert_eq!(quads(&w, COVER), 0);
    assert!(!is_solid(CANDLE) && is_solid(TABLE) && !is_opaque(TABLE));
    // a fence reaches for the fence beside it and not elsewhere
    let mut w = Voxels::empty(1);
    w.set(IVec3::new(4, 4, 4), FENCE);
    let post = quads(&w, 0);
    w.set(IVec3::new(5, 4, 4), FENCE);
    assert_eq!(quads(&w, 0), post * 2 + 4 * 6, "two posts, a pair of rails each toward the other");
}

// ---------- the market, from the game ----------

#[test]
fn a_qr_code_has_its_quiet_edge_and_dark_squares() {
    let img = crate::ui::qr_image("http://192.168.1.20:47180/signin/abcdefghijklmnopqrstuvwxyz012345").expect("a QR code");
    let size = img.texture_descriptor.size.width as usize;
    assert_eq!(size, img.texture_descriptor.size.height as usize);
    let data = img.data.as_ref().unwrap();
    assert_eq!(&data[..4], &[255, 255, 255, 255], "white round the edge");
    let dark = data.chunks(4).filter(|p| p[0] < 128).count();
    assert!(dark > size * size / 5 && dark < size * size * 2 / 3, "{dark} dark pixels of {}", size * size);
}

#[test]
fn remixes_know_what_they_came_from() {
    home();
    let mut lib = Library::load();
    let id = lib.remix("mossback", "Tester").unwrap();
    let m = &lib.list[&id].manifest;
    assert_eq!(m.from, Some(crate::creations::FromRef { code: None, base: Some("mossback".into()), version: 0 }));
    let toml: Manifest = toml::from_str(&lib.list[&id].files["potluck.toml"]).unwrap();
    assert_eq!(toml.from, m.from, "and say so in their potluck.toml");
    let mut c = creation(BOX);
    c.id = "from-a-code".into();
    c.origin = Origin::Code("ABCD2345".into());
    lib.add(c);
    lib.marks.insert("from-a-code".into(), crate::creations::Mark { code: "ABCD2345".into(), version: 3, everyone: false });
    let id = lib.remix("from-a-code", "Tester").unwrap();
    assert_eq!(lib.list[&id].manifest.from, Some(crate::creations::FromRef { code: Some("ABCD2345".into()), base: None, version: 3 }));
}

/// A stand-in for the game server's device sign-in, enough for the market's
/// dev accounts: the session token for a device is `dev:DEVICE:DEVICE`.
fn fake_game_server() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while let Ok(n) = s.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                let head = String::from_utf8_lossy(&buf[..end]).to_lowercase();
                let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                if buf.len() < end + 4 + len {
                    continue;
                }
                let body: serde_json::Value = serde_json::from_slice(&buf[end + 4..end + 4 + len]).unwrap_or_default();
                let id = body["id"].as_str().unwrap_or("someone");
                let out = serde_json::json!({ "token": format!("dev:{id}:{id}") }).to_string();
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
                break;
            }
        }
    });
    addr
}

/// A market for the tests to talk to: the market's own program in its test
/// mode (`potluck-share test-market`, docs/market-api.md), with a
/// throwaway PostgreSQL, started from the program `POTLUCK_TEST_MARKET_BIN`
/// names. Without that variable the tests that need a market skip, as the
/// ones that need a Forgejo do, so this repository tests with no market
/// code at all.
struct TestMarket {
    child: std::process::Child,
    url: String,
}

impl Drop for TestMarket {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Options for a market the test starts.
#[derive(Default)]
struct MarketOpts {
    forgejo: Option<(String, String)>,
    relay: Option<(String, String)>,
}

/// Starts a market, or says why not and returns nothing.
fn start_market(forgejo: Option<(&str, &str)>, run: &str) -> Option<(String, TestMarket)> {
    start_market_with(run, MarketOpts { forgejo: forgejo.map(|(a, b)| (a.to_string(), b.to_string())), relay: None })
}

fn start_market_with(run: &str, opts: MarketOpts) -> Option<(String, TestMarket)> {
    use std::io::BufRead;
    let Ok(bin) = std::env::var("POTLUCK_TEST_MARKET_BIN") else {
        eprintln!("skipped: set POTLUCK_TEST_MARKET_BIN to the market's program (potluck-share) to run this against a market");
        return None;
    };
    let mut cmd = std::process::Command::new(bin);
    cmd.args(["test-market", "--run", run]);
    if let Some((url, token)) = &opts.forgejo {
        cmd.args(["--forgejo", url, "--forgejo-token", token]);
    }
    if let Some((url, token)) = &opts.relay {
        cmd.args(["--relay", url, "--relay-token", token]);
    }
    cmd.stdout(std::process::Stdio::piped());
    let mut child = cmd.spawn().expect("the market's program starts");
    let out = child.stdout.take().unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(url) = line.strip_prefix("READY ") {
                let _ = tx.send(url.to_string());
            }
        }
    });
    let url = rx.recv_timeout(Duration::from_secs(120)).expect("the market starts");
    Some((url.clone(), TestMarket { child, url }))
}

/// What a test asks of its market behind the game's back (the market's
/// `/test/...` calls).
impl TestMarket {
    fn call(&self, path: &str, body: serde_json::Value) -> serde_json::Value {
        let mut answer = ureq::post(format!("{}/test/{path}", self.url)).header("content-type", "application/json").send(body.to_string()).unwrap_or_else(|e| panic!("the market's test call {path}: {e}"));
        serde_json::from_str(&answer.body_mut().read_to_string().expect("an answer")).expect("a JSON answer")
    }
    /// An account for a device's id, made if it's new: its handle.
    fn ensure_account(&self, user_id: &str, name: &str) -> String {
        self.call("ensure_account", serde_json::json!({ "user_id": user_id, "name": name }))["handle"].as_str().unwrap().to_string()
    }
    fn add_server(&self, handle: &str, name: &str) -> String {
        self.call("add_server", serde_json::json!({ "handle": handle, "name": name }))["token"].as_str().unwrap().to_string()
    }
    /// Makes an account a Potluck developer's, or not; false from a market
    /// that doesn't know of them yet.
    fn developer(&self, handle: &str, on: bool) -> bool {
        ureq::post(format!("{}/test/developer", self.url)).header("content-type", "application/json").send(serde_json::json!({ "handle": handle, "on": on }).to_string()).is_ok()
    }
    /// The account with this handle, if there is one.
    fn account(&self, handle: &str) -> Option<serde_json::Value> {
        let a = self.call("account", serde_json::json!({ "handle": handle }));
        (!a.is_null()).then_some(a)
    }
    /// A new recovery code, typed the way it is shown.
    fn recovery_code(&self, handle: &str) -> String {
        self.call("recovery_code", serde_json::json!({ "handle": handle }))["pretty"].as_str().unwrap().to_string()
    }
    fn recovery_made(&self, handle: &str) -> Option<i64> {
        self.call("recovery_made", serde_json::json!({ "handle": handle }))["made"].as_i64()
    }
    fn devices(&self, handle: &str) -> Vec<serde_json::Value> {
        self.call("devices", serde_json::json!({ "handle": handle })).as_array().cloned().unwrap_or_default()
    }
    fn rename_device(&self, handle: &str, id: i64, name: &str) -> bool {
        self.call("rename_device", serde_json::json!({ "handle": handle, "id": id, "name": name }))["ok"].as_bool().unwrap_or(false)
    }
    fn unlink(&self, handle: &str, id: i64) -> bool {
        self.call("unlink", serde_json::json!({ "handle": handle, "id": id }))["ok"].as_bool().unwrap_or(false)
    }
    fn new_code(&self) -> String {
        self.call("new_code", serde_json::json!({}))["code"].as_str().unwrap().to_string()
    }
    fn jam_fixture(&self, owner: &str, codes: &[String]) {
        self.call("jam_fixture", serde_json::json!({ "owner": owner, "codes": codes }));
    }
    fn jam_entries(&self) -> i64 {
        self.call("jam_entries", serde_json::json!({}))["n"].as_i64().unwrap()
    }
}

fn done(jobs: &crate::share::ShareJobs, what: &str) -> crate::share::Done {
    let start = Instant::now();
    loop {
        if let Some(d) = jobs.poll().into_iter().next() {
            if let crate::share::Done::Failed(e) = &d {
                panic!("{what}: {e}");
            }
            return d;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{what} took too long");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The market's done test, played from the game: Ada remixes Mossback and
/// shares it to Everyone, Bo loads it by its code, remixes it and suggests
/// his change, and Ada merges it from the game into her folder. Needs a
/// Forgejo: set POTLUCK_TEST_FORGEJO and POTLUCK_TEST_FORGEJO_TOKEN.
#[test]
fn a_remix_of_a_remix_is_suggested_and_merged_from_the_game() {
    use crate::creations::Mark;
    use crate::share::{Done, ShareJobs, Who};
    let (Ok(fj), Ok(token)) = (std::env::var("POTLUCK_TEST_FORGEJO"), std::env::var("POTLUCK_TEST_FORGEJO_TOKEN")) else {
        eprintln!("skipped: set POTLUCK_TEST_FORGEJO and POTLUCK_TEST_FORGEJO_TOKEN (deploy/market/test.sh does)");
        return;
    };
    home();
    let run = crate::settings::random_hex(5);
    let Some((market, _market)) = start_market(Some((&fj, &token)), &run) else { return };
    let server = fake_game_server();
    let who = |name: &str| Who { server: server.clone(), market: market.clone(), device: format!("{}-{run}", name.to_lowercase()), name: format!("{name} {run}"), young: false };
    let (ada, bo) = (who("Ada"), who("Bo"));
    let (ada_jobs, bo_jobs) = (ShareJobs::default(), ShareJobs::default());
    let mut lib = Library::load();

    let a_id = lib.remix("mossback", &ada.name).unwrap();
    let mut a = lib.list[&a_id].clone();
    a.files.get_mut("main.luau").unwrap().push_str("\n-- Ada's: a little greener\n");
    lib.replace_files(&a_id, a.files.clone()).unwrap();
    ada_jobs.share(&ada, a.payload(), true, None, a.manifest.from.clone());
    let Done::Shared { code: a_code, version, everyone, message, .. } = done(&ada_jobs, "Ada shares") else { panic!("not a share") };
    assert_eq!((version, everyone), (1, true));
    assert!(message.contains("moderator"), "{message}");
    lib.mark(&a_id, Mark { code: a_code.clone(), version, everyone });
    // a world Ada or Bo joins hears whose it is
    for (jobs, who, made) in [(&ada_jobs, &ada, vec![crate::share::clean_code(&a_code)]), (&bo_jobs, &bo, vec![])] {
        jobs.pass(who, "wss://play.example.org");
        let Done::Pass { pass: Some(pass), .. } = done(jobs, "a pass") else { panic!("not a pass") };
        let said = crate::share::who_made(&market, &pass, vec![a_code.clone()]).recv_timeout(Duration::from_secs(20));
        assert_eq!(said, Ok(made), "{}", who.name);
    }

    bo_jobs.load(&bo, &a_code, None);
    let Done::Loaded { code, version, payload } = done(&bo_jobs, "Bo loads Ada's") else { panic!("not a load") };
    let c = Creation::from_payload(payload, Origin::Code(code.clone())).unwrap();
    assert!(c.files["main.luau"].contains("a little greener"));
    let loaded = lib.add(c);
    lib.marks.insert(loaded.clone(), Mark { code: code.clone(), version, everyone: false });
    let b_id = lib.remix(&loaded, &bo.name).unwrap();
    let mut b = lib.list[&b_id].clone();
    assert_eq!(b.manifest.from.as_ref().and_then(|f| f.code.clone()), Some(a_code.clone()), "Bo's remix knows it came from Ada's");
    b.files.get_mut("main.luau").unwrap().push_str("-- Bo's: they hum when you pat them\n");
    bo_jobs.suggest(&bo, b.payload(), false, None, b.manifest.from.clone(), "Humming".into());
    let Done::Suggested { .. } = done(&bo_jobs, "Bo suggests") else { panic!("not a suggestion") };

    ada_jobs.suggestions(&ada, &a_id, &a_code);
    let Done::Suggestions { list, .. } = done(&ada_jobs, "Ada's suggestions") else { panic!("not a list") };
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "Humming");
    ada_jobs.merge(&ada, &a_id, list[0].id);
    let Done::Merged { files, version, .. } = done(&ada_jobs, "Ada merges") else { panic!("not a merge") };
    assert_eq!(version, 2);
    lib.replace_files(&a_id, files).unwrap();
    let dir = lib.list[&a_id].dir.clone().unwrap();
    let main = std::fs::read_to_string(dir.join("main.luau")).unwrap();
    assert!(main.contains("they hum when you pat them") && main.contains("a little greener"), "both changes are in Ada's folder");
    let toml: Manifest = toml::from_str(&std::fs::read_to_string(dir.join("potluck.toml")).unwrap()).unwrap();
    assert_eq!(toml.by, ada.name, "and it's still Ada's");

    ada_jobs.link(&ada, "/me/profile", "Your profile");
    let Done::Link { url, .. } = done(&ada_jobs, "the profile link") else { panic!("not a link") };
    assert!(url.starts_with(&format!("{market}/signin/")), "{url}");
    assert!(crate::ui::qr_image(&url).is_some());
}

#[test]
fn rooms_under_a_roof_see_less_sky() {
    use crate::mesh::Detail;
    use bevy::mesh::VertexAttributeValues;
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let w = world();
    // the share of sky a floor's corner sees, as its chunk's mesh carries it
    let sky = |x: i32, y: i32, z: i32| -> f32 {
        let c = IVec3::new(x, y - 1, z).div_euclid(IVec3::splat(world::CHUNK));
        let m = crate::mesh::mesh_chunk(&w, &atlas, c, crate::mesh::Cover::default(), Detail::Near);
        let mesh = m.layers.into_iter().next().unwrap().into_mesh(false);
        let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else { panic!("no sky in the mesh") };
        let i = pos.iter().position(|p| *p == [x as f32, y as f32, z as f32]).expect("a floor corner there");
        let steps = crate::mesh::SKY_STEPS as f32;
        (uv[i][0] * steps - 0.5) / (steps - 1.0)
    };
    // the villa's library floor, off the skylight, and its terrace outside
    let (inside, under_glass, open) = (sky(48, 26, 202), sky(54, 26, 206), sky(39, 26, 196));
    eprintln!("sky: library {inside:.2}, under the skylight {under_glass:.2}, terrace {open:.2}");
    assert!(inside < 0.2, "the library sees little sky ({inside})");
    assert!(under_glass > inside + 0.05, "more under the skylight ({under_glass} against {inside})");
    assert!(open > 0.75, "the open terrace sees most of it ({open})");
}

#[test]
fn shores_get_foam() {
    use crate::mesh::Detail;
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let w = world();
    // the beach below the villa: water at x 34 against sand at x 35
    assert_eq!((w.get(34, world::SEA, 207), w.get(35, world::SEA, 207)), (crate::blocks::WATER, crate::blocks::SAND));
    let c = IVec3::new(34, world::SEA, 207).div_euclid(IVec3::splat(world::CHUNK));
    let m = crate::mesh::mesh_chunk(&w, &atlas, c, crate::mesh::Cover::default(), Detail::Near);
    let plants = m.layers.into_iter().nth(3).unwrap().into_mesh(false);
    let pos = plants.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
    let foam = pos.iter().filter(|p| (p[1] - (world::SEA as f32 + 0.9)).abs() < 1e-3 && p[0] == 35.0 && p[2] >= 207.0 && p[2] <= 208.0).count();
    assert!(foam >= 2, "a strip of foam on the water along the sand ({foam} corners)");
}

/// M3's server list from both ends: Ada lists her server, which lets in
/// only players the market vouches for. Bo gets a pass for it and comes in
/// under his market name; Cy, with no pass, is turned away. The market lists
/// the server once it has reached its status page, the game finds it there,
/// and a creation's board on the server reaches the creation's page.
#[test]
fn a_listed_server_lets_in_who_the_market_vouches_for() {
    use crate::hosting::{Join, Pass, Rules};
    use crate::net::{self, Event, Msg};
    use crate::share::{Done, MarketLink, ShareJobs, Who};
    home();
    let run = crate::settings::random_hex(5);
    let Some((market, mkt)) = start_market(None, &run) else { return };
    let server = fake_game_server();
    let who = |name: &str| Who { server: server.clone(), market: market.clone(), device: format!("{}-{run}", name.to_lowercase()), name: format!("{name} {run}"), young: false };

    // Riverbend: signed-in players only, at an address the passes name
    let port = free_port();
    let address = format!("ws://127.0.0.1:{port}");
    let key = MarketLink::new(&market, "").key().expect("the market's key");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Riverbend".into(), ..Default::default() });
    app.update();
    let rules = Rules { max_players: 50, join: Join::SignedIn, address: address.clone(), market_key: Some(key), ..Default::default() };
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Riverbend".into(), port, tls: None, beacon: false, rules }).unwrap();

    // a player knocks: Some(name in the world) when welcomed, or why not
    let mut knock = |pass: Option<String>, name: &str| -> Result<String, String> {
        let (tx, rx) = channel();
        let to_host = transport::connect(&address, port, tx).unwrap();
        to_host.send(net::frame_msg(&Msg::Hello { name: name.into(), protocol: net::PROTOCOL, pass, young: false, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
        let t = Instant::now();
        let mut welcomed = false;
        while t.elapsed() < Duration::from_secs(20) {
            app.update();
            std::thread::sleep(Duration::from_millis(10));
            for w in rx.try_iter() {
                match net::decode(w) {
                    Some(Event::Msg(_, Msg::Welcome { .. })) => welcomed = true,
                    Some(Event::Msg(_, Msg::Refused(why))) => return Err(why),
                    Some(Event::Msg(_, Msg::Roster(all))) if welcomed => return Ok(all.last().cloned().unwrap_or_default()),
                    _ => {}
                }
            }
        }
        panic!("{name} heard nothing back");
    };

    let bo = who("Bo");
    let jobs = ShareJobs::default();
    jobs.pass(&bo, &address);
    let Done::Pass { pass, .. } = done(&jobs, "Bo's pass") else { panic!("not a pass") };
    assert!(pass.is_some(), "the market gives signed-in players a pass");
    assert_eq!(knock(pass.clone(), "bo the impostor").as_deref(), Ok(bo.name.as_str()), "Bo comes in under the name the market knows");
    let why = knock(None, "Cy").expect_err("no pass, no entry");
    assert!(why.contains("signed in"), "{why}");
    jobs.pass(&bo, "ws://elsewhere.example.org");
    let Done::Pass { pass: elsewhere, .. } = done(&jobs, "a pass for another server") else { panic!("not a pass") };
    // Riverbend asks which of its creations Bo made, by that pass alone
    let made = |pass: &str| crate::share::who_made(&market, pass, vec!["NXN-XNX".into()]).recv_timeout(Duration::from_secs(20)).ok();
    assert_eq!(made(pass.as_deref().unwrap()), Some(vec![]), "the market answers");
    assert_eq!(made("nonsense"), None);
    // a Potluck developer's pass says so once the market's own machine has
    let rules = crate::hosting::Rules { address: address.clone(), market_key: Some(crate::share::MarketLink::new(&market, "").key().unwrap()), ..Default::default() };
    let handle = Pass::open(pass.as_deref().unwrap(), rules.market_key.as_ref().unwrap(), &address).unwrap().handle;
    let vouched = || {
        jobs.vouch(&bo, &address, "/staff on looking".into());
        let Done::Vouch { pass: Some(pass), line, .. } = done(&jobs, "the market's word on Bo") else { panic!("no word") };
        assert_eq!(line, "/staff on looking");
        rules.vouches(&pass, Some(&handle)).unwrap()
    };
    assert!(!vouched());
    if mkt.developer(&handle, true) {
        assert!(vouched());
        mkt.developer(&handle, false);
        assert!(!vouched());
    }
    let why = knock(elsewhere, "Bo").expect_err("a pass for another server doesn't open this one");
    assert!(why.contains(&address), "it says which address to use: {why}");

    // Ada lists Riverbend: a token from Your servers, then a heartbeat
    let ada = mkt.ensure_account(&format!("dev-ada-{run}"), &format!("Ada {run}"));
    let token = mkt.add_server(&ada, "Riverbend");
    let link = MarketLink::new(&market, &token);
    let beat = serde_json::json!({ "name": "Riverbend", "about": "Rodeo nights", "address": address, "players": 1, "max_players": 50, "join": "signed-in", "creations": [{ "name": "Rodeo", "code": "ABCD2345" }], "version": "test", "all_ages": true });
    let said = link.heartbeat(&beat).expect("the heartbeat");
    assert_eq!(said["listed"], true, "listed once the market reached its status page: {said}");
    assert!(MarketLink::new(&market, "not-a-token").heartbeat(&beat).is_err(), "only tokens the market made");

    jobs.servers(&who("Cy"));
    let Done::Servers(list) = done(&jobs, "the server list") else { panic!("not a list") };
    let listed = list.iter().find(|s| s.name == "Riverbend").expect("Riverbend is on the list");
    assert_eq!((listed.address.as_str(), listed.join.as_str(), listed.creations.clone()), (address.as_str(), "signed-in", vec!["Rodeo".to_string()]));
    assert!(listed.all_ages, "it says it's for all ages");

    // a board kept on Riverbend shows on the creation's page
    let handle = bo.name.to_lowercase().replace(' ', "-");
    link.boards(&serde_json::json!({ "boards": [{ "creation": "ABCD2345", "board": "longest ride", "scores": [{ "name": bo.name, "handle": handle, "value": 12.5 }, { "name": "Cy", "value": 30.0 }] }] })).expect("boards");
    let mut r = ureq::get(format!("{market}/api/c/ABCD2345/boards")).call().unwrap();
    let v: serde_json::Value = serde_json::from_str(&r.body_mut().read_to_string().unwrap()).unwrap();
    let scores = &v["boards"][0]["scores"];
    assert_eq!(v["boards"][0]["name"], "longest ride", "{v}");
    assert_eq!((scores[0]["name"].as_str(), scores[0]["server"].as_str(), scores[1]["value"].as_f64()), (Some("Cy"), Some("Riverbend"), Some(12.5)), "best first, with the server it was on: {v}");
}

/// The way under worlds shared from home, with no market: frames go both
/// ways and come out as `Wire` events, a world shared with Always connect
/// through LinuxGroove gives out no addresses and goes only by the relay,
/// and with no relay at all friends on the same network still connect
/// direct.
#[test]
fn frames_go_both_ways_peer_to_peer() {
    use crate::p2p::{dial, key_text, new_key, Relay, Sharing};
    use std::sync::mpsc::Sender;
    let (map, url, _relay) = crate::p2p::rt().block_on(iroh::test_utils::run_relay_server()).expect("a relay");
    let relay = Relay::testing(map, url);
    // what one side hears: frames, which way it went, and the end
    let hear = |rx: &Receiver<Wire>, want: &[u8], what: &str| -> (Option<Sender<Vec<u8>>>, Vec<bool>) {
        let t = Instant::now();
        let (mut joined, mut ways) = (None, vec![]);
        while t.elapsed() < Duration::from_secs(30) {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Wire::Joined(_, out)) => joined = Some(out),
                Ok(Wire::Link(_, l)) => ways.push(l.relayed),
                Ok(Wire::Data(_, b)) if b == want => return (joined, ways),
                Ok(Wire::Gone(_)) => panic!("{what}: gone"),
                _ => {}
            }
        }
        panic!("{what}: heard nothing");
    };

    for (through, with_relay) in [(true, true), (false, false)] {
        let what = if through { "through the relay" } else { "with no relay" };
        let relay = with_relay.then(|| relay.clone());
        let secret = new_key();
        let key = key_text(&secret);
        let (tx, rx) = channel();
        let sharing = Sharing::start(secret, relay.clone(), through, tx, Arc::new(Mutex::new(1))).unwrap();
        assert_eq!(sharing.key(), key);
        let addrs = sharing.addrs();
        assert_eq!(addrs.is_empty(), through, "{what}: addresses {addrs:?}");
        let (ctx, crx) = channel();
        let out = dial(new_key(), relay, through, &key, &addrs, ctx).unwrap();
        out.send(b"hello".to_vec()).unwrap();
        let (back, host_ways) = hear(&rx, b"hello", what);
        back.expect("the friend comes out as a player").send(b"welcome".to_vec()).unwrap();
        let (_, friend_ways) = hear(&crx, b"welcome", what);
        assert!(!host_ways.is_empty() && host_ways.iter().all(|r| *r == through), "{what}: the host's way {host_ways:?}");
        assert!(friend_ways.iter().all(|r| *r == through), "{what}: the friend's way {friend_ways:?}");
        // the friend leaves: the host hears they've gone
        drop(out);
        let t = Instant::now();
        while !matches!(rx.recv_timeout(Duration::from_millis(100)), Ok(Wire::Gone(_))) {
            assert!(t.elapsed() < Duration::from_secs(20), "{what}: the host never heard the friend go");
        }
    }
    assert!(dial(new_key(), None, true, &key_text(&new_key()), &[], channel().0).is_err(), "through the relay with no relay can't go anywhere");
}

/// A relay for the tests that asks the market who may use it, as the
/// real one does with `access.http`.
#[derive(Debug)]
struct AsksTheMarket(Arc<std::sync::OnceLock<(String, String)>>);

impl iroh_relay::server::AccessControl for AsksTheMarket {
    async fn on_connect(&self, r: &iroh_relay::server::ClientRequest) -> iroh_relay::server::Access {
        let Some((market, token)) = self.0.get().cloned() else { return iroh_relay::server::Access::Deny { reason: None } };
        let key = r.endpoint_id().to_string();
        let ok = tokio::task::spawn_blocking(move || relay_asks(&market, &token, &key)).await.unwrap_or(false);
        if ok { iroh_relay::server::Access::Allow } else { iroh_relay::server::Access::Deny { reason: None } }
    }
}

/// What the market tells the relay about a key.
fn relay_asks(market: &str, token: &str, key: &str) -> bool {
    ureq::post(format!("{market}/api/relay/allow"))
        .header("Authorization", format!("Bearer {token}"))
        .header("X-Iroh-Endpoint-Id", key)
        .send_empty()
        .ok()
        .and_then(|mut r| r.body_mut().read_to_string().ok())
        .is_some_and(|t| t == "true")
}

/// Sharing a world from home, peer to peer: Ada and Bo swap friend codes,
/// Ada shares her world to Friends and Bo comes in under the name the
/// market knows, straight to her game. Cy, who isn't a friend, is turned
/// away, as is a pass made for another key; set to Anyone with the code,
/// Cy comes in. A younger friend joins only while it's set to Friends, and
/// Always connect through LinuxGroove goes by the relay, which lets in only
/// the keys the market gave out. Invites put the world at the top of a
/// friend's list, and once Ada stops sharing nobody gets in.
#[test]
fn a_world_shared_from_home_lets_friends_in_peer_to_peer() {
    use crate::net::{self, Event, Msg, Net};
    use crate::share::{Done, ShareJobs, Who, WorldWay};
    use crate::ui::Focus;
    home();
    let run = crate::settings::random_hex(5);
    let token = format!("relay-{run}");
    let asks = Arc::new(std::sync::OnceLock::new());
    let (map, relay_url, _relay) = crate::p2p::rt().block_on(iroh::test_utils::run_relay_server_with_access(true, Arc::new(AsksTheMarket(asks.clone())))).expect("a relay");
    let relay = crate::p2p::Relay::testing(map, relay_url);
    let (relay_text, token2) = (relay.url(), token.clone());
    let Some((market, _mkt)) = start_market_with(&run, MarketOpts { forgejo: None, relay: Some((relay_text, token2)) }) else { return };
    asks.set((market.clone(), token.clone())).unwrap();
    let server = fake_game_server();
    let who = |name: &str, young: bool| Who { server: server.clone(), market: market.clone(), device: format!("{}-{run}", name.to_lowercase()), name: format!("{name} {run}"), young };
    let (ada, bo, cy, dee) = (who("Ada", false), who("Bo", false), who("Cy", false), who("Dee", true));
    // each player's game signs in on its own
    let jobs: std::collections::HashMap<String, ShareJobs> = [&ada, &bo, &cy, &dee].iter().map(|w| (w.device.clone(), ShareJobs::default())).collect();
    let j = |w: &Who| &jobs[&w.device];
    let page = |w: &Who| {
        j(w).friends(w);
        match done(j(w), "a friends page") {
            Done::Friends { page, .. } => page,
            _ => panic!("not a friends page"),
        }
    };
    let said = |w: &Who, what: &str| match done(j(w), what) {
        Done::Friends { said, page } => (said, page),
        _ => panic!("{what}: not a friends page"),
    };

    // Ada's friend code, typed by Bo the way people type them
    let code = page(&ada).code;
    assert_eq!(code.len(), 8, "{code}");
    j(&bo).add_friend(&bo, &format!("{}-{}", &code[..4], &code[4..]).to_lowercase());
    let (s, bo_page) = said(&bo, "Bo asks");
    assert!(s.starts_with("Sent"), "{s}");
    assert_eq!(bo_page.asked.len(), 1, "Bo sees his request waiting");
    let asking = page(&ada).asking;
    assert_eq!(asking.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), vec![bo.name.as_str()], "Ada sees Bo asking");
    j(&ada).answer_friend(&ada, asking[0].id, true);
    let (s, ada_page) = said(&ada, "Ada says yes");
    assert!(s.contains("friends now"), "{s}");
    let bo_handle = ada_page.friends.iter().find(|f| f.name == bo.name).expect("Bo is Ada's friend").handle.clone();
    assert!(page(&bo).friends.iter().any(|f| f.name == ada.name), "and Ada is Bo's");

    // Cy asks, Ada blocks him, and her code looks like nobody's to him after
    j(&cy).add_friend(&cy, &code);
    said(&cy, "Cy asks");
    let cy_handle = page(&ada).asking.iter().find(|a| a.name == cy.name).expect("Cy asking").handle.clone();
    j(&ada).unfriend(&ada, &cy_handle, true);
    let (s, ada_page) = said(&ada, "Ada blocks Cy");
    assert!(s.starts_with("Blocked") && ada_page.blocked.len() == 1 && ada_page.asking.is_empty(), "{s} {ada_page:?}");
    j(&cy).add_friend(&cy, &code);
    let (s, _) = said(&cy, "Cy asks again");
    assert!(s.contains("isn't anyone's friend code"), "a block looks like a wrong code: {s}");
    j(&ada).unblock(&ada, &cy_handle);
    said(&ada, "Ada unblocks Cy");

    // Dee, who is under 13, becomes Ada's friend too
    j(&dee).add_friend(&dee, &code);
    said(&dee, "Dee asks");
    let dee_asks = page(&ada).asking.into_iter().find(|a| a.name == dee.name).expect("Dee asking");
    assert!(dee_asks.young, "Ada's game knows Dee is younger");
    j(&ada).answer_friend(&ada, dee_asks.id, true);
    said(&ada, "Ada says yes to Dee");

    // Ada shares her world, to Friends
    let mut host = App::new();
    host.add_plugins(MinimalPlugins);
    crate::sim(&mut host, crate::SEED);
    host.insert_resource(crate::settings::Settings { name: ada.name.clone(), server: server.clone(), market: market.clone(), device: ada.device.clone(), ..Default::default() });
    host.update();
    let secret = crate::p2p::new_key();
    let ada_key = crate::p2p::key_text(&secret);
    let beat = |host: &App, key: &str| {
        let w = host.world();
        crate::game::world_beat(w.resource::<Net>(), w.resource::<crate::settings::Settings>(), w.resource::<Voxels>(), key, false)
    };
    host.world().resource::<ShareJobs>().share_world(&ada, beat(&host, &ada_key), Some(secret));
    let t = Instant::now();
    let world_code = loop {
        host.update();
        if let Some(s) = &host.world().resource::<Focus>().shared {
            break s.code.clone();
        }
        assert!(t.elapsed() < Duration::from_secs(30), "Ada's world was never shared: {}", host.world().resource::<Focus>().status);
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(world_code.len(), 6, "{world_code}");
    // the game tells the market where it listens once it knows
    let t = Instant::now();
    while host.world().resource::<Focus>().shared.as_ref().is_some_and(|s| s.sent_addrs.is_empty()) {
        host.update();
        assert!(t.elapsed() < Duration::from_secs(20), "Ada's game never said where it listens");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(host.world().resource::<Net>().shared().map(|(c, k, _)| (c.to_string(), k.to_string())), Some((world_code.clone(), ada_key.clone())));
    assert_eq!(host.world().resource::<Focus>().shared.as_ref().map(|s| s.who.as_str()), Some("friends"));
    assert!(relay_asks(&market, &token, &ada_key), "the relay may carry Ada's world");
    assert!(!relay_asks(&market, &token, &crate::p2p::key_text(&crate::p2p::new_key())), "and nobody else");
    assert!(!relay_asks(&market, "not-the-token", &ada_key), "when it's really the relay asking");
    let mut r = ureq::get(format!("{market}/w/{}", world_code.to_lowercase())).call().expect("the world's page");
    let html = r.body_mut().read_to_string().unwrap();
    assert!(html.contains(&crate::ui::pretty_world_code(&world_code)), "the QR code's page shows the code");

    // a friend's game dials Ada's: the name it's welcomed under, whether it
    // went by the relay (as both games see it) and its connection, or why not
    let knock = |host: &mut App, w: WorldWay, through: bool, hello: &str, young: bool, key: Option<iroh::SecretKey>| -> Result<(String, bool, std::sync::mpsc::Sender<Vec<u8>>), String> {
        let (tx, rx) = channel();
        let out = crate::p2p::dial(key.unwrap_or(w.secret), crate::p2p::Relay::parse(&w.relay), through, &w.key, &w.addrs, tx).unwrap();
        out.send(net::frame_msg(&Msg::Hello { name: hello.into(), protocol: net::PROTOCOL, pass: Some(w.pass), young, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
        let t = Instant::now();
        let (mut name, mut relayed) = (None, vec![]);
        while t.elapsed() < Duration::from_secs(40) {
            host.update();
            std::thread::sleep(Duration::from_millis(10));
            for e in rx.try_iter() {
                match net::decode(e) {
                    Some(Event::Link(_, l)) => relayed.push(l.relayed),
                    Some(Event::Msg(_, Msg::Refused(why))) => return Err(why),
                    Some(Event::Msg(_, Msg::Roster(all))) if name.is_none() => name = all.last().cloned(),
                    Some(Event::Gone(_)) => return Err(format!("gone (heard {name:?})")),
                    _ => {}
                }
            }
            // through the relay: every look at the way says so; direct: it
            // gets there once the two games find each other
            let Some(n) = &name else { continue };
            let host_sees = host.world().resource::<Net>().remote_players().iter().find(|p| &p.name == n).and_then(|p| p.link.as_ref().map(|l| l.relayed));
            if through && !relayed.is_empty() && t.elapsed() > Duration::from_secs(3) && host_sees == Some(true) {
                return Ok((n.clone(), relayed.iter().all(|r| *r), out));
            }
            if !through && relayed.last() == Some(&false) && host_sees == Some(false) {
                return Ok((n.clone(), false, out));
            }
        }
        panic!("{hello} heard nothing back (welcomed as {name:?}, ways {relayed:?})");
    };
    let way = |w: &Who, code: &str| {
        j(w).join_world(w, code);
        match done(j(w), "the way in") {
            Done::WorldWay(w) => w,
            _ => panic!("not a way in"),
        }
    };

    let mut w = way(&bo, &world_code.to_lowercase());
    let t = Instant::now();
    while w.addrs.is_empty() {
        host.update();
        assert!(t.elapsed() < Duration::from_secs(20), "the market never heard where Ada's game listens");
        std::thread::sleep(Duration::from_millis(100));
        w = way(&bo, &world_code);
    }
    assert_eq!((w.code.as_str(), w.key.as_str(), w.name.clone()), (world_code.as_str(), ada_key.as_str(), format!("{}'s world", ada.name)));
    let came = knock(&mut host, w, false, "bo the impostor", false, None);
    assert_eq!(came.as_ref().map(|(n, r, _)| (n.as_str(), *r)), Ok((bo.name.as_str(), false)), "Bo comes in under the name the market knows, straight to Ada's game");
    let bo_there = host.world().resource::<Net>().remote_players().iter().map(|p| p.handle.clone()).collect::<Vec<_>>();
    assert_eq!(bo_there, vec![Some(bo_handle.clone())], "Ada's game knows who Bo is");
    drop(came);

    // a pass made for another game's key doesn't open it
    let w = way(&bo, &world_code);
    let why = knock(&mut host, w, false, "Bo", false, Some(crate::p2p::new_key())).expect_err("a pass for another key");
    assert!(why.contains("another world"), "{why}");

    // Cy isn't Ada's friend: the market says so, and won't give him a way in
    j(&cy).join_world(&cy, &world_code);
    let why = failed(j(&cy), "Cy joining a friends' world");
    assert!(why.contains("friends"), "{why}");

    // Anyone with the code: Cy comes in, and Dee can't while it's that way
    host.world_mut().resource_mut::<crate::settings::Settings>().world_who = "code".into();
    host.world().resource::<ShareJobs>().share_world(&ada, beat(&host, &ada_key), None);
    let t = Instant::now();
    while host.world().resource::<Focus>().shared.as_ref().is_some_and(|s| s.who != "code") {
        host.update();
        assert!(t.elapsed() < Duration::from_secs(30), "who may come never changed");
        std::thread::sleep(Duration::from_millis(20));
    }
    let w = way(&cy, &world_code);
    assert_eq!(knock(&mut host, w, false, "Cy", false, None).map(|(n, _, _)| n), Ok(cy.name.clone()), "anyone with the code comes in");
    j(&dee).join_world(&dee, &world_code);
    let why = failed(j(&dee), "Dee joining a world open to anyone");
    assert!(why.contains("younger players"), "{why}");

    // back to Friends: Dee comes in, always through LinuxGroove
    host.world_mut().resource_mut::<crate::settings::Settings>().world_who = "friends".into();
    host.world().resource::<ShareJobs>().share_world(&ada, beat(&host, &ada_key), None);
    let t = Instant::now();
    while host.world().resource::<Focus>().shared.as_ref().is_some_and(|s| s.who != "friends") {
        host.update();
        assert!(t.elapsed() < Duration::from_secs(30), "who may come never changed back");
        std::thread::sleep(Duration::from_millis(20));
    }
    let w = way(&dee, &world_code);
    assert!(relay_asks(&market, &token, &crate::p2p::key_text(&w.secret)), "the relay may carry Dee's connection");
    assert_eq!(knock(&mut host, w, true, "Dee", true, None).map(|(n, r, _)| (n, r)), Ok((dee.name.clone(), true)), "Dee comes in by the relay, and only by it");

    // an invite puts Ada's world first on Bo's list
    j(&ada).invite(&ada, &world_code, &bo_handle);
    let Done::Said(s) = done(j(&ada), "Ada invites Bo") else { panic!("not said") };
    assert!(s.starts_with("Invited"), "{s}");
    j(&bo).worlds(&bo);
    let Done::Worlds(list) = done(j(&bo), "Bo's friends' worlds") else { panic!("not worlds") };
    assert_eq!(list.first().map(|o| (o.code.as_str(), o.invited)), Some((world_code.as_str(), true)), "{list:?}");
    j(&cy).worlds(&cy);
    let Done::Worlds(list) = done(j(&cy), "Cy's friends' worlds") else { panic!("not worlds") };
    assert!(list.is_empty(), "Cy isn't Ada's friend, so her world isn't on his list: {list:?}");

    // Bo's own game joins by the code, the way Join a world does
    let mut guest = App::new();
    guest.add_plugins(MinimalPlugins);
    crate::sim(&mut guest, crate::SEED);
    guest.init_resource::<crate::player::Me>().init_resource::<crate::mesh::ChunkEntities>().add_systems(Update, net::client_net);
    guest.insert_resource(crate::settings::Settings { name: "Bo".into(), server: server.clone(), market: market.clone(), device: bo.device.clone(), ..Default::default() });
    guest.update();
    guest.world().resource::<ShareJobs>().join_world(&bo, &world_code);
    let t = Instant::now();
    while guest.world().resource::<Net>().relayed() != Some(false) || !host.world().resource::<Net>().remote_players().iter().any(|p| p.name == bo.name) {
        host.update();
        guest.update();
        assert!(t.elapsed() < Duration::from_secs(30), "Bo's game never got in: {}", guest.world().resource::<Focus>().status);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(guest.world().resource::<crate::ui::WorldInfo>().line.ends_with("direct"), "Bo's game says which way it went: {}", guest.world().resource::<crate::ui::WorldInfo>().line);
    assert!(host.world().resource::<Focus>().shared.as_ref().is_some_and(|s| s.players.iter().any(|(n, relayed)| n == &bo.name && !relayed)), "Share this world lists Bo, direct");
    drop(guest);

    // Ada stops sharing: her game closes it on the market
    host.world_mut().resource_mut::<Net>().stop_sharing();
    let t = Instant::now();
    while host.world().resource::<Focus>().shared.is_some() {
        host.update();
        assert!(t.elapsed() < Duration::from_secs(10), "sharing never stopped");
        std::thread::sleep(Duration::from_millis(20));
    }
    let t = Instant::now();
    loop {
        host.update();
        j(&bo).join_world(&bo, &world_code);
        match jobs_wait(j(&bo)) {
            Done::Failed(why) => {
                assert!(why.contains("isn't open"), "{why}");
                break;
            }
            _ => assert!(t.elapsed() < Duration::from_secs(10), "the market still offers a way into a world that stopped"),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The next thing a job finished with, failures included.
fn jobs_wait(jobs: &crate::share::ShareJobs) -> crate::share::Done {
    let start = Instant::now();
    loop {
        if let Some(d) = jobs.poll().into_iter().next() {
            return d;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "a job took too long");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn failed(jobs: &crate::share::ShareJobs, what: &str) -> String {
    let start = Instant::now();
    loop {
        if let Some(d) = jobs.poll().into_iter().next() {
            match d {
                crate::share::Done::Failed(e) => return e,
                _ => panic!("{what} should have failed"),
            }
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{what} took too long");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One account on several devices, with no email or password: Ada makes a
/// code on her first device and types it on her Steam Deck, which then
/// plays as her, servers included. A code works once, a device with things
/// of its own on the market can't be swallowed, a recovery code from the
/// web brings her account to a new device once, and unlinking (from the
/// device or the web) gives a device back its own account.
#[test]
fn another_device_plays_as_you_with_a_code() {
    use crate::share::{Done, ShareJobs, Who};
    home();
    let run = crate::settings::random_hex(5);
    let Some((market, mkt)) = start_market(None, &run) else { return };
    let server = fake_game_server();
    // each device signs in to the game server as itself, with jobs of its own
    let device = |id: &str, name: &str| (Who { server: server.clone(), market: market.clone(), device: format!("{id}-{run}"), name: format!("{name} {run}"), young: false }, ShareJobs::default());
    let (ada, deck, phone, bo, tablet) = (device("ada", "Ada"), device("adadeck", "Deck"), device("adaphone", "Phone"), device("bo", "Bo"), device("adatablet", "Tablet"));
    let account = |(w, jobs): &(Who, ShareJobs)| {
        jobs.account(w);
        let Done::Account(a) = done(jobs, "who this device is") else { panic!("not an account") };
        a
    };
    let first = account(&ada);
    assert!(!first.linked);
    let deck_own = account(&deck);
    assert_ne!(deck_own.handle, first.handle, "the Deck starts out as itself");

    // Ada's look is kept with her account, and a rubbish one isn't
    let look = crate::skins::SkinId::builtin("gardener");
    ada.1.set_skin(&ada.0, &look);
    assert!(matches!(done(&ada.1, "the look is kept"), Done::Quiet));
    ada.1.set_skin(&ada.0, &crate::skins::SkinId::builtin("not a look!"));
    assert!(matches!(done(&ada.1, "a bad look is refused"), Done::Quiet));
    assert_eq!(account(&ada).skin, Some(look.clone()), "the account wears what was kept");
    ada.1.link_code(&ada.0);
    let Done::LinkCode(code) = done(&ada.1, "a link code") else { panic!("not a code") };
    assert_eq!(crate::share::clean_code(&code).len(), 8, "{code}");
    deck.1.link_device(&deck.0, &code.to_lowercase());
    let Done::Linked { name, handle, recovery, skin, young } = done(&deck.1, "the Deck links") else { panic!("not linked") };
    assert_eq!((skin, young), (Some(look), false), "the Deck gets Ada's look");
    assert_eq!((name.as_str(), handle.as_str(), recovery), (ada.0.name.as_str(), first.handle.as_str(), false));
    let on_deck = account(&deck);
    assert!(on_deck.linked && on_deck.handle == first.handle, "the Deck plays as Ada: {on_deck:?}");
    assert!(mkt.account(&deck_own.handle).is_none(), "and its empty account is gone");
    phone.1.link_device(&phone.0, &code);
    assert!(failed(&phone.1, "the same code again").contains("run out"), "a code works once");

    // a server's pass from the Deck names Ada
    deck.1.pass(&deck.0, "ws://riverbend.example.org");
    let Done::Pass { pass: Some(pass), .. } = done(&deck.1, "the Deck's pass") else { panic!("no pass") };
    use base64::Engine;
    let body = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(pass.split('.').next().unwrap()).unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["handle"].as_str(), Some(first.handle.as_str()), "{body}");

    // Bo's device has a server of its own on the market, so it can't join Ada
    let bo_account = account(&bo);
    mkt.add_server(&bo_account.handle, "Bo's");
    ada.1.link_code(&ada.0);
    let Done::LinkCode(code) = done(&ada.1, "another link code") else { panic!("not a code") };
    bo.1.link_device(&bo.0, &code);
    assert!(failed(&bo.1, "Bo links").contains("left behind"));
    assert_eq!(account(&bo).handle, bo_account.handle, "Bo is still Bo");

    // a recovery code from the web, typed the way it was shown
    let ada_row = first.handle.clone();
    let recovery_code = mkt.recovery_code(&ada_row);
    assert_eq!(recovery_code.len(), 23, "{recovery_code}");
    phone.1.link_device(&phone.0, &recovery_code);
    let Done::Linked { recovery, .. } = done(&phone.1, "the phone recovers") else { panic!("not linked") };
    assert!(recovery);
    assert!(account(&phone).linked);
    tablet.1.link_device(&tablet.0, &recovery_code);
    let Done::Linked { recovery, .. } = done(&tablet.1, "the tablet recovers with the same code") else { panic!("not linked") };
    assert!(recovery, "a recovery code works again until a new one replaces it");
    assert!(mkt.recovery_made(&ada_row).is_some(), "and it's still on her page");
    tablet.1.unlink(&tablet.0);
    let Done::Unlinked = done(&tablet.1, "the tablet leaves again") else { panic!("not unlinked") };

    // the Deck leaves; the web unlinks the phone
    let listed = mkt.devices(&ada_row);
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed.iter().all(|d| d["label"] == crate::share::device_label()));
    assert!(listed.iter().all(|d| d["short"].as_str().is_some_and(|s| s.len() == 4) && d["os"] == crate::share::system_name()), "{listed:?}");
    assert!(mkt.rename_device(&ada_row, listed[0]["id"].as_i64().unwrap(), "Living room Claw"));
    assert_eq!(mkt.devices(&ada_row)[0]["label"], "Living room Claw");
    assert!(!mkt.rename_device(&ada_row, 9999, "x"), "only her own devices");
    deck.1.unlink(&deck.0);
    let Done::Unlinked = done(&deck.1, "the Deck leaves") else { panic!("not unlinked") };
    let after = account(&deck);
    assert!(!after.linked && after.handle != first.handle, "the Deck has an account of its own again: {after:?}");
    assert!(mkt.unlink(&ada_row, mkt.devices(&ada_row)[0]["id"].as_i64().unwrap()));
    assert!(!account(&phone).linked);
    assert!(mkt.devices(&ada_row).is_empty());
    assert_eq!(account(&ada).handle, first.handle, "the first device is always hers");
}

/// Younger players: the game tells the market, their passes say so, and a
/// listed server turns them away unless it's for all ages (a friend's world
/// never does). Their menus offer sharing by code only, suggestions not at
/// all, and only all-ages servers; a parent can turn sharing and servers
/// off, behind a PIN kept as a hash.
#[test]
fn younger_players_share_with_friends_and_play_where_its_for_all_ages() {
    use crate::hosting::Rules;
    use crate::settings::Settings;
    use crate::share::{Done, Listed, MarketLink, ShareJobs, Who};
    use crate::ui::{menu_items, Act, Focus, Kind, Screen, WorldInfo};
    home();
    let run = crate::settings::random_hex(5);
    let Some((market, mkt)) = start_market(None, &run) else { return };
    let server = fake_game_server();
    let kid = Who { server: server.clone(), market: market.clone(), device: format!("kid-{run}"), name: format!("Kid {run}"), young: true };
    let jobs = ShareJobs::default();
    jobs.account(&kid);
    let Done::Account(a) = done(&jobs, "the kid's account") else { panic!("not an account") };
    assert!(mkt.account(&a.handle).unwrap()["young"] == true, "the market knows");

    let address = "ws://rodeo.example.org";
    jobs.pass(&kid, address);
    let Done::Pass { pass: Some(pass), .. } = done(&jobs, "the kid's pass") else { panic!("no pass") };
    let key = MarketLink::new(&market, "").key().unwrap();
    let mut rules = Rules { address: address.into(), market_key: Some(key), listed: true, ..Default::default() };
    let why = rules.admit("Kid", Some(&pass), 0).expect_err("a listed server that isn't for all ages");
    assert!(why.contains("13 and older"), "{why}");
    rules.all_ages = true;
    assert!(rules.admit("Kid", Some(&pass), 0).is_ok(), "an all-ages server");
    rules.all_ages = false;
    rules.listed = false;
    assert!(rules.admit("Kid", Some(&pass), 0).is_ok(), "a friend's world");

    // a parent unticks Under 13: the market hears on the next call
    let older = Who { young: false, ..kid.clone() };
    jobs.account(&older);
    let Done::Account(_) = done(&jobs, "the account again") else { panic!("not an account") };
    assert!(mkt.account(&a.handle).unwrap()["young"] == false);

    // the menus
    let mut lib = Library::load();
    let id = lib.remix("mossback", "Kid").unwrap();
    let scripts = Scripts::default();
    let info = WorldInfo::default();
    let mut settings = Settings { young: true, age_asked: true, ..Default::default() };
    let mut focus = Focus::default();
    let acts = |focus: &Focus, settings: &Settings| -> Vec<Act> {
        menu_items(focus, &lib, &scripts, settings, &info).1.into_iter().filter_map(|i| if let Kind::Button(a) = i.kind { Some(a) } else { None }).collect()
    };
    focus.go(Screen::Share(id.clone()));
    let share = acts(&focus, &settings);
    assert!(share.contains(&Act::ShareTo(id.clone(), false)) && !share.contains(&Act::ShareTo(id.clone(), true)), "by code only: {share:?}");
    focus.go(Screen::Inside(id.clone()));
    assert!(!acts(&focus, &settings).contains(&Act::Suggest(id.clone())), "no suggestions to strangers");
    settings.young = false;
    assert!(acts(&focus, &settings).contains(&Act::Suggest(id.clone())), "older players suggest");
    settings.sharing = false;
    assert!(!acts(&focus, &settings).contains(&Act::Share(id.clone())), "a parent turned sharing off");
    settings = Settings { young: true, ..Default::default() };
    focus.servers = vec![Listed { name: "Rodeo".into(), address: "a".into(), all_ages: true, ..Default::default() }, Listed { name: "Late".into(), address: "b".into(), ..Default::default() }];
    focus.go(Screen::Servers);
    assert_eq!(acts(&focus, &settings), vec![Act::JoinAddress("a".into()), Act::Back], "only all-ages servers");
    settings.servers = false;
    assert_eq!(acts(&focus, &settings), vec![Act::Back]);

    // the PIN is kept as a hash
    settings.parent_pin = settings.pin_hash("2468");
    assert!(!settings.parent_pin.contains("2468") && settings.pin_matches("2468") && !settings.pin_matches("1357"));
    focus.go(Screen::Parents);
    focus.parents_open = false;
    assert!(acts(&focus, &settings).iter().any(|a| matches!(a, Act::UnlockParents(_))), "locked until the PIN");
}

/// A younger player's new friends wait for a parent: with no PIN the game
/// says to ask for one, with one it asks for it, and only the right PIN
/// sends the request. Their world is always for their friends, Always
/// connect through LinuxGroove turns on with the age answer, and a parent
/// can turn sharing and joining worlds off.
#[test]
fn a_younger_players_friends_and_worlds_wait_for_a_parent() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, SharedWorld, WorldInfo};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let offline = Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), ..Default::default() };
    app.insert_resource(offline.clone()).insert_resource(crate::player::Me::default());
    let run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    run(&mut app, Act::SetAge(true));
    assert!(app.world().resource::<Settings>().through_relay, "a younger player's friends never see their address");

    run(&mut app, Act::AddFriend("N8GT-3WFA".into()));
    assert!(app.world().resource::<Focus>().status.contains("parent"), "{}", app.world().resource::<Focus>().status);
    app.world_mut().resource_mut::<Settings>().parent_pin = offline.pin_hash("2468");
    run(&mut app, Act::AddFriend("N8GT-3WFA".into()));
    assert!(matches!(&app.world().resource::<Focus>().screen, Screen::ParentOk(a) if **a == Act::AddFriend("N8GT-3WFA".into())), "the PIN first");
    run(&mut app, Act::ParentOk("1357".into()));
    assert!(matches!(app.world().resource::<Focus>().screen, Screen::ParentOk(_)), "not with the wrong PIN");
    run(&mut app, Act::ParentOk("2468".into()));
    let focus = app.world().resource::<Focus>();
    assert_eq!((&focus.screen, focus.status.as_str()), (&Screen::Friends, "Sending..."), "the right PIN sends it");
    app.world_mut().resource_mut::<Settings>().friends_ok = false;
    run(&mut app, Act::AnswerFriend(7, true));
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Friends, "a parent can let them make friends on their own");

    // Share this world: friends only, and a parent can turn it off
    let (lib, scripts, info) = (app.world().resource::<Library>(), app.world().resource::<Scripts>(), WorldInfo::default());
    let mut settings = app.world().resource::<Settings>().clone();
    let mut focus = Focus::default();
    focus.go(Screen::ShareWorld);
    let items = |focus: &Focus, settings: &Settings| menu_items(focus, lib, scripts, settings, &info).1;
    let shown = items(&focus, &settings);
    assert!(!shown.iter().any(|i| matches!(&i.kind, Kind::Choice { act: Act::WorldWho, .. })), "younger players don't choose who joins");
    assert!(shown.iter().any(|i| i.kind == Kind::Button(Act::ShareWorld)));
    focus.shared = Some(SharedWorld { code: "K7FQ2M".into(), url: "https://market.example/w/K7FQ2M".into(), who: "friends".into(), name: "Kid's world".into(), players: vec![("Ada".into(), true)], ..Default::default() });
    let shown = items(&focus, &settings);
    assert!(shown.iter().any(|i| i.label == "K7F-Q2M" && i.kind == Kind::Big), "the code, big");
    assert!(shown.iter().any(|i| i.kind == Kind::Qr), "and its QR code");
    assert!(shown.iter().any(|i| i.label.contains("Ada") && i.label.contains("through LinuxGroove")), "who's here, and which way");
    settings.share_worlds = false;
    assert!(!items(&focus, &settings).iter().any(|i| i.kind == Kind::Button(Act::StopSharing) || i.kind == Kind::Button(Act::ShareWorld)), "a parent turned sharing off");
    settings.join_worlds = false;
    focus.go(Screen::Join);
    assert!(!items(&focus, &settings).iter().any(|i| matches!(i.kind, Kind::Button(Act::JoinCode(_)))), "or joining friends' worlds");
}

/// The first time anything would go online, the game asks who's playing,
/// then does what the player picked; it never asks again.
#[test]
fn the_age_question_comes_once_before_going_online() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    use crate::ui::{Act, Acts, Focus, Screen};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(crate::player::Me::default());
    let mut run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        // what an act asks for runs on the next frame
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };

    // playing alone asks nothing
    run(&mut app, Act::OpenSettings);
    assert!(!matches!(app.world().resource::<Focus>().screen, Screen::Age(_)), "nothing online yet");

    // the server list waits for the answer, then opens
    run(&mut app, Act::OpenServers);
    assert!(matches!(&app.world().resource::<Focus>().screen, Screen::Age(next) if **next == Act::OpenServers), "asked first");
    run(&mut app, Act::SetAge(true));
    let settings = app.world().resource::<Settings>();
    assert!(settings.age_asked && settings.young);
    assert!(matches!(app.world().resource::<Focus>().screen, Screen::Servers), "then the servers");

    // and not again
    run(&mut app, Act::OpenDevices);
    assert!(matches!(app.world().resource::<Focus>().screen, Screen::Devices), "asked once");
}

/// `@potluck/game`: a creation keeps a board of each player's best and
/// sends players on to servers this one links to, and nothing else.
#[test]
fn creations_keep_boards_and_send_players_on() {
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.shared.lock().unwrap().links = vec!["rodeo".into()];
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(0.0, 40.0, 0.0) }];
    let code = format!(
        "{BOX}\nlocal game = require(\"@potluck/game@0.1\")\nlocal sent = false\nfunction Thing:tick(dt)\n  if sent then return end\n  sent = true\n  local ada = world.players()[1]\n  game.score(\"longest ride\", ada, 12)\n  game.score(\"fastest lap\", ada, 31.5, {{ lower = true }})\n  local ok = pcall(game.send, ada, \"nowhere\")\n  self:say(ok and 'sent nowhere' or table.concat(game.links(), ','))\n  game.send(ada, \"rodeo\", \"Off to the rodeo!\")\nend"
    );
    scripts.start(&creation(&code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!(scripts.vms["test"].error, None);
    let said: Vec<String> = herd.bodies.values().filter_map(|b| b.says.as_ref().map(|s| s.0.clone())).collect();
    assert_eq!(said, vec!["rodeo".to_string()], "only the links the server has");
    let scores: Vec<_> = scripts.out.scores.iter().map(|(c, b, lower, p, v, _)| (c.as_str(), b.as_str(), *lower, *p, *v)).collect();
    assert_eq!(scores, vec![("test", "longest ride", false, 7, 12.0), ("test", "fastest lap", true, 7, 31.5)]);
    assert_eq!(scripts.out.sends, vec![(7, "rodeo".to_string(), "Off to the rodeo!".to_string())]);
}

/// `@potluck/world` 0.2: a creation with no creatures runs on timers and
/// hears who comes and goes.
#[test]
fn timers_and_world_events_run_a_creation_with_no_creatures() {
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.2")
local ticks, once = 0, 0
world.every(0.1, function() ticks += 1 end)
world.after(0.5, function() once += 1; print("once " .. once) end)
local gone = world.after(0.3, function() print("a canceled timer ran") end)
assert(world.cancel(gone) == true and world.cancel(gone) == false)
world.after(2, function() print("ticks " .. ticks) end)
world.on("player_joined", function(p) print("hello " .. p.name) end)
world.on("player_left", function(p) print("bye " .. p.name) end)
print(pcall(world.on, "lunch", function() end) and "lunch heard" or "no lunch")
local many = 0
while pcall(world.after, 60, function() end) do many += 1 end
print("waiting " .. many)
"#;
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(0.0, 40.0, 0.0) }];
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 2.1);
    scripts.players.clear();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let vm = &scripts.vms["test"];
    assert_eq!(vm.error, None, "{:?}", vm.log);
    let log = vm.log.join("\n");
    assert!(log.contains("no lunch"), "world.on knows its events: {log}");
    // three timers were waiting when it filled up
    assert!(log.contains(&format!("waiting {}", crate::script::MAX_TIMERS - 3)), "{log}");
    assert_eq!(log.matches("hello Ada").count(), 1, "{log}");
    assert_eq!(log.matches("once").count(), 1, "world.after runs once: {log}");
    assert!(!log.contains("canceled timer ran"), "{log}");
    let ticks: u32 = log.lines().find_map(|l| l.strip_prefix("ticks ")).and_then(|n| n.parse().ok()).expect("the two second timer");
    assert!((19..=21).contains(&ticks), "world.every(0.1) ran {ticks} times in two seconds");
    assert!(log.contains("bye Ada"), "{log}");
}

/// `@potluck/store`: what a creation keeps lasts across a reload and a
/// server's restart, stays its own, and has a quota.
#[test]
fn creations_keep_things_in_the_store() {
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local store = require("@potluck/store@0.1")
local n = (store.get("starts") or 0) + 1
store.set("starts", n)
store.set("best", { name = "Ada", laps = { 31.5, 29.25 }, at = vector.create(1, 2, 3) })
store.set("gone", true)
store.set("gone", nil)
print("starts " .. n .. " keys " .. table.concat(store.keys(), ","))
print(pcall(store.set, "big", string.rep("x", 70000)) and "too big kept" or "full")
print(pcall(store.set, "f", function() end) and "kept a function" or "no functions")
local best = store.get("best")
print(best.name .. " " .. best.laps[2] .. " " .. best.at.y .. " " .. store.used())
"#;
    let c = creation(code);
    scripts.start(&c, &mut herd).unwrap();
    let log = scripts.vms["test"].log.join("\n");
    assert!(log.contains("starts 1 keys best,starts"), "{log}");
    assert!(log.contains("full") && log.contains("no functions"), "{log}");
    assert!(log.contains("Ada 29.25 2 "), "lists and vectors come back: {log}");
    // a reload keeps it
    scripts.start(&c, &mut herd).unwrap();
    assert!(scripts.vms["test"].log.join("\n").contains("starts 2"));
    // another creation can't see it
    let mut other = c.clone();
    other.id = "other".into();
    scripts.start(&other, &mut herd).unwrap();
    assert!(scripts.vms["other"].log.join("\n").contains("starts 1"), "each creation keeps its own");
    // a server saves it with the world and reads it when it starts again
    let file = std::env::temp_dir().join(format!("potluck-store-{}.json", std::process::id()));
    scripts.shared.lock().unwrap().store.save(&file);
    let mut again = Scripts::default();
    again.shared.lock().unwrap().store = crate::script::Store::load(&file);
    let _ = std::fs::remove_file(&file);
    again.start(&c, &mut herd).unwrap();
    assert!(again.vms["test"].log.join("\n").contains("starts 3"), "{:?}", again.vms["test"].log);
}

/// The base game is creations: a dozen of them load, run a minute of the
/// world while a player walks up to one creature after another, pats or
/// bops it (and rides the rideable ones), and none of them errors.
#[test]
fn every_base_creation_runs_and_answers_players() {
    home();
    let mut lib = Library::load();
    // the Gnome Diggings dig a tunnel when a player wanders far from the Green: not here
    if let Some(d) = lib.list.get_mut("diggings") {
        d.knobs.insert("away".into(), KnobValue::Number(300.0));
    }
    // the mini games run only where a world asks for them, and test themselves
    let base: Vec<&Creation> = lib.list.values().filter(|c| c.origin == Origin::Base && !lib.waits(&c.id)).collect();
    assert!(base.len() >= 12, "a dozen creations in the base game, not {}", base.len());
    let mut voxels = world();
    voxels.changes.clear();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    for c in &base {
        scripts.start(c, &mut herd).unwrap_or_else(|e| panic!("{} doesn't start: {e}", c.manifest.name));
        assert!(c.manifest.needs.contains_key("world"), "{} says which modules it needs", c.manifest.name);
    }
    // at night, with Ada in survival, so the Gloomlings come out too
    scripts.set_day(0.0);
    scripts.set_pockets(7, true, &[], 0, None);
    run(&mut scripts, &mut voxels, &mut herd, 2.0);
    // the Old Greens build their three ruins once; what's counted below is what changes after
    let built = |scripts: &Scripts| {
        let shared = scripts.shared.lock().unwrap();
        // the store keeps a Luau list as {"#1": .., "#2": ..}
        let sites: Vec<serde_json::Value> = shared.store.get("old-greens", "sites").and_then(|s| s.as_object()).map(|o| o.values().cloned().collect()).unwrap_or_default();
        sites.len() == 3 && sites.iter().all(|s| s["built"] == serde_json::Value::Bool(true))
    };
    for _ in 0..30 {
        if built(&scripts) {
            break;
        }
        run(&mut scripts, &mut voxels, &mut herd, 1.0);
    }
    assert!(built(&scripts), "the Old Greens build their ruins");
    voxels.changes.clear();
    let kinds: std::collections::BTreeSet<String> = herd.bodies.values().map(|b| b.kind.clone()).collect();
    // creatures with arms and legs play the humanoid clips (`anim`): the villagers do
    let walkers: std::collections::BTreeSet<String> = scripts.vms.values().flat_map(|vm| vm.kinds.iter()).filter(|k| crate::anim::Rig::rigged(&k.parts).is_some()).map(|k| k.name.clone()).collect();
    eprintln!("humanoid kinds: {walkers:?}");
    assert!(herd.bodies.values().filter(|b| b.kind == "Carpenter").all(|b| crate::creatures::Walker::new(b).is_some()), "a villager plays the clips");
    assert!(walkers.contains("Carpenter") && walkers.contains("Mason"), "the Green's villagers are humanoid: {walkers:?}");
    // everything but the wild creatures that only turn up near survival players (Gloomlings
    // at night, and the woods' and caves' ones), mods with no bodies, balloons (which only
    // come from a basket put down), the Old Greens, the Diggings and the Crystal Grottos
    // (which only build), Gloom Hollow (whose sleepers are only in hollows deep underground)
    // and Glimmerflies (which only hatch from a cocoon); the sea's creatures only come where
    // a player is near water, and the night's and caves' only near survival players (the
    // Gloam only in its hollow, under a vault); the Long Dusk's only in the Long Dusk
    let only_near = ["gloomlings", "crawlers", "boars", "imps", "sentinels", "balloon", "old-greens", "diggings", "gloom-hollow", "crystal-grottos", "lost-workshop", "moonsilver-vault", "mole-runs", "deep-kitchen", "glimmerfly", "fish", "sea-turtles", "boats", "sea-wrecks", "moon-jellies", "eels", "bogles", "puffcaps", "rockjaws", "frostwisps", "sandsnappers", "duskwasps", "fenlures", "danglers", "pilferlings", "gloam", "long-dusk", "hush", "far-ruins", "rainbows", "songbirds", "hybrids", "griffin", "phoenix", "rails"];
    for c in base.iter().filter(|c| !only_near.contains(&c.id.as_str()) && c.manifest.kind != "mod") {
        assert!(herd.bodies.values().any(|b| b.creation == c.id), "{}'s creatures appear", c.manifest.name);
    }
    for second in 0..60usize {
        let ids: Vec<u64> = herd.bodies.keys().copied().collect();
        let id = ids[(second * 7) % ids.len()];
        let b = herd.bodies[&id].clone();
        let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: b.pos + Vec3::X * 1.5 };
        scripts.players = vec![ada.clone()];
        if b.rideable && second % 3 == 0 {
            herd.bodies.get_mut(&id).unwrap().rider = Some(7);
            scripts.event(&mut voxels, &mut herd, id, "ridden", &ada);
        } else {
            scripts.event(&mut voxels, &mut herd, id, if second % 2 == 0 { "used" } else { "hit" }, &ada);
        }
        run(&mut scripts, &mut voxels, &mut herd, 1.0);
        for (id, vm) in &scripts.vms {
            assert_eq!(vm.error.as_deref(), None, "{id} has an error");
        }
    }
    assert!(kinds.len() >= 13, "every kind of creature shows up: {kinds:?}");
    assert!(herd.bodies.len() < 64 * base.len(), "nothing multiplies without end");
    // gardeners and moles change the world a little, never a lot
    let changed = voxels.changes.len();
    assert!(changed < 40, "{changed} blocks changed in a minute");

    // the two mini games: a tag, and a ride on the Rodeo Ram that ends on the board
    scripts.out.scores.clear();
    let find = |herd: &Herd, kind: &str| herd.bodies.values().find(|b| b.kind == kind).map(|b| (b.id, b.pos)).unwrap();
    let (bot, at) = find(&herd, "Tag Bot");
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: at + Vec3::X };
    scripts.players = vec![ada.clone()];
    scripts.event(&mut voxels, &mut herd, bot, "hit", &ada);
    assert!(scripts.out.scores.iter().any(|s| s.1 == "tags" && s.3 == 7 && s.4 >= 1.0), "a tag is scored: {:?}", scripts.out.scores);
    let (ram, at) = find(&herd, "Rodeo Ram");
    let ada = PlayerInfo { pos: at, ..ada };
    scripts.players = vec![ada.clone()];
    herd.bodies.get_mut(&ram).unwrap().rider = Some(7);
    scripts.event(&mut voxels, &mut herd, ram, "ridden", &ada);
    for _ in 0..60 {
        run(&mut scripts, &mut voxels, &mut herd, 0.5);
        if herd.bodies[&ram].rider.is_none() {
            break;
        }
    }
    assert!(herd.bodies[&ram].rider.is_none(), "nobody stays on the Rodeo Ram for half a minute");
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    assert!(scripts.out.scores.iter().any(|s| s.1 == "longest ride" && s.3 == 7 && s.4 > 0.0), "the ride is on the board: {:?}", scripts.out.scores);
}

#[test]
fn clouds_cover_part_of_the_sky() {
    let cloudy = crate::render::clouds::share();
    assert!((0.12..0.35).contains(&cloudy), "broken cloud with mostly sky between ({cloudy})");
    // small enough to draw many copies of
    let quads = crate::render::clouds::mesh(0.0).count_vertices() / 4;
    assert!((500..12_000).contains(&quads), "{quads} quads");
}

#[test]
fn creature_parts_wear_skins_by_name() {
    use crate::textures::skins::{paint, Skin, SIZE};
    assert_eq!(Skin::of("eye_left"), Skin::Eye);
    assert_eq!(Skin::of("shell_top"), Skin::Shell);
    assert_eq!(Skin::of("fleece"), Skin::Fluff);
    assert_eq!(Skin::of("jelly"), Skin::Smooth);
    assert_eq!(Skin::of("bill"), Skin::Horn);
    assert_eq!(Skin::of("hat_tip"), Skin::Cloth);
    assert_eq!(Skin::of("leg_back_left"), Skin::Fur);
    assert_eq!(Skin::of("face"), Skin::Bare);
    for skin in Skin::ALL {
        let s = paint(skin);
        let px = s.color.data.as_ref().unwrap();
        assert_eq!(px.len(), SIZE * SIZE * 4);
        if let Ok(dir) = std::env::var("POTLUCK_DUMP_TEX") {
            let mut f = format!("P5 {SIZE} {SIZE} 255\n").into_bytes();
            f.extend(px.chunks(4).map(|c| c[0]));
            std::fs::write(std::path::Path::new(&dir).join(format!("skin_{skin:?}.pgm")), f).unwrap();
        }
    }
    // a part's box: skins tile at one scale on every face, and it's darker underneath
    let m = crate::creatures::part_mesh(Vec3::new(1.0, 0.5, 2.0), Skin::Fur, true);
    let uv = m.attribute(Mesh::ATTRIBUTE_UV_0).unwrap();
    let bevy::mesh::VertexAttributeValues::Float32x2(uv) = uv else { panic!() };
    let widest = uv.iter().map(|u| u[0].max(u[1])).fold(0.0f32, f32::max);
    assert!((widest - 2.0 / Skin::Fur.tile()).abs() < 1e-4, "the long side carries four tiles ({widest})");
    let Some(bevy::mesh::VertexAttributeValues::Float32x4(col)) = m.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!("no shading") };
    let pos = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
    let (top, bottom) = pos.iter().zip(col).fold((0.0f32, 1.0f32), |(t, b), (p, c)| if p[1] > 0.0 { (t.max(c[0]), b) } else { (t, b.min(c[0])) });
    assert!(top > bottom + 0.2, "lighter on top ({top}) than underneath ({bottom})");
    assert!(crate::creatures::part_mesh(Vec3::ONE, Skin::Fur, false).attribute(Mesh::ATTRIBUTE_COLOR).is_none(), "no colors for ray tracing");
}

#[test]
fn the_sky_seen_is_less_under_a_roof() {
    let w = world();
    // the villa's library, under its roof, against its open terrace
    let (inside, outside) = (crate::mesh::sky_seen(&w, Vec3::new(48.5, 27.6, 202.5)), crate::mesh::sky_seen(&w, Vec3::new(39.5, 27.6, 196.5)));
    assert!(inside < 0.25 && outside > 0.75, "library {inside}, terrace {outside}");
}

#[test]
fn people_wear_clothes_a_face_and_hair() {
    use crate::textures::skins::Skin;
    for look in crate::skins::LOOKS.iter() {
        let parts = look.parts();
        let skins: Vec<Skin> = parts.iter().map(|p| Skin::of(&p.name)).collect();
        for want in [Skin::Cloth, Skin::Bare, Skin::Fur, Skin::Eye] {
            assert!(skins.contains(&want), "the {} wears {want:?}", look.name);
        }
        // legs, arms, hands and shoes swing
        assert!(parts.iter().filter(|p| p.leg).count() >= 8, "{}", look.name);
        // stands on the ground, the eyes at eye height and on the face's front
        let low = parts.iter().map(|p| p.at.y - p.size.y / 2.0).fold(9.0f32, f32::min);
        assert!(low.abs() < 1e-3, "feet on the ground ({low})");
        let eye = parts.iter().find(|p| p.name == "eye").unwrap();
        assert!((eye.at.y - crate::player::EYE).abs() < 0.15);
        let face = parts.iter().find(|p| p.name == "face").unwrap();
        assert!(eye.at.z < face.at.z - face.size.z / 2.0 + 0.01, "eyes on the front, which is -z");
    }
}

/// A head part where the looks write it, before `skins::chunky` grows the
/// head (armor's boxes are written for that size too, and grown with it).
fn as_written(p: &crate::creatures::Part) -> (Vec3, Vec3) {
    let neck = Vec3::new(0.0, 1.48, 0.0);
    let at = p.at + Vec3::Y * crate::skins::DROP;
    (neck + (at - neck) / crate::skins::HEAD, p.size / crate::skins::HEAD)
}

/// The game's own four looks: two broad and two slim, each its own, and
/// every one with the parts armor hangs on and the hand things are held in,
/// in the same places, with nothing on the head that pokes through a cap
/// or a helmet.
#[test]
fn four_looks_two_by_two_that_armor_still_fits() {
    use crate::skins::LOOKS;
    let keys: std::collections::HashSet<&str> = LOOKS.iter().map(|l| l.key.as_ref()).collect();
    assert_eq!(keys.len(), 4);
    let mut slim = 0;
    let mut shirts = vec![];
    for look in LOOKS.iter() {
        let parts = look.parts();
        let named = |n: &str| parts.iter().filter(|p| p.name == n).collect::<Vec<_>>();
        let head: Vec<_> = named("face").into_iter().filter(|p| p.size.x > 0.3).collect();
        assert_eq!(head.len(), 1, "{}: one head", look.name);
        let head_y = 1.48 + 0.22 * crate::skins::HEAD - crate::skins::DROP;
        assert!((head[0].at.y - head_y).abs() < 1e-3, "{}: head at {}", look.name, head[0].at.y);
        assert_eq!(named("shirt cloth").len(), 1, "{}", look.name);
        assert_eq!(named("sleeve cloth").len(), 2, "{}", look.name);
        assert_eq!(named("leg cloth").len(), 2, "{}", look.name);
        let hands = named("hand");
        assert_eq!(hands.len(), 2, "{}", look.name);
        assert!(hands.iter().any(|h| h.at.x > 0.0) && hands.iter().any(|h| h.at.x < 0.0), "a right hand to hold things in");
        if named("sleeve cloth")[0].size.x < 0.17 {
            slim += 1;
        }
        shirts.push(named("shirt cloth")[0].color);
        // everything that swings is an arm (out past the chest) or below the hips
        for p in parts.iter().filter(|p| p.leg) {
            let arm = p.at.y > 0.9 - crate::skins::DROP || p.name.contains("hand");
            assert!(if arm { p.at.x.abs() > 0.3 } else { p.at.y + p.size.y / 2.0 <= 0.81 * crate::skins::LEGS }, "{}: {} swings from its shoulder or hip", look.name, p.name);
        }
        // hair over a cap's rim stays inside the cap (and the helmet, which is bigger)
        for (at, size) in parts.iter().filter(|p| p.name == "hair").map(as_written).filter(|(at, _)| at.y > 1.85) {
            let (lo, hi) = (at - size / 2.0, at + size / 2.0);
            assert!(lo.x >= -0.25 && hi.x <= 0.25 && hi.y <= 2.02 && lo.z >= -0.245 && hi.z <= 0.265, "{}: hair at {:?} pokes through a cap", look.name, at);
        }
    }
    assert_eq!(slim, 2, "two looks are slim, two broad");
    shirts.dedup();
    assert_eq!(shirts.len(), 4, "each look has its own colors");
}

/// The look maker: every choice on every row, from each of the four, keeps
/// a body armor fits and things are held in, nothing on the head pokes
/// through a cap, and nothing swings that shouldn't; a made look's code
/// spells its choices and comes back the same, codes this game can't draw
/// fall back to the four, and the four made again are the four.
#[test]
fn the_look_maker_makes_looks_armor_fits() {
    use crate::skins::{by_key, Look, Made, SkinId, FIELDS, LOOKS, OWN};
    let mut tried = 0;
    for base in LOOKS.iter() {
        assert_eq!(Look::of(base.made).key, base.key, "{} made again is itself", base.name);
        for (f, field) in FIELDS.iter().enumerate() {
            for v in 0..field.options.len() {
                let mut made = base.made;
                made.0[f] = v as u8;
                let parts = made.parts();
                tried += 1;
                let named = |n: &str| parts.iter().filter(|p| p.name == n).count();
                let what = format!("{} with {} {}", base.name, field.label, field.options.name(v));
                assert_eq!(parts.iter().filter(|p| p.name == "face" && p.size.x > 0.3).count(), 1, "{what}");
                assert_eq!((named("shirt cloth"), named("sleeve cloth"), named("leg cloth"), named("hand")), (1, 2, 2, 2), "{what}");
                let low = parts.iter().map(|p| p.at.y - p.size.y / 2.0).fold(9.0f32, f32::min);
                assert!(low.abs() < 1e-3, "{what}: feet on the ground");
                for p in parts.iter().filter(|p| p.leg) {
                    let arm = p.at.y > 0.9 - crate::skins::DROP || p.name.contains("hand");
                    assert!(if arm { p.at.x.abs() > 0.3 } else { p.at.y + p.size.y / 2.0 <= 0.81 * crate::skins::LEGS }, "{what}: {} swings from its shoulder or hip", p.name);
                }
                for (at, size) in parts.iter().filter(|p| p.name == "hair").map(as_written).filter(|(at, _)| at.y > 1.85) {
                    let (lo, hi) = (at - size / 2.0, at + size / 2.0);
                    assert!(lo.x >= -0.25 && hi.x <= 0.25 && hi.y <= 2.02 && lo.z >= -0.245 && hi.z <= 0.265, "{what}: hair at {:?} pokes through a cap", at);
                }
                // its code spells it, fits what hosts pass on, and comes back
                let look = Look::of(made);
                if look.name == OWN {
                    let code = made.code();
                    assert_eq!(Made::parse(&code), Some(made));
                    assert_eq!(SkinId::builtin(&code).cleaned(true), Some(SkinId::builtin(&code)), "younger players can wear what they make");
                    assert_eq!(SkinId::builtin(&code).look(0).made, made);
                }
            }
        }
    }
    assert!(tried > 300, "{tried}");
    // stepping goes round both ways
    let mut m = Made::default();
    m.step(crate::skins::HAIR, -1);
    assert_eq!(m.get(crate::skins::HAIR), FIELDS[crate::skins::HAIR].options.len() - 1);
    m.step(crate::skins::HAIR, 1);
    assert_eq!(m, Made::default());
    // what this game can't draw: a newer choice, a short code, odd letters
    let code = Made::default().code();
    let mut far = code.clone().into_bytes();
    far[3 + crate::skins::HAIR] = b'z';
    for bad in [String::from_utf8(far).unwrap(), code[..10].to_string(), format!("{code}0"), code.replace("m1-", "m9-"), code.to_uppercase()] {
        assert_eq!(Made::parse(&bad), None, "{bad}");
        assert_eq!(by_key(&bad), None);
        assert_eq!(SkinId::builtin(&bad).look(7).key, crate::skins::pick(7).key);
    }
}

/// Every color row ends with Custom: any color, three bytes, spelled in an
/// m2 code that fits what hosts pass on; old m1 codes keep their meaning,
/// the picker moves the color live, and the Pieces page names the built-in
/// piece in each slot with a key that doesn't change.
#[test]
fn any_color_can_be_picked_and_pieces_have_stable_keys() {
    use crate::skins::{by_key, hsv_to_rgb, rgb_to_hsv, Made, SkinId, FIELDS, HAIR, HAIR_COLOUR, LOOKS, SHOE_COLOUR, SKIN, SLOTS, TOP, TOP_COLOUR, TRIM, TROUSERS, EYES};
    use crate::ui::{menu_items, Act, Acts, Focus, Item, Kind, WorldInfo};
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    // the four and every old code are as they were
    for l in LOOKS.iter() {
        assert!(l.made.code().starts_with("m1-"), "{}", l.name);
        assert_eq!(Made::parse(&l.made.code()), Some(l.made));
    }
    // a color row ends with Custom, a style row doesn't
    assert_eq!(Made::choices(SKIN), FIELDS[SKIN].options.len() + 1);
    assert_eq!(Made::choices(HAIR), FIELDS[HAIR].options.len());
    // stepping past the last color lands on Custom, starting from the color left
    let mut m = LOOKS[0].made;
    let before = m.colour(HAIR_COLOUR);
    m.0[HAIR_COLOUR] = (FIELDS[HAIR_COLOUR].options.len() - 1) as u8;
    let last = m.colour(HAIR_COLOUR);
    m.step(HAIR_COLOUR, 1);
    assert!(m.is_custom(HAIR_COLOUR));
    for (a, b) in m.colour(HAIR_COLOUR).iter().zip(last) {
        assert!((a - b).abs() < 0.005, "starts from the color left, not {before:?}");
    }
    // a color of any kind spells, parses, fits and draws
    let mut m = LOOKS[1].made;
    m.set_custom(SKIN, [255, 0, 128]);
    m.set_custom(TOP_COLOUR, [1, 2, 3]);
    m.set_custom(SHOE_COLOUR, [0, 0, 0]);
    for f in [TRIM, TROUSERS, HAIR_COLOUR, EYES] {
        m.set_custom(f, [0xab, 0xcd, 0xef]);
    }
    let code = m.code();
    assert!(code.starts_with("m2-"));
    assert!(code.len() <= 3 + FIELDS.len() + 6 * 7, "{code}");
    assert_eq!(Made::parse(&code), Some(m));
    assert_eq!(SkinId::builtin(&code).cleaned(true), Some(SkinId::builtin(&code)), "younger players can wear it");
    assert_eq!(by_key(&code).map(|l| l.made), Some(m));
    let pink = m.parts().iter().filter(|p| p.name == "face").count();
    assert!(pink >= 1);
    assert_eq!(m.parts().len(), LOOKS[1].made.parts().len(), "the same parts, other colors");
    for bad in [code.replace("m2-", "m1-"), code[..code.len() - 1].to_string(), format!("{code}00"), code.replace("ff0080", "gg0080")] {
        assert_eq!(Made::parse(&bad), None, "{bad}");
    }
    // a custom digit with no color after it, and colors with none custom, are no code
    assert_eq!(Made::parse(&format!("m2-{}", &LOOKS[0].made.code()[3..])), None);
    // hue, saturation and brightness go round
    for rgb in [[255u8, 0, 0], [12, 200, 90], [255, 255, 255], [0, 0, 0], [77, 77, 200]] {
        let [h, s, v] = rgb_to_hsv(rgb.map(|b| b as f32 / 255.0));
        let back = hsv_to_rgb(h, s, v);
        for k in 0..3 {
            assert!((back[k] as i32 - rgb[k] as i32).abs() <= 1, "{rgb:?} {back:?}");
        }
    }
    // pieces are named by slot, and their names stay
    assert_eq!(LOOKS[0].made.piece(&SLOTS[1]).as_deref(), Some("hair/tousled"));
    assert_eq!(LOOKS[2].made.piece(&SLOTS[1]).as_deref(), Some("hair/long-with-a-daisy"));
    assert_eq!(LOOKS[0].made.piece(&SLOTS[3]).as_deref(), Some("torso/jacket-and-scarf"));
    assert_eq!(LOOKS[0].made.piece(&SLOTS[0]), None);
    assert!(SLOTS.iter().filter(|s| s.required).count() == 6);
    let _ = TOP;
    // the picker: Custom opens it, moving a slider changes the color, hex sets it, Done closes it
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let offline = Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), device: "0123456789abcdef0123456789abcdef".into(), ..Default::default() };
    app.insert_resource(offline).insert_resource(crate::player::Me::default());
    let run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let menu = |app: &App| -> (String, Vec<Item>) {
        let w = app.world();
        menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>())
    };
    run(&mut app, Act::OpenMaker);
    app.world_mut().resource_mut::<Focus>().maker.0[SKIN] = (FIELDS[SKIN].options.len() - 1) as u8;
    run(&mut app, Act::Make(SKIN as u8, 1));
    assert_eq!(app.world().resource::<Focus>().picking, Some(SKIN as u8), "Custom opens the picker");
    assert!(app.world().resource::<Focus>().pick_before.is_some(), "Cancel has the look as it was");
    {
        let mut focus = app.world_mut().resource_mut::<Focus>();
        focus.pick = [120.0, 1.0, 1.0];
        crate::game::picked(&mut focus);
        assert_eq!(focus.maker.1[SKIN], [0, 255, 0]);
    }
    let mut settings = app.world().resource::<Settings>().clone();
    let mut focus = app.world_mut().resource_mut::<Focus>();
    crate::ui::set_field(&mut focus, &mut settings, "pick_hex", "#ff8000");
    assert_eq!(focus.maker.1[SKIN], [255, 128, 0]);
    drop(focus);
    run(&mut app, Act::PickDone);
    let focus = app.world().resource::<Focus>();
    assert_eq!(focus.picking, None);
    assert!(focus.maker.is_custom(SKIN));
    assert_eq!(app.world().resource::<Settings>().recent_colours, vec!["ff8000".to_string()], "the color is kept as a recent one");
    // Cancel puts the row back as it was
    app.world_mut().resource_mut::<Focus>().start_picking(SKIN);
    app.world_mut().resource_mut::<Focus>().maker.set_custom(SKIN, [1, 2, 3]);
    run(&mut app, Act::PickCancel);
    let focus = app.world().resource::<Focus>();
    assert_eq!(focus.picking, None);
    assert_eq!(focus.maker.1[SKIN], [255, 128, 0]);
    let (title, items) = menu(&app);
    assert_eq!(title, "Make your own");
    assert!(items.iter().any(|i| matches!(&i.kind, Kind::Choice { value, colour: Some(c), .. } if value == "Custom..." && (c[0] - 1.0).abs() < 0.01)));
    // the Pieces page lists the slots that have built-in pieces
    app.world_mut().resource_mut::<Focus>().maker_page = 2;
    let (_, items) = menu(&app);
    let labels: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
    for want in ["Hair", "Eyes and face", "Torso", "Shoes"] {
        assert!(labels.contains(&want), "{labels:?}");
    }
}

/// The first time the game starts: birthday first (under 13 is worked out
/// from it, and the default is today so nobody becomes an adult by pressing
/// through), then whether to link to an account, then a look. No step has
/// a way back, except Link's own Back, which returns to the question.
#[test]
fn first_run_asks_birthday_then_link_then_look() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let offline = Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), device: "0123456789abcdef0123456789abcdef".into(), ..Default::default() };
    app.insert_resource(offline).insert_resource(crate::player::Me::default());
    let run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        for _ in 0..4 {
            app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        }
    };
    let menu = |app: &App| {
        let w = app.world();
        menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>())
    };
    run(&mut app, Act::FirstRun);
    assert!(matches!(app.world().resource::<Focus>().screen, Screen::Age(_)), "the birthday first");
    let (title, items) = menu(&app);
    assert_eq!(title, "When's your birthday?");
    assert!(!items.iter().any(|i| i.label == "Back"), "no way back");
    assert_eq!(items.iter().filter(|i| matches!(i.kind, Kind::Choice { .. })).count(), 2, "month and year step on a pad");
    assert!(items.iter().any(|i| matches!(&i.kind, Kind::Field { key, .. } if key == "birthyear")), "or type the year");
    // pressing straight through makes a younger player
    run(&mut app, Act::SetBirthday);
    let settings = app.world().resource::<Settings>();
    assert!(settings.age_asked && settings.young, "today's birthday is under 13");
    assert_eq!(app.world().resource::<Focus>().screen, Screen::FirstLink, "then whether to link");
    assert!(app.world().resource::<Settings>().skin.is_none(), "no look yet");
    // linking has its own screen, and Back asks the question again
    run(&mut app, Act::OpenDevices);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Devices);
    let (title, items) = menu(&app);
    assert_eq!(title, "Link to your account");
    assert!(items.iter().any(|i| i.kind == Kind::Button(Act::AskLink)), "Back goes to the question");
    run(&mut app, Act::AskLink);
    // a new player is asked their name, then chooses a look
    run(&mut app, Act::AskName);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::FirstName);
    assert!(!app.world().resource::<Settings>().name.is_empty());
    run(&mut app, Act::FirstLook);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Look);
    run(&mut app, Act::Wear(crate::skins::LOOKS[0].key.to_string()));
    let focus = app.world().resource::<Focus>();
    assert_eq!((focus.screen.clone(), focus.first_run, focus.first_look), (Screen::Title, false, false));
}

/// The birthday works out the age band from a month and a year, counting
/// the month itself as not yet come.
#[test]
fn a_birthday_decides_the_age_band() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    use crate::ui::{Act, Acts, Focus};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), device: "0123456789abcdef0123456789abcdef".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    let mut run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        for _ in 0..4 {
            app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        }
    };
    run(&mut app, Act::FirstRun);
    let year = app.world().resource::<Focus>().birth[1];
    // 30 years back: not young
    for _ in 0..30 {
        run(&mut app, Act::Birth(2, -1));
    }
    assert_eq!(app.world().resource::<Focus>().birth[1], year - 30);
    run(&mut app, Act::SetBirthday);
    assert!(!app.world().resource::<Settings>().young);
    // the year can't go past today or a hundred years back, and months wrap
    run(&mut app, Act::FirstRun);
    run(&mut app, Act::Birth(2, 1));
    assert_eq!(app.world().resource::<Focus>().birth[1], year);
    for _ in 0..12 {
        run(&mut app, Act::Birth(0, 1));
    }
    let month = app.world().resource::<Focus>().birth[0];
    run(&mut app, Act::Birth(0, -1));
    assert_eq!(app.world().resource::<Focus>().birth[0], (month + 11) % 12);
    for _ in 0..105 {
        run(&mut app, Act::Birth(2, -1));
    }
    assert_eq!(app.world().resource::<Focus>().birth[1], year - 100);
}

/// The first time the game starts, a player chooses their look before the
/// title, with no way back; choosing one, or making one, goes on to the
/// title. Your look offers what they made again later.
#[test]
fn a_new_player_chooses_a_look_first_and_can_make_one() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    use crate::skins::{FIELDS, HAIR, LOOKS, OWN, TOP};
    use crate::ui::{menu_items, Act, Acts, Focus, Item, Kind, Screen, WorldInfo};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let offline = Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), device: "0123456789abcdef0123456789abcdef".into(), ..Default::default() };
    app.insert_resource(offline).insert_resource(crate::player::Me::default());
    let run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let menu = |app: &App| -> (String, Vec<Item>) {
        let w = app.world();
        menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>())
    };
    run(&mut app, Act::FirstLook);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Look);
    let (title, items) = menu(&app);
    assert_eq!(title, "Choose your look");
    assert!(!items.iter().any(|i| i.label == "Back"), "no way back the first time");
    assert!(items.iter().any(|i| i.kind == Kind::Button(Act::OpenMaker)));
    // make one: the next hair, the top before
    run(&mut app, Act::OpenMaker);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Maker);
    let start = app.world().resource::<Focus>().maker;
    assert_eq!(start, app.world().resource::<Settings>().look().made, "the maker starts from what you wear");
    let (_, rows) = menu(&app);
    assert_eq!(rows.iter().filter(|i| matches!(i.kind, Kind::Choice { .. })).count(), FIELDS.iter().filter(|f| f.page == 0).count() + crate::skins::FACE_ROWS.len());
    assert!(rows.iter().any(|i| matches!(&i.kind, Kind::Choice { colour: Some(_), .. })), "colors show as colors");
    // lashes, blush and freckles are rows of their own, each on or off
    for (b, name) in crate::skins::FACE_ROWS.iter().enumerate() {
        assert!(rows.iter().any(|i| i.label == *name), "{name} has a row");
        let before = app.world().resource::<Focus>().maker;
        run(&mut app, Act::Make((FIELDS.len() + b) as u8, 1));
        let after = app.world().resource::<Focus>().maker;
        assert_eq!(after.face_on(b), !before.face_on(b), "{name} toggles");
        for other in (0..3).filter(|o| *o != b) {
            assert_eq!(after.face_on(other), before.face_on(other), "{name} leaves the others alone");
        }
        run(&mut app, Act::Make((FIELDS.len() + b) as u8, -1));
        assert_eq!(app.world().resource::<Focus>().maker, before, "and toggles back");
    }
    assert!(!rows.iter().any(|i| i.label == "Face"), "no preset face combinations");
    run(&mut app, Act::Make(HAIR as u8, 1));
    run(&mut app, Act::Make(TOP as u8, -1));
    let made = app.world().resource::<Focus>().maker;
    let tops = FIELDS[TOP].options.len();
    assert_eq!(made.get(HAIR), (start.get(HAIR) + 1) % FIELDS[HAIR].options.len());
    assert_eq!(made.get(TOP), (start.get(TOP) + tops - 1) % tops);
    run(&mut app, Act::WearMade);
    let focus = app.world().resource::<Focus>();
    assert_eq!(focus.screen, Screen::Title, "on to the title");
    assert!(!focus.first_look);
    let settings = app.world().resource::<Settings>();
    assert_eq!(settings.look().made, made);
    assert_eq!(settings.made.as_deref(), Some(made.code().as_str()));
    // later, Your look offers it beside the four, and wearing one of them keeps it
    run(&mut app, Act::Wear(LOOKS[1].key.to_string()));
    run(&mut app, Act::OpenLook);
    let (title, items) = menu(&app);
    assert_eq!(title, "Your look");
    assert!(items.iter().any(|i| i.label == OWN && i.kind == Kind::Button(Act::Wear(made.code()))), "{items:?}");
    assert!(items.iter().any(|i| i.label == "Back"));
    // one of the four made again is worn as itself, and your own stays
    app.world_mut().resource_mut::<Focus>().maker = LOOKS[2].made;
    run(&mut app, Act::WearMade);
    let settings = app.world().resource::<Settings>();
    assert_eq!(settings.look().key, LOOKS[2].key);
    assert_eq!(settings.made.as_deref(), Some(made.code().as_str()));
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Look);
}

/// Skins say where they come from and which one: the game's own looks by
/// key; uploaded and generated skins (later) by their picture's hash. A
/// source or key this game doesn't know draws as one of the four, the
/// same for the same player everywhere; hosts keep only plain ids, and only
/// the game's own looks for younger players; settings keep the choice,
/// and a player who never chose keeps the look their device picks.
#[test]
fn skins_say_where_they_come_from_and_fall_back_to_the_four() {
    use crate::skins::{pick, Source, SkinId, LOOKS};
    let tinker = SkinId::builtin("tinker");
    let json = serde_json::to_string(&tinker).unwrap();
    assert_eq!(json, r#"{"source":"builtin","id":"tinker"}"#);
    assert_eq!(serde_json::from_str::<SkinId>(&json).unwrap(), tinker);
    assert_eq!(tinker.look(3).key, "tinker");
    // no source is the game's own
    assert_eq!(serde_json::from_str::<SkinId>(r#"{"id":"gardener"}"#).unwrap().look(0).key, "gardener");
    // a newer game's source still reads, and draws as the player's fallback
    let odd: SkinId = serde_json::from_str(r#"{"source":"hologram","id":"x1"}"#).unwrap();
    assert_eq!(odd.source, Source::Unknown);
    assert_eq!(odd.look(7).key, pick(7).key);
    let sha = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let uploaded = SkinId { source: Source::Uploaded, id: sha.into() };
    assert_eq!(uploaded.look(5).key, pick(5).key, "nothing uploaded draws yet");
    assert_eq!(SkinId::builtin("cowboy").look(9).key, pick(9).key);
    // what a host keeps
    assert_eq!(uploaded.clone().cleaned(false), Some(uploaded.clone()));
    assert_eq!(uploaded.cleaned(true), None, "younger players wear only the game's own");
    assert_eq!(SkinId::builtin("skipper").cleaned(true), Some(SkinId::builtin("skipper")));
    assert_eq!(SkinId::builtin("../../etc").cleaned(false), None);
    assert_eq!(SkinId::builtin(&"a".repeat(200)).cleaned(false), None);
    // every look turns up among players who never chose
    let picked: std::collections::HashSet<&str> = (0..64).map(|n| pick(n).key.as_ref()).collect();
    assert_eq!(picked.len(), LOOKS.len());
    // settings: none chosen keeps the device's pick; a choice comes back from the file
    let mut s = crate::settings::Settings { device: "0123456789abcdef0123456789abcdef".into(), ..Default::default() };
    let first = s.look().key;
    assert_eq!(s.look().key, first);
    assert_eq!(s.skin_id(), SkinId::builtin(&first));
    let old: crate::settings::Settings = toml::from_str(&toml::to_string_pretty(&s).unwrap()).unwrap();
    assert!(old.skin.is_none(), "a settings file from before looks loads with none chosen");
    s.skin = Some(SkinId::builtin("skipper"));
    let back: crate::settings::Settings = toml::from_str(&toml::to_string_pretty(&s).unwrap()).unwrap();
    assert_eq!(back.look().key, "skipper");
}

/// What a person looks like goes to the players who see them when they
/// first come into view, and again only when it changes.
#[test]
fn friends_hear_your_look_once_and_again_when_it_changes() {
    use crate::net::{news_for, Msg, PlayerSnap, Seen};
    use crate::skins::SkinId;
    let herd = Herd::default();
    let friend = |skin: &str| PlayerSnap { id: 2, name: "Ada".into(), pos: [3.0, 10.0, 0.0], yaw: 0.0, held: Some(0), worn: Some([0; 5]), skin: Some(SkinId::builtin(skin)), swings: Some(0), sneak: None, pieces: None, tag: None };
    let mut seen = Seen::default();
    let mut hear = |seen: &mut Seen, p: PlayerSnap| {
        news_for(1, Vec3::new(0.0, 10.0, 0.0), [0; 5], seen, &[p], &[], &herd).into_iter().find_map(|m| if let Msg::People { list, .. } = m { list.into_iter().next() } else { None })
    };
    assert_eq!(hear(&mut seen, friend("gardener")).unwrap().skin, Some(SkinId::builtin("gardener")));
    assert!(hear(&mut seen, friend("gardener")).is_none(), "nothing changed, nothing goes");
    assert_eq!(hear(&mut seen, friend("skipper")).unwrap().skin, Some(SkinId::builtin("skipper")));
    let moved = PlayerSnap { pos: [4.0, 10.0, 0.0], ..friend("skipper") };
    assert_eq!(hear(&mut seen, moved).unwrap().skin, None, "moving doesn't send the look again");
}

/// A friend says how they look when they join and when they change it;
/// the host keeps it (all but a younger player's uploads) and tells them
/// how the host looks.
#[test]
fn a_friend_says_their_look_and_hears_the_hosts() {
    use crate::net::{self, Event, Msg};
    use crate::skins::{SkinId, Source};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), skin: Some(SkinId::builtin("skipper")), ..Default::default() });
    app.insert_resource(crate::player::Me::default());
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();
    let join = |name: &str, young: bool, skin: SkinId| {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: name.into(), protocol: net::PROTOCOL, pass: None, young, skin: Some(skin) , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
        (to, rx)
    };
    let (drew, from_host) = join("Drew", false, SkinId::builtin("tinker"));
    let (_kaden, _kaden_hears) = join("Kaden", true, SkinId { source: Source::Uploaded, id: "ab12".into() });
    let skins = |app: &App| -> Vec<(String, Option<SkinId>)> {
        let mut v: Vec<_> = app.world().resource::<net::Net>().remote_players().iter().map(|p| (p.name.clone(), p.skin.clone())).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let mut hosts = None;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && (skins(&app).len() < 2 || hosts.is_none()) {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
        for w in from_host.try_iter() {
            if let Some(Event::Msg(_, Msg::People { list, .. })) = net::decode(w) {
                if let Some(p) = list.into_iter().find(|p| p.id == 1 && p.skin.is_some()) {
                    hosts = p.skin;
                }
            }
        }
    }
    assert_eq!(skins(&app), vec![("Drew".into(), Some(SkinId::builtin("tinker"))), ("Kaden".into(), None)], "a younger player's upload isn't kept");
    assert_eq!(hosts, Some(SkinId::builtin("skipper")), "the friend sees the host's look");
    // a new look, chosen in the world
    drew.send(net::frame_msg(&Msg::Skin(SkinId::builtin("gardener")))).unwrap();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) && skins(&app)[0].1 != Some(SkinId::builtin("gardener")) {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(skins(&app)[0].1, Some(SkinId::builtin("gardener")));
    // a new name, typed in the world: kept tidy, never the host's or a friend's
    let names = |app: &App| -> Vec<String> {
        let mut v: Vec<_> = app.world().resource::<net::Net>().remote_players().iter().map(|p| p.name.clone()).collect();
        v.sort();
        v
    };
    app.world_mut().resource_mut::<net::Net>().name = "Ken".into();
    for (said, want) in [("Ken", "Drew"), ("Kaden", "Drew"), ("Drew <b>!", "Drew b"), ("Andrew", "Andrew")] {
        drew.send(net::frame_msg(&Msg::Rename(said.into()))).unwrap();
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(1) {
            app.update();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(names(&app).contains(&want.to_string()), "{said} -> {want}: {:?}", names(&app));
    }
}

/// Your look's mirror stands back where nothing's in the way: straight
/// ahead in the open, round a wall that's only knee high, and when walled in
/// the roomiest way, with a wider view so the body still fits.
#[test]
fn the_mirror_finds_room_to_stand_back() {
    use crate::skins::{mirror_fov, mirror_spot};
    let feet = Vec3::new(16.5, 10.0, 16.5);
    let mut w = Voxels::empty(1);
    let (way, far) = mirror_spot(&w, feet, 0.0);
    assert_eq!(way, 0.0);
    assert!(far > 4.0, "{far}");
    assert!(mirror_fov(far) < 33.0);
    for x in 10..24 {
        w.set(IVec3::new(x, 10, 14), crate::blocks::STONE);
    }
    let (way, round) = mirror_spot(&w, feet, 0.0);
    assert!(way != 0.0 && round >= far - 0.01, "{way} {round}");
    for x in 13..=19 {
        for z in 13..=19 {
            if (x - 16i32).abs().max((z - 16i32).abs()) == 3 {
                for y in 10..=12 {
                    w.set(IVec3::new(x, y, z), crate::blocks::STONE);
                }
            }
        }
    }
    let (_, close) = mirror_spot(&w, feet, 0.0);
    assert!((0.5..3.0).contains(&close), "{close}");
    assert!(mirror_fov(close) > 40.0);
}

/// A body puts on another look in place: new parts, still holding what it
/// held and wearing its armor on them.
#[test]
fn a_person_changes_look_and_keeps_their_armor() {
    use crate::items::by_name;
    use crate::skins::LOOKS;
    use crate::worn::{self, Piece, Wears};
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<creatures::PartMaterials>()
        .init_resource::<worn::WornLooks>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update, (creatures::people, worn::wear).chain());
    let helmet = by_name("Iron helmet").unwrap();
    let body = app.world_mut().spawn((Transform::default(), Visibility::default(), creatures::Person::new(&LOOKS[0]), Wears([helmet, 0, 0, 0, 0]))).id();
    for _ in 0..3 {
        app.update();
    }
    let parts = |app: &mut App| app.world_mut().query::<&creatures::PartView>().iter(app.world()).count();
    let pieces = |app: &mut App| app.world_mut().query::<&Piece>().iter(app.world()).count();
    // the limbs are cut in two at the elbows and knees
    assert_eq!(parts(&mut app), crate::anim::Rig::rigged(&LOOKS[0].parts()).unwrap().parts.len());
    let helmet_boxes = pieces(&mut app);
    assert!(helmet_boxes > 0);
    app.world_mut().get_mut::<creatures::Person>(body).unwrap().wear(&LOOKS[2]);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(app.world().get::<creatures::Person>(body).unwrap().look(), LOOKS[2].key);
    assert_eq!(parts(&mut app), crate::anim::Rig::rigged(&LOOKS[2].parts()).unwrap().parts.len(), "the old look's parts are gone");
    assert_eq!(pieces(&mut app), helmet_boxes, "the helmet's on the new head");
}

/// Jams from the game: the Green's arches show what the market offers (an
/// entry in this week's jam first, then what's trending, and for younger
/// players only what's checked for all ages) until players bring their own;
/// Interact reaches the arch in front of you; and a creation shared to
/// Everyone goes in this week's jam from Share.
#[test]
fn the_greens_arches_and_this_weeks_jam() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::creations::Mark;
    use crate::green::{self, Green, Shows};
    use crate::share::{Done, ShareJobs, Who};
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    home();
    let run = crate::settings::random_hex(5);
    let Some((market, mkt)) = start_market(None, &run) else { return };
    let who = Who { server: fake_game_server(), market, device: format!("ada-{run}"), name: "Ada".into(), young: false };
    let jobs = ShareJobs::default();
    jobs.account(&who);
    let Done::Account(_) = done(&jobs, "Ada's account") else { panic!("not an account") };

    // on the market: three of Ada's creations, the raft in this week's jam
    let codes: Vec<String> = (0..3).map(|_| mkt.new_code()).collect();
    mkt.jam_fixture(&format!("dev-ada-{run}"), &codes);
    jobs.green(&who);
    let Done::Green { picks, jam } = done(&jobs, "the Green") else { panic!("not the Green") };
    let jam = jam.expect("the jam running now");
    assert_eq!(jam.theme, "Things that float");
    assert_eq!(picks.iter().map(|p| p.code.clone()).collect::<Vec<_>>(), codes, "the entry, then trending: {picks:?}");
    assert!(picks[0].why.contains("this week's jam") && picks[1].why.contains("Trending"), "{picks:?}");
    jobs.green(&Who { young: true, ..who.clone() });
    let Done::Green { picks: young, .. } = done(&jobs, "the Green for a younger player") else { panic!("not the Green") };
    assert!(young.is_empty(), "nothing here is checked for all ages: {young:?}");

    // the arches: the market's picks, until a player brings something
    let mut lib = Library::load();
    lib.running = lib.list.values().filter(|c| c.origin == Origin::Base).map(|c| c.id.clone()).collect();
    let mut green = Green { picks, ..Default::default() };
    let arches = green.arches(&lib);
    assert!(matches!(&arches[0], Some(Shows::Pick(p)) if p.name == "Raft") && arches[3].is_none(), "{arches:?}");
    let mut balloon = mossback();
    balloon.id = "airship".into();
    balloon.manifest.name = "Balloon".into();
    balloon.origin = Origin::Code(codes[1].clone());
    balloon.code = Some(codes[1].clone());
    lib.list.insert("airship".into(), balloon);
    lib.running.push("airship".into());
    let arches = green.arches(&lib);
    assert_eq!(arches[0], Some(Shows::Here("airship".into())), "what players brought comes first");
    let names: Vec<String> = arches[1..].iter().flatten().map(|s| green::describe(s, &lib).0.lines().next().unwrap().to_string()).collect();
    assert_eq!(names, ["Raft", "Kite"], "and the balloon isn't shown twice");

    // aiming: the arch in front of you, within reach, and not through a wall
    let front = green::arch_at(1) + Vec3::new(0.0, 0.0, 3.0);
    assert_eq!(green::aimed(front, Vec3::NEG_Z, f32::MAX), Some(1));
    assert_eq!(green::aimed(front, Vec3::Z, f32::MAX), None, "looking away");
    assert_eq!(green::aimed(front + Vec3::Z * 10.0, Vec3::NEG_Z, f32::MAX), None, "too far");
    assert_eq!(green::aimed(front, Vec3::NEG_Z, 1.0), None, "a block in the way");
    assert_eq!(green::aimed(front + Vec3::X * 5.0, Vec3::NEG_Z, f32::MAX), None, "between arches");

    // Interact at an arch showing something in this world looks inside it
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(crate::player::Me::default());
    app.world_mut().resource_mut::<Library>().list.insert("airship".into(), lib.list["airship"].clone());
    app.world_mut().resource_mut::<Library>().running.push("airship".into());
    app.world_mut().resource_mut::<Acts>().0.push(Act::Arch(0));
    app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    assert!(app.world().resource::<Focus>().screen == Screen::Inside("airship".into()), "looks inside the balloon");

    // Share offers the jam once it's on the market for Everyone
    let id = lib.remix("mossback", "Ada").unwrap();
    let scripts = Scripts::default();
    let info = WorldInfo::default();
    let settings = Settings { age_asked: true, ..Default::default() };
    let mut focus = Focus::default();
    focus.jam = Some(jam.clone());
    focus.go(Screen::Share(id.clone()));
    let acts = |focus: &Focus, lib: &Library, settings: &Settings| -> Vec<Act> {
        menu_items(focus, lib, &scripts, settings, &info).1.into_iter().filter_map(|i| if let Kind::Button(a) = i.kind { Some(a) } else { None }).collect()
    };
    assert!(!acts(&focus, &lib, &settings).contains(&Act::EnterJam(id.clone())), "not shared yet");
    lib.marks.insert(id.clone(), Mark { code: codes[2].clone(), version: 1, everyone: true });
    assert!(acts(&focus, &lib, &settings).contains(&Act::EnterJam(id.clone())));
    assert!(!acts(&focus, &lib, &Settings { young: true, ..settings.clone() }).contains(&Act::EnterJam(id.clone())), "younger players share by code only");
    focus.go(Screen::ThisWorld);
    let v = menu_items(&focus, &lib, &scripts, &settings, &info).1;
    assert!(v.iter().any(|i| matches!(&i.kind, Kind::Go(Act::Market(at, _), _) if at == "/jams/things-that-float")), "This world has the jam");

    // entering: the kite goes in; someone else's creation doesn't
    jobs.enter_jam(&who, &jam, &codes[2]);
    let Done::Entered { theme } = done(&jobs, "entering the kite") else { panic!("not entered") };
    assert_eq!(theme, "Things that float");
    let n = mkt.jam_entries();
    assert_eq!(n, 2);
    // Bo, on his own device
    let bo = Who { device: format!("bo-{run}"), name: "Bo".into(), ..who.clone() };
    let bo_jobs = ShareJobs::default();
    bo_jobs.enter_jam(&bo, &jam, &codes[1]);
    assert!(failed(&bo_jobs, "Bo entering Ada's balloon").contains("only its maker"));
    green.picks.clear();
    assert!(green.arches(&lib)[1].is_none(), "with the market out of reach, only what players brought");
}

/// `@potluck/input`: a creation's actions are in its potluck.toml; while
/// they're live (riding its creature, or it has the player's controls) its
/// buttons do its actions instead of the game's, players can move them, and
/// the host only takes presses for what's live for that player.
#[test]
fn creations_have_buttons_of_their_own() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::creations::ActionDef;
    use crate::game::{Action, Actions};
    use crate::input::{claim, claim_always, Controls};
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::settings::{Binding, Settings};
    use crate::transport::Wire;
    use crate::ui::{menu_items, Act, Focus, Kind, Screen, WorldInfo};
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.2")
local input = require("@potluck/input@0.1")
local pats = 0
input.on("pat", function(p)
	pats += 1
	print("pat from " .. p.name .. " " .. pats)
	input.focus(p)
end)
world.every(0.1, function()
	for _, p in world.players() do
		if input.held("spin", p) then print("spinning " .. tostring(input.focused(p))) end
	end
end)
print(pcall(input.on, "fly", function() end) and "fly ok" or "no fly")
"#;
    let mut c = creation(code);
    c.manifest.actions.insert("pat".into(), ActionDef { name: "Pat".into(), pad: "X".into(), keys: "F".into(), always: false });
    c.manifest.actions.insert("spin".into(), ActionDef { name: "Spin".into(), pad: "RB".into(), keys: "R".into(), always: false });
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(0.0, 40.0, 0.0) }];
    scripts.start(&c, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    scripts.press(7, "test", "pat", true);
    scripts.press(7, "test", "pat", true);
    scripts.press(7, "test", "fly", true);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!(scripts.focus_changes(), vec![(7, Some("test".to_string()))], "input.focus took Ada's controls");
    assert!(scripts.focus_changes().is_empty(), "told once");
    scripts.press(7, "test", "pat", false);
    scripts.press(7, "test", "pat", true);
    scripts.press(7, "test", "spin", true);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let vm = &scripts.vms["test"];
    assert_eq!(vm.error, None, "{:?}", vm.log);
    let log = vm.log.join("\n");
    assert!(log.contains("no fly"), "only actions it declared: {log}");
    assert!(log.contains("pat from Ada 1") && log.contains("pat from Ada 2") && !log.contains("pat from Ada 3"), "a press, not a hold: {log}");
    assert!(log.contains("spinning true"), "held while held: {log}");
    // Ada goes, and nothing of hers is held
    scripts.players.clear();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!(scripts.focus_of(7), None);
    assert!(scripts.shared.lock().unwrap().input.held.is_empty());
    // a creation that stops gives controls back
    scripts.shared.lock().unwrap().input.focus.insert(9, "test".into());
    scripts.stop("test", &mut herd);
    assert_eq!(scripts.focus_changes(), vec![(9, None)]);

    // on the device: its buttons do its actions, not the game's
    let mut lib = Library::load();
    lib.list.insert("test".into(), c.clone());
    let mut settings = Settings::default();
    let pressing = |held: &str| {
        let mut c = Controls::default();
        (c.interact, c.share, c.hotbar_step) = (true, true, 1);
        c.held = vec![held.to_string()];
        c
    };
    let mut ctl = pressing("pad:X");
    claim(&mut ctl, Some("test".into()), &lib, &settings);
    assert_eq!(ctl.actions, vec!["pat".to_string()]);
    assert!(!ctl.interact && ctl.share, "X pats instead of getting off; sharing stays");
    settings.bindings.insert("test/pat".into(), Binding { pad: "LB".into(), keys: "G".into() });
    let mut ctl = pressing("pad:X");
    claim(&mut ctl, Some("test".into()), &lib, &settings);
    assert!(ctl.actions.is_empty() && ctl.interact, "moved to LB and G, so X and F are the game's again");
    let mut ctl = pressing("pad:LB");
    claim(&mut ctl, Some("test".into()), &lib, &settings);
    assert_eq!((ctl.actions.clone(), ctl.hotbar_step), (vec!["pat".to_string()], 0));
    let mut ctl = pressing("pad:X");
    claim(&mut ctl, None, &lib, &settings);
    assert!(ctl.actions.is_empty(), "nothing's live");

    // an `always` action works with nothing live and keeps the game's buttons
    // (the vein miner's down is the pad's marking, set aside only while digging)
    let mut vein_creation = c.clone();
    vein_creation.id = "veiny".into();
    vein_creation.manifest.actions.clear();
    vein_creation.manifest.actions.insert("vein".into(), ActionDef { name: "Vein".into(), pad: "Down".into(), keys: "V".into(), always: true });
    lib.list.insert("veiny".into(), vein_creation);
    let mut ctl = pressing("key:V");
    claim_always(&mut ctl, &lib, &settings);
    assert!(ctl.always.contains(&("veiny".to_string(), "vein".to_string())), "V is held with nothing live");
    let mut ctl = pressing("pad:Down");
    (ctl.mark, ctl.break_held) = (true, false);
    claim_always(&mut ctl, &lib, &settings);
    assert_eq!((ctl.always.is_empty(), ctl.mark), (false, true), "marking stays while not digging");
    ctl.break_held = true;
    ctl.always.clear();
    claim_always(&mut ctl, &lib, &settings);
    assert!(!ctl.mark, "digging with it held doesn't mark");
    let mut ctl = pressing("pad:X");
    claim_always(&mut ctl, &lib, &settings);
    assert!(ctl.always.is_empty());

    // what goes between devices
    let press = Action::Press { creation: "test".into(), action: "pat".into(), down: true };
    for m in [Msg::Act(press.clone()), Msg::Focus(Some("test".into()))] {
        let bytes = frame_msg(&m);
        let Some(Event::Msg(_, back)) = decode(Wire::Data(1, bytes)) else { panic!("didn't decode") };
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
    }

    // the host takes a press only while it's live for that player
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(crate::player::Me::default());
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    app.world_mut().resource_mut::<Library>().list.insert("test".into(), c.clone());
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let mut herd = w.resource_mut::<Herd>();
        s.start(&c, &mut herd).unwrap();
    });
    let me = app.world().resource::<crate::net::Net>().my_id;
    let held = |app: &App| app.world().resource::<Scripts>().shared.lock().unwrap().input.held.contains(&(me, "test".to_string(), "pat".to_string()));
    app.world_mut().resource_mut::<Actions>().0.push((me, press.clone()));
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert!(!held(&app), "not riding it, and it doesn't have my controls");
    {
        let s = app.world().resource::<Scripts>();
        let mut sh = s.shared.lock().unwrap();
        sh.input.focus.insert(me, "test".into());
        sh.input.changed.push(me);
    }
    app.world_mut().resource_mut::<Actions>().0.push((me, press.clone()));
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert!(held(&app), "it has my controls");
    assert_eq!(app.world().resource::<crate::player::Me>().focus.as_deref(), Some("test"), "and the host's own player hears so");

    // moving a button: the screen lists it, and the next press takes it
    let scripts = Scripts::default();
    let info = WorldInfo::default();
    let mut focus = Focus::default();
    focus.go(Screen::Controls);
    let buttons: Vec<Act> = menu_items(&focus, &lib, &scripts, &Settings::default(), &info).1.into_iter().filter_map(|i| if let Kind::Button(a) = i.kind { Some(a) } else { None }).collect();
    assert!(buttons.contains(&Act::Rebind("test".into(), "spin".into())), "{buttons:?}");
    app.world_mut().resource_mut::<Library>().list.insert("test".into(), c.clone());
    app.world_mut().resource_mut::<Focus>().screen = Screen::Controls;
    app.world_mut().resource_mut::<Focus>().rebinding = Some(("test".into(), "spin".into()));
    let mut ctl = Controls::default();
    ctl.just = vec!["pad:Y".into()];
    app.insert_resource(ctl);
    app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
    let s = app.world().resource::<Settings>();
    assert_eq!(s.bindings.get("test/spin"), Some(&Binding { pad: "Y".into(), keys: "R".into() }), "the pad moved, the key stayed");
    assert!(app.world().resource::<Focus>().rebinding.is_none());
}

#[test]
fn creations_show_lines_and_ask_questions() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::game::{Action, Actions};
    use crate::input::Controls;
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::script::{Panel, Piece, UiChange};
    use crate::settings::Settings;
    use crate::transport::Wire;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.2")
local ui = require("@potluck/ui@0.1")
ui.show(nil, "round", "Round 1", { at = "left" })
world.on("player_joined", function(p)
	ui.show(p, "you", "Hello   " .. p.name .. "\nthere")
	ui.ask(p, { title = "Play?", text = "Want a round?", choices = { "Yes", "No" } }, function(who, choice)
		print("answer " .. who.name .. " " .. tostring(choice))
		if choice == 1 then ui.hide(who, "you") end
		if choice == nil then
			ui.ask(who, { text = "Sure?" }, function(_, c) print("again " .. tostring(c)) end)
		end
	end)
end)
world.after(1, function()
	for _, p in world.players() do
		ui.ask(p, { text = "One" }, function(who, c) print("one " .. who.name .. " " .. tostring(c)) end)
		ui.ask(p, { text = "Two" }, function(who, c) print("two " .. who.name .. " " .. tostring(c)) end)
	end
end)
print(pcall(ui.show, nil, "x", "y", { at = "middle" }) and "middle ok" or "no middle")
print(pcall(ui.ask, 1, { choices = { "a", "b", "c", "d", "e", "f", "g", "h", "i" } }, function() end) and "choice nine ok" or "no choice nine")
for i = 1, 7 do ui.show(nil, "n" .. i, "line " .. i) end
print(pcall(ui.show, nil, "one too many", "line") and "nine ok" or "no nine")
ui.show(nil, "n1", "line 1 again")
for i = 1, 7 do ui.hide(nil, "n" .. i) end
"#;
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(0.0, 40.0, 0.0) };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::new(2.0, 40.0, 0.0) };
    scripts.players = vec![ada.clone()];
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let log = |s: &Scripts| s.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{}", log(&scripts));
    assert!(log(&scripts).contains("no middle") && log(&scripts).contains("no choice nine") && log(&scripts).contains("no nine"), "{}", log(&scripts));
    let piece = |text: &str, at: &str| Some(Piece { text: text.into(), at: at.into(), meter: None, icon: None, food: None });
    let shown = |ch: &[(u32, UiChange)], pid: u32, id: &str| {
        ch.iter().find_map(|(p, c)| match c {
            UiChange::Piece { id: i, piece, .. } if *p == pid && i == id => Some(piece.clone()),
            _ => None,
        })
    };
    let panel = |ch: &[(u32, UiChange)], pid: u32| ch.iter().find_map(|(p, c)| if let (true, UiChange::Panel(x)) = (*p == pid, c) { Some(x.clone()) } else { None });
    let ch = scripts.ui_changes(&[7]);
    assert_eq!(shown(&ch, 7, "round"), Some(piece("Round 1", "left")), "everyone's line: {ch:?}");
    assert_eq!(shown(&ch, 7, "you"), Some(piece("Hello Ada there", "right")), "one line, spaces tidied");
    assert_eq!(shown(&ch, 7, "n1"), Some(None), "shown and hidden again");
    let ada_ask = panel(&ch, 7).flatten().expect("Ada is asked");
    assert_eq!((ada_ask.title.as_str(), ada_ask.text.as_str(), ada_ask.choices.clone()), ("Play?", "Want a round?", vec!["Yes".to_string(), "No".to_string()]));
    assert!(scripts.ui_changes(&[7]).is_empty(), "told once");

    // Bo arrives, and sees everyone's line and his own
    scripts.players = vec![ada.clone(), bo.clone()];
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let ch = scripts.ui_changes(&[7, 8]);
    assert_eq!(shown(&ch, 8, "round"), Some(piece("Round 1", "left")), "{ch:?}");
    assert_eq!(shown(&ch, 8, "you"), Some(piece("Hello Bo there", "right")));
    assert!(shown(&ch, 7, "you").is_none(), "Ada's line didn't change");
    let bo_ask = panel(&ch, 8).flatten().expect("Bo is asked");

    // Ada says yes; Bo closes it, and isn't asked again for a while
    scripts.answer(7, ada_ask.ask, Some(0));
    scripts.answer(8, bo_ask.ask, None);
    scripts.answer(8, bo_ask.ask, Some(0));
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let l = log(&scripts);
    assert!(l.contains("answer Ada 1") && l.contains("answer Bo nil"), "{l}");
    assert_eq!(l.matches("answer Bo").count(), 1, "one answer to a question");
    let ch = scripts.ui_changes(&[7, 8]);
    assert_eq!(shown(&ch, 7, "you"), Some(None), "Ada's line hidden");
    assert_eq!(panel(&ch, 7), Some(None), "her panel's gone");
    assert_eq!(panel(&ch, 8), Some(None), "Bo's too");
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert!(log(&scripts).contains("again nil"), "asked again too soon: nil at once");
    assert!(panel(&scripts.ui_changes(&[7, 8]), 8).is_none(), "and nothing on his screen");

    // a second question from the same creation takes the first one's place
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    let l = log(&scripts);
    assert!(l.contains("one Ada nil") && !l.contains("two Ada"), "{l}");
    assert!(l.contains("one Bo nil") && l.contains("two Bo nil"), "Bo is still left be: {l}");
    let ch = scripts.ui_changes(&[7, 8]);
    assert_eq!(panel(&ch, 7).flatten().map(|p| p.text), Some("Two".to_string()));

    // Ada goes; then the creation stops, and everyone's lines go with it
    scripts.players = vec![bo.clone()];
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert!(scripts.shared.lock().unwrap().ui.panels.get(&7).is_none(), "nothing kept for Ada");
    scripts.stop("test", &mut herd);
    let ch = scripts.ui_changes(&[8]);
    assert_eq!(shown(&ch, 8, "round"), Some(None), "{ch:?}");
    assert_eq!(shown(&ch, 8, "you"), Some(None));

    // what goes between devices
    let p = Panel { creation: "test".into(), ask: 3, title: "Play?".into(), text: "Want a round?".into(), choices: vec!["Yes".into()], things: vec![], slots: 0, find: false, places: vec![], readable: false };
    for m in [Msg::Panel(Some(p.clone())), Msg::Piece { creation: "test".into(), id: "you".into(), piece: piece("Hi", "bottom") }, Msg::Act(Action::Answer { ask: 3, choice: Some(0) })] {
        let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
    }

    // on the host's own screen: it opens while playing, says whose it is, and the answer goes back
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(crate::player::Me::default()).insert_resource(Controls::default());
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    let c = creation(code);
    app.world_mut().resource_mut::<Library>().list.insert("test".into(), c.clone());
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let mut herd = w.resource_mut::<Herd>();
        s.start(&c, &mut herd).unwrap();
    });
    let tick = |app: &mut App| {
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            w.resource_scope(|w, mut v: Mut<Voxels>| {
                let mut h = w.resource_mut::<Herd>();
                s.tick(&mut v, &mut h, 0.2);
            })
        })
    };
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    tick(&mut app);
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    {
        let me = app.world().resource::<crate::player::Me>();
        assert_eq!(me.panel.as_ref().map(|p| p.title.as_str()), Some("Play?"));
        assert!(me.pieces.values().any(|p| p.text == "Round 1"), "{:?}", me.pieces);
    }
    app.world_mut().resource_mut::<Focus>().go(Screen::Pause);
    app.world_mut().run_system_once(crate::game::interact).unwrap();
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Pause, "it waits while a menu's open");
    app.world_mut().resource_mut::<Focus>().go(Screen::Playing);
    app.world_mut().run_system_once(crate::game::interact).unwrap();
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Panel);
    let (title, items) = {
        let w = app.world();
        menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), &WorldInfo::default())
    };
    assert_eq!(title, "Play?");
    assert_eq!(items[0].label, "From Test by Tests", "always says whose question it is");
    let acts: Vec<Act> = items.iter().filter_map(|i| if let Kind::Button(a) = &i.kind { Some(a.clone()) } else { None }).collect();
    assert_eq!(acts, vec![Act::Answer(Some(0)), Act::Answer(Some(1)), Act::Answer(None)], "its choices, and Close");
    app.world_mut().resource_mut::<Acts>().0.push(Act::Answer(Some(1)));
    app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Playing);
    assert!(matches!(app.world().resource::<Actions>().0.as_slice(), [(_, Action::Answer { choice: Some(1), .. })]));
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    tick(&mut app);
    assert!(app.world().resource::<Scripts>().vms["test"].log.iter().any(|l| l.starts_with("answer ") && l.ends_with(" 2")), "{:?}", app.world().resource::<Scripts>().vms["test"].log);
}

#[test]
fn sounds_are_made_the_same_every_time_and_creations_play_them() {
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::sound::{material, synth, Material, Play, SOUNDS};
    use crate::transport::Wire;
    home();
    // every sound is there, short, never clipping, and the same each time
    for (name, _) in SOUNDS {
        let v = synth(name);
        assert!(!v.is_empty() && v.len() < crate::sound::RATE as usize * 2, "{name}: {} samples", v.len());
        let peak = v.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt();
        assert!(peak > 0.2 && peak <= 0.8001 && rms <= 0.2501 && v.iter().all(|s| s.is_finite()), "{name} peaks at {peak}, rms {rms}");
        assert_eq!(v, synth(name), "{name} is made the same every time");
    }
    // what blocks sound like, from their names
    let by = |n: &str| material(crate::blocks::by_name(n).unwrap());
    assert_eq!((by("Grass"), by("Stone"), by("Sandstone"), by("Oak log"), by("Oak leaves"), by("Tall grass"), by("Glass"), by("Water")), (Material::Soft, Material::Hard, Material::Hard, Material::Wood, Material::Plant, Material::Plant, Material::Glass, Material::Water));

    // a creation plays them, for those near enough or for one player
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.2")
local sound = require("@potluck/sound@0.1")
world.on("player_joined", function(p)
	sound.play("chime", { at = vector.create(0, 40, 0), caption = "A   bell" })
	sound.play_for(p, "ding", { volume = 3, pitch = 9 })
	sound.play("fanfare")
end)
print(pcall(sound.play, "trumpet") and "trumpet ok" or "no trumpet")
print(#sound.names())
world.after(0.5, function()
	local played = 0
	for _ = 1, 30 do
		if sound.play("pop") then played += 1 end
	end
	print("played " .. played)
end)
"#;
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(1.0, 40.0, 0.0) };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::new(200.0, 40.0, 0.0) };
    scripts.players = vec![ada, bo];
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let vm = &scripts.vms["test"];
    assert_eq!(vm.error, None, "{:?}", vm.log);
    let log = vm.log.join("\n");
    assert!(log.contains("no trumpet") && log.contains(&SOUNDS.len().to_string()), "{log}");
    let heard = scripts.sound_changes();
    let who = |name: &str| -> Vec<u32> { heard.iter().filter(|(_, p)| p.name == name).map(|(id, _)| *id).collect() };
    assert_eq!(who("chime"), vec![7, 7], "only Ada is near the bell, and she hears both creations' joins: {heard:?}");
    let ding = heard.iter().find(|(_, p)| p.name == "ding").map(|(_, p)| p.clone()).unwrap();
    assert_eq!((ding.volume, ding.pitch), (1.0, 2.0), "kept in range");
    assert_eq!(heard.iter().find(|(_, p)| p.name == "chime").unwrap().1.caption.as_deref(), Some("A bell"));
    assert_eq!(who("fanfare"), vec![7, 8, 7, 8], "nowhere in particular: everyone");
    assert!(scripts.sound_changes().is_empty(), "played once");
    // too many at once: the rest are skipped, not an error
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    let log = scripts.vms["test"].log.join("\n");
    let played: usize = log.lines().find_map(|l| l.strip_prefix("played ")).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!((5..=10).contains(&played), "at most a second's worth: {log}");

    // what goes between devices
    let m = Msg::Sound(Play { name: "quack".into(), at: Some([1.0, 2.0, 3.0]), volume: 0.5, pitch: 1.2, caption: None });
    let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
    assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
}

/// A Blockbench model is a body (world 0.11): its cubes are parts, sized 16
/// pixels to a block, coloured from its texture, with head and leg from its
/// groups' names; what can't be a part is said in the log.
#[test]
fn a_blockbench_model_is_a_body() {
    use crate::model::{read, MAX_PARTS};
    home();
    // a red pixel picture, 2 by 2, for a texture
    let png = {
        let mut img = image::RgbaImage::new(2, 2);
        for p in img.pixels_mut() {
            *p = image::Rgba([200, 30, 30, 255]);
        }
        img.put_pixel(1, 1, image::Rgba([10, 10, 200, 255]));
        let mut bytes = std::io::Cursor::new(vec![]);
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())
    };
    let model = format!(
        r#"{{
        "resolution": {{"width": 16, "height": 16}},
        "elements": [
            {{"name": "body", "from": [-4, 2, -4], "to": [4, 10, 4], "uuid": "b", "color": 3,
              "faces": {{"north": {{"uv": [0, 0, 16, 16], "texture": 0}}, "up": {{"uv": [0, 0, 8, 8], "texture": 0}}}}}},
            {{"name": "snout", "from": [-1, 6, -8], "to": [1, 8, -4], "uuid": "s", "rotation": [0, 22.5, 0], "inflate": 0.5, "color": 1}},
            {{"name": "paw", "from": [-3, 0, -3], "to": [-1, 2, -1], "uuid": "p"}},
            {{"name": "tail", "type": "mesh", "uuid": "t"}},
            {{"name": "ghost", "from": [0, 0, 0], "to": [1, 1, 1], "uuid": "g"}}
        ],
        "outliner": [
            "b",
            {{"uuid": "h", "children": ["s"]}},
            {{"name": "Front legs", "children": ["p"]}},
            {{"name": "hidden", "visibility": false, "children": ["g"]}}
        ],
        "groups": [{{"uuid": "h", "name": "Head"}}],
        "textures": [{{"name": "skin", "uv_width": 16, "uv_height": 16, "source": "data:image/png;base64,{png}"}}]
    }}"#
    );
    let (parts, notes) = read("m.bbmodel", &model, 1.0).unwrap();
    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["body", "snout", "paw"], "cubes only, and nothing hidden");
    let (body, snout, paw) = (&parts[0], &parts[1], &parts[2]);
    assert_eq!((body.size, body.at), (Vec3::splat(0.5), Vec3::new(0.0, 0.375, 0.0)), "16 pixels to a block, at its middle");
    assert_eq!(body.color, [200, 30, 30], "the most common color on its faces");
    assert!(snout.head && !snout.leg && paw.leg && !paw.head && !body.head, "head and legs from the groups' names, new and old style");
    assert_eq!(snout.size, Vec3::new(3.0, 3.0, 5.0) / 16.0, "inflate grows it on every side");
    assert_eq!((snout.color, paw.color), ([0xf2, 0xd1, 0x5b], [0x89, 0xc6, 0xe8]), "no texture: its marker color");
    assert!(notes.iter().any(|n| n.contains("1 turned cubes are drawn upright")) && notes.iter().any(|n| n.contains("1 meshes are left out")), "{notes:?}");
    // the body's picture: its faces' rectangles on the texture, 0 to 1 across it
    let (tex, faces) = body.picture.expect("the body has a picture");
    assert_eq!((tex, faces[3], faces[4], faces[0]), (0, Some([0.0, 0.0, 1.0, 1.0]), Some([0.0, 0.0, 0.5, 0.5]), None), "north and up, nothing east");
    assert!(snout.picture.is_none() && paw.picture.is_none(), "no faces, no picture");
    // drawn: only the faces it has, each showing its rectangle as seen from outside
    let mesh = crate::creatures::painted_mesh(Vec3::splat(2.0), &[None, None, None, Some([0.25, 0.5, 0.75, 1.0]), None, None], true);
    let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()).unwrap();
    let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!("no UVs") };
    assert_eq!(pos.len(), 4, "one face");
    // seen from the north (looking south), its top left is east and up
    let top_left = pos.iter().position(|p| p[0] > 0.0 && p[1] > 0.0).unwrap();
    let bottom_right = pos.iter().position(|p| p[0] < 0.0 && p[1] < 0.0).unwrap();
    assert_eq!((uv[top_left], uv[bottom_right]), ([0.25, 0.5], [0.75, 1.0]));
    let (big, _) = read("m.bbmodel", &model, 2.0).unwrap();
    assert_eq!(big[0].size, Vec3::ONE, "scaled");
    // mistakes, in plain words
    assert!(read("m.bbmodel", "{ nope", 1.0).unwrap_err().starts_with("m.bbmodel isn't a Blockbench model"));
    assert!(read("m.bbmodel", "{}", 1.0).unwrap_err().contains("has no cubes"));
    assert!(read("m.bbmodel", r#"{"elements": [{"type": "mesh"}]}"#, 1.0).unwrap_err().contains("no cubes in it to make a body"));
    let many: Vec<String> = (0..70).map(|i| format!(r#"{{"name": "c{i}", "from": [0, 0, 0], "to": [1, 1, 1]}}"#)).collect();
    let (parts, notes) = read("m.bbmodel", &format!(r#"{{"elements": [{}]}}"#, many.join(",")), 1.0).unwrap();
    assert!(parts.len() == MAX_PARTS && notes.iter().any(|n| n.contains("6 are left out")), "{notes:?}");

    // in a creation: body = "file" is short for world.model, and code can change the parts first
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let mut c = creation(
        r##"
local world = require("@potluck/world@0.11")
local body = world.model("models/m.bbmodel")
body[1].color = "#00ff00"
world.creature { name = "Changed", count = 1, home = "paddock", body = body }
world.creature { name = "Plain", count = 1, home = "paddock", body = "models/m.bbmodel" }
for _, bad in { "models/none.bbmodel", "main.luau" } do
    local ok, err = pcall(world.model, bad)
    print(err)
end
"##,
    );
    c.files.insert("models/m.bbmodel".into(), model.clone());
    scripts.start(&c, &mut herd).unwrap();
    let mut voxels = world();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let of = |kind: &str| herd.bodies.values().find(|b| b.kind == kind).unwrap_or_else(|| panic!("a {kind}"));
    let (changed, plain) = (of("Changed"), of("Plain"));
    assert_eq!(plain.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["body", "snout", "paw"]);
    assert!(plain.parts[1].head && plain.parts[2].leg && (plain.parts[0].color[0] - 200.0 / 255.0).abs() < 0.01, "{:?}", plain.parts);
    assert!(changed.parts[0].color[1] > 0.99 && changed.parts[0].color[0] < 0.01, "the code's color: {:?}", changed.parts[0].color);
    // the picture goes with the part, with how far the code moved its colour
    let pic = plain.parts[0].paint.as_ref().expect("a model's part keeps its picture");
    assert_eq!((pic.file.as_str(), pic.texture, pic.stamp, pic.faces[3]), ("models/m.bbmodel", 0, crate::model::stamp(&model), Some([0.0, 0.0, 1.0, 1.0])));
    assert!(pic.tint.iter().all(|t| (t - 1.0).abs() < 0.01), "as the model has it: {:?}", pic.tint);
    let tint = changed.parts[0].paint.as_ref().unwrap().tint;
    assert!(tint[0] < 0.01 && tint[1] == 4.0 && tint[2] < 0.01, "red to green: {tint:?}");
    assert!(plain.parts[1].paint.is_none());
    // and between games, as part of a body's look
    let json = serde_json::to_string(&plain.parts).unwrap();
    assert_eq!(serde_json::from_str::<Vec<creatures::Part>>(&json).unwrap(), plain.parts);
    assert!(!serde_json::to_string(&plain.parts[1]).unwrap().contains("paint"), "nothing extra for a part with no picture");
    let log = scripts.vms["test"].log.join("\n");
    assert!(log.contains("drawn upright"), "notes go to the log: {log}");
    assert!(log.contains("there's no file called models/none.bbmodel") && log.contains("reads Blockbench models (.bbmodel), not main.luau"), "{log}");
}

/// sound 0.2: a creation's own sounds, made from numbers in its
/// potluck.toml, the same on every game; played by name before the game's,
/// by behaviours too; and mistakes in them say what's wrong.
#[test]
fn a_creation_makes_sounds_of_its_own() {
    use crate::sound::{make_own, note, own_recipe, recipe, Own, OWN_LONGEST, RATE, SOUNDS};
    home();
    let sounds = r#"
[sounds.moo]
wave = "saw"
pitch = [220, 160]
length = 0.9
attack = 0.08
wobble = [5, 12]
pulse = [7, 0.3]
lowpass = 1600

[[sounds.moo.layers]]
wave = "noise"
pitch = 900
length = 0.3
at = 0.05
gain = 0.3

[sounds.tada]
wave = "square"
notes = ["C5", "E5", "G5", "-", "C6"]
each = 0.12

[sounds.quack]
caption = "A duck of its own"
wave = "triangle"
pitch = 300
length = 9
"#;
    let with = |toml: &str, code: &str| {
        let mut c = creation(code);
        let text = format!("{}\n[needs]\nsound = \"0.2\"\n{toml}", c.files["potluck.toml"]);
        c.manifest = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        c.files.insert("potluck.toml".into(), text);
        c
    };
    // notes by name
    assert_eq!(note("A4"), Some(440.0));
    assert!((note("C5").unwrap() - 523.25).abs() < 0.01 && (note("F#4").unwrap() - 369.99).abs() < 0.01 && (note("Bb3").unwrap() - 233.08).abs() < 0.01);
    assert_eq!((note("-"), note("H2"), note("C12")), (Some(0.0), None, None));

    // they're made the same every time, as loud as the game's, never too long
    let c = with(sounds, "");
    for (name, v) in &c.manifest.sounds {
        let r = recipe(name, v).unwrap();
        let key = format!("test/{name}");
        let s = make_own(&r, &key);
        let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(!s.is_empty() && s.len() <= (OWN_LONGEST * RATE as f32) as usize && peak > 0.2 && peak <= 0.8001 && s.iter().all(|x| x.is_finite()), "{name}: {} samples, peak {peak}", s.len());
        assert_eq!(s, make_own(&r, &key), "{name} is the same every time");
    }
    let tada = recipe("tada", &c.manifest.sounds["tada"]).unwrap();
    assert_eq!((tada.caption.as_str(), tada.layer.notes.len()), ("Tada", 5), "its caption is its name when it gives none");
    assert!((make_own(&tada, "test/tada").len() as f32 / RATE as f32 - 0.6).abs() < 0.01, "five notes of 0.12 s");
    assert_eq!(recipe("quack", &c.manifest.sounds["quack"]).unwrap().layer.length, OWN_LONGEST, "too long is brought down to the most");
    // they're kept through a remix, which writes potluck.toml again
    let again: Manifest = toml::from_str(&toml::to_string_pretty(&c.manifest).unwrap()).unwrap();
    assert_eq!(again.sounds, c.manifest.sounds);

    // played by name, its own first, as "creation/name" with its caption
    let code = r##"
local world = require("@potluck/world@0.10")
local sound = require("@potluck/sound@0.2")
local Cow = world.creature {
	name = "Cow", count = 1, home = "paddock",
	behaviors = { wander = false, chatter = { "Moo." }, sound = "moo" },
	body = { { "body", size = { 1, 1, 1.4 }, at = { 0, 0.6, 0 }, color = "#ffffff" } },
}
world.on("player_joined", function(p)
	sound.play("moo", { at = vector.create(0, 40, 0) })
	sound.play_for(p, "tada")
	sound.play("quack")
	sound.play("chime", { caption = "Ding dong" })
end)
local names = sound.names()
print(names[1] .. " " .. names[2] .. " " .. names[3] .. " " .. #names)
print(pcall(sound.play, "trumpet"))
"##;
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(1.0, 40.0, 0.0) }];
    scripts.start(&with(sounds, code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let vm = &scripts.vms["test"];
    assert_eq!(vm.error, None, "{:?}", vm.log);
    let log = vm.log.join("\n");
    assert!(log.contains(&format!("moo quack tada {}", 3 + SOUNDS.len())), "its own first: {log}");
    assert!(log.contains("false") && log.contains("[sounds.trumpet]"), "an unknown sound says where to make one: {log}");
    let heard: Vec<(String, Option<String>)> = scripts.sound_changes().into_iter().map(|(_, p)| (p.name, p.caption)).collect();
    let says = |n: &str, c: Option<&str>| (n.to_string(), c.map(String::from));
    for want in [says("test/moo", Some("Moo")), says("test/tada", Some("Tada")), says("test/quack", Some("A duck of its own")), says("chime", Some("Ding dong"))] {
        assert!(heard.contains(&want), "{want:?} in {heard:?}");
    }
    // behaviours make them too, heard by whoever's near the cow
    let cow = herd.bodies.values().find(|b| b.creation == "test").unwrap();
    let (cow, by) = (cow.id, cow.pos);
    scripts.players[0].pos = by + Vec3::new(1.5, 0.0, 0.0);
    let ada = scripts.players[0].clone();
    scripts.event(&mut voxels, &mut herd, cow, "used", &ada);
    assert!(scripts.sound_changes().iter().any(|(_, p)| p.name == "test/moo" && p.caption.as_deref() == Some("Moo")), "the cow moos when it's patted");

    // every game makes them from the library, as they are now
    let mut lib = Library::default();
    let mut c = with(sounds, code);
    lib.list.insert("test".into(), c.clone());
    let moo = own_recipe(&lib, "test/moo").expect("the cow's moo");
    assert_eq!(moo.layers.len(), 1);
    assert!(own_recipe(&lib, "test/nope").is_none() && own_recipe(&lib, "chime").is_none() && own_recipe(&lib, "other/moo").is_none());
    c.manifest.sounds.insert("moo".into(), serde_json::json!({ "wave": "sine", "pitch": 300 }));
    lib.list.insert("test".into(), c);
    assert_ne!(own_recipe(&lib, "test/moo").unwrap(), moo, "a changed recipe is made again");
    assert!(Own::of("test", &BTreeMap::new()).unwrap().resolve("moo").is_none());

    // mistakes say what's wrong, and it doesn't start
    let too_many: String = (0..17).map(|i| format!("[sounds.s{i}]\npitch = 300\n")).collect();
    for (bad, says) in [
        ("[sounds.moo]\npiitch = 200\n", "there's no \"piitch\""),
        ("[sounds.moo]\nwave = \"hum\"\n", "wave is one of sine, triangle, saw, square, noise, voice, click"),
        ("[sounds.moo]\npitch = \"high\"\n", "pitch is a number of Hz, or up to 8"),
        ("[sounds.moo]\nnotes = [\"H2\"]\n", "notes are names like"),
        ("[sounds.Moo]\npitch = 200\n", "lowercase letters"),
        ("[sounds.moo]\n[[sounds.moo.layers]]\ncaption = \"no\"\n", "sounds.moo.layers[1]: there's no \"caption\""),
        (too_many.as_str(), "16 sounds of its own at most"),
    ] {
        let mut herd = Herd::default();
        let mut scripts = Scripts::default();
        let e = scripts.start(&with(bad, BOX), &mut herd).err().unwrap_or_default();
        assert!(e.contains(says), "{bad}: {e}");
    }
    let mut herd = Herd::default();
    let e = Scripts::default().start(&with("", &BOX.replace("count = 1,", "count = 1, behaviors = { sound = \"moo\" },")), &mut herd).err().unwrap_or_default();
    assert!(e.contains("no sound called \"moo\""), "{e}");
}

/// Writes every sound as a WAV to listen to, and all of them in a row:
/// `POTLUCK_SOUNDS=DIR cargo test --workspace -- --ignored write_the_sounds`.
#[test]
#[ignore]
fn write_the_sounds() {
    let dir = std::path::PathBuf::from(std::env::var("POTLUCK_SOUNDS").expect("POTLUCK_SOUNDS=DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = |samples: &[f32]| {
        let mut b = Vec::with_capacity(44 + samples.len() * 2);
        let rate = crate::sound::RATE;
        let data = samples.len() as u32 * 2;
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data.to_le_bytes());
        for s in samples {
            b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        b
    };
    let mut all = vec![];
    for (name, _) in crate::sound::SOUNDS {
        let v = crate::sound::synth(name);
        std::fs::write(dir.join(format!("{name}.wav")), wav(&v)).unwrap();
        all.extend_from_slice(&v);
        all.extend(std::iter::repeat_n(0.0, crate::sound::RATE as usize / 3));
    }
    // and the base creations' own
    home();
    for c in Library::load().list.values().filter(|c| c.origin == Origin::Base) {
        for (name, v) in &c.manifest.sounds {
            let key = format!("{}/{name}", c.id);
            let s = crate::sound::make_own(&crate::sound::recipe(name, v).unwrap(), &key);
            std::fs::write(dir.join(format!("{}-{name}.wav", c.id)), wav(&s)).unwrap();
            all.extend_from_slice(&s);
            all.extend(std::iter::repeat_n(0.0, crate::sound::RATE as usize / 3));
        }
    }
    std::fs::write(dir.join("all.wav"), wav(&all)).unwrap();
}

#[test]
fn lows_sky_meets_the_fog_and_burns_toward_a_low_sun() {
    use crate::render::{dome, fog_colour, sun_now, Clock};
    // recoloured as the sun moves, like the clouds
    assert!(dome::mesh().asset_usage.contains(bevy::asset::RenderAssetUsages::MAIN_WORLD));
    let (sun, day, low) = sun_now(&Clock { time: 0.735, running: false, here: None });
    let flat = Vec3::new(sun.x, 0.0, sun.z).normalize();
    // at the horizon away from the sun it's the fog the far hills fade into
    let away = dome::colour(-flat, sun, day, low);
    assert!((away - fog_colour(day, low)).length() < 0.02, "{away} against the fog's {}", fog_colour(day, low));
    // just over the horizon toward the sun it's gold, overhead it's blue
    let toward = dome::colour((flat + Vec3::Y * 0.08).normalize(), sun, day, low);
    // under the horizon it's the fog's colour all round, as the far sea is,
    // so where the sea stops at the dome there's no line
    assert!((dome::colour((flat - Vec3::Y * 0.03).normalize(), sun, day, low) - fog_colour(day, low)).length() < 0.02);
    assert!(toward.x > away.x + 0.15 && toward.x > toward.z + 0.3, "sunset {toward}");
    let up = dome::colour(Vec3::Y, sun, day, low);
    assert!(up.z > up.x + 0.2, "overhead {up}");
    // and at night it's dark everywhere
    let (sun, day, low) = sun_now(&Clock { time: 0.95, running: false, here: None });
    for d in [Vec3::Y, Vec3::X, -Vec3::X, Vec3::Z] {
        assert!(dome::colour(d, sun, day, low).max_element() < 0.12);
    }
}

#[test]
fn a_creation_talks_to_its_client_half_on_each_players_game() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::game::{Action, Actions};
    use crate::halves::Halves;
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::script::{Note, Piece};
    use crate::settings::Settings;
    use crate::ui::WorldInfo;
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let main = r#"
local net = require("@potluck/net@0.1")
net.on("hello", function(p, v)
	print("hello from " .. p.name .. " " .. tostring(v.n))
	net.send(p, "hi", { n = v.n + 1, at = vector.create(1, 2, 3), list = { "a", "b" } })
end)
net.on("spam", function(p) print("spam " .. p.name) end)
print(pcall(net.send, nil, "", 1) and "empty ok" or "no empty topic")
print(pcall(net.send, nil, "big", string.rep("x", 5000)) and "big ok" or "no big")
print(pcall(net.send, nil, "fn", function() end) and "fn ok" or "no fn")
print(pcall(net.me) and "me ok" or "no me")
local sent = 0
for i = 1, 40 do
	if net.send(nil, "all", i) then sent += 1 end
end
print("sent " .. sent)
"#;
    let client = r#"
local net = require("@potluck/net@0.1")
local ui = require("@potluck/ui@0.1")
local sound = require("@potluck/sound@0.1")
local world = require("@potluck/world@0.2")
local me = net.me()
print("I am " .. me.name)
print(pcall(world.set_block, vector.create(0, 0, 0), "stone") and "set ok" or "no set_block")
print(pcall(require, "@potluck/store@0.1") and "store ok" or "no store")
print(pcall(ui.show, 99, "x", "y") and "others ok" or "not for others")
print(pcall(ui.ask, me, { text = "?" }, function() end) and "ask ok" or "no ask")
net.on("hi", function(v)
	ui.show(nil, "hi", "hi " .. v.n .. " " .. v.list[2] .. " " .. v.at.y, { at = "bottom" })
	sound.play("ding", { at = v.at })
end)
local got = 0
net.on("all", function() got += 1 end)
net.on("boom", function() error("oops") end)
world.every(0.5, function() ui.show(me, "got", "got " .. got .. " at " .. string.format("%.2f", world.time())) end)
net.send("hello", { n = 1 })
for i = 1, 15 do net.send("spam") end
"#;
    let mut c = creation(main);
    c.files.insert("client.luau".into(), client.into());
    c.manifest.client = Some("client.luau".into());
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(0.0, 40.0, 0.0) };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::new(2.0, 40.0, 0.0) };
    scripts.players = vec![ada.clone(), bo.clone()];
    scripts.start(&c, &mut herd).unwrap();
    let log = |s: &Scripts| s.vms["test"].log.join("\n");
    for want in ["no empty topic", "no big", "no fn", "no me", "sent 30"] {
        assert!(log(&scripts).contains(want), "{want}: {}", log(&scripts));
    }

    // each player's game runs its own half, which says hello
    let mut lib = Library::default();
    lib.list.insert("test".into(), c.clone());
    lib.running.push("test".into());
    lib.world = 1;
    let mut halves = [Halves::default(), Halves::default()];
    for (h, p) in halves.iter_mut().zip([&ada, &bo]) {
        h.sync(Some(&lib), p, None, true);
        assert_eq!(h.list["test"].error, None);
    }
    let out = halves[0].take();
    let l = halves[0].list["test"].log.join("\n");
    for want in ["I am Ada", "no set_block", "no store", "not for others", "no ask"] {
        assert!(l.contains(want), "{want}: {l}");
    }
    assert_eq!(out.notes.len(), 10, "ten a second from a half");
    assert_eq!(out.notes[0], Note { creation: "test".into(), topic: "hello".into(), value: serde_json::json!({ "n": 1 }) });
    for n in out.notes {
        scripts.hear(7, n);
    }
    // the host holds each player to the same: an eleventh is dropped
    scripts.hear(7, Note { creation: "test".into(), topic: "spam".into(), value: serde_json::Value::Null });
    for n in halves[1].take().notes.into_iter().take(1) {
        scripts.hear(8, n);
    }
    scripts.hear(8, Note { creation: "nobody".into(), topic: "hello".into(), value: serde_json::Value::Null });
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let l = log(&scripts);
    assert!(l.contains("hello from Ada 1") && l.contains("hello from Bo 1"), "{l}");
    assert_eq!(l.matches("spam Ada").count(), 9, "{l}");

    // what the creation sent goes to whoever it was for
    let notes = scripts.net_changes(&[7, 8]);
    let for_ada: Vec<Note> = notes.iter().filter(|(p, _)| *p == 7).map(|(_, n)| n.clone()).collect();
    assert_eq!(for_ada.iter().filter(|n| n.topic == "all").count(), 30);
    assert_eq!(for_ada.iter().filter(|n| n.topic == "hi").count(), 1);
    assert_eq!(notes.iter().filter(|(p, _)| *p == 8).count(), 31);
    assert!(scripts.net_changes(&[7, 8]).is_empty(), "sent once");
    halves[0].frame(0.1, &ada, for_ada, None);
    halves[0].frame(0.45, &ada, vec![], None);
    let out = halves[0].take();
    let piece = |text: &str, at: &str| Some(Piece { text: text.into(), at: at.into(), meter: None, icon: None, food: None });
    assert!(out.pieces.contains(&("test".into(), "hi".into(), piece("hi 2 b 2", "bottom"))), "{:?}", out.pieces);
    assert!(out.pieces.contains(&("test".into(), "got".into(), piece("got 30 at 0.55", "right"))), "its own clock: {:?}", out.pieces);
    assert_eq!(out.sounds.len(), 1);
    assert_eq!((out.sounds[0].name.as_str(), out.sounds[0].at), ("ding", Some([1.0, 2.0, 3.0])));

    // a new version starts it afresh, and takes its lines off the screen
    let mut c2 = c.clone();
    c2.files.insert("client.luau".into(), format!("{client}\nprint(\"again\")"));
    lib.list.insert("test".into(), c2.clone());
    halves[0].sync(Some(&lib), &ada, None, true);
    let out = halves[0].take();
    assert!(out.pieces.contains(&("test".into(), "hi".into(), None)) && out.pieces.contains(&("test".into(), "got".into(), None)), "{:?}", out.pieces);
    assert!(halves[0].list["test"].log.join("\n").contains("again"));
    // so does a new world
    lib.world = 2;
    halves[0].sync(Some(&lib), &ada, None, true);
    assert_eq!(halves[0].take().notes.len(), 10, "a new half says hello again");

    // a half that fails stops and says why; one that never stops is stopped
    halves[0].frame(0.1, &ada, vec![Note { creation: "test".into(), topic: "boom".into(), value: serde_json::Value::Null }], None);
    assert!(halves[0].list["test"].error.as_deref().unwrap_or("").contains("oops"), "{:?}", halves[0].list["test"].error);
    let mut c3 = c.clone();
    c3.files.insert("client.luau".into(), "while true do end".into());
    lib.list.insert("test".into(), c3);
    halves[0].sync(Some(&lib), &ada, None, true);
    assert!(halves[0].list["test"].error.as_deref().unwrap_or("").contains("too long"));
    // and leaving the world stops them all
    halves[1].sync(None, &bo, None, true);
    assert!(halves[1].list.is_empty());

    // what goes between devices
    let n = Note { creation: "test".into(), topic: "hi".into(), value: serde_json::json!({ "n": 2, "at": { "__vector": [1.0, 2.0, 3.0] } }) };
    for m in [Msg::Net(n.clone()), Msg::Act(Action::Net(n.clone()))] {
        let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
    }

    // on the host's own game: the half's hello reaches the creation, and its answer the screen
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { name: "Cy".into(), ..default() }).insert_resource(crate::player::Me::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    {
        let mut lib = app.world_mut().resource_mut::<Library>();
        lib.list.insert("test".into(), c.clone());
        lib.running = vec!["test".into()];
    }
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let mut herd = w.resource_mut::<Herd>();
        s.start(&c, &mut herd).unwrap();
    });
    app.world_mut().run_system_once(crate::halves::run).unwrap();
    assert!(app.world().resource::<Actions>().0.iter().any(|(_, a)| matches!(a, Action::Net(n) if n.topic == "hello")));
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        w.resource_scope(|w, mut v: Mut<Voxels>| {
            let mut h = w.resource_mut::<Herd>();
            s.tick(&mut v, &mut h, 0.2);
        })
    });
    assert!(app.world().resource::<Scripts>().vms["test"].log.join("\n").contains("hello from Cy 1"));
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    app.world_mut().run_system_once(crate::halves::run).unwrap();
    let me = app.world().resource::<crate::player::Me>();
    assert_eq!(me.pieces.get(&("test".to_string(), "hi".to_string())).map(|p| p.text.as_str()), Some("hi 2 b 2"), "{:?}", me.pieces);
}

#[test]
fn the_rodeo_rams_clock_runs_on_the_riders_game() {
    use crate::halves::Halves;
    home();
    let lib = Library::load();
    let ram = lib.list["rodeo-ram"].clone();
    assert_eq!(ram.manifest.client.as_deref(), Some("client.luau"));
    let mut mine = Library::default();
    mine.list.insert(ram.id.clone(), ram.clone());
    mine.running.push(ram.id.clone());
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO };
    let mut h = Halves::default();
    h.sync(Some(&mine), &ada, None, true);
    assert_eq!(h.list["rodeo-ram"].error, None);
    let note = |topic: &str, value: serde_json::Value| crate::script::Note { creation: "rodeo-ram".into(), topic: topic.into(), value };
    h.frame(0.05, &ada, vec![note("ride", serde_json::json!({ "best": 1.0 }))], None);
    for _ in 0..12 {
        h.frame(0.1, &ada, vec![], None);
    }
    let out = h.take();
    let last = out.pieces.iter().rev().find(|p| p.1 == "ride").and_then(|p| p.2.clone()).expect("a clock");
    assert!(last.text.starts_with("Riding 1.") && last.text.contains("past the record"), "{}", last.text);
    assert_eq!(out.sounds.iter().filter(|s| s.name == "sparkle").count(), 1, "once, as it passes");
    h.frame(0.1, &ada, vec![note("done", serde_json::json!({ "time": 1.3, "record": true }))], None);
    let out = h.take();
    assert_eq!(out.pieces.last().and_then(|p| p.2.clone()).map(|p| p.text), Some("You rode 1.3 s, the longest yet!".into()));
    for _ in 0..41 {
        h.frame(0.1, &ada, vec![], None);
    }
    assert_eq!(h.take().pieces.last().map(|p| p.2.clone()), Some(None), "gone after a while");
    assert_eq!(h.list["rodeo-ram"].error, None);
}

#[test]
fn the_balloon_shows_its_rider_how_high_they_are() {
    use crate::halves::{Halves, Seen};
    home();
    let lib = Library::load();
    let balloon = lib.list["balloon"].clone();
    assert_eq!(balloon.manifest.client.as_deref(), Some("client.luau"));
    let mut mine = Library::default();
    mine.list.insert(balloon.id.clone(), balloon.clone());
    mine.running.push(balloon.id.clone());
    let mut voxels = world();
    let (x, z) = (20, 20);
    let ground = voxels.top(x, z);
    voxels.set(IVec3::new(x, ground, z), crate::blocks::SAND);
    let at = |up: f32| PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(x as f32 + 0.5, ground as f32 + 1.0 + up, z as f32 + 0.5) };
    let seen = |p: &PlayerInfo| Seen { voxels: &voxels, players: vec![p.clone()], look: Vec3::NEG_Z, aim: None };
    let mut h = Halves::default();
    h.sync(Some(&mine), &at(0.0), Some(&seen(&at(0.0))), true);
    assert_eq!(h.list["balloon"].error, None, "{:?}", h.list["balloon"].log);
    let out = h.take();
    assert!(out.notes.iter().any(|n| n.topic == "hello"), "it asks whether it's aboard: {:?}", out.notes);
    let note = |on: bool| crate::script::Note { creation: "balloon".into(), topic: "aboard".into(), value: serde_json::json!(on) };
    let mut line = String::new();
    for (i, up) in [0.0, 3.0, 8.0, 12.2].into_iter().enumerate() {
        let notes = if i == 0 { vec![note(true)] } else { vec![] };
        h.frame(0.2, &at(up), notes, Some(&seen(&at(up))));
        if let Some(l) = h.take().pieces.iter().rev().find(|p| p.1 == "height").and_then(|p| p.2.clone()) {
            line = l.text;
        }
    }
    assert_eq!(line, "12 m up, rising · over sand");
    h.frame(0.2, &at(4.0), vec![note(false)], Some(&seen(&at(4.0))));
    assert_eq!(h.take().pieces.iter().rev().find(|p| p.1 == "height").map(|p| p.2.clone()), Some(None), "gone once they're out");
    assert_eq!(h.list["balloon"].error, None);
}

#[test]
fn creations_give_and_take_what_survival_players_carry() {
    use crate::blocks::{by_name, PLANKS, SAND, STONE};
    use crate::game::Action;
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::player::Me;
    home();
    let log_id = by_name("Oak log").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.3")
world.after(0.1, function()
	local p = world.pockets(7)
	print("ada logs " .. tostring(p["Oak log"]) .. " sand " .. tostring(p.Sand))
	print("ada has " .. world.has(7, "oak log"))
	print("take 2 " .. tostring(world.take(7, "Oak log", 2)))
	print("take 5 " .. tostring(world.take(7, "Oak log", 5)))
	print("give " .. world.give(7, "Planks", 8))
	print("bo " .. tostring(world.pockets(8)) .. " " .. tostring(world.has(8, "Stone") == math.huge) .. " " .. tostring(world.take(8, "Stone", 64)) .. " " .. world.give(8, "Glass", 3))
	print("cy " .. tostring(next(world.pockets(9)) == nil) .. " " .. world.has(9, "Stone") .. " " .. tostring(world.take(9, "Stone")) .. " " .. world.give(9, "Stone"))
	print(pcall(world.give, 7, "Bedrock") and "bedrock ok" or "no bedrock")
	print(pcall(world.give, 7, "Water") and "water ok" or "no water")
	print(pcall(world.give, 7, "Planks", 65) and "65 ok" or "no 65")
	print(pcall(world.give, 7, "Planks", 1.5) and "half ok" or "no half")
	print(pcall(world.has, 7, "Unobtainium") and "unob ok" or "no unob")
	for _, b in { "Stone", "Dirt", "Glass", "Hay", "Snow", "Gravel" } do
		world.give(7, b)
	end
	print("tenth " .. world.give(7, "Lantern") .. " more " .. world.give(7, "Stone", 3))
	-- a pickaxe comes one to a slot, and they fill the rest
	local picks = 0
	for _ = 1, 40 do
		picks += world.give(7, "Wooden pickaxe")
	end
	print("picks " .. picks .. " then " .. world.give(7, "Stone", 64) .. " stone and " .. world.give(7, "Cobblestone") .. " cobble")
end)
"#;
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO };
    let cy = PlayerInfo { id: 9, name: "Cy".into(), pos: Vec3::ZERO };
    scripts.players = vec![ada.clone(), bo.clone(), cy.clone()];
    scripts.carry(7, true, &[(log_id, 3), (SAND, 2)], 0);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    let l = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{l}");
    for want in [
        "ada logs 3 sand 2",
        "ada has 3",
        "take 2 true",
        "take 5 false",
        "give 8",
        "bo nil true true 3",
        "cy true 0 false 0",
        "no bedrock",
        "no water",
        "no 65",
        "no half",
        "no unob",
        "tenth 1 more 3",
        "picks 26 then 64 stone and 0 cobble",
    ] {
        assert!(l.contains(want), "{want}: {l}");
    }
    // the changes go to Ada alone, once
    let changes = scripts.pocket_changes();
    assert_eq!(changes.len(), 1, "{changes:?}");
    let (pid, seq, list) = changes[0].clone();
    assert_eq!((pid, seq), (7, 1));
    let t = |b: crate::blocks::BlockId| crate::items::of_block(b);
    assert_eq!(&list[..3], &[(t(log_id), -2), (t(PLANKS), 8), (t(STONE), 1)]);
    assert!(scripts.pocket_changes().is_empty());
    // a report from before they arrived changes nothing
    scripts.carry(7, true, &[(log_id, 3), (SAND, 2)], 0);
    assert_eq!(scripts.shared.lock().unwrap().pockets[&7].count(t(log_id)), 1);

    // on Ada's game: the pockets take them, as the host worked out, and say so next time
    let mut me = Me::default();
    me.pockets.0[0] = crate::items::Slot { thing: t(log_id), count: 3 };
    me.pockets.0[1] = crate::items::Slot { thing: t(SAND), count: 2 };
    me.change_pockets(&list);
    me.pockets_seen = seq;
    let carried = me.carried();
    let pick = crate::items::WOODEN_PICKAXE;
    assert!(carried.contains(&(t(log_id), 1)) && carried.contains(&(t(PLANKS), 8)) && carried.contains(&(t(STONE), 68)) && carried.contains(&(t(SAND), 2)) && carried.contains(&(pick, 26)), "{carried:?}");
    assert_eq!(me.pockets.filled(), scripts.shared.lock().unwrap().pockets[&7].slots.filled(), "slot for slot as the host has them");
    assert_eq!((me.pockets.room_for(pick), me.pockets.room_for(t(crate::blocks::COBBLE)), me.pockets.room_for(t(STONE))), (0, 0, 31), "full, but for more stone");
    me.change_pockets(&[(t(SAND), -5)]);
    assert!(!me.carried().iter().any(|c| c.0 == t(SAND)), "never fewer than none");
    scripts.set_pockets(7, true, &me.pockets.filled(), me.pockets_seen, None);
    assert_eq!(scripts.shared.lock().unwrap().pockets[&7].count(t(SAND)), 0, "an up to date report counts");

    // Ada goes, and what she carried with her
    scripts.players = vec![bo.clone(), cy.clone()];
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert!(!scripts.shared.lock().unwrap().pockets.contains_key(&7));

    // on the host's own game: the hotbar reports itself, and a gift lands in it
    {
        use bevy::ecs::system::RunSystemOnce;
        use crate::settings::Settings;
        use crate::ui::WorldInfo;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::sim(&mut app, crate::SEED);
        let mut me = Me::default();
        me.pockets.0[0] = crate::items::Slot { thing: t(log_id), count: 2 };
        app.insert_resource(Settings { survival: true, ..default() }).insert_resource(me);
        app.world_mut().resource_mut::<WorldInfo>().in_world = true;
        let gift = creation("local world = require(\"@potluck/world@0.3\")\nworld.after(0.1, function() for _, p in world.players() do world.give(p, \"Lantern\", world.has(p, \"Oak log\")) end end)");
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            let mut herd = w.resource_mut::<Herd>();
            s.start(&gift, &mut herd).unwrap();
        });
        app.world_mut().run_system_once(crate::player::report_pockets).unwrap();
        app.world_mut().run_system_once(crate::game::host_step).unwrap();
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            w.resource_scope(|w, mut v: Mut<Voxels>| {
                let mut h = w.resource_mut::<Herd>();
                s.tick(&mut v, &mut h, 0.2);
            })
        });
        app.world_mut().run_system_once(crate::game::host_step).unwrap();
        let me = app.world().resource::<Me>();
        assert!(me.carried().contains(&(t(crate::blocks::LANTERN), 2)), "{:?}", me.carried());
        assert_eq!(me.pockets_seen, 1);
    }

    // what goes between devices
    for m in [Msg::Pockets { seq: 2, changes: vec![(t(PLANKS), 4), (pick, -1)] }, Msg::Act(Action::Pockets { survival: true, slots: vec![(0, t(PLANKS), 4), (35, pick, 1)], seen: 2 })] {
        let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
    }
}

#[test]
fn villagers_trade_what_survival_players_gathered() {
    use crate::blocks::{by_name, PLANKS};
    home();
    let lib = Library::load();
    let villagers = lib.list["villagers"].clone();
    let log_id = by_name("Oak log").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO };
    scripts.players = vec![ada.clone(), bo.clone()];
    scripts.carry(7, true, &[(log_id, 2)], 0);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&villagers, &mut herd).unwrap();
    // the Green's folk come out a moment after the world starts
    run(&mut scripts, &mut voxels, &mut herd, 2.5);
    let rowan = herd.bodies.values().find(|b| b.kind == "Carpenter").map(|b| b.id).expect("Rowan's on the Green");
    assert!(herd.bodies.values().any(|b| b.kind == "Mason"), "and Ivy");
    let asked = |scripts: &mut Scripts, pid: u32| scripts.shared.lock().unwrap().ui.panels.get(&pid).and_then(|q| q.front().cloned());
    scripts.event(&mut voxels, &mut herd, rowan, "used", &ada);
    let panel = asked(&mut scripts, 7).expect("Rowan asks what to make");
    assert_eq!(panel.choices[0], "4 Planks for 1 Oak log", "{:?}", panel.choices);
    assert_eq!(panel.choices[1], "1 bead for 8 Oak log", "{:?}", panel.choices);
    // what a new face is offered: a stranger's four trades
    assert_eq!(panel.choices.len(), 4);
    scripts.answer(7, panel.ask, Some(0));
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!((scripts.carried(7, log_id), scripts.carried(7, PLANKS)), (1, 4));
    // she asks again after a trade, and one she can't pay for takes nothing
    let panel = asked(&mut scripts, 7).expect("Rowan asks again");
    scripts.answer(7, panel.ask, Some(1));
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!(scripts.carried(7, log_id), 1);
    let panel = asked(&mut scripts, 7).unwrap();
    assert!(panel.text.starts_with("You'll need 8 Oak log"), "{}", panel.text);
    scripts.answer(7, panel.ask, None);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert!(herd.bodies[&rowan].says.as_ref().is_some_and(|s| s.0.contains("Come back any time")), "{:?}", herd.bodies[&rowan].says);
    // in creative, there's nothing to trade for
    scripts.event(&mut voxels, &mut herd, rowan, "used", &bo);
    let panel = asked(&mut scripts, 8).unwrap();
    assert!(panel.text.contains("creative"), "{}", panel.text);
    assert_eq!(scripts.vms["villagers"].error, None);
}

#[test]
fn creations_know_the_time_of_day_find_lights_and_hurt_survival_players() {
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::player::{Me, MAX_HEALTH};
    home();
    let lantern = crate::blocks::by_name("Lantern").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    // a lantern in the open, far from the Green
    let (x, z) = (world::GREEN.x as i32 + 70, world::GREEN.z as i32 - 40);
    let y = voxels.top(x, z) + 1;
    voxels.set(IVec3::new(x, y, z), lantern);
    let code = format!(
        r#"
local world = require("@potluck/world@0.4")
print(string.format("start %.2f", world.daytime()))
world.after(0.1, function()
	print(string.format("time %.2f light %.2f", world.daytime(), world.daylight()))
	local l = world.find_light(vector.create({x}, {y} + 3, {z}), 5)
	print("found " .. tostring(l and l.x) .. " " .. tostring(l and l.y))
	print("too far " .. tostring(world.find_light(vector.create({x} + 9, {y}, {z}), 6)))
	print("hurt " .. tostring(world.hurt(7, 3)) .. " " .. tostring(world.heal(7, 1)) .. " " .. tostring(world.hurt(7, 500)))
	print("creative " .. tostring(world.hurt(8, 3)) .. " unknown " .. tostring(world.hurt(9, 3)))
	print(pcall(world.hurt, 7, -1) and "less ok" or "no less")
	print(pcall(world.heal, 7, 0/0) and "nan ok" or "no nan")
end)
"#
    );
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&creation(&code), &mut herd).unwrap();
    scripts.set_day(1.0); // midnight
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    let l = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{l}");
    for want in [
        "start 0.34",
        "time 0.00 light 0.00",
        &format!("found {} {}", x as f32 + 0.5, y as f32 + 0.5),
        "too far nil",
        "hurt true true true",
        "creative false unknown false",
        "no less",
        "no nan",
    ] {
        assert!(l.contains(want), "{want}: {l}");
    }
    // one change for Ada: three, back one, and at most a whole bar
    assert_eq!(scripts.health_changes(), vec![(7, -3.0 + 1.0 - MAX_HEALTH, 0.0)]);
    assert!(scripts.health_changes().is_empty());
    scripts.set_day(0.5);
    assert_eq!(crate::render::Clock::at(0.5).daylight(), 1.0);

    // on the host's own game it lands in their health, in survival only
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    for survival in [true, false] {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::sim(&mut app, crate::SEED);
        app.insert_resource(Settings { survival, ..default() }).insert_resource(Me::default());
        app.init_resource::<crate::input::Controls>().init_resource::<crate::ui::Focus>().init_resource::<crate::ui::Toasts>();
        app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
        let bite = creation("local world = require(\"@potluck/world@0.4\")\nworld.after(0.1, function() for _, p in world.players() do world.hurt(p, 5) end end)");
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            let mut herd = w.resource_mut::<Herd>();
            s.start(&bite, &mut herd).unwrap();
        });
        app.world_mut().run_system_once(crate::player::report_pockets).unwrap();
        app.world_mut().run_system_once(crate::game::host_step).unwrap();
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            w.resource_scope(|w, mut v: Mut<Voxels>| {
                let mut h = w.resource_mut::<Herd>();
                s.tick(&mut v, &mut h, 0.2);
            })
        });
        app.world_mut().run_system_once(crate::game::host_step).unwrap();
        let due = app.world().resource::<Me>().health_due;
        assert_eq!(due, if survival { -5.0 } else { 0.0 }, "survival {survival}");
        app.world_mut().resource_mut::<Me>().health_due = -5.0; // as if sent anyway
        app.world_mut().run_system_once(crate::player::walk).unwrap();
        let me = app.world().resource::<Me>();
        assert_eq!((me.health, me.health_due), (if survival { MAX_HEALTH - 5.0 } else { MAX_HEALTH }, 0.0), "survival {survival}");
    }

    // what goes between devices
    let m = Msg::Health(-2.5);
    let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
    assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
}

#[test]
fn the_view_behind_the_title_and_its_menus_stands_still() {
    use crate::player::Me;
    use crate::settings::Settings;
    use crate::ui::{Focus, Screen};
    use bevy::ecs::system::RunSystemOnce;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(Me::default());
    app.init_resource::<crate::input::Controls>().init_resource::<Focus>().init_resource::<crate::ui::Toasts>();
    let mut seen = vec![];
    for (i, ms) in [16, 40, 9, 33, 16, 50, 12, 25].into_iter().cycle().take(80).enumerate() {
        // the title, then Settings opened from it
        app.world_mut().resource_mut::<Focus>().screen = if i < 40 { Screen::Title } else { Screen::Settings };
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(ms));
        app.world_mut().run_system_once(crate::player::walk).unwrap();
        app.world_mut().run_system_once(crate::game::title_view).unwrap();
        let me = app.world().resource::<Me>();
        seen.push((me.eye() - Vec3::Y * me.step_lag, me.yaw, me.pitch));
    }
    assert!(seen.iter().all(|s| *s == seen[0]), "{seen:?}");
}

#[test]
fn the_storys_first_goal_waits_until_the_player_is_in_the_world() {
    use crate::player::Me;
    use crate::settings::Settings;
    use crate::ui::{Focus, Screen, Toasts, WorldInfo};
    use bevy::ecs::system::RunSystemOnce;
    home();
    let story = Library::load().list.remove("luck-of-the-pot").expect("the base game has its story");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { name: "Wren".into(), ..default() }).insert_resource(Me::default());
    app.init_resource::<crate::input::Controls>().init_resource::<Focus>().init_resource::<Toasts>();
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| s.start(&story, &mut w.resource_mut::<Herd>()).unwrap());
    let mut play = |screen: Screen, in_world: bool| {
        app.world_mut().resource_mut::<Focus>().screen = screen;
        app.world_mut().resource_mut::<WorldInfo>().in_world = in_world;
        for _ in 0..120 {
            app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(50));
            app.world_mut().run_system_once(crate::player::walk).unwrap();
            app.world_mut().run_system_once(crate::game::title_view).unwrap();
            app.world_mut().run_system_once(crate::game::host_step).unwrap();
        }
        app.world().resource::<Toasts>().0.iter().map(|t| t.0.clone()).collect::<Vec<_>>()
    };
    let title = play(Screen::Title, false);
    assert!(!title.iter().any(|t| t.starts_with("Goal")), "{title:?}");
    let world = play(Screen::Playing, true);
    assert!(world.contains(&"Goal: A Letter for You".to_string()), "{world:?}");
}

#[test]
fn gloomlings_come_out_at_night_nip_and_keep_away_from_light() {
    home();
    let gloomlings = Library::load().list.remove("gloomlings").expect("the base game has the gloomlings");
    let lantern = crate::blocks::by_name("Lantern").unwrap();
    let mut voxels = world();
    // a flat, dark meadow of tall grass, well away from the Green
    let (cx, cz, ground) = (world::GREEN.x as i32 + 80, world::GREEN.z as i32 + 60, 40);
    let grass = crate::blocks::by_name("Tall grass").unwrap();
    for x in cx - 26..=cx + 26 {
        for z in cz - 26..=cz + 26 {
            for y in 1..world::WY {
                let b = match y {
                    _ if y <= ground => crate::blocks::STONE,
                    _ if y == ground + 1 => grass,
                    _ => crate::blocks::AIR,
                };
                voxels.set(IVec3::new(x, y, z), b);
            }
        }
    }
    let ada = Vec3::new(cx as f32 + 0.5, ground as f32 + 1.0, cz as f32 + 0.5);
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: ada }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.start(&gloomlings, &mut herd).unwrap();
    let count = |herd: &Herd| herd.bodies.values().filter(|b| b.kind == "Gloomling").count();
    let log = |scripts: &Scripts| scripts.vms["gloomlings"].log.join("\n");

    // nothing by day
    scripts.set_day(0.5);
    run(&mut scripts, &mut voxels, &mut herd, 5.0);
    assert_eq!(count(&herd), 0);
    // after dark they come, as many as the knob says, and say so
    scripts.set_day(0.0);
    run(&mut scripts, &mut voxels, &mut herd, 9.0);
    assert_eq!(scripts.vms["gloomlings"].error, None, "{}", log(&scripts));
    let n = count(&herd);
    assert!((2..=4).contains(&n), "{n} gloomlings");
    for b in herd.bodies.values() {
        let d = Vec2::new(b.pos.x - ada.x, b.pos.z - ada.z).length();
        assert!(d < 20.0, "one turned up {d} away");
    }
    let shown = scripts.ui_changes(&[7]);
    assert!(
        shown.iter().any(|(p, c)| *p == 7 && matches!(c, crate::script::UiChange::Piece { id, piece: Some(_), .. } if id == "night")),
        "night falls on Ada's screen"
    );
    // they follow her and nip
    run(&mut scripts, &mut voxels, &mut herd, 12.0);
    let hurt: f32 = scripts.health_changes().iter().filter(|c| c.0 == 7).map(|c| c.1).sum();
    assert!(hurt <= -2.0, "nipped {hurt}");
    assert!(count(&herd) <= 4, "{} after a while", count(&herd));
    // a lantern over her head: they back off and stop
    voxels.set(IVec3::new(cx + 1, ground + 3, cz), lantern);
    run(&mut scripts, &mut voxels, &mut herd, 2.5);
    scripts.health_changes();
    run(&mut scripts, &mut voxels, &mut herd, 8.0);
    assert!(scripts.health_changes().is_empty(), "no nips in the light");
    for b in herd.bodies.values() {
        let d = Vec2::new(b.pos.x - (cx as f32 + 1.5), b.pos.z - (cz as f32 + 0.5)).length();
        assert!(d > 4.0, "one's {d} from the lantern");
    }
    // five bops by hand pop one, each before the last knocking it back
    let ids: Vec<_> = herd.bodies.keys().copied().collect();
    let id = ids[0];
    let ada = scripts.players[0].clone();
    scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    for _ in 1..4 {
        scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    }
    assert!(herd.bodies.contains_key(&id), "four bops by hand aren't enough");
    scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    assert!(!herd.bodies.contains_key(&id));
    // a sword pops one in half as many (world.held)
    if let Some(&other) = ids.get(1) {
        scripts.set_held(7, crate::items::by_name("Wooden sword").unwrap());
        for _ in 0..4 {
            scripts.event(&mut voxels, &mut herd, other, "hit", &ada);
        }
        assert!(!herd.bodies.contains_key(&other), "a sword pops it");
        scripts.set_held(7, 0);
    }
    // and a shot as hard as its power (world 0.19): arrows at 2 pop one in four
    if let Some(&third) = ids.get(2) {
        let fly = crate::shots::Flying { id: 1, look: 0, pos: Vec3::ZERO, vel: Vec3::X, drop: 0.0, age: 0.0, stuck: false };
        let arrow = crate::script::Shot { fly, creation: "ranged".into(), shooter: 7, by: None, power: 2.0 };
        for _ in 0..4 {
            scripts.event_with(&mut voxels, &mut herd, third, "hit", &ada, Some(&arrow));
        }
        assert!(!herd.bodies.contains_key(&third), "an arrow pops it");
    }
    // in the morning they fade away
    scripts.set_day(0.4);
    run(&mut scripts, &mut voxels, &mut herd, 15.0);
    assert_eq!(count(&herd), 0);
    // and creative players have nothing to fear
    voxels.set(IVec3::new(cx + 1, ground + 3, cz), crate::blocks::AIR);
    // (her game has had the gloom dust the popped ones left)
    scripts.pocket_changes();
    scripts.set_pockets(7, false, &[], 1000, None);
    scripts.set_day(0.0);
    run(&mut scripts, &mut voxels, &mut herd, 10.0);
    assert_eq!(count(&herd), 0);
    assert_eq!(scripts.vms["gloomlings"].error, None, "{}", log(&scripts));
}

const SHOOTS: &str = r##"
local world = require("@potluck/world@0.19")
local Target = world.creature {
	name = "Target", count = 1, speed = 0, home = { 60, 41, 60 },
	body = { { "box", size = { 1, 2, 1 }, at = { 0, 1, 0 }, color = "#ffffff" } },
}
function Target:hit(player, shot)
	print(string.format("hit by %s %s %.0f", player.name, shot and shot.look or "hand", shot and shot.power or 0))
end
world.aims("Bow")
world.on("item_used", function(player, item, aim)
	local id = world.shoot(player, { aim = aim, look = "arrow", speed = 30, drop = 0, power = 2 }, function(at, block, creature)
		print(string.format("landed %s %s %.0f", block or "-", if creature then "creature" else "-", at.y))
	end)
	print("shot " .. tostring(id))
end)
"##;

/// world 0.19: a shot flies from the player the way they aim, hits the
/// first creature or block in its way, and the creature hears `hit` with
/// the shot; the creation hears where it landed, and every game is told.
#[test]
fn shots_fly_hit_what_is_in_their_way_and_land() {
    use crate::script::ShotNews;
    home();
    let mut voxels = world();
    // a stone floor at 40 with air over it, and a wall to the south
    for x in 30..=90 {
        for z in 30..=90 {
            for y in 1..world::WY {
                let b = if y <= 40 || (z == 70 && y <= 50) { crate::blocks::STONE } else { crate::blocks::AIR };
                voxels.set(IVec3::new(x, y, z), b);
            }
        }
    }
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let ada = Vec3::new(50.5, 41.0, 60.5);
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: ada }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.start(&creation(SHOOTS), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 2.0);
    let log = |scripts: &Scripts| scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{}", log(&scripts));
    let target = herd.bodies.values().find(|b| b.kind == "Target").expect("the target").clone();
    // at the target: it's hit
    scripts.shot_news.clear();
    scripts.use_item(7, target.pos + Vec3::Y - (ada + Vec3::Y * 1.5));
    run(&mut scripts, &mut voxels, &mut herd, 1.0);
    let l = log(&scripts);
    assert!(l.contains("shot 1") && l.contains("hit by Ada arrow 2") && l.contains("landed - creature"), "{l}");
    assert!(matches!(scripts.shot_news.as_slice(), [ShotNews::Flew(f), ShotNews::Gone(1)] if f.id == 1 && f.look == 0), "{:?}", scripts.shot_news);
    // at the wall: it lands on the stone
    scripts.use_item(7, Vec3::Z);
    run(&mut scripts, &mut voxels, &mut herd, 1.0);
    assert!(log(&scripts).contains("landed Stone -"), "{}", log(&scripts));
    // straight up: it flies its time and comes down on nothing
    scripts.use_item(7, Vec3::Y);
    run(&mut scripts, &mut voxels, &mut herd, crate::shots::LIFE + 1.0);
    assert!(log(&scripts).contains("landed - -"), "{}", log(&scripts));
    assert!(scripts.shots.is_empty());
    // a bow in hand is always aimed; a sword isn't
    scripts.set_held(7, crate::items::BOW);
    assert!(scripts.aims(7));
    scripts.set_held(7, crate::items::by_name("Wooden sword").unwrap());
    assert!(!scripts.aims(7));
    assert_eq!(scripts.vms["test"].error, None, "{}", log(&scripts));
    // the things' numbers are where their names say
    assert_eq!(crate::items::by_name("Bow"), Some(crate::items::BOW));
    assert_eq!(crate::items::by_name("Spear"), Some(crate::items::SPEAR));
    assert_eq!(crate::items::by_name("Shield"), Some(crate::items::SHIELD));
    assert_eq!(crate::items::by_name("Wool cap"), Some(crate::items::WOOL_CAP));
    assert_eq!(crate::items::by_name("Shears"), Some(crate::items::SHEARS));
    assert_eq!(crate::items::by_name("Cooked fish"), Some(crate::items::COOKED_FISH));
}

const THROWS: &str = r##"
local world = require("@potluck/world@0.21")
local Imp = world.creature {
	name = "Imp", count = 1, speed = 0, home = { 60, 41, 50 }, behaviors = { wander = false },
	body = { { "box", size = { 0.6, 1, 0.6 }, at = { 0, 0.5, 0 }, color = "#ff6020" } },
}
local Roamer = world.creature {
	name = "Roamer", count = 0, home = "here",
	body = { { "box", size = { 0.6, 1, 0.6 }, at = { 0, 0.5, 0 }, color = "#20ff60" } },
}
print("danger " .. world.danger())
world.on("player_fell", function(player, at)
	print(string.format("fell %s %.0f %.0f", player.name, at.x, at.z))
end)
world.after(0.5, function()
	print("roamer " .. tostring(world.spawn(Roamer, vector.create(80.5, 41, 80.5))))
	for _, id in world.creatures(Imp) do
		print("imp " .. id)
	end
end)
function Imp:tick(dt)
	if self.thrown then return end
	local p = world.nearest_player(self.position, 30)
	if p then
		self.thrown = true
		local id = self:throw({ at = p.position + vector.create(0, 1, 0), look = "ember", speed = 20, drop = 0 }, function(at, block, creature, player)
			print(string.format("ember %s %s %s", block or "-", if creature then "creature" else "-", if player then player.name else "-"))
		end)
		print("threw " .. tostring(id))
	end
end
"##;

/// world 0.21: a creature throws at a player and hits them (not itself),
/// the world's danger reads as its name, a player hurt too badly is heard
/// as `player_fell`, and `home = "here"` keeps a creature where it spawned.
#[test]
fn creatures_throw_at_players_and_danger_and_falling_are_heard() {
    use crate::script::Danger;
    home();
    let mut voxels = world();
    for x in 30..=90 {
        for z in 30..=90 {
            for y in 1..world::WY {
                voxels.set(IVec3::new(x, y, z), if y <= 40 { crate::blocks::STONE } else { crate::blocks::AIR });
            }
        }
    }
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.set_danger(Danger::Hard);
    let ada = Vec3::new(60.5, 41.0, 60.5);
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: ada }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.start(&creation(THROWS), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 2.0);
    let log = |scripts: &Scripts| scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{}", log(&scripts));
    let l = log(&scripts);
    assert!(l.contains("danger hard"), "{l}");
    assert!(l.contains("threw 1") && l.contains("ember - - Ada"), "the ember hits Ada, not the imp: {l}");
    scripts.fell(7, Vec3::new(61.0, 41.0, 59.0));
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert!(log(&scripts).contains("fell Ada 61 59"), "{}", log(&scripts));
    // a roamer's home is where it was spawned, far from the Green
    let roamer = herd.bodies.values().find(|b| b.kind == "Roamer").expect("a roamer");
    assert!(roamer.home.distance(Vec3::new(80.5, 41.0, 80.5)) < 0.01, "{:?}", roamer.home);
    // names and numbers
    for d in Danger::ALL {
        assert_eq!(Danger::parse(d.as_str()), Some(d));
    }
    assert_eq!(Danger::default(), Danger::Gentle);
    assert_eq!(Danger::Hard.next(), Danger::Peaceful);
    assert_eq!(crate::items::by_name("Silk"), Some(crate::items::SILK));
    assert_eq!(crate::items::by_name("Gloom dust"), Some(crate::items::GLOOM_DUST));
    assert_eq!(crate::items::by_name("Leather cap"), Some(crate::items::LEATHER_CAP));
    assert_eq!(crate::items::by_name("Leather boots"), Some(crate::items::LEATHER_BOOTS));
}

/// world 0.18: armor's share comes off a hurt as it's given, unless the
/// hurt says it isn't guarded, and shares multiply.
#[test]
fn guarded_hurts_lose_armors_share() {
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    let code = r#"
local world = require("@potluck/world@0.18")
world.guard(7, 0.5)
world.after(0.1, function() world.hurt(7, 4) world.hurt(7, 4, { guarded = false }) end)
"#;
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert_eq!(scripts.vms["test"].error, None, "{:?}", scripts.vms["test"].log);
    let hurt: f32 = scripts.health_changes().iter().filter(|c| c.0 == 7).map(|c| c.1).sum();
    assert_eq!(hurt, -6.0, "half of 4, and all of 4");
}

/// world 0.24: what a player is seen wearing, by slot, for every game to
/// draw.
#[test]
fn players_are_seen_wearing_what_creations_say() {
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    let code = r#"
local world = require("@potluck/world@0.24")
assert(world.wear(7, "head", "Iron helmet"))
assert(world.wear(7, "arm", "Shield"))
assert(not world.wear(9, "head", "Iron helmet"), "nobody's there")
assert(not pcall(function() world.wear(7, "tail", "Shield") end))
assert(not pcall(function() world.wear(7, "head", "Hat of wonder") end))
world.after(0.2, function() world.wear(7, "arm", nil) end)
"#;
    scripts.start(&creation(code), &mut herd).unwrap();
    assert_eq!(scripts.vms["test"].error, None, "{:?}", scripts.vms["test"].log);
    let helmet = crate::items::by_name("Iron helmet").unwrap();
    assert_eq!(scripts.worn(7), [helmet, 0, 0, 0, crate::items::by_name("Shield").unwrap()]);
    assert_eq!(scripts.worn(8), [0; 5]);
    run(&mut scripts, &mut voxels, &mut herd, 0.4);
    assert_eq!(scripts.worn(7), [helmet, 0, 0, 0, 0], "the shield's off");
    // and gone when they leave
    scripts.players.clear();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!(scripts.worn(7), [0; 5]);
}

/// world 0.22: XP is kept by name, given only in survival, a little at a
/// time from each creation, and spent; the levels it makes; haste and might
/// multiply and go when their creation stops, and charms stay.
#[test]
fn xp_rewards_haste_and_charms() {
    use crate::script::{xp_for, xp_level};
    assert_eq!((xp_for(0), xp_for(1), xp_for(2), xp_for(10)), (0, 10, 30, 550));
    assert_eq!(xp_level(0), (0, 0.0));
    assert_eq!(xp_level(9).0, 0);
    assert_eq!(xp_level(10), (1, 0.0));
    assert_eq!(xp_level(20), (1, 0.5));
    assert_eq!((xp_level(549).0, xp_level(550).0), (9, 10));
    for xp in (0..200_000).step_by(37) {
        let (l, f) = xp_level(xp);
        assert!(xp_for(l) <= xp && xp < xp_for(l + 1) && (0.0..1.0).contains(&f), "{xp}: {l} {f}");
        assert_eq!(xp_level(xp_for(l)).0, l);
    }
    assert_eq!(xp_level(u32::MAX).0, xp_level(u32::MAX - 1).0, "no overflow at the top");
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    let code = r#"
local world = require("@potluck/world@0.22")
world.after(0.1, function()
	print("first " .. world.reward(7, 100) .. " " .. world.reward(7, 50) .. " bo " .. world.reward(8, 10))
	print(pcall(world.reward, 7, 101) and "too many ok" or "too many no")
	world.haste(7, 2)
	world.might(7, 1.5)
	print(pcall(world.haste, 7, 5) and "fast ok" or "fast no")
	world.charm(7, "Iron pickaxe", { "Swift", "Sturdy" })
	print(pcall(world.charm, 7, "Nothing at all", { "Swift" }) and "nothing ok" or "nothing no")
end)
world.after(0.6, function()
	print("soon " .. world.reward(7, 50))
end)
world.after(40.6, function()
	local xp, level = world.xp(7)
	print("later " .. world.reward(7, 50) .. " had " .. xp .. " level " .. level)
	print("spend " .. tostring(world.spend_xp(7, 5000)) .. " " .. tostring(world.spend_xp(7, 20)) .. " " .. world.xp(7))
	print("might " .. world.might(7) .. " haste " .. world.haste(7) .. " charms " .. table.concat(world.charms(7, "Iron pickaxe"), ","))
end)
"#;
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    let log = scripts.vms["test"].log.clone();
    assert!(log.iter().any(|l| l == "first 100 20 bo 0"), "120 at once, none in creative: {log:?}");
    assert!(log.iter().any(|l| l == "too many no") && log.iter().any(|l| l == "fast no") && log.iter().any(|l| l == "nothing no"), "{log:?}");
    assert_eq!(scripts.haste_changes(), vec![(7, 2.0)]);
    assert!(scripts.xp_changes().contains(&(7, 120)));
    run(&mut scripts, &mut voxels, &mut herd, 41.0);
    assert_eq!(scripts.vms["test"].error, None, "{:?}", scripts.vms["test"].log);
    let log = scripts.vms["test"].log.clone();
    let soon: u32 = log.iter().find_map(|l| l.strip_prefix("soon ")).and_then(|n| n.parse().ok()).expect("soon");
    assert!((1..=2).contains(&soon), "4 a second after the first 120: {soon}");
    let had = 120 + soon;
    let level = xp_level(had).0;
    assert!(log.iter().any(|l| *l == format!("later 50 had {had} level {level}")), "and 120 again after a long while: {log:?}");
    assert!(log.iter().any(|l| *l == format!("spend false true {}", had + 50 - 20)), "{log:?}");
    assert!(log.iter().any(|l| l == "might 1.5 haste 2 charms Swift,Sturdy"), "{log:?}");
    assert_eq!(scripts.shared.lock().unwrap().store.xp.get("Ada"), Some(&(had + 30)), "kept by name");
    // stopped, its haste and might go, and the charms and XP stay
    scripts.stop("test", &mut herd);
    assert_eq!(scripts.haste_changes(), vec![(7, 1.0)]);
    let sh = scripts.shared.lock().unwrap();
    assert!(sh.might.is_empty());
    assert_eq!(sh.store.charms["Ada"]["Iron pickaxe"], ["Swift", "Sturdy"]);
    assert_eq!(sh.store.xp["Ada"], had + 30);
    // and the store keeps them when it's saved
    let json = serde_json::to_string(&sh.store).unwrap();
    let back: crate::script::Store = serde_json::from_str(&json).unwrap();
    assert_eq!((back.xp["Ada"], back.charms["Ada"]["Iron pickaxe"].len()), (had + 30, 2));
}

/// world 0.33: perks are granted by name, the most any creation grants
/// counts, they go when their creation stops or the player leaves, and
/// they reach the player's own game; effects (`ui.effect`) show a picture
/// and a line or two.
#[test]
fn perks_are_granted_by_the_most_and_effects_show_pictures() {
    use crate::net::{self, decode, Event, Msg};
    use crate::script::{Piece, UiChange, PERKS};
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    let code = r#"
local world = require("@potluck/world@0.34")
local ui = require("@potluck/ui@0.3")
world.after(0.1, function()
	world.perk(7, "night_sight", 1)
	world.perk(7, "leap", 2)
	print("read " .. world.perk(7, "night_sight") .. " " .. world.perk(7, "gills") .. " creative " .. world.perk(8, "luck", 1) .. " " .. world.perk(8, "luck"))
	print(pcall(world.perk, 7, "flying", 1) and "name ok" or "name no")
	print(pcall(world.perk, 7, "luck", 5) and "high ok" or "high no")
	print(pcall(world.perk, 7, "luck", 0/0) and "nan ok" or "nan no")
	ui.effect(7, "fx1", "Glass", "Night sight\n4:30\nthird line")
	print(pcall(ui.effect, 7, "fx2", "Glass", "") and "empty ok" or "empty no")
	print(pcall(ui.effect, 7, "", "Glass", "x") and "blank ok" or "blank no")
end)
"#;
    let other = r#"
local world = require("@potluck/world@0.34")
world.after(0.1, function()
	world.perk(7, "night_sight", 2)
end)
world.after(0.5, function()
	print("most " .. world.perk(7, "night_sight") .. " leap " .. world.perk(7, "leap"))
	world.perk(7, "night_sight", 0)
	print("less " .. world.perk(7, "night_sight"))
end)
"#;
    let mut second = creation(other);
    second.id = "other".into();
    scripts.start(&creation(code), &mut herd).unwrap();
    scripts.start(&second, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    let log = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{log}");
    for want in ["read 2 0 creative 0 0", "name no", "high no", "nan no", "empty ok", "blank no"] {
        assert!(log.contains(want), "{want}: {log}");
    }
    let sight = PERKS.iter().position(|p| *p == "night_sight").unwrap();
    let leap = PERKS.iter().position(|p| *p == "leap").unwrap();
    let changes = scripts.perk_changes();
    assert_eq!(changes.len(), 1, "only the survival player: {changes:?}");
    assert_eq!((changes[0].0, changes[0].1[sight], changes[0].1[leap]), (7, 2.0, 2.0), "the most of them");
    // an effect is a picture and two short lines at most
    let shown = scripts.ui_changes(&[7, 8]);
    let fx = shown.iter().find_map(|(p, c)| match c {
        UiChange::Piece { id, piece, .. } if *p == 7 && id == "fx1" => piece.clone(),
        _ => None,
    });
    assert_eq!(fx, Some(Piece { text: "Night sight\n4:30".into(), at: "effect".into(), meter: None, icon: Some("Glass".into()), food: None }));
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    let other_log = scripts.vms["other"].log.join("\n");
    assert!(other_log.contains("most 2 leap 2") && other_log.contains("less 1"), "the test creation's 1 is still there: {other_log}");
    let changes = scripts.perk_changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].1[sight], 1.0, "back to what the first grants");
    // stopped, a creation's perks go
    scripts.stop("test", &mut herd);
    let changes = scripts.perk_changes();
    assert_eq!((changes[0].0, changes[0].1[sight], changes[0].1[leap]), (7, 0.0, 0.0));
    // and they travel between devices
    let m = Msg::Perks(vec![1.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.5, 0.0]);
    let Some(Event::Msg(_, back)) = decode(Wire::Data(1, net::frame_msg(&m))) else { panic!("didn't decode") };
    assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
}

/// The player's own game applies perks: a higher jump, a quicker step, no
/// fall damage, and breath: under water the air runs down and, once it's
/// gone, drowning hurts, unless there are gills.
#[test]
fn perks_change_how_a_player_jumps_falls_and_breathes() {
    use crate::player::{Me, BREATH, FEATHER, GILLS, LEAP, MAX_HEALTH, STRIDE};
    use crate::settings::Settings;
    use bevy::ecs::system::RunSystemOnce;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { survival: true, ..default() }).insert_resource(Me::default());
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    app.init_resource::<crate::input::Controls>().init_resource::<crate::ui::Focus>().init_resource::<crate::ui::Toasts>();
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    app.world_mut().resource_mut::<crate::ui::Focus>().screen = crate::ui::Screen::Playing;
    let on_ground = |app: &mut App| {
        let (x, z) = (crate::world::START.x.floor() as i32, crate::world::START.z.floor() as i32);
        let top = app.world().resource::<Voxels>().top(x, z);
        let mut me = app.world_mut().resource_mut::<Me>();
        me.pos = Vec3::new(x as f32 + 0.5, top as f32 + 1.0, z as f32 + 0.5);
        me.vel = Vec3::ZERO;
        me.fall_from = me.pos.y;
        me.health = MAX_HEALTH;
        me.perks = [0.0; crate::script::PERKS.len()];
        me.air = BREATH;
    };
    let steps = |app: &mut App, n: usize| {
        for _ in 0..n {
            app.update();
            app.world_mut().run_system_once(crate::player::walk).unwrap();
        }
    };
    // the highest a jump goes, with and without leaping
    let mut peak = |app: &mut App, leap: f32| {
        on_ground(app);
        steps(app, 3);
        app.world_mut().resource_mut::<Me>().perks[LEAP] = leap;
        let start = app.world().resource::<Me>().pos.y;
        let mut c = crate::input::Controls::default();
        c.jump = true;
        c.jump_pressed = true;
        app.insert_resource(c);
        let mut best = 0.0f32;
        for i in 0..90 {
            app.update();
            app.world_mut().run_system_once(crate::player::walk).unwrap();
            if i == 0 {
                app.insert_resource(crate::input::Controls::default());
            }
            best = best.max(app.world().resource::<Me>().pos.y - start);
        }
        best
    };
    let (plain, leaping) = (peak(&mut app, 0.0), peak(&mut app, 1.0));
    assert!(plain > 1.0 && plain < 1.6, "an ordinary jump: {plain}");
    assert!(leaping > 1.9, "a jump of 2 blocks with a leap: {leaping}");
    // a long fall hurts, unless it's slow
    for feather in [0.0, 1.0] {
        on_ground(&mut app);
        steps(&mut app, 3);
        {
            let mut me = app.world_mut().resource_mut::<Me>();
            me.perks[FEATHER] = feather;
            me.pos.y += 14.0;
            me.fall_from = me.pos.y;
        }
        steps(&mut app, 400);
        let me = app.world().resource::<Me>();
        assert!(me.on_ground, "landed");
        assert_eq!(me.health < MAX_HEALTH, feather == 0.0, "feather {feather}: {}", me.health);
    }
    // stride: a quicker walk
    let mut far = |app: &mut App, stride: f32| {
        on_ground(app);
        steps(app, 3);
        app.world_mut().resource_mut::<Me>().perks[STRIDE] = stride;
        let from = app.world().resource::<Me>().pos;
        let mut c = crate::input::Controls::default();
        c.mv = Vec2::new(0.0, 1.0);
        app.insert_resource(c);
        steps(app, 60);
        app.insert_resource(crate::input::Controls::default());
        (app.world().resource::<Me>().pos - from).length()
    };
    let (slow, quick) = (far(&mut app, 0.0), far(&mut app, 1.0));
    assert!(quick > slow * 1.15, "a quicker step: {slow} then {quick}");
    // breath: a lungful lasts, then it hurts, and gills hold it
    for gills in [0.0, 1.0] {
        on_ground(&mut app);
        steps(&mut app, 3);
        let at = app.world().resource::<Me>().pos;
        {
            let mut voxels = app.world_mut().resource_mut::<Voxels>();
            for y in -2..6 {
                for (dx, dz) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    voxels.set(IVec3::new(at.x.floor() as i32 + dx, at.y.floor() as i32 + y, at.z.floor() as i32 + dz), crate::blocks::WATER);
                }
            }
        }
        {
            let mut me = app.world_mut().resource_mut::<Me>();
            me.perks[GILLS] = gills;
            me.pos.y += 1.0;
        }
        // crouch to stay down
        let mut dive = crate::input::Controls::default();
        dive.crouch = true;
        app.insert_resource(dive);
        steps(&mut app, 60 * 5);
        let me = app.world().resource::<Me>();
        assert!(me.under_water, "under the surface");
        assert_eq!(me.air < BREATH - 3.0, gills == 0.0, "gills {gills}: {} left", me.air);
        assert_eq!(me.health, MAX_HEALTH, "no drowning yet");
        app.world_mut().resource_mut::<Me>().air = -0.99;
        steps(&mut app, 60 * 2);
        let me = app.world().resource::<Me>();
        assert_eq!(me.health < MAX_HEALTH, gills == 0.0, "gills {gills}: health {}", me.health);
    }
}

const HEARS_BLOCKS: &str = r#"
local world = require("@potluck/world@0.5")
for _, e in { "block_placed", "block_broken", "block_used" } do
	world.on(e, function(player, at, block)
		print(string.format("%s %s %s %.1f %.1f %.1f", e, player.name, block, at.x, at.y, at.z))
	end)
end
"#;

/// world 0.5: creations hear players place, break and use blocks, from the
/// host's own player, from Interact (within reach) and from a friend over
/// the network.
#[test]
fn creations_hear_players_place_break_and_use_blocks() {
    use crate::blocks::{by_name, AIR, PLANKS, STONE, WATER};
    use crate::game::{Action, Actions};
    use crate::net::{self, decode, frame_msg, Event, Msg};
    use crate::player::Me;
    use bevy::ecs::system::RunSystemOnce;
    home();
    let table = by_name("Table").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    scripts.start(&creation(HEARS_BLOCKS), &mut herd).unwrap();
    let at = IVec3::new(10, 50, 12);
    scripts.player_block(7, at, AIR, PLANKS);
    scripts.player_block(7, at, PLANKS, AIR);
    scripts.player_block(7, at, STONE, WATER);
    scripts.use_block(7, at, table);
    // not events: nothing changed, water running in or out, using air, someone who isn't here
    scripts.player_block(7, at, PLANKS, PLANKS);
    scripts.player_block(7, at, WATER, AIR);
    scripts.player_block(7, at, AIR, WATER);
    scripts.use_block(7, at, AIR);
    scripts.player_block(9, at, AIR, PLANKS);
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    let log = scripts.vms["test"].log.clone();
    assert_eq!(scripts.vms["test"].error, None, "{log:?}");
    let heard: Vec<&String> = log.iter().filter(|l| l.contains("block_")).collect();
    let want = ["block_placed Ada Planks 10.5 50.5 12.5", "block_broken Ada Planks 10.5 50.5 12.5", "block_broken Ada Stone 10.5 50.5 12.5", "block_used Ada Table 10.5 50.5 12.5"];
    assert_eq!(heard.len(), want.len(), "{heard:?}");
    for (h, w) in heard.iter().zip(want) {
        assert!(h.contains(w), "{w}: {heard:?}");
    }

    // a flood of them waits its turn, 64 a tick, and a few hundred at most wait
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    let count = "local world = require(\"@potluck/world@0.5\")\nlocal n = 0\nworld.on(\"block_placed\", function() n += 1 if n % 64 == 0 then print(\"heard \" .. n) end end)";
    scripts.start(&creation(count), &mut herd).unwrap();
    for i in 0..600 {
        scripts.player_block(7, at + IVec3::X * i, AIR, PLANKS);
    }
    scripts.tick(&mut voxels, &mut herd, 0.1);
    let log = scripts.vms["test"].log.join("\n");
    assert!(log.contains("heard 64") && !log.contains("heard 128"), "{log}");
    run(&mut scripts, &mut voxels, &mut herd, 1.5);
    let log = scripts.vms["test"].log.join("\n");
    assert!(log.contains("heard 512") && !log.contains("heard 576"), "{log}");

    // the host's own player: blocks they built, and Interact on a block near them (not far off)
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..default() }).insert_resource(Me::default());
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let mut herd = w.resource_mut::<Herd>();
        s.start(&creation(HEARS_BLOCKS), &mut herd).unwrap();
    });
    let me = app.world().resource::<Me>().pos.floor().as_ivec3();
    let (near, far) = (me + IVec3::new(2, 0, 0), me + IVec3::new(40, 0, 0));
    app.world_mut().resource_mut::<Voxels>().set(near, table);
    app.world_mut().resource_mut::<Voxels>().set(far, table);
    let my_id = app.world().resource::<net::Net>().my_id;
    app.world_mut().resource_mut::<Me>().built.push((me + IVec3::Y * 3, AIR, PLANKS));
    app.world_mut().resource_mut::<Actions>().0.extend([(my_id, Action::UseBlock(near.to_array())), (my_id, Action::UseBlock(far.to_array()))]);
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert!(app.world().resource::<Me>().built.is_empty(), "the host has heard them");
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        w.resource_scope(|w, mut v: Mut<Voxels>| {
            let mut h = w.resource_mut::<Herd>();
            s.tick(&mut v, &mut h, 0.2);
        })
    });
    let log = app.world().resource::<Scripts>().vms["test"].log.join("\n");
    assert!(log.contains("block_placed Ken Planks"), "{log}");
    assert_eq!(log.matches("block_used Ken Table").count(), 1, "only the one in reach: {log}");
    assert!(log.contains(&format!("block_used Ken Table {:.1}", near.x as f32 + 0.5)), "{log}");

    // what goes between devices
    let m = Msg::Act(Action::UseBlock([1, -2, 3]));
    let Some(Event::Msg(_, back)) = decode(transport::Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
    assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());

    // a friend building in a hosted world
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken's world".into(), ..Default::default() });
    app.update();
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let mut herd = w.resource_mut::<Herd>();
        s.start(&creation(HEARS_BLOCKS), &mut herd).unwrap();
    });
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: crate::hosting::Rules { mode: crate::hosting::Mode::Creative, ..Default::default() } }).unwrap();
    let (tx, rx) = channel();
    let to_host = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
    to_host.send(net::frame_msg(&Msg::Hello { name: "Drew".into(), protocol: net::PROTOCOL, pass: None, young: false, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
    let spot = IVec3::new(world::GREEN.x as i32 + 3, 100, world::GREEN.z as i32 + 3);
    let (mut welcomed, mut heard) = (false, false);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && !heard {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
        for w in rx.try_iter() {
            if let Some(Event::Msg(_, Msg::Welcome { .. })) = net::decode(w) {
                welcomed = true;
                // standing by it, since the host only takes blocks in reach
                to_host.send(net::frame_msg(&Msg::Me { pos: [spot.x as f32 + 2.5, spot.y as f32, spot.z as f32 + 0.5], yaw: 0.0, swings: 0, sneak: false, jumped: true })).unwrap();
                to_host.send(net::frame_msg(&Msg::Blocks(vec![(spot.x, spot.y, spot.z, PLANKS)]))).unwrap();
            }
        }
        heard = app.world().resource::<Scripts>().vms["test"].log.iter().any(|l| l.contains("block_placed Drew Planks"));
    }
    assert!(welcomed, "Drew's in");
    assert!(heard, "{:?}", app.world().resource::<Scripts>().vms["test"].log);
}

/// The item guide's +: a recipe a table makes takes what the player is short of
/// from chests near them, never from another player's pockets.
#[test]
fn the_guides_plus_makes_a_recipe_from_nearby_chests() {
    use crate::blocks::{by_name, PLANKS};
    home();
    let mut lib = Library::load().list;
    let bench = lib.remove("workbench").expect("the base game has the workbench");
    let storage = lib.remove("storage").expect("and storage");
    crate::made::register(&storage.id, &storage.manifest.blocks).unwrap();
    let table = by_name("Table").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.carry(7, true, &[(PLANKS, 2)], 0);
    scripts.carry(8, true, &[(PLANKS, 5)], 0);
    // a chest beside the table with 10 planks, and one far off with 50
    scripts.shared.lock().unwrap().store.set("storage", "boxes", Some(serde_json::json!({ "6,60,5": { "Planks": 10 }, "60,60,5": { "Planks": 50 } }))).unwrap();
    scripts.start(&storage, &mut herd).unwrap();
    scripts.start(&bench, &mut herd).unwrap();
    // the Workbench told the guide what it makes
    let made = crate::recipes::find("Table", false);
    let found = made.iter().find(|f| f.creation == "workbench" && f.station == crate::recipes::TABLE).expect("the guide knows how to make a table");
    assert_eq!(found.row.want, vec![("Planks".to_string(), 4)]);
    assert!(crate::recipes::find("Planks", true).iter().any(|f| f.row.give == "Table"), "and what planks go into");
    let _ = table;
    scripts.use_recipe(7, "workbench", crate::recipes::TABLE, found.index, Vec3::new(5.0, 60.0, 5.0));
    for _ in 0..3 {
        run(&mut scripts, &mut voxels, &mut herd, 0.2);
    }
    assert_eq!((scripts.carried(7, by_name("Table").unwrap()), scripts.carried(7, PLANKS)), (1, 0), "Ada made the table from her 2 planks and 2 from the chest");
    assert_eq!(scripts.carried(8, PLANKS), 5, "Bo's pockets aren't touched");
    let sh = scripts.shared.lock().unwrap();
    let boxes = sh.store.get("storage", "boxes").cloned().unwrap();
    assert_eq!(boxes["6,60,5"]["Planks"], 8, "the nearby chest gave 2");
    assert_eq!(boxes["60,60,5"]["Planks"], 50, "the far one wasn't touched");
}

/// Lays a Workbench recipe out on the grid as a player would, and takes what it
/// makes: the recipes that fit, which one this is, and whether it was made.
fn lay_out_and_take(scripts: &mut Scripts, voxels: &mut Voxels, herd: &mut Herd, pid: u32, index: usize) -> Result<Vec<String>, String> {
    let row = crate::recipes::get("workbench", "Table", index).expect("a recipe");
    let size = if row.hand { 2 } else { 3 };
    let found = crate::recipes::matches(size, &crate::recipes::laid_out(&row));
    let Some(m) = found.iter().find(|m| m.creation == "workbench" && m.index == index) else {
        return Err(format!("{} laid out at {size} ({:?}, hand {}, laid {:?}) fits {:?}", row.give, row.want, row.hand, crate::recipes::laid_out(&row), found.iter().map(|m| m.row.give.clone()).collect::<Vec<_>>()));
    };
    // a stack of what it takes, as many as it likes
    scripts.pocket_changes();
    let carry: Vec<_> = m.used.iter().filter_map(|(n, _)| crate::items::by_name(n)).map(|t| (t, crate::items::stack(t))).collect();
    scripts.carry(pid, true, &carry, 1_000_000);
    let give = crate::items::by_name(&row.give).expect("it exists");
    let before = scripts.carried(pid, give);
    scripts.craft_grid(pid, "workbench", "Table", index, m.used.clone(), 1);
    run(scripts, voxels, herd, 0.2);
    let made = scripts.carried(pid, give).saturating_sub(before);
    if made != row.n && !m.used.iter().any(|(n, _)| *n == row.give) {
        return Err(format!("{}: made {made}, not {}: {:?} {:?}", row.give, row.n, scripts.vms["workbench"].error, scripts.vms["workbench"].log.iter().rev().take(2).collect::<Vec<_>>()));
    }
    Ok(found.iter().filter(|o| !(o.creation == "workbench" && o.index == index)).map(|o| o.row.give.clone()).collect())
}

/// The Workbench's grid: every recipe is made by laying it out (shaped ones
/// as drawn, the rest in any squares), taking from what the player carries.
#[test]
fn every_workbench_recipe_is_made_by_laying_it_out_on_the_grid() {
    use crate::blocks::{by_name, PLANKS, STONE};
    home();
    let mut lib = Library::load().list;
    let bench = lib.remove("workbench").expect("the base game has the workbench");
    // the circuit parts are there when the Circuits creation's blocks are
    for id in ["circuits", "tools", "charms", "rails", "storage"] {
        let c = lib.remove(id).expect("a base creation");
        crate::made::register(&c.id, &c.manifest.blocks).unwrap();
    }
    // and the totem of undying when Hunger's items are
    let hunger = lib.remove("hunger").expect("a base creation");
    crate::made::items::register(&hunger.id, &hunger.manifest.items).unwrap();
    let b = |n: &str| by_name(n).unwrap();
    let (table, oak) = (b("Table"), b("Oak log"));
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.carry(7, true, &[(oak, 2)], 0);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&bench, &mut herd).unwrap();
    let at = IVec3::new(5, 60, 5);
    let asked = |scripts: &Scripts, pid: u32| scripts.shared.lock().unwrap().ui.panels.get(&pid).and_then(|q| q.front().cloned());
    // anything but a table is just a block, and a table opens no question in survival (the game opens its grid)
    scripts.use_block(7, at, STONE);
    scripts.use_block(7, at, table);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert!(asked(&scripts, 7).is_none());
    // in creative there's nothing to make
    scripts.use_block(8, at, table);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert!(asked(&scripts, 8).unwrap().text.contains("creative"));
    // a log is planks, and four planks a table
    let log = crate::recipes::matches(2, &{ let mut c: crate::recipes::Cells = Default::default(); c[0] = Some(("Oak log".into(), 2)); c });
    assert_eq!(log.iter().map(|m| m.row.give.as_str()).collect::<Vec<_>>(), ["Planks"]);
    scripts.craft_grid(7, "workbench", "Table", log[0].index, log[0].used.clone(), 2);
    run(&mut scripts, &mut voxels, &mut herd, 0.4);
    assert_eq!((scripts.carried(7, oak), scripts.carried(7, PLANKS)), (0, 8), "two logs, two makings of four");
    // taking what's made says so, and a layout that isn't there makes nothing
    let sh = scripts.shared.lock().unwrap();
    assert!(sh.ui.pieces.get(&(Some(7), "workbench".into(), "made".into())).is_some_and(|p| p.text.starts_with("Made 4 Planks")), "{:?}", sh.ui.pieces.keys().collect::<Vec<_>>());
    drop(sh);
    // every recipe in the book comes out of its own layout
    let rows = (0..crate::recipes::MAX_ROWS).take_while(|&i| crate::recipes::get("workbench", "Table", i).is_some()).count();
    assert!(rows > 300 && rows < crate::recipes::MAX_ROWS, "the Workbench tells the book {rows} recipes");
    let (mut made, mut skipped, mut also) = (0, 0, std::collections::BTreeMap::<String, Vec<String>>::new());
    let mut shaped = 0;
    for i in 0..rows {
        let row = crate::recipes::get("workbench", "Table", i).unwrap();
        // (other creations' things are only here when a test before this one made them)
        if crate::items::by_name(&row.give).is_none() || row.want.iter().any(|(w, _)| crate::items::by_name(w).is_none()) {
            skipped += 1;
            continue;
        }
        shaped += !row.shape.is_empty() as usize;
        match lay_out_and_take(&mut scripts, &mut voxels, &mut herd, 7, i) {
            Ok(others) => {
                made += 1;
                if !others.is_empty() {
                    also.insert(row.give.clone(), others);
                }
            }
            Err(e) => panic!("{e}"),
        }
    }
    assert_eq!(scripts.vms["workbench"].error, None, "{:?}", scripts.vms["workbench"].log);
    assert!(made > 250 && shaped > 100, "{made} made ({shaped} shaped) and {skipped} left out");
    // no layout may fit two recipes: the same laying out must never make two different things
    eprintln!("{made} recipes made from their layouts, {shaped} of them shaped, {skipped} skipped; ambiguous: {also:?}");
        assert!(also.is_empty(), "layouts that fit more than one recipe: {also:?}");
    for color in ["Red", "Light blue", "Black"] {
        for (give, want) in [("stained glass", "Glass"), ("glazed tile", "Terracotta"), ("candle", "Candle")] {
            let found = crate::recipes::find(&format!("{color} {give}"), false);
            assert!(found.iter().any(|f| f.row.want.iter().any(|(w, _)| w == want)), "{color} {give}: {found:?}");
        }
    }
}

/// A first workbench by hand: logs to planks to a table on the backpack's 2 by 2
/// grid, and the tools that need a table don't fit it.
#[test]
fn a_first_table_is_made_by_hand_from_logs() {
    use crate::blocks::{by_name, PLANKS};
    home();
    let bench = Library::load().list.remove("workbench").expect("the base game has the workbench");
    let (table, oak) = (by_name("Table").unwrap(), by_name("Oak log").unwrap());
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    scripts.carry(7, true, &[(oak, 2)], 0);
    scripts.start(&bench, &mut herd).unwrap();
    let cells = |list: &[(usize, &str, u32)]| {
        let mut c: crate::recipes::Cells = Default::default();
        for (i, n, k) in list {
            c[*i] = Some((n.to_string(), *k));
        }
        c
    };
    let make = |scripts: &mut Scripts, voxels: &mut Voxels, herd: &mut Herd, size: usize, laid: &crate::recipes::Cells, times: u32| {
        let found = crate::recipes::matches(size, laid);
        let m = found.first().unwrap_or_else(|| panic!("nothing fits {laid:?}"));
        scripts.craft_grid(7, &m.creation, &m.station, m.index, m.used.clone(), times.min(m.times));
        run(scripts, voxels, herd, 0.3);
        m.row.give.clone()
    };
    // logs to planks, twice
    assert_eq!(make(&mut scripts, &mut voxels, &mut herd, 2, &cells(&[(0, "Oak log", 2)]), 2), "Planks");
    assert_eq!(scripts.carried(7, PLANKS), 8);
    // and the planks to a table, two by two
    let planks = cells(&[(0, "Planks", 1), (1, "Planks", 1), (3, "Planks", 1), (4, "Planks", 1)]);
    assert_eq!(make(&mut scripts, &mut voxels, &mut herd, 2, &planks, 1), "Table");
    assert_eq!((scripts.carried(7, table), scripts.carried(7, PLANKS)), (1, 4), "the first table is made by hand, and costs four planks");
    // a pickaxe doesn't fit two by two, and at a table it does
    let pick = cells(&[(0, "Planks", 1), (1, "Planks", 1), (2, "Planks", 1), (4, "Stick", 1), (7, "Stick", 1)]);
    assert!(crate::recipes::matches(2, &pick).is_empty());
    assert_eq!(crate::recipes::matches(3, &pick).first().map(|m| m.row.give.as_str()), Some("Wooden pickaxe"));
    // a layout mixing woods' planks takes each as it was laid
    scripts.pocket_changes();
    scripts.carry(7, true, &[(by_name("Birch planks").unwrap(), 3), (PLANKS, 2), (crate::items::by_name("Stick").unwrap(), 4)], 1000);
    let mixed = cells(&[(0, "Birch planks", 1), (1, "Planks", 1), (2, "Birch planks", 1), (4, "Stick", 1), (7, "Stick", 1)]);
    assert_eq!(make(&mut scripts, &mut voxels, &mut herd, 3, &mixed, 1), "Wooden pickaxe");
    assert_eq!((scripts.carried(7, by_name("Birch planks").unwrap()), scripts.carried(7, PLANKS)), (1, 1), "two birch and one oak went in");
}

/// Farming: dig farmland, plant, wait, harvest more than you sowed.
#[test]
fn crops_planted_on_farmland_grow_and_give_more_back() {
    use crate::blocks::{by_name, AIR, WATER};
    home();
    let mut farming = Library::load().list.remove("farming").expect("the base game has farming");
    farming.knobs.insert("minutes".into(), KnobValue::Number(1.0));
    let b = |n: &str| by_name(n).unwrap();
    let (grass, soil, wheat, carrots) = (b("Grass"), b("Farmland"), b("Wheat"), b("Carrots"));
    let seeds = crate::items::by_name("Seeds").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.carry(7, true, &[(wheat, 3), (carrots, 1)], 0);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.set_day(0.5);
    scripts.start(&farming, &mut herd).unwrap();
    // its crops grow as its own shoots
    let (shoot, fern) = (b("Wheat shoots"), b("Carrot shoots"));
    // a strip of grass up in the air, dry but for water by its east end
    let at = |i: i32| IVec3::new(40 + i * 3, 110, 40);
    for i in 0..5 {
        voxels.set(at(i), grass);
    }
    voxels.set(at(4) + IVec3::X * 2, WATER);
    let up = IVec3::Y;
    let carried = |scripts: &Scripts, block| scripts.carried(7, block);
    let plant = |scripts: &mut Scripts, voxels: &mut Voxels, i: i32, crop| {
        voxels.set(at(i) + up, crop);
        scripts.player_block(7, at(i) + up, AIR, crop);
    };
    let harvest = |scripts: &mut Scripts, voxels: &mut Voxels, i: i32| {
        let was = voxels.at(at(i) + up);
        voxels.set(at(i) + up, AIR);
        scripts.player_block(7, at(i) + up, was, AIR);
    };

    // Interact digs farmland, in survival only, with a hoe in hand
    let hoe = crate::items::by_name("Wooden hoe").unwrap();
    scripts.set_held(7, hoe);
    scripts.set_held(8, hoe);
    for i in 0..5 {
        scripts.use_block(7, at(i), grass);
    }
    scripts.use_block(8, at(0) + IVec3::Z, grass);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert!((0..5).all(|i| voxels.at(at(i)) == soil), "farmland");
    // planting turns a crop into its shoots; wheat on grass is just wheat
    plant(&mut scripts, &mut voxels, 0, wheat);
    plant(&mut scripts, &mut voxels, 1, wheat);
    plant(&mut scripts, &mut voxels, 4, carrots);
    voxels.set(at(0) + IVec3::Z * 2, grass);
    voxels.set(at(0) + IVec3::Z * 2 + up, wheat);
    scripts.player_block(7, at(0) + IVec3::Z * 2 + up, AIR, wheat);
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    assert_eq!([0, 1, 4].map(|i| voxels.at(at(i) + up)), [shoot, shoot, fern]);
    assert_eq!(voxels.at(at(0) + IVec3::Z * 2 + up), wheat);
    // a shoot broken too soon gives the seed back
    harvest(&mut scripts, &mut voxels, 1);
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    assert_eq!((carried(&scripts, wheat), scripts.carried(7, seeds)), (3, 1));
    // near water they're ready in two thirds of the time
    run(&mut scripts, &mut voxels, &mut herd, 44.0);
    assert_eq!([voxels.at(at(0) + up), voxels.at(at(4) + up)], [shoot, carrots], "the carrots by the water are ripe first");
    run(&mut scripts, &mut voxels, &mut herd, 20.0);
    assert_eq!(voxels.at(at(0) + up), wheat, "a minute by day");
    // a ripe crop gives two more than the one the game gives, and wheat
    // seeds to sow again
    harvest(&mut scripts, &mut voxels, 0);
    harvest(&mut scripts, &mut voxels, 4);
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    let grain = crate::items::by_name("Grain").unwrap();
    assert_eq!(
        (
            carried(&scripts, wheat),
            scripts.carried(7, grain),
            carried(&scripts, carrots)
        ),
        (3, 3, 3),
        "wheat gives grain, and the block's own isn't dropped"
    );
    assert!(scripts.carried(7, seeds) >= 2, "and seeds to sow again");
    // at night, half as fast; and kept with the world, so it grows on after a restart
    scripts.set_day(0.0);
    plant(&mut scripts, &mut voxels, 2, wheat);
    run(&mut scripts, &mut voxels, &mut herd, 65.0);
    assert_eq!(voxels.at(at(2) + up), shoot, "not ripe after a minute at night");
    let kept = scripts.shared.lock().unwrap().store.clone();
    assert!(kept.data["farming"]["crops"].as_object().is_some_and(|c| c.len() == 1), "{:?}", kept.data);
    let mut again = Scripts::default();
    again.players = scripts.players.clone();
    again.shared.lock().unwrap().store = kept;
    again.set_day(0.5);
    again.start(&farming, &mut herd).unwrap();
    run(&mut again, &mut voxels, &mut herd, 35.0);
    assert_eq!(voxels.at(at(2) + up), wheat, "it picked up where it left off");
    // digging up the farmland takes the crop on it out of the list
    plant(&mut again, &mut voxels, 3, wheat);
    run(&mut again, &mut voxels, &mut herd, 0.5);
    voxels.set(at(3), AIR);
    voxels.set(at(3) + up, AIR);
    again.player_block(7, at(3), soil, AIR);
    run(&mut again, &mut voxels, &mut herd, 6.0);
    let crops = again.shared.lock().unwrap().store.data["farming"]["crops"].clone();
    assert!(crops.as_object().is_some_and(|c| c.keys().all(|k| k != &format!("{},{},{}", at(3).x, at(3).y + 1, at(3).z))), "{crops}");
    assert_eq!(again.vms["farming"].error, None, "{:?}", again.vms["farming"].log);
    assert_eq!(scripts.vms["farming"].error, None, "{:?}", scripts.vms["farming"].log);
}

/// world 0.6 and ui 0.2: creations set how fast players heal by
/// themselves, and show meters beside the health bar.
#[test]
fn creations_slow_healing_and_show_meters() {
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::player::{Me, MAX_HEALTH};
    use crate::script::{Piece, UiChange};
    use bevy::ecs::system::RunSystemOnce;
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    let code = |rate: f32| {
        format!(
            r##"
local world = require("@potluck/world@0.6")
local ui = require("@potluck/ui@0.2")
print("ada " .. tostring(world.healing(7, {rate})) .. " bo " .. tostring(world.healing(8, 1)) .. " stranger " .. tostring(world.healing(9, 0)))
print(pcall(world.healing, 7, 5) and "fast ok" or "no fast")
print(pcall(world.healing, 7, -1) and "less ok" or "no less")
ui.meter(7, "food", 0.75, {{ color = "#20a040" }})
ui.meter(nil, "air", 3)
print(pcall(ui.meter, 7, "x", 0/0) and "nan ok" or "no nan")
print(pcall(ui.meter, 7, "x", 0.5, {{ color = "green" }}) and "name ok" or "no name")
print(pcall(ui.meter, 7, "", 0.5) and "blank ok" or "no blank")
"##
        )
    };
    let mut a = creation(&code(0.0));
    scripts.start(&a, &mut herd).unwrap();
    a.id = "other".into();
    a.files.insert("main.luau".into(), code(2.5));
    scripts.start(&a, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let l = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{l}");
    for want in ["ada true bo true stranger false", "no fast", "no less", "no nan", "no name", "no blank"] {
        assert!(l.contains(want), "{want}: {l}");
    }
    // two creations' rates multiply: none at all wins
    let mut changes = scripts.healing_changes();
    changes.sort_by_key(|c| c.0);
    assert_eq!(changes, vec![(7, 0.0)]);
    assert!(scripts.healing_changes().is_empty(), "told once");
    // meters: a colour of its own or the usual amber, filled 0 to 1
    let ch = scripts.ui_changes(&[7, 8]);
    let meter = |pid: u32, id: &str| ch.iter().find_map(|(p, c)| match c {
        UiChange::Piece { id: i, piece, creation } if *p == pid && i == id && creation == "test" => piece.clone(),
        _ => None,
    });
    assert_eq!(meter(7, "food"), Some(Piece { text: String::new(), at: "meter".into(), meter: Some((0.75, [32, 160, 64])), icon: None, food: None }));
    assert_eq!(meter(8, "air").and_then(|p| p.meter), Some((1.0, [224, 160, 64])));
    // stopping one takes its rate away
    scripts.stop("test", &mut herd);
    assert_eq!(scripts.healing_changes(), vec![(7, 2.5)]);
    scripts.stop("other", &mut herd);
    assert_eq!(scripts.healing_changes(), vec![(7, 1.0)]);

    // the host's own player heals at the rate creations ask for, in survival
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { survival: true, ..default() }).insert_resource(Me::default());
    app.init_resource::<crate::input::Controls>().init_resource::<crate::ui::Focus>().init_resource::<crate::ui::Toasts>();
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    let starve = creation("local world = require(\"@potluck/world@0.6\")\nworld.every(0.1, function() for _, p in world.players() do world.healing(p, 0) end end)");
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let mut herd = w.resource_mut::<Herd>();
        s.start(&starve, &mut herd).unwrap();
    });
    app.world_mut().run_system_once(crate::player::report_pockets).unwrap();
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        w.resource_scope(|w, mut v: Mut<Voxels>| {
            let mut h = w.resource_mut::<Herd>();
            s.tick(&mut v, &mut h, 0.2);
        })
    });
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert_eq!(app.world().resource::<Me>().healing, 0.0);
    app.world_mut().resource_mut::<Me>().health = 10.0;
    for _ in 0..3 {
        app.update();
        std::thread::sleep(Duration::from_millis(50));
    }
    let me = app.world().resource::<Me>();
    assert!(me.health <= 10.0 && me.health > 0.0, "no healing by themselves: {}", me.health);
    assert!(MAX_HEALTH > 10.0);

    // what goes between devices
    for m in [Msg::Healing(0.5), Msg::Piece { creation: "c".into(), id: "food".into(), piece: Some(Piece { text: String::new(), at: "meter".into(), meter: Some((0.5, [1, 2, 3])), icon: None, food: None }) }] {
        let Some(Event::Msg(_, back)) = decode(transport::Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
    }
}

/// Hunger: the bar starts full with some saturation, there's none in
/// creative, and food you carry is eaten when you're hungry (the rest is in
/// the creation's own tests).
#[test]
fn hunger_shows_a_bar_and_eats_what_you_carry() {
    use crate::blocks::by_name;
    home();
    let mut hunger = Library::load().list.remove("hunger").expect("the base game has hunger");
    // a minute from full to empty when still, so it gets hungry quickly
    hunger.knobs.insert("idle".into(), KnobValue::Number(2.0));
    let carrots = by_name("Carrots").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.carry(7, true, &[(carrots, 1)], 0);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&hunger, &mut herd).unwrap();
    let bar = |scripts: &Scripts, pid: u32| scripts.shared.lock().unwrap().ui.pieces.get(&(Some(pid), "hunger".into(), "food".into())).and_then(|p| p.food);
    run(&mut scripts, &mut voxels, &mut herd, 1.5);
    assert_eq!(bar(&scripts, 7), Some((20.0, 5.0)), "full, with some saturation");
    assert_eq!(bar(&scripts, 8), None, "no hunger in creative");
    // 2 minutes from full to empty: saturation goes, then food; nothing is eaten for you
    run(&mut scripts, &mut voxels, &mut herd, 80.0);
    assert_eq!(scripts.carried(7, carrots), 1, "the carrot's still there");
    scripts.set_held(7, carrots.into());
    scripts.use_item(7, Vec3::NEG_Z);
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    assert_eq!(scripts.carried(7, carrots), 0, "ate the carrot");
    let shown = scripts.shared.lock().unwrap().ui.pieces.get(&(Some(7), "hunger".into(), "ate".into())).map(|p| p.text.clone());
    assert_eq!(shown.as_deref(), Some("You ate some carrots."));
    // into creative: the bar goes
    scripts.pocket_changes();
    scripts.set_pockets(7, false, &[], 1000, None);
    run(&mut scripts, &mut voxels, &mut herd, 1.5);
    assert_eq!(bar(&scripts, 7), None);
    assert_eq!(scripts.vms["hunger"].error, None, "{:?}", scripts.vms["hunger"].log);
}

/// world 0.17: Interact looks through water to the block behind it, but
/// with an item in hand it uses the water (a bucket, a rod).
#[test]
fn a_ray_finds_water_before_the_block_behind_it() {
    use crate::blocks::{AIR, STONE, WATER};
    use crate::player::{raycast, water_ahead};
    let mut w = world();
    let (eye, dir) = (Vec3::new(100.5, 110.5, 100.5), Vec3::X);
    for x in 101..106 {
        w.set(IVec3::new(x, 110, 100), AIR);
    }
    w.set(IVec3::new(102, 110, 100), WATER);
    w.set(IVec3::new(104, 110, 100), STONE);
    assert_eq!(raycast(&w, eye, dir, 6.0).map(|h| h.block), Some(IVec3::new(104, 110, 100)), "the block behind the water");
    assert_eq!(water_ahead(&w, eye, dir, 6.0), Some(IVec3::new(102, 110, 100)), "the water in front of it");
    w.set(IVec3::new(102, 110, 100), AIR);
    w.set(IVec3::new(105, 110, 100), WATER);
    assert_eq!(water_ahead(&w, eye, dir, 6.0), None, "water behind a block isn't reached");
}

/// world 0.8 and the Tools creation: a tool in hand digs its kind of block
/// faster on the player's own game, wears with every block it breaks, and
/// breaks when it's worn out; items can't be put down.
#[test]
fn tools_dig_faster_wear_out_and_break() {
    use crate::blocks::{by_name, AIR, STONE};
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::player::Me;
    home();
    let tools = Library::load().list.remove("tools").expect("the base game has tools");
    let thing = |n: &str| crate::items::by_name(n).unwrap();
    let (pick, axe, sword) = (thing("Wooden pickaxe"), thing("Stone axe"), thing("Wooden sword"));
    assert!(crate::items::is_item(pick) && by_name("Wooden pickaxe").is_none() && !crate::items::is_item(STONE.into()), "tools are things to hold, never blocks");
    assert_eq!((pick, crate::items::stack(pick), crate::items::stack(STONE.into())), (crate::items::WOODEN_PICKAXE, 1, 99), "one to a slot");
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.carry(7, true, &[(pick, 1), (axe, 1)], 0);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&tools, &mut herd).unwrap();
    let digging = scripts.digging_changes().expect("the tools say how they dig");
    assert_eq!(digging.len(), 23, "five materials, four kinds each, shears, a sickle and a hammer: {digging:?}");
    let speeds = |b| digging.iter().find(|d| d.0 == b).map(|d| d.1).unwrap();
    assert_eq!(speeds(pick), crate::items::Digging { speeds: [1.0, 2.0, 1.0, 1.0, 1.0], level: 1 }, "a wooden pickaxe digs stone faster");
    assert_eq!((speeds(axe).speeds[2], speeds(axe).level), (3.5, 2), "a stone axe chops faster, and reaches further");
    assert!(scripts.digging_changes().is_none(), "only told again when it changes");

    // on the player's game: faster with the right tool, as usual by hand or with the wrong one
    let mut me = Me::default();
    me.rules.digging = digging.iter().copied().collect();
    me.pockets.0[0] = crate::items::Slot { thing: pick, count: 1 };
    let (oak, dirt) = (by_name("Oak log").unwrap(), by_name("Dirt").unwrap());
    assert_eq!((me.dig_speed(STONE), me.dig_speed(oak), me.dig_speed(dirt)), (2.0, 0.8, 1.0), "a pickaxe digs stone faster, and logs and earth as a hand does");
    me.pockets.0[0].count = 0;
    assert_eq!(me.dig_speed(STONE), 0.3, "an empty slot in survival is an empty hand, which is slow on stone");
    me.pockets.0[0] = crate::items::Slot { thing: axe, count: 1 };
    assert_eq!(me.dig_speed(oak), 3.5);

    // every tool they carry gets a wear bar for its hotbar slot, held or not
    let piece = |scripts: &Scripts, pid: u32, id: &str| scripts.shared.lock().unwrap().ui.pieces.get(&(Some(pid), "tools".into(), id.into())).cloned();
    let carried = |scripts: &Scripts, b: crate::items::Thing| scripts.carried(7, b);
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    assert_eq!(piece(&scripts, 7, "wear:Wooden pickaxe").and_then(|p| p.meter).map(|m| m.0), Some(1.0));
    scripts.set_held(7, pick);
    scripts.set_held(8, pick);
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    assert!(piece(&scripts, 8, "wear:Wooden pickaxe").is_none(), "tools don't wear in creative");
    // every block it breaks wears it, and the 60th breaks it
    let at = IVec3::new(10, 50, 12);
    for _ in 0..30 {
        scripts.player_block(7, at, STONE, AIR);
        scripts.player_block(8, at, STONE, AIR);
    }
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    assert_eq!(piece(&scripts, 7, "wear:Wooden pickaxe").and_then(|p| p.meter).map(|m| m.0), Some(0.5));
    for _ in 0..29 {
        scripts.player_block(7, at, STONE, AIR);
    }
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    assert_eq!(carried(&scripts, pick), 1, "still going after 59");
    scripts.player_block(7, at, STONE, AIR);
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    assert_eq!(carried(&scripts, pick), 0, "worn out after 60");
    assert_eq!(piece(&scripts, 7, "broke").map(|p| p.text).as_deref(), Some("Your wooden pickaxe broke. An anvil mends it."));
    assert_eq!(carried(&scripts, axe), 1, "only the one in hand wears");
    // a sword isn't a tool: no bar
    scripts.set_held(7, sword);
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    assert!(piece(&scripts, 7, "wear:Wooden sword").is_none());
    assert_eq!(scripts.vms["tools"].error, None, "{:?}", scripts.vms["tools"].log);
    // stopping takes its speeds away
    scripts.stop("tools", &mut herd);
    assert_eq!(scripts.digging_changes(), Some(vec![]));

    // the API's edges
    let code = r#"
local world = require("@potluck/world@0.8")
print("kinds " .. world.kind("Stone") .. " " .. world.kind("Oak log") .. " " .. world.kind("Dirt") .. " " .. world.kind("Oak leaves") .. " " .. world.kind("Glass") .. " " .. world.kind("Water") .. " " .. world.kind("Air"))
print("held " .. tostring(world.held(7)))
print(pcall(world.kind, "Gloop") and "mud ok" or "no mud")
print(pcall(world.digging, "Air", { hard = 2 }) and "air ok" or "no air")
print(pcall(world.digging, "Wooden pickaxe", { mud = 2 }) and "kind ok" or "no kind")
print(pcall(world.digging, "Wooden pickaxe", { hard = 11 }) and "fast ok" or "no fast")
print(pcall(world.digging, "Wooden pickaxe", { hard = -1 }) and "slow ok" or "no slow")
world.digging("Stone", { hard = 3 })
world.digging("Stone", { hard = 3, soft = 1 })
world.after(0.1, function()
	print("held now " .. tostring(world.held(7)))
	print(pcall(world.set_block, vector.create(10, 50, 12), "Wooden pickaxe") and "set ok" or "no set")
	world.digging("Stone", nil)
end)
"#;
    scripts.set_held(7, 0);
    scripts.start(&creation(code), &mut herd).unwrap();
    let log = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{log}");
    for want in ["kinds hard wood soft plant glass water air", "held nil", "no mud", "no air", "no kind", "no fast", "no slow"] {
        assert!(log.contains(want), "{want}: {log}");
    }
    assert_eq!(scripts.digging_changes(), Some(vec![(STONE.into(), crate::items::Digging { speeds: [1.0, 3.0, 1.0, 1.0, 1.0], level: 0 })]), "said twice the same, told once");
    scripts.set_held(7, sword);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let log = scripts.vms["test"].log.join("\n");
    assert!(log.contains("held now Wooden sword") && log.contains("no set"), "{log}");
    assert_eq!(scripts.digging_changes(), Some(vec![]), "nil takes it away");
    // what goes between devices
    let m = Msg::Digging(vec![(pick, crate::items::Digging { speeds: [1.0, 2.5, 1.0, 1.0, 1.0], level: 1 })]);
    let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
    assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
}

#[test]
fn ores_need_a_good_enough_pickaxe_and_break_into_what_they_hold() {
    use crate::blocks::{by_name, GLASS, STONE};
    use crate::items::{self, Digging, Drop, Rules};
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::player::Me;
    let (coal, iron, chest) = (crate::blocks::COAL_ORE, crate::blocks::IRON_ORE, crate::blocks::OLD_CHEST);
    assert_eq!((by_name("Coal ore"), by_name("Moonsilver ore"), by_name("Old chest"), by_name("Glowcap")), (Some(coal), Some(crate::blocks::MOONSILVER_ORE), Some(chest), Some(crate::blocks::GLOWCAP)));
    assert_eq!((crate::sound::material(iron).name(), crate::sound::material(chest).name(), crate::sound::material(crate::blocks::GLOWCAP).name()), ("hard", "wood", "plant"));
    assert_eq!((items::by_name("Raw iron"), items::stack(items::RAW_IRON), items::name(items::CRYSTAL)), (Some(items::RAW_IRON), 99, "Crystal"), "what ores give stacks as blocks do");

    // the rules on their own: a level for the kinds a tool digs faster
    let mut rules = Rules::default();
    let (wood, stone) = (items::WOODEN_PICKAXE, items::STONE_PICKAXE);
    rules.digging.insert(wood, Digging { speeds: [1.0, 2.5, 1.0, 1.0, 1.0], level: 1 });
    rules.digging.insert(stone, Digging { speeds: [1.0, 4.0, 1.0, 1.0, 1.0], level: 2 });
    rules.digging.insert(items::STONE_AXE, Digging { speeds: [1.0, 1.0, 4.0, 1.0, 1.0], level: 2 });
    rules.drops.insert(iron, Drop { gives: items::RAW_IRON, least: 1, most: 1, level: 2 });
    rules.drops.insert(coal, Drop { gives: items::COAL, least: 1, most: 3, level: 1 });
    rules.drops.insert(GLASS, Drop { gives: 0, least: 0, most: 0, level: 0 });
    assert!(!rules.can_break(0, iron) && !rules.can_break(wood, iron) && rules.can_break(stone, iron));
    assert!(!rules.can_break(items::STONE_AXE, iron), "an axe's level is for wood");
    assert!(rules.can_break(0, STONE) && rules.can_break(0, GLASS), "blocks with no level break by hand");
    assert_eq!(rules.tool_for(iron), Some(stone));
    assert_eq!(crate::player::needs(&rules, iron), "Iron ore needs a stone pickaxe or better");
    rules.digging.clear();
    assert_eq!(crate::player::needs(&rules, iron), "Iron ore needs a better tool");
    assert_eq!((rules.gives(coal, 0.0), rules.gives(coal, 0.5), rules.gives(coal, 1.0)), (Some((items::COAL, 1)), Some((items::COAL, 2)), Some((items::COAL, 3))));
    assert_eq!((rules.gives(GLASS, 0.5), rules.gives(STONE, 0.5)), (None, Some((items::of_block(STONE), 1))), "nothing, or the block itself");

    // the API, from creations
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.13")
print(pcall(world.drops, "Gloop", { gives = "Coal" }) and "mud ok" or "no mud")
print(pcall(world.drops, "Raw iron", { gives = "Coal" }) and "item ok" or "no item")
print(pcall(world.drops, "Air", {}) and "air ok" or "no air")
print(pcall(world.drops, "Iron ore", { gives = "Water" }) and "water ok" or "no water")
print(pcall(world.drops, "Iron ore", { gives = "Gloop" }) and "gives ok" or "no gives")
print(pcall(world.drops, "Iron ore", { count = 65 }) and "many ok" or "no many")
print(pcall(world.drops, "Iron ore", { count = { 3, 1 } }) and "back ok" or "no back")
print(pcall(world.drops, "Iron ore", { level = 10 }) and "level ok" or "no level")
print(pcall(world.drops, "Iron ore", { colour = "red" }) and "color ok" or "no color")
print(pcall(world.digging, "Stone pickaxe", { hard = 4, level = 1.5 }) and "half ok" or "no half")
world.digging("Stone pickaxe", { hard = 4, level = 2 })
world.drops("Iron ore", { gives = "Raw iron", level = 2 })
world.drops("Coal ore", { gives = "Coal", count = { 1, 2 } })
world.drops("Glass", { gives = false })
world.drops("Gold ore", { level = 3 })
"#;
    scripts.start(&creation(code), &mut herd).unwrap();
    let log = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{log}");
    for want in ["no mud", "no item", "no air", "no water", "no gives", "no many", "no back", "no level", "no color", "no half"] {
        assert!(log.contains(want), "{want}: {log}");
    }
    let drops = scripts.drops_changes().expect("told what blocks give");
    let gold = crate::blocks::GOLD_ORE;
    assert_eq!(
        drops,
        vec![
            (GLASS, Drop { gives: 0, least: 1, most: 1, level: 0 }),
            (coal, Drop { gives: items::COAL, least: 1, most: 2, level: 0 }),
            (iron, Drop { gives: items::RAW_IRON, least: 1, most: 1, level: 2 }),
            (gold, Drop { gives: items::of_block(gold), least: 1, most: 1, level: 3 }),
        ]
    );
    assert_eq!(scripts.digging_changes().map(|d| d[0].1.level), Some(2));
    assert!(scripts.drops_changes().is_none(), "only told again when it changes");
    // another creation that says it later has the last word, until it stops
    let mut other = creation("local world = require(\"@potluck/world@0.13\")\nworld.drops(\"Iron ore\", { gives = \"Coal\" })");
    other.id = "other".into();
    scripts.start(&other, &mut herd).unwrap();
    let rules = scripts.rules();
    assert_eq!(rules.drops[&iron], Drop { gives: items::COAL, least: 1, most: 1, level: 0 });
    scripts.stop("other", &mut herd);
    assert_eq!(scripts.rules().drops[&iron].gives, items::RAW_IRON, "the first one's again");
    scripts.stop("test", &mut herd);
    assert_eq!(scripts.drops_changes(), Some(vec![]), "and none once both stop");
    run(&mut scripts, &mut voxels, &mut herd, 0.1);

    // on the player's game: the block doesn't give until the hand can break it
    let mut me = Me::default();
    me.rules = rules;
    me.pockets.0[0] = crate::items::Slot { thing: wood, count: 1 };
    me.rules.drops.insert(iron, Drop { gives: items::RAW_IRON, least: 1, most: 1, level: 2 });
    assert_eq!(me.dig_speed(iron), 0.0, "a wooden pickaxe makes no headway on iron");
    me.pockets.0[0] = crate::items::Slot { thing: stone, count: 1 };
    assert_eq!(me.dig_speed(iron), 4.0);

    // what goes between devices
    let m = Msg::Drops(drops);
    let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
    assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
}

/// A flat stone pad with open sky over it, for fliers and balloons: its
/// middle and the height of its top.
fn pad(voxels: &mut Voxels) -> (IVec3, i32) {
    let (cx, cz, ground) = (world::GREEN.x as i32 + 80, world::GREEN.z as i32 - 60, 40);
    for x in cx - 14..=cx + 14 {
        for z in cz - 14..=cz + 14 {
            for y in 1..world::WY {
                voxels.set(IVec3::new(x, y, z), if y <= ground { crate::blocks::STONE } else { crate::blocks::AIR });
            }
        }
    }
    (IVec3::new(cx, ground + 1, cz), ground)
}

/// world 0.31: swimmers wander about under water with no gravity, never
/// leave it, rise no higher than its top when told to climb, sink and flop
/// when they're out of it, and carry a rider along the top.
#[test]
fn swimmers_keep_to_the_water() {
    home();
    let mut voxels = world();
    let (mid, ground) = pad(&mut voxels);
    for x in mid.x - 6..=mid.x + 6 {
        for z in mid.z - 6..=mid.z + 6 {
            for y in ground - 6..=ground {
                voxels.set(IVec3::new(x, y, z), crate::blocks::WATER);
            }
        }
    }
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = format!(
        r#"
local world = require("@potluck/world@0.31")
local Fish = world.creature {{ name = "Fish", count = 0, swims = true, rideable = true, speed = 2, body = {{ {{ "body", size = {{ 0.6, 0.4, 0.8 }} }} }} }}
print(pcall(world.creature, {{ name = "Both", count = 0, swims = true, flies = true, body = {{ {{ "b", size = {{ 1, 1, 1 }} }} }} }}) and "both ok" or "not both")
function Fish:used() print("climbing " .. tostring(self:climb(1))) end
world.after(0.1, function()
	world.spawn(Fish, vector.create({x}, {y}, {z}))
	world.spawn(Fish, vector.create({x} + 10, {top}, {z}))
end)
"#,
        x = mid.x as f32 + 0.5,
        y = (ground - 3) as f32,
        z = mid.z as f32 + 0.5,
        top = ground + 1,
    );
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: mid.as_vec3() };
    scripts.players = vec![ada.clone()];
    scripts.start(&creation(&code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    let log = scripts.vms["test"].log.join("\n");
    assert!(log.contains("not both"), "{log}");
    let mut ids: Vec<u64> = herd.bodies.keys().copied().collect();
    ids.sort_by(|a, b| herd.bodies[a].pos.x.total_cmp(&herd.bodies[b].pos.x));
    let (fish, stranded) = (ids[0], ids[1]);
    assert!(herd.bodies[&fish].swims, "a swimmer");
    // wandering for a minute: always in the water, and moving about in it, up and down too
    let mut rng = Rng::new(3);
    let (start, mut lowest, mut highest, mut went) = (herd.bodies[&fish].pos, f32::MAX, f32::MIN, 0.0f32);
    for _ in 0..1200 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
        let b = &herd.bodies[&fish];
        assert!(creatures::in_water(&voxels, b.pos, b.half), "left the water at {}", b.pos);
        assert!(b.vel.y.abs() < 3.0, "no jolts: {}", b.vel.y);
        lowest = lowest.min(b.pos.y);
        highest = highest.max(b.pos.y);
        went = went.max((b.pos - start).length());
    }
    assert!(went > 2.0 && highest - lowest > 0.5, "swam {went}, {lowest} to {highest}");
    // the one put down on the bank never swims off on its own, and stays out of the water's way
    let b = &herd.bodies[&stranded];
    assert!(!creatures::in_water(&voxels, b.pos, b.half) && b.pos.y >= (ground + 1) as f32 - 0.01, "stranded at {}", b.pos);
    // told to climb, it rises to the top and no further
    scripts.event(&mut voxels, &mut herd, fish, "used", &ada);
    assert!(scripts.vms["test"].log.join("\n").contains("climbing true"));
    for _ in 0..400 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
        let b = &herd.bodies[&fish];
        assert!(creatures::in_water(&voxels, b.pos, b.half), "climbed out at {}", b.pos);
    }
    let b = &herd.bodies[&fish];
    assert!(b.pos.y + b.half.y * 0.5 > ground as f32, "at the top: {}", b.pos);
    // a rider is carried along the top
    herd.bodies.get_mut(&fish).unwrap().climb = 0.0;
    herd.bodies.get_mut(&fish).unwrap().rider = Some(7);
    herd.bodies.get_mut(&fish).unwrap().pos.y = (ground - 4) as f32;
    for _ in 0..200 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
    }
    let b = &herd.bodies[&fish];
    assert!(creatures::in_water(&voxels, b.pos, b.half) && b.pos.y + b.half.y + 0.4 >= (ground + 1) as f32, "ridden at {}", b.pos);
}

/// world 0.56: a paddler (a duck) rides low on the water's top without
/// bobbing and walks out onto the bank; a wader (a crab) stays on the bottom.
#[test]
fn paddlers_ride_the_top_and_waders_stay_on_the_bottom() {
    home();
    let mut voxels = world();
    let (mid, ground) = pad(&mut voxels);
    for x in mid.x - 6..=mid.x + 6 {
        for z in mid.z - 6..=mid.z + 6 {
            for y in ground - 3..=ground {
                voxels.set(IVec3::new(x, y, z), crate::blocks::WATER);
            }
        }
    }
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = format!(
        r#"
local world = require("@potluck/world@0.56")
local Duck = world.creature {{ name = "Duck", count = 0, paddles = true, speed = 2, body = {{ {{ "body", size = {{ 0.5, 0.9, 0.7 }} }} }} }}
local Crab = world.creature {{ name = "Crab", count = 0, wades = true, speed = 2, body = {{ {{ "body", size = {{ 0.7, 0.5, 0.5 }} }} }} }}
world.after(0.1, function()
	world.spawn(Duck, vector.create({x}, {y}, {z}))
	world.spawn(Crab, vector.create({x} + 1, {y}, {z}))
end)
"#,
        x = mid.x as f32 + 0.5,
        y = ground as f32 + 2.0,
        z = mid.z as f32 + 0.5,
    );
    scripts.start(&creation(&code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    let mut ids: Vec<u64> = herd.bodies.keys().copied().collect();
    ids.sort_by(|a, b| herd.bodies[a].pos.x.total_cmp(&herd.bodies[b].pos.x));
    let (duck, crab) = (ids[0], ids[1]);
    assert!(herd.bodies[&duck].paddles && herd.bodies[&crab].wades);
    let mut rng = Rng::new(5);
    for i in 0..1200 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
        let (d, c) = (&herd.bodies[&duck], &herd.bodies[&crab]);
        if i > 100 && d.pos.x.abs() < 1.0e6 && (d.pos.x - mid.x as f32).abs() < 5.5 && (d.pos.z - mid.z as f32).abs() < 5.5 {
            // low in the water, its belly under the top, never sunk or lifted clear
            let level = (ground + 1) as f32 - 0.35 * d.half.y;
            assert!((d.pos.y - level).abs() < 0.15, "duck at {} not {level}", d.pos.y);
            assert!(d.vel.y.abs() < 1.0, "no bob: {}", d.vel.y);
        }
        if i > 100 && (c.pos.x - mid.x as f32).abs() < 5.5 && (c.pos.z - mid.z as f32).abs() < 5.5 {
            assert!(c.pos.y < (ground - 2) as f32, "crab floated to {}", c.pos.y);
        }
    }
}

/// world 0.9: fliers float with no gravity and ease into the climb they're
/// told (a rider's view never jolts), riders steer them only in the air, and
/// a creature can become another kind of the same creation.
#[test]
fn fliers_ease_into_their_climb_and_creatures_become_other_kinds() {
    home();
    let mut voxels = world();
    let (mid, ground) = pad(&mut voxels);
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = format!(
        r#"
local world = require("@potluck/world@0.9")
local Bird = world.creature {{ name = "Bird", count = 0, flies = true, rideable = true, speed = 2, body = {{ {{ "body", size = {{ 0.6, 0.4, 0.8 }} }} }} }}
local Egg = world.creature {{ name = "Egg", count = 0, body = {{ {{ "shell", size = {{ 0.3, 0.4, 0.3 }} }} }} }}
function Egg:used() print("an egg " .. tostring(self:climb(1)) .. " " .. tostring(self:on_ground())) end
function Egg:hit()
	self:become(Egg)
	self:become(Bird)
	print("hatched " .. self.kind .. " " .. tostring(self:climb(1)))
	print(pcall(self.become, self, {{ name = "Nobody" }}) and "nobody ok" or "no nobody")
	print(pcall(self.climb, self, 0/0) and "nan ok" or "no nan")
end
function Bird:used() print("a bird, climbing " .. tostring(self:climb(9))) end
world.after(0.1, function() world.spawn(Egg, vector.create({x}, {y}, {z})) end)
"#,
        x = mid.x as f32 + 0.5,
        y = mid.y as f32 + 2.0,
        z = mid.z as f32 + 0.5
    );
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: mid.as_vec3() };
    scripts.players = vec![ada.clone()];
    scripts.start(&creation(&code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 1.5);
    let id = *herd.bodies.keys().next().expect("an egg");
    assert!(herd.bodies[&id].on_ground && !herd.bodies[&id].flies, "the egg fell and landed");
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    let rev = herd.bodies[&id].rev;
    scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    let log = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{log}");
    for want in ["an egg false true", "hatched Bird true", "no nobody", "no nan", "a bird, climbing true"] {
        assert!(log.contains(want), "{want}: {log}");
    }
    let b = &herd.bodies[&id];
    assert!(b.kind == "Bird" && b.flies && b.rideable && b.rev > rev && b.parts[0].name == "body", "{} {}", b.kind, b.rev);
    assert_eq!(b.climb, creatures::MAX_CLIMB, "climbs no faster than the most");

    // rising: no gravity, and the climb eases in a little each step, never jumping
    let mut rng = Rng::new(1);
    herd.bodies.get_mut(&id).unwrap().climb = 1.5;
    let (start, mut last) = (herd.bodies[&id].pos.y, herd.bodies[&id].vel.y);
    for _ in 0..200 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
        let v = herd.bodies[&id].vel.y;
        assert!(v >= last - 1e-4 && v - last <= 0.1 && v <= 1.5 + 1e-4, "{last} to {v}");
        last = v;
    }
    let risen = herd.bodies[&id].pos.y - start;
    assert!((9.0..15.0).contains(&risen) && last > 1.4, "rose {risen}, at {last}");
    // told to hold, it stays where it is
    herd.bodies.get_mut(&id).unwrap().climb = 0.0;
    for _ in 0..200 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
    }
    let held = herd.bodies[&id].pos.y;
    for _ in 0..100 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
    }
    assert!((herd.bodies[&id].pos.y - held).abs() < 0.05 && herd.bodies[&id].vel.y.abs() < 0.01, "hovers");

    // a rider steers it in the air, gathering speed gently
    herd.bodies.get_mut(&id).unwrap().rider = Some(7);
    herd.riders.insert(7, (Vec2::new(0.0, 1.0), 0.0));
    let from = herd.bodies[&id].pos;
    let mut last = Vec2::new(herd.bodies[&id].vel.x, herd.bodies[&id].vel.z).length();
    for _ in 0..60 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
        let v = Vec2::new(herd.bodies[&id].vel.x, herd.bodies[&id].vel.z).length();
        assert!((v - last).abs() <= 0.25, "speed changes by {} in a step", v - last);
        last = v;
    }
    assert!(herd.bodies[&id].pos.z < from.z - 2.0, "flew forward: {} to {}", from.z, herd.bodies[&id].pos.z);
    // down again: landed, it stays put however its rider pushes
    herd.bodies.get_mut(&id).unwrap().climb = -3.0;
    herd.bodies.get_mut(&id).unwrap().pos = Vec3::new(mid.x as f32 + 0.5, herd.bodies[&id].pos.y, mid.z as f32 + 0.5);
    herd.riders.insert(7, (Vec2::ZERO, 0.0));
    for _ in 0..400 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
    }
    let landed = herd.bodies[&id].pos;
    herd.riders.insert(7, (Vec2::new(0.0, 1.0), 0.0));
    assert!(herd.bodies[&id].on_ground && (landed.y - (ground + 1) as f32).abs() < 0.1, "landed at {landed}");
    for _ in 0..12 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
    }
    assert!(herd.bodies[&id].pos.distance(landed) < 0.05, "it doesn't drive about on the ground");
    // and it can't climb out of the world
    herd.bodies.get_mut(&id).unwrap().pos.y = world::WY as f32 + 20.0;
    herd.bodies.get_mut(&id).unwrap().climb = 4.0;
    for _ in 0..200 {
        creatures::step(&mut herd, &voxels, 0.05, &mut rng);
    }
    assert!(herd.bodies[&id].pos.y < world::WY as f32 + creatures::FLY_ABOVE + 0.5, "{}", herd.bodies[&id].pos.y);
}

/// The Hot air balloon: a basket put down fills up into a balloon; its
/// rider holds Burner to rise and lets go to sink, gently; it lands, packs
/// back into a basket, and the world keeps where balloons are.
#[test]
fn a_basket_fills_into_a_balloon_that_rises_lands_and_packs_away() {
    use crate::blocks::{by_name, AIR};
    home();
    let balloon = Library::load().list.remove("balloon").expect("the base game has the balloon");
    let basket = by_name("Balloon basket").unwrap();
    assert!(crate::items::block(basket.into()) == Some(basket) && crate::blocks::is_solid(basket), "a basket is a block to put down");
    let mut voxels = world();
    let (mid, ground) = pad(&mut voxels);
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: mid.as_vec3() + Vec3::new(3.0, 0.0, 0.0) };
    scripts.players = vec![ada.clone()];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.start(&balloon, &mut herd).unwrap();
    assert!(herd.bodies.is_empty(), "no balloons until a basket is put down");
    let piece = |scripts: &Scripts, id: &str| scripts.shared.lock().unwrap().ui.pieces.get(&(Some(7), "balloon".into(), id.into())).map(|p| p.text.clone());
    let log = |scripts: &Scripts| scripts.vms["balloon"].log.join("\n");
    let kind = |herd: &Herd| herd.bodies.values().next().map(|b| b.kind.clone()).unwrap_or_default();

    // put down, it becomes a balloon and fills up
    voxels.set(mid, basket);
    scripts.player_block(7, mid, AIR, basket);
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert_eq!(voxels.at(mid), AIR, "the basket turns into the balloon");
    assert_eq!(kind(&herd), "Balloon (empty)", "{}", log(&scripts));
    let id = *herd.bodies.keys().next().unwrap();
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    assert!(piece(&scripts, "wait").is_some(), "still filling");
    run(&mut scripts, &mut voxels, &mut herd, 1.5);
    assert_eq!(kind(&herd), "Balloon (filling)");
    run(&mut scripts, &mut voxels, &mut herd, 2.5);
    assert_eq!(kind(&herd), "Hot air balloon");
    let b = &herd.bodies[&id];
    assert!(b.rideable && b.flies && b.parts.len() <= 64, "{}", b.parts.len());
    assert!(b.parts.iter().map(|p| p.at.y + p.size.y / 2.0).fold(0.0, f32::max) > 7.5, "a tall envelope");

    // climb in and hold Burner: it rises, easing into it
    herd.bodies.get_mut(&id).unwrap().rider = Some(7);
    scripts.event(&mut voxels, &mut herd, id, "ridden", &ada);
    assert!(piece(&scripts, "aboard").is_some_and(|t| t.contains("Burner") && t.chars().count() <= 60));
    scripts.press(7, "balloon", "burner", true);
    let start = herd.bodies[&id].pos.y;
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert_eq!(kind(&herd), "Hot air balloon (burner on)", "the flame's lit");
    assert_eq!(herd.bodies[&id].rider, Some(7), "still aboard when the flame lights");
    run(&mut scripts, &mut voxels, &mut herd, 6.0);
    let up = herd.bodies[&id].pos.y - start;
    assert!(up > 4.0, "rose {up}");
    assert!(herd.bodies[&id].vel.y <= 1.5 + 1e-4, "no faster than the burner lifts it");
    // let go: the flame's out and it slows, then sinks gently
    scripts.press(7, "balloon", "burner", false);
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert_eq!(kind(&herd), "Hot air balloon");
    assert!(herd.bodies[&id].vel.y > 0.5, "it doesn't stop at once");
    run(&mut scripts, &mut voxels, &mut herd, 6.0);
    assert!((-0.65..0.0).contains(&herd.bodies[&id].vel.y), "sinking slowly: {}", herd.bodies[&id].vel.y);
    // bopped in the air, it won't pack up
    herd.bodies.get_mut(&id).unwrap().rider = None;
    scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    assert!(herd.bodies.contains_key(&id), "not in the air");
    // where it is is kept with the world
    let kept = |scripts: &Scripts| scripts.shared.lock().unwrap().store.get("balloon", "balloons").and_then(|v| v.as_object().map(|a| a.len())).unwrap_or(0);
    assert_eq!(kept(&scripts), 1, "{:?} {}", scripts.shared.lock().unwrap().store.get("balloon", "balloons"), log(&scripts));
    for _ in 0..60 {
        run(&mut scripts, &mut voxels, &mut herd, 1.0);
        if herd.bodies[&id].on_ground {
            break;
        }
    }
    let b = &herd.bodies[&id];
    assert!(b.on_ground && (b.pos.y - (ground + 1) as f32).abs() < 0.1, "landed at {}", b.pos);

    // a restart brings it back full
    let file = std::env::temp_dir().join(format!("potluck-balloons-{}.json", std::process::id()));
    run(&mut scripts, &mut voxels, &mut herd, 5.5);
    scripts.shared.lock().unwrap().store.save(&file);
    let mut again = Scripts::default();
    again.shared.lock().unwrap().store = crate::script::Store::load(&file);
    let _ = std::fs::remove_file(&file);
    let mut fresh = Herd::default();
    again.start(&balloon, &mut fresh).unwrap();
    run(&mut again, &mut voxels, &mut fresh, 0.3);
    assert_eq!(fresh.bodies.values().map(|b| b.kind.as_str()).collect::<Vec<_>>(), ["Hot air balloon"], "{:?}", again.vms["balloon"].log);
    assert!(fresh.bodies.values().next().unwrap().pos.distance(herd.bodies[&id].pos) < 1.0);
    // and a reload doesn't make two
    scripts.start(&balloon, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert_eq!(herd.bodies.len(), 1);

    // landed and empty, a bop packs it back into a basket
    scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    assert!(herd.bodies.is_empty(), "packed up");
    assert_eq!(Some(scripts.carried(7, basket)).filter(|n| *n > 0), Some(1));
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!(kept(&scripts), 0, "and forgotten");
    assert_eq!(scripts.vms["balloon"].error, None, "{}", log(&scripts));
}

/// Woollies in survival: patting one shears it for wool, and it grows back.
#[test]
fn survival_players_shear_woollies_for_wool() {
    use crate::blocks::{by_name, GLASS, STONE};
    home();
    let mut woolly = Library::load().list.remove("woolly").expect("the base game has woollies");
    woolly.knobs.insert("regrow".into(), KnobValue::Number(0.5));
    let wool = by_name("Cream wool").unwrap();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&woolly, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    let id = *herd.bodies.keys().next().expect("woollies");
    let at = herd.bodies[&id].pos;
    let (ada, bo) = (PlayerInfo { id: 7, name: "Ada".into(), pos: at }, PlayerInfo { id: 8, name: "Bo".into(), pos: at });
    scripts.players = vec![ada.clone(), bo.clone()];
    let wool_of = |scripts: &Scripts| scripts.carried(7, wool);
    // creative: just a pat
    scripts.event(&mut voxels, &mut herd, id, "used", &bo);
    assert_eq!(herd.bodies[&id].kind, "Woolly");
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    assert_eq!((herd.bodies[&id].kind.as_str(), wool_of(&scripts)), ("Shorn woolly", 1));
    let shorn = herd.bodies[&id].parts.len();
    // nothing more till it grows back
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    assert_eq!(wool_of(&scripts), 1);
    run(&mut scripts, &mut voxels, &mut herd, 31.0);
    assert_eq!(herd.bodies[&id].kind, "Woolly", "grown back");
    assert!(herd.bodies[&id].parts.len() > shorn);
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    assert_eq!(wool_of(&scripts), 2);
    assert_eq!(scripts.vms["woolly"].error, None, "{:?}", scripts.vms["woolly"].log);
}

/// world 0.7: a creation can hurt a player only down to some health, which
/// their own game works out, since only it knows their health.
#[test]
fn creations_can_hurt_players_only_down_to_some_health() {
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::player::{Me, MAX_HEALTH};
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.7")
world.after(0.1, function()
	print("hurt " .. tostring(world.hurt(7, 4, { down_to = 10 })) .. " " .. tostring(world.hurt(7, 3, { down_to = 10 })) .. " " .. tostring(world.hurt(7, 2)) .. " " .. tostring(world.hurt(7, 1, {})))
	print("heal " .. tostring(world.heal(7, 1, { down_to = 5 })))
	print("creative " .. tostring(world.hurt(8, 3, { down_to = 10 })))
	print(pcall(world.hurt, 7, 1, { down_to = 21 }) and "over ok" or "no over")
	print(pcall(world.hurt, 7, 1, { down_to = -1 }) and "under ok" or "no under")
	print(pcall(world.hurt, 7, 1, { down_to = 0/0 }) and "nan ok" or "no nan")
end)
"#;
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    let l = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{l}");
    for want in ["hurt true true true true", "heal true", "creative false", "no over", "no under", "no nan"] {
        assert!(l.contains(want), "{want}: {l}");
    }
    // the plain ones together (a heal has no down_to), then the ones that stop at 10
    assert_eq!(scripts.health_changes(), vec![(7, -2.0, 0.0), (7, -7.0, 10.0)]);

    // the host's own game: it stops at 10, and doesn't hurt at all below it
    for survival in [true, false] {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::sim(&mut app, crate::SEED);
        app.insert_resource(Settings { survival, ..default() }).insert_resource(Me::default());
        app.init_resource::<crate::input::Controls>().init_resource::<crate::ui::Focus>().init_resource::<crate::ui::Toasts>();
        app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
        let bite = creation("local world = require(\"@potluck/world@0.7\")\nworld.after(0.1, function() for _, p in world.players() do world.hurt(p, 15, { down_to = 10 }) end end)");
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            let mut herd = w.resource_mut::<Herd>();
            s.start(&bite, &mut herd).unwrap();
        });
        app.world_mut().run_system_once(crate::player::report_pockets).unwrap();
        app.world_mut().run_system_once(crate::game::host_step).unwrap();
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            w.resource_scope(|w, mut v: Mut<Voxels>| {
                let mut h = w.resource_mut::<Herd>();
                s.tick(&mut v, &mut h, 0.2);
            })
        });
        app.world_mut().run_system_once(crate::game::host_step).unwrap();
        let me = app.world().resource::<Me>();
        assert_eq!((me.health_due, me.hurts.clone()), (0.0, if survival { vec![(15.0, 10.0)] } else { vec![] }), "survival {survival}");
        app.world_mut().resource_mut::<Me>().hurts = vec![(15.0, 10.0)]; // as if sent anyway
        app.world_mut().run_system_once(crate::player::walk).unwrap();
        let me = app.world().resource::<Me>();
        assert_eq!((me.health, me.hurts.len()), (if survival { 10.0 } else { MAX_HEALTH }, 0), "survival {survival}");
        // at or below it, nothing happens, not even the flash
        let mut me = app.world_mut().resource_mut::<Me>();
        me.health = 8.0;
        me.hurt = 9.0;
        me.hurts = vec![(3.0, 10.0)];
        app.world_mut().run_system_once(crate::player::walk).unwrap();
        let me = app.world().resource::<Me>();
        assert!(me.health == 8.0 && me.hurt >= 9.0 && me.hurts.is_empty(), "survival {survival}: {} {}", me.health, me.hurt);
    }

    // what goes between devices
    let m = Msg::HurtTo(7.0, 10.0);
    let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
    assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
}

/// The Gnome Gardeners tell survival players how to get by.
#[test]
fn gnomes_tell_survival_players_how_to_get_by() {
    home();
    let gnome = Library::load().list.remove("gnome").expect("the base game has the gnomes");
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO };
    scripts.players = vec![ada.clone(), bo.clone()];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    scripts.start(&gnome, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    let id = herd.bodies.values().find(|b| b.creation == "gnome").map(|b| b.id).expect("a gardener");
    let asked = |scripts: &Scripts, pid: u32| scripts.shared.lock().unwrap().ui.panels.get(&pid).and_then(|q| q.front().cloned());
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    scripts.event(&mut voxels, &mut herd, id, "used", &bo);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let (a, b) = (asked(&scripts, 7).unwrap(), asked(&scripts, 8).unwrap());
    assert_eq!(a.choices.last().map(String::as_str), Some("Getting by"), "{:?}", a.choices);
    assert_eq!(b.choices.last().map(String::as_str), Some("Playing together"), "{:?}", b.choices);
    scripts.answer(7, a.ask, Some(a.choices.len() as u32 - 1));
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let topic = asked(&scripts, 7).unwrap();
    assert!(topic.text.contains("workbench") && topic.text.ends_with("can't bear light."), "{}", topic.text);
    // and each player is welcomed with the island's story, once
    run(&mut scripts, &mut voxels, &mut herd, 7.0);
    let welcomed = |scripts: &Scripts, pid: u32| scripts.shared.lock().unwrap().ui.panels.get(&pid).map(|q| q.iter().filter(|p| p.title == "Welcome to the Green").count()).unwrap_or(0);
    assert_eq!(welcomed(&scripts, 8), 1, "Bo is welcomed");
    // the whole welcome arrives, not its first 300 letters
    let whole = scripts.shared.lock().unwrap().ui.panels.get(&8).and_then(|q| q.iter().find(|p| p.title == "Welcome to the Green").map(|p| p.text.clone())).unwrap_or_default();
    assert!(whole.chars().count() > 300 && whole.contains("something under the deepest vaults keeps the dark.") && whole.ends_with("say what's next."), "{whole}");
    let greeted = scripts.shared.lock().unwrap().store.get("gnome", "greeted").cloned().unwrap_or_default();
    assert!(greeted.get("Ada").is_some() && greeted.get("Bo").is_some(), "{greeted}");
    assert_eq!(scripts.vms["gnome"].error, None);
}

/// One message to the dev bridge over HTTP, answered while this thread plays
/// the game's part: (status, body, helpers who said hello).
fn bridge_post(open: &crate::bridge::Open, cx: &mut crate::bridge::Cx, method: &str, headers: &str, body: &str) -> (u16, String, Vec<String>) {
    use crate::bridge::{answer, Call};
    let port = open.port;
    let host = if headers.lines().any(|l| l.to_ascii_lowercase().starts_with("host:")) { String::new() } else { format!("Host: 127.0.0.1:{port}\r\n") };
    let req = format!("{method} /mcp HTTP/1.1\r\n{host}{headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        let _ = tx.send(out);
    });
    let mut hellos = Vec::new();
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        for call in open.calls() {
            match call {
                Call::Hello(who) => hellos.push(who),
                Call::Tool { name, args, reply } => {
                    let _ = reply.send(answer(&name, &args, cx));
                }
            }
        }
        if let Ok(out) = rx.try_recv() {
            let (head, body) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
            let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            return (status, body.to_string(), hellos);
        }
        assert!(Instant::now() < until, "the dev bridge never answered");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A tool call to the dev bridge: (its text, whether it's an error).
fn bridge_tool(open: &crate::bridge::Open, cx: &mut crate::bridge::Cx, tool: &str, args: serde_json::Value) -> (String, bool) {
    let body = serde_json::json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": tool, "arguments": args } }).to_string();
    let (status, body, _) = bridge_post(open, cx, "POST", "", &body);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let result = &v["result"];
    let text = result["content"].as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n");
    (text, result["isError"].as_bool().unwrap())
}

/// The dev bridge: a coding helper on this computer makes a creation in the
/// player's folder, starts it, reads its log, runs a line in it, turns a
/// knob, looks around and sees a mistake's line, all over MCP; nothing but
/// programs on this computer can reach it.
#[test]
fn a_coding_helper_works_on_creations_through_the_dev_bridge() {
    use crate::bridge::{self, Cx};
    use serde_json::json;
    home();
    let id = "bridge-moths";
    let dir = crate::creations::my_folder().join(id);
    struct Gone(std::path::PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _gone = Gone(dir.clone());
    let open = bridge::listen(0).unwrap();
    let mut voxels = world();
    let (mid, _) = pad(&mut voxels);
    let mut lib = Library::load();
    let (mut scripts, mut herd, mut net) = (Scripts::default(), Herd::default(), crate::net::Net::default());
    let (mut toasts, mut edits) = (crate::ui::Toasts::default(), crate::KnobEdits::default());
    let mut me = crate::player::Me::default();
    me.pos = mid.as_vec3() + Vec3::new(3.0, 0.0, 0.0);
    let mut cx = Cx { lib: &mut lib, scripts: &mut scripts, herd: &mut herd, net: &mut net, toasts: &mut toasts, voxels: &mut voxels, edits: &mut edits, me: Some(&me), halves: None, in_world: true, survival: false, maker: "Ada".into(), day: 0.5 };

    // the handshake
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test helper", "version": "1" } } }).to_string();
    let (status, body, hellos) = bridge_post(&open, &mut cx, "POST", "", &hello);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(v["result"]["serverInfo"]["name"], "potluck");
    assert!(v["result"]["instructions"].as_str().unwrap().contains(&crate::creations::my_folder().display().to_string()), "says where creations go");
    assert_eq!(hellos, vec!["test helper".to_string()]);
    let (status, ..) = bridge_post(&open, &mut cx, "POST", "", &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());
    assert_eq!(status, 202, "notifications get no answer");
    let ping = json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }).to_string();
    // only this computer: not a name pointed at it, not a web page
    assert_eq!(bridge_post(&open, &mut cx, "POST", "Host: evil.example\r\n", &ping).0, 403);
    assert_eq!(bridge_post(&open, &mut cx, "POST", "Origin: http://evil.example\r\n", &ping).0, 403);
    assert_eq!(bridge_post(&open, &mut cx, "POST", &format!("Origin: http://localhost:{}\r\n", open.port), &ping).0, 200);
    assert_eq!(bridge_post(&open, &mut cx, "GET", "", "").0, 405, "no stream from the bridge");
    let (_, body, _) = bridge_post(&open, &mut cx, "POST", "", &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }).to_string());
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let names: Vec<&str> = v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["creations", "guide", "new_game", "reload", "log", "run", "test", "check", "publish", "tweak", "look_around", "find_parts", "numbers", "saves", "hud_preview", "play", "screenshot"]);
    let (_, body, _) = bridge_post(&open, &mut cx, "POST", "", &json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "fly" } }).to_string());
    assert!(body.contains("-32602"), "an unknown tool is a protocol error: {body}");

    // a new creation, made in the player's folder and started by the helper
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("potluck.toml"), "name = \"Lantern moths\"\nby = \"a helper\"\nkind = \"creature\"\nmain = \"main.luau\"\n").unwrap();
    let code = |bad: bool| {
        format!(
            r##"local world = require("@potluck/world")
local tweak = require("@potluck/tweak")
{}
local knobs = tweak {{ glow = {{ 2, min = 0, max = 5, label = "Glow" }} }}
print("moths awake")
local Moth = world.creature {{
	name = "Lantern moth",
	count = 2,
	home = {{ {}, {}, {} }},
	size = {{ 0.5, 0.5, 0.5 }},
	body = {{ {{ "wing", size = {{ 0.5, 0.1, 0.3 }}, at = {{ 0, 0.25, 0 }}, color = "#ffd27f" }} }},
}}
function Moth:spawned()
	self.flaps = 0
end
function Moth:tick(dt)
	self.flaps += 1
end
"##,
            if bad { "local oops = = 1" } else { "" },
            mid.x,
            mid.y,
            mid.z
        )
    };
    std::fs::write(dir.join("main.luau"), code(false)).unwrap();
    let (text, err) = bridge_tool(&open, &mut cx, "reload", json!({ "creation": id }));
    assert!(!err && text.contains("Lantern moths is running") && text.contains("Lantern moth"), "{text}");
    assert!(dir.join("AGENTS.md").is_file() && dir.join("types/potluck.d.luau").is_file(), "a new folder gets the guide and types");
    assert!(cx.lib.running.iter().any(|r| r == id));
    run(cx.scripts, cx.voxels, cx.herd, 0.5);
    assert_eq!(cx.herd.bodies.values().filter(|b| b.creation == id).count(), 2);
    let (text, err) = bridge_tool(&open, &mut cx, "log", json!({ "creation": id }));
    assert!(!err && text.contains("moths awake"), "{text}");
    // a line run inside it sees what it sees, and prints to its log
    let (text, err) = bridge_tool(&open, &mut cx, "run", json!({ "creation": id, "code": "print('hello from run') local world = require('@potluck/world') return #world.creatures(), 'ok'" }));
    assert!(!err && text.contains("hello from run") && text.contains("returned: 2, \"ok\""), "{text}");
    assert!(cx.scripts.vms[id].log.iter().any(|l| l == "hello from run"));
    let (text, err) = bridge_tool(&open, &mut cx, "run", json!({ "creation": id, "code": "error('nope')" }));
    assert!(err && text.contains("nope"), "{text}");
    assert!(cx.scripts.vms[id].error.is_none(), "a helper's mistake isn't the creation's");
    // the world near the player, with what the moths' code keeps on them
    let (text, err) = bridge_tool(&open, &mut cx, "look_around", json!({}));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}"));
    assert!(!err && v["in_world"] == true && v["you"]["mode"] == "build");
    let moths: Vec<&serde_json::Value> = v["creatures"].as_array().unwrap().iter().filter(|c| c["creation"] == id).collect();
    assert_eq!(moths.len(), 2, "{text}");
    assert!(moths[0]["fields"]["flaps"].as_f64().unwrap() >= 1.0, "{text}");
    assert_eq!(v["blocks_within_8"]["Stone"].as_u64().map(|n| n > 0), Some(true), "{text}");
    // knobs, as Tweak turns them
    let (text, err) = bridge_tool(&open, &mut cx, "tweak", json!({ "creation": id, "knob": "glow", "value": 4 }));
    assert!(!err && text.contains("Glow"), "{text}");
    assert!(matches!(cx.edits.0.last(), Some((c, k, KnobValue::Number(n))) if c == id && k == "glow" && *n == 4.0));
    assert!(bridge_tool(&open, &mut cx, "tweak", json!({ "creation": id, "knob": "glow", "value": true })).1, "a number knob takes numbers");
    // a mistake says where, and the last good version keeps running
    std::fs::write(dir.join("main.luau"), code(true)).unwrap();
    let (text, err) = bridge_tool(&open, &mut cx, "reload", json!({ "creation": id }));
    assert!(err && text.contains("main.luau:3") && text.contains("still running"), "{text}");
    run(cx.scripts, cx.voxels, cx.herd, 0.3);
    assert_eq!(cx.herd.bodies.values().filter(|b| b.creation == id).count(), 2, "the moths are still about");
    let (text, _) = bridge_tool(&open, &mut cx, "creations", json!({}));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mine = v["creations"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap();
    assert!(mine["running"] == true && mine["folder"].as_str().is_some() && mine["knobs"]["glow"]["label"] == "Glow" && mine["error"].as_str().is_some_and(|e| e.contains("main.luau:3")), "{mine}");
    // its budgets, as Look inside shows them
    let budgets = mine["budgets"].as_str().unwrap_or_default();
    assert!(budgets.starts_with("a tick takes ") && budgets.contains("of its 15") && budgets.contains("of 32 MB"), "{budgets}");
    assert!(cx.scripts.vms[id].tick_ms > 0.0, "its ticks are timed");
    assert!(v["creations"].as_array().unwrap().iter().any(|c| c["id"] == "mossback" && c["origin"] == "the base game"));
    let (text, err) = bridge_tool(&open, &mut cx, "guide", json!({}));
    assert!(!err && text.contains("@potluck/world"));
    // its own tests, from its folder as saved, in a copy of the world
    let (text, err) = bridge_tool(&open, &mut cx, "test", json!({ "creation": id }));
    assert!(err && text.contains("has no test.luau"), "{text}");
    std::fs::write(dir.join("main.luau"), code(false)).unwrap();
    let tests = r##"local test = require("@potluck/test@0.1")
local world = require("@potluck/world")
test.case("two moths", function()
	test.same(#world.creatures(test.kind("Lantern moth")), 2, "moths")
end)
test.case("three moths", function()
	test.same(#world.creatures(), 3, "moths")
end)
"##;
    std::fs::write(dir.join("test.luau"), tests).unwrap();
    let before = cx.herd.bodies.len();
    let (text, err) = bridge_tool(&open, &mut cx, "test", json!({ "creation": id }));
    assert!(!err && text.contains("1 of 2 cases passed") && text.contains("FAIL  three moths: test.luau:7: moths: got 2, wanted 3"), "{text}");
    assert_eq!(cx.herd.bodies.len(), before, "the world's own creatures are left alone");
    let (text, err) = bridge_tool(&open, &mut cx, "test", json!({ "creation": "balloon" }));
    assert!(!err && text.contains("5 of 5 cases passed"), "{text}");
    // the type checker, on the folder as saved
    let (text, err) = bridge_tool(&open, &mut cx, "check", json!({ "creation": "balloon" }));
    assert!(!err && text.contains("found nothing it's sure is wrong"), "{text}");
    std::fs::write(dir.join("main.luau"), "local world = require(\"@potluck/world\")\nworld.spwan()\n").unwrap();
    let (text, err) = bridge_tool(&open, &mut cx, "check", json!({ "creation": id }));
    assert!(!err && text.contains("sure of 1 thing\nmain.luau line 2: world has no spwan (did you mean world.spawn?)"), "{text}");
    // a screenshot needs the game's screen, which this test hasn't got
    assert!(bridge_tool(&open, &mut cx, "screenshot", json!({})).1);
    drop(open);
}

// ---------- the map, waypoints, teleporting and chat ----------

#[test]
fn the_map_shows_the_world_from_above_and_keeps_up_with_changes() {
    use crate::map::{self, Column, MapImage, Palette};
    let mut v = world();
    let mut m = MapImage::default();
    m.draw_all(&v);
    // the sea round the island is the sea's blue; the hill at the start isn't
    let sea = m.at(2.0, 2.0);
    assert!(sea[2] > sea[0], "the sea far out is blue: {sea:?}");
    let (sx, sz) = (world::START.x, world::START.z);
    assert_ne!(m.at(sx, sz), sea, "land at the start");
    assert_eq!(m.height(sx, sz), v.top(sx as i32, sz as i32), "heights from above are the ground's");
    // deeper water is darker, and a hill's north face lighter than its south
    let p = Palette::default();
    let shallow = map::shade(&p, Column { block: crate::blocks::SAND, y: 17, water: 1 }, 17);
    let deep = map::shade(&p, Column { block: crate::blocks::SAND, y: 10, water: 8 }, 10);
    assert!(deep.iter().take(3).map(|&c| c as u32).sum::<u32>() < shallow.iter().take(3).map(|&c| c as u32).sum::<u32>());
    let up = map::shade(&p, Column { block: crate::blocks::GRASS, y: 30, water: 0 }, 28);
    let down = map::shade(&p, Column { block: crate::blocks::GRASS, y: 30, water: 0 }, 32);
    assert!(up[1] > down[1], "a column above its north neighbor is lit");
    // a tower built: its column, and only near it, is drawn again
    let (x, z) = (sx as i32 + 3, sz as i32 + 3);
    let top = v.top(x, z);
    for y in top + 1..top + 9 {
        v.set(IVec3::new(x, y, z), crate::blocks::PLANKS);
    }
    let rev = m.rev;
    let here = Vec2::new(sx, sz);
    m.draw_changes(&mut v, here);
    assert_eq!(m.height(x as f32, z as f32), top + 8);
    assert!(m.rev > rev && v.map_dirty.is_empty());
    // land past the island is drawn as it comes in, and kept when the map
    // moves away from it and back
    let far = IVec2::new(world::CX + 4, 3);
    let (fx, fz) = ((far.x * world::CHUNK + 9) as f32, (far.y * world::CHUNK + 9) as f32);
    assert_eq!(m.at(fx, fz), map::UNSEEN, "nobody's been there");
    v.ensure(far);
    m.draw_changes(&mut v, here);
    assert_ne!(m.at(fx, fz), map::UNSEEN, "drawn once it's made");
    assert_eq!(m.height(fx, fz), map::surface(&v, fx as i32, fz as i32, world::WY - 1).top());
    let seen = m.at(fx, fz);
    m.follow(&v, Vec2::new(5000.0, 5000.0));
    assert!(m.origin.x > 4000, "the picture follows the player");
    v.unload(far);
    m.follow(&v, here);
    assert_eq!(m.at(fx, fz), seen, "and what was seen is kept");
    // a different world is drawn whole
    let other = world::generate(7);
    let mut other = other;
    m.draw_changes(&mut other, here);
    assert_eq!(m.height(sx, sz), other.top(sx as i32, sz as i32));
}

#[test]
fn under_a_roof_the_map_shows_the_level_youre_on() {
    use crate::map;
    let mut v = world();
    let (x, z) = (world::START.x as i32, world::START.z as i32);
    let floor = v.top(x, z);
    let eye = Vec3::new(x as f32 + 0.5, floor as f32 + 2.6, z as f32 + 0.5);
    assert_eq!(map::roof_level(&v, eye), None, "out under the sky");
    for dx in -2..=2 {
        for dz in -2..=2 {
            v.set(IVec3::new(x + dx, floor + 5, z + dz), crate::blocks::PLANKS);
        }
    }
    assert_eq!(map::roof_level(&v, eye), Some(floor + 2), "a roof over you and round you");
    let mut m = map::MapImage::default();
    m.draw_all(&v);
    let from_above = m.at(x as f32, z as f32);
    m.show_level(&v, map::roof_level(&v, eye), Vec2::new(eye.x, eye.z));
    assert_ne!(m.at(x as f32, z as f32), from_above, "the floor, not the roof");
}

#[test]
fn the_minimap_is_round_with_you_in_the_middle() {
    use crate::map::{self, Dot, MapImage};
    let v = world();
    let mut m = MapImage::default();
    m.draw_all(&v);
    let size = 64;
    let mut out = vec![0u8; size * size * 4];
    let me = Vec2::new(world::START.x, world::START.z);
    let friend = Dot { at: me + Vec2::new(10.0, 0.0), rgb: [255, 0, 255], r: 3.0 };
    map::draw_minimap(&mut out, size, &m, me, map::facing(0.0), false, 1.0, &[friend], map::Frame::Round);
    let px = |x: usize, y: usize| &out[(y * size + x) * 4..(y * size + x) * 4 + 4];
    assert_eq!(px(0, 0)[3], 0, "outside the circle is clear");
    assert_eq!(px(32, 30), &[255, 255, 255, 255][..], "the arrow is in the middle");
    assert!(px(42, 32)[0] > 200 && px(42, 32)[1] < 80, "a friend ten blocks east is ten pixels right: {:?}", px(42, 32));
    // turned with you, facing east: the friend is straight up
    let mut out2 = vec![0u8; size * size * 4];
    map::draw_minimap(&mut out2, size, &m, me, Vec2::X, true, 1.0, &[Dot { at: me + Vec2::new(20.0, 0.0), rgb: [255, 0, 255], r: 3.0 }], map::Frame::Round);
    let p = &out2[(12 * size + 32) * 4..(12 * size + 32) * 4 + 4];
    assert!(p[0] > 200 && p[1] < 80, "ahead is up: {p:?}");
    assert_eq!(map::next_zoom("far"), "off");
    assert_eq!(map::zoom_of("off"), 0.0);
}

#[test]
fn waypoints_are_kept_for_each_world_and_know_where_youve_stood() {
    use crate::waypoints::{world_key, Kind, Waypoints};
    home();
    let mut w = Waypoints::load();
    w.here = world_key(true, None, 26);
    assert_eq!(w.here, "seed 26");
    let home_at = IVec3::new(100, 30, 100);
    let a = w.add("Home", home_at, true, Kind::Mine).unwrap();
    let b = w.add("", IVec3::new(200, 0, 50), false, Kind::Mine).unwrap();
    assert_eq!(w.get(b).unwrap().name, "Place 2", "a name when none is given");
    assert_eq!(w.next_name(), "Place 1");
    assert!(w.get(a).unwrap().stood && !w.get(b).unwrap().stood);
    assert_ne!(w.get(a).unwrap().color, w.get(b).unwrap().color, "neighbors differ");
    // marked on the map, it gets its height when you stand there
    assert!(w.stand(Vec3::new(201.0, 41.0, 51.0)));
    assert_eq!(w.get(b).unwrap().at, [200, 41, 50]);
    assert!(w.get(b).unwrap().stood);
    w.fell(IVec3::new(5, 20, 5));
    w.fell(IVec3::new(6, 21, 6));
    let fell: Vec<_> = w.list().iter().filter(|p| p.kind == Kind::Fell).collect();
    assert_eq!(fell.len(), 1, "one mark for where you fell, moved");
    assert_eq!((fell[0].at, fell[0].letter()), ([6, 21, 6], "X".to_string()));
    w.save();
    // another world has its own
    let mut again = Waypoints::load();
    again.here = world_key(true, Some("Play.Example.org:47126/"), 26);
    assert!(again.list().is_empty(), "{:?}", again.list());
    assert!(again.add("Spawn", IVec3::new(1, 1, 1), true, Kind::Mine).is_some());
    again.here = "seed 26".into();
    assert_eq!(again.list().len(), 3, "saved and loaded");
    again.remove(a);
    assert_eq!(again.list().len(), 2);
    again.here = String::new();
    assert!(again.add("Nowhere", IVec3::ZERO, true, Kind::Mine).is_none(), "outside a world there's nowhere to mark");
}

#[test]
fn teleporting_is_free_in_build_mode_and_earned_in_survival() {
    use crate::waypoints::{may_go, Goal, WAIT};
    let mine = Goal::Waypoint { stood: true };
    let unseen = Goal::Waypoint { stood: false };
    assert_eq!(may_go(&Goal::Spot, false, true, false, 0.0), Ok(0.0), "anywhere at once when building");
    assert_eq!(may_go(&Goal::Player, false, true, false, 50.0), Ok(0.0));
    assert_eq!(may_go(&mine, true, true, false, 0.0), Ok(WAIT), "your own places, after standing still");
    assert!(may_go(&unseen, true, true, false, 0.0).unwrap_err().contains("stood"));
    assert!(may_go(&Goal::Spot, true, true, false, 0.0).is_err());
    assert!(may_go(&Goal::Player, true, true, false, 0.0).is_err());
    assert!(may_go(&mine, true, true, false, 12.0).unwrap_err().contains("12 s"), "and not again straight away");
    assert!(may_go(&mine, false, false, false, 0.0).is_err(), "a world can turn it off");
    assert!(may_go(&mine, false, true, true, 0.0).is_err(), "not while riding");
}

#[test]
fn a_trip_fades_lands_on_open_ground_and_stops_if_you_move() {
    use crate::player::Me;
    use crate::waypoints::{landing, Travel, REST};
    let mut v = world();
    let (x, z) = (world::START.x as i32 + 20, world::START.z as i32 - 10);
    // a spot picked on the map lands on the ground, never in it
    let at = landing(&v, Vec3::new(x as f32, 0.0, z as f32), false);
    let feet = at.floor().as_ivec3();
    assert!(!crate::blocks::is_solid(v.at(feet)) && !crate::blocks::is_solid(v.at(feet + IVec3::Y)), "room to stand");
    assert!(crate::blocks::is_solid(v.at(feet - IVec3::Y)) || v.at(feet - IVec3::Y) == crate::blocks::WATER, "something under you");
    // a waypoint in a cave lands in the cave; one now filled in, on top
    let top = v.top(x, z);
    for y in top - 6..=top - 4 {
        v.set(IVec3::new(x, y, z), crate::blocks::AIR);
    }
    let cave = landing(&v, Vec3::new(x as f32, (top - 6) as f32, z as f32), true);
    assert_eq!(cave.y.floor() as i32, top - 6);
    let buried = landing(&v, Vec3::new(x as f32, (top - 20) as f32, z as f32), true);
    assert!(buried.y > top as f32, "not inside the rock");

    // survival: stand still, the screen goes dark, you're there, it comes back
    let mut me = Me::default();
    me.respawn(&v, None);
    let mut t = Travel::default();
    t.start(&me, Vec3::new(x as f32, 0.0, z as f32), false, "the hill", 3.0);
    let mut said = vec![];
    let mut darkest: f32 = 0.0;
    for _ in 0..200 {
        said.extend(t.step(0.05, &mut me, &v, true));
        darkest = darkest.max(t.dark);
    }
    assert!(!t.going() && t.dark == 0.0, "the trip is over and the screen clear");
    assert_eq!(darkest, 1.0, "the screen went dark rather than the camera moving");
    assert_eq!(me.pos.floor().as_ivec3().xz(), IVec2::new(x, z));
    assert!(said.iter().any(|s| s.contains("the hill")));
    assert!(t.rest > REST - 10.0, "a rest before the next");
    // moving while it counts down stops it
    let mut t = Travel::default();
    t.start(&me, Vec3::new(10.0, 0.0, 10.0), false, "far", 3.0);
    t.step(0.05, &mut me, &v, true);
    me.pos.x += 2.0;
    let stop = t.step(0.05, &mut me, &v, true);
    assert!(stop.is_some_and(|s| s.contains("Stopped")) && !t.going());
}

#[test]
fn chat_hides_listed_words_sends_nothing_flagged_from_younger_players_and_slows_floods() {
    use crate::chat::{Chat, Say, Speaker};
    let mut chat = Chat::default();
    let say = |t: &str| Say { text: t.into(), place: None };
    let drew = Speaker { id: 2, name: "Drew", young: false };
    let l = chat.hear(Speaker { ..drew }, say("well   that's   fucking great"), true, 0.0).unwrap();
    assert_eq!(l.text, "well that's ******* great", "tidied and hidden");
    let l = chat.hear(Speaker { ..drew }, say("what a SH1T idea"), true, 1.0).unwrap();
    assert_eq!(l.text, "what a **** idea", "look-alikes too");
    let l = chat.hear(Speaker { ..drew }, say("a classic class assessment in Scunthorpe"), true, 2.0).unwrap();
    assert_eq!(l.text, "a classic class assessment in Scunthorpe", "and not words that only hold one");
    chat.hear(Speaker { ..drew }, say("four"), true, 3.0).unwrap();
    chat.hear(Speaker { ..drew }, say("five"), true, 4.0).unwrap();
    assert!(chat.hear(Speaker { ..drew }, say("six"), true, 5.0).unwrap_err().contains("Slow down"));
    assert!(chat.hear(Speaker { ..drew }, say("later"), true, 20.0).is_ok(), "a while later is fine");
    assert!(chat.hear(Speaker { ..drew }, say("   "), true, 30.0).is_err(), "nothing to say");
    assert!(chat.hear(Speaker { ..drew }, say("hello"), false, 40.0).unwrap_err().contains("off"), "a world can turn chat off");

    let cy = Speaker { id: 3, name: "Cy", young: true };
    let not_sent = Err(crate::chat::NOT_SENT.to_string());
    for bad in ["oh shit", "what a SH1T idea", "sh!t", "a blow - job"] {
        assert_eq!(chat.hear(Speaker { ..cy }, say(bad), true, 0.0), not_sent, "{bad}: not starred, not sent");
    }
    let hill = Say { text: "look".into(), place: Some(crate::chat::Place { name: "Shit hill".into(), at: [10, 30, 10] }) };
    assert_eq!(chat.hear(Speaker { ..cy }, hill, true, 0.0), not_sent, "nor a place's name");
    assert!(chat.hear(Speaker { ..cy }, say("oh shit"), true, 0.0).unwrap_err().contains("Slow down"), "tries count");
    let mut loose = Chat::default();
    loose.use_words("blast");
    for bad in ["blast it", "oh shit"] {
        assert_eq!(loose.hear(Speaker { ..cy }, say(bad), true, 0.0), not_sent, "{bad}: by the world's list and the game's own");
    }
    let l = chat.hear(Speaker { ..cy }, say("come and see my   castle by the river"), true, 20.0).unwrap();
    assert_eq!((l.text.as_str(), &l.plain), ("come and see my castle by the river", &None), "anything else, in their own words");
    assert!(l.young && !l.may_leave(), "a younger player's lines stay in the world");
    chat.keep(l, 1.0);
    // a place, with its name tidied
    let l = chat.hear(Speaker { ..drew }, Say { text: String::new(), place: Some(crate::chat::Place { name: "  the   mill ".into(), at: [10, 30, 10] }) }, true, 50.0).unwrap();
    assert_eq!(l.place.as_ref().unwrap().name, "the mill");
    assert!(l.may_leave());
    chat.keep(l, 50.0);
    assert!(chat.hear(Speaker { ..drew }, Say { text: String::new(), place: Some(crate::chat::Place { name: "x".into(), at: [crate::world::BORDER + 5, 30, 10] }) }, true, 60.0).is_err(), "places in the world only");
    assert_eq!(chat.places(99).len(), 1);
    assert_eq!(chat.outbox.len(), 1, "only Drew's line may go to a bridge");
}

#[test]
fn chats_list_hides_words_and_phrases_and_nothing_the_game_says() {
    let words = crate::chat::Words::default();
    for (said, shown) in [
        ("a blow job, Blow-Jobs", "a **** ***, ****-****"),
        ("they blow. Job done", "they blow. Job done"),
        ("sh!t! f u c k you", "****! * * * * you"),
        ("f.u.c.k, blow  job, blow - job, hand...job", "*.*.*.*, ****  ***, **** - ***, ****...***"),
        ("wow!ass Hi!Great fuck!you", "wow!*** Hi!Great ********"),
        ("he is a jerk, off you go", "he is a jerk, off you go"),
        ("fuck", "****"),
        ("you asss, as I said", "you ****, as I said"),
        ("Bob has boobs and BOOOBS", "Bob has ***** and ******"),
        ("grapes, a cocktail and a classic in Niger", "grapes, a cocktail and a classic in Niger"),
        ("a Piston in Essex", "a Piston in Essex"),
        ("", ""),
    ] {
        assert_eq!(words.mask(said), shown);
    }
    let list = crate::chat::Words::parse("=\n*\n# all\nBad Egg* # a phrase");
    assert_eq!(list.mask("a bad eggs, bad  egg, bad"), "a *** ****, ***  ***, bad", "lines with no word hide nothing");
    // everyday words that hold a listed one, start like one or fold near one
    let everyday = "ace analog analysis analyst annals arsenal as assassin assemble assembly assess asset assign assist associate assume bass bob bobs \
        booby boost brass bus button buttress canal circus class classic cockatoo cockpit cocktail compass cucumber cumin cumulus document dickens embarrass \
        essay fagus flagship glass grape grass harass hello hoe hose Hitchcock Lancaster manual mass massive middlesex Moby molasses nudge pass passage passion \
        peacock pension pest piston pistachio pistol prickly raccoon rapeseed rapid scrape scrap sextant shiitake shift ship shot sheet shut sixth slag snag spice spicy \
        Sussex Essex Scunthorpe Penistone therapist title titan titanium tranquil trapeze unisex Uranus wagon wand witch Niger Nigeria niggle document";
    for w in everyday.split_whitespace() {
        assert_eq!(words.mask(w), w);
    }
    // names players see and write about
    let mut names: Vec<String> = crate::blocks::game_ids().map(|b| crate::blocks::block(b).name.to_string()).collect();
    names.extend(crate::items::ITEMS.iter().map(|i| i.name.to_string()));
    names.extend(crate::chat::QUICK.iter().map(|q| q.to_string()));
    home();
    for c in crate::creations::Library::load().list.values() {
        names.extend([c.manifest.name.clone(), c.manifest.about.clone()]);
    }
    for n in names {
        assert_eq!(words.mask(&n), n);
    }
}

#[test]
fn a_younger_players_personal_details_and_spelled_out_words_are_flagged() {
    let chat = crate::chat::Chat::default();
    for bad in ["call me 5551234567", "my number is 555 12 34", "add me on discord", "see www.x.org", "mail me at a@b.c", "visit foo dot com", "f u c k"] {
        assert!(chat.flags(bad), "{bad}");
    }
    for ok in ["hello there", "I have 3 apples", "nice build!"] {
        assert!(!chat.flags(ok), "{ok}");
    }
}

/// The filter is each player's own to turn off, and on by default; a
/// younger player's is always on, and the hidden words never reach them.
#[test]
fn only_players_who_arent_younger_can_turn_the_chat_filter_off() {
    use crate::chat::{Chat, Line, Place, Say, Speaker};
    use crate::settings::Settings;
    let mut settings = Settings::default();
    assert!(settings.hides_words(), "on by default");
    let old: Settings = serde_json::from_str(r#"{"name":"Drew"}"#).unwrap();
    assert!(old.hides_words(), "and for settings from before it");
    settings.chat_filter = false;
    assert!(!settings.hides_words());
    assert_eq!(crate::chat::hide("oh shit", &settings), "oh shit");
    settings.young = true;
    assert!(settings.hides_words(), "never off for a younger player");
    assert_eq!(crate::chat::hide("oh shit", &settings), "oh ****");

    let mut chat = Chat::default();
    let say = Say { text: "what a shit view".into(), place: Some(Place { name: "Fucking hill".into(), at: [10, 30, 10] }) };
    let l = chat.hear(Speaker { id: 2, name: "Drew", young: false }, say, true, 0.0).unwrap();
    assert_eq!((l.text.as_str(), l.place.as_ref().unwrap().name.as_str()), ("what a **** view", "******* hill"));
    chat.keep(l.clone(), 0.0);
    let shown = |chat: &Chat| (chat.read(&l).text, chat.places(1)[0].2.name.clone(), crate::chat::screen_lines(chat, 1)[0].2.contains("shit"));
    assert_eq!(shown(&chat), ("what a **** view".into(), "******* hill".into(), false));
    chat.unfiltered = true;
    assert_eq!(shown(&chat), ("what a shit view".into(), "Fucking hill".into(), true), "at once, lines from before too");
    chat.young = true;
    assert_eq!(shown(&chat), ("what a **** view".into(), "******* hill".into(), false));
    assert!(l.plain.is_some() && l.filtered().plain.is_none() && chat.outbox[0].plain.is_none(), "a bridge gets the filtered words");
    let clean = chat.hear(Speaker { id: 2, name: "Drew", young: false }, Say { text: "hello".into(), place: None }, true, 1.0).unwrap();
    assert!(clean.plain.is_none(), "nothing extra where nothing was hidden");
    // a host with a list of its own that leaves a word out
    let loose = Line { text: "oh shit".into(), plain: None, ..clean };
    assert_eq!(chat.read(&loose).text, "oh ****");
}

#[test]
fn chat_goes_through_the_host_to_everyone_and_nothing_from_outside_reaches_younger_players() {
    use crate::chat::{Chat, Line, Say, Source};
    use crate::net::{self, Event, Msg};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken's world".into(), ..Default::default() });
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();
    // a player who joins, and what reaches them
    struct Guest {
        to: std::sync::mpsc::Sender<Vec<u8>>,
        from: Receiver<Wire>,
        lines: Vec<Line>,
        toasts: Vec<String>,
        welcome: Option<(bool, bool)>,
    }
    let join = |name: &str, young: bool| {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: name.into(), protocol: net::PROTOCOL, pass: None, young, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
        Guest { to, from: rx, lines: vec![], toasts: vec![], welcome: None }
    };
    let pump = |app: &mut App, guests: &mut [&mut Guest], until: &dyn Fn(&[&mut Guest]) -> bool| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) && !until(guests) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            for g in guests.iter_mut() {
                for w in g.from.try_iter() {
                    match net::decode(w) {
                        Some(Event::Msg(_, Msg::Welcome { teleport, chat, .. })) => g.welcome = Some((teleport, chat)),
                        Some(Event::Msg(_, Msg::Chat(l))) => g.lines.extend(l),
                        Some(Event::Msg(_, Msg::Toast(t))) => g.toasts.push(t),
                        _ => {}
                    }
                }
            }
        }
    };
    let mut drew = join("Drew", false);
    let mut cy = join("Cy", true);
    pump(&mut app, &mut [&mut drew, &mut cy], &|g| g.iter().all(|g| g.welcome.is_some()));
    assert_eq!(drew.welcome, Some((true, true)), "a friend's world lets players teleport and chat");
    let say = |g: &Guest, t: &str| g.to.send(net::frame_msg(&Msg::Say(Say { text: t.into(), place: None }))).unwrap();
    say(&drew, "hello everyone");
    // two sockets race, so Cy speaks once Drew's line is in
    pump(&mut app, &mut [&mut drew, &mut cy], &|g| !g[0].lines.is_empty());
    say(&cy, "oh shit");
    say(&cy, "come see my farm");
    pump(&mut app, &mut [&mut drew, &mut cy], &|g| g.iter().all(|g| g.lines.len() >= 2) && !g[1].toasts.is_empty());
    let texts = |g: &Guest| g.lines.iter().map(|l| format!("{}: {}", l.name, l.text)).collect::<Vec<_>>();
    assert_eq!(texts(&drew), ["Drew: hello everyone", "Cy: come see my farm"], "their own words, and nothing flagged");
    assert_eq!(texts(&cy), ["Drew: hello everyone", "Cy: come see my farm"]);
    assert_eq!(cy.toasts, [crate::chat::NOT_SENT]);
    // bad language: filtered for both, and what was typed only for Drew's game
    say(&drew, "oh shit");
    pump(&mut app, &mut [&mut drew, &mut cy], &|g| g.iter().all(|g| g.lines.len() >= 3));
    let (theirs, youngs) = (drew.lines.pop().unwrap(), cy.lines.pop().unwrap());
    assert_eq!((theirs.text.as_str(), youngs.text.as_str()), ("oh ****", "oh ****"));
    assert_eq!(theirs.plain.map(|p| p.text).as_deref(), Some("oh shit"));
    assert_eq!(youngs.plain, None);
    // a line from outside the world (a bridge, later) reaches Drew but not Cy
    app.world_mut().resource_mut::<Chat>().inbox.push(Line { id: 0, name: "Kaden".into(), from: Source::Bridge("Fluxer".into()), text: "hi from outside".into(), place: None, young: false, to: None, plain: None, at: 0 });
    pump(&mut app, &mut [&mut drew, &mut cy], &|g| g[0].lines.len() >= 3);
    assert_eq!(drew.lines[2].who(), "Kaden on Fluxer");
    for _ in 0..20 {
        app.update();
    }
    for w in cy.from.try_iter() {
        if let Some(Event::Msg(_, Msg::Chat(l))) = net::decode(w) {
            cy.lines.extend(l);
        }
    }
    assert_eq!(cy.lines.len(), 2, "younger players never get a bridge's lines");
    let out: Vec<String> = app.world().resource::<Chat>().outbox.iter().map(|l| l.text.clone()).collect();
    assert_eq!(out, ["hello everyone", "oh ****"], "and their own never go out");
    // whoever joins later gets the last lines, minus the bridge's when younger
    let mut kaden = join("Kaden", false);
    let mut dot = join("Dot", true);
    pump(&mut app, &mut [&mut kaden, &mut dot], &|g| g[0].lines.len() >= 4 && g[1].lines.len() >= 3);
    assert_eq!(kaden.lines.len(), 4);
    assert!(kaden.lines.iter().any(|l| l.plain.is_some()) && dot.lines.iter().all(|l| l.plain.is_none()), "nor do hidden words reach a younger player who joins");
    for young in [&cy, &dot] {
        assert!(!serde_json::to_string(&young.lines).unwrap().contains("shit"), "in no part of a line");
    }
    assert!(dot.lines.iter().all(|l| !matches!(l.from, Source::Bridge(_))), "{:?}", texts(&dot));
}

#[test]
fn slash_commands_read_what_players_type() {
    use crate::commands::{Command, Coord};
    let names: Vec<String> = ["Ken", "Ken V", "Kaden", "Bo", "bo"].map(String::from).to_vec();
    let parse = |t: &str, everyone: bool| crate::commands::read(t, &crate::commands::Words { players: &names, op: true, owner: true, staff: true, maker: false, cheats: true, creatures: &[], everyone, given: None });
    let ok = |t: &str| parse(t, false).unwrap().unwrap();
    let err = |t: &str| parse(t, true).unwrap().unwrap_err().to_string();
    assert!(parse("hello / goodbye", false).is_none(), "a line, not a command");
    assert_eq!(ok("/msg Kaden come and see"), Command::Msg { to: "Kaden".into(), words: "come and see".into() });
    assert_eq!(ok("/TELL Kaden hi"), Command::Msg { to: "Kaden".into(), words: "hi".into() });
    assert_eq!(ok("/w Kaden hi"), Command::Msg { to: "Kaden".into(), words: "hi".into() });
    assert!(err("/msg").contains("/msg NAME"));
    assert_eq!(ok("/r on my way"), Command::Reply("on my way".into()));
    assert_eq!(ok("/tp 10 40 -20.5"), Command::Tp(Coord::At(10.0), Some(Coord::At(40.0)), Coord::At(-20.5)));
    assert_eq!(ok("/tp ~ ~10 ~-3"), Command::Tp(Coord::On(0.0), Some(Coord::On(10.0)), Coord::On(-3.0)));
    assert_eq!(ok("/tp 100 -200"), Command::Tp(Coord::At(100.0), None, Coord::At(-200.0)), "on the ground there");
    assert_eq!(ok("/tp Ken V"), Command::TpTo("Ken V".into()), "names may have spaces");
    assert_eq!(ok("/tp 7"), Command::TpTo("7".into()), "one word is a name");
    assert_eq!(ok("/tp inf 1 nan"), Command::TpTo("inf 1 nan".into()), "and nowhere is not a place");
    assert!(err("/tp 1 2 3 4").contains("/tp X Y Z"));
    assert!(err("/tp").contains("/tp NAME"));
    assert_eq!(ok("/gamemode survival"), Command::Mode { survival: true });
    assert_eq!(ok("/gamemode Creative"), Command::Mode { survival: false });
    assert_eq!(ok("/gamemode c"), Command::Mode { survival: false });
    assert_eq!(ok("/gamemode spectator"), Command::Spectate);
    assert!(err("/gamemode adventure").contains("survival, creative or spectator"));
    assert_eq!(ok("/help"), Command::Help);
    assert!(err("/jump").contains("There's no /jump"));
    assert!(err("/").contains("after the slash"));
    assert_eq!(Coord::On(-3.0).of(10.0), 7.0);
    // names, longest first, in any case
    assert_eq!(ok("/msg ken v hello there"), Command::Msg { to: "Ken V".into(), words: "hello there".into() });
    assert_eq!(ok("/msg KEN hi"), Command::Msg { to: "Ken".into(), words: "hi".into() });
    assert!(err("/msg Bo hi").contains("2 players"));
    assert!(err("/msg Kenny hi").contains("Nobody called Kenny"));
    // and what went wrong says where
    assert_eq!(err("/give Ken Stone lots"), "N: expected a whole number from 1 to 999, got \"lots\". /give NAME ITEM [N]");
}

#[test]
fn private_messages_reach_only_whoever_theyre_for() {
    use crate::chat::{Chat, Line, Say};
    use crate::net::{self, Event, Msg};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken's world".into(), ..Default::default() });
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: crate::hosting::Rules { mode: crate::hosting::Mode::Creative, ..Default::default() } }).unwrap();
    struct Guest {
        to: std::sync::mpsc::Sender<Vec<u8>>,
        from: Receiver<Wire>,
        lines: Vec<Line>,
        toasts: Vec<String>,
        found: Vec<(String, [f32; 3])>,
        id: Option<u32>,
    }
    let join = |name: &str, young: bool| {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: name.into(), protocol: net::PROTOCOL, pass: None, young, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
        Guest { to, from: rx, lines: vec![], toasts: vec![], found: vec![], id: None }
    };
    let pump = |app: &mut App, guests: &mut [&mut Guest], until: &dyn Fn(&[&mut Guest]) -> bool| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) && !until(guests) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            for g in guests.iter_mut() {
                for w in g.from.try_iter() {
                    match net::decode(w) {
                        Some(Event::Msg(_, Msg::Welcome { id, .. })) => g.id = Some(id),
                        Some(Event::Msg(_, Msg::Chat(l))) => g.lines.extend(l),
                        Some(Event::Msg(_, Msg::Toast(t))) => g.toasts.push(t),
                        Some(Event::Msg(_, Msg::Found { name, at, .. })) => g.found.push((name, at)),
                        _ => {}
                    }
                }
            }
        }
    };
    let say = |g: &Guest, t: &str| g.to.send(net::frame_msg(&Msg::Say(Say { text: t.into(), place: None }))).unwrap();
    let mut drew = join("Drew", false);
    let mut kaden = join("Kaden", false);
    let mut cy = join("Cy", true);
    pump(&mut app, &mut [&mut drew, &mut kaden, &mut cy], &|g| g.iter().all(|g| g.id.is_some()));
    kaden.to.send(net::frame_msg(&Msg::Me { pos: [10.5, 40.0, -20.5], yaw: 0.0, swings: 0, sneak: false, jumped: false })).unwrap();
    say(&drew, "/msg kaden come and see my fucking farm");
    pump(&mut app, &mut [&mut drew, &mut kaden, &mut cy], &|g| !g[0].lines.is_empty() && !g[1].lines.is_empty());
    let (kid, did) = (kaden.id.unwrap(), drew.id.unwrap());
    let l = &kaden.lines[0];
    assert_eq!((l.text.as_str(), l.to.as_ref().map(|t| t.id)), ("come and see my ******* farm", Some(kid)), "filtered, and for Kaden");
    assert_eq!(l.who_for(kid), "Drew to you");
    assert_eq!(drew.lines[0].who_for(did), "You to Kaden", "and back to Drew");
    assert!(!l.may_leave() && !l.fine_for(9, &Default::default()));
    // answering with /r
    say(&kaden, "/r on my way");
    pump(&mut app, &mut [&mut drew, &mut kaden, &mut cy], &|g| g[0].lines.len() >= 2);
    assert_eq!(drew.lines[1].text, "on my way");
    assert_eq!(drew.lines[1].who_for(did), "Kaden to you");
    // nothing private for younger players from someone they aren't friends with, either way
    say(&drew, "/msg Cy hi");
    say(&cy, "/msg Drew Hi!");
    // and commands that aren't, or that name nobody, go to nobody
    say(&drew, "/jump");
    say(&drew, "/msg Kenny hi");
    pump(&mut app, &mut [&mut drew, &mut kaden, &mut cy], &|g| g[0].toasts.len() >= 3 && !g[2].toasts.is_empty());
    assert!(drew.toasts.iter().any(|t| t == "Only Cy's friends can write to them."), "{:?}", drew.toasts);
    assert!(drew.toasts.iter().any(|t| t.contains("There's no /jump")), "{:?}", drew.toasts);
    assert!(drew.toasts.iter().any(|t| t.contains("Nobody called Kenny")), "{:?}", drew.toasts);
    assert!(cy.toasts.iter().any(|t| t.contains("only to your friends")), "{:?}", cy.toasts);
    // where someone is, for /tp NAME, younger or not
    say(&drew, "/tp Kaden");
    // a command's own message does the same
    drew.to.send(net::frame_msg(&Msg::Command("/tp Cy".into(), 0.0))).unwrap();
    pump(&mut app, &mut [&mut drew, &mut kaden, &mut cy], &|g| g[0].found.len() >= 2);
    assert_eq!(drew.found[0], ("Kaden".to_string(), [10.5, 40.0, -20.5]));
    assert_eq!(drew.found[1].0, "Cy");
    for _ in 0..20 {
        app.update();
    }
    for w in cy.from.try_iter() {
        if let Some(Event::Msg(_, Msg::Chat(l))) = net::decode(w) {
            cy.lines.extend(l);
        }
    }
    assert!(cy.lines.is_empty(), "Cy saw none of it: {:?}", cy.lines);
    let chat = app.world().resource::<Chat>();
    assert!(chat.outbox.is_empty(), "private lines never leave the world");
    assert!(chat.history(false).is_empty(), "nor go to whoever joins");
    assert_eq!(chat.seen().count(), 0, "nor show to the host's own player");
}

#[test]
fn slash_commands_switch_modes_and_go_places_on_your_own_game() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    use crate::ui::{Act, Acts, Toasts};
    use crate::waypoints::Travel;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pos = Vec3::new(5.5, 30.0, 5.5);
    app.insert_resource(Settings::default()).insert_resource(me).insert_resource(crate::KnobEdits::default()).init_resource::<Travel>();
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    let run = |app: &mut App, text: &str| {
        app.world_mut().resource_mut::<Acts>().0.push(Act::Say(text.into()));
        app.world_mut().run_system_once(crate::chat::acts).unwrap();
        app.world_mut().run_system_once(crate::chat::run).unwrap();
        app.world_mut().run_system_once(crate::chat::acts).unwrap();
    };
    let toasts = |app: &mut App| {
        // what a command answers: toasts, and lines only this player sees from "Game"
        let mut said = std::mem::take(&mut app.world_mut().resource_mut::<Toasts>().0).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
        let mut chat = app.world_mut().resource_mut::<crate::chat::Chat>();
        said.extend(chat.lines.iter().filter(|(l, _)| l.name == "Game").map(|(l, _)| l.text.clone()));
        chat.lines.retain(|(l, _)| l.name != "Game");
        said
    };
    // building, a place on the map is a moment away
    run(&mut app, "/tp 100 40 -20");
    let trip = app.world().resource::<Travel>().trip.clone().expect("going");
    assert_eq!((trip.to, trip.exact, trip.name.as_str()), (Vec3::new(100.0, 40.0, -20.0), true, "100, 40, -20"));
    app.world_mut().resource_mut::<Travel>().trip = None;
    run(&mut app, "/tp ~10 ~-5");
    let trip = app.world().resource::<Travel>().trip.clone().expect("going");
    assert_eq!((trip.to.x, trip.to.z, trip.exact), (15.5, 0.5, false), "on from here, on the ground");
    app.world_mut().resource_mut::<Travel>().trip = None;
    run(&mut app, "/tp 40000 1 1");
    assert!(toasts(&mut app).iter().any(|t| t.contains("edge of the world")));
    // survival, as Settings switches it, and then no going anywhere
    run(&mut app, "/gamemode survival");
    assert!(app.world().resource::<Settings>().survival);
    run(&mut app, "/gamemode s");
    assert!(toasts(&mut app).iter().any(|t| t.contains("already")));
    run(&mut app, "/tp 100 40 -20");
    assert!(app.world().resource::<Travel>().trip.is_none());
    assert!(toasts(&mut app).iter().any(|t| t.contains("In survival")));
    run(&mut app, "/gamemode creative");
    assert!(!app.world().resource::<Settings>().survival);
    // a world that doesn't let players teleport: but its host's own player is an op
    app.world_mut().resource_mut::<crate::net::Net>().host_with(crate::net::HostOptions { name: "x".into(), port: free_port(), tls: None, beacon: false, rules: crate::hosting::Rules { teleport: false, ..Default::default() } }).unwrap();
    run(&mut app, "/tp 1 2 3");
    assert!(app.world_mut().resource_mut::<Travel>().trip.take().is_some(), "ops go anyway");
    app.world_mut().resource_mut::<crate::net::Net>().leave();
    // and anyone else stays, with a word on why
    {
        use crate::commands::{host, Asked, Player};
        let mut chat = crate::chat::Chat::default();
        let here = [Player { id: 2, name: "Drew".into(), ..Default::default() }];
        let why = host(&mut chat, Asked { who: crate::chat::Speaker { id: 2, name: "Drew", young: false }, text: "/tp 1 2 3", here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
        assert!(why.unwrap_err().contains("doesn't let players teleport"));
    }
    // every command goes to the host before anything's done
    for line in ["/msg Kaden hi", "/tp Kaden", "/gamemode survival", "/fly", "/p to my party", "/nonsense"] {
        app.world_mut().resource_mut::<Acts>().0.push(Act::Say(line.into()));
    }
    app.world_mut().run_system_once(crate::chat::acts).unwrap();
    {
        let mut chat = app.world_mut().resource_mut::<crate::chat::Chat>();
        assert_eq!(std::mem::take(&mut chat.commands), ["/msg Kaden hi", "/tp Kaden", "/gamemode survival", "/fly", "/p (to the party)", "/nonsense"], "what's for the party isn't for this world");
        assert_eq!(std::mem::take(&mut chat.party), ["to my party"]);
        assert!(chat.out.is_empty() && chat.asked);
    }
    assert!(!app.world().resource::<Settings>().survival);
    // and /tp NAME goes where it answers
    app.world_mut().resource_mut::<crate::chat::Chat>().found.push(crate::commands::Going { name: "Kaden".into(), at: Vec3::new(50.0, 20.0, 50.0), exact: true, by: None });
    app.world_mut().run_system_once(crate::chat::acts).unwrap();
    let trip = app.world().resource::<Travel>().trip.clone().expect("off to Kaden");
    assert_eq!((trip.to, trip.name.as_str()), (Vec3::new(50.0, 20.0, 50.0), "Kaden"));
    app.world_mut().resource_mut::<Travel>().trip = None;
    // an answer nobody asked for goes nowhere
    app.world_mut().resource_mut::<crate::chat::Chat>().found.push(crate::commands::Going { name: "Kaden".into(), at: Vec3::ZERO, exact: true, by: None });
    app.world_mut().run_system_once(crate::chat::acts).unwrap();
    assert!(app.world().resource::<Travel>().trip.is_none());
    // /help, for this player only; typos say so
    toasts(&mut app);
    run(&mut app, "/help");
    let chat = app.world().resource::<crate::chat::Chat>();
    let shown: Vec<String> = chat.seen().map(|(l, _)| l.who_for(chat.me)).collect();
    assert_eq!(shown.len(), crate::commands::help(true, true).len(), "alone, it's your world");
    assert!(shown[0].starts_with("/msg"), "{shown:?}");
    assert!(chat.history(false).is_empty(), "nobody else gets it");
    run(&mut app, "/gamemod creative");
    assert!(toasts(&mut app).iter().any(|t| t.contains("There's no /gamemod")));
}

/// Ops (`commands.rs`): the world's host always is one and makes others,
/// and ops send players to each other, keep them in a mode (as a server's
/// `mode` keeps everyone) and go anywhere. Nobody else can, a kept player's
/// own game stays in the world's mode and goes back to theirs on leaving,
/// and younger players are sent and gone to like anyone.
#[test]
fn ops_send_players_keep_them_in_a_mode_and_make_others_ops() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::chat::Say;
    use crate::net::{self, Event, Msg};
    use crate::settings::Settings;
    use crate::ui::{Act, Acts, Toasts};
    use crate::waypoints::Travel;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pos = Vec3::new(1.5, 30.0, 2.5);
    // Ken plays survival, so the world keeps everyone in it
    app.insert_resource(Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(me);
    app.update();
    let port = free_port();
    // a world that keeps everyone in survival, as `mode = "survival"` does
    let rules = crate::hosting::Rules { mode: crate::hosting::Mode::Survival, ..Default::default() };
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules }).unwrap();
    struct Guest {
        to: std::sync::mpsc::Sender<Vec<u8>>,
        from: Receiver<Wire>,
        id: Option<u32>,
        toasts: Vec<String>,
        found: Vec<(String, [f32; 3], Option<String>)>,
        powers: Vec<(bool, Option<bool>)>,
    }
    let join = |name: &str, young: bool| {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: name.into(), protocol: net::PROTOCOL, pass: None, young, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
        Guest { to, from: rx, id: None, toasts: vec![], found: vec![], powers: vec![] }
    };
    // Kaden plays on a game of their own, to see what it does with what it hears
    let mut kaden = App::new();
    kaden.add_plugins(MinimalPlugins);
    crate::sim(&mut kaden, crate::SEED);
    kaden.init_resource::<crate::player::Me>().init_resource::<crate::mesh::ChunkEntities>().init_resource::<Travel>().insert_resource(crate::KnobEdits::default()).add_systems(Update, net::client_net);
    kaden.insert_resource(Settings { name: "Kaden".into(), ..Default::default() });
    kaden.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    kaden.update();
    kaden.world_mut().resource_mut::<net::Net>().join(&format!("127.0.0.1:{port}"), "Kaden", None, false).unwrap();
    let pump = |app: &mut App, kaden: &mut App, guests: &mut [&mut Guest], until: &dyn Fn(&App, &[&mut Guest]) -> bool| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) && !until(kaden, guests) {
            app.update();
            kaden.update();
            kaden.world_mut().run_system_once(crate::chat::acts).unwrap();
            std::thread::sleep(Duration::from_millis(5));
            for g in guests.iter_mut() {
                for w in g.from.try_iter() {
                    match net::decode(w) {
                        Some(Event::Msg(_, Msg::Welcome { id, .. })) => g.id = Some(id),
                        Some(Event::Msg(_, Msg::Toast(t))) => g.toasts.push(t),
                        Some(Event::Msg(_, Msg::Found { name, at, by, .. })) => g.found.push((name, at, by)),
                        Some(Event::Msg(_, Msg::Powers { op, kept })) => g.powers.push((op, kept)),
                        _ => {}
                    }
                }
            }
        }
    };
    let say = |g: &Guest, t: &str| g.to.send(net::frame_msg(&Msg::Say(Say { text: t.into(), place: None }))).unwrap();
    let ken_says = |app: &mut App, t: &str| app.world_mut().resource_mut::<crate::chat::Chat>().commands.push(t.into());
    let kaden_says = |kaden: &mut App, t: &str| {
        kaden.world_mut().resource_mut::<Acts>().0.push(Act::Say(t.into()));
        kaden.world_mut().run_system_once(crate::chat::acts).unwrap();
    };
    let toasts = |a: &mut App| {
        // what a command answers: toasts, and lines only this player sees from "Game"
        let mut said = std::mem::take(&mut a.world_mut().resource_mut::<Toasts>().0).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
        let mut chat = a.world_mut().resource_mut::<crate::chat::Chat>();
        said.extend(chat.lines.iter().filter(|(l, _)| l.name == "Game").map(|(l, _)| l.text.clone()));
        chat.lines.retain(|(l, _)| l.name != "Game");
        said
    };
    let kept = |k: &App| k.world().resource::<net::Net>().kept();
    let survival = |k: &App| k.world().resource::<Settings>().survival;
    let mut drew = join("Drew", false);
    let mut cy = join("Cy", true);
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, g| g.iter().all(|g| !g.powers.is_empty()) && kept(k).is_some() && survival(k));
    // everyone's kept in survival, and only Ken is an op
    assert_eq!((drew.powers[0], cy.powers[0]), ((false, Some(true)), (false, Some(true))));
    assert_eq!(kept(&kaden), Some(true));
    assert!(survival(&kaden), "Kaden's game plays survival here");
    assert_eq!(kaden.world().resource::<Settings>().as_saved().survival, false, "but keeps their own choice for later");
    assert!(toasts(&mut kaden).iter().any(|t| t == "This world keeps you in survival."));
    // Settings' switch, and /gamemode, stay put for whoever isn't an op
    kaden.world_mut().resource_mut::<Settings>().survival = false;
    kaden_says(&mut kaden, "/gamemode creative");
    toasts(&mut kaden);
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, _| !k.world().resource::<Toasts>().0.is_empty());
    assert!(survival(&kaden));
    assert!(toasts(&mut kaden).iter().all(|t| t == "This world keeps you in survival."));
    // the host hears Drew's pockets as survival's, whatever Drew's game says
    let did = drew.id.unwrap();
    drew.to.send(net::frame_msg(&Msg::Act(crate::game::Action::Pockets { survival: false, slots: vec![], seen: 0 }))).unwrap();
    drew.to.send(net::frame_msg(&Msg::Me { pos: [40.5, 32.0, -12.5], yaw: 0.0, swings: 0, sneak: false, jumped: false })).unwrap();
    let in_survival = |app: &App| app.world().resource::<crate::script::Scripts>().shared.lock().unwrap().pockets.get(&did).map(|p| p.survival);
    let t = Instant::now();
    while in_survival(&app) != Some(true) && t.elapsed() < Duration::from_secs(10) {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(in_survival(&app), Some(true));
    // nobody but an op can do ops' things
    say(&drew, "/op Kaden");
    say(&drew, "/tp Kaden Cy");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|_, g| g[0].toasts.len() >= 2);
    assert_eq!(drew.toasts, ["Only whoever owns this world can do that.", "Only ops can do that here."]);
    drew.toasts.clear();
    // Ken makes Drew one
    ken_says(&mut app, "/op Drew");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|_, g| g[0].powers.len() >= 2);
    assert_eq!(drew.powers[1], (true, Some(true)));
    assert!(toasts(&mut app).iter().any(|t| t == "Drew is an op until they leave."));
    // Drew lets Kaden build, and brings them over
    say(&drew, "/gamemode creative Kaden");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, _| !survival(k));
    assert_eq!(kept(&kaden), Some(false));
    say(&drew, "/tp Kaden Drew");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, g| k.world().resource::<Travel>().trip.is_some() && g[0].toasts.len() >= 2);
    let trip = kaden.world_mut().resource_mut::<Travel>().trip.take().unwrap();
    assert_eq!((trip.to, trip.name.as_str()), (Vec3::new(40.5, 32.0, -12.5), "Drew"));
    let said = toasts(&mut kaden);
    assert!(said.iter().any(|t| t == "Drew keeps you in creative.") && said.iter().any(|t| t == "Drew brought you to them."), "{said:?}");
    assert!(drew.toasts.iter().any(|t| t == "Kaden is in creative now.") && drew.toasts.iter().any(|t| t == "Sent Kaden to Drew."), "{:?}", drew.toasts);
    drew.toasts.clear();
    // several at once: each hears it, Drew once how it went, and the log says who
    say(&drew, "/gamemode survival @a[name=!Ken]");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, g| survival(k) && !g[0].toasts.is_empty());
    assert_eq!(drew.toasts, ["Done for 1 of 3 players. The first refused: Drew is kept in survival already."], "Drew and Cy are kept in it already");
    drew.toasts.clear();
    assert!(survival(&kaden));
    say(&drew, "/gamemode creative Kaden");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, g| !survival(k) && !g[0].toasts.is_empty());
    toasts(&mut kaden);
    drew.toasts.clear();
    // younger players go and are gone to like anyone, and the host stays an op
    say(&drew, "/tp Kaden Cy");
    say(&drew, "/tp Cy Kaden");
    say(&drew, "/deop Ken");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, g| g[0].toasts.len() >= 3 && !g[1].found.is_empty() && k.world().resource::<Travel>().trip.is_some());
    assert_eq!(drew.toasts, ["Sent Kaden to Cy.", "Sent Cy to Kaden.", "Only whoever owns this world can do that."]);
    assert_eq!(kaden.world_mut().resource_mut::<Travel>().trip.take().unwrap().name, "Cy");
    let sent = cy.found.remove(0);
    assert_eq!((sent.0.as_str(), sent.2.as_deref()), ("Kaden", Some("Drew")));
    toasts(&mut kaden);
    ken_says(&mut app, "/tp Cy Drew");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|_, g| !g[1].found.is_empty());
    assert_eq!(cy.found, [("Drew".to_string(), [40.5, 32.0, -12.5], Some("Ken".to_string()))]);
    // an op doesn't make more of them
    drew.toasts.clear();
    say(&drew, "/op Kaden");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|_, g| !g[0].toasts.is_empty());
    assert_eq!(drew.toasts, ["Only whoever owns this world can do that."]);
    // an op kept in a mode switches it, and goes anywhere even in survival
    ken_says(&mut app, "/op Kaden");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, _| k.world().resource::<net::Net>().op());
    assert!(toasts(&mut kaden).iter().any(|t| t.starts_with("You're an op here")));
    kaden_says(&mut kaden, "/gamemode survival");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, _| survival(k));
    kaden_says(&mut kaden, "/tp 100 40 -20");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, _| k.world().resource::<Travel>().trip.is_some());
    let trip = kaden.world_mut().resource_mut::<Travel>().trip.take().expect("ops go");
    assert_eq!(trip.to, Vec3::new(100.0, 40.0, -20.0));
    toasts(&mut kaden);
    let before = kaden.world().resource::<crate::chat::Chat>().seen().count();
    kaden_says(&mut kaden, "/help");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|k, _| k.world().resource::<crate::chat::Chat>().seen().count() > before);
    let chat = kaden.world().resource::<crate::chat::Chat>();
    assert_eq!(chat.seen().count() - before, crate::commands::help(true, false).len(), "ops' /help lists theirs too");
    // and stops being one
    ken_says(&mut app, "/deop Drew");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|_, g| g[0].powers.len() >= 3);
    assert_eq!(drew.powers[2], (false, Some(true)));
    let before = drew.toasts.len();
    say(&drew, "/heal Cy");
    pump(&mut app, &mut kaden, &mut [&mut drew, &mut cy], &|_, g| g[0].toasts.len() > before);
    assert_eq!(drew.toasts.last().map(|t| t.as_str()), Some("Only ops can do that here."));
    // leaving, Kaden's game goes back to their own choice
    kaden.world_mut().resource_mut::<net::Net>().leave();
    kaden.world_mut().run_system_once(crate::chat::acts).unwrap();
    let s = kaden.world().resource::<Settings>();
    assert!(!s.survival && s.own_survival.is_none(), "creative, as Kaden had it");
}

/// Every command there is leaves an entry in the log, whoever sent it and
/// however it went, and `/log` shows them to whoever runs the world alone.
#[test]
fn every_command_leaves_an_entry_in_the_log() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::chat::Chat;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    // without a kept world the log lives in memory
    let lines = ["/help", "/help log", "/home", "/fly", "/tp 1 2 3", "/gamemode survival", "/time set noon", "/give Ken Stone 5", "/give Nobody Stone", "/msg Ken hello", "/p (to the party)", "/jump high", "/weather rain", "/season query", "/ai list", "/op Ken"];
    for chunk in lines.chunks(8) {
        app.world_mut().resource_mut::<Chat>().commands.extend(chunk.iter().map(|l| l.to_string()));
        app.world_mut().run_system_once(crate::chat::run).unwrap();
    }
    let log = app.world().resource::<crate::cmdlog::CommandLog>().clone();
    let look = |f: crate::cmdlog::Find| log.look(f.look(None).unwrap()).recv().unwrap().lines();
    for (i, l) in lines.iter().enumerate() {
        let one = look(crate::cmdlog::Find { id: Some((i + 1).to_string()), ..Default::default() });
        assert_eq!(one[0].0, format!("Command {}", i + 1), "{l}: {one:?}");
        let name = l.split(' ').next().unwrap();
        assert!(one[0].1.contains(name) || *l == "/jump high" && one[0].1.contains("not a command"), "{l}: {one:?}");
        assert!(!one[0].1.contains("never finished") && !one[0].1.contains("hello"), "{l}: {one:?}");
    }
    let failed = look(crate::cmdlog::Find { failed: true, command: Some("give".into()), ..Default::default() });
    assert!(failed.iter().any(|(_, w)| w.contains("Nobody called Nobody")), "{failed:?}");
    // and typed, it comes back to whoever asked
    app.world_mut().resource_mut::<Chat>().doing.clear();
    app.world_mut().resource_mut::<Chat>().commands.push("/log command=time".into());
    let t = Instant::now();
    while app.world().resource::<Chat>().doing.is_empty() && t.elapsed() < Duration::from_secs(10) {
        app.world_mut().run_system_once(crate::chat::run).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    match app.world().resource::<Chat>().doing.as_slice() {
        [crate::commands::Do::Lines(l)] => assert!(l.len() == 1 && l[0].0 == "#7 Ken" && l[0].1.starts_with("/time set noon"), "{l:?}"),
        other => panic!("{other:?}"),
    }
}

/// Types a command as this game's own player, and gives what they're told
/// once it's done.
fn type_command(app: &mut App, line: &str) -> Vec<String> {
    use bevy::ecs::system::RunSystemOnce;
    use crate::chat::Chat;
    app.world_mut().resource_mut::<crate::ui::Toasts>().0.clear();
    app.world_mut().resource_mut::<Chat>().ran_nothing();
    app.world_mut().resource_mut::<Chat>().commands.push(line.into());
    let t = Instant::now();
    loop {
        app.world_mut().run_system_once(crate::chat::run).unwrap();
        app.world_mut().run_system_once(crate::commands::functions::run).unwrap();
        let chat = app.world().resource::<Chat>();
        if chat.work.is_empty() && !chat.functions.busy() || t.elapsed() > Duration::from_secs(60) {
            break;
        }
    }
    app.world().resource::<crate::ui::Toasts>().0.iter().map(|(t, _)| t.clone()).collect()
}

/// `/clone` copies a box whole, onto itself too, with what's written and
/// held in it, and `/undo` gives back the same world.
#[test]
fn clone_copies_a_box_and_undo_takes_it_back() {
    use crate::blocks::{by_name, AIR};
    use crate::holders::Note;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    let b = |n: &str| by_name(n).unwrap();
    let says = |t: &str| Note { lines: vec![t.into()], things: vec![] };
    let p = |x: i32, y: i32, z: i32| IVec3::new(x, y, z);
    {
        // stone, a door and a sign, and another sign where the copy goes
        let mut v = app.world_mut().resource_mut::<Voxels>();
        v.place(p(100, 100, 100), b("Stone"));
        v.place(p(101, 100, 100), b("Oak door"));
        v.place(p(102, 100, 100), b("Sign"));
        v.set_note(p(102, 100, 100), says("Here"));
        v.place(p(112, 100, 100), b("Sign"));
        v.set_note(p(112, 100, 100), says("There"));
        v.place(p(110, 101, 100), b("Sand"));
        v.dropped.clear();
    }
    let before = app.world().resource::<Voxels>().encode();
    let same = |app: &App| app.world().resource::<Voxels>().encode() == before;
    let at = |app: &App, q: IVec3| app.world().resource::<Voxels>().at(q);
    let note = |app: &App, q: IVec3| app.world().resource::<Voxels>().notes.get(&q).map(|n| n.lines[0].clone());
    let undo = |app: &mut App| {
        type_command(app, "/undo last");
        type_command(app, "/undo confirm")
    };

    let said = type_command(&mut app, "/clone 102 101 100 100 100 100 110 100 100");
    assert!(said[0].starts_with("Changed 5 blocks."), "{said:?}");
    assert_eq!(at(&app, p(110, 100, 100)), b("Stone"));
    for y in [100, 101] {
        assert_eq!(at(&app, p(111, y, 100)), at(&app, p(101, y, 100)), "both halves of the door");
    }
    assert_ne!(at(&app, p(111, 101, 100)), AIR);
    assert_eq!(note(&app, p(112, 100, 100)).as_deref(), Some("Here"), "the sign says what the first one does");
    assert_eq!(at(&app, p(110, 101, 100)), AIR, "the empty parts too");
    undo(&mut app);
    assert_eq!(note(&app, p(112, 100, 100)).as_deref(), Some("There"));
    assert!(same(&app), "as it was, signs and all");

    // an undo of that undo copies it again
    type_command(&mut app, "/undo 3");
    type_command(&mut app, "/undo confirm");
    assert_eq!(note(&app, p(112, 100, 100)).as_deref(), Some("Here"));
    undo(&mut app);
    assert!(same(&app));

    // masked leaves what's under the empty parts
    type_command(&mut app, "/clone 100 100 100 102 101 100 110 100 100 masked");
    assert_eq!(at(&app, p(110, 101, 100)), b("Sand"));
    undo(&mut app);
    assert!(same(&app));

    // moving one along overlaps itself
    type_command(&mut app, "/clone 100 100 100 102 101 100 101 100 100 move");
    assert_eq!([100, 101, 103].map(|x| at(&app, p(x, 100, 100))), [AIR, b("Stone"), b("Sign")]);
    assert_eq!(note(&app, p(103, 100, 100)).as_deref(), Some("Here"));
    assert!(app.world().resource::<Voxels>().dropped.is_empty(), "nothing falls out on the way");
    undo(&mut app);
    assert!(same(&app));

    // a blank sign that gets words is blank again after, and words somebody
    // has written since stay, unless they're forced away
    app.world_mut().resource_mut::<Voxels>().set_note(p(112, 100, 100), Note::default());
    type_command(&mut app, "/clone 102 100 100 102 100 100 112 100 100");
    assert_eq!(note(&app, p(112, 100, 100)).as_deref(), Some("Here"));
    undo(&mut app);
    assert_eq!((at(&app, p(112, 100, 100)), note(&app, p(112, 100, 100))), (b("Sign"), None));
    type_command(&mut app, "/clone 102 100 100 102 100 100 112 100 100");
    app.world_mut().resource_mut::<Voxels>().set_note(p(112, 100, 100), says("Mine"));
    let shown = type_command(&mut app, "/undo last");
    assert!(shown[0].contains("puts back 0 blocks") && shown[0].contains("1 changed since"), "{shown:?}");
    let done = type_command(&mut app, "/undo confirm");
    assert!(done[0].contains("1 changed since, and stayed"), "{done:?}");
    assert_eq!(note(&app, p(112, 100, 100)).as_deref(), Some("Mine"));
    type_command(&mut app, "/undo last force");
    type_command(&mut app, "/undo confirm");
    assert_eq!(note(&app, p(112, 100, 100)), None);
    app.world_mut().resource_mut::<Voxels>().set_note(p(112, 100, 100), says("There"));
    assert!(same(&app));

    // a box that cuts a door in half copies and moves the whole of it, and
    // undoing takes both halves
    type_command(&mut app, "/clone 101 100 100 101 100 100 106 100 100 move");
    for y in [100, 101] {
        assert_eq!(at(&app, p(101, y, 100)), AIR, "no half is left behind");
        assert_ne!(at(&app, p(106, y, 100)), AIR);
    }
    undo(&mut app);
    assert!(same(&app));
    type_command(&mut app, "/clone 101 101 100 101 101 100 106 101 100");
    assert_ne!(at(&app, p(106, 100, 100)), AIR);
    undo(&mut app);
    assert!(same(&app));

    for (line, why) in [
        ("/clone 0 60 0 200 60 200 0 90 0", "32,768"),
        ("/clone 100 100 100 102 101 100 100 127 100", "The world goes from"),
        ("/clone 100 100 100 102 101 100 9000 60 9000", "isn't loaded"),
        ("/clone 9000 60 9000 9001 60 9000 100 100 100", "isn't loaded"),
    ] {
        let said = type_command(&mut app, line);
        assert!(said[0].contains(why), "{line}: {said:?}");
    }
    assert!(same(&app));
}

/// Nobody finds hidden ores by copying the rock they're in.
#[test]
fn a_copy_of_hidden_ore_is_rock() {
    use crate::blocks::by_name;
    use crate::commands::undo::Job;
    use crate::commands::{host, Answer, Asked, Player};
    let here = |staff| [Player { id: 1, name: "Ada".into(), op: true, staff, ..Default::default() }];
    for staff in [false, true] {
        let here = here(staff);
        let ask = Asked { who: crate::chat::Speaker { id: 1, name: "Ada", young: false }, text: "/clone 0 0 0 1 1 1 5 5 5", here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: None, cheats: true, block: &|_| by_name("Stone"), chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE };
        let got = host(&mut crate::chat::Chat::default(), ask).unwrap();
        assert!(matches!(got.as_slice(), [Answer::Blocks { job: Job::Copy { sees, .. }, .. }] if *sees == staff), "{got:?}");
    }
}

/// `/gamerule` and `/difficulty` say how the world is set and set it, a kept
/// world keeps it, and `/undo` puts it back unless it's changed since.
#[test]
fn commands_set_the_worlds_rules_and_undo_puts_them_back() {
    use crate::script::{Danger, Scripts};
    home();
    let id = crate::worlds::make(None).unwrap().id;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    app.insert_resource(crate::worlds::Current { id: Some(id.clone()), ..Default::default() });
    let now = |app: &App| {
        let s = app.world().resource::<Scripts>();
        let kept = crate::worlds::list().into_iter().find(|k| k.id == id).unwrap();
        assert_eq!((kept.rules, kept.danger), (s.world_rules(), s.danger()), "the kept world has the same");
        (s.world_rules().pvp, s.danger())
    };
    assert_eq!(type_command(&mut app, "/gamerule"), ["fire_spreads is on, mob_griefing is on, pvp is off, keep_inventory is off."]);
    for rule in crate::script::WorldRules::NAMES {
        assert!(type_command(&mut app, &format!("/gamerule {rule}"))[0].starts_with(&format!("{rule} is ")), "every rule can be typed");
    }
    assert_eq!(type_command(&mut app, "/difficulty"), ["difficulty is gentle."]);
    let said = type_command(&mut app, "/gamerule pvp on");
    assert_eq!(said, ["pvp is on now. It was off.", "/undo 7 puts it back."]);
    assert_eq!(type_command(&mut app, "/gamerule pvp on"), ["pvp is on already."]);
    type_command(&mut app, "/difficulty hard");
    assert_eq!(now(&app), (true, Danger::Hard));

    let shown = type_command(&mut app, "/undo by=Ken since=1h");
    assert!(shown[0].contains("sets pvp to off") && shown[0].contains("sets difficulty to gentle") && !shown[0].contains("block"), "{shown:?}");
    assert_eq!(now(&app), (true, Danger::Hard), "only said so far");
    let done = type_command(&mut app, "/undo confirm");
    assert!(done[0].starts_with("Put back: pvp is off, difficulty is gentle."), "{done:?}");
    assert_eq!(now(&app), (false, Danger::Gentle));

    // changed since: it stays, unless forced
    type_command(&mut app, "/difficulty hard");
    let id = type_command(&mut app, "/difficulty normal")[1].split(' ').nth(1).unwrap().parse::<u64>().unwrap();
    let first = id - 1;
    assert!(type_command(&mut app, &format!("/undo {first}"))[0].contains("1 changed since"));
    type_command(&mut app, "/undo confirm");
    assert_eq!(now(&app).1, Danger::Normal);
    type_command(&mut app, &format!("/undo {first} force"));
    type_command(&mut app, "/undo confirm");
    assert_eq!(now(&app).1, Danger::Gentle);
}

/// `/give`, `/kit`, `/clear` and `/xp` move what they say, and `/undo` moves
/// it back as far as it can, whether the player's here or away.
#[test]
fn undo_puts_right_what_commands_gave_and_took() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::items::by_name;
    use crate::script::{Carried, Scripts};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    let me = app.world().resource::<crate::net::Net>().my_id;
    let (bread, stone) = (by_name("Bread").unwrap(), by_name("Stone").unwrap());
    {
        let mut s = app.world_mut().resource_mut::<Scripts>();
        s.set_pockets(me, true, &[(0, stone, 40)], 0, None);
        let mut sh = s.shared.lock().unwrap();
        sh.names.insert(me, "Ken".into());
        sh.kit = vec!["Wooden axe".into(), "Bread 4".into()];
        sh.store.kitted.insert("ken".into());
    }
    let has = |app: &App, t| app.world().resource::<Scripts>().pocket_of(me).count(t);
    let xp = |app: &App| app.world().resource::<Scripts>().xp_of("Ken");
    let undo = |app: &mut App, what: &str| {
        let shown = type_command(app, &format!("/undo {what}"));
        (shown[0].clone(), type_command(app, "/undo confirm")[0].clone())
    };

    // given, and some used since: only what's left goes back
    assert_eq!(type_command(&mut app, "/give Ken Bread 5"), ["Gave Ken 5 Bread."]);
    assert!(app.world_mut().resource_mut::<Scripts>().take_from(me, bread, 2));
    let (shown, done) = undo(&mut app, "last");
    assert_eq!(shown, "Undoing command 1 takes 3 Bread from Ken. Ken hasn't got 2 Bread of it any more. /undo confirm does it.");
    assert!(done.starts_with("Took 3 Bread from Ken. Ken hasn't got 2 Bread of it any more. /undo "), "{done}");
    assert_eq!((has(&app, bread), has(&app, stone)), (0, 40));
    // and undoing that gives back what it took, no more
    undo(&mut app, "3");
    assert_eq!(has(&app, bread), 3);

    // everything taken comes back
    let said = type_command(&mut app, "/clear");
    assert_eq!(said[0], "Took 43 things from Ken.");
    assert!(said[1].starts_with("/undo "), "{said:?}");
    assert_eq!((has(&app, bread), has(&app, stone)), (0, 0));
    assert_eq!(type_command(&mut app, "/clear Ken Stone"), ["Ken isn't carrying any Stone."]);
    undo(&mut app, "last");
    assert_eq!((has(&app, bread), has(&app, stone)), (3, 40));
    type_command(&mut app, "/clear Ken Stone 15");
    assert_eq!((has(&app, bread), has(&app, stone)), (3, 25));
    undo(&mut app, "last");
    type_command(&mut app, "/kit");
    assert_eq!(has(&app, bread), 7);
    undo(&mut app, "last");
    assert_eq!((has(&app, bread), has(&app, stone)), (3, 40));

    // XP, and what's earned since stays
    assert_eq!(type_command(&mut app, "/xp query"), ["Ken has 0 XP, level 0."]);
    assert_eq!(type_command(&mut app, "/xp set Ken 3 levels")[0], "Ken has 60 XP, level 3 now.");
    app.world_mut().resource_mut::<Scripts>().set_xp("Ken", 65);
    undo(&mut app, "last");
    assert_eq!(xp(&app), 5);
    type_command(&mut app, "/xp add Ken 1 levels");
    assert_eq!(xp(&app), 15, "as far into the next level");
    type_command(&mut app, "/xp add Ken -1000");
    assert_eq!(xp(&app), 0);
    undo(&mut app, "last");
    assert_eq!(xp(&app), 15);

    // someone who's gone has it put right in what's kept for them
    {
        use crate::cmdlog::{CommandLog, Person, Sent};
        use crate::commands::{pockets::Moved, undo::{Beside, Undo}};
        let ken = || Person::owner("Ken");
        let log = app.world().resource::<CommandLog>();
        let id = log.start(&Sent { by: ken(), via: "chat", command: Some("give"), gated: true, line: "/give Bo Bread 5", pos: None, to: vec![] }).unwrap();
        let moved = vec![Moved { who: "Bo".into(), thing: Some("Bread".into()), n: 5 }];
        log.keep_undo(id, &ken(), &Undo::new(Default::default(), vec![], &Beside { moved, ..Default::default() })).unwrap();
    }
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("puts nothing back. Bo's pockets can't be reached now."), "{shown}");
    assert!(done.starts_with("There was nothing to put back. Bo's"), "{done}");
    let slots = crate::items::Slots::from_filled(&[(0, bread, 8)]);
    app.world_mut().resource_mut::<Scripts>().shared.lock().unwrap().store.carried.insert("Bo".into(), Carried::of(&slots));
    let (_, done) = undo(&mut app, "last");
    assert!(done.starts_with("Took 5 Bread from Bo."), "{done}");
    assert_eq!(app.world().resource::<Scripts>().kept_of("Bo", bread), Some(3));

    // what's lifted onto the cursor is still theirs, to count and to take
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    // what the commands above changed is over with first
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    {
        let mut m = app.world_mut().resource_mut::<crate::player::Me>();
        m.pockets = crate::items::Slots::from_filled(&[(0, bread, 5)]);
    }
    app.world_mut().run_system_once(crate::player::report_pockets).unwrap();
    {
        let mut m = app.world_mut().resource_mut::<crate::player::Me>();
        assert!(m.pockets.take(bread, 5));
        m.cursor = Some((bread, 5));
    }
    app.world_mut().run_system_once(crate::player::report_pockets).unwrap();
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert_eq!(has(&app, bread), 5);
    type_command(&mut app, "/clear Ken Bread");
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert_eq!(app.world().resource::<crate::player::Me>().cursor, None);

    // in creative nothing's counted, so nothing's moved
    app.world_mut().resource_mut::<crate::settings::Settings>().survival = false;
    app.world_mut().resource_mut::<Scripts>().set_pockets(me, false, &[], u32::MAX, None);
    for line in ["/clear", "/xp add Ken 5"] {
        assert!(type_command(&mut app, line)[0].starts_with("Ken is in creative"), "{line}");
    }
    assert!(type_command(&mut app, "/undo last")[0].contains("puts nothing back. Ken is in creative"));
}

/// `/summon` brings a creature that stays with the world, `/kill` takes away
/// what `@e` finds, `/execute` runs as creatures, and `/undo` puts it all back.
#[test]
fn creatures_come_and_go_by_command() {
    use crate::commands::creatures::SUMMONED;
    use crate::script::Scripts;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    let me = app.world().resource::<crate::net::Net>().my_id;
    let undo = |app: &mut App, what: &str| {
        let shown = type_command(app, &format!("/undo {what}"));
        (shown[0].clone(), type_command(app, "/undo confirm")[0].clone())
    };
    let summoned = |app: &App| app.world().resource::<Herd>().bodies.values().filter(|b| b.id > SUMMONED).cloned().collect::<Vec<_>>();
    // the world itself, a tick at a time
    let ticks = |app: &mut App, n: u32| {
        app.world_mut().resource_scope(|w, mut herd: Mut<Herd>| {
            w.resource_scope(|w, mut voxels: Mut<Voxels>| {
                for _ in 0..n {
                    w.resource_mut::<Scripts>().tick(&mut voxels, &mut herd, 0.1);
                }
            });
        });
    };
    app.update();
    ticks(&mut app, 5);
    let (x, z) = (150, 150);
    let y = app.world().resource::<Voxels>().top(x, z) + 1;
    let place = format!("{x} {y} {z}");

    // one comes, where it's said, and goes again
    let said = type_command(&mut app, &format!("/summon woolly {place}"));
    assert_eq!(said, [format!("Summoned a Woolly at {x}, {y}, {z}.")]);
    let b = summoned(&app).remove(0);
    assert_eq!((b.kind.as_str(), b.pos), ("Woolly", Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5)));
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("removes a Woolly."), "{shown}");
    assert!(done.starts_with("Removed a Woolly."), "{done}");
    assert!(summoned(&app).is_empty());
    assert_eq!(type_command(&mut app, "/summon dragon 1 2 3"), ["There's no creature called dragon here."]);
    assert_eq!(type_command(&mut app, "/summon woolly 9999999 2 3")[0], "That's past the edge of the world.");

    // several, found by kind and where they are
    for line in ["/summon Woolly", "/summon woolly:woolly", "/summon duck"] {
        assert!(type_command(&mut app, &format!("{line} {place}"))[0].starts_with("Summoned"), "{line}");
    }
    ticks(&mut app, 2);
    let near = format!("x={x},y={y},z={z},distance=..6");
    assert_eq!(type_command(&mut app, &format!("/execute if entity @e[type=woolly,{near}]")), ["That's so."]);
    assert_eq!(type_command(&mut app, &format!("/execute as @e[type=!duck,type=!player,{near}] if entity @s[type=woolly]")), ["That's so 2 times."]);
    assert_eq!(type_command(&mut app, &format!("/execute unless entity @e[type=dragon,{near}]")), ["That's so."]);
    assert_eq!(type_command(&mut app, "/give @e Bread")[0], "That takes players, and this finds creatures too: use @a or @p.");
    assert_eq!(type_command(&mut app, &format!("/execute as @n[type=duck,{near}] run give @s Bread")), ["Say who: that needs a player's name."]);
    // from where one is
    let made = type_command(&mut app, &format!("/execute at @n[type=duck,{near}] run summon duck ~ ~ ~"));
    assert!(made[0].starts_with("Summoned a Duck at "), "{made:?}");
    undo(&mut app, "last");

    // with its creation's own fields, which come back with it
    let id = summoned(&app)[0].id;
    let field = |app: &App| {
        let s = app.world().resource::<Scripts>();
        s.vms["woolly"].memory_of(id).and_then(|m| m.get("mark").cloned())
    };
    app.world().resource::<Scripts>().vms["woolly"].known(id).unwrap().raw_set("mark", 7).unwrap();
    // whose it is stays out of what's written down, as with everyone
    app.world().resource::<Scripts>().vms["woolly"].known(id).unwrap().raw_set("owner", "Ken").unwrap();
    let words = |app: &App| app.world().resource::<Scripts>().vms["woolly"].memory_of(id).unwrap()["owner"].clone();
    let said = type_command(&mut app, &format!("/kill @e[type=!player,{near}]"));
    assert_eq!(said[0], "Done for all 3.");
    assert!(said[1].starts_with("/undo "), "{said:?}");
    assert!(summoned(&app).is_empty() && app.world().resource::<Scripts>().shared.lock().unwrap().store.summoned.is_empty());
    ticks(&mut app, 2);
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("puts back 3 creatures (Duck, Woolly)"), "{shown}");
    assert!(done.starts_with("Put back 3 creatures"), "{done}");
    assert_eq!(summoned(&app).len(), 3);
    assert_eq!(field(&app), Some(serde_json::json!(7)));
    assert_eq!(words(&app), "Ken");
    // and that undo can be undone
    let n = app.world().resource::<crate::cmdlog::CommandLog>().undos()[0].id;
    assert!(undo(&mut app, &n.to_string()).1.starts_with("Removed 3 creatures"));
    let n = app.world().resource::<crate::cmdlog::CommandLog>().undos()[0].id;
    undo(&mut app, &n.to_string());
    assert_eq!((summoned(&app).len(), field(&app)), (3, Some(serde_json::json!(7))));

    // whoever rides one gets off as it goes, and an undo leaves them off
    let me = app.world().resource::<crate::net::Net>().my_id;
    app.world_mut().resource_mut::<Herd>().bodies.get_mut(&id).unwrap().rider = Some(me);
    let riding = |app: &mut App| {
        app.world_mut().run_system_once(crate::game::riding).unwrap();
        app.world().resource::<crate::player::Me>().riding
    };
    assert_eq!(riding(&mut app), Some(id));
    type_command(&mut app, &format!("/kill @n[type=woolly,{near}]"));
    assert_eq!((summoned(&app).len(), riding(&mut app)), (2, None));
    undo(&mut app, "last");
    assert_eq!((summoned(&app).len(), riding(&mut app)), (3, None));

    // they're kept with the world: its store brings them back into a new herd
    ticks(&mut app, 12);
    let was = summoned(&app);
    let text = serde_json::to_string(&app.world().resource::<Scripts>().shared.lock().unwrap().store).unwrap();
    app.world_mut().resource_mut::<Herd>().bodies.clear();
    {
        let s = app.world().resource::<Scripts>();
        let mut sh = s.shared.lock().unwrap();
        sh.store = serde_json::from_str(&text).unwrap();
        sh.new_herd();
    }
    ticks(&mut app, 12);
    let now = summoned(&app);
    assert_eq!(now.iter().map(|b| (b.id, b.kind.clone())).collect::<Vec<_>>(), was.iter().map(|b| (b.id, b.kind.clone())).collect::<Vec<_>>());
    assert_eq!(field(&app), Some(serde_json::json!(7)));
    // one its creation lets go is gone for good
    app.world_mut().resource_mut::<Herd>().bodies.remove(&id);
    ticks(&mut app, 12);
    assert_eq!(app.world().resource::<Scripts>().shared.lock().unwrap().store.summoned.len(), 2);

    // one of a creation's own is brought again by its creation, and undoing
    // puts the first back in that one's place
    let own = |app: &App| app.world().resource::<Herd>().bodies.values().filter(|b| b.born == "Woolly").map(|b| b.id).collect::<Vec<_>>();
    let before = own(&app);
    assert!(!before.is_empty());
    let at = app.world().resource::<Herd>().bodies[&before[0]].pos;
    type_command(&mut app, &format!("/kill @e[type=woolly,limit=1,sort=nearest,x={},y={},z={}]", at.x, at.y, at.z));
    ticks(&mut app, 2);
    assert!(own(&app).len() == before.len() && !own(&app).contains(&before[0]), "{:?} {before:?}", own(&app));
    undo(&mut app, "last");
    assert_eq!(own(&app), before);

    // a player falls, and that isn't undone
    app.world().resource::<Scripts>().shared.lock().unwrap().health.clear();
    app.world_mut().resource_mut::<Scripts>().set_pockets(me, true, &[], 0, None);
    assert!(type_command(&mut app, "/kill").is_empty());
    assert_eq!(app.world_mut().resource_mut::<Scripts>().health_changes(), [(me, -10_000.0, 0.0)]);
    app.world_mut().resource_mut::<crate::settings::Settings>().survival = false;
    assert_eq!(type_command(&mut app, "/kill Ken"), ["Ken isn't playing survival, so nothing hurts them."]);
}

/// `/scoreboard`, `/tag` and `/team` keep things about players, creatures and
/// made-up names, selectors and `/execute if score` go by them, and `/undo`
/// puts them back.
#[test]
fn scores_tags_and_teams_are_kept_found_by_and_put_back() {
    use crate::commands::marks::Marks;
    use crate::script::{Scripts, Store};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.update();
    fn run(app: &mut App, line: &str) -> String {
        type_command(app, line).first().cloned().unwrap_or_default()
    }
    fn undo(app: &mut App, what: &str) -> (String, String) {
        (run(app, &format!("/undo {what}")), run(app, "/undo confirm"))
    }
    let kept = |app: &App| app.world().resource::<Scripts>().shared.lock().unwrap().store.marks.clone();

    // scores
    assert_eq!(run(&mut app, "/scoreboard players set Ken kills 1"), "There's no objective called kills: /scoreboard objectives add kills makes it.");
    for (line, said) in [
        ("/scoreboard objectives add kills", "Made the objective kills."),
        ("/scoreboard objectives add kills", "There's an objective called kills already."),
        ("/scoreboard objectives add round", "Made the objective round."),
        ("/scoreboard objectives list", "Objectives: kills, round."),
        ("/scoreboard players get Ken kills", "Ken has no kills score."),
        ("/scoreboard players set Ken kills 7", "Ken's kills is 7."),
        ("/scoreboard players add ken kills 5", "Ken's kills is 12."),
        ("/scoreboard players remove @s kills 2", "Ken's kills is 10."),
        ("/scoreboard players set #most round 4", "#most's round is 4."),
        ("/scoreboard players operation Ken kills %= #most round", "Ken's kills is 2."),
        ("/scoreboard players operation Ken kills -= #most round", "Ken's kills is -2."),
        ("/scoreboard players operation Ken kills >< #most round", "Ken's kills is 4."),
        ("/scoreboard players get #most round", "#most's round is -2."),
        ("/scoreboard players operation #most round *= #most round", "#most's round is 4."),
        ("/scoreboard players operation #most round > Ken kills", "#most's round is 4."),
        ("/scoreboard players set #none round 0", "#none's round is 0."),
        ("/scoreboard players operation Ken kills /= #none round", "Nothing divides by 0."),
        ("/scoreboard players operation Ken kills += #nobody round", "#nobody has no round score."),
        ("/scoreboard players set #big round 2147483647", "#big's round is 2147483647."),
        ("/scoreboard players add #big round 1", "#big's round is 2147483647."),
        ("/scoreboard players list Ken", "Ken's scores: kills 4."),
        ("/execute if score Ken kills matches 1..5", "That's so."),
        ("/execute unless score Ken kills matches 5..", "That's so."),
        ("/execute if score Ken kills = #most round", "That's so."),
        ("/execute if score Ken kills <= #none round run heal", ""),
        ("/execute if entity @a[scores={kills=1..5}]", "That's so."),
        ("/execute if entity @s[scores={kills=4,round=..9}]", ""),
        ("/execute unless score #nobody round matches ..5", "That's so."),
    ] {
        let was = run(&mut app, line);
        if said.is_empty() {
            assert!(was != "That's so." && !was.is_empty(), "{line}: {was}");
        } else {
            assert_eq!(was, said, "{line}");
        }
    }
    app.world_mut().resource_mut::<crate::chat::Chat>().use_words("blast");
    for line in ["/scoreboard objectives add Blast", "/scoreboard players set #blast kills 1", "/team add the_blast", "/tag Ken add blast"] {
        assert_eq!(run(&mut app, line), "Pick another name: chat hides a word in that one.", "{line}");
    }
    assert!(run(&mut app, "/execute if score Ken deaths matches 1").contains("no objective called deaths"));

    // taking an objective away takes its scores, and an undo brings them all
    let before = kept(&app);
    let said = type_command(&mut app, "/scoreboard objectives remove round");
    assert_eq!(said[0], "Removed the objective round.");
    assert!(said[1].starts_with("/undo "), "{said:?}");
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("makes the objective round"), "{shown}");
    assert!(done.contains("Made the objective round") && done.contains("set #most's round to 4"), "{done}");
    assert_eq!(kept(&app), before);
    // what's changed since stays
    run(&mut app, "/scoreboard players set Ken kills 20");
    let n = app.world().resource::<crate::cmdlog::CommandLog>().undos()[0].id;
    run(&mut app, "/scoreboard players add Ken kills 1");
    let (shown, _) = undo(&mut app, &n.to_string());
    assert!(shown.contains("changed since"), "{shown}");
    assert_eq!(run(&mut app, "/scoreboard players get Ken kills"), "Ken's kills is 21.");
    undo(&mut app, "last");
    assert_eq!(run(&mut app, "/scoreboard players get Ken kills"), "Ken's kills is 20.");

    // tags and teams, on creatures too
    let (x, z) = (150, 150);
    let y = app.world().resource::<Voxels>().top(x, z) + 1;
    let near = format!("x={x},y={y},z={z},distance=..6");
    for _ in 0..2 {
        run(&mut app, &format!("/summon duck {x} {y} {z}"));
    }
    for (line, said) in [
        ("/team add red".into(), "Made team red."),
        ("/team join blue".into(), "There's no team called blue: /team add blue makes it."),
        ("/team join red".into(), "Ken is in team red."),
        ("/team join red Ken".into(), "Ken is in team red already."),
        ("/tag Ken add it".into(), "Tagged Ken it."),
        ("/tag Ken list".into(), "Ken's tags: it."),
        (format!("/tag @n[type=duck,{near}] add boss"), "Tagged the Duck boss."),
        (format!("/team join red @e[type=duck,tag=boss,{near}]"), "the Duck is in team red."),
        (format!("/scoreboard players set @e[type=duck,{near}] kills 3"), "Done for all 2."),
        ("/team list".into(), "Teams: red (2)."),
        ("/team list red".into(), "Team red: Ken, a creature."),
        (format!("/execute as @e[type=duck,{near}] if entity @s[tag=boss]"), "That's so."),
        (format!("/execute as @e[type=duck,{near}] if entity @s[tag=!boss,team=]"), "That's so."),
        (format!("/execute as @e[type=duck,{near}] if score @s kills matches 3"), "That's so 2 times."),
        ("/execute if entity @a[team=red,tag=it]".into(), "That's so."),
        ("/execute as Ken run tag @s remove it".into(), "Took the tag it off Ken."),
        ("/team leave".into(), "Ken left their team."),
    ] {
        assert_eq!(run(&mut app, &line), said, "{line}");
    }
    undo(&mut app, "last");
    undo(&mut app, "last");
    assert_eq!(run(&mut app, "/execute if entity @a[team=red,tag=it]"), "That's so.");
    assert_eq!(run(&mut app, "/scoreboard players set @a kills x").is_empty(), false);

    // names aren't in what's kept to undo with, only the numbers they go by
    let log = app.world().resource::<crate::cmdlog::CommandLog>();
    let last = log.undos()[0].id;
    assert!(log.undo(last).is_ok_and(|u| u.marks.iter().all(|m| !m.who.starts_with("p:") || m.who == "p:Ken")));

    // kept with the world: summoned ones too, while they're there
    let store = app.world().resource::<Scripts>().shared.lock().unwrap().store.clone();
    let path = std::env::temp_dir().join(format!("marks-{}.json", std::process::id()));
    std::fs::write(&path, serde_json::to_string(&store).unwrap()).unwrap();
    let mut back: Marks = (*Store::load(&path).marks).clone();
    back.set_run(store.marks.run);
    assert_eq!(back, *store.marks);
    let mut gone = store.clone();
    gone.summoned.clear();
    std::fs::write(&path, serde_json::to_string(&gone).unwrap()).unwrap();
    let loaded = serde_json::to_string(&Store::load(&path).marks).unwrap();
    assert!(!loaded.contains("s:") && loaded.contains("p:ken") && loaded.contains("#most"), "{loaded}");
    let mut shared: Marks = (*store.marks).clone();
    shared.without_players();
    assert!(!serde_json::to_string(&shared).unwrap().contains("ken"));
    let _ = std::fs::remove_file(&path);
}

/// Functions: files of commands run one after another, each finding what the
/// ones before it did; calling others; stopping at their limits; later by
/// `/schedule`; and undone and logged as one.
#[test]
fn functions_run_their_lines_in_turn_and_are_undone_as_one() {
    use crate::cmdlog::{CommandLog, Find};
    use crate::commands::marks::Holder;
    use crate::creations::Library;
    use crate::script::Scripts;
    home();
    let dir = std::env::temp_dir().join(format!("functions-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("functions")).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.insert_resource(CommandLog::server(dir.clone()));
    app.update();
    let write = |app: &mut App, name: &str, text: &str| {
        std::fs::write(dir.join("functions").join(format!("{name}.txt")), text).unwrap();
        app.world_mut().resource_mut::<crate::chat::Chat>().functions.look_again();
    };
    fn run(app: &mut App, line: &str) -> String {
        type_command(app, line).join(" | ")
    }
    let score = |app: &App, who: &str| app.world().resource::<Scripts>().shared.lock().unwrap().store.marks.score(&Holder { key: who.into(), name: who.into() }, "n");
    let at = |app: &App, x, y, z| app.world().resource::<Voxels>().at(IVec3::new(x, y, z));
    assert!(run(&mut app, "/function list").starts_with("There are no functions here"));
    run(&mut app, "/scoreboard objectives add n");

    // a line sees what the one before did, blocks too, and a test that
    // doesn't pass or a line that doesn't work stops nothing
    write(&mut app, "start", "# sets it up\n\nscoreboard players set #a n 1\n/scoreboard players add #a n 2\nfill 200 100 200 203 103 203 Stone\nexecute if block 203 103 203 Stone run scoreboard players add #a n 10\nexecute if score #a n matches 99 run scoreboard players set #a n 0\ngamerule pvp on\ngamerule pvp off\ngamerule pvp on\nnonsense\nkick Ken\nfunction more\nscoreboard players add #a n 100");
    write(&mut app, "more", "scoreboard players operation #b n = #a n\nexecute as Ken run scoreboard players set @s n 5");
    assert_eq!(run(&mut app, "/function list"), "Functions: more, start.");
    assert_eq!(run(&mut app, "/function begin"), "There's no function called begin: /function list says which there are.");
    let said = run(&mut app, "/function start");
    assert!(said.starts_with("Ran start: 14 commands, and 2 didn't work (start line 11: ") && said.contains("Changed 64 blocks and ") && said.contains("puts it all back"), "{said}");
    assert_eq!((score(&app, "#a"), score(&app, "#b"), score(&app, "p:Ken")), (Some(113), Some(13), Some(5)));
    // one entry, with what the files said
    let log = app.world().resource::<CommandLog>().clone();
    let id = log.undos()[0].id;
    let entry = |id: u64| log.look(Find { id: Some(id.to_string()), ..Default::default() }.look(None).unwrap()).recv().unwrap().lines();
    let lines = entry(id);
    assert!(lines[0].1.starts_with("/function start: ran 14 commands, 2 didn't work (start line 11"), "{lines:?}");
    let text = lines.iter().find(|l| l.0 == "world:more").unwrap().1.split(['/', '.']).nth(1).unwrap().to_string();
    assert_eq!(std::fs::read_to_string(dir.join(format!("commands/functions/{text}.txt"))).unwrap(), std::fs::read_to_string(dir.join("functions/more.txt")).unwrap());
    // and one undo
    assert!(app.world().resource::<Scripts>().world_rules().pvp);
    let would = run(&mut app, "/undo last");
    assert!(would.contains("64 blocks") && !would.contains("stay"), "{would}");
    run(&mut app, "/undo confirm");
    assert_eq!((score(&app, "#a"), score(&app, "#b"), score(&app, "p:Ken")), (None, None, None));
    assert_eq!((at(&app, 200, 100, 200), app.world().resource::<Scripts>().world_rules().pvp), (crate::blocks::AIR, false));

    // where and as whom it's run is where its lines start from
    write(&mut app, "here", "execute if entity @s[name=Ken] run setblock ~ ~ ~ Stone");
    assert_eq!(run(&mut app, "/execute positioned 210 100 210 run function here").split(" Changed 1 block.").count(), 2);
    assert_ne!(at(&app, 210, 100, 210), crate::blocks::AIR);

    // one that never ends stops: by how much it runs, and by how deep
    write(&mut app, "loop", "scoreboard players add #c n 1\nfunction loop");
    let said = run(&mut app, "/function loop");
    assert!(said.contains("it stopped here, 32 functions deep"), "{said}");
    assert_eq!(score(&app, "#c"), Some(32));
    write(&mut app, "wide", "function many\n".repeat(40).as_str());
    write(&mut app, "many", "scoreboard players add #d n 1\n".repeat(50).as_str());
    let said = run(&mut app, "/function wide");
    assert!(said.contains("Ran wide: 1000 commands") && said.contains("it stopped here, at 1000 commands"), "{said}");
    write(&mut app, "big", "fill 200 90 200 231 121 231 Stone\nfill 200 90 200 231 121 231 Air\n".repeat(5).as_str());
    let said = run(&mut app, "/function big");
    assert!(said.contains("it stopped here, at 262,144 blocks"), "{said}");

    // later, by itself, sharing an entry; and it may put itself back
    write(&mut app, "tock", "scoreboard players add #e n 1\nschedule function tock 1\nsay @s");
    assert_eq!(run(&mut app, "/schedule function nothing 5s"), "There's no function called nothing: /function list says which there are.");
    assert_eq!(run(&mut app, "/schedule function tock 1d"), "tock runs in 20 minutes.");
    assert_eq!(run(&mut app, "/schedule function tock 1"), "tock runs in 0.1 seconds, and not when it was going to.");
    let t = Instant::now();
    while score(&app, "#e").is_none_or(|n| n < 4) && t.elapsed() < Duration::from_secs(20) {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(run(&mut app, "/schedule list").starts_with("Waiting: tock in 0"));
    assert_eq!(run(&mut app, "/schedule clear tock"), "tock won't run.");
    assert_eq!(run(&mut app, "/schedule clear tock"), "tock isn't waiting to run.");
    let n = score(&app, "#e").unwrap();
    app.world_mut().resource_mut::<crate::chat::Chat>().functions.leave();
    let id = log.undos()[0].id;
    let lines = entry(id);
    assert!(lines[0].1.contains(&format!("ran {} commands in {n} runs", n * 3)) && lines[1].1.contains("from a timer"), "{lines:?}");
    run(&mut app, &format!("/undo {id}"));
    run(&mut app, "/undo confirm");
    assert_eq!(score(&app, "#e"), None);

    // a creation's runs by its own rights, whoever's the op who runs it
    let mut lib = app.world_mut().resource_mut::<Library>();
    let woolly = lib.list.get_mut("woolly").unwrap();
    woolly.files.insert("functions/go.txt".into(), "summon woolly 200 100 200\nsummon duck 200 100 200\ntime set noon\nfunction world:start\nfunction again".into());
    woolly.files.insert("functions/again.txt".into(), "title @a Hello".into());
    app.world_mut().resource_mut::<crate::chat::Chat>().functions.look_again();
    let said = run(&mut app, "/function woolly:go");
    assert!(said.contains("6 commands, and 3 didn't work (woolly:go line 2"), "{said}");

    // one that waited runs for nobody, and still only reaches players in
    // one of its creation's areas
    let card = |app: &App| {
        app.world().resource::<crate::chat::Chat>().doing.iter().any(|d| matches!(d, crate::commands::Do::Title(t) if t == "Hello"))
    };
    app.world_mut().resource_mut::<crate::chat::Chat>().doing.clear();
    run(&mut app, "/schedule function woolly:again 1");
    (0..30).for_each(|_| app.update());
    std::thread::sleep(std::time::Duration::from_millis(200));
    (0..5).for_each(|_| app.update());
    assert!(!card(&app), "Ken isn't in one");
    let feet = app.world().resource::<crate::player::Me>().pos.floor().as_ivec3();
    app.world_mut().resource_mut::<Voxels>().arena.areas.push(crate::arena::Area { key: "woolly/pen".into(), min: feet - 3, max: feet + 3, rule: crate::arena::Rule::Open, players: None, breaks: Default::default(), pvp: false });
    run(&mut app, "/schedule function woolly:again 1");
    std::thread::sleep(std::time::Duration::from_millis(200));
    (0..5).for_each(|_| app.update());
    assert!(card(&app));

    // with cheats off nothing runs, and what waits stays
    run(&mut app, "/schedule function tock 1");
    app.world_mut().resource_mut::<crate::net::Net>().cheats = false;
    (0..5).for_each(|_| app.update());
    assert!(run(&mut app, "/function start").to_lowercase().contains("cheats"));
    assert_eq!((score(&app, "#e"), app.world().resource::<Scripts>().shared.lock().unwrap().store.timers.len()), (None, 1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A creation's own commands: who may run which, what they take, that what's
/// typed is only ever a value, and that they do no more than their creation.
#[test]
fn a_creation_has_commands_of_its_own() {
    use crate::chat::Chat;
    use crate::cmdlog::{CommandLog, Find};
    use crate::commands::made;
    use crate::commands::marks::Holder;
    use crate::creations::{Creation, Library, Manifest, Origin};
    use crate::script::Scripts;
    home();
    let dir = std::env::temp_dir().join(format!("made-commands-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.insert_resource(CommandLog::server(dir.clone()));
    app.update();
    let toml = "name = \"Games\"\nmain = \"main.luau\"\n[functions]\nload = [\"setup\"]\n\
        [commands.start]\nabout = \"Starts a round\"\nargs = [\"count: whole 1..8 = 4\", \"color: word red|blue = red\"]\nrun = \"start\"\nalias = true\n\
        [commands.ready]\nabout = \"Says you're ready\"\nrun = \"ready\"\nwho = \"player\"\n\
        [commands.note]\nabout = \"Keeps a note about someone\"\nargs = [\"them: player\", \"words: text\"]\nrun = \"note\"\nwho = \"player\"\n\
        [commands.fix]\nabout = \"Mends it\"\nrun = \"ready\"\nwho = \"developer\"\n";
    let files = [
        ("main.luau", "print(1)"),
        ("functions/setup.txt", "scoreboard objectives add n\nscoreboard objectives add pick\nteam add red\nteam add blue"),
        ("functions/start.txt", "scoreboard players set #count n $count\nscoreboard players set #$color n 1\nteam join $color @s\nfunction more\ntime set noon\n$color"),
        ("functions/more.txt", "scoreboard players add #count n $count"),
        ("functions/ready.txt", "scoreboard players add @s n 1\nscoreboard players enable @s pick\ntitle @s Ready"),
        ("functions/note.txt", "data modify storage note words set value {\"of\": \"$them\", \"is\": $words}\ntag $words add seen\ntag $them add noted\ntitle @a[tag=$words] $words, $them"),
    ];
    let c = Creation { id: "games".into(), manifest: toml::from_str::<Manifest>(toml).unwrap(), files: files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect(), dir: None, origin: Origin::Friend("Ada".into()), stamp: 0, knobs: Default::default(), code: None, all_ages: false };
    made::check(&c).unwrap();
    // what's wrong is said as it starts
    let wrong = |f: &dyn Fn(&mut Creation)| {
        let mut c = c.clone();
        f(&mut c);
        made::check(&c).unwrap_err()
    };
    let arg = |a: &str| wrong(&|c| c.manifest.commands.get_mut("start").unwrap().args = vec![a.into()]);
    assert!(wrong(&|c| _ = c.files.remove("functions/start.txt")).contains("there's no functions/start.txt"));
    assert!(arg("count: whole").contains("from what to what") && arg("count: thing").contains("no kind of argument called \"thing\""));
    assert!(arg("count: whole 1..8 = 9").contains("isn't one it can be") && arg("COUNT: whole 1..8").contains("can't be an argument's name"));

    let begin = |app: &mut App, c: &Creation| {
        let mut lib = app.world_mut().resource_mut::<Library>();
        lib.list.insert(c.id.clone(), c.clone());
        lib.running.push(c.id.clone());
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| s.start(c, &mut w.resource_mut::<crate::creatures::Herd>())).unwrap();
        (0..3).for_each(|_| app.update());
    };
    begin(&mut app, &c);
    // a mini game's world has cheats off, and they work there
    app.world_mut().resource_mut::<crate::net::Net>().cheats = false;
    let run = |app: &mut App, line: &str| type_command(app, line).join(" | ");
    let marks = |app: &App| app.world().resource::<Scripts>().shared.lock().unwrap().store.marks.clone();
    let score = |app: &App, who: &str| marks(app).at("games").score(&Holder { key: who.into(), name: who.into() }, "n");

    // what's left out is what it says, in the functions it runs too, and
    // one argument never becomes a command
    let said = run(&mut app, "/games start");
    assert!(said.starts_with("Ran /games start: 7 commands, and 2 didn't work (games:start line 5"), "{said}");
    assert_eq!((score(&app, "#count"), score(&app, "#red"), score(&app, "#blue")), (Some(8), Some(1), None));
    run(&mut app, "/start 2 blue");
    assert_eq!((score(&app, "#count"), score(&app, "#blue")), (Some(4), Some(1)));
    assert!(run(&mut app, "/games start 9").contains("count: expected a whole number from 1 to 8"));
    assert!(run(&mut app, "/games stop").contains("expected"));
    // one for everyone says nothing when it works, and its answer reaches
    // whoever asked, in an area of its or not
    app.world_mut().resource_mut::<Chat>().doing.clear();
    assert_eq!(run(&mut app, "/games ready"), "");
    assert_eq!(score(&app, "p:Ken"), Some(1));
    assert!(app.world().resource::<Chat>().doing.iter().any(|d| matches!(d, crate::commands::Do::Title(t) if t == "Ready")));
    // and it asked them something, once
    assert_eq!(run(&mut app, "/trigger games:pick set 7"), "Answered.");
    assert_eq!(marks(&app).at("games").score(&Holder { key: "p:Ken".into(), name: String::new() }, "pick"), Some(7));
    assert_eq!(run(&mut app, "/trigger games:pick set 8"), "Nothing here asks you for games:pick now.");
    assert_eq!(run(&mut app, "/trigger games:n"), "Nothing here asks you for games:n now.");

    // what someone types is a value wherever it goes
    assert!(run(&mut app, "/games note @a hi").contains("not a selector"));
    app.world_mut().resource_mut::<Chat>().doing.clear();
    assert_eq!(run(&mut app, "/games note Ken @a\", \"x\": \"$them"), "Some of /games note didn't work.");
    assert_eq!(marks(&app).at("games").data("@note").unwrap()["words"], serde_json::json!({ "of": "Ken", "is": "@a\", \"x\": \"$them" }));
    assert!(!app.world().resource::<Chat>().doing.iter().any(|d| matches!(d, crate::commands::Do::Title(_))), "nobody has such a tag");
    assert!(run(&mut app, "/games fix").contains("Only whoever made Games can do that."));

    // `/help` and Tab have them
    use crate::commands::{candidates_with, Words};
    let names = ["Ken".to_string()];
    let w = Words { players: &names, op: true, owner: true, staff: false, maker: false, cheats: false, creatures: &[], everyone: true, given: None };
    let all = made::Commands::of(app.world().resource::<Library>(), None);
    assert!(candidates_with("/st", &w, &all).1.contains(&"/start".to_string()));
    assert_eq!(candidates_with("/games ", &w, &all).1, ["fix", "note", "ready", "start"]);
    assert_eq!(candidates_with("/games start 3 ", &w, &all), (15, vec!["red".to_string(), "blue".to_string()]));
    run(&mut app, "/help games");
    let told: Vec<String> = app.world().resource::<Chat>().doing.iter().filter_map(|d| if let crate::commands::Do::Lines(l) = d { Some(l) } else { None }).flatten().map(|l| l.0.clone()).collect();
    assert!(told.iter().any(|t| t.contains("/games start")) && !told.iter().any(|t| t.contains("/games fix")), "{told:?}");

    // and in `/execute`, for each it finds, where it isn't their own doing
    assert!(run(&mut app, "/execute as @a run games ready").contains("Cheats are off"));
    app.world_mut().resource_mut::<crate::net::Net>().cheats = true;
    let was = score(&app, "p:Ken").unwrap();
    let said = run(&mut app, "/execute as @a at @s run games ready");
    assert!(said.starts_with("Ran /games ready"), "{said}");
    assert_eq!(score(&app, "p:Ken"), Some(was + 1));
    let said = run(&mut app, "/execute if score Ken games:n matches 1000.. run start 2");
    assert!(!said.contains("Ran"), "{said}");
    assert!(run(&mut app, "/execute as @a run games stop").contains("expected"));
    assert!(candidates_with("/execute as @a run st", &w, &all).1.contains(&"start".to_string()));
    assert_eq!(candidates_with("/execute as @a run games start 3 ", &w, &all), (33, vec!["red".to_string(), "blue".to_string()]));
    app.world_mut().resource_mut::<crate::net::Net>().cheats = false;

    // who may: a guest's own make is theirs, and a younger one sees only
    // what's checked for all ages, and never words of their own
    let mut guest = crate::commands::Player { id: 7, name: "Bo".into(), ..Default::default() };
    let hear = |p: &crate::commands::Player, all: &made::Commands, text: &str| {
        let here = [p.clone()];
        let ask = crate::commands::Asked { who: crate::chat::Speaker { id: 7, name: "Bo", young: p.young }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: 0.0, inside: None, made: all };
        crate::commands::host(&mut Chat::default(), ask).map(|_| ())
    };
    assert_eq!(hear(&guest, &all, "/games start"), Err("Only ops can do that here.".into()));
    assert!(hear(&guest, &all, "/games ready").is_ok());
    guest.makes = vec!["games".into()];
    assert!(hear(&guest, &all, "/games start").is_ok() && hear(&guest, &all, "/games fix").is_ok());
    guest = crate::commands::Player { young: true, makes: vec![], ..guest };
    assert!(hear(&guest, &all, "/games ready").unwrap_err().starts_with("There's no /games"));
    app.world_mut().resource_mut::<Library>().list.get_mut("games").unwrap().all_ages = true;
    let checked = made::Commands::of(app.world().resource::<Library>(), None);
    assert!(hear(&guest, &checked, "/games ready").is_ok());
    assert!(hear(&guest, &checked, "/games note Bo hello").unwrap_err().contains("write in chat only"));

    // it's in the log: an op's whole, a player's without what they typed
    let log = app.world().resource::<CommandLog>().clone();
    let found = log.look(Find { command: Some("games".into()), ..Default::default() }.look(None).unwrap()).recv().unwrap().lines();
    let found = format!("{found:?}");
    assert!(found.contains("/games start") && found.contains("/games ready") && !found.contains("them"), "{found}");

    // two that want one short name have neither, and ours are ours
    let mut other = c.clone();
    (other.id, other.manifest.functions) = ("weather".into(), Default::default());
    app.world_mut().resource_mut::<Library>().list.remove("weather");
    other.manifest.commands.insert("give".into(), potluck_commands::made::Declared { alias: true, ..other.manifest.commands["ready"].clone() });
    begin(&mut app, &other);
    assert_eq!(run(&mut app, "/start"), "More than one creation here has /start: /games start or /weather-creation start.");
    let said = run(&mut app, "/weather-creation start");
    assert!(said.contains("Ran /weather-creation start"), "{said}");
    assert!(run(&mut app, "/give Ken Stone").contains("Cheats are off"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A creation's code runs commands by the creation's own rights and hears
/// what came of them, answers commands of its own, and keeps its own scores,
/// tags and data.
#[test]
fn a_creations_code_runs_commands_and_answers_its_own() {
    use crate::cmdlog::{CommandLog, Find};
    use crate::creations::{Creation, Library, Manifest, Origin};
    use crate::script::Scripts;
    use bevy::ecs::system::RunSystemOnce;
    home();
    let dir = std::env::temp_dir().join(format!("code-commands-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.insert_resource(CommandLog::server(dir.clone()));
    app.update();
    let toml = r#"
name = "Rounds"
main = "main.luau"
[commands.start]
about = "Starts a round"
args = ["count: whole 1..8 = 4", "them: player", "say: text"]
[commands.quiet]
about = "Says nothing"
who = "player"
[commands.broken]
about = "Has a mistake"
[commands.nobody]
about = "Nothing answers it"
"#
    .replace("count: whole 1..8 = 4", "count: whole 1..8");
    let main = r##"
local command = require("@potluck/command@0.1")
local world = require("@potluck/world@0.55")
command.on("start", function(player, args)
	if args.count == 8 then return false, "That's too many." end
	command.set_score(player, "rounds", args.count)
	command.add_score("#all", "rounds", 2)
	command.add_score("#all", "rounds", 3)
	command.tag(args.them, "asked")
	command.set_data("state", "open", { 1, "two", { three = true } })
	return player.name .. " starts " .. args.count .. " with " .. args.them.name .. ": " .. args.say
end)
command.on("quiet", function() end)
command.on("broken", function() error("oh no") end)
print(pcall(command.on, "gone", function() end))
local function told(what)
	return function(ok, count, why) print(what, ok, count, why) end
end
world.after(0.1, function()
	command.run("scoreboard objectives add rounds")
	print(command.run("scoreboard players add #all rounds 1", nil, told("added")))
	command.run("/execute if block 150 200 150 Stone", nil, told("air"))
	command.run("give Ken Bread", nil, told("given"))
	command.run("op Ken", nil, told("op"))
end)
world.after(1, function()
	print("all", command.score("#all", "rounds"), command.score("#none", "rounds"))
end)
"##;
    let c = Creation { id: "rounds".into(), manifest: toml::from_str::<Manifest>(&toml).unwrap(), files: [("main.luau".to_string(), main.to_string())].into(), dir: None, origin: Origin::Friend("Ada".into()), stamp: 0, knobs: Default::default(), code: None, all_ages: false };
    assert!(crate::check::check(&c).is_empty(), "{:?}", crate::check::check(&c));
    let mut lib = app.world_mut().resource_mut::<Library>();
    lib.list.insert(c.id.clone(), c.clone());
    lib.running.push(c.id.clone());
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| s.start(&c, &mut w.resource_mut::<crate::creatures::Herd>())).unwrap();
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(600) {
        app.update();
        app.world_mut().run_system_once(crate::commands::functions::run).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    // no cheats are needed for what it does itself
    app.world_mut().resource_mut::<crate::net::Net>().cheats = false;
    let logs = |app: &App| app.world().resource::<Scripts>().vms["rounds"].log.join("\n");
    assert!(logs(&app).contains("there's no [commands.gone]"), "{}", logs(&app));

    // it answers what's typed, with what was typed as what it is
    assert_eq!(type_command(&mut app, "/rounds start 3 Ken @a hello"), ["Ken starts 3 with Ken: @a hello"]);
    assert_eq!(type_command(&mut app, "/rounds start 8 Ken hello"), ["That's too many."]);
    assert_eq!(type_command(&mut app, "/rounds quiet"), Vec::<String>::new());
    assert!(type_command(&mut app, "/rounds broken").iter().any(|t| t.contains("its code stopped with a mistake")));
    assert!(type_command(&mut app, "/rounds nobody")[0].contains("isn't ready"));
    let marks = app.world().resource::<Scripts>().shared.lock().unwrap().store.marks.clone();
    let of = |k: &str| marks.at("rounds").score(&crate::commands::marks::Holder { key: k.into(), name: k.into() }, "rounds");
    assert_eq!((of("p:Ken"), of("#all")), (Some(3), Some(6)));
    assert_eq!(marks.at("rounds").data("@state").unwrap()["open"], serde_json::json!([1, "two", { "three": true }]));

    // its own lines do what its functions may, and no more
    let t = Instant::now();
    while !logs(&app).contains("all ") && t.elapsed() < Duration::from_secs(20) {
        app.update();
        app.world_mut().run_system_once(crate::commands::functions::run).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let said = logs(&app);
    for line in ["added Boolean(true) 1", "air Boolean(false) 0", "given Boolean(false) 0 Bread isn't your creation's", "op Boolean(false) 0", "all 6 Nil"] {
        assert!(said.contains(line), "{line:?} in {said}");
    }
    // and are in the log, all in one entry
    app.world_mut().run_system_once(|mut chat: ResMut<crate::chat::Chat>| chat.functions.leave()).unwrap();
    let log = app.world().resource::<CommandLog>().clone();
    let found = log.look(Find { command: Some("function".into()), ..Default::default() }.look(None).unwrap()).recv().unwrap().lines();
    assert!(found.len() == 1 && found[0].1.contains("Commands from the code of rounds"), "{found:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An operator's command that changes a mini game's round, or a player in it,
/// stops that round counting for the boards, and the log says so; the next
/// one counts again, and so does one only its own commands touched.
#[test]
fn a_round_an_operators_command_changed_puts_nothing_on_the_boards() {
    use crate::cmdlog::{CommandLog, Find};
    use crate::commands::fair::Round;
    use crate::creations::{Creation, Library, Manifest, Origin};
    use crate::script::Scripts;
    // what was done while it waited goes for the round that comes of it
    let on = |phases: &[&str]| {
        let mut r = Round::default();
        phases.iter().for_each(|p| r.goes(p));
        r
    };
    assert!(on(&["waiting", "playing"]).counts());

    home();
    let dir = std::env::temp_dir().join(format!("fair-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.insert_resource(CommandLog::server(dir.clone()));
    app.update();
    let toml = "name = \"Race\"\nmain = \"main.luau\"\n\
        [commands.ready]\nabout = \"Says you're ready\"\nrun = \"ready\"\nwho = \"player\"\n\
        [commands.skip]\nabout = \"Skips this round\"\nrun = \"ready\"\n";
    let main = "local game = require(\"@potluck/game@0.2\")\ngame.round(\"waiting\")\n";
    let files = [("main.luau", main), ("functions/ready.txt", "title @s Ready")];
    let c = Creation { id: "race".into(), manifest: toml::from_str::<Manifest>(toml).unwrap(), files: files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect(), dir: None, origin: Origin::Friend("Ada".into()), stamp: 0, knobs: Default::default(), code: None, all_ages: false };
    let mut lib = app.world_mut().resource_mut::<Library>();
    lib.list.insert(c.id.clone(), c.clone());
    lib.running.push(c.id.clone());
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| s.start(&c, &mut w.resource_mut::<crate::creatures::Herd>())).unwrap();
    app.world_mut().resource_mut::<Voxels>().arena.areas.push(crate::arena::Area { key: "race/map".into(), min: IVec3::new(200, 90, 200), max: IVec3::new(240, 120, 240), rule: crate::arena::Rule::All, players: None, breaks: Default::default(), pvp: false });
    let phase = |app: &App, p: &str| app.world().resource::<Scripts>().shared.lock().unwrap().rounds.get_mut("race").unwrap().goes(p);
    let counts = |app: &App| app.world().resource::<Scripts>().shared.lock().unwrap().rounds["race"].counts();
    let stand = |app: &mut App, p: Vec3| app.world_mut().resource_mut::<crate::player::Me>().pos = p;
    // a win comes to the board only while the round counts
    let win = |app: &mut App| {
        let me = app.world().resource::<crate::net::Net>().my_id;
        if let Some(mut i) = app.world_mut().get_resource_mut::<crate::ui::WorldInfo>() {
            i.in_world = true;
        }
        app.world_mut().resource_mut::<Scripts>().out.scores.push(("race".into(), "wins".into(), false, me, 1.0, true));
        app.update();
        app.world().resource::<Scripts>().shared.lock().unwrap().boards.top("race", "wins", 1).first().map_or(0.0, |s| s.value)
    };
    let (inside, outside) = (Vec3::new(220.0, 100.0, 220.0), Vec3::new(150.0, 100.0, 150.0));

    stand(&mut app, outside);
    phase(&app, "playing");
    type_command(&mut app, "/give Ken Bread 5");
    assert!(counts(&app), "nobody in it was touched");
    stand(&mut app, inside);
    type_command(&mut app, "/list");
    type_command(&mut app, "/time set noon");
    assert_eq!(type_command(&mut app, "/race ready"), Vec::<String>::new());
    assert!(counts(&app), "its own command for everyone is the game");
    assert_eq!(win(&mut app), 1.0);

    stand(&mut app, inside);
    let said = type_command(&mut app, "/give Ken Bread 5");
    assert!(said.iter().any(|t| t.contains("won't count for the boards")), "{said:?}");
    assert!(!counts(&app));
    assert_eq!(win(&mut app), 1.0, "it isn't kept");
    stand(&mut app, inside);
    let said = type_command(&mut app, "/give Ken Bread 5");
    assert!(!said.iter().any(|t| t.contains("boards")), "told once: {said:?}");
    let log = app.world().resource::<CommandLog>().clone();
    let found = |command: &str| format!("{:?}", log.look(Find { command: Some(command.into()), ..Default::default() }.look(None).unwrap()).recv().unwrap().lines());
    assert_eq!(found("give").matches("stopped a round of race counting for the boards").count(), 1, "{}", found("give"));

    // the next one counts, until someone steps in again
    phase(&app, "ending");
    assert!(!counts(&app));
    phase(&app, "waiting");
    assert!(counts(&app));
    assert_eq!(win(&mut app), 2.0);
    for line in ["/race skip", "/fill 230 95 230 245 95 232 Stone", "/undo confirm", "/gamerule pvp true", "/heal Ken"] {
        stand(&mut app, inside);
        if line == "/undo confirm" {
            type_command(&mut app, "/undo last");
            assert!(counts(&app), "it only says what it would do");
        }
        let said = type_command(&mut app, line);
        assert!(!counts(&app), "{line}: {said:?}");
        phase(&app, "starting");
        phase(&app, "waiting");
        assert!(!counts(&app), "{line}: still the same one, waiting");
        phase(&app, "playing");
        phase(&app, "waiting");
    }
    assert!(found("race").contains("stopped a round of race"), "a function's entry says it too: {}", found("race"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A creation's functions run by themselves: as it starts, 20 times a second
/// and on what players do, with scores of its own, whether the world has
/// cheats or not; and one that never ends is turned off.
#[test]
fn a_creations_functions_run_by_themselves() {
    use crate::chat::Chat;
    use crate::cmdlog::{CommandLog, Find};
    use potluck_commands::functions::ByItself;
    use crate::commands::marks::Holder;
    use crate::creations::{Creation, Library, Manifest, Origin};
    use crate::script::Scripts;
    home();
    let dir = std::env::temp_dir().join(format!("by-itself-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.insert_resource(CommandLog::server(dir.clone()));
    app.update();
    let manifest: Manifest = toml::from_str("name = \"Counter\"\nmain = \"main.luau\"\n[functions]\nload = [\"setup\"]\ntick = [\"loop\", \"forever\"]\n[functions.on]\nplayer_fell = \"fell\"\nblock_placed = \"placed\"\n").unwrap();
    let files = [
        ("main.luau", "print(1)"),
        ("functions/setup.txt", "scoreboard objectives add n\nscoreboard objectives add up\nscoreboard players set #up up 0\ndata modify storage doors open set value true"),
        ("functions/loop.txt", "scoreboard players add #up up 1"),
        ("functions/forever.txt", "function forever"),
        ("functions/fell.txt", "scoreboard players add #fell n 1\nscoreboard players add @s n 1\nexecute if block ~ ~ ~ Stone run scoreboard players add #stone n 1"),
        ("functions/placed.txt", "execute if block ~ ~ ~ Stone if data storage counter:doors open run scoreboard players add #placed counter:n 1"),
    ];
    let c = Creation { id: "counter".into(), manifest, files: files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect(), dir: None, origin: Origin::Mine, stamp: 0, knobs: Default::default(), code: None, all_ages: false };
    assert!(c.manifest.functions.check(|f| c.files.contains_key(f)).is_ok());
    let mut wrong = c.clone();
    wrong.manifest.functions.on.insert("player_slept".into(), "fell".into());
    assert!(wrong.manifest.functions.check(|f| wrong.files.contains_key(f)).unwrap_err().contains("doesn't know \"player_slept\""));
    wrong.manifest.functions = ByItself { tick: vec!["lop".into()], ..Default::default() };
    assert!(wrong.manifest.functions.check(|f| wrong.files.contains_key(f)).unwrap_err().contains("names \"lop\", but there's no functions/lop.txt"));

    // it needs no cheats, as its code doesn't
    app.world_mut().resource_mut::<crate::net::Net>().cheats = false;
    let begin = |app: &mut App, c: &Creation| {
        let mut lib = app.world_mut().resource_mut::<Library>();
        lib.list.insert(c.id.clone(), c.clone());
        if !lib.running.contains(&c.id) {
            lib.running.push(c.id.clone());
        }
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| s.start(c, &mut w.resource_mut::<crate::creatures::Herd>())).unwrap();
    };
    begin(&mut app, &c);
    let score = |app: &App, who: &str, o: &str| app.world().resource::<Scripts>().shared.lock().unwrap().store.marks.at("counter").score(&Holder { key: who.into(), name: who.into() }, o);
    let until = |app: &mut App, done: &dyn Fn(&App) -> bool| {
        let t = Instant::now();
        while !done(app) {
            assert!(t.elapsed() < Duration::from_secs(20), "waited too long");
            app.update();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    until(&mut app, &|a| score(a, "#up", "up").is_some_and(|n| n > 1));
    // about 20 a second, by the world's own clock, and none made up for
    let (n, t) = (score(&app, "#up", "up").unwrap(), app.world().resource::<Time>().elapsed_secs());
    until(&mut app, &|a| a.world().resource::<Time>().elapsed_secs() > t + 2.0);
    let (ran, over) = (score(&app, "#up", "up").unwrap() - n, app.world().resource::<Time>().elapsed_secs() - t);
    assert!(ran > 5 && ran as f32 <= over * 20.0 + 1.0, "{ran} in {over} s");

    // the one that never ends goes off by itself, and its maker reads why
    let told = |app: &App| app.world().resource::<Scripts>().vms["counter"].log.iter().any(|l| l.contains("counter:forever stopped at a limit 20 times in a row"));
    until(&mut app, &told);
    let log = app.world().resource::<CommandLog>().clone();

    // what players do, where it was and as who did it: here only for the
    // ones in its areas
    let at = IVec3::new(200, 100, 200);
    app.world_mut().resource_mut::<Voxels>().set(at, crate::blocks::by_name("Stone").unwrap());
    let me = app.world().resource::<crate::net::Net>().my_id;
    for _ in 0..3 {
        app.world_mut().resource_mut::<Scripts>().fell(me, at.as_vec3());
    }
    app.world_mut().resource_mut::<Scripts>().player_block(me, at, crate::blocks::AIR, crate::blocks::by_name("Stone").unwrap());
    until(&mut app, &|a| score(a, "#fell", "n") == Some(3) && score(a, "#placed", "n") == Some(1));
    assert_eq!((score(&app, "#stone", "n"), score(&app, "p:Ken", "n")), (Some(3), None));
    let feet = app.world().resource::<crate::player::Me>().pos.floor().as_ivec3();
    app.world_mut().resource_mut::<Voxels>().arena.areas.push(crate::arena::Area { key: "counter/pen".into(), min: feet - 3, max: feet + 3, rule: crate::arena::Rule::Open, players: None, breaks: Default::default(), pvp: false });
    app.world_mut().resource_mut::<Scripts>().fell(me, at.as_vec3());
    until(&mut app, &|a| score(a, "#fell", "n") == Some(4));
    assert_eq!(score(&app, "p:Ken", "n"), Some(1));

    // its names are its own: ops write them with whose they are
    app.world_mut().resource_mut::<crate::net::Net>().cheats = true;
    let run = |app: &mut App, line: &str| type_command(app, line).first().cloned().unwrap_or_default();
    assert!(run(&mut app, "/scoreboard players get #fell n").starts_with("There's no objective called n"));
    assert_eq!(run(&mut app, "/scoreboard players get #fell counter:n"), "#fell's n is 4.");
    assert_eq!(run(&mut app, "/scoreboard objectives list"), "Objectives: counter:n, counter:up.");
    assert_eq!(run(&mut app, "/data get storage counter:doors open"), "counter:doors's open: true");
    assert!(run(&mut app, "/scoreboard objectives add nobody:n").starts_with("No creation called nobody"));
    run(&mut app, "/scoreboard objectives add n");
    run(&mut app, "/scoreboard players set #fell n 50");
    assert_eq!(run(&mut app, "/scoreboard players operation #x n = #fell counter:n"), "Both of those have to be the same creation's, or the world's.");
    assert!(run(&mut app, "/execute if entity @s[scores={counter:n=1}] run scoreboard players set #sees n 1").contains('1'));
    assert!(run(&mut app, "/execute if entity @s[scores={n=1}] run scoreboard players set #sees n 2").starts_with("The test didn't pass"));

    // an entry a minute for each, which can be undone; the tick one's says
    // what it missed, and another creation can't reach these
    app.world_mut().resource_mut::<Chat>().functions.leave();
    let said = |id: u64| log.look(Find { id: Some(id.to_string()), ..Default::default() }.look(None).unwrap()).recv().unwrap().lines();
    let entries: Vec<(u64, String)> = log.undos().iter().map(|e| (e.id, format!("{:?}", said(e.id)))).collect();
    let of = |name: &str| entries.iter().filter(|e| e.1.contains(&format!("/function counter:{name}"))).collect::<Vec<_>>();
    assert!(matches!(of("fell")[..], [(_, e)] if e.contains("in 4 runs") && e.contains("something a player did")), "{entries:?}");
    assert!(matches!(of("loop")[..], [(_, e)] if e.contains("from a tick")), "{entries:?}");
    let fell = of("fell")[0].0;
    run(&mut app, &format!("/undo {fell}"));
    run(&mut app, "/undo confirm");
    assert_eq!((score(&app, "#fell", "n"), score(&app, "p:Ken", "n"), score(&app, "#placed", "n")), (None, None, Some(1)));
    app.world_mut().resource_mut::<Library>().list.get_mut("woolly").unwrap().files.insert("functions/go.txt".into(), "scoreboard players set #up counter:up 0\nscoreboard objectives add n".into());
    app.world_mut().resource_mut::<Chat>().functions.look_again();
    let said = run(&mut app, "/function woolly:go");
    assert!(said.contains("2 commands, and 1 didn't work (woolly:go line 1: counter:up isn't this creation's"), "{said}");

    // starting again turns on what was off, with its files as they are now
    let mut c = c;
    c.files.insert("functions/forever.txt".into(), "scoreboard players add #forever n 1".into());
    begin(&mut app, &c);
    until(&mut app, &|a| score(a, "#forever", "n").is_some_and(|n| n > 2));

    // with cheats off, what it scheduled itself still runs, and what someone
    // did waits
    app.world_mut().resource_mut::<crate::net::Net>().cheats = false;
    {
        let scripts = app.world().resource::<Scripts>();
        let store = &mut scripts.shared.lock().unwrap().store;
        store.timers.extend([("counter:fell".to_string(), 0.0), ("counter:placed".to_string(), 0.0)]);
        store.timer_by.insert("counter:placed".into(), "ken".into());
    }
    until(&mut app, &|a| !a.world().resource::<Scripts>().shared.lock().unwrap().store.timers.contains_key("counter:fell"));
    assert!(app.world().resource::<Scripts>().shared.lock().unwrap().store.timers.contains_key("counter:placed"));

    // and it's all kept with the world
    let store = app.world().resource::<Scripts>().shared.lock().unwrap().store.clone();
    let path = dir.join("store.json");
    std::fs::write(&path, serde_json::to_string(&store).unwrap()).unwrap();
    assert!(crate::script::Store::load(&path).marks.at("counter").has_objective("up"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `/data` keeps JSON under names and on players and creatures, reads those and
/// blocks, `/execute if data` asks after it, and `/undo` puts it back.
#[test]
fn data_is_kept_read_changed_and_put_back() {
    use crate::script::Scripts;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.update();
    fn run(app: &mut App, line: &str) -> String {
        type_command(app, line).first().cloned().unwrap_or_default()
    }
    let kept = |app: &App| app.world().resource::<Scripts>().shared.lock().unwrap().store.marks.clone();
    let quest = |app: &App| kept(app).data("@quest").cloned().unwrap_or_default();
    let (x, z) = (150, 150);
    let y = app.world().resource::<Voxels>().top(x, z) + 1;
    app.world_mut().resource_mut::<Voxels>().set_note(IVec3::new(x, y, z), crate::holders::Note { lines: vec!["Hello".into()], things: vec![] });
    run(&mut app, "/team add red");
    run(&mut app, "/team join red Ken");
    app.world_mut().resource_mut::<crate::chat::Chat>().use_words("blast");
    for (line, said) in [
        ("/data list", "Nothing's stored."),
        ("/data get storage quest", "quest: {}"),
        ("/data modify storage quest doors.north set value true", "quest's doors.north is true."),
        ("/data modify storage quest doors.north set value true", "Nothing changed: quest is like that already."),
        ("/data merge storage quest {\"doors\":{\"south\":false},\"step\":1.5}", "quest is {\"doors\":{\"north\":true,\"south\":false},\"step\":1.5}."),
        ("/data modify storage quest found append value a red key", "quest's found is [\"a red key\"]."),
        ("/data modify storage quest found prepend value 7", "quest's found is [7,\"a red key\"]."),
        ("/data modify storage quest found append from storage quest doors", "quest's found is [7,\"a red key\",{\"north\":true,\"south\":false}]."),
        ("/data get storage quest found[-1].north", "quest's found[-1].north: true"),
        ("/data modify storage quest found[1] set value gone", "quest's found[1] is \"gone\"."),
        ("/data modify storage quest found[9] set value 1", "There's no found[9] on quest, and what's in the way isn't a map or that far along a list."),
        ("/data modify storage quest step append value 1", "step on quest is a number, not a list."),
        ("/data modify storage quest step merge value 1", "Only a map goes into a map."),
        ("/data get storage quest nothing", "There's no nothing on quest."),
        ("/data remove storage quest nothing", "There's nothing there on quest."),
        ("/data merge storage quest 5", "Only a map goes into a map."),
        ("/data merge storage quest {\"a b\":1}", "\"a b\" can't be a name here: letters, digits, _, - and +, up to 32."),
        ("/data modify storage quest word set value a blast", "Chat hides a word in that, so it can't be kept."),
        ("/data modify storage quest the_blast set value 1", "Chat hides a word in that, so it can't be kept."),
        ("/data list", "Stored: quest."),
        ("/data get entity Ken team", "Ken's team: \"red\""),
        ("/data modify entity Ken level set value 9", "That's the game's own to say: only what's under data can be changed, like data.quest."),
        ("/data modify entity @a data.lives set value 3", "Ken's lives is 3."),
        ("/data get entity @s data", "Ken's data: {\"lives\":3}"),
        ("/data modify storage quest lives set from entity @s data.lives", "quest's lives is 3."),
        ("/data modify storage quest sign set from block 150 Y 150 lines[0]", "quest's sign is \"Hello\"."),
        ("/data get block 150 Y 150 lines", "the block at 150, Y, 150's lines: [\"Hello\"]"),
        ("/execute if data storage quest doors.north", "That's so."),
        ("/execute unless data storage quest doors.west", "That's so."),
        ("/execute if data entity Ken data.lives", "That's so."),
        ("/execute unless data entity @e[type=dragon,limit=1] data.lives", "That's so."),
        ("/execute if data block 150 Y 150 lines", "That's so."),
        ("/execute as Ken run data remove entity @s data.lives", "Removed Ken's lives."),
        ("/execute unless data entity Ken data", "That's so."),
    ] {
        let (line, said) = (line.replace('Y', &y.to_string()), if line.contains('Y') { said.replace('Y', &y.to_string()) } else { said.to_string() });
        assert_eq!(run(&mut app, &line), said, "{line}");
    }
    assert!(run(&mut app, "/data modify storage quest x set value {\"a\":").contains("isn't written right"));
    assert!(run(&mut app, "/data modify storage quest a..b set value 1").contains("a path into it"));
    assert!(run(&mut app, "/data get entity Ken").contains("\"mode\":\"survival\""));

    // each undo puts back its own, and leaves what's changed since
    let before = quest(&app);
    run(&mut app, "/data remove storage quest found[0]");
    assert_eq!(quest(&app)["found"][0], "gone");
    run(&mut app, "/data modify storage quest doors.north set value false");
    let shown = run(&mut app, "/undo last");
    assert!(shown.contains("sets quest's doors.north to true"), "{shown}");
    run(&mut app, "/undo confirm");
    let n = app.world().resource::<crate::cmdlog::CommandLog>().undos().iter().map(|u| u.id).nth(2).unwrap();
    run(&mut app, &format!("/undo {n}"));
    run(&mut app, "/undo confirm");
    assert_eq!(quest(&app), before);
    let said = type_command(&mut app, "/data remove storage quest");
    assert_eq!(said[0], "Removed quest.");
    assert!(said[1].starts_with("/undo "), "{said:?}");
    assert_eq!(run(&mut app, "/data list"), "Nothing's stored.");
    run(&mut app, "/undo last");
    run(&mut app, "/undo confirm");
    assert_eq!(quest(&app), before);

    // no more than there's room for
    run(&mut app, "/data modify storage big all set value [\"0123456789012345678901234567890123456789\"]");
    let mut full = String::new();
    for _ in 0..14 {
        full = run(&mut app, "/data modify storage big all append from storage big all");
        if full.contains("KB") {
            break;
        }
    }
    assert_eq!(full, "That comes to more than the 64 KB one keeps.");
}

/// Where someone incognito is isn't in what `/data` reads of them, but for
/// the world's host, and a younger player keeps no sentences.
#[test]
fn data_keeps_where_someone_incognito_is_to_the_host() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{host, Answer, Asked, Player};
    let at = |id: u32, name: &str| Player { id, name: name.into(), op: true, pos: Vec3::new(5.0, 6.0, 7.0), ..Default::default() };
    let here = [at(1, "Ken"), at(2, "Ada"), Player { quiet: true, ..at(3, "Kes") }];
    let ride = [crate::commands::creatures::Creature { id: 9, creation: "duck".into(), kind: "Duck".into(), pos: Vec3::new(5.0, 6.0, 7.0), yaw: 0.0, tall: 1.0, rider: Some(3) }];
    let mut chat = Chat::default();
    let mut ask = |id: u32, young: bool, text: &str| {
        let name = here[id as usize - 1].name.clone();
        match host(&mut chat, Asked { who: Speaker { id, name: &name, young }, text, here: &here, creatures: &ride, kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: id as f64 * 100.0, inside: None, made: &crate::commands::made::NONE }) {
            Ok(a) => match a.as_slice() {
                [Answer::Tell { text, .. }] => text.clone(),
                a => format!("{a:?}"),
            },
            Err(e) => e,
        }
    };
    assert!(ask(1, false, "/data get entity Kes").contains("pos") && ask(3, false, "/data get entity @s").contains("pos") && ask(2, false, "/data get entity Ken").contains("pos"));
    assert!(!ask(2, false, "/data get entity Kes").contains("pos") && !ask(2, false, "/data get entity @e[type=duck]").contains("pos"));
    assert_eq!(ask(2, false, "/data get entity Kes pos[0]"), "There's no pos[0] on Kes.");
    assert!(ask(2, false, "/execute if data entity Kes pos").contains("didn't pass") || ask(2, false, "/execute if data entity Kes pos").contains("isn't so"));
    assert!(ask(2, false, "/execute at Kes run data get block ~ ~ ~").contains("stays theirs"));
    assert!(ask(2, true, "/data modify storage a b set value come and find me").contains("single words"));
    assert!(ask(2, true, "/data modify storage a b set value open").contains("Data"));
}

/// `/undo` puts back the time by as much as it was moved, and the weather and
/// the season as they were held, or lets them go again.
#[test]
fn the_time_the_weather_and_the_season_are_put_back() {
    use crate::render::Clock;
    use crate::script::Scripts;
    use crate::sky::{Kind, Season};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    let undo = |app: &mut App, what: &str| {
        let shown = type_command(app, &format!("/undo {what}"));
        (shown[0].clone(), type_command(app, "/undo confirm")[0].clone())
    };
    let time = |app: &App| crate::commands::ticks_of(app.world().resource::<Clock>().time);
    type_command(&mut app, "/time set 6000");
    let said = type_command(&mut app, "/time set 18000");
    assert!(said[0] == "The time is 18000." && said[1].starts_with("/undo "), "{said:?}");
    // the day has gone on by 1000 since, and does so from where it was
    app.world_mut().resource_mut::<Clock>().time += 1000.0 / 24000.0;
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("sets the time to 7000."), "{shown}");
    assert!(done.starts_with("Set the time to 7000."), "{done}");
    assert_eq!(time(&app), 7000);
    assert_eq!(app.world().resource::<Scripts>().shared.lock().unwrap().day, Some(app.world().resource::<Clock>().time));

    let sky = |app: &App| {
        let s = app.world().resource::<Scripts>();
        (s.sky().kind, s.weather_held().is_some(), s.season_locked())
    };
    let own = sky(&app);
    assert!(!own.1 && own.2.is_none());
    type_command(&mut app, "/weather snow 60s");
    type_command(&mut app, "/weather thunder");
    assert_eq!(sky(&app).0, Kind::Storm);
    let (_, done) = undo(&mut app, "last");
    assert!(done.starts_with("Set the weather to snow for 1:00."), "{done}");
    assert_eq!(sky(&app).0, Kind::Snow);
    let (shown, _) = undo(&mut app, "last");
    assert!(shown.contains("sets the weather to the world's own."), "{shown}");
    assert_eq!(sky(&app), own);
    // rain that has stopped by itself has nothing to put back
    type_command(&mut app, "/weather rain 60s");
    app.world_mut().resource_mut::<Scripts>().tick_weather(100.0);
    assert!(undo(&mut app, "last").0.contains("The weather is as it was already."));

    type_command(&mut app, "/season set winter");
    type_command(&mut app, "/season set auto");
    let (_, done) = undo(&mut app, "last");
    assert!(done.starts_with("Set the season to winter."), "{done}");
    assert_eq!(sky(&app).2, Some(Season::Winter));
    // one somebody has set since stays, unless it's forced
    type_command(&mut app, "/season set summer");
    let n = app.world().resource::<crate::cmdlog::CommandLog>().undos();
    let winter = n.iter().filter(|u| !u.is_undo).nth(2).unwrap().id;
    assert!(undo(&mut app, &winter.to_string()).0.contains("1 changed since"));
    assert_eq!(sky(&app).2, Some(Season::Summer));
}

/// Any kind of creature may be summoned: one that can't do without what its
/// creation gives it goes again, and never stops the others.
#[test]
fn summoning_any_kind_never_stops_a_creation() {
    use crate::script::Scripts;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    app.update();
    let kinds = app.world().resource::<Scripts>().kind_names();
    assert!(kinds.len() > 50 && kinds.contains(&"woolly".to_string()), "{kinds:?}");
    let y = app.world().resource::<Voxels>().top(150, 150) + 1;
    let mut left = vec![];
    for k in &kinds {
        let said = type_command(&mut app, &format!("/summon {k} 150 {y} 150"));
        assert!(said[0].starts_with("Summoned"), "{k}: {said:?}");
        app.world_mut().resource_scope(|w, mut herd: Mut<Herd>| {
            w.resource_scope(|w, mut voxels: Mut<Voxels>| {
                let mut s = w.resource_mut::<Scripts>();
                for _ in 0..12 {
                    s.tick(&mut voxels, &mut herd, 0.1);
                }
                left.extend(s.out.toasts.drain(..).filter(|t| t.contains("by a command")));
                for (id, vm) in &s.vms {
                    assert!(vm.error.is_none(), "{k} in {id}: {:?}", vm.error);
                }
            });
        });
        type_command(&mut app, "/kill @e[type=!player]");
    }
    // the ones that do go again, by name, so a new one is noticed
    let gone: Vec<&str> = left.iter().map(|t| t.split(" can't").next().unwrap()).collect();
    assert_eq!(gone, ["Fenlure (open)", "Sea turtle"]);
}

/// `/effect` does what creations' own perks do, for a time, and `/spawnpoint`
/// says where someone wakes until they lie in a bed; `/undo` puts both back.
#[test]
fn effects_and_spawn_points_last_as_long_as_they_say() {
    use crate::player::Me;
    use crate::script::Scripts;
    use bevy::ecs::system::RunSystemOnce;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(Me::default());
    let me = app.world().resource::<crate::net::Net>().my_id;
    let undo = |app: &mut App, what: &str| {
        let shown = type_command(app, &format!("/undo {what}"));
        (shown[0].clone(), type_command(app, "/undo confirm")[0].clone())
    };
    // the host's own player is here once the world's gone on a little
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    app.world_mut().resource_mut::<Scripts>().set_pockets(me, true, &[], 0, None);
    let t = Instant::now();
    while !app.world().resource::<Scripts>().shared.lock().unwrap().names.contains_key(&me) && t.elapsed() < Duration::from_secs(10) {
        app.update();
    }
    let haste = |app: &mut App| {
        app.update();
        app.world().resource::<Me>().haste
    };
    assert_eq!(haste(&mut app), 1.0);
    assert_eq!(type_command(&mut app, "/effect give Ken haste 60 2"), ["Gave Ken Haste 2 for 1:00."]);
    assert_eq!(haste(&mut app), 2.0);
    assert!(app.world().resource::<Me>().pieces.values().any(|p| p.text.starts_with("Haste 2\n") && p.at == crate::script::EFFECT), "it's on the screen");
    // a weaker one takes its place, and undoing gives the first back
    let said = type_command(&mut app, "/effect give @s haste");
    assert_eq!(said[0], "Gave Ken Haste for 0:30.");
    assert!(said[1].starts_with("/undo "), "{said:?}");
    assert_eq!(haste(&mut app), 1.5);
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("sets Ken's haste to 2 for "), "{shown}");
    assert!(done.starts_with("Set Ken's haste to 2 for "), "{done}");
    assert_eq!(haste(&mut app), 2.0);
    // a perk, and all of them ended at once
    type_command(&mut app, "/effect give Ken night_sight 1000 4");
    app.update();
    assert_eq!(app.world().resource::<Me>().perks[0], 4.0);
    assert_eq!(type_command(&mut app, "/effect clear")[0], "Ended Ken's night sight, haste.");
    assert_eq!(haste(&mut app), 1.0);
    assert_eq!(app.world().resource::<Me>().perks[0], 0.0);
    assert!(!app.world().resource::<Me>().pieces.keys().any(|k| k.0.starts_with(crate::commands::players::FROM)));
    assert_eq!(type_command(&mut app, "/effect clear Ken luck"), ["Ken has no luck from a command."]);
    undo(&mut app, "last");
    assert_eq!(haste(&mut app), 2.0);
    // they run out
    type_command(&mut app, "/effect give Ken luck 5");
    {
        let s = app.world().resource::<Scripts>();
        let mut sh = s.shared.lock().unwrap();
        sh.ui.time += 2000.0;
        sh.run_effects();
        assert!(sh.effects.is_empty() && sh.perks.is_empty());
    }
    assert_eq!(haste(&mut app), 1.0);
    // and one that has isn't something anybody changed
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("puts nothing back. Ken's luck is as it was already."), "{shown}");
    assert!(!shown.contains("changed since") && !done.contains("changed since"), "{shown} {done}");

    // where they wake
    let wake = |app: &mut App| {
        app.update();
        app.world().resource::<Me>().wake
    };
    assert_eq!(wake(&mut app), None);
    let (x, z) = (150, 150);
    let y = app.world().resource::<crate::world::Voxels>().top(x, z) + 1;
    let said = type_command(&mut app, &format!("/spawnpoint Ken {x} {y} {z}"));
    assert_eq!(said, [format!("Ken wakes at {x}, {y}, {z} after a fall now.")]);
    let at = wake(&mut app).unwrap();
    assert_eq!(at.floor().as_ivec3(), IVec3::new(x, y, z));
    assert!(type_command(&mut app, &format!("/spawnpoint Ken {x} {y} {z}"))[0].contains("already"));
    assert!(type_command(&mut app, "/spawnpoint Ken 9999999 60 0")[0].contains("past the edge"));
    // and that's where a fall ends
    app.init_resource::<crate::input::Controls>().init_resource::<crate::ui::Focus>();
    app.world_mut().resource_mut::<Me>().health = 0.0;
    app.world_mut().run_system_once(crate::player::walk).unwrap();
    assert!(app.world().resource::<Me>().pos.distance(at) < 0.1);
    assert!(app.world().resource::<crate::ui::Toasts>().0.iter().any(|(t, _)| t.contains("Back to your spawn point.")));
    // but a mini game says where its own players come back
    {
        let mut lib = app.world_mut().resource_mut::<Library>();
        lib.running.push("bedwars".into());
        assert!(lib.minigame_running());
    }
    let there = at + Vec3::new(20.0, 30.0, 0.0);
    {
        let mut m = app.world_mut().resource_mut::<Me>();
        (m.pos, m.health) = (there, 0.0);
    }
    app.world_mut().run_system_once(crate::player::walk).unwrap();
    assert!(app.world().resource::<Me>().pos.distance(at) > 10.0);
    app.world_mut().resource_mut::<Library>().running.retain(|r| r != "bedwars");
    // kept with the world, by name
    let kept = serde_json::to_string(&app.world().resource::<Scripts>().shared.lock().unwrap().store).unwrap();
    assert_eq!(serde_json::from_str::<crate::script::Store>(&kept).unwrap().wakes["Ken"], at.to_array());
    assert!(type_command(&mut app, "/spawnpoint Ken reset")[0].contains("by a bed or at the start"));
    assert_eq!(wake(&mut app), None);
    let (shown, _) = undo(&mut app, "last");
    assert!(shown.contains(&format!("sets Ken's spawn point to {x}, {y}, {z}")), "{shown}");
    assert_eq!(wake(&mut app), Some(at));
    // a bed since then is their own doing, and stays unless it's forced
    type_command(&mut app, &format!("/spawnpoint Ken {} {y} {z}", x + 3));
    assert_ne!(wake(&mut app), Some(at));
    app.world_mut().resource_mut::<Scripts>().slept(me);
    assert_eq!(wake(&mut app), None);
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.contains("1 changed since"), "{shown}");
    assert!(done.contains("1 changed since, and stayed"), "{done}");
    assert_eq!(wake(&mut app), None);
    undo(&mut app, "last force");
    assert_eq!(wake(&mut app), Some(at));

    // in creative there's nothing for them to do
    app.world_mut().resource_mut::<crate::settings::Settings>().survival = false;
    app.world_mut().resource_mut::<Scripts>().set_pockets(me, false, &[], u32::MAX, None);
    assert!(type_command(&mut app, "/effect give Ken luck")[0].starts_with("Ken is in creative"));
    // and every effect has a picture, and does something
    for (name, icon) in crate::commands::players::EFFECTS {
        assert!(["haste", "strength", "healing", "guard"].contains(&name) || crate::script::PERKS.contains(&name), "{name}");
        assert!(crate::items::by_name(icon).is_some(), "{name}: {icon}");
    }
}

/// `/fill` and `/setblock` change what they say, and `/undo` gives back the
/// same world, byte for byte, signs and doors and all; and an undo can be
/// undone too.
#[test]
fn undo_gives_back_the_same_world() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::blocks::{by_name, AIR};
    use crate::chat::Chat;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    fn run(app: &mut App, line: &str) -> Vec<String> {
        app.world_mut().resource_mut::<crate::ui::Toasts>().0.clear();
        app.world_mut().resource_mut::<Chat>().ran_nothing();
        app.world_mut().resource_mut::<Chat>().commands.push(line.into());
        let t = Instant::now();
        loop {
            app.world_mut().run_system_once(crate::chat::run).unwrap();
            if app.world().resource::<Chat>().work.is_empty() || t.elapsed() > Duration::from_secs(60) {
                break;
            }
        }
        app.world().resource::<crate::ui::Toasts>().0.iter().map(|(t, _)| t.clone()).collect()
    }
    let b = |n: &str| by_name(n).unwrap();
    let at = |app: &App, x: i32, y: i32, z: i32| app.world().resource::<Voxels>().at(IVec3::new(x, y, z));
    // something of everything in the way: a door, a sign that says something
    // and a shelf with something on it
    let sign = IVec3::new(103, 100, 100);
    {
        let mut v = app.world_mut().resource_mut::<Voxels>();
        v.place(IVec3::new(101, 100, 100), b("Oak door"));
        v.place(sign, b("Sign"));
        v.set_note(sign, crate::holders::Note { lines: vec!["Mind the gap".into()], things: vec![] });
        v.dropped.clear();
    }
    let before = app.world().resource::<Voxels>().encode();
    let same = |app: &App| app.world().resource::<Voxels>().encode() == before;

    assert_eq!(run(&mut app, "/fill 100 100 100 109 105 109 Stone"), ["Changed 600 blocks. /undo 1 puts what was there back."]);
    assert!(!same(&app) && at(&app, 105, 103, 105) == b("Stone") && at(&app, 110, 103, 105) == AIR);
    assert!(app.world().resource::<Voxels>().dropped.is_empty(), "the sign is kept with the undo");
    assert_eq!(run(&mut app, "/undo confirm"), ["There's nothing to confirm: /undo last, or /undo and a command's number, first."]);
    let shown = run(&mut app, "/undo last");
    assert!(shown.len() == 1 && shown[0].starts_with("Undoing command 1 puts back 600 blocks."), "{shown:?}");
    assert!(!same(&app), "asking changes nothing");
    assert_eq!(run(&mut app, "/undo confirm"), ["Put back 600 blocks. /undo 4 puts it back."]);
    assert!(same(&app), "the same world, byte for byte");
    assert_eq!(app.world().resource::<Voxels>().notes[&sign].lines, ["Mind the gap"]);
    assert_eq!(run(&mut app, "/undo 1"), ["Command 1 is undone already."]);
    // the undo undone, and then the first can be undone again
    run(&mut app, "/undo 4");
    run(&mut app, "/undo confirm");
    assert_eq!(at(&app, 105, 103, 105), b("Stone"));
    run(&mut app, "/undo 1");
    run(&mut app, "/undo confirm");
    assert!(same(&app));

    // the sides alone, only what's empty, and only what's one block
    run(&mut app, "/fill 100 110 100 104 114 104 Stone hollow");
    assert_eq!((at(&app, 100, 112, 102), at(&app, 102, 112, 102)), (b("Stone"), AIR));
    assert_eq!(run(&mut app, "/fill 100 110 100 104 114 104 Sand keep")[0].split('.').next(), Some("Changed 27 blocks"));
    assert_eq!(run(&mut app, "/fill 100 110 100 104 114 104 Glass replace Sand")[0].split('.').next(), Some("Changed 27 blocks"));
    assert_eq!(run(&mut app, "/fill 100 110 100 104 114 104 Dirt outline")[0].split('.').next(), Some("Changed 98 blocks"));
    assert_eq!(at(&app, 102, 112, 102), b("Glass"));
    run(&mut app, "/setblock 102 112 102 Gravel");
    // someone builds over some of it by hand: that stays, unless forced
    app.world_mut().resource_mut::<Voxels>().set(IVec3::new(100, 110, 100), b("Glass"));
    let shown = run(&mut app, "/undo by=ken since=1h");
    assert!(shown[0].contains("Undoing 5 commands") && shown[0].contains("add force"), "{shown:?}");
    let done = run(&mut app, "/undo confirm");
    assert!(done[0].contains("changed since, and stayed"), "{done:?}");
    assert_eq!((at(&app, 100, 110, 100), at(&app, 100, 112, 102), at(&app, 102, 112, 102)), (b("Glass"), AIR, AIR));
    app.world_mut().resource_mut::<Voxels>().set(IVec3::new(100, 110, 100), AIR);
    assert!(same(&app));

    // what it won't do
    for (line, why) in [
        ("/fill 0 60 0 200 60 200 Stone", "32,768"),
        ("/fill 0 -128 0 1 -128 1 Stone", "The world goes from"),
        ("/setblock 9000 60 9000 Stone", "isn't loaded"),
        ("/undo by=Nobody", "nothing like that"),
        ("/undo since=1h", "Say whose"),
        ("/undo by=Ken since=soon", "since: expected"),
        ("/undo 999", "nothing to put back for command 999"),
        ("/setblock 100 100 100 Air", "Nothing changed"),
    ] {
        let said = run(&mut app, line);
        assert!(said.len() == 1 && said[0].contains(why), "{line}: {said:?}");
    }
    assert!(same(&app));
}

/// A buried ore a server keeps to itself doesn't show in what `/fill` and
/// `/undo` say, and an undo still puts it back.
#[test]
fn undo_puts_hidden_ores_back_and_says_nothing_of_them() {
    use crate::blocks::by_name;
    use crate::cmdlog::{CommandLog, Person, Sent};
    use crate::commands::undo::{confirm, show, How, Job, Back, Which, Work};
    let (rock, ore) = (by_name("Stone").unwrap(), crate::blocks::game_ids().find(|b| crate::underground::is_ore(*b)).unwrap());
    let mut v = Voxels::empty(1);
    v.ores = Some(77);
    let mid = IVec3::new(4, 40, 4);
    for x in 0..9 {
        for y in 36..45 {
            for z in 0..9 {
                v.set(IVec3::new(x, y, z), rock);
            }
        }
    }
    v.set(mid, ore);
    let looks = v.shown(mid).unwrap();
    assert_ne!(looks, ore);
    let log = CommandLog::default();
    let ken = || Person::new("Ken", None);
    let mut go = |v: &mut Voxels, jobs: Vec<Job>, undid: Vec<u64>| {
        let id = log.start(&Sent { by: ken(), via: "chat", command: Some("fill"), gated: true, line: "/fill", pos: None, to: vec![] }).unwrap();
        let mut w = Work::new(id, log.clone(), ken(), 1, None, crate::commands::Done::all(0), jobs, undid, Default::default());
        while !w.step(v) {}
        w.end()
    };
    // looking for it finds nothing, unless you may know
    let find = |sees| vec![Job::fill(mid - 1, mid + 1, by_name("Glass").unwrap(), How::Only(ore), sees)];
    assert!(go(&mut v, find(false), vec![]).starts_with("Nothing changed"));
    assert_eq!(v.at(mid), ore);
    // and turning it into what it looks like is no change anyone's told of
    assert!(go(&mut v, vec![Job::fill(mid, mid, looks, How::All, false)], vec![]).starts_with("Nothing changed"));
    assert_eq!(v.at(mid), looks);
    let set = crate::commands::settings::Set { rules: Default::default(), danger: Default::default() };
    let (shown, said) = show(&log, &v, set, crate::commands::undo::Now { marks: &crate::commands::marks::NONE, mine: None, has: &|_, _| Err(String::new()), is: &|_, _| None, stuck: &|_| None, stands: &|_| Default::default(), bars: &|_| None, owns: true }, Which::Last { force: false }, 0.0).unwrap();
    assert!(said.contains("puts back 0 blocks"), "{said}");
    let Back { jobs, undid, .. } = confirm(&log, Some(shown), set, 1.0, false).unwrap();
    assert!(go(&mut v, jobs, undid).starts_with("There was nothing to put back"));
    assert_eq!(v.at(mid), ore);
    assert!(go(&mut v, find(true), vec![]).starts_with("Changed 1 block."));
}

/// A command about several players answers once: how many it worked for and
/// the first reason it didn't. About one, it answers as it always does.
#[test]
fn a_command_about_many_answers_once() {
    use crate::commands::{Answer, Done, Hands};
    home();
    let (mut chat, mut net, mut toasts, mut scripts) = (crate::chat::Chat::default(), crate::net::Net::default(), crate::ui::Toasts::default(), crate::script::Scripts::default());
    let (mut clock, mut heard, log) = (crate::render::Clock::default(), crate::sound::Heard::default(), crate::cmdlog::CommandLog::default());
    let (mut voxels, mut herd) = (Voxels::empty(1), Herd::default());
    let mut each = |lines: Vec<Vec<Answer>>, refused: &[&str]| {
        let mut hands = Hands { chat: &mut chat, net: &mut net, toasts: &mut toasts, scripts: &mut scripts, clock: &mut clock, heard: &mut heard, log: &log, here: &[], owner: Some(1), quiet: None, unsaid: String::new(), now: 0.0, voxels: &mut voxels, herd: &mut herd, jobs: vec![], undid: vec![], beside: Default::default(), world: None, server: false };
        let done = hands.each(1, lines, refused.iter().map(|w| w.to_string()).collect());
        (done, std::mem::take(&mut toasts.0).into_iter().map(|(t, _)| t).collect::<Vec<_>>())
    };
    let works = || vec![Answer::Fly { who: 2, allowed: Some(true) }];
    // a pardon for nobody says who's banned, and one nobody needs fails
    let says = || vec![Answer::Pardon { who: String::new(), by: 1 }];
    let fails = || vec![Answer::Pardon { who: "Zed".into(), by: 1 }];
    let (done, alone) = each(vec![fails()], &[]);
    assert!(!done.ok && alone.len() == 1 && alone[0].contains("Zed"), "{alone:?}");
    assert_eq!(each(vec![works(), says()], &[]), (Done::all(1), vec!["Done for all 2 players.".to_string()]));
    assert_eq!(each(vec![works(), works()], &["You can't teleport to Cy.", "Nor to Di."]), (Done::all(2), vec!["Done for 2 of 4 players. The first refused: You can't teleport to Cy.".to_string()]));
    // what went wrong as it was done is a reason too
    assert_eq!(each(vec![says(), works(), fails()], &[]), (Done::all(1), vec![format!("Done for 2 of 3 players. The first refused: {}", alone[0])]));
    // and it's only quiet while it's about many
    assert_eq!(each(vec![says()], &[]).1.len(), 1);
}

/// A command is never a line of chat, and has a length and a count of its
/// own: long ones and floods are refused, and chat still has its few lines.
#[test]
fn commands_have_a_length_and_a_rate_of_their_own() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::chat::{Chat, MAX_COMMAND};
    use crate::ui::Toasts;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings::default()).insert_resource(crate::player::Me::default());
    let run = |app: &mut App, lines: Vec<String>| {
        app.world_mut().resource_mut::<Chat>().commands.extend(lines);
        app.world_mut().run_system_once(crate::chat::run).unwrap();
        std::mem::take(&mut app.world_mut().resource_mut::<Toasts>().0).into_iter().map(|(t, _)| t).collect::<Vec<_>>()
    };
    let long = format!("/r {}", "a".repeat(MAX_COMMAND));
    assert_eq!(crate::chat::tidy_command(&long).chars().count(), MAX_COMMAND + 1);
    assert!(run(&mut app, vec![long])[0].contains("too long"));
    // alone, the world is yours: gated commands work
    assert!(run(&mut app, vec!["/time set noon".into()])[0].contains("6000"));
    assert_eq!(app.world().resource::<crate::render::Clock>().time, 0.5);
    let said = run(&mut app, vec!["/time query".into(); 30]);
    assert!(said.iter().any(|t| t.contains("Slow down")), "{said:?}");
    assert!(app.world().resource::<Chat>().lines.is_empty(), "none of it is chat");
    assert!(app.world_mut().resource_mut::<Chat>().slow(1, 0.0).is_ok(), "and chat's own count hasn't moved");
}

#[test]
fn a_server_can_turn_teleporting_and_chat_off() {
    let cfg: crate::hosting::ServerConfig = toml::from_str("teleport = false\nchat = false").unwrap();
    let rules = cfg.rules();
    assert!(!rules.teleport && !rules.chat);
    let all = crate::hosting::ServerConfig::default().rules();
    assert!(all.teleport && all.chat, "both on unless a server says");
}

/// A world's rules (world 0.28) come from a server's settings or the kept
/// world: fire spreads and creatures change the world unless they say, and
/// players hurt each other only if they do. Worlds from before get those.
#[test]
fn a_world_has_rules_for_fire_creatures_and_players_hurting_each_other() {
    use crate::script::WorldRules;
    let d = WorldRules::default();
    assert!(d.fire_spreads && d.mob_griefing && !d.pvp);
    assert_eq!(crate::hosting::ServerConfig::default().world_rules(), d);
    let cfg: crate::hosting::ServerConfig = toml::from_str("pvp = true\nfire_spreads = false").unwrap();
    assert_eq!(cfg.world_rules(), WorldRules { fire_spreads: false, mob_griefing: true, pvp: true, guests_bring: false, keep_inventory: false });
    let example: crate::hosting::ServerConfig = toml::from_str(include_str!("../../../packaging/server.toml")).unwrap();
    assert_eq!(example.world_rules(), d, "the example server.toml says the defaults");
    let k: crate::worlds::Kept = serde_json::from_str(r#"{"name":"World 1","seed":1,"created":0,"played":0}"#).unwrap();
    assert_eq!(k.rules, d, "a world kept before rules");
    let mut r = d;
    r.flip("pvp");
    assert!(r.pvp && r.get("pvp") == Some(true));
    assert_eq!(r.get("griefing"), None);
    for name in WorldRules::NAMES {
        assert!(d.get(name).is_some(), "{name}");
    }
    // creations read them, and only those names, and hear one player hit another
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.set_rules(r);
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(60.5, 41.0, 60.5) }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::new(61.5, 41.0, 60.5) }];
    scripts.start(&creation(r#"
local world = require("@potluck/world@0.28")
print("pvp " .. tostring(world.rule("pvp")) .. " fire " .. tostring(world.rule("fire_spreads")))
print("other " .. tostring((pcall(world.rule, "griefing"))))
world.on("player_hit", function(a, v)
	print("hit " .. a.name .. " " .. v.name)
end)
"#), &mut herd).unwrap();
    scripts.player_hit(7, 8);
    scripts.player_hit(8, 8);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let l = scripts.vms["test"].log.join("\n");
    assert_eq!(scripts.vms["test"].error, None, "{l}");
    assert!(l.contains("pvp true fire true") && l.contains("other false"), "{l}");
    assert_eq!(l.matches("hit ").count(), 1, "nobody hits themselves: {l}");
    assert!(l.contains("hit Ada Bo"), "{l}");
    // in another creation's mini game (its map or waiting room) the world's
    // own fighting stays out: nobody else hears the hit there
    let ring = |owner: &str, pvp: bool| crate::arena::Area { key: format!("{owner}/map"), min: IVec3::new(50, 30, 50), max: IVec3::new(70, 60, 70), rule: crate::arena::Rule::All, players: None, breaks: Default::default(), pvp };
    voxels.arena.put(ring("bedwars", false)).unwrap();
    scripts.player_hit(7, 8);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let l = scripts.vms["test"].log.join("\n");
    assert_eq!(l.matches("hit ").count(), 1, "a hit in a mini game isn't the world's: {l}");
    // its own area is the creation's own to judge
    voxels.arena.remove("bedwars/map");
    voxels.arena.put(ring("test", false)).unwrap();
    scripts.player_hit(8, 7);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let l = scripts.vms["test"].log.join("\n");
    assert!(l.contains("hit Bo Ada"), "{l}");
    // a mini game that wants the world's fighting says pvp = true (arena 0.3)
    voxels.arena.remove("test/map");
    voxels.arena.put(ring("bedwars", true)).unwrap();
    scripts.player_hit(7, 8);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let l = scripts.vms["test"].log.join("\n");
    assert_eq!(l.matches("hit Ada Bo").count(), 2, "a mini game with pvp on lets the world's fighting in: {l}");
}

/// Holding Zoom narrows the view to see far, and letting go brings it back;
/// in a menu it does nothing.
#[test]
fn holding_zoom_narrows_the_view() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::render::{zoomed, Zoom, ZOOM};
    assert_eq!(zoomed(0.0), 1.0);
    assert!((zoomed(1.0) - ZOOM).abs() < 1e-6 && ZOOM < 0.5, "a real zoom");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<Zoom>().init_resource::<crate::input::Controls>().init_resource::<crate::ui::Focus>();
    app.world_mut().resource_mut::<crate::ui::Focus>().screen = crate::ui::Screen::Playing;
    let cam = app.world_mut().spawn((Projection::Perspective(PerspectiveProjection { fov: 1.0, ..default() }), crate::player::MainCamera)).id();
    // a frame: the sky sets the field of view afresh, then zoom narrows it
    let frame = |app: &mut App, held: bool| -> f32 {
        app.world_mut().resource_mut::<crate::input::Controls>().zoom = held;
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(50));
        *app.world_mut().get_mut::<Projection>(cam).unwrap() = Projection::Perspective(PerspectiveProjection { fov: 1.0, ..default() });
        app.world_mut().run_system_once(crate::render::zoom).unwrap();
        match app.world().get::<Projection>(cam).unwrap() {
            Projection::Perspective(p) => p.fov,
            _ => unreachable!(),
        }
    };
    let mut fov = 1.0;
    for _ in 0..20 {
        let now = frame(&mut app, true);
        assert!(now <= fov + 1e-6, "it only narrows while held");
        fov = now;
    }
    assert!((fov - ZOOM).abs() < 0.02, "fully in: {fov}");
    for _ in 0..20 {
        fov = frame(&mut app, false);
    }
    assert!((fov - 1.0).abs() < 1e-3, "back out: {fov}");
    app.world_mut().resource_mut::<crate::ui::Focus>().screen = crate::ui::Screen::Pause;
    assert!((frame(&mut app, true) - 1.0).abs() < 1e-6, "not in a menu");
}

/// Who a player's crosshair is on: another player's box, 0.8 across and
/// 1.9 high from their feet, along the way they look.
#[test]
fn a_player_aims_at_another_by_their_box() {
    use crate::game::ray_player;
    let feet = Vec3::new(0.0, 70.0, -3.0);
    let eye = Vec3::new(0.0, 71.6, 0.0);
    let t = ray_player(feet, eye, Vec3::NEG_Z).expect("straight at them");
    assert!((t - 2.6).abs() < 1e-4, "{t}");
    assert!(ray_player(feet, eye, Vec3::X).is_none(), "looking aside");
    assert!(ray_player(feet, eye, Vec3::Z).is_none(), "looking away");
    assert!(ray_player(feet, eye, (Vec3::NEG_Z + Vec3::Y).normalize()).is_none(), "over their head");
    assert!(ray_player(feet + Vec3::new(0.3, 0.0, 0.0), eye, Vec3::NEG_Z).is_some(), "a little to one side is still them");
    assert!(ray_player(feet + Vec3::new(0.5, 0.0, 0.0), eye, Vec3::NEG_Z).is_none(), "past their shoulder isn't");
}

#[test]
fn the_keyboard_on_the_screen_types_with_a_pad() {
    use crate::keyboard::Keys;
    let mut k = Keys::new("say", "Say something", "", 8);
    // starts on q; right to w, press, then capitals for one letter
    k.step(1, 0);
    assert!(!k.press());
    k.step(0, 3); // down to the wide keys, Capitals
    k.col = 0;
    k.press();
    k.row = 1;
    k.col = 5; // y
    k.press();
    assert_eq!(k.text, "wY");
    k.step(0, -2); // up through the number row's neighbours wraps round
    assert!(k.row < 5);
    // Space, Delete and Done along the bottom
    k.row = 4;
    k.col = 1;
    k.press();
    k.col = 3;
    k.press();
    k.press();
    assert_eq!(k.text, "w");
    for _ in 0..20 {
        k.row = 0;
        k.col = 3;
        k.press();
    }
    assert_eq!(k.text, "w4444444", "no longer than the field takes");
    k.row = 4;
    k.col = 4;
    assert!(k.press(), "Done");
    // wrapping round the edges
    let mut k = Keys::new("x", "", "", 8);
    k.step(-1, 0);
    assert_eq!((k.row, k.col), (1, 9));
}

#[test]
fn a_letter_typed_as_chat_opens_isnt_put_after_the_last_line_sent() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::input::Controls;
    use crate::ui::{Act, Acts, Focus, Screen};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings::default()).insert_resource(crate::player::Me::default()).insert_resource(crate::KnobEdits::default()).init_resource::<crate::waypoints::Travel>();
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    // a line typed and sent, as the last thing chat showed
    app.world_mut().resource_mut::<Focus>().go(Screen::Chat);
    app.world_mut().resource_mut::<Focus>().fields.insert("say".into(), "/undo last".into());
    app.world_mut().run_system_once(crate::chat::fill).unwrap();
    app.world_mut().resource_mut::<Acts>().0 = vec![Act::Say("/undo last".into())];
    app.world_mut().run_system_once(crate::chat::acts).unwrap();
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Playing);
    // T, and the next frame already has a letter
    let mut c = Controls::default();
    c.chat = true;
    app.insert_resource(c);
    app.world_mut().run_system_once(crate::chat::keys).unwrap();
    let mut c = Controls::default();
    c.typed = "/u".into();
    app.insert_resource(c);
    app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
    assert_eq!(app.world().resource::<Focus>().fields.get("say").map(String::as_str), Some("/u"));
}

#[test]
fn a_pad_opens_the_keyboard_on_a_field_and_esc_from_a_menu_goes_back_to_playing() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::input::Controls;
    use crate::ui::{Act, Acts, Focus, Screen};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings::default()).insert_resource(crate::player::Me::default()).insert_resource(crate::KnobEdits::default()).init_resource::<crate::waypoints::Travel>();
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    // chat with a pad: A on the field brings up the keyboard
    app.world_mut().resource_mut::<Focus>().go(Screen::Chat);
    app.world_mut().run_system_once(crate::chat::fill).unwrap();
    let ctl = |f: &dyn Fn(&mut Controls)| {
        let mut c = Controls::default();
        f(&mut c);
        c
    };
    app.insert_resource(ctl(&|c| (c.accept, c.pad) = (true, true)));
    app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
    let keys = app.world().resource::<Focus>().keyboard.clone().expect("the keyboard opens");
    assert_eq!(keys.field, "say");
    // typing and Done says it
    {
        let mut f = app.world_mut().resource_mut::<Focus>();
        let k = f.keyboard.as_mut().unwrap();
        k.text = "hello".into();
    }
    // (what the menu drew is what the keyboard's Done looks along)
    let made = app.world().resource::<Focus>().made.1.clone();
    app.world_mut().resource_mut::<Focus>().items = made;
    app.insert_resource(ctl(&|c| (c.pause, c.pad) = (true, true)));
    app.world_mut().run_system_once(crate::keyboard::input).unwrap();
    assert!(app.world().resource::<Focus>().keyboard.is_none());
    let acts = std::mem::take(&mut app.world_mut().resource_mut::<Acts>().0);
    assert_eq!(acts, [Act::Say("hello".into())]);
    app.world_mut().resource_mut::<Acts>().0 = acts;
    app.world_mut().run_system_once(crate::chat::acts).unwrap();
    assert_eq!(app.world().resource::<crate::chat::Chat>().out.len(), 1);
    assert!(app.world().resource::<Focus>().playing(), "saying it goes back to playing");

    // Esc on the pause menu: back to playing, and it doesn't open again
    app.world_mut().resource_mut::<Focus>().go(Screen::Pause);
    app.insert_resource(ctl(&|c| (c.back, c.pause) = (true, true)));
    app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
    app.world_mut().run_system_once(crate::ui::menu_owns).unwrap();
    assert!(!app.world().resource::<Controls>().pause, "the menu had the key");
    assert!(app.world().resource::<Acts>().0.contains(&Act::Resume));
}

#[test]
fn backspace_in_an_item_search_keeps_the_search_chosen() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::input::Controls;
    use crate::ui::{field_at, menu_items, Focus, Screen, WorldInfo};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings::default()).insert_resource(crate::player::Me::default()).insert_resource(crate::KnobEdits::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let press = |app: &mut App, f: &dyn Fn(&mut Controls)| {
        let mut c = Controls::default();
        f(&mut c);
        app.insert_resource(c);
        app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
    };
    // where the search is in the list as it stands now
    let field = |app: &App| {
        let w = app.world();
        let (_, items) = menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<crate::settings::Settings>(), w.resource::<WorldInfo>());
        field_at(&items, "blocks_search").expect("Blocks has a search")
    };
    app.world_mut().resource_mut::<Focus>().go(Screen::Blocks);
    // typing goes to the search, and the squares narrow
    press(&mut app, &|c| c.typed = "stone".into());
    assert_eq!(app.world().resource::<Focus>().sel, field(&app));
    // each Backspace brings squares back, and the search stays chosen
    for left in (0..5).rev() {
        press(&mut app, &|c| c.backspace = true);
        let f = app.world().resource::<Focus>();
        assert_eq!(f.fields.get("blocks_search").map(|t| t.chars().count()), Some(left));
        let sel = f.sel;
        assert_eq!(sel, field(&app), "the search keeps the focus with {left} letters left");
        // and a frame with nothing pressed leaves it there
        press(&mut app, &|_c: &mut Controls| {});
        assert_eq!(app.world().resource::<Focus>().sel, field(&app));
    }
}

#[test]
fn a_picture_of_a_creation_is_kept_only_with_something_in_it() {
    let (w, h) = (100usize, 50usize);
    let sky: Vec<u8> = (0..w * h).flat_map(|_| [120u8, 160, 210, 255]).collect();
    assert!(!crate::photos::worth_keeping(&sky), "a flat sky isn't worth keeping");
    assert!(!crate::photos::worth_keeping(&[]), "nor is nothing");
    // a creature in the middle of the sky
    let mut shot = sky.clone();
    for y in 10..40 {
        for x in 30..70 {
            shot[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&[60, 90, 40]);
        }
    }
    assert!(crate::photos::worth_keeping(&shot), "a creature against the sky is");
}

#[test]
fn settings_come_in_pages_and_creations_on_shelves_of_cards() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::input::Controls;
    use crate::settings::Settings;
    use crate::ui::{menu_items, pages, Act, Acts, Focus, Kind, Screen, WorldInfo, SETTINGS_PAGES};
    home();
    let lib = Library::load();
    let scripts = Scripts::default();
    let settings = Settings::default();
    let info = WorldInfo { in_world: true, ..Default::default() };
    let mut focus = Focus::default();
    focus.go(Screen::Settings);
    // every setting is on one page or another, and only one
    let mut found = vec![];
    for n in 0..SETTINGS_PAGES.len() {
        focus.settings_page = n;
        let (title, items) = menu_items(&focus, &lib, &scripts, &settings, &info);
        assert_eq!(title, "Settings");
        assert!(items.iter().any(|i| i.kind == Kind::Button(Act::Back)), "{} goes back", SETTINGS_PAGES[n]);
        for i in items {
            match i.kind {
                Kind::Slider { key, .. } | Kind::Toggle { key, .. } | Kind::Field { key, .. } => found.push(key),
                Kind::Choice { act, .. } | Kind::Button(act) => found.push(format!("{act:?}")),
                _ => {}
            }
        }
    }
    for k in ["name", "CycleMode", "mouse", "invert", "fov", "fullscreen", "volume", "subtitles", "Lighting", "server", "market", "bridge", "OpenKeys", "OpenDevices", "OpenParents", "Market"] {
        assert_eq!(found.iter().filter(|f| f.as_str() == k || f.starts_with(&format!("{k}("))).count(), 1, "{k} on one page: {found:?}");
    }

    // shelves: what's in this world only in one
    focus.go(Screen::Library);
    let (shelves, _) = pages(&focus, &info).unwrap();
    assert!(shelves.contains(&"In this world"));
    assert!(!pages(&focus, &WorldInfo::default()).unwrap().0.contains(&"In this world"), "only in a world");
    focus.shelf = shelves.iter().position(|s| *s == "Made by Potluck").unwrap();
    let (_, items) = menu_items(&focus, &lib, &scripts, &settings, &info);
    let cards: Vec<String> = items.iter().filter_map(|i| if let Kind::Card(Act::Inside(id)) = &i.kind { Some(id.clone()) } else { None }).collect();
    assert!(cards.contains(&"mossback".to_string()), "{cards:?}");
    assert!(cards.iter().all(|id| lib.list[id].origin == Origin::Base));

    // LB and RB (or Tab) turn the pages; cards go along rows and down columns
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(crate::player::Me::default()).insert_resource(crate::KnobEdits::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    app.world_mut().resource_mut::<Library>().running.clear();
    let press = |app: &mut App, f: &dyn Fn(&mut Controls)| {
        let mut c = Controls::default();
        f(&mut c);
        app.insert_resource(c);
        app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
    };
    app.world_mut().resource_mut::<Focus>().go(Screen::Settings);
    press(&mut app, &|c| c.page = 1);
    assert_eq!(app.world().resource::<Focus>().settings_page, 1);
    press(&mut app, &|c| c.page = -1);
    press(&mut app, &|c| c.page = -1);
    assert_eq!(app.world().resource::<Focus>().settings_page, SETTINGS_PAGES.len() - 1, "round from the first to the last");
    app.world_mut().resource_mut::<Focus>().go(Screen::Library);
    app.world_mut().resource_mut::<Focus>().cols = 4;
    app.world_mut().resource_mut::<Focus>().shelf = 2;
    press(&mut app, &|c| c.down = true);
    press(&mut app, &|c| c.right = true);
    let f = app.world().resource::<Focus>();
    let (_, items) = menu_items(f, app.world().resource::<Library>(), app.world().resource::<Scripts>(), app.world().resource::<Settings>(), &info);
    let first = items.iter().position(|i| matches!(i.kind, Kind::Card(_))).unwrap();
    assert_eq!(f.sel, first + 5, "a row down and one along");
    let Kind::Card(Act::Inside(id)) = items[f.sel].kind.clone() else { panic!("a card") };
    // right from the end of a row is the buttons beside the cards, and left goes back
    for _ in 0..3 {
        press(&mut app, &|c| c.right = true);
    }
    assert_eq!(items[app.world().resource::<Focus>().sel].kind, Kind::Button(Act::OpenNewGame));
    press(&mut app, &|c| c.down = true);
    assert_eq!(items[app.world().resource::<Focus>().sel].kind, Kind::Button(Act::OpenHelper));
    press(&mut app, &|c| c.left = true);
    assert_eq!(app.world().resource::<Focus>().sel, first + 3, "the end of the first row in view");
    press(&mut app, &|c| c.down = true);
    for _ in 0..2 {
        press(&mut app, &|c| c.left = true);
    }
    // X brings it in; A looks inside
    press(&mut app, &|c| c.interact = true);
    press(&mut app, &|c| c.accept = true);
    assert_eq!(app.world().resource::<Acts>().0, [Act::Run(id.clone()), Act::Inside(id)]);
    // an empty shelf still goes back
    app.world_mut().resource_mut::<Acts>().0.clear();
    app.world_mut().resource_mut::<Focus>().shelf = 1;
    press(&mut app, &|c| c.back = true);
    assert_eq!(app.world().resource::<Acts>().0, [Act::Back]);
}

#[test]
fn the_maps_chats_and_keyboards_systems_ask_for_what_they_can_have_together() {
    // two queries that could reach the same thing mutably stop the game at
    // its start (Bevy's B0001), so each system is put together here
    fn check<M>(s: impl IntoSystem<(), (), M>) {
        let mut world = World::new();
        let mut s = IntoSystem::into_system(s);
        let _ = s.initialize(&mut world);
    }
    check(crate::map::draw_hud);
    check(crate::map::draw_map);
    check(crate::map::map_input);
    check(crate::map::map_acts);
    check(crate::map::refresh);
    check(crate::map::make_room);
    crate::touch::check(|s| { let _ = s.initialize(&mut World::new()); });
    check(crate::map::fill);
    check(crate::map::keys);
    check(crate::map::spawn_hud);
    check(crate::map::spawn_map);
    check(crate::chat::draw_feed);
    check(crate::chat::run);
    check(crate::chat::fill);
    check(crate::chat::acts);
    check(crate::keyboard::draw);
    check(crate::keyboard::input);
    check(crate::waypoints::travel);
    check(crate::waypoints::spawn_fade);
    check(crate::ui::draw_menu);
    check(crate::ui::menu_input);
    check(crate::photos::take);
    check(crate::photos::cover);
    check(crate::render::menu_blur);
    check(crate::ui::update_hud);
    check(crate::ui::next_goal);
    check(crate::ui::update_effects);
    check(crate::ui::spawn_effects);
    check(crate::vitals::spawn);
    check(crate::vitals::update);
    check(crate::holders::draw);
    check(crate::tagpass::draw_walls);
    check(crate::game::interact);
}

#[test]
fn base_creations_pass_their_own_tests() {
    home();
    let lib = Library::load();
    let w = world();
    let mut ran = 0;
    for c in lib.list.values().filter(|c| c.origin == Origin::Base && c.files.contains_key(crate::testing::FILE)) {
        let report = crate::testing::run(c, &w);
        println!("{}", report.text());
        assert!(report.passed(), "{}", report.text());
        ran += 1;
    }
    assert!(ran >= 2, "the balloon and the woolly have tests");
}

#[test]
fn a_creations_tests_say_what_passed_what_failed_and_why() {
    let mut c = creation(BOX);
    c.files.insert(
        "test.luau".into(),
        r##"
local test = require("@potluck/test@0.1")
local world = require("@potluck/world")
test.case("the thing is there", function()
    test.same(#world.creatures(test.kind("Thing")), 1, "things")
end)
test.case("time passes", function()
    local p = test.player("Ada")
    local here = p.position
    test.place(p, here + vector.create(2, 0, 0), "Stone")
    test.wait(2)
    test.same(world.block(here + vector.create(2, 0, 0)), "Stone", "the block put down")
end)
test.case("a world of its own", function()
    local p = test.player("Bo")
    test.check(world.block(p.position + vector.create(2, 0, 0)) ~= "Stone", "the last case's block is gone")
end)
test.case("a wrong sum", function()
    test.same(1 + 1, 3, "the sum")
end)
test.case("a mistake in the test", function()
    test.ride(test.player(), 12345)
end)
test.case("waits forever", function()
    while true do test.wait(60) end
end)
"##
        .into(),
    );
    let report = crate::testing::run(&c, &world());
    let text = report.text();
    println!("{text}");
    assert!(!report.passed());
    let by = |n: &str| report.cases.iter().find(|c| c.name == n).unwrap_or_else(|| panic!("{n} ran"));
    assert!(by("the thing is there").passed && by("time passes").passed && by("a world of its own").passed, "{text}");
    assert!(by("time passes").played >= 2.0);
    let wrong = by("a wrong sum");
    assert!(!wrong.passed && wrong.problem.as_deref().unwrap().contains("the sum: got 2, wanted 3"), "{text}");
    assert!(wrong.problem.as_deref().unwrap().contains("test.luau:"), "it says the line: {text}");
    assert!(by("a mistake in the test").problem.as_deref().unwrap().contains("test.ride needs one of the creation's creatures"), "{text}");
    assert!(by("waits forever").problem.as_deref().unwrap().contains("s of play"), "{text}");
    assert!(text.contains("3 of 6 cases passed"), "{text}");
    // outside test runs the module only says where it works
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let mut c = creation(&format!("{BOX}\nlocal test = require(\"@potluck/test\")\ntest.case(\"x\", function() end)\nlocal ok, e = pcall(test.wait, 1)\nprint(e)\n"));
    c.files.remove("test.luau");
    scripts.start(&c, &mut herd).unwrap();
    assert!(scripts.vms["test"].log.iter().any(|l| l.contains("works only in a case")), "{:?}", scripts.vms["test"].log);
    let none = crate::testing::run(&creation(BOX), &world());
    assert!(!none.passed() && none.text().contains("has no test.luau"));
}

/// world 0.10: behaviours, with no code: a creature follows food in a
/// player's hand and whoever used it, runs from a hit, chatters with a
/// sound, and its own handlers still have the last word; mistakes in them
/// say what's wrong.
#[test]
fn behaviours_make_a_creature_with_no_code() {
    use crate::blocks::{by_name, GLASS, STONE};
    let mut voxels = world();
    let (mid, _) = pad(&mut voxels);
    let code = |extra: &str| {
        format!(
            r##"local world = require("@potluck/world@0.10")
local Hen = world.creature {{
	name = "Hen", count = 1, home = {{ {}, {}, {} }}, speed = 2,
	behaviors = {{ follow_food = {{ "Wheat", "Carrots" }}, follow_when_used = 5, flee_when_hit = true, hop_when_hit = true, chatter = {{ "Cluck." }}, sound = "chirp" }},
	body = {{ {{ "body", size = {{ 0.5, 0.5, 0.6 }}, at = {{ 0, 0.3, 0 }}, color = "#f4f1e8" }} }},
}}
{extra}
"##,
            mid.x, mid.y, mid.z
        )
    };
    let hen = |scripts: &Scripts, herd: &Herd| herd.bodies.values().find(|b| b.creation == "test").cloned().unwrap_or_else(|| panic!("{:?}", scripts.vms["test"].log));
    let flat = |a: Vec3, b: Vec3| Vec2::new(a.x - b.x, a.z - b.z).length();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&creation(&code("")), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let start = hen(&scripts, &herd).pos;
    // someone with wheat in hand, eight blocks off: it comes, and stops short
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: start + Vec3::new(8.0, 0.0, 0.0) };
    scripts.players = vec![ada.clone()];
    scripts.set_held(7, by_name("Wheat").unwrap().into());
    run(&mut scripts, &mut voxels, &mut herd, 6.0);
    let d = flat(hen(&scripts, &herd).pos, ada.pos);
    assert!((1.0..3.2).contains(&d), "came for the wheat: {d}");
    // stone in hand, and it loses interest
    scripts.set_held(7, by_name("Stone").unwrap().into());
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert!(hen(&scripts, &herd).goal.is_none_or(|g| flat(g, ada.pos) > 0.5), "stops going after them");
    // used: it follows for its five seconds, then doesn't
    let id = hen(&scripts, &herd).id;
    scripts.event(&mut voxels, &mut herd, id, "used", &ada);
    assert_eq!(hen(&scripts, &herd).says.map(|s| s.0), Some("Cluck.".to_string()), "says one of its lines");
    assert!(scripts.sound_changes().iter().any(|(_, p)| p.name == "chirp"), "with its sound");
    scripts.players[0].pos = hen(&scripts, &herd).pos + Vec3::new(-5.0, 0.0, 2.0);
    run(&mut scripts, &mut voxels, &mut herd, 4.0);
    assert!(flat(hen(&scripts, &herd).pos, scripts.players[0].pos) < 3.2, "followed whoever used it");
    // hit: it hops and runs, faster than it walks, and follows no more
    let ada = scripts.players[0].clone();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let before = flat(hen(&scripts, &herd).pos, ada.pos);
    scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    assert!(hen(&scripts, &herd).vel.y > 3.0 && hen(&scripts, &herd).speed > 3.0, "hops and hurries");
    run(&mut scripts, &mut voxels, &mut herd, 3.0);
    assert!(flat(hen(&scripts, &herd).pos, ada.pos) > before + 4.0, "ran off");
    run(&mut scripts, &mut voxels, &mut herd, 3.0);
    assert_eq!(hen(&scripts, &herd).speed, 2.0, "back to its own pace");
    // its own handler has the last word
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&creation(&code("function Hen:hit(player) self:stop() self:say(\"Hmph.\") end")), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    let id = hen(&scripts, &herd).id;
    scripts.event(&mut voxels, &mut herd, id, "hit", &ada);
    let h = hen(&scripts, &herd);
    assert!(h.goal.is_none() && h.says.map(|s| s.0) == Some("Hmph.".into()), "the code's say and stop win");
    // mistakes say what's wrong
    for (bad, says) in [("flee = true", "there's no behavior called \"flee\""), ("follow_food = \"Cake\"", "nothing called \"Cake\""), ("sound = \"moo\"", "no sound called \"moo\""), ("flee_when_hit = \"far\"", "flee_when_hit takes true, or a number")] {
        let src = format!("local world = require(\"@potluck/world\")\nworld.creature {{ name = \"Hen\", behaviors = {{ {bad} }} }}\n");
        let err = Scripts::default().start(&creation(&src), &mut Herd::default()).err().unwrap_or_default();
        assert!(err.contains(says), "{bad}: {err}");
    }
}

/// A creation's own blocks: `[blocks.chalk]`, its picture in letters.
const MADE_TOML: &str = r##"
name = "Masonry"
by = "Tests"
kind = "mod"
main = "main.luau"

[blocks.chalk]
kind = "hard"
hardness = 2
colors = { w = "#f0ece4", g = "#c8c2b8" }
picture = """
wwwwwwww
wgwwwwgw
wwwwwwww
wwwgwwww
wwwwwwww
wgwwwwww
wwwwwgww
wwwwwwww
"""

[blocks.paper_lantern]
name = "Test lantern"
light = true
glow = "y"
boxes = [[4, 0, 4, 12, 10, 12]]
colors = { r = "#b83a2c", y = "#ffd27a" }
side = ["rrrrrrrr", "ryyyyyyr", "ryyyyyyr", "ryyyyyyr", "ryyyyyyr", "ryyyyyyr", "ryyyyyyr", "rrrrrrrr"]
top = ["rrrrrrrr", "r......r", "r......r", "r......r", "r......r", "r......r", "r......r", "rrrrrrrr"]
bottom = ["rrrrrrrr", "rrrrrrrr", "rrrrrrrr", "rrrrrrrr", "rrrrrrrr", "rrrrrrrr", "rrrrrrrr", "rrrrrrrr"]
"##;

#[test]
fn creations_make_blocks_of_their_own() {
    use crate::{blocks, made};
    let spec = |t: &str| -> serde_json::Value { serde_json::to_value(toml::from_str::<toml::Value>(t).unwrap()).unwrap() };
    let row = "aaaaaaaa";
    let eight = format!("picture = [{}]", vec![format!("\"{row}\""); 8].join(", "));
    // what's wrong is said plainly
    for (bad, says) in [
        (format!("colors = {{ a = \"#fff\" }}\n{}", eight.replace("aaaaaaaa\"]", "aaaaaaa\"]")), "row 8 has 7 pixels"),
        (format!("colors = {{ a = \"#fff\" }}\npicture = [\"aaa\"]"), "8, 16, 32 or 64"),
        (format!("colors = {{ b = \"#fff\" }}\n{eight}"), "colors doesn't give"),
        (format!("colors = {{ a = \"white\" }}\n{eight}"), "a color like"),
        (format!("colors = {{ a = \"#fff\" }}\n{}", eight.replacen("aaaaaaaa", "aaaa.aaa", 1)), "see-through"),
        (format!("name = \"Stone\"\ncolors = {{ a = \"#fff\" }}\n{eight}"), "has a block called Stone"),
        (format!("shape = \"round\"\ncolors = {{ a = \"#fff\" }}\n{eight}"), "shape is"),
        (format!("boxes = [[0, 0, 0, 16, 17, 16]]\ncolors = {{ a = \"#fff\" }}\n{eight}"), "box 1"),
        (format!("hardness = -1\ncolors = {{ a = \"#fff\" }}\n{eight}"), "hardness"),
        (format!("kind = \"metal\"\ncolors = {{ a = \"#fff\" }}\n{eight}"), "kind is one of"),
        (format!("colour = \"#fff\"\n{eight}"), "there's no colour for a block"), // spelling-ok: the key is misspelled on purpose
        ("colors = { a = \"#fff\" }".to_string(), "needs a picture"),
    ] {
        let e = made::read("thing", &spec(&bad)).err().unwrap_or_else(|| panic!("{bad} should be refused"));
        assert!(e.contains(says), "{bad}: {e}");
    }
    assert!(made::read("Thing", &spec(&format!("colors = {{ a = \"#fff\" }}\n{eight}"))).is_err(), "names in potluck.toml are lowercase");
    let def = made::read("tall_marble", &spec(&format!("colors = {{ a = \"#fff\" }}\n{eight}"))).unwrap();
    assert_eq!(def.name, "Tall marble");
    assert_eq!((def.shape, def.hardness, def.same), (blocks::Shape::Solid, 1.0, [0, 0, 0]), "one picture for every side");
    assert_eq!(def.faces[0].rgba[0], [255, 255, 255, 255]);

    // a creation's blocks get ids from 128 up, and keep them
    let mut c = creation("local world = require(\"@potluck/world@0.12\")\nprint(world.kind(\"Chalk\"))\nworld.after(0, function()\n  world.set_block({ 3, 90, 3 }, \"Chalk\")\n  print(world.block({ 3, 90, 3 }))\nend)");
    c.id = "test-masonry".into();
    c.manifest = toml::from_str(MADE_TOML).unwrap();
    let ids = made::register(&c.id, &c.manifest.blocks).unwrap();
    assert!(ids.iter().all(|&id| id >= blocks::FIRST_MADE), "{ids:?}");
    assert_eq!(made::register(&c.id, &c.manifest.blocks).unwrap(), ids, "the same ids the second time");
    let (chalk, lantern) = (ids[0], ids[1]);
    assert_eq!(blocks::by_name("chalk"), Some(chalk));
    assert_eq!(blocks::by_name("Test Lantern"), Some(lantern));
    let b = blocks::block(lantern);
    assert_eq!((b.shape, b.solid, b.light, b.model.len()), (blocks::Shape::Model, true, true, 1));
    assert_eq!(b.faces, ["test-masonry/paper_lantern/top", "test-masonry/paper_lantern/side", "test-masonry/paper_lantern/bottom"]);
    assert_eq!(blocks::block(chalk).faces, ["test-masonry/chalk/top"; 3], "one tile for one picture");
    assert!(blocks::is_solid(chalk) && blocks::is_opaque(chalk) && !blocks::is_opaque(lantern));
    assert_eq!(crate::sound::material(chalk), crate::sound::Material::Hard, "kind says how it sounds");
    let glow = made::read("paper_lantern", &c.manifest.blocks["paper_lantern"]).unwrap();
    assert!(glow.faces[1].glow[9] && !glow.faces[1].glow[0], "the letters in glow glow");
    assert_eq!(glow.faces[0].rgba[9][3], 0, "and . is see-through");
    assert_eq!(made::color(chalk).map(|c| c[0] > 200), Some(true), "the map's color from the top");
    assert!(made::register("too-many", &(0..65).map(|i| (format!("b{i}"), spec(&format!("colors = {{ a = \"#fff\" }}\n{eight}")))).collect()).is_err());

    // its code uses them by name, as soon as it starts
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&c, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.1);
    let vm = &scripts.vms["test-masonry"];
    assert_eq!(vm.error, None);
    assert!(vm.log.iter().any(|l| l == "hard") && vm.log.iter().any(|l| l == "Chalk"), "{:?}", vm.log);
    assert_eq!(voxels.at(IVec3::new(3, 90, 3)), chalk);

    // a changed picture keeps the id
    let mut changed = c.manifest.blocks.clone();
    changed.get_mut("chalk").unwrap()["colors"]["w"] = "#ffffff".into();
    let before = made::generation();
    assert_eq!(made::register(&c.id, &changed).unwrap(), ids);
    assert!(made::generation() > before, "and the game draws it again");

    // the world saves its made blocks with it, and takes them back
    voxels.set(IVec3::new(4, 90, 3), lantern);
    let saved = made::world_bytes(&voxels);
    assert!(saved.starts_with(b"POTLUCKW6"));
    let back = made::read_world(&saved).unwrap();
    assert_eq!((back.at(IVec3::new(3, 90, 3)), back.at(IVec3::new(4, 90, 3))), (chalk, lantern));
    assert!(back.lanterns.contains(&IVec3::new(4, 90, 3)), "a made light is a light");
    // worlds saved when creations' blocks began at 1024, where the woods'
    // doors are now, keep their blocks, and the game's own stay put
    let w4 = |id: blocks::BlockId| if id >= blocks::FIRST_MADE { blocks::FIRST_MADE_W4 + (id - blocks::FIRST_MADE) } else { id };
    let bed = blocks::by_name("Red bed").unwrap();
    let mut was = world();
    was.set(IVec3::new(3, 90, 3), w4(chalk));
    was.set(IVec3::new(4, 90, 3), w4(lantern));
    was.set(IVec3::new(5, 90, 3), bed);
    let mut table = made::table();
    for e in &mut table {
        e.id = w4(e.id);
    }
    let table = serde_json::to_vec(&table).unwrap();
    let mut four = b"POTLUCKW4".to_vec();
    four.extend_from_slice(&saved[9..13]);
    four.extend_from_slice(&(table.len() as u32).to_le_bytes());
    four.extend_from_slice(&table);
    four.extend_from_slice(&was.encode());
    let back = made::read_world(&four).expect("a world saved the old way");
    assert_eq!((back.at(IVec3::new(3, 90, 3)), back.at(IVec3::new(4, 90, 3)), back.at(IVec3::new(5, 90, 3))), (chalk, lantern, bed));
    // and when they began at 1280, with the game's last blocks past them
    let w5 = |id: blocks::BlockId| if id >= blocks::FIRST_MADE { blocks::FIRST_MADE_W5 + (id - blocks::FIRST_MADE) } else { id };
    let fence = blocks::fence_id(2);
    let mut was = world();
    was.set(IVec3::new(3, 90, 3), w5(chalk));
    was.set(IVec3::new(4, 90, 3), w5(lantern));
    was.set(IVec3::new(5, 90, 3), fence);
    let mut table = made::table();
    for e in &mut table {
        e.id = w5(e.id);
    }
    let table = serde_json::to_vec(&table).unwrap();
    let mut five = b"POTLUCKW5".to_vec();
    five.extend_from_slice(&saved[9..13]);
    five.extend_from_slice(&(table.len() as u32).to_le_bytes());
    five.extend_from_slice(&table);
    five.extend_from_slice(&was.encode());
    let back = made::read_world(&five).expect("a world saved the old way");
    assert_eq!((back.at(IVec3::new(3, 90, 3)), back.at(IVec3::new(4, 90, 3)), back.at(IVec3::new(5, 90, 3))), (chalk, lantern, fence));
    let mut old = b"POTLUCKW1".to_vec();
    old.extend_from_slice(&voxels.seed.to_le_bytes());
    old.extend_from_slice(&world().encode_island());
    assert!(made::read_world(&old).is_some(), "worlds saved before still load");
    // and those saved before the world went on past the island, with the
    // made blocks in them
    // (when ids were bytes and made ones started at 128)
    let mut island = b"POTLUCKW2".to_vec();
    island.extend_from_slice(&saved[9..13]);
    let n = u32::from_le_bytes(saved[13..17].try_into().unwrap()) as usize;
    let mut table: Vec<made::Entry> = serde_json::from_slice(&saved[17..17 + n]).unwrap();
    for e in &mut table {
        e.id = 128u16.wrapping_add(e.id - blocks::FIRST_MADE);
    }
    let table = serde_json::to_vec(&table).unwrap();
    island.extend_from_slice(&(table.len() as u32).to_le_bytes());
    island.extend_from_slice(&table);
    island.extend_from_slice(&voxels.encode_island());
    let back = made::read_world(&island).expect("an island world");
    // (old worlds' ids were bytes, so this only holds while every made block is in the first 128)
    if chalk - blocks::FIRST_MADE < 120 && lantern - blocks::FIRST_MADE < 120 {
        assert_eq!((back.at(IVec3::new(3, 90, 3)), back.at(IVec3::new(4, 90, 3))), (chalk, lantern));
    }
    assert!(made::read_world(&saved[..40]).is_none(), "a damaged world is refused");

    // a saved block whose id something else has here moves
    let mut moved = made::table().into_iter().find(|e| e.id == chalk).unwrap();
    moved.creation = "test-elsewhere".into();
    let to = made::restore(&[moved.clone()]).expect("a new id");
    let new = to[chalk as usize];
    assert!(new != chalk && new >= blocks::FIRST_MADE);
    assert_eq!(made::table().iter().find(|e| e.creation == "test-elsewhere").map(|e| e.id), Some(new));
    let mut v = world();
    v.set(IVec3::new(5, 90, 5), chalk);
    v.renumber(&to);
    assert_eq!(v.at(IVec3::new(5, 90, 5)), new);

    // a guest takes the host's ids as they are
    let mut guest = made::table().into_iter().find(|e| e.creation == "test-elsewhere").unwrap();
    guest.id = blocks::FIRST_MADE + 400;
    made::adopt(&[guest]);
    assert!(blocks::made(new).is_none(), "the old place is free again");
    assert_eq!(blocks::block(blocks::FIRST_MADE + 400).name, "Chalk");
    assert_eq!(blocks::block(blocks::FIRST_MADE + 401).name, "Unknown block", "an id nobody gave a block shows that it's missing");
}

#[test]
fn made_blocks_are_drawn_into_the_atlas() {
    let mut images = Assets::<Image>::default();
    let mut atlas = crate::textures::build(&mut images);
    let red = vec![[200u8, 40, 40, 255]; 16 * 16];
    let slot = atlas.put(&mut images, "test/red/top", &red, 16, &vec![false; 256]).expect("room in the atlas");
    assert_eq!(atlas.tile("test/red/top"), slot);
    assert!(atlas.icons.contains_key("test/red/top"), "an icon for the hotbar");
    // every mip level of all four maps, each a whole cell inside its image
    let full = images.get(&atlas.icons["test/red/top"]).unwrap().width() as usize;
    let levels = full.trailing_zeros() as usize - 2;
    assert_eq!(atlas.writes.len(), 4 * levels);
    for w in &atlas.writes {
        let tile = full >> w.level;
        assert_eq!(w.size as usize, tile + 2 * (tile / 8));
        assert_eq!(w.data.len(), (w.size * w.size * 4) as usize);
        assert!((w.x + w.size) as usize <= w.size as usize * crate::textures::GRID && (w.y + w.size) as usize <= w.size as usize * crate::textures::GRID);
    }
    let colour = atlas.writes.iter().find(|w| w.image == atlas.color.id() && w.level == 0).unwrap();
    assert_eq!(&colour.data[..4], &[200, 40, 40, 255]);
    // drawing it again reuses its tile; glowing ones go at the far end
    atlas.writes.clear();
    assert_eq!(atlas.put(&mut images, "test/red/top", &red, 16, &vec![false; 256]), Some(slot));
    let lit = atlas.put(&mut images, "test/lit/top", &red, 16, &vec![true; 256]).unwrap();
    assert!(lit > slot + crate::textures::GRID as u16, "{lit} {slot}");
    let glow = atlas.writes.iter().rev().find(|w| w.image == atlas.glow.id() && w.level == 0).unwrap();
    assert_eq!(&glow.data[..3], &[200, 40, 40]);
    // and it fills up, refusing what doesn't fit
    let mut n = 0;
    while atlas.put(&mut images, Box::leak(format!("test/fill{n}").into_boxed_str()), &red, 16, &vec![false; 256]).is_some() {
        n += 1;
        assert!(n < crate::textures::GRID * crate::textures::GRID);
    }
    assert!(n > 300, "room for plenty of made blocks: {n}");
}

/// world 0.15: a made block that turns is four blocks, one for each way it
/// can face, carried and named as the one facing north; boxes can reach
/// toward their creation's other blocks.
#[test]
fn made_blocks_turn_and_join() {
    use crate::blocks::{self, When};
    use crate::made;
    let spec = |t: &str| -> serde_json::Value { serde_json::to_value(toml::from_str::<toml::Value>(t).unwrap()).unwrap() };
    // a slab with a knob at the front (north), and an arrow on top
    let mut rows = vec!["aaaaaaaa".to_string(); 8];
    rows[0] = "aaaabaaa".into();
    let top = format!("[{}]", rows.iter().map(|r| format!("\"{r}\"")).collect::<Vec<_>>().join(", "));
    let side = format!("[{}]", vec!["\"cccccccc\""; 8].join(", "));
    let gadget = format!("turns = true\nboxes = [[0, 0, 0, 16, 2, 16], [7, 2, 2, 9, 7, 4]]\ncolors = {{ a = \"#888\", b = \"#f00\", c = \"#444\" }}\ntop = {top}\nside = {side}\nbottom = {side}\n");
    let plug = format!("boxes = [[6, 0, 6, 10, 1, 10], {{ box = [10, 0, 7, 16, 1, 9], joins = \"east\" }}]\ncolors = {{ c = \"#444\" }}\npicture = {side}\n");
    // what's wrong is said plainly
    for (bad, says) in [
        (gadget.replace("turns = true", "turns = 1"), "turns is true or false"),
        (plug.replace("\"east\"", "\"sideways\""), "joins is one of"),
        (plug.replace("joins =", "reaches ="), "has no reaches"),
        (plug.replace("box = [10", "box = [16"), "box 2"),
    ] {
        let e = made::read("gadget", &spec(&bad)).err().unwrap_or_else(|| panic!("{bad} should be refused"));
        assert!(e.contains(says), "{bad}: {e}");
    }
    assert!(made::read("plug>1", &spec(&plug)).is_err(), "a block that doesn't turn has no other ways");
    let def = made::read("gadget", &spec(&gadget)).unwrap();
    assert!(def.turns && def.quarter == 0);
    let east = made::read("gadget>1", &spec(&gadget)).unwrap();
    assert_eq!(east.quarter, 1);
    assert_eq!((east.boxes[1].0, east.boxes[1].1), ([12, 2, 7], [14, 7, 9]), "the knob goes round to the east");
    assert_eq!((east.boxes[0].0, east.boxes[0].1), ([0, 0, 0], [16, 2, 16]), "the slab stays");
    assert_eq!(east.faces[0].rgba[4 * 8 + 7], [255, 0, 0, 255], "the arrow's tip at the east edge");
    assert_eq!(def.faces[0].rgba[4], [255, 0, 0, 255], "facing north it's on the top row");
    assert_eq!(east.faces[1], def.faces[1], "the sides don't change");
    let west = made::read("gadget>3", &spec(&gadget)).unwrap();
    assert_eq!((west.boxes[1].0, west.boxes[1].1), ([2, 2, 7], [4, 7, 9]));

    // a world gives it four ids, and names and carries the one facing north
    let mut blocks_of = BTreeMap::new();
    blocks_of.insert("gadget".to_string(), spec(&gadget));
    blocks_of.insert("plug".to_string(), spec(&plug));
    let ids = made::register("turn-test", &blocks_of).unwrap();
    assert_eq!(ids.len(), 2, "one id for each block it makes");
    let (north, plug_id) = (ids[0], ids[1]);
    assert_eq!(made::table().iter().filter(|e| e.creation == "turn-test").count(), 5, "and three more for the ways a gadget faces");
    assert_eq!(blocks::by_name("gadget"), Some(north));
    let turned: Vec<_> = (0..4).map(|q| blocks::turned(north, q)).collect();
    assert_eq!(turned[0], north);
    assert_eq!(turned.iter().collect::<std::collections::BTreeSet<_>>().len(), 4, "{turned:?}");
    for (q, &id) in turned.iter().enumerate() {
        assert_eq!((blocks::base(id), blocks::facing(id)), (north, Some(q as u8)));
        assert_eq!(blocks::block(id).name, "Gadget");
        assert_eq!(blocks::turned(id, 2), turned[2], "from any way round");
    }
    assert_eq!((blocks::facing(plug_id), blocks::turned(plug_id, 1), blocks::base(plug_id)), (None, plug_id, plug_id), "a plug doesn't turn");
    let (b0, b1) = (blocks::block(north), blocks::block(turned[1]));
    assert_ne!(b0.faces[0], b1.faces[0], "a top of its own");
    assert_eq!(b0.faces[1..], b1.faces[1..], "the same sides and bottom");
    assert_eq!((b1.model[1].from, b1.model[1].to), ([12, 2, 7], [14, 7, 9]));
    let rules = crate::items::Rules::default();
    assert_eq!(rules.gives(turned[3], 0.5), Some((crate::items::of_block(north), 1)), "it breaks into the one facing north");

    // a plug's arm reaches only toward its creation's own blocks
    let arm = blocks::block(plug_id).model[1].when;
    assert!(arm == When::Kin(0));
    assert!(arm.holds(plug_id, |d| if d == 0 { turned[2] } else { blocks::AIR }), "a gadget to the east");
    assert!(arm.holds(plug_id, |d| if d == 0 { plug_id } else { blocks::AIR }), "another plug");
    assert!(!arm.holds(plug_id, |d| if d == 0 { blocks::STONE } else { blocks::AIR }), "not stone");
    assert!(!arm.holds(plug_id, |_| blocks::AIR));
    assert_eq!(When::Kin(5).turned(1), When::Kin(0), "north goes to east");
    assert_eq!(When::Same(2).turned(3), When::Same(2), "up stays up");

    // a player looking one way puts it down facing that way
    assert_eq!([(0.0, -1.0), (1.0, 0.1), (0.2, 1.0), (-1.0, 0.0)].map(|(x, z)| blocks::quarter_looking(x, z)), [0, 1, 2, 3]);
    assert_eq!((0..4).map(|q| blocks::turn_side(5, q)).collect::<Vec<_>>(), [5, 0, 4, 1], "north, east, south, west");

    // a guest's world takes the host's ids, turned ones and all
    let entries: Vec<_> = made::table().into_iter().filter(|e| e.creation == "turn-test").collect();
    made::adopt(&entries);
    assert_eq!(blocks::turned(north, 1), turned[1]);
    assert_eq!(blocks::base(turned[1]), north);
}

/// world 0.14: a made block's frames, read and checked like its picture,
/// and drawn once each so the game only sends the frame it shows.
#[test]
fn made_blocks_can_move() {
    use crate::made;
    let spec = |t: &str| -> serde_json::Value { serde_json::to_value(toml::from_str::<toml::Value>(t).unwrap()).unwrap() };
    let pic = |c: char| format!("[{}]", vec![format!("\"{}\"", c.to_string().repeat(8)); 8].join(", "));
    let base = format!("colors = {{ a = \"#c83c28\", b = \"#ffd27a\" }}\nglow = \"b\"\nlight = true\npicture = {}\n", pic('a'));
    // what's wrong is said plainly
    for (bad, says) in [
        (format!("{base}speed = 2\n"), "speed is for a block with frames"),
        (format!("{base}frames = []\n"), "frames is a list of 1 to 7"),
        (format!("{base}frames = \"fast\"\n"), "frames is a list"),
        (format!("{base}[[frames]]\ncolour = \"#fff\"\n"), "there's no colour for a frame"), // spelling-ok: the key is misspelled on purpose
        (format!("{base}[[frames]]\npicture = [\"ccc\"]\n"), "frames[1].picture"),
        (format!("{base}speed = 9\n[[frames]]\npicture = {}\n", pic('b')), "speed is how many pictures a second"),
        (format!("{base}{}", (0..8).map(|_| format!("[[frames]]\npicture = {}\n", pic('b'))).collect::<String>()), "1 to 7"),
    ] {
        let e = made::read("flicker", &spec(&bad)).err().unwrap_or_else(|| panic!("{bad} should be refused"));
        assert!(e.contains(says), "{bad}: {e}");
    }
    // a frame that gives only a side keeps the block's own top and bottom
    let def = made::read("flicker", &spec(&format!("{base}speed = 2\n[[frames]]\nside = {}\n[[frames]]\npicture = {}\n", pic('b'), pic('a')))).unwrap();
    assert_eq!((def.frames.len(), def.speed), (2, 2.0));
    assert!(def.moves(1) && !def.moves(0) && !def.moves(2), "only the side changes");
    assert_eq!(def.same, [0, 1, 0], "the side has a tile of its own, the top and bottom share one");
    assert!(def.frames[0][1].glow[0] && !def.faces[1].glow[0], "frames glow by the block's letters");
    let still = made::read("flicker", &spec(&base)).unwrap();
    assert!(still.frames.is_empty() && !(0..3).any(|f| still.moves(f)));

    // frames go round at the block's speed, and stay on the first with Reduce flashing
    assert_eq!((0..8).map(|i| made::frame_at(i as f64 * 0.25, 4.0, 3, false)).collect::<Vec<_>>(), [0, 1, 2, 0, 1, 2, 0, 1]);
    assert_eq!(made::frame_at(1.6, 0.5, 4, false), 0);
    assert_eq!(made::frame_at(2.0, 0.5, 4, false), 1);
    assert!((0..40).all(|i| made::frame_at(i as f64 * 0.1, 8.0, 4, true) == 0), "still with Reduce flashing on");
    assert_eq!(made::frame_at(5.0, 4.0, 1, false), 0);

    // each frame's writes are worked out once, all into the same tile
    let mut images = Assets::<Image>::default();
    let mut atlas = crate::textures::build(&mut images);
    let (red, gold) = (vec![[200u8, 60, 40, 255]; 64], vec![[255u8, 210, 120, 255]; 64]);
    let (dark, lit) = (vec![false; 64], vec![true; 64]);
    let frames = atlas.put_moving(&mut images, "test/flicker/side", &[(&red[..], &dark[..], 8), (&gold[..], &lit[..], 8)]).expect("room in the atlas");
    let slot = atlas.tile("test/flicker/side");
    let plain = atlas.put(&mut images, "test/plain/top", &red, 8, &dark).unwrap();
    assert!(slot > plain + crate::textures::GRID as u16, "kept with the glowing tiles, since a frame glows: {slot} {plain}");
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].len(), frames[1].len(), "every frame writes the same cells");
    let first = |f: &Vec<crate::textures::TileWrite>, image| f.iter().find(|w| w.image == image && w.level == 0).unwrap().clone();
    assert_eq!(&first(&frames[0], atlas.color.id()).data[..3], &[200, 60, 40]);
    assert_eq!(&first(&frames[1], atlas.color.id()).data[..3], &[255, 210, 120]);
    assert_eq!(&first(&frames[0], atlas.glow.id()).data[..3], &[0, 0, 0], "the first frame doesn't glow");
    assert_eq!(&first(&frames[1], atlas.glow.id()).data[..3], &[255, 210, 120], "the second does");
    let (a, b) = (first(&frames[0], atlas.color.id()), first(&frames[1], atlas.color.id()));
    assert_eq!((a.x, a.y, a.size), (b.x, b.y, b.size));
    assert_eq!(atlas.put_moving(&mut images, "test/flicker/side", &[(&gold[..], &lit[..], 8), (&red[..], &dark[..], 8)]).map(|_| atlas.tile("test/flicker/side")), Some(slot), "drawing it again reuses its tile");
}

#[test]
fn creative_has_every_block_to_choose_from() {
    use crate::blocks::{self, BlockId};
    use crate::input::Controls;
    use crate::settings::Settings;
    use crate::ui::{block_shelf, menu_items, pages, Act, Acts, Focus, Kind, Screen, WorldInfo, BLOCK_PAGES};
    use bevy::ecs::system::RunSystemOnce;
    // every block of the game's own on one page, and never air, bedrock or a tool
    let mut seen: Vec<BlockId> = BLOCK_PAGES[..4].iter().flat_map(|p| block_shelf(p)).collect();
    let n = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), n, "each on one page");
    for id in 1..blocks::BLOCKS.len() as BlockId {
        let b = blocks::block(id);
        let shown = seen.contains(&id);
        assert_eq!(shown, b.shape != blocks::Shape::Air && id != blocks::BEDROCK, "{}", b.name);
    }
    for (page, id) in [("Building", blocks::GLASS), ("Building", blocks::PLANKS), ("Nature", blocks::GRASS), ("Nature", blocks::FLOWER_RED), ("Nature", blocks::WATER), ("Things", blocks::LANTERN), ("Things", blocks::TABLE)] {
        assert!(block_shelf(page).contains(&id), "{} on {page}", blocks::block(id).name);
    }
    // a creation's blocks have a page of their own
    let tile = serde_json::json!({ "name": "Picker test tile", "colors": { "a": "#c86432" }, "picture": vec!["aaaaaaaa"; 8] });
    let made = crate::made::register("picker-test", &BTreeMap::from([("tile".to_string(), tile)])).unwrap();
    assert!(block_shelf("From creations").contains(&made[0]));
    // and what Brewing makes has the Brews page, not From creations
    let brewing = Library::load().list.remove("brewing").expect("the base game has brewing");
    let vials = crate::made::items::register(&brewing.id, &brewing.manifest.items).unwrap();
    assert!(vials.len() >= 25, "{} items", vials.len());
    let (brews, other) = (crate::ui::thing_shelf("Food"), crate::ui::thing_shelf("From creations"));
    assert!(vials.iter().all(|t| brews.contains(t) && !other.contains(t)), "every item of Brewing's is on the Brews page alone");
    assert!(brews.iter().any(|&t| crate::items::name(t) == "Cat's-eye tonic"));

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(crate::player::Me::default()).insert_resource(crate::KnobEdits::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let act = |app: &mut App, a: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(a);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let press = |app: &mut App, f: &dyn Fn(&mut Controls)| {
        let mut c = Controls::default();
        f(&mut c);
        app.insert_resource(c);
        app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
    };
    // it opens on the block in your hand, on its page
    app.world_mut().resource_mut::<crate::player::Me>().slot = 4;
    let hand = |app: &App, i: usize| crate::items::block(app.world().resource::<crate::player::Me>().pockets.0[i].thing).unwrap();
    let held = hand(&app, 4);
    act(&mut app, Act::OpenBlocks);
    let f = app.world().resource::<Focus>();
    assert_eq!(f.screen, Screen::Blocks);
    let info = app.world().resource::<WorldInfo>();
    let (page, _) = pages(f, info).map(|(list, n)| (list[n], n)).unwrap();
    assert!(block_shelf(page).contains(&held), "{page}");
    let (title, items) = menu_items(f, app.world().resource::<Library>(), app.world().resource::<Scripts>(), app.world().resource::<Settings>(), info);
    assert_eq!(title, "Blocks");
    assert_eq!(items[f.sel].kind, Kind::Tile(crate::items::of_block(held)));
    // along the row and A: the next one goes in your hand, in the slot chosen
    app.world_mut().resource_mut::<Focus>().cols = 6;
    press(&mut app, &|c| c.right = true);
    let sel = app.world().resource::<Focus>().sel;
    let Kind::Tile(next_thing) = items[sel].kind else { panic!("a block") };
    let next = crate::items::block(next_thing).expect("a block");
    press(&mut app, &|c| c.accept = true);
    assert_eq!(app.world().resource::<Acts>().0, [Act::Hold(next_thing)]);
    app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    assert_eq!((hand(&app, 4), app.world().resource::<crate::player::Me>().slot), (next, 4));
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Playing, "and back to the world");
    // one already in the hotbar: that slot is chosen instead
    let first = hand(&app, 1);
    act(&mut app, Act::Hold(crate::items::of_block(first)));
    assert_eq!((app.world().resource::<crate::player::Me>().slot, hand(&app, 4)), (1, next));
    // air isn't put in a hand
    act(&mut app, Act::Hold(crate::items::of_block(blocks::AIR)));
    assert_eq!(hand(&app, 1), first);
    // a creative player starts with a pickaxe in hand, and any item can be held from the sheet
    assert_eq!(crate::items::Slots::starting(blocks::STARTER_HOTBAR).0[0].thing, crate::items::IRON_PICKAXE);
    assert!(crate::ui::thing_shelf("Tools").contains(&crate::items::WOODEN_PICKAXE));
    assert!(crate::ui::thing_shelf("Gear").contains(&crate::items::BOW) && crate::ui::thing_shelf("Gear").contains(&crate::items::WOOL_CAP));
    assert!(crate::ui::thing_shelf("Food").contains(&crate::items::BREAD) && crate::ui::thing_shelf("Stuff").contains(&crate::items::COAL));
    let every: usize = BLOCK_PAGES.iter().map(|p| crate::ui::thing_shelf(p).iter().filter(|&&t| crate::items::is_item(t) && t < crate::items::FIRST_MADE_ITEM).count()).sum();
    assert_eq!(every, crate::items::ITEMS.len(), "each of the game's items is on one page");
    act(&mut app, Act::Hold(crate::items::STONE_AXE));
    assert_eq!(app.world().resource::<crate::player::Me>().pockets.0[1].thing, crate::items::STONE_AXE, "the sheet puts an item in hand");
    // the middle button puts the block aimed at in your hand
    app.world_mut().resource_mut::<crate::player::Me>().target = Some(crate::player::Hit { block: IVec3::new(3, 40, 3), normal: IVec3::Y, id: blocks::SAND });
    let mut c = Controls::default();
    c.pick = true;
    app.insert_resource(c);
    app.world_mut().run_system_once(crate::game::interact).unwrap();
    app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    let slot = app.world().resource::<crate::player::Me>().slot;
    assert_eq!(hand(&app, slot), blocks::SAND);
    // B or the key that opened it close it
    act(&mut app, Act::OpenBlocks);
    press(&mut app, &|c| c.back = true);
    press(&mut app, &|c| c.blocks = true);
    assert_eq!(app.world().resource::<Acts>().0, [Act::Resume, Act::Resume]);
    app.world_mut().resource_mut::<Acts>().0.clear();
    // in survival the same key opens the backpack instead
    app.world_mut().resource_mut::<Focus>().go(Screen::Playing);
    app.world_mut().resource_mut::<Settings>().survival = true;
    act(&mut app, Act::OpenBlocks);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Backpack);
    act(&mut app, Act::Hold(crate::items::of_block(blocks::STONE)));
    assert!(!app.world().resource::<crate::player::Me>().pockets.0.iter().any(|s| s.thing == blocks::STONE as u16), "nothing new in survival");
}

/// Survival pockets are the hotbar and a backpack of 27 more: blocks stack
/// to 99 and tools one to a slot, what's given fills the hotbar first, what's
/// taken comes from the backpack first, and the backpack's screen moves
/// things between slots.
#[test]
fn a_backpack_holds_27_more_slots_and_things_move_between_them() {
    use crate::blocks::{self, COBBLE, PLANKS, SAND, STONE};
    use crate::items::{self, Slot, Slots, HOTBAR, POCKETS, STONE_AXE, WOODEN_PICKAXE};
    use crate::input::Controls;
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    use bevy::ecs::system::RunSystemOnce;
    let t = items::of_block;
    // things by name: blocks first, then items; air and water aren't carried
    assert_eq!((items::by_name("stone axe"), items::by_name("Planks"), items::by_name("Air")), (Some(STONE_AXE), Some(t(PLANKS)), None));
    assert!(!items::carriable(t(blocks::WATER)) && !items::carriable(t(blocks::BEDROCK)) && items::carriable(WOODEN_PICKAXE));
    assert_eq!((items::name(WOODEN_PICKAXE), items::icon(WOODEN_PICKAXE), items::icon(t(PLANKS))), ("Wooden pickaxe", "pickaxe_wood", "planks"));
    assert!(items::ITEMS.iter().all(|i| blocks::by_name(i.name).is_none()), "no item shares a block's name");

    let mut p = Slots::default();
    assert_eq!(p.give(t(STONE), 250), 250);
    assert_eq!(&p.0[..3], &[Slot { thing: t(STONE), count: 99 }, Slot { thing: t(STONE), count: 99 }, Slot { thing: t(STONE), count: 52 }], "99 to a slot, the hotbar first");
    assert_eq!(p.give(WOODEN_PICKAXE, 2), 2);
    assert_eq!((p.0[3], p.0[4]), (Slot { thing: WOODEN_PICKAXE, count: 1 }, Slot { thing: WOODEN_PICKAXE, count: 1 }), "tools one to a slot");
    // fill the hotbar, and the backpack takes the rest
    assert_eq!(p.give(t(SAND), 99 * 5 + 10), 505);
    assert_eq!((p.0[8], p.0[HOTBAR], p.0[HOTBAR + 1]), (Slot { thing: t(SAND), count: 99 }, Slot { thing: t(SAND), count: 99 }, Slot { thing: t(SAND), count: 10 }));
    // taking empties the backpack first, so the hotbar keeps what's in hand
    assert!(p.take(t(SAND), 120));
    assert_eq!((p.0[5].count, p.0[8].count, p.0[HOTBAR].count, p.0[HOTBAR + 1].count), (99, 88, 0, 0));
    assert!(!p.take(t(SAND), 1000), "not that many");
    assert_eq!(p.count(t(SAND)), 505 - 120, "and nothing taken");
    // a hotbar slot that runs out takes the backpack's next lot of it
    p.0[20] = Slot { thing: t(SAND), count: 40 };
    p.0[8].count = 0;
    p.refill(8);
    assert_eq!((p.0[8], p.0[20].count), (Slot { thing: t(SAND), count: 40 }, 0));
    // full: only what stacks onto what's there
    let mut full = Slots::default();
    full.give(WOODEN_PICKAXE, 100);
    assert_eq!((full.count(WOODEN_PICKAXE), full.give(t(COBBLE), 1), full.room_for(t(COBBLE))), (POCKETS as u32, 0, 0));

    // moving: into an empty slot, half, onto the same (as far as it stacks), swapping
    let mut p = Slots::default();
    p.0[0] = Slot { thing: t(PLANKS), count: 60 };
    p.0[1] = Slot { thing: t(PLANKS), count: 70 };
    p.0[2] = Slot { thing: STONE_AXE, count: 1 };
    assert!(p.shift(0, 20, true));
    assert_eq!((p.0[0].count, p.0[20]), (30, Slot { thing: t(PLANKS), count: 30 }), "half, rounded up");
    assert!(p.shift(1, 20, false));
    assert_eq!((p.0[1].count, p.0[20].count), (1, 99), "onto the same thing, as far as it stacks");
    assert!(p.shift(2, 0, false));
    assert_eq!((p.0[0], p.0[2]), (Slot { thing: STONE_AXE, count: 1 }, Slot { thing: t(PLANKS), count: 30 }), "swapped");
    assert!(!p.shift(2, 0, true) && !p.shift(5, 6, false) && !p.shift(3, 3, false), "half can't swap; nothing moves nothing");
    // tidying packs the backpack and leaves the hotbar alone
    p.0[30] = Slot { thing: t(PLANKS), count: 5 };
    p.0[12] = Slot { thing: t(COBBLE), count: 7 };
    p.tidy();
    let back: Vec<Slot> = p.0[HOTBAR..].iter().copied().filter(|s| !s.empty()).collect();
    assert_eq!(back, [Slot { thing: t(COBBLE), count: 7 }, Slot { thing: t(PLANKS), count: 99 }, Slot { thing: t(PLANKS), count: 5 }]);
    assert_eq!(p.0[0].thing, STONE_AXE);
    // what goes to the host, and back
    assert_eq!(Slots::from_filled(&p.filled()).filled(), p.filled());

    // the screen: the same key that opens Blocks in creative
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pockets = Slots::default();
    me.pockets.give(t(PLANKS), 40);
    me.pockets.give(STONE_AXE, 1);
    me.pockets.0[HOTBAR + 4] = Slot { thing: t(STONE), count: 12 };
    me.slot = 1;
    app.insert_resource(Settings { survival: true, ..default() }).insert_resource(me).insert_resource(crate::KnobEdits::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let act = |app: &mut App, a: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(a);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let press = |app: &mut App, f: &dyn Fn(&mut Controls)| {
        let mut c = Controls::default();
        f(&mut c);
        app.insert_resource(c);
        app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    act(&mut app, Act::OpenBlocks);
    let items_now = |app: &App| {
        let w = app.world();
        menu_items(w.resource::<Focus>(), w.resource::<crate::creations::Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>())
    };
    let (title, list) = items_now(&app);
    assert_eq!(title, "Backpack");
    assert_eq!(list.iter().filter(|i| matches!(i.kind, Kind::Slot(_))).count(), POCKETS, "every slot");
    assert_eq!(list[0].kind, Kind::Slot(HOTBAR), "the backpack's rows first, then the hotbar");
    assert_eq!(list[HOTBAR + 4 - HOTBAR].label, "Stone \u{d7}12");
    let f = app.world().resource::<Focus>();
    assert_eq!((f.screen.clone(), list[f.sel].kind.clone()), (Screen::Backpack, Kind::Slot(1)), "on the slot in hand");
    // rows of nine: up from the axe is the backpack's last row
    app.world_mut().resource_mut::<Focus>().cols = HOTBAR;
    press(&mut app, &|c| c.up = true);
    let sel = app.world().resource::<Focus>().sel;
    assert_eq!(list[sel].kind, Kind::Slot(POCKETS - HOTBAR + 1));
    // the planks in the hotbar: half of them to the backpack
    press(&mut app, &|c| c.down = true);
    press(&mut app, &|c| c.left = true);
    press(&mut app, &|c| c.interact = true);
    assert_eq!(app.world().resource::<crate::player::Me>().cursor, Some((t(PLANKS), 20)), "half the stack is on the cursor");
    act(&mut app, Act::Slot(HOTBAR, false));
    let me = app.world().resource::<crate::player::Me>();
    assert_eq!((me.pockets.0[0].count, me.pockets.0[HOTBAR]), (20, Slot { thing: t(PLANKS), count: 20 }));
    assert_eq!(app.world().resource::<Focus>().pockets, me.pockets, "the screen shows it");
    // B while moving puts it back; B again leaves
    act(&mut app, Act::Slot(1, false));
    assert!(app.world().resource::<crate::player::Me>().cursor.is_some());
    press(&mut app, &|c| c.back = true);
    assert!(app.world().resource::<crate::player::Me>().cursor.is_none(), "back puts it away");
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Backpack);
    // tidying
    act(&mut app, Act::Tidy);
    let me = app.world().resource::<crate::player::Me>();
    assert_eq!((me.pockets.0[HOTBAR], me.pockets.0[HOTBAR + 1]), (Slot { thing: t(PLANKS), count: 20 }, Slot { thing: t(STONE), count: 12 }));
    press(&mut app, &|c| c.blocks = true);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Playing, "the key that opened it closes it");
}

#[test]
fn a_client_half_reads_this_games_copy_of_the_world() {
    use crate::halves::{Halves, Seen};
    let mut voxels = world();
    let at = IVec3::new(3, 90, 3);
    voxels.set(at, crate::blocks::WOOL_RED);
    let client = r#"
local net = require("@potluck/net@0.2")
local world = require("@potluck/world@0.12")
local me = net.me()
print("block " .. world.block(vector.create(3.5, 90.2, 3.5)))
print("top " .. world.top(3, 3))
print("kind " .. world.kind("Oak log"))
local found = world.find_block(vector.create(3, 87, 3), 4, "Red wool")
print("found " .. found.x .. " " .. found.y)
print("players " .. #world.players() .. " " .. world.players()[2].name)
print("nearest " .. world.nearest_player(vector.create(2, 40, 0)).name)
print("aim " .. me.aim.y .. " look " .. me.look.z)
print(pcall(world.set_block, vector.create(0, 0, 0), "Stone") and "set ok" or "no set_block")
print(pcall(world.find_light, vector.create(0, 0, 0), 4) and "light ok" or "no find_light")
world.after(0.2, function()
	print("later " .. world.block(vector.create(3, 90, 3)) .. " aim " .. tostring(net.me().aim))
end)
"#;
    let mut c = creation("print(\"main\")");
    c.files.insert("client.luau".into(), client.into());
    c.manifest.client = Some("client.luau".into());
    let mut lib = Library::default();
    lib.list.insert("test".into(), c);
    lib.running.push("test".into());
    lib.world = 1;
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(0.0, 40.0, 0.0) };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::new(2.0, 40.0, 0.5) };
    let mut h = Halves::default();
    {
        let seen = Seen { voxels: &voxels, players: vec![ada.clone(), bo.clone()], look: Vec3::new(0.0, 0.0, -1.0), aim: Some(at) };
        h.sync(Some(&lib), &ada, Some(&seen), true);
    }
    assert_eq!(h.list["test"].error, None, "{:?}", h.list["test"].log);
    h.take();
    let l = h.list["test"].log.join("\n");
    for want in ["block Red wool", "top 90", "kind wood", "found 3.5 90.5", "players 2 Bo", "nearest Bo", "aim 90.5 look -1", "no set_block", "no find_light"] {
        assert!(l.contains(want), "{want}: {l}");
    }
    // what changes in the world, it sees in the next frame
    voxels.set(at, crate::blocks::STONE);
    let seen = Seen { voxels: &voxels, players: vec![ada.clone()], look: Vec3::X, aim: None };
    h.frame(0.25, &ada, vec![], Some(&seen));
    h.take();
    let l = h.list["test"].log.join("\n");
    assert!(l.contains("later Stone aim nil"), "{l}");
    assert_eq!(h.list["test"].error, None);
}

// ---------- type checking ----------

const MISTAKES: &str = r#"--!strict
local world = require("@potluck/world@0.12")
local ui = require("@potluck/ui@0.2")
local sound = require("@potluck/sound@0.2")

local Frog = world.creature { name = "Frog", body = {} }

world.spwan(Frog, vector.create(0, 0, 0))
world.after("two", function() end)
pritn("hello")
local n = math.flor(2.5)
ui.show(nil, "hi", "Hello", { at = "middle" })
sound.play()
world.set_block(vector.create(0, 0, 0))
local function hop(height: number) return height end
hop("high")
function Frog:tick(dt)
	-- what the checker guesses about self isn't sure enough to show
	self.mood = "happy"
	sound.play("croak", { at = self })
	print(self.mood .. n)
end
"#;

#[test]
fn the_type_checker_says_only_what_its_sure_of() {
    use crate::check::{check, files_hash, keep_checking, Hints};
    home();
    let mut c = creation(MISTAKES);
    c.files.insert("client.luau".into(), "local net = require(\"@potluck/net@0.2\")\nnet.sned(\"hello\")\nprint(net.me().name)\n".into());
    c.manifest.client = Some("client.luau".into());
    let hints: Vec<String> = check(&c).iter().map(|h| h.to_string()).collect();
    assert_eq!(
        hints,
        [
            "client.luau line 2: net has no sned (did you mean net.send?)",
            "main.luau line 8: world has no spwan (did you mean world.spawn?)",
            "main.luau line 9: this should be a number, not some text",
            "main.luau line 10: there's nothing called pritn here (did you mean print?)",
            "main.luau line 11: math has no flor (did you mean math.floor?)",
            "main.luau line 12: this should be one of \"bottom\", \"center\", \"left\" or \"right\", not \"middle\"",
            "main.luau line 13: this call takes 1 to 2 values, and it's given none",
            "main.luau line 14: this call takes 2 to 3 values, and it's given 1",
            "main.luau line 16: this should be a number, not some text",
        ]
    );
    // the base game's creations have nothing it's sure of
    let lib = Library::load();
    for c in lib.list.values().filter(|c| matches!(c.origin, Origin::Base)) {
        assert_eq!(check(c), vec![], "{}", c.id);
    }
    // the player's own creations are checked as they change, off the frame
    let mut app = App::new();
    let mut mine = Library::default();
    mine.list.insert(c.id.clone(), c.clone());
    app.insert_resource(mine).init_resource::<Hints>().add_systems(Update, keep_checking);
    let started = std::time::Instant::now();
    while app.world().resource::<Hints>().of(&c).is_none() && started.elapsed().as_secs() < 30 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.world().resource::<Hints>().of(&c).map(|h| h.len()), Some(9));
    app.world_mut().resource_mut::<Library>().list.get_mut("test").unwrap().files.insert("main.luau".into(), "print(\"fixed\")\n".into());
    let fixed = app.world().resource::<Library>().list["test"].clone();
    assert_ne!(files_hash(&fixed), files_hash(&c));
    assert!(app.world().resource::<Hints>().of(&fixed).is_none(), "what it found before is for the old files");
    while app.world().resource::<Hints>().of(&fixed).is_none() && started.elapsed().as_secs() < 30 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.world().resource::<Hints>().of(&fixed).map(|h| h.len()), Some(1), "the client half's still wrong");
}


/// A number for the island's blocks above y = 0, so a change to how it's
/// made shows here (galleries and saved worlds compare against it).
fn island_print(v: &Voxels) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for y in 1..world::WY {
        for z in 0..world::WZ {
            for x in 0..world::WX {
                // pines grew oak's logs until they had their own (GEN 3)
                let b = match v.get(x, y, z) {
                    crate::blocks::PINE_LOG => crate::blocks::LOG,
                    b => b,
                };
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
    }
    h
}

#[test]
fn the_island_is_made_as_it_always_was() {
    // checked block for block against the island maker before the world
    // went on past it, then again when caves and ores came (world::GEN 2):
    // they change only what's under the ground and cave mouths inland
    // then the tag wall by the start, and its move to the side (the
    // island's only changes since)
    // then coal grew common (GEN 9): it shows in the island's stone above y = 0
    assert_eq!(island_print(&world::generate(26)), 5088554579247952862u64);
    assert_eq!(island_print(&world::generate(7)), 8169257628311806313u64);
}

#[test]
fn the_world_goes_on_past_the_island_in_lands_of_many_kinds() {
    use crate::world::{wild, Biome};
    let seed = crate::SEED;
    // open sea right round the island, then land
    for (x, z) in [(-60.0, 190.0), (450.0, 190.0), (190.0, -60.0), (190.0, 450.0)] {
        assert!(world::ground_height(seed, x as i32, z as i32) < world::SEA, "sea just off the island at {x}, {z}");
    }
    // far out, every kind of land turns up somewhere
    let mut seen = std::collections::HashSet::new();
    for i in 0..160 {
        for j in 0..160 {
            let (x, z) = (-12000.0 + i as f32 * 150.0, -12000.0 + j as f32 * 150.0);
            seen.insert(wild::biome(seed, x, z));
        }
    }
    for b in [
        Biome::Sea, Biome::Meadow, Biome::Forest, Biome::Birchwood, Biome::Pinewood, Biome::Snowfield, Biome::Desert, Biome::Savanna, Biome::Marsh, Biome::Mountain,
        Biome::Rainforest, Biome::Swamp, Biome::BlossomGrove, Biome::DeepOcean, Biome::CoralReef,
    ] {
        assert!(seen.contains(&b), "no {} anywhere", b.name());
    }
    // what crosses a column's edge joins up: columns made one at a time
    // are the same as made together, trees and all
    let mut trees = 0;
    for k0 in [IVec2::new(30, 4), IVec2::new(-40, 70), IVec2::new(100, -100), IVec2::new(-200, -3)] {
        for (k, together) in wild::columns(seed, k0, IVec2::new(2, 2)) {
            let alone = world::column(seed, k);
            for y in world::MIN_Y..world::WY {
                for z in 0..world::CHUNK {
                    for x in 0..world::CHUNK {
                        let b = alone.get(x, y, z);
                        assert_eq!(b, together.get(x, y, z), "column {k} at {x}, {y}, {z}");
                        trees += (b == crate::blocks::LOG || b == crate::blocks::BIRCH) as u32;
                    }
                }
            }
        }
    }
    assert!(trees > 0, "some trees to check");
    // a column is the same whenever it's made
    let k = IVec2::new(-17, 23);
    let (a, b) = (world::column(seed, k), world::column(seed, k));
    assert!((world::MIN_Y..world::WY).all(|y| (0..32).all(|z| (0..32).all(|x| a.get(x, y, z) == b.get(x, y, z)))));
}

/// The nearest patch of a kind of land to the island: its middle, and the
/// ground there.
fn land_near_the_island(b: crate::world::Biome) -> Option<(i32, i32, i32)> {
    let seed = crate::SEED;
    for r in (8..400).map(|r| r * 24) {
        for i in 0..(r / 6) {
            let a = i as f32 / (r / 6) as f32 * std::f32::consts::TAU;
            let (x, z) = (192.0 + a.cos() * r as f32, 192.0 + a.sin() * r as f32);
            // a patch of it, not a corner
            if (-2..=2).all(|dx| (-2..=2).all(|dz| crate::world::wild::biome(seed, x + dx as f32 * 20.0, z + dz as f32 * 20.0) == b)) {
                return Some((x as i32, z as i32, world::ground_height(seed, x as i32, z as i32)));
            }
        }
    }
    None
}

/// Rainforests, swamps, blossom groves, the deep ocean and coral reefs each
/// grow what only they grow: their own trees, plants and what lives under
/// the water.
#[test]
fn the_newer_lands_grow_their_own_trees_and_plants() {
    use crate::blocks::*;
    use crate::world::{wild, Biome};
    let seed = crate::SEED;
    for (b, want) in [
        (Biome::Rainforest, &[MAHOGANY_LOG, MAHOGANY_LEAVES, VINES, ORCHID][..]),
        (Biome::Swamp, &[CYPRESS_LOG, CYPRESS_LEAVES, MUD, HANGING_MOSS, LILY_PAD][..]),
        (Biome::BlossomGrove, &[PLUM_LOG, PLUM_BLOSSOM, FALLEN_PETALS, BLUEBELLS][..]),
        (Biome::DeepOcean, &[KELP, GRAVEL][..]),
        (Biome::CoralReef, &[CORAL, CORAL_BRANCH, SEAGRASS][..]),
    ] {
        let (x, z, _) = land_near_the_island(b).unwrap_or_else(|| panic!("no {} near the island", b.name()));
        let mut count: std::collections::HashMap<BlockId, u32> = Default::default();
        for (_, c) in wild::columns(seed, world::key_of(x, z) - IVec2::ONE, IVec2::splat(3)) {
            for y in world::MIN_Y..world::WY {
                for z in 0..world::CHUNK {
                    for x in 0..world::CHUNK {
                        let id = c.get(x, y, z);
                        // any color of coral
                        let id = if (CORAL..CORAL + 4).contains(&id) { CORAL } else if (CORAL_BRANCH..CORAL_BRANCH + 4).contains(&id) { CORAL_BRANCH } else { id };
                        *count.entry(id).or_default() += 1;
                    }
                }
            }
        }
        for w in want {
            assert!(count.get(w).copied().unwrap_or(0) > 0, "{} grows no {}", b.name(), block(*w).name);
        }
        // what grows under the water stands in water, so nothing breathes there
        for w in [KELP, SEAGRASS, CORAL_BRANCH, LILY_PAD] {
            assert!(is_water(w) && !is_solid(w), "{}", block(w).name);
        }
    }
}

/// Taking away what lives in the water leaves water, and the new woods and
/// stones come with stairs, slabs and (stone) walls; stained glass, glazed
/// tiles and candles come in every color.
#[test]
fn the_newer_blocks_are_whole() {
    use crate::blocks::*;
    let mut v = world();
    let p = IVec3::new(3, world::SEA - 2, 3);
    for d in [IVec3::ZERO, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z, IVec3::Y] {
        v.set(p + d, WATER);
    }
    v.set(p - IVec3::Y, GRAVEL);
    v.place(p, KELP);
    assert_eq!(v.at(p), KELP);
    v.place(p, AIR);
    assert_eq!(v.at(p), WATER, "kelp broken under water leaves water");
    // out of the water, it leaves air
    let dry = IVec3::new(3, world::WY - 10, 3);
    v.set(dry, SEAGRASS);
    v.place(dry, AIR);
    assert_eq!(v.at(dry), AIR);

    for (stem, wall) in [
        ("Mahogany", false), ("Cypress", false), ("Plum", false), ("Mud brick", true), ("Slate brick", true), ("Polished slate", true),
        ("Smooth sandstone", true), ("Basalt brick", true), ("Snow brick", true), ("Mossy cobblestone", true),
    ] {
        assert!(by_name(&format!("{stem} stairs")).is_some() && by_name(&format!("{stem} slab")).is_some(), "{stem}");
        assert_eq!(by_name(&format!("{stem} wall")).is_some(), wall, "{stem}");
    }
    for (stem, _) in COLORS {
        let glass = by_name(&format!("{stem} stained glass")).unwrap_or_else(|| panic!("{stem} stained glass"));
        assert!(is_stained(glass) && !is_stained(GLASS));
        assert!(by_name(&format!("{stem} glazed tile")).is_some_and(is_solid), "{stem} glazed tile");
        let candle = by_name(&format!("{stem} candle")).unwrap_or_else(|| panic!("{stem} candle"));
        assert!(is_candle(candle) && block(candle).light, "{stem} candle burns");
    }
    // every one of them is on a page of Blocks, the colored ones on Colors
    let colors = crate::ui::block_shelf("Colors");
    for name in ["Red stained glass", "Light blue glazed tile", "Black candle"] {
        assert!(colors.contains(&by_name(name).unwrap()), "{name} on Colors");
    }
    let all: Vec<_> = crate::ui::BLOCK_PAGES.iter().flat_map(|p| crate::ui::block_shelf(p)).collect();
    for id in [MAHOGANY_LOG, CYPRESS_PLANKS, PLUM_BLOSSOM, MUD, KELP, CORAL, CORAL_BRANCH + 3, LILY_PAD, FALLEN_PETALS, MOSSY_COBBLESTONE] {
        assert!(all.contains(&id), "{} isn't on a page of Blocks", block(id).name);
    }
}

#[test]
fn the_ground_goes_down_to_bedrock_far_below_the_sea() {
    use crate::blocks::{BEDROCK, SLATE, STONE};
    let mut v = world();
    // under the island, and under the lands past it
    for (x, z) in [(world::START.x as i32, world::START.z as i32), (190, 190), (-700, 1200)] {
        v.ensure(world::key_of(x, z));
        assert_eq!(v.get(x, world::MIN_Y, z), BEDROCK, "bedrock at the bottom");
        assert_eq!(v.get(x, -100, z), SLATE, "slate deep down");
        assert!(v.top(x, z) > -40);
    }
    assert_eq!(v.get(world::START.x as i32, -10, world::START.z as i32), STONE, "stone under the island");
    // nobody digs through the bottom
    assert!(!v.set(IVec3::new(5, world::MIN_Y, 5), crate::blocks::AIR));
    assert!(v.set(IVec3::new(5, world::MIN_Y + 6, 5), crate::blocks::AIR), "but anywhere above it");
    assert!(crate::player::blocked(&v, Vec3::new(5.2, world::MIN_Y as f32 - 0.5, 5.2), Vec3::splat(0.6)));
}

#[test]
fn columns_come_and_go_and_keep_what_players_changed() {
    let mut v = world();
    let k = IVec2::new(world::CX + 6, -3);
    let p = IVec3::new(k.x * world::CHUNK + 5, 40, k.y * world::CHUNK + 7);
    assert!(!v.has(k), "not made until someone's near");
    assert_eq!(v.at(p), crate::blocks::AIR);
    assert!(v.set(p, crate::blocks::PLANKS), "building there makes it");
    assert!(v.has(k));
    v.unload(k);
    assert!(!v.has(k), "let go");
    v.ensure(k);
    assert_eq!(v.at(p), crate::blocks::PLANKS, "and back as it was left");
    // the island stays
    v.unload(IVec2::new(2, 2));
    assert!(v.has(IVec2::new(2, 2)));
    // saved and sent: only what changed, the rest from the seed
    let bytes = v.encode();
    assert!(bytes.len() < 200_000, "{} bytes", bytes.len());
    let mut back = Voxels::decode(v.seed, &bytes).unwrap();
    back.ensure(k);
    assert_eq!(back.at(p), crate::blocks::PLANKS);
    let island = IVec3::new(world::START.x as i32, 30, world::START.z as i32);
    assert_eq!(back.at(island), v.at(island));
    assert!(Voxels::decode(v.seed, &bytes[..bytes.len() - 3]).is_none(), "damaged bytes are refused");
    // a change from the host to land this game hasn't made waits for it
    let mut guest = world();
    guest.apply(p, crate::blocks::GLASS);
    assert!(!guest.has(k));
    guest.ensure(k);
    assert_eq!(guest.at(p), crate::blocks::GLASS);
    // what's wanted round players: this game's own player further than friends
    let w = world::stream::wanted(Some(Vec3::new(10.0, 0.0, 10.0)), &[Vec3::new(1000.0, 0.0, 0.0)], 8);
    assert_eq!(w, vec![(IVec2::ZERO, 8), (IVec2::new(31, 0), world::stream::AROUND_FRIENDS)]);
    let mut round = world();
    world::stream::make_round(&mut round, Vec3::new(-300.0, 0.0, 50.0), 1);
    assert!(round.has(world::key_of(-300, 50)) && round.has(world::key_of(-332, 82)));
}

/// A pool for swimming tests: water from y 10 to 17 (its top at 17.88)
/// over sand, with a bank on the east at the water's height.
fn pool() -> App {
    use crate::blocks::{SAND, WATER};
    let mut v = Voxels::empty(1);
    for x in -4..60 {
        for z in -4..24 {
            v.set(IVec3::new(x, 9, z), SAND);
            for y in 10..=17 {
                v.set(IVec3::new(x, y, z), if x < 16 { WATER } else { SAND });
            }
        }
    }
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let mut focus = crate::ui::Focus::default();
    focus.go(crate::ui::Screen::Playing);
    app.insert_resource(v)
        .insert_resource(focus)
        .insert_resource(crate::settings::Settings { survival: true, ..Default::default() })
        .init_resource::<crate::input::Controls>()
        .init_resource::<crate::ui::Toasts>()
        .init_resource::<crate::sound::Heard>()
        .insert_resource(crate::player::Me::default());
    app
}

/// Moves the player for `secs` at 60 frames a second, returning the
/// highest they were.
fn swim_for(app: &mut App, secs: f32) -> f32 {
    use bevy::ecs::system::RunSystemOnce;
    let mut top = f32::MIN;
    for _ in 0..(secs * 60.0) as i32 {
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_micros(16_667));
        app.world_mut().run_system_once(crate::player::walk).unwrap();
        top = top.max(app.world().resource::<crate::player::Me>().pos.y);
    }
    top
}

#[test]
fn players_float_swim_up_and_down_and_climb_out() {
    use crate::input::Controls;
    use crate::player::Me;
    let mut app = pool();
    let me = |app: &App| (app.world().resource::<Me>().pos, app.world().resource::<Me>().vel, app.world().resource::<Me>().under_water);
    app.world_mut().resource_mut::<Me>().pos = Vec3::new(6.5, 11.0, 6.5);
    // let go under water and they sink, gently, to the bottom
    swim_for(&mut app, 3.0);
    let (pos, _, _) = me(&app);
    assert!(pos.y < 11.0 && pos.y >= 9.99, "sank to {pos}");
    // pushing along, they come up and float with their eyes out
    app.world_mut().resource_mut::<Me>().yaw = std::f32::consts::PI;
    app.world_mut().resource_mut::<Controls>().mv = Vec2::new(0.0, 0.3);
    swim_for(&mut app, 6.0);
    let (pos, vel, under) = me(&app);
    let rest = 17.88 - 1.35;
    assert!((pos.y - rest).abs() < 0.05 && vel.y.abs() < 0.05 && !under, "floating at {pos} {vel}");
    // and stay there without bobbing
    let top = swim_for(&mut app, 2.0);
    assert!(top - rest < 0.03, "no bob: up to {top}");
    // crouch dives, letting go comes back up
    app.world_mut().resource_mut::<Controls>().crouch = true;
    swim_for(&mut app, 1.0);
    let (pos, _, under) = me(&app);
    assert!(pos.y < rest - 2.5 && under, "dived to {pos}");
    app.world_mut().resource_mut::<Controls>().crouch = false;
    swim_for(&mut app, 4.0);
    assert!((me(&app).0.y - rest).abs() < 0.05, "back up");
    // jump swims up out of the water a little and falls back to floating
    app.world_mut().resource_mut::<Controls>().jump = true;
    let top = swim_for(&mut app, 1.0);
    assert!(top > rest + 0.2, "up to {top}");
    app.world_mut().resource_mut::<Controls>().jump = false;
    swim_for(&mut app, 3.0);
    // swimming east to the bank, they climb out onto it
    {
        let mut m = app.world_mut().resource_mut::<Me>();
        m.yaw = -std::f32::consts::FRAC_PI_2;
        m.pitch = 0.0;
    }
    app.world_mut().resource_mut::<Controls>().mv = Vec2::new(0.0, 1.0);
    swim_for(&mut app, 6.0);
    let (pos, _, _) = me(&app);
    let m = app.world().resource::<Me>();
    assert!(pos.x > 16.3 && pos.y > 17.99 && m.on_ground && !m.in_water, "out on the bank at {pos}");
    // and water breaks a fall in survival
    app.world_mut().resource_mut::<Controls>().mv = Vec2::ZERO;
    {
        let mut m = app.world_mut().resource_mut::<Me>();
        m.pos = Vec3::new(6.5, 40.0, 6.5);
        m.vel = Vec3::ZERO;
    }
    swim_for(&mut app, 4.0);
    assert_eq!(app.world().resource::<Me>().health, crate::player::MAX_HEALTH);
}

/// Where each kind of land is nearest the island, for looking at
/// (`cargo test -- --ignored lands_to_look_at --nocapture`).
#[test]
#[ignore]
fn lands_to_look_at() {
    use crate::world::Biome;
    for b in [
        Biome::Meadow, Biome::Forest, Biome::Birchwood, Biome::Pinewood, Biome::Snowfield, Biome::Desert, Biome::Savanna, Biome::Marsh, Biome::Mountain,
        Biome::Rainforest, Biome::Swamp, Biome::BlossomGrove, Biome::DeepOcean, Biome::CoralReef,
    ] {
        println!("LAND {:?} {:?}", b, land_near_the_island(b));
    }
}

/// How far from open water the nearest land is, far from the island
/// (`cargo test -- sea_crossings --nocapture`).
#[test]
fn sea_crossings() {
    for seed in [26u32, 1234, 99999, 777] {
        let mut gaps = vec![];
        for k in 0..300u32 {
            let r = 2500.0 + crate::noise::hash2(k as i32, 1, 5) * 12000.0;
            let a = crate::noise::hash2(k as i32, 2, 5) * std::f32::consts::TAU;
            let (x, z) = (192.0 + a.cos() * r, 192.0 + a.sin() * r);
            if crate::world::wild::height(seed, x, z) >= crate::world::SEA as f32 {
                continue;
            }
            let mut best = 3000.0f32;
            for dir in 0..16 {
                let t = dir as f32 / 16.0 * std::f32::consts::TAU;
                let mut d = 40.0;
                while d < best {
                    if crate::world::wild::height(seed, x + t.cos() * d, z + t.sin() * d) >= crate::world::SEA as f32 {
                        best = d;
                        break;
                    }
                    d += 40.0;
                }
            }
            gaps.push(best);
        }
        gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let q = |f: f32| gaps[((gaps.len() - 1) as f32 * f) as usize];
        assert!(q(1.0) < 700.0, "seed {seed}: land is never more than 700 blocks from far water");
        println!("SEA seed {seed}: water {} of 300, land within median {:.0}, 90% {:.0}, 99% {:.0}, worst {:.0}", gaps.len(), q(0.5), q(0.9), q(0.99), q(1.0));
    }
}

#[test]
fn underground_is_the_same_wherever_and_whenever_it_is_worked_out() {
    use crate::blocks::*;
    use crate::underground::carve;
    // a column worked out bottom up, then top down, then again later on its own
    let seed = 1234;
    let up: Vec<BlockId> = (-127..=60).map(|y| carve(seed, 400, y, -77, 60, STONE)).collect();
    let mut down: Vec<BlockId> = (-127..=60).rev().map(|y| carve(seed, 400, y, -77, 60, STONE)).collect();
    down.reverse();
    assert_eq!(up, down);
    let _ = carve(seed, 9, 9, 9, 40, STONE);
    assert_eq!(up, (-127..=60).map(|y| carve(seed, 400, y, -77, 60, STONE)).collect::<Vec<_>>());
    assert_ne!(up, (-127..=60).map(|y| carve(seed + 1, 400, y, -77, 60, STONE)).collect::<Vec<_>>(), "another seed, another underground");
    // only the ground changes, and nothing at the very bottom
    for b in [WATER, SAND, LOG, BEDROCK, AIR] {
        assert!((-127..=60).all(|y| carve(seed, 400, y, -77, 60, b) == b));
    }
    assert!((-127..=-120).all(|y| (0..64).all(|x| carve(seed, x, y, 5, 60, STONE) == STONE)), "a floor at the bottom");
}

#[test]
fn caves_ores_hollows_and_old_workings_are_found_at_their_depths() {
    use crate::blocks::*;
    use crate::underground::carve;
    let seed = 77;
    let mut found: std::collections::HashMap<BlockId, Vec<i32>> = Default::default();
    let (mut air, mut all) = (0, 0);
    let ground = 64;
    let started = std::time::Instant::now();
    // a 160 x 160 stretch, every block from the bottom to the ground
    for z in (0..160).step_by(1) {
        for x in 0..160 {
            for y in -127..=ground {
                let b = carve(seed, x, y, z, ground, STONE);
                all += 1;
                if b == AIR {
                    air += 1;
                }
                if b != STONE && b != AIR {
                    found.entry(b).or_default().push(y);
                }
            }
        }
    }
    let took = started.elapsed();
    println!("{all} blocks in {took:?}: {:.0} ns a block", took.as_nanos() as f64 / all as f64);
    let open = air as f32 / all as f32;
    assert!((0.02..0.14).contains(&open), "caves open {:.1}% of the ground", open * 100.0);
    for (b, from, to) in [(COAL_ORE, -64, 120), (COPPER_ORE, -48, 64), (IRON_ORE, -80, 32), (GOLD_ORE, -112, -24), (MOONSILVER_ORE, -124, -88)] {
        let at = found.get(&b).cloned().unwrap_or_default();
        assert!(at.len() > 20, "{}: {}", block(b).name, at.len());
        assert!(at.iter().all(|y| (from..=to).contains(y)), "{} outside {from} to {to}", block(b).name);
    }
    let count = |b| found.get(&b).map_or(0, |v| v.len());
    assert!(count(COAL_ORE) > 3 * count(MOONSILVER_ORE), "coal is common and moonsilver rare");
    assert!(count(CRYSTAL_ORE) > 0, "crystal in veins and hollows");
    assert!(count(LOG) > 0 && count(PLANKS) > 0, "old workings' posts and beams");
    assert!(count(OLD_CHEST) > 0, "old chests");
    assert!(count(GLOWCAP) > 0, "glowcaps on cave floors");
    // chests stand on something, and the workings' corridors are open
    for z in 0..160 {
        for x in 0..160 {
            for y in -127..ground {
                if carve(seed, x, y, z, ground, STONE) == OLD_CHEST {
                    let under = carve(seed, x, y - 1, z, ground, STONE);
                    assert!(is_solid(under), "a chest at {x} {y} {z} over {under}");
                }
            }
        }
    }
}

#[test]
fn caves_keep_away_from_the_sea_and_mostly_from_the_surface() {
    use crate::blocks::*;
    use crate::underground::carve;
    let seed = 5;
    // a sea floor: nothing opens within a few blocks of it
    for z in 0..96 {
        for x in 0..96 {
            for y in 6..=12 {
                let b = carve(seed, x, y, z, 12, STONE);
                assert!(is_solid(b), "{x} {y} {z} under the sea: {b}");
            }
        }
    }
    // inland, caves come up to the grass only now and then (cave mouths)
    let mut mouths = 0;
    for z in 0..256 {
        for x in 0..256 {
            if carve(seed, x, 70, z, 70, GRASS) == AIR {
                mouths += 1;
            }
        }
    }
    assert!(mouths > 0 && mouths < 256 * 256 / 50, "{mouths} holes in the grass");
}

/// The pup, as its creation makes it.
fn pup() -> crate::script::KindDef {
    home();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&Library::load().list.remove("pup").expect("the base game has pups"), &mut herd).unwrap();
    scripts.vms["pup"].kinds[0].clone()
}

#[test]
fn creatures_step_up_a_block_and_stand_where_their_feet_are() {
    use crate::blocks::{FENCE, GRASS};
    let k = pup();
    assert!(k.half.x < 0.45, "a pup bumps into things about as wide as its legs stand, not as long as it is: {:?}", k.half);
    // flat ground with its top at 21; east of x 24 a step one block up, a
    // wall three high to the north, and a fence to the south
    let mut w = Voxels::empty(1);
    for x in 0..48 {
        for z in 0..48 {
            for y in 0..=20 {
                w.set(IVec3::new(x, y, z), GRASS);
            }
            if x >= 24 {
                w.set(IVec3::new(x, 21, z), GRASS);
            }
            if z == 10 && x < 24 {
                for y in 21..24 {
                    w.set(IVec3::new(x, y, z), GRASS);
                }
            }
            if z == 38 && x < 24 {
                w.set(IVec3::new(x, 21, z), FENCE);
            }
        }
    }
    let mut rng = Rng::new(1);
    let mut herd = Herd::default();
    let run = |herd: &mut Herd, rng: &mut Rng, secs: f32, each: &mut dyn FnMut(&creatures::Body)| {
        for _ in 0..(secs * 60.0) as usize {
            creatures::step(herd, &w, 1.0 / 60.0, rng);
            each(herd.bodies.values().next().unwrap());
        }
    };
    let id = herd.spawn("pup", &k, Vec3::new(18.5, 21.0, 24.5));
    let walk = |herd: &mut Herd, to: Vec3| {
        let b = herd.bodies.get_mut(&id).unwrap();
        b.goal = Some(to);
        b.wander = false;
    };
    // up the step, with no hop
    walk(&mut herd, Vec3::new(30.5, 22.0, 24.5));
    let mut rose = 0.0f32;
    run(&mut herd, &mut rng, 5.0, &mut |b| rose = rose.max(b.vel.y));
    let b = &herd.bodies[&id];
    assert_eq!(b.pos.y, 22.0, "it walked up onto the step: {:?}", b.pos);
    assert!(b.pos.x > 29.0, "and on to where it was going: {:?}", b.pos);
    assert!(rose <= 0.0, "without a hop: it rose at {rose}");
    // and back down
    walk(&mut herd, Vec3::new(18.5, 21.0, 24.5));
    run(&mut herd, &mut rng, 5.0, &mut |_| {});
    assert_eq!(herd.bodies[&id].pos.y, 21.0);
    // a wall it can't climb stops it where it stands, still on the ground
    walk(&mut herd, Vec3::new(18.5, 21.0, 4.5));
    let mut highest = 0.0f32;
    run(&mut herd, &mut rng, 5.0, &mut |b| highest = highest.max(b.pos.y));
    assert_eq!(highest, 21.0, "it never left the ground at the wall");
    assert!((herd.bodies[&id].pos.z - 11.0 - k.half.z).abs() < 0.01, "it's up against the wall: {:?}", herd.bodies[&id].pos);
    // nor does it step over a fence
    walk(&mut herd, Vec3::new(18.5, 21.0, 44.5));
    run(&mut herd, &mut rng, 8.0, &mut |b| highest = highest.max(b.pos.y));
    assert_eq!(highest, 21.0, "a fence keeps it in");
    assert!(herd.bodies[&id].pos.z < 38.5, "{:?}", herd.bodies[&id].pos);
    // dropped beside the step, it stands on the ground under its feet, not
    // on the block beside it
    let b = herd.bodies.get_mut(&id).unwrap();
    b.pos = Vec3::new(24.0 - 0.45, 23.5, 24.5);
    b.goal = None;
    b.yaw = 0.0;
    b.vel = Vec3::ZERO;
    run(&mut herd, &mut rng, 2.0, &mut |_| {});
    assert_eq!(herd.bodies[&id].pos.y, 21.0, "it stands where its feet are: {:?}", herd.bodies[&id].pos);
    // a step up shows as a climb, a few frames long, not a pop
    let mut shown = Vec3::new(10.0, 21.0, 10.0);
    let mut frames = 0;
    while shown.y < 21.99 && frames < 60 {
        shown = creatures::shown_at(shown, Vec3::new(10.0, 22.0, 10.0), 1.0 / 60.0);
        frames += 1;
    }
    assert!((8..30).contains(&frames), "{frames} frames to show a step");
}

#[test]
fn creatures_are_picked_anywhere_on_their_bodies() {
    let k = pup();
    let mut herd = Herd::default();
    let id = herd.spawn("pup", &k, Vec3::ZERO);
    for yaw in [0.0f32, 1.0, 2.5, 4.0] {
        let b = herd.bodies.get_mut(&id).unwrap();
        b.yaw = yaw;
        let b = &herd.bodies[&id];
        let nose = Quat::from_rotation_y(yaw) * Vec3::new(0.0, 0.85, -0.7);
        let side = Quat::from_rotation_y(yaw) * Vec3::X;
        // aimed down at its nose from above and in front
        let eye = nose + Vec3::new(0.0, 1.5, 0.0) - side * 0.01;
        assert!(b.ray(eye, Vec3::NEG_Y).is_some(), "its nose is part of it, facing {yaw}");
        // beside it, a hand's width off its flank, misses
        let flank = side * 0.5 + Vec3::Y * 2.0;
        assert!(b.ray(flank, Vec3::NEG_Y).is_none(), "beside it misses, facing {yaw}");
    }
}

#[test]
fn creatures_near_the_start_neither_hop_by_themselves_nor_float() {
    home();
    let lib = Library::load();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    // these only hop when someone rides, uses or hits them
    for id in ["pup", "woolly", "hedgehog", "mossback", "villagers"] {
        scripts.start(&lib.list[id], &mut herd).unwrap();
    }
    let start = crate::script::spot("start").unwrap();
    let ground = |v: &Voxels, p: Vec3| {
        let (x, z) = (p.x.floor() as i32, p.z.floor() as i32);
        let mut y = p.y.floor() as i32;
        while y > 0 && !crate::blocks::is_solid(v.get(x, y, z)) {
            y -= 1;
        }
        y as f32 + 1.0
    };
    let mut rng = Rng::new(1);
    // each body's creation, hops, frames on the ground, frames held up
    // with no foot on the ground, and whether it was on the ground last frame
    let mut seen: BTreeMap<u64, (String, u32, u32, u32, bool)> = BTreeMap::new();
    let dt = 1.0 / 60.0;
    for i in 0..(60.0 / dt) as usize {
        // a player walks round the start, so the pups follow
        let a = i as f32 * dt / 20.0 * std::f32::consts::TAU;
        let mut p = start + Vec3::new(a.cos() * 6.0, 0.0, a.sin() * 6.0);
        p.y = voxels.top(p.x.floor() as i32, p.z.floor() as i32) as f32 + 1.0;
        scripts.players = vec![PlayerInfo { id: 1, name: "Ken".into(), pos: p }];
        creatures::step(&mut herd, &voxels, dt, &mut rng);
        scripts.tick(&mut voxels, &mut herd, dt);
        for b in herd.bodies.values() {
            let s = seen.entry(b.id).or_insert((b.creation.clone(), 0, 0, 0, false));
            // (a body that walks into water floats up, which isn't a hop)
            let wet = voxels.at(b.pos.floor().as_ivec3()) == crate::blocks::WATER;
            if s.4 && !b.on_ground && b.vel.y > 0.0 && !wet {
                s.1 += 1;
            }
            if b.on_ground {
                s.2 += 1;
                // held up in the air: no leg (or, with none, not its middle)
                // over the block it stands on
                let turn = Quat::from_rotation_y(b.yaw);
                let mut feet: Vec<Vec3> = b.parts.iter().filter(|p| p.leg).map(|p| b.pos + turn * Vec3::new(p.at.x, 0.0, p.at.z)).collect();
                if feet.is_empty() {
                    feet.push(b.pos);
                }
                if feet.iter().all(|f| ground(&voxels, *f) < b.pos.y - 0.5) {
                    s.3 += 1;
                }
            }
            s.4 = b.on_ground;
        }
    }
    for (creation, hops, grounded, held_up, _) in seen.values() {
        assert_eq!(*hops, 0, "a {creation} hopped by itself");
        let held = *held_up as f32 / (*grounded).max(1) as f32;
        println!("{creation}: on the ground {grounded} frames, held up by the block beside it {:.1}% of them", held * 100.0);
        if creation == "pup" {
            assert!(held < 0.05, "a pup stood a block up in the air {:.0}% of the time", held * 100.0);
        }
    }
}

/// The climate's tint leaves the island and the lands near it exactly as
/// they were, and shifts grass and leaves further out.
#[test]
fn climate_tints_spare_the_island() {
    use crate::mesh::{climate_tint, leaf_tint, Tints};
    for seed in [crate::SEED, 7, 99_991] {
        for z in (-140..520).step_by(23) {
            for x in (-140..520).step_by(29) {
                let t = climate_tint(world::climate(seed, x as f32, z as f32));
                assert_eq!(t, Vec3::ONE, "tint at {x}, {z} with seed {seed}");
                assert_eq!(leaf_tint(t), Vec3::ONE);
            }
        }
        for k in [IVec2::ZERO, IVec2::new(5, 7), IVec2::new(-3, 14)] {
            let t = Tints::of(seed, k);
            for (dx, dz) in [(0.0, 0.0), (7.5, 31.0), (16.0, 16.0)] {
                assert_eq!(t.at(k.x as f32 * 32.0 + dx, k.y as f32 * 32.0 + dz), Vec3::ONE, "column {k}");
            }
        }
    }
    // far out, somewhere is yellower (warm and dry) and somewhere cooler
    let (mut dry, mut cold) = (false, false);
    for i in 0..60 {
        for j in 0..60 {
            let t = climate_tint(world::climate(crate::SEED, -9000.0 + i as f32 * 300.0, -9000.0 + j as f32 * 300.0));
            dry |= t.z < 0.85 && t.x > 1.05;
            cold |= t.x < 0.9 && t.z >= 0.95;
        }
    }
    assert!(dry && cold, "dry {dry}, cold {cold}");
}

/// The far land fills every column in reach that isn't drawn, with holes
/// where columns are, ground where the seed puts it, the sea over what's
/// under it, and the open sea on past.
#[test]
fn far_land_fills_what_isnt_drawn() {
    use crate::render::far::{Job, Spot, STEP};
    let seed = crate::SEED;
    let palette = crate::map::Palette::default();
    let at = Vec2::new(190.0, 190.0);
    let drawn: std::collections::HashSet<IVec2> = (4..8).flat_map(|z| (4..8).map(move |x| IVec2::new(x, z))).collect();
    let job = |spots| Job { seed, at, reach: 300.0, sea: 2000.0, drawn: drawn.clone(), spots, colours: crate::render::far::Colours::from_palette(&palette) };
    let built = job(Default::default()).build();
    let pos = |m: &Mesh| match m.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) => p.clone(),
        _ => vec![],
    };
    let land = pos(&built.land);
    assert!(!land.is_empty());
    // nothing inside a drawn column (its edges are shared with skirts)
    for p in &land {
        let k = IVec2::new((p[0] / 32.0).floor() as i32, (p[2] / 32.0).floor() as i32);
        let inside = p[0] % 32.0 != 0.0 && p[2] % 32.0 != 0.0;
        assert!(!(inside && drawn.contains(&k)), "far land at {p:?} in a drawn column");
    }
    // the ground where the seed puts it (the canopy over it where there are
    // trees), short of where it starts sinking toward the far end
    let mut matched = 0;
    for p in land.iter().filter(|p| Vec2::new(p[0], p[2]).distance(at) < 240.0 && p[0] as i32 % STEP == 0 && p[2] as i32 % STEP == 0) {
        let s = Spot::at(seed, p[0] as i32, p[2] as i32);
        if s.trees.0 <= 0.0 && (p[1] - s.ground).abs() < 0.01 {
            matched += 1;
        }
        assert!(p[1] >= s.ground - crate::render::far::SKIRT - 0.01, "far land at {p:?} under the ground at {}", s.ground);
    }
    assert!(matched > 20, "only {matched} points at the seed's ground");
    // the water: over the sea round the island, and on out past the land
    let water = pos(&built.water);
    assert!(water.iter().all(|p| (p[1] - (world::SEA as f32 + 0.88)).abs() < 1e-4));
    assert!(water.iter().any(|p| Vec2::new(p[0], p[2]).distance(at) > 1500.0), "the open sea goes on");
    // what was worked out is kept: a second go round the same spot needs nothing new
    let n = built.spots.len();
    let again = job(built.spots).build();
    assert_eq!(again.spots.len(), n);
}

/// Under water it's darker the deeper you go, and dark at night.
#[test]
fn under_water_darkens() {
    use crate::render::under_water_colour as c;
    assert!(c(1.0, 0.0).length() > c(1.0, 20.0).length());
    assert!(c(1.0, 0.0).length() > 4.0 * c(0.0, 0.0).length());
}

#[test]
fn chunks_know_which_faces_open_space_joins() {
    use crate::blocks::{AIR, STONE};
    use crate::mesh::cull::{connections, joins, ALL};
    let mut w = Voxels::empty(1);
    // high in the sky over the island, a chunk of stone with a tunnel
    // running east to west through it, and a closed room in its middle
    let c = IVec3::new(1, 3, 1);
    let o = c * 32;
    assert_eq!(connections(&w, c), ALL, "all air");
    for y in 0..32 {
        for z in 0..32 {
            for x in 0..32 {
                w.set(o + IVec3::new(x, y, z), STONE);
            }
        }
    }
    assert_eq!(connections(&w, c), 0, "solid right through");
    for x in 0..32 {
        w.set(o + IVec3::new(x, 5, 9), AIR);
    }
    for (x, y, z) in [(10, 20, 10), (11, 20, 10), (11, 21, 10)] {
        w.set(o + IVec3::new(x, y, z), AIR);
    }
    let j = connections(&w, c);
    assert!(joins(j, 0, 1) && joins(j, 1, 0), "the tunnel joins east and west");
    assert!(!joins(j, 2, 3) && !joins(j, 0, 2) && !joins(j, 4, 5), "nothing else: {j:b}");
}

#[test]
fn cave_culling_reaches_what_open_space_leads_to() {
    use crate::mesh::cull::{reached, ALL};
    // a column of chunks: sky from y 1 up, solid rock under it with a cave
    // in chunk y -2 that no tunnel reaches, and a shaft down from the
    // surface beside it at x 1
    let join = |c: IVec3| {
        if c.y >= 1 {
            ALL
        } else if c.x == 1 && c.z == 0 && c.y >= -3 {
            // the shaft: up and down only
            1 << (2 * 6 + 3) | 1 << (3 * 6 + 2)
        } else {
            0
        }
    };
    let shown = |c: IVec3| c.x.abs() <= 3 && c.z.abs() <= 3;
    let seen = reached(IVec3::new(0, 2, 0), shown, join);
    assert!(seen.contains(&IVec3::new(3, 1, -3)), "the open air all round");
    assert!(seen.contains(&IVec3::new(0, 0, 0)), "the ground under the camera");
    assert!(!seen.contains(&IVec3::new(0, -2, 0)), "a cave nothing leads to");
    assert!(seen.contains(&IVec3::new(1, -3, 0)), "the shaft's foot");
    assert!(!seen.contains(&IVec3::new(2, -3, 0)), "rock beside the shaft");
    // from inside the closed cave, only the chunks touching it
    let inside = reached(IVec3::new(0, -2, 0), shown, join);
    assert!(inside.contains(&IVec3::new(0, -1, 0)) && !inside.contains(&IVec3::new(0, 1, 0)), "rock walls the cave in");
    // never back toward the camera: up the shaft and over to a chunk
    // that's only open sideways, from below, isn't seen
    let seen_from_below = reached(IVec3::new(1, -3, 0), shown, join);
    assert!(seen_from_below.contains(&IVec3::new(1, 2, 0)), "up the shaft to the sky");
    assert!(!seen_from_below.contains(&IVec3::new(3, 0, 0)), "not back down onto the ground past it");
}

#[test]
fn the_block_atlas_leaves_room_for_creations_blocks() {
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    // the base game's creations alone made more than 66 tiles fill it (#59);
    // they take about 190 now, and players' need 600 more
    assert!(atlas.room() >= 1000, "room for {} more tiles", atlas.room());
}

/// Storage's dispensers and Rails' powered rails take power from the
/// Circuits creation's blocks beside them, by name: their own tests can't
/// put down a lever (only the tested creation's blocks are there), so
/// these play with Circuits' blocks registered.
#[test]
fn dispensers_and_powered_rails_run_off_circuits() {
    home();
    let mut lib = Library::load().list;
    let circuits = lib.remove("circuits").expect("the base game has circuits");
    crate::made::register(&circuits.id, &circuits.manifest.blocks).unwrap();
    for (id, script) in [("storage", DISPENSERS), ("rails", POWERED_RAILS)] {
        let mut c = lib.remove(id).expect("a base creation");
        c.files.insert(crate::testing::FILE.into(), script.into());
        let report = crate::testing::run(&c, &world());
        println!("{}", report.text());
        assert!(report.passed(), "{}", report.text());
    }
}

/// The Deep Kitchen's recipe cards teach the Furnaces' cooking pot their
/// dishes (world 0.27: an item's `cook` and `card`): the pot offers one only
/// to a cook carrying its card, and cooks it from what `cook` says.
#[test]
fn deep_kitchen_cards_teach_the_cooking_pot() {
    use crate::blocks::by_name;
    home();
    let mut lib = Library::load().list;
    let furnace = lib.remove("furnace").expect("the base game has furnaces");
    let kitchen = lib.remove("deep-kitchen").expect("the base game has the deep kitchen");
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    // Ada up in the sky, so no kitchen opens round her
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(5.5, 120.0, 5.5) }];
    scripts.start(&furnace, &mut herd).unwrap();
    scripts.start(&kitchen, &mut herd).unwrap();
    let thing = |n: &str| crate::items::by_name(n).unwrap_or_else(|| panic!("a thing called {n}"));
    let (carrots, honey, card, dish) = (thing("Carrots"), thing("Honey"), thing("Honey carrots recipe"), thing("Honey carrots"));
    let pot = by_name("Cooking pot").unwrap();
    let at = IVec3::new(5, 60, 5);
    voxels.set(at, pot);
    voxels.set(at + IVec3::X, by_name("Campfire").unwrap());
    let asked = |scripts: &Scripts| scripts.shared.lock().unwrap().ui.panels.get(&7).and_then(|q| q.front().cloned());
    let dishes = |scripts: &mut Scripts, voxels: &mut Voxels, herd: &mut Herd| {
        if let Some(q) = asked(scripts) {
            scripts.answer(7, q.ask, None);
            run(scripts, voxels, herd, 0.2);
        }
        scripts.use_block(7, at, pot);
        run(scripts, voxels, herd, 0.2);
        asked(scripts).expect("the pot asks what to cook")
    };
    // without the card, no honey carrots
    scripts.carry(7, true, &[(carrots, 3), (honey, 1)], 0);
    let q = dishes(&mut scripts, &mut voxels, &mut herd);
    assert!(!q.choices.iter().any(|c| c.contains("Honey carrots")), "{:?}", q.choices);
    // with it, they're on the card, and cook from what they take
    scripts.carry(7, true, &[(carrots, 3), (honey, 1), (card, 1)], 0);
    let mut q = dishes(&mut scripts, &mut voxels, &mut herd);
    // the pot shows six dishes a page: turn pages till honey carrots come up
    for _ in 0..4 {
        if q.choices.iter().any(|c| c == "3 Honey carrots") {
            break;
        }
        scripts.answer(7, q.ask, Some(q.choices.len() as u32 - 1));
        run(&mut scripts, &mut voxels, &mut herd, 0.2);
        q = asked(&scripts).expect("the next page");
    }
    let i = q.choices.iter().position(|c| c == "3 Honey carrots").unwrap_or_else(|| panic!("honey carrots offered: {:?}", q.choices));
    assert!(q.text.contains("Honey carrots: 3 Carrots, Honey"), "{}", q.text);
    scripts.answer(7, q.ask, Some(i as u32));
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!((scripts.carried(7, dish), scripts.carried(7, carrots), scripts.carried(7, honey), scripts.carried(7, card)), (3, 0, 0, 1), "cooked, and the card kept");
    let q = asked(&scripts).expect("it asks again");
    assert!(q.text.starts_with("You cooked 3 Honey carrots."), "{}", q.text);
}

/// A lost workshop's vault opens on Circuits' power, with both creations
/// running: Circuits picks up the old wire the workshop laid (it never heard
/// it put down), Ada mends its two breaks with the wire from the tinker's
/// box and pulls the lever, and the vault door swings open for good.
#[test]
fn lost_workshops_open_with_circuits() {
    use crate::blocks::{by_name, AIR, STONE};
    home();
    let mut lib = Library::load().list;
    let circuits = lib.remove("circuits").expect("the base game has circuits");
    let workshop = lib.remove("lost-workshop").expect("the base game has lost workshops");
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&circuits, &mut herd).unwrap();
    scripts.start(&workshop, &mut herd).unwrap();
    let b = |n: &str| by_name(n).unwrap_or_else(|| panic!("a block called {n}"));
    let (wire, live, lever) = (b("Copper wire"), b("Live wire"), b("Lever"));
    // Ada in survival, in a little cave deep under the island, far from the Green
    let (x, y, z) = (world::GREEN.x as i32 + 140, -20, world::GREEN.z as i32 - 40);
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in 0..3 {
                voxels.set(IVec3::new(x + dx, y + dy, z + dz), AIR);
            }
            voxels.set(IVec3::new(x + dx, y - 1, z + dz), STONE);
        }
    }
    let mut ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5) };
    scripts.players = vec![ada.clone()];
    scripts.set_pockets(7, true, &[], 0, None);
    let shop = |scripts: &Scripts| {
        let sh = scripts.shared.lock().unwrap();
        sh.store.get("lost-workshop", "workshops").and_then(|l| l.get("#1").cloned())
    };
    for _ in 0..12 {
        if shop(&scripts).is_some_and(|w| w["built"] == serde_json::Value::Bool(true)) {
            break;
        }
        run(&mut scripts, &mut voxels, &mut herd, 1.0);
    }
    let w = shop(&scripts).expect("a workshop opened near Ada");
    assert_eq!(w["built"], serde_json::Value::Bool(true), "{w}");
    let v = &w["at"]["__vector"];
    let at = IVec3::new(v[0].as_f64().unwrap() as i32, v[1].as_f64().unwrap() as i32, v[2].as_f64().unwrap() as i32);
    let s = w["side"].as_i64().unwrap() as i32;
    let cell = |dx: i32, dy: i32, dz: i32| at + IVec3::new(dx, dy, dz);
    // the old wire from the lever to the door, broken in two places
    let mut line: Vec<IVec3> = (1..=3).rev().map(|dx| cell(dx * s, 0, 2)).collect();
    line.extend((-4..=2).rev().map(|dz| cell(0, 0, dz)));
    let breaks: Vec<IVec3> = line.iter().copied().filter(|c| voxels.at(*c) == AIR).collect();
    assert_eq!(breaks.len(), 2, "two breaks in {:?}", line.iter().map(|c| crate::blocks::block(voxels.at(*c)).name).collect::<Vec<_>>());
    assert!(line.iter().all(|c| [AIR, wire].contains(&voxels.at(*c))), "the rest is wire");
    assert_eq!(voxels.at(cell(4 * s, 0, 2)), lever, "the lever");
    let doors = [cell(0, 0, -5), cell(0, 1, -5)];
    assert!(doors.iter().all(|d| voxels.at(*d) == b("Vault door")), "shut");
    // pulling the lever with the wire broken does nothing to the vault
    ada.pos = (cell(3 * s, 0, 3)).as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    scripts.players = vec![ada.clone()];
    scripts.use_block(7, cell(4 * s, 0, 2), lever);
    run(&mut scripts, &mut voxels, &mut herd, 1.0);
    assert_eq!(voxels.at(line[0]), live, "the wire beside the lever is live");
    assert!(doors.iter().all(|d| voxels.at(*d) == b("Vault door")), "still shut");
    // the tinker's pot has wire to mend it
    scripts.use_block(7, cell(-3 * s, 1, 3), b("Clay pot"));
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert_eq!(scripts.carried(7, wire), 3, "three pieces of wire");
    assert_eq!(scripts.carried(7, crate::items::by_name("Tinker's goggles").unwrap()), 1, "and the goggles");
    let note = scripts.shared.lock().unwrap().ui.panels.get(&7).and_then(|q| q.front().cloned()).expect("a note in the pot");
    assert!(note.text.contains("pull the lever"), "{}", note.text);
    // Ada mends both breaks, and the lever's power reaches the door
    for c in &breaks {
        voxels.set(*c, wire);
        scripts.player_block(7, *c, AIR, wire);
        run(&mut scripts, &mut voxels, &mut herd, 0.2);
    }
    run(&mut scripts, &mut voxels, &mut herd, 1.0);
    assert!(line.iter().all(|c| voxels.at(*c) == live), "live right along");
    assert!(doors.iter().all(|d| voxels.at(*d) == AIR), "the vault door swings open");
    // and stays open when the power goes
    scripts.use_block(7, cell(4 * s, 0, 2), b("Pulled lever"));
    run(&mut scripts, &mut voxels, &mut herd, 1.0);
    assert_eq!(voxels.at(line[0]), wire, "the lever's off");
    assert!(doors.iter().all(|d| voxels.at(*d) == AIR), "open for good");
    assert_eq!(shop(&scripts).unwrap()["open"], serde_json::Value::Bool(true), "and kept open");
}

#[test]
fn the_gloams_stair_opens_behind_a_vaults_sanctum() {
    use crate::blocks::{block, by_name, AIR, STONE};
    home();
    let mut lib = Library::load().list;
    let vault = lib.remove("moonsilver-vault").expect("the base game has moonsilver vaults");
    let gloam = lib.remove("gloam").expect("the base game has the Gloam");
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&vault, &mut herd).unwrap();
    scripts.start(&gloam, &mut herd).unwrap();
    let b = |n: &str| by_name(n).unwrap_or_else(|| panic!("a block called {n}"));
    // Ada in creative (so no sentinels matter), in a cave far down, far from the Green
    let (x, y, z) = (world::GREEN.x as i32 + 150, -96, world::GREEN.z as i32 + 60);
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in 0..3 {
                voxels.set(IVec3::new(x + dx, y + dy, z + dz), AIR);
            }
            voxels.set(IVec3::new(x + dx, y - 1, z + dz), STONE);
        }
    }
    let mut ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5) };
    scripts.players = vec![ada.clone()];
    let kept = |scripts: &Scripts, creation: &str, key: &str| {
        let sh = scripts.shared.lock().unwrap();
        sh.store.get(creation, key).and_then(|l| l.get("#1").cloned())
    };
    let at = |w: &serde_json::Value| {
        let v = &w["at"]["__vector"];
        IVec3::new(v[0].as_f64().unwrap() as i32, v[1].as_f64().unwrap() as i32, v[2].as_f64().unwrap() as i32)
    };
    for _ in 0..12 {
        if kept(&scripts, "moonsilver-vault", "vaults").is_some_and(|w| w["built"] == serde_json::Value::Bool(true)) {
            break;
        }
        run(&mut scripts, &mut voxels, &mut herd, 1.0);
    }
    let w = kept(&scripts, "moonsilver-vault", "vaults").expect("a vault opened near Ada");
    let c = at(&w);
    assert!(kept(&scripts, "gloam", "hollows").is_none(), "no hollow before anyone's in the sanctum");
    // Ada steps into the sanctum, beside the coffer
    ada.pos = (c + IVec3::new(1, 0, -9)).as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    scripts.players = vec![ada.clone()];
    for _ in 0..20 {
        if kept(&scripts, "gloam", "hollows").is_some_and(|h| h["built"] == serde_json::Value::Bool(true)) {
            break;
        }
        run(&mut scripts, &mut voxels, &mut herd, 1.0);
    }
    let h = kept(&scripts, "gloam", "hollows").expect("a hollow behind the sanctum");
    assert_eq!(h["built"], serde_json::Value::Bool(true), "{h}");
    let name = |at: IVec3| block(voxels.at(at)).name;
    let altar = at(&h);
    assert_eq!(voxels.at(altar), b("Gloam altar"), "the altar in the hollow");
    assert_eq!(voxels.at(altar - IVec3::Y), b("Gloamstone"), "on a gloamstone floor");
    // through the sanctum's back wall, then down a stair going north
    let back = c + IVec3::new(0, 0, -12);
    assert!((0..3).all(|dy| voxels.at(back + IVec3::new(0, dy, 0)) == AIR), "the back wall gives way: {}", name(back));
    assert_eq!(name(back - IVec3::Y), "Moonstone", "keeping the sanctum's floor");
    let stairs = h["stairs"].as_i64().unwrap() as i32;
    assert!(stairs > 0, "a stair down");
    for j in 1..=stairs {
        let step = back + IVec3::new(0, -j, -j);
        assert!(name(step).ends_with("stairs"), "step {j} is {}", name(step));
        assert!((1..4).all(|dy| voxels.at(step + IVec3::new(0, dy, 0)) == AIR), "room over step {j}");
    }
    assert_eq!(altar.y, c.y - stairs, "the hollow's floor at the stair's foot");
    assert!(voxels.at(back + IVec3::new(0, -stairs, -stairs - 2)) == AIR, "and a level way into the hollow");
}

const DISPENSERS: &str = r##"
local test = require("@potluck/test@0.12")
local world = require("@potluck/world@0.15")
local store = require("@potluck/store@0.1")
local EAST, SOUTH = vector.create(1, 0, 0), vector.create(0, 0, 1)

local function held(at)
	return (store.get("boxes") or {})[math.floor(at.x) .. "," .. math.floor(at.y) .. "," .. math.floor(at.z)] or {}
end
local function put(p, at, thing)
	test.use_block(p, at)
	local q = test.asked(p)
	local j = table.find(q.choices, thing)
	test.answer(p, 20000 + ((j or 1) - 1) * 100 + 99 + 1)
end
-- a dispenser facing east, with a lever beside it, and the player near
local function dispenser(name, carrying)
	carrying.Dispenser = 1
	local p = test.player(name, { survival = true, carrying = carrying })
	local x, z = math.floor(p.position.x) + 2, math.floor(p.position.z)
	local d = vector.create(x, world.top(x, z) + 1, z)
	for _, c in { d, d + EAST, d + EAST * 2, d + SOUTH } do
		world.set_block(c, "Air")
	end
	test.place(p, d, "Dispenser", "east")
	test.move(p, d + vector.create(1.5, 0, 2.5))
	return p, d
end
local function pulse(lever)
	world.set_block(lever, "Pulled lever")
	test.wait(0.3)
	world.set_block(lever, "Lever")
	test.wait(0.3)
end

test.case("power gives out a thing at a time: a block is put down, the rest handed over", function()
	local p, d = dispenser("Ada", { Stone = 2, Bread = 1 })
	put(p, d, "Stone")
	put(p, d, "Bread")
	test.same(world.has(p, "Bread"), 0, "the bread's in")
	pulse(d + SOUTH)
	test.same(world.has(p, "Bread"), 1, "bread first, by name, handed over")
	pulse(d + SOUTH)
	test.same(world.block(d + EAST), "Stone", "a block put down in front")
	pulse(d + SOUTH)
	test.same(world.has(p, "Stone"), 1, "with no room in front, handed over")
	test.wait(2.1)
	test.same(next(held(d)), nil, "it's empty")
	test.check(test.heard("click") >= 3, "it clicks")
end)

test.case("a lit inverter facing it powers it, and it pours water and fills the bucket again", function()
	local p, d = dispenser("Bo", { ["Water bucket"] = 1 })
	put(p, d, "Water bucket")
	world.set_block(d - EAST, "Lit inverter", "east")
	test.wait(0.3)
	test.same(world.block(d + EAST), "Water", "poured")
	test.wait(2.1)
	test.same(held(d).Bucket, 1, "the bucket's kept")
	world.set_block(d - EAST, "Inverter", "east")
	test.wait(0.3)
	world.set_block(d - EAST, "Lit inverter", "east")
	test.wait(2.4)
	test.same(held(d)["Water bucket"], 1, "filled again from the water in front")
end)
"##;

const POWERED_RAILS: &str = r##"
local test = require("@potluck/test@0.7")
local world = require("@potluck/world@0.23")

local function floor()
	local g = world.spot("green")
	local x0, z0, y = math.floor(g.x) + 60, math.floor(g.z) - 12, 90
	for dz = 0, 23 do
		for dx = 0, 11 do
			world.set_block(vector.create(x0 + dx, y, z0 + dz), "Stone")
		end
		test.wait(0)
	end
	return vector.create(x0, y + 1, z0)
end
local function at(o, x, y, z)
	return o + vector.create(x, y, z)
end
local function cart_on(c, from)
	local p = test.player("Ada", { survival = true, carrying = { Cart = 1 }, at = from })
	test.place(p, c + vector.create(0, 1, 0), "Cart")
	test.wait(0.2)
	local list = world.creatures(test.kind("Cart"))
	test.same(#list, 1, "a cart")
	return p, list[1]
end
local function where(id)
	return (test.creature(id) :: any).position
end

test.case("a powered rail with live wire beside it sends a cart on fast", function()
	local o = floor()
	for z = 2, 22 do
		world.set_block(at(o, 4, 0, z), if z == 6 then "Powered rail" else "Rail", "north")
	end
	world.set_block(at(o, 5, 0, 6), "Live wire")
	local p, id = cart_on(at(o, 4, 0, 3), at(o, 4, 0, 1))
	test.ride(p, test.creature(id))
	test.press(p, "push")
	test.wait(0.2)
	test.release(p, "push")
	local before, after, last = 0, 0, where(id)
	for _ = 1, 40 do
		test.wait(0.1)
		local now = where(id)
		local speed = vector.magnitude(now - last) * 10
		if now.z < o.z + 6 then
			before = math.max(before, speed)
		elseif now.z > o.z + 9 then
			after = math.max(after, speed)
		end
		last = now
	end
	test.check(after > before + 2, "faster after it: " .. before .. " then " .. after)
end)

test.case("a cart resting on a powered rail sets off when power reaches it", function()
	local o = floor()
	for z = 2, 22 do
		world.set_block(at(o, 4, 0, z), if z == 12 then "Powered rail" else "Rail", "north")
	end
	local _, id = cart_on(at(o, 4, 0, 12), at(o, 6, 0, 12))
	test.wait(1)
	local rest = where(id)
	world.set_block(at(o, 5, 0, 12), "Pulled lever")
	test.wait(2)
	test.check(vector.magnitude(where(id) - rest) > 3, "it went: " .. tostring(where(id) - rest))
end)
"##;

/// Every base creation's blocks fit in the block atlas and a world's ids
/// for made blocks, with room to spare for players' own creations.
#[test]
fn the_base_games_blocks_leave_room_for_players_own() {
    home();
    let mut images = Assets::<Image>::default();
    let mut atlas = crate::textures::build(&mut images);
    let (mut ids, mut used) = (0, 0);
    for c in Library::load().list.values().filter(|c| c.origin == Origin::Base) {
        for (key, def) in crate::made::read_all(&c.manifest.blocks).unwrap() {
            ids += if def.turns { 4 } else { 1 };
            // a picture each, but faces with the same picture share, and a
            // block that turns has a top for each way it faces
            for i in (0..3).filter(|&i| def.same[i] == i) {
                for q in 0..if i == 0 && def.turns { 4 } else { 1 } {
                    let name: &'static str = Box::leak(format!("base/{}/{key}/{i}/{q}", c.id).into_boxed_str());
                    let f = &def.faces[i];
                    assert!(atlas.put(&mut images, name, &f.rgba, f.size, &f.glow).is_some(), "room in the atlas for {}'s {key}", c.id);
                    used += 1;
                }
            }
        }
    }
    let plain = vec![[200u8, 40, 40, 255]; 16 * 16];
    let mut left = 0;
    while atlas.put(&mut images, Box::leak(format!("test/spare{left}").into_boxed_str()), &plain, 16, &vec![false; 256]).is_some() {
        left += 1;
    }
    println!("the base game's own blocks take {ids} ids and {used} pictures, leaving {left} pictures");
    assert!(left >= 64, "room in the atlas for players' blocks: {left} pictures");
    assert!(ids <= 4096, "ids for players' blocks: the base game takes {ids} of {}", crate::blocks::MADE_BLOCKS);
}

/// Prints how full the block ids and the atlas are, so the next piece of
/// work can see how much room is left (run with `--nocapture`).
#[test]
fn ids_and_tiles_used_are_far_from_their_limits() {
    home();
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let (plain, glowing) = atlas.used();
    let game_blocks = crate::blocks::game_ids().count();
    let (mut ids, mut tiles, mut item_ids) = (0, 0, 0);
    for c in Library::load().list.values().filter(|c| c.origin == Origin::Base) {
        for (_, def) in crate::made::read_all(&c.manifest.blocks).unwrap() {
            ids += if def.turns { 4 } else { 1 };
            tiles += (0..3).filter(|&i| def.same[i] == i).count() + if def.turns { 3 } else { 0 };
        }
        item_ids += c.manifest.items.len();
    }
    let g = crate::textures::GRID;
    println!("block ids: the game's {game_blocks} of {} (to {}), creations' base game {ids} of {} ({} for all)", crate::blocks::GAME_BLOCKS, crate::blocks::FIRST_RESERVED, 4096, crate::blocks::MADE_BLOCKS);
    println!("items: the game's {} of {}, creations' base game {item_ids} of {}", crate::items::ITEMS.len(), crate::items::LAST_ITEM - crate::items::FIRST_ITEM, crate::items::MADE_ITEMS);
    println!("atlas {g} x {g} = {} tiles: the game's own {plain} plain and {glowing} glowing (two each), room for {} more plain; base creations' blocks want about {tiles}", g * g, atlas.room());
    assert!(game_blocks <= crate::blocks::GAME_BLOCKS && ids <= 4096 && item_ids <= 4096);
}

#[test]
fn glowing_ores_and_glowcaps_glow_a_little_without_lighting_anything() {
    use crate::blocks::*;
    use crate::mesh::{Detail, FAINT, GLOW};
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let quads = |b: BlockId| {
        let mut w = Voxels::empty(1);
        w.set(IVec3::new(4, 4, 4), b);
        let m = crate::mesh::mesh_chunk(&w, &atlas, IVec3::ZERO, crate::mesh::Cover::default(), Detail::Near);
        let rock = m.rock.into_mesh(true).count_vertices() / 4;
        let n: Vec<usize> = m.layers.into_iter().map(|l| l.into_mesh(false).count_vertices() / 4).collect();
        (n, rock)
    };
    // crystal and moonsilver show all six faces glowing, and the ray
    // tracer gets the same faces as plain rock
    for ore in [CRYSTAL_ORE, MOONSILVER_ORE] {
        let (n, rock) = quads(ore);
        assert_eq!((n[0], n[FAINT], n[GLOW], rock), (0, 6, 0, 6), "{}", block(ore).name);
    }
    // a glowcap's sheets glow, both ways round, and the tracer leaves them out
    let (n, rock) = quads(GLOWCAP);
    assert!(n[FAINT] >= 4 && n[3] == 0 && rock == 0, "{n:?} {rock}");
    // the other ores don't glow, and lanterns stay lamps
    let (n, rock) = quads(IRON_ORE);
    assert_eq!((n[0], n[FAINT], rock), (6, 0, 0));
    let (n, _) = quads(LANTERN);
    assert!(n[GLOW] > 0 && n[FAINT] == 0, "{n:?}");
}

#[test]
fn creations_lights_glow_in_a_layer_of_their_own() {
    use crate::mesh::{Detail, FAINT, GLOW, LAMP};
    let spec = |t: &str| -> serde_json::Value { serde_json::to_value(toml::from_str::<toml::Value>(t).unwrap()).unwrap() };
    let eight = "picture = [\"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\"]";
    let lit = format!("light = true\nglow = \"a\"\ncolors = {{ a = \"#ff3040\" }}\n{eight}");
    let blocks = [
        ("layer_cube".to_string(), spec(&lit)),
        ("layer_boxes".to_string(), spec(&format!("boxes = [[4, 0, 4, 12, 8, 12]]\n{lit}"))),
        // glows, but lights nothing
        ("layer_faint".to_string(), spec(&format!("glow = \"a\"\ncolors = {{ a = \"#ff3040\" }}\n{eight}"))),
    ]
    .into_iter()
    .collect();
    let ids = crate::made::register("test-lamp-layers", &blocks).unwrap();
    let mut images = Assets::<Image>::default();
    let mut atlas = crate::textures::build(&mut images);
    // draw their pictures in, as `made::draw` does, so the glowing ones glow
    for &id in &ids {
        for name in crate::blocks::block(id).faces {
            atlas.put(&mut images, name, &[[255, 48, 64, 255]; 64], 8, &[true; 64]).unwrap();
        }
    }
    let quads = |b: crate::blocks::BlockId| -> Vec<usize> {
        let mut w = Voxels::empty(1);
        w.set(IVec3::new(4, 4, 4), b);
        let m = crate::mesh::mesh_chunk(&w, &atlas, IVec3::ZERO, crate::mesh::Cover::default(), Detail::Near);
        m.layers.into_iter().map(|l| l.into_mesh(false).count_vertices() / 4).collect()
    };
    let by = |name: &str| ids[blocks.keys().position(|k| k == name).unwrap()];
    for name in ["layer_cube", "layer_boxes"] {
        let n = quads(by(name));
        assert_eq!((n[LAMP], n[GLOW], n[FAINT]), (6, 0, 0), "{name}: {n:?}");
        // and in hand its glow is that layer's
        let (plain, glow) = crate::mesh::model_alone(&atlas, Vec3::ZERO, by("layer_boxes"));
        assert!(plain.is_empty() && !glow.is_empty());
    }
    let n = quads(by("layer_faint"));
    assert_eq!((n[LAMP], n[FAINT]), (0, 6), "{n:?}");
    // the game's own lantern is still a flame
    let n = quads(crate::blocks::LANTERN);
    assert!(n[GLOW] > 0 && n[LAMP] == 0, "{n:?}");
}

/// The triangles of a mesh, as corners, each with the normal its corners
/// carry.
fn triangles(m: &Mesh) -> Vec<([Vec3; 3], Vec3)> {
    use bevy::mesh::VertexAttributeValues;
    let Some(VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no positions") };
    let Some(VertexAttributeValues::Float32x3(nrm)) = m.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!("no normals") };
    let idx: Vec<usize> = m.indices().unwrap().iter().collect();
    idx.chunks(3).map(|t| ([0, 1, 2].map(|k| Vec3::from(pos[t[k]])), Vec3::from(nrm[t[0]]))).collect()
}

#[test]
fn things_in_hand_are_cubes_or_cut_out_pictures_with_edges() {
    use crate::held;
    use crate::textures::Outline;
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    // a block is a cube, every face outward
    let cube = held::cube([[0.0, 0.0, 1.0, 1.0]; 3]);
    let tris = triangles(&cube);
    assert_eq!(tris.len(), 12);
    for ([a, b, c], n) in &tris {
        assert!((b - a).cross(c - a).dot(*n) > 0.0, "a cube's face turns in");
        assert!((a + b + c).dot(*n) > 0.0, "a cube's face is on the far side");
    }
    // a picture all filled is its front, its back and a strip along each
    // pixel of its edge, all facing out
    let full = Outline { n: 8, solid: vec![true; 64] };
    let tris = triangles(&held::sprite(&full, [0.0, 0.0, 1.0, 1.0]));
    assert_eq!(tris.len() / 2, 2 + 4 * 8);
    for ([a, b, c], n) in &tris {
        assert!((b - a).cross(c - a).dot(*n) > 0.0, "a picture's face turns in");
        let mid = (a + b + c) / 3.0;
        assert!(mid.x.abs() <= 0.5 && mid.y.abs() <= 0.5 && mid.z.abs() <= 0.5 / 8.0 + 1e-6);
    }
    // a tool's picture has an edge wherever a pixel that shows meets one
    // that doesn't
    let o = &atlas.outlines["pickaxe_iron"];
    let edges: usize = (0..o.n as i32)
        .flat_map(|y| (0..o.n as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| o.at(x, y))
        .map(|(x, y)| [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().filter(|(dx, dy)| !o.at(x + dx, y + dy)).count())
        .sum();
    assert!(edges > 20, "the iron pickaxe's picture is empty");
    let tris = triangles(&held::sprite(o, BlockAtlas::uv(atlas.tile("pickaxe_iron"))));
    assert_eq!(tris.len() / 2, 2 + edges);
}

use crate::textures::BlockAtlas;

#[test]
fn blocks_in_hand_are_cubes_tools_are_pictures_and_flames_glow() {
    use crate::held::{self, Making};
    use crate::items::by_name;
    use bevy::ecs::system::RunSystemOnce;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    // the chunks' own materials, as the game makes them
    let mut mats = Assets::<StandardMaterial>::default();
    let blocks = crate::render::make_materials(&atlas, &mut images, &mut mats, &mut Assets::default(), &mut Assets::default(), crate::render::Raytraced(false), crate::render::Tier::Medium);
    app.insert_resource(atlas).insert_resource(images).insert_resource(blocks).insert_resource(mats).init_resource::<held::HeldLooks>().init_resource::<creatures::PartMaterials>().init_resource::<Assets<Mesh>>();
    let looks = app
        .world_mut()
        .run_system_once(|mut m: Making| ["Stone", "Iron pickaxe", "Torch", "Crystal ore", "Planks"].map(|n| (m.look(by_name(n).unwrap()), m.look(by_name(n).unwrap()))))
        .unwrap();
    let mats = app.world().resource::<Assets<StandardMaterial>>();
    let glows = |l: &held::Look| l.parts.iter().any(|(_, m)| mats.get(m).unwrap().emissive != LinearRgba::BLACK);
    let [stone, pick, torch, crystal, planks] = looks.map(|(a, b)| {
        let (a, b) = (a.unwrap(), b.unwrap());
        // made once
        assert_eq!(a.parts[0].0, b.parts[0].0);
        a
    });
    assert!(stone.cube && planks.cube && crystal.cube && torch.cube, "blocks and models are themselves");
    assert!(!pick.cube, "a tool is its picture");
    // a torch is its stick and its glowing flame
    assert_eq!(torch.parts.len(), 2);
    assert!(glows(&torch) && glows(&crystal) && !glows(&stone) && !glows(&pick));
    // a picture shows both sides
    assert!(mats.get(&pick.parts[0].1).unwrap().double_sided && mats.get(&stone.parts[0].1).unwrap().cull_mode.is_some());
    // held up in the air, nothing in hand takes the sky light the chunks' corners do
    assert!([&stone, &pick, &torch].iter().flat_map(|l| &l.parts).all(|(_, m)| mats.get(m).unwrap().occlusion_texture.is_none()));
    assert!(app.world_mut().run_system_once(|mut m: Making| m.look(0).is_none()).unwrap());
    // up at the eye a flame lights its own stick and burns no brighter
    // than the eye can take; anything else is drawn as in a hand
    let (torch_view, pick_view) = (torch.clone(), pick.clone());
    let (seen, plain) = app.world_mut().run_system_once(move |mut m: Making| (m.for_view(&torch_view), m.for_view(&pick_view))).unwrap();
    let mats = app.world().resource::<Assets<StandardMaterial>>();
    assert_eq!(plain.parts, pick.parts);
    let bright = |l: &held::Look| l.parts.iter().map(|(_, m)| mats.get(m).unwrap().emissive.red).fold(0.0, f32::max);
    assert!(bright(&seen) < bright(&torch), "the flame at the eye is dimmed");
    let stick = |l: &held::Look| l.parts.iter().map(|(_, m)| mats.get(m).unwrap()).find(|m| m.emissive_texture.as_ref() != Some(&app.world().resource::<crate::textures::BlockAtlas>().glow)).cloned();
    assert_eq!(stick(&torch).unwrap().emissive, LinearRgba::BLACK);
    assert!(stick(&seen).unwrap().emissive.red > 0.0, "the stick is lit by its flame");
}

#[test]
fn a_flame_in_hand_lights_the_way_and_people_hold_things_in_their_right_hand() {
    use crate::held::{self, HandLight, Holds, InHand};
    use crate::items::{by_name, Slot};
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let mut images = Assets::<Image>::default();
    let torch = by_name("Torch").unwrap();
    let pick = by_name("Iron pickaxe").unwrap();
    let mut me = crate::player::Me::default();
    me.slot = 0;
    me.pockets.0[0] = Slot { thing: torch, count: 1 };
    app.insert_resource(crate::textures::build(&mut images))
        .insert_resource(images)
        .insert_resource(me)
        .insert_resource(crate::settings::Settings { survival: true, ..Default::default() })
        .init_resource::<crate::render::Clock>()
        .init_resource::<crate::render::Eye>()
        .init_resource::<held::HeldLooks>()
        .init_resource::<creatures::PartMaterials>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update, (held::hand_light, (creatures::people, held::hands).chain()));
    let body = app.world_mut().spawn((Transform::default(), Visibility::default(), creatures::Person::new(&crate::skins::LOOKS[0]), Holds(pick))).id();
    for _ in 0..3 {
        app.update();
    }
    let lights = |app: &mut App| app.world_mut().query::<&HandLight>().iter(app.world()).count();
    assert_eq!(lights(&mut app), 1, "a torch in hand gives light");
    // the pickaxe is in the person's right hand, and only there
    let held: Vec<(Entity, Thing)> = app.world_mut().query::<(Entity, &InHand)>().iter(app.world()).map(|(e, h)| (e, h.0)).collect();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].1, pick);
    let hand = app.world().get::<ChildOf>(held[0].0).unwrap().parent();
    let part = app.world().get::<creatures::PartView>(hand).unwrap();
    assert!(app.world().get::<creatures::Person>(body).unwrap().is_right_hand(part));
    // putting the torch away puts its light out; emptying a hand empties it
    app.world_mut().resource_mut::<crate::player::Me>().pockets.0[0] = Slot { thing: by_name("Stone").unwrap(), count: 1 };
    app.world_mut().get_mut::<Holds>(body).unwrap().0 = 0;
    for _ in 0..2 {
        app.update();
    }
    assert_eq!(lights(&mut app), 0);
    assert_eq!(app.world_mut().query::<&InHand>().iter(app.world()).count(), 0);
}

use crate::items::Thing;

#[test]
fn flames_have_stand_ins_for_the_ray_tracer_and_caves_keep_the_sky_haze_out() {
    use crate::blocks::*;
    use crate::mesh::Detail;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::pbr::AtmosphereSettings;
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let mut w = Voxels::empty(1);
    w.set(IVec3::new(4, 4, 4), LANTERN);
    w.set(IVec3::new(8, 4, 4), TORCH);
    w.set(IVec3::new(8, 5, 4), STONE);
    w.set(IVec3::new(12, 4, 4), STONE);
    let m = crate::mesh::mesh_chunk(&w, &atlas, IVec3::ZERO, crate::mesh::Cover::default(), Detail::Near);
    let tris = triangles(&m.lamps.into_mesh(true));
    // a box each, facing out, inside its own block
    assert_eq!(tris.len(), 2 * 12);
    for ([a, b, c], n) in &tris {
        assert!((b - a).cross(c - a).dot(*n) > 0.0, "a stand-in's face turns in");
        let mid = (a + b + c) / 3.0;
        let block = mid.floor().as_ivec3();
        assert!(matches!(w.get(block.x, block.y, block.z), LANTERN | TORCH), "a stand-in pokes out of its block at {mid}");
    }
    // deep underground the sky's haze is spread too far to fall in the cave
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<crate::render::Eye>();
    let cam = app.world_mut().spawn((crate::player::MainCamera, AtmosphereSettings::default())).id();
    let far = |app: &mut App| app.world().get::<AtmosphereSettings>(cam).unwrap().aerial_view_lut_max_distance;
    app.world_mut().run_system_once(crate::render::cave_air).unwrap();
    assert_eq!(far(&mut app), AtmosphereSettings::default().aerial_view_lut_max_distance);
    app.world_mut().resource_mut::<crate::render::Eye>().below = 1.0;
    app.world_mut().run_system_once(crate::render::cave_air).unwrap();
    assert!(far(&mut app) > 500.0 * AtmosphereSettings::default().aerial_view_lut_max_distance);
}

/// sky 0.1: what creations say of the weather reaches the host and every
/// game, lightning is heard by every creation, and each game eases into
/// the weather and glows softly at a strike (never with Reduce flashing).
#[test]
fn the_sky_eases_in_everywhere_and_lightning_glows_softly() {
    use crate::net::{decode, frame_msg, Event, Msg};
    use crate::sky::{Kind, Season, Sky, Thunder, Weather, GLOW_FOR};
    use crate::transport::Wire;
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    // one creation makes a storm, another hears where it strikes
    let maker = r#"
local sky = require("@potluck/sky@0.1")
local world = require("@potluck/world")
sky.set_weather("storm", { strength = 0.8, wind = vector.create(30, 0, 0), over = 10 })
sky.set_season("autumn", 0.25)
world.after(0.2, function() assert(sky.strike(vector.create(5, 60, 5))) end)
"#;
    let hearer = r#"
local sky = require("@potluck/sky@0.1")
local world = require("@potluck/world")
sky.on("strike", function(at) print("struck " .. at.x .. " " .. at.y .. " " .. at.z) end)
"#;
    scripts.start(&creation(maker), &mut herd).unwrap();
    let mut other = creation(hearer);
    other.id = "hearer".into();
    scripts.start(&other, &mut herd).unwrap();
    let sky = scripts.sky_changes().expect("the sky changed");
    assert_eq!((sky.kind, sky.season, sky.progress, sky.over), (Kind::Storm, Season::Autumn, 0.25, 10.0));
    assert!((sky.strength - 0.8).abs() < 1e-6 && (Vec2::from(sky.wind).length() - crate::sky::MAX_WIND).abs() < 1e-4, "the wind's as strong as it gets: {sky:?}");
    assert_eq!(scripts.sky_changes(), None, "said once");
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    assert_eq!(scripts.vms["test"].error, None, "{:?}", scripts.vms["test"].log);
    assert!(scripts.vms["hearer"].log.iter().any(|l| l == "struck 5 60 5"), "{:?}", scripts.vms["hearer"].log);
    assert_eq!(scripts.strike_changes(), vec![Vec3::new(5.0, 60.0, 5.0)], "for every game");
    assert!(scripts.strike_changes().is_empty());

    // what goes between devices, tidied when it comes in
    for m in [Msg::Sky(sky), Msg::Strike([5.0, 60.0, 5.0])] {
        let Some(Event::Msg(_, back)) = decode(Wire::Data(1, frame_msg(&m))) else { panic!("didn't decode") };
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&m).unwrap());
    }
    let wild = Sky { strength: f32::NAN, wind: [1e9, -1e9], over: -3.0, progress: 7.0, ..sky }.tidy();
    assert_eq!((wild.strength, wild.over, wild.progress), (0.0, 0.0, 1.0));
    assert!(Vec2::from(wild.wind).length() <= crate::sky::MAX_WIND + 1e-4);

    // a game eases into it: nothing all at once
    let mut w = Weather::default();
    w.take(Sky::default());
    assert!(!w.fresh && w.rain == 0.0, "a new world starts as it is");
    w.take(sky);
    w.step(1.0);
    assert!(w.rain > 0.0 && w.rain < 0.2 && w.cloud < 0.2, "a second in: {w:?}");
    for _ in 0..12 {
        w.step(1.0);
    }
    let [rain, _, _, cloud, storm] = Weather::targets(&sky);
    assert!((w.rain - rain).abs() < 1e-4 && (w.cloud - cloud).abs() < 1e-4 && (w.storm - storm).abs() < 1e-4, "there after `over`: {w:?}");
    assert!(w.autumn > 0.0 && w.autumn < 0.2, "the leaves turn slowly: {}", w.autumn);
    // and joining a world, it's there at once
    let mut joined = Weather { fresh: true, ..default() };
    joined.take(sky);
    assert_eq!((joined.rain, joined.storm), (rain, storm));
    // the land never jumps from one season to the next
    let at = |season, progress| Weather::season_targets(&Sky { season, progress, ..default() });
    for (a, b) in [(Season::Spring, Season::Summer), (Season::Summer, Season::Autumn), (Season::Autumn, Season::Winter), (Season::Winter, Season::Spring)] {
        let (end, start) = (at(a, 1.0), at(b, 0.0));
        assert!((end.0 - start.0).abs() < 1e-6 && (end.1 - start.1).abs() < 1e-6, "{a:?} to {b:?}: {end:?} then {start:?}");
    }
    assert_eq!(at(Season::Winter, 0.5), (0.0, 1.0), "deep in winter, snow and no leaves turning");
    assert_eq!(at(Season::Autumn, 0.5), (1.0, 0.0));

    // lightning: a soft swell and fade, never a flash, and none at all
    // with Reduce flashing on; thunder after, by how far it was
    let mut thunder = Thunder::default();
    crate::sky::strike(&mut w, &mut thunder, Vec3::new(0.0, 60.0, 0.0), Some(Vec3::new(340.0, 60.0, 0.0)));
    assert!(w.glow(false) == 0.0 && w.glow(true) == 0.0);
    let mut last = 0.0;
    let mut most = 0.0f32;
    for i in 1..=40 {
        w.step(0.05);
        let g = w.glow(false);
        assert!((g - last).abs() <= 0.5 * 0.05 / 0.15 + 1e-4, "no sudden change at {i}: {last} to {g}");
        assert_eq!(w.glow(true), 0.0, "never with Reduce flashing");
        most = most.max(g);
        last = g;
    }
    assert!(most > 0.4 && most <= 0.5, "a soft brightening: {most}");
    w.step(GLOW_FOR);
    assert!(w.strikes.is_empty() && w.glow(false) == 0.0, "and gone");
    assert_eq!(thunder.0.len(), 1);
    assert!((thunder.0[0].0 - 1.0).abs() < 1e-4, "heard a second later from 340 blocks: {:?}", thunder.0);
}

const PANTRY_TOML: &str = r##"
name = "Pantry"
by = "Tests"
kind = "mod"
main = "main.luau"

[items.plum_jam]
kind = "food"
food = 7
says = "You ate some plum jam. Sweet!"
colors = { a = "#803060" }
picture = ["aaaaaaaa", "aaaaaaaa", "aaaaaaaa", "aaaaaaaa", "aaaaaaaa", "aaaaaaaa", "aaaaaaaa", "aaaaaaaa"]

[items.felt_hat]
kind = "armor"
slot = "head"
guard = 4
warm = true
colors = { a = "#605040" }
picture = ["........", "..aaaa..", ".aaaaaa.", ".aaaaaa.", "aaaaaaaa", "aaaaaaaa", "........", "........"]

[items.club]
kind = "weapon"
power = 7
relic = "A club from the first days of the island."
colors = { a = "#806040" }
picture = ["......aa", ".....aaa", "....aaa.", "...aaa..", "..aaa...", ".aa.....", "aa......", "a......."]

[items.flint_pick]
name = "Flint pick"
kind = "tool"
digs = { hard = 3, level = 2 }
recipe = { Flint = 2, Planks = 1 }
colors = { a = "#404048", b = "#806040" }
picture = ["aaaaaa..", "......a.", "....b..a", "...b...a", "..b.....", ".b......", "b.......", "........"]
"##;

/// world 0.25: creations make items of their own, which Hunger eats, Armor
/// wears, the Workbench makes and tools dig with, and guests take as the
/// host gave them; 0.26 lets one be a relic, and 0.27 a dish a cooking
/// pot cooks, for a cook with its card.
#[test]
fn creations_make_items_of_their_own() {
    use crate::items::{self, FIRST_MADE_ITEM};
    use crate::made::items as made;
    home();
    let spec = |t: &str| -> serde_json::Value { serde_json::to_value(toml::from_str::<toml::Value>(t).unwrap()).unwrap() };
    let pic = "colors = { a = \"#fff\" }\npicture = [\"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\", \"aaaaaaaa\"]";
    // what's wrong is said plainly
    for (bad, says) in [
        (format!("kind = \"gadget\"\n{pic}"), "kind is one of"),
        (format!("name = \"Iron sword\"\n{pic}"), "has something called Iron sword"),
        (format!("name = \"Stone\"\n{pic}"), "has something called Stone"),
        (format!("kind = \"armor\"\n{pic}"), "needs a slot"),
        (format!("kind = \"armor\"\nslot = \"tail\"\n{pic}"), "needs a slot"),
        (format!("food = 4\n{pic}"), "food is for an item of kind = \"food\""),
        (format!("kind = \"weapon\"\npower = 50\n{pic}"), "power is"),
        (format!("kind = \"tool\"\ndigs = {{ metal = 2 }}\n{pic}"), "digs knows"),
        (format!("recipe = {{}}\n{pic}"), "recipe is"),
        (format!("makes = 2\n{pic}"), "give it a recipe or a cook too"),
        (format!("cook = {{}}\n{pic}"), "cook is"),
        (format!("cook = {{ Wheat = 0 }}\n{pic}"), "cook"),
        (format!("card = \"Jam card\"\n{pic}"), "give it a cook too"),
        (format!("cook = {{ Berries = 2 }}\ncard = \"{}\"\n{pic}", "long ".repeat(6)), "card is"),
        (format!("recipe = {{ Coal = 0.5 }}\n{pic}"), "recipe"),
        (format!("smell = \"sweet\"\n{pic}"), "there's no smell for an item"),
        ("colors = { a = \"#fff\" }".to_string(), "needs a picture"),
        (format!("relic = 3\n{pic}"), "relic is its story"),
        (format!("relic = \"{}\"\n{pic}", "old ".repeat(60)), "relic is its story"),
    ] {
        let e = made::read("thing", &spec(&bad)).err().unwrap_or_else(|| panic!("{bad} should be refused"));
        assert!(e.contains(says), "{bad}: {e}");
    }
    let def = made::read("lamp_oil", &spec(pic)).unwrap();
    assert!(made::read("jam", &spec(&format!("kind = \"food\"\ncook = {{ Berries = 2, Honey = 1 }}\nmakes = 2\ncard = \"Jam recipe\"\n{pic}"))).is_ok(), "a dish for the pot, with its card (world 0.27)");
    assert_eq!((def.name.as_str(), def.kind, def.stack), ("Lamp oil", "material", items::BLOCK_STACK));
    assert_eq!(made::read("shiv", &spec(&format!("kind = \"weapon\"\n{pic}"))).unwrap().stack, 1, "a weapon stacks one to a slot");

    // a creation's items get ids from FIRST_MADE_ITEM up, and keep them
    let code = r#"local world = require("@potluck/world@0.25")
local jam = world.item("Plum jam")
print(jam and jam.kind, jam and jam.food, jam and jam.by)
local pick = world.item("Iron pickaxe")
print(pick and pick.by, tostring(world.item("Stone") == nil), #world.items())"#;
    let mut c = creation(code);
    c.id = "test-pantry".into();
    c.manifest = toml::from_str(PANTRY_TOML).unwrap();
    let ids = made::register(&c.id, &c.manifest.items).unwrap();
    assert!(ids.iter().all(|&id| id >= FIRST_MADE_ITEM), "{ids:?}");
    assert_eq!(made::register(&c.id, &c.manifest.items).unwrap(), ids, "the same ids the second time");
    let (club, hat, pick, jam) = (ids[0], ids[1], ids[2], ids[3]);
    assert_eq!(items::by_name("plum jam"), Some(jam));
    assert_eq!(items::by_name("Flint pick"), Some(pick));
    assert_eq!(items::name(hat), "Felt hat");
    assert_eq!(items::icon(jam), "test-pantry/plum_jam/item");
    assert_eq!((items::stack(jam), items::stack(club)), (items::BLOCK_STACK, 1));
    assert!(items::carriable(club) && items::is_item(club));
    let (info, kind) = made::info(hat).unwrap();
    assert_eq!(kind, "armor");
    assert_eq!((info["slot"].as_str(), info["guard"].as_f64(), info["by"].as_str()), (Some("head"), Some(4.0), Some("test-pantry")));
    assert!(info.get("picture").is_none(), "its picture is the game's to draw");
    assert_eq!(made::info(club).unwrap().0["relic"].as_str(), Some("A club from the first days of the island."), "a relic's story (world 0.26)");

    // its code reads them as soon as it starts, and its tools dig
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    scripts.start(&c, &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.1);
    let vm = &scripts.vms["test-pantry"];
    assert_eq!(vm.error, None, "{:?}", vm.log);
    assert!(vm.log.iter().any(|l| l == "food 7 test-pantry"), "{:?}", vm.log);
    assert!(vm.log.iter().any(|l| l.starts_with("game true ") && !l.ends_with(" 0")), "{:?}", vm.log);
    let digs = scripts.digging().into_iter().find(|d| d.0 == pick).map(|d| d.1).expect("the pick digs");
    assert_eq!((digs.speeds[1], digs.level), (3.0, 2));

    // Hunger eats made food, the most filling first
    let lib = Library::load();
    let mut hunger = lib.list["hunger"].clone();
    hunger.knobs.insert("idle".into(), KnobValue::Number(5.0));
    let carrots = crate::blocks::by_name("Carrots").unwrap();
    scripts.carry(7, true, &[(jam, 1), (carrots.into(), 1), (hat, 1), (items::by_name("Flint").unwrap(), 2), (crate::blocks::PLANKS.into(), 1)], 0);
    scripts.start(&hunger, &mut herd).unwrap();
    // until it's hungry enough to have room (nothing is eaten for you)
    run(&mut scripts, &mut voxels, &mut herd, 200.0);
    assert_eq!(
        (scripts.carried(7, jam), scripts.carried(7, carrots)),
        (1, 1),
        "still all there"
    );
    scripts.set_held(7, jam);
    scripts.use_item(7, Vec3::NEG_Z);
    run(&mut scripts, &mut voxels, &mut herd, 0.5);
    assert_eq!(
        (scripts.carried(7, jam), scripts.carried(7, carrots)),
        (0, 1),
        "the jam eaten"
    );
    let ate = scripts
        .shared
        .lock()
        .unwrap()
        .ui
        .pieces
        .get(&(Some(7), "hunger".into(), "ate".into()))
        .map(|p| p.text.clone());
    assert_eq!(ate.as_deref(), Some("You ate some plum jam. Sweet!"));

    // Armor wears made armor by its slot and guard, and draws it on them
    scripts.start(&lib.list["armor"], &mut herd).unwrap();
    scripts.set_held(7, hat);
    scripts.use_item(7, Vec3::Y);
    run(&mut scripts, &mut voxels, &mut herd, 0.6);
    assert_eq!(scripts.carried(7, hat), 0, "it's on");
    let sh = scripts.shared.lock().unwrap();
    let g = sh.guard.get(&(7, "armor".to_string())).copied();
    assert!(g.is_some_and(|g| (g - (1.0 - 4.0 * 0.035)).abs() < 1e-4), "{g:?}");
    assert_eq!(sh.worn.get(&7).map(|w| w[0]), Some(hat));
    drop(sh);

    // the Workbench makes what has a recipe, from its layout on the grid
    scripts.start(&lib.list["workbench"], &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.1);
    let i = (0..crate::recipes::MAX_ROWS).map_while(|i| crate::recipes::get("workbench", "Table", i).map(|r| (i, r))).find(|(_, r)| r.give == "Flint pick").map(|(i, _)| i).expect("the Flint pick is on the bench");
    let row = crate::recipes::get("workbench", "Table", i).unwrap();
    let found = crate::recipes::matches(3, &crate::recipes::laid_out(&row));
    let m = found.iter().find(|m| m.index == i).expect("it's made from its layout");
    scripts.craft_grid(7, "workbench", "Table", i, m.used.clone(), 1);
    run(&mut scripts, &mut voxels, &mut herd, 0.2);
    assert_eq!(scripts.carried(7, pick), 1, "made");
    assert_eq!(scripts.carried(7, items::by_name("Flint").unwrap()), 0);
    for id in ["hunger", "armor", "workbench", "test-pantry"] {
        assert_eq!(scripts.vms[id].error, None, "{id}: {:?}", scripts.vms[id].log);
    }

    // a guest takes the host's ids as they are
    let mut guest = made::table().into_iter().find(|e| e.id == jam).unwrap();
    let to = (FIRST_MADE_ITEM..FIRST_MADE_ITEM + items::MADE_ITEMS as items::Thing).rev().find(|&t| items::made_item(t).is_none()).unwrap();
    guest.id = to;
    let before = made::generation();
    made::adopt(&[guest]);
    assert!(made::generation() > before);
    assert!(items::made_item(jam).is_none(), "the old place is free again");
    assert_eq!(items::by_name("Plum jam"), Some(to));
    assert!(made::names().contains(&"Plum jam"));
}

#[test]
fn players_hear_what_others_hold_and_wear_and_what_they_wear_only_when_it_changes() {
    use crate::items::by_name;
    use crate::net::{news_for, Msg, PlayerSnap, Seen};
    let herd = Herd::default();
    let (pick, helmet, shield) = (by_name("Iron pickaxe").unwrap(), by_name("Iron helmet").unwrap(), by_name("Shield").unwrap());
    let friend = |held: Thing, worn: [Thing; 5]| PlayerSnap { id: 2, name: "Ada".into(), pos: [3.0, 10.0, 0.0], yaw: 0.0, held: Some(held), worn: Some(worn), skin: None, swings: Some(0), sneak: None, pieces: None, tag: None };
    let mut seen = Seen::default();
    let people = |msgs: Vec<Msg>| msgs.into_iter().find_map(|m| if let Msg::People { list, gone, wear } = m { Some((list, gone, wear)) } else { None });
    let mut hear = |seen: &mut Seen, everyone: &[PlayerSnap], wear: [Thing; 5]| people(news_for(1, Vec3::new(0.0, 10.0, 0.0), wear, seen, everyone, &[], &herd));
    // coming into view, everything about them goes
    let (list, _, wear) = hear(&mut seen, &[friend(pick, [helmet, 0, 0, 0, shield])], [0; 5]).unwrap();
    assert_eq!(list, vec![friend(pick, [helmet, 0, 0, 0, shield])]);
    assert_eq!(wear, None, "you wear nothing, as you were told");
    // nothing changed, nothing goes
    assert!(hear(&mut seen, &[friend(pick, [helmet, 0, 0, 0, shield])], [0; 5]).is_none());
    // putting the pickaxe away sends only that
    let (list, ..) = hear(&mut seen, &[friend(0, [helmet, 0, 0, 0, shield])], [0; 5]).unwrap();
    assert_eq!((list[0].held, list[0].worn, list[0].name.as_str()), (Some(0), None, ""));
    // taking the helmet off sends only what they wear
    let (list, ..) = hear(&mut seen, &[friend(0, [0, 0, 0, 0, shield])], [0; 5]).unwrap();
    assert_eq!((list[0].held, list[0].worn), (None, Some([0, 0, 0, 0, shield])));
    // and what you wear yourself goes when it changes, once
    let (list, _, wear) = hear(&mut seen, &[friend(0, [0, 0, 0, 0, shield])], [helmet, 0, 0, 0, 0]).unwrap();
    assert!(list.is_empty());
    assert_eq!(wear, Some([helmet, 0, 0, 0, 0]));
    assert!(hear(&mut seen, &[friend(0, [0, 0, 0, 0, shield])], [helmet, 0, 0, 0, 0]).is_none());
    // an unchanged hand and armor aren't sent at all
    let snap = PlayerSnap { held: None, worn: None, ..friend(0, [0; 5]) };
    let json = serde_json::to_string(&snap).unwrap();
    assert!(!json.contains("held") && !json.contains("worn"), "{json}");
}

#[test]
fn armor_hangs_on_the_parts_it_covers_and_comes_off_again() {
    use crate::items::by_name;
    use crate::worn::{self, Piece, Stuff, Wears};
    // every piece of armor is made of something, and the shield of boards
    let item = |old: u16| crate::items::FIRST_ITEM + (old - 256);
    for t in (item(303)..=item(318)).chain(item(346)..=item(349)) {
        assert!(Stuff::of(t).is_some_and(|s| s != Stuff::Wood), "{}", crate::items::name(t));
    }
    assert_eq!(Stuff::of(by_name("Shield").unwrap()), Some(Stuff::Wood));
    assert_eq!(Stuff::of(by_name("Iron pickaxe").unwrap()), None);
    assert_eq!(Stuff::of(by_name("Stone").unwrap()), None);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<creatures::PartMaterials>()
        .init_resource::<worn::WornLooks>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update, (creatures::people, worn::wear).chain());
    let iron = ["Iron helmet", "Iron coat", "Iron leggings", "Iron boots", "Shield"].map(|n| by_name(n).unwrap());
    let body = app.world_mut().spawn((Transform::default(), Visibility::default(), creatures::Person::new(&crate::skins::LOOKS[0]), Wears(iron))).id();
    for _ in 0..3 {
        app.update();
    }
    // each piece hangs on the parts it covers, so it swings with them
    let on = |app: &mut App| {
        let pieces: Vec<(Entity, Thing)> = app.world_mut().query::<(Entity, &Piece)>().iter(app.world()).map(|(e, p)| (e, p.0)).collect();
        let mut on: Vec<(String, Thing)> = pieces
            .iter()
            .map(|(e, t)| {
                let part = app.world().get::<ChildOf>(*e).unwrap().parent();
                let view = app.world().get::<creatures::PartView>(part).unwrap();
                (app.world().get::<creatures::Person>(body).unwrap().part(view).unwrap().name.clone(), *t)
            })
            .collect();
        on.sort();
        on.dedup();
        on
    };
    let [helmet, coat, leggings, boots, shield] = iron;
    assert_eq!(
        on(&mut app),
        {
            let mut want = vec![
                ("face".to_string(), helmet),
                ("shirt cloth".to_string(), coat),
                ("sleeve cloth".to_string(), coat),
                ("leg cloth".to_string(), leggings),
                ("leg cloth".to_string(), boots),
                ("hand".to_string(), shield),
            ];
            want.sort();
            want
        }
    );
    // a piece is bigger than what it covers
    let world = app.world_mut();
    let sizes: Vec<Vec3> = world.query::<(&Mesh3d, &Piece)>().iter(world).filter(|(_, p)| p.0 == coat).map(|(m, _)| m.0.clone()).collect::<Vec<_>>().iter().map(|m| {
        let mesh = world.resource::<Assets<Mesh>>().get(m).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("a piece has positions") };
        let (lo, hi) = ps.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(Vec3::from_array(*p)), hi.max(Vec3::from_array(*p))));
        hi - lo
    }).collect();
    assert!(sizes.iter().any(|s| s.x > 0.54 && s.z > 0.3), "the coat goes over the shirt: {sizes:?}");
    // changing what they wear changes what's drawn; taking it all off leaves nothing
    app.world_mut().get_mut::<Wears>(body).unwrap().0 = [by_name("Wool cap").unwrap(), 0, 0, 0, 0];
    app.update();
    app.update();
    assert_eq!(on(&mut app), vec![("face".to_string(), by_name("Wool cap").unwrap())]);
    app.world_mut().get_mut::<Wears>(body).unwrap().0 = [0; 5];
    app.update();
    app.update();
    assert!(on(&mut app).is_empty());
}

/// Drawing the weather: rain and snow stop on roofs, leaves and water but
/// fall through tufts and in the open, every drop is its own quad sharing
/// out how much falls, and the sky greys over, dims the sun and closes the
/// fog in as it clouds up, with lightning's glow gone with Reduce flashing.
#[test]
fn rain_stops_under_roofs_and_the_sky_greys_over_as_it_clouds_up() {
    use crate::blocks::{AIR, LEAVES, STONE};
    use crate::render::{dome, Gloom};
    use crate::sky::{Kind, Sky, Weather};
    let mut voxels = world();
    let (x, z) = (186, 286);
    let top = voxels.top(x, z);
    assert_eq!(voxels.roof(x, z), voxels.roof(x, z).max(top), "never under the ground");
    let open = voxels.roof(x, z);
    voxels.set(IVec3::new(x, top + 6, z), STONE);
    assert_eq!(voxels.roof(x, z), top + 7, "it lands on the roof");
    voxels.set(IVec3::new(x, top + 6, z), LEAVES);
    assert_eq!(voxels.roof(x, z), top + 7, "and on leaves");
    voxels.set(IVec3::new(x, top + 6, z), AIR);
    assert_eq!(voxels.roof(x, z), open, "and on the ground again with the roof gone");
    assert!(voxels.roof(100_000, 100_000) > -128, "land not made yet stops it at the seed's ground");

    // the drops: four corners at one place each, their shares spread evenly
    let mesh = crate::render::fall::quads(100, 7);
    let Some(bevy::mesh::VertexAttributeValues::Float32x2(b)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else { panic!("no shares") };
    assert_eq!(b.len(), 400);
    let shares: Vec<f32> = b.iter().step_by(4).map(|v| v[0]).collect();
    assert!(shares.windows(2).all(|w| w[1] > w[0]) && shares[0] < 0.01 && shares[99] > 0.99, "{shares:?}");
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no places") };
    assert!(p.chunks(4).all(|q| q.iter().all(|c| c == &q[0])) && p.iter().flatten().all(|v| (0.0..1.0).contains(v)));

    let gloom = |kind, strength| {
        let mut w = Weather::default();
        w.take(Sky { kind, strength, ..default() });
        w.settle();
        Gloom::of(&w, false)
    };
    let clear = gloom(Kind::Clear, 0.0);
    assert_eq!(clear, Gloom::default(), "a clear day's light is as it always was");
    assert_eq!(clear.reach(true), (160.0, 520.0));
    assert_eq!(clear.reach(false), (140.0, 330.0));
    assert_eq!(crate::render::clouds::deck(&clear), (0.0, 0.0), "and no deck is drawn");
    let (cloudy, rain, storm, fog) = (gloom(Kind::Cloudy, 0.5), gloom(Kind::Rain, 0.8), gloom(Kind::Storm, 0.8), gloom(Kind::Fog, 1.0));
    assert!(cloudy.cover > 0.2 && cloudy.cover < 0.8 && cloudy.sun > 0.5, "some cloud: {cloudy:?}");
    let (sheet, billows) = crate::render::clouds::deck(&cloudy);
    assert!(billows > sheet && sheet < 0.5, "billows with sky between: {sheet} {billows}");
    assert!(rain.cover > 0.9 && rain.sun < 0.4 && storm.sun < rain.sun, "rain {rain:?} storm {storm:?}");
    assert!(crate::render::clouds::deck(&storm).0 > 0.99, "overcast in a storm");
    assert!(storm.grey(1.0, 0.0).max_element() < rain.grey(1.0, 0.0).min_element(), "a storm's cloud is darker");
    assert!(rain.reach(true).1 < 520.0 && fog.reach(true).1 < 60.0 && fog.reach(false).1 < 60.0, "{:?} {:?}", rain.reach(true), fog.reach(true));
    assert!(fog.reach(true).0 < fog.reach(true).1 && rain.reach(true).0 < rain.reach(true).1);
    assert!(storm.opens() > 0.5 && storm.opens() <= 1.6 && clear.opens() == 0.0);
    // Low's dome greys over too: grey overhead, the fog's colour at the horizon
    let sun = Vec3::new(0.3, 0.9, -0.3).normalize();
    let up = dome::colour_in(Vec3::Y, sun, 1.0, 0.0, &storm);
    assert!(up.max_element() - up.min_element() < 0.08, "gray, not blue: {up}");
    let flat = dome::colour_in(Vec3::X, sun, 1.0, 0.0, &storm);
    assert!((flat - storm.fog_colour(1.0, 0.0)).length() < 0.02, "{flat}");
    assert!((dome::colour_in(Vec3::Y, sun, 1.0, 0.0, &clear) - dome::colour(Vec3::Y, sun, 1.0, 0.0)).length() < 1e-6);

    // lightning brightens the cloud, never with Reduce flashing
    let mut w = Weather::default();
    w.take(Sky { kind: Kind::Storm, strength: 1.0, ..default() });
    w.strikes.push((Vec3::ZERO, 0.15));
    let (lit, steady) = (Gloom::of(&w, false), Gloom::of(&w, true));
    assert!(lit.glow > 0.4 && steady.glow == 0.0);
    assert!(lit.grey(1.0, 0.0).x > steady.grey(1.0, 0.0).x + 0.15, "lit up");

    // the rain soaks the blocks: darker and glossier, and as they were dry
    assert_eq!(crate::render::wet_look(0.0), (1.0, 1.0, 0.3), "dry blocks are as they always were");
    let (dark, rough, reflect) = crate::render::wet_look(1.0);
    assert!(dark < 0.85 && rough < 0.6 && reflect > 0.4);
}

/// The seasons on the land: an oak's leaves turn gold, orange and red in
/// autumn and hang on brown through winter, a birch's turn gold, pines stay
/// green, and snow lies in spreading patches on grass and leaves open to
/// the sky, covering the tufts, until it lies everywhere.
#[test]
fn leaves_turn_and_snow_lies_with_the_seasons() {
    use crate::blocks::{BIRCH_LEAVES, LEAVES, PINE};
    use crate::mesh::{leaf_tile, snow_lies, Cover, Detail};
    let tiles = |id, autumn, winter| (0..1000).filter_map(|i| leaf_tile(id, i, 60 + i % 7, i * 7, autumn, winter, false)).collect::<Vec<_>>();
    assert!(tiles(LEAVES, 0.0, 0.0).is_empty() && tiles(BIRCH_LEAVES, 0.0, 0.0).is_empty(), "green all spring and summer");
    let autumn = tiles(LEAVES, 1.0, 0.0);
    assert!(autumn.len() > 850 && autumn.len() < 970, "most of an oak's leaves turn: {}", autumn.len());
    for t in ["leaves_autumn", "leaves_gold", "leaves_red"] {
        assert!(autumn.iter().filter(|n| **n == t).count() > 100, "{t}");
    }
    assert!(tiles(LEAVES, 0.5, 0.0).len() < autumn.len() * 2 / 3, "a little at a time");
    assert!(tiles(PINE, 1.0, 1.0).is_empty(), "pines stay green");
    assert!(tiles(BIRCH_LEAVES, 1.0, 0.0).iter().all(|t| *t == "birch_gold"));
    let winter = tiles(LEAVES, 0.0, 1.0);
    assert!(winter.len() > 850 && winter.iter().all(|t| *t == "leaves_brown"), "an oak's hang on brown");
    for (id, t) in [(LEAVES, "leaves_snow"), (BIRCH_LEAVES, "birch_snow"), (PINE, "pine_snow")] {
        assert_eq!(leaf_tile(id, 1, 60, 1, 0.0, 1.0, true), Some(t));
    }
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    for t in ["leaves_autumn", "leaves_gold", "leaves_red", "leaves_brown", "leaves_snow", "birch_gold", "birch_snow", "pine_snow", "grass_snow_side", "snow"] {
        assert!(atlas.has(t), "{t} is drawn");
    }

    // snow comes in patches that spread
    let lying = |w: f32| (0..64).flat_map(|x| (0..64).map(move |z| (x, z))).filter(|&(x, z)| snow_lies(x * 3, z * 5, w)).count();
    assert_eq!(lying(0.0), 0);
    assert_eq!(lying(1.0), 64 * 64);
    let half = lying(0.5);
    assert!(half > 64 * 64 / 4 && half < 64 * 64 * 3 / 4, "{half}");
    assert!(lying(0.25) < half && half < lying(0.75));
    let alike = (0..2000).filter(|&i| snow_lies(i, 40, 0.5) == snow_lies(i + 1, 40, 0.5)).count();
    assert!(alike > 1600, "in patches, not speckles: {alike}");

    // meshed in deep winter, grass tops are snow and the tufts are gone
    let w = world();
    let (x, z) = (world::START.x as i32, world::START.z as i32);
    let c = IVec3::new(x, w.top(x, z), z) / world::CHUNK;
    let snow = BlockAtlas::uv(atlas.tile("snow"));
    let mesh = |autumn, winter| {
        let m = crate::mesh::mesh_chunk(&w, &atlas, c, Cover { autumn, winter, ..default() }, Detail::Near);
        let mut l = m.layers.into_iter();
        let solid = l.next().unwrap().into_mesh(false);
        let cover = l.nth(crate::mesh::COVER - 1).unwrap().into_mesh(false).count_vertices();
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = solid.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!("no uvs") };
        let snowed = uv.iter().filter(|u| u[0] >= snow[0] && u[0] <= snow[2] && u[1] >= snow[1] && u[1] <= snow[3]).count();
        (snowed, cover)
    };
    let (summer, deep) = (mesh(0.0, 0.0), mesh(0.0, 1.0));
    assert_eq!(summer.0, 0, "no snow in summer");
    assert!(deep.0 > 400, "snow on the grass: {deep:?}");
    assert!(deep.1 < summer.1 / 2, "over the tufts: {deep:?} against {summer:?}");
}

#[test]
fn creatures_with_lit_parts_light_the_way_round_the_player() {
    use creatures::CreatureLight;
    home();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.start(&Library::load().list.remove("glimmerfly").expect("the base game has glimmerflies"), &mut herd).unwrap();
    let k = scripts.vms["glimmerfly"].kinds[0].clone();
    let tail = k.parts.iter().find(|p| p.light > 0.0).expect("a glimmerfly's tail gives light");
    assert!(tail.glow && (tail.light - 0.55).abs() < 1e-6, "{tail:?}");
    // a part's light is 0 to 1
    let mut bad = Scripts::default();
    let mut c = Library::load().list.remove("glimmerfly").unwrap();
    c.files.insert("main.luau".into(), "local world = require(\"@potluck/world@0.27\")\nworld.creature { name = \"Lamp\", body = { { \"glow\", light = 3 } } }".into());
    let err = bad.start(&c, &mut Herd::default()).unwrap_err();
    assert!(err.contains("light is 0 to 1"), "{err}");
    // six of them near the player, and one far off
    let mut herd = Herd::default();
    let near: Vec<u64> = (0..6).map(|i| herd.spawn("glimmerfly", &k, Vec3::new(10.0 + i as f32 * 2.0, 30.0, 10.0))).collect();
    let far = herd.spawn("glimmerfly", &k, Vec3::new(200.0, 30.0, 10.0));
    let b = &herd.bodies[&near[0]];
    let tail_at = b.pos + Quat::from_rotation_y(b.yaw) * Vec3::new(0.0, 0.19, 0.19);
    assert_eq!(creatures::light_of(b).map(|l| l.0), Some(tail_at), "its light is at its tail");
    let mut me = crate::player::Me::default();
    me.pos = Vec3::new(10.0, 30.0, 10.0);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)))
        .insert_resource(herd)
        .insert_resource(me)
        .insert_resource(crate::settings::Settings::default())
        .init_resource::<crate::render::Clock>()
        .init_resource::<crate::render::Eye>()
        .add_systems(Update, creatures::lights);
    app.update();
    let lit = |app: &mut App| app.world_mut().query::<(&CreatureLight, &Transform, &PointLight)>().iter(app.world()).map(|(c, t, l)| (c.id, t.translation, l.intensity)).collect::<Vec<_>>();
    let shown = lit(&mut app);
    assert_eq!(shown.len(), 4, "the four nearest give real light: {shown:?}");
    assert!(shown.iter().all(|(.., i)| *i == 0.0), "each fades in from nothing: {shown:?}");
    let once = |app: &mut App| lit(app).iter().find(|(id, ..)| *id == near[0]).map(|l| l.2).unwrap();
    app.update();
    let first = once(&mut app);
    for _ in 0..8 {
        app.update();
    }
    let full = once(&mut app);
    assert!(first > 0.0 && full > first * 1.5, "and brightens over half a second: {first} then {full}");
    let lantern = crate::render::flame_lumens(&crate::render::Clock::default(), &crate::render::Eye::default());
    assert!(full < lantern * 0.25, "a glow, well under a lantern: {full} against {lantern}");
    assert!(app.world_mut().query::<&PointLight>().iter(app.world()).all(|l| !l.shadow_maps_enabled && l.range <= 8.0), "no shadows, and a short reach");
    let shown = lit(&mut app);
    assert!(shown.iter().all(|(id, ..)| near[..4].contains(id) && *id != far), "{shown:?}");
    // the light is at the tail, behind the body's middle
    let (_, at, bright) = shown.iter().find(|(id, ..)| *id == near[0]).copied().unwrap();
    assert!((at - tail_at).length() < 0.01 && bright > 0.0, "{at} {bright}");
    // on Low, two (the others fade out); and none once the player's far
    // from them all
    app.world_mut().resource_mut::<crate::settings::Settings>().lighting = "low".into();
    app.update();
    assert_eq!(lit(&mut app).len(), 4, "the two left out fade rather than go out at once");
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(lit(&mut app).len(), 2, "two on Low");
    app.world_mut().resource_mut::<crate::player::Me>().pos = Vec3::new(10.0, 30.0, 400.0);
    for _ in 0..8 {
        app.update();
    }
    assert!(lit(&mut app).is_empty(), "none when nobody lit is near");
}

/// A creature standing close, or one the player stands in, never takes the
/// use or the hit from the crate, furnace, workbench, anvil or chest aimed at.
#[test]
fn a_creature_never_steals_use_from_a_block_in_reach() {
    use crate::game::{Action, Actions};
    use crate::player::{Hit, Me};
    use crate::ui::{Focus, Screen};
    use bevy::ecs::system::RunSystemOnce;
    let k = pup();
    for name in ["Chest", "Table"] {
        let id = crate::blocks::by_name(name).unwrap();
        for (label, offset) in [("on the player", Vec3::ZERO), ("beside the player", Vec3::new(0.5, 0.0, 0.0)), ("behind the player", Vec3::new(0.0, 0.0, 1.2)), ("far beyond the block", Vec3::new(0.0, 0.0, -3.5))] {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            crate::sim(&mut app, crate::SEED);
            app.insert_resource(crate::settings::Settings::default()).insert_resource(Me::default());
            let mut c = crate::input::Controls::default();
            c.interact = true;
            app.insert_resource(c);
            app.world_mut().resource_mut::<Focus>().go(Screen::Playing);
            let (pos, eye, fwd) = {
                let mut me = app.world_mut().resource_mut::<Me>();
                me.yaw = 0.0;
                me.pitch = 0.0;
                (me.pos, me.eye(), me.forward())
            };
            let block = (eye + fwd * 2.0).floor().as_ivec3();
            app.world_mut().resource_mut::<Me>().target = Some(Hit { block, normal: IVec3::Z, id });
            app.world_mut().resource_scope(|_, mut herd: Mut<Herd>| {
                let b = herd.spawn("pup", &k, pos + offset);
                herd.bodies.get_mut(&b).unwrap().yaw = 0.0;
            });
            app.world_mut().run_system_once(crate::game::interact).unwrap();
            let acts = app.world().resource::<Actions>().0.clone();
            assert!(acts.iter().any(|(_, a)| matches!(a, Action::UseBlock(at) if *at == block.to_array())), "{name} {label}: {acts:?}");
            assert!(!acts.iter().any(|(_, a)| matches!(a, Action::Use(_))), "{name} {label}: a creature took it");
        }
    }
}

/// Sprint is clearly faster than walking, holding or toggling Ctrl sprints,
/// landing ends flight and a spectator floats through blocks.
#[test]
fn sprinting_landing_and_spectating() {
    use crate::player::Me;
    use bevy::ecs::system::RunSystemOnce;
    assert!(crate::player::SPRINT_SPEED >= crate::player::WALK_SPEED * 1.6, "sprint reads as faster");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings::default()).insert_resource(Me::default()).insert_resource(crate::input::Controls::default());
    app.world_mut().resource_mut::<crate::ui::Focus>().go(crate::ui::Screen::Playing);
    let press = |app: &mut App, f: &dyn Fn(&mut crate::input::Controls)| {
        let mut c = crate::input::Controls::default();
        f(&mut c);
        app.insert_resource(c);
        app.world_mut().run_system_once(crate::player::walk).unwrap();
    };
    // toggle: a press turns it on and it stays on; hold: only while held
    press(&mut app, &|c| { c.mv = Vec2::new(0.0, 1.0); c.sprint_pressed = true; c.sprint = true; });
    press(&mut app, &|c| c.mv = Vec2::new(0.0, 1.0));
    assert!(app.world().resource::<Me>().sprint, "toggle stays on");
    app.world_mut().resource_mut::<crate::settings::Settings>().sprint_hold = true;
    press(&mut app, &|c| c.mv = Vec2::new(0.0, 1.0));
    assert!(!app.world().resource::<Me>().sprint, "hold ends when let go");
    press(&mut app, &|c| { c.mv = Vec2::new(0.0, 1.0); c.sprint = true; });
    assert!(app.world().resource::<Me>().sprint, "hold sprints while held");
    // a spectator is flying, and goes through a wall
    app.world_mut().resource_mut::<crate::settings::Settings>().spectator = true;
    press(&mut app, &|_| {});
    assert!(app.world().resource::<Me>().flying, "spectators fly");
}

/// Sprint jumps build speed over several hops, and landing faster than a
/// run eases the extra off rather than stopping it short; turning or letting
/// go still grips at once.
#[test]
fn sprint_jumps_build_and_lose_speed_gently() {
    use crate::player::ground_grip;
    let run = Vec2::new(0.0, -crate::player::SPRINT_SPEED);
    let fast = run * 1.4;
    let landing = ground_grip(true, fast, run);
    let running = ground_grip(true, run, run);
    assert!(landing * 3.0 < running, "landing fast eases ({landing}) where running grips ({running})");
    // after a quarter of a second on the ground, still faster than a run
    let mut v = fast;
    for _ in 0..15 {
        let g = ground_grip(true, v, run);
        v += (run - v) * (g / 60.0).min(1.0);
    }
    assert!(v.length() > run.length() * 1.1, "a landing keeps most of its speed for a moment: {}", v.length());
    // turning round, or letting go, isn't eased
    assert_eq!(ground_grip(true, fast, -run), running, "turning grips");
    assert_eq!(ground_grip(true, fast, Vec2::ZERO), running, "stopping grips");
    // in the air, speed comes slowly
    assert!(ground_grip(false, run, fast) < running / 3.0);
}

/// Sprinting pumps the arms in the view, one against the other, and
/// standing or walking leaves them where they rest.
#[test]
fn sprinting_pumps_the_arms_one_against_the_other() {
    use crate::held::pump;
    let still = pump(1.3, 0.0, 1.0);
    assert_eq!(still.translation, Vec3::ZERO, "no pump, no move");
    assert!(still.rotation.abs_diff_eq(Quat::IDENTITY, 1e-6));
    let quarter = std::f32::consts::FRAC_PI_2;
    let (right, left) = (pump(quarter, 1.0, 1.0), pump(quarter, 1.0, -1.0));
    // the right arm's hand reaches forward as the left draws back
    let hand = Vec3::new(0.15, -0.1, -0.2);
    let (r, l) = (right.transform_point(hand) - hand, left.transform_point(hand) - hand);
    assert!(r.z < 0.0 && l.z > 0.0, "the right arm forward and the left back: {r:?} {l:?}");
    assert!(r.length() < 0.1, "a pump, not a lurch: {r:?}");
}

/// Flat grass to y 20 over 64 x 64 blocks, with a wall round it when asked.
fn flat_world() -> Voxels {
    let mut w = Voxels::empty(1);
    for x in 0..64 {
        for z in 0..64 {
            for y in 0..=20 {
                w.set(IVec3::new(x, y, z), crate::blocks::GRASS);
            }
        }
    }
    w
}

/// The worst overlap among bodies and between them and players, in blocks.
fn worst_overlap(herd: &Herd, players: &[Vec3]) -> f32 {
    use crate::creatures::{foot_overlap, player_overlap};
    let bodies: Vec<_> = herd.bodies.values().collect();
    let mut worst = 0.0f32;
    for (i, a) in bodies.iter().enumerate() {
        for b in &bodies[i + 1..] {
            if a.rider.is_some() || b.rider.is_some() || !a.path.is_empty() || !b.path.is_empty() {
                continue;
            }
            worst = worst.max(foot_overlap(a, b));
        }
        for p in players {
            worst = worst.max(player_overlap(a, *p));
        }
    }
    worst
}

/// Dogs crowded round a player, all wanting the same spot, never end a step
/// inside each other or inside the player, whatever the speed, and a pen
/// full of them doesn't lock up or shove the player.
#[test]
fn creatures_never_overlap_each_other_or_players() {
    let k = pup();
    let mut w = flat_world();
    // a small pen, walled
    for x in 20..30 {
        for z in 20..30 {
            if x == 20 || x == 29 || z == 20 || z == 29 {
                for y in 21..24 {
                    w.set(IVec3::new(x, y, z), crate::blocks::GRASS);
                }
            }
        }
    }
    let mut herd = Herd::default();
    let mut rng = Rng::new(5);
    let player = Vec3::new(25.0, 21.0, 25.0);
    for i in 0..24 {
        // some on top of each other, some beside the player
        let at = Vec3::new(23.0 + (i % 5) as f32 * 0.9, 21.0, 23.0 + (i / 5) as f32 * 0.9);
        let id = herd.spawn("pup", &k, at);
        let b = herd.bodies.get_mut(&id).unwrap();
        b.wander = false;
        b.goal = Some(player);
        b.speed = 3.0 + (i % 4) as f32;
    }
    let started = std::time::Instant::now();
    let mut worst = 0.0f32;
    let mut slowest = std::time::Duration::ZERO;
    for tick in 0..1200 {
        let t = std::time::Instant::now();
        creatures::step(&mut herd, &w, 0.05, &mut rng);
        creatures::separate(&mut herd, &w, &[player]);
        slowest = slowest.max(t.elapsed());
        if tick > 5 {
            worst = worst.max(worst_overlap(&herd, &[player]));
        }
        // they hold their goal at the player, so they keep crowding in
        for b in herd.bodies.values_mut() {
            b.goal = Some(player);
            assert!(b.pos.is_finite() && b.pos.x > 20.0 && b.pos.x < 30.0 && b.pos.z > 20.0 && b.pos.z < 30.0, "left the pen: {}", b.pos);
        }
    }
    eprintln!("pen of 24: worst overlap {worst:.4}, slowest step {slowest:?}, {:?} in all", started.elapsed());
    assert!(worst < 0.04, "overlapped by {worst}");
    // a crowd that fills the room doesn't shake: each one settles
    let before: Vec<Vec3> = herd.bodies.values().map(|b| b.pos).collect();
    for _ in 0..20 {
        creatures::step(&mut herd, &w, 0.05, &mut rng);
        creatures::separate(&mut herd, &w, &[player]);
    }
    let shaken = herd.bodies.values().zip(&before).map(|(b, p)| b.pos.distance(*p)).fold(0.0, f32::max);
    assert!(shaken < 0.6, "still jostling: {shaken}");
}

/// Fast ones can't tunnel through each other either, and a ridden or
/// railed body holds its place while the rest give way.
#[test]
fn fast_creatures_and_held_ones_keep_apart() {
    let k = pup();
    let w = flat_world();
    let mut herd = Herd::default();
    let mut rng = Rng::new(9);
    let a = herd.spawn("pup", &k, Vec3::new(10.0, 21.0, 30.0));
    let b = herd.spawn("pup", &k, Vec3::new(14.0, 21.0, 30.0));
    for (id, vx) in [(a, 40.0), (b, -40.0)] {
        let body = herd.bodies.get_mut(&id).unwrap();
        body.wander = false;
        body.vel.x = vx;
    }
    for _ in 0..12 {
        creatures::step(&mut herd, &w, 0.05, &mut rng);
        creatures::separate(&mut herd, &w, &[]);
        assert!(worst_overlap(&herd, &[]) < 0.02);
    }
    assert!(herd.bodies[&a].pos.x < herd.bodies[&b].pos.x, "passed through");
    // a held one doesn't move
    let c = herd.spawn("pup", &k, Vec3::new(40.0, 21.0, 40.0));
    herd.bodies.get_mut(&c).unwrap().rider = Some(1);
    let d = herd.spawn("pup", &k, Vec3::new(40.2, 21.0, 40.0));
    creatures::separate(&mut herd, &w, &[]);
    assert_eq!(herd.bodies[&c].pos, Vec3::new(40.0, 21.0, 40.0));
    assert!(herd.bodies[&d].pos.distance(herd.bodies[&c].pos) > 0.3);
}

/// Many bodies in the open cost little: the grid keeps a step near linear.
#[test]
fn separating_a_big_herd_is_cheap() {
    let k = pup();
    let w = flat_world();
    let mut herd = Herd::default();
    let mut rng = Rng::new(2);
    for i in 0..400 {
        herd.spawn("pup", &k, Vec3::new(8.0 + (i % 20) as f32 * 2.0, 21.0, 8.0 + (i / 20) as f32 * 2.0));
    }
    let t = std::time::Instant::now();
    for _ in 0..50 {
        creatures::step(&mut herd, &w, 0.05, &mut rng);
    }
    let stepping = t.elapsed();
    let t = std::time::Instant::now();
    creatures::separate(&mut herd, &w, &[]);
    let t = std::time::Instant::now();
    for _ in 0..50 {
        creatures::separate(&mut herd, &w, &[]);
    }
    eprintln!("400 bodies: step {:?}, separate {:?} a tick", stepping / 50, t.elapsed() / 50);
    assert!(worst_overlap(&herd, &[]) < 0.02);
}

/// A creature walking at a player is stopped by them, not walked through.
#[test]
fn creatures_cannot_walk_through_players() {
    let k = pup();
    let mut herd = Herd::default();
    let id = herd.spawn("pup", &k, Vec3::new(10.3, 30.0, 10.0));
    let player = Vec3::new(10.0, 30.0, 10.0);
    herd.bodies.get_mut(&id).unwrap().vel = Vec3::new(-3.0, 0.0, 0.0);
    crate::creatures::keep_off(&mut herd, &flat_world(), &[player]);
    let b = &herd.bodies[&id];
    let apart = Vec2::new(b.pos.x - player.x, b.pos.z - player.z).length();
    assert!(apart >= 0.4 + b.half.x.max(b.half.z) - 0.001, "pushed out of the player: {apart}");
    let toward = (Vec2::new(player.x - b.pos.x, player.z - b.pos.z).normalize()).dot(Vec2::new(b.vel.x, b.vel.z));
    assert!(toward < 1.0, "no longer moving into them: {toward}");
    // one high above, or a ridden one, is left alone
    let mut herd = Herd::default();
    let high = herd.spawn("pup", &k, Vec3::new(10.1, 34.0, 10.0));
    crate::creatures::keep_off(&mut herd, &flat_world(), &[player]);
    assert_eq!(herd.bodies[&high].pos, Vec3::new(10.1, 34.0, 10.0));
}

/// Right click (or the pad's place trigger) uses a chest like the use key
/// does, and sneaking places instead; a plain block is still placed.
#[test]
fn right_click_opens_what_can_be_opened() {
    use crate::game::{Action, Actions};
    use crate::player::{Hit, Me};
    use crate::ui::{Focus, Screen};
    use bevy::ecs::system::RunSystemOnce;
    for (name, crouch, uses) in [("Chest", false, true), ("Chest", true, false), ("Stone", false, false)] {
        let id = crate::blocks::by_name(name).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::sim(&mut app, crate::SEED);
        app.insert_resource(crate::settings::Settings::default()).insert_resource(Me::default());
        let mut c = crate::input::Controls::default();
        c.place_pressed = true;
        c.crouch = crouch;
        app.insert_resource(c);
        app.world_mut().resource_mut::<Focus>().go(Screen::Playing);
        let block = IVec3::new(5, 40, 5);
        app.world_mut().resource_mut::<Me>().target = Some(Hit { block, normal: IVec3::Z, id });
        app.world_mut().run_system_once(crate::game::interact).unwrap();
        let acts = app.world().resource::<Actions>().0.clone();
        let used = acts.iter().any(|(_, a)| matches!(a, Action::UseBlock(_)));
        assert_eq!(used, uses, "{name} sneaking {crouch}: {acts:?}");
    }
    assert_eq!(crate::blocks::use_verb("Chest"), Some("Open"));
    assert_eq!(crate::blocks::use_verb("Stone"), None);
}

#[test]
fn doors_and_beds_stay_whole() {
    use crate::blocks::{self, Hinged, AIR, STONE};
    // every two-block thing's halves point at each other, and carry as one
    let mut pairs = 0;
    for id in blocks::game_ids() {
        if let Some((o, other)) = blocks::partner(id) {
            let (back, again) = blocks::partner(other).expect("the other half has a partner");
            assert_eq!(back, [-o[0], -o[1], -o[2]], "{}", blocks::block(id).name);
            assert_eq!(again, id, "{}", blocks::block(id).name);
            assert_eq!(blocks::base(id), blocks::base(other), "{}: both halves carry as one", blocks::block(id).name);
            pairs += 1;
        }
    }
    assert_eq!(pairs, 11 * 16 + 16 * 8, "every wood's doors and every color's beds");
    for (wood, (name, _)) in blocks::DOORS.iter().enumerate() {
        let (door, trap) = (blocks::by_name(&format!("{name} door")).expect(name), blocks::by_name(&format!("{name} trapdoor")).expect(name));
        assert!(door < blocks::FIRST_MADE && trap < blocks::FIRST_MADE, "{name}: the game's own ids");
        assert_eq!(blocks::hinged(door), Some((wood, Hinged::Door { top: false, open: false, q: 0 })), "{name}");
        assert_eq!(blocks::hinged(trap), Some((wood, Hinged::Trapdoor { high: false, open: false, q: 0 })), "{name}");
        // every one of a wood's 32 ids is its own
        for k in 0..blocks::HINGED {
            let (w, h) = blocks::hinged(door + k).expect(name);
            assert_eq!((w, blocks::hinged_id(w, h)), (wood, door + k), "{name}");
        }
    }
    let mahogany = blocks::by_name("Mahogany door").unwrap();
    assert!((blocks::MORE_DOORS..blocks::FIRST_RESERVED).contains(&mahogany), "the woods after redwood have their doors past the beds");
    assert_eq!(blocks::block(blocks::opened(mahogany, true).unwrap()).name, "Mahogany door");
    for (name, _) in blocks::COLORS {
        assert!(blocks::by_name(&format!("{name} bed")).is_some(), "{name}");
    }
    let mut w = Voxels::empty(1);
    let at = IVec3::new(5, 21, 5);
    w.set(at - IVec3::Y, STONE);
    // a door brings its upper half, facing the way it was turned
    let door = blocks::turned(blocks::by_name("Pine door").unwrap(), 1);
    assert_eq!(w.place(at, door).len(), 2);
    assert!(matches!(blocks::hinged(w.at(at + IVec3::Y)), Some((_, Hinged::Door { top: true, open: false, q: 1 }))));
    assert!(blocks::is_solid(w.at(at)), "a shut door keeps folk out");
    // opened by its upper half, both open
    assert!(w.set_open(at + IVec3::Y, true));
    assert!(blocks::hinged(w.at(at)).unwrap().1.open() && blocks::hinged(w.at(at + IVec3::Y)).unwrap().1.open());
    assert!(!blocks::is_solid(w.at(at)), "an open door lets folk by");
    assert!(matches!(blocks::collide(w.at(at)), blocks::Collide::Boxes), "but its leaf is still there");
    assert!(!w.set_open(at, true), "already open");
    assert_eq!(blocks::base(w.at(at + IVec3::Y)), blocks::by_name("Pine door").unwrap(), "breaking any half gives a door");
    // taking either half takes both
    w.place(at + IVec3::Y, AIR);
    assert_eq!((w.at(at), w.at(at + IVec3::Y)), (AIR, AIR));
    // a trapdoor lies low, or high
    let trap = blocks::by_name("Oak trapdoor").unwrap();
    assert!(matches!(blocks::hinged(blocks::trapdoor_high(trap)), Some((_, Hinged::Trapdoor { high: true, .. }))));
    assert_eq!(blocks::base(blocks::trapdoor_high(trap)), trap);
    // a bed lies the way it faces, its head beyond its foot
    let bed = blocks::turned(blocks::by_name("Red bed").unwrap(), 2);
    w.place(at, bed);
    let head = at + IVec3::Z;
    assert_eq!(blocks::bed(w.at(head)).map(|b| b.1), Some(true));
    assert_eq!(blocks::base(w.at(head)), blocks::by_name("Red bed").unwrap());
    // you wake beside it, on the floor
    let wake = crate::player::by_bed(&w, at).expect("a bed to wake by");
    assert!(wake.distance(at.as_vec3()) < 2.5, "{wake}");
    w.place(head, AIR);
    assert_eq!(w.at(at), AIR, "the foot goes with the head");
    assert!(crate::player::by_bed(&w, at).is_none(), "no bed, no waking by it");
}

#[test]
fn folk_open_doors_and_shut_them_behind() {
    use crate::blocks::{self, AIR, GRASS, STONE};
    let walk = |opens: bool| {
        let mut k = pup();
        k.doors = opens;
        k.half = Vec3::new(0.3, k.half.y, 0.3);
        let mut w = Voxels::empty(1);
        for x in 0..32 {
            for z in 0..32 {
                for y in 0..=20 {
                    w.set(IVec3::new(x, y, z), GRASS);
                }
            }
        }
        // a wall across z = 16 with a door in it
        for x in 0..32 {
            for y in 21..24 {
                w.set(IVec3::new(x, y, 16), STONE);
            }
        }
        let door = IVec3::new(16, 21, 16);
        w.set(door, AIR);
        w.set(door + IVec3::Y, AIR);
        w.place(door, blocks::by_name("Oak door").unwrap());
        let mut herd = Herd::default();
        let id = herd.spawn("pup", &k, Vec3::new(16.5, 21.0, 12.5));
        let b = herd.bodies.get_mut(&id).unwrap();
        b.wander = false;
        b.goal = Some(Vec3::new(16.5, 21.0, 20.5));
        let mut rng = Rng::new(1);
        let mut opened = false;
        for _ in 0..600 {
            creatures::step(&mut herd, &w, 0.05, &mut rng);
            creatures::doors(&mut herd, &mut w, &[], 0.05);
            opened |= blocks::hinged(w.at(door)).is_some_and(|(_, h)| h.open());
        }
        (opened, herd.bodies[&id].pos.z, blocks::hinged(w.at(door)).is_some_and(|(_, h)| h.open()))
    };
    let (opened, z, open) = walk(true);
    assert!(opened && z > 19.0, "through the door: {z}");
    assert!(!open, "and it shut behind");
    let (opened, z, _) = walk(false);
    assert!(!opened && z < 16.0, "a pup that doesn't open doors stays out: {z}");
}

#[test]
fn everyone_in_bed_at_night_brings_the_morning() {
    use crate::game::{Action, Actions, MORNING};
    use crate::player::Me;
    use bevy::ecs::system::RunSystemOnce;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..default() }).insert_resource(Me::default());
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    let at = app.world().resource::<Me>().pos.floor().as_ivec3() + IVec3::new(2, 0, 0);
    app.world_mut().resource_mut::<Voxels>().place(at, crate::blocks::by_name("Blue bed").unwrap());
    let my_id = app.world().resource::<crate::net::Net>().my_id;
    // by day it only says so
    app.world_mut().resource_mut::<crate::render::Clock>().time = 0.5;
    app.world_mut().resource_mut::<Actions>().0.push((my_id, Action::UseBlock(at.to_array())));
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert!(!app.world().resource::<Me>().woke);
    // at night, with everyone (the one player) in bed, it's morning; the
    // bed faces north, so its head is the block north of its foot
    app.world_mut().resource_mut::<crate::render::Clock>().time = 0.9;
    app.world_mut().resource_mut::<Actions>().0.push((my_id, Action::UseBlock((at - IVec3::Z).to_array())));
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert!(app.world().resource::<Me>().woke, "the screen comes up from dark");
    assert_eq!(app.world().resource::<crate::render::Clock>().time, MORNING);
}

/// Every color has its wool, plaster, rug, bed and dye, by name, and the
/// Blocks sheet's Colors page lists them wool first, in the colors' order.
#[test]
fn sixteen_colors_of_everything() {
    use crate::blocks::{self, COLORS};
    for (stem, _) in COLORS {
        let wool = if stem == "White" { "Cream wool".to_string() } else { format!("{stem} wool") };
        for name in [wool, format!("{stem} plaster"), format!("{stem} rug"), format!("{stem} bed")] {
            assert!(blocks::by_name(&name).is_some(), "{name}");
        }
        assert!(crate::items::by_name(&format!("{stem} dye")).is_some(), "{stem} dye");
    }
    let rug = blocks::by_name("Light blue rug").unwrap();
    assert!(!blocks::is_solid(rug), "a rug is walked over");
    assert_eq!(crate::sound::material(blocks::by_name("Pink plaster").unwrap()), crate::sound::Material::Hard);
    let page = crate::ui::block_shelf("Colors");
    let names: Vec<&str> = page.iter().map(|&id| blocks::block(id).name).collect();
    // wool, plaster, rugs, beds, banners, stained glass and its panes,
    // concrete, terracotta, glazed tiles and candles
    assert_eq!(names.len(), 16 * 11, "{names:?}");
    assert_eq!(&names[..3], &["Cream wool", "Light gray wool", "Gray wool"]);
    assert_eq!(names[16], "White plaster");
    assert_eq!(names[63], "Pink bed");
    assert_eq!((names[64], names[80], names[96]), ("White banner", "White stained glass", "White stained glass pane"));
    assert_eq!((names[112], names[128], names[144], names[175]), ("White concrete", "White terracotta", "White glazed tile", "Pink candle"));
}

/// What's in hand swings as it's used, as in Minecraft: a blow with every
/// knock while digging (and every break in creative), a push for placing.
/// Swings run one after another, the view's thing turns and comes back to
/// where it rests, an empty hand shows the arm, and the camera never moves.
#[test]
fn what_is_in_hand_swings_as_it_digs_strikes_and_places() {
    use crate::held::{self, arm_swing, hump, InHand, Swing, Swinging};
    use crate::input::Controls;
    use crate::items::{by_name, Slot};
    use crate::player::{MainCamera, Me, BREAK_EVERY, KNOCK};
    use crate::ui::{Focus, Screen, Toasts, WorldInfo};
    // out at once, the most at the peak, still at both ends
    assert_eq!((hump(0.0, 0.3), hump(1.0, 0.3)), (0.0, 0.0));
    assert!((hump(0.3, 0.3) - 1.0).abs() < 1e-6 && hump(0.05, 0.3) > 0.4, "a blow lands with the press");
    for p in [0.0, 1.0] {
        let (up, across) = arm_swing(Swing::Strike, p);
        assert!(up.abs() < 1e-6 && across.abs() < 1e-6, "a body's arm hangs before and after: {up} {across}");
    }
    assert!(arm_swing(Swing::Strike, 0.4).0 > 1.5 && arm_swing(Swing::Strike, 0.7).0 < 0.5, "lifted, then brought down");
    // one more is kept (a blow over a push), and one under way is never started again
    let mut s = Swinging::default();
    s.ask(Swing::Strike);
    let first = s.step(0.1).unwrap();
    for k in [Swing::Use, Swing::Strike, Swing::Use] {
        s.ask(k);
    }
    let on = s.step(0.05).unwrap();
    assert!(on.0 == Swing::Strike && on.1 > first.1, "{first:?} then {on:?}");
    assert_eq!(s.step(BREAK_EVERY), Some((Swing::Strike, 0.0)), "the blow kept comes next");
    assert!(s.step(BREAK_EVERY + 0.01).is_none(), "then it rests");

    // digging, looking down at the ground
    let voxels = world();
    let mut me = Me::default();
    let (x, z) = (200, 280);
    me.pos = Vec3::new(x as f32 + 0.5, voxels.top(x, z) as f32 + 1.0, z as f32 + 0.5);
    me.pitch = -1.5;
    me.slot = 0;
    me.pockets.0[0] = Slot { thing: 0, count: 0 };
    let mut focus = Focus::default();
    focus.go(Screen::Playing);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_millis(10)))
        .insert_resource(voxels)
        .insert_resource(me)
        .insert_resource(focus)
        .insert_resource(crate::settings::Settings { survival: true, ..Default::default() })
        .insert_resource({
            let mut c = Controls::default();
            c.break_held = true;
            c
        })
        .init_resource::<Herd>()
        .init_resource::<crate::sound::Heard>()
        .init_resource::<Toasts>()
        .init_resource::<crate::game::Actions>()
        .init_resource::<crate::net::Net>()
        .add_systems(Update, crate::player::build);
    for _ in 0..100 {
        app.update();
    }
    let me = app.world().resource::<Me>();
    let knocks = (1.0 / KNOCK) as u8;
    assert!((knocks - 1..=knocks + 1).contains(&me.swings), "a blow with each knock: {} in a second", me.swings);
    assert_eq!(me.swung, Some(Swing::Strike));
    // creative: a blow with each block broken
    app.world_mut().resource_mut::<crate::settings::Settings>().survival = false;
    let mut me = app.world_mut().resource_mut::<Me>();
    me.swings = 0;
    me.built.clear();
    for _ in 0..100 {
        app.update();
    }
    let me = app.world().resource::<Me>();
    let broken = me.built.iter().filter(|b| b.2 == crate::blocks::AIR).count() as u8;
    assert!(broken >= 4 && me.swings >= broken, "{} blows for {broken} blocks broken in creative", me.swings);
    // placing: a push (standing in the air over ground that's still there)
    let ground = app.world().resource::<Voxels>().top(x + 4, z) as f32 + 3.0;
    let mut me = app.world_mut().resource_mut::<Me>();
    me.pos = Vec3::new(x as f32 + 4.5, ground, z as f32 + 0.5);
    me.pockets.0[0] = Slot { thing: by_name("Planks").unwrap(), count: 9 };
    me.swung = None;
    {
        let mut c = app.world_mut().resource_mut::<Controls>();
        c.break_held = false;
        c.place_pressed = true;
    }
    app.update();
    assert_eq!(app.world().resource::<Me>().swung, Some(Swing::Use), "placing pushes");

    // the view: an empty hand is the arm; a pickaxe swings and comes back
    let mut images = Assets::<Image>::default();
    let atlas = crate::textures::build(&mut images);
    let mut me = Me::default();
    me.slot = 0;
    me.pockets.0[0] = Slot { thing: 0, count: 0 };
    let mut focus = Focus::default();
    focus.go(Screen::Playing);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_millis(10)))
        .insert_resource(atlas)
        .insert_resource(images)
        .insert_resource(me)
        .insert_resource(focus)
        .insert_resource(WorldInfo { in_world: true, ..Default::default() })
        .insert_resource(crate::settings::Settings { survival: true, ..Default::default() })
        .init_resource::<held::HeldLooks>()
        .init_resource::<creatures::PartMaterials>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update, held::mine);
    let cam_at = Transform::from_xyz(3.0, 40.0, -2.0).with_rotation(Quat::from_rotation_y(0.7));
    let cam = app.world_mut().spawn((cam_at, MainCamera)).id();
    for _ in 0..30 {
        app.update();
    }
    let in_hand = |app: &mut App| app.world_mut().query::<(&InHand, &Transform, Option<&Children>)>().iter(app.world()).map(|(h, t, c)| (h.0, *t, c.map_or(0, |c| c.len()))).collect::<Vec<_>>();
    let arm = in_hand(&mut app);
    assert!(arm.len() == 1 && arm[0].0 == 0 && arm[0].2 >= 2, "the arm, its sleeve and its hand: {arm:?}");
    let pick = by_name("Iron pickaxe").unwrap();
    app.world_mut().resource_mut::<Me>().pockets.0[0] = Slot { thing: pick, count: 1 };
    for _ in 0..30 {
        app.update();
    }
    let rest = in_hand(&mut app);
    assert!(rest.len() == 1 && rest[0].0 == pick, "{rest:?}");
    let rest = rest[0].1;
    app.world_mut().resource_mut::<Me>().swing(Swing::Strike);
    for _ in 0..5 {
        app.update();
    }
    let blow = in_hand(&mut app)[0].1;
    assert!(blow.translation.x < rest.translation.x - 0.01 && blow.rotation.angle_between(rest.rotation) > 0.3, "in toward the middle, tipping over: {rest:?} {blow:?}");
    assert_eq!(*app.world().get::<Transform>(cam).unwrap(), cam_at, "the camera never moves");
    for _ in 0..30 {
        app.update();
    }
    let after = in_hand(&mut app)[0].1;
    assert!(after.translation.distance(rest.translation) < 1e-5 && after.rotation.angle_between(rest.rotation) < 1e-4, "back where it rests: {after:?}");
    assert_eq!(*app.world().get::<Transform>(cam).unwrap(), cam_at);
}

/// Joining someone's world: only the host (and ops) change how it plays.
/// Guests can't bring or tweak creations unless the host turns on
/// collaborative mode, and the host keeps what they carry in survival,
/// takes back things that came from nowhere, undoes blocks out of reach and
/// puts them back after a leap they didn't earn.
#[test]
fn guests_change_only_what_the_host_lets_them() {
    use crate::blocks::{AIR, PLANKS, STONE};
    use crate::game::Action;
    use crate::net::{self, Event, Msg};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pos = Vec3::new(1.5, 30.0, 2.5);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(me);
    app.update();
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let mut herd = w.resource_mut::<Herd>();
        s.start(&creation("local n = 1"), &mut herd).unwrap();
    });
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();
    let (tx, rx) = channel();
    let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
    to.send(net::frame_msg(&Msg::Hello { name: "Drew".into(), protocol: net::PROTOCOL, pass: None, young: false, skin: None , ai: None, world: String::new(), ticket: None, base: String::new() })).unwrap();
    #[derive(Default)]
    struct Heard {
        id: Option<u32>,
        kept: Option<bool>,
        carry: Option<u32>,
        toasts: Vec<String>,
        back: Vec<[f32; 3]>,
        pockets: Vec<(crate::items::Thing, i32)>,
        blocks: Vec<(i32, i32, i32, crate::blocks::BlockId)>,
    }
    let mut heard = Heard::default();
    let mut pump = |app: &mut App, heard: &mut Heard, until: &dyn Fn(&Heard) -> bool| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) && !until(heard) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            for w in rx.try_iter() {
                match net::decode(w) {
                    Some(Event::Msg(_, Msg::Welcome { id, .. })) => heard.id = Some(id),
                    Some(Event::Msg(_, Msg::Powers { kept, .. })) => heard.kept = kept,
                    Some(Event::Msg(_, Msg::Carry { seq, .. })) => heard.carry = Some(seq),
                    Some(Event::Msg(_, Msg::Toast(t))) => heard.toasts.push(t),
                    Some(Event::Msg(_, Msg::Back(at))) => heard.back.push(at),
                    Some(Event::Msg(_, Msg::Pockets { changes, .. })) => heard.pockets.extend(changes),
                    Some(Event::Msg(_, Msg::Blocks(b))) => heard.blocks.extend(b),
                    _ => {}
                }
            }
        }
    };
    pump(&mut app, &mut heard, &|h| h.id.is_some() && h.kept.is_some() && h.carry.is_some());
    assert_eq!(heard.kept, Some(true), "Ken plays survival, so Drew does here");
    let send = |m: &Msg| to.send(net::frame_msg(m)).unwrap();

    // no bringing or tweaking without collaborative mode
    send(&Msg::Creation(creation("local n = 2").payload()));
    send(&Msg::Tweak { id: "test".into(), knobs: BTreeMap::new() });
    pump(&mut app, &mut heard, &|h| h.toasts.len() >= 2);
    assert!(heard.toasts.iter().any(|t| t.contains("collaborative mode")), "{:?}", heard.toasts);
    assert!(heard.toasts.iter().any(|t| t.contains("Only the world's host and ops can tweak")), "{:?}", heard.toasts);

    // stone from nowhere goes back
    send(&Msg::Act(Action::Pockets { survival: true, slots: vec![(0, STONE, 50)], seen: heard.carry.unwrap() }));
    pump(&mut app, &mut heard, &|h| !h.pockets.is_empty());
    assert_eq!(heard.pockets, [(STONE, -50)], "nothing came from nowhere");

    // in survival they put down only what they carry
    let did = heard.id.unwrap();
    let here = IVec3::new(crate::world::START.x as i32, 1, crate::world::START.z as i32);
    let under = app.world().resource::<Voxels>().at(here);
    send(&Msg::Blocks(vec![(here.x, here.y, here.z, PLANKS)]));
    pump(&mut app, &mut heard, &|h| !h.blocks.is_empty());
    assert_eq!(heard.blocks, [(here.x, here.y, here.z, under)], "no planks to put down");
    assert_eq!(app.world().resource::<Voxels>().at(here), under);
    heard.blocks.clear();
    app.world().resource::<Scripts>().shared.lock().unwrap().pockets.entry(did).or_default().slots.give(PLANKS, 1);
    send(&Msg::Blocks(vec![(here.x, here.y, here.z, PLANKS)]));
    let t = Instant::now();
    pump(&mut app, &mut heard, &|_| t.elapsed() > Duration::from_millis(300));
    assert_eq!(app.world().resource::<Voxels>().at(here), PLANKS, "with planks, it goes down");
    heard.blocks.clear();
    // the host keeps their health too: hurt past nothing, they go down
    let down = app.world_mut().resource_mut::<net::Net>().send_health(did, -8.0, 0.0, true);
    assert!(down.is_none());
    let down = app.world_mut().resource_mut::<net::Net>().send_health(did, -15.0, 0.0, true);
    assert!(down.is_some(), "down when the host's count runs out");
    assert!(app.world_mut().resource_mut::<net::Net>().send_health(did, -15.0, 0.0, false).is_none(), "never in creative");

    // a block out of reach is undone
    let far = IVec3::new(200, 60, 200);
    let was = app.world().resource::<Voxels>().at(far);
    send(&Msg::Blocks(vec![(far.x, far.y, far.z, if was == AIR { PLANKS } else { AIR })]));
    pump(&mut app, &mut heard, &|h| !h.blocks.is_empty());
    assert_eq!(app.world().resource::<Voxels>().at(far), was, "out of reach");
    assert_eq!(heard.blocks, [(far.x, far.y, far.z, was)], "and undone on Drew's game");

    // after the first few seconds, a leap across the world goes back
    let t = Instant::now();
    pump(&mut app, &mut heard, &|_| t.elapsed() > Duration::from_secs_f64(net::FREE_FOR + 0.5));
    send(&Msg::Me { pos: [300.5, 60.0, 300.5], yaw: 0.0, swings: 0, sneak: false, jumped: false });
    pump(&mut app, &mut heard, &|h| !h.back.is_empty());
    assert_eq!(heard.back.len(), 1);
    assert!(Vec3::from_array(heard.back[0]).distance(Vec3::new(300.5, 60.0, 300.5)) > 100.0, "{:?}", heard.back);

    // collaborative mode lets guests bring creations
    app.world_mut().resource_scope(|_, s: Mut<Scripts>| s.shared.lock().unwrap().rules.guests_bring = true);
    app.update();
    send(&Msg::Creation(creation("local n = 3").payload()));
    let (t, mut toasts) = (Instant::now(), vec![]);
    while t.elapsed() < Duration::from_secs(20) && !toasts.iter().any(|t| t == "Drew brought Test") {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
        toasts.extend(std::mem::take(&mut app.world_mut().resource_mut::<crate::ui::Toasts>().0).into_iter().map(|(t, _)| t));
    }
    assert!(toasts.iter().any(|t| t == "Drew brought Test"), "{toasts:?}");
}

/// A guest in survival who breaks a plant gets what it gives on the ground
/// where it was (every game is told), not in their pockets, and a report of
/// more than the host can account for is still taken back.
#[test]
fn what_a_plant_a_guest_broke_gives_lies_where_it_was() {
    use crate::blocks::{AIR, by_name};
    use crate::game::Action;
    use crate::net::{self, Event, Msg};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pos = Vec3::new(1.5, 30.0, 2.5);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(me);
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();
    let (tx, rx) = channel();
    let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
    to.send(net::frame_msg(&Msg::Hello {
        name: "Drew".into(),
        protocol: net::PROTOCOL,
        pass: None,
        young: false,
        skin: None,
        ai: None,
        world: String::new(),
        ticket: None,
        base: String::new(),
    }))
    .unwrap();
    let (mut carry, mut pockets, mut blocks, mut loose) = (None, vec![], vec![], vec![]);
    let mut pump = |app: &mut App,
                    carry: &mut Option<u32>,
                    pockets: &mut Vec<(crate::items::Thing, i32)>,
                    blocks: &mut Vec<(i32, i32, i32, crate::blocks::BlockId)>,
                    loose: &mut Vec<(crate::items::Thing, u32)>,
                    ms: u64| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(ms) || (carry.is_none() && t.elapsed() < Duration::from_secs(20)) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            for w in rx.try_iter() {
                match net::decode(w) {
                    Some(Event::Msg(_, Msg::Carry { seq, .. })) => *carry = Some(seq),
                    Some(Event::Msg(_, Msg::Pockets { seq, changes })) => {
                        *carry = Some(seq);
                        pockets.extend(changes);
                    }
                    Some(Event::Msg(_, Msg::Blocks(b))) => blocks.extend(b),
                    Some(Event::Msg(_, Msg::Loose { thing, count, .. })) => {
                        loose.push((thing, count))
                    }
                    _ => {}
                }
            }
        }
    };
    pump(
        &mut app,
        &mut carry,
        &mut pockets,
        &mut blocks,
        &mut loose,
        300,
    );
    let send = |m: &Msg| to.send(net::frame_msg(m)).unwrap();
    let t = Instant::now();
    pump(
        &mut app,
        &mut carry,
        &mut pockets,
        &mut blocks,
        &mut loose,
        (net::FREE_FOR * 1000.0) as u64 + 500,
    );
    let _ = t;
    let plant = by_name("Pine needles").unwrap();
    let t = crate::items::of_block(plant);
    let base = IVec3::new(
        crate::world::START.x as i32 + 2,
        60,
        crate::world::START.z as i32 + 2,
    );
    send(&Msg::Me {
        pos: [base.x as f32 + 1.5, base.y as f32, base.z as f32 + 1.5],
        yaw: 0.0,
        swings: 0,
        sneak: false,
        jumped: true,
    });
    let spots: Vec<IVec3> = (0..3).map(|i| base + IVec3::new(0, 0, i)).collect();
    for &s in &spots {
        app.world_mut().resource_mut::<Voxels>().set(s, plant);
    }
    for &s in &spots {
        send(&Msg::Blocks(vec![(s.x, s.y, s.z, AIR)]));
    }
    pump(
        &mut app,
        &mut carry,
        &mut pockets,
        &mut blocks,
        &mut loose,
        800,
    );
    for &s in &spots {
        assert_eq!(app.world().resource::<Voxels>().at(s), AIR, "the break went through ({blocks:?})");
    }
    assert_eq!(
        loose.iter().filter(|(thing, _)| *thing == t).count(),
        3,
        "each break left what it gives on the ground: {loose:?}"
    );
    // they stand beside it, so they pick it up: three, as the host counts
    assert_eq!(
        pockets.iter().map(|(_, n)| n).sum::<i32>(),
        3,
        "they picked up what they broke: {pockets:?}"
    );
    pockets.clear();
    // what they never had still goes back
    send(&Msg::Act(Action::Pockets {
        survival: true,
        slots: vec![(0, t, 9)],
        seen: carry.unwrap(),
    }));
    pump(
        &mut app,
        &mut carry,
        &mut pockets,
        &mut blocks,
        &mut loose,
        500,
    );
    assert_eq!(pockets, [(t, -6)], "six more than they have");
}

/// A joined game's breaks reach the host in the order the real game runs
/// its systems (the player's work, then `Sim`, then `client_net`): nothing
/// in between may throw away what the player changed.
#[test]
fn a_joined_games_break_reaches_the_host() {
    use crate::blocks::{by_name, AIR};
    use crate::{net, Sim};
    home();
    #[derive(Resource, Default)]
    struct BreakIt(Option<IVec3>);
    fn breaker(mut b: ResMut<BreakIt>, mut v: ResMut<Voxels>) {
        if let Some(p) = b.0.take() {
            v.place(p, AIR);
        }
    }
    let (sx, sz) = (crate::world::START.x as i32 + 2, crate::world::START.z as i32 + 2);
    let ground = {
        world().top(sx, sz)
    };
    let spot = IVec3::new(sx, ground + 1, sz);
    let bush = by_name("Bush").unwrap();
    let mut host = App::new();
    host.add_plugins(MinimalPlugins);
    crate::sim(&mut host, crate::SEED);
    host.insert_resource(crate::settings::Settings { name: "Ken's world".into(), ..Default::default() });
    host.update();
    let port = free_port();
    host.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();
    let mut guest = App::new();
    guest.add_plugins(MinimalPlugins);
    crate::sim(&mut guest, crate::SEED);
    guest
        .init_resource::<crate::player::Me>()
        .init_resource::<crate::mesh::ChunkEntities>()
        .init_resource::<BreakIt>()
        .insert_resource(crate::settings::Settings { name: "Drew".into(), survival: true, ..Default::default() })
        .configure_sets(Update, Sim.after(breaker))
        .add_systems(Update, breaker)
        .add_systems(Update, net::client_net.after(Sim));
    guest.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    guest.world_mut().resource_mut::<crate::player::Me>().pos = (spot.as_vec3() + Vec3::new(2.0, 0.0, 0.5)).into();
    guest.update();
    for app in [&mut host, &mut guest] {
        let mut v = app.world_mut().resource_mut::<Voxels>();
        v.set(spot, bush);
        v.changes.clear();
    }
    guest.world_mut().resource_mut::<net::Net>().join(&format!("127.0.0.1:{port}"), "Drew", None, false).unwrap();
    let t = Instant::now();
    while !host.world().resource::<net::Net>().remote_players().iter().any(|p| p.name == "Drew") {
        host.update();
        guest.update();
        assert!(t.elapsed() < Duration::from_secs(20), "Drew never got in");
        std::thread::sleep(Duration::from_millis(10));
    }
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs_f64(net::FREE_FOR + 0.5) {
        host.update();
        guest.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    // stand beside it (a leap the host takes as a trip), and let that be heard
    guest.world_mut().resource_mut::<crate::player::Me>().jumped = true;
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(500) {
        host.update();
        guest.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    guest.world_mut().resource_mut::<BreakIt>().0 = Some(spot);
    let t = Instant::now();
    // wait on progress, not the clock: a busy machine only makes it slower
    while t.elapsed() < Duration::from_secs(20) && host.world().resource::<Voxels>().at(spot) != AIR {
        host.update();
        guest.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(guest.world().resource::<Voxels>().at(spot), AIR, "Drew broke it on their own game");
    assert_eq!(host.world().resource::<Voxels>().at(spot), AIR, "and the host heard of it");
}

/// A screen creation (`side = "player"`) runs on its player's own screen in
/// anyone's world, but sees only what they see: the block they aim at and
/// themselves, never ore through rock or players out of sight, and sends
/// nothing to the host. A world can turn them off.
#[test]
fn screen_creations_see_only_what_their_player_sees() {
    use crate::halves::{Halves, Seen};
    home();
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    files.insert("potluck.toml".into(), "name = \"Peek\"\nby = \"Tests\"\nkind = \"tool\"\nside = \"player\"\nclient = \"client.luau\"\n".into());
    files.insert(
        "client.luau".into(),
        r#"local net = require("@potluck/net@0.2")
local world = require("@potluck/world@0.12")
print("aimed " .. tostring(world.block(vector.create(3, 40, 3))))
print("other " .. tostring(world.block(vector.create(4, 40, 3))))
print("found " .. tostring(world.find_block(vector.create(3, 40, 3), 16, "Stone")))
print("players " .. #world.players())
print("sent " .. tostring(pcall(net.send, "hi", 1)))
"#
        .into(),
    );
    let manifest: Manifest = toml::from_str(&files["potluck.toml"]).unwrap();
    assert!(manifest.on_screen_only());
    let peek = Creation { id: "peek".into(), manifest, files, dir: None, origin: Origin::Mine, stamp: 0, knobs: BTreeMap::new(), code: None, all_ages: false };
    let mut lib = Library::default();
    lib.list.insert("peek".into(), peek);
    lib.screens.push("peek".into());
    let mut voxels = world();
    voxels.set(IVec3::new(3, 40, 3), crate::blocks::STONE);
    voxels.set(IVec3::new(4, 40, 3), crate::blocks::STONE);
    let ada = PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::new(3.5, 41.0, 5.5) };
    let bo = PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::new(30.5, 41.0, 5.5) };
    let seen = Seen { voxels: &voxels, players: vec![ada.clone(), bo], look: Vec3::NEG_Z, aim: Some(IVec3::new(3, 40, 3)) };
    let mut h = Halves::default();
    h.sync(Some(&lib), &ada, Some(&seen), false);
    assert!(h.list.is_empty(), "a world can turn them off");
    h.sync(Some(&lib), &ada, Some(&seen), true);
    h.take();
    let half = &h.list["peek"];
    assert_eq!(half.error, None, "{:?}", half.log);
    let log = half.log.join("\n");
    assert!(log.contains("aimed Stone"), "what they aim at: {log}");
    assert!(log.contains("other nil") && log.contains("found nil"), "nothing else: {log}");
    assert!(log.contains("players 1"), "only themselves: {log}");
    assert!(log.contains("sent false"), "nothing to the host: {log}");
}

/// The game's last blocks sit below the items' ids: concrete and
/// terracotta in every color, panes and bars, ladders, banners, and a fence
/// and a gate for every wood, each found by name and turning as it should.
#[test]
fn building_blocks_fill_the_last_ids() {
    use crate::blocks::*;
    assert_eq!((FIRST_MORE, GAME_BLOCKS, FIRST_MADE, MADE_BLOCKS, MAX_BLOCKS), (1792, 2048, 8192, 8192, 16384));
    assert_eq!(block(CONCRETE + 5).name, "Red concrete");
    assert_eq!(block(COLORED_TERRACOTTA).name, "White terracotta");
    assert_eq!(block(GLASS_PANE).name, "Glass pane");
    assert_eq!(block(STAINED_PANE + 12).name, "Blue stained glass pane");
    assert_eq!(block(IRON_BARS).name, "Iron bars");
    assert_eq!(block(fence_id(1)).name, "Birch fence");
    assert_eq!(fence_id(0), FENCE);
    assert_eq!(block(gate_id(0, false, 0)).name, "Fence gate");
    assert_eq!(block(gate_id(10, true, 3)).name, "Duskwood fence gate");
    assert_eq!(block(banner_id(15, 2)).name, "Pink banner");
    assert!(made(FIRST_MORE).is_none(), "not a creation's");
    let more: Vec<BlockId> = game_ids().filter(|&id| id >= FIRST_MORE).collect();
    // concrete and terracotta, a pane and bars, stained panes, ladders,
    // signs (on posts and walls), a pot, frames, shelves, banners, fences
    // and gates, and the torch on a wall
    assert_eq!(more.len(), 16 * 2 + 2 + 16 + 4 + (4 + 4 + 1 + 4 + 4) + 16 * 4 + 10 + 11 * 8 + 4);
    for &id in &more {
        assert_eq!(by_name(block(id).name), Some(base(id)), "{}", block(id).name);
    }
    // turning keeps a gate open; what's carried is the shut one facing north
    let g = gate_id(3, true, 1);
    assert_eq!(turned(g, 2), gate_id(3, true, 2));
    assert_eq!(base(g), gate_id(3, false, 0));
    assert_eq!(turned(LADDER, 3), LADDER + 3);
    assert_eq!(turned(banner_id(4, 0), 1), banner_id(4, 1));
    assert_eq!(opened(gate_id(2, false, 1), true), Some(gate_id(2, true, 1)));
    assert!(is_solid(gate_id(2, false, 1)) && !is_solid(gate_id(2, true, 1)), "shut gates keep things in");
    assert!(!is_solid(LADDER) && is_climbable(LADDER + 2) && is_climbable(VINES));
    assert_eq!(use_verb(block(gate_id(5, false, 0)).name), Some("Open"));
    // a W4 world's made blocks still land in creations' room, and past it go
    assert_eq!(w4_id(1024 + 511), FIRST_MADE + 511);
    assert_eq!(w4_id(1024 + 512), AIR);
    // and a W5 world's, which began at 1280, move up to the wide range
    assert_eq!((w5_id(1280), w5_id(1280 + 511), w5_id(FIRST_MORE), w5_id(1279)), (FIRST_MADE, FIRST_MADE + 511, FIRST_MORE, 1279));
    // the Colors page has them all, in the colors' order
    let colors = crate::ui::block_shelf("Colors");
    for id in [CONCRETE, COLORED_TERRACOTTA + 15, STAINED_PANE + 3, banner_id(7, 0)] {
        assert!(colors.contains(&id), "{} on Colors", block(id).name);
    }
}

/// Fences join fences of any wood and gates across their line, panes join
/// panes and bars, and walls join walls of other stones.
#[test]
fn fences_panes_and_walls_join_their_kind() {
    use crate::blocks::*;
    let fence = WOODS.len() - 1;
    let rail = |id: BlockId, d: usize, n: BlockId| block(id).model.iter().any(|b| b.when == When::Joins(d) && b.when.holds(id, |k| if k == d { n } else { AIR }));
    assert!(rail(FENCE, 0, fence_id(fence)), "oak to duskwood");
    // a gate facing north runs east to west: fences join it from the east, not the south
    assert!(rail(FENCE, 1, gate_id(2, false, 0)));
    assert!(!rail(FENCE, 5, gate_id(2, false, 0)));
    assert!(rail(FENCE, 5, gate_id(2, true, 1)));
    assert!(rail(GLASS_PANE, 4, IRON_BARS) && rail(STAINED_PANE, 0, GLASS_PANE));
    assert!(!rail(GLASS_PANE, 4, FENCE) && !rail(FENCE, 4, GLASS_PANE));
    let wall = |b: BlockId| shaped_as(b, Form::Wall).unwrap();
    assert!(rail(wall(COBBLE), 0, wall(STONE_BRICKS)));
    // creatures never step up onto a gate
    assert!(is_fence(fence_id(4)) && !is_fence(gate_id(0, false, 0)));
}

/// On a ladder, moving or jumping climbs, crouching holds on, letting go
/// slides down gently, and coming down one never hurts.
#[test]
fn players_climb_ladders() {
    use crate::blocks::{LADDER, STONE};
    use crate::input::Controls;
    use crate::player::Me;
    let mut app = pool();
    {
        let mut v = app.world_mut().resource_mut::<Voxels>();
        for y in 18..40 {
            v.set(IVec3::new(30, y, 4), STONE);
        }
        for y in 18..30 {
            v.set(IVec3::new(30, y, 5), LADDER);
        }
    }
    app.world_mut().resource_mut::<Me>().pos = Vec3::new(30.5, 18.0, 5.6);
    swim_for(&mut app, 0.5);
    let y = |app: &App| app.world().resource::<Me>().pos.y;
    let start = y(&app);
    app.world_mut().resource_mut::<Controls>().jump = true;
    swim_for(&mut app, 2.0);
    assert!(y(&app) > start + 5.0, "climbed from {start} to {}", y(&app));
    app.world_mut().resource_mut::<Controls>().jump = false;
    app.world_mut().resource_mut::<Controls>().crouch = true;
    swim_for(&mut app, 0.3);
    let held = y(&app);
    swim_for(&mut app, 1.0);
    assert!((y(&app) - held).abs() < 0.05, "held at {held}, now {}", y(&app));
    app.world_mut().resource_mut::<Controls>().crouch = false;
    let health = app.world().resource::<Me>().health;
    swim_for(&mut app, 0.5);
    let down = held - y(&app);
    assert!(down > 0.5 && down < 1.5, "slid {down}");
    swim_for(&mut app, 8.0);
    assert!((y(&app) - 18.0).abs() < 0.05, "down at the foot: {}", y(&app));
    assert_eq!(app.world().resource::<Me>().health, health, "no fall");
}

/// Signs, flower pots, item frames and shelves: what each takes, what goes
/// on and comes off, and a sign's lines kept tidy. Notes are kept in saves
/// (older saves with none still load), go when their block does, and on
/// the host a survival player's own things go on and come back.
#[test]
fn signs_pots_frames_and_shelves_hold_what_is_put_on_them() {
    use crate::blocks::{self, AIR, FLOWER_POT, ITEM_FRAME, SHELF, SIGN, WALL_SIGN};
    use crate::game::{Action, Actions};
    use crate::holders::{self, Holder, Used};
    use crate::player::Me;
    use bevy::ecs::system::RunSystemOnce;
    assert_eq!(blocks::by_name("Sign"), Some(SIGN));
    assert_eq!((blocks::block(WALL_SIGN + 2).name, blocks::block(WALL_SIGN + 2).carried), ("Sign", SIGN), "a sign on a wall carries as the sign");
    assert_eq!(holders::holder(WALL_SIGN + 2), Some(Holder::WallSign));
    assert_eq!(blocks::turned(ITEM_FRAME, 3), ITEM_FRAME + 3);
    for (name, verb) in [("Sign", "Write"), ("Flower pot", "Plant"), ("Item frame", "Put"), ("Shelf", "Put")] {
        assert!(blocks::by_name(name).is_some(), "{name}");
        assert_eq!(blocks::use_verb(name), Some(verb), "{name}");
    }
    assert_eq!(crate::sound::material(FLOWER_POT), crate::sound::Material::Hard, "a flower pot is clay");
    let t = |n: &str| crate::items::by_name(n).unwrap_or_else(|| panic!("{n}"));
    assert!(Holder::Pot.takes(t("Red flower")) && !Holder::Pot.takes(t("Stone")), "pots take plants");
    assert!(Holder::Frame.takes(t("Iron pickaxe")) && Holder::Shelf.takes(t("Stone")) && !Holder::Sign.takes(t("Stone")));

    // three things on a shelf, then the last comes off
    let mut v = Voxels::empty(1);
    let shelf = IVec3::new(3, 20, 3);
    v.set(shelf, SHELF + 1);
    for n in ["Stone", "Apple", "Torch"] {
        assert_eq!(holders::use_holder(&mut v, shelf, t(n)), Used::Put(t(n)), "{n}");
    }
    assert!(!holders::room_for(&v, shelf, t("Stone")));
    assert_eq!(holders::use_holder(&mut v, shelf, t("Stone")), Used::Took(t("Torch")), "full, the last comes off");
    // a sign's lines are four at most, each what fits
    let sign = IVec3::new(5, 20, 3);
    v.set(sign, SIGN + 1);
    let lines: Vec<String> = ["Welcome to the", "  Old Mill, friends of every kind  ", "", "", "and a fifth"].map(String::from).to_vec();
    assert!(holders::write(&mut v, sign, holders::tidy(&lines)));
    assert_eq!(v.notes[&sign].lines, ["Welcome to the", "Old Mill, frien"]);
    assert!(!holders::write(&mut v, shelf, vec!["Not a sign".into()]));
    assert!(holders::writing_image(&v.notes[&sign].lines).data.as_ref().is_some_and(|d| d.chunks(4).any(|p| p[3] > 200)), "the writing is drawn");
    assert_eq!(crate::net::note_news(&mut v).map(|n| n.len()), Some(2), "both are sent, once each");
    assert!(crate::net::note_news(&mut v).is_none());
    // kept in saves
    let back = Voxels::decode(1, &v.encode()).expect("loads");
    assert_eq!(back.notes, v.notes);
    // a holder that goes takes its note, for whoever broke it
    v.set(shelf, AIR);
    assert!(!v.notes.contains_key(&shelf));
    assert_eq!(v.dropped.iter().find(|(p, _)| *p == shelf).map(|(_, n)| n.things.clone()), Some(vec!["Stone".to_string(), "Apple".to_string()]));

    // on the host: a survival player plants a flower and takes it back,
    // writes on a sign, and breaks a frame to get what it held
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..default() }).insert_resource(Me::default());
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    let at = app.world().resource::<Me>().pos.floor().as_ivec3() + IVec3::new(2, 0, 0);
    let (pot, sign, frame) = (at, at + IVec3::Z, at - IVec3::Z);
    {
        let mut w = app.world_mut().resource_mut::<Voxels>();
        w.set(pot, FLOWER_POT);
        w.set(sign, SIGN);
        w.set(frame, ITEM_FRAME);
    }
    let my_id = app.world().resource::<crate::net::Net>().my_id;
    let flower = t("Red flower");
    app.world_mut().resource_mut::<crate::script::Scripts>().carry(my_id, true, &[(flower, 2), (t("Apple"), 1)], 1_000_000);
    let mut act = |app: &mut App, a: Action| {
        app.world_mut().resource_mut::<Actions>().0.push((my_id, a));
        app.world_mut().run_system_once(crate::game::host_step).unwrap();
    };
    act(&mut app, Action::Held(flower));
    act(&mut app, Action::UseBlock(pot.to_array()));
    assert_eq!(app.world().resource::<Voxels>().notes.get(&pot).map(|n| n.things.clone()), Some(vec!["Red flower".to_string()]));
    assert_eq!(app.world().resource::<crate::script::Scripts>().carried(my_id, flower), 1, "planted from their pockets");
    act(&mut app, Action::UseBlock(pot.to_array()));
    assert!(!app.world().resource::<Voxels>().notes.contains_key(&pot), "full, it comes back out");
    assert_eq!(app.world().resource::<crate::script::Scripts>().carried(my_id, flower), 2);
    act(&mut app, Action::Write { at: sign.to_array(), lines: vec!["Ken's farm".into(), "".into(), "Keep out!".into()] });
    assert_eq!(app.world().resource::<Voxels>().notes[&sign].lines, ["Ken's farm", "", "Keep out!"]);
    act(&mut app, Action::Write { at: frame.to_array(), lines: vec!["Not a sign".into()] });
    assert!(!app.world().resource::<Voxels>().notes.contains_key(&frame), "only signs are written on");
    act(&mut app, Action::Held(t("Apple")));
    act(&mut app, Action::UseBlock(frame.to_array()));
    assert_eq!(app.world().resource::<crate::script::Scripts>().carried(my_id, t("Apple")), 0);
    // this game's own player breaks the frame (as `player::build` does)
    let done = app.world_mut().resource_mut::<Voxels>().place(frame, AIR);
    app.world_mut().resource_mut::<Me>().built.extend(done);
    app.world_mut().run_system_once(crate::game::host_step).unwrap();
    assert_eq!(app.world().resource::<crate::script::Scripts>().carried(my_id, t("Apple")), 1, "the apple comes back");
    assert!(app.world().resource::<Voxels>().dropped.is_empty());
    // a younger player's sign stays blank
    app.world_mut().resource_mut::<crate::settings::Settings>().young = true;
    act(&mut app, Action::Write { at: sign.to_array(), lines: vec!["Hello".into()] });
    assert_eq!(app.world().resource::<Voxels>().notes[&sign].lines[0], "Ken's farm");
}

/// A listed server keeps where its ores are to itself: they lie by its own
/// key, a guest's game makes none, and what it sends a guest shows only
/// the ores anyone could see.
#[test]
fn a_server_can_keep_its_ores_to_itself() {
    use crate::underground::{is_ore, with_ores};
    let k = IVec2::new(20, 20);
    let ores_in = |c: &crate::world::Column| {
        let mut n = 0;
        c.each(is_ore, |_, _, _, _| n += 1);
        n
    };
    let plain = crate::world::column(crate::SEED, k);
    let keyed = with_ores(Some(0x5eed), || crate::world::column(crate::SEED, k));
    let none = with_ores(None, || crate::world::column(crate::SEED, k));
    assert!(ores_in(&plain) > 0 && ores_in(&keyed) > 0);
    assert_eq!(ores_in(&none), 0, "a guest's game makes no ores");
    let mut same = 0;
    plain.each(is_ore, |x, y, z, b| same += (keyed.get(x, y, z) == b) as i32);
    assert!(same < ores_in(&plain) / 4, "the key moves them: {same} of {} stayed", ores_in(&plain));
    // dig into the rock beside ores, and send the world as a guest gets it
    let mut w = crate::world::generate_with(crate::SEED, Some(0x5eed));
    assert!(w.secret_ores());
    let mut ore_at = None;
    for y in -60..0 {
        for x in 0..32 {
            let p = IVec3::new(x + 64, y, 64);
            if ore_at.is_none() && is_ore(w.at(p)) {
                ore_at = Some(p);
            }
        }
    }
    let ore_at = ore_at.expect("an ore under the island");
    w.set(ore_at + IVec3::Y, crate::blocks::AIR);
    assert!(w.ores_beside(ore_at + IVec3::Y).iter().any(|(p, _)| *p == ore_at), "opening beside it shows it");
    let got = with_ores(None, || Voxels::decode(crate::SEED, &w.encode_hiding_ores())).unwrap();
    assert!(is_ore(got.at(ore_at)), "the one in view comes along");
    let col = crate::world::key_of(ore_at.x, ore_at.z);
    let (mut shown, mut hidden) = (0, 0);
    for y in crate::world::MIN_Y + 1..crate::world::WY - 1 {
        for z in col.y * 32..col.y * 32 + 32 {
            for x in col.x * 32..col.x * 32 + 32 {
                let p = IVec3::new(x, y, z);
                if is_ore(w.at(p)) {
                    let open = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z].iter().any(|d| !crate::blocks::is_opaque(w.at(p + *d)));
                    if is_ore(got.at(p)) { shown += 1 } else { hidden += 1 }
                    assert!(open || !is_ore(got.at(p)), "hidden ore sent at {p}");
                }
            }
        }
    }
    assert!(shown >= 1 && hidden > 0, "{shown} shown, {hidden} hidden");
}

/// A younger player's game leaves a world that runs creations the market
/// hasn't checked for all ages, unless a parent allowed it.
#[test]
fn younger_players_stay_out_of_worlds_with_unchecked_creations() {
    use crate::net::{self, Role};
    use crate::settings::Settings;
    use crate::waypoints::Travel;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { name: "Ken's world".into(), ..Default::default() });
    app.update();
    app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
        let c = creation("local n = 1");
        s.start(&c, &mut w.resource_mut::<Herd>()).unwrap();
        let mut lib = w.resource_mut::<Library>();
        lib.list.insert(c.id.clone(), c.clone());
        lib.running.push(c.id.clone());
    });
    let port = free_port();
    app.world_mut().resource_mut::<net::Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: Default::default() }).unwrap();
    let kid = |unchecked: bool| {
        let mut k = App::new();
        k.add_plugins(MinimalPlugins);
        crate::sim(&mut k, crate::SEED);
        k.init_resource::<crate::player::Me>().init_resource::<crate::mesh::ChunkEntities>().init_resource::<Travel>().insert_resource(crate::KnobEdits::default()).add_systems(Update, net::client_net);
        k.insert_resource(Settings { name: "Cy".into(), young: true, unchecked, ..Default::default() });
        k.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
        k.update();
        k.world_mut().resource_mut::<net::Net>().join(&format!("127.0.0.1:{port}"), "Cy", None, true).unwrap();
        k
    };
    let in_world = |k: &App| matches!(k.world().resource::<net::Net>().role, Role::Client(_));
    let running = |k: &App| k.world().resource::<Library>().running.contains(&"test".to_string());
    let mut cy = kid(false);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && in_world(&cy) {
        app.update();
        cy.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!in_world(&cy), "Cy's game left");
    assert!(cy.world().resource::<crate::ui::Focus>().status.contains("checked for all ages"), "{}", cy.world().resource::<crate::ui::Focus>().status);
    // with a parent's OK they stay
    let mut cy = kid(true);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) && !running(&cy) {
        app.update();
        cy.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(in_world(&cy) && running(&cy), "Cy's in, with it running");
}

/// Every name the base goals look for is a block or item the game or a base
/// creation makes, so a goal can't wait for something that doesn't exist.
#[test]
fn base_goals_name_things_that_exist() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../creations");
    let mut made = std::collections::BTreeSet::new();
    for e in std::fs::read_dir(&root).unwrap().flatten() {
        if let Ok(toml) = std::fs::read_to_string(e.path().join("potluck.toml")) {
            for line in toml.lines() {
                // a block or item with no name of its own is called by its key
                if let Some(k) = line.strip_prefix("[blocks.").or_else(|| line.strip_prefix("[items.")).and_then(|l| l.strip_suffix(']')) {
                    let k = k.replace('_', " ");
                    let mut c = k.chars();
                    made.insert(c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default());
                }
                if let Some(n) = line.strip_prefix("name = \"").and_then(|l| l.strip_suffix('"')) {
                    made.insert(n.to_string());
                }
            }
        }
    }
    // goals for things another thread is adding end their line with "-- later"
    let src: String = std::fs::read_to_string(root.join("goals/goals.luau")).unwrap().lines().filter(|l| !l.contains("-- later")).collect::<Vec<_>>().join("\n");
    let mut checked = 0;
    let mut missing: Vec<String> = vec![];
    // names in { ... } after used, broke, placed, any, and the BREWS list
    let mut lists = vec![];
    for key in ["used = {", "broke = {", "placed = {", "any = {", "local BREWS = {", "local DOORS = {", "local BEDS = {", "local LIGHTS = {", "local GENERATORS = {", "local CONSUMERS = {", "local CROPS = {", "local RIPE = {", "scene = {"] {
        let mut rest = src.as_str();
        while let Some(i) = rest.find(key) {
            let after = &rest[i + key.len()..];
            let end = after.find('}').unwrap();
            lists.push(after[..end].to_string());
            rest = &after[end..];
        }
    }
    for list in lists {
        for name in list.split('"').skip(1).step_by(2) {
            if name.starts_with('*') {
                continue;
            }
            checked += 1;
            if crate::items::by_name(name).is_none() && !made.contains(name) {
                missing.push(name.to_string());
            }
        }
    }
    assert!(missing.is_empty(), "goals look for things nothing makes: {missing:?}");
    assert!(checked > 150, "checked {checked} names");
}

/// Every goal's parent is a goal of the base list, and following parents
/// always ends: no goal waits on itself.
#[test]
fn base_goals_chain_up_without_loops() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../creations");
    let src = std::fs::read_to_string(root.join("goals/goals.luau")).unwrap();
    let mut after: std::collections::BTreeMap<String, String> = Default::default();
    let mut groups = std::collections::BTreeSet::new();
    for line in src.lines().filter(|l| l.trim_start().starts_with("{ id = \"")) {
        let get = |k: &str| line.split(&format!("{k} = \"")).nth(1).and_then(|r| r.split('"').next()).map(String::from);
        let id = get("id").unwrap();
        after.insert(id, get("after").unwrap_or_default());
        groups.insert(line.split("group = ").nth(1).unwrap().split(',').next().unwrap().to_string());
    }
    assert!(after.len() > 100 && after.len() <= crate::goals::MAX_GOALS, "{} goals", after.len());
    assert!(groups.len() >= 10, "categories: {groups:?}");
    for (id, parent) in &after {
        let mut at = parent.clone();
        let mut steps = 0;
        // another creation's goal (`creation/id`) is that creation's to list
        while !at.is_empty() && !at.contains('/') {
            assert!(after.contains_key(&at), "{id} comes after {at}, which isn't a goal");
            at = after[&at].clone();
            steps += 1;
            assert!(steps < 40, "{id} is in a loop");
        }
    }
}

#[test]
fn give_and_fly_parse_complete_and_check_who_may() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{candidates, host, picked, read, tab, Answer, Command, Player, Tab, Words};
    let parse = |t: &str| read(t, &Words { players: &["Ken".to_string(), "Drew".to_string()], op: true, owner: true, staff: true, maker: false, cheats: true, creatures: &[], everyone: true, given: None });
    assert_eq!(parse("/give ken Stone 5"), Some(Ok(Command::Give { to: "Ken".into(), item: "Stone".into(), n: 5 })));
    assert!(matches!(parse("/give"), Some(Err(_))));
    assert_eq!(parse("/fly"), Some(Ok(Command::Fly { name: String::new(), on: None })));
    assert_eq!(parse("/fly drew off"), Some(Ok(Command::Fly { name: "Drew".into(), on: Some(false) })));
    assert_eq!(parse("/fly ON"), Some(Ok(Command::Fly { name: String::new(), on: Some(true) })));
    let names = vec!["Ken".to_string(), "Drew".to_string(), "Mary Jane".to_string()];
    let ops = Words { players: &names, op: true, owner: true, staff: true, maker: false, cheats: true, creatures: &[], everyone: true, given: None };
    let plain = Words { players: &names, op: false, owner: false, staff: false, maker: false, cheats: true, creatures: &[], everyone: true, given: None };
    // tab: one way finishes, many open the selector, ops' commands stay hidden
    assert_eq!(tab("/gi", &ops), Tab::Text("/give ".into()));
    assert_eq!(tab("/gi", &plain), Tab::Nothing);
    assert_eq!(tab("/give d", &ops), Tab::Text("/give Drew ".into()));
    assert_eq!(tab("/give ", &ops), Tab::Pick);
    assert_eq!(candidates("/give mary j", &ops).1, ["Mary Jane"]);
    let (at, items) = candidates("/give Ken Ston", &ops);
    assert_eq!(at, "/give Ken ".len());
    assert!(items.iter().any(|i| i == "Stone"), "{items:?}");
    let (_, q) = candidates("/give Ken Stone ", &ops);
    assert!(q.contains(&"5".to_string()));
    assert_eq!(picked("/give ", &ops, "Ken"), "/give Ken ");
    assert_eq!(candidates("/fly ", &ops).1.len(), 5);
    assert_eq!(candidates("/fly ", &plain).1, ["on", "off"]);
    assert_eq!(candidates("/fly drew ", &ops).1, ["on", "off"]);
    // the host: ops give and let others fly, others can't
    let at = |id: u32, name: &str, op: bool| Player { id, name: name.into(), op, ..Default::default() };
    let here = vec![at(1, "Ken", true), at(2, "Drew", false), at(3, "Boss", true)];
    let mut chat = Chat::default();
    let mut ask = |id: u32, name: &str, text: &str| host(&mut chat, crate::commands::Asked { who: Speaker { id, name, young: false }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    match ask(1, "Ken", "/give Drew Stone 5").unwrap().as_slice() {
        [Answer::Give { to: 2, n: 5, by: 1, .. }] => {}
        other => panic!("{other:?}"),
    }
    assert!(matches!(ask(1, "Ken", "/give Drew Stone").unwrap().as_slice(), [Answer::Give { n: 1, .. }]));
    assert!(ask(1, "Ken", "/give Drew Nonsuch 2").is_err());
    assert!(ask(1, "Ken", "/give Drew Stone 0").is_err());
    // /home goes to the Hearths creation for anyone, younger players too
    assert!(matches!(parse("/home"), Some(Ok(Command::Home))));
    assert!(matches!(ask(2, "Drew", "/home").unwrap().as_slice(), [Answer::Home { who: 2 }]));
    assert!(candidates("/ho", &plain).1.contains(&"/home".to_string()));
    assert!(ask(1, "Ken", "/give Nobody Stone").is_err());
    assert!(ask(2, "Drew", "/give Drew Stone").is_err(), "not an op");
    let a = ask(1, "Ken", "/fly Drew").unwrap();
    assert!(matches!(a[0], Answer::Fly { who: 2, allowed: Some(true) }));
    let a = ask(1, "Ken", "/fly Drew on").unwrap();
    assert!(matches!(a[0], Answer::Fly { who: 2, allowed: Some(true) }));
    assert!(ask(1, "Ken", "/fly Drew off").is_err(), "can't fly already");
    assert!(ask(1, "Ken", "/fly Boss").is_err(), "ops always fly");
    assert!(ask(2, "Drew", "/fly Drew on").is_err(), "only ops say who may fly");
}

#[test]
fn time_weather_and_season_commands_are_ops_only_and_like_minecraft() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{candidates, clock_of, host, read, ticks_of, Answer, Command, Player, SeasonHow, TimeHow, Words};
    use crate::sky::{Kind, Season};
    let parse = |t: &str| read(t, &Words { players: &[], op: true, owner: true, staff: true, maker: false, cheats: true, creatures: &[], everyone: true, given: None });
    assert!(matches!(parse("/time set noon"), Some(Ok(Command::Time(_)))));
    assert!(matches!(parse("/time"), Some(Err(_))));
    assert!(matches!(parse("/weather rain"), Some(Ok(Command::Weather { .. }))));
    assert!(matches!(parse("/season"), Some(Err(_))));
    // minecraft's ticks: 0 sunrise, 6000 noon, 12000 sunset, 18000 midnight
    assert_eq!(clock_of(6000.0), 0.5);
    assert_eq!(clock_of(18000.0), 0.0);
    assert_eq!(ticks_of(0.5), 6000);
    assert_eq!(ticks_of(clock_of(1000.0)), 1000);
    let at = |id: u32, name: &str, op: bool| Player { id, name: name.into(), op, ..Default::default() };
    let here = vec![at(1, "Ken", true), at(2, "Drew", false)];
    let mut chat = Chat::default();
    let mut ask = |id: u32, name: &str, text: &str| host(&mut chat, crate::commands::Asked { who: Speaker { id, name, young: false }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    let one = |a: Vec<Answer>| a.into_iter().next().unwrap();
    assert!(matches!(one(ask(1, "Ken", "/time set midnight").unwrap()), Answer::Time { how: TimeHow::Set(t), .. } if t == 0.0));
    assert!(matches!(one(ask(1, "Ken", "/time set 6000").unwrap()), Answer::Time { how: TimeHow::Set(t), .. } if t == 0.5));
    assert!(matches!(one(ask(1, "Ken", "/time add 0.5d").unwrap()), Answer::Time { how: TimeHow::Add(t), .. } if (t - 0.5).abs() < 1e-6));
    assert!(matches!(one(ask(1, "Ken", "/time add 60s").unwrap()), Answer::Time { how: TimeHow::Add(_), .. }));
    assert!(matches!(one(ask(1, "Ken", "/time query daytime").unwrap()), Answer::Time { how: TimeHow::Query, .. }));
    assert!(ask(1, "Ken", "/time set later").is_err());
    assert!(ask(1, "Ken", "/time set -5").is_err());
    assert!(ask(2, "Drew", "/time set day").is_err(), "not an op");
    match one(ask(1, "Ken", "/weather thunder 30s").unwrap()) {
        Answer::Weather { kind: Kind::Storm, seconds: Some(s), .. } => assert_eq!(s, 30.0),
        other => panic!("{other:?}"),
    }
    assert!(matches!(one(ask(1, "Ken", "/weather clear").unwrap()), Answer::Weather { kind: Kind::Clear, seconds: None, .. }));
    assert!(ask(1, "Ken", "/weather hail").is_err());
    assert!(ask(1, "Ken", "/weather rain 0").is_err());
    assert!(ask(2, "Drew", "/weather clear").is_err());
    assert!(matches!(one(ask(1, "Ken", "/season set winter").unwrap()), Answer::Season { how: SeasonHow::Set(Season::Winter), .. }));
    assert!(matches!(one(ask(1, "Ken", "/season set fall").unwrap()), Answer::Season { how: SeasonHow::Set(Season::Autumn), .. }));
    assert!(matches!(one(ask(1, "Ken", "/season set auto").unwrap()), Answer::Season { how: SeasonHow::Auto, .. }));
    assert!(matches!(one(ask(1, "Ken", "/season query").unwrap()), Answer::Season { how: SeasonHow::Query, .. }));
    assert!(ask(1, "Ken", "/season set monsoon").is_err());
    assert!(ask(2, "Drew", "/season query").is_err());
    // tab
    let names = vec!["Ken".to_string()];
    let ops = Words { players: &names, op: true, owner: true, staff: true, maker: false, cheats: true, creatures: &[], everyone: true, given: None };
    let plain = Words { players: &names, op: false, owner: false, staff: false, maker: false, cheats: true, creatures: &[], everyone: true, given: None };
    assert_eq!(candidates("/time set n", &ops).1, ["noon", "night"]);
    assert_eq!(candidates("/weather t", &ops).1, ["thunder"]);
    assert_eq!(candidates("/season set w", &ops).1, ["winter"]);
    assert!(candidates("/weather ", &plain).1.is_empty());
    assert!(!candidates("/", &plain).1.contains(&"/time".to_string()));
    assert!(candidates("/", &ops).1.contains(&"/time".to_string()));
}

#[test]
fn an_ops_weather_holds_against_creations_then_gives_way_and_season_holds() {
    use crate::script::Scripts;
    use crate::sky::{Kind, Season};
    let mut scripts = Scripts::default();
    let before = scripts.sky();
    scripts.hold_weather(Kind::Storm, 1.0, 10.0);
    assert_eq!(scripts.sky().kind, Kind::Storm);
    assert!(scripts.weather_held().is_some());
    scripts.tick_weather(4.0);
    assert_eq!(scripts.sky().kind, Kind::Storm);
    scripts.tick_weather(7.0);
    assert!(scripts.weather_held().is_none());
    assert_eq!(scripts.sky().kind, before.kind, "back to what creations said");
    scripts.lock_season(Some(Season::Winter));
    assert_eq!(scripts.sky().season, Season::Winter);
    assert_eq!(scripts.season_locked(), Some(Season::Winter));
    scripts.lock_season(None);
    assert_eq!(scripts.season_locked(), None);
}

#[test]
fn enter_in_the_chat_field_sends_even_for_a_command() {
    use crate::ui::{Act, Focus};
    let mut focus = Focus::default();
    focus.fields.insert("say".into(), "/help".into());
    let chat = crate::chat::Chat::default();
    let items = crate::chat::items(&focus, &chat, true, &crate::settings::Settings::default());
    assert_eq!(crate::keyboard::after(&items, "say", "/help"), Some(Act::Say("/help".into())));
}

/// F5 goes round the three views, the camera stands four blocks off in the
/// open, never inside a wall, and in front it faces back at the player.
#[test]
fn the_camera_cycles_and_keeps_out_of_walls() {
    use crate::player::{third_camera, View, VIEW_DISTANCE};
    assert_eq!(View::First.next(), View::Back);
    assert_eq!(View::Back.next(), View::Front);
    assert_eq!(View::Front.next(), View::First);
    let mut w = Voxels::empty(1);
    let eye = Vec3::new(16.5, 20.0, 16.5);
    let (yaw, pitch) = (0.7f32, 0.3f32);
    let look = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0) * Vec3::NEG_Z;
    let (p, _) = third_camera(&w, eye, yaw, pitch, View::First);
    assert_eq!(p, eye);
    let (p, r) = third_camera(&w, eye, yaw, pitch, View::Back);
    assert!(((p - eye).length() - VIEW_DISTANCE).abs() < 0.01 && (p - eye).dot(look) < 0.0);
    assert!((r * Vec3::NEG_Z).dot(look) > 0.99, "behind, it looks the way you do");
    let (p, r) = third_camera(&w, eye, yaw, pitch, View::Front);
    assert!(((p - eye).length() - VIEW_DISTANCE).abs() < 0.01 && (p - eye).dot(look) > 0.0);
    assert!((r * Vec3::NEG_Z).dot(look) < -0.99, "in front, it looks back at the player");
    assert!((r * Vec3::X).y.abs() < 1e-4, "the horizon stays level");
    // a wall right behind and in front brings it in close, outside the blocks
    for dx in -6..=6 {
        for dz in -6..=6 {
            for dy in -6..=6 {
                if (dx, dy, dz) != (0, 0, 0) && (dx as i32).abs().max((dz as i32).abs()).max((dy as i32).abs()) == 2 {
                    w.set(IVec3::new(16 + dx, 20 + dy, 16 + dz), crate::blocks::STONE);
                }
            }
        }
    }
    for view in [View::Back, View::Front] {
        let (p, _) = third_camera(&w, eye, yaw, pitch, view);
        assert!((p - eye).length() < 2.0 && !crate::blocks::is_solid(w.at(p.floor().as_ivec3())), "{view:?} {p}");
    }
}

/// Pieces: a blank one for each slot passes the checks, the file and its id
/// come back the same, what the checks refuse is refused with a reason (the
/// outline, too many boxes, too many colors, odd pictures, see-through
/// pixels anywhere but hair and glasses), pixels are the same size on every
/// part, a ray finds the pixel it hits, painting changes only that pixel,
/// and a piece draws as painted parts on a person.
#[test]
fn pieces_are_checked_painted_and_drawn() {
    use crate::pieces::{face_pixels, Piece, Slot, MAX_BOXES, MAX_COLOURS, PIXELS, SLOTS};
    use bevy::math::Vec3;
    for slot in SLOTS {
        let p = Piece::blank(slot, "Plain one", [200, 40, 40]);
        assert_eq!(p.check(), Ok(()), "{}", slot.key());
        let bytes = p.to_bytes();
        assert!(bytes.len() < 4000, "{} bytes", bytes.len());
        let back = Piece::from_bytes(&bytes).unwrap();
        assert_eq!(back, p);
        assert_eq!(back.id(), p.id());
        assert_eq!(p.id().len(), 64);
    }
    // the same size of pixel on every part: a face has PIXELS a sixteenth
    let hair = Piece::blank(Slot::Hair, "Cap", [0, 0, 0]);
    let b = &hair.boxes[0];
    let px = face_pixels(b.size);
    assert_eq!(px[2], (b.size[0] * PIXELS, b.size[1] * PIXELS));
    assert_eq!(px[4], (b.size[0] * PIXELS, b.size[2] * PIXELS));
    // what's refused
    let refused = |mutate: &dyn Fn(&mut Piece), what: &str| {
        let mut p = Piece::blank(Slot::Hat, "Hat", [1, 2, 3]);
        mutate(&mut p);
        let e = p.check().expect_err(what);
        assert!(!e.is_empty(), "{what}");
        let bytes = p.to_bytes();
        assert!(Piece::from_bytes(&bytes).is_err(), "{what}");
    };
    refused(&|p| p.boxes[0].min[1] = 20, "outside the outline");
    refused(&|p| p.name = String::new(), "no name");
    refused(&|p| p.name = "<script>".into(), "odd name");
    refused(&|p| { let b = p.boxes[0].clone(); p.boxes = vec![b; MAX_BOXES + 1]; }, "too many boxes");
    refused(&|p| p.palette = vec!["ffffff".into(); MAX_COLOURS + 1], "too many colors");
    refused(&|p| p.palette = vec!["zz".into()], "bad color");
    refused(&|p| p.boxes[0].faces[0].base.pop().map(|_| ()).unwrap_or(()), "short picture");
    refused(&|p| p.boxes[0].faces[2].base[0] = "1".repeat(p.boxes[0].faces[2].base[0].len()), "color outside the palette");
    refused(&|p| p.boxes[0].faces[2].base[0].replace_range(0..1, "."), "see-through on a hat");
    refused(&|p| p.boxes[0].shade = "glass".into(), "odd shade");
    refused(&|p| p.v = 2, "newer file");
    refused(&|p| p.boxes[0].size = [18, 4, 18], "outside the outline by size");
    // see-through pixels are fine in hair and glasses
    for slot in [Slot::Hair, Slot::Glasses] {
        let mut p = Piece::blank(slot, "Strands", [9, 9, 9]);
        p.boxes[0].faces[2].base[0].replace_range(0..1, ".");
        assert_eq!(p.check(), Ok(()), "{}", slot.key());
    }
    // a layer over a face has to stay near the outline, and reaches by a sixteenth
    let mut hat = Piece::blank(Slot::Hat, "Hat", [1, 2, 3]);
    let hit = hat.boxes[0].clone();
    let (omin, osize) = crate::pieces::over_box(hit.min, hit.size);
    let (w, h) = face_pixels(osize)[2];
    hat.boxes[0].faces[2].over = vec!["0".repeat(w as usize); h as usize];
    assert_eq!(hat.check(), Ok(()));
    assert_eq!(omin[0], hit.min[0] - 1);
    hat.boxes[0].faces[2].over.pop();
    assert!(hat.check().is_err());
    // a ray from the front finds the front face and its pixel; painting changes that pixel only
    let mut p = Piece::blank(Slot::Hat, "Hat", [200, 0, 0]);
    let anchor = Slot::Hat.anchor();
    let (min, size) = (p.boxes[0].min, p.boxes[0].size);
    let front_z = anchor.z + min[2] as f32 / 16.0;
    let left = anchor.x + min[0] as f32 / 16.0;
    let top = anchor.y + (min[1] + size[1] as i32) as f32 / 16.0;
    // 1.5 pixels in from the left, 0.5 pixels down from the top, looking along +z
    let from = Vec3::new(left + 1.5 * 0.5 / 16.0 + 0.001, top - 0.5 * 0.5 / 16.0, front_z - 1.0);
    let hit = p.hit(from, Vec3::Z).expect("hits the front");
    assert_eq!((hit.face, hit.x, hit.y, hit.over), (3, size[0] * 2 - 2, 0, false), "north is the front: it's seen from outside, so its left is the person's right");
    let blue = p.letter_for([0, 0, 255]).unwrap();
    assert!(p.paint(hit, blue));
    assert!(!p.paint(hit, blue), "same color changes nothing");
    assert_eq!(p.check(), Ok(()));
    let rows = &p.boxes[0].faces[3].base;
    assert_eq!(rows[0].as_bytes()[hit.x as usize], blue);
    assert_eq!(rows.iter().flat_map(|r| r.bytes()).filter(|&c| c == blue).count(), 1);
    // from behind it is the back's pixel, and hitting nothing finds nothing
    assert_eq!(p.hit(from + Vec3::Z * 2.0, -Vec3::Z).map(|h| h.face), Some(2));
    assert!(p.hit(Vec3::new(5.0, 5.0, 5.0), Vec3::Z).is_none());
    // a pixel's corners are where its pixel is: a ray at their middle, from outside, finds the pixel again
    let find = |p: &Piece, h: crate::pieces::Hit| {
        let c = p.pixel_corners(h);
        let mid = (c[0] + c[2]) / 2.0;
        let n = (c[1] - c[0]).cross(c[3] - c[0]).normalize();
        [n, -n].into_iter().filter_map(|n| p.hit(mid + n * 0.5, -n)).find(|f| f.face == h.face).map(|f| (f.face, f.x, f.y))
    };
    assert_eq!(find(&p, hit), Some((hit.face, hit.x, hit.y)));
    for face in 0..6 {
        let h = crate::pieces::Hit { boxed: 0, face, over: false, x: 2, y: 1 };
        assert_eq!(find(&p, h), Some((face, 2, 1)), "face {face}");
    }
    // a hat's pixels can't be rubbed out, a hair piece's can
    assert!(!p.paint(hit, b'.'));
    let mut hair = Piece::blank(Slot::Hair, "Hair", [9, 9, 9]);
    let hh = crate::pieces::Hit { boxed: 0, face: 2, over: false, x: 0, y: 0 };
    assert!(hair.paint(hh, b'.'));
    assert_eq!(hair.check(), Ok(()));
    // a layer over a face starts when it's painted and goes when it's empty again
    let oh = crate::pieces::Hit { boxed: 0, face: 2, over: true, x: 1, y: 1 };
    let c = hat.palette.len();
    assert!(c >= 1);
    assert!(p.paint(oh, blue));
    assert!(!p.boxes[0].faces[2].over.is_empty());
    assert_eq!(p.check(), Ok(()));
    assert!(p.paint(oh, b'.'));
    p.tidy();
    assert!(p.boxes[0].faces[2].over.is_empty());
    // saved by id, checked when read back
    home();
    let id = crate::pieces::save(&p).unwrap();
    assert_eq!(id, p.id());
    assert!(crate::pieces::drafts().iter().any(|(i, d)| *i == id && *d == p));
    // it draws: a part with a picture for each box, kept by the piece's id, over a person
    let parts = crate::pieces::parts(&p);
    assert_eq!(parts.len(), 1);
    let paint = parts[0].paint.as_ref().unwrap();
    let sheet = crate::pieces::sheet(&paint.file).expect("the picture is kept");
    let [u0, v0, u1, v1] = paint.faces[3].unwrap();
    assert!(((u1 - u0) * sheet.width() as f32 - (size[0] * 2) as f32).abs() < 0.01);
    assert!(((v1 - v0) * sheet.height() as f32 - (size[1] * 2) as f32).abs() < 0.01);
    assert!(parts[0].head && parts[0].at.y > crate::skins::HEAD_CENTRE);
    // the shared crate's anchors are where the look puts a head, a torso and a neck
    assert!((crate::pieces::HEAD_CENTRE - crate::skins::HEAD_CENTRE).abs() < 1e-4);
    assert!((crate::pieces::TORSO_CENTRE - crate::skins::TORSO_CENTRE).abs() < 1e-4);
    assert!((crate::pieces::NECK_TOP - crate::skins::NECK_TOP).abs() < 1e-4);
    // a piece worn: hair takes the place of the look's hair, a hat adds to it, and the key says which
    use crate::skins::LOOKS;
    let bare = LOOKS[0].clone();
    let n = bare.parts().len();
    let wearing = bare.clone().wearing(vec![(hair.id(), std::sync::Arc::new(hair.clone()))]);
    assert_ne!(wearing.key, bare.key);
    assert!(wearing.parts().iter().all(|q| q.name != "hair"), "the look's hair goes");
    assert!(wearing.parts().iter().any(|q| q.name == "hair piece"));
    let hatted = bare.clone().wearing(vec![(p.id(), std::sync::Arc::new(p.clone()))]);
    assert_eq!(hatted.parts().len(), n + 1);
    assert_eq!(bare.clone().wearing(vec![]).key, bare.key);
}

/// The piece painter in the maker: Make a piece starts one for the slot
/// chosen, painting changes it, Save keeps it in `pieces/` (and Done saves
/// too), the Pieces page lists it, Wear it puts it on the player's look in
/// place of another piece in its slot, and the mirror shows it.
#[test]
fn a_piece_is_painted_saved_and_worn_from_the_maker() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::pieces::{Slot, SLOTS};
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Item, Kind, WorldInfo};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let offline = Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), device: "0123456789abcdef0123456789abcdef".into(), ..Default::default() };
    app.insert_resource(offline).insert_resource(crate::player::Me::default());
    let run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let menu = |app: &App| -> (String, Vec<Item>) {
        let w = app.world();
        menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>())
    };
    run(&mut app, Act::OpenMaker);
    app.world_mut().resource_mut::<Focus>().maker_page = 2;
    // the slot: step to Hat, then start
    let hat = SLOTS.iter().position(|s| *s == Slot::Hat).unwrap();
    run(&mut app, Act::PieceSlot(hat as i8));
    assert_eq!(app.world().resource::<Focus>().new_slot, hat);
    let (_, items) = menu(&app);
    assert!(items.iter().any(|i| i.label == "Make a piece for" && matches!(&i.kind, Kind::Choice { value, .. } if value == "Hat")));
    run(&mut app, Act::NewPiece);
    let (title, items) = menu(&app);
    assert_eq!(title, "Make a piece");
    for want in ["Name", "Color", "Piece colors", "Paint", "Tool"] {
        assert!(items.iter().any(|i| i.label == want), "{want}");
    }
    // paint a pixel, in a color of the brush
    {
        let mut focus = app.world_mut().resource_mut::<Focus>();
        focus.brush = [120.0, 1.0, 1.0];
        let rgb = crate::skins::hsv_to_rgb(120.0, 1.0, 1.0);
        let d = focus.draft.as_mut().unwrap();
        let l = d.letter_for(rgb).unwrap();
        assert!(d.paint(crate::pieces::Hit { boxed: 0, face: 4, over: false, x: 3, y: 3 }, l));
        assert_eq!(d.palette.len(), 2);
        crate::ui::set_field(&mut focus, &mut Settings::default(), "piece_name", "Green hat");
        assert_eq!(focus.draft.as_ref().unwrap().name, "Green hat");
    }
    // the Color row opens the same picker, on the brush; cancel puts the color back
    let before = app.world().resource::<Focus>().brush;
    run(&mut app, Act::PickBrush);
    assert_eq!(app.world().resource::<Focus>().picking, Some(crate::ui::BRUSH_ROW));
    app.world_mut().resource_mut::<Focus>().pick_set([10, 20, 30]);
    assert_eq!(app.world().resource::<Focus>().pick_rgb(), [10, 20, 30]);
    run(&mut app, Act::PickCancel);
    assert_eq!(app.world().resource::<Focus>().brush, before);
    assert_eq!(app.world().resource::<Focus>().picking, None);
    run(&mut app, Act::BrushNext);
    // a bill: a second box, moved and made longer, and the piece stays valid
    run(&mut app, Act::Shape);
    assert_eq!(menu(&app).0, "Shape the piece");
    run(&mut app, Act::BoxAdd);
    run(&mut app, Act::BoxSize(0, 1));
    run(&mut app, Act::BoxMove(2, -1));
    {
        let focus = app.world().resource::<Focus>();
        let d = focus.draft.as_ref().unwrap();
        assert_eq!((focus.box_sel, d.boxes.len(), d.boxes[1].size[0]), (1, 2, 7));
        assert!(d.check().is_ok(), "{:?}", d.check());
    }
    // fill paints every face of the box in the brush's color
    app.world_mut().resource_mut::<Focus>().brush = [200.0, 1.0, 1.0];
    run(&mut app, Act::BoxFill);
    {
        let d = app.world().resource::<Focus>().draft.clone().unwrap();
        let l = d.boxes[1].faces[0].base[0].clone();
        assert!(d.boxes[1].faces.iter().all(|f| f.base.iter().all(|r| *r == l.chars().next().unwrap().to_string().repeat(r.len()))));
        assert!(d.check().is_ok(), "{:?}", d.check());
    }
    run(&mut app, Act::BoxRemove);
    assert_eq!(app.world().resource::<Focus>().draft.as_ref().unwrap().boxes.len(), 1);
    run(&mut app, Act::Shape);
    run(&mut app, Act::PaintLayer);
    assert!(app.world().resource::<Focus>().over);
    run(&mut app, Act::PaintTool);
    assert!(app.world().resource::<Focus>().erase);
    // the mirror's look wears it
    let id = app.world().resource::<Focus>().draft.as_ref().unwrap().id();
    run(&mut app, Act::SavePiece);
    assert!(crate::pieces::drafts().iter().any(|(i, d)| *i == id && d.name == "Green hat"));
    run(&mut app, Act::WearPiece);
    assert_eq!(app.world().resource::<Settings>().pieces, vec![id.clone()]);
    let look = app.world().resource::<Settings>().look();
    assert!(look.key.contains(&id));
    assert!(look.parts().iter().any(|p| p.name == "hat piece" && p.paint.is_some()));
    // done goes back to the Pieces page, which lists it as worn
    run(&mut app, Act::PaintDone);
    assert!(app.world().resource::<Focus>().draft.is_none());
    app.world_mut().resource_mut::<Focus>().maker_page = 3;
    let (title, items) = menu(&app);
    assert_eq!(title, "Make your own");
    assert!(items.iter().any(|i| i.label.starts_with("Green hat (hat)") && i.label.ends_with("wearing")), "{:?}", items.iter().map(|i| &i.label).collect::<Vec<_>>());
    // editing it opens it again; another hat takes its place; taking it off puts it away
    run(&mut app, Act::EditPiece(0));
    assert_eq!(app.world().resource::<Focus>().draft.as_ref().unwrap().id(), id);
    run(&mut app, Act::NewPiece);
    run(&mut app, Act::WearPiece);
    let other = app.world().resource::<Focus>().draft.as_ref().unwrap().id();
    assert_ne!(other, id);
    assert_eq!(app.world().resource::<Settings>().pieces, vec![other.clone()], "one piece to a slot");
    run(&mut app, Act::WearPiece);
    assert!(app.world().resource::<Settings>().pieces.is_empty());
    assert!(!app.world().resource::<Settings>().look().key.contains('+'), "nothing worn over the look");
}

/// Every creature the base game has that moves and isn't a person is rigged
/// to be moved by rule (`anim::beast`), each the way its body asks, and
/// walking never puts a foot far under the ground.
#[test]
fn creatures_that_are_not_people_move_as_they_are_built() {
    use crate::anim::beast::{Animator, Gait, Pose, Rig, Role};
    home();
    let lib = Library::load().list;
    let kind = |creation: &str, name: &str| {
        let mut herd = Herd::default();
        let mut scripts = Scripts::default();
        scripts.start(&lib[creation], &mut herd).unwrap();
        let k = scripts.vms[creation].kinds.iter().find(|k| k.name == name).unwrap_or_else(|| panic!("{creation} has a {name}")).clone();
        assert!(crate::anim::Rig::rigged(&k.parts).is_none(), "{name} is no person");
        Rig::new(&k.parts, k.flies && !k.rideable).unwrap_or_else(|| panic!("{name} has something to move"))
    };
    for (creation, name) in [("woolly", "Woolly"), ("goats", "Goat"), ("ponies", "Pony"), ("mossback", "Mossback"), ("pup", "Pup"), ("hedgehog", "Hedgehog"), ("rodeo-ram", "Rodeo Ram"), ("boars", "Bramble Boar")] {
        let r = kind(creation, name);
        assert_eq!((r.rig.gait, r.rig.limbs.len()), (Gait::Four, 4), "{name}");
        assert_eq!(r.rig.limbs.iter().filter(|l| l.front).count(), 2, "{name} has two legs in front");
        for speed in [0.0, 1.2, 3.0] {
            let mut a = Animator::new(2);
            for _ in 0..300 {
                let pose = a.step(&r.rig, 1.0 / 60.0, speed, 0.0);
                for (i, p) in r.parts.iter().enumerate().filter(|(i, _)| matches!(r.rig.roles[*i], Role::Leg { .. })) {
                    let (at, turn, _) = r.rig.place(i, p, &pose);
                    let low = (0..8).map(|c| (at + turn * (p.size * (Vec3::new((c & 1) as f32, (c >> 1 & 1) as f32, (c >> 2 & 1) as f32) - 0.5))).y).fold(f32::MAX, f32::min);
                    assert!(low > -0.09, "{name} at {speed}: {} goes {low} into the ground", p.name);
                }
            }
        }
    }
    for (creation, name) in [("hens", "Hen"), ("duck", "Duck"), ("duck", "Duckling")] {
        let r = kind(creation, name);
        assert!(r.rig.gait == Gait::Two && r.rig.bird, "{name} is a bird");
    }
    assert_eq!(kind("frog", "Frog").rig.gait, Gait::Hop);
    assert_eq!(kind("crawlers", "Cave Crawler").rig.gait, Gait::Many);
    let wings = |r: &crate::anim::beast::Rigged| r.rig.roles.iter().filter(|x| matches!(x, Role::Wing { .. })).count();
    for (creation, name) in [("bees", "Bee"), ("glowbug", "Glowbug"), ("duskwasps", "Duskwasp"), ("imps", "Ember Imp")] {
        assert_eq!(wings(&kind(creation, name)), 2, "{name} flaps");
    }
    assert!(kind("fish", "Perch").rig.swimmer && kind("sea-turtles", "Sea turtle").rig.swimmer);
    assert!(kind("eels", "Snapjaw eel").rig.winds);
    assert!(kind("jelly", "Jelly").rig.soft);
    // a crab's two slabs of legs rock, and its claws pinch
    let crab = kind("pebble-crab", "Pebble Crab");
    assert!(crab.rig.roles.iter().any(|x| matches!(x, Role::Slab { .. })) && crab.rig.roles.iter().any(|x| matches!(x, Role::Claw { .. })));
    // and every one of them, at rest, is as it was built
    for (creation, name) in [("woolly", "Woolly"), ("hens", "Hen"), ("bees", "Bee"), ("fish", "Perch"), ("jelly", "Jelly"), ("pebble-crab", "Pebble Crab")] {
        let r = kind(creation, name);
        let pose = Pose { legs: vec![Default::default(); r.rig.limbs.len()], ..Default::default() };
        for (i, p) in r.parts.iter().enumerate() {
            let (at, turn, scale) = r.rig.place(i, p, &pose);
            assert!(at.distance(p.at) < 1e-5 && turn.angle_between(Quat::IDENTITY) < 1e-3 && scale == Vec3::ONE, "{name}: {}", p.name);
        }
    }
}

#[test]
fn a_library_piece_is_kept_only_when_it_is_the_file_asked_for_and_passes_the_checks() {
    use crate::pieces::{keep_library, cached, Piece, Slot};
    home();
    let mut p = Piece::blank(Slot::Hat, "Library hat", [12, 90, 200]);
    p.tidy();
    let bytes = p.to_bytes();
    let id = crate::pieces::id_of(&bytes);
    assert!(cached(&id).is_none(), "a miss is remembered");
    assert!(keep_library(&"0".repeat(64), &bytes).is_err(), "not the file asked for");
    assert!(keep_library(&id, b"not a piece").is_err());
    keep_library(&id, &bytes).unwrap();
    assert_eq!(cached(&id).map(|c| c.name.clone()), Some("Library hat".to_string()), "the earlier miss is forgotten");
    assert!(crate::pieces::drafts().iter().all(|(i, _)| *i != id), "library pieces aren't drafts");
}


#[test]
fn a_worn_piece_is_relayed_only_as_the_small_checked_file_its_id_says() {
    use crate::pieces::{file_of, relay_put, relayed, Piece, Slot};
    home();
    let mut p = Piece::blank(Slot::Glasses, "Relay specs", [30, 30, 30]);
    p.tidy();
    let text = String::from_utf8(p.to_bytes()).unwrap();
    let id = crate::pieces::id_of(text.as_bytes());
    assert!(!relay_put(&"1".repeat(64), &text), "not the file its id says");
    assert!(!relay_put(&id, "{}"), "not a piece");
    assert!(!relay_put(&id, &format!("{text}{}", " ".repeat(crate::pieces::RELAY_BYTES))), "too big");
    assert!(relayed(&id).is_none());
    assert!(relay_put(&id, &text));
    assert_eq!(file_of(&id).as_deref(), Some(&text));
    // drawn by whoever has the file, over their look
    let mut theirs = crate::net::remote_for_test(5);
    theirs.pieces = vec![id.clone()];
    let look = crate::net::look_of_player_for_test(&theirs, false);
    assert!(look.key.ends_with(&format!("+{id}")), "worn: {}", look.key);
    let young = crate::net::look_of_player_for_test(&theirs, true);
    assert!(!young.key.contains('+'), "younger players draw only library pieces");
}

#[test]
fn what_others_wear_goes_to_a_guest_as_a_change_in_their_snap() {
    use crate::net::{news_for, Msg, PlayerSnap, Seen};
    let friend = |pieces: Option<Vec<String>>| PlayerSnap { id: 2, name: "Ada".into(), pos: [3.0, 10.0, 0.0], yaw: 0.0, held: Some(0), worn: Some([0; 5]), skin: None, swings: Some(0), sneak: None, pieces, tag: None };
    let herd = Herd::default();
    let mut seen = Seen::default();
    let id = "a".repeat(64);
    let first = news_for(3, Vec3::new(0.0, 10.0, 0.0), [0; 5], &mut seen, &[friend(Some(vec![id.clone()]))], &[], &herd);
    let Some(Msg::People { list, .. }) = first.first() else { panic!("no people") };
    assert_eq!(list[0].pieces, Some(vec![id.clone()]));
    let again = news_for(3, Vec3::new(0.0, 10.0, 0.0), [0; 5], &mut seen, &[friend(Some(vec![id.clone()]))], &[], &herd);
    assert!(again.is_empty(), "nothing changed: {again:?}");
    let off = news_for(3, Vec3::new(0.0, 10.0, 0.0), [0; 5], &mut seen, &[friend(Some(vec![]))], &[], &herd);
    let Some(Msg::People { list, .. }) = off.first() else { panic!("no people") };
    assert_eq!(list[0].pieces, Some(vec![]), "taking them off is told too");
}


#[test]
fn a_look_code_typed_in_the_maker_shows_that_look_and_a_wrong_one_doesnt() {
    use crate::skins::Made;
    let made = Made::default();
    let code = made.code();
    assert_eq!(Made::parse(&code), Some(made), "a look's code spells the look");
    assert!(Made::parse("not-a-look").is_none());
}

/// A pass the way the market makes one, signed with a key of the test's own.
fn test_pass(sk: &ed25519_dalek::SigningKey, handle: &str, own: &str, house: bool, exp: i64) -> String {
    use base64::Engine;
    use ed25519_dalek::Signer;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let json = serde_json::json!({ "handle": handle, "own": own, "house": house, "exp": exp }).to_string();
    let sig = sk.sign(json.as_bytes());
    format!("{}.{}", b64.encode(json.as_bytes()), b64.encode(sig.to_bytes()))
}

#[test]
fn a_host_shows_only_tags_the_market_signed_for_that_player() {
    use crate::tagpass::resolve;
    use base64::Engine;
    let sk = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let other = ed25519_dalek::SigningKey::from_bytes(&[9; 32]);
    let key = base64::engine::general_purpose::STANDARD.encode(sk.verifying_key().to_bytes());
    let soon = crate::hosting::now() + 3600;
    let pass = test_pass(&sk, "kaden", "t1", true, soon);
    assert_eq!(resolve(&pass, &key, "own", Some("kaden")).unwrap(), "own:t1");
    assert_eq!(resolve(&pass, &key, "linuxgroove", Some("KADEN")).unwrap(), "house:linuxgroove");
    assert_eq!(resolve(&pass, &key, "", None).unwrap(), "");
    // somebody else's handle, a forged signature and a pass that ran out are all refused
    assert!(resolve(&pass, &key, "own", Some("mallory")).is_err());
    assert!(resolve(&test_pass(&other, "kaden", "t1", true, soon), &key, "own", Some("kaden")).is_err());
    assert!(resolve(&test_pass(&sk, "kaden", "t1", true, crate::hosting::now() - 5), &key, "own", Some("kaden")).is_err());
    // a pass with no house right doesn't give a house tag, nor one with no tag its own
    assert!(resolve(&test_pass(&sk, "kaden", "", false, soon), &key, "potluck", Some("kaden")).is_err());
    assert!(resolve(&test_pass(&sk, "kaden", "", false, soon), &key, "own", Some("kaden")).is_err());
    assert_eq!(crate::tagpass::choices(&test_pass(&sk, "kaden", "t1", true, soon)), vec!["own", "linuxgroove", "potluck"]);
    assert!(crate::tagpass::choices(&test_pass(&sk, "kaden", "", false, soon)).is_empty());
}

#[test]
fn an_own_tag_shows_on_the_hoodie_only_and_house_tags_on_any_shirt() {
    use crate::skins::{Look, Made, HOODIE, LOOKS, TOP};
    use image::{ImageBuffer, Rgba};
    let png = {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(96, 32, Rgba([200, 30, 30, 255]));
        let mut out = vec![];
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    };
    crate::tagpass::keep_own("shirt-test", &png).unwrap();
    assert!(crate::tagpass::keep_own("bad", &[1, 2, 3]).is_err());
    let mut hood: Made = LOOKS[0].made;
    hood.0[TOP] = HOODIE as u8;
    let mut plain = hood;
    plain.0[TOP] = ((HOODIE + 1) % crate::skins::Made::choices(TOP)) as u8;
    let tag = "own:shirt-test";
    let on = Look::of(hood).tagged(tag);
    assert_eq!(on.tag, tag);
    assert!(on.parts().iter().any(|p| p.name == "tag decal"));
    assert_ne!(on.key, Look::of(hood).key, "a tagged look is its own look");
    let off = Look::of(plain).tagged(tag);
    assert!(off.tag.is_empty() && !off.parts().iter().any(|p| p.name == "tag decal"), "an own tag stays off other shirts");
    let house = Look::of(plain).tagged("house:linuxgroove");
    assert!(house.parts().iter().any(|p| p.name == "tag decal"), "a house tag goes on any shirt");
    // a tag whose picture hasn't come yet leaves the look plain
    assert!(Look::of(hood).tagged("own:not-here").tag.is_empty());
}

#[test]
fn a_tag_on_a_wall_is_a_note_that_goes_with_its_block() {
    use crate::tagpass::{face_of, wall_note, wall_tag};
    use bevy::prelude::IVec3;
    assert_eq!(face_of(IVec3::new(0, 1, 0)), None, "not on floors");
    assert_eq!(face_of(IVec3::new(-1, 0, 0)), Some(3));
    let n = wall_note("own:abc", 2, "Kaden", 3, 2);
    let t = wall_tag(IVec3::new(5, 5, 5), &n).unwrap();
    assert_eq!((t.tag.as_str(), t.face, t.by.as_str(), t.w, t.h), ("own:abc", 2, "Kaden", 3, 2));
    // a sign's lines aren't a tag, nor are lines that name no tag
    assert_eq!(wall_tag(IVec3::ZERO, &crate::holders::Note { lines: vec!["tag".into(), "hello".into(), "0".into(), "x".into()], things: vec![] }), None);
    assert_eq!(wall_tag(IVec3::ZERO, &crate::holders::Note { lines: vec!["a".into()], things: vec![] }), None);
    let mut v = crate::world::Voxels::empty(crate::SEED);
    let at = IVec3::new(5, 5, 5);
    v.set(at, crate::blocks::STONE);
    v.set_note(at, n);
    assert!(v.notes.contains_key(&at));
    v.set(at, 0);
    assert!(!v.notes.contains_key(&at), "breaking the wall takes the tag with it");
}

#[test]
fn base_creations_show_no_byline_in_the_world() {
    home();
    let lib = Library::load();
    let base = lib.list.values().find(|c| c.origin == Origin::Base).unwrap();
    assert_eq!(base.credit(), base.manifest.name, "built-in: name only");
    let mut other = base.clone();
    other.origin = Origin::Code("abc123".into());
    other.manifest.by = "Ada".into();
    assert_eq!(other.credit(), format!("{} by Ada", base.manifest.name), "a market maker keeps the byline");
}

#[test]
fn integrated_graphics_sit_on_the_chipsets_bus_and_cards_in_slots_do_not() {
    // an Alder Lake iGPU, and an Arc or other card in a slot
    assert!(crate::render::on_chipset_bus("/sys/devices/pci0000:00/0000:00:02.0"));
    assert!(!crate::render::on_chipset_bus("/sys/devices/pci0000:00/0000:00:01.0/0000:03:00.0"));
    assert!(!crate::render::on_chipset_bus(""));
}

#[test]
fn handhelds_are_told_by_their_firmware_and_laptops_are_not() {
    use crate::render::is_handheld;
    assert!(is_handheld("Jupiter\n", "1"), "the Steam Deck LCD");
    assert!(is_handheld("Galileo", "1"), "the Steam Deck OLED");
    assert!(is_handheld("ROG Ally RC71L_RC71L", "3"));
    assert!(is_handheld("83E1", "31"), "the Legion Go");
    assert!(is_handheld("Claw A1M", "10"));
    assert!(is_handheld("Anything", "11"), "chassis 11 is hand held");
    assert!(!is_handheld("ThinkPad P16 Gen 3", "10"));
    assert!(!is_handheld("Yoga 7", "31"), "a convertible laptop isn't a handheld");
    assert!(!is_handheld("", ""));
}

#[test]
fn the_lighting_choice_is_kept_and_what_is_running_is_not() {
    let s = crate::settings::Settings { lighting_chosen: true, lighting_running: "low".into(), ..Default::default() };
    let text = toml::to_string(&s).unwrap();
    assert!(text.contains("lighting_chosen = true"));
    assert!(!text.contains("lighting_running"));
    let back: crate::settings::Settings = toml::from_str(&text).unwrap();
    assert!(back.lighting_chosen && back.lighting_running.is_empty());
    let older: crate::settings::Settings = toml::from_str("lighting = \"medium\"").unwrap();
    assert!(!older.lighting_chosen, "an older settings file hasn't chosen yet");
}

/// A wall of `w` x `h` blocks facing +z, one block thick, in an empty world.
fn tag_wall_world(w: i32, h: i32) -> crate::world::Voxels {
    let mut v = crate::world::Voxels::empty(crate::SEED);
    for x in 0..w {
        for y in 0..h {
            v.set(bevy::prelude::IVec3::new(100 + x, 50 + y, 100), crate::blocks::STONE);
        }
    }
    v
}

#[test]
fn a_tag_needs_a_flat_wall_as_big_as_its_picture() {
    use crate::tagpass::fit;
    use bevy::prelude::IVec3;
    let v = tag_wall_world(6, 4);
    // 3 x 2 on a 6 x 4 wall: centered on the aimed block, and the whole picture on the wall
    let at = fit(&v, IVec3::new(102, 51, 100), 0, 3, 2).unwrap();
    assert!(crate::tagpass::footprint(at, 0, 3, 2).contains(&IVec3::new(102, 51, 100)));
    // aimed at the edge it slides in rather than hang off
    let at = fit(&v, IVec3::new(100, 50, 100), 0, 3, 2).unwrap();
    assert_eq!(at, IVec3::new(100, 50, 100));
    // too wide or too tall for the wall: no place
    assert_eq!(fit(&v, IVec3::new(102, 51, 100), 0, 7, 1), None);
    assert_eq!(fit(&v, IVec3::new(102, 51, 100), 0, 3, 3 + 2), None);
    let small = tag_wall_world(2, 2);
    assert_eq!(fit(&small, IVec3::new(100, 50, 100), 0, 3, 2), None, "a 2 x 2 face can't hold 3 x 2");
    // a hole in the wall, or something in front, spoils it
    let mut hole = tag_wall_world(3, 2);
    hole.set(IVec3::new(101, 51, 100), crate::blocks::AIR);
    assert_eq!(fit(&hole, IVec3::new(100, 50, 100), 0, 3, 2), None);
    let mut blocked = tag_wall_world(3, 2);
    blocked.set(IVec3::new(102, 50, 101), crate::blocks::STONE);
    assert_eq!(fit(&blocked, IVec3::new(100, 50, 100), 0, 3, 2), None);
}

#[test]
fn tags_keep_their_blocks_for_their_owner_until_taken_off() {
    use crate::tagpass::{covering, fit, footprint, may_change, prune, wall_note};
    use bevy::prelude::IVec3;
    let mut v = tag_wall_world(6, 4);
    let at = fit(&v, IVec3::new(102, 51, 100), 0, 3, 2).unwrap();
    v.set_note(at, wall_note("own:abc", 0, "Kaden", 3, 2));
    // every block the picture covers is the tag's, and none beside it
    for p in footprint(at, 0, 3, 2) {
        assert_eq!(covering(&v, p).map(|t| t.at), Some(at));
        assert!(may_change(&v, p, "Kaden", false), "the owner may");
        assert!(!may_change(&v, p, "Drew", false), "others may not");
        assert!(may_change(&v, p, "Drew", true), "an op may");
    }
    let beside = IVec3::new(105, 53, 100);
    assert_eq!(covering(&v, beside), None);
    assert!(may_change(&v, beside, "Drew", false));
    // a second tag can't go over the first, but can go on the wall's other side
    assert_eq!(fit(&v, footprint(at, 0, 3, 2)[1], 0, 3, 2), None);
    for p in footprint(at, 0, 3, 2) {
        assert!(crate::tagpass::covering_on(&v, p, Some(1)).is_none());
    }
    // breaking a block it lay on (not the lower left one) takes the tag off
    assert_eq!(prune(&mut v), 0);
    let hit = footprint(at, 0, 3, 2)[5];
    v.set(hit, crate::blocks::AIR);
    assert_eq!(prune(&mut v), 1);
    assert_eq!(covering(&v, footprint(at, 0, 3, 2)[0]), None);
}

/// The backpack's 2 by 2 grid: pick up a stack, put it in a square, and what
/// it makes shows beside it; taking it makes it from the pockets, and
/// leaving puts nothing anywhere, since nothing ever left them.
#[test]
fn the_backpacks_grid_makes_things_from_what_is_laid_in_it() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::blocks::{by_name, PLANKS};
    use crate::input::Controls;
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { survival: true, ..Default::default() }).insert_resource(crate::player::Me::default()).insert_resource(Controls::default());
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(50)));
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    // every base creation runs, as in a new world
    let all: Vec<_> = Library::load().list.into_values().filter(|c| c.origin == Origin::Base).collect();
    for c in &all {
        app.world_mut().resource_mut::<Library>().list.insert(c.id.clone(), c.clone());
        app.world_mut().resource_scope(|w, mut s: Mut<Scripts>| {
            let mut herd = w.resource_mut::<Herd>();
            let _ = s.start(c, &mut herd);
        });
    }
    let me = app.world().resource::<crate::net::Net>().my_id;
    let oak = by_name("Oak log").unwrap();
    {
        let mut s = app.world_mut().resource_mut::<Scripts>();
        s.players = vec![PlayerInfo { id: me, name: "Ada".into(), pos: Vec3::ZERO }];
        s.carry(me, true, &[(oak, 2)], 0);
    }
    app.world_mut().resource_mut::<crate::player::Me>().pockets.give(oak, 2);
    let step = |app: &mut App| {
        app.world_mut().run_system_once(crate::game::interact).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        app.update();
    };
    // the backpack opens with its grid, and a log alone makes planks
    app.world_mut().resource_mut::<Acts>().0.push(Act::OpenBlocks);
    step(&mut app);
    let f = app.world().resource::<Focus>();
    assert_eq!((f.screen.clone(), f.craft_size), (Screen::Backpack, 2));
    let items = {
        let (focus, lib, scripts, settings, info) = (app.world().resource::<Focus>(), app.world().resource::<Library>(), app.world().resource::<Scripts>(), app.world().resource::<Settings>(), app.world().resource::<WorldInfo>());
        menu_items(focus, lib, scripts, settings, info).1
    };
    assert_eq!(items.iter().filter(|i| matches!(i.kind, Kind::Cell(_))).count(), 4, "a two by two");
    assert!(items.iter().any(|i| i.kind == Kind::Result));
    let slot = items.iter().find_map(|i| match i.kind { Kind::Slot(n) if i.label.starts_with("Oak log") => Some(n), _ => None }).expect("the logs in a slot");
    // pick them up, put them in a square: all of the stack
    app.world_mut().resource_mut::<Acts>().0.extend([Act::Slot(slot, false), Act::Cell(0, false)]);
    step(&mut app);
    let f = app.world().resource::<Focus>();
    assert_eq!(f.cells[0], (oak, 2));
    assert_eq!(f.shown().count(oak), 0, "what's in the square isn't shown in the slot");
    assert_eq!(f.grid_matches().first().map(|m| m.row.give.clone()), Some("Planks".to_string()));
    // taking one square back and putting one in again
    app.world_mut().resource_mut::<Acts>().0.extend([Act::Cell(0, true), Act::Cell(0, true)]);
    step(&mut app);
    assert_eq!(app.world().resource::<Focus>().cells[0], (oak, 2), "half lifted onto the cursor, then put in again");
    assert!(app.world().resource::<crate::player::Me>().cursor.is_none());
    // make all it can: two makings of four
    app.world_mut().resource_mut::<Acts>().0.push(Act::Result(true));
    for _ in 0..12 {
        step(&mut app);
    }
    assert_eq!(app.world().resource::<Scripts>().carried(me, PLANKS), 8, "{:?}", app.world().resource::<Scripts>().vms["workbench"].log);
    assert_eq!(app.world().resource::<Focus>().cells[0].1, 0, "the squares are empty again");
    // closing it takes the grid away with nothing to give back
    app.world_mut().resource_mut::<Acts>().0.push(Act::Resume);
    step(&mut app);
    let f = app.world().resource::<Focus>();
    assert_eq!((f.screen.clone(), f.craft_size), (Screen::Playing, 0));
}

/// A chest's screen: its squares then the backpack's, a click takes a stack
/// out (right click half), picking up a backpack slot and clicking the chest
/// puts it in, and what can't go in says so.
#[test]
fn a_chest_shows_its_squares_beside_the_backpack_and_moves_things_by_click() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::blocks::by_name;
    use crate::game::{Action, Actions};
    use crate::script::{put_choice, take_choice, Panel};
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    home();
    let (planks, stone) = (by_name("Planks").unwrap(), by_name("Stone").unwrap());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let mut pockets = crate::items::Slots::default();
    pockets.give(planks, 30);
    pockets.give(stone, 5);
    app.world_mut().resource_mut::<crate::player::Me>().pockets = pockets;
    let panel = Panel { creation: "storage".into(), ask: 9, title: "Chest".into(), text: String::new(), choices: vec!["Planks".into()], things: vec![("Planks".into(), 120), ("Stone".into(), 3)], slots: 12, find: false, places: vec![], readable: false };
    {
        let mut f = app.world_mut().resource_mut::<Focus>();
        f.panel = Some(panel);
        f.pockets = pockets;
        f.go(Screen::Chest);
    }
    let (_, items) = {
        let w = app.world();
        menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>())
    };
    let stash = items.iter().filter(|i| matches!(i.kind, Kind::Stash(_))).count();
    let slots = items.iter().filter(|i| matches!(i.kind, Kind::Slot(_))).count();
    assert_eq!((stash, slots), (12, crate::items::POCKETS), "the chest's squares, then the backpack's");
    assert!(items[0].label.starts_with("Planks"), "{:?}", items[0]);
    let answers = |app: &mut App| -> Vec<Option<u32>> {
        app.world_mut().resource_mut::<Actions>().0.drain(..).filter_map(|(_, a)| if let Action::Answer { choice, .. } = a { Some(choice) } else { None }).collect()
    };
    let mut run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    // a click takes a stack: no more than one stack's worth (99 of a block)
    run(&mut app, Act::StashTake(0, false));
    assert_eq!(answers(&mut app), vec![Some(take_choice(0, 99))]);
    assert_eq!(app.world().resource::<crate::player::Me>().fetching, Some((planks, 99)), "and it lands on the cursor");
    app.world_mut().resource_mut::<crate::player::Me>().fetching = None;
    run(&mut app, Act::StashTake(1, true));
    assert_eq!(answers(&mut app), vec![Some(take_choice(1, 2))], "half of three, rounded up");
    run(&mut app, Act::StashTake(5, false));
    assert!(answers(&mut app).is_empty(), "an empty square takes nothing");
    // shift-click puts a slot in; half is half
    let planks_slot = app.world().resource::<crate::player::Me>().pockets.0.iter().position(|s| s.thing == planks && !s.empty()).unwrap();
    run(&mut app, Act::StashPut(planks_slot, false));
    assert_eq!(answers(&mut app), vec![Some(put_choice(0, 30))]);
    run(&mut app, Act::StashPut(planks_slot, true));
    assert_eq!(answers(&mut app), vec![Some(put_choice(0, 15))]);
    // what the chest won't take isn't asked
    let stone_slot = app.world().resource::<crate::player::Me>().pockets.0.iter().position(|s| s.thing == stone && !s.empty()).unwrap();
    run(&mut app, Act::StashPut(stone_slot, false));
    assert!(answers(&mut app).is_empty(), "stone isn't on offer");
    // picking a slot up and clicking a square is the same as putting it in
    app.world_mut().resource_mut::<crate::player::Me>().fetching = None;
    run(&mut app, Act::Slot(planks_slot, false));
    assert_eq!(app.world().resource::<crate::player::Me>().cursor, Some((planks, 30)));
    run(&mut app, Act::StashDrop(false));
    assert_eq!(answers(&mut app), vec![Some(put_choice(0, 30))]);
    assert!(app.world().resource::<crate::player::Me>().cursor.is_none(), "it's back in the pockets for the host to take");
}

/// The cursor holds a stack out of the pockets: picking up takes all or half,
/// putting down places all or one, onto the same as far as it stacks or
/// swapping with something else, and a stack shared out goes evenly.
#[test]
fn the_cursor_picks_up_puts_down_and_shares_a_stack_out() {
    use crate::blocks::{by_name, COBBLE};
    use crate::game::{pick_up, put_down, spread};
    use crate::items::{self, Slot};
    use crate::ui::{Focus, Spot};
    let (planks, cobble) = (by_name("Planks").unwrap(), COBBLE);
    let (planks, cobble) = (items::of_block(planks), items::of_block(cobble));
    let mut me = crate::player::Me::default();
    let mut focus = Focus::default();
    me.pockets = items::Slots::default();
    me.pockets.0[items::HOTBAR] = Slot { thing: planks, count: 40 };
    me.pockets.0[items::HOTBAR + 1] = Slot { thing: cobble, count: 7 };
    focus.pockets = me.pockets;
    // half of a stack comes up, the rest stays
    pick_up(&mut me, &mut focus, Spot::Slot(items::HOTBAR), true);
    assert_eq!((me.cursor, me.pockets.0[items::HOTBAR].count), (Some((planks, 20)), 20));
    // one into an empty slot, then the rest onto it
    put_down(&mut me, &mut focus, Spot::Slot(items::HOTBAR + 2), true);
    assert_eq!((me.cursor, me.pockets.0[items::HOTBAR + 2]), (Some((planks, 19)), Slot { thing: planks, count: 1 }));
    put_down(&mut me, &mut focus, Spot::Slot(items::HOTBAR + 2), false);
    assert_eq!((me.cursor, me.pockets.0[items::HOTBAR + 2].count), (None, 20));
    // a stack onto something else swaps
    pick_up(&mut me, &mut focus, Spot::Slot(items::HOTBAR + 2), false);
    put_down(&mut me, &mut focus, Spot::Slot(items::HOTBAR + 1), false);
    assert_eq!((me.cursor, me.pockets.0[items::HOTBAR + 1]), (Some((cobble, 7)), Slot { thing: planks, count: 20 }), "the two traded places");
    // one at a time can't swap
    put_down(&mut me, &mut focus, Spot::Slot(items::HOTBAR + 1), true);
    assert_eq!(me.cursor, Some((cobble, 7)));
    // 7 shared out over three empty slots: 3, 2, 2, and none left
    let three = [Spot::Slot(items::HOTBAR + 3), Spot::Slot(items::HOTBAR + 4), Spot::Slot(items::HOTBAR + 5)];
    spread(&mut me, &mut focus, &three);
    let got: Vec<u32> = (3..6).map(|i| me.pockets.0[items::HOTBAR + i].count).collect();
    assert_eq!((got, me.cursor), (vec![3, 2, 2], None));
    // a slot that holds something else is left out of the sharing
    pick_up(&mut me, &mut focus, Spot::Slot(items::HOTBAR + 3), false);
    spread(&mut me, &mut focus, &[Spot::Slot(items::HOTBAR + 1), Spot::Slot(items::HOTBAR + 6), Spot::Slot(items::HOTBAR + 7)]);
    assert_eq!((me.pockets.0[items::HOTBAR + 1].count, me.pockets.0[items::HOTBAR + 6].count, me.pockets.0[items::HOTBAR + 7].count), (20, 2, 1), "planks only, over the two that take it");
    // nothing is lost along the way
    assert_eq!((me.pockets.count(planks), me.pockets.count(cobble)), (40, 7));
    // what the grid holds stays out of reach of the cursor
    let mut me = crate::player::Me::default();
    let mut focus = Focus::default();
    me.pockets.0[items::HOTBAR] = Slot { thing: planks, count: 10 };
    focus.pockets = me.pockets;
    focus.craft_size = 2;
    focus.cells[0] = (planks, 4);
    pick_up(&mut me, &mut focus, Spot::Slot(items::HOTBAR), false);
    assert_eq!(me.cursor, Some((planks, 6)), "only the 6 not in the grid");
    assert_eq!(me.pockets.count(planks), 4, "and the 4 are still carried");
    put_down(&mut me, &mut focus, Spot::Cell(1), true);
    assert_eq!((focus.cells[1], me.cursor, me.pockets.count(planks)), ((planks, 1), Some((planks, 5)), 5), "one into another square");
    pick_up(&mut me, &mut focus, Spot::Cell(0), true);
    assert_eq!(me.cursor, Some((planks, 5)), "the cursor holds planks already, so nothing more comes up");
}

/// What's made or taken from a chest lands on the cursor, and what the host
/// takes later (or puts in a chest) comes off it; the report of the pockets
/// waits until the cursor is empty.
#[test]
fn what_is_made_lands_on_the_cursor_and_the_host_takes_from_it_too() {
    use crate::blocks::by_name;
    use crate::items;
    let planks = items::of_block(by_name("Planks").unwrap());
    let stone = items::of_block(by_name("Stone").unwrap());
    let mut me = crate::player::Me::default();
    me.pockets.give(stone, 5);
    // a making is waited for: a gift of the thing goes to the cursor, other gifts to the pockets
    me.fetching = Some((planks, 4));
    me.change_pockets(&[(stone, 2), (planks, 4)]);
    assert_eq!((me.cursor, me.pockets.count(planks), me.pockets.count(stone), me.fetching), (Some((planks, 4)), 0, 7, None));
    // a second lot joins it, up to a stack
    me.fetching = Some((planks, 4));
    me.change_pockets(&[(planks, 4)]);
    assert_eq!(me.cursor, Some((planks, 8)));
    // asking for more than fits keeps the rest in the pockets
    me.fetching = Some((planks, 200));
    me.change_pockets(&[(planks, 60)]);
    me.fetching = Some((planks, 200));
    me.change_pockets(&[(planks, 60)]);
    assert_eq!((me.cursor, me.pockets.count(planks)), (Some((planks, 99)), 29));
    // what the host takes comes from the pockets first, then the cursor
    me.change_pockets(&[(planks, -40)]);
    assert_eq!((me.cursor, me.pockets.count(planks)), (Some((planks, 88)), 0));
    // putting it away
    assert_eq!(me.put_cursor_away(), 0);
    assert_eq!((me.cursor, me.pockets.count(planks)), (None, 88));
}

/// With something on the cursor the pockets aren't reported (the host's copy
/// still counts it); once it's down they are.
#[test]
fn the_pockets_are_not_reported_while_the_cursor_holds_something() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::game::{Action, Actions};
    use crate::settings::Settings;
    use crate::ui::WorldInfo;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pockets.give(crate::items::of_block(crate::blocks::by_name("Planks").unwrap()), 5);
    app.insert_resource(Settings { survival: true, ..Default::default() }).insert_resource(me);
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let report = app.world_mut().register_system(crate::player::report_pockets);
    let reports = |app: &mut App| app.world_mut().resource_mut::<Actions>().0.drain(..).filter(|(_, a)| matches!(a, Action::Pockets { .. })).count();
    app.world_mut().run_system(report).unwrap();
    assert_eq!(reports(&mut app), 1, "the first report");
    let t = crate::items::of_block(crate::blocks::by_name("Planks").unwrap());
    let saved;
    {
        let mut me = app.world_mut().resource_mut::<crate::player::Me>();
        saved = me.pockets;
        me.pockets.take(t, 5);
        me.cursor = Some((t, 5));
    }
    app.world_mut().run_system(report).unwrap();
    assert_eq!(reports(&mut app), 0, "nothing while it's held");
    {
        let mut me = app.world_mut().resource_mut::<crate::player::Me>();
        me.put_cursor_away();
        assert_eq!(me.pockets, saved);
    }
    app.world_mut().run_system(report).unwrap();
    assert_eq!(reports(&mut app), 0, "back where it was, so the same report as before");
    app.world_mut().resource_mut::<crate::player::Me>().pockets.give(t, 1);
    app.world_mut().run_system(report).unwrap();
    assert_eq!(reports(&mut app), 1, "and a change is reported again");
}

/// Laying part of a held stack in the crafting grid shows it only there:
/// the rest goes where it's put, and nothing of it shows in the slots.
#[test]
fn grid_reserve_is_only_shown_in_the_grid() {
    use crate::game::{pick_up, put_down};
    use crate::items::{self, Slot, HOTBAR};
    use crate::ui::Spot;
    let t = items::of_block(crate::blocks::by_name("Planks").unwrap());
    let (a, b) = (HOTBAR + 2, HOTBAR + 5);
    for (a, b) in [(a, b), (b, a)] {
        let mut me = crate::player::Me::default();
        me.pockets.0[a] = Slot { thing: t, count: 10 };
        let mut focus = crate::ui::Focus::default();
        focus.craft_size = 2;
        let total = |me: &crate::player::Me| me.pockets.count(t) + me.cursor.map_or(0, |c| c.1);
        pick_up(&mut me, &mut focus, Spot::Slot(a), false);
        for _ in 0..3 {
            put_down(&mut me, &mut focus, Spot::Cell(0), true);
            assert_eq!(total(&me), 10);
        }
        put_down(&mut me, &mut focus, Spot::Slot(b), false);
        focus.pockets = me.pockets;
        let shown = focus.shown();
        assert_eq!(me.cursor, None);
        assert_eq!(focus.cells[focus.cell_of(0)], (t, 3));
        assert_eq!(shown.0[b].count, 7, "the rest is where it was put");
        assert!(shown.0.iter().enumerate().all(|(i, s)| i == b || s.empty()), "nothing else shows it");
        assert_eq!(total(&me), 10);
        // closing the screen without crafting gives the grid back
        focus.shut_grid();
        assert_eq!(focus.shown().0.iter().map(|s| s.count).sum::<u32>(), 10);
    }
}

/// Dragging with a button held: the right button leaves one in each square it
/// passes, the left shares the stack out when it's let go. The pad's A and X
/// do the same held down.
#[test]
fn dragging_across_the_backpack_leaves_one_in_each_or_shares_out() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::blocks::by_name;
    use crate::input::Controls;
    use crate::items::{self, Slot, HOTBAR};
    use crate::settings::Settings;
    use crate::ui::{Act, Acts, Focus, Screen, WorldInfo};
    home();
    let planks = items::of_block(by_name("Planks").unwrap());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pockets.0[HOTBAR + 20] = Slot { thing: planks, count: 12 };
    app.insert_resource(Settings { survival: true, ..Default::default() }).insert_resource(me).insert_resource(crate::KnobEdits::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let step = |app: &mut App, f: &dyn Fn(&mut Controls)| {
        let mut c = Controls::default();
        f(&mut c);
        app.insert_resource(c);
        app.world_mut().run_system_once(crate::ui::menu_input).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    app.world_mut().resource_mut::<Acts>().0.push(Act::OpenBlocks);
    app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    {
        let mut f = app.world_mut().resource_mut::<Focus>();
        f.cols = HOTBAR;
        f.craft_size = 0;
        f.sel = 20;
        f.go(Screen::Backpack);
        f.sel = 20;
    }
    let slot = |app: &App, i: usize| app.world().resource::<crate::player::Me>().pockets.0[HOTBAR + i];
    // pick the stack up (A), then drag with X held over the next three squares
    step(&mut app, &|c| c.accept = true);
    assert_eq!(app.world().resource::<crate::player::Me>().cursor, Some((planks, 12)), "A picks it up");
    step(&mut app, &|c| {
        c.interact = true;
        c.interact_held = true;
    });
    step(&mut app, &|c| {
        c.right = true;
        c.interact_held = true;
    });
    step(&mut app, &|c| {
        c.right = true;
        c.interact_held = true;
    });
    step(&mut app, &|_| {});
    let (a, b, c) = (slot(&app, 20).count, slot(&app, 21).count, slot(&app, 22).count);
    assert_eq!((a, b, c), (1, 1, 1), "one left in each square dragged over");
    assert_eq!(app.world().resource::<crate::player::Me>().cursor, Some((planks, 9)));
    // now share what's left over three more with A held, and nothing happens until it's let go
    step(&mut app, &|c| {
        c.right = true;
        c.accept = true;
        c.accept_held = true;
    });
    step(&mut app, &|c| {
        c.right = true;
        c.accept_held = true;
    });
    step(&mut app, &|c| {
        c.right = true;
        c.accept_held = true;
    });
    assert_eq!(app.world().resource::<crate::player::Me>().cursor, Some((planks, 9)), "held, not shared yet");
    step(&mut app, &|_| {});
    assert_eq!(app.world().resource::<crate::player::Me>().cursor, None);
    let shared: Vec<u32> = (23..26).map(|i| slot(&app, i).count).collect();
    assert_eq!(shared.iter().sum::<u32>(), 9);
    assert!(shared.iter().all(|n| *n == 3), "{shared:?}: evenly");
}

/// The search of the chests near you: the list narrows as you type, a click
/// takes a find out, and what you carry can be put away.
#[test]
fn the_search_screen_lists_finds_narrows_them_and_answers() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::blocks::by_name;
    use crate::game::{Action, Actions};
    use crate::items;
    use crate::script::{put_choice, take_choice, Panel, FIND_ALL};
    use crate::settings::Settings;
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    home();
    let planks = items::of_block(by_name("Planks").unwrap());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    let mut me = crate::player::Me::default();
    me.pockets.give(planks, 30);
    app.insert_resource(Settings { survival: true, ..Default::default() }).insert_resource(me);
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let panel = Panel {
        creation: "storage".into(),
        ask: 5,
        title: "Find".into(),
        text: String::new(),
        choices: vec!["Planks".into(), "Stone".into()],
        things: vec![("Planks".into(), 120), ("Stone".into(), 3), ("Planks".into(), 5)],
        slots: 0,
        find: true,
        places: vec!["Chest, 3 blocks east".into(), "Crate, 5 blocks north, 2 up".into(), "Barrel, right here".into()],
        readable: false,
    };
    {
        let mut f = app.world_mut().resource_mut::<Focus>();
        f.panel = Some(panel);
        f.go(Screen::Find);
    }
    let menu = |app: &App| menu_items(app.world().resource::<Focus>(), app.world().resource::<Library>(), app.world().resource::<crate::script::Scripts>(), app.world().resource::<Settings>(), app.world().resource::<WorldInfo>()).1;
    let items = menu(&app);
    let finds: Vec<&str> = items.iter().filter(|i| matches!(i.kind, Kind::Button(Act::FoundTake(_)))).map(|i| i.label.as_str()).collect();
    assert_eq!(finds.len(), 3, "{finds:?}");
    assert!(finds[0].contains("Planks") && finds[0].contains("120") && finds[0].contains("Chest, 3 blocks east"), "what, how many and where: {}", finds[0]);
    // typing narrows the finds and what could be put away
    app.world_mut().resource_mut::<Focus>().fields.insert("find".into(), "sto".into());
    let items = menu(&app);
    let finds: Vec<&str> = items.iter().filter(|i| matches!(i.kind, Kind::Button(Act::FoundTake(_)))).map(|i| i.label.as_str()).collect();
    assert_eq!(finds.len(), 1);
    assert!(items.iter().any(|i| i.label == "Put away your Stone") && !items.iter().any(|i| i.label == "Put away your Planks"));
    let mut run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let answers = |app: &mut App| -> Vec<Option<u32>> { app.world_mut().resource_mut::<Actions>().0.drain(..).filter_map(|(_, a)| if let Action::Answer { choice, .. } = a { Some(choice) } else { None }).collect() };
    run(&mut app, Act::FoundTake(0));
    assert_eq!(answers(&mut app), vec![Some(take_choice(0, 99))], "a stack, by the row it was in");
    run(&mut app, Act::FoundTake(2));
    assert_eq!(answers(&mut app), vec![Some(take_choice(2, 5))]);
    run(&mut app, Act::FoundPut(0));
    assert_eq!(answers(&mut app), vec![Some(put_choice(0, 30))], "all you carry of it");
    run(&mut app, Act::FoundPut(1));
    assert!(answers(&mut app).is_empty(), "nothing to put away of what you don't carry");
    run(&mut app, Act::FoundAll);
    assert_eq!(answers(&mut app), vec![Some(FIND_ALL)]);
    // asking starts a search on the host
    run(&mut app, Act::OpenFind);
    let sent: Vec<Action> = app.world_mut().resource_mut::<Actions>().0.drain(..).map(|(_, a)| a).collect();
    assert!(sent.iter().any(|a| matches!(a, Action::Find)), "the host is asked to look");
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Find);
}

/// The birthday has a month and a year to step through either way, or a
/// year to type, and no decade.
#[test]
fn birthday_steps_back_and_takes_a_typed_year() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::settings::Settings;
    use crate::ui::{menu_items, set_field, Act, Acts, Focus, Kind, Screen, WorldInfo};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings::default()).insert_resource(crate::player::Me::default());
    let run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    app.world_mut().resource_mut::<Focus>().screen = Screen::Age(Box::new(Act::AskLink));
    app.world_mut().resource_mut::<Focus>().birth = [5, 2000];
    let menu = |app: &App| menu_items(app.world().resource::<Focus>(), app.world().resource::<crate::creations::Library>(), app.world().resource::<crate::script::Scripts>(), app.world().resource::<Settings>(), app.world().resource::<WorldInfo>()).1;
    let items = menu(&app);
    assert!(!items.iter().any(|i| i.label == "Decade"), "no decade");
    assert!(items.iter().any(|i| matches!(&i.kind, Kind::Field { key, .. } if key == "birthyear")), "a year to type");
    run(&mut app, Act::Birth(0, -1));
    assert_eq!(app.world().resource::<Focus>().birth, [4, 2000], "month back");
    run(&mut app, Act::Birth(2, -1));
    run(&mut app, Act::Birth(2, -1));
    assert_eq!(app.world().resource::<Focus>().birth[1], 1998, "year back");
    run(&mut app, Act::Birth(2, 1));
    assert_eq!(app.world().resource::<Focus>().birth[1], 1999, "year on");
    {
        let mut world = app.world_mut();
        let mut focus = world.resource_mut::<Focus>();
        let mut settings = Settings::default();
        set_field(&mut focus, &mut settings, "birthyear", "19x8a");
        assert_eq!(focus.fields.get("birthyear").map(String::as_str), Some("198"), "digits only");
        assert_eq!(focus.birth[1], 1999, "part of a year changes nothing");
        set_field(&mut focus, &mut settings, "birthyear", "1984");
        assert_eq!(focus.birth[1], 1984, "a typed year");
        set_field(&mut focus, &mut settings, "birthyear", "1800");
        assert!(focus.birth[1] >= crate::game::today().0 - 100, "never more than a hundred years back");
    }
}

/// Dragging and the wheel work over the picture of the body, not the menu.
#[test]
fn the_picture_of_you_is_right_of_the_menu() {
    use crate::skins::over_body;
    let w = Vec2::new(1280.0, 720.0);
    assert!(!over_body(Vec2::new(100.0, 300.0), w));
    assert!(over_body(Vec2::new(900.0, 300.0), w));
    assert!(over_body(Vec2::new(1500.0, 400.0), Vec2::new(1920.0, 1080.0)) && !over_body(Vec2::new(500.0, 400.0), Vec2::new(1920.0, 1080.0)));
}

#[test]
fn breaking_under_or_beside_water_lets_it_in() {
    use crate::blocks::{AIR, SAND, WATER};
    let mut v = Voxels::empty(1);
    for y in 10..=16 {
        v.set(IVec3::new(5, y, 5), if y >= 14 { WATER } else { AIR });
    }
    v.set(IVec3::new(5, 13, 5), SAND);
    v.set(IVec3::new(5, 9, 5), SAND);
    // the shaft under the sand is open air; breaking the sand lets the water in and down
    v.place(IVec3::new(5, 13, 5), AIR);
    let done = v.flood_after_break(IVec3::new(5, 13, 5));
    assert_eq!(done.len(), 4, "the hole and the three open blocks under it: {done:?}");
    assert!((10..=13).all(|y| v.at(IVec3::new(5, y, 5)) == WATER));
    // a break with no water near lets none in
    v.set(IVec3::new(9, 12, 9), SAND);
    v.place(IVec3::new(9, 12, 9), AIR);
    assert!(v.flood_after_break(IVec3::new(9, 12, 9)).is_empty());
}

#[test]
fn sand_and_gravel_fall_when_the_block_under_them_goes() {
    use crate::blocks::{AIR, GRAVEL, SAND, STONE};
    let mut v = Voxels::empty(1);
    let c = |y| IVec3::new(5, y, 5);
    for y in 10..=16 {
        v.set(c(y), AIR);
    }
    v.set(c(10), STONE);
    v.set(c(11), STONE);
    v.set(c(12), SAND);
    v.set(c(13), GRAVEL);
    v.place(c(11), AIR);
    let done = v.settle_falling(c(11));
    assert!(!done.is_empty());
    assert_eq!((v.at(c(11)), v.at(c(12)), v.at(c(13))), (SAND, GRAVEL, AIR));
    // nothing more to drop
    assert!(v.settle_falling(c(11)).is_empty());
    // sand put down over a gap falls too
    v.set(c(15), SAND);
    v.settle_falling(c(15));
    assert_eq!((v.at(c(15)), v.at(c(13))), (AIR, SAND));
}

#[test]
fn a_ladder_is_only_as_big_as_its_rails() {
    use crate::blocks::LADDER;
    let mut v = Voxels::empty(1);
    v.set(IVec3::new(5, 10, 5), LADDER);
    v.set(IVec3::new(5, 10, 9), crate::blocks::STONE);
    let from = Vec3::new(5.5, 10.5, 2.5);
    // down the middle (between the rails, over the rungs) the ladder is hit at a rung or not at all
    let hit = crate::player::raycast(&v, from, Vec3::Z, 8.0).expect("something is hit");
    assert!(hit.block == IVec3::new(5, 10, 5) || hit.block == IVec3::new(5, 10, 9));
    // past the corner of the block the ray goes by it and finds the stone
    let from = Vec3::new(5.05, 10.9, 2.5);
    let hit = crate::player::raycast(&v, from, Vec3::Z, 8.0).expect("the stone");
    assert_eq!(hit.block, IVec3::new(5, 10, 9), "through the empty part of the ladder's block");
}

/// A stool or a chair can be sat on, and the settings' game mode goes
/// round creative, survival and spectator.
#[test]
fn stools_are_seats_and_modes_go_round() {
    use crate::blocks::{is_seat, FENCE, GRASS, STOOL};
    assert!(is_seat(STOOL) && !is_seat(GRASS) && !is_seat(FENCE));
    // the game mode in Settings goes round
    let mut s = crate::settings::Settings::default();
    s.survival = false;
    s.spectator = false;
    assert_eq!(crate::commands::mode_name(&s), "Creative");
    s.survival = true;
    assert_eq!(crate::commands::mode_name(&s), "Survival");
    s.spectator = true;
    assert_eq!(crate::commands::mode_name(&s), "Spectator");
}

/// Hit boxes follow what's drawn: a flower is a thin stalk you can aim past
/// and walk through, a fence stands taller than a block for bodies.
#[test]
fn hit_boxes_are_the_size_of_what_is_there() {
    use crate::blocks::{self, AIR, FENCE, STONE};
    use crate::player::{blocked, raycast};
    let mut w = world();
    let flower = blocks::by_name("Red flower").unwrap();
    let at = IVec3::new(100, 110, 100);
    for x in 99..103 {
        w.set(IVec3::new(x, 110, 100), AIR);
    }
    w.set(IVec3::new(101, 110, 100), STONE);
    w.set(at, flower);
    // a ray past the stalk's edge, low over the cell, goes on to the stone
    let past = raycast(&w, Vec3::new(99.5, 110.2, 100.05), Vec3::X, 6.0).map(|h| h.block);
    assert_eq!(past, Some(IVec3::new(101, 110, 100)), "aiming at the corner of its cell misses the flower");
    let at_it = raycast(&w, Vec3::new(99.5, 110.3, 100.5), Vec3::X, 6.0).map(|h| h.block);
    assert_eq!(at_it, Some(at), "aiming at the stalk hits it");
    let above = raycast(&w, Vec3::new(99.5, 110.9, 100.5), Vec3::X, 6.0).map(|h| h.block);
    assert_eq!(above, Some(IVec3::new(101, 110, 100)), "above its top is empty air");
    assert!(!blocked(&w, Vec3::new(100.2, 110.0, 100.2), Vec3::new(0.6, 1.8, 0.6)), "plants don't stop anyone");
    // a fence: only its post stops a body, and it's 1.5 tall
    w.set(at, FENCE);
    assert!(blocked(&w, Vec3::new(100.4, 110.0, 100.4), Vec3::new(0.2, 1.4, 0.2)), "the post is in the way");
    assert!(blocked(&w, Vec3::new(100.4, 111.2, 100.4), Vec3::new(0.2, 0.2, 0.2)), "and stands past a block high");
    assert!(!blocked(&w, Vec3::new(100.0, 110.0, 100.0), Vec3::new(0.2, 1.8, 0.2)), "its corner is clear");
}

/// A torso piece is a shell over the chest: it passes the checks, makes
/// boxes, and is worn over the look like any other piece.
#[test]
fn a_torso_piece_is_a_shell_over_the_chest() {
    use crate::pieces::{parts, Piece, Slot};
    let p = Piece::blank(Slot::Torso, "Plate", [120, 130, 140]);
    assert_eq!(Slot::of("torso"), Some(Slot::Torso));
    assert!(p.check().is_ok(), "{:?}", p.check());
    let boxes = parts(&p);
    assert!(!boxes.is_empty());
    let (lo, hi) = Slot::Torso.outline();
    assert!(lo[0] < 0 && hi[0] > 0 && lo[1] < 0 && hi[1] > 0, "{lo:?} {hi:?}");
    let look = crate::skins::Look::of(crate::skins::LOOKS[0].made).wearing(vec![(p.id(), std::sync::Arc::new(p))]);
    assert!(look.parts().iter().any(|p| p.name == "torso piece"), "worn on the look");
    assert!(look.parts().iter().any(|p| p.name == "bare chest") && !look.parts().iter().any(|p| p.name == "shirt cloth"), "it stands where the top was");
}

/// Arm, leg and foot pieces are shaped for one side and worn on both,
/// swinging with the limb, each side's picture turned like a mirror's.
#[test]
fn limb_pieces_are_worn_on_both_sides_and_swing() {
    use crate::pieces::{parts, Piece, Slot};
    for slot in [Slot::Arms, Slot::Legs, Slot::Feet] {
        let p = Piece::blank(slot, "Sleeve", [90, 120, 60]);
        assert!(p.check().is_ok(), "{slot:?} {:?}", p.check());
        assert_eq!(Slot::of(slot.key()), Some(slot));
        let ps = parts(&p);
        assert!(ps.len() >= 2 && ps.len() % 2 == 0, "{slot:?}");
        assert!(ps.iter().all(|x| x.leg), "{slot:?} swings");
        assert!(ps.iter().any(|x| x.at.x > 0.0) && ps.iter().any(|x| x.at.x < 0.0), "{slot:?} on both sides");
        let (a, b) = (&ps[0], &ps[1]);
        assert!((a.at.x + b.at.x).abs() < 1e-5 && a.at.y == b.at.y && a.size == b.size, "{slot:?} mirrors");
        let (fa, fb) = (a.paint.as_ref().unwrap().faces, b.paint.as_ref().unwrap().faces);
        assert_eq!(fa[0].map(|r| [r[2], r[1], r[0], r[3]]), fb[1], "east and west trade, turned");
    }
    // worn over a look the rig still finds its legs and arms
    let p = Piece::blank(Slot::Legs, "Legs", [1, 2, 3]);
    let look = crate::skins::Look::of(crate::skins::LOOKS[1].made).wearing(vec![(p.id(), std::sync::Arc::new(p))]);
    assert!(crate::anim::Rig::rigged(&look.parts()).is_some(), "still a body with limbs to bend");
    for slot in [Slot::Arms, Slot::Feet] {
        let p = Piece::blank(slot, "More", [1, 2, 3]);
        let look = crate::skins::Look::of(crate::skins::LOOKS[2].made).wearing(vec![(p.id(), std::sync::Arc::new(p))]);
        assert!(crate::anim::Rig::rigged(&look.parts()).is_some(), "{slot:?}");
    }
}

// ---------- things on the ground ----------

/// What's dropped falls, lies on the floor, is picked up by someone beside it
/// once its wait is over (a full pocket takes only what fits), and joins
/// what lies beside it of its own kind.
#[test]
fn things_on_the_ground_fall_lie_and_are_picked_up() {
    use crate::loot::{Loot, News};
    let mut w = Voxels::empty(1);
    for x in 0..8 {
        for z in 0..8 {
            w.set(IVec3::new(x, 10, z), crate::blocks::STONE);
        }
    }
    let planks = crate::blocks::by_name("Planks").unwrap() as crate::items::Thing;
    let mut loot = Loot::default();
    loot.put(planks, 3, Vec3::new(4.5, 14.0, 4.5), Vec3::ZERO, 0.5);
    assert!(matches!(loot.news.as_slice(), [News::Added(l)] if l.count == 3));
    for _ in 0..120 {
        loot.step(&w, 1.0 / 60.0);
    }
    let l = &loot.list[0];
    assert!(
        (l.pos.y - 11.0).abs() < 0.05,
        "it lies on the floor: {:?}",
        l.pos
    );
    assert_eq!(l.vel, Vec3::ZERO, "and it's still");
    // one of its own kind beside it joins it
    loot.put(planks, 2, l.pos + Vec3::X * 0.3, Vec3::ZERO, 0.0);
    assert_eq!(loot.list.len(), 1);
    assert_eq!(loot.list[0].count, 5);
    // nobody's near
    let far = [(1u32, Vec3::new(0.5, 11.0, 0.5))];
    assert!(loot.pick_up(&far, |_, _, n| n).is_empty());
    // someone beside it, whose pockets take only two
    let near = [(2u32, Vec3::new(5.0, 11.0, 4.5))];
    let got = loot.pick_up(&near, |pid, _, n| {
        assert_eq!(pid, 2);
        n.min(2)
    });
    assert_eq!(got.len(), 1);
    assert_eq!(loot.list[0].count, 3, "three are left");
    loot.pick_up(&near, |_, _, n| n);
    assert!(loot.list.is_empty(), "and then the rest");
    assert!(matches!(loot.news.last(), Some(News::Gone(_))));
}

/// A thing that's just dropped can't be picked up until its wait is over:
/// a toss isn't caught by the one who threw it.
#[test]
fn a_tossed_thing_waits_before_it_can_be_picked_up() {
    use crate::loot::Loot;
    let w = Voxels::empty(1);
    let mut loot = Loot::default();
    loot.put(1, 1, Vec3::new(0.5, 40.0, 0.5), Vec3::ZERO, 1.0);
    let at = [(1u32, Vec3::new(0.5, 39.5, 0.5))];
    assert!(loot.pick_up(&at, |_, _, n| n).is_empty(), "too soon");
    loot.step(&w, 1.1);
    loot.list[0].pos = Vec3::new(0.5, 40.0, 0.5);
    assert_eq!(
        loot.pick_up(&at, |_, _, n| n).len(),
        1,
        "and now it's theirs"
    );
}

// ---------- Drew's play test round: knockback, tumbling, falling trees, names ----------

/// A tossed thing turns as it flies, bounces if it lands hard, and then lies
/// flat, still and not turning.
#[test]
fn things_tumble_in_the_air_and_stop_turning_when_they_land() {
    use crate::loot::Loot;
    let mut w = Voxels::empty(1);
    for x in -4..12 {
        for z in -4..12 {
            w.set(IVec3::new(x, 10, z), crate::blocks::STONE);
        }
    }
    let planks = crate::blocks::by_name("Planks").unwrap() as crate::items::Thing;
    let mut loot = Loot::default();
    loot.put(planks, 1, Vec3::new(2.5, 12.0, 2.5), Vec3::new(4.5, 3.0, 0.0), 0.0);
    let first = loot.list[0].rot;
    assert!(loot.list[0].spin.length() > 3.0, "thrown, it starts turning");
    for _ in 0..12 {
        loot.step(&w, 1.0 / 60.0);
    }
    assert!(loot.list[0].rot.angle_between(first) > 0.3, "and it turns in the air");
    assert!(!loot.list[0].landed);
    for _ in 0..300 {
        loot.step(&w, 1.0 / 60.0);
    }
    let l = &loot.list[0];
    assert!(l.landed && l.spin == Vec3::ZERO && l.vel == Vec3::ZERO, "down, it's still and not turning: {l:?}");
    assert!((l.pos.y - 11.0).abs() < 0.05, "on the floor: {:?}", l.pos);
    let rest = l.rot;
    for _ in 0..60 {
        loot.step(&w, 1.0 / 60.0);
    }
    assert_eq!(loot.list[0].rot, rest, "and stays as it lies");
}

/// A blow pushes a creature away, a little, and it eases off.
#[test]
fn a_blow_pushes_a_creature_away_a_little() {
    let mut b = crate::net::blank_body_for_tests();
    b.pos = Vec3::new(3.0, 11.0, 0.0);
    b.half = Vec3::new(0.3, 0.4, 0.3);
    b.on_ground = true;
    b.knock(Vec3::new(1.0, 11.0, 0.0));
    assert!(b.shove.x > 1.0 && b.shove.y.abs() < 0.01, "away from the hitter: {:?}", b.shove);
    assert!(b.vel.y > 0.0, "with a little lift");
    let mut rider = crate::net::blank_body_for_tests();
    rider.rider = Some(1);
    rider.knock(Vec3::NEG_X);
    assert_eq!(rider.shove, Vec2::ZERO, "a ridden mount isn't shoved");
}

/// A felled tree falls as one thing, and where it comes to rest its logs lie
/// as blocks; someone under it is hurt once.
#[test]
fn a_felled_tree_falls_together_and_lands_as_logs() {
    use crate::trunk::Trunks;
    let mut w = Voxels::empty(1);
    for x in -12..12 {
        for z in -12..12 {
            w.set(IVec3::new(x, 10, z), crate::blocks::STONE);
        }
    }
    let log = crate::blocks::by_name("Oak log").unwrap();
    let cells: Vec<(IVec3, crate::blocks::BlockId)> = (1..=6).map(|y| (IVec3::new(0, y, 0), log)).collect();
    let mut trunks = Trunks::default();
    assert!(trunks.fell(Vec3::new(0.5, 11.5, 0.5), Vec3::X, cells, 3.0));
    let someone = [(7u32, Vec3::new(4.5, 11.0, 0.5))];
    let mut hurt = vec![];
    let mut down = false;
    let mut t = 0.0;
    while !down && t < 20.0 {
        let landed = trunks.step_host(&mut w, &someone, 1.0 / 60.0);
        hurt.extend(landed.hurt);
        down = trunks.list.is_empty();
        t += 1.0 / 60.0;
    }
    assert!(down, "it comes down");
    assert!(t > 0.8, "and takes a moment about it: {t}");
    assert_eq!(hurt, vec![(7, 3.0)], "the one under it was hurt, once");
    let lying = (1..=7).filter(|x| w.at(IVec3::new(*x, 11, 0)) == log).count();
    assert_eq!(lying, 6, "six logs lie in a line from the stump");
}

/// A new player's name is a friendly one, never the computer's user name.
#[test]
fn a_new_players_name_is_a_pet_name() {
    use crate::settings::petname;
    let a = petname("abc");
    assert_eq!(a, petname("abc"), "the same seed gives the same name");
    assert!(a.len() >= 6 && a.chars().count() <= 20 && a.chars().all(|c| c.is_ascii_alphabetic()), "{a}");
    let names: std::collections::HashSet<String> = (0..50).map(|i| petname(&format!("seed{i}"))).collect();
    assert!(names.len() > 40, "names vary: {}", names.len());
    let s = crate::settings::Settings::default();
    assert!(!s.name.is_empty());
}

/// The red edges are strongest right after a hurt, fade to nothing, are
/// gentler with Reduce flashing and off when turned off.
#[test]
fn the_hurt_flash_respects_the_settings() {
    use crate::hitfx::vignette_alpha;
    assert!(vignette_alpha(1.0, true, false) > vignette_alpha(0.3, true, false));
    assert_eq!(vignette_alpha(0.0, true, false), 0.0);
    assert!(vignette_alpha(1.0, true, true) < vignette_alpha(1.0, true, false));
    assert_eq!(vignette_alpha(1.0, false, false), 0.0);
}

/// Every block that breaks in survival gives something, unless it's one of
/// the few that never should (glass, and the like), after every base
/// creation has said what its blocks give.
#[test]
fn every_breakable_block_gives_something_in_survival() {
    home();
    let lib = Library::load();
    let mut scripts = Scripts::default();
    let mut herd = crate::creatures::Herd::default();
    for c in lib.list.values().filter(|c| c.origin == Origin::Base) {
        let _ = scripts.start(c, &mut herd);
    }
    let rules = scripts.rules();
    let nothing: Vec<String> = crate::blocks::game_ids()
        .filter(|&b| b != crate::blocks::AIR && !crate::blocks::is_water(b) && crate::blocks::block(b).hardness >= 0.0)
        .filter(|&b| rules.gives(b, 0.5).is_none())
        .map(|b| crate::blocks::block(b).name.to_string())
        .collect();
    println!("give nothing: {nothing:?}");
    // Wheat gives its grain and seeds from the Farming creation's own handler
    let allowed = ["Glass", "Leaves", "Grass", "Ice", "Wheat"];
    let bad: Vec<&String> = nothing.iter().filter(|n| !allowed.iter().any(|a| n.contains(a))).collect();
    assert!(bad.is_empty(), "these give nothing when broken: {bad:?}");
}

/// A blow pushes you straight away from whatever hit you, not back along
/// the way you look; with no source (a fall, fire) there's no push.
#[test]
fn blows_knock_away_from_the_attacker() {
    use crate::player::knock_away;
    let pos = Vec3::new(10.0, 5.0, 10.0);
    let d = knock_away(pos, Some(Vec3::new(10.0, 5.0, 12.0))).unwrap();
    assert!((d - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-4, "{d:?}");
    let d = knock_away(pos, Some(Vec3::new(7.0, 9.0, 10.0))).unwrap();
    assert!((d - Vec3::X).length() < 1e-4, "level, whatever the height: {d:?}");
    assert!(knock_away(pos, None).is_none());
    assert!(knock_away(pos, Some(pos + Vec3::Y * 2.0)).is_none(), "from right overhead pushes nobody");

    // a creation says where its blow came from; one that doesn't says nothing
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    let code = r#"
local world = require("@potluck/world@0.46")
world.after(0.1, function()
	world.hurt(7, 2, { from = vector.create(3, 4, 5) })
	world.hurt(8, 2)
end)
"#;
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }, PlayerInfo { id: 8, name: "Bo".into(), pos: Vec3::ZERO }];
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, true, &[], 0, None);
    scripts.start(&creation(code), &mut herd).unwrap();
    run(&mut scripts, &mut voxels, &mut herd, 0.3);
    assert_eq!(scripts.vms["test"].error, None, "{}", scripts.vms["test"].log.join("\n"));
    assert_eq!(scripts.hurt_sources(), vec![(7, Vec3::new(3.0, 4.0, 5.0))]);
    assert!(scripts.hurt_sources().is_empty());

    // the player's own game is pushed from the source, once
    let mut me = crate::player::Me::default();
    me.hurt_from = Some(Vec3::new(3.0, 4.0, 5.0));
    assert_eq!(me.hurt_from.take().and_then(|f| knock_away(Vec3::new(3.0, 4.0, 2.0), Some(f))), Some(Vec3::new(0.0, 0.0, -1.0)));
    assert!(me.hurt_from.is_none());
}

/// A swimmer stretches out flat, face down, as they move through water, and
/// treads it upright when still.
#[test]
fn swimmers_stretch_out_and_tread_water() {
    use crate::anim::{Rig, HEAD, LEG_L, SPINE};
    let rig = Rig::rigged(&crate::skins::LOOKS[0].parts()).unwrap().rig;
    let still = rig.swim(0.5, 0.0);
    let going = rig.swim(0.5, 1.0);
    // upright, the body is level with the ground; going, it's close to flat
    let up = |q: Quat| (q * Vec3::Y).y;
    assert!(up(still.rot[SPINE]) > 0.99, "treading water stands up");
    assert!(up(going.rot[SPINE]) < 0.3, "swimming lies down: {}", up(going.rot[SPINE]));
    // face down: the head is toward -z of the hips, the legs trail behind (+z)
    assert!((going.rot[SPINE] * Vec3::Y).z < -0.9);
    assert!((going.rot[LEG_L] * -Vec3::Y).z > 0.5, "legs trail");
    assert!(up(going.rot[HEAD]) > 0.0, "the head stays up enough to look ahead");
    // the stroke moves the arms and legs
    let later = rig.swim(2.0, 1.0);
    assert!(going.rot[LEG_L].angle_between(later.rot[LEG_L]) > 0.05);
    assert!(going.rot[crate::anim::ARM_L].angle_between(later.rot[crate::anim::ARM_L]) > 0.5);
    // water to the chest is swimming; to the knees is wading
    let mut voxels = world();
    let at = Vec3::new(5.5, 110.0, 5.5);
    let cell = at.floor().as_ivec3();
    voxels.set(cell, crate::blocks::WATER);
    assert!(!crate::player::swimming_at(&voxels, at), "knee deep is wading");
    voxels.set(cell + IVec3::Y, crate::blocks::WATER);
    assert!(crate::player::swimming_at(&voxels, at));
}

/// The red hurt flash is stretched over the whole screen at any shape, not
/// drawn as a square the height of it.
#[test]
fn the_hurt_flash_fills_the_screen() {
    use crate::hitfx::{spawn_vignette, Vignette};
    use bevy::ui::widget::NodeImageMode;
    use bevy::ecs::system::RunSystemOnce;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_plugins(AssetPlugin::default()).init_asset::<Image>();
    app.world_mut().run_system_once(spawn_vignette).unwrap();
    let mut q = app.world_mut().query_filtered::<(&ImageNode, &Node), With<Vignette>>();
    let (img, node) = q.single(app.world()).unwrap();
    assert!(matches!(img.image_mode, NodeImageMode::Stretch));
    assert_eq!((node.width, node.height), (Val::Percent(100.0), Val::Percent(100.0)));
    // the picture is clear in the middle and red at every edge (so at any aspect)
    let image = app.world().resource::<Assets<Image>>().get(&img.image).unwrap();
    let n = image.width() as usize;
    let a = |x: usize, y: usize| image.data.as_ref().unwrap()[(y * n + x) * 4 + 3];
    assert_eq!(a(n / 2, n / 2), 0);
    for (x, y) in [(0, n / 2), (n - 1, n / 2), (n / 2, 0), (n / 2, n - 1)] {
        assert!(a(x, y) > 40, "edge {x},{y}: {}", a(x, y));
    }
}

#[test]
fn bare_hands_break_dirt_and_logs_in_reasonable_time() {
    let rules = crate::items::Rules::default();
    for name in ["Dirt", "Grass", "Sand", "Oak log", "Oak leaves"] {
        let b = crate::blocks::by_name(name).unwrap_or_else(|| panic!("no block {name}"));
        assert!(rules.can_break(0, b), "a bare hand breaks {name}");
        let secs = crate::blocks::block(b).hardness.max(0.05) * crate::items::DIG_SCALE / rules.speed(0, b);
        assert!(secs <= 4.0, "{name} takes {secs:.1} s by hand");
    }
}

#[test]
fn a_starting_kit_goes_to_each_new_survival_player_once() {
    let mut scripts = Scripts::default();
    {
        let mut sh = scripts.shared.lock().unwrap();
        sh.kit = vec!["Wooden axe".into(), "Bread 4".into(), "No such thing".into()];
        sh.names.insert(7, "Ada".into());
        sh.names.insert(8, "Bo".into());
    }
    scripts.set_pockets(7, true, &[], 0, None);
    scripts.set_pockets(8, false, &[], 0, None);
    let given = scripts.give_new_kits();
    assert_eq!(given.len(), 1, "only the survival player: {given:?}");
    assert_eq!(given[0].0, 7);
    assert_eq!(crate::script::kit_words(&given[0].1), "Wooden axe, 4 Bread");
    assert!(scripts.give_new_kits().is_empty(), "once only");
    // the record goes with the world, so a second visit gets nothing either
    assert!(scripts.shared.lock().unwrap().store.kitted.contains("ada"));
    // an op's /kit gives it again
    assert_eq!(scripts.give_kit(7).len(), 2);
    // bo goes into survival later and gets theirs then
    scripts.set_pockets(8, true, &[], 0, None);
    assert_eq!(scripts.give_new_kits().len(), 1);
}

#[test]
fn a_kit_is_in_world_files_and_the_server_example() {
    let mut cfg = crate::worldcfg::WorldConfig::default();
    cfg.name = "Kit world".into();
    cfg.game.starting_kit = vec!["Wooden axe".into(), "Bread 4".into()];
    let text = cfg.render();
    let back = crate::worldcfg::WorldConfig::parse(&text).unwrap();
    assert_eq!(back.game.starting_kit, cfg.game.starting_kit);
    for line in crate::script::DEFAULT_KIT {
        assert!(crate::script::parse_kit_line(line).is_some(), "{line} is in the game");
    }
}

#[test]
fn with_every_base_creation_running_a_bare_hand_still_breaks_dirt_and_logs() {
    home();
    let lib = Library::load();
    let base: Vec<&Creation> = lib.list.values().filter(|c| c.origin == Origin::Base).collect();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    for c in &base {
        scripts.start(c, &mut herd).unwrap_or_else(|e| panic!("{} doesn't start: {e}", c.manifest.name));
    }
    let rules = scripts.rules();
    for name in ["Grass", "Dirt", "Sand", "Oak log", "Oak leaves", "Birch log"] {
        let b = crate::blocks::by_name(name).unwrap_or_else(|| panic!("no block {name}"));
        assert!(rules.can_break(0, b), "a bare hand breaks {name}: needs level {}, tool for it {:?}", rules.needs(b), rules.tool_for(b));
        assert!(rules.speed(0, b) > 0.0, "{name} digs at {}", rules.speed(0, b));
    }
}

#[test]
fn the_first_crack_picture_already_shows() {
    let px = crate::hitfx::crack_pixels(0);
    let marks = px.chunks(4).filter(|p| p[3] > 0).count();
    assert!(marks >= 8, "first stage has only {marks} marks");
    let last = crate::hitfx::crack_pixels(9).chunks(4).filter(|p| p[3] > 0).count();
    assert!(last > marks);
}

/// A chest's lid swings up when it's opened, hides the block's own lid
/// while it's here, and goes when it has shut again (or the chest is gone).
#[test]
fn a_chest_lid_swings_up_and_back_down() {
    use crate::world::{Voxels, LID_SECONDS};
    let mut w = Voxels::empty(1);
    let at = IVec3::new(10, 5, 10);
    
    w.set(at, crate::blocks::CHEST);
    w.dirty.clear();
    w.set_lid(at, true, true);
    assert_eq!(w.lid_changes, vec![(at, true)], "the host sends it");
    assert!(!w.dirty.is_empty(), "the chunk is meshed again without its lid");
    w.step_lids(LID_SECONDS / 2.0);
    assert!(w.lids[&at].angle > 0.4 && w.lids[&at].angle < 0.6);
    w.step_lids(LID_SECONDS);
    assert_eq!(w.lids[&at].angle, 1.0);
    w.set_lid(at, false, false);
    w.step_lids(LID_SECONDS * 2.0);
    assert!(w.lids.is_empty(), "shut, it's let go");
    assert_eq!(w.lid_changes.len(), 1, "what came from the host isn't sent on");
    // a chest that's broken while open loses its lid at once
    w.set_lid(at, true, false);
    w.set(at, crate::blocks::AIR);
    w.step_lids(0.01);
    assert!(w.lids.is_empty());
}

/// Barrels have a lid too: its own box, hinged on the back edge.
#[test]
fn a_barrels_lid_is_its_own_box() {
    let (i, hinge) = crate::holders::lid_of(crate::blocks::BARREL).expect("a barrel has a lid");
    let b = crate::blocks::block(crate::blocks::BARREL);
    assert_eq!(b.model[i].from[1], 15, "a cap on the top");
    assert!((hinge.y * 16.0 - 15.0).abs() < 1e-4);
    assert!(crate::holders::lid_of(crate::blocks::CHEST).is_some() && crate::holders::lid_of(crate::blocks::STONE).is_none());
}

/// A torch put on a block's side hangs there, leaning out; it carries as a
/// torch, gives light, and falls away when its block does.
#[test]
fn torches_hang_on_the_sides_of_blocks() {
    use crate::blocks::{self, AIR, STONE, TORCH, WALL_TORCH};
    for q in 0..4u8 {
        let id = WALL_TORCH + q as blocks::BlockId;
        let b = blocks::block(id);
        assert_eq!((b.name, blocks::base(id), b.light), ("Torch", TORCH, true), "turn {q}");
        // it leans out from its wall, and the wall is the block opposite
        let lean = blocks::wall_torch_lean(q);
        assert_eq!(blocks::wall_torch_support(id, IVec3::new(5, 5, 5)), Some(IVec3::new(5, 5, 5) - lean));
        // its flame is the highest and furthest out of the stick, held in its own block
        let top = b.model.iter().max_by_key(|c| c.to[1]).unwrap();
        assert!(top.to.iter().all(|v| *v <= 16));
        assert!(crate::render::lamp(id).0 > 0.0);
    }
    // north's torch leans south, off the wall at z = 0
    let north = blocks::block(WALL_TORCH);
    assert!(north.model.iter().any(|c| c.from[2] == 0), "the stick starts at the wall");
    assert!(north.model.iter().all(|c| c.from[1] >= 2), "and is off the floor");
    assert_eq!(blocks::wall_torch_support(TORCH, IVec3::ZERO), None);
    // quarters match what the player's placing picks: a face looking south (+z)
    assert_eq!(blocks::quarter_looking(0.0, -1.0), 0);

    let mut w = flat_world();
    let wall = IVec3::new(10, 25, 10);
    let side = wall + IVec3::Z;
    w.set(wall, STONE);
    w.set(side, WALL_TORCH);
    assert_eq!(crate::player::unhung_torches(&w, wall), vec![side]);
    assert!(crate::player::unhung_torches(&w, wall + IVec3::X).is_empty());
    // taking the block away takes the torch with it
    w.changes.clear();
    let mut app = App::new();
    app.insert_resource(w);
    app.add_systems(Update, crate::player::settle_torches);
    app.world_mut().resource_mut::<Voxels>().set(wall, AIR);
    app.update();
    assert_eq!(app.world().resource::<Voxels>().at(side), AIR, "the torch fell with its wall");
}

#[test]
fn a_game_played_alone_keeps_its_player_in_its_mode_and_its_box() {
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { market: "http://127.0.0.1:9".into(), server: "http://127.0.0.1:9".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    let me = app.world().resource::<crate::net::Net>().my_id;
    let (lo, hi) = (Vec3::new(200.0, 80.0, 200.0), Vec3::new(210.0, 84.0, 210.0));
    {
        // as `arena.mode` and `arena.confine` say it
        let scripts = app.world().resource::<Scripts>();
        let mut sh = scripts.shared.lock().unwrap();
        sh.arena_modes.push((me, Some(false), true));
        sh.arena_confines.push((me, Some((lo, hi))));
    }
    app.update();
    let net = app.world().resource::<crate::net::Net>();
    assert!(matches!(net.role, crate::net::Role::Solo), "nobody's hosting");
    assert!(net.watching(), "they float");
    assert_eq!(net.confine_of(me), Some((lo, hi)), "inside the box");
}

#[test]
fn a_mini_game_makes_its_own_private_world_and_the_host_plays_it_like_a_guest() {
    use crate::creations::Library;
    let lib = Library::load();
    for id in crate::creations::ON_REQUEST {
        assert!(lib.list[*id].manifest.minigame, "{id} says it's a mini game");
        assert!(lib.is_minigame(id));
    }
    assert!(!lib.is_minigame("mossback") && lib.minigame_running() == false);
    // the world a game makes: no land, only itself, day, survival, nothing else
    let cfg = crate::worlds::game_config("wrangle", &lib).unwrap();
    assert_eq!(crate::worldcfg::seed_of(&cfg.seed), Some(crate::world::VOID_SEED));
    assert_eq!(cfg.creations.enable, vec!["wrangle".to_string()]);
    assert!(!cfg.creations.disable.contains(&"gates".to_string()) && cfg.creations.disable.contains(&"mossback".to_string()));
    cfg.check().unwrap();
    cfg.check_creations(&["wrangle".into()], &lib.list.keys().cloned().collect::<Vec<_>>()).unwrap();
    assert!(crate::worlds::game_config("mossback", &lib).is_err(), "a creature isn't a mini game");
    // the player at the host's own keyboard is held to the round like any guest
    let mut net = crate::net::Net::default();
    assert!(!net.watching() && net.kept().is_none());
    net.set_arena_mode(net.my_id, Some(true), true);
    assert!(net.watching() && net.kept() == Some(true));
    net.set_arena_mode(net.my_id, None, false);
    assert!(!net.watching() && net.kept().is_none());
}

#[test]
fn every_mini_game_carries_the_same_round_helper() {
    let lib = crate::creations::Library::load();
    let first = &lib.list["zone-rush"].files["round.luau"];
    for id in crate::creations::ON_REQUEST {
        assert_eq!(&lib.list[*id].files["round.luau"], first, "{id}'s round.luau is the one in Zone Rush, the starter to remix: change them together");
    }
}

#[test]
fn a_mini_game_from_the_market_is_treated_as_one_and_can_be_hosted() {
    use crate::creations::{Creation, Library, Origin};
    let mut lib = Library::load();
    let c = lib.list["zone-rush"].clone();
    // as the market sends it: someone's remix, brought in as a friend's
    let mut m = c.manifest.clone();
    m.name = "Sky Tag".into();
    m.by = "Ada".into();
    let payload = crate::creations::Payload { format: 1, id: "sky-tag".into(), manifest: m, files: c.files.clone(), knobs: Default::default(), code: Some("ABCD-1234".into()), all_ages: true };
    let id = lib.add(Creation::from_payload(payload, Origin::Friend("Ada".into())).unwrap());
    assert!(lib.is_minigame(&id), "its manifest says so");
    // it can be hosted: a private world that runs it and not the base game
    let cfg = crate::worlds::game_config(&id, &lib).unwrap();
    assert_eq!(cfg.creations.enable, vec![id.clone()]);
    let own: Vec<String> = lib.list.values().filter(|c| c.origin != Origin::Base || lib.is_minigame(&c.id)).map(|c| c.id.clone()).collect();
    cfg.check_creations(&own, &lib.list.keys().cloned().collect::<Vec<_>>()).unwrap();
    // a remix that isn't a mini game isn't offered
    let mut plain = lib.list["zone-rush"].clone();
    plain.id = "plain".into();
    plain.origin = Origin::Mine;
    plain.manifest.minigame = false;
    lib.list.insert("plain".into(), plain);
    assert!(crate::worlds::game_config("plain", &lib).is_err());
}

#[test]
fn each_game_keeps_one_saved_world_of_its_own() {
    home();
    use crate::creations::{Creation, Library, Origin};
    use crate::worlds;
    let mut lib = Library::load();
    let c = lib.list["zone-rush"].clone();
    let mut m = c.manifest.clone();
    m.name = "Lantern Chase".into();
    let payload = crate::creations::Payload { format: 1, id: "lantern-chase".into(), manifest: m, files: c.files.clone(), knobs: Default::default(), code: Some("WXYZ6789".into()), all_ages: true };
    let id = lib.add(Creation::from_payload(payload, Origin::Code("WXYZ6789".into())).unwrap());
    let world = worlds::game_world(&id, &lib).unwrap();
    assert_eq!(worlds::game_world(&id, &lib).unwrap(), world, "used again, not copied");
    assert!(worlds::list().iter().all(|k| k.id != world), "not among the player's worlds");
    // nor are the ones an earlier Host a game left behind
    let old = worlds::create(&worlds::game_config(&id, &lib).unwrap()).unwrap().id;
    assert!(worlds::list().iter().all(|k| k.id != old));
    let kept = worlds::list_games().into_iter().find(|k| k.id == world).unwrap();
    assert!(kept.game, "it starts fresh every time");
    assert_eq!(kept.minigame.as_deref(), Some("WXYZ6789"));
    // after a restart, the market's game is still on this computer
    let mut again = Library::load();
    worlds::remember_games(&mut again);
    assert!(again.list.values().any(|c| c.code.as_deref() == Some("WXYZ6789") && c.manifest.name == "Lantern Chase"));
}

#[test]
fn links_and_codes_on_the_command_line_open_a_creation_or_the_join_screen() {
    use crate::ui::Act;
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(crate::share::link_act(&args(&["potluck", "--code=n8gt-3wfa"])), Some(Act::LoadCode("N8GT3WFA".into())));
    assert_eq!(crate::share::link_act(&args(&["potluck", "potluck://c/N8GT-3WFA"])), Some(Act::LoadCode("N8GT3WFA".into())));
    assert_eq!(crate::share::link_act(&args(&["potluck", "potluck://join/play.example.org:47126"])), Some(Act::JoinLink("play.example.org:47126".into())));
    assert_eq!(crate::share::link_act(&args(&["potluck", "--code=short"])), None, "a code is 8 letters and numbers");
    assert_eq!(crate::share::link_act(&args(&["potluck", "potluck://join/bad address;rm"])), None, "an address is plain characters");
    assert_eq!(crate::share::link_act(&args(&["potluck", "--play"])), None);
}

#[test]
fn connection_errors_are_said_in_players_words() {
    use crate::share::plain;
    assert_eq!(plain("io: Connection refused (os error 111)"), "it isn't answering right now");
    assert_eq!(plain("timeout: global"), "it didn't answer in time");
    assert_eq!(plain("dns failed: failed to lookup address information: Name or service not known"), "check the internet connection, or the address");
    assert_eq!(plain("rustls: invalid peer certificate: Expired"), "its secure connection didn't check out");
    // words of our own stay as they are
    assert_eq!(plain("that address isn't a Potluck market"), "that address isn't a Potluck market");
}

/// Two bodies on flat ground, a puller facing -z (yaw 0) and a follower behind it.
fn hitch_pair() -> (Herd, Voxels) {
    use crate::blocks::GRASS;
    let mut w = Voxels::empty(1);
    for x in 0..64 {
        for z in 0..64 {
            for y in 0..=20 {
                w.set(IVec3::new(x, y, z), GRASS);
            }
        }
    }
    let mut herd = Herd::default();
    let mut puller = crate::net::blank_body_for_tests();
    puller.id = 1;
    puller.pos = Vec3::new(32.5, 21.0, 32.5);
    puller.half = Vec3::new(0.4, 1.0, 0.4);
    puller.hitch_back = Some(-0.9);
    puller.speed = 3.0;
    let mut sleigh = crate::net::blank_body_for_tests();
    sleigh.id = 2;
    sleigh.pos = Vec3::new(32.5, 21.0, 35.5);
    sleigh.half = Vec3::new(0.5, 0.6, 0.5);
    sleigh.hitch_front = Some(1.2);
    herd.bodies.insert(1, puller);
    herd.bodies.insert(2, sleigh);
    (herd, w)
}

#[test]
fn a_hitched_body_follows_on_a_loose_line_and_turns_after_its_puller() {
    let (mut herd, w) = hitch_pair();
    let mut rng = Rng::new(1);
    herd.hitch(2, 1, 0.5, false).expect("a puller with a harness and a sleigh with a tongue hitch");
    // settle, then walk the puller east
    for _ in 0..30 {
        creatures::step(&mut herd, &w, 0.05, &mut rng);
    }
    let still = herd.bodies[&2].pos;
    herd.bodies.get_mut(&1).unwrap().goal = Some(Vec3::new(50.0, 21.0, 32.5));
    herd.bodies.get_mut(&1).unwrap().wander = false;
    for _ in 0..200 {
        creatures::step(&mut herd, &w, 0.05, &mut rng);
    }
    let (p, s) = (&herd.bodies[&1], &herd.bodies[&2]);
    assert!(p.pos.x > 40.0, "the puller walked: {:?}", p.pos);
    assert!(s.pos.x > still.x + 5.0, "the sleigh was dragged along: {:?} from {still:?}", s.pos);
    let gap = (creatures::hitch_anchor(p) - creatures::hitch_point(s)).length();
    assert!(gap < 0.8, "the line holds within its slack: {gap}");
    // pulled east, its tongue turned toward the puller
    assert!(s.forward().x > 0.7, "the sleigh faces the way it's pulled: {:?}", s.forward());
    // a free sleigh stays where it's left
    herd.bodies.get_mut(&2).unwrap().hitch = None;
    let left = herd.bodies[&2].pos;
    herd.bodies.get_mut(&1).unwrap().goal = Some(Vec3::new(32.5, 21.0, 50.0));
    for _ in 0..100 {
        creatures::step(&mut herd, &w, 0.05, &mut rng);
    }
    assert!(herd.bodies[&2].pos.distance(left) < 0.2, "unhitched, it stays");
}

#[test]
fn hitching_follows_the_rules() {
    let (mut herd, _w) = hitch_pair();
    assert!(herd.hitch(1, 2, 0.5, false).is_err(), "a puller has no tongue to be pulled by");
    assert!(herd.hitch(2, 2, 0.5, false).is_err(), "never to itself");
    // a third body with both points, to make chains
    let mut mid = crate::net::blank_body_for_tests();
    mid.id = 3;
    mid.pos = Vec3::new(32.5, 21.0, 34.0);
    mid.hitch_front = Some(1.0);
    mid.hitch_back = Some(-1.0);
    herd.bodies.insert(3, mid);
    herd.hitch(3, 1, 0.5, false).unwrap();
    herd.hitch(2, 3, 0.5, false).unwrap();
    assert_eq!(herd.leaders(2), vec![3, 1]);
    assert_eq!(herd.followers(1), vec![3, 2]);
    // the puller can't be hitched behind its own follower: a loop
    herd.bodies.get_mut(&1).unwrap().hitch_front = Some(1.0);
    assert!(herd.hitch(1, 2, 0.5, false).is_err() || herd.bodies[&2].hitch_back.is_none());
    // one thing pulls one thing
    let mut other = crate::net::blank_body_for_tests();
    other.id = 4;
    other.pos = Vec3::new(33.5, 21.0, 35.0);
    other.hitch_front = Some(1.0);
    herd.bodies.insert(4, other);
    assert!(herd.hitch(4, 1, 0.5, false).is_err(), "its harness is taken");
    // too far
    herd.bodies.get_mut(&4).unwrap().pos = Vec3::new(60.0, 21.0, 60.0);
    herd.bodies.get_mut(&3).unwrap().hitch = None;
    assert!(herd.hitch(4, 1, 0.5, false).is_err(), "too far apart");
    // a player picking two, then a third time to let go
    herd.bodies.get_mut(&4).unwrap().pos = Vec3::new(33.5, 21.0, 35.0);
    let first = herd.hitch_press(7, 4);
    assert!(first.contains("picked"), "{first}");
    let then = herd.hitch_press(7, 1);
    assert!(then.contains("hitched") || then.contains("Can't"), "{then}");
}

#[test]
fn a_hitch_lets_go_when_its_puller_goes_or_they_part() {
    let (mut herd, w) = hitch_pair();
    let mut rng = Rng::new(2);
    herd.hitch(2, 1, 0.5, false).unwrap();
    herd.bodies.remove(&1);
    creatures::step(&mut herd, &w, 0.05, &mut rng);
    assert!(herd.bodies[&2].hitch.is_none(), "no puller, no hitch");
    let (mut herd, w) = hitch_pair();
    herd.hitch(2, 1, 0.5, false).unwrap();
    herd.bodies.get_mut(&1).unwrap().pos.x += 40.0;
    creatures::step(&mut herd, &w, 0.05, &mut rng);
    assert!(herd.bodies[&2].hitch.is_none(), "pulled apart");
}

#[test]
fn my_creations_from_the_market_are_offered_until_they_are_here_and_then_keep_their_code() {
    use crate::creations::{Library, Origin};
    use crate::share::MyMade;
    home();
    let mut lib = Library::load();
    let c = lib.list["zone-rush"].clone();
    let mut m = c.manifest.clone();
    m.name = "Market Only Tag".into();
    let payload = crate::creations::Payload { format: 1, id: "market-only-tag".into(), manifest: m, files: c.files.clone(), knobs: Default::default(), code: Some("MINE0001".into()), all_ages: true };
    let mut focus = crate::ui::Focus::default();
    let made = |code: &str, removed: bool| MyMade { code: code.into(), name: code.into(), version: 2, removed, ..Default::default() };
    focus.my_made = Some(vec![made("MINE0001", false), made("MINE0002", true)]);
    let codes = |f: &crate::ui::Focus, l: &Library| crate::ui::cloud_made(f, l).iter().map(|m| m.code.clone()).collect::<Vec<_>>();
    assert_eq!(codes(&focus, &lib), vec!["MINE0001"], "what the market still has and this device hasn't, not what's gone");
    let id = lib.install_mine(payload, "MINE0001", 2, true, false).unwrap();
    assert_eq!(lib.list[&id].origin, Origin::Mine, "it's the player's own, so it can be edited and shared again");
    assert_eq!(lib.marks[&id].code, "MINE0001", "and sharing it again makes its next version, not a second code");
    assert_eq!(lib.marks[&id].version, 2);
    assert!(codes(&focus, &lib).is_empty(), "once it's here it isn't offered again");
    let _ = std::fs::remove_dir_all(crate::settings::data_dir().join("creations").join(&id));
}

/// What the market asks a node to do before a game is let into the Arcade.
#[test]
fn a_game_has_its_trial_before_the_arcade() {
    home();
    let lib = crate::creations::Library::load();
    let c = lib.list["zone-rush"].clone();
    let world = crate::world::generate(crate::SEED);
    let t = crate::testing::trial(&c, &world, 4, 15);
    assert_eq!(t.problem, "");
    assert!(t.cases > 0 && t.bots == 4 && t.tick_ms > 0.0 && t.peak_ms > 0.0 && t.memory_mb > 0.0, "{t:?}");
    let mut plain = c.clone();
    plain.files.remove("test.luau");
    assert!(crate::testing::trial(&plain, &world, 4, 15).problem.contains("tests"), "a game without tests isn't let in");
}

#[test]
fn back_from_a_creations_page_and_its_screens_returns_to_the_list_it_came_from() {
    use crate::settings::Settings;
    use crate::ui::{Act, Acts, Focus, Screen, WorldInfo};
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { age_asked: true, ..Settings::default() }).insert_resource(crate::player::Me::default());
    app.world_mut().resource_mut::<WorldInfo>().in_world = true;
    let run = |app: &mut App, a: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(a);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let screen = |app: &App| app.world().resource::<Focus>().screen.clone();

    // Creations, a card, share, share again, and back out
    {
        let mut f = app.world_mut().resource_mut::<Focus>();
        f.go(Screen::Library);
        f.shelf = 2;
        f.sel = 3;
    }
    run(&mut app, Act::Inside("mossback".into()));
    assert_eq!(screen(&app), Screen::Inside("mossback".into()));
    run(&mut app, Act::Share("mossback".into()));
    assert_eq!(screen(&app), Screen::Share("mossback".into()));
    // Back and Esc on Share are Act::Inside, and the page's own Back is Act::Back
    run(&mut app, Act::Inside("mossback".into()));
    run(&mut app, Act::Tweak("mossback".into()));
    run(&mut app, Act::Inside("mossback".into()));
    run(&mut app, Act::Back);
    assert_eq!(screen(&app), Screen::Library, "Back goes to the list, not the game");
    let f = app.world().resource::<Focus>();
    assert_eq!((f.shelf, f.sel), (2, 3), "same shelf and place");
    assert!(f.inside_from.is_none());

    // a creation looked at from the world still goes back to the game
    run(&mut app, Act::Resume);
    run(&mut app, Act::Inside("mossback".into()));
    run(&mut app, Act::Back);
    assert_eq!(screen(&app), Screen::Playing);

    // a friend's creations and a market row come back to theirs
    for from in [Screen::FriendMade("ABCD".into()), Screen::MyMade("EFGH".into())] {
        app.world_mut().resource_mut::<Focus>().go(from.clone());
        run(&mut app, Act::Inside("mossback".into()));
        run(&mut app, Act::Share("mossback".into()));
        run(&mut app, Act::Inside("mossback".into()));
        run(&mut app, Act::Back);
        assert_eq!(screen(&app), from);
    }
}

#[test]
fn a_confirmed_helper_publish_goes_to_the_market_without_the_screen() {
    use crate::bridge::Publishing;
    use crate::settings::Settings;
    use crate::ui::{Focus, Screen};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { age_asked: true, dev_bridge_publish: true, ..Settings::default() }).insert_resource(crate::player::Me::default());
    let (tx, rx) = std::sync::mpsc::channel();
    let mut lib = Library::load();
    let id = lib.remix("mossback", "Ada").unwrap();
    *app.world_mut().resource_mut::<Library>() = lib;
    app.world_mut().resource_mut::<Focus>().agent_share = Some(Publishing {
        id,
        everyone: false,
        force: false,
        confirmed: true,
        reply: tx,
        from: Screen::Playing,
        until: crate::time::Instant::now() + Duration::from_secs(100),
        sharing: false,
    });
    app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    let f = app.world().resource::<Focus>();
    assert!(f.agent_share.as_ref().is_some_and(|a| a.sharing), "the share was sent without asking");
    assert!(!matches!(f.screen, Screen::AgentShare(..)), "and the player wasn't asked");
    assert!(rx.try_recv().is_err(), "no answer until the market has answered");
}

#[test]
fn a_creation_has_a_player_carry_a_thing() {
    home();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    let code = r##"
        local world = require("@potluck/world@0.52")
        local t = 0
        world.every(0.05, function()
            t += 1
            if t == 1 then world.carry(7, { { size = { 0.5, 0.5, 0.5 }, at = { 0, 0.25, 0 }, color = "#ff0000" } }) end
            if t == 3 then world.carry(7, nil) end
        end)
    "##;
    scripts.start(&creation(code), &mut herd).unwrap();
    let mut seen = Vec::new();
    for _ in 0..20 {
        scripts.tick(&mut voxels, &mut herd, 0.05);
        if let Some(list) = scripts.carried_changes() {
            seen.push(list);
        }
    }
    assert_eq!(seen.len(), 2, "told when picked up and when put down: {seen:?}");
    assert_eq!((seen[0][0].0, seen[0][0].1.len()), (7, 1));
    assert_eq!(seen[1], vec![]);
    assert!(crate::held::carry_thing(&seen[0][0].1) >= 0xF000, "numbered past every block and item");
}

#[test]
fn a_creation_takes_the_map_away() {
    home();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    scripts.players = vec![PlayerInfo { id: 7, name: "Ada".into(), pos: Vec3::ZERO }];
    scripts.start(&creation("require(\"@potluck/ui@0.8\").map(nil, false)"), &mut herd).unwrap();
    let mut me = crate::player::Me::default();
    for (pid, change) in scripts.ui_changes(&[7]) {
        if pid == 7 {
            me.show(change);
        }
    }
    assert!(me.map_hidden() && !me.no_hotbar());
}

#[test]
fn a_mini_games_world_pauses_to_only_what_a_round_uses() {
    home();
    let mut lib = Library::load();
    let mut focus = crate::ui::Focus::default();
    focus.screen = crate::ui::Screen::Pause;
    let labels = |lib: &Library| crate::ui::menu_items(&focus, lib, &Scripts::default(), &Default::default(), &crate::ui::WorldInfo { in_world: true, ..Default::default() }).1.into_iter().map(|i| i.label).collect::<Vec<_>>();
    lib.running = vec!["gates".into(), "hearths".into(), "zone-rush".into()];
    let round = labels(&lib);
    assert!(round.contains(&"Back to the game".into()) && round.contains(&"Leave the game".into()), "{round:?}");
    assert!(!round.iter().any(|l| l == "Goals" || l == "Map" || l == "Enter a code"), "{round:?}");
    // a game brought into an ordinary world leaves its menu alone
    lib.running.push("mossback".into());
    assert!(labels(&lib).contains(&"Back to the world".into()));
}

/// Make with an AI helper: a younger player needs a parent's PIN to turn it
/// on, it comes on once the PIN is right, and turning it off needs nobody.
#[test]
fn an_ai_helper_needs_a_parents_yes_for_a_younger_player() {
    use crate::ui::{menu_items, Act, Acts, Focus, Kind, Screen, WorldInfo};
    use bevy::ecs::system::RunSystemOnce;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { age_asked: true, young: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.init_resource::<crate::input::Controls>().init_resource::<Focus>().init_resource::<crate::ui::Toasts>().init_resource::<crate::render::Clock>();
    let run = |app: &mut App, act: Act| {
        app.world_mut().resource_mut::<Acts>().0.push(act);
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
        app.world_mut().run_system_once(crate::game::do_acts).unwrap();
    };
    let on = |app: &App| app.world().resource::<crate::settings::Settings>().dev_bridge;
    run(&mut app, Act::OpenHelper);
    assert!(app.world().resource::<Focus>().screen == Screen::Helper);
    run(&mut app, Act::HelperOn(true));
    assert!(!on(&app) && app.world().resource::<Focus>().status.contains("PIN"), "no PIN yet: a parent sets one first");
    let mut settings = app.world_mut().resource_mut::<crate::settings::Settings>();
    settings.parent_pin = settings.pin_hash("2468");
    run(&mut app, Act::HelperOn(true));
    assert!(matches!(&app.world().resource::<Focus>().screen, Screen::ParentOk(a) if **a == Act::HelperOn(true)));
    run(&mut app, Act::ParentOk("1357".into()));
    assert!(!on(&app), "not with the wrong PIN");
    run(&mut app, Act::ParentOk("2468".into()));
    assert!(on(&app) && app.world().resource::<Focus>().screen == Screen::Helper);
    // each helper's line has the address in it, and goes once one is connected
    let mut focus = Focus::default();
    focus.go(Screen::Helper);
    let settings = app.world().resource::<crate::settings::Settings>().clone();
    let copies = |focus: &Focus| menu_items(focus, &Library::default(), &Scripts::default(), &settings, &WorldInfo::default()).1.iter().filter_map(|i| match &i.kind { Kind::Button(Act::CopyText(t)) if t.contains("127.0.0.1") => Some(t.clone()), _ => None }).collect::<Vec<_>>();
    assert!(copies(&focus).len() >= 3 && copies(&focus).iter().all(|t| !t.contains("{}")), "{:?}", copies(&focus));
    focus.helper = Some("Claude Code".into());
    assert!(copies(&focus).is_empty());
    run(&mut app, Act::HelperOn(false));
    assert!(!on(&app));
}

/// `new_game` gives a helper a game of the player's own to change: a copy of
/// Zone Rush with its own name and words, whose tests still pass.
#[test]
fn an_ai_helper_starts_a_game_from_one_that_works() {
    use crate::bridge::{self, Cx};
    use serde_json::json;
    home();
    let open = bridge::listen(0).unwrap();
    let mut voxels = world();
    let mut lib = Library::load();
    let (mut scripts, mut herd, mut net) = (Scripts::default(), Herd::default(), crate::net::Net::default());
    let (mut toasts, mut edits) = (crate::ui::Toasts::default(), crate::KnobEdits::default());
    let mut cx = Cx { lib: &mut lib, scripts: &mut scripts, herd: &mut herd, net: &mut net, toasts: &mut toasts, voxels: &mut voxels, edits: &mut edits, me: None, halves: None, in_world: true, survival: false, maker: "Ada".into(), day: 0.5 };
    assert!(bridge_tool(&open, &mut cx, "new_game", json!({ "name": "x" })).1, "a name is 2 letters at least");
    let (text, err) = bridge_tool(&open, &mut cx, "new_game", json!({ "name": "Melting Floor", "about": "The floor melts under you." }));
    assert!(!err && text.contains("Made Melting Floor"), "{text}");
    let (id, dir) = cx.lib.list.iter().find(|(_, c)| c.manifest.name == "Melting Floor").map(|(id, c)| (id.clone(), c.dir.clone().unwrap())).unwrap();
    let toml = std::fs::read_to_string(dir.join("potluck.toml")).unwrap();
    assert!(toml.contains("The floor melts under you.") && toml.contains("minigame = true") && !toml.contains("[from]") && toml.contains("# "), "a new game, with the notes in its files: {toml}");
    assert!(dir.join("round.luau").exists() && dir.join("../.potluck/guide/hud.md").exists());
    let (text, err) = bridge_tool(&open, &mut cx, "guide", json!({ "example": "obstacle-run" }));
    assert!(!err && text.contains("===== main.luau ====="));
    let (text, err) = bridge_tool(&open, &mut cx, "guide", json!({ "page": "stage" }));
    assert!(!err && text.contains("@potluck/stage"));
    assert!(!cx.lib.running.contains(&id), "a mini game isn't started in the world it's made in");
    let _ = std::fs::remove_dir_all(dir);
}

/// Social's pages: who's playing first under Friends, requests with their
/// answers under Requests, and the code to give out under Add friend.
#[test]
fn social_has_friends_requests_adding_and_privacy() {
    use crate::share::{Asking, Friend, Friends, OpenWorld};
    use crate::ui::{menu_items, Act, Focus, Kind, Screen, WorldInfo};
    let f = |n: &str| Friend { handle: n.to_lowercase(), name: n.into() };
    let mut focus = Focus::default();
    focus.go(Screen::Friends);
    focus.friends = Some(Friends { code: "B7K2QX9M".into(), friends: vec![f("Drew"), f("Kaden")], asking: vec![Asking { id: 4, handle: "alex".into(), name: "Alex".into(), young: false, more: false }], asked: vec![], blocked: vec![f("Pat")] });
    focus.open_worlds = vec![OpenWorld { handle: "kaden".into(), name: "Moss Valley".into(), ..Default::default() }];
    let on = |focus: &mut Focus, page: usize| {
        focus.social = page;
        menu_items(focus, &Library::default(), &Scripts::default(), &crate::settings::Settings::default(), &WorldInfo::default()).1
    };
    let v = on(&mut focus, 0);
    assert!(v.iter().any(|i| i.label == "Invite friends"), "the party comes first");
    let v = on(&mut focus, 1);
    assert!(v[0].label.contains("see Requests"), "someone waiting is said first");
    assert!(matches!(&v[1].kind, Kind::Go(Act::OpenFriend(h), s) if h == "kaden" && s == "in Moss Valley"));
    assert!(matches!(&v[2].kind, Kind::Go(Act::OpenFriend(h), s) if h == "drew" && s.is_empty()));
    let v = on(&mut focus, 2);
    assert!(v[0].label.contains("Alex"));
    assert!(matches!(v[1].kind, Kind::Chip(Act::AnswerFriend(4, true))) && v[1].label == "Accept");
    assert!(matches!(v[2].kind, Kind::Chip(Act::AnswerFriend(4, false))) && v[2].label == "Decline");
    let v = on(&mut focus, 3);
    assert!(v.iter().any(|i| i.kind == Kind::Big && i.label == "B7K2-QX9M"));
    focus.makers = Some(vec![crate::share::Maker { handle: "lin".into(), name: "Lin".into(), things: 2, newest: "Moss Kart".into(), newest_key: "ABCD2345".into(), newest_at: 1 }]);
    let v = on(&mut focus, 4);
    assert!(matches!(&v[0].kind, Kind::Go(Act::OpenFollowing(h), s) if h == "lin" && s.starts_with("Moss Kart")));
    let v = on(&mut focus, 5);
    assert!(v.iter().any(|i| matches!(&i.kind, Kind::Button(Act::Unblock(h)) if h == "pat")));
}

/// The arms pump forward and up, then back and down, and the shoulder only
/// slides along the arm, staying out of sight below the edge of the view
/// at every field of view, so the arm never comes away from the screen's edge.
#[test]
fn the_arms_pump_forward_and_up_and_stay_at_the_edge() {
    use crate::held::{pump, shoulder_in_view};
    let shoulder = shoulder_in_view();
    let quarter = std::f32::consts::FRAC_PI_2;
    let moved = pump(quarter, 1.0, 1.0).transform_point(shoulder) - shoulder;
    assert!(moved.z < 0.0 && moved.y > 0.0, "forward and up: {moved}");
    let back = pump(3.0 * quarter, 1.0, 1.0).transform_point(shoulder) - shoulder;
    assert!(back.z > 0.0 && back.y < 0.0, "back and down: {back}");
    for setting in [70.0f32, 90.0, 110.0] {
        let half = (setting.to_radians() * 0.75 / 2.0).tan();
        for k in 0..16 {
            let phase = k as f32 / 16.0 * std::f32::consts::TAU;
            for side in [1.0, -1.0] {
                let at = pump(phase, 1.0, side).transform_point(shoulder);
                let depth = (-at.z).max(0.05);
                assert!(at.y < -depth * half, "{setting} {phase} {side}: the shoulder shows at {at}");
            }
        }
    }
    assert!(!crate::settings::Settings::default().left_handed, "the main arm is the right one until changed");
}

#[test]
fn a_mini_games_areas_hold_the_hosts_own_player() {
    use bevy::ecs::system::RunSystemOnce;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { survival: false, ..Default::default() }).insert_resource(crate::player::Me::default()).init_resource::<crate::input::Controls>().init_resource::<crate::ui::Focus>().init_resource::<crate::ui::Toasts>().init_resource::<crate::render::Clock>();
    app.world_mut().resource_mut::<crate::ui::Focus>().screen = crate::ui::Screen::Playing;
    let at = IVec3::new(0, 100, 0);
    let mut v = app.world_mut().resource_mut::<crate::world::Voxels>();
    v.set(at, crate::blocks::by_name("Snow").unwrap());
    v.arena.put(crate::arena::Area { key: "rink".into(), min: at - IVec3::splat(4), max: at + IVec3::splat(4), rule: crate::arena::Rule::All, players: None, breaks: Default::default(), pvp: false }).unwrap();
    let dig = |app: &mut App| {
        // standing on it, looking straight down
        let mut me = crate::player::Me::default();
        (me.pos, me.pitch) = (at.as_vec3() + Vec3::new(0.5, 1.0, 0.5), -1.55);
        app.insert_resource(me);
        let mut c = app.world_mut().resource_mut::<crate::input::Controls>();
        (c.break_held, c.break_pressed) = (true, true);
        app.world_mut().run_system_once(crate::player::build).unwrap();
        app.world().resource::<crate::world::Voxels>().at(at)
    };
    assert_eq!(dig(&mut app), crate::blocks::by_name("Snow").unwrap(), "the game's floor stays");
    app.world_mut().resource_mut::<crate::world::Voxels>().arena.remove("rink");
    assert_eq!(dig(&mut app), crate::blocks::AIR, "and digs as ever outside a game");
}

/// A mini game's `arena.confine` keeps this game's own player in its box and
/// lets them go again.
#[test]
fn a_mini_games_box_keeps_a_player_in() {
    let mut net = crate::net::Net::default();
    let me = net.my_id;
    let (lo, hi) = (Vec3::new(0.0, 10.0, 0.0), Vec3::new(10.0, 20.0, 10.0));
    assert!(net.inside_confine(me, Vec3::new(99.0, 0.0, 0.0)), "free with no box");
    net.set_confine(me, Some((lo, hi)));
    assert!(net.inside_confine(me, Vec3::new(5.0, 12.0, 5.0)));
    assert!(!net.inside_confine(me, Vec3::new(5.0, 9.0, 5.0)), "not through the floor");
    assert!(!net.inside_confine(me, Vec3::new(11.0, 12.0, 5.0)), "nor out of its side");
    net.set_confine(me, None);
    assert!(net.inside_confine(me, Vec3::new(99.0, 0.0, 0.0)));
}

#[test]
fn back_goes_up_one_level_to_the_line_left() {
    use crate::ui::{back_default, Act, Focus, Screen};
    let mut f = Focus::default();
    f.go(Screen::Settings);
    f.sel = 4;
    f.go(Screen::Keys);
    f.go(Screen::Controls);
    assert_eq!(f.trail.len(), 3, "the title, Settings and Keys are behind Controls");
    assert_eq!(f.up().unwrap().screen, Screen::Keys);
    let c = f.up().unwrap();
    assert_eq!((c.screen.clone(), c.sel), (Screen::Settings, 4));
    f.go_back(c);
    assert_eq!((f.screen.clone(), f.sel), (Screen::Settings, 4), "back to the line it was left on");
    assert_eq!(f.trail.len(), 1, "going back puts nothing more on the trail");
    // opening a screen that's already behind comes back to it
    f.go(Screen::Keys);
    f.go(Screen::Settings);
    assert_eq!(f.trail.len(), 1);
    // the roots start the trail again
    f.go(Screen::Friends);
    f.go(Screen::Pause);
    assert!(f.trail.is_empty());
    // a question is answered, never gone back to
    f.go(Screen::Settings);
    f.go(Screen::Age(Box::new(Act::AskLink)));
    f.go(Screen::Friends);
    assert!(f.trail.iter().all(|c| !c.screen.is_question()));
    // with nothing behind it, up one level anyway
    assert_eq!(back_default(&Screen::Controls, false), Screen::Keys);
    assert_eq!(back_default(&Screen::Friend("ada".into()), true), Screen::Friends);
    assert_eq!(back_default(&Screen::Waypoint(1), true), Screen::Map);
    assert_eq!(back_default(&Screen::Settings, true), Screen::Pause);
    assert_eq!(back_default(&Screen::Settings, false), Screen::Title);
}

#[test]
fn a_dialog_puts_the_safe_choice_first_and_the_last_try_last() {
    use crate::ui::{button, dialog, note, Act, Kind};
    let (title, items) = dialog("Sure?", vec![note("Words.")], button("Stay", Act::Back), vec![button("Do it", Act::Leave)], "It failed.");
    assert_eq!(title, "Sure?");
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["Words.", "Stay", "Do it", "It failed."]);
    assert!(matches!(&items[1].kind, Kind::Button(Act::Back)));
}

#[test]
fn the_map_and_chat_panels_scale_like_every_menu() {
    assert_eq!(crate::map::panel(720.0), crate::map::PANEL);
    assert_eq!(crate::map::panel(1440.0), 2.0 * crate::map::PANEL);
    assert_eq!(crate::chat::width(2160.0), 2.5 * crate::chat::WIDTH, "scaled no further than the rest");
    assert_eq!(crate::chat::width(360.0), 0.75 * crate::chat::WIDTH);
}

#[test]
fn a_draft_goes_out_to_friends_and_a_shared_creation_goes_back_a_version() {
    use crate::creations::{Draft, Library, Mark};
    use crate::settings::Settings;
    use crate::ui::{draft_left, menu_items, now_unix, Act, Focus, Kind, Screen, WorldInfo};
    home();
    let mut lib = Library::load();
    let id = lib.remix("mossback", "Ada").unwrap();
    let scripts = Scripts::default();
    let settings = Settings { age_asked: true, ..Default::default() };
    let mut focus = Focus::default();
    focus.go(Screen::Share(id.clone()));
    let acts = |lib: &Library, focus: &Focus| -> Vec<Act> { menu_items(focus, lib, &scripts, &settings, &WorldInfo::default()).1.into_iter().filter_map(|i| if let Kind::Button(a) = i.kind { Some(a) } else { None }).collect() };
    let share = acts(&lib, &focus);
    assert!(share.contains(&Act::OpenDraft(id.clone())) && !share.contains(&Act::OpenUndo(id.clone())), "{share:?}");
    focus.go(Screen::TestDraft(id.clone()));
    let first = acts(&lib, &focus);
    assert!(first.contains(&Act::DraftOut(id.clone())) && !first.contains(&Act::DraftEnd(id.clone())), "{first:?}");
    // a draft out can be sent again or ended, and isn't its market code
    let now = now_unix();
    lib.draft(&id, Some(Draft { code: "DRAF0001".into(), sent: now }));
    assert!(acts(&lib, &focus).contains(&Act::DraftEnd(id.clone())));
    assert!(lib.list[&id].code.is_none() && !lib.marks.contains_key(&id));
    assert_eq!(Library::load().drafts[&id].code, "DRAF0001", "it's remembered");
    let d = lib.drafts[&id].clone();
    assert_eq!(draft_left(&focus, &d, now), "Friends can load it for 7 more days.");
    assert_eq!(draft_left(&focus, &d, now + 8 * 86400), "It has run out.");
    // the market's word on when wins, and it isn't offered as one this device lacks
    focus.my_made = Some(vec![crate::share::MyMade { code: "DRAF0001".into(), visibility: "draft".into(), expires: now + 100, ..Default::default() }]);
    assert_eq!(draft_left(&focus, &d, now), "It runs out today.");
    assert!(crate::ui::cloud_made(&focus, &lib).is_empty());
    lib.draft(&id, None);
    // going back needs a version to go back to
    focus.go(Screen::Share(id.clone()));
    lib.mark(&id, Mark { code: "LIVE0001".into(), version: 1, everyone: true });
    assert!(!acts(&lib, &focus).contains(&Act::OpenUndo(id.clone())));
    lib.mark(&id, Mark { code: "LIVE0001".into(), version: 2, everyone: true });
    assert!(acts(&lib, &focus).contains(&Act::OpenUndo(id.clone())));
    focus.go(Screen::GoBack(id.clone()));
    assert!(acts(&lib, &focus).contains(&Act::GoBackDo(id.clone())));
    let _ = std::fs::remove_dir_all(crate::settings::data_dir().join("creations").join(&id));
}

/// The official story's ledger names every item and every creature-making
/// base creation in some act (or marks it optional with a reason), so adding
/// one to Potluck forces a decision about where the story introduces it.
#[test]
fn story_covers_everything() {
    let ledger: toml::Table = include_str!("../../../assets/story/ledger.toml").parse().unwrap();
    let mut items = std::collections::HashSet::new();
    let mut made = std::collections::HashSet::new();
    for (key, v) in &ledger {
        if key == "optional" {
            made.extend(v.as_table().unwrap().keys().cloned());
            continue;
        }
        let t = v.as_table().unwrap();
        let list = |k: &str| -> Vec<String> {
            t[k].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
        };
        items.extend(list("items"));
        made.extend(list("creatures"));
    }
    for item in crate::items::ITEMS {
        assert!(items.contains(item.name), "the story doesn't meet {:?}: add it to an act in assets/story/ledger.toml", item.name);
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../creations");
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        let makes = std::fs::read_dir(e.path()).into_iter().flatten().flatten().any(|f| {
            let n = f.file_name().to_string_lossy().to_string();
            n.ends_with(".luau") && n != "test.luau" && std::fs::read_to_string(f.path()).map_or(false, |s| s.contains("world.creature"))
        });
        if makes && id != "types" {
            assert!(made.contains(&id), "the story doesn't meet {id}'s creatures: add it to an act or [optional] in assets/story/ledger.toml");
        }
    }
}

#[test]
fn lighting_that_stops_a_phone_is_let_go() {
    let home = std::env::temp_dir().join(format!("potluck-stopped-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    crate::tests::home();
    let mut s = crate::settings::Settings { lighting: "medium".into(), ..Default::default() };
    // nothing went wrong
    assert_eq!(crate::render::recover(&home, &mut s), None);
    // it stopped before Medium had run for long
    std::fs::write(home.join("stopped"), "").unwrap();
    assert_eq!(crate::render::recover(&home, &mut s).as_deref(), Some("medium"));
    assert_eq!(s.lighting, "low");
    assert_eq!(crate::render::recover(&home, &mut s), None, "once");
    // where Medium has run well, one stop isn't its doing, but two in a row are
    s.lighting = "medium".into();
    std::fs::write(home.join("lighting-ok"), "medium").unwrap();
    std::fs::write(home.join("stopped"), "").unwrap();
    assert_eq!(crate::render::recover(&home, &mut s), None);
    std::fs::write(home.join("stopped"), "").unwrap();
    assert_eq!(crate::render::recover(&home, &mut s).as_deref(), Some("medium"));
    std::fs::remove_dir_all(&home).unwrap();
}

/// The field guide's page of commands comes from this list, so each says
/// what it does.
#[test]
fn every_command_has_words_for_the_field_guide() {
    let list = crate::commands::list();
    assert!(list.len() >= 20, "{}", list.len());
    for c in &list {
        assert!(c.lines.iter().all(|l| !l.what.is_empty()), "/{} says nothing about what it does", c.name);
    }
}

/// Ops name players by a question in place of a name, answered by the host
/// from where whoever asks stands, and never by anyone else.
#[test]
fn selectors_find_players_by_what_the_host_knows() {
    use crate::chat::{Chat, Speaker, CONSOLE};
    use crate::commands::{host, Answer, Player};
    let at = |id: u32, name: &str, x: f32, survival: bool, level: u32| Player { id, name: name.into(), op: id == 1 || id == CONSOLE, pos: Vec3::new(x, 10.0, 0.0), survival, level, ..Default::default() };
    // two players share a name
    let here = [at(1, "Ken", 0.0, true, 3), at(2, "Drew", 5.0, true, 10), at(3, "Drew", 50.0, false, 0), Player { young: true, ..at(4, "Cy", 20.0, true, 1) }, at(CONSOLE, "Console", 0.0, false, 0)];
    let mut chat = Chat::default();
    let mut ask = |id: u32, text: &str| host(&mut chat, crate::commands::Asked { who: Speaker { id, name: "Somebody", young: false }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(CONSOLE), cheats: true, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    let mut healed = |id: u32, who: &str| -> Result<Vec<u32>, String> {
        Ok(ask(id, &format!("/heal {who}"))?.into_iter().map(|a| if let Answer::Vital { to, .. } = a { to } else { panic!("{a:?}") }).collect())
    };
    for (who, found) in [
        ("@a", vec![1, 2, 3, 4]),
        ("@s", vec![1]),
        ("@p", vec![1]),
        ("@p[name=!Ken]", vec![2]),
        ("@a[distance=..20]", vec![1, 2, 4]),
        ("@a[distance=1..20,sort=furthest]", vec![4, 2]),
        ("@a[name=drew]", vec![2, 3]),
        ("@a[name=drew,name=cy]", vec![2, 3, 4]),
        ("@a[name=!drew,name=!cy]", vec![1]),
        ("@a[gamemode=creative]", vec![3]),
        ("@a[gamemode=!creative,level=3..]", vec![1, 2]),
        ("@a[x=48,distance=..3]", vec![3]),
        ("@a[x=4,dx=20,y=10,dy=0,z=0]", vec![2, 4]),
        ("@a[sort=nearest,limit=2]", vec![1, 2]),
    ] {
        assert_eq!(healed(1, who), Ok(found), "{who}");
    }
    assert_eq!(healed(1, "@r").unwrap().len(), 1);
    assert_eq!(healed(1, "@a[level=99]"), Err("That finds nobody here.".into()));
    assert!(healed(2, "@a").is_err() && healed(2, "@s").is_err(), "not an op");
    // the console is nobody and nowhere
    assert_eq!(healed(CONSOLE, "@a"), Ok(vec![1, 2, 3, 4]));
    assert!(healed(CONSOLE, "@s").is_err() && healed(CONSOLE, "@p").unwrap_err().contains("nowhere") && healed(CONSOLE, "").is_err());
    assert_eq!(healed(CONSOLE, "@p[x=49,y=10,z=0]"), Ok(vec![3]));
    // younger players are sent about like anyone
    assert!(matches!(ask(1, "/tp @a[name=Cy] Ken").unwrap().as_slice(), [Answer::Go { who: 4, .. }, Answer::Tell { who: 1, .. }]));
    assert!(matches!(ask(1, "/tp @a[name=drew,distance=..9] @s").unwrap().as_slice(), [Answer::Go { who: 2, .. }, Answer::Tell { who: 1, .. }]));
    // an op can't make ops
    assert_eq!(ask(1, "/op Drew").unwrap_err(), "Only whoever owns this world can do that.");
    // the way a found player is named inside isn't one anybody can type
    assert!(ask(1, "/heal \u{1}2").is_err());
}

/// `/execute`: as and where others are, tests, and by whose word.
#[test]
fn execute_runs_a_command_as_and_where_others_are() {
    use crate::chat::{Chat, Speaker, CONSOLE};
    use crate::commands::{host, Answer, Going, Player};
    let at = |id: u32, name: &str, x: f32| Player { id, name: name.into(), op: id == 1 || id == CONSOLE, pos: Vec3::new(x, 10.0, 0.5), survival: true, trips: (false, true), ..Default::default() };
    // Drew looks west, and Cy is incognito
    let here = [at(1, "Ken", 0.5), Player { way: (std::f32::consts::FRAC_PI_2, 0.0), ..at(2, "Drew", 5.5) }, at(3, "Bo", 50.5), Player { quiet: true, ..at(4, "Cy", 20.5) }, at(CONSOLE, "Console", 0.0)];
    let gold = crate::blocks::by_name("Sandstone").unwrap();
    let block = |p: IVec3| (p.x < 100).then_some(if p == IVec3::new(5, 9, 0) { gold } else { crate::blocks::STONE });
    let mut chat = Chat::default();
    let mut ask = |id: u32, owner: u32, text: &str| host(&mut chat, crate::commands::Asked { who: Speaker { id, name: "Ken", young: false }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(owner), cheats: true, block: &block, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    let mut healed = |line: &str| -> Result<Vec<u32>, String> { Ok(ask(1, CONSOLE, line)?.into_iter().filter_map(|a| if let Answer::Vital { to, .. } = a { Some(to) } else { None }).collect()) };
    for (line, found) in [
        ("/execute as @a run heal", vec![1, 2, 3, 4]),
        ("/execute as @a run heal @s", vec![1, 2, 3, 4]),
        ("/execute as Bo run heal @p", vec![1]),
        ("/execute at Bo run heal @p", vec![3]),
        ("/execute at Bo run heal @s", vec![1]),
        ("/execute as Bo at @s run heal @p", vec![3]),
        ("/execute positioned 21 10 0 run heal @p", vec![4]),
        ("/execute positioned as Bo run heal @p", vec![3]),
        ("/execute as @a at @s if block ~ ~-1 ~ sandstone run heal @s", vec![2]),
        // Cy, who's incognito, isn't told apart from where they stand
        ("/execute as @a at @s unless block ~ ~-1 ~ sandstone run heal @s", vec![1, 3]),
        ("/execute as @a at @s unless entity @a[distance=1..10] run heal", vec![3]),
        ("/execute at Cy if block 5 9 0 sandstone run heal", vec![1]),
        ("/execute as Cy at Cy if entity Bo run heal @s", vec![4]),
        ("/execute as @a at @s if entity @a[distance=1..10] run heal", vec![1, 2]),
        ("/execute as @a run execute at @s if block ~ ~-1 ~ sandstone run heal Bo", vec![3]),
        ("/execute if entity Bo run heal", vec![1]),
    ] {
        assert_eq!(healed(line), Ok(found), "{line}");
    }
    assert!(healed("/execute if entity @a[name=Zed] run heal").unwrap_err().contains("didn't pass"));
    // land that isn't here is neither
    assert!(healed("/execute if block 200 0 0 stone run heal").is_err() && healed("/execute unless block 200 0 0 stone run heal").is_err());
    // a crowd as a crowd as a crowd stops somewhere
    assert!(healed(&format!("/execute {}run heal", "at @a ".repeat(6))).unwrap_err().contains("more than 1000"));

    let mut goes = |line: &str| -> Result<Vec<(u32, [f32; 3], bool)>, String> { Ok(ask(1, CONSOLE, line)?.into_iter().filter_map(|a| if let Answer::Go { who, going: Going { at, by, .. } } = a { Some((who, at.to_array().map(|v| (v * 100.0).round() / 100.0), by.is_some())) } else { None }).collect()) };
    for (line, to) in [
        ("/tp ~ ~5 ~", (1, [0.5, 15.0, 0.5], false)),
        ("/tp Bo ~ ~5 ~", (3, [0.5, 15.0, 0.5], true)),
        ("/execute at Drew run tp ~ ~5 ~", (1, [5.5, 15.0, 0.5], false)),
        ("/execute as Bo at @s run tp ~ ~5 ~", (3, [50.5, 15.0, 0.5], true)),
        ("/execute as Bo run tp Drew", (3, [5.5, 10.0, 0.5], true)),
        // three ahead of Drew, who looks west; and one to the left of that is south
        ("/execute at Drew run tp ^ ^ ^3", (1, [2.5, 10.0, 0.5], false)),
        ("/execute at Drew run tp ^1 ^ ^3", (1, [2.5, 10.0, 1.5], false)),
        ("/execute at Drew anchored eyes run tp ^ ^ ^3", (1, [2.5, 11.62, 0.5], false)),
        // Minecraft's turns: 0 south, 90 west, -90 east, and 90 straight down
        ("/execute rotated 0 0 run tp ^ ^ ^3", (1, [0.5, 10.0, 3.5], false)),
        ("/execute rotated -90 0 run tp ^ ^ ^3", (1, [3.5, 10.0, 0.5], false)),
        ("/execute rotated 0 0 rotated ~90 ~90 run tp ^ ^ ^3", (1, [0.5, 7.0, 0.5], false)),
        ("/execute rotated as Drew run tp ^ ^ ^3", (1, [-2.5, 10.0, 0.5], false)),
        ("/execute facing entity Bo run tp ^ ^ ^3", (1, [3.5, 10.0, 0.5], false)),
        ("/execute anchored eyes facing entity Bo eyes run tp ^ ^ ^3", (1, [3.5, 11.62, 0.5], false)),
        ("/execute facing 0.5 20 0.5 run tp ^ ^ ^3", (1, [0.5, 13.0, 0.5], false)),
        ("/execute align xz run tp ~ ~ ~", (1, [0.0, 10.0, 0.0], false)),
    ] {
        assert_eq!(goes(line), Ok(vec![to]), "{line}");
    }
    // someone incognito is neither sent about nor gone to, by any way round
    for line in ["/tp Cy 1 2 3", "/execute as Cy run tp 1 2 3", "/execute as Cy run tp Ken", "/execute at Cy run tp ~ ~ ~", "/execute at Cy positioned ~1 ~ ~ run tp Bo ~ ~ ~", "/execute positioned as Cy run tp ^ ^ ^", "/execute facing entity Cy run tp ^ ^ ^5"] {
        assert!(goes(line).unwrap_err().contains("can't teleport"), "{line}");
    }
    // nor found by what's round them, or by which way they look
    let from_cy = ["at Cy if block ~ ~-1 ~ stone", "at Cy unless block ~ ~-1 ~ stone", "positioned as Cy if entity @a[distance=..5]", "at Cy unless entity @a[distance=1..5]", "at Cy at @p run heal", "at Cy positioned ~5 ~ ~ if block ~ ~ ~ stone", "facing entity Cy if block ^ ^ ^5 stone", "rotated as Cy positioned ^ ^ ^10 if block ~ ~ ~ stone", "at Cy run heal @a[distance=..5]", "at Cy run log near=5", "at Cy run setblock ~ ~ ~ Stone", "positioned as Cy run fill ~ ~ ~ 1 2 3 Stone"];
    for line in from_cy {
        assert!(ask(1, CONSOLE, &format!("/execute {line}")).unwrap_err().contains("Where Cy is"), "{line}");
    }
    assert!(ask(1, CONSOLE, "/execute rotated as Cy run tp ^ ^ ^5").unwrap_err().contains("can't teleport"));
    // but the world's own host may
    assert!(ask(1, 1, "/execute at Cy run tp ~ ~ ~").is_ok());
    assert!(ask(1, 1, "/execute at Cy if block ~ ~-1 ~ stone").is_ok());

    // nor is what they're riding, for anyone but the host
    let pony = |id: u64, rider: Option<u32>| crate::commands::creatures::Creature { id, creation: "ponies".into(), kind: "Pony".into(), pos: Vec3::new(20.5, 1.0, 0.5), yaw: 0.0, tall: 1.0, rider };
    let ponies = [pony(7, Some(4)), pony(8, None)];
    let on = |owner: u32, n: usize, text: &str| {
        let ask = crate::commands::Asked { who: Speaker { id: 1, name: "Ken", young: false }, text, here: &here, creatures: &ponies[n..n + 1], kinds: &["pony".to_string()], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(owner), cheats: true, block: &block, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE };
        host(&mut Chat::default(), ask)
    };
    for line in ["/execute at @e[type=pony] run tp ~ ~ ~", "/execute positioned as @e[type=pony] run summon pony", "/execute at @e[type=pony] if block ~ ~-1 ~ stone"] {
        assert!(on(CONSOLE, 0, line).unwrap_err().contains("Cy"), "{line}");
        assert!(on(1, 0, line).is_ok() && on(CONSOLE, 1, line).is_ok(), "{line}");
    }

    // it lends nobody anything: whoever typed it is who's asked about
    assert_eq!(ask(1, CONSOLE, "/execute as @a run op @s").unwrap_err(), "Only whoever owns this world can do that.");
    assert!(ask(2, 1, "/execute as Ken run heal @s").unwrap_err().starts_with("Only ops"));
    assert!(ask(1, 1, "/execute as Bo run op Drew").is_ok());
    // nor another's words, or what's only theirs to ask
    for line in ["/execute as Bo run msg Drew hi", "/execute run r hi", "/execute as Bo run p hi", "/execute as Bo run home", "/execute as Bo run gamemode spectator"] {
        assert!(ask(1, 1, line).is_err(), "{line}");
    }
    assert!(matches!(ask(1, 1, "/execute as Bo run gamemode creative").unwrap()[0], Answer::Powers { who: 3, kept: Some(false), .. }));
    // and the log keeps none of the words
    let line = "/execute as Bo run msg Drew a secret";
    let ask_of = |text| crate::commands::Asked { who: Speaker { id: 1, name: "Ken", young: false }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &block, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE };
    assert_eq!(&line[..crate::commands::hear(&ask_of(line)).unwrap().keep], "/execute as Bo run ");
    // a line may only test
    assert!(matches!(&ask(1, 1, "/execute as @a at @s if block ~ ~-1 ~ stone").unwrap()[..], [Answer::Tell { who: 1, text }] if text.contains("3 times")));
    assert!(ask(1, 1, "/execute if block 1 2 3 sandstone").is_err());
    // the console is somewhere once it says so
    assert!(ask(CONSOLE, CONSOLE, "/execute if block ~ ~ ~ stone").unwrap_err().contains("nowhere"));
    assert!(ask(CONSOLE, CONSOLE, "/execute positioned 1 2 3 if block ~ ~ ~ stone").is_ok());
    assert!(ask(CONSOLE, CONSOLE, "/execute as Bo at @s run tp ~ ~3 ~").is_ok());
}

/// An op can't look for ore with a command on a server that keeps its ores
/// to itself: a buried one is the rock it's shown as, until it's dug out.
#[test]
fn a_hidden_ore_reads_as_rock_until_its_dug_out() {
    let mut w = crate::world::generate_with(crate::SEED, Some(77));
    let find = |w: &Voxels| {
        let mut all = (0..64).flat_map(|x| (0..64).flat_map(move |z| (-60..-5).map(move |y| IVec3::new(160 + x, y, 160 + z))));
        all.find(|p| crate::underground::is_ore(w.at(*p)) && !crate::underground::is_ore(w.shown(*p).unwrap()))
    };
    let p = find(&w).expect("a buried ore");
    assert!(crate::blocks::is_opaque(w.shown(p).unwrap()));
    assert_eq!((w.told(p, true), w.told(p, false)), (Some(w.at(p)), w.shown(p)), "a Potluck developer sees it");
    w.set(p + IVec3::Y, crate::blocks::AIR);
    assert_eq!(w.shown(p), Some(w.at(p)), "now anyone can see it");
}

/// Every way to type every command that isn't for everyone, from the tree
/// itself, so a new one is in here too: the host refuses each to a player
/// who isn't an op, whatever their own game let them send.
#[test]
fn the_host_refuses_every_ops_command_to_everyone_else() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{host, Player};
    let at = |id: u32, name: &str, op: bool| Player { id, name: name.into(), op, vouched: op, ..Default::default() };
    let here = [at(1, "Ken", true), at(2, "Drew", false), at(3, "Cy", false)];
    let mut said = |id: u32, name: &str, line: &str| host(&mut Chat::default(), crate::commands::Asked { who: Speaker { id, name, young: false }, text: line, here: &here, creatures: &[], kinds: &["woolly".to_string()], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    let example = |word: &str| {
        match word.trim_matches(['[', ']']) {
            "NAME" => "Cy",
            "OTHER" => "Ken",
            "ITEM" => "Stone",
            "N" => "5",
            "FILTERS" => "failed",
            "SOUND" => "chime",
            "TICKS" | "TIME" => "100",
            "X" | "Y" | "Z" | "X2" | "Y2" | "Z2" | "X3" | "Y3" | "Z3" | "YAW" | "PITCH" => "0",
            "RULE" => "pvp",
            "LEVEL" => "hard",
            "AMOUNT" => "10",
            "EFFECT" => "haste",
            "SECONDS" => "60",
            "POWER" => "2",
            "CREATURE" => "woolly",
            "ID" => "1",
            "BY" => "by=Cy",
            "BLOCK" | "OLD" => "Stone",
            "FUNCTION" => "start",
            "AXES" => "xyz",
            "COMMAND" => "heal",
            w => w.split('|').next().unwrap(),
        }
        .to_string()
    };
    let mut lines = vec![];
    for c in crate::commands::list() {
        for way in c.lines.iter().filter(|l| l.gated).flat_map(|l| l.how.split("  or  ")) {
            lines.push(way.replace(" ...", " run heal").split(' ').map(example).collect::<Vec<_>>().join(" "));
        }
    }
    assert!(lines.len() > 15, "{lines:?}");
    for way in ["positioned 0 0 0 run", "positioned as Cy run", "rotated 0 0 run", "facing 0 0 0 run", "facing entity Cy eyes run"] {
        assert!(lines.iter().any(|l| l.starts_with(&format!("/execute {way}"))), "{way} is told: {lines:?}");
    }
    for l in lines {
        let refused = said(2, "Drew", &l).expect_err(&l);
        assert!(refused.starts_with("Only "), "{l}: {refused}");
        assert!(!said(1, "Ken", &l).is_err_and(|e| e.starts_with("Only ") || e.contains("expected")), "{l} is a real line, for an op");
    }
}

/// The commands a creation's maker has. One more needs `Scope::lets` to say
/// what of it is theirs, and a word in the field guide (`commands_page`).
#[test]
fn a_creations_maker_has_these_commands_and_no_more() {
    let mut has: Vec<&str> = crate::commands::list().into_iter().filter(|c| c.maker).map(|c| c.name).collect();
    has.sort();
    assert_eq!(has, ["clear", "clone", "fill", "function", "give", "kill", "playsound", "schedule", "setblock", "summon", "tellraw", "title", "undo"]);
}

/// A creation's maker, by the market's word, may bring, take away and give
/// what's their creation's and change what's in its areas, and nothing else.
#[test]
fn a_creations_maker_has_commands_for_whats_theirs_alone() {
    use crate::arena::{Area, Rule};
    use crate::hosting::{now, Rules};
    use crate::net::{self, Event, Msg, Net};
    use base64::Engine;
    use ed25519_dalek::Signer;
    use std::io::{Read, Write};
    home();
    // a market that says ada made the Woolly, and bo made something nobody asked of
    let market = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", market.local_addr().unwrap());
    std::thread::spawn(move || {
        for c in market.incoming() {
            let mut c = c.unwrap();
            let (mut got, mut buf) = (String::new(), [0; 4096]);
            while !got.contains("codes") || !got.trim_end().ends_with('}') {
                let n = c.read(&mut buf).unwrap();
                got += &String::from_utf8_lossy(&buf[..n]);
            }
            assert!(got.starts_with("POST /api/pass/owns"), "{got}");
            let pass = got.split("\"pass\":\"").nth(1).unwrap().split('.').next().unwrap();
            let who = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(pass).unwrap();
            let body = if String::from_utf8_lossy(&who).contains("\"ada\"") { r#"{"owns":["WXXXXX","SXXXXX"]}"# } else { r#"{"owns":["ZZZZZZ"]}"# };
            write!(c, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let here = "world.example.org";
    let pass = |handle: &str| {
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let text = serde_json::json!({ "handle": handle, "name": handle, "aud": here, "exp": now() + 300 }).to_string();
        format!("{}.{}", b64.encode(&text), b64.encode(key.sign(text.as_bytes()).to_bytes()))
    };
    let rules = Rules { max_players: 8, address: here.into(), market: address, market_key: Some(base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes())), ..Default::default() };
    // a pass for nowhere, somebody else's or a younger player's is never sent on
    assert!(rules.pass_of(&pass("ada"), Some("ada")).is_some() && rules.pass_of(&pass("ada"), Some("bo")).is_none() && rules.pass_of(&pass("ada"), None).is_none());

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.world_mut().resource_mut::<Library>().list.get_mut("woolly").unwrap().code = Some("WXX-XXX".into());
    app.world_mut().resource_mut::<Library>().list.get_mut("storage").unwrap().code = Some("SXXXXX".into());
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules }).unwrap();
    type Line = (std::sync::mpsc::Sender<Vec<u8>>, std::sync::mpsc::Receiver<transport::Wire>);
    let join = |handle: &str| -> Line {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: handle.into(), protocol: net::PROTOCOL, pass: Some(pass(handle)), young: false, skin: None, ai: None, world: String::new(), ticket: None, base: crate::creations::base_print().into() })).unwrap();
        (to, rx)
    };
    fn until<T>(app: &mut App, l: &Line, what: &str, fits: impl Fn(Event) -> Option<T>) -> T {
        let t = Instant::now();
        let mut heard = vec![];
        while t.elapsed() < Duration::from_secs(20) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            for e in l.1.try_iter().filter_map(net::decode) {
                if let Event::Msg(_, Msg::Toast(t)) = &e {
                    heard.push(t.clone());
                }
                if let Some(got) = fits(e) {
                    return got;
                }
            }
        }
        panic!("never heard: {what}, but {heard:?}");
    }
    let welcome = |e| if let Event::Msg(_, Msg::Welcome { id, .. }) = e { Some(id) } else { None };
    let toast = |has: &'static str| move |e| if let Event::Msg(_, Msg::Toast(t)) = e { t.contains(has).then_some(t) } else { None };
    let makes = |e| if let Event::Msg(_, Msg::Do(crate::commands::Do::Makes(ids))) = e { Some(ids) } else { None };
    let says = |l: &Line, line: &str| l.0.send(net::frame_msg(&Msg::Command(line.into(), 0.0))).unwrap();
    let (ada, bo) = (join("ada"), join("bo"));
    let ada_id = until(&mut app, &ada, "ada's welcome", welcome);
    until(&mut app, &bo, "bo's welcome", welcome);
    let mut own = until(&mut app, &ada, "the market's word", makes);
    own.sort();
    assert_eq!(own, ["storage", "woolly"]);
    // whoever runs the world hears of it, once, and of nobody else
    let told = |app: &App| app.world().resource::<crate::ui::Toasts>().0.iter().filter(|t| t.0.contains("has commands for it")).map(|t| t.0.clone()).collect::<Vec<_>>();
    assert!(told(&app).len() == 1 && told(&app)[0].starts_with("ada made "), "{:?}", told(&app));
    says(&bo, "/summon woolly 200 60 200");
    until(&mut app, &bo, "bo made nothing here", toast("Only ops"));

    // creatures: only the Woolly's, however they're asked for
    says(&ada, "/summon woolly 200 60 200");
    until(&mut app, &ada, "a woolly", toast("Summoned a Woolly"));
    says(&ada, "/summon duck 200 60 200");
    until(&mut app, &ada, "not a duck", toast("no creature called"));
    // ones that stay for good: wild ones come and go by themselves meanwhile
    let others = |app: &App| app.world().resource::<Herd>().bodies.values().filter(|b| ["duck", "mossback", "hens"].contains(&b.creation.as_str())).map(|b| b.id).collect::<std::collections::BTreeSet<_>>();
    let before = others(&app);
    assert!(!before.is_empty() && app.world().resource::<Herd>().bodies.values().any(|b| b.creation == "woolly"));
    says(&ada, "/kill @e[type=!player]");
    until(&mut app, &ada, "only woollies went", toast("Done for all"));
    assert!(before.is_subset(&others(&app)), "nobody else's");
    says(&ada, "/kill");
    until(&mut app, &ada, "nor themselves", toast("Say which"));
    says(&ada, "/kill bo");
    until(&mut app, &ada, "no players", toast("your creation's own creatures"));

    // blocks: only inside its own areas, with nobody else's in the way
    let area = |key: &str, min: [i32; 3], max: [i32; 3]| Area { key: key.into(), min: IVec3::from_array(min), max: IVec3::from_array(max), rule: Rule::All, players: None, breaks: Default::default(), pvp: false };
    {
        let mut v = app.world_mut().resource_mut::<Voxels>();
        v.arena.put(area("woolly/pen", [200, 100, 200], [220, 110, 220])).unwrap();
        v.arena.put(area("duck/pond", [215, 100, 215], [218, 104, 218])).unwrap();
    }
    let at = |app: &App, x, y, z| app.world().resource::<Voxels>().at(IVec3::new(x, y, z));
    says(&ada, "/fill 201 101 201 203 101 203 Stone");
    until(&mut app, &ada, "a floor", toast("9 blocks"));
    assert_ne!(at(&app, 201, 101, 201), crate::blocks::AIR);
    for line in ["/setblock 199 101 201 Stone", "/fill 210 100 210 219 105 219 Stone", "/clone 201 101 201 203 101 203 230 101 201"] {
        says(&ada, line);
        until(&mut app, &ada, line, toast("inside one of your creation's areas"));
    }
    // undoing: their own, and only while it's still theirs
    says(&ada, "/undo last force");
    until(&mut app, &ada, "never by force", toast("isn't yours to put back"));
    says(&ada, "/undo last");
    until(&mut app, &ada, "what it would do", toast("/undo confirm"));
    says(&ada, "/undo confirm");
    until(&mut app, &ada, "it's back", toast("ack"));
    assert_eq!(at(&app, 201, 101, 201), crate::blocks::AIR);

    // things: nothing that isn't its own; words: only to those inside
    says(&ada, "/give ada Stone 5");
    until(&mut app, &ada, "not the game's own", toast("isn't your creation's"));
    app.world().resource::<Scripts>().shared.lock().unwrap().pockets.entry(ada_id).or_default().survival = true;
    says(&ada, "/give ada Dispenser 2");
    until(&mut app, &ada, "its own", toast("2 Dispenser"));
    says(&ada, "/give bo Dispenser");
    until(&mut app, &ada, "bo's elsewhere", toast("isn't in one of your creation's areas"));
    says(&ada, "/clear ada");
    until(&mut app, &ada, "not everything", toast("Say which"));
    says(&ada, "/title bo hello");
    until(&mut app, &ada, "bo's elsewhere", toast("isn't in one of your creation's areas"));
    // no faster than anyone may
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(10_100) {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    for line in ["/time set noon", "/op ada", "/gamemode creative bo", "/tp bo 1 80 1", "/log", "/kick bo", "/say hi", "/execute as @a run fly"] {
        says(&ada, line);
        until(&mut app, &ada, line, toast("Only"));
    }
    // functions: their creation's own, held to it whatever's in the file
    let duck_was = others(&app);
    {
        let mut lib = app.world_mut().resource_mut::<Library>();
        let go = "summon woolly 201 101 201\nkill @e[type=!player]\nsummon duck 200 60 200\ntime set noon\nexecute as @a run op @s\nfunction duck:go";
        lib.list.get_mut("woolly").unwrap().files.insert("functions/go.txt".into(), go.into());
        lib.list.get_mut("duck").unwrap().files.insert("functions/go.txt".into(), "kill @e".into());
    }
    app.world_mut().resource_mut::<crate::chat::Chat>().functions.look_again();
    says(&ada, "/function woolly:go");
    until(&mut app, &ada, "what's the Woolly's alone", toast("didn't work (woolly:go line 3: There's no creature called duck here)"));
    assert!(duck_was.is_subset(&others(&app)), "nobody else's");
    for line in ["/function duck:go", "/function go", "/schedule function duck:go 5s"] {
        says(&ada, line);
        until(&mut app, &ada, line, toast("isn't your creation's"));
    }
    says(&ada, "/function list");
    until(&mut app, &ada, "theirs alone", toast("Functions: woolly:go."));
    // the log says how they came by it
    let log = app.world().resource::<crate::cmdlog::CommandLog>().clone();
    let found = log.look(crate::cmdlog::Find { command: Some("fill".into()), ..Default::default() }.look(None).unwrap()).recv().unwrap().lines();
    assert!(!found.is_empty());

    // a creation that stops running here isn't theirs here any more
    app.world_mut().resource_mut::<Library>().running.retain(|id| id != "storage");
    assert_eq!(until(&mut app, &ada, "only the Woolly now", makes), ["woolly"]);
    says(&ada, "/give ada Dispenser");
    until(&mut app, &ada, "not theirs now", toast("isn't your creation's"));
    // where another creation has a Woolly too, a bare name isn't theirs to
    // use, and saying whose doesn't lend them the other one
    app.world_mut().resource_scope(|w, mut herd: Mut<Herd>| w.resource_mut::<Scripts>().start(&creation(&BOX.replace("\"Thing\", count = 1", "\"Woolly\", count = 0")), &mut herd)).unwrap();
    says(&ada, "/summon woolly 200 60 200");
    until(&mut app, &ada, "whose", toast("More than one creation has a woolly"));
    says(&ada, "/summon test:woolly 200 60 200");
    until(&mut app, &ada, "somebody else's", toast("no creature called test:woolly"));
    says(&ada, "/summon woolly:woolly 200 60 200");
    until(&mut app, &ada, "their own", toast("Summoned a Woolly"));
    // the owner says no: it's gone at once, with what they left for later
    says(&ada, "/schedule function woolly:go 3s");
    until(&mut app, &ada, "later", toast("woolly:go"));
    app.world_mut().resource_mut::<Net>().makers = false;
    assert!(until(&mut app, &ada, "nothing's theirs", makes).is_empty());
    says(&ada, "/summon woolly 200 60 200");
    until(&mut app, &ada, "like anyone", toast("Only ops"));
    until(&mut app, &ada, "not for them any more", toast("woolly:go didn't run: you may not run it any more"));
    let store = app.world().resource::<Scripts>().shared.lock().unwrap().store.clone();
    assert!(store.timers.is_empty() && store.timer_by.is_empty());
}

/// A Potluck developer's powers come from the market's word for this very
/// world and the player it names, reach past ops and cheats, end by
/// themselves, and leave no op behind.
#[test]
fn only_the_markets_word_makes_a_potluck_developer() {
    use crate::hosting::{now, Rules};
    use crate::net::{self, Event, Msg, Net};
    use base64::Engine;
    use ed25519_dalek::Signer;
    home();
    let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let sign = |key: &ed25519_dalek::SigningKey, body: serde_json::Value| {
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let text = body.to_string();
        format!("{}.{}", b64.encode(&text), b64.encode(key.sign(text.as_bytes()).to_bytes()))
    };
    let here = "world.example.org";
    let pass = |handle: &str, aud: &str, staff: bool| sign(&key, serde_json::json!({ "handle": handle, "name": handle, "aud": aud, "exp": now() + 300, "staff": staff }));
    let rules = Rules { max_players: 8, address: here.into(), market_key: Some(base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes())), ..Default::default() };
    assert_eq!(rules.vouches(&pass("Ada", here, true), Some("ada")), Ok(true));
    // not without the market saying so, for somebody else, in another world or nowhere
    assert_eq!(rules.vouches(&pass("ada", here, false), Some("ada")), Ok(false));
    assert_eq!(rules.vouches(&pass("ada", here, true), Some("bo")), Ok(false));
    assert_eq!(rules.vouches(&pass("ada", here, true), None), Ok(false));
    assert!(rules.vouches(&pass("ada", "evil.example.org", true), Some("ada")).is_err());
    assert!(rules.vouches(&pass("ada", "", true), Some("ada")).is_err());
    let other = ed25519_dalek::SigningKey::from_bytes(&[8; 32]);
    assert!(rules.vouches(&sign(&other, serde_json::json!({ "handle": "ada", "name": "ada", "aud": here, "exp": now() + 300, "staff": true })), Some("ada")).is_err());
    assert!(Rules { address: String::new(), ..rules.clone() }.vouches(&pass("ada", "evil.example.org", true), Some("ada")).is_err(), "a world with no address can't tell");

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules }).unwrap();
    app.world_mut().resource_mut::<Net>().cheats = false;
    type Line = (std::sync::mpsc::Sender<Vec<u8>>, std::sync::mpsc::Receiver<transport::Wire>);
    let join = |handle: &str| -> Line {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: handle.into(), protocol: net::PROTOCOL, pass: Some(pass(handle, here, false)), young: false, skin: None, ai: None, world: String::new(), ticket: None, base: crate::creations::base_print().into() })).unwrap();
        (to, rx)
    };
    fn until<T>(app: &mut App, l: &Line, what: &str, fits: impl Fn(Event) -> Option<T>) -> T {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            if let Some(got) = l.1.try_iter().filter_map(net::decode).find_map(&fits) {
                return got;
            }
        }
        panic!("never heard: {what}");
    }
    let welcome = |e| if let Event::Msg(_, Msg::Welcome { id, .. }) = e { Some(id) } else { None };
    let toast = |has: &'static str| move |e| if let Event::Msg(_, Msg::Toast(t)) = e { t.contains(has).then_some(t) } else { None };
    let staff = |on: bool| move |e| matches!(e, Event::Msg(_, Msg::Do(crate::commands::Do::Staff(s))) if s == on).then_some(());
    let says = |l: &Line, line: &str| l.0.send(net::frame_msg(&Msg::Command(line.into(), 0.0))).unwrap();
    let vouch = |l: &Line, pass: String| l.0.send(net::frame_msg(&Msg::Vouch { pass })).unwrap();

    let (ada, bo) = (join("ada"), join("bo"));
    let ada_id = until(&mut app, &ada, "ada's welcome", welcome);
    let bo_id = until(&mut app, &bo, "bo's welcome", welcome);
    says(&ada, "/staff on looking");
    until(&mut app, &ada, "no word yet", toast("Only Potluck developers"));
    // somebody else's pass is no use
    vouch(&bo, pass("ada", here, true));
    says(&bo, "/staff on looking");
    until(&mut app, &bo, "not bo's", toast("Only Potluck developers"));
    vouch(&ada, pass("ada", "evil.example.org", true));
    until(&mut app, &ada, "another world's", toast("don't work here"));
    vouch(&ada, pass("ada", here, true));
    says(&ada, "/time set noon");
    until(&mut app, &ada, "nothing until it's on", toast("Only ops"));
    says(&ada, "/staff on Somebody is flooding the Green");
    until(&mut app, &ada, "the powers", staff(true));
    // cheats are off here, and making an op is the owner's
    says(&ada, "/time set noon");
    until(&mut app, &ada, "the time", toast("6000"));
    says(&ada, "/op bo");
    until(&mut app, &ada, "bo's an op", toast("bo is an op"));
    // a mode kept by a developer makes no op of them
    says(&ada, "/gamemode survival ada");
    until(&mut app, &ada, "the mode", |e| matches!(e, Event::Msg(_, Msg::Powers { op: true, kept: Some(true) })).then_some(()));
    // the market takes its word back
    vouch(&ada, pass("ada", here, false));
    until(&mut app, &ada, "the end", staff(false));
    says(&ada, "/deop bo");
    until(&mut app, &ada, "nothing's left", toast("Only"));
    let net = app.world().resource::<Net>();
    assert!(net.remote_players().iter().all(|p| p.staff.is_none() && p.op == (p.id == bo_id)) && !net.op_of(ada_id));
    let log = app.world().resource::<crate::cmdlog::CommandLog>().clone();
    let found = log.look(crate::cmdlog::Find { command: Some("time".into()), ..Default::default() }.look(None).unwrap()).recv().unwrap().lines();
    assert!(found.iter().any(|(who, _)| who.contains("ada")), "{found:?}");
}

/// A developer's powers are the owner's and more, younger players' places
/// too, but not private messages: those are for a younger player's friends.
#[test]
fn a_potluck_developer_may_do_everything_but_write_to_younger_players() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{host, Answer, Asked, Player};
    let at = |id: u32, name: &str| Player { id, name: name.into(), ..Default::default() };
    let here = [Player { staff: true, trips: (false, true), ..at(1, "Ada") }, Player { op: true, ..at(2, "Bo") }, Player { young: true, ..at(3, "Cy") }, Player { op: true, ..at(4, "Ken") }];
    let ask = |text: &str| host(&mut Chat::default(), Asked { who: Speaker { id: 1, name: "Ada", young: false }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(4), cheats: false, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    for line in ["/kick Bo", "/ban Bo", "/deop Bo", "/op Cy", "/give @a Stone", "/tp Bo Ken", "/tp Ken", "/time set noon", "/log", "/staff off", "/heal Cy", "/tp Cy", "/tp Cy Bo", "/tp Bo Cy", "/execute at Cy run tp ~ ~ ~"] {
        assert!(ask(line).is_ok(), "{line}: {:?}", ask(line));
    }
    assert!(ask("/kick Ken").unwrap_err().contains("Ken's world"));
    assert_eq!(ask("/msg Cy hello").unwrap_err(), "Only Cy's friends can write to them.");
    assert!(ask("/staff on").is_err(), "it takes a reason");
    assert!(matches!(ask("/gamemode survival").unwrap().as_slice(), [Answer::Own { .. }]));
}

/// `/kick`, `/ban` and `/pardon` over real connections: whoever's sent off
/// is out whatever their game does, a ban holds and a pardon lifts it. An
/// op a world made can do it with cheats off, but not to another op.
#[test]
fn ops_send_players_off_and_keep_them_out() {
    use crate::net::{self, Event, Msg, Net};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: crate::hosting::Rules { ops: vec!["bo".into()], ..Default::default() } }).unwrap();
    type Line = (std::sync::mpsc::Sender<Vec<u8>>, std::sync::mpsc::Receiver<transport::Wire>);
    let join = |name: &str| -> Line {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: name.into(), protocol: net::PROTOCOL, pass: None, young: false, skin: None, ai: None, world: String::new(), ticket: None, base: crate::creations::base_print().into() })).unwrap();
        (to, rx)
    };
    // runs the host until this player hears something that fits
    fn until<T>(app: &mut App, l: &Line, what: &str, fits: impl Fn(Event) -> Option<T>) -> T {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            if let Some(got) = l.1.try_iter().filter_map(net::decode).find_map(&fits) {
                return got;
            }
        }
        panic!("never heard: {what}");
    }
    let welcome = |e| if let Event::Msg(_, Msg::Welcome { id, .. }) = e { Some(id) } else { None };
    let refused = |e| if let Event::Msg(_, Msg::Refused(why)) = e { Some(why) } else { None };
    let toast = |has: &'static str| move |e| if let Event::Msg(_, Msg::Toast(t)) = e { t.contains(has).then_some(t) } else { None };
    let ken = |app: &mut App, line: &str| app.world_mut().resource_mut::<crate::chat::Chat>().commands.push(line.into());
    let here = |app: &App| app.world().resource::<Net>().remote_players().iter().map(|p| p.name.clone()).collect::<Vec<_>>();

    let drew = join("Drew");
    let drew_id = until(&mut app, &drew, "Drew's welcome", welcome);
    let cy = join("Cy");
    until(&mut app, &cy, "Cy's welcome", welcome);
    let ada = join("Ada");
    let ada_id = until(&mut app, &ada, "Ada's welcome", welcome);
    {
        let mut n = app.world_mut().resource_mut::<Net>();
        n.cheats = false;
        n.set_powers(drew_id, true, None);
        n.set_powers(ada_id, true, None);
    }
    let says = |l: &Line, line: &str| l.0.send(net::frame_msg(&Msg::Command(line.into(), 0.0))).unwrap();
    // words and sounds reach who they're for
    says(&drew, "/tellraw Cy Mind the step");
    until(&mut app, &cy, "the words", |e| if let Event::Msg(_, Msg::Do(crate::commands::Do::Told { by, words })) = e { Some((by, words)) } else { None });
    says(&drew, "/say Hello all");
    until(&mut app, &cy, "the line", |e| if let Event::Msg(_, Msg::Chat(l)) = e { l.iter().any(|l| l.name == "Drew" && l.text == "Hello all").then_some(()) } else { None });
    says(&drew, "/playsound chime Cy");
    until(&mut app, &cy, "the chime", |e| if let Event::Msg(_, Msg::Sound(p)) = e { (p.name == "chime").then_some(()) } else { None });
    // an op without cheats may send a player off, not change the game
    says(&drew, "/time set noon");
    until(&mut app, &drew, "no cheats", toast("Cheats are off"));
    says(&drew, "/kick Ada");
    until(&mut app, &drew, "not an op", toast("Ada is an op"));
    says(&drew, "/kick Ken");
    until(&mut app, &drew, "not the host", toast("Ken's world"));
    // nor one who isn't here, by the handle the server's settings name
    says(&drew, "/ban handle @Bo");
    until(&mut app, &drew, "an op who's away", toast("@bo is an op"));
    assert!(app.world().resource::<Net>().door.refuses(Some("bo"), "Bo").is_none());
    ken(&mut app, "/ban handle @Bo");
    app.update();
    app.update();
    assert!(app.world().resource::<Net>().door.refuses(Some("bo"), "Bo").is_some(), "it's Ken's world");
    says(&cy, "/kick Drew");
    until(&mut app, &cy, "only ops", toast("Only ops"));
    says(&drew, "/kick Cy Enough now");
    assert_eq!(until(&mut app, &cy, "the kick", refused), "You were sent out of this world: Enough now");
    // Cy's game did nothing about it, and is out all the same
    until(&mut app, &cy, "the end of the line", |e| matches!(e, Event::Gone(_)).then_some(()));
    assert_eq!(here(&app), ["Drew", "Ada"]);
    // but may come back, until banned
    let cy = join("Cy");
    until(&mut app, &cy, "Cy's welcome again", welcome);
    ken(&mut app, "/ban Cy");
    assert_eq!(until(&mut app, &cy, "the ban", refused), "You're banned from this world.");
    let cy = join("Cy");
    assert_eq!(until(&mut app, &cy, "still banned", refused), "You're banned from this world.");
    ken(&mut app, "/pardon Cy");
    app.update();
    app.update();
    let cy = join("Cy");
    until(&mut app, &cy, "a pardon", welcome);
    // and it's Ken's world: ops go too
    ken(&mut app, "/kick @a[name=Ada]");
    until(&mut app, &ada, "Ada's kick", refused);
    until(&mut app, &ada, "the end of Ada's line", |e| matches!(e, Event::Gone(_)).then_some(()));
    assert_eq!(here(&app), ["Drew", "Cy"]);
}

/// The Command log page: what's been run, one command's details, and undoing
/// it, all by its buttons, with the host saying what there is.
#[test]
fn the_command_log_page_shows_and_undoes() {
    use crate::logpage::Ask;
    use crate::ui::{Act, Acts, Focus, Kind, Screen};
    use bevy::ecs::system::RunSystemOnce;
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken Stone".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default()).init_resource::<Acts>().init_resource::<crate::waypoints::Travel>();
    app.world_mut().resource_mut::<crate::ui::WorldInfo>().in_world = true;
    let press = |app: &mut App, ask: Ask| {
        app.world_mut().resource_mut::<Acts>().0.push(Act::Log(ask));
        let t = Instant::now();
        // it's read on a thread, then shown on the next frame
        loop {
            for _ in 0..3 {
                app.world_mut().run_system_once(crate::chat::acts).unwrap();
                app.world_mut().run_system_once(crate::chat::run).unwrap();
            }
            app.world_mut().run_system_once(crate::chat::acts).unwrap();
            let f = app.world().resource::<Focus>();
            if !f.log.waiting && app.world().resource::<crate::chat::Chat>().looking.is_empty() || t.elapsed() > Duration::from_secs(20) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        crate::logpage::items(app.world().resource::<Focus>())
    };
    let labels = |items: &[crate::ui::Item]| items.iter().map(|i| i.label.clone()).collect::<Vec<_>>();
    let fire = |app: &App| app.world().resource::<crate::script::Scripts>().shared.lock().unwrap().rules.fire_spreads;
    let was = fire(&app);
    type_command(&mut app, &format!("/gamerule fire_spreads {}", !was));
    type_command(&mut app, "/time query");
    type_command(&mut app, "/give Nobody Bread");
    assert_ne!(fire(&app), was);

    let (title, items) = press(&mut app, Ask::Look);
    assert_eq!((title.as_str(), &app.world().resource::<Focus>().screen), ("Command log", &Screen::CommandLog));
    let l = labels(&items);
    // the newest first: looking is in the log too
    assert_eq!(l[0], "Ken Stone: /log menu");
    assert!(l[1].starts_with("Ken Stone: /give Nobody") && matches!(&items[1].kind, Kind::Go(_, s) if s.starts_with("didn't work")), "{l:?}");
    assert!(l[3].starts_with("Ken Stone: /gamerule"), "{l:?}");
    // only some of them, by a name with a space in it
    app.world_mut().resource_mut::<Focus>().fields.insert("log_by".into(), "Ken Stone".into());
    app.world_mut().resource_mut::<Focus>().fields.insert("log_command".into(), "gamerule".into());
    let (_, items) = press(&mut app, Ask::Look);
    let l = labels(&items);
    assert!(l[0].starts_with("Ken Stone: /gamerule") && !l[1].starts_with("Ken Stone"), "{l:?}");
    let row = app.world().resource::<Focus>().log.page.rows[0].clone();
    assert!(row.undo && row.id == 1, "{row:?}");
    assert_eq!(labels(&press(&mut app, Ask::Older).1)[0], "Nothing like that.");
    press(&mut app, Ask::Look);

    // one of them, and what undoing it would do
    let (title, items) = press(&mut app, Ask::Show(1));
    assert_eq!(title, "Command 1");
    assert!(labels(&items).contains(&"Undo".to_string()), "{items:?}", items = labels(&items));
    let (title, items) = press(&mut app, Ask::Undo(1, false));
    let l = labels(&items);
    assert_eq!((title.as_str(), l[0].contains("sets fire_spreads to") && !l[0].contains("/undo")), ("Undo command 1?", true), "{l:?}");
    assert_ne!(fire(&app), was, "nothing's done until they say so");
    // another undo asked for since isn't the one the page's button does
    type_command(&mut app, "/time set noon");
    let last = type_command(&mut app, "/undo last");
    assert!(last[0].contains("/undo confirm"), "{last:?}");
    press(&mut app, Ask::Confirm);
    assert_ne!(fire(&app), was, "that was about the time");
    press(&mut app, Ask::Undo(1, false));
    // a list without it, once it's open, doesn't lose it
    app.world_mut().resource_mut::<Focus>().log.page.rows.clear();
    app.world_mut().resource_mut::<Focus>().go(Screen::LogEntry(1));
    assert_eq!(crate::logpage::items(app.world().resource::<Focus>()).0, "Command 1");
    press(&mut app, Ask::Confirm);
    assert_eq!(fire(&app), was);
    assert_eq!(app.world().resource::<Focus>().screen, Screen::CommandLog);
    press(&mut app, Ask::Look);
    let row = app.world().resource::<Focus>().log.page.rows[0].clone();
    assert!(!row.undo && row.how.starts_with("undone by #"), "{row:?}");
    // typed in chat, it opens the page
    app.world_mut().resource_mut::<Focus>().go(Screen::Playing);
    type_command(&mut app, "/log menu failed");
    let t = Instant::now();
    while app.world().resource::<Focus>().screen != Screen::CommandLog && t.elapsed() < Duration::from_secs(20) {
        app.world_mut().run_system_once(crate::chat::run).unwrap();
        app.world_mut().run_system_once(crate::chat::acts).unwrap();
    }
    assert!(app.world().resource::<Focus>().log.page.rows.iter().all(|r| r.how.starts_with("didn't work")));
}

/// `/undo` for what ops set about who's here and who may come in: modes,
/// flying and being an op for as long as they stay, bans and the list for
/// good, and nothing an op couldn't do by the commands themselves.
#[test]
fn undo_takes_back_modes_flying_ops_and_bans() {
    use crate::net::{self, Event, Msg, Net};
    home();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(crate::settings::Settings { name: "Ken".into(), survival: true, ..Default::default() }).insert_resource(crate::player::Me::default());
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules: crate::hosting::Rules { ops: vec!["bo".into()], ..Default::default() } }).unwrap();
    type Line = (std::sync::mpsc::Sender<Vec<u8>>, std::sync::mpsc::Receiver<transport::Wire>);
    fn until<T>(app: &mut App, l: &Line, what: &str, fits: impl Fn(Event) -> Option<T>) -> T {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) {
            app.update();
            std::thread::sleep(Duration::from_millis(5));
            if let Some(got) = l.1.try_iter().filter_map(net::decode).find_map(&fits) {
                return got;
            }
        }
        panic!("never heard: {what}");
    }
    let join = |app: &mut App, name: &str| -> (Line, u32) {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: name.into(), protocol: net::PROTOCOL, pass: None, young: false, skin: None, ai: None, world: String::new(), ticket: None, base: crate::creations::base_print().into() })).unwrap();
        let l = (to, rx);
        let id = until(app, &l, "a welcome", |e| if let Event::Msg(_, Msg::Welcome { id, .. }) = e { Some(id) } else { None });
        (l, id)
    };
    let refused = |e| if let Event::Msg(_, Msg::Refused(why)) = e { Some(why) } else { None };
    let toast = |has: &'static str| move |e| if let Event::Msg(_, Msg::Toast(t)) = e { t.contains(has).then_some(t) } else { None };
    let says = |l: &Line, line: &str| l.0.send(net::frame_msg(&Msg::Command(line.into(), 0.0))).unwrap();
    let said = |app: &App, id: u32| app.world().resource::<Net>().said_of(id).map(|(_, op, kept, fly)| (op, kept, fly));
    let undo = |app: &mut App, what: &str| {
        let shown = type_command(app, &format!("/undo {what}"));
        (shown[0].clone(), type_command(app, "/undo confirm")[0].clone())
    };
    let (drew, drew_id) = join(&mut app, "Drew");
    let (cy, cy_id) = join(&mut app, "Cy");
    let was = said(&app, cy_id).unwrap();
    assert_eq!(was, (false, Some(true), None));

    // a mode and flying go back to what they were
    type_command(&mut app, "/gamemode creative Cy");
    type_command(&mut app, "/fly Cy off");
    assert_eq!(said(&app, cy_id), Some((false, Some(false), Some(false))));
    let (shown, done) = undo(&mut app, "by=Ken since=1h");
    assert_eq!(shown, "Undoing 2 commands sets Cy's flying to go by their mode, and sets Cy's mode to survival. /undo confirm does it.");
    assert!(done.starts_with("Set Cy's "), "{done}");
    assert_eq!(said(&app, cy_id), Some(was));

    // an op can't undo what makes someone an op, and the owner can
    type_command(&mut app, "/op Drew");
    type_command(&mut app, "/op Cy");
    type_command(&mut app, "/deop Cy");
    says(&drew, "/undo last");
    until(&mut app, &drew, "not Drew's", toast("Only whoever owns this world says who's an op."));
    says(&drew, "/undo confirm");
    until(&mut app, &drew, "nothing put back", toast("There was nothing to put back."));
    assert_eq!(said(&app, cy_id).unwrap().0, false);
    let (shown, _) = undo(&mut app, "last");
    assert!(shown.contains("sets Cy as an op."), "{shown}");
    assert!(said(&app, cy_id).unwrap().0);

    // that's for one visit: whoever comes by that name next gets none of it
    type_command(&mut app, "/deop Cy");
    type_command(&mut app, "/kick Cy");
    until(&mut app, &cy, "the end of the line", |e| matches!(e, Event::Gone(_)).then_some(()));
    let (cy, cy_id) = join(&mut app, "Cy");
    let (shown, _) = undo(&mut app, "last force");
    assert!(shown.contains("puts nothing back. Cy has left or joined again since, and being an op went with them."), "{shown}");
    assert!(!said(&app, cy_id).unwrap().0);

    // a ban by one op is another's to take back
    says(&drew, "/ban Cy Broke the bridge");
    until(&mut app, &cy, "the ban", refused);
    until(&mut app, &cy, "the end of the line", |e| matches!(e, Event::Gone(_)).then_some(()));
    let (shown, done) = undo(&mut app, "last");
    assert!(shown.ends_with(" lets Cy back in. /undo confirm does it."), "{shown}");
    assert!(done.starts_with("Let Cy back in."), "{done}");
    // undoing that bans them again, for the same reason, and sends them off
    let (cy, _) = join(&mut app, "Cy");
    let id = done.rsplit("/undo ").next().unwrap().split(' ').next().unwrap().to_string();
    let (shown, done) = undo(&mut app, &id);
    assert!(shown.contains("bans Cy.") && done.starts_with("Banned Cy."), "{shown} {done}");
    assert_eq!(until(&mut app, &cy, "the ban again", refused), "You're banned from this world: Broke the bridge");
    until(&mut app, &cy, "the end of the line", |e| matches!(e, Event::Gone(_)).then_some(()));
    // a pardon says how to take it back
    let lines = type_command(&mut app, "/pardon Cy");
    assert!(lines[1].starts_with("/undo "), "{lines:?}");

    // the list too, and a ban that took someone off it puts them back on
    type_command(&mut app, "/allow @Ada");
    type_command(&mut app, "/ban handle @Ada");
    let stands = |app: &App| { let s = app.world().resource::<Net>().door.stands("@ada"); (s.ban.is_some(), s.listed) };
    assert_eq!(stands(&app), (true, false));
    let (shown, _) = undo(&mut app, "last");
    assert!(shown.contains("lets @ada back in, puts @ada on the list."), "{shown}");
    assert_eq!(stands(&app), (false, true));
    let (shown, done) = undo(&mut app, "last");
    assert_eq!(stands(&app), (false, false), "{shown} {done}");

    // an op can't ban another by undoing a pardon
    type_command(&mut app, "/ban handle @Bo");
    type_command(&mut app, "/pardon Bo");
    says(&drew, "/undo last");
    until(&mut app, &drew, "not another op", toast("is an op: only whoever owns this world can ban them."));
    assert!(said(&app, drew_id).unwrap().0);
}

/// Words an op puts in front of someone are chat: starred like it, not a
/// younger player's to write, and unseen where a parent turned chat off.
#[test]
fn what_ops_write_on_others_screens_follows_chats_rules() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{host, own, Answer, Asked, Do, Here, Player};
    let at = |id: u32, name: &str, op: bool| Player { id, name: name.into(), op, ..Default::default() };
    let here = [at(1, "Ken", true), at(2, "Drew", false)];
    let mut chat = Chat::default();
    chat.use_words("blast");
    // only the world's host puts words in front of a younger player
    let with_young = [at(1, "Ken", true), Player { young: true, ..at(2, "Drew", false) }];
    for line in ["/title Drew Hello", "/tellraw Drew Hello", "/kick Drew Hello", "/ban Drew Hello", "/title @a[name=Drew] Hello"] {
        for (owner, may) in [(Some(1), true), (Some(9), false), (None, false)] {
            let got = host(&mut chat, Asked { who: Speaker { id: 1, name: "Ken", young: false }, text: line, here: &with_young, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner, cheats: false, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
            assert_eq!(got.is_ok(), may, "{line} {owner:?}");
            assert!(may || got.unwrap_err().contains("can't write to Drew"), "{line}");
        }
    }
    assert!(host(&mut chat, Asked { who: Speaker { id: 1, name: "Ken", young: false }, text: "/kick Drew", here: &with_young, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: None, cheats: false, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE }).is_ok(), "sending them off needs no words");
    let mut ask = |young: bool, text: &str| host(&mut chat, Asked { who: Speaker { id: 1, name: "Ken", young }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: false, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE });
    for line in ["/title Drew Blast off", "/tellraw Drew Blast off", "/say Blast off", "/kick Drew Blast off", "/ban Drew Blast off"] {
        let words = match ask(false, line).unwrap().swap_remove(0) {
            Answer::Own { who: 2, what: Do::Title(w) | Do::Told { words: w, .. } } | Answer::Say { words: w, .. } | Answer::Kick { why: w, .. } | Answer::Ban { why: w, .. } => w,
            a => panic!("{line}: {a:?}"),
        };
        assert_eq!(words, "***** off", "{line}");
        assert!(ask(true, line).unwrap_err().contains("in chat only"), "{line}");
    }
    assert!(matches!(ask(true, "/kick Drew").unwrap().as_slice(), [Answer::Kick { .. }]));
    assert!(ask(false, "/playsound chimes Drew").unwrap_err().contains("one of the game's sounds"));
    assert!(ask(false, "/allow remove @Ada").is_ok() && ask(false, "/allow two words").unwrap_err().contains("handle"));

    let (mut chat, mut settings, mut me) = (Chat::default(), crate::settings::Settings::default(), crate::player::Me::default());
    for muted in [true, false] {
        chat.muted = muted;
        for what in [Do::Title("Go".into()), Do::Told { by: "Ken".into(), words: "Go".into() }] {
            own(what, Here { chat: &mut chat, settings: &mut settings, me: &mut me, fly: false, now: 0.0 });
        }
        assert_eq!((me.stage.card.is_some(), chat.lines.len()), (!muted, usize::from(!muted)));
    }
}

#[test]
fn morning_mist_gathers_in_woods_and_burns_off() {
    use crate::render::mist_in;
    assert!(mist_in(0.38, 1.0) > 0.3, "deep woods are misty in the morning");
    assert_eq!(mist_in(0.38, 0.0), 0.0, "open ground has none");
    assert_eq!(mist_in(0.6, 1.0), 0.0);
    assert_eq!(mist_in(0.0, 1.0), 0.0);
    assert!(mist_in(0.3, 1.0) > mist_in(0.5, 1.0));
}

/// Prints each ore's share of the stone, by seed and for the first few
/// blocks under the ground: `cargo test -p potluck --lib ore_shares -- --ignored --nocapture`.
#[test]
#[ignore]
fn ore_shares() {
    use crate::blocks::*;
    use crate::underground::carve;
    let ores = [COAL_ORE, COPPER_ORE, IRON_ORE, GOLD_ORE, CRYSTAL_ORE, MOONSILVER_ORE];
    for seed in [1u32, 26, 77, 1234] {
        for (label, lo, hi) in [("shallow -10..40", -10, 40), ("all -127..60", -127, 60)] {
            let mut n = [0u32; 6];
            let mut stone = 0u32;
            for z in 0..192 {
                for x in 0..192 {
                    for y in lo..=hi {
                        let b = carve(seed, x, y, z, 64, STONE);
                        if b == STONE { stone += 1; }
                        if let Some(i) = ores.iter().position(|o| *o == b) { n[i] += 1; stone += 1; }
                    }
                }
            }
            println!("seed {seed} {label}: stone {stone} coal {} copper {} iron {} gold {} crystal {} moonsilver {}", n[0], n[1], n[2], n[3], n[4], n[5]);
        }
    }
}

/// Private messages and younger players: only between friends, by what the
/// younger one's own game says, and nobody's rank gets round it.
#[test]
fn younger_players_write_privately_only_with_friends() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{host, Answer, Asked, Player};
    let at = |id: u32, name: &str| Player { id, name: name.into(), ..Default::default() };
    // Cy is friends with Ada; Fen, younger too, says Cy is a friend but Cy's game doesn't
    let here = [
        Player { op: true, ..at(1, "Ken") },
        at(2, "Ada"),
        Player { young: true, friends: vec![2, 6], ..at(3, "Cy") },
        Player { young: true, friends: vec![3], ..at(4, "Fen") },
        Player { staff: true, ..at(5, "Bo") },
        Player { quiet: true, ..at(6, "Kes") },
    ];
    let mut chat = Chat::default();
    chat.use_words("blast");
    let mut ask = |id: u32, text: &str| {
        let p = here.iter().find(|p| p.id == id).unwrap();
        host(&mut chat, Asked { who: Speaker { id, name: &p.name, young: p.young }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: id as f64 * 100.0, inside: None, made: &crate::commands::made::NONE })
    };
    for (from, to, text, shown) in [(2, "Cy", "blast it", "***** it"), (3, "Ada", "come and see", "come and see")] {
        let got = ask(from, &format!("/msg {to} {text}")).unwrap();
        let [Answer::Private(l)] = got.as_slice() else { panic!("{from} {to}: {got:?}") };
        assert_eq!((l.text.as_str(), l.young), (shown, from == 3));
    }
    // a friend's is starred, theirs goes nowhere, by the world's list or the game's own
    for bad in ["/msg Ada blast it", "/r blast it", "/msg Ada oh shit"] {
        assert_eq!(ask(3, bad).unwrap_err(), crate::chat::NOT_SENT, "{bad}");
    }
    assert!(ask(3, "/r hello").is_ok(), "and answers");
    // the host, a developer and another younger player are no friends of Cy's
    for from in [1, 4, 5] {
        assert_eq!(ask(from, "/msg Cy hi").unwrap_err(), "Only Cy's friends can write to them.", "{from}");
    }
    for to in ["Ken", "Bo", "Fen"] {
        assert!(ask(3, &format!("/msg {to} hi")).unwrap_err().contains("only to your friends"), "{to}");
    }
    // someone incognito gets none, a friend of Cy's or not
    for from in [2, 3] {
        assert_eq!(ask(from, "/msg Kes hi").unwrap_err(), "Kes can't get private messages.");
    }
    assert!(ask(4, "/msg Cy hi").is_err());
    // no answering someone who was a friend and isn't any more, either way
    let mut here = here;
    here[2].friends.clear();
    let mut ask = |id: u32, text: &str| {
        let p = here.iter().find(|p| p.id == id).unwrap();
        host(&mut chat, Asked { who: Speaker { id, name: &p.name, young: p.young }, text, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: 1000.0, inside: None, made: &crate::commands::made::NONE })
    };
    assert!(ask(3, "/r hi").unwrap_err().contains("only to your friends"));
    assert_eq!(ask(2, "/r hi").unwrap_err(), "Only Cy's friends can write to them.");
}

/// Every command there is, typed by a younger player with every power: their
/// words reach nobody else, but a friend's private line. A new command has
/// to say here how it's typed.
#[test]
fn a_younger_players_words_go_only_to_friends_whatever_the_command() {
    use crate::chat::{Chat, Speaker};
    use crate::commands::{host, Answer, Asked, Player};
    let at = |id: u32, name: &str| Player { id, name: name.into(), ..Default::default() };
    let here = [Player { young: true, op: true, staff: true, friends: vec![2], trips: (false, true), ..at(1, "Cy") }, at(2, "Ada"), at(3, "Bo")];
    // "zebra" wherever a command takes words of the player's own
    let lines = [
        "/msg Ada zebra", "/msg Bo zebra", "/r zebra", "/p zebra", "/kick Bo zebra", "/ban Bo zebra", "/say zebra", "/tellraw Bo zebra", "/tellraw @a zebra", "/title Bo zebra", "/title @a zebra",
        "/execute as Bo run say zebra", "/execute as Bo run tellraw Ada zebra", "/world zebra", "/send Bo zebra", "/staff on zebra", "/op zebra", "/give Bo zebra",
        "/scoreboard objectives add zebra", "/scoreboard players set #zebra kills 1", "/tag Bo add zebra", "/team add zebra",
        "/function zebra", "/trigger zebra", "/schedule function zebra 5s", "/data merge storage quest {\"zebra\":\"zebra\"}", "/data modify entity Bo data.zebra set value zebra",
    ];
    // and those that take none
    let wordless = [
        "tp", "gamemode", "fly", "find", "home", "lobby", "worlds", "help", "deop", "kit", "clear", "xp", "effect", "spawnpoint", "summon", "kill", "heal", "feed", "pardon", "allow", "playsound", "setblock", "fill", "clone", "gamerule", "difficulty", "undo", "log", "time", "weather", "season", "ai",
    ];
    let named: Vec<&str> = lines.iter().map(|l| l[1..].split(' ').next().unwrap()).chain(wordless).collect();
    for c in crate::commands::list() {
        assert!(named.contains(&c.name), "/{}: add how a player types it, with zebra for any words of their own", c.name);
    }
    for line in lines {
        let mut chat = Chat::default();
        chat.replies.insert(1, 3);
        let ask = Asked { who: Speaker { id: 1, name: "Cy", young: true }, text: line, here: &here, creatures: &[], kinds: &[], marks: &crate::commands::marks::NONE, note: &|_| None, owner: Some(1), cheats: true, block: &|_| None, chat: true, now: 0.0, inside: None, made: &crate::commands::made::NONE };
        for a in host(&mut chat, ask).unwrap_or_default() {
            let theirs = match &a {
                Answer::Private(l) => l.to.as_ref().is_some_and(|t| t.id == 2),
                Answer::Tell { who, .. } | Answer::Own { who, .. } => *who == 1,
                // where someone's sent isn't read by them
                Answer::Portal { .. } => true,
                // a name for a score, a tag or a team is told to nobody: an op
                // reads it by asking for the list, and the filter's been over it
                // and so is a single word in stored data
                Answer::Marks { .. } | Answer::Data { .. } => true,
                // the name of a file that's there already
                Answer::Function { .. } | Answer::Schedule { .. } => true,
                _ => false,
            };
            assert!(theirs || !format!("{a:?}").contains("zebra"), "{line}: {a:?}");
        }
    }
}

/// Over a real connection: the younger player's own game finds its friend by
/// a print of their handle and tells the host, a stranger with the same rank
/// isn't one, and unfriending or a parent's chat turned off ends it.
#[test]
fn a_younger_players_game_says_which_players_here_are_friends() {
    use crate::hosting::{now, Rules};
    use crate::net::{self, Msg, Net};
    use crate::settings::Settings;
    use base64::Engine;
    use ed25519_dalek::Signer;
    home();
    let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let here = "world.example.org";
    let pass = |handle: &str| {
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let text = serde_json::json!({ "handle": handle, "name": handle, "aud": here, "exp": now() + 300 }).to_string();
        format!("{}.{}", b64.encode(&text), b64.encode(key.sign(text.as_bytes()).to_bytes()))
    };
    let rules = Rules { max_players: 8, address: here.into(), market_key: Some(base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes())), ..Default::default() };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::sim(&mut app, crate::SEED);
    app.insert_resource(Settings { name: "Ken".into(), ..Default::default() }).insert_resource(crate::player::Me::default());
    app.update();
    let port = free_port();
    app.world_mut().resource_mut::<Net>().host_with(net::HostOptions { name: "Ken's world".into(), port, tls: None, beacon: false, rules }).unwrap();
    let mut cy = App::new();
    cy.add_plugins(MinimalPlugins);
    crate::sim(&mut cy, crate::SEED);
    cy.init_resource::<crate::player::Me>().init_resource::<crate::mesh::ChunkEntities>().init_resource::<crate::waypoints::Travel>().insert_resource(crate::KnobEdits::default()).add_systems(Update, net::client_net);
    cy.insert_resource(Settings { name: "Cy".into(), young: true, age_asked: true, has_friends: true, ..Default::default() });
    let friend = |handle: &str| crate::party::Friend { handle: handle.into(), ..Default::default() };
    {
        let mut f = cy.world_mut().resource_mut::<crate::ui::Focus>();
        f.live.seen = 1;
        f.live.friends = vec![friend("ada"), friend("zoe")];
    }
    cy.update();
    cy.world_mut().resource_mut::<Net>().join(&format!("127.0.0.1:{port}"), "Cy", Some(pass("cy")), true).unwrap();
    let mut lines = vec![];
    for handle in ["Ada", "Bo"] {
        let (tx, rx) = channel();
        let to = transport::connect(&format!("127.0.0.1:{port}"), port, tx).unwrap();
        to.send(net::frame_msg(&Msg::Hello { name: handle.into(), protocol: net::PROTOCOL, pass: Some(pass(handle)), young: false, skin: None, ai: None, world: String::new(), ticket: None, base: crate::creations::base_print().into() })).unwrap();
        lines.push((to, rx));
    }
    let friends_of_cy = |app: &App| -> Option<Vec<String>> {
        let net = app.world().resource::<Net>();
        let kid = net.remote_players().into_iter().find(|p| p.young)?;
        Some(kid.friends.iter().filter_map(|id| net.handle_of(*id)).collect())
    };
    let mut until = |app: &mut App, cy: &mut App, what: &str, fits: &dyn Fn(&App, &App) -> bool| {
        let t = Instant::now();
        while !fits(app, cy) {
            assert!(t.elapsed() < Duration::from_secs(20), "never: {what}");
            app.update();
            cy.update();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    until(&mut app, &mut cy, "Ada is Cy's friend", &|a, _| friends_of_cy(a).is_some_and(|f| f.len() == 1 && f[0].eq_ignore_ascii_case("ada")));
    // Ada's message arrives, and Bo's doesn't
    for (to, _) in &lines {
        to.send(net::frame_msg(&Msg::Command("/msg Cy oh shit".into(), 0.0))).unwrap();
    }
    until(&mut app, &mut cy, "Ada's words", &|_, c| c.world().resource::<crate::chat::Chat>().seen().count() > 0);
    for _ in 0..30 {
        app.update();
        cy.update();
    }
    let seen: Vec<crate::chat::Line> = cy.world().resource::<crate::chat::Chat>().seen().map(|(l, _)| l.clone()).collect();
    assert_eq!(seen.iter().map(|l| (l.name.as_str(), l.text.as_str())).collect::<Vec<_>>(), [("Ada", "oh ****")]);
    // what was typed never reaches a younger player's game, only the grown-up's own copy has it
    assert_eq!(seen[0].plain, None);
    let ada: Vec<crate::chat::Line> = lines[0].1.try_iter().filter_map(|w| match net::decode(w) { Some(net::Event::Msg(_, Msg::Chat(l))) => Some(l), _ => None }).flatten().collect();
    assert!(ada.iter().any(|l| l.plain.as_ref().is_some_and(|p| p.text == "oh shit")), "{ada:?}");
    // a parent turns chat off: nobody's a friend here any more
    cy.world_mut().resource_mut::<Settings>().chat = false;
    until(&mut app, &mut cy, "no chat", &|a, _| friends_of_cy(a) == Some(vec![]));
    cy.world_mut().resource_mut::<Settings>().chat = true;
    until(&mut app, &mut cy, "chat again", &|a, _| friends_of_cy(a).is_some_and(|f| f.len() == 1));
    cy.world_mut().resource_mut::<crate::ui::Focus>().live.friends.clear();
    until(&mut app, &mut cy, "unfriended", &|a, _| friends_of_cy(a) == Some(vec![]));
}
