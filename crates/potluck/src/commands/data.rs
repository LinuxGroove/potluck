//! `/data`: whatever a world wants to remember that isn't a number or a
//! label (docs/commands-plan.md, section 7). It's JSON, kept with the world
//! among its `Marks`: under names of its own (`storage`), and on players and
//! creatures (under their `data`). The rest of what's said of them, and of
//! blocks, is the game's own, and only read here.

use potluck_commands::path::{self, Into, DEEP};
use potluck_commands::{Coord, Value};
use serde_json::{json, Map, Value as Json};

use super::execute::Run;
use super::marks::{Holder, Mark, Marks, What};
use super::{Asked, Done, Hands};

/// The most one name keeps, one player or creature, and a world in all, as
/// it's written down.
pub const MOST_STORED: usize = 64 * 1024;
pub const MOST_ON_ONE: usize = 4 * 1024;
pub const MOST_IN_ALL: usize = 256 * 1024;
/// The most one creation's functions keep.
pub const MOST_IN_ONE: usize = 64 * 1024;
/// How much of it is said at once.
const SHOWN: usize = 300;

/// What data is on.
#[derive(Clone, Debug, PartialEq)]
pub enum On {
    Storage(String),
    /// A player or a creature, by name; "" is whoever runs it.
    One(String),
    Block(Coord, Option<Coord>, Coord),
}

/// A value: typed, or from somewhere else.
#[derive(Clone, Debug, PartialEq)]
pub enum From {
    Typed(String),
    Data(On, String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Set,
    /// Onto the end of a list, or its start.
    Append,
    Prepend,
    /// A map's names into another's, over those there.
    Merge,
}

pub const HOWS: [(&str, &[&str]); 4] = [("set", &[]), ("append", &[]), ("prepend", &[]), ("merge", &[])];

/// What `/data` asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// The names things are stored under.
    List,
    Get(On, String),
    Change(On, String, How, From),
    Remove(On, String),
}

impl Ask {
    /// Whoever it's about, where it's about someone.
    pub fn who(&mut self) -> Vec<&mut String> {
        let mut on = vec![];
        match self {
            Ask::List => {}
            Ask::Get(a, _) | Ask::Remove(a, _) => on.push(a),
            Ask::Change(a, _, _, from) => {
                on.push(a);
                if let From::Data(b, _) = from {
                    on.push(b);
                }
            }
        }
        on.into_iter().filter_map(|o| if let On::One(n) = o { Some(n) } else { None }).collect()
    }
}

/// A change to make, once everything it goes by has been read.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The creation whose it is, or "" for the world's own.
    pub of: String,
    pub key: String,
    /// What it's called.
    pub name: String,
    pub path: Vec<Into>,
    /// None takes it away.
    pub to: Option<(How, Json)>,
}

/// Where something stored is among the marks: no holder's key starts so.
pub fn key_of(storage: &str) -> String {
    format!("@{storage}")
}

/// Whose something stored is, and its name there. The world's own names may
/// have a `:` in them too, where that's no creation that keeps any.
fn stored(ask: &Asked, name: &str) -> Result<(String, String), String> {
    let (of, bare) = ask.whose(name)?;
    if ask.scope().is_none() && !of.is_empty() && !ask.marks.keeps(&of) {
        return Ok((String::new(), name.to_string()));
    }
    Ok((of, bare.to_string()))
}

/// All there is to read on this, and what it's called.
pub fn view(on: &On, run: &Run, ask: &Asked) -> Result<(Json, String), String> {
    match on {
        On::Storage(name) => {
            let (of, bare) = stored(ask, name)?;
            Ok((ask.marks.at(&of).data(&key_of(&bare)).cloned().unwrap_or_else(|| json!({})), name.clone()))
        }
        On::One(name) => {
            let them = super::marks::holder(ask, name)?;
            Ok((of_one(name, &them, ask), them.name))
        }
        On::Block(x, y, z) => {
            let at = run.block(*x, *y, *z)?;
            if ask.scope().is_some_and(|s| !s.holds(at, at)) {
                return Err("That isn't inside one of the creation's areas.".into());
            }
            let there = (ask.block)(at).ok_or("Nobody's near enough for that place to be there.")?;
            let mut all = json!({ "block": crate::blocks::block(crate::blocks::base(there)).name });
            if let Some(note) = (ask.note)(at) {
                if !note.lines.is_empty() {
                    all["lines"] = json!(note.lines);
                }
                if !note.things.is_empty() {
                    all["things"] = json!(note.things);
                }
            }
            Ok((all, format!("the block at {}, {}, {}", at.x, at.y, at.z)))
        }
    }
}

