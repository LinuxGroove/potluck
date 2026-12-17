//! The console's Testing page, for admins: how play testing is going, who's
//! sending what, the testers' links and the GitHub token testing runs on.

use std::collections::BTreeMap;

use axum::extract::{Form, Query, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Redirect, Response};
use maud::{html, Markup, PreEscaped};
use serde::Deserialize;

use super::{oops, staff, utc, Staff};
use crate::api::Shared;
use crate::db::now;
use crate::fleet::Role;
use crate::market::{App, Fail};
use crate::playtest::{self, Health, Report, Status, Tester};
use crate::playtest_web::{issue_url, status_tag};
use crate::web::{ago, copy_btn, error_page, layout, same_site};

const MORE: &str = r#"
.fleet .bars{display:grid;grid-template-columns:minmax(6em,max-content) 1fr 2.5em;gap:4px 10px;align-items:center;max-width:720px}
.fleet .bar{height:14px;border-radius:4px;background:var(--line);min-width:2px}
.fleet .cols{display:grid;grid-template-columns:repeat(auto-fit,minmax(18em,1fr));gap:0 24px}
.fleet .swatch{display:inline-block;width:.8em;height:.8em;border-radius:2px;margin-right:4px}
.fleet .ok-fill{fill:var(--ok)}.fleet .new-fill{fill:var(--maint)}
@media(max-width:640px){.fleet table.feedback{overflow-x:visible;white-space:normal}.fleet table.feedback tbody,.fleet table.feedback tr{display:flex;flex-wrap:wrap}.fleet table.feedback tbody{display:block}.fleet table.feedback td{border:0;padding:4px 8px 4px 0}.fleet table.feedback td:nth-child(2){flex:1 1 70%}.fleet table.feedback tr{border-bottom:1px solid var(--line)}}
"#;

#[derive(Deserialize, Default)]
pub(super) struct View {
    /// 7, 30 or 0 for all time.
    days: Option<i64>,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    tester: String,
    #[serde(default)]
    status: String,
}

fn no_store(mut r: Response) -> Response {
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

pub(super) async fn testing_page(State(app): State<Shared>, h: HeaderMap, Query(v): Query<View>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(6), playtest::sync(&app, false)).await;
    show(&app, &s, &v, None)
}

/// A link just made, shown this once.
struct Made {
    who: String,
    url: String,
}

fn show(app: &App, s: &Staff, v: &View, made: Option<Made>) -> Response {
    let health = playtest::health(app);
    let (testers, reports) = {
        let db = app.db();
        match (playtest::testers(&db), playtest::reports(&db)) {
            (Ok(t), Ok(r)) => (t, r),
            (Err(e), _) | (_, Err(e)) => return oops(app, &s.page, e),
        }
    };
    let accounts: BTreeMap<String, String> = {
        let db = app.db();
        testers.iter().filter(|t| !t.account.is_empty()).filter_map(|t| crate::db::account(&db, &t.account).ok().flatten().map(|a| (t.account.clone(), a.handle))).collect()
    };
    let days = v.days.unwrap_or(30);
    let since = if days > 0 { now() - days * 86400 } else { 0 };
    let ranged: Vec<&Report> = reports.iter().filter(|r| r.created >= since).collect();
    let body = html! {
        (super::head()) style { (PreEscaped(MORE)) }
        div.fleet {
            h1 { "Play testing" }
            @if let Some(m) = &made {
                div.plan {
                    h2 { "A link for " (m.who) }
                    p { "Send it to them yourself. It's shown only this once." }
                    p.token { (m.url) } (copy_btn(&m.url, "link"))
                }
            }
            (controls(app, &health))
            (dashboard(app, days, &testers, &reports, &ranged))
            (tester_table(v, days, &testers, &ranged, &accounts))
            (report_list(app, v, days, &testers, &ranged))
        }
    };
    no_store(layout(app, &s.page, "Play testing", "", body).into_response())
}

