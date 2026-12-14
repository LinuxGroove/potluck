//! Worlds with DNS names of their own. A server of many worlds answers one
//! port on this machine (`PORT`, never open to the internet) that passes a
//! connection to the world its `Host` header names, and says which names it
//! has (`/ask?domain=NAME`). The snaps' Caddy sends every name it doesn't
//! know here, and asks first, so it fetches a certificate for a world's name
//! by itself: giving a world a name takes a DNS record and nothing else.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Just below the worlds' ports.
pub const PORT: u16 = 47125;

/// Host names, in lowercase, and the port of the world each one is.
pub type Names = Arc<Mutex<BTreeMap<String, u16>>>;

/// The host in an address, without scheme, port or path, in lowercase.
pub fn host_of(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    let host = rest.split('/').next().unwrap_or("");
    let host = match host.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    host.trim_end_matches('.').to_lowercase()
}

fn reply(s: &mut TcpStream, status: &str) {
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
}

fn answer(mut client: TcpStream, names: &Names) -> io::Result<()> {
    client.set_read_timeout(Some(Duration::from_secs(8)))?;
    let mut head = vec![];
    let mut b = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = client.read(&mut b)?;
        if n == 0 || head.len() + n > 16 * 1024 {
            return Ok(());
        }
        head.extend_from_slice(&b[..n]);
    }
    let text = String::from_utf8_lossy(&head).to_string();
    let path = text.split_whitespace().nth(1).unwrap_or("");
    if let Some(domain) = path.strip_prefix("/ask?domain=") {
        let known = names.lock().unwrap().contains_key(&host_of(domain.split('&').next().unwrap_or("")));
        reply(&mut client, if known { "200 OK" } else { "404 Not Found" });
        return Ok(());
    }
    let host = text.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| host_of(v.trim())));
    let Some(port) = host.and_then(|h| names.lock().unwrap().get(&h).copied()) else {
        reply(&mut client, "404 Not Found");
        return Ok(());
    };
    let Ok(mut world) = TcpStream::connect(("127.0.0.1", port)) else {
        reply(&mut client, "502 Bad Gateway");
        return Ok(());
    };
    world.write_all(&head)?;
    client.set_read_timeout(None)?;
    let (mut from_client, mut to_world) = (client.try_clone()?, world.try_clone()?);
    std::thread::spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_world);
        let _ = to_world.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut world, &mut client);
    let _ = client.shutdown(Shutdown::Both);
    Ok(())
}

/// Answers on this machine only, until the process stops.
pub fn serve(listener: TcpListener, names: Names) {
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let names = names.clone();
            std::thread::spawn(move || {
                let _ = answer(conn, &names);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(to: std::net::SocketAddr, request: &str) -> String {
        let mut s = TcpStream::connect(to).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn a_name_reaches_its_world() {
        // a world that answers with what it was asked
        let world = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = world.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut c in world.incoming().flatten() {
                let mut b = [0u8; 512];
                let n = c.read(&mut b).unwrap();
                let first = String::from_utf8_lossy(&b[..n]).lines().next().unwrap().to_string();
                let _ = write!(c, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{first}");
            }
        });
        let names: Names = Default::default();
        names.lock().unwrap().insert("sky.example.org".into(), port);
        let front = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = front.local_addr().unwrap();
        serve(front, names);
        assert!(ask(at, "GET /ask?domain=Sky.Example.org HTTP/1.1\r\nHost: x\r\n\r\n").starts_with("HTTP/1.1 200"));
        assert!(ask(at, "GET /ask?domain=other.example.org HTTP/1.1\r\nHost: x\r\n\r\n").starts_with("HTTP/1.1 404"));
        assert!(ask(at, "GET /status.json HTTP/1.1\r\nHost: sky.example.org:443\r\n\r\n").ends_with("GET /status.json HTTP/1.1"));
        assert!(ask(at, "GET / HTTP/1.1\r\nHost: other.example.org\r\n\r\n").starts_with("HTTP/1.1 404"));
    }
}
