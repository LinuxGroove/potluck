//! Draws creations' HUDs and screens: each piece as nodes, made again only
//! when the piece itself changes, and kept current through `Live` as the
//! values they're tied to do.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::TAU;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;
use potluck_hud::{Kind, Piece, Place, Shown, MARGIN, SLOT};

use super::{Now, Screens};
use crate::creations::Library;
use crate::player::Me;
use crate::settings::Settings;
use crate::textures::BlockAtlas;
use crate::ui::{Focus, Fonts, Hud, MenuButton, Screen, WorldInfo};

/// A piece standing on its own, and whose it is.
#[derive(Component)]
pub struct Root;
/// The creation's screen that's open.
#[derive(Component)]
pub struct OwnRoot;

/// What a node shows of a value.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    /// There only while `show` says.
    Show,
    Words,
    Timer,
    /// A bar's fill, along or up.
    Along,
    Up,
    Ring,
    Orb,
    /// A tick, this many of so many.
    Tick(u16, u16),
    /// A hotbar slot: its box, picture and count (`Held` is whichever is chosen).
    Slot(u8),
    SlotIcon(u8),
    SlotCount(u8),
    HeldIcon,
    HeldCount,
    Icon,
    Creature,
    Map,
}

/// A node tied to values: made again only when what it shows changes.
#[derive(Component)]
pub struct Live {
    creation: String,
    piece: Arc<Piece>,
    role: Role,
    last: String,
}

/// Pictures creations drew in letters, made once each.
#[derive(Resource, Default)]
pub struct Pictures(HashMap<(String, String), (u64, Handle<Image>)>);

fn shade(c: [u8; 4]) -> Color {
    Color::srgba_u8(c[0], c[1], c[2], c[3])
}

const INK: [u8; 4] = [245, 247, 250, 255];
const TRACK: [u8; 4] = [0, 0, 0, 90];

struct Ctx<'a> {
    s: f32,
    fonts: &'a Fonts,
    creation: &'a str,
    /// The creation's font and color, where a piece says none.
    font: Option<&'a String>,
    accent: Option<[u8; 4]>,
    /// The next button's number in the screen, and the one chosen.
    button: usize,
    chosen: Option<usize>,
}

impl Ctx<'_> {
    fn face(&self, p: &Piece) -> Handle<Font> {
        match p.font.as_ref().or(self.font).map(String::as_str) {
            Some("Bold") => self.fonts.lines.clone(),
            Some("Block") => self.fonts.heading.clone(),
            Some(f) => self.fonts.moods.get(f).unwrap_or(&self.fonts.ui).clone(),
            None => self.fonts.ui.clone(),
        }
    }

    fn live(&self, p: &Piece, role: Role) -> Live {
        // what's inside it isn't this node's to know
        let mut own = p.clone();
        own.children.clear();
        Live { creation: self.creation.to_string(), piece: Arc::new(own), role, last: "\u{0}".into() }
    }
}

/// Where a piece hangs, as a node filling the screen around it.
fn hang(at: Place, offset: [f32; 2], s: f32) -> Node {
    let (x, y) = at.sides();
    let edge = |side: i32, off: f32| if side == 0 { 0.0 } else { (MARGIN + off) * s };
    let mut pad = UiRect::all(px(0));
    match x {
        -1 => pad.left = px(edge(x, offset[0])),
        1 => pad.right = px(edge(x, offset[0])),
        // off the middle: room on one side moves it by half
        _ if offset[0] >= 0.0 => pad.left = px(offset[0] * 2.0 * s),
        _ => pad.right = px(-offset[0] * 2.0 * s),
    }
    match y {
        -1 => pad.top = px(edge(y, offset[1])),
        1 => pad.bottom = px(edge(y, offset[1])),
        _ if offset[1] >= 0.0 => pad.top = px(offset[1] * 2.0 * s),
        _ => pad.bottom = px(-offset[1] * 2.0 * s),
    }
    Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        padding: pad,
        justify_content: [JustifyContent::FlexStart, JustifyContent::Center, JustifyContent::FlexEnd][(x + 1) as usize],
        align_items: [AlignItems::FlexStart, AlignItems::Center, AlignItems::FlexEnd][(y + 1) as usize],
        ..default()
    }
}

