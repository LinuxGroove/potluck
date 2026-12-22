//! Groups and rights. A group is a set of accounts the market knows by name
//! (the LinuxGroove team is one); a right is something an account may do or
//! wear in the game, given to one account or to a whole group. Today the
//! rights are `house_tags` (the LinuxGroove or Potluck tag on any torso,
//! carried by the LinuxGroove group) and `own_tag` (one account's own tag,
//! ever). The game never sees a group: it gets a signed tag pass built from
//! an account's rights (`tags.rs`).
//!
//! Who adds members: a group's admins, and nobody else (the LinuxGroove
//! group's admins are Kaden, Drew and Ken); the market's operator can also
//! do it from the command line, which is how the first admins are named.
//! A person who leaves a group loses what the group carried at once.

use crate::sql::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::db::{self, now, Account};
use crate::market::{fail, App, R};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS groups (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS group_members (
    grp TEXT NOT NULL REFERENCES groups(slug),
    account TEXT NOT NULL REFERENCES accounts(user_id),
    -- 'member' or 'admin'
    role TEXT NOT NULL,
    added_by TEXT NOT NULL,
    added BIGINT NOT NULL,
    PRIMARY KEY (grp, account)
);
CREATE INDEX IF NOT EXISTS group_members_by_account ON group_members(account);
CREATE TABLE IF NOT EXISTS rights (
    id BIGSERIAL PRIMARY KEY,
    -- 'account' or 'group'
    holder_kind TEXT NOT NULL,
    holder TEXT NOT NULL,
    -- 'own_tag' or 'house_tags'
    kind TEXT NOT NULL,
    -- what it is for: a tag id for own_tag, empty otherwise
    what TEXT NOT NULL DEFAULT '',
    granted_by TEXT NOT NULL,
    created BIGINT NOT NULL,
    UNIQUE (holder_kind, holder, kind, what)
);
"#;

/// The team's group.
pub const LINUXGROOVE: &str = "linuxgroove";
pub const OWN_TAG: &str = "own_tag";
pub const HOUSE_TAGS: &str = "house_tags";

/// Makes the groups the market always has: the LinuxGroove team, which
/// carries the house tags. Called every time the index opens.
pub fn seed(db: &Connection) -> crate::sql::Result<()> {
    db.execute("INSERT INTO groups (slug, name, created) VALUES (?1, 'LinuxGroove', ?2) ON CONFLICT DO NOTHING", params![LINUXGROOVE, now()])?;
    db.execute("INSERT INTO rights (holder_kind, holder, kind, what, granted_by, created) VALUES ('group', ?1, ?2, '', 'market', ?3) ON CONFLICT DO NOTHING", params![LINUXGROOVE, HOUSE_TAGS, now()])?;
    Ok(())
}

/// What an account's rights come to.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Rights {
    /// Slugs of the groups they're in.
    pub groups: Vec<String>,
    /// The id of their own tag, when they have the right to one.
    pub own_tag: Option<String>,
    /// The house tags may go on any torso.
    pub house_tags: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Member {
    pub handle: String,
    pub name: String,
    pub admin: bool,
    pub added: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct GroupPage {
    pub slug: String,
    pub name: String,
    pub members: Vec<Member>,
    /// The right's names this group carries.
    pub rights: Vec<String>,
}

pub fn is_admin(db: &Connection, group: &str, user: &str) -> crate::sql::Result<bool> {
    db.prepare_cached("SELECT 1 FROM group_members WHERE grp = ?1 AND account = ?2 AND role = 'admin'")?.exists(params![group, user])
}

fn group_exists(db: &Connection, group: &str) -> crate::sql::Result<bool> {
    db.prepare_cached("SELECT 1 FROM groups WHERE slug = ?1")?.exists([group])
}

impl App {
    /// An account's rights: its own, and every group's it's in. A banned
    /// account has none.
    pub fn rights_of(&self, who: &Account) -> R<Rights> {
        let db = self.db();
        rights_in(&db, who)
    }

    /// Adds someone to a group. `by` is the admin doing it, or `None` for
    /// the operator on the command line.
    pub fn group_add(&self, by: Option<&Account>, group: &str, handle: &str, admin: bool) -> R<Member> {
        let db = self.db();
        if !group_exists(&db, group)? {
            return fail(404, "there's no group with that name");
        }
        if let Some(by) = by {
            if !is_admin(&db, group, &by.user_id)? {
                return fail(403, "only the group's admins add members");
            }
        }
        let Some(them) = db::account_by_handle(&db, handle.trim().trim_start_matches('@'))? else {
            return fail(404, "nobody has that name on the market yet: they appear once they've opened the market from the game");
        };
        if them.banned {
            return fail(403, "that account can't join a group");
        }
        let by_id = by.map(|b| b.user_id.as_str()).unwrap_or("operator");
        // Making someone an admin is for admins and the operator too; a
        // member added again keeps the higher role.
        let role = if admin { "admin" } else { "member" };
        db.execute(
            "INSERT INTO group_members (grp, account, role, added_by, added) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(grp, account) DO UPDATE SET role = CASE WHEN excluded.role = 'admin' THEN 'admin' ELSE group_members.role END",
            params![group, them.user_id, role, by_id, now()],
        )?;
        db::log(&db, by_id, &format!("group_add:{group}"), &them.handle, role);
        Ok(Member { handle: them.handle, name: them.name, admin: is_admin(&db, group, &them.user_id)?, added: now() })
    }

    /// Takes someone out of a group. Admins remove members (and
    /// themselves); the operator removes anyone. A group keeps one admin.
    pub fn group_remove(&self, by: Option<&Account>, group: &str, handle: &str) -> R<()> {
        let db = self.db();
        let Some(them) = db::account_by_handle(&db, handle.trim().trim_start_matches('@'))? else { return fail(404, "nobody has that name on the market") };
        if let Some(by) = by {
            if !is_admin(&db, group, &by.user_id)? {
                return fail(403, "only the group's admins remove members");
            }
            let admins: i64 = db.query_row("SELECT COUNT(*) FROM group_members WHERE grp = ?1 AND role = 'admin'", [group], |r| r.get(0))?;
            if is_admin(&db, group, &them.user_id)? && admins <= 1 {
                return fail(409, "a group keeps at least one admin");
            }
        }
        let n = db.execute("DELETE FROM group_members WHERE grp = ?1 AND account = ?2", params![group, them.user_id])?;
        if n == 0 {
            return fail(404, "they aren't in that group");
        }
        db::log(&db, by.map(|b| b.user_id.as_str()).unwrap_or("operator"), &format!("group_remove:{group}"), &them.handle, "");
        Ok(())
    }

    /// A group's page for its members and admins.
    pub fn group_page(&self, who: &Account, group: &str) -> R<GroupPage> {
        let db = self.db();
        let Some(name) = db.query_row("SELECT name FROM groups WHERE slug = ?1", [group], |r| r.get::<_, String>(0)).optional()? else {
            return fail(404, "there's no group with that name");
        };
        let member: bool = db.prepare_cached("SELECT 1 FROM group_members WHERE grp = ?1 AND account = ?2")?.exists(params![group, who.user_id])?;
        if !member && !who.moderator {
            return fail(403, "that group's page is for its members");
        }
        let mut st = db.prepare("SELECT a.handle, a.name, m.role = 'admin', m.added FROM group_members m JOIN accounts a ON a.user_id = m.account WHERE m.grp = ?1 ORDER BY m.role, lower(a.name)")?;
        let members = st.query_map([group], |r| Ok(Member { handle: r.get(0)?, name: r.get(1)?, admin: r.get(2)?, added: r.get(3)? }))?.collect::<Result<Vec<_>, _>>()?;
        let mut st = db.prepare("SELECT DISTINCT kind FROM rights WHERE holder_kind = 'group' AND holder = ?1 ORDER BY kind")?;
        let rights = st.query_map([group], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(GroupPage { slug: group.to_string(), name, members, rights })
    }

    /// Every group, for the command line.
    pub fn groups_list(&self) -> R<Vec<GroupPage>> {
        let slugs: Vec<String> = {
            let db = self.db();
            let mut st = db.prepare("SELECT slug FROM groups ORDER BY slug")?;
            let rows = st.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            rows
        };
        let operator = Account { user_id: String::new(), handle: String::new(), name: String::new(), created: 0, beta: true, moderator: true, trusted: true, banned: false, about: String::new(), avatar: String::new(), named_on_web: false, young: false };
        slugs.iter().map(|s| self.group_page(&operator, s)).collect()
    }

    /// A moderator gives an account a right: today only `own_tag`, one tag
    /// ever, and the tag has to exist (`tags.rs` makes it).
    pub fn grant_own_tag(&self, db: &Connection, by: &str, owner: &str, tag: &str) -> R<()> {
        let have: Option<String> = db.query_row("SELECT what FROM rights WHERE holder_kind = 'account' AND holder = ?1 AND kind = ?2", params![owner, OWN_TAG], |r| r.get(0)).optional()?;
        if have.is_some() {
            return fail(409, "they already have their own tag: there's one each");
        }
        db.execute("INSERT INTO rights (holder_kind, holder, kind, what, granted_by, created) VALUES ('account', ?1, ?2, ?3, ?4, ?5)", params![owner, OWN_TAG, tag, by, now()])?;
        db::log(db, by, "grant:own_tag", owner, tag);
        Ok(())
    }

    /// Takes an account's own tag right away.
    pub fn revoke_own_tag(&self, db: &Connection, by: &str, owner: &str) -> R<()> {
        let n = db.execute("DELETE FROM rights WHERE holder_kind = 'account' AND holder = ?1 AND kind = ?2", params![owner, OWN_TAG])?;
        if n > 0 {
            db::log(db, by, "revoke:own_tag", owner, "");
        }
        Ok(())
    }
}

/// Rights from an open index, for callers that already hold it.
pub fn rights_in(db: &Connection, who: &Account) -> R<Rights> {
    if who.banned {
        return Ok(Rights::default());
    }
    let mut st = db.prepare("SELECT grp FROM group_members WHERE account = ?1 ORDER BY grp")?;
    let groups = st.query_map([&who.user_id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    let own_tag: Option<String> = db
        .query_row("SELECT what FROM rights WHERE holder_kind = 'account' AND holder = ?1 AND kind = ?2", params![who.user_id, OWN_TAG], |r| r.get(0))
        .optional()?;
    let mut house = db.prepare_cached("SELECT 1 FROM rights WHERE kind = ?1 AND ((holder_kind = 'account' AND holder = ?2) OR (holder_kind = 'group' AND holder IN (SELECT grp FROM group_members WHERE account = ?2)))")?.exists(params![HOUSE_TAGS, who.user_id])?;
    house = house && !who.banned;
    Ok(Rights { groups, own_tag, house_tags: house })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::checks::Words;
    use crate::config::Config;
    use crate::{codes, forgejo, identity, store};

    /// An app on a scratch folder, no git hosting needed.
    pub fn app() -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("potluck-groups-{}", codes::new_code()));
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

    pub fn account(app: &App, id: &str, moderator: bool) -> Account {
        app.db().execute("INSERT INTO accounts (user_id, handle, name, created, moderator) VALUES (?1, ?1, ?1, 0, ?2)", params![id, moderator]).unwrap();
        db::account(&app.db(), id).unwrap().unwrap()
    }

    #[test]
    fn the_team_group_carries_house_tags_and_only_its_admins_add_members() {
        let (app, dir) = app();
        let ken = account(&app, "ken", false);
        let ada = account(&app, "ada", false);
        let mo = account(&app, "mo", true);
        assert_eq!(app.rights_of(&ada).unwrap(), Rights::default());
        // the operator names the first admin
        app.group_add(None, LINUXGROOVE, "ken", true).unwrap();
        assert!(app.rights_of(&ken).unwrap().house_tags, "the team group carries the house tags");
        // a moderator isn't a group admin, and a plain member isn't either
        assert_eq!(app.group_add(Some(&mo), LINUXGROOVE, "ada", false).unwrap_err().status, 403);
        app.group_add(Some(&ken), LINUXGROOVE, "ada", false).unwrap();
        assert!(app.rights_of(&ada).unwrap().house_tags);
        assert_eq!(app.group_add(Some(&ada), LINUXGROOVE, "mo", false).unwrap_err().status, 403, "members don't add members");
        // leaving takes the group's rights at once
        app.group_remove(Some(&ken), LINUXGROOVE, "ada").unwrap();
        assert!(!app.rights_of(&ada).unwrap().house_tags);
        assert_eq!(app.group_remove(Some(&ken), LINUXGROOVE, "ken").unwrap_err().status, 409, "the last admin stays");
        assert_eq!(app.group_add(None, "nowhere", "ada", false).unwrap_err().status, 404);
        assert_eq!(app.group_add(None, LINUXGROOVE, "nobody", false).unwrap_err().status, 404);
        let page = app.group_page(&ken, LINUXGROOVE).unwrap();
        assert_eq!(page.members.len(), 1);
        assert_eq!(page.rights, vec![HOUSE_TAGS.to_string()]);
        assert_eq!(app.group_page(&ada, LINUXGROOVE).unwrap_err().status, 403, "outsiders can't look");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn one_own_tag_each_and_a_ban_takes_rights_away() {
        let (app, dir) = app();
        let ada = account(&app, "ada", false);
        {
            let db = app.db();
            app.grant_own_tag(&db, "mo", "ada", "ada-tag").unwrap();
            assert_eq!(app.grant_own_tag(&db, "mo", "ada", "second").unwrap_err().status, 409);
        }
        assert_eq!(app.rights_of(&ada).unwrap().own_tag.as_deref(), Some("ada-tag"));
        app.group_add(None, LINUXGROOVE, "ada", false).unwrap();
        let mut banned = ada.clone();
        banned.banned = true;
        assert_eq!(app.rights_of(&banned).unwrap(), Rights::default());
        let db = app.db();
        app.revoke_own_tag(&db, "mo", "ada").unwrap();
        drop(db);
        assert_eq!(app.rights_of(&ada).unwrap().own_tag, None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
