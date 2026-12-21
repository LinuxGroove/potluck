//! Creations that use other creations: `[uses]` in potluck.toml names them by
//! their market code and version. They're fetched once, kept in the data
//! folder, and their blocks, items and creatures' shapes are there for the
//! creation that uses them. Their code never runs in the world.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::creations::{Creation, Manifest, Origin, Payload};

/// The most creations one can use.
pub const MOST: usize = 8;

/// One entry of `[uses]`: `elves = { code = "HM2CAECH", version = 4 }`.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
#[serde(default)]
pub struct UseRef {
    pub code: String,
    pub version: u32,
}

impl UseRef {
    fn file(&self) -> PathBuf {
        crate::settings::data_dir().join("uses").join(format!("{}-{}.json", crate::share::clean_code(&self.code), self.version))
    }

    pub fn label(&self) -> String {
        format!("{} version {}", crate::ui::pretty_code(&crate::share::clean_code(&self.code)), self.version)
    }
}

/// What's wrong with a manifest's `[uses]`, if anything.
pub fn problem(m: &Manifest) -> Option<String> {
    if m.uses.len() > MOST {
        return Some(format!("it uses {} creations, and the most is {MOST}", m.uses.len()));
    }
    for (name, u) in &m.uses {
        if name.is_empty() || name.len() > 24 || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return Some(format!("a name under [uses] is 1 to 24 small letters, numbers or _ (not \"{name}\")"));
        }
        let code = crate::share::clean_code(&u.code);
        if code.is_empty() || code.len() > 16 || u.version == 0 {
            return Some(format!("uses.{name} needs a code and a version: {{ code = \"ABCD2345\", version = 1 }}"));
        }
    }
    None
}

/// Keeps a fetched creation for those that use it.
pub fn keep(u: &UseRef, p: &Payload) -> Result<(), String> {
    let path = u.file();
    let dir = path.parent().ok_or("no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(p).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())
}

/// A used creation, if it has been fetched.
pub fn kept(u: &UseRef) -> Option<Creation> {
    let p: Payload = serde_json::from_str(&std::fs::read_to_string(u.file()).ok()?).ok()?;
    Creation::from_payload(p, Origin::Code(crate::share::clean_code(&u.code))).ok()
}

/// The entries of `[uses]` still to fetch.
pub fn missing(m: &Manifest) -> Vec<UseRef> {
    if problem(m).is_some() {
        return vec![];
    }
    m.uses.values().filter(|u| kept(u).is_none()).cloned().collect()
}

/// Every creation `c` uses, by the name it gives it. Creations that couldn't
/// start for want of one are remembered (`waiting`), to start when it comes.
pub fn resolve(c: &Creation) -> Result<BTreeMap<String, Creation>, String> {
    if let Some(e) = problem(&c.manifest) {
        return Err(e);
    }
    let mut out = BTreeMap::new();
    for (name, u) in &c.manifest.uses {
        let Some(used) = kept(u) else {
            waiting().lock().unwrap().insert(c.id.clone());
            return Err(format!("it uses {name} ({}), which hasn't been fetched from the market yet", u.label()));
        };
        out.insert(name.clone(), used);
    }
    Ok(out)
}

/// The ids of creations waiting for something they use.
pub fn waiting() -> &'static Mutex<HashSet<String>> {
    static WAITING: std::sync::OnceLock<Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    WAITING.get_or_init(Default::default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creations::Payload;

    fn creation(id: &str, toml_extra: &str, main: &str) -> Creation {
        let manifest: Manifest = toml::from_str(&format!("name = \"{id}\"\n{toml_extra}")).unwrap();
        let files = [("main.luau".to_string(), main.to_string())].into();
        Creation::from_payload(Payload { format: 1, id: id.into(), manifest, files, knobs: Default::default(), code: None, all_ages: false }, Origin::Code("TESTTEST".into())).unwrap()
    }

    #[test]
    fn a_creation_borrows_a_creature_and_blocks_from_one_it_uses() {
        let theirs = creation(
            "used-elves",
            "[blocks.used_snow]\nname = \"Borrowed test snow\"\ncolors = { w = \"#ffffff\" }\npicture = \"\"\"\nwwwwwwww\nwwwwwwww\nwwwwwwww\nwwwwwwww\nwwwwwwww\nwwwwwwww\nwwwwwwww\nwwwwwwww\n\"\"\"\n",
            "local world = require('@potluck/world')\nlocal k = world.creature { name = 'Elf', speed = 3, count = 5, behaviors = { wander = true, follow_food = 'Nothing by this name' }, body = { { 'body', size = { 0.5, 0.5, 0.5 }, at = { 0, 0.25, 0 }, color = '#ff0000' } } }\nfunction k:used() end\nworld.drops('Nothing by this name', {})\n",
        );
        let at = UseRef { code: "TESTUSES".into(), version: 2 };
        let user = creation(
            "uses-elves",
            "[uses]\nelves = { code = \"TEST-USES\", version = 2 }\n",
            "local world = require('@potluck/world')\nlocal d = world.borrow('elves', 'Elf')\nassert(d.count == 0 and d.speed == 3, 'its look and movement, none of it spawned')\nd.name = 'Pin'\nworld.creature(d)\n",
        );
        let _ = std::fs::remove_file(at.file());
        let mut scripts = crate::script::Scripts::default();
        let mut herd = crate::creatures::Herd::default();
        let err = scripts.start(&user, &mut herd).unwrap_err();
        assert!(err.contains("hasn't been fetched"), "{err}");
        assert!(waiting().lock().unwrap().remove("uses-elves"));
        keep(&at, &theirs.payload()).unwrap();
        scripts.start(&user, &mut herd).unwrap();
        assert_eq!(scripts.vms["uses-elves"].kinds[0].name, "Pin");
        assert!(crate::blocks::by_name("Borrowed test snow").is_some());
        std::fs::remove_file(at.file()).unwrap();
    }
}
