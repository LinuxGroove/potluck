//! The color picker of the look maker: a popup over the maker's rows with a
//! square for shade, a strip for hue, the color as numbers, the colors
//! picked lately and a palette. A pad moves in the square with the stick or
//! D-pad, turns the hue with LB and RB, A uses it, X takes a color from
//! another row (the eyedrop) and B cancels; the mouse clicks and drags; a
//! keyboard can type the hex.

use bevy::asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;

use super::*;
use crate::skins::{hsv_to_rgb, rgb_to_hsv, Made, FIELDS};

/// Colors kept as the ones picked lately.
pub const RECENT: usize = 6;
/// The square's picture is this many pixels across.
const SQUARE: u32 = 64;
/// How far a press of an arrow moves in the square, and of a bumper the hue.
const SHADE_STEP: f64 = 0.04;
const HUE_STEP: f64 = 10.0;

#[derive(Component)]
pub struct PickerRoot;
#[derive(Component)]
pub struct PickSquare;
#[derive(Component)]
pub struct PickStrip;
/// A color to pick with a click: the palette's.
#[derive(Component)]
pub struct PickSwatch([u8; 3]);
/// One of the recent colors, by place.
#[derive(Component)]
pub struct PickRecent(usize);

/// What the popup is made of, kept to change it as the color does.
pub struct Parts {
    root: Entity,
    square_image: Handle<Image>,
    cursor: Entity,
    mark: Entity,
    preview: Entity,
    hex: Entity,
    numbers: [Entity; 3],
    recent: [Entity; RECENT],
    title: Entity,
    prompts: Entity,
    hue: f64,
}

/// The palette's colors: sixteen hues, then darker ones and grays.
pub fn palette() -> Vec<[u8; 3]> {
    let mut v: Vec<[u8; 3]> = (0..16).map(|i| hsv_to_rgb(i as f64 * 22.5, 0.8, 0.9)).collect();
    v.extend((0..8).map(|i| hsv_to_rgb(i as f64 * 45.0, 0.85, 0.5)));
    v.extend((0..8).map(|i| {
        let g = (255.0 * (1.0 - i as f64 / 7.0)) as u8;
        [g, g, g]
    }));
    v
}

/// The colors other rows of the maker are on (what the eyedrop takes from).
fn others(made: &Made, row: usize) -> Vec<[u8; 3]> {
    (0..FIELDS.len())
        .filter(|&n| n != row && Made::choices(n) > FIELDS[n].options.len())
        .map(|n| made.colour(n).map(|v| (v * 255.0).round() as u8))
        .collect()
}

/// Makes the picked color the row's, exactly.
fn take(focus: &mut Focus, rgb: [u8; 3]) {
    if focus.picking.is_some() {
        focus.pick = rgb_to_hsv(rgb.map(|b| b as f32 / 255.0));
        focus.pick_set(rgb);
        focus.fields.remove("pick_hex");
    }
}

