//! How the menus look. Short menus are words on a shade over the world
//! ("open air": no box, the chosen line marked in mint); screens you browse
//! or read (Creations, Blocks, the backpack, the market, Look inside, servers, suggestions) get a
//! near-solid sheet so pictures and code stay readable. Sizes are for a
//! 720-line window and scale with the window's height.

use bevy::text::LetterSpacing;

pub mod picker;
pub mod shelves;

use super::goalweb::{self, State, NODE, PITCH};
use super::*;

const SLATE: (f32, f32, f32) = (0.039, 0.055, 0.078);
const FAINT: Color = Color::srgba(0.98, 0.96, 0.9, 0.42);
const SOFT: Color = Color::srgba(0.98, 0.96, 0.9, 0.7);
const DARK: Color = Color::srgb(0.11, 0.14, 0.19);
const WHITE: Color = Color::WHITE;

fn slate(a: f32) -> Color {
    Color::srgba(SLATE.0, SLATE.1, SLATE.2, a)
}
fn mint(a: f32) -> Color {
    Color::srgba(0.37, 0.88, 0.78, a)
}
fn white(a: f32) -> Color {
    Color::srgba(1.0, 1.0, 1.0, a)
}
fn amber(a: f32) -> Color {
    Color::srgba(1.0, 0.77, 0.36, a)
}

/// The code beside Look inside, which runs past its box: it's scrolled.
#[derive(Component)]
pub struct CodeView;

/// How a screen is laid out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    /// Words on a shade down the left, over the world.
    Air,
    /// A near-solid sheet in the middle, for browsing and reading.
    Sheet,
    /// The list beside the full map.
    Map,
    /// Chat, low on the left.
    Chat,
}

/// Signs, and a creation's question that says it's a notice board, are drawn
/// as wooden boards.
pub fn board_of(focus: &Focus) -> bool {
    match &focus.screen {
        Screen::Sign(_) => true,
        Screen::Panel => focus.panel.as_ref().is_some_and(|p| p.readable),
        _ => false,
    }
}

pub fn look(s: &Screen) -> Look {
    match s {
        Screen::Map | Screen::Waypoint(_) | Screen::Shared(_) => Look::Map,
        Screen::Chat => Look::Chat,
        Screen::Library | Screen::Blocks | Screen::Backpack | Screen::Chest | Screen::Guide | Screen::Link | Screen::Inside(_) | Screen::Suggestions(_) | Screen::Servers | Screen::Friends | Screen::PartyInvite | Screen::FriendsMade | Screen::FriendMade(_) | Screen::MyMade(_) | Screen::Unpublish(_) | Screen::GoBack(_) | Screen::Offer(_) | Screen::Numbers(_) | Screen::ShareWorld | Screen::About | Screen::Goals | Screen::Discover(_) | Screen::GamePage(_) | Screen::Sign(_) => Look::Sheet,
        _ => Look::Air,
    }
}

/// How much a menu is scaled at a window's height (a 720 line window is 1).
pub fn scale(window_height: f32) -> f32 {
    (window_height / 720.0).clamp(0.75, 2.5)
}

/// Whether the world behind a screen is softened (`render::MenuBlur`):
/// not on the title, where the island is the picture, nor where you watch
/// the world change (Tweak), talk over it or see yourself in it (Your look).
pub fn blurs(s: &Screen) -> bool {
    !matches!(s, Screen::Playing | Screen::Title | Screen::Tweak(_) | Screen::Chat | Screen::Panel | Screen::Own | Screen::Map | Screen::Waypoint(_) | Screen::Shared(_) | Screen::Look | Screen::Maker | Screen::Arrange | Screen::Shooting | Screen::Sign(_))
}

/// Rows with something to change on the right (settings) draw smaller and
/// brighter than a plain list of places to go.
#[derive(Clone, Copy, PartialEq)]
enum Rows {
    Menu,
    /// The title's lines, closer so what's going on right now fits under them.
    Title,
    Values,
    Small,
}

/// Sizes here are for the menus' first fonts; Bungee draws wider and Barlow a little smaller.
const HEADING_SCALE: f32 = 0.9;
const LINE_SCALE: f32 = 1.04;
/// How tall a line of text is for its size (Bevy's line height).
const LINE: f32 = 1.2;

/// A row's text size and the room above and below it, before scaling. For
/// fingers a row is about 8 mm tall on a phone, near what Android asks for.
fn row_size(rows: Rows, touch: bool) -> (f32, f32) {
    if touch {
        return match rows {
            Rows::Menu => (28.0, 18.0),
            Rows::Title => (25.0, 13.0),
            Rows::Values => (24.0, 19.0),
            Rows::Small => (22.0, 15.0),
        };
    }
    match rows {
        Rows::Menu => (23.0, 6.0),
        Rows::Title => (19.5, 3.0),
        Rows::Values => (20.0, 7.0),
        Rows::Small => (19.0, 8.0),
    }
}

/// The room between rows in an open air list.
fn row_gap(rows: Rows) -> f32 {
    match rows {
        Rows::Menu => 2.0,
        Rows::Title => 1.0,
        Rows::Values => 3.0,
        // the map's list and chat
        Rows::Small => 4.0,
    }
}

/// A small button in a list (a quick line in chat): its text size, and the
/// room beside and above it.
fn chip_size(touch: bool) -> (f32, f32, f32) {
    if touch { (19.0, 20.0, 15.0) } else { (16.0, 14.0, 7.0) }
}

/// How tall a row of small buttons is.
fn chip_height(touch: bool) -> f32 {
    let (size, _, pad) = chip_size(touch);
    size * LINE + 2.0 * pad + 4.0
}

/// How tall the Back button at the top is for fingers, and a button at the
/// bottom.
const FINGER: f32 = 60.0;

/// A screen's title: its size, and the room under the head.
const TITLE: f32 = 42.0;
const SHEET_TITLE: f32 = 36.0;
/// The title screen's picture of the name is this wide.
const LOGO: f32 = 296.0;
/// A code shown big (to read out or type in).
const BIG: f32 = 50.0;
/// A QR code's side.
const QR: f32 = 190.0;
/// The open air column's room above and below, and where the prompts sit.
const AIR_TOP: f32 = 30.0;
const AIR_LEFT: f32 = 96.0;
const AIR_BOTTOM: f32 = 80.0;
const PROMPTS_AT: f32 = 30.0;

struct Ctx {
    s: f32,
    fonts: Fonts,
    qr: Option<Handle<Image>>,
    pad: bool,
    /// Laid out for fingers: bigger rows, lists that follow the finger, and
    /// Back at the top (`Focus::by_touch`).
    touch: bool,
    /// How wide the window is, before scaling.
    wide: f32,
    /// The title picture's width over its height.
    logo_aspect: f32,
}

impl Ctx {
    fn u(&self, v: f32) -> Val {
        px(v * self.s)
    }
    /// The least a list may be squeezed to: by touch it scrolls in what
    /// there is.
    fn least(&self) -> Val {
        if self.touch { px(0) } else { Val::Auto }
    }
    /// Menu lines, tabs and names.
    fn round(&self, size: f32, weight: u16) -> TextFont {
        TextFont { font: self.fonts.lines.clone().into(), font_size: FontSize::Px(size * LINE_SCALE * self.s), weight: FontWeight(weight), ..default() }
    }
    /// Screen titles, names in big and the letters on cards, in Bungee's capitals.
    fn heading(&self, size: f32) -> TextFont {
        TextFont { font: self.fonts.heading.clone().into(), font_size: FontSize::Px(size * HEADING_SCALE * self.s), ..default() }
    }
    /// The little capitals over a title or on a badge.
    fn kicker(&self, size: f32, spacing: f32) -> (TextFont, LetterSpacing) {
        (TextFont { font: self.fonts.heading.clone().into(), font_size: FontSize::Px(size * self.s), ..default() }, LetterSpacing::Px(spacing * self.s))
    }
    fn plain(&self, size: f32) -> TextFont {
        TextFont { font: self.fonts.ui.clone().into(), font_size: FontSize::Px(size * self.s), ..default() }
    }
    fn mono(&self, size: f32) -> TextFont {
        TextFont { font: Handle::<Font>::default().into(), font_size: FontSize::Px(size * self.s), ..default() }
    }
    fn shadow(&self, d: f32, a: f32) -> TextShadow {
        TextShadow { offset: Vec2::splat(d * self.s), color: Color::srgba(0.0, 0.0, 0.0, a) }
    }
}

/// How many lines some text takes at a size in a width (a little over, to be safe).
fn lines(s: &str, size: f32, wide: f32) -> f32 {
    (s.chars().count() as f32 * size * 0.55 / wide.max(40.0)).ceil().max(1.0)
}

/// How tall an item draws (before scaling), with the room after it, for
/// fitting a long menu. `after_row` is a note right under a setting (its hint).
fn item_height(item: &Item, wide: f32, rows: Rows, after_row: bool, touch: bool) -> f32 {
    let gap = row_gap(rows);
    match &item.kind {
        Kind::Note if item.label.is_empty() => 0.0,
        Kind::Note if after_row && rows == Rows::Values => lines(&item.label, 14.0, wide) * 14.0 * LINE + gap,
        Kind::Note => lines(&item.label, 15.0, wide) * 15.0 * LINE + 6.0 + gap,
        Kind::Line { words, .. } => lines(&format!("{}  {words}", item.label), 16.0, wide) * 16.0 * LINE + 6.0,
        Kind::Big => BIG * HEADING_SCALE * LINE + 8.0 + gap,
        Kind::Qr => QR + 14.0 + gap,
        Kind::Node(_) => 0.0,
        Kind::Chip(_) => 24.0,
        // drawn on shelves (`shelves`), measured there
        Kind::Place(..) => 0.0,
        Kind::Head => 16.0 * LINE + 8.0 + gap,
        kind => {
            let (size, pad) = row_size(rows, touch);
            let size = size * LINE_SCALE;
            // what it's set to takes the right of the row
            let value = match kind {
                Kind::Slider { .. } if touch => TRACK + 90.0,
                Kind::Slider { .. } => 230.0,
                Kind::Choice { value, .. } if touch => value.chars().count() as f32 * 22.0 * 0.55 + 2.0 * STEP + 60.0,
                Kind::Swatch { .. } if touch => 2.0 * STEP + 100.0,
                Kind::Toggle { .. } => 62.0,
                Kind::Choice { value, colour, .. } => (value.chars().count() as f32 * 19.0 * 0.55 + 50.0 + if colour.is_some() { 34.0 } else { 0.0 }).max(160.0),
                Kind::Swatch { .. } => 160.0,
                Kind::Field { .. } => 216.0,
                Kind::Go(_, state) => state.chars().count() as f32 * 15.0 * 0.55 + 10.0,
                _ => 30.0,
            };
            let text = lines(&item.label, size, wide - 44.0 - value) * size * LINE;
            // a field's box is taller than a line
            let inner = match kind {
                // the feedback description is a tall box
                Kind::Field { key, .. } if key == "fb_body" => text.max(7.0 * 16.0 * LINE + 14.0),
                Kind::Field { .. } => text.max(16.0 * LINE + 14.0),
                _ => text,
            };
            inner + 2.0 * pad + gap
        }
    }
}

/// The items that fit in `room`: from `first`, moved so the selection shows.
fn fit(items: &[Item], h: &[f32], sel: usize, first: usize, room: f32) -> (usize, usize) {
    let total: f32 = h.iter().sum();
    if total <= room || items.is_empty() {
        return (0, items.len());
    }
    let mut sel = sel.min(items.len() - 1);
    // nothing to choose further down: what's written under the last line
    // comes along, or "More below" would lead nowhere
    if !items[sel + 1..].iter().any(Item::selectable) {
        while sel + 1 < items.len() && h[sel..=sel + 1].iter().sum::<f32>() <= room {
            sel += 1;
        }
    }
    let mut first = first.min(sel);
    // a heading just above the selection comes along
    if first == sel && sel > 0 && matches!(items[sel - 1].kind, Kind::Note) {
        first = sel - 1;
    }
    while first < sel && h[first..=sel].iter().sum::<f32>() > room {
        first += 1;
    }
    let mut end = first;
    let mut used = 0.0;
    while end < items.len() && used + h[end] <= room {
        used += h[end];
        end += 1;
    }
    // room left at the bottom: show more above instead
    while first > 0 && used + h[first - 1] <= room {
        first -= 1;
        used += h[first];
    }
    (first, end.max(sel + 1))
}

/// What a screen's head shows from its first notes: a kicker over the title
/// and a line under it. Returns how many leading items the head took.
fn head_notes(screen: &Screen, items: &[Item]) -> (Option<String>, Option<String>, usize) {
    let note_at = |i: usize| items.get(i).filter(|it| it.kind == Kind::Note && !it.label.is_empty()).map(|it| it.label.clone());
    match screen {
        // whose question it is, then the question
        Screen::Panel => match note_at(0) {
            Some(k) => match note_at(1) {
                Some(sub) => (Some(k), Some(sub), 2),
                None => (Some(k), None, 1),
            },
            None => (None, None, 0),
        },
        // "Creature by Potluck", then what it is
        Screen::Inside(_) => match note_at(0) {
            Some(k) => (Some(k), None, 1),
            None => (None, None, 0),
        },
        Screen::Settings | Screen::Library | Screen::Discover(_) | Screen::GamePage(_) | Screen::Friends | Screen::Worlds(_) | Screen::ThisWorld | Screen::Blocks | Screen::Backpack | Screen::Chest | Screen::Guide | Screen::Controls | Screen::Keys | Screen::Map | Screen::Waypoint(_) | Screen::Shared(_) | Screen::Chat => (None, None, 0),
        _ => match note_at(0) {
            Some(sub) => (None, Some(sub), 1),
            None => (None, None, 0),
        },
    }
}

/// The prompts along the bottom: what each button does here. `moving` is
/// whether something on the backpack is on its way to another slot.
fn prompts(screen: &Screen, item: Option<&Item>, info: &WorldInfo, moving: bool) -> Vec<(MenuPrompt, &'static str, &'static str, &'static str)> {
    let choose = match item.map(|i| &i.kind) {
        Some(Kind::Slider { .. } | Kind::Toggle { .. } | Kind::Choice { .. } | Kind::Swatch { .. }) => "Change",
        Some(Kind::Field { .. }) => "Type",
        Some(Kind::Card(_)) => "Look inside",
        Some(Kind::Tile(_)) => "Hold it",
        Some(Kind::Slot(_)) if moving => "Put it here",
        Some(Kind::Slot(_)) => "Move",
        Some(Kind::Button(Act::Wear(_))) => "Wear",
        _ => "Choose",
    };
    let mut v = vec![(MenuPrompt::Accept, "A", "Enter", choose)];
    if let Some(Kind::Place(act, _)) = item.map(|i| &i.kind) {
        v[0].3 = match act {
            Act::PlayWorld(..) | Act::SoloGame(_) => "Play",
            Act::JoinCode(_) | Act::JoinAddress(_) | Act::JoinOfficialGame(..) => "Join",
            _ => "Open",
        };
    }
    if matches!(screen, Screen::Discover(_) | Screen::GamePage(_)) {
        if matches!(screen, Screen::Discover(_)) && !matches!(item.map(|i| &i.kind), Some(Kind::Field { .. })) {
            v.push((MenuPrompt::Interact, "X", "F", "Search"));
        }
        v.push((MenuPrompt::Page, "LB RB", "Tab", "Pages"));
        v.push((MenuPrompt::Back, "B", "Esc", "Back"));
        return v;
    }
    if *screen == Screen::Guide {
        if matches!(item.map(|i| &i.kind), Some(Kind::Tile(_))) {
            v[0].3 = "What makes it";
            v.push((MenuPrompt::Interact, "X", "F", "What uses it"));
        }
        v.push((MenuPrompt::Back, "B", "Esc", "Back"));
        return v;
    }
    if *screen == Screen::Chest {
        match item.map(|i| &i.kind) {
            Some(Kind::Stash(_)) if moving => v[0].3 = "Put it in",
            Some(Kind::Stash(_)) => {
                v[0].3 = "Take it out";
                v.push((MenuPrompt::Interact, "X", "F", "Take half"));
            }
            Some(Kind::Slot(_)) if moving => v[0].3 = "Put it here",
            Some(Kind::Slot(_)) => {
                v[0].3 = "Pick up";
                v.push((MenuPrompt::Interact, "X", "F", "Pick up half"));
            }
            _ => {}
        }
        v.push((MenuPrompt::Back, "B", "Esc", if moving { "Put it back" } else { "Close" }));
        return v;
    }
    if *screen == Screen::Backpack {
        match item.map(|i| &i.kind) {
            Some(Kind::Cell(_)) if moving => {
                v[0].3 = "Put it all in";
                v.push((MenuPrompt::Interact, "X", "F", "Put one in"));
            }
            Some(Kind::Cell(_)) => {
                v[0].3 = "Take it back";
                v.push((MenuPrompt::Interact, "X", "F", "Take one back"));
            }
            Some(Kind::Result) => {
                v[0].3 = "Make it";
                v.push((MenuPrompt::Interact, "X", "F", "Make all"));
            }
            _ => {}
        }
        if !moving && matches!(item.map(|i| &i.kind), Some(Kind::Slot(_))) {
            v.push((MenuPrompt::Interact, "X", "F", "Move half"));
        }
        v.push((MenuPrompt::Back, "B", "Esc", if moving { "Put it back" } else { "Back" }));
        return v;
    }
    match screen {
        Screen::Title => return v,
        Screen::Worlds(host) => {
            if matches!(item.map(|i| &i.kind), Some(Kind::Go(Act::PlayWorld(..), _))) {
                v[0].3 = if *host { "Play and host" } else { "Play" };
                if !*host {
                    v.push((MenuPrompt::Interact, "X", "F", "Play and host"));
                }
            }
        }
        Screen::Settings | Screen::Library | Screen::Friends | Screen::FriendsMade | Screen::Blocks | Screen::NewWorld(_) | Screen::Forget(_) => v.push((MenuPrompt::Page, "LB RB", "Tab", "Pages")),
        Screen::Tweak(_) => v.push((MenuPrompt::Accept, "\u{2039} \u{203a}", "\u{2039} \u{203a}", "Turn")),
        Screen::Look => v.push((MenuPrompt::Turn, "\u{2039} \u{203a}", "\u{2039} \u{203a}", "Turn around")),
        Screen::Maker => {
            v.push((MenuPrompt::Page, "LB RB", "Tab", "Pages"));
            v.push((MenuPrompt::Turn, "X", "F", "Turn around"));
        }
        _ => {}
    }
    if *screen == Screen::Library && info.in_world {
        v.insert(1, (MenuPrompt::Interact, "X", "F", "Bring in or take out"));
    }
    let back = match screen {
        Screen::Pause => "Back to the world",
        Screen::Panel => "Close",
        _ => "Back",
    };
    v.push((MenuPrompt::Back, "B", "Esc", back));
    v
}

