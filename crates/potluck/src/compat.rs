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
/// happened. `Net::join` uses it on the next try there (`translator_for`).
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

/// What servers this game has been told speak, by the address it dialled:
/// filled when a host answers a join with `Incompatible`, so the next join
/// there can go through an adapter.
static KNOWN: std::sync::Mutex<Option<std::collections::HashMap<String, u32>>> = std::sync::Mutex::new(None);

/// Notes the protocol a server at `addr` speaks.
pub fn remember(addr: &str, protocol: u32) {
    KNOWN.lock().unwrap().get_or_insert_with(Default::default).insert(addr.to_string(), protocol);
}

fn known(addr: &str) -> Option<u32> {
    KNOWN.lock().unwrap().as_ref().and_then(|m| m.get(addr).copied())
}

/// A kept, verified adapter turned on a connection: what comes in from the
/// server is made into this build's messages (`Up`), and what goes out into
/// the server's (`Down`).
pub enum Translator {
    Rules(crate::adapter::Rules),
    Luau(crate::adapter::LuauAdapter),
}

impl Translator {
    /// Builds one from a verified adapter.
    pub fn from(a: crate::adapter::Adapter) -> Result<Translator, String> {
        match a {
            crate::adapter::Adapter::Rules { rules, .. } => Ok(Translator::Rules(rules)),
            crate::adapter::Adapter::Luau { source, .. } => Ok(Translator::Luau(crate::adapter::LuauAdapter::new(&source)?)),
        }
    }

    /// Translates one frame. A message (tag 0) goes through the adapter and
    /// comes out as zero or more frames; the world's bytes (tag 1) and
    /// anything else pass as they are.
    pub fn frame(&self, way: crate::adapter::Way, bytes: Vec<u8>) -> Result<Vec<Vec<u8>>, String> {
        if bytes.first() != Some(&0) {
            return Ok(vec![bytes]);
        }
        let msg: serde_json::Value = serde_json::from_slice(&bytes[1..]).map_err(|_| "adapter: a message that isn't readable")?;
        let out = match self {
            Translator::Rules(r) => r.apply(way, msg),
            Translator::Luau(l) => l.apply(way, &msg)?,
        };
        Ok(out
            .into_iter()
            .map(|m| {
                let mut f = vec![0u8];
                f.extend(serde_json::to_vec(&m).unwrap_or_default());
                f
            })
            .collect())
    }
}

/// The adapter to join `addr` through, if the server there has said what it
/// speaks and a kept adapter from this build to it still verifies.
pub fn translator_for(addr: &str) -> Option<Translator> {
    let protocol = known(addr)?;
    translator_with(protocol, &crate::adapter::Cache::new(crate::adapter::cache_dir()), &crate::adapter::Keyring::built_in(), crate::adapter::now())
}

/// `translator_for` with its parts given, for tests.
pub fn translator_with(protocol: u32, cache: &crate::adapter::Cache, keys: &crate::adapter::Keyring, now: u64) -> Option<Translator> {
    let a = cache.load(crate::net::PROTOCOL, protocol, keys, &cache.deny(), now).ok()?;
    match Translator::from(a) {
        Ok(t) => Some(t),
        Err(e) => {
            warn!("compat: {e}");
            None
        }
    }
}

