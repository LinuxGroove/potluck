//! Making a world from the console and changing a world's settings: a form
//! each, checked here, then a plan like any other (`console.rs`) that sends
//! the world's `[[world]]` table to its node. A setting left at "server's
//! own" isn't sent, so the node's server.toml decides it.

use axum::extract::{Form, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use maud::{html, Markup, PreEscaped};
use std::collections::HashMap;
use toml::{Table, Value as Toml};

use super::{ask, oops, staff, Plan, Staff, STYLE};
use crate::api::Shared;
use crate::db::now;
use crate::fleet::{Role, DOWN_AFTER};
use crate::market::Fail;
use crate::web::{error_page, layout, same_site};

/// What a choice list offers: (value, what it says).
type Choices = &'static [(&'static str, &'static str)];

const MODES: Choices = &[("survival", "Survival"), ("creative", "Creative"), ("choose", "Each player chooses")];
const DANGERS: Choices = &[("peaceful", "Peaceful"), ("gentle", "Gentle"), ("normal", "Normal"), ("hard", "Hard")];
const JOINS: Choices = &[("anyone", "Anyone"), ("signed-in", "Signed-in players"), ("list", "Only the handles below")];
const BRINGS: Choices = &[("nobody", "Nobody but ops"), ("signed-in", "Signed-in players"), ("anyone", "Anyone")];

/// What `season` and `weather` may name.
const SEASON_WORDS: &[&str] = &["spring", "summer", "autumn", "winter"];
const WEATHER_WORDS: &[&str] = &["clear", "cloudy", "rain", "thunder", "storm", "snow", "fog"];
const BASES: Choices = &[("all", "All of the base game's creations"), ("none", "None but the few a world needs"), ("only", "Only the ones listed below")];

const CHOICES: &[(&str, &str, Choices)] = &[("base", "Base game creations", BASES), ("mode", "Mode", MODES), ("danger", "Danger", DANGERS), ("join", "Who may join", JOINS), ("bring", "Who may bring creations", BRINGS)];

/// Yes-or-no settings.
const SWITCHES: &[(&str, &str)] = &[
    ("all_ages", "For all ages (younger players may come in)"),
    ("build", "Players may place and break blocks"),
    ("pvp", "Players can hurt each other"),
    ("keep_inventory", "Keep what you carry when you fall"),
    ("cheats", "Ops have their commands"),
    ("fire_spreads", "Fire spreads"),
    ("mob_griefing", "Creatures change the world"),
    ("teleport", "Teleporting from the map"),
    ("chat", "Chat"),
    ("screens", "Players' own screen creations"),
];

/// Lists of handles or codes, typed with spaces or commas between.
const LISTS: &[(&str, &str, &str)] = &[
    ("ops", "Ops (market handles)", "ada, sam"),
    ("allow", "May join, when it's only the handles listed", "ada, sam"),
    ("ban", "Banned handles", ""),
    ("creations", "Creations it always runs (market codes)", "ABCD2345"),
    ("season", "Seasons it has (one holds it; winter: snow everywhere)", "winter"),
    ("weather", "Weather it has (one holds it; several limit creations)", "snow, fog"),
    ("base_only", "Base creations that run, with Only (ids)", "farming, workbench"),
    ("base_off", "Base creations left out, with All (ids)", "boars, phoenix"),
];

/// "10m", "2h", "90s" or "0" (never).
fn a_time(s: &str) -> bool {
    let digits = s.trim_end_matches(['s', 'm', 'h']);
    !digits.is_empty() && digits.len() <= 6 && digits.chars().all(|c| c.is_ascii_digit()) && s.len() - digits.len() <= 1
}

/// A DNS name as typed (`world.example.org`, or with wss:// in front) as an
/// address, or "" when there's none.
pub fn address_of(typed: &str) -> Result<String, String> {
    let t = typed.trim().trim_end_matches('/').trim_end_matches('.').to_lowercase();
    let host = t.strip_prefix("wss://").or_else(|| t.strip_prefix("https://")).unwrap_or(&t);
    if host.is_empty() {
        return Ok(String::new());
    }
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if host.len() > 200 || !host.contains('.') || !host.split('.').all(label) {
        return Err("A DNS name reads like world.example.org.".into());
    }
    Ok(format!("wss://{host}"))
}

/// The settings the form says, as a `[[world]]` table without its id.
/// `kept` is what the world has now, for what the form doesn't show.
pub fn table_of(form: &HashMap<String, String>, kept: &Table) -> Result<Table, String> {
    let mut t = Table::new();
    let get = |k: &str| form.get(k).map(|v| v.trim()).unwrap_or("");
    for (key, label, max) in [("name", "The name", 40), ("about", "About", 200), ("time", "The time held", 20)] {
        let v = get(key);
        if v.chars().count() > max {
            return Err(format!("{label} is longer than {max} characters."));
        }
        if v.chars().any(|c| c.is_control()) {
            return Err(format!("{label} has characters that can't be shown."));
        }
        if !v.is_empty() {
            t.insert(key.into(), Toml::String(v.into()));
        }
    }
    for (key, label, choices) in CHOICES {
        match get(key) {
            "" => {}
            v if choices.iter().any(|(c, _)| *c == v) => drop(t.insert((*key).into(), Toml::String(v.into()))),
            _ => return Err(format!("{label}: pick one from the list.")),
        }
    }
    for (key, label) in SWITCHES {
        match get(key) {
            "" => {}
            "yes" => drop(t.insert((*key).into(), Toml::Boolean(true))),
            "no" => drop(t.insert((*key).into(), Toml::Boolean(false))),
            _ => return Err(format!("{label}: yes, no or the server's own.")),
        }
    }
    for (key, label, _) in LISTS {
        let items: Vec<Toml> = get(key).split([',', ' ', '\n', '\r']).map(|s| s.trim().trim_start_matches('@')).filter(|s| !s.is_empty()).map(|s| Toml::String(s.into())).collect();
        if items.len() > 200 || items.iter().any(|i| i.as_str().is_some_and(|s| s.len() > 40 || !s.chars().all(|c| c.is_alphanumeric() || "-_.@".contains(c)))) {
            return Err(format!("{label}: names with spaces or commas between them."));
        }
        let words = match *key { "season" => SEASON_WORDS, "weather" => WEATHER_WORDS, _ => &[] };
        if !words.is_empty() && items.iter().any(|i| !i.as_str().is_some_and(|s| words.contains(&s))) {
            return Err(format!("{label}: from {}.", words.join(", ")));
        }
        if !items.is_empty() {
            t.insert((*key).into(), Toml::Array(items));
        }
    }
    if t.get("join").and_then(|v| v.as_str()) == Some("list") && !t.contains_key("allow") {
        return Err("Say who may join, or pick another choice.".into());
    }
    let address = address_of(get("address"))?;
    if !address.is_empty() {
        t.insert("address".into(), Toml::String(address));
    }
    match get("max_players") {
        "" => {}
        v => match v.parse::<i64>() {
            Ok(n) if (1..=200).contains(&n) => drop(t.insert("max_players".into(), Toml::Integer(n))),
            _ => return Err("Most players at once is a number from 1 to 200.".into()),
        },
    }
    match get("sleep_after") {
        "" => {}
        "0" => drop(t.insert("sleep_after".into(), Toml::Integer(0))),
        v if a_time(v) => drop(t.insert("sleep_after".into(), Toml::String(v.into()))),
        _ => return Err("Sleep when empty is a time like 10m or 2h, or 0 to stay on.".into()),
    }
    match get("seed") {
        "" => {
            if let Some(seed) = kept.get("seed") {
                t.insert("seed".into(), seed.clone());
            }
        }
        v => match v.parse::<i64>() {
            Ok(n) if (0..1_000_000_000).contains(&n) => drop(t.insert("seed".into(), Toml::Integer(n))),
            _ => return Err("The seed is a whole number of up to 9 digits.".into()),
        },
    }
    Ok(t)
}

fn text_of(t: &Table, key: &str) -> String {
    match t.get(key) {
        Some(Toml::String(s)) => s.clone(),
        Some(Toml::Integer(i)) => i.to_string(),
        Some(Toml::Boolean(b)) => if *b { "yes".into() } else { "no".into() },
        Some(Toml::Array(a)) => a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

fn select(key: &str, label: &str, choices: &[(&str, &str)], now: &str) -> Markup {
    html! {
        label.field { span { (label) }
            select name=(key) {
                option value="" selected[now.is_empty()] { "Server's own" }
                @for (v, says) in choices { option value=(v) selected[now == *v] { (says) } }
            }
        }
    }
}

/// The settings' fields, filled with what the world has.
fn fields(t: &Table) -> Markup {
    html! {
        label.field { span { "Name players see" } input type="text" name="name" maxlength="40" value=(text_of(t, "name")) required; }
        label.field { span { "About (a line for the list)" } input type="text" name="about" maxlength="200" value=(text_of(t, "about")); }
        label.field { span { "DNS name (optional)" } input type="text" name="address" placeholder="world.example.org" autocapitalize="none" spellcheck="false" value=(text_of(t, "address").trim_start_matches("wss://")); }
        p.note { "Leave it empty and players reach the world through the Lobby, with nothing to add to DNS. To give it a name, first point the name's DNS record at the server that runs it; the certificate is fetched by itself." }
        div.grid {
            @for (key, label, choices) in CHOICES { (select(key, label, choices, &text_of(t, key))) }
            label.field { span { "Most players at once" } input type="number" name="max_players" min="1" max="200" placeholder="Server's own" value=(text_of(t, "max_players")); }
            label.field { span { "Sleep when empty for (0: never)" } input type="text" name="sleep_after" placeholder="10m" pattern="[0-9]+[smh]?" value=(text_of(t, "sleep_after")); }
        }
        h2 { "Rules" }
        div.grid {
            @for (key, label) in SWITCHES { (select(key, label, &[("yes", "Yes"), ("no", "No")], &text_of(t, key))) }
            label.field { span { "Hold the time (day, noon, night...)" } input type="text" name="time" maxlength="20" value=(text_of(t, "time")); }
        }
        h2 { "Players and creations" }
        p.note { a href="/fleet/creations" target="_blank" { "Find creations on the market" } " to get their codes. Add @ and a version (CODE@3) to hold the world to it." }
        @for (key, label, hint) in LISTS {
            label.field { span { (label) } input type="text" name=(key) placeholder=(hint) value=(text_of(t, key)); }
        }
    }
}

/// The form's second button: keep these settings as a template.
pub(super) fn template_box() -> Markup {
    html! {
        h2 { "Template" }
        p.note { "A template keeps these settings under a name, so a world like this one (Christmas, say) can be made again next year. It holds the setup, never the land or the players." }
        label.field { span { "Template name (lowercase letters, digits and dashes)" } input type="text" name="template" maxlength="32" pattern="[a-z0-9\\-]*" autocapitalize="none"; }
        button.btn type="submit" formaction="/fleet/templates/save" formnovalidate { "Save as a template" }
    }
}

struct NodeChoice {
    name: String,
    address: String,
    paths: bool,
    up: bool,
}

async fn nodes(s: &Staff) -> Result<Vec<NodeChoice>, Fail> {
    let c = s.fleet.pool.get().await?;
    let t = now();
    Ok(c.query("SELECT name, address, COALESCE((capacity->>'paths')::BOOL, false), last_seen FROM fleet_nodes WHERE NOT retired ORDER BY name", &[])
        .await?
        .iter()
        .map(|r| NodeChoice { name: r.get(0), address: r.get(1), paths: r.get(2), up: t - r.get::<_, i64>(3) <= DOWN_AFTER })
        .collect())
}

pub(super) async fn new_page(State(app): State<Shared>, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let list = match nodes(&s).await {
        Ok(l) => l,
        Err(e) => return oops(&app, &s.page, e),
    };
    // a new world starts as a gentle survival one that isn't for all ages
    // until someone says it is
    let mut start: Table = [("mode", Toml::String("survival".into())), ("danger", Toml::String("gentle".into())), ("all_ages", Toml::Boolean(false))].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    // a template fills the form with its settings
    let from = q.get("template").map(|t| t.trim()).filter(|t| !t.is_empty());
    if let Some(t) = from {
        match super::templates::latest(&s, t).await {
            Ok(Some((_, tbl))) => start = tbl,
            Ok(None) => return error_page(&app, &s.page, 404, "The fleet has no template by that name."),
            Err(e) => return oops(&app, &s.page, e),
        }
    }
    let body = html! {
        style { (PreEscaped(STYLE)) }
        div.fleet {
            p { a href="/fleet" { "Fleet" } }
            h1 { "New world" }
            form.sheet method="post" action="/fleet/new" {
                label.field { span { "Which server runs it" }
                    select name="node" required {
                        @for n in &list {
                            option value=(n.name) disabled[!n.up] { (n.name) " (" (n.address) ")" @if !n.up { ", down" } @else if !n.paths { ", needs a DNS name" } }
                        }
                    }
                }
                label.field { span { "Id (lowercase letters, digits and dashes; it can't be changed)" } input type="text" name="id" maxlength="32" pattern="[a-z0-9\\-]+" autocapitalize="none" required; }
                (fields(&start))
                label.field { span { "Seed (empty: the usual island)" } input type="number" name="seed" min="0" max="999999999"; }
                button.btn type="submit" { "Make the world…" }
                (template_box())
            }
        }
    };
    layout(&app, &s.page, "New world", "", body).into_response()
}

pub(super) async fn new_world(State(app): State<Shared>, h: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let get = |k: &str| form.get(k).map(|v| v.trim()).unwrap_or("").to_string();
    let bad = |m: &str| error_page(&app, &s.page, 400, m);
    let (id, node) = (get("id"), get("node"));
    if id.is_empty() || id.len() > 32 || id == "lobby" || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return bad("The id is up to 32 lowercase letters, digits and dashes, and not \"lobby\".");
    }
    if get("name").is_empty() {
        return bad("Give the world a name.");
    }
    match s.fleet.world_id_used(&id).await {
        Ok(false) => {}
        Ok(true) => return bad("A world has had that id already; pick another, so it doesn't pick up the old one's save."),
        Err(e) => return oops(&app, &s.page, e),
    }
    let list = match nodes(&s).await {
        Ok(l) => l,
        Err(e) => return oops(&app, &s.page, e),
    };
    let Some(n) = list.iter().find(|n| n.name == node) else { return bad("Pick a server from the list.") };
    if !n.up {
        return bad("That server isn't answering, so it can't start a world now.");
    }
    let mut t = match table_of(&form, &Table::new()) {
        Ok(t) => t,
        Err(e) => return bad(&e),
    };
    if !t.contains_key("address") && !n.paths {
        return bad("That server can't reach a world without a DNS name yet (world_paths = true in its server.toml).");
    }
    t.insert("id".into(), Toml::String(id.clone()));
    let p = Plan { what: "create".into(), world: id, to: node, settings: t.to_string(), ..Default::default() };
    ask(&app, &s, p).await
}

/// A world's id, its settings as its node last said, and its name.
async fn current(s: &Staff, id: &str) -> Result<Option<(String, Table)>, Fail> {
    let c = s.fleet.pool.get().await?;
    let Some(r) = c.query_opt("SELECT name, tbl FROM fleet_worlds WHERE id = $1 AND NOT removed", &[&id]).await? else { return Ok(None) };
    let tbl: String = r.get(1);
    let mut t: Table = toml::from_str(&tbl).unwrap_or_default();
    t.entry("name").or_insert_with(|| Toml::String(r.get(0)));
    Ok(Some((r.get(0), t)))
}

const NO_LOBBY: &str = "The Lobby a server makes has no settings of its own. Its name is [lobby] name in that server's server.toml.";

pub(super) async fn settings_page(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if id == "lobby" {
        return error_page(&app, &s.page, 400, NO_LOBBY);
    }
    let (name, t) = match current(&s, &id).await {
        Ok(Some(x)) => x,
        Ok(None) => return error_page(&app, &s.page, 404, "The fleet has no world by that name."),
        Err(e) => return oops(&app, &s.page, e),
    };
    let body = html! {
        style { (PreEscaped(STYLE)) }
        div.fleet {
            p { a href="/fleet" { "Fleet" } " / " a href={ "/fleet/w/" (id) } { (name) } }
            h1 { "Settings: " (name) }
            p.note { "\"Server's own\" leaves a setting to the node's server.toml. Saving restarts the world if it's running." }
            form.sheet method="post" action={ "/fleet/w/" (id) "/settings" } {
                (fields(&t))
                button.btn type="submit" { "Save…" }
                (template_box())
            }
        }
    };
    layout(&app, &s.page, &format!("Settings: {name}"), "", body).into_response()
}

pub(super) async fn save_settings(State(app): State<Shared>, h: HeaderMap, Path(id): Path<String>, Form(form): Form<HashMap<String, String>>) -> Response {
    if let Err(r) = same_site(&app, &h) {
        return r;
    }
    let s = match staff(&app, &h, Role::Admin).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if id == "lobby" {
        return error_page(&app, &s.page, 400, NO_LOBBY);
    }
    let old = match current(&s, &id).await {
        Ok(Some((_, t))) => t,
        Ok(None) => return error_page(&app, &s.page, 404, "The fleet has no world by that name."),
        Err(e) => return oops(&app, &s.page, e),
    };
    let mut t = match table_of(&form, &old) {
        Ok(t) => t,
        Err(e) => return error_page(&app, &s.page, 400, &e),
    };
    t.insert("id".into(), Toml::String(id.clone()));
    let p = Plan { what: "configure".into(), world: id, settings: t.to_string(), text: changes(&old, &t), ..Default::default() };
    ask(&app, &s, p).await
}

/// What saving changes, in words: "danger: hard → gentle".
pub fn changes(old: &Table, new: &Table) -> String {
    let say = |t: &Table, k: &str| {
        let v = text_of(t, k);
        if v.is_empty() { "server's own".to_string() } else { v }
    };
    let keys: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).filter(|k| !matches!(k.as_str(), "id" | "port" | "folder")).collect();
    keys.into_iter()
        // only what the console may set: the rest stays as it is
        .filter(|k| CHOICES.iter().any(|c| c.0 == k.as_str()) || SWITCHES.iter().any(|c| c.0 == k.as_str()) || LISTS.iter().any(|c| c.0 == k.as_str()) || ["name", "about", "address", "time", "max_players", "sleep_after", "seed"].contains(&k.as_str()))
        .filter(|k| say(old, k) != say(new, k))
        .map(|k| format!("{k}: {} → {}", say(old, k), say(new, k)))
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn the_form_reads_into_a_world_table() {
        let f = form(&[("name", "Sky Isles"), ("mode", "creative"), ("danger", ""), ("chat", "no"), ("ops", "@ada, sam"), ("max_players", "20"), ("sleep_after", "0"), ("id", "not-taken-from-here"), ("port", "22")]);
        let kept: Table = toml::from_str("seed = 7").unwrap();
        let t = table_of(&f, &kept).unwrap();
        let want: Table = toml::from_str("name = \"Sky Isles\"\nmode = \"creative\"\nchat = false\nops = [\"ada\", \"sam\"]\nmax_players = 20\nsleep_after = 0\nseed = 7").unwrap();
        assert_eq!(t, want);
        assert_eq!(changes(&want, &want), "");
        let mut other = want.clone();
        other.remove("chat");
        assert_eq!(changes(&want, &other), "chat: no → server's own");
    }

    #[test]
    fn a_dns_name_is_optional() {
        assert_eq!(address_of("").unwrap(), "");
        assert_eq!(address_of(" Sky.Example.org. ").unwrap(), "wss://sky.example.org");
        assert_eq!(address_of("wss://sky.example.org/").unwrap(), "wss://sky.example.org");
        for bad in ["sky", "sky.example.org:80", "a b.org", "-a.org", "x.org/path"] {
            assert!(address_of(bad).is_err(), "{bad}");
        }
        assert!(!table_of(&form(&[("name", "A")]), &Table::new()).unwrap().contains_key("address"));
    }

    #[test]
    fn a_bad_form_says_why() {
        for bad in [("mode", "hardcore"), ("chat", "maybe"), ("max_players", "0"), ("sleep_after", "soon"), ("ops", "a\"b"), ("seed", "-1"), ("join", "list"), ("name", "a\nb")] {
            assert!(table_of(&form(&[bad]), &Table::new()).is_err(), "{bad:?}");
        }
    }
}