#[allow(clippy::too_many_arguments)]
pub fn draw_menu(
    mut commands: Commands,
    mut focus: ResMut<Focus>,
    lib: Res<Library>,
    scripts: Res<Scripts>,
    settings: Res<Settings>,
    info: Res<WorldInfo>,
    fonts: Res<Fonts>,
    roots: Query<Entity, With<MenuRoot>>,
    mut images: ResMut<Assets<Image>>,
    halves: Res<crate::halves::Halves>,
    windows: Query<&Window, With<PrimaryWindow>>,
    controls: Res<Controls>,
    (photos, covers): (Res<crate::photos::Photos>, Res<crate::discover::Covers>),
    atlas: Option<Res<BlockAtlas>>,
    hints: Res<crate::check::Hints>,
) {
    // a creation's own screen is drawn by `hud::draw`
    if focus.screen == Screen::Own {
        for e in &roots {
            commands.entity(e).despawn();
        }
        return;
    }
    let (title, items) = menu_items(&focus, &lib, &scripts, &settings, &info);
    if let Some(url) = items.iter().find(|i| i.kind == Kind::Qr).map(|i| i.label.clone()) {
        if focus.qr.as_ref().map(|q| &q.0) != Some(&url) {
            focus.qr = qr_image(&url).map(|img| (url, images.add(img)));
        }
    }
    let side = match &focus.screen {
        Screen::Inside(id) => lib.list.get(id).map(|c| {
            let src = c.files.get(&c.manifest.main).cloned().unwrap_or_default();
            let vm = scripts.vms.get(id);
            let mut log: Vec<String> = vm.map(|v| v.log.clone()).unwrap_or_default();
            let half = halves.list.get(id);
            // what its client half printed on this game, too
            log.extend(half.iter().flat_map(|h| h.log.iter().map(|l| format!("client: {l}"))));
            let log: Vec<String> = log.iter().rev().take(6).rev().cloned().collect();
            let err = vm.and_then(|v| v.error.clone()).or_else(|| half.and_then(|h| h.error.as_ref()).map(|e| format!("Its client half stopped: {e}")));
            let ms = vm.map(|v| v.load_ms).unwrap_or(0.0);
            let budget = vm.map(|v| v.budget());
            // what the type checker is sure of, in the player's own creations
            let hints = hints.of(c).map(|h| h.iter().map(|h| h.to_string()).collect()).unwrap_or_default();
            Side { file: c.manifest.main.clone(), src, log, err, ms, budget, hints }
        }),
        _ => None,
    };
    let look = if board_of(&focus) { Look::Sheet } else { look(&focus.screen) };
    let win = windows.single().map(|w| Vec2::new(w.width(), w.height())).unwrap_or(Vec2::new(1280.0, 720.0));
    let s = scale(win.y);
    let logo_aspect = images.get(&fonts.logo).map(|i| i.width() as f32 / i.height().max(1) as f32).unwrap_or(4.0);
    let touch = focus.by_touch(controls.pad);
    let ctx = Ctx { touch, wide: win.x / s, s, fonts: fonts.clone(), qr: focus.qr.as_ref().map(|q| q.1.clone()), pad: controls.pad, logo_aspect };
    let pages = pages(&focus, &info);
    let (kicker, sub, skip) = head_notes(&focus.screen, &items);
    let rows = if look == Look::Map || look == Look::Chat {
        Rows::Small
    } else if focus.screen == Screen::Title {
        Rows::Title
    } else if look == Look::Sheet || matches!(focus.screen, Screen::Controls | Screen::Keys) || items.iter().any(|i| matches!(i.kind, Kind::Slider { .. } | Kind::Toggle { .. } | Kind::Swatch { .. } | Kind::Field { .. } | Kind::Choice { .. })) {
        Rows::Values
    } else {
        Rows::Menu
    };
    let width = match (look, &focus.screen) {
        (Look::Map, _) => (crate::map::PANEL - 20.0) * s,
        (Look::Chat, _) => crate::chat::WIDTH * s,
        (_, Screen::Settings | Screen::NewWorld(_) | Screen::Forget(_)) => 1020.0 * s,
        (Look::Sheet, Screen::Inside(_)) => 470.0 * s,
        // beside its picture, filling the sheet
        (Look::Sheet, Screen::GamePage(_)) => win.x - (2.0 * 70.0 + 36.0 + 26.0 + shelves::PAGE_DETAIL) * s,
        (_, Screen::Title) => 470.0 * s,
        (Look::Sheet, _) => 700.0 * s,
        // the look maker stays clear of the mirror on the right
        (_, Screen::Maker) if touch => (560.0 * s).min(win.x * 0.6 - AIR_LEFT * s),
        (_, Screen::Maker) => 560.0 * s,
        _ if rows == Rows::Values => 680.0 * s,
        _ => 620.0 * s,
    };
    // on a squarer screen (4:3, 5:4) the words wrap rather than run off the side
    let width = match look {
        Look::Air => width.min(win.x - (AIR_LEFT + 36.0) * s),
        Look::Sheet if matches!(focus.screen, Screen::Inside(_)) => width.min((win.x - (2.0 * 40.0 + 2.0 * 30.0 + 28.0) * s) * 0.5),
        Look::Sheet => width.min(win.x - (2.0 * 30.0 + 24.0) * s),
        _ => width,
    };
    // the list's own width, for wrapping
    let list_w = match focus.screen {
        Screen::Settings | Screen::NewWorld(_) | Screen::Forget(_) => width - 340.0 * s,
        _ => width,
    } / s;
    // by touch, Back is a button at the top, in place of the one in the list;
    // a tap is what chooses, so only what else can be done stays at the bottom
    let mut bottom = prompts(&focus.screen, items.get(focus.sel), &info, focus.cursor.is_some());
    // the first time, a look is chosen before anything else
    if focus.first_look && focus.screen == Screen::Look {
        bottom.retain(|p| p.0 != MenuPrompt::Back);
    }
    let mut back = None;
    if touch {
        back = match items.iter().rposition(|i| (i.label == "Back" || focus.screen == Screen::Pause && i.label == "Back to the world") && i.selectable()) {
            Some(n) => Some(("Back", Some(n))),
            None => bottom.iter().find(|p| p.0 == MenuPrompt::Back).map(|p| (if p.3 == "Close" { "Close" } else { "Back" }, None)),
        };
        // (Discover has a page to search on, and My creations' is a card's)
        bottom.retain(|p| matches!(p.0, MenuPrompt::Interact | MenuPrompt::Turn) && match focus.screen {
            // (in the squares, holding a finger does it: `touch::carry`)
            Screen::Discover(_) | Screen::Backpack | Screen::Chest => false,
            Screen::Library => matches!(items.get(focus.sel).map(|i| &i.kind), Some(Kind::Card(_))),
            _ => true,
        });
    }
    // how much of the bottom the prompts take
    let under = if !touch { AIR_BOTTOM } else if bottom.is_empty() { AIR_TOP } else { FINGER + 2.0 * 20.0 };
    // and how much more of a sheet than the small ones did
    let room = win - Vec2::Y * if touch && !bottom.is_empty() { 52.0 * s } else { 0.0 };
    // what fits: cards (or blocks) by rows, anything else by height
    let cards: Vec<usize> = items.iter().enumerate().filter(|(_, i)| matches!(i.kind, Kind::Card(_) | Kind::Tile(_) | Kind::Slot(_) | Kind::Stash(_))).map(|(n, _)| n).collect();
    let grid = match focus.screen {
        Screen::Blocks => Grid::tiles(room, s),
        Screen::Guide => Grid::guide(room, s),
        // the backpack's three rows and the hotbar, all at once
        Screen::Backpack => Grid { on: true, cols: crate::items::HOTBAR, rows: crate::items::POCKETS / crate::items::HOTBAR },
        // a chest's squares, then the same
        Screen::Chest => Grid { on: true, cols: crate::items::HOTBAR, rows: cards.len().div_ceil(crate::items::HOTBAR) },
        _ => Grid::new(room, s, !cards.is_empty() && look == Look::Sheet),
    };
    let title_screen = focus.screen == Screen::Title;
    // tiles in rows, and the strip along the title
    let shelf = shelves::Shelves::new(win, s, title_screen, touch);
    let strip = if title_screen { items.iter().position(|i| i.kind == Kind::Head) } else { None };
    let tiles = matches!(focus.screen, Screen::Discover(_)) || matches!(focus.screen, Screen::GamePage(_)) && items.iter().any(|i| matches!(i.kind, Kind::Place(..)));
    // chat's oldest lines that don't fit, let go rather than scrolled to
    let mut gone = 0;
    let (first, end) = if grid.on {
        // on a button or the search below the squares, they stay where they were
        let at = cards.iter().position(|&i| i == focus.sel);
        let k = at.unwrap_or_else(|| focus.first.min(cards.len().saturating_sub(1)));
        let row = k / grid.cols;
        let mut top = if at.is_some() { (focus.first / grid.cols).min(row) } else { focus.first / grid.cols };
        if row >= top + grid.rows {
            top = row + 1 - grid.rows;
        }
        (top * grid.cols, (top * grid.cols + grid.cols * grid.rows).min(cards.len()))
    } else if tiles {
        shelf.fit(&items, focus.sel, focus.first)
    } else {
        let list = &items[skip.min(items.len())..strip.unwrap_or(items.len())];
        let mut h: Vec<f32> = list.iter().enumerate().map(|(n, i)| item_height(i, list_w - 30.0, rows, n > 0 && is_row(&list[n - 1]), touch) * s).collect();
        // what's drawn beside something takes no height of its own
        for n in 0..list.len() {
            let with = beside(list, n);
            if with == 0 {
                continue;
            }
            let k = s;
            h[n] = if list[n].kind == Kind::Big {
                let code = list[n].label.chars().count() as f32 * BIG * HEADING_SCALE * 0.8;
                let note = lines(&list[n + 1].label, 15.0, BESIDE_BIG.min(list_w - code - 26.0)) * 15.0 * LINE;
                h[n].max(note * k)
            } else {
                (chip_height(touch) + 4.0 + row_gap(rows)) * k
            };
            h[n + 1..=n + with].fill(0.0);
        }
        // a run of chips wraps in rows, measured on the first
        let mut n = 0;
        while n < list.len() {
            if !matches!(list[n].kind, Kind::Chip(_)) || h[n] == 0.0 {
                n += 1;
                continue;
            }
            let start = n;
            while n < list.len() && matches!(list[n].kind, Kind::Chip(_)) {
                n += 1;
            }
            let (mut rows_n, mut x) = (1.0, 0.0);
            for c in &list[start..n] {
                let w = c.label.chars().count() as f32 * chip_size(touch).0 * 0.55 + 2.0 * chip_size(touch).1 + 4.0;
                if x > 0.0 && x + 8.0 + w > list_w - 30.0 {
                    (rows_n, x) = (rows_n + 1.0, w);
                } else {
                    x += w + if x > 0.0 { 8.0 } else { 0.0 };
                }
            }
            h[start] = (rows_n * chip_height(touch) + (rows_n - 1.0) * 8.0 + 8.0) * s;
            h[start + 1..n].fill(0.0);
        }
        let sheet = look == Look::Sheet;
        // a sheet draws its QR code (and what's beside it) above the list, always
        let qr_row = match list.iter().position(|i| i.kind == Kind::Qr) {
            Some(q) if sheet => {
                h[q..q + qr_beside(list, q)].fill(0.0);
                (QR + 14.0 + row_gap(rows)) * s
            }
            _ => 0.0,
        };
        let title_h = match () {
            _ if title.is_empty() => 0.0,
            _ if title_screen => LOGO / logo_aspect,
            _ if sheet => SHEET_TITLE * HEADING_SCALE * LINE,
            _ => TITLE * HEADING_SCALE * LINE,
        };
        let head = title_h
            + sub.as_ref().map_or(0.0, |t| lines(t, 17.0, list_w) * 17.0 * LINE + 6.0)
            + if kicker.is_some() { 12.5 * LINE + 6.0 } else { 0.0 }
            + if title_screen { 24.0 } else if sheet { 16.0 } else { 18.0 }
            // the maker's pages, across the top of its list
            + if matches!(focus.screen, Screen::Maker | Screen::FriendsMade | Screen::Friends) { across_tabs(touch) + ACROSS_GAP + row_gap(rows) } else { 0.0 };
        // a sheet's padding and its prompts; for Look inside, the sheet fills the screen
        let room = match look {
            Look::Map => win.y - (40.0 + 52.0 + 52.0 + 26.0 + 60.0) * s,
            Look::Chat => win.y - (80.0 + 52.0 + 26.0 + 60.0) * s,
            Look::Sheet if matches!(focus.screen, Screen::GamePage(_)) => win.y - (2.0 * 24.0 + 22.0 + 18.0 + 50.0 + 14.0 + 44.0) * s,
            Look::Sheet if side.is_some() => win.y - (2.0 * 24.0 + 22.0 + 18.0 + head + 16.0 + 26.0) * s,
            Look::Sheet => win.y * 0.94 - (26.0 + 22.0 + head + 16.0 + 26.0) * s,
            Look::Air if strip.is_some() => win.y - (AIR_TOP + under + head + shelf.strip_height()) * s,
            Look::Air => win.y - (AIR_TOP + under + head) * s,
        }
        .max(200.0)
            - qr_row;
        // chat keeps its newest lines, what to say and the quick lines on
        // the screen, and lets the oldest lines go
        let mut total: f32 = h.iter().sum();
        if look == Look::Chat {
            while total > room && matches!(list.get(gone).map(|i| &i.kind), Some(Kind::Line { .. })) {
                total -= h[gone];
                gone += 1;
            }
        }
        let (list, h, skip) = (&list[gone..], &h[gone..], skip + gone);
        // when it doesn't all fit, "More above" and "More below" take room too
        let room = if total > room { room - 2.0 * (12.0 * LINE + 4.0) * s } else { room };
        // for fingers all of a list is there, and moves under them
        let scrolls = touch && matches!(look, Look::Air | Look::Sheet);
        let (a, b) = if scrolls { (0, list.len()) } else { fit(list, h, focus.sel.saturating_sub(skip), focus.first.saturating_sub(skip), room) };
        (a + skip, b + skip)
    };
    let skip = skip + gone;
    let running: Vec<&String> = if focus.screen == Screen::Library { lib.running.iter().collect() } else { vec![] };
    // made blocks' pictures arrive after their tiles
    let pictures = photos.version + covers.version + atlas.as_ref().map_or(0, |a| (a.icons.len() + a.cubes.len()) as u64);
    let at = &focus.discover.at;
    let sig = format!("{touch}{at:?}{:?}|{:?}{}|{title}|{items:?}|{}|{}|{:?}|{first}|{end}|{s}|{}|{}|{pages:?}|{running:?}|{pictures}|{}|{:?}|{:?}|{}|{}|{}", focus.screen, focus.goals_pan, focus.goals_at, focus.sel, focus.scroll, side, ctx.pad, info.in_world, grid.cols, (focus.cursor, &focus.drag), focus.guide, focus.guide_page, focus.near_table, crate::recipes::generation());
    if sig == focus.sig {
        return;
    }
    focus.sig = sig;
    // another screen's list begins at its top (or where the choice is)
    let key = format!("{:?}{:?}", focus.screen, pages.map(|p| p.1));
    if focus.touch.key != key {
        focus.touch = TouchList { key, find: true, always: focus.touch.always, ..default() };
    }
    focus.first = first;
    if grid.on {
        focus.cols = grid.cols;
    } else if tiled(&focus.screen) {
        focus.cols = shelf.cols;
    }
    focus.items = items.clone();
    for e in &roots {
        commands.entity(e).despawn();
    }
    if focus.playing() {
        return;
    }
    let drawn = match strip {
        Some(at) => (at + 1..items.len()).collect(),
        None if tiles => shelf.drawn(&items, focus.sel, first, end, &focus),
        None => vec![],
    };
    crate::discover::shown(&mut focus, &drawn);
    let pics = shelves::Pictures { lib: &lib, photos: &photos, covers: &covers, atlas: atlas.as_deref() };
    let sel = focus.sel;
    let m = Menu { title, items: &items, skip, first, end, sel, kicker, sub, rows, width, pages, prompts: bottom, back, under, y: focus.touch.y };
    match look {
        Look::Air => air(&mut commands, &ctx, &m, &focus, strip.map(|_| (&shelf, &pics))),
        Look::Sheet if matches!(focus.screen, Screen::Sign(_)) => sign_view(&mut commands, &ctx, win, &m, &focus),
        Look::Sheet if board_of(&focus) => board(&mut commands, &ctx, &m, &focus),
        Look::Sheet => sheet(&mut commands, &ctx, win, &m, &focus, &pics, side, &grid, &cards, tiles.then_some(&shelf)),
        Look::Map | Look::Chat => panel(&mut commands, &ctx, &m, look),
    }
}

struct Side {
    file: String,
    src: String,
    log: Vec<String>,
    err: Option<String>,
    ms: f32,
    budget: Option<String>,
    hints: Vec<String>,
}

impl std::fmt::Debug for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}|{}|{:?}|{:?}|{:.0}|{:?}|{:?}", self.file, self.src.len(), self.log, self.err, self.ms, self.budget, self.hints)
    }
}

/// A menu worked out, ready to draw.
struct Menu<'a> {
    title: String,
    items: &'a [Item],
    /// Leading items the head shows.
    skip: usize,
    first: usize,
    end: usize,
    sel: usize,
    kicker: Option<String>,
    sub: Option<String>,
    rows: Rows,
    width: f32,
    pages: Option<(&'static [&'static str], usize)>,
    prompts: Vec<(MenuPrompt, &'static str, &'static str, &'static str)>,
    /// The Back button at the top for fingers: what it says, and the item it
    /// stands for (or Back itself).
    back: Option<(&'static str, Option<usize>)>,
    /// The room the prompts take at the bottom.
    under: f32,
    /// How far down its list a finger has gone.
    y: f32,
}

/// How the Creations sheet's cards fit the window.
struct Grid {
    on: bool,
    cols: usize,
    rows: usize,
}

impl Grid {
    /// The detail beside the cards is this wide, before scaling.
    const DETAIL: f32 = 330.0;
    /// A block on the Blocks sheet is this wide (and tall), before scaling.
    const TILE: f32 = 84.0;
    /// The Blocks sheet's squares: as many across as fit beside the detail.
    fn tiles(win: Vec2, s: f32) -> Grid {
        let inner = win.x - (2.0 * 40.0 + 2.0 * 30.0 + Self::DETAIL + 24.0) * s;
        let cols = ((inner + 10.0 * s) / ((Self::TILE + 10.0) * s)).floor().clamp(3.0, 14.0) as usize;
        let tile = (inner - 10.0 * s * (cols as f32 - 1.0)) / cols as f32;
        let room = win.y - (2.0 * 24.0 + 22.0 + 18.0 + 48.0 + 16.0 + 52.0 + 10.0 + 44.0) * s;
        let rows = ((room + 10.0 * s) / (tile + 10.0 * s)).floor().max(1.0) as usize;
        Grid { on: true, cols, rows }
    }
    /// The item guide's squares, beside the recipes, with its search below.
    fn guide(win: Vec2, s: f32) -> Grid {
        let inner = win.x - (2.0 * 40.0 + 2.0 * 30.0 + Self::DETAIL + 24.0) * s;
        let cols = ((inner + 10.0 * s) / ((Self::TILE + 10.0) * s)).floor().clamp(3.0, 14.0) as usize;
        let tile = (inner - 10.0 * s * (cols as f32 - 1.0)) / cols as f32;
        let room = win.y - (2.0 * 24.0 + 22.0 + 18.0 + 48.0 + 16.0 + 52.0 + 10.0 + 62.0) * s;
        let rows = ((room + 10.0 * s) / (tile + 10.0 * s)).floor().max(1.0) as usize;
        Grid { on: true, cols, rows }
    }
    fn new(win: Vec2, s: f32, on: bool) -> Grid {
        let inner = win.x - (2.0 * 40.0 + 2.0 * 30.0 + Self::DETAIL + 24.0) * s;
        let cols = ((inner + 14.0 * s) / (194.0 * s)).floor().clamp(2.0, 6.0) as usize;
        let card_w = (inner - 14.0 * s * (cols as f32 - 1.0)) / cols as f32;
        let card_h = card_w / PICTURE + 54.0 * s;
        // the sheet's edges and padding, the title and tabs, the jam, the prompts
        let room = win.y - (2.0 * 24.0 + 22.0 + 18.0 + 48.0 + 16.0 + 52.0 + 42.0) * s;
        let rows = ((room + 14.0 * s) / (card_h + 14.0 * s)).floor().max(1.0) as usize;
        Grid { on, cols, rows }
    }
}

/// How wide a creation's picture is for its height.
const PICTURE: f32 = crate::photos::SIZE.x as f32 / crate::photos::SIZE.y as f32;

fn trim_num(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn root<'a>(commands: &'a mut Commands) -> EntityCommands<'a> {
    commands.spawn((
        MenuRoot,
        Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, ..default() },
        GlobalZIndex(10),
    ))
}

/// The shade from the left that the words sit on.
fn shade(wide: bool) -> BackgroundGradient {
    let stops = if wide {
        vec![ColorStop::percent(slate(0.86), 0.0), ColorStop::percent(slate(0.74), 45.0), ColorStop::percent(slate(0.3), 74.0), ColorStop::percent(slate(0.06), 100.0)]
    } else {
        vec![ColorStop::percent(slate(0.84), 0.0), ColorStop::percent(slate(0.66), 26.0), ColorStop::percent(slate(0.22), 48.0), ColorStop::percent(slate(0.0), 62.0)]
    };
    BackgroundGradient(vec![LinearGradient::to_right(stops).into()])
}