fn controls(app: &App, h: &Health) -> Markup {
    html! {
        div.tiles {
            div.tile { "Testing" b class=(if h.open { "st-open" } else { "st-down" }) { @if h.open { "Open" } @else { "Closed" } } }
            div.tile { "Token " @if h.set_up { "…" (h.token_end) } b { @if !h.set_up { "none" } @else if h.rejected { "rejected" } @else if h.expires == 0 { "no end date" } @else if now() >= h.expires { "expired" } @else { (((h.expires - now()) / 86400)) " days left" } } @if h.expires > 0 { span.note { "until " (super::local(h.expires)) } } }
            div.tile { "Waiting to be filed" b { (h.waiting) } }
        }
        @if !h.error.is_empty() { p.note.st-down { "Last GitHub problem: " (h.error) } }
        p.note { "Statuses " @if h.synced > 0 { "checked " (ago(h.synced)) } @else { "not checked yet" } ". Issues go to " (app.cfg.playtest_repo) "." }
        form.act method="post" action="/fleet/testing/sync" { button.btn type="submit" { "Check now" } }
        h2 { @if h.open { "Replace the token" } @else { "Open testing" } }
        p.note { "A fine-grained GitHub token with Issues read and write on " (app.cfg.playtest_repo) " only. Testing closes when it expires, and the same tester links work again with a new one. It's kept in a private file on this server and never shown again." }
        form.act method="post" action="/fleet/testing/token" {
            input type="password" name="token" required autocomplete="off" placeholder="github_pat_…" aria-label="GitHub token";
            button.btn type="submit" { "Save and open" }
        }
    }
}

/// Bars of new and fixed reports: by day up to a month, else by week.
fn timeline(days: i64, reports: &[Report]) -> Markup {
    let (step, n) = if days > 0 && days <= 30 { (86400, days) } else { (7 * 86400, 12) };
    let end = now();
    let slot = |t: i64| (t > end - n * step).then(|| (n - 1 - (end - t) / step).clamp(0, n - 1) as usize);
    let (mut new, mut fixed) = (vec![0i64; n as usize], vec![0i64; n as usize]);
    for r in reports {
        if let Some(i) = slot(r.created) {
            new[i] += 1;
        }
        if r.status() == Status::Fixed && r.closed > 0 {
            if let Some(i) = slot(r.closed) {
                fixed[i] += 1;
            }
        }
    }
    let top = new.iter().chain(&fixed).copied().max().unwrap_or(0).max(1);
    let (w, h) = (640.0, 160.0);
    let each = w / n as f64;
    let bar = |i: usize, value: i64, off: f64, class: &str, what: &str| {
        let height = value as f64 / top as f64 * (h - 20.0);
        html! {
            rect class=(class) x=(format!("{:.1}", i as f64 * each + off * each)) y=(format!("{:.1}", h - height)) width=(format!("{:.1}", each * 0.38)) height=(format!("{:.1}", height)) {
                title { (value) " " (what) ", " ({ let s = utc(end - (n - 1 - i as i64) * step); s[..10].to_string() }) }
            }
        }
    };
    html! {
        h2 { "New and fixed, " @if step == 86400 { "each day" } @else { "each week" } }
        p.note { span.swatch style="background:var(--maint)" {} "new " span.swatch style="background:var(--ok)" {} "fixed, tallest bar " (top) }
        svg.chart viewBox={ "0 0 " (w) " " (h) } role="img" aria-label="New and fixed reports over time" {
            line.ax x1="0" y1=(h) x2=(w) y2=(h) {}
            @for i in 0..n as usize {
                (bar(i, new[i], 0.1, "new-fill", "new"))
                (bar(i, fixed[i], 0.52, "ok-fill", "fixed"))
            }
        }
    }
}

fn bars(rows: &[(String, i64)]) -> Markup {
    let top = rows.iter().map(|r| r.1).max().unwrap_or(0).max(1);
    html! {
        @if rows.is_empty() { p.note { "Nothing yet." } }
        div.bars {
            @for (label, n) in rows {
                span { (label) }
                div { div.bar style={ "width:" (n * 100 / top) "%" } {} }
                span { (n) }
            }
        }
    }
}

fn long(secs: i64) -> String {
    match secs {
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 2 * 86400 => format!("{} h", s / 3600),
        s => format!("{} days", s / 86400),
    }
}

fn who_is<'a>(testers: &'a [Tester], id: i64) -> &'a str {
    testers.iter().find(|t| t.id == id).map_or("?", |t| t.nickname.as_str())
}

