//! Invite-only play testing. Each tester has a secret page where they send
//! feedback, which the market files as a GitHub issue and then follows:
//! open, assigned, fixed or closed as won't fix. Admins make the links and
//! read it all on the fleet console's Testing page.
//!
//! The issues are public, so nothing about a tester goes into one but a
//! random tag. The GitHub token is entered on the console and kept in a
//! private file in the data folder, never in the database or its dumps.
//! Testing is open while GitHub takes the token and it hasn't expired.

use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use crate::codes;
use crate::db::{self, now};
use crate::market::{fail, App, Fail, R};
use crate::sql::{params, Connection, OptionalExtension, Row};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS playtesters (
    id BIGSERIAL PRIMARY KEY,
    -- the random name issues carry, "tester-7F3Q"
    tag TEXT NOT NULL UNIQUE,
    -- what admins call them; nobody else sees it
    nickname TEXT NOT NULL,
    -- the player name they chose, shown on the leaderboard
    name TEXT NOT NULL DEFAULT '',
    -- their page's secret, only as a hash
    secret TEXT NOT NULL UNIQUE,
    -- the code that links their game account, only as a hash
    code TEXT NOT NULL DEFAULT '',
    code_expires BIGINT NOT NULL DEFAULT 0,
    -- the market account they linked, or ''
    account TEXT NOT NULL DEFAULT '',
    on_board BIGINT NOT NULL DEFAULT 1,
    created BIGINT NOT NULL,
    revoked BIGINT NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS playtesters_by_name ON playtesters (lower(name)) WHERE name <> '';
CREATE UNIQUE INDEX IF NOT EXISTS playtesters_by_account ON playtesters (account) WHERE account <> '';
CREATE TABLE IF NOT EXISTS playtest_feedback (
    id BIGSERIAL PRIMARY KEY,
    tester BIGINT NOT NULL REFERENCES playtesters(id),
    -- the form's own id: posted twice, it's kept once, and it marks the issue
    nonce TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    device TEXT NOT NULL DEFAULT '',
    -- a picture's file name in the data folder, or ''
    shot TEXT NOT NULL DEFAULT '',
    created BIGINT NOT NULL,
    -- the issue's number, 0 until it's filed
    issue BIGINT NOT NULL DEFAULT 0,
    attempts BIGINT NOT NULL DEFAULT 0,
    -- the issue as GitHub last said
    gh_title TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'open',
    reason TEXT NOT NULL DEFAULT '',
    assignees TEXT NOT NULL DEFAULT '',
    closed BIGINT NOT NULL DEFAULT 0,
    gone BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS playtest_feedback_by_tester ON playtest_feedback (tester, created);
CREATE TABLE IF NOT EXISTS playtest_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Puts linked testers in the closed beta.
pub const LET_TESTERS_IN: &str = "UPDATE accounts SET beta = 1 WHERE beta = 0 AND user_id IN (SELECT account FROM playtesters WHERE account <> '' AND revoked = 0)";

pub const TITLE_MAX: usize = 100;
pub const BODY_MAX: usize = 5000;
pub const DEVICE_MAX: usize = 100;
/// The largest picture taken, as uploaded.
pub const SHOT_MAX: usize = 8 * 1024 * 1024;
/// A picture's longest side once kept.
const SHOT_SIDE: u32 = 2560;
pub const PER_HOUR: i64 = 100;
pub const PER_DAY: i64 = 500;
const ALL_PER_DAY: i64 = 2000;
const LABEL: &str = "playtest";
/// A page asking again sooner than this gets what's kept.
const FRESH_OPEN: i64 = 60;
/// Without a token GitHub allows far fewer requests.
const FRESH_CLOSED: i64 = 300;

#[derive(Clone, Debug)]
pub struct Tester {
    pub id: i64,
    pub tag: String,
    pub nickname: String,
    pub name: String,
    pub account: String,
    pub on_board: bool,
    pub created: i64,
    pub revoked: bool,
}

const TESTER: &str = "SELECT id, tag, nickname, name, account, on_board, created, revoked FROM playtesters";

fn tester_row(r: &Row) -> crate::sql::Result<Tester> {
    Ok(Tester { id: r.get(0)?, tag: r.get(1)?, nickname: r.get(2)?, name: r.get(3)?, account: r.get(4)?, on_board: r.get::<_, i64>(5)? != 0, created: r.get(6)?, revoked: r.get::<_, i64>(7)? != 0 })
}

#[derive(Clone, Debug)]
pub struct Report {
    pub id: i64,
    pub tester: i64,
    pub nonce: String,
    pub title: String,
    pub body: String,
    pub device: String,
    /// Where they were: a local world, a friend's, or a server's.
    pub place: String,
    pub shot: String,
    pub created: i64,
    /// 0 until filed.
    pub issue: i64,
    pub attempts: i64,
    pub gh_title: String,
    pub state: String,
    pub reason: String,
    /// GitHub logins.
    pub assignees: Vec<String>,
    pub closed: i64,
    pub gone: bool,
}

const REPORT: &str = "SELECT id, tester, nonce, title, body, device, shot, created, issue, attempts, gh_title, state, reason, assignees, closed, gone, place FROM playtest_feedback";

fn report_row(r: &Row) -> crate::sql::Result<Report> {
    Ok(Report {
        id: r.get(0)?,
        tester: r.get(1)?,
        nonce: r.get(2)?,
        title: r.get(3)?,
        body: r.get(4)?,
        device: r.get(5)?,
        shot: r.get(6)?,
        created: r.get(7)?,
        issue: r.get(8)?,
        attempts: r.get(9)?,
        gh_title: r.get(10)?,
        state: r.get(11)?,
        reason: r.get(12)?,
        assignees: r.get::<_, String>(13)?.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect(),
        closed: r.get(14)?,
        gone: r.get::<_, i64>(15)? != 0,
        place: r.get(16)?,
    })
}

/// Where a report stands, as everyone is shown it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Sending,
    Open,
    Fixed,
    WontFix,
    Duplicate,
    Gone,
}

impl Status {
    pub const ALL: [Status; 6] = [Status::Sending, Status::Open, Status::Fixed, Status::WontFix, Status::Duplicate, Status::Gone];

    pub fn label(self) -> &'static str {
        match self {
            Status::Sending => "Sending",
            Status::Open => "Open",
            Status::Fixed => "Fixed",
            Status::WontFix => "Won't fix",
            Status::Duplicate => "Duplicate",
            Status::Gone => "No longer available",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Status::Sending => "sending",
            Status::Open => "open",
            Status::Fixed => "fixed",
            Status::WontFix => "wontfix",
            Status::Duplicate => "duplicate",
            Status::Gone => "gone",
        }
    }

    /// Counts towards a tester's place on the leaderboard.
    pub fn useful(self) -> bool {
        matches!(self, Status::Open | Status::Fixed)
    }
}