/// The head: a kicker, the title and a line under it.
fn head(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, big: bool, size: f32) {
    if m.back.is_none() {
        return head_words(p, ctx, m, big, size);
    }
    p.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(22.0), ..default() }).with_children(|r| {
        back(r, ctx, m);
        r.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: px(0), min_width: px(0), ..default() }).with_children(|w| head_words(w, ctx, m, big, size));
    });
}

/// Back, at the top left of every screen by touch.
fn back(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu) {
    let Some((label, item)) = m.back else { return };
    let mut b = p.spawn((
        Interaction::default(),
        Node { height: ctx.u(FINGER), padding: UiRect::new(ctx.u(18.0), ctx.u(24.0), px(0), px(0)), align_items: AlignItems::Center, column_gap: ctx.u(12.0), flex_shrink: 0.0, border_radius: BorderRadius::all(ctx.u(16.0)), ..default() },
        BackgroundColor(white(0.14)),
    ));
    match item {
        Some(n) => b.insert(MenuButton(n)),
        None => b.insert(MenuPrompt::Back),
    };
    b.with_children(|b| {
        chevron(b, ctx, true, INK);
        b.spawn((Text::new(label), ctx.round(21.0, 600), TextColor(INK), TextLayout::no_wrap()));
    });
}

/// A drawn arrow, to the left or the right.
fn chevron(p: &mut ChildSpawnerCommands, ctx: &Ctx, left: bool, colour: Color) {
    let (b, z) = (ctx.u(3.0), Val::ZERO);
    let border = if left { UiRect::new(b, z, z, b) } else { UiRect::new(z, b, b, z) };
    let nudge = if left { UiRect::left(ctx.u(5.0)) } else { UiRect::right(ctx.u(5.0)) };
    p.spawn((Node { width: ctx.u(13.0), height: ctx.u(13.0), border, margin: nudge, flex_shrink: 0.0, ..default() }, UiTransform::from_rotation(Rot2::degrees(45.0)), BorderColor::all(colour)));
}

/// A sheet's title on the left of its first row, after Back by touch. On a
/// narrow screen the pages beside it need its room.
fn titled(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, size: f32) {
    if m.back.is_none() {
        p.spawn((Text::new(m.title.clone()), ctx.heading(size), TextColor(INK), ctx.shadow(3.0, 0.28)));
        return;
    }
    p.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(20.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
        back(r, ctx, m);
        if ctx.wide >= 1400.0 || m.pages.is_none() {
            r.spawn((Text::new(m.title.clone()), ctx.heading(size), TextColor(INK), ctx.shadow(3.0, 0.28)));
        }
    });
}

fn head_words(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, big: bool, size: f32) {
    if let Some(k) = &m.kicker {
        p.spawn((Text::new(k.to_uppercase()), ctx.kicker(12.5, 1.4), TextColor(MINT), Node { margin: UiRect::bottom(ctx.u(6.0)), ..default() }));
    }
    if !m.title.is_empty() {
        if big {
            // the game's name as the colored block letters (assets/title/potluck.png)
            p.spawn((ImageNode::new(ctx.fonts.logo.clone()), Node { width: ctx.u(LOGO), aspect_ratio: Some(ctx.logo_aspect), ..default() }));
        } else {
            p.spawn((Text::new(m.title.clone()), ctx.heading(size), TextColor(INK), ctx.shadow(3.0, 0.28)));
        }
    }
    if let Some(sub) = &m.sub {
        p.spawn((Text::new(sub.clone()), ctx.plain(17.0), TextColor(SOFT), Node { margin: UiRect::top(ctx.u(6.0)), ..default() }));
    }
}

/// The open air menus: the shade, the words, the prompts.
fn air(commands: &mut Commands, ctx: &Ctx, m: &Menu, focus: &Focus, strip: Option<(&shelves::Shelves, &shelves::Pictures)>) {
    let title_screen = focus.screen == Screen::Title;
    let settings = focus.screen == Screen::Settings;
    root(commands).with_children(|root| {
        root.spawn((Node { position_type: PositionType::Absolute, left: px(0), top: px(0), width: percent(100), height: percent(100), ..default() }, shade(settings || m.rows == Rows::Values)));
        root.spawn(Node {
            position_type: PositionType::Absolute,
            left: ctx.u(AIR_LEFT),
            top: ctx.u(AIR_TOP),
            bottom: ctx.u(m.under + strip.map_or(0.0, |s| s.0.strip_height())),
            width: px(m.width),
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|col| {
            // in the middle, by margins that give way (to the top) if it ever doesn't fit
            col.spawn(Node { flex_direction: FlexDirection::Column, margin: UiRect::new(px(0), px(0), if m.back.is_some() { px(0) } else { Val::Auto }, ctx.u(if title_screen { 24.0 } else { 18.0 })), flex_shrink: 0.0, ..default() }).with_children(|h| head(h, ctx, m, title_screen, TITLE));
            if let (Some((pages, on)), Screen::Maker) = (m.pages, &focus.screen) {
                // the maker's pages across the top, so the list stays clear of the mirror
                col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(row_gap(m.rows)), margin: UiRect::bottom(Val::Auto), min_height: ctx.least(), ..default() }).with_children(|l| {
                    l.spawn(Node { margin: UiRect::bottom(ctx.u(ACROSS_GAP)), ..default() }).with_children(|t| tabs_across(t, ctx, pages, on));
                    list(l, ctx, m);
                });
            } else if let Some((pages, on)) = m.pages {
                col.spawn(Node { column_gap: ctx.u(44.0), margin: UiRect::bottom(Val::Auto), min_height: ctx.least(), ..default() }).with_children(|body| {
                    tabs_down(body, ctx, pages, on);
                    body.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        min_width: px(0),
                        min_height: ctx.least(),
                        row_gap: ctx.u(row_gap(m.rows)),
                        border: UiRect::left(ctx.u(2.0)),
                        padding: UiRect::left(ctx.u(34.0)),
                        ..default()
                    })
                    .insert(BorderColor::all(white(0.1)))
                    .with_children(|l| list(l, ctx, m));
                });
            } else {
                col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(row_gap(m.rows)), margin: UiRect::bottom(Val::Auto), min_height: ctx.least(), ..default() }).with_children(|l| list(l, ctx, m));
            }
        });
        if let Some((sh, pics)) = strip {
            shelves::strip(root, ctx, m, sh, pics);
        }
        prompt_bar(root, ctx, &m.prompts, Some(ctx.u(AIR_LEFT)));
        if title_screen {
            // this week's jam and the version, in the corner
            root.spawn(Node { position_type: PositionType::Absolute, right: ctx.u(36.0), bottom: ctx.u(30.0), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: ctx.u(4.0), ..default() }).with_children(|c| {
                if let Some(j) = &focus.jam {
                    c.spawn((Text::new("This week\u{2019}s jam: "), ctx.plain(14.0), TextColor(SOFT), ctx.shadow(1.0, 0.5))).with_child((TextSpan::new(j.theme.clone()), ctx.plain(14.0), TextColor(GOLD)));
                }
                c.spawn((Text::new(crate::share::version()), ctx.plain(12.0), TextColor(FAINT)));
            });
        }
    });
}

/// Pages down the left of Settings: the open one in gold.
fn tabs_down(p: &mut ChildSpawnerCommands, ctx: &Ctx, pages: &[&str], on: usize) {
    p.spawn(Node { flex_direction: FlexDirection::Column, width: ctx.u(230.0), flex_shrink: 0.0, row_gap: ctx.u(2.0), ..default() }).with_children(|t| {
        for (n, name) in pages.iter().enumerate() {
            t.spawn((Interaction::default(), MenuTab(n), Node { padding: UiRect::vertical(ctx.u(if ctx.touch { 17.0 } else { 8.0 })), align_items: AlignItems::Center, column_gap: ctx.u(12.0), ..default() })).with_children(|b| {
                b.spawn((Text::new(*name), ctx.round(22.0, 600), TextColor(if n == on { GOLD } else { FAINT })));
                if n == on {
                    b.spawn((Node { width: ctx.u(8.0), height: ctx.u(8.0), ..default() }, BackgroundColor(GOLD)));
                }
            });
        }
    });
}

/// How tall a row of pages across is (`tabs_across`), and the room under it
/// in the look maker.
fn across_tabs(touch: bool) -> f32 {
    18.0 * LINE + 2.0 * tab_pad(touch)
}
/// The room above and below a page's name.
fn tab_pad(touch: bool) -> f32 {
    if touch { 17.0 } else { 7.0 }
}
const ACROSS_GAP: f32 = 8.0;

/// Pages across the top of a sheet: the open one a cream tab.
fn tabs_across(p: &mut ChildSpawnerCommands, ctx: &Ctx, pages: &[&str], on: usize) {
    // a long row of pages (Blocks has eight) is packed closer. The look
    // maker's sits over a narrow list, where its names broke over lines and
    // pushed the list under the prompts: packed too, a name to a line
    let maker = pages == crate::skins::MAKER_PAGES;
    // ten pages (what friends made) are packed closest and a size smaller, so
    // the last one isn't cut off at the sheet's edge
    let many = pages.len() > 8;
    let (pad, gap) = if many { (4.0, 2.0) } else if pages.len() > 6 || maker { (7.0, 2.0) } else { (14.0, 6.0) };
    let size = if many { 16.0 } else { 18.0 };
    let lines = if maker { TextLayout::no_wrap() } else { TextLayout::default() };
    p.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(gap), ..default() }).with_children(|t| {
        glyph(t, ctx, if ctx.pad { "LB" } else { "" });
        for (n, name) in pages.iter().enumerate() {
            t.spawn((
                Interaction::default(),
                MenuTab(n),
                Node { padding: UiRect::axes(ctx.u(pad), ctx.u(tab_pad(ctx.touch))), border_radius: BorderRadius::all(ctx.u(8.0)), ..default() },
                BackgroundColor(if n == on { INK } else { Color::NONE }),
            ))
            .with_child((Text::new(*name), ctx.round(size, 600), TextColor(if n == on { DARK } else { FAINT }), lines));
        }
        glyph(t, ctx, if ctx.pad { "RB" } else if ctx.touch { "" } else { "Tab" });
    });
}

/// "More above" or "More below" with a small chevron, drawn since the fonts have no arrows.
fn more(p: &mut ChildSpawnerCommands, ctx: &Ctx, up: bool) {
    p.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(8.0), ..default() }).with_children(|r| {
        let (b, z) = (ctx.u(1.5), Val::ZERO);
        let border = if up { UiRect::new(b, z, b, z) } else { UiRect::new(z, b, z, b) };
        let nudge = ctx.u(if up { 2.0 } else { -2.0 });
        r.spawn((Node { width: ctx.u(6.0), height: ctx.u(6.0), border, margin: UiRect::new(ctx.u(2.0), z, nudge, z), ..default() }, UiTransform::from_rotation(Rot2::degrees(45.0)), BorderColor::all(FAINT)));
        r.spawn((Text::new(if up { "More above" } else { "More below" }), ctx.plain(12.0), TextColor(FAINT)));
    });
}

/// The list's rows, from the first that fits to the last, with "more" marks.
fn list(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu) {
    if !ctx.touch || m.rows == Rows::Small {
        return rows_of(p, ctx, m);
    }
    // for fingers: all of it, in a view that scrolls (`touch::scroll`), with
    // a bar that says how far down it is
    p.spawn(Node { flex_direction: FlexDirection::Column, min_height: px(0), flex_shrink: 1.0, ..default() }).with_children(|v| {
        v.spawn((TouchView, ScrollPosition(Vec2::new(0.0, m.y)), Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(row_gap(m.rows)), min_height: px(0), flex_shrink: 1.0, overflow: Overflow::scroll_y(), ..default() })).with_children(|l| rows_of(l, ctx, m));
        v.spawn((TouchBar, Node { position_type: PositionType::Absolute, right: ctx.u(-12.0), top: px(0), width: ctx.u(5.0), height: px(0), border_radius: BorderRadius::all(ctx.u(2.5)), ..default() }, BackgroundColor(white(0.35))));
    });
}

fn rows_of(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu) {
    let from = m.first.max(m.skip);
    if from > m.skip {
        more(p, ctx, true);
    }
    let mut i = from;
    while i < m.end {
        // it's the button at the top instead
        if m.back.is_some_and(|b| b.1 == Some(i)) {
            i += 1;
            continue;
        }
        let with = beside(m.items, i).min(m.end - i - 1);
        if with > 0 {
            let big = m.items[i].kind == Kind::Big;
            p.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(if big { 26.0 } else { 16.0 }), margin: UiRect::vertical(ctx.u(if big { 0.0 } else { 4.0 })), flex_shrink: 0.0, ..default() }).with_children(|r| {
                if big {
                    // the code, and what it's for beside it
                    r.spawn(Node { flex_shrink: 0.0, ..default() }).with_children(|c| item(c, ctx, i, &m.items[i], false, m.rows, false));
                    r.spawn((Text::new(m.items[i + 1].label.clone()), ctx.plain(15.0), TextColor(SOFT), Node { flex_grow: 1.0, flex_basis: px(0), min_width: px(0), max_width: ctx.u(BESIDE_BIG), ..default() }));
                } else {
                    // a question, and its answers after it
                    r.spawn((Text::new(m.items[i].label.clone()), ctx.plain(15.0), TextColor(SOFT), Node { flex_grow: 1.0, flex_basis: px(0), min_width: px(0), ..default() }));
                    r.spawn(Node { column_gap: ctx.u(8.0), flex_shrink: 0.0, ..default() }).with_children(|c| {
                        for n in i + 1..=i + with {
                            item(c, ctx, n, &m.items[n], n == m.sel, m.rows, true);
                        }
                    });
                }
            });
            i += 1 + with;
            continue;
        }
        if matches!(m.items[i].kind, Kind::Chip(_)) {
            // a run of chips wraps in rows
            let start = i;
            while i < m.end && matches!(m.items[i].kind, Kind::Chip(_)) {
                i += 1;
            }
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(8.0), row_gap: ctx.u(8.0), margin: UiRect::vertical(ctx.u(4.0)), ..default() }).with_children(|r| {
                for n in start..i {
                    item(r, ctx, n, &m.items[n], n == m.sel, m.rows, n > 0 && m.items[n - 1].selectable());
                }
            });
            continue;
        }
        item(p, ctx, i, &m.items[i], i == m.sel, m.rows, i > 0 && is_row(&m.items[i - 1]));
        i += 1;
    }
    if m.items[m.end..].iter().any(|i| !matches!(i.kind, Kind::Head | Kind::Place(..))) {
        more(p, ctx, false);
    }
}

/// The note beside a code shown big is at most this wide.
const BESIDE_BIG: f32 = 380.0;

/// How many of the items after `i` a list draws beside it, on its line: the
/// note after a code shown big (what it's for), or the small buttons after a
/// note (the answers to a friend's request).
/// Only short codes and two or three answers go beside: a long line shown
/// big (Press a button...) or a run of chips (chat's quick lines) keeps its own.
fn beside(items: &[Item], i: usize) -> usize {
    let note = |n: usize| items.get(n).is_some_and(|it| it.kind == Kind::Note && !it.label.is_empty());
    match items.get(i).map(|it| &it.kind) {
        Some(Kind::Big) if note(i + 1) && items[i].label.chars().count() <= 12 => 1,
        Some(Kind::Note) if note(i) => match items[i + 1..].iter().take_while(|it| matches!(it.kind, Kind::Chip(_))).count() {
            n @ 1..=3 => n,
            _ => 0,
        },
        _ => 0,
    }
}

fn is_row(i: &Item) -> bool {
    matches!(i.kind, Kind::Slider { .. } | Kind::Toggle { .. } | Kind::Swatch { .. } | Kind::Field { .. } | Kind::Choice { .. })
}

/// One item of a list. A note right under a setting is its hint.
fn item(p: &mut ChildSpawnerCommands, ctx: &Ctx, i: usize, item: &Item, picked: bool, rows: Rows, after_row: bool) {
    match &item.kind {
        // drawn on the Goals sheet's web
        Kind::Node(_) => {}
        Kind::Note => {
            if item.label.is_empty() {
                return;
            }
            if after_row && rows == Rows::Values {
                p.spawn((Text::new(item.label.clone()), ctx.plain(14.0), TextColor(FAINT), Node { margin: UiRect::new(px(0), px(0), ctx.u(-3.0), ctx.u(3.0)), ..default() }));
            } else {
                p.spawn((Text::new(item.label.clone()), ctx.plain(15.0), TextColor(SOFT), Node { margin: UiRect::vertical(ctx.u(3.0)), ..default() }));
            }
        }
        Kind::Line { color, words } => {
            let font = ctx.plain(16.0);
            p.spawn((Text::new(format!("{}  ", item.label)), font.clone(), TextColor(Color::srgb_u8(color[0], color[1], color[2])))).with_child((TextSpan::new(words.clone()), font, TextColor(INK)));
        }
        Kind::Qr => {
            if let Some(h) = &ctx.qr {
                p.spawn((ImageNode::new(h.clone()), Node { width: ctx.u(QR), height: ctx.u(QR), flex_shrink: 0.0, border_radius: BorderRadius::all(ctx.u(12.0)), ..default() }));
            }
        }
        Kind::Big => {
            p.spawn((Text::new(item.label.clone()), ctx.heading(BIG), TextColor(MINT), ctx.shadow(3.0, 0.3), Node { margin: UiRect::vertical(ctx.u(4.0)), ..default() }));
        }
        Kind::Chip(_) => {
            let (size, beside, above) = chip_size(ctx.touch);
            p.spawn((
                Interaction::default(),
                MenuButton(i),
                Node { padding: UiRect::axes(ctx.u(beside), ctx.u(above)), border_radius: BorderRadius::all(ctx.u(chip_height(ctx.touch) / 2.0)), border: UiRect::all(ctx.u(2.0)), ..default() },
                BorderColor::all(if picked { MINT } else { Color::NONE }),
                BackgroundColor(if picked { mint(0.25) } else { white(0.08) }),
            ))
            .with_child((Text::new(item.label.clone()), ctx.round(size, 600), TextColor(if picked { WHITE } else { INK })));
        }
        Kind::Head => {
            p.spawn((Text::new(item.label.clone()), ctx.round(16.0, 700), TextColor(INK), Node { margin: UiRect::vertical(ctx.u(4.0)), ..default() }));
        }
        Kind::Place(..) => {}
        _ => row(p, ctx, i, item, picked, rows),
    }
}

