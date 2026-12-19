//! The play testers' guide, on each tester's own page: getting the game for
//! their platform, what to expect, linking, the servers and their worlds,
//! and how to send feedback that can be acted on. Keep it true to the game:
//! the menu names and controls here are the game's own.

use maud::{html, Markup};

use crate::market::App;

/// A world on the official server, as testers choose it and read about it.
pub struct World {
    pub name: String,
    pub about: String,
}

/// What the official server runs when the fleet can't say, and what to say
/// about each where its settings don't.
const KNOWN: [(&str, &str); 7] = [
    ("Lobby", "Where you arrive. Walk through an arch to go to a world. Nothing is built or broken here."),
    ("Meadow", "Gentle survival on the island: gather, craft, farm, explore and look after yourself. A good place to start."),
    ("Creative", "Every block, and flying. Build what you like and try creations."),
    ("The Wilds", "Survival on hard: hostile creatures are tougher and more of them find you. For players 13 and up."),
    ("Bed Wars", "Up to sixteen players in four teams on islands in the sky. While your bed stands you come back after a fall; break the other teams' beds, then knock them out. Buy blocks, swords and armor with what your forge and the other islands give."),
    ("Sky Wars", "Up to eight players, each on an island. When the cages open, loot your crates, bridge to the middle and knock everyone else into the void. The last one standing wins."),
    ("Build Battle", "Everyone votes on a theme, builds it on their own plot for five minutes, then rates each other's builds without knowing whose they are."),
];

/// The official server's worlds, once each (a mini game runs several copies).
pub async fn worlds(app: &App) -> Vec<World> {
    let listed = match app.fleet.get() {
        Some(f) => f.official_worlds().await.unwrap_or_default(),
        None => vec![],
    };
    let known = |name: &str| KNOWN.iter().find(|k| k.0.eq_ignore_ascii_case(name)).map_or("", |k| k.1);
    let mut out: Vec<World> = vec![];
    for w in &listed {
        let name = w["name"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() || out.iter().any(|o| o.name == name) {
            continue;
        }
        let about = w["about"].as_str().filter(|a| !a.is_empty()).unwrap_or_else(|| known(&name)).to_string();
        out.push(World { name, about });
    }
    if out.is_empty() {
        out = KNOWN.iter().map(|(n, a)| World { name: n.to_string(), about: a.to_string() }).collect();
    }
    out
}

/// The places a report can be about that aren't an official world.
const ELSEWHERE: [(&str, &str); 3] = [("local", "A local world (Play alone)"), ("host", "A world I hosted for friends"), ("friend", "A friend's world")];
const OTHER_SERVER: (&str, &str) = ("server:", "Another server");

/// The form's choices of where the tester was: value and words.
pub fn place_choices(worlds: &[World]) -> (Vec<(String, String)>, Vec<(String, String)>) {
    let own = ELSEWHERE.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect();
    let mut servers: Vec<(String, String)> = worlds.iter().map(|w| (format!("server:{}", w.name), w.name.clone())).collect();
    servers.push((OTHER_SERVER.0.to_string(), OTHER_SERVER.1.to_string()));
    (own, servers)
}

/// What a chosen value is kept as, or "" when nothing was chosen.
pub fn place_words(value: &str, worlds: &[World]) -> String {
    if let Some(name) = value.strip_prefix("server:") {
        return match worlds.iter().find(|w| w.name == name) {
            Some(w) => format!("Official server: {}", w.name),
            None => OTHER_SERVER.1.to_string(),
        };
    }
    ELSEWHERE.iter().find(|e| e.0 == value).map_or(String::new(), |e| e.1.to_string())
}

/// The computer the page is being read on, to open its steps first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Windows,
    Mac,
    Linux,
    Unknown,
}

impl Platform {
    pub fn of(agent: &str) -> Platform {
        if agent.contains("Android") || agent.contains("iPhone") || agent.contains("iPad") {
            Platform::Unknown
        } else if agent.contains("Windows") {
            Platform::Windows
        } else if agent.contains("Macintosh") {
            Platform::Mac
        } else if agent.contains("Linux") {
            Platform::Linux
        } else {
            Platform::Unknown
        }
    }
}

/// The sections, for the list at the top.
pub const CONTENTS: [(&str, &str); 7] = [("about", "What Potluck is"), ("install", "Get the game"), ("first", "First launch"), ("link", "Link your account"), ("servers", "Servers and worlds"), ("play", "Controls"), ("testing", "How to test")];

