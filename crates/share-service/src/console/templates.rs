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
                            td { a.btn href={ "/fleet/new?template=" (id) } { "Make a world" } " " a href={ "/fleet/templates/" (id) "/export" } { "Export" } }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_keeps_the_setup_and_not_the_place() {
        let t: Table = toml::from_str("id = \"xmas\"\naddress = \"wss://x.example.org\"\nname = \"Christmas\"\nseason = \"winter\"\nweather = \"snow\"\nbase = \"none\"").unwrap();
        let k = kept(&t);
        assert!(k.get("id").is_none() && k.get("address").is_none());
        assert_eq!(k.get("season").and_then(|v| v.as_str()), Some("winter"));
        assert!(id_ok("christmas-2026") && !id_ok("Christmas") && !id_ok("") && !id_ok("a b"));
    }

    #[test]
    fn an_import_goes_through_the_forms_checks() {
        let t = parse("name = \"Christmas\"\nseason = \"winter\"\nweather = \"snow\"\nbase = \"none\"\ncreations = [\"ABCD2345\"]\nid = \"nope\"").unwrap();
        assert_eq!(t.get("season").and_then(|v| v.as_str()), Some("winter"));
        assert!(t.get("id").is_none(), "a world's id isn't a template's");
        assert_eq!(t.get("creations").and_then(|v| v.as_array()).map(|a| a.len()), Some(1));
        assert!(parse("season = \"monsoon\"").is_err(), "a bad choice is refused");
        assert!(parse("name = [").is_err());
    }
}