/// A row you can choose: the label, and on the right what it's set to.
fn row(p: &mut ChildSpawnerCommands, ctx: &Ctx, i: usize, item: &Item, picked: bool, rows: Rows) {
    let (size, pad_y) = row_size(rows, ctx.touch);
    let colour = match (picked, rows) {
        (true, _) => WHITE,
        (false, Rows::Menu | Rows::Title) => SOFT,
        (false, _) => INK,
    };
    let mut b = p.spawn((
        Interaction::default(),
        MenuButton(i),
        Node {
            padding: UiRect::new(ctx.u(26.0), ctx.u(18.0), ctx.u(pad_y), ctx.u(pad_y)),
            margin: UiRect::left(ctx.u(-26.0)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: ctx.u(16.0),
            flex_shrink: 0.0,
            ..default()
        },
    ));
    if picked {
        b.insert(BackgroundGradient(vec![LinearGradient::to_right(vec![ColorStop::percent(mint(0.34), 0.0), ColorStop::percent(mint(0.12), 55.0), ColorStop::percent(mint(0.0), 100.0)]).into()]));
    }
    b.with_children(|b| {
        if picked {
            // the bar that says which line is chosen
            b.spawn((
                Node { position_type: PositionType::Absolute, left: px(0), top: ctx.u(6.0), bottom: ctx.u(6.0), width: ctx.u(6.0), ..default() },
                BackgroundColor(MINT),
                BoxShadow(vec![ShadowStyle { color: mint(0.7), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(14.0) }]),
            ));
        }
        b.spawn((Text::new(item.label.clone()), ctx.round(size, 600), TextColor(colour), Node { flex_shrink: 1.0, ..default() }));
        if !matches!(rows, Rows::Menu | Rows::Title) || matches!(item.kind, Kind::Go(..)) {
            value(b, ctx, i, item, picked);
        }
    });
}

/// By touch, how wide a slider is, and how big the arrows beside a choice are.
const TRACK: f32 = 300.0;
const STEP: f32 = 54.0;

/// What a row is set to: block cells, a switch, a choice, a colour or a field.
fn value(b: &mut ChildSpawnerCommands, ctx: &Ctx, i: usize, item: &Item, picked: bool) {
    let arrow = |b: &mut ChildSpawnerCommands, s: &str| {
        if ctx.touch {
            // a button for a finger; `menu_input` tells which one it was on
            b.spawn((Node { width: ctx.u(STEP), height: ctx.u(STEP), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(14.0)), flex_shrink: 0.0, ..default() }, BackgroundColor(white(0.13)))).with_children(|b| chevron(b, ctx, s == "\u{2039}", INK));
            return;
        }
        b.spawn((Text::new(s), ctx.round(22.0, 600), TextColor(if picked { SOFT } else { FAINT })));
    };
    match &item.kind {
        Kind::Slider { value, min, max, .. } => {
            let f = ((value - min) / (max - min)).clamp(0.0, 1.0) as f32;
            let num = if *min >= 0.0 && *max <= 1.0 { format!("{}%", (value * 100.0).round()) } else { trim_num(*value) };
            if ctx.touch {
                b.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(26.0), flex_shrink: 0.0, ..default() }).with_children(|v| {
                    v.spawn((SliderTrack(i), Node { width: ctx.u(if ctx.wide < 1200.0 { TRACK * 0.7 } else { TRACK }), height: ctx.u(12.0), border_radius: BorderRadius::all(ctx.u(6.0)), ..default() }, BackgroundColor(white(0.2)))).with_children(|t| {
                        t.spawn((Node { width: percent(f * 100.0), height: percent(100), border_radius: BorderRadius::all(ctx.u(6.0)), ..default() }, BackgroundColor(MINT)));
                        t.spawn((Node { position_type: PositionType::Absolute, left: percent(f * 100.0), top: ctx.u(-12.0), margin: UiRect::left(ctx.u(-18.0)), width: ctx.u(36.0), height: ctx.u(36.0), border_radius: BorderRadius::all(ctx.u(18.0)), ..default() }, BackgroundColor(WHITE)));
                    });
                    v.spawn((Text::new(num), ctx.round(20.0, 600), TextColor(MINT), TextLayout::justify(Justify::Right), Node { min_width: ctx.u(60.0), ..default() }));
                });
                return;
            }
            let on = (f * 12.0).round() as usize;
            b.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(14.0), flex_shrink: 0.0, ..default() }).with_children(|v| {
                v.spawn(Node { column_gap: ctx.u(3.0), ..default() }).with_children(|cells| {
                    for n in 0..12 {
                        cells.spawn((Node { width: ctx.u(11.0), height: ctx.u(14.0), ..default() }, BackgroundColor(if n < on { MINT } else { white(0.18) })));
                    }
                });
                v.spawn((Text::new(num), ctx.round(16.0, 600), TextColor(MINT), TextLayout::justify(Justify::Right), Node { min_width: ctx.u(44.0), ..default() }));
            });
        }
        Kind::Toggle { value, .. } => {
            let k = if ctx.touch { 1.5 } else { 1.0 };
            b.spawn((Node { width: ctx.u(46.0 * k), height: ctx.u(24.0 * k), border_radius: BorderRadius::all(ctx.u(4.0 * k)), flex_shrink: 0.0, ..default() }, BackgroundColor(if *value { MINT } else { white(0.18) }))).with_child((
                Node { position_type: PositionType::Absolute, top: ctx.u(4.0 * k), left: ctx.u(k * if *value { 26.0 } else { 4.0 }), width: ctx.u(16.0 * k), height: ctx.u(16.0 * k), border_radius: BorderRadius::all(ctx.u(2.0 * k)), ..default() },
                BackgroundColor(if *value { WHITE } else { Color::srgb(0.84, 0.86, 0.89) }),
            ));
        }
        Kind::Choice { value, colour, .. } => {
            b.spawn((ChoiceBox, Node { align_items: AlignItems::Center, column_gap: ctx.u(12.0), flex_shrink: 0.0, ..default() })).with_children(|v| {
                arrow(v, "\u{2039}");
                // a colour shows beside its name
                if let Some([r, g, bl]) = colour {
                    v.spawn((Node { width: ctx.u(22.0), height: ctx.u(18.0), border_radius: BorderRadius::all(ctx.u(4.0)), border: UiRect::all(ctx.u(1.5)), ..default() }, BackgroundColor(Color::srgb(*r, *g, *bl)), BorderColor::all(white(0.35))));
                }
                v.spawn((Text::new(value.clone()), ctx.round(if ctx.touch { 22.0 } else { 19.0 }, 600), TextColor(INK)));
                arrow(v, "\u{203a}");
            });
        }
        Kind::Swatch { value, .. } => {
            let col = crate::script::parse_color(value).unwrap_or(Color::WHITE);
            b.spawn((ChoiceBox, Node { align_items: AlignItems::Center, column_gap: ctx.u(12.0), flex_shrink: 0.0, ..default() })).with_children(|v| {
                arrow(v, "\u{2039}");
                v.spawn((Node { width: ctx.u(52.0), height: ctx.u(20.0), border_radius: BorderRadius::all(ctx.u(4.0)), ..default() }, BackgroundColor(col)));
                arrow(v, "\u{203a}");
            });
        }
        Kind::Field { key, value } => {
            // a PIN shows as dots
            let shown = if key.ends_with("pin") { "\u{2022}".repeat(value.chars().count()) } else { value.clone() };
            let tall = key == "fb_body";
            b.spawn((
                Node { padding: UiRect::axes(ctx.u(12.0), ctx.u(6.0)), min_width: ctx.u(if tall { 380.0 } else { 200.0 }), max_width: ctx.u(380.0), min_height: if tall { ctx.u(7.0 * 16.0 * LINE + 14.0) } else { Val::Auto }, border_radius: BorderRadius::all(ctx.u(6.0)), border: UiRect::bottom(ctx.u(2.0)), flex_shrink: 0.0, ..default() },
                BackgroundColor(white(if picked { 0.12 } else { 0.07 })),
                BorderColor::all(if picked { MINT } else { white(0.14) }),
            ))
            .with_children(|f| {
                f.spawn((Text::new(shown), ctx.plain(16.0), TextColor(INK))).with_child((TextSpan::new(if picked { "|" } else { "" }), ctx.plain(16.0), TextColor(MINT)));
            });
        }
        Kind::Go(_, state) => {
            if !state.is_empty() {
                b.spawn((Text::new(state.clone()), ctx.plain(15.0), TextColor(if picked { SOFT } else { FAINT }), TextLayout::no_wrap()));
            }
        }
        Kind::Button(Act::OpenControls | Act::OpenDevices | Act::OpenParents | Act::Market(..)) if ctx.touch => chevron(b, ctx, false, SOFT),
        Kind::Button(Act::OpenControls | Act::OpenDevices | Act::OpenParents | Act::Market(..)) => arrow(b, "\u{203a}"),
        _ => {}
    }
}

/// A button's glyph: a coloured face button, a bumper, or a key.
fn glyph(p: &mut ChildSpawnerCommands, ctx: &Ctx, name: &str) {
    if name.is_empty() {
        return;
    }
    let face = |c: Color, ink: Color| (c, ink);
    match name {
        "A" | "B" | "X" | "Y" => {
            let (bg, ink) = match name {
                "A" => face(Color::srgb(0.36, 0.68, 0.22), WHITE),
                "B" => face(Color::srgb(0.88, 0.27, 0.2), WHITE),
                "X" => face(Color::srgb(0.2, 0.47, 0.86), WHITE),
                _ => face(Color::srgb(0.96, 0.73, 0.14), DARK),
            };
            p.spawn((
                Node { width: ctx.u(24.0), height: ctx.u(24.0), border_radius: BorderRadius::all(ctx.u(12.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, flex_shrink: 0.0, ..default() },
                BackgroundColor(bg),
            ))
            .with_child((Text::new(name), ctx.round(14.0, 700), TextColor(ink)));
        }
        _ => {
            p.spawn((
                Node { padding: UiRect::axes(ctx.u(7.0), ctx.u(2.0)), min_width: ctx.u(24.0), height: ctx.u(22.0), border_radius: BorderRadius::all(ctx.u(5.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, flex_shrink: 0.0, ..default() },
                BackgroundColor(Color::srgba(0.98, 0.96, 0.9, 0.9)),
            ))
            .with_child((Text::new(name), ctx.round(13.0, 600), TextColor(DARK)));
        }
    }
}

/// The prompts along the bottom; each does what it says when clicked.
fn prompt_bar(p: &mut ChildSpawnerCommands, ctx: &Ctx, prompts: &[(MenuPrompt, &str, &str, &str)], left: Option<Val>) {
    if prompts.is_empty() {
        return;
    }
    let mut node = Node { align_items: AlignItems::Center, column_gap: ctx.u(22.0), flex_shrink: 0.0, ..default() };
    if let Some(l) = left {
        node.position_type = PositionType::Absolute;
        node.left = l;
        node.bottom = ctx.u(if ctx.touch { 20.0 } else { PROMPTS_AT });
    } else {
        node.margin = UiRect::top(ctx.u(16.0));
    }
    p.spawn(node).with_children(|bar| {
        for (does, pad, key, label) in prompts {
            if ctx.touch {
                bar.spawn((Interaction::default(), *does, Node { height: ctx.u(FINGER), padding: UiRect::horizontal(ctx.u(24.0)), align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(16.0)), ..default() }, BackgroundColor(white(0.14))))
                    .with_child((Text::new(*label), ctx.round(20.0, 600), TextColor(INK)));
                continue;
            }
            bar.spawn((Interaction::default(), *does, Node { align_items: AlignItems::Center, column_gap: ctx.u(7.0), ..default() })).with_children(|b| {
                for g in (if ctx.pad { *pad } else { *key }).split(' ') {
                    glyph(b, ctx, g);
                }
                b.spawn((Text::new(*label), ctx.round(16.0, 600), TextColor(SOFT), ctx.shadow(1.0, 0.4)));
            });
        }
    });
}

/// Wood and ink for signs and notice boards.
const PLANK: (f32, f32, f32) = (0.71, 0.54, 0.32);
const FRAME: Color = Color::srgb(0.27, 0.17, 0.08);
const SIGN_INK: Color = Color::srgb(0.14, 0.08, 0.035);

/// A tiny steady hash, so every board's planks and grain come out the same.
fn grain(n: u32) -> f32 {
    let x = n.wrapping_mul(2654435761).rotate_left(13).wrapping_mul(40503);
    (x >> 8 & 0xffff) as f32 / 65535.0
}

/// Pixel wood behind a node's contents, stretched to its size (an `ImageNode`
/// on the node itself would size it by the picture).
fn pix(p: &mut ChildSpawnerCommands, image: &Handle<Image>) {
    p.spawn((Node { position_type: PositionType::Absolute, left: px(0), top: px(0), width: percent(100), height: percent(100), ..default() }, ImageNode::new(image.clone())));
}

/// A small pill under a board: Done or Close.
fn board_button(p: &mut ChildSpawnerCommands, ctx: &Ctx, i: usize, label: &str, picked: bool) {
    p.spawn((
        Interaction::default(),
        MenuButton(i),
        Node { padding: UiRect::axes(ctx.u(26.0), ctx.u(if ctx.touch { 15.0 } else { 7.0 })), border: UiRect::all(ctx.u(3.0)), ..default() },
        BorderColor::all(if picked { Color::srgb(0.98, 0.86, 0.52) } else { Color::srgb(0.14, 0.08, 0.03) }),
        BoxShadow(vec![ShadowStyle { color: Color::srgba(0.0, 0.0, 0.0, 0.45), x_offset: ctx.u(3.0), y_offset: ctx.u(3.0), spread_radius: px(0), blur_radius: px(0) }]),
    ))
    .with_children(|b| {
        pix(b, &ctx.fonts.dark_small);
        b.spawn((Text::new(label.to_string()), ctx.round(18.0, 700), TextColor(if picked { Color::srgb(1.0, 0.95, 0.8) } else { Color::srgb(0.85, 0.74, 0.55) })));
    });
}

/// A sign being read or written: the camera is in front of the sign itself
/// (`signview`), so only what's laid over it is drawn here: the lines while
/// they're being typed, which sit where the writing will be, and the buttons.
fn sign_view(commands: &mut Commands, ctx: &Ctx, win: Vec2, m: &Menu, focus: &Focus) {
    let editing = focus.fields.contains_key("sign_edit");
    let mut r = root(commands);
    r.insert(Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, ..default() });
    r.with_children(|root| {
        {
            // the writing's place on the screen: half the width, twice as wide as high, in the middle
            let h = win.x * crate::signview::SHARE / 2.0;
            let lines: Vec<(usize, String)> = if editing {
                m.items.iter().enumerate().filter_map(|(i, it)| if let Kind::Field { value, .. } = &it.kind { Some((i, value.clone())) } else { None }).collect()
            } else {
                (1..=crate::holders::LINES).map(|n| (usize::MAX, focus.fields.get(&format!("sign{n}")).cloned().unwrap_or_default())).collect()
            };
            root.spawn(Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }).with_children(|mid| {
                mid.spawn(Node { width: percent(crate::signview::SHARE * 100.0), aspect_ratio: Some(2.0), flex_direction: FlexDirection::Column, ..default() }).with_children(|face| {
                    face.spawn(Node { height: percent(4.0 / 128.0 * 100.0), flex_shrink: 0.0, ..default() });
                    for (i, value) in lines {
                        let picked = editing && i == m.sel;
                        let size = h * 27.0 / 128.0 / ctx.s;
                        let ink = Color::srgb(0.1, 0.06, 0.03);
                        let mut line = face.spawn((
                            Node { width: percent(100), height: percent(30.5 / 128.0 * 100.0), flex_shrink: 0.0, justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::bottom(ctx.u(2.0)), ..default() },
                            BorderColor::all(if picked { Color::srgba(0.94, 0.86, 0.69, 0.8) } else { Color::NONE }),
                        ));
                        let halo = TextShadow { offset: Vec2::splat(2.0 * ctx.s), color: Color::srgba(0.94, 0.86, 0.69, 0.85) };
                        if editing {
                            line.insert((Interaction::default(), MenuButton(i)));
                        }
                        line.with_child((Text::new(value), ctx.round(size, 600), TextColor(ink), halo, TextLayout::no_wrap()))
                            .with_child((TextSpan::new(if picked { "|" } else { "" }), ctx.round(size, 600), TextColor(Color::srgb(1.0, 0.9, 0.6))));
                    }
                });
            });
        }
        root.spawn(Node { position_type: PositionType::Absolute, left: px(0), bottom: ctx.u(46.0), width: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() }).with_children(|low| {
            for it in m.items.iter() {
                if let Kind::Note = &it.kind {
                    low.spawn((Text::new(it.label.clone()), ctx.plain(16.0), TextColor(WHITE), ctx.shadow(1.0, 0.7), Node { margin: UiRect::bottom(ctx.u(12.0)), ..default() }));
                }
            }
            low.spawn(Node { column_gap: ctx.u(14.0), ..default() }).with_children(|row| {
                for (i, it) in m.items.iter().enumerate() {
                    if matches!(it.kind, Kind::Button(_)) {
                        board_button(row, ctx, i, &it.label, i == m.sel);
                    }
                }
            });
        });
        prompt_bar(root, ctx, &m.prompts, Some(ctx.u(AIR_LEFT)));
    });
}

/// A sign, or a creation's notice board: a board of planks over the world,
/// with the words on its face. A sign's lines are typed straight onto it; a
/// board's choices are notes pinned to it.
fn board(commands: &mut Commands, ctx: &Ctx, m: &Menu, focus: &Focus) {
    let sign = matches!(focus.screen, Screen::Sign(_));
    let mut r = root(commands);
    r.insert((BackgroundColor(slate(0.2)), Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, align_items: AlignItems::Center, padding: UiRect::bottom(ctx.u(90.0)), ..default() }));
    r.with_children(|root| {
        let wide = if sign { 560.0 } else { 780.0 };
        let node = Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            width: px((wide * ctx.s).min(ctx.wide - 60.0 * ctx.s)),
            padding: UiRect::all(ctx.u(15.0)),
            position_type: PositionType::Relative,
            ..default()
        };
        // a frame of dark boards round a face of planks, all square, in whole dots to a texel
        root.spawn((node, super::Panel, bevy::ui::RelativeCursorPosition::default(), BackgroundColor(Color::srgb(0.15, 0.09, 0.04)), BoxShadow(vec![ShadowStyle { color: Color::srgba(0.0, 0.0, 0.0, 0.5), x_offset: ctx.u(8.0), y_offset: ctx.u(8.0), spread_radius: px(0), blur_radius: px(0) }]))).with_children(|frame| {
          pix(frame, &ctx.fonts.dark);
          frame.spawn((
            Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, width: percent(100), padding: UiRect::axes(ctx.u(36.0), ctx.u(if sign { 30.0 } else { 26.0 })), border: UiRect::all(ctx.u(3.0)), ..default() },
            BorderColor::all(Color::srgb(0.16, 0.09, 0.04)),
          )).with_children(|b| {
            pix(b, if sign { &ctx.fonts.planks } else { &ctx.fonts.planks_wide });
            if sign {
                // the four lines, typed where they'll stand; read, they're only the words
                let editing = focus.fields.contains_key("sign_edit");
                let lines: Vec<(usize, String)> = if editing {
                    m.items.iter().enumerate().filter_map(|(i, it)| if let Kind::Field { value, .. } = &it.kind { Some((i, value.clone())) } else { None }).collect()
                } else {
                    (1..=crate::holders::LINES).map(|n| (usize::MAX, focus.fields.get(&format!("sign{n}")).cloned().unwrap_or_default())).collect()
                };
                for (i, value) in lines {
                    let picked = editing && i == m.sel;
                    let mut line = b.spawn((
                        Node { width: percent(100), min_height: ctx.u(60.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::bottom(ctx.u(2.0)), ..default() },
                        BorderColor::all(if picked { Color::srgba(0.14, 0.08, 0.035, 0.45) } else { Color::NONE }),
                    ));
                    if editing {
                        line.insert((Interaction::default(), MenuButton(i)));
                    }
                    line.with_child((Text::new(value), ctx.round(40.0, 700), TextColor(SIGN_INK), TextLayout::no_wrap())).with_child((TextSpan::new(if picked { "|" } else { "" }), ctx.round(40.0, 700), TextColor(Color::srgb(0.55, 0.2, 0.08))));
                }
            } else {
                // the title is painted on a strip, so no seam runs through it
                b.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::axes(ctx.u(30.0), ctx.u(12.0)), margin: UiRect::bottom(ctx.u(18.0)), border: UiRect::all(ctx.u(3.0)), ..default() }, BorderColor::all(Color::srgb(0.14, 0.08, 0.03)))).with_children(|h| {
                    pix(h, &ctx.fonts.dark);
                    if let Some(k) = &m.kicker {
                        h.spawn((Text::new(k.to_uppercase()), ctx.kicker(12.5, 1.4), TextColor(Color::srgb(0.85, 0.7, 0.45)), Node { margin: UiRect::bottom(ctx.u(6.0)), ..default() }));
                    }
                    if !m.title.is_empty() {
                        h.spawn((Text::new(m.title.clone()), ctx.heading(34.0), TextColor(Color::srgb(1.0, 0.93, 0.74)), TextLayout::justify(Justify::Center)));
                    }
                    if let Some(sub) = &m.sub {
                        h.spawn((Text::new(sub.clone()), ctx.plain(17.0), TextColor(Color::srgb(0.95, 0.86, 0.68)), TextLayout::justify(Justify::Center), Node { margin: UiRect::top(ctx.u(6.0)), ..default() }));
                    }
                });
                // each choice is a paper note pinned on, the chosen one lifted
                let choices: Vec<(usize, &Item)> = m.items.iter().enumerate().skip(m.skip).filter(|(_, it)| matches!(it.kind, Kind::Button(_)) && !matches!(it.kind, Kind::Button(Act::Answer(None)))).collect();
                b.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: ctx.u(18.0), padding: UiRect::vertical(ctx.u(6.0)), flex_shrink: 0.0, ..default() }).with_children(|all| {
                  for chunk in choices.chunks(3) {
                    all.spawn(Node { column_gap: ctx.u(22.0), flex_shrink: 0.0, ..default() }).with_children(|notes| {
                    for &(i, it) in chunk {
                        let picked = i == m.sel;
                        let drop = ((grain(i as u32 * 9 + 4) * 3.0).floor() - 1.0) * 5.0 * ctx.s;
                        let tint = 0.94 + 0.08 * grain(i as u32 * 3 + 7);
                        notes.spawn((
                            Interaction::default(),
                            MenuButton(i),
                            Node { width: ctx.u(196.0), min_height: ctx.u(84.0), padding: UiRect::new(ctx.u(14.0), ctx.u(14.0), ctx.u(24.0), ctx.u(14.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(ctx.u(3.0)), ..default() },
                            BorderColor::all(if picked { Color::srgb(0.98, 0.8, 0.35) } else { Color::srgb(0.36, 0.25, 0.13) }),
                            BackgroundColor(if picked { Color::srgb(1.0, 0.97, 0.84) } else { Color::srgb(0.88 * tint, 0.82 * tint, 0.67 * tint) }),
                            UiTransform { translation: Val2::px(0.0, if picked { -10.0 * ctx.s } else { drop }), ..default() },
                            BoxShadow(vec![ShadowStyle { color: Color::srgba(0.0, 0.0, 0.0, if picked { 0.5 } else { 0.32 }), x_offset: ctx.u(if picked { 8.0 } else { 4.0 }), y_offset: ctx.u(if picked { 8.0 } else { 4.0 }), spread_radius: px(0), blur_radius: px(0) }]),
                        ))
                        .with_children(|n| {
                            // the pin
                            n.spawn((Node { position_type: PositionType::Absolute, top: ctx.u(7.0), left: percent(50), margin: UiRect::left(ctx.u(-5.0)), width: ctx.u(10.0), height: ctx.u(10.0), border: UiRect::all(ctx.u(2.0)), ..default() }, BackgroundColor(Color::srgb(0.86, 0.22, 0.16)), BorderColor::all(Color::srgb(0.4, 0.07, 0.05))));
                            n.spawn((Text::new(it.label.clone()), ctx.round(18.0, 600), TextColor(Color::srgb(0.17, 0.1, 0.05)), TextLayout::justify(Justify::Center)));
                        });
                    }
                });
                  }
                });
            }
          });
        });
        // what's left of the menu sits under the board
        for it in m.items.iter() {
            if let Kind::Note = &it.kind {
                if sign && !it.label.is_empty() {
                    root.spawn((Text::new(it.label.clone()), ctx.plain(15.0), TextColor(Color::srgb(0.96, 0.9, 0.76)), ctx.shadow(1.0, 0.6), Node { margin: UiRect::top(ctx.u(12.0)), ..default() }));
                }
            }
        }
        root.spawn(Node { column_gap: ctx.u(14.0), margin: UiRect::top(ctx.u(14.0)), ..default() }).with_children(|row| {
            for (i, it) in m.items.iter().enumerate() {
                if matches!(it.kind, Kind::Button(_)) && (sign || matches!(it.kind, Kind::Button(Act::Answer(None)))) {
                    board_button(row, ctx, i, &it.label, i == m.sel);
                }
            }
        });
        prompt_bar(root, ctx, &m.prompts, Some(ctx.u(AIR_LEFT)));
    });
}

