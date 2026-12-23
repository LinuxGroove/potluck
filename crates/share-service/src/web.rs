//! The web market's pages: Explore, a creation's page (code, versions,
//! remixes, suggested changes), makers, signing in from the game, and the
//! review queue for moderators. Everything shared to Everyone can be read
//! without signing in.

use std::collections::BTreeMap;

use axum::body::Body;
use axum::extract::{Form, Path, Query, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use maud::{html, Markup, PreEscaped, DOCTYPE};
use crate::sql::{params, OptionalExtension};
use serde::Deserialize;

use crate::api::Shared;
use crate::avatar::{self, Avatar};
use crate::checks::Check;
use crate::codes::{self, pretty};
use crate::db::{self, now, Account, Creation};
use crate::highlight;
use crate::market::{App, Fail, Manifest};

const CSS: &str = include_str!("../market/market.css");
const JS: &str = include_str!("../market/market.js");
const PIECE_JS: &str = include_str!("../market/piece.js");
const LOGO: &[u8] = include_bytes!("../market/logo-400.webp");
const ICON: &[u8] = include_bytes!("../market/icon-32.png");
const BUNGEE: &[u8] = include_bytes!("../market/Bungee-Regular.woff2");
const BARLOW_MEDIUM: &[u8] = include_bytes!("../market/Barlow-Medium.woff2");
const BARLOW_SEMIBOLD: &[u8] = include_bytes!("../market/Barlow-SemiBold.woff2");
pub(crate) const COOKIE: &str = "potluck";

/// A file the pages carry with them, cached for a day.
fn asset(kind: &'static str, bytes: &'static [u8]) -> axum::routing::MethodRouter<Shared> {
    get(move || async move { ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=86400")], bytes) })
}

/// What the console's own listener needs from the market's pages: the
/// stylesheet, script, fonts and pictures.
pub fn assets() -> Router<Shared> {
    Router::new()
        .route("/static/market.css", get(|| async { ([(header::CONTENT_TYPE, "text/css"), (header::CACHE_CONTROL, "public, max-age=3600")], CSS) }))
        .route("/static/market.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript"), (header::CACHE_CONTROL, "public, max-age=3600")], JS) }))
        .route("/static/potluck.webp", asset("image/webp", LOGO))
        .route("/static/icon.png", asset("image/png", ICON))
        .route("/static/Bungee-Regular.woff2", asset("font/woff2", BUNGEE))
        .route("/static/Barlow-Medium.woff2", asset("font/woff2", BARLOW_MEDIUM))
        .route("/static/Barlow-SemiBold.woff2", asset("font/woff2", BARLOW_SEMIBOLD))
}

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/", get(explore))
        .route("/static/market.css", get(|| async { ([(header::CONTENT_TYPE, "text/css"), (header::CACHE_CONTROL, "public, max-age=3600")], CSS) }))
        .route("/static/market.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript"), (header::CACHE_CONTROL, "public, max-age=3600")], JS) }))
        .route("/static/piece.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript"), (header::CACHE_CONTROL, "public, max-age=3600")], PIECE_JS) }))
        .route("/pieces", get(pieces_page))
        .route("/pieces/{id}", get(piece_page))
        .route("/static/potluck.webp", asset("image/webp", LOGO))
        .route("/static/icon.png", asset("image/png", ICON))
        .route("/static/Bungee-Regular.woff2", asset("font/woff2", BUNGEE))
        .route("/static/Barlow-Medium.woff2", asset("font/woff2", BARLOW_MEDIUM))
        .route("/static/Barlow-SemiBold.woff2", asset("font/woff2", BARLOW_SEMIBOLD))
        .route("/c/{code}", get(creation))
        .route("/c/{code}/v/{n}", get(version))
        .route("/c/{code}/s/{id}", get(suggestion))
        .route("/c/{code}/star", post(star))
        .route("/c/{code}/all-ages", post(all_ages))
        .route("/c/{code}/back", post(go_back))
        .route("/c/{code}/remix", post(remix))
        .route("/c/{code}/report", post(report))
        .route("/c/{code}/s/{id}/merge", post(merge))
        .route("/c/{code}/s/{id}/close", post(close))
        .route("/{who}", get(maker))
        .route("/{who}/follow", post(follow))
        .route("/signin", get(signin_help))
        .route("/signin/{ticket}", get(signin))
        .route("/signout", post(signout))
        .route("/me", get(me))
        .route("/me/invite", post(invite))
        .route("/me/profile", get(profile).post(save_profile))
        .route("/me/servers", get(my_servers).post(add_server))
        .route("/me/servers/{id}/remove", post(remove_server))
        .route("/me/devices", get(my_devices))
        .route("/me/devices/code", post(device_code))
        .route("/me/devices/{id}/unlink", post(unlink_device))
        .route("/me/devices/{id}/rename", post(rename_device))
        .route("/me/recovery", post(make_recovery))
        .route("/jams", get(jams_page).post(make_jam))
        .route("/boards", get(boards_page))
        .route("/jams/{slug}", get(jam_page))
        .route("/jams/{slug}/enter", post(enter_jam))
        .route("/jams/{slug}/leave", post(leave_jam))
        .route("/servers", get(servers_page))
        .route("/w/{code}", get(world_page))
        .route("/servers/{id}/hide", post(hide_server))
        .route("/avatar/{file}", get(avatar))
        .route("/review", get(review))
        .route("/review/{id}", get(review_item).post(decide))
        .route("/review/piece/{id}", post(decide_piece))
        .route("/review/maker", post(maker_flag))
        .route("/review/pause", post(pause_account))
        .route("/review/invites", post(make_invites))
        .route("/git/{owner}/{repo}/{*rest}", get(git).post(git))
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
}

// ---------- pieces ----------

pub(crate) struct Page {
    pub(crate) me: Option<Account>,
    /// A page of the fleet's console, which may be served where the market's
    /// own pages aren't: it has a header of its own.
    pub(crate) console: bool,
}

fn session(h: &HeaderMap) -> Option<String> {
    let cookies = h.get(header::COOKIE)?.to_str().ok()?;
    cookies.split(';').find_map(|c| c.trim().strip_prefix(&format!("{COOKIE}="))).map(|s| s.to_string())
}

pub(crate) fn page(app: &App, h: &HeaderMap) -> Page {
    let me = session(h).as_deref().and_then(|s| app.web_account(s));
    Page { me, console: false }
}

/// A form post must come from the market's own pages.
pub(crate) fn same_site(app: &App, h: &HeaderMap) -> Result<(), Response> {
    let from = h.get(header::ORIGIN).or_else(|| h.get(header::REFERER)).and_then(|v| v.to_str().ok()).unwrap_or("");
    let ours = |want: &str| from == want || from.starts_with(&format!("{want}/"));
    if ours(&app.cfg.public_url) || app.cfg.console_origin().is_some_and(|c| ours(&c)) {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "that form didn't come from the market").into_response())
    }
}


pub(crate) fn layout(app: &App, p: &Page, title: &str, q: &str, body: Markup) -> Html<String> {
    layout_with(app, p, title, q, None, body)
}

/// What a link preview and a search engine see of a page.
pub(crate) struct Social {
    pub description: String,
    /// The picture's path on the market, if it has one.
    pub image: Option<String>,
    /// False keeps the page out of search engines.
    pub index: bool,
}

pub(crate) fn layout_with(app: &App, p: &Page, title: &str, q: &str, social: Option<Social>, body: Markup) -> Html<String> {
    let base = app.cfg.public_url.trim_end_matches('/').to_string();
    Html(
        html! {
            (DOCTYPE)
            html lang="en" {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width, initial-scale=1";
                    title { (title) " · Potluck market" }
                    meta property="og:site_name" content="Potluck market";
                    meta property="og:title" content=(title);
                    @if let Some(s) = &social {
                        meta name="description" content=(s.description);
                        meta property="og:description" content=(s.description);
                        meta property="og:type" content="article";
                        @if let Some(i) = &s.image { meta property="og:image" content={ (base) (i) }; meta name="twitter:card" content="summary_large_image"; }
                        @if !s.index { meta name="robots" content="noindex"; }
                    }
                    link rel="icon" type="image/png" href="/static/icon.png";
                    link rel="preload" href="/static/Bungee-Regular.woff2" as="font" type="font/woff2" crossorigin;
                    link rel="stylesheet" href="/static/market.css";
                    script src="/static/market.js" defer {}
                }
                body {
                    @if p.console {
                        header.top {
                            a.logo href="/fleet" aria-label="The fleet's console" { img src="/static/potluck.webp" alt="Potluck" width="114" height="44"; }
                            nav.top {
                                a href="/fleet" { "Fleet" }
                                a href="/fleet/testing" { "Testing" }
                                a href="/fleet/video" { "Video creators" }
                                a href="/fleet/shop" { "Offers" }
                                a href="/fleet/audit" { "Who did what" }
                                a href=(app.cfg.public_url) { "Market" }
                            }
                        }
                    } @else {
                    header.top {
                        a.logo href="/" aria-label="Potluck market" { img src="/static/potluck.webp" alt="Potluck" width="114" height="44"; }
                        form.search action="/" method="get" role="search" {
                            input type="search" name="q" value=(q) placeholder="Search creations, makers and code" aria-label="Search";
                        }
                        nav.top {
                            a href="/" { "Play" }
                            a href="/make" { "Make and collect" }
                            a href="/?sort=new" { "New" }
                            a href="/pieces" { "Pieces" }
                            a href="/boards" { "Boards" }
                            a href="/jams" { "Jams" }
                            a href="/servers" { "Servers" }
                        }
                        div.who {
                            @match &p.me {
                                Some(me) => {
                                    @if me.moderator { a.btn href="/review" { "Review" } }
                                    a.btn href="/me" { (head(&me.handle, 22)) (me.name) }
                                }
                                None => { a.btn href="/signin" { "Sign in" } }
                            }
                        }
                    }
                    }
                    main { (body) }
                    footer {
                        "Creations are shared by the people who made them, under the license each one names. "
                        a href=(app.cfg.public_url) { "Potluck" } " is made by The LinuxGroove team."
                    }
                }
            }
        }
        .into_string(),
    )
}

/// A small copy button: puts `value` on the clipboard (market.js). `what` names
/// it for screen readers, as in "Copy world code".
pub fn copy_btn(value: &str, what: &str) -> Markup {
    html! {
        button.copybtn type="button" data-copy=(value) aria-label={ "Copy " (what) } title={ "Copy " (what) } {
            svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" focusable="false" {
                rect x="9" y="9" width="11" height="11" rx="2.5" {}
                path d="M5 15V6.5A2.5 2.5 0 0 1 7.5 4H15" {}
            }
            span.sr role="status" {}
        }
    }
}

pub(crate) fn error_page(app: &App, p: &Page, status: u16, message: &str) -> Response {
    let s = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (s, layout(app, p, "Not here", "", html! { div.empty { h1 { "Not here" } p { (message) } p { @if p.console { a.btn href="/fleet" { "Back to the fleet" } } @else { a.btn href="/" { "Back to Explore" } } } } })).into_response()
}

pub(crate) fn fail_page(app: &App, p: &Page, f: Fail) -> Response {
    error_page(app, p, f.status, &f.message)
}

/// "1 star", "2 stars", "1 remix", "3 remixes".
pub fn count(n: i64, one: &str) -> String {
    match (n, one.ends_with('x') || one.ends_with('s')) {
        (1, _) => format!("1 {one}"),
        (_, true) => format!("{n} {one}es"),
        _ => format!("{n} {one}s"),
    }
}

pub fn ago(t: i64) -> String {
    let d = (now() - t).max(0);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86399 => format!("{} h ago", d / 3600),
        86400..=2_591_999 => format!("{} days ago", d / 86400),
        _ => format!("{} months ago", d / 2_592_000),
    }
}

fn card(c: &Creation) -> Markup {
    html! {
        a.card href={ "/c/" (c.code) } {
            @if !c.cover.is_empty() { img.cover src={ "/cover/" (c.code) "?v=" (&c.cover[..8]) } alt="" loading="lazy"; }
            span.kind { (c.kind) } " " span.codechip { (pretty(&c.code)) }
            @if c.all_ages { " " span.tag.ok { "all ages" } }
            h3 { (c.name) }
            div.by { (head(&c.handle, 18)) "by " (c.maker) }
            @if !c.about.is_empty() { p { (c.about) } }
            div.stats { span { (count(c.stars, "star")) } span { (count(c.plays, "play")) } span { (count(c.remixes, "remix")) } }
        }
    }
}

/// A maker's block head, drawn by /avatar/HANDLE.svg.
pub(crate) fn head(handle: &str, size: u32) -> Markup {
    html! { img.face src={ "/avatar/" (handle) ".svg" } width=(size) height=(size) alt=""; }
}

fn checks_list(checks: &[Check]) -> Markup {
    html! {
        ul.checks {
            @for c in checks {
                li class=(c.result) { span { b { (c.name) } " · " (c.note) } }
            }
        }
    }
}

fn listing_note(c: &Creation, latest_state: &str, mine: bool) -> Markup {
    html! {
        @match (c.listing.as_str(), latest_state) {
            ("removed", _) => div.note.bad { "This creation was taken down." },
            ("draft", s) if s != "held" => div.note.warn { "A draft: only its maker's friends can load it, until " (crate::console::utc(c.expires).chars().take(10).collect::<String>()) "." },
            ("hidden", _) => div.note.bad { "Hidden while a moderator looks at reports about it." },
            (_, "held") if mine => div.note.bad { "Your newest version didn't pass its checks, so nobody else can load it yet. See Checks below." },
            ("waiting", _) if mine => div.note.warn { "A moderator will look at this before it's listed on the market. Anyone with the code can load it now." },
            ("unlisted", _) if mine => div.note.ok { "Shared with anyone who has the code. It isn't listed on the market." },
            _ => {}
        }
    }
}

