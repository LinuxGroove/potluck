//! One world of a server of many (`portals`, `supervisor`): what it tells
//! its supervisor and hears back. Players going through portals get a
//! ticket and `Msg::Go`; a world that's asleep is woken while they wait;
//! every player hears the portals as they stand (`Msg::Portals`); and the
//! server's staff reach in with broadcasts, commands, kicks and maintenance.
//! A world hosted from a game, or a server of one world, never has this.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;

use crate::net::{Msg, Net, Role};
use crate::portals::{Dest, Link, Portal, State, Up, View, WorldStatus};

/// How often a world says how it is.
const STATUS_EVERY: f32 = 2.0;
/// How long a player waits for a world to wake before giving up.
const WAKE_WAIT: f32 = 90.0;
/// Status periods over the tick budget before anyone is told.
const OVER_WARN: u32 = 12;

#[derive(Resource)]
pub struct Travel {
    pub link: Link,
    pub max_players: usize,
    since: f32,
    /// What each player was last sent, so only changes go out.
    told: BTreeMap<u32, Vec<View>>,
    /// Players waiting for a world to wake: (player, portal id, seconds waited).
    waiting: Vec<(u32, String, f32)>,
    /// Frame times since the last status, in ms: sum, most, count.
    frames: (f32, f32, u32),
    /// Who was here last frame, by name, for inventory groups.
    here: BTreeSet<String>,
    /// Status periods in a row this world went over its tick budget.
    over: u32,
}

impl Travel {
    pub fn new(link: Link, max_players: usize) -> Travel {
        Travel { link, max_players, since: STATUS_EVERY, told: BTreeMap::new(), waiting: vec![], frames: (0.0, 0.0, 0), here: BTreeSet::new(), over: 0 }
    }

    /// The supervisor asked this world to save and stop.
    pub fn stopping(&self) -> bool {
        self.link.state.lock().unwrap().stop
    }
}

/// A group's portal stands for one of its worlds: for a pool of mini game
/// worlds (any member says where its round is), the fullest one still
/// filling a round, else one already waking, else one asleep to wake, else
/// the least busy (to watch a round); for other groups, the least busy open
/// world, or one asleep. Any other portal stands for itself.
pub fn pick(list: &[Portal], p: &Portal) -> Option<Portal> {
    let Dest::Group(g) = &p.to else { return Some(p.clone()) };
    let mut members: Vec<&Portal> = list.iter().filter(|q| &q.group == g && !matches!(q.to, Dest::Group(_))).collect();
    members.sort_by(|a, b| a.id.cmp(&b.id));
    let load = |q: &&Portal| if q.max == 0 { 0.0 } else { q.players as f32 / q.max as f32 };
    let least_busy = |ms: &[&Portal]| ms.iter().filter(|q| q.state == State::Open).min_by(|a, b| load(a).total_cmp(&load(b))).map(|q| (*q).clone());
    let asleep = |ms: &[&Portal]| ms.iter().find(|q| q.state == State::Asleep).map(|q| (*q).clone());
    if members.iter().any(|q| !q.round.is_empty()) {
        let filling = members.iter().filter(|q| q.state == State::Open && matches!(q.round.as_str(), "waiting" | "starting")).max_by(|a, b| a.players.cmp(&b.players).then_with(|| b.id.cmp(&a.id)));
        if let Some(q) = filling {
            return Some((*q).clone());
        }
        // a copy waking (or just woken, with no round yet) takes the next players
        if let Some(q) = members.iter().find(|q| q.state == State::Waking || (q.state == State::Open && q.round.is_empty())) {
            return Some((*q).clone());
        }
        return asleep(&members).or_else(|| least_busy(&members));
    }
    least_busy(&members).or_else(|| asleep(&members))
}

