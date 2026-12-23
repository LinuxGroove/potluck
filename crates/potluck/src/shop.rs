//! What players have for good in a game (`@potluck/shop` 0.1): a pass that
//! opens a part of it, a thing to wear. Everything's free for now.
//!
//! A game only ever offers. The player's own game asks them, on a screen of
//! Potluck's that says what the market says about the thing (never what the
//! world does), with a parent's PIN for younger players, and tells the
//! market yes itself. The world then learns what they have from a note the
//! market signs with a word the world made up, so any host can check it.
//!
//! A game that isn't shared yet has nothing on the market: what's got in it
//! is for practice, until the world is left.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::prelude::*;
use potluck_catalog::products::{self, Products};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::creations::{Creation, Library, Origin};
use crate::game::{Action, Actions};
use crate::net::{Net, Role};
use crate::player::Me;
use crate::settings::Settings;
use crate::share::{ShareJobs, Who};
use crate::ui::{button, dialog, note, Act, Acts, Focus, Item, Kind, Screen, WorldInfo};

/// Seconds between one player being offered things by one creation.
const QUIET: f64 = 10.0;
/// Seconds an offer stays off a player's screen after they said no to it.
const AFTER_NO: f64 = 30.0;
/// Seconds before asking again for a note that hasn't come, and how often.
const AGAIN: f64 = 15.0;
const TRIES: u32 = 4;

/// What a world tells a player's game about the shop.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Tell {
    /// Get a note of what they have in this creation, with this word.
    Owns { creation: String, code: String, word: String },
    /// The creation offers them something. No code is a game not shared yet.
    Offer { creation: String, code: Option<String>, product: String },
}

/// Everyone's things in this world, in the creations' shared state.
#[derive(Default, Debug)]
pub struct Shop {
    /// The creations that asked about it (`shop.on`, `shop.offer`...).
    pub wants: BTreeSet<String>,
    has: BTreeMap<(String, u32), BTreeSet<String>>,
    /// What `shop.on` hasn't heard yet.
    untold: Vec<(String, u32, String)>,
    offers: Vec<(u32, String, String)>,
    quiet: BTreeMap<(String, u32), f64>,
}

impl Shop {
    /// A creation starts, or starts again: it hears about everyone.
    pub fn want(&mut self, creation: &str) {
        self.wants.insert(creation.to_string());
        self.untold.retain(|u| u.0 != creation);
        for ((c, p), has) in self.has.iter().filter(|(k, _)| k.0 == creation) {
            self.untold.extend(has.iter().map(|id| (c.clone(), *p, id.clone())));
        }
    }

    pub fn stop(&mut self, creation: &str) {
        self.wants.remove(creation);
        self.offers.retain(|o| o.1 != creation);
        self.untold.retain(|u| u.0 != creation);
    }

    pub fn owns(&self, creation: &str, pid: u32, product: &str) -> bool {
        self.has.get(&(creation.to_string(), pid)).is_some_and(|h| h.contains(product))
    }

    pub fn got(&mut self, creation: &str, pid: u32, product: &str) {
        if self.has.entry((creation.to_string(), pid)).or_default().insert(product.to_string()) {
            self.untold.push((creation.to_string(), pid, product.to_string()));
        }
    }

    /// Offers a player something; false when they have it, or were just offered something.
    pub fn offer(&mut self, creation: &str, pid: u32, product: &str, now: f64) -> bool {
        let key = (creation.to_string(), pid);
        if self.owns(creation, pid, product) || self.quiet.get(&key).is_some_and(|t| now < *t) {
            return false;
        }
        self.quiet.insert(key, now + QUIET);
        self.offers.push((pid, creation.to_string(), product.to_string()));
        true
    }

    pub fn take_offers(&mut self) -> Vec<(u32, String, String)> {
        std::mem::take(&mut self.offers)
    }

    /// What a creation hasn't heard about yet, of the players here.
    pub fn news(&mut self, creation: &str, here: impl Fn(u32) -> bool) -> Vec<(u32, String)> {
        let mut out = vec![];
        self.untold.retain(|(c, p, id)| {
            let now = c == creation && here(*p);
            if now {
                out.push((*p, id.clone()));
            }
            !now
        });
        out
    }

    fn forget(&mut self, here: impl Fn(u32) -> bool) {
        self.has.retain(|k, _| here(k.1));
        self.quiet.retain(|k, _| here(k.1));
        self.untold.retain(|u| here(u.1));
    }
}

/// What the market signed.
#[derive(Deserialize)]
struct Note {
    owns: Vec<String>,
    code: String,
    who: String,
    word: String,
    until: i64,
}

