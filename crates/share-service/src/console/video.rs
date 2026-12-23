//! The console's page for video creators (`video.rs`), for admins: who's
//! applied, who's in the program, ending incognito at once, and who played
//! under a made-up name.

use axum::extract::{Form, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use maud::{html, Markup};
use serde::Deserialize;

use super::{oops, staff, utc};
use crate::api::Shared;
use crate::fleet::Role;
use crate::video::Asked;
use crate::web::{ago, layout, same_site};

#[derive(Deserialize, Default)]
pub(super) struct View {
    #[serde(default)]
    all: String,
}

pub(super) async fn page(State(app): State<Shared>, h: HeaderMap, Query(v): Query<View>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let all = !v.all.is_empty();
    let (asks, creators) = match (app.video_asks(all), app.video_creators()) {
        (Ok(a), Ok(c)) => (a, c),
        (Err(e), _) | (_, Err(e)) => return oops(&app, &s.page, e),
    };
    let body = html! {
        (super::head())
        div.fleet {
            h1 { "Video creators" }
            p.note { "Being in the program and playing incognito are two separate yeses. Check that the code is in the channel's description, that the channel suits all ages, and that its followers look real. Under 18, write to the parent before saying yes." }
            h2 { @if all { "Every application" } @else { "Waiting for an answer" } }
            @if asks.is_empty() { p { "None." } }
            @for a in &asks { (application(a)) }
            p { @if all { a href="/fleet/video" { "Only those waiting" } } @else { a href="/fleet/video?all=1" { "Answered ones too" } } }
            h2 { "In the program" }
            @if creators.is_empty() { p { "Nobody yet." } } @else {
                table {
                    tr { th { "Who" } th { "Channel" } th { "Until" } th { "Incognito" } th { "" } }
                    @for c in &creators {
                        tr {
                            td { (c.name) " @" (c.handle) }
                            td { a href=(c.channel) rel="noopener noreferrer nofollow" { (c.channel) } }
                            td { (utc(c.until)) }
                            td { @if c.mask { "on now" } @else if c.incognito > crate::db::now() { "may, until " (utc(c.incognito)) } @else { "no" } }
                            td {
                                @if c.incognito > crate::db::now() || c.mask { (end(&c.handle, "incognito", "End incognito now")) }
                                (end(&c.handle, "program", "Take out of the program"))
                            }
                        }
                    }
                }
            }
            h2 { "Who was that?" }
            p.note { "For a report about someone who isn't on the market by that name. Looking is written down with your name and why." }
            form.act method="post" action="/fleet/video/who" {
                input type="text" name="name" required placeholder="The name in the game" aria-label="The name in the game";
                input type="text" name="why" required placeholder="Why you're looking" aria-label="Why you're looking";
                button.btn type="submit" { "Look them up" }
            }
        }
    };
    layout(&app, &s.page, "Video creators", "", body).into_response()
}

fn end(handle: &str, what: &str, label: &str) -> Markup {
    html! {
        form.act method="post" action="/fleet/video/end" {
            input type="hidden" name="handle" value=(handle);
            input type="hidden" name="what" value=(what);
            button.btn type="submit" { (label) }
        }
    }
}

fn application(a: &Asked) -> Markup {
    html! {
        div.tile style="margin:12px 0;max-width:46em" {
            h3 { (a.name) " @" (a.handle) }
            p { a href=(a.channel) rel="noopener noreferrer nofollow" { (a.channel) } " · their code " code { (a.proof) } }
            p { (a.makes) }
            p.note {
                "On the market since " (utc(a.since)) " · asked " (ago(a.created)) " · " @if a.age == "18" { "18 or older" } @else { "13 to 17, a parent at " (a.parent) }
                @if a.reports > 0 { " · " (a.reports) " open reports about what they share" }
                @if a.paused { " · paused for how they've been asking people" }
            }
            @if a.incognito { p { b { "Incognito: " } (a.why) } }
            @if a.state == "waiting" {
                form.act method="post" action="/fleet/video/decide" {
                    input type="hidden" name="id" value=(a.id);
                    label { input type="checkbox" name="program" value="1"; " In the program" }
                    @if a.incognito { label { input type="checkbox" name="incognito" value="1"; " May play incognito" } }
                    input type="text" name="reason" maxlength="300" placeholder="A reason, if it's a no" aria-label="A reason";
                    button.btn type="submit" { "Answer" }
                }
            } @else {
                p.note { "Answered " (a.state) " by " (a.decided_by) ", " (ago(a.decided)) @if !a.reason.is_empty() { ": " (a.reason) } }
            }
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Decide {
    id: i64,
    #[serde(default)]
    program: String,
    #[serde(default)]
    incognito: String,
    #[serde(default)]
    reason: String,
}

pub(super) async fn decide(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Decide>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let (program, incognito) = (!f.program.is_empty(), !f.incognito.is_empty());
    match app.video_decide(&s.name, f.id, program, incognito, &f.reason) {
        Ok(()) => {
            let _ = s.fleet.audit(&s.name, "answered a video creator", &format!("application {}: program {program}, incognito {incognito}", f.id)).await;
            Redirect::to("/fleet/video").into_response()
        }
        Err(e) => oops(&app, &s.page, e),
    }
}

#[derive(Deserialize)]
pub(super) struct End {
    handle: String,
    what: String,
}

pub(super) async fn stop(State(app): State<Shared>, h: HeaderMap, Form(f): Form<End>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match app.video_end(&s.name, &f.handle, &f.what) {
        Ok(()) => {
            let _ = s.fleet.audit(&s.name, "ended a video creator's place", &format!("@{}: {}", f.handle, f.what)).await;
            Redirect::to("/fleet/video").into_response()
        }
        Err(e) => oops(&app, &s.page, e),
    }
}

#[derive(Deserialize)]
pub(super) struct Who {
    name: String,
    why: String,
}

pub(super) async fn who(State(app): State<Shared>, h: HeaderMap, Form(f): Form<Who>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let found = match app.video_look_up(&s.name, &f.name, &f.why) {
        Ok(l) => l,
        Err(e) => return oops(&app, &s.page, e),
    };
    let _ = s.fleet.audit(&s.name, "looked up a made-up name", &format!("{}: {}", f.name.trim(), f.why.trim())).await;
    let body = html! {
        (super::head())
        div.fleet {
            h1 { "Who was " (f.name.trim()) "?" }
            @if found.is_empty() { p { "That isn't a name we made for a video creator, so it's the player's own." } } @else {
                table {
                    tr { th { "Name" } th { "Account" } th { "Made" } th { "Last on" } }
                    @for (name, handle, made, ended) in &found {
                        tr { td { (name) } td { @if handle.is_empty() { "forgotten after a year" } @else { "@" (handle) } } td { (utc(*made)) } td { @if *ended == 0 { "on now" } @else { (utc(*ended)) } } }
                    }
                }
            }
            p { a href="/fleet/video" { "Back" } }
        }
    };
    layout(&app, &s.page, "Who was that?", "", body).into_response()
}
