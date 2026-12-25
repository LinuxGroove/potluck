//! Health and hunger on the screen: hearts at the left of the hotbar and
//! drumsticks at the right. Ten of each, two points to an icon: a full icon
//! is two points, a half is one, an empty outline is what's lost. Gold hearts
//! above the red ones are absorption (`world.absorb`), which takes hurts
//! before health does. A yellow ring round a drumstick is saturation
//! (`ui.food`), which is used up before food is. Both rows shake a little
//! when low, unless the player turned that off or Reduce flashing is on.
//!
//! The icons are drawn from shapes at start (no picture files), so they stay
//! sharp at any size. Players can pick numbers (`20/20`) or the plain bars
//! instead (the `vitals` setting).

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::player::{Me, MAX_HEALTH};
use crate::settings::Settings;
use crate::ui::{Fonts, Hud, WorldInfo};

/// Icons in a row, and how many points each is worth.
pub const ICONS: usize = 10;
pub const POINTS: i32 = 2;
/// An icon's size and where the next one starts, in pixels.
const SIZE: f32 = 18.0;
const STEP: f32 = 19.0;
/// Half the hotbar's width (nine 56 pixel slots with 6 between): the rows
/// line up with its ends.
const HOTBAR_HALF: f32 = 276.0;
/// Rows shake at this many points or fewer: three hearts, three drumsticks.
pub const LOW: f32 = 6.0;
/// How wide the numbers style's words may be.
const TEXT_WIDE: f32 = 300.0;
/// The pictures are drawn this many pixels square.
const PICTURE: usize = 40;

/// How health and hunger show, by the `vitals` setting.
pub const STYLES: &[(&str, &str)] = &[("icons", "Hearts and drumsticks"), ("numbers", "Numbers"), ("bars", "Bars")];

/// The setting's value as words for the settings page.
pub fn style_name(style: &str) -> &'static str {
    STYLES.iter().find(|(k, _)| *k == style).map_or(STYLES[0].1, |s| s.1)
}

/// The style after this one, round the list.
pub fn next_style(style: &str) -> &'static str {
    let at = STYLES.iter().position(|(k, _)| *k == style).unwrap_or(0);
    STYLES[(at + 1) % STYLES.len()].0
}

/// How much of an icon is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fill {
    Full,
    Half,
    Empty,
}

/// What each of the ten icons in a row shows for this many points: the
/// first fills first.
pub fn fills(points: f32) -> [Fill; ICONS] {
    // a part of a point still counts as one, so a sliver of health shows
    let p = points.max(0.0).ceil() as i32;
    std::array::from_fn(|i| {
        let i = i as i32;
        if p >= POINTS * (i + 1) {
            Fill::Full
        } else if p >= POINTS * i + 1 {
            Fill::Half
        } else {
            Fill::Empty
        }
    })
}

/// How many drumsticks wear the saturation ring: one for every two points,
/// and only on drumsticks that have food in them.
pub fn ringed(food: f32, saturation: f32) -> usize {
    let filled = fills(food).iter().filter(|f| **f != Fill::Empty).count();
    ((saturation.max(0.0) / POINTS as f32).ceil() as usize).min(filled)
}

/// Whether a row shakes: it's low, and neither the setting nor Reduce
/// flashing says to keep still.
pub fn shaking(points: f32, settings: &Settings) -> bool {
    points <= LOW && settings.vitals_shake && !settings.reduce_flashing
}

/// How far an icon is off its place now, in whole pixels (-1, 0 or 1): a
/// small shake 12 times a second, each icon its own way.
pub fn shake(t: f64, i: usize) -> f32 {
    let step = (t * 12.0) as u64;
    let h = step.wrapping_mul(2654435761).wrapping_add((i as u64 + 1).wrapping_mul(40503)).wrapping_mul(0x9E3779B97F4A7C15) >> 40;
    (h % 3) as f32 - 1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Heart(Fill),
    /// An absorption heart: full or half.
    Gold(Fill),
    /// A drumstick, and whether it has the saturation ring.
    Drum(Fill, bool),
}

