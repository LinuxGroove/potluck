//! Music: a few calm pieces, each picked for where the player is (the
//! menus, caves, under water, a village) and the time of day, played one
//! at a time with quiet gaps between. A new place that holds a few seconds
//! fades the piece playing out as its own fades in, but day turning to
//! night only changes what plays next. Behind menus the music is softer,
//! and while the window is away it fades out and waits.
//!
//! The pieces are Ogg files in `assets/music/`, listed with their credits
//! in `assets/music/music.toml`. The game's binary builds them in and hands
//! them over as `Tracks`, so the server and the tests carry none.

use bevy::audio::{AudioSinkPlayback, PlaybackMode, Volume};
use bevy::prelude::*;

use crate::noise::Rng;
use crate::settings::Settings;

/// Where music is chosen for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Menu,
    /// Out in the open by day, round midday: the building hours.
    Day,
    /// Out in the open in the morning.
    Morning,
    /// Out in the open in the afternoon.
    Afternoon,
    Night,
    Caves,
    Underwater,
    Village,
    /// The Long Dusk's lit lands: the Glare, the Gold and the Gloaming.
    Dusk,
    /// The Long Dusk's dark end, where the sun never rises.
    LongNight,
    /// Snowfields and mountains, by day.
    Snow,
    /// Deserts and badlands, by day.
    Desert,
    /// Out on the open sea, by day.
    Sea,
    /// Fighting the Gloam.
    Boss,
    /// Away from the island in the wild lands' woods, meadows, marshes
    /// and the like, by day.
    Wilds,
}

/// The kind of land the player is on, as far as music cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Land {
    Other,
    /// The wild lands away from the island that have no music of their own.
    Wild,
    Snow,
    Desert,
    Sea,
}

impl Land {
    pub fn of(b: crate::world::wild::Biome) -> Land {
        use crate::world::wild::Biome;
        match b {
            Biome::Snowfield | Biome::Mountain => Land::Snow,
            Biome::Desert | Biome::Badlands => Land::Desert,
            Biome::Sea | Biome::DeepOcean | Biome::CoralReef => Land::Sea,
            Biome::Home | Biome::Beach | Biome::Glare | Biome::Gold | Biome::Gloaming | Biome::LongNight => Land::Other,
            _ => Land::Wild,
        }
    }
}

impl Place {
    pub const ALL: [Place; 15] = [
        Place::Menu,
        Place::Day,
        Place::Morning,
        Place::Afternoon,
        Place::Night,
        Place::Caves,
        Place::Underwater,
        Place::Village,
        Place::Dusk,
        Place::LongNight,
        Place::Snow,
        Place::Desert,
        Place::Sea,
        Place::Boss,
        Place::Wilds,
    ];

    /// Its name in `music.toml` and the files' names.
    pub fn name(self) -> &'static str {
        match self {
            Place::Menu => "menu",
            Place::Day => "day",
            Place::Morning => "morning",
            Place::Afternoon => "afternoon",
            Place::Night => "night",
            Place::Caves => "caves",
            Place::Underwater => "underwater",
            Place::Village => "villages",
            Place::Dusk => "dusk",
            Place::LongNight => "long-night",
            Place::Snow => "snow",
            Place::Desert => "desert",
            Place::Sea => "sea",
            Place::Boss => "boss",
            Place::Wilds => "wilds",
        }
    }

    pub fn named(name: &str) -> Option<Place> {
        Place::ALL.into_iter().find(|p| p.name() == name)
    }

    /// What plays where a place has no pieces of its own, in order.
    fn instead(self) -> &'static [Place] {
        match self {
            Place::Menu => &[Place::Day],
            Place::Day => &[Place::Village, Place::Night],
            Place::Morning | Place::Afternoon | Place::Wilds => &[Place::Day],
            Place::Night => &[Place::Day],
            Place::Caves => &[Place::Night, Place::Underwater],
            Place::Underwater => &[Place::Caves, Place::Night],
            Place::Village => &[Place::Day],
            Place::Dusk => &[Place::Day, Place::Night],
            Place::LongNight => &[Place::Night, Place::Dusk],
            Place::Snow => &[Place::LongNight, Place::Day],
            Place::Desert => &[Place::Dusk, Place::Day],
            Place::Sea => &[Place::Underwater, Place::Day],
            Place::Boss => &[Place::Caves, Place::Night],
        }
    }

    /// The quiet between pieces here, in seconds (least, most).
    fn gap(self) -> (f32, f32) {
        match self {
            Place::Menu => (12.0, 25.0),
            Place::Caves | Place::Underwater => (35.0, 90.0),
            _ => (50.0, 140.0),
        }
    }

    /// How long the player has to stay somewhere new before its music
    /// comes in: long enough that a dip in a pond or a step into an
    /// overhang changes nothing, but the menus at once.
    fn settles(self) -> f32 {
        match self {
            Place::Menu => 0.0,
            _ => 8.0,
        }
    }
}

/// One piece of music, as `music.toml` lists it.
#[derive(Clone, Debug)]
pub struct Track {
    pub file: String,
    pub place: Place,
    pub title: String,
    pub by: String,
    pub license: String,
    pub source: String,
    pub bytes: &'static [u8],
    /// A seamless loop played this many times through (0: not a loop, it
    /// plays once and ends by itself).
    pub loops: u32,
    /// One time through a loop, in seconds.
    pub seconds: f32,
}

impl Track {
    /// How long a loop plays for, all the times through; None for a piece
    /// that ends by itself.
    pub fn looped_for(&self) -> Option<f32> {
        (self.loops > 0 && self.seconds > 0.0).then(|| self.loops as f32 * self.seconds)
    }
}

/// A radio station: a named list of pieces a world can tune to instead of
/// the music picked for the place and the time of day. Kept small and
/// plain so more can hang off it later (what's on, announcements between
/// pieces).
#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    /// Its name in `music.toml`, `/station` and saves: "build-mode".
    pub id: String,
    /// What players see: "Build Mode".
    pub name: String,
    /// A line about it.
    pub blurb: String,
    /// Its pieces, as indices into `Tracks` (empty in `stations()`, which
    /// knows no files).
    pub tracks: Vec<usize>,
}

