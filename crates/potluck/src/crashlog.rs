//! The game's log file, and what a crash leaves behind. Everything the game
//! logs also goes to `logs/potluck.log` in the data folder (the last run's is
//! kept as `potluck.previous.log`), and a crash writes what went wrong into it
//! and into `logs/crash-<time>.txt`, so a player whose game closed has
//! something to send. Windows builds have no console, so without this a crash
//! there left nothing at all.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// The most a run writes to its log, so a loop that logs can't fill a disk.
const MOST: u64 = 16 << 20;

static FILE: Mutex<Option<(File, u64)>> = Mutex::new(None);

/// The folder logs are kept in.
pub fn folder() -> PathBuf {
    crate::settings::data_dir().join("logs")
}

/// This run's log.
pub fn path() -> PathBuf {
    folder().join("potluck.log")
}

/// Starts this run's log, keeping the last run's beside it, and hooks
/// crashes. Call once, first thing.
pub fn start() {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let dir = folder();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::rename(path(), dir.join("potluck.previous.log"));
    if let Ok(f) = File::create(path()) {
        *FILE.lock().unwrap() = Some((f, 0));
    }
    write(&format!("Potluck {} on {} {}\n", crate::share::version(), std::env::consts::OS, std::env::consts::ARCH));
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let what = crash_text(info);
        write(&what);
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = std::fs::write(folder().join(format!("crash-{at}.txt")), &what);
        before(info);
    }));
}

/// What a crash says: where, why, and the stack.
fn crash_text(info: &std::panic::PanicHookInfo) -> String {
    let why = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "no message".into());
    let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
    let thread = std::thread::current().name().unwrap_or("a thread").to_string();
    format!(
        "\nPotluck {} crashed on {thread} at {at}: {why}\n{}\n",
        crate::share::version(),
        std::backtrace::Backtrace::force_capture()
    )
}

/// Adds text to the log, up to `MOST` a run.
pub fn write(text: &str) {
    let Ok(mut g) = FILE.lock() else { return };
    let Some((f, n)) = g.as_mut() else { return };
    if *n > MOST {
        return;
    }
    *n += text.len() as u64;
    let _ = f.write_all(text.as_bytes());
    if *n > MOST {
        let _ = f.write_all(b"\n(the log stops here: it's full for this run)\n");
    }
    let _ = f.flush();
}

/// The last `lines` lines of this run's log, for feedback.
pub fn tail(lines: usize) -> String {
    tail_of(&path(), lines)
}

fn tail_of(file: &std::path::Path, lines: usize) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Where Bevy's log lines go besides the terminal: into the file, without colors.
pub fn layer(_: &mut bevy::app::App) -> Option<bevy::log::BoxedLayer> {
    if FILE.lock().ok()?.is_none() {
        return None;
    }
    Some(Box::new(bevy::log::tracing_subscriber::fmt::layer().with_ansi(false).with_target(false).with_writer(|| Writer)))
}

/// Hands log lines to `write`.
struct Writer;

impl Write for Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        write(&String::from_utf8_lossy(buf));
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_log_keeps_the_last_lines() {
        let dir = std::env::temp_dir().join(format!("potluck-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text: String = (0..50).map(|i| format!("line {i}\n")).collect();
        let f = dir.join("t.log");
        std::fs::write(&f, text).unwrap();
        assert_eq!(super::tail_of(&f, 3), "line 47\nline 48\nline 49");
        assert_eq!(super::tail_of(&dir.join("none.log"), 3), "");
    }
}
