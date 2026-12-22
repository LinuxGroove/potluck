//! Keeping a party together on a server of many worlds. A party's passes
//! all carry the same party and how many seats it needs (the market's
//! `party_pass`), so the world that takes their hellos picks one copy of the
//! game with room for all of them when the first turns up, and holds the
//! rest's seats there for `HOLD` seconds. Nobody else is sent to a held
//! seat, the copy itself hears of the hold (its round waits for them,
//! `game.coming`), and when no copy has room everyone hears the same no.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::portals::{Dest, Portal, State};

/// How long a seat waits for its player: time to answer the invite, load
/// and come through.
pub const HOLD: i64 = 45;
/// A copy says who's in it every couple of seconds: a hold's players count
/// as still coming for this long, and after it as here.
const SETTLED: i64 = 8;
/// The most seats one pass can ask for, whatever it says.
pub const MOST: usize = 8;

/// A party on its way somewhere: a number for this trip, and its size.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Party {
    pub id: String,
    pub seats: usize,
}

impl Party {
    pub fn new(id: &str, seats: usize) -> Option<Party> {
        (!id.is_empty() && id.len() <= 64 && seats > 0).then(|| Party { id: id.into(), seats: seats.min(MOST) })
    }
}

/// Seats kept for a party in one world.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Hold {
    pub party: Party,
    /// The world, by its portal's id.
    pub to: String,
    /// Unix seconds.
    pub at: i64,
    /// Who of them was sent on (in the world itself: who came), by name.
    pub who: BTreeSet<String>,
    /// The world itself has heard of it.
    #[serde(skip)]
    told: bool,
}

impl Hold {
    pub fn good(&self, now: i64) -> bool {
        now - self.at < HOLD
    }

    /// How many are still to come.
    pub fn left(&self) -> usize {
        self.party.seats.saturating_sub(self.who.len())
    }

    /// Seats to count besides the players the world last said it has.
    fn counts(&self, now: i64) -> usize {
        if now - self.at < SETTLED { self.party.seats } else { self.left() }
    }
}

/// How many this world is still holding seats for, apart from `party`'s own.
pub fn kept_from(holds: &[Hold], party: Option<&Party>, now: i64) -> usize {
    holds.iter().filter(|h| h.good(now) && Some(&h.party.id) != party.map(|p| &p.id)).map(Hold::left).sum()
}

/// Which world a portal leads to for one player, or for a whole party.
///
/// A group's portal stands for one of its worlds: for a pool of mini game
/// worlds (any member says where its round is), the fullest one still
/// filling a round, else one already waking, else one asleep to wake, else
/// the least busy (to watch a round); for other groups, the least busy open
/// world, or one asleep. Any other portal stands for itself. A party goes
/// where its first player went, and only where all of it fits.
pub fn choose(list: &[Portal], p: &Portal, holds: &[Hold], party: Option<&Party>, now: i64) -> Result<Portal, String> {
    let open = |q: &Portal| matches!(q.state, State::Open | State::Waking | State::Asleep | State::Unknown);
    let seats = party.map_or(1, |p| p.seats);
    let held = |q: &Portal| holds.iter().filter(|h| h.to == q.id && h.good(now)).map(|h| h.counts(now)).sum::<usize>();
    // while a round fills, what it takes is what counts, not the world
    let max = |q: &Portal| if q.seats > 0 && matches!(q.round.as_str(), "waiting" | "starting") { q.seats.min(q.max.max(1)) } else { q.max };
    let room = |q: &Portal| max(q) == 0 || q.players + held(q) + seats <= max(q);
    let no_room = || match party {
        Some(p) => format!("There's no room for all {} of your party just now. Try again in a minute.", p.seats),
        None => format!("{} is full just now. Try again in a minute.", p.name),
    };
    if let Some(party) = party {
        let kept = holds.iter().find(|h| h.party.id == party.id && h.good(now)).and_then(|h| list.iter().find(|q| q.id == h.to));
        if let Some(q) = kept.filter(|q| open(q) || q.state == State::Full) {
            return Ok(q.clone());
        }
    }
    let Dest::Group(g) = &p.to else {
        return if party.is_none() || room(p) { Ok(p.clone()) } else { Err(no_room()) };
    };
    let mut members: Vec<&Portal> = list.iter().filter(|q| &q.group == g && !matches!(q.to, Dest::Group(_))).collect();
    members.sort_by(|a, b| a.id.cmp(&b.id));
    let load = |q: &Portal| if q.max == 0 { 0.0 } else { (q.players + held(q)) as f32 / q.max as f32 };
    let least_busy = || members.iter().filter(|q| q.state == State::Open && room(q)).min_by(|a, b| load(a).total_cmp(&load(b)));
    let asleep = || members.iter().find(|q| q.state == State::Asleep && room(q));
    let found = if members.iter().any(|q| !q.round.is_empty()) {
        members
            .iter()
            .filter(|q| q.state == State::Open && matches!(q.round.as_str(), "waiting" | "starting") && room(q))
            .max_by(|a, b| (a.players + held(a)).cmp(&(b.players + held(b))).then_with(|| b.id.cmp(&a.id)))
            // a copy waking (or just woken, with no round yet) takes the next players
            .or_else(|| members.iter().find(|q| (q.state == State::Waking || (q.state == State::Open && q.round.is_empty())) && room(q)))
            .or_else(asleep)
            .or_else(least_busy)
    } else {
        least_busy().or_else(asleep).or_else(|| members.iter().find(|q| q.state == State::Waking && room(q)))
    };
    match found {
        Some(q) => Ok((*q).clone()),
        None if members.iter().any(|q| open(q) || q.state == State::Full) => Err(no_room()),
        None => Err(format!("None of {}'s worlds is open just now.", p.name)),
    }
}

