//! World templates: a world's settings kept under a name, so an official
//! seasonal world (Christmas) can be made again next year, or a template
//! moved between fleets as a TOML file. A template is the setup only:
//! never the land, the players, a server's address or a world's id. Each
//! save is a new version and the old ones stay.

use axum::extract::{Form, Path, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use maud::html;
use std::collections::HashMap;
use toml::{Table, Value as Toml};

use super::worlds::table_of;
use super::{oops, staff, Staff, STYLE};
use crate::api::Shared;
use crate::db::now;
use crate::fleet::Role;
use crate::market::Fail;
use crate::web::{error_page, layout, same_site};

/// Settings that are about where a world runs, not what it is.
const PLACE: &[&str] = &["id", "address", "folder", "port", "remote"];

/// A template's id: lowercase letters, digits and dashes.
pub fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The settings a template keeps: everything but the world's place.
pub fn kept(t: &Table) -> Table {
    t.iter().filter(|(k, _)| !PLACE.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// A template's newest version: its name and settings.
pub(super) async fn latest(s: &Staff, id: &str) -> Result<Option<(String, Table)>, Fail> {
    let c = s.fleet.pool.get().await?;
    let Some(r) = c.query_opt("SELECT name, tbl FROM fleet_templates WHERE id = $1 ORDER BY version DESC LIMIT 1", &[&id]).await? else { return Ok(None) };
    let tbl: String = r.get(1);
    Ok(Some((r.get(0), toml::from_str(&tbl).unwrap_or_default())))
}

/// Keeps `t` as the next version of template `id`; returns the version.
async fn store(s: &Staff, id: &str, t: &Table) -> Result<i32, Fail> {
    let name = t.get("name").and_then(|n| n.as_str()).unwrap_or(id).to_string();
    let tbl = kept(t).to_string();
    let c = s.fleet.pool.get().await?;
    let r = c.query_one("SELECT COALESCE(MAX(version), 0)::INT + 1 FROM fleet_templates WHERE id = $1", &[&id]).await?;
    let version: i32 = r.get(0);
    c.execute("INSERT INTO fleet_templates (id, version, name, tbl, by_staff, created) VALUES ($1, $2, $3, $4, $5, $6)", &[&id, &version, &name, &tbl, &s.name, &now()]).await?;
    Ok(version)
}

pub(super) async fn list_page(State(app): State<Shared>, h: HeaderMap) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let rows = match async {
        let c = s.fleet.pool.get().await?;
        Ok::<_, Fail>(c.query("SELECT DISTINCT ON (id) id, version, name, by_staff, created FROM fleet_templates ORDER BY id, version DESC", &[]).await?)
    }
    .await
    {
        Ok(r) => r,
        Err(e) => return oops(&app, &s.page, e),
    };
    let body = html! {
        style { (maud::PreEscaped(STYLE)) }
        div.fleet {
            p { a href="/fleet" { "Fleet" } }
            h1 { "Templates" }
            p.note { "Save one from the New world form or any world's settings. Making a world from a template fills the form, so nothing starts until you confirm." }
            @if rows.is_empty() { p { "No templates yet." } } @else {
                table {
                    tr { th { "Template" } th { "Version" } th { "Saved by" } th { "When" } th { "" } }
                    @for r in &rows {
                        @let id: String = r.get(0);
                        tr {
                            td { (r.get::<_, String>(2)) " " code { (id) } }
                            td { (r.get::<_, i32>(1)) }
                            td { (r.get::<_, String>(3)) }
                            td { (super::utc(r.get(4))) }
                            td { a.btn href={ "/fleet/new?template=" (id) } { "Make a world" } " " a href={ "/fleet/templates/" (id) "/publish" } { "Publish" } " " a href={ "/fleet/templates/" (id) "/export" } { "Export" } }
                        }
                    }
                }
            }
            h2 { "Import" }
            form.sheet method="post" action="/fleet/templates/import" {
                label.field { span { "Template name (lowercase letters, digits and dashes)" } input type="text" name="id" maxlength="32" pattern="[a-z0-9\\-]+" autocapitalize="none" required; }
                label.field { span { "Its settings, as TOML" } textarea name="text" rows="12" required {} }
                button.btn type="submit" { "Import" }
            }
        }
    };
    layout(&app, &s.page, "Templates", "", body).into_response()
}

/// Saves the form's settings as a template (the New world and Settings
/// forms' second button).
pub(super) async fn save(State(app): State<Shared>, h: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let id = form.get("template").map(|t| t.trim().to_string()).unwrap_or_default();
    if !id_ok(&id) {
        return error_page(&app, &s.page, 400, "Name the template with up to 32 lowercase letters, digits and dashes.");
    }
    if form.get("name").map(|n| n.trim().is_empty()).unwrap_or(true) {
        return error_page(&app, &s.page, 400, "Give the world a name first; the template keeps it.");
    }
    let t = match table_of(&form, &Table::new()) {
        Ok(t) => t,
        Err(e) => return error_page(&app, &s.page, 400, &e),
    };
    match store(&s, &id, &t).await {
        Ok(_) => axum::response::Redirect::to("/fleet/templates").into_response(),
        Err(e) => oops(&app, &s.page, e),
    }
}

pub(super) async fn export(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match latest(&s, &id).await {
        Ok(Some((_, t))) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CONTENT_DISPOSITION, "attachment; filename=\"template.toml\"")], t.to_string()).into_response(),
        Ok(None) => error_page(&app, &s.page, 404, "The fleet has no template by that name."),
        Err(e) => oops(&app, &s.page, e),
    }
}

