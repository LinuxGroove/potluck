//! The fleet's web console at `/fleet` (docs/multi-world-plan.md, section
//! 12), for the fleet's staff: every node and world at a glance with a
//! diagram, graphs of players and tick times, the busy times of the week,
//! unique players counted by salted hashes, backups, broadcasts,
//! maintenance on a calendar, commands as the console, and moving worlds.
//!
//! Anything that interrupts play is a plan first: the server keeps it with
//! a token and shows what it will do and to how many players, and only the
//! same person confirming that token (typing the world's name for stopping,
//! moving or forgetting one) makes it happen. A page can't skip that step,
//! because the server does it, not the page.

mod arcade;
mod picker;
mod schedule;
mod templates;
mod games;
mod testing;
mod shop;
mod video;
mod worlds;

use std::sync::Arc;

use axum::extract::{Form, Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use maud::{html, Markup, PreEscaped};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::Shared;
use crate::db::{now, Account};
use crate::fleet::{self, Fleet, Role, DOWN_AFTER};
use crate::market::{App, Fail};
use crate::web::{error_page, layout, same_site, Page};

/// `web::page`, with the console's header in place of the market's.
fn page(app: &App, h: &HeaderMap) -> Page {
    Page { console: true, ..crate::web::page(app, h) }
}

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/fleet", get(overview))
        .route("/fleet/w/{id}", get(world_page))
        .route("/fleet/w/{id}/settings", get(worlds::settings_page).post(worlds::save_settings))
        .route("/fleet/new", get(worlds::new_page).post(worlds::new_world))
        .route("/fleet/creations", get(picker::page))
        .route("/fleet/games", get(games::page))
        .route("/fleet/games/new", get(games::new_page))
        .route("/fleet/games/{id}/edit", get(games::edit_page))
        .route("/fleet/games/save", post(games::save))
        .route("/fleet/games/deploy", post(games::deploy))
        .route("/fleet/schedule", get(schedule::page))
        .route("/fleet/schedule/add", post(schedule::add))
        .route("/fleet/templates", get(templates::list_page))
        .route("/fleet/templates/save", post(templates::save))
        .route("/fleet/templates/import", post(templates::import))
        .route("/fleet/templates/{id}/export", get(templates::export))
        .route("/fleet/templates/{id}/publish", get(templates::publish_page).post(templates::publish))
        .route("/fleet/plan", post(plan))
        .route("/fleet/confirm", post(confirm))
        .route("/fleet/nodes", post(add_node))
        .route("/fleet/staff", post(set_staff))
        .route("/fleet/audit", get(audit_page))
        .route("/fleet/shop", get(shop::page))
        .route("/fleet/shop/back", post(shop::back))
        .route("/fleet/shop/stop", post(shop::stop))
        .route("/fleet/video", get(video::page))
        .route("/fleet/video/decide", post(video::decide))
        .route("/fleet/video/end", post(video::stop))
        .route("/fleet/video/who", post(video::who))
        .route("/fleet/arcade", get(arcade::page))
        .route("/fleet/arcade/limits", post(arcade::limits))
        .route("/fleet/arcade/game", post(arcade::game))
        .route("/fleet/testing", get(testing::testing_page))
        .route("/fleet/testing/add", post(testing::add))
        .route("/fleet/testing/tester", post(testing::change_tester))
        .route("/fleet/testing/token", post(testing::token))
        .route("/fleet/testing/sync", post(testing::check_now))
        .route("/fleet/testing/shot", post(testing::remove_shot))
}

/// Signing in to the console: with GitHub (`github_client_id`), for
/// accounts the staff list names by GitHub id, or by a one-time link from
/// `potluck-share console-link NAME` (`console_link`), which works when
/// GitHub doesn't.
pub fn signin_routes() -> Router<Shared> {
    Router::new()
        .route("/fleet/signin", get(signin_page))
        .route("/fleet/signin/{ticket}", get(console_signin))
        .route("/fleet/github", get(github_start))
        .route("/fleet/github/callback", get(github_back))
        .route("/fleet/signout", post(signout))
}

/// The console's own cookie, apart from the market's.
const FLEET_COOKIE: &str = "potluck_fleet";
const STATE_COOKIE: &str = "potluck_fleet_state";

fn cookie_of(h: &HeaderMap, name: &str) -> Option<String> {
    let cookies = h.get(axum::http::header::COOKIE)?.to_str().ok()?;
    cookies.split(';').find_map(|c| c.trim().strip_prefix(&format!("{name}="))).map(|s| s.to_string())
}

/// Where the console is reached, for GitHub's callback and cookies.
fn origin(app: &App) -> String {
    app.cfg.console_origin().unwrap_or_else(|| app.cfg.public_url.clone())
}

fn secure(app: &App) -> &'static str {
    if origin(app).starts_with("https://") {
        "; Secure"
    } else {
        ""
    }
}

async fn signin_page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let github = !app.cfg.github_client_id.is_empty();
    let body = html! {
        div.fleet {
            h1 { "The fleet's console" }
            @if github {
                p { a.button href="/fleet/github" { "Sign in with GitHub" } }
                p.note { "Only GitHub accounts on the fleet's staff list get in." }
            } @else {
                p { "GitHub sign-in isn't set up here." }
            }
            p.note { "On the market's machine, " code { "potluck-market.admin console-link NAME" } " makes a one-time link instead." }
        }
    };
    layout(&app, &p, "Fleet sign-in", "", body).into_response()
}

async fn console_signin(State(app): State<Shared>, h: HeaderMap, Path(ticket): Path<String>) -> Response {
    let p = page(&app, &h);
    match app.use_ticket(&ticket) {
        Ok((session, _)) => {
            let cookie = format!("{}={session}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{}", crate::web::COOKIE, 7 * 86400, secure(&app));
            ([(axum::http::header::SET_COOKIE, cookie)], Redirect::to("/fleet")).into_response()
        }
        Err(e) => oops(&app, &p, e),
    }
}

/// Off to GitHub, with a state kept in a cookie to check on the way back.
async fn github_start(State(app): State<Shared>, h: HeaderMap) -> Response {
    if app.cfg.github_client_id.is_empty() {
        return error_page(&app, &page(&app, &h), 404, "GitHub sign-in isn't set up here.");
    }
    let state = crate::codes::token();
    let back = format!("{}/fleet/github/callback", origin(&app));
    let mut url = reqwest::Url::parse("https://github.com/login/oauth/authorize").expect("a url");
    url.query_pairs_mut().append_pair("client_id", &app.cfg.github_client_id).append_pair("redirect_uri", &back).append_pair("state", &state).append_pair("allow_signup", "false");
    // Lax, not Strict: GitHub's redirect back is a top-level navigation from another site.
    let cookie = format!("{STATE_COOKIE}={state}; Path=/fleet/github; Max-Age=600; HttpOnly; SameSite=Lax{}", secure(&app));
    ([(axum::http::header::SET_COOKIE, cookie)], Redirect::to(url.as_str())).into_response()
}

#[derive(Deserialize)]
struct Back {
    #[serde(default)]
    code: String,
    #[serde(default)]
    state: String,
}

#[derive(Deserialize)]
struct GithubUser {
    id: i64,
    login: String,
}