// ---------- Explore ----------

#[derive(Deserialize, Default)]
struct ExploreQ {
    #[serde(default)]
    sort: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    q: String,
    /// "all": only creations checked for all ages
    #[serde(default)]
    ages: String,
}

async fn explore(State(app): State<Shared>, h: HeaderMap, Query(q): Query<ExploreQ>) -> Response {
    let p = page(&app, &h);
    if q.sort.is_empty() && q.kind.is_empty() && q.q.is_empty() && q.ages.is_empty() {
        return crate::web_discover::home(&app, &p, "play").await;
    }
    let list = {
        let db = app.db();
        let order = match q.sort.as_str() {
            "new" => "c.created DESC",
            "remixed" => "c.remixes DESC, c.stars DESC",
            _ => "(c.stars * 3 + c.plays + c.remixes * 5 + 1) * 1.0 / ((extract(epoch FROM now()) - c.updated) / 86400.0 + 2) DESC",
        };
        let kind = if crate::checks::KINDS.contains(&q.kind.as_str()) { q.kind.clone() } else { String::new() };
        let fts = db::search_query(&q.q);
        let ages = if q.ages == "all" { "AND EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.all_ages = 1 AND v.state = 'ok')" } else { "" };
        let r = if !fts.is_empty() {
            db::creations_where(&db, &format!("JOIN search s ON s.code = c.code WHERE c.listing = 'listed' AND s.doc @@ to_tsquery('simple', ?1) AND (?2 = '' OR c.kind = ?2) {ages} ORDER BY ts_rank(s.doc, to_tsquery('simple', ?1)) DESC LIMIT 60"), &[&fts, &kind])
        } else {
            db::creations_where(&db, &format!("WHERE c.listing = 'listed' AND (?1 = '' OR c.kind = ?1) {ages} ORDER BY {order} LIMIT 60"), &[&kind])
        };
        match r {
            Ok(l) if q.ages == "all" => l.into_iter().map(|c| c.checked()).collect(),
            Ok(l) => l,
            Err(e) => return fail_page(&app, &p, e.into()),
        }
    };
    let sort = if q.sort.is_empty() { "trending" } else { q.sort.as_str() };
    let all_ages = q.ages == "all";
    let href_ages = |s: &str, k: &str, all: bool| {
        let mut u = format!("/?sort={s}");
        if !k.is_empty() {
            u.push_str(&format!("&kind={k}"));
        }
        if all {
            u.push_str("&ages=all");
        }
        u
    };
    let href = |s: &str, k: &str| href_ages(s, k, all_ages);
    let jam = app.current_jam().ok().flatten();
    let body = html! {
        @if let Some(j) = &jam {
            @if q.q.is_empty() {
                a.jamband href={ "/jams/" (j.slug) } {
                    span.kind { "This week's jam" } " " b { (j.theme) } " " span.sub { "ends " (until(j.ends)) }
                }
            }
        }
        @if !q.q.is_empty() {
            h1 { "Creations matching \u{201c}" (q.q) "\u{201d}" }
        } @else {
            h1 { "Things people made" }
            p.sub { "Every creature, block and mini game here is a creation you can open in Potluck, look inside, remix and share." }
        }
        div.chips {
            @for (s, label) in [("trending", "Trending"), ("new", "New"), ("remixed", "Most remixed")] {
                a.chip.on[sort == s] href=(href(s, &q.kind)) { (label) }
            }
            span { " " }
            a.chip.on[q.kind.is_empty()] href=(href(sort, "")) { "Everything" }
            @for k in crate::checks::KINDS {
                a.chip.on[q.kind == *k] href=(href(sort, k)) { (k) "s" }
            }
            span { " " }
            a.chip.on[all_ages] href=(href_ages(sort, &q.kind, !all_ages)) title="Creations a moderator looked at and found fine for players of every age" { "Checked for all ages" }
        }
        @if list.is_empty() {
            div.empty { "Nothing here yet. Share something from the game and it can be the first." }
        } @else {
            div.grid { @for c in &list { (card(c)) } }
        }
    };
    layout(&app, &p, "Explore", &q.q, body).into_response()
}

// ---------- a creation ----------

#[derive(Deserialize, Default)]
struct CreationQ {
    #[serde(default)]
    tab: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    v: Option<i64>,
    #[serde(default)]
    done: String,
}

fn can_see(c: &Creation, me: &Option<Account>) -> bool {
    c.visible_to_all() || me.as_ref().is_some_and(|m| m.user_id == c.owner || m.moderator)
}

async fn creation(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Query(q): Query<CreationQ>) -> Response {
    let p = page(&app, &h);
    let clean = codes::clean(&code);
    if clean != code {
        return Redirect::permanent(&format!("/c/{clean}")).into_response();
    }
    let Ok(Some(c)) = db::any_by_code(&app.db(), &clean) else { return error_page(&app, &p, 404, "No creation has that code. Codes are eight letters and numbers, like N8GT-3WFA.") };
    if c.draft() {
        if let Err(e) = crate::market::may_try(&app.db(), &c, p.me.as_ref()) {
            return error_page(&app, &p, e.status, &e.message);
        }
    } else if !can_see(&c, &p.me) {
        return error_page(&app, &p, if c.listing == "removed" { 410 } else { 451 }, if c.listing == "removed" { "That creation was taken down." } else { "That creation is hidden while a moderator looks at it." });
    }
    let mine = p.me.as_ref().is_some_and(|m| m.user_id == c.owner);
    let (versions, parent, suggestions_open, starred) = {
        let db = app.db();
        let versions = db::versions(&db, c.id).unwrap_or_default();
        let parent = c.parent.and_then(|id| db::creation(&db, id).ok().flatten());
        let open: i64 = db.query_row("SELECT COUNT(*) FROM suggestions WHERE creation = ?1 AND state = 'open'", [c.id], |r| r.get(0)).unwrap_or(0);
        drop(db);
        let starred = p.me.as_ref().is_some_and(|m| app.starred(m, &c));
        (versions, parent, open, starred)
    };
    let boards = app.boards_for(&c.code).unwrap_or_default();
    let in_jams = app.jams_of(&c).unwrap_or_default();
    let can_enter: Vec<crate::jams::Jam> = if mine { app.running_jams().unwrap_or_default().into_iter().filter(|j| !in_jams.iter().any(|i| i.id == j.id) && j.takes(&c)).collect() } else { vec![] };
    let shown = q.v.and_then(|n| versions.iter().find(|v| v.n == n && (mine || v.state != "held"))).or_else(|| if mine { versions.first() } else { versions.iter().find(|v| v.state != "held") });
    let Some(shown) = shown.cloned() else { return error_page(&app, &p, 404, "This creation has no version you can see yet.") };
    let manifest: Option<Manifest> = serde_json::from_str(&shown.manifest).ok();
    let checks: Vec<Check> = serde_json::from_str(&shown.checks).unwrap_or_default();
    let tab = match q.tab.as_str() {
        "versions" | "remixes" | "suggestions" => q.tab.as_str(),
        _ => "code",
    };
    let files = match app.version_files(&c, shown.n).await {
        Ok(f) => f,
        Err(e) => return fail_page(&app, &p, e),
    };
    let toml: crate::checks::Toml = files.get("potluck.toml").and_then(|t| toml::from_str(t).ok()).unwrap_or_default();

    let body_tab = match tab {
        "versions" => versions_tab(&c, &versions, mine),
        "remixes" => match app.family(&c) {
            Ok((line, tree)) => family_tab(&c, &line, &tree, &p.me),
            Err(e) => return fail_page(&app, &p, e),
        },
        "suggestions" => {
            let list = app.suggestions_for(c.id, false).unwrap_or_default();
            suggestions_tab(&app, &c, &list)
        }
        _ => code_tab(&c, &files, &q.file, shown.n),
    };
    let tab_link = |t: &str| format!("/c/{}?tab={t}", c.code);
    let facts = crate::web_discover::facts(&app, &p, &c).await;
    let clone = format!("git clone {}/git/{}.git", app.cfg.public_url, c.path());
    let body = html! {
        @if q.done == "change" { div.note { "Change something first, then remix it. Open it in Potluck, make it your own, and share it from there." } }
        @if q.done == "reported" { div.note.ok { "Thanks. A moderator will look at it." } }
        @if q.done == "merged" { div.note.ok { "Merged: that change is the newest version now." } }
        (listing_note(&c, versions.first().map(|v| v.state.as_str()).unwrap_or(""), mine))
        @if !c.cover.is_empty() { img.cover.big src={ "/cover/" (c.code) "?v=" (&c.cover[..8]) } alt={ "A picture of " (c.name) }; }
        div.head {
            div {
                span.kind { (c.kind) }
                h1 { (c.name) }
                p.sub {
                    (head(&c.handle, 20)) "by " a href={ "/@" (c.handle) } { (c.maker) }
                    @if let Some(pa) = &parent {
                        " · a remix of " a href={ "/c/" (pa.code) } { (pa.name) } " by " (pa.maker)
                    }
                    " · version " (shown.n) @if shown.n != c.latest { " of " (c.latest) }
                    @if c.all_ages { " · " span.tag.ok { "Checked for all ages" } }
                    @for j in &in_jams { " · " a.tag href={ "/jams/" (j.slug) } { "In the " (j.theme) " jam" } }
                }
                @for j in &can_enter {
                    form.inline method="post" action={ "/jams/" (j.slug) "/enter" } {
                        input type="hidden" name="code" value=(c.code);
                        button.btn type="submit" { @if j.holiday.is_empty() { "Enter it in this week's jam: " (j.theme) } @else { "Enter it in the " (j.theme) " jam" } }
                    }
                }
                @if mine && !c.draft() { a.btn href={ "/c/" (c.code) "/numbers" } { "How it's doing" } " " }
                @if mine && c.minigame && c.visible_to_all() { a.btn href={ "/c/" (c.code) "/arcade" } { "The Arcade" } }
                @if p.me.as_ref().is_some_and(|m| m.moderator) && c.latest > 0 {
                    form.inline method="post" action={ "/c/" (c.code) "/all-ages" } {
                        button.btn type="submit" name="on" value=(if c.all_ages { "0" } else { "1" }) {
                            @if c.all_ages { "Take off the all ages list" } @else { "Mark it checked for all ages" }
                        }
                    }
                }
            }
            div.acts {
                span.bigcode title="Type this in Potluck: Enter a code" { (pretty(&c.code)) (copy_btn(&pretty(&c.code), "creation code")) }
                a.btn.pri href={ "potluck://c/" (c.code) } { "Open in Potluck" }
                @if p.me.is_some() && c.visible_to_all() {
                    form.inline method="post" action={ "/c/" (c.code) "/star" } {
                        button.btn type="submit" name="on" value=(if starred { "0" } else { "1" }) { @if starred { "Favorited" } @else { "Favorite" } " · " (c.stars) }
                    }
                    @if !mine {
                        form.inline method="post" action={ "/c/" (c.code) "/remix" } { button.btn type="submit" { "Remix" } }
                    }
                } @else if p.me.is_none() {
                    a.btn href="/signin" { "Favorite · " (c.stars) }
                }
            }
        }
        @if !c.about.is_empty() { p { (c.about) } }
        (facts)
        (crate::makers_web::videos(&app, &p, &c))
        nav.tabs {
            a.on[tab == "code"] href=(tab_link("code")) { "Code" }
            a.on[tab == "versions"] href=(tab_link("versions")) { "Versions" i { (versions.iter().filter(|v| mine || v.state != "held").count()) } }
            a.on[tab == "remixes"] href=(tab_link("remixes")) { "Remixes" i { (c.remixes) } }
            a.on[tab == "suggestions"] href=(tab_link("suggestions")) { "Suggested changes" @if suggestions_open > 0 { i { (suggestions_open) } } }
        }
        div.two {
            div { (body_tab) }
            aside {
                div.box {
                    h4 { "About it" }
                    div.kv {
                        span { "Code" } span.mono { (pretty(&c.code)) (copy_btn(&pretty(&c.code), "creation code")) }
                        span { "Made by" } a href={ "/@" (c.handle) } { (c.maker) }
                        span { "Needs" } span { @if toml.needs.is_empty() { "nothing special" } @else { @for (i, (m, v)) in toml.needs.iter().enumerate() { @if i > 0 { ", " } "@potluck/" (m) " " (v) } } }
                        span { "License" } span { (c.license) }
                        span { "Shared" } span { (ago(c.created)) }
                        span { "Plays" } span { (c.plays) }
                        @if !toml.is_world() {
                            @let n = app.worlds_running(&c);
                            @if n > 0 { span { "In worlds" } span { (n) } }
                        }
                        @if let Some(m) = &manifest { span { "Commit" } span.mono { (&m.commit[..m.commit.len().min(10)]) (copy_btn(&m.commit, "commit")) } }
                    }
                }
                (contents(&toml, &files))
                (crate::shop_web::offers(&app, &c, &toml, mine, parent.as_ref().map(|p| p.license.as_str())))
                @if toml.is_world() {
                    @let runs = app.world_runs(&c);
                    div.box {
                        h4 { @if c.kind == "game" { "This game runs" } @else { "This world runs" } }
                        @if runs.is_empty() {
                            p.sub { "Only what comes with Potluck." }
                        } @else {
                            ul.inlist { @for r in &runs { li { a href={ "/c/" (r.code) } { (r.name) } span.sub { " by " (r.maker) } } } }
                        }
                        p.sub { "Loading it in Potluck brings these along." }
                    }
                }
                div.box {
                    h4 { "Checks for version " (shown.n) }
                    (checks_list(&checks))
                }
                @for b in &boards {
                    div.box {
                        h4 { (b.name) }
                        ol.board {
                            @for s in &b.scores {
                                li { b { (s.name) } " " span.score { (number(s.value)) } span.sub { " on " (s.server) } }
                            }
                        }
                    }
                }
                @if c.visible_to_all() {
                    div.box {
                        h4 { "Get the code" }
                        div.copyline { code { (clone) } (copy_btn(&clone, "clone command")) }
                    }
                }
                @if p.me.is_some() && !mine && c.visible_to_all() {
                    details.box {
                        summary { b { "Report it" } }
                        form.stack method="post" action={ "/c/" (c.code) "/report" } {
                            select name="reason" required {
                                option value="unkind" { "It's unkind or hateful" }
                                option value="unsafe" { "It's not safe for young players" }
                                option value="copied" { "It's copied from someone without credit" }
                                option value="broken" { "It's broken or tries to trick people" }
                                option value="other" { "Something else" }
                            }
                            textarea name="note" rows="3" maxlength="500" placeholder="Anything a moderator should know (optional)" {}
                            button.btn.danger type="submit" { "Send the report" }
                        }
                    }
                }
                @if p.me.as_ref().is_some_and(|m| m.moderator) {
                    div.box { a href="/review" { "Moderators: the review queue" } }
                }
            }
        }
    };
    let public = c.listing == "listed" && c.all_ages;
    let social = Social {
        description: if c.about.is_empty() { format!("{} by {}, a {} for Potluck. Open it in the game with its code.", c.name, c.maker, c.kind) } else { c.about.chars().take(200).collect() },
        image: Some(if c.cover.is_empty() { "/static/icon.png".to_string() } else { format!("/cover/{}", c.code) }),
        index: public,
    };
    layout_with(&app, &p, &c.name, "", Some(social), body).into_response()
}

