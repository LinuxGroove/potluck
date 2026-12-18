//! potluck-share: the share service and web market behind Potluck's codes.
//! Players' games share creations to it, it keeps each one as a git
//! repository in Forgejo and its files by hash in object storage, checks
//! every version, and serves the market at its public address.

use std::sync::Arc;

use potluck_share::{checks, codes, config, db, devices, market};

const HELP: &str = "potluck-share: Potluck's share service and web market

  potluck-share [--config FILE]                 run the service
  potluck-share [--config FILE] moderator NAME  make a maker (by handle) a moderator
  potluck-share [--config FILE] invite [N]      print N invite codes for the closed beta
  potluck-share [--config FILE] server-token HANDLE NAME  a server token for that maker (market_token in a server.toml)
  potluck-share [--config FILE] trust NAME      list a maker's shares without a look first
  potluck-share [--config FILE] recovery NAME   a new recovery code for a maker whose devices are all gone
  potluck-share [--config FILE] rename NAME NEW  give a maker a new handle (their git user and repositories move too)
  potluck-share [--config FILE] link NAME DEVICE   make a device (its game server id) play as a maker's account
  potluck-share [--config FILE] group list                 every group and who is in it
  potluck-share [--config FILE] group add GROUP NAME [admin]    put a maker in a group (admins add the rest)
  potluck-share [--config FILE] group remove GROUP NAME
  potluck-share [--config FILE] tag list|approve ID|reject ID [WHY]|remove ID [WHY]   players' own tags
  potluck-share [--config FILE] fleet-staff NAME viewer|operator|admin|remove   who may use the fleet's console
  potluck-share [--config FILE] console-allow GITHUB_LOGIN viewer|operator|admin|remove   a GitHub account on the console's staff (signs in with GitHub)
  potluck-share [--config FILE] console-link NAME  a one-time link that signs a maker in on the console's own address
  potluck-share [--config FILE] fleet-node NAME    add a node to the fleet and print its token (once)
  potluck-share [--config FILE] compat-add FILE  keep a signed adapter (as published, FROM-TO) for /api/compat
  potluck-share [--config FILE] compat-deny FILE  keep the signed list of taken-back keys and adapters
  potluck-share check FOLDER                    run the market's checks on a creation's folder

