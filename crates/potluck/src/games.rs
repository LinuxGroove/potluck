//! The Games screen: every mini game a player can get to in one list. The
//! ones on this computer, the ones other players share on the market, and
//! which of them the official servers are running now.

use serde::Deserialize;

use crate::creations::{Creation, Library, Origin};
use crate::worlds::Kept;

/// The pages across the top of Games.
pub const PAGES: &[&str] = &["All", "Official now", "On this computer", "From the market"];
pub const OFFICIAL_PAGE: usize = 1;
pub const HERE_PAGE: usize = 2;
pub const MARKET_PAGE: usize = 3;

/// A mini game another player shares on the market.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MarketGame {
    pub code: String,
    pub name: String,
    pub about: String,
    pub by: String,
}

/// A mini game the official servers are running, as the market lists it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Hosted {
    /// The pool's id on the official servers.
    pub id: String,
    pub name: String,
    pub about: String,
    /// The market code of the creation it plays, or
    pub code: String,
    /// the game's own it plays.
    pub base: String,
    pub players: u32,
    /// Where to connect, and the world to ask for there.
    pub address: String,
    pub world: String,
}

/// A mini game the schedule opens later.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Coming {
    pub game: String,
    pub starts: i64,
}

/// What the market said when Games asked.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub hosted: Vec<Hosted>,
    pub market: Vec<MarketGame>,
    pub coming: Vec<Coming>,
    /// The market's own clock, for how long until something opens.
    pub now: i64,
}

/// What the Games screen has heard from the market.
#[derive(Clone, Debug, Default)]
pub enum Heard {
    #[default]
    Asking,
    Said(Listing),
    /// It didn't answer: the screen shows what's on this computer.
    Offline,
}

/// Where to join an official game.
#[derive(Clone, Debug, PartialEq)]
pub struct Official {
    pub address: String,
    pub world: String,
    pub players: u32,
}

/// A card on the Games screen.
#[derive(Clone, Debug, Default)]
pub struct Game {
    /// What its page is opened by: the creation's id once it's here, or its
    /// market code before that.
    pub key: String,
    pub name: String,
    pub by: String,
    pub about: String,
    /// The creation's id, when it's on this computer.
    pub here: Option<String>,
    /// Its market code, when it has one.
    pub code: Option<String>,
    pub official: Option<Official>,
    /// Seconds until the official servers open it, when they're going to.
    pub opens_in: Option<i64>,
    /// Came from the market, whether or not it's here yet.
    pub from_market: bool,
    /// One of Potluck's own.
    pub ours: bool,
    /// One this player made, from their creations folder.
    pub mine: bool,
    /// When it was last played here, in seconds since 1970.
    pub played: u64,
}

impl Game {
    /// The badge over its picture, and whether it's about the official
    /// servers (drawn in another color).
    pub fn badge(&self) -> Option<(String, bool)> {
        match &self.official {
            Some(o) if o.players > 0 => Some((format!("{} PLAYING", o.players), true)),
            Some(_) => Some(("OPEN".into(), true)),
            None => self.opens_in.map(|s| (opens(s).to_uppercase(), true)).or_else(|| (self.here.is_none()).then(|| ("ON THE MARKET".into(), false))),
        }
    }

    pub fn facts(&self) -> Vec<String> {
        let mut v = vec![];
        if self.here.is_some() {
            v.push("On this computer".to_string());
        } else if self.from_market {
            v.push("From the market".into());
        }
        if self.official.is_some() {
            v.push("On the official servers".into());
        }
        v
    }
}

/// "Opens in 20 minutes", "Opens in 3 hours", "Opens in 2 days".
pub fn opens(seconds: i64) -> String {
    let s = seconds.max(0);
    let (n, unit) = if s < 3600 { ((s / 60).max(1), "minute") } else if s < 2 * 86_400 { ((s + 1800) / 3600, "hour") } else { (s / 86_400, "day") };
    format!("Opens in {n} {unit}{}", if n == 1 { "" } else { "s" })
}

/// Whether a scheduled entry called `name` is this game: the server's ids
/// don't always spell it as the creation does.
fn same(name: &str, id: &str, title: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    !name.is_empty() && (plain(name) == plain(id) || plain(name) == plain(title))
}

fn local(c: &Creation) -> Game {
    let code = c.code.clone().filter(|_| !matches!(c.origin, Origin::Base));
    Game {
        key: c.id.clone(),
        name: c.manifest.name.clone(),
        by: c.manifest.by.clone(),
        about: c.manifest.about.clone(),
        here: Some(c.id.clone()),
        from_market: matches!(c.origin, Origin::Code(_) | Origin::Friend(_)),
        ours: matches!(c.origin, Origin::Base),
        mine: matches!(c.origin, Origin::Mine),
        code,
        ..Default::default()
    }
}

/// The name a game's saved world is kept under: its market code when it came
/// from the market (the id can differ from one time to the next), else its id.
pub fn world_key(c: &Creation) -> String {
    match (&c.origin, &c.code) {
        (Origin::Code(_) | Origin::Friend(_), Some(code)) => code.clone(),
        _ => c.id.clone(),
    }
}