async fn github_back(State(app): State<Shared>, h: HeaderMap, axum::extract::Query(b): axum::extract::Query<Back>) -> Response {
    let p = page(&app, &h);
    let want = cookie_of(&h, STATE_COOKIE).unwrap_or_default();
    if want.is_empty() || b.state.is_empty() || !crate::codes::same_secret(&want, &b.state) || b.code.is_empty() {
        return error_page(&app, &p, 400, "That sign-in didn't start here, or took too long. Try again.");
    }
    let user = match github_user(&app, &b.code).await {
        Ok(u) => u,
        Err(e) => return error_page(&app, &p, 502, &format!("GitHub didn't say who you are: {e}")),
    };
    let f = match fleet::fleet(&app) {
        Ok(f) => f,
        Err(e) => return oops(&app, &p, e),
    };
    let key = format!("github:{}", user.id);
    match f.role(&key).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            let _ = f.audit(&format!("github @{}", user.login), "refused", "not on the staff").await;
            return error_page(&app, &p, 403, &format!("GitHub says you're @{}, who isn't on the fleet's staff.", user.login));
        }
        Err(e) => return oops(&app, &p, e),
    }
    let token = match f.open_session(&key, &format!("github @{}", user.login)).await {
        Ok(t) => t,
        Err(e) => return oops(&app, &p, e),
    };
    let _ = f.audit(&format!("github @{}", user.login), "signed in", "").await;
    let sec = secure(&app);
    let mut r = Redirect::to("/fleet").into_response();
    let hs = r.headers_mut();
    for c in [
        // Lax, not Strict: this redirect to /fleet continues a navigation that began on github.com, and a Strict cookie is not sent then (the page would bounce back to sign-in). Posts are still checked by `same_site`.
        format!("{FLEET_COOKIE}={token}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{sec}", fleet::SESSION_SECONDS),
        format!("{STATE_COOKIE}=; Path=/fleet/github; Max-Age=0; HttpOnly; SameSite=Lax{sec}"),
    ] {
        if let Ok(v) = axum::http::HeaderValue::from_str(&c) {
            hs.append(axum::http::header::SET_COOKIE, v);
        }
    }
    r
}

/// The code GitHub gave back, swapped for a token, then who it belongs to.
async fn github_user(app: &App, code: &str) -> Result<GithubUser, String> {
    #[derive(Deserialize)]
    struct Token {
        #[serde(default)]
        access_token: String,
        #[serde(default)]
        error_description: String,
    }
    let t: Token = http()
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .json(&serde_json::json!({"client_id": app.cfg.github_client_id, "client_secret": app.cfg.github_client_secret, "code": code}))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if t.access_token.is_empty() {
        return Err(if t.error_description.is_empty() { "no token".into() } else { t.error_description });
    }
    let r = http().get("https://api.github.com/user").bearer_auth(&t.access_token).header("Accept", "application/vnd.github+json").send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("GitHub answered {}", r.status()));
    }
    r.json().await.map_err(|e| e.to_string())
}

/// A client for GitHub, made once.
pub fn http() -> &'static reqwest::Client {
    static HTTP: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    HTTP.get_or_init(|| reqwest::Client::builder().user_agent(concat!("potluck-share/", env!("CARGO_PKG_VERSION"))).timeout(std::time::Duration::from_secs(20)).build().expect("an HTTP client"))
}

/// A GitHub login's numeric id, for putting it on the staff list.
pub async fn github_id(http: &reqwest::Client, login: &str) -> Result<(i64, String), String> {
    let login = login.trim().trim_start_matches('@');
    if login.is_empty() || !login.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("that isn't a GitHub login".into());
    }
    let r = http.get(format!("https://api.github.com/users/{login}")).header("Accept", "application/vnd.github+json").send().await.map_err(|e| e.to_string())?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(format!("GitHub has no @{login}"));
    }
    if !r.status().is_success() {
        return Err(format!("GitHub answered {}", r.status()));
    }
    let u: GithubUser = r.json().await.map_err(|e| e.to_string())?;
    Ok((u.id, u.login))
}

async fn signout(State(app): State<Shared>, h: HeaderMap) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    if let (Some(t), Ok(f)) = (cookie_of(&h, FLEET_COOKIE), fleet::fleet(&app)) {
        let _ = f.close_session(&t).await;
    }
    let cookie = format!("{FLEET_COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{}", secure(&app));
    ([(axum::http::header::SET_COOKIE, cookie)], Redirect::to("/fleet/signin")).into_response()
}

/// A one-time link that signs a maker in on the console's own listener,
/// for ten minutes.
pub fn console_link(app_db: &crate::sql::Connection, cfg: &crate::config::Config, handle: &str) -> Result<String, String> {
    let origin = cfg.console_origin().ok_or("the console has no listener of its own (console_listen)")?;
    let handle = handle.trim().trim_start_matches('@');
    let user: Option<String> = crate::sql::OptionalExtension::optional(app_db.query_row("SELECT user_id FROM accounts WHERE lower(handle) = lower(?1)", [handle], |r| r.get(0)))
        .map_err(|e| e.to_string())?;
    let user = user.ok_or_else(|| format!("there's no maker @{handle}: they appear once they've opened the market from the game"))?;
    let ticket = crate::codes::token();
    app_db
        .execute("INSERT INTO tickets (ticket, user_id, expires, next) VALUES (?1, ?2, ?3, '/fleet')", crate::sql::params![ticket, user, now() + 600])
        .map_err(|e| e.to_string())?;
    Ok(format!("{origin}/fleet/signin/{ticket}"))
}

