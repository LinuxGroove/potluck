//! The JSON API the game uses. Every call that knows who you are carries
//! the game server session (`Authorization: Bearer ...`) and the player's
//! name (`X-Potluck-Name`).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::codes;
use crate::db::{self, Account};
use crate::market::{App, Fail, ShareReq};
use crate::store::is_hash;

pub type Shared = Arc<App>;

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, Json(json!({ "error": self.message }))).into_response()
    }
}

type R<T> = Result<T, Fail>;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/key", get(key))
        .route("/api/me", get(me))
        .route("/api/base", get(base))
        .route("/api/share", post(share))
        .route("/api/mine", get(mine))
        .route("/api/c/{code}", get(load))
        .route("/api/played", post(played))
        .route("/api/playtest/feedback", post(playtest_feedback).layer(axum::extract::DefaultBodyLimit::max(64 * 1024)))
        .route("/api/boards", get(boards_get))
        .route("/api/c/{code}/report", post(report))
        .route("/api/c/{code}/star", post(star))
        .route("/api/c/{code}/uses", get(uses))
        .route("/api/c/{code}/page", get(thing))
        .route("/api/c/{code}/vote", post(vote))
        .route("/api/c/{code}/numbers", get(numbers))
        .route("/api/c/{code}/feature", post(ask_feature))
        .route("/api/c/{code}/offers/{id}", get(product).post(get_product))
        .route("/api/c/{code}/owned", post(owned))
        .route("/api/discover", get(discover))
        .route("/api/discover/saw", post(saw))
        .route("/api/items", post(items))
        .route("/api/search", get(search))
        .route("/api/c/{code}/unpublish", post(unpublish))
        .route("/api/c/{code}/arcade", get(arcade_of).post(arcade_offer))
        .route("/api/arcade/play", post(arcade_play))
        .route("/api/arcade/leave", post(arcade_leave))
        .route("/api/c/{code}/back", post(go_back))
        .route("/api/c/{code}/suggest", post(suggest))
        .route("/api/c/{code}/suggestions", get(suggestions))
        .route("/api/suggestions/{id}", get(suggestion))
        .route("/api/suggestions/{id}/merge", post(merge))
        .route("/api/suggestions/{id}/close", post(close))
        .route("/api/signin", post(signin))
        .route("/api/invite", post(invite))
        .route("/api/link", post(link))
        .route("/api/link/code", post(link_code))
        .route("/api/link/leave", post(leave))
        .route("/api/skin", post(set_skin))
        .route("/api/pass", post(pass))
        .route("/api/jams", get(jams))
        .route("/api/jams/{slug}/enter", post(enter_jam))
        .route("/api/green", get(green))
        .route("/api/games/hosted", get(hosted_games))
        .route("/api/pieces", get(pieces_list).post(pieces_share))
        .route("/api/pieces/queue", get(pieces_queue))
        .route("/api/pieces/{id}", get(piece_file))
        .route("/api/pieces/{id}/star", post(piece_star))
        .route("/api/pieces/{id}/report", post(piece_report))
        .route("/api/pieces/{id}/decide", post(piece_decide))
        .route("/api/servers", get(servers))
        .route("/api/official", get(official))
        .route("/api/servers/heartbeat", post(heartbeat))
        .route("/api/servers/boards", post(boards_post))
        .route("/api/servers/saves", post(saves))
        .route("/api/c/{code}/boards", get(boards))
        .route("/api/friends", get(friends))
        .route("/api/friends/creations", get(friends_creations))
        .route("/api/friends/code", post(friend_code))
        .route("/api/follow", post(follow))
        .route("/api/follows", get(follows))
        .route("/api/discover/mine", get(discover_mine))
        .route("/api/friends/add", post(add_friend))
        .route("/api/friends/answer", post(answer_friend))
        .route("/api/friends/no_to_more", post(no_to_more))
        .route("/api/video", get(video))
        .route("/api/video/mask", post(video_mask))
        .route("/api/video/from/{slug}", post(video_from))
        .route("/api/live", post(live_now))
        .route("/api/live/gone", post(live_gone))
        .route("/api/party", post(party))
        .route("/api/friends/close", post(close_friend))
        .route("/api/friends/hide", post(hide_from))
        .route("/api/friends/join", post(join_friend))
        .route("/api/friends/let", post(let_join))
        .route("/api/privacy", get(privacy).post(set_privacy))
        .route("/api/friends/remove", post(remove_friend))
        .route("/api/friends/block", post(block))
        .route("/api/friends/unblock", post(unblock))
        .route("/api/rights", get(rights))
        .route("/api/tagpass", get(tagpass))
        .route("/api/tags", get(tags_signed))
        .route("/api/tags/mine", get(tag_mine))
        .route("/api/tags/request", post(tag_request))
        .route("/api/tags/queue", get(tag_queue))
        .route("/api/tags/{id}/picture", get(tag_picture))
        .route("/api/tags/{id}/decide", post(tag_decide))
        .route("/api/groups/{slug}", get(group))
        .route("/api/groups/{slug}/add", post(group_add))
        .route("/api/groups/{slug}/remove", post(group_remove))
        .route("/api/worlds", get(worlds))
        .route("/api/worlds/share", post(share_world))
        .route("/api/worlds/stop", post(stop_world))
        .route("/api/worlds/join", post(join_world))
        .route("/api/worlds/invite", post(invite_friend))
        .route("/api/relay/allow", post(relay_allow))
        .route("/f/{sha}", get(file))
        .route("/cover/{code}", get(cover))
}

fn bearer(h: &HeaderMap) -> Option<String> {
    h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(|s| s.trim().to_string())
}

fn name(h: &HeaderMap) -> String {
    h.get("x-potluck-name").and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
}

/// Whether the game says its player is under 13, when it says.
fn young(h: &HeaderMap) -> Option<bool> {
    match h.get("x-potluck-young").and_then(|v| v.to_str().ok()) {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    }
}

pub async fn who(app: &App, h: &HeaderMap) -> R<Account> {
    match bearer(h) {
        Some(t) => app.game_account(&t, &name(h), young(h)).await,
        None => Err(Fail { status: 401, message: "sign in to the game server first".into() }),
    }
}

