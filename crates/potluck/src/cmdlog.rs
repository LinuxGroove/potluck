//! The command log (docs/commands-plan.md, section 10): every command
//! anyone sends, in the world's folder, `commands/`, a file a day.
//!
//! - A **gated** command keeps its whole line, where whoever sent it stood
//!   and what came of it. A line saying it started is written before it
//!   runs, and one saying how it went after, so one that stopped the game
//!   still shows. If the log can't be written, gated commands wait.
//! - A **public** one keeps who, when, which command, the players it named
//!   and whether it worked: never the line, nor where they were.
//! - Something that's no command keeps only that there was one.
//!
//! Each line carries the SHA-256 of the one before it, so a line that's
//! changed or gone shows (`verify`). On somebody's own computer that makes
//! changes visible, not impossible: all of it could be written again.
//!
//! People are numbers in it (`#3`), their names in `people.json` beside it,
//! so a name can go without breaking the chain.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, Weak};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The folder in a world's own.
pub const FOLDER: &str = "commands";
const PEOPLE: &str = "people.json";
/// Days a file is kept, here and of a server's chat (`chatlog.rs`).
pub(crate) const KEEP_DAYS: i64 = 90;
/// What commands changed, for `/undo`: a folder in `FOLDER`, a file a command.
const UNDO: &str = "undo";
/// What the functions that ran said, a file each by its hash.
const TEXTS: &str = "functions";
/// Days those are kept.
pub const KEEP_UNDO_DAYS: i64 = 30;
/// How many are where there's no folder.
const KEEP_UNDOS: usize = 50;
/// Lines kept where there's no folder (a world that isn't kept).
const KEEP_LINES: usize = 1000;
/// Commands `/log` shows at once.
const SHOW: usize = 10;

/// What `/help log` adds.
pub const HELP: [(&str, &str); 3] = [
    ("Filters", "by=NAME, command=give, since=2h (or 30m, 3d), near=20 (blocks from you), failed, and id=12 for all of one; before=12 for older ones, and menu opens them as a page"),
    ("What's kept", "all of a command only some may use; for the ones everyone has, who, when and which, never the line or the place"),
    ("Is it proof?", "In a world kept on somebody's own computer, no: whoever has the files can change them. potluck-server --log says if a line was changed or taken out."),
];

/// One line of the log.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Entry {
    /// The command's number. A `started` and its `done` share one.
    #[serde(default, skip_serializing_if = "is_zero")]
    id: u64,
    /// Unix seconds.
    at: i64,
    /// `started` or `done`; `flood` for ones refused for coming too fast;
    /// and `opened`, `saved` and `lost` for the world itself.
    state: String,
    /// Who, as a number in `people.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<u32>,
    /// `chat`, `console`, `ai`, `staff` or `creation`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    via: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    gated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pos: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    place: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ok: Option<bool>,
    #[serde(default, skip_serializing_if = "is_zero")]
    count: u64,
    /// The players it named.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    to: Vec<u32>,
    /// Why it didn't work (a gated one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ran: Option<Ran>,
    /// The commands it undid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    undid: Vec<u64>,
    /// The creations whose round it stopped counting for the boards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spoiled: Vec<String>,
    /// The command that undid it, as `search` finds it: never written.
    #[serde(skip)]
    undone: u64,
    /// What it changed was kept, so `/undo` can reach it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    undo: bool,
    /// The first command since the last save, for `lost`: `id` is the last.
    #[serde(default, skip_serializing_if = "is_zero")]
    from: u64,
    /// The SHA-256 of the line before.
    #[serde(default)]
    prev: String,
}

/// What running a function came to.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Ran {
    /// How often, for one nobody typed: those share an entry a minute.
    pub runs: u32,
    pub commands: u32,
    /// How many of them didn't work; `why` says it of the first.
    #[serde(default)]
    pub failed: u32,
    /// How often it was still running when it was due again.
    #[serde(default)]
    pub skipped: u32,
    /// Every function in it, and the SHA-256 of what it said then, which is
    /// kept by that name in `functions` beside the log.
    pub files: BTreeMap<String, String>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Someone who sent a command or was named in one, as the host knows them.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// What tells them from others: their handle, or the name they play by.
    pub key: String,
    pub name: String,
}

impl Person {
    pub fn new(name: &str, handle: Option<&str>) -> Person {
        let key = match handle {
            Some(h) => format!("@{}", h.to_lowercase()),
            None => format!("name:{}", name.trim().to_lowercase()),
        };
        Person { key, name: name.trim().to_string() }
    }

    /// The world's own player, whatever they call themselves today.
    pub fn owner(name: &str) -> Person {
        Person { key: "owner".into(), name: name.trim().to_string() }
    }

