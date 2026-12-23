//! `potluck-share test-market`: a market for another program's tests to
//! talk to, with a throwaway PostgreSQL and a few `/test/...` calls that
//! reach what a test needs to set up or look at behind the market's back
//! (an account, a server's token, a recovery code, a jam). It exists only
//! under that command, listens on this machine only and refuses a public
//! address, so a live market never has these routes. The game's own tests
//! start it from `POTLUCK_TEST_MARKET_BIN` (docs/market-api.md).

use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::{checks, config, db, market};

type App = Arc<market::App>;
type Out = Result<Json<Value>, (axum::http::StatusCode, String)>;

fn bad<E: std::fmt::Display>(e: E) -> (axum::http::StatusCode, String) {
    (axum::http::StatusCode::BAD_REQUEST, e.to_string())
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn account(app: &App, v: &Value) -> Result<db::Account, (axum::http::StatusCode, String)> {
    db::account_by_handle(&app.db(), text(v, "handle")).map_err(bad)?.ok_or_else(|| bad("no such account"))
}

/// The calls, all POST with a JSON body and a JSON answer.
fn routes() -> Router<App> {
    Router::new()
        .route("/test/ensure_account", post(ensure_account))
        .route("/test/account", post(find_account))
        .route("/test/add_server", post(add_server))
        .route("/test/recovery_code", post(recovery_code))
        .route("/test/recovery_made", post(recovery_made))
        .route("/test/devices", post(devices))
        .route("/test/rename_device", post(rename_device))
        .route("/test/unlink", post(unlink))
        .route("/test/new_code", post(new_code))
        .route("/test/jam_fixture", post(jam_fixture))
        .route("/test/jam_entries", post(jam_entries))
}

async fn ensure_account(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let a = db::ensure_account(&app.db(), text(&v, "user_id"), text(&v, "name")).map_err(bad)?;
    Ok(Json(serde_json::to_value(a).map_err(bad)?))
}

async fn find_account(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let a = db::account_by_handle(&app.db(), text(&v, "handle")).map_err(bad)?;
    Ok(Json(serde_json::to_value(a).map_err(bad)?))
}

async fn add_server(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let me = account(&app, &v)?;
    let (id, token) = app.add_server(&me, text(&v, "name")).map_err(|e| bad(e.message))?;
    Ok(Json(json!({ "id": id, "token": token })))
}

async fn recovery_code(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let me = account(&app, &v)?;
    let code = app.recovery_code(&me).map_err(|e| bad(e.message))?;
    Ok(Json(json!({ "code": code, "pretty": crate::codes::pretty(&code) })))
}

async fn recovery_made(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let me = account(&app, &v)?;
    let made = app.recovery_made(&me).map_err(|e| bad(e.message))?;
    Ok(Json(json!({ "made": made })))
}

async fn devices(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let me = account(&app, &v)?;
    let list = app.devices(&me).map_err(|e| bad(e.message))?;
    Ok(Json(serde_json::to_value(list).map_err(bad)?))
}

async fn rename_device(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let me = account(&app, &v)?;
    match app.rename_device(&me, v["id"].as_i64().unwrap_or(0), text(&v, "name")) {
        Ok(()) => Ok(Json(json!({ "ok": true }))),
        Err(e) => Ok(Json(json!({ "ok": false, "why": e.message }))),
    }
}

async fn unlink(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let me = account(&app, &v)?;
    match app.unlink(&me, v["id"].as_i64().unwrap_or(0)) {
        Ok(()) => Ok(Json(json!({ "ok": true }))),
        Err(e) => Ok(Json(json!({ "ok": false, "why": e.message }))),
    }
}

async fn new_code() -> Json<Value> {
    Json(json!({ "code": crate::codes::new_code() }))
}

/// Three of an account's creations on the market (the first in a jam that
/// is running), for the Green's tests: `owner` is the account's user id and
/// `codes` the three share codes to give them.
async fn jam_fixture(State(app): State<App>, Json(v): Json<Value>) -> Out {
    let owner = text(&v, "owner");
    let codes: Vec<String> = v["codes"].as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default();
    if codes.len() != 3 {
        return Err(bad("three codes"));
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(bad)?.as_secs() as i64;
    let db = app.db();
    for (i, name) in ["Raft", "Balloon", "Kite"].iter().enumerate() {
        db.execute(
            "INSERT INTO creations (code, owner, slug, name, kind, visibility, listing, plays, created, updated) VALUES (?1, ?2, ?3, ?4, 'creature', 'everyone', 'listed', ?5, ?6, ?6)",
            (&codes[i], owner, name.to_lowercase(), name, 10 - i as i64, now),
        )
        .map_err(bad)?;
    }
    db.execute("INSERT INTO jams (slug, theme, starts, ends, made_by, created) VALUES ('things-that-float', 'Things that float', ?1, ?2, 'potluck', ?1)", (now - 60, now + 7 * 86400)).map_err(bad)?;
    db.execute("INSERT INTO jam_entries (jam, creation, entered) SELECT j.id, c.id, ?1 FROM jams j, creations c WHERE c.code = ?2", (now, &codes[0])).map_err(bad)?;
    Ok(Json(json!({ "ok": true })))
}

async fn jam_entries(State(app): State<App>) -> Out {
    let n: i64 = app.db().query_row("SELECT COUNT(*) FROM jam_entries", (), |r| r.get(0)).map_err(bad)?;
    Ok(Json(json!({ "n": n })))
}

fn option(args: &[String], name: &str) -> String {
    let flag = format!("--{name}");
    args.iter().position(|a| *a == flag).and_then(|i| args.get(i + 1).cloned()).unwrap_or_default()
}

/// `potluck-share test-market [--run ID] [--forgejo URL --forgejo-token T]
/// [--relay URL --relay-token T]`: starts, prints `READY <address>` and
/// serves until it's killed. Its PostgreSQL stops when it does.
pub fn run(args: &[String]) -> i32 {
    let run = option(args, "run");
    let run = if run.is_empty() { "test".to_string() } else { run };
    let forgejo = option(args, "forgejo");
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a tokio runtime");
    rt.block_on(async move {
        let dir = std::env::temp_dir().join(format!("potluck-market-{run}-{}", std::process::id()));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("test-market: {}: {e}", dir.display());
            return 2;
        }
        let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("test-market: {e}");
                return 2;
            }
        };
        let url = format!("http://{}", listener.local_addr().unwrap());
        let mut cfg = config::Config::default();
        cfg.public_url = url.clone();
        cfg.data = dir;
        cfg.dev_accounts = true;
        cfg.invite_only = false;
        cfg.forgejo.url = if forgejo.is_empty() { "http://127.0.0.1:9".to_string() } else { forgejo.trim_end_matches('/').to_string() };
        cfg.forgejo.token = option(args, "forgejo-token");
        cfg.forgejo.email_domain = "test.invalid".into();
        cfg.private_servers = true;
        cfg.relay = option(args, "relay");
        cfg.relay_token = option(args, "relay-token");
        cfg.postgres = crate::testpg::database();
        let app = match market::App::open(cfg, checks::Words::parse("grumbleweed\n")) {
            Ok(a) => Arc::new(a),
            Err(e) => {
                eprintln!("test-market: {e}");
                return 2;
            }
        };
        let seeded = app.db().execute("INSERT INTO accounts (user_id, handle, name, created, beta, trusted) VALUES ('potluck', ?1, 'Potluck', 0, 1, 1)", [format!("potluck-{run}")]);
        if let Err(e) = seeded {
            eprintln!("test-market: {e}");
            return 2;
        }
        if !forgejo.is_empty() {
            if let Err(e) = app.seed_base().await {
                eprintln!("test-market: seeding the base creations: {}", e.message);
                return 2;
            }
        }
        println!("READY {url}");
        let router = crate::router(app.clone()).merge(routes().with_state(app));
        match axum::serve(listener, router).await {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("test-market: {e}");
                1
            }
        }
    })
}
