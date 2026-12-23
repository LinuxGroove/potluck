//! The Arcade in the game: players' games on LinuxGroove's own servers
//! (the market's `arcade.rs`). Play asks the market for a seat, a small
//! screen says how that's going until there is one, and the game goes there
//! as it does to an official game. A maker offers a game, or takes it out,
//! from its own page.

use bevy::prelude::*;
use serde::Deserialize;

use crate::settings::Settings;
use crate::share::{ShareJobs, Who};
use crate::ui::{button, dialog, note, Act, Acts, Focus, Item, Kind, Screen};

/// How often the market is asked while a player waits.
const EVERY: f64 = 2.0;
/// Asked this often without an answer, it isn't coming.
const QUIET: u32 = 5;

/// What the menus ask of this file (`Act::Arcade`).
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Play one, by its code, here called this.
    Play(String, String),
    /// Rather not wait.
    Stop,
    /// Host it instead of waiting.
    Host(String),
    /// Where a game of the player's own stands.
    Open(String),
    Offer(String),
    Out(String),
}

/// What the market says about a seat.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Go {
    Ready { address: String, world: String },
    Starting,
    Waiting { place: usize },
    Failed,
}

/// Waiting for a seat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seat {
    pub code: String,
    pub name: String,
    pub said: Option<Go>,
    /// Why there won't be one.
    pub no: String,
    pub asking: bool,
    pub next: f64,
    pub quiet: u32,
}

/// Where a maker's game stands.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Stands {
    /// "offer", "asked", "trying", "failed", "open", "paused" or "no".
    pub state: String,
    pub words: String,
    pub terms: i32,
    /// What the maker agrees to, a line each.
    pub say: Vec<String>,
}

#[derive(Debug)]
pub enum News {
    /// The code, and a seat, or why not; true when the market didn't answer.
    Seat(String, Result<Go, (bool, String)>),
    Stands(String, Result<Stands, String>),
}

/// The code of the player's game an Arcade world runs (`a-k7m2qx4p-3-1`).
pub fn code_of(world: &str) -> Option<String> {
    let mut p = world.strip_prefix("a-")?.split('-');
    let code = p.next().filter(|c| c.len() == 8)?;
    p.next()?.parse::<u32>().ok()?;
    Some(code.to_ascii_uppercase())
}

pub fn acts(mut acts: ResMut<Acts>, mut focus: ResMut<Focus>, settings: Res<Settings>, shares: Res<ShareJobs>) {
    // the first time anything goes online the game asks who's playing (`game::goes_online`)
    if !settings.age_asked || !acts.0.iter().any(|a| matches!(a, Act::Arcade(_))) {
        return;
    }
    let who = Who::of(&settings);
    let mut rest = vec![];
    for a in std::mem::take(&mut acts.0) {
        let Act::Arcade(ask) = a else {
            rest.push(a);
            continue;
        };
        focus.status.clear();
        match ask {
            Ask::Play(code, name) => {
                focus.seat = Some(Seat { code, name, ..default() });
                focus.go(Screen::Seat);
            }
            Ask::Stop => rest.push(Act::Back),
            Ask::Host(code) => {
                rest.push(Act::Back);
                rest.push(Act::GetGame(code, true));
            }
            Ask::Open(code) => {
                focus.stands = None;
                focus.go(Screen::Offer(code.clone()));
                shares.arcade_stands(&who, &code, None);
            }
            Ask::Offer(code) => {
                let terms = focus.stands.as_ref().map_or(0, |s| s.terms);
                focus.status = "Offering it...".into();
                shares.arcade_stands(&who, &code, Some((true, terms)));
            }
            Ask::Out(code) => {
                focus.status = "Taking it out...".into();
                shares.arcade_stands(&who, &code, Some((false, 0)));
            }
        }
    }
    acts.0 = rest;
}

/// Asks again every couple of seconds while the waiting screen is open, and
/// gives the place up once it isn't.
pub fn wait(time: Res<Time<bevy::time::Real>>, mut focus: ResMut<Focus>, settings: Res<Settings>, shares: Res<ShareJobs>) {
    if focus.seat.is_none() {
        return;
    }
    if focus.screen != Screen::Seat {
        if focus.seat.take().is_some_and(|s| !matches!(s.said, Some(Go::Ready { .. }))) {
            shares.arcade_leave(&Who::of(&settings));
        }
        return;
    }
    let now = time.elapsed_secs_f64();
    // whoever leads a party finds seats for all of it
    let seats = focus.live.with_others().filter(|p| p.leads).map_or(1, |p| p.members.len());
    if let Some(s) = focus.seat.as_mut().filter(|s| !s.asking && s.no.is_empty() && now >= s.next && !matches!(s.said, Some(Go::Ready { .. } | Go::Failed))) {
        s.asking = true;
        s.next = now + EVERY;
        shares.arcade_play(&Who::of(&settings), &s.code, seats);
    }
}

/// Takes what the market said.
pub fn heard(news: News, focus: &mut Focus, acts: &mut Acts) {
    match news {
        News::Seat(code, r) => {
            let Some(s) = focus.seat.as_mut().filter(|s| s.code == code) else { return };
            s.asking = false;
            match r {
                Ok(go) => {
                    s.quiet = 0;
                    if let Go::Ready { address, world } = &go {
                        acts.0.push(Act::JoinOfficialGame(address.clone(), world.clone()));
                    }
                    s.said = Some(go);
                }
                Err((true, _)) if s.quiet + 1 < QUIET => s.quiet += 1,
                Err((_, why)) => s.no = why,
            }
        }
        News::Stands(code, r) if focus.screen == Screen::Offer(code.clone()) => match r {
            Ok(s) => {
                focus.status.clear();
                focus.stands = Some(s);
            }
            Err(why) => focus.status = why,
        },
        News::Stands(..) => {}
    }
}

