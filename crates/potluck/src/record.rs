//! Recording what the player's screen shows to a video file, live, through
//! ffmpeg (`docs/chase-camera.md`). The picture is the game window's own, so
//! with the camera crew on and the HUD hidden it's the film of the player's
//! game. Nothing is sent anywhere: the file is written to the player's
//! Videos folder.
//!
//! The window is read back a frame at a time (`Screenshot`) at the video's
//! rate, handed to a thread that feeds ffmpeg (so a slow encoder never stops
//! the game: a late frame is dropped and ffmpeg's `fps` filter repeats the one
//! before, which keeps the video's clock true). Cinematic recording
//! (`Record::cinematic`, a world of one's own only) instead steps the game a
//! frame at a time and waits for each, so every frame is drawn and nothing is
//! dropped, however slowly the machine draws.
//!
//! Sound isn't captured yet: the game's mixer has no tap (docs/chase-camera.md).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::time::TimeUpdateStrategy;

use crate::settings::Settings;
use crate::ui::{Focus, Screen};

/// How big and how often. Handhelds are held to the first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Quality {
    P720x30,
    #[default]
    P1080x30,
    P1080x60,
    P1440x60,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Quality::P720x30, Quality::P1080x30, Quality::P1080x60, Quality::P1440x60];
    pub fn name(self) -> &'static str {
        match self {
            Quality::P720x30 => "720p, 30 a second",
            Quality::P1080x30 => "1080p, 30 a second",
            Quality::P1080x60 => "1080p, 60 a second",
            Quality::P1440x60 => "1440p, 60 a second",
        }
    }
    pub fn height(self) -> u32 {
        match self {
            Quality::P720x30 => 720,
            Quality::P1080x30 | Quality::P1080x60 => 1080,
            Quality::P1440x60 => 1440,
        }
    }
    pub fn fps(self) -> u32 {
        match self {
            Quality::P720x30 | Quality::P1080x30 => 30,
            Quality::P1080x60 | Quality::P1440x60 => 60,
        }
    }
    /// The next one this device may use.
    pub fn next(self, handheld: bool) -> Quality {
        let n = Quality::ALL.iter().position(|q| *q == self).unwrap_or(0);
        (1..=Quality::ALL.len()).map(|i| Quality::ALL[(n + i) % Quality::ALL.len()]).find(|q| allowed(*q, handheld)).unwrap_or(Quality::P720x30)
    }
}

/// Handhelds (the Steam Deck, and anything on the Low lighting tier) record
/// at 720p and 30 a second only: the encoder would take the CPU the game needs.
pub fn allowed(q: Quality, handheld: bool) -> bool {
    !handheld || q == Quality::P720x30
}

pub fn handheld(settings: &Settings) -> bool {
    std::env::var_os("SteamDeck").is_some_and(|v| v != "0") || crate::render::Tier::of(&settings.lighting) == crate::render::Tier::Low
}

/// What writes the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoder {
    X264,
    OpenH264,
    Vp9,
}

impl Encoder {
    pub fn ext(self) -> &'static str {
        if self == Encoder::Vp9 { "webm" } else { "mp4" }
    }
    fn args(self) -> Vec<&'static str> {
        match self {
            Encoder::X264 => vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-movflags", "+faststart"],
            Encoder::OpenH264 => vec!["-c:v", "libopenh264", "-b:v", "12M", "-movflags", "+faststart"],
            Encoder::Vp9 => vec!["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "6", "-crf", "30", "-b:v", "0"],
        }
    }
}

/// Which encoder a list of ffmpeg's encoders (`ffmpeg -encoders`) offers.
pub fn pick_encoder(list: &str) -> Option<Encoder> {
    let has = |n: &str| list.lines().any(|l| l.split_whitespace().nth(1) == Some(n));
    [("libx264", Encoder::X264), ("libopenh264", Encoder::OpenH264), ("libvpx-vp9", Encoder::Vp9)].into_iter().find(|(n, _)| has(n)).map(|(_, e)| e)
}

/// Where ffmpeg is: beside the game (the builds carry one), in the snap, or on the path.
pub fn ffmpeg_path() -> PathBuf {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut tries: Vec<PathBuf> = vec![];
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        tries.push(dir.join(name));
        tries.push(dir.join("ffmpeg").join(name));
    }
    if let Some(snap) = std::env::var_os("SNAP") {
        tries.push(Path::new(&snap).join("usr/bin").join(name));
    }
    tries.into_iter().find(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(name))
}

