//! A player's page of what games keep for them (`/me/saves`).

use axum::extract::{Form, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use maud::html;
use serde::Deserialize;

use crate::api::Shared;
use crate::web::{error_page, layout, need_me, page, same_site};

pub fn routes() -> Router<Shared> {
    Router::new().route("/me/saves", get(mine).post(change))
}

fn size(bytes: usize) -> String {
    if bytes < 1024 {
        "under 1 KB".into()
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

async fn mine(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let list = match app.my_saves(&me) {
        Ok(l) => l,
        Err(e) => return error_page(&app, &p, e.status, &e.message),
    };
    let day = |t: i64| crate::console::utc(t).chars().take(10).collect::<String>();
    let body = html! {
        h1 { "Your progress in games" }
        p { "What games keep for you on Potluck's servers. A world someone hosts on their own computer keeps its own, which isn't here." }
        @if list.is_empty() { p.sub { "No game keeps anything for you yet." } }
        @for k in &list {
            div.box style="max-width:640px" {
                h4 { (k.name) }
                p.sub { (size(k.bytes)) ", last kept " (day(k.updated)) }
                div.acts {
                    @if k.older_at > 0 {
                        form.inline method="post" action="/me/saves" {
                            input type="hidden" name="game" value=(k.game);
                            input type="hidden" name="what" value="back";
                            button.btn type="submit" { "Go back to " (day(k.older_at)) ", before its update" }
                        }
                    }
                    details {
                        summary { "Start over" }
                        p.sub { "This throws away your progress in " (k.name) ". It can't be undone." }
                        form.inline method="post" action="/me/saves" {
                            input type="hidden" name="game" value=(k.game);
                            input type="hidden" name="what" value="over";
                            button.btn type="submit" { "Throw it away" }
                        }
                    }
                }
            }
        }
    };
    layout(&app, &p, "Your progress in games", "", body).into_response()
}

#[derive(Deserialize)]
struct Change {
    game: String,
    what: String,
}

async fn change(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Change>) -> Response {
    let p = page(&app, &h);
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.change_save(&me, &f.game, f.what == "back") {
        Ok(()) => Redirect::to("/me/saves").into_response(),
        Err(e) => error_page(&app, &p, e.status, &e.message),
    }
}
