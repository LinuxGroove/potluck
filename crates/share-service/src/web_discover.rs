//! The market's front page and what a game's page says about playing it:
//! the same rows the game's Discover shows (`discover.rs`), a creation's
//! genres, themes and thumbs, and the page where staff put rows together
//! and move holidays.

use crate::api::Shared;
use crate::db::{self, Creation};
use crate::discover::{Item, Shelf, CHIPS};
use crate::market::App;
use crate::web::{count, day_of, fail_page, head, layout, moderator, page, parse_day, same_site, until, Page};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use maud::{html, Markup};
use potluck_catalog::{genre, players_text, theme, Sort, GENRES, THEMES};
use serde::Deserialize;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/make", get(make))
        .route("/c/{code}/vote", post(vote))
        .route("/review/rows", get(rows).post(save_row))
        .route("/review/holiday", post(save_holiday))
}

/// A thing in a row: a link to its page, or, for Potluck's own, what it is
/// and who's in it.
fn tile(i: &Item) -> Markup {
    let badge = match i.badge.as_str() {
        "official" => "On our servers",
        "arcade" => "In the Arcade",
        "new" => "New",
        "updated" => "Updated",
        "pick" => "Staff pick",
        t => theme(t).map(|t| t.0).unwrap_or(""),
    };
    let inside = html! {
        @if i.cover { img.cover src={ "/cover/" (if i.code.is_empty() { &i.key } else { &i.code }) "?v=" (i.updated) } alt="" loading="lazy"; }
        @else { span.cover.none aria-hidden="true" { (i.name.chars().next().unwrap_or(' ')) } }
        @if !badge.is_empty() { span.tag.badge { (badge) } }
        h3 { (i.name) }
        div.by { "by " (i.by) }
        div.stats {
            @if i.playing > 0 { span.live { (i.playing) " playing" } }
            @if let Some(n) = i.liked { span { (n) "% liked it" } }
            @if i.players.1 > 0 && i.play == "round" { span { (players_text((i.players.0.max(1) as u32, i.players.1 as u32))) } }
            @if i.play.is_empty() && i.worlds > 0 { span { "in " (count(i.worlds, "world")) } }
        }
    };
    html! {
        @if i.code.is_empty() { div.card.tile { (inside) } } @else { a.card.tile href={ "/c/" (i.code) } { (inside) } }
    }
}

async fn make(State(app): State<Shared>, h: HeaderMap) -> Response {
    home(&app, &page(&app, &h), "make").await
}

/// The front page: rows of things to play, or to make with.
pub(crate) async fn home(app: &App, p: &Page, tab: &str) -> Response {
    let young = p.me.as_ref().is_some_and(|m| m.young);
    let got = match app.discover(young, tab, &crate::api::live(app, young).await) {
        Ok(g) => g,
        Err(e) => return fail_page(app, p, e),
    };
    let making = tab == "make";
    let jams = app.running_jams().unwrap_or_default();
    let body = html! {
        @for j in &jams {
            a.jamband href={ "/jams/" (j.slug) } {
                span.kind { @if j.holiday.is_empty() { "This week's jam" } @else { "Holiday jam" } } " " b { (j.theme) } " " span.sub { "ends " (until(j.ends)) }
            }
        }
        @if let Some(hol) = got.holiday.as_ref().filter(|_| !making) {
            div.jamband { span.kind { (hol.name) } " " b { "Holiday games are on" } " " span.sub { "until " (day_of(hol.ends)) } }
        }
        h1 { @if making { "Make and collect" } @else { "Play" } }
        p.sub { @if making { "Creatures, blocks, items and more, made by players. Add them to your own worlds and games." } @else { "Games and worlds people made, and Potluck's own. Open one in the game to play it." } }
        @if got.rows.is_empty() {
            div.empty { "Nothing here yet. Share something from the game and it can be the first." }
        }
        @for r in &got.rows {
            section.row {
                h2 { (r.title) }
                @if !r.about.is_empty() { p.sub { (r.about) } }
                div.tiles { @for i in &r.items { (tile(i)) } }
            }
        }
        @if got.more { p { a.btn href="/?sort=trending" { "See everything" } } }
    };
    layout(app, p, if making { "Make and collect" } else { "Play" }, "", body).into_response()
}

