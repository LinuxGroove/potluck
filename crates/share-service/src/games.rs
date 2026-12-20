//! The game catalog: mini games defined once, like a world but with only the
//! settings a game has, and deployed to a node as a separate step, now or at
//! a time staff plan (docs/minigame-schedule.md). A definition is kept as a
//! `[[world]]` table (versioned, like a template); deploying it asks a node
//! to make the game's pool of copies, and nothing else about the game changes
//! until the plan or staff open it.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use toml::{Table, Value as Toml};

use crate::db::now;
use crate::fleet::{Fleet, DOWN_AFTER};
use crate::market::{fail, R};

/// Base games that are mini games; any other game is a market code.
pub const BASE_GAMES: &[&str] = &["bedwars", "skywars", "buildbattle", "wrangle", "trapsmith", "zone-rush"];

/// How long a planned deploy waits for its node to come back before it gives up.
pub const DEPLOY_PATIENCE: i64 = 600;

/// A game's id: lowercase letters, digits and dashes, and never "lobby".
pub fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id != "lobby" && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !id.starts_with('-') && !id.ends_with('-')
}

fn clean(v: &str, max: usize, label: &str) -> Result<String, String> {
    let v = v.trim();
    if v.chars().count() > max {
        return Err(format!("{label} is longer than {max} characters."));
    }
    if v.chars().any(|c| c.is_control()) {
        return Err(format!("{label} has characters that can't be shown."));
    }
    Ok(v.to_string())
}

fn number(form: &HashMap<String, String>, key: &str, label: &str, lo: i64, hi: i64) -> Result<Option<i64>, String> {
    match form.get(key).map(|v| v.trim()).unwrap_or("") {
        "" => Ok(None),
        v => match v.parse::<i64>() {
            Ok(n) if (lo..=hi).contains(&n) => Ok(Some(n)),
            _ => Err(format!("{label} is a number from {lo} to {hi}.")),
        },
    }
}

/// One knob line, "bedwars.min = 4": its creation, knob and value.
fn knob_line(line: &str) -> Result<(String, String, Toml), String> {
    let bad = || format!("\"{line}\": write a knob as creation.knob = value, like bedwars.min = 4.");
    let (key, value) = line.split_once('=').ok_or_else(bad)?;
    let (creation, knob) = key.trim().split_once('.').ok_or_else(bad)?;
    let word = |s: &str| !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
    if !word(creation) || !word(knob) {
        return Err(bad());
    }
    let v = value.trim();
    let value = match v {
        "true" => Toml::Boolean(true),
        "false" => Toml::Boolean(false),
        _ => match v.parse::<i64>() {
            Ok(n) => Toml::Integer(n),
            Err(_) => match v.parse::<f64>() {
                Ok(f) if f.is_finite() => Toml::Float(f),
                _ => return Err(bad()),
            },
        },
    };
    Ok((creation.to_string(), knob.to_string(), value))
}

