//! Commands from a creation's code (docs/commands-plan.md, section 8):
//! `@potluck/command` runs one by the creation's own rights, as a line of its
//! functions is, answers the creation's own commands (`[commands.start]` with
//! no `run`) and reads and keeps its scores, tags and data.
//!
//! A line waits for the next frame and goes the way every function does
//! (`functions::run`), so it's in the log, in an entry a minute, and can be
//! undone. What it came to goes back to the code on its next tick.

use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use mlua::{Function, Lua, Table, Value};
use potluck_commands::path::{self, is_storage};
use serde_json::Value as Json;

use super::data;
use super::made::Made;
use super::marks::{Holder, Mark, What, MAX_SCORE};
use super::undo::Work;
use super::{Done, Hands};
use crate::chat::MAX_COMMAND;
use crate::script::{bad, player_table, vec_of, GameShared, Waiting};

/// Lines of one creation's that wait to run.
const MOST: usize = 64;

/// A command a creation's code asked for.
#[derive(Clone, Debug)]
pub struct Line {
    /// Whose.
    pub home: String,
    pub text: String,
    /// The player it runs as, and where, if it says.
    pub player: Option<u32>,
    pub at: Option<Vec3>,
    /// What its answer goes by.
    pub ask: u64,
}

/// What one came to.
#[derive(Clone, Debug, Default)]
pub struct Went {
    pub home: String,
    pub ask: u64,
    pub ok: bool,
    /// How many commands it came to that worked, one for each it was about.
    pub count: u32,
    pub why: Option<String>,
}

/// Lines waiting for the next frame, and answers for the next tick.
#[derive(Default)]
pub struct Lines {
    next: u64,
    pub lines: Vec<Line>,
    pub went: Vec<Went>,
}

impl Lines {
    /// A creation stopped.
    pub fn forget(&mut self, id: &str) {
        self.lines.retain(|l| l.home != id);
        self.went.retain(|w| w.home != id);
    }
}

/// Plain JSON, as `/data` keeps it: a list stays one.
fn to_json(v: &Value, deep: u32) -> mlua::Result<Json> {
    Ok(match v {
        _ if deep > 16 => return Err(bad("that's too many tables inside each other")),
        Value::Nil => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Integer(n) => Json::from(*n),
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => Json::from(*n as i64),
        Value::Number(n) => serde_json::Number::from_f64(*n).map(Json::Number).ok_or_else(|| bad("a number there isn't one that can be kept"))?,
        Value::String(s) => Json::String(s.to_str()?.to_string()),
        Value::Table(t) if t.raw_len() > 0 => Json::Array(t.sequence_values::<Value>().map(|v| to_json(&v?, deep + 1)).collect::<mlua::Result<_>>()?),
        Value::Table(t) => Json::Object(t.pairs::<Value, Value>().map(|p| {
            let (Value::String(k), v) = p? else { return Err(bad("a table to keep is a list, or has names for keys")) };
            Ok((k.to_str()?.to_string(), to_json(&v, deep + 1)?))
        }).collect::<mlua::Result<_>>()?),
        _ => return Err(bad("only true and false, numbers, words and tables of them can be kept")),
    })
}

fn from_json(lua: &Lua, j: &Json) -> mlua::Result<Value> {
    Ok(match j {
        Json::Null => Value::Nil,
        Json::Bool(b) => Value::Boolean(*b),
        Json::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        Json::String(s) => Value::String(lua.create_string(s)?),
        Json::Array(all) => Value::Table(lua.create_sequence_from(all.iter().map(|v| from_json(lua, v)).collect::<mlua::Result<Vec<_>>>()?)?),
        Json::Object(all) => {
            let t = lua.create_table()?;
            for (k, v) in all {
                t.set(k.as_str(), from_json(lua, v)?)?;
            }
            Value::Table(t)
        }
    })
}

/// Whose score or tag: a player here, or a name made up after a `#`.
fn holder(sh: &GameShared, who: &Value) -> mlua::Result<Holder> {
    let id = match who {
        Value::String(s) => {
            let s = s.to_str()?.to_string();
            let fine = s.strip_prefix('#').is_some_and(|n| path::is_key(n));
            return if fine { Ok(Holder { key: s.clone(), name: s }) } else { Err(bad("scores and tags are a player's, or a made-up name's like \"#round\"")) };
        }
        Value::Integer(i) => *i as u32,
        Value::Number(n) => *n as u32,
        // a creature has an id as well
        Value::Table(t) if t.get::<Option<Value>>("kind")?.is_none_or(|v| v.is_nil()) => t.get::<Option<u32>>("id")?.ok_or_else(|| bad("that isn't a player"))?,
        _ => return Err(bad("that isn't a player")),
    };
    let name = sh.names.get(&id).ok_or_else(|| bad("that player isn't here"))?.trim().to_string();
    Ok(Holder { key: format!("p:{name}"), name })
}