async fn maybe_who(app: &App, h: &HeaderMap) -> Option<Account> {
    if bearer(h).is_some() { who(app, h).await.ok() } else { None }
}

async fn key(State(app): State<Shared>) -> Json<Value> {
    Json(json!({ "key": codes::public_key(&app.key) }))
}

async fn me(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let (device, _) = app.game_device(&bearer(&h).unwrap_or_default()).await?;
    Ok(Json(json!({
        "handle": a.handle, "name": a.name, "beta": a.beta || !app.cfg.invite_only, "moderator": a.moderator, "trusted": a.trusted,
        "linked": device != a.user_id, "young": a.young,
        "skin": app.db_skin(&a.user_id),
        "url": format!("{}/@{}", app.cfg.public_url, a.handle),
        "about": a.about, "avatar": format!("{}/avatar/{}.svg", app.cfg.public_url, a.handle), "named_on_web": a.named_on_web,
        // a play tester's game offers Send feedback on its pause menu
        "tester": crate::playtest::by_account(&app.db(), &a.user_id).is_some() && crate::playtest::health(&app).open,
    })))
}

#[derive(Deserialize)]
struct FeedbackReq {
    nonce: String,
    title: String,
    body: String,
    #[serde(default)]
    device: String,
    place: String,
    /// The game's last log lines, kept under the tester's words.
    #[serde(default)]
    log: String,
}

/// Feedback sent from the game's pause menu, by a play tester whose page is
/// linked to this account: kept and filed as the play test page's are.
async fn playtest_feedback(State(app): State<Shared>, h: HeaderMap, Json(r): Json<FeedbackReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let Some(t) = crate::playtest::by_account(&app.db(), &a.user_id) else {
        return Err(Fail { status: 403, message: "this is for play testers: link your play test page to this account first".into() });
    };
    let body = with_log(&r.body, &r.log, crate::playtest::BODY_MAX);
    let place: String = r.place.chars().filter(|c| !c.is_control()).take(120).collect();
    let new = crate::playtest::NewReport { nonce: &r.nonce, title: &r.title, body: &body, device: &r.device, place: &place, shot: &[] };
    crate::playtest::submit(&app, &t, new).await?;
    // filed now if GitHub answers soon; the chores try again if not
    let filing = app.clone();
    let task = tokio::spawn(async move { crate::playtest::file_waiting(&filing).await });
    let _ = tokio::time::timeout(std::time::Duration::from_secs(8), task).await;
    Ok(Json(json!({ "sent": true })))
}

/// The tester's words, then as much of the end of the log as fits under
/// `max` characters in all, in a block.
pub(crate) fn with_log(body: &str, log: &str, max: usize) -> String {
    let body = body.trim();
    let log = log.trim();
    if log.is_empty() {
        return body.to_string();
    }
    let head = "\n\nThe game's last log lines:\n```\n";
    let tail = "\n```";
    let room = max.saturating_sub(body.chars().count() + head.chars().count() + tail.chars().count());
    if room < 200 {
        return body.to_string();
    }
    let n = log.chars().count();
    let kept: String = log.chars().skip(n.saturating_sub(room)).collect::<String>().replace("```", "'''");
    format!("{body}{head}{kept}{tail}")
}

#[derive(Deserialize)]
struct SkinReq {
    source: String,
    id: String,
}

/// The look this account wears, for the devices linked to it.
async fn set_skin(State(app): State<Shared>, h: HeaderMap, Json(r): Json<SkinReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.set_skin(&a, &r.source, &r.id)?;
    Ok(Json(json!({ "skin": true })))
}

async fn base(State(app): State<Shared>) -> R<Json<Value>> {
    let db = app.db();
    let list = db::creations_where(&db, "WHERE c.base IS NOT NULL", &[])?;
    let map: serde_json::Map<String, Value> = list.into_iter().map(|c| (c.base.clone().unwrap_or_default(), json!({ "code": c.code, "version": c.latest }))).collect();
    Ok(Json(Value::Object(map)))
}

async fn share(State(app): State<Shared>, h: HeaderMap, Json(req): Json<ShareReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    // every attempt is logged, in the market's log and in the service's output
    let what = format!("{} files, {}{}{}{}", req.files.len(), if req.visibility == "everyone" { "to everyone" } else { "by code" }, req.code.as_deref().map(|c| format!(", next version of {c}")).unwrap_or_default(), if req.from.is_some() { ", a remix" } else { "" }, if req.force { ", forced" } else { "" });
    let target = req.code.clone().unwrap_or_default();
    let done = app.share(&a, req).await;
    let note = match &done {
        Ok(s) => format!("{what}: {} version {} ({}, {})", s.code, s.version, s.state, s.listing),
        Err(e) => format!("{what}: refused {}: {}", e.status, e.message),
    };
    eprintln!("potluck-share: share by {}: {note}", a.handle);
    let (action, target) = match &done {
        Ok(s) => ("share", s.code.clone()),
        Err(_) => ("share.refused", target),
    };
    db::log(&app.db(), &a.user_id, action, &target, &note);
    let s = done?;
    Ok(Json(serde_json::to_value(s).unwrap_or_default()))
}

#[derive(Deserialize)]
struct MineQ {
    /// Only what changed after this time (a creation's `updated`).
    #[serde(default)]
    since: i64,
    #[serde(default)]
    offset: i64,
    #[serde(default)]
    limit: i64,
}

