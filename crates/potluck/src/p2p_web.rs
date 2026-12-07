//! Worlds shared from home, as `p2p.rs` does them over QUIC. A browser can't
//! open QUIC connections, so here sharing and joining a friend's world by
//! code say so; joining a server by address works (`transport.rs`).

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use crate::transport::Wire;

/// What the two games speak on the connection.
pub const ALPN: &[u8] = b"potluck/1";

const WHY: &str = "Worlds shared from home can't be joined from the browser yet. Join a server by its address instead.";

/// A game's key for one connection (there are no connections here).
#[derive(Clone, Debug)]
pub struct SecretKey([u8; 32]);

/// The relay's address.
#[derive(Clone, Debug)]
pub struct Relay(String);

impl Relay {
    pub fn parse(url: &str) -> Option<Relay> {
        let u = url.trim();
        (!u.is_empty()).then(|| Relay(u.to_string()))
    }
    pub fn url(&self) -> String {
        self.0.clone()
    }
}

pub fn new_key() -> SecretKey {
    let mut k = [0u8; 32];
    let _ = getrandom::fill(&mut k);
    SecretKey(k)
}

pub fn key_text(k: &SecretKey) -> String {
    k.0.iter().map(|b| format!("{b:02x}")).collect()
}

pub struct Sharing;

impl Sharing {
    pub fn start(_secret: SecretKey, _relay: Option<Relay>, _through_relay: bool, _tx: Sender<Wire>, _next: Arc<Mutex<u32>>) -> Result<Sharing, String> {
        Err(WHY.into())
    }
    pub fn key(&self) -> &str {
        ""
    }
    pub fn addrs(&self) -> Vec<String> {
        Vec::new()
    }
}

pub fn dial(_secret: SecretKey, _relay: Option<Relay>, _through_relay: bool, _host: &str, _addrs: &[String], _tx: Sender<Wire>) -> Result<Sender<Vec<u8>>, String> {
    Err(WHY.into())
}