/// What a note says a player has, if it's for this creation, this world and
/// them.
fn read_note(text: &str, key: &str, code: &str, word: &str, handle: Option<&str>) -> Option<Vec<String>> {
    let n: Note = serde_json::from_str(&crate::hosting::signed(text, key).ok()?).ok()?;
    let theirs = n.who.is_empty() || handle.is_none_or(|h| h == n.who);
    (n.code == code && n.word == word && theirs && n.until >= crate::hosting::now()).then_some(n.owns)
}

struct Asked {
    word: String,
    next: f64,
    tries: u32,
}

/// The host's side: which notes it waits for, and what was got for practice.
#[derive(Resource, Default)]
pub struct Till {
    asked: HashMap<(String, u32), Asked>,
    practice: BTreeMap<(String, String), BTreeSet<String>>,
}

fn word() -> String {
    use base64::Engine;
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("random bytes");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b).replace(['-', '_'], "x")
}

/// Whether what `pid` gets in a creation is only for practice.
fn practice(c: &Creation, own: bool) -> bool {
    c.origin == Origin::Mine && (own || c.code.is_none())
}

/// The host: asks for notes as players come, and passes offers on.
pub fn keep(time: Res<Time>, mut till: ResMut<Till>, scripts: Res<crate::script::Scripts>, lib: Res<Library>, net: Res<Net>, mut me: Option<ResMut<Me>>) {
    let mut sh = scripts.shared.lock().unwrap();
    if matches!(net.role, Role::Client(_)) || (sh.shop.wants.is_empty() && till.asked.is_empty()) {
        return;
    }
    let now = time.elapsed_secs_f64();
    let here = |p: u32| scripts.players.iter().any(|q| q.id == p);
    till.asked.retain(|k, _| here(k.1) && sh.shop.wants.contains(&k.0));
    sh.shop.forget(here);
    let mut tell = vec![];
    for c in sh.shop.wants.clone() {
        let Some(cr) = lib.list.get(&c) else { continue };
        for p in &scripts.players {
            let key = (c.clone(), p.id);
            if !till.asked.contains_key(&key) {
                for id in till.practice.get(&(c.clone(), p.name.clone())).into_iter().flatten() {
                    sh.shop.got(&c, p.id, id);
                }
            }
            let a = till.asked.entry(key).or_insert_with(|| Asked { word: word(), next: now, tries: 0 });
            if let Some(code) = cr.code.clone().filter(|_| now >= a.next && a.tries < TRIES) {
                (a.next, a.tries) = (now + AGAIN, a.tries + 1);
                tell.push((p.id, Tell::Owns { creation: c.clone(), code, word: a.word.clone() }));
            }
        }
    }
    for (pid, creation, product) in sh.shop.take_offers() {
        let Some(c) = lib.list.get(&creation) else { continue };
        let code = c.code.clone().filter(|_| !practice(c, me.is_some() && pid == net.my_id));
        tell.push((pid, Tell::Offer { creation, code, product }));
    }
    drop(sh);
    for (pid, t) in tell {
        match me.as_mut().filter(|_| pid == net.my_id) {
            Some(me) => me.shop.push(t),
            None => net.send_shop(pid, t),
        }
    }
}

/// A player's game showed a note of what they have.
pub fn shown(till: &mut Till, shop: &mut Shop, lib: &Library, creation: &str, pid: u32, handle: Option<&str>, key: Option<&str>, text: &str) {
    let Some(a) = till.asked.get_mut(&(creation.to_string(), pid)) else { return };
    let (Some(c), Some(key)) = (lib.list.get(creation), key) else { return };
    let Some(code) = c.code.as_deref() else { return };
    if let Some(owns) = read_note(text, key, code, &a.word, handle) {
        a.tries = TRIES;
        for id in owns.iter().filter(|id| c.manifest.products.contains_key(*id)) {
            shop.got(creation, pid, id);
        }
    }
}

/// A player got something in a game that isn't shared yet.
pub fn practiced(till: &mut Till, shop: &mut Shop, lib: &Library, creation: &str, pid: u32, name: &str, own: bool, product: &str) {
    if lib.list.get(creation).is_some_and(|c| practice(c, own) && c.manifest.products.contains_key(product)) && shop.wants.contains(creation) {
        till.practice.entry((creation.into(), name.into())).or_default().insert(product.into());
        shop.got(creation, pid, product);
    }
}

