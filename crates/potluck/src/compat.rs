//! Playing across versions (docs/cross-version-plan.md, stage 1).
//!
//! A build says which protocol it speaks (`net::PROTOCOL`), the oldest it
//! still speaks (`net::MIN_PROTOCOL`) and the named features it has
//! (`FEATURES`). Two builds meet at the older level and use the features
//! both list. A message or field that older builds can't have is only sent
//! to a peer that listed its feature.
//!
//! **A change to the protocol is a feature or a break.** Additive messages
//! and fields (with `#[serde(default)]`) are features: add a name here, send
//! them only to peers that have it, and don't bump `PROTOCOL`. A change in
//! meaning, a removed field or a changed `world::GEN` is a break: bump
//! `PROTOCOL`, and raise `MIN_PROTOCOL` only when the old level is no longer
//! spoken.

use bevy::log::{info, warn};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What a build tells the other end, in `Hello` and `Welcome`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Compat {
    /// The oldest protocol this build still speaks.
    pub min: u32,
    /// Named capabilities it has, sorted.
    pub features: Vec<String>,
}

/// Features this build has. Names are never reused or renamed.
pub const FEATURES: &[&str] = &["crouch"];

/// What this build says about itself.
pub fn ours() -> Compat {
    Compat { min: crate::net::MIN_PROTOCOL, features: FEATURES.iter().map(|f| f.to_string()).collect() }
}

/// What two ends agreed: the level they speak and the features both have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agreed {
    pub level: u32,
    features: BTreeSet<String>,
}

impl Agreed {
    /// Whether both ends have this feature.
    pub fn has(&self, feature: &str) -> bool {
        self.features.contains(feature)
    }

    /// Takes out of a message what this peer's game doesn't have, so a
    /// feature is only ever sent to one that listed it.
    pub fn trim(&self, m: &mut crate::net::Msg) {
        if let crate::net::Msg::People { list, .. } = m {
            if !self.has("crouch") {
                for p in list.iter_mut() {
                    p.sneak = None;
                }
            }
        }
    }

    /// Everything this build has, for a peer of the same build (and for
    /// the host's own player).
    pub fn all() -> Agreed {
        Agreed { level: crate::net::PROTOCOL, features: FEATURES.iter().map(|f| f.to_string()).collect() }
    }
}

/// A thread that gets the adapter for talking to a host on `host_protocol`
/// from this build's own protocol, keeps it if it checks out, and logs what
/// happened. Nothing uses a kept adapter yet (docs/cross-version-plan.md,
/// stage 4 delivers, a later stage applies); this is what makes one ready.
pub fn fetch_in_background(market: String, host_protocol: u32) {
    let from = crate::net::PROTOCOL;
    std::thread::spawn(move || {
        let keys = crate::adapter::Keyring::built_in();
        let cache = crate::adapter::Cache::new(crate::adapter::cache_dir());
        match crate::adapter::fetch(&market, from, host_protocol, &cache, &keys, crate::adapter::now()) {
            Ok(true) => info!("compat: kept the adapter from {from} to {host_protocol}"),
            Ok(false) => info!("compat: the market has no adapter from {from} to {host_protocol}"),
            Err(e) => warn!("compat: {e}"),
        }
    });
}

/// Works out what a peer that said `protocol` and `theirs` can play with.
/// A peer that sent no `Compat` is an older build that only plays its own
/// protocol exactly.
pub fn negotiate(protocol: u32, theirs: &Option<Compat>) -> Result<Agreed, String> {
    let (min, features) = match theirs {
        Some(c) => (c.min, c.features.iter().cloned().collect::<BTreeSet<_>>()),
        None if protocol == crate::net::PROTOCOL => return Ok(Agreed::all()),
        None => return Err(refusal(protocol, protocol)),
    };
    if protocol < crate::net::MIN_PROTOCOL || min > crate::net::PROTOCOL {
        return Err(refusal(protocol, min));
    }
    let ours: BTreeSet<String> = FEATURES.iter().map(|f| f.to_string()).collect();
    Ok(Agreed { level: protocol.min(crate::net::PROTOCOL), features: ours.intersection(&features).cloned().collect() })
}

