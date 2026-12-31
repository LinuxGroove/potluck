//! The Command log page, for whoever runs the world: what's been run here,
//! each command's details, and undoing one (docs/commands-plan.md, section
//! 10). It asks as `/log menu` and `/undo ID menu`, so the host decides who
//! may look, and looking is in the log too.

use serde::{Deserialize, Serialize};

use crate::cmdlog::{ago, Page, Row};
use crate::ui::{button, dialog, field, go, note, Act, Focus, Item, Screen};

/// What the page's buttons do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// The newest, or the newest the filters let through.
    Look,
    Older,
    /// All of them, or only what didn't work.
    Failed,
    /// One command, by its number.
    Show(u64),
    /// What undoing it would do, with what's changed since put back too.
    Undo(u64, bool),
    Confirm,
}

/// What `/undo ID menu` says it would do.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Would {
    pub id: u64,
    pub text: String,
    /// Some of it has changed since, and `force` would put that back too.
    pub more: bool,
}

/// The page as this player has it.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub page: Page,
    /// The one that's open, which the list may not have any more.
    pub open: Option<Row>,
    /// It was asked for from the page, and hasn't come.
    pub waiting: bool,
    pub failed: bool,
    /// It shows older ones than the newest.
    pub older: bool,
    pub would: Would,
    /// When to look again, once an undo's had time to be done.
    pub again: Option<f64>,
}

/// The fields' keys.
const BY: &str = "log_by";
const COMMAND: &str = "log_command";
/// How much of a line the list shows.
const SHORT: usize = 44;

/// The line that asks for what the page is set to show.
fn line(focus: &Focus, before: Option<u64>) -> String {
    let said = |key: &str| focus.fields.get(key).map(|v| v.replace('"', "").trim().to_string()).filter(|v| !v.is_empty());
    let mut out = "/log menu".to_string();
    for (word, key) in [("by", BY), ("command", COMMAND)] {
        if let Some(v) = said(key) {
            out += &format!(" {word}=\"{v}\"");
        }
    }
    if focus.log.failed {
        out += " failed";
    }
    before.map_or(out.clone(), |id| format!("{out} before={id}"))
}

/// Does what a button says: the command to send, if it takes one.
pub fn act(focus: &mut Focus, ask: Ask, now: f64) -> Option<String> {
    let mut before = None;
    match ask {
        Ask::Show(id) => {
            focus.log.open = focus.log.page.rows.iter().find(|r| r.id == id).cloned();
            focus.go(Screen::LogEntry(id));
            return None;
        }
        Ask::Undo(id, force) => {
            focus.log.would = Would { id, ..Default::default() };
            if focus.screen != Screen::LogUndo {
                focus.go(Screen::LogUndo);
            }
            return Some(format!("/undo {id}{} menu", if force { " force" } else { "" }));
        }
        Ask::Confirm => {
            // back to the list, which looks again when it's likely done
            while focus.up().is_some_and(|c| c.screen != Screen::CommandLog) {}
            focus.go(Screen::CommandLog);
            focus.up();
            focus.log.again = Some(now + 1.0);
            return Some(format!("/undo confirm {}", focus.log.would.id));
        }
        Ask::Failed => focus.log.failed = !focus.log.failed,
        Ask::Older => before = focus.log.page.rows.last().map(|r| r.id),
        Ask::Look => {}
    }
    if focus.screen != Screen::CommandLog {
        // another world's may be there still
        focus.log = State::default();
        focus.fields.remove(BY);
        focus.fields.remove(COMMAND);
        focus.go(Screen::CommandLog);
    }
    (focus.log.waiting, focus.log.again, focus.log.older) = (true, None, before.is_some());
    Some(line(focus, before))
}

/// What the host found. It opens the page for whoever typed `/log menu`.
pub fn found(focus: &mut Focus, page: Page) {
    let asked = std::mem::take(&mut focus.log.waiting);
    focus.log.page = page;
    if focus.screen == Screen::CommandLog {
        focus.sel = focus.sel.min(focus.log.page.rows.len());
    } else if !asked && matches!(focus.screen, Screen::Playing | Screen::Chat) {
        (focus.log.failed, focus.log.older) = (false, false);
        focus.go(Screen::CommandLog);
    }
}

/// What an undo would do, for whoever's looking at it.
pub fn would(focus: &mut Focus, w: Would) {
    if focus.screen == Screen::LogUndo && focus.log.would.id == w.id {
        focus.log.would = w;
    }
}

fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most { text.to_string() } else { format!("{}...", text.chars().take(most).collect::<String>().trim_end()) }
}

