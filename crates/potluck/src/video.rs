//! Video creators: the page in Settings for the market's program (its
//! `video.rs`), playing under a made-up name in LinuxGroove's own worlds
//! (incognito), and the links viewers come by. While a player is in a world
//! incognito, `Settings::mask` is the name they go by there, with a look
//! picked from it, and neither their pieces nor their tag go along.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::net::{Net, Role};
use crate::settings::Settings;
use crate::share::{ShareJobs, Who};
use crate::ui::{button, dialog, note, Act, Acts, Focus, Item, Kind, Screen, Toasts};

/// A made-up name the market gave.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Mask {
    pub handle: String,
    pub name: String,
}

impl Mask {
    /// The look it wears: the same one for as long as the name is used.
    pub fn look(&self) -> &'static crate::skins::Look {
        crate::skins::pick(self.handle.bytes().fold(7u64, |n, b| n.wrapping_mul(131).wrapping_add(b as u64)))
    }

    /// The name on a pass the market made for a hidden player, read without
    /// checking it: the server it's for does that.
    pub fn on_pass(pass: &str) -> Option<Mask> {
        use base64::Engine;
        let json = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(pass.rsplit_once('.')?.0).ok()?;
        let p: crate::hosting::Pass = serde_json::from_slice(&json).ok()?;
        p.quiet.then_some(Mask { handle: p.handle, name: p.name })
    }
}

/// What the market says of this player and the program (`/api/video`).
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct State {
    pub asked: Option<Asked>,
    /// In the program until then, Unix seconds (0: not in it).
    pub program: i64,
    /// May play incognito until then.
    pub incognito: i64,
    pub mask: Option<Mask>,
    pub last: Option<Mask>,
    pub names_left: i64,
    pub link: Option<String>,
    pub game: Option<String>,
    pub came: Option<Came>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Asked {
    pub state: String,
    pub reason: String,
    pub again: i64,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Came {
    pub opens: i64,
    pub players: i64,
    pub fresh: i64,
    pub stayed: i64,
}

/// What the menus ask of this file (`Act::Video`).
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Open,
    Hide(bool),
    NewName,
    /// Join a server that isn't LinuxGroove's under their own name.
    AsMyself(String),
    /// By a video creator's link: `potluck://v/NAME`.
    From(String),
}

/// What the market said.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    State(Box<State>),
    /// The game a creator's link opens ("" for none).
    From(String),
    /// This server isn't LinuxGroove's: it would hear their own name.
    OwnName(String),
}

pub fn acts(mut acts: ResMut<Acts>, mut focus: ResMut<Focus>, settings: Res<Settings>, shares: Res<ShareJobs>) {
    // the first time anything goes online the game asks who's playing (`game::goes_online`)
    if !settings.age_asked || !acts.0.iter().any(|a| matches!(a, Act::Video(_))) {
        return;
    }
    let who = Who::of(&settings);
    let mut rest = vec![];
    for a in std::mem::take(&mut acts.0) {
        let Act::Video(ask) = a else {
            rest.push(a);
            continue;
        };
        focus.status.clear();
        match ask {
            Ask::Open => {
                focus.go(Screen::Video);
                shares.video(&who, None);
            }
            Ask::Hide(on) => shares.video(&who, Some((on, false))),
            Ask::NewName => shares.video(&who, Some((true, true))),
            Ask::AsMyself(address) => {
                focus.go(Screen::Join);
                focus.status = format!("Joining {address}...");
                shares.pass_as(&who, &address, true);
            }
            Ask::From(name) => {
                focus.status = "Looking up that link...".into();
                shares.video_from(&who, &name);
            }
        }
    }
    acts.0 = rest;
}

/// Takes what the market said.
pub fn heard(news: News, focus: &mut Focus, acts: &mut Acts) {
    match news {
        News::State(s) => {
            focus.live.mask = s.mask.clone();
            focus.video = Some(*s);
        }
        News::From(game) => {
            focus.status.clear();
            acts.0.push(if game.is_empty() { Act::Discover(false) } else { Act::GamePage(game) });
        }
        News::OwnName(address) => {
            focus.status.clear();
            focus.go(Screen::OwnName(address));
        }
    }
}

/// Forgets the made-up name once out of the world it was for, and leaves
/// that world when the market says it's over or changed.
pub fn keep(mut settings: ResMut<Settings>, net: Res<Net>, focus: Res<Focus>, mut acts: ResMut<Acts>, mut toasts: ResMut<Toasts>) {
    if settings.mask.is_none() {
        return;
    }
    if !matches!(net.role, Role::Client(_)) {
        settings.mask = None;
    } else if settings.mask != focus.live.mask {
        settings.mask = None;
        toasts.push("Your made-up name changed or ended, so you left that world. Join again to go on.");
        acts.0.push(Act::Leave);
    }
}

