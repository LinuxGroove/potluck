//! `--record=FILE.mp4`: the window's own pictures piped to ffmpeg.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

use bevy::prelude::*;

/// `--record=FILE.mp4`: the window's own pictures, in real time, piped to
/// ffmpeg for the whole run. Stops with the game, or when the file
/// `FILE.stop` appears. Both queues are short, so a slow encoder or readback
/// drops pictures instead of holding them.
#[derive(Resource)]
struct Rec {
    tx: std::sync::mpsc::SyncSender<Picture>,
    flying: Arc<AtomicU32>,
    every: f32,
    since: f32,
    file: String,
    checked: f32,
}

struct Picture {
    bytes: Vec<u8>,
    size: (u32, u32),
    at: Instant,
}

fn record(time: Res<Time>, mut rec: ResMut<Rec>, mut commands: Commands, mut exit: MessageWriter<AppExit>) {
    rec.since += time.delta_secs();
    rec.checked += time.delta_secs();
    if rec.checked > 1.0 {
        rec.checked = 0.0;
        if std::path::Path::new(&format!("{}.stop", rec.file)).exists() {
            exit.write(AppExit::Success);
        }
    }
    if rec.since < rec.every || rec.flying.load(Ordering::Relaxed) >= 2 {
        return;
    }
    rec.since = (rec.since - rec.every).min(rec.every);
    rec.flying.fetch_add(1, Ordering::Relaxed);
    let (tx, flying, at) = (rec.tx.clone(), rec.flying.clone(), Instant::now());
    commands.spawn(bevy::render::view::screenshot::Screenshot::primary_window()).observe(move |shot: On<bevy::render::view::screenshot::ScreenshotCaptured>| {
        flying.fetch_sub(1, Ordering::Relaxed);
        if let Ok(d) = shot.image.clone().try_into_dynamic() {
            let rgba = d.to_rgba8();
            let size = (rgba.width(), rgba.height());
            let _ = tx.try_send(Picture { bytes: rgba.into_raw(), size, at });
        }
    });
}

pub fn start_recording(app: &mut App, file: String, fps: u32) {
    let (tx, rx) = std::sync::mpsc::sync_channel::<Picture>(3);
    let path = file.clone();
    std::thread::spawn(move || {
        use std::io::Write;
        // the encoder, the pictures' size, when the first was taken, and how many are in
        let mut out: Option<(std::process::Child, (u32, u32), Instant, u64)> = None;
        while let Ok(p) = rx.recv() {
            if out.is_none() {
                let child = std::process::Command::new("ffmpeg")
                    .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", p.size.0, p.size.1), "-r", &fps.to_string(), "-i", "-"])
                    .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-g", "60", "-movflags", "frag_keyframe+empty_moov+default_base_moof"])
                    .arg(&path)
                    .stdin(std::process::Stdio::piped())
                    .spawn();
                let Ok(child) = child else { break };
                out = Some((child, p.size, p.at, 0));
            }
            let Some((child, size, first, written)) = out.as_mut() else { break };
            if p.size != *size {
                continue;
            }
            // as many copies as keep the film on the clock
            let due = (p.at.saturating_duration_since(*first).as_secs_f64() * fps as f64) as u64 + 1;
            let copies = due.saturating_sub(*written).min(fps as u64 * 5);
            let Some(pipe) = child.stdin.as_mut() else { break };
            for _ in 0..copies {
                if pipe.write_all(&p.bytes).is_err() {
                    return;
                }
            }
            *written = due;
        }
        if let Some((mut child, ..)) = out {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    });
    app.insert_resource(Rec { tx, flying: Arc::new(AtomicU32::new(0)), every: 1.0 / fps as f32, since: 0.0, file, checked: 0.0 });
    app.add_systems(Update, record);
}