/// Every game there is to show, in the order they're shown: ones with people
/// in them, then the ones played lately, then by name.
pub fn all(lib: &Library, worlds: &[Kept], heard: &Heard) -> Vec<Game> {
    let mut games: Vec<Game> = lib.list.values().filter(|c| lib.is_minigame(&c.id)).map(local).collect();
    for g in &mut games {
        let key = lib.list.get(&g.key).map(world_key);
        g.played = worlds.iter().filter(|w| w.minigame.is_some() && w.minigame == key).map(|w| w.played).max().unwrap_or(0);
    }
    if let Heard::Said(l) = heard {
        for m in &l.market {
            if games.iter().any(|g| g.code.as_deref() == Some(m.code.as_str())) {
                continue;
            }
            games.push(Game { key: m.code.clone(), name: m.name.clone(), by: m.by.clone(), about: m.about.clone(), code: Some(m.code.clone()), from_market: true, ..Default::default() });
        }
        // what the official servers run is the market's word, so games can
        // rotate in that this computer hasn't got
        for h in &l.hosted {
            let official = Some(Official { address: h.address.clone(), world: h.world.clone(), players: h.players });
            let mine = games.iter_mut().find(|g| if h.code.is_empty() { g.ours && g.key == h.base } else { g.code.as_deref() == Some(h.code.as_str()) });
            match mine {
                Some(g) => g.official = official,
                None => {
                    let code = Some(h.code.clone()).filter(|c| !c.is_empty());
                    games.push(Game { key: code.clone().unwrap_or_else(|| format!("hosted:{}", h.id)), name: h.name.clone(), about: h.about.clone(), from_market: code.is_some(), code, official, ..Default::default() });
                }
            }
        }
        for g in &mut games {
            if g.ours && g.official.is_none() {
                g.opens_in = l.coming.iter().filter(|c| same(&c.game, &g.key, &g.name)).map(|c| c.starts - l.now).filter(|s| *s > 0).min();
            }
        }
    }
    games.sort_by(|a, b| {
        let people = |g: &Game| g.official.as_ref().map_or(0, |o| o.players);
        people(b).cmp(&people(a)).then(b.played.cmp(&a.played)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    games
}

/// The games on one page that match what's typed in the search.
pub fn page(games: Vec<Game>, page: usize, search: &str) -> Vec<Game> {
    let typed = search.trim().to_lowercase();
    games
        .into_iter()
        .filter(|g| match page {
            OFFICIAL_PAGE => g.official.is_some(),
            HERE_PAGE => g.here.is_some(),
            MARKET_PAGE => g.from_market,
            _ => true,
        })
        .filter(|g| typed.is_empty() || g.name.to_lowercase().contains(&typed) || g.by.to_lowercase().contains(&typed))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Library {
        let mut lib = Library::default();
        for id in crate::creations::ON_REQUEST {
            lib.list.insert(id.to_string(), crate::creations::base_creation(id).unwrap());
        }
        lib
    }

    #[test]
    fn what_the_official_servers_run_is_the_markets_word() {
        let lib = lib();
        let hosted = |id: &str, base: &str, code: &str, players| Hosted { id: id.into(), name: "Sky Race".into(), base: base.into(), code: code.into(), players, address: format!("wss://pot.example.org/w/{id}"), world: id.into(), about: String::new() };
        let heard = Heard::Said(Listing {
            // a pool named its own way, and a game this computer has never had
            hosted: vec![hosted("traps", "trapsmith", "", 5), hosted("race", "", "WXYZ6789", 0)],
            market: vec![MarketGame { code: "ABCD1234".into(), name: "Lantern Tag".into(), by: "mossfern".into(), about: String::new() }],
            coming: vec![Coming { game: "bedwars".into(), starts: 7200 }],
            now: 0,
        });
        let games = all(&lib, &[], &heard);
        assert_eq!(games[0].key, "trapsmith");
        assert_eq!(games[0].official, Some(Official { address: "wss://pot.example.org/w/traps".into(), world: "traps".into(), players: 5 }));
        let find = |k: &str| games.iter().find(|g| g.key == k).unwrap().clone();
        assert_eq!(find("WXYZ6789").official.map(|o| o.world), Some("race".into()), "rotated in");
        assert_eq!(find("bedwars").badge(), Some(("OPENS IN 2 HOURS".into(), true)));
        assert_eq!(find("ABCD1234").badge(), Some(("ON THE MARKET".into(), false)));
        assert_eq!(page(games.clone(), OFFICIAL_PAGE, "").len(), 2);
        assert_eq!(page(games.clone(), MARKET_PAGE, "").len(), 2);
        assert_eq!(page(games.clone(), 0, "moss").len(), 1, "search by maker");
        assert!(page(games, HERE_PAGE, "").iter().all(|g| g.here.is_some()));
    }

    #[test]
    fn offline_shows_what_is_here() {
        let games = all(&lib(), &[], &Heard::Offline);
        assert_eq!(games.len(), crate::creations::ON_REQUEST.len());
        assert!(games.iter().all(|g| g.here.is_some() && g.badge().is_none()));
    }
}