fn dashboard(app: &App, days: i64, testers: &[Tester], all: &[Report], ranged: &[&Report]) -> Markup {
    let count = |s: Status| ranged.iter().filter(|r| r.status() == s).count() as i64;
    let active: std::collections::BTreeSet<i64> = ranged.iter().map(|r| r.tester).collect();
    let linked = testers.iter().filter(|t| !t.revoked && !t.account.is_empty()).count();
    let mut top: Vec<(String, i64)> = active.iter().map(|id| (who_is(testers, *id).to_string(), ranged.iter().filter(|r| r.tester == *id).count() as i64)).collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top.truncate(8);
    let mut to_fix: Vec<i64> = ranged.iter().filter(|r| r.status() == Status::Fixed && r.closed > 0).map(|r| (r.closed - r.created).max(0)).collect();
    to_fix.sort();
    let median = to_fix.get(to_fix.len() / 2).map(|s| long(*s)).unwrap_or_else(|| "–".into());
    let mut unassigned: Vec<&Report> = all.iter().filter(|r| r.status() == Status::Open && r.assignees.is_empty()).collect();
    unassigned.sort_by_key(|r| r.created);
    unassigned.truncate(5);
    let mut assigned: BTreeMap<&str, i64> = BTreeMap::new();
    for r in all.iter().filter(|r| r.status() == Status::Open) {
        for a in &r.assignees {
            *assigned.entry(a).or_default() += 1;
        }
    }
    let assigned: Vec<(String, i64)> = assigned.into_iter().map(|(a, n)| (a.to_string(), n)).collect();
    let mut places: BTreeMap<&str, i64> = BTreeMap::new();
    for r in ranged.iter().filter(|r| !r.place.is_empty()) {
        *places.entry(&r.place).or_default() += 1;
    }
    let mut places: Vec<(String, i64)> = places.into_iter().map(|(p, n)| (p.to_string(), n)).collect();
    places.sort_by(|a, b| b.1.cmp(&a.1));
    let split: Vec<(String, i64)> = Status::ALL.iter().map(|s| (s.label().to_string(), count(*s))).filter(|x| x.1 > 0).collect();
    html! {
        h2 { "Dashboard" }
        p {
            @for (d, label) in [(7, "7 days"), (30, "30 days"), (0, "All time")] {
                a.chip.on[days == d] href={ "/fleet/testing?days=" (d) } { (label) } " "
            }
        }
        div.tiles {
            div.tile { "Reports" b { (ranged.len()) } }
            div.tile { "Open" b { (count(Status::Open) + count(Status::Sending)) } }
            div.tile { "Fixed" b { (count(Status::Fixed)) } }
            div.tile { "Won't fix" b { (count(Status::WontFix)) } }
            div.tile { "Duplicate" b { (count(Status::Duplicate)) } }
            div.tile { "Active testers" b { (active.len()) } }
            div.tile { "Linked testers" b { (linked) } }
            div.tile { "Typical time to fix" b { (median) } }
        }
        (timeline(days, all))
        div.cols {
            div { h2 { "By status" } (bars(&split)) }
            div { h2 { "Most feedback" } (bars(&top)) }
            div { h2 { "Where they were" } (bars(&places)) }
            div {
                h2 { "Waiting longest with nobody assigned" }
                @if unassigned.is_empty() { p.note { "Nothing is waiting." } }
                ul {
                    @for r in &unassigned {
                        li { a href=(issue_url(app, r.issue)) rel="noreferrer" { (r.shown_title()) } " " span.note { (who_is(testers, r.tester)) ", " (ago(r.created)) } }
                    }
                }
            }
            div { h2 { "Open by assignee" } (bars(&assigned)) }
        }
    }
}

struct Line<'a> {
    t: &'a Tester,
    reports: i64,
    fixed: i64,
    open: i64,
    wontfix: i64,
    duplicate: i64,
    last: i64,
}