/// The station that isn't one: music by place and time of day.
pub const AUTO: &str = "auto";

/// The stations `music.toml` lists, Auto first, known to every build (the
/// server and tests too), with no pieces of their own.
pub fn stations() -> &'static [Station] {
    static LIST: std::sync::OnceLock<Vec<Station>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let mut v = vec![Station { id: AUTO.into(), name: "Auto".into(), blurb: "Music for where you are and the time of day.".into(), tracks: vec![] }];
        if let Ok(l) = toml::from_str::<Listed>(include_str!("../../../assets/music/music.toml")) {
            v.extend(l.station.into_iter().map(|s| Station { id: s.id, name: s.name, blurb: s.blurb, tracks: vec![] }));
        }
        v
    })
}

/// The station a name means: its id or its name, in any case, with or
/// without spaces and dashes ("Build Mode", "build-mode", "buildmode").
/// "auto" and "" are Auto.
pub fn station_named(name: &str) -> Option<&'static Station> {
    let squash = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let want = squash(name);
    let want = if want.is_empty() { AUTO.to_string() } else { want };
    stations().iter().find(|s| squash(&s.id) == want || squash(&s.name) == want)
}

/// Every piece, given by the game's binary (none on the server or in
/// tests), and the stations with their pieces.
#[derive(Resource, Default, Clone)]
pub struct Tracks(pub Vec<Track>, pub Vec<Station>);

#[derive(serde::Deserialize)]
struct Listed {
    #[serde(default)]
    track: Vec<ListedTrack>,
    #[serde(default)]
    station: Vec<ListedStation>,
}

#[derive(serde::Deserialize)]
struct ListedStation {
    id: String,
    name: String,
    blurb: String,
}

#[derive(serde::Deserialize)]
struct ListedTrack {
    file: String,
    place: String,
    title: String,
    by: String,
    license: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    station: String,
    #[serde(default)]
    loops: u32,
    #[serde(default)]
    seconds: f32,
}

impl Tracks {
    /// The pieces `music.toml` lists, with the files' bytes by name. A file
    /// it doesn't list, or a listed one that isn't there, is left out with
    /// a line in the log (a test checks there are none).
    pub fn read(list: &str, files: &[(&str, &'static [u8])]) -> Result<Tracks, String> {
        let listed: Listed = toml::from_str(list).map_err(|e| format!("music.toml: {e}"))?;
        let mut out = Vec::new();
        let mut stations: Vec<Station> = listed.station.into_iter().map(|s| Station { id: s.id, name: s.name, blurb: s.blurb, tracks: vec![] }).collect();
        for t in listed.track {
            let place = Place::named(&t.place).ok_or_else(|| format!("music.toml: {} has no place called {}", t.file, t.place))?;
            let Some((_, bytes)) = files.iter().find(|(f, _)| *f == t.file) else {
                warn!("music.toml lists {}, which isn't in assets/music", t.file);
                continue;
            };
            if !t.station.is_empty() {
                let s = stations.iter_mut().find(|s| s.id == t.station).ok_or_else(|| format!("music.toml: {} is on a station called {}, which isn't listed", t.file, t.station))?;
                s.tracks.push(out.len());
            }
            out.push(Track { file: t.file, place, title: t.title, by: t.by, license: t.license, source: t.source, bytes, loops: t.loops, seconds: t.seconds });
        }
        for (f, _) in files {
            if !out.iter().any(|t| t.file == *f) {
                warn!("assets/music/{f} isn't in music.toml, so it doesn't play");
            }
        }
        Ok(Tracks(out, stations))
    }

    /// The station with this id, as an index into the stations; None for
    /// Auto and for a station this build doesn't have.
    pub fn station(&self, id: &str) -> Option<usize> {
        self.1.iter().position(|s| s.id == id && !s.tracks.is_empty())
    }

    /// The pieces for a place, or for the places that stand in for it.
    pub fn for_place(&self, place: Place) -> Vec<usize> {
        let of = |p: Place| self.0.iter().enumerate().filter(|(_, t)| t.place == p).map(|(i, _)| i).collect::<Vec<_>>();
        let own = of(place);
        if !own.is_empty() {
            return own;
        }
        place.instead().iter().map(|p| of(*p)).find(|v| !v.is_empty()).unwrap_or_default()
    }

    /// The About page's lines, by station: the station's name, then one
    /// line per piece, "Title by Who (license)"; then pieces on no station.
    pub fn credits(&self) -> Vec<String> {
        let line = |t: &Track| format!("{} by {} ({})", t.title, t.by, t.license);
        let mut v = Vec::new();
        for s in &self.1 {
            if s.tracks.is_empty() {
                continue;
            }
            v.push(format!("{} station:", s.name));
            v.extend(s.tracks.iter().map(|&i| line(&self.0[i])));
        }
        let off: Vec<&Track> = self.0.iter().enumerate().filter(|(i, _)| !self.1.iter().any(|s| s.tracks.contains(i))).map(|(_, t)| t).collect();
        if !off.is_empty() {
            if !v.is_empty() {
                v.push("And:".into());
            }
            v.extend(off.into_iter().map(line));
        }
        v
    }
}

/// Seconds a piece fades in over.
pub const FADE_IN: f32 = 4.0;
/// Seconds a piece fades out over when the place changes.
pub const FADE_OUT: f32 = 7.0;
/// How loud music is behind menus over the world, of its own volume.
pub const BEHIND_MENUS: f32 = 0.5;

/// A piece playing (or fading out).
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    pub id: u64,
    pub track: usize,
    pub gain: f32,
    /// 1 while it plays, 0 once it's fading out.
    pub target: f32,
    /// Seconds left of a loop (`Track::looped_for`), which never ends by
    /// itself: it fades out over the last `FADE_OUT` of them.
    pub left: Option<f32>,
}

/// What music plays, worked out with no nodes: given where the player is
/// each frame, it says which pieces play and how loud.
pub struct Director {
    /// The place music is playing for.
    pub place: Place,
    seen: Place,
    held: f32,
    pub voices: Vec<Voice>,
    /// Seconds of quiet left before the next piece.
    pub wait: f32,
    /// The pieces played last, newest last, so they don't come round again
    /// too soon.
    played: Vec<usize>,
    next_id: u64,
    rng: Rng,
    /// The station tuned to, as an index into `Tracks`' stations; None: Auto.
    pub station: Option<usize>,
    /// Just tuned: the next step takes where the player is at once.
    retuned: bool,
}

impl Director {
    /// Starting at `place` (the game starts on the title's menu).
    pub fn new(seed: u32, place: Place) -> Self {
        Self { place, seen: place, held: 0.0, voices: Vec::new(), wait: 2.0, played: Vec::new(), next_id: 1, rng: Rng::new(seed), station: None, retuned: false }
    }