pub fn seat_page(focus: &Focus, settings: &Settings) -> (String, Vec<Item>) {
    let Some(s) = &focus.seat else { return ("Play".into(), vec![button("Back", Act::Back)]) };
    let again = button("Try again", Act::Arcade(Ask::Play(s.code.clone(), s.name.clone())));
    let host = settings.share_worlds.then(|| button("Host it for friends instead", Act::Arcade(Ask::Host(s.code.clone()))));
    let (big, words, over) = match &s.said {
        _ if !s.no.is_empty() => ("", s.no.as_str(), true),
        Some(Go::Failed) => ("", "It didn't start. That's on our side, not yours.", true),
        Some(Go::Ready { .. }) => ("Going there", "", false),
        Some(Go::Waiting { place: 1 }) => ("You're next", "Every round we have room for is running. You'll go in as soon as there's a seat.", false),
        Some(Go::Waiting { .. }) => ("", "Every round we have room for is running. You'll go in as soon as there's a seat.", false),
        Some(Go::Starting) => ("Starting", "A round is being made ready. It takes a few seconds.", false),
        None => ("Finding a seat", "", false),
    };
    let big = match &s.said {
        Some(Go::Waiting { place }) if *place > 1 && !over => format!("{} ahead of you", place - 1),
        _ => big.to_string(),
    };
    let mut asks = vec![];
    if !big.is_empty() {
        asks.push(Item { label: big, kind: Kind::Big });
    }
    if !words.is_empty() {
        asks.push(note(words));
    }
    let safe = button(if over { "Back" } else { "Stop waiting" }, Act::Arcade(Ask::Stop));
    let choices = if over { std::iter::once(again).chain(host).collect() } else { host.into_iter().collect() };
    dialog(s.name.clone(), asks, safe, choices, &focus.status)
}

pub fn offer_page(focus: &Focus, code: &str) -> (String, Vec<Item>) {
    let mut asks = vec![note("The Arcade is players' games on LinuxGroove's own servers. Anyone can press Play and be in a round.")];
    let mut choices = vec![];
    match &focus.stands {
        None if focus.status.is_empty() => asks.push(note("Asking the market...")),
        None => {}
        Some(s) => {
            if !s.words.is_empty() {
                asks.push(note(s.words.clone()));
            }
            if matches!(s.state.as_str(), "offer" | "failed" | "paused") {
                asks.push(Item { label: "What you agree to".into(), kind: Kind::Head });
                asks.extend(s.say.iter().map(|l| note(l.clone())));
                choices.push(button("I agree. Offer it", Act::Arcade(Ask::Offer(code.into()))));
            }
            if matches!(s.state.as_str(), "open" | "asked" | "trying" | "failed") {
                choices.push(button("Take it out of the Arcade", Act::Arcade(Ask::Out(code.into()))));
            }
        }
    }
    dialog("The Arcade", asks, button("Back", Act::Back), choices, &focus.status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arcade_worlds_game_is_in_its_name() {
        assert_eq!(code_of("a-k7m2qx4p-3-1").as_deref(), Some("K7M2QX4P"));
        assert_eq!(code_of("a-k7m2qx4p-3").as_deref(), Some("K7M2QX4P"));
        for no in ["bedwars-2", "a-quiet-place", "a-", "a-k7m2qx4p"] {
            assert_eq!(code_of(no), None, "{no}");
        }
    }

    #[test]
    fn a_seat_is_waited_for_and_then_gone_to() {
        let (mut focus, mut acts) = (Focus::default(), Acts::default());
        focus.seat = Some(Seat { code: "K7M2QX4P".into(), name: "Sky golf".into(), ..default() });
        focus.go(Screen::Seat);
        let labels = |f: &Focus| seat_page(f, &Settings::default()).1.iter().map(|i| i.label.clone()).collect::<Vec<_>>();
        assert!(labels(&focus).contains(&"Finding a seat".to_string()));
        let said = |t: &str| Ok(serde_json::from_str::<Go>(t).unwrap());
        heard(News::Seat("K7M2QX4P".into(), said(r#"{"state":"waiting","place":3}"#)), &mut focus, &mut acts);
        assert!(labels(&focus).contains(&"2 ahead of you".to_string()));
        // a slip of the network is no answer, until it goes on
        heard(News::Seat("K7M2QX4P".into(), Err((true, "no net".into()))), &mut focus, &mut acts);
        assert!(focus.seat.as_ref().unwrap().no.is_empty());
        // another game's late answer changes nothing
        heard(News::Seat("OTHER234".into(), said(r#"{"state":"failed"}"#)), &mut focus, &mut acts);
        heard(News::Seat("K7M2QX4P".into(), said(r#"{"state":"ready","address":"wss://a/w/1","world":"a-k7m2qx4p-1-2"}"#)), &mut focus, &mut acts);
        assert_eq!(acts.0, [Act::JoinOfficialGame("wss://a/w/1".into(), "a-k7m2qx4p-1-2".into())]);
        heard(News::Seat("K7M2QX4P".into(), Err((false, "It's closed.".into()))), &mut focus, &mut acts);
        assert!(labels(&focus).contains(&"Try again".to_string()));
    }
}
