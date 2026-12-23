//! The shop on the web (`shop.rs`): what a player has (`/me/things`), what a
//! creation offers on its page, and the creator terms.

use axum::extract::{Form, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use maud::{html, Markup};
use serde::Deserialize;

use crate::api::Shared;
use crate::db::Creation;
use crate::market::App;
use crate::web::{error_page, layout, need_me, page, same_site};

pub fn routes() -> Router<Shared> {
    Router::new().route("/me/things", get(mine).post(back)).route("/creator-terms", get(terms))
}

async fn mine(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let list = match app.my_things(&me) {
        Ok(l) => l,
        Err(e) => return error_page(&app, &p, e.status, &e.message),
    };
    let day = |t: i64| crate::console::utc(t).chars().take(10).collect::<String>();
    let body = html! {
        h1 { "Things you have" }
        p { "What you've got in games: passes that open more of one, and things to wear or use in it. They're yours on every device you play on, and all of them are free." }
        @if list.is_empty() { p.sub { "Nothing yet." } }
        @for t in &list {
            div.box style="max-width:640px" {
                h4 { (t.name) }
                p.sub { "in " a href={ "/c/" (t.code) } { (t.game) } ", since " (day(t.at)) @if t.parent { ", with a parent's OK" } @if t.source == "test" { ", for testing" } }
                form.inline method="post" action="/me/things" {
                    input type="hidden" name="code" value=(t.code);
                    input type="hidden" name="product" value=(t.product);
                    button.btn type="submit" { "Give it back" }
                }
            }
        }
    };
    layout(&app, &p, "Things you have", "", body).into_response()
}

#[derive(Deserialize)]
struct Back {
    code: String,
    product: String,
}

async fn back(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Back>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match app.take_back(&me.handle, &me.handle, &f.code, &f.product, "gave it back") {
        Ok(()) => Redirect::to("/me/things").into_response(),
        Err(e) => error_page(&app, &p, e.status, &e.message),
    }
}

/// What a creation offers, for its page. Its maker also sees how many have
/// each, whether staff stopped it, and whether it could cost money one day.
pub(crate) fn offers(app: &App, c: &Creation, toml: &crate::checks::Toml, mine: bool, parent_license: Option<&str>) -> Markup {
    if toml.products.is_empty() {
        return html! {};
    }
    let (have, stopped) = app.offers_said(c).unwrap_or_default();
    html! {
        div.box {
            h4 { "To have in it" }
            ul {
                @for (id, p) in &toml.products {
                    li {
                        b { (p.name) } span.sub { " · " (potluck_catalog::products::kind(&p.kind).unwrap_or("")) " · free" }
                        br;
                        (p.about)
                        @if mine { span.sub { " · " (have.iter().find(|h| h.0 == *id).map_or(0, |h| h.1)) " have it" } }
                    }
                }
            }
            @if let Some(why) = stopped.filter(|_| mine) { p { b { "Staff stopped new ones: " } (why) } }
            @if mine {
                p.sub {
                    "Everything on Potluck is free for now. "
                    @match crate::shop::could_sell(&toml.license, parent_license) {
                        Ok(()) => "If things can cost money one day, this creation's license allows it.",
                        Err(why) => { "These would stay free if things can cost money one day: " (why) "." }
                    }
                    " " a href="/creator-terms" { "Creator terms (a draft)" }
                }
            }
        }
    }
}

const TERMS: &str = include_str!("../../../docs/creator-terms.md");

/// The draft, from the one file that holds it: headings, lists and lines.
async fn terms(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let body = html! {
        @for part in TERMS.split("\n\n").map(str::trim).filter(|t| !t.is_empty()) {
            @if let Some(t) = part.strip_prefix("## ") { h2 { (t) } }
            @else if let Some(t) = part.strip_prefix("# ") { h1 { (t) } }
            @else if part.starts_with("* ") { ul { @for l in part.lines() { li { (l.trim_start_matches("* ")) } } } }
            @else { p { (part) } }
        }
    };
    layout(&app, &p, "Creator terms", "", body).into_response()
}
