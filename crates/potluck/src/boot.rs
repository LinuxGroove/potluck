//! Starting up quickly. The game's slow starts were all work that needs no
//! window or graphics card (making the island, drawing and baking the block
//! textures, making the sounds, reading the creations) done one after
//! another on the main thread before the first frame, so the splash waited
//! for every bit of it. `warm` starts each on a thread of its own as the
//! very first thing, while the window and the graphics card start up, and
//! the game takes each result when it needs it (making it there and then if
//! nothing was started, as the server and the tests do).
//!
//! `mark` notes how long each step took from the start, and `report` logs
//! them all in one line once the splash has been seen, so a slow start says
//! where it was slow.

use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Instant;

use crate::creations::Library;
use crate::textures::Prepared;
use crate::world::Voxels;

static START: Mutex<Option<Instant>> = Mutex::new(None);
static MARKS: Mutex<Vec<(&'static str, f32)>> = Mutex::new(Vec::new());

/// A step running on a thread of its own.
struct Job<T>(Mutex<Option<JoinHandle<T>>>);

impl<T> Job<T> {
    const fn new() -> Self {
        Job(Mutex::new(None))
    }
    fn start(&self, name: &'static str, f: impl FnOnce() -> T + Send + 'static)
    where
        T: Send + 'static,
    {
        let handle = std::thread::Builder::new().name(format!("warm {name}")).spawn(move || {
            let out = f();
            mark(name);
            out
        });
        *self.0.lock().unwrap() = handle.ok();
    }
    /// The result once it's ready: `None` while it's still running, and
    /// `Err` where nothing was started (or it failed), for the caller to make
    /// itself.
    fn poll(&self) -> Result<Option<T>, ()> {
        let mut slot = self.0.lock().unwrap();
        match slot.take() {
            None => Err(()),
            Some(h) if !h.is_finished() => {
                *slot = Some(h);
                Ok(None)
            }
            Some(h) => h.join().map(Some).map_err(|_| ()),
        }
    }
    /// The result, waiting for it if need be.
    fn wait(&self) -> Option<T> {
        self.0.lock().unwrap().take().and_then(|h| h.join().ok())
    }
}

static WORLD: Job<(u32, Voxels)> = Job::new();
static LIBRARY: Job<Library> = Job::new();
static ATLAS: Job<Prepared> = Job::new();
static SOUNDS: Job<Vec<(&'static str, Vec<f32>)>> = Job::new();

/// Notes the time the game started.
pub fn begin() {
    *START.lock().unwrap() = Some(Instant::now());
}

/// Notes that a step is done, and how long it has been since `begin`.
pub fn mark(name: &'static str) {
    let secs = START.lock().unwrap().map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
    MARKS.lock().unwrap().push((name, secs));
}

/// As `mark`, but only the first time.
pub fn mark_once(name: &'static str) {
    if !MARKS.lock().unwrap().iter().any(|m| m.0 == name) {
        mark(name);
    }
}

/// Every step's time so far, as one line for the log.
pub fn report() -> String {
    let marks = MARKS.lock().unwrap();
    let mut out: Vec<&(&str, f32)> = marks.iter().collect();
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out.iter().map(|(n, t)| format!("{n} {t:.2}s")).collect::<Vec<_>>().join(", ")
}

/// Starts everything that needs neither a window nor a card, each on its own
/// thread, for the game's own island.
pub fn warm(seed: u32) {
    WORLD.start("island", move || (seed, crate::world::generate(seed)));
    ATLAS.start("textures", crate::textures::prepare);
    SOUNDS.start("sounds", || crate::sound::SOUNDS.iter().map(|(name, _)| (*name, crate::sound::synth(name))).collect());
    LIBRARY.start("creations", Library::load);
}

/// The island for `seed`: the one made ahead, or made now.
pub fn world(seed: u32) -> Voxels {
    match WORLD.wait() {
        Some((s, w)) if s == seed => w,
        _ => crate::world::generate(seed),
    }
}

/// The creations on disk and built in.
pub fn library() -> Library {
    LIBRARY.wait().unwrap_or_else(Library::load)
}

/// The block atlas's data (see `textures::Prepared`).
pub fn atlas() -> Prepared {
    ATLAS.wait().unwrap_or_else(crate::textures::prepare)
}

/// The sounds, once made: `None` while they're still being made, so the
/// game goes on without them for a moment.
pub fn sounds() -> Option<Vec<(&'static str, Vec<f32>)>> {
    match SOUNDS.poll() {
        Ok(ready) => ready,
        Err(()) => Some(crate::sound::SOUNDS.iter().map(|(name, _)| (*name, crate::sound::synth(name))).collect()),
    }
}

/// Present when the world's creations wait for the splash (see `lib::start`).
#[derive(bevy::prelude::Resource)]
pub struct LateStart;
