//! The game catalog in the console: define a mini game like a world but with
//! only the settings a game has, then deploy it to a node as a separate step,
//! now or at a time. Defining changes nothing that runs; deploying asks a node
//! to make the game's copies, closed until the plan opens them
//! (docs/minigame-schedule.md).

use axum::extract::{Form, Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use maud::{html, Markup};
use std::collections::HashMap;

use super::worlds::nodes;
use super::{ask, local, oops, staff, Plan};
use crate::api::Shared;
use crate::fleet::Role;
use crate::games::{form_of, table_of, BASE_GAMES};
use crate::schedule::parse_local;
use crate::web::{error_page, layout, same_site};

pub async fn page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let s = match staff(&app, &h, Role::Viewer).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let data = async {
        let f = &s.fleet;
        Ok::<_, crate::market::Fail>((f.defs().await?, f.games().await?, f.deploys().await?, f.game_modes().await?))
    }
    .await;
    let (defs, games, deploys, modes) = match data {
        Ok(d) => d,
        Err(e) => return oops(&app, &s.page, e),
    };
    let list = nodes(&s).await.unwrap_or_default();
    let admin = s.role >= Role::Admin;
    let body = html! {
        (super::head())
        div.fleet {
            p { a href="/fleet" { "Fleet" } " / " a href="/fleet/schedule" { "Mini game schedule" } }
            h1 { "Mini games" }
            p.note { "A game is defined once here, then deployed to a node as a separate step, now or at a time. A deployed game stays closed until the schedule opens it or you switch it to always on." }
            @if admin { p { a.btn href="/fleet/games/new" { "Define a game" } } }
            @if defs.is_empty() { p { "No games are defined yet." } } @else {
                table {
                    tr { th { "Game" } th { "Plays" } th { "Copies" } th { "Where" } th { "Open" } th { "" } }
                    @for (id, version, name, t) in &defs {
                        @let f = form_of(t);
                        @let members = games.get(id).map(|g| g.members.len()).unwrap_or(0);
                        @let node = games.get(id).and_then(|_| None::<String>);
                        tr {
                            td { (name) " " span.note { (id) " v" (version) } }
                            td { @if !f["base_game"].is_empty() { "base game " (f["base_game"]) } @else { "market " code { (f["code"]) } } }
                            td { (f["copies"]) " (" (f["warm"]) " warm)" }
                            td { @if members == 0 { span.note { "not deployed" } } @else { (members) " running" (node.unwrap_or_default()) } }
                            td { @match modes.get(id).map(|m| m.0.as_str()) { Some("schedule") => "by the plan", Some("off") => "kept off", Some(_) => "always", None => "always, once deployed" } }
                            td { @if admin { a href={ "/fleet/games/" (id) "/edit" } { "Edit" } } }
                        }
                    }
                }
            }
            @if admin && !defs.is_empty() {
                h2 { "Deploy a game" }
                form.act method="post" action="/fleet/games/deploy" {
                    input.tz type="hidden" name="tz" value="0";
                    p { label { "Game " select name="game" required { @for (id, _, name, _) in &defs { option value=(id) { (name) } } } } " "
                        label { "To node " select name="node" required { @for n in &list { option value=(n.name) disabled[!n.up] { (n.name) @if !n.up { " (down)" } } } } } }
                    p { label { "When (empty: now) " input type="datetime-local" name="at"; } }
                    button.btn type="submit" { "Preview" }
                }
                p.note { "A deploy at a time also shows on the " a href="/fleet/schedule" { "schedule" } ". Times are read in your time zone (" span.tzname { "UTC" } ")." }
                script { (maud::PreEscaped("document.querySelectorAll('input.tz').forEach(function(i){i.value=new Date().getTimezoneOffset()});var z=document.querySelector('.tzname');if(z)z.textContent=Intl.DateTimeFormat().resolvedOptions().timeZone;")) }
            }
            h2 { "Deploys" }
            @if deploys.is_empty() { p.note { "Nothing deployed or planned." } } @else { (deploy_table(&deploys, admin)) }
        }
    };
    layout(&app, &s.page, "Mini games", "", body).into_response()
}

