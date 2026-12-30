//! Which players here are a younger player's friends, so that their private
//! messages (`/msg`) go only between them. Friends are kept by the market,
//! and only the younger player's own game knows theirs; the host, who sends
//! private lines on, knows only market handles. So the host tells that game a
//! print of each handle here (`Msg::Near`), the game finds the ones its
//! friends' handles give, and answers with their ids (`Msg::Friends`).
//! Neither side learns a name it didn't have: the host never sees who else
//! they're friends with, and the game can't read a stranger's handle.
//!
//! Not knowing counts as no: someone not signed in to the market, a market
//! that doesn't answer and a parent's chat turned off all leave nobody.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::net::{Net, Role};
use crate::settings::Settings;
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
    /// Which players here are friends, when this player is younger.
    pub here: HashSet<u32>,
    /// What the host was last told, and about whom.
    told: Option<(Vec<(u32, String)>, HashSet<u32>)>,
}

/// What a handle looks like to the game of the player with this id here.
pub fn print(to: u32, handle: &str) -> String {
    crate::share::sha256_hex(format!("potluck friend {to} {}", handle.to_lowercase()).as_bytes())[..16].to_string()
}

/// This player's friends' handles, as the market last said.
fn friends(focus: &Focus) -> Vec<&str> {
    if focus.live.seen > 0 {
        return focus.live.friends.iter().map(|f| f.handle.as_str()).collect();
    }
    focus.friends.iter().flat_map(|p| &p.friends).map(|f| f.handle.as_str()).collect()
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
    if !settings.young || !settings.chat {
        net.pals.here.clear();
    } else {
        // a game that has never heard of any friends asks once a world:
        // someone may have said yes since
        if let Some(shares) = shares.filter(|_| !*asked && settings.age_asked && !settings.has_friends && focus.friends.is_none() && !settings.market.is_empty()) {
            *asked = true;
            shares.friends(&Who::of(&settings));
        }
        let mine = friends(&focus);
        net.pals.here = match &net.role {
            Role::Host(_) => net.signed_in().into_iter().filter(|(_, h)| mine.iter().any(|m| m.eq_ignore_ascii_case(h))).map(|(id, _)| id).collect(),
            _ => {
                let prints: HashSet<String> = mine.iter().map(|h| print(net.my_id, h)).collect();
                net.pals.near.iter().filter(|(_, p)| prints.contains(p)).map(|(id, _)| *id).collect()
            }
        };
    }
    if matches!(net.role, Role::Client(_)) && settings.young {
        let now = (net.pals.near.clone(), net.pals.here.clone());
        if !now.0.is_empty() && net.pals.told.as_ref() != Some(&now) {
            net.tell_friends(now.1.iter().copied().collect());
            net.pals.told = Some(now);
        }
    }
}