/// The encoder this ffmpeg has, or why it can't be used.
pub fn probe(ffmpeg: &Path) -> Result<Encoder, String> {
    let out = Command::new(ffmpeg).args(["-hide_banner", "-encoders"]).output().map_err(|_| "Recording needs ffmpeg, and it wasn't found.".to_string())?;
    pick_encoder(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| "This ffmpeg can't write video files.".to_string())
}

/// Where videos go.
pub fn folder() -> PathBuf {
    let home = |v: &str| std::env::var_os(v).map(PathBuf::from);
    // a snap's own home is not the player's
    let base = home("SNAP_REAL_HOME").or_else(|| home("HOME")).or_else(|| home("USERPROFILE")).unwrap_or_else(|| PathBuf::from("."));
    let videos = if cfg!(target_os = "macos") { "Movies" } else { "Videos" };
    let dir = std::env::var_os("XDG_VIDEOS_DIR").map(PathBuf::from).filter(|_| !cfg!(windows)).unwrap_or_else(|| base.join(videos));
    dir.join("Potluck")
}

/// A name for a recording made now: `potluck-20261223-112233` (UTC).
pub fn stamp(secs: u64) -> String {
    let (days, rest) = ((secs / 86400) as i64, secs % 86400);
    // days since 1970 to a date (Howard Hinnant's civil_from_days)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("potluck-{y:04}{m:02}{d:02}-{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// What a window's frames are, for ffmpeg.
fn pix_fmt(f: bevy::render::render_resource::TextureFormat) -> Option<&'static str> {
    use bevy::render::render_resource::TextureFormat as F;
    match f {
        F::Rgba8Unorm | F::Rgba8UnormSrgb => Some("rgba"),
        F::Bgra8Unorm | F::Bgra8UnormSrgb => Some("bgra"),
        _ => None,
    }
}

/// ffmpeg's arguments for frames of `w` by `h`. Live frames are timed by when
/// they arrive; fixed ones by the rate.
pub fn args(w: u32, h: u32, pix: &str, q: Quality, enc: Encoder, fixed: bool, out: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["-y", "-loglevel", "error"].iter().map(|s| s.to_string()).collect();
    if fixed {
        a.extend(["-f", "rawvideo", "-pix_fmt", pix, "-s"].map(String::from));
        a.push(format!("{w}x{h}"));
        a.extend(["-framerate".into(), q.fps().to_string()]);
    } else {
        a.extend(["-use_wallclock_as_timestamps", "1", "-f", "rawvideo", "-pix_fmt", pix, "-s"].map(String::from));
        a.push(format!("{w}x{h}"));
    }
    a.extend(["-i", "-"].map(String::from));
    // never bigger than the window, always even, and a steady rate
    let out_h = q.height().min(h) & !1;
    let rate = if fixed { String::new() } else { format!("fps={},", q.fps()) };
    a.extend(["-vf".into(), format!("{rate}scale=-2:{out_h}:flags=bicubic,format=yuv420p")]);
    a.extend(enc.args().into_iter().map(String::from));
    a.push(out.to_string_lossy().into_owned());
    a
}

/// ffmpeg and the thread that feeds it.
struct Writer {
    tx: Option<SyncSender<Vec<u8>>>,
    join: Option<JoinHandle<String>>,
}

impl Writer {
    fn start(ffmpeg: &Path, args: &[String]) -> Result<Writer, String> {
        let mut child: Child = Command::new(ffmpeg).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Couldn't start ffmpeg: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("ffmpeg has no input")?;
        let mut stderr = child.stderr.take();
        let (tx, rx) = sync_channel::<Vec<u8>>(3);
        let join = std::thread::spawn(move || {
            for frame in rx {
                if stdin.write_all(&frame).is_err() {
                    break;
                }
            }
            drop(stdin);
            let _ = child.wait();
            let mut said = String::new();
            if let Some(e) = stderr.as_mut() {
                let _ = e.read_to_string(&mut said);
            }
            said
        });
        Ok(Writer { tx: Some(tx), join: Some(join) })
    }