pub fn about() -> Markup {
    html! {
        div.box id="about" {
            h2 { "What Potluck is" }
            p { "A world of blocks where you build, explore and play, alone or with others. What makes it different: every creature, block and mini game is a small creation that you can look inside, tweak with sliders, remix into your own and share with friends by a code." }
            h3 { "What to expect" }
            ul {
                li { "This is an early version. Things will break, look unfinished or be confusing. Telling us about each is the point." }
                li { "You start on an island with a village green at its middle, with creatures to meet and ride. Past it the land goes on for as far as you walk." }
                li { b { "Creative" } " gives you every block and flying. " b { "Survival" } " has you gather, craft, eat and watch out after dark." }
                li { "The official server has worlds that are always on, including mini games played in rounds." }
                li { "The game and the servers change often. Keep your game up to date, and worlds may be reset while we test." }
                li { "A controller works everywhere, and so do the keyboard and mouse." }
            }
        }
    }
}

pub fn install(app: &App, platform: Platform) -> Markup {
    let releases = format!("https://github.com/{}/releases", app.cfg.playtest_repo);
    let download = html! { a href=(releases) rel="noreferrer" { "the releases page" } };
    html! {
        div.box id="install" {
            h2 { "Get the game" }
            p { "Downloads are on " (download) ". Take the newest one at the top, including ones marked " b { "Pre-release" } ". Open the steps for your computer." }
            details open[platform == Platform::Windows] {
                summary { "Windows" }
                ol {
                    li { "On " (download) ", under the newest release's " b { "Assets" } ", download the file ending in " code { "windows-x86_64.zip" } "." }
                    li { "Right-click the zip, choose " b { "Extract All" } ", and open the " code { "potluck" } " folder." }
                    li { "Run " code { "potluck.exe" } ". If Windows says it protected your PC, choose " b { "More info" } ", then " b { "Run anyway" } ". The app isn't signed yet." }
                    li { "If Windows asks about the firewall, allow it, so you can host and join worlds." }
                    li { "To update, download the newer zip and extract it. Your worlds and settings are kept." }
                }
            }
            details open[platform == Platform::Mac] {
                summary { "macOS (11 or newer, Intel and Apple silicon)" }
                ol {
                    li { "On " (download) ", download the file ending in " code { "macos.zip" } "." }
                    li { "Open the zip and drag " b { "Potluck" } " into Applications." }
                    li { "Open it. macOS will refuse the first time, because the app isn't notarized yet. Go to " b { "System Settings, Privacy & Security" } ", scroll down and choose " b { "Open Anyway" } "." }
                    li { "If macOS asks about finding devices on your local network, allow it if you'll play with others at home." }
                    li { "To update, replace the app with the newer one. Your worlds and settings are kept." }
                }
            }
            details open[platform == Platform::Linux] {
                summary { "Linux" }
                p { "Linux testers install the snap from the candidate channel, which has the same pre-release:" }
                pre { code { "sudo snap install potluck --candidate" } }
                p { "Already have Potluck? Switch and update it with:" }
                pre { code { "sudo snap refresh potluck --candidate" } }
                p { "To play with a controller, also run:" }
                pre { code { "sudo snap connect potluck:joystick" } }
                p.sub { "Snaps update by themselves. If you don't have snaps, see " a href="https://snapcraft.io/docs/installing-snapd" rel="noreferrer" { "how to install snapd" } "." }
            }
            p.sub { "You need a computer with a graphics chip from recent years. On a slower one, choose " b { "Low" } " lighting in Settings." }
        }
    }
}

pub fn first_launch() -> Markup {
    html! {
        div.box id="first" {
            h2 { "The first time you start it" }
            ol {
                li { "Give your birthday when asked. It only sets what you can do online, and isn't kept." }
                li { "At " b { "Played Potluck before?" } ", choose " b { "No, I'm new here" } " and pick a name (not your real one). If you already play Potluck on another device, link to that account instead." }
                li { "Choose your look." }
                li { "On the title screen, try " b { "Play alone" } " first and choose " b { "A new survival world" } ". A gardener on the Green tells you the island's story, and the next goal shows at the top left (all of them under " kbd { "J" } ", or Goals on the pause menu)." }
                li { "Then link your account to this page (below), and join the official server." }
            }
        }
    }
}

