//! The market's pages for video creators (`video.rs`): applying and how it
//! went (`/me/video`), and where a creator's own link lands (`/v/NAME`).

use axum::extract::{Form, Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use maud::{html, Markup};
use serde::Deserialize;

use crate::api::Shared;
use crate::video::Apply;
use crate::web::{copy_btn, error_page, layout, need_me, page, same_site};

pub fn routes() -> Router<Shared> {
    Router::new().route("/me/video", get(mine).post(apply)).route("/me/video/back", post(take_back)).route("/me/video/game", post(set_game)).route("/v/{slug}", get(link))
}

fn day(t: i64) -> String {
    crate::console::utc(t).chars().take(10).collect()
}

async fn mine(State(app): State<Shared>, h: HeaderMap) -> Response {
    let p = page(&app, &h);
    let me = match need_me(&app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let v = match app.video_state(&me) {
        Ok(v) => v,
        Err(e) => return error_page(&app, &p, e.status, &e.message),
    };
    let n = |k: &str| v[k].as_i64().unwrap_or(0);
    let asked = &v["asked"];
    let body = html! {
        h1 { "Video creators" }
        @if n("program") > 0 {
            p { "You're in the program until " b { (day(n("program"))) } "." }
            div.box style="max-width:640px" {
                h4 { "Your link" }
                @if let Some(l) = v["link"].as_str() { p { a href=(l) { (l) } (copy_btn(l, "link")) } }
                p.sub { "It opens Potluck, or one game you pick. Players who come by it count as players, and you see totals, never who." }
                form.stack method="post" action="/me/video/game" {
                    input name="code" value=(v["game"].as_str().unwrap_or("")) placeholder="A game's code, or nothing for Potluck itself" maxlength="12" autocomplete="off" aria-label="A game's code";
                    button.btn type="submit" { "Save" }
                }
                @let c = |k: &str| v["came"][k].as_i64().unwrap_or(0);
                p { "Opened " b { (c("opens")) } " times. " b { (c("players")) } " came and played, " b { (c("fresh")) } " of them new, and " b { (c("stayed")) } " of those were still playing a week later." }
            }
            div.box style="max-width:640px" {
                h4 { "Play incognito" }
                @if n("incognito") > 0 {
                    p { "You may, until " (day(n("incognito"))) ". Turn it on in Potluck: Settings, About Potluck, I make videos." }
                    (incognito_rules())
                } @else {
                    p { "It isn't part of your place in the program just now. Apply again below to ask for it." }
                }
            }
            (promises())
            (crate::makers_web::filming(&app, &me))
        }
        @if asked["state"] == "waiting" {
            div.box style="max-width:640px" {
                h4 { "You've applied" }
                p { "Put this in your channel's description, so we know it's yours:" }
                p.code { (asked["proof"].as_str().unwrap_or("")) (copy_btn(asked["proof"].as_str().unwrap_or(""), "code")) }
                p { "Your channel: " (asked["channel"].as_str().unwrap_or("")) ". You can take the code out again once we've answered, within a week." }
                form method="post" action="/me/video/back" { button.btn type="submit" { "Take it back" } }
            }
        } @else {
            @if asked["state"] == "no" && n("program") == 0 {
                div.note { "We said no this time: " (asked["reason"].as_str().unwrap_or("")) " You can apply again from " (day(asked["again"].as_i64().unwrap_or(0))) "." }
            }
            (form(n("program") > 0))
        }
    };
    layout(&app, &p, "Video creators", "", body).into_response()
}

fn incognito_rules() -> Markup {
    html! {
        ul {
            li { "Everyone else sees a made-up name and a different look. Your friends see you as offline." }
            li { "It works on LinuxGroove's servers. Anyone else's hear your own name, and Potluck asks you first." }
            li { "You can't send private messages, ask anyone to be friends or vote while it's on, and scores stay off the boards." }
            li { "Players don't know, and our staff do: a report about the made-up name reaches them with your account." }
            li { "Your voice, a live stream and the way you play can still give you away." }
        }
    }
}

fn promises() -> Markup {
    html! {
        div.box style="max-width:640px" {
            h4 { "What we ask" }
            ul {
                li { "Say in the video itself that you get perks from Potluck, and again now and then in a live stream." }
                li { "Say what you really think. We never ask to see a video first." }
                li { "Turn Streamer mode on when you film with strangers, so nobody's name shows, and don't make a video that picks on anyone." }
            }
        }
    }
}

fn form(again: bool) -> Markup {
    html! {
        div.box style="max-width:640px" {
            h4 { @if again { "Ask for longer, or for incognito" } @else { "Apply" } }
            p { "For people who film or stream Potluck and the games made in it. Small channels are welcome: we look for a few recent videos, a channel that suits all ages, and no recent trouble in the game." }
            p.sub { "You get a link that counts who came by it, early looks at what's new, and a person to write to. A member of staff reads every application." }
            form.stack method="post" action="/me/video" {
                label { "Your channel's address" input name="channel" type="url" required maxlength="200" placeholder="https://"; }
                label { "What do you like to make?" textarea name="makes" required maxlength="400" rows="3" {} }
                label { "Your age" select name="age" required { option value="" { "Choose" } option value="18" { "18 or older" } option value="13" { "13 to 17" } } }
                label { "Under 18: a parent's email. We write to them before we say yes." input name="parent" type="email" maxlength="120"; }
                label { input name="incognito" type="checkbox" value="1"; " I'd like to play incognito too" }
                label { "Why incognito, if you'd like it" textarea name="why" maxlength="400" rows="2" {} }
                button.btn.pri type="submit" { "Send" }
            }
            p.sub { "Under 13? A parent applies, from an account of their own." }
        }
    }
}

#[derive(Deserialize)]
struct ApplyForm {
    channel: String,
    makes: String,
    age: String,
    #[serde(default)]
    parent: String,
    #[serde(default)]
    incognito: String,
    #[serde(default)]
    why: String,
}

async fn apply(State(app): State<Shared>, h: HeaderMap, Form(f): Form<ApplyForm>) -> Response {
    posted(&app, &h, |me| app.video_apply(me, &Apply { channel: f.channel, makes: f.makes, age: f.age, parent: f.parent, incognito: !f.incognito.is_empty(), why: f.why }).map(|_| ()))
}

async fn take_back(State(app): State<Shared>, h: HeaderMap) -> Response {
    posted(&app, &h, |me| app.video_unapply(me))
}

#[derive(Deserialize)]
struct GameForm {
    code: String,
}

async fn set_game(State(app): State<Shared>, h: HeaderMap, Form(f): Form<GameForm>) -> Response {
    posted(&app, &h, |me| app.video_game(me, &f.code))
}

fn posted(app: &Shared, h: &HeaderMap, f: impl FnOnce(&crate::db::Account) -> crate::market::R<()>) -> Response {
    let p = page(app, h);
    if let Err(r) = same_site(app, h) {
        return r;
    }
    let me = match need_me(app, &p) {
        Ok(m) => m,
        Err(r) => return r,
    };
    match f(&me) {
        Ok(()) => Redirect::to("/me/video").into_response(),
        Err(e) => error_page(app, &p, e.status, &e.message),
    }
}

async fn link(State(app): State<Shared>, h: HeaderMap, Path(slug): Path<String>) -> Response {
    let p = page(&app, &h);
    let (who, game) = match app.video_link(&slug, true) {
        Ok(v) => v,
        Err(e) => return error_page(&app, &p, e.status, &e.message),
    };
    let slug = slug.to_lowercase();
    let game = if game.is_empty() { None } else { crate::db::creation_by_code(&app.db(), &game).ok().flatten().filter(|c| c.listing == "listed") };
    let body = html! {
        div.box style="max-width:620px" {
            @match &game {
                Some(c) => { h1 { "Play " (c.name) " with " (who.name) } p { (c.about) } }
                None => { h1 { (who.name) " plays Potluck" } p { "A world of blocks where every creature, block and game is something players made, and you can open up and change." } }
            }
            p { a.btn.pri href={ "potluck://v/" (slug) } { "Open in Potluck" } " " a.btn href="https://potluck.linuxgroove.com" { "Get Potluck" } }
            p.sub { "Or in Potluck, choose " b { "Enter a code" } " and type " b { "v/" (slug) } "." }
        }
    };
    layout(&app, &p, "Potluck", "", body).into_response()
}
