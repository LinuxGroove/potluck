//! AI players, the parts both ends share: how a seat proves it holds the
//! server's key without sending it, the key itself, and the name an AI
//! player is shown by. `potluck-players` (the headless client) and the host
//! (`net.rs`) both use this; the plan is docs/ai-players-plan.md.
//!
//! The key never crosses the wire. The client's `Hello.ai` carries a random
//! nonce, the host answers with a nonce of its own (`Msg::AiChallenge`) and
//! the client replies with an HMAC-SHA-256 over both nonces and the protocol (`Msg::AiProof`). A listener sees nothing that
//! works a second time.

use std::path::Path;

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// What the host puts after an AI player's name, wherever a name shows.
pub const SUFFIX: &str = " (Agent)";
/// Names are cut to this many characters; an AI's persona name leaves room
/// for the suffix.
pub const NAME_MAX: usize = 20;
pub const PERSONA_MAX: usize = NAME_MAX - SUFFIX.len();
/// A challenge is good for this many seconds, once.
pub const CHALLENGE_SECONDS: f64 = 10.0;
/// So many bad proofs in a minute and the host stops listening for ten.
pub const FAILS_PER_MINUTE: usize = 8;
pub const PAUSE_SECONDS: f64 = 600.0;

/// The `ai` block of a `Hello`: an AI player says who it is.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct AiHello {
    /// The persona's name, without the suffix.
    pub persona: String,
    /// The client's nonce, in hex.
    pub nonce: String,
    /// The version of `potluck-players`, for the log.
    #[serde(default)]
    pub version: String,
}

/// Random bytes from the system.
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    if getrandom::fill(&mut v).is_err() {
        // never fall back to something guessable: a key made from the clock isn't one
        panic!("the system has no random numbers");
    }
    v
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn random_hex(n: usize) -> String {
    hex(&random_bytes(n))
}

/// A new key: `plk_` and 256 random bits.
pub fn new_key() -> String {
    format!("plk_{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes(32)))
}

/// Whether text has the shape of a key (not whether it's the right one).
pub fn looks_like_key(s: &str) -> bool {
    s.len() == 47 && s.starts_with("plk_") && s[4..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// HMAC-SHA-256.
pub fn hmac(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(msg);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner);
    outer.finalize().into()
}

/// What a client proves it holds the key with: bound to both nonces and the
/// protocol. The host's nonce is fresh each time and used once, so a proof
/// heard on the wire is no use to anyone.
pub fn proof(key: &str, host_nonce: &str, client_nonce: &str, protocol: u32) -> String {
    let msg = format!("potluck-ai|{host_nonce}|{client_nonce}|{protocol}");
    hex(&hmac(key.as_bytes(), msg.as_bytes()))
}

/// Equal, in time that doesn't depend on where they differ.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

/// A persona's name as the host shows it, or why it won't do: letters,
/// numbers, spaces and a little punctuation, short enough for the suffix,
/// and not already ending like a label.
pub fn persona_name(raw: &str) -> Result<String, String> {
    let name: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("An AI player needs a name.".into());
    }
    if name.chars().count() > PERSONA_MAX {
        return Err(format!("An AI player's name is {PERSONA_MAX} characters at most."));
    }
    if !name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '_' | '.')) {
        return Err("An AI player's name has letters, numbers and spaces only.".into());
    }
    if name.to_lowercase().contains("(ai)") || name.to_lowercase().contains("(agent)") || name.to_lowercase().ends_with(" ai") {
        return Err("An AI player's name is its own; the server adds the label.".into());
    }
    Ok(name)
}

/// How an AI player is shown.
pub fn shown(persona: &str) -> String {
    format!("{persona}{SUFFIX}")
}

/// Whether a name (anyone's) already carries the label: nobody else may.
pub fn is_labeled(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n.ends_with("(agent)") || n.ends_with("(ai)")
}

/// The server's key: read from `ai.key` in its data folder, or made there.
/// The file is the owner's only.
pub fn load_or_make_key(dir: &Path) -> std::io::Result<String> {
    let path = dir.join("ai.key");
    if let Ok(text) = std::fs::read_to_string(&path) {
        let key = text.trim().to_string();
        if looks_like_key(&key) {
            return Ok(key);
        }
    }
    std::fs::create_dir_all(dir)?;
    let key = new_key();
    write_private(&path, &format!("{key}\n"))?;
    Ok(key)
}

/// A new key in place of the old, which drops every seat holding it.
pub fn rotate_key(dir: &Path) -> std::io::Result<String> {
    let key = new_key();
    write_private(&dir.join("ai.key"), &format!("{key}\n"))?;
    Ok(key)
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
        f.write_all(text.as_bytes())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, text)
    }
}

