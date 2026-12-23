//! The market end to end against a real Forgejo: sharing, the closed beta,
//! the review queue, loading with signatures, a remix of a remix and its
//! family tree, a suggested change merged, reports, held versions, cloning
//! and signing in on the web. Set POTLUCK_TEST_FORGEJO (its address) and
//! POTLUCK_TEST_FORGEJO_TOKEN (an admin's token) to run it; without them it
//! says it was skipped. deploy/market/test.sh starts a Forgejo of its own.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::checks::Words;
use crate::config::Config;
use crate::market::App;
use crate::{codes, db, forgejo, identity, store};

struct Market {
    url: String,
    http: reqwest::Client,
    app: Arc<App>,
    dir: std::path::PathBuf,
    run: String,
}

impl Drop for Market {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn start() -> Option<Market> {
    let (Ok(fj), Ok(token)) = (std::env::var("POTLUCK_TEST_FORGEJO"), std::env::var("POTLUCK_TEST_FORGEJO_TOKEN")) else {
        eprintln!("skipped: set POTLUCK_TEST_FORGEJO and POTLUCK_TEST_FORGEJO_TOKEN (deploy/market/test.sh does)");
        return None;
    };
    // Forgejo outlives the test, so every run's makers have names of their own.
    let run = codes::new_code()[..5].to_lowercase();
    let dir = std::env::temp_dir().join(format!("potluck-share-test-{run}"));
    std::fs::create_dir_all(&dir).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut cfg = Config::default();
    cfg.public_url = url.clone();
    cfg.data = dir.clone();
    cfg.dev_accounts = true;
    cfg.forgejo.url = fj.trim_end_matches('/').to_string();
    cfg.forgejo.token = token;
    cfg.forgejo.email_domain = "test.invalid".into();
    cfg.store.kind = "folder".into();
    let http = reqwest::Client::new();
    let conn = db::open(&crate::testpg::database()).unwrap();
    let st = store::Store::new(&cfg, http.clone()).unwrap();
    let git = forgejo::Forgejo::new(&cfg.forgejo, http.clone());
    let ids = identity::Identity::new(&cfg.nakama, true, http.clone());
    let key = codes::signing_key(&dir).unwrap();
    let words = Words::parse("grumbleweed\nsnark*\n");
    let app = Arc::new(App::new(cfg, conn, git, st, ids, key, words, reqwest::Client::new()));
    // The base game's creations belong to Potluck's own account: each run
    // gets one of its own in git hosting.
    app.db().execute("INSERT INTO accounts (user_id, handle, name, created, beta, trusted) VALUES ('potluck', ?1, 'Potluck', 0, 1, 1)", [format!("potluck-{run}")]).unwrap();
    let router = crate::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    Some(Market { url, http, app, dir, run })
}

/// A player, as the game would be: a game server session (dev accounts
/// take `dev:ID:NAME`) and the name they chose.
struct Player {
    token: String,
    name: String,
    /// The game says its player is under 13.
    young: bool,
}

impl Market {
    fn player(&self, who: &str) -> Player {
        let name = format!("{who} {}", self.run);
        Player { token: format!("dev:{who}-{}:{name}", self.run), name, young: false }
    }

    async fn call(&self, p: Option<&Player>, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let mut r = self.http.request(method.parse().unwrap(), format!("{}{path}", self.url));
        if let Some(p) = p {
            r = r.bearer_auth(&p.token).header("x-potluck-name", &p.name);
            if p.young {
                r = r.header("x-potluck-young", "1");
            }
        }
        if let Some(b) = body {
            r = r.json(&b);
        }
        let res = r.send().await.unwrap();
        let status = res.status().as_u16();
        let text = res.text().await.unwrap();
        (status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    async fn page(&self, path: &str, cookie: Option<&str>) -> (u16, String) {
        let mut r = self.http.get(format!("{}{path}", self.url));
        if let Some(c) = cookie {
            r = r.header("cookie", c);
        }
        let res = r.send().await.unwrap();
        (res.status().as_u16(), res.text().await.unwrap())
    }

    async fn form(&self, path: &str, cookie: &str, fields: &[(&str, &str)]) -> reqwest::Response {
        let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
        self.http
            .post(format!("{}{path}", self.url))
            .header("cookie", cookie)
            .header("origin", &self.url)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .unwrap()
    }

    /// Loads a code as the game does: the manifest must carry the market's
    /// signature, and every file must match its hash.
    async fn load(&self, p: Option<&Player>, code: &str) -> (u16, BTreeMap<String, String>, Value) {
        let (status, v) = self.call(p, "GET", &format!("/api/c/{code}"), None).await;
        if status != 200 {
            return (status, BTreeMap::new(), v);
        }
        let (_, key) = self.call(None, "GET", "/api/key", None).await;
        let text = v["manifest"].as_str().unwrap();
        assert!(codes::verify(key["key"].as_str().unwrap(), text, v["signature"].as_str().unwrap()), "the manifest is signed by the market");
        assert!(!codes::verify(key["key"].as_str().unwrap(), &text.replace("\"version\"", "\"Version\""), v["signature"].as_str().unwrap()), "a changed manifest fails");
        let manifest: Value = serde_json::from_str(text).unwrap();
        let mut files = BTreeMap::new();
        for (path, f) in manifest["files"].as_object().unwrap() {
            let sha = f["sha256"].as_str().unwrap();
            let bytes = self.http.get(format!("{}/f/{sha}", self.url)).send().await.unwrap().bytes().await.unwrap();
            assert_eq!(codes::sha256_hex(&bytes), sha, "{path} matches its hash");
            files.insert(path.clone(), String::from_utf8(bytes.to_vec()).unwrap());
        }
        (status, files, manifest)
    }

    async fn web_session(&self, p: &Player, next: &str) -> (String, String) {
        let (status, v) = self.call(Some(p), "POST", "/api/signin", Some(json!({ "next": next }))).await;
        assert_eq!(status, 200, "{v}");
        let link = v["url"].as_str().unwrap().to_string();
        let res = self.http.get(&link).send().await.unwrap();
        assert_eq!(res.status().as_u16(), 303, "the link signs in and moves on");
        let to = res.headers()["location"].to_str().unwrap().to_string();
        let cookie = res.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
        let again = self.http.get(&link).send().await.unwrap();
        assert_eq!(again.status().as_u16(), 410, "a link works once");
        (cookie, to)
    }

    fn queue_item(&self, code: &str) -> i64 {
        self.app.db().query_row("SELECT q.id FROM queue q JOIN creations c ON c.id = q.creation WHERE c.code = ?1 AND q.open = 1 AND q.why != 'checks'", [code], |r| r.get(0)).unwrap()
    }
}

fn mossback_with(name: &str, by: &str, main_extra: &str) -> BTreeMap<String, String> {
    let mut files: BTreeMap<String, String> = crate::market::BASE.iter().find(|(id, _)| *id == "mossback").unwrap().1.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let mut toml: toml::Table = files["potluck.toml"].parse().unwrap();
    toml.insert("name".into(), name.into());
    toml.insert("by".into(), by.into());
    files.insert("potluck.toml".into(), toml::to_string_pretty(&toml).unwrap());
    let main = files.get_mut("main.luau").unwrap();
    main.push_str(main_extra);
    files
}

/// Sharing the same files again says nothing changed; sharing with force
/// saves the next version anyway, and every attempt is in the market's log.
#[tokio::test]
async fn a_forced_share_saves_a_version_when_nothing_changed() {
    let Some(m) = start().await else { return };
    m.app.seed_base().await.expect("the base creations");
    let ada = m.player("Force");
    let files = mossback_with(&format!("Forced {}", m.run), &ada.name, "\n-- first\n");
    let from = json!({ "base": "mossback", "version": 1 });
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "files": files, "visibility": "code", "from": from }))).await;
    assert_eq!(status, 200, "{s}");
    let code = s["code"].as_str().unwrap().to_string();
    let again = json!({ "code": code, "files": files, "visibility": "code" });
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(again.clone())).await;
    assert_eq!(status, 409, "{s}");
    assert!(s.to_string().contains("nothing has changed since version 1"), "{s}");
    let mut forced = again;
    forced["force"] = json!(true);
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(forced)).await;
    assert_eq!(status, 200, "{s}");
    assert_eq!(s["version"], 2, "{s}");
    let tries: i64 = m.app.db().query_row("SELECT count(*) FROM log WHERE actor = ?1 AND action IN ('share', 'share.refused')", [format!("dev-Force-{}", m.run)], |r| r.get(0)).unwrap();
    assert_eq!(tries, 3, "the two that worked and the one turned away are all logged");
}

