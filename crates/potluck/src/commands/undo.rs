//! Commands that change the world, and putting back what they changed
//! (docs/commands-plan.md, section 11).
//!
//! `/setblock`, `/fill`, `/clone` and `/undo` hand the host a `Job`. Everything one
//! line comes to is a `Work`, done a little every frame (`Work::step`) so a
//! big one never holds the world up. While it goes, `Voxels::noting` keeps
//! what was in every cell it changed, signs and shelves with what they held,
//! and that's kept beside the command log by the command's number
//! (`cmdlog::CommandLog::keep_undo`).
//!
//! The world's settings (`settings`), what players have (`pockets`) and what's
//! set about them (`players`), creatures (`creatures`) and who may come in
//! (`door`) change at once, and are kept the same way.
//!
//! Undoing is a command like any other: it's noted too, so it can be undone.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::creatures::{self, Life};
use super::marks::{self, Mark, Marks, What};
use super::players::{self, Is, Kept};
use super::pockets::{self, Moved};
use super::scope::Scope;
use super::settings::{Set, Was};
use crate::blocks::{self, BlockId, AIR};
use crate::cmdlog::{CommandLog, Person, Undoes, Went};
use crate::door::{self, Stand, Turned};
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
/// And from the console, whose answers go round by the market.
const ASKED_FOR_CONSOLE: f64 = 600.0;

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
    /// What the blocks there hold now it's over.
    pub left: Vec<(IVec3, Note)>,
}

/// What each was holding first.
fn first(held: &[(IVec3, Note)]) -> HashMap<IVec3, Note> {
    held.iter().rev().cloned().collect()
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
        // one that's the same block again may hold something else now
        let (held, left) = (first(&self.held), first(&self.left));
        cells.retain(|c| c.was != c.now || held.get(&c.p) != left.get(&c.p));
        Noting { cells, ..self }
    }
}

/// What a command changed that isn't blocks.
#[derive(Clone, Debug, Default)]
pub struct Beside {
    pub settings: Vec<Was>,
    /// Things and XP given and taken.
    pub moved: Vec<Moved>,
    /// Effects, and where players wake.
    pub kept: Vec<Kept>,
    /// Creatures brought and killed.
    pub lives: Vec<Life>,
    /// Who was banned, let back in, or put on the list or off it.
    pub doors: Vec<Turned>,
    /// Scores, tags and teams.
    pub marks: Vec<Mark>,
    /// How much an undo left, as it had been changed since.
    pub stayed: u32,
    /// What else an undo couldn't put back, and why.
    pub why: Vec<String>,
}

impl Beside {
    /// What was changed after.
    pub fn add(&mut self, more: Beside) {
        // one set twice was as it was first, and is as it is now
        for w in more.settings {
            match self.settings.iter_mut().find(|s| s.name == w.name) {
                Some(s) => s.now = w.now,
                None => self.settings.push(w),
            }
        }
        self.settings.retain(|w| w.was != w.now);
        self.moved.extend(more.moved);
        self.kept.extend(more.kept);
        self.lives.extend(more.lives);
        self.doors.extend(more.doors);
        for m in more.marks {
            // so is a score or a tag, unless what it goes with came between
            let same = match m.what {
                What::Score(_) | What::Open(_) | What::Tag(_) => self.marks.iter_mut().rev().take_while(|x| !matches!(x.what, What::Objective(_))).find(|x| (&x.of, &x.what, &x.who) == (&m.of, &m.what, &m.who)),
                _ => None,
            };
            match same {
                Some(x) => x.now = m.now,
                None => self.marks.push(m),
            }
        }
        self.stayed += more.stayed;
        self.why.extend(more.why);
    }

    pub fn len(&self) -> usize {
        self.settings.len() + self.moved.len() + self.kept.len() + self.lives.len() + self.doors.len() + self.marks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.settings.is_empty() && self.moved.is_empty() && self.kept.is_empty() && self.lives.is_empty() && self.doors.is_empty() && self.marks.is_empty()
    }
}

/// What a command changed, as it's kept.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Undo {
    /// It was also about whether someone may come in, whom the log can't
    /// name any more.
    #[serde(skip)]
    pub unknown: bool,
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
    /// What the blocks it put down held once it was done, to tell whether
    /// somebody has written on one since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left: Vec<([i32; 3], Note)>,
    /// The world's settings it changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Was>,
    /// What it gave players and took from them. The log keeps whose it was
    /// by number, as it does everyone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<Moved>,
    /// What it set about players, by number too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
    /// The creatures it brought and killed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lives: Vec<Life>,
    /// Who it kept out or let in, by number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors: Vec<Turned>,
    /// The scores, tags, teams and /data it changed, players by number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
}

