//! Potluck's words are US English: colors, not colours. This reads the text
//! players see (strings in the game's code, creations' code and comments,
//! their potluck.toml, the docs and the website) and fails on common British
//! spellings, with where each one is and what to write instead.
//!
//! Code names stay as they are: a word joined to `_` or `.`, a key before `=`,
//! a string that's one of `CODE_NAMES` (a JSON key or a column), SQL, and
//! anything in backticks or `<code>`. Those are saved in worlds or
//! creations (`behaviours`, `licence`), so changing them would break things.
//! Put `spelling-ok` on a line to let it through.
//!
//! `POTLUCK_SPELLING=fix cargo test -p potluck --test us_english` changes
//! them in place.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// British spellings and their US ones. `Word` matches the whole word;
/// `Stem` the start of a word, whatever follows (colourful, neighbourhood);
/// `Ise` the start of a word followed by e, ed, es, ing, ation or er.
#[derive(Clone, Copy, PartialEq)]
enum Tail {
    Word,
    Stem,
    Ise,
}
use Tail::*;

const WORDS: &[(&str, &str, Tail)] = &[
    ("colour", "color", Stem),
    ("armour", "armor", Stem),
    ("grey", "gray", Stem),
    ("favour", "favor", Stem),
    ("behaviour", "behavior", Stem),
    ("neighbour", "neighbor", Stem),
    ("honour", "honor", Stem),
    ("flavour", "flavor", Stem),
    ("harbour", "harbor", Stem),
    ("odour", "odor", Stem),
    ("rumour", "rumor", Stem),
    ("vapour", "vapor", Stem),
    ("labour", "labor", Stem),
    ("vigour", "vigor", Stem),
    ("rigour", "rigor", Stem),
    ("humour", "humor", Stem),
    ("parlour", "parlor", Stem),
    ("saviour", "savior", Stem),
    ("endeavour", "endeavor", Stem),
    ("splendour", "splendor", Stem),
    ("clamour", "clamor", Stem),
    ("licence", "license", Stem),
    ("catalogue", "catalog", Stem),
    ("dialogue", "dialog", Word),
    ("mould", "mold", Stem),
    ("smoulder", "smolder", Stem),
    ("moult", "molt", Stem),
    ("plough", "plow", Stem),
    ("jewellery", "jewelry", Word),
    ("woollen", "woolen", Word),
    ("marvellous", "marvelous", Word),
    ("aluminium", "aluminum", Word),
    ("sulphur", "sulfur", Stem),
    ("aeroplane", "airplane", Stem),
    ("artefact", "artifact", Stem),
    ("pyjama", "pajama", Stem),
    ("cheque", "check", Word),
    ("cheques", "checks", Word),
    ("draught", "draft", Stem),
    ("programme", "program", Word),
    ("programmes", "programs", Word),
    ("cosy", "cozy", Word),
    ("cosier", "cozier", Word),
    ("cosiest", "coziest", Word),
    ("mum", "mom", Word),
    ("mums", "moms", Word),
    ("whilst", "while", Word),
    ("amongst", "among", Word),
    ("learnt", "learned", Word),
    ("spelt", "spelled", Word),
    ("misspelt", "misspelled", Word),
    ("dreamt", "dreamed", Word),
    ("tyre", "tire", Word),
    ("tyres", "tires", Word),
    ("kerb", "curb", Word),
    ("kerbs", "curbs", Word),
    ("storey", "story", Word),
    ("storeys", "stories", Word),
    ("defence", "defense", Word),
    ("offence", "offense", Word),
    ("pretence", "pretense", Word),
    ("practise", "practice", Word),
    ("practised", "practiced", Word),
    ("practising", "practicing", Word),
    ("analyse", "analyze", Word),
    ("analysed", "analyzed", Word),
    ("analysing", "analyzing", Word),
    ("paralyse", "paralyze", Word),
    ("paralysed", "paralyzed", Word),
    ("centre", "center", Word),
    ("centres", "centers", Word),
    ("centred", "centered", Word),
    ("centring", "centering", Word),
    ("metre", "meter", Word),
    ("metres", "meters", Word),
    ("kilometre", "kilometer", Word),
    ("kilometres", "kilometers", Word),
    ("centimetre", "centimeter", Word),
    ("centimetres", "centimeters", Word),
    ("millimetre", "millimeter", Word),
    ("millimetres", "millimeters", Word),
    ("fibre", "fiber", Word),
    ("fibres", "fibers", Word),
    ("theatre", "theater", Word),
    ("theatres", "theaters", Word),
    ("litre", "liter", Word),
    ("litres", "liters", Word),
    ("sabre", "saber", Word),
    ("sombre", "somber", Word),
    ("meagre", "meager", Word),
    ("spectre", "specter", Word),
    ("lustre", "luster", Word),
    ("calibre", "caliber", Word),
    ("manoeuvre", "maneuver", Stem),
    ("cancelled", "canceled", Word),
    ("cancelling", "canceling", Word),
    ("travelled", "traveled", Word),
    ("travelling", "traveling", Word),
    ("traveller", "traveler", Word),
    ("travellers", "travelers", Word),
    ("modelled", "modeled", Word),
    ("modelling", "modeling", Word),
    ("labelled", "labeled", Word),
    ("labelling", "labeling", Word),
    ("levelled", "leveled", Word),
    ("levelling", "leveling", Word),
    ("fuelled", "fueled", Word),
    ("signalled", "signaled", Word),
    ("signalling", "signaling", Word),
    ("tunnelled", "tunneled", Word),
    ("tunnelling", "tunneling", Word),
    ("channelled", "channeled", Word),
    ("totalled", "totaled", Word),
    ("dialled", "dialed", Word),
    ("dialling", "dialing", Word),
    ("jewelled", "jeweled", Word),
    ("enrol", "enroll", Word),
    ("fulfil", "fulfill", Word),
    ("skilful", "skillful", Word),
    ("wilful", "willful", Word),
    ("instalment", "installment", Word),
    ("judgement", "judgment", Word),
    ("ageing", "aging", Word),
    ("realise", "realize", Word),
    ("realised", "realized", Word),
    ("realises", "realizes", Word),
    ("realising", "realizing", Word),
    ("organis", "organiz", Ise),
    ("recognis", "recogniz", Ise),
    ("apologis", "apologiz", Ise),
    ("customis", "customiz", Ise),
    ("personalis", "personaliz", Ise),
    ("initialis", "initializ", Ise),
    ("normalis", "normaliz", Ise),
    ("minimis", "minimiz", Ise),
    ("maximis", "maximiz", Ise),
    ("prioritis", "prioritiz", Ise),
    ("visualis", "visualiz", Ise),
    ("synchronis", "synchroniz", Ise),
    ("optimis", "optimiz", Ise),
    ("stylis", "styliz", Ise),
    ("quantis", "quantiz", Ise),
    ("finalis", "finaliz", Ise),
    ("summaris", "summariz", Ise),
    ("categoris", "categoriz", Ise),
    ("memoris", "memoriz", Ise),
    ("authoris", "authoriz", Ise),
    ("utilis", "utiliz", Ise),
    ("standardis", "standardiz", Ise),
    ("randomis", "randomiz", Ise),
    ("serialis", "serializ", Ise),
    ("sanitis", "sanitiz", Ise),
    ("criticis", "criticiz", Ise),
    ("emphasis", "emphasiz", Ise),
    ("specialis", "specializ", Ise),
    ("localis", "localiz", Ise),
    ("harmonis", "harmoniz", Ise),
    ("fertilis", "fertiliz", Ise),
    ("vandalis", "vandaliz", Ise),
    ("sympathis", "sympathiz", Ise),
    ("familiaris", "familiariz", Ise),
    ("characteris", "characteriz", Ise),
    ("capitalis", "capitaliz", Ise),
    ("materialis", "materializ", Ise),
    ("legalis", "legaliz", Ise),
];