#[tokio::test]
async fn the_market_end_to_end() {
    let Some(m) = start().await else { return };
    m.app.seed_base().await.expect("the base creations");
    let (_, base) = m.call(None, "GET", "/api/base", None).await;
    let moss = base["mossback"]["code"].as_str().expect("Mossback is on the market").to_string();
    let (status, _, manifest) = m.load(None, &moss).await;
    assert_eq!(status, 200);
    assert_eq!(manifest["name"], "Mossback");

    let ada = m.player("Ada");
    let bo = m.player("Bo");
    let mo = m.player("Mo");

    // A copy with nothing changed (only the name and maker are rewritten) isn't a remix: nothing is made.
    let copy = mossback_with(&format!("Copy {}", m.run), &ada.name, "");
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "files": copy, "visibility": "code", "from": { "base": "mossback", "version": 1 } }))).await;
    assert_eq!(status, 409, "{s}");
    assert!(s["error"].as_str().or(s["message"].as_str()).unwrap_or_default().contains("Change something first"), "{s}");
    let made: i64 = m.app.db().query_row("SELECT count(*) FROM creations WHERE owner = ?1", [format!("dev-Ada-{}", m.run)], |r| r.get(0)).unwrap();
    assert_eq!(made, 0, "no creation, no repository");
    let (_, page) = m.page(&format!("/c/{moss}?done=change"), None).await;
    assert!(page.contains("Change something first, then remix it"));

    // Ada remixes Mossback and shares it to Everyone, but isn't in the beta yet.
    let files = mossback_with(&format!("Mossy {}", m.run), &ada.name, "\n-- Ada's mossback is a little quicker\n");
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "files": files, "visibility": "everyone", "from": { "base": "mossback", "version": 1 } }))).await;
    assert_eq!(status, 200, "{s}");
    let ada_code = s["code"].as_str().unwrap().to_string();
    assert_eq!(s["listing"], "unlisted", "no invite: anyone with the code, not the market");
    assert!(s["message"].as_str().unwrap().contains("closed beta"), "{s}");
    assert_eq!(s["state"], "ok");

    // An invite lets Ada in; sharing again to Everyone waits for a moderator.
    let invite = m.app.make_invites("test", 1).unwrap().remove(0);
    let (status, _) = m.call(Some(&ada), "POST", "/api/invite", Some(json!({ "code": codes::pretty(&invite) }))).await;
    assert_eq!(status, 200);
    let (status, _) = m.call(Some(&bo), "POST", "/api/invite", Some(json!({ "code": invite }))).await;
    assert_eq!(status, 404, "an invite works once");
    let files = mossback_with(&format!("Mossy {}", m.run), &ada.name, "\n-- Ada's mossback is a little quicker\n-- and greener\n");
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "code": ada_code, "files": files, "visibility": "everyone", "note": "Greener" }))).await;
    assert_eq!(status, 200, "{s}");
    assert_eq!(s["version"], 2);
    assert_eq!(s["listing"], "waiting");
    let (status, page) = m.page("/?q=Mossy", None).await;
    assert_eq!(status, 200);
    assert!(!page.contains(&ada_code), "not on Explore before a moderator looks");

    // Mo is a moderator and lists it.
    m.call(Some(&mo), "GET", "/api/me", None).await;
    let mo_id = format!("dev-Mo-{}", m.run);
    m.app.db().execute("UPDATE accounts SET moderator = 1 WHERE user_id = ?1", [&mo_id]).unwrap();
    let mo_acct = db::account(&m.app.db(), &mo_id).unwrap().expect("Mo's account");
    m.app.decide(&mo_acct, m.queue_item(&ada_code), "list", "lovely").unwrap();
    let (_, page) = m.page(&format!("/?q=Mossy+{}", m.run), None).await;
    assert!(page.contains(&codes::pretty(&ada_code)), "on Explore once listed");

    let (status, ada_files, manifest) = m.load(Some(&bo), &ada_code).await;
    assert_eq!(status, 200);
    assert_eq!(manifest["version"], 2);
    assert_eq!(manifest["from"]["code"], moss, "the manifest says what it's a remix of");
    assert!(ada_files["main.luau"].contains("and greener"));

    // Bo remixes Ada's remix and changes it.
    let mut bo_files = ada_files.clone();
    let mut toml: toml::Table = bo_files["potluck.toml"].parse().unwrap();
    toml.insert("name".into(), format!("Hummy {}", m.run).into());
    toml.insert("by".into(), bo.name.clone().into());
    toml.insert("remix_of".into(), format!("Mossy ({ada_code})").into());
    bo_files.insert("potluck.toml".into(), toml::to_string_pretty(&toml).unwrap());
    bo_files.get_mut("main.luau").unwrap().push_str("-- Bo's: they hum when you pat them\n");
    let (status, s) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "files": bo_files, "visibility": "code", "from": { "code": ada_code, "version": 2 } }))).await;
    assert_eq!(status, 200, "{s}");
    let bo_code = s["code"].as_str().unwrap().to_string();
    assert_eq!(s["listing"], "unlisted");

    // The family tree on the web: Mossback, then Ada's, then Bo's.
    let (status, page) = m.page(&format!("/c/{bo_code}?tab=remixes"), None).await;
    assert_eq!(status, 200);
    let line = &page[page.find("<div class=\"line\">").expect("the line back to the first")..];
    let line = &line[..line.find("</div>").unwrap()];
    let at = |s: &str| line.find(s).unwrap_or_else(|| panic!("{s} in {line}"));
    assert!(at("Mossback") < at("Mossy") && at("Mossy") < at("Hummy"), "the line runs from Mossback to Bo's remix: {line}");
    let tree = &page[page.find("<ul class=\"tree\">").expect("the tree")..];
    assert!(tree.contains(&codes::pretty(&moss)) && tree.contains(&codes::pretty(&ada_code)) && tree.contains(&codes::pretty(&bo_code)));
    let (_, page) = m.page(&format!("/c/{moss}?tab=remixes"), None).await;
    assert!(page.contains(&format!("/c/{ada_code}")), "Mossback's tree has Ada's listed remix");
    assert!(!page.contains(&format!("/c/{bo_code}")) && page.contains("One more remix isn"), "but not Bo's, shared only by code");

    // Bo suggests the change to Ada, who sees it and its diff.
    let (status, s) = m.call(Some(&bo), "POST", &format!("/api/c/{bo_code}/suggest"), Some(json!({ "title": "Humming", "body": "They hum when you pat them." }))).await;
    assert_eq!(status, 200, "{s}");
    let id = s["id"].as_i64().unwrap();
    let (_, list) = m.call(Some(&ada), "GET", &format!("/api/c/{ada_code}/suggestions"), None).await;
    assert_eq!(list["suggestions"].as_array().unwrap().len(), 1);
    let (_, sug) = m.call(Some(&ada), "GET", &format!("/api/suggestions/{id}"), None).await;
    assert!(sug["diff"].as_str().unwrap().contains("+-- Bo's: they hum when you pat them"), "{sug}");
    assert!(sug["added"].as_i64().unwrap() >= 1);
    assert!(!sug["diff"].as_str().unwrap().contains("+by = ") && !sug["diff"].as_str().unwrap().contains("Hummy"), "the change keeps Ada's name and maker: {}", sug["diff"]);
    let (status, _) = m.call(Some(&bo), "POST", &format!("/api/suggestions/{id}/merge"), None).await;
    assert_eq!(status, 403, "only the maker merges");

    // Ada merges it from the game: a new version with Bo's change, still Ada's.
    let (status, s) = m.call(Some(&ada), "POST", &format!("/api/suggestions/{id}/merge"), None).await;
    assert_eq!(status, 200, "{s}");
    assert_eq!(s["version"], 3);
    let (_, merged, manifest) = m.load(None, &ada_code).await;
    assert_eq!(manifest["version"], 3, "the code loads the merged version");
    assert!(merged["main.luau"].contains("they hum when you pat them"));
    let toml: toml::Table = merged["potluck.toml"].parse().unwrap();
    assert_eq!(toml["by"].as_str(), Some(ada.name.as_str()), "the merge keeps its maker");
    assert!(toml.get("remix_of").is_none(), "and doesn't turn it into a remix of Bo's");
    let (_, sug) = m.call(None, "GET", &format!("/api/suggestions/{id}"), None).await;
    assert_eq!(sug["state"], "merged");
    let (_, page) = m.page(&format!("/c/{ada_code}?tab=versions"), None).await;
    assert!(page.contains("Humming"), "the versions list says what was merged");

    // Anyone can clone it through the market.
    let clone = m.dir.join("clone");
    let handle: String = m.app.db().query_row("SELECT a.handle || '/' || c.slug FROM creations c JOIN accounts a ON a.user_id = c.owner WHERE c.code = ?1", [&ada_code], |r| r.get(0)).unwrap();
    let out = tokio::process::Command::new("git").args(["clone", "-q", &format!("{}/git/{handle}.git", m.url), clone.to_str().unwrap()]).env("GIT_TERMINAL_PROMPT", "0").output().await.unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(std::fs::read_to_string(clone.join("main.luau")).unwrap().contains("they hum when you pat them"));
    let push = tokio::process::Command::new("git").args(["-C", clone.to_str().unwrap(), "push", "-q", "origin", "HEAD:main"]).env("GIT_TERMINAL_PROMPT", "0").output().await.unwrap();
    assert!(!push.status.success(), "nobody pushes through the market");

    // Broken code is kept for its maker but nobody else loads it.
    let mut broken = mossback_with(&format!("Broken {}", m.run), &ada.name, "");
    broken.insert("main.luau".into(), "local function oops(\n".into());
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "files": broken, "visibility": "code" }))).await;
    assert_eq!(status, 200, "{s}");
    assert_eq!(s["state"], "held");
    let broken_code = s["code"].as_str().unwrap().to_string();
    let (status, _, _) = m.load(None, &broken_code).await;
    assert_eq!(status, 404, "a held version doesn't load for others");
    let (status, _, _) = m.load(Some(&ada), &broken_code).await;
    assert_eq!(status, 200, "its maker can still load it");

    // Words the market doesn't allow, in a name, hold it too.
    let rude = mossback_with(&format!("Snarky {}", m.run), &ada.name, "");
    let (_, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "files": rude, "visibility": "code" }))).await;
    assert_eq!(s["state"], "held", "{s}");

    // Five reports from five players hide Bo's remix.
    for i in 0..5 {
        let r = m.player(&format!("Reporter{i}"));
        let (status, v) = m.call(Some(&r), "POST", &format!("/api/c/{bo_code}/report"), Some(json!({ "reason": "unkind", "note": "test" }))).await;
        assert_eq!(status, 200, "{v}");
        if i < 4 {
            assert_eq!(m.load(None, &bo_code).await.0, 200);
        }
    }
    assert_eq!(m.load(None, &bo_code).await.0, 451, "hidden while a moderator looks");
    let (status, _) = m.call(Some(&bo), "POST", &format!("/api/c/{bo_code}/report"), Some(json!({ "reason": "unkind" }))).await;
    assert_eq!(status, 400, "nobody reports their own");

    // Ada signs in on the web from the game (the QR code's link) and edits her profile.
    let (cookie, to) = m.web_session(&ada, "/me/profile").await;
    assert_eq!(to, "/me/profile");
    let (status, page) = m.page("/me/profile", Some(&cookie)).await;
    assert_eq!(status, 200);
    assert!(page.contains("Your profile"));
    let res = m.form("/me/profile", &cookie, &[("name", "Ada Lovelace"), ("about", "I make mossy things."), ("head", "23a88f"), ("eyes", "happy"), ("top", "leaf"), ("top_color", "6dbb4c")]).await;
    assert_eq!(res.status().as_u16(), 303);
    let ada_handle = handle.split('/').next().unwrap().to_string();
    let (_, page) = m.page(&format!("/@{ada_handle}"), None).await;
    assert!(page.contains("Ada Lovelace") && page.contains("I make mossy things."));
    let svg = m.http.get(format!("{}/avatar/{ada_handle}.svg", m.url)).send().await.unwrap();
    assert_eq!(svg.headers()["content-type"], "image/svg+xml");
    assert!(svg.text().await.unwrap().contains("#23a88f"));
    let (_, me) = m.call(Some(&ada), "GET", "/api/me", None).await;
    assert_eq!(me["name"], "Ada Lovelace", "the game's name no longer changes a name set on the web");
    let res = m.form("/me/profile", &cookie, &[("name", "Grumbleweed"), ("head", "23a88f"), ("eyes", "happy"), ("top", "leaf"), ("top_color", "6dbb4c")]).await;
    assert_eq!(res.status().as_u16(), 400, "words the market doesn't allow");
    let no_origin = m.http.post(format!("{}/me/profile", m.url)).header("cookie", &cookie).header("content-type", "application/x-www-form-urlencoded").body("name=Sneaky").send().await.unwrap();
    assert_eq!(no_origin.status().as_u16(), 403, "a form from another site");
    let (_, away) = m.web_session(&ada, "//elsewhere.example/").await;
    assert_eq!(away, "/me", "a sign-in link never sends anyone away");
    let (status, _) = m.page("/me/profile", None).await;
    assert_eq!(status, 303, "signed out: off to sign in");
}

