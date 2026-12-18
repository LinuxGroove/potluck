//! What a player's gear is worth, for the backpack's Equipment page: which
//! place a piece goes on, how much it guards and how hard a weapon hits.
//! The numbers are the base creations' (`creations/armor`, `creations/gloomlings`
//! and `creations/ranged`); keep them in step when those change.

/// Where each piece goes, as `script::WEAR_SLOTS`: head, body, legs, feet, arm.
pub fn slot_of(name: &str) -> Option<usize> {
    let n = name.to_lowercase();
    if n == "shield" {
        return Some(4);
    }
    [(&["cap", "helmet", "crown", "helm"][..], 0), (&["coat", "cloak"][..], 1), (&["leggings"][..], 2), (&["boots"][..], 3)]
        .iter()
        .find(|(ends, _)| ends.iter().any(|e| n.ends_with(e)))
        .map(|(_, s)| *s)
}

/// How many points of guard a piece gives (0 when it's not one the base game knows).
pub fn guard(name: &str) -> u32 {
    let n = name.to_lowercase();
    if n == "shield" {
        return 3;
    }
    let Some(slot) = slot_of(name) else { return 0 };
    let by_material = [
        ("wool", [1, 3, 2, 1]),
        ("leather", [2, 4, 3, 1]),
        ("copper", [2, 5, 4, 1]),
        ("iron", [2, 6, 5, 2]),
        ("moonsilver", [3, 8, 6, 3]),
    ];
    if let Some((_, g)) = by_material.iter().find(|(m, _)| n.starts_with(m)) {
        return g[slot.min(3)];
    }
    match n.as_str() {
        "moon crown" => 4,
        "dawn cloak" => 9,
        _ => 0,
    }
}

/// The color a piece is drawn in on the figure.
pub fn tint(name: &str) -> [f32; 3] {
    let n = name.to_lowercase();
    match n.split(' ').next().unwrap_or("") {
        "wool" => [0.86, 0.82, 0.74],
        "leather" => [0.6, 0.38, 0.2],
        "copper" => [0.85, 0.5, 0.28],
        "iron" => [0.68, 0.72, 0.76],
        "moonsilver" => [0.72, 0.82, 0.98],
        "moon" => [0.72, 0.82, 0.98],
        "dawn" => [0.98, 0.72, 0.4],
        _ if n == "shield" => [0.55, 0.36, 0.2],
        _ => [0.75, 0.75, 0.8],
    }
}

/// Each point of guard keeps off this much of a hurt, up to `MOST`.
pub const PER_POINT: f32 = 0.035;
pub const MOST: f32 = 0.85;
/// The guard that fills the bar.
pub const FULL: u32 = 23;

/// How much of a hurt a total guard keeps off, 0 to 1.
pub fn kept_off(total: u32) -> f32 {
    (total as f32 * PER_POINT).min(MOST)
}

/// How hard a thing in hand hits a creature, and what it is.
pub fn power(name: &str) -> (f32, &'static str) {
    match name {
        "Wooden sword" => (2.0, "Sword"),
        "Stone sword" | "Copper sword" => (3.0, "Sword"),
        "Iron sword" => (4.0, "Sword"),
        "Moonsilver sword" => (5.0, "Sword"),
        "Moonblade" => (7.0, "Sword"),
        "Spear" => (3.0, "Thrown"),
        "Bow" => (2.0, "Shot"),
        "Sling" => (1.0, "Shot"),
        _ => (1.0, "Hand"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_find_their_places() {
        assert_eq!(slot_of("Iron helmet"), Some(0));
        assert_eq!(slot_of("Wool coat"), Some(1));
        assert_eq!(slot_of("Copper leggings"), Some(2));
        assert_eq!(slot_of("Leather boots"), Some(3));
        assert_eq!(slot_of("Shield"), Some(4));
        assert_eq!(slot_of("Stone"), None);
        assert_eq!(guard("Moonsilver coat"), 8);
        assert_eq!(guard("Iron boots"), 2);
        assert!(kept_off(100) <= MOST);
    }
}