/// What's to be read of a player or a creature.
fn of_one(name: &str, them: &Holder, ask: &Asked) -> Json {
    let place = |p: bevy::math::Vec3| json!(p.to_array().map(|n| (f64::from(n) * 100.0).round() / 100.0));
    let host = ask.owner == Some(ask.who.id);
    let mut all = Map::new();
    let creature = super::creatures::named(ask.creatures, name);
    let player = if creature.is_none() { super::whom(ask.here, ask.who.id, name).ok() } else { None };
    // where someone incognito is stays theirs, on what they ride too
    let sat = creature.map_or(player.map(|p| p.id), |c| c.rider);
    let hidden = ask.here.iter().any(|p| Some(p.id) == sat && p.quiet && !host && p.id != ask.who.id);
    if let Some(c) = creature {
        all.insert("kind".into(), json!(c.kind));
        all.insert("creation".into(), json!(c.creation));
    }
    if let Some(p) = player {
        all.insert("name".into(), json!(p.name));
        all.insert("mode".into(), json!(if p.watching { "spectator" } else if p.survival { "survival" } else { "creative" }));
        all.insert("level".into(), json!(p.level));
    }
    if let Some(at) = creature.map(|c| c.pos).or(player.map(|p| p.pos)).filter(|_| !hidden) {
        all.insert("pos".into(), place(at));
    }
    ask.marks.about(them, &mut all);
    if let Some(d) = ask.marks.data(&them.key) {
        all.insert("data".into(), d.clone());
    }
    Json::Object(all)
}

/// What's at a path, if anything is.
pub fn at<'a>(all: &'a Json, path: &[Into]) -> Option<&'a Json> {
    path.iter().try_fold(all, |v, p| match p {
        Into::Key(k) => v.as_object()?.get(k),
        Into::At(n) => {
            let list = v.as_array()?;
            list.get(place_in(*n, list.len())?)
        }
    })
}

fn place_in(n: i32, len: usize) -> Option<usize> {
    let i = if n < 0 { len as i64 + i64::from(n) } else { i64::from(n) };
    (0..len as i64).contains(&i).then_some(i as usize)
}

/// Whether `/execute if data` finds something there.
pub fn there(on: &On, path: &str, run: &Run, ask: &Asked) -> Result<bool, String> {
    // someone who isn't here has none, but a place nobody may ask of isn't an answer
    let all = match view(on, run, ask) {
        Ok((all, _)) => all,
        Err(_) if matches!(on, On::One(_)) => return Ok(false),
        Err(why) => return Err(why),
    };
    let path = path::read(path).ok_or("That isn't a path.")?;
    Ok(if path.is_empty() { all.as_object().is_some_and(|o| !o.is_empty()) } else { at(&all, &path).is_some() })
}

/// The same, on what an argument says.
pub fn there_for(who: &Value, path: &str, run: &Run, ask: &Asked) -> Result<bool, String> {
    let name = match who {
        Value::Select(s) => match super::execute::find(s, run, ask) {
            Ok(found) => super::execute::name_of(found[0].who()),
            Err(why) if s.needs_place() && run.asks_from_here().is_err() => return Err(why),
            Err(_) => return Ok(false),
        },
        Value::Player(name) | Value::Text(name) => name.clone(),
        _ => return Ok(false),
    };
    there(&On::One(name), path, run, ask)
}

/// Data as it's typed: JSON, or a word or a few without quotes.
fn typed(text: &str) -> Result<Json, String> {
    match serde_json::from_str(text) {
        Ok(v) => Ok(v),
        Err(_) if !text.starts_with(['{', '[', '"']) => Ok(Json::String(text.to_string())),
        Err(e) => Err(format!("That isn't written right near letter {}: a map is {{\"open\": true}}, a list [1, 2], and names go in quotes.", e.column())),
    }
}