/// What a creation brings besides its code: its buttons, its own sounds,
/// blocks and items, its Blockbench models, a client half and its tests.
/// Nothing when it has none of them.
fn contents(toml: &crate::checks::Toml, files: &BTreeMap<String, String>) -> Markup {
    let models: Vec<(&String, usize)> = files.iter().filter(|(n, _)| n.ends_with(".bbmodel")).map(|(n, t)| (n, crate::checks::model_cubes(t).unwrap_or(0))).collect();
    let tests = files.contains_key("test.luau");
    if toml.actions.is_empty() && toml.sounds.is_empty() && toml.blocks.is_empty() && toml.items.is_empty() && models.is_empty() && toml.hud.is_empty() && toml.client.is_none() && !tests {
        return html! {};
    }
    html! {
        div.box {
            h4 { "What's in it" }
            ul.inlist {
                @for a in toml.actions.values() {
                    li { "A button, " b { (a.name) } span.sub { " · " @if a.pad.is_empty() { "no pad button" } @else { (a.pad) " on a pad" } @if !a.keys.is_empty() { ", " (a.keys) " on a keyboard" } } }
                }
                @for (name, v) in &toml.sounds {
                    li { "A sound of its own, " b { (name) } @if let Some(c) = v.get("caption").and_then(|c| c.as_str()) { span.sub { " · \u{201c}" (c) "\u{201d}" } } }
                }
                @for (key, b) in &toml.blocks {
                    li.block {
                        @if let Some(svg) = block_picture(b) { (svg) }
                        "A block of its own, " b { (crate::checks::block_name(key, b)) }
                        @if b.get("light").and_then(|l| l.as_bool()) == Some(true) { span.sub { " · gives light" } }
                    }
                }
                @for (key, i) in &toml.items {
                    li.block {
                        @if let Some(svg) = block_picture(i) { (svg) }
                        "An item of its own, " b { (crate::checks::block_name(key, i)) }
                        @if let Some(k) = i.get("kind").and_then(|k| k.as_str()).filter(|k| *k != "material") { span.sub { " · " (k) } }
                    }
                }
                @for (file, cubes) in &models {
                    li { "A Blockbench model, " b { (file) } span.sub { " · " (count(*cubes as i64, "cube")) } }
                }
                @if !toml.hud.is_empty() {
                    li { "A screen of its own" span.sub { " · changes " (toml.hud.keys().filter(|k| potluck_hud::part(k).is_some()).cloned().collect::<Vec<_>>().join(", ")) } }
                }
                @if let Some(client) = &toml.client {
                    li { "A client half, " b { (client) } span.sub { " · runs on each player's own game" } }
                }
                @if tests { li { "Its own tests, " b { "test.luau" } } }
            }
        }
    }
}

/// A block's side as a small picture: its letters' colours, a rectangle for
/// each run of one colour along a row. Only checked colours and numbers go
/// into it, so it can go on the page as it is.
fn block_picture(b: &toml::Value) -> Option<Markup> {
    let colors: BTreeMap<char, String> = b
        .get("colors")?
        .as_table()?
        .iter()
        .filter_map(|(k, v)| {
            let hex = v.as_str()?.strip_prefix('#')?;
            let ok = (hex.len() == 3 || hex.len() == 6) && hex.chars().all(|c| c.is_ascii_hexdigit());
            (k.chars().count() == 1 && ok).then(|| (k.chars().next().unwrap(), format!("#{hex}")))
        })
        .collect();
    let v = b.get("side").or_else(|| b.get("picture"))?;
    let rows: Vec<Vec<char>> = match v {
        toml::Value::String(t) => t.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).map(|l| l.chars().collect()).collect(),
        toml::Value::Array(a) => a.iter().filter_map(|l| l.as_str()).map(|l| l.trim().chars().collect()).collect(),
        _ => return None,
    };
    let n = rows.len();
    if ![8, 16, 32, 64].contains(&n) || rows.iter().any(|r| r.len() != n) {
        return None;
    }
    let mut svg = format!(r#"<svg class="pixels" viewBox="0 0 {n} {n}" width="32" height="32" shape-rendering="crispEdges" aria-hidden="true">"#);
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0;
        while x < n {
            let c = row[x];
            let mut w = 1;
            while x + w < n && row[x + w] == c {
                w += 1;
            }
            if let Some(fill) = colors.get(&c) {
                svg.push_str(&format!(r#"<rect x="{x}" y="{y}" width="{w}" height="1" fill="{fill}"/>"#));
            }
            x += w;
        }
    }
    svg.push_str("</svg>");
    Some(PreEscaped(svg))
}

/// A Blockbench model on its page: its texture as a picture and its cubes,
/// rather than the file's numbers.
fn model_view(path: &str, text: &str) -> Markup {
    let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let cubes: Vec<&str> = v.get("elements").and_then(|e| e.as_array()).into_iter().flatten().filter(|e| e.get("type").and_then(|t| t.as_str()).unwrap_or("cube") == "cube").filter_map(|e| e.get("name").and_then(|n| n.as_str())).collect();
    // only a PNG kept in the file, in plain base64: nothing else reaches the page
    let pictures: Vec<&str> = v
        .get("textures")
        .and_then(|t| t.as_array())
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("source").and_then(|s| s.as_str()))
        .filter(|s| s.strip_prefix("data:image/png;base64,").is_some_and(|b| b.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))))
        .collect();
    html! {
        div.model {
            p { "A Blockbench model: open " b { (path) } " in " a href="https://www.blockbench.net" { "Blockbench" } " to change it. Each cube is a part of a creature's body, 16 pixels to a block." }
            @for src in &pictures { img.texture src=(src) alt={ "The picture painted on " (path) }; }
            @if !cubes.is_empty() {
                p.sub { (count(cubes.len() as i64, "cube")) ": " (cubes.join(", ")) }
            }
        }
    }
}

fn code_tab(c: &Creation, files: &BTreeMap<String, String>, want: &str, n: i64) -> Markup {
    let main = files.get("potluck.toml").and_then(|t| toml::from_str::<crate::checks::Toml>(t).ok()).map(|t| t.main).filter(|m| !m.is_empty()).unwrap_or_else(|| "main.luau".into());
    let path = if files.contains_key(want) { want.to_string() } else if files.contains_key(&main) { main } else { files.keys().next().cloned().unwrap_or_default() };
    let text = files.get(&path).cloned().unwrap_or_default();
    html! {
        div.files {
            @for f in files.keys().filter(|f| !f.starts_with("world/")) {
                a.on[*f == path] href={ "/c/" (c.code) "?file=" (f) "&v=" (n) } { (f) }
            }
        }
        @if path.starts_with("world/") {
            div.empty { "A world's blocks, packed. Load it in Potluck to walk round it." }
        } @else if path.ends_with(".bbmodel") { (model_view(&path, &text)) } @else { div.codewrap { div.codebar { span.mono { (path) } (copy_btn(&text, "file")) } (highlight::code(&path, &text)) } }
    }
}

fn state_tag(state: &str) -> Markup {
    html! {
        @match state {
            "held" => span.tag.bad { "held back by a check" },
            "waiting" => span.tag.warn { "a moderator will look" },
            _ => {}
        }
    }
}

fn versions_tab(c: &Creation, versions: &[db::Version], mine: bool) -> Markup {
    html! {
        ul.rows {
            @for v in versions.iter().filter(|v| mine || v.state != "held") {
                li {
                    b { "Version " (v.n) }
                    span { (v.note) }
                    (state_tag(&v.state))
                    @if v.n > 1 { a href={ "/c/" (c.code) "/v/" (v.n) } { "what changed" } }
                    a href={ "/c/" (c.code) "?v=" (v.n) } { "code" }
                    @if mine && !c.draft() && v.n < c.latest && v.state != "held" {
                        form.inline method="post" action={ "/c/" (c.code) "/back" } {
                            input type="hidden" name="version" value=(v.n);
                            button.btn type="submit" { "Go back to this one" }
                        }
                    }
                    span.mono.when { (&v.git_commit[..v.git_commit.len().min(10)]) " · " (ago(v.created)) }
                }
            }
        }
    }
}

fn family_tab(c: &Creation, line: &[Creation], tree: &[(Creation, usize)], me: &Option<Account>) -> Markup {
    let on_line: Vec<i64> = line.iter().map(|x| x.id).collect();
    let mut private = 0;
    html! {
        @if line.len() > 1 {
            div.line {
                @for (i, x) in line.iter().enumerate() {
                    @if i > 0 { span.arrow { "\u{2192}" } }
                    @if x.id == c.id { span.here { (x.name) } } @else { a href={ "/c/" (x.code) } { (x.name) } }
                    span.by { " by " (x.maker) }
                }
            }
        }
        h2 { "The family tree" }
        ul.tree {
            @for (x, d) in tree {
                @let visible = x.listing == "listed" || on_line.contains(&x.id) || me.as_ref().is_some_and(|m| m.user_id == x.owner);
                @if visible && !matches!(x.listing.as_str(), "removed" | "hidden") {
                    li.root[*d == 0] style={ "--d:" (d) } {
                        @if x.id == c.id { span.here { (x.name) } } @else { a href={ "/c/" (x.code) } { b { (x.name) } } }
                        " by " (x.maker)
                        " " span.codechip { (pretty(&x.code)) }
                        @if x.remixes > 0 { " · " (count(x.remixes, "remix")) }
                    }
                } @else {
                    @let _ = { private += 1; };
                }
            }
        }
        @if private == 1 { p.sub { "One more remix isn't on the market: it's shared by its code, or waiting for a moderator." } }
        @if private > 1 { p.sub { (private) " more remixes aren't on the market: they're shared by their codes, or waiting for a moderator." } }
    }
}

fn suggestions_tab(app: &App, c: &Creation, list: &[crate::market::Suggestion]) -> Markup {
    let db = app.db();
    html! {
        @if list.is_empty() {
            div.empty { "No suggested changes yet. Remix it, change something, and suggest it back from Look inside in the game." }
        } @else {
            ul.rows {
                @for s in list {
                    @let by = db::account(&db, &s.by_user).ok().flatten().map(|a| a.name).unwrap_or_default();
                    li {
                        a href={ "/c/" (c.code) "/s/" (s.id) } { b { (s.title) } }
                        span { "from " (by) }
                        @match s.state.as_str() {
                            "open" => span.tag.warn { "open" },
                            "merged" => span.tag.ok { "merged into version " (s.merged_version.unwrap_or(0)) },
                            _ => span.tag { "closed" },
                        }
                        span.when { (ago(s.created)) }
                    }
                }
            }
        }
    }
}