/// The `[[world]]` table a game form says. Only game settings: where it runs
/// is chosen when it's deployed, and its copies' ports there.
pub fn table_of(form: &HashMap<String, String>) -> Result<Table, String> {
    let get = |k: &str| form.get(k).map(|v| v.trim()).unwrap_or("");
    let id = get("id");
    if !id_ok(id) {
        return Err("The id is up to 24 lowercase letters, digits and dashes, and not \"lobby\".".into());
    }
    let name = clean(get("name"), 40, "The name")?;
    if name.is_empty() {
        return Err("Give the game a name.".into());
    }
    let mut t = Table::new();
    t.insert("id".into(), Toml::String(id.into()));
    t.insert("name".into(), Toml::String(name));
    let about = clean(get("about"), 200, "About")?;
    if !about.is_empty() {
        t.insert("about".into(), Toml::String(about));
    }
    // what it plays: a base game, or a creation from the market
    let (base, code) = (get("base_game"), get("code"));
    let owner = match (base.is_empty(), code.is_empty()) {
        (true, true) => return Err("Say which game it is: a base game's id, or a creation's market code.".into()),
        (false, false) => return Err("A game is a base game or a market code, not both.".into()),
        (false, true) => {
            if !base.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                return Err("A base game's id is lowercase letters, digits and dashes.".into());
            }
            t.insert("base".into(), Toml::String("only".into()));
            t.insert("base_only".into(), Toml::Array(vec![Toml::String(base.into())]));
            t.insert("land".into(), Toml::String("void".into()));
            t.insert("time".into(), Toml::String("noon".into()));
            Some(base.to_string())
        }
        (true, false) => {
            if code.len() > 40 || !code.chars().all(|c| c.is_ascii_alphanumeric() || "@-_.".contains(c)) {
                return Err("A market code is letters and digits, with @ and a version to hold it.".into());
            }
            t.insert("game".into(), Toml::String(code.into()));
            None
        }
    };
    if let Some(l) = Some(get("land")).filter(|l| !l.is_empty()) {
        if !["void", "world"].contains(&l) {
            return Err("Land is void or world.".into());
        }
        t.insert("land".into(), Toml::String(l.into()));
    }
    let time = clean(get("time"), 20, "The time held")?;
    if !time.is_empty() {
        t.insert("time".into(), Toml::String(time));
    }
    let copies = number(form, "copies", "Copies", 1, 16)?.unwrap_or(3);
    let warm = number(form, "warm", "Warm copies", 0, 16)?.unwrap_or(1);
    if warm > copies {
        return Err("There can't be more warm copies than copies.".into());
    }
    t.insert("copies".into(), Toml::Integer(copies));
    t.insert("warm".into(), Toml::Integer(warm));
    // the pool's own id is its group, so a game of one copy is still a game
    t.insert("group".into(), Toml::String(id.into()));
    if let Some(n) = number(form, "max_players", "Most players in a copy", 1, 200)? {
        t.insert("max_players".into(), Toml::Integer(n));
    }
    match get("sleep_after") {
        "" => {}
        "0" => drop(t.insert("sleep_after".into(), Toml::Integer(0))),
        v if v.trim_end_matches(['s', 'm', 'h']).chars().all(|c| c.is_ascii_digit()) && !v.trim_end_matches(['s', 'm', 'h']).is_empty() && v.len() <= 7 => drop(t.insert("sleep_after".into(), Toml::String(v.into()))),
        _ => return Err("Cool-down is a time like 10m or 2h, or 0 to stay on.".into()),
    }
    match get("all_ages") {
        "" => {}
        "yes" => drop(t.insert("all_ages".into(), Toml::Boolean(true))),
        "no" => drop(t.insert("all_ages".into(), Toml::Boolean(false))),
        _ => return Err("For all ages: yes, no or the node's own.".into()),
    }
    if let Some(n) = number(form, "order", "Place in the Lobby", -1000, 1000)? {
        t.insert("order".into(), Toml::Integer(n));
    }
    let colour = clean(get("color"), 12, "Color")?;
    if !colour.is_empty() {
        if !colour.starts_with('#') || colour.len() != 7 || !colour[1..].chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("A color is #rrggbb.".into());
        }
        t.insert("color".into(), Toml::String(colour));
    }
    // players: min and max for a base game's own knobs, then any others
    let mut knobs: std::collections::BTreeMap<String, Table> = Default::default();
    for (key, label) in [("min", "Fewest players to start"), ("max", "Most players in a round")] {
        if let Some(n) = number(form, key, label, 1, 200)? {
            let Some(o) = &owner else { return Err(format!("{label} sets a knob of a base game. For a market game, write its knob below, like its-id.{key} = {n}.")) };
            knobs.entry(o.clone()).or_default().insert(key.into(), Toml::Integer(n));
        }
    }
    if let (Some(a), Some(b)) = (knobs.values().find_map(|k| k.get("min")), knobs.values().find_map(|k| k.get("max"))) {
        if a.as_integer() > b.as_integer() {
            return Err("The fewest players can't be more than the most.".into());
        }
    }
    let lines: Vec<&str> = get("knobs").lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    if lines.len() > 30 {
        return Err("That's more than 30 knobs.".into());
    }
    for l in lines {
        let (creation, knob, v) = knob_line(l)?;
        knobs.entry(creation).or_default().insert(knob, v);
    }
    if !knobs.is_empty() {
        t.insert("knobs".into(), Toml::Table(knobs.into_iter().map(|(k, v)| (k, Toml::Table(v))).collect()));
    }
    Ok(t)
}