const STYLE: &str = r#"
.fleet{--ink:#1b1b1f;--muted:#4a4a55;--panel:#ffffffcc;--edge:#00000033;--axis:#55555f;--line:#0b6b45;--cell:#0b6b45;--ok:#16794a;--warn:#8a5200;--bad:#b3261e;--idle:#555;--maint:#5a3fb0}
@media (prefers-color-scheme:dark){.fleet{--ink:#f4f2fb;--muted:#cfcae6;--panel:#241f45;--edge:#6d669c;--axis:#a9a3cc;--line:#5df0a8;--cell:#5df0a8;--ok:#6ee7a6;--warn:#ffc15a;--bad:#ff8a80;--idle:#c4bfdc;--maint:#c3b2ff}}
.fleet h1{margin-bottom:.2em} .fleet h2{margin-top:1.6em}
.fleet .tiles{display:flex;flex-wrap:wrap;gap:12px;margin:12px 0}
.fleet .tile{background:var(--panel);border:1px solid var(--edge);border-radius:10px;padding:10px 14px;min-width:120px}
.fleet .tile b{display:block;font-size:1.6em}
.fleet table{border-collapse:collapse;width:100%;margin:8px 0}
.fleet td,.fleet th{padding:4px 8px;border-bottom:1px solid var(--edge);text-align:left;vertical-align:top}
.fleet .st-open{color:var(--ok)}.fleet .st-full{color:var(--warn)}.fleet .st-down,.fleet .st-mismatch{color:var(--bad)}
.fleet .st-asleep,.fleet .st-unknown{color:var(--idle)}.fleet .st-maintenance,.fleet .st-waking{color:var(--maint)}
.fleet form.act{display:inline-flex;gap:6px;align-items:center;margin:4px 8px 4px 0;flex-wrap:wrap}
.fleet form.act input[type=text]{min-width:16em}
.fleet .plan{border:2px solid #b3261e;border-radius:12px;padding:16px;max-width:42em}
.fleet .chart{max-width:100%;height:auto;background:var(--panel);border:1px solid var(--edge);border-radius:8px}
.fleet .ax{stroke:var(--axis);stroke-width:1.5}.fleet .tx{fill:var(--ink)}.fleet .tm{fill:var(--muted)}.fleet .ln{fill:none;stroke:var(--line);stroke-width:3;stroke-linejoin:round}.fleet .cell{fill:var(--cell)}
.fleet .heat rect{stroke:var(--panel);stroke-width:1}
.fleet .note{color:var(--muted);font-size:.92em}
.fleet .token{font-family:monospace;font-size:1.1em;background:#fff;padding:8px;border-radius:6px;word-break:break-all}
.fleet table{display:block;overflow-x:auto;-webkit-overflow-scrolling:touch}
.fleet svg.chart{display:block;width:100%;max-width:720px}
.fleet button,.fleet select,.fleet input{min-height:36px;font-size:1em}
.fleet form.sheet{max-width:52em}
.fleet .field{display:flex;flex-direction:column;gap:4px;margin:10px 0}
.fleet .field input,.fleet .field select{width:100%;box-sizing:border-box}
.fleet input[type=password]{min-width:min(22em,100%);font:inherit;padding:4px 8px}
.fleet .grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(15em,1fr));gap:0 16px;align-items:end}
@media (max-width:640px){
 .fleet .tile{min-width:0;flex:1 1 40%}
 .fleet form.act{display:flex;width:100%}
 .fleet form.act input[type=text],.fleet form.act input[type=number],.fleet form.act select{min-width:0;flex:1 1 100%}
 .fleet form.act button{flex:1 1 auto;min-height:44px}
 .fleet td,.fleet th{padding:6px;white-space:nowrap}
 .fleet .plan{padding:12px}
}
"#;

/// Someone on the fleet's staff, with what they may do.
struct Staff {
    fleet: Arc<Fleet>,
    page: Page,
    /// The staff list's key: a market handle, or `github:ID`.
    who: String,
    /// How they're shown and written in the audit: `@handle` or `github @login`.
    name: String,
    role: Role,
}

/// Who's signed in to the console: a GitHub session of its own first, then
/// a market session (from a one-time link).
async fn staff(app: &App, h: &HeaderMap, need: Role) -> Result<Staff, Response> {
    let p = page(app, h);
    let f = fleet::fleet(app).map_err(|e| error_page(app, &p, e.status, &e.message))?;
    let mut found = None;
    if let Some(t) = cookie_of(h, FLEET_COOKIE) {
        found = f.session(&t).await.map_err(|e| error_page(app, &p, e.status, &e.message))?;
    }
    if found.is_none() {
        found = p.me.as_ref().map(|me: &Account| (me.handle.clone(), format!("@{}", me.handle)));
    }
    let Some((who, name)) = found else { return Err(Redirect::to("/fleet/signin").into_response()) };
    let role = f.role(&who).await.map_err(|e| error_page(app, &p, e.status, &e.message))?;
    match role {
        Some(r) if r >= need => Ok(Staff { fleet: f, page: p, who, name, role: r }),
        Some(_) => Err(error_page(app, &p, 403, "Your part on the fleet's staff doesn't cover that.")),
        None => Err(error_page(app, &p, 403, "The fleet's console is for its staff.")),
    }
}

fn oops(app: &App, p: &Page, e: Fail) -> Response {
    error_page(app, p, e.status, &e.message)
}

/// A unix time as `2026-12-14 15:30 UTC`.
pub fn utc(t: i64) -> String {
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    // civil from days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", secs / 3600, secs % 3600 / 60)
}

/// A time the browser shows in the viewer's own time zone; the text is UTC
/// for anything that can't run scripts.
pub fn local(t: i64) -> Markup {
    html! { time.lt data-t=(t) { (utc(t)) } }
}

/// Styles and the little script that turns `.lt` times into local time and
/// fills the busy-times heatmap in local days and hours.
pub fn head() -> Markup {
    html! {
        style { (PreEscaped(STYLE)) }
        script { (PreEscaped(LOCAL_JS)) }
    }
}

const LOCAL_JS: &str = r#"
document.addEventListener('DOMContentLoaded',function(){
 var z=Intl.DateTimeFormat().resolvedOptions().timeZone||'local time';
 document.querySelectorAll('.lt').forEach(function(e){
  var d=new Date(+e.dataset.t*1000);
  e.textContent=d.toLocaleString([],{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',hour12:false});
  e.setAttribute('title',z);
 });
 document.querySelectorAll('.tz').forEach(function(e){e.textContent=z});
 document.querySelectorAll('svg.heat[data-points]').forEach(function(svg){
  var pts=JSON.parse(svg.dataset.points),sum={},n={},top=0.1;
  pts.forEach(function(p){var d=new Date(p[0]*1000),k=d.getDay()*24+d.getHours();sum[k]=(sum[k]||0)+p[1];n[k]=(n[k]||0)+1});
  for(var k in sum){sum[k]/=n[k];if(sum[k]>top)top=sum[k]}
  svg.querySelectorAll('rect[data-k]').forEach(function(r){
   var v=sum[r.dataset.k]||0;
   r.setAttribute('fill-opacity',(0.08+0.92*v/top).toFixed(2));
   r.querySelector('title').textContent=r.dataset.l+': '+v.toFixed(1)+' players on average';
  });
 });
});
"#;

fn state_of(state: &str, seen: i64, t: i64) -> String {
    if t - seen > DOWN_AFTER { "down".into() } else { state.to_string() }
}

/// A line of values over time, as an SVG.
fn chart(points: &[(i64, f64)], from: i64, to: i64, title: &str, days: bool) -> Markup {
    let (w, h, pad) = (640.0, 180.0, 36.0);
    let top = points.iter().map(|p| p.1).fold(0.0f64, f64::max).max(1.0) * 1.1;
    let x = |t: i64| pad + (t - from) as f64 / (to - from).max(1) as f64 * (w - pad * 2.0);
    let y = |v: f64| h - pad - v / top * (h - pad * 2.0);
    let line: String = points.iter().map(|(t, v)| format!("{:.1},{:.1}", x(*t), y(*v))).collect::<Vec<_>>().join(" ");
    let peak = points.iter().map(|p| p.1).fold(0.0f64, f64::max);
    html! {
        figure {
            svg.chart viewBox={ "0 0 " (w) " " (h) } width=(w) height=(h) role="img" aria-label=(title) {
                line x1=(pad) y1=(h - pad) x2=(w - pad) y2=(h - pad) class="ax" {}
                line x1=(pad) y1=(pad) x2=(pad) y2=(h - pad) class="ax" {}
                @if points.is_empty() {
                    text x=(w / 2.0) y=(h / 2.0) text-anchor="middle" class="tm" font-size="18" { "Nothing yet" }
                } @else {
                    polyline.ln points=(line) {}
                }
                text x=(pad) y=(pad - 12.0) font-size="18" class="tx" { (title) ", highest " (format!("{peak:.1}")) }
                @if days {
                    text x=(pad) y=(h - 8.0) font-size="16" class="tm" { (utc(from)[..10].to_string()) }
                    text x=(w - pad) y=(h - 8.0) font-size="16" class="tm" text-anchor="end" { (utc(to)[..10].to_string()) " (UTC days)" }
                } @else {
                    text x=(pad) y=(h - 8.0) font-size="16" class="tm lt" data-t=(from) { (utc(from)) }
                    text x=(w - pad) y=(h - 8.0) font-size="16" class="tm lt" data-t=(to) text-anchor="end" { (utc(to)) }
                }
            }
        }
    }
}

/// When players come: average players by day of the week and hour, in the
/// viewer's time zone (the browser buckets the hourly points).
fn heatmap(points: &[(i64, f64)]) -> Markup {
    let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let data = serde_json::to_string(&points.iter().map(|p| [p.0 as f64, p.1]).collect::<Vec<_>>()).unwrap_or_default();
    html! {
        svg.chart.heat viewBox="0 0 640 190" width="640" height="190" role="img" aria-label="Busy times" data-points=(data) {
            @for (d, name) in days.iter().enumerate() {
                text x="4" y=(24 + d * 22 + 15) font-size="14" class="tx" { (name) }
                @for hr in 0..24 {
                    rect x=(40 + hr * 24) y=(24 + d * 22) width="24" height="22" class="cell" fill-opacity="0.08" data-k=(d * 24 + hr) data-l=(format!("{name} {hr:02}:00")) {
                        title { (name) " " (format!("{hr:02}:00")) }
                    }
                }
            }
            @for hr in (0..24).step_by(3) {
                text x=(40 + hr * 24 + 2) y="16" font-size="13" class="tm" { (format!("{hr:02}")) }
            }
        }
    }
}

// ---------- the overview ----------

async fn overview(State(app): State<Shared>, h: HeaderMap) -> Response {
    let s = match staff(&app, &h, Role::Viewer).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match overview_body(&s).await {
        Ok(body) => layout(&app, &s.page, "Fleet", "", body).into_response(),
        Err(e) => oops(&app, &s.page, e),
    }
}

struct NodeRow {
    name: String,
    region: String,
    address: String,
    version: String,
    protocol: i32,
    revision: String,
    seen: i64,
    capacity: Value,
}

struct WorldRow {
    id: String,
    node: String,
    name: String,
    state: String,
    players: i32,
    max: i32,
    status: Value,
}

async fn nodes_and_worlds(f: &Fleet) -> Result<(Vec<NodeRow>, Vec<WorldRow>), Fail> {
    let t = now();
    let c = f.pool.get().await?;
    let nodes = c
        .query("SELECT name, region, address, version, last_seen, capacity, protocol, revision FROM fleet_nodes WHERE NOT retired ORDER BY name", &[])
        .await?
        .iter()
        .map(|r| NodeRow { name: r.get(0), region: r.get(1), address: r.get(2), version: r.get(3), seen: r.get(4), capacity: r.get(5), protocol: r.get(6), revision: r.get(7) })
        .collect();
    let worlds = c
        .query("SELECT id, node, name, state, players, max_players, status, seen FROM fleet_worlds WHERE NOT removed ORDER BY node, id", &[])
        .await?
        .iter()
        .map(|r| {
            let seen: i64 = r.get(7);
            WorldRow { id: r.get(0), node: r.get(1), name: r.get(2), state: state_of(&r.get::<_, String>(3), seen, t), players: r.get(4), max: r.get(5), status: r.get(6) }
        })
        .collect();
    Ok((nodes, worlds))
}

/// The market and its nodes, each with its worlds.
fn diagram(nodes: &[NodeRow], worlds: &[WorldRow], t: i64) -> Markup {
    let n = nodes.len().max(1);
    let col = 200.0;
    let width = (n as f64 * col + 40.0).max(320.0);
    let rows = nodes.iter().map(|nd| worlds.iter().filter(|w| w.node == nd.name).count()).max().unwrap_or(0);
    let height = 150.0 + rows as f64 * 30.0 + 20.0;
    let mx = width / 2.0;
    html! {
        svg.chart viewBox={ "0 0 " (width) " " (height) } width=(width) height=(height) role="img" aria-label="The fleet" {
            rect x=(mx - 90.0) y="10" width="180" height="40" rx="8" fill="#ffd35a" stroke="#0004" {}
            text x=(mx) y="35" text-anchor="middle" font-size="14" { "Market (registry, backups)" }
            @for (i, nd) in nodes.iter().enumerate() {
                @let x = 20.0 + i as f64 * col;
                @let up = t - nd.seen <= DOWN_AFTER;
                @let mine: Vec<&WorldRow> = worlds.iter().filter(|w| w.node == nd.name).collect();
                line x1=(mx) y1="50" x2=(x + 90.0) y2="90" stroke=(if up { "#2a7" } else { "#b3261e" }) stroke-dasharray=(if up { "" } else { "4 4" }) {}
                rect x=(x) y="90" width="180" height=(40.0 + mine.len() as f64 * 30.0) rx="10" fill="#fff8" stroke=(if up { "#2a7" } else { "#b3261e" }) {}
                text x=(x + 10.0) y="110" font-size="13" font-weight="bold" { (nd.name) @if !up { " (down)" } }
                text x=(x + 10.0) y="124" font-size="10" fill="#666" { (format!("load {:.1}, {} MB free", nd.capacity["load"].as_f64().unwrap_or(0.0), nd.capacity["free_mb"].as_u64().unwrap_or(0))) @if !nd.revision.is_empty() { ", rev " (nd.revision) } }
                @for (j, w) in mine.iter().enumerate() {
                    @let y = 134.0 + j as f64 * 30.0;
                    a href={ "/fleet/w/" (w.id) } {
                        rect x=(x + 8.0) y=(y) width="164" height="24" rx="6" fill=(match w.state.as_str() { "open" => "#cfeedd", "full" => "#ffe1b3", "down" | "mismatch" => "#f6c9c5", "maintenance" | "waking" => "#e2dafa", _ => "#e6e6e6" }) {}
                        text x=(x + 14.0) y=(y + 16.0) font-size="12" { (w.name) " · " (w.players) "/" (w.max) }
                    }
                }
            }
        }
    }
}

async fn overview_body(s: &Staff) -> Result<Markup, Fail> {
    let t = now();
    let f = &s.fleet;
    let (nodes, worlds) = nodes_and_worlds(f).await?;
    let c = f.pool.get().await?;
    let online: i64 = worlds.iter().filter(|w| matches!(w.state.as_str(), "open" | "full")).map(|w| w.players as i64).sum();
    let up_worlds = worlds.iter().filter(|w| matches!(w.state.as_str(), "open" | "full")).count();
    let up_nodes = nodes.iter().filter(|n| t - n.seen <= DOWN_AFTER).count();
    let today: i64 = c.query_one("SELECT count(*) FROM players_day WHERE day = $1", &[&(t / 86400 * 86400)]).await?.get(0);
    let all: i64 = c.query_one("SELECT count(*) FROM players_all", &[]).await?.get(0);
    let day_from = t - 86400;
    let line: Vec<(i64, f64)> = c
        .query("SELECT at, sum(players)::FLOAT8 FROM metrics_minute WHERE at >= $1 GROUP BY at ORDER BY at", &[&day_from])
        .await?
        .iter()
        .map(|r| (r.get(0), r.get(1)))
        .collect();
    let month_from = t / 86400 * 86400 - 30 * 86400;
    let uniques: Vec<(i64, f64)> = c
        .query("SELECT day, count(*)::FLOAT8 FROM players_day WHERE day >= $1 GROUP BY day ORDER BY day", &[&month_from])
        .await?
        .iter()
        .map(|r| (r.get(0), r.get(1)))
        .collect();
    let heat: Vec<(i64, f64)> = c
        .query("SELECT at, sum(avg_players)::FLOAT8 FROM metrics_hour WHERE at >= $1 GROUP BY at ORDER BY at", &[&(t - 56 * 86400)])
        .await?
        .iter()
        .map(|r| (r.get(0), r.get(1)))
        .collect();
    let actions = c
        .query("SELECT id, node, kind, world, text, by_staff, created, sent, done, ok, answer FROM fleet_actions ORDER BY id DESC LIMIT 25", &[])
        .await?;
    let calendar = c
        .query("SELECT id, world, starts, ends, note, begun, by_staff FROM fleet_maintenance WHERE NOT cancelled AND ends > $1 ORDER BY starts", &[&t])
        .await?;
    let staff = if s.role == Role::Admin { c.query("SELECT handle, role, label FROM fleet_staff ORDER BY handle", &[]).await? } else { vec![] };
    Ok(html! {
        (head())
        div.fleet {
            h1 { "Fleet" }
            p.note { "Signed in as " (s.name) ", " (s.role.word()) ". " a href="/fleet/audit" { "Who did what" } " " form.act method="post" action="/fleet/signout" { button { "Sign out" } } }
            div.tiles {
                div.tile { b { (online) } "playing now" }
                div.tile { b { (up_worlds) "/" (worlds.len()) } "worlds up" }
                div.tile { b { (up_nodes) "/" (nodes.len()) } "nodes up" }
                div.tile { b { (today) } "players today" }
                div.tile { b { (all) } "players ever" }
            }
            (diagram(&nodes, &worlds, t))
            h2 { "Players" }
            (chart(&line, day_from, t, "Players, last 24 hours", false))
            (chart(&uniques, month_from, t, "Players each day, last 30 days", true))
            h2 { "Busy times" }
            p.note { "Average players by day and hour over the last 8 weeks, in " span.tz { "your time zone" } "." }
            (heatmap(&heat))
            h2 { "Worlds" }
            @if s.role == Role::Admin { p { a.btn href="/fleet/new" { "New world" } " " a href="/fleet/templates" { "Templates" } " " a href="/fleet/games" { "Mini games" } " " a href="/fleet/schedule" { "Schedule" } " " a href="/fleet/arcade" { "Arcade" } } }
            table {
                tr { th { "World" } th { "Node" } th { "State" } th { "Players" } th { "Tick" } th { "Memory" } }
                @for w in &worlds {
                    tr {
                        td { a href={ "/fleet/w/" (w.id) } { (w.name) } " " span.note { (w.id) } }
                        td { (w.node) }
                        td class={ "st-" (w.state) } { (w.state) }
                        td { (w.players) "/" (w.max) }
                        td { (format!("{:.1} ms", w.status["tick_ms"].as_f64().unwrap_or(0.0))) }
                        td { (format!("{:.0} MB", w.status["rss_mb"].as_f64().unwrap_or(0.0))) }
                    }
                }
            }
            h2 { "Nodes" }
            table {
                tr { th { "Node" } th { "Region" } th { "Address" } th { "Version" } th { "Protocol" } th { "Snap revision" } th { "Machine" } th { "Last heard" } }
                @for n in &nodes {
                    tr {
                        td { (n.name) }
                        td { (n.region) }
                        td { (n.address) }
                        td { (or_unknown(&n.version)) }
                        td { @if n.protocol > 0 { (n.protocol) } @else { "unknown" } }
                        td { (or_unknown(&n.revision)) }
                        td { (format!("{} cores, load {:.1}, {} of {} MB free", n.capacity["cpus"].as_u64().unwrap_or(0), n.capacity["load"].as_f64().unwrap_or(0.0), n.capacity["free_mb"].as_u64().unwrap_or(0), n.capacity["memory_mb"].as_u64().unwrap_or(0))) }
                        td { @if n.seen == 0 { "never" } @else { (crate::web::ago(n.seen)) } }
                    }
                }
            }
            @if s.role >= Role::Operator {
                h2 { "Tell everyone" }
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="what" value="broadcast";
                    input type="text" name="text" maxlength="200" placeholder="A message to every world" required;
                    button.btn type="submit" { "Send" }
                }
                h2 { "Maintenance" }
                @if calendar.is_empty() { p.note { "Nothing on the calendar." } }
                table {
                    @for m in &calendar {
                        tr {
                            td { (local(m.get(2))) " to " (local(m.get(3))) }
                            td { @let w: String = m.get(1); @if w.is_empty() { "every world" } @else { (w) } }
                            td { (m.get::<_, String>(4)) }
                            td { @if m.get::<_, bool>(5) { "under way" } @else { "planned" } }
                            td {
                                form.act method="post" action="/fleet/plan" {
                                    input type="hidden" name="what" value="cancel";
                                    input type="hidden" name="id" value=(m.get::<_, i64>(0));
                                    button.btn type="submit" { "Cancel" }
                                }
                            }
                        }
                    }
                }
                (maintenance_form(""))
            }
            h2 { "What the console asked" }
            table {
                tr { th { "#" } th { "Node" } th { "What" } th { "By" } th { "When" } th { "Answer" } }
                @for a in &actions {
                    tr {
                        td { (a.get::<_, i64>(0)) }
                        td { (a.get::<_, String>(1)) }
                        td { (a.get::<_, String>(2)) " " (a.get::<_, String>(3)) " " span.note { (a.get::<_, String>(4)) } }
                        td { (a.get::<_, String>(5)) }
                        td { (crate::web::ago(a.get(6))) }
                        td {
                            @match (a.get::<_, Option<i64>>(7), a.get::<_, Option<i64>>(8)) {
                                (None, _) => span.note { "waiting for the node" },
                                (Some(_), None) => span.note { "sent" },
                                (_, Some(_)) => { @if a.get::<_, Option<bool>>(9) == Some(true) { "done" } @else { "failed" } ": " (a.get::<_, Option<String>>(10).unwrap_or_default()) }
                            }
                        }
                    }
                }
            }
            @if s.role == Role::Admin {
                h2 { "Add a node" }
                p.note { "Gives a token for the node's server.toml ([fleet] token). It's shown once." }
                form.act method="post" action="/fleet/nodes" {
                    input type="text" name="name" placeholder="pot2" pattern="[A-Za-z0-9.-]+" required;
                    button.btn type="submit" { "Add" }
                }
                h2 { "Staff" }
                table {
                    @for st in &staff {
                        tr { td { (staff_name(&st.get::<_, String>(0), &st.get::<_, String>(2))) } td { (st.get::<_, String>(1)) } }
                    }
                }
                form.act method="post" action="/fleet/staff" {
                    input type="text" name="handle" placeholder="github:login or a market handle" required;
                    select name="role" {
                        option value="viewer" { "Viewer" }
                        option value="operator" { "Operator" }
                        option value="admin" { "Admin" }
                        option value="remove" { "Not staff" }
                    }
                    button.btn type="submit" { "Save" }
                }
                h2 { "Retire a node" }
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="what" value="retire";
                    select name="world" { @for n in &nodes { option value=(n.name) { (n.name) } } }
                    button.btn type="submit" { "Retire…" }
                }
            }
        }
    })
}

fn or_unknown(s: &str) -> &str {
    if s.is_empty() { "unknown" } else { s }
}

fn maintenance_form(world: &str) -> Markup {
    html! {
        form.act method="post" action="/fleet/plan" {
            input type="hidden" name="what" value="maintenance";
            input type="hidden" name="world" value=(world);
            label { "Starts in " input type="number" name="starts_in" min="0" max="10080" value="30" style="width:6em"; " minutes, for " }
            input type="number" name="minutes" min="1" max="1440" value="30" style="width:6em";
            " minutes: "
            input type="text" name="text" maxlength="160" placeholder="Why (players see this)";
            button.btn type="submit" { "Plan maintenance…" }
        }
    }
}

// ---------- a world ----------

async fn world_page(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match staff(&app, &h, Role::Viewer).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match world_body(&s, &id).await {
        Ok(Some(body)) => layout(&app, &s.page, &id, "", body).into_response(),
        Ok(None) => error_page(&app, &s.page, 404, "The fleet has no world by that name."),
        Err(e) => oops(&app, &s.page, e),
    }
}

async fn series(f: &Fleet, table: &str, col: &str, world: &str, from: i64) -> Result<Vec<(i64, f64)>, Fail> {
    let c = f.pool.get().await?;
    Ok(c.query(&format!("SELECT at, {col}::FLOAT8 FROM {table} WHERE world = $1 AND at >= $2 ORDER BY at"), &[&world, &from]).await?.iter().map(|r| (r.get(0), r.get(1))).collect())
}

async fn world_body(s: &Staff, id: &str) -> Result<Option<Markup>, Fail> {
    let t = now();
    let f = &s.fleet;
    let c = f.pool.get().await?;
    let Some(r) = c.query_opt("SELECT id, node, name, state, address, players, max_players, status, seen, mode, all_ages FROM fleet_worlds WHERE id = $1", &[&id]).await? else {
        return Ok(None);
    };
    let (node, name, address, status): (String, String, String, Value) = (r.get(1), r.get(2), r.get(4), r.get(7));
    let state = state_of(&r.get::<_, String>(3), r.get(8), t);
    let nodes: Vec<String> = c.query("SELECT name FROM fleet_nodes WHERE NOT retired AND name <> $1 ORDER BY name", &[&node]).await?.iter().map(|r| r.get(0)).collect();
    let backups = c.query("SELECT created, bytes, jsonb_array_length(files) FROM fleet_backups WHERE world = $1 ORDER BY created DESC LIMIT 30", &[&id]).await?;
    let runs = c.query_opt("SELECT version, protocol, revision FROM fleet_nodes WHERE name = $1", &[&node]).await?.map(|r| (r.get::<_, String>(0), r.get::<_, i32>(1), r.get::<_, String>(2)));
    let moving = c.query_opt("SELECT to_node, released, give_id FROM fleet_moves WHERE world = $1 AND give_id IS NULL", &[&id]).await?;
    drop(c);
    let day = t - 86400;
    let players = series(f, "metrics_minute", "players", id, day).await?;
    let ticks = series(f, "metrics_minute", "tick_ms", id, day).await?;
    let month = series(f, "metrics_hour", "players", id, t - 30 * 86400).await?;
    let year = series(f, "metrics_day", "players", id, t - 365 * 86400).await?;
    let names: Vec<&str> = status["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
    let op = s.role >= Role::Operator;
    let admin = s.role == Role::Admin;
    Ok(Some(html! {
        (head())
        div.fleet {
            p { a href="/fleet" { "Fleet" } }
            h1 { (name) }
            p { span class={ "st-" (state) } { (state) } " on " (node) ", " (address) ", " (r.get::<_, String>(9)) @if r.get::<_, bool>(10) { ", all ages" } }
            @if let Some((version, protocol, revision)) = &runs {
                p.note { "potluck-server " (or_unknown(version)) ", protocol " (protocol) @if !revision.is_empty() { ", snap revision " (revision) } }
            }
            @if let Some(m) = &moving {
                p.note { "Moving to " (m.get::<_, String>(0)) ": " @if m.get::<_, Option<i64>>(1).is_some() { "saved and stopped, waiting for its backup" } @else { "waiting for it to save and stop" } }
            }
            div.tiles {
                div.tile { b { (r.get::<_, i32>(5)) "/" (r.get::<_, i32>(6)) } "players" }
                div.tile { b { (status["young"].as_u64().unwrap_or(0)) } "younger players" }
                div.tile { b { (format!("{:.1}", status["tick_ms"].as_f64().unwrap_or(0.0))) } "ms a tick" }
                div.tile { b { (format!("{:.0}", status["rss_mb"].as_f64().unwrap_or(0.0))) } "MB" }
                div.tile { b { (status["creatures"].as_u64().unwrap_or(0)) } "creatures" }
            }
            @if !names.is_empty() { p { "Here: " (names.join(", ")) } }
            (chart(&players, day, t, "Players, last 24 hours", false))
            (chart(&ticks, day, t, "Milliseconds a tick, last 24 hours", false))
            (chart(&month, t - 30 * 86400, t, "Players, last 30 days", false))
            (chart(&year, t - 365 * 86400, t, "Players, last year", true))
            @if op {
                h2 { "Do something" }
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="what" value="broadcast";
                    input type="hidden" name="world" value=(id);
                    input type="text" name="text" maxlength="200" placeholder="A message to this world" required;
                    button.btn type="submit" { "Send" }
                }
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="what" value="command";
                    input type="hidden" name="world" value=(id);
                    input type="text" name="text" maxlength="200" placeholder="/gamemode creative Sam" required;
                    button.btn type="submit" { "Run as the console…" }
                }
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="what" value="kick";
                    input type="hidden" name="world" value=(id);
                    input type="text" name="text" maxlength="40" placeholder="A player's name" required;
                    button.btn type="submit" { "Send away…" }
                }
                (maintenance_form(id))
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="world" value=(id);
                    button.btn type="submit" name="what" value="open" { "Open again…" }
                    button.btn type="submit" name="what" value="restart" { "Restart…" }
                    button.btn type="submit" name="what" value="sleep" { "Put to sleep…" }
                    button.btn type="submit" name="what" value="wake" { "Wake…" }
                }
            }
            @if admin {
                @if id != "lobby" { p { a.btn href={ "/fleet/w/" (id) "/settings" } { "Settings" } } }
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="world" value=(id);
                    button.btn type="submit" name="what" value="stop" { "Stop…" }
                    button.btn type="submit" name="what" value="forget" { "Forget…" }
                }
                @if !nodes.is_empty() {
                    form.act method="post" action="/fleet/plan" {
                        input type="hidden" name="what" value="move";
                        input type="hidden" name="world" value=(id);
                        select name="to" { @for n in &nodes { option value=(n) { (n) } } }
                        button.btn type="submit" { "Move…" }
                    }
                }
            }
            h2 { "Backups" }
            p.note { "Every one from the last day, one an hour for a week, one a day for 30 days." }
            table {
                @for b in &backups {
                    tr { td { (local(b.get(0))) } td { (format!("{:.1} MB", b.get::<_, i64>(1) as f64 / 1048576.0)) } td { (b.get::<_, i32>(2)) " files" } }
                }
            }
        }
    }))
}

