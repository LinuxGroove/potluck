//! A game's own HUD, laid out for real with no window (`ui::fits::app`).

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};

use super::draw::{self, OwnRoot, Root};
use super::*;
use crate::creations::{Creation, Manifest, Origin};
use crate::game::{Action, Actions};
use crate::halves::Halves;
use crate::script::{PlayerInfo, UiChange};
use crate::ui::fits;

const TOML: &str = r##"
name = "Dungeon"
by = "Ada"
kind = "game"
main = "main.luau"
client = "client.luau"

[hud]
accent = "#ffb454"
hunger = "off"
health = { style = "orb", at = "bottom left", size = 110 }
minimap = { style = "parchment" }

[pictures.key]
colors = { y = "#ffd040" }
rows = ["yy.", ".yy"]
"##;

const CLIENT: &str = r##"
local hud = require("@potluck/hud@0.1")
hud.add("purse", hud.row {
	at = "top left", pad = 8,
	hud.picture { name = "key", size = 20 },
	hud.text { text = hud.bind("gold", "{} of {max} gold"), size = 22 },
})
hud.add("xp", hud.text { at = "bottom right", text = hud.bind("level"), show = hud.bind("survival") })
local bought = 0
hud.screen("shop", function()
	return hud.column {
		pad = 20, gap = 10, back = "#101018",
		hud.text { text = "Bought " .. bought, size = 24 },
		hud.row {
			hud.button { text = "Wool", press = function() bought += 1; hud.set("bought", bought) end },
			hud.button { text = "Bow", press = function() bought += 10 end },
		},
		hud.button { text = "Leave", press = hud.close },
	}
end)
print(pcall(hud.add, "bad", hud.button { text = "Hi", press = function() end }) and "button ok" or "no button")
print(pcall(hud.add, "bad", hud.text { txt = "Hi" }) and "typo ok" or "no typo")
print(pcall(hud.open, "nowhere") and "open ok" or "no such screen")
"##;

fn dungeon() -> Creation {
    let files = BTreeMap::from([("potluck.toml".to_string(), TOML.to_string()), ("main.luau".into(), MAIN.into()), ("client.luau".into(), CLIENT.into())]);
    let manifest: Manifest = toml::from_str(TOML).unwrap();
    Creation { id: "dungeon".into(), manifest, files, dir: None, origin: Origin::Mine, stamp: 0, knobs: BTreeMap::new(), code: None, all_ages: false }
}

const MAIN: &str = r##"
local hud = require("@potluck/hud")
hud.set(nil, "gold", 25, 100)
hud.closed(function(p) print("closed by " .. p.name) end)
print(pcall(hud.set, nil, "bad name", 1) and "name ok" or "no name")
print(pcall(hud.add, "x", {}) and "add ok" or "no add here")
print(pcall(hud.part, nil, "helth", "off") and "part ok" or "no part")
"##;

fn app(size: (u32, u32)) -> App {
    let mut app = fits::app(size);
    app.insert_resource(Me::default())
        .init_resource::<crate::net::Net>()
        .init_resource::<crate::creatures::Herd>()
        .init_resource::<crate::render::Clock>()
        .init_resource::<Actions>()
        .init_resource::<crate::sound::Heard>()
        .insert_resource(crate::world::generate(crate::SEED))
        .init_resource::<Screens>()
        .init_resource::<draw::Pictures>()
        .add_systems(Update, (crate::halves::run, decide, draw::standing, draw::own_screen, draw::update).chain());
    {
        let w = app.world_mut();
        let mut lib = w.resource_mut::<Library>();
        lib.list.insert("dungeon".into(), dungeon());
        lib.running = vec!["dungeon".into()];
        w.resource_mut::<WorldInfo>().in_world = true;
        w.resource_mut::<Focus>().go(Screen::Playing);
    }
    app
}

