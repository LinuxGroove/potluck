//! Creations' own commands (docs/commands-plan.md, section 8):
//! `[commands.start]` in a creation's potluck.toml is `/bedwars start`, and
//! the function it names does the work. How they're written is
//! `potluck_commands::made`'s; this says which there are here, who may run
//! them, and what one comes to.
//!
//! Its function runs by the creation's own rights whoever typed it, as its
//! maker opened that one command on purpose, and it can do no more than the
//! creation already may.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use potluck_commands::made::{self, lasting, Arg, Declared, Who};
use potluck_commands::{word, Env, Gate, Kind, Node, Tree, Why};

use super::execute::Run;
use super::functions::WORLD;
use super::own::Own;
use super::{Asked, Command, Heard, Words, TREE};
use crate::creations::{Creation, Library, Origin};

/// What was typed for each `$name`.
pub type Given = BTreeMap<String, String>;

/// What comes before a command's name where code answers it, in place of a
/// function's: none is called that.
pub const CODE: &str = "code ";

/// What a world's own are typed after: `/here start`.
pub const HERE: &str = "here";

/// No creation here has any.
pub static NONE: LazyLock<Commands> = LazyLock::new(Commands::default);

/// What's wrong with a creation's `[commands]`, if anything is.
pub fn check(c: &Creation) -> Result<(), String> {
    made::check(&c.manifest.commands, |f| c.files.contains_key(f))
}

/// One of them, here.
#[derive(Clone, Debug, Default)]
struct One {
    /// Whose it is.
    home: String,
    /// What that's called.
    called: String,
    /// `bedwars start`, as the log has it.
    name: &'static str,
    /// The first word of it, and the other way to type it.
    full: String,
    alias: Option<String>,
    /// How it's typed, whole, and what it does.
    how: String,
    about: String,
    function: String,
    who: Who,
    args: Vec<Arg>,
    /// Checked for all ages.
    checked: bool,
    /// This computer's player made it.
    mine: bool,
}

/// Who it's offered to.
pub struct Asker<'a> {
    pub op: bool,
    pub staff: bool,
    /// They're this computer's own player.
    pub own: bool,
    /// It's their world: its host's, or a server's console.
    pub owner: bool,
    pub young: bool,
    /// The creations here that they made.
    pub makes: &'a [String],
}

impl One {
    /// Why this isn't theirs to run; "" is as if there were none.
    fn may(&self, a: &Asker) -> Result<(), String> {
        let world = self.home == WORLD;
        let made = if world { a.owner } else { a.makes.contains(&self.home) || a.own && self.mine };
        if a.young && !self.checked && !(a.own && self.mine) {
            return Err(String::new());
        }
        match self.who {
            Who::Player => Ok(()),
            Who::Operator if a.op || a.staff || made => Ok(()),
            Who::Operator => Err("Only ops can do that here.".into()),
            Who::Developer if a.staff || made => Ok(()),
            Who::Developer if world => Err("Only whoever's world it is can do that.".into()),
            Who::Developer => Err(format!("Only whoever made {} can do that.", self.called)),
        }
    }
}

/// The commands creations here have of their own.
#[derive(Debug, Default)]
pub struct Commands {
    all: Vec<One>,
    tree: Tree<usize>,
    /// Short names more than one creation wants, so none has: how to type
    /// each of them in full.
    twice: BTreeMap<String, Vec<String>>,
}

/// One that was typed, by someone who may run it.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// `bedwars:start`.
    pub function: String,
    /// `/bedwars start`.
    pub how: String,
    pub given: Given,
    /// Which of those are words of their own.
    texts: Vec<&'static str>,
    /// And which are numbers, and players' names.
    numbers: Vec<&'static str>,
    people: Vec<&'static str>,
    /// It's for everyone, as a part of playing.
    pub playing: bool,
}

impl Made {
    /// The creation's code answers it, and no function.
    pub fn in_code(&self) -> bool {
        self.function.split_once(':').is_some_and(|(_, f)| f.starts_with(CODE))
    }

    pub fn is_number(&self, arg: &str) -> bool {
        self.numbers.contains(&arg)
    }

    pub fn is_player(&self, arg: &str) -> bool {
        self.people.contains(&arg)
    }

    /// The same with chat's words hidden in what was typed. A younger
    /// player's words go in chat alone, where they're looked at whole.
    pub fn masked(mut self, young: bool, mask: &dyn Fn(&str) -> String) -> Result<Made, String> {
        for t in &self.texts {
            if young {
                return Err("Younger players write in chat only.".into());
            }
            if let Some(v) = self.given.get_mut(*t) {
                *v = mask(&crate::chat::tidy(v));
            }
        }
        Ok(self)
    }
}

