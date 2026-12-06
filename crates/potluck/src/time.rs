//! The clock. `std::time::Instant::now()` panics in a browser (there is no
//! clock for the standard library to ask), so the game gets its times here: the
//! standard ones everywhere but the web build, `web-time`'s there.

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::{Instant, SystemTime, UNIX_EPOCH};
#[cfg(target_arch = "wasm32")]
pub use web_time::{Instant, SystemTime, UNIX_EPOCH};

/// Runs `f` on a thread of its own. A browser page has no threads to start, so
/// there it runs at once: these are the blocking calls (the market, the local
/// network) that all fail there straight away.
pub fn spawn(f: impl FnOnce() + Send + 'static) {
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(f);
    #[cfg(target_arch = "wasm32")]
    f();
}
