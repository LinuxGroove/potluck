//! A play tester's own page, at a secret address: pick a player name, link
//! the game, send feedback and see what became of it. Nothing links here, no
//! search engine may list it, and a wrong or ended address is just not found.

use axum::extract::{DefaultBodyLimit, Form, Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use maud::{html, Markup, PreEscaped};
use serde::Deserialize;

use crate::api::Shared;
use crate::codes::{self, pretty};
use crate::market::{App, Fail};
use crate::playtest::{self, Report, Status, Tester};
use crate::playtest_guide::{self as guide, Platform, World};
use crate::web::{ago, copy_btn, error_page, layout, need_me, page, same_site};

pub fn routes() -> Router<Shared> {
    Router::new()
        // apart from the rest: a screenshot is bigger than anything else sent
        .route("/playtest/{secret}", get(show).post(send).layer(DefaultBodyLimit::max(playtest::SHOT_MAX + 256 * 1024)))
        .route("/playtest/{secret}/name", post(name))
        .route("/playtest/{secret}/board", post(board))
        // the same page for a tester signed in with the account they linked
        .route("/me/playtest", get(my_show).post(my_send).layer(DefaultBodyLimit::max(playtest::SHOT_MAX + 256 * 1024)))
        .route("/me/playtest/board", post(my_board))
        .route("/playtest-shots/{file}", get(shot))
}

/// Every guide section starts open, so a first visit shows everything. The
/// page notes in this browser that it has been seen, and later visits start
/// with the sections closed so the form is near the top. A chip or link to
/// a section opens it.
const SECTIONS_JS: &str = r#"<script>(function(){var k='potluck-playtest-seen',s=document.querySelectorAll('.pt details.sec');
try{if(localStorage.getItem(k)){s.forEach(function(d){d.open=false})}localStorage.setItem(k,'1')}catch(e){}
function go(){var d=document.getElementById(location.hash.slice(1));if(d&&d.tagName=='DETAILS'){d.open=true;d.scrollIntoView()}}
addEventListener('hashchange',go);if(location.hash)go()})()</script>"#;

const STYLE: &str = r#"
.pt{max-width:720px;margin:0 auto}
.pt.wide{max-width:none;margin:0}
.pt>.sub{margin-bottom:14px}
.pt .field input,.pt .field textarea{width:100%}
.pt textarea{min-height:9em;resize:vertical}
.pt input[type=file]{max-width:100%}
.pt ol{padding-left:22px;display:grid;gap:6px}
.pt .report{display:flex;gap:10px;align-items:baseline;flex-wrap:wrap}
.pt .report a{font-weight:700;overflow-wrap:anywhere}
.pt .report .when{margin-left:auto;color:var(--dim);font-size:13px}
.pt form .btn{min-height:44px}
.pt select{width:100%;min-height:44px;font:inherit}
.pt .box{scroll-margin-top:8px}
.pt details.sec>summary{cursor:pointer;min-height:44px;display:flex;align-items:center}
.pt details.sec>summary h2{margin:0;display:inline}
.pt .toc{display:flex;flex-wrap:wrap;gap:8px;margin:0 0 16px}
.pt h3{margin:16px 0 6px}
.pt ul{padding-left:22px;display:grid;gap:6px}
.pt dt{font-weight:700;margin-top:10px}
.pt dd{margin:2px 0 0}
.pt summary{font-weight:700;cursor:pointer;padding:10px 0}
.pt pre{overflow-x:auto;padding:10px;border-radius:8px;border:1px solid var(--line)}
.pt .scroll{overflow-x:auto}
.pt table{border-collapse:collapse;width:100%}
.pt td,.pt th{text-align:left;padding:6px 8px;border-bottom:1px solid var(--line);vertical-align:top}
"#;

/// Keeps the address out of caches, search engines and other sites' logs.
/// `same-origin`, not `no-referrer`, which would blank the Origin the forms
/// are checked by.
fn private(mut r: Response) -> Response {
    let h = r.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    h.insert("x-robots-tag", HeaderValue::from_static("noindex, nofollow"));
    r
}

fn not_found(app: &App, h: &HeaderMap) -> Response {
    private(error_page(app, &page(app, h), 404, "There's nothing here."))
}

/// The tester this address belongs to, when play testing is set up at all.
fn whose(app: &App, secret: &str) -> Option<Tester> {
    playtest::token(app)?;
    playtest::by_secret(&app.db(), secret)
}

fn base(secret: Option<&str>) -> String {
    secret.map_or_else(|| "/me/playtest".to_string(), |s| format!("/playtest/{s}"))
}

/// What a form sent, kept to fill it in again when something was wrong.
#[derive(Default)]
struct Typed {
    title: String,
    body: String,
    device: String,
    /// The place chooser's value.
    place: String,
}

