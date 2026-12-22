//! Play testing from end to end, with a stand-in for GitHub: links, names,
//! feedback and screenshots, filing and statuses, closing and re-opening,
//! linking from the game, the leaderboard and the console.

use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::checks::Words;
use crate::config::Config;
use crate::db::now;
use crate::market::App;
use crate::playtest::{self, Status};
use crate::{codes, db, forgejo, identity, store};

const TOKEN: &str = "github_pat_first_token_0001";
const NEXT: &str = "github_pat_second_token_0002";

#[derive(Default)]
struct Hub {
    issues: Vec<Value>,
    /// The token GitHub takes just now.
    token: String,
    /// The expiry header it sends.
    expires: String,
    /// Make filing fail after the issue is made, as a lost answer does.
    lose_answer: bool,
}

type Shared = Arc<Mutex<Hub>>;

fn authed(hub: &Hub, h: &HeaderMap) -> Option<bool> {
    h.get("authorization").map(|a| a.to_str().unwrap_or("") == format!("Bearer {}", hub.token))
}

async fn list(State(hub): State<Shared>, h: HeaderMap) -> axum::response::Response {
    let hub = hub.lock().unwrap();
    if authed(&hub, &h) == Some(false) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(hub.issues.iter().filter(|i| i["unlisted"] != true).cloned().collect::<Vec<_>>()).into_response()
}