/// The signed-in player's own creations, for the website and for the game on
/// a device that hasn't got them: every state (private and by-code, held and
/// waiting versions), with removed ones as tombstones so a game can tell
/// they've gone. Paged like the friends' list, and `since` keeps a poll small.
async fn mine(State(app): State<Shared>, h: HeaderMap, Query(q): Query<MineQ>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let db = app.db();
    let limit = if q.limit <= 0 { crate::friends::FRIENDS_PAGE } else { q.limit.min(200) };
    let list = db::creations_where(
        &db,
        "WHERE c.owner = ?1 AND c.base IS NULL AND c.updated > ?2 ORDER BY c.updated ASC, c.id ASC LIMIT ?3 OFFSET ?4",
        &[&a.user_id, &q.since.max(0), &(limit + 1), &q.offset.max(0)],
    )?;
    let more = list.len() as i64 > limit;
    let mut out = Vec::new();
    for c in list.iter().take(limit as usize) {
        let open: i64 = db.query_row("SELECT COUNT(*) FROM suggestions WHERE creation = ?1 AND state = 'open'", [c.id], |r| r.get(0))?;
        let mut st = db.prepare("SELECT n, state FROM versions WHERE creation = ?1 ORDER BY n")?;
        let versions: Vec<Value> = st.query_map([c.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.filter_map(|r| r.ok()).map(|(n, s)| json!({ "n": n, "state": s })).collect();
        let state = versions.iter().find(|v| v["n"] == c.latest).and_then(|v| v["state"].as_str()).unwrap_or("").to_string();
        out.push(json!({
            "code": c.code, "name": c.name, "kind": c.kind, "about": c.about, "version": c.latest, "listing": c.listing,
            "visibility": c.visibility, "state": state, "versions": versions, "removed": c.listing == "removed", "expires": c.expires, "withdrawn": c.listing == "withdrawn",
            "cover": !c.cover.is_empty(), "all_ages": c.all_ages, "updated": c.updated,
            "suggestions": open, "stars": c.stars, "plays": c.plays, "remixes": c.remixes, "url": app.url(c),
        }));
    }
    Ok(Json(json!({ "creations": out, "more": more })))
}

#[derive(Deserialize)]
struct LoadQ {
    v: Option<i64>,
}

async fn load(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Query(q): Query<LoadQ>) -> R<Json<Value>> {
    let a = maybe_who(&app, &h).await;
    let anon = h.get("x-forwarded-for").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let kid = young(&h).unwrap_or_else(|| a.as_ref().is_some_and(|a| a.young));
    let (c, v) = app.load(&code, q.v, a.as_ref(), kid, &anon)?;
    let latest = if kid && c.approved > 0 { c.approved } else { c.latest };
    Ok(Json(json!({
        "manifest": v.manifest, "signature": v.signature, "key": codes::public_key(&app.key),
        "listing": c.listing, "latest": latest, "state": v.state, "url": app.url(&c),
        "all_ages": v.all_ages && v.state == "ok",
    })))
}

#[derive(Deserialize)]
struct PlayedReq {
    #[serde(default)]
    codes: Vec<String>,
}

/// Plays of worlds, games and creations the game already has (a world from
/// the market played again), counted as loading counts them.
async fn played(State(app): State<Shared>, h: HeaderMap, Json(r): Json<PlayedReq>) -> R<Json<Value>> {
    let a = maybe_who(&app, &h).await;
    let anon = h.get("x-forwarded-for").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let n = app.played(&r.codes, a.as_ref(), &anon)?;
    Ok(Json(json!({ "counted": n })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreativityQ {
    group: String,
}

/// The creativity boards for creations, worlds or games, as the web shows
/// them; younger players get what's checked for all ages.
async fn boards_get(State(app): State<Shared>, h: HeaderMap, Query(q): Query<CreativityQ>) -> R<Json<Value>> {
    let group = if q.group.is_empty() { "creations" } else { q.group.as_str() };
    let boards = app.boards(group, young(&h).unwrap_or(false))?;
    let list: Vec<Value> = boards
        .iter()
        .map(|b| json!({ "key": b.key, "title": b.title, "unit": b.unit, "rows": b.rows.iter().map(|r| { let mut v = listed(&r.creation); v["value"] = json!(r.value); v }).collect::<Vec<_>>() }))
        .collect();
    Ok(Json(json!({ "group": group, "boards": list })))
}

#[derive(Deserialize)]
struct ReportReq {
    reason: String,
    #[serde(default)]
    note: String,
}

async fn report(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<ReportReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.report(&a, &code, &r.reason, &r.note)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct StarReq {
    on: bool,
}

async fn star(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<StarReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let n = app.star(&a, &code, r.on)?;
    Ok(Json(json!({ "stars": n })))
}

/// What worlds, games and remixes of other players use one of the maker's own.
async fn uses(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let (worlds, remixes) = app.uses(&a, &code)?;
    Ok(Json(json!({ "worlds": worlds, "remixes": remixes })))
}

#[derive(Deserialize)]
struct UnpublishReq {
    /// "withdraw" or "code".
    mode: String,
}

async fn unpublish(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<UnpublishReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let said = app.unpublish(&a, &code, &r.mode)?;
    Ok(Json(json!({ "ok": true, "message": said })))
}

/// Where a maker's own game stands in the Arcade.
async fn arcade_of(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let code = crate::codes::clean(&code);
    if app.arcade_facts(&code)?.is_none_or(|f| f.1 != a.user_id) {
        return crate::market::fail(403, "only its maker can see that");
    }
    Ok(Json(app.arcade_of(&code).await?))
}

#[derive(Deserialize)]
struct OfferReq {
    on: bool,
    #[serde(default)]
    terms: i32,
}

async fn arcade_offer(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<OfferReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.arcade_offer(&a, &code, r.on, r.terms).await?))
}

#[derive(Deserialize)]
struct SeatReq {
    code: String,
    #[serde(default)]
    seats: i64,
}

/// Play, and asked again every couple of seconds until there's a seat.
async fn arcade_play(State(app): State<Shared>, h: HeaderMap, Json(r): Json<SeatReq>) -> R<Json<crate::arcade::Go>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.arcade_play(&a, &r.code, r.seats).await?))
}

async fn arcade_leave(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.arcade_leave(&a);
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct BackReq {
    #[serde(default)]
    version: Option<i64>,
}

/// An earlier version put back as the next one.
async fn go_back(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<BackReq>) -> R<Json<crate::market::Shared>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.go_back(&a, &code, r.version).await?))
}

#[derive(Deserialize)]
struct SuggestReq {
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
}

async fn suggest(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<SuggestReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let id = app.suggest(&a, &code, &r.title, &r.body).await?;
    Ok(Json(json!({ "id": id })))
}