/// The pictures, made once.
#[derive(Resource, Default)]
pub struct Icons(pub HashMap<Icon, Handle<Image>>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Hearts,
    Gold,
    Food,
}

/// One icon of a row.
#[derive(Component)]
pub struct VitalIcon(Row, usize);
/// A row's box: hearts and gold at the left of the hotbar (`false`), food at
/// the right (`true`).
#[derive(Component)]
pub struct VitalGroup(bool);
/// The gold row, shown only while there's absorption.
#[derive(Component)]
pub struct GoldRow;
/// The numbers style's words: health (`false`) and food (`true`).
#[derive(Component)]
pub struct VitalText(bool);

const HEART_RED: [u8; 3] = [230, 50, 50];
const GOLD: [u8; 3] = [255, 205, 40];
const MEAT: [u8; 3] = [205, 115, 45];
const BONE: [u8; 3] = [240, 228, 200];
const RING: [u8; 3] = [255, 214, 64];

fn heart_in(u: f32, v: f32, shrink: f32) -> bool {
    let (u, v) = (u / shrink * 1.25, v / shrink * 1.25 + 0.1);
    (u * u + v * v - 1.0).powi(3) - u * u * v.powi(3) <= 0.0
}

fn segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (px - a.0 - t * dx).hypot(py - a.1 - t * dy)
}

/// Whether (u, v) is in the meat, and whether in the bone, with each
/// shrunk by `m` (grown when it's negative).
fn drum_in(u: f32, v: f32, m: f32) -> (bool, bool) {
    let (c, s) = ((-0.7f32).cos(), (-0.7f32).sin());
    let (x, y) = (u - 0.2, v - 0.25);
    let (a, b) = ((x * c - y * s) / (0.74 - m), (x * s + y * c) / (0.62 - m));
    let meat = a * a + b * b <= 1.0;
    let r = 0.13 - m * 0.6;
    let k = 0.17 - m * 0.6;
    let bone = segment(u, v, (-0.15, -0.15), (-0.62, -0.62)) <= r || (u + 0.72).hypot(v + 0.52) <= k || (u + 0.52).hypot(v + 0.72) <= k;
    (meat, bone)
}

fn rgba(c: [u8; 3], a: u8) -> [f32; 4] {
    [c[0] as f32, c[1] as f32, c[2] as f32, a as f32]
}

/// One pixel's colour (not yet averaged over its samples) of an icon.
fn paint(icon: Icon, u: f32, v: f32) -> [f32; 4] {
    const NONE: [f32; 4] = [0.0; 4];
    match icon {
        Icon::Heart(fill) | Icon::Gold(fill) => {
            if !heart_in(u, v, 1.0) {
                return NONE;
            }
            let gold = matches!(icon, Icon::Gold(_));
            let (outline, body) = if gold { ([110, 80, 0], GOLD) } else { ([60, 10, 16], HEART_RED) };
            if !heart_in(u, v, 0.8) {
                return rgba(if fill == Fill::Empty { [96, 40, 48] } else { outline }, 255);
            }
            let lit = match fill {
                Fill::Full => true,
                Fill::Half => u < 0.0,
                Fill::Empty => false,
            };
            if !lit {
                return rgba([20, 8, 12], 130);
            }
            if (u + 0.45).hypot(v - 0.42) < 0.14 {
                return rgba([255, 235, 220], 255);
            }
            rgba(body, 255)
        }
        Icon::Drum(fill, ring) => {
            let (u, v) = (u * 1.3, v * 1.3);
            let (meat, bone) = drum_in(u, v, 0.0);
            if !(meat || bone) {
                if ring {
                    let (rm, rb) = drum_in(u, v, -0.1);
                    if rm || rb {
                        return rgba(RING, 255);
                    }
                }
                return NONE;
            }
            let (im, ib) = drum_in(u, v, 0.07);
            if !(im || ib) {
                return rgba(if fill == Fill::Empty { [96, 76, 64] } else { [70, 30, 10] }, 255);
            }
            let lit = match fill {
                Fill::Full => true,
                Fill::Half => u > 0.0,
                Fill::Empty => false,
            };
            if !lit {
                return rgba([20, 14, 10], 130);
            }
            if im && (u - 0.35).hypot(v - 0.55) < 0.12 {
                return rgba([255, 214, 160], 255);
            }
            rgba(if im { MEAT } else { BONE }, 255)
        }
    }
}

