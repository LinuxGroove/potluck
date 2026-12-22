//! Playing a game's own music (`[tunes]`, read by `potluck_hud::tunes`):
//! each part's sound is made once, on a thread, and all of them play as one
//! source, so parts coming in and out never drift from each other.

use std::num::NonZero;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::audio::{Decodable, PlaybackMode, Source, Volume};
use bevy::prelude::*;
use potluck_hud::tunes::{Part, Tune};

use crate::sound::RATE;

/// Seconds a part takes to come in or go.
const EASE: f32 = 1.2;

/// One part's samples: its own round, which may be shorter than the tune's.
pub fn make(p: &Part, step: f32, seed: u32) -> Vec<f32> {
    let n = ((p.steps as f32 * step) * RATE as f32).round().max(1.0) as usize;
    let mut out = vec![0.0f32; n];
    let mut rng = crate::noise::Rng::new(seed);
    for note in &p.notes {
        let secs = note.hold as f32 * step;
        // a little past its time, so notes ring into the next
        let ring = (secs + p.decay.min(0.4)).min(p.steps as f32 * step);
        let start = (note.at as f32 * step * RATE as f32) as usize;
        for hz in &note.hz {
            let (mut phase, mut low) = (0.0f32, 0.0f32);
            for i in 0..(ring * RATE as f32) as usize {
                let t = i as f32 / RATE as f32;
                let bend = 2f32.powf(p.wobble.1 * (std::f32::consts::TAU * p.wobble.0 * t).sin() / 12.0);
                phase = (phase + hz * bend / RATE as f32).fract();
                let s = match p.wave {
                    0 => (phase * std::f32::consts::TAU).sin(),
                    1 => 1.0 - 4.0 * (phase - 0.5).abs(),
                    // softened, so neither is harsh
                    2 => (2.0 * phase - 1.0) * 0.7,
                    3 => if phase < 0.5 { 0.6 } else { -0.6 },
                    _ => rng.next() * 2.0 - 1.0,
                };
                low += (s - low) * 0.6;
                let rise = if p.attack > 0.0 { (t / p.attack).min(1.0) } else { 1.0 };
                let fall = (-(t - p.attack).max(0.0) / p.decay).exp();
                let end = ((ring - t) / 0.02).clamp(0.0, 1.0);
                // the end of the round rings into its start
                out[(start + i) % n] += low * rise * fall * end;
            }
        }
    }
    let share = 1.0 / RATE as f32;
    if let Some(f) = p.lowpass {
        let k = share / (share + 1.0 / (std::f32::consts::TAU * f));
        let mut y = 0.0;
        // twice round, so the filter's settled where the loop joins
        for i in 0..n * 2 {
            y += (out[i % n] - y) * k;
            if i >= n {
                out[i - n] = y;
            }
        }
    }
    if let Some(f) = p.highpass {
        let k = share / (share + 1.0 / (std::f32::consts::TAU * f));
        let mut y = 0.0;
        let was = out.clone();
        for i in 0..n * 2 {
            y += (was[i % n] - y) * k;
            if i >= n {
                out[i - n] = was[i - n] - y;
            }
        }
    }
    // every part as loud as the next, before its gain
    let most = out.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(0.001);
    out.iter_mut().for_each(|s| *s *= p.gain * 0.5 / most);
    out
}

/// All of a tune's parts, and how loud each is meant to be now.
#[derive(Asset, TypePath, Clone)]
pub struct Round {
    parts: Arc<Vec<Vec<f32>>>,
    pub names: Arc<Vec<String>>,
    pub gains: Arc<Vec<AtomicU32>>,
}

impl Round {
    pub fn of(key: &str, t: &Tune) -> Round {
        let parts: Vec<Vec<f32>> = t.parts.iter().map(|(n, p)| make(p, t.step, crate::noise::seed_of(&format!("{key}/{n}")))).collect();
        Round { gains: Arc::new(parts.iter().map(|_| AtomicU32::new(0f32.to_bits())).collect()), names: Arc::new(t.parts.keys().cloned().collect()), parts: Arc::new(parts) }
    }

    pub fn want(&self, parts: Option<&[String]>) {
        for (n, g) in self.names.iter().zip(self.gains.iter()) {
            let on = parts.is_none_or(|p| p.contains(n));
            g.store((on as u8 as f32).to_bits(), Ordering::Relaxed);
        }
    }
}

pub struct RoundDecoder {
    of: Round,
    now: Vec<f32>,
    i: usize,
}

