//! Settings, kept as TOML in the player's data folder, and where that folder is.

use std::path::PathBuf;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Resource, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// The name friends see.
    pub name: String,
    pub mouse_sensitivity: f32,
    pub stick_sensitivity: f32,
    pub invert_y: bool,
    pub fov: f32,
    /// "low", "medium", "high" or "ultra" (`render::Tier`).
    pub lighting: String,
    /// Whether the player has picked a lighting tier themselves. Until they
    /// have, a computer with only Intel's integrated graphics and a handheld
    /// start on Low (`render::intel_integrated_only`, `render::handheld`).
    pub lighting_chosen: bool,
    /// The tier this run started with, which the setting only reaches on the
    /// next start (the sky, materials and view are made once).
    #[serde(skip)]
    pub lighting_running: String,
    /// How much of the touch controls shows: "faint", "clear" or "bold".
    pub touch_glass: String,
    /// The game server: signing in, and share codes made before the market.
    pub server: String,
    /// The market, where creations are shared and remixed.
    pub market: String,
    /// A random id for signing in to the game server, made on first run.
    pub device: String,
    /// Survive (health, breaking takes time, blocks run out) or Build.
    pub survival: bool,
    /// The player's own choice of `survival`, while the world they're in
    /// keeps them in another mode (a server's `mode`, or an op's
    /// `/gamemode`): what's saved, and what they go back to on leaving.
    #[serde(skip)]
    pub mask: Option<crate::video::Mask>,
    /// The uniform the game being played has them in (`stage`). Not kept.
    #[serde(skip)]
    pub dress: Option<crate::stage::Dress>,
    #[serde(skip)]
    pub own_survival: Option<bool>,
    /// Holding Ctrl sprints, instead of a press turning sprint on and off.
    pub sprint_hold: bool,
    /// Watching: floating through everything, touching nothing (`/gamemode
    /// spectator`). Not kept between runs.
    #[serde(skip)]
    pub spectator: bool,
    /// The player was asked their age, the first time they went online.
    pub age_asked: bool,
    /// The look is kept on the market with the account, so a device that
    /// links to it wears it too: on once this device has made a link code
    /// or linked (nothing goes online before the player asks).
    pub skin_sync: bool,
    /// Under 13: sharing by code only, with friends; only all-ages servers
    /// from the market; no suggestions to strangers.
    pub young: bool,
    /// A parent can turn sharing off.
    pub sharing: bool,
    /// A parent can turn off joining servers from the market's list.
    pub servers: bool,
    /// The parent's PIN, hashed with this device's id. Empty: no PIN yet.
    pub parent_pin: String,
    /// Creations' actions moved to other buttons, by `creation/action`.
    pub bindings: std::collections::BTreeMap<String, Binding>,
    /// The game's own controls moved to other keys or mouse buttons, by
    /// action id (`keymap::ACTIONS`).
    pub keys: std::collections::BTreeMap<String, String>,
    /// The game's own controls moved to other pad buttons, by action id
    /// (`keymap::PAD_ACTIONS`).
    pub pad_keys: std::collections::BTreeMap<String, String>,
    /// How loud everything is, 0 to 1.
    pub volume: f32,
    /// How loud the music is, 0 to 1, of the sound volume.
    pub music: f32,
    /// Words on the screen for sounds, and which side they're on.
    pub subtitles: bool,
    /// Keeps moving pictures (fire, lit furnaces) still; weather's lightning
    /// will heed it too.
    pub reduce_flashing: bool,
    /// The screen's edges go red for a moment when you're hurt.
    pub hurt_flash: bool,
    /// The arm you see holding things on your screen is the left one.
    pub left_handed: bool,
    /// Names over players and words over creatures (never through walls).
    pub name_tags: bool,
    /// The next goal to do, at the top left while playing.
    pub next_goal: bool,
    /// Whether a game may move, restyle or replace parts of the HUD; off
    /// keeps Potluck's own.
    pub game_huds: bool,
    /// A hurt pushes you back a little.
    pub knockback: bool,
    /// How health and hunger show: "icons" (hearts and drumsticks),
    /// "numbers" (20/20) or "bars".
    pub vitals: String,
    /// Whether the health and hunger icons shake while low. Reduce flashing
    /// keeps them still too.
    pub vitals_shake: bool,
    /// Fill the screen, or play in a window (F11 switches).
    pub fullscreen: bool,
    /// The dev bridge: coding helpers on this computer can reload, test and
    /// look at creations (`bridge.rs`). Off unless turned on.
    pub dev_bridge: bool,
    /// A coding helper may publish without the game asking again, once it
    /// has asked the player itself, each time (`bridge.rs`). Off unless turned on.
    pub dev_bridge_publish: bool,
    /// The minimap in the corner: "off", "near", "middle" or "far".
    pub minimap: String,
    /// The minimap turns with you (true) or keeps north up.
    pub minimap_turns: bool,
    /// Waypoints' names and distances over the world.
    pub waypoint_labels: bool,
    /// Streamer mode: other players show as "Player 12", chat is hidden and
    /// codes and addresses are covered, for playing where others watch.
    pub streamer: bool,
    /// Ground arrows leading to a story goal's place (story mode):
    /// "main" (the default, main story only), "all" or "off".
    pub story_arrows: String,
    /// A parent can turn chat off: no lines shown, none sent.
    pub chat: bool,
    /// Bad language in chat is starred out. On unless a player who isn't
    /// younger turns it off; ask `hides_words`, which knows younger players.
    pub chat_filter: bool,
    /// A parent can keep a younger player's chat to quick lines (and
    /// commands). Off, as it starts, they type their own.
    pub young_quick_lines: bool,
    /// Who may send this player private messages, once they're 13
    /// (`Settings::inbox`).
    pub inbox: Inbox,
    /// Who may join this player's world when they share it from home:
    /// "friends" or "code" (anyone with the code).
    pub world_who: String,
    /// Has friends on the market, so the game asks who's on (`party.rs`).
    pub has_friends: bool,
    /// Worlds shared from home always go through LinuxGroove's relay, so
    /// friends never see this computer's address. On for younger players.
    pub through_relay: bool,
    /// Show this player (name and a rough place, a few minutes late) on
    /// the public map of worlds that have one. Off unless they turn it on;
    /// never for younger players.
    pub on_map: bool,
    /// A parent can turn off sharing worlds from home.
    pub share_worlds: bool,
    /// A parent can turn off joining friends' worlds from home.
    pub join_worlds: bool,
    /// A younger player's new friends need a parent's OK (their PIN) first.
    pub friends_ok: bool,
    /// A younger player may play in worlds running creations the market
    /// hasn't checked for every age (a friend's own, say). Off unless a
    /// parent turns it on.
    pub unchecked: bool,
    /// The look this player made in the look maker (`skins::Made::code`),
    /// kept while they wear another, so Your look still offers it.
    pub made: Option<String>,
    /// The ids of the pieces this player wears over their look (`pieces`): drafts
    /// kept in `pieces/`. Only this player's own game draws them for now.
    pub pieces: Vec<String>,
    /// The tag worn on the back (`tagpass`): "" for none, "own", "linuxgroove"
    /// or "potluck", and the market's pass that backs it (kept from the last
    /// time the game asked, good for a day).
    pub tag_choice: String,
    pub tag_pass: String,
    /// The colors picked lately in the look maker's picker, newest first (`rrggbb`).
    pub recent_colours: Vec<String>,
    /// How this player looks to everyone (`skins`), as they chose it on
    /// Your look. None until they do: then the game picks one from this
    /// device's id (`look`), and the game asks them first.
    pub skin: Option<crate::skins::SkinId>,
}

