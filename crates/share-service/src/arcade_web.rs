//! A maker's page for their game in the Arcade (`/c/CODE/arcade`): what they
//! agree to, where it stands, offering it and taking it out.

use axum::extract::{Form, Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use maud::html;
use serde::Deserialize;

use crate::api::Shared;
use crate::arcade::{TERMS, TERMS_SAY};
use crate::codes;
use crate::db;
use crate::web::{error_page, fail_page, layout, need_me, page, same_site};

pub fn routes() -> Router<Shared> {
    Router::new().route("/c/{code}/arcade", get(show).post(change))
}

async fn show(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let code = codes::clean(&code);
    let c = {
        let db = app.db();
        db::creation_by_code(&db, &code).ok().flatten()
    };
    let Some(c) = c.filter(|c| c.owner == me.user_id) else { return error_page(&app, &p, 404, "None of your games has that code.") };
    let v = match app.arcade_of(&code).await {
        Ok(v) => v,
        Err(e) => return fail_page(&app, &p, e),
    };
    let state = v["state"].as_str().unwrap_or("");
    let body = html! {
        p.sub { a href={ "/c/" (c.code) } { "Back to " (c.name) } }
        h1 { (c.name) " in the Arcade" }
        p { "The Arcade is players' games on LinuxGroove's own servers. Anyone can press Play and be in a round, and it costs you nothing." }
        @if let Some(w) = v["words"].as_str().filter(|w| !w.is_empty()) {
            div.note.ok[state == "open"] { (w) }
        }
        @if matches!(state, "offer" | "paused" | "failed") {
            div.box style="max-width:640px" {
                h4 { "What you agree to" }
                ul { @for l in TERMS_SAY { li { (l) } } }
                form.inline method="post" {
                    input type="hidden" name="terms" value=(TERMS);
                    button.btn.pri type="submit" name="on" value="1" { "I agree. Offer it to the Arcade" }
                }
            }
        }
        @if matches!(state, "open" | "asked" | "trying" | "failed") {
            form.inline method="post" { button.btn type="submit" name="on" value="0" { "Take it out" } }
            p.sub { "Rounds being played finish first. Its page, code and favorites stay as they are." }
        }
    };
    layout(&app, &p, &format!("{} in the Arcade", c.name), "", body).into_response()
}

#[derive(Deserialize)]
struct Change {
    on: String,
    #[serde(default)]
    terms: i32,
}

async fn change(State(app): State<Shared>, h: HeaderMap, Path(code): Path<String>, Form(f): Form<Change>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.arcade_offer(&me, &code, f.on == "1", f.terms).await {
        Ok(_) => Redirect::to(&format!("/c/{}/arcade", codes::clean(&code))).into_response(),
        Err(e) => fail_page(&app, &p, e),
    }
}
