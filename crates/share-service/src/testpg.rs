//! A PostgreSQL for tests: one throwaway cluster per test process, in a
//! temporary folder and on a socket there (no TCP), with a fresh database
//! for each caller. It uses the server programs PostgreSQL's packages put
//! in /usr/lib/postgresql/<version>/bin (or `POTLUCK_PG_BIN`), and stops
//! when the process that started it is gone. `POTLUCK_TEST_POSTGRES` uses
//! a running server instead (a connection string to a database whose user
//! may create databases).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

static CLUSTER: OnceLock<Result<String, String>> = OnceLock::new();
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn bin_dir() -> Option<PathBuf> {
    if let Ok(d) = std::env::var("POTLUCK_PG_BIN") {
        return Some(PathBuf::from(d));
    }
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir("/usr/lib/postgresql")
        .ok()?
        .flatten()
        .filter_map(|e| Some((e.file_name().to_string_lossy().parse::<u32>().ok()?, e.path().join("bin"))))
        .filter(|(_, p)| p.join("postgres").exists())
        .collect();
    found.sort();
    found.pop().map(|(_, p)| p)
}

fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status").map(|s| s.lines().any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(1) == Some("0"))).unwrap_or(false)
}

/// PostgreSQL refuses to run as root, so as root it runs as nobody.
fn as_owner(bin: &Path, root: bool) -> Command {
    if root {
        let mut c = Command::new("setpriv");
        c.args(["--reuid=65534", "--regid=65534", "--clear-groups"]).arg(bin);
        c
    } else {
        Command::new(bin)
    }
}

fn start() -> Result<String, String> {
    if let Ok(c) = std::env::var("POTLUCK_TEST_POSTGRES") {
        return Ok(c);
    }
    let bin = bin_dir().ok_or("no PostgreSQL server programs (install postgresql, or set POTLUCK_PG_BIN or POTLUCK_TEST_POSTGRES)")?;
    let dir = std::env::temp_dir().join(format!("potluck-pg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let root = is_root();
    if root {
        Command::new("chown").args(["65534:65534"]).arg(&dir).status().map_err(|e| e.to_string())?;
    }
    let data = dir.join("data");
    let out = as_owner(&bin.join("initdb"), root)
        .arg("-D")
        .arg(&data)
        .args(["-A", "trust", "-U", "postgres", "--no-sync", "-E", "UTF8", "--locale=C"])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("initdb: {}", String::from_utf8_lossy(&out.stderr)));
    }
    // the server, with a watcher that stops it when this process is gone
    let script = format!(
        "{pg} -D {data} -k {dir} -c listen_addresses= -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c max_connections=200 >{dir}/log 2>&1 & pid=$!; \
         while [ -d /proc/{parent} ] && kill -0 $pid 2>/dev/null; do sleep 1; done; kill -INT $pid 2>/dev/null; sleep 2; rm -rf {dir}",
        pg = bin.join("postgres").display(),
        data = data.display(),
        dir = dir.display(),
        parent = std::process::id(),
    );
    let mut sh = if root {
        let mut c = Command::new("setpriv");
        c.args(["--reuid=65534", "--regid=65534", "--clear-groups", "sh", "-c"]).arg(&script);
        c
    } else {
        let mut c = Command::new("sh");
        c.arg("-c").arg(&script);
        c
    };
    sh.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    sh.spawn().map_err(|e| e.to_string())?;
    let conn = format!("host={} user=postgres dbname=postgres", dir.display());
    for _ in 0..100 {
        if dir.join(".s.PGSQL.5432").exists() {
            if let Ok(c) = crate::sql::Connection::open(&conn) {
                drop(c);
                return Ok(format!("host={} user=postgres", dir.display()));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(format!("PostgreSQL didn't start: {}", std::fs::read_to_string(dir.join("log")).unwrap_or_default()))
}

/// A fresh, empty database, as a connection string. Panics when there's no
/// PostgreSQL to test against, saying how to get one.
pub fn database() -> String {
    let base = match CLUSTER.get_or_init(start) {
        Ok(b) => b.clone(),
        Err(e) => panic!("tests need PostgreSQL: {e}"),
    };
    let name = format!("t{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
    let admin = if base.contains("dbname=") { base.clone() } else { format!("{base} dbname=postgres") };
    let c = crate::sql::Connection::open(&admin).expect("the test cluster");
    c.execute_batch(&format!("CREATE DATABASE {name}")).expect("a test database");
    let mut parts: Vec<&str> = base.split_whitespace().filter(|p| !p.starts_with("dbname=")).collect();
    let db = format!("dbname={name}");
    parts.push(&db);
    parts.join(" ")
}
