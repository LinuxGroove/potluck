//! Which players here someone takes private messages (`/msg`) from, when it
//! isn't anyone: their friends, or whoever is in their party, as they chose
//! on Social's Privacy page (`Settings::inbox`). A younger player's are always
//! their friends' alone, and go only to them too. Friends and parties are kept by the market,
//! and only the player's own game knows theirs; the host, who sends
//! private lines on, knows only market handles. So the host tells that game a
//! print of each handle here (`Msg::Near`), the game finds the ones its
//! friends' (or party's) handles give, and answers with their ids (`Msg::Friends`).
//! The host never sees who else they're friends with, and the game isn't told
//! strangers' handles. A changed game could still try handles it knows of
//! against the prints, but only while it's here: each connection's prints
//! have a salt of their own, so they say nothing about any other.
//! Only friends both have said yes to count, never a request still waiting
//! or someone blocked.
//!
//! Not knowing counts as no: someone not signed in to the market, a market
//! that doesn't answer and a parent's chat turned off all leave nobody.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::net::{Net, Role};
use crate::settings::{Inbox, Settings};
use crate::share::{ShareJobs, Who};
use crate::ui::Focus;

/// The most players one answer names.
pub const MOST: usize = 512;
/// Seconds between looks at who's here.
const EVERY: f32 = 0.5;

/// What this game knows of its own player's friends here.
#[derive(Default)]
pub struct Pals {
    /// Who the host says is here, by print (a guest).
    pub near: Vec<(u32, String)>,
    /// What salts those prints.
    pub salt: String,
    /// Which players here this one takes private messages from, when it
    /// isn't anyone.
    pub here: HashSet<u32>,
    /// What the host was last told, and about whom.
    told: Option<(Vec<(u32, String)>, HashSet<u32>)>,
    /// Who it was told this player takes them from (an adult's choice).
    inbox: Inbox,
}

/// What a handle looks like to the game with this salt.
pub fn print(salt: &str, handle: &str) -> String {
    crate::share::sha256_hex(format!("potluck friend {salt} {}", handle.to_lowercase()).as_bytes())[..16].to_string()
}

/// This player's friends' handles, as the market last said: accepted ones
/// only (`share::Friends` keeps requests and blocks in lists of their own).
fn friends(focus: &Focus) -> Vec<&str> {
    if focus.live.seen > 0 {
        return focus.live.friends.iter().map(|f| f.handle.as_str()).collect();
    }
    focus.friends.iter().flat_map(|p| &p.friends).map(|f| f.handle.as_str()).collect()
}

/// The handles of whoever else is in this player's party.
fn party(focus: &Focus) -> Vec<&str> {
    focus.live.party.iter().flat_map(|p| &p.members).map(|m| m.handle.as_str()).collect()
}

/// Keeps `Net::pals` and the host's word on it up to date.
pub fn tick(time: Res<Time>, mut wait: Local<f32>, mut asked: Local<bool>, mut net: ResMut<Net>, focus: Option<Res<Focus>>, settings: Option<Res<Settings>>, shares: Option<Res<ShareJobs>>) {
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = EVERY;
    let net = &mut *net;
    if matches!(net.role, Role::Solo) {
        net.pals = Pals::default();
        *asked = false;
        return;
    }
    net.ask_friends(focus.as_ref().and_then(|f| f.account.as_ref()).map(|a| a.handle.as_str()).filter(|h| !h.is_empty()));
    let (Some(focus), Some(settings)) = (focus, settings) else { return };
    let inbox = settings.inbox();
    if !settings.young && net.pals.inbox != inbox && matches!(&net.role, Role::Client(c) if c.welcomed) {
        net.tell_inbox(inbox);
        net.pals.inbox = inbox;
        net.pals.told = None;
    }
    if inbox == Inbox::Anyone || !settings.chat {
        net.pals.here.clear();
    } else {
        // a game that has never heard of any friends asks once a world:
        // someone may have said yes since
        if let Some(shares) = shares.filter(|_| inbox == Inbox::Friends && !*asked && settings.age_asked && !settings.has_friends && focus.friends.is_none() && !settings.market.is_empty()) {
            *asked = true;
            shares.friends(&Who::of(&settings));
        }
        let mine = if inbox == Inbox::Party { party(&focus) } else { friends(&focus) };
        net.pals.here = match &net.role {
            Role::Host(_) => net.signed_in().into_iter().filter(|(_, h)| mine.iter().any(|m| m.eq_ignore_ascii_case(h))).map(|(id, _)| id).collect(),
            _ => {
                let prints: HashSet<String> = mine.iter().map(|h| print(&net.pals.salt, h)).collect();
                net.pals.near.iter().filter(|(_, p)| prints.contains(p)).map(|(id, _)| *id).collect()
            }
        };
    }
    if matches!(net.role, Role::Client(_)) && inbox != Inbox::Anyone {
        let now = (net.pals.near.clone(), net.pals.here.clone());
        if !now.0.is_empty() && net.pals.told.as_ref() != Some(&now) {
            net.tell_friends(now.1.iter().copied().collect());
            net.pals.told = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::share::{Asking, Friend, Friends};

    /// A request still waiting, either way, and someone blocked aren't
    /// friends, and a print says nothing under another connection's salt.
    #[test]
    fn only_accepted_friends_count() {
        let f = |h: &str| Friend { handle: h.into(), name: h.into() };
        let mut focus = Focus::default();
        assert!(friends(&focus).is_empty());
        focus.friends = Some(Friends { friends: vec![f("ada")], asking: vec![Asking { handle: "bo".into(), ..Default::default() }], asked: vec![f("fen")], blocked: vec![f("pat")], ..Default::default() });
        assert_eq!(friends(&focus), ["ada"]);
        assert_eq!(print("a1", "Ada"), print("a1", "ada"));
        assert_ne!(print("a1", "ada"), print("b2", "ada"));
    }
}
