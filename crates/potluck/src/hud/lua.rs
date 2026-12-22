//! `@potluck/hud` for creations: in a client half, the pieces a maker
//! builds a player's screen from; in the main file on the host, the values
//! they show and which screen is open.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use mlua::{Function, Lua, Table, Value};
use potluck_hud::{name_ok, Change, Kind, Piece, KINDS, MAX_DEPTH, MAX_PIECES, MAX_ROOTS, MAX_SCREENS};
use serde_json::Value as Json;

use crate::script::bad;

/// The most values one creation keeps on a player's screen, and how big one is.
pub const MAX_VALUES: usize = 64;
const MAX_VALUE: usize = 4096;

/// What a half changed about its player's screen since last asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// A piece of the HUD under its name, or gone.
    Root(String, Option<Arc<Piece>>),
    /// A value its pieces show, and the most it can be.
    Value(String, Option<(Json, Option<f64>)>),
    /// One of Potluck's own parts.
    Part(String, Option<Change>),
    /// The screen that's open, by name, as it looks now.
    Open(String, Arc<Piece>),
    Close,
}

/// A client half's screen: its pieces, screens and buttons.
#[derive(Default)]
pub struct Desk {
    roots: BTreeMap<String, (Arc<Piece>, Vec<u32>)>,
    /// Screens by name: a piece's table, or a function that makes one.
    screens: BTreeMap<String, Value>,
    /// What buttons do, by number.
    presses: BTreeMap<u32, Function>,
    next: u32,
    /// The screen open now, and its buttons.
    open: Option<(String, Vec<u32>)>,
    closed: Vec<Function>,
    /// Values it set itself, and what the host's half set (`Half::frame`).
    own: BTreeMap<String, Json>,
    pub host: BTreeMap<String, Json>,
    pub game: BTreeMap<String, Json>,
    pub said: Vec<Said>,
}

impl Desk {
    pub fn names(&self) -> Vec<String> {
        self.roots.keys().cloned().collect()
    }

    fn forget(&mut self, ids: &[u32]) {
        for i in ids {
            self.presses.remove(i);
        }
    }

    fn get(&self, name: &str) -> Option<Json> {
        self.own.get(name).or_else(|| self.host.get(name)).or_else(|| self.game.get(name)).cloned()
    }
}

/// A Luau value as JSON: a list where a table is one, and each function as
/// a number it's kept under in `f`.
fn json(v: &Value, depth: usize, f: &mut Vec<Function>, base: u32) -> mlua::Result<Json> {
    Ok(match v {
        Value::Nil => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Integer(i) => Json::from(*i),
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => Json::from(*n as i64),
        Value::Number(n) => serde_json::Number::from_f64(*n).map(Json::Number).ok_or_else(|| bad("that isn't a number a screen can show"))?,
        Value::String(s) => Json::String(s.to_string_lossy()),
        Value::Function(g) => {
            f.push(g.clone());
            Json::from(base + f.len() as u32 - 1)
        }
        Value::Table(t) => {
            // a piece in a piece is two tables deep: itself and its list
            if depth > MAX_DEPTH * 2 + 4 {
                return Err(bad("those tables go too deep (does one hold itself?)"));
            }
            let len = t.raw_len();
            let mut map = serde_json::Map::new();
            let mut list = vec![];
            for i in 1..=len {
                list.push(json(&t.raw_get(i)?, depth + 1, f, base)?);
            }
            for (k, v) in t.pairs::<Value, Value>().flatten() {
                if let Value::String(k) = k {
                    map.insert(k.to_string_lossy(), json(&v, depth + 1, f, base)?);
                }
            }
            if map.is_empty() && len > 0 { Json::Array(list) } else { Json::Object(map) }
        }
        Value::Vector(v) => serde_json::json!({ "x": v.x(), "y": v.y(), "z": v.z() }),
        _ => return Err(bad("a screen shows numbers, words, true or false and tables of those")),
    })
}

/// A plain value, with no functions in it, small enough to send.
pub fn plain(v: &Value) -> mlua::Result<Json> {
    let mut f = vec![];
    let j = json(v, 0, &mut f, 0)?;
    if !f.is_empty() {
        return Err(bad("a value can't hold a function"));
    }
    if serde_json::to_vec(&j).map_or(true, |b| b.len() > MAX_VALUE) {
        return Err(bad(format!("a value is at most {MAX_VALUE} letters long")));
    }
    Ok(j)
}

/// JSON back to Luau, lists included.
pub fn back(lua: &Lua, j: &Json) -> mlua::Result<Value> {
    Ok(match j {
        Json::Array(a) => {
            let t = lua.create_table()?;
            for (i, v) in a.iter().enumerate() {
                t.raw_set(i + 1, back(lua, v)?)?;
            }
            Value::Table(t)
        }
        Json::Object(o) => {
            let t = lua.create_table()?;
            for (k, v) in o {
                t.raw_set(k.as_str(), back(lua, v)?)?;
            }
            Value::Table(t)
        }
        j => crate::script::from_json(lua, j)?,
    })
}

