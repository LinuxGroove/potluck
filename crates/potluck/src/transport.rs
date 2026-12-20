//! Connections between games and servers: WebSocket messages over TCP, or
//! over TLS when a server has a certificate, so a server can sit at an
//! https address (`wss://potluck.example.com`) or behind any web proxy.
//! The same port answers plain web requests with the server's status.
//! Worlds shared from home come in peer to peer instead (`p2p.rs`), as the
//! same events.
//!
//! The kit's `ck_net` does the work; this is Potluck's page and logo for it.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub use ck_net::{connect, split_host, url_for, urls_for, Link, TlsFiles, Wire};
#[cfg(not(target_arch = "wasm32"))]
pub use ck_net::{tls_config, Prefixed, Stream};

#[cfg(not(target_arch = "wasm32"))]
use ck_net::html;

/// What a world's port shows a browser: its status page and the logo on it.
#[cfg(not(target_arch = "wasm32"))]
static SITE: ck_net::Site = ck_net::Site {
    files: &[ck_net::SiteFile { path: "/potluck.png", kind: "image/png", bytes: include_bytes!("../../../assets/title/potluck-small.png") }],
    page: status_page,
};

/// Accepts players on a port, with TLS if a config is given. Connection
/// ids come from `next`, shared between listeners.
#[cfg(not(target_arch = "wasm32"))]
pub fn listen(port: u16, tls: Option<Arc<rustls::ServerConfig>>, tx: Sender<Wire>, status: Arc<Mutex<String>>, next: Arc<Mutex<u32>>) -> Result<(), String> {
    ck_net::listen(port, tls, tx, status, next, &SITE)
}

/// Servers can't run in a browser: this says so.
#[cfg(target_arch = "wasm32")]
pub fn tls_config(_files: &TlsFiles) -> Result<(), String> {
    Err(NO_SERVER.into())
}

#[cfg(target_arch = "wasm32")]
pub fn listen(_port: u16, _tls: Option<()>, _tx: Sender<Wire>, _status: Arc<Mutex<String>>, _next: Arc<Mutex<u32>>) -> Result<(), String> {
    Err(NO_SERVER.into())
}

#[cfg(target_arch = "wasm32")]
const NO_SERVER: &str = "A browser can't host a world: other players can't connect to a web page. Join one by its address instead.";

#[cfg(not(target_arch = "wasm32"))]
fn status_page(json: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let name = v.get("name").and_then(|n| n.as_str()).unwrap_or("Potluck server");
    let players: Vec<String> = v.get("players").and_then(|p| p.as_array()).map(|a| a.iter().filter_map(|p| p.as_str().map(html)).collect()).unwrap_or_default();
    let creations: Vec<String> = v.get("creations").and_then(|p| p.as_array()).map(|a| a.iter().filter_map(|p| p.as_str().map(html)).collect()).unwrap_or_default();
    format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>{n}</title>\
<link rel=icon href=/potluck.png>\
<style>body{{font:500 17px/1.5 'Barlow','Segoe UI','Helvetica Neue',Arial,sans-serif;background:#140f2b;color:#f7f1ff;max-width:40em;margin:2.5em auto;padding:0 1em}}\
img{{width:240px;max-width:70%;display:block;margin:0 0 1em}}h1{{font:400 1.6rem 'Arial Black','Helvetica Neue',Arial,sans-serif;color:#ffc04d;margin:.2em 0 .6em}}\
code{{background:#261e49;padding:.1em .4em;border-radius:6px}}b{{color:#ff86cf}}@media(prefers-color-scheme:light){{body{{background:#fff6ea;color:#251639}}h1{{color:#a3125f}}b{{color:#7b2fb0}}code{{background:#f4e9fb}}}}</style>\
<img src=/potluck.png alt=Potluck width=240 height=92>\
<h1>{n}</h1><p>A Potluck world. In Potluck, choose <b>Join a world</b> and type this page's address.</p>\
<p><b>{np} playing</b>: {pl}</p><p><b>Creations</b>: {cr}</p><p>Version <code>{ver}</code></p>",
        n = html(name),
        np = players.len(),
        pl = if players.is_empty() { "nobody yet".into() } else { players.join(", ") },
        cr = creations.join(", "),
        ver = html(v.get("version").and_then(|n| n.as_str()).unwrap_or("")),
    )
}