/// Sends a player through a portal: a ticket signed by this server for the
/// world (or remote server) it goes to, and where that is.
pub fn go_msg(link: &Link, to: &Portal, name: &str, handle: Option<&str>, young: bool, op: bool) -> Result<Msg, String> {
    if let Some(why) = crate::portals::why_not(to, young, op) {
        return Err(why);
    }
    let list = link.state.lock().unwrap().portals.clone();
    let to = pick(&list, to).ok_or_else(|| format!("None of {}'s worlds is open just now.", to.name))?;
    if let Some(why) = crate::portals::why_not(&to, young, op) {
        return Err(why);
    }
    let Some(signer) = &link.signer else { return Err("This world can't send players on just now.".into()) };
    let (world, aud) = match &to.to {
        Dest::Local(id) => (id.clone(), id.clone()),
        // a world named on the other server: its front sends them on
        Dest::Remote(a) => {
            let (addr, world) = crate::portals::remote_parts(a);
            (world.to_string(), addr.to_string())
        }
        Dest::Group(_) => return Err("That portal goes nowhere.".into()),
    };
    let ticket = signer.ticket(&aud, name, handle, young, &link.here());
    let address = match &to.to {
        Dest::Remote(a) => crate::portals::remote_parts(a).0.to_string(),
        _ => to.address.clone(),
    };
    Ok(Msg::Go { address, note: format!("Off to {}...", to.name), world, ticket: Some(ticket) })
}

/// This process's resident memory, in MB (Linux; 0 elsewhere).
fn rss_mb() -> f32 {
    let pages = std::fs::read_to_string("/proc/self/statm").ok().and_then(|t| t.split_whitespace().nth(1).and_then(|n| n.parse::<f32>().ok())).unwrap_or(0.0);
    pages * 4096.0 / (1024.0 * 1024.0)
}