/// An icon's picture, drawn smooth: each pixel is the average of 16 samples.
pub fn picture(icon: Icon) -> Image {
    let mut data = Vec::with_capacity(PICTURE * PICTURE * 4);
    for py in 0..PICTURE {
        for px in 0..PICTURE {
            let mut acc = [0.0f32; 4];
            for sy in 0..4 {
                for sx in 0..4 {
                    let u = ((px as f32 + (sx as f32 + 0.5) / 4.0) / PICTURE as f32) * 2.0 - 1.0;
                    let v = 1.0 - ((py as f32 + (sy as f32 + 0.5) / 4.0) / PICTURE as f32) * 2.0;
                    let c = paint(icon, u, v);
                    // average the colour weighted by how solid each sample is
                    for k in 0..3 {
                        acc[k] += c[k] * c[3];
                    }
                    acc[3] += c[3];
                }
            }
            let a = acc[3] / 16.0;
            for k in 0..3 {
                data.push(if acc[3] > 0.0 { (acc[k] / acc[3]).round() as u8 } else { 0 });
            }
            data.push(a.round() as u8);
        }
    }
    let size = Extent3d { width: PICTURE as u32, height: PICTURE as u32, depth_or_array_layers: 1 };
    let mut img = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD);
    img.sampler = ImageSampler::linear();
    img
}

/// Every icon there is.
pub fn all_icons() -> Vec<Icon> {
    let mut v = vec![];
    for f in [Fill::Full, Fill::Half, Fill::Empty] {
        v.push(Icon::Heart(f));
        v.push(Icon::Drum(f, false));
        if f != Fill::Empty {
            v.push(Icon::Gold(f));
            v.push(Icon::Drum(f, true));
        }
    }
    v
}