fn text_of(t: &Table, key: &str) -> String {
    match t.get(key) {
        Some(Toml::String(s)) => s.clone(),
        Some(Toml::Integer(i)) => i.to_string(),
        Some(Toml::Boolean(b)) => if *b { "yes".into() } else { "no".into() },
        _ => String::new(),
    }
}

/// A saved table as the form shows it: the same fields, as text.
pub fn form_of(t: &Table) -> HashMap<String, String> {
    let mut f: HashMap<String, String> = HashMap::new();
    for k in ["id", "name", "about", "land", "time", "copies", "warm", "max_players", "sleep_after", "all_ages", "order", "color"] {
        f.insert(k.into(), text_of(t, k));
    }
    if let Some(Toml::String(g)) = t.get("game") {
        f.insert("code".into(), g.clone());
    }
    if let Some(Toml::Array(a)) = t.get("base_only") {
        f.insert("base_game".into(), a.first().and_then(|v| v.as_str()).unwrap_or("").to_string());
    }
    let owner = f.get("base_game").cloned().unwrap_or_default();
    let mut rest = vec![];
    if let Some(Toml::Table(k)) = t.get("knobs") {
        for (creation, knobs) in k {
            let Some(knobs) = knobs.as_table() else { continue };
            for (knob, v) in knobs {
                if *creation == owner && (knob == "min" || knob == "max") {
                    f.insert(knob.clone(), v.to_string());
                } else {
                    rest.push(format!("{creation}.{knob} = {v}"));
                }
            }
        }
    }
    f.insert("knobs".into(), rest.join("\n"));
    f
}

/// One deploy: a game to a node, now or later.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deploy {
    pub id: i64,
    pub game: String,
    pub node: String,
    pub version: i32,
    pub at: i64,
    /// planned, done or failed
    pub state: String,
    pub note: String,
    pub by: String,
}

impl Fleet {
    /// Every game's newest definition: id, version, name and settings.
    pub async fn defs(&self) -> R<Vec<(String, i32, String, Table)>> {
        let c = self.pool.get().await?;
        let rows = c.query("SELECT DISTINCT ON (id) id, version, name, tbl FROM fleet_game_defs ORDER BY id, version DESC", &[]).await?;
        Ok(rows.iter().map(|r| (r.get(0), r.get(1), r.get(2), toml::from_str(&r.get::<_, String>(3)).unwrap_or_default())).collect())
    }