    /// The piece playing now (not one fading out).
    pub fn playing(&self) -> Option<&Voice> {
        self.voices.iter().find(|v| v.target > 0.0)
    }

    fn gap(&mut self, place: Place) -> f32 {
        let (lo, hi) = place.gap();
        lo + (hi - lo) * self.rng.next()
    }

    /// One frame: `place` is where the player is now, `ended` the voices
    /// whose pieces finished, `muted` whether music is turned all the way
    /// down (nothing new starts). Returns the voices to start.
    pub fn step(&mut self, dt: f32, place: Place, ended: &[u64], tracks: &Tracks, muted: bool) -> Vec<Voice> {
        // on a station the music stays on it wherever the player goes in a
        // world: everywhere there is one place
        let place = if self.station.is_some() && place != Place::Menu { Place::Day } else { place };
        // tuning faded what was on already: no waiting to settle
        if std::mem::take(&mut self.retuned) {
            (self.seen, self.held, self.place) = (place, 0.0, place);
        }
        // a piece that finished leaves a quiet gap, and so does a loop
        // that has played its times through, once it has faded
        let was = self.playing().map(|v| v.id);
        self.voices.retain(|v| !ended.contains(&v.id));
        let mut looped = false;
        for v in &mut self.voices {
            if let Some(left) = &mut v.left {
                *left -= dt;
                if *left <= FADE_OUT && v.target > 0.0 {
                    v.target = 0.0;
                    looped = true;
                }
            }
        }
        if was.is_some() && self.playing().is_none() {
            self.wait = self.gap(self.place) + if looped { FADE_OUT } else { 0.0 };
        }
        // somewhere new, once it holds
        if place != self.seen {
            self.seen = place;
            self.held = 0.0;
        } else {
            self.held += dt;
        }
        if self.seen != self.place && self.held >= self.seen.settles() {
            self.moved(self.seen);
        }
        // fades
        for v in &mut self.voices {
            if v.target > v.gain {
                v.gain = (v.gain + dt / FADE_IN).min(v.target);
            } else {
                v.gain = (v.gain - dt / FADE_OUT).max(v.target);
            }
        }
        self.voices.retain(|v| v.target > 0.0 || v.gain > 0.0);
        // the next piece, after the quiet
        let mut start = Vec::new();
        if self.playing().is_none() {
            self.wait -= dt;
            if self.wait <= 0.0 && !muted {
                if let Some(track) = self.pick(tracks) {
                    let v = Voice { id: self.next_id, track, gain: 0.0, target: 1.0, left: tracks.0.get(track).and_then(Track::looped_for) };
                    self.next_id += 1;
                    self.played.push(track);
                    if self.played.len() > 8 {
                        self.played.remove(0);
                    }
                    self.voices.push(v.clone());
                    start.push(v);
                } else {
                    // nothing to play here: look again in a while
                    self.wait = 5.0;
                }
            }
        }
        start
    }

    /// Tune to a station (an index into `Tracks`' stations), or to Auto
    /// with None: what's playing fades out and the station's first piece
    /// comes in as it goes.
    pub fn tune(&mut self, station: Option<usize>) {
        if station == self.station {
            return;
        }
        self.station = station;
        self.retuned = true;
        // the next piece comes from the station, so nothing it just played
        // counts against it
        self.played.clear();
        let playing = self.playing().is_some();
        for v in &mut self.voices {
            v.target = 0.0;
        }
        if self.place != Place::Menu {
            self.wait = if playing { 2.0 } else { self.wait.min(3.0) };
        }
    }

    /// The music's place changed.
    fn moved(&mut self, to: Place) {
        let from = self.place;
        self.place = to;
        // dusk and dawn wait for the piece to end, and so does walking
        // into the Long Night; going through a mirror doesn't
        let sky = |p: Place| match p {
            Place::Day | Place::Morning | Place::Afternoon | Place::Night => Some(false),
            Place::Dusk | Place::LongNight => Some(true),
            _ => None,
        };
        if sky(from).is_some() && sky(from) == sky(to) {
            return;
        }
        let playing = self.playing().is_some();
        for v in &mut self.voices {
            v.target = 0.0;
        }
        self.wait = if from == Place::Menu {
            // into a world: a moment to look round first
            6.0 + 6.0 * self.rng.next()
        } else if playing {
            // the new piece comes in as the old one goes
            2.0
        } else {
            self.wait.min(6.0)
        };
    }

