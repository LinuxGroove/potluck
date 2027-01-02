//! Reading a line by the tree, and saying where it went wrong.

use crate::args::{Args, Value, either, first};
use crate::{Env, Gate, Kind, Node, Tree, What, made};

/// What was wrong with a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// There's no such command.
    Unknown,
    /// It ends before it says enough.
    Short,
    /// Something else should be here.
    Wrong,
    /// It should have ended before this.
    TooMuch,
    Nobody(String),
    /// Two or more here have that name.
    Several(usize, String),
    NoItem(String),
    NoBlock(String),
    NoCreature(String),
    /// A command that only goes by itself, inside another.
    Alone(&'static str),
    /// What's wrong with a selector.
    Selector(String),
    /// Not this player's to run, but whoever this lets in.
    NotAllowed(Gate),
    /// The world has cheats off.
    NoCheats,
}

/// Where a line stopped making sense, and what should have been there.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    /// The words and arguments read before it.
    pub node: Vec<&'static str>,
    /// Which part of the line it's about, in bytes.
    pub at: std::ops::Range<usize>,
    /// Each thing that could have been there: its label, and what it is.
    pub expected: Vec<(&'static str, String)>,
    pub got: String,
    pub why: Why,
    /// How the command is typed.
    pub usage: String,
    /// The command it's a try at, if there's one by that name.
    pub name: Option<&'static str>,
    /// Some of what was read, or was refused, isn't for everyone.
    pub gated: bool,
}

impl Failure {
    /// The line with a mark under the part that's wrong, for a console.
    pub fn marked(&self, line: &str) -> String {
        let before = line.get(..self.at.start).unwrap_or(line).chars().count();
        let wide = line.get(self.at.clone()).map_or(0, |s| s.chars().count()).max(1);
        format!("{line}\n{}{} {self}", " ".repeat(before), "^".repeat(wide))
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let wanted = || {
            let mut kinds: Vec<String> = vec![];
            for (_, w) in &self.expected {
                if !kinds.contains(w) {
                    kinds.push(w.clone());
                }
            }
            either(&kinds)
        };
        // an argument says which one it is
        let label = match self.expected.as_slice() {
            [(l, w)] if l != w => format!("{l}: "),
            _ => String::new(),
        };
        let usage = if self.usage.is_empty() { String::new() } else { format!(" {}", self.usage) };
        match &self.why {
            Why::Unknown if self.got.is_empty() => write!(f, "Type a command after the slash. /help lists them."),
            Why::Unknown => write!(f, "There's no /{}. /help lists the commands.", self.got),
            Why::Short => write!(f, "{label}expected {}.{usage}", wanted()),
            Why::Wrong => write!(f, "{label}expected {}, got \"{}\".{usage}", wanted(), self.got),
            Why::TooMuch => write!(f, "\"{}\" is more than it takes.{usage}", self.got),
            Why::Nobody(name) => write!(f, "Nobody called {name} is here."),
            Why::Several(n, name) => write!(f, "{n} players here are called {name}."),
            Why::NoItem(name) => write!(f, "There's no {name} to give."),
            Why::NoBlock(name) => write!(f, "There's no block called {name}."),
            Why::NoCreature(name) => write!(f, "There's no creature called {name} here."),
            Why::Alone(name) => write!(f, "/{name} only goes by itself, not inside another command."),
            Why::Selector(why) => write!(f, "{why}"),
            Why::NotAllowed(Gate::Owner) => write!(f, "Only whoever owns this world can do that."),
            Why::NotAllowed(Gate::Staff) => write!(f, "Only Potluck developers can do that."),
            Why::NotAllowed(_) => write!(f, "Only ops can do that here."),
            Why::NoCheats => write!(f, "Cheats are off in this world."),
        }
    }
}