fn suggestion_json(app: &App, s: &crate::market::Suggestion) -> R<Value> {
    let db = app.db();
    let from = db::creation(&db, s.from_creation)?;
    let to = db::creation(&db, s.creation)?;
    let by = db::account(&db, &s.by_user)?;
    Ok(json!({
        "id": s.id, "title": s.title, "body": s.body, "state": s.state, "created": s.created,
        "by": by.map(|b| b.name).unwrap_or_default(),
        "code": to.map(|c| c.code).unwrap_or_default(),
        "from_code": from.as_ref().map(|c| c.code.clone()).unwrap_or_default(),
        "from_name": from.map(|c| c.name).unwrap_or_default(),
        "from_version": s.from_version, "merged_version": s.merged_version,
    }))
}

async fn suggestions(State(app): State<Shared>, Path(code): Path<String>) -> R<Json<Value>> {
    let c = db::creation_by_code(&app.db(), &codes::clean(&code))?.ok_or(Fail { status: 404, message: "no creation has that code".into() })?;
    let list = app.suggestions_for(c.id, true)?;
    let out: Vec<Value> = list.iter().filter_map(|s| suggestion_json(&app, s).ok()).collect();
    Ok(Json(json!({ "suggestions": out })))
}

async fn suggestion(State(app): State<Shared>, Path(id): Path<i64>) -> R<Json<Value>> {
    let s = app.suggestion(id)?;
    let diff = app.suggestion_diff(&s).await.unwrap_or_default();
    let (add, del) = count_diff(&diff);
    let mut v = suggestion_json(&app, &s)?;
    v["diff"] = json!(diff);
    v["added"] = json!(add);
    v["removed"] = json!(del);
    Ok(Json(v))
}

async fn merge(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let s = app.merge(&a, id).await?;
    Ok(Json(serde_json::to_value(s).unwrap_or_default()))
}

async fn close(State(app): State<Shared>, h: HeaderMap, Path(id): Path<i64>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.close_suggestion(&a, id).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize, Default)]
struct SigninReq {
    #[serde(default)]
    next: String,
}

/// A one-time link that signs a browser in: the game opens it, or shows it
/// as a QR code for a phone. `next` is the market page it opens (`/me/profile`).
async fn signin(State(app): State<Shared>, h: HeaderMap, body: axum::body::Bytes) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let next = serde_json::from_slice::<SigninReq>(&body).unwrap_or_default().next;
    Ok(Json(json!({ "url": app.signin_link(&a, &next)?, "expires_in": 300 })))
}

/// A code for another device to type, so it plays as this account too.
async fn link_code(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let code = app.link_code(&a)?;
    Ok(Json(json!({ "code": codes::pretty(&code), "expires_in": crate::devices::LINK_SECONDS })))
}

#[derive(Deserialize)]
struct LinkReq {
    code: String,
    /// What the device is, for the account's list: "Steam Deck", "Windows".
    #[serde(default)]
    device: String,
    /// The device's own name and system, left out for younger players.
    #[serde(default)]
    host: String,
    #[serde(default)]
    os: String,
}

/// This device plays as the account a link or recovery code belongs to.
async fn link(State(app): State<Shared>, h: HeaderMap, Json(r): Json<LinkReq>) -> R<Json<Value>> {
    let Some(token) = bearer(&h) else { return Err(Fail { status: 401, message: "sign in to the game server first".into() }) };
    // A play tester may type their code before the market has met them.
    if crate::playtest::is_testers_code(&app.db(), &codes::clean(&r.code)) {
        let _ = who(&app, &h).await;
    }
    let l = app.link(&token, &r.code, &r.device, &r.host, &r.os).await?;
    Ok(Json(serde_json::to_value(l).unwrap_or_default()))
}

/// This device stops playing as the account it was linked to.
async fn leave(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let Some(token) = bearer(&h) else { return Err(Fail { status: 401, message: "sign in to the game server first".into() }) };
    app.leave(&token).await?;
    Ok(Json(json!({ "left": true })))
}

#[derive(Deserialize)]
struct InviteReq {
    code: String,
}

async fn invite(State(app): State<Shared>, h: HeaderMap, Json(r): Json<InviteReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.redeem_invite(&a, &r.code)?;
    Ok(Json(json!({ "beta": true })))
}

#[derive(Deserialize, Default)]
struct PassReq {
    #[serde(default)]
    server: String,
    /// Incognito, and fine with this server hearing who they are.
    #[serde(default)]
    own_name: bool,
}

/// A pass for joining a server: who the market says this player is.
async fn pass(State(app): State<Shared>, h: HeaderMap, body: axum::body::Bytes) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let PassReq { server, own_name } = serde_json::from_slice(&body).unwrap_or_default();
    if !own_name && app.ask_first(&a, &server)? {
        return Ok(Json(json!({ "own_name": true })));
    }
    Ok(Json(json!({ "pass": app.pass(&a, &server)?, "expires_in": crate::servers::PASS_SECONDS })))
}

/// The mini games the official servers run, for the game's Games screen:
/// those for 13 and up too, unless the player is younger or hasn't said.
async fn hosted_games(State(app): State<Shared>, h: HeaderMap) -> Json<Value> {
    let worlds = match crate::fleet::fleet(&app) {
        Ok(f) => f.official_worlds().await.unwrap_or_default(),
        Err(_) => vec![],
    };
    Json(json!({ "hosted": crate::public::hosted(&worlds, &app.cfg.official, young(&h).unwrap_or(true)) }))
}