/// The host takes what players' games say about the shop out of the line of
/// what everyone did, before the world plays it.
pub fn take(mut actions: ResMut<Actions>, mut till: ResMut<Till>, scripts: Res<crate::script::Scripts>, lib: Res<Library>, net: Res<Net>, settings: Res<Settings>) {
    if matches!(net.role, Role::Client(_)) || !actions.0.iter().any(|a| matches!(a.1, Action::Owns { .. } | Action::Practice { .. })) {
        return;
    }
    let mut sh = scripts.shared.lock().unwrap();
    for (pid, a) in std::mem::take(&mut actions.0) {
        match a {
            Action::Owns { creation, note } => {
                let key = net.rules().and_then(|r| r.market_key.clone()).or_else(|| crate::share::kept_key(&settings.market));
                shown(&mut till, &mut sh.shop, &lib, &creation, pid, net.handle_of(pid).as_deref(), key.as_deref(), &note);
            }
            Action::Practice { creation, product } => {
                if let Some(name) = scripts.players.iter().find(|p| p.id == pid).map(|p| p.name.clone()) {
                    practiced(&mut till, &mut sh.shop, &lib, &creation, pid, &name, pid == net.my_id, &product);
                }
            }
            a => actions.0.push((pid, a)),
        }
    }
}

pub fn add(app: &mut App) {
    app.init_resource::<Till>().add_systems(Update, (take.before(crate::game::host_step), keep.after(crate::game::host_step)).in_set(crate::Sim));
}

// ---- the player's own game ----

/// What the market says about something offered.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Info {
    pub game: String,
    pub by: String,
    pub name: String,
    pub kind: String,
    pub about: String,
    pub free: bool,
    pub have: bool,
    pub stopped: bool,
    pub test: bool,
}

/// What's offered on the screen now.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub creation: String,
    pub code: Option<String>,
    pub product: String,
    pub info: Option<Info>,
    /// Said yes, and the market hasn't answered.
    pub asking: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Yes,
    No,
    /// A note came from the market: the world hears it.
    Show(String, String),
}

#[derive(Debug)]
pub enum News {
    Info(String, String, Result<Info, String>),
    Got(String, String, Result<(), String>),
    Note(String, String),
}

/// What this game remembers: the word of each creation's world, and what
/// was said no to lately.
#[derive(Default)]
pub struct Mind {
    words: HashMap<String, (String, String)>,
    no: HashMap<(String, String), f64>,
}

pub fn acts(mut acts: ResMut<Acts>, mut actions: ResMut<Actions>, mut focus: ResMut<Focus>, mut me: ResMut<Me>, settings: Res<Settings>, shares: Res<ShareJobs>, lib: Res<Library>, net: Res<Net>, info: Res<WorldInfo>, time: Res<Time<bevy::time::Real>>, mut mind: Local<Mind>) {
    let who = Who::of(&settings);
    let now = time.elapsed_secs_f64();
    if !info.in_world && !mind.words.is_empty() {
        *mind = Mind::default();
    }
    for t in std::mem::take(&mut me.shop) {
        match t {
            Tell::Owns { creation, code, word } => {
                if settings.age_asked {
                    shares.owned(&who, &creation, &code, &word);
                }
                mind.words.insert(creation, (code, word));
            }
            Tell::Offer { creation, code, product } => {
                let again = mind.no.get(&(creation.clone(), product.clone())).is_some_and(|t| now < *t);
                // never over a menu, and nothing from the market before a birthday's been asked
                if again || focus.screen != Screen::Playing || (code.is_some() && !settings.age_asked) {
                    continue;
                }
                let info = match &code {
                    Some(code) => {
                        shares.product(&who, code, &product);
                        None
                    }
                    None => {
                        let Some((c, p)) = lib.list.get(&creation).and_then(|c| Some((c, c.manifest.products.get(&product)?))) else { continue };
                        Some(Info { game: c.manifest.name.clone(), by: c.manifest.by.clone(), name: p.name.clone(), kind: p.kind.clone(), about: p.about.clone(), free: true, ..default() })
                    }
                };
                focus.status.clear();
                focus.offered = Some(Offered { creation, code, product, info, asking: false });
                focus.go(Screen::Get);
            }
        }
    }
    let mut rest = vec![];
    for act in std::mem::take(&mut acts.0) {
        let (act, approved) = match act {
            Act::Approved(a) if matches!(*a, Act::Shop(_)) => (*a, true),
            a => (a, false),
        };
        let Act::Shop(ask) = act else {
            rest.push(act);
            continue;
        };
        match ask {
            Ask::Show(creation, text) => actions.0.push((net.my_id, Action::Owns { creation, note: text })),
            Ask::No => {
                if let Some(o) = focus.offered.take() {
                    mind.no.insert((o.creation, o.product), now + AFTER_NO);
                }
                focus.go(Screen::Playing);
            }
            Ask::Yes if settings.young && !approved => {
                if settings.parent_pin.is_empty() {
                    focus.status = "This needs a parent's OK: ask a parent to set a PIN, under Settings, Family.".into();
                } else {
                    focus.fields.remove("okpin");
                    focus.status.clear();
                    focus.go(Screen::ParentOk(Box::new(Act::Shop(Ask::Yes))));
                }
            }
            Ask::Yes => {
                focus.go(Screen::Get);
                focus.status.clear();
                let Some(o) = focus.offered.as_mut().filter(|o| !o.asking) else { continue };
                match &o.code {
                    Some(code) => {
                        o.asking = true;
                        shares.get_product(&who, code, &o.product, settings.young && approved);
                    }
                    None => {
                        actions.0.push((net.my_id, Action::Practice { creation: o.creation.clone(), product: o.product.clone() }));
                        focus.offered = None;
                        focus.go(Screen::Playing);
                    }
                }
            }
        }
    }
    acts.0 = rest;
    // the market said yes: the world gets a new note
    if let Some(c) = focus.got.take() {
        if let Some((code, word)) = mind.words.get(&c) {
            shares.owned(&who, &c, code, word);
        }
    }
}