/// Planned and past deploys, with a Remove for the planned ones.
pub fn deploy_table(deploys: &[crate::games::Deploy], admin: bool) -> Markup {
    html! {
        table {
            @for d in deploys {
                tr {
                    td { (d.game) " v" (d.version) " → " (d.node) }
                    td { @if d.state == "planned" { "at " (local(d.at)) } @else { (local(d.at)) } }
                    td { @match d.state.as_str() { "planned" => "planned", "asked" => "asked of the node", "done" => "made", _ => "didn't happen" } @if !d.note.is_empty() { span.note { " " (d.note) } } }
                    td {
                        @if admin && d.state == "planned" {
                            form.act method="post" action="/fleet/plan" {
                                input type="hidden" name="what" value="deploy-cancel";
                                input type="hidden" name="id" value=(d.id);
                                button.btn type="submit" { "Remove" }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn field(label: &str, name: &str, value: &str, extra: Markup) -> Markup {
    html! { label.field { span { (label) } input type="text" name=(name) value=(value); (extra) } }
}

fn fields(f: &HashMap<String, String>, fixed_id: bool) -> Markup {
    let v = |k: &str| f.get(k).cloned().unwrap_or_default();
    html! {
        label.field { span { "Id (lowercase letters, digits and dashes; it can't be changed)" } input type="text" name="id" maxlength="24" pattern="[a-z0-9\\-]+" autocapitalize="none" value=(v("id")) readonly[fixed_id] required; }
        label.field { span { "Name players see" } input type="text" name="name" maxlength="40" value=(v("name")) required; }
        label.field { span { "About (a line for the list)" } input type="text" name="about" maxlength="200" value=(v("about")); }
        h2 { "What it plays" }
        p.note { "A base game of the game's own (" (BASE_GAMES.join(", ")) "), or a creation from the market. Fill in one." }
        label.field { span { "Base game" } input type="text" name="base_game" list="base-games" autocapitalize="none" value=(v("base_game")); }
        datalist id="base-games" { @for g in BASE_GAMES { option value=(g); } }
        (field("Market code (CODE, or CODE@3 to hold a version)", "code", &v("code"), html! {}))
        h2 { "Copies and players" }
        div.grid {
            label.field { span { "Copies (rounds at once)" } input type="number" name="copies" min="1" max="16" placeholder="3" value=(v("copies")); }
            label.field { span { "Warm copies (kept awake)" } input type="number" name="warm" min="0" max="16" placeholder="1" value=(v("warm")); }
            label.field { span { "Fewest players to start (base games)" } input type="number" name="min" min="1" max="200" value=(v("min")); }
            label.field { span { "Most players in a round (base games)" } input type="number" name="max" min="1" max="200" value=(v("max")); }
            label.field { span { "Most players in a copy" } input type="number" name="max_players" min="1" max="200" placeholder="Node's own" value=(v("max_players")); }
            label.field { span { "Sleep when empty for (0: never)" } input type="text" name="sleep_after" placeholder="10m" pattern="[0-9]+[smh]?" value=(v("sleep_after")); }
        }
        h2 { "The world it plays in" }
        div.grid {
            label.field { span { "Land" } select name="land" { @for (k, l) in [("", "The game's own"), ("void", "None (void)"), ("world", "The usual island")] { option value=(k) selected[v("land") == k] { (l) } } } }
            label.field { span { "Time held (day, noon, night...)" } input type="text" name="time" maxlength="20" placeholder="The game's own" value=(v("time")); }
            label.field { span { "For all ages" } select name="all_ages" { @for (k, l) in [("", "Node's own"), ("yes", "Yes"), ("no", "No")] { option value=(k) selected[v("all_ages") == k] { (l) } } } }
            label.field { span { "Place in the Lobby (lower is nearer the middle)" } input type="number" name="order" min="-1000" max="1000" value=(v("order")); }
            label.field { span { "Color (#rrggbb)" } input type="text" name="color" maxlength="7" placeholder="#ff8800" value=(v("color")); }
        }
        h2 { "Knobs" }
        label.field { span { "More knobs, one a line: creation.knob = value" } textarea name="knobs" rows="4" placeholder="bedwars.lit = true" { (v("knobs")) } }
    }
}

pub async fn new_page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let start: HashMap<String, String> = [("copies", "3"), ("warm", "1"), ("all_ages", "no")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    sheet(&app, &s, "Define a game", &start, false)
}

pub async fn edit_page(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match s.fleet.def(&id).await {
        Ok(Some((_, t))) => sheet(&app, &s, "Change a game", &form_of(&t), true),
        Ok(None) => error_page(&app, &s.page, 404, "No game is defined by that id."),
        Err(e) => oops(&app, &s.page, e),
    }
}

fn sheet(app: &crate::market::App, s: &super::Staff, title: &str, f: &HashMap<String, String>, edit: bool) -> Response {
    let body = html! {
        (super::head())
        div.fleet {
            p { a href="/fleet" { "Fleet" } " / " a href="/fleet/games" { "Mini games" } }
            h1 { (title) }
            @if edit { p.note { "Saving makes a new version. Copies that run now keep the version they were made from; the next deploy uses this one." } }
            form.sheet method="post" action="/fleet/games/save" {
                (fields(f, edit))
                button.btn type="submit" { "Save…" }
            }
        }
    };
    layout(app, &s.page, title, "", body).into_response()
}

pub async fn save(State(app): State<Shared>, h: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let t = match table_of(&form) {
        Ok(t) => t,
        Err(e) => return error_page(&app, &s.page, 400, &e),
    };
    let id = t.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string();
    let p = Plan { what: "game-save".into(), world: id, settings: t.to_string(), ..Default::default() };
    ask(&app, &s, p).await
}

pub async fn deploy(State(app): State<Shared>, h: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let get = |k: &str| form.get(k).map(|v| v.trim()).unwrap_or("").to_string();
    let tz: i64 = get("tz").parse().unwrap_or(0);
    let at = match get("at").as_str() {
        "" => 0,
        v => match parse_local(v, tz) {
            Some(t) => t,
            None => return error_page(&app, &s.page, 400, "Give the time as a date and a time."),
        },
    };
    let p = Plan { what: "game-deploy".into(), world: get("game"), to: get("node"), at, ..Default::default() };
    ask(&app, &s, p).await
}