/// Who's in the official worlds and games now, for Discover.
pub async fn live(app: &App, young: bool) -> crate::discover::Now {
    let worlds = match crate::fleet::fleet(app) {
        Ok(f) => f.official_worlds().await.unwrap_or_default(),
        Err(_) => vec![],
    };
    let mut pools = crate::public::hosted(&worlds, &app.cfg.official, young);
    if let Ok(f) = crate::fleet::fleet(app) {
        pools.extend(f.arcade_pools().await.unwrap_or_default());
    }
    crate::discover::Now { pools, worlds: worlds.into_iter().filter(|w| w["game"] != true).collect() }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TabQ {
    tab: String,
}

/// What there is to play, or (`?tab=make`) to make with, in rows. Anyone may
/// ask; a game that doesn't say its player's age gets what's for all ages.
async fn discover(State(app): State<Shared>, h: HeaderMap, Query(q): Query<TabQ>) -> R<Json<crate::discover::Page>> {
    let young = young(&h).unwrap_or(true);
    Ok(Json(app.discover(young, &q.tab, &live(&app, young).await)?))
}

/// The rows that are this player's own, for the top of the same page.
async fn discover_mine(State(app): State<Shared>, h: HeaderMap, Query(q): Query<TabQ>) -> R<Json<crate::discover::Page>> {
    let a = who(&app, &h).await?;
    let live = live(&app, a.young).await;
    Ok(Json(app.discover_mine(&a, q.tab == "make", &live)?))
}

#[derive(Deserialize)]
struct FollowReq {
    handle: String,
    on: bool,
}

async fn follow(State(app): State<Shared>, h: HeaderMap, Json(r): Json<FollowReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "following": app.follow(&a, &r.handle, r.on)? })))
}

async fn follows(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.follows(&a)?))
}

async fn search(State(app): State<Shared>, h: HeaderMap, Query(q): Query<crate::discover::Look>) -> R<Json<Value>> {
    let young = young(&h).unwrap_or(true);
    let (list, more) = app.look(young, &q, &live(&app, young).await)?;
    Ok(Json(json!({ "items": list, "more": more })))
}

#[derive(Deserialize)]
struct KeysReq {
    keys: Vec<String>,
}

/// Things by their codes, as they are now: a game's own Continue row.
async fn items(State(app): State<Shared>, h: HeaderMap, Json(r): Json<KeysReq>) -> R<Json<Value>> {
    let young = young(&h).unwrap_or(true);
    let keys: Vec<String> = r.keys.iter().take(48).map(|k| crate::discover::key_of(k)).collect();
    Ok(Json(json!({ "items": app.items(young, &keys, &live(&app, young).await)? })))
}

async fn thing(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> R<Json<Value>> {
    let me = maybe_who(&app, &h).await;
    let young = young(&h).unwrap_or(me.as_ref().is_none_or(|m| m.young));
    Ok(Json(app.thing(me.as_ref(), young, &code, &live(&app, young).await)?))
}

#[derive(Deserialize)]
struct VoteReq {
    /// true, false, or null for neither.
    up: Option<bool>,
    #[serde(default)]
    says: Vec<String>,
}

async fn vote(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<VoteReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.vote(&a, &code, r.up, &r.says)?))
}

#[derive(Deserialize)]
struct SawReq {
    seen: Vec<crate::discover::Saw>,
}

/// How a visit to Discover went, as counts: signed in, so one account can't
/// be a crowd, and not kept with who it was.
async fn saw(State(app): State<Shared>, h: HeaderMap, Json(r): Json<SawReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    {
        let db = app.db();
        crate::limits::take(&db, &a, crate::limits::Doing::Saw, "")?;
    }
    app.saw(&r.seen)?;
    Ok(Json(json!({})))
}

/// Where this market's own official server is, for the game's title.
async fn official(State(app): State<Shared>) -> Json<Value> {
    Json(json!({ "address": app.cfg.official, "name": app.cfg.official_name }))
}