/// Settings, About Potluck, I make videos.
pub fn page(focus: &Focus, settings: &Settings) -> Vec<Item> {
    let mut v = vec![];
    let now = crate::hosting::now();
    let apply = |label: &str| button(label, Act::Market("/me/video".into(), "Video creators".into()));
    match &focus.video {
        None => v.push(note(if focus.status.is_empty() { "Asking the market..." } else { "" })),
        Some(s) if s.program <= now => {
            v.push(note("For people who make videos or stream: early looks at what's new, a link of your own, and a made-up name to play under so nobody recognizes you."));
            match &s.asked {
                Some(a) if a.state == "waiting" => {
                    v.push(note("You've asked. A member of staff will look at your channel."));
                    v.push(apply("What you sent"));
                }
                Some(a) if a.state == "no" => {
                    v.push(note(format!("Not this time: {}", a.reason)));
                    if a.again <= now {
                        v.push(apply("Ask again"));
                    } else {
                        v.push(note(format!("You can ask again in {}.", days(a.again - now))));
                    }
                }
                _ => v.push(apply("Apply to join")),
            }
        }
        Some(s) => {
            v.push(note(format!("You're in the program for another {}.", days(s.program - now))));
            if s.incognito > now {
                let on = s.mask.is_some();
                v.push(Item { label: "Incognito".into(), kind: Kind::Choice { act: Act::Video(Ask::Hide(!on)), value: if on { "On" } else { "Off" }.into(), colour: None } });
                match (&s.mask, &s.last) {
                    (Some(m), _) => v.push(note(format!("In LinuxGroove's worlds you're {}. Your friends see you offline, and private messages, friend requests, votes and joining friends' worlds are off.", m.name))),
                    (None, Some(l)) => v.push(note(format!("Turned on, you'd be {} in LinuxGroove's worlds. Staff always know who you are.", l.name))),
                    _ => v.push(note("Turned on, you get a made-up name in LinuxGroove's worlds. Staff always know who you are.")),
                }
                if on && s.names_left > 0 {
                    v.push(button(format!("Another name ({} left today)", s.names_left), Act::Video(Ask::NewName)));
                }
                if on && !settings.streamer {
                    v.push(note("Streamer mode is a good idea too: it covers names and codes on your screen."));
                }
            }
            if let Some(link) = &s.link {
                v.push(note(format!("Your link: {}", link.trim_start_matches("https://"))));
            }
            if let Some(c) = &s.came {
                v.push(note(format!("Opened {} times. {} players came by it, {} of them new, and {} of those were still playing a week later.", c.opens, c.players, c.fresh, c.stayed)));
            }
            v.push(apply("Your channel, and what your link opens"));
        }
    }
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    v.push(button("Back", Act::Back));
    v
}

/// Asked before a server that isn't LinuxGroove's hears a hidden player's
/// own name.
pub fn own_name_page(address: &str, settings: &Settings) -> (String, Vec<Item>) {
    dialog(
        "Join under your own name?",
        vec![note(format!("{address} isn't one of LinuxGroove's worlds, so incognito doesn't work there: everyone would see you as {}.", settings.name))],
        button("Stay out", Act::Back),
        vec![button(format!("Join as {}", settings.name), Act::Video(Ask::AsMyself(address.into())))],
        "",
    )
}

fn days(seconds: i64) -> String {
    match (seconds + 86_399) / 86_400 {
        ..=1 => "a day".into(),
        n => format!("{n} days"),
    }
}

/// For tests and pictures: someone in the program and incognito.
pub fn sample() -> State {
    let now = crate::hosting::now();
    let mask = Mask { handle: "quickotter41".into(), name: "QuickOtter41".into() };
    State { program: now + 80 * 86_400, incognito: now + 80 * 86_400, last: Some(mask.clone()), mask: Some(mask), names_left: 2, link: Some("https://market.example.org/v/pixelpia".into()), came: Some(Came { opens: 1204, players: 311, fresh: 190, stayed: 74 }), ..default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quiet pass carries the made-up name, an ordinary one doesn't.
    #[test]
    fn a_hidden_players_pass_says_who_to_be() {
        use base64::Engine;
        let pass = |quiet: bool| {
            let p = serde_json::json!({ "handle": "quickotter41", "name": "QuickOtter41", "exp": 1, "quiet": quiet }).to_string();
            format!("{}.sig", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(p))
        };
        assert_eq!(Mask::on_pass(&pass(true)).unwrap().name, "QuickOtter41");
        assert_eq!(Mask::on_pass(&pass(false)), None);
        assert_eq!(Mask::on_pass("nonsense"), None);
    }

    /// Hidden, nothing a player chose to wear gives them away.
    #[test]
    fn hidden_players_look_like_somebody_else() {
        let mut s = Settings { name: "Pia".into(), pieces: vec!["hat".into()], ..default() };
        assert_eq!(s.shown_name(), "Pia");
        s.mask = Some(Mask { handle: "quickotter41".into(), name: "QuickOtter41".into() });
        assert_eq!(s.shown_name(), "QuickOtter41");
        assert_eq!(s.look().key, s.mask.as_ref().unwrap().look().key);
        assert_eq!(s.my_tag(), "");
        let mut net = Net::default();
        crate::skins::dress(&s, &mut net);
        assert!(net.name == "QuickOtter41" && net.pieces.is_empty() && net.tag_pass.is_empty());
        assert_eq!(net.skin, Some(s.look().skin()));
    }
}
