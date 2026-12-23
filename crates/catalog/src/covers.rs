//! Covers of Potluck's own mini games: pictures of rounds being played, by
//! the game's id, the same in the game, on the market and on the website.

include!(concat!(env!("OUT_DIR"), "/covers.rs"));

/// The cover (a JPEG, 1280 x 720) of one of Potluck's own games.
pub fn of(id: &str) -> Option<&'static [u8]> {
    COVERS.iter().find(|c| c.0 == id).map(|c| c.1)
}