/// How it is, for the right of its row.
fn state(r: &Row) -> String {
    let how = r.how.split(['(', ',']).next().unwrap_or("").trim();
    if how.is_empty() { ago(r.ago) } else { format!("{how}, {}", ago(r.ago)) }
}

pub fn items(focus: &Focus) -> (String, Vec<Item>) {
    let log = &focus.log;
    let value = |key: &str| focus.fields.get(key).cloned().unwrap_or_default();
    match &focus.screen {
        Screen::LogEntry(id) => {
            let Some(r) = log.page.rows.iter().chain(&log.open).find(|r| r.id == *id) else { return ("Gone".into(), vec![button("Back", Act::Back)]) };
            let mut v = vec![note(r.line.clone())];
            if !r.how.is_empty() {
                v.push(note(format!("It {}.", r.how.trim_end_matches('.'))));
            }
            v.push(note(format!("{}, {}{}", r.by, ago(r.ago), if r.via.is_empty() { String::new() } else { format!(", {}", r.via) })));
            if let Some([x, y, z]) = r.at {
                v.push(note(format!("At {x}, {y}, {z}{}", if r.dusk { " in the Long Dusk" } else { "" })));
            }
            if r.count > 0 {
                v.push(note(format!("Changed: {}", r.count)));
            }
            if r.undo {
                v.push(button("Undo", Act::Log(Ask::Undo(*id, false))));
            }
            v.push(button("Back", Act::Back));
            (format!("Command {id}"), v)
        }
        Screen::LogUndo => {
            let w = &log.would;
            let asked = !w.text.is_empty();
            let asks = vec![note(if asked { w.text.clone() } else { "Looking at what's there now...".into() })];
            let mut choices = vec![];
            if asked {
                choices.push(button("Undo it", Act::Log(Ask::Confirm)));
                if w.more {
                    choices.push(button("With what's changed since", Act::Log(Ask::Undo(w.id, true))));
                }
            }
            dialog(format!("Undo command {}?", w.id), asks, button("Not now", Act::Back), choices, "")
        }
        _ => {
            let mut v: Vec<Item> = log.page.rows.iter().filter(|r| r.id > 0).map(|r| go(short(&format!("{}: {}", r.by, r.line), SHORT), Act::Log(Ask::Show(r.id)), state(r))).collect();
            if v.is_empty() {
                v.push(note(if log.waiting { "Looking..." } else { "Nothing like that." }));
            }
            if log.page.more {
                v.push(button("Older", Act::Log(Ask::Older)));
            }
            v.push(button(if log.older { "The newest" } else { "Look again" }, Act::Log(Ask::Look)));
            v.push(field("By", BY, value(BY)));
            v.push(field("Command", COMMAND, value(COMMAND)));
            v.push(button(if log.failed { "Show all of them" } else { "Only what didn't work" }, Act::Log(Ask::Failed)));
            v.push(button("Back", Act::Back));
            ("Command log".into(), v)
        }
    }
}

/// A page of it, for pictures and for how it fits.
pub fn sample() -> State {
    let row = |i: usize, (by, line, how, count): (&str, &str, &str, u64)| Row {
        id: 4127 - i as u64,
        by: by.into(),
        line: line.into(),
        how: how.into(),
        ago: (i * i * 700) as i64,
        via: "from chat".into(),
        at: Some([-120, 64, -200]),
        dusk: false,
        count,
        undo: how.is_empty() && count > 0,
    };
    let rows = [
        ("Ken", "/log menu", "", 0),
        ("Cinnamon Longbottom", "/gamemode creative Drew", "", 1),
        ("Cinnamon Longbottom", "/fill -120 64 -200 -88 96 -168 white_concrete replace air", "", 32768),
        ("Drew", "/fill ~ ~ ~ ~99 ~99 ~99 stone", "didn't work (That's more than 32,768 blocks at once)", 0),
        ("Kaden", "/give Drew Bread 5", "undone by #4130", 5),
        ("Kaden", "/summon woolly", "", 1),
        ("Ken", "/time set noon", "", 1),
        ("Ken", "/ban Cy Broke the bridge", "", 1),
        ("Drew", "/msg Kaden", "", 0),
        ("Drew", "/kill @e[type=!player,distance=..20]", "", 14),
    ];
    let page = Page { rows: rows.into_iter().enumerate().map(|(i, r)| row(i, r)).collect(), more: true };
    let text = "Undoing command 4125 puts back 32768 blocks, and sets Cinnamon Longbottom's mode to survival. 412 changed since and would stay. Cinnamon Longbottom hasn't got 12 Iron ingots of it any more.".into();
    State { page, would: Would { id: 4125, text, more: true }, ..Default::default() }
}