    pub fn console() -> Person {
        Person { key: "console".into(), name: "Console".into() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct People {
    people: Vec<Known>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Known {
    n: u32,
    key: String,
    name: String,
}

impl People {
    fn load(dir: &Path) -> People {
        fs::read_to_string(dir.join(PEOPLE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// Someone's number, and whether the list changed.
    fn number(&mut self, p: &Person) -> (u32, bool) {
        if let Some(k) = self.people.iter_mut().find(|k| k.key == p.key) {
            let changed = k.name != p.name;
            k.name = p.name.clone();
            return (k.n, changed);
        }
        let n = self.people.iter().map(|k| k.n).max().unwrap_or(0) + 1;
        self.people.push(Known { n, key: p.key.clone(), name: p.name.clone() });
        (n, true)
    }

    fn name(&self, n: u32) -> String {
        self.people.iter().find(|k| k.n == n).map_or_else(|| format!("someone (#{n})"), |k| k.name.clone())
    }

    /// Everyone by that name, or that handle.
    fn called(&self, name: &str) -> Vec<u32> {
        let t = name.trim().trim_start_matches('@').to_lowercase();
        self.people.iter().filter(|k| k.name.to_lowercase() == t || k.key.strip_prefix('@') == Some(&t)).map(|k| k.n).collect()
    }

    /// A line with the names in it as numbers.
    fn hide(&self, text: &str) -> String {
        let mut names: Vec<(Vec<char>, u32)> = self.people.iter().filter(|k| !k.name.is_empty()).map(|k| (k.name.chars().collect(), k.n)).collect();
        // Ken Stone before Ken
        names.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        let c: Vec<char> = text.chars().collect();
        let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
        let (mut out, mut i) = (String::with_capacity(text.len()), 0);
        while i < c.len() {
            let starts = i == 0 || !c[i - 1].is_alphanumeric();
            let found = names.iter().filter(|_| starts).find(|(n, _)| {
                let end = i + n.len();
                end <= c.len() && n.iter().zip(&c[i..end]).all(|(a, b)| same(*a, *b)) && c.get(end).is_none_or(|x| !x.is_alphanumeric())
            });
            match found {
                Some((n, number)) => {
                    out.push_str(&format!("#{number}"));
                    i += n.len();
                }
                None => {
                    out.push(c[i]);
                    // a # someone typed is two
                    if c[i] == '#' {
                        out.push('#');
                    }
                    i += 1;
                }
            }
        }
        out
    }

    /// And back again.
    fn show(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut c = text.chars().peekable();
        while let Some(x) = c.next() {
            if x != '#' {
                out.push(x);
            } else if c.next_if_eq(&'#').is_some() {
                out.push('#');
            } else {
                let mut n = String::new();
                while let Some(d) = c.next_if(|d| d.is_ascii_digit()) {
                    n.push(d);
                }
                out.push_str(&n.parse().map_or_else(|_| "#".to_string(), |n| self.name(n)));
            }
        }
        out
    }
}

/// A command as it came in, for the log.
pub struct Sent<'a> {
    pub by: Person,
    pub via: &'static str,
    /// Its name; None for something that's no command.
    pub command: Option<&'a str>,
    pub gated: bool,
    pub line: &'a str,
    /// Where they stood; the console stands nowhere.
    pub pos: Option<Vec3>,
    /// The players it named.
    pub to: Vec<Person>,
}

/// How it went.
pub struct Went {
    pub ok: bool,
    pub count: u32,
    pub why: Option<String>,
    /// What a function ran.
    pub ran: Option<Ran>,
}

/// The log being written.
#[derive(Default)]
struct Book {
    /// None in a world that isn't kept: then it's `lines` alone.
    dir: Option<PathBuf>,
    /// Today's file, while it can be written.
    file: Option<File>,
    day: i64,
    prev: String,
    next: u64,
    /// This run has written in it, so nothing before was lost.
    opened: bool,
    /// The first and last command since the world was saved.
    unsaved: Option<(u64, u64)>,
    people: People,
    lines: VecDeque<String>,
    /// What commands changed, where there's no folder for it.
    undos: VecDeque<(Undoes, Vec<u8>)>,
    /// Commands refused for coming too fast, by whom, not written yet.
    floods: HashMap<u32, u64>,
    /// Commands whose changes are kept, and that aren't over yet.
    kept: HashSet<u64>,
    /// The rounds those stopped from counting.
    spoiled: HashMap<u64, Vec<String>>,
    /// The functions' texts kept already, and the day.
    texts: HashMap<String, i64>,
}

impl Book {
    fn open(dir: Option<PathBuf>) -> Book {
        let people = dir.as_deref().map(People::load).unwrap_or_default();
        Book { dir, people, next: 1, ..Default::default() }
    }

    fn number(&mut self, p: &Person) -> io::Result<u32> {
        let (n, changed) = self.people.number(p);
        if let (true, Some(dir)) = (changed, self.dir.clone()) {
            make(&dir)?;
            let tmp = dir.join("people.tmp");
            let kept = fs::write(&tmp, serde_json::to_string_pretty(&self.people)?).and_then(|_| fs::rename(&tmp, dir.join(PEOPLE)));
            if kept.is_err() {
                // read again next time, so nobody's number is lost
                self.people = People::load(&dir);
            }
            kept?;
        }
        Ok(n)
    }

    /// The number of someone known by a `Person`'s key alone, who keeps the
    /// name they have here.
    fn keyed(&mut self, key: &str, name: &str) -> io::Result<u32> {
        match self.people.people.iter().find(|k| k.key == key) {
            Some(k) => Ok(k.n),
            None => self.number(&Person { key: key.into(), name: name.into() }),
        }
    }

    /// Finds the end of the log as it is on disk, and carries on from there.
    fn resume(&mut self, dir: &Path, today: i64) -> io::Result<()> {
        make(dir)?;
        let files = days(dir);
        let mut torn = false;
        self.day = today;
        self.unsaved = None;
        if let Some((day, path)) = files.last() {
            let text = read_day(path)?;
            torn = *day >= today && !text.is_empty() && !text.ends_with('\n');
            // a clock that went back carries on in the last file, or in one
            // after it when that's packed: a plain one beside a packed one
            // would hide it, and take its place when it's packed too
            let packed = path.extension().is_some_and(|e| e == "gz");
            self.day = today.max(*day + i64::from(packed));
            for line in text.lines() {
                self.prev = hash(line);
                let Ok(e) = serde_json::from_str::<Entry>(line) else { continue };
                self.next = self.next.max(e.id + 1);
                self.follow(&e);
            }
        }
        let mut file = File::options().create(true).append(true).open(dir.join(format!("{}.jsonl", date(self.day))))?;
        if torn {
            file.write_all(b"\n")?;
        }
        self.file = Some(file);
        if std::mem::replace(&mut self.opened, true) {
            return Ok(());
        }
        // the world went back to its last save without these
        let lost = self.unsaved.take();
        self.put(Entry { state: "opened".into(), ..Default::default() })?;
        if let Some((from, id)) = lost {
            self.put(Entry { state: "lost".into(), from, id, ..Default::default() })?;
            // and what they changed was never there to put back
            let mut gone: Vec<_> = undo_files(dir).into_iter().filter(|(u, _)| (from..=id).contains(&u.id)).collect();
            gone.sort_by_key(|(u, _)| std::cmp::Reverse(u.id));
            for (u, _) in gone {
                // what one had undone stands again
                for undid in self.undo(u.id).map(|x| x.undid).unwrap_or_default() {
                    self.undid(undid, false);
                }
                let Some((_, path)) = undo_files(dir).into_iter().find(|(f, _)| f.id == u.id) else { continue };
                if let Err(e) = fs::remove_file(path) {
                    warn!("Couldn't let go of what command {} changed: {e}", u.id);
                }
            }
        }
        tidy(dir.to_path_buf(), self.day);
        Ok(())
    }

    /// Keeps count of what the world's last save hasn't got.
    fn follow(&mut self, e: &Entry) {
        match e.state.as_str() {
            "saved" | "lost" => self.unsaved = None,
            "started" | "done" => self.unsaved = Some((self.unsaved.map_or(e.id, |u| u.0), e.id)),
            _ => {}
        }
    }

    /// Writes one line.
    fn put(&mut self, mut e: Entry) -> io::Result<()> {
        e.at = crate::hosting::now();
        if let Some(dir) = self.dir.clone() {
            let today = e.at.div_euclid(86400);
            if self.file.is_none() {
                self.resume(&dir, today)?;
            } else if today > self.day {
                self.file = Some(File::options().create(true).append(true).open(dir.join(format!("{}.jsonl", date(today))))?);
                self.day = today;
                tidy(dir, today);
            }
        }
        e.prev = self.prev.clone();
        let line = serde_json::to_string(&e)?;
        match &mut self.file {
            Some(f) => {
                if let Err(why) = f.write_all(format!("{line}\n").as_bytes()) {
                    // some of it may be there: look again before the next
                    self.file = None;
                    return Err(why);
                }
            }
            None => {
                self.lines.push_back(line.clone());
                if self.lines.len() > KEEP_LINES {
                    self.lines.pop_front();
                }
            }
        }
        self.prev = hash(&line);
        self.follow(&e);
        Ok(())
    }

    /// What a command changed.
    fn undo(&self, id: u64) -> Result<crate::commands::undo::Undo, String> {
        let bytes = match &self.dir {
            Some(d) => undo_files(d).into_iter().find(|(u, _)| u.id == id).and_then(|(_, p)| fs::read(p).ok()),
            None => self.undos.iter().find(|(u, _)| u.id == id).map(|(_, bytes)| bytes.clone()),
        };
        let mut undo: crate::commands::undo::Undo = bytes.and_then(|b| serde_json::from_reader(flate2::read::GzDecoder::new(&b[..])).ok()).ok_or_else(|| format!("What command {id} changed can't be read."))?;
        undo.moved.iter_mut().for_each(|m| m.who = self.people.show(&m.who));
        undo.kept.iter_mut().for_each(|k| k.who = self.people.show(&k.who));
        undo.marks.iter_mut().for_each(|m| m.each_name(&|n| self.people.show(n)));
        // whose a creature is may be among its fields
        undo.lives.iter_mut().for_each(|l| l.each_word(&|w| self.people.show(w)));
        // someone taken off the list of people can't be told any more
        let doors = undo.doors.len();
        undo.doors.retain_mut(|t| {
            let Some(k) = t.key.parse().ok().and_then(|n: u32| self.people.people.iter().find(|k| k.n == n)) else { return false };
            t.key = k.key.clone();
            t.bans().for_each(|ban| {
                ban.handle = k.key.strip_prefix('@').map(str::to_string);
                [&mut ban.name, &mut ban.by, &mut ban.why].into_iter().for_each(|w| *w = self.people.show(w));
            });
            true
        });
        undo.unknown = undo.doors.len() < doors;
        Ok(undo)
    }

    /// A command is undone, or stands again; and if it was an undo itself,
    /// what it had undone goes the other way.
    fn undid(&mut self, id: u64, undone: bool) {
        for u in self.undo(id).map(|x| x.undid).unwrap_or_default() {
            self.undid(u, !undone);
        }
        let marked = match &self.dir {
            Some(d) => match undo_files(d).into_iter().find(|(u, _)| u.id == id) {
                Some((u, path)) => fs::rename(&path, d.join(UNDO).join(Undoes { undone, ..u }.file())),
                None => Ok(()),
            },
            None => {
                self.undos.iter_mut().filter(|(u, _)| u.id == id).for_each(|(u, _)| u.undone = undone);
                Ok(())
            }
        };
        if let Err(e) = marked {
            warn!("Couldn't mark command {id} as undone: {e}");
        }
    }

    fn entry(&mut self, s: &Sent, state: &str) -> io::Result<Entry> {
        // so the names in the line are known before it's written
        let to = s.to.iter().map(|p| self.number(p)).collect::<io::Result<Vec<u32>>>()?;
        let by = self.number(&s.by)?;
        if let Some(n) = self.floods.remove(&by) {
            self.put(Entry { state: "flood".into(), by: Some(by), count: n, ..Default::default() })?;
        }
        // the end of the log on disk says which number is next
        if let (None, Some(dir)) = (&self.file, self.dir.clone()) {
            self.resume(&dir, crate::hosting::now().div_euclid(86400))?;
        }
        let id = self.next;
        self.next += 1;
        let mut e = Entry { id, state: state.into(), by: Some(by), via: s.via.into(), command: s.command.map(str::to_string), gated: s.gated, to, ..Default::default() };
        if s.gated {
            e.line = Some(self.people.hide(s.line));
            e.pos = s.pos.map(|p| p.to_array().map(|v| (v * 10.0).round() / 10.0));
            e.place = s.pos.map(|p| crate::world::Place::at(p).id().to_string()).unwrap_or_default();
        }
        Ok(e)
    }
}

/// How a command came when it's by a Potluck developer's powers.
pub const STAFF: &str = "staff";
/// `via` for what someone did as the maker of a creation that runs here.
pub const MAKER: &str = "creation";

/// The world's command log. Clones share it.
#[derive(Resource, Clone)]
pub struct CommandLog {
    book: Arc<Mutex<Book>>,
    /// A server's: it stays in its folder.
    fixed: bool,
    dir: Option<PathBuf>,
}

/// The logs open now, for `saved`.
static OPEN: Mutex<Vec<Weak<Mutex<Book>>>> = Mutex::new(vec![]);

impl Default for CommandLog {
    fn default() -> Self {
        CommandLog::of(None)
    }
}

impl CommandLog {
    fn of(world: Option<PathBuf>) -> CommandLog {
        let dir = world.map(|d| d.join(FOLDER));
        let book = Arc::new(Mutex::new(Book::open(dir.clone())));
        let mut open = OPEN.lock().unwrap();
        open.retain(|b| b.strong_count() > 0);
        open.push(Arc::downgrade(&book));
        CommandLog { book, fixed: false, dir }
    }

    /// A server's own, in its data folder.
    pub fn server(world: PathBuf) -> CommandLog {
        CommandLog { fixed: true, ..CommandLog::of(Some(world)) }
    }

    /// Goes with the world: the one in this folder, or one that isn't kept.
    fn at(&mut self, world: Option<PathBuf>) {
        if !self.fixed && self.dir != world.as_ref().map(|d| d.join(FOLDER)) {
            *self = CommandLog::of(world);
        }
    }

    /// Before a gated command runs. An error, and it mustn't.
    pub fn start(&self, s: &Sent) -> io::Result<u64> {
        let mut b = self.book.lock().unwrap();
        let e = b.entry(s, "started")?;
        let id = e.id;
        b.put(e)?;
        Ok(id)
    }

    /// How one that started went.
    pub fn finish(&self, id: u64, went: Went) {
        self.finish_undo(id, went, vec![]);
    }

    /// The same, for one that undid others.
    pub fn finish_undo(&self, id: u64, went: Went, undid: Vec<u64>) {
        // one that was an undo itself leaves what it undid done again
        for u in &undid {
            self.book.lock().unwrap().undid(*u, true);
        }
        let mut b = self.book.lock().unwrap();
        let why = went.why.map(|w| b.people.hide(&w));
        let undo = b.kept.remove(&id);
        let spoiled = b.spoiled.remove(&id).unwrap_or_default();
        if let Err(e) = b.put(Entry { id, state: "done".into(), ok: Some(went.ok), count: went.count.into(), why, undid, undo, spoiled, ran: went.ran, ..Default::default() }) {
            warn!("The command log couldn't say how command {id} went: {e}");
        }
    }

    /// One that's over already: a public one, or one refused as it was read.
    pub fn whole(&self, s: &Sent, went: Went) -> io::Result<u64> {
        let mut b = self.book.lock().unwrap();
        let mut e = b.entry(s, "done")?;
        (e.ok, e.count) = (Some(went.ok), went.count.into());
        e.why = went.why.filter(|_| s.gated).map(|w| b.people.hide(&w));
        let id = e.id;
        b.put(e)?;
        Ok(id)
    }

    /// People something after the start may name, so it's written by their
    /// numbers.
    pub fn know(&self, people: impl IntoIterator<Item = Person>) {
        let mut b = self.book.lock().unwrap();
        for p in people {
            if let Err(e) = b.number(&p) {
                warn!("The command log can't be written: {e}");
            }
        }
    }

    /// Keeps what a function says, by its hash, so what ran can be read
    /// after its file changes.
    pub fn keep_text(&self, hash: &str, text: &str) {
        let mut b = self.book.lock().unwrap();
        let today = crate::hosting::now().div_euclid(86400);
        let Some(dir) = b.dir.clone().filter(|_| b.texts.get(hash) != Some(&today)) else { return };
        // written again each day it runs, so `tidy` sees it's in use
        let to = dir.join(TEXTS);
        let kept = make(&dir).and_then(|_| make(&to)).and_then(|_| fs::write(to.join(format!("{hash}.tmp")), text)).and_then(|_| fs::rename(to.join(format!("{hash}.tmp")), to.join(format!("{hash}.txt"))));
        match kept {
            Ok(()) => _ = b.texts.insert(hash.to_string(), today),
            Err(e) => warn!("A function's text couldn't be kept: {e}"),
        }
    }

    /// The folder of the world this is the log of, if it's kept.
    pub fn world(&self) -> Option<&Path> {
        self.dir.as_deref().and_then(Path::parent)
    }

    /// One refused for coming too fast: counted, and written with the next.
    pub fn flood(&self, by: &Person) {
        let mut b = self.book.lock().unwrap();
        if let Ok(n) = b.number(by) {
            *b.floods.entry(n).or_default() += 1;
        }
    }

    /// Keeps what a command changed, for `/undo`.
    pub fn keep_undo(&self, id: u64, by: &Person, undo: &crate::commands::undo::Undo) -> io::Result<()> {
        let mut b = self.book.lock().unwrap();
        // people are numbers here too
        let mut undo = undo.clone();
        undo.moved.iter_mut().for_each(|m| m.who = b.people.hide(&m.who));
        undo.kept.iter_mut().for_each(|k| k.who = b.people.hide(&k.who));
        undo.marks.iter_mut().for_each(|m| m.each_name(&|n| b.people.hide(n)));
        undo.lives.iter_mut().for_each(|l| l.each_word(&|w| {
            let hidden = b.people.hide(w);
            // a word that's only like someone's name stays as it is
            if b.people.show(&hidden) == w { hidden } else { w.replace('#', "##") }
        }));
        for t in &mut undo.doors {
            t.key = b.keyed(&t.key, t.name())?.to_string();
            let hide = |w: &mut String| *w = b.people.hide(w);
            t.bans().for_each(|ban| {
                ban.handle = None;
                [&mut ban.name, &mut ban.by, &mut ban.why].into_iter().for_each(hide);
            });
        }
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        serde_json::to_writer(&mut gz, &undo)?;
        let bytes = gz.finish()?;
        let u = Undoes { id, by: b.number(by)?, at: crate::hosting::now(), is_undo: !undo.undid.is_empty(), undone: false };
        match b.dir.clone() {
            Some(dir) => {
                make(&dir)?;
                let dir = dir.join(UNDO);
                make(&dir)?;
                let tmp = dir.join(format!("{id}.tmp"));
                fs::write(&tmp, bytes)?;
                fs::rename(&tmp, dir.join(u.file()))?;
            }
            None => {
                b.undos.push_back((u, bytes));
                if b.undos.len() > KEEP_UNDOS {
                    b.undos.pop_front();
                }
            }
        }
        b.kept.insert(id);
        Ok(())
    }

    /// A command that isn't over yet changed these creations' rounds, which
    /// don't count for the boards now.
    pub fn spoils(&self, id: u64, creations: Vec<String>) {
        self.book.lock().unwrap().spoiled.entry(id).or_default().extend(creations);
    }

    /// Every command whose changes are kept, newest first.
    pub fn undos(&self) -> Vec<Undoes> {
        let b = self.book.lock().unwrap();
        let mut all: Vec<Undoes> = match &b.dir {
            Some(d) => undo_files(d).into_iter().map(|(u, _)| u).collect(),
            None => b.undos.iter().map(|(u, _)| *u).collect(),
        };
        all.sort_by_key(|u| std::cmp::Reverse(u.id));
        all
    }

    /// What one changed.
    pub fn undo(&self, id: u64) -> Result<crate::commands::undo::Undo, String> {
        self.book.lock().unwrap().undo(id)
    }

    /// Everyone by that name, or that handle, by their numbers.
    pub fn called(&self, name: &str) -> Vec<u32> {
        self.book.lock().unwrap().people.called(name)
    }

    /// Someone's number here, if they've one yet.
    pub fn number_of(&self, p: &Person) -> Option<u32> {
        self.book.lock().unwrap().people.people.iter().find(|k| k.key == p.key).map(|k| k.n)
    }

    /// Looks through it on another thread: lines to show, newest first.
    pub fn look(&self, look: Look) -> Receiver<Shown> {
        let (tx, rx) = channel();
        let (people, dir, lines, undos) = {
            let b = self.book.lock().unwrap();
            // from the disk on the thread, where there's a folder
            let undos: Result<Vec<Undoes>, PathBuf> = b.dir.clone().map_or_else(|| Ok(b.undos.iter().map(|(u, _)| *u).collect()), Err);
            (b.people.clone(), b.dir.clone(), b.lines.iter().cloned().collect::<Vec<_>>(), undos)
        };
        std::thread::spawn(move || {
            let found = match &dir {
                Some(d) => search(days(d).into_iter().rev().map(|(day, p)| (day, read_day(&p).unwrap_or_default())), &people, &look, SHOW + 1),
                None => search([(i64::MAX, lines.join("\n"))].into_iter(), &people, &look, SHOW + 1),
            };
            let _ = tx.send(if look.menu { Shown::Page(page(found, &people, &undos.unwrap_or_else(|d| undo_files(&d).into_iter().map(|(u, _)| u).collect()))) } else { Shown::Lines(shown(found, &people, &look)) });
        });
        rx
    }
}

/// The world in this folder was saved: what's been run up to now is in it.
pub fn saved(world: &Path) {
    let dir = world.join(FOLDER);
    let open: Vec<_> = OPEN.lock().unwrap().iter().filter_map(Weak::upgrade).collect();
    for book in open {
        let mut b = book.lock().unwrap();
        // one nobody's written in since says nothing
        if b.dir.as_ref() != Some(&dir) || b.unsaved.is_none() {
            continue;
        }
        for (by, n) in std::mem::take(&mut b.floods) {
            let _ = b.put(Entry { state: "flood".into(), by: Some(by), count: n, ..Default::default() });
        }
        if let Err(e) = b.put(Entry { state: "saved".into(), ..Default::default() }) {
            warn!("The command log couldn't be written: {e}");
        }
    }
}

/// Keeps the log with the world being played.
pub fn follow(mut log: ResMut<CommandLog>, current: Res<crate::worlds::Current>) {
    let world = current.id.as_deref().and_then(crate::worlds::folder);
    if log.dir != world.as_ref().map(|d| d.join(FOLDER)) {
        log.at(world);
    }
}

// ---------- on disk ----------

/// A command whose changes are kept: all of it is in the file's name, so
/// finding one reads no files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Undoes {
    pub id: u64,
    pub by: u32,
    pub at: i64,
    /// It's an `/undo` itself.
    pub is_undo: bool,
    pub undone: bool,
}

impl Undoes {
    fn file(&self) -> String {
        format!("{}-{}-{}{}{}.gz", self.id, self.by, self.at, if self.is_undo { "-undo" } else { "" }, if self.undone { "-undone" } else { "" })
    }

    fn read(name: &str) -> Option<Undoes> {
        let mut parts = name.strip_suffix(".gz")?.split('-');
        let mut u = Undoes { id: parts.next()?.parse().ok()?, by: parts.next()?.parse().ok()?, at: parts.next()?.parse().ok()?, is_undo: false, undone: false };
        for p in parts {
            match p {
                "undo" => u.is_undo = true,
                "undone" => u.undone = true,
                _ => return None,
            }
        }
        Some(u)
    }
}

/// The files of what commands changed, in a log's folder.
fn undo_files(dir: &Path) -> Vec<(Undoes, PathBuf)> {
    let files = fs::read_dir(dir.join(UNDO)).into_iter().flatten().flatten();
    files.filter_map(|f| Some((Undoes::read(f.file_name().to_str()?)?, f.path()))).collect()
}

/// The folder, in a world's that's there: a deleted world stays deleted.
fn make(dir: &Path) -> io::Result<()> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        r => r,
    }
}

fn hash(line: &str) -> String {
    Sha256::digest(line.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A day since 1970 as `2026-12-25`.
pub(crate) fn date(day: i64) -> String {
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}

/// And back.
fn day_of(date: &str) -> Option<i64> {
    let mut n = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (n.next()??, n.next()??, n.next()??);
    if n.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    Some(era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468)
}

/// The log's files, oldest first, one a day.
pub(crate) fn days(dir: &Path) -> Vec<(i64, PathBuf)> {
    let mut all: Vec<(i64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let day = name.strip_suffix(".jsonl").or_else(|| name.strip_suffix(".jsonl.gz"))?;
            Some((day_of(day)?, f.path()))
        })
        .collect();
    // while one's being packed it's there twice: the plain one counts
    all.sort_by_key(|(d, p)| (*d, p.extension().is_some_and(|e| e == "gz")));
    all.dedup_by_key(|(d, _)| *d);
    all
}

fn read_day(path: &Path) -> io::Result<String> {
    let mut bytes = vec![];
    if path.extension().is_some_and(|e| e == "gz") {
        flate2::read::GzDecoder::new(File::open(path)?).read_to_end(&mut bytes)?;
    } else {
        File::open(path)?.read_to_end(&mut bytes)?;
    }
    // a line cut short in the middle of a letter is still a line
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Packs the days before this one, and lets go of the oldest, on a thread.
fn tidy(dir: PathBuf, today: i64) {
    std::thread::spawn(move || {
        for (_, path) in undo_files(&dir).into_iter().filter(|(u, _)| u.at.div_euclid(86400) < today - KEEP_UNDO_DAYS) {
            if let Err(e) = fs::remove_file(&path) {
                warn!("Couldn't put away {}: {e}", path.display());
            }
        }
        let old = std::time::Duration::from_secs(((KEEP_DAYS + 1) * 86400) as u64);
        for f in fs::read_dir(dir.join(TEXTS)).into_iter().flatten().flatten() {
            if f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > old)) {
                let _ = fs::remove_file(f.path());
            }
        }
        for (day, path) in days(&dir).into_iter().filter(|(d, _)| *d < today) {
            let done = if day < today - KEEP_DAYS {
                fs::remove_file(&path)
            } else if path.extension().is_some_and(|e| e == "jsonl") {
                pack(&path)
            } else {
                Ok(())
            };
            if let Err(e) = done {
                warn!("Couldn't put away {}: {e}", path.display());
            }
        }
    });
}

fn pack(path: &Path) -> io::Result<()> {
    // one at a time: another may be at the same day, and have it packed by now
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if !path.exists() && path.with_extension("jsonl.gz").exists() {
        return Ok(());
    }
    let bytes = fs::read(path)?;
    let tmp = path.with_extension("tmp");
    let mut gz = flate2::write::GzEncoder::new(File::create(&tmp)?, flate2::Compression::default());
    gz.write_all(&bytes)?;
    gz.finish()?.sync_all()?;
    fs::rename(&tmp, path.with_extension("jsonl.gz"))?;
    fs::remove_file(path)
}

/// Checks that every line follows the one before it: how many there are, or
/// where it breaks.
pub fn verify(world: &Path) -> Result<usize, String> {
    let mut n = 0;
    let mut prev: Option<String> = None;
    for (day, path) in days(&world.join(FOLDER)) {
        let text = read_day(&path).map_err(|e| format!("{} can't be read: {e}", path.display()))?;
        for (i, line) in text.lines().enumerate() {
            // a line cut short as the game stopped can't be read, but the
            // one after it still has to follow it
            if let Ok(e) = serde_json::from_str::<Entry>(line) {
                if prev.as_ref().is_some_and(|p| *p != e.prev) {
                    return Err(format!("{} line {} doesn't follow the line before it: something was changed or taken out", date(day), i + 1));
                }
            }
            prev = Some(hash(line));
            n += 1;
        }
    }
    Ok(n)
}

// ---------- looking ----------

/// What to look for, as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Find {
    pub by: Option<String>,
    pub command: Option<String>,
    pub since: Option<String>,
    pub near: Option<String>,
    pub failed: bool,
    pub id: Option<String>,
    /// Only ones before this number.
    pub before: Option<String>,
    /// For the Command log page.
    pub menu: bool,
}

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    by: Option<String>,
    command: Option<String>,
    /// Not before this, in Unix seconds.
    since: Option<i64>,
    near: Option<(Vec3, f32)>,
    failed: bool,
    id: Option<u64>,
    before: Option<u64>,
    menu: bool,
}

impl Find {
    /// Checked, for someone standing at `at`.
    pub fn look(self, at: Option<Vec3>) -> Result<Look, String> {
        let since = match &self.since {
            Some(s) => Some(crate::hosting::now() - seconds(s).ok_or_else(|| format!("since: expected a time like 30m, 2h or 3d, got \"{s}\"."))?),
            None => None,
        };
        let near = match &self.near {
            Some(n) => {
                let blocks = n.parse::<f32>().ok().filter(|n| n.is_finite() && *n > 0.0).ok_or_else(|| format!("near: expected a number of blocks, got \"{n}\"."))?;
                Some((at.ok_or("The console isn't anywhere, so nothing's near it.")?, blocks))
            }
            None => None,
        };
        let number = |word: &str, n: &Option<String>| match n {
            Some(n) => n.trim_start_matches('#').parse::<u64>().map(Some).map_err(|_| format!("{word}: expected a command's number, got \"{n}\".")),
            None => Ok(None),
        };
        let (id, before) = (number("id", &self.id)?, number("before", &self.before)?);
        Ok(Look { by: self.by, command: self.command.map(|c| c.trim_start_matches('/').to_lowercase()), since, near, failed: self.failed, id, before, menu: self.menu })
    }
}

/// `90s`, `30m`, `2h` or `3d` of real time, in seconds.
pub fn seconds(s: &str) -> Option<i64> {
    let s = s.trim().to_lowercase();
    let (n, per) = [('s', 1.0), ('m', 60.0), ('h', 3600.0), ('d', 86400.0)].iter().find_map(|(c, per)| s.strip_suffix(*c).map(|n| (n, *per)))?;
    n.parse::<f64>().ok().filter(|n| (0.0..1e6).contains(n)).map(|n| (n * per) as i64)
}

impl Look {
    fn takes(&self, e: &Entry, by: Option<&[u32]>) -> bool {
        self.id.is_none_or(|id| e.id == id)
            && self.before.is_none_or(|n| e.id > 0 && e.id < n)
            && by.is_none_or(|by| e.by.is_some_and(|n| by.contains(&n)))
            && self.command.as_deref().is_none_or(|c| e.command.as_deref().is_some_and(|n| n == c || n.strip_prefix(c).is_some_and(|n| n.starts_with(' '))))
            && self.since.is_none_or(|t| e.at >= t)
            && (!self.failed || e.ok == Some(false))
            && self.near.is_none_or(|(at, r)| e.pos.is_some_and(|p| Vec3::from_array(p).distance(at) <= r))
    }
}

/// A command as the log has it now, and whether the world lost it.
type Found = (Entry, bool);

/// Commands that fit, newest first, from days newest first.
fn search(days: impl Iterator<Item = (i64, String)>, people: &People, look: &Look, most: usize) -> Vec<Found> {
    let by = look.by.as_deref().map(|n| people.called(n));
    let mut out = vec![];
    // what came of ones that started the day before
    let mut done: HashMap<u64, Entry> = HashMap::new();
    let mut lost: Vec<(u64, u64)> = vec![];
    // which command undid which, but not where that was undone too
    let mut undone: HashMap<u64, u64> = HashMap::new();
    for (day, text) in days {
        if look.since.is_some_and(|t| day < t.div_euclid(86400)) {
            break;
        }
        for line in text.lines().rev() {
            let Ok(mut e) = serde_json::from_str::<Entry>(line) else { continue };
            match e.state.as_str() {
                "lost" => lost.push((e.from, e.id)),
                // the end of one that says when it started
                "done" if e.by.is_none() => {
                    if !undone.contains_key(&e.id) {
                        undone.extend(e.undid.iter().map(|u| (*u, e.id)));
                    }
                    done.insert(e.id, e);
                    continue;
                }
                "started" => {
                    if let Some(d) = done.remove(&e.id) {
                        (e.ok, e.count, e.why, e.state, e.undid, e.spoiled, e.ran) = (d.ok, d.count, d.why, d.state, d.undid, d.spoiled, d.ran);
                    }
                }
                "done" => {}
                "flood" if look.id.is_none() => {}
                _ => continue,
            }
            if e.state == "lost" || !look.takes(&e, by.as_deref()) {
                continue;
            }
            e.undone = undone.get(&e.id).copied().unwrap_or(0);
            // only what changes a world can be lost with it
            let gone = e.gated && e.ok != Some(false) && lost.iter().any(|(a, b)| (*a..=*b).contains(&e.id));
            out.push((e, gone));
            if out.len() >= most {
                return out;
            }
        }
    }
    out
}

/// How long ago, in a word or two.
pub fn ago(secs: i64) -> String {
    match secs {
        ..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..172800 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86400),
    }
}

