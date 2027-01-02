//! What a creation says about itself for people looking for something to
//! play: up to three genres for a game, up to three themes for anything (all
//! optional), and the facts of play, how many players it takes and how long
//! a round is. Genres and themes are fixed lists, so nobody's free-typed tag
//! turns up on a child's screen and every row can be designed. The game reads
//! them from `potluck.toml` and the market checks them, both with this crate.
//!
//! ```toml
//! themes = ["cozy", "winter"]
//!
//! [game]
//! genres = ["party", "versus"]
//! players = [2, 16]
//! minutes = 8
//! teams = true
//! pad = true
//! ```

use serde::{Deserialize, Serialize};

pub mod contact;
pub mod calendar;
pub mod covers;
pub mod products;
pub mod names;

/// How a game plays: (key, what players see).
pub const GENRES: &[(&str, &str)] = &[
    ("party", "Party"),
    ("survival", "Survival"),
    ("coop", "Co-op"),
    ("versus", "Versus"),
    ("racing", "Racing and parkour"),
    ("building", "Building and contests"),
    ("puzzle", "Puzzle"),
    ("roleplay", "Roleplay and social"),
    ("minigames", "Mini game collection"),
    ("showcase", "Creative and showcase"),
];

/// What a theme goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    Season,
    /// Comes and goes with its dates, which the market keeps.
    Holiday,
    Style,
}

/// What something feels like, or when it fits.
pub const THEMES: &[(&str, &str, Sort)] = &[
    ("winter", "Winter", Sort::Season),
    ("spring", "Spring", Sort::Season),
    ("summer", "Summer", Sort::Season),
    ("autumn", "Autumn", Sort::Season),
    ("new-year", "New Year", Sort::Holiday),
    ("lunar-new-year", "Lunar New Year", Sort::Holiday),
    ("valentines", "Valentine's Day", Sort::Holiday),
    ("easter", "Easter", Sort::Holiday),
    ("independence-day", "4th of July", Sort::Holiday),
    ("halloween", "Halloween", Sort::Holiday),
    ("diwali", "Diwali", Sort::Holiday),
    ("thanksgiving", "Thanksgiving", Sort::Holiday),
    ("hanukkah", "Hanukkah", Sort::Holiday),
    ("christmas", "Christmas", Sort::Holiday),
    ("cozy", "Cozy", Sort::Style),
    ("spooky", "Spooky", Sort::Style),
    ("cute", "Cute", Sort::Style),
    ("retro", "Retro", Sort::Style),
    ("sci-fi", "Sci-fi", Sort::Style),
    ("fantasy", "Fantasy", Sort::Style),
    ("western", "Western", Sort::Style),
    ("underwater", "Underwater", Sort::Style),
    ("space", "Space", Sort::Style),
    ("farm", "Farm", Sort::Style),
    ("transport", "Transport", Sort::Style),
];

/// Most genres, and most themes, one thing has.
pub const MOST: usize = 3;
pub const MAX_PLAYERS: u32 = 200;
pub const MAX_MINUTES: u32 = 240;

/// `[game]` in potluck.toml.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    /// The fewest and the most who can play.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub players: Option<(u32, u32)>,
    /// About how long one go takes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub teams: bool,
    /// Everything in it works on a controller; said only when it isn't so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad: Option<bool>,
    /// Players may use the free camera in it anywhere, for filming.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub film: bool,
}

impl Game {
    pub fn is_empty(&self) -> bool {
        *self == Game::default()
    }
}

pub fn genre(key: &str) -> Option<&'static str> {
    GENRES.iter().find(|g| g.0 == key).map(|g| g.1)
}

pub fn theme(key: &str) -> Option<(&'static str, Sort)> {
    THEMES.iter().find(|t| t.0 == key).map(|t| (t.1, t.2))
}

fn listed(what: &str, said: &[String], known: &[&str], problems: &mut Vec<String>) {
    if said.len() > MOST {
        problems.push(format!("pick up to {MOST} {what}s, not {}", said.len()));
    }
    for (n, s) in said.iter().enumerate() {
        if !known.contains(&s.as_str()) {
            problems.push(format!("\"{}\" isn't a {what}: pick from {}", s.chars().take(24).collect::<String>(), known.join(", ")));
        } else if said[..n].contains(s) {
            problems.push(format!("the {what} \"{s}\" is there twice"));
        }
    }
}

/// What's wrong with what a creation says about itself, in plain words.
pub fn problems(game: &Game, themes: &[String]) -> Vec<String> {
    let mut p = vec![];
    listed("genre", &game.genres, &GENRES.iter().map(|g| g.0).collect::<Vec<_>>(), &mut p);
    listed("theme", themes, &THEMES.iter().map(|t| t.0).collect::<Vec<_>>(), &mut p);
    if themes.iter().filter(|t| theme(t).is_some_and(|t| t.1 == Sort::Holiday)).count() > 1 {
        p.push("pick one holiday: a game is in one holiday's row at a time".into());
    }
    if let Some((least, most)) = game.players {
        if least == 0 || least > most || most > MAX_PLAYERS {
            p.push(format!("players is the fewest and the most who can play, like [2, 16], up to {MAX_PLAYERS}"));
        }
    }
    if game.minutes.is_some_and(|m| m == 0 || m > MAX_MINUTES) {
        p.push(format!("minutes is about how long one go takes, 1 to {MAX_MINUTES}"));
    }
    p
}

/// "1 player", "2 to 16 players".
pub fn players_text(p: (u32, u32)) -> String {
    match p {
        (1, 1) => "1 player".into(),
        (a, b) if a == b => format!("{a} players"),
        (a, b) => format!("{a} to {b} players"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Said {
        #[serde(default)]
        themes: Vec<String>,
        #[serde(default)]
        game: Game,
    }

    fn check(text: &str) -> Vec<String> {
        let s: Said = toml::from_str(text).unwrap();
        problems(&s.game, &s.themes)
    }

    #[test]
    fn a_game_says_how_it_plays_from_fixed_lists() {
        assert!(check("").is_empty(), "everything's optional");
        assert!(check("themes = ['christmas', 'cozy']\n[game]\ngenres = ['party', 'versus']\nplayers = [2, 16]\nminutes = 8\nteams = true").is_empty());
        assert!(check("themes = ['free robux']")[0].contains("isn't a theme"));
        assert!(check("[game]\ngenres = ['party', 'party']")[0].contains("twice"));
        assert!(check("[game]\ngenres = ['party', 'versus', 'coop', 'puzzle']")[0].contains("up to 3"));
        assert!(check("themes = ['christmas', 'halloween']")[0].contains("one holiday"));
        assert!(check("[game]\nplayers = [4, 2]")[0].contains("[2, 16]"));
        assert!(check("[game]\nminutes = 0")[0].contains("minutes"));
        assert_eq!(players_text((1, 1)), "1 player");
        assert_eq!(players_text((2, 16)), "2 to 16 players");
    }
}

/// The lines younger players talk in, and a pad says with one press.
pub const QUICK: &[&str] = &[
    "Hi!",
    "Over here!",
    "Follow me",
    "Wait for me",
    "Look at this!",
    "Nice build!",
    "Want to play?",
    "Thanks!",
    "Help!",
    "Yes",
    "No",
    "Be right back",
    "Bye!",
];