The config file is TOML (see deploy/market/share.toml); FORGEJO_TOKEN,
S3_ACCESS_KEY_ID and S3_SECRET_ACCESS_KEY can come from the environment.";

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return;
    }
    let mut config_path = None;
    if let Some(i) = args.iter().position(|a| a == "--config") {
        if i + 1 < args.len() {
            config_path = Some(args[i + 1].clone());
            args.drain(i..=i + 1);
        }
    } else if let Some(i) = args.iter().position(|a| a.starts_with("--config=")) {
        config_path = Some(args[i]["--config=".len()..].to_string());
        args.remove(i);
    }
    if args.first().map(|s| s.as_str()) == Some("check") {
        std::process::exit(check_folder(args.get(1).map(|s| s.as_str()).unwrap_or(".")));
    }
    let cfg = match config::Config::load(config_path.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("potluck-share: {e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = std::fs::create_dir_all(&cfg.data) {
        eprintln!("potluck-share: couldn't make {}: {e}", cfg.data.display());
        std::process::exit(2);
    }
    let conn = match db::open(&cfg.postgres) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("potluck-share: the index: {e}");
            std::process::exit(2);
        }
    };
    match args.first().map(|s| s.as_str()) {
        Some("moderator") | Some("trust") => {
            let Some(handle) = args.get(1) else {
                eprintln!("which maker? give their handle");
                std::process::exit(2);
            };
            let col = if args[0] == "moderator" { "moderator = 1, beta = 1" } else { "trusted = 1" };
            match conn.execute(&format!("UPDATE accounts SET {col} WHERE lower(handle) = lower(?1)"), [handle.trim_start_matches('@')]) {
                Ok(1) => println!("done: @{handle}"),
                _ => {
                    eprintln!("there's no maker @{handle} yet: they appear once they've shared or opened the market from the game");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("tag") => {
            drop(conn);
            std::process::exit(tag_command(&cfg, &args[1..]));
        }
        Some("recovery") | Some("link") => {
            let handle = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let done = if args[0] == "recovery" {
                devices::admin_recovery(&conn, handle).map(|c| println!("a recovery code for @{}, shown once (it replaces any earlier one):\n{}", handle.trim_start_matches('@'), codes::pretty(&c)))
            } else {
                devices::admin_link(&conn, handle, args.get(2).map(|s| s.as_str()).unwrap_or("")).map(|_| println!("done: that device plays as @{} now", handle.trim_start_matches('@')))
            };
            if let Err(e) = done {
                eprintln!("potluck-share: {}", e.message);
                std::process::exit(1);
            }
            return;
        }
        Some("rename") => {
            drop(conn);
            let (Some(old), Some(new)) = (args.get(1), args.get(2)) else {
                eprintln!("rename NAME NEW: whose handle, and the new one");
                std::process::exit(2);
            };
            let app = match market::App::open(cfg.clone(), checks::Words::default()) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("potluck-share: {e}");
                    std::process::exit(2);
                }
            };
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a tokio runtime");
            match rt.block_on(app.rename_handle(old, new)) {
                Ok(a) => println!("done: @{} is @{} now ({})", old.trim_start_matches('@'), a.handle, a.name),
                Err(e) => {
                    eprintln!("potluck-share: {}", e.message);
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("group") => {
            drop(conn);
            std::process::exit(group_command(&cfg, &args[1..]));
        }
        Some("console-link") => {
            match potluck_share::console::console_link(&conn, &cfg, args.get(1).map(|s| s.as_str()).unwrap_or("")) {
                Ok(link) => println!("{link}\n(works once, for 10 minutes)"),
                Err(e) => {
                    eprintln!("potluck-share: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("fleet-staff") | Some("fleet-node") | Some("console-allow") => {
            drop(conn);
            std::process::exit(fleet_command(&cfg, &args));
        }
        Some("compat-add") | Some("compat-deny") => {
            // the market never signs these: it keeps the file as it was signed, and
            // only that it reads and is a sensible size is checked here
            let Some(file) = args.get(1) else {
                eprintln!("{} FILE", args[0]);
                std::process::exit(2);
            };
            let result = (|| -> Result<String, String> {
                let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
                if bytes.len() > potluck_share::api::COMPAT_MAX {
                    return Err("that file is too big".into());
                }
                let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("that isn't JSON: {e}"))?;
                let dir = potluck_share::api::compat_dir(&cfg);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let name = if args[0] == "compat-deny" {
                    "deny.json".to_string()
                } else {
                    let m: serde_json::Value = serde_json::from_str(v["manifest"].as_str().ok_or("that isn't a package (no manifest)")?).map_err(|e| format!("the manifest: {e}"))?;
                    let (from, to) = (m["from"].as_u64().ok_or("the manifest has no from")?, m["to"].as_u64().ok_or("the manifest has no to")?);
                    format!("{from}-{to}.json")
                };
                std::fs::write(dir.join(&name), &bytes).map_err(|e| e.to_string())?;
                Ok(name)
            })();
            match result {
                Ok(name) => println!("kept as compat/{name}"),
                Err(e) => {
                    eprintln!("potluck-share: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("server-token") => {
            // a server's token for a maker, as Your servers makes one, for
            // the market's own fleet nodes to send their boards with
            let (Some(handle), Some(name)) = (args.get(1), args.get(2)) else {
                eprintln!("server-token HANDLE NAME: whose server, and what it's called");
                std::process::exit(2);
            };
            let owner: Option<String> = conn.query_row("SELECT user_id FROM accounts WHERE lower(handle) = lower(?1)", [handle.trim_start_matches('@')], |r| r.get(0)).ok();
            let Some(owner) = owner else {
                eprintln!("there's no maker @{handle}");
                std::process::exit(1);
            };
            let token = codes::token();
            let name: String = name.chars().take(40).collect();
            match conn.query_row(
                "INSERT INTO servers (owner, token_hash, name, created) VALUES (?1, ?2, ?3, ?4) RETURNING id",
                potluck_share::sql::params![owner, codes::sha256_hex(token.as_bytes()), name, db::now()],
                |r| r.get::<_, i64>(0),
            ) {
                Ok(id) => println!("server {id}'s token, shown once (market_token in its server.toml):\n{token}"),
                Err(e) => {
                    eprintln!("potluck-share: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("invite") => {
            let n: usize = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(1);
            for _ in 0..n.min(200) {
                let code = codes::new_code();
                let _ = conn.execute("INSERT INTO invites (code, made_by, created) VALUES (?1, 'cli', ?2)", potluck_share::sql::params![code, db::now()]);
                println!("{}", codes::pretty(&code));
            }
            return;
        }
        Some(other) => {
            eprintln!("potluck-share: there's no command {other:?}\n\n{HELP}");
            std::process::exit(2);
        }
        None => {}
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a tokio runtime");
    drop(conn);
    rt.block_on(serve(cfg));
}

async fn serve(cfg: config::Config) {
    let words = match &cfg.words {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(t) => checks::Words::parse(&t),
            Err(e) => {
                eprintln!("potluck-share: couldn't read the word list {}: {e}", p.display());
                std::process::exit(2);
            }
        },
        None => {
            eprintln!("potluck-share: no word list (words = ...): every share to Everyone waits for a person");
            checks::Words::default()
        }
    };
    if cfg.forgejo.token.is_empty() {
        eprintln!("potluck-share: no Forgejo token (forgejo.token or FORGEJO_TOKEN)");
        std::process::exit(2);
    }
    if cfg.dev_accounts {
        eprintln!("potluck-share: dev_accounts is on: anyone can sign in as anyone. Only for tests on this machine");
    }
    let listen = cfg.listen.clone();
    let app = match market::App::open(cfg, words) {
        Ok(a) => Arc::new(a),
        Err(e) => {
            eprintln!("potluck-share: {e}");
            std::process::exit(2);
        }
    };

    if !app.cfg.postgres.is_empty() {
        match potluck_share::fleet::Fleet::open(&app.cfg.postgres, &app.cfg.data).await {
            Ok(f) => {
                let f = Arc::new(f);
                let _ = app.fleet.set(f.clone());
                potluck_share::fleet::chores(app.clone(), f);
                println!("potluck-share: the fleet's registry is on (console at /fleet)");
            }
            Err(e) => {
                eprintln!("potluck-share: the fleet: {e}");
                std::process::exit(2);
            }
        }
    }

    potluck_share::playtest::chores(app.clone());

    // The base game's creations go up as soon as Forgejo answers.
    let seeding = app.clone();
    tokio::spawn(async move {
        for attempt in 0..60 {
            match seeding.git.version().await {
                Ok(v) => {
                    println!("potluck-share: git hosting is Forgejo {v}");
                    match seeding.seed_base().await {
                        Ok(()) => return,
                        Err(e) => eprintln!("potluck-share: the base creations: {}", e.message),
                    }
                }
                Err(e) if attempt % 10 == 0 => eprintln!("potluck-share: waiting for git hosting ({e})"),
                Err(_) => {}
            }
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    });

    // the console on an address of its own (a tailnet), waiting for it to come up
    if !app.cfg.console_listen.is_empty() {
        let at = app.cfg.console_listen.clone();
        let console = potluck_share::console_router(app.clone());
        tokio::spawn(async move {
            let mut said = false;
            loop {
                match tokio::net::TcpListener::bind(&at).await {
                    Ok(l) => {
                        println!("potluck-share: the fleet's console listens on {at}");
                        if let Err(e) = axum::serve(l, console).await {
                            eprintln!("potluck-share: the console: {e}");
                        }
                        return;
                    }
                    Err(e) => {
                        if !said {
                            eprintln!("potluck-share: the console can't listen on {at} yet ({e}); trying every 5 seconds");
                            said = true;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                }
            }
        });
    }

    let router = potluck_share::router(app);
    let listener = match tokio::net::TcpListener::bind(&listen).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("potluck-share: couldn't listen on {listen}: {e}");
            std::process::exit(2);
        }
    };
    println!("potluck-share: listening on {listen}");
    let stop = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let stop = async {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signals");
        tokio::select! { _ = stop => {}, _ = term.recv() => {} }
    };
    if let Err(e) = axum::serve(listener, router).with_graceful_shutdown(stop).await {
        eprintln!("potluck-share: {e}");
    }
}

/// `fleet-staff` and `fleet-node`: the fleet's staff and nodes, from the
/// machine the market runs on (the first admin has to come from here).
fn fleet_command(cfg: &config::Config, args: &[String]) -> i32 {
    if cfg.postgres.is_empty() {
        eprintln!("potluck-share: the fleet needs postgres = ... in the config (or POSTGRES_URL)");
        return 2;
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a tokio runtime");
    rt.block_on(async {
        let f = match potluck_share::fleet::Fleet::open(&cfg.postgres, &cfg.data).await {
            Ok(f) => f,
            Err(e) => {
                eprintln!("potluck-share: {e}");
                return 2;
            }
        };
        let name = args.get(1).map(|s| s.as_str()).unwrap_or("");
        if name.is_empty() {
            eprintln!("which one? give a name");
            return 2;
        }
        if args[0] == "fleet-node" {
            return match f.add_node(name).await {
                Ok(t) => {
                    println!("[fleet]\nmarket = \"{}\"\nnode = \"{name}\"\ntoken = \"{t}\"", cfg.public_url);
                    0
                }
                Err(e) => {
                    eprintln!("potluck-share: {}", e.message);
                    1
                }
            };
        }
        let word = args.get(2).map(|s| s.as_str()).unwrap_or("");
        let role = potluck_share::fleet::Role::read(word);
        if role.is_none() && word != "remove" {
            eprintln!("say viewer, operator, admin or remove");
            return 2;
        }
        if args[0] == "console-allow" {
            let (id, login) = match potluck_share::console::github_id(potluck_share::console::http(), name).await {
                Ok(x) => x,
                Err(e) => {
                    eprintln!("potluck-share: {e}");
                    return 1;
                }
            };
            return match f.set_github(id, &login, role).await {
                Ok(()) => {
                    let _ = f.audit("cli", "staff", &format!("github @{login} ({id}) {word}")).await;
                    println!("done: GitHub @{login} (id {id}) is {}", if word == "remove" { "not staff" } else { word });
                    if cfg.github_client_id.is_empty() {
                        println!("(GitHub sign-in is off until github_client_id and its secret are set)");
                    }
                    0
                }
                Err(e) => {
                    eprintln!("potluck-share: {}", e.message);
                    1
                }
            };
        }
        match f.set_staff(name, role).await {
            Ok(()) => {
                let _ = f.audit("cli", "staff", &format!("{name} {word}")).await;
                println!("done: @{} is {}", name.trim_start_matches('@'), if word == "remove" { "not staff" } else { word });
                0
            }
            Err(e) => {
                eprintln!("potluck-share: {}", e.message);
                1
            }
        }
    })
}

/// `potluck-share check FOLDER`: the market's checks on a creation, so a
/// maker (or an AI helper) can see what the market will say before sharing.
fn check_folder(dir: &str) -> i32 {
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![(std::path::PathBuf::from(dir), String::new())];
    while let Some((d, prefix)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            if name.starts_with('.') {
                continue;
            }
            if e.path().is_dir() {
                stack.push((e.path(), format!("{name}/")));
            } else if let Ok(t) = std::fs::read_to_string(e.path()) {
                files.insert(name, t);
            }
        }
    }
    let words = std::env::var("POTLUCK_WORDS").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| checks::Words::parse(&t)).unwrap_or_default();
    let (_, results) = checks::run(&files, &words, &|_| false);
    for c in &results {
        println!("{:4}  {}: {}", c.result, c.name, c.note);
    }
    if checks::failed(&results) { 1 } else { 0 }
}

/// `potluck-share group ...`: the operator's way into groups, which is how
/// the first admins of the LinuxGroove group are named.
fn group_command(cfg: &config::Config, args: &[String]) -> i32 {
    let app = match market::App::open(cfg.clone(), checks::Words::default()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("potluck-share: {e}");
            return 2;
        }
    };
    let arg = |i: usize| args.get(i).map(|s| s.as_str()).unwrap_or("");
    let result = match arg(0) {
        "list" => app.groups_list().map(|groups| {
            for g in groups {
                println!("{} ({}): carries {}", g.slug, g.name, if g.rights.is_empty() { "nothing".to_string() } else { g.rights.join(", ") });
                for m in g.members {
                    println!("  @{}{}", m.handle, if m.admin { "  admin" } else { "" });
                }
            }
        }),
        "add" => app.group_add(None, arg(1), arg(2), arg(3) == "admin").map(|m| println!("done: @{} is in {}{}", m.handle, arg(1), if m.admin { " as an admin" } else { "" })),
        "remove" => app.group_remove(None, arg(1), arg(2)).map(|_| println!("done: @{} is out of {}", arg(2).trim_start_matches('@'), arg(1))),
        _ => {
            eprintln!("potluck-share group list | add GROUP NAME [admin] | remove GROUP NAME");
            return 2;
        }
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("potluck-share: {}", e.message);
            1
        }
    }
}

/// `potluck-share tag ...`: the operator's way to look at players' tags
/// (the web has no page for them yet).
fn tag_command(cfg: &config::Config, args: &[String]) -> i32 {
    let app = match market::App::open(cfg.clone(), checks::Words::default()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("potluck-share: {e}");
            return 2;
        }
    };
    let arg = |i: usize| args.get(i).map(|s| s.as_str()).unwrap_or("");
    let operator = db::Account { user_id: "operator".into(), handle: String::new(), name: String::new(), created: 0, beta: true, moderator: true, trusted: true, banned: false, about: String::new(), avatar: String::new(), named_on_web: false, young: false };
    let result = match arg(0) {
        "list" => app.tag_queue(&operator).map(|list| {
            for t in list {
                println!("{}  @{}  {}  {}x{} blocks  waiting", t.id, t.by, t.name, t.width, t.height);
            }
        }),
        // a player's tag from a PNG, listed at once: tag set HANDLE FILE.png NAME
        "set" => {
            let (handle, file, name) = (arg(1), arg(2), arg(3));
            let who = db::account_by_handle(&app.db(), handle).ok().flatten();
            match (who, std::fs::read(file)) {
                (None, _) => Err(market::Fail { status: 404, message: format!("no account has the handle {handle}") }),
                (_, Err(e)) => Err(market::Fail { status: 400, message: format!("couldn't read {file}: {e}") }),
                (Some(owner), Ok(bytes)) => {
                    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a tokio runtime");
                    rt.block_on(app.request_tag(&owner, if name.is_empty() { handle } else { name }, &bytes)).and_then(|t| match t.status.as_str() {
                        "waiting" => app.tag_decide(&operator, &t.id, "approve", ""),
                        _ => Ok(t),
                    }).map(|t| println!("done: {} is {} for @{handle}", t.id, t.status))
                }
            }
        }
        "approve" | "reject" | "remove" => app.tag_decide(&operator, arg(1), arg(0), arg(2)).map(|t| println!("done: {} is {}", t.id, t.status)),
        _ => {
            eprintln!("potluck-share tag list | set HANDLE FILE.png [NAME] | approve ID | reject ID [WHY] | remove ID [WHY]");
            return 2;
        }
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("potluck-share: {}", e.message);
            1
        }
    }
}
