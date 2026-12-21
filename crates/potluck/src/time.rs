//! The clock and threads the game uses.

pub use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Runs `f` on a thread of its own: for the blocking calls (the market, the
/// local network).
pub fn spawn(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f);
}
