//! Commands that change many blocks, and putting them back
//! (docs/commands-plan.md, section 11).
//!
//! `/setblock`, `/fill` and `/undo` hand the host a `Job`. Everything one
//! line comes to is a `Work`, done a little every frame (`Work::step`) so a
//! big one never holds the world up. While it goes, `Voxels::noting` keeps
//! what was in every cell it changed, signs and shelves with what they held,
//! and that's kept beside the command log by the command's number
//! (`cmdlog::CommandLog::keep_undo`).
//!
//! Undoing is a command like any other: it's noted too, so it can be undone.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::blocks::{self, BlockId, AIR};
use crate::cmdlog::{CommandLog, Person, Undoes, Went};
use crate::holders::Note;
use crate::world::Voxels;

/// The most blocks one command may change.
pub const MAX_CHANGE: i64 = 32_768;
/// The most of a frame changing them takes.
const SLICE: Duration = Duration::from_millis(3);
/// The most lines waiting for their blocks at once.
pub const MAX_WORK: usize = 4;
/// The most commands `/undo` puts back at once.
const MAX_UNDONE: usize = 50;
/// How long `/undo confirm` waits for, in seconds.
const ASKED_FOR: f64 = 60.0;

// ---------- what was there ----------

/// One cell that changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub p: IVec3,
    pub was: BlockId,
    pub now: BlockId,
    /// It looks the same to someone who isn't told where ores are, so
    /// nobody's told it changed.
    pub quiet: bool,
}

/// What `Voxels::set` keeps while a command changes the world.
#[derive(Clone, Debug, Default)]
pub struct Noting {
    pub cells: Vec<Cell>,
    /// What blocks that went were holding.
    pub held: Vec<(IVec3, Note)>,
}

impl Noting {
    /// What it came to: each cell once, as it was first and is now (a
    /// door's halves change twice), without those that are as they were.
    fn net(self) -> Noting {
        let mut at: HashMap<IVec3, usize> = HashMap::new();
        let mut cells: Vec<Cell> = vec![];
        for c in self.cells {
            let i = *at.entry(c.p).or_insert(cells.len());
            match cells.get_mut(i) {
                Some(old) => (old.now, old.quiet) = (c.now, old.quiet && c.quiet),
                None => cells.push(c),
            }
        }
        cells.retain(|c| c.was != c.now);
        Noting { cells, held: self.held }
    }
}

/// What a command changed, as it's kept.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Undo {
    /// The commands this one undid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undid: Vec<u64>,
    /// The blocks in it by name, since a creation's can change numbers.
    names: Vec<(BlockId, String)>,
    /// Cells next to each other along x: the first, how many, what was
    /// there, what is, and whether it's `quiet`.
    cells: Vec<(i32, i32, i32, u32, BlockId, BlockId, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    held: Vec<([i32; 3], Note)>,
}

impl Undo {
    pub fn new(n: Noting, undid: Vec<u64>) -> Undo {
        let mut out = Undo { undid, held: n.held.into_iter().map(|(p, n)| (p.to_array(), n)).collect(), ..default() };
        for c in &n.cells {
            for id in [c.was, c.now] {
                if !out.names.iter().any(|(b, _)| *b == id) {
                    out.names.push((id, blocks::block(id).name.to_string()));
                }
            }
            match out.cells.last_mut() {
                Some((x, y, z, n, was, now, quiet)) if (*x + *n as i32, *y, *z) == (c.p.x, c.p.y, c.p.z) && (*was, *now, *quiet) == (c.was, c.now, c.quiet) => *n += 1,
                _ => out.cells.push((c.p.x, c.p.y, c.p.z, 1, c.was, c.now, c.quiet)),
            }
        }
        out
    }

    /// Every cell, with blocks by the numbers they
    /// have now; ones this world hasn't got any more are left out.
    fn back(&self) -> Vec<Cell> {
        let ids: HashMap<BlockId, Option<BlockId>> = self.names.iter().map(|(id, name)| (*id, if blocks::block(*id).name == name { Some(*id) } else { blocks::by_name(name) })).collect();
        let id = |b: BlockId| ids.get(&b).copied().flatten();
        let mut out = vec![];
        for &(x, y, z, n, was, now, quiet) in &self.cells {
            if let (Some(was), Some(now)) = (id(was), id(now)) {
                out.extend((0..n as i32).map(|i| Cell { p: IVec3::new(x + i, y, z), was, now, quiet }));
            }
        }
        out
    }
}

// ---------- the work ----------

/// Which cells of a box `/fill` changes, and to what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// All of them.
    All,
    /// Only the empty ones.
    Keep,
    /// The outside, and nothing inside.
    Hollow,
    /// The outside; the inside stays.
    Outline,
    /// Only where this block is.
    Only(BlockId),
}

