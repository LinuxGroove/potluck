//! Every menu laid out for real (Bevy's UI layout and text, with no window
//! or graphics card) at the screen sizes people play on, and checked: no
//! words or pictures off the screen, cut off by their box or under the
//! prompts, and no menu that has to scroll when it has an ordinary amount
//! on it.

use bevy::camera::CameraPlugin;
use bevy::ui::{CalculatedClip, ComputedNode, UiGlobalTransform};
use bevy::window::{ExitCondition, WindowResolution};

use super::draw::CodeView;
use super::*;
use crate::creations::{FromRef, Mark};

/// Screens players have: 16:9 from small to 4K, 16:10 (the Steam Deck and
/// most laptops), the Claw, 4:3 and 5:4, and a window on a 1080p desktop.
pub const SIZES: &[(u32, u32)] = &[
    (1280, 720),
    (1280, 800),
    (1366, 768),
    (1440, 900),
    (1920, 1080),
    (1600, 900),
    (1920, 1200),
    (1920, 1017),
    (2560, 1440),
    (2560, 1600),
    (3840, 2160),
    (1024, 768),
    (1280, 1024),
    (960, 540),
];

/// A menu with what it would ordinarily show.
pub struct Case {
    pub name: &'static str,
    set: fn(&mut World),
    /// More than fits on one screen, so it may scroll (but still fit).
    long: bool,
}

fn focus(w: &mut World) -> Mut<'_, Focus> {
    w.resource_mut::<Focus>()
}

fn jam(w: &mut World) {
    focus(w).jam = Some(crate::share::JamNow { slug: "tiny-towns".into(), theme: "Tiny towns".into(), ends: 0 });
}

/// What friends made: long names and kinds, enough to fill a screen and more.
fn friends_made() -> Vec<crate::share::FriendMade> {
    let m = |n: usize, name: &str, kind: &str, by: &str| crate::share::FriendMade {
        code: format!("ABCD{n:04}"),
        name: name.into(),
        kind: kind.into(),
        by: by.into(),
        handle: by.to_lowercase(),
        about: "A gentle one that follows you home and sleeps by the fire, and shares its berries.".into(),
        version: 3,
        remixes: 2,
        all_ages: true,
        ..default()
    };
    vec![
        m(1, "Moss Mole", "creature", "Drew"),
        m(2, "A very long name for a lantern block that wraps", "block", "Kaden"),
        m(3, "Pie", "food", "Sam"),
        m(4, "Rope Swing", "item", "Robin"),
        m(5, "Hot air balloon with a basket", "creature", "Drew"),
        m(6, "Zone Rush remix", "game", "Kaden"),
        m(7, "Spoon", "tool", "Sam"),
    ]
}

fn friends() -> crate::share::Friends {
    use crate::share::{Asking, Friend};
    let f = |n: &str| Friend { handle: n.to_lowercase(), name: n.into() };
    crate::share::Friends {
        code: "B7K2QX9M".into(),
        friends: vec![f("Drew"), f("Kaden"), f("Sam"), f("Robin")],
        asking: vec![Asking { id: 4, handle: "alex".into(), name: "Alex".into(), young: false, more: false }],
        asked: vec![f("Jo")],
        blocked: vec![f("Pat")],
    }
}

fn kept(n: usize) -> Vec<crate::worlds::Kept> {
    let names = ["Ken's island", "The big build", "Survival with Drew", "Quiet meadow", "Castle test", "Rails and carts"];
    (0..n).map(|i| crate::worlds::Kept { id: format!("w{i}"), name: names[i % names.len()].into(), seed: i as u32, created: 0, played: 0, ..default() }).collect()
}

/// A creation of the player's own: a shared remix of the mossback, here.
fn mine(w: &mut World) -> String {
    let mut lib = w.resource_mut::<Library>();
    let mut c = lib.list.get("mossback").cloned().expect("the base game has the mossback");
    c.id = "my-mossback".into();
    c.origin = Origin::Mine;
    c.manifest.name = "Mossback, but faster".into();
    c.manifest.remix_of = Some("Mossback".into());
    c.manifest.from = Some(FromRef { code: None, base: Some("mossback".into()), version: 1 });
    c.code = Some("N8GT3WFA".into());
    lib.marks.insert(c.id.clone(), Mark { code: "N8GT3WFA".into(), version: 3, everyone: true });
    lib.running.push(c.id.clone());
    let id = c.id.clone();
    lib.list.insert(id.clone(), c);
    id
}

/// What the market says on an ordinary day, for Discover.
fn found(w: &mut World) {
    use crate::discover::{heard, read, Recent};
    let item = |n: usize, name: &str, kind: &str, play: &str| {
        serde_json::json!({ "key": if n == 0 { "K7M2QX4P".to_string() } else { format!("ABCD{n:04}") }, "code": if n == 0 { "K7M2QX4P".to_string() } else { format!("ABCD{n:04}") }, "name": name, "kind": kind, "play": play,
            "about": "Two teams on floating islands, one beam of light to carry across, and a storm that closes in. Bring friends, or play the bots while you wait for them to turn up.",
            "by": "Kaden the Magnificent", "handle": "kaden", "genres": ["party", "tag"], "themes": ["winter"], "players": [2, 16], "minutes": 10, "pad": true, "all_ages": true, "liked": 94, "playing": 12 * (n as i64 % 3), "favorites": 31, "remixes": 4, "version": 3, "updated": 1_700_000_000, "badge": "new" })
    };
    let names = ["Lantern Relay", "A game with a really long name that goes on", "Moss Kart", "Island Tag", "Rope Bridge", "Snowball Hill", "Gloom Tag", "Parkour Tower"];
    let list = |kind: &str, play: &str, from: usize| (0..8).map(|n| item(from + n, names[n], kind, play)).collect::<Vec<_>>();
    let kinds = serde_json::json!([["party", "Party"], ["tag", "Tag and chase"], ["race", "Racing"], ["puzzle", "Puzzles"], ["build", "Building"], ["story", "Stories"], ["fight", "Battles"]]);
    let themes = serde_json::json!([["winter", "Winter holidays"], ["space", "Space"], ["ocean", "Ocean"], ["spooky", "Spooky"]]);
    let page = |kind: &str, play: &str| {
        serde_json::json!({ "rows": [
            { "id": "now", "title": "Popular right now", "items": list(kind, play, 0) },
            { "id": "holiday", "title": "Winter holidays", "items": list(kind, play, 8) },
            { "id": "new", "title": "New this week", "items": list(kind, play, 16) },
            { "id": "liked", "title": "Most liked", "items": list(kind, play, 24) } ],
            "genres": kinds, "themes": themes, "holiday": { "theme": "winter", "name": "Winter holidays", "ends": 4_000_000_000i64 } })
    };
    let more = |v: Vec<serde_json::Value>| serde_json::json!({ "items": v, "more": true });
    let one = serde_json::json!({ "item": item(0, "Lantern Relay", "game", "round"), "news": [{ "version": 3, "note": "A new map, the Harbor, and the beam no longer gets stuck in the bridge.", "at": 1_700_000_000 }, { "version": 2, "note": "", "at": 1_690_000_000 }],
        "license": "CC-BY-4.0", "made_with": list("creature", "", 40), "used_by": [], "remixes": list("game", "round", 50), "chips": { "friends": 9, "maps": 4, "funny": 2 }, "also": list("game", "round", 60), "me": { "vote": true, "favorite": true, "played": true, "mine": false, "following": true } });
    let mut f = focus(w);
    f.worlds = kept(3);
    f.open_worlds = vec![crate::share::OpenWorld { code: "K7FQ2M".into(), name: "Moss Valley".into(), by: "Drew".into(), handle: "drew".into(), players: 3, ..default() }];
    f.friends_made = Some(friends_made());
    let s = &mut f.discover;
    s.recent = vec![Recent { what: "world".into(), id: "w0".into(), name: "Ken's island".into(), ..default() }, Recent { what: "game".into(), id: "bedwars".into(), name: "Bed Wars".into(), key: "base:bedwars".into(), ..default() }];
    // every page asks for its own address: answer each as it would be asked
    s.genre = String::new();
    for make in [false, true] {
        let (kind, play) = if make { ("creature", "") } else { ("game", "round") };
        for p in 0..if make { 5 } else { 6 } {
            // something is typed on the search
            s.typed = if p == crate::discover::search(make) { "tag".into() } else { String::new() };
            for path in crate::discover::paths(s, make, p) {
                let v = if path.starts_with("/api/search") { more(list(kind, play, 0)) } else { page(kind, play) };
                let answer = read(&path, v);
                heard(s, path, answer);
            }
        }
    }
    let path = crate::discover::thing("K7M2QX4P");
    let answer = read(&path, one);
    heard(s, path, answer);
}