impl Report {
    pub fn status(&self) -> Status {
        match (self.issue, self.gone, self.state.as_str(), self.reason.as_str()) {
            (0, ..) => Status::Sending,
            (_, true, ..) => Status::Gone,
            (_, _, "closed", "not_planned") => Status::WontFix,
            (_, _, "closed", "duplicate") => Status::Duplicate,
            (_, _, "closed", _) => Status::Fixed,
            _ => Status::Open,
        }
    }

    /// The issue's title as GitHub has it, or what the tester wrote.
    pub fn shown_title(&self) -> &str {
        if self.gh_title.is_empty() { &self.title } else { &self.gh_title }
    }
}

// ---------- state and the token ----------

pub(crate) fn state(db: &Connection, key: &str) -> String {
    db.query_row("SELECT value FROM playtest_state WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten().unwrap_or_default()
}

fn set_state(db: &Connection, key: &str, value: &str) {
    let _ = db.execute("INSERT INTO playtest_state (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", params![key, value]);
}

/// What the console says about testing.
#[derive(Clone, Debug)]
pub struct Health {
    /// A token has been entered at some time.
    pub set_up: bool,
    pub open: bool,
    /// When the token runs out, 0 when GitHub doesn't say.
    pub expires: i64,
    pub rejected: bool,
    pub token_end: String,
    pub waiting: i64,
    pub error: String,
    pub synced: i64,
}

fn token_path(app: &App) -> PathBuf {
    app.cfg.data.join("playtest-github-token")
}

fn shots_dir(app: &App) -> PathBuf {
    app.cfg.data.join("playtest-shots")
}

pub fn token(app: &App) -> Option<String> {
    std::fs::read_to_string(token_path(app)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn health(app: &App) -> Health {
    let token = token(app);
    let db = app.db();
    let expires: i64 = state(&db, "expires").parse().unwrap_or(0);
    let rejected = state(&db, "rejected") == "1";
    let open = token.is_some() && !rejected && (expires == 0 || now() < expires);
    Health {
        set_up: token.is_some(),
        open,
        expires,
        rejected,
        token_end: token.map(|t| t.chars().skip(t.chars().count().saturating_sub(4)).collect()).unwrap_or_default(),
        waiting: db.query_row("SELECT COUNT(*) FROM playtest_feedback WHERE issue = 0", [], |r| r.get(0)).unwrap_or(0),
        error: state(&db, "error"),
        synced: state(&db, "synced").parse().unwrap_or(0),
    }
}

/// Keeps a new token once GitHub says it can file issues, and opens testing
/// with it.
pub async fn set_token(app: &App, new: &str) -> R<Health> {
    let new = new.trim();
    if new.len() < 20 || new.len() > 300 || !new.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return fail(400, "that doesn't look like a GitHub token");
    }
    // An issue with no title is refused as invalid (422) only after GitHub
    // has checked the token may file issues here, so nothing is made.
    let r = github(app, reqwest::Method::POST, "issues", Some(new))
        .json(&serde_json::json!({}))
        .send()
        .await
        .map_err(|_| Fail { status: 502, message: "couldn't reach GitHub; try again".into() })?;
    let expires = expiry(r.headers());
    match r.status().as_u16() {
        422 => {}
        401 => return fail(400, "GitHub doesn't accept that token: it may be mistyped or expired"),
        403 | 404 => return fail(400, format!("that token can't file issues in {}: give it Issues read and write on that repository", app.cfg.playtest_repo)),
        s => return fail(502, format!("GitHub answered {s}; try again")),
    }
    if expires != 0 && expires <= now() {
        return fail(400, "that token has already expired");
    }
    write_private(&token_path(app), new.as_bytes()).map_err(|e| {
        eprintln!("potluck-share: play testing: couldn't keep the token: {e}");
        Fail { status: 500, message: "couldn't keep the token".into() }
    })?;
    {
        let db = app.db();
        set_state(&db, "expires", &expires.to_string());
        set_state(&db, "rejected", "");
        set_state(&db, "error", "");
        set_state(&db, "synced", "0");
    }
    Ok(health(app))
}

fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("new");
    let _ = std::fs::remove_file(&tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(&tmp)?.write_all(bytes)?;
    std::fs::rename(tmp, path)
}

// ---------- GitHub ----------

fn github(app: &App, method: reqwest::Method, path: &str, token: Option<&str>) -> reqwest::RequestBuilder {
    let url = format!("{}/repos/{}/{path}", app.cfg.github_api.trim_end_matches('/'), app.cfg.playtest_repo);
    let mut r = crate::console::http().request(method, url).header("Accept", "application/vnd.github+json").header("X-GitHub-Api-Version", "2022-11-28").timeout(Duration::from_secs(10));
    if let Some(t) = token {
        r = r.bearer_auth(t);
    }
    r
}

/// The token's end as GitHub gives it with every answer:
/// `2027-01-01 05:00:00 UTC`, or with an offset like `-0500`.
fn expiry(h: &reqwest::header::HeaderMap) -> i64 {
    h.get("github-authentication-token-expiration").and_then(|v| v.to_str().ok()).and_then(when).unwrap_or(0)
}

/// A date and time as GitHub writes them (`2026-12-20T10:00:00Z`, or the
/// expiry header's form), in unix seconds.
pub(crate) fn when(s: &str) -> Option<i64> {
    let num = |from: usize, len: usize| s.get(from..from + len).and_then(|x| x.parse::<i64>().ok());
    let (y, m, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (h, min, sec) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    // days from civil (Howard Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    let zone = s.get(19..).unwrap_or("").trim();
    let offset = match zone.strip_prefix('+').map(|z| (1, z)).or_else(|| zone.strip_prefix('-').map(|z| (-1, z))) {
        Some((sign, z)) => {
            let z = z.replace(':', "");
            sign * (z.get(0..2)?.parse::<i64>().ok()? * 3600 + z.get(2..4)?.parse::<i64>().ok()? * 60)
        }
        None => 0,
    };
    Some(days * 86400 + h * 3600 + min * 60 + sec - offset)
}

#[derive(Deserialize)]
struct Issue {
    number: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    state_reason: Option<String>,
    #[serde(default)]
    assignees: Vec<Login>,
    #[serde(default)]
    closed_at: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    repository_url: String,
}

#[derive(Deserialize)]
struct Login {
    login: String,
}

/// What went wrong talking to GitHub, noted for the console. A refused token
/// closes testing until a new one is entered.
fn note_error(app: &App, status: u16, what: &str) {
    let db = app.db();
    if status == 401 {
        set_state(&db, "rejected", "1");
    }
    let message = if status == 0 { format!("{what}: couldn't reach GitHub") } else { format!("{what}: GitHub answered {status}") };
    eprintln!("potluck-share: play testing: {message}");
    set_state(&db, "error", &message);
}

/// The repository's play test issues, newest first.
async fn labeled(app: &App, token: Option<&str>) -> Result<Vec<Issue>, u16> {
    let mut all = vec![];
    for page in 1..=10 {
        let r = github(app, reqwest::Method::GET, &format!("issues?labels={LABEL}&state=all&per_page=100&page={page}"), token).send().await.map_err(|_| 0u16)?;
        if !r.status().is_success() {
            return Err(r.status().as_u16());
        }
        let batch: Vec<Issue> = r.json().await.map_err(|_| 0u16)?;
        let n = batch.len();
        all.extend(batch);
        if n < 100 {
            break;
        }
    }
    Ok(all)
}

fn keep_issue(db: &Connection, i: &Issue) {
    let assignees = i.assignees.iter().map(|a| a.login.as_str()).collect::<Vec<_>>().join(",");
    let closed = i.closed_at.as_deref().and_then(when).unwrap_or(0);
    let _ = db.execute(
        "UPDATE playtest_feedback SET gh_title = ?2, state = ?3, reason = ?4, assignees = ?5, closed = ?6, gone = 0 WHERE issue = ?1",
        params![i.number, i.title.replace('\u{200b}', ""), i.state, i.state_reason.clone().unwrap_or_default(), assignees, closed],
    );
}

/// Asks GitHub where every filed report stands, unless it was asked lately.
pub async fn sync(app: &App, force: bool) {
    let _one = app.playtest_sync.lock().await;
    let h = health(app);
    if !h.set_up {
        return;
    }
    let fresh = if h.open { FRESH_OPEN } else { FRESH_CLOSED };
    if !force && now() - h.synced < fresh {
        return;
    }
    let known: Vec<i64> = {
        let db = app.db();
        set_state(&db, "synced", &now().to_string());
        let Ok(mut st) = db.prepare("SELECT issue FROM playtest_feedback WHERE issue > 0 ORDER BY issue DESC") else { return };
        let Ok(rows) = st.query_map([], |r| r.get(0)) else { return };
        rows.flatten().collect()
    };
    if known.is_empty() {
        return;
    }
    // the repository is public, so statuses go on updating after the token ends
    let token = if h.open { token(app) } else { None };
    let issues = match labeled(app, token.as_deref()).await {
        Ok(i) => i,
        Err(s) => return note_error(app, s, "reading statuses"),
    };
    {
        let db = app.db();
        for i in &issues {
            keep_issue(&db, i);
        }
        set_state(&db, "error", "");
    }
    // One that isn't listed lost its label, moved or was deleted: ask for it.
    let listed: std::collections::HashSet<i64> = issues.iter().map(|i| i.number).collect();
    for n in known.iter().filter(|n| !listed.contains(n)).take(10) {
        let Ok(r) = github(app, reqwest::Method::GET, &format!("issues/{n}"), token.as_deref()).send().await else { break };
        let status = r.status().as_u16();
        let ours = format!("/repos/{}", app.cfg.playtest_repo).to_lowercase();
        let found = if r.status().is_success() { r.json::<Issue>().await.ok() } else { None };
        let db = app.db();
        match found {
            Some(i) if i.number == *n && (i.repository_url.is_empty() || i.repository_url.to_lowercase().ends_with(&ours)) => keep_issue(&db, &i),
            Some(_) => drop(db.execute("UPDATE playtest_feedback SET gone = 1 WHERE issue = ?1", [n])),
            None if status == 404 || status == 410 => drop(db.execute("UPDATE playtest_feedback SET gone = 1 WHERE issue = ?1", [n])),
            None => break,
        }
    }
}

/// A title with nothing GitHub would turn into a ping or a reference.
fn defuse(title: &str) -> String {
    title.replace('@', "@\u{200b}").replace('#', "#\u{200b}")
}

/// Text in a code block its own backticks can't close.
fn fenced(text: &str) -> String {
    let (mut run, mut longest) = (0, 0);
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}text\n{text}\n{fence}")
}

fn marker(nonce: &str) -> String {
    format!("<!-- playtest:{nonce} -->")
}

pub(crate) fn issue_body(public_url: &str, tag: &str, r: &Report) -> String {
    let mut text = String::new();
    if !r.place.is_empty() {
        text.push_str(&format!("Where: {}\n", r.place));
    }
    if !r.device.is_empty() {
        text.push_str(&format!("Device: {}\n", r.device));
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&r.body);
    let shot = if r.shot.is_empty() {
        String::new()
    } else {
        let url = format!("{public_url}/playtest-shots/{}", r.shot);
        format!("[![Screenshot]({url})]({url})\n\n")
    };
    format!("Play test feedback from `{tag}`.\n\n{}\n\n{shot}{}", fenced(&text), marker(&r.nonce))
}

/// Files every report still waiting, oldest first, while testing is open.
pub async fn file_waiting(app: &App) {
    let _one = app.playtest_filing.lock().await;
    let h = health(app);
    let Some(token) = token(app).filter(|_| h.open) else { return };
    let waiting: Vec<(Report, String)> = {
        let db = app.db();
        let Ok(mut st) = db.prepare(&format!("{REPORT} WHERE issue = 0 ORDER BY created, id LIMIT 10")) else { return };
        let Ok(rows) = st.query_map([], report_row) else { return };
        rows.flatten()
            .filter_map(|r| {
                let tag = db.query_row("SELECT tag FROM playtesters WHERE id = ?1", [r.tester], |x| x.get::<_, String>(0)).ok()?;
                Some((r, tag))
            })
            .collect()
    };
    let mut earlier: Option<Vec<Issue>> = None;
    for (r, tag) in waiting {
        // Tried before: GitHub may have made it though the answer was lost.
        if r.attempts > 0 {
            if earlier.is_none() {
                match labeled(app, Some(&token)).await {
                    Ok(i) => earlier = Some(i),
                    Err(s) => return note_error(app, s, "looking for a filed report"),
                }
            }
            let mark = marker(&r.nonce);
            if let Some(i) = earlier.iter().flatten().find(|i| i.body.as_deref().is_some_and(|b| b.trim_end().ends_with(&mark))) {
                let _ = app.db().execute("UPDATE playtest_feedback SET issue = ?2 WHERE id = ?1", params![r.id, i.number]);
                keep_issue(&app.db(), i);
                continue;
            }
        }
        let _ = app.db().execute("UPDATE playtest_feedback SET attempts = attempts + 1 WHERE id = ?1", [r.id]);
        let body = serde_json::json!({ "title": defuse(&r.title), "body": issue_body(&app.cfg.public_url, &tag, &r), "labels": [LABEL] });
        let sent = match github(app, reqwest::Method::POST, "issues", Some(&token)).json(&body).send().await {
            Ok(s) => s,
            Err(_) => return note_error(app, 0, "filing a report"),
        };
        if sent.status().as_u16() != 201 {
            return note_error(app, sent.status().as_u16(), "filing a report");
        }
        match sent.json::<Issue>().await {
            Ok(i) => {
                let db = app.db();
                let _ = db.execute("UPDATE playtest_feedback SET issue = ?2 WHERE id = ?1", params![r.id, i.number]);
                keep_issue(&db, &i);
                set_state(&db, "error", "");
            }
            Err(_) => return note_error(app, 0, "reading a filed report"),
        }
    }
}

/// Retries what's waiting each minute, and follows the issues so the
/// dashboard and leaderboard stay current.
pub fn chores(app: std::sync::Arc<App>) {
    tokio::spawn(async move {
        let mut n: u64 = 0;
        loop {
            file_waiting(&app).await;
            if n % 10 == 0 {
                sync(&app, false).await;
                if let Err(e) = crate::limits::sweep(&app.db()) {
                    eprintln!("potluck-share: old requests: {}", e.message);
                }
            }
            n += 1;
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

// ---------- testers ----------

fn hash(s: &str) -> String {
    codes::sha256_hex(s.as_bytes())
}

/// A line of text: no control characters, spaces trimmed, not too long.
fn line(s: &str, max: usize) -> String {
    s.split(|c: char| c.is_control() || c.is_whitespace()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// Makes a tester and returns their page's secret, which isn't kept.
pub fn add_tester(db: &Connection, nickname: &str) -> R<(i64, String)> {
    let nickname = line(nickname, 40);
    if nickname.is_empty() {
        return fail(400, "give them a nickname");
    }
    let secret = codes::token();
    for _ in 0..8 {
        let tag = format!("tester-{}", codes::letters(4));
        let made: Option<i64> = db
            .query_row("INSERT INTO playtesters (tag, nickname, secret, created) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING RETURNING id", params![tag, nickname, hash(&secret), now()], |r| r.get(0))
            .optional()?;
        if let Some(id) = made {
            return Ok((id, secret));
        }
    }
    fail(500, "couldn't make a tester; try again")
}

/// A new secret for a tester, ending the old one and keeping their history.
pub fn new_secret(db: &Connection, id: i64) -> R<String> {
    let secret = codes::token();
    if db.execute("UPDATE playtesters SET secret = ?2, revoked = 0 WHERE id = ?1", params![id, hash(&secret)])? == 0 {
        return fail(404, "there's no such tester");
    }
    Ok(secret)
}

/// The tester whose page this secret opens.
pub fn by_secret(db: &Connection, secret: &str) -> Option<Tester> {
    db.query_row(&format!("{TESTER} WHERE secret = ?1 AND revoked = 0"), [hash(secret)], tester_row).optional().ok().flatten()
}

/// The tester who linked this account.
pub fn by_account(db: &Connection, account: &str) -> Option<Tester> {
    db.query_row(&format!("{TESTER} WHERE account = ?1 AND account <> '' AND revoked = 0"), [account], tester_row).optional().ok().flatten()
}

pub fn tester(db: &Connection, id: i64) -> Option<Tester> {
    db.query_row(&format!("{TESTER} WHERE id = ?1"), [id], tester_row).optional().ok().flatten()
}

pub fn testers(db: &Connection) -> R<Vec<Tester>> {
    let mut st = db.prepare(&format!("{TESTER} ORDER BY lower(nickname), id"))?;
    Ok(st.query_map([], tester_row)?.flatten().collect())
}

pub fn reports(db: &Connection) -> R<Vec<Report>> {
    let mut st = db.prepare(&format!("{REPORT} ORDER BY created DESC, id DESC"))?;
    Ok(st.query_map([], report_row)?.flatten().collect())
}

pub fn reports_of(db: &Connection, tester: i64) -> R<Vec<Report>> {
    let mut st = db.prepare(&format!("{REPORT} WHERE tester = ?1 ORDER BY created DESC, id DESC"))?;
    Ok(st.query_map([tester], report_row)?.flatten().collect())
}

/// The player name a tester picks, checked like other names on the market.
pub fn set_name(app: &App, id: i64, name: &str) -> R<()> {
    let name = line(name, 40);
    let fine = (3..=20).contains(&name.chars().count()) && name.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '_' || c == '-');
    if !fine {
        return fail(400, "a player name is 3 to 20 letters, numbers, spaces, - or _");
    }
    if !app.words.find(&name).is_empty() {
        return fail(400, "pick a different name");
    }
    match app.db().execute("UPDATE playtesters SET name = ?2 WHERE id = ?1", params![id, name]) {
        Ok(_) => Ok(()),
        Err(e) if e.is_unique() => fail(409, "someone already has that name"),
        Err(e) => Err(e.into()),
    }
}

/// A fresh code for linking the tester's game account, replacing any before.
pub fn link_code(db: &Connection, id: i64) -> R<String> {
    let code = codes::new_code();
    db.execute("UPDATE playtesters SET code = ?2, code_expires = ?3 WHERE id = ?1", params![id, hash(&code), now() + crate::devices::LINK_SECONDS])?;
    Ok(code)
}

/// Whether a code typed into the game is one from a tester's page.
pub fn is_testers_code(db: &Connection, code: &str) -> bool {
    db.query_row("SELECT id FROM playtesters WHERE code = ?1 AND code_expires >= ?2", params![hash(code), now()], |r| r.get::<_, i64>(0)).optional().ok().flatten().is_some()
}

// ---------- feedback ----------

pub struct NewReport<'a> {
    pub nonce: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub device: &'a str,
    /// Where they were, in words (`playtest_guide::place_words`).
    pub place: &'a str,
    pub shot: &'a [u8],
}

/// Keeps a tester's feedback, to be filed. Sent twice, it's kept once.
pub async fn submit(app: &App, t: &Tester, new: NewReport<'_>) -> R<()> {
    if !health(app).open {
        return fail(403, "testing is closed");
    }
    if new.nonce.len() != 32 || !new.nonce.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return fail(400, "reload the page and send it again");
    }
    let title = line(new.title, TITLE_MAX + 1);
    let body: String = new.body.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect::<String>().trim().to_string();
    if title.is_empty() || body.is_empty() {
        return fail(400, "give it a short title and say what happened");
    }
    if title.chars().count() > TITLE_MAX || body.chars().count() > BODY_MAX {
        return fail(400, format!("a title is up to {TITLE_MAX} characters and the rest up to {BODY_MAX}"));
    }
    if new.place.is_empty() {
        return fail(400, "say where you were playing");
    }
    let device = line(new.device, DEVICE_MAX);
    let _one = app.playtest_submit.lock().await;
    {
        let db = app.db();
        let had: Option<i64> = db.query_row("SELECT id FROM playtest_feedback WHERE nonce = ?1", [new.nonce], |r| r.get(0)).optional()?;
        if had.is_some() {
            return Ok(());
        }
        let count = |since: i64| -> R<i64> { Ok(db.query_row("SELECT COUNT(*) FROM playtest_feedback WHERE tester = ?1 AND created > ?2", params![t.id, since], |r| r.get(0))?) };
        if count(now() - 3600)? >= PER_HOUR {
            return fail(429, format!("that's {PER_HOUR} in an hour: try again a little later"));
        }
        if count(now() - 86400)? >= PER_DAY {
            return fail(429, format!("that's {PER_DAY} today: thank you, and try again tomorrow"));
        }
        let all: i64 = db.query_row("SELECT COUNT(*) FROM playtest_feedback WHERE created > ?1", [now() - 86400], |r| r.get(0))?;
        if all >= ALL_PER_DAY {
            return fail(429, "testers have sent all we can take today: try again tomorrow");
        }
    }
    let shot = if new.shot.is_empty() { String::new() } else { keep_shot(app, new.shot).await? };
    app.db().execute(
        "INSERT INTO playtest_feedback (tester, nonce, title, body, device, shot, created, place) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT (nonce) DO NOTHING",
        params![t.id, new.nonce, title, body, device, shot, now(), new.place],
    )?;
    Ok(())
}

/// Saves a screenshot, drawn again from its pixels so that nothing else in
/// the file (where and on what it was taken) comes along.
async fn keep_shot(app: &App, bytes: &[u8]) -> R<String> {
    if bytes.len() > SHOT_MAX {
        return fail(413, "a screenshot is up to 8 MB");
    }
    let bytes = bytes.to_vec();
    let (bytes, ext) = tokio::task::spawn_blocking(move || redraw(&bytes))
        .await
        .map_err(|_| Fail { status: 500, message: "couldn't read that picture".into() })?
        .map_err(|m| Fail { status: 400, message: m.into() })?;
    let name = format!("{}.{ext}", codes::token());
    let dir = shots_dir(app);
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(&name), bytes)).map_err(|e| {
        eprintln!("potluck-share: play testing: couldn't keep a screenshot: {e}");
        Fail { status: 500, message: "couldn't keep the screenshot".into() }
    })?;
    Ok(name)
}

fn redraw(bytes: &[u8]) -> Result<(Vec<u8>, &'static str), &'static str> {
    use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
    const NOT: &str = "a screenshot is a PNG, JPEG or WebP picture";
    let format = image::guess_format(bytes).map_err(|_| NOT)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) {
        return Err(NOT);
    }
    let mut reader = ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(10_000);
    limits.max_image_height = Some(10_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| NOT)?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|_| "that picture couldn't be read, or it's too large")?;
    img.apply_orientation(orientation);
    if img.width() > SHOT_SIDE || img.height() > SHOT_SIDE {
        img = img.resize(SHOT_SIDE, SHOT_SIDE, image::imageops::FilterType::Triangle);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    let ext = if format == ImageFormat::Jpeg {
        img.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)).map_err(|_| NOT)?;
        "jpg"
    } else {
        DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut out, ImageFormat::Png).map_err(|_| NOT)?;
        "png"
    };
    Ok((out.into_inner(), ext))
}