/// One in a line: what was run and how it went.
fn words(e: &Entry, gone: bool, people: &People) -> String {
    let (what, how) = told(e, gone, people);
    if how.is_empty() { what } else { format!("{what}: {how}") }
}

/// What was run, and what there's to say of how it went.
fn told(e: &Entry, gone: bool, people: &People) -> (String, String) {
    if e.state == "flood" {
        return (format!("{} refused for coming too fast", e.count), String::new());
    }
    let what = match (&e.line, &e.command) {
        (Some(l), _) => people.show(l),
        (None, Some(c)) => format!("/{c}{}", e.to.iter().map(|n| format!(" {}", people.name(*n))).collect::<String>()),
        (None, None) => "not a command".into(),
    };
    let mut how = vec![];
    match (e.ok, &e.why) {
        (None, _) => how.push("started, and never finished".to_string()),
        (Some(false), Some(why)) => how.push(format!("didn't work ({})", people.show(why).trim_end_matches('.'))),
        (Some(false), None) if e.command.is_some() => how.push("didn't work".into()),
        _ => {}
    }
    if let Some(r) = &e.ran {
        let some = |n: u32, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
        let mut did = format!("ran {}", some(r.commands, "command"));
        if r.runs > 1 {
            did += &format!(" in {}", some(r.runs, "run"));
        }
        if r.failed > 0 && e.ok == Some(true) {
            did += &format!(", {} didn't work", r.failed);
            if let Some(why) = &e.why {
                did += &format!(" ({})", people.show(why).trim_end_matches('.'));
            }
        }
        if r.skipped > 0 {
            did += &format!(", skipped {}", some(r.skipped, "time"));
        }
        how.push(did);
    }
    match e.undid.as_slice() {
        [] => {}
        [one] => how.push(format!("undid #{one}")),
        many => how.push(format!("undid {} commands", many.len())),
    }
    if !e.spoiled.is_empty() {
        how.push(format!("stopped a round of {} counting for the boards", e.spoiled.join(" and ")));
    }
    if e.undone > 0 {
        how.push(format!("undone by #{}", e.undone));
    }
    if gone {
        how.push("lost when the world went back to its last save".into());
    }
    (what, how.join(", "))
}

