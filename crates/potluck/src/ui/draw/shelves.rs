//! Screens made of tiles: Discover's pages, what goes with a game, and the
//! strip along the title. Tiles stand in rows that slide sideways, or on
//! shelves that go on down (`discover::lines` says which line has what).

use super::*;
use crate::discover::{self, Covers, Span, Tile};

const GAP: f32 = 14.0;
/// The room under a tile's picture, for its name and the line under it.
const WORDS: f32 = 42.0;
const HEAD: f32 = 26.0;
/// The least a row of tiles takes, with its heading.
const ROW: f32 = 155.0;
/// How much wider than what shows of it a picture may be, its top and bottom
/// left out.
const CROP: f32 = 1.15;
const CHIP_ROW: f32 = 40.0;
/// The room at the bottom for what the chosen tile is about.
const ABOUT: f32 = 44.0;

/// How the tiles fit the window.
pub struct Shelves {
    pub cols: usize,
    /// How wide a tile is, and all of them, before scaling.
    tile: f32,
    /// How tall a tile's picture shows: a little less than all of it where
    /// that lets whole rows fit.
    picture: f32,
    wide: f32,
    room: f32,
    touch: bool,
}

/// What the pictures come from.
pub struct Pictures<'a> {
    pub lib: &'a Library,
    pub photos: &'a crate::photos::Photos,
    pub covers: &'a Covers,
    pub atlas: Option<&'a BlockAtlas>,
}

impl Shelves {
    pub fn new(win: Vec2, s: f32, title: bool, touch: bool) -> Shelves {
        let win = win / s;
        if title {
            // under the title's list, the same number on every screen
            let wide = win.x - AIR_LEFT - 36.0;
            let cols = discover::STRIP;
            let tile = ((wide - GAP * (cols - 1) as f32) / cols as f32).min(186.0);
            return Shelves { cols, tile, picture: tile / PICTURE, wide, room: 0.0, touch };
        }
        let wide = win.x - 2.0 * (40.0 + 30.0) - 8.0;
        // the sheet's edges and padding, its head and pages, the prompts
        let room = win.y - (2.0 * 24.0 + 22.0 + 18.0 + 50.0 + 14.0 + ABOUT + 44.0);
        // as many whole rows as there's room for, each with its heading, so a
        // page shows the same number of them wherever it's scrolled to
        let rows = (room / ROW).floor().max(1.0);
        let picture = ((room / rows).floor() - HEAD - GAP - WORDS).clamp(60.0, 120.0);
        let cols = ((wide + GAP) / (picture * PICTURE * CROP + GAP)).ceil().clamp(3.0, 7.0) as usize;
        let tile = (wide - GAP * (cols - 1) as f32) / cols as f32;
        Shelves { cols, tile, picture: picture.min(tile / PICTURE), wide, room, touch }
    }

    fn tile_height(&self) -> f32 {
        self.picture + WORDS
    }

    /// The room the title's strip takes, with its heading.
    pub fn strip_height(&self) -> f32 {
        HEAD + self.tile_height() + 10.0
    }

    fn height(&self, items: &[Item], sp: &Span) -> f32 {
        match &items[sp.start].kind {
            Kind::Place(..) => self.tile_height() + GAP,
            Kind::Head => HEAD,
            Kind::Chip(_) => {
                let (mut rows, mut x) = (1.0, 0.0f32);
                for c in &items[sp.start..sp.end] {
                    let w = c.label.chars().count() as f32 * 16.0 * 0.55 + 40.0;
                    if x > 0.0 && x + w > self.wide {
                        (rows, x) = (rows + 1.0, w);
                    } else {
                        x += w;
                    }
                }
                rows * CHIP_ROW + 8.0
            }
            _ => item_height(&items[sp.start], self.wide - 30.0, Rows::Values, false, self.touch),
        }
    }

