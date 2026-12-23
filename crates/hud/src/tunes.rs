//! A game's own music (`[tunes.calm]` in potluck.toml): notes in rows, a
//! part to an instrument, going round for as long as the game wants them.
//! The game makes the sound of each part itself, so a tune is a few lines
//! of text, the same everywhere, and nobody else's recording.

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};

pub const MAX_TUNES: usize = 8;
pub const MAX_PARTS: usize = 6;
/// Steps in one part.
pub const MAX_STEPS: usize = 256;
/// Notes at once in one part.
pub const MAX_CHORD: usize = 4;
/// How long a tune may go before it comes round, in seconds.
pub const LONGEST: f32 = 60.0;
/// Parts of all a creation's tunes together, in seconds: what a player's
/// game makes and keeps.
pub const MOST_SECONDS: f32 = 600.0;
pub const WAVES: &[&str] = &["sine", "triangle", "saw", "square", "noise"];
const TUNE_KEYS: &[&str] = &["tempo", "step", "parts"];
const PART_KEYS: &[&str] = &["wave", "notes", "gain", "attack", "decay", "lowpass", "highpass", "wobble"];

#[derive(Clone, Debug, PartialEq)]
pub struct Tune {
    /// Seconds a step takes.
    pub step: f32,
    /// Steps before it comes round: the longest part's.
    pub steps: usize,
    pub parts: BTreeMap<String, Part>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub wave: usize,
    pub notes: Vec<Note>,
    /// Steps in this part, which goes round by itself when it's shorter.
    pub steps: usize,
    pub gain: f32,
    pub attack: f32,
    pub decay: f32,
    /// Times a second, and how far, in shares of a semitone.
    pub wobble: (f32, f32),
    pub lowpass: Option<f32>,
    pub highpass: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// The step it starts on and how many it holds.
    pub at: usize,
    pub hold: usize,
    /// Hz, one for each note of a chord.
    pub hz: Vec<f32>,
}

impl Tune {
    pub fn seconds(&self) -> f32 {
        self.step * self.steps as f32
    }
}

/// "C5", "F#4" or "Bb3" in Hz; with no number it's in the middle octave.
pub fn hz(name: &str) -> Option<f32> {
    let mut c = name.chars();
    let step = match c.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = c.as_str();
    let (shift, octave) = match rest.chars().next() {
        Some('#') => (1, &rest[1..]),
        Some('b') => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let octave: i32 = if octave.is_empty() { 4 } else { octave.parse().ok().filter(|o| (0..=8).contains(o))? };
    Some(440.0 * 2f32.powf((12 * (octave + 1) + step + shift - 69) as f32 / 12.0))
}

/// Reads a creation's `[tunes]`, saying plainly what's wrong.
pub fn read(tunes: &BTreeMap<String, Json>) -> Result<BTreeMap<String, Tune>, String> {
    if tunes.len() > MAX_TUNES {
        return Err(format!("a creation has {MAX_TUNES} tunes at most, and this one has {}", tunes.len()));
    }
    let mut out = BTreeMap::new();
    let mut seconds = 0.0;
    for (name, v) in tunes {
        if !crate::name_ok(name) {
            return Err(format!("tunes.{name}: a tune's name is letters, numbers, - and _, 32 at most"));
        }
        let t = tune(name, v)?;
        seconds += t.seconds() * t.parts.len() as f32;
        out.insert(name.clone(), t);
    }
    if seconds > MOST_SECONDS {
        return Err(format!("its tunes come to {seconds:.0} seconds, counting each part, and the most is {MOST_SECONDS:.0}"));
    }
    Ok(out)
}

fn known(what: &str, t: &Map<String, Json>, keys: &[&str]) -> Result<(), String> {
    match t.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(k) => Err(format!("{what}: there's no \"{k}\" (there's {})", keys.join(", "))),
        None => Ok(()),
    }
}

fn number(what: &str, t: &Map<String, Json>, key: &str, usual: f32, lo: f32, hi: f32) -> Result<f32, String> {
    match t.get(key) {
        None => Ok(usual),
        Some(v) => v.as_f64().map(|n| n as f32).filter(|n| (lo..=hi).contains(n)).ok_or_else(|| format!("{what}: {key} is a number from {lo} to {hi}")),
    }
}

fn tune(name: &str, v: &Json) -> Result<Tune, String> {
    let what = format!("tunes.{name}");
    let Json::Object(t) = v else {
        return Err(format!("{what}: a tune is a table, [tunes.{name}], with its parts under it, [tunes.{name}.parts.melody]"));
    };
    known(&what, t, TUNE_KEYS)?;
    let tempo = number(&what, t, "tempo", 100.0, 40.0, 240.0)?;
    let step = number(&what, t, "step", 0.5, 0.125, 4.0)? * 60.0 / tempo;
    let parts = match t.get("parts") {
        Some(Json::Object(p)) if !p.is_empty() => p,
        _ => return Err(format!("{what}: it needs a part, [tunes.{name}.parts.melody] with notes")),
    };
    if parts.len() > MAX_PARTS {
        return Err(format!("{what}: {MAX_PARTS} parts at most"));
    }
    let mut out = BTreeMap::new();
    for (n, p) in parts {
        let what = format!("{what}.parts.{n}");
        if !crate::name_ok(n) {
            return Err(format!("{what}: a part's name is letters, numbers, - and _, 32 at most"));
        }
        out.insert(n.clone(), part(&what, p)?);
    }
    let steps = out.values().map(|p| p.steps).max().unwrap_or(1);
    let t = Tune { step, steps, parts: out };
    if t.seconds() > LONGEST {
        return Err(format!("{what}: it goes {:.0} seconds before it comes round, and the most is {LONGEST:.0}", t.seconds()));
    }
    Ok(t)
}