pub fn servers(worlds: &[World]) -> Markup {
    html! {
        div.box id="servers" {
            h2 { "Join the servers" }
            ol {
                li { "On the title screen, choose " b { "Play online" } ". You arrive in the Lobby." }
                li { "Walk through an arch to go to that world. The Lobby has a way into each of the worlds below." }
                li { "To move on, pause (" kbd { "Esc" } " or Start) and choose " b { "Back to the Lobby" } " or " b { "Worlds" } "." }
                li { "In a mini game you wait in a glass room over the map until there are enough players. If a round is already on, you watch it and play the next one. Arrange a time with other testers if a game needs more people." }
            }
            h3 { "Worlds and mini games" }
            dl {
                @for w in worlds {
                    dt { (w.name) }
                    dd { @if w.about.is_empty() { "A world on the official server: go and see." } @else { (w.about) } }
                }
            }
            p.sub { "Other ways to play: " b { "Host a world" } " on your own network, or choose " b { "Share this world" } " on the pause menu and give friends the code to type under " b { "Join a world" } "." }
        }
    }
}

pub fn controls() -> Markup {
    const KEYS: [(&str, &str, &str); 13] = [
        ("Move and look", "W A S D, mouse", "Left stick, right stick"),
        ("Jump (twice to fly in creative)", "Space", "A"),
        ("Crouch, get off", "Shift", "B"),
        ("Break, place", "Left and right click", "Right and left triggers"),
        ("Interact (ride, open, talk)", "F", "X"),
        ("Look inside what you aim at", "L or Tab", "D-pad left"),
        ("Backpack, or every block", "E or I", "Y"),
        ("Choose what's in hand", "1 to 9, wheel", "Bumpers"),
        ("Goals", "J", "Pause, then Goals"),
        ("Map", "M", "View"),
        ("Chat", "T or Enter", "D-pad up"),
        ("First or third person", "F5", "Right stick click"),
        ("Pause", "Esc", "Start"),
    ];
    html! {
        div.box id="play" {
            h2 { "Controls" }
            div.scroll {
                table {
                    tr { th { "To" } th { "Keyboard and mouse" } th { "Controller" } }
                    @for (what, keys, pad) in KEYS { tr { td { (what) } td { (keys) } td { (pad) } } }
                }
            }
            p.sub { "The full guide to playing is on " a href="https://potluck.linuxgroove.com/guide.html" rel="noreferrer" { "the website" } "." }
        }
    }
}

pub fn testing() -> Markup {
    html! {
        div.box id="testing" {
            h2 { "How to test well" }
            p { "Play as you normally would, and notice where you get stuck, annoyed, lost or delighted. Some things worth trying:" }
            ul {
                li { "Your first half hour: was it clear what to do?" }
                li { "Survival: gather, craft a tool, eat, get through a night." }
                li { "Look inside a creature, tweak it, then remix it." }
                li { "Each mini game, ideally with other people." }
                li { "Play with a controller, then with keyboard and mouse." }
                li { "Share a world with someone and play in it together." }
                li { "Leave, come back, and check your things are where you left them." }
            }
            h3 { "Feedback we can act on" }
            ul {
                li { b { "One thing per report." } " Two problems are two reports." }
                li { b { "Title:" } " say what and where, like \u{201c}Bed Wars: shop closes when I pick wool\u{201d}, not \u{201c}shop broken\u{201d}." }
                li { b { "What you did," } " step by step, " b { "what you expected" } ", and " b { "what happened" } " instead." }
                li { b { "How often:" } " once, sometimes, or every time." }
                li { b { "Add a screenshot" } " when something looks wrong." }
                li { b { "Device and version:" } " your computer, controller or keyboard, and the version shown under " b { "About" } "." }
                li { "Ideas and \u{201c}this confused me\u{201d} are as welcome as crashes." }
            }
            p { "Once your account is linked to this page, the game's pause menu has " b { "Send feedback" } " too: it sends where you are, the version and the end of the game's log with your words, so it's the quickest way while you play. Come back here to add a screenshot." }
            p.sub { "For example: \u{201c}I opened the chest by the camp, took the planks and walked away. I expected the lid to close. It stayed open until I rejoined. It happens every time.\u{201d}" }
            h3 { "If the game closes by itself" }
            p { "Potluck writes a log as you play, and a crash report when it closes by itself. Send us the newest " code { "crash-" } " file and " code { "potluck.log" } " (or " code { "potluck.previous.log" } ", if you started the game again since) with your report. They're in the " code { "logs" } " folder:" }
            ul {
                li { b { "Windows: " } code { "%APPDATA%\\Potluck\\logs" } " (type it into File Explorer's address bar)" }
                li { b { "macOS: " } code { "~/Library/Application Support/Potluck/logs" } " (in Finder, Go, Go to Folder)" }
                li { b { "Linux (snap): " } code { "~/snap/potluck/common/logs" } }
            }
            p.sub { "The game's " b { "About" } " page says where the folder is too." }
        }
    }
}