/// A creation's action on buttons the player chose.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Binding {
    pub pad: String,
    pub keys: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: default_name(),
            mouse_sensitivity: 1.0,
            stick_sensitivity: 1.0,
            invert_y: false,
            fov: 90.0,
            lighting: "medium".into(),
            lighting_chosen: false,
            lighting_running: String::new(),
            touch_glass: "bold".into(),
            server: crate::share::DEFAULT_SERVER.into(),
            market: crate::share::DEFAULT_MARKET.into(),
            device: String::new(),
            survival: false,
            mask: None,
            dress: None,
            own_survival: None,
            sprint_hold: false,
            spectator: false,
            age_asked: false,
            skin_sync: false,
            young: false,
            sharing: true,
            servers: true,
            parent_pin: String::new(),
            bindings: Default::default(),
            keys: Default::default(),
            pad_keys: Default::default(),
            volume: 0.8,
            music: 0.35,
            subtitles: false,
            reduce_flashing: false,
            hurt_flash: true,
            left_handed: false,
            name_tags: false,
            next_goal: true,
            game_huds: true,
            knockback: true,
            vitals: "icons".into(),
            vitals_shake: true,
            fullscreen: true,
            dev_bridge: false,
            dev_bridge_publish: false,
            minimap: "middle".into(),
            minimap_turns: false,
            waypoint_labels: true,
            streamer: false,
            story_arrows: "main".into(),
            chat: true,
            chat_filter: true,
            young_quick_lines: false,
            inbox: Inbox::Anyone,
            world_who: "friends".into(),
            has_friends: false,
            through_relay: false,
            on_map: false,
            share_worlds: true,
            join_worlds: true,
            friends_ok: true,
            unchecked: false,
            pieces: vec![],
            tag_choice: String::new(),
            tag_pass: String::new(),
            recent_colours: vec![],
            made: None,
            skin: None,
        }
    }
}

