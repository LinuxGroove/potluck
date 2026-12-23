//! Who's here now: where each player is, for the friends they let see it,
//! and the parties they make for an evening. Kept in memory only, as it's
//! nobody's business tomorrow. A game asks `/api/live` and the answer waits
//! until something changed for that player (or half a minute), so an invite
//! arrives at once with no socket kept open for it.
//!
//! What a player hides is left out here, never sent with a word that it's
//! hidden: someone hidden and someone offline are the same in every answer.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Notify;

use crate::db::{self, now, Account};
use crate::friends::are_friends;
use crate::limits::Doing;
use crate::market::{fail, App, Fail, R};
use crate::privacy::{self, Friends, Joins, Privacy};
use crate::sql::{params, Connection, OptionalExtension};

pub const SCHEMA: &str = r#"
-- friends someone keeps closer than the rest: nobody is told
CREATE TABLE IF NOT EXISTS close_friends (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    friend TEXT NOT NULL REFERENCES accounts(user_id),
    PRIMARY KEY (account, friend)
);
-- friends who see someone as offline, always
CREATE TABLE IF NOT EXISTS hidden_from (
    account TEXT NOT NULL REFERENCES accounts(user_id),
    friend TEXT NOT NULL REFERENCES accounts(user_id),
    since BIGINT NOT NULL,
    PRIMARY KEY (account, friend)
);
-- when each player was last on, for those who let friends see it
CREATE TABLE IF NOT EXISTS last_on (
    account TEXT PRIMARY KEY REFERENCES accounts(user_id),
    at BIGINT NOT NULL
);
"#;

/// Somebody's here this long after their game last asked.
const HERE_FOR: i64 = 90;
/// The longest an answer waits for news, under what proxies cut off.
pub const WAIT: u64 = 25;
/// Someone whose game went quiet keeps their place in the party this long.
const SEAT_KEPT: i64 = 120;
/// And a party with nobody on, this long.
const EMPTY_KEPT: i64 = 600;
/// An invite to a party, and asking to join someone, are good this long.
const INVITE_FOR: i64 = 600;
const ASK_FOR: i64 = 60;
/// How long everyone has to say no before the party goes.
pub const LEAVING_IN: i64 = 10;
/// After this a trip is over: `Join the party` asks where it is instead.
const TRIP_FOR: i64 = 300;
/// The most in a party: it fits a game hosted at home too.
pub const MOST: usize = 8;
const LINES: usize = 30;

/// Where a player is, as their game says it: checked against what the
/// market knows before anyone hears a word of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// "official", "server" (a listed one), "home" (a world shared from
    /// home) or "" (a world of their own, or the menus).
    pub kind: String,
    pub address: String,
    /// The game or world there, by its id.
    pub world: String,
    /// A world shared from home's code.
    pub code: String,
}

/// The same place as the market knows it, so nothing a game made up is shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Seen {
    #[serde(flatten)]
    pub place: Place,
    pub name: String,
    /// The game's key in Discover, for "3 friends are in".
    pub key: String,
    pub all_ages: bool,
    /// How many one round or world takes (0: not known).
    pub max: i64,
    /// Rounds are copies: a party always gets one with room for it.
    pub rounds: bool,
}

#[derive(Clone, Debug)]
struct Here {
    at: i64,
    place: Option<Seen>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Member {
    #[serde(skip)]
    pub user: String,
    pub handle: String,
    pub name: String,
    pub young: bool,
    /// Playing now; false while their game is away.
    pub on: bool,
}

/// Where the party is going.
#[derive(Clone, Debug, Serialize)]
pub struct Trip {
    pub id: u64,
    pub to: Seen,
    /// Whose idea, by name.
    pub by: String,
    #[serde(skip)]
    from: String,
    pub at: i64,
    #[serde(skip)]
    stays: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Said {
    pub n: u64,
    pub handle: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Party {
    pub id: u64,
    /// The longest here first: the leader is `leader`.
    pub members: Vec<Member>,
    pub leader: String,
    /// Members may invite their own friends.
    pub open: bool,
    invited: BTreeMap<String, (String, i64)>,
    trip: Option<Trip>,
    lines: VecDeque<Said>,
    said: u64,
    /// Who said something in the last few seconds.
    rate: Vec<(String, i64)>,
    /// When the last of them was on.
    on: i64,
}

impl Party {
    fn has(&self, who: &str) -> bool {
        self.members.iter().any(|m| m.user == who)
    }

    /// Someone in it is under 13: quick lines only, and only all-ages games.
    fn young(&self) -> bool {
        self.members.iter().any(|m| m.young)
    }

    fn going(&self, who: &str) -> Option<&Trip> {
        self.trip.as_ref().filter(|t| t.at > now() - TRIP_FOR && !t.stays.contains(who))
    }

    /// How many are on the trip.
    fn seats(&self) -> usize {
        self.members.iter().filter(|m| self.trip.as_ref().is_none_or(|t| !t.stays.contains(&m.user))).count()
    }
}

#[derive(Default)]
struct State {
    here: HashMap<String, Here>,
    parties: BTreeMap<u64, Party>,
    /// Each player's news count, and what wakes their waiting question.
    news: HashMap<String, (u64, Arc<Notify>)>,
    /// Asks to join someone: (who asks, whom) and when; and answered yes.
    asks: BTreeMap<(String, String), i64>,
    let_in: BTreeMap<(String, String), i64>,
    next: u64,
}

impl State {
    fn wake(&mut self, who: &str) {
        let n = self.news.entry(who.to_string()).or_default();
        n.0 += 1;
        n.1.notify_waiters();
    }

    fn wake_party(&mut self, id: u64) {
        let who: Vec<String> = self.parties.get(&id).map(|p| p.members.iter().map(|m| m.user.clone()).collect()).unwrap_or_default();
        who.iter().for_each(|w| self.wake(w));
    }

    fn party_of(&self, who: &str) -> Option<u64> {
        self.parties.values().find(|p| p.has(who)).map(|p| p.id)
    }

    /// Takes someone out of their party, hands on the lead, and ends it
    /// when one is left.
    fn leave(&mut self, who: &str) {
        let Some(id) = self.party_of(who) else { return };
        self.wake_party(id);
        let Some(p) = self.parties.get_mut(&id) else { return };
        p.members.retain(|m| m.user != who);
        if p.leader == who {
            p.leader = p.members.iter().find(|m| m.on).or(p.members.first()).map(|m| m.user.clone()).unwrap_or_default();
        }
        if p.members.len() < 2 && p.invited.is_empty() || p.members.is_empty() {
            let told: Vec<String> = p.invited.keys().cloned().collect();
            self.parties.remove(&id);
            told.iter().for_each(|w| self.wake(w));
        }
    }

    /// Lets go of whoever has been away too long, and of old invites.
    fn tidy(&mut self) {
        let t = now();
        let gone: Vec<String> = self.here.iter().filter(|(_, h)| h.at <= t - SEAT_KEPT.max(HERE_FOR)).map(|(w, _)| w.clone()).collect();
        let mut changed = vec![];
        let mut out = vec![];
        for p in self.parties.values_mut() {
            for m in &mut p.members {
                let on = self.here.get(&m.user).is_some_and(|h| h.at > t - HERE_FOR);
                if m.on != on {
                    m.on = on;
                    changed.push(p.id);
                }
            }
            let any = p.members.iter().any(|m| m.on);
            if any {
                p.on = t;
                out.extend(p.members.iter().filter(|m| self.here.get(&m.user).is_none_or(|h| h.at <= t - SEAT_KEPT)).map(|m| m.user.clone()));
            }
            let had = p.invited.len();
            p.invited.retain(|_, (_, at)| *at > t - INVITE_FOR);
            if p.invited.len() != had {
                changed.push(p.id);
            }
        }
        for w in out {
            self.leave(&w);
        }
        changed.iter().for_each(|id| self.wake_party(*id));
        // alone with nobody left to answer, or empty for too long
        self.parties.retain(|_, p| p.on > t - EMPTY_KEPT && (p.members.len() > 1 || !p.invited.is_empty() || p.on > t - INVITE_FOR));
        for w in gone {
            self.here.remove(&w);
        }
        self.asks.retain(|_, at| *at > t - ASK_FOR);
        self.let_in.retain(|_, at| *at > t - ASK_FOR);
        if self.news.len() > 20_000 {
            let here = &self.here;
            self.news.retain(|w, n| here.contains_key(w) || Arc::strong_count(&n.1) > 1);
        }
    }
}

#[derive(Default)]
pub struct Live(Mutex<State>);

/// A game's question: what it knows already, and where its player is.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Ask {
    /// The count from the last answer: the next waits until there's more.
    pub seen: Option<u64>,
    /// Left out, or null, in the menus.
    pub place: Option<Place>,
}

/// What's asked of a party, all through one door.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Do {
    Invite { handle: String },
    /// An invite answered: whose, by handle.
    Answer { from: String, yes: bool },
    Leave,
    Remove { handle: String },
    Lead { handle: String },
    /// Whether members may invite.
    Open { on: bool },
    /// Everyone goes there.
    Go { place: Place },
    /// Not coming along this time, or coming after all.
    Stay { on: bool },
    Say { text: String },
}

/// What one friend may see of another.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Sight {
    online: bool,
    playing: bool,
    last_on: bool,
    join: bool,
    /// Joining is asked about first.
    ask: bool,
    invite: bool,
}