    /// `Ok(false)` when the frame was dropped for the encoder being behind.
    fn push(&self, frame: Vec<u8>, wait: bool) -> Result<bool, ()> {
        let Some(tx) = &self.tx else { return Err(()) };
        if wait {
            return tx.send(frame).map(|_| true).map_err(|_| ());
        }
        match tx.try_send(frame) {
            Ok(()) => Ok(true),
            Err(TrySendError::Full(_)) => Ok(false),
            Err(TrySendError::Disconnected(_)) => Err(()),
        }
    }

    /// Lets ffmpeg finish the file, and says what it complained of.
    fn finish(&mut self) -> String {
        self.tx.take();
        self.join.take().and_then(|j| j.join().ok()).unwrap_or_default()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.finish();
    }
}

/// What the screenshots' observers share with the system.
#[derive(Default)]
struct Shared {
    writer: Option<Writer>,
    size: UVec2,
    frames: u32,
    dropped: u32,
    failed: Option<String>,
    started: bool,
    /// The game's sound, copied to a file as raw samples while the video is filmed.
    audio: Option<Audio>,
}

/// The sound's raw samples on their way to a file.
struct Audio {
    join: JoinHandle<()>,
    path: PathBuf,
    channels: u16,
    rate: u32,
}

/// Starts copying the game's sound to `path` (f32 little endian, interleaved).
fn start_audio(path: &Path) -> Option<Audio> {
    let (channels, rate, rx) = bevy::audio::tap_start()?;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).ok()?);
    let join = std::thread::spawn(move || {
        for batch in rx {
            for v in batch {
                if out.write_all(&v.to_le_bytes()).is_err() {
                    return;
                }
            }
        }
        let _ = out.flush();
    });
    Some(Audio { join, path: path.to_path_buf(), channels, rate })
}

/// ffmpeg's arguments to lay the sound over a video, copying the picture as it is.
pub fn mux_args(video: &Path, audio: &Path, channels: u16, rate: u32, enc: Encoder, out: &Path) -> Vec<String> {
    let codec = if enc == Encoder::Vp9 { "libopus" } else { "aac" };
    let mut a: Vec<String> = ["-y", "-loglevel", "error", "-i"].iter().map(|s| s.to_string()).collect();
    a.push(video.to_string_lossy().into_owned());
    a.extend(["-f", "f32le", "-ar"].map(String::from));
    a.push(rate.to_string());
    a.extend(["-ac".into(), channels.to_string(), "-i".into()]);
    a.push(audio.to_string_lossy().into_owned());
    a.extend(["-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", codec, "-b:a", "192k", "-shortest"].map(String::from));
    a.push(out.to_string_lossy().into_owned());
    a
}

struct Active {
    shared: Arc<Mutex<Shared>>,
    pending: Arc<AtomicBool>,
    file: PathBuf,
    /// The picture alone, before the sound goes on.
    video: PathBuf,
    enc: Encoder,
    quality: Quality,
    fixed: bool,
    since: Instant,
    last: f64,
    /// Cinematic steps: capture one, then let the game take one step.
    advance: bool,
    ffmpeg: PathBuf,
}

/// The recorder: how to record, and the recording in progress.
#[derive(Resource, Default)]
pub struct Record {
    pub quality: Quality,
    /// Step the game a frame at a time so every frame is drawn (a world of one's own only).
    pub cinematic: bool,
    active: Option<Active>,
    /// The crew was on before recording began, and stays on after.
    pub crew_before: bool,
    /// What the last recording ended as: the file, or why it failed.
    pub done: Arc<Mutex<Option<Result<PathBuf, String>>>>,
    title: Option<String>,
}

impl Record {
    pub fn on(&self) -> bool {
        self.active.is_some()
    }

    /// Seconds recorded, and frames dropped, for the menu's line.
    pub fn progress(&self) -> Option<(f32, u32)> {
        let a = self.active.as_ref()?;
        let dropped = a.shared.lock().ok().map_or(0, |s| s.dropped);
        Some((a.since.elapsed().as_secs_f32(), dropped))
    }

    pub fn file(&self) -> Option<&Path> {
        self.active.as_ref().map(|a| a.file.as_path())
    }