/// Whether all of it may be kept: names a path can say, and no deeper than
/// one goes.
fn fine(v: &Json, deep: usize) -> Result<(), String> {
    if deep > DEEP {
        return Err(format!("That's more than {DEEP} deep."));
    }
    match v {
        Json::Array(all) => all.iter().try_for_each(|v| fine(v, deep + 1)),
        Json::Object(all) => all.iter().try_for_each(|(k, v)| {
            if !path::is_key(k) {
                return Err(format!("\"{}\" can't be a name here: letters, digits, _, - and +, up to 32.", k.chars().take(30).collect::<String>()));
            }
            fine(v, deep + 1)
        }),
        _ => Ok(()),
    }
}

/// Every word in it.
fn words<'a>(v: &'a Json, out: &mut Vec<&'a str>) {
    match v {
        Json::String(s) => out.push(s),
        Json::Array(all) => all.iter().for_each(|v| words(v, out)),
        Json::Object(all) => all.iter().for_each(|(k, v)| {
            out.push(k);
            words(v, out);
        }),
        _ => {}
    }
}

fn kind(v: &Json) -> &'static str {
    match v {
        Json::Object(_) => "a map",
        Json::Array(_) => "a list",
        Json::String(_) => "words",
        Json::Number(_) => "a number",
        Json::Bool(_) => "true or false",
        Json::Null => "nothing",
    }
}

/// How much of it there's room to say.
pub fn short(v: &str, most: usize) -> String {
    if v.chars().count() > most { format!("{}...", v.chars().take(most).collect::<String>()) } else { v.to_string() }
}

/// What `/data` comes to: words for whoever asked, or a change to make.
pub fn decide(asked: Ask, run: &Run, ask: &Asked, chat: &crate::chat::Chat) -> Result<Result<Change, (String, i64)>, String> {
    let read = |p: &str| path::read(p).ok_or_else(|| "That isn't a path.".to_string());
    let within = |name: &str, p: &[Into]| if p.is_empty() { name.to_string() } else { format!("{name}'s {}", path::write(p)) };
    let find = |on: &On, p: &str| -> Result<(Json, String), String> {
        let (all, name) = view(on, run, ask)?;
        let p = read(p)?;
        let v = at(&all, &p).cloned().ok_or_else(|| format!("There's no {} on {name}.", path::write(&p)))?;
        Ok((v, within(&name, &p)))
    };
    // where a change goes: only what's kept here for it
    let to = |on: &On, p: &str| -> Result<(String, String, String, Vec<Into>), String> {
        let home = ask.marks.home.clone();
        let p = read(p)?;
        match on {
            On::Storage(name) => {
                let (of, bare) = stored(ask, name)?;
                Ok((of, key_of(&bare), name.clone(), p))
            }
            On::One(name) => {
                let them = super::marks::holder(ask, name)?;
                match p.split_first() {
                    Some((Into::Key(k), rest)) if k == "data" => Ok((home, them.key, them.name, rest.to_vec())),
                    None => Ok((home, them.key, them.name, p)),
                    _ => Err("That's the game's own to say: only what's under data can be changed, like data.quest.".into()),
                }
            }
            On::Block(..) => Err("What's on a block can be read here, not changed.".into()),
        }
    };
    let mut change = match asked {
        Ask::List => {
            // the world's own aren't for a creation's maker
            let (own, scope) = (ask.scope().is_none() || ask.inside.is_some(), ask.scope());
            let made = ask.marks.creations().filter(|(c, _)| scope.is_none_or(|s| s.made(c))).flat_map(|(c, m)| m.stored().map(move |n| format!("{c}:{n}")));
            let names: Vec<String> = ask.marks.stored().filter(|_| own).map(str::to_string).chain(made).collect();
            return Ok(Err((if names.is_empty() { "Nothing's stored.".into() } else { format!("Stored: {}.", short(&names.join(", "), SHOWN)) }, names.len() as i64)));
        }
        Ask::Get(on, p) => {
            let (v, name) = find(&on, &p)?;
            // as a number: how long it is, where it isn't one
            let n = match &v {
                Json::Number(n) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0).floor() as i64),
                Json::Bool(b) => *b as i64,
                Json::String(s) => s.chars().count() as i64,
                Json::Array(a) => a.len() as i64,
                Json::Object(o) => o.len() as i64,
                Json::Null => 0,
            };
            return Ok(Err((format!("{name}: {}", short(&v.to_string(), SHOWN)), n)));
        }
        Ask::Remove(on, p) => {
            let (of, key, name, path) = to(&on, &p)?;
            Change { of, key, name, path, to: None }
        }
        Ask::Change(on, p, how, from) => {
            // a map merged into a player goes where theirs is kept
            let (of, key, name, path) = to(&on, &p)?;
            let v = match from {
                From::Typed(text) => typed(&text)?,
                From::Data(on, p) => find(&on, &p)?.0,
            };
            Change { of, key, name, path, to: Some((how, v)) }
        }
    };
    if let Some((_, v)) = &mut change.to {
        fine(v, change.path.len())?;
        let mut all = vec![];
        words(v, &mut all);
        // others read this, as they do a sign
        if ask.who.young && all.iter().any(|w| w.contains(char::is_whitespace)) {
            return Err("Younger players can keep single words here, not sentences.".into());
        }
        let plain = |w: &str| w.replace(['_', '-', '+'], " ");
        if all.iter().any(|w| chat.hides(w) || chat.hides(&plain(w))) || change.path.iter().any(|p| matches!(p, Into::Key(k) if chat.hides(&plain(k)))) || change.key.starts_with('@') && chat.hides(&plain(&change.name)) {
            return Err("Chat hides a word in that, so it can't be kept.".into());
        }
    }
    Ok(Ok(change))
}