/// Takes what the market said.
pub fn heard(news: News, focus: &mut Focus, acts: &mut Acts) {
    let at = |focus: &Focus, code: &str, product: &str| focus.offered.as_ref().is_some_and(|o| o.code.as_deref() == Some(code) && o.product == product);
    match news {
        News::Note(creation, text) => acts.0.push(Act::Shop(Ask::Show(creation, text))),
        News::Info(code, product, r) if at(focus, &code, &product) => match r {
            Ok(i) => focus.offered.as_mut().unwrap().info = Some(i),
            Err(why) => focus.status = why,
        },
        News::Got(code, product, r) if at(focus, &code, &product) => match r {
            Ok(()) => {
                focus.got = focus.offered.take().map(|o| o.creation);
                if matches!(focus.screen, Screen::Get) {
                    focus.go(Screen::Playing);
                }
            }
            Err(why) => {
                focus.offered.as_mut().unwrap().asking = false;
                focus.status = why;
            }
        },
        _ => {}
    }
}

/// Potluck's own words about what a game offers, and yes or no.
pub fn page(focus: &Focus, settings: &Settings) -> (String, Vec<Item>) {
    let no = || button("No, thanks", Act::Shop(Ask::No));
    let Some(o) = &focus.offered else { return ("Nothing here".into(), vec![no()]) };
    let Some(i) = &o.info else {
        let asks = if focus.status.is_empty() { vec![note("Asking the market...")] } else { vec![] };
        return dialog("A thing to have", asks, no(), vec![], &focus.status);
    };
    let mut asks = vec![
        note(format!("{} in {}, by {}", products::kind(&i.kind).unwrap_or("Something"), i.game, i.by)),
        note(i.about.clone()),
        Item { label: if i.have { "Yours".into() } else { "Free".into() }, kind: Kind::Big },
    ];
    asks.push(note(match (&o.code, i.have, i.stopped) {
        (_, true, _) => "You have this already.",
        (_, _, true) => "Nothing new can be had in this game just now.",
        (None, ..) => "This game isn't shared yet, so it's only for practice: it's gone when the world is left.",
        _ if i.test => "This market is for testing: what you get here is only for trying things.",
        _ => "It's yours for good, on every device you play on.",
    }));
    let ask = match () {
        _ if i.have || i.stopped || !i.free => vec![],
        _ if o.asking => vec![note("Asking the market...")],
        _ => vec![button(if settings.young { "Ask a parent" } else { "Get it" }, Act::Shop(Ask::Yes))],
    };
    let safe = if i.have || i.stopped { button("Back to the game", Act::Shop(Ask::No)) } else { no() };
    dialog(i.name.clone(), asks, safe, ask, &focus.status)
}

/// Products as a creation declares them, or what's wrong.
pub fn read(products: &Products, pictures: &BTreeMap<String, Json>) -> Result<(), String> {
    match products::problems(products, |p| pictures.contains_key(p)) {
        p if p.is_empty() => Ok(()),
        p => Err(p.join("; ")),
    }
}

#[cfg(test)]
pub fn sample() -> Offered {
    Offered {
        creation: "sky-golf".into(),
        code: Some("K7M2QX4P".into()),
        product: "moon".into(),
        info: Some(Info { game: "Sky golf with friends".into(), by: "Kestrel".into(), name: "The moon course".into(), kind: "pass".into(), about: "Nine more holes up on the moon, where every ball flies three times as far and the flags are lanterns.".into(), free: true, ..default() }),
        asking: false,
    }
}

#[cfg(test)]
mod tests;