/// A name for a new player: two describing words and an animal, picked at
/// random (`petname`), never the computer's user name.
fn default_name() -> String {
    petname(&random_hex(6))
}

pub use potluck_catalog::names::petname;

/// Where Potluck keeps settings, creations and worlds.
pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("POTLUCK_HOME") {
        return PathBuf::from(d);
    }
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    if cfg!(target_os = "windows") {
        std::env::var("APPDATA").map(PathBuf::from).unwrap_or(home).join("Potluck")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Potluck")
    } else {
        std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|_| home.join(".local/share")).join("potluck")
    }
}

/// Who a player takes private messages from.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Inbox {
    #[default]
    Anyone,
    Party,
    /// And whatever a newer game calls a choice this one hasn't got.
    #[serde(other)]
    Friends,
}

impl Inbox {
    /// The next choice, as the privacy page turns them.
    pub fn next(self) -> Inbox {
        match self {
            Inbox::Anyone => Inbox::Friends,
            Inbox::Friends => Inbox::Party,
            Inbox::Party => Inbox::Anyone,
        }
    }

    pub fn says(self) -> &'static str {
        match self {
            Inbox::Anyone => "Anyone",
            Inbox::Friends => "Friends",
            Inbox::Party => "People in my party",
        }
    }
}

impl Settings {
    /// Who may send this player private messages: for a younger player their
    /// friends and nobody else, which nothing changes.
    pub fn inbox(&self) -> Inbox {
        if self.young { Inbox::Friends } else { self.inbox }
    }

    /// Whether a parent keeps this younger player's chat to quick lines.
    pub fn quick_lines_only(&self) -> bool {
        self.young && self.young_quick_lines
    }

    /// Whether chat hides bad language: always for a younger player.
    pub fn hides_words(&self) -> bool {
        self.young || self.chat_filter
    }

    fn path() -> PathBuf {
        data_dir().join("settings.toml")
    }

