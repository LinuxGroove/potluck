//! How commands are read (docs/commands-plan.md, section 4): one tree of
//! words and typed arguments. Reading a line, saying where it went wrong,
//! what could come next, `/help` and who may run what all come from it, so
//! none of them can say something else than the others.
//!
//! Nothing here knows about the game: what's in the world (who's here, what
//! items there are, what this player may do) comes through [`Env`], and what
//! a finished line does is whatever `R` the tree was made with. The market
//! can read creations' command lines with the same code.

mod args;
pub mod functions;
pub mod made;
mod read;
mod select;
mod suggest;
pub mod path;

pub use args::{Args, Coord, Kind, Value, ticks};
pub use read::{Failure, Read, Why};
pub use select::{Base, Is, PLAYER, Range, Selector, Sort, Whole, plain};
pub use suggest::{Tab, candidates, picked, picked_from, tab, tab_from};

/// Who may use a part of the tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gate {
    /// Everyone.
    #[default]
    Everyone,
    /// Its ops, and whoever made a creation that runs here, for what's
    /// that creation's.
    Maker,
    /// Whoever runs this world: its ops.
    World,
    /// The one whose world it is.
    Owner,
    /// A Potluck developer, by the market's word.
    Staff,
}

/// What reading a line needs to know of the world it's typed in.
pub trait Env {
    fn may(&self, gate: Gate) -> bool;
    /// The world lets commands change the game.
    fn cheats(&self) -> bool {
        true
    }
    /// Everyone here, by name (twice, when two share one).
    fn players(&self) -> Vec<String>;
    /// Whether `players` is really everyone. A guest's game may not know
    /// them all, so there any words will do for a name and the host decides.
    fn knows_everyone(&self) -> bool {
        true
    }
    fn is_item(&self, name: &str) -> bool;
    /// Items to offer for what's typed so far.
    fn items(&self, typed: &str) -> Vec<String>;
    fn is_block(&self, _name: &str) -> bool {
        false
    }
    /// Blocks to offer for what's typed so far.
    fn blocks(&self, _typed: &str) -> Vec<String> {
        vec![]
    }
    /// Whether there's a kind of creature by this name, as `plain` has it.
    fn is_creature(&self, _name: &str) -> bool {
        false
    }
    /// Every kind of creature, as it's typed.
    fn creatures(&self) -> Vec<String> {
        vec![]
    }
    /// What commands keep here that goes by this kind of name, for Tab to
    /// offer: what a `Kind::Label` says it is, `functions`, `stored`, or `#`
    /// for made-up names that have scores. Only for those who may ask.
    fn kept(&self, _what: &str) -> Vec<String> {
        vec![]
    }
    /// What `$name` stands for in this line, in a function a declared
    /// command runs (`made`). It's only ever read as one argument, or put in
    /// words, never as a command, a selector or anything else of the line.
    fn given(&self, _name: &str) -> Option<&str> {
        None
    }
}