/// A market given its domain after it first started has makers whose git
/// addresses carry the old one: those with creations keep their user, and a
/// user the market didn't make is still refused.
#[tokio::test]
async fn makers_keep_their_git_user_when_the_email_domain_changes() {
    let Some(m) = start().await else { return };
    let git = |method: reqwest::Method, path: String, body: Value| {
        let f = &m.app.cfg.forgejo;
        let req = m.http.request(method, format!("{}/api/v1{path}", f.url)).header("Authorization", format!("token {}", f.token)).json(&body);
        async move {
            let r = req.send().await.unwrap();
            assert!(r.status().is_success(), "{}", r.text().await.unwrap());
        }
    };
    let handle = |who: &str| db::account(&m.app.db(), &format!("dev-{who}-{}", m.run)).unwrap().expect("an account").handle;
    let share = |p: &Player, name: &str| {
        let files = mossback_with(&format!("{name} {}", m.run), &p.name, &format!("\n-- {name}\n"));
        json!({ "files": files, "visibility": "code" })
    };

    let ada = m.player("Ada");
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(share(&ada, "Mossy"))).await;
    assert_eq!(status, 200, "{s}");
    let h = handle("Ada");
    git(reqwest::Method::PATCH, format!("/admin/users/{h}"), json!({ "login_name": h, "source_id": 0, "email": format!("{h}@before.invalid") })).await;
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(share(&ada, "Lichen"))).await;
    assert_eq!(status, 200, "{s}");

    let bo = m.player("Bo");
    m.call(Some(&bo), "GET", "/api/me", None).await;
    let h = handle("Bo");
    git(reqwest::Method::POST, "/admin/users".into(), json!({ "username": h, "email": format!("{h}@elsewhere.invalid"), "password": format!("{}Aa1!", codes::token()), "must_change_password": false })).await;
    let (status, s) = m.call(Some(&bo), "POST", "/api/share", Some(share(&bo, "Boulder"))).await;
    assert_ne!(status, 200, "{s}");
}

