//! Signed adapters (docs/cross-version-plan.md, section 3): small files that
//! teach a build how to talk to a protocol newer than it was written for.
//!
//! An adapter is **data** (`rules`: renames, defaults and drops over the JSON
//! messages) or a **Luau chunk** that runs in a sandbox with no capabilities
//! at all. It is only ever used after it has been verified here:
//!
//! - signed with one of the keys built into this game (`POTLUCK_ADAPTER_KEYS`
//!   at build time: `id=base64,id=base64`). No key is ever fetched, from a
//!   market or a server, and none is trusted on first use;
//! - the signature covers the manifest text, which names the body's SHA-256,
//!   the protocols it joins, when it was made and when it expires, and a
//!   counter that never goes down (so an old adapter can't be put back);
//! - not on the deny list (keys, hashes, and an oldest `created`);
//! - a body under `MAX_BODY` bytes.
//!
//! The cache verifies again every time it loads one.

use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use mlua::{Lua, Table, Value, VmState};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most a body can be.
pub const MAX_BODY: usize = 64 * 1024;
/// A Luau adapter's memory.
const LUA_MEMORY: usize = 4 << 20;
/// How long one call into a Luau adapter may take.
const CALL_BUDGET: Duration = Duration::from_millis(2);
/// Most messages one message can become, and the most rules.
pub const MAX_OUT: usize = 8;
const MAX_RULES: usize = 256;
/// Deepest a message may nest, going into or out of Luau.
const MAX_DEPTH: usize = 16;

/// The public keys this build trusts, by id.
pub struct Keyring(Vec<(String, VerifyingKey)>);

impl Keyring {
    /// Reads `id=base64` pairs, separated by commas. Bad entries are left out.
    pub fn parse(text: &str) -> Keyring {
        let b64 = base64::engine::general_purpose::STANDARD;
        let keys = text
            .split(',')
            .filter_map(|pair| {
                let (id, key) = pair.trim().split_once('=')?;
                let bytes: [u8; 32] = b64.decode(key.trim()).ok()?.try_into().ok()?;
                Some((id.trim().to_string(), VerifyingKey::from_bytes(&bytes).ok()?))
            })
            .collect();
        Keyring(keys)
    }

    /// The keys built in. A build with none refuses every adapter.
    pub fn built_in() -> Keyring {
        Keyring::parse(option_env!("POTLUCK_ADAPTER_KEYS").unwrap_or(""))
    }

    fn get(&self, id: &str) -> Option<&VerifyingKey> {
        self.0.iter().find(|(k, _)| k == id).map(|(_, v)| v)
    }
}

/// What the signature covers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Manifest {
    /// The protocol an adapter's user speaks, and the one it talks to.
    pub from: u32,
    pub to: u32,
    /// `"rules"` or `"luau"`.
    pub format: String,
    /// The body's SHA-256, in hex.
    pub sha256: String,
    /// Goes up with each adapter published for a pair.
    pub counter: u64,
    /// Seconds since 1970.
    pub created: u64,
    pub expires: u64,
    pub key_id: String,
}

/// A file as it's published and cached: the manifest as signed (text), its
/// Ed25519 signature (base64) and the body (base64).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Package {
    pub manifest: String,
    pub signature: String,
    pub body: String,
}

/// What's been taken back: keys, adapters by hash, and anything made before
/// a time. Signed by the same keys when it's fetched (stage 4).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Deny {
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub hashes: Vec<String>,
    #[serde(default)]
    pub made_before: u64,
}

/// One data rule. `kind` is a message's name, as the JSON has it (`"Me"`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Rule {
    /// Calls a field something else.
    Rename { kind: String, field: String, to: String },
    /// Fills a field a message doesn't have.
    Default { kind: String, field: String, value: serde_json::Value },
    /// Takes a field out.
    DropField { kind: String, field: String },
    /// Takes a message out.
    Drop { kind: String },
}