/// One piece and what's in it.
fn build(p: &mut ChildSpawnerCommands, ctx: &mut Ctx, w: &Piece) {
    let s = ctx.s;
    let across = [AlignItems::FlexStart, AlignItems::Center, AlignItems::FlexEnd][(w.align + 1) as usize];
    let mut node = Node {
        width: w.size[0].map_or(auto(), |v| px(v * s)),
        height: w.size[1].map_or(auto(), |v| px(v * s)),
        flex_shrink: 0.0,
        padding: UiRect::all(px(w.pad * s)),
        border: UiRect::all(px(w.border * s)),
        border_radius: BorderRadius::all(px(w.round * s)),
        ..default()
    };
    let color = w.color.or(ctx.accent).unwrap_or(INK);
    let round = |node: &mut Node, d: f32| {
        node.width = px(w.size[0].unwrap_or(d) * s);
        node.height = px(w.size[1].unwrap_or(d) * s);
        node.border_radius = BorderRadius::MAX;
        node.justify_content = JustifyContent::Center;
        node.align_items = AlignItems::Center;
    };
    match w.kind {
        Kind::Row => (node.column_gap, node.align_items) = (px(w.gap * s), AlignItems::Center),
        Kind::Column => (node.flex_direction, node.row_gap, node.align_items) = (FlexDirection::Column, px(w.gap * s), across),
        Kind::Grid => {
            node.display = Display::Grid;
            node.grid_template_columns = RepeatedGridTrack::auto(w.columns as u16);
            (node.column_gap, node.row_gap) = (px(w.gap * s), px(w.gap * s));
        }
        Kind::Box => {
            // each thing in the same cell, so they sit on top of each other
            node.display = Display::Grid;
            node.justify_items = JustifyItems::Center;
            node.align_items = AlignItems::Center;
        }
        Kind::Button => {
            (node.column_gap, node.align_items, node.justify_content) = (px(w.gap * s), AlignItems::Center, JustifyContent::Center);
            if w.pad == 0.0 {
                node.padding = UiRect::axes(px(16.0 * s), px(8.0 * s));
            }
            // room for the mark round the chosen one, so nothing moves
            node.border = UiRect::all(px(w.border.max(3.0) * s));
            if w.round == 0.0 {
                node.border_radius = BorderRadius::all(px(10.0 * s));
            }
        }
        Kind::Bar => {
            node.width = px(w.size[0].unwrap_or(220.0) * s);
            node.height = px(w.size[1].unwrap_or(14.0) * s);
            node.flex_direction = FlexDirection::ColumnReverse;
            node.overflow = Overflow::clip();
        }
        Kind::Segments => {
            node.width = px(w.size[0].unwrap_or(220.0) * s);
            node.height = px(w.size[1].unwrap_or(14.0) * s);
            node.column_gap = px(w.gap.min(4.0) * s);
        }
        Kind::Ring => {
            round(&mut node, 96.0);
            node.border = UiRect::all(px(if w.border > 0.0 { w.border } else { w.size[0].unwrap_or(96.0) * 0.12 } * s));
        }
        Kind::Orb => round(&mut node, 96.0),
        Kind::Picture | Kind::Item | Kind::Creature => {
            node.width = px(w.size[0].unwrap_or(48.0) * s);
            node.height = px(w.size[1].unwrap_or(48.0) * s);
        }
        Kind::Map => {
            node.width = px(w.size[0].unwrap_or(168.0) * s);
            node.height = px(w.size[1].unwrap_or(168.0) * s);
        }
        Kind::Slots => node.column_gap = px(w.gap * s),
        Kind::Space => node.flex_grow = 1.0,
        Kind::Text | Kind::Timer => {}
    }
    let mut e = p.spawn(node);
    if let Some(b) = w.back {
        e.insert(BackgroundColor(shade(b)));
    }
    if w.border > 0.0 && w.kind != Kind::Ring {
        e.insert(BorderColor::all(shade(w.border_color.unwrap_or(color))));
    }
    if w.show.is_some() {
        e.insert(ctx.live(w, Role::Show));
    }
    let words = |ctx: &Ctx, role: Role| {
        (
            Text::new(""),
            TextFont { font: ctx.face(w).into(), font_size: FontSize::Px((w.text_size * s).round()), ..default() },
            TextColor(shade(if matches!(w.kind, Kind::Text | Kind::Timer | Kind::Button) { color } else { INK })),
            TextLayout::justify([Justify::Left, Justify::Center, Justify::Right][(w.align + 1) as usize]),
            TextShadow { offset: Vec2::splat(1.5 * s), color: Color::srgba(0.0, 0.0, 0.0, 0.7) },
            ctx.live(w, role),
        )
    };
    match w.kind {
        Kind::Text => {
            e.with_child(words(ctx, Role::Words));
        }
        Kind::Timer => {
            e.with_child(words(ctx, Role::Timer));
        }
        Kind::Button => {
            let n = ctx.button;
            ctx.button += 1;
            let chosen = ctx.chosen == Some(n);
            if w.back.is_none() {
                e.insert(BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.7)));
            }
            // the chosen one always has Potluck's own mark, so it's never lost
            e.insert((Interaction::default(), MenuButton(n), BorderColor::all(if chosen { Color::srgb(0.55, 0.95, 0.78) } else { w.border_color.filter(|_| w.border > 0.0).map_or(Color::NONE, shade) })));
            e.with_children(|c| {
                for k in &w.children {
                    build(c, ctx, k);
                }
                if w.text.is_some() {
                    c.spawn(words(ctx, Role::Words));
                }
            });
        }
        Kind::Bar => {
            if w.back.is_none() {
                e.insert(BackgroundColor(shade(TRACK)));
            }
            let up = w.size[1].unwrap_or(14.0) > w.size[0].unwrap_or(220.0);
            let fill = Node { width: percent(if up { 100 } else { 0 }), height: percent(if up { 0 } else { 100 }), border_radius: BorderRadius::all(px(w.round * s)), ..default() };
            e.with_child((fill, BackgroundColor(shade(color)), ctx.live(w, if up { Role::Up } else { Role::Along })));
        }
        Kind::Segments => {
            let n = match (&w.max, &w.value) {
                (Some(Shown::Number(n)), _) if *n >= 1.0 => (*n as u16).min(40),
                _ => 10,
            };
            // twenty points of health are ten ticks, as they're ten hearts
            let n = if n == 20 { 10 } else { n };
            e.with_children(|c| {
                for i in 0..n {
                    c.spawn((Node { flex_grow: 1.0, flex_basis: px(0), height: percent(100), border_radius: BorderRadius::all(px(w.round.max(2.0) * s)), ..default() }, BackgroundColor(shade(TRACK)), ctx.live(w, Role::Tick(i, n))));
                }
            });
        }
        Kind::Ring | Kind::Orb => {
            let (role, back) = if w.kind == Kind::Ring { (Role::Ring, [0, 0, 0, 110]) } else { (Role::Orb, [0, 0, 0, 0]) };
            if w.back.is_none() && w.kind == Kind::Ring {
                e.insert(BackgroundColor(shade(back)));
            }
            if w.show.is_none() {
                e.insert(ctx.live(w, role));
                e.insert(if role == Role::Ring { (BorderGradient(vec![]), BackgroundGradient(vec![])) } else { (BorderGradient(vec![]), BackgroundGradient(vec![])) });
                if w.text.is_some() {
                    e.with_child(words(ctx, Role::Words));
                }
            } else {
                // `show` has the node's own `Live`, so the circle is one inside it
                let mut plain = w.clone();
                plain.show = None;
                plain.back = plain.back.or(Some(back));
                e.insert((Node { flex_shrink: 0.0, ..default() }, BackgroundColor(Color::NONE)));
                e.with_children(|c| build(c, ctx, &plain));
            }
        }
        Kind::Picture | Kind::Item | Kind::Creature => {
            let role = if w.kind == Kind::Creature { Role::Creature } else { Role::Icon };
            e.with_child((ImageNode::default(), Node { width: percent(100), height: percent(100), ..default() }, ctx.live(w, role)));
        }
        Kind::Map => {
            e.with_child((ImageNode::default(), Node { width: percent(100), height: percent(100), ..default() }, ctx.live(w, Role::Map)));
        }
        Kind::Slots => {
            let one = w.style == "held";
            e.with_children(|c| {
                for i in 0..if one { 1 } else { 9u8 } {
                    let mut slot = c.spawn((
                        Node { width: px(SLOT * s), height: px(SLOT * s), border: UiRect::all(px(3.0 * s)), border_radius: BorderRadius::all(px(if w.round > 0.0 { w.round } else { 10.0 } * s)), padding: UiRect::all(px(6.0 * s)), justify_content: JustifyContent::FlexEnd, align_items: AlignItems::FlexEnd, ..default() },
                        BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                        BackgroundColor(w.back.map_or(Color::srgba(0.0, 0.0, 0.0, 0.35), shade)),
                    ));
                    if !one {
                        slot.insert(ctx.live(w, Role::Slot(i)));
                    }
                    slot.with_children(|b| {
                        b.spawn((ImageNode::default(), Node { position_type: PositionType::Absolute, left: px(3.0 * s), top: px(3.0 * s), width: px(44.0 * s), height: px(44.0 * s), ..default() }, ctx.live(w, if one { Role::HeldIcon } else { Role::SlotIcon(i) })));
                        b.spawn((Text::new(""), TextFont { font: ctx.fonts.ui.clone().into(), font_size: FontSize::Px(14.0 * s), ..default() }, TextColor(shade(INK)), ctx.live(w, if one { Role::HeldCount } else { Role::SlotCount(i) })));
                    });
                }
            });
        }
        Kind::Box => {
            e.with_children(|c| {
                for k in &w.children {
                    c.spawn(Node { grid_row: GridPlacement::start(1), grid_column: GridPlacement::start(1), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }).with_children(|c| build(c, ctx, k));
                }
            });
        }
        Kind::Row | Kind::Column | Kind::Grid => {
            e.with_children(|c| {
                for k in &w.children {
                    build(c, ctx, k);
                }
            });
        }
        Kind::Space => {}
    }
}