/// The sheet: a near-solid card over the softened world.
#[allow(clippy::too_many_arguments)]
fn sheet(commands: &mut Commands, ctx: &Ctx, win: Vec2, m: &Menu, focus: &Focus, pics: &shelves::Pictures, side: Option<Side>, grid: &Grid, cards: &[usize], shelf: Option<&shelves::Shelves>) {
    let (lib, photos, atlas) = (pics.lib, pics.photos, pics.atlas);
    let full = grid.on || side.is_some() || matches!(focus.screen, Screen::Library | Screen::Goals | Screen::Discover(_) | Screen::GamePage(_));
    let mut r = root(commands);
    r.insert((BackgroundColor(slate(0.32)), Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }));
    r.with_children(|root| {
        let mut node = Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::new(ctx.u(30.0), ctx.u(30.0), ctx.u(26.0), ctx.u(22.0)),
            border_radius: BorderRadius::all(ctx.u(22.0)),
            overflow: Overflow::clip(),
            ..default()
        };
        if full {
            node.position_type = PositionType::Absolute;
            node.left = ctx.u(40.0);
            node.right = ctx.u(40.0);
            node.top = ctx.u(24.0);
            node.bottom = ctx.u(24.0);
            node.padding = UiRect::new(ctx.u(30.0), ctx.u(30.0), ctx.u(22.0), ctx.u(18.0));
        } else {
            node.width = px(m.width + 60.0 * ctx.s);
            node.max_height = percent(94);
        }
        root.spawn((node, super::Panel, bevy::ui::RelativeCursorPosition::default(), BackgroundColor(slate(0.965)), BoxShadow(vec![ShadowStyle { color: Color::srgba(0.0, 0.0, 0.0, 0.45), x_offset: px(0), y_offset: ctx.u(20.0), spread_radius: px(0), blur_radius: ctx.u(60.0) }]))).with_children(|sh| {
            if focus.screen == Screen::Goals {
                web(sh, ctx, m, focus, win);
            } else if focus.screen == Screen::Library {
                creations(sh, ctx, m, focus, lib, photos, grid, cards, atlas);
            } else if let Some(shelf) = shelf {
                shelves::page(sh, ctx, m, focus, shelf, pics);
            } else if let Screen::GamePage(key) = &focus.screen {
                shelves::thing(sh, ctx, m, focus, key, pics);
            } else if focus.screen == Screen::Blocks {
                block_sheet(sh, ctx, m, lib, grid, cards, atlas);
            } else if focus.screen == Screen::Guide {
                guide_sheet(sh, ctx, m, focus, grid, cards, atlas);
            } else if focus.screen == Screen::Backpack {
                backpack(sh, ctx, m, focus, atlas);
            } else if focus.screen == Screen::Chest {
                chest(sh, ctx, m, focus, atlas);
            } else if let Some(side) = side {
                inside(sh, ctx, m, side, focus.scroll);
            } else {
                sh.spawn(Node { flex_direction: FlexDirection::Column, margin: UiRect::bottom(ctx.u(16.0)), flex_shrink: 0.0, ..default() }).with_children(|h| head(h, ctx, m, false, SHEET_TITLE));
                // the friends' market's kinds, across the top as the maker's pages are
                if let (Some((pages, on)), Screen::FriendsMade | Screen::Friends) = (m.pages, &focus.screen) {
                    sh.spawn(Node { margin: UiRect::bottom(ctx.u(ACROSS_GAP)), flex_shrink: 0.0, ..default() }).with_children(|t| tabs_across(t, ctx, pages, on));
                }
                sh.spawn(Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(row_gap(m.rows)), padding: UiRect::left(ctx.u(if ctx.touch { 26.0 } else { 4.0 })), flex_shrink: 1.0, min_height: ctx.least(), overflow: Overflow::clip(), ..default() }).with_children(|l| {
                    // the market's QR code beside what it's for
                    if let Some(q) = m.items.iter().position(|i| i.kind == Kind::Qr) {
                        let beside = qr_beside(m.items, q);
                        l.spawn(Node { column_gap: ctx.u(26.0), align_items: AlignItems::Center, margin: UiRect::bottom(ctx.u(14.0)), flex_shrink: 0.0, ..default() }).with_children(|w| {
                            item(w, ctx, q, &m.items[q], false, m.rows, false);
                            w.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_shrink: 1.0, row_gap: ctx.u(8.0), ..default() }).with_children(|t| {
                                t.spawn((Text::new("ON A PHONE"), ctx.kicker(12.5, 1.4), TextColor(MINT)));
                                if let Some(n) = m.items.get(q + 1).filter(|i| i.kind == Kind::Note) {
                                    t.spawn((Text::new(n.label.clone()), ctx.plain(16.0), TextColor(SOFT)));
                                }
                                // a world's code, and where friends type it, go here too
                                for n in q + 2..q + beside {
                                    item(t, ctx, n, &m.items[n], false, m.rows, false);
                                }
                            });
                        });
                        let rest = Menu { first: (q + beside).max(m.first), skip: (q + beside).max(m.skip), ..clone_menu(m) };
                        list(l, ctx, &rest);
                    } else {
                        list(l, ctx, m);
                    }
                });
            }
            prompt_bar(sh, ctx, &m.prompts, None);
        });
    });
}

/// The part of the Goals sheet the web is seen through.
#[derive(Component)]
pub struct WebView;

/// The Goals sheet: the tabs, the web, and what's said of the goal chosen.
fn web(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, win: Vec2) {
    sh.spawn(Node { flex_direction: FlexDirection::Column, margin: UiRect::bottom(ctx.u(10.0)), flex_shrink: 0.0, row_gap: ctx.u(8.0), ..default() }).with_children(|h| {
        head(h, ctx, m, false, SHEET_TITLE);
        if let Some((pages, on)) = m.pages {
            tabs_across(h, ctx, pages, on);
        }
    });
    // about how much of it shows, to keep the edges of the web at the edges
    let view = Vec2::new(win.x / ctx.s - 140.0, win.y / ctx.s - 330.0).max(PITCH);
    let middle = goalweb::middle(m.items, focus.goals_at, view, focus.goals_pan);
    let at = |n: &goalweb::Node| Vec2::new(n.col as f32, n.row as f32) * PITCH - middle + view / 2.0;
    sh.spawn((WebView, Node { position_type: PositionType::Relative, flex_grow: 1.0, flex_shrink: 1.0, flex_basis: px(0), min_height: px(0), overflow: Overflow::clip(), ..default() })).with_children(|w| {
        let line = |w: &mut ChildSpawnerCommands, a: Vec2, b: Vec2, lit: bool| {
            let (lo, hi) = (a.min(b), a.max(b));
            let size = (hi - lo).max(Vec2::splat(3.0));
            w.spawn((Node { position_type: PositionType::Absolute, left: ctx.u(lo.x), top: ctx.u(lo.y), width: ctx.u(size.x), height: ctx.u(size.y), ..default() }, BackgroundColor(if lit { mint(0.8) } else { white(0.2) })));
        };
        for item in m.items {
            let Kind::Node(n) = &item.kind else { continue };
            let Some(Kind::Node(from)) = n.from.and_then(|f| m.items.get(f)).map(|i| &i.kind) else { continue };
            let (a, b) = (at(from) + Vec2::new(NODE.x / 2.0, 0.0), at(n) - Vec2::new(NODE.x / 2.0, 0.0));
            let bend = a.x + (PITCH.x - NODE.x) / 2.0;
            let lit = n.state == State::Done;
            line(w, a, Vec2::new(bend, a.y), lit);
            line(w, Vec2::new(bend, a.y), Vec2::new(bend, b.y), lit);
            line(w, Vec2::new(bend, b.y), b, lit);
        }
        for (i, item) in m.items.iter().enumerate() {
            let Kind::Node(n) = &item.kind else { continue };
            let p = at(n) - NODE / 2.0;
            // only what's about in view is made
            if p.x > view.x + NODE.x * 2.0 || p.y > view.y + NODE.y * 4.0 || p.x < -NODE.x * 2.0 || p.y < -NODE.y * 4.0 {
                continue;
            }
            let picked = i == m.sel;
            let (back, edge, ink) = match n.state {
                State::Hub => (Color::NONE, Color::NONE, MINT),
                State::Done => (mint(0.3), mint(0.9), INK),
                State::Open => (white(0.09), white(0.55), INK),
                State::Locked => (white(0.03), white(0.15), FAINT),
            };
            let mut e = w.spawn((
                Node { position_type: PositionType::Absolute, left: ctx.u(p.x), top: ctx.u(p.y), width: ctx.u(NODE.x), height: ctx.u(NODE.y), padding: UiRect::horizontal(ctx.u(8.0)), border: UiRect::all(ctx.u(if picked { 4.0 } else { 2.0 })), border_radius: BorderRadius::all(ctx.u(10.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, overflow: Overflow::clip(), ..default() },
                BackgroundColor(if picked { white(0.18) } else { back }),
                BorderColor::all(if picked { INK } else { edge }),
            ));
            if n.state != State::Hub {
                e.insert((Interaction::default(), MenuButton(i)));
            }
            e.with_child((Text::new(item.label.clone()), ctx.round(if n.state == State::Hub { 17.0 } else { 15.0 }, 600), TextColor(ink), TextLayout::justify(Justify::Center)));
        }
    });
    let chosen = m.items.get(m.sel);
    sh.spawn(Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, min_height: ctx.u(58.0), margin: UiRect::top(ctx.u(10.0)), row_gap: ctx.u(4.0), ..default() }).with_children(|d| {
        if let Some((title, Kind::Node(n))) = chosen.map(|i| (&i.label, &i.kind)) {
            d.spawn((Text::new(title.clone()), ctx.round(20.0, 600), TextColor(INK)));
            d.spawn((Text::new(n.text.clone()), ctx.plain(15.0), TextColor(SOFT)));
        }
    });
    // Back, at the end of the items
    let back = m.items.len() - 1;
    if m.back.is_some() {
        return;
    }
    sh.spawn(Node { flex_shrink: 0.0, width: ctx.u(220.0), ..default() }).with_children(|b| item(b, ctx, back, &m.items[back], m.sel == back, m.rows, false));
}

/// How many items from a QR code on are drawn beside it: the code, the note
/// on what it's for, and a code shown big with its note when there's one.
fn qr_beside(items: &[Item], q: usize) -> usize {
    let note = |n: usize| items.get(n).is_some_and(|i| i.kind == Kind::Note);
    let mut k = 1 + note(q + 1) as usize;
    if items.get(q + k).is_some_and(|i| i.kind == Kind::Big) {
        k += 1 + note(q + k + 1) as usize;
    }
    k
}

fn clone_menu<'a>(m: &Menu<'a>) -> Menu<'a> {
    Menu { title: m.title.clone(), items: m.items, skip: m.skip, first: m.first, end: m.end, sel: m.sel, kicker: m.kicker.clone(), sub: m.sub.clone(), rows: m.rows, width: m.width, pages: m.pages, prompts: m.prompts.clone(), back: m.back, under: m.under, y: m.y }
}

/// How many of the type checker's hints Look inside shows.
const HINTS_SHOWN: usize = 5;

/// Look inside: what it is and what you can do on the left, its code on the right.
fn inside(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, side: Side, scroll: i32) {
    sh.spawn(Node { column_gap: ctx.u(28.0), flex_grow: 1.0, min_height: px(0), ..default() }).with_children(|body| {
        body.spawn(Node { flex_direction: FlexDirection::Column, width: px(m.width), flex_shrink: 0.0, ..default() }).with_children(|left| {
            left.spawn(Node { flex_direction: FlexDirection::Column, margin: UiRect::bottom(ctx.u(14.0)), flex_shrink: 0.0, ..default() }).with_children(|h| head(h, ctx, m, false, SHEET_TITLE));
            left.spawn(Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(row_gap(m.rows)), padding: UiRect::left(ctx.u(if ctx.touch { 26.0 } else { 4.0 })), min_height: ctx.least(), ..default() }).with_children(|l| list(l, ctx, m));
        });
        body.spawn((
            Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, min_width: px(0), padding: UiRect::all(ctx.u(20.0)), row_gap: ctx.u(6.0), border_radius: BorderRadius::all(ctx.u(14.0)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.28)),
        ))
        .with_children(|p| {
            p.spawn((Text::new(format!("{}  \u{b7}  loaded in {:.0} ms  \u{b7}  wheel or LB and RB to scroll", side.file, side.ms)), ctx.plain(13.0), TextColor(FAINT)));
            if let Some(b) = side.budget {
                p.spawn((Text::new(cap(&b)), ctx.plain(13.0), TextColor(FAINT)));
            }
            let lines: Vec<&str> = side.src.lines().collect();
            let start = (scroll as usize).min(lines.len().saturating_sub(1));
            let shown: String = lines.iter().enumerate().skip(start).take(34).map(|(n, l)| format!("{:>3}  {}\n", n + 1, l.replace('\t', "    "))).collect();
            p.spawn((CodeView, Text::new(shown), ctx.mono(15.0), TextColor(Color::srgb(0.85, 0.9, 0.86)), TextLayout::no_wrap(), Node { flex_shrink: 1.0, overflow: Overflow::clip(), ..default() }));
            if let Some(e) = side.err {
                p.spawn((Text::new(format!("Problem: {e}")), ctx.plain(15.0), TextColor(RED)));
            }
            if !side.hints.is_empty() {
                let more = side.hints.len().saturating_sub(HINTS_SHOWN);
                let mut text = format!("The type checker spotted\n{}", side.hints.iter().take(HINTS_SHOWN).cloned().collect::<Vec<_>>().join("\n"));
                if more > 0 {
                    text += &format!("\nand {more} more");
                }
                p.spawn((Text::new(text), ctx.plain(14.0), TextColor(GOLD)));
            }
            if !side.log.is_empty() {
                p.spawn((Text::new(format!("Log\n{}", side.log.join("\n"))), ctx.mono(13.0), TextColor(SOFT)));
            }
        });
    });
}

/// The Creations sheet: shelves across the top, cards with pictures, and
/// the chosen one's details beside them.
#[allow(clippy::too_many_arguments)]
fn creations(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, lib: &Library, photos: &crate::photos::Photos, grid: &Grid, cards: &[usize], atlas: Option<&BlockAtlas>) {
    sh.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, column_gap: ctx.u(20.0), flex_shrink: 0.0, ..default() }).with_children(|top| {
        titled(top, ctx, m, 36.0);
        if let Some((pages, on)) = m.pages {
            tabs_across(top, ctx, pages, on);
        }
    });
    let chosen = match m.items.get(m.sel).map(|i| &i.kind) {
        Some(Kind::Card(Act::Inside(id))) => lib.list.get(id),
        _ => None,
    };
    sh.spawn(Node { column_gap: ctx.u(24.0), flex_grow: 1.0, min_height: px(0), margin: UiRect::top(ctx.u(16.0)), ..default() }).with_children(|body| {
        body.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, min_width: px(0), row_gap: ctx.u(12.0), ..default() }).with_children(|left| {
            for it in m.items.iter().filter(|i| i.kind == Kind::Note) {
                // this week's jam, or why a shelf is empty
                left.spawn((Node { padding: UiRect::axes(ctx.u(14.0), ctx.u(10.0)), border_radius: BorderRadius::all(ctx.u(10.0)), flex_shrink: 0.0, ..default() }, BackgroundColor(Color::srgba(1.0, 0.77, 0.36, 0.12))))
                    .with_child((Text::new(it.label.clone()), ctx.plain(14.5), TextColor(SOFT)));
            }
            left.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(grid.cols as u16, 1.0), column_gap: ctx.u(14.0), row_gap: ctx.u(14.0), padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), ..default() }).with_children(|g| {
                for k in m.first..m.end {
                    let Some(&n) = cards.get(k) else { continue };
                    if let Kind::Card(Act::OpenMyMade(_)) = &m.items[n].kind {
                        cloud_card(g, ctx, n, &m.items[n].label, n == m.sel);
                        continue;
                    }
                    let Kind::Card(Act::Inside(id)) = &m.items[n].kind else { continue };
                    let Some(c) = lib.list.get(id) else { continue };
                    card(g, ctx, n, c, n == m.sel, lib.running.contains(id), photos.get(id), made_icon(atlas, c));
                }
            });
            let more = (m.first > 0, m.end < cards.len());
            if more.0 || more.1 {
                let rows = cards.len().div_ceil(grid.cols);
                left.spawn((Text::new(format!("Row {} of {}", m.first / grid.cols + 1, rows.max(1))), ctx.plain(12.0), TextColor(FAINT)));
            }
        });
        // making and finding more above the chosen creation's page, so the cards keep their room
        let buttons: Vec<usize> = (0..m.items.len()).filter(|&n| matches!(m.items[n].kind, Kind::Button(_))).collect();
        if !buttons.is_empty() || chosen.is_some() {
            body.spawn(Node { flex_direction: FlexDirection::Column, width: ctx.u(Grid::DETAIL), flex_shrink: 0.0, row_gap: ctx.u(10.0), ..default() }).with_children(|right| {
                for n in buttons {
                    item(right, ctx, n, &m.items[n], n == m.sel, m.rows, false);
                }
                if let Some(c) = chosen {
                    detail(right, ctx, c, lib.running.contains(&c.id), photos.get(&c.id), made_icon(atlas, c));
                }
            });
        }
    });
    let _ = focus;
}