/// Keys, pad and mouse in the popup. Runs after the menu's input, which
/// leaves the keys alone while the picker is open.
#[allow(clippy::too_many_arguments)]
pub fn input(
    c: Res<Controls>,
    mut focus: ResMut<Focus>,
    mut acts: ResMut<Acts>,
    settings: Res<Settings>,
    mut heard: ResMut<crate::sound::Heard>,
    square: Query<(&Interaction, &RelativeCursorPosition), With<PickSquare>>,
    strip: Query<(&Interaction, &RelativeCursorPosition), With<PickStrip>>,
    swatches: Query<(&Interaction, &PickSwatch), Changed<Interaction>>,
    recent: Query<(&Interaction, &PickRecent), Changed<Interaction>>,
    mut eye: Local<usize>,
) {
    let Some(row) = focus.picking else { return };
    if focus.screen != Screen::Maker || focus.keyboard.is_some() {
        return;
    }
    let [mut h, mut s, mut v] = focus.pick;
    let mut changed = false;
    // the stick or arrows move in the square, the bumpers turn the hue
    let (dx, dy) = (c.right as i32 - c.left as i32, c.down as i32 - c.up as i32);
    if dx != 0 || dy != 0 {
        s = (s + dx as f64 * SHADE_STEP).clamp(0.0, 1.0);
        v = (v - dy as f64 * SHADE_STEP).clamp(0.0, 1.0);
        changed = true;
    }
    let turn = c.page + c.wheel;
    if turn != 0 {
        h = (h + turn as f64 * HUE_STEP).rem_euclid(360.0);
        changed = true;
    }
    // the mouse on the square and the strip
    for (i, rel) in &square {
        if *i == Interaction::Pressed {
            if let Some(p) = rel.normalized {
                s = (p.x as f64 + 0.5).clamp(0.0, 1.0);
                v = (0.5 - p.y as f64).clamp(0.0, 1.0);
                changed = true;
            }
        }
    }
    for (i, rel) in &strip {
        if *i == Interaction::Pressed {
            if let Some(p) = rel.normalized {
                h = ((p.y as f64 + 0.5).clamp(0.0, 1.0) * 359.0).round();
                changed = true;
            }
        }
    }
    if changed {
        // a color that has no saturation or brightness keeps its hue
        focus.pick = [h, s, v];
        focus.fields.remove("pick_hex");
        crate::game::picked(&mut focus);
    }
    // a click on a swatch
    let mut chosen = swatches.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, s)| s.0);
    if chosen.is_none() {
        chosen = recent.iter().find(|(i, _)| **i == Interaction::Pressed).and_then(|(_, r)| settings.recent_colours.get(r.0)).and_then(|h| parse_hex(h));
    }
    // the eyedrop: the color another row is on, one after another
    if c.interact && chosen.is_none() {
        let list = others(&focus.maker, row as usize);
        if !list.is_empty() {
            *eye = (*eye + 1) % list.len();
            chosen = Some(list[*eye]);
        }
    }
    if let Some(rgb) = chosen {
        heard.click();
        take(&mut focus, rgb);
    }
    // hex typed on a keyboard
    let mut typed = focus.fields.get("pick_hex").cloned().unwrap_or_default();
    let before = typed.clone();
    for ch in c.typed.chars().filter(|ch| ch.is_ascii_hexdigit()) {
        if typed.len() < 6 {
            typed.push(ch.to_ascii_lowercase());
        }
    }
    if c.backspace {
        typed.pop();
    }
    if typed != before {
        focus.fields.insert("pick_hex".into(), typed.clone());
        if typed.len() == 6 {
            if let Some(rgb) = parse_hex(&typed) {
                focus.pick = rgb_to_hsv(rgb.map(|b| b as f32 / 255.0));
                focus.pick_set(rgb);
            }
        }
    }
    if c.accept {
        heard.click();
        acts.0.push(Act::PickDone);
    } else if c.back {
        acts.0.push(Act::PickCancel);
    }
}