/// One word or argument, and what may follow it.
#[derive(Clone, Debug)]
pub struct Node<R> {
    pub(crate) what: What,
    pub(crate) gate: Gate,
    /// Who it's offered to, when others may type it and hear why not.
    pub(crate) shown: Gate,
    pub(crate) cheat: bool,
    pub(crate) hidden: bool,
    pub(crate) about: Option<&'static str>,
    pub(crate) run: Option<R>,
    pub(crate) next: Vec<Node<R>>,
    /// A step on the way: what it does, and the line goes on with any part
    /// of its command again.
    pub(crate) step: Option<R>,
    /// Another whole command comes after it, without its slash.
    pub(crate) whole: bool,
    /// Never inside another command.
    pub(crate) alone: bool,
    /// How it's typed, where writing out every way would say less.
    pub(crate) typed: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub(crate) enum What {
    /// A word, and others that mean the same.
    Word(&'static str, &'static [&'static str]),
    /// An argument: its label (as `/help` shows it and `Args` finds it).
    Arg(&'static str, Kind),
}

/// A word to type as it is.
pub fn word<R>(name: &'static str) -> Node<R> {
    Node::new(What::Word(name, &[]))
}

/// A typed argument.
pub fn arg<R>(label: &'static str, kind: Kind) -> Node<R> {
    Node::new(What::Arg(label, kind))
}

impl<R> Node<R> {
    fn new(what: What) -> Self {
        Node { what, gate: Gate::Everyone, shown: Gate::Everyone, cheat: false, hidden: false, about: None, run: None, next: vec![], step: None, whole: false, alone: false, typed: None }
    }

    /// Other words for the same thing: read, never offered.
    pub fn or(mut self, others: &'static [&'static str]) -> Self {
        if let What::Word(_, o) = &mut self.what {
            *o = others;
        }
        self
    }

    /// Only for those a gate lets in, with everything after it.
    pub fn needs(mut self, gate: Gate) -> Self {
        self.gate = gate;
        self
    }

    /// Offered only to those a gate lets in. Others who type it are read as
    /// usual, for what it does to say why not.
    pub fn shown_to(mut self, gate: Gate) -> Self {
        self.shown = gate;
        self
    }

    /// It changes the game itself, so a world with cheats off hasn't got it.
    pub fn cheat(mut self) -> Self {
        self.cheat = true;
        self
    }

    /// Read but never offered or listed: an older way to write it.
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// What it does, for `/help`.
    pub fn about(mut self, words: &'static str) -> Self {
        self.about = Some(words);
        self
    }

    /// A line may end here, and does this.
    pub fn runs(mut self, run: R) -> Self {
        self.run = Some(run);
        self
    }

    /// A step: this is done on the way, and any part of the same command may
    /// follow (`as NAME`, then `at NAME`).
    pub fn steps(mut self, run: R) -> Self {
        self.step = Some(run);
        self
    }

    /// Any whole command follows, `alone` ones left out.
    pub fn before_any(mut self) -> Self {
        self.whole = true;
        self
    }

    /// Only as a line of its own, never inside another command.
    pub fn alone(mut self) -> Self {
        self.alone = true;
        self
    }

    /// How `/help` and errors write the whole command.
    pub fn typed(mut self, how: &'static str) -> Self {
        self.typed = Some(how);
        self
    }

    /// What may follow it, in the command it's part of.
    pub(crate) fn after<'a>(&'a self, tree: &'a Tree<R>, command: Option<&'a Node<R>>) -> impl Iterator<Item = &'a Node<R>> {
        let on: &[Node<R>] = match command {
            _ if self.whole => &tree.root.next,
            Some(c) if self.step.is_some() => &c.next,
            _ => &[],
        };
        self.next.iter().chain(on)
    }

    /// What may come next.
    pub fn then(mut self, node: Node<R>) -> Self {
        self.next.push(node);
        self
    }

    /// Its word or label.
    pub fn label(&self) -> &'static str {
        match &self.what {
            What::Word(w, _) => w,
            What::Arg(l, _) => l,
        }
    }

    fn offered(&self, env: &dyn Env) -> bool {
        !self.hidden && env.may(self.gate) && env.may(self.shown)
    }

    fn gated(&self) -> bool {
        self.gate != Gate::Everyone || self.shown != Gate::Everyone
    }

    fn pattern(&self) -> String {
        match &self.what {
            What::Word(w, _) => w.to_string(),
            What::Arg(_, Kind::Choice(c)) => c.iter().map(|(n, _)| *n).collect::<Vec<_>>().join("|"),
            What::Arg(l, _) => l.to_string(),
        }
    }

    /// The ways a line can go on from here, as `/help` writes them.
    /// Unless `all`, only the ways open to everyone: what's gated has a line
    /// of its own.
    fn ways(&self, env: &dyn Env, all: bool) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        if self.whole {
            return vec!["COMMAND".into()];
        }
        let shown = |n: &Node<R>| n.offered(env) && (all || !n.gated());
        // one that ends nowhere this player may go isn't a way on
        let listed = |n: &Node<R>| shown(n) && (n.run.is_some() || n.step.is_some() || n.whole || n.next.iter().any(shown));
        let next: Vec<&Node<R>> = self.next.iter().filter(|n| listed(n)).collect();
        // short words side by side: on|off
        let (plain, longer): (Vec<_>, Vec<_>) = next.into_iter().partition(|n| n.next.iter().all(|m| !listed(m)) && !n.label().contains(' '));
        if !plain.is_empty() {
            let more = if plain.iter().any(|n| n.step.is_some()) { " ..." } else { "" };
            out.push(plain.iter().map(|n| n.pattern()).collect::<Vec<_>>().join("|") + more);
        }
        for n in longer {
            out.extend(n.ways(env, all).into_iter().map(|w| format!("{} {w}", n.pattern()).trim_end().to_string()));
        }
        if self.step.is_some() {
            out.insert(0, "...".into());
        } else if self.run.is_some() {
            match out.as_slice() {
                [] => out.push(String::new()),
                [one] if !one.contains(' ') => out = vec![format!("[{one}]")],
                _ => out.insert(0, String::new()),
            }
        }
        out
    }
}