/// Each frame on a world of many: portals, staff, status.
#[allow(clippy::too_many_arguments)]
pub fn travel(
    time: Res<Time>,
    travel: Option<ResMut<Travel>>,
    mut net: ResMut<Net>,
    mut chat: ResMut<crate::chat::Chat>,
    herd: Res<crate::creatures::Herd>,
    lib: Res<crate::creations::Library>,
    scripts: Res<crate::script::Scripts>,
) {
    let Some(mut t) = travel else { return };
    if !matches!(net.role, Role::Host(_)) {
        return;
    }
    let dt = time.delta_secs();
    let ms = time.delta_secs() * 1000.0;
    t.frames = (t.frames.0 + ms, t.frames.1.max(ms), t.frames.2 + 1);
    let link = t.link.clone();

    // who's here, as the host knows them
    let players: Vec<(u32, String, Option<String>, bool, bool, bool)> = net.remote_players().iter().map(|p| (p.id, p.name.clone(), p.handle.clone(), p.young, p.op, p.ai)).collect();

    // the staff: lines, commands, players sent away
    let (broadcasts, commands, kicks, group, dir) = {
        let mut s = link.state.lock().unwrap();
        (std::mem::take(&mut s.broadcasts), std::mem::take(&mut s.commands), std::mem::take(&mut s.kicks), s.inventory_group.clone(), s.groups_dir.clone())
    };
    chat.broadcasts.extend(broadcasts);
    chat.console.extend(commands);
    let replies = std::mem::take(&mut chat.console_replies);
    if !replies.is_empty() {
        let mut s = link.state.lock().unwrap();
        for (id, text) in replies {
            s.outbox.push(Up::Reply { id, text });
        }
    }
    for (name, why) in kicks {
        for (pid, n, ..) in &players {
            if n.to_lowercase() == name.to_lowercase() {
                net.send_to(*pid, Msg::Refused(why.clone()));
            }
        }
    }

    // an inventory group: what each player carries follows them to its other worlds
    if let (false, Some(dir)) = (group.is_empty(), &dir) {
        let now: BTreeSet<String> = players.iter().map(|p| p.1.clone()).collect();
        let sh = scripts.shared.lock().unwrap();
        for gone in t.here.difference(&now) {
            if let Some(c) = sh.store.carried.get(gone) {
                crate::portals::inventory::put(dir, &group, gone, c.clone());
            }
        }
        drop(sh);
        t.here = now;
    }

    // what creations see of the portals (`@potluck/portals`), and players they sent
    {
        let here = link.here().to_string();
        let list: Vec<crate::script::PortalInfo> = link
            .state
            .lock()
            .unwrap()
            .portals
            .iter()
            .filter(|p| !p.hidden || p.lobby)
            .map(|p| crate::script::PortalInfo {
                id: p.id.clone(),
                name: p.name.clone(),
                about: p.about.clone(),
                state: format!("{:?}", p.state).to_lowercase(),
                players: p.players,
                max: p.max,
                mode: p.mode.clone(),
                all_ages: p.all_ages,
                colour: p.colour.clone(),
                here: p.id == here || matches!(&p.to, Dest::Local(id) if *id == here),
                lobby: p.lobby,
                plaza: p.plaza,
                game: p.game || !p.round.is_empty(),
                danger: p.danger.clone(),
            })
            .collect();
        let mut sh = scripts.shared.lock().unwrap();
        if sh.portal_list != list {
            sh.portal_list = list;
        }
        net.portal_asks.append(&mut sh.portal_sends);
    }

    // scores creations kept here go to the supervisor, which keeps the
    // server's boards (a pool's copies add up) and sends them on
    {
        let mut sh = scripts.shared.lock().unwrap();
        // by market code, or the base game's own by id; others can't be posted
        let kept: Vec<crate::portals::Scored> = sh
            .scores_out
            .get_or_insert_with(Vec::new)
            .drain(..)
            .filter_map(|mut k| {
                let c = lib.list.get(&k.creation)?;
                k.creation = if c.origin == crate::creations::Origin::Base { format!("base:{}", k.creation) } else { format!("code:{}", c.code.clone()?) };
                Some(k)
            })
            .collect();
        drop(sh);
        if !kept.is_empty() {
            link.state.lock().unwrap().outbox.push(Up::Scores(kept));
        }
    }

    // players going through portals
    let asks = std::mem::take(&mut net.portal_asks);
    for (pid, what) in asks {
        let Some((_, name, handle, young, op, _)) = players.iter().find(|p| p.0 == pid).cloned() else { continue };
        let Some(p) = link.find(&what) else {
            net.tell(pid, &format!("There's no world called {what} here."));
            continue;
        };
        if p.id == link.here() || matches!(&p.to, Dest::Local(id) if *id == link.here()) {
            net.tell(pid, &format!("You're in {} already.", p.name));
            continue;
        }
        if let Some(why) = crate::portals::why_not(&p, young, op) {
            net.tell(pid, &why);
            continue;
        }
        let list = link.state.lock().unwrap().portals.clone();
        let Some(to) = pick(&list, &p) else {
            net.tell(pid, &format!("None of {}'s worlds is open just now.", p.name));
            continue;
        };
        if matches!(to.state, State::Asleep | State::Waking) {
            link.state.lock().unwrap().outbox.push(Up::Wake(to.id.clone()));
            net.tell(pid, &format!("{} is waking up...", to.name));
            t.waiting.retain(|w| w.0 != pid);
            t.waiting.push((pid, to.id.clone(), 0.0));
            continue;
        }
        send(&mut net, &link, &to, pid, &name, handle.as_deref(), young, op, &group, dir.as_deref(), &scripts);
    }
    // and those waiting for a world to wake
    let mut still = vec![];
    for (pid, id, waited) in std::mem::take(&mut t.waiting) {
        let Some((_, name, handle, young, op, _)) = players.iter().find(|p| p.0 == pid).cloned() else { continue };
        let Some(to) = link.find(&id) else { continue };
        match to.state {
            State::Open => send(&mut net, &link, &to, pid, &name, handle.as_deref(), young, op, &group, dir.as_deref(), &scripts),
            State::Asleep | State::Waking | State::Unknown if waited + dt < WAKE_WAIT => still.push((pid, id, waited + dt)),
            _ => net.tell(pid, &format!("{} didn't wake up. Try again in a minute.", to.name)),
        }
    }
    t.waiting = still;

    // every player sees the portals as they stand now
    let changed = std::mem::take(&mut link.state.lock().unwrap().changed);
    t.told.retain(|pid, _| players.iter().any(|p| p.0 == *pid));
    for (pid, _, _, young, op, _) in &players {
        if !changed && t.told.contains_key(pid) {
            continue;
        }
        let (list, lobby, back) = link.views(*young, *op);
        if t.told.get(pid) != Some(&list) {
            net.send_to(*pid, Msg::Portals { list: list.clone(), lobby, back, map: link.has_map() });
            t.told.insert(*pid, list);
        }
    }

    // how this world is doing, every few seconds
    t.since += dt;
    if t.since >= STATUS_EVERY {
        t.since = 0.0;
        let humans = players.iter().filter(|p| !p.5).count();
        let round = scripts.shared.lock().unwrap().round.clone();
        let status = {
            let s = link.state.lock().unwrap();
            WorldStatus {
                players: players.len(),
                max: t.max_players,
                humans,
                names: players.iter().map(|p| p.1.clone()).collect(),
                handles: players.iter().filter(|p| !p.3 && !p.5).filter_map(|p| p.2.clone()).collect(),
                young: players.iter().filter(|p| p.3).count(),
                tick_ms: if t.frames.2 > 0 { t.frames.0 / t.frames.2 as f32 } else { 0.0 },
                tick_ms_max: t.frames.1,
                rss_mb: rss_mb(),
                bytes_per_second: 0,
                creatures: herd.bodies.len(),
                creations: lib.running.len(),
                came: s.came,
                went: s.went,
                round,
            }
        };
        t.frames = (0.0, 0.0, 0);
        // over its tick budget a while: say so in the log and to the ops here
        let budget = link.state.lock().unwrap().tick_budget_ms;
        if budget > 0.0 && status.tick_ms > budget {
            t.over += 1;
            if t.over == OVER_WARN {
                let line = format!("This world has run over its tick budget for a while ({:.1} ms a tick of {budget:.1}).", status.tick_ms);
                eprintln!("potluck-server: {line}");
                for p in players.iter().filter(|p| p.4) {
                    net.tell(p.0, &line);
                }
            }
        } else {
            t.over = 0;
        }
        let mut s = link.state.lock().unwrap();
        s.came = 0;
        s.went = 0;
        s.outbox.push(Up::Status(status));
    }
}