/// A command as the Command log page shows it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: u64,
    pub by: String,
    pub line: String,
    /// What there's to say of how it went: "didn't work (why)", "undone by #4".
    pub how: String,
    /// Seconds since.
    pub ago: i64,
    pub via: String,
    pub at: Option<[i32; 3]>,
    pub dusk: bool,
    pub count: u64,
    /// `/undo` can still put back what it changed.
    pub undo: bool,
}

/// Some of the log, newest first, and whether there's more before it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub rows: Vec<Row>,
    pub more: bool,
}

/// What looking found, for the chat box or for the page.
pub enum Shown {
    Lines(Vec<(String, String)>),
    Page(Page),
}

impl Shown {
    pub fn lines(self) -> Vec<(String, String)> {
        match self {
            Shown::Lines(l) => l,
            Shown::Page(p) => p.rows.into_iter().map(|r| (r.by, r.line)).collect(),
        }
    }

    /// For the game of whoever asked.
    pub fn told(self) -> crate::commands::Do {
        match self {
            Shown::Lines(l) => crate::commands::Do::Lines(l),
            Shown::Page(p) => crate::commands::Do::Log(p),
        }
    }
}

/// How it came, when it wasn't typed in chat.
fn via(e: &Entry) -> String {
    match e.via.as_str() {
        STAFF => "as a Potluck developer".to_string(),
        MAKER => "as the maker of a creation here".to_string(),
        "" => "from chat".into(),
        v => format!("from {v}"),
    }
}