fn part(what: &str, v: &Json) -> Result<Part, String> {
    let Json::Object(t) = v else { return Err(format!("{what}: a part is a table with notes")) };
    known(what, t, PART_KEYS)?;
    let wave = match t.get("wave") {
        None => 1,
        Some(v) => v.as_str().and_then(|w| WAVES.iter().position(|x| *x == w)).ok_or_else(|| format!("{what}: wave is one of {}", WAVES.join(", ")))?,
    };
    let Some(Json::String(written)) = t.get("notes") else {
        return Err(format!("{what}: notes are words like \"C5 . E5 G5 | - A4+C5 . x\": . holds the last note, - is quiet, x is a hit, and bars are only for reading"));
    };
    let (notes, steps) = notes(what, written)?;
    let filter = |k: &str| -> Result<Option<f32>, String> { t.get(k).map(|_| number(what, t, k, 0.0, 20.0, 20000.0)).transpose() };
    let wobble = match t.get("wobble") {
        None => (0.0, 0.0),
        Some(Json::Array(a)) if a.len() == 2 && a.iter().all(|n| n.is_number()) => (a[0].as_f64().unwrap_or(0.0).clamp(0.0, 20.0) as f32, a[1].as_f64().unwrap_or(0.0).clamp(0.0, 2.0) as f32),
        _ => return Err(format!("{what}: wobble is [times a second, how far in semitones]")),
    };
    Ok(Part { wave, notes, steps, gain: number(what, t, "gain", 0.5, 0.0, 1.0)?, attack: number(what, t, "attack", 0.01, 0.0, 4.0)?, decay: number(what, t, "decay", 0.4, 0.01, 10.0)?, wobble, lowpass: filter("lowpass")?, highpass: filter("highpass")? })
}

fn notes(what: &str, written: &str) -> Result<(Vec<Note>, usize), String> {
    let mut out: Vec<Note> = vec![];
    let mut at = 0;
    let mut held = false;
    for w in written.split_whitespace().filter(|w| !w.chars().all(|c| c == '|')) {
        if at == MAX_STEPS {
            return Err(format!("{what}: {MAX_STEPS} steps at most"));
        }
        match w {
            "." => {
                if let Some(n) = out.last_mut().filter(|_| held) {
                    n.hold += 1;
                }
            }
            "-" => held = false,
            _ => {
                let hz: Option<Vec<f32>> = if w == "x" { Some(vec![220.0]) } else { w.split('+').map(hz).collect() };
                let hz = hz.filter(|h| h.len() <= MAX_CHORD).ok_or_else(|| format!("{what}: \"{w}\" isn't a note (C5, F#4, Bb3, up to {MAX_CHORD} at once with +, or . - x)"))?;
                out.push(Note { at, hold: 1, hz });
                held = true;
            }
        }
        at += 1;
    }
    if out.is_empty() {
        return Err(format!("{what}: it has no notes"));
    }
    Ok((out, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(notes: &str) -> Result<Tune, String> {
        tune("calm", &serde_json::json!({ "tempo": 120, "parts": { "melody": { "notes": notes } } }))
    }

    #[test]
    fn notes_read_as_written() {
        let t = one("C5 . E5 - | . A4+C5 x").unwrap();
        let p = &t.parts["melody"];
        assert_eq!((t.steps, p.notes.len()), (7, 4));
        assert_eq!(t.step, 0.25);
        assert_eq!((p.notes[0].hold, p.notes[1].hold), (2, 1), "a rest ends the note, and holding after it holds nothing");
        assert_eq!(p.notes[2].hz.len(), 2);
        assert!((hz("A4").unwrap() - 440.0).abs() < 0.01 && hz("H2").is_none());
    }

    #[test]
    fn mistakes_are_said_plainly() {
        assert!(one("C5 Q").unwrap_err().contains("\"Q\" isn't a note"));
        assert!(one("- -").unwrap_err().contains("no notes"));
        assert!(one(&"C5 ".repeat(300)).unwrap_err().contains("256 steps"));
        assert!(tune("calm", &serde_json::json!({ "speed": 3 })).unwrap_err().contains("no \"speed\""));
        assert!(tune("calm", &serde_json::json!({ "tempo": 40, "step": 4, "parts": { "a": { "notes": "C5 ".repeat(20) } } })).unwrap_err().contains("comes round"));
    }
}
