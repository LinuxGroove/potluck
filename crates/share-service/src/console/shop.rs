//! The console's page for what games offer (`shop.rs`), for admins: taking
//! something back for a player, stopping a game's offers, and the log.

use axum::extract::{Form, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use maud::html;
use serde::Deserialize;

use super::{oops, staff, utc};
use crate::api::Shared;
use crate::fleet::Role;
use crate::web::{layout, same_site};

#[derive(Deserialize, Default)]
pub(super) struct View {
    #[serde(default)]
    who: String,
}

pub(super) async fn page(State(app): State<Shared>, h: HeaderMap, Query(v): Query<View>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let (log, stops) = match (app.shop_log(&v.who), app.stops()) {
        (Ok(l), Ok(s)) => (l, s),
        (Err(e), _) | (_, Err(e)) => return oops(&app, &s.page, e),
    };
    let body = html! {
        (super::head())
        div.fleet {
            h1 { "Things games offer" }
            p.note { "Passes and items players have for good in a game. Everything is free for now." }
            h2 { "Take something back" }
            p.note { "When a player asks, or got it by mistake. They can get it again." }
            form.act method="post" action="/fleet/shop/back" {
                input type="text" name="handle" required placeholder="@player" aria-label="The player";
                input type="text" name="code" required placeholder="The game's code" aria-label="The game's code";
                input type="text" name="product" required placeholder="Its name in potluck.toml" aria-label="The product";
                input type="text" name="why" required placeholder="Why" aria-label="Why";
                button.btn type="submit" { "Take it back" }
            }
            h2 { "Stop a game's offers" }
            p.note { "Nobody gets anything new in it, and its maker sees why. What players have stays theirs." }
            form.act method="post" action="/fleet/shop/stop" {
                input type="text" name="code" required placeholder="The game's code" aria-label="The game's code";
                input type="text" name="why" required placeholder="Why, for its maker" aria-label="Why, for its maker";
                button.btn type="submit" name="on" value="1" { "Stop them" }
            }
            @for t in &stops {
                div.tile style="margin:12px 0;max-width:46em" {
                    p { b { (t.name) } " " code { (t.code) } " · " (utc(t.at)) " by " (t.by) ": " (t.why) }
                    form.act method="post" action="/fleet/shop/stop" {
                        input type="hidden" name="code" value=(t.code);
                        button.btn type="submit" name="on" value="0" { "Let it offer again" }
                    }
                }
            }
            h2 { @if v.who.is_empty() { "What happened" } @else { "What happened with @" (v.who.trim_start_matches('@')) } }
            form.act method="get" action="/fleet/shop" {
                input type="text" name="who" value=(v.who) placeholder="Only this player" aria-label="Only this player";
                button.btn type="submit" { "Look" }
            }
            @if log.is_empty() { p { "Nothing." } } @else {
                table {
                    tr { th { "When" } th { "What" } th { "Who" } th { "Game" } th { "Thing" } th { "By" } th { "Why" } }
                    @for l in &log {
                        tr {
                            td { (utc(l.at)) }
                            td { @match l.what.as_str() { "got" => "got", "back" => "taken back", "stop" => "stopped", _ => "started again" } }
                            td { @if !l.who.is_empty() { "@" (l.who) } }
                            td { (l.code) } td { (l.product) } td { (l.by) } td { (l.why) }
                        }
                    }
                }
            }
        }
    };
    layout(&app, &s.page, "Things games offer", "", body).into_response()
}

#[derive(Deserialize)]
pub(super) struct Back {
    handle: String,
    code: String,
    product: String,
    why: String,
}

pub(super) async fn back(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Back>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match app.take_back(&s.name, &f.handle, &f.code, f.product.trim(), &f.why) {
        Ok(()) => {
            let _ = s.fleet.audit(&s.name, "took something back", &format!("{} from {} in {}: {}", f.product, f.handle, f.code, f.why)).await;
            Redirect::to("/fleet/shop").into_response()
        }
        Err(e) => oops(&app, &s.page, e),
    }
}

#[derive(Deserialize)]
pub(super) struct Stop {
    code: String,
    #[serde(default)]
    why: String,
    on: String,
}

pub(super) async fn stop(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Stop>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let on = f.on == "1";
    match app.stop_offers(&s.name, &f.code, on, &f.why) {
        Ok(()) => {
            let _ = s.fleet.audit(&s.name, if on { "stopped a game's offers" } else { "let a game offer again" }, &format!("{} {}", f.code, f.why)).await;
            Redirect::to("/fleet/shop").into_response()
        }
        Err(e) => oops(&app, &s.page, e),
    }
}
