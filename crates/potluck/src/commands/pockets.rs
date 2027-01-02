//! Commands about what a player has (`/clear`, `/xp`, `/give`, `/kit`), and
//! how `/undo` puts it right (docs/commands-plan.md, section 11).
//!
//! What a command moved is kept as so many of a thing in or out of
//! someone's pockets. An undo moves as many the other way, as far as they
//! still have them: what's been used or put away since is said, not chased.

use serde::{Deserialize, Serialize};

use super::{Done, Hands};
use crate::items::{self, Thing};
use crate::script::{xp_for, xp_level};

/// So many of something a command gave someone, or (under 0) took.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Moved {
    /// Whose, by the name the world keeps their things under.
    pub who: String,
    /// What, by name; XP when it's None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<String>,
    pub n: i64,
}

impl Moved {
    fn of(who: &str, thing: Option<Thing>, n: i64) -> Moved {
        Moved { who: who.into(), thing: thing.map(|t| items::name(t).to_string()), n }
    }

    fn what(&self) -> String {
        format!("{} {}", self.n.abs(), self.thing.as_deref().unwrap_or("XP"))
    }
}

/// "takes 5 Bread from Kaden", in the words given for giving and taking.
fn said(all: &[Moved], [give, take]: [&str; 2]) -> Vec<String> {
    const MOST: usize = 6;
    let mut out: Vec<String> = all.iter().take(MOST).map(|m| if m.n < 0 { format!("{take} {} from {}", m.what(), m.who) } else { format!("{give} {} {}", m.who, m.what()) }).collect();
    if all.len() > MOST {
        out.push(format!("{} more things like that", all.len() - MOST));
    }
    out
}

/// What an undo would do, for `/undo` to say.
pub fn would(all: &[Moved]) -> Vec<String> {
    said(all, ["gives", "takes"])
}

/// What an undo did.
pub fn did(all: &[Moved]) -> String {
    said(all, ["gave", "took"]).join(", ")
}

/// What undoing all of these comes to, the newest first, and what of it
/// can't be done. `has` is how much of something someone has now, or why
/// that can't be told.
pub fn back(all: &[Moved], has: &dyn Fn(&str, Option<&str>) -> Result<u32, String>) -> (Vec<Moved>, Vec<String>) {
    struct At<'a> {
        m: &'a Moved,
        had: Result<i64, String>,
        now: i64,
        short: i64,
    }
    let mut at: Vec<At> = vec![];
    for m in all {
        let i = at.iter().position(|a| a.m.who == m.who && a.m.thing == m.thing).unwrap_or_else(|| {
            let had = has(&m.who, m.thing.as_deref()).map(i64::from);
            let now = *had.as_ref().unwrap_or(&0);
            at.push(At { m, had, now, short: 0 });
            at.len() - 1
        });
        let a = &mut at[i];
        if a.had.is_ok() {
            let want = a.now - m.n;
            a.short += (-want).max(0);
            a.now = want.max(0);
        }
    }
    let (mut out, mut why): (Vec<Moved>, Vec<String>) = (vec![], vec![]);
    for a in at {
        let who = &a.m.who;
        let word = match &a.had {
            Err(why) => Some(why.clone()),
            Ok(_) if a.short > 0 => Some(format!("{who} hasn't got {} of it any more.", Moved { n: a.short, ..a.m.clone() }.what())),
            _ => None,
        };
        why.extend(word.filter(|w| !why.contains(w)));
        let n = a.now - a.had.unwrap_or(0);
        if n != 0 {
            out.push(Moved { n, ..a.m.clone() });
        }
    }
    (out, why)
}

/// What `/xp` does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum XpHow {
    /// So many points, or levels; fewer when it's under 0.
    Add(i64, bool),
    Set(i64, bool),
    Query,
}

/// The XP someone with this much has after.
fn xp_after(xp: u32, how: XpHow) -> u32 {
    let within = |n: i64| n.clamp(0, u32::MAX as i64) as u32;
    match how {
        XpHow::Query => xp,
        XpHow::Set(n, false) => within(n),
        XpHow::Add(n, false) => within(xp as i64 + n),
        XpHow::Set(n, true) => xp_for(within(n)),
        // as far into the new level as they were into the old, or to its end
        XpHow::Add(n, true) => {
            let level = xp_level(xp).0;
            let to = within(level as i64 + n);
            xp_for(to).saturating_add(xp - xp_for(level)).min(xp_for(to.saturating_add(1)).saturating_sub(1)).max(xp_for(to))
        }
    }
}