#[derive(Clone, Debug)]
pub enum Job {
    /// Puts a block in a box of cells. `sees`: hidden ores count as ores,
    /// not as the rock they're shown as.
    Fill { lo: IVec3, hi: IVec3, block: BlockId, how: How, sees: bool, at: i64 },
    /// Puts back what a command changed.
    Back { cells: Vec<Cell>, held: HashMap<IVec3, Note>, force: bool, at: usize },
}

impl Job {
    pub fn fill(lo: IVec3, hi: IVec3, block: BlockId, how: How, sees: bool) -> Job {
        Job::Fill { lo, hi, block, how, sees, at: 0 }
    }

    pub fn back(undo: &Undo, force: bool) -> Job {
        Job::Back { cells: undo.back(), held: undo.held.iter().rev().map(|(p, n)| (IVec3::from_array(*p), n.clone())).collect(), force, at: 0 }
    }

    /// How many blocks a new command may come to change with this.
    pub fn size(&self) -> i64 {
        match self {
            Job::Fill { lo, hi, .. } => volume(*lo, *hi),
            Job::Back { .. } => 0,
        }
    }

    /// Does one cell. False once there are none left.
    fn one(&mut self, v: &mut Voxels, stayed: &mut u32) -> bool {
        match self {
            Job::Fill { lo, hi, block, how, sees, at } => {
                if *at >= volume(*lo, *hi) {
                    return false;
                }
                let size = (*hi - *lo + 1).as_i64vec3();
                let p = *lo + IVec3::new((*at % size.x) as i32, (*at / (size.x * size.z)) as i32, (*at / size.x % size.z) as i32);
                *at += 1;
                let outside = p.cmpeq(*lo).any() || p.cmpeq(*hi).any();
                let there = if *sees { v.known(p) } else { v.shown(p) };
                let to = match how {
                    How::All => *block,
                    How::Keep if v.at(p) == AIR => *block,
                    How::Hollow => if outside { *block } else { AIR },
                    How::Outline if outside => *block,
                    How::Only(b) if there.is_some_and(|t| blocks::base(t) == blocks::base(*b)) => *block,
                    _ => return true,
                };
                v.place(p, to);
            }
            Job::Back { cells, held, force, at } => {
                let Some(c) = cells.get(*at).copied() else { return false };
                *at += 1;
                v.ensure(crate::world::key_of(c.p.x, c.p.z));
                if *force || v.at(c.p) == c.now {
                    // what nobody was told of, they aren't now
                    if v.set(c.p, c.was) && let Some(n) = v.noting.as_mut().and_then(|n| n.cells.last_mut()) {
                        n.quiet |= c.quiet;
                    }
                    if let Some(n) = held.get(&c.p).filter(|_| v.at(c.p) == c.was) {
                        v.set_note(c.p, n.clone());
                    }
                } else if !c.quiet {
                    *stayed += 1;
                }
            }
        }
        true
    }
}

pub fn volume(lo: IVec3, hi: IVec3) -> i64 {
    (hi - lo + 1).as_i64vec3().element_product()
}

/// Everything one line changes, from when it's decided until it's done.
pub struct Work {
    /// The command's number in the log, and the log itself: the world may
    /// be left before this is over.
    pub id: u64,
    pub log: CommandLog,
    pub by: Person,
    /// Who typed it, and the console's line it answers.
    pub who: u32,
    pub console: Option<u64>,
    /// How the rest of the line went.
    pub done: super::Done,
    pub jobs: Vec<Job>,
    /// The commands this undoes.
    pub undid: Vec<u64>,
    noted: Noting,
    stayed: u32,
}

impl Work {
    pub fn new(id: u64, log: CommandLog, by: Person, who: u32, console: Option<u64>, done: super::Done, jobs: Vec<Job>, undid: Vec<u64>) -> Work {
        Work { id, log, by, who, console, done, jobs, undid, noted: Noting::default(), stayed: 0 }
    }

    /// Goes on for a little of this frame. True once it's all done.
    pub fn step(&mut self, v: &mut Voxels) -> bool {
        let t = Instant::now();
        let dropped = v.dropped.len();
        v.noting = Some(std::mem::take(&mut self.noted));
        let mut n = 0u32;
        let over = loop {
            let Some(job) = self.jobs.first_mut() else { break true };
            if !job.one(v, &mut self.stayed) {
                self.jobs.remove(0);
            }
            n += 1;
            if n.is_multiple_of(64) && t.elapsed() > SLICE {
                break false;
            }
        };
        self.noted = v.noting.take().unwrap_or_default();
        // what they held is kept with the undo, and isn't anyone's to pick up
        v.dropped.truncate(dropped);
        over
    }