/// A kept screenshot's bytes and kind.
pub fn shot(app: &App, name: &str) -> Option<(Vec<u8>, &'static str)> {
    let (stem, ext) = name.split_once('.')?;
    let kind = match ext {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        _ => return None,
    };
    if stem.is_empty() || !stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    std::fs::read(shots_dir(app).join(name)).ok().map(|b| (b, kind))
}

/// Takes a report's screenshot down; the issue shows a missing picture.
pub fn remove_shot(app: &App, report: i64) -> R<()> {
    let db = app.db();
    let name: Option<String> = db.query_row("SELECT shot FROM playtest_feedback WHERE id = ?1", [report], |r| r.get(0)).optional()?;
    let Some(name) = name.filter(|n| !n.is_empty()) else { return fail(404, "there's no screenshot to remove") };
    let _ = std::fs::remove_file(shots_dir(app).join(&name));
    db.execute("UPDATE playtest_feedback SET shot = '' WHERE id = ?1", [report])?;
    Ok(())
}

// ---------- the leaderboard ----------

#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    /// Their market handle, when linked to a profile that can be shown.
    pub handle: Option<String>,
    pub useful: i64,
    pub fixed: i64,
}

/// Testers who are shown, by reports that weren't turned down.
pub fn leaderboard(app: &App) -> R<Vec<Place>> {
    let db = app.db();
    let all = reports(&db)?;
    let mut out = vec![];
    for t in testers(&db)?.into_iter().filter(|t| !t.revoked && t.on_board && !t.name.is_empty()) {
        let mine = all.iter().filter(|r| r.tester == t.id);
        let useful = mine.clone().filter(|r| r.status().useful()).count() as i64;
        if useful == 0 {
            continue;
        }
        let fixed = mine.filter(|r| r.status() == Status::Fixed).count() as i64;
        let account = if t.account.is_empty() { None } else { db::account(&db, &t.account)? };
        if account.as_ref().is_some_and(|a| a.banned) {
            continue;
        }
        let handle = account.filter(|a| !a.young).map(|a| a.handle);
        out.push(Place { name: t.name, handle, useful, fixed });
    }
    out.sort_by(|a, b| (b.useful, b.fixed).cmp(&(a.useful, a.fixed)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_times_read() {
        assert_eq!(when("1970-01-02T00:00:01Z"), Some(86401));
        assert_eq!(when("2027-01-01 00:00:00 UTC"), Some(1_798_761_600));
        assert_eq!(when("2026-12-31 19:00:00 -0500"), Some(1_798_761_600));
        assert_eq!(when("soon"), None);
    }

    #[test]
    fn issues_carry_nothing_that_pings_or_links() {
        assert_eq!(defuse("@kenvandine see #12"), "@\u{200b}kenvandine see #\u{200b}12");
        let block = fenced("```\n@all ![x](http://evil.example)");
        assert!(block.starts_with("````text\n") && block.ends_with("\n````"), "{block}");
    }
}
