//! Streamer mode (`Settings::streamer`): what this player's own screen shows
//! is safe for others to watch. Other players are "Player 12", chat isn't
//! shown, and codes and addresses are covered. It changes nothing for anyone
//! else: names and codes are only swapped as they're drawn.

use bevy::prelude::*;

use crate::net::Net;
use crate::settings::Settings;
use crate::ui::{note, Focus, Item, Kind, Screen, WorldInfo};

/// What stands in place of a code or an address.
pub const COVERED: &str = "(covered)";

/// The name another player goes by on a covered screen.
pub fn name(id: u32) -> String {
    format!("Player {id}")
}

/// The players to cover: their names, the longest first so that "Sam" never
/// cuts into "Sammy".
pub fn names(net: &Net) -> Vec<(String, u32)> {
    let mut v: Vec<(String, u32)> = net.remote_players().iter().filter(|p| !p.ai && !p.name.trim().is_empty()).map(|p| (p.name.clone(), p.id)).collect();
    v.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
    v
}

/// Keeps who's here for the menus to cover, while streamer mode is on.
pub fn keep(net: Res<Net>, settings: Res<Settings>, mut info: ResMut<WorldInfo>) {
    let now = if settings.streamer { names(&net) } else { vec![] };
    if info.names != now {
        info.names = now;
    }
}

/// Text with other players' names, codes and addresses covered.
pub fn cover(text: &str, names: &[(String, u32)]) -> String {
    let mut out = text.to_string();
    for (who, id) in names {
        out = swap(&out, who, &name(*id));
    }
    // word by word, spaces kept
    out.split_inclusive(char::is_whitespace)
        .map(|w| {
            let word = w.trim_end();
            let core = word.trim_matches(|c: char| !c.is_alphanumeric());
            if is_code(core) || is_address(core) { w.replacen(core, COVERED, 1) } else { w.to_string() }
        })
        .collect()
}

/// Swaps whole words only.
fn swap(text: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let end = at + from.len();
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        let before = rest[..at].chars().next_back().or_else(|| out.chars().next_back());
        out.push_str(&rest[..at]);
        out.push_str(if edge(before) && edge(rest[end..].chars().next()) { to } else { from });
        rest = &rest[end..];
    }
    out + rest
}

/// A code as the game writes it: K7F-Q2M, K7M2-QX4P.
fn is_code(w: &str) -> bool {
    let Some((a, b)) = w.split_once('-') else { return false };
    let part = |p: &str| matches!(p.len(), 3 | 4) && p.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    part(a) && part(b) && a.len() == b.len()
}

/// 192.168.1.20, with a port or not, or ws://somewhere.
fn is_address(w: &str) -> bool {
    if w.starts_with("ws://") || w.starts_with("wss://") {
        return true;
    }
    if w.parse::<std::net::Ipv6Addr>().is_ok_and(|_| w.len() > 4) {
        return true;
    }
    let host = w.rsplit_once(':').filter(|(_, p)| p.parse::<u16>().is_ok()).map_or(w, |(h, _)| h);
    host.parse::<std::net::Ipv4Addr>().is_ok()
}

/// A menu's items, covered. What a choice does stays as it was.
pub fn menu(items: Vec<Item>, focus: &Focus, names: &[(String, u32)]) -> Vec<Item> {
    let secret = matches!(focus.screen, Screen::Join | Screen::Friends | Screen::ShareWorld | Screen::Devices | Screen::Code | Screen::Library);
    items
        .into_iter()
        .map(|mut i| {
            match &mut i.kind {
                Kind::Big => i.label = "Covered".into(),
                // it signs a phone in as this player
                Kind::Qr => return note("The square to scan is covered in streamer mode: turn it off in Settings, Online."),
                Kind::Go(_, state) => *state = cover(state, names),
                Kind::Field { key, value } if secret && matches!(key.as_str(), "address" | "code" | "friendcode" | "link" | "recovery" | "worldcode") => *value = "\u{2022}".repeat(value.chars().count()),
                Kind::Place(_, t) => t.line = cover(&t.line, names),
                _ => {}
            }
            i.label = cover(&i.label, names);
            i
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streamer_mode_covers_names_codes_and_addresses() {
        let names = vec![("Sammy".to_string(), 7), ("Sam".to_string(), 3)];
        let c = |t: &str| cover(t, &names);
        assert_eq!(c("Sam joined, Sammy left"), "Player 3 joined, Player 7 left");
        assert_eq!(c("A Samovar of tea"), "A Samovar of tea", "only whole names");
        assert_eq!(c("Shared as K7F-Q2M  ·  2 friends"), "Shared as (covered)  ·  2 friends");
        assert_eq!(c("Friends type K7M2-QX4P."), "Friends type (covered).");
        assert_eq!(c("Hosting at 192.168.1.20:47126"), "Hosting at (covered)");
        assert_eq!(c("Joining wss://example.org..."), "Joining (covered)...");
        assert_eq!(c("Version 2026.41.0 at 12:30, half-done, SET-UP"), "Version 2026.41.0 at 12:30, half-done, SET-UP");
    }

    #[test]
    fn a_covered_menu_still_does_what_it_did() {
        use crate::ui::{button, Act};
        let focus = Focus::default();
        let v = menu(vec![button("Go to Sam", Act::GoPlayer(3)), Item { label: "K7F-Q2M".into(), kind: Kind::Big }, Item { label: "https://market/x".into(), kind: Kind::Qr }], &focus, &[("Sam".into(), 3)]);
        assert_eq!(v[0], button("Go to Player 3", Act::GoPlayer(3)));
        assert_eq!(v[1].label, "Covered");
        assert_eq!(v[2].kind, Kind::Note);
    }
}