    /// Writes down what it changed, and says how it went.
    pub fn end(self) -> String {
        let Work { id, log, by, undid, noted, stayed, done, .. } = self;
        let noted = noted.net();
        let count = noted.cells.iter().filter(|c| !c.quiet).count() as u32;
        let kept = noted.cells.is_empty() || match log.keep_undo(id, &by, &Undo::new(noted, undid.clone())) {
            Ok(()) => true,
            Err(e) => {
                warn!("What command {id} changed couldn't be kept: {e}");
                false
            }
        };
        log.finish_undo(id, Went { ok: done.ok, count: count + done.count, why: None }, undid.clone());
        let blocks = |n: u32| if n == 1 { "1 block".to_string() } else { format!("{n} blocks") };
        let mut text = match (count, undid.is_empty()) {
            (0, true) => "Nothing changed: it's like that already.".to_string(),
            (n, true) => format!("Changed {}.", blocks(n)),
            (0, false) => "There was nothing to put back.".to_string(),
            (n, false) => format!("Put back {}.", blocks(n)),
        };
        if stayed > 0 {
            text += &format!(" {} changed since, and stayed.", blocks(stayed));
        }
        if !kept {
            text += " What was there couldn't be written down, so this can't be undone.";
        } else if count > 0 {
            text += &format!(" /undo {id} puts {} back.", if undid.is_empty() { "what was there" } else { "it" });
        }
        text
    }
}

// ---------- asking for it ----------

/// What `/undo` is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    /// Do what the last one said.
    Confirm,
    /// The newest that isn't an undo and hasn't been undone.
    Last { force: bool },
    One { id: u64, force: bool },
    /// Everything by someone, since some seconds ago.
    By { name: String, since: Option<i64>, force: bool },
}

/// An `/undo` someone's been shown and hasn't said yes to.
#[derive(Clone, Debug)]
pub struct Shown {
    ids: Vec<u64>,
    force: bool,
    at: f64,
}

/// Finds what to undo and says what that would do.
pub fn show(log: &CommandLog, v: &Voxels, which: Which, now: f64) -> Result<(Shown, String), String> {
    let mut all = log.undos();
    all.retain(|u| match &which {
        Which::One { id, .. } => u.id == *id,
        _ => !u.undone && !u.is_undo,
    });
    let force = match &which {
        Which::Confirm => false,
        Which::Last { force } => {
            all.truncate(1);
            *force
        }
        Which::One { id, force } => {
            match all.first() {
                None => return Err(format!("There's nothing to put back for command {id}. Only what commands do to blocks can be undone, for {} days.", crate::cmdlog::KEEP_UNDO_DAYS)),
                Some(Undoes { undone: true, .. }) => return Err(format!("Command {id} is undone already.")),
                _ => {}
            }
            *force
        }
        Which::By { name, since, force } => {
            let who = log.called(name);
            let from = since.map_or(i64::MIN, |s| crate::hosting::now() - s);
            all.retain(|u| who.contains(&u.by) && u.at >= from);
            *force
        }
    };
    if all.is_empty() {
        return Err("There's nothing like that to undo.".into());
    }
    if all.len() > MAX_UNDONE {
        return Err(format!("That's {} commands, and {MAX_UNDONE} at once is the most: say since when, like since=1h.", all.len()));
    }
    let ids: Vec<u64> = all.iter().map(|u| u.id).collect();
    // each as the world is once the ones before it are back
    let mut then: HashMap<IVec3, BlockId> = HashMap::new();
    let (mut back, mut stay) = (0u32, 0u32);
    for id in &ids {
        for c in log.undo(*id)?.back() {
            let there = then.get(&c.p).copied().or_else(|| v.known(c.p));
            if force || there.is_none_or(|b| b == c.now) {
                then.insert(c.p, c.was);
                back += u32::from(!c.quiet);
            } else {
                stay += u32::from(!c.quiet);
            }
        }
    }
    let what = match ids.as_slice() {
        [id] => format!("Undoing command {id}"),
        _ => format!("Undoing {} commands", ids.len()),
    };
    let mut text = format!("{what} puts back {back} block{}.", if back == 1 { "" } else { "s" });
    if stay > 0 {
        text += &format!(" {stay} changed since and would stay; add force to put those back too.");
    }
    text += " /undo confirm does it.";
    Ok((Shown { ids, force, at: now }, text))
}

/// The jobs for what someone said yes to, and the commands they undo.
pub fn confirm(log: &CommandLog, shown: Option<Shown>, now: f64) -> Result<(Vec<Job>, Vec<u64>), String> {
    let shown = shown.filter(|s| now - s.at <= ASKED_FOR).ok_or("There's nothing to confirm: /undo last, or /undo and a command's number, first.")?;
    // someone else may have undone it meanwhile
    let all = log.undos();
    if let Some(id) = shown.ids.iter().find(|id| !all.iter().any(|u| u.id == **id && !u.undone)) {
        return Err(format!("Command {id} is undone already."));
    }
    let jobs = shown.ids.iter().map(|id| Ok(Job::back(&log.undo(*id)?, shown.force))).collect::<Result<Vec<_>, String>>()?;
    Ok((jobs, shown.ids))
}