/// The Blocks sheet: pages across the top, every block as its picture, and
/// the chosen one's name and what it is beside them.
fn block_sheet(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, lib: &Library, grid: &Grid, tiles: &[usize], atlas: Option<&BlockAtlas>) {
    let icon = |t: crate::items::Thing| atlas.and_then(|a| a.thing_icon(t));
    sh.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, column_gap: ctx.u(20.0), flex_shrink: 0.0, ..default() }).with_children(|top| {
        titled(top, ctx, m, 36.0);
        if let Some((pages, on)) = m.pages {
            tabs_across(top, ctx, pages, on);
        }
    });
    sh.spawn(Node { column_gap: ctx.u(24.0), flex_grow: 1.0, min_height: px(0), margin: UiRect::top(ctx.u(16.0)), ..default() }).with_children(|body| {
        body.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, min_width: px(0), row_gap: ctx.u(10.0), ..default() }).with_children(|left| {
            // the item guide, as a line of its own above the squares
            if let Some(n) = m.items.iter().position(|it| it.kind == Kind::Button(Act::OpenGuide)) {
                let rows = tiles.len().div_ceil(grid.cols);
                let more = m.first > 0 || m.end < tiles.len();
                left.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, column_gap: ctx.u(12.0), ..default() }).with_children(|b| {
                    item(b, ctx, n, &m.items[n], n == m.sel, m.rows, false);
                    // the search, beside it, so the squares keep their room
                    if m.items.iter().any(|it| matches!(it.kind, Kind::Field { .. })) {
                        b.spawn(Node { flex_grow: 1.0, justify_content: JustifyContent::Center, min_width: px(0), ..default() }).with_children(|mid| search_row(mid, ctx, m, "type to find"));
                    }
                    if more {
                        b.spawn((Text::new(format!("Row {} of {}", m.first / grid.cols + 1, rows.max(1))), ctx.plain(12.0), TextColor(FAINT)));
                    }
                });
            }
            for it in m.items.iter().filter(|i| i.kind == Kind::Note) {
                left.spawn((Node { padding: UiRect::axes(ctx.u(14.0), ctx.u(10.0)), border_radius: BorderRadius::all(ctx.u(10.0)), flex_shrink: 0.0, ..default() }, BackgroundColor(Color::srgba(1.0, 0.77, 0.36, 0.12))))
                    .with_child((Text::new(it.label.clone()), ctx.plain(14.5), TextColor(SOFT)));
            }
            left.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(grid.cols as u16, 1.0), column_gap: ctx.u(10.0), row_gap: ctx.u(10.0), padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), ..default() }).with_children(|g| {
                for k in m.first..m.end {
                    let Some(&n) = tiles.get(k) else { continue };
                    let Kind::Tile(id) = m.items[n].kind else { continue };
                    let picked = n == m.sel;
                    let mut e = g.spawn((
                        Interaction::default(),
                        MenuButton(n),
                        Node { aspect_ratio: Some(1.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(12.0)), min_width: px(0), ..default() },
                        BackgroundColor(white(if picked { 0.12 } else { 0.05 })),
                    ));
                    if picked {
                        e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(18.0) }])));
                    }
                    if let Some(h) = icon(id) {
                        e.with_child((ImageNode::new(h), Node { width: percent(66), height: percent(66), ..default() }));
                    }
                }
            });
            if tiles.is_empty() {
                left.spawn((Text::new("Nothing has that in its name."), ctx.plain(15.0), TextColor(SOFT)));
            }
        });
        // the panel beside the squares stays while the search or a button is
        // chosen, showing the first square in view, so the squares never
        // jump to a bigger size when the search is clicked
        let tile_at = |n: usize| match m.items.get(n).map(|i| &i.kind) {
            Some(Kind::Tile(id)) => Some(*id),
            _ => None,
        };
        let Some(id) = tile_at(m.sel).or_else(|| tiles.get(m.first).and_then(|&n| tile_at(n))) else {
            // nothing matches the search: the panel, empty, keeps its room
            body.spawn((
                Node { width: ctx.u(Grid::DETAIL), flex_shrink: 0.0, border_radius: BorderRadius::all(ctx.u(16.0)), ..default() },
                BackgroundColor(white(0.05)),
            ));
            return;
        };
        let block = crate::items::block(id);
        let from = block
            .and_then(|b| crate::made::table().into_iter().find(|e| e.id == b))
            .map(|e| lib.list.get(&e.creation).map(|c| c.manifest.name.clone()).unwrap_or(e.creation))
            .or_else(|| (id >= crate::items::FIRST_MADE_ITEM).then(|| "a creation".to_string()));
        let mut facts = vec![];
        if let Some(b) = block.map(blocks::block) {
            if b.light {
                facts.push("Gives light");
            }
            facts.push(match b.shape {
                blocks::Shape::Cross => "A plant",
                blocks::Shape::Water => "Flows",
                blocks::Shape::Cutout => "See-through",
                blocks::Shape::Model if !b.solid => "Walk through it",
                blocks::Shape::Model => "Smaller than a block",
                _ => "A full block",
            });
            if b.hardness == 0.0 {
                facts.push("Breaks at once");
            }
        } else {
            facts.push("Hold it to use it");
            if crate::items::stack(id) > 1 {
                facts.push("Stacks");
            }
        }
        body.spawn((
            Node { flex_direction: FlexDirection::Column, width: ctx.u(Grid::DETAIL), flex_shrink: 0.0, padding: UiRect::all(ctx.u(18.0)), row_gap: ctx.u(10.0), border_radius: BorderRadius::all(ctx.u(16.0)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(white(0.05)),
        ))
        .with_children(|d| {
            d.spawn((Node { width: percent(100), aspect_ratio: Some(1.6), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(12.0)), flex_shrink: 0.0, ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25))))
                .with_children(|pic| {
                    if let Some(h) = icon(id) {
                        pic.spawn((ImageNode::new(h), Node { height: percent(70), aspect_ratio: Some(1.0), ..default() }));
                    }
                });
            let whose = match &from {
                Some(c) => format!("From {c}"),
                None => "Potluck's own".into(),
            };
            d.spawn((Text::new(whose.to_uppercase()), ctx.kicker(12.5, 1.4), TextColor(MINT)));
            d.spawn((Text::new(crate::items::name(id)), ctx.heading(30.0), TextColor(INK)));
            d.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(6.0), row_gap: ctx.u(6.0), ..default() }).with_children(|f| {
                for fact in facts {
                    f.spawn((Node { padding: UiRect::axes(ctx.u(8.0), ctx.u(4.0)), border_radius: BorderRadius::all(ctx.u(6.0)), ..default() }, BackgroundColor(white(0.08)))).with_child((Text::new(fact), ctx.plain(12.0), TextColor(SOFT)));
                }
            });
        });
    });
}

/// The item guide: what makes the thing (or what uses it) on the left, every
/// block and item as a square on the right, and what to search for under
/// them. The squares and the search are the menu's items; the recipes are
/// drawn from the recipe book, each with a + where a table can make it.
/// Whether a found recipe is made on a crafting grid.
fn self_grid(f: &crate::recipes::Found) -> bool {
    crate::recipes::table().iter().any(|e| e.creation == f.creation && e.station == f.station && !e.block.is_empty())
}

fn guide_sheet(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, grid: &Grid, tiles: &[usize], atlas: Option<&BlockAtlas>) {
    use crate::ui::GUIDE_RECIPES;
    let icon = |t: crate::items::Thing| atlas.and_then(|a| a.thing_icon(t));
    let by_name = |n: &str| crate::items::by_name(n);
    sh.spawn(Node { align_items: AlignItems::Center, flex_shrink: 0.0, ..default() }).with_children(|top| {
        titled(top, ctx, m, 36.0);
    });
    sh.spawn(Node { column_gap: ctx.u(24.0), flex_grow: 1.0, min_height: px(0), margin: UiRect::top(ctx.u(16.0)), ..default() }).with_children(|body| {
        // the recipes
        let all = crate::ui::guide_recipes(focus);
        let first = focus.guide_page * GUIDE_RECIPES;
        let pages = all.len().div_ceil(GUIDE_RECIPES).max(1);
        body.spawn((
            Node { flex_direction: FlexDirection::Column, width: ctx.u(Grid::DETAIL), flex_shrink: 0.0, padding: UiRect::all(ctx.u(14.0)), row_gap: ctx.u(8.0), border_radius: BorderRadius::all(ctx.u(16.0)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(white(0.05)),
        ))
        .with_children(|d| {
            let Some((thing, used)) = focus.guide else {
                let hint = if ctx.pad { "Choose something on the right to see what makes it. Press X to see what it makes instead." } else { "Choose something on the right to see what makes it. X, F or a right click shows what it makes instead." };
                d.spawn((Text::new(hint), ctx.plain(14.0), TextColor(SOFT)));
                return;
            };
            d.spawn((Text::new(if used { "USED IN" } else { "MADE BY" }), ctx.kicker(12.5, 1.4), TextColor(MINT)));
            d.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(8.0), ..default() }).with_children(|h| {
                if let Some(i) = icon(thing) {
                    h.spawn((ImageNode::new(i), Node { width: ctx.u(30.0), height: ctx.u(30.0), ..default() }));
                }
                h.spawn((Text::new(crate::items::name(thing)), ctx.heading(24.0), TextColor(INK)));
            });
            if all.is_empty() {
                let (made, usedin) = crate::recipes::is_in_book(crate::items::name(thing));
                let says = match (used, made, usedin) {
                    (false, _, true) => "Nothing makes it: it's found, dug or grown. Use X to see what it goes into.",
                    (true, true, _) => "Nothing uses it up. Choose it again to see what makes it.",
                    _ => "No recipe makes it, and none uses it: it's found, dug or grown.",
                };
                d.spawn((Text::new(says), ctx.plain(14.0), TextColor(SOFT)));
                return;
            }
            for (k, f) in all.iter().enumerate().skip(first).take(GUIDE_RECIPES) {
                let _ = k;
                d.spawn((Node { flex_direction: FlexDirection::Column, padding: UiRect::all(ctx.u(8.0)), row_gap: ctx.u(5.0), border_radius: BorderRadius::all(ctx.u(10.0)), flex_shrink: 0.0, ..default() }, BackgroundColor(white(0.05)))).with_children(|c| {
                    c.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(5.0), flex_wrap: FlexWrap::Wrap, row_gap: ctx.u(4.0), ..default() }).with_children(|r| {
                        // what it takes, then what it makes
                        let one = |r: &mut ChildSpawnerCommands, name: &str, n: u32| {
                            r.spawn((Node { align_items: AlignItems::Center, column_gap: ctx.u(2.0), padding: UiRect::axes(ctx.u(5.0), ctx.u(3.0)), border_radius: BorderRadius::all(ctx.u(6.0)), ..default() }, BackgroundColor(white(0.07)))).with_children(|e| {
                                if let Some(i) = by_name(name).and_then(icon) {
                                    e.spawn((ImageNode::new(i), Node { width: ctx.u(22.0), height: ctx.u(22.0), ..default() }));
                                }
                                if n > 1 {
                                    e.spawn((Text::new(format!("\u{00d7}{n}")), ctx.round(13.0, 700), TextColor(INK)));
                                }
                            });
                        };
                        if f.row.shape.is_empty() {
                            for (w, n) in &f.row.want {
                                one(r, w, *n);
                            }
                        } else {
                            // laid out as it is on the grid, a square for each
                            let w = f.row.shape.first().map_or(1, |l| l.len()).max(1);
                            r.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::auto(w as u16), column_gap: ctx.u(2.0), row_gap: ctx.u(2.0), ..default() }).with_children(|g| {
                                for name in f.row.shape.iter().flatten() {
                                    let mut e = g.spawn((Node { width: ctx.u(24.0), height: ctx.u(24.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(4.0)), ..default() }, BackgroundColor(white(if name.is_empty() { 0.03 } else { 0.1 }))));
                                    if let Some(i) = by_name(name).and_then(icon) {
                                        e.with_child((ImageNode::new(i), Node { width: ctx.u(20.0), height: ctx.u(20.0), ..default() }));
                                    }
                                }
                            });
                        }
                        r.spawn((Text::new("\u{203a}"), ctx.round(20.0, 700), TextColor(MINT)));
                        one(r, &f.row.give, f.row.n);
                    });
                    let names: Vec<String> = f.row.want.iter().map(|(w, n)| if *n > 1 { format!("{n} {w}") } else { w.clone() }).collect();
                    c.spawn((Text::new(format!("{} {} from {}", f.row.n, f.row.give, names.join(", "))), ctx.plain(12.0), TextColor(SOFT)));
                    let layout = if f.row.shape.is_empty() { if self_grid(f) { ", any layout" } else { "" } } else { ", as laid out" };
                    let at = if f.row.note.is_empty() { format!("{}{layout}", f.station) } else { format!("{}{layout}, {}", f.station, f.row.note) };
                    c.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|b| {
                        b.spawn((Text::new(at), ctx.plain(12.0), TextColor(FAINT)));
                        // + makes it, at a table
                        let plus = m.items.iter().position(|it| matches!(&it.kind, Kind::Chip(Act::UseRecipe(c, s, i)) if *c == f.creation && *s == f.station && *i == f.index));
                        if let Some(n) = plus {
                            let picked = n == m.sel;
                            let mut e = b.spawn((
                                Interaction::default(),
                                MenuButton(n),
                                Node { width: ctx.u(30.0), height: ctx.u(26.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(8.0)), ..default() },
                                BackgroundColor(mint(if picked { 0.5 } else { 0.28 })),
                            ));
                            if picked {
                                e.insert(Outline::new(ctx.u(2.0), px(0), MINT));
                            }
                            e.with_child((Text::new("+"), ctx.round(18.0, 800), TextColor(INK)));
                        }
                    });
                });
            }
            if pages > 1 {
                if let Some(n) = m.items.iter().position(|it| it.kind == Kind::Button(Act::GuideMore)) {
                    let picked = n == m.sel;
                    let mut e = d.spawn((
                        Interaction::default(),
                        MenuButton(n),
                        Node { padding: UiRect::axes(ctx.u(12.0), ctx.u(6.0)), align_self: AlignSelf::FlexStart, border_radius: BorderRadius::all(ctx.u(8.0)), flex_shrink: 0.0, ..default() },
                        BackgroundColor(white(if picked { 0.14 } else { 0.07 })),
                    ));
                    if picked {
                        e.insert(Outline::new(ctx.u(2.0), px(0), MINT));
                    }
                    e.with_child((Text::new(format!("More recipes ({} of {pages})", focus.guide_page + 1)), ctx.plain(13.0), TextColor(INK)));
                }
            }
            // (by touch a full page of them has no room left for it)
            if all.iter().any(|f| f.station == crate::recipes::TABLE) && !(ctx.touch && all.len() >= GUIDE_RECIPES) {
                d.spawn((Text::new(if focus.near_table { "+ makes it from what you carry and what's in chests near you." } else { "At a table, + makes it." }), ctx.plain(12.0), TextColor(FAINT)));
            }
        });
        // every thing, and the search under them
        body.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, min_width: px(0), row_gap: ctx.u(10.0), ..default() }).with_children(|right| {
            right.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(grid.cols as u16, 1.0), column_gap: ctx.u(10.0), row_gap: ctx.u(10.0), padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), ..default() }).with_children(|g| {
                for k in m.first..m.end {
                    let Some(&n) = tiles.get(k) else { continue };
                    let Kind::Tile(id) = m.items[n].kind else { continue };
                    let picked = n == m.sel;
                    let shown = focus.guide.is_some_and(|(t, _)| t == id);
                    let mut e = g.spawn((
                        Interaction::default(),
                        MenuButton(n),
                        Node { aspect_ratio: Some(1.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(12.0)), min_width: px(0), ..default() },
                        BackgroundColor(white(if picked { 0.12 } else if shown { 0.09 } else { 0.05 })),
                    ));
                    if picked {
                        e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(18.0) }])));
                    } else if shown {
                        e.insert(Outline::new(ctx.u(2.0), px(0), amber(0.8)));
                    }
                    if let Some(h) = icon(id) {
                        e.with_child((ImageNode::new(h), Node { width: percent(66), height: percent(66), ..default() }));
                    }
                }
            });
            if tiles.is_empty() {
                right.spawn((Text::new("Nothing has that in its name."), ctx.plain(15.0), TextColor(SOFT)));
            }
            search_row(right, ctx, m, "type to find");
        });
    });
}

/// The search field of an item list, in the middle at the bottom: the
/// menu's `Field` item, drawn big, with a word on what to type.
fn search_row(right: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, hint: &str) {
    let Some(n) = m.items.iter().position(|it| matches!(it.kind, Kind::Field { .. })) else { return };
    let Kind::Field { value, .. } = &m.items[n].kind else { return };
    let picked = n == m.sel;
    right.spawn(Node { width: percent(100), justify_content: JustifyContent::Center, margin: UiRect::top(Val::Auto), flex_shrink: 0.0, ..default() }).with_children(|row| {
        let mut e = row.spawn((
            Interaction::default(),
            MenuButton(n),
            Node { width: percent(60), min_width: ctx.u(220.0), padding: UiRect::axes(ctx.u(16.0), ctx.u(if ctx.touch { 17.0 } else { 9.0 })), align_items: AlignItems::Center, column_gap: ctx.u(8.0), border_radius: BorderRadius::all(ctx.u(14.0)), ..default() },
            BackgroundColor(white(if picked { 0.14 } else { 0.07 })),
        ));
        if picked {
            e.insert((Outline::new(ctx.u(2.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.3), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(14.0) }])));
        }
        e.with_children(|f| {
            f.spawn((Text::new("SEARCH"), ctx.kicker(12.0, 1.4), TextColor(MINT)));
            let (text, colour) = if value.is_empty() { (if picked { "|".to_string() } else { hint.to_string() }, FAINT) } else { (format!("{value}{}", if picked { "|" } else { "" }), INK) };
            f.spawn((Text::new(text), ctx.plain(16.0), TextColor(colour)));
        });
    });
}