    pub fn load() -> Self {
        let mut s: Settings = std::fs::read_to_string(Self::path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
        if s.leave_old_market() {
            s.save();
        }
        if s.device.len() < 16 {
            s.device = random_hex(32);
            s.save();
        }
        s
    }

    /// The settings file keeps the market it was first written with, so a
    /// game that had the old default moves to the new one.
    fn leave_old_market(&mut self) -> bool {
        let old = self.market.trim_end_matches('/') == "https://potluck.linuxgroove.com";
        if old {
            self.market = crate::share::DEFAULT_MARKET.into();
        }
        old
    }

    /// The look this player wears: the one they chose, or one picked from
    /// this device's id, the same every time.
    pub fn look(&self) -> crate::skins::Look {
        if let Some(d) = &self.dress {
            return d.over(&self.skin_id()).look(0);
        }
        self.own_look()
    }

    /// The player's own look, whatever the game being played has them in.
    pub fn own_look(&self) -> crate::skins::Look {
        if let Some(m) = &self.mask {
            return m.look().clone();
        }
        let n = crate::skins::device_number(&self.device);
        let look = self.skin.as_ref().map_or_else(|| crate::skins::pick(n).clone(), |s| s.look(n));
        look.wearing(self.pieces.iter().filter_map(|id| crate::pieces::cached(id).map(|p| (id.clone(), p))).collect())
    }

    /// The name this player goes by where they are: their own, or the
    /// made-up one while they're incognito.
    pub fn shown_name(&self) -> &str {
        self.mask.as_ref().map_or(&self.name, |m| &m.name)
    }

    /// The tag this player may show now, as hosts will resolve it (`own:ID`,
    /// `house:NAME` or empty): their choice, backed by a pass that hasn't run out.
    pub fn my_tag(&self) -> String {
        if self.mask.is_some() {
            return String::new();
        }
        crate::tagpass::resolve_own(&self.tag_pass, &self.tag_choice)
    }

    /// The look as it's drawn on this player's own body: with their tag.
    pub fn look_worn(&self) -> crate::skins::Look {
        self.look().tagged(&self.my_tag())
    }

    /// The skin to tell other games about.
    pub fn skin_id(&self) -> crate::skins::SkinId {
        if let Some(m) = &self.mask {
            return m.look().skin();
        }
        self.skin.clone().unwrap_or_else(|| self.own_look().skin())
    }

    /// A PIN as it's kept: never the digits themselves.
    /// The pad button and key an action is on: the player's choice, or the
    /// creation's.
    pub fn binding(&self, creation: &str, action: &str, def: &crate::creations::ActionDef) -> (String, String) {
        match self.bindings.get(&format!("{creation}/{action}")) {
            Some(b) => (b.pad.clone(), b.keys.clone()),
            None => (def.pad.clone(), def.keys.clone()),
        }
    }

    pub fn pin_hash(&self, pin: &str) -> String {
        use sha2::Digest;
        let d = sha2::Sha256::digest(format!("potluck parent pin\n{}\n{}", self.device, pin.trim()).as_bytes());
        d.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn pin_matches(&self, pin: &str) -> bool {
        !self.parent_pin.is_empty() && self.pin_hash(pin) == self.parent_pin
    }

    /// What's saved: the player's own mode, not one the world keeps them in.
    pub fn as_saved(&self) -> std::borrow::Cow<'_, Settings> {
        match self.own_survival {
            Some(survival) => std::borrow::Cow::Owned(Settings { survival, ..self.clone() }),
            None => std::borrow::Cow::Borrowed(self),
        }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(data_dir());
        if let Ok(t) = toml::to_string_pretty(&self.as_saved()) {
            let _ = std::fs::write(Self::path(), t);
        }
    }
}

/// Random hex digits from the clock and the process (no extra crate needed).
pub fn random_hex(n: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    let mut i = 0u64;
    while out.len() < n {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        out.push_str(&format!("{:016x}", h.finish()));
        i += 1;
    }
    out.truncate(n);
    out
}

#[cfg(test)]
mod market_tests {
    use super::*;

    #[test]
    fn the_old_default_market_is_left_behind() {
        let mut s = Settings { market: "https://potluck.linuxgroove.com/".into(), ..Default::default() };
        assert!(s.leave_old_market());
        assert_eq!(s.market, crate::share::DEFAULT_MARKET);
        s.market = "https://market.example.org".into();
        assert!(!s.leave_old_market());
        assert_eq!(s.market, "https://market.example.org");
    }
}