#[derive(Deserialize, Default)]
struct ShowQ {
    #[serde(default)]
    done: String,
}

async fn show(State(app): State<Shared>, h: HeaderMap, Path(secret): Path<String>, Query(q): Query<ShowQ>) -> Response {
    let Some(t) = whose(&app, &secret) else { return not_found(&app, &h) };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(6), playtest::sync(&app, false)).await;
    let worlds = guide::worlds(&app).await;
    render(&app, &h, &worlds, &t, Some(&secret), &q.done, None, &Typed::default())
}

/// The signed-in tester, or where to send someone who isn't one.
fn mine(app: &App, h: &HeaderMap) -> Result<Tester, Response> {
    let p = page(app, h);
    let me = need_me(app, &p)?;
    let t = playtest::by_account(&app.db(), &me.user_id);
    t.ok_or_else(|| not_found(app, h))
}

async fn my_show(State(app): State<Shared>, h: HeaderMap, Query(q): Query<ShowQ>) -> Response {
    let t = match mine(&app, &h) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(6), playtest::sync(&app, false)).await;
    let worlds = guide::worlds(&app).await;
    render(&app, &h, &worlds, &t, None, &q.done, None, &Typed::default())
}

/// Play testing on a linked tester's player page.
pub(crate) async fn my_box(app: &App, account: &str) -> Option<Markup> {
    playtest::token(app)?;
    let t = playtest::by_account(&app.db(), account)?;
    let _ = tokio::time::timeout(std::time::Duration::from_secs(6), playtest::sync(app, false)).await;
    let reports = playtest::reports_of(&app.db(), t.id).unwrap_or_default();
    let fixed = reports.iter().filter(|r| r.status() == Status::Fixed).count();
    let open = playtest::health(app).open;
    Some(html! {
        style { (PreEscaped(STYLE)) }
        div.pt.wide {
            h2 { "Play testing" }
            p { "You're a play tester, as " b { (t.name) } ". " (crate::web::count(reports.len() as i64, "report")) " sent, " (fixed) " fixed." }
            p { a.btn.pri href="/me/playtest" { @if open { "Send feedback" } @else { "Your play testing" } } " " a.btn href="/boards?g=testers" { "Early testers board" } }
            @if !reports.is_empty() { (list(app, &reports[..reports.len().min(5)], 0)) }
        }
    })
}

/// `secret` is the address's, or None on the signed-in tester's own page.
#[allow(clippy::too_many_arguments)]
fn render(app: &App, h: &HeaderMap, worlds: &[World], t: &Tester, secret: Option<&str>, done: &str, wrong: Option<&Fail>, typed: &Typed) -> Response {
    let health = playtest::health(app);
    let base = base(secret);
    let platform = Platform::of(h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or(""));
    let (reports, linked, code, checked) = {
        let db = app.db();
        let reports = playtest::reports_of(&db, t.id).unwrap_or_default();
        let linked = if t.account.is_empty() { None } else { crate::db::account(&db, &t.account).ok().flatten() };
        // a new code each time the page is loaded, while there's linking to do
        let code = if linked.is_none() && !t.name.is_empty() && health.open { playtest::link_code(&db, t.id).ok() } else { None };
        (reports, linked, code, health.synced)
    };
    let body = html! {
        style { (PreEscaped(STYLE)) }
        div.pt {
            h1 { "Play testing" }
            p.sub {
                @if t.name.is_empty() { "Thanks for testing Potluck." } @else { "Thanks for testing Potluck, " b { (t.name) } "." }
                @if secret.is_some() { " This page is yours alone: don't share its address." }
            }
            @if let Some(f) = wrong { p.note.bad role="alert" { (f.message) } }
            @match done {
                "sent" => p.note.ok role="status" { "Thank you! Your feedback is in the list below." },
                "name" => p.note.ok role="status" { "That's your player name now." },
                "board" => p.note.ok role="status" { "Saved." },
                _ => {}
            }
            @if !health.open { p.note.warn { "Testing is closed for now. What you sent is still listed here." } }
            nav.toc aria-label="On this page" {
                @for (id, words) in guide::CONTENTS { a.chip href={ "#" (id) } { (words) } }
                a.chip.on href="#send" { "Send feedback" }
            }
            @if t.name.is_empty() {
                @if health.open {
                    div.box {
                        h2 { "First, pick a player name" }
                        p { "It's how you appear on the early testers board. Don't use your real name." }
                        form method="post" action={ (base) "/name" } {
                            label.field { "Player name" input type="text" name="name" minlength="3" maxlength="20" required autocomplete="off"; }
                            button.btn.pri type="submit" { "Save name" }
                        }
                    }
                }
            }
            (guide::about())
            (guide::install(app, platform))
            (guide::first_launch())
            @if let Some(a) = &linked {
                details.box.sec id="link" open { summary { h2 { "Your game account" } } p { "Linked to " @if !a.name.is_empty() { b { (a.name) } " (" } a href={ "/@" (a.handle) } { "@" (a.handle) } @if !a.name.is_empty() { ")" } ". Your player name above is only for the testers board. You're in the closed beta, and " a href="/me" { "your player page" } " shows your testing too." } }
            } @else if let Some(code) = &code {
                (link_box(code))
            } @else {
                details.box.sec id="link" open { summary { h2 { "Link your account" } } p { @if health.open { "Pick your player name at the top of this page first; your code then shows here." } @else { "Linking opens again when testing does." } } }
            }
            (guide::servers(worlds))
            (guide::minigames())
            (guide::controls())
            (guide::testing())
            @if !t.name.is_empty() && health.open {
                (feedback_form(&base, typed, worlds))
            } @else {
                div.box id="send" { h2 { "Send feedback" } p { @if health.open { "Pick your player name at the top of this page first." } @else { "Testing is closed for now." } } }
            }
            @if !reports.is_empty() { (list(app, &reports, checked)) }
            @if !t.name.is_empty() {
                form.box method="post" action={ (base) "/board" } {
                    label { input type="checkbox" name="show" value="1" checked[t.on_board]; " Show me on the " a href="/boards?g=testers" { "early testers board" } }
                    " " button.btn type="submit" { "Save" }
                }
            }
            (PreEscaped(SECTIONS_JS))
        }
    };
    let status = wrong.and_then(|f| StatusCode::from_u16(f.status).ok()).unwrap_or(StatusCode::OK);
    private((status, layout(app, &page(app, h), "Play testing", "", body)).into_response())
}