/// The backpack: its 27 slots in three rows, then the hotbar's nine, and the
/// chosen slot's thing beside them. A slot on its way somewhere else is
/// marked in amber until it's put down.
fn backpack(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, atlas: Option<&BlockAtlas>) {
    use crate::items::{self, HOTBAR, POCKETS};
    let find = crate::ui::Search::new(focus.fields.get("pack_search").map(String::as_str).unwrap_or(""));
    let icon = |t: items::Thing| atlas.and_then(|a| a.thing_icon(t));
    let dragged: Vec<crate::ui::Spot> = focus.drag.as_ref().map(|d| d.spots.clone()).unwrap_or_default();
    // what's laid in the crafting grid isn't shown as still in the slots
    let shown = focus.shown();
    // in survival the equipment stands to the left of the pack
    let page = m.items.iter().any(|it| matches!(it.kind, Kind::Gear(_)));
    let size = focus.craft_size as usize;
    // the equipment squares come first in the menu's items, then the grid's
    let lead = if page { 5 } else { 0 };
    let matches = if size > 0 { focus.grid_matches() } else { vec![] };
    let made = matches.get(focus.grid_pick % matches.len().max(1)).and_then(|mt| items::by_name(&mt.row.give).map(|t| (t, mt.row.n)));
    // a square of the crafting grid, or what it makes (bigger)
    let tile = |g: &mut ChildSpawnerCommands, n: usize, what: Option<(items::Thing, u32)>, big: bool| {
        let picked = n == m.sel;
        let side = ctx.u(if big { 68.0 } else if size == 3 { 50.0 } else { 56.0 });
        let mut e = g.spawn((
            Interaction::default(),
            MenuButton(n),
            Node { width: side, height: side, justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(10.0)), flex_shrink: 0.0, ..default() },
            BackgroundColor(if big { mint(0.14) } else { white(if picked { 0.12 } else { 0.07 }) }),
        ));
        if picked {
            e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(16.0) }])));
        }
        let Some((t, count)) = what else { return };
        e.with_children(|sq| {
            if let Some(h) = icon(t) {
                sq.spawn((ImageNode::new(h), Node { width: percent(64), height: percent(64), ..default() }));
            }
            if count > 1 {
                sq.spawn((Text::new(count.to_string()), ctx.round(if big { 18.0 } else { 15.0 }, 700), TextColor(INK), ctx.shadow(1.5, 0.8), Node { position_type: PositionType::Absolute, right: ctx.u(7.0), bottom: ctx.u(3.0), ..default() }));
            }
        });
    };
    // a slot as a square: its thing's picture and how many
    let square = |g: &mut ChildSpawnerCommands, n: usize, i: usize| {
        let slot = shown.0[i];
        if find.on() && (slot.empty() || !find.matches(slot.thing)) {
            return;
        }
        let picked = n == m.sel;
        let lifted = dragged.contains(&crate::ui::Spot::Slot(i));
        let mut e = g.spawn((
            Interaction::default(),
            MenuButton(n),
            Node { aspect_ratio: Some(1.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(10.0)), min_width: px(0), ..default() },
            BackgroundColor(if lifted { amber(0.16) } else { white(if picked { 0.12 } else { 0.05 }) }),
        ));
        if picked {
            e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(16.0) }])));
        } else if lifted {
            e.insert(Outline::new(ctx.u(3.0), px(0), amber(0.9)));
        }
        if slot.empty() {
            return;
        }
        e.with_children(|sq| {
            if let Some(h) = icon(slot.thing) {
                let mut img = ImageNode::new(h);
                if lifted {
                    img.color = Color::srgba(1.0, 1.0, 1.0, 0.45);
                } else if find.on() && !find.matches(slot.thing) {
                    // a search fades what it isn't looking for
                    img.color = Color::srgba(1.0, 1.0, 1.0, 0.15);
                }
                sq.spawn((img, Node { width: percent(64), height: percent(64), ..default() }));
            }
            if items::stack(slot.thing) > 1 {
                sq.spawn((
                    Text::new(slot.count.to_string()),
                    ctx.round(15.0, 700),
                    TextColor(INK),
                    ctx.shadow(1.5, 0.8),
                    Node { position_type: PositionType::Absolute, right: ctx.u(7.0), bottom: ctx.u(3.0), ..default() },
                ));
            }
        });
    };
    sh.spawn(Node { align_items: AlignItems::Center, flex_shrink: 0.0, ..default() }).with_children(|top| {
        titled(top, ctx, m, 36.0);
        // by touch the search has the top's right to itself
        if let Some(n) = m.items.iter().position(|it| matches!(it.kind, Kind::Field { .. })).filter(|_| ctx.touch) {
            top.spawn(Node { margin: UiRect::left(Val::Auto), ..default() }).with_children(|t| item(t, ctx, n, &m.items[n], n == m.sel, m.rows, false));
        }
    });
    // on a squarer screen by touch, what's beside the squares gives way to them
    let narrow = ctx.touch && ctx.wide < 1300.0;
    sh.spawn(Node { column_gap: ctx.u(20.0), flex_grow: 1.0, min_height: px(0), margin: UiRect::top(ctx.u(16.0)), ..default() }).with_children(|body| {
        if page && narrow {
            body.spawn(Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..default() }).with_children(|d| worn_squares(d, ctx, m, focus, atlas));
        } else if page {
            body.spawn((
                Node { flex_direction: FlexDirection::Column, width: ctx.u(236.0), flex_shrink: 0.0, padding: UiRect::all(ctx.u(14.0)), row_gap: ctx.u(8.0), border_radius: BorderRadius::all(ctx.u(16.0)), overflow: Overflow::clip(), ..default() },
                BackgroundColor(white(0.05)),
            ))
            .with_children(|d| equipment(d, ctx, m, focus, atlas));
        }
        // as wide as nine squares of about 76 each, at most
        let each = 76.0;
        let wide = ctx.u(HOTBAR as f32 * each + (HOTBAR as f32 - 1.0) * 8.0);
        body.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, min_width: px(0), max_width: wide, row_gap: ctx.u(8.0), ..default() }).with_children(|left| {
            let base = if size > 0 { size * size + 1 } else { 0 } + lead;
            let grid = |left: &mut ChildSpawnerCommands, range: std::ops::Range<usize>| {
                left.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(HOTBAR as u16, 1.0), column_gap: ctx.u(8.0), row_gap: ctx.u(8.0), padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), flex_shrink: 0.0, ..default() }).with_children(|g| {
                    for n in range {
                        if let Some(Kind::Slot(i)) = m.items.get(n).map(|it| &it.kind) {
                            square(g, n, *i);
                        }
                    }
                });
            };
            // the items are the backpack's 27 slots, then the hotbar's 9
            let back = base + POCKETS - HOTBAR;
            grid(left, base..back);
            left.spawn((Text::new("HOTBAR"), ctx.kicker(12.5, 1.4), TextColor(MINT), Node { margin: UiRect::top(ctx.u(10.0)), ..default() }));
            grid(left, back..base + POCKETS);
            let buttons: Vec<usize> = m.items.iter().enumerate().filter(|(_, it)| matches!(it.kind, Kind::Button(_)) || !ctx.touch && matches!(it.kind, Kind::Field { .. })).map(|(n, _)| n).collect();
            if !buttons.is_empty() {
                left.spawn(Node { margin: UiRect::top(ctx.u(14.0)), flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(10.0), row_gap: ctx.u(6.0), ..default() }).with_children(|b| {
                    for n in buttons {
                        if ctx.touch {
                            // each a button of its own, a row or two of them
                            b.spawn((Interaction::default(), MenuButton(n), Node { padding: UiRect::axes(ctx.u(18.0), ctx.u(13.0)), border_radius: BorderRadius::all(ctx.u(12.0)), ..default() }, BackgroundColor(white(0.12))))
                                .with_child((Text::new(m.items[n].label.clone()), ctx.round(19.0, 600), TextColor(INK), TextLayout::no_wrap()));
                            continue;
                        }
                        item(b, ctx, n, &m.items[n], n == m.sel, m.rows, false);
                    }
                });
            }
        });
        // the chosen slot's thing
        let chosen = match m.items.get(m.sel).map(|it| &it.kind) {
            Some(Kind::Slot(i)) => Some(*i),
            _ => None,
        };
        let square_of = |t: items::Thing, n: u32| items::Slot { thing: t, count: n };
        let slot = chosen.map(|i| shown.0[i]).filter(|s| !s.empty()).or(match m.items.get(m.sel).map(|it| &it.kind) {
            Some(Kind::Cell(k)) => Some(focus.cells[focus.cell_of(*k)]).filter(|c| c.1 > 0).map(|c| square_of(c.0, c.1)),
            Some(Kind::Result) => made.map(|(t, n)| square_of(t, n)),
            _ => None,
        });
        let on_grid = matches!(m.items.get(m.sel).map(|it| &it.kind), Some(Kind::Cell(_) | Kind::Result));
        body.spawn((
            Node { flex_direction: FlexDirection::Column, width: ctx.u(if narrow { 300.0 } else if page { 290.0 } else { Grid::DETAIL }), flex_shrink: 0.0, padding: UiRect::all(ctx.u(18.0)), row_gap: ctx.u(10.0), border_radius: BorderRadius::all(ctx.u(16.0)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(white(0.05)),
        ))
        .with_children(|d| {
            // the crafting grid: its squares, then what they make
            if size > 0 {
                d.spawn((Text::new(if size == 3 { "WORKBENCH" } else { "CRAFTING" }), ctx.kicker(12.5, 1.4), TextColor(MINT)));
                d.spawn(Node { align_items: AlignItems::Center, column_gap: ctx.u(if narrow { 6.0 } else { 14.0 }), flex_shrink: 0.0, ..default() }).with_children(|row| {
                    row.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::auto(size as u16), column_gap: ctx.u(6.0), row_gap: ctx.u(6.0), padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), flex_shrink: 0.0, ..default() }).with_children(|g| {
                        for k in 0..size * size {
                            let (t, count) = focus.cells[focus.cell_of(k)];
                            tile(g, lead + k, (count > 0).then_some((t, count)), false);
                        }
                    });
                    // an arrow, as a bar with a head, since the fonts have none
                    row.spawn(Node { width: ctx.u(22.0), height: ctx.u(6.0), border_radius: BorderRadius::all(ctx.u(3.0)), flex_shrink: 0.0, ..default() }).insert(BackgroundColor(mint(0.6)));
                    tile(row, lead + size * size, made, true);
                });
                d.spawn(Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(2.0), flex_shrink: 0.0, ..default() }).with_children(|t| {
                    match matches.get(focus.grid_pick % matches.len().max(1)) {
                        Some(mt) => {
                            t.spawn((Text::new(mt.row.give.clone()), ctx.round(18.0, 700), TextColor(INK)));
                            let how = if mt.row.shape.is_empty() { "Any layout" } else { "This layout" };
                            let of = if matches.len() > 1 { format!("{how} \u{00b7} {} of {}", focus.grid_pick % matches.len() + 1, matches.len()) } else { how.to_string() };
                            t.spawn((Text::new(of), ctx.plain(13.0), TextColor(SOFT)));
                            if mt.times > 1 {
                                t.spawn((Text::new(format!("Enough for {}", mt.times)), ctx.plain(13.0), TextColor(SOFT)));
                            }
                        }
                        None if focus.cells.iter().any(|c| c.1 > 0) => {
                            t.spawn((Text::new("Nothing fits yet"), ctx.round(16.0, 600), TextColor(SOFT)));
                        }
                        None => {
                            t.spawn((Text::new(if size == 3 { "Lay things out to make something" } else { "Lay things out to make the simple things" }), ctx.plain(14.0), TextColor(SOFT)));
                        }
                    }
                });
            }
            if size == 0 {
            d.spawn((Node { width: percent(100), aspect_ratio: Some(1.6), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(12.0)), flex_shrink: 0.0, ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25))))
                .with_children(|pic| {
                    if let Some(h) = slot.and_then(|s| icon(s.thing)) {
                        pic.spawn((ImageNode::new(h), Node { height: percent(70), aspect_ratio: Some(1.0), ..default() }));
                    }
                });
            }
            let place = match chosen {
                Some(i) if i < HOTBAR => format!("Hotbar, slot {}", i + 1),
                Some(_) => "Backpack".into(),
                None if matches!(m.items.get(m.sel).map(|it| &it.kind), Some(Kind::Result)) => "Makes".into(),
                None if on_grid => "Crafting grid".into(),
                None => String::new(),
            };
            if !place.is_empty() && size == 0 {
                d.spawn((Text::new(place.to_uppercase()), ctx.kicker(12.5, 1.4), TextColor(MINT)));
            }
            match slot {
                Some(s) => {
                    d.spawn((Text::new(items::name(s.thing)), ctx.heading(28.0), TextColor(INK)));
                    let most = items::stack(s.thing);
                    let mut facts = vec![];
                    if most > 1 {
                        facts.push(format!("{} of {most} in this slot", s.count));
                    }
                    let all = shown.count(s.thing);
                    if all > s.count {
                        facts.push(format!("{all} in all"));
                    }
                    facts.push(if items::is_item(s.thing) { "Something to hold".into() } else { "A block to put down".into() });
                    d.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(6.0), row_gap: ctx.u(6.0), ..default() }).with_children(|f| {
                        for fact in facts {
                            f.spawn((Node { padding: UiRect::axes(ctx.u(8.0), ctx.u(4.0)), border_radius: BorderRadius::all(ctx.u(6.0)), ..default() }, BackgroundColor(white(0.08)))).with_child((Text::new(fact), ctx.plain(12.0), TextColor(SOFT)));
                        }
                    });
                }
                None if chosen.is_some() || on_grid => {
                    d.spawn((Text::new(if on_grid { "An empty square" } else { "An empty slot" }), ctx.heading(24.0), TextColor(SOFT)));
                }
                None => {}
            }
            let says = match (ctx.pad, size > 0 && on_grid, focus.cursor.is_some()) {
                _ if ctx.touch && focus.cursor.is_some() => "Tap a square to put it all down. Hold a finger on one to put down just one.",
                _ if ctx.touch && size > 0 => "Drag things where you want them, or tap one and then a square. Hold a finger on a stack to take half. Tap what it makes to take one, hold for all.",
                _ if ctx.touch => "Drag things where you want them, or tap one and then a square. Hold a finger on a stack to take half.",
                (true, true, _) => "A lays a stack in a square, X one of it. A on the result takes it, X takes all.",
                (true, false, true) => "A puts it all down, X puts one down. Hold A or X and move to put one in each square.",
                (true, false, false) if size > 0 => "A picks up a stack, X half. Move up to a crafting square and press A to lay it there. A on the result makes it.",
                (true, false, false) => "A picks up a stack, X half. What's in the hotbar is what you can hold.",
                (false, true, _) => "Click to lay a stack in a square, right click for one of it. Click the result to take it; shift-click makes all.",
                (false, false, true) => "Click to put it down. Right click puts one down; drag with right click for one in each square, or with left click to share it out.",
                (false, false, false) => "Click to pick it up, right click for half. What's in the hotbar is what you can hold.",
            };
            d.spawn((Text::new(says), ctx.plain(if ctx.touch { 16.0 } else { 13.0 }), TextColor(FAINT), Node { margin: UiRect::top(ctx.u(6.0)), ..default() }));
        });
    });
}

/// A square for each piece of armor and a shield, one over the other.
fn worn_squares(row: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, atlas: Option<&BlockAtlas>) {
    use crate::items;
    let names = ["HEAD", "BODY", "LEGS", "FEET", "SHIELD"];
    row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: ctx.u(5.0), flex_shrink: 0.0, padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), ..default() }).with_children(|col| {
        for (i, name) in names.iter().enumerate() {
            let picked = m.sel == i;
            let side = ctx.u(44.0);
            let mut e = col.spawn((
                Interaction::default(),
                MenuButton(i),
                Node { width: side, height: side, justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(9.0)), flex_shrink: 0.0, ..default() },
                BackgroundColor(white(if picked { 0.12 } else { 0.07 })),
            ));
            if picked {
                e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(16.0) }])));
            }
            let worn = focus.worn[i];
            e.with_children(|sq| match worn {
                0 => {
                    sq.spawn((Text::new(*name), ctx.kicker(9.0, 0.6), TextColor(FAINT)));
                }
                t => {
                    if let Some(h) = atlas.and_then(|a| a.thing_icon(t)) {
                        sq.spawn((ImageNode::new(h), Node { width: percent(70), height: percent(70), ..default() }));
                    }
                }
            });
        }
    });
}

/// The backpack's Equipment page: a place for each piece of armor and a shield
/// beside the player's figure, then what the gear and what's in hand are worth.
fn equipment(d: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, atlas: Option<&BlockAtlas>) {
    use crate::items;
    d.spawn((Text::new("EQUIPMENT"), ctx.kicker(12.5, 1.4), TextColor(MINT)));
    d.spawn(Node { column_gap: ctx.u(12.0), height: ctx.u(if ctx.touch { 262.0 } else { 242.0 }), flex_shrink: 0.0, ..default() }).with_children(|row| {
        worn_squares(row, ctx, m, focus, atlas);
        // the figure, as its look draws it from the front, with each piece on it
        row.spawn((Node { flex_grow: 1.0, min_width: px(0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(12.0)), padding: UiRect::all(ctx.u(8.0)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25)))).with_children(|fig| {
            let parts = &focus.figure;
            if parts.is_empty() {
                return;
            }
            let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
            for p in parts {
                lo = lo.min(Vec2::new(-p.at.x - p.size.x / 2.0, p.at.y - p.size.y / 2.0));
                hi = hi.max(Vec2::new(-p.at.x + p.size.x / 2.0, p.at.y + p.size.y / 2.0));
            }
            let span = (hi - lo).max(Vec2::splat(0.01));
            let mut order: Vec<&crate::creatures::Part> = parts.iter().collect();
            order.sort_by(|a, b| b.at.z.partial_cmp(&a.at.z).unwrap_or(std::cmp::Ordering::Equal));
            fig.spawn(Node { height: percent(100), aspect_ratio: Some(span.x / span.y), ..default() }).with_children(|f| {
                for p in order {
                    let x = (-p.at.x - p.size.x / 2.0 - lo.x) / span.x;
                    let y = (hi.y - (p.at.y + p.size.y / 2.0)) / span.y;
                    let c = p.color;
                    f.spawn((
                        Node { position_type: PositionType::Absolute, left: percent(x * 100.0), top: percent(y * 100.0), width: percent(p.size.x / span.x * 100.0), height: percent(p.size.y / span.y * 100.0), ..default() },
                        BackgroundColor(Color::srgb(c[0], c[1], c[2])),
                    ));
                }
                // pieces: where each goes as fractions of the figure (left, top, width, height)
                let over = [(0.2, 0.0, 0.6, 0.27), (0.04, 0.28, 0.92, 0.36), (0.18, 0.62, 0.64, 0.28), (0.14, 0.9, 0.72, 0.1), (0.0, 0.38, 0.3, 0.3)];
                for (i, (l, t, w, h)) in over.into_iter().enumerate() {
                    if focus.worn[i] == 0 {
                        continue;
                    }
                    let c = crate::gear::tint(items::name(focus.worn[i]));
                    f.spawn((
                        Node { position_type: PositionType::Absolute, left: percent(l * 100.0), top: percent(t * 100.0), width: percent(w * 100.0), height: percent(h * 100.0), border_radius: BorderRadius::all(ctx.u(5.0)), ..default() },
                        BackgroundColor(Color::srgba(c[0], c[1], c[2], 0.78)),
                    ));
                }
            });
        });
    });
    // what it adds up to
    let total: u32 = focus.worn.iter().filter(|t| **t != 0).map(|t| crate::gear::guard(items::name(*t))).sum();
    let kept = crate::gear::kept_off(total) * 100.0;
    let (hit, kind) = if focus.holding == 0 { (1.0, "Hand") } else { crate::gear::power(items::name(focus.holding)) };
    let held = if focus.holding == 0 { "Empty hand".to_string() } else { items::name(focus.holding).to_string() };
    let row = |d: &mut ChildSpawnerCommands, label: &str, value: String| {
        d.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..default() }).with_children(|r| {
            r.spawn((Text::new(label.to_string()), ctx.plain(14.0), TextColor(SOFT)));
            r.spawn((Text::new(value), ctx.round(15.0, 700), TextColor(INK)));
        });
    };
    d.spawn((Text::new("OFFENSIVE"), ctx.kicker(12.5, 1.4), TextColor(MINT), Node { margin: UiRect::top(ctx.u(2.0)), ..default() }));
    row(d, "In hand", held);
    row(d, "Hits for", format!("{hit} ({kind})"));
    d.spawn((Text::new("DEFENSIVE"), ctx.kicker(12.5, 1.4), TextColor(MINT), Node { margin: UiRect::top(ctx.u(4.0)), ..default() }));
    row(d, "Armor", format!("{total} of {}", crate::gear::FULL));
    row(d, "Hurt kept off", format!("{kept:.1}%"));
    row(d, "Health", format!("{}", crate::player::MAX_HEALTH));
}

/// What's on the cursor, drawn over the screen and following the pointer.
#[derive(Component)]
pub struct CursorStack;

