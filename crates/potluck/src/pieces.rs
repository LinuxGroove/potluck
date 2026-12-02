//! Pieces in the game: the format and checks live in `potluck-pieces`
//! (shared with the market); this is what only the game does: drawing a
//! piece as painted parts, keeping its picture by id for the drawing, and
//! the drafts in `pieces/` in the data folder.

pub use potluck_pieces::*;

use crate::creatures::{Painted, Part};
use bevy::prelude::Vec3;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

/// The piece as parts to put on a person, painted from its sheet (kept
/// under its id with `keep`, so drawing finds it): a part for each box,
/// and one over it for a layer over it.
pub fn parts(piece: &Piece) -> Vec<Part> {
    let (img, layers) = piece.sheet();
    let id = piece.id();
    keep(&id, img);
    let anchor = Vec3::from_array(piece.slot.anchor().to_array());
    let mut parts = vec![];
    for (b, (base, over)) in piece.boxes.iter().zip(layers) {
        for (layer, is_over) in [(base, false), (over, true)] {
            let Some(layer) = layer else { continue };
            let (min, size) = if is_over { over_box(b.min, b.size) } else { (b.min, b.size) };
            let size3 = Vec3::new(size[0] as f32, size[1] as f32, size[2] as f32) * SIXTEENTH;
            let mid = Vec3::new(min[0] as f32, min[1] as f32, min[2] as f32) * SIXTEENTH + size3 / 2.0;
            parts.push(Part {
                name: format!("{} piece", piece.slot.key()),
                size: size3,
                at: anchor + mid,
                color: [1.0; 3],
                leg: false,
                head: piece.slot.on_head(),
                glow: false,
                light: 0.0,
                paint: Some(Box::new(Painted { file: format!("{PREFIX}{id}"), texture: 0, faces: layer.faces, tint: [1.0; 3], stamp: 0 })),
            });
        }
    }
    parts
}

// ---------- the pictures the game keeps ----------

/// What `Painted::file` starts with for a piece's picture.
pub const PREFIX: &str = "piece:";

static SHEETS: RwLock<Option<HashMap<String, Arc<image::RgbaImage>>>> = RwLock::new(None);

/// Keeps a piece's picture by its id, for drawing.
pub fn keep(id: &str, img: image::RgbaImage) {
    let mut s = SHEETS.write().unwrap_or_else(|e| e.into_inner());
    s.get_or_insert_with(HashMap::new).entry(id.to_string()).or_insert_with(|| Arc::new(img));
}

/// A piece's picture, as `Part::paint`'s file names it (`piece:<id>`).
pub fn sheet(file: &str) -> Option<Arc<image::RgbaImage>> {
    let id = file.strip_prefix(PREFIX)?;
    SHEETS.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(id).cloned()
}

// ---------- drafts on this computer ----------

/// Where a player's pieces are kept: `pieces/` in the data folder.
pub fn folder() -> PathBuf {
    crate::settings::data_dir().join("pieces")
}

/// Where pieces fetched from the library are kept: `pieces/library/`, apart
/// from the player's own drafts.
pub fn library_folder() -> PathBuf {
    folder().join("library")
}

/// Keeps a piece the market sent under the id it was asked for, once it's
/// the same file (by hash) and passes the checks.
pub fn keep_library(id: &str, bytes: &[u8]) -> Result<(), String> {
    if id_of(bytes) != id {
        return Err("The market sent a different file than was asked for.".into());
    }
    Piece::from_bytes(bytes).and_then(|p| p.check())?;
    let dir = library_folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{id}.json")), bytes).map_err(|e| e.to_string())?;
    // a miss remembered before the file came
    if let Some(m) = CACHED.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(id);
    }
    Ok(())
}

/// Saves a draft by its id (the same piece is the same file); returns the id.
pub fn save(piece: &Piece) -> std::io::Result<String> {
    let dir = folder();
    std::fs::create_dir_all(&dir)?;
    let bytes = piece.to_bytes();
    let id = id_of(&bytes);
    std::fs::write(dir.join(format!("{id}.json")), bytes)?;
    Ok(id)
}

/// The drafts saved here, newest first, each checked as it's read (a file
/// that fails is left out).
pub fn drafts() -> Vec<(String, Piece)> {
    let Ok(rd) = std::fs::read_dir(folder()) else { return vec![] };
    let mut v: Vec<_> = rd
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let id = path.file_stem()?.to_str()?.to_string();
            let bytes = std::fs::read(&path).ok()?;
            let when = e.metadata().ok()?.modified().ok()?;
            (id_of(&bytes) == id).then_some(())?;
            Some((when, id, Piece::from_bytes(&bytes).ok()?))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, id, p)| (id, p)).collect()
}

static CACHED: RwLock<Option<HashMap<String, Option<Arc<Piece>>>>> = RwLock::new(None);

/// A saved piece by its id, read from `pieces/` once and checked (None for
/// one that's gone or fails the checks).
pub fn cached(id: &str) -> Option<Arc<Piece>> {
    if let Some(p) = CACHED.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(id)) {
        return p.clone();
    }
    let ok = id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit());
    let piece = ok
        .then(|| std::fs::read(folder().join(format!("{id}.json"))).ok().or_else(|| std::fs::read(library_folder().join(format!("{id}.json"))).ok()))
        .flatten()
        .filter(|b| id_of(b) == id)
        .and_then(|b| Piece::from_bytes(&b).ok())
        .map(Arc::new);
    CACHED.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id.to_string(), piece.clone());
    piece
}