/// Reads a template's TOML, keeping only settings the New world form
/// knows, so a pasted file can't carry anything else in.
pub fn parse(text: &str) -> Result<Table, String> {
    if text.len() > 20_000 {
        return Err("That's too long for a template.".into());
    }
    let t: Table = toml::from_str(text).map_err(|e| format!("The settings aren't valid TOML: {}", e.message()))?;
    // through the form's own checks: a template is only what the form could have made
    let form: HashMap<String, String> = t
        .iter()
        .filter(|(k, _)| !PLACE.contains(&k.as_str()))
        .map(|(k, v)| {
            let text = match v {
                Toml::String(s) => s.clone(),
                Toml::Boolean(b) => if *b { "yes".into() } else { "no".into() },
                Toml::Integer(i) => i.to_string(),
                Toml::Array(a) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "),
                _ => String::new(),
            };
            (k.clone(), text)
        })
        .collect();
    super::worlds::table_of(&form, &Table::new())
}

pub(super) async fn import(State(app): State<Shared>, h: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let id = form.get("id").map(|t| t.trim().to_string()).unwrap_or_default();
    if !id_ok(&id) {
        return error_page(&app, &s.page, 400, "Name the template with up to 32 lowercase letters, digits and dashes.");
    }
    let t = match parse(form.get("text").map(|s| s.as_str()).unwrap_or("")) {
        Ok(t) => t,
        Err(e) => return error_page(&app, &s.page, 400, &e),
    };
    match store(&s, &id, &t).await {
        Ok(_) => axum::response::Redirect::to("/fleet/templates").into_response(),
        Err(e) => oops(&app, &s.page, e),
    }
}

/// The files a world on the market is: its `potluck.toml` and the
/// `world.toml` a server or a game reads, made from a template's settings.
/// Only the setup goes in; who may join, ops, address and limits are a
/// server's own and never in a world.
pub fn world_files(id: &str, t: &Table) -> Result<std::collections::BTreeMap<String, String>, String> {
    let name = t.get("name").and_then(|n| n.as_str()).unwrap_or(id);
    let about = t.get("about").and_then(|n| n.as_str()).unwrap_or("");
    let Some(seed) = t.get("seed").and_then(|s| s.as_integer()).filter(|s| (0..=u32::MAX as i64).contains(s)) else {
        return Err("Give the template a seed first, so everyone who plays it gets the same land.".into());
    };
    let yes = |k: &str, usual: bool| t.get(k).and_then(|v| v.as_bool()).unwrap_or(usual);
    let word = |k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut creations = vec![];
    for c in t.get("creations").and_then(|c| c.as_array()).into_iter().flatten().filter_map(|c| c.as_str()) {
        let (code, version) = match c.split_once('@') {
            Some((code, v)) => (code, v.parse::<i64>().ok()),
            None => (c, None),
        };
        let mut w = Table::new();
        w.insert("code".into(), Toml::String(crate::codes::clean(code)));
        if let Some(v) = version {
            w.insert("version".into(), Toml::Integer(v));
        }
        creations.push(Toml::Table(w));
    }
    let mut rules = Table::new();
    rules.insert("fire_spreads".into(), Toml::Boolean(yes("fire_spreads", true)));
    rules.insert("mob_griefing".into(), Toml::Boolean(yes("mob_griefing", true)));
    rules.insert("pvp".into(), Toml::Boolean(yes("pvp", false)));
    rules.insert("keep_inventory".into(), Toml::Boolean(yes("keep_inventory", false)));
    let mut w = Table::new();
    w.insert("seed".into(), Toml::Integer(seed));
    w.insert("danger".into(), Toml::String(match word("danger").as_str() { "" => "gentle".into(), d => d.to_string() }));
    w.insert("mode".into(), Toml::String(match word("mode").as_str() { "survival" => "survival", "creative" => "creative", _ => "" }.into()));
    w.insert("rules".into(), Toml::Table(rules));
    w.insert("creations".into(), Toml::Array(creations));
    if !yes("cheats", true) {
        w.insert("cheats".into(), Toml::Boolean(false));
    }
    if !word("base").is_empty() {
        w.insert("base".into(), Toml::String(word("base")));
    }
    for k in ["season", "weather", "base_only", "base_off"] {
        match t.get(k) {
            Some(Toml::Array(a)) if !a.is_empty() => drop(w.insert(k.into(), Toml::Array(a.clone()))),
            Some(Toml::String(one)) if !one.is_empty() => drop(w.insert(k.into(), Toml::Array(vec![Toml::String(one.clone())]))),
            _ => {}
        }
    }
    let mut m = Table::new();
    m.insert("name".into(), Toml::String(name.chars().take(40).collect()));
    m.insert("by".into(), Toml::String("Potluck".into()));
    m.insert("kind".into(), Toml::String("world".into()));
    m.insert("main".into(), Toml::String("world.toml".into()));
    m.insert("about".into(), Toml::String(about.chars().take(200).collect()));
    let mut files = std::collections::BTreeMap::new();
    files.insert("potluck.toml".into(), m.to_string());
    files.insert("world.toml".into(), w.to_string());
    Ok(files)
}

