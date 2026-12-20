//! The console's mini game schedule page (docs/minigame-schedule.md): which
//! games follow the plan, what's open now and next, and forms for a slot
//! (one game from a time) and a rotation. Adding or removing an entry is a
//! plan like any other, so the preview says which games would close or open
//! right now before anyone says yes.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use maud::{html, Markup};
use serde::Deserialize;

use super::{ask, local, oops, staff, utc, Plan};
use crate::api::Shared;
use crate::db::now;
use crate::fleet::Role;
use crate::schedule::{live_at, parse_local, upcoming, Entry, Kind};
use crate::web::{layout, same_site};

pub async fn page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let s = match staff(&app, &h, Role::Viewer).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let body = async {
        let f = &s.fleet;
        let t = now();
        let (entries, games, modes, cap) = (f.entries().await?, f.games().await?, f.game_modes().await?, f.max_live().await?);
        let (defs, deploys) = (f.defs().await?, f.deploys().await?);
        Ok::<_, crate::market::Fail>((t, entries, games, modes, cap, defs, deploys))
    }
    .await;
    let (t, entries, games, modes, cap, defs, deploys) = match body {
        Ok(b) => b,
        Err(e) => return oops(&app, &s.page, e),
    };
    let nodes = super::worlds::nodes(&s).await.unwrap_or_default();
    let name = |g: &str| games.get(g).map(|g| g.name.clone()).unwrap_or_else(|| g.to_string());
    let live = live_at(&entries, t, cap);
    let admin = s.role >= Role::Admin;
    let coming = upcoming(&entries, t, t + 14 * 86400);
    let body = html! {
        (super::head())
        div.fleet {
            h1 { "Mini game schedule" }
            p.note { a href="/fleet" { "Fleet" } " · times are shown in your time zone; the plan itself is in UTC. The public schedule is at " code { "/api/public/schedule" } "." }
            h2 { "Games" }
            @if games.is_empty() { p.note { "The fleet has no mini games yet." } }
            table {
                tr { th { "Game" } th { "Copies" } th { "Follows" } th { "Now" } th { "" } }
                @for g in games.values() {
                    @let mode = modes.get(&g.game).map(|m| m.0.as_str()).unwrap_or("always");
                    tr {
                        td { (g.name) " " span.note { (g.game) } }
                        td { (g.members.len()) @if g.members.iter().any(|m| m.draining) { " · closing" } }
                        td { @match mode { "schedule" => "the plan", "off" => "nothing (kept off)", _ => "nothing (always on)" } }
                        td { @if modes.get(&g.game).is_some_and(|m| m.1 == "off") { span.st-asleep { "closed" } } @else if live.iter().any(|(l, _)| *l == g.game) { span.st-open { "open by the plan" } } @else { "open" } }
                        td {
                            @if admin {
                                @for (m, label) in [("schedule", "Follow the plan"), ("off", "Keep off"), ("always", "Always on")] {
                                    @if m != mode {
                                        form.act method="post" action="/fleet/plan" {
                                            input type="hidden" name="what" value="game-mode";
                                            input type="hidden" name="world" value=(g.game);
                                            input type="hidden" name="text" value=(m);
                                            button.btn type="submit" { (label) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            h2 { "Open by the plan now" }
            @if live.is_empty() { p.note { "Nothing. Games that follow the plan are closed until an entry opens them." } }
            ul { @for (g, id) in &live { li { (name(g)) " " span.note { "entry " (id) } } } }
            @if admin {
                form.act method="post" action="/fleet/plan" {
                    input type="hidden" name="what" value="live-cap";
                    "At most " input type="number" name="minutes" min="1" max="20" value=(cap) style="width:4em" required;
                    " games open at once " button.btn type="submit" { "Set" }
                }
            }
            h2 { "Entries" }
            @if entries.is_empty() { p.note { "Nothing planned." } }
            table {
                @for e in &entries {
                    tr {
                        td { @if e.kind == Kind::Rotation { "Rotation" } @else { "Slot" } @if e.mystery { " · mystery" } }
                        td { (e.games.iter().map(|g| name(g)).collect::<Vec<_>>().join(", ")) @if e.kind == Kind::Rotation { span.note { " " (e.live) " at a time, every " (e.every / 3600) " h" } } }
                        td { (local(e.starts)) @if e.ends != 0 { " to " (local(e.ends)) } @else { " on" } }
                        td { (e.title) @if !e.hint.is_empty() { span.note { " hint: " (e.hint) } } }
                        td {
                            @if admin {
                                form.act method="post" action="/fleet/plan" {
                                    input type="hidden" name="what" value="schedule-cancel";
                                    input type="hidden" name="id" value=(e.id);
                                    button.btn type="submit" { "Remove" }
                                }
                            }
                        }
                    }
                }
            }
            h2 { "Coming up" }
            @if coming.is_empty() { p.note { "Nothing opens in the next two weeks." } }
            table {
                @for c in coming.iter().take(40) {
                    tr {
                        td { (local(c.starts)) }
                        td { (name(&c.game)) @if entries.iter().any(|e| e.id == c.entry && e.mystery) { span.note { " (public sees ???)" } } }
                        td { @if let Some(e) = c.ends { "until " (local(e)) } @else { "no end" } }
                    }
                }
            }
            h2 { "Deploys" }
            p.note { "Putting a defined game on a node is a step of its own (" a href="/fleet/games" { "Mini games" } "). Planned here, it happens at its time; the game stays closed until an entry above opens it." }
            @let planned: Vec<_> = deploys.iter().filter(|d| d.state == "planned").cloned().collect();
            @if planned.is_empty() { p.note { "No deploys planned." } } @else { (super::games::deploy_table(&planned, admin)) }
            @if admin { (forms(&games, t)) }
            @if admin && !defs.is_empty() { (deploy_form(&defs, &nodes)) }
        }
    };
    layout(&app, &s.page, "Mini game schedule", "", body).into_response()
}

/// Deploys a defined game to a node at a time (the same form as the Mini
/// games page has, so a launch can be planned beside its opening).
fn deploy_form(defs: &[(String, i32, String, toml::Table)], nodes: &[super::worlds::NodeChoice]) -> Markup {
    html! {
        h2 { "Deploy a game at a time" }
        form.act method="post" action="/fleet/games/deploy" {
            input.tz type="hidden" name="tz" value="0";
            p { label { "Game " select name="game" required { @for (id, _, name, _) in defs { option value=(id) { (name) } } } } " "
                label { "To node " select name="node" required { @for n in nodes { option value=(n.name) disabled[!n.up] { (n.name) @if !n.up { " (down)" } } } } } }
            p { label { "When " input type="datetime-local" name="at" required; } }
            button.btn type="submit" { "Preview" }
        }
    }
}

/// Both forms. The browser's offset goes along as `tz`, so a time typed in
/// the viewer's own zone is read right even when scripts are off.
fn forms(games: &std::collections::BTreeMap<String, crate::schedule::Game>, t: i64) -> Markup {
    let default = utc(t + 3600)[..10].to_string();
    html! {
        h2 { "Open a game at a time" }
        form.act method="post" action="/fleet/schedule/add" {
            input type="hidden" name="kind" value="slot";
            input.tz type="hidden" name="tz" value="0";
            p { label { "Game " select name="game" required { @for g in games.values() { option value=(g.game) { (g.name) } } } } }
            p { label { "Opens " input type="datetime-local" name="starts" required; } " " label { "Closes (optional) " input type="datetime-local" name="ends"; } }
            p { label { "Title (optional) " input type="text" name="title" maxlength="60"; } }
            p { label { input type="checkbox" name="mystery" value="1"; " Mystery: show ??? until it opens" } " " label { "Hint " input type="text" name="hint" maxlength="140" placeholder="optional, shown with ???"; } }
            button.btn type="submit" { "Preview" }
        }
        h2 { "Rotate games" }
        form.act method="post" action="/fleet/schedule/add" {
            input type="hidden" name="kind" value="rotation";
            input.tz type="hidden" name="tz" value="0";
            p { "Games, in this order:" br; @for g in games.values() { label { input type="checkbox" name="games" value=(g.game); " " (g.name) } " " } }
            p { label { "Open " input type="number" name="live" min="1" value="1" style="width:4em"; " at a time" } " " label { ", moving on every " input type="number" name="every_hours" min="1" max="2160" value="24" style="width:5em"; " hours" } }
            p { label { "Starting " input type="datetime-local" name="starts" required; } " " label { "Until (optional) " input type="datetime-local" name="ends"; } }
            p { label { "Title (optional) " input type="text" name="title" maxlength="60"; } }
            p { label { input type="checkbox" name="mystery" value="1"; " Mystery: each pick shows ??? until its step begins" } " " label { "Hint " input type="text" name="hint" maxlength="140"; } }
            button.btn type="submit" { "Preview" }
        }
        p.note { "Times are read in your time zone (" span.tzname { "UTC" } "); rotation steps are lengths of time, so a daylight saving change never moves them. Today in UTC is " (default) "." }
        script { (maud::PreEscaped("document.querySelectorAll('input.tz').forEach(function(i){i.value=new Date().getTimezoneOffset()});var z=document.querySelector('.tzname');if(z)z.textContent=Intl.DateTimeFormat().resolvedOptions().timeZone;")) }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct EntryForm {
    kind: String,
    game: String,
    games: Vec<String>,
    starts: String,
    ends: String,
    title: String,
    hint: String,
    mystery: String,
    live: usize,
    every_hours: i64,
    tz: i64,
}

pub async fn add(State(app): State<Shared>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    // repeated `games` fields: serde_urlencoded can't collect them into a Vec
    let f = form_of(&body);
    let rot = f.kind == "rotation";
    let when = |v: &str| if v.trim().is_empty() { Some(0) } else { parse_local(v, f.tz) };
    let (Some(starts), Some(ends)) = (when(&f.starts).filter(|s| *s != 0), when(&f.ends)) else {
        return crate::web::error_page(&app, &s.page, 400, "Give the time as a date and a time.");
    };
    let e = Entry {
        id: 0,
        kind: if rot { Kind::Rotation } else { Kind::Slot },
        games: if rot { f.games.clone() } else { vec![f.game.clone()] },
        starts,
        ends,
        every: if rot { f.every_hours * 3600 } else { 0 },
        live: if rot { f.live.max(1) } else { 1 },
        mystery: !f.mystery.is_empty(),
        title: f.title.trim().to_string(),
        hint: f.hint.trim().to_string(),
    };
    let plan = Plan { what: "schedule-add".into(), settings: serde_json::to_string(&e).unwrap_or_default(), ..Default::default() };
    ask(&app, &s, plan).await
}

fn form_of(body: &[u8]) -> EntryForm {
    let mut f = EntryForm::default();
    for (k, v) in url::form_urlencoded::parse(body) {
        let v = v.into_owned();
        match k.as_ref() {
            "kind" => f.kind = v,
            "game" => f.game = v,
            "games" => f.games.push(v),
            "starts" => f.starts = v,
            "ends" => f.ends = v,
            "title" => f.title = v,
            "hint" => f.hint = v,
            "mystery" => f.mystery = v,
            "live" => f.live = v.parse().unwrap_or(1),
            "every_hours" => f.every_hours = v.parse().unwrap_or(24),
            "tz" => f.tz = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    f
}
