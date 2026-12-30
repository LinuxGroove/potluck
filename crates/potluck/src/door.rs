//! Who a world keeps out and lets in, as its ops said while it ran: `/ban`,
//! `/pardon` and `/allow`. A server's `ban` and `allow` in server.toml stand
//! beside these and are never written to. Kept in the world's folder, so a
//! ban lasts, and holds in that world alone.
//!
//! A ban goes by market handle. Someone who came without signing in has
//! none, so theirs is on the name, which anyone can change: whoever bans
//! them is told so.

use std::fs;
use std::io;
use std::path::PathBuf;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

const FILE: &str = "door.json";
/// The most of each it keeps.
const MOST: usize = 5000;

/// Someone who may not come in.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Banned {
    /// Their market handle, lowercase; none, and it's whoever has this name
    /// and isn't signed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// The name they went by.
    #[serde(default)]
    pub name: String,
    /// Who banned them, why and when (Unix seconds).
    #[serde(default)]
    pub by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default)]
    pub at: i64,
}

impl Banned {
    /// How a list shows them.
    fn shown(&self) -> String {
        match &self.handle {
            Some(h) if self.name.is_empty() => format!("@{h}"),
            Some(h) => format!("{} (@{h})", self.name),
            None => format!("{} (not signed in)", self.name),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Lists {
    ban: Vec<Banned>,
    /// Handles let in where only a list is.
    allow: Vec<String>,
}

/// The world's own lists.
#[derive(Default, Debug)]
pub struct Door {
    /// The world's folder; none in a world that isn't kept, whose lists last
    /// as long as it's played.
    dir: Option<PathBuf>,
    /// A server's: it stays in its folder.
    fixed: bool,
    lists: Lists,
    /// The file is there and couldn't be read, so it isn't written over.
    broken: Option<String>,
}

/// A market handle as the lists keep it: `@Ada` is `ada`.
pub fn handle(typed: &str) -> Option<String> {
    let h = typed.trim().trim_start_matches('@').to_lowercase();
    (!h.is_empty() && h.chars().count() <= 40 && !h.contains(char::is_whitespace)).then_some(h)
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Door {
    fn of(dir: Option<PathBuf>) -> Door {
        let mut door = Door { dir, ..Default::default() };
        let Some(path) = door.path() else { return door };
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(lists) => door.lists = lists,
                Err(e) => door.broken = Some(e.to_string()),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => door.broken = Some(e.to_string()),
        }
        if let Some(e) = &door.broken {
            error!("{} can't be read ({e}): nobody new comes in until it's mended or taken away.", path.display());
        }
        door
    }

    /// A server's, in its data folder.
    pub fn server(dir: PathBuf) -> Door {
        Door { fixed: true, ..Door::of(Some(dir)) }
    }

    /// Goes with the world: the one in this folder, or one that isn't kept.
    pub fn at(&mut self, dir: Option<PathBuf>) {
        if !self.fixed && self.dir != dir {
            *self = Door::of(dir);
        }
    }

    fn path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE))
    }

    /// Changes the lists, once they're safely on disk.
    fn put(&mut self, lists: Lists) -> Result<(), String> {
        if let Some(e) = &self.broken {
            return Err(format!("This world's {FILE} can't be read ({e}). Mend it or take it away first."));
        }
        if let (Some(path), Some(dir)) = (self.path(), &self.dir) {
            let tmp = dir.join("door.tmp");
            let kept = serde_json::to_string_pretty(&lists).map_err(io::Error::from).and_then(|text| fs::write(&tmp, text)).and_then(|_| fs::rename(&tmp, path));
            kept.map_err(|e| format!("That couldn't be kept ({e}), so nothing changed."))?;
        }
        self.lists = lists;
        Ok(())
    }

    /// Why someone the world would let in can't come in, if they can't.
    pub fn refuses(&self, handle: Option<&str>, name: &str) -> Option<String> {
        if self.broken.is_some() {
            // letting everyone in would let in whoever it was meant to stop
            return Some("This world can't tell who may come in just now. Tell whoever runs it.".into());
        }
        let b = self.lists.ban.iter().find(|b| match (&b.handle, handle) {
            (Some(b), Some(h)) => same(b, h),
            (None, None) => same(&b.name, name),
            _ => false,
        })?;
        Some(if b.why.is_empty() { "You're banned from this world.".into() } else { format!("You're banned from this world: {}", b.why) })
    }

    /// The handles let in where only a list is.
    pub fn allowed(&self) -> &[String] {
        &self.lists.allow
    }

    pub fn ban(&mut self, mut who: Banned) -> Result<(), String> {
        // a pass has the handle as its owner writes it; the lists keep it lowercase
        who.handle = who.handle.map(|h| handle(&h).unwrap_or(h));
        let mut lists = self.lists.clone();
        // the newest word on somebody is the one that counts
        lists.ban.retain(|b| b.handle != who.handle || who.handle.is_none() && !same(&b.name, &who.name));
        if lists.ban.len() >= MOST {
            return Err(format!("This world has banned all it can ({MOST}). /pardon somebody first."));
        }
        lists.allow.retain(|h| Some(h) != who.handle.as_ref());
        lists.ban.push(who);
        self.put(lists)
    }

