//! Finding market creations for a world: a search over what's listed,
//! showing each one's code and newest version as `CODE@3`, ready to paste
//! into a world's creations list, and whether the market checked it for
//! all ages (an all-ages world only runs those).

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use maud::{html, PreEscaped};
use std::collections::HashMap;

use super::{staff, STYLE};
use crate::api::Shared;
use crate::db;
use crate::fleet::Role;
use crate::web::{error_page, layout};

pub(super) async fn page(State(app): State<Shared>, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let text = q.get("q").map(|t| t.trim().to_string()).unwrap_or_default();
    let all_ages = q.get("ages").map(|a| a == "all").unwrap_or(false);
    let list = {
        let db = app.db();
        let fts = db::search_query(&text);
        let ages = if all_ages { "AND EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.n = c.latest AND v.all_ages = 1)" } else { "" };
        let r = if !fts.is_empty() {
            db::creations_where(&db, &format!("JOIN search s ON s.code = c.code WHERE c.listing = 'listed' AND s.doc @@ to_tsquery('simple', ?1) {ages} ORDER BY ts_rank(s.doc, to_tsquery('simple', ?1)) DESC LIMIT 40"), &[&fts])
        } else {
            db::creations_where(&db, &format!("WHERE c.listing = 'listed' {ages} ORDER BY c.stars DESC, c.updated DESC LIMIT 40"), &[])
        };
        match r {
            Ok(l) => l,
            Err(e) => return error_page(&app, &s.page, 500, &e.to_string()),
        }
    };
    let body = html! {
        style { (PreEscaped(STYLE)) }
        div.fleet {
            p { a href="/fleet/new" { "New world" } " / Creations on the market" }
            h1 { "Find creations" }
            p.note { "Copy a code into a world's creations list. Add the version after an @ to hold the world to it, as official worlds should (CODE@3): then a maker's later update can't change it." }
            form method="get" action="/fleet/creations" {
                label.field { span { "Search" } input type="search" name="q" value=(text); }
                label.field { span { "Only creations checked for all ages" } select name="ages" { option value="" selected[!all_ages] { "Any" } option value="all" selected[all_ages] { "Checked for all ages" } } }
                button.btn type="submit" { "Search" }
            }
            @if list.is_empty() { p { "Nothing listed matches." } } @else {
                table {
                    tr { th { "Name" } th { "Kind" } th { "By" } th { "Stars" } th { "All ages" } th { "Code to use" } }
                    @for c in &list {
                        tr {
                            td { a href={ "/c/" (c.code) } target="_blank" { (c.name) } }
                            td { (c.kind) }
                            td { (c.maker) }
                            td { (c.stars) }
                            td { @if c.all_ages { "yes" } @else { "not checked" } }
                            td { code { (c.code) "@" (c.latest) } }
                        }
                    }
                }
            }
        }
    };
    layout(&app, &s.page, "Find creations", "", body).into_response()
}
