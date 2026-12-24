//! What a player sees of a game's stage: its camera, how the world looks,
//! the uniform they wear and the title card.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;

use super::{Air, Camera, Stage, View};
use crate::player::{MainCamera, Me};
use crate::render::{NotRaytraced, Sun, Tier};
use crate::settings::Settings;
use crate::ui::{Focus, Fonts, Screen, WorldInfo};
use crate::world::Voxels;

/// The part of the stage that holds now: none of it outside a world, and no
/// camera or colors for a player who keeps Potluck's own screen.
pub fn settle(mut me: ResMut<Me>, mut settings: ResMut<Settings>, info: Res<WorldInfo>) {
    if !info.in_world && me.stage != Stage::default() {
        me.stage = Stage::default();
    }
    let on = settings.game_huds && !settings.spectator;
    let shot = me.stage.camera.clone().filter(|c| on && c.view != View::Own);
    if me.shot != shot {
        me.shot = shot;
    }
    let air = me.stage.air.clone().filter(|_| settings.game_huds);
    if me.air_now != air {
        me.air_now = air;
    }
    let dress = me.stage.dress.clone();
    if settings.dress != dress {
        settings.dress = dress;
    }
}

/// Where the camera is on its way from one view to another.
#[derive(Resource, Default)]
pub struct Blend {
    from: Option<(Vec3, Quat)>,
    was: Option<Camera>,
    t: f32,
    long: f32,
}

/// Farther than this it cuts, since the way there would be through walls.
const CUT: f32 = 48.0;
/// The farthest from the player a fixed camera may stand: the land past it
/// may not be here.
const FIXED_WITHIN: f32 = 96.0;

/// Stops short of blocks on the way from `eye` along `way`.
pub(crate) fn clear(voxels: &Voxels, eye: Vec3, way: Vec3, far: f32) -> f32 {
    let mut s = 0.0;
    while s < far {
        s += 0.1;
        if crate::blocks::is_solid(voxels.at((eye + way * s).floor().as_ivec3())) {
            return (s - 0.4).max(0.3);
        }
    }
    far
}

/// Where a game's camera stands and how it's turned, always level.
pub fn place(c: &Camera, voxels: &Voxels, feet: Vec3, eye: Vec3, yaw: f32, pitch: f32) -> (Vec3, Quat) {
    let turn = |yaw: f32, pitch: f32| Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    match c.view {
        View::Own | View::First => (eye, turn(yaw, pitch)),
        View::Behind | View::Shoulder => {
            let rot = turn(yaw, pitch);
            let mut from = feet + Vec3::Y * c.height;
            if c.view == View::Shoulder {
                let side = turn(yaw, 0.0) * Vec3::X;
                from += side * clear(voxels, from, side, 0.7);
            }
            let back = rot * Vec3::Z;
            (from + back * clear(voxels, from, back, c.distance), rot)
        }
        // roofs and walls may stand in the way of these: a maker's to mind
        View::Top => {
            let rot = turn(c.facing, -c.tilt);
            (feet + Vec3::Y + rot * Vec3::Z * c.distance, rot)
        }
        View::Side => {
            let rot = turn(c.facing, -(c.height - 1.0).atan2(c.distance).clamp(-1.2, 1.2));
            (feet + Vec3::Y + rot * Vec3::Z * c.distance, rot)
        }
        View::Fixed => {
            let at = Vec3::from_array(c.at.unwrap_or_default());
            let at = feet + (at - feet).clamp_length_max(FIXED_WITHIN);
            let to = c.look.map_or(feet + Vec3::Y * c.height, Vec3::from_array);
            let d = (to - at).try_normalize().unwrap_or(Vec3::NEG_Z);
            (at, turn((-d.x).atan2(-d.z), d.y.clamp(-0.999, 0.999).asin()))
        }
    }
}

/// The camera, on its way slowly when the view changes.
pub fn shoot(blend: &mut Blend, shot: Option<&Camera>, goal: (Vec3, Quat), now: (Vec3, Quat), dt: f32) -> (Vec3, Quat) {
    // what it follows may change every tick; only another kind of view, or
    // another spot, is a change to ease into
    let kind = |c: Option<&Camera>| c.map(|c| (c.view, c.at.map(|a| a.map(|n| n as i32)), (c.facing * 100.0) as i32, (c.distance * 10.0) as i32, (c.height * 10.0) as i32, (c.tilt * 100.0) as i32));
    if kind(shot) != kind(blend.was.as_ref()) {
        blend.long = shot.or(blend.was.as_ref()).map_or(1.2, |c| c.blend);
        blend.was = shot.cloned();
        blend.from = (now.0.distance(goal.0) < CUT).then_some(now);
        blend.t = 0.0;
    }
    let Some(from) = blend.from else { return goal };
    blend.t += dt / blend.long.max(0.1);
    if blend.t >= 1.0 || from.0.distance(goal.0) > CUT * 2.0 {
        blend.from = None;
        return goal;
    }
    let k = blend.t * blend.t * (3.0 - 2.0 * blend.t);
    let rot = from.1.slerp(goal.1, k);
    // the horizon stays level on the way
    let (yaw, pitch, _) = rot.to_euler(EulerRot::YXZ);
    (from.0.lerp(goal.0, k), Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0))
}