    /// Begins a recording (the first frame starts ffmpeg, once its size is known).
    pub fn start(&mut self, settings: &Settings, fixed: bool, credits: &[String]) -> Result<PathBuf, String> {
        let ffmpeg = ffmpeg_path();
        let enc = probe(&ffmpeg)?;
        let dir = folder();
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let file = dir.join(format!("{}.{}", stamp(secs), enc.ext()));
        if !credits.is_empty() {
            let text = format!("Music in Potluck, to credit under a video:\n\n{}\n", credits.join("\n"));
            let _ = std::fs::write(file.with_extension("credits.txt"), text);
        }
        if !allowed(self.quality, handheld(settings)) {
            self.quality = Quality::P720x30;
        }
        *self.done.lock().unwrap() = None;
        self.active = Some(Active {
            shared: Arc::new(Mutex::new(Shared::default())),
            pending: Arc::new(AtomicBool::new(false)),
            file: file.clone(),
            video: file.with_extension(format!("picture.{}", enc.ext())),
            enc,
            quality: self.quality,
            fixed,
            since: Instant::now(),
            last: -1.0,
            advance: false,
            ffmpeg,
        });
        Ok(file)
    }

    /// Ends it; ffmpeg finishes the file on a thread of its own.
    pub fn stop(&mut self) {
        let Some(a) = self.active.take() else { return };
        let done = self.done.clone();
        let file = a.file.clone();
        bevy::audio::tap_stop();
        std::thread::spawn(move || {
            let (said, frames, failed, audio) = {
                let mut s = a.shared.lock().unwrap();
                let said = s.writer.as_mut().map(Writer::finish).unwrap_or_default();
                (said, s.frames, s.failed.clone(), s.audio.take())
            };
            let sound = audio.map(|au| {
                let Audio { join, path, channels, rate } = au;
                let _ = join.join();
                (path, channels, rate)
            });
            let mut result = match (failed, frames) {
                (Some(e), _) => Err(e),
                (None, 0) => Err("Nothing was recorded.".into()),
                _ if !said.trim().is_empty() => Err(format!("ffmpeg said: {}", said.lines().next().unwrap_or(""))),
                _ => Ok(file.clone()),
            };
            if result.is_ok() {
                // lay the sound over the picture, or keep the picture alone
                let muxed = sound.as_ref().is_some_and(|(path, channels, rate)| {
                    std::fs::metadata(path).is_ok_and(|m| m.len() > 0)
                        && Command::new(&a.ffmpeg)
                            .args(mux_args(&a.video, path, *channels, *rate, a.enc, &file))
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status()
                            .is_ok_and(|st| st.success())
                });
                if muxed {
                    let _ = std::fs::remove_file(&a.video);
                } else if std::fs::rename(&a.video, &file).is_err() {
                    result = Err(format!("Couldn't save {}", file.display()));
                }
            }
            if let Some((path, _, _)) = &sound {
                let _ = std::fs::remove_file(path);
            }
            *done.lock().unwrap() = Some(result);
        });
    }
}

/// How long one recording may last, seconds.
const LONGEST: f32 = 3.0 * 3600.0;

