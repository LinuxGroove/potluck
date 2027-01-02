//! Paths into stored data: `kills`, `team.red[0].name`.

use crate::select::is_label;

/// How deep data goes.
pub const DEEP: usize = 16;

/// One step into data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Into {
    Key(String),
    /// From the start, or from the end when under 0.
    At(i32),
}

/// Whether data can keep something under this name: every one can be written
/// in a path.
pub fn is_key(s: &str) -> bool {
    is_label(s) && !s.contains('.')
}

/// A path, or None when it isn't one. "" is all of it.
pub fn read(s: &str) -> Option<Vec<Into>> {
    let mut out = vec![];
    if s.is_empty() {
        return Some(out);
    }
    for part in s.split('.') {
        let (key, mut rest) = part.split_at(part.find('[').unwrap_or(part.len()));
        if !is_key(key) {
            return None;
        }
        out.push(Into::Key(key.to_string()));
        while !rest.is_empty() {
            let (n, after) = rest.strip_prefix('[')?.split_once(']')?;
            out.push(Into::At(n.parse().ok()?));
            rest = after;
        }
    }
    (out.len() <= DEEP).then_some(out)
}

/// A path as it's typed.
pub fn write(path: &[Into]) -> String {
    let mut out = String::new();
    for p in path {
        match p {
            Into::Key(k) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out += k;
            }
            Into::At(n) => out += &format!("[{n}]"),
        }
    }
    out
}

/// The name of something kept (a tag, a team, an objective, what's stored):
/// a word, or a creation's id, a `:` and one.
pub fn is_storage(s: &str) -> bool {
    let (a, b) = s.split_once(':').unwrap_or((s, "x"));
    is_label(a) && is_label(b)
}

/// The name of a function: its file's, or whose it is, a `:` and that.
pub fn is_function(s: &str) -> bool {
    let (a, b) = s.split_once(':').unwrap_or(("x", s));
    let fine = |w: &str| !w.is_empty() && w.len() <= 64 && w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    fine(a) && fine(b)
}