#[tokio::test]
async fn a_creations_page_says_whats_in_it() {
    let Some(m) = start().await else { return };
    m.app.seed_base().await.expect("the base creations");
    let (_, base) = m.call(None, "GET", "/api/base", None).await;
    let code = |id: &str| base[id]["code"].as_str().unwrap_or_else(|| panic!("{id} is on the market")).to_string();
    let (status, page) = m.page(&format!("/c/{}", code("balloon")), None).await;
    assert_eq!(status, 200);
    assert!(page.contains("What&#39;s in it") || page.contains("What's in it"), "a box of what it has");
    assert!(page.contains("<b>Burner</b>") && page.contains("A on a pad, Space on a keyboard"), "its buttons");
    assert!(page.contains("<b>burner</b>") && page.contains("A burner roars"), "its own sounds, with their captions");
    assert!(page.contains("Its own tests"), "its tests");
    assert!(page.contains("data-copy=") && page.contains(r#"aria-label="Copy creation code""#) && page.contains(r#"aria-label="Copy clone command""#), "copy buttons on its code and clone command");
    assert!(page.contains(r#"aria-label="Copy file""#), "and on the file shown");
    let hedgehog = code("hedgehog");
    let (_, page) = m.page(&format!("/c/{hedgehog}"), None).await;
    assert!(page.contains("<b>hedgehog.bbmodel</b>") && page.contains("15 cubes"), "its model");
    let (_, page) = m.page(&format!("/c/{hedgehog}?file=hedgehog.bbmodel"), None).await;
    assert!(page.contains("A Blockbench model") && page.contains("src=\"data:image/png;base64,"), "a model shows its picture, not its numbers");
    assert!(page.contains("spines_top") && !page.contains("&quot;elements&quot;"), "and its cubes");
    let (_, page) = m.page(&format!("/c/{}", code("brickworks")), None).await;
    assert!(page.contains("A block of its own, <b>Red bricks</b>") && page.contains("<b>Kiln</b>") && page.contains("gives light"), "its blocks, named as the game names them");
    assert!(page.contains(r##"<svg class="pixels""##) && page.contains(r##"fill="#a4432f""##), "each drawn from its letters");
    let (_, page) = m.page(&format!("/c/{}", code("rodeo-ram")), None).await;
    assert!(page.contains("A client half") && page.contains("<b>client.luau</b>"));
    let (_, page) = m.page(&format!("/c/{}", code("frog")), None).await;
    assert!(!page.contains("What&#39;s in it") && !page.contains("What's in it"), "nothing to say, no box");
}

#[tokio::test]
async fn my_creations_list_for_a_new_device() {
    let Some(m) = start().await else { return };
    let ada = m.player("Ada");
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "files": mossback_with(&format!("Hushbox {}", m.run), &ada.name, "\n-- hush\n"), "visibility": "code" }))).await;
    assert_eq!(status, 200, "{s}");
    let code = s["code"].as_str().unwrap_or_default().to_string();
    let (status, list) = m.call(Some(&ada), "GET", "/api/mine", None).await;
    assert_eq!(status, 200, "{list}");
    let mine = list["creations"].as_array().expect("a list");
    let one = mine.iter().find(|c| c["code"] == code.as_str()).expect("the creation is in my list");
    assert_eq!(one["removed"], false);
    assert!(one["kind"].is_string() && one["versions"].as_array().is_some_and(|v| !v.is_empty()), "kind and versions are there");
    assert_eq!(list["more"], false);
    // nothing changed since then, so a poll with `since` is empty
    let updated = one["updated"].as_i64().unwrap_or(0);
    let (_, later) = m.call(Some(&ada), "GET", &format!("/api/mine?since={updated}"), None).await;
    assert!(later["creations"].as_array().is_some_and(|l| l.is_empty()), "{later}");
    // someone else's list never shows it
    let bo = m.player("Bo");
    let (_, theirs) = m.call(Some(&bo), "GET", "/api/mine", None).await;
    assert!(theirs["creations"].as_array().is_some_and(|l| l.iter().all(|c| c["code"] != code.as_str())));

    // withdrawing it takes it off every list but never breaks what pinned it
    let (status, _) = m.call(Some(&bo), "POST", &format!("/api/c/{code}/unpublish"), Some(json!({ "mode": "withdraw" }))).await;
    assert_eq!(status, 403, "only its maker");
    let (status, uses) = m.call(Some(&ada), "GET", &format!("/api/c/{code}/uses"), None).await;
    assert_eq!(status, 200, "{uses}");
    assert_eq!(uses["worlds"], 0);
    let (status, said) = m.call(Some(&ada), "POST", &format!("/api/c/{code}/unpublish"), Some(json!({ "mode": "withdraw" }))).await;
    assert_eq!(status, 200, "{said}");
    let (_, list) = m.call(Some(&ada), "GET", "/api/mine", None).await;
    let one = list["creations"].as_array().unwrap().iter().find(|c| c["code"] == code.as_str()).expect("still in my list");
    assert_eq!(one["withdrawn"], true);
    assert_eq!(one["removed"], false);
    let (status, loaded) = m.call(Some(&bo), "GET", &format!("/api/c/{code}?v=1"), None).await;
    assert_eq!(status, 200, "a world that pinned version 1 still loads it: {loaded}");
    let (status, _) = m.call(None, "GET", &format!("/api/c/{code}"), None).await;
    assert_eq!(status, 200, "and so does anyone with the code");
    // sharing it again lists it anew under the same code
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(json!({ "code": code, "files": mossback_with(&format!("Hushbox {}", m.run), &ada.name, "\n-- hush again\n"), "visibility": "code" }))).await;
    assert_eq!(status, 200, "{s}");
    assert_eq!(s["code"], code.as_str());
    assert_eq!(s["listing"], "unlisted");
}

#[tokio::test]
async fn keep_identity_puts_the_makers_name_back() {
    let old = "name = \"Mossy\"\nby = \"Ada\"\nversion = 2\n[needs]\nworld = \"0.1\"\n";
    let new = "name = \"Mossy\"\nby = \"Bo\"\nremix_of = \"Mossy (ABCD2345)\"\nversion = 1\n[needs]\nworld = \"0.1\"\ntweak = \"0.1\"\n";
    let kept: toml::Table = crate::market::keep_identity(old, new).unwrap().parse().unwrap();
    assert_eq!(kept["by"].as_str(), Some("Ada"));
    assert_eq!(kept["version"].as_integer(), Some(2));
    assert!(kept.get("remix_of").is_none());
    assert!(kept["needs"].get("tweak").is_some(), "the rest of the change stays");
    assert!(crate::market::keep_identity(old, old).is_none());
    let tidy = "name = \"Mossy\"\nby = \"Bo\"\ndescription = \"hums\"\nversion = 1\n\n[needs]\nworld = \"0.1\"\n";
    let kept = crate::market::keep_identity(old, tidy).unwrap();
    assert_eq!(kept, "name = \"Mossy\"\nby = \"Ada\"\ndescription = \"hums\"\nversion = 2\n\n[needs]\nworld = \"0.1\"\n", "only the maker's fields change, in place");
    assert_eq!(crate::market::local_path("/c/ABCD2345"), Some("/c/ABCD2345"));
    assert_eq!(crate::market::local_path("//evil.example"), None);
    assert_eq!(crate::market::local_path("https://evil.example"), None);
}

/// Younger players share by code, send no suggestions to strangers and have
/// no line about them on their profile. A moderator checks a creation for
/// all ages, Explore's filter finds it (and the base game), and while a new
/// version waits to be looked at, younger players stay on the checked one.
#[tokio::test]
async fn younger_players_and_checked_for_all_ages() {
    let Some(m) = start().await else { return };
    m.app.seed_base().await.expect("the base creations");
    let (_, base) = m.call(None, "GET", "/api/base", None).await;
    let moss = base["mossback"]["code"].as_str().unwrap().to_string();
    let kid = Player { young: true, ..m.player("Kid") };
    m.app.db().execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [format!("dev-Kid-{}", m.run)]).unwrap();
    let (_, me) = m.call(Some(&kid), "GET", "/api/me", None).await;
    assert_eq!(me["young"], true, "{me}");

    let files = mossback_with(&format!("Kid's mossy {}", m.run), &kid.name, "\n-- it naps a lot\n");
    let (status, s) = m.call(Some(&kid), "POST", "/api/share", Some(json!({ "files": files, "visibility": "everyone", "from": { "base": "mossback", "version": 1 } }))).await;
    assert_eq!(status, 200, "{s}");
    let kid_code = s["code"].as_str().unwrap().to_string();
    assert_eq!(s["listing"], "unlisted", "by code, for friends");
    assert!(s["message"].as_str().unwrap().contains("Younger players share by code"), "{s}");
    let (status, v) = m.call(Some(&kid), "POST", &format!("/api/c/{kid_code}/suggest"), Some(json!({ "title": "Naps" }))).await;
    assert_eq!(status, 403, "no suggestions to strangers: {v}");

    let (cookie, _) = m.web_session(&kid, "/me/profile").await;
    let res = m.form("/me/profile", &cookie, &[("name", "Kid"), ("about", "I live on Elm Street")]).await;
    assert_eq!(res.status().as_u16(), 303);
    let row = db::account(&m.app.db(), &format!("dev-Kid-{}", m.run)).unwrap().unwrap();
    assert_eq!(row.about, "", "no line about a younger player");

    // Bo's creation, checked for all ages by Mo
    let bo = m.player("Bo");
    let mo = m.player("Mo");
    m.call(Some(&bo), "GET", "/api/me", None).await;
    m.call(Some(&mo), "GET", "/api/me", None).await;
    m.app.db().execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [format!("dev-Bo-{}", m.run)]).unwrap();
    m.app.db().execute("UPDATE accounts SET moderator = 1 WHERE user_id = ?1", [format!("dev-Mo-{}", m.run)]).unwrap();
    let mo_acct = db::account(&m.app.db(), &format!("dev-Mo-{}", m.run)).unwrap().unwrap();
    let name = format!("Bo's gentle mossy {}", m.run);
    let (_, s) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "files": mossback_with(&name, &bo.name, "\n-- gentle\n"), "visibility": "everyone", "from": { "base": "mossback", "version": 1 } }))).await;
    let bo_code = s["code"].as_str().unwrap().to_string();
    assert_eq!(s["listing"], "waiting", "{s}");
    m.app.decide(&mo_acct, m.queue_item(&bo_code), "list_all", "sweet").unwrap();
    let (_, v) = m.call(None, "GET", &format!("/api/c/{bo_code}"), None).await;
    assert_eq!(v["all_ages"], true, "{v}");
    let (_, page) = m.page(&format!("/?ages=all&q=gentle+{}", m.run), None).await;
    assert!(page.contains(&codes::pretty(&bo_code)), "Explore's all-ages filter finds it");
    let (_, page) = m.page("/?ages=all&kind=creature", None).await;
    assert!(page.contains(&codes::pretty(&moss)), "and the base game");
    let (_, page) = m.page(&format!("/?ages=all&q=Kid+{}", m.run), None).await;
    assert!(!page.contains(&codes::pretty(&kid_code)));

    // a new version waits, and the checked one stays where it was
    let (_, s) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "code": bo_code, "files": mossback_with(&name, &bo.name, "\n-- gentle\n-- and new\n"), "visibility": "everyone" }))).await;
    assert_eq!(s["version"], 2, "{s}");
    let c = db::creation_by_code(&m.app.db(), &bo_code).unwrap().unwrap();
    assert_eq!((c.all_ages, c.approved, c.latest), (true, 1, 2), "still there for younger players");
    let manifest = |v: &serde_json::Value| serde_json::from_str::<serde_json::Value>(v["manifest"].as_str().unwrap_or("{}")).unwrap();
    let (_, v) = m.call(None, "GET", &format!("/api/public/creations/{bo_code}"), None).await;
    assert_eq!(v["version"], 1, "the website shows the one that was checked");
    let (_, v) = m.call(Some(&kid), "GET", &format!("/api/c/{bo_code}"), None).await;
    assert_eq!((manifest(&v)["version"].as_i64(), v["all_ages"].as_bool()), (Some(1), Some(true)), "{v}");
    // a trusted maker's update is out at once for everyone else
    m.app.db().execute("UPDATE accounts SET trusted = 1 WHERE user_id = ?1", [format!("dev-Bo-{}", m.run)]).unwrap();
    let newer = format!("Bo's new name {}", m.run);
    let (_, s) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "code": bo_code, "files": mossback_with(&newer, &bo.name, "\n-- gentle\n-- and newer\n"), "visibility": "everyone" }))).await;
    assert_eq!(s["version"], 3, "{s}");
    let (_, v) = m.call(Some(&bo), "GET", &format!("/api/c/{bo_code}"), None).await;
    assert_eq!((manifest(&v)["version"].as_i64(), v["all_ages"].as_bool()), (Some(3), Some(false)), "{v}");
    let (_, v) = m.call(Some(&kid), "GET", &format!("/api/c/{bo_code}"), None).await;
    assert_eq!(manifest(&v)["version"], 1, "{v}");
    let (_, v) = m.call(None, "GET", &format!("/api/public/creations/{bo_code}"), None).await;
    assert_eq!(v["version"], 1);
    let c = db::creation_by_code(&m.app.db(), &bo_code).unwrap().unwrap();
    assert_eq!(c.name, newer);
    assert_eq!(c.checked().name, name, "the name younger players see is the one that was looked at");
    // looked at: everyone is on the newest
    m.app.set_all_ages(&mo_acct, &bo_code, true).unwrap();
    let c = db::creation_by_code(&m.app.db(), &bo_code).unwrap().unwrap();
    assert_eq!((c.approved, c.latest), (3, 3));
    let (_, v) = m.call(Some(&kid), "GET", &format!("/api/c/{bo_code}"), None).await;
    assert_eq!(manifest(&v)["version"], 3, "{v}");
    // and a moderator can take the mark off altogether
    m.app.set_all_ages(&mo_acct, &bo_code, false).unwrap();
    assert!(!db::creation_by_code(&m.app.db(), &bo_code).unwrap().unwrap().all_ages);
}