/// The code a template was last published as.
async fn published(s: &Staff, id: &str) -> Result<Option<String>, Fail> {
    let c = s.fleet.pool.get().await?;
    Ok(c.query_opt("SELECT code FROM fleet_template_shares WHERE id = $1", &[&id]).await?.map(|r| r.get(0)))
}

pub(super) async fn publish_page(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let (name, t) = match latest(&s, &id).await {
        Ok(Some(x)) => x,
        Ok(None) => return error_page(&app, &s.page, 404, "The fleet has no template by that name."),
        Err(e) => return oops(&app, &s.page, e),
    };
    let code = match published(&s, &id).await {
        Ok(c) => c,
        Err(e) => return oops(&app, &s.page, e),
    };
    let made = world_files(&id, &t);
    let body = html! {
        style { (maud::PreEscaped(STYLE)) }
        div.fleet {
            p { a href="/fleet/templates" { "Templates" } }
            h1 { "Publish " (name) }
            p { "This shares the world's setup on the market as Potluck, to everyone, so players can play it at home, change it and remix it. It carries no land and no players: the seed makes the island, and its creations are the ones listed, which have to be shared on the market already." }
            @match &made {
                Err(e) => { p.note { (e) } }
                Ok(files) => {
                    pre { (files["world.toml"]) }
                    @if let Some(c) = &code { p { "It's on the market as " code { (c) } ": this publishes a new version of it." } }
                    form.sheet method="post" action={ "/fleet/templates/" (id) "/publish" } {
                        label.field { span { "Type the template's name (" (id) ") to publish" } input type="text" name="confirm" autocomplete="off" required; }
                        button.btn type="submit" { "Publish as Potluck…" }
                    }
                }
            }
        }
    };
    layout(&app, &s.page, "Publish", "", body).into_response()
}