/// A rule set for each way a message goes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Rules {
    /// Applied to what comes in from the other end.
    #[serde(default)]
    pub up: Vec<Rule>,
    /// Applied to what goes out to it.
    #[serde(default)]
    pub down: Vec<Rule>,
}

/// Which way a message is going.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    Up,
    Down,
}

impl Rules {
    /// Applies the rules for `way` to a message (as JSON): zero messages when
    /// it's dropped, else one.
    pub fn apply(&self, way: Way, msg: serde_json::Value) -> Vec<serde_json::Value> {
        let rules = if way == Way::Up { &self.up } else { &self.down };
        let mut msg = msg;
        for r in rules {
            let Some((kind, body)) = split(&mut msg) else { continue };
            match r {
                Rule::Drop { kind: k } if *k == kind => return vec![],
                Rule::Rename { kind: k, field, to } if *k == kind => {
                    if let Some(v) = body.as_object_mut().and_then(|o| o.remove(field)) {
                        body.as_object_mut().map(|o| o.insert(to.clone(), v));
                    }
                }
                Rule::Default { kind: k, field, value } if *k == kind => {
                    body.as_object_mut().map(|o| o.entry(field.clone()).or_insert(value.clone()));
                }
                Rule::DropField { kind: k, field } if *k == kind => {
                    body.as_object_mut().map(|o| o.remove(field));
                }
                _ => {}
            }
        }
        vec![msg]
    }
}

/// A message's name and its fields: serde writes `{"Name": {..}}`.
fn split(msg: &mut serde_json::Value) -> Option<(String, &mut serde_json::Value)> {
    let o = msg.as_object_mut()?;
    if o.len() != 1 {
        return None;
    }
    let (k, v) = o.iter_mut().next()?;
    Some((k.clone(), v))
}

/// A verified adapter, ready to use.
pub enum Adapter {
    Rules { from: u32, to: u32, rules: Rules },
    Luau { from: u32, to: u32, source: String },
}

/// Checks a package and gives the adapter, or says why not. `now` is seconds
/// since 1970 and `floor` the highest counter already seen for this pair.
pub fn verify(pkg: &Package, keys: &Keyring, deny: &Deny, now: u64, floor: u64) -> Result<Adapter, String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    // the key is looked up by the manifest's own word, but nothing else of it
    // is believed until the signature has passed
    let key_id = serde_json::from_str::<Manifest>(&pkg.manifest).map_err(|_| "adapter: unreadable manifest")?.key_id;
    if deny.keys.contains(&key_id) {
        return Err("adapter: its key has been taken back".into());
    }
    let key = keys.get(&key_id).ok_or("adapter: not signed with a key this game trusts")?;
    let sig: [u8; 64] = b64.decode(&pkg.signature).ok().and_then(|s| s.try_into().ok()).ok_or("adapter: unreadable signature")?;
    key.verify_strict(pkg.manifest.as_bytes(), &Signature::from_bytes(&sig)).map_err(|_| "adapter: the signature doesn't match")?;
    let m: Manifest = serde_json::from_str(&pkg.manifest).map_err(|_| "adapter: unreadable manifest")?;
    if pkg.body.len() > MAX_BODY * 2 {
        return Err("adapter: too big".into());
    }
    let body = b64.decode(&pkg.body).map_err(|_| "adapter: unreadable body")?;
    if body.len() > MAX_BODY {
        return Err("adapter: too big".into());
    }
    if crate::share::sha256_hex(&body) != m.sha256 {
        return Err("adapter: the body isn't the one that was signed".into());
    }
    if deny.hashes.contains(&m.sha256) || m.created < deny.made_before {
        return Err("adapter: it has been taken back".into());
    }
    if now >= m.expires {
        return Err("adapter: it has expired".into());
    }
    if m.counter < floor {
        return Err("adapter: older than one already used".into());
    }
    let text = String::from_utf8(body).map_err(|_| "adapter: the body isn't text")?;
    match m.format.as_str() {
        "rules" => {
            let rules: Rules = serde_json::from_str(&text).map_err(|e| format!("adapter: bad rules ({e})"))?;
            if rules.up.len() > MAX_RULES || rules.down.len() > MAX_RULES {
                return Err("adapter: too many rules".into());
            }
            Ok(Adapter::Rules { from: m.from, to: m.to, rules })
        }
        "luau" => Ok(Adapter::Luau { from: m.from, to: m.to, source: text }),
        _ => Err("adapter: a kind this game doesn't know".into()),
    }
}