fn makers(w: &mut World) {
    let mut f = focus(w);
    f.friends = Some(friends());
    f.followers = 12;
    f.makers = Some((1..=8).map(|n| crate::share::Maker { handle: format!("m{n}"), name: if n == 1 { "Kaden the Magnificent".into() } else { format!("Maker {n}") }, things: n, newest: "A game with a really long name that goes on".into(), newest_key: "K7M2QX4P".into(), newest_at: 1_700_000_000 }).collect());
}

fn offline(w: &mut World) {
    let mut f = focus(w);
    let s = &mut f.discover;
    for path in crate::discover::paths(s, false, 0) {
        crate::discover::heard(s, path, crate::discover::Answer::No(true, "No answer.".into()));
    }
}

/// Every menu, with a full but ordinary amount on it.
pub fn cases() -> Vec<Case> {
    fn go(w: &mut World, s: Screen) {
        focus(w).go(s);
    }
    vec![
        Case { long: false, name: "title", set: |w| { jam(w); go(w, Screen::Title) } },
        Case {
            long: true,
            name: "about",
            set: |w| {
                focus(w).music_credits = (1..=12).map(|i| format!("A Gentle Piece Number {i} by Someone Who Writes Music (CC BY 4.0)")).collect();
                go(w, Screen::About)
            },
        },
        Case {
            long: false,
            name: "pause",
            set: |w| {
                jam(w);
                w.resource_mut::<WorldInfo>().line = "Shared as K7F-Q2M  ·  2 friends (1 through LinuxGroove)".into();
                focus(w).shared = Some(SharedWorld { code: "K7FQ2M".into(), ..default() });
                go(w, Screen::Pause)
            },
        },
        Case {
            long: false,
            name: "pause for a play tester",
            set: |w| {
                jam(w);
                w.resource_mut::<WorldInfo>().line = "Shared as K7F-Q2M  ·  2 friends (1 through LinuxGroove)".into();
                focus(w).shared = Some(SharedWorld { code: "K7FQ2M".into(), ..default() });
                focus(w).account = Some(crate::share::Account { handle: "ada".into(), name: "Ada".into(), linked: false, skin: None, tester: true });
                go(w, Screen::Pause)
            },
        },
        Case { long: false, name: "send feedback", set: |w| go(w, Screen::Feedback) },
        Case {
            long: false,
            name: "pause in the Lobby, with no map",
            set: |w| {
                let mut info = w.resource_mut::<WorldInfo>();
                info.no_map = true;
                info.portals = Some((vec![], true, false));
                go(w, Screen::Pause)
            },
        },
        Case { long: false, name: "settings: you", set: |w| { go(w, Screen::Settings); focus(w).settings_page = 0 } },
        Case { long: false, name: "settings: controls", set: |w| { go(w, Screen::Settings); focus(w).settings_page = 1 } },
        Case { long: false, name: "settings: picture and sound", set: |w| { go(w, Screen::Settings); focus(w).settings_page = 2 } },
        Case {
            long: false,
            name: "settings: online",
            set: |w| {
                w.resource_mut::<Settings>().dev_bridge = true;
                go(w, Screen::Settings);
                let mut f = focus(w);
                f.settings_page = 3;
                f.bridge = Some("Coding helpers find it at http://127.0.0.1:47130/mcp".into());
            },
        },
        Case { long: false, name: "settings: family", set: |w| { go(w, Screen::Settings); focus(w).settings_page = 4 } },
        Case { long: false, name: "parent settings", set: |w| { go(w, Screen::Parents); focus(w).parents_open = true } },
        Case {
            long: false,
            name: "parent settings for a younger player",
            set: |w| {
                go(w, Screen::Parents);
                focus(w).parents_open = true;
                w.resource_mut::<crate::settings::Settings>().young = true;
            },
        },
        Case { long: false, name: "parent settings: the PIN", set: |w| { go(w, Screen::Parents); focus(w).parents_open = true; focus(w).parents_page = 1 } },
        Case { long: false, name: "parent settings, locked", set: |w| go(w, Screen::Parents) },
        Case {
            long: false,
            name: "link a device",
            set: |w| {
                go(w, Screen::Devices);
                let mut f = focus(w);
                f.account = Some(crate::share::Account { handle: "ken".into(), name: "Ken".into(), linked: true, skin: None, tester: false });
                f.link_code = Some("4KQ-9TX".into());
                f.status = "Linked. This device plays as Ken now.".into();
            },
        },
        Case { long: false, name: "who's playing", set: |w| go(w, Screen::Age(Box::new(Act::OpenJoin))) },
        Case {
            long: false,
            name: "first run: birthday",
            set: |w| {
                go(w, Screen::Age(Box::new(Act::AskLink)));
                let mut f = focus(w);
                f.first_run = true;
                f.birth = [8, 1999];
            },
        },
        Case {
            long: false,
            name: "first run: link to an account",
            set: |w| {
                go(w, Screen::FirstLink);
                focus(w).first_run = true;
            },
        },
        Case {
            long: false,
            name: "first run: your name",
            set: |w| {
                go(w, Screen::FirstName);
                focus(w).first_run = true;
            },
        },
        Case {
            long: false,
            name: "first run: type the code",
            set: |w| {
                go(w, Screen::Devices);
                let mut f = focus(w);
                f.first_run = true;
                f.status = "That code isn't one, or it has run out: make a new one on your other device.".into();
            },
        },
        Case { long: true, name: "creations' buttons", set: |w| go(w, Screen::Controls) },
        Case { long: true, name: "keys and mouse", set: |w| go(w, Screen::Keys) },
        Case {
            long: true,
            name: "pad buttons",
            set: |w| {
                go(w, Screen::Keys);
                focus(w).keys_pad = true;
            },
        },
        Case {
            long: false,
            name: "choosing a pad button",
            set: |w| {
                go(w, Screen::Keys);
                focus(w).keys_pad = true;
                focus(w).rebinding_pad = Some("break".into());
            },
        },
        Case {
            long: false,
            name: "choosing a key",
            set: |w| {
                go(w, Screen::Keys);
                focus(w).rebinding_key = Some("jump".into());
            },
        },
        Case { long: false, name: "your look", set: |w| go(w, Screen::Look) },
        Case {
            long: false,
            name: "your look, the first time, with your own",
            set: |w| {
                w.resource_mut::<Settings>().made = Some(crate::skins::Made::of([1, 7, 3, 12, 4, 5, 7, 5, 16, 17, 3, 2, 19]).code());
                go(w, Screen::Look);
                focus(w).first_look = true;
            },
        },
        Case {
            long: false,
            name: "look maker: body and face",
            set: |w| {
                go(w, Screen::Maker);
                // the longest names
                focus(w).maker = crate::skins::Made::of([1, 7, 3, 12, 3, 5, 7, 0, 16, 17, 3, 2, 19]);
            },
        },
        Case {
            long: false,
            name: "look maker: clothes",
            set: |w| {
                go(w, Screen::Maker);
                let mut f = focus(w);
                f.maker_page = 1;
                f.maker = crate::skins::Made::of([1, 7, 3, 12, 3, 5, 7, 0, 16, 17, 3, 2, 19]);
            },
        },
        Case {
            long: false,
            name: "look maker: pieces, with drafts",
            set: |w| {
                go(w, Screen::Maker);
                let mut f = focus(w);
                f.maker_page = 3;
                f.new_slot = 2;
                f.drafts = (0..6).map(|n| (format!("{n:064}"), crate::pieces::Piece::blank(crate::pieces::Slot::Glasses, "A long name for glasses", [1, 2, 3]))).collect();
            },
        },
        Case {
            long: false,
            name: "look maker: the library",
            set: |w| {
                go(w, Screen::Maker);
                let mut f = focus(w);
                f.maker_page = 4;
                f.lib_pick = Some(0);
                f.library = (0..6).map(|n| crate::share::LibPiece { id: format!("{n:064}"), slot: "hat".into(), name: "A long name for a hat".into(), by: "somebody-long".into(), stars: n, ..Default::default() }).collect();
            },
        },
        Case {
            long: false,
            name: "look maker: the look code",
            set: |w| {
                go(w, Screen::Maker);
                focus(w).maker_page = 5;
            },
        },
        Case {
            long: false,
            name: "look maker: picking a color",
            set: |w| {
                go(w, Screen::Maker);
                let mut f = focus(w);
                f.maker.set_custom(crate::skins::SKIN, [200, 120, 80]);
                f.start_picking(crate::skins::SKIN);
            },
        },
        Case {
            long: false,
            name: "look maker: painting a piece",
            set: |w| {
                go(w, Screen::Maker);
                let mut f = focus(w);
                f.maker_page = 2;
                f.draft = Some(crate::pieces::Piece::blank(crate::pieces::Slot::Glasses, "Round glasses", [1, 2, 3]));
            },
        },
        Case {
            long: false,
            name: "moving a button",
            set: |w| {
                go(w, Screen::Controls);
                focus(w).rebinding = Some(("balloon".into(), "burner".into()));
            },
        },
        Case {
            long: false,
            name: "chat",
            set: |w| {
                use crate::chat::{Chat, Line, Source};
                go(w, Screen::Chat);
                let mut chat = Chat::default();
                let said = ["Hi!", "Anyone seen the balloon?", "It's up by the farm, past the big oak", "Over here!", "Nice build!", "Want to play tag after this?", "Be right back"];
                for (n, text) in said.iter().cycle().take(12).enumerate() {
                    let (id, name) = (n as u32 % 3 + 2, ["Drew", "Kaden", "Alex"][n % 3]);
                    chat.lines.push_back((Line { id: n as u64, name: name.into(), from: Source::Player(id), text: text.to_string(), place: None, young: false, to: None, plain: None, at: 0 }, 0.0));
                }
                let v = crate::chat::items(w.resource::<Focus>(), &chat, true, w.resource::<Settings>());
                focus(w).made = ("Chat".into(), v);
            },
        },
        Case {
            long: false,
            name: "join a friend",
            set: |w| {
                go(w, Screen::Join);
                let mut f = focus(w);
                f.open_worlds = vec![
                    crate::share::OpenWorld { code: "K7FQ2M".into(), name: "The big build".into(), by: "Drew".into(), players: 3, invited: true, ..default() },
                    crate::share::OpenWorld { code: "P2M8XR".into(), name: "Kaden's island".into(), by: "Kaden".into(), players: 1, ..default() },
                ];
                f.lan = vec![("Sam's world".into(), "192.168.1.24:47126".into())];
            },
        },
        Case {
            long: false,
            name: "servers",
            set: |w| {
                go(w, Screen::Servers);
                let s = |n: &str| crate::share::Listed { name: n.into(), about: "Friendly builders, a weekly jam and a big rail network.".into(), address: "wss://example.org".into(), players: 12, max_players: 40, creations: vec!["Rails and carts".into(), "Hot air balloon".into()], join: "signed-in".into(), ..default() };
                focus(w).servers = vec![s("Cozy Commons"), s("Moss Valley"), s("The Long Field")];
            },
        },
        Case { long: false, name: "your worlds", set: |w| { go(w, Screen::Worlds(false)); focus(w).worlds = kept(5) } },
        Case { long: false, name: "host a world", set: |w| { go(w, Screen::Worlds(true)); focus(w).worlds = kept(5) } },
        Case { long: false, name: "a first world", set: |w| { go(w, Screen::Worlds(false)) } },
        Case { long: false, name: "a first world to host", set: |w| { go(w, Screen::Worlds(true)) } },
        Case { long: true, name: "discover", set: |w| { found(w); go(w, Screen::Discover(false)) } },
        Case { long: true, name: "discover, further down", set: |w| { found(w); go(w, Screen::Discover(false)); focus(w).sel = 30 } },
        Case { long: true, name: "discover, no internet", set: |w| { offline(w); go(w, Screen::Discover(false)) } },
        Case { long: true, name: "discover, games", set: |w| { found(w); focus(w).discover.pages[0] = 1; go(w, Screen::Discover(false)) } },
        Case { long: true, name: "discover, worlds", set: |w| { found(w); focus(w).discover.pages[0] = 2; go(w, Screen::Discover(false)) } },
        Case { long: true, name: "discover, friends", set: |w| { found(w); focus(w).discover.pages[0] = 3; go(w, Screen::Discover(false)) } },
        Case { long: true, name: "discover, search", set: |w| { found(w); focus(w).discover.pages[0] = 4; go(w, Screen::Discover(false)) } },
        Case { long: true, name: "discover, search where friends are", set: |w| { found(w); let mut f = focus(w); f.live = crate::party::sample(); f.discover.friends = Some(f.live.games_friends_are_in().join(",")); f.discover.pages[0] = 4; drop(f); go(w, Screen::Discover(false)) } },
        Case { long: false, name: "a maker you follow", set: |w| { makers(w); go(w, Screen::Following("m1".into())) } },
        Case { long: true, name: "makers you follow", set: |w| { makers(w); go(w, Screen::Friends); focus(w).social = SOCIAL_PAGES.len() - 2 } },
        Case { long: true, name: "make and collect", set: |w| { found(w); go(w, Screen::Discover(true)) } },
        Case { long: true, name: "make and collect, creatures", set: |w| { found(w); focus(w).discover.pages[1] = 1; go(w, Screen::Discover(true)) } },
        Case { long: false, name: "title, with everything", set: |w| { found(w); jam(w); focus(w).friends = Some(friends()); go(w, Screen::Title) } },
        Case {
            long: true,
            name: "the command log",
            set: |w| {
                focus(w).log = crate::logpage::sample();
                go(w, Screen::CommandLog);
            },
        },
        Case { long: false, name: "one command in the log", set: |w| { focus(w).log = crate::logpage::sample(); go(w, Screen::LogEntry(4125)) } },
        Case {
            long: false,
            name: "undoing a command",
            set: |w| {
                focus(w).log = crate::logpage::sample();
                go(w, Screen::LogUndo);
            },
        },
        Case { long: false, name: "this world", set: |w| { jam(w); focus(w).this_world = Some("w0".into()); focus(w).status = "Saved.".into(); go(w, Screen::ThisWorld) } },
        Case { long: false, name: "report by code", set: |w| go(w, Screen::ReportCode("K7M2QX4P".into())) },
        Case { long: true, name: "a market game's page", set: |w| { found(w); go(w, Screen::GamePage("K7M2QX4P".into())) } },
        Case { long: false, name: "waiting for a seat", set: |w| { focus(w).seat = Some(crate::arcade::Seat { name: "Sky golf with friends".into(), said: Some(crate::arcade::Go::Waiting { place: 12 }), ..Default::default() }); go(w, Screen::Seat) } },
        Case { long: false, name: "stream and film", set: |w| { focus(w).status = "The free camera is for your own worlds, for watching a round, and for games that allow it.".into(); go(w, Screen::Film) } },
        Case { long: false, name: "stream and film, recording", set: |w| { w.resource_mut::<WorldInfo>().film = crate::film::Panel { crew: true, recording: Some((754, 3)), style: "Cinematic", quality: "1080p, 30 a second", ..Default::default() }; focus(w).status = "Finishing the file...".into(); go(w, Screen::Film) } },
        Case { long: false, name: "camera crew", set: |w| { w.resource_mut::<WorldInfo>().film = crate::film::Panel { style: "Cinematic", quality: "1440p, 60 a second", ..Default::default() }; focus(w).status = "Saved /home/someone/Videos/Potluck/potluck-20261223-111233.mp4".into(); go(w, Screen::Crew) } },
        Case { long: false, name: "something a game offers", set: |w| { focus(w).offered = Some(crate::shop::sample()); go(w, Screen::Get) } },
        Case { long: true, name: "how a game is doing", set: |w| { focus(w).numbers = Some(crate::numbers::sample()); go(w, Screen::Numbers("K7M2QX4P".into())) } },
        Case { long: false, name: "no seat came", set: |w| { focus(w).seat = Some(crate::arcade::Seat { name: "Sky golf with friends".into(), no: "That game doesn't have 8 seats, so your party can't stay together there.".into(), ..Default::default() }); go(w, Screen::Seat) } },
        Case {
            long: false,
            name: "a game's place in the arcade",
            set: |w| {
                // as long as the market's own words (its `TERMS_SAY`)
                let say = ["LinuxGroove runs copies of your game on its servers, for anyone to play. It's free for you and for players.", "Your game stays yours, under the license you gave it. You can take it out whenever you like.", "Only versions checked for all ages go in. Each new one gets a trial first: its own tests, then a room of bots.", "It can't ask players for money, for anything about themselves, or to go somewhere else.", "We may close it if players report it, if it's too heavy for our servers, or if the Arcade needs the room."].map(String::from).to_vec();
                focus(w).stands = Some(crate::arcade::Stands { state: "failed".into(), words: "With 16 players it takes 12.4 ms of every tick, and the Arcade allows 8.".into(), terms: 1, say });
                go(w, Screen::Offer("K7M2QX4P".into()));
            },
        },
        Case { long: false, name: "a game's news", set: |w| { found(w); go(w, Screen::GamePage("K7M2QX4P".into())); focus(w).discover.part = 1 } },
        Case { long: true, name: "what goes with a game", set: |w| { found(w); go(w, Screen::GamePage("K7M2QX4P".into())); focus(w).discover.part = 2 } },
        Case { long: false, name: "a game's page", set: |w| go(w, Screen::GamePage("bedwars".into())) },
        Case { long: false, name: "which world", set: |w| { go(w, Screen::Forget(String::new())); focus(w).worlds = kept(6) } },
        Case {
            long: false,
            name: "change or delete a world",
            set: |w| {
                focus(w).worlds = kept(3);
                go(w, Screen::Forget("w0".into()));
                focus(w).status = "Renamed it.".into();
            },
        },
        Case {
            long: false,
            name: "a world's rules and settings file",
            set: |w| {
                focus(w).worlds = kept(3);
                go(w, Screen::Forget("w0".into()));
                focus(w).change_page = 1;
            },
        },
        Case {
            long: false,
            name: "a world's settings file page",
            set: |w| {
                focus(w).worlds = kept(3);
                go(w, Screen::Forget("w0".into()));
                focus(w).change_page = 2;
                focus(w).status = "world.toml, line 14: pvp: invalid type: string \"maybe\", expected a boolean".into();
            },
        },
        Case { long: false, name: "a new world", set: |w| { go(w, Screen::NewWorld(false)) } },
        Case { long: false, name: "a new world to host", set: |w| { go(w, Screen::NewWorld(true)) } },
        Case {
            long: false,
            name: "a new world, rules",
            set: |w| {
                go(w, Screen::NewWorld(false));
                focus(w).new_page = 1;
            },
        },
        Case {
            long: false,
            name: "a new world, day and start",
            set: |w| {
                go(w, Screen::NewWorld(false));
                let mut f = focus(w);
                f.new_page = 2;
                f.new_world.start.biome = "flower-fields".into();
                f.new_world.time.start = "midnight".into();
            },
        },
        Case {
            long: false,
            name: "a new world, no creations of yours",
            set: |w| {
                go(w, Screen::NewWorld(false));
                focus(w).new_page = 3;
            },
        },
        Case {
            long: false,
            name: "a new world, a creation of yours",
            set: |w| {
                mine(w);
                go(w, Screen::NewWorld(false));
                let mut f = focus(w);
                f.new_page = 3;
                f.new_world.creations.disable = vec!["fire".into(), "hunger".into()];
            },
        },
        Case {
            long: true,
            name: "a new world, many creations of yours",
            set: |w| {
                mine(w);
                {
                    let mut lib = w.resource_mut::<Library>();
                    let base = lib.list.get("my-mossback").cloned().unwrap();
                    for i in 0..10 {
                        let mut c = base.clone();
                        c.id = format!("my-mossback-{i}");
                        c.manifest.name = format!("Another creation of mine, number {i}");
                        lib.list.insert(c.id.clone(), c);
                    }
                }
                go(w, Screen::NewWorld(false));
                focus(w).new_page = 3;
            },
        },
        Case {
            long: false,
            name: "a new world, its settings file",
            set: |w| {
                go(w, Screen::NewWorld(false));
                let mut f = focus(w);
                f.new_page = 4;
                f.draft_id = Some("world-3".into());
                f.status = "world.toml, line 7: game.difficulty: \"brutal\" isn't a difficulty (peaceful, gentle, normal, hard)".into();
            },
        },
        Case {
            long: false,
            name: "share a world on the market",
            set: |w| {
                focus(w).worlds = kept(3);
                go(w, Screen::PublishWorld("w0".into()));
                focus(w).status = "Share Hopper and Rails and carts on the market first, so the world can bring them along".into();
            },
        },
        Case { long: false, name: "load a code", set: |w| { go(w, Screen::Code); focus(w).status = "No creation has that code. Check it and try again.".into() } },
        Case {
            long: false,
            name: "arranging the hud",
            set: |w| {
                let id = mine(w);
                let mut f = std::mem::take(&mut *focus(w));
                let lib = &mut *w.resource_mut::<Library>();
                crate::arrange::act(&Act::Arrange(id), &mut f, lib);
                for key in ["part", "part", "size"] {
                    crate::arrange::act(&Act::ArrangeTurn(key, 1), &mut f, lib);
                }
                *focus(w) = f;
            },
        },
        Case { long: false, name: "new game", set: |w| go(w, Screen::NewGame) },
        Case {
            long: false,
            name: "naming a new game",
            set: |w| {
                go(w, Screen::NameGame("lost-kite".into()));
                focus(w).fields.insert("game_name".into(), "The Longest Name A Game Can Have, Forty".into());
                focus(w).status = "A game's name is 2 to 40 letters.".into();
            },
        },
        Case { long: false, name: "an AI helper, off", set: |w| go(w, Screen::Helper) },
        Case {
            long: true,
            name: "an AI helper, waiting",
            set: |w| {
                w.resource_mut::<Settings>().dev_bridge = true;
                go(w, Screen::Helper);
            },
        },
        Case { long: false, name: "look inside", set: |w| go(w, Screen::Inside("mossback".into())) },
        Case {
            long: false,
            name: "look inside my own",
            set: |w| {
                let id = mine(w);
                go(w, Screen::Inside(id))
            },
        },
        Case {
            long: false,
            name: "tweak",
            set: |w| {
                let c = w.resource::<Library>().list["mossback"].clone();
                let mut herd = crate::creatures::Herd::default();
                w.resource_mut::<Scripts>().start(&c, &mut herd).expect("the mossback starts");
                go(w, Screen::Tweak("mossback".into()))
            },
        },
        Case {
            long: false,
            name: "a helper asks to share",
            set: |w| {
                jam(w);
                let id = mine(w);
                go(w, Screen::AgentShare(id, true));
            },
        },
        Case {
            long: false,
            name: "share",
            set: |w| {
                jam(w);
                let id = mine(w);
                go(w, Screen::Share(id));
                focus(w).status = "Shared. It's on the market as N8GT-3WFA.".into();
            },
        },
        Case {
            long: false,
            name: "a draft out with friends",
            set: |w| {
                let id = mine(w);
                w.resource_mut::<Library>().drafts.insert(id.clone(), crate::creations::Draft { code: "Q8RT2PXA".into(), sent: crate::ui::now_unix() });
                go(w, Screen::TestDraft(id));
                focus(w).status = "Your friends can load it with its code until this day next week.".into();
            },
        },
        Case { long: false, name: "test with friends", set: |w| { let id = mine(w); go(w, Screen::TestDraft(id)); focus(w).status = "Sending it...".into() } },
        Case { long: false, name: "go back or take it down", set: |w| { let id = mine(w); go(w, Screen::Undo(id)) } },
        Case { long: false, name: "go back a version", set: |w| { let id = mine(w); go(w, Screen::GoBack(id)); focus(w).status = "Asking the market...".into() } },
        Case { long: false, name: "suggest a change", set: |w| { let id = mine(w); go(w, Screen::Suggest(id)) } },
        Case {
            long: false,
            name: "suggested changes",
            set: |w| {
                let id = mine(w);
                go(w, Screen::Suggestions(id));
                let s = |n: i64, t: &str, by: &str| crate::share::Suggestion { id: n, title: t.into(), by: by.into(), from_code: "Q8RT2PXA".into(), from_name: "Speedy Mossback".into(), from_version: 2 };
                focus(w).suggestions = vec![s(1, "Faster walking and a bigger jump", "Drew"), s(2, "A hat", "Kaden")];
            },
        },
        Case {
            // a map with waypoints is a long list, paged by the map itself
            long: true,
            name: "map list",
            set: |w| {
                use crate::ui::{button, note, toggle};
                go(w, Screen::Map);
                let mut v = vec![
                    button("Mark the spot you picked", Act::MarkCursor),
                    button("Mark where I am", Act::MarkHere),
                    button("Back to where I am", Act::MapHome),
                    note("Waypoints, page 1 of 2"),
                ];
                for n in 0..2 {
                    v.push(button(format!("Waypoint {n}  \u{b7}{} blocks  \u{b7}  not stood at yet", 100 * n), Act::OpenWaypoint(n)));
                }
                v.push(button("More waypoints", Act::MapPage));
                v.push(button("Minimap: Medium", Act::MinimapZoom));
                v.push(toggle("Minimap turns with you", "minimap_turns", true));
                v.push(toggle("Waypoint names over the world", "waypoint_labels", true));
                v.push(button("Close", Act::Resume));
                focus(w).made = ("Map".into(), v);
            },
        },
        Case { long: false, name: "report it", set: |w| go(w, Screen::Report("mossback".into())) },
        Case {
            long: false,
            name: "the market",
            set: |w| {
                go(w, Screen::Link);
                focus(w).link = Some(("https://market.potluck.linuxgroove.com/in/7QK2-M9XD-PL4F-W2HZ".into(), "Make and collect".into()));
            },
        },
        Case { long: false, name: "share this world", set: |w| go(w, Screen::ShareWorld) },
        Case {
            long: false,
            name: "this world is shared",
            set: |w| {
                go(w, Screen::ShareWorld);
                focus(w).shared = Some(SharedWorld {
                    code: "K7FQ2M".into(),
                    url: "https://market.potluck.linuxgroove.com/w/K7FQ2M".into(),
                    who: "friends".into(),
                    name: "Ken's world".into(),
                    players: vec![("Drew".into(), false), ("Kaden".into(), true)],
                    ..default()
                });
            },
        },
        Case { long: false, name: "invite a friend", set: |w| { go(w, Screen::Invite); focus(w).friends = Some(friends()) } },
        Case { long: false, name: "friends", set: |w| { go(w, Screen::Friends); focus(w).social = 1; focus(w).friends = Some(friends()) } },
        Case { long: false, name: "social, no party", set: |w| go(w, Screen::Friends) },
        Case { long: true, name: "a party", set: |w| { go(w, Screen::Friends); focus(w).live = crate::party::sample() } },
        Case { long: false, name: "inviting to the party", set: |w| { go(w, Screen::PartyInvite); focus(w).live = crate::party::sample() } },
        Case { long: false, name: "one of the party", set: |w| { go(w, Screen::PartyMember("kes".into())); focus(w).live = crate::party::sample() } },
        Case { long: false, name: "the party's off", set: |w| { go(w, Screen::Trip); focus(w).live = crate::party::sample(); focus(w).trip_left = 8.0 } },
        Case { long: false, name: "video creator, incognito", set: |w| { go(w, Screen::Video); focus(w).video = Some(crate::video::sample()) } },
        Case { long: false, name: "applying as a video creator", set: |w| { go(w, Screen::Video); focus(w).video = Some(default()) } },
        Case { long: false, name: "joining under their own name", set: |w| go(w, Screen::OwnName("play.example.org:47126".into())) },
        Case { long: true, name: "a friend who's playing", set: |w| { focus(w).live = crate::party::sample(); go(w, Screen::Friend("kes".into())) } },
        Case {
            long: true,
            name: "social's privacy",
            set: |w| {
                go(w, Screen::Friends);
                let mut f = focus(w);
                f.friends = Some(friends());
                f.social = SOCIAL_PAGES.len() - 1;
                f.privacy = serde_json::json!({ "offline": false, "asks": "anyone", "online": "all", "playing": "close", "last_on": "nobody", "join": "ask", "invite": "all", "asked": true }).as_object().cloned();
            },
        },
        Case { long: false, name: "a friend", set: |w| { focus(w).friends = Some(friends()); go(w, Screen::Friend("drew".into())) } },
        Case {
            long: true,
            name: "friends, a long list",
            set: |w| {
                go(w, Screen::Friends);
                focus(w).social = 1;
                let mut f = friends();
                for i in 0..14 {
                    f.friends.push(crate::share::Friend { handle: format!("friend{i}"), name: format!("Friend number {i}") });
                }
                focus(w).friends = Some(f);
                focus(w).sel = 12;
            },
        },
        Case { long: false, name: "friends' creations", set: |w| { go(w, Screen::FriendsMade); focus(w).friends_made = Some(friends_made()); focus(w).made_more = true } },
        Case { long: false, name: "friends' creations, the last few", set: |w| { go(w, Screen::FriendsMade); focus(w).friends_made = Some(friends_made()); focus(w).made_at = 5 } },
        Case { long: false, name: "friends' creations, one friend", set: |w| { go(w, Screen::FriendsMade); focus(w).friends_made = Some(friends_made()); focus(w).made_who = 2 } },
        Case { long: false, name: "friends' creations, none of a kind", set: |w| { go(w, Screen::FriendsMade); focus(w).friends_made = Some(friends_made()); focus(w).made_page = 8; focus(w).made_more = true } },
        Case { long: false, name: "friends' creations, asking", set: |w| go(w, Screen::FriendsMade) },
        Case { long: false, name: "friends' creations, none yet", set: |w| { go(w, Screen::FriendsMade); focus(w).friends_made = Some(vec![]) } },
        Case { long: false, name: "a friend's creation", set: |w| { focus(w).friends_made = Some(friends_made()); go(w, Screen::FriendMade("ABCD0002".into())); focus(w).status = "Added A very long name for a lantern block that wraps to your creations.".into() } },
        Case { long: false, name: "one of mine on the market", set: |w| { focus(w).my_made = Some(vec![crate::share::MyMade { code: "ABCD0009".into(), name: "A very long name for a creature that lives only on the market".into(), kind: "creature".into(), about: "Wanders the meadow and hums a long tune to anyone who stands still.".into(), version: 3, listing: "listed".into(), visibility: "everyone".into(), state: "held".into(), ..Default::default() }]); go(w, Screen::MyMade("ABCD0009".into())); focus(w).status = "Getting it...".into() } },
        Case { long: false, name: "taking one off the market", set: |w| { go(w, Screen::Unpublish("mossback".into())); focus(w).uses = Some(("ABCD0001".into(), 3, 2)); focus(w).status = "Done: it's off the market; worlds and remixes that use it still load it, and anyone with the code can too.".into() } },
        Case { long: false, name: "a sign being written", set: |w| { focus(w).fields.insert("sign_edit".into(), "1".into()); focus(w).fields.insert("sign1".into(), "Ken's farm".into()); go(w, Screen::Sign([0, 0, 0])) } },
        Case { long: false, name: "a sign", set: |w| { focus(w).fields.insert("sign1".into(), "Ken's farm".into()); go(w, Screen::Sign([0, 0, 0])) } },
        Case { long: false, name: "a parent's OK", set: |w| go(w, Screen::ParentOk(Box::new(Act::OpenFriends))) },
        Case {
            long: false,
            name: "a creation's question",
            set: |w| {
                go(w, Screen::Panel);
                focus(w).panel = Some(crate::script::Panel {
                    creation: "mossback".into(),
                    ask: 1,
                    title: "Ride me?".into(),
                    text: "I'll take you up the hill, but you'll have to hold on.".into(),
                    choices: vec!["Climb on".into(), "Feed it first".into(), "Not now".into()],
                    things: vec![],
                    slots: 0,
                    find: false,
                    places: vec![],
                    readable: false,
                });
            },
        },
        Case {
            long: false,
            name: "a notice board",
            set: |w| {
                go(w, Screen::Panel);
                focus(w).panel = Some(crate::script::Panel {
                    creation: "gnome".into(),
                    ask: 7,
                    title: "The Posted Board".into(),
                    text: "The guild's errands, in chalk. Pay on delivery; coins in the meter.".into(),
                    choices: vec!["Herb needs a hatchet".into(), "Tansy's inkcaps".into(), "Soup night".into(), "Never mind".into()],
                    things: vec![],
                    slots: 0,
                    find: false,
                    places: vec![],
                    readable: true,
                });
            },
        },
        Case {
            long: false,
            name: "a creation's long question",
            set: |w| {
                go(w, Screen::Panel);
                focus(w).panel = Some(crate::script::Panel {
                    creation: "gnome".into(),
                    ask: 6,
                    title: "Welcome to the Green".into(),
                    text: "This island had greens like this one once, warm with hearths and full of neighbors. Three of them went cold long ago: one by the shore, one in the woods and one up on the heights.\n\nLight them again and the island starts telling its secrets. Hazel keeps the relics you find, and something under the deepest vaults keeps the dark.\n\nStart small: break a tree for wood, make tools at a workbench, and keep a light by you at night. Your goals (J, or Pause then Goals) say what's next.".into(),
                    choices: vec!["Ask the gardeners more".into(), "Let's go".into()],
                    things: vec![],
                    slots: 0,
                    find: false,
                    places: vec![],
                    readable: false,
                });
            },
        },
        Case {
            long: true,
            name: "the workbench by hand",
            set: |w| {
                go(w, Screen::Panel);
                let lacks: Vec<String> = (1..=7).map(|i| format!("Wooden pickaxe {i}: you'll need {i} Planks and 2 Sticks more.")).collect();
                focus(w).panel = Some(crate::script::Panel {
                    creation: "workbench".into(),
                    ask: 2,
                    title: "By hand: Ready now (1 of 2)".into(),
                    text: format!("What would you like to make? The first 2 you can make now.\n\nStill needed:\n{}", lacks.join("\n")),
                    choices: ["Planks (4)", "Table", "Stool", "Torch (4)", "Chest", "Ladder (3)", "Fence (3)", "More"].iter().map(|c| c.to_string()).collect(),
                    things: vec![],
                    slots: 0,
                    find: false,
                    places: vec![],
                    readable: false,
                });
            },
        },
        Case {
            long: true,
            name: "a double chest",
            set: |w| {
                let things: Vec<(String, u32)> = ["Planks", "Stone", "Dirt"].iter().map(|n| (n.to_string(), 40)).collect();
                focus(w).panel = Some(crate::script::Panel { creation: "storage".into(), ask: 3, title: "Double chest".into(), text: String::new(), choices: vec!["Planks".into()], things, slots: 24, find: false, places: vec![], readable: false });
                go(w, Screen::Chest);
            },
        },
        Case {
            long: true,
            name: "a search of the chests nearby",
            set: |w| {
                let things: Vec<(String, u32)> = (0..40).map(|i| (if i % 2 == 0 { "Planks" } else { "Cobblestone" }.to_string(), 30 + i)).collect();
                let places: Vec<String> = (0..40).map(|i| format!("Chest, {} blocks east, 2 up", i + 1)).collect();
                let choices: Vec<String> = ["Planks", "Stone", "Dirt", "Coal"].iter().map(|c| c.to_string()).collect();
                focus(w).panel = Some(crate::script::Panel { creation: "storage".into(), ask: 4, title: "Find".into(), text: String::new(), choices, things, slots: 0, find: true, places, readable: false });
                go(w, Screen::Find);
            },
        },
        Case {
            long: false,
            name: "a search with nothing near",
            set: |w| {
                focus(w).panel = Some(crate::script::Panel { creation: "storage".into(), ask: 5, title: "Find".into(), text: String::new(), choices: vec![], things: vec![], slots: 0, find: true, places: vec![], readable: false });
                go(w, Screen::Find);
            },
        },
        Case { long: false, name: "the workshop, nothing made yet", set: |w| { jam(w); go(w, Screen::Library) } },
        Case {
            long: false,
            name: "the workshop",
            set: |w| {
                jam(w);
                focus(w).my_made = Some((0..3).map(|i| crate::share::MyMade { code: format!("ABCD000{i}"), name: "A very long name for a creature that lives only on the market".into(), ..Default::default() }).collect());
                go(w, Screen::Library);
                focus(w).shelf = 1;
            },
        },
        Case { long: false, name: "blocks", set: |w| go(w, Screen::Blocks) },
        Case {
            long: false,
            name: "item guide",
            set: |w| {
                let row = |give: &str, want: &[(&str, u32)]| crate::recipes::Row { give: give.into(), n: 4, want: want.iter().map(|(n, k)| (n.to_string(), *k)).collect(), ..Default::default() };
                crate::recipes::set("fits", "Table", vec![row("Planks", &[("Oak log", 1)]), row("Planks", &[("Birch log", 1)]), row("Planks", &[("Oak log", 1), ("Stone", 2), ("Sand", 3)])]);
                go(w, Screen::Guide);
                let mut f = focus(w);
                f.guide = crate::items::by_name("Planks").map(|t| (t, false));
                f.near_table = true;
            },
        },
        Case {
            long: false,
            name: "backpack",
            set: |w| {
                go(w, Screen::Backpack);
                let mut p = crate::items::Slots::default();
                for name in ["Planks", "Stone pickaxe", "Cobblestone", "Oak log", "Lantern", "Coal"] {
                    if let Some(t) = crate::items::by_name(name) {
                        p.give(t, 12);
                    }
                }
                focus(w).pockets = p;
            },
        },
        Case {
            long: false,
            name: "backpack with a crafting grid",
            set: |w| {
                go(w, Screen::Backpack);
                let mut p = crate::items::Slots::default();
                for name in ["Planks", "Stone pickaxe", "Cobblestone", "Oak log", "Lantern", "Coal"] {
                    if let Some(t) = crate::items::by_name(name) {
                        p.give(t, 12);
                    }
                }
                let mut f = focus(w);
                f.pockets = p;
                f.craft_size = 2;
            },
        },
        Case {
            long: false,
            name: "backpack with equipment beside crafting",
            set: |w| {
                go(w, Screen::Backpack);
                w.resource_mut::<crate::settings::Settings>().survival = true;
                let mut f = focus(w);
                f.craft_size = 2;
                f.worn = [crate::items::by_name("Iron helmet").unwrap_or(0), crate::items::by_name("Wool coat").unwrap_or(0), 0, crate::items::by_name("Leather boots").unwrap_or(0), crate::items::by_name("Shield").unwrap_or(0)];
                f.holding = crate::items::by_name("Iron sword").unwrap_or(0);
                f.figure = crate::settings::Settings::default().look_worn().parts();
            },
        },
        Case {
            long: false,
            name: "workbench grid",
            set: |w| {
                go(w, Screen::Backpack);
                let mut p = crate::items::Slots::default();
                for name in ["Planks", "Stone pickaxe", "Cobblestone", "Oak log", "Lantern", "Coal"] {
                    if let Some(t) = crate::items::by_name(name) {
                        p.give(t, 12);
                    }
                }
                let mut f = focus(w);
                f.pockets = p;
                f.craft_size = 3;
            },
        },
        // more than a screen's worth: these scroll, and still fit
        Case {
            long: true,
            name: "join a friend, with many worlds near",
            set: |w| {
                go(w, Screen::Join);
                focus(w).lan = (1..=14).map(|n| (format!("World {n}"), format!("192.168.1.{n}:47126"))).collect();
            },
        },
        Case {
            long: true,
            name: "friends, with many friends",
            set: |w| {
                go(w, Screen::Friends);
                focus(w).social = 1;
                let mut f = friends();
                f.friends = (1..=16).map(|n| crate::share::Friend { handle: format!("f{n}"), name: format!("Friend {n}") }).collect();
                focus(w).friends = Some(f);
            },
        },
        Case {
            long: true,
            name: "goals",
            set: |w| {
                let g = |id: &str, group: &str, after: &str| crate::goals::Goal { id: id.into(), title: format!("Goal {id}"), text: "Break coal ore with a pickaxe, then bring it back to the furnace.".into(), group: group.into(), after: after.into(), xp: 10, at: None };
                crate::goals::set("fits", vec![g("a", "Mining", ""), g("b", "Mining", "a"), g("c", "Mining", "b"), g("d", "Brewing", "")]);
                go(w, Screen::Goals);
                focus(w).goals_done = ["fits/a".to_string()].into();
            },
        },
        Case { long: true, name: "your worlds, with many", set: |w| { go(w, Screen::Worlds(false)); focus(w).worlds = kept(16) } },
        Case {
            long: true,
            name: "this world is shared, with many here",
            set: |w| {
                go(w, Screen::ShareWorld);
                focus(w).shared = Some(SharedWorld {
                    code: "K7FQ2M".into(),
                    url: "https://market.potluck.linuxgroove.com/w/K7FQ2M".into(),
                    who: "friends".into(),
                    players: (1..=9).map(|n| (format!("Friend {n}"), n % 2 == 0)).collect(),
                    ..default()
                });
            },
        },
    ]
}