    /// The lines that show (from, to): those that fit from the first shown
    /// before, moved so the chosen one is among them with its heading.
    pub fn fit(&self, items: &[Item], sel: usize, first: usize) -> (usize, usize) {
        let spans = discover::lines(items, self.cols);
        if spans.is_empty() {
            return (0, 0);
        }
        let h: Vec<f32> = spans.iter().map(|s| self.height(items, s)).collect();
        let at = spans.iter().position(|s| sel >= s.start && sel < s.end).unwrap_or(0);
        // nothing to choose above it: show it from the very top
        let mut top = at;
        while top > 0 && !items[spans[top - 1].start].selectable() {
            top -= 1;
        }
        let mut from = first.min(top);
        while from < at && h[from..=at].iter().sum::<f32>() > self.room {
            from += 1;
        }
        let mut to = from;
        let mut used = 0.0;
        while to < spans.len() && used + h[to] <= self.room {
            used += h[to];
            to += 1;
        }
        while from > 0 && used + h[from - 1] <= self.room && to == spans.len() {
            from -= 1;
            used += h[from];
        }
        // a heading with nothing under it waits for its row
        while to > at + 1 && to < spans.len() && items[spans[to - 1].start].kind == Kind::Head {
            to -= 1;
        }
        (from, to.max(at + 1))
    }

    /// The tiles of a line that show, by item.
    fn seen(&self, items: &[Item], sp: &Span, sel: usize, focus: &Focus) -> std::ops::Range<usize> {
        if !sp.slides {
            return sp.start..sp.end;
        }
        let n = sp.end - sp.start;
        let at = if sel >= sp.start && sel < sp.end { sel - sp.start } else { focus.discover.at.get(&discover::row_name(items, sp.start)).copied().unwrap_or(0).min(n - 1) };
        let from = discover::slid(at, n, self.cols);
        sp.start + from..(sp.start + from + self.cols).min(sp.end)
    }

    /// Every tile the lines from `from` to `to` show.
    pub fn drawn(&self, items: &[Item], sel: usize, from: usize, to: usize, focus: &Focus) -> Vec<usize> {
        discover::lines(items, self.cols).iter().take(to).skip(from).filter(|s| matches!(items[s.start].kind, Kind::Place(..))).flat_map(|s| self.seen(items, s, sel, focus)).collect()
    }
}

/// A tile's picture: the cover its maker's game took, a photo of what's here,
/// one of the things it makes, or its kind's colors.
fn tile_picture(p: &mut ChildSpawnerCommands, ctx: &Ctx, name: &str, t: &Tile, pics: &Pictures, letter: f32, tall: Option<(f32, f32)>) {
    let here = t.here.as_ref().and_then(|id| pics.lib.list.get(id));
    let photo = pics.covers.get(&t.cover).or_else(|| here.and_then(|c| pics.photos.get(&c.id)));
    let icon = here.and_then(|c| made_icon(pics.atlas, c));
    let mut whole = Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, width: percent(100), ..default() };
    // `tall`: how much of the picture shows, and how tall all of it is
    if let Some((shows, all)) = tall {
        (whole.height, whole.overflow) = (ctx.u(shows), Overflow::clip());
        whole.justify_content = if all > shows { JustifyContent::Center } else { JustifyContent::FlexStart };
    }
    p.spawn(whole).with_children(|w| {
        picture_of(w, ctx, &t.kind.to_lowercase(), name, photo, icon, false, letter);
        if let Some((text, live)) = &t.badge {
            w.spawn((
                Node { position_type: PositionType::Absolute, left: ctx.u(7.0), top: ctx.u(7.0), padding: UiRect::axes(ctx.u(7.0), ctx.u(3.0)), border_radius: BorderRadius::all(ctx.u(5.0)), ..default() },
                BackgroundColor(if *live { MINT } else { amber(1.0) }),
            ))
            .with_child((Text::new(text.clone()), ctx.kicker(10.0, 0.6), TextColor(Color::srgb(0.05, 0.16, 0.14)), TextLayout::no_wrap()));
        }
    });
}