fn named(name: &str, what: &str) -> mlua::Result<()> {
    if name_ok(name) { Ok(()) } else { Err(bad(format!("{what} is 1 to 32 letters, numbers, _ or - (not \"{name}\")"))) }
}

/// Reads a piece's table, keeping its buttons' functions.
fn piece(desk: &mut Desk, v: &Value, what: &str) -> mlua::Result<(Arc<Piece>, Vec<u32>)> {
    let mut f = vec![];
    let base = desk.next;
    let j = json(v, 0, &mut f, base)?;
    let p = Piece::read(&j, what).map_err(bad)?;
    if p.count() > MAX_PIECES {
        return Err(bad(format!("{what} is {} pieces, and the most is {MAX_PIECES}", p.count())));
    }
    let ids: Vec<u32> = (0..f.len() as u32).map(|i| base + i).collect();
    desk.next = desk.next.wrapping_add(f.len() as u32);
    for (i, g) in ids.iter().zip(f) {
        desk.presses.insert(*i, g);
    }
    Ok((Arc::new(p), ids))
}

/// Opens a screen, or draws the open one again: a function screen is asked
/// for how it looks now.
fn open(desk: &Mutex<Desk>, name: &str) -> mlua::Result<()> {
    let screen = desk.lock().unwrap().screens.get(name).cloned().ok_or_else(|| bad(format!("there's no screen called \"{name}\": make it with hud.screen(\"{name}\", ...)")))?;
    // its own code runs here, so nothing is held
    let table = match &screen {
        Value::Function(f) => f.call::<Value>(())?,
        v => v.clone(),
    };
    let mut d = desk.lock().unwrap();
    let (p, ids) = piece(&mut d, &table, name)?;
    if let Some((_, old)) = d.open.replace((name.to_string(), ids)) {
        d.forget(&old);
    }
    d.said.push(Said::Open(name.to_string(), p));
    Ok(())
}

