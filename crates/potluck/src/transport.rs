//! Connections between games and servers: WebSocket messages over TCP, or
//! over TLS when a server has a certificate, so a server can sit at an
//! https address (`wss://potluck.example.com`) or behind any web proxy.
//! The same port answers plain web requests with the server's status.
//! Worlds shared from home come in peer to peer instead (`p2p.rs`), as the
//! same events.

#[cfg(target_arch = "wasm32")]
use std::sync::mpsc::channel;
use std::sync::mpsc::Sender;


/// What a connection thread tells the game.
pub enum Wire {
    Joined(u32, Sender<Vec<u8>>),
    Data(u32, Vec<u8>),
    Gone(u32),
    /// Who's at the other end of a peer-to-peer connection, and which way
    /// it goes now: sent when it opens and whenever that changes.
    Link(u32, Link),
}

/// A peer-to-peer connection's other end and path.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// Their iroh key, as hex: a pass must name it.
    pub peer: String,
    /// Through the relay (LinuxGroove's) rather than straight between the two.
    pub relayed: bool,
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{split_host, Link, Wire};
    use std::io::{self, Read, Write};
    use std::net::{TcpListener, TcpStream, ToSocketAddrs};
    use std::path::Path;
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tungstenite::{Message, WebSocket};
/// A server side stream: plain TCP or TLS.
pub enum Stream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>),
}

impl Stream {
    fn tcp(&self) -> &TcpStream {
        match self {
            Stream::Plain(s) => s,
            Stream::Tls(s) => &s.sock,
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

/// A stream with some bytes already read off the front, given back first.
pub struct Prefixed<S> {
    head: Vec<u8>,
    at: usize,
    inner: S,
}

impl<S: Read> Read for Prefixed<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at < self.head.len() {
            let n = (self.head.len() - self.at).min(buf.len());
            buf[..n].copy_from_slice(&self.head[self.at..self.at + n]);
            self.at += n;
            return Ok(n);
        }
        self.inner.read(buf)
    }
}

impl<S: Write> Write for Prefixed<S> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Sends and receives on one WebSocket until it closes. Reads time out
/// every few milliseconds so queued messages go out promptly.
fn pump<S: Read + Write>(mut ws: WebSocket<S>, id: u32, tx: Sender<Wire>, out: Receiver<Vec<u8>>) {
    'outer: loop {
        let mut wrote = false;
        for f in out.try_iter() {
            if ws.write(Message::Binary(f.into())).is_err() {
                break 'outer;
            }
            wrote = true;
        }
        if wrote && ws.flush().is_err() {
            break;
        }
        match ws.read() {
            Ok(Message::Binary(b)) => {
                if tx.send(Wire::Data(id, b.to_vec())).is_err() {
                    break;
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                // nothing to read yet; make sure a half-written frame goes out
                let _ = ws.flush();
            }
            Err(_) => break,
        }
    }
    let _ = ws.close(None);
    let _ = tx.send(Wire::Gone(id));
}

/// Reads up to the end of an HTTP request's head.
fn read_head<S: Read>(s: &mut S) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    let mut b = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut b)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        head.extend_from_slice(&b[..n]);
        if head.len() > 16 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(head)
}

/// Answers one connection: a WebSocket joins the world; anything else gets
/// the server's status page.
fn serve(mut s: Stream, id: u32, tx: Sender<Wire>, status: Arc<Mutex<String>>) {
    let _ = s.tcp().set_read_timeout(Some(Duration::from_secs(8)));
    let Ok(head) = read_head(&mut s) else { return };
    let text = String::from_utf8_lossy(&head).to_lowercase();
    if !text.contains("upgrade: websocket") {
        if text.starts_with("get /potluck.png") {
            let png = include_bytes!("../../../assets/title/potluck-small.png");
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: public, max-age=86400\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", png.len());
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(png);
            let _ = s.flush();
            return;
        }
        let json = text.starts_with("get /status.json");
        let st = status.lock().unwrap().clone();
        let body = if json { st } else { status_page(&st) };
        let kind = if json { "application/json" } else { "text/html; charset=utf-8" };
        let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = s.write_all(reply.as_bytes());
        let _ = s.flush();
        return;
    }
    let _ = s.tcp().set_nodelay(true);
    let stream = Prefixed { head, at: 0, inner: s };
    let Ok(ws) = tungstenite::accept(stream) else { return };
    let _ = ws.get_ref().inner.tcp().set_read_timeout(Some(Duration::from_millis(8)));
    let (otx, orx) = channel();
    if tx.send(Wire::Joined(id, otx)).is_err() {
        return;
    }
    pump(ws, id, tx, orx);
}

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
<h1>{n}</h1><p>A Potluck world. In Potluck, choose <b>Join a friend's world</b> and type this page's address.</p>\
<p><b>{np} playing</b>: {pl}</p><p><b>Creations</b>: {cr}</p><p>Version <code>{ver}</code></p>",
        n = html(name),
        np = players.len(),
        pl = if players.is_empty() { "nobody yet".into() } else { players.join(", ") },
        cr = creations.join(", "),
        ver = html(v.get("version").and_then(|n| n.as_str()).unwrap_or("")),
    )
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub struct TlsFiles<'a> {
    pub cert: &'a Path,
    pub key: &'a Path,
}