type Stood = BTreeMap<(String, String), (Arc<Piece>, Entity)>;

/// Puts up the pieces that stand on the screen while playing, takes down
/// the ones that are gone, and makes the changed ones again.
pub fn standing(mut commands: Commands, screens: Res<Screens>, fonts: Res<Fonts>, windows: Query<&Window, With<PrimaryWindow>>, mut up: Local<(f32, Option<String>, Stood)>) {
    let tall = windows.single().map_or(720.0, |w| w.height());
    let s = crate::ui::draw::scale(tall);
    let look = format!("{:?}{:?}", screens.def.font, screens.def.accent);
    if up.0 != s || up.1.as_ref() != Some(&look) {
        for (_, (_, e)) in std::mem::take(&mut up.2) {
            commands.entity(e).despawn();
        }
        (up.0, up.1) = (s, Some(look));
    }
    let want: BTreeMap<(String, String), Arc<Piece>> = screens.standing().into_iter().map(|(c, n, p)| ((c, n), p)).collect();
    let gone: Vec<_> = up.2.iter().filter(|(k, v)| want.get(*k) != Some(&v.0)).map(|(k, v)| (k.clone(), v.1)).collect();
    for (k, e) in gone {
        commands.entity(e).despawn();
        up.2.remove(&k);
    }
    for (k, p) in want {
        if up.2.contains_key(&k) {
            continue;
        }
        let owned = screens.owner.as_ref() == Some(&k.0);
        let mut ctx = Ctx { s, fonts: &fonts, creation: &k.0, font: screens.def.font.as_ref().filter(|_| owned), accent: screens.def.accent.filter(|_| owned), button: 0, chosen: None };
        let e = commands.spawn((Hud, Root, hang(p.at, p.offset, s), Pickable::IGNORE)).with_children(|c| build(c, &mut ctx, &p)).id();
        up.2.insert(k.clone(), (p, e));
    }
}