fn link_box(code: &str) -> Markup {
    html! {
        details.box.sec id="link" open {
            summary { h2 { "Link your game account" } }
            p { span.bigcode { (pretty(code)) (copy_btn(&pretty(code), "link code")) } }
            ol {
                li { "Open Potluck, go to " b { "Settings" } ", the " b { "You" } " page, and choose " b { "Link a device" } "." }
                li { "Type this code into " b { "A code from another device, or a recovery code" } "." }
                li { "Choose " b { "Play as that account here" } ". Your account and device stay as they are: this only connects your game account to your play testing." }
                li { "Reload this page. It shows your linked account." }
            }
            p.sub { "The code works once, for ten minutes. Reloading the page makes a new one. You can send feedback before linking." }
        }
    }
}

fn feedback_form(base: &str, typed: &Typed, worlds: &[World]) -> Markup {
    let (own, servers) = guide::place_choices(worlds);
    html! {
        div.box id="send" {
            h2 { "Send feedback" }
            p.note.warn { "What you write and any screenshot become public on GitHub, so leave out names and contact details, and check your picture for them too." }
            form method="post" action=(base) enctype="multipart/form-data" {
                input type="hidden" name="nonce" value=(codes::token());
                label.field { "Brief title" input type="text" name="title" maxlength=(playtest::TITLE_MAX) value=(typed.title) required; }
                label.field {
                    "Where were you playing?"
                    select name="place" required {
                        option value="" { "Choose one" }
                        optgroup label="Not on a server" {
                            @for (value, words) in &own { option value=(value) selected[*value == typed.place] { (words) } }
                        }
                        optgroup label="On a server (which world or mini game)" {
                            @for (value, words) in &servers { option value=(value) selected[*value == typed.place] { (words) } }
                        }
                    }
                }
                label.field { "Description" textarea name="body" maxlength=(playtest::BODY_MAX) required { (typed.body) } }
                label.field { "Your device and game version (optional)" input type="text" name="device" maxlength=(playtest::DEVICE_MAX) value=(typed.device); }
                label.field { "Screenshot (optional: PNG, JPEG or WebP, up to 8 MB)" input type="file" name="shot" accept="image/png,image/jpeg,image/webp"; }
                button.btn.pri type="submit" { "Send feedback" }
            }
        }
    }
}

pub(crate) fn status_tag(s: Status) -> Markup {
    let class = match s {
        Status::Fixed => "tag ok",
        Status::Open | Status::Sending => "tag warn",
        Status::WontFix => "tag bad",
        Status::Duplicate | Status::Gone => "tag",
    };
    html! { span class=(class) { (s.label()) } }
}

pub(crate) fn issue_url(app: &App, issue: i64) -> String {
    format!("https://github.com/{}/issues/{issue}", app.cfg.playtest_repo)
}

