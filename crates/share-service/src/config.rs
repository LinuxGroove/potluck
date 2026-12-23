//! The service's settings: a TOML file (`--config`, or `POTLUCK_SHARE_CONFIG`)
//! with secrets that may come from the environment instead, so they never sit
//! in a file that gets copied around.

use std::path::PathBuf;

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// Where the service listens: `127.0.0.1:47180` behind a proxy.
    pub listen: String,
    /// The address players and browsers use, without a trailing slash.
    pub public_url: String,
    /// The index (SQLite), the signing key, and files when `store.kind` is "folder".
    pub data: PathBuf,
    /// The LinuxGroove game server; game sign-ins are checked against it.
    pub nakama: String,
    pub forgejo: Forgejo,
    pub store: Store,
    /// Sharing to Everyone needs an invite while this is on.
    pub invite_only: bool,
    /// Different players' reports that hide a creation until a moderator looks.
    pub hide_after_reports: u32,
    /// Words the text check looks for, one a line (`word*` matches the start of words).
    pub words: Option<PathBuf>,
    /// Accept `dev:<id>:<name>` instead of a game sign-in: for tests and trying
    /// the service on one machine only. Refused when `public_url` is https.
    pub dev_accounts: bool,
    /// What players get in games is marked as for testing (`shop.rs`): a
    /// market to try things on, never the one people use.
    pub shop_test: bool,
    /// Let the server list check servers on this machine and private
    /// networks: for tests and a market on a LAN only.
    pub private_servers: bool,
    /// The relay that carries worlds shared from home when two players
    /// can't reach each other directly (iroh-relay, in the market's snap): its
    /// https address, given to the game. Empty: friends connect directly or
    /// not at all.
    pub relay: String,
    /// The token iroh-relay sends with its access checks
    /// (`/api/relay/allow`), or `RELAY_TOKEN`. Empty: nobody may ask.
    pub relay_token: String,
    /// The official server players reach from the game's title (its Lobby):
    /// an address like `wss://lobby.potluck.linuxgroove.com`, and its name.
    /// Empty: this market has none.
    pub official: String,
    pub official_name: String,
    /// The market's index and the fleet's registry (PostgreSQL), as a
    /// connection string like `host=/var/snap/potluck-market/common/postgres
    /// user=market dbname=market`, or `POSTGRES_URL`. Needed to run.
    pub postgres: String,
    /// The token Prometheus sends for `/metrics` (`Authorization: Bearer`),
    /// or `METRICS_TOKEN`. Empty: `/metrics` answers nobody.
    pub metrics_token: String,
    /// Where the fleet's console listens instead of the public address, such
    /// as a Tailscale address (`100.64.1.2:47184`). Set, the public market
    /// doesn't serve `/fleet` at all. Or `CONSOLE_LISTEN`.
    pub console_listen: String,
    /// The console's address as a browser reaches it, when it isn't
    /// `http://<console_listen>` (`tailscale serve` in front, say).
    pub console_url: String,
    /// A GitHub OAuth app for signing in to the console with GitHub (its
    /// callback is `<console address>/fleet/github/callback`), and its
    /// secret or `GITHUB_CLIENT_SECRET`. Empty: GitHub sign-in is off.
    pub github_client_id: String,
    pub github_client_secret: String,
    /// Where play testers' feedback is filed as issues, and GitHub's API
    /// (another address only in tests). The token is entered on the console.
    pub playtest_repo: String,
    pub github_api: String,
    /// Automated first-pass reviews of the review queue, by Lumo: an
    /// OpenAI-compatible chat completions URL and its token, or
    /// `LUMO_URL` and `LUMO_TOKEN`. Empty: no automated reviews, and
    /// moderators decide as before.
    pub review: Review,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Review {
    /// Such as `https://api.lumo.proton.me/v1/chat/completions`.
    pub url: String,
    /// Or `LUMO_TOKEN`.
    pub token: String,
    /// The model to ask, when the endpoint wants one named.
    pub model: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Forgejo {
    /// Forgejo's address as the service reaches it; it isn't public.
    pub url: String,
    /// An admin's access token (all scopes), or `FORGEJO_TOKEN`.
    pub token: String,
    /// Commits carry `<handle>@<email_domain>` as the maker's address.
    pub email_domain: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Store {
    /// "folder" (files under `data/files`) or "s3".
    pub kind: String,
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    /// Or `S3_ACCESS_KEY_ID` and `S3_SECRET_ACCESS_KEY`.
    pub access_key: String,
    pub secret_key: String,
    /// A public address for the bucket (a CDN in front of it): files are sent
    /// there instead of through the service.
    pub public_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: "127.0.0.1:47180".into(),
            public_url: "http://localhost:47180".into(),
            data: PathBuf::from("market-data"),
            nakama: "http://127.0.0.1:7350".into(),
            forgejo: Forgejo::default(),
            store: Store::default(),
            invite_only: true,
            hide_after_reports: 5,
            words: None,
            dev_accounts: false,
            shop_test: false,
            private_servers: false,
            relay: String::new(),
            relay_token: String::new(),
            official: String::new(),
            official_name: "Lobby".into(),
            postgres: String::new(),
            metrics_token: String::new(),
            console_listen: String::new(),
            console_url: String::new(),
            github_client_id: String::new(),
            github_client_secret: String::new(),
            playtest_repo: "LinuxGroove/potluck".into(),
            github_api: "https://api.github.com".into(),
            review: Review::default(),
        }
    }
}