/// What's known of the world to read one: an argument that takes a player
/// takes a name, whoever types it.
struct Named<'a>(Words<'a>);

impl Env for Named<'_> {
    fn may(&self, gate: Gate) -> bool {
        gate == Gate::Everyone
    }
    fn players(&self) -> Vec<String> {
        self.0.players()
    }
    fn knows_everyone(&self) -> bool {
        self.0.everyone
    }
    fn is_item(&self, name: &str) -> bool {
        self.0.is_item(name)
    }
    fn items(&self, typed: &str) -> Vec<String> {
        self.0.items(typed)
    }
    fn is_block(&self, name: &str) -> bool {
        self.0.is_block(name)
    }
    fn blocks(&self, typed: &str) -> Vec<String> {
        self.0.blocks(typed)
    }
}

fn named<'a>(players: &'a [String], everyone: bool) -> Named<'a> {
    Named(Words { players, op: false, owner: false, staff: false, maker: false, cheats: true, creatures: &[], everyone, given: None, kept: &super::marks::NO_NAMES })
}

/// What could come next in a line: only ours, only a creation's, or both
/// where the first word is being typed.
pub enum Offers {
    Ours,
    Theirs((usize, Vec<String>)),
    Both(Vec<String>),
}

/// The first word of a line that starts with a slash.
fn first(text: &str) -> Option<String> {
    Some(text.trim_start().strip_prefix('/')?.split_whitespace().next().unwrap_or("").to_lowercase())
}

/// What a creation's commands start with: its id, unless a command of ours is
/// called that.
fn full_name(c: &Creation) -> Option<String> {
    let id = c.id.to_lowercase();
    let full = match &c.code {
        _ if !TREE.has(&id) && id != HERE => id,
        Some(code) => format!("{id}-{}", crate::share::clean_code(code).to_lowercase()),
        None => format!("{id}-creation"),
    };
    full.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).then_some(full).filter(|f| !f.is_empty() && !TREE.has(f))
}

impl Commands {
    /// Adds all of one creation's, or the world's.
    fn add(&mut self, of: One, all: &BTreeMap<String, Declared>, nodes: &mut Vec<(Node<usize>, Node<usize>)>) {
        // one with a mistake in it is said where the creation starts
        for (name, d) in all.iter().take(made::MOST) {
            let (i, full) = (self.all.len(), &of.full);
            let (Ok(args), Ok(node), Some(start), Some(both)) = (d.args(name), d.node(name, i), lasting(full), lasting(&format!("{full} {name}"))) else { continue };
            let whole = word(start).then(node.clone());
            let how = Tree::new([whole.clone()]).help(&named(&[], false)).first().map_or_else(|| format!("/{both}"), |h| h.how.clone());
            let function = if d.run.is_empty() { format!("{}:{CODE}{name}", of.home) } else { format!("{}:{}", of.home, d.run) };
            self.all.push(One { name: both, alias: d.alias.then(|| name.clone()), how, about: d.about.trim().to_string(), function, who: d.who, args, ..of.clone() });
            nodes.push((whole, node));
        }
    }

    /// Those of the creations running here, or only the ones offered to
    /// someone.
    pub fn of(lib: &Library, own: &Own, to: Option<&Asker>) -> Commands {
        let mut out = Commands::default();
        let mut nodes: Vec<(Node<usize>, Node<usize>)> = vec![];
        // the world's first, so nothing that runs in it takes its place
        let world = One { home: WORLD.into(), called: "this world".into(), full: HERE.into(), mine: true, ..One::default() };
        out.add(world, &own.commands, &mut nodes);
        for c in lib.running.iter().filter(|id| *id != WORLD).filter_map(|id| lib.list.get(id)).filter(|c| !c.manifest.commands.is_empty()) {
            let Some(full) = full_name(c) else { continue };
            if out.all.iter().any(|o| o.full == full) {
                continue;
            }
            let checked = c.all_ages || c.origin == Origin::Base;
            out.add(One { home: c.id.clone(), called: c.manifest.name.clone(), full, checked, mine: c.origin == Origin::Mine, ..One::default() }, &c.manifest.commands, &mut nodes);
        }
        // a short name is nobody's where two want it, and never ours or a
        // creation's whole one
        let fulls: BTreeSet<&String> = out.all.iter().map(|o| &o.full).collect();
        let mut wanted: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for o in &out.all {
            if let Some(a) = o.alias.as_ref().filter(|a| !TREE.has(a) && !fulls.contains(a)) {
                wanted.entry(a.clone()).or_default().push(format!("/{}", o.name));
            }
        }
        let fits = |o: &One| to.is_none_or(|a| o.may(a).is_ok());
        let mut roots: BTreeMap<&str, Node<usize>> = BTreeMap::new();
        for (o, (_, node)) in out.all.iter().zip(&nodes).filter(|(o, _)| fits(o)) {
            let root = roots.remove(o.full.as_str()).or_else(|| lasting(&o.full).map(word));
            if let Some(r) = root {
                roots.insert(&o.full, r.then(node.clone()));
            }
        }
        let short = out.all.iter().zip(&nodes).filter(|(o, _)| fits(o) && o.alias.as_ref().is_some_and(|a| wanted.get(a).is_some_and(|w| w.len() == 1)));
        out.tree = Tree::new(roots.into_values().chain(short.map(|(_, (_, n))| n.clone())).collect::<Vec<_>>());
        for o in &mut out.all {
            o.alias = o.alias.take().filter(|a| wanted.get(a).is_some_and(|w| w.len() == 1));
        }
        wanted.retain(|_, w| w.len() > 1);
        wanted.values_mut().for_each(|w| w.sort());
        out.twice = wanted;
        out
    }

