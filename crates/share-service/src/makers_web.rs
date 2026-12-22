//! The pages for `makers.rs`: how a creation is doing, asking to be featured,
//! videos on a game's page, and the page where staff answer all of it.

use axum::extract::{Form, Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use maud::{html, Markup};
use serde::Deserialize;

use crate::api::Shared;
use crate::codes;
use crate::db::{now, Account, Creation};
use crate::makers::Numbers;
use crate::market::{App, R};
use crate::web::{ago, day_of, fail_page, layout, moderator, need_me, page, parse_day, same_site, Page};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/c/{code}/numbers", get(numbers).post(ask))
        .route("/me/video/add", post(add_video))
        .route("/review/makers", get(staff).post(decide))
}

fn said(n: Option<i64>, what: &str) -> Markup {
    html! { span { (what) } span { @if let Some(n) = n { (n) "%" } @else { "not enough players yet" } } }
}

/// Players a day as bars, with the most and the last said in words.
fn chart(days: &[i64]) -> Markup {
    let most = days.iter().copied().max().unwrap_or(0).max(1);
    html! {
        div.bars role="img" aria-label={ "Players each day for four weeks: " (days.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")) } {
            @for (i, n) in days.iter().enumerate() {
                span title={ (n) " on " (day_of(now() - (days.len() - 1 - i) as i64 * 86400)) } style={ "height:" (if *n == 0 { 1 } else { (n * 100 / most).max(4) }) "%" } {}
            }
        }
        p.sub { "Four weeks, a bar a day. Most on one day: " (most.min(days.iter().copied().max().unwrap_or(0))) ". Today so far: " (days.last().copied().unwrap_or(0)) "." }
    }
}

async fn numbers(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let n = match app.numbers(&me, &code) {
        Ok(n) => n,
        Err(e) => return fail_page(&app, &p, e),
    };
    layout(&app, &p, &format!("How {} is doing", n.name), "", body(&n)).into_response()
}

fn body(n: &Numbers) -> Markup {
    html! {
        h1 { "How " (n.name) " is doing" }
        p.sub { a href={ "/c/" (n.code) } { "Its page" } " · version " (n.version) " · totals only: nobody's name is ever here. The dev bridge gives these to an AI helper with " code { "numbers" } "." }
        @for x in &n.notes { div.note { (x) } }
        div.two {
            div {
                h2 { "Players" }
                (chart(&n.days))
                @if n.rows.iter().any(|r| r.shown > 0) {
                    h2 { "Where they find it" }
                    div.scroll { table.nums {
                        tr { th { "Row" } th { "Seen" } th { "Opened" } th { "Played" } }
                        @for r in &n.rows { tr { td { (r.title) } td { (r.shown) } td { (r.opened) } td { (r.played) } } }
                    } }
                    p.sub { "The last four weeks." }
                }
                @if !n.says.is_empty() {
                    h2 { "Players say" }
                    ul.inlist { @for (w, x) in &n.says { li { (w) " " span.sub { (x) } } } }
                }
            }
            aside {
                div.box {
                    h4 { "In short" }
                    div.kv {
                        span { "Players this week" } span { (n.week) " (" (n.week_before) " the week before)" }
                        @if let Some(m) = n.minutes { span { "Minutes a day, each" } span { (m) } }
                        (said(n.back_next_day, "Back the next day"))
                        (said(n.back_in_a_week, "Back within a week"))
                        (said(n.left_at_once, "Left within a minute"))
                        (said(n.liked, "Liked it"))
                        span { "Thumbs counted" } span { (n.votes) }
                        span { "Favorites" } span { (n.favorites) " (" (n.favorites_week) " this week)" }
                        span { "Remixes" } span { (n.remixes) }
                        @if n.worlds > 0 { span { "In worlds and games" } span { (n.worlds) } }
                        @if let Some(v) = n.by_video { span { "Came by a video" } span { (v) } }
                        @for (why, x) in &n.reports { span { "Reported: " (why) } span { (x) } }
                    }
                    p.sub { "Times and thumbs are from our own servers, where they can be measured." }
                }
                @for (slug, theme) in &n.jams {
                    div.box {
                        h4 { "A jam it could be in" }
                        form method="post" action={ "/jams/" (slug) "/enter" } { input type="hidden" name="code" value=(n.code); button.btn type="submit" { "Enter it: " (theme) } }
                    }
                }
                @if n.listing == "listed" {
                    div.box {
                        h4 { "Ask to be featured" }
                        @match &n.featured {
                            Some(f) if f.state == "yes" => { p { "It's in the Featured row from " (day_of(f.starts)) " to " (day_of(f.ends)) "." } },
                            Some(f) if f.state == "waiting" => { p { "You asked for " (day_of(f.starts)) ". Staff will answer here." } },
                            other => {
                                @if let Some(f) = other { p { "Not this time: " (f.reason) } }
                                form.stack method="post" action={ "/c/" (n.code) "/numbers" } {
                                    label { "From" input type="date" name="starts" required; }
                                    label { "Why then?" input name="why" maxlength="300" required placeholder="A new version, a holiday, an event"; }
                                    button.btn type="submit" { "Ask for a week" }
                                }
                            }
                        }
                    }
                    div.box {
                        h4 { "Happy to be filmed" }
                        p.sub { "Each week we suggest a few games to people who make videos. Say in a line what's fun to film in yours. Leave it empty to stay out." }
                        form.stack method="post" action={ "/c/" (n.code) "/numbers" } {
                            input type="hidden" name="film" value="1";
                            input name="line" maxlength="120" value=(n.film) placeholder="The bridge gives way when you least expect it" aria-label="What's fun to film";
                            button.btn type="submit" { "Save" }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AskForm {
    starts: String,
    why: String,
    film: String,
    line: String,
}

/// Does something a page asked for and goes to another, or says why not.
fn done(app: &App, h: &HeaderMap, to: &str, f: impl FnOnce(&Account) -> R<()>) -> Response {
    let p = page(app, h);
    if let Err(r) = same_site(app, h) {
        return r;
    }
    let me = match need_me(app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match f(&me) {
        Ok(()) => Redirect::to(to).into_response(),
        Err(e) => fail_page(app, &p, e),
    }
}

async fn ask(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Form(f): Form<AskForm>) -> Response {
    let code = codes::clean(&code);
    done(&app, &h, &format!("/c/{code}/numbers"), |me| {
        if !f.film.is_empty() {
            return app.film_ok(me, &code, &f.line);
        }
        match parse_day(&f.starts) {
            Some(day) => app.ask_feature(me, &code, day, &f.why),
            None => crate::market::fail(400, "pick a day"),
        }
    })
}

/// The videos on a game's page. Links lead off to other sites, so they're
/// only for signed in players of 13 and over.
pub(crate) fn videos(app: &App, p: &Page, c: &Creation) -> Markup {
    let list = app.videos_of(c).unwrap_or_default();
    match &p.me {
        _ if list.is_empty() => html! {},
        Some(m) if m.young => html! {},
        None => html! { p.sub { (crate::web::count(list.len() as i64, "video")) " about it: " a href="/signin" { "sign in" } " to see them (13 and over)." } },
        Some(_) => html! {
            section.row {
                h2 { "Videos" }
                ul.inlist { @for v in &list { li { a href=(v.url) rel="nofollow noopener noreferrer" target="_blank" { (v.title) } span.sub { " by " (v.by) } } } }
                p.sub { "They open on another site. Their makers get perks from Potluck, and say what they really think." }
            }
        },
    }
}

/// What someone made for holidays, or kept from playing.
pub(crate) fn badges(app: &App, a: &Account, kind: &str) -> Markup {
    let list = app.keepsakes(&app.db(), &a.user_id, kind).unwrap_or_default();
    let mut said: Vec<(String, usize)> = vec![];
    for k in list {
        let name = potluck_catalog::theme(&k.theme).map_or("", |t| t.0);
        let text = format!("{name} {}", k.year);
        match said.iter_mut().find(|s| s.0 == text) {
            Some(s) => s.1 += 1,
            None => said.push((text, 1)),
        }
    }
    html! {
        @if !said.is_empty() {
            p.chips {
                @for (text, n) in &said {
                    span.chip { @if kind == "made" { "Made something for " (text) } @else { "Played " (text) @if *n > 1 { " · " (n) " games" } } }
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct VideoForm {
    code: String,
    url: String,
    title: String,
}

async fn add_video(State(app): State<Shared>, h: HeaderMap, Form(f): Form<VideoForm>) -> Response {
    done(&app, &h, "/me/video", |me| app.add_video(me, &f.code, &f.url, &f.title))
}

/// For a video creator's own page: sending a video in, and games worth filming.
pub(crate) fn filming(app: &App, me: &Account) -> Markup {
    let mine = app.my_videos(me).unwrap_or_default();
    let games = app.worth_filming(me).unwrap_or_default();
    html! {
        div.box style="max-width:640px" {
            h4 { "Your videos on a game's page" }
            p.sub { "Made one about a game someone made? Send it in. Once staff have seen it, it's on the game's page for players of 13 and over." }
            form.stack method="post" action="/me/video/add" {
                input name="code" required maxlength="12" autocomplete="off" placeholder="The game's code" aria-label="The game's code";
                input name="url" type="url" required maxlength="200" placeholder="https://" aria-label="The video's address";
                input name="title" required maxlength="80" placeholder="Its title" aria-label="Its title";
                button.btn type="submit" { "Send it in" }
            }
            @if !mine.is_empty() {
                ul.inlist { @for v in &mine { li { a href={ "/c/" (v.code) } { (v.game) } " · " (v.title) " " span.tag { (match v.state.as_str() { "yes" => "on its page", "no" => "not this one", _ => "waiting" }) } } } }
            }
        }
        @if !games.is_empty() {
            div.box style="max-width:640px" {
                h4 { "Worth filming this week" }
                ul.inlist { @for (c, line) in &games { li { a href={ "/c/" (c.code) } { b { (c.name) } } " by " (c.maker) @if !line.is_empty() { " · " (line) } } } }
                p.sub { "Leaning toward good games few people have seen yet. New ones each week." }
            }
        }
    }
}

fn why_flagged(why: &str) -> &'static str {
    match why {
        "new_accounts" => "Votes from new accounts",
        "new_favorites" => "Favorites from new accounts",
        "burst" => "Many votes at once",
        "only_this" => "Voters who play nothing else",
        "reports" => "Reported by several people",
        "held" => "Votes held",
        _ => "Look at this",
    }
}

async fn staff(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    if let Err(r) = moderator(&app, &p) {
        return r;
    }
    let got = (|| -> R<_> { Ok((app.feature_asks()?, app.videos_waiting()?, app.flags()?, due(&app)?)) })();
    let (asks, videos, flags, due) = match got {
        Ok(g) => g,
        Err(e) => return fail_page(&app, &p, e),
    };
    let act = |what: &str, id: &str, label: &str| html! { form.inline method="post" action="/review/makers" { input type="hidden" name="what" value=(what); input type="hidden" name="id" value=(id); button.btn type="submit" { (label) } } };
    let body = html! {
        h1 { "Featuring, videos and votes" }
        p.sub { a href="/review" { "Back to the review queue" } }
        h2 { "Votes to look at" }
        @if flags.is_empty() { p.sub { "Nothing looks arranged." } }
        ul.rows { @for f in &flags { li {
            a href={ "/c/" (f.game) } { b { (f.game) } }
            span.tag.warn { (why_flagged(&f.why)) }
            span.sub { (f.detail) }
            @if f.why != "reports" {
                @if f.held > 0 { (act("count", &f.game, "Let them count")) (act("drop", &f.game, "Throw out votes since then")) }
                @else { (act("fine", &f.game, "It's fine")) (act("hold", &f.game, "Hold its votes")) }
            }
            span.when { (ago(f.at)) @if f.held > 0 { " · held since " (day_of(f.held)) } }
        } } }
        h2 { "Asking to be featured" }
        @if asks.is_empty() { p.sub { "Nobody is waiting." } }
        ul.rows { @for a in &asks { li {
            a href={ "/c/" (a.creation.code) } { b { (a.creation.name) } }
            span { "by " (a.creation.maker) " · from " (day_of(a.starts)) }
            span.sub { (a.why) }
            (act("feature", &a.id.to_string(), "Feature it"))
            form.inline method="post" action="/review/makers" { input type="hidden" name="what" value="no_feature"; input type="hidden" name="id" value=(a.id); input name="reason" required maxlength="200" placeholder="Why not, for the maker" aria-label="Why not"; button.btn type="submit" { "Not this time" } }
        } } }
        h2 { "Videos" }
        @if videos.is_empty() { p.sub { "Nothing to watch." } }
        ul.rows { @for v in &videos { li {
            a href=(v.url) rel="nofollow noopener noreferrer" target="_blank" { b { (v.title) } }
            span { "by " (v.by) " about " a href={ "/c/" (v.code) } { (v.game) } }
            (act("video", &v.id.to_string(), "Put it on the page"))
            (act("no_video", &v.id.to_string(), "Not this one"))
        } } }
        h2 { "Holiday jams" }
        p.sub { "A holiday's jam opens eight weeks before its row does, so there's time to make something. It runs beside the week's jam." }
        ul.rows { @for (theme, name, from) in &due { li {
            b { (name) } span { "its row starts " (day_of(*from)) }
            (act("jam", &format!("{theme}:{}", crate::discover::year_of(*from)), "Announce its jam"))
        } } }
        @if due.is_empty() { p.sub { "None is near without one." } }
    };
    layout(&app, &p, "Featuring, videos and votes", "", body).into_response()
}

/// Holidays near enough for a jam that haven't one: (theme, name, when its
/// row starts).
fn due(app: &App) -> R<Vec<(String, String, i64)>> {
    let t = now();
    let have = app.jams()?;
    let db = app.db();
    let mut v = vec![];
    for (theme, name, sort) in potluck_catalog::THEMES {
        if *sort != potluck_catalog::Sort::Holiday {
            continue;
        }
        for y in [crate::discover::year_of(t), crate::discover::year_of(t) + 1] {
            let Some((from, _)) = crate::discover::window(&db, theme, y)? else { continue };
            if t < from && from < t + crate::jams::ANNOUNCED + 7 * crate::limits::DAY && !have.iter().any(|j| j.holiday == *theme && j.ends > t) {
                v.push((theme.to_string(), name.to_string(), from));
            }
        }
    }
    v.sort_by_key(|x| x.2);
    Ok(v)
}

#[derive(Deserialize)]
struct DecideForm {
    what: String,
    id: String,
    #[serde(default)]
    reason: String,
}

async fn decide(State(app): State<Shared>, h: HeaderMap, Form(f): Form<DecideForm>) -> Response {
    done(&app, &h, "/review/makers", |me| {
        let id = || f.id.parse::<i64>().unwrap_or(0);
        match f.what.as_str() {
            "feature" => app.decide_feature(me, id(), true, ""),
            "no_feature" => app.decide_feature(me, id(), false, &f.reason),
            "video" => app.decide_video(me, id(), true),
            "no_video" => app.decide_video(me, id(), false),
            "jam" => {
                let (theme, year) = f.id.split_once(':').unwrap_or(("", ""));
                app.holiday_jam(me, theme, year.parse().unwrap_or(0)).map(|_| ())
            }
            _ => app.settle_votes(me, &f.id, &f.what),
        }
    })
}