/// `rrggbb`, with or without a `#`.
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn hex(rgb: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn square_data(hue: f64) -> Vec<u8> {
    let mut data = Vec::with_capacity((SQUARE * SQUARE * 4) as usize);
    for y in 0..SQUARE {
        for x in 0..SQUARE {
            let [r, g, b] = hsv_to_rgb(hue, x as f64 / (SQUARE - 1) as f64, 1.0 - y as f64 / (SQUARE - 1) as f64);
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }
    data
}

fn image(w: u32, h: u32, data: Vec<u8>) -> Image {
    let mut img = Image::new(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    img.sampler = bevy::image::ImageSampler::linear();
    img
}

fn colour(rgb: [u8; 3]) -> Color {
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
}

/// Draws the popup while a color is being picked and keeps it up to date.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    focus: Res<Focus>,
    settings: Res<Settings>,
    fonts: Res<Fonts>,
    controls: Res<Controls>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut parts: Local<Option<Parts>>,
    mut texts: Query<&mut Text>,
    mut backs: Query<&mut BackgroundColor>,
    mut nodes: Query<&mut Node>,
) {
    let open = focus.picking.is_some() && focus.screen == Screen::Maker;
    if !open {
        if let Some(p) = parts.take() {
            commands.entity(p.root).despawn();
        }
        return;
    }
    let row = focus.picking.unwrap_or(0) as usize;
    let [h, sa, va] = focus.pick;
    let rgb = hsv_to_rgb(h, sa, va);
    let rgb = if focus.picking == Some(crate::ui::BRUSH_ROW) || focus.maker.is_custom(row) { focus.pick_rgb() } else { rgb };
    let win_h = windows.single().map(|w| w.height()).unwrap_or(720.0);
    let s = (win_h / 720.0).clamp(0.75, 2.5);
    if parts.is_none() {
        let ctx = Ctx { s, fonts: fonts.clone(), qr: None, pad: controls.pad, logo_aspect: 4.0, touch: false, wide: 0.0 };
        let sq_image = images.add(image(SQUARE, SQUARE, square_data(h)));
        let mut strip = vec![];
        for y in 0..180u32 {
            let [r, g, b] = hsv_to_rgb(y as f64 / 180.0 * 359.0, 1.0, 1.0);
            strip.extend_from_slice(&[r, g, b, 255]);
        }
        let strip_image = images.add(image(1, 180, strip));
        let (mut cursor, mut mark, mut preview, mut hex_text, mut title, mut prompts) = (Entity::PLACEHOLDER, Entity::PLACEHOLDER, Entity::PLACEHOLDER, Entity::PLACEHOLDER, Entity::PLACEHOLDER, Entity::PLACEHOLDER);
        let mut numbers = [Entity::PLACEHOLDER; 3];
        let mut recent = [Entity::PLACEHOLDER; RECENT];
        let root = commands
            .spawn((
                PickerRoot,
                GlobalZIndex(40),
                Node {
                    position_type: PositionType::Absolute,
                    left: ctx.u(350.0),
                    top: ctx.u(120.0),
                    width: ctx.u(390.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: ctx.u(8.0),
                    padding: UiRect::all(ctx.u(14.0)),
                    border: UiRect::all(ctx.u(1.0)),
                    border_radius: BorderRadius::all(ctx.u(12.0)),
                    ..default()
                },
                BackgroundColor(slate(1.0)),
                BorderColor::all(white(0.16)),
            ))
            .with_children(|p| {
                title = p.spawn((Text::new(""), ctx.round(16.0, 700), TextColor(WHITE))).id();
                p.spawn(Node { column_gap: ctx.u(10.0), ..default() }).with_children(|r| {
                    // the square, with a ring where the color is
                    r.spawn((
                        PickSquare,
                        Interaction::default(),
                        RelativeCursorPosition::default(),
                        ImageNode::new(sq_image.clone()),
                        Node { width: ctx.u(150.0), height: ctx.u(150.0), flex_shrink: 0.0, border_radius: BorderRadius::all(ctx.u(4.0)), ..default() },
                    ))
                    .with_children(|q| {
                        cursor = q
                            .spawn((
                                Node { position_type: PositionType::Absolute, width: ctx.u(12.0), height: ctx.u(12.0), margin: UiRect::all(ctx.u(-6.0)), border: UiRect::all(ctx.u(2.0)), border_radius: BorderRadius::MAX, ..default() },
                                BorderColor::all(WHITE),
                                BackgroundColor(Color::NONE),
                            ))
                            .id();
                    });
                    // the hue strip, with a mark at the hue
                    r.spawn((
                        PickStrip,
                        Interaction::default(),
                        RelativeCursorPosition::default(),
                        ImageNode::new(strip_image),
                        Node { width: ctx.u(16.0), height: ctx.u(150.0), flex_shrink: 0.0, border_radius: BorderRadius::all(ctx.u(4.0)), ..default() },
                    ))
                    .with_children(|q| {
                        mark = q
                            .spawn((
                                Node { position_type: PositionType::Absolute, left: ctx.u(-3.0), width: ctx.u(22.0), height: ctx.u(5.0), margin: UiRect::top(ctx.u(-2.5)), border: UiRect::all(ctx.u(1.0)), border_radius: BorderRadius::all(ctx.u(2.0)), ..default() },
                                BorderColor::all(WHITE),
                                BackgroundColor(white(0.15)),
                            ))
                            .id();
                    });
                    // the color as numbers, and the ones picked lately
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(4.0), ..default() }).with_children(|c| {
                        c.spawn(Node { column_gap: ctx.u(8.0), align_items: AlignItems::Center, ..default() }).with_children(|l| {
                            preview = l.spawn((Node { width: ctx.u(36.0), height: ctx.u(24.0), border_radius: BorderRadius::all(ctx.u(4.0)), ..default() }, BackgroundColor(Color::NONE))).id();
                            hex_text = l.spawn((Text::new(""), ctx.round(15.0, 700), TextColor(WHITE))).id();
                        });
                        for (n, name) in ["Red", "Green", "Blue"].into_iter().enumerate() {
                            let _ = name;
                            numbers[n] = c.spawn((Text::new(""), ctx.plain(13.0), TextColor(INK))).id();
                        }
                        c.spawn((Text::new("Recent"), ctx.plain(12.0), TextColor(FAINT), Node { margin: UiRect::top(ctx.u(4.0)), ..default() }));
                        c.spawn(Node { column_gap: ctx.u(4.0), flex_wrap: FlexWrap::Wrap, row_gap: ctx.u(4.0), ..default() }).with_children(|l| {
                            for (n, slot) in recent.iter_mut().enumerate() {
                                *slot = l
                                    .spawn((
                                        PickRecent(n),
                                        Interaction::default(),
                                        Node { width: ctx.u(18.0), height: ctx.u(18.0), border_radius: BorderRadius::all(ctx.u(3.0)), ..default() },
                                        BackgroundColor(Color::NONE),
                                    ))
                                    .id();
                            }
                        });
                    });
                });
                p.spawn((Text::new("Palette"), ctx.plain(12.0), TextColor(FAINT)));
                p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(4.0), row_gap: ctx.u(4.0), ..default() }).with_children(|l| {
                    for rgb in palette() {
                        l.spawn((PickSwatch(rgb), Interaction::default(), Node { width: ctx.u(17.0), height: ctx.u(17.0), border_radius: BorderRadius::all(ctx.u(3.0)), ..default() }, BackgroundColor(colour(rgb))));
                    }
                });
                prompts = p.spawn((Text::new(""), ctx.plain(13.0), TextColor(SOFT), Node { margin: UiRect::top(ctx.u(4.0)), ..default() })).id();
            })
            .id();
        *parts = Some(Parts { root, square_image: sq_image, cursor, mark, preview, hex: hex_text, numbers, recent, title, prompts, hue: h });
        return;
    }
    let Some(p) = parts.as_mut() else { return };
    // the square's picture follows the hue
    if (p.hue - h).abs() > 1e-6 {
        p.hue = h;
        if let Some(mut img) = images.get_mut(&p.square_image) {
            img.data = Some(square_data(h));
        }
    }
    let set = |texts: &mut Query<&mut Text>, e: Entity, s: String| {
        if let Ok(mut t) = texts.get_mut(e) {
            if t.0 != s {
                t.0 = s;
            }
        }
    };
    set(&mut texts, p.title, if focus.picking == Some(crate::ui::BRUSH_ROW) { "Brush color".to_string() } else { focus.maker.label(row).to_string() });
    let typing = focus.fields.get("pick_hex").filter(|t| !t.is_empty());
    set(&mut texts, p.hex, match typing {
        Some(t) => format!("#{t}_"),
        None => format!("#{}", hex(rgb).to_uppercase()),
    });
    for (n, name) in ["Red", "Green", "Blue"].into_iter().enumerate() {
        set(&mut texts, p.numbers[n], format!("{name} {}", rgb[n]));
    }
    set(
        &mut texts,
        p.prompts,
        if controls.pad {
            "A Use this    X Eyedrop    LB RB Hue    B Cancel".into()
        } else {
            "Enter Use this    X Eyedrop    Tab Hue    Esc Cancel    or type a hex".into()
        },
    );
    if let Ok(mut b) = backs.get_mut(p.preview) {
        b.0 = colour(rgb);
    }
    for (n, e) in p.recent.iter().enumerate() {
        if let Ok(mut b) = backs.get_mut(*e) {
            b.0 = settings.recent_colours.get(n).and_then(|h| parse_hex(h)).map(colour).unwrap_or(white(0.06));
        }
    }
    if let Ok(mut n) = nodes.get_mut(p.cursor) {
        n.left = Val::Percent(sa as f32 * 100.0);
        n.top = Val::Percent((1.0 - va as f32) * 100.0);
    }
    if let Ok(mut n) = nodes.get_mut(p.mark) {
        n.top = Val::Percent((h / 359.0).clamp(0.0, 1.0) as f32 * 100.0);
    }
}
