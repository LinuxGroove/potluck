//! A world's own functions and commands (docs/commands-plan.md, section 8):
//! `[functions]` and `[commands.start]` in a kept world's `world.toml` or a
//! server's `server.toml`, written as a creation's are in its potluck.toml,
//! with the files in the world's `functions/` folder. `/here start` is how
//! its commands are typed.
//!
//! They run as an op's lines would, so like ops' commands they need cheats.
//! One shared on the market brings its own along, which whoever plays it
//! didn't write: those can't send anyone off to another world.

use std::collections::BTreeMap;
use std::path::Path;

use potluck_commands::functions::{self, ByItself, FOLDER};
use potluck_commands::made::{self, Declared};
use serde::Serialize;

/// What a world has of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    pub functions: ByItself,
    pub commands: BTreeMap<String, Declared>,
    /// Files it came with that aren't in its folder (a server's world from
    /// the market): `functions/start.txt` and what's in it.
    pub files: BTreeMap<String, String>,
    /// It came from the market, so a stranger may have written it.
    pub shared: bool,
}

/// The longest a function's file can be, and the most a world shares.
pub const MOST_LETTERS: u64 = 128 * 1024;
const MOST_SHARED: usize = 40;

/// What's wrong with what a world says of its own, if anything is, in one
/// that `has` these files. `file` is where it says so.
pub fn check(functions: &ByItself, commands: &BTreeMap<String, Declared>, file: &str, has: impl Fn(&str) -> bool) -> Result<(), String> {
    if let Some((name, _)) = commands.iter().find(|(_, d)| d.run.is_empty()) {
        return Err(format!("[commands.{name}] in {file} should say which function it runs, like run = \"start\"."));
    }
    functions.check(&has).and_then(|_| made::check(commands, &has)).map_err(|e| e.replace("potluck.toml", file).replace("the creation's functions", "the world's functions").replace(", or is left out for its code to answer", ""))
}

/// The same as the settings are read, when its files may not be there yet.
pub fn check_words(functions: &ByItself, commands: &BTreeMap<String, Declared>, file: &str) -> Result<(), String> {
    check(functions, commands, file, |_| true)
}

/// A file of a world's `functions/` folder, by its whole name: nothing else
/// is ever read from one that's shared, or written for it.
pub fn is_file(name: &str) -> bool {
    name.strip_prefix(FOLDER).and_then(|n| n.strip_suffix(".txt")).is_some_and(|n| !n.contains(':') && potluck_commands::path::is_function(n))
}

/// Those in a world's folder, to share with it.
pub fn files_in(world: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for f in std::fs::read_dir(world.join(FOLDER)).into_iter().flatten().flatten() {
        let Some(name) = f.file_name().to_str().map(|n| format!("{FOLDER}{n}")).filter(|n| is_file(n)) else { continue };
        if !std::fs::symlink_metadata(f.path()).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let text = std::fs::read_to_string(f.path()).map_err(|e| format!("{name} couldn't be read: {e}"))?;
        if text.len() as u64 > MOST_LETTERS {
            return Err(format!("{name} is too long to share"));
        }
        out.insert(name, text);
    }
    if out.len() > MOST_SHARED {
        return Err(format!("It has {} functions, and a shared world can have {MOST_SHARED}", out.len()));
    }
    Ok(out)
}

/// As `world.toml` has them, at its end.
#[derive(Serialize)]
struct Tables<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    functions: Option<&'a ByItself>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commands: Option<&'a BTreeMap<String, Declared>>,
}

pub fn render(functions: &ByItself, commands: &BTreeMap<String, Declared>) -> String {
    let mut t = String::from(
        "\n# This world's own functions: files of commands in its functions folder, such as\n\
         # functions/start.txt. They and the world's own commands need cheats. Some can\n\
         # run by themselves: as the world starts, 20 times a second, and on what players do.\n\
         #\n\
         # [functions]\n# load = [\"setup\"]\n# tick = [\"loop\"]\n# [functions.on]\n# player_joined = \"hello\"\n#\n\
         # And its own commands, /here start, which run one of them. Who may: \"operator\"\n\
         # (ops and you), \"player\" (everyone) or \"developer\" (only you).\n#\n\
         # [commands.start]\n# about = \"Starts a round\"\n# args = [\"rounds: whole 1..8 = 4\"]\n# run = \"start\"\n# who = \"operator\"\n",
    );
    let all = Tables { functions: (!functions.is_empty()).then_some(functions), commands: (!commands.is_empty()).then_some(commands) };
    if let Ok(s) = toml::to_string(&all)
        && !s.trim().is_empty()
    {
        t.push('\n');
        t.push_str(&s);
    }
    t
}

/// The file a function is in, for words about one that's missing.
pub fn missing(own: &Own, world: Option<&Path>) -> Option<String> {
    let has = |f: &str| own.files.contains_key(f) || world.is_some_and(|w| w.join(f).is_file());
    let names = own.functions.load.iter().chain(&own.functions.tick).chain(own.functions.on.values()).chain(own.commands.values().map(|d| &d.run));
    names.map(|n| functions::file(n)).find(|f| !has(f))
}