pub fn tls_config(files: &TlsFiles) -> Result<Arc<rustls::ServerConfig>, String> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let certs: Vec<CertificateDer> = CertificateDer::pem_file_iter(files.cert)
        .map_err(|e| format!("can't read {}: {e}", files.cert.display()))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("can't read {}: {e}", files.cert.display()))?;
    let key = PrivateKeyDer::from_pem_file(files.key).map_err(|e| format!("can't read {}: {e}", files.key.display()))?;
    let cfg = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("the certificate and key don't work together: {e}"))?;
    Ok(Arc::new(cfg))
}

/// Accepts players on a port, with TLS if a config is given. Connection
/// ids come from `next`, shared between listeners.
pub fn listen(port: u16, tls: Option<Arc<rustls::ServerConfig>>, tx: Sender<Wire>, status: Arc<Mutex<String>>, next: Arc<Mutex<u32>>) -> Result<(), String> {
    let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port} is busy ({e})"))?;
    std::thread::spawn(move || {
        for tcp in listener.incoming().flatten() {
            let id = {
                let mut n = next.lock().unwrap();
                *n += 1;
                *n
            };
            let tx = tx.clone();
            let status = status.clone();
            let tls = tls.clone();
            std::thread::spawn(move || {
                let s = match tls {
                    Some(cfg) => match rustls::ServerConnection::new(cfg) {
                        Ok(conn) => Stream::Tls(Box::new(rustls::StreamOwned::new(conn, tcp))),
                        Err(_) => return,
                    },
                    None => Stream::Plain(tcp),
                };
                serve(s, id, tx, status);
            });
        }
    });
    Ok(())
}

pub(super) fn connect_url(url: &str, default_port: u16, tx: Sender<Wire>) -> Result<Sender<Vec<u8>>, String> {
    let secure = url.starts_with("wss://");
    let hostport = url.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("").to_string();
    let hostport = if split_host(&hostport).1.is_some() { hostport } else { format!("{hostport}:{}", if secure { 443 } else { default_port }) };
    let sa = hostport.to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no such address")?;
    let tcp = TcpStream::connect_timeout(&sa, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(8)));
    // tungstenite asks rustls for the process's provider: with the market's
    // and iroh's crates in the build, rustls has two to pick from and won't
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (ws, _) = tungstenite::client_tls_with_config(url, tcp, None, None).map_err(|e| match e {
        tungstenite::HandshakeError::Failure(e) => e.to_string(),
        _ => "the world didn't answer".into(),
    })?;
    match ws.get_ref() {
        tungstenite::stream::MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(Some(Duration::from_millis(8)));
        }
        tungstenite::stream::MaybeTlsStream::Rustls(s) => {
            let _ = s.sock.set_read_timeout(Some(Duration::from_millis(8)));
        }
        _ => {}
    }
    let (otx, orx) = channel();
    std::thread::spawn(move || pump(ws, 1, tx, orx));
    Ok(otx)
}
}
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(not(target_arch = "wasm32"))]
use native::connect_url;

/// Turns what a player typed into the WebSocket addresses to try, best first:
/// `192.168.1.20`, `host:port`, `world.example.com`, `ws://...`, `wss://...`
/// or an `https://` page. With no scheme, a name that looks like it's on the
/// internet (dots, not an address, not `.local`) is tried secure first, as a
/// world behind a web proxy answers there; plain addresses on the home
/// network try plain first. Pasted spaces and slashes are dropped.
pub fn urls_for(addr: &str, default_port: u16) -> Vec<String> {
    let a = addr.trim().trim_end_matches('/');
    for (from, to) in [("https://", "wss://"), ("http://", "ws://")] {
        if a.len() >= from.len() && a[..from.len()].eq_ignore_ascii_case(from) {
            return vec![format!("{to}{}", &a[from.len()..])];
        }
    }
    let low = a.to_lowercase();
    if low.starts_with("ws://") || low.starts_with("wss://") {
        return vec![a.to_string()];
    }
    let host_part = a.split('/').next().unwrap_or(a);
    let (host, port) = split_host(host_part);
    match port {
        Some(443) => vec![format!("wss://{a}"), format!("ws://{a}")],
        Some(_) => vec![format!("ws://{a}"), format!("wss://{a}")],
        None => {
            let plain = format!("ws://{}:{default_port}{}", host_part, &a[host_part.len()..]);
            if on_the_internet(host) {
                vec![format!("wss://{a}"), plain]
            } else {
                vec![plain]
            }
        }
    }
}