/// Takes the window's picture at the video's rate while the world is showing.
#[allow(clippy::too_many_arguments)]
pub fn capture(mut commands: Commands, mut rec: ResMut<Record>, focus: Res<Focus>, mut strategy: ResMut<TimeUpdateStrategy>, mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>) {
    let rec = &mut *rec;
    // the window says it's recording; the picture never has it
    if let Ok(mut w) = windows.single_mut() {
        match (&rec.active, rec.title.clone()) {
            (Some(_), None) => {
                rec.title = Some(w.title.clone());
                w.title = format!("{}  (recording)", w.title);
            }
            (None, Some(t)) => {
                w.title = t;
                rec.title = None;
            }
            _ => {}
        }
    }
    let Some(a) = rec.active.as_mut() else {
        if matches!(*strategy, TimeUpdateStrategy::ManualDuration(_)) && rec.cinematic {
            *strategy = TimeUpdateStrategy::Automatic;
        }
        return;
    };
    let failed = a.shared.lock().ok().and_then(|s| s.failed.clone());
    if failed.is_some() || a.since.elapsed().as_secs_f32() > LONGEST {
        *strategy = TimeUpdateStrategy::Automatic;
        rec.stop();
        return;
    }
    // menus are never filmed: the video holds the last picture while one is open
    if focus.screen != Screen::Playing {
        if a.fixed {
            *strategy = TimeUpdateStrategy::Automatic;
            a.advance = true;
        }
        return;
    }
    if a.pending.load(Ordering::Relaxed) {
        return;
    }
    let step = 1.0 / a.quality.fps() as f64;
    if a.fixed {
        if a.advance {
            *strategy = TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(step));
            a.advance = false;
            return;
        }
        *strategy = TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO);
        a.advance = true;
    } else {
        let now = a.since.elapsed().as_secs_f64();
        if now - a.last < step {
            return;
        }
        a.last = now;
    }
    a.pending.store(true, Ordering::Relaxed);
    let (shared, pending, ffmpeg, quality, enc, fixed, file) = (a.shared.clone(), a.pending.clone(), a.ffmpeg.clone(), a.quality, a.enc, a.fixed, a.video.clone());
    commands.spawn(Screenshot::primary_window()).observe(move |shot: On<ScreenshotCaptured>| {
        let img = &shot.image;
        let (w, h) = (img.width(), img.height());
        let mut s = shared.lock().unwrap();
        if s.failed.is_none() {
            let Some(data) = img.data.clone() else {
                s.failed = Some("The picture couldn't be read.".into());
                pending.store(false, Ordering::Relaxed);
                return;
            };
            if !s.started {
                s.started = true;
                s.size = UVec2::new(w, h);
                match pix_fmt(img.texture_descriptor.format) {
                    Some(pix) => match Writer::start(&ffmpeg, &args(w, h, pix, quality, enc, fixed, &file)) {
                        Ok(wr) => {
                            s.writer = Some(wr);
                            // a stepped game isn't in real time, so its sound can't be kept in step
                            if !fixed {
                                s.audio = start_audio(&file.with_extension("raw"));
                            }
                        }
                        Err(e) => s.failed = Some(e),
                    },
                    None => s.failed = Some("The window's picture is in a form recording can't use.".into()),
                }
            }
            // a window resized mid-recording would need a new file: its frames are left out
            if s.failed.is_none() && s.size == UVec2::new(w, h) {
                match s.writer.as_ref().map(|wr| wr.push(data, fixed)) {
                    Some(Ok(true)) => s.frames += 1,
                    Some(Ok(false)) => s.dropped += 1,
                    _ => s.failed = Some("ffmpeg stopped.".into()),
                }
            } else if s.failed.is_none() {
                s.dropped += 1;
            }
        }
        pending.store(false, Ordering::Relaxed);
    });
}