    /// A piece for the place, not one of the last few played if there's
    /// another.
    fn pick(&mut self, tracks: &Tracks) -> Option<usize> {
        let all = match self.station.and_then(|s| tracks.1.get(s)) {
            Some(s) if self.place != Place::Menu => s.tracks.clone(),
            _ => tracks.for_place(self.place),
        };
        if all.is_empty() {
            return None;
        }
        // the longer ago a piece played, the likelier
        let fresh: Vec<usize> = all.iter().copied().filter(|t| !self.played.iter().rev().take(all.len().saturating_sub(1)).any(|p| p == t)).collect();
        let from = if fresh.is_empty() { &all } else { &fresh };
        let i = ((self.rng.next() * from.len() as f32) as usize).min(from.len() - 1);
        Some(from[i])
    }
}

/// Where the player is, for music: the menus off in a world, under water,
/// deep in rock, in the Long Dusk (`dusk_sun` is how high its standing sun
/// is there, in degrees), among villagers, or out in the open by day (in
/// the morning, round midday or in the afternoon: `time` is the time of
/// day, 0.25 sunrise and 0.5 noon) or night.
#[allow(clippy::too_many_arguments)]
pub fn place_of(in_world: bool, under_water: bool, below: f32, dusk_sun: Option<f32>, villagers: usize, daylight: f32, time: f32, land: Land, boss: bool) -> Place {
    if !in_world {
        Place::Menu
    } else if boss {
        Place::Boss
    } else if under_water {
        Place::Underwater
    } else if below > 0.5 {
        Place::Caves
    } else if let Some(sun) = dusk_sun {
        if sun < LONG_NIGHT_BELOW {
            Place::LongNight
        } else {
            Place::Dusk
        }
    } else if villagers >= 2 {
        Place::Village
    } else if daylight > 0.4 {
        match land {
            Land::Snow => Place::Snow,
            Land::Desert => Place::Desert,
            Land::Sea => Place::Sea,
            Land::Wild => Place::Wilds,
            Land::Other if time < MIDDAY.0 => Place::Morning,
            Land::Other if time >= MIDDAY.1 => Place::Afternoon,
            Land::Other => Place::Day,
        }
    } else {
        Place::Night
    }
}

/// When the building hours round midday begin and end, as times of day:
/// before is the morning, after the afternoon.
pub const MIDDAY: (f32, f32) = (0.40, 0.60);
/// How far under the horizon the Long Dusk's sun is where the Long Night's
/// music comes in, in degrees: past the Gloaming's afterglow, about where
/// the Long Night's frost begins (`dusk::biome`'s edge wanders either side).
pub const LONG_NIGHT_BELOW: f32 = -7.0;
/// How near villagers are for a village's music, in blocks.
pub const VILLAGE_WITHIN: f32 = 40.0;
/// How near the awake Gloam is for the boss music, in blocks.
pub const BOSS_WITHIN: f32 = 48.0;
/// The creation the Gloam comes from.
const GLOAM: &str = "gloam";
/// The creation villagers come from.
const VILLAGERS: &str = "villagers";

/// The music playing, for Bevy.
#[derive(Resource)]
pub struct Music {
    pub director: Director,
    /// How loud it is for menus and the window, eased.
    duck: f32,
    /// Voices whose sink has started, so a missing one has ended.
    started: Vec<u64>,
    /// How long each voice has waited for its sink, to give up on one that
    /// never comes (a file that won't decode).
    waited: Vec<(u64, f32)>,
    handles: Vec<Option<Handle<AudioSource>>>,
    /// Where the player is, looked at a few times a second.
    place: Place,
    since: f32,
}

impl Default for Music {
    fn default() -> Self {
        let seed = crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1);
        Self { director: Director::new(seed, Place::Menu), duck: 0.0, started: Vec::new(), waited: Vec::new(), handles: Vec::new(), place: Place::Menu, since: 1.0 }
    }
}

/// A piece of music's player, by its voice's id.
#[derive(Component)]
pub struct MusicVoice(pub u64);

/// Plays music where there's a speaker: from `sound::add`, when the game's
/// binary gave `Tracks`.
pub fn add(app: &mut App) {
    app.init_resource::<Music>().add_systems(Startup, credit).add_systems(Update, play.after(crate::Sim));
}

/// The pieces' credits, for About.
fn credit(tracks: Option<Res<Tracks>>, mut focus: ResMut<crate::ui::Focus>) {
    if let Some(t) = tracks {
        focus.music_credits = t.credits();
    }
}

/// How loud music is behind a screen: full in play (and over the chat,
/// map and creations' questions, which leave the world in view), softer
/// behind menus, and none at all while the window isn't in front.
pub fn duck_for(screen: &crate::ui::Screen, in_world: bool, focused: bool) -> f32 {
    if !focused {
        0.0
    } else if in_world && crate::ui::draw::blurs(screen) {
        BEHIND_MENUS
    } else {
        1.0
    }
}