fn list(app: &App, reports: &[Report], checked: i64) -> Markup {
    html! {
        div.box id="yours" {
            h2 { "Your feedback" }
            ul.rows {
                @for r in reports {
                    li.report {
                        (status_tag(r.status()))
                        @if r.issue > 0 && !r.gone { a href=(issue_url(app, r.issue)) rel="noreferrer" { (r.shown_title()) } }
                        @else { b { (r.shown_title()) } }
                        @if r.status() == Status::Open {
                            span.sub { @if r.assignees.is_empty() { "not assigned yet" } @else { "assigned to " (r.assignees.join(", ")) } }
                        }
                        span.when { (ago(r.created)) }
                    }
                }
            }
            p.sub {
                "Fixed means the report was closed as done; the fix may not be in your game yet."
                @if checked > 0 { " Checked with GitHub " (ago(checked)) "." }
            }
        }
    }
}

type Sent = Result<Multipart, axum::extract::multipart::MultipartRejection>;

async fn send(State(app): State<Shared>, h: HeaderMap, Path(secret): Path<String>, form: Sent) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let Some(t) = whose(&app, &secret) else { return not_found(&app, &h) };
    take(app, h, t, Some(&secret), form).await
}

async fn my_send(State(app): State<Shared>, h: HeaderMap, form: Sent) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    match mine(&app, &h) {
        Ok(t) => take(app, h, t, None, form).await,
        Err(r) => r,
    }
}

async fn take(app: Shared, h: HeaderMap, t: Tester, secret: Option<&str>, form: Sent) -> Response {
    let worlds = guide::worlds(&app).await;
    let unread = Fail { status: 413, message: "that didn't arrive whole: a screenshot is up to 8 MB".into() };
    let Ok(mut form) = form else { return render(&app, &h, &worlds, &t, secret, "", Some(&unread), &Typed::default()) };
    let (mut typed, mut nonce, mut shot) = (Typed::default(), String::new(), Vec::new());
    loop {
        let field = match form.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(_) => return render(&app, &h, &worlds, &t, secret, "", Some(&unread), &typed),
        };
        let name = field.name().unwrap_or("").to_string();
        let Ok(bytes) = field.bytes().await else { return render(&app, &h, &worlds, &t, secret, "", Some(&unread), &typed) };
        let text = || String::from_utf8_lossy(&bytes).into_owned();
        match name.as_str() {
            "nonce" => nonce = text(),
            "title" => typed.title = text(),
            "body" => typed.body = text(),
            "device" => typed.device = text(),
            "place" => typed.place = text(),
            "shot" => shot = bytes.to_vec(),
            _ => {}
        }
    }
    let new = playtest::NewReport { nonce: &nonce, title: &typed.title, body: &typed.body, device: &typed.device, place: &guide::place_words(&typed.place, &worlds), shot: &shot };
    if let Err(e) = playtest::submit(&app, &t, new).await {
        return render(&app, &h, &worlds, &t, secret, "", Some(&e), &typed);
    }
    // filed now if GitHub answers soon; the chores try again if not
    let filing = app.clone();
    let task = tokio::spawn(async move { playtest::file_waiting(&filing).await });
    let _ = tokio::time::timeout(std::time::Duration::from_secs(8), task).await;
    private(Redirect::to(&format!("{}?done=sent", base(secret))).into_response())
}

#[derive(Deserialize)]
struct NameForm {
    name: String,
}

async fn name(State(app): State<Shared>, h: HeaderMap, Path(secret): Path<String>, Form(f): Form<NameForm>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let Some(t) = whose(&app, &secret) else { return not_found(&app, &h) };
    // chosen once; after that only an admin changes it
    if t.name.is_empty() && playtest::health(&app).open {
        if let Err(e) = playtest::set_name(&app, t.id, &f.name) {
            return render(&app, &h, &guide::worlds(&app).await, &t, Some(&secret), "", Some(&e), &Typed::default());
        }
    }
    private(Redirect::to(&format!("/playtest/{secret}?done=name")).into_response())
}

#[derive(Deserialize)]
struct BoardForm {
    #[serde(default)]
    show: String,
}

async fn board(State(app): State<Shared>, h: HeaderMap, Path(secret): Path<String>, Form(f): Form<BoardForm>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let Some(t) = whose(&app, &secret) else { return not_found(&app, &h) };
    let _ = app.db().execute("UPDATE playtesters SET on_board = ?2 WHERE id = ?1", crate::sql::params![t.id, f.show == "1"]);
    private(Redirect::to(&format!("/playtest/{secret}?done=board")).into_response())
}

async fn my_board(State(app): State<Shared>, h: HeaderMap, Form(f): Form<BoardForm>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let t = match mine(&app, &h) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let _ = app.db().execute("UPDATE playtesters SET on_board = ?2 WHERE id = ?1", crate::sql::params![t.id, f.show == "1"]);
    private(Redirect::to("/me/playtest?done=board").into_response())
}

/// Screenshots are public, since the issues that show them are.
async fn shot(State(app): State<Shared>, Path(file): Path<String>) -> Response {
    match playtest::shot(&app, &file) {
        Some((bytes, kind)) => (
            [(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=3600"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")],
            [("x-robots-tag", "noindex")],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