    /// Lets somebody back in, by handle or the name they went by. Says who.
    pub fn pardon(&mut self, typed: &str) -> Result<String, String> {
        let by_handle = |b: &Banned| b.handle.is_some() && b.handle == handle(typed);
        let by_name = |b: &Banned| !typed.trim().starts_with('@') && same(&b.name, typed);
        let found: Vec<&Banned> = match self.lists.ban.iter().find(|b| by_handle(b)) {
            Some(b) => vec![b],
            None => self.lists.ban.iter().filter(|b| by_name(b)).collect(),
        };
        let one = match found.as_slice() {
            [] => return Err(format!("{} isn't banned by a command here. /pardon alone lists who is.", typed.trim().chars().take(40).collect::<String>())),
            [one] => (*one).clone(),
            some => return Err(format!("{} of them went by that name: {}. Use the handle.", some.len(), some.iter().map(|b| b.shown()).collect::<Vec<_>>().join(", "))),
        };
        let mut lists = self.lists.clone();
        lists.ban.retain(|b| *b != one);
        self.put(lists)?;
        Ok(one.shown())
    }

    /// Puts a handle on the list of who may come in, or takes it off.
    pub fn allow(&mut self, h: &str, on: bool) -> Result<(), String> {
        let has = self.lists.allow.iter().any(|a| a == h);
        if on == has {
            return Err(if on { format!("@{h} is on the list already.") } else { format!("@{h} wasn't put on the list by a command here.") });
        }
        if on && self.refuses(Some(h), "").is_some() {
            return Err(format!("@{h} is banned here: /pardon {h} first."));
        }
        let mut lists = self.lists.clone();
        lists.allow.retain(|a| a != h);
        if on {
            if lists.allow.len() >= MOST {
                return Err(format!("This world's list is full ({MOST})."));
            }
            lists.allow.push(h.to_string());
        }
        self.put(lists)
    }

    /// Who's banned, newest first, for a line on the screen.
    pub fn banned(&self) -> String {
        listed(self.lists.ban.iter().rev().map(Banned::shown).collect(), "Banned here", "Nobody's been banned here by a command.")
    }

    pub fn list(&self) -> String {
        listed(self.lists.allow.iter().rev().map(|h| format!("@{h}")).collect(), "Let in by a command", "Nobody's been put on the list by a command.")
    }
}

/// The first few of them, and how many more.
fn listed(all: Vec<String>, what: &str, none: &str) -> String {
    const SHOW: usize = 12;
    if all.is_empty() {
        return none.into();
    }
    let more = if all.len() > SHOW { format!(" and {} more", all.len() - SHOW) } else { String::new() };
    format!("{what}: {}{more}.", all[..all.len().min(SHOW)].join(", "))
}

/// Keeps the lists with the world being played.
pub fn follow(mut net: ResMut<crate::net::Net>, current: Res<crate::worlds::Current>) {
    if !net.door.fixed {
        let dir = current.id.as_deref().and_then(crate::worlds::folder);
        if net.door.dir != dir {
            net.door.at(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(handle: Option<&str>, name: &str) -> Banned {
        Banned { handle: handle.map(str::to_string), name: name.into(), by: "Ken".into(), ..Default::default() }
    }

    #[test]
    fn bans_last_and_go_by_handle_where_there_is_one() {
        let dir = std::env::temp_dir().join(format!("potluck-door-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut d = Door::server(dir.clone());
        d.ban(Banned { why: "Broke the bridge.".into(), ..who(Some("ada"), "Ada") }).unwrap();
        d.ban(who(None, "Cy")).unwrap();
        // a new name doesn't help somebody signed in, and their old one is anyone's
        assert_eq!(d.refuses(Some("Ada"), "Somebody else").unwrap(), "You're banned from this world: Broke the bridge.");
        assert_eq!((d.refuses(Some("ada2"), "Ada"), d.refuses(None, "Ada")), (None, None));
        // one who never signed in is their name alone
        assert!(d.refuses(None, "cy ").is_some() && d.refuses(Some("cy"), "Cy").is_none());
        // it's all there the next time the world opens
        let mut d = Door::server(dir.clone());
        assert!(d.refuses(Some("ada"), "Ada").is_some());
        assert_eq!(d.banned(), "Banned here: Cy (not signed in), Ada (@ada).");
        assert!(d.allow("ada", true).unwrap_err().contains("/pardon ada"));
        assert_eq!(d.pardon("@Ada").unwrap(), "Ada (@ada)");
        assert!(d.refuses(Some("ada"), "Ada").is_none() && d.pardon("ada").unwrap_err().contains("isn't banned"));
        d.allow("ada", true).unwrap();
        assert_eq!(Door::server(dir.clone()).allowed(), ["ada"]);
        // a ban takes them off the list
        d.ban(who(Some("ada"), "Ada")).unwrap();
        assert!(d.allowed().is_empty());
        // however the market spells it, one handle is banned once and comes back
        d.ban(who(Some("Ada"), "Ada")).unwrap();
        d.ban(who(Some("ADA"), "Ada")).unwrap();
        assert_eq!(d.banned(), "Banned here: Ada (@ada), Cy (not signed in).");
        d.pardon("Ada").unwrap();
        d.allow("ada", true).unwrap();
        d.ban(who(Some("Ada"), "Ada")).unwrap();
        assert!(d.allowed().is_empty());
        // two who shared a name are told apart
        d.ban(who(Some("ada_b"), "Ada")).unwrap();
        assert!(d.pardon("Ada").unwrap().contains("@ada)"), "a handle comes before a name");
        d.ban(who(Some("ada_c"), "Ada")).unwrap();
        assert!(d.pardon("Ada").unwrap_err().contains("Use the handle"));
        // a file nobody can read lets nobody in, and isn't written over
        fs::write(dir.join(FILE), "{").unwrap();
        let mut d = Door::server(dir.clone());
        assert!(d.refuses(Some("ken"), "Ken").is_some() && d.ban(who(None, "Cy")).is_err());
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "{");
        fs::remove_dir_all(&dir).unwrap();
        // where it can't be kept, nothing changes
        let mut d = Door::server(dir);
        assert!(d.ban(who(None, "Cy")).unwrap_err().contains("nothing changed") && d.refuses(None, "Cy").is_none());
    }
}