impl Default for Review {
    fn default() -> Self {
        Self { url: String::new(), token: String::new(), model: String::new() }
    }
}

impl Default for Forgejo {
    fn default() -> Self {
        Self { url: "http://127.0.0.1:3000".into(), token: String::new(), email_domain: "users.potluck.linuxgroove.com".into() }
    }
}

impl Default for Store {
    fn default() -> Self {
        Self { kind: "folder".into(), endpoint: String::new(), bucket: "potluck".into(), region: "garage".into(), access_key: String::new(), secret_key: String::new(), public_url: String::new() }
    }
}

impl Config {
    /// The console's own address, when it has a listener of its own.
    pub fn console_origin(&self) -> Option<String> {
        if self.console_listen.is_empty() {
            return None;
        }
        Some(if self.console_url.is_empty() { format!("http://{}", self.console_listen) } else { self.console_url.trim_end_matches('/').to_string() })
    }

    pub fn load(path: Option<&str>) -> Result<Config, String> {
        let path = path.map(|s| s.to_string()).or_else(|| std::env::var("POTLUCK_SHARE_CONFIG").ok());
        let mut c: Config = match &path {
            Some(p) => {
                let text = std::fs::read_to_string(p).map_err(|e| format!("couldn't read {p}: {e}"))?;
                toml::from_str(&text).map_err(|e| format!("{p}: {e}"))?
            }
            None => Config::default(),
        };
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        if let Some(v) = env("FORGEJO_TOKEN") {
            c.forgejo.token = v;
        }
        if let Some(v) = env("S3_ACCESS_KEY_ID") {
            c.store.access_key = v;
        }
        if let Some(v) = env("S3_SECRET_ACCESS_KEY") {
            c.store.secret_key = v;
        }
        if let Some(v) = env("POTLUCK_SHARE_LISTEN") {
            c.listen = v;
        }
        if let Some(v) = env("POTLUCK_SHARE_DATA") {
            c.data = PathBuf::from(v);
        }
        if let Some(v) = env("POSTGRES_URL") {
            c.postgres = v;
        }
        if let Some(v) = env("CONSOLE_LISTEN") {
            c.console_listen = v;
        }
        if let Some(v) = env("GITHUB_CLIENT_SECRET") {
            c.github_client_secret = v;
        }
        if let Some(v) = env("METRICS_TOKEN") {
            c.metrics_token = v;
        }
        if let Some(v) = env("RELAY_TOKEN") {
            c.relay_token = v;
        }
        if let Some(v) = env("LUMO_TOKEN") {
            c.review.token = v;
        }
        c.public_url = c.public_url.trim_end_matches('/').to_string();
        c.forgejo.url = c.forgejo.url.trim_end_matches('/').to_string();
        c.nakama = c.nakama.trim_end_matches('/').to_string();
        if c.dev_accounts && c.public_url.starts_with("https://") {
            return Err("dev_accounts lets anyone sign in as anyone: it's only for tests on one machine, not a public address".into());
        }
        Ok(c)
    }
}