    /// Where one of these starts in an `/execute ... run` line, if one does.
    fn after_run(&self, text: &str) -> Option<usize> {
        if first(text)? != "execute" {
            return None;
        }
        let at = text.match_indices(" run ").map(|(i, m)| i + m.len()).find(|i| {
            let word = text[*i..].trim_start().trim_start_matches('/').split_whitespace().next().unwrap_or("").to_lowercase();
            !TREE.has(&word) && (self.tree.has(&word) || self.twice.contains_key(&word))
        })?;
        Some(at)
    }

    /// One of these for each that `/execute` finds, as them and from there.
    fn hear_steps(&self, ask: &Asked, at: usize) -> Option<Heard> {
        // its steps are read with a command of ours in its place, which any
        // who may use `/execute` have
        let head = format!("{}function list", &ask.text[..at]);
        let steps = super::hear(&Asked { text: &head, made: &NONE, ..*ask })?;
        let whole = |h: Heard, what| Some(Heard { gated: true, keep: ask.text.len(), made: true, what, ..h });
        let runs = match &steps.what {
            Ok(all) => all.iter().map(|(run, _)| run.clone()).collect::<Vec<_>>(),
            Err(why) => {
                let why = why.clone();
                return whole(steps, Err(why));
            }
        };
        let rest = format!("/{}", ask.text[at..].trim_start().trim_start_matches('/'));
        let one = self.hear(&Asked { text: &rest, ..*ask })?;
        let what = match one.what.as_deref() {
            Ok([(_, Command::Made(m))]) => Ok(m.clone()),
            Ok(_) => return None,
            Err(why) => Err(why.clone()),
        };
        // it isn't their own doing now, so it's no part of playing
        let what = what.map(|m| runs.into_iter().map(|r| (r, Command::Made(Made { playing: false, ..m.clone() }))).collect());
        let about = steps.about.iter().chain(one.about.iter().filter(|a| !steps.about.contains(a))).copied().collect();
        whole(Heard { about, ..steps }, what)
    }