// ---------- plans and confirming them ----------

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Plan {
    pub what: String,
    pub world: String,
    pub text: String,
    pub to: String,
    pub id: i64,
    pub starts_in: i64,
    pub minutes: i64,
    /// For a deploy at a time: when, in UTC seconds (0: now).
    pub at: i64,
    /// For a new world or new settings: its `[[world]]` table. Only the
    /// forms in `console/worlds.rs` fill it, after checking it.
    pub settings: String,
}

impl Plan {
    fn needs(&self) -> Role {
        match self.what.as_str() {
            "stop" | "move" | "forget" | "retire" | "create" | "configure" | "schedule-add" | "schedule-cancel" | "game-mode" | "live-cap" | "game-save" | "game-deploy" | "deploy-cancel" => Role::Admin,
            _ => Role::Operator,
        }
    }
    /// Only a message goes straight out; everything else waits for a yes.
    fn interrupts(&self) -> bool {
        self.what != "broadcast"
    }
    /// The name to type to confirm, for what can't be taken back quickly.
    fn typed(&self) -> Option<&str> {
        matches!(self.what.as_str(), "stop" | "move" | "forget" | "retire").then_some(self.world.as_str())
    }
}

impl Plan {
    /// Whether it's about the mini game schedule, whose page it goes back to.
    fn is_schedule(&self) -> bool {
        matches!(self.what.as_str(), "schedule-add" | "schedule-cancel" | "game-mode" | "live-cap" | "deploy-cancel")
    }

