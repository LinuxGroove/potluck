//! Creativity boards: what's played, starred, remixed and run the most, for
//! creations, shared worlds and games apart. Plays count once a day for each
//! player (`plays`), worlds count the creations they bring (`includes`) and
//! listed servers count each day a creation ran on them (`hosted`). Only
//! listed things count, and younger players see only what a moderator
//! checked for all ages.

use serde::Serialize;

use crate::db::{self, now, Creation};
use crate::market::{App, R};

/// What a board ranks.
pub const GROUPS: [(&str, &str); 3] = [("creations", "Creations"), ("worlds", "Worlds"), ("games", "Games")];

/// One board: a title and its top creations, each with its count.
#[derive(Clone, Debug, Serialize)]
pub struct Board {
    pub key: String,
    pub title: String,
    pub unit: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub creation: Creation,
    pub value: i64,
}

/// How many each board shows.
pub const TOP: i64 = 10;

impl App {
    /// The boards for one group: "creations" (everything but worlds and
    /// games), "worlds" or "games".
    pub fn boards(&self, group: &str, all_ages_only: bool) -> R<Vec<Board>> {
        let kinds = match group {
            "worlds" => "c.kind = 'world'",
            "games" => "c.kind = 'game'",
            _ => "c.kind NOT IN ('world', 'game')",
        };
        let ages = if all_ages_only { "AND EXISTS (SELECT 1 FROM versions v WHERE v.creation = c.id AND v.all_ages = 1 AND v.state = 'ok')" } else { "" };
        let week = now() / 86400 - 6;
        let mut list: Vec<(&str, &str, &str, String)> = vec![
            ("played", "Most played this week", "play", format!("(SELECT COUNT(*) FROM plays p WHERE p.creation = c.id AND p.day >= {week})")),
            ("stars", "Most starred", "star", "c.stars".into()),
            ("remixes", "Most remixed", "remix", "c.remixes".into()),
        ];
        if group == "creations" {
            list.push(("worlds", "In the most worlds and games", "world", "(SELECT COUNT(*) FROM includes i JOIN creations w ON w.id = i.world WHERE i.creation = c.id AND w.listing = 'listed')".into()));
            list.push(("hosted", "Run on the most servers this week", "server day", format!("(SELECT COUNT(*) FROM hosted h WHERE h.creation = c.id AND h.day >= {week})")));
        }
        let db = self.db();
        let mut out = vec![];
        for (key, title, unit, value) in list {
            let sql = format!("SELECT c.id, {value} AS n FROM creations c JOIN accounts a ON a.user_id = c.owner WHERE c.listing = 'listed' AND a.banned = 0 AND {kinds} {ages} AND {value} > 0 ORDER BY n DESC, c.updated DESC LIMIT {TOP}");
            let mut st = db.prepare(&sql)?;
            let ids: Vec<(i64, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
            let rows = ids.into_iter().filter_map(|(id, value)| db::creation(&db, id).ok().flatten().map(|c| if all_ages_only { c.checked() } else { c }).map(|creation| Row { creation, value })).collect();
            out.push(Board { key: key.into(), title: title.into(), unit: unit.into(), rows });
        }
        Ok(out)
    }

    /// How many listed worlds and games run a creation.
    pub fn worlds_running(&self, c: &Creation) -> i64 {
        self.db()
            .query_row("SELECT COUNT(*) FROM includes i JOIN creations w ON w.id = i.world WHERE i.creation = ?1 AND w.listing = 'listed'", [c.id], |r| r.get(0))
            .unwrap_or(0)
    }

    /// The creations a world or game runs, as the market knows them.
    pub fn world_runs(&self, world: &Creation) -> Vec<Creation> {
        db::creations_where(&self.db(), "JOIN includes i ON i.creation = c.id WHERE i.world = ?1 ORDER BY c.name", &[&world.id]).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::Words;
    use crate::config::Config;
    use crate::{codes, forgejo, identity, store};
    use crate::sql::params;

    fn app() -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("potluck-boards-{}", codes::new_code()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.data = dir.clone();
        cfg.store.kind = "folder".into();
        let http = reqwest::Client::new();
        let conn = db::open(&crate::testpg::database()).unwrap();
        let st = store::Store::new(&cfg, http.clone()).unwrap();
        let git = forgejo::Forgejo::new(&cfg.forgejo, http.clone());
        let ids = identity::Identity::new(&cfg.nakama, true, http.clone());
        let key = codes::signing_key(&dir).unwrap();
        (App::new(cfg, conn, git, st, ids, key, Words::parse("x"), reqwest::Client::new()), dir)
    }

    /// A listed creation of a kind, straight into the index.
    fn add(app: &App, code: &str, kind: &str, stars: i64) -> i64 {
        let db = app.db();
        db.query_row(
            "INSERT INTO creations (code, owner, slug, name, kind, about, licence, visibility, listing, latest, stars, created, updated) VALUES (?1, 'ada', ?1, ?1, ?2, '', 'CC0-1.0', 'everyone', 'listed', 1, ?3, 0, 0) RETURNING id",
            params![code, kind, stars],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn boards_rank_creations_worlds_and_games_apart() {
        let (app, dir) = app();
        app.db().execute("INSERT INTO accounts (user_id, handle, name, created) VALUES ('ada', 'ada', 'Ada', 0)", []).unwrap();
        let hopper = add(&app, "HOPPER", "creature", 1);
        let lamp = add(&app, "LAMP", "block", 5);
        let isle = add(&app, "ISLE", "world", 2);
        let race = add(&app, "RACE", "game", 0);
        let today = now() / 86400;
        {
            let db = app.db();
            // three players played the race this week, one long ago
            for (who, day) in [("a", today), ("b", today - 2), ("c", today), ("d", today - 30)] {
                db.execute("INSERT INTO plays (creation, who, day) VALUES (?1, ?2, ?3)", params![race, who, day]).unwrap();
            }
            db.execute("INSERT INTO plays (creation, who, day) VALUES (?1, 'a', ?2)", params![hopper, today]).unwrap();
            // both the world and the game run the hopper, the game the lamp too
            for (w, c) in [(isle, hopper), (race, hopper), (race, lamp)] {
                db.execute("INSERT INTO includes (world, creation) VALUES (?1, ?2)", params![w, c]).unwrap();
            }
            db.execute("INSERT INTO hosted (creation, who, day) VALUES (?1, 'server:1', ?2)", params![lamp, today]).unwrap();
        }
        let creations = app.boards("creations", false).unwrap();
        let board = |b: &[Board], key: &str| b.iter().find(|x| x.key == key).unwrap().rows.iter().map(|r| (r.creation.code.clone(), r.value)).collect::<Vec<_>>();
        assert_eq!(board(&creations, "stars"), vec![("LAMP".to_string(), 5), ("HOPPER".to_string(), 1)], "worlds and games aren't on the creations' boards");
        assert_eq!(board(&creations, "worlds"), vec![("HOPPER".to_string(), 2), ("LAMP".to_string(), 1)]);
        assert_eq!(board(&creations, "hosted"), vec![("LAMP".to_string(), 1)]);
        assert_eq!(board(&creations, "played"), vec![("HOPPER".to_string(), 1)]);
        let games = app.boards("games", false).unwrap();
        assert_eq!(board(&games, "played"), vec![("RACE".to_string(), 3)], "plays from this week only");
        assert!(games.iter().all(|b| b.key != "worlds"), "games aren't run in worlds");
        assert_eq!(board(&app.boards("worlds", false).unwrap(), "stars"), vec![("ISLE".to_string(), 2)]);
        // younger players see only what's checked for all ages: nothing yet
        assert!(app.boards("creations", true).unwrap().iter().all(|b| b.rows.is_empty()));
        let hopper_c = db::creation(&app.db(), hopper).unwrap().unwrap();
        assert_eq!(app.worlds_running(&hopper_c), 2);
        let race_c = db::creation(&app.db(), race).unwrap().unwrap();
        assert_eq!(app.world_runs(&race_c).len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }
}