async fn servers(State(app): State<Shared>) -> R<Json<Value>> {
    let list: Vec<Value> = app
        .listed_servers()?
        .into_iter()
        .map(|s| {
            json!({
                "name": s.name, "about": s.about, "address": s.address, "players": s.players, "max_players": s.max_players,
                "join": s.join, "version": s.version, "all_ages": s.all_ages,
                "creations": s.creations.iter().filter_map(|c| c["name"].as_str()).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(Json(json!({ "servers": list })))
}

fn server_token(h: &HeaderMap) -> R<String> {
    h.get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Server "))
        .map(|s| s.trim().to_string())
        .ok_or(Fail { status: 401, message: "a server token goes in Authorization: Server <token>".into() })
}

async fn heartbeat(State(app): State<Shared>, h: HeaderMap, Json(hb): Json<crate::servers::Heartbeat>) -> R<Json<Value>> {
    let t = server_token(&h)?;
    Ok(Json(app.heartbeat(&t, hb).await?))
}

#[derive(Deserialize)]
struct SavesReq {
    asks: Vec<crate::saves::Ask>,
}

/// Our own servers opening, keeping and giving back players' progress.
async fn saves(State(app): State<Shared>, h: HeaderMap, Json(b): Json<SavesReq>) -> R<Json<Value>> {
    let t = server_token(&h)?;
    Ok(Json(json!({ "answers": app.saves(&t, b.asks)? })))
}

#[derive(Deserialize)]
struct BoardsReq {
    boards: Vec<crate::servers::BoardPost>,
}

async fn boards_post(State(app): State<Shared>, h: HeaderMap, Json(b): Json<BoardsReq>) -> R<Json<Value>> {
    let t = server_token(&h)?;
    let n = app.post_boards(&t, b.boards)?;
    Ok(Json(json!({ "scores": n })))
}

async fn boards(State(app): State<Shared>, Path(code): Path<String>) -> R<Json<Value>> {
    Ok(Json(json!({ "boards": app.boards_for(&codes::clean(&code))? })))
}

/// A file by its hash. It never changes, so anything may keep it forever.
async fn file(State(app): State<Shared>, Path(sha): Path<String>) -> Response {
    if !is_hash(&sha) {
        return (StatusCode::NOT_FOUND, "no such file").into_response();
    }
    if db::is_banned_file(&app.db(), &sha) {
        return (StatusCode::GONE, "that file was taken down").into_response();
    }
    if let Some(url) = app.store.public_url(&sha) {
        return Redirect::temporary(&url).into_response();
    }
    match app.store.get(&sha).await {
        Ok(Some(bytes)) => (
            [(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")],
            bytes,
        )
            .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "no such file").into_response(),
        Err(e) => {
            eprintln!("store: {e}");
            (StatusCode::BAD_GATEWAY, "the store had a problem").into_response()
        }
    }
}

/// A creation's cover picture: for anyone who may see the creation.
///
/// While a newer version of something checked for all ages waits to be looked
/// at, everyone but its maker and the moderators gets the checked picture.
async fn cover(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> Response {
    // one of Potluck's own games, by `base:ID`
    if let Some(base) = code.strip_prefix("base:") {
        return match potluck_catalog::covers::of(base.trim_end_matches(".jpg")) {
            Some(bytes) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=3600"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], bytes).into_response(),
            None => (StatusCode::NOT_FOUND, "no cover").into_response(),
        };
    }
    let me = crate::web::page(&app, &h).me;
    let found = db::creation_by_code(&app.db(), &crate::codes::clean(code.trim_end_matches(".jpg"))).ok().flatten();
    let Some(c) = found.filter(|c| !c.cover.is_empty() && (c.visible_to_all() || me.as_ref().is_some_and(|m| m.user_id == c.owner || m.moderator))) else {
        return (StatusCode::NOT_FOUND, "no cover").into_response();
    };
    let own = me.as_ref().is_some_and(|m| m.user_id == c.owner || m.moderator);
    let c = if own { c } else { c.checked() };
    if db::is_banned_file(&app.db(), &c.cover) {
        return (StatusCode::GONE, "that picture was taken down").into_response();
    }
    match app.store.get(&c.cover).await {
        Ok(Some(bytes)) => (
            [(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=300"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")],
            bytes,
        )
            .into_response(),
        _ => (StatusCode::NOT_FOUND, "no cover").into_response(),
    }
}

/// A suggestion's diff with counts, for the web too.
pub fn count_diff(diff: &str) -> (usize, usize) {
    let mut add = 0;
    let mut del = 0;
    for l in diff.lines() {
        if l.starts_with('+') && !l.starts_with("+++") {
            add += 1;
        } else if l.starts_with('-') && !l.starts_with("---") {
            del += 1;
        }
    }
    (add, del)
}

/// A creation as the game lists it: enough to show it and load it.
pub(crate) fn listed(c: &db::Creation) -> Value {
    json!({ "code": c.code, "name": c.name, "kind": c.kind, "by": c.maker, "about": c.about, "stars": c.stars, "all_ages": c.all_ages })
}

fn jam_json(j: &crate::jams::Jam) -> Value {
    json!({ "slug": j.slug, "theme": j.theme, "about": j.about, "starts": j.starts, "ends": j.ends })
}

/// The jam running now and its entries, and the last one's favourites.
async fn jams(State(app): State<Shared>) -> R<Json<Value>> {
    let current = match app.current_jam()? {
        Some(j) => {
            let entries: Vec<Value> = app.jam_entries(&j)?.iter().map(|e| listed(&e.creation)).collect();
            let mut v = jam_json(&j);
            v["entries"] = json!(entries);
            v
        }
        None => Value::Null,
    };
    let last = app.jams()?.into_iter().find(|j| j.over());
    let last = match last {
        Some(j) => {
            let favourites: Vec<Value> = app.favourites(&j)?.iter().map(|e| listed(&e.creation)).collect();
            let mut v = jam_json(&j);
            v["favorites"] = json!(favourites);
            v
        }
        None => Value::Null,
    };
    Ok(Json(json!({ "current": current, "last": last })))
}

/// Something a creation offers players to have for good.
async fn product(State(app): State<Shared>, h: HeaderMap, Path((code, id)): Path<(String, String)>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.product(&a, &code, &id).await?))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GetReq {
    /// A parent typed the PIN for this one.
    parent: bool,
}

async fn get_product(State(app): State<Shared>, h: HeaderMap, Path((code, id)): Path<(String, String)>, Json(r): Json<GetReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.get_product(&a, &code, &id, r.parent).await?;
    Ok(Json(json!({ "have": true })))
}

#[derive(Deserialize)]
struct OwnedReq {
    /// The word the world they're in made up.
    word: String,
}

/// What the player has in a creation, signed for the world they're in.
async fn owned(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<OwnedReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "note": app.owned_note(&a, &code, &r.word)? })))
}

/// How one of the player's own creations is doing.
async fn numbers(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> R<Json<crate::makers::Numbers>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.numbers(&a, &code)?))
}

#[derive(Deserialize)]
struct FeatureReq {
    /// Days from now.
    days: i64,
    why: String,
}

async fn ask_feature(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Json(r): Json<FeatureReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.ask_feature(&a, &code, db::now() + r.days.clamp(0, 90) * crate::limits::DAY, &r.why)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct EnterReq {
    code: String,
}

async fn enter_jam(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>, Json(req): Json<EnterReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let j = app.enter_jam(&a, &slug, &req.code)?;
    Ok(Json(jam_json(&j)))
}

/// The four creations for the arches of a new world's Green.
async fn green(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let arches: Vec<Value> = app
        .green(young(&h).unwrap_or(false))?
        .iter()
        .map(|a| {
            let mut v = listed(&a.creation);
            v["why"] = json!(a.why);
            v
        })
        .collect();
    Ok(Json(json!({ "arches": arches })))
}

// ---------- friends ----------

async fn friends(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let page = app.friends_page(&a)?;
    let mut v = serde_json::to_value(&page).unwrap_or_default();
    v["pretty"] = json!(codes::pretty(&page.code));
    Ok(Json(v))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FriendsMadeQ {
    kind: String,
    handle: String,
    offset: i64,
    limit: i64,
}

/// What the player's friends have made, for the game's market screen.
async fn friends_creations(State(app): State<Shared>, h: HeaderMap, Query(q): Query<FriendsMadeQ>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let limit = if q.limit <= 0 { crate::friends::FRIENDS_PAGE } else { q.limit };
    let (list, more) = app.friends_creations(&a, &q.kind, &q.handle, q.offset, limit)?;
    Ok(Json(json!({ "creations": list, "more": more })))
}

async fn friend_code(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let code = app.new_friend_code(&a)?;
    Ok(Json(json!({ "code": code, "pretty": codes::pretty(&code) })))
}

#[derive(Deserialize)]
struct CodeReq {
    code: String,
    /// A younger player's game asked their parent first (or the parent said
    /// it needn't).
    #[serde(default)]
    parent: bool,
}

/// A younger player's new friend is their parent's to say yes to: a game
/// that didn't ask can't add one.
fn parent_said(a: &Account, parent: bool) -> R<()> {
    if a.young && !parent {
        return Err(Fail { status: 403, message: "a parent has to say yes to new friends: update Potluck and try again".into() });
    }
    Ok(())
}

async fn add_friend(State(app): State<Shared>, h: HeaderMap, Json(r): Json<CodeReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    parent_said(&a, r.parent)?;
    Ok(Json(serde_json::to_value(app.add_friend(&a, &r.code)?).unwrap_or_default()))
}

#[derive(Deserialize)]
struct AnswerReq {
    id: i64,
    yes: bool,
    #[serde(default)]
    parent: bool,
}

async fn answer_friend(State(app): State<Shared>, h: HeaderMap, Json(r): Json<AnswerReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    if r.yes {
        parent_said(&a, r.parent)?;
    }
    let friend = app.answer_friend(&a, r.id, r.yes)?;
    Ok(Json(json!({ "friend": friend })))
}

async fn no_to_more(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "answered": app.no_to_more(&a)? })))
}