/// Everything there after a change, or why it can't be made.
fn changed(was: Option<&Json>, c: &Change) -> Result<Json, String> {
    let mut all = was.cloned().unwrap_or_else(|| json!({}));
    let nothing = || format!("There's nothing there on {}.", c.name);
    let Some((how, v)) = &c.to else {
        let Some((last, before)) = c.path.split_last() else {
            return if was.is_some() { Ok(json!({})) } else { Err(nothing()) };
        };
        match (into(&mut all, before, false), last) {
            (Some(Json::Object(o)), Into::Key(k)) if o.contains_key(k) => _ = o.remove(k),
            (Some(Json::Array(a)), Into::At(n)) if place_in(*n, a.len()).is_some() => _ = a.remove(place_in(*n, a.len()).unwrap_or(0)),
            _ => return Err(nothing()),
        }
        return Ok(all);
    };
    if c.path.is_empty() && *how != How::Merge && !(*how == How::Set && v.is_object()) {
        return Err("All of it is a map: say a path to put that at.".into());
    }
    let place = into(&mut all, &c.path, true).ok_or_else(|| format!("There's no {} on {}, and what's in the way isn't a map or that far along a list.", path::write(&c.path), c.name))?;
    match how {
        How::Set => *place = v.clone(),
        How::Append | How::Prepend => {
            if place.is_null() {
                *place = json!([]);
            }
            let is = kind(place);
            let list = place.as_array_mut().ok_or_else(|| format!("{} on {} is {is}, not a list.", path::write(&c.path), c.name))?;
            list.insert(if *how == How::Append { list.len() } else { 0 }, v.clone());
        }
        How::Merge => {
            if place.is_null() {
                *place = json!({});
            }
            merge(place, v)?;
        }
    }
    Ok(all)
}

fn merge(to: &mut Json, from: &Json) -> Result<(), String> {
    let (Json::Object(a), Json::Object(b)) = (&mut *to, from) else { return Err("Only a map goes into a map.".into()) };
    for (k, v) in b {
        match a.get_mut(k) {
            Some(was) if was.is_object() && v.is_object() => merge(was, v)?,
            _ => _ = a.insert(k.clone(), v.clone()),
        }
    }
    Ok(())
}

/// The place at a path; `make` makes the maps on the way there.
fn into<'a>(all: &'a mut Json, path: &[Into], make: bool) -> Option<&'a mut Json> {
    path.iter().try_fold(all, |v, p| match p {
        Into::Key(k) => {
            if make && v.is_null() {
                *v = json!({});
            }
            let o = v.as_object_mut()?;
            if make { Some(o.entry(k.clone()).or_insert(Json::Null)) } else { o.get_mut(k) }
        }
        Into::At(n) => {
            let list = v.as_array_mut()?;
            let i = place_in(*n, list.len())?;
            list.get_mut(i)
        }
    })
}

