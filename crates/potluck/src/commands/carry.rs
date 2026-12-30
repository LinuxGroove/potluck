//! Doing what the host decided a command does (`Answer`s), and telling
//! whoever sent it what came of it.

use super::{Answer, Do, Player, SeasonHow, TimeHow, DAY_TICKS};
use crate::chat::{Chat, Line, Source, CONSOLE};
use crate::net::{Msg, Net};
use crate::script::Scripts;

/// What a command came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Done {
    /// It did what it says.
    pub ok: bool,
    /// How many of what it changes it changed: things given, players sent.
    pub count: u32,
}

impl Done {
    pub fn all(count: u32) -> Done {
        Done { ok: true, count }
    }

    pub fn not() -> Done {
        Done { ok: false, count: 0 }
    }
}

/// What the host needs to do what it decided.
pub struct Hands<'a> {
    pub chat: &'a mut Chat,
    pub net: &'a mut Net,
    pub toasts: &'a mut crate::ui::Toasts,
    pub scripts: &'a mut Scripts,
    pub clock: &'a mut crate::render::Clock,
    pub heard: &'a mut crate::sound::Heard,
    pub log: &'a crate::cmdlog::CommandLog,
    /// Everyone here as the command found them.
    pub here: &'a [Player],
    /// The host's own player (or the console, while it runs a command).
    pub owner: Option<u32>,
    /// Whoever sent it hears how it went once, at the end: it's about many.
    pub quiet: Option<u32>,
    /// The last thing they'd have heard while quiet.
    pub unsaid: String,
    pub now: f64,
    pub voxels: &'a mut crate::world::Voxels,
    /// What it changes in the world, for `chat::run` to see through, and
    /// the commands that undoes.
    pub jobs: Vec<super::undo::Job>,
    pub undid: Vec<u64>,
    /// The settings it changed, and what an undo left as they'd been
    /// changed since.
    pub settings: Vec<super::settings::Was>,
    pub stayed: u32,
    /// The kept world this is, whose settings are kept with it.
    pub world: Option<&'a str>,
    /// It's a server, whose settings are in its `server.toml`.
    pub server: bool,
}