/// The words on the screen now, with where they are.
fn words(app: &mut App) -> Vec<(String, Rect)> {
    let w = app.world_mut();
    let up: std::collections::HashMap<Entity, (Option<Entity>, bool, bool)> = w.query::<(Entity, Option<&ChildOf>, Option<&Node>, Has<Root>, Has<OwnRoot>)>().iter(w).map(|(e, c, n, r, o)| (e, (c.map(|c| c.parent()), n.is_some_and(|n| n.display == Display::None), r || o))).collect();
    let seen = |mut e: Entity| loop {
        match up.get(&e) {
            Some((_, true, _)) => return false,
            Some((_, _, true)) => return true,
            Some((Some(p), ..)) => e = *p,
            _ => return false,
        }
    };
    w.query::<(Entity, &Text, &ComputedNode, &UiGlobalTransform)>().iter(w).filter(|(e, t, ..)| !t.0.is_empty() && seen(*e)).map(|(_, t, n, g)| (t.0.clone(), Rect::from_center_size(g.translation, n.size()))).collect()
}

fn says(app: &mut App, what: &str) -> bool {
    words(app).iter().any(|w| w.0 == what)
}

#[test]
fn a_game_changes_the_screen_and_opens_its_own() {
    let mut scripts = crate::script::Scripts::default();
    let mut herd = crate::creatures::Herd::default();
    scripts.players = vec![PlayerInfo { id: 0, name: "Ada".into(), pos: Vec3::ZERO }];
    scripts.start(&dungeon(), &mut herd).unwrap();
    let log = scripts.vms["dungeon"].log.join("\n");
    assert!(log.contains("no name") && log.contains("no add here") && log.contains("no part"), "{log}");

    let mut app = app((1280, 720));
    app.world_mut().resource_mut::<Settings>().survival = true;
    let give = |app: &mut App, scripts: &mut crate::script::Scripts| {
        for (_, c) in scripts.ui_changes(&[0]) {
            app.world_mut().resource_mut::<Me>().show(c);
        }
    };
    give(&mut app, &mut scripts);
    for _ in 0..4 {
        app.update();
    }
    let half = &app.world().resource::<Halves>().list["dungeon"];
    assert_eq!(half.error, None);
    let log = half.log.join("\n");
    assert!(log.contains("no button") && log.contains("no typo") && log.contains("no such screen"), "{log}");

    // each part on its own: the ones it changed go, the rest stay
    let info = app.world().resource::<WorldInfo>();
    for p in potluck_hud::PARTS {
        assert_eq!(info.hides(p.name), ["hunger", "health", "minimap", "xp"].contains(&p.name), "{}", p.name);
    }
    // the host's value in its own sentence, and the game's own where one's named
    assert!(says(&mut app, "25 of 100 gold"), "{:?}", words(&mut app));
    assert!(says(&mut app, "0"), "the level: {:?}", words(&mut app));
    app.world_mut().resource_mut::<Settings>().survival = false;
    app.update();
    app.update();
    assert!(!words(&mut app).iter().any(|w| w.0 == "0"), "only in survival, as it asked");

    // the host opens its shop; the player works it with a pad's stick
    scripts.run(&mut crate::world::generate(crate::SEED), &mut herd, "dungeon", "require('@potluck/hud').open(0, 'shop')").unwrap();
    give(&mut app, &mut scripts);
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Own);
    assert!(says(&mut app, "Bought 0") && words(&mut app).iter().any(|w| w.0.contains("Dungeon")), "whose it is is always said: {:?}", words(&mut app));
    let own = app.world().resource::<Focus>().own.clone().unwrap();
    assert_eq!(own.buttons().iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["Wool", "Bow", "Leave"]);
    let spots = app.world().resource::<Focus>().own_spots.clone();
    assert_eq!(spots.len(), 3);
    assert_eq!(draw::step(&spots, 0, IVec2::X), 1);
    assert_eq!(draw::step(&spots, 1, IVec2::NEG_X), 0);
    assert_eq!(draw::step(&spots, 1, IVec2::Y), 2);
    assert_eq!(draw::step(&spots, 0, IVec2::NEG_Y), 0, "nothing up there");
    app.world_mut().resource_mut::<Screens>().press(own.buttons()[1].1);
    for _ in 0..3 {
        app.update();
    }
    assert!(says(&mut app, "Bought 10"), "drawn again with what changed: {:?}", words(&mut app));

    // closing it is always the player's to do, and the host hears
    app.world_mut().resource_mut::<Screens>().close();
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Focus>().screen, Screen::Playing);
    let note = app.world().resource::<Actions>().0.iter().find_map(|(_, a)| match a {
        Action::Net(n) if n.topic == CLOSED => Some(n.clone()),
        _ => None,
    });
    scripts.hear(0, note.expect("the host is told"));
    scripts.tick(&mut crate::world::generate(crate::SEED), &mut herd, 0.1);
    assert!(scripts.vms["dungeon"].log.join("\n").contains("closed by Ada"));
    assert!(scripts.ui_changes(&[0]).iter().any(|(_, c)| matches!(c, UiChange::Piece { id, piece: None, .. } if id == "hud:open:")), "and it's free to open again");

    // a player who'd rather keep Potluck's has it
    app.world_mut().resource_mut::<Settings>().game_huds = false;
    app.update();
    assert!(app.world().resource::<WorldInfo>().hidden.is_empty());
    // and leaving takes everything down
    app.world_mut().resource_mut::<WorldInfo>().in_world = false;
    for _ in 0..3 {
        app.update();
    }
    assert!(words(&mut app).is_empty(), "{:?}", words(&mut app));
}