/// Notes that one of a party is on the way to `to`, holding the others'
/// seats there from the first on (with no name, only that: the world is
/// still waking). Gives the hold when that world hasn't heard of it yet.
pub fn hold(holds: &mut Vec<Hold>, party: &Party, to: &str, name: Option<&str>, now: i64) -> Option<Hold> {
    holds.retain(|h| h.good(now));
    let who: BTreeSet<String> = name.map(|n| n.to_lowercase()).into_iter().collect();
    if let Some(h) = holds.iter_mut().find(|h| h.party.id == party.id && h.to == to) {
        h.who.extend(who);
    } else {
        holds.push(Hold { party: party.clone(), to: to.into(), at: now, who, told: false });
    }
    let h = holds.iter_mut().find(|h| h.party.id == party.id && h.to == to)?;
    (name.is_some() && !std::mem::replace(&mut h.told, true)).then(|| Hold { who: BTreeSet::new(), ..h.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(id: &str, state: State, players: usize, round: &str) -> Portal {
        Portal { id: id.into(), name: id.into(), to: Dest::Local(id.into()), group: "sw".into(), state, players, max: 12, seats: 8, round: round.into(), ..Default::default() }
    }

    fn door() -> Portal {
        Portal { id: "sw".into(), name: "Sky Wars".into(), to: Dest::Group("sw".into()), ..Default::default() }
    }

    #[test]
    fn a_party_is_never_split() {
        let party = Party::new("p1", 4).unwrap();
        // five of eight are in the fullest copy: no room for four, so the next
        let list = vec![copy("sw-1", State::Open, 5, "waiting"), copy("sw-2", State::Open, 2, "waiting"), copy("sw-3", State::Asleep, 0, "")];
        let mut holds = vec![];
        let to = choose(&list, &door(), &holds, Some(&party), 100).unwrap();
        assert_eq!(to.id, "sw-2");
        let told = hold(&mut holds, &party, &to.id, Some("Ada"), 100).expect("the copy hears of it");
        assert!(told.who.is_empty());
        // the rest follow it, even as others would rather go elsewhere
        assert_eq!(choose(&list, &door(), &holds, Some(&party), 110).unwrap().id, "sw-2");
        assert!(hold(&mut holds, &party, "sw-2", Some("Bo"), 110).is_none());
        // two and four held of eight: a second party of three doesn't fit there
        let other = Party::new("p2", 3).unwrap();
        assert_eq!(choose(&list, &door(), &holds, Some(&other), 101).unwrap().id, "sw-1");
        // a seat not taken in time is anyone's
        let full = vec![copy("sw-2", State::Open, 4, "waiting")];
        assert!(choose(&full, &door(), &holds, Some(&Party::new("p3", 3).unwrap()), 120).is_err());
        assert_eq!(choose(&full, &door(), &holds, Some(&Party::new("p3", 3).unwrap()), 100 + HOLD).unwrap().id, "sw-2");
    }

    #[test]
    fn spare_seats_are_open_to_others_and_a_full_house_wakes_another() {
        let party = Party::new("p1", 7).unwrap();
        let list = vec![copy("sw-1", State::Open, 0, "waiting"), copy("sw-2", State::Asleep, 0, "")];
        let mut holds = vec![];
        hold(&mut holds, &party, "sw-1", Some("Ada"), 100);
        // one seat of eight is left for a player on their own
        assert_eq!(choose(&list, &door(), &holds, None, 101).unwrap().id, "sw-1");
        let list = vec![copy("sw-1", State::Open, 1, "waiting"), copy("sw-2", State::Asleep, 0, "")];
        assert_eq!(choose(&list, &door(), &holds, None, 101).unwrap().id, "sw-2");
        // nothing fits: one plain no for all of them
        let list = vec![copy("sw-1", State::Open, 10, "playing"), copy("sw-2", State::Full, 12, "playing")];
        let no = |n: usize| choose(&list, &door(), &[], Party::new(&format!("q{n}"), n).as_ref(), 100);
        assert!(no(4).unwrap_err().contains("all 4 of your party"));
        assert_eq!(no(2).unwrap().id, "sw-1", "two can watch together");
    }

    #[test]
    fn the_copy_keeps_the_seats_from_others() {
        let party = Party::new("p1", 3).unwrap();
        let mut holds = vec![];
        assert!(hold(&mut holds, &party, "sw-1", None, 100).is_none(), "it's still waking");
        assert_eq!(kept_from(&holds, None, 110), 3);
        assert_eq!(kept_from(&holds, Some(&party), 110), 0);
        assert!(hold(&mut holds, &party, "sw-1", Some("Ada"), 110).is_some());
        assert_eq!(kept_from(&holds, None, 111), 2);
        assert_eq!(kept_from(&holds, None, 100 + HOLD), 0);
        assert!(Party::new("", 3).is_none() && Party::new("x", 0).is_none());
        assert_eq!(Party::new("x", 900).unwrap().seats, MOST);
    }
}