/// Draws the icons and puts them and the numbers' words on the screen.
pub fn spawn(mut commands: Commands, fonts: Res<Fonts>, mut images: ResMut<Assets<Image>>) {
    let mut icons = Icons::default();
    for icon in all_icons() {
        icons.0.insert(icon, images.add(picture(icon)));
    }
    let full = |row: Row| icons.0[&match row {
        Row::Hearts => Icon::Heart(Fill::Full),
        Row::Gold => Icon::Gold(Fill::Full),
        Row::Food => Icon::Drum(Fill::Full, false),
    }]
    .clone();
    let ui = fonts.ui.clone();
    let width = ICONS as f32 * STEP;
    // above the hotbar and the XP bar and its level
    let bottom = 88.0 + crate::touch::up();
    for right in [false, true] {
        let left = if right { HOTBAR_HALF - width } else { -HOTBAR_HALF };
        commands
            .spawn((
                Hud,
                VitalGroup(right),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(50),
                    margin: UiRect::left(px(left)),
                    bottom: px(bottom),
                    width: px(width),
                    flex_direction: FlexDirection::ColumnReverse,
                    row_gap: px(2),
                    display: Display::None,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|g| {
                let rows: &[Row] = if right { &[Row::Food] } else { &[Row::Hearts, Row::Gold] };
                for &row in rows {
                    let mut node = Node { width: px(width), height: px(SIZE), flex_direction: if right { FlexDirection::RowReverse } else { FlexDirection::Row }, ..default() };
                    if row == Row::Gold {
                        node.display = Display::None;
                    }
                    let mut r = g.spawn((node, Pickable::IGNORE));
                    if row == Row::Gold {
                        r.insert(GoldRow);
                    }
                    r.with_children(|r| {
                        for i in 0..ICONS {
                            r.spawn((
                                VitalIcon(row, i),
                                ImageNode::new(full(row)),
                                Node { width: px(SIZE), height: px(SIZE), margin: UiRect::right(px(STEP - SIZE)), ..default() },
                                Pickable::IGNORE,
                            ));
                        }
                    });
                }
            });
        // the numbers style's words, in the same places
        commands.spawn((
            Hud,
            VitalText(right),
            Text::new(""),
            TextFont { font: ui.clone().into(), font_size: FontSize::Px(17.0), ..default() },
            TextColor(if right { Color::srgb(1.0, 0.8, 0.35) } else { Color::srgb(1.0, 0.45, 0.42) }),
            TextLayout::justify(if right { Justify::Left } else { Justify::Right }),
            crate::map::shadow(),
            Node { position_type: PositionType::Absolute, left: percent(50), margin: UiRect::left(px(if right { left } else { left + width - TEXT_WIDE })), bottom: px(bottom - 1.0), width: px(TEXT_WIDE), display: Display::None, ..default() },
            Pickable::IGNORE,
        ));
    }
    commands.insert_resource(icons);
}

/// The hunger bar's food and saturation, if a creation has set one.
pub fn food_of(me: &Me) -> Option<(f32, f32)> {
    me.pieces.values().find(|p| p.at == crate::script::FOOD).and_then(|p| p.food)
}

/// Hearts, gold hearts and drumsticks to match health, absorption and food,
/// or the numbers' words, and their shake.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    me: Res<Me>,
    settings: Res<Settings>,
    info: Res<WorldInfo>,
    time: Res<Time>,
    icons: Option<Res<Icons>>,
    mut groups: Query<(&VitalGroup, &mut Node), (Without<VitalIcon>, Without<GoldRow>, Without<VitalText>)>,
    mut gold: Query<&mut Node, (With<GoldRow>, Without<VitalIcon>, Without<VitalGroup>, Without<VitalText>)>,
    mut images: Query<(&VitalIcon, &mut ImageNode, &mut Node), (Without<VitalGroup>, Without<GoldRow>, Without<VitalText>)>,
    mut texts: Query<(&VitalText, &mut Text, &mut Node), (Without<VitalGroup>, Without<GoldRow>, Without<VitalIcon>)>,
) {
    let Some(icons) = icons else { return };
    let survival = settings.survival && info.in_world && !me.no_hotbar();
    let style = settings.vitals.as_str();
    let food = food_of(&me).filter(|_| survival);
    let on = |right: bool, style_wanted: &str| survival && !info.hides(if right { "hunger" } else { "health" }) && style == style_wanted && (!right || food.is_some());
    for (g, mut n) in &mut groups {
        n.display = if on(g.0, "icons") { Display::Flex } else { Display::None };
    }
    let absorb = me.absorb.max(0.0);
    for mut n in &mut gold {
        n.display = if absorb > 0.0 { Display::Flex } else { Display::None };
    }
    let t = time.elapsed_secs_f64();
    // a hurt flashes the hearts for a moment
    let flash = if settings.reduce_flashing { 0.0 } else { (me.hurt < 0.4) as i32 as f32 * 0.5 };
    let hearts = fills(me.health);
    let golds = fills(absorb);
    let (food_points, saturation) = food.unwrap_or((0.0, 0.0));
    let drums = fills(food_points);
    let rings = ringed(food_points, saturation);
    let shake_hearts = shaking(me.health, &settings);
    let shake_food = shaking(food_points, &settings);
    for (v, mut img, mut node) in &mut images {
        let (icon, still) = match v.0 {
            Row::Hearts => (Icon::Heart(hearts[v.1]), !shake_hearts),
            Row::Gold => (Icon::Gold(if golds[v.1] == Fill::Empty { Fill::Half } else { golds[v.1] }), !shake_hearts),
            Row::Food => (Icon::Drum(drums[v.1], v.1 < rings), !shake_food),
        };
        if let Some(h) = icons.0.get(&icon) {
            if img.image != *h {
                img.image = h.clone();
            }
        }
        if v.0 == Row::Gold {
            node.display = if golds[v.1] == Fill::Empty { Display::None } else { Display::Flex };
        }
        img.color = if v.0 == Row::Hearts && flash > 0.0 { Color::WHITE.mix(&Color::srgb(1.0, 0.6, 0.6), 1.0 - flash) } else { Color::WHITE };
        let dy = if still { 0.0 } else { shake(t, v.1) };
        if node.top != px(dy) {
            node.top = px(dy);
        }
    }
    for (v, mut text, mut node) in &mut texts {
        node.display = if on(v.0, "numbers") { Display::Flex } else { Display::None };
        let line = if v.0 {
            let (f, s) = food.unwrap_or((0.0, 0.0));
            if s > 0.0 {
                format!("Food {}/20  Saturation {}", f.ceil() as i32, s.ceil() as i32)
            } else {
                format!("Food {}/20", f.ceil() as i32)
            }
        } else if absorb > 0.0 {
            format!("Health {}/{}  +{}", me.health.max(0.0).ceil() as i32, MAX_HEALTH as i32, absorb.ceil() as i32)
        } else {
            format!("Health {}/{}", me.health.max(0.0).ceil() as i32, MAX_HEALTH as i32)
        };
        if text.0 != line {
            text.0 = line;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_points_make_an_icon() {
        use Fill::*;
        assert_eq!(fills(20.0), [Full; 10]);
        assert_eq!(fills(0.0), [Empty; 10]);
        let f = fills(7.0);
        assert_eq!(&f[..5], &[Full, Full, Full, Half, Empty][..], "7 points: three and a half");
        // a sliver still shows
        assert_eq!(fills(0.4)[0], Half);
        assert_eq!(fills(-3.0), [Empty; 10]);
        assert_eq!(fills(99.0), [Full; 10]);
    }

    #[test]
    fn saturation_rings_only_drumsticks_with_food_in() {
        assert_eq!(ringed(20.0, 5.0), 3, "5 saturation: three drumsticks");
        assert_eq!(ringed(6.0, 20.0), 3, "never more than the food there is");
        assert_eq!(ringed(0.0, 4.0), 0);
        assert_eq!(ringed(20.0, 0.0), 0);
    }

    #[test]
    fn shaking_obeys_the_settings() {
        let mut s = Settings::default();
        assert!(shaking(5.0, &s));
        assert!(!shaking(12.0, &s));
        s.reduce_flashing = true;
        assert!(!shaking(1.0, &s), "reduce flashing keeps them still");
        s.reduce_flashing = false;
        s.vitals_shake = false;
        assert!(!shaking(1.0, &s));
        for i in 0..10 {
            for t in 0..100 {
                assert!(shake(t as f64 / 7.0, i).abs() <= 1.0);
            }
        }
    }

    #[test]
    fn the_styles_go_round() {
        assert_eq!(next_style("icons"), "numbers");
        assert_eq!(next_style("numbers"), "bars");
        assert_eq!(next_style("bars"), "icons");
        assert_eq!(next_style("nonsense"), "numbers");
        assert_eq!(style_name("nonsense"), "Hearts and drumsticks");
    }

    #[test]
    fn every_icon_is_drawn_and_none_are_blank() {
        for icon in all_icons() {
            let img = picture(icon);
            let data = img.data.as_ref().unwrap();
            let solid = data.chunks(4).filter(|p| p[3] > 0).count();
            assert!(solid > 200 && solid < PICTURE * PICTURE, "{icon:?} has {solid} solid pixels");
        }
    }

    #[test]
    fn an_absorbed_hurt_spares_health() {
        let mut me = Me::default();
        me.health = 20.0;
        me.absorbing(4.0, 60.0);
        me.hurt(3.0);
        assert_eq!((me.health, me.absorb), (20.0, 1.0));
        me.hurt(3.0);
        assert_eq!((me.health, me.absorb, me.absorb_left), (18.0, 0.0, 0.0), "what's left of the hurt reaches health");
        // a smaller grant doesn't shrink what's there
        me.absorbing(6.0, 60.0);
        me.absorbing(2.0, 10.0);
        assert_eq!((me.absorb, me.absorb_left), (6.0, 60.0));
        me.absorbing(0.0, 1.0);
        assert_eq!(me.absorb, 0.0);
    }
}