/// Whether a block is the land's own, which an AI player may break (when
/// nobody put it there): earth, rock, sand, snow, ore, logs, leaves and
/// plants. Anything made or built (planks, bricks, doors, chests) is not.
pub fn natural_name(name: &str) -> bool {
    let n = name.to_lowercase();
    const NOT: [&str; 14] = ["brick", "plank", "slab", "stair", "wall", "fence", "door", "chest", "glass", "plaster", "wool", "rug", "concrete", "terracotta"];
    if NOT.iter().any(|w| n.contains(w)) {
        return false;
    }
    const YES: [&str; 22] = ["grass", "dirt", "stone", "sand", "gravel", "snow", "ice", "clay", "mud", "granite", "marble", "basalt", "slate", "ore", "log", "leaves", "flower", "fern", "bush", "cactus", "kelp", "vine"];
    YES.iter().any(|w| n.contains(w))
}

/// A short, plain summary an AI player gives of what it's doing, as the
/// host shows it to ops: one line, no control characters, cut short.
pub fn tidy_goal(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_the_published_vectors() {
        // RFC 4231, test case 2
        let mac = hmac(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(hex(&mac), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        // and a key longer than a block (RFC 4231, test case 6)
        let mac = hmac(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First");
        assert_eq!(hex(&mac), "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
    }

    #[test]
    fn keys_have_the_shape_and_proofs_bind_everything() {
        let k = new_key();
        assert!(looks_like_key(&k), "{k}");
        assert_ne!(k, new_key());
        let p = proof(&k, "aa", "bb", 63);
        assert_eq!(p, proof(&k, "aa", "bb", 63));
        assert_ne!(p, proof(&k, "ab", "bb", 63), "the host's nonce");
        assert_ne!(p, proof(&k, "aa", "bc", 63), "the client's nonce");
        assert_ne!(p, proof(&k, "aa", "bb", 64), "another protocol");
        assert_ne!(p, proof(&new_key(), "aa", "bb", 63), "another key");
        assert!(same(&p, &p) && !same(&p, &p[1..]));
    }

    #[test]
    fn persona_names_leave_room_for_the_label() {
        assert_eq!(persona_name("  Mara "), Ok("Mara".into()));
        assert_eq!(shown("Mara"), "Mara (Agent)");
        assert!(persona_name("").is_err());
        assert!(persona_name("A name that is far too long").is_err());
        assert!(persona_name("Mara (Agent)").is_err());
        assert!(persona_name("Mara <3").is_err());
        assert!(is_labeled("Mara (Agent)") && !is_labeled("Mara"));
        assert!(shown(&"x".repeat(PERSONA_MAX)).chars().count() <= NAME_MAX);
    }

    #[test]
    fn only_the_lands_own_blocks_count_as_natural() {
        for n in ["Grass", "Dirt", "Stone", "Oak log", "Birch leaves", "Iron ore", "Sand"] {
            assert!(natural_name(n), "{n}");
        }
        for n in ["Planks", "Stone bricks", "Oak door", "Chest", "Glass", "Oak fence", "Stone stairs", "Brazier"] {
            assert!(!natural_name(n), "{n}");
        }
    }

    #[test]
    fn the_host_admits_ai_players_by_its_rules() {
        let mut r = crate::hosting::Rules::default();
        assert!(r.admit_ai("Mara", 0, 0).is_err(), "off by default");
        r.ai_players = 2;
        r.ai_key = Some(new_key());
        assert_eq!(r.admit_ai("Mara", 0, 0), Ok("Mara (Agent)".into()));
        assert!(r.admit_ai("Mara", 5, 2).is_err(), "the AI limit");
        r.max_players = 3;
        assert!(r.admit_ai("Mara", 3, 0).is_err(), "AI players count toward max players");
        r.max_players = 16;
        r.all_ages = true;
        assert!(r.admit_ai("Mara", 0, 0).is_err(), "not into an all-ages world unless allowed");
        r.ai_all_ages = true;
        assert!(r.admit_ai("Mara", 0, 0).is_ok());
        assert!(r.admit_ai("Mara (Agent)", 0, 0).is_err(), "the label is the host's");
        assert!(r.admit("Sam (Agent)", None, 0).is_err(), "nobody else wears the label");
    }

    #[test]
    fn the_key_file_is_made_once_and_kept_private() {
        let dir = std::env::temp_dir().join(format!("potluck-ai-key-{}", random_hex(4)));
        let a = load_or_make_key(&dir).unwrap();
        assert_eq!(a, load_or_make_key(&dir).unwrap());
        let b = rotate_key(&dir).unwrap();
        assert_ne!(a, b);
        assert_eq!(b, load_or_make_key(&dir).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("ai.key")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