/// The game's Games screen: mini games others made, once a moderator has
/// checked them for all ages.
#[tokio::test]
async fn mini_games_are_offered_to_the_game() {
    let Some(m) = start().await else { return };
    m.app.seed_base().await.expect("the base creations");
    let (bo, mo) = (m.player("Bo"), m.player("Mo"));
    m.call(Some(&bo), "GET", "/api/me", None).await;
    m.call(Some(&mo), "GET", "/api/me", None).await;
    m.app.db().execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [format!("dev-Bo-{}", m.run)]).unwrap();
    m.app.db().execute("UPDATE accounts SET moderator = 1 WHERE user_id = ?1", [format!("dev-Mo-{}", m.run)]).unwrap();
    let mo_acct = db::account(&m.app.db(), &format!("dev-Mo-{}", m.run)).unwrap().unwrap();
    let name = format!("Moss chase {}", m.run);
    let mut files = mossback_with(&name, &bo.name, "\n-- chase\n");
    let mut toml: toml::Table = files["potluck.toml"].parse().unwrap();
    toml.insert("minigame".into(), true.into());
    files.insert("potluck.toml".into(), toml::to_string_pretty(&toml).unwrap());
    let (status, s) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "files": files, "visibility": "everyone", "from": { "base": "mossback", "version": 1 } }))).await;
    assert_eq!(status, 200, "{s}");
    let code = s["code"].as_str().unwrap().to_string();
    let offered = |v: &Value| v["games"].as_array().unwrap().iter().any(|g| g["code"] == code.as_str());
    let (_, v) = m.call(None, "GET", "/api/public/games", None).await;
    assert!(!offered(&v), "not before someone has looked: {v}");
    m.app.decide(&mo_acct, m.queue_item(&code), "list_all", "sweet").unwrap();
    let (_, v) = m.call(None, "GET", "/api/public/games", None).await;
    assert!(offered(&v), "{v}");
}