    /// Reads a line someone typed, if it's one of these.
    pub fn hear(&self, ask: &Asked) -> Option<Heard> {
        if let Some(at) = self.after_run(ask.text).filter(|_| ask.inside.is_none()) {
            return self.hear_steps(ask, at);
        }
        // in a function there's `function`, which needs no one's leave
        let start = first(ask.text).filter(|f| ask.inside.is_none() && !TREE.has(f))?;
        let no = |name, gated, why: String| Some(Heard { name, gated, about: vec![], what: Err(why), keep: ask.text.len(), made: true });
        if let Some(all) = self.twice.get(&start) {
            return no(None, false, format!("More than one creation here has /{start}: {}.", all.join(" or ")));
        }
        if !self.tree.has(&start) {
            return None;
        }
        let who = ask.here.iter().find(|p| p.id == ask.who.id);
        let (op, staff, makes) = who.map_or((false, false, &[][..]), |p| (p.op, p.staff, &p.makes));
        let asker = Asker { op, staff, own: ask.owner == Some(ask.who.id) && ask.who.id != crate::chat::CONSOLE, owner: ask.owner == Some(ask.who.id), young: ask.who.young, makes };
        let players: Vec<String> = ask.here.iter().filter(|p| p.id != crate::chat::CONSOLE).map(|p| p.name.clone()).collect();
        let r = match self.tree.read(ask.text, &named(&players, true))? {
            Ok(r) => r,
            Err(f) => return no(None, false, if matches!(f.why, Why::NotAllowed(_)) { "That takes a player's name, not a selector.".into() } else { f.to_string() }),
        };
        let one = &self.all[r.run];
        if one.home == WORLD && !ask.cheats {
            return no(Some(one.name), one.who != Who::Player, "Cheats are off here, so the world's own commands are too.".into());
        }
        if let Err(why) = one.may(&asker) {
            return no(Some(one.name), one.who != Who::Player, if why.is_empty() { format!("There's no /{start}. /help lists the commands.") } else { why });
        }
        let about = r.args.players().filter_map(|n| ask.here.iter().find(|p| p.name.trim() == n)).map(|p| p.id).collect();
        let given = one.args.iter().filter_map(|a| Some((a.name.to_string(), r.args.get(a.name).and_then(made::written).or_else(|| a.default.clone())?))).collect();
        let those = |is: &dyn Fn(&Kind) -> bool| one.args.iter().filter(|a| is(&a.kind)).map(|a| a.name).collect();
        let (numbers, people) = (those(&|k| matches!(k, Kind::Whole { .. })), those(&|k| *k == Kind::Player));
        let texts = one.args.iter().filter(|a| a.kind == Kind::Text && r.args.get(a.name).is_some()).map(|a| a.name).collect();
        let made = Made { function: one.function.clone(), how: format!("/{}", one.name), given, texts, numbers, people, playing: one.who == Who::Player };
        let mut run = Run::new(ask);
        // where someone incognito stands isn't for a creation to show
        run.hidden = who.filter(|p| p.quiet).map(|p| p.name.clone());
        Some(Heard { name: Some(one.name), gated: one.who != Who::Player, about, what: Ok(vec![(run, Command::Made(made))]), keep: ask.text.len(), made: true })
    }

    /// Their lines in `/help` for whoever asks: all they may run, or those
    /// that start with this word.
    pub fn help(&self, ask: &Asked, name: Option<&str>) -> Vec<(String, String)> {
        let who = ask.here.iter().find(|p| p.id == ask.who.id);
        let (op, staff, makes) = who.map_or((false, false, &[][..]), |p| (p.op, p.staff, &p.makes));
        let asker = Asker { op, staff, own: ask.owner == Some(ask.who.id) && ask.who.id != crate::chat::CONSOLE, owner: ask.owner == Some(ask.who.id), young: ask.who.young, makes };
        self.all.iter().filter(|o| o.may(&asker).is_ok() && (ask.cheats || o.home != WORLD) && name.is_none_or(|n| o.full == n || o.alias.as_deref() == Some(n))).map(|o| (o.how.clone(), o.alias.as_ref().map_or_else(|| o.about.clone(), |a| format!("{} (also /{a})", o.about)))).collect()
    }

    /// What could come at the end of a line being typed.
    pub fn candidates(&self, text: &str, w: &Words) -> Offers {
        let env = named(w.players, w.everyone);
        // after `/execute ... run`, theirs are offered with ours
        let last = || text.rfind(" run ").filter(|_| first(text).is_some_and(|f| f == "execute")).map(|i| i + 5);
        if let Some(at) = self.after_run(text).or_else(last) {
            let line = format!("/{}", text[at..].trim_start_matches('/'));
            return match self.candidates(&line, w) {
                Offers::Theirs((i, all)) => Offers::Theirs((at + i - (line.len() - (text.len() - at)), all)),
                // words there are offered without a slash, as ours are
                Offers::Both(all) if !text[at..].starts_with('/') => Offers::Both(all.into_iter().map(|w| w.trim_start_matches('/').to_string()).collect()),
                other => other,
            };
        }
        match first(text) {
            Some(_) if !text.contains(char::is_whitespace) => Offers::Both(potluck_commands::candidates(&self.tree, text, &env).1),
            Some(f) if !TREE.has(&f) && self.tree.has(&f) => Offers::Theirs(potluck_commands::candidates(&self.tree, text, &env)),
            _ => Offers::Ours,
        }
    }

    /// What a creation's page says of its commands.
    pub fn page(c: &Creation) -> Vec<String> {
        let Some(full) = full_name(c) else { return vec![] };
        let whom = |d: &Declared| match d.who {
            Who::Player => "everyone",
            Who::Operator => "ops",
            Who::Developer => "its maker",
        };
        c.manifest.commands.iter().map(|(n, d)| format!("/{full} {n}: {} (for {}; {})", d.about.trim(), whom(d), if d.run.is_empty() { "its code".into() } else { format!("functions/{}.txt", d.run) })).collect()
    }
}