fn page(mut found: Vec<Found>, people: &People, undos: &[Undoes]) -> Page {
    let now = crate::hosting::now();
    let more = found.len() > SHOW;
    found.truncate(SHOW);
    let rows = found.into_iter().map(|(e, gone)| {
        let (line, how) = told(&e, gone, people);
        let undo = e.id > 0 && !gone && undos.iter().any(|u| u.id == e.id && !u.undone);
        Row { id: e.id, by: e.by.map(|n| people.name(n)).unwrap_or_default(), line, how, ago: now - e.at, via: via(&e), at: e.pos.map(|p| p.map(|n| n.floor() as i32)), dusk: e.place == "dusk", count: e.count as u64, undo }
    });
    Page { rows: rows.collect(), more }
}

/// What `/log` shows.
fn shown(mut found: Vec<Found>, people: &People, look: &Look) -> Vec<(String, String)> {
    let now = crate::hosting::now();
    if let (Some(_), [(e, gone)]) = (look.id, found.as_slice()) {
        let mut out = vec![(format!("Command {}", e.id), words(e, *gone, people)), ("By".into(), format!("{}, {}, {}", e.by.map(|n| people.name(n)).unwrap_or_default(), ago(now - e.at), via(e)))];
        if let Some(p) = e.pos {
            let dusk = if e.place == "dusk" { " in the Long Dusk" } else { "" };
            out.push(("At".into(), format!("{}, {}, {}{dusk}", p[0].floor(), p[1].floor(), p[2].floor())));
        }
        for (name, hash) in e.ran.iter().flat_map(|r| &r.files) {
            out.push((name.clone(), format!("as it was then: {TEXTS}/{}.txt beside the log", hash)));
        }
        if e.count > 0 {
            out.push(("Changed".into(), e.count.to_string()));
        }
        return out;
    }
    if found.is_empty() {
        return vec![("Command log".into(), "Nothing like that.".into())];
    }
    let more = found.len() > SHOW;
    found.truncate(SHOW);
    let mut out: Vec<(String, String)> = found
        .iter()
        .map(|(e, gone)| {
            let who = e.by.map(|n| people.name(n)).unwrap_or_default();
            (if e.id > 0 { format!("#{} {who}", e.id) } else { who }, format!("{} ({})", words(e, *gone, people), ago(now - e.at)))
        })
        .collect();
    if more {
        out.push(("Command log".into(), "There are more: by=, command=, since= and failed find them.".into()));
    }
    // the newest nearest the field, as chat goes
    out.reverse();
    out
}