    /// Whether it's about the game catalog, whose page it goes back to.
    fn is_game(&self) -> bool {
        matches!(self.what.as_str(), "game-save" | "game-deploy")
    }
}

/// What a plan will do, in words, with how many players it reaches.
async fn describe(f: &Fleet, p: &Plan) -> Result<String, Fail> {
    match p.what.as_str() {
        "schedule-add" | "schedule-cancel" => return crate::schedule::describe(f, &p.what, &p.settings, p.id).await,
        "game-mode" => {
            return Ok(match p.text.as_str() {
                "schedule" => format!("{} follows the schedule from now on: it's open only when an entry opens it, and closed otherwise (rounds under way finish first).", p.world),
                "off" => format!("Closes {} and keeps it closed until someone opens it. Rounds under way finish first.", p.world),
                _ => format!("{} goes back to being always open, whatever the schedule says.", p.world),
            })
        }
        "live-cap" => return Ok(format!("At most {} mini games are open at once.", p.minutes)),
        "game-save" | "game-deploy" | "deploy-cancel" => return crate::games::describe(f, p.what.as_str(), &p.world, &p.to, p.at, &p.settings, p.id).await,
        _ => {}
    }
    let c = f.pool.get().await?;
    let (name, players) = match c.query_opt("SELECT name, players FROM fleet_worlds WHERE id = $1", &[&p.world]).await? {
        Some(r) => (r.get::<_, String>(0), r.get::<_, i32>(1) as i64),
        None if p.world.is_empty() => ("every world".to_string(), c.query_one("SELECT COALESCE(sum(players), 0)::BIGINT FROM fleet_worlds WHERE NOT removed", &[]).await?.get(0)),
        None => (p.world.clone(), 0),
    };
    let who = match players {
        0 => "Nobody is playing there now.".to_string(),
        1 => "1 player is there now.".to_string(),
        n => format!("{n} players are there now."),
    };
    Ok(match p.what.as_str() {
        "broadcast" => format!("Shows \"{}\" in {name}.", p.text),
        "command" => format!("Runs \"{}\" in {name} as the console, which counts as an op. {who}", p.text),
        "kick" => format!("Sends {} away from {name}.", p.text),
        "maintenance" if p.starts_in > 0 => format!(
            "Puts maintenance on the calendar for {name}: players are told 10 minutes before, then it closes at {} for {} minutes and everyone there is sent away. {who}",
            utc(now() + p.starts_in * 60),
            p.minutes
        ),
        "maintenance" => format!("Closes {name} now for {} minutes. Everyone there is sent away and nobody can join until then. {who}", p.minutes),
        "open" => format!("Ends maintenance in {name} now, so players can join again."),
        "cancel" => "Takes that maintenance off the calendar. If it's under way, the worlds open again.".to_string(),
        "restart" => format!("Saves and restarts {name}. Everyone there drops out for a moment and comes back to the title. {who}"),
        "sleep" => format!("Saves {name} and puts it to sleep; the next player to go there wakes it. {who}"),
        "wake" => format!("Starts {name}."),
        "stop" => format!("Saves and stops {name}, and keeps it stopped until someone starts it. {who}"),
        "move" => format!("Saves and stops {name} on its node, backs it up, then starts it on {}. Players there are sent away and it's closed for a few minutes. {who}", p.to),
        "create" => format!("Makes the world {} on node {} and starts it.", p.world, p.to),
        "configure" if p.text.is_empty() => format!("Saves {name}'s settings. Nothing changes, but it restarts if it's running. {who}"),
        "configure" => format!("Changes {name}: {}. If it's running it restarts, and everyone there drops out for a moment. {who}", p.text),
        "forget" => format!("Takes {name} off the fleet's list; its backups stay for 30 days. A node that still runs it registers it again."),
        "retire" => format!("Retires node {}: its token stops working and its worlds go off the list.", p.world),
        _ => "Does nothing.".to_string(),
    })
}