fn tile(p: &mut ChildSpawnerCommands, ctx: &Ctx, sh: &Shelves, n: usize, item: &Item, picked: bool, pics: &Pictures) {
    let Kind::Place(_, t) = &item.kind else { return };
    let mut e = p.spawn((
        Interaction::default(),
        MenuButton(n),
        Node { flex_direction: FlexDirection::Column, width: ctx.u(sh.tile), height: ctx.u(sh.tile_height()), flex_shrink: 0.0, border_radius: BorderRadius::all(ctx.u(12.0)), overflow: Overflow::clip(), ..default() },
        BackgroundColor(if picked { Color::srgba(0.16, 0.24, 0.27, 0.95) } else { Color::srgba(0.12, 0.15, 0.19, 0.9) }),
    ));
    if picked {
        e.insert((Outline::new(ctx.u(3.0), px(0), MINT), BoxShadow(vec![ShadowStyle { color: mint(0.35), x_offset: px(0), y_offset: px(0), spread_radius: px(0), blur_radius: ctx.u(20.0) }])));
    }
    e.with_children(|c| {
        tile_picture(c, ctx, &item.label, t, pics, 46.0, Some((sh.picture, sh.tile / PICTURE)));
        // names too long for a tile end in dots: the whole one is under the shelves
        let cut = |s: &str, size: f32| {
            let most = ((sh.tile - 20.0) / (size * 0.53)) as usize;
            if s.chars().count() <= most { s.to_string() } else { format!("{}...", s.chars().take(most.saturating_sub(2)).collect::<String>().trim_end()) }
        };
        c.spawn(Node { flex_direction: FlexDirection::Column, padding: UiRect::new(ctx.u(10.0), ctx.u(10.0), ctx.u(4.0), ctx.u(4.0)), ..default() }).with_children(|w| {
            w.spawn((Text::new(cut(&item.label, 15.0 * LINE_SCALE)), ctx.round(15.0, 600), TextColor(if picked { WHITE } else { INK }), TextLayout::no_wrap()));
            w.spawn((Text::new(cut(&t.line, 12.0)), ctx.plain(12.0), TextColor(FAINT), TextLayout::no_wrap()));
        });
    });
}

fn heading(p: &mut ChildSpawnerCommands, ctx: &Ctx, text: &str, more: Option<String>) {
    p.spawn(Node { height: ctx.u(HEAD), align_items: AlignItems::Center, column_gap: ctx.u(12.0), flex_shrink: 0.0, ..default() }).with_children(|h| {
        h.spawn((Text::new(text), ctx.round(16.0, 700), TextColor(INK), ctx.shadow(1.0, 0.4)));
        if let Some(m) = more {
            h.spawn((Text::new(m), ctx.plain(12.0), TextColor(FAINT)));
        }
    });
}

/// The lines from `m.first` to `m.end`, one under another.
fn body(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, sh: &Shelves, pics: &Pictures) {
    let spans = discover::lines(m.items, sh.cols);
    for (n, sp) in spans.iter().enumerate().take(m.end).skip(m.first) {
        let first = &m.items[sp.start];
        match &first.kind {
            Kind::Place(..) => {
                p.spawn(Node { column_gap: ctx.u(GAP), margin: UiRect::bottom(ctx.u(GAP)), flex_shrink: 0.0, ..default() }).with_children(|r| {
                    for i in sh.seen(m.items, sp, m.sel, focus) {
                        tile(r, ctx, sh, i, &m.items[i], i == m.sel, pics);
                    }
                });
            }
            Kind::Head => {
                // how far along its row is, when there's more than shows
                let more = spans.get(n + 1).filter(|s| s.slides && s.end - s.start > sh.cols).map(|s| {
                    let seen = sh.seen(m.items, s, m.sel, focus);
                    format!("{} to {} of {}", seen.start - s.start + 1, seen.end - s.start, s.end - s.start)
                });
                heading(p, ctx, &first.label, more);
            }
            Kind::Chip(_) => {
                p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(8.0), row_gap: ctx.u(6.0), margin: UiRect::bottom(ctx.u(10.0)), flex_shrink: 0.0, ..default() }).with_children(|r| {
                    for i in sp.start..sp.end {
                        item(r, ctx, i, &m.items[i], i == m.sel, m.rows, false);
                    }
                });
            }
            Kind::Field { .. } => {
                p.spawn(Node { height: ctx.u(item_height(first, sh.wide - 30.0, Rows::Values, false, ctx.touch)), flex_shrink: 0.0, ..default() }).with_children(|r| search_row(r, ctx, m, "a name, a maker, or what it's about"));
            }
            _ => {
                p.spawn(Node { padding: UiRect::left(ctx.u(4.0)), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexStart, flex_shrink: 0.0, ..default() }).with_children(|r| item(r, ctx, sp.start, first, sp.start == m.sel, m.rows, false));
            }
        }
    }
}