/// A creation's pieces put up again on another picture this big (the dev
/// bridge's `hud_preview`), its open screen over them: what to take down.
pub fn put_up(commands: &mut Commands, screens: &Screens, fonts: &Fonts, creation: &str, size: Vec2, camera: Entity) -> Vec<Entity> {
    let s = crate::ui::draw::scale(size.y);
    let owned = screens.owner.as_deref() == Some(creation);
    let mut stands: Vec<(Place, [f32; 2], Arc<Piece>)> = screens.standing().into_iter().filter(|p| p.0 == creation).map(|(_, _, p)| (p.at, p.offset, p)).collect();
    if let Some(o) = screens.open.as_ref().filter(|o| o.creation == creation) {
        stands.push((o.piece.at, o.piece.offset, o.piece.clone()));
    }
    stands
        .into_iter()
        .map(|(at, offset, p)| {
            let mut ctx = Ctx { s, fonts, creation, font: screens.def.font.as_ref().filter(|_| owned), accent: screens.def.accent.filter(|_| owned), button: 0, chosen: None };
            commands.spawn((hang(at, offset, s), UiTargetCamera(camera), Pickable::IGNORE)).with_children(|c| build(c, &mut ctx, &p)).id()
        })
        .collect()
}

/// The creation's screen that's open, with Potluck's strip along the bottom
/// saying whose it is and how to leave.
#[allow(clippy::too_many_arguments)]
pub fn own_screen(
    mut commands: Commands,
    mut focus: ResMut<Focus>,
    screens: Res<Screens>,
    fonts: Res<Fonts>,
    controls: Res<crate::input::Controls>,
    windows: Query<&Window, With<PrimaryWindow>>,
    roots: Query<Entity, With<OwnRoot>>,
    buttons: Query<(&MenuButton, &ComputedNode, &UiGlobalTransform)>,
    mut was: Local<Option<(super::Own, usize, f32, bool)>>,
) {
    let tall = windows.single().map_or(720.0, |w| w.height());
    let s = crate::ui::draw::scale(tall);
    let now = focus.own.clone().filter(|_| focus.screen == Screen::Own).map(|o| (o, focus.sel, s, controls.pad));
    if now.is_some() {
        // where each button is, for going from one to the next with a stick
        let spots: Vec<(usize, Rect)> = buttons.iter().map(|(b, n, t)| (b.0, Rect::from_center_size(t.translation, n.size()))).collect();
        focus.bypass_change_detection().own_spots = spots;
    }
    if *was == now {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    if let Some((own, sel, _, pad)) = &now {
        let owned = screens.owner.as_ref() == Some(&own.creation);
        let mut ctx = Ctx { s, fonts: &fonts, creation: &own.creation, font: screens.def.font.as_ref().filter(|_| owned), accent: screens.def.accent.filter(|_| owned), button: 0, chosen: Some(*sel) };
        commands
            .spawn((OwnRoot, Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, ..default() }, GlobalZIndex(10), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35))))
            .with_children(|r| {
                // the strip's room is never the game's
                let mut node = hang(own.piece.at, own.piece.offset, s);
                node.height = px(tall - STRIP * s);
                r.spawn((node, Pickable::IGNORE)).with_children(|c| build(c, &mut ctx, &own.piece));
                r.spawn((
                    Node { position_type: PositionType::Absolute, left: px(0), bottom: px(0), width: percent(100), height: px(STRIP * s), padding: UiRect::horizontal(px(18.0 * s)), align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, ..default() },
                    BackgroundColor(Color::srgb(0.05, 0.06, 0.08)),
                    GlobalZIndex(11),
                ))
                .with_children(|b| {
                    let small = |f: &Handle<Font>| TextFont { font: f.clone().into(), font_size: FontSize::Px(14.0 * s), ..default() };
                    b.spawn((Text::new(format!("A screen from {}", own.credit)), small(&fonts.ui), TextColor(shade([200, 205, 215, 255]))));
                    b.spawn((Text::new(if *pad { "A  Choose     B  Close     Menu  Potluck's menu" } else { "Enter  Choose     Esc  Close" }), small(&fonts.lines), TextColor(shade(INK))));
                });
            });
    }
    *was = now;
}