/// Puts a translator between a connection and the game. What the server
/// sends (`raw`) is translated and given to `to_game`; what the game sends
/// into the returned sender is translated and given to `real_out`. A frame
/// the adapter can't translate ends the connection, as a dropped line would.
pub fn proxy(t: Translator, raw: std::sync::mpsc::Receiver<crate::transport::Wire>, to_game: std::sync::mpsc::Sender<crate::transport::Wire>, real_out: std::sync::mpsc::Sender<Vec<u8>>) -> std::sync::mpsc::Sender<Vec<u8>> {
    use crate::adapter::Way;
    use crate::transport::Wire;
    let t = std::sync::Arc::new(t);
    let (game_out, from_game) = std::sync::mpsc::channel::<Vec<u8>>();
    let (tin, tout) = (t.clone(), t);
    let gone = to_game.clone();
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let seen_in = seen.clone();
    std::thread::spawn(move || {
        for w in raw {
            match w {
                Wire::Data(id, bytes) => match { seen_in.store(id, std::sync::atomic::Ordering::Relaxed); tin.frame(Way::Up, bytes) } {
                    Ok(frames) => {
                        for f in frames {
                            if to_game.send(Wire::Data(id, f)).is_err() {
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        warn!("compat: {e}");
                        let _ = to_game.send(Wire::Gone(id));
                        return;
                    }
                },
                other => {
                    if to_game.send(other).is_err() {
                        return;
                    }
                }
            }
        }
    });
    std::thread::spawn(move || {
        for bytes in from_game {
            match tout.frame(Way::Down, bytes) {
                Ok(frames) => {
                    for f in frames {
                        if real_out.send(f).is_err() {
                            return;
                        }
                    }
                }
                Err(e) => {
                    warn!("compat: {e}");
                    let _ = gone.send(Wire::Gone(seen.load(std::sync::atomic::Ordering::Relaxed)));
                    return;
                }
            }
        }
    });
    game_out
}

/// What to tell a player whose game can't verify the newest adapters: its
/// built-in keys predate a rotation, so only a game update lets it play there.
pub fn update_note() -> Option<&'static str> {
    crate::adapter::Cache::new(crate::adapter::cache_dir()).needs_update().then_some("Your game needs an update to play online. Update Potluck, then try again.")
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

    #[test]
    fn a_rules_adapter_rewrites_a_join_and_what_comes_back() {
        use crate::adapter::{Rule, Rules, Way};
        let rules = Rules {
            up: vec![Rule::Rename { kind: "Hi".into(), field: "old".into(), to: "new".into() }],
            down: vec![Rule::Set { kind: "Hello".into(), field: "protocol".into(), value: serde_json::json!(80) }],
        };
        let t = Translator::Rules(rules);
        let mut hello = vec![0u8];
        hello.extend(br#"{"Hello":{"protocol":85,"name":"a"}}"#);
        let out = t.frame(Way::Down, hello).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out[0][1..]).unwrap();
        assert_eq!(v["Hello"]["protocol"], 80);
        let mut hi = vec![0u8];
        hi.extend(br#"{"Hi":{"old":1}}"#);
        let out = t.frame(Way::Up, hi).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out[0][1..]).unwrap();
        assert_eq!(v["Hi"]["new"], 1);
        // the world's bytes pass as they are
        assert_eq!(t.frame(Way::Up, vec![1, 2, 3]).unwrap(), vec![vec![1, 2, 3]]);
    }

    #[test]
    fn a_proxy_translates_both_ways_and_ends_on_a_bad_frame() {
        use crate::adapter::{Rule, Rules};
        use crate::transport::Wire;
        use std::sync::mpsc::channel;
        let rules = Rules { up: vec![Rule::Drop { kind: "Junk".into() }], down: vec![Rule::Set { kind: "Hello".into(), field: "protocol".into(), value: serde_json::json!(80) }] };
        let (raw_tx, raw_rx) = channel();
        let (game_tx, game_rx) = channel();
        let (real_tx, real_rx) = channel();
        let out = proxy(Translator::Rules(rules), raw_rx, game_tx, real_tx);
        let mut hello = vec![0u8];
        hello.extend(br#"{"Hello":{"protocol":85}}"#);
        out.send(hello).unwrap();
        let sent = real_rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert!(String::from_utf8_lossy(&sent).contains("80"));
        let mut junk = vec![0u8];
        junk.extend(br#"{"Junk":{}}"#);
        raw_tx.send(Wire::Data(7, junk)).unwrap();
        let mut keep = vec![0u8];
        keep.extend(br#"{"Keep":{}}"#);
        raw_tx.send(Wire::Data(7, keep.clone())).unwrap();
        match game_rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap() {
            Wire::Data(7, b) => assert_eq!(b, keep),
            _ => panic!("expected the kept message"),
        }
        raw_tx.send(Wire::Data(7, vec![0, b'x'])).unwrap();
        assert!(matches!(game_rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), Wire::Gone(7)));
    }

    #[test]
    fn nothing_is_used_for_a_server_no_adapter_is_kept_for() {
        let dir = std::env::temp_dir().join(format!("potluck-compat-none-{}", std::process::id()));
        let cache = crate::adapter::Cache::new(dir);
        assert!(translator_with(60, &cache, &crate::adapter::Keyring::parse(""), 0).is_none());
    }
}
