//! What a player can be told to do. A goal is data: `--goals=` takes a JSON
//! list of them, and `--control=FILE` is read for lines of JSON as they're
//! added, each one an instruction for some of the players.
//!
//! ```text
//! {"goal":"go_to","at":[192,77,-560]}
//! {"to":"Ada","goal":"hunt","player":"Bo"}
//! {"to":"red","mode":"queue","goal":"break_bed","team":"Blue"}
//! ```
//!
//! `to` names a player, a group they were started in (`--groups=`), or `all`
//! (the default); a trailing `*` matches a name's start. `mode` says what
//! happens to what the player was doing: `now` (the default) drops it,
//! `queue` waits for it to finish.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One thing to do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "goal", rename_all = "snake_case", deny_unknown_fields)]
pub enum Goal {
    /// Play the game as its own plan has it, from where things stand.
    Auto,
    /// Stand still.
    Wait { seconds: f32 },
    /// Walk to a point, bridging gaps with blocks from the hotbar.
    GoTo { at: [f32; 3], #[serde(default)] within: Option<f32> },
    /// Bridge across the void to a point.
    BridgeTo { at: [f32; 3], #[serde(default)] within: Option<f32> },
    /// Follow a player (or the nearest) and hit them. `player` is a name.
    Hunt { #[serde(default)] player: Option<String> },
    /// Dig through a team's bed (Bed Wars): the nearest other bed, or the
    /// team's by its color.
    BreakBed { #[serde(default)] team: Option<String> },
    /// Stand on the forge until the pockets hold this many (Bed Wars).
    Collect { item: String, count: u32 },
    /// Buy things at the shopkeeper (Bed Wars): words from the offers' names,
    /// one buy for each ("wool", "sword", "armor"...).
    Buy { items: Vec<String> },
    /// Open the loot crates in reach and wear what comes out (Sky Wars).
    Loot,
    /// Stand in the glowing zone (Zone Rush), and keep it.
    HoldZone,
    /// Rope animals and throw them into the team's own pen (Wrangle Wars);
    /// `count` is how many, then it's over (none: for good).
    Wrangle { #[serde(default)] count: Option<u32> },
    /// Build: `house`, `wall` or `tower` where standing (Build Battle), or
    /// a `course` in the lane (Trapsmith).
    Build { #[serde(default)] plan: Option<String> },
    /// Run to the goal plate of the course here (Trapsmith).
    Race,
    /// Walk after a player, keeping near.
    Follow { player: String },
    /// Look round slowly.
    Idle,
}

/// What an instruction does to the goals the player already has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Drop them and start this.
    #[default]
    Now,
    /// Do this when they're done.
    Queue,
}

/// A goal and who it's for.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub to: Vec<String>,
    pub mode: Mode,
    pub goal: Goal,
}

impl Command {
    /// One line of JSON.
    pub fn parse(line: &str) -> Result<Command, String> {
        let mut v: Value = serde_json::from_str(line.trim()).map_err(|e| format!("not JSON: {e}"))?;
        let obj = v.as_object_mut().ok_or("an instruction is a JSON object")?;
        let to = match obj.remove("to") {
            None | Some(Value::Null) => vec![],
            Some(Value::String(s)) => vec![s],
            Some(Value::Array(a)) => a.into_iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
            Some(_) => return Err("`to` is a name, a group or a list of them".into()),
        };
        let mode = match obj.remove("mode").as_ref().and_then(Value::as_str) {
            None | Some("now") => Mode::Now,
            Some("queue") => Mode::Queue,
            Some(m) => return Err(format!("`mode` is now or queue, not {m}")),
        };
        let said: Vec<String> = v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
        let goal: Goal = serde_json::from_value(v).map_err(|e| e.to_string())?;
        // words the goal doesn't have are a mistake, not something to ignore
        let known = serde_json::to_value(&goal).ok();
        if let Some(k) = known.as_ref().and_then(Value::as_object) {
            if let Some(extra) = said.iter().find(|w| !k.contains_key(*w)) {
                return Err(format!("a {} goal has no `{extra}`", said.iter().find(|_| false).map(String::as_str).unwrap_or("this")));
            }
        }
        Ok(Command { to, mode, goal })
    }

    /// Whether it's meant for this player: by name, group or everyone.
    pub fn for_me(&self, name: &str, groups: &[String]) -> bool {
        self.to.is_empty() || self.to.iter().any(|t| t == "all" || same(t, name) || groups.iter().any(|g| same(t, g)))
    }
}

fn same(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(start) => name.to_lowercase().starts_with(&start.to_lowercase()),
        None => pattern.eq_ignore_ascii_case(name),
    }
}

/// A `--goals=` list: a JSON array of goals.
pub fn parse_list(text: &str) -> Result<Vec<Goal>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("--goals isn't JSON: {e}"))?;
    let list = match v {
        Value::Array(a) => a,
        one @ Value::Object(_) => vec![one],
        _ => return Err("--goals is a list of goals".into()),
    };
    list.into_iter().map(|g| serde_json::from_value(g).map_err(|e| e.to_string())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_parse() {
        let c = Command::parse(r#"{"to":"Ada","goal":"go_to","at":[1,2,3]}"#).unwrap();
        assert_eq!(c.goal, Goal::GoTo { at: [1.0, 2.0, 3.0], within: None });
        assert_eq!(c.mode, Mode::Now);
        let c = Command::parse(r#"{"mode":"queue","goal":"buy","items":["wool","sword"]}"#).unwrap();
        assert_eq!(c.goal, Goal::Buy { items: vec!["wool".into(), "sword".into()] });
        assert_eq!(c.mode, Mode::Queue);
        assert!(c.to.is_empty());
    }

    #[test]
    fn mistakes_are_said_plainly() {
        assert!(Command::parse("go home").unwrap_err().contains("JSON"));
        assert!(Command::parse(r#"{"goal":"dance"}"#).is_err());
        assert!(Command::parse(r#"{"goal":"go_to"}"#).is_err());
        assert!(Command::parse(r#"{"goal":"idle","mode":"later"}"#).unwrap_err().contains("queue"));
        assert!(Command::parse(r#"{"goal":"idle","speed":3}"#).is_err(), "unknown words aren't ignored");
    }

    #[test]
    fn who_it_is_for() {
        let groups = vec!["red".to_string()];
        let c = Command::parse(r#"{"to":["Ada","scouts"],"goal":"idle"}"#).unwrap();
        assert!(c.for_me("ada", &[]));
        assert!(c.for_me("Bo", &["Scouts".into()]));
        assert!(!c.for_me("Bo", &groups));
        let all = Command::parse(r#"{"goal":"idle"}"#).unwrap();
        assert!(all.for_me("anyone", &[]));
        let star = Command::parse(r#"{"to":"bot*","goal":"idle"}"#).unwrap();
        assert!(star.for_me("Bot7", &[]) && !star.for_me("Ada", &[]));
    }

    #[test]
    fn a_list_of_goals() {
        let l = parse_list(r#"[{"goal":"loot"},{"goal":"hunt","player":"Bo"}]"#).unwrap();
        assert_eq!(l.len(), 2);
        assert!(parse_list("3").is_err());
    }
}
