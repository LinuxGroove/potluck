//! A dev flag for trying the camera crew and the recorder without the menu:
//! `--play --filmtest=SECONDS [--filmquality=720x30|1080x30|1080x60|1440x60]
//! [--filmnorecord]` walks a loop round the spawn, sprints, jumps, breaks and
//! puts back blocks, with the crew on and a recording going (or only the crew,
//! with `--filmnorecord`, to compare frame rates), then stops, waits for the
//! file and quits. It logs the frame rate and the file. Nothing a player sees.

use bevy::prelude::*;

use crate::film::Ask;
use crate::input::Controls;
use crate::player::Me;
use crate::record::{Quality, Record};
use crate::ui::{Act, Acts, Focus, Screen, WorldInfo};

#[derive(Resource)]
struct Test {
    secs: f32,
    record: bool,
    quality: Option<Quality>,
    /// Real seconds since the world was ready, and since filming began.
    ready: f32,
    began: Option<f32>,
    stopped: Option<f32>,
    frames: Vec<f32>,
    /// Where the thickest nearby forest is, and whether we've gone there.
    forest: Option<(i32, i32)>,
    gone: bool,
    /// With no crew at all: the player's own view, to compare frame rates.
    crew: bool,
}

pub fn add(app: &mut App, secs: f32, quality: Option<String>, record: bool, forest: bool, crew: bool) {
    let quality = quality.and_then(|q| match q.as_str() {
        "720x30" => Some(Quality::P720x30),
        "1080x30" => Some(Quality::P1080x30),
        "1080x60" => Some(Quality::P1080x60),
        "1440x60" => Some(Quality::P1440x60),
        _ => None,
    });
    app.insert_resource(Test { secs, record, quality, ready: 0.0, began: None, stopped: None, frames: Vec::new(), forest: if forest { find_forest() } else { None }, gone: false, crew })
        .add_systems(Update, drive.after(crate::input::read).before(crate::ui::menu_input));
}

/// The nearest rainforest, or failing that forest, to where play starts, by
/// looking at the land's biomes every 16 blocks.
fn find_forest() -> Option<(i32, i32)> {
    use crate::world::Biome;
    const N: i32 = 50;
    let (cx, cz) = (186, 288);
    // 1 for forest, 2 for rainforest, at every 16 blocks
    let at = |i: i32, j: i32| match crate::world::biome(crate::SEED, (cx + i * 16) as f32, (cz + j * 16) as f32) {
        Biome::Rainforest => 2,
        Biome::Forest => 1,
        _ => 0,
    };
    let grid: Vec<Vec<i32>> = (-N..=N).map(|i| (-N..=N).map(|j| at(i, j)).collect()).collect();
    let mut best: Option<(i32, i32, i32)> = None;
    // the cell with the most forest within 96 blocks of it, nearer winning a tie
    for i in 6..2 * N - 5 {
        for j in 6..2 * N - 5 {
            if grid[i as usize][j as usize] == 0 {
                continue;
            }
            let mut sum = 0;
            for di in -6..=6 {
                for dj in -6..=6 {
                    sum += grid[(i + di) as usize][(j + dj) as usize];
                }
            }
            let d = (i - N) * (i - N) + (j - N) * (j - N);
            if best.is_none_or(|(_, _, bs)| sum * 1000 - d > bs) {
                best = Some((i, j, sum * 1000 - d));
            }
        }
    }
    let (i, j, _) = best?;
    let (x, z) = (cx + (i - N) * 16, cz + (j - N) * 16);
    info!("filmtest: filming in the thickest forest, at {x}, {z}");
    Some((x, z))
}

/// Seconds the world settles before filming, and the file is waited for after.
const SETTLE: f32 = 8.0;
const FINISH: f32 = 10.0;

#[allow(clippy::too_many_arguments)]
fn drive(real: Res<Time<Real>>, mut t: ResMut<Test>, mut c: ResMut<Controls>, mut me: ResMut<Me>, focus: Res<Focus>, info: Res<WorldInfo>, mut acts: ResMut<Acts>, mut rec: ResMut<Record>, mut exit: MessageWriter<AppExit>) {
    let dt = real.delta_secs();
    if !info.in_world {
        return;
    }
    t.ready += dt;
    // a welcome from a villager or any other screen is closed before filming
    if t.began.is_none() && t.ready > 3.0 && focus.screen != Screen::Playing {
        // Back, as a player closes it (a second apart, so it isn't held)
        c.back = (real.elapsed_secs() * 2.0).fract() < 0.1;
        t.ready = t.ready.min(3.0);
        return;
    }
    if let (Some((x, z)), false, true) = (t.forest, t.gone, t.ready >= SETTLE) {
        t.gone = true;
        t.ready = 0.0;
        acts.0.push(Act::Say(format!("/tp {x} {z}")));
        return;
    }
    if t.ready < SETTLE {
        return;
    }
    if let Some(q) = t.quality {
        rec.quality = q;
    }
    let now = t.ready;
    let Some(began) = t.began else {
        t.began = Some(now);
        if t.crew {
            acts.0.push(Act::Film(if t.record { Ask::Record } else { Ask::Crew }));
        }
        info!("filmtest: filming starts ({}, {:?})", if t.record { "recording" } else { "crew only" }, rec.quality);
        return;
    };
    let at = now - began;
    if let Some(stopped) = t.stopped {
        if now - stopped > FINISH {
            exit.write(AppExit::Success);
        }
        return;
    }
    if at < 1.0 {
        return;
    }
    let at = at - 1.0;
    if at >= t.secs {
        let mut f = std::mem::take(&mut t.frames);
        f.sort_by(|a, b| a.total_cmp(b));
        let n = f.len().max(1) as f32;
        let mean = f.iter().sum::<f32>() / n;
        let slow = f.get(f.len().saturating_sub(f.len() / 100 + 1)).copied().unwrap_or(0.0);
        info!("filmtest: {} frames in {:.1} s: {:.1} fps on average, 99th percentile frame {:.1} ms, worst {:.1} ms", f.len(), at, 1.0 / mean.max(1e-6), slow * 1000.0, f.last().copied().unwrap_or(0.0) * 1000.0);
        if let Some((secs, dropped)) = rec.progress() {
            info!("filmtest: recorded {secs:.1} s, {dropped} frames dropped");
        }
        t.stopped = Some(now);
        if !t.crew {
        } else if t.record {
            acts.0.push(Act::Film(Ask::Record));
        } else {
            acts.0.push(Act::Film(Ask::Crew));
        }
        return;
    }
    t.frames.push(dt);
    // a loop: walk, turning slowly; sprint a while; jump now and then; look
    // down and break a block, then put one back
    let lap = at % 20.0;
    c.mv = Vec2::new(0.0, 1.0);
    c.look.x = 0.35 * dt;
    c.sprint = (6.0..14.0).contains(&lap);
    c.sprint_pressed = c.sprint;
    c.jump = (3.0..3.3).contains(&lap) || (9.0..9.3).contains(&lap);
    c.jump_pressed = c.jump && ((lap - 3.0).abs() < dt || (lap - 9.0).abs() < dt);
    if (14.0..17.0).contains(&lap) {
        c.mv = Vec2::ZERO;
        me.pitch = -0.6;
        let phase = lap - 14.0;
        c.break_pressed = (phase - 0.5).abs() < dt;
        c.break_held = phase > 0.5 && phase < 1.0;
        c.place_pressed = (phase - 2.0).abs() < dt;
    } else if lap >= 17.0 {
        me.pitch = me.pitch.max(-0.6) * 0.0;
    }
}