/// A name of the creation's own, without its id.
fn named(what: &str, name: &str) -> mlua::Result<String> {
    if is_storage(name) && !name.contains(':') { Ok(name.to_string()) } else { Err(bad(format!("{what} is letters, digits, _, - and +, up to 32"))) }
}

impl GameShared {
    /// Keeps something a creation's code says, of its own.
    fn keep(&mut self, home: &str, what: What, who: &str, now: Option<String>) -> mlua::Result<()> {
        self.put_mark(Mark { of: home.into(), what, who: who.into(), name: String::new(), was: None, now }).map(|_| ()).map_err(bad)
    }
}

/// `@potluck/command`, for one creation.
pub fn module(lua: &Lua, shared: &Arc<Mutex<GameShared>>, waiting: &Arc<Mutex<Waiting>>, creation: &crate::creations::Creation) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let home = creation.id.clone();
    // answers one of its commands that has no function
    let (w, all) = (waiting.clone(), creation.manifest.commands.clone());
    t.set("on", lua.create_function(move |_, (name, f): (String, Function)| {
        match all.get(&name) {
            None => return Err(bad(format!("there's no [commands.{name}] in potluck.toml"))),
            Some(d) if !d.run.is_empty() => return Err(bad(format!("[commands.{name}] runs the function {}: leave `run` out for code to answer it", d.run))),
            _ => {}
        }
        w.lock().unwrap().answers_to.insert(name, f);
        Ok(())
    })?)?;
    let (sh, w, me) = (shared.clone(), waiting.clone(), home.clone());
    t.set("run", lua.create_function(move |_, (text, opts, done): (String, Option<Table>, Option<Function>)| {
        let text = text.trim().trim_start_matches('/').to_string();
        if text.is_empty() || text.contains(['\n', '\r']) || text.chars().count() > MAX_COMMAND {
            return Err(bad(format!("command.run takes one command, {MAX_COMMAND} letters at most")));
        }
        let (mut player, mut at) = (None, None);
        if let Some(o) = opts {
            player = match o.get::<Value>("player")? {
                Value::Nil => None,
                v => Some(crate::script::pid_of(&v)?),
            };
            at = match o.get::<Value>("at")? {
                Value::Nil => None,
                v => Some(vec_of(&v).filter(|p| p.is_finite()).ok_or_else(|| bad("command.run's `at` is a position"))?),
            };
        }
        let mut sh = sh.lock().unwrap();
        if sh.code.lines.iter().filter(|l| l.home == me).count() >= MOST {
            return Ok(false);
        }
        sh.code.next += 1;
        let ask = sh.code.next;
        sh.code.lines.push(Line { home: me.clone(), text, player, at, ask });
        drop(sh);
        if let Some(f) = done {
            w.lock().unwrap().went.insert(ask, f);
        }
        Ok(true)
    })?)?;
    // scores
    let (sh, me) = (shared.clone(), home.clone());
    t.set("score", lua.create_function(move |_, (who, objective): (Value, String)| {
        let mut sh = sh.lock().unwrap();
        let who = holder(&sh, &who)?;
        Ok(sh.marks().at(&me).score(&who, &objective))
    })?)?;
    let set = |add: bool| {
        let (sh, me) = (shared.clone(), home.clone());
        lua.create_function(move |_, (who, objective, n): (Value, String, Option<f64>)| {
            if n.is_some_and(|n| !n.is_finite()) || add && n.is_none() {
                return Err(bad("a score is a whole number"));
            }
            let objective = named("an objective's name", &objective)?;
            let mut sh = sh.lock().unwrap();
            let who = holder(&sh, &who)?;
            let n = n.map(|n| n.round().clamp(-MAX_SCORE as f64, MAX_SCORE as f64) as i64);
            let (is, new) = {
                let all = sh.marks();
                (all.at(&me).score(&who, &objective), !all.at(&me).has_objective(&objective))
            };
            let n = n.map(|n| (n + if add { is.unwrap_or(0) } else { 0 }).clamp(-MAX_SCORE, MAX_SCORE));
            if new && n.is_some() {
                sh.keep(&me, What::Objective(objective.clone()), "", Some(String::new()))?;
            }
            sh.keep(&me, What::Score(objective), &who.key, n.map(|n| n.to_string()))?;
            Ok(n)
        })
    };
    t.set("set_score", set(false)?)?;
    t.set("add_score", set(true)?)?;
    // tags
    let (sh, me) = (shared.clone(), home.clone());
    t.set("tagged", lua.create_function(move |_, (who, tag): (Value, String)| {
        let mut sh = sh.lock().unwrap();
        let who = holder(&sh, &who)?;
        Ok(sh.marks().at(&me).has_tag(&who, &tag))
    })?)?;
    let (sh, me) = (shared.clone(), home.clone());
    t.set("tag", lua.create_function(move |_, (who, tag, on): (Value, String, Option<bool>)| {
        let tag = named("a tag", &tag)?;
        let mut sh = sh.lock().unwrap();
        let who = holder(&sh, &who)?;
        sh.keep(&me, What::Tag(tag), &who.key, on.unwrap_or(true).then(String::new))
    })?)?;
    // data
    let place = |p: &Option<String>| -> mlua::Result<Vec<path::Into>> { p.as_deref().filter(|p| !p.is_empty()).map_or(Ok(vec![]), |p| path::read(p).ok_or_else(|| bad(format!("\"{p}\" isn't a place in some data: that's like doors.north or rounds[0]")))) };
    let (sh, me) = (shared.clone(), home.clone());
    t.set("data", lua.create_function(move |lua, (name, at): (String, Option<String>)| {
        let (key, at) = (data::key_of(&named("a name for data", &name)?), place(&at)?);
        let all = sh.lock().unwrap().marks();
        all.at(&me).data(&key).and_then(|d| data::at(d, &at)).map_or(Ok(Value::Nil), |v| from_json(lua, v))
    })?)?;
    let (sh, me) = (shared.clone(), home);
    t.set("set_data", lua.create_function(move |_, (name, at, to): (String, Option<String>, Value)| {
        let (key, at) = (data::key_of(&named("a name for data", &name)?), place(&at)?);
        let to = if to.is_nil() { None } else { Some(to_json(&to, 0)?) };
        let mut sh = sh.lock().unwrap();
        let (path, now) = {
            let all = sh.marks();
            data::set(&all, &me, &key, &name, &at, to).map_err(bad)?
        };
        sh.keep(&me, What::Data(path), &key, now)
    })?)?;
    Ok(t)
}