/// A moderator starts a jam, a maker enters a creation shared to Everyone,
/// players star it while it runs, and once it's over it's a favourite on
/// the Green's arches: for younger players only once it's checked for all
/// ages.
#[tokio::test]
async fn jams_and_the_green() {
    let Some(m) = start().await else { return };
    let bo = m.player("Bo");
    let mo = m.player("Mo");
    let kid = Player { young: true, ..m.player("Kid") };
    for p in [&bo, &mo, &kid] {
        m.call(Some(p), "GET", "/api/me", None).await;
    }
    for who in ["Bo", "Kid"] {
        m.app.db().execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [format!("dev-{who}-{}", m.run)]).unwrap();
    }
    m.app.db().execute("UPDATE accounts SET moderator = 1 WHERE user_id = ?1", [format!("dev-Mo-{}", m.run)]).unwrap();
    let mo_acct = db::account(&m.app.db(), &format!("dev-Mo-{}", m.run)).unwrap().unwrap();
    let (_, none) = m.call(None, "GET", "/api/jams", None).await;
    assert!(none["current"].is_null() && none["last"].is_null(), "{none}");

    // only moderators start jams, and one runs at a time
    let theme = format!("Things that float {}", m.run);
    let (bo_cookie, _) = m.web_session(&bo, "/jams").await;
    let res = m.form("/jams", &bo_cookie, &[("theme", &theme), ("days", "7")]).await;
    assert_eq!(res.status().as_u16(), 403);
    let (mo_cookie, _) = m.web_session(&mo, "/jams").await;
    let res = m.form("/jams", &mo_cookie, &[("theme", &theme), ("about", "Boats, balloons, bubbles."), ("days", "7")]).await;
    assert_eq!(res.status().as_u16(), 303);
    let to = res.headers()["location"].to_str().unwrap().to_string();
    let slug = to.trim_start_matches("/jams/").to_string();
    assert_eq!(slug, format!("things-that-float-{}", m.run));
    let res = m.form("/jams", &mo_cookie, &[("theme", "Another"), ("days", "3")]).await;
    assert_eq!(res.status().as_u16(), 409, "jams don't overlap");

    // Bo's creation, shared to Everyone and listed, goes in
    let name = format!("Bo's raft {}", m.run);
    let (_, s) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "files": mossback_with(&name, &bo.name, "\n-- floats\n"), "visibility": "everyone", "from": { "base": "mossback", "version": 1 } }))).await;
    let code = s["code"].as_str().unwrap().to_string();
    assert_eq!(s["listing"], "waiting", "{s}");
    let (_, page) = m.page(&format!("/c/{code}"), Some(&bo_cookie)).await;
    assert!(page.contains("Enter it in this week&#39;s jam") || page.contains("Enter it in this week's jam"), "its maker can enter it from its page");
    let (status, v) = m.call(Some(&mo), "POST", &format!("/api/jams/{slug}/enter"), Some(json!({ "code": code }))).await;
    assert_eq!(status, 403, "only its maker enters it: {v}");
    let (status, v) = m.call(Some(&bo), "POST", &format!("/api/jams/{slug}/enter"), Some(json!({ "code": code }))).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["theme"], theme);
    let (_, jams) = m.call(None, "GET", "/api/jams", None).await;
    assert_eq!(jams["current"]["entries"].as_array().unwrap().len(), 0, "it shows once a moderator lists it: {jams}");
    m.app.decide(&mo_acct, m.queue_item(&code), "list", "lovely").unwrap();
    let (_, jams) = m.call(None, "GET", "/api/jams", None).await;
    assert_eq!(jams["current"]["slug"], slug.as_str(), "{jams}");
    assert_eq!(jams["current"]["entries"][0]["code"], code.as_str(), "{jams}");
    let (_, page) = m.page(&to, None).await;
    assert!(page.contains(&codes::pretty(&code)), "the jam's page lists it");
    // Potluck's own games have covers built in
    assert_eq!((m.page("/cover/base:bedwars", None).await.0, m.page("/cover/base:nothing", None).await.0), (200, 404));
    let (_, page) = m.page("/", None).await;
    assert!(page.contains(&format!("/jams/{slug}")), "Explore shows the jam running now");
    let (_, page) = m.page(&format!("/c/{code}"), None).await;
    assert!(page.contains("In the "), "its page says it's in the jam");

    // a younger player's creation is shared by code, so it can't go in
    let (_, s) = m.call(Some(&kid), "POST", "/api/share", Some(json!({ "files": mossback_with(&format!("Kid's boat {}", m.run), &kid.name, "\n-- bobs\n"), "visibility": "everyone", "from": { "base": "mossback", "version": 1 } }))).await;
    let kid_code = s["code"].as_str().unwrap().to_string();
    let (status, _) = m.call(Some(&kid), "POST", &format!("/api/jams/{slug}/enter"), Some(json!({ "code": kid_code }))).await;
    assert_eq!(status, 409);

    // stars while it runs count; then it's over
    let (status, _) = m.call(Some(&mo), "POST", &format!("/api/c/{code}/star"), Some(json!({ "on": true }))).await;
    assert_eq!(status, 200);
    let (_, green) = m.call(None, "GET", "/api/green", None).await;
    assert!(green["arches"].as_array().unwrap().iter().any(|a| a["code"] == code.as_str() && a["why"].as_str().unwrap().contains("this week's jam")), "{green}");
    let week = 8 * crate::jams::DAY;
    m.app.db().execute("UPDATE jams SET starts = starts - ?1, ends = ends - ?1 WHERE slug = ?2", crate::sql::params![week, slug]).unwrap();
    m.app.db().execute("UPDATE stars SET created = created - ?1", [week]).unwrap();
    let (status, _) = m.call(Some(&bo), "POST", &format!("/api/jams/{slug}/enter"), Some(json!({ "code": code }))).await;
    assert_eq!(status, 409, "that jam is over");
    let (_, jams) = m.call(None, "GET", "/api/jams", None).await;
    assert!(jams["current"].is_null(), "{jams}");
    assert_eq!(jams["last"]["favorites"][0]["code"], code.as_str(), "{jams}");
    let (_, page) = m.page(&to, None).await;
    assert!(page.contains("favorite") && page.contains("1 star in the jam"), "the jam's page shows its favorites");

    // the Green: a favourite first, then what's trending; younger players
    // only see it once it's checked for all ages
    let (_, green) = m.call(None, "GET", "/api/green", None).await;
    let arches = green["arches"].as_array().unwrap();
    assert_eq!(arches[0]["code"], code.as_str(), "{green}");
    assert!(arches[0]["why"].as_str().unwrap().contains("favorite"), "{green}");
    assert!(arches.len() <= crate::jams::FAVOURITES);
    let (_, green) = m.call(Some(&kid), "GET", "/api/green", None).await;
    assert!(!green["arches"].as_array().unwrap().iter().any(|a| a["code"] == code.as_str()), "{green}");
    m.app.set_all_ages(&mo_acct, &code, true).unwrap();
    let (_, green) = m.call(Some(&kid), "GET", "/api/green", None).await;
    assert_eq!(green["arches"][0]["code"], code.as_str(), "{green}");
}

#[test]
fn a_copy_button_names_what_it_copies() {
    let html = crate::web::copy_btn("K7F-Q2M", "world code").into_string();
    assert!(html.contains(r#"type="button""#) && html.contains(r#"data-copy="K7F-Q2M""#) && html.contains(r#"aria-label="Copy world code""#), "{html}");
    let html = crate::web::copy_btn("a \"quoted\" <b>", "file").into_string();
    assert!(html.contains("&quot;quoted&quot; &lt;b&gt;"), "the value is escaped: {html}");
    let js = include_str!("../market/market.js");
    assert!(js.contains("execCommand"), "a fallback for pages that aren't a secure context");
}

#[test]
fn a_cover_is_a_real_picture_shrunk_to_a_jpeg() {
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1920, 1080, image::Rgb([200, 90, 40])))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let jpeg = crate::market::cover_jpeg(&png).expect("a PNG works");
    assert_eq!(&jpeg[..2], [0xff, 0xd8], "a JPEG comes out");
    let out = image::load_from_memory(&jpeg).unwrap();
    assert!(out.width() <= 960 && out.height() <= 540, "{}x{}", out.width(), out.height());
    assert!(crate::market::cover_jpeg(b"print('hello')").is_err(), "text isn't a picture");
    let mut tiny = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::new(8, 8)).write_to(&mut std::io::Cursor::new(&mut tiny), image::ImageFormat::Png).unwrap();
    assert!(crate::market::cover_jpeg(&tiny).is_err(), "too small");
}

#[test]
fn a_copy_is_not_a_remix() {
    let original: BTreeMap<String, String> = [("potluck.toml", "name = \"Mossy\"\nby = \"Ada\"\nversion = 2\n[needs]\nworld = \"0.1\"\n"), ("main.luau", "print(1)\n")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let mut copy = original.clone();
    copy.insert("potluck.toml".into(), "name = \"Copy\"\nby = \"Bo\"\nremix_of = \"Mossy (ABCD2345)\"\nversion = 1\n[needs]\nworld = \"0.1\"\n".into());
    assert!(crate::market::same_but_identity(&original, &copy), "only the renamed fields differ");
    let mut code = copy.clone();
    code.get_mut("main.luau").unwrap().push_str("print(2)\n");
    assert!(!crate::market::same_but_identity(&original, &code), "a changed file is a remix");
    let mut needs = copy.clone();
    needs.get_mut("potluck.toml").unwrap().push_str("tweak = \"0.1\"\n");
    assert!(!crate::market::same_but_identity(&original, &needs), "so is a changed setting");
    let mut extra = copy.clone();
    extra.insert("new.txt".into(), "hi".into());
    assert!(!crate::market::same_but_identity(&original, &extra), "and a new file");
}

/// A draft is for its maker's friends, for a while, and is nowhere else.
#[tokio::test]
async fn drafts_are_for_friends_and_run_out() {
    let Some(m) = start().await else { return };
    let (ada, bo, cy) = (m.player("Ada"), m.player("Bo"), m.player("Cy"));
    let share = |code: Option<&str>, more: &str, visibility: &str| json!({ "code": code, "files": mossback_with(&format!("Rough {}", m.run), &ada.name, more), "visibility": visibility });
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(share(None, "\n-- one\n", "draft"))).await;
    assert_eq!(status, 200, "{s}");
    assert_eq!(s["listing"], "draft");
    let code = s["code"].as_str().unwrap().to_string();
    for p in [&bo, &cy] {
        m.call(Some(p), "GET", "/api/me", None).await;
    }
    m.app.db().execute("INSERT INTO friends (a, b, since) VALUES (?1, ?2, 0), (?2, ?1, 0)", crate::sql::params![format!("dev-Ada-{}", m.run), format!("dev-Bo-{}", m.run)]).unwrap();
    assert_eq!(m.load(Some(&bo), &code).await.0, 200);
    assert_eq!(m.load(Some(&cy), &code).await.0, 403);
    assert_eq!(m.load(None, &code).await.0, 403, "servers load as nobody");
    assert_eq!(m.page(&format!("/c/{code}"), None).await.0, 403);
    assert!(!m.page("/", None).await.1.contains(&format!("Rough {}", m.run)));
    let (status, _) = m.call(Some(&ada), "POST", "/api/share", Some(share(Some(&code), "\n-- two\n", "code"))).await;
    assert_eq!(status, 409, "what's shared for real has a code of its own");
    // nothing new: it only runs longer
    m.app.db().execute("UPDATE creations SET expires = 5 WHERE code = ?1", [&code]).unwrap();
    assert_eq!(m.load(Some(&bo), &code).await.0, 410);
    assert_eq!(m.load(Some(&ada), &code).await.0, 200, "it's still its maker's");
    assert_eq!(m.call(Some(&ada), "POST", "/api/share", Some(share(Some(&code), "\n-- one\n", "draft"))).await.0, 200);
    assert_eq!(m.load(Some(&bo), &code).await.0, 200);
    let (_, list) = m.call(Some(&ada), "GET", "/api/mine", None).await;
    let one = list["creations"].as_array().unwrap().iter().find(|c| c["code"] == code.as_str()).unwrap();
    assert!(one["visibility"] == "draft" && one["expires"].as_i64() > Some(db::now()));
    // and its maker can end it before then
    assert_eq!(m.call(Some(&ada), "POST", &format!("/api/c/{code}/unpublish"), Some(json!({ "mode": "withdraw" }))).await.0, 200);
    assert_eq!(m.load(Some(&bo), &code).await.0, 410);
}