/// Every command.
#[derive(Clone, Debug)]
pub struct Tree<R> {
    pub(crate) root: Node<R>,
}

impl<R> Default for Tree<R> {
    fn default() -> Self {
        Tree { root: word("") }
    }
}

/// A line of `/help`: how to type it, and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Help {
    pub how: String,
    pub what: &'static str,
    /// Not for everyone.
    pub gated: bool,
}

/// One command, whole, for pages that list them all.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub name: &'static str,
    /// Other words for it.
    pub also: &'static [&'static str],
    /// Only for whoever runs the world.
    pub gated: bool,
    /// Only for Potluck developers.
    pub staff: bool,
    /// Whoever made a creation that runs here has it too, for what's theirs.
    pub maker: bool,
    /// Only where the world has cheats on.
    pub cheat: bool,
    /// Its lines of `/help`, as someone who may do everything sees them.
    pub lines: Vec<Help>,
}

/// Someone who may do everything, in a world with nobody and nothing in it.
struct Anything;

impl Env for Anything {
    fn may(&self, _: Gate) -> bool {
        true
    }
    fn players(&self) -> Vec<String> {
        vec![]
    }
    fn is_item(&self, _: &str) -> bool {
        false
    }
    fn items(&self, _: &str) -> Vec<String> {
        vec![]
    }
}

impl<R> Tree<R> {
    pub fn new(commands: impl IntoIterator<Item = Node<R>>) -> Self {
        let mut t = Tree::default();
        t.root.next.extend(commands);
        t
    }

    /// Whether this word is one of the commands, by any of its names.
    pub fn has(&self, name: &str) -> bool {
        self.root.next.iter().any(|n| matches!(&n.what, What::Word(w, o) if *w == name || o.contains(&name)))
    }

    /// The commands' names, in the tree's order.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.root.next.iter().map(|n| n.label())
    }

    /// Every command, whoever it's for, in the tree's order.
    pub fn list(&self) -> Vec<Listed> {
        self.root
            .next
            .iter()
            .filter(|n| !n.hidden)
            .map(|n| {
                let mut lines = help_of(std::slice::from_ref(n), &Anything);
                // one nobody has described is listed all the same
                if lines.is_empty() {
                    lines.push(Help { how: join(&format!("/{}", n.label()), n.ways(&Anything, true)), what: "", gated: n.gated() });
                }
                Listed { name: n.label(), also: if let What::Word(_, o) = n.what { o } else { &[] }, gated: n.gated(), staff: n.gate == Gate::Staff, maker: n.gate == Gate::Maker, cheat: n.cheat, lines }
            })
            .collect()
    }

    /// What this player may type, everyone's first.
    pub fn help(&self, env: &dyn Env) -> Vec<Help> {
        help_of(&self.root.next, env)
    }

    /// How to type a command, by its name: `/give NAME ITEM [N]`.
    pub fn usage(&self, name: &str, env: &dyn Env) -> Option<String> {
        let n = self.root.next.iter().find(|n| n.label() == name)?;
        Some(n.typed.map_or_else(|| join(&format!("/{name}"), n.ways(env, true)), str::to_string))
    }
}

/// The lines of `/help` for these commands, everyone's first.
fn help_of<R>(commands: &[Node<R>], env: &dyn Env) -> Vec<Help> {
    fn walk<R>(next: &[Node<R>], path: &str, gated: bool, env: &dyn Env, out: &mut Vec<Help>) {
        for n in next.iter().filter(|n| n.offered(env)) {
            let path = if path.is_empty() { format!("/{}", n.pattern()) } else { format!("{path} {}", n.pattern()) };
            let gated = gated || n.gated();
            if let Some(what) = n.about {
                out.push(Help { how: n.typed.map_or_else(|| join(&path, n.ways(env, gated)), str::to_string), what, gated });
            }
            walk(&n.next, &path, gated, env, out);
        }
    }
    let mut out = vec![];
    walk(commands, "", false, env, &mut out);
    out.sort_by_key(|h| h.gated);
    out
}

fn join(path: &str, ways: Vec<String>) -> String {
    if ways.is_empty() {
        return path.to_string();
    }
    ways.into_iter().map(|w| format!("{path} {w}").trim_end().to_string()).collect::<Vec<_>>().join("  or  ")
}

#[cfg(test)]
mod tests;