async fn plan(State(app): State<Shared>, h: HeaderMap, Form(p): Form<Plan>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Operator).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if s.role < p.needs() {
        return error_page(&app, &s.page, 403, "That needs an admin of the fleet.");
    }
    if matches!(p.what.as_str(), "broadcast" | "command" | "kick") && p.text.trim().is_empty() {
        return error_page(&app, &s.page, 400, "Say what first.");
    }
    // these two come from their own forms, which check them
    if matches!(p.what.as_str(), "create" | "configure" | "game-save") {
        return error_page(&app, &s.page, 400, "Use the world's own form for that.");
    }
    if !p.interrupts() {
        return match execute(&s.fleet, &p, &s.name).await {
            Ok(_) => Redirect::to(if p.world.is_empty() { "/fleet".to_string() } else { format!("/fleet/w/{}", p.world) }.as_str()).into_response(),
            Err(e) => oops(&app, &s.page, e),
        };
    }
    ask(&app, &s, p).await
}

/// Keeps a plan and shows what it will do, for a yes.
async fn ask(app: &App, s: &Staff, p: Plan) -> Response {
    let words = match describe(&s.fleet, &p).await {
        Ok(w) => w,
        Err(e) => return oops(app, &s.page, e),
    };
    let token = fleet::new_token(16);
    let saved = async {
        let c = s.fleet.pool.get().await?;
        c.execute("INSERT INTO fleet_confirms (token, staff, plan, created) VALUES ($1,$2,$3,$4)", &[&token, &s.who, &serde_json::to_value(&p).unwrap_or(Value::Null), &now()]).await?;
        Ok::<_, Fail>(())
    }
    .await;
    if let Err(e) = saved {
        return oops(app, &s.page, e);
    }
    let back = if p.is_game() {
        "/fleet/games".to_string()
    } else if p.is_schedule() {
        "/fleet/schedule".to_string()
    } else if p.what == "retire" || p.world.is_empty() { "/fleet".to_string() } else { format!("/fleet/w/{}", p.world) };
    layout(
        app,
        &s.page,
        "Are you sure?",
        "",
        html! {
            (head())
            div.fleet {
                div.plan {
                    h1 { "Are you sure?" }
                    p { (words) }
                    form method="post" action="/fleet/confirm" {
                        input type="hidden" name="token" value=(token);
                        @if let Some(name) = p.typed() {
                            p { label { "Type " b { (name) } " to confirm: " input type="text" name="typed" autocomplete="off" required; } }
                        }
                        button.btn type="submit" { "Yes, do it" }
                        " "
                        a.btn href=(back) { "No" }
                    }
                    p.note { "This plan lasts 10 minutes." }
                }
            }
        },
    )
    .into_response()
}