/// A line that reads as a command.
#[derive(Clone, Debug)]
pub struct Read<R> {
    /// The steps before it, in order, each with its own arguments.
    pub steps: Vec<(R, Args)>,
    pub run: R,
    pub args: Args,
    /// The command's own name, whichever way it was typed.
    pub name: &'static str,
    /// Some of it isn't for everyone.
    pub gated: bool,
}

impl<R: Clone> Tree<R> {
    /// What a line starting with a slash asks for. None when it doesn't
    /// start with one, so it's something to say.
    pub fn read(&self, line: &str, env: &dyn Env) -> Option<Result<Read<R>, Failure>> {
        let start = line.len() - line.trim_start().len();
        line[start..].strip_prefix('/')?;
        let filled = made::fill(line, env);
        let line = filled.as_str();
        let mut reading = Reading { line, env, tree: self, best: None, steps: vec![] };
        let out = reading.go(&self.root, None, start + 1, &mut vec![], &mut Args::default(), false);
        Some(out.ok_or_else(|| reading.best.take().expect("a line that isn't read has a reason")))
    }
}

struct Reading<'a, R> {
    line: &'a str,
    env: &'a dyn Env,
    tree: &'a Tree<R>,
    /// The failure furthest along the line so far.
    best: Option<Failure>,
    /// The steps read so far.
    steps: Vec<(R, Args)>,
}