const ISE_TAILS: &[&str] = &["e", "ed", "es", "ing", "ation", "ations", "er", "ers"];

/// How a file's text is found.
#[derive(Clone, Copy)]
enum Lang {
    /// String literals only: comments are for us, not players.
    Rust,
    /// Strings and comments: players read creations' code in Look inside.
    Luau,
    /// Strings and comments.
    Toml,
    /// String literals only (the website's generator).
    Python,
    /// String literals only.
    Js,
    /// Everything but code spans and blocks.
    Markdown,
    /// Everything but `<code>`, `<pre>`, `<script>` and `<style>`.
    Html,
}

impl Lang {
    /// Whether its text is strings in code rather than prose.
    fn quoted(self) -> bool {
        !matches!(self, Lang::Markdown | Lang::Html)
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The files to read, and how.
fn files(root: &Path) -> Vec<(PathBuf, Lang)> {
    let mut out = Vec::new();
    let mut walk = |dir: &str, pick: &dyn Fn(&Path) -> Option<Lang>| {
        let mut stack = vec![root.join(dir)];
        while let Some(d) = stack.pop() {
            let Ok(entries) = fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if !p.ends_with("static/fonts") {
                        stack.push(p);
                    }
                } else if let Some(lang) = pick(&p) {
                    out.push((p, lang));
                }
            }
        }
    };
    let ext = |p: &Path| p.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
    walk("crates", &|p| match ext(p).as_str() {
        "rs" => Some(Lang::Rust),
        "js" => Some(Lang::Js),
        "html" => Some(Lang::Html),
        _ => None,
    });
    walk("creations", &|p| match ext(p).as_str() {
        "luau" => Some(Lang::Luau),
        "toml" => Some(Lang::Toml),
        "md" => Some(Lang::Markdown),
        _ => None,
    });
    walk("docs", &|p| (ext(p) == "md").then_some(Lang::Markdown));
    walk("site", &|p| match ext(p).as_str() {
        "md" => Some(Lang::Markdown),
        "html" => Some(Lang::Html),
        "js" => Some(Lang::Js),
        _ => None,
    });
    walk("tools/sitelib", &|p| (ext(p) == "py").then_some(Lang::Python));
    out.push((root.join("tools/website.py"), Lang::Python));
    out.push((root.join("README.md"), Lang::Markdown));
    out.push((root.join("packaging/server.toml"), Lang::Toml));
    out.push((root.join("deploy/market/share.toml"), Lang::Toml));
    // this file's own examples are British on purpose
    out.retain(|(p, _)| !p.components().any(|c| c.as_os_str() == "target") && !p.ends_with("tests/us_english.rs"));
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The byte ranges of `src` that players read.
fn spans(src: &str, lang: Lang) -> Vec<(usize, usize)> {
    match lang {
        Lang::Rust => rust_strings(src),
        Lang::Luau => luau_text(src),
        Lang::Toml => toml_text(src),
        Lang::Python => python_strings(src),
        Lang::Js => js_strings(src),
        Lang::Markdown => markdown_text(src),
        Lang::Html => html_text(src),
    }
}

fn ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Where a quoted string that opens at `i` (on `q`) ends, past its closing quote.
fn quoted(b: &[u8], i: usize, q: u8, escapes: bool) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        if escapes && b[j] == b'\\' {
            j += 2;
            continue;
        }
        if b[j] == q {
            return j + 1;
        }
        j += 1;
    }
    b.len()
}