/// Cached adapters on disk, one file per pair. They are verified again each
/// time they're read, and a lower counter never replaces a higher one.
pub struct Cache {
    dir: std::path::PathBuf,
}

impl Cache {
    pub fn new(dir: std::path::PathBuf) -> Cache {
        Cache { dir }
    }

    fn path(&self, from: u32, to: u32) -> std::path::PathBuf {
        self.dir.join(format!("{from}-{to}.json"))
    }

    fn counters(&self) -> std::path::PathBuf {
        self.dir.join("counters.json")
    }

    /// The highest counter seen for a pair, even of an adapter since gone.
    pub fn floor(&self, from: u32, to: u32) -> u64 {
        let all: std::collections::BTreeMap<String, u64> = std::fs::read_to_string(self.counters()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        all.get(&format!("{from}-{to}")).copied().unwrap_or(0)
    }

    /// Verifies and keeps an adapter.
    pub fn store(&self, pkg: &Package, keys: &Keyring, deny: &Deny, now: u64) -> Result<(), String> {
        let m: Manifest = serde_json::from_str(&pkg.manifest).map_err(|_| "adapter: unreadable manifest")?;
        verify(pkg, keys, deny, now, self.floor(m.from, m.to))?;
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.path(m.from, m.to), serde_json::to_string(pkg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let mut all: std::collections::BTreeMap<String, u64> = std::fs::read_to_string(self.counters()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        all.insert(format!("{}-{}", m.from, m.to), m.counter);
        std::fs::write(self.counters(), serde_json::to_string(&all).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    /// The adapter for a pair, if one is kept and still verifies.
    pub fn load(&self, from: u32, to: u32, keys: &Keyring, deny: &Deny, now: u64) -> Result<Adapter, String> {
        let text = std::fs::read_to_string(self.path(from, to)).map_err(|_| "adapter: none kept")?;
        let pkg: Package = serde_json::from_str(&text).map_err(|_| "adapter: unreadable file")?;
        verify(&pkg, keys, deny, now, self.floor(from, to))
    }
}

/// The market's address for an adapter, and for the deny list.
fn urls(market: &str, from: u32, to: u32) -> (String, String) {
    let m = market.trim_end_matches('/');
    (format!("{m}/api/compat/{from}/{to}"), format!("{m}/api/compat/deny"))
}

/// Fetches the adapter from `from` to `to` and keeps it if it verifies. The
/// market is only where the file is kept: what it sends is checked here,
/// against keys built into this game. Blocking, so call it from a thread.
/// Gives whether an adapter is now kept.
pub fn fetch(market: &str, from: u32, to: u32, cache: &Cache, keys: &Keyring, now: u64) -> Result<bool, String> {
    let (adapter, deny) = urls(market, from, to);
    // the deny list first; a market with none (or one we can't read) denies nothing new
    let deny: Deny = crate::share::get_text(&deny, 4 * MAX_BODY).ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let Some(text) = crate::share::get_text(&adapter, 4 * MAX_BODY)? else { return Ok(false) };
    let pkg: Package = serde_json::from_str(&text).map_err(|_| "adapter: unreadable file")?;
    cache.store(&pkg, keys, &deny, now)?;
    Ok(true)
}

/// Where adapters are kept on this device.
pub fn cache_dir() -> std::path::PathBuf {
    crate::settings::data_dir().join("compat")
}

/// Seconds since 1970.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A Luau adapter's own VM: no capabilities, a small memory and a short time
/// for each call.
pub struct LuauAdapter {
    lua: Lua,
    until: Arc<Mutex<Option<Instant>>>,
    up: mlua::Function,
    down: mlua::Function,
}

impl LuauAdapter {
    /// Loads the chunk, which returns `{ up = function(msg) .. end, down = .. }`.
    /// Each takes a message as a table and returns a list of messages (a
    /// table of tables), or nil to drop it. An empty table is read back as `[]`.
    pub fn new(source: &str) -> Result<LuauAdapter, String> {
        let lua = Lua::new();
        lua.set_memory_limit(LUA_MEMORY).map_err(|e| e.to_string())?;
        let until: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let u = until.clone();
        lua.set_interrupt(move |_| match *u.lock().unwrap() {
            Some(t) if Instant::now() > t => Err(mlua::Error::runtime("adapter: took too long")),
            _ => Ok(VmState::Continue),
        });
        // no clock, no dice, no output and no loading: taken out before the
        // sandbox makes the globals read-only
        let globals = lua.globals();
        for name in ["print", "os", "require", "debug", "dofile", "load", "loadfile", "io"] {
            globals.set(name, Value::Nil).map_err(|e| e.to_string())?;
        }
        let math: Table = globals.get("math").map_err(|e| e.to_string())?;
        for name in ["random", "randomseed"] {
            math.set(name, Value::Nil).map_err(|e| e.to_string())?;
        }
        crate::script::lock_down(&lua).map_err(|e| e.to_string())?;
        *until.lock().unwrap() = Some(Instant::now() + CALL_BUDGET * 10);
        let table: Table = lua.load(source).set_name("adapter").eval().map_err(|e| format!("adapter: {e}"))?;
        *until.lock().unwrap() = None;
        let (up, down) = (table.get("up").map_err(|e| e.to_string())?, table.get("down").map_err(|e| e.to_string())?);
        Ok(LuauAdapter { lua, until, up, down })
    }

    /// Runs one message through. An adapter that fails, runs over its time or
    /// returns too much is an error, and the connection ends.
    pub fn apply(&self, way: Way, msg: &serde_json::Value) -> Result<Vec<serde_json::Value>, String> {
        let input = to_lua(&self.lua, msg, 0).map_err(|e| e.to_string())?;
        *self.until.lock().unwrap() = Some(Instant::now() + CALL_BUDGET);
        let f = if way == Way::Up { &self.up } else { &self.down };
        let out: Value = f.call(input).map_err(|e| format!("adapter: {e}"))?;
        *self.until.lock().unwrap() = None;
        match out {
            Value::Nil => Ok(vec![]),
            Value::Table(list) => {
                let mut msgs = vec![];
                for v in list.sequence_values::<Value>() {
                    if msgs.len() >= MAX_OUT {
                        return Err("adapter: too many messages".into());
                    }
                    let m = from_lua(&v.map_err(|e| e.to_string())?, 0)?;
                    if serde_json::to_vec(&m).map_or(true, |b| b.len() > MAX_BODY) {
                        return Err("adapter: a message is too big".into());
                    }
                    msgs.push(m);
                }
                Ok(msgs)
            }
            _ => Err("adapter: it must return a list of messages".into()),
        }
    }
}

fn to_lua(lua: &Lua, v: &serde_json::Value, depth: usize) -> mlua::Result<Value> {
    if depth > MAX_DEPTH {
        return Err(mlua::Error::runtime("adapter: message nests too deep"));
    }
    Ok(match v {
        serde_json::Value::Null => Value::Nil,
        serde_json::Value::Bool(b) => Value::Boolean(*b),
        serde_json::Value::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(s) => Value::String(lua.create_string(s)?),
        serde_json::Value::Array(a) => {
            let t = lua.create_table()?;
            for (i, x) in a.iter().enumerate() {
                t.raw_set(i + 1, to_lua(lua, x, depth + 1)?)?;
            }
            Value::Table(t)
        }
        serde_json::Value::Object(o) => {
            let t = lua.create_table()?;
            for (k, x) in o {
                t.raw_set(k.as_str(), to_lua(lua, x, depth + 1)?)?;
            }
            Value::Table(t)
        }
    })
}

fn from_lua(v: &Value, depth: usize) -> Result<serde_json::Value, String> {
    if depth > MAX_DEPTH {
        return Err("adapter: message nests too deep".into());
    }
    Ok(match v {
        Value::Nil => serde_json::Value::Null,
        Value::Boolean(b) => (*b).into(),
        Value::Integer(i) => (*i as i64).into(),
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 9.0e15 => (*n as i64).into(),
        Value::Number(n) => serde_json::Number::from_f64(*n).map_or(serde_json::Value::Null, Into::into),
        Value::String(s) => s.to_str().map_err(|e| e.to_string())?.to_string().into(),
        Value::Table(t) => {
            let len = t.raw_len();
            let mut pairs = vec![];
            for p in t.pairs::<Value, Value>() {
                pairs.push(p.map_err(|e| e.to_string())?);
            }
            if pairs.len() > 4096 {
                return Err("adapter: a message is too big".into());
            }
            if pairs.len() == len {
                serde_json::Value::Array(pairs.iter().map(|(_, x)| from_lua(x, depth + 1)).collect::<Result<_, _>>()?)
            } else {
                let mut o = serde_json::Map::new();
                for (k, x) in &pairs {
                    let Value::String(k) = k else { return Err("adapter: a message's keys must be text".into()) };
                    o.insert(k.to_str().map_err(|e| e.to_string())?.to_string(), from_lua(x, depth + 1)?);
                }
                serde_json::Value::Object(o)
            }
        }
        _ => return Err("adapter: a message can hold only text, numbers, booleans and tables".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    const NOW: u64 = 1_800_000_000;

    fn key(n: u8) -> SigningKey {
        SigningKey::from_bytes(&[n; 32])
    }

    fn ring(entries: &[(&str, u8)]) -> Keyring {
        let b64 = base64::engine::general_purpose::STANDARD;
        Keyring::parse(&entries.iter().map(|(id, n)| format!("{id}={}", b64.encode(key(*n).verifying_key().to_bytes()))).collect::<Vec<_>>().join(","))
    }

    fn make(format: &str, body: &str, signer: u8, key_id: &str, counter: u64, expires: u64) -> Package {
        let b64 = base64::engine::general_purpose::STANDARD;
        let m = Manifest { from: 84, to: 90, format: format.into(), sha256: crate::share::sha256_hex(body.as_bytes()), counter, created: NOW - 100, expires, key_id: key_id.into() };
        let text = serde_json::to_string(&m).unwrap();
        Package { signature: b64.encode(key(signer).sign(text.as_bytes()).to_bytes()), manifest: text, body: b64.encode(body) }
    }

    fn good() -> Package {
        make("rules", r#"{"up":[],"down":[]}"#, 1, "a", 5, NOW + 1000)
    }

    fn err(p: &Package, deny: &Deny, floor: u64) -> String {
        verify(p, &ring(&[("a", 1), ("b", 2)]), deny, NOW, floor).err().expect("should be refused")
    }

    #[test]
    fn a_good_adapter_verifies() {
        assert!(verify(&good(), &ring(&[("a", 1)]), &Deny::default(), NOW, 5).is_ok());
    }

    #[test]
    fn a_build_with_no_keys_refuses_everything() {
        assert!(verify(&good(), &Keyring::parse(""), &Deny::default(), NOW, 0).is_err());
    }

    #[test]
    fn the_wrong_key_a_changed_byte_and_an_unknown_id_are_refused() {
        assert!(err(&make("rules", "{}", 2, "a", 5, NOW + 1000), &Deny::default(), 0).contains("signature"));
        assert!(err(&make("rules", "{}", 1, "zzz", 5, NOW + 1000), &Deny::default(), 0).contains("trusts"));
        let mut p = good();
        p.manifest = p.manifest.replace("\"counter\":5", "\"counter\":6");
        assert!(err(&p, &Deny::default(), 0).contains("signature"));
        let mut p = good();
        p.body = base64::engine::general_purpose::STANDARD.encode(r#"{"up":[{"op":"drop","kind":"Me"}]}"#);
        assert!(err(&p, &Deny::default(), 0).contains("signed"));
    }

    #[test]
    fn expired_rolled_back_and_taken_back_adapters_are_refused() {
        assert!(err(&make("rules", "{}", 1, "a", 5, NOW), &Deny::default(), 0).contains("expired"));
        assert!(err(&good(), &Deny::default(), 6).contains("older"));
        assert!(err(&good(), &Deny { keys: vec!["a".into()], ..Deny::default() }, 0).contains("key"));
        assert!(err(&good(), &Deny { hashes: vec![good_hash()], ..Deny::default() }, 0).contains("taken back"));
        assert!(err(&good(), &Deny { made_before: NOW, ..Deny::default() }, 0).contains("taken back"));
    }

    fn good_hash() -> String {
        crate::share::sha256_hex(br#"{"up":[],"down":[]}"#)
    }

    #[test]
    fn a_body_over_the_limit_is_refused() {
        let big = format!("{{\"up\":[],\"pad\":\"{}\"}}", "x".repeat(MAX_BODY));
        assert!(err(&make("rules", &big, 1, "a", 5, NOW + 1000), &Deny::default(), 0).contains("big"));
    }

    #[test]
    fn the_cache_checks_again_and_never_goes_back() {
        let dir = std::env::temp_dir().join(format!("adapter-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::new(dir.clone());
        let keys = ring(&[("a", 1)]);
        cache.store(&good(), &keys, &Deny::default(), NOW).unwrap();
        assert!(cache.load(84, 90, &keys, &Deny::default(), NOW).is_ok());
        // a lower counter can't replace it
        assert!(cache.store(&make("rules", "{}", 1, "a", 4, NOW + 1000), &keys, &Deny::default(), NOW).is_err());
        // taken back later: no longer loads
        assert!(cache.load(84, 90, &keys, &Deny { keys: vec!["a".into()], ..Deny::default() }, NOW).is_err());
        // a file changed on disk no longer loads
        let f = dir.join("84-90.json");
        std::fs::write(&f, std::fs::read_to_string(&f).unwrap().replace("counter\\\":5", "counter\\\":9")).unwrap();
        assert!(cache.load(84, 90, &keys, &Deny::default(), NOW).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rules_rename_fill_and_drop() {
        let rules: Rules = serde_json::from_str(
            r#"{"up":[{"op":"rename","kind":"Me","field":"sneak","to":"crouch"},{"op":"default","kind":"Me","field":"swings","value":0},{"op":"drop","kind":"Old"}],
                "down":[{"op":"drop_field","kind":"Me","field":"jumped"}]}"#,
        )
        .unwrap();
        assert_eq!(rules.apply(Way::Up, json!({"Me": {"sneak": true}})), vec![json!({"Me": {"crouch": true, "swings": 0}})]);
        assert!(rules.apply(Way::Up, json!({"Old": {}})).is_empty());
        assert_eq!(rules.apply(Way::Down, json!({"Me": {"jumped": true, "yaw": 1.5}})), vec![json!({"Me": {"yaw": 1.5}})]);
        assert_eq!(rules.apply(Way::Down, json!("Ping")), vec![json!("Ping")]);
    }

    #[test]
    fn luau_adapters_translate_and_nothing_else() {
        let a = LuauAdapter::new(
            r#"return {
                up = function(m) if m.Me then m.Me.crouch = m.Me.sneak; m.Me.sneak = nil end return { m } end,
                down = function(m) return { m, { Ping = {} } } end,
            }"#,
        )
        .unwrap();
        assert_eq!(a.apply(Way::Up, &json!({"Me": {"sneak": true, "yaw": 2}})).unwrap(), vec![json!({"Me": {"crouch": true, "yaw": 2}})]);
        assert_eq!(a.apply(Way::Down, &json!({"X": {"n": 1}})).unwrap().len(), 2);
    }

    #[test]
    fn luau_adapters_have_no_clock_dice_output_or_loading() {
        for body in ["return { up = function(m) return { { t = os.time() } } end, down = function(m) end }", "return { up = function(m) return { { t = math.random() } } end, down = function(m) end }", "return { up = function(m) print('x') end, down = function(m) end }", "return { up = function(m) return { { t = loadstring('return 1')() } } end, down = function(m) end }", "return { up = function(m) return { { t = require('x') } } end, down = function(m) end }"] {
            let a = LuauAdapter::new(body).unwrap();
            assert!(a.apply(Way::Up, &json!({"A": {}})).is_err(), "{body}");
        }
    }

    #[test]
    fn luau_adapters_that_loop_hog_memory_or_say_too_much_are_stopped() {
        let a = LuauAdapter::new("return { up = function(m) while true do end end, down = function(m) end }").unwrap();
        let started = Instant::now();
        assert!(a.apply(Way::Up, &json!({"A": {}})).unwrap_err().contains("too long"));
        assert!(started.elapsed() < Duration::from_secs(2));
        let a = LuauAdapter::new("return { up = function(m) local t = {} for i = 1, 1e8 do t[i] = string.rep('x', 1000) .. i end return { t } end, down = function(m) end }").unwrap();
        assert!(a.apply(Way::Up, &json!({"A": {}})).is_err());
        let a = LuauAdapter::new("return { up = function(m) local o = {} for i = 1, 20 do o[i] = m end return o end, down = function(m) end }").unwrap();
        assert!(a.apply(Way::Up, &json!({"A": {}})).unwrap_err().contains("too many"));
        assert!(LuauAdapter::new("while true do end").is_err());
        assert!(LuauAdapter::new("return 5").is_err());
    }

    #[test]
    fn a_message_deeper_than_the_limit_is_refused_going_in() {
        let mut v = json!(1);
        for _ in 0..40 {
            v = json!({ "n": v });
        }
        let a = LuauAdapter::new("return { up = function(m) return { m } end, down = function(m) end }").unwrap();
        assert!(a.apply(Way::Up, &v).is_err());
    }

    /// A market that answers the two paths from a table, then stops.
    fn market(files: Vec<(String, Option<String>)>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(files.len()) {
                let mut s = stream.unwrap();
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap();
                let line = String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string();
                let body = files.iter().find(|(p, _)| line.contains(&format!(" {p} "))).and_then(|(_, b)| b.clone());
                let reply = match body {
                    Some(b) => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len()),
                    None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                };
                s.write_all(reply.as_bytes()).unwrap();
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn fetching_keeps_what_verifies_and_nothing_else() {
        let keys = ring(&[("a", 1)]);
        let dir = std::env::temp_dir().join(format!("adapter-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::new(dir.clone());
        let now = now();
        let pkg = |signer: u8| serde_json::to_string(&make("rules", r#"{"up":[],"down":[]}"#, signer, "a", 5, now + 1000)).unwrap();
        // a good one is kept
        let url = market(vec![("/api/compat/deny".into(), None), ("/api/compat/84/90".into(), Some(pkg(1)))]);
        assert_eq!(fetch(&url, 84, 90, &cache, &keys, now), Ok(true));
        assert!(cache.load(84, 90, &keys, &Deny::default(), now).is_ok());
        // none there
        let url = market(vec![("/api/compat/deny".into(), None), ("/api/compat/84/91".into(), None)]);
        assert_eq!(fetch(&url, 84, 91, &cache, &keys, now), Ok(false));
        // signed by the wrong key: refused, and nothing is kept
        let url = market(vec![("/api/compat/deny".into(), None), ("/api/compat/84/92".into(), Some(pkg(2)))]);
        assert!(fetch(&url, 84, 92, &cache, &keys, now).is_err());
        assert!(cache.load(84, 92, &keys, &Deny::default(), now).is_err());
        // the market's deny list is honored
        let url = market(vec![("/api/compat/deny".into(), Some(r#"{"keys":["a"]}"#.into())), ("/api/compat/84/93".into(), Some(pkg(1)))]);
        assert!(fetch(&url, 84, 93, &cache, &keys, now).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