/// A headless app that draws menus and lays them out, at a window size.
pub fn app(size: (u32, u32)) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        bevy::input::InputPlugin,
        WindowPlugin {
            primary_window: Some(Window { resolution: WindowResolution::new(size.0, size.1).with_scale_factor_override(1.0), ..default() }),
            exit_condition: ExitCondition::DontExit,
            close_when_requested: false,
            ..default()
        },
        AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
        bevy::image::TextureAtlasPlugin,
        bevy::mesh::MeshPlugin,
        CameraPlugin,
        bevy::text::TextPlugin,
        bevy::picking::DefaultPickingPlugins,
        bevy::ui::UiPlugin,
    ));
    app.insert_resource(Library::load())
        .init_resource::<Scripts>()
        .init_resource::<Settings>()
        .init_resource::<WorldInfo>()
        .init_resource::<Focus>()
        .init_resource::<crate::halves::Halves>()
        .init_resource::<Controls>()
        .init_resource::<crate::photos::Photos>()
        .init_resource::<crate::discover::Covers>()
        .init_resource::<crate::check::Hints>()
        .add_systems(Startup, fonts);
    // the camera knows its target's size from the renderer, which isn't here
    let target = bevy::camera::RenderTargetInfo { physical_size: UVec2::new(size.0, size.1), scale_factor: 1.0 };
    app.world_mut().spawn((Camera2d, Camera { computed: bevy::camera::ComputedCameraValues { target_info: Some(target), ..default() }, ..default() }));
    app.add_systems(Update, draw_menu);
    app.finish();
    app.cleanup();
    app.update();
    app
}