/// A host and the port after it, if one was typed (IPv6 in brackets).
pub(crate) fn split_host(h: &str) -> (&str, Option<u16>) {
    if let Some(rest) = h.strip_prefix('[') {
        let (ip, after) = rest.split_once(']').unwrap_or((rest, ""));
        return (ip, after.strip_prefix(':').and_then(|p| p.parse().ok()));
    }
    match h.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => (host, port.parse().ok()),
        _ => (h, None),
    }
}

/// A name that's probably out on the internet rather than on the home network.
fn on_the_internet(host: &str) -> bool {
    let h = host.to_lowercase();
    if h.parse::<std::net::IpAddr>().is_ok() || !h.contains('.') {
        return false;
    }
    ![".local", ".lan", ".home", ".internal", ".localdomain"].iter().any(|s| h.ends_with(s))
}

/// The first address to try, for what a player typed.
pub fn url_for(addr: &str, default_port: u16) -> String {
    urls_for(addr, default_port).remove(0)
}

/// Connects to a world, trying each way the address could mean in turn. The
/// connection runs on its own thread.
pub fn connect(addr: &str, default_port: u16, tx: Sender<Wire>) -> Result<Sender<Vec<u8>>, String> {
    let mut first = String::new();
    for url in urls_for(addr, default_port) {
        match connect_url(&url, default_port, tx.clone()) {
            Ok(out) => return Ok(out),
            Err(e) if first.is_empty() => first = e,
            Err(_) => {}
        }
    }
    let host = addr.trim().split("://").last().unwrap_or("").trim_end_matches('/');
    Err(format!("Couldn't reach {host}: {first}"))
}


/// In the browser a world is joined through the page's own WebSocket (the
/// browser only allows wss:// from an https page). A timer on the page hands
/// the game's outgoing messages to it, since there are no threads to wait on.
#[cfg(target_arch = "wasm32")]
fn connect_url(url: &str, _default_port: u16, tx: Sender<Wire>) -> Result<Sender<Vec<u8>>, String> {
    use std::cell::Cell;
    use std::rc::Rc;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;
    use web_sys::{BinaryType, CloseEvent, Event, MessageEvent, WebSocket};

    let ws = WebSocket::new(url).map_err(|e| format!("{e:?}"))?;
    ws.set_binary_type(BinaryType::Arraybuffer);
    let (otx, orx) = channel::<Vec<u8>>();
    let gone = Rc::new(Cell::new(false));

    let t = tx.clone();
    let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        if let Ok(buf) = e.data().dyn_into::<js_sys::ArrayBuffer>() {
            let _ = t.send(Wire::Data(1, js_sys::Uint8Array::new(&buf).to_vec()));
        }
    });
    ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    onmessage.forget();

    let (t, g) = (tx.clone(), gone.clone());
    let onclose = Closure::<dyn FnMut(CloseEvent)>::new(move |_| {
        if !g.replace(true) {
            let _ = t.send(Wire::Gone(1));
        }
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    onclose.forget();

    let (t, g) = (tx, gone.clone());
    let onerror = Closure::<dyn FnMut(Event)>::new(move |_| {
        if !g.replace(true) {
            let _ = t.send(Wire::Gone(1));
        }
    });
    ws.set_onerror(Some(onerror.as_ref().unchecked_ref()));
    onerror.forget();

    let sock = ws.clone();
    let pump = Closure::<dyn FnMut()>::new(move || {
        // anything sent before the socket opens waits in the queue
        if sock.ready_state() == WebSocket::OPEN {
            for f in orx.try_iter() {
                let _ = sock.send_with_u8_array(&f);
            }
        }
    });
    let window = web_sys::window().ok_or("no window")?;
    window.set_interval_with_callback_and_timeout_and_arguments_0(pump.as_ref().unchecked_ref(), 8).map_err(|e| format!("{e:?}"))?;
    pump.forget();
    Ok(otx)
}

/// A server's certificate and key.
#[cfg(target_arch = "wasm32")]
pub struct TlsFiles<'a> {
    pub cert: &'a std::path::Path,
    pub key: &'a std::path::Path,
}

/// Servers can't run in a browser: these say so.
#[cfg(target_arch = "wasm32")]
pub fn tls_config(_files: &TlsFiles) -> Result<(), String> {
    Err(NO_SERVER.into())
}

#[cfg(target_arch = "wasm32")]
pub fn listen(_port: u16, _tls: Option<()>, _tx: Sender<Wire>, _status: std::sync::Arc<std::sync::Mutex<String>>, _next: std::sync::Arc<std::sync::Mutex<u32>>) -> Result<(), String> {
    Err(NO_SERVER.into())
}

#[cfg(target_arch = "wasm32")]
const NO_SERVER: &str = "A browser can't host a world: other players can't connect to a web page. Join one by its address instead.";