/// Puts one thing where a path says, making what's on the way, or takes it
/// away: how an undo puts back what `differs` found.
pub fn put(all: &mut Json, path: &[Into], to: Option<Json>) {
    let Some((Into::Key(last), before)) = path.split_last() else {
        *all = to.filter(Json::is_object).unwrap_or_else(|| json!({}));
        return;
    };
    let mut v = all;
    for p in before {
        let Into::Key(k) = p else { return };
        if !v.is_object() {
            *v = json!({});
        }
        let Some(o) = v.as_object_mut() else { return };
        if to.is_none() && !o.contains_key(k) {
            return;
        }
        v = o.entry(k.clone()).or_insert(Json::Null);
    }
    if !v.is_object() && to.is_some() {
        *v = json!({});
    }
    if let Some(o) = v.as_object_mut() {
        match to {
            Some(to) => _ = o.insert(last.clone(), to),
            None => _ = o.remove(last),
        }
    }
}

/// The one place two differ, as far in as maps go.
fn differs<'a>(was: &'a Json, now: &'a Json) -> (Vec<Into>, Option<&'a Json>, Option<&'a Json>) {
    let (mut path, mut a, mut b) = (vec![], Some(was), Some(now));
    while let (Some(Json::Object(x)), Some(Json::Object(y))) = (a, b) {
        let mut keys: Vec<&String> = x.keys().chain(y.keys()).filter(|k| x.get(*k) != y.get(*k)).collect();
        keys.sort();
        keys.dedup();
        let [k] = keys[..] else { break };
        path.push(Into::Key(k.clone()));
        (a, b) = (x.get(k), y.get(k));
    }
    (path, a, b)
}

/// What a creation's own code sets at a place in something it stores: where
/// that is among the marks, and what's there then.
pub fn set(all: &Marks, of: &str, key: &str, name: &str, at: &[Into], to: Option<Json>) -> Result<(String, Option<String>), String> {
    let none = Marks::new(of, 0);
    let marks = if all.keeps(of) { all.at(of) } else { &none };
    let was = marks.data(key);
    // taking away what isn't there changes nothing
    if to.is_none() && was.and_then(|w| self::at(w, at)).is_none() {
        return Ok((path::write(at), None));
    }
    if let Some(v) = &to {
        fine(v, at.len())?;
    }
    let c = Change { of: of.into(), key: key.into(), name: name.into(), path: at.to_vec(), to: to.map(|v| (How::Set, v)) };
    let now = changed(was, &c)?;
    marks.room(key, &now)?;
    let empty = json!({});
    let (path, _, new) = differs(was.unwrap_or(&empty), &now);
    Ok((path::write(&path), new.map(Json::to_string)))
}

impl Hands<'_> {
    /// Changes what's kept, and notes what it was.
    pub(super) fn data(&mut self, by: u32, c: Change) -> Done {
        let all = self.marks();
        // one with nothing in it still has a creation's limits
        let none = Marks::new(&c.of, 0);
        let marks = if all.keeps(&c.of) { all.at(&c.of) } else { &none };
        let was = marks.data(&c.key);
        let now = match changed(was, &c).and_then(|now| marks.room(&c.key, &now).map(|_| now)) {
            Ok(now) => now,
            Err(why) => {
                self.tell(by, why);
                return Done::not();
            }
        };
        let empty = json!({});
        let (path, old, new) = differs(was.unwrap_or(&empty), &now);
        if old == new {
            self.tell(by, format!("Nothing changed: {} is like that already.", c.name));
            return Done::not();
        }
        let text = |v: Option<&Json>| v.map(Json::to_string);
        let mark = Mark { of: c.of.clone(), what: What::Data(path::write(&path)), who: c.key.clone(), name: if c.key.starts_with('p') { String::new() } else { c.name.clone() }, was: text(old), now: text(new) };
        drop(all);
        self.put_marks(vec![mark]);
        let place = if c.path.is_empty() { c.name.clone() } else { format!("{}'s {}", c.name, path::write(&c.path)) };
        let text = match (&c.to, at(&now, &c.path)) {
            (Some(_), Some(v)) => format!("{place} is {}.", short(&v.to_string(), 100)),
            _ => format!("Removed {place}."),
        };
        self.tell(by, text);
        Done::all(1)
    }
}