/// What a creation's page says about playing it: genres, themes, how many
/// can play, how many are in it, and thumbs.
pub(crate) async fn facts(app: &App, p: &Page, c: &Creation) -> Markup {
    let young = p.me.as_ref().is_some_and(|m| m.young);
    let Ok(v) = app.thing(p.me.as_ref(), young, &c.code, &crate::api::live(app, young).await) else { return html! {} };
    let i: Item = serde_json::from_value(v["item"].clone()).unwrap_or_default();
    let plays = c.minigame || matches!(c.kind.as_str(), "game" | "world");
    let voted = v["me"]["vote"].as_bool();
    let can_vote = v["me"]["played"] == true && v["me"]["mine"] != true;
    let also: Vec<Item> = serde_json::from_value(v["also"].clone()).unwrap_or_default();
    html! {
        div.chips {
            @for g in &i.genres { @if let Some(n) = genre(g) { span.chip { (n) } } }
            @for t in &i.themes { @if let Some((n, _)) = theme(t) { span.chip { (n) } } }
            @if plays && i.players.1 > 0 { span.chip { (players_text((i.players.0.max(1) as u32, i.players.1 as u32))) } }
            @if plays && i.minutes > 0 { span.chip { "about " (i.minutes) " min" } }
            @if i.playing > 0 { span.chip.on { (i.playing) " playing now" } }
            @if let Some(n) = i.liked { span.chip { (n) "% liked it" } }
        }
        @if can_vote {
            form.vote method="post" action={ "/c/" (c.code) "/vote" } {
                span { @if voted.is_some() { "Your thumb" } @else { "You've played this. Did you like it?" } }
                button.btn.pri[voted == Some(true)] type="submit" name="up" value=(if voted == Some(true) { "" } else { "1" }) { "Yes" }
                button.btn.pri[voted == Some(false)] type="submit" name="up" value=(if voted == Some(false) { "" } else { "0" }) { "Not for me" }
            }
        }
        @if let Some(said) = v["chips"].as_object().filter(|m| !m.is_empty()) {
            p.sub { "Players say: " @for (n, (k, x)) in said.iter().enumerate() { @if n > 0 { ", " } (CHIPS.iter().find(|c| c.0 == k).map(|c| c.1).unwrap_or(k)) " (" (x) ")" } }
        }
        @if !also.is_empty() {
            section.row { h2 { "Players of this also play" } div.tiles { @for i in &also { (tile(i)) } } }
        }
    }
}

#[derive(Deserialize)]
struct VoteForm {
    #[serde(default)]
    up: String,
}