/// Whether a server that says it speaks `protocol` and no older than `min`
/// (0 when it doesn't say) can be played on from this build.
pub fn fits(protocol: u32, min: u32) -> bool {
    if protocol == 0 || protocol == crate::net::PROTOCOL {
        return true;
    }
    min != 0 && protocol >= crate::net::MIN_PROTOCOL && min <= crate::net::PROTOCOL
}

/// Why a peer was turned away, in plain words: which side needs the update.
fn refusal(protocol: u32, min: u32) -> String {
    if protocol < crate::net::MIN_PROTOCOL {
        "Your game is too old for this world. Update Potluck to play here.".into()
    } else if min > crate::net::PROTOCOL {
        "This world is too old for your game. Ask its owner to update, or play somewhere else.".into()
    } else {
        "This world runs a different version of Potluck.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{MIN_PROTOCOL, PROTOCOL};

    #[test]
    fn the_same_build_gets_every_feature() {
        let a = negotiate(PROTOCOL, &Some(ours())).unwrap();
        assert_eq!(a.level, PROTOCOL);
        assert!(FEATURES.iter().all(|f| a.has(f)));
    }

    #[test]
    fn a_peer_without_compat_plays_only_the_same_protocol() {
        assert!(negotiate(PROTOCOL, &None).is_ok());
        assert!(negotiate(PROTOCOL - 1, &None).is_err());
    }

    #[test]
    fn newer_peers_that_still_speak_ours_meet_at_our_level_with_shared_features() {
        let theirs = Compat { min: MIN_PROTOCOL, features: vec!["crouch".into(), "from_the_future".into()] };
        let a = negotiate(PROTOCOL + 5, &Some(theirs)).unwrap();
        assert_eq!(a.level, PROTOCOL);
        assert!(a.has("crouch") && !a.has("from_the_future"));
    }

    #[test]
    fn older_peers_within_our_window_play_without_what_they_lack() {
        let a = negotiate(MIN_PROTOCOL, &Some(Compat { min: MIN_PROTOCOL, features: vec![] })).unwrap();
        assert_eq!(a.level, MIN_PROTOCOL);
        assert!(!a.has("crouch"));
    }

    #[test]
    fn peers_outside_the_window_are_turned_away_with_who_should_update() {
        let too_new = negotiate(PROTOCOL + 5, &Some(Compat { min: PROTOCOL + 1, features: vec![] })).unwrap_err();
        assert!(too_new.contains("too old for your game"), "{too_new}");
        if MIN_PROTOCOL > 1 {
            let too_old = negotiate(MIN_PROTOCOL - 1, &Some(Compat { min: 1, features: vec![] })).unwrap_err();
            assert!(too_old.contains("Update Potluck"), "{too_old}");
        }
    }

    #[test]
    fn a_status_page_is_read_by_range() {
        assert!(fits(PROTOCOL, 0) && fits(0, 0));
        assert!(!fits(PROTOCOL + 1, 0));
        assert!(fits(PROTOCOL + 1, MIN_PROTOCOL));
        assert!(!fits(PROTOCOL + 1, PROTOCOL + 1));
    }

    #[test]
    fn every_feature_is_named_once_and_sorted_names_are_plain() {
        let set: BTreeSet<_> = FEATURES.iter().collect();
        assert_eq!(set.len(), FEATURES.len());
        assert!(FEATURES.iter().all(|f| f.chars().all(|c| c.is_ascii_lowercase() || c == '_')));
    }

    #[test]
    fn a_feature_is_only_sent_to_a_peer_that_listed_it() {
        use crate::net::{Msg, PlayerSnap};
        let snap = PlayerSnap { id: 2, name: String::new(), pos: [0.0; 3], yaw: 0.0, held: None, worn: None, skin: None, swings: None, sneak: Some(true), pieces: None, tag: None };
        let people = || Msg::People { list: vec![snap.clone()], gone: vec![], wear: None };
        let sneak = |m: &Msg| if let Msg::People { list, .. } = m { list[0].sneak } else { panic!("not people") };
        let (mut with, mut without) = (people(), people());
        negotiate(PROTOCOL, &Some(ours())).unwrap().trim(&mut with);
        negotiate(PROTOCOL, &Some(Compat { min: MIN_PROTOCOL, features: vec![] })).unwrap().trim(&mut without);
        assert_eq!(sneak(&with), Some(true));
        assert_eq!(sneak(&without), None);
    }
}