#[derive(Deserialize)]
struct Confirm {
    token: String,
    #[serde(default)]
    typed: String,
}

async fn confirm(State(app): State<Shared>, h: HeaderMap, Form(cf): Form<Confirm>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Operator).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let taken = async {
        let c = s.fleet.pool.get().await?;
        let r = c.query_opt("DELETE FROM fleet_confirms WHERE token = $1 AND staff = $2 AND created > $3 RETURNING plan", &[&cf.token, &s.who, &(now() - 600)]).await?;
        Ok::<_, Fail>(r.map(|r| r.get::<_, Value>(0)))
    }
    .await;
    let p: Plan = match taken {
        Ok(Some(v)) => serde_json::from_value(v).unwrap_or_default(),
        Ok(None) => return error_page(&app, &s.page, 410, "That plan ran out or was used already. Start again."),
        Err(e) => return oops(&app, &s.page, e),
    };
    if s.role < p.needs() {
        return error_page(&app, &s.page, 403, "That needs an admin of the fleet.");
    }
    if let Some(name) = p.typed() {
        if cf.typed.trim() != name {
            return error_page(&app, &s.page, 400, "The name didn't match, so nothing happened.");
        }
    }
    match execute(&s.fleet, &p, &s.name).await {
        Ok(_) => Redirect::to(if p.is_game() {
            "/fleet/games".to_string()
        } else if p.is_schedule() {
            "/fleet/schedule".to_string()
        } else if p.world.is_empty() || p.what == "retire" || p.what == "forget" { "/fleet".to_string() } else { format!("/fleet/w/{}", p.world) }.as_str()).into_response(),
        Err(e) => oops(&app, &s.page, e),
    }
}

