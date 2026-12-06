//! Type checking creations, as `check.rs` does it, but with nothing to check:
//! the browser build runs no creations, so there are no hints.

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::creations::{Creation, Library};

/// One thing the checker is sure is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    pub file: String,
    /// Counted from 1.
    pub line: u32,
    pub text: String,
}

impl std::fmt::Display for Hint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} line {}: {}", self.file, self.line, self.text)
    }
}

/// Never any.
pub fn check(_creation: &Creation) -> Vec<Hint> {
    Vec::new()
}

#[derive(Resource, Default)]
pub struct Hints {
    pub by: BTreeMap<String, (u64, Vec<Hint>)>,
}

impl Hints {
    pub fn of(&self, _c: &Creation) -> Option<&[Hint]> {
        Some(&[])
    }
}

pub fn files_hash(_c: &Creation) -> u64 {
    0
}

pub fn keep_checking(_lib: Res<Library>, _hints: ResMut<Hints>) {}