#[test]
fn a_games_screens_stay_on_every_window() {
    for size in [(960, 540), (1280, 800), (1280, 1024), (3440, 1440), (3840, 2160)] {
        let mut app = app(size);
        app.world_mut().resource_mut::<Screens>().did.push(("dungeon".into(), Did::Opened("shop".into())));
        for _ in 0..5 {
            app.update();
        }
        let all = words(&mut app);
        assert!(all.iter().any(|w| w.0 == "Leave"), "{size:?}: {all:?}");
        for (what, r) in all {
            assert!(r.min.x >= -1.0 && r.min.y >= -1.0 && r.max.x <= size.0 as f32 + 1.0 && r.max.y <= size.1 as f32 + 1.0, "{size:?}: {what} at {r:?}");
        }
    }
}

/// Potluck's own HUD made with a maker's pieces: it takes each part's place,
/// says what the player has, and overlaps nothing on any window.
#[test]
fn potlucks_hud_is_a_creation_anyone_can_remix() {
    for size in [(960, 540), (1280, 800), (1280, 1024), (3440, 1440)] {
        let mut app = app(size);
        app.world_mut().resource_mut::<Library>().running = vec!["potluck-hud".into()];
        app.world_mut().resource_mut::<Settings>().survival = true;
        {
            let mut me = app.world_mut().resource_mut::<Me>();
            (me.health, me.air, me.xp) = (13.0, crate::player::BREATH * 0.35, Some(70));
        }
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(app.world().resource::<Halves>().list["potluck-hud"].error, None);
        let info = app.world().resource::<WorldInfo>();
        for part in ["health", "hunger", "armor", "air", "xp", "hotbar", "held", "minimap", "coordinates", "crosshair"] {
            assert!(info.hides(part), "{part} is the creation's");
        }
        assert!(!info.hides("messages") && !info.hides("goal"));
        assert!(says(&mut app, "13") && says(&mut app, "7"), "{:?}", words(&mut app));
        let mut on: Vec<(String, Rect)> = words(&mut app);
        on.retain(|w| w.0 != "+");
        for (i, (what, r)) in on.iter().enumerate() {
            assert!(r.min.x >= -1.0 && r.max.x <= size.0 as f32 + 1.0 && r.max.y <= size.1 as f32 + 1.0, "{size:?}: {what} at {r:?}");
            for (other, o) in &on[i + 1..] {
                assert!(r.intersect(*o).is_empty(), "{size:?}: {what} over {other}");
            }
        }
        let screens = app.world().resource::<Screens>();
        let stands = screens.standing();
        assert_eq!(potluck_hud::problems(&stands.iter().map(|(_, n, p)| (n.clone(), &**p)).collect::<Vec<_>>()), Vec::<String>::new());
    }
}