fn tester_table(v: &View, days: i64, testers: &[Tester], ranged: &[&Report], accounts: &BTreeMap<String, String>) -> Markup {
    let mut lines: Vec<Line> = testers
        .iter()
        .map(|t| {
            let mine: Vec<&&Report> = ranged.iter().filter(|r| r.tester == t.id).collect();
            let n = |s: Status| mine.iter().filter(|r| r.status() == s).count() as i64;
            Line { t, reports: mine.len() as i64, fixed: n(Status::Fixed), open: n(Status::Open) + n(Status::Sending), wontfix: n(Status::WontFix), duplicate: n(Status::Duplicate), last: mine.iter().map(|r| r.created).max().unwrap_or(0) }
        })
        .collect();
    match v.sort.as_str() {
        "nickname" => lines.sort_by_key(|l| l.t.nickname.to_lowercase()),
        "name" => lines.sort_by_key(|l| l.t.name.to_lowercase()),
        "fixed" => lines.sort_by_key(|l| -l.fixed),
        "open" => lines.sort_by_key(|l| -l.open),
        "wontfix" => lines.sort_by_key(|l| -l.wontfix),
        "duplicate" => lines.sort_by_key(|l| -l.duplicate),
        "last" => lines.sort_by_key(|l| -l.last),
        _ => lines.sort_by_key(|l| -l.reports),
    }
    let head = |key: &str, label: &str| html! { th { a href={ "/fleet/testing?days=" (days) "&sort=" (key) "#testers" } { (label) } } };
    html! {
        h2 id="testers" { "Testers" }
        form.act method="post" action="/fleet/testing/add" {
            input type="text" name="nickname" maxlength="40" required placeholder="A nickname only admins see" aria-label="Nickname";
            button.btn type="submit" { "Make a link" }
        }
        p.note { "Invite grown-ups only." }
        table {
            tr {
                (head("nickname", "Nickname")) (head("name", "Player name")) th { "Account" }
                (head("reports", "Reports")) (head("fixed", "Fixed")) (head("open", "Open")) (head("wontfix", "Won't fix")) (head("duplicate", "Duplicate")) (head("last", "Last"))
                th { "Change" }
            }
            @for l in &lines {
                tr {
                    td { a href={ "/fleet/testing?days=" (days) "&tester=" (l.t.id) "#reports" } { (l.t.nickname) } " " span.note { (l.t.tag) " · added " (ago(l.t.created)) } @if l.t.revoked { " " span.tag.bad { "revoked" } } }
                    td { @if l.t.name.is_empty() { span.note { "not chosen" } } @else { (l.t.name) } @if !l.t.on_board { " " span.note { "(off the board)" } } }
                    td { @match accounts.get(&l.t.account) { Some(h) => a href={ "/@" (h) } { "@" (h) }, None => span.note { "not linked" } } }
                    td { (l.reports) } td { (l.fixed) } td { (l.open) } td { (l.wontfix) } td { (l.duplicate) }
                    td { @if l.last > 0 { (ago(l.last)) } @else { "–" } }
                    td {
                        details {
                            summary { "Change" }
                            (change(l.t.id, "rotate", "New link", None))
                            @if !l.t.revoked { (change(l.t.id, "revoke", "Revoke link", None)) }
                            @if !l.t.account.is_empty() { (change(l.t.id, "unlink", "Unlink account", None)) }
                            (change(l.t.id, "nickname", "Rename nickname", Some(&l.t.nickname)))
                            (change(l.t.id, "name", "Rename player", Some(&l.t.name)))
                        }
                    }
                }
            }
        }
        @if testers.is_empty() { p.note { "No testers yet." } }
    }
}

fn change(id: i64, what: &str, label: &str, value: Option<&str>) -> Markup {
    html! {
        form.act method="post" action="/fleet/testing/tester" {
            input type="hidden" name="id" value=(id);
            input type="hidden" name="what" value=(what);
            @if let Some(v) = value { input type="text" name="value" value=(v) maxlength="40" required aria-label=(label); }
            button.btn type="submit" { (label) }
        }
    }
}

fn report_list(app: &App, v: &View, days: i64, testers: &[Tester], ranged: &[&Report]) -> Markup {
    let tester: i64 = v.tester.parse().unwrap_or(0);
    let shown: Vec<&&Report> = ranged.iter().filter(|r| (tester == 0 || r.tester == tester) && (v.status.is_empty() || r.status().key() == v.status)).collect();
    html! {
        h2 id="reports" { "All feedback" }
        form.act method="get" action="/fleet/testing#reports" {
            input type="hidden" name="days" value=(days);
            select name="tester" aria-label="Tester" {
                option value="" { "Every tester" }
                @for t in testers { option value=(t.id) selected[t.id == tester] { (t.nickname) } }
            }
            select name="status" aria-label="Status" {
                option value="" { "Any status" }
                @for s in Status::ALL { option value=(s.key()) selected[s.key() == v.status] { (s.label()) } }
            }
            button.btn type="submit" { "Show" }
        }
        @if shown.is_empty() { p.note { "Nothing here." } }
        table.feedback {
            @for r in shown.iter().take(200) {
                tr {
                    td { (status_tag(r.status())) }
                    td {
                        @if r.issue > 0 { a href=(issue_url(app, r.issue)) rel="noreferrer" { "#" (r.issue) " " (r.shown_title()) } } @else { b { (r.shown_title()) } }
                        details { summary { "What they wrote" } p style="white-space:pre-wrap" { (r.body) } @if !r.place.is_empty() { p.note { "Where: " (r.place) } } @if !r.device.is_empty() { p.note { "Device: " (r.device) } } }
                    }
                    td { (who_is(testers, r.tester)) }
                    td { @if r.assignees.is_empty() { span.note { "nobody" } } @else { (r.assignees.join(", ")) } }
                    td { (ago(r.created)) }
                    td {
                        @if !r.shot.is_empty() {
                            a href={ (app.cfg.public_url) "/playtest-shots/" (r.shot) } { "Screenshot" }
                            form.act method="post" action="/fleet/testing/shot" {
                                input type="hidden" name="report" value=(r.id);
                                button.btn type="submit" { "Remove" }
                            }
                        }
                    }
                }
            }
        }
        @if shown.len() > 200 { p.note { "The newest 200 of " (shown.len()) ". Pick a tester or status to see others." } }
    }
}

