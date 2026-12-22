//! What an editor with the Luau language server needs to complete the API in
//! the player's creations folder: a `.luaurc` that says where `@potluck/...`
//! is, and one small module there for each API module and version, typed from
//! the API's types. They sit beside the creations, never inside one, and
//! start with a dot, so they're never read as a creation or shared.

use std::path::Path;

use crate::check::MODULE_TYPES;
use crate::creations::TYPES;
use crate::script::MODULES;

/// The folder the modules are written in.
const DIR: &str = ".potluck";

/// The `.luaurc` the game writes. Nonstrict, since the server's strict mode
/// marks much that the game runs happily (the game's own checker speaks only
/// when it's sure).
const LUAURC: &str = "{\n  \"languageMode\": \"nonstrict\",\n  \"aliases\": {\n    \"potluck\": \"./.potluck\"\n  }\n}\n";

/// VS Code's Luau extension takes a folder for Roblox unless told.
const VSCODE: &str = "{\n  \"luau-lsp.platform.type\": \"standard\"\n}\n";

/// Every file to write, by its path under the creations folder.
pub fn files() -> Vec<(String, String)> {
    let mut out = vec![(format!("{DIR}/types.luau"), TYPES.to_string())];
    for &(name, major, minor) in MODULES {
        let Some(&(_, ty)) = MODULE_TYPES.iter().find(|(n, _)| *n == name) else { continue };
        let text = format!("--!strict\n-- Written by Potluck for editors; don't edit.\nlocal types = require(\"./types\")\nreturn (nil :: any) :: types.{ty}\n");
        out.push((format!("{DIR}/{name}.luau"), text.clone()));
        for m in 0..=minor {
            out.push((format!("{DIR}/{name}@{major}.{m}.luau"), text.clone()));
        }
    }
    for p in crate::guide::pages() {
        out.push((format!("{}/{}.md", crate::guide::DIR, p.id), p.text));
    }
    out
}

/// Writes them into the creations folder, those that changed. A failure is
/// only an editor without completions, so it says nothing.
pub fn write(creations: &Path) {
    let _ = std::fs::create_dir_all(creations.join(crate::guide::DIR));
    for (path, text) in files() {
        let p = creations.join(path);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(text.as_str()) {
            let _ = std::fs::write(&p, text);
        }
    }
    // these two are the player's to change once written
    let _ = std::fs::create_dir_all(creations.join(".vscode"));
    for (name, text) in [(".luaurc", LUAURC), (".vscode/settings.json", VSCODE)] {
        let p = creations.join(name);
        if !p.exists() {
            let _ = std::fs::write(p, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_module_has_a_file_for_the_editor() {
        let files = files();
        for &(name, major, minor) in MODULES {
            for want in [format!("{DIR}/{name}.luau"), format!("{DIR}/{name}@{major}.{minor}.luau")] {
                assert!(files.iter().any(|(p, _)| *p == want), "{want}");
            }
        }
    }
}