#[allow(clippy::too_many_arguments)]
fn send(net: &mut Net, link: &Link, to: &Portal, pid: u32, name: &str, handle: Option<&str>, young: bool, op: bool, group: &str, dir: Option<&std::path::Path>, scripts: &crate::script::Scripts) {
    match go_msg(link, to, name, handle, young, op) {
        Ok(go) => {
            // what they carry goes ahead of them to the group's next world
            if let (false, Some(dir)) = (group.is_empty(), dir) {
                if let Some(c) = scripts.shared.lock().unwrap().store.carried.get(name) {
                    crate::portals::inventory::put(dir, group, name, c.clone());
                }
            }
            link.state.lock().unwrap().went += 1;
            net.send_to(pid, go);
        }
        Err(why) => net.tell(pid, &why),
    }
}

/// A player arriving in a world of an inventory group carries what they
/// carried in its last world (called as they're let in).
pub fn bring_pockets(link: &Link, name: &str, scripts: &crate::script::Scripts) {
    let (group, dir) = {
        let s = link.state.lock().unwrap();
        (s.inventory_group.clone(), s.groups_dir.clone())
    };
    let (false, Some(dir)) = (group.is_empty(), dir) else { return };
    if let Some(c) = crate::portals::inventory::take(&dir, &group, name) {
        let mut sh = scripts.shared.lock().unwrap();
        sh.store.carried.insert(name.to_string(), c);
        sh.store.dirty = true;
    }
}