/// The strip's height, at 720 lines.
pub const STRIP: f32 = 30.0;

/// The next button from `at` the way pressed, by where they are: the
/// nearest that's further that way, those straight along it first. With
/// none that way it stays put.
pub fn step(spots: &[(usize, Rect)], at: usize, way: IVec2) -> usize {
    let Some(from) = spots.iter().find(|s| s.0 == at).map(|s| s.1.center()) else { return spots.iter().map(|s| s.0).min().unwrap_or(0) };
    let w = way.as_vec2();
    spots
        .iter()
        .filter(|s| s.0 != at)
        .filter_map(|(n, r)| {
            let d = r.center() - from;
            let along = d.dot(w);
            (along > 4.0).then(|| (*n, along + 2.5 * (d - w * along).length()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(at, |b| b.0)
}

fn share(screens: &Screens, l: &Live) -> f32 {
    let Some(v) = &l.piece.value else { return 0.0 };
    let (now, most) = screens.now(&l.creation, v);
    let max = l.piece.max.as_ref().map(|m| screens.now(&l.creation, m).0.number()).or(most).unwrap_or(1.0);
    if max <= 0.0 { 0.0 } else { (now.number() / max).clamp(0.0, 1.0) as f32 }
}

/// A circle's edge filled this far round from the top, the way a clock goes.
fn ring(share: f32, color: Color, rest: Color) -> Gradient {
    let a = share * TAU;
    ConicGradient {
        start: 0.0,
        position: UiPosition::CENTER,
        stops: vec![AngularColorStop::new(color, 0.0), AngularColorStop::new(color, a), AngularColorStop::new(rest, a), AngularColorStop::new(rest, TAU)],
        ..default()
    }
    .into()
}

/// A circle filled this far up.
fn orb(share: f32, color: Color, rest: Color) -> Gradient {
    let up = percent(share * 100.0);
    LinearGradient { angle: 0.0, stops: vec![ColorStop::new(color.darker(0.12), percent(0)), ColorStop::new(color, up), ColorStop::new(rest, up), ColorStop::new(rest, percent(100))], ..default() }.into()
}

/// Keeps every piece saying what its value does, touching a node only when
/// that changed.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    screens: Res<Screens>,
    me: Res<Me>,
    settings: Res<Settings>,
    info: Res<WorldInfo>,
    lib: Res<Library>,
    atlas: Option<Res<BlockAtlas>>,
    photos: Option<Res<crate::photos::Photos>>,
    (map, herd, net): (Option<Res<crate::map::MapImage>>, Res<crate::creatures::Herd>, Res<crate::net::Net>),
    mut images: ResMut<Assets<Image>>,
    mut pictures: ResMut<Pictures>,
    mut q: Query<(&mut Live, &mut Node, Option<&mut Text>, Option<&mut ImageNode>, Option<&mut BackgroundColor>, Option<&mut BorderColor>, Option<&mut BorderGradient>, Option<&mut BackgroundGradient>)>,
    time: Res<Time>,
    mut maps: Local<f32>,
) {
    *maps += time.delta_secs();
    let redraw = *maps > 1.0 / 15.0;
    if redraw {
        *maps = 0.0;
    }
    for (mut l, mut node, text, image, back, border, ring_of, fill_of) in &mut q {
        let l = &mut *l;
        let slot = |i: usize| me.pockets.0.get(i).copied().filter(|p| p.thing != 0 && !(settings.survival && p.empty()));
        let count = |i: usize| slot(i).filter(|p| settings.survival && p.count > 0 && !(p.count == 1 && crate::items::stack(p.thing) == 1)).map(|p| p.count.to_string()).unwrap_or_default();
        let thing = |i: usize| slot(i).map(|p| p.thing.to_string()).unwrap_or_default();
        let on = |s: &Option<Shown>| s.as_ref().is_none_or(|s| screens.now(&l.creation, s).0.yes());
        let said = match l.role {
            Role::Show => (on(&l.piece.show) as u8).to_string(),
            Role::Words => l.piece.text.as_ref().map(|t| screens.now(&l.creation, t).0.words()).unwrap_or_default(),
            Role::Timer => {
                let t = l.piece.value.as_ref().map_or(0.0, |v| screens.now(&l.creation, v).0.number()).max(0.0).ceil() as i64;
                format!("{}:{:02}", t / 60, t % 60)
            }
            Role::Along | Role::Up | Role::Ring | Role::Orb => format!("{:.3}", share(&screens, l)),
            Role::Tick(i, n) => ((share(&screens, l) * n as f32 - i as f32).clamp(0.0, 1.0) * 4.0).ceil().to_string(),
            Role::Slot(i) => (i as usize == me.slot).to_string(),
            Role::SlotIcon(i) => thing(i as usize),
            Role::HeldIcon => thing(me.slot),
            Role::SlotCount(i) => count(i as usize),
            Role::HeldCount => count(me.slot),
            Role::Icon | Role::Creature => l.piece.name.as_ref().map(|t| screens.now(&l.creation, t).0.words()).unwrap_or_default(),
            Role::Map => String::new(),
        };
        if l.role == Role::Map {
            if let (true, Some(map), Some(mut img)) = (redraw && info.in_world, &map, image) {
                draw_map(&screens, l, map, &me, &herd, &net, &mut img, &mut images);
            }
            continue;
        }
        if said == l.last {
            continue;
        }
        let color = shade(l.piece.color.or(screens.def.accent).unwrap_or(INK));
        match l.role {
            Role::Show => node.display = if said == "1" { shown_as(l.piece.kind) } else { Display::None },
            Role::Words | Role::Timer | Role::SlotCount(_) | Role::HeldCount => {
                if let Some(mut t) = text {
                    t.0 = said.clone();
                }
            }
            Role::Along => node.width = percent(share(&screens, l) * 100.0),
            Role::Up => node.height = percent(share(&screens, l) * 100.0),
            Role::Ring => {
                if let Some(mut g) = ring_of {
                    g.0 = vec![ring(share(&screens, l), color, l.piece.border_color.map_or(Color::srgba(0.0, 0.0, 0.0, 0.45), shade))];
                }
            }
            Role::Orb => {
                if let Some(mut g) = fill_of {
                    g.0 = vec![orb(share(&screens, l), color, l.piece.back.filter(|b| b[3] > 0).map_or(Color::srgba(0.0, 0.0, 0.0, 0.55), shade))];
                }
            }
            Role::Tick(..) => {
                if let Some(mut b) = back {
                    let a: f32 = said.parse().unwrap_or(0.0);
                    b.0 = if a <= 0.0 { shade(TRACK) } else { color.with_alpha(0.25 + 0.75 * a / 4.0) };
                }
            }
            Role::Slot(_) => {
                if let Some(mut b) = border {
                    *b = BorderColor::all(if said == "true" { color } else { Color::srgba(0.0, 0.0, 0.0, 0.5) });
                }
            }
            Role::SlotIcon(_) | Role::HeldIcon => {
                if let Some(mut img) = image {
                    let icon = said.parse().ok().and_then(|t| atlas.as_ref()?.thing_icon(t));
                    img.color = if icon.is_some() { Color::WHITE } else { Color::NONE };
                    img.image = icon.unwrap_or_default();
                }
            }
            Role::Icon | Role::Creature => {
                let found = match l.piece.kind {
                    Kind::Picture => picture(&lib, &l.creation, &said, &mut pictures, &mut images),
                    Kind::Creature => photos.as_ref().and_then(|p| p.get(&said)),
                    _ => crate::items::by_name(&said).and_then(|t| atlas.as_ref()?.thing_icon(t)),
                };
                if let Some(mut img) = image {
                    img.color = if found.is_some() { l.piece.color.map_or(Color::WHITE, shade) } else { Color::NONE };
                    let missing = found.is_none();
                    img.image = found.unwrap_or_default();
                    // a picture not taken yet is looked for again
                    if missing && !said.is_empty() {
                        continue;
                    }
                }
            }
            Role::Map => {}
        }
        l.last = said;
    }
}

fn shown_as(k: Kind) -> Display {
    if matches!(k, Kind::Grid | Kind::Box) { Display::Grid } else { Display::Flex }
}

/// A picture the creation drew in letters.
fn picture(lib: &Library, creation: &str, name: &str, kept: &mut Pictures, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let v = lib.list.get(creation)?.manifest.pictures.get(name)?;
    let print = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        v.to_string().hash(&mut h);
        h.finish()
    };
    let key = (creation.to_string(), name.to_string());
    if let Some((p, h)) = kept.0.get(&key) {
        if *p == print {
            return Some(h.clone());
        }
    }
    let p = potluck_hud::Picture::read(name, v).ok()?;
    let size = Extent3d { width: p.width as u32, height: p.height as u32, depth_or_array_layers: 1 };
    let mut img = Image::new(size, TextureDimension::D2, p.rgba, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD);
    img.sampler = ImageSampler::nearest();
    let h = images.add(img);
    kept.0.insert(key, (print, h.clone()));
    Some(h)
}

/// The size a map piece is drawn at, whatever it's shown at.
const MAP: usize = 196;

/// A map piece: the land round the player, the marks the game gave it, and
/// other players only when it asked for them.
#[allow(clippy::too_many_arguments)]
fn draw_map(screens: &Screens, l: &mut Live, map: &crate::map::MapImage, me: &Me, herd: &crate::creatures::Herd, net: &crate::net::Net, img: &mut ImageNode, images: &mut Assets<Image>) {
    let mut dots = vec![];
    if l.piece.players {
        dots.extend(herd.bodies.values().map(|b| crate::map::Dot { at: Vec2::new(b.pos.x, b.pos.z), rgb: [236, 222, 190], r: 1.8 }));
        for p in net.remote_players() {
            let c = Color::hsl((p.id as f32 * 67.0) % 360.0, 0.7, 0.62).to_srgba().to_u8_array_no_alpha();
            dots.push(crate::map::Dot { at: Vec2::new(p.pos.x, p.pos.z), rgb: c, r: 3.2 });
        }
    }
    if let Some((Now::List(marks), _)) = l.piece.marks.as_ref().map(|m| screens.now(&l.creation, m)) {
        for m in marks.iter().take(64) {
            let n = |k: &str| m.get(k).and_then(serde_json::Value::as_f64);
            if let (Some(x), Some(z)) = (n("x"), n("z")) {
                let c = m.get("color").and_then(|c| c.as_str()).and_then(potluck_hud::color).unwrap_or([255, 214, 64, 255]);
                dots.push(crate::map::Dot { at: Vec2::new(x as f32, z as f32), rgb: [c[0], c[1], c[2]], r: n("size").unwrap_or(4.0).clamp(1.0, 12.0) as f32 });
            }
        }
    }
    if l.last != "map" {
        let size = Extent3d { width: MAP as u32, height: MAP as u32, depth_or_array_layers: 1 };
        img.image = images.add(Image::new(size, TextureDimension::D2, vec![0; MAP * MAP * 4], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD));
        l.last = "map".into();
    }
    let look = match l.piece.style.as_str() {
        "square" => crate::map::Frame::Square,
        "parchment" => crate::map::Frame::Parchment,
        _ => crate::map::Frame::Round,
    };
    let f = crate::map::facing(me.yaw);
    if let Some(mut i) = images.get_mut(&img.image) {
        if let Some(data) = i.data.as_mut() {
            crate::map::draw_minimap(data, MAP, map, Vec2::new(me.pos.x, me.pos.z), f, false, l.piece.zoom, &dots, look);
        }
    }
}