/// Draws a case's menu, with its selection on `sel` (or the last thing to choose).
pub fn draw(app: &mut App, case: &Case, last: bool) {
    let w = app.world_mut();
    *w.resource_mut::<WorldInfo>() = WorldInfo { in_world: true, ..default() };
    (case.set)(w);
    let (lib, scripts, settings, info) = (w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>());
    let (_, items) = menu_items(w.resource::<Focus>(), lib, scripts, settings, info);
    let pick = |mut it: Box<dyn Iterator<Item = (usize, &Item)>>| it.find(|(_, i)| i.selectable()).map(|(n, _)| n).unwrap_or(0);
    let sel = if last { pick(Box::new(items.iter().enumerate().rev())) } else { pick(Box::new(items.iter().enumerate())) };
    let mut f = focus(w);
    f.sel = sel;
    f.sig.clear();
    // layout settles over a couple of frames as fonts and text come in
    for _ in 0..3 {
        app.update();
    }
}

/// What's wrong with the menu drawn now: everything that doesn't fit, as lines.
pub fn problems(app: &mut App) -> Vec<String> {
    let w = app.world_mut();
    let win = w.query_filtered::<&Window, With<PrimaryWindow>>().single(w).map(|w| Vec2::new(w.width(), w.height())).unwrap();
    let rect = |n: &ComputedNode, t: &UiGlobalTransform| Rect::from_center_size(t.translation, n.size());
    let prompts: Vec<Rect> = w.query_filtered::<(&ComputedNode, &UiGlobalTransform), With<MenuPrompt>>().iter(w).map(|(n, t)| rect(n, t)).collect();
    let tree: std::collections::HashMap<Entity, (Option<Entity>, bool)> = w.query::<(Entity, Option<&ChildOf>, Has<MenuPrompt>)>().iter(w).map(|(e, c, p)| (e, (c.map(|c| c.parent()), p))).collect();
    let in_prompt = |mut e: Entity| loop {
        match tree.get(&e) {
            Some((_, true)) => return true,
            Some((Some(up), false)) => e = *up,
            _ => return false,
        }
    };
    // the web of goals is bigger than its view on purpose: it's panned about
    let webs: std::collections::HashSet<Entity> = w.query_filtered::<Entity, With<crate::ui::draw::WebView>>().iter(w).collect();
    let in_web = |mut e: Entity| loop {
        if webs.contains(&e) {
            return true;
        }
        match tree.get(&e) {
            Some((Some(up), _)) => e = *up,
            _ => return false,
        }
    };
    // a list by touch goes on past its view: a finger scrolls it
    let views: std::collections::HashSet<Entity> = w.query_filtered::<Entity, With<TouchView>>().iter(w).collect();
    let scrolled = |mut e: Entity| loop {
        if views.contains(&e) {
            return true;
        }
        match tree.get(&e) {
            Some((Some(up), _)) => e = *up,
            _ => return false,
        }
    };
    let mut out = vec![];
    let mut shown = None;
    // the view itself is on the screen, and tall enough to be of use
    for (n, t) in w.query_filtered::<(&ComputedNode, &UiGlobalTransform), With<TouchView>>().iter(w) {
        let r = rect(n, t);
        shown = Some(r);
        if r.max.y > win.y + 1.0 || n.content_size().y > r.height() + 1.0 && r.height() < 200.0 {
            out.push(format!("the list's view is {:.0} to {:.0} of {:.0}", r.min.y, r.max.y, win.y));
        }
    }
    let mut things = w.query_filtered::<(Entity, &ComputedNode, &UiGlobalTransform, Option<&CalculatedClip>, Option<&Text>, Has<CodeView>), Or<(With<Text>, With<ImageNode>)>>();
    let found: Vec<_> = things.iter(w).map(|(e, n, t, clip, text, code)| (e, rect(n, t), clip.cloned(), text.map(|t| t.0.clone()).unwrap_or_else(|| "a picture".into()), code)).collect();
    for (e, r, clip, what, code) in found {
        if r.width() < 0.5 || r.height() < 0.5 {
            continue;
        }
        let what: String = what.chars().take(40).collect::<String>().replace('\n', " ");
        if what.starts_with("More above") || what.starts_with("More below") {
            out.push("it scrolls".into());
            continue;
        }
        // the code beside Look inside runs past its box on purpose: it's scrolled
        if code || in_web(e) {
            continue;
        }
        let slack = 1.0;
        let scrolled = scrolled(e);
        if scrolled {
        } else if r.min.y < -slack || r.max.y > win.y + slack {
            out.push(format!("\u{201c}{what}\u{201d} runs off the {} of the screen ({:.0} to {:.0} of {:.0})", if r.min.y < 0.0 { "top" } else { "bottom" }, r.min.y, r.max.y, win.y));
        }
        if r.min.x < -slack || r.max.x > win.x + slack {
            out.push(format!("\u{201c}{what}\u{201d} runs off the side of the screen ({:.0} to {:.0} of {:.0})", r.min.x, r.max.x, win.x));
        }
        // cut off by a box above or below
        if !scrolled {
            match clip {
                Some(CalculatedClip::FullyClipped) => out.push(format!("\u{201c}{what}\u{201d} is hidden by its box")),
                Some(CalculatedClip::Rects(rects)) => {
                    for c in rects {
                        let (a, b) = (c.world_to_clip_local.transform_point2(r.min), c.world_to_clip_local.transform_point2(r.max));
                        if a.y < c.rect.min.y - slack || b.y > c.rect.max.y + slack {
                            out.push(format!("\u{201c}{what}\u{201d} is cut off by its box"));
                            break;
                        }
                    }
                }
                None => {}
            }
        }
        // (only as much of a list by touch as its view shows)
        let r = if scrolled { shown.map_or(r, |v| r.intersect(v)) } else { r };
        if !in_prompt(e) && prompts.iter().any(|p| !p.intersect(r).is_empty() && p.intersect(r).height() > 2.0 && p.intersect(r).width() > 2.0) {
            out.push(format!("\u{201c}{what}\u{201d} is under the prompts"));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Every case at every size, and what's wrong with each.
pub fn report(sizes: &[(u32, u32)], touch: bool) -> Vec<(String, (u32, u32), Vec<String>)> {
    let mut out = vec![];
    for &size in sizes {
        let mut a = app(size);
        a.world_mut().resource_mut::<Controls>().pad = !touch;
        for case in cases() {
            for last in [false, true] {
                // a fresh start for each, as the menus would be opened
                let w = a.world_mut();
                *w.resource_mut::<Focus>() = Focus::default();
                *w.resource_mut::<Settings>() = Settings::default();
                *w.resource_mut::<Scripts>() = Scripts::default();
                let mut lib = w.resource_mut::<Library>();
                lib.list.remove("my-mossback");
                lib.marks.remove("my-mossback");
                lib.running.clear();
                a.world_mut().resource_mut::<Focus>().touch.always = touch;
                draw(&mut a, &case, last);
                let mut p = problems(&mut a);
                // chat and the map are drawn at their own size, never smaller,
                // so under 600 lines chat's quick lines go under More below
                if case.long || touch || (case.name == "chat" && size.1 < 600) {
                    p.retain(|l| l != "it scrolls");
                }
                if !p.is_empty() {
                    out.push((format!("{}{}", case.name, if last { " (at the bottom)" } else { "" }), size, p));
                }
            }
        }
    }
    out
}

#[test]
fn every_menu_fits_on_the_screen() {
    crate::tests::home();
    all_fit(report(SIZES, false));
}

/// A phone, a longer one, 16:9 and a 4:3 tablet, as `touch` counts them.
#[test]
fn every_menu_fits_for_fingers() {
    crate::tests::home();
    all_fit(report(&[(1600, 720), (1680, 720), (1280, 720), (960, 720)], true));
}

#[cfg(test)]
fn all_fit(bad: Vec<(String, (u32, u32), Vec<String>)>) {
    for (name, (w, h), p) in &bad {
        println!("{name} at {w}x{h}:");
        for l in p {
            println!("    {l}");
        }
    }
    assert!(bad.is_empty(), "{} menus don't fit", bad.len());
}

#[test]
fn only_the_chosen_square_is_marked_on_a_backpack_with_equipment() {
    crate::tests::home();
    let mut a = app(SIZES[0]);
    let case = cases().into_iter().find(|c| c.name == "backpack with equipment beside crafting").unwrap();
    draw(&mut a, &case, false);
    let kinds: Vec<Kind> = {
        let w = a.world_mut();
        menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>()).1.into_iter().map(|i| i.kind).collect()
    };
    for (n, kind) in kinds.iter().enumerate() {
        if !matches!(kind, Kind::Gear(_) | Kind::Cell(_) | Kind::Result | Kind::Slot(_)) {
            continue;
        }
        {
            let mut f = focus(a.world_mut());
            f.sel = n;
            f.sig.clear();
        }
        for _ in 0..3 {
            a.update();
        }
        let w = a.world_mut();
        let marked: Vec<usize> = w.query::<(&crate::ui::MenuButton, &Outline)>().iter(w).map(|(b, _)| b.0).collect();
        assert_eq!(marked, vec![n], "choosing {kind:?} (item {n}) marks only its own square");
    }
}

#[test]
fn a_world_with_no_map_offers_none_in_its_pause_menu() {
    crate::tests::home();
    let mut a = app(SIZES[0]);
    let case = cases().into_iter().find(|c| c.name == "pause in the Lobby, with no map").unwrap();
    draw(&mut a, &case, false);
    let w = a.world_mut();
    let (_, items) = menu_items(w.resource::<Focus>(), w.resource::<Library>(), w.resource::<Scripts>(), w.resource::<Settings>(), w.resource::<WorldInfo>());
    assert!(items.iter().any(|i| i.label == "Other worlds here"));
    assert!(!items.iter().any(|i| i.label == "Map"), "no map button");
}

#[test]
fn page_tabs_stay_on_one_line() {
    crate::tests::home();
    let cases = cases();
    for &size in SIZES {
        let mut a = app(size);
        for case in cases.iter().filter(|c| c.name.starts_with("look maker")) {
            draw(&mut a, case, false);
            let w = a.world_mut();
            let tabs: Vec<f32> = w.query_filtered::<&Children, With<MenuTab>>().iter(w).map(|c| c[0]).collect::<Vec<_>>().into_iter().map(|e| w.get::<ComputedNode>(e).unwrap().size().y).collect();
            let least = tabs.iter().copied().fold(f32::MAX, f32::min);
            assert!(!tabs.is_empty() && tabs.iter().all(|h| *h < least * 1.5), "{} at {size:?}: a page name breaks over lines {tabs:?}", case.name);
        }
    }
}

/// Every page tab sits inside the sheet it's drawn on: ten pages (what
/// friends made) once ran past the sheet's edge, the last one cut off.
#[test]
fn page_tabs_stay_on_their_sheet() {
    crate::tests::home();
    let cases = cases();
    for &size in SIZES {
        let mut a = app(size);
        for case in cases.iter().filter(|c| c.name.starts_with("friends' creations") || c.name.starts_with("look maker")) {
            draw(&mut a, case, false);
            let w = a.world_mut();
            let win = w.query_filtered::<&Window, With<PrimaryWindow>>().single(w).map(|w| w.width()).unwrap();
            let rect = |w: &World, e: Entity| Rect::from_center_size(w.get::<UiGlobalTransform>(e).unwrap().translation, w.get::<ComputedNode>(e).unwrap().size());
            let tabs: Vec<Entity> = w.query_filtered::<Entity, With<MenuTab>>().iter(w).collect();
            assert!(!tabs.is_empty(), "{} at {size:?} has page tabs", case.name);
            for t in tabs {
                // the sheet is the highest box above it that's narrower than the window
                let (mut sheet, mut up) = (t, t);
                while let Some(c) = w.get::<ChildOf>(up) {
                    up = c.parent();
                    if w.get::<ComputedNode>(up).is_some_and(|n| n.size().x < win * 0.99) {
                        sheet = up;
                    }
                }
                let (r, s) = (rect(w, t), rect(w, sheet));
                assert!(r.max.x <= s.max.x + 1.0, "{} at {size:?}: a page tab ends at {:.0}, past its sheet's edge at {:.0}", case.name, r.max.x, s.max.x);
            }
        }
    }
}

#[cfg(test)]
mod friends_market {
    use super::*;

    #[test]
    fn the_friends_market_filters_by_kind_and_by_friend() {
        let mut f = Focus { friends_made: Some(friends_made()), ..Focus::default() };
        assert_eq!(super::super::made_shown(&f).len(), 7, "everything");
        f.made_page = 1; // creatures
        assert_eq!(super::super::made_shown(&f).iter().map(|m| m.code.as_str()).collect::<Vec<_>>(), ["ABCD0001", "ABCD0005"]);
        // makers by name: Drew, Kaden, Robin, Sam
        let makers = super::super::made_makers(f.friends_made.as_ref().unwrap());
        assert_eq!(makers.iter().map(|(h, _)| h.as_str()).collect::<Vec<_>>(), ["drew", "kaden", "robin", "sam"]);
        f.made_who = 1; // Drew's creatures
        assert_eq!(super::super::made_shown(&f).len(), 2);
        f.made_who = 2; // Kaden has no creatures
        assert!(super::super::made_shown(&f).is_empty());
        f.made_page = 0;
        assert_eq!(super::super::made_shown(&f).len(), 2, "Kaden's block and game");
        f.made_who = 99; // a friend that went away shows everyone's rather than nothing
        assert_eq!(super::super::made_shown(&f).len(), 7);
    }
}
