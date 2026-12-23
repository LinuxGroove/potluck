//! The console's page for the Arcade (`crate::arcade`): how much of the
//! servers it may use, what's in it and waiting to be, and closing a game,
//! after its rounds or at once.

use axum::extract::{Form, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use maud::{html, Markup};
use serde::Deserialize;

use super::{oops, staff, utc};
use crate::api::Shared;
use crate::arcade::{stands, Entry, Facts, Limits, MEMORY_MOST, PEAK_MOST, TICK_MOST};
use crate::fleet::Role;
use crate::web::{layout, same_site};

pub(super) async fn page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let s = match staff(&app, &h, Role::Operator).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let got = async {
        let lim = s.fleet.arcade_limits().await?;
        let nodes = s.fleet.arcade_nodes(crate::db::now()).await?;
        let pools = s.fleet.arcade_pools().await?;
        let mut games = vec![];
        for e in s.fleet.arcade_entries().await? {
            let facts = app.arcade_facts(&e.code)?.map(|f| f.0).unwrap_or_default();
            games.push((e, facts));
        }
        Ok::<_, crate::market::Fail>((lim, nodes, pools, games))
    };
    let (lim, nodes, pools, games) = match got.await {
        Ok(x) => x,
        Err(e) => return oops(&app, &s.page, e),
    };
    let waiting = app.arcade_waiting();
    let playing = |e: &Entry| pools.iter().find(|p| p["code"] == e.code.as_str()).map_or(0, |p| p["players"].as_i64().unwrap_or(0));
    let list = |open: bool| games.iter().filter(move |g| (g.0.state == "open") == open && g.0.state != "out");
    let body = html! {
        (super::head())
        div.fleet {
            h1 { "Arcade" }
            p.note { "Players' games on our servers. Copies sleep until somebody plays, and official games never wait for them. Only nodes with " code { "[fleet] arcade = true" } " in their server.toml take part, so keep it off the machine the market is on." }
            h2 { "Machines" }
            @if nodes.is_empty() { p { "No node that's up takes players' games, so nothing can start." } } @else {
                table {
                    tr { th { "Node" } th { "Worlds" } th { "Load" } th { "Memory free" } }
                    @for n in &nodes { tr { td { (n.name) } td { (n.worlds) } td { (format!("{:.1} of {}", n.load, n.cpus)) } td { (n.free_mb) " of " (n.memory_mb) " MB" } } }
                }
            }
            @if s.role == Role::Admin { (settings(&lim)) }
            h2 { "Open (" (list(true).count()) ")" }
            @if list(true).next().is_none() { p { "None yet." } }
            @for (e, f) in list(true) { (tile(e, f, &lim, playing(e), waiting.get(&e.code).copied().unwrap_or(0))) }
            h2 { "On the way, or closed" }
            @if list(false).next().is_none() { p { "None." } }
            @for (e, f) in list(false) { (tile(e, f, &lim, 0, 0)) }
        }
    };
    layout(&app, &s.page, "Arcade", "", body).into_response()
}

fn settings(l: &Limits) -> Markup {
    let field = |name: &str, label: &str, n: i64| html! { label { (label) " " input type="number" name=(name) value=(n) min="0" style="width:6em"; } " " };
    html! {
        h2 { "How much it may use" }
        form.act method="post" action="/fleet/arcade/limits" {
            label { input type="checkbox" name="on" value="1" checked[l.on]; " The Arcade is open" }
            (field("rounds", "Rounds at once", l.rounds))
            (field("each", "Copies of one game", l.each))
            (field("games", "Games", l.games))
            (field("players", "People in a week before a game gets in", l.players))
            button.btn type="submit" { "Save" }
        }
        p.note { "When every round is running, people wait their turn or host the game themselves. It never starts more than this. Closing the Arcade lets rounds finish and then takes every copy away; games keep their place." }
    }
}

fn tile(e: &Entry, f: &Facts, lim: &Limits, playing: i64, waiting: usize) -> Markup {
    let (_, words) = stands(Some(e), f, lim);
    let n = |k: &str| e.result[k].as_f64();
    let act = |what: &str, label: &str| html! {
        form.act method="post" action="/fleet/arcade/game" {
            input type="hidden" name="code" value=(e.code);
            input type="hidden" name="what" value=(what);
            button.btn type="submit" { (label) }
        }
    };
    html! {
        div.tile style="margin:12px 0;max-width:46em" {
            h3 { a href={ "/c/" (e.code) } { (f.name) } " by " (f.maker) }
            p { (words) }
            p.note {
                (f.week) " people this week · since " (utc(e.since))
                @if e.state == "open" { " · version " (e.version) " on " (e.node) " · " (playing) " playing" @if waiting > 0 { ", " (waiting) " waiting" } }
                @if let (Some(tick), Some(peak), Some(mem)) = (n("tick_ms"), n("peak_ms"), n("memory_mb")) {
                    " · trial: " (format!("{tick:.1} ms a tick (of {TICK_MOST:.0}), {peak:.0} ms at most (of {PEAK_MOST:.0}), {mem:.1} MB (of {MEMORY_MOST:.0})"))
                }
            }
            @if e.state == "open" {
                (act("close", "Close after its rounds"))
                (act("kill", "Stop it now"))
            } @else {
                (act("in", "Give it its trial now"))
                @if e.state == "asked" { (act("close", "Turn it down")) }
            }
        }
    }
}

#[derive(Deserialize)]
pub(super) struct LimitsForm {
    #[serde(default)]
    on: String,
    rounds: i64,
    each: i64,
    games: i64,
    players: i64,
}

pub(super) async fn limits(State(app): State<Shared>, h: HeaderMap, Form(f): Form<LimitsForm>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let l = Limits { on: !f.on.is_empty(), rounds: f.rounds, each: f.each, games: f.games, players: f.players };
    match s.fleet.set_arcade_limits(&l).await {
        Ok(()) => {
            let _ = s.fleet.audit(&s.name, "set the Arcade's limits", &format!("{l:?}")).await;
            Redirect::to("/fleet/arcade").into_response()
        }
        Err(e) => oops(&app, &s.page, e),
    }
}

#[derive(Deserialize)]
pub(super) struct Game {
    code: String,
    what: String,
}

pub(super) async fn game(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Game>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Operator).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let done = match f.what.as_str() {
        "in" => s.fleet.arcade_waive(&f.code).await,
        "close" => s.fleet.arcade_out(&f.code, "paused", "Staff closed it.").await,
        "kill" => s.fleet.arcade_kill(&f.code, "Staff stopped it.").await,
        _ => crate::market::fail(400, "no such thing to do"),
    };
    match done {
        Ok(()) => {
            let _ = s.fleet.audit(&s.name, "changed an Arcade game", &format!("{}: {}", f.code, f.what)).await;
            Redirect::to("/fleet/arcade").into_response()
        }
        Err(e) => oops(&app, &s.page, e),
    }
}