/// `potluck-server --log`: prints the logs in this data folder, a server's
/// own and each of its worlds', and checks them. Ends with 1 if one breaks.
pub fn cli(data: &Path, args: &[String]) -> i32 {
    let arg = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("--{k}="))).map(str::to_string);
    let find = Find { by: arg("by"), command: arg("command"), since: arg("since"), near: None, failed: args.iter().any(|a| a == "--failed"), id: arg("id"), before: arg("before"), menu: false };
    let look = match find.look(None) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("potluck-server: {e}");
            return 2;
        }
    };
    let mut worlds = vec![data.to_path_buf()];
    let mut inside: Vec<PathBuf> = fs::read_dir(data.join("worlds")).into_iter().flatten().flatten().map(|f| f.path()).collect();
    inside.sort();
    worlds.extend(inside);
    worlds.retain(|w| w.join(FOLDER).is_dir());
    if worlds.is_empty() {
        println!("No commands have been run in {}.", data.display());
        return 0;
    }
    let mut code = 0;
    for w in worlds {
        let dir = w.join(FOLDER);
        println!("{}", dir.display());
        let people = People::load(&dir);
        let found = search(days(&dir).into_iter().rev().map(|(d, p)| (d, read_day(&p).unwrap_or_default())), &people, &look, usize::MAX);
        for (e, gone) in found.iter().rev() {
            let t = e.at.rem_euclid(86400);
            let at = e.pos.map(|p| format!(" at {}, {}, {}", p[0].floor(), p[1].floor(), p[2].floor())).unwrap_or_default();
            println!("{} {:02}:{:02}:{:02} UTC  #{} {}{at}  {}", date(e.at.div_euclid(86400)), t / 3600, t / 60 % 60, t % 60, e.id, e.by.map(|n| people.name(n)).unwrap_or_default(), words(e, *gone, &people));
        }
        match verify(&w) {
            Ok(n) => println!("{} shown. All {n} lines of the log follow each other.", found.len()),
            Err(e) => {
                println!("{} shown. THE LOG IS BROKEN: {e}.", found.len());
                code = 1;
            }
        }
    }
    code
}

pub mod copy;
#[cfg(test)]
mod tests;