/// Checks a form came from the console and from an admin.
async fn admin(app: &App, h: &HeaderMap) -> Result<Staff, Response> {
    same_site(app, h)?;
    staff(app, h, Role::Admin).await
}

fn back() -> Response {
    Redirect::to("/fleet/testing").into_response()
}

fn failed(app: &App, s: &Staff, e: Fail) -> Response {
    error_page(app, &s.page, e.status, &e.message)
}

#[derive(Deserialize)]
pub(super) struct Add {
    nickname: String,
}

pub(super) async fn add(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Add>) -> Response {
    let s = match admin(&app, &h).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let made = {
        let db = app.db();
        playtest::add_tester(&db, &f.nickname)
    };
    match made {
        Ok((id, secret)) => {
            let _ = s.fleet.audit(&s.name, "added a play tester", &format!("{id}: {}", f.nickname)).await;
            let link = Made { who: f.nickname.trim().to_string(), url: format!("{}/playtest/{secret}", app.cfg.public_url) };
            show(&app, &s, &View::default(), Some(link))
        }
        Err(e) => failed(&app, &s, e),
    }
}

#[derive(Deserialize)]
pub(super) struct Change {
    id: i64,
    what: String,
    #[serde(default)]
    value: String,
}

pub(super) async fn change_tester(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Change>) -> Response {
    let s = match admin(&app, &h).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(t) = playtest::tester(&app.db(), f.id) else { return error_page(&app, &s.page, 404, "There's no such tester.") };
    let mut link = None;
    let done: Result<&str, Fail> = match f.what.as_str() {
        "revoke" => app.db().execute("UPDATE playtesters SET revoked = 1, code = '' WHERE id = ?1", [t.id]).map(|_| "revoked a play test link").map_err(Fail::from),
        "rotate" => playtest::new_secret(&app.db(), t.id).map(|secret| {
            link = Some(Made { who: t.nickname.clone(), url: format!("{}/playtest/{secret}", app.cfg.public_url) });
            "made a new play test link"
        }),
        "unlink" => app.db().execute("UPDATE playtesters SET account = '' WHERE id = ?1", [t.id]).map(|_| "unlinked a tester's account").map_err(Fail::from),
        "nickname" if !f.value.trim().is_empty() => app.db().execute("UPDATE playtesters SET nickname = ?2 WHERE id = ?1", crate::sql::params![t.id, f.value.trim()]).map(|_| "renamed a tester").map_err(Fail::from),
        "name" => playtest::set_name(&app, t.id, &f.value).map(|_| "renamed a tester's player name"),
        _ => Err(Fail { status: 400, message: "that isn't something to do".into() }),
    };
    match done {
        Ok(what) => {
            let _ = s.fleet.audit(&s.name, what, &format!("{}: {}", t.id, t.nickname)).await;
            match link {
                Some(made) => show(&app, &s, &View::default(), Some(made)),
                None => back(),
            }
        }
        Err(e) => failed(&app, &s, e),
    }
}

#[derive(Deserialize)]
pub(super) struct Token {
    token: String,
}

pub(super) async fn token(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Token>) -> Response {
    let s = match admin(&app, &h).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match playtest::set_token(&app, &f.token).await {
        Ok(health) => {
            let until = if health.expires > 0 { utc(health.expires) } else { "no end date".into() };
            let _ = s.fleet.audit(&s.name, "opened play testing with a new token", &until).await;
            let filing = app.clone();
            tokio::spawn(async move {
                playtest::file_waiting(&filing).await;
                playtest::sync(&filing, true).await;
            });
            back()
        }
        Err(e) => failed(&app, &s, e),
    }
}

pub(super) async fn check_now(State(app): State<Shared>, h: HeaderMap) -> Response {
    if let Err(r) = admin(&app, &h).await {
        return r;
    }
    playtest::file_waiting(&app).await;
    playtest::sync(&app, true).await;
    back()
}

#[derive(Deserialize)]
pub(super) struct Shot {
    report: i64,
}

pub(super) async fn remove_shot(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Shot>) -> Response {
    let s = match admin(&app, &h).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match playtest::remove_shot(&app, f.report) {
        Ok(()) => {
            let _ = s.fleet.audit(&s.name, "removed a play test screenshot", &format!("report {}", f.report)).await;
            back()
        }
        Err(e) => failed(&app, &s, e),
    }
}