async fn version(State(app): State<Shared>, h: HeaderMap, Path((code, n)): Path<(String, i64)>) -> Response {
    let p = page(&app, &h);
    let Ok(Some(c)) = db::creation_by_code(&app.db(), &codes::clean(&code)) else { return error_page(&app, &p, 404, "No creation has that code.") };
    let mine = p.me.as_ref().is_some_and(|m| m.user_id == c.owner || m.moderator);
    if !can_see(&c, &p.me) {
        return error_page(&app, &p, 451, "That creation is hidden.");
    }
    let (v, prev) = {
        let db = app.db();
        (db::version(&db, c.id, n).ok().flatten(), db::version(&db, c.id, n - 1).ok().flatten())
    };
    let Some(v) = v.filter(|v| mine || v.state != "held") else { return error_page(&app, &p, 404, "There's no such version.") };
    let new = app.version_files(&c, n).await.unwrap_or_default();
    let old = match &prev {
        Some(pv) => app.version_files(&c, pv.n).await.unwrap_or_default(),
        None => BTreeMap::new(),
    };
    let diff = files_diff(&old, &new);
    let body = html! {
        p.sub { a href={ "/c/" (c.code) "?tab=versions" } { "\u{2190} " (c.name) } }
        h1 { "Version " (n) }
        p.sub { (v.note) " · " (ago(v.created)) " " (state_tag(&v.state)) }
        @if diff.is_empty() { div.empty { "No files changed." } } @else { (highlight::diff(&diff)) }
    };
    layout(&app, &p, &format!("{} version {n}", c.name), "", body).into_response()
}

/// Every changed file between two versions as one unified diff.
pub fn files_diff(old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut paths: Vec<&String> = old.keys().chain(new.keys()).collect();
    paths.sort();
    paths.dedup();
    for p in paths {
        let a = old.get(p).map(|s| s.as_str()).unwrap_or("");
        let b = new.get(p).map(|s| s.as_str()).unwrap_or("");
        if a != b {
            out.push_str(&highlight::diff_text(p, a, b));
        }
    }
    out
}

async fn suggestion(State(app): State<Shared>, h: HeaderMap, Path((code, id)): Path<(String, i64)>) -> Response {
    let p = page(&app, &h);
    let s = match app.suggestion(id) {
        Ok(s) => s,
        Err(e) => return fail_page(&app, &p, e),
    };
    let (c, from, by) = {
        let db = app.db();
        (db::creation(&db, s.creation).ok().flatten(), db::creation(&db, s.from_creation).ok().flatten(), db::account(&db, &s.by_user).ok().flatten())
    };
    let Some(c) = c.filter(|c| c.code == codes::clean(&code) && can_see(c, &p.me)) else { return error_page(&app, &p, 404, "There's no such suggestion.") };
    let diff = match s.state.as_str() {
        "open" => app.suggestion_diff(&s).await.unwrap_or_default(),
        "merged" => {
            let n = s.merged_version.unwrap_or(c.latest);
            let new = app.version_files(&c, n).await.unwrap_or_default();
            let old = app.version_files(&c, n - 1).await.unwrap_or_default();
            files_diff(&old, &new)
        }
        _ => String::new(),
    };
    let mine = p.me.as_ref().is_some_and(|m| m.user_id == c.owner);
    let theirs = p.me.as_ref().is_some_and(|m| m.user_id == s.by_user);
    let (add, del) = crate::api::count_diff(&diff);
    let body = html! {
        p.sub { a href={ "/c/" (c.code) "?tab=suggestions" } { "\u{2190} " (c.name) } }
        h1 { (s.title) }
        p.sub {
            "Suggested by " (by.map(|b| b.name).unwrap_or_default())
            @if let Some(f) = &from { " from " a href={ "/c/" (f.code) } { (f.name) } " (version " (s.from_version) ")" }
            " · " (ago(s.created)) " · " span.tag.ok { "+" (add) } " " span.tag.bad { "\u{2212}" (del) }
        }
        @if !s.body.is_empty() { p { (s.body) } }
        @match s.state.as_str() {
            "merged" => div.note.ok { "Merged into version " (s.merged_version.unwrap_or(0)) "." },
            "closed" => div.note.warn { "Closed without merging." },
            _ => {
                @if mine {
                    div.note.warn {
                        "Try it in Potluck before you merge: Look inside " (c.name) ", then Suggested changes. "
                        form.inline method="post" action={ "/c/" (c.code) "/s/" (s.id) "/merge" } { button.btn.pri type="submit" { "Merge it" } }
                        " "
                        form.inline method="post" action={ "/c/" (c.code) "/s/" (s.id) "/close" } { button.btn type="submit" { "Not this one" } }
                    }
                } @else if theirs {
                    form.inline method="post" action={ "/c/" (c.code) "/s/" (s.id) "/close" } { button.btn type="submit" { "Take it back" } }
                }
            }
        }
        @if diff.is_empty() { div.empty { "No change to show." } } @else { (highlight::diff(&diff)) }
    };
    layout(&app, &p, &s.title, "", body).into_response()
}

// ---------- actions ----------

pub(crate) fn need_me(app: &App, p: &Page) -> Result<Account, Response> {
    p.me.clone().ok_or_else(|| Redirect::to("/signin").into_response()).map_err(|r| {
        let _ = app;
        r
    })
}

#[derive(Deserialize)]
struct StarForm {
    on: String,
}