/// The half's `@potluck/hud`.
pub fn half(lua: &Lua, desk: &Arc<Mutex<Desk>>) -> mlua::Result<Table> {
    let hud = lua.create_table()?;
    for (name, kind) in KINDS {
        let (name, holds) = (*name, kind.holds());
        hud.set(
            name,
            lua.create_function(move |lua, t: Option<Table>| {
                let t = match t {
                    Some(t) => t,
                    None => lua.create_table()?,
                };
                // the list part is what's in it: hud.row { a, b, gap = 4 }
                let list = lua.create_table()?;
                let n = t.raw_len();
                for i in 1..=n {
                    list.raw_set(i, t.raw_get::<Value>(i)?)?;
                }
                let out = lua.create_table()?;
                for (k, v) in t.pairs::<Value, Value>().flatten() {
                    if matches!(k, Value::String(_)) {
                        out.raw_set(k, v)?;
                    }
                }
                out.raw_set("kind", name)?;
                if n > 0 || holds && !out.contains_key("children")? {
                    if n > 0 && !holds {
                        return Err(bad(format!("a {name} holds no other pieces: put them in a row, column, grid or box")));
                    }
                    if n > 0 {
                        out.raw_set("children", list)?;
                    }
                }
                Ok(out)
            })?,
        )?;
    }
    hud.set(
        "bind",
        lua.create_function(|lua, (name, words): (String, Option<String>)| {
            named(&name, "a value's name")?;
            let t = lua.create_table()?;
            t.raw_set("bind", name)?;
            t.raw_set("words", words)?;
            Ok(t)
        })?,
    )?;
    let d = desk.clone();
    hud.set(
        "add",
        lua.create_function(move |_, (name, t): (String, Value)| {
            named(&name, "a piece's name")?;
            let mut d = d.lock().unwrap();
            if !d.roots.contains_key(&name) && d.roots.len() >= MAX_ROOTS {
                return Err(bad(format!("a HUD has at most {MAX_ROOTS} pieces standing on their own: put some in a row or a column, or hud.remove one")));
            }
            let (p, ids) = piece(&mut d, &t, &name)?;
            let mut button = false;
            p.each(&mut |c| button |= c.kind == Kind::Button);
            if button {
                d.forget(&ids);
                return Err(bad(format!("{name} has a button, and nobody can press one while they play: put it in a screen (hud.screen), or use an action (@potluck/input)")));
            }
            let total: usize = d.roots.iter().filter(|(n, _)| **n != name).map(|(_, r)| r.0.count()).sum::<usize>() + p.count();
            if total > MAX_PIECES {
                return Err(bad(format!("that makes {total} pieces on the screen, and the most is {MAX_PIECES}")));
            }
            // the same again draws nothing
            if d.roots.get(&name).is_none_or(|r| r.0 != p) {
                d.roots.insert(name.clone(), (p.clone(), ids));
                d.said.push(Said::Root(name, Some(p)));
            }
            Ok(())
        })?,
    )?;
    let d = desk.clone();
    hud.set(
        "remove",
        lua.create_function(move |_, name: String| {
            let mut d = d.lock().unwrap();
            if let Some((_, ids)) = d.roots.remove(&name) {
                d.forget(&ids);
                d.said.push(Said::Root(name, None));
            }
            Ok(())
        })?,
    )?;
    let d = desk.clone();
    hud.set(
        "set",
        lua.create_function(move |_, (name, value, max): (String, Value, Option<f64>)| {
            named(&name, "a value's name")?;
            let j = plain(&value)?;
            let mut d = d.lock().unwrap();
            if j.is_null() {
                if d.own.remove(&name).is_some() {
                    d.said.push(Said::Value(name, None));
                }
                return Ok(());
            }
            if !d.own.contains_key(&name) && d.own.len() >= MAX_VALUES {
                return Err(bad(format!("a creation keeps at most {MAX_VALUES} values on a screen")));
            }
            d.own.insert(name.clone(), j.clone());
            d.said.push(Said::Value(name, Some((j, max.filter(|m| m.is_finite() && *m > 0.0)))));
            Ok(())
        })?,
    )?;
    let d = desk.clone();
    hud.set(
        "get",
        lua.create_function(move |lua, name: String| {
            let v = d.lock().unwrap().get(&name);
            match v {
                Some(j) => back(lua, &j),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    let d = desk.clone();
    hud.set(
        "part",
        lua.create_function(move |_, (name, change): (String, Value)| {
            let c = if change.is_nil() { None } else { Some(Change::read(&name, &plain(&change)?).map_err(bad)?) };
            if potluck_hud::part(&name).is_none() {
                return Err(bad(Change::read(&name, &Json::Null).unwrap_err()));
            }
            d.lock().unwrap().said.push(Said::Part(name, c));
            Ok(())
        })?,
    )?;
    let d = desk.clone();
    hud.set(
        "screen",
        lua.create_function(move |_, (name, t): (String, Value)| {
            named(&name, "a screen's name")?;
            let is_open = {
                let mut d = d.lock().unwrap();
                if !d.screens.contains_key(&name) && d.screens.len() >= MAX_SCREENS {
                    return Err(bad(format!("a creation has at most {MAX_SCREENS} screens")));
                }
                match &t {
                    Value::Function(_) => {}
                    // read now, so a mistake is told where it was made
                    Value::Table(_) => {
                        let (_, ids) = piece(&mut d, &t, &name)?;
                        d.forget(&ids);
                    }
                    _ => return Err(bad("hud.screen takes a name and a piece, or a function that returns one")),
                }
                d.screens.insert(name.clone(), t);
                d.open.as_ref().is_some_and(|o| o.0 == name)
            };
            if is_open { open(&d, &name) } else { Ok(()) }
        })?,
    )?;
    let d = desk.clone();
    hud.set("open", lua.create_function(move |_, name: String| open(&d, &name))?)?;
    let d = desk.clone();
    hud.set(
        "refresh",
        lua.create_function(move |_, ()| {
            let name = d.lock().unwrap().open.as_ref().map(|o| o.0.clone());
            match name {
                Some(n) => open(&d, &n),
                None => Ok(()),
            }
        })?,
    )?;
    let d = desk.clone();
    hud.set("close", lua.create_function(move |_, ()| close(&d, true))?)?;
    let d = desk.clone();
    hud.set("opened", lua.create_function(move |_, ()| Ok(d.lock().unwrap().open.as_ref().map(|o| o.0.clone())))?)?;
    let d = desk.clone();
    hud.set(
        "closed",
        lua.create_function(move |_, f: Function| {
            let mut d = d.lock().unwrap();
            if d.closed.len() >= crate::script::MAX_HANDLERS {
                return Err(bad("that's too many hud.closed handlers"));
            }
            d.closed.push(f);
            Ok(())
        })?,
    )?;
    Ok(hud)
}

/// Closes the open screen, and tells the creation which it was. `say` when
/// the creation asked, rather than the player or the host.
pub fn close(desk: &Mutex<Desk>, say: bool) -> mlua::Result<()> {
    let (was, tell) = {
        let mut d = desk.lock().unwrap();
        let Some((name, ids)) = d.open.take() else { return Ok(()) };
        d.forget(&ids);
        if say {
            d.said.push(Said::Close);
        }
        (name, d.closed.clone())
    };
    for f in tell {
        f.call::<()>(was.as_str())?;
    }
    Ok(())
}

/// Opens a screen the host asked for. One it hasn't got is left alone: the
/// half may not have made it yet, and makes it another time.
pub fn open_for_host(desk: &Mutex<Desk>, name: &str) -> mlua::Result<()> {
    if !desk.lock().unwrap().screens.contains_key(name) {
        return Ok(());
    }
    open(desk, name)
}

/// The player pressed a button: its function runs, and a screen made by a
/// function is drawn again to show what changed.
pub fn press(desk: &Mutex<Desk>, id: u32) -> mlua::Result<()> {
    let f = desk.lock().unwrap().presses.get(&id).cloned();
    let Some(f) = f else { return Ok(()) };
    f.call::<()>(())?;
    let again = {
        let d = desk.lock().unwrap();
        d.open.as_ref().filter(|o| matches!(d.screens.get(&o.0), Some(Value::Function(_)))).map(|o| o.0.clone())
    };
    match again {
        Some(n) => open(desk, &n),
        None => Ok(()),
    }
}