impl Hands<'_> {
    /// One of a creation's commands that its code answers.
    pub(super) fn answered(&mut self, by: u32, asked: &Made, who: Option<u32>) -> Done {
        let (home, name) = asked.function.split_once(':').unwrap_or((&asked.function, ""));
        let (home, name) = (home.to_string(), name.trim_start_matches(super::made::CODE).to_string());
        match self.scripts.answer_command(self.voxels, self.herd, &home, &name, who, asked) {
            Ok((ok, text)) => {
                if let Some(t) = text {
                    self.tell(by, t);
                }
                if ok { Done::all(1) } else { Done::not() }
            }
            Err(why) => {
                self.tell(by, why);
                Done::not()
            }
        }
    }
}

impl crate::script::Scripts {
    /// Has a creation's code answer one of its commands: whether it worked,
    /// and what it says.
    fn answer_command(&mut self, voxels: &mut crate::world::Voxels, herd: &mut crate::creatures::Herd, home: &str, name: &str, who: Option<u32>, asked: &Made) -> Result<(bool, Option<String>), String> {
        let nobody = || format!("{} isn't ready: nothing in its creation's code answers it.", asked.how);
        let f = self.vms.get(home).filter(|vm| !vm.paused).and_then(|vm| vm.answers_to(name)).ok_or_else(nobody)?;
        let players = self.players.clone();
        let p = who.and_then(|id| players.iter().find(|p| p.id == id));
        let r = self.in_code(voxels, herd, home, |lua| {
            let args = lua.create_table()?;
            for (k, v) in &asked.given {
                let it = players.iter().find(|p| asked.is_player(k) && p.name.trim() == v.trim());
                match (it, v.parse::<f64>()) {
                    (Some(p), _) => args.set(k.as_str(), player_table(lua, p)?)?,
                    (_, Ok(n)) if asked.is_number(k) => args.set(k.as_str(), n)?,
                    _ => args.set(k.as_str(), v.as_str())?,
                }
            }
            let p = p.map(|p| player_table(lua, p)).transpose()?;
            // nothing, words that say how it went, or false and why it didn't
            f.call::<(Value, Option<String>)>((p, args))
        });
        let short = |t: String| crate::chat::tidy(&t).chars().take(200).collect::<String>();
        match r {
            Ok((Value::Boolean(false), why)) => Ok((false, Some(why.map_or_else(|| format!("{} didn't work.", asked.how), short)))),
            Ok((Value::String(s), _)) => Ok((true, Some(short(s.to_string_lossy())))),
            Ok((_, text)) => Ok((true, text.map(short).or_else(|| (!asked.playing).then(|| format!("Ran {}.", asked.how))))),
            // what went wrong is its maker's to read, in Look inside
            Err(_) => Err(format!("{} didn't work: its code stopped with a mistake.", asked.how)),
        }
    }
}

/// What a run of a creation's own lines did, for its entry in the log: each
/// line once, as one text.
#[derive(Default)]
pub struct Said {
    lines: Vec<String>,
}

impl Said {
    /// The most different lines an entry keeps.
    const MOST: usize = 256;

    pub fn hear(&mut self, line: &str) {
        if self.lines.len() < Said::MOST && !self.lines.iter().any(|l| l == line) {
            self.lines.push(line.to_string());
        }
    }

    /// Keeps them with the entry, before it ends.
    pub fn keep(&mut self, name: &str, work: &mut Work) {
        if self.lines.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.lines).join("\n");
        let hash = super::functions::hash(&text);
        work.log.keep_text(&hash, &text);
        work.ran.get_or_insert_default().files.insert(name.to_string(), hash);
    }
}
