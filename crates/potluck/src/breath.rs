//! A creature's fire breath (`self:animate("breathe")`): a thick cone of
//! flame from its mouth for as long as it breathes. It's only what you see;
//! what the fire does is up to the creation that breathes it.

use std::collections::HashMap;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::creatures::{BodyView, Herd};

/// Puffs of flame a second.
const RATE: f32 = 480.0;
/// The most alive at once, over every creature breathing.
const MOST: usize = 900;
/// White hot, yellow, orange, red and a last wisp of smoke: (color, glow).
const COLORS: [([f32; 4], f32); 5] = [([1.0, 0.95, 0.6, 0.95], 7.0), ([1.0, 0.68, 0.1, 0.92], 5.0), ([1.0, 0.42, 0.05, 0.85], 3.0), ([0.82, 0.12, 0.03, 0.7], 1.6), ([0.2, 0.17, 0.15, 0.35], 0.0)];

#[derive(Component)]
pub struct Puff {
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
    color: usize,
}

#[derive(Default)]
pub struct State {
    look: Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)>,
    /// Each breathing creature's breath count and how far into it.
    breathing: HashMap<u64, (u32, f32, f32)>,
    seed: u64,
}

/// A number from 0 to 1, the next of a run.
fn roll(seed: &mut u64) -> f32 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

pub fn draw(mut commands: Commands, time: Res<Time>, herd: Res<Herd>, views: Query<(&BodyView, &Transform), Without<Puff>>, mut puffs: Query<(Entity, &mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut state: Local<State>) {
    let dt = time.delta_secs().min(0.1);
    let state = &mut *state;
    let (mesh, colors) = state.look.get_or_insert_with(|| {
        let colors = COLORS
            .iter()
            .map(|(c, glow)| {
                mats.add(StandardMaterial {
                    base_color: Color::srgba(c[0], c[1], c[2], c[3]),
                    emissive: LinearRgba::rgb(c[0] * glow, c[1] * glow * 0.7, c[2] * glow * 0.4),
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: 1.0,
                    ..default()
                })
            })
            .collect();
        (meshes.add(Cuboid::new(1.0, 1.0, 1.0)), colors)
    });
    let mut alive = 0;
    for (e, mut p, mut t, mut m) in &mut puffs {
        p.age += dt;
        let u = p.age / p.life;
        if u >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        alive += 1;
        // it slows and lifts as it burns out, swelling and then going
        p.vel *= 1.0 - (1.6 * dt).min(0.5);
        p.vel.y += 3.0 * dt;
        t.translation += p.vel * dt;
        let grow = 0.4 + 1.3 * u.min(0.75);
        let fade = ((1.0 - u) / 0.25).min(1.0);
        t.scale = Vec3::splat(p.size * grow * fade);
        t.rotate_local_y(dt * 5.0);
        t.rotate_local_x(dt * 3.5);
        let color = ((u * COLORS.len() as f32) as usize).min(COLORS.len() - 1);
        if color != p.color {
            p.color = color;
            m.0 = colors[color].clone();
        }
    }
    state.breathing.retain(|id, _| herd.bodies.get(id).is_some_and(|b| b.act.as_ref().is_some_and(|a| a.name == "breathe")));
    for (view, t) in &views {
        let Some(b) = herd.bodies.get(&view.id) else { continue };
        let Some(act) = b.act.as_ref().filter(|a| a.name == "breathe") else { continue };
        let entry = state.breathing.entry(view.id).or_insert((act.n, 0.0, 0.0));
        if entry.0 != act.n {
            *entry = (act.n, 0.0, 0.0);
        }
        entry.1 += dt;
        if entry.1 > act.secs {
            continue;
        }
        entry.2 += RATE * dt;
        // from the end of its beak, or the front of its head
        let part = b.parts.iter().find(|p| p.name == "beak").or_else(|| b.parts.iter().find(|p| p.name == "head"));
        let mouth = part.map_or(Vec3::new(0.0, b.half.y * 1.6, -b.half.z), |p| p.at - Vec3::Z * p.size.z / 2.0);
        let from = t.translation + t.rotation * mouth;
        let ahead = t.rotation * Vec3::new(0.0, -0.15, -1.0).normalize();
        let (dir, far) = match act.at {
            Some(at) if at.distance(from) > 0.5 => ((at - from).normalize(), at.distance(from)),
            _ => (ahead, 13.0),
        };
        let speed = (far * 2.0).clamp(16.0, 34.0);
        let side = dir.any_orthonormal_vector();
        let up = dir.cross(side);
        while entry.2 >= 1.0 {
            entry.2 -= 1.0;
            if alive >= MOST {
                continue;
            }
            alive += 1;
            let seed = &mut state.seed;
            let turn = roll(seed) * std::f32::consts::TAU;
            let wide = roll(seed).sqrt() * 0.2;
            let going = (dir + (side * turn.cos() + up * turn.sin()) * wide).normalize() * speed * (0.75 + 0.35 * roll(seed));
            // spread through the frame it was born in, so the stream has no gaps
            let along = going * dt * roll(seed);
            let size = 0.14 + 0.24 * roll(seed);
            commands.spawn((
                Puff { vel: going, age: 0.0, life: 0.45 + 0.4 * roll(seed), size, color: 0 },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(colors[0].clone()),
                Transform::from_translation(from + along).with_scale(Vec3::splat(size * 0.35)),
                NotShadowCaster,
                crate::render::NotRaytraced,
            ));
        }
    }
}