impl Iterator for RoundDecoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let mut s = 0.0;
        for ((p, now), want) in self.of.parts.iter().zip(&mut self.now).zip(self.of.gains.iter()) {
            let want = f32::from_bits(want.load(Ordering::Relaxed));
            let step = 1.0 / (EASE * RATE as f32);
            *now += (want - *now).clamp(-step, step);
            if *now > 0.0 {
                s += p[self.i % p.len()] * *now;
            }
        }
        self.i = self.i.wrapping_add(1);
        // many parts at once never clip
        Some(s / (1.0 + s.abs() * 0.3))
    }
}

impl Source for RoundDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> bevy::audio::ChannelCount {
        NonZero::new(1).unwrap()
    }
    fn sample_rate(&self) -> bevy::audio::SampleRate {
        NonZero::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for Round {
    type Decoder = RoundDecoder;
    fn decoder(&self) -> RoundDecoder {
        RoundDecoder { of: self.clone(), now: vec![0.0; self.names.len()], i: 0 }
    }
}

/// The game's tune playing now.
#[derive(Resource, Default)]
pub struct Playing {
    key: String,
    tune: Option<Tune>,
    round: Option<Round>,
    making: Option<Mutex<Receiver<Round>>>,
    /// 0 to 1, how far Potluck's own music has made way.
    pub over: f32,
    /// Something of the game's plays, or it asked for quiet.
    pub on: bool,
}

/// One voice, by the tune it's of; the ones before it fade out.
#[derive(Component)]
pub struct TuneVoice(String, f32);

pub fn add(app: &mut App) {
    use bevy::audio::AddAudioSource;
    app.add_audio_source::<Round>().init_resource::<Playing>().add_systems(Update, play.after(crate::Sim));
}

#[allow(clippy::too_many_arguments)]
fn play(
    mut commands: Commands,
    mut p: ResMut<Playing>,
    mut rounds: ResMut<Assets<Round>>,
    lib: Res<crate::creations::Library>,
    me: Res<crate::player::Me>,
    settings: Res<crate::settings::Settings>,
    focus: Res<crate::ui::Focus>,
    info: Res<crate::ui::WorldInfo>,
    time: Res<Time>,
    windows: Query<&Window>,
    mut voices: Query<(Entity, &mut TuneVoice, Option<&mut AudioSink>)>,
) {
    let p = &mut *p;
    let dt = time.delta_secs().min(0.25);
    let want = me.stage.music.as_ref().filter(|_| info.in_world);
    p.on = want.is_some();
    p.over = (p.over + if p.on { dt } else { -dt } / 2.0).clamp(0.0, 1.0);
    let key = want.map_or("", |m| m.tune.as_str());
    let tune = key.split_once('/').and_then(|(id, name)| Some((name, &lib.list.get(id)?.manifest.tunes))).and_then(|(name, all)| potluck_hud::tunes::read(all).ok()?.remove(name));
    if p.key != key || (time.elapsed_secs() % 1.0 < dt && p.tune != tune) {
        p.key = key.to_string();
        p.round = None;
        p.tune = tune.clone();
        // old voices of the same name go too, when the notes changed
        for (_, mut v, _) in &mut voices {
            v.0.clear();
        }
        p.making = tune.map(|t| {
            let (tx, rx) = channel();
            let key = key.to_string();
            crate::time::spawn(move || {
                let _ = tx.send(Round::of(&key, &t));
            });
            Mutex::new(rx)
        });
    }
    if let Some(r) = p.making.as_ref().and_then(|m| m.lock().unwrap().try_recv().ok()) {
        p.making = None;
        commands.spawn((AudioPlayer::<Round>(rounds.add(r.clone())), PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(0.0), ..default() }, TuneVoice(p.key.clone(), 0.0)));
        p.round = Some(r);
    }
    if let (Some(r), Some(m)) = (&p.round, want) {
        r.want(m.parts.as_deref());
    }
    let focused = windows.iter().any(|w| w.focused) || windows.is_empty();
    let level = (settings.volume * settings.music).clamp(0.0, 1.0) * want.map_or(1.0, |m| m.volume) * crate::music::duck_for(&focus.screen, info.in_world, focused);
    for (e, mut v, sink) in &mut voices {
        let on = !v.0.is_empty() && v.0 == p.key;
        v.1 = (v.1 + if on { dt } else { -dt } / EASE).clamp(0.0, 1.0);
        if !on && v.1 <= 0.0 {
            commands.entity(e).despawn();
        } else if let Some(mut s) = sink {
            s.set_volume(Volume::Linear(v.1 * level));
        }
    }
}
