//! What could come next in a line being typed, and what Tab does with it.

use crate::args::first;
use crate::{Env, Kind, Node, Tree, What};

/// What could come at the end of `line`, a command being typed: where the
/// part being typed starts, and what it could be there.
pub fn candidates<R>(tree: &Tree<R>, line: &str, env: &dyn Env) -> (usize, Vec<String>) {
    let Some(rest) = line.strip_prefix('/') else { return (0, vec![]) };
    if !rest.contains(char::is_whitespace) {
        // the command itself, with its slash
        let t = rest.to_lowercase();
        let mut v: Vec<String> = tree.root.next.iter().filter(|n| n.offered(env) && n.label().starts_with(&t)).map(|n| format!("/{}", n.label())).collect();
        v.sort();
        return (0, v);
    }
    let mut best = (0, vec![]);
    walk(tree, &tree.root, None, line, 1, env, &mut best);
    if best.0 == 0 { (line.len(), vec![]) } else { best }
}

fn walk<R>(tree: &Tree<R>, node: &Node<R>, command: Option<&Node<R>>, line: &str, from: usize, env: &dyn Env, best: &mut (usize, Vec<String>)) {
    let mut rest = line[from..].trim_start();
    let command = if node.whole { None } else { command };
    if node.whole {
        rest = rest.strip_prefix('/').unwrap_or(rest);
    }
    let at = line.len() - rest.len();
    for n in node.after(tree, command).filter(|n| n.offered(env) && !(node.whole && n.alone)) {
        let command = command.or(Some(n));
        let (offers, fits) = match &n.what {
            What::Word(w, _) => (if !rest.contains(char::is_whitespace) && w.starts_with(&rest.to_lowercase()) { vec![w.to_string()] } else { vec![] }, false),
            What::Arg(_, Kind::Filters(all)) => {
                // the last word of them is the one being typed
                let word = rest.rfind(char::is_whitespace).map_or(rest, |i| rest[i..].trim_start());
                let at = line.len() - word.len();
                let used = |w: &str| rest[..rest.len() - word.len()].split_whitespace().any(|t| t.split('=').next() == Some(w));
                let offers: Vec<String> = all.iter().filter(|(w, _)| w.starts_with(&word.to_lowercase()) && !used(w)).map(|(w, takes)| if *takes { format!("{w}=") } else { w.to_string() }).collect();
                if at >= best.0 && (!offers.is_empty() || rest.is_empty()) {
                    *best = (at, offers);
                }
                continue;
            }
            What::Arg(_, k) => (k.offers(rest, env), matches!(k, Kind::Text | Kind::Json)),
        };
        // only as far along as this is the part being typed
        if !offers.is_empty() || fits || rest.is_empty() {
            if at > best.0 {
                *best = (at, offers);
            } else if at == best.0 {
                best.1.extend(offers.into_iter().filter(|o| !best.1.contains(o)).collect::<Vec<_>>());
            }
        }
        if rest.is_empty() {
            continue;
        }
        let ways: Vec<usize> = match &n.what {
            What::Word(w, others) => {
                let t = first(rest).to_lowercase();
                if *w == t || others.contains(&t.as_str()) { vec![t.len()] } else { vec![] }
            }
            What::Arg(_, k) => k.read(rest, n.run.is_some(), env).map(|v| v.into_iter().map(|(_, len)| len).collect()).unwrap_or_default(),
        };
        for len in ways {
            // read, and a space after it: on to what follows
            if rest[len..].starts_with(char::is_whitespace) {
                if !n.whole && n.after(tree, command).all(|m| !m.offered(env)) && rest[len..].trim().is_empty() && line.len() > best.0 {
                    *best = (line.len(), vec![]);
                }
                walk(tree, n, command, line, at + len, env, best);
            }
        }
    }
}

/// What Tab does in the chat field.
#[derive(Debug, PartialEq)]
pub enum Tab {
    /// The field says this now: a word finished, or as far as the options agree.
    Text(String),
    /// There's a choice: a selector lists the options.
    Pick,
    /// Nothing to complete here.
    Nothing,
}

/// Tab on `line`: finishes the word when one option fits, goes as far as
/// they agree, and otherwise says to show the options.
pub fn tab<R>(tree: &Tree<R>, line: &str, env: &dyn Env) -> Tab {
    tab_from(line, candidates(tree, line, env))
}

/// The same, with what could come there found already.
pub fn tab_from(line: &str, (start, options): (usize, Vec<String>)) -> Tab {
    match options.len() {
        0 => Tab::Nothing,
        1 => Tab::Text(format!("{}{}", &line[..start], ended(&options[0]))),
        _ => {
            let lead: Vec<char> = options[0].chars().collect();
            let mut len = lead.len();
            for o in &options[1..] {
                len = len.min(lead.iter().zip(o.chars()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count());
            }
            if len > line[start..].chars().count() { Tab::Text(format!("{}{}", &line[..start], lead[..len].iter().collect::<String>())) } else { Tab::Pick }
        }
    }
}

/// `line` with the option picked from the selector put in.
pub fn picked<R>(tree: &Tree<R>, line: &str, env: &dyn Env, choice: &str) -> String {
    picked_from(line, candidates(tree, line, env).0, choice)
}

/// The same, with where the part being typed starts found already.
pub fn picked_from(line: &str, start: usize, choice: &str) -> String {
    format!("{}{}", &line[..start], ended(choice))
}

/// A word finished, with the space after it; `by=` still wants its value,
/// and a selector its `]`.
fn ended(word: &str) -> String {
    if word.ends_with('=') || word.starts_with('@') && word.contains('[') && !word.ends_with(']') { word.to_string() } else { format!("{word} ") }
}