fn find(b: &[u8], from: usize, what: &[u8]) -> usize {
    b[from.min(b.len())..].windows(what.len()).position(|w| w == what).map_or(b.len(), |p| from + p)
}

fn rust_strings(src: &str) -> Vec<(usize, usize)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let prev_ident = i > 0 && ident(b[i - 1]);
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            i = find(b, i, b"\n");
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let mut depth = 0;
            while i < b.len() {
                if b[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if b[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if !prev_ident && (c == b'r' || (c == b'b' && b.get(i + 1) == Some(&b'r'))) {
            let mut j = i + if c == b'b' { 2 } else { 1 };
            let mut hashes = 0;
            while b.get(j) == Some(&b'#') {
                hashes += 1;
                j += 1;
            }
            if b.get(j) == Some(&b'"') {
                let close: Vec<u8> = std::iter::once(b'"').chain(std::iter::repeat_n(b'#', hashes)).collect();
                let end = find(b, j + 1, &close);
                out.push((j + 1, end));
                i = end + close.len();
            } else {
                i += 1;
            }
        } else if c == b'"' {
            let end = quoted(b, i, b'"', true);
            out.push((i + 1, end.saturating_sub(1).max(i + 1)));
            i = end;
        } else if c == b'\'' {
            // a char literal ('x', '\n', '"') or a lifetime ('a)
            if b.get(i + 1) == Some(&b'\\') {
                i = quoted(b, i, b'\'', true);
            } else {
                let next = src[i + 1..].chars().next().map_or(1, |ch| ch.len_utf8());
                if b.get(i + 1 + next) == Some(&b'\'') {
                    i += 2 + next;
                } else {
                    i += 1;
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

/// The length of a Luau long bracket (`[[`, `[==[`) at `i`, and its level.
fn long_bracket(b: &[u8], i: usize) -> Option<(usize, usize)> {
    if b.get(i) != Some(&b'[') {
        return None;
    }
    let mut j = i + 1;
    while b.get(j) == Some(&b'=') {
        j += 1;
    }
    (b.get(j) == Some(&b'[')).then_some((j + 1 - i, j - i - 1))
}

fn luau_text(src: &str) -> Vec<(usize, usize)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let long = |i: usize, out: &mut Vec<(usize, usize)>| -> Option<usize> {
            let (len, level) = long_bracket(b, i)?;
            let close: Vec<u8> = std::iter::once(b']').chain(std::iter::repeat_n(b'=', level)).chain(std::iter::once(b']')).collect();
            let end = find(b, i + len, &close);
            out.push((i + len, end));
            Some(end + close.len())
        };
        if b[i..].starts_with(b"--") {
            if let Some(next) = long(i + 2, &mut out) {
                i = next;
            } else {
                let end = find(b, i, b"\n");
                out.push((i + 2, end));
                i = end;
            }
        } else if c == b'"' || c == b'\'' || c == b'`' {
            let end = quoted(b, i, c, true);
            out.push((i + 1, end.saturating_sub(1).max(i + 1)));
            i = end;
        } else if let Some(next) = long(i, &mut out) {
            i = next;
        } else {
            i += 1;
        }
    }
    out
}

fn toml_text(src: &str) -> Vec<(usize, usize)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'#' {
            let end = find(b, i, b"\n");
            out.push((i + 1, end));
            i = end;
        } else if b[i..].starts_with(b"\"\"\"") || b[i..].starts_with(b"'''") {
            let end = find(b, i + 3, &b[i..i + 3]);
            out.push((i + 3, end));
            i = end + 3;
        } else if c == b'"' || c == b'\'' {
            let end = quoted(b, i, c, c == b'"');
            out.push((i + 1, end.saturating_sub(1).max(i + 1)));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

fn python_strings(src: &str) -> Vec<(usize, usize)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'#' {
            i = find(b, i, b"\n");
        } else if b[i..].starts_with(b"\"\"\"") || b[i..].starts_with(b"'''") {
            let end = find(b, i + 3, &b[i..i + 3]);
            out.push((i + 3, end));
            i = end + 3;
        } else if c == b'"' || c == b'\'' {
            let end = quoted(b, i, c, true);
            out.push((i + 1, end.saturating_sub(1).max(i + 1)));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

fn js_strings(src: &str) -> Vec<(usize, usize)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if b[i..].starts_with(b"//") {
            i = find(b, i, b"\n");
        } else if b[i..].starts_with(b"/*") {
            i = find(b, i, b"*/") + 2;
        } else if c == b'"' || c == b'\'' || c == b'`' {
            let end = quoted(b, i, c, true);
            out.push((i + 1, end.saturating_sub(1).max(i + 1)));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// Everything in `src` but the ranges `skip` gives, in order.
fn except(len: usize, mut skip: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    skip.sort();
    let mut out = Vec::new();
    let mut at = 0;
    for (a, z) in skip {
        if a > at {
            out.push((at, a));
        }
        at = at.max(z);
    }
    if at < len {
        out.push((at, len));
    }
    out
}

fn markdown_text(src: &str) -> Vec<(usize, usize)> {
    let b = src.as_bytes();
    let mut skip = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"```") {
            let end = find(b, i + 3, b"```");
            skip.push((i, end + 3));
            i = end + 3;
        } else if b[i] == b'`' {
            let end = find(b, i + 1, b"`");
            skip.push((i, end + 1));
            i = end + 1;
        } else if b[i..].starts_with(b"](") {
            let end = find(b, i, b")");
            skip.push((i, end));
            i = end;
        } else {
            i += 1;
        }
    }
    skip.extend(html_skips(b));
    except(b.len(), skip)
}

/// `<code>`, `<pre>`, `<script>` and `<style>` elements, and tags' class names.
fn html_skips(b: &[u8]) -> Vec<(usize, usize)> {
    let mut skip = Vec::new();
    for tag in ["code", "pre", "script", "style"] {
        let open = format!("<{tag}");
        let close = format!("</{tag}>");
        let mut i = 0;
        loop {
            let a = find(b, i, open.as_bytes());
            if a >= b.len() {
                break;
            }
            let z = find(b, a, close.as_bytes()) + close.len();
            skip.push((a, z.min(b.len())));
            i = z;
        }
    }
    for attr in ["class=\"", "id=\"", "href=\"", "src=\""] {
        let mut i = 0;
        loop {
            let a = find(b, i, attr.as_bytes());
            if a >= b.len() {
                break;
            }
            let z = find(b, a + attr.len(), b"\"");
            skip.push((a, z));
            i = z;
        }
    }
    skip
}

fn html_text(src: &str) -> Vec<(usize, usize)> {
    except(src.len(), html_skips(src.as_bytes()))
}

/// British names in code that stay: keys creations, saves and the market's
/// API already use. Add one only when it's a key, never for words players read.
const CODE_NAMES: &[&str] = &["behaviours", "licence", "favourites"];

/// Whether a span is code rather than words: one of `CODE_NAMES`, or SQL.
fn code_span(text: &str) -> bool {
    let t = text.trim();
    let sql = ["SELECT ", "INSERT ", "UPDATE ", "DELETE ", "CREATE ", "ALTER ", "WITH ", "PRAGMA "].iter().any(|k| t.starts_with(k));
    CODE_NAMES.contains(&t) || sql
}

/// A British word found: where, what, and what to write.
struct Found {
    at: usize,
    len: usize,
    was: String,
    us: String,
}

fn cased(like: &str, us: &str) -> String {
    if like.len() > 1 && like.bytes().all(|c| !c.is_ascii_lowercase()) {
        us.to_uppercase()
    } else if like.as_bytes()[0].is_ascii_uppercase() {
        let mut s = us.to_string();
        s[..1].make_ascii_uppercase();
        s
    } else {
        us.to_string()
    }
}

/// British words in `src[a..z]`, leaving out code names. `quoted` is for
/// strings in code, which may be one lowercase key.
fn british(src: &str, a: usize, z: usize, quoted: bool, out: &mut Vec<Found>) {
    let text = &src[a..z];
    if quoted && code_span(text) {
        return;
    }
    let b = src.as_bytes();
    let lower = text.to_ascii_lowercase();
    let lb = lower.as_bytes();
    let mut i = 0;
    while i < lb.len() {
        // the start of a word: not after a letter, digit or `_` (but `\n` counts as a break)
        let starts = lb[i].is_ascii_alphabetic()
            && (i == 0 || !ident(lb[i - 1]) || (i >= 2 && lb[i - 2] == b'\\' && matches!(lb[i - 1], b'n' | b't' | b'r')));
        if !starts {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < lb.len() && lb[end].is_ascii_alphabetic() {
            end += 1;
        }
        let word = &lower[i..end];
        for &(gb, us, tail) in WORDS {
            let hit = match tail {
                Word => word == gb,
                Stem => word.starts_with(gb),
                Ise => word.strip_prefix(gb).is_some_and(|t| ISE_TAILS.contains(&t)),
            };
            if !hit {
                continue;
            }
            let at = a + i;
            let after = a + end;
            // only what's inside the span counts: its own quotes don't
            let before = if at > a { b[at - 1] } else { b' ' };
            let next = if after < z { b[after] } else { b' ' };
            let rest = src[after..z].trim_start_matches(' ');
            let dotted = next == b'.' && src[after + 1..z].starts_with(|c: char| c.is_ascii_alphanumeric());
            let named = matches!(before, b'_' | b'.' | b'#' | b'$' | b'@' | b'/' | b'[')
                || matches!(next, b'_' | b'(' | b'[' | b'/')
                || dotted
                || next.is_ascii_digit()
                || (rest.starts_with('=') && !rest.starts_with("=="))
                || (matches!(before, b'"' | b'\'' | b'`') && matches!(next, b'"' | b'\'' | b'`' | b'\\'))
                || (before == b'"' && at >= a + 2 && b[at - 2] == b'\\');
            if !named {
                let was = &text[i..end];
                let us_word = format!("{us}{}", &word[gb.len()..]);
                out.push(Found { at, len: end - i, was: was.to_string(), us: cased(was, &us_word) });
            }
            break;
        }
        i = end;
    }
}

#[test]
fn players_read_us_english() {
    let root = root();
    let fix = std::env::var("POTLUCK_SPELLING").is_ok_and(|v| v == "fix");
    let mut report = String::new();
    let mut count = 0;
    for (path, lang) in files(&root) {
        let Ok(src) = fs::read_to_string(&path) else { continue };
        let mut found = Vec::new();
        for (a, z) in spans(&src, lang) {
            if a < z && z <= src.len() {
                british(&src, a, z, lang.quoted(), &mut found);
            }
        }
        let line_of = |at: usize| src[..at].matches('\n').count() + 1;
        let line_text = |at: usize| {
            let s = src[..at].rfind('\n').map_or(0, |p| p + 1);
            let e = src[at..].find('\n').map_or(src.len(), |p| at + p);
            &src[s..e]
        };
        found.retain(|f| !line_text(f.at).contains("spelling-ok"));
        found.sort_by_key(|f| f.at);
        found.dedup_by_key(|f| f.at);
        if found.is_empty() {
            continue;
        }
        let rel = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
        for f in &found {
            count += 1;
            let _ = writeln!(report, "{rel}:{}: {} -> {}", line_of(f.at), f.was, f.us);
        }
        if fix {
            let mut fixed = src.clone();
            for f in found.iter().rev() {
                fixed.replace_range(f.at..f.at + f.len, &f.us);
            }
            fs::write(&path, fixed).unwrap();
        }
    }
    if fix && count > 0 {
        println!("changed {count} words:\n{report}");
        return;
    }
    assert!(
        count == 0,
        "{count} British spellings in what players read (POTLUCK_SPELLING=fix cargo test -p potluck --test us_english changes them; `spelling-ok` on a line lets it through):\n{report}"
    );
}

#[test]
fn finds_british_but_not_code_names() {
    let found = |src: &str, lang: Lang| {
        let mut out = Vec::new();
        for (a, z) in spans(src, lang) {
            british(src, a, z, lang.quoted(), &mut out);
        }
        out.into_iter().map(|f| format!("{}>{}", f.was, f.us)).collect::<Vec<_>>()
    };
    assert_eq!(found(r#"let a = "Hair colour"; // colour"#, Lang::Rust), ["colour>color"]);
    assert_eq!(found(r#"x("Grey", "licence", "c.licence, name", "{c.licence}")"#, Lang::Rust), ["Grey>Gray"]);
    assert_eq!(found(r#"q("SELECT licence FROM creations"); '"'; "Centred""#, Lang::Rust), ["Centred>Centered"]);
    assert_eq!(found(r##"r#"behaviours = { wander = true }"#; "the neighbourhood""##, Lang::Rust), ["neighbourhood>neighborhood"]);
    assert_eq!(found("-- favourite colours\nlocal mum = knobs.colour\nlabel = \"Coat colour\"", Lang::Luau), ["favourite>favorite", "colours>colors", "colour>color"]);
    assert_eq!(found("licence = \"CC-BY-4.0\" # the licence\nabout = \"It's organised\"", Lang::Toml), ["licence>license", "organised>organized"]);
    assert_eq!(found("Behaviours: `behaviours = {}` and ```\ncolour\n``` <code>grey</code> grey", Lang::Markdown), ["Behaviours>Behaviors", "grey>gray"]);
    assert_eq!(found("<p class=\"colour\">Its colour</p>", Lang::Html), ["colour>color"]);
    assert_eq!(found("\"realism, a specialist and capitalism\"", Lang::Rust), Vec::<String>::new());
}