impl Hands<'_> {
    /// Does each of these in turn. It worked unless one of them didn't.
    pub fn carry(&mut self, answers: Vec<Answer>) -> Done {
        let mut done = Done::all(0);
        for a in answers {
            let d = self.one(a);
            done = Done { ok: done.ok && d.ok, count: done.count + d.count };
        }
        done
    }

    /// Does a command that's about several players, some of them
    /// `refused` already (why, for each), and tells whoever sent it how many
    /// it worked for, and the first reason it didn't.
    pub fn each(&mut self, who: u32, lines: Vec<Vec<Answer>>, refused: Vec<String>) -> Done {
        let all = lines.len() + refused.len();
        if all == 1 {
            return lines.into_iter().map(|a| self.carry(a)).next().unwrap_or(Done::not());
        }
        self.quiet = Some(who);
        let mut why = refused.into_iter().next().unwrap_or_default();
        let mut done = vec![];
        for a in lines {
            self.unsaid.clear();
            let d = self.carry(a);
            if !d.ok && why.is_empty() {
                why = std::mem::take(&mut self.unsaid);
            }
            done.push(d);
        }
        self.quiet = None;
        let worked = done.iter().filter(|d| d.ok).count();
        let mut text = if worked == all { format!("Done for all {all} players.") } else { format!("Done for {worked} of {all} players.") };
        if worked < all && !why.is_empty() {
            text += &format!(" The first refused: {why}");
        }
        self.tell(who, text);
        Done { ok: worked > 0, count: done.iter().map(|d| d.count).sum() }
    }

    /// A line on someone's screen, this game's own player's too.
    pub fn tell(&mut self, who: u32, text: impl Into<String>) {
        if self.quiet == Some(who) {
            self.unsaid = text.into();
            return;
        }
        if self.owner == Some(who) {
            self.toasts.push(text.into());
        } else {
            self.net.tell(who, &text.into());
        }
    }

    /// Changes who the world lets in, and says so, or why it couldn't.
    fn kept(&mut self, by: u32, change: impl FnOnce(&mut crate::door::Door) -> Result<(), String>, text: String) -> Done {
        match change(&mut self.net.door) {
            Ok(()) => {
                self.tell(by, text);
                Done::all(1)
            }
            Err(why) => {
                self.tell(by, why);
                Done::not()
            }
        }
    }

    fn name(&self, id: u32) -> String {
        self.here.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default()
    }

    fn survival(&self, id: u32) -> bool {
        self.here.iter().any(|p| p.id == id && p.survival)
    }

    fn one(&mut self, answer: Answer) -> Done {
        match answer {
            Answer::Private(line) => {
                self.private(line);
                Done::all(1)
            }
            Answer::Go { who, going } => {
                if self.owner == Some(who) {
                    self.chat.found.push(going);
                } else {
                    self.net.send_to(who, Msg::Found { name: going.name, at: going.at.to_array(), exact: going.exact, by: going.by });
                }
                Done::all(1)
            }
            // the host's own player is always an op, and never kept
            Answer::Powers { who, .. } | Answer::Fly { who, .. } if self.owner == Some(who) => Done::not(),
            Answer::Powers { who, op, kept } => {
                self.net.set_powers(who, op, kept);
                Done::all(1)
            }
            Answer::Fly { who, allowed } => {
                self.net.set_fly(who, allowed);
                Done::all(1)
            }
            Answer::Staff { who, on } => {
                self.net.set_staff(who, on);
                Done::all(1)
            }
            // read on another thread: `chat::run` shows it when it's found
            Answer::Log { who, find } => {
                self.chat.looking.push(crate::chat::Looking { who, console: None, found: std::sync::Mutex::new(self.log.look(find)) });
                Done::all(0)
            }
            Answer::Kick { who, by, why } => {
                let name = self.name(who);
                self.net.send_off(who, &if why.is_empty() { "You were sent out of this world.".to_string() } else { format!("You were sent out of this world: {why}") });
                self.tell(by, format!("Sent {name} off. /ban keeps somebody out."));
                Done::all(1)
            }
            Answer::Ban { who, by, why } => {
                let (name, handle) = (self.name(who), self.net.handle_of(who));
                let signed = handle.is_some();
                let ban = crate::door::Banned { handle, name: name.clone(), by: self.name(by), why, at: crate::hosting::now() };
                if let Err(e) = self.net.door.ban(ban) {
                    self.tell(by, e);
                    return Done::not();
                }
                let why = self.net.door.refuses(self.net.handle_of(who).as_deref(), &name).unwrap_or_default();
                self.net.send_off(who, &why);
                self.tell(by, if signed { format!("Banned {name}. /pardon {name} lets them back.") } else { format!("Banned the name {name}. They aren't signed in to the market, so another name gets them back in.") });
                Done::all(1)
            }
            Answer::BanHandle { handle, by, host } => {
                let here = self.here.iter().find(|p| self.net.handle_of(p.id).is_some_and(|h| h.eq_ignore_ascii_case(&handle)));
                if let Some(p) = here {
                    self.tell(by, format!("{} is here: /ban {}.", p.name, p.name));
                    return Done::not();
                }
                // an op who's away is still an op, as `/ban NAME` has it for one who's here
                if !host && self.net.rules().is_some_and(|r| r.is_op(Some(&handle), "")) {
                    self.tell(by, format!("@{handle} is an op: only whoever owns this world can ban them."));
                    return Done::not();
                }
                let ban = crate::door::Banned { handle: Some(handle.clone()), by: self.name(by), at: crate::hosting::now(), ..Default::default() };
                self.kept(by, |d| d.ban(ban), format!("Banned @{handle}. /pardon {handle} lets them in."))
            }
            Answer::Pardon { who, by } if who.is_empty() => {
                let text = self.net.door.banned();
                self.tell(by, text);
                Done::all(0)
            }
            Answer::Pardon { who, by } => match self.net.door.pardon(&who) {
                Ok(name) => {
                    self.tell(by, format!("{name} may come back."));
                    Done::all(1)
                }
                Err(why) => {
                    self.tell(by, why);
                    Done::not()
                }
            },
            Answer::Allow { who, by, .. } if who.is_empty() => {
                let text = self.net.door.list();
                self.tell(by, text);
                Done::all(0)
            }
            Answer::Allow { who, on, by } => {
                let listed = self.net.rules().is_some_and(|r| r.join == crate::hosting::Join::List);
                let text = match (on, listed) {
                    (true, true) => format!("@{who} may come in."),
                    (true, false) => format!("@{who} is on the list. It isn't used now: this world lets in more than its list."),
                    (false, _) => format!("@{who} is off the list."),
                };
                self.kept(by, |d| d.allow(&who, on), text)
            }
            Answer::Say { by, words, plain } => {
                let line = Line { id: self.chat.take_id(), name: self.name(by).chars().take(20).collect(), from: Source::World, text: words, place: None, young: false, to: None, plain, at: crate::hosting::now() };
                self.net.send_chat(&line);
                self.chat.keep(line, self.now);
                Done::all(1)
            }
            Answer::Sound { to, name } => {
                let play = crate::sound::Play { name: name.into(), at: None, volume: 0.8, pitch: 1.0, caption: None };
                if self.owner == Some(to) {
                    self.heard.0.push(play);
                } else {
                    self.net.send_sound(to, play);
                }
                Done::all(1)
            }
            // the console has no chat box, so it reads them with its answer
            Answer::Own { who: CONSOLE, what } => {
                if let Do::Lines(lines) = what {
                    for (how, what) in lines {
                        self.toasts.push(format!("{how}: {what}"));
                    }
                }
                Done::all(0)
            }
            Answer::Own { who, what } => {
                if self.owner == Some(who) {
                    self.chat.doing.push(what);
                } else {
                    self.net.send_to(who, Msg::Do(what));
                }
                Done::all(0)
            }
            Answer::Vital { to, by, feed } => {
                let who = self.name(to);
                if !self.survival(to) {
                    self.tell(by, format!("{who} is in creative: they're always well."));
                    return Done::not();
                }
                self.scripts.command(to, if feed { "feed" } else { "heal" });
                self.tell(by, format!("{} {who}.", if feed { "Fed" } else { "Healed" }));
                Done::all(1)
            }
            Answer::Kit { to, by } => self.kit(to, by),
            Answer::Give { to, thing, n, by } => self.give(to, thing, n, by),
            Answer::Time { who, how } => {
                let text = match how {
                    TimeHow::Query => format!("The time is {} of {}.", super::ticks_of(self.clock.time), DAY_TICKS as u32),
                    TimeHow::Set(t) | TimeHow::Add(t) => {
                        let to = if matches!(how, TimeHow::Add(_)) { (self.clock.time + t).rem_euclid(1.0) } else { t };
                        self.clock.time = to;
                        self.scripts.set_day(to);
                        self.net.broadcast_time(to);
                        format!("The time is {}.", super::ticks_of(to))
                    }
                };
                self.tell(who, text);
                Done::all(0)
            }
            Answer::Weather { who, kind, strength, seconds } => {
                // MC picks a while when none is said: ten to twenty minutes
                let seconds = seconds.unwrap_or(600.0 + (self.now * 1000.0).fract() as f32 * 600.0);
                self.scripts.hold_weather(kind, strength, seconds);
                let word = if kind == crate::sky::Kind::Storm { "thunder" } else { kind.name() };
                self.tell(who, format!("The weather is {word} for {} minutes.", (seconds / 60.0).ceil() as u32));
                Done::all(0)
            }
            Answer::Season { who, how } => {
                let text = match how {
                    SeasonHow::Set(s) => {
                        self.scripts.lock_season(Some(s));
                        format!("The season is {} until /season set auto.", s.name())
                    }
                    SeasonHow::Auto => {
                        self.scripts.lock_season(None);
                        "The seasons go by the days again.".to_string()
                    }
                    SeasonHow::Query => {
                        let s = self.scripts.sky();
                        format!("It's {}{}.", s.season.name(), if self.scripts.season_locked().is_some() { ", held" } else { "" })
                    }
                };
                self.tell(who, text);
                Done::all(0)
            }
            Answer::AiControl { who, how } => {
                let text = self.net.ai_control(how);
                self.tell(who, text);
                Done::all(0)
            }
            Answer::Blocks { by, job } => {
                use super::undo::{MAX_CHANGE, MAX_WORK};
                let why = if self.chat.work.len() >= MAX_WORK {
                    "The world's still busy with the last ones: wait a moment."
                } else if self.jobs.iter().map(|j| j.size()).sum::<i64>() + job.size() > MAX_CHANGE {
                    "That's more than 32,768 blocks at once."
                } else {
                    self.jobs.push(job);
                    return Done::all(0);
                };
                self.tell(by, why);
                Done::not()
            }
            Answer::Setting { by, name, to } => self.setting(by, name, to),
            Answer::Undo { by, which } => {
                use super::undo::{confirm, show, Which, MAX_WORK};
                let said = if which != Which::Confirm {
                    show(self.log, self.voxels, self.set(), which, self.now).map(|(shown, text)| {
                        self.chat.undoing.insert(by, shown);
                        self.tell(by, text);
                    })
                } else if self.chat.work.len() >= MAX_WORK || self.chat.work.iter().any(|w| !w.undid.is_empty()) {
                    Err("The world's still busy with the last ones: wait a moment.".into())
                } else if !self.jobs.is_empty() {
                    Err("Once is enough.".into())
                } else {
                    confirm(self.log, self.chat.undoing.remove(&by), self.set(), self.now).and_then(|back| {
                        self.put_settings(back.set)?;
                        (self.jobs, self.undid, self.stayed) = (back.jobs, back.undid, back.stayed);
                        Ok(())
                    })
                };
                match said {
                    Ok(()) => Done::all(0),
                    Err(why) => {
                        self.tell(by, why);
                        Done::not()
                    }
                }
            }
            Answer::Home { who } => {
                self.scripts.command(who, "home");
                Done::all(1)
            }
            Answer::Find { who } => {
                self.scripts.command(who, "find");
                Done::all(0)
            }
            Answer::Portal { who, to } => {
                self.net.portal_asks.push((who, to));
                Done::all(1)
            }
            Answer::Worlds { who } => {
                let text = self.worlds(who);
                self.tell(who, text);
                Done::all(0)
            }
            Answer::Tell { who, text } => {
                self.tell(who, text);
                Done::all(0)
            }
        }
    }

    fn give(&mut self, to: u32, thing: crate::items::Thing, n: u32, by: u32) -> Done {
        let who = self.name(to);
        let what = crate::items::name(thing);
        if !self.survival(to) {
            self.tell(by, format!("{who} is in creative: they have everything already."));
            return Done::not();
        }
        let got = self.scripts.give_to(to, thing, n);
        if got == 0 {
            self.tell(by, format!("{who} has no room for {what}."));
            return Done::not();
        }
        if to != by {
            let from = self.name(by);
            self.tell(to, format!("{from} gave you {got} {what}."));
        }
        self.tell(by, if got < n { format!("Gave {who} {got} {what}: that's all that fit.") } else { format!("Gave {who} {got} {what}.") });
        Done::all(got)
    }

    fn kit(&mut self, to: u32, by: u32) -> Done {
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
        if to != by {
            self.tell(to, format!("Your starting kit: {}.", got.join(", ")));
        }
        self.tell(by, format!("Gave {who} the kit: {}.", got.join(", ")));
        Done::all(got.len() as u32)
    }

    /// The worlds on this server, as `/worlds` says them.
    fn worlds(&self, who: u32) -> String {
        let Some(link) = self.net.rules().and_then(|r| r.link.clone()) else { return "This server has one world.".into() };
        let (list, ..) = link.views(self.net.young_of(who), self.net.op_of(who));
        let words: Vec<String> = list
            .iter()
            .map(|v| {
                let how = if v.here {
                    "you're here".to_string()
                } else if v.state.word().is_empty() {
                    format!("{} playing", v.players)
                } else {
                    format!("{} playing, {}", v.players, v.state.word())
                };
                format!("{} ({how})", v.name)
            })
            .collect();
        if words.is_empty() { "This server has no other worlds.".into() } else { format!("Worlds: {}. /world NAME goes there.", words.join(", ")) }
    }

    /// A private line goes to the one it's for and back to who sent it; the
    /// host keeps it too, for a server's log, never for joiners.
    fn private(&mut self, line: Line) {
        let ends = [if let Source::Player(id) = line.from { Some(id) } else { None }, line.to.as_ref().map(|t| t.id)];
        for pid in ends.into_iter().flatten().filter(|p| Some(*p) != self.owner) {
            self.net.send_chat_to(pid, vec![line.clone()]);
        }
        self.chat.keep(line, self.now);
    }
}