impl Hands<'_> {
    /// How much of something someone has, by name (see `back`). Someone who's
    /// away still has what the world keeps for them.
    pub fn has(&self, who: &str, thing: Option<&str>) -> Result<u32, String> {
        let away = || format!("{who}'s pockets can't be reached now.");
        let Some(name) = thing else { return Ok(self.scripts.xp_of(who)) };
        let thing = items::by_name(name).ok_or_else(|| format!("There's no {name} here any more."))?;
        match self.here.iter().find(|p| p.id != crate::chat::CONSOLE && p.name == who) {
            Some(p) if !self.scripts.in_survival(p.id) => Err(format!("{who} is in creative, where nothing they have is counted.")),
            // with what's on their cursor or laid out to craft: the host's
            // copy counts it till it's really gone
            Some(p) => Ok(self.scripts.pocket_of(p.id).count(thing)),
            None => self.scripts.kept_of(who, thing).ok_or_else(away),
        }
    }

    /// Puts back what commands moved, as far as it goes, and tells whoever
    /// it's about.
    pub fn put_moved(&mut self, by: u32, all: &[Moved]) {
        let (all, why) = back(all, &|who, thing| self.has(who, thing));
        self.beside.why.extend(why);
        let from = self.name(by);
        for m in all {
            let here = self.here.iter().find(|p| p.id != crate::chat::CONSOLE && p.name == m.who).map(|p| p.id);
            let n = m.n.unsigned_abs().min(u32::MAX as u64) as u32;
            let done = match m.thing.as_deref().map(items::by_name) {
                None => {
                    let xp = self.scripts.xp_of(&m.who);
                    self.scripts.set_xp(&m.who, xp_after(xp, XpHow::Add(m.n, false)));
                    n
                }
                Some(None) => 0,
                Some(Some(t)) => match here {
                    Some(id) if m.n > 0 => self.scripts.give_to(id, t, n),
                    Some(id) => if self.scripts.take_from(id, t, n) { n } else { 0 },
                    None => self.scripts.change_kept(&m.who, t, m.n),
                },
            };
            if done < n {
                self.beside.why.push(format!("{} has no room for {}.", m.who, Moved { n: (n - done) as i64, ..m.clone() }.what()));
            }
            if done == 0 {
                continue;
            }
            let m = Moved { n: done as i64 * m.n.signum(), ..m };
            if let Some(id) = here.filter(|id| *id != by) {
                self.tell(id, if m.n > 0 { format!("{from} put back your {}.", m.what()) } else { format!("{from} took back {}.", m.what()) });
            }
            self.beside.moved.push(m);
        }
    }

    pub(super) fn give(&mut self, to: u32, thing: Thing, n: u32, by: u32) -> Done {
        let who = self.name(to);
        let what = items::name(thing);
        if !self.survival(to) {
            self.tell(by, format!("{who} is in creative: they have everything already."));
            return Done::not();
        }
        let got = self.scripts.give_to(to, thing, n);
        if got == 0 {
            self.tell(by, format!("{who} has no room for {what}."));
            return Done::not();
        }
        self.beside.moved.push(Moved::of(&who, Some(thing), got as i64));
        if to != by {
            let from = self.name(by);
            self.tell(to, format!("{from} gave you {got} {what}."));
        }
        self.tell(by, if got < n { format!("Gave {who} {got} {what}: that's all that fit.") } else { format!("Gave {who} {got} {what}.") });
        Done::all(got)
    }

    pub(super) fn kit(&mut self, to: u32, by: u32) -> Done {
        let who = self.name(to);
        if !self.survival(to) {
            self.tell(by, format!("{who} is in creative: they have everything already."));
            return Done::not();
        }
        let got = self.scripts.give_kit(to);
        if got.is_empty() {
            self.tell(by, format!("There's no kit to give {who}, or no room for it."));
            return Done::not();
        }
        self.beside.moved.extend(got.iter().map(|(t, n)| Moved::of(&who, Some(*t), *n as i64)));
        let kit = crate::script::kit_words(&got);
        if to != by {
            self.tell(to, format!("Your starting kit: {kit}."));
        }
        self.tell(by, format!("Gave {who} the kit: {kit}."));
        Done::all(got.len() as u32)
    }

    /// `/clear`: takes everything someone carries, or one thing, or so many.
    pub(super) fn clear(&mut self, to: u32, thing: Option<Thing>, n: Option<u32>, by: u32) -> Done {
        let who = self.name(to);
        if !self.survival(to) {
            self.tell(by, format!("{who} is in creative: nothing they have is counted."));
            return Done::not();
        }
        let mut all = self.scripts.pocket_of(to).carried();
        all.retain(|(t, _)| thing.is_none_or(|x| x == *t));
        let mut took = 0;
        for (t, has) in all {
            let k = n.map_or(has, |n| n.min(has));
            if self.scripts.take_from(to, t, k) {
                took += k;
                self.beside.moved.push(Moved::of(&who, Some(t), -(k as i64)));
            }
        }
        let what = thing.map_or("things".to_string(), |t| items::name(t).to_string());
        if took == 0 {
            self.tell(by, format!("{who} isn't carrying {}.", if thing.is_some() { format!("any {what}") } else { "anything".into() }));
            return Done::not();
        }
        if to != by {
            let from = self.name(by);
            self.tell(to, format!("{from} took {took} {what} from you."));
        }
        self.tell(by, format!("Took {took} {what} from {who}."));
        Done::all(took)
    }

    /// `/xp`: says how much someone has, or changes it.
    pub(super) fn xp(&mut self, to: u32, how: XpHow, by: u32) -> Done {
        let who = self.name(to);
        let has = self.scripts.xp_of(&who);
        let now = xp_after(has, how);
        let is = format!("{now} XP, level {}", xp_level(now).0);
        if how == XpHow::Query {
            self.tell(by, format!("{who} has {is}."));
            self.value = Some(has as i64);
            return Done::all(0);
        }
        if !self.survival(to) {
            self.tell(by, format!("{who} is in creative: XP is for survival."));
            return Done::not();
        }
        if now == has {
            self.tell(by, format!("{who} has {is} already."));
            return Done::all(0);
        }
        self.scripts.set_xp(&who, now);
        self.beside.moved.push(Moved::of(&who, None, now as i64 - has as i64));
        if to != by {
            let from = self.name(by);
            self.tell(to, format!("{from} changed your XP: you have {is}."));
        }
        self.tell(by, format!("{who} has {is} now."));
        Done::all(now.abs_diff(has))
    }
}
