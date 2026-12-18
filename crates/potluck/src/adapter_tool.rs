//! `potluck-adapter`: the release tooling for signed adapters
//! (docs/cross-version-plan.md, section 3). It is run by the
//! "Sign adapters" workflow with the signing secret from a protected
//! environment, or by hand with a key that never goes in the repository.
//!
//!   potluck-adapter keygen KEY_ID
//!   potluck-adapter sign --key-id ID --from N --to M --format rules|luau --counter C --days D --body FILE --out FILE
//!
//! `sign` reads the secret from POTLUCK_ADAPTER_SIGNING_KEY, never from an
//! argument (so it stays out of process lists and logs).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(|s| s.as_str()) {
        Some("keygen") => {
            let id = args.get(1).map(|s| s.as_str()).unwrap_or("k1");
            let (secret, public) = potluck::adapter::keygen(id);
            println!("secret (keep it secret; it goes in the CI environment's secret): {secret}");
            println!("public (goes in adapter.keys): {public}");
            0
        }
        Some("sign") => match sign(&args[1..]) {
            Ok(path) => {
                println!("signed: {path}");
                0
            }
            Err(e) => {
                eprintln!("potluck-adapter: {e}");
                1
            }
        },
        _ => {
            eprintln!("potluck-adapter keygen KEY_ID | sign --key-id ID --from N --to M --format rules|luau --counter C --days D --body FILE --out FILE");
            2
        }
    };
    std::process::exit(code);
}

fn sign(args: &[String]) -> Result<String, String> {
    let get = |name: &str| -> Result<String, String> {
        let i = args.iter().position(|a| a == name).ok_or(format!("{name} is needed"))?;
        args.get(i + 1).cloned().ok_or(format!("{name} needs a value"))
    };
    let num = |name: &str| -> Result<u64, String> { get(name)?.parse().map_err(|_| format!("{name} must be a number")) };
    let secret = std::env::var("POTLUCK_ADAPTER_SIGNING_KEY").map_err(|_| "POTLUCK_ADAPTER_SIGNING_KEY isn't set")?;
    let body = std::fs::read(get("--body")?).map_err(|e| e.to_string())?;
    let days = num("--days")?;
    if days == 0 || days > 400 {
        return Err("--days must be 1 to 400".into());
    }
    let pkg = potluck::adapter::sign(&secret, &get("--key-id")?, num("--from")? as u32, num("--to")? as u32, &get("--format")?, &body, num("--counter")?, potluck::adapter::now(), days)?;
    let out = get("--out")?;
    std::fs::write(&out, serde_json::to_string(&pkg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(out)
}