/// The sky a game painted, behind everything.
#[derive(Component)]
pub struct Painted;

/// What the colors are now, on their way to what the game asked.
#[derive(Resource, Default)]
pub struct AirNow {
    share: f32,
    air: Air,
    shown: Option<([u8; 3], [u8; 3])>,
}

fn rgb(c: [u8; 3]) -> Vec3 {
    Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0
}

/// Colors over what `render::sky` worked out this frame.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn air(
    mut commands: Commands,
    time: Res<Time>,
    me: Res<Me>,
    settings: Res<Settings>,
    mut now: ResMut<AirNow>,
    mut cam: Query<(&Transform, &mut DistanceFog, &mut bevy::render::view::ColorGrading, &mut bevy::camera::Exposure), With<MainCamera>>,
    mut sun: Query<&mut DirectionalLight, With<Sun>>,
    mut sky: Query<(&mut Transform, &mut Visibility, &Mesh3d, &MeshMaterial3d<StandardMaterial>), (With<Painted>, Without<MainCamera>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let want = me.air_now.as_ref();
    let step = time.delta_secs().min(0.1) / 1.5;
    now.share = (now.share + if want.is_some() { step } else { -step }).clamp(0.0, 1.0);
    if let Some(w) = want {
        now.air = w.clone();
    }
    let k = now.share * now.share * (3.0 - 2.0 * now.share);
    let (a, medium) = (now.air.clone(), Tier::drawn(&settings.lighting) >= Tier::Medium);
    if let Ok((at, mut fog, mut grade, mut ex)) = cam.single_mut().map(|c| (c.0.translation, c.1, c.2, c.3)) {
        if k > 0.0 && !me.under_water {
            if let Some(c) = a.fog.or(a.horizon).or(a.sky) {
                let (was, to) = (fog.color.to_srgba(), rgb(c));
                let mixed = was.to_vec3().lerp(to, k);
                fog.color = Color::srgba(mixed.x, mixed.y, mixed.z, was.alpha + (1.0 - was.alpha) * k);
                let glow = fog.directional_light_color.alpha() * (1.0 - k);
                fog.directional_light_color.set_alpha(glow);
            }
            if let (Some(r), FogFalloff::Linear { start, end }) = (a.reach, &mut fog.falloff) {
                *end += (r - *end) * k;
                *start += ((r * 0.25).min(*start) - *start) * k;
            }
        }
        if k > 0.0 {
            grade.global.temperature += 0.2 * a.warmth.unwrap_or(0.0) * k;
            grade.global.post_saturation *= 1.0 + (a.color.unwrap_or(1.0).max(0.05) - 1.0) * k;
            ex.ev100 -= 1.2 * a.bright.unwrap_or(0.0) * k;
        }
        let paint = a.sky.or(a.horizon).filter(|_| k > 0.0 && !me.under_water);
        match (sky.single_mut(), paint) {
            (Err(_), Some(_)) => {
                let mat = mats.add(StandardMaterial { unlit: true, fog_enabled: false, double_sided: true, cull_mode: None, alpha_mode: AlphaMode::Opaque, ..default() });
                commands.spawn((Mesh3d(meshes.add(crate::render::dome::mesh())), MeshMaterial3d(mat), Transform::default(), Visibility::Hidden, Painted, NotShadowCaster, NotShadowReceiver, bevy::camera::visibility::NoFrustumCulling, NotRaytraced));
                now.shown = None;
            }
            (Ok((mut t, mut v, mesh, mat)), Some(top)) => {
                let low = a.horizon.or(a.fog).unwrap_or(top);
                t.translation = at;
                t.scale = Vec3::splat(if medium { PAINTED_FAR / crate::render::dome::RADIUS } else { 0.975 });
                v.set_if_neq(Visibility::Inherited);
                // it comes in over the real sky
                let blend = if k < 1.0 { AlphaMode::Blend } else { AlphaMode::Opaque };
                if mats.get(&mat.0).is_some_and(|m| m.alpha_mode != blend || (m.base_color.alpha() - k).abs() > 0.002) {
                    if let Some(mut m) = mats.get_mut(&mat.0) {
                        m.alpha_mode = blend;
                        m.base_color = Color::WHITE.with_alpha(k);
                    }
                }
                if now.shown != Some((top, low)) {
                    if let Some(mut m) = meshes.get_mut(&mesh.0) {
                        paint_sky(&mut m, top, low);
                        now.shown = Some((top, low));
                    }
                }
            }
            (Ok((_, mut v, _, _)), None) => {
                v.set_if_neq(Visibility::Hidden);
            }
            _ => {}
        }
    }
    if let (Some(c), Ok(mut l), true) = (a.light, sun.single_mut(), k > 0.0) {
        let mixed = l.color.to_srgba().to_vec3().lerp(rgb(c), k);
        l.color = Color::srgb(mixed.x, mixed.y, mixed.z);
    }
}

