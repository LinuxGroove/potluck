//! The guide to making creations, in pages. `creations/AGENTS.md` is the one
//! place it's written; comments in it (`<!-- page: hud | what it's about -->`)
//! say where each page begins. A maker's folder gets the short start and the
//! list of pages, and a helper reads only the pages it needs.

use crate::creations::AGENTS_MD;

/// A page: its name, what it's about in a line, and its text.
pub struct Page {
    pub id: String,
    pub about: String,
    pub text: String,
}

/// Where the pages are, from a creation's own folder: they're written once,
/// beside the creations, with what editors read (`editor.rs`).
pub const DIR: &str = ".potluck/guide";

/// The guide cut into pages, in order, the first being the start. A page
/// named twice is one page.
pub fn pages() -> Vec<Page> {
    let mut out = vec![Page { id: "start".into(), about: String::new(), text: String::new() }];
    let mut on = 0;
    for line in AGENTS_MD.lines() {
        if let Some(mark) = line.strip_prefix("<!-- page: ").and_then(|l| l.strip_suffix(" -->")) {
            let (id, about) = mark.split_once(" | ").unwrap_or((mark, ""));
            on = out.iter().position(|p| p.id == id).unwrap_or_else(|| {
                out.push(Page { id: id.into(), about: about.into(), text: String::new() });
                out.len() - 1
            });
            continue;
        }
        out[on].text.push_str(line);
        out[on].text.push('\n');
    }
    out
}

/// The guide whole, as it's written, without the marks.
pub fn whole() -> String {
    AGENTS_MD.lines().filter(|l| !l.starts_with("<!-- page: ")).map(|l| format!("{l}\n")).collect()
}

/// The start: what a creation is, its rules, and the list of the pages.
/// `path` is where the pages are, for a file in a creation's folder; a
/// helper asking the game for them needs none.
pub fn start(path: Option<&str>) -> String {
    let all = pages();
    let mut list = String::from("## The guide's pages\n\nRead the ones you need: ");
    list.push_str(match path {
        Some(_) => "they're files beside your creations, written by the game.\n\n",
        None => "ask for one with `page`. `example` gives you a whole small game to read, one of: ",
    });
    if path.is_none() {
        list.push_str(&crate::shapes::SHAPES.iter().map(|s| format!("`{}` ({})", s.id, s.name.to_lowercase())).collect::<Vec<_>>().join(", "));
        list.push_str(".\n\n");
    }
    for p in &all[1..] {
        match path {
            Some(d) => list.push_str(&format!("- [{}]({d}/{}.md): {}.\n", p.id, p.id, p.about)),
            None => list.push_str(&format!("- `{}`: {}.\n", p.id, p.about)),
        }
    }
    // before the rules, where a reader has just heard about the API
    let start = &all[0].text;
    match start.find("## Rules of the sandbox") {
        Some(i) => format!("{}{list}\n{}", &start[..i], &start[i..]),
        None => format!("{start}\n{list}"),
    }
}

/// The start as a creation's own AGENTS.md.
pub fn for_folder() -> String {
    start(Some(&format!("../{DIR}")))
}

/// One page, for a helper.
pub fn page(id: &str) -> Result<String, String> {
    if id == "all" {
        return Ok(whole());
    }
    if id == "start" {
        return Ok(start(None));
    }
    let all = pages();
    all.iter().find(|p| p.id == id).map(|p| p.text.clone()).ok_or_else(|| format!("the guide has no page called \"{id}\". Its pages: {}, or all", all.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every module of the API is on a page, no page is long, and nothing is
    /// lost between them.
    #[test]
    fn the_guide_is_a_short_start_and_a_page_for_each_subject() {
        let all = pages();
        assert!(all.len() >= 15);
        assert!(all[1..].iter().all(|p| !p.about.is_empty()), "each says what it's about");
        for (m, ..) in crate::script::MODULES {
            let head = format!("`@potluck/{m}`");
            assert!(all.iter().any(|p| p.text.lines().any(|l| l.starts_with('#') && l.contains(&head))), "{m} has a page");
        }
        assert_eq!(all.iter().map(|p| p.text.lines().count()).sum::<usize>(), whole().lines().count());
        let start = for_folder();
        assert!(start.len() < 24 * 1024, "the start is short: {}", start.len());
        assert!(start.contains("../.potluck/guide/hud.md") && start.contains("Rules of the sandbox"));
        for p in &all {
            assert!(p.text.len() < 28 * 1024, "{} is {} long: cut it in two", p.id, p.text.len());
        }
        assert!(page("hud").unwrap().contains("hud.bind") && page("nope").unwrap_err().contains("stage"));
    }
}
