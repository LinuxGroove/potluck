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
use crate::web::{ago, copy_btn, error_page, layout, page, same_site};

pub fn routes() -> Router<Shared> {
    Router::new()
        // apart from the rest: a screenshot is bigger than anything else sent
        .route("/playtest/{secret}", get(show).post(send).layer(DefaultBodyLimit::max(playtest::SHOT_MAX + 256 * 1024)))
        .route("/playtest/{secret}/name", post(name))
        .route("/playtest/{secret}/board", post(board))
        .route("/playtest-shots/{file}", get(shot))
}

const STYLE: &str = r#"
.pt{max-width:720px;margin:0 auto}
.pt>.sub{margin-bottom:14px}
.pt .field input,.pt .field textarea{width:100%}
.pt textarea{min-height:9em;resize:vertical}
.pt input[type=file]{max-width:100%}
.pt ol{padding-left:22px;display:grid;gap:6px}
.pt .report{display:flex;gap:10px;align-items:baseline;flex-wrap:wrap}
.pt .report a{font-weight:700;overflow-wrap:anywhere}
.pt .report .when{margin-left:auto;color:var(--dim);font-size:13px}
.pt form .btn{min-height:44px}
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

/// What a form sent, kept to fill it in again when something was wrong.
#[derive(Default)]
struct Typed {
    title: String,
    body: String,
    device: String,
}

#[derive(Deserialize, Default)]
struct ShowQ {
    #[serde(default)]
    done: String,
}

async fn show(State(app): State<Shared>, h: HeaderMap, Path(secret): Path<String>, Query(q): Query<ShowQ>) -> Response {
    let Some(t) = whose(&app, &secret) else { return not_found(&app, &h) };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(6), playtest::sync(&app, false)).await;
    render(&app, &h, &t, &secret, &q.done, None, &Typed::default())
}

fn render(app: &App, h: &HeaderMap, t: &Tester, secret: &str, done: &str, wrong: Option<&Fail>, typed: &Typed) -> Response {
    let health = playtest::health(app);
    let base = format!("/playtest/{secret}");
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
                " This page is yours alone: don't share its address."
            }
            @if let Some(f) = wrong { p.note.bad role="alert" { (f.message) } }
            @match done {
                "sent" => p.note.ok role="status" { "Thank you! Your feedback is in the list below." },
                "name" => p.note.ok role="status" { "That's your player name now." },
                "board" => p.note.ok role="status" { "Saved." },
                _ => {}
            }
            @if !health.open { p.note.warn { "Testing is closed for now. What you sent is still listed here." } }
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
            } @else {
                @if let Some(a) = &linked {
                    div.box { h4 { "Your game account" } p { "Linked to " a href={ "/@" (a.handle) } { "@" (a.handle) } "." } }
                } @else if let Some(code) = &code {
                    (link_box(code))
                }
                @if health.open { (feedback_form(&base, typed)) }
            }
            @if !reports.is_empty() { (list(app, &reports, checked)) }
            @if !t.name.is_empty() {
                form.box method="post" action={ (base) "/board" } {
                    label { input type="checkbox" name="show" value="1" checked[t.on_board]; " Show me on the " a href="/boards?g=testers" { "early testers board" } }
                    " " button.btn type="submit" { "Save" }
                }
            }
        }
    };
    let status = wrong.and_then(|f| StatusCode::from_u16(f.status).ok()).unwrap_or(StatusCode::OK);
    private((status, layout(app, &page(app, h), "Play testing", "", body)).into_response())
}

fn link_box(code: &str) -> Markup {
    html! {
        div.box {
            h2 { "Link your game account" }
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

fn feedback_form(base: &str, typed: &Typed) -> Markup {
    html! {
        div.box {
            h2 { "Send feedback" }
            p.note.warn { "For invited grown-ups. What you write and any screenshot become public on GitHub, so leave out names and contact details, and check your picture for them too." }
            form method="post" action=(base) enctype="multipart/form-data" {
                input type="hidden" name="nonce" value=(codes::token());
                label.field { "A short title" input type="text" name="title" maxlength=(playtest::TITLE_MAX) value=(typed.title) required; }
                label.field { "What happened?" textarea name="body" maxlength=(playtest::BODY_MAX) required { (typed.body) } }
                label.field { "What device were you on? (optional)" input type="text" name="device" maxlength=(playtest::DEVICE_MAX) value=(typed.device); }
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
        div.box {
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

async fn send(State(app): State<Shared>, h: HeaderMap, Path(secret): Path<String>, form: Result<Multipart, axum::extract::multipart::MultipartRejection>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let Some(t) = whose(&app, &secret) else { return not_found(&app, &h) };
    let unread = Fail { status: 413, message: "that didn't arrive whole: a screenshot is up to 8 MB".into() };
    let Ok(mut form) = form else { return render(&app, &h, &t, &secret, "", Some(&unread), &Typed::default()) };
    let (mut typed, mut nonce, mut shot) = (Typed::default(), String::new(), Vec::new());
    loop {
        let field = match form.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(_) => return render(&app, &h, &t, &secret, "", Some(&unread), &typed),
        };
        let name = field.name().unwrap_or("").to_string();
        let Ok(bytes) = field.bytes().await else { return render(&app, &h, &t, &secret, "", Some(&unread), &typed) };
        let text = || String::from_utf8_lossy(&bytes).into_owned();
        match name.as_str() {
            "nonce" => nonce = text(),
            "title" => typed.title = text(),
            "body" => typed.body = text(),
            "device" => typed.device = text(),
            "shot" => shot = bytes.to_vec(),
            _ => {}
        }
    }
    let new = playtest::NewReport { nonce: &nonce, title: &typed.title, body: &typed.body, device: &typed.device, shot: &shot };
    if let Err(e) = playtest::submit(&app, &t, new).await {
        return render(&app, &h, &t, &secret, "", Some(&e), &typed);
    }
    // filed now if GitHub answers soon; the chores try again if not
    let filing = app.clone();
    let task = tokio::spawn(async move { playtest::file_waiting(&filing).await });
    let _ = tokio::time::timeout(std::time::Duration::from_secs(8), task).await;
    private(Redirect::to(&format!("/playtest/{secret}?done=sent")).into_response())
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
            return render(&app, &h, &t, &secret, "", Some(&e), &Typed::default());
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