pub(super) async fn publish(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>, Form(form): Form<HashMap<String, String>>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if form.get("confirm").map(|c| c.trim()) != Some(id.as_str()) {
        return error_page(&app, &s.page, 400, "Type the template's name to publish it.");
    }
    let t = match latest(&s, &id).await {
        Ok(Some((_, t))) => t,
        Ok(None) => return error_page(&app, &s.page, 404, "The fleet has no template by that name."),
        Err(e) => return oops(&app, &s.page, e),
    };
    let files = match world_files(&id, &t) {
        Ok(f) => f,
        Err(e) => return error_page(&app, &s.page, 400, &e),
    };
    let code = match published(&s, &id).await {
        Ok(c) => c,
        Err(e) => return oops(&app, &s.page, e),
    };
    // Potluck itself is the maker, as for the base game's creations
    let me = {
        let db = app.db();
        let found = crate::db::account(&db, crate::market::POTLUCK);
        match found {
            Ok(Some(a)) => a,
            Ok(None) => {
                let _ = db.execute("INSERT INTO accounts (user_id, handle, name, created, beta, trusted) VALUES (?1, ?1, 'Potluck', ?2, 1, 1)", crate::sql::params![crate::market::POTLUCK, now()]);
                match crate::db::account(&db, crate::market::POTLUCK) {
                    Ok(Some(a)) => a,
                    _ => return error_page(&app, &s.page, 500, "The Potluck account couldn't be made."),
                }
            }
            Err(e) => return error_page(&app, &s.page, 500, &e.to_string()),
        }
    };
    let req = crate::market::ShareReq { code, files, visibility: "everyone".into(), note: Some(format!("Published from the console by {}", s.name)), from: None, cover: None };
    let shared = match app.share(&me, req).await {
        Ok(r) => r,
        Err(e) => return oops(&app, &s.page, e),
    };
    let saved = async {
        let c = s.fleet.pool.get().await?;
        c.execute("INSERT INTO fleet_template_shares (id, code) VALUES ($1, $2) ON CONFLICT (id) DO UPDATE SET code = $2", &[&id, &shared.code]).await?;
        Ok::<_, Fail>(())
    }
    .await;
    if let Err(e) = saved {
        return oops(&app, &s.page, e);
    }
    let body = html! {
        style { (maud::PreEscaped(STYLE)) }
        div.fleet {
            p { a href="/fleet/templates" { "Templates" } }
            h1 { "Published" }
            p { "It's on the market as " a href={ "/c/" (shared.code) } { code { (shared.code) } } ", version " (shared.version) ". " (shared.message) }
            p { "Run it on a server with " code { "from = \"" (shared.code) "\"" } "." }
        }
    };
    layout(&app, &s.page, "Published", "", body).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_keeps_the_setup_and_not_the_place() {
        let t: Table = toml::from_str("id = \"xmas\"\naddress = \"wss://x.example.org\"\nname = \"Christmas\"\nseason = [\"winter\"]\nweather = [\"snow\", \"fog\"]\nbase = \"none\"").unwrap();
        let k = kept(&t);
        assert!(k.get("id").is_none() && k.get("address").is_none());
        assert_eq!(k.get("season").and_then(|v| v.as_array()).map(|a| a.len()), Some(1));
        assert!(id_ok("christmas-2026") && !id_ok("Christmas") && !id_ok("") && !id_ok("a b"));
    }

    #[test]
    fn a_world_on_the_market_is_the_setup_and_nothing_a_server_owns() {
        let t: Table = toml::from_str("name = \"Christmas\"\nseed = 1225\nseason = \"winter\"\nweather = [\"snow\", \"fog\"]\nbase = \"none\"\ndanger = \"peaceful\"\nmode = \"survival\"\nops = [\"ada\"]\nbring = \"anyone\"\ncreations = [\"abcd-2345@3\", \"WXYZ2345\"]").unwrap();
        let f = world_files("christmas", &t).unwrap();
        let w: Table = toml::from_str(&f["world.toml"]).unwrap();
        assert_eq!((w["seed"].as_integer(), w["season"][0].as_str(), w["weather"][0].as_str(), w["base"].as_str()), (Some(1225), Some("winter"), Some("snow"), Some("none")));
        assert_eq!(w["weather"].as_array().map(|a| a.len()), Some(2), "a list of weather goes as a list");
        assert!(w.get("ops").is_none() && w.get("bring").is_none(), "a server's own settings never travel in a world");
        let c = w["creations"].as_array().unwrap();
        assert_eq!((c[0]["code"].as_str(), c[0]["version"].as_integer(), c[1].get("version").is_none()), (Some("ABCD2345"), Some(3), true));
        let m: Table = toml::from_str(&f["potluck.toml"]).unwrap();
        assert_eq!((m["kind"].as_str(), m["main"].as_str(), m["by"].as_str()), (Some("world"), Some("world.toml"), Some("Potluck")));
        let none: Table = toml::from_str("name = \"No seed\"").unwrap();
        assert!(world_files("x", &none).is_err(), "everyone has to get the same land");
    }

    #[test]
    fn an_import_goes_through_the_forms_checks() {
        let t = parse("name = \"Christmas\"\nseason = \"winter\"\nweather = \"snow\"\nbase = \"none\"\ncreations = [\"ABCD2345\"]\nid = \"nope\"").unwrap();
        assert_eq!(t["season"][0].as_str(), Some("winter"), "one word becomes a list of one");
        assert!(t.get("id").is_none(), "a world's id isn't a template's");
        assert_eq!(t.get("creations").and_then(|v| v.as_array()).map(|a| a.len()), Some(1));
        assert!(parse("season = \"monsoon\"").is_err(), "a bad choice is refused");
        assert!(parse("name = [").is_err());
    }
}