/// Does a plan, and writes down who did it.
pub async fn execute(f: &Fleet, p: &Plan, by: &str) -> Result<(), Fail> {
    let t = now();
    let w = p.world.as_str();
    match p.what.as_str() {
        "broadcast" => drop(f.queue("broadcast", w, p.text.trim(), 0, "", by).await?),
        "command" => {
            let line = p.text.trim();
            let line = if line.starts_with('/') { line.to_string() } else { format!("/{line}") };
            f.queue("command", w, &line, 0, "", by).await?;
        }
        "kick" => drop(f.queue("kick", w, p.text.trim(), 0, "", by).await?),
        "maintenance" => {
            let minutes = p.minutes.clamp(1, 1440);
            if p.starts_in > 0 {
                let starts = t + p.starts_in.min(10080) * 60;
                let c = f.pool.get().await?;
                c.execute(
                    "INSERT INTO fleet_maintenance (world, starts, ends, note, by_staff, created) VALUES ($1,$2,$3,$4,$5,$6)",
                    &[&w, &starts, &(starts + minutes * 60), &p.text.trim(), &by, &t],
                )
                .await?;
            } else {
                f.queue("maintenance", w, p.text.trim(), t + minutes * 60, "", by).await?;
            }
        }
        "open" => drop(f.queue("maintenance", w, "", 0, "", by).await?),
        "cancel" => {
            let c = f.pool.get().await?;
            let r = c.query_opt("UPDATE fleet_maintenance SET cancelled = true WHERE id = $1 RETURNING world, begun", &[&p.id]).await?;
            if let Some(r) = r {
                if r.get::<_, bool>(1) {
                    let world: String = r.get(0);
                    drop(c);
                    f.queue("maintenance", &world, "", 0, "", by).await?;
                }
            }
        }
        "restart" | "sleep" | "wake" | "stop" => {
            let kind = if p.what == "wake" { "start" } else { p.what.as_str() };
            f.queue(kind, w, "", 0, "", by).await?;
        }
        "move" => f.start_move(w, &p.to, by).await?,
        "create" => f.create_world(&p.to, w, &p.settings, by).await?,
        "configure" => drop(f.queue("configure", w, "", 0, &p.settings, by).await?),
        "schedule-add" => {
            let e: crate::schedule::Entry = serde_json::from_str(&p.settings).map_err(|e| Fail { status: 400, message: format!("that entry doesn't read: {e}") })?;
            f.add_entry(&e, by).await?;
        }
        "schedule-cancel" => f.cancel_entry(p.id).await?,
        "game-save" => {
            let t: toml::Table = toml::from_str(&p.settings).map_err(|e| Fail { status: 400, message: format!("that game doesn't read: {e}") })?;
            f.save_def(&t, by).await?;
        }
        "game-deploy" if p.at > t => drop(f.plan_deploy(w, &p.to, p.at, by).await?),
        "game-deploy" => drop(f.deploy(w, &p.to, by).await?),
        "deploy-cancel" => f.cancel_deploy(p.id).await?,
        "game-mode" => f.set_game_mode(w, p.text.trim()).await?,
        "live-cap" => {
            f.set_max_live(p.minutes.max(0) as usize).await?;
            f.run_schedule().await?;
        }
        "forget" => {
            let c = f.pool.get().await?;
            c.execute("UPDATE fleet_worlds SET removed = true WHERE id = $1", &[&w]).await?;
        }
        "retire" => {
            let c = f.pool.get().await?;
            c.execute("UPDATE fleet_nodes SET retired = true WHERE name = $1", &[&w]).await?;
            c.execute("UPDATE fleet_worlds SET removed = true WHERE node = $1", &[&w]).await?;
        }
        other => return Err(Fail { status: 400, message: format!("there's no {other:?} to do") }),
    }
    let detail = [w, p.text.trim(), p.to.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
    f.audit(by, &p.what, &detail).await
}

#[derive(Deserialize)]
struct NodeForm {
    name: String,
}

async fn add_node(State(app): State<Shared>, h: HeaderMap, Form(n): Form<NodeForm>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let token = match s.fleet.add_node(&n.name).await {
        Ok(t) => t,
        Err(e) => return oops(&app, &s.page, e),
    };
    let _ = s.fleet.audit(&s.name, "add node", n.name.trim()).await;
    layout(
        &app,
        &s.page,
        "A node's token",
        "",
        html! {
            (head())
            div.fleet {
                h1 { "Node " (n.name.trim()) }
                p { "Put this in the node's server.toml. It's shown once; adding the node again gives a new one." }
                pre.token { "[fleet]\nmarket = \"" (app.cfg.public_url) "\"\nnode = \"" (n.name.trim()) "\"\ntoken = \"" (token) "\"" }
                p { a.btn href="/fleet" { "Back to the fleet" } }
            }
        },
    )
    .into_response()
}

#[derive(Deserialize)]
struct StaffForm {
    handle: String,
    role: String,
}

async fn set_staff(State(app): State<Shared>, h: HeaderMap, Form(sf): Form<StaffForm>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let role = Role::read(&sf.role);
    if role.is_none() && sf.role != "remove" {
        return error_page(&app, &s.page, 400, "That isn't a part on the staff.");
    }
    let changed = if let Some(login) = sf.handle.trim().strip_prefix("github:") {
        let (id, login) = match github_id(http(), login).await {
            Ok(x) => x,
            Err(e) => return error_page(&app, &s.page, 400, &e),
        };
        let key = format!("github:{id}");
        if key == s.who && role != Some(Role::Admin) {
            return error_page(&app, &s.page, 400, "Ask another admin to change your own part.");
        }
        s.fleet.set_github(id, &login, role).await
    } else {
        if sf.handle.trim().trim_start_matches('@').eq_ignore_ascii_case(&s.who) && role != Some(Role::Admin) {
            return error_page(&app, &s.page, 400, "Ask another admin to change your own part.");
        }
        s.fleet.set_staff(&sf.handle, role).await
    };
    if let Err(e) = changed {
        return oops(&app, &s.page, e);
    }
    let _ = s.fleet.audit(&s.name, "staff", &format!("{} {}", sf.handle.trim(), sf.role)).await;
    Redirect::to("/fleet").into_response()
}

/// How a staff key reads: `github @login` or `@handle`.
fn staff_name(key: &str, label: &str) -> String {
    if key.starts_with("github:") {
        if label.is_empty() { key.to_string() } else { format!("github @{label}") }
    } else {
        format!("@{key}")
    }
}

async fn audit_page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let s = match staff(&app, &h, Role::Viewer).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let rows = async {
        let c = s.fleet.pool.get().await?;
        Ok::<_, Fail>(c.query("SELECT at, staff, what, detail FROM fleet_audit ORDER BY id DESC LIMIT 200", &[]).await?)
    }
    .await;
    let rows = match rows {
        Ok(r) => r,
        Err(e) => return oops(&app, &s.page, e),
    };
    layout(
        &app,
        &s.page,
        "Who did what",
        "",
        html! {
            (head())
            div.fleet {
                p { a href="/fleet" { "Fleet" } }
                h1 { "Who did what" }
                table {
                    @for r in &rows {
                        tr { td { (local(r.get(0))) } td { "@" (r.get::<_, String>(1)) } td { (r.get::<_, String>(2)) } td { (r.get::<_, String>(3)) } }
                    }
                }
            }
        },
    )
    .into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_read_in_utc() {
        assert_eq!(super::utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(super::utc(1_797_261_158), "2026-12-14 15:12 UTC");
    }
}