    pub async fn def(&self, id: &str) -> R<Option<(i32, Table)>> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT version, tbl FROM fleet_game_defs WHERE id = $1 ORDER BY version DESC LIMIT 1", &[&id]).await?.map(|r| (r.get(0), toml::from_str(&r.get::<_, String>(1)).unwrap_or_default())))
    }

    /// Keeps a definition as the game's next version. Defining it changes
    /// nothing that runs: a deployed copy keeps the version it was made from.
    pub async fn save_def(&self, t: &Table, by: &str) -> R<i32> {
        let id = text_of(t, "id");
        if !id_ok(&id) {
            return fail(400, "the id is up to 24 lowercase letters, digits and dashes");
        }
        let name = text_of(t, "name");
        let c = self.pool.get().await?;
        // a game's id is its pool's id, so it can't be a world that's there already
        if c.query_opt("SELECT 1 FROM fleet_worlds WHERE id = $1 AND NOT removed", &[&id]).await?.is_some() {
            return fail(409, "a world has that id already");
        }
        let v: i32 = c.query_one("SELECT COALESCE(MAX(version), 0)::INT + 1 FROM fleet_game_defs WHERE id = $1", &[&id]).await?.get(0);
        c.execute("INSERT INTO fleet_game_defs (id, version, name, tbl, by_staff, created) VALUES ($1,$2,$3,$4,$5,$6)", &[&id, &v, &name, &t.to_string(), &by, &now()]).await?;
        Ok(v)
    }

    /// Whether the game has copies on a node now, and which node.
    pub async fn deployed_on(&self, game: &str) -> R<Option<String>> {
        let c = self.pool.get().await?;
        Ok(c.query_opt("SELECT node FROM fleet_worlds WHERE NOT removed AND (id = $1 OR tbl LIKE $2) LIMIT 1", &[&game, &format!("%group = \"{game}\"%")]).await?.map(|r| r.get(0)))
    }

    /// Checks a deploy against the catalog and the fleet.
    pub async fn check_deploy(&self, game: &str, node: &str) -> R<Table> {
        let Some((_, t)) = self.def(game).await? else { return fail(404, format!("no game is defined as {game:?}")) };
        let c = self.pool.get().await?;
        let Some(n) = c.query_opt("SELECT last_seen, COALESCE((capacity->>'paths')::BOOL, false) FROM fleet_nodes WHERE name = $1 AND NOT retired", &[&node]).await? else {
            return fail(404, "no such node");
        };
        drop(c);
        if let Some(on) = self.deployed_on(game).await? {
            return fail(409, format!("{game} runs on {on} already; take its copies off the list there first"));
        }
        let copies = t.get("copies").and_then(|c| c.as_integer()).unwrap_or(1).max(1);
        for i in 1..=copies {
            let id = if copies > 1 { format!("{game}-{i}") } else { game.to_string() };
            if self.world_id_used(&id).await? {
                return fail(409, format!("a world has had the id {id} already, so its old save would be picked up"));
            }
        }
        let _ = n;
        Ok(t)
    }

    /// Deploys a game to a node: the node is asked to make the pool, which
    /// shows up in the registry as its copies report in. The game stays
    /// closed until the plan opens it or staff switch it to always on, so a
    /// mystery stays one.
    pub async fn deploy(&self, game: &str, node: &str, by: &str) -> R<i64> {
        let mut t = self.check_deploy(game, node).await?;
        let c = self.pool.get().await?;
        let up: i64 = c.query_one("SELECT last_seen FROM fleet_nodes WHERE name = $1", &[&node]).await?.get(0);
        if now() - up > DOWN_AFTER {
            return fail(409, format!("{node} isn't answering, so it can't start a game now"));
        }
        t.insert("id".into(), Toml::String(game.into()));
        let id: i64 = c
            .query_one("INSERT INTO fleet_actions (node, kind, world, tbl, by_staff, created) VALUES ($1,'create',$2,$3,$4,$5) RETURNING id", &[&node, &game, &t.to_string(), &by, &now()])
            .await?
            .get(0);
        // closed until opened: a game follows the plan when there's none yet
        c.execute("INSERT INTO fleet_games (game, mode) VALUES ($1,'schedule') ON CONFLICT (game) DO NOTHING", &[&game]).await?;
        c.execute("UPDATE fleet_games SET asserted = 0 WHERE game = $1", &[&game]).await?;
        Ok(id)
    }

    /// Plans a deploy for a time; `at` of now or earlier runs at the next pass.
    pub async fn plan_deploy(&self, game: &str, node: &str, at: i64, by: &str) -> R<i64> {
        self.check_deploy(game, node).await?;
        let c = self.pool.get().await?;
        let version: i32 = c.query_one("SELECT COALESCE(MAX(version), 0)::INT FROM fleet_game_defs WHERE id = $1", &[&game]).await?.get(0);
        if c.query_opt("SELECT 1 FROM fleet_deploys WHERE game = $1 AND state = 'planned' AND NOT cancelled", &[&game]).await?.is_some() {
            return fail(409, format!("{game} has a deploy planned already; remove it first"));
        }
        let r = c.query_one("INSERT INTO fleet_deploys (game, node, version, at, by_staff, created) VALUES ($1,$2,$3,$4,$5,$6) RETURNING id", &[&game, &node, &version, &at, &by, &now()]).await?;
        Ok(r.get(0))
    }

    pub async fn cancel_deploy(&self, id: i64) -> R<()> {
        let c = self.pool.get().await?;
        c.execute("UPDATE fleet_deploys SET cancelled = true WHERE id = $1 AND state = 'planned'", &[&id]).await?;
        Ok(())
    }

    /// Deploys not cancelled: planned ones first, then what's happened lately.
    pub async fn deploys(&self) -> R<Vec<Deploy>> {
        let c = self.pool.get().await?;
        let rows = c
            .query(
                "SELECT d.id, d.game, d.node, d.version, d.at, d.state, d.note, d.by_staff, a.done, a.ok, a.answer
                 FROM fleet_deploys d LEFT JOIN fleet_actions a ON a.id = d.action
                 WHERE NOT d.cancelled ORDER BY (d.state = 'planned') DESC, d.at DESC LIMIT 60",
                &[],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| {
                let (mut state, mut note): (String, String) = (r.get(5), r.get(6));
                // a deploy that ran: what the node said
                if state == "sent" {
                    match (r.get::<_, Option<i64>>(8), r.get::<_, Option<bool>>(9)) {
                        (Some(_), Some(true)) => state = "done".into(),
                        (Some(_), _) => {
                            state = "failed".into();
                            note = r.get::<_, Option<String>>(10).unwrap_or_default();
                        }
                        _ => state = "asked".into(),
                    }
                }
                Deploy { id: r.get(0), game: r.get(1), node: r.get(2), version: r.get(3), at: r.get(4), state, note, by: r.get(7) }
            })
            .collect())
    }

    /// Carries out the deploys whose time has come. A node that isn't
    /// answering gets ten minutes of grace before the deploy is given up.
    pub async fn run_deploys_at(&self, t: i64) -> R<()> {
        let c = self.pool.get().await?;
        let due = c.query("SELECT id, game, node, at, by_staff FROM fleet_deploys WHERE state = 'planned' AND NOT cancelled AND at <= $1 ORDER BY at, id", &[&t]).await?;
        drop(c);
        for r in due {
            let (id, game, node, at, by): (i64, String, String, i64, String) = (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4));
            let by = format!("{by} (planned)");
            match self.deploy(&game, &node, &by).await {
                Ok(action) => {
                    let c = self.pool.get().await?;
                    c.execute("UPDATE fleet_deploys SET state = 'sent', action = $2 WHERE id = $1", &[&id, &action]).await?;
                    let _ = self.audit("schedule", "deploy", &format!("{game} → {node}")).await;
                }
                Err(e) if e.status == 409 && t - at <= DEPLOY_PATIENCE && e.message.contains("answering") => {}
                Err(e) => {
                    let c = self.pool.get().await?;
                    c.execute("UPDATE fleet_deploys SET state = 'failed', note = $2 WHERE id = $1", &[&id, &e.message]).await?;
                }
            }
        }
        Ok(())
    }

    /// Games in the catalog that no copy runs yet, by id.
    pub async fn undeployed(&self) -> R<BTreeSet<String>> {
        let defs = self.defs().await?;
        let games = self.games().await?;
        Ok(defs.into_iter().map(|d| d.0).filter(|g| games.get(g).is_none_or(|g| g.members.is_empty())).collect())
    }
}

