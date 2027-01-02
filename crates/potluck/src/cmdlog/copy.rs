//! The market's copy of the command log (docs/commands-plan.md, section 10;
//! docs/market-api.md, "The command log"): what a fleet node reads of a
//! world's log to send on. It only reads: the lines go as they were written,
//! so the market can check that each follows the one before it.

use std::io::{Seek, SeekFrom};

use super::*;

/// How far into a log the market's copy goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    day: i64,
    /// Bytes into that day, past the line `last` is the hash of.
    at: usize,
    pub last: String,
}

/// Where the market left off: after the line that's the first of these
/// hashes the log here has. None when it has none of them.
pub fn find(world: &Path, hashes: &[String]) -> io::Result<Option<Place>> {
    let mut best: Option<(usize, Place)> = None;
    if hashes.is_empty() {
        return Ok(None);
    }
    for (day, path) in days(&world.join(FOLDER)).into_iter().rev() {
        let text = read_bytes(&path)?;
        let mut at = 0;
        for line in text.split_inclusive(|b| *b == b'\n').filter(|l| l.ends_with(b"\n")) {
            at += line.len();
            let last = hash(&words(line));
            if let Some(i) = hashes.iter().position(|h| *h == last).filter(|i| best.as_ref().is_none_or(|(b, _)| i < b)) {
                best = Some((i, Place { day, at, last }));
            }
        }
        if matches!(best, Some((0, _))) {
            break;
        }
    }
    Ok(best.map(|(_, p)| p))
}

/// The next lines after a place, at most so many bytes of them (one line at
/// least), and the place after those. From the start of it with no place.
pub fn after(world: &Path, from: Option<&Place>, most: usize) -> io::Result<(Vec<String>, Place)> {
    let mut place = from.cloned().unwrap_or_default();
    let (mut lines, mut size) = (vec![], 0);
    for (day, path) in days(&world.join(FOLDER)) {
        if from.is_some() && day < place.day {
            continue;
        }
        let skip = if from.is_some() && day == place.day { place.at } else { 0 };
        let bytes = read_from(&path, skip)?;
        let mut at = skip;
        // the last one may still be being written
        for line in bytes.split_inclusive(|b| *b == b'\n').filter(|l| l.ends_with(b"\n")) {
            if size > 0 && size + line.len() > most {
                return Ok((lines, place));
            }
            size += line.len();
            at += line.len();
            let text = words(line);
            place = Place { day, at, last: hash(&text) };
            lines.push(text);
        }
    }
    Ok((lines, place))
}

/// Everyone in a world's log: their number, what tells them from others (a
/// handle with an @, or the name they play by) and their name.
pub fn people(world: &Path) -> Vec<(u32, String, String)> {
    People::load(&world.join(FOLDER)).people.into_iter().map(|k| (k.n, k.key, k.name)).collect()
}

/// What a function said, by its hash.
pub fn text(world: &Path, hash: &str) -> Option<String> {
    let good = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
    good.then(|| fs::read_to_string(world.join(FOLDER).join(TEXTS).join(format!("{hash}.txt"))).ok())?
}

/// A line as `verify` reads it, without its end.
fn words(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    let text = text.strip_suffix('\n').unwrap_or(&text);
    text.strip_suffix('\r').unwrap_or(text).to_string()
}

fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    read_from(path, 0)
}

/// A day's file from so many bytes in, unpacked when it's packed.
fn read_from(path: &Path, skip: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    let mut file = File::open(path)?;
    if path.extension().is_some_and(|e| e == "gz") {
        flate2::read::GzDecoder::new(file).read_to_end(&mut bytes)?;
        bytes.drain(..skip.min(bytes.len()));
    } else {
        if file.metadata()?.len() < skip as u64 {
            return Err(io::Error::other("it's another log than it was"));
        }
        file.seek(SeekFrom::Start(skip as u64))?;
        file.read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}
