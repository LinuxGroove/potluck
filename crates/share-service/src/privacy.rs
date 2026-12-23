//! What each player lets others see and do: who may ask to be friends, who
//! sees that they're online and what they play, and who may join or invite
//! them. The market decides with these and sends nothing about someone who's
//! hidden, rather than asking a game to keep quiet.

use serde::{Deserialize, Serialize};

use crate::db::{self, now, Account};
use crate::market::{App, R};
use crate::sql::{params, Connection, OptionalExtension};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS privacy (
    account TEXT PRIMARY KEY REFERENCES accounts(user_id),
    says TEXT NOT NULL
);
-- people who were in a world together, both ways round, for asking them
CREATE TABLE IF NOT EXISTS played_with (
    a TEXT NOT NULL REFERENCES accounts(user_id),
    b TEXT NOT NULL REFERENCES accounts(user_id),
    at BIGINT NOT NULL,
    PRIMARY KEY (a, b)
);
"#;

/// Who may ask to be friends by username.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asks {
    #[default]
    Anyone,
    /// People they've played with.
    Played,
    /// Only with their friend code.
    Code,
}

/// Which friends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Friends {
    All,
    Close,
    Nobody,
}

/// Who may join them where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Joins {
    All,
    Close,
    /// All, and each is asked about first.
    Ask,
    Nobody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Privacy {
    /// Shows as offline to everyone until it's turned off.
    pub offline: bool,
    pub asks: Asks,
    pub online: Friends,
    pub playing: Friends,
    pub last_on: Friends,
    pub join: Joins,
    pub invite: Friends,
    /// Whether they've been asked who sees what they play: nobody does till then.
    pub asked: bool,
}

impl Default for Privacy {
    fn default() -> Self {
        Privacy { offline: false, asks: Asks::Anyone, online: Friends::All, playing: Friends::Nobody, last_on: Friends::Nobody, join: Joins::Ask, invite: Friends::All, asked: false }
    }
}

impl Privacy {
    /// Where a player under 13 starts: nobody, until a parent opens it up.
    pub fn young() -> Privacy {
        Privacy { offline: false, asks: Asks::Code, online: Friends::Nobody, playing: Friends::Nobody, last_on: Friends::Nobody, join: Joins::Nobody, invite: Friends::Nobody, asked: true }
    }
}

pub fn of(db: &Connection, a: &Account) -> R<Privacy> {
    let said: Option<String> = db.query_row("SELECT says FROM privacy WHERE account = ?1", [&a.user_id], |r| r.get(0)).optional()?;
    let start = if a.young { Privacy::young() } else { Privacy::default() };
    let mut p = said.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(start);
    // whatever a parent opens up, a child is only ever asked by code
    if a.young {
        p.asks = Asks::Code;
    }
    Ok(p)
}

/// Notes that two players were in a world together.
pub fn met(db: &Connection, a: &str, b: &str) -> R<()> {
    if a != b {
        db.execute("INSERT INTO played_with (a, b, at) VALUES (?1, ?2, ?3), (?2, ?1, ?3) ON CONFLICT (a, b) DO UPDATE SET at = excluded.at", params![a, b, now()])?;
    }
    Ok(())
}

/// Whether two players were in a world together in the last month.
pub fn have_met(db: &Connection, a: &str, b: &str) -> R<bool> {
    Ok(db.query_row("SELECT 1 FROM played_with WHERE a = ?1 AND b = ?2 AND at > ?3", params![a, b, now() - 30 * crate::limits::DAY], |_| Ok(())).optional()?.is_some())
}

impl App {
    pub fn privacy(&self, me: &Account) -> R<Privacy> {
        of(&self.db(), me)
    }

    pub fn set_privacy(&self, me: &Account, p: &Privacy) -> R<Privacy> {
        let db = self.db();
        let mut p = p.clone();
        p.asked = true;
        db.execute("INSERT INTO privacy (account, says) VALUES (?1, ?2) ON CONFLICT (account) DO UPDATE SET says = excluded.says", params![me.user_id, serde_json::to_string(&p).unwrap_or_default()])?;
        db::log(&db, &me.user_id, "privacy", "", "");
        self.privacy_changed(&db, me)?;
        of(&db, me)
    }
}