/// What a catalog plan will do, in words, for the preview.
pub async fn describe(f: &Fleet, what: &str, game: &str, node: &str, at: i64, settings: &str, id: i64) -> R<String> {
    match what {
        "game-save" => {
            let t: Table = toml::from_str(settings).map_err(|e| crate::market::Fail { status: 400, message: format!("that game doesn't read: {e}") })?;
            let old = f.def(game).await?;
            let copies = text_of(&t, "copies");
            let first = match &old {
                None => format!("Defines the game {} ({} copies). Nothing runs until it's deployed.", text_of(&t, "name"), copies),
                Some((v, _)) => format!("Saves {} as version {}. Copies that run keep what they were made from; the next deploy uses this.", text_of(&t, "name"), v + 1),
            };
            Ok(first)
        }
        "game-deploy" => {
            f.check_deploy(game, node).await?;
            let name = f.def(game).await?.map(|d| text_of(&d.1, "name")).unwrap_or_default();
            let when = if at > now() { format!("at {}", crate::console::utc(at)) } else { "now".to_string() };
            Ok(format!("Deploys {name} to {node} {when}: the node makes its copies and starts the warm ones. It stays closed to players until the schedule opens it or you switch it to always on."))
        }
        "deploy-cancel" => Ok("Takes that planned deploy off the schedule.".into()),
        _ => {
            let _ = id;
            Ok("Does nothing.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn a_base_game_form_becomes_a_pool_table() {
        let t = table_of(&form(&[("id", "bedwars"), ("name", "Bed Wars"), ("base_game", "bedwars"), ("copies", "3"), ("warm", "1"), ("min", "4"), ("max", "8"), ("all_ages", "yes"), ("knobs", "bedwars.lit = true\n")])).unwrap();
        let want: Table = toml::from_str(
            "id = \"bedwars\"\nname = \"Bed Wars\"\nbase = \"only\"\nbase_only = [\"bedwars\"]\nland = \"void\"\ntime = \"noon\"\ncopies = 3\nwarm = 1\ngroup = \"bedwars\"\nall_ages = true\n[knobs.bedwars]\nmin = 4\nmax = 8\nlit = true",
        )
        .unwrap();
        assert_eq!(t, want);
        // and the form reads it back
        let f = form_of(&t);
        assert_eq!((f["base_game"].as_str(), f["min"].as_str(), f["max"].as_str(), f["knobs"].as_str()), ("bedwars", "4", "8", "bedwars.lit = true"));
        assert_eq!(table_of(&f).unwrap(), want);
    }

    #[test]
    fn a_market_game_leaves_the_rest_to_the_node() {
        let t = table_of(&form(&[("id", "zone-rush"), ("name", "Zone Rush"), ("code", "ABCD2345@3")])).unwrap();
        assert_eq!(t.get("game").and_then(|g| g.as_str()), Some("ABCD2345@3"));
        assert_eq!(t.get("copies").and_then(|g| g.as_integer()), Some(3));
        assert!(!t.contains_key("land"), "the node's game defaults make it void");
        // min and max are a base game's knobs; a market game writes its own
        assert!(table_of(&form(&[("id", "x"), ("name", "X"), ("code", "ABCD2345"), ("min", "2")])).is_err());
        assert!(table_of(&form(&[("id", "x"), ("name", "X"), ("code", "ABCD2345"), ("knobs", "rush.min = 2")])).is_ok());
    }

    #[test]
    fn a_bad_form_says_why() {
        let ok = [("id", "g"), ("name", "G"), ("base_game", "bedwars")];
        let with = |extra: (&str, &str)| form(&ok.iter().copied().chain([extra]).collect::<Vec<_>>());
        for bad in [("copies", "0"), ("copies", "99"), ("warm", "5"), ("min", "9"), ("land", "moon"), ("all_ages", "maybe"), ("sleep_after", "soon"), ("color", "red"), ("knobs", "nope"), ("knobs", "a.b = [1]"), ("code", "ABCD2345")] {
            let mut f = with(bad);
            if bad.0 == "min" {
                f.insert("max".into(), "4".into());
            }
            if bad.0 == "warm" {
                f.insert("copies".into(), "2".into());
            }
            assert!(table_of(&f).is_err(), "{bad:?}");
        }
        assert!(table_of(&form(&[("id", "lobby"), ("name", "L"), ("base_game", "bedwars")])).is_err());
        assert!(table_of(&form(&[("id", "g"), ("name", "G")])).is_err(), "no game named");
    }

    use crate::fleet::{new_token, Beat, BeatWorld, Done};
    use serde_json::json;

    fn copies(ids: &[&str], game: &str) -> Beat {
        Beat {
            key: "k".into(),
            worlds: ids
                .iter()
                .map(|id| BeatWorld { id: id.to_string(), name: "Bed Wars".into(), state: "open".into(), address: format!("wss://{id}.example"), max: 8, all_ages: true, status: json!({ "players": 0 }), table: format!("id = \"{id}\"\ngroup = \"{game}\""), ..Default::default() })
                .collect(),
            ..Default::default()
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_game_is_defined_then_deployed_now_or_at_a_time() {
        let dir = std::env::temp_dir().join(format!("potluck-games-{}", new_token(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = Fleet::open(&crate::testpg::database(), &dir).await.unwrap();
        for q in ["DELETE FROM fleet_schedule", "DELETE FROM fleet_games", "DELETE FROM fleet_actions", "DELETE FROM fleet_worlds", "DELETE FROM fleet_nodes", "DELETE FROM fleet_game_defs", "DELETE FROM fleet_deploys", "DELETE FROM fleet_backups"] {
            f.pool.get().await.unwrap().execute(q, &[]).await.unwrap();
        }
        f.add_node("pot2").await.unwrap();
        f.heartbeat("pot2", &Beat { key: "k".into(), ..Default::default() }).await.unwrap();
        let t = table_of(&form(&[("id", "bedwars"), ("name", "Bed Wars"), ("base_game", "bedwars"), ("copies", "2"), ("warm", "1")])).unwrap();
        assert_eq!(f.save_def(&t, "ada").await.unwrap(), 1);
        assert_eq!(f.save_def(&t, "ada").await.unwrap(), 2, "each save is a version");
        // defined, so the plan can name it before any copy runs; nothing is public until one runs
        let games = f.games().await.unwrap();
        assert!(games["bedwars"].members.is_empty());
        assert_eq!(f.undeployed().await.unwrap().into_iter().collect::<Vec<_>>(), ["bedwars"]);
        let t0 = now();
        let slot = crate::schedule::Entry { id: 0, kind: crate::schedule::Kind::Slot, games: vec!["bedwars".into()], starts: t0 - 5, ends: 0, every: 0, live: 1, mystery: true, title: "Secret".into(), hint: String::new() };
        f.add_entry(&slot, "ada").await.unwrap();
        assert!(f.public_schedule_at(t0, 7).await.unwrap()["live"].as_array().unwrap().is_empty());
        // a wrong node, and a game nobody defined
        assert!(f.deploy("bedwars", "nowhere", "ada").await.is_err());
        assert!(f.deploy("skywars", "pot2", "ada").await.is_err());
        // planned for later: nothing is asked until its time, then the node is
        f.plan_deploy("bedwars", "pot2", t0 + 600, "ada").await.unwrap();
        assert!(f.plan_deploy("bedwars", "pot2", t0 + 700, "ada").await.is_err(), "one planned deploy at a time");
        f.run_deploys_at(t0 + 60).await.unwrap();
        let asked = |f: &Fleet| {
            let f = f.pool.clone();
            async move { f.get().await.unwrap().query("SELECT node, world, tbl FROM fleet_actions WHERE kind = 'create'", &[]).await.unwrap().iter().map(|r| (r.get::<_, String>(0), r.get::<_, String>(1), r.get::<_, String>(2))).collect::<Vec<_>>() }
        };
        assert!(asked(&f).await.is_empty());
        f.run_deploys_at(t0 + 601).await.unwrap();
        let made = asked(&f).await;
        assert_eq!(made.len(), 1);
        assert_eq!((made[0].0.as_str(), made[0].1.as_str()), ("pot2", "bedwars"));
        let tbl: Table = toml::from_str(&made[0].2).unwrap();
        assert_eq!(tbl.get("copies").and_then(|c| c.as_integer()), Some(2));
        assert_eq!(tbl.get("group").and_then(|c| c.as_str()), Some("bedwars"));
        assert_eq!(f.deploys().await.unwrap()[0].state, "asked");
        // the node answers and its copies report in: the game is deployed, and closed by the plan until it opens
        let id: i64 = f.pool.get().await.unwrap().query_one("SELECT id FROM fleet_actions WHERE kind = 'create'", &[]).await.unwrap().get(0);
        let mut beat = copies(&["bedwars-1", "bedwars-2"], "bedwars");
        beat.done = vec![Done { id: id as u64, ok: true, text: "bedwars is open".into() }];
        f.heartbeat("pot2", &beat).await.unwrap();
        assert_eq!(f.deploys().await.unwrap()[0].state, "done");
        assert_eq!(f.deployed_on("bedwars").await.unwrap().as_deref(), Some("pot2"));
        assert!(f.undeployed().await.unwrap().is_empty());
        assert!(f.deploy("bedwars", "pot2", "ada").await.is_err(), "already there");
        // a deploy that can't happen says why
        let mut other = t.clone();
        other.insert("id".into(), "skywars".into());
        other.insert("name".into(), "Sky Wars".into());
        f.save_def(&other, "ada").await.unwrap();
        f.pool.get().await.unwrap().execute("UPDATE fleet_nodes SET last_seen = 0", &[]).await.unwrap();
        f.plan_deploy("skywars", "pot2", t0, "ada").await.unwrap();
        f.run_deploys_at(t0 + 30).await.unwrap();
        assert_eq!(f.deploys().await.unwrap().iter().find(|d| d.game == "skywars").unwrap().state, "planned", "a node that's away gets time to come back");
        f.run_deploys_at(t0 + DEPLOY_PATIENCE + 30).await.unwrap();
        let d = f.deploys().await.unwrap().into_iter().find(|d| d.game == "skywars").unwrap();
        assert_eq!(d.state, "failed");
        assert!(d.note.contains("answering"), "{}", d.note);
        let _ = std::fs::remove_dir_all(dir);
    }
}