async fn one(State(hub): State<Shared>, Path((_, _, n)): Path<(String, String, usize)>) -> axum::response::Response {
    match hub.lock().unwrap().issues.get(n - 1) {
        Some(i) if i["deleted"] != true => Json(i.clone()).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn create(State(hub): State<Shared>, h: HeaderMap, Json(mut body): Json<Value>) -> axum::response::Response {
    let mut hub = hub.lock().unwrap();
    if authed(&hub, &h) != Some(true) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let expiry = [("github-authentication-token-expiration", hub.expires.clone())];
    if body["title"].is_null() {
        return (StatusCode::UNPROCESSABLE_ENTITY, expiry).into_response();
    }
    body["number"] = json!(hub.issues.len() + 1);
    body["state"] = json!("open");
    body["assignees"] = json!([]);
    hub.issues.push(body.clone());
    if std::mem::take(&mut hub.lose_answer) {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    (StatusCode::CREATED, expiry, Json(body)).into_response()
}

struct Site {
    url: String,
    app: Arc<App>,
    hub: Shared,
    http: reqwest::Client,
    dir: std::path::PathBuf,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn start() -> Site {
    let hub: Shared = Arc::new(Mutex::new(Hub { token: TOKEN.into(), expires: "2099-01-01 00:00:00 UTC".into(), ..Default::default() }));
    let github = Router::new().route("/repos/{o}/{r}/issues", get(list).post(create)).route("/repos/{o}/{r}/issues/{n}", get(one)).with_state(hub.clone());
    let at = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let github_url = format!("http://{}", at.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(at, github).await.unwrap() });

    let dir = std::env::temp_dir().join(format!("potluck-playtest-{}", codes::new_code()));
    std::fs::create_dir_all(&dir).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut cfg = Config::default();
    cfg.public_url = url.clone();
    cfg.data = dir.clone();
    cfg.dev_accounts = true;
    cfg.invite_only = true;
    cfg.github_api = github_url;
    let http = reqwest::Client::new();
    let database = crate::testpg::database();
    let conn = db::open(&database).unwrap();
    let st = store::Store::new(&cfg, http.clone()).unwrap();
    let git = forgejo::Forgejo::new(&cfg.forgejo, http.clone());
    let ids = identity::Identity::new(&cfg.nakama, true, http.clone());
    let key = codes::signing_key(&dir).unwrap();
    let app = Arc::new(App::new(cfg, conn, git, st, ids, key, Words::parse("grumbleweed\n"), reqwest::Client::new()));
    let fleet = crate::fleet::Fleet::open(&database, &dir).await.unwrap();
    let _ = app.fleet.set(Arc::new(fleet));
    let router = crate::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    Site { url, app, hub, http, dir }
}

impl Site {
    async fn get(&self, path: &str, cookie: &str) -> (u16, HeaderMap, String) {
        let r = self.http.get(format!("{}{path}", self.url)).header("cookie", cookie).send().await.unwrap();
        (r.status().as_u16(), r.headers().clone(), r.text().await.unwrap())
    }

    async fn post(&self, path: &str, cookie: &str, fields: &[(&str, &str)]) -> (u16, String) {
        let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
        let r = self
            .http
            .post(format!("{}{path}", self.url))
            .header("cookie", cookie)
            .header("origin", &self.url)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    }

    /// The feedback form, as a browser sends it.
    async fn send(&self, path: &str, nonce: &str, title: &str, body: &str, shot: Option<&[u8]>) -> (u16, String) {
        const EDGE: &str = "----potluck-test-edge";
        let mut out = Vec::new();
        for (name, value) in [("nonce", nonce), ("title", title), ("body", body), ("device", "Steam Deck"), ("place", "server:Bed Wars")] {
            out.extend(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
        }
        if let Some(shot) = shot {
            out.extend(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"shot\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\n").bytes());
            out.extend(shot);
            out.extend(b"\r\n");
        }
        out.extend(format!("--{EDGE}--\r\n").bytes());
        let r = self.http.post(format!("{}{path}", self.url)).header("origin", &self.url).header("content-type", format!("multipart/form-data; boundary={EDGE}")).body(out).send().await.unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    }

    fn tester(&self, nickname: &str) -> (i64, String) {
        let (id, secret) = playtest::add_tester(&self.app.db(), nickname).unwrap();
        (id, format!("/playtest/{secret}"))
    }

    fn report(&self, title: &str) -> playtest::Report {
        playtest::reports(&self.app.db()).unwrap().into_iter().find(|r| r.title == title).unwrap()
    }

    /// A game, with a session the dev accounts take, typing a code.
    async fn type_code(&self, who: &str, young: bool, code: &str) -> (u16, Value) {
        let r = self
            .http
            .post(format!("{}/api/link", self.url))
            .bearer_auth(format!("dev:{who}:{who}"))
            .header("x-potluck-name", who)
            .header("x-potluck-young", if young { "1" } else { "0" })
            .json(&json!({ "code": code, "device": "Linux" }))
            .send()
            .await
            .unwrap();
        let status = r.status().as_u16();
        (status, r.json().await.unwrap_or(Value::Null))
    }

    async fn code_on(&self, page: &str) -> String {
        let (_, _, html) = self.get(page, "").await;
        let at = html.find("class=\"bigcode\">").expect("a link code on the page") + "class=\"bigcode\">".len();
        html[at..at + 9].to_string()
    }

    async fn admin(&self) -> String {
        let f = self.app.fleet.get().unwrap();
        f.set_staff("github:1", Some(crate::fleet::Role::Admin)).await.unwrap();
        format!("potluck_fleet={}", f.open_session("github:1", "github @ken").await.unwrap())
    }
}

fn nonce() -> String {
    codes::token()
}

fn picture(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([20, 40, 90, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[tokio::test(flavor = "multi_thread")]
async fn play_testing_from_end_to_end() {
    let s = start().await;
    let (id, page) = s.tester("Sam from work");

    // Nothing is there until a token has been entered.
    assert_eq!(s.get(&page, "").await.0, 404);
    let admin = s.admin().await;
    assert_eq!(s.post("/fleet/testing/token", &admin, &[("token", "github_pat_wrong_token_000")]).await.0, 400);
    assert_eq!(s.post("/fleet/testing/token", &admin, &[("token", TOKEN)]).await.0, 303);
    assert!(playtest::health(&s.app).open);
    assert!(playtest::health(&s.app).expires > now());

    let (status, headers, html) = s.get(&page, "").await;
    assert_eq!(status, 200);
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["referrer-policy"], "same-origin");
    assert_eq!(headers["x-robots-tag"], "noindex, nofollow");
    assert!(html.contains("pick a player name") && !html.contains("enctype=\"multipart/form-data\""));
    assert_eq!(s.get("/playtest/not-a-secret", "").await.0, 404);
    // robots.txt may keep crawlers off the /playtest prefix, but must never list a secret page.
    assert!(!s.get("/robots.txt", "").await.2.contains(&page));

    // The guide is there, opened at the reader's own platform.
    let guide = s.http.get(format!("{}{page}", s.url)).header("user-agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)").send().await.unwrap().text().await.unwrap();
    for word in ["github.com/LinuxGroove/potluck/releases", "windows-x86_64.zip", "snap install potluck --candidate", "Bed Wars", "The Wilds", "How to test well"] {
        assert!(guide.contains(word), "{word}");
    }
    assert!(guide.contains("<details open><summary>macOS"), "the reader's own steps open");

    // A player name is checked and not shared.
    for bad in ["ab", "grumbleweed", "<b>me</b>"] {
        assert_eq!(s.post(&format!("{page}/name"), "", &[("name", bad)]).await.0, 400, "{bad}");
    }
    assert_eq!(s.post(&format!("{page}/name"), "", &[("name", "Sammy")]).await.0, 303);
    let (_, other) = s.tester("Another");
    assert_eq!(s.post(&format!("{other}/name"), "", &[("name", "sammy")]).await.0, 409);
    let html = s.get(&page, "").await.2;
    assert!(html.contains("enctype=\"multipart/form-data\"") && html.contains("Link a device"));

    // Feedback with a screenshot becomes an issue that pings nobody.
    let n = nonce();
    let shot = picture(3000, 100);
    let (status, _) = s.send(&page, &n, "@kenvandine the door sticks #1", "```\n@everyone ![x](http://evil.example)", Some(&shot)).await;
    assert_eq!(status, 303);
    // sent twice, filed once
    assert_eq!(s.send(&page, &n, "@kenvandine the door sticks #1", "again", None).await.0, 303);
    let issue = s.hub.lock().unwrap().issues.clone();
    assert_eq!(issue.len(), 1);
    assert!(!issue[0]["title"].as_str().unwrap().contains("@k"));
    assert_eq!(issue[0]["labels"], json!(["playtest"]));
    let body = issue[0]["body"].as_str().unwrap();
    assert!(body.contains("tester-") && body.contains("````text\nWhere: Official server: Bed Wars\nDevice: Steam Deck\n\n"), "{body}");
    assert!(!body.contains("Sam"), "nothing names the tester: {body}");

    // The screenshot was drawn again, smaller, and is served.
    let kept = s.report("@kenvandine the door sticks #1").shot;
    let res = s.http.get(format!("{}/playtest-shots/{kept}", s.url)).send().await.unwrap();
    assert_eq!(res.headers()["content-type"], "image/png");
    assert_eq!(image::load_from_memory(&res.bytes().await.unwrap()).unwrap().width(), 2560);
    assert_eq!(s.get("/playtest-shots/..%2Fsigning.key", "").await.0, 404);

    // Bad pictures and long text are turned away, keeping nothing.
    assert_eq!(s.send(&page, &nonce(), "t", "b", Some(b"not a picture")).await.0, 400);
    assert_eq!(s.send(&page, &nonce(), "t", &"x".repeat(playtest::BODY_MAX + 1), None).await.0, 400);
    assert_eq!(s.send(&page, &nonce(), "", "b", None).await.0, 400);
    assert_eq!(playtest::reports(&s.app.db()).unwrap().len(), 1);
    let nowhere = playtest::NewReport { nonce: &nonce(), title: "t", body: "b", device: "", place: "", shot: &[] };
    let tester = playtest::tester(&s.app.db(), id).unwrap();
    assert_eq!(playtest::submit(&s.app, &tester, nowhere).await.unwrap_err().status, 400);
    assert_eq!(crate::playtest_guide::place_words("server:<made up>", &[]), "Another server");

    // A lost answer from GitHub doesn't file the report twice.
    s.hub.lock().unwrap().lose_answer = true;
    assert_eq!(s.send(&page, &nonce(), "Lost", "answer", None).await.0, 303);
    assert_eq!(s.report("Lost").status(), Status::Sending);
    playtest::file_waiting(&s.app).await;
    assert_eq!(s.report("Lost").issue, 2);
    assert_eq!(s.hub.lock().unwrap().issues.len(), 2);

    // Statuses follow GitHub.
    for (title, n) in [("Three", 3), ("Four", 4), ("Five", 5)] {
        assert_eq!(s.send(&page, &nonce(), title, "b", None).await.0, 303);
        assert_eq!(s.report(title).issue, n);
    }
    // the hourly limit is the most
    for i in 0..(playtest::PER_HOUR - 5) {
        assert_eq!(s.send(&page, &nonce(), &format!("More {i}"), "b", None).await.0, 303);
    }
    assert_eq!(s.send(&page, &nonce(), "Over", "b", None).await.0, 429);
    // the filler isn't wanted below
    s.app.db().execute("DELETE FROM playtest_feedback WHERE title LIKE 'More %'", crate::sql::params![]).unwrap();
    {
        let mut hub = s.hub.lock().unwrap();
        hub.issues[0]["assignees"] = json!([{ "login": "kenvandine" }]);
        for (i, reason) in [(1, "completed"), (2, "not_planned"), (3, "duplicate")] {
            hub.issues[i]["state"] = json!("closed");
            hub.issues[i]["state_reason"] = json!(reason);
            hub.issues[i]["closed_at"] = json!("2099-01-01T00:00:00Z");
        }
        // lost its label and then deleted
        hub.issues[4]["unlisted"] = json!(true);
        hub.issues[4]["deleted"] = json!(true);
    }
    playtest::sync(&s.app, true).await;
    let now_at: Vec<Status> = ["@kenvandine the door sticks #1", "Lost", "Three", "Four", "Five"].iter().map(|t| s.report(t).status()).collect();
    assert_eq!(now_at, [Status::Open, Status::Fixed, Status::WontFix, Status::Duplicate, Status::Gone]);
    let html = s.get(&page, "").await.2;
    for word in ["assigned to kenvandine", "Fixed", "Won&#39;t fix", "Duplicate", "No longer available", "github.com/LinuxGroove/potluck/issues/1"] {
        assert!(html.contains(word) || html.contains(&word.replace("&#39;", "'")), "{word}");
    }

    // Linking from the game: under 13s can't, grown-ups can, once.
    let code = s.code_on(&page).await;
    assert_eq!(s.type_code("kid", true, &code).await.0, 403);
    let (status, linked) = s.type_code("sam", false, &code).await;
    assert_eq!(status, 200, "{linked}");
    assert_eq!(linked["tester"], true);
    assert_eq!(s.type_code("eve", false, &code).await.0, 404, "a code works once");
    let account = playtest::tester(&s.app.db(), id).unwrap().account;
    assert_eq!(account, "dev-sam");

    // Linking lets them into the closed beta, and their player page shows
    // their testing and takes feedback.
    assert!(crate::db::account(&s.app.db(), &account).unwrap().unwrap().beta);
    s.app.db().execute("INSERT INTO web_sessions (token, user_id, expires) VALUES ('sams-session', ?1, ?2)", crate::sql::params![account, now() + 600]).unwrap();
    let cookie = "potluck=sams-session";
    let me = s.get("/me", cookie).await.2;
    assert!(me.contains("Play tester") && me.contains("In the closed beta") && me.contains("Three"), "{me}");
    assert!(!me.contains("Join the closed beta") && !me.contains("/playtest/"));
    let (status, headers, html) = s.get("/me/playtest", cookie).await;
    assert_eq!((status, headers["cache-control"].to_str().unwrap()), (200, "no-store"));
    assert!(html.contains("action=\"/me/playtest\""));
    assert_ne!(s.get("/me/playtest", "").await.0, 200);
    // testers linked before this are let in when the market starts
    s.app.db().execute("UPDATE accounts SET beta = 0 WHERE user_id = ?1", [&account]).unwrap();
    s.app.db().execute(playtest::LET_TESTERS_IN, []).unwrap();
    assert!(crate::db::account(&s.app.db(), &account).unwrap().unwrap().beta);
    let other_code = {
        assert_eq!(s.post(&format!("{other}/name"), "", &[("name", "Second")]).await.0, 303);
        s.code_on(&other).await
    };
    assert_eq!(s.type_code("sam", false, &other_code).await.0, 409, "one page an account");

    // The leaderboard counts what's open or fixed, and can be left.
    let places = playtest::leaderboard(&s.app).unwrap();
    assert_eq!((places.len(), places[0].useful, places[0].fixed), (1, 2, 1));
    assert_eq!(places[0].handle.as_deref(), Some("sam"));
    let board = s.get("/boards?g=testers", "").await.2;
    assert!(board.contains("Sammy") && !board.contains("Sam from work"));
    assert_eq!(s.post(&format!("{page}/board"), "", &[]).await.0, 303);
    assert!(playtest::leaderboard(&s.app).unwrap().is_empty());

    // Testing closes when the token ends, keeping what was sent in view.
    s.app.db().execute("UPDATE playtest_state SET value = '1' WHERE key = 'expires'", []).unwrap();
    let html = s.get(&page, "").await.2;
    assert!(html.contains("Testing is closed") && html.contains("Three") && !html.contains("enctype=\"multipart/form-data\""));
    assert_eq!(s.send(&page, &nonce(), "Late", "b", None).await.0, 403);

    // A new token opens it again, at the same address.
    {
        let mut hub = s.hub.lock().unwrap();
        hub.token = NEXT.into();
    }
    assert_eq!(s.post("/fleet/testing/token", &admin, &[("token", NEXT)]).await.0, 303);
    assert!(s.get(&page, "").await.2.contains("enctype=\"multipart/form-data\""));

    // A refused token closes it too.
    s.hub.lock().unwrap().token = "something else".into();
    playtest::sync(&s.app, true).await;
    let health = playtest::health(&s.app);
    assert!(!health.open && health.rejected);

    // The console is for admins, and draws the lot.
    assert_eq!(s.get("/fleet/testing", "").await.0, 303);
    let f = s.app.fleet.get().unwrap();
    f.set_staff("github:2", Some(crate::fleet::Role::Operator)).await.unwrap();
    let operator = format!("potluck_fleet={}", f.open_session("github:2", "github @op").await.unwrap());
    assert_eq!(s.get("/fleet/testing", &operator).await.0, 403);
    assert_eq!(s.post("/fleet/testing/add", &operator, &[("nickname", "x")]).await.0, 403);
    for query in ["", "?days=7&sort=fixed", "?days=0&status=fixed", &format!("?tester={id}")] {
        let (status, _, html) = s.get(&format!("/fleet/testing{query}"), &admin).await;
        assert_eq!(status, 200, "{query}");
        assert!(html.contains("Sam from work") && html.contains("Dashboard"), "{query}");
        assert!(!html.contains(NEXT), "the token is never shown");
    }
    let (status, made) = s.post("/fleet/testing/add", &admin, &[("nickname", "New one")]).await;
    assert_eq!(status, 200);
    assert!(made.contains(&format!("{}/playtest/", s.url)));

    // Removing a screenshot, then revoking the link.
    let report = s.report("@kenvandine the door sticks #1");
    assert_eq!(s.post("/fleet/testing/shot", &admin, &[("report", &report.id.to_string())]).await.0, 303);
    assert_eq!(s.get(&format!("/playtest-shots/{}", report.shot), "").await.0, 404);
    let tester = id.to_string();
    assert_eq!(s.post("/fleet/testing/tester", &admin, &[("id", &tester), ("what", "unlink")]).await.0, 303);
    assert_eq!(s.post("/fleet/testing/tester", &admin, &[("id", &tester), ("what", "revoke")]).await.0, 303);
    assert_eq!(s.get(&page, "").await.0, 404);
    assert_eq!(s.send(&page, &nonce(), "t", "b", None).await.0, 404);
}