/// Going back puts an earlier version's files out again as the next one,
/// with what a moderator said of it.
#[tokio::test]
async fn a_maker_goes_back_to_a_version_that_worked() {
    let Some(m) = start().await else { return };
    let (ada, bo) = (m.player("Ada"), m.player("Bo"));
    let share = |code: Option<&str>, more: &str| json!({ "code": code, "files": mossback_with(&format!("Steady {}", m.run), &ada.name, more), "visibility": "everyone" });
    m.call(Some(&ada), "GET", "/api/me", None).await;
    m.app.db().execute("UPDATE accounts SET beta = 1 WHERE handle LIKE ?1", [format!("%{}", m.run)]).unwrap();
    let (status, s) = m.call(Some(&ada), "POST", "/api/share", Some(share(None, "\n-- good\n"))).await;
    assert_eq!(status, 200, "{s}");
    let code = s["code"].as_str().unwrap().to_string();
    let back = |v: Option<i64>| json!({ "version": v });
    assert_eq!(m.call(Some(&ada), "POST", &format!("/api/c/{code}/back"), Some(back(None))).await.0, 404, "nothing before the first");
    m.app.db().execute("UPDATE versions SET state = 'ok', all_ages = 1 WHERE n = 1 AND creation = (SELECT id FROM creations WHERE code = ?1)", [&code]).unwrap();
    m.app.db().execute("UPDATE creations SET listing = 'listed' WHERE code = ?1", [&code]).unwrap();
    m.app.db().execute("UPDATE queue SET open = 0", crate::sql::params![]).unwrap();
    assert_eq!(m.call(Some(&ada), "POST", "/api/share", Some(share(Some(&code), "\n-- broken\n"))).await.0, 200);
    m.call(Some(&bo), "GET", "/api/me", None).await;
    assert_eq!(m.call(Some(&bo), "POST", &format!("/api/c/{code}/back"), Some(back(None))).await.0, 403);
    let (status, s) = m.call(Some(&ada), "POST", &format!("/api/c/{code}/back"), Some(back(None))).await;
    assert_eq!((status, s["version"].as_i64(), s["state"].as_str()), (200, Some(3), Some("ok")), "{s}");
    let (status, _, v) = m.load(None, &code).await;
    assert_eq!(status, 200);
    assert!(m.app.db().query_row("SELECT all_ages FROM versions WHERE n = 3 AND creation = (SELECT id FROM creations WHERE code = ?1)", [&code], |r| r.get::<_, bool>(0)).unwrap());
    assert_eq!(v["version"].as_i64(), Some(3), "{v}");
    let files = |n: i64| -> Vec<(String, String)> {
        m.app.db().prepare("SELECT path, sha256 FROM files WHERE n = ?1 AND creation = (SELECT id FROM creations WHERE code = ?2) ORDER BY path").unwrap().query_map(crate::sql::params![n, code], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
    };
    assert!(files(1) == files(3) && files(1) != files(2));
    let open: i64 = m.app.db().query_row("SELECT COUNT(*) FROM queue WHERE open = 1 AND creation = (SELECT id FROM creations WHERE code = ?1)", [&code], |r| r.get(0)).unwrap();
    assert_eq!(open, 0, "nobody has to look at it twice");
}

#[tokio::test]
async fn follows_and_favorites_have_rows_of_their_own() {
    let Some(m) = start().await else { return };
    let (ada, bo) = (m.player("ada"), m.player("bo"));
    let share = |name: &str| json!({ "files": { "potluck.toml": format!("name = \"{name}\"\nkind = \"creature\"\nabout = \"A small one.\"\nlicense = \"CC-BY-4.0\"\n"), "main.luau": "print(1)\n" }, "visibility": "everyone" });
    let (_, me) = m.call(Some(&ada), "GET", "/api/me", None).await;
    let handle = me["handle"].as_str().unwrap().to_string();
    m.app.db().execute("UPDATE accounts SET trusted = 1, beta = 1 WHERE handle = ?1", [&handle]).unwrap();
    let (s, a) = m.call(Some(&ada), "POST", "/api/share", Some(share("Pebble"))).await;
    assert_eq!(s, 200, "{a}");
    let code = a["code"].as_str().unwrap().to_string();
    // its page says the maker can be followed, and then that they are
    let (_, t) = m.call(Some(&bo), "GET", &format!("/api/c/{code}/page"), None).await;
    assert_eq!(t["me"]["following"], false, "{t}");
    let (s, v) = m.call(Some(&bo), "POST", "/api/follow", Some(json!({ "handle": handle, "on": true }))).await;
    assert_eq!((s, &v["following"]), (200, &json!(true)));
    m.call(Some(&bo), "POST", &format!("/api/c/{code}/star"), Some(json!({ "on": true }))).await;
    let (_, t) = m.call(Some(&bo), "GET", &format!("/api/c/{code}/page"), None).await;
    assert_eq!(t["me"]["following"], true);
    let (_, l) = m.call(Some(&bo), "GET", "/api/follows", None).await;
    assert_eq!((&l["makers"][0]["newest"], &l["makers"][0]["things"]), (&json!("Pebble"), &json!(1)));
    let (_, page) = m.call(Some(&bo), "GET", "/api/discover/mine?tab=make", None).await;
    let rows: Vec<&str> = page["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(rows, ["follows", "favorites"], "{page}");
    let (_, play) = m.call(Some(&bo), "GET", "/api/discover/mine?tab=play", None).await;
    assert_eq!(play["rows"], json!([]), "a creature is nothing to play");
    assert_eq!(m.call(None, "GET", "/api/discover/mine", None).await.0, 401);
    // a younger player sees only what's been checked for all ages
    let mut kid = m.player("kid");
    kid.young = true;
    m.call(Some(&kid), "POST", "/api/follow", Some(json!({ "handle": handle, "on": true }))).await;
    let (_, page) = m.call(Some(&kid), "GET", "/api/discover/mine?tab=make", None).await;
    assert_eq!(page["rows"], json!([]));
    // only what's asked for, where friends are
    let (_, found) = m.call(None, "GET", "/api/search?keys=NOTHERE1", None).await;
    assert_eq!(found["items"], json!([]));
    // a kid's new friend needs their parent's word
    let (_, f) = m.call(Some(&ada), "GET", "/api/friends", None).await;
    let fcode = f["code"].as_str().unwrap();
    assert_eq!(m.call(Some(&kid), "POST", "/api/friends/add", Some(json!({ "code": fcode }))).await.0, 403);
    assert_eq!(m.call(Some(&kid), "POST", "/api/friends/add", Some(json!({ "code": fcode, "parent": true }))).await.0, 200);
}

/// A maker offers a game to the Arcade, a node tries it, its pool is made and
/// woken for whoever presses Play, a new version takes over from the old one,
/// and one that breaks its budgets is out.
#[tokio::test(flavor = "multi_thread")]
async fn a_players_game_goes_through_the_arcade() {
    let Some(m) = start().await else { return };
    m.app.seed_base().await.expect("the base creations");
    let f = Arc::new(crate::fleet::Fleet::open(&crate::testpg::database(), &m.dir).await.unwrap());
    assert!(m.app.fleet.set(f.clone()).is_ok());
    f.add_node("pot2").await.unwrap();
    let beat = |worlds: Vec<Value>, done: Value| {
        let b: crate::fleet::Beat = serde_json::from_value(json!({ "key": "k", "revision": "1", "capacity": { "arcade": true, "cpus": 8, "load": 0.5, "memory_mb": 16000, "free_mb": 9000 }, "worlds": worlds, "done": done })).unwrap();
        let f = f.clone();
        async move { f.heartbeat("pot2", &b).await.unwrap()["actions"].as_array().unwrap().clone() }
    };
    let copy = |table: &str, id: &str, n: i64, state: &str, more: Value| {
        let mut t: toml::Table = table.parse().unwrap();
        t.insert("id".into(), format!("{id}-{n}").into());
        let mut w = json!({ "id": format!("{id}-{n}"), "name": "Moss chase", "state": state, "address": format!("wss://pot2/w/{n}"), "max": 20, "status": { "players": 0, "round": "waiting" }, "table": t.to_string() });
        for (k, v) in more.as_object().unwrap() {
            w[k] = v.clone();
        }
        w
    };
    let (bo, mo, al) = (m.player("Bo"), m.player("Mo"), m.player("Al"));
    for p in [&bo, &mo, &al] {
        m.call(Some(p), "GET", "/api/me", None).await;
    }
    m.app.db().execute("UPDATE accounts SET beta = 1 WHERE user_id = ?1", [format!("dev-Bo-{}", m.run)]).unwrap();
    m.app.db().execute("UPDATE accounts SET moderator = 1 WHERE user_id = ?1", [format!("dev-Mo-{}", m.run)]).unwrap();
    let mo_acct = db::account(&m.app.db(), &format!("dev-Mo-{}", m.run)).unwrap().unwrap();
    let files = |more: &str| {
        let mut files = mossback_with(&format!("Moss chase {}", m.run), &bo.name, more);
        let mut toml: toml::Table = files["potluck.toml"].parse().unwrap();
        toml.insert("minigame".into(), true.into());
        files.insert("potluck.toml".into(), toml::to_string_pretty(&toml).unwrap());
        files
    };
    let (status, s) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "files": files("\n-- chase\n"), "visibility": "everyone", "from": { "base": "mossback", "version": 1 } }))).await;
    assert_eq!(status, 200, "{s}");
    let code = s["code"].as_str().unwrap().to_string();
    let at = format!("/api/c/{code}/arcade");
    let offer = json!({ "on": true, "terms": crate::arcade::TERMS });
    assert_eq!(m.call(Some(&al), "POST", &at, Some(offer.clone())).await.0, 403, "only its maker");
    assert_eq!(m.call(Some(&bo), "POST", &at, Some(offer.clone())).await.0, 409, "nobody has looked at it yet");
    m.app.decide(&mo_acct, m.queue_item(&code), "list_all", "sweet").unwrap();
    assert_eq!(m.call(Some(&bo), "POST", &at, Some(json!({ "on": true, "terms": 0 }))).await.0, 409, "without the terms");
    let (s, v) = m.call(Some(&bo), "POST", &at, Some(offer.clone())).await;
    assert_eq!((s, &v["state"]), (200, &json!("asked")), "{v}");
    // nobody has played it: no trial yet
    beat(vec![], json!([])).await;
    let t = db::now();
    m.app.arcade_tend(&f, t).await.unwrap();
    assert!(!beat(vec![], json!([])).await.iter().any(|a| a["kind"] == "trial"));
    f.arcade_waive(&code).await.unwrap();
    m.app.arcade_tend(&f, t).await.unwrap();
    let a = beat(vec![], json!([])).await;
    let trial = a.iter().find(|a| a["kind"] == "trial").expect("a trial").clone();
    assert_eq!(trial["text"], format!("{code}@1"));
    let good = json!({ "problem": "", "bots": 8, "tick_ms": 1.5, "peak_ms": 12.0, "memory_mb": 3.0 }).to_string();
    beat(vec![], json!([{ "id": trial["id"], "ok": true, "text": good }])).await;
    m.app.arcade_tend(&f, t).await.unwrap();
    let a = beat(vec![], json!([])).await;
    let made = a.iter().find(|a| a["kind"] == "create").expect("its pool").clone();
    let (pool, table) = (made["world"].as_str().unwrap().to_string(), made["table"].as_str().unwrap().to_string());
    assert_eq!(pool, format!("a-{}-1", code.to_lowercase()));
    assert!(table.contains(&format!("{code}@1")) && table.contains("arcade = true"), "{table}");
    // its two copies sleep until somebody plays
    let both = |a: &str, b: &str| vec![copy(&table, &pool, 1, a, json!({})), copy(&table, &pool, 2, b, json!({}))];
    beat(both("asleep", "asleep"), json!([{ "id": made["id"], "ok": true, "text": "" }])).await;
    let (_, d) = m.call(None, "GET", "/api/public/games", None).await;
    assert!(d["games"].as_array().unwrap().iter().any(|g| g["code"] == code.as_str()), "{d}");
    let play = || m.call(Some(&al), "POST", "/api/arcade/play", Some(json!({ "code": code, "seats": 2 })));
    let (s, v) = play().await;
    assert_eq!((s, &v["state"]), (200, &json!("starting")), "{v}");
    let a = beat(both("asleep", "asleep"), json!([])).await;
    let wake = a.iter().find(|a| a["kind"] == "wake").expect("one is woken")["world"].as_str().unwrap().to_string();
    let first = wake.ends_with("-1");
    beat(if first { both("open", "asleep") } else { both("asleep", "open") }, json!([])).await;
    let (_, v) = play().await;
    assert_eq!((&v["state"], &v["world"]), (&json!("ready"), &json!(wake)), "{v}");
    let party = m.call(Some(&al), "POST", "/api/arcade/play", Some(json!({ "code": code, "seats": 3 }))).await;
    assert_eq!(party.0, 200, "{}", party.1);
    // a new version, checked, is tried and takes over; the old copies go
    let (s, v) = m.call(Some(&bo), "POST", "/api/share", Some(json!({ "files": files("\n-- chase two\n"), "visibility": "everyone", "code": code }))).await;
    assert_eq!((s, &v["version"]), (200, &json!(2)), "{v}");
    m.app.set_all_ages(&mo_acct, &code, true).unwrap();
    m.app.arcade_tend(&f, t).await.unwrap();
    let a = beat(both("open", "asleep"), json!([])).await;
    let trial = a.iter().find(|a| a["kind"] == "trial").expect("the new version's trial").clone();
    assert_eq!(trial["text"], format!("{code}@2"));
    beat(both("open", "asleep"), json!([{ "id": trial["id"], "ok": true, "text": good }])).await;
    m.app.arcade_tend(&f, t).await.unwrap();
    let a = beat(both("open", "asleep"), json!([])).await;
    assert_eq!(a.iter().filter(|a| a["kind"] == "remove" && a["text"] == "").count(), 2, "{a:?}");
    let made = a.iter().find(|a| a["kind"] == "create").expect("the new pool").clone();
    let pool2 = made["world"].as_str().unwrap().to_string();
    assert_eq!(pool2, format!("a-{}-2", code.to_lowercase()));
    // one of its copies broke a budget: it's out, and its maker is told why
    let table = made["table"].as_str().unwrap();
    let why = "It kept a whole processor busy for a minute.";
    beat(vec![copy(table, &pool2, 1, "down", json!({ "over": why })), copy(table, &pool2, 2, "asleep", json!({}))], json!([])).await;
    m.app.arcade_tend(&f, t).await.unwrap();
    let (_, v) = m.call(Some(&bo), "GET", &at, None).await;
    assert_eq!((&v["state"], &v["words"]), (&json!("paused"), &json!(why)), "{v}");
    assert_eq!(play().await.0, 409);
    // taking it out doesn't get round the day's wait
    m.call(Some(&bo), "POST", &at, Some(json!({ "on": false }))).await;
    assert_eq!(m.call(Some(&bo), "POST", &at, Some(offer)).await.0, 409);
    // the web says the same, with the terms
    let (cookie, _) = m.web_session(&bo, "/").await;
    let (s, page) = m.page(&format!("/c/{code}/arcade"), Some(&cookie)).await;
    assert!(s == 200 && page.contains(why) && page.contains("What you agree to"), "{s}");
}
