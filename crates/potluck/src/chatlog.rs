//! A server's chat, kept for whoever runs it: `chat/` in a world's folder, a
//! file of JSON lines a day (UTC), for as long as the command log. Days
//! before today's are packed (`.jsonl.gz`, which `zcat` reads).

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bevy::log::warn;

use crate::chat::Line;
use crate::cmdlog::{date, days, KEEP_DAYS};

/// The folder in a world's own.
pub const FOLDER: &str = "chat";
/// The one file and the older half beside it, from before there was a folder.
const BEFORE: [&str; 2] = ["chat.jsonl", "chat.old.jsonl"];

pub struct ChatLog {
    world: PathBuf,
    /// The day it was last tidied, since 1970.
    tidied: i64,
}

impl ChatLog {
    pub fn new(world: PathBuf) -> ChatLog {
        ChatLog { world, tidied: i64::MIN }
    }

    /// Adds a line to its day's file.
    pub fn write(&self, line: &Line) {
        let dir = self.world.join(FOLDER);
        let path = dir.join(format!("{}.jsonl", date(line.at.div_euclid(86400))));
        let put = || -> io::Result<()> {
            fs::create_dir_all(&dir)?;
            let mut f = fs::OpenOptions::new().create(true).append(true).open(&path)?;
            f.write_all(format!("{}\n", serde_json::to_string(line)?).as_bytes())
        };
        if let Err(e) = put() {
            warn!("Chat couldn't be written to {}: {e}", path.display());
        }
    }

    /// Once as it starts and as each day does: lets go of what's old and
    /// packs the days before, on a thread.
    pub fn tidy(&mut self, now: i64) {
        let today = now.div_euclid(86400);
        if self.tidied != today {
            self.tidied = today;
            let world = self.world.clone();
            std::thread::spawn(move || {
                forget_old(&world, now);
                pack_days(&world, today);
            });
        }
    }
}

/// Lets go of a world's chat from more than `KEEP_DAYS` days ago. Nothing is
/// packed, so a server may ask it of a world that's running, or asleep.
pub fn forget_old(world: &Path, now: i64) {
    let today = now.div_euclid(86400);
    let old = days(&world.join(FOLDER)).into_iter().filter(|(d, _)| *d < today - KEEP_DAYS).map(|(_, p)| p);
    // nothing's written to these any more, so their last line is as old as they are
    let before = BEFORE.iter().map(|n| world.join(n)).filter(|p| {
        let at = fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        at.is_some_and(|t| (t.as_secs() as i64).div_euclid(86400) < today - KEEP_DAYS)
    });
    for path in old.chain(before) {
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => warn!("Couldn't put away {}: {e}", path.display()),
            _ => {}
        }
    }
}

fn pack_days(world: &Path, today: i64) {
    for (_, path) in days(&world.join(FOLDER)).into_iter().filter(|(d, p)| *d < today && p.extension().is_some_and(|e| e == "jsonl")) {
        if let Err(e) = pack(&path) {
            warn!("Couldn't pack {}: {e}", path.display());
        }
    }
}

/// Packs a day, after what's packed of it already (a clock that went back
/// writes to a day again).
fn pack(path: &Path) -> io::Result<()> {
    let (packed, tmp) = (path.with_extension("jsonl.gz"), path.with_extension("tmp"));
    let mut bytes = vec![];
    if packed.exists() {
        flate2::read::GzDecoder::new(File::open(&packed)?).read_to_end(&mut bytes)?;
    }
    bytes.extend(fs::read(path)?);
    let mut gz = flate2::write::GzEncoder::new(File::create(&tmp)?, flate2::Compression::default());
    gz.write_all(&bytes)?;
    gz.finish()?.sync_all()?;
    fs::rename(&tmp, &packed)?;
    fs::remove_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("potluck-chatlog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn line(text: &str, day: i64) -> Line {
        Line { id: 1, name: "Ada".into(), from: crate::chat::Source::Player(2), text: text.into(), place: None, young: false, to: None, plain: None, at: day * 86400 + 60 }
    }

    /// Chat stays for 90 days, however much there is, and no longer.
    #[test]
    fn chat_is_kept_for_ninety_days() {
        let (dir, today) = (world("days"), 20_820);
        let log = ChatLog::new(dir.clone());
        for (text, ago) in [("too old", 91), ("just in time", 90), ("yesterday", 1), ("now", 0)] {
            log.write(&line(text, today - ago));
        }
        // a server asks this of a world that's asleep too
        forget_old(&dir, today * 86400 + 99);
        let names = || {
            let mut all: Vec<String> = fs::read_dir(dir.join(FOLDER)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
            all.sort();
            all
        };
        let name = |ago: i64, end: &str| format!("{}.{end}", date(today - ago));
        assert_eq!(names(), [name(90, "jsonl"), name(1, "jsonl"), name(0, "jsonl")]);
        pack_days(&dir, today);
        assert_eq!(names(), [name(90, "jsonl.gz"), name(1, "jsonl.gz"), name(0, "jsonl")]);
        // a day written to again after it's packed loses nothing
        log.write(&line("yesterday again", today - 1));
        pack_days(&dir, today);
        let mut text = String::new();
        flate2::read::GzDecoder::new(File::open(dir.join(FOLDER).join(name(1, "jsonl.gz"))).unwrap()).read_to_string(&mut text).unwrap();
        let said: Vec<String> = text.lines().map(|l| serde_json::from_str::<Line>(l).unwrap().text).collect();
        assert_eq!(said, ["yesterday", "yesterday again"]);
        let _ = fs::remove_dir_all(dir);
    }

    /// The files from before there was a folder stay until their last line
    /// is that old too.
    #[test]
    fn the_old_chat_files_go_in_time() {
        let dir = world("before");
        for n in BEFORE {
            fs::write(dir.join(n), "{}\n").unwrap();
        }
        let now = crate::hosting::now();
        forget_old(&dir, now);
        assert!(BEFORE.iter().all(|n| dir.join(n).exists()));
        forget_old(&dir, now + 92 * 86400);
        assert!(BEFORE.iter().all(|n| !dir.join(n).exists()));
        let _ = fs::remove_dir_all(dir);
    }
}