#[allow(clippy::too_many_arguments)]
fn play(
    mut commands: Commands,
    mut music: ResMut<Music>,
    tracks: Option<Res<Tracks>>,
    mut sources: ResMut<Assets<AudioSource>>,
    settings: Res<Settings>,
    time: Res<Time>,
    focus: Res<crate::ui::Focus>,
    info: Res<crate::ui::WorldInfo>,
    me: Res<crate::player::Me>,
    eye: Option<Res<crate::render::Eye>>,
    clock: Option<Res<crate::render::Clock>>,
    voxels: Res<crate::world::Voxels>,
    herd: Res<crate::creatures::Herd>,
    windows: Query<&Window>,
    net: Option<Res<crate::net::Net>>,
    mut sinks: Query<(Entity, &MusicVoice, Option<&mut AudioSink>)>,
) {
    let Some(tracks) = tracks else { return };
    let focused = windows.iter().any(|w| w.focused) || windows.is_empty();
    let dt = time.delta_secs().min(0.25);
    let m = &mut *music;
    // where the player is, a few times a second
    m.since += dt;
    if m.since > 0.5 {
        m.since = 0.0;
        let eye_at = me.eye();
        let villagers = herd.bodies.values().filter(|b| b.creation == VILLAGERS && b.pos.distance(me.pos) < VILLAGE_WITHIN).count();
        m.place = place_of(
            info.in_world,
            crate::player::under_water(&voxels, eye_at),
            eye.map_or(0.0, |e| e.below),
            (crate::world::Place::at(me.pos) == crate::world::Place::Dusk).then(|| crate::world::dusk::sun_degrees(me.pos.x)),
            villagers,
            clock.as_ref().map_or(1.0, |c| c.daylight()),
            clock.as_ref().map_or(0.5, |c| c.shown()),
            Land::of(crate::world::biome(voxels.seed, me.pos.x, me.pos.z)),
            herd.bodies.values().any(|b| b.creation == GLOAM && (b.kind == "The Gloam" || b.kind == "The Gloam (rearing)") && b.pos.distance(me.pos) < BOSS_WITHIN),
        );
    }
    let want = duck_for(&focus.screen, info.in_world, focused);
    m.duck += (want - m.duck) * (dt * 2.0).min(1.0);
    if (want - m.duck).abs() < 0.002 {
        m.duck = want;
    }
    let level = (settings.volume * settings.music).clamp(0.0, 1.0);
    // pieces that finished (or never started)
    let mut ended = Vec::new();
    let here: Vec<u64> = sinks.iter().map(|(_, v, _)| v.0).collect();
    let with_sink: Vec<u64> = sinks.iter().filter(|(_, _, s)| s.is_some()).map(|(_, v, _)| v.0).collect();
    for id in with_sink {
        if !m.started.contains(&id) {
            m.started.push(id);
        }
    }
    let started = m.started.clone();
    m.started.retain(|id| here.contains(id));
    for v in &m.director.voices {
        if started.contains(&v.id) && !here.contains(&v.id) {
            ended.push(v.id);
        }
    }
    for w in &mut m.waited {
        w.1 += dt;
    }
    m.waited.retain(|(id, _)| !started.contains(id));
    ended.extend(m.waited.iter().filter(|w| w.1 > 10.0).map(|w| w.0));
    m.waited.retain(|w| w.1 <= 10.0);
    // the window away: everything waits where it is
    let away = !focused && m.duck < 0.01;
    // the world's radio station, as the host says
    m.director.tune(net.and_then(|n| tracks.station(&n.station)));
    let start = if away { Vec::new() } else { m.director.step(dt, m.place, &ended, &tracks, level <= 0.0) };
    if m.handles.len() != tracks.0.len() {
        m.handles = vec![None; tracks.0.len()];
    }
    for v in start {
        let h = m.handles[v.track].get_or_insert_with(|| sources.add(AudioSource { bytes: tracks.0[v.track].bytes.into() })).clone();
        m.waited.push((v.id, 0.0));
        // a loop goes round until the director fades it out
        let mode = if v.left.is_some() { PlaybackMode::Loop } else { PlaybackMode::Despawn };
        commands.spawn((AudioPlayer::<AudioSource>(h), PlaybackSettings { mode, volume: Volume::Linear(0.0), ..default() }, MusicVoice(v.id)));
        info!("music: {} ({})", tracks.0[v.track].title, m.director.place.name());
    }
    for (e, voice, sink) in &mut sinks {
        let Some(v) = m.director.voices.iter().find(|v| v.id == voice.0) else {
            commands.entity(e).despawn();
            continue;
        };
        let Some(mut sink) = sink else { continue };
        sink.set_volume(Volume::Linear(v.gain * level * m.duck));
        if away && !sink.is_paused() {
            sink.pause();
        } else if !away && sink.is_paused() {
            sink.play();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(places: &[Place]) -> Tracks {
        Tracks(
            places
                .iter()
                .enumerate()
                .map(|(i, p)| Track { file: format!("{}_{i}.ogg", p.name()), place: *p, title: format!("T{i}"), by: "Me".into(), license: "CC0".into(), source: String::new(), bytes: &[], loops: 0, seconds: 0.0 })
                .collect(),
            vec![],
        )
    }

    /// Runs the director `secs` seconds at `place`, ending each piece after
    /// `length` seconds; returns the tracks started, in order.
    fn run(d: &mut Director, t: &Tracks, place: Place, secs: f32, length: f32, ages: &mut Vec<(u64, f32)>) -> Vec<usize> {
        let mut out = Vec::new();
        let dt = 0.1;
        let mut s = 0.0;
        while s < secs {
            for a in ages.iter_mut() {
                a.1 += dt;
            }
            let ended: Vec<u64> = ages.iter().filter(|a| a.1 >= length).map(|a| a.0).collect();
            ages.retain(|a| a.1 < length);
            for v in d.step(dt, place, &ended, t, false) {
                out.push(v.track);
                ages.push((v.id, 0.0));
            }
            s += dt;
        }
        out
    }

    #[test]
    fn places() {
        assert_eq!(place_of(false, true, 1.0, None, 5, 1.0, 0.5, Land::Other, false), Place::Menu);
        assert_eq!(place_of(true, true, 1.0, None, 5, 1.0, 0.5, Land::Other, false), Place::Underwater);
        assert_eq!(place_of(true, false, 0.9, None, 5, 1.0, 0.5, Land::Other, false), Place::Caves);
        assert_eq!(place_of(true, false, 0.2, None, 3, 0.0, 0.5, Land::Other, false), Place::Village);
        assert_eq!(place_of(true, false, 0.2, None, 1, 0.9, 0.5, Land::Other, false), Place::Day);
        assert_eq!(place_of(true, false, 0.2, None, 0, 0.1, 0.5, Land::Other, false), Place::Night);
        // the Long Dusk's own, by its standing sun, whatever the world's time
        use crate::world::dusk;
        assert_eq!(place_of(true, false, 0.2, Some(dusk::sun_degrees(24_700.0)), 0, 0.0, 0.5, Land::Other, false), Place::Dusk, "the Gold");
        assert_eq!(place_of(true, false, 0.2, Some(dusk::sun_degrees(22_000.0)), 0, 0.0, 0.5, Land::Other, false), Place::Dusk, "the Glare");
        assert_eq!(place_of(true, false, 0.2, Some(dusk::sun_degrees(25_900.0)), 0, 0.0, 0.5, Land::Other, false), Place::Dusk, "the Gloaming");
        assert_eq!(place_of(true, false, 0.2, Some(dusk::sun_degrees(29_000.0)), 0, 1.0, 0.5, Land::Other, false), Place::LongNight, "the Long Night");
        assert_eq!(place_of(true, false, 0.9, Some(dusk::sun_degrees(29_000.0)), 0, 1.0, 0.5, Land::Other, false), Place::Caves, "under it");
        // by day the land has its own music, by night one piece for all, and the boss over everything
        assert_eq!(place_of(true, false, 0.0, None, 0, 1.0, 0.5, Land::Snow, false), Place::Snow);
        assert_eq!(place_of(true, false, 0.0, None, 0, 1.0, 0.5, Land::Desert, false), Place::Desert);
        assert_eq!(place_of(true, false, 0.0, None, 0, 1.0, 0.5, Land::Sea, false), Place::Sea);
        assert_eq!(place_of(true, false, 0.0, None, 0, 0.0, 0.5, Land::Snow, false), Place::Night);
        assert_eq!(place_of(true, false, 0.9, None, 0, 0.0, 0.5, Land::Snow, true), Place::Boss);
        assert_eq!(place_of(true, true, 0.0, None, 0, 1.0, 0.5, Land::Sea, true), Place::Boss);
        assert_eq!(Land::of(crate::world::wild::Biome::Badlands), Land::Desert);
        assert_eq!(place_of(true, false, 0.0, None, 0, 1.0, 0.3, Land::Other, false), Place::Morning);
        assert_eq!(place_of(true, false, 0.0, None, 0, 1.0, 0.65, Land::Other, false), Place::Afternoon);
        assert_eq!(place_of(true, false, 0.0, None, 0, 1.0, 0.3, Land::Wild, false), Place::Wilds);
        assert_eq!(place_of(true, false, 0.0, None, 0, 0.0, 0.9, Land::Wild, false), Place::Night, "the wilds by night are night");
        assert_eq!(place_of(true, false, 0.0, None, 3, 1.0, 0.3, Land::Wild, false), Place::Village);
        assert_eq!(Land::of(crate::world::wild::Biome::Forest), Land::Wild);
        assert_eq!(Land::of(crate::world::wild::Biome::Home), Land::Other);
    }

    #[test]
    fn a_mirror_changes_the_music_and_the_long_night_waits_for_it() {
        let t = tracks(&[Place::Day, Place::Dusk, Place::LongNight]);
        let mut d = Director::new(3, Place::Day);
        let mut ages = Vec::new();
        assert_eq!(run(&mut d, &t, Place::Day, 30.0, 1000.0, &mut ages), vec![0]);
        // through a mirror: the day's piece fades as the Gold's comes in
        assert_eq!(run(&mut d, &t, Place::Dusk, 20.0, 1000.0, &mut ages), vec![1]);
        // walking on into the Long Night, the Gold's plays on to its end
        assert!(run(&mut d, &t, Place::LongNight, 60.0, 1000.0, &mut ages).is_empty());
        assert_eq!(d.playing().map(|v| v.track), Some(1));
        // and with none of their own, the day's and the night's stand in
        let home = tracks(&[Place::Day, Place::Night]);
        assert_eq!((home.for_place(Place::Dusk), home.for_place(Place::LongNight)), (vec![0], vec![1]));
    }

    #[test]
    fn stand_ins_for_places_with_no_music() {
        let t = tracks(&[Place::Day, Place::Night]);
        assert_eq!(t.for_place(Place::Village), vec![0]);
        assert_eq!(t.for_place(Place::Caves), vec![1]);
        assert_eq!(t.for_place(Place::Menu), vec![0]);
        assert!(tracks(&[]).for_place(Place::Day).is_empty());
    }

    #[test]
    fn pieces_have_quiet_between_and_dont_repeat() {
        let t = tracks(&[Place::Day, Place::Day, Place::Day, Place::Night]);
        let mut d = Director::new(7, Place::Menu);
        let mut ages = Vec::new();
        // the menu first: into a world, the first piece comes after a moment
        let menu = run(&mut d, &t, Place::Menu, 3.0, 60.0, &mut ages);
        assert_eq!(menu.len(), 1, "the menu plays straight away");
        let played = run(&mut d, &t, Place::Day, 1200.0, 60.0, &mut ages);
        assert!(played.len() >= 5, "a piece every few minutes: {played:?}");
        assert!(played.len() <= 11, "with quiet between: {played:?}");
        assert!(played.iter().all(|i| *i < 3), "day pieces by day: {played:?}");
        for w in played.windows(2) {
            assert_ne!(w[0], w[1], "never the same piece twice running");
        }
    }

    #[test]
    fn a_cave_fades_the_day_out() {
        let t = tracks(&[Place::Day, Place::Caves]);
        let mut d = Director::new(3, Place::Day);
        let mut ages = Vec::new();
        run(&mut d, &t, Place::Day, 20.0, 1000.0, &mut ages);
        assert_eq!(d.playing().map(|v| v.track), Some(0));
        // a moment under an overhang changes nothing
        run(&mut d, &t, Place::Caves, 4.0, 1000.0, &mut ages);
        run(&mut d, &t, Place::Day, 2.0, 1000.0, &mut ages);
        assert_eq!(d.playing().map(|v| v.track), Some(0));
        assert_eq!(d.voices.len(), 1);
        // staying down there brings the cave's piece in as the day's goes
        let started = run(&mut d, &t, Place::Caves, 11.5, 1000.0, &mut ages);
        assert_eq!(started, vec![1]);
        assert_eq!(d.voices.len(), 2, "both, crossing");
        let old = d.voices.iter().find(|v| v.track == 0).unwrap();
        assert_eq!(old.target, 0.0);
        assert!(old.gain > 0.0 && old.gain < 1.0, "fading, not cut: {}", old.gain);
        run(&mut d, &t, Place::Caves, FADE_OUT + 1.0, 1000.0, &mut ages);
        assert_eq!(d.voices.len(), 1, "the day's piece has gone");
        assert_eq!(d.playing().map(|v| v.track), Some(1));
        assert!(d.playing().unwrap().gain >= 1.0);
    }

    #[test]
    fn dusk_waits_for_the_piece_to_end() {
        let t = tracks(&[Place::Day, Place::Night]);
        let mut d = Director::new(5, Place::Day);
        let mut ages = Vec::new();
        run(&mut d, &t, Place::Day, 20.0, 1000.0, &mut ages);
        run(&mut d, &t, Place::Night, 60.0, 1000.0, &mut ages);
        assert_eq!(d.voices.len(), 1);
        assert_eq!(d.playing().map(|v| v.track), Some(0), "the day's piece plays on");
        assert_eq!(d.playing().unwrap().gain, 1.0);
        // and the next one is the night's
        let mut ages = Vec::new();
        let mut d = Director::new(5, Place::Day);
        run(&mut d, &t, Place::Day, 20.0, 30.0, &mut ages);
        let next = run(&mut d, &t, Place::Night, 400.0, 30.0, &mut ages);
        assert!(!next.is_empty() && next.iter().all(|i| *i == 1), "{next:?}");
    }

    #[test]
    fn nothing_starts_turned_down() {
        let t = tracks(&[Place::Day]);
        let mut d = Director::new(1, Place::Day);
        for _ in 0..3000 {
            assert!(d.step(0.1, Place::Day, &[], &t, true).is_empty());
        }
        assert!(d.voices.is_empty());
        let mut d = Director::new(1, Place::Day);
        let mut n = 0;
        for _ in 0..3000 {
            n += d.step(0.1, Place::Day, &[], &t, false).len();
        }
        assert_eq!(n, 1, "one piece, which plays on");
    }

    #[test]
    fn softer_behind_menus_and_away_with_the_window() {
        use crate::ui::Screen;
        assert_eq!(duck_for(&Screen::Playing, true, true), 1.0);
        assert_eq!(duck_for(&Screen::Pause, true, true), BEHIND_MENUS);
        assert_eq!(duck_for(&Screen::Chat, true, true), 1.0);
        assert_eq!(duck_for(&Screen::Settings, false, true), 1.0, "on the title, the menus are the music's place");
        assert_eq!(duck_for(&Screen::Playing, true, false), 0.0);
    }

    #[test]
    fn the_game_starts_a_piece() {
        use std::time::Duration;
        let bytes: &'static [u8] = Box::leak(std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/music/underwater_1_lonely-echoes.ogg")).unwrap().into_boxed_slice());
        let mut t = tracks(&[Place::Day]);
        t.0[0].bytes = bytes;
        let mut focus = crate::ui::Focus::default();
        focus.go(crate::ui::Screen::Playing);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
            .insert_resource(t)
            .insert_resource(focus)
            .insert_resource(crate::ui::WorldInfo { in_world: true, ..Default::default() })
            .insert_resource(Settings::default())
            .insert_resource(crate::world::Voxels::empty(1))
            .init_resource::<crate::player::Me>()
            .init_resource::<crate::creatures::Herd>()
            .init_resource::<Assets<AudioSource>>()
            .init_resource::<Music>()
            .add_systems(Startup, credit)
            .add_systems(Update, play);
        let mut spawned = 0;
        for _ in 0..400 {
            app.update();
            spawned = spawned.max(app.world_mut().query::<(&MusicVoice, &AudioPlayer<AudioSource>)>().iter(app.world()).count());
        }
        assert_eq!(spawned, 1, "a piece starts once the world's had a moment");
        assert_eq!(app.world().resource::<Music>().director.place, Place::Day);
        assert_eq!(app.world().resource::<crate::ui::Focus>().music_credits, vec!["T0 by Me (CC0)".to_string()]);
    }

    #[test]
    fn music_toml_lists_every_file() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/music");
        let list = std::fs::read_to_string(dir.join("music.toml")).expect("assets/music/music.toml");
        let mut files: Vec<(String, &'static [u8])> = Vec::new();
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".ogg") {
                files.push((name, &[]));
            }
        }
        let refs: Vec<(&str, &'static [u8])> = files.iter().map(|(f, b)| (f.as_str(), *b)).collect();
        let t = Tracks::read(&list, &refs).unwrap();
        assert_eq!(t.0.len(), files.len(), "every file listed, every listed file there");
        // Bevy's player panics on a file it can't decode, so each must
        for (f, _) in &files {
            use bevy::audio::{Decodable, Source};
            let source = AudioSource { bytes: std::fs::read(dir.join(f)).unwrap().into() };
            let mut d = source.decoder();
            assert_eq!((d.sample_rate().get(), d.channels().get()), (44100, 2), "{f}");
            let loud = d.by_ref().skip(441_000).take(44_100).map(|s| s.abs()).fold(0.0f32, f32::max);
            assert!(loud > 0.001, "{f} has sound ten seconds in");
        }
        for tr in &t.0 {
            assert!(tr.file.starts_with(tr.place.name()), "{} is named for its place", tr.file);
            assert!(!tr.title.is_empty() && !tr.by.is_empty() && !tr.license.is_empty(), "{} has its credits", tr.file);
            assert!(
                ["CC0", "CC BY 3.0", "CC BY 4.0", "OGA-BY"].iter().any(|l| tr.license.starts_with(l)),
                "{}: {} is a license the game can ship",
                tr.file,
                tr.license
            );
        }
        for p in Place::ALL {
            assert!(!t.for_place(p).is_empty(), "something plays for {}", p.name());
        }
        // the stations: as `stations()` lists them, each with a few pieces,
        // and every piece on one but the boss fight's
        let ids: Vec<&str> = stations().iter().skip(1).map(|s| s.id.as_str()).collect();
        assert_eq!(t.1.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ids);
        assert_eq!(stations()[0].id, AUTO);
        for s in &t.1 {
            assert!(s.tracks.len() >= 3, "{} has a few pieces to go round: {}", s.id, s.tracks.len());
            assert!(!s.name.is_empty() && !s.blurb.is_empty(), "{} says what it is", s.id);
            assert_eq!(t.station(&s.id), Some(t.1.iter().position(|x| x.id == s.id).unwrap()));
        }
        for (i, tr) in t.0.iter().enumerate() {
            let on = t.1.iter().filter(|s| s.tracks.contains(&i)).count();
            assert_eq!(on, usize::from(tr.place != Place::Boss), "{} is on one station (the boss fight's on none)", tr.file);
        }
        // a loop is stored once: `seconds` is one time through it, to the
        // sample near enough, so it fades out where `loops` says
        for tr in t.0.iter().filter(|t| t.loops > 0) {
            use bevy::audio::Decodable;
            let source = AudioSource { bytes: std::fs::read(dir.join(&tr.file)).unwrap().into() };
            let frames = source.decoder().count() as f32 / 2.0;
            assert!((frames / 44100.0 - tr.seconds).abs() < 0.05, "{}: {} s, not {}", tr.file, frames / 44100.0, tr.seconds);
            let all = tr.looped_for().unwrap();
            assert!((90.0..=200.0).contains(&all), "{} plays a while, not forever: {all} s", tr.file);
        }
        // Every piece is in the game's binary (and the snap's, and the wasm
        // build's that has music: tools/web.sh leaves it out of the web's).
        // 51 pieces, nine stations' worth, come to about 65 MB as Ogg
        // Vorbis at quality 2, loops stored once; 72 MB leaves room for a
        // few more without letting the download creep up unnoticed.
        let size: u64 = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".ogg")).map(|e| e.metadata().unwrap().len()).sum();
        assert!(size < 72 << 20, "the music stays under 72 MB: {} MB", size >> 20);
    }

    /// Tracks with a station "s" of the given pieces.
    fn with_station(places: &[Place], on: &[usize]) -> Tracks {
        let mut t = tracks(places);
        t.1.push(Station { id: "s".into(), name: "S".into(), blurb: "A station.".into(), tracks: on.to_vec() });
        t
    }

    #[test]
    fn stations_are_named_any_way() {
        assert_eq!(stations()[0].id, AUTO, "Auto first");
        assert!(stations().len() >= 6, "{:?}", stations());
        for name in ["Build Mode", "build-mode", "buildmode", "BUILD MODE"] {
            assert_eq!(station_named(name).map(|s| s.id.as_str()), Some("build-mode"), "{name}");
        }
        assert_eq!(station_named("Lo-fi Lounge").map(|s| s.id.as_str()), Some("lofi"));
        for name in ["auto", "", " ", "AUTO"] {
            assert_eq!(station_named(name).map(|s| s.id.as_str()), Some(AUTO), "{name:?}");
        }
        assert!(station_named("polka").is_none());
        let t = with_station(&[Place::Day], &[0]);
        assert_eq!((t.station("s"), t.station(""), t.station("nope")), (Some(0), None, None));
    }

    #[test]
    fn a_station_plays_only_its_pieces_wherever_you_go() {
        // pieces for the day, the night, caves and the day again; the
        // station plays the night's and the second day's
        let t = with_station(&[Place::Day, Place::Night, Place::Caves, Place::Day], &[1, 3]);
        let mut d = Director::new(5, Place::Day);
        d.tune(t.station("s"));
        let mut ages = Vec::new();
        let mut played = run(&mut d, &t, Place::Day, 600.0, 60.0, &mut ages);
        // down a cave and under the night sky it stays on the station
        played.extend(run(&mut d, &t, Place::Caves, 600.0, 60.0, &mut ages));
        played.extend(run(&mut d, &t, Place::Night, 600.0, 60.0, &mut ages));
        assert!(played.len() >= 8, "{played:?}");
        assert!(played.iter().all(|i| *i == 1 || *i == 3), "only the station's: {played:?}");
        for w in played.windows(2) {
            assert_ne!(w[0], w[1], "never the same piece twice running");
        }
        // back to Auto, in a cave: the cave's piece comes in as the
        // station's fades
        run(&mut d, &t, Place::Caves, 30.0, 1000.0, &mut ages);
        let was = d.playing().map(|v| v.track);
        d.tune(None);
        assert!(d.voices.iter().all(|v| v.target == 0.0), "what's on fades");
        let next = run(&mut d, &t, Place::Caves, 10.0, 1000.0, &mut ages);
        assert_eq!(next, vec![2], "after {was:?}, the cave's own");
    }

    #[test]
    fn tuning_in_crosses_to_the_station() {
        let t = with_station(&[Place::Day, Place::Day], &[1]);
        let mut d = Director::new(9, Place::Day);
        let mut ages = Vec::new();
        run(&mut d, &t, Place::Day, 20.0, 1000.0, &mut ages);
        let first = d.playing().unwrap().track;
        d.tune(t.station("s"));
        d.tune(t.station("s"));
        let started = run(&mut d, &t, Place::Day, 3.0, 1000.0, &mut ages);
        assert_eq!(started, vec![1], "the station's piece in a moment (after {first})");
        assert_eq!(d.voices.len(), 2, "both, crossing");
        // the menus off in a world keep their own music, station or not
        let t = with_station(&[Place::Menu, Place::Day], &[1]);
        let mut d = Director::new(2, Place::Menu);
        d.tune(t.station("s"));
        assert_eq!(run(&mut d, &t, Place::Menu, 3.0, 1000.0, &mut ages), vec![0]);
    }

    #[test]
    fn a_loop_fades_out_after_its_times_through() {
        let mut t = with_station(&[Place::Day, Place::Day], &[0, 1]);
        t.0[0].loops = 2;
        t.0[0].seconds = 30.0;
        t.0[1].loops = 2;
        t.0[1].seconds = 30.0;
        assert_eq!(t.0[0].looped_for(), Some(60.0));
        assert_eq!(tracks(&[Place::Day]).0[0].looped_for(), None, "a piece that ends by itself");
        let mut d = Director::new(4, Place::Day);
        d.tune(t.station("s"));
        let mut ages = Vec::new();
        // a loop never ends by itself: pieces "last" forever here
        let first = run(&mut d, &t, Place::Day, 10.0, 1e9, &mut ages);
        assert_eq!(first.len(), 1);
        assert!(d.playing().unwrap().left.is_some());
        // it came in a couple of seconds after the start
        run(&mut d, &t, Place::Day, 60.0 - FADE_OUT - 10.0, 1e9, &mut ages);
        assert!(d.playing().is_some(), "still going round");
        run(&mut d, &t, Place::Day, 3.0, 1e9, &mut ages);
        assert!(d.playing().is_none(), "fading over its last seconds");
        assert_eq!(d.voices.len(), 1);
        run(&mut d, &t, Place::Day, FADE_OUT, 1e9, &mut ages);
        assert!(d.voices.is_empty(), "gone, without being cut");
        // then quiet, as after any piece, and the other one
        let next = run(&mut d, &t, Place::Day, 200.0, 1e9, &mut ages);
        assert_eq!(next.first(), Some(&(1 - first[0])), "{next:?}");
    }
}