/// Draws what the player holds on the cursor (a thing and how many) at the
/// pointer, on top of the squares, and takes it away when they put it down.
pub fn cursor_stack(
    mut commands: Commands,
    focus: Res<Focus>,
    fonts: Res<Fonts>,
    atlas: Option<Res<BlockAtlas>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut stack: Query<(Entity, &mut Node), With<CursorStack>>,
    mut drawn: Local<Option<(crate::items::Thing, u32, f32)>>,
    controls: Res<Controls>,
    squares: Query<(&MenuButton, &UiGlobalTransform)>,
    fingers: Option<Res<crate::touch::Fingers>>,
) {
    let Ok(win) = windows.single() else { return };
    let held = focus.cursor.filter(|_| !focus.playing());
    let s = (win.height() / 720.0).clamp(0.75, 2.5);
    let size = 52.0 * s;
    // where the pointer is, or where the chosen square is for a pad and the keys
    let at = match (win.cursor_position(), controls.pad) {
        // over a finger that carries it, so the finger doesn't hide it
        _ if fingers.as_ref().is_some_and(|f| f.carrying().is_some()) => fingers.as_ref().and_then(|f| f.carrying()).map(|p| p - Vec2::Y * 46.0 * s),
        _ if crate::touch::on() && !controls.pad => None,
        (Some(p), false) => Some(p),
        _ => None,
    };
    let want = held.map(|(t, n)| (t, n, s));
    if *drawn != want {
        for (e, _) in &stack {
            commands.entity(e).despawn();
        }
        *drawn = want;
        if let Some((t, n, _)) = want {
            let ctx = Ctx { s, fonts: fonts.clone(), qr: None, pad: controls.pad, logo_aspect: 4.0, touch: false, wide: 0.0 };
            let img = atlas.as_ref().and_then(|a| a.thing_icon(t));
            commands
                .spawn((
                    CursorStack,
                    Node { position_type: PositionType::Absolute, width: px(size), height: px(size), left: px(-1000), top: px(-1000), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
                    GlobalZIndex(60),
                    Pickable::IGNORE,
                ))
                .with_children(|c| {
                    if let Some(h) = img {
                        c.spawn((ImageNode::new(h), Node { width: percent(86), height: percent(86), ..default() }, Pickable::IGNORE));
                    }
                    if crate::items::stack(t) > 1 {
                        c.spawn((Text::new(n.to_string()), ctx.round(15.0, 700), TextColor(INK), ctx.shadow(1.5, 0.8), Node { position_type: PositionType::Absolute, right: px(0), bottom: px(0), ..default() }, Pickable::IGNORE));
                    }
                });
        }
        return;
    }
    // follows the pointer; with a pad, sits on the chosen square
    let pos = at.or_else(|| squares.iter().find(|(b, _)| b.0 == focus.sel).map(|(_, t)| t.translation / win.scale_factor()));
    if let Some(p) = pos {
        for (_, mut n) in &mut stack {
            n.left = px(p.x - size * 0.5);
            n.top = px(p.y - size * 0.5);
        }
    }
}

/// A chest, crate or barrel: its squares on top (the thing in each and how
/// many), then the backpack's three rows and the hotbar, all as small
/// squares so they fit together. A backpack slot picked up is marked in
/// amber until it's put somewhere.
fn chest(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, atlas: Option<&BlockAtlas>) {
    use crate::items::{self, HOTBAR, POCKETS};
    let icon = |name: &str| atlas.and_then(|a| items::by_name(name).and_then(|t| a.thing_icon(t)));
    let dragged: Vec<crate::ui::Spot> = focus.drag.as_ref().map(|d| d.spots.clone()).unwrap_or_default();
    let Some(panel) = &focus.panel else { return };
    let find = crate::ui::Search::new(focus.fields.get("pack_search").map(String::as_str).unwrap_or(""));
    // a square: the picture, and how many when there's more than one
    let square = |g: &mut ChildSpawnerCommands, n: usize, what: Option<(String, u32)>, lifted: bool| {
        if find.on() && what.as_ref().is_none_or(|(name, _)| !find.matches_name(name)) {
            return;
        }
        let picked = n == m.sel;
        let mut e = g.spawn((
            Interaction::default(),
            MenuButton(n),
            Node { aspect_ratio: Some(1.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(ctx.u(8.0)), min_width: px(0), ..default() },
            BackgroundColor(if lifted { amber(0.16) } else { white(if picked { 0.12 } else { 0.05 }) }),
        ));
        if picked {
            e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(14.0) }])));
        } else if lifted {
            e.insert(Outline::new(ctx.u(3.0), px(0), amber(0.9)));
        }
        let Some((name, count)) = what else { return };
        e.with_children(|sq| {
            if let Some(h) = icon(&name) {
                let mut img = ImageNode::new(h);
                if lifted {
                    img.color = Color::srgba(1.0, 1.0, 1.0, 0.45);
                } else if find.on() && !find.matches_name(&name) {
                    img.color = Color::srgba(1.0, 1.0, 1.0, 0.15);
                }
                sq.spawn((img, Node { width: percent(64), height: percent(64), ..default() }));
            }
            if count > 1 {
                sq.spawn((
                    Text::new(count.to_string()),
                    ctx.round(13.0, 700),
                    TextColor(INK),
                    ctx.shadow(1.5, 0.8),
                    Node { position_type: PositionType::Absolute, right: ctx.u(5.0), bottom: ctx.u(2.0), ..default() },
                ));
            }
        });
    };
    sh.spawn(Node { align_items: AlignItems::Center, flex_shrink: 0.0, ..default() }).with_children(|top| {
        titled(top, ctx, m, 32.0);
        if let Some(n) = m.items.iter().position(|it| matches!(it.kind, Kind::Field { .. })).filter(|_| ctx.touch) {
            top.spawn(Node { margin: UiRect::left(Val::Auto), ..default() }).with_children(|t| item(t, ctx, n, &m.items[n], n == m.sel, m.rows, false));
        }
    });
    // by touch, as big as the screen has room for: the two side by side on a
    // long one, else one over the other
    let held = panel.slots as usize;
    let rows = held.div_ceil(HOTBAR).max(1) as f32;
    let beside = ctx.touch && ctx.wide >= 1300.0;
    let each = match ctx.touch {
        true if beside => ((ctx.wide - 180.0) / 2.0 / HOTBAR as f32 - 6.0).min(430.0 / rows - 6.0).clamp(40.0, 74.0),
        true => (420.0 / (rows + 4.0) - 6.0).clamp(36.0, 74.0),
        false => 52.0,
    };
    let wide = ctx.u(HOTBAR as f32 * each + (HOTBAR as f32 - 1.0) * 6.0);
    let row = if beside { FlexDirection::Row } else { FlexDirection::Column };
    sh.spawn(Node { flex_direction: row, column_gap: ctx.u(36.0), align_self: AlignSelf::Center, row_gap: ctx.u(5.0), margin: UiRect::top(ctx.u(10.0)), flex_shrink: 1.0, min_height: px(0), ..default() }).with_children(|sides| {
        let half = || Node { flex_direction: FlexDirection::Column, width: wide, row_gap: ctx.u(5.0), flex_shrink: 0.0, ..default() };
        let grid = |col: &mut ChildSpawnerCommands, range: std::ops::Range<usize>| {
            col.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(HOTBAR as u16, 1.0), column_gap: ctx.u(6.0), row_gap: ctx.u(6.0), padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), flex_shrink: 0.0, ..default() }).with_children(|g| {
                for n in range {
                    match m.items.get(n).map(|it| &it.kind) {
                        Some(Kind::Stash(i)) => square(g, n, panel.things.get(*i).cloned(), false),
                        Some(Kind::Slot(i)) => {
                            let s = focus.pockets.0[*i];
                            square(g, n, (!s.empty()).then(|| (items::name(s.thing).to_string(), if items::stack(s.thing) > 1 { s.count as u32 } else { 1 })), dragged.contains(&crate::ui::Spot::Slot(*i)));
                        }
                        _ => {}
                    }
                }
            });
        };
        // what the chosen square holds, and what to do
        let words = |col: &mut ChildSpawnerCommands| {
            let says = match m.items.get(m.sel).map(|it| &it.kind) {
                Some(Kind::Stash(_)) | Some(Kind::Slot(_)) if !m.items[m.sel].label.is_empty() => m.items[m.sel].label.clone(),
                _ => String::new(),
            };
            col.spawn((Text::new(says), ctx.round(if ctx.touch { 18.0 } else { 15.0 }, 600), TextColor(INK), Node { margin: UiRect::top(ctx.u(4.0)), min_height: ctx.u(20.0), ..default() }));
            let hint = match (ctx.pad, focus.cursor.is_some()) {
                (_, true) if ctx.touch => "Tap a square to put it there. Hold a finger on one in your backpack to put down just one.",
                (_, false) if ctx.touch => "Drag things across, or tap one and then where it goes. Hold a finger on a stack to take half.",
                (true, true) => "Choose a square in your backpack and press A to put it down, or one in the chest to put it in. X puts one.",
                (true, false) => "A picks up a stack, X takes half. Hold a stack over the other side and press A to put it there.",
                (false, true) => "Click a square in your backpack to put it down, or one in the chest to put it in.",
                (false, false) => "Click a stack to pick it up, right click for half. Shift-click moves it across at once.",
            };
            col.spawn((Text::new(if panel.text.is_empty() { hint.to_string() } else { format!("{}\n{hint}", panel.text) }), ctx.plain(if ctx.touch { 16.0 } else { 12.0 }), TextColor(if ctx.touch { SOFT } else { FAINT })));
            if let Some(n) = m.items.iter().position(|it| matches!(it.kind, Kind::Field { .. })).filter(|_| !ctx.touch) {
                item(col, ctx, n, &m.items[n], n == m.sel, m.rows, false);
            }
        };
        sides.spawn(half()).with_children(|col| {
            col.spawn((Text::new("INSIDE"), ctx.kicker(12.0, 1.4), TextColor(MINT)));
            grid(col, 0..held);
            if beside {
                words(col);
            }
        });
        sides.spawn(half()).with_children(|col| {
            col.spawn((Text::new("YOUR BACKPACK"), ctx.kicker(12.0, 1.4), TextColor(MINT), Node { margin: UiRect::top(ctx.u(if beside { 0.0 } else { 6.0 })), ..default() }));
            let back = POCKETS - HOTBAR;
            grid(col, held..held + back);
            grid(col, held + back..held + POCKETS);
            if !beside {
                words(col);
            }
        });
    });
}

/// The colours behind a creation that has no picture yet, by kind.
fn kind_colours(kind: &str) -> (Color, Color) {
    match kind {
        "creature" => (Color::srgb(0.31, 0.48, 0.23), Color::srgb(0.18, 0.36, 0.31)),
        "game" => (Color::srgb(0.85, 0.55, 0.2), Color::srgb(0.55, 0.27, 0.16)),
        "mod" => (Color::srgb(0.23, 0.44, 0.69), Color::srgb(0.17, 0.25, 0.45)),
        _ => (Color::srgb(0.48, 0.38, 0.7), Color::srgb(0.25, 0.2, 0.42)),
    }
}

/// One of the things a creation makes, to stand for it on its card when there's
/// no creature of its in the world to photograph: an item's icon, else a block's.
fn made_icon(atlas: Option<&BlockAtlas>, c: &crate::creations::Creation) -> Option<Handle<Image>> {
    let a = atlas?;
    let item = c.manifest.items.keys().find_map(|k| a.icons.get(format!("{}/{k}/item", c.id).as_str()));
    let block = || c.manifest.blocks.keys().find_map(|k| a.icons.get(format!("{}/{k}/top", c.id).as_str()).or_else(|| a.icons.get(format!("{}/{k}/side", c.id).as_str())));
    item.or_else(block).cloned()
}

/// A creation's picture, or its kind's colours and its first letter.
fn picture(p: &mut ChildSpawnerCommands, ctx: &Ctx, c: &crate::creations::Creation, photo: Option<Handle<Image>>, icon: Option<Handle<Image>>, here: bool, letter: f32) {
    picture_of(p, ctx, &c.manifest.kind, &c.manifest.name, photo, icon, here, letter)
}

#[allow(clippy::too_many_arguments)]
fn picture_of(p: &mut ChildSpawnerCommands, ctx: &Ctx, kind: &str, name: &str, photo: Option<Handle<Image>>, icon: Option<Handle<Image>>, here: bool, letter: f32) {
    let (a, b) = kind_colours(kind);
    let mut pic = p.spawn((
        Node { width: percent(100), aspect_ratio: Some(PICTURE), justify_content: JustifyContent::Center, align_items: AlignItems::Center, flex_shrink: 0.0, overflow: Overflow::clip(), ..default() },
        BackgroundGradient(vec![LinearGradient::to_bottom_right(vec![ColorStop::percent(a, 0.0), ColorStop::percent(b, 100.0)]).into()]),
    ));
    pic.with_children(|pic| {
        match photo {
            Some(h) => {
                pic.spawn((ImageNode::new(h), Node { position_type: PositionType::Absolute, left: px(0), top: px(0), width: percent(100), height: percent(100), ..default() }));
            }
            None if icon.is_some() => {
                // no creature to photograph: one of the things it makes
                pic.spawn((ImageNode::new(icon.unwrap()), Node { height: percent(58), aspect_ratio: Some(1.0), ..default() }));
            }
            None => {
                let first: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                pic.spawn((Text::new(first), ctx.heading(letter), TextColor(Color::srgba(0.98, 0.96, 0.9, 0.85)), TextShadow { offset: Vec2::splat(4.0 * ctx.s), color: Color::srgba(0.0, 0.0, 0.0, 0.25) }));
            }
        }
        if here {
            pic.spawn((
                Node { position_type: PositionType::Absolute, left: ctx.u(8.0), top: ctx.u(8.0), padding: UiRect::axes(ctx.u(7.0), ctx.u(3.0)), border_radius: BorderRadius::all(ctx.u(5.0)), ..default() },
                BackgroundColor(MINT),
            ))
            .with_child((Text::new("IN THIS WORLD"), ctx.kicker(10.5, 0.6), TextColor(Color::srgb(0.05, 0.16, 0.14))));
        }
    });
}

fn card(g: &mut ChildSpawnerCommands, ctx: &Ctx, n: usize, c: &crate::creations::Creation, picked: bool, here: bool, photo: Option<Handle<Image>>, icon: Option<Handle<Image>>) {
    let mut e = g.spawn((
        Interaction::default(),
        MenuButton(n),
        Node { flex_direction: FlexDirection::Column, border_radius: BorderRadius::all(ctx.u(14.0)), overflow: Overflow::clip(), min_width: px(0), ..default() },
        BackgroundColor(white(0.05)),
    ));
    if picked {
        e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(24.0) }])));
    }
    e.with_children(|card| {
        picture(card, ctx, c, photo, icon, here, 64.0);
        card.spawn(Node { flex_direction: FlexDirection::Column, padding: UiRect::new(ctx.u(12.0), ctx.u(12.0), ctx.u(8.0), ctx.u(9.0)), row_gap: ctx.u(1.0), ..default() }).with_children(|meta| {
            meta.spawn((Text::new(c.manifest.name.clone()), ctx.round(17.0, 600), TextColor(if picked { WHITE } else { INK }), TextLayout::no_wrap()));
            meta.spawn((Text::new(format!("{} \u{b7} by {}", kind_name(&c.manifest.kind), c.manifest.by)), ctx.plain(12.5), TextColor(FAINT), TextLayout::no_wrap()));
        });
    });
}

/// One of the player's own that's on the market and not here yet: its name
/// and that, with no picture, since the game takes those from what it has.
fn cloud_card(g: &mut ChildSpawnerCommands, ctx: &Ctx, n: usize, label: &str, picked: bool) {
    let (name, state) = label.split_once("  \u{b7}  ").unwrap_or((label, ""));
    let mut e = g.spawn((
        Interaction::default(),
        MenuButton(n),
        Node { flex_direction: FlexDirection::Column, justify_content: JustifyContent::FlexEnd, border_radius: BorderRadius::all(ctx.u(14.0)), overflow: Overflow::clip(), min_width: px(0), padding: UiRect::new(ctx.u(12.0), ctx.u(12.0), ctx.u(8.0), ctx.u(9.0)), row_gap: ctx.u(1.0), ..default() },
        BackgroundColor(white(0.05)),
    ));
    if picked {
        e.insert(Outline::new(ctx.u(3.0), px(0), MINT));
    }
    e.with_children(|meta| {
        meta.spawn((Text::new(name.to_string()), ctx.round(17.0, 600), TextColor(if picked { WHITE } else { INK }), TextLayout::no_wrap()));
        let mut state = state.to_string();
        if let Some(first) = state.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        meta.spawn((Text::new(state), ctx.plain(12.5), TextColor(FAINT), TextLayout::no_wrap()));
    });
}

/// The chosen creation, bigger, with what it is and where it's from.
fn detail(body: &mut ChildSpawnerCommands, ctx: &Ctx, c: &crate::creations::Creation, here: bool, photo: Option<Handle<Image>>, icon: Option<Handle<Image>>) {
    let m = &c.manifest;
    body.spawn((
        Node { flex_direction: FlexDirection::Column, width: ctx.u(Grid::DETAIL), flex_shrink: 0.0, border_radius: BorderRadius::all(ctx.u(16.0)), overflow: Overflow::clip(), ..default() },
        BackgroundColor(white(0.05)),
    ))
    .with_children(|d| {
        picture(d, ctx, c, photo, icon, false, 96.0);
        d.spawn(Node { flex_direction: FlexDirection::Column, padding: UiRect::all(ctx.u(18.0)), row_gap: ctx.u(10.0), ..default() }).with_children(|t| {
            t.spawn((Text::new(format!("{} by {}", kind_name(&m.kind), m.by).to_uppercase()), ctx.kicker(12.5, 1.4), TextColor(MINT)));
            t.spawn((Text::new(m.name.clone()), ctx.heading(30.0), TextColor(INK)));
            if !m.about.is_empty() {
                t.spawn((Text::new(m.about.clone()), ctx.plain(15.0), TextColor(SOFT)));
            }
            let mut facts = vec![];
            if here {
                facts.push("In this world".to_string());
            }
            if let Some(r) = &m.remix_of {
                facts.push(format!("A remix of {r}"));
            }
            facts.push(format!("License {}", m.license));
            facts.push(format!("{} files \u{b7} {:.1} KB", c.files.len(), c.size() as f32 / 1024.0));
            t.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(6.0), row_gap: ctx.u(6.0), ..default() }).with_children(|f| {
                for fact in facts {
                    f.spawn((Node { padding: UiRect::axes(ctx.u(8.0), ctx.u(4.0)), border_radius: BorderRadius::all(ctx.u(6.0)), ..default() }, BackgroundColor(white(0.08)))).with_child((Text::new(fact), ctx.plain(12.0), TextColor(SOFT)));
                }
            });
        });
    });
}

/// The map's list and chat: the same rows, in the panel they've always had.
fn panel(commands: &mut Commands, ctx: &Ctx, m: &Menu, look: Look) {
    let on_map = look == Look::Map;
    let (justify, align, dim, pad) = if on_map {
        (JustifyContent::FlexEnd, AlignItems::Center, Color::NONE, UiRect::all(ctx.u(20.0)))
    } else {
        (JustifyContent::FlexStart, AlignItems::FlexEnd, Color::srgba(0.0, 0.0, 0.0, 0.15), UiRect::all(ctx.u(18.0)))
    };
    let mut r = root(commands);
    r.insert((Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, justify_content: justify, align_items: align, padding: pad, ..default() }, BackgroundColor(dim)));
    r.with_children(|root| {
        root.spawn((
            Node { flex_direction: FlexDirection::Column, width: px(m.width), max_height: percent(100), padding: UiRect::new(ctx.u(26.0), ctx.u(22.0), ctx.u(22.0), ctx.u(20.0)), row_gap: ctx.u(4.0), border_radius: BorderRadius::all(ctx.u(18.0)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(slate(0.88)),
        ))
        .with_children(|p| {
            if !m.title.is_empty() {
                if m.back.is_some() {
                    p.spawn(Node { margin: UiRect::bottom(ctx.u(8.0)), flex_shrink: 0.0, ..default() }).with_children(|r| titled(r, ctx, m, 34.0));
                } else {
                    p.spawn((Text::new(m.title.clone()), ctx.heading(34.0), TextColor(INK), ctx.shadow(2.0, 0.28), Node { margin: UiRect::bottom(ctx.u(8.0)), ..default() }));
                }
            }
            list(p, ctx, m);
            if !on_map {
                prompt_bar(p, ctx, &m.prompts, None);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long menu's last button brings the words under it along, and a list
    /// scrolled anywhere else keeps the line chosen on the screen.
    #[test]
    fn nothing_is_left_below_the_last_button() {
        let mut items: Vec<Item> = (0..12).map(|i| crate::ui::button(&i.to_string(), Act::Back)).collect();
        items.push(crate::ui::note("What the last one does"));
        items.push(crate::ui::note(""));
        let h = vec![40.0; items.len()];
        assert_eq!(fit(&items, &h, 11, 0, 200.0), (9, 14));
        assert_eq!(fit(&items, &h, 0, 0, 200.0), (0, 5));
        let (a, b) = fit(&items, &h, 6, 0, 200.0);
        assert!(a <= 6 && 6 < b);
        // words too long to fit beside it never push the button away
        let mut tall = h.clone();
        tall[12] = 190.0;
        let (a, b) = fit(&items, &tall, 11, 0, 200.0);
        assert!(a <= 11 && 11 < b);
    }
}