/// What the chosen tile is, in a line or two, over the prompts.
fn about(p: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, sh: &Shelves) {
    p.spawn(Node { flex_direction: FlexDirection::Column, height: ctx.u(ABOUT), justify_content: JustifyContent::Center, flex_shrink: 0.0, overflow: Overflow::clip(), ..default() }).with_children(|a| {
        let Some((name, Kind::Place(_, t))) = m.items.get(m.sel).map(|i| (&i.label, &i.kind)) else { return };
        a.spawn((Text::new(name.clone()), ctx.round(15.0, 600), TextColor(INK), TextLayout::no_wrap()));
        // one line of it: the page has the rest
        let most = (sh.wide / (14.0 * 0.5)) as usize;
        let said = t.about.lines().next().unwrap_or_default();
        let said = if said.chars().count() > most { format!("{}...", said.chars().take(most.saturating_sub(3)).collect::<String>().trim_end()) } else { said.to_string() };
        a.spawn((Text::new(said), ctx.plain(14.0), TextColor(SOFT), TextLayout::no_wrap()));
    });
}

fn top(sh: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu) {
    sh.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, column_gap: ctx.u(20.0), flex_shrink: 0.0, margin: UiRect::bottom(ctx.u(14.0)), ..default() }).with_children(|t| {
        let long = m.title.chars().count() > 20;
        titled(t, ctx, m, if long { 26.0 } else { 36.0 });
        if let Some((pages, on)) = m.pages {
            tabs_across(t, ctx, pages, on);
        }
    });
}

/// A page of tiles filling the sheet.
pub fn page(sheet: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, sh: &Shelves, pics: &Pictures) {
    top(sheet, ctx, m);
    sheet.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, min_height: px(0), padding: UiRect::all(ctx.u(4.0)), margin: UiRect::all(ctx.u(-4.0)), ..default() }).with_children(|b| body(b, ctx, m, focus, sh, pics));
    about(sheet, ctx, m, sh);
}

/// The page of one game, world or thing: what to do with it, and what it is.
pub fn thing(sheet: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, focus: &Focus, key: &str, pics: &Pictures) {
    top(sheet, ctx, m);
    sheet.spawn(Node { column_gap: ctx.u(36.0), flex_grow: 1.0, min_height: px(0), ..default() }).with_children(|b| {
        b.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: px(0), min_width: px(0), min_height: ctx.least(), row_gap: ctx.u(row_gap(m.rows)), padding: UiRect::left(ctx.u(26.0)), ..default() }).with_children(|l| list(l, ctx, m));
        let Some(a) = discover::about(key, focus, pics.lib) else { return };
        let i = &a.item;
        let t = Tile { kind: discover::kind_word(i), badge: (i.playing > 0).then(|| (format!("{} PLAYING", i.playing), true)), cover: (i.cover && !i.code.is_empty()).then(|| (i.code.clone(), i.version)), here: a.here.clone(), ..default() };
        b.spawn((Node { flex_direction: FlexDirection::Column, width: ctx.u(PAGE_DETAIL), flex_shrink: 0.0, align_self: AlignSelf::FlexStart, border_radius: BorderRadius::all(ctx.u(16.0)), overflow: Overflow::clip(), ..default() }, BackgroundColor(white(0.05)))).with_children(|d| {
            tile_picture(d, ctx, &i.name, &t, pics, 96.0, None);
            d.spawn(Node { flex_direction: FlexDirection::Column, padding: UiRect::all(ctx.u(16.0)), row_gap: ctx.u(9.0), ..default() }).with_children(|w| {
                let by = if i.by.is_empty() { discover::kind_word(i) } else { format!("{} by {}", discover::kind_word(i), i.by) };
                w.spawn((Text::new(by.to_uppercase()), ctx.kicker(12.5, 1.2), TextColor(MINT)));
                let said: String = i.about.chars().take(360).collect();
                w.spawn((Text::new(said), ctx.plain(14.5), TextColor(SOFT)));
                w.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: ctx.u(6.0), row_gap: ctx.u(6.0), ..default() }).with_children(|f| {
                    for fact in discover::chips(&a, focus) {
                        f.spawn((Node { padding: UiRect::axes(ctx.u(8.0), ctx.u(4.0)), border_radius: BorderRadius::all(ctx.u(6.0)), ..default() }, BackgroundColor(white(0.08)))).with_child((Text::new(fact), ctx.plain(12.0), TextColor(SOFT)));
                    }
                });
                let liked: Vec<&str> = focus.discover.thing(&i.key).map(|t| {
                    let mut c: Vec<_> = t.chips.iter().filter(|c| *c.1 > 0).collect();
                    c.sort_by_key(|c| std::cmp::Reverse(*c.1));
                    c.iter().take(3).filter_map(|c| discover::SAYS.iter().find(|s| s.0 == c.0.as_str()).map(|s| s.1)).collect()
                }).unwrap_or_default();
                if !liked.is_empty() {
                    w.spawn((Text::new(format!("Players say: {}", liked.join(", "))), ctx.plain(13.0), TextColor(FAINT)));
                }
            });
        });
    });
}