impl<R: Clone> Reading<'_, R> {
    /// Reads on from `node`, in `command` (none yet where one starts).
    fn go(&mut self, node: &Node<R>, command: Option<&Node<R>>, from: usize, path: &mut Vec<&'static str>, args: &mut Args, gated: bool) -> Option<Read<R>> {
        let mut rest = self.line[from..].trim_start();
        if node.whole {
            // `run /give` is `run give`
            rest = rest.strip_prefix('/').unwrap_or(rest);
        }
        let at = self.line.len() - rest.len();
        if rest.trim_end().is_empty() {
            if let Some(run) = &node.run {
                return Some(Read { steps: self.steps.clone(), run: run.clone(), args: args.clone(), name: path.first().copied().unwrap_or(""), gated });
            }
            let expected = if node.whole { vec![("COMMAND", "a command".to_string())] } else { node.after(self.tree, command).filter(|n| n.offered(self.env)).flat_map(expects).collect() };
            self.fail(path, command, at..at, expected, if path.is_empty() { Why::Unknown } else { Why::Short }, gated);
            return None;
        }
        let tree = self.tree;
        if let (Some(step), Some(c)) = (&node.step, command) {
            // more of the step itself, or else the next one
            if !node.next.is_empty() {
                let done = self.parts(&node.next, command, rest, at, path, args, gated);
                if done.is_some() {
                    return done;
                }
            }
            // what's after it is read with arguments of its own
            self.steps.push((step.clone(), std::mem::take(args)));
            let done = self.parts(&c.next, command, rest, at, path, &mut Args::default(), gated);
            if let Some((_, a)) = self.steps.pop().filter(|_| done.is_none()) {
                *args = a;
            }
            return done;
        }
        if node.whole {
            return self.parts(&tree.root.next, None, rest, at, path, args, gated);
        }
        self.parts(&node.next, command, rest, at, path, args, gated)
    }

    /// Reads `rest`, which starts at `at`, as one of `next`.
    #[allow(clippy::too_many_arguments)]
    fn parts(&mut self, next: &[Node<R>], command: Option<&Node<R>>, rest: &str, at: usize, path: &mut Vec<&'static str>, args: &mut Args, gated: bool) -> Option<Read<R>> {
        let typed = first(rest);
        let span = at..at + typed.len();
        let mut wanted = vec![];
        for n in next {
            let command = command.or(Some(n));
            // the ways this part of the line can be read as `n`
            let ways = match &n.what {
                What::Word(w, others) => {
                    let t = typed.to_lowercase();
                    if *w == t || others.contains(&t.as_str()) { Ok(vec![(None, typed.len())]) } else { Err(Why::Wrong) }
                }
                What::Arg(l, kind) => made::read(kind, rest, n.run.is_some(), self.env).map(|v| v.into_iter().map(|(v, len)| (Some((*l, v)), len)).collect()),
            };
            let ways = match ways {
                Ok(w) => w,
                Err(Why::Wrong) => {
                    if n.offered(self.env) {
                        wanted.extend(expects(n));
                    }
                    continue;
                }
                Err(why) => {
                    // whoever may not use it hears that, not who's here
                    let why = if self.env.may(n.gate) { why } else { Why::NotAllowed(n.gate) };
                    self.fail(path, command, span.clone(), expects(n), why, gated || n.gated());
                    continue;
                }
            };
            if n.alone && !path.is_empty() {
                self.fail(path, command, span.clone(), vec![], Why::Alone(n.label()), gated);
                continue;
            }
            if n.cheat && !self.env.cheats() {
                self.fail(path, command, span.clone(), vec![], Why::NoCheats, gated || n.gated());
                self.named(path, n);
                continue;
            }
            if !self.env.may(n.gate) {
                self.fail(path, command, span.clone(), vec![], Why::NotAllowed(n.gate), gated || n.gated());
                self.named(path, n);
                continue;
            }
            for (value, len) in ways {
                path.push(n.label());
                let kept = value.is_some();
                let asks = matches!(value, Some((_, Value::Select(_))));
                args.0.extend(value);
                let done = self.go(n, command, at + len, path, args, gated || asks || n.gate != Gate::Everyone);
                if done.is_some() {
                    return done;
                }
                path.pop();
                if kept {
                    args.0.pop();
                }
            }
        }
        let why = if command.is_none() {
            Why::Unknown
        } else if next.iter().all(|n| !n.offered(self.env)) {
            Why::TooMuch
        } else {
            Why::Wrong
        };
        if !wanted.is_empty() || why == Why::TooMuch {
            self.fail(path, command, span, wanted, why, gated);
        }
        None
    }

    /// A command refused at its own word is still that command.
    fn named(&mut self, path: &[&'static str], n: &Node<R>) {
        if let Some(b) = self.best.as_mut().filter(|_| path.is_empty()) {
            b.name = Some(n.label());
        }
    }

    /// Keeps the failure that got furthest. Of two as far along, one that
    /// says what's wrong with a name beats "something else goes here", and
    /// two of those say both.
    #[allow(clippy::too_many_arguments)]
    fn fail(&mut self, path: &[&'static str], command: Option<&Node<R>>, at: std::ops::Range<usize>, expected: Vec<(&'static str, String)>, why: Why, gated: bool) {
        let loose = |w: &Why| matches!(w, Why::Wrong | Why::TooMuch | Why::Short | Why::Unknown);
        if let Some(b) = &mut self.best {
            if b.at.start > at.start || b.at.start == at.start && loose(&why) && !loose(&b.why) {
                return;
            }
            if b.at.start == at.start && b.why == why && why == Why::Wrong {
                b.expected.extend(expected);
                return;
            }
            // the first thing a name got wrong is what's said
            if b.at.start == at.start && !loose(&b.why) {
                return;
            }
        }
        let got = self.line[at.clone()].chars().take(20).collect();
        let usage = command.and_then(|n| self.tree.usage(n.label(), self.env)).unwrap_or_default();
        self.best = Some(Failure { node: path.to_vec(), at, expected, got, why, usage, name: path.first().copied(), gated });
    }
}

/// What `n` would be, one entry for each word it could be.
fn expects<R>(n: &Node<R>) -> Vec<(&'static str, String)> {
    match &n.what {
        What::Word(w, _) => vec![(w, w.to_string())],
        What::Arg(_, Kind::Choice(all)) => all.iter().map(|(w, _)| (*w, w.to_string())).collect(),
        What::Arg(l, k) => vec![(l, k.expects())],
    }
}