async fn privacy(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!(app.privacy(&a)?)))
}

async fn set_privacy(State(app): State<Shared>, h: HeaderMap, Json(p): Json<crate::privacy::Privacy>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!(app.set_privacy(&a, &p)?)))
}

#[derive(Deserialize)]
struct HandleReq {
    handle: String,
}

/// What a video creator's game shows: their place in the program, whether
/// they may play incognito and as whom, and what came of their link.
async fn video(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.video_state(&a)?))
}

#[derive(Deserialize)]
struct MaskReq {
    on: bool,
    #[serde(default)]
    new: bool,
}

async fn video_mask(State(app): State<Shared>, h: HeaderMap, Json(r): Json<MaskReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.video_mask(&a, r.on, r.new)?))
}

async fn video_from(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.video_came(&a, &slug)?))
}

/// Who's on and where, this player's party and what they're asked: answers
/// when there's news, or after a while (`live::WAIT`).
async fn live_now(State(app): State<Shared>, h: HeaderMap, Json(r): Json<crate::live::Ask>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.live(&a, &r).await?))
}

async fn live_gone(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.gone(&a)?;
    Ok(Json(json!({})))
}

async fn party(State(app): State<Shared>, h: HeaderMap, Json(r): Json<crate::live::Do>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.party(&a, r).await?))
}

#[derive(Deserialize)]
struct HandleOnReq {
    handle: String,
    on: bool,
}

async fn close_friend(State(app): State<Shared>, h: HeaderMap, Json(r): Json<HandleOnReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.set_close(&a, &r.handle, r.on)?;
    Ok(Json(json!({})))
}

async fn hide_from(State(app): State<Shared>, h: HeaderMap, Json(r): Json<HandleOnReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.set_hidden(&a, &r.handle, r.on)?;
    Ok(Json(json!({})))
}

async fn join_friend(State(app): State<Shared>, h: HeaderMap, Json(r): Json<HandleReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.join_friend(&a, &r.handle)?))
}

async fn let_join(State(app): State<Shared>, h: HeaderMap, Json(r): Json<HandleOnReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.let_join(&a, &r.handle, r.on)?;
    Ok(Json(json!({})))
}

async fn remove_friend(State(app): State<Shared>, h: HeaderMap, Json(r): Json<HandleReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.remove_friend(&a, &r.handle)?;
    Ok(Json(json!({ "removed": true })))
}

async fn block(State(app): State<Shared>, h: HeaderMap, Json(r): Json<HandleReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.block(&a, &r.handle)?;
    Ok(Json(json!({ "blocked": true })))
}

async fn unblock(State(app): State<Shared>, h: HeaderMap, Json(r): Json<HandleReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.unblock(&a, &r.handle)?;
    Ok(Json(json!({ "blocked": false })))
}

// ---------- groups and rights ----------

/// What this player may wear: the groups they're in, their own tag and the
/// house tags.
async fn rights(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(serde_json::to_value(app.rights_of(&a)?).unwrap_or_default()))
}

async fn group(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(serde_json::to_value(app.group_page(&a, &slug)?).unwrap_or_default()))
}

#[derive(Deserialize)]
struct MemberReq {
    handle: String,
    #[serde(default)]
    admin: bool,
}

async fn group_add(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>, Json(r): Json<MemberReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(serde_json::to_value(app.group_add(Some(&a), &slug, &r.handle, r.admin)?).unwrap_or_default()))
}

async fn group_remove(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>, Json(r): Json<HandleReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.group_remove(Some(&a), &slug, &r.handle)?;
    Ok(Json(json!({ "removed": true })))
}

// ---------- players' own tags ----------

/// A signed statement of which tags this player may wear, for a day. The
/// game shows it to the host, which checks it with the market's key.
async fn tagpass(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "pass": app.tag_pass(&a)?, "expires_in": crate::tags::PASS_SECONDS })))
}

/// Every listed tag, signed.
async fn tags_signed(State(app): State<Shared>) -> R<Json<Value>> {
    Ok(Json(json!({ "tags": app.signed_tags()? })))
}

async fn tag_mine(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    use base64::Engine;
    let tag = app.my_tag(&a)?;
    // a listed tag comes with its picture, so the game can draw it
    let png = match tag.as_ref().filter(|t| t.status == "listed") {
        Some(t) => app.tag_picture(&t.id).await.ok().map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
        None => None,
    };
    Ok(Json(json!({ "tag": tag, "png": png })))
}

#[derive(Deserialize)]
struct TagReq {
    name: String,
    /// The PNG, in base64.
    png: String,
}

async fn tag_request(State(app): State<Shared>, h: HeaderMap, Json(r): Json<TagReq>) -> R<Json<Value>> {
    use base64::Engine;
    let a = who(&app, &h).await?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(r.png.trim()).map_err(|_| Fail { status: 400, message: "the picture wasn't sent as base64".into() })?;
    Ok(Json(json!({ "tag": app.request_tag(&a, &r.name, &bytes).await? })))
}

async fn tag_queue(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "tags": app.tag_queue(&a)? })))
}