/// How wide a page's picture and words are, before scaling.
pub const PAGE_DETAIL: f32 = 400.0;

/// The title's strip, along the bottom: what's going on right now.
pub fn strip(root: &mut ChildSpawnerCommands, ctx: &Ctx, m: &Menu, sh: &Shelves, pics: &Pictures) {
    let Some(at) = m.items.iter().position(|i| i.kind == Kind::Head) else { return };
    root.spawn(Node { position_type: PositionType::Absolute, left: ctx.u(AIR_LEFT), bottom: ctx.u(m.under - 8.0), flex_direction: FlexDirection::Column, ..default() }).with_children(|s| {
        heading(s, ctx, &m.items[at].label, None);
        s.spawn(Node { column_gap: ctx.u(GAP), ..default() }).with_children(|r| {
            for (n, it) in m.items.iter().enumerate().skip(at + 1) {
                tile(r, ctx, sh, n, it, n == m.sel, pics);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_shows_the_same_number_of_rows_all_the_way_down() {
        let tile = |shelf: bool| Item { label: "Game".into(), kind: Kind::Place(Act::Back, Box::new(Tile { shelf, ..default() })) };
        let head = |n: usize| Item { label: format!("Row {n}"), kind: Kind::Head };
        for win in [Vec2::new(1280.0, 720.0), Vec2::new(1152.0, 720.0), Vec2::new(960.0, 720.0), Vec2::new(1680.0, 720.0)] {
            let sh = Shelves::new(win, 1.0, false, false);
            let rows = |items: &[Item], sel: usize, first: &mut usize| {
                let (from, to) = sh.fit(items, sel, *first);
                *first = from;
                discover::lines(items, sh.cols)[from..to].iter().filter(|s| matches!(items[s.start].kind, Kind::Place(..))).count()
            };
            // rows that slide, each with a heading
            let sliding: Vec<Item> = (0..8).flat_map(|n| std::iter::once(head(n)).chain((0..9).map(move |_| tile(false)))).collect();
            let mut first = 0;
            for n in (0..8).chain((0..8).rev()) {
                assert_eq!(rows(&sliding, n * 10 + 1, &mut first), 3, "row {n} at {win}");
            }
            // and one long shelf under a single heading
            let shelf: Vec<Item> = std::iter::once(head(0)).chain((0..sh.cols * 8).map(|_| tile(true))).collect();
            let mut first = 0;
            for n in (0..8).chain((0..8).rev()) {
                assert_eq!(rows(&shelf, n * sh.cols + 1, &mut first), 3, "shelf {n} at {win}");
            }
        }
    }
}