fn sight(p: &Privacy, close: bool, hidden: bool) -> Sight {
    if hidden {
        return Sight::default();
    }
    let ok = |f: Friends| match f {
        Friends::All => true,
        Friends::Close => close,
        Friends::Nobody => false,
    };
    let online = !p.offline && ok(p.online);
    // nobody can join a game they aren't allowed to see
    let playing = online && ok(p.playing);
    let join = playing && matches!(p.join, Joins::All | Joins::Ask) || playing && p.join == Joins::Close && close;
    Sight { online, playing, last_on: ok(p.last_on), join, ask: join && p.join == Joins::Ask && !close, invite: ok(p.invite) }
}

/// What `viewer` may see of `of`, friends already.
fn sight_of(db: &Connection, of: &Account, viewer: &str) -> R<Sight> {
    let close = db.prepare_cached("SELECT 1 FROM close_friends WHERE account = ?1 AND friend = ?2")?.exists(params![of.user_id, viewer])?;
    let hidden = db.prepare_cached("SELECT 1 FROM hidden_from WHERE account = ?1 AND friend = ?2")?.exists(params![of.user_id, viewer])?;
    let mut p = privacy::of(db, of)?;
    // a video creator playing incognito is offline to everyone
    p.offline |= crate::video::mask_of(db, &of.user_id)?.is_some();
    Ok(sight(&p, close, hidden))
}

pub fn host_of(address: &str) -> String {
    let a = address.trim().to_ascii_lowercase();
    let a = a.split_once("://").map_or(a.as_str(), |(_, r)| r);
    a.split(['/', ':', '#']).next().unwrap_or("").to_string()
}