async fn tag_picture(State(app): State<Shared>, Path(id): Path<String>) -> Response {
    match app.tag_picture(&id).await {
        Ok(b) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "public, max-age=300")], b).into_response(),
        Err(e) => (StatusCode::from_u16(e.status).unwrap_or(StatusCode::NOT_FOUND), e.message).into_response(),
    }
}

#[derive(Deserialize)]
struct TagDecision {
    action: String,
    #[serde(default)]
    why: String,
}

async fn tag_decide(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>, Json(r): Json<TagDecision>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "tag": app.tag_decide(&a, &id, &r.action, &r.why)? })))
}

// ---------- worlds shared from home ----------

async fn worlds(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let list: Vec<Value> = app
        .open_worlds(&a)?
        .into_iter()
        .map(|w| {
            let mut v = serde_json::to_value(&w).unwrap_or_default();
            v["pretty"] = json!(crate::worlds::pretty(&w.code));
            v
        })
        .collect();
    Ok(Json(json!({ "worlds": list })))
}

async fn share_world(State(app): State<Shared>, h: HeaderMap, Json(b): Json<crate::worlds::Beat>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(app.share_world(&a, b)?))
}

async fn stop_world(State(app): State<Shared>, h: HeaderMap, Json(r): Json<CodeReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.stop_world(&a, &r.code)?;
    Ok(Json(json!({ "stopped": true })))
}

#[derive(Deserialize)]
struct JoinReq {
    code: String,
    peer: String,
}

async fn join_world(State(app): State<Shared>, h: HeaderMap, Json(r): Json<JoinReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let way = app.join_world(&a, &r.code, &r.peer)?;
    Ok(Json(serde_json::to_value(way).unwrap_or_default()))
}

#[derive(Deserialize)]
struct InviteFriendReq {
    code: String,
    handle: String,
}

async fn invite_friend(State(app): State<Shared>, h: HeaderMap, Json(r): Json<InviteFriendReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let name = app.invite(&a, &r.code, &r.handle)?;
    Ok(Json(json!({ "invited": name })))
}

/// iroh-relay's access check (`access.http` in its config): a key it may
/// carry gets `true`, as plain text, and anything else doesn't.
async fn relay_allow(State(app): State<Shared>, h: HeaderMap) -> Response {
    let token = bearer(&h).unwrap_or_default();
    let ok = !app.cfg.relay_token.is_empty() && codes::same_secret(&token, &app.cfg.relay_token);
    let key = h.get("x-iroh-endpoint-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let allowed = ok && app.relay_allows(&key).unwrap_or(false);
    (StatusCode::OK, if allowed { "true" } else { "false" }).into_response()
}

// ---------- pieces ----------

/// Who is asking, when they say: the library can be browsed signed out.
async fn maybe(app: &App, h: &HeaderMap) -> Option<Account> {
    bearer(h)?;
    who(app, h).await.ok()
}

#[derive(Deserialize)]
struct PiecesQuery {
    #[serde(default)]
    slot: String,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    mine: bool,
    #[serde(default)]
    page: i64,
}

async fn pieces_list(State(app): State<Shared>, h: HeaderMap, Query(q): Query<PiecesQuery>) -> R<Json<Value>> {
    let me = maybe(&app, &h).await;
    let kid = young(&h).or(me.as_ref().map(|m| m.young)).unwrap_or(false);
    let query = crate::pieces::Query { slot: Some(q.slot).filter(|s| !s.is_empty()), sort: q.sort, q: q.q, mine: q.mine, page: q.page };
    let pieces = app.piece_list(me.as_ref(), kid, &query)?;
    Ok(Json(json!({ "pieces": pieces })))
}

#[derive(Deserialize)]
struct FileReq {
    file: String,
}

/// The piece's file as text (its hash is of exactly these bytes); the
/// answer says where it stands.
async fn pieces_share(State(app): State<Shared>, h: HeaderMap, Json(r): Json<FileReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    let p = app.share_piece(&a, r.file.as_bytes()).await?;
    Ok(Json(json!({ "piece": p })))
}

async fn pieces_queue(State(app): State<Shared>, h: HeaderMap) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "pieces": app.piece_queue(&a)? })))
}

async fn piece_file(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>) -> R<Response> {
    if !is_hash(&id) {
        return Err(Fail { status: 404, message: "no piece has that id".into() });
    }
    let me = maybe(&app, &h).await;
    let kid = young(&h).or(me.as_ref().map(|m| m.young)).unwrap_or(false);
    let bytes = app.piece_file(me.as_ref(), kid, &id).await?;
    // the game reads JSON answers, so the file comes as text inside one
    Ok(Json(json!({ "file": String::from_utf8_lossy(&bytes) })).into_response())
}

async fn piece_star(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>, Json(r): Json<StarReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "stars": app.piece_star(&a, &id, r.on)? })))
}

async fn piece_report(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>, Json(r): Json<ReportReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    app.piece_report(&a, &id, &r.reason, &r.note)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct DecideReq {
    action: String,
    #[serde(default)]
    why: String,
}

async fn piece_decide(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>, Json(r): Json<DecideReq>) -> R<Json<Value>> {
    let a = who(&app, &h).await?;
    Ok(Json(json!({ "piece": app.piece_decide(&a, &id, &r.action, &r.why)? })))
}

#[cfg(test)]
mod feedback_tests {
    use super::with_log;

    #[test]
    fn feedback_keeps_the_words_and_the_end_of_the_log_under_the_limit() {
        assert_eq!(with_log(" It froze. ", "", 5000), "It froze.");
        let log: String = (0..2000).map(|i| format!("line {i}\n")).collect();
        let body = with_log("It froze.", &log, 5000);
        assert!(body.starts_with("It froze.\n\nThe game's last log lines:\n```\n"));
        assert!(body.ends_with("line 1999\n```"), "the end of the log is kept");
        assert!(body.chars().count() <= 5000);
        // no room: the words alone
        assert_eq!(with_log(&"x".repeat(4990), &log, 5000), "x".repeat(4990));
        // a log can't close the block early
        assert!(!with_log("a", "```oops```", 5000)[4..].contains("```oops"));
    }
}
