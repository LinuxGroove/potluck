//! How a player's own game is doing on the market (the market's
//! `makers.rs`): a page of totals in the game, reached from its page, with
//! asking to be featured and into a jam. The dev bridge's `numbers` gives a
//! coding helper the same.

use bevy::prelude::*;
use serde::Deserialize;

use crate::settings::Settings;
use crate::share::{ShareJobs, Who};
use crate::ui::{button, note, Act, Acts, Focus, Item, Kind, Screen};

/// What the menus ask of this file (`Act::Numbers`).
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Open(String),
    /// A week in the Featured row, from now.
    Feature(String),
    /// Into a jam: the game's code, and the jam's.
    Jam(String, String),
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FromRow {
    pub title: String,
    pub shown: i64,
    pub opened: i64,
    pub played: i64,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Featured {
    pub state: String,
    pub reason: String,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Numbers {
    pub code: String,
    pub name: String,
    pub listing: String,
    pub week: i64,
    pub week_before: i64,
    pub minutes: Option<i64>,
    pub left_at_once: Option<i64>,
    pub back_next_day: Option<i64>,
    pub back_in_a_week: Option<i64>,
    pub rows: Vec<FromRow>,
    pub liked: Option<i64>,
    pub votes: i64,
    pub says: Vec<(String, i64)>,
    pub favorites: i64,
    pub favorites_week: i64,
    pub remixes: i64,
    pub worlds: i64,
    pub reports: Vec<(String, i64)>,
    pub by_video: Option<i64>,
    pub featured: Option<Featured>,
    pub jams: Vec<(String, String)>,
    pub notes: Vec<String>,
}

#[derive(Debug)]
pub enum News {
    Here(String, Result<Box<Numbers>, String>),
    /// Something asked for went in, or why not.
    Asked(String, Result<&'static str, String>),
}

pub fn acts(mut acts: ResMut<Acts>, mut focus: ResMut<Focus>, settings: Res<Settings>, shares: Res<ShareJobs>) {
    if !settings.age_asked || !acts.0.iter().any(|a| matches!(a, Act::Numbers(_))) {
        return;
    }
    let who = Who::of(&settings);
    acts.0.retain(|a| {
        let Act::Numbers(ask) = a else { return true };
        focus.status.clear();
        match ask {
            Ask::Open(code) => {
                focus.numbers = None;
                focus.fields.remove("why_feature");
                focus.go(Screen::Numbers(code.clone()));
                shares.numbers(&who, code);
            }
            Ask::Feature(code) => match focus.fields.get("why_feature").map(|w| w.trim()).filter(|w| !w.is_empty()) {
                Some(why) => shares.numbers_ask(&who, code, format!("/api/c/{code}/feature"), serde_json::json!({ "days": 0, "why": why }), "You've asked. Staff will answer on this page."),
                None => focus.status = "Say in a line why now: a new version, a holiday, an event.".into(),
            },
            Ask::Jam(code, jam) => shares.numbers_ask(&who, code, format!("/api/jams/{jam}/enter"), serde_json::json!({ "code": code }), "It's in the jam."),
        }
        false
    });
}

/// Takes what the market said; true when the page should be asked for again.
pub fn heard(news: News, focus: &mut Focus) -> Option<String> {
    let at = |focus: &Focus, code: &str| focus.screen == Screen::Numbers(code.to_string());
    match news {
        News::Here(code, r) if at(focus, &code) => match r {
            Ok(n) => focus.numbers = Some(*n),
            Err(why) => focus.status = why,
        },
        News::Asked(code, r) if at(focus, &code) => match r {
            Ok(said) => {
                focus.status = said.into();
                focus.fields.remove("why_feature");
                return Some(code);
            }
            Err(why) => focus.status = why,
        },
        _ => {}
    }
    None
}

pub fn page(focus: &Focus, code: &str) -> (String, Vec<Item>) {
    let mut v = vec![];
    let head = |t: &str| Item { label: t.into(), kind: Kind::Head };
    let Some(n) = focus.numbers.as_ref().filter(|n| n.code == code) else {
        v.push(note(if focus.status.is_empty() { "Asking the market..." } else { &focus.status }));
        v.push(button("Back", Act::Back));
        return ("How it's doing".into(), v);
    };
    for x in &n.notes {
        v.push(note(x.clone()));
    }
    v.push(head("Players"));
    v.push(note(format!("{} this week, {} the week before", n.week, n.week_before)));
    let mut said = vec![];
    let mut add = |x: Option<i64>, f: &dyn Fn(i64) -> String| said.extend(x.map(f));
    add(n.minutes, &|m| format!("{m} minutes a day each"));
    add(n.back_next_day, &|p| format!("{p}% back the next day"));
    add(n.back_in_a_week, &|p| format!("{p}% back within a week"));
    add(n.left_at_once, &|p| format!("{p}% left within a minute"));
    add(n.by_video, &|p| format!("{p} came by a video"));
    v.push(note(if said.is_empty() { "How long they play and who comes back shows once a few more have played on our servers.".into() } else { said.join("  \u{b7}  ") }));
    v.push(head("What they think"));
    let mut likes = vec![match n.liked {
        Some(p) => format!("{p}% liked it, of {} thumbs", n.votes),
        None => "Too few thumbs to say yet".into(),
    }];
    likes.push(format!("{} favorites, {} this week", n.favorites, n.favorites_week));
    if n.remixes > 0 {
        likes.push(format!("{} remixes", n.remixes));
    }
    if n.worlds > 0 {
        likes.push(format!("in {} worlds and games", n.worlds));
    }
    v.push(note(likes.join("  \u{b7}  ")));
    if !n.says.is_empty() {
        v.push(note(n.says.iter().take(4).map(|(w, x)| format!("{w} ({x})")).collect::<Vec<_>>().join("  \u{b7}  ")));
    }
    if !n.rows.is_empty() {
        v.push(head("Where they find it"));
        for r in n.rows.iter().take(4) {
            v.push(note(format!("{}: seen {}, opened {}, played {}", r.title, r.shown, r.opened, r.played)));
        }
    }
    for (jam, theme) in &n.jams {
        v.push(button(format!("Enter it in the jam: {theme}"), Act::Numbers(Ask::Jam(code.into(), jam.clone()))));
    }
    if n.listing == "listed" {
        match &n.featured {
            Some(f) if f.state == "yes" => v.push(note("It has its week in the Featured row.")),
            Some(f) if f.state == "waiting" => v.push(note("You asked for a week in the Featured row. Staff will answer here.")),
            f => {
                if let Some(f) = f {
                    v.push(note(format!("Not featured this time: {}", f.reason)));
                }
                v.push(Item { label: "Why now?".into(), kind: Kind::Field { key: "why_feature".into(), value: focus.fields.get("why_feature").cloned().unwrap_or_default() } });
                v.push(button("Ask for a week in the Featured row", Act::Numbers(Ask::Feature(code.into()))));
            }
        }
    }
    v.push(button("Back", Act::Back));
    if !focus.status.is_empty() {
        v.push(note(focus.status.clone()));
    }
    (format!("How {} is doing", n.name), v)
}

/// A full page, for the tests that lay menus out.
#[cfg(test)]
pub fn sample() -> Numbers {
    Numbers {
        code: "K7M2QX4P".into(),
        name: "Sky golf with friends".into(),
        listing: "listed".into(),
        week: 1240,
        week_before: 980,
        minutes: Some(14),
        left_at_once: Some(41),
        back_next_day: Some(22),
        back_in_a_week: Some(35),
        rows: ["Trending", "On our servers", "Racing and parkour", "Because you played something", "New"].map(|t| FromRow { title: t.into(), shown: 12000, opened: 800, played: 390 }).into(),
        liked: Some(91),
        votes: 210,
        says: vec![("Fun with friends".into(), 80), ("Great maps".into(), 44), ("Made me laugh".into(), 20), ("Hard to follow".into(), 3)],
        favorites: 310,
        favorites_week: 42,
        remixes: 12,
        worlds: 3,
        by_video: Some(120),
        jams: vec![("easter-2027".into(), "Easter 2027".into())],
        notes: vec!["Many leave within a minute. The first moments matter most: say what to do, and let them do it at once.".into()],
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_makers_numbers_say_what_there_is_to_say() {
        let mut focus = Focus::default();
        focus.go(Screen::Numbers("K7M2QX4P".into()));
        assert!(page(&focus, "K7M2QX4P").1[0].label.starts_with("Asking"));
        // another's late answer changes nothing
        assert_eq!(heard(News::Here("OTHER234".into(), Ok(Box::new(sample()))), &mut focus), None);
        assert!(focus.numbers.is_none());
        heard(News::Here("K7M2QX4P".into(), Ok(Box::new(sample()))), &mut focus);
        let text = |f: &Focus| page(f, "K7M2QX4P").1.iter().map(|i| i.label.clone()).collect::<Vec<_>>().join("\n");
        let all = text(&focus);
        assert!(all.contains("22% back the next day") && all.contains("Easter 2027") && all.contains("Ask for a week"), "{all}");
        // a new game has little to say, and says so
        focus.numbers = Some(serde_json::from_str(r#"{"code":"K7M2QX4P","name":"New","week":2,"listing":"unlisted"}"#).unwrap());
        let all = text(&focus);
        assert!(all.contains("Too few thumbs") && !all.contains("Featured"), "{all}");
        assert_eq!(heard(News::Asked("K7M2QX4P".into(), Ok("It's in the jam.")), &mut focus), Some("K7M2QX4P".into()));
    }
}