/// Whether a world is a pool, or one of its copies (`bedwars-2`).
fn copy_of(world: &str, pool: &str) -> bool {
    !pool.is_empty() && (world == pool || world.strip_prefix(pool).and_then(|r| r.strip_prefix('-')).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
}

/// The one thing said for every join that can't happen, whatever the reason.
fn no_join<T>() -> R<T> {
    fail(409, "Can't join right now")
}

impl App {
    /// A place as the market knows it. A place it doesn't know is nowhere.
    pub async fn place(&self, me: &Account, p: &Place) -> Option<Seen> {
        let clip = |s: &str| s.trim().chars().filter(|c| !c.is_control()).take(200).collect::<String>();
        let mut place = Place { kind: clip(&p.kind), address: clip(&p.address), world: clip(&p.world), code: crate::codes::clean(&p.code) };
        // a game only knows an address: ours are told by their host
        if place.kind == "server" && !self.cfg.official.is_empty() && host_of(&place.address) == host_of(&self.cfg.official) {
            place.kind = "official".into();
        }
        // a player's game in the Arcade runs on a machine of its own
        if place.kind == "server" && place.world.starts_with("a-") {
            let now = crate::api::live(self, false).await;
            if now.pools.iter().any(|g| g["arcade"] == true && copy_of(&place.world, g["id"].as_str().unwrap_or("")) && host_of(g["address"].as_str().unwrap_or("")) == host_of(&place.address)) {
                place.kind = "official".into();
            }
        }
        match place.kind.as_str() {
            "official" => {
                let now = crate::api::live(self, false).await;
                let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
                if let Some(g) = now.pools.iter().find(|g| copy_of(&place.world, g["id"].as_str().unwrap_or(""))) {
                    let key = if text(g, "code").is_empty() { format!("base:{}", text(g, "base")) } else { text(g, "code") };
                    // one door for everyone, so the seats are held in one place
                    // (a player's game isn't behind the Lobby's)
                    let address = if self.cfg.official.is_empty() || g["arcade"] == true { text(g, "address") } else { self.cfg.official.clone() };
                    let world = text(g, "id");
                    return Some(Seen { place: Place { address, world, code: String::new(), ..place }, name: text(g, "name"), key, all_ages: g["all_ages"] == true, max: g["each"].as_i64().unwrap_or(0), rounds: true });
                }
                let w = now.worlds.iter().find(|w| w["id"] == place.world.as_str() || (place.world.is_empty() && w["address"] == self.cfg.official.as_str()));
                match w {
                    Some(w) => Some(Seen { place: Place { address: self.cfg.official.clone(), code: String::new(), ..place }, name: text(w, "name"), key: format!("world:{}", text(w, "id")), all_ages: w["all_ages"] == true, max: w["max"].as_i64().unwrap_or(0), rounds: false }),
                    None if place.world.is_empty() && !self.cfg.official.is_empty() => {
                        Some(Seen { place: Place { address: self.cfg.official.clone(), ..place }, name: self.cfg.official_name.clone(), key: String::new(), all_ages: true, max: 0, rounds: false })
                    }
                    None => None,
                }
            }
            "server" => {
                let s = self.listed_servers().ok()?.into_iter().find(|s| s.address.trim_end_matches('/') == place.address.trim_end_matches('/'))?;
                Some(Seen { name: s.name.clone(), key: String::new(), all_ages: s.all_ages, max: s.max_players, rounds: false, place: Place { code: String::new(), ..place } })
            }
            "home" => {
                let db = self.db();
                let (name, host): (String, String) = db.query_row("SELECT w.name, a.name FROM worlds w JOIN accounts a ON a.user_id = w.owner WHERE w.code = ?1 AND (w.owner = ?2 OR w.beat > ?3)", params![place.code, me.user_id, now() - crate::worlds::LIVE_FOR], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok()??;
                Some(Seen { name: format!("{name}, {host}'s world"), key: String::new(), all_ages: true, max: 0, rounds: false, place: Place { address: String::new(), world: String::new(), ..place } })
            }
            _ => None,
        }
    }

    /// Notes that a player is here and where, and tells the friends who may
    /// see it when that changed.
    fn here(&self, me: &Account, place: Option<Seen>) -> R<()> {
        let changed = {
            let mut s = self.live.0.lock().unwrap();
            let had = s.here.insert(me.user_id.clone(), Here { at: now(), place: place.clone() });
            s.tidy();
            had.is_none_or(|h| h.place != place || h.at <= now() - HERE_FOR)
        };
        if !changed {
            return Ok(());
        }
        let db = self.db();
        let p = privacy::of(&db, me)?;
        if !p.offline {
            db.execute("INSERT INTO last_on (account, at) VALUES (?1, ?2) ON CONFLICT (account) DO UPDATE SET at = excluded.at", params![me.user_id, now()])?;
        }
        self.wake_friends(&db, &me.user_id)
    }

    fn wake_friends(&self, db: &Connection, who: &str) -> R<()> {
        let mut st = db.prepare_cached("SELECT b FROM friends WHERE a = ?1")?;
        let friends: Vec<String> = st.query_map([who], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut s = self.live.0.lock().unwrap();
        for f in friends.iter().filter(|f| s.here.contains_key(*f)).cloned().collect::<Vec<_>>() {
            s.wake(&f);
        }
        Ok(())
    }

    /// The game is closing, or its player signed out.
    pub fn gone(&self, me: &Account) -> R<()> {
        {
            let mut s = self.live.0.lock().unwrap();
            if let Some(h) = s.here.get_mut(&me.user_id) {
                // away, but a place in a party is kept a while
                h.at = now() - HERE_FOR;
                h.place = None;
            }
            s.tidy();
        }
        let db = self.db();
        self.wake_friends(&db, &me.user_id)
    }

    /// Everything that's news to one player: their friends as each lets
    /// them see, their party, invites and people asking to join them.
    pub fn view(&self, me: &Account) -> R<Value> {
        let (rev, party, invites, asks, let_in, here) = {
            let mut s = self.live.0.lock().unwrap();
            s.tidy();
            let rev = s.news.get(&me.user_id).map_or(0, |n| n.0);
            let party = s.party_of(&me.user_id).and_then(|id| s.parties.get(&id).cloned());
            let invites: Vec<(Party, String)> = s.parties.values().filter_map(|p| p.invited.get(&me.user_id).map(|i| (p.clone(), i.0.clone()))).collect();
            let asks: Vec<String> = s.asks.keys().filter(|k| k.1 == me.user_id).map(|k| k.0.clone()).collect();
            let let_in: Vec<(String, Option<Seen>)> = s.let_in.keys().filter(|k| k.0 == me.user_id).map(|k| (k.1.clone(), s.here.get(&k.1).and_then(|h| h.place.clone()))).collect();
            let here: HashMap<String, Here> = s.here.iter().filter(|(_, h)| h.at > now() - HERE_FOR).map(|(k, v)| (k.clone(), v.clone())).collect();
            (rev, party, invites, asks, let_in, here)
        };
        let db = self.db();
        let mut friends = vec![];
        {
            let mut st = db.prepare_cached("SELECT f.b, (SELECT at FROM last_on l WHERE l.account = f.b), (SELECT 1 FROM close_friends c WHERE c.account = ?1 AND c.friend = f.b), (SELECT since FROM hidden_from h WHERE h.account = ?1 AND h.friend = f.b), (SELECT since FROM hidden_from h WHERE h.account = f.b AND h.friend = ?1) FROM friends f WHERE f.a = ?1 LIMIT 500")?;
            #[allow(clippy::type_complexity)]
            let rows: Vec<(String, Option<i64>, Option<i64>, Option<i64>, Option<i64>)> = st.query_map([&me.user_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;
            for (id, last, close, hid, since) in rows {
                let Some(f) = db::account(&db, &id)?.filter(|f| !f.banned) else { continue };
                let see = sight_of(&db, &f, &me.user_id)?;
                let at = here.get(&id);
                let on = see.online && at.is_some();
                let place = at.and_then(|h| h.place.as_ref()).filter(|_| on && see.playing);
                // someone who hides from this player still has a last time,
                // the one it was when they began to
                let shows_last = privacy::of(&db, &f)?.last_on != Friends::Nobody && (see.last_on || since.is_some());
                let last = last.filter(|_| !on && shows_last).map(|l| since.map_or(l, |s| l.min(s)));
                friends.push(json!({
                    "handle": f.handle, "name": f.name, "on": on, "last_on": last,
                    "in": place.map(|p| json!({ "name": p.name, "key": p.key })),
                    "join": place.is_some_and(|p| see.join && (!me.young || p.all_ages)), "ask": see.ask,
                    "close": close.is_some(), "hidden": hid.is_some(),
                }));
            }
        }
        let names = |ids: &[String]| -> R<Vec<Value>> {
            let mut v = vec![];
            for id in ids {
                if let Some(a) = db::account(&db, id)? {
                    v.push(json!({ "handle": a.handle, "name": a.name }));
                }
            }
            Ok(v)
        };
        let mut asked = vec![];
        for (p, by) in &invites {
            let Some(by) = db::account(&db, by)? else { continue };
            let mut blocked = vec![];
            for m in &p.members {
                if db.prepare_cached("SELECT 1 FROM blocks WHERE account = ?1 AND blocked = ?2")?.exists(params![me.user_id, m.user])? {
                    blocked.push(m.name.clone());
                }
            }
            asked.push(json!({ "from": by.handle, "name": by.name, "in": p.members.iter().map(|m| m.name.clone()).collect::<Vec<_>>(), "blocked": blocked }));
        }
        let mut came = vec![];
        for (id, place) in let_in {
            if let (Some(a), Some(p)) = (db::account(&db, &id)?, place) {
                came.push(json!({ "handle": a.handle, "name": a.name, "place": p.place }));
            }
        }
        Ok(json!({
            "seen": rev,
            "friends": friends,
            "party": party.map(|p| json!({
                "members": p.members, "leader": p.members.iter().find(|m| m.user == p.leader).map(|m| m.handle.clone()), "leads": p.leader == me.user_id,
                "open": p.open, "young": p.young(), "invited": names(&p.invited.keys().cloned().collect::<Vec<_>>()).unwrap_or_default(),
                "trip": p.trip.as_ref().filter(|t| t.at > now() - TRIP_FOR).map(|t| json!({ "id": t.id, "to": t.to, "by": t.by, "mine": t.from == me.user_id, "in": (t.at + LEAVING_IN - now()).max(0), "stays": t.stays.contains(&me.user_id) })),
                "lines": p.lines,
            })),
            "invites": asked,
            "asks": names(&asks)?,
            "let_in": came,
            // the name they play under, when they're incognito
            "mask": crate::video::mask_of(&db, &me.user_id)?,
        }))
    }

    /// Answers when there's news past what the game has seen, or after
    /// `WAIT` seconds.
    pub async fn wait_for_news(&self, me: &Account, seen: Option<u64>) {
        let Some(seen) = seen else { return };
        let bell = {
            let mut s = self.live.0.lock().unwrap();
            let n = s.news.entry(me.user_id.clone()).or_default();
            if n.0 != seen {
                return;
            }
            n.1.clone()
        };
        let rung = bell.notified();
        tokio::pin!(rung);
        // listening before looking again, so nothing falls between
        rung.as_mut().enable();
        if self.live.0.lock().unwrap().news.get(&me.user_id).is_some_and(|n| n.0 != seen) {
            return;
        }
        let _ = tokio::time::timeout(std::time::Duration::from_secs(WAIT), rung).await;
    }

    pub async fn live(&self, me: &Account, ask: &Ask) -> R<Value> {
        if me.banned {
            return fail(403, "this account can't go online");
        }
        let place = self.place(me, &ask.place.clone().unwrap_or_default()).await;
        self.here(me, place)?;
        self.wait_for_news(me, ask.seen).await;
        self.view(me)
    }

    fn friend(&self, db: &Connection, me: &Account, handle: &str) -> R<Account> {
        let f = db::account_by_handle(db, handle.trim_start_matches('@'))?.filter(|f| !f.banned).ok_or(Fail { status: 404, message: "nobody has that name on the market".into() })?;
        if !are_friends(db, &me.user_id, &f.user_id)? {
            return fail(403, "that works with your friends");
        }
        Ok(f)
    }

    /// Keeps a friend closer than the rest, or not: they aren't told.
    pub fn set_close(&self, me: &Account, handle: &str, on: bool) -> R<()> {
        let db = self.db();
        let f = self.friend(&db, me, handle)?;
        if on {
            db.execute("INSERT INTO close_friends (account, friend) VALUES (?1, ?2) ON CONFLICT DO NOTHING", params![me.user_id, f.user_id])?;
        } else {
            db.execute("DELETE FROM close_friends WHERE account = ?1 AND friend = ?2", params![me.user_id, f.user_id])?;
        }
        self.privacy_changed(&db, me)
    }

    /// One friend sees this player as offline, or not any more.
    pub fn set_hidden(&self, me: &Account, handle: &str, on: bool) -> R<()> {
        let db = self.db();
        let f = self.friend(&db, me, handle)?;
        if on {
            db.execute("INSERT INTO hidden_from (account, friend, since) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![me.user_id, f.user_id, now()])?;
        } else {
            db.execute("DELETE FROM hidden_from WHERE account = ?1 AND friend = ?2", params![me.user_id, f.user_id])?;
        }
        self.privacy_changed(&db, me)
    }

    /// What friends may see changed: they hear at once, and so does this
    /// player's own list.
    pub fn privacy_changed(&self, db: &Connection, me: &Account) -> R<()> {
        self.live.0.lock().unwrap().wake(&me.user_id);
        self.wake_friends(db, &me.user_id)
    }

    /// The same, when what changed isn't in the privacy settings.
    pub fn sight_changed(&self, me: &Account) -> R<()> {
        let db = self.db();
        self.privacy_changed(&db, me)
    }

    /// Something of this player's own changed: their game hears it.
    pub fn nudge(&self, user: &str) {
        self.live.0.lock().unwrap().wake(user);
    }

    /// Going where a friend is: the way there, or `asked` when they want to
    /// be asked first. Every no is the same no.
    pub fn join_friend(&self, me: &Account, handle: &str) -> R<Value> {
        let db = self.db();
        let Ok(f) = self.friend(&db, me, handle) else { return no_join() };
        let see = sight_of(&db, &f, &me.user_id)?;
        let mut s = self.live.0.lock().unwrap();
        let place = s.here.get(&f.user_id).filter(|h| h.at > now() - HERE_FOR).and_then(|h| h.place.clone());
        let Some(place) = place.filter(|p| see.join && (!me.young || p.all_ages)) else { return no_join() };
        let key = (me.user_id.clone(), f.user_id.clone());
        if see.ask && s.let_in.remove(&key).is_none() {
            // asking again while the first is waiting isn't more asking
            if s.asks.insert(key, now()).is_none() {
                drop(s);
                if let Err(e) = crate::limits::take(&db, me, Doing::Invite, &format!("join:{}", f.user_id)) {
                    self.live.0.lock().unwrap().asks.remove(&(me.user_id.clone(), f.user_id.clone()));
                    return Err(if e.status == 429 { Fail { message: format!("You asked {} not long ago. Give it a little while.", f.name), ..e } } else { e });
                }
                self.live.0.lock().unwrap().wake(&f.user_id);
            }
            return Ok(json!({ "asked": f.name }));
        }
        Ok(json!({ "place": place.place }))
    }

    /// Answers someone who asked to join. A no says nothing to them.
    pub fn let_join(&self, me: &Account, handle: &str, yes: bool) -> R<()> {
        let db = self.db();
        let f = self.friend(&db, me, handle)?;
        let mut s = self.live.0.lock().unwrap();
        let key = (f.user_id.clone(), me.user_id.clone());
        if s.asks.remove(&key).is_some() && yes {
            // welcome once, they may ask again any time
            db.execute("DELETE FROM doings WHERE account = ?1 AND target = ?2", params![f.user_id, format!("join:{}", me.user_id)])?;
            s.let_in.insert(key, now());
            s.wake(&f.user_id);
        }
        s.wake(&me.user_id);
        Ok(())
    }

    /// Whether everyone in a party with younger players in it knows each
    /// other: each a friend of each, which a parent agreed to.
    fn all_friends(&self, db: &Connection, who: &[(String, bool)]) -> R<bool> {
        if !who.iter().any(|w| w.1) {
            return Ok(true);
        }
        for (i, (a, _)) in who.iter().enumerate() {
            for (b, _) in &who[i + 1..] {
                if !are_friends(db, a, b)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    pub async fn party(&self, me: &Account, what: Do) -> R<Value> {
        if me.banned {
            return fail(403, "this account can't be in a party");
        }
        let mut answer = json!({});
        match what {
            Do::Invite { handle } => self.party_invite(me, &handle)?,
            Do::Answer { from, yes } => self.party_answer(me, &from, yes)?,
            Do::Leave => {
                let mut s = self.live.0.lock().unwrap();
                s.leave(&me.user_id);
                s.wake(&me.user_id);
            }
            Do::Remove { handle } => self.lead(me, |s, id| {
                let Some(m) = s.parties[&id].members.iter().find(|m| m.handle.eq_ignore_ascii_case(&handle)).map(|m| m.user.clone()).filter(|m| *m != me.user_id) else { return fail(404, "they aren't in your party") };
                s.leave(&m);
                s.wake(&m);
                Ok(())
            })?,
            Do::Lead { handle } => self.lead(me, |s, id| {
                let p = s.parties.get_mut(&id).expect("the leader's party");
                let Some(m) = p.members.iter().find(|m| m.handle.eq_ignore_ascii_case(&handle)) else { return fail(404, "they aren't in your party") };
                p.leader = m.user.clone();
                Ok(())
            })?,
            Do::Open { on } => self.lead(me, |s, id| {
                s.parties.get_mut(&id).expect("the leader's party").open = on;
                Ok(())
            })?,
            Do::Go { place } => answer = self.party_go(me, &place).await?,
            Do::Stay { on } => {
                let mut s = self.live.0.lock().unwrap();
                let Some(id) = s.party_of(&me.user_id) else { return fail(409, "you aren't in a party") };
                if let Some(t) = s.parties.get_mut(&id).and_then(|p| p.trip.as_mut()) {
                    if on {
                        t.stays.insert(me.user_id.clone());
                    } else {
                        t.stays.remove(&me.user_id);
                    }
                }
                s.wake_party(id);
            }
            Do::Say { text } => {
                let text: String = text.trim().chars().filter(|c| !c.is_control()).take(160).collect();
                let mut s = self.live.0.lock().unwrap();
                let Some(id) = s.party_of(&me.user_id) else { return fail(409, "you aren't in a party") };
                let p = s.parties.get_mut(&id).expect("their party");
                if p.young() && !potluck_catalog::QUICK.contains(&text.as_str()) {
                    return fail(400, "Someone in this party is under 13, so it talks in quick lines.");
                }
                if text.is_empty() {
                    return Ok(json!({}));
                }
                if !self.words.find(&text).is_empty() {
                    return fail(400, "That has words Potluck hides. Nobody saw it.");
                }
                // a few at a time, as chat in a world is
                let t = now();
                p.rate.retain(|r| r.1 > t - 8);
                if p.rate.iter().filter(|r| r.0 == me.user_id).count() >= 5 {
                    return fail(429, "One moment: that's a lot of lines.");
                }
                p.rate.push((me.user_id.clone(), t));
                p.said += 1;
                let line = Said { n: p.said, handle: me.handle.clone(), name: me.name.clone(), text };
                p.lines.push_back(line);
                while p.lines.len() > LINES {
                    p.lines.pop_front();
                }
                s.wake_party(id);
            }
        }
        Ok(answer)
    }

    /// Does something only the party's leader may.
    fn lead(&self, me: &Account, f: impl FnOnce(&mut State, u64) -> R<()>) -> R<()> {
        let mut s = self.live.0.lock().unwrap();
        let Some(id) = s.party_of(&me.user_id) else { return fail(409, "you aren't in a party") };
        if s.parties[&id].leader != me.user_id {
            return fail(403, "the party's leader does that");
        }
        s.wake_party(id);
        f(&mut s, id)?;
        s.wake_party(id);
        Ok(())
    }

    /// Asks a friend into the party, making one when there's none. Someone
    /// who can't be invited gets no invite, and it says "Sent" all the same.
    fn party_invite(&self, me: &Account, handle: &str) -> R<()> {
        let db = self.db();
        let f = self.friend(&db, me, handle)?;
        let had = {
            let s = self.live.0.lock().unwrap();
            s.party_of(&me.user_id).and_then(|id| s.parties.get(&id).cloned())
        };
        if let Some(p) = &had {
            if p.leader != me.user_id && !p.open {
                return fail(403, "the party's leader does the inviting");
            }
            if p.has(&f.user_id) {
                return fail(409, format!("{} is in the party already", f.name));
            }
            if p.members.len() + p.invited.len() >= MOST {
                return fail(409, format!("a party is up to {MOST}"));
            }
        }
        let mut all: Vec<(String, bool)> = had.as_ref().map(|p| p.members.iter().map(|m| (m.user.clone(), m.young)).collect()).unwrap_or_else(|| vec![(me.user_id.clone(), me.young)]);
        all.push((f.user_id.clone(), f.young));
        if !self.all_friends(&db, &all)? {
            return fail(403, "With someone under 13 in a party, everyone in it has to be friends with everyone else.");
        }
        crate::limits::take(&db, me, Doing::Invite, &f.user_id)?;
        let reaches = sight_of(&db, &f, &me.user_id)?.invite;
        drop(db);
        let mut s = self.live.0.lock().unwrap();
        let id = match s.party_of(&me.user_id) {
            Some(id) => id,
            None => {
                s.next += 1;
                // not a count from one, so an id says nothing about how many
                let id = (now() as u64) << 16 | (s.next & 0xffff);
                let m = Member { user: me.user_id.clone(), handle: me.handle.clone(), name: me.name.clone(), young: me.young, on: true };
                s.parties.insert(id, Party { id, members: vec![m], leader: me.user_id.clone(), open: false, invited: BTreeMap::new(), trip: None, lines: VecDeque::new(), said: 0, rate: vec![], on: now() });
                id
            }
        };
        if reaches {
            s.parties.get_mut(&id).expect("the party").invited.insert(f.user_id.clone(), (me.user_id.clone(), now()));
            s.wake(&f.user_id);
        }
        s.wake_party(id);
        Ok(())
    }

    fn party_answer(&self, me: &Account, from: &str, yes: bool) -> R<()> {
        let db = self.db();
        let by = db::account_by_handle(&db, from.trim_start_matches('@'))?.map(|a| a.user_id).unwrap_or_default();
        let p = {
            let mut s = self.live.0.lock().unwrap();
            let id = s.parties.values().find(|p| p.invited.get(&me.user_id).is_some_and(|i| i.0 == by)).map(|p| p.id);
            let Some(id) = id else { return fail(410, "that invite has run out") };
            if !yes {
                s.parties.get_mut(&id).expect("the party").invited.remove(&me.user_id);
                s.wake(&me.user_id);
                s.wake_party(id);
                return Ok(());
            }
            s.parties[&id].clone()
        };
        if p.members.len() >= MOST {
            return fail(409, "that party is full");
        }
        let mut all: Vec<(String, bool)> = p.members.iter().map(|m| (m.user.clone(), m.young)).collect();
        all.push((me.user_id.clone(), me.young));
        if !self.all_friends(&db, &all)? {
            return fail(403, "With someone under 13 in a party, everyone in it has to be friends with everyone else.");
        }
        drop(db);
        let mut s = self.live.0.lock().unwrap();
        // one at a time
        if s.party_of(&me.user_id).is_some_and(|had| had != p.id) {
            s.leave(&me.user_id);
        }
        let Some(q) = s.parties.get_mut(&p.id) else { return fail(410, "that party is over") };
        q.invited.remove(&me.user_id);
        if !q.has(&me.user_id) {
            q.members.push(Member { user: me.user_id.clone(), handle: me.handle.clone(), name: me.name.clone(), young: me.young, on: true });
        }
        s.wake(&me.user_id);
        s.wake_party(p.id);
        Ok(())
    }

    /// Takes the party somewhere: the leader anywhere it fits, and anyone
    /// to a world they host for it at home.
    async fn party_go(&self, me: &Account, place: &Place) -> R<Value> {
        let Some(to) = self.place(me, place).await else { return fail(404, "the market doesn't know that place, so the party can't be taken there") };
        let hosts = to.place.kind == "home" && {
            let db = self.db();
            let mine = db.query_row("SELECT 1 FROM worlds WHERE code = ?1 AND owner = ?2", params![to.place.code, me.user_id], |_| Ok(())).optional()?.is_some();
            // a friend's world: only where every one of them may come in
            if !mine && to.place.kind == "home" {
                let all: Vec<String> = {
                    let s = self.live.0.lock().unwrap();
                    s.party_of(&me.user_id).map(|id| s.parties[&id].members.iter().map(|m| m.user.clone()).collect()).unwrap_or_default()
                };
                for who in all {
                    let Some(a) = db::account(&db, &who)? else { continue };
                    if self.may_come(&db, &a, &to.place.code).is_err() {
                        return fail(403, if a.user_id == me.user_id { "You can't join that world right now.".to_string() } else { format!("{} can't join that world, so the party can't go there together.", a.name) });
                    }
                }
            }
            mine
        };
        let mut s = self.live.0.lock().unwrap();
        let Some(id) = s.party_of(&me.user_id) else { return fail(409, "you aren't in a party") };
        let next = s.next + 1;
        let p = s.parties.get_mut(&id).expect("their party");
        if p.leader != me.user_id && !hosts {
            return fail(403, "the party's leader picks where it goes");
        }
        let n = p.members.len() as i64;
        if to.max > 0 && n > to.max {
            return fail(409, format!("Up to {} players, and your party is {n}.", to.max));
        }
        if p.young() && !to.all_ages {
            return fail(403, "One of your party can't play this.");
        }
        p.trip = Some(Trip { id: next, to: to.clone(), by: me.name.clone(), from: me.user_id.clone(), at: now(), stays: BTreeSet::new() });
        s.next = next;
        s.wake_party(id);
        // a server that isn't ours may not know how to keep a party together
        Ok(json!({ "to": to, "sure": to.rounds || to.place.kind == "home", "seats": n }))
    }

    /// The party a pass speaks for: its number and how many seats it needs,
    /// when it's on its way to this server.
    pub fn party_pass(&self, me: &Account, server: &str) -> Option<(String, u32)> {
        let s = self.live.0.lock().unwrap();
        let p = &s.parties[&s.party_of(&me.user_id)?];
        let t = p.going(&me.user_id)?;
        let same = |a: &str| a.trim().trim_end_matches('/').trim_start_matches("wss://").trim_start_matches("ws://").to_ascii_lowercase();
        // the number a server hears is made for the trip, so it can't follow a party
        (same(&t.to.place.address) == same(server) && !server.is_empty()).then(|| (crate::codes::sha256_hex(format!("{}:{}", p.id, t.id).as_bytes())[..16].to_string(), p.seats() as u32))
    }

    /// Whether two players are in one party (a world shared with `party`).
    pub fn same_party(&self, a: &str, b: &str) -> bool {
        let s = self.live.0.lock().unwrap();
        s.party_of(a).is_some_and(|p| s.parties[&p].has(b))
    }

    /// A block parts them: out of the same party goes whoever blocked.
    pub fn parted(&self, me: &Account, other: &str) {
        let mut s = self.live.0.lock().unwrap();
        s.asks.remove(&(other.to_string(), me.user_id.clone()));
        let both = s.party_of(&me.user_id).is_some_and(|p| s.parties[&p].has(other));
        if both {
            s.leave(&me.user_id);
        }
        s.wake(&me.user_id);
        s.wake(other);
    }

    /// How many of this player's friends are where, by the key of what
    /// they're in, for "3 friends are in".
    pub fn friends_in(&self, me: &Account) -> R<BTreeMap<String, i64>> {
        let v = self.view(me)?;
        let mut out = BTreeMap::new();
        for f in v["friends"].as_array().into_iter().flatten() {
            if let Some(k) = f["in"]["key"].as_str().filter(|k| !k.is_empty()) {
                *out.entry(k.to_string()).or_default() += 1;
            }
        }
        Ok(out)
    }

    /// For tests: someone's game was last heard from this long ago.
    #[cfg(test)]
    pub fn away_for(&self, who: &str, secs: i64) {
        let mut s = self.live.0.lock().unwrap();
        if let Some(h) = s.here.get_mut(who) {
            h.at = now() - secs;
        }
        s.tidy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::friends::befriend;
    use crate::groups::tests::{account, app};

    fn game(name: &str, max: i64, all_ages: bool) -> Seen {
        let place = Place { kind: "official".into(), address: "wss://play.example".into(), world: name.to_lowercase(), code: String::new() };
        Seen { place, name: name.into(), key: format!("base:{}", name.to_lowercase()), all_ages, max, rounds: true }
    }

    /// Puts a trip on the leader's party without the fleet's list of games.
    fn go(app: &App, who: &str, to: Seen) {
        let mut s = app.live.0.lock().unwrap();
        let id = s.party_of(who).unwrap();
        s.next += 1;
        let t = Trip { id: s.next, to, by: who.into(), from: who.into(), at: now(), stays: BTreeSet::new() };
        s.parties.get_mut(&id).unwrap().trip = Some(t);
        s.wake_party(id);
    }

    fn of<'a>(v: &'a Value, who: &str) -> &'a Value {
        v["friends"].as_array().unwrap().iter().find(|f| f["handle"] == who).unwrap()
    }

    #[test]
    fn copies_belong_to_their_pool() {
        assert!(copy_of("bedwars", "bedwars") && copy_of("bedwars-12", "bedwars"));
        assert!(!copy_of("bedwars-x", "bedwars") && !copy_of("bedwarsome", "bedwars") && !copy_of("x", ""));
        assert_eq!(host_of("wss://Play.example:443/w/47128"), "play.example");
    }

    #[test]
    fn friends_see_only_what_each_lets_them() {
        let (app, dir) = app();
        let (ada, bo, cy) = (account(&app, "ada", false), account(&app, "bo", false), account(&app, "cy", false));
        for f in [&bo, &cy] {
            befriend(&app.db(), &ada.user_id, &f.user_id).unwrap();
        }
        app.here(&ada, Some(game("Skywars", 8, true))).unwrap();
        app.here(&bo, None).unwrap();
        // online is shown from the start; what she plays waits for her say
        let v = app.view(&bo).unwrap();
        assert_eq!(of(&v, "ada")["on"], true);
        assert!(of(&v, "ada")["in"].is_null());
        assert_eq!(app.join_friend(&bo, "ada").unwrap_err().message, "Can't join right now");

        app.set_privacy(&ada, &Privacy { playing: Friends::All, join: Joins::Ask, asked: true, last_on: Friends::All, ..Privacy::default() }).unwrap();
        let v = app.view(&bo).unwrap();
        assert_eq!(of(&v, "ada")["in"]["name"], "Skywars");
        assert_eq!((&of(&v, "ada")["join"], &of(&v, "ada")["ask"]), (&json!(true), &json!(true)));
        assert_eq!(app.friends_in(&bo).unwrap()["base:skywars"], 1);

        // asked first: a yes is good once, a no says nothing
        assert!(app.join_friend(&bo, "ada").unwrap()["asked"].is_string());
        assert_eq!(app.view(&ada).unwrap()["asks"][0]["handle"], "bo");
        app.let_join(&ada, "bo", false).unwrap();
        assert!(app.view(&bo).unwrap()["let_in"].as_array().unwrap().is_empty());
        assert_eq!(app.join_friend(&bo, "ada").unwrap_err().status, 429, "no asking over and over");
        app.db().execute("DELETE FROM doings", params![]).unwrap();
        app.join_friend(&bo, "ada").unwrap();
        app.let_join(&ada, "bo", true).unwrap();
        assert_eq!(app.view(&bo).unwrap()["let_in"][0]["place"]["world"], "skywars");
        assert_eq!(app.join_friend(&bo, "ada").unwrap()["place"]["world"], "skywars");
        assert!(app.join_friend(&bo, "ada").unwrap()["asked"].is_string(), "a yes is for one time");
        // a close friend goes straight in
        app.set_close(&ada, "bo", true).unwrap();
        assert!(app.join_friend(&bo, "ada").unwrap()["place"].is_object());

        // hidden from one friend is the same as offline, and only for them
        app.set_hidden(&ada, "bo", true).unwrap();
        let v = app.view(&bo).unwrap();
        assert_eq!(of(&v, "ada")["on"], false);
        assert!(of(&v, "ada")["in"].is_null() && of(&v, "ada")["join"] == false);
        assert!(!v.to_string().contains("hidden\":true"), "nothing says so");
        assert_eq!(app.join_friend(&bo, "ada").unwrap_err().message, "Can't join right now");
        assert_eq!(of(&app.view(&cy).unwrap(), "ada")["on"], true);

        // appearing offline is for everyone
        app.set_privacy(&ada, &Privacy { offline: true, playing: Friends::All, asked: true, ..Privacy::default() }).unwrap();
        assert_eq!(of(&app.view(&cy).unwrap(), "ada")["on"], false);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn friends_are_heard_of_from_the_menus() {
        let (app, dir) = app();
        let (ada, bea) = (account(&app, "ada", false), account(&app, "bea", false));
        befriend(&app.db(), &ada.user_id, &bea.user_id).unwrap();
        // in the menus a game says it's nowhere, however it writes that
        for body in [json!({ "seen": null, "place": null }), json!({ "seen": null, "place": { "kind": "", "address": "", "world": "", "code": "" } }), json!({})] {
            let ask: Ask = serde_json::from_value(body).unwrap();
            let v = app.live(&ada, &ask).await.unwrap();
            assert_eq!(v["friends"][0]["handle"], "bea");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_party_goes_together() {
        let (app, dir) = app();
        let (ada, bo, cy) = (account(&app, "ada", false), account(&app, "bo", false), account(&app, "cy", false));
        befriend(&app.db(), &ada.user_id, &bo.user_id).unwrap();
        befriend(&app.db(), &bo.user_id, &cy.user_id).unwrap();
        for p in [&ada, &bo, &cy] {
            app.here(p, None).unwrap();
        }
        assert!(app.party_invite(&ada, "cy").is_err(), "only friends are invited");
        app.party(&ada, Do::Invite { handle: "bo".into() }).await.unwrap();
        assert_eq!(app.view(&bo).unwrap()["invites"][0]["from"], "ada");
        app.party(&bo, Do::Answer { from: "ada".into(), yes: true }).await.unwrap();
        // a member invites only when the leader says members may
        assert_eq!(app.party(&bo, Do::Invite { handle: "cy".into() }).await.unwrap_err().status, 403);
        assert!(app.party(&bo, Do::Open { on: true }).await.is_err());
        app.party(&ada, Do::Open { on: true }).await.unwrap();
        app.party(&bo, Do::Invite { handle: "cy".into() }).await.unwrap();
        app.party(&cy, Do::Answer { from: "bo".into(), yes: true }).await.unwrap();
        let v = app.view(&cy).unwrap();
        assert_eq!(v["party"]["members"].as_array().unwrap().len(), 3);
        assert_eq!((&v["party"]["leader"], &v["party"]["leads"]), (&json!("ada"), &json!(false)));

        // everyone's pass carries the same party and how many seats it needs
        go(&app, "ada", game("Skywars", 8, true));
        assert_eq!(app.view(&bo).unwrap()["party"]["trip"]["to"]["name"], "Skywars");
        let a = app.party_pass(&ada, "wss://play.example/").unwrap();
        assert_eq!(a, app.party_pass(&bo, "wss://play.example").unwrap());
        assert_eq!(a.1, 3);
        assert!(app.party_pass(&ada, "wss://elsewhere.example").is_none(), "only where the party goes");
        app.party(&cy, Do::Stay { on: true }).await.unwrap();
        assert!(app.party_pass(&cy, "wss://play.example").is_none());
        assert_eq!(app.party_pass(&ada, "wss://play.example").unwrap().1, 2);
        go(&app, "ada", game("Skywars", 8, true));
        assert_ne!(app.party_pass(&ada, "wss://play.example").unwrap().0, a.0, "each trip has a number of its own");

        // the lead passes on, and a block parts two
        app.party(&ada, Do::Leave).await.unwrap();
        assert_eq!(app.view(&bo).unwrap()["party"]["leader"], "bo");
        assert!(app.same_party(&bo.user_id, &cy.user_id));
        app.block(&cy, "bo").unwrap();
        assert!(!app.same_party(&bo.user_id, &cy.user_id));
        assert!(app.view(&bo).unwrap()["party"].is_null(), "one alone is no party");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_party_with_someone_young_is_all_friends_and_quick_lines() {
        let (app, dir) = app();
        let (ada, bo, kit) = (account(&app, "ada", false), account(&app, "bo", false), account(&app, "kit", false));
        app.db().execute("UPDATE accounts SET young = 1 WHERE user_id = 'kit'", params![]).unwrap();
        let kit = db::account(&app.db(), "kit").unwrap().unwrap_or(kit);
        befriend(&app.db(), &ada.user_id, &bo.user_id).unwrap();
        befriend(&app.db(), &ada.user_id, &kit.user_id).unwrap();
        for p in [&ada, &bo, &kit] {
            app.here(p, None).unwrap();
        }
        // a parent hasn't opened invites: "Sent" all the same, and nothing comes
        app.party(&ada, Do::Invite { handle: "kit".into() }).await.unwrap();
        assert!(app.view(&kit).unwrap()["invites"].as_array().unwrap().is_empty());
        app.db().execute("DELETE FROM doings", params![]).unwrap();
        app.set_privacy(&kit, &Privacy { invite: Friends::All, ..Privacy::young() }).unwrap();
        app.party(&ada, Do::Invite { handle: "kit".into() }).await.unwrap();
        app.party(&kit, Do::Answer { from: "ada".into(), yes: true }).await.unwrap();
        assert_eq!(app.party(&ada, Do::Invite { handle: "bo".into() }).await.unwrap_err().status, 403, "bo and kit aren't friends");
        assert_eq!(app.party(&ada, Do::Say { text: "hello from my house".into() }).await.unwrap_err().status, 400);
        app.party(&ada, Do::Say { text: potluck_catalog::QUICK[0].into() }).await.unwrap();
        assert_eq!(app.view(&kit).unwrap()["party"]["lines"][0]["handle"], "ada");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn news_wakes_whoever_waits_and_the_away_lose_their_place() {
        let (app, dir) = app();
        let app = Arc::new(app);
        let (ada, bo) = (account(&app, "ada", false), account(&app, "bo", false));
        befriend(&app.db(), &ada.user_id, &bo.user_id).unwrap();
        app.here(&ada, None).unwrap();
        app.here(&bo, None).unwrap();
        let seen = app.view(&bo).unwrap()["seen"].as_u64();
        let waiting = tokio::spawn({
            let (app, bo) = (app.clone(), bo.clone());
            async move { app.wait_for_news(&bo, seen).await }
        });
        tokio::task::yield_now().await;
        app.party(&ada, Do::Invite { handle: "bo".into() }).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), waiting).await.expect("woken at once").unwrap();
        app.party(&bo, Do::Answer { from: "ada".into(), yes: true }).await.unwrap();
        // a game that went quiet keeps its seat for a while, shown as away
        app.away_for("ada", HERE_FOR + 5);
        let v = app.view(&bo).unwrap();
        assert_eq!(v["party"]["members"][0]["on"], false);
        app.away_for("ada", SEAT_KEPT + 5);
        assert!(app.view(&bo).unwrap()["party"].is_null());
        let _ = std::fs::remove_dir_all(dir);
    }
}