impl Undo {
    /// Whether all it did was to what's a creation maker's here.
    fn within(&self, s: &Scope) -> bool {
        self.settings.is_empty()
            && self.kept.is_empty()
            && self.doors.is_empty()
            && self.marks.iter().all(|m| s.made(&m.of))
            && self.moved.iter().all(|m| m.thing.as_deref().and_then(crate::items::by_name).is_some_and(|t| s.makes(t)))
            && self.lives.iter().all(|l| {
                let (Life::Came(c) | Life::Went(c)) = l;
                s.made(&c.creation)
            })
            && self.back().iter().all(|c| s.holds(c.p, c.p))
    }

    pub fn new(n: Noting, undid: Vec<u64>, beside: &Beside) -> Undo {
        let notes = |all: Vec<(IVec3, Note)>| all.into_iter().map(|(p, n)| (p.to_array(), n)).collect();
        let mut out = Undo { undid, settings: beside.settings.clone(), moved: beside.moved.clone(), kept: beside.kept.clone(), lives: beside.lives.clone(), doors: beside.doors.clone(), marks: beside.marks.clone(), held: notes(n.held), left: notes(n.left), ..default() };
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

    /// What each cell held before, and what it held after.
    fn notes(&self) -> [HashMap<IVec3, Note>; 2] {
        [&self.held, &self.left].map(|all| all.iter().rev().map(|(p, n)| (IVec3::from_array(*p), n.clone())).collect())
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
    /// Copies a box of cells to where its lowest corner is `to`. The box is
    /// read before anything's changed, since the two may overlap: `taken`
    /// is what was there, with what it held.
    Copy { lo: IVec3, hi: IVec3, to: IVec3, masked: bool, cut: bool, sees: bool, taken: Vec<(BlockId, Option<Note>)>, at: i64 },
    /// Puts back what a command changed.
    Back { cells: Vec<Cell>, held: HashMap<IVec3, Note>, left: HashMap<IVec3, Note>, force: bool, at: usize },
}

impl Job {
    pub fn fill(lo: IVec3, hi: IVec3, block: BlockId, how: How, sees: bool) -> Job {
        Job::Fill { lo, hi, block, how, sees, at: 0 }
    }

    pub fn copy(lo: IVec3, hi: IVec3, to: IVec3, masked: bool, cut: bool, sees: bool) -> Job {
        Job::Copy { lo, hi, to, masked, cut, sees, taken: vec![], at: 0 }
    }

    pub fn back(undo: &Undo, force: bool) -> Job {
        let [held, left] = undo.notes();
        Job::Back { cells: undo.back(), held, left, force, at: 0 }
    }

    /// How many blocks a new command may come to change with this.
    pub fn size(&self) -> i64 {
        match self {
            Job::Fill { lo, hi, .. } | Job::Copy { lo, hi, .. } => volume(*lo, *hi),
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
                let p = cell(*lo, *hi, *at);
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
            Job::Copy { lo, hi, to, masked, cut, sees, taken, at } => {
                let n = volume(*lo, *hi);
                // read it all, take it away if it's moving, then put it down
                let (phase, i) = (*at / n, *at % n);
                let p = cell(*lo, *hi, i);
                *at += 1;
                match phase {
                    0 => {
                        let there = if *sees { v.known(p) } else { v.shown(p) };
                        taken.push((there.unwrap_or(AIR), v.notes.get(&p).cloned()));
                    }
                    1 if *cut => {
                        // half a door or bed the box cuts through takes the
                        // other half along, as breaking one does
                        if let Some((off, other)) = blocks::partner(v.at(p)) {
                            let q = p + IVec3::from_array(off);
                            if (q.cmplt(*lo).any() || q.cmpgt(*hi).any()) && v.at(q) == other {
                                v.set(q, AIR);
                            }
                        }
                        v.set(p, AIR);
                    }
                    1 => *at = n * 2,
                    2 => {
                        let (block, note) = taken[i as usize].clone();
                        let p = p - *lo + *to;
                        if block != AIR || !*masked {
                            // the same block holding something else is another one
                            if v.at(p) == block && v.notes.get(&p) != note.as_ref() {
                                v.set(p, AIR);
                            }
                            v.place(p, block);
                            // what's written and held comes too, once it's really there
                            if let Some(note) = note.filter(|_| v.at(p) == block) {
                                v.set_note(p, note);
                            }
                        }
                    }
                    _ => return false,
                }
            }
            Job::Back { cells, held, left, force, at } => {
                let Some(c) = cells.get(*at).copied() else { return false };
                *at += 1;
                v.ensure(crate::world::key_of(c.p.x, c.p.z));
                if *force || (v.at(c.p) == c.now && v.notes.get(&c.p) == left.get(&c.p)) {
                    if v.at(c.p) == c.was && v.notes.get(&c.p) != held.get(&c.p) {
                        v.set(c.p, AIR);
                    }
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

/// The cell this far through a box: along x, then z, then up.
fn cell(lo: IVec3, hi: IVec3, at: i64) -> IVec3 {
    let size = (hi - lo + 1).as_i64vec3();
    lo + IVec3::new((at % size.x) as i32, (at / (size.x * size.z)) as i32, (at / size.x % size.z) as i32)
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
    /// What else was put back.
    pub beside: Beside,
    /// The blocks that had changed since, and stayed.
    stayed: u32,
    noted: Noting,
    /// What a function ran, and why the first that didn't work didn't.
    pub ran: Option<crate::cmdlog::Ran>,
    pub why: Option<String>,
}

impl Work {
    pub fn new(id: u64, log: CommandLog, by: Person, who: u32, console: Option<u64>, done: super::Done, jobs: Vec<Job>, undid: Vec<u64>, beside: Beside) -> Work {
        Work { id, log, by, who, console, done, jobs, undid, beside, stayed: 0, noted: Noting::default(), ran: None, why: None }
    }

    /// Goes on for a little of this frame. True once it's all done.
    pub fn step(&mut self, v: &mut Voxels) -> bool {
        let over = self.go(v);
        if over {
            self.settle(v);
        }
        over
    }

    /// How many cells it has changed.
    pub fn cells(&self) -> usize {
        self.noted.cells.len()
    }

    /// Looks at what's in what it put down, once it's over.
    pub fn settle(&mut self, v: &Voxels) {
        let mut at: Vec<IVec3> = self.noted.cells.iter().map(|c| c.p).filter(|p| v.notes.contains_key(p)).collect();
        at.sort_unstable_by_key(|p| p.to_array());
        at.dedup();
        self.noted.left = at.into_iter().map(|p| (p, v.notes[&p].clone())).collect();
    }

    /// The same as `step`, with more of it to come.
    pub fn go(&mut self, v: &mut Voxels) -> bool {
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
        let Work { id, log, by, undid, beside, noted, done, stayed, ran, why, .. } = self;
        let stayed = stayed + beside.stayed;
        let function = ran.is_some();
        let (noted, undoing) = (noted.net(), !undid.is_empty());
        let count = noted.cells.iter().filter(|c| !c.quiet).count() as u32;
        let set = super::settings::said(&beside.settings);
        let mut moved = pockets::did(&beside.moved);
        for k in players::said(&beside.kept, "set").into_iter().chain(creatures::said(&beside.lives, true)).chain(door::said(&beside.doors, true)).chain(marks::said(&beside.marks, true)) {
            moved = if moved.is_empty() { k } else { format!("{moved}, {k}") };
        }
        let changed = count + beside.len() as u32;
        let nothing = noted.cells.is_empty() && beside.is_empty();
        let kept = nothing || keep(&log, id, &by, &Undo::new(noted, undid.clone(), &beside));
        // one that put nothing back leaves what it was about as it is
        let undid = if nothing { vec![] } else { undid };
        log.finish_undo(id, Went { ok: done.ok, count: changed + done.count, why, ran }, undid);
        let blocks = |n: u32| if n == 1 { "1 block".to_string() } else { format!("{n} blocks") };
        // of many commands, only how much
        if function {
            let beside = beside.len();
            let others = if beside == 1 { "1 other thing".to_string() } else { format!("{beside} other things") };
            let what = match (count, beside) {
                (0, 0) => return String::new(),
                (n, 0) => blocks(n),
                (0, _) => others.replace(" other", ""),
                (n, _) => format!("{} and {others}", blocks(n)),
            };
            return format!("Changed {what}. {}", if kept { format!("/undo {id} puts it all back.") } else { "What was there couldn't be written down, so this can't be undone.".into() });
        }
        let mut text = match (count, undoing) {
            (0, false) => "Nothing changed: it's like that already.".to_string(),
            (n, false) => format!("Changed {}.", blocks(n)),
            (0, true) if set.is_empty() && !moved.is_empty() => String::new(),
            (0, true) if set.is_empty() => "There was nothing to put back.".to_string(),
            (0, true) => format!("Put back: {set}."),
            (n, true) if set.is_empty() => format!("Put back {}.", blocks(n)),
            (n, true) => format!("Put back {}, and {set}.", blocks(n)),
        };
        let mut add = |more: &str| {
            if !text.is_empty() {
                text.push(' ');
            }
            text += more;
        };
        if !moved.is_empty() {
            add(&format!("{}{}.", moved[..1].to_uppercase(), &moved[1..]));
        }
        if stayed > 0 {
            add(&format!("{stayed} changed since, and stayed."));
        }
        beside.why.iter().for_each(|w| add(w));
        if !kept {
            text += " What was there couldn't be written down, so this can't be undone.";
        } else if changed > 0 {
            text += &format!(" /undo {id} puts {} back.", if undoing { "it" } else { "what was there" });
        }
        text
    }
}

/// Keeps what a command changed, for `/undo`. False when it couldn't be.
pub fn keep(log: &CommandLog, id: u64, by: &Person, undo: &Undo) -> bool {
    match log.keep_undo(id, by, undo) {
        Ok(()) => true,
        Err(e) => {
            warn!("What command {id} changed couldn't be kept: {e}");
            false
        }
    }
}

// ---------- asking for it ----------

/// What `/undo` is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    /// Do what the last one said, if it was about this command alone when
    /// there's a number: the log's page says which it showed.
    Confirm(Option<u64>),
    /// The newest that isn't an undo and hasn't been undone.
    Last { force: bool },
    /// `menu`: asked from the command log's page, and shown there.
    One { id: u64, force: bool, menu: bool },
    /// Everything by someone, since some seconds ago.
    By { name: String, since: Option<i64>, force: bool },
}

impl Shown {
    /// Whether it was about this command and no other.
    pub fn only(&self, id: u64) -> bool {
        self.ids == [id]
    }
}

/// An `/undo` someone's been shown and hasn't said yes to.
#[derive(Clone, Debug)]
pub struct Shown {
    ids: Vec<u64>,
    force: bool,
    at: f64,
    /// How much has changed since, and stays.
    pub stay: u32,
    /// It was shown to someone as their creation's.
    pub mine: bool,
}

/// How things are now, for `show` to say what an undo would do.
pub struct Now<'a> {
    /// How much of something someone has, or why that can't be told.
    pub has: &'a dyn Fn(&str, Option<&str>) -> Result<u32, String>,
    /// How something about someone is; None for someone who isn't here.
    pub is: &'a dyn Fn(&str, &str) -> Option<Is>,
    /// Why something can't be done to a creature.
    pub stuck: &'a dyn Fn(&Life) -> Option<String>,
    /// Whether someone may come in, and why whoever asks can't ban them.
    pub stands: &'a dyn Fn(&str) -> Stand,
    pub bars: &'a dyn Fn(&str) -> Option<String>,
    pub marks: &'a Marks,
    /// Whoever asks owns the world, or is staff.
    pub owns: bool,
    /// Only what this one did, by number in the log, to what's their
    /// creation's: they're here only as its maker.
    pub mine: Option<(Option<u32>, &'a Scope)>,
}

/// Finds what to undo and says what that would do.
pub fn show(log: &CommandLog, v: &Voxels, set: Set, Now { has, is, stuck, stands, bars, marks, owns, mine }: Now, which: Which, now: f64) -> Result<(Shown, String), String> {
    let mut all = log.undos();
    all.retain(|u| match &which {
        Which::One { id, .. } => u.id == *id,
        _ => !u.undone && !u.is_undo,
    });
    if let Some((n, _)) = mine {
        all.retain(|u| Some(u.by) == n);
    }
    let menu = matches!(which, Which::One { menu: true, .. });
    let force = match &which {
        Which::Confirm(_) => false,
        Which::Last { force } => {
            all.truncate(1);
            *force
        }
        Which::One { id, force, .. } => {
            match all.first() {
                None => return Err(format!("There's nothing to put back for command {id}. Only what commands do to blocks, players' pockets, XP, effects, spawn points, scores, tags and teams, modes, flying, ops and bans, creatures, the time, the weather, the season, the rules and the difficulty can be undone, for {} days.", crate::cmdlog::KEEP_UNDO_DAYS)),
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
    let mut then: HashMap<IVec3, (BlockId, Option<Note>)> = HashMap::new();
    let (mut back, mut stay, mut unknown) = (0u32, 0u32, false);
    let (mut then_set, mut moved, mut kept, mut lives, mut doors, mut marked) = (set, vec![], vec![], vec![], vec![], vec![]);
    for id in &ids {
        let undo = log.undo(*id)?;
        if mine.is_some_and(|(_, s)| !undo.within(s)) {
            return Err(format!("Command {id} did more than is your creation's here now, so only an op can undo it."));
        }
        stay += then_set.back(&undo.settings, force).len() as u32;
        moved.extend(undo.moved.iter().rev().cloned());
        kept.extend(undo.kept.iter().rev().cloned());
        lives.extend(undo.lives.iter().rev().cloned());
        doors.extend(undo.doors.iter().rev().cloned());
        marked.extend(undo.marks.iter().rev().cloned());
        unknown |= undo.unknown;
        let [held, left] = undo.notes();
        for c in undo.back() {
            let there = then.get(&c.p).cloned().or_else(|| Some((v.known(c.p)?, v.notes.get(&c.p).cloned())));
            if force || there.is_none_or(|(b, n)| b == c.now && n.as_ref() == left.get(&c.p)) {
                then.insert(c.p, (c.was, held.get(&c.p).cloned()));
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
    let mut then: Vec<String> = set.changes(&then_set).iter().map(|w| format!("sets {} to {}", w.name, w.now)).collect();
    let (moved, mut why) = pockets::back(&moved, has);
    then.extend(pockets::would(&moved));
    let (kept, stays, more) = players::back(&kept, is, force, owns);
    then.extend(players::said(&kept, "sets"));
    stay += stays;
    why.extend(more);
    let (doors, stays, more) = door::back(&doors, stands, bars, force);
    then.extend(door::said(&doors, false));
    stay += stays;
    why.extend(more);
    let (marked, stays) = marks.back(&marked, force);
    then.extend(super::marks::said(&marked, false));
    stay += stays;
    if unknown {
        why.push("Whether someone may come in stays as it is: the log doesn't know them by name any more.".into());
    }
    let mut lives = creatures::back(&lives);
    lives.retain(|l| stuck(l).is_none_or(|w| {
        if !why.contains(&w) {
            why.push(w);
        }
        false
    }));
    then.extend(creatures::said(&lives, false));
    if then.is_empty() && back == 0 && !why.is_empty() {
        then.push("puts nothing back".into());
    } else if back > 0 || then.is_empty() {
        then.insert(0, format!("puts back {back} block{}", if back == 1 { "" } else { "s" }));
    }
    let mut text = format!("{what} {}.", then.join(", and "));
    if stay > 0 {
        text += &format!(" {stay} changed since and would stay{}", if menu { "." } else { "; add force to put those back too." });
    }
    for w in why {
        text += &format!(" {w}");
    }
    if !menu {
        text += " /undo confirm does it.";
    }
    Ok((Shown { ids, force, at: now, stay, mine: mine.is_some() }, text))
}

/// What someone said yes to.
pub struct Back {
    pub jobs: Vec<Job>,
    /// How the world is to be set.
    pub set: Set,
    /// What was given and taken, the newest first.
    pub moved: Vec<Moved>,
    /// What was set about players, the newest first.
    pub kept: Vec<Kept>,
    /// What to do to creatures.
    pub lives: Vec<Life>,
    /// Who was kept out or let in, the newest first.
    pub doors: Vec<Turned>,
    pub marks: Vec<Mark>,
    /// What's changed since goes back too.
    pub force: bool,
    /// How many settings had changed since, and stay.
    pub stayed: u32,
    /// The commands it undoes.
    pub undid: Vec<u64>,
}

/// What doing what someone was shown comes to, with the world set as it is.
pub fn confirm(log: &CommandLog, shown: Option<Shown>, mut set: Set, now: f64, console: bool) -> Result<Back, String> {
    let shown = shown.filter(|s| now - s.at <= if console { ASKED_FOR_CONSOLE } else { ASKED_FOR }).ok_or("There's nothing to confirm: /undo last, or /undo and a command's number, first.")?;
    // someone else may have undone it meanwhile
    let all = log.undos();
    if let Some(id) = shown.ids.iter().find(|id| !all.iter().any(|u| u.id == **id && !u.undone)) {
        return Err(format!("Command {id} is undone already."));
    }
    let (mut jobs, mut moved, mut kept, mut lives, mut doors, mut marks, mut stayed) = (vec![], vec![], vec![], vec![], vec![], vec![], 0);
    for id in &shown.ids {
        let undo = log.undo(*id)?;
        stayed += set.back(&undo.settings, shown.force).len() as u32;
        moved.extend(undo.moved.iter().rev().cloned());
        kept.extend(undo.kept.iter().rev().cloned());
        lives.extend(undo.lives.iter().rev().cloned());
        doors.extend(undo.doors.iter().rev().cloned());
        marks.extend(undo.marks.iter().rev().cloned());
        jobs.push(Job::back(&undo, shown.force));
    }
    Ok(Back { jobs, set, moved, kept, lives: creatures::back(&lives), doors, marks, force: shown.force, stayed, undid: shown.ids })
}