async fn star(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Form(f): Form<StarForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.star(&me, &code, f.on == "1") {
        Ok(_) => Redirect::to(&format!("/c/{}", codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn follow(State(app): State<Shared>, h: HeaderMap, Path(who): Path<String>, Form(f): Form<StarForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let handle = who.trim_start_matches('@');
    match app.follow(&me, handle, f.on == "1") {
        Ok(_) => Redirect::to(&format!("/@{handle}")).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize)]
struct BackForm {
    version: i64,
}

/// A maker puts an earlier version back.
async fn go_back(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Form(f): Form<BackForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.go_back(&me, &code, Some(f.version)).await {
        Ok(_) => Redirect::to(&format!("/c/{}?tab=versions", codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

/// A moderator marks a creation's newest version checked for all ages, or not.
async fn all_ages(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Form(f): Form<StarForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.set_all_ages(&me, &code, f.on == "1") {
        Ok(()) => Redirect::to(&format!("/c/{}", codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn remix(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    // The web can't change a creation, and a copy of one isn't a remix: nothing
    // is saved here. A remix starts in the game, once something is different.
    let _ = me;
    Redirect::to(&format!("/c/{}?done=change", codes::clean(&code))).into_response()
}

#[derive(Deserialize)]
struct ReportForm {
    reason: String,
    #[serde(default)]
    note: String,
}

async fn report(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Form(f): Form<ReportForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.report(&me, &code, &f.reason, &f.note) {
        Ok(()) => Redirect::to(&format!("/c/{}?done=reported", codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn merge(State(app): State<Shared>, h: HeaderMap, Path((code, id)): Path<(String, i64)>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.merge(&me, id).await {
        Ok(_) => Redirect::to(&format!("/c/{}?done=merged", codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn close(State(app): State<Shared>, h: HeaderMap, Path((code, id)): Path<(String, i64)>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.close_suggestion(&me, id).await {
        Ok(()) => Redirect::to(&format!("/c/{}?tab=suggestions", codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

// ---------- makers and signing in ----------

async fn maker(State(app): State<Shared>, h: HeaderMap, Path(who): Path<String>) -> Response {
    let p = page(&app, &h);
    let Some(handle) = who.strip_prefix('@') else { return error_page(&app, &p, 404, "There's no page here.") };
    let Ok(Some(a)) = db::account_by_handle(&app.db(), handle) else { return error_page(&app, &p, 404, "There's no maker with that name.") };
    let me_too = p.me.as_ref().is_some_and(|m| m.user_id == a.user_id);
    let list = db::creations_where(&app.db(), "WHERE c.owner = ?1 AND c.listing = 'listed' ORDER BY c.updated DESC", &[&a.user_id]).unwrap_or_default();
    // absent for the maker themselves, and for anyone who can't be followed
    let follows = p.me.as_ref().and_then(|m| crate::follows::on_page(&app.db(), m, &a.user_id).ok().flatten());
    let body = html! {
        div.maker {
            (head(&a.handle, 72))
            div {
                h1 { (a.name) }
                p.sub { "@" (a.handle) (copy_btn(&a.handle, "handle")) " · making things since " (ago(a.created)) @if me_too { " · " a href="/me/profile" { "edit your profile" } } }
                @if !a.about.is_empty() { p.about { (a.about) } }
                (crate::makers_web::badges(&app, &a, "made"))
                @if let Some(on) = follows {
                    form.inline method="post" action={ "/@" (a.handle) "/follow" } {
                        button.btn type="submit" name="on" value=(if on { "0" } else { "1" }) { @if on { "Following" } @else { "Follow" } }
                    }
                }
            }
        }
        @if list.is_empty() { div.empty { "Nothing on the market yet." } } @else { div.grid { @for c in &list { (card(c)) } } }
    };
    layout(&app, &p, &a.name, "", body).into_response()
}

/// Where a world code's QR code leads: what the code is and how to use it
/// in the game, since phones don't play Potluck.
async fn world_page(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> Response {
    let p = page(&app, &h);
    let clean = codes::clean(&code);
    if clean != code {
        return Redirect::permanent(&format!("/w/{clean}")).into_response();
    }
    let row: Option<(String, i64, bool, String)> = {
        let db = app.db();
        db.query_row("SELECT w.name, w.beat, a.young, w.who FROM worlds w JOIN accounts a ON a.user_id = w.owner WHERE w.code = ?1 AND a.banned = 0", [&clean], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).ok()
    };
    let Some((name, beat, young, who)) = row else { return error_page(&app, &p, 404, "No world has that code. World codes are six letters and numbers, like K7F-Q2M.") };
    let open = beat >= now() - crate::worlds::LIVE_FOR;
    // a younger player's world doesn't say whose it is to anyone with a phone
    let name = if young { "A friend's world".to_string() } else { name };
    let body = html! {
        div.box style="max-width:620px" {
            h1 { (name) }
            p.code style="font-size:2.4em;letter-spacing:.12em;margin:.3em 0" { b { (crate::worlds::pretty(&clean)) } (copy_btn(&crate::worlds::pretty(&clean), "world code")) }
            p { "In Potluck, choose " b { "Join a world" } " and type this code. You play straight from their computer: the market only introduces you." }
            @if who == "friends" { p.sub { "It's for its host's friends: add them first, under Social." } }
            p.sub { @if open { "It's open now." } @else { "It isn't open right now. It works again when its host shares it." } }
        }
    };
    layout(&app, &p, "A world to join", "", body).into_response()
}

async fn signin_help(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let body = html! {
        div.box style="max-width:620px" {
            h1 { "Sign in from Potluck" }
            p { "There's no password to remember: your account is the one the game made for you. In Potluck, pause and choose " b { "Open the market" } ". Your browser opens here, signed in." }
            p { "Playing on a controller? Choose " b { "Your profile" } " in the game's settings and point your phone's camera at the code it shows." }
            p.sub { "You don't need to sign in to look around, play or read code. Signing in is for stars, remixes and reports." }
        }
    };
    layout(&app, &p, "Sign in", "", body).into_response()
}

async fn signin(State(app): State<Shared>, h: HeaderMap, Path(ticket): Path<String>) -> Response {
    let p = page(&app, &h);
    match app.use_ticket(&ticket) {
        Ok((session, next)) => {
            let secure = if app.cfg.public_url.starts_with("https://") { "; Secure" } else { "" };
            let cookie = format!("{COOKIE}={session}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{secure}", 30 * 86400);
            let next = crate::market::local_path(&next).unwrap_or("/me");
            ([(header::SET_COOKIE, cookie)], Redirect::to(next)).into_response()
        }
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn signout(State(app): State<Shared>, h: HeaderMap) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    if let Some(s) = session(&h) {
        app.sign_out(&s);
    }
    ([(header::SET_COOKIE, format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"))], Redirect::to("/")).into_response()
}

#[derive(Deserialize, Default)]
struct MeQ {
    #[serde(default)]
    done: String,
}

async fn me(State(app): State<Shared>, h: HeaderMap, Query(q): Query<MeQ>) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let list = db::creations_where(&app.db(), "WHERE c.owner = ?1 AND c.listing != 'removed' ORDER BY c.updated DESC", &[&me.user_id]).unwrap_or_default();
    let in_beta = me.beta || !app.cfg.invite_only;
    let testing = crate::playtest_web::my_box(&app, &me.user_id).await;
    let body = html! {
        @if q.done == "beta" { div.note.ok { "You're in the beta: you can share to Everyone from the game." } }
        @if q.done == "profile" { div.note.ok { "Saved. Everyone sees your new profile now." } }
        div.head {
            div.maker {
                (head(&me.handle, 64))
                div {
                    h1 { (me.name) }
                    p.sub { "@" (me.handle) (copy_btn(&me.handle, "handle")) " · " a href={ "/@" (me.handle) } { "your public page" } }
                    @if (app.cfg.invite_only && me.beta) || testing.is_some() {
                        p { @if app.cfg.invite_only && me.beta { span.tag.ok { "In the closed beta" } " " } @if testing.is_some() { span.tag.ok { "Play tester" } } }
                    }
                    @if !me.about.is_empty() { p.about { (me.about) } }
                    (crate::makers_web::badges(&app, &me, "made"))
                    (crate::makers_web::badges(&app, &me, "played"))
                }
            }
            div.acts {
                a.btn.pri href="/me/profile" { "Edit your profile" }
                a.btn href="/me/devices" { "Your devices" }
                a.btn href="/me/servers" { "Your servers" }
                a.btn href="/me/saves" { "Your progress in games" }
                a.btn href="/me/things" { "Things you have" }
                @if !me.young { a.btn href="/me/video" { "Video creators" } }
                form.inline method="post" action="/signout" { button.btn type="submit" { "Sign out" } }
            }
        }
        @if !in_beta {
            div.box style="max-width:520px" {
                h4 { "Join the closed beta" }
                p.sub { "Anyone with a code can load what you share. Sharing to Everyone, on the market, needs an invite for now." }
                form.stack method="post" action="/me/invite" {
                    input name="code" placeholder="Invite code" required maxlength="16" autocomplete="off";
                    button.btn.pri type="submit" { "Join" }
                }
            }
        }
        @if let Some(testing) = &testing { (testing) }
        h2 { "What you've shared" }
        @if list.is_empty() {
            div.empty { "Nothing yet. In Potluck, Look inside something you made and choose Share." }
        } @else {
            ul.rows {
                @for c in &list {
                    li {
                        a href={ "/c/" (c.code) } { b { (c.name) } }
                        span.codechip { (pretty(&c.code)) }
                        span.tag { (c.listing) }
                        a href={ "/c/" (c.code) "/numbers" } { "How it's doing" }
                        span.when { "version " (c.latest) " · " (ago(c.updated)) }
                    }
                }
            }
        }
    };
    layout(&app, &p, "You", "", body).into_response()
}

#[derive(Deserialize)]
struct InviteForm {
    code: String,
}

async fn invite(State(app): State<Shared>, h: HeaderMap, Form(f): Form<InviteForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.redeem_invite(&me, &f.code) {
        Ok(()) => Redirect::to("/me?done=beta").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

// ---------- the profile ----------

/// The profile page: a name, a line about you and a block head, picked from
/// a few choices so it works with a thumb on a phone and needs no upload.
async fn profile(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let a = Avatar::parse(&me.avatar, &me.handle);
    let body = html! {
        form.profile method="post" action="/me/profile" {
            div.head {
                h1 { "Your profile" }
                div.acts { a.btn href="/me" { "Cancel" } button.btn.pri type="submit" { "Save" } }
            }
            div.two {
                div {
                    div.box {
                        label.field { span { "Name" } input name="name" value=(me.name) required maxlength="32" autocomplete="nickname"; }
                        p.sub.hint { "Everyone sees this beside what you share. Your handle stays @" (me.handle) "." }
                        @if !me.young {
                            label.field { span { "About you" } textarea name="about" maxlength="280" rows="3" placeholder="What do you like making?" { (me.about) } }
                        }
                    }
                    div.box {
                        h4 { "Head color" }
                        div.swatches { @for c in avatar::COLOURS { label.sw style={ "--c:#" (c) } { input type="radio" name="head" value=(c) checked[a.head == *c] aria-label={ "#" (c) }; span {} } } }
                        h4 { "Eyes" }
                        div.picks { @for e in avatar::EYES { label.pick { input type="radio" name="eyes" value=(e) checked[a.eyes == *e]; span { (e) } } } }
                        h4 { "On top" }
                        div.picks { @for t in avatar::TOPS { label.pick { input type="radio" name="top" value=(t) checked[a.top == *t]; span { (t) } } } }
                        h4 { "Its color" }
                        div.swatches { @for c in avatar::COLOURS { label.sw style={ "--c:#" (c) } { input type="radio" name="top_color" value=(c) checked[a.top_color == *c] aria-label={ "#" (c) }; span {} } } }
                    }
                }
                aside {
                    div.box.preview {
                        img #face-preview src={ "/avatar/" (me.handle) ".svg?look=" (a.encode()) } width="160" height="160" alt="Your block head";
                        p.sub { "Your block head, on the market and in friends' worlds." }
                    }
                }
            }
        }
    };
    layout(&app, &p, "Your profile", "", body).into_response()
}

#[derive(Deserialize)]
struct ProfileForm {
    name: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    head: String,
    #[serde(default)]
    eyes: String,
    #[serde(default)]
    top: String,
    #[serde(default)]
    top_color: String,
}

async fn save_profile(State(app): State<Shared>, h: HeaderMap, Form(f): Form<ProfileForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let avatar = Avatar::from_choices(&f.head, &f.eyes, &f.top, &f.top_color);
    match app.update_profile(&me, &f.name, &f.about, avatar) {
        Ok(_) => Redirect::to("/me?done=profile").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize, Default)]
struct AvatarQ {
    #[serde(default)]
    look: String,
}

/// A maker's block head as SVG, by handle: `/avatar/jo.svg`. With `?look=`
/// it draws those choices instead, for the profile page's preview.
async fn avatar(State(app): State<Shared>, Path(file): Path<String>, Query(q): Query<AvatarQ>) -> Response {
    let handle = file.strip_suffix(".svg").unwrap_or(&file);
    let saved = db::account_by_handle(&app.db(), handle).ok().flatten().map(|a| a.avatar).unwrap_or_default();
    let svg = Avatar::parse(if q.look.is_empty() { &saved } else { &q.look }, handle).svg();
    ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "public, max-age=300")], svg).into_response()
}

// ---------- the review queue ----------

pub(crate) fn moderator(app: &App, p: &Page) -> Result<Account, Response> {
    match &p.me {
        Some(m) if m.moderator => Ok(m.clone()),
        Some(_) => Err(error_page(app, p, 403, "The review queue is for moderators.")),
        None => Err(Redirect::to("/signin").into_response()),
    }
}

fn why_text(why: &str) -> &'static str {
    match why {
        "new_maker" => "a new maker's first share to Everyone",
        "update" => "a new version from a maker who isn't trusted yet",
        "ages" => "a new version of something checked for all ages (younger players keep the last one until you look)",
        "reports" => "players reported it",
        "checks" => "a check wants a person to look",
        _ => "to look at",
    }
}

/// The automated review of this version, if it's done yet. It is advice:
/// a moderator may decide at any time.
fn ai_review_box(db: &crate::sql::Connection, cid: i64, n: i64) -> Markup {
    let row: Option<String> = db.query_row("SELECT review FROM ai_reviews WHERE creation = ?1 AND version = ?2", params![cid, n], |r| r.get(0)).optional().ok().flatten();
    html! {
        div.box {
            h4 { "Automated review" }
            @match serde_json::from_str::<crate::review::Review>(&row.unwrap_or_default()) {
                Ok(r) => {
                    p { b { (match r.verdict.as_str() { "approve" => "Nothing wrong", "reject" => "Reject it", _ => "Feedback for the maker" }) } }
                    p { "Age: " b { (if r.rating == "all_ages" { "all ages" } else { "13 and over" }) } }
                    @if !r.notes.is_empty() { p.sub { (r.notes) } }
                    p.sub.xs { "Suggested by the automated reviewer. A person still decides." }
                }
                Err(_) => p.sub { "No automated review yet. You can decide without it." },
            }
        }
    }
}

#[derive(Deserialize, Default)]
struct ReviewQ {
    #[serde(default)]
    invites: String,
}

async fn review(State(app): State<Shared>, h: HeaderMap, Query(q): Query<ReviewQ>) -> Response {
    let p = page(&app, &h);
    let me = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let pieces = app.piece_queue(&me).unwrap_or_default();
    let items: Vec<(i64, Creation, i64, String, String, i64)> = {
        let db = app.db();
        let mut st = match db.prepare("SELECT id, creation, version, why, detail, created FROM queue WHERE open = 1 ORDER BY CASE why WHEN 'reports' THEN 0 ELSE 1 END, created LIMIT 200") {
            Ok(s) => s,
            Err(e) => return fail_page(&app, &p, e.into()),
        };
        let rows: Vec<(i64, i64, i64, String, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map(|r| r.flatten().collect()).unwrap_or_default();
        rows.into_iter().filter_map(|(id, cid, v, why, detail, t)| db::creation(&db, cid).ok().flatten().map(|c| (id, c, v, why, detail, t))).collect()
    };
    let log: Vec<(i64, String, String, String, String)> = {
        let db = app.db();
        let mut st = db.prepare("SELECT l.at, COALESCE(a.handle, l.actor), l.action, l.target, l.note FROM log l LEFT JOIN accounts a ON a.user_id = l.actor WHERE l.action IN ('list','unlist','hide','remove','dismiss','hide','trusted=true','trusted=false','beta=true','banned=true','moderator=true') ORDER BY l.id DESC LIMIT 30").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map(|r| r.flatten().collect()).unwrap_or_default()
    };
    let pauses = crate::limits::all_paused(&app.db()).unwrap_or_default();
    // One row per version, with every reason it's waiting.
    let mut groups: Vec<(i64, Creation, i64, Vec<(String, String)>, i64)> = Vec::new();
    for (id, c, v, why, detail, t) in items {
        match groups.iter_mut().find(|g| g.1.id == c.id && g.2 == v) {
            Some(g) => g.3.push((why, detail)),
            None => groups.push((id, c, v, vec![(why, detail)], t)),
        }
    }
    // a holiday won't wait: what's for one that's near is next after reports
    let near: Vec<&str> = {
        let t = now();
        potluck_catalog::THEMES.iter().map(|x| x.0).filter(|h| (0..4).any(|w| potluck_catalog::calendar::is_on(h, t + w * 14 * crate::limits::DAY))).collect()
    };
    groups.sort_by_key(|g| (!g.3.iter().any(|w| w.0 == "reports"), !g.1.themes.iter().any(|x| near.contains(&x.as_str()))));
    let body = html! {
        h1 { "Review queue" }
        p { a href="/review/rows" { "Rows and holidays on the front page" } " · " a href="/review/makers" { "Featuring, videos and votes" } }
        p.sub { "Creations wait here before they're listed for Everyone, when players report them, and when a check wants a person to look. Reported ones come first." }
        @if !q.invites.is_empty() {
            div.note.ok { "New invite codes: " span.mono { (q.invites.replace(',', ", ")) } (copy_btn(&q.invites.replace(',', ", "), "invite codes")) }
        }
        div.two {
            div {
                @if groups.is_empty() && pieces.is_empty() {
                    div.empty { "Nothing waiting. Nice." }
                }
                (piece_rows(&pieces))
                @if !groups.is_empty() {
                    ul.rows {
                        @for (id, c, v, whys, t) in &groups {
                            li {
                                a href={ "/review/" (id) } { b { (c.name) } }
                                span { "by " (c.maker) " · version " (v) }
                                @for (why, _) in whys {
                                    span.tag.warn[why != "reports"].bad[why == "reports"] { (why_text(why)) }
                                }
                                @for (_, detail) in whys {
                                    @if !detail.is_empty() { span.sub { (detail) } }
                                }
                                span.when { (ago(*t)) }
                            }
                        }
                    }
                }
                h2 { "Lately" }
                @if log.is_empty() {
                    p.sub { "Nothing decided yet." }
                } @else {
                    ul.rows {
                        @for (t, who, action, target, note) in &log {
                            li { b { (action) } span { a href={ "/c/" (target) } { (target) } } span.sub { (note) } span.when { (who) " · " (ago(*t)) } }
                        }
                    }
                }
            }
            aside {
                div.box {
                    h4 { "Makers" }
                    form.stack method="post" action="/review/maker" {
                        input name="handle" placeholder="handle" required;
                        select name="flag" {
                            option value="beta" { "In the beta" }
                            option value="trusted" { "Trusted: their updates are listed without a look" }
                            option value="banned" { "Banned from sharing" }
                            option value="moderator" { "A moderator" }
                        }
                        select name="on" { option value="1" { "Yes" } option value="0" { "No" } }
                        button.btn type="submit" { "Change" }
                    }
                }
                div.box {
                    h4 { "Can't ask or invite anyone" }
                    @if pauses.is_empty() { p.sub { "Nobody is paused." } }
                    @for x in &pauses {
                        form.inline method="post" action="/review/pause" {
                            input type="hidden" name="handle" value=(x.handle);
                            input type="hidden" name="days" value="0";
                            span { b { "@" (x.handle) } " " span.sub { (x.why) ", " (if x.until >= crate::limits::FOREVER { "until you decide".to_string() } else { format!("ends {}", crate::limits::when(x.until - now())) }) } }
                            button.btn type="submit" { "Lift" }
                        }
                    }
                    form.stack method="post" action="/review/pause" {
                        input name="handle" placeholder="handle" required;
                        input name="days" type="number" min="0" max="365" value="7" aria-label="Days";
                        button.btn type="submit" { "Pause for these days" }
                    }
                }
                div.box {
                    h4 { "Invites to the beta" }
                    form.stack method="post" action="/review/invites" {
                        input name="n" type="number" min="1" max="50" value="5";
                        button.btn type="submit" { "Make invite codes" }
                    }
                }
            }
        }
    };
    layout(&app, &p, "Review", "", body).into_response()
}

async fn review_item(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = moderator(&app, &p) {
        return r;
    }
    let row: Option<(i64, i64, String, String, i64)> = app.db().query_row("SELECT creation, version, why, detail, open FROM queue WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional().ok().flatten();
    let Some((cid, n, why, detail, open)) = row else { return error_page(&app, &p, 404, "That's not in the queue.") };
    let Ok(Some(c)) = db::creation(&app.db(), cid) else { return error_page(&app, &p, 404, "Gone.") };
    // The other reasons this version is waiting, shown on the same page.
    let mut whys = vec![(why, detail)];
    if open == 1 {
        let db = app.db();
        if let Ok(mut st) = db.prepare("SELECT why, detail FROM queue WHERE creation = ?1 AND version = ?2 AND open = 1 AND id != ?3 ORDER BY id") {
            whys.extend(st.query_map(params![cid, n, id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default());
        }
    }
    let (v, reports, maker, last_ok) = {
        let db = app.db();
        let v = db::version(&db, cid, n).ok().flatten();
        let mut st = db.prepare("SELECT a.handle, r.reason, r.note, r.created, r.open FROM reports r JOIN accounts a ON a.user_id = r.reporter WHERE r.creation = ?1 ORDER BY r.created DESC").unwrap();
        let reports: Vec<(String, String, String, i64, bool)> = st.query_map([cid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map(|r| r.flatten().collect()).unwrap_or_default();
        let maker = db::account(&db, &c.owner).ok().flatten();
        let last_ok: Option<i64> = db.query_row("SELECT MAX(n) FROM versions WHERE creation = ?1 AND n < ?2 AND state = 'ok'", params![cid, n], |r| r.get(0)).ok().flatten();
        (v, reports, maker, last_ok)
    };
    let new = app.version_files(&c, n).await.unwrap_or_default();
    let old = match last_ok {
        Some(o) => app.version_files(&c, o).await.unwrap_or_default(),
        None => BTreeMap::new(),
    };
    let diff = files_diff(&old, &new);
    let checks: Vec<Check> = v.as_ref().and_then(|v| serde_json::from_str(&v.checks).ok()).unwrap_or_default();
    let body = html! {
        p.sub { a href="/review" { "\u{2190} Review queue" } }
        div.head {
            div {
                h1 { (c.name) " · version " (n) }
                p.sub { "by " a href={ "/@" (c.handle) } { (c.maker) } @for (why, detail) in &whys { " · " (why_text(why)) @if !detail.is_empty() { " (" (detail) ")" } } " · now " b { (c.listing) } }
            }
            div.acts { a.btn href={ "/c/" (c.code) "?v=" (n) } { "Its page" } }
        }
        @if open == 0 { div.note.ok { "Already decided." } }
        @if !c.cover.is_empty() { img.cover.big src={ "/cover/" (c.code) "?v=" (&c.cover[..8]) } alt="The cover picture"; p.sub { "Its cover picture: look at it too. Taking it down bans it." } }
        div.two {
            div {
                h2 { @if last_ok.is_some() { "What changed since version " (last_ok.unwrap_or(0)) ", the last one looked at" } @else { "Everything in it" } }
                @if diff.is_empty() { div.empty { "No files changed." } } @else { (highlight::diff(&diff)) }
            }
            aside {
                div.box {
                    h4 { "Decide" }
                    form.stack method="post" action={ "/review/" (id) } {
                        textarea name="note" rows="2" placeholder="A note for the log (optional)" {}
                        button.btn.pri type="submit" name="decision" value="list" { "Fine: list it" @if c.visibility != "everyone" { " (stays shared by code)" } }
                        button.btn type="submit" name="decision" value="list_all" { "Fine for all ages too: list it" }
                        button.btn type="submit" name="decision" value="unlist" { "Fine by code, not for the market" }
                        @if whys.iter().any(|(w, _)| w == "reports") { button.btn type="submit" name="decision" value="dismiss" { "The reports are wrong" } }
                        button.btn type="submit" name="decision" value="hide" { "Hide it for now" }
                        button.btn.danger type="submit" name="decision" value="remove" { "Take it down, and its files" }
                    }
                }
                div.box { h4 { "Checks" } (checks_list(&checks)) }
                (ai_review_box(&app.db(), cid, n))
                @if let Some(m) = &maker {
                    div.box {
                        h4 { "The maker" }
                        div.kv {
                            span { "Handle" } span { "@" (m.handle) }
                            span { "Since" } span { (ago(m.created)) }
                            span { "Beta" } span { (if m.beta { "yes" } else { "no" }) }
                            span { "Trusted" } span { (if m.trusted { "yes" } else { "no" }) }
                        }
                        @if !m.trusted {
                            form.inline method="post" action="/review/maker" {
                                input type="hidden" name="handle" value=(m.handle);
                                input type="hidden" name="flag" value="trusted";
                                input type="hidden" name="on" value="1";
                                button.btn type="submit" { "Trust this maker" }
                            }
                        }
                    }
                }
                @if !reports.is_empty() {
                    div.box {
                        h4 { "Reports" }
                        ul.rows {
                            @for (who, reason, note, t, open) in &reports {
                                li { b { (reason) } span { (note) } span.when { (who) " · " (ago(*t)) @if !open { " · done" } } }
                            }
                        }
                    }
                }
            }
        }
    };
    layout(&app, &p, "Review", "", body).into_response()
}

/// Pieces waiting for a person, or reported, each with its decision. They
/// aren't creations, so the queue table doesn't hold them.
pub fn piece_rows(pieces: &[crate::pieces::Listed]) -> Markup {
    html! {
        @if !pieces.is_empty() {
            h2 { "Pieces" }
            ul.rows {
                @for l in pieces {
                    li {
                        a href={ "/pieces/" (l.id) } { b { (l.name) } }
                        span { (l.slot) " by " (if l.by.is_empty() { "someone" } else { l.by.as_str() }) }
                        span.tag.warn { (if l.status == "waiting" { "a piece waiting for a person" } else { "players reported it" }) }
                        @if !l.why.is_empty() { span.sub { (l.why) } }
                        span.when { (ago(l.created)) }
                        form method="post" action={ "/review/piece/" (l.id) } {
                            input name="note" placeholder="note (for turning it down)";
                            @if l.status == "waiting" {
                                button.btn name="decision" value="list_all" type="submit" { "List for all ages" }
                                button.btn name="decision" value="list" type="submit" { "List for 13 and up" }
                                button.btn name="decision" value="reject" type="submit" { "Turn down" }
                            } @else {
                                button.btn name="decision" value="dismiss" type="submit" { "Keep it" }
                                button.btn name="decision" value="remove" type="submit" { "Take down" }
                            }
                        }
                    }
                }
            }
        }
    }
}

async fn decide_piece(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>, Form(f): Form<DecideForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let m = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.piece_decide(&m, &id, &f.decision, &f.note) {
        Ok(_) => Redirect::to("/review").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize)]
struct DecideForm {
    decision: String,
    #[serde(default)]
    note: String,
}

async fn decide(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>, Form(f): Form<DecideForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let m = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.decide(&m, id, &f.decision, &f.note) {
        Ok(()) => Redirect::to("/review").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize)]
struct FlagForm {
    handle: String,
    flag: String,
    on: String,
}

async fn maker_flag(State(app): State<Shared>, h: HeaderMap, Form(f): Form<FlagForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let m = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.set_flag(&m, f.handle.trim().trim_start_matches('@'), &f.flag, f.on == "1") {
        Ok(()) => Redirect::to("/review").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize)]
struct PauseForm {
    handle: String,
    days: i64,
}

async fn pause_account(State(app): State<Shared>, h: HeaderMap, Form(f): Form<PauseForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let m = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let done = (|| {
        let db = app.db();
        let Some(who) = db::account_by_handle(&db, f.handle.trim().trim_start_matches('@'))? else { return crate::market::fail(404, "nobody has that handle") };
        crate::limits::set_pause(&db, &m, &who, f.days)
    })();
    match done {
        Ok(()) => Redirect::to("/review").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize)]
struct InvitesForm {
    n: usize,
}

async fn make_invites(State(app): State<Shared>, h: HeaderMap, Form(f): Form<InvitesForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let m = match moderator(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.make_invites(&m.user_id, f.n.max(1)) {
        Ok(codes) => Redirect::to(&format!("/review?invites={}", codes.iter().map(|c| pretty(c)).collect::<Vec<_>>().join(","))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

// ---------- git clone ----------

/// `git clone <market>/git/<maker>/<creation>.git`, for creations anyone
/// may load, read only.
async fn git(State(app): State<Shared>, method: Method, h: HeaderMap, Path((owner, repo, rest)): Path<(String, String, String)>, uri: axum::http::Uri, body: axum::body::Bytes) -> Response {
    let Some(slug) = repo.strip_suffix(".git") else { return StatusCode::NOT_FOUND.into_response() };
    let allowed = matches!((method.as_str(), rest.as_str()), ("GET", "info/refs") | ("POST", "git-upload-pack"));
    if !allowed || (rest == "info/refs" && uri.query() != Some("service=git-upload-pack")) {
        return (StatusCode::FORBIDDEN, "creations can be cloned here, not pushed").into_response();
    }
    let visible = {
        let db = app.db();
        db.query_row(
            "SELECT c.listing FROM creations c JOIN accounts a ON a.user_id = c.owner WHERE a.handle = ?1 AND c.slug = ?2",
            params![owner, slug],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
        .is_some_and(|l| matches!(l.as_str(), "listed" | "unlisted" | "waiting"))
    };
    if !visible {
        return (StatusCode::NOT_FOUND, "no such creation").into_response();
    }
    let pass: Vec<(&str, &str)> = ["content-type", "content-encoding", "git-protocol"].into_iter().filter_map(|k| h.get(k).and_then(|v| v.to_str().ok()).map(|v| (k, v))).collect();
    let b = if body.is_empty() { crate::forgejo::bytes_body::Body::Empty } else { crate::forgejo::bytes_body::Body::Bytes(body.to_vec()) };
    match app.git.git(&format!("{owner}/{slug}"), &rest, uri.query(), method, &pass, b).await {
        Ok(r) => {
            let status = StatusCode::from_u16(r.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let ctype = r.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").to_string();
            let stream = r.bytes_stream();
            Response::builder().status(status).header(header::CONTENT_TYPE, ctype).header(header::CACHE_CONTROL, "no-cache").body(Body::from_stream(stream)).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
        }
        Err(e) => (StatusCode::NOT_FOUND, e.message).into_response(),
    }
}

// ---------- servers ----------

/// A score as people read it: whole numbers without the point.
fn number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v:.2}")
    }
}

fn join_text(j: &str) -> &'static str {
    match j {
        "signed-in" => "signed-in players",
        "list" => "invited players",
        _ => "anyone",
    }
}

async fn servers_page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let list = match app.listed_servers() {
        Ok(l) => l,
        Err(e) => return fail_page(&app, &p, e),
    };
    let moderator = p.me.as_ref().is_some_and(|m| m.moderator);
    let official = match app.fleet.get() {
        Some(f) => f.official_worlds().await.unwrap_or_else(|e| {
            eprintln!("potluck-share: the official servers: {}", e.message);
            vec![]
        }),
        None => vec![],
    };
    let body = html! {
        h1 { "Servers" }
        (official_list(&app, &official))
        @if !official.is_empty() { h2 { "Run by others" } }
        p.sub { "Worlds that are always on. In Potluck, open Join a world, then Servers on the market, or type an address." }
        @if list.is_empty() {
            div.empty { "No servers are listed right now." }
        } @else {
            ul.rows.servers {
                @for s in &list {
                    li {
                        b { (s.name) }
                        span { (s.players) " of " (s.max_players) " playing" }
                        span.mono { (s.address) (copy_btn(&s.address, "server address")) }
                        @if !s.about.is_empty() { span.sub { (s.about) } }
                        @let names: Vec<&str> = s.creations.iter().filter_map(|c| c["name"].as_str()).collect();
                        @if !names.is_empty() { span.sub { "Runs " (names.join(", ")) } }
                        span.tag { "for " (join_text(&s.join)) }
                        @if s.all_ages { span.tag.ok { "all ages" } }
                        @if moderator {
                            form.inline method="post" action={ "/servers/" (s.id) "/hide" } { button.btn type="submit" { "Take off the list" } }
                        }
                    }
                }
            }
        }
        p.sub { "Running a server of your own? " a href="/me/servers" { "Add it to the list" } "." }
    };
    layout(&app, &p, "Servers", "", body).into_response()
}

/// A mini game's copies on the fleet, as one: how many there are, how
/// many are up, who's playing, and its boards' leaders.
struct HostedGame {
    id: String,
    name: String,
    about: String,
    copies: usize,
    up: usize,
    players: i64,
    all_ages: bool,
    code: Option<String>,
    boards: Vec<crate::servers::Board>,
}

/// The market's own fleet, above the servers others list: the worlds to
/// play in, then the mini games (a pool of copies is one game).
fn official_list(app: &App, worlds: &[serde_json::Value]) -> Markup {
    let text = |w: &serde_json::Value, k: &str| w[k].as_str().unwrap_or("").to_string();
    let mut games: Vec<HostedGame> = vec![];
    for w in worlds.iter().filter(|w| !text(w, "group").is_empty()) {
        let g = text(w, "group");
        let i = match games.iter().position(|x| x.id == g) {
            Some(i) => i,
            None => {
                let base = crate::db::creation_by_base(&app.db(), &g).ok().flatten();
                let code = base.as_ref().map(|c| c.code.clone());
                let boards = code.as_deref().and_then(|c| app.boards_for(c).ok()).unwrap_or_default();
                games.push(HostedGame { id: g.clone(), name: text(w, "name"), about: text(w, "about"), copies: 0, up: 0, players: 0, all_ages: true, code, boards });
                games.len() - 1
            }
        };
        let x = &mut games[i];
        x.copies += 1;
        if matches!(text(w, "state").as_str(), "open" | "full") {
            x.up += 1;
        }
        x.players += w["players"].as_i64().unwrap_or(0);
        x.all_ages &= w["all_ages"] == true;
    }
    // every official world is reached through the Lobby, so neither the
    // Lobby nor any address is listed
    let places: Vec<&serde_json::Value> = worlds.iter().filter(|w| text(w, "group").is_empty() && w["id"] != "lobby").collect();
    html! {
        @if !worlds.is_empty() {
            h2 { "Official worlds" }
            p.sub { "In Potluck, choose Play online: it opens the Lobby, with a gate to each of these and to the mini games." }
            ul.rows.servers {
                @for w in &places {
                    li {
                        b { (text(w, "name")) }
                        @match text(w, "state").as_str() {
                            "open" => span { (w["players"].as_i64().unwrap_or(0)) " playing" },
                            "asleep" => span { "asleep, wakes when someone goes" },
                            state => span { (state) },
                        }
                        @if !text(w, "about").is_empty() { span.sub { (text(w, "about")) } }
                        @if !text(w, "mode").is_empty() { span.tag { (text(w, "mode")) } }
                        span.tag { (text(w, "danger")) }
                        @if w["all_ages"] == true { span.tag.ok { "all ages" } } @else { span.tag { "13 and up" } }
                    }
                }
            }
            @if !games.is_empty() {
                h2 { "Official mini games" }
                p.sub { "Rounds for a few players at a time. Walk through a mini game's gate in the Lobby: it takes you to a round that's filling up, and starts another when they're all busy." }
                ul.rows.servers {
                    @for g in &games {
                        li {
                            @match &g.code {
                                Some(code) => b { a href={ "/c/" (code) } { (g.name) } },
                                None => b { (g.name) },
                            }
                            span { (g.players) " playing" }
                            span.sub { (g.copies) " rounds at once" @if g.up > 0 { ", " (g.up) " ready now" } }
                            @if !g.about.is_empty() { span.sub { (g.about) } }
                            @for b in g.boards.iter().take(2) {
                                @if !b.scores.is_empty() {
                                    @let top: Vec<String> = b.scores.iter().take(3).map(|s| format!("{} {}", s.name, s.value)).collect();
                                    span.sub { (b.name) ": " (top.join(", ")) }
                                }
                            }
                            span.tag { "mini game" }
                            @if g.all_ages { span.tag.ok { "all ages" } } @else { span.tag { "13 and up" } }
                        }
                    }
                }
            }
        }
    }
}

async fn my_servers(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    my_servers_page(&app, &p, &me, None)
}

/// Your servers, with a new server's token when one was just made: it's
/// shown on this page only, never in an address.
fn my_servers_page(app: &App, p: &Page, me: &Account, new: Option<(i64, String)>) -> Response {
    let list = match app.my_servers(me) {
        Ok(l) => l,
        Err(e) => return fail_page(app, p, e),
    };
    let body = html! {
        h1 { "Your servers" }
        p.sub { "A server shows in the list while it's on and the market can reach it at the address it gives. Put its token in the server's server.toml, with list = true and that address." }
        @if let Some((_, token)) = &new {
            div.note.ok {
                "Your new server's token, shown only this once. Put it in its server.toml:"
                @let toml = format!("list = true\naddress = \"wss://your.server.example\"\nmarket_token = \"{token}\"");
                div.copyline { pre.mono { (toml) } (copy_btn(&toml, "server settings")) }
            }
        }
        @if list.is_empty() {
            div.empty { "No servers yet." }
        } @else {
            ul.rows {
                @for s in &list {
                    li {
                        b { (s.name) }
                        @if s.address.is_empty() { span.sub { "hasn't been in touch yet" } } @else { span.mono { (s.address) (copy_btn(&s.address, "server address")) } }
                        @if s.last_seen > 0 { span.sub { "last heard " (ago(s.last_seen)) } }
                        @if s.hidden { span.tag.bad { "taken off the list by a moderator" } }
                        @else if s.last_seen > 0 && !s.reachable { span.tag.warn { "the market couldn't reach its status page" } }
                        @else if s.reachable { span.tag { "listed" } }
                        form.inline method="post" action={ "/me/servers/" (s.id) "/remove" } { button.btn type="submit" { "Remove" } }
                    }
                }
            }
        }
        div.box style="max-width:520px" {
            h4 { "Add a server" }
            form.stack method="post" action="/me/servers" {
                input name="name" placeholder="Its name" required maxlength="40";
                button.btn.pri type="submit" { "Make a token" }
            }
        }
    };
    layout(app, p, "Your servers", "", body).into_response()
}

#[derive(Deserialize)]
struct AddServerForm {
    name: String,
}

async fn add_server(State(app): State<Shared>, h: HeaderMap, Form(f): Form<AddServerForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.add_server(&me, &f.name) {
        Ok((id, token)) => my_servers_page(&app, &p, &me, Some((id, token))),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn remove_server(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.remove_server(&me, id) {
        Ok(()) => Redirect::to("/me/servers").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn hide_server(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.hide_server(&me, id, true) {
        Ok(()) => Redirect::to("/servers").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

// ---------- devices ----------

/// What the devices page has just made, to show once.
enum Made {
    Nothing,
    Unlinked,
    LinkCode(String),
    Recovery(String),
}

async fn my_devices(State(app): State<Shared>, h: HeaderMap, Query(q): Query<MeQ>) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    devices_page(&app, &p, &me, if q.done == "unlinked" { Made::Unlinked } else { Made::Nothing })
}

/// Your devices: the first, the ones linked since, a code to link another
/// and the recovery code. New codes are shown on this page only.
fn devices_page(app: &App, p: &Page, me: &Account, made: Made) -> Response {
    let (list, recovery) = match (app.devices(me), app.recovery_made(me)) {
        (Ok(l), Ok(r)) => (l, r),
        (Err(e), _) | (_, Err(e)) => return fail_page(app, p, e),
    };
    let body = html! {
        h1 { "Your devices" }
        p.sub { "Play as you on every device: your name, your block head and what you've shared come along. Nobody needs an email or a password." }
        @match &made {
            Made::Unlinked => { div.note.ok { "Unlinked. That device starts an account of its own next time it plays." } }
            Made::LinkCode(code) => {
                div.note.ok {
                    p { "On the new device, in Potluck, choose Settings, then Link a device, and type:" }
                    p { span.bigcode { (pretty(code)) } (copy_btn(&pretty(code), "link code")) }
                    p { "It works once, in the next ten minutes." }
                }
            }
            Made::Recovery(code) => {
                div.note.ok {
                    p { "Your recovery code, shown only this once. Write it down and keep it somewhere safe:" }
                    p { span.bigcode { (pretty(code)) } (copy_btn(&pretty(code), "recovery code")) }
                    p { "If you lose every device, type it in Potluck under Settings, then Link a device. It keeps working until you make a new one, which stops this one working." }
                }
            }
            Made::Nothing => {}
        }
        ul.rows {
            li {
                b { "The first device" }
                span.sub { "started this account " (ago(me.created)) }
                span.tag { "always yours" }
            }
            @for d in &list {
                li {
                    b { @if d.label.is_empty() { "A device" } @else { (d.label) } " " span.sub { "(" (d.short) ")" } }
                    @let what = [d.host.as_str(), d.os.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                    @if !what.is_empty() { span.sub { (what) } }
                    span.sub { "linked " (ago(d.linked)) }
                    span.when { "last here " (ago(d.seen)) }
                    form.inline method="post" action={ "/me/devices/" (d.id) "/rename" } {
                        input type="text" name="name" maxlength="40" placeholder="Rename, e.g. Living room Claw" value=(d.label);
                        button.btn type="submit" { "Rename" }
                    }
                    form.inline method="post" action={ "/me/devices/" (d.id) "/unlink" } { button.btn type="submit" { "Unlink" } }
                }
            }
        }
        div.two {
            div.box {
                h4 { "Link a device" }
                p.sub { "Make a code here, or in Potluck on a device that's already yours, and type it on the new one under Settings, then Link a device." }
                form method="post" action="/me/devices/code" { button.btn.pri type="submit" { "Make a code" } }
            }
            div.box {
                h4 { "Recovery code" }
                @match recovery {
                    Some(at) => p.sub { "You made one " (ago(at)) ". If every device is lost, it brings your account to a new one." },
                    None => p.sub { "If every device is lost, a recovery code brings your account to a new one. Make one and keep it somewhere safe." },
                }
                form method="post" action="/me/recovery" { button.btn type="submit" { @if recovery.is_some() { "Make a new one" } @else { "Make a recovery code" } } }
            }
        }
    };
    layout(app, p, "Your devices", "", body).into_response()
}

async fn device_code(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.link_code(&me) {
        Ok(code) => devices_page(&app, &p, &me, Made::LinkCode(code)),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn make_recovery(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.recovery_code(&me) {
        Ok(code) => devices_page(&app, &p, &me, Made::Recovery(code)),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn unlink_device(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.unlink(&me, id) {
        Ok(()) => Redirect::to("/me/devices?done=unlinked").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RenameForm {
    name: String,
}

async fn rename_device(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>, Form(f): Form<RenameForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.rename_device(&me, id, &f.name) {
        Ok(()) => Redirect::to("/me/devices").into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

// ---------- Jams ----------

fn entries_count(n: usize) -> String {
    if n == 1 { "1 entry".into() } else { format!("{n} entries") }
}

/// "in 3 days", "in 5 h", "in 20 min", or "now" once it's passed.
pub fn until(t: i64) -> String {
    let d = t - now();
    match d {
        i64::MIN..=0 => "now".into(),
        1..=3599 => format!("in {} min", (d + 59) / 60),
        3600..=86399 => format!("in {} h", d / 3600),
        _ => format!("in {} days", d / 86400),
    }
}

/// Days since 1970 for a calendar date (Howard Hinnant's days_from_civil).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Midnight UTC of a YYYY-MM-DD date, as a form's date field sends it.
pub fn parse_day(s: &str) -> Option<i64> {
    let mut it = s.trim().split('-');
    let (y, m, d): (i64, i64, i64) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86400)
}

/// The calendar day of a time, as YYYY-MM-DD (UTC).
pub fn day_of(t: i64) -> String {
    let z = t.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn jam_dates(j: &crate::jams::Jam) -> String {
    if j.running() {
        format!("Runs until {} (ends {})", day_of(j.ends - 1), until(j.ends))
    } else if j.over() {
        format!("Ran {} to {}", day_of(j.starts), day_of(j.ends - 1))
    } else {
        format!("Starts {} ({})", day_of(j.starts), until(j.starts))
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct BoardsQ {
    g: String,
    ages: String,
}

/// The creativity boards: creations, worlds and games played, starred,
/// remixed and run the most.
async fn boards_page(State(app): State<Shared>, h: HeaderMap, Query(q): Query<BoardsQ>) -> Response {
    let p = page(&app, &h);
    // the early testers tab shows once play testing is set up
    let testing = crate::playtest::token(&app).is_some();
    if testing && q.g == "testers" {
        return testers_board(&app, &p);
    }
    let group = crate::boards::GROUPS.iter().find(|(k, _)| *k == q.g).map(|(k, _)| *k).unwrap_or("creations");
    let all_ages = q.ages == "all";
    let boards = match app.boards(group, all_ages) {
        Ok(b) => b,
        Err(e) => return fail_page(&app, &p, e),
    };
    let href = |g: &str, ages: bool| format!("/boards?g={g}{}", if ages { "&ages=all" } else { "" });
    let body = html! {
        h1 { "Boards" }
        p.sub { "What players play, star, remix and build on the most. Plays count once a day for each player." }
        div.chips {
            @for (k, label) in crate::boards::GROUPS {
                a.chip.on[group == k] href=(href(k, all_ages)) { (label) }
            }
            @if testing { a.chip href="/boards?g=testers" { "Early testers" } }
            a.chip.on[all_ages] href=(href(group, !all_ages)) { "Checked for all ages" }
        }
        div.boards {
            @for b in &boards {
                div.box {
                    h4 { (b.title) }
                    @if b.rows.is_empty() {
                        p.sub { "Nothing yet." }
                    } @else {
                        ol.board {
                            @for r in &b.rows {
                                li { a href={ "/c/" (r.creation.code) } { b { (r.creation.name) } } span.sub { " by " (r.creation.maker) } " " span.score { (count(r.value, &b.unit)) } }
                            }
                        }
                    }
                }
            }
        }
    };
    layout(&app, &p, "Boards", "", body).into_response()
}

fn testers_board(app: &App, p: &Page) -> Response {
    let places = match crate::playtest::leaderboard(app) {
        Ok(l) => l,
        Err(e) => return fail_page(app, p, e),
    };
    let body = html! {
        h1 { "Boards" }
        p.sub { "The play testers who help make Potluck better, by the reports they've sent that are open or fixed." }
        div.chips {
            @for (k, label) in crate::boards::GROUPS {
                a.chip href={ "/boards?g=" (k) } { (label) }
            }
            a.chip.on href="/boards?g=testers" { "Early testers" }
        }
        div.boards {
            div.box {
                h4 { "Early testers" }
                @if places.is_empty() {
                    p.sub { "Nothing yet." }
                } @else {
                    ol.board {
                        @for t in &places {
                            li {
                                @if let Some(handle) = &t.handle { a href={ "/@" (handle) } { b { (t.name) } } } @else { b { (t.name) } }
                                " " span.score { (count(t.useful, "report")) ", " (t.fixed) " fixed" }
                            }
                        }
                    }
                }
            }
        }
    };
    layout(app, p, "Early testers", "", body).into_response()
}

async fn jams_page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let all = match app.jams() {
        Ok(l) => l,
        Err(e) => return fail_page(&app, &p, e),
    };
    let current = all.iter().find(|j| j.running() && j.holiday.is_empty()).cloned();
    let holidays: Vec<(&crate::jams::Jam, usize, Vec<Creation>)> = all
        .iter()
        .filter(|j| j.running() && !j.holiday.is_empty())
        .map(|j| (j, app.jam_entries(j).map_or(0, |e| e.len()), p.me.as_ref().and_then(|m| app.could_enter(m, j).ok()).unwrap_or_default()))
        .collect();
    let entries = current.as_ref().map(|j| app.jam_entries(j).unwrap_or_default()).unwrap_or_default();
    let mine = match (&p.me, &current) {
        (Some(me), Some(j)) => app.could_enter(me, j).unwrap_or_default(),
        _ => vec![],
    };
    let past: Vec<(crate::jams::Jam, Vec<crate::jams::Entry>)> = all.iter().filter(|j| j.over()).take(12).map(|j| (j.clone(), app.favourites(j).unwrap_or_default())).collect();
    let coming: Vec<&crate::jams::Jam> = all.iter().filter(|j| !j.running() && !j.over()).collect();
    let body = html! {
        h1 { "Jams" }
        p.sub { "A theme each week. Make something for it, share it to Everyone and enter it here. When the jam ends, the four entries with the most stars go on the Green of every new world for a month." }
        @match &current {
            Some(j) => {
                div.jam {
                    span.kind { "This week" }
                    h2 { a href={ "/jams/" (j.slug) } { (j.theme) } }
                    @if !j.about.is_empty() { p { (j.about) } }
                    p.sub { (jam_dates(j)) " · " (entries_count(entries.len())) }
                    (enter_form(j, &mine))
                }
                @if entries.is_empty() {
                    div.empty { "No entries yet. Yours could be the first." }
                } @else {
                    div.grid { @for e in &entries { (card(&e.creation)) } }
                }
            }
            None => { @if holidays.is_empty() { div.empty { "No jam is running just now." } } }
        }
        @for (j, n, mine) in &holidays {
            div.jam {
                span.kind { "Holiday jam" }
                h2 { a href={ "/jams/" (j.slug) } { (j.theme) } }
                @if !j.about.is_empty() { p { (j.about) } }
                p.sub { (jam_dates(j)) " · " (entries_count(*n)) }
                (enter_form(j, mine))
            }
        }
        @if !coming.is_empty() {
            h2 { "Coming up" }
            ul.rows { @for j in &coming { li { a href={ "/jams/" (j.slug) } { b { (j.theme) } } span.sub { (jam_dates(j)) } } } }
        }
        @if !past.is_empty() {
            h2 { "Past jams" }
            @for (j, favs) in &past {
                h3 { a href={ "/jams/" (j.slug) } { (j.theme) } " " span.sub { (jam_dates(j)) } }
                @if favs.is_empty() { p.sub { "No favorites: nobody entered." } } @else { div.grid { @for e in favs { (card(&e.creation)) } } }
            }
        }
        @if p.me.as_ref().is_some_and(|m| m.moderator) {
            h2 { "Start a jam" }
            form.stack method="post" action="/jams" {
                label { "Theme " input type="text" name="theme" maxlength="60" required placeholder="Things that float"; }
                label { "A few words about it " textarea name="about" maxlength="400" rows="2" {} }
                label { "Starts " input type="date" name="starts"; span.sub { " (today if left empty; days start at midnight UTC)" } }
                label { "Days " input type="number" name="days" min="1" max="31" value="7"; }
                button.btn.pri type="submit" { "Start the jam" }
            }
        }
    };
    layout(&app, &p, "Jams", "", body).into_response()
}

/// The form a maker uses to enter one of their creations.
fn enter_form(j: &crate::jams::Jam, mine: &[Creation]) -> Markup {
    html! {
        @if !mine.is_empty() {
            form.inline method="post" action={ "/jams/" (j.slug) "/enter" } {
                select name="code" aria-label="Your creation" { @for c in mine { option value=(c.code) { (c.name) } } }
                " " button.btn.pri type="submit" { "Enter it" }
            }
        }
    }
}

async fn jam_page(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>, Query(q): Query<MeQ>) -> Response {
    let p = page(&app, &h);
    let j = match app.jam(&slug) {
        Ok(j) => j,
        Err(e) => return fail_page(&app, &p, e),
    };
    let entries = app.jam_entries(&j).unwrap_or_default();
    let mine = match &p.me {
        Some(me) if j.running() => app.could_enter(me, &j).unwrap_or_default(),
        _ => vec![],
    };
    let me = p.me.as_ref().map(|m| m.user_id.clone()).unwrap_or_default();
    let body = html! {
        @if q.done == "entered" { div.note.ok { "Entered. Players can find it here, and stars it gets until the jam ends count." } }
        @if q.done == "left" { div.note.ok { "Taken out of the jam." } }
        span.kind { "Jam" }
        h1 { (j.theme) }
        @if !j.about.is_empty() { p { (j.about) } }
        p.sub { (jam_dates(&j)) " · " (entries_count(entries.len())) }
        (enter_form(&j, &mine))
        @if j.over() && !entries.is_empty() {
            h2 { "Favorites" }
            p.sub { "The most stars while the jam ran. They're on the Green of new worlds for a month after it ends." }
        }
        @if entries.is_empty() {
            div.empty { @if j.over() { "Nobody entered this one." } @else { "No entries yet." } }
        } @else {
            div.grid {
                @for (i, e) in entries.iter().enumerate() {
                    div {
                        (card(&e.creation))
                        p.sub {
                            @if j.over() && i < crate::jams::FAVOURITES { span.tag.ok { "favorite" } " " }
                            (count(e.stars, "star")) " in the jam"
                            @if !j.over() && e.creation.owner == me {
                                form.inline method="post" action={ "/jams/" (j.slug) "/leave" } {
                                    input type="hidden" name="code" value=(e.creation.code);
                                    " " button.btn type="submit" { "Take it out" }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    layout(&app, &p, &j.theme, "", body).into_response()
}

#[derive(Deserialize)]
struct JamForm {
    theme: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    starts: String,
    #[serde(default)]
    days: String,
}

async fn make_jam(State(app): State<Shared>, h: HeaderMap, Form(f): Form<JamForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let starts = if f.starts.trim().is_empty() {
        0
    } else {
        match parse_day(&f.starts) {
            Some(t) => t,
            None => return error_page(&app, &p, 400, "That start date isn't one: use the date picker."),
        }
    };
    let days = f.days.trim().parse().unwrap_or(7);
    match app.make_jam(&me, &f.theme, &f.about, starts, days) {
        Ok(j) => Redirect::to(&format!("/jams/{}", j.slug)).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

#[derive(Deserialize)]
struct CodeForm {
    code: String,
}

async fn enter_jam(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>, Form(f): Form<CodeForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.enter_jam(&me, &slug, &f.code) {
        Ok(j) => Redirect::to(&format!("/jams/{}?done=entered", j.slug)).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}

async fn leave_jam(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>, Form(f): Form<CodeForm>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.leave_jam(&me, &slug, &f.code) {
        Ok(()) => Redirect::to(&format!("/jams/{slug}?done=left")).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}


// ---------- pieces ----------

#[derive(Deserialize, Default)]
#[serde(default)]
struct PiecesQ {
    slot: String,
    sort: String,
}

async fn pieces_page(State(app): State<Shared>, h: HeaderMap, Query(q): Query<PiecesQ>) -> Response {
    let p = page(&app, &h);
    let young = p.me.as_ref().is_some_and(|m| m.young);
    let slot = potluck_pieces::Slot::of(&q.slot);
    let query = crate::pieces::Query { slot: slot.map(|s| s.key().to_string()), sort: q.sort.clone(), ..Default::default() };
    let list = match app.piece_list(p.me.as_ref(), young, &query) {
        Ok(l) => l,
        Err(e) => return fail_page(&app, &p, e),
    };
    let sort = if q.sort == "new" { "new" } else { "stars" };
    let body = html! {
        h1 { "Pieces" }
        p.sub { "Hair, hats, glasses, things for your back and your neck, made by players. Wear one in the game: Your look, Make your own, Library." }
        nav.tabs {
            a href={ "/pieces?sort=" (sort) } aria-current=[slot.is_none().then_some("page")] { "All" }
            @for s in potluck_pieces::SLOTS {
                a href={ "/pieces?slot=" (s.key()) "&sort=" (sort) } aria-current=[(slot == Some(s)).then_some("page")] { (s.label()) }
            }
        }
        nav.tabs {
            a href={ "/pieces?sort=stars" @if let Some(s) = slot { "&slot=" (s.key()) } } aria-current=[(sort == "stars").then_some("page")] { "Most starred" }
            a href={ "/pieces?sort=new" @if let Some(s) = slot { "&slot=" (s.key()) } } aria-current=[(sort == "new").then_some("page")] { "New" }
        }
        @if list.is_empty() {
            p { "Nothing here yet." }
        } @else {
            div.pieces {
                @for l in &list {
                    a.piececard href={ "/pieces/" (l.id) } {
                        span.kind { (l.slot) }
                        span.name { (l.name) }
                        span.sub { "by " (if l.by.is_empty() { "someone" } else { l.by.as_str() }) " · " (l.stars) " stars" }
                    }
                }
            }
        }
    };
    layout(&app, &p, "Pieces", "", body).into_response()
}

async fn piece_page(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>) -> Response {
    let p = page(&app, &h);
    let young = p.me.as_ref().is_some_and(|m| m.young);
    let listed = {
        let db = app.db();
        crate::pieces::get(&db, &id).ok().flatten()
    };
    let Some((l, ..)) = listed.filter(|(l, hidden, owner)| crate::pieces::visible(l, *hidden, owner, p.me.as_ref(), young)) else {
        return error_page(&app, &p, 404, "No piece has that id, or it isn't shown yet.");
    };
    let bytes = match app.piece_file(p.me.as_ref(), young, &id).await {
        Ok(b) => b,
        Err(e) => return fail_page(&app, &p, e),
    };
    // inside a script tag, so nothing may close it
    let json = String::from_utf8_lossy(&bytes).replace('<', "\\u003c");
    let body = html! {
        h1 { (l.name) }
        p.sub { span.kind { (l.slot) } " by " (if l.by.is_empty() { "someone" } else { l.by.as_str() }) " · " (l.stars) " stars" @if l.status != "listed" { " · " b { (l.status) } } }
        div id="pieceview" tabindex="0" role="img" aria-label={ "A 3D view of " (l.name) ", turned with the mouse or the arrow keys" } {}
        div.pview-buttons {
            button id="pv-front" type="button" { "Front" }
            button id="pv-side" type="button" { "Side" }
            button id="pv-back" type="button" { "Back" }
        }
        script id="piecedata" type="application/json" { (PreEscaped(json)) }
        script src="/static/piece.js" defer {}
        p { "To wear it: in the game, Your look, Make your own, Library." }
        p.sub { "Its id is " code { (l.id) } "." }
    };
    layout(&app, &p, &l.name, "", body).into_response()
}


async fn robots(State(app): State<Shared>) -> String {
    format!(
        "User-agent: *\nDisallow: /review\nDisallow: /git/\nDisallow: /f/\nDisallow: /me\nDisallow: /signin\nDisallow: /fleet\nDisallow: /playtest\nDisallow: /api/\nSitemap: {}/sitemap.xml\n",
        app.cfg.public_url.trim_end_matches('/')
    )
}

/// Every creation a stranger may see and a search engine may list: the
/// same ones the public API shows (checked for all ages).
async fn sitemap(State(app): State<Shared>) -> Response {
    let base = app.cfg.public_url.trim_end_matches('/').to_string();
    let mut urls = vec![format!("{base}/"), format!("{base}/boards"), format!("{base}/servers"), format!("{base}/jams")];
    let mut after = 0;
    while urls.len() < 50_000 {
        match app.public_creations("", after, crate::public::PAGE_MAX) {
            Ok((list, next)) => {
                urls.extend(list.iter().filter_map(|c| c["code"].as_str()).map(|c| format!("{base}/c/{c}")));
                match next {
                    Some(n) => after = n,
                    None => break,
                }
            }
            Err(e) => return fail_page(&app, &page(&app, &HeaderMap::new()), e),
        }
    }
    let body: String = urls.iter().map(|u| format!("<url><loc>{u}</loc></url>")).collect();
    ([(header::CONTENT_TYPE, "application/xml"), (header::CACHE_CONTROL, "public, max-age=3600")], format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{body}</urlset>")).into_response()
}


#[cfg(test)]
mod piece_review_tests {
    use super::*;

    fn listed(status: &str) -> crate::pieces::Listed {
        crate::pieces::Listed { id: "abc".into(), slot: "legs".into(), name: "Stockings".into(), tags: vec![], by: "Mythology_geek".into(), stars: 0, status: status.into(), all_ages: false, why: String::new(), created: 0 }
    }

    #[test]
    fn the_review_page_shows_waiting_pieces_with_their_decisions() {
        let html = piece_rows(&[listed("waiting")]).into_string();
        assert!(html.contains("Stockings") && html.contains("Mythology_geek") && html.contains("/review/piece/abc"), "{html}");
        assert!(html.contains("list_all") && html.contains("reject"), "{html}");
        let reported = piece_rows(&[listed("listed")]).into_string();
        assert!(reported.contains("dismiss") && reported.contains("remove") && !reported.contains("list_all"), "{reported}");
        assert!(piece_rows(&[]).into_string().is_empty());
    }
}