async fn vote(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Form(f): Form<VoteForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let Some(me) = &p.me else { return Redirect::to("/signin").into_response() };
    let up = match f.up.as_str() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    match app.vote(me, &code, up, &[]) {
        Ok(_) => Redirect::to(&format!("/c/{}", crate::codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

// ---------- staff: rows and holidays ----------

async fn rows(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    if let Err(r) = moderator(&app, &p) {
        return r;
    }
    let year = crate::discover::year_of(db::now());
    let got = (|| -> crate::market::R<_> {
        let db = app.db();
        let mut days = vec![];
        for (key, name, sort) in THEMES {
            if *sort == Sort::Holiday {
                days.push((*key, *name, crate::discover::window(&db, key, year)?));
            }
        }
        days.sort_by_key(|d| d.2);
        Ok((crate::discover::shelves(&db)?, days))
    })();
    let (shelves, days) = match got {
        Ok(g) => g,
        Err(e) => return fail_page(&app, &p, e),
    };
    let day = |t: i64| if t == 0 { String::new() } else { iso(t) };
    let form = |s: &Shelf, new: bool| {
        html! {
            form.stack.box method="post" action="/review/rows" {
                h4 { @if new { "A new row" } @else { (s.title) } }
                @if !new { input type="hidden" name="slug" value=(s.slug); }
                label.field { "Title" input name="title" value=(s.title) maxlength="40" required; }
                label.field { "A few words about it (optional)" input name="about" value=(s.about) maxlength="120"; }
                label.field { "Codes, with spaces between (base:bedwars for one of Potluck's own; none takes the row away)" textarea name="items" rows="2" { (s.items) } }
                label.field { "Where" select name="tab" { option value="play" selected[s.tab != "make"] { "Play" } option value="make" selected[s.tab == "make"] { "Make and collect" } } }
                label.field { "From (optional)" input type="date" name="starts" value=(day(s.starts)); }
                label.field { "Until (optional)" input type="date" name="ends" value=(day(s.ends)); }
                label.field { "Place: lower comes first" input type="number" name="place" value=(s.place); }
                button.btn.pri type="submit" { @if new { "Add the row" } @else { "Save" } }
            }
        }
    };
    let body = html! {
        h1 { "Rows and holidays" }
        p.sub { "Rows staff put together show on the Play and Make and collect pages, here and in the game. " a href="/review" { "Back to the review queue" } }
        div.boards {
            @for s in &shelves { (form(s, false)) }
            (form(&Shelf::default(), true))
        }
        h2 { "Holidays in " (year) }
        p.sub { "While one is on, its games get a row of their own at the top. Clear both dates to go back to the usual ones." }
        div.boards {
            @for (key, name, w) in &days {
                form.stack.box method="post" action="/review/holiday" {
                    h4 { (name) }
                    input type="hidden" name="theme" value=(key);
                    input type="hidden" name="year" value=(year);
                    label.field { "From" input type="date" name="starts" value=(w.map(|w| day(w.0)).unwrap_or_default()); }
                    label.field { "Until" input type="date" name="ends" value=(w.map(|w| day(w.1)).unwrap_or_default()); }
                    button.btn type="submit" { "Save" }
                }
            }
        }
        p.sub { "Genres a maker can pick: " (GENRES.iter().map(|g| g.1).collect::<Vec<_>>().join(", ")) "." }
        (head(&p.me.as_ref().map(|m| m.handle.clone()).unwrap_or_default(), 18))
    };
    layout(&app, &p, "Rows and holidays", "", body).into_response()
}

/// `2026-12-22`, as a date field wants it.
fn iso(t: i64) -> String {
    let y = crate::discover::year_of(t);
    let mut d = t.div_euclid(86400) - crate::discover::days(y, 1, 1);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    for (m, n) in [31, 28 + leap as i64, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31].into_iter().enumerate() {
        if d < n {
            return format!("{y:04}-{:02}-{:02}", m + 1, d + 1);
        }
        d -= n;
    }
    String::new()
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RowForm {
    slug: String,
    title: String,
    about: String,
    items: String,
    tab: String,
    starts: String,
    ends: String,
    place: i64,
}

async fn save_row(State(app): State<Shared>, h: HeaderMap, Form(f): Form<RowForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let m = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let s = Shelf { slug: f.slug, title: f.title, about: f.about, items: f.items, tab: f.tab, starts: parse_day(&f.starts).unwrap_or(0), ends: parse_day(&f.ends).unwrap_or(0), place: f.place };
    match app.set_shelf(&m, &s) {
        Ok(()) => Redirect::to("/review/rows").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize)]
struct HolidayForm {
    theme: String,
    year: i64,
    #[serde(default)]
    starts: String,
    #[serde(default)]
    ends: String,
}

async fn save_holiday(State(app): State<Shared>, h: HeaderMap, Form(f): Form<HolidayForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let m = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.set_holiday(&m, &f.theme, f.year, parse_day(&f.starts).zip(parse_day(&f.ends))) {
        Ok(()) => Redirect::to("/review/rows").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_field_reads_back_what_it_shows() {
        for d in ["2026-01-01", "2026-12-31", "2028-02-29", "2027-03-01"] {
            assert_eq!(iso(parse_day(d).unwrap()), d);
        }
    }
}