/// Past the stars (`render::stars`), which a painted sky hides.
const PAINTED_FAR: f32 = 15_000.0;

fn paint_sky(m: &mut Mesh, top: [u8; 3], low: [u8; 3]) {
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
    let colors: Vec<[f32; 4]> = pos
        .iter()
        .map(|p| {
            let up = Vec3::from_array(*p).normalize().y;
            let c = rgb(low).lerp(rgb(top), crate::noise::smooth(0.0, 0.55, up));
            Color::srgb(c.x, c.y, c.z).to_linear().to_f32_array()
        })
        .collect();
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
}

// ---------- the title card ----------

#[derive(Component)]
pub struct CardBox;
#[derive(Component)]
pub struct CardWords(bool);

/// How far through a card is, and how much of it shows: a slow fade in and
/// out, nothing moving.
pub fn shown(t: f32, seconds: f32) -> f32 {
    (t / 0.5).min((seconds - t) / 0.7).clamp(0.0, 1.0)
}

/// The title card, up while it lasts and nothing's in its way. It takes no
/// buttons, so play and Leave never wait for it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn card(
    mut commands: Commands,
    me: Res<Me>,
    focus: Res<Focus>,
    info: Res<WorldInfo>,
    fonts: Res<Fonts>,
    chat: Res<crate::chat::Chat>,
    time: Res<Time>,
    windows: Query<&Window>,
    mut at: Local<(u32, f32)>,
    mut up: Query<(&mut Visibility, &mut Node), With<CardBox>>,
    mut words: Query<(&CardWords, &mut Text, &mut TextColor, &mut TextFont, &mut TextShadow)>,
) {
    let Ok((mut v, mut node)) = up.single_mut() else {
        commands
            .spawn((CardBox, Node { position_type: PositionType::Absolute, top: percent(24), width: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::horizontal(percent(6)), ..default() }, Visibility::Hidden, Pickable::IGNORE))
            .with_children(|b| {
                for big in [true, false] {
                    let font = if big { fonts.heading.clone() } else { fonts.lines.clone() };
                    b.spawn((CardWords(big), Text::new(""), TextFont { font: font.into(), ..default() }, TextColor(Color::NONE), TextLayout::justify(Justify::Center), TextShadow { offset: Vec2::splat(2.0), color: Color::NONE }));
                }
            });
        return;
    };
    let c = me.stage.card.as_ref().filter(|_| info.in_world);
    let Some(c) = c else {
        v.set_if_neq(Visibility::Hidden);
        *at = (0, 0.0);
        return;
    };
    if at.0 != c.n {
        *at = (c.n, 0.0);
    }
    if matches!(focus.screen, Screen::Playing) {
        at.1 += time.delta_secs();
    }
    let k = shown(at.1, c.seconds);
    let want = if k > 0.0 && matches!(focus.screen, Screen::Playing) { Visibility::Inherited } else { Visibility::Hidden };
    v.set_if_neq(want);
    if want == Visibility::Hidden {
        return;
    }
    let s = windows.iter().next().map_or(1.0, |w| crate::ui::draw::scale(w.height()));
    node.row_gap = px(6.0 * s);
    for (big, mut t, mut color, mut font, mut shadow) in &mut words {
        let says = chat.mask(if big.0 { &c.title } else { &c.line });
        if t.0 != says {
            t.0 = says;
        }
        let shade = if big.0 { Color::srgb_u8(c.color[0], c.color[1], c.color[2]) } else { Color::WHITE };
        color.0 = shade.with_alpha(k);
        shadow.color = Color::srgba(0.0, 0.0, 0.0, 0.7 * k);
        let size = FontSize::Px(if big.0 { 44.0 } else { 20.0 } * s);
        if font.font_size != size {
            font.font_size = size;
        }
    }
}

pub fn add(app: &mut App) {
    app.init_resource::<Blend>().init_resource::<AirNow>().add_systems(Update, (settle.before(crate::player::look), air.after(crate::render::sky).before(crate::render::zoom), card.after(crate::Sim)));
}