/// Says how a recording ended.
pub fn finished(rec: Res<Record>, mut focus: ResMut<Focus>, mut film: ResMut<crate::film::Film>) {
    let Ok(mut done) = rec.done.try_lock() else { return };
    let Some(result) = done.take() else { return };
    let line = match result {
        Ok(file) => format!("Saved {}", file.display()),
        Err(why) => why,
    };
    film.says = (line.clone(), 6.0);
    focus.status = line;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handhelds_get_the_small_size_only() {
        assert!(allowed(Quality::P720x30, true) && !allowed(Quality::P1080x30, true) && !allowed(Quality::P1440x60, true));
        assert!(Quality::ALL.iter().all(|q| allowed(*q, false)));
        // cycling on a handheld stays where it is, and elsewhere visits each in turn
        assert_eq!(Quality::P720x30.next(true), Quality::P720x30);
        let mut q = Quality::P720x30;
        let mut seen = vec![];
        for _ in 0..4 {
            q = q.next(false);
            seen.push(q);
        }
        assert_eq!(seen, [Quality::P1080x30, Quality::P1080x60, Quality::P1440x60, Quality::P720x30]);
    }

    #[test]
    fn the_names_of_files_are_dates() {
        assert_eq!(stamp(0), "potluck-19700101-000000");
        assert_eq!(stamp(1_766_488_353), "potluck-20251223-111233");
        assert_eq!(stamp(1_798_024_353), "potluck-20261223-111233");
        assert_eq!(stamp(951_782_400), "potluck-20000229-000000");
    }

    #[test]
    fn ffmpeg_is_asked_for_a_steady_even_sized_video() {
        let out = Path::new("/tmp/a.mp4");
        let a = args(1280, 800, "rgba", Quality::P1080x60, Encoder::X264, false, out);
        let s = a.join(" ");
        assert!(s.contains("-use_wallclock_as_timestamps 1") && s.contains("fps=60,scale=-2:800"), "never bigger than the window: {s}");
        assert!(s.contains("-s 1280x800") && s.contains("libx264") && s.ends_with("/tmp/a.mp4"));
        let a = args(2560, 1440, "bgra", Quality::P720x30, Encoder::Vp9, true, Path::new("/tmp/a.webm")).join(" ");
        assert!(a.contains("-framerate 30") && a.contains("scale=-2:720") && a.contains("-pix_fmt bgra") && !a.contains("wallclock") && !a.contains("fps="), "{a}");
        // an odd window height still gives an even video
        assert!(args(1281, 801, "rgba", Quality::P1440x60, Encoder::X264, false, out).join(" ").contains("scale=-2:800"));
    }

    #[test]
    fn the_encoder_is_the_best_one_ffmpeg_has() {
        let list = " V....D libvpx-vp9           libvpx VP9\n V....D libx264              libx264 H.264\n V....D mpeg4 MPEG-4";
        assert_eq!(pick_encoder(list), Some(Encoder::X264));
        assert_eq!(pick_encoder(" V....D libvpx-vp9 VP9"), Some(Encoder::Vp9));
        assert_eq!(pick_encoder(" V....D mpeg4 MPEG-4"), None);
        assert_eq!(Encoder::X264.ext(), "mp4");
        assert_eq!(Encoder::Vp9.ext(), "webm");
    }

    /// Frames through the writer make a real video, and a slow encoder drops
    /// frames instead of stopping the game. Skipped where there's no ffmpeg.
    #[test]
    fn frames_written_become_a_video() {
        let ffmpeg = ffmpeg_path();
        let Ok(enc) = probe(&ffmpeg) else { return };
        let dir = std::env::temp_dir().join(format!("potluck-record-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join(format!("a.{}", enc.ext()));
        let mut w = Writer::start(&ffmpeg, &args(64, 48, "rgba", Quality::P720x30, enc, true, &out)).unwrap();
        for n in 0..20u8 {
            let frame: Vec<u8> = (0..64 * 48).flat_map(|i| [n.wrapping_mul(10), (i % 64) as u8 * 4, 90, 255]).collect();
            assert!(w.push(frame, true).unwrap());
        }
        let said = w.finish();
        assert!(said.trim().is_empty(), "ffmpeg said {said}");
        let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
        assert!(size > 500, "a video of {size} bytes");
        // a writer that's gone says so
        assert!(w.push(vec![0; 10], true).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sound_goes_over_the_picture() {
        let ffmpeg = ffmpeg_path();
        let Ok(enc) = probe(&ffmpeg) else { return };
        let dir = std::env::temp_dir().join(format!("potluck-mux-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join(format!("v.{}", enc.ext()));
        let mut w = Writer::start(&ffmpeg, &args(64, 48, "rgba", Quality::P720x30, enc, true, &video)).unwrap();
        for n in 0..30u8 {
            let frame: Vec<u8> = (0..64 * 48).flat_map(|_| [n.wrapping_mul(8), 40, 90, 255]).collect();
            w.push(frame, true).unwrap();
        }
        assert!(w.finish().trim().is_empty());
        // a second of a tone, stereo, as the game's mix arrives
        let raw = dir.join("a.raw");
        let bytes: Vec<u8> = (0..48000).flat_map(|i| {
            let v = (i as f32 * 0.058).sin() * 0.3;
            [v, v].into_iter().flat_map(f32::to_le_bytes)
        }).collect();
        std::fs::write(&raw, bytes).unwrap();
        let out = dir.join(format!("m.{}", enc.ext()));
        let st = Command::new(&ffmpeg).args(mux_args(&video, &raw, 2, 48000, enc, &out)).output().unwrap();
        assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
        let info = Command::new(&ffmpeg).arg("-i").arg(&out).output().unwrap();
        let text = String::from_utf8_lossy(&info.stderr);
        assert!(text.contains("Audio:") && text.contains("Video:"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
