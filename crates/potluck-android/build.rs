//! Lists the music in assets/music for the game's own main.rs, which this
//! builds in (as crates/potluck/build.rs does for the desktop's binary).

#[path = "../potluck/build.rs"]
#[allow(dead_code)]
mod game;

fn main() {
    game::music_files();
}
