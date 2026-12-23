use super::*;

const GAME: &str = r#"
local shop = require("@potluck/shop")
local world = require("@potluck/world@0.54")
local input = require("@potluck/input")
shop.on(function(p, id) print(p.name .. " has " .. id) end)
input.on("shop", function(p) print(tostring(shop.offer(p, "moon"))) end)
world.on("player_joined", function(p) input.focus(p) end)
"#;

const TESTS: &str = r#"
local test = require("@potluck/test@0.18")
test.case("an offer, a yes, and it's theirs", function()
	local p = test.player("Ada")
	test.wait(0.5)
	test.check(test.offered(p) == nil)
	test.press(p, "shop")
	test.wait(0.2)
	test.same(test.offered(p), "moon")
	test.get(p, "moon")
	test.wait(0.2)
	test.check(test.owns(p, "moon"))
end)
test.case("they come with what they had", function()
	local p = test.player("Bo", { owns = { "moon" } })
	test.wait(0.2)
	test.press(p, "shop")
	test.wait(0.2)
	test.check(test.owns(p, "moon"))
	test.check(test.offered(p) == nil, "nobody's offered what they have")
end)
"#;

fn game(products: &str) -> Creation {
    let toml = format!("name = \"Moon golf\"\nminigame = true\n[actions.shop]\nname = \"Shop\"\npad = \"X\"\n{products}");
    let mut c = crate::shapes::find("lost-kite").unwrap().creation();
    c.id = "moon-golf".into();
    c.origin = Origin::Mine;
    c.manifest = toml::from_str(&toml).unwrap();
    c.files = [("potluck.toml", toml.as_str()), ("main.luau", GAME), ("test.luau", TESTS)].map(|(n, t)| (n.to_string(), t.to_string())).into();
    c
}

const MOON: &str = "[products.moon]\nname = \"The moon course\"\nkind = \"pass\"\nabout = \"Nine more holes\"\n";

#[test]
fn a_game_offers_something_and_hears_who_has_it() {
    let world = crate::world::generate(crate::SEED);
    let r = crate::testing::run(&game(MOON), &world);
    assert!(r.passed(), "{}", r.text());
    let bad = crate::testing::run(&game("[products.moon]\nname = \"The moon course\"\nkind = \"tip\"\nabout = \"x\"\n"), &world);
    assert!(bad.text().contains("tips aren't here yet"), "{}", bad.text());
}

fn signed(key: &ed25519_dalek::SigningKey, body: Json) -> String {
    use base64::Engine;
    use ed25519_dalek::Signer;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let text = body.to_string();
    format!("{}.{}", b64.encode(&text), b64.encode(key.sign(text.as_bytes()).to_bytes()))
}

#[test]
fn a_note_counts_only_for_its_world_its_game_and_its_player() {
    use base64::Engine;
    let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let public = base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes());
    let mut c = game(MOON);
    (c.origin, c.code) = (Origin::Code("K7M2QX4P".into()), Some("K7M2QX4P".into()));
    let mut lib = Library::default();
    lib.list.insert(c.id.clone(), c);
    let (mut till, mut shop) = (Till::default(), Shop::default());
    shop.want("moon-golf");
    till.asked.insert(("moon-golf".into(), 4), Asked { word: "theword".into(), next: 0.0, tries: 1 });
    let soon = crate::hosting::now() + 60;
    let note = |word: &str, code: &str, who: &str, until: i64| serde_json::json!({ "owns": ["moon", "gone_since"], "code": code, "who": who, "word": word, "until": until });
    let other = ed25519_dalek::SigningKey::from_bytes(&[8; 32]);
    for bad in [
        signed(&key, note("another", "K7M2QX4P", "ada", soon)),
        signed(&key, note("theword", "OTHER234", "ada", soon)),
        signed(&key, note("theword", "K7M2QX4P", "bob", soon)),
        signed(&key, note("theword", "K7M2QX4P", "ada", soon - 90)),
        signed(&other, note("theword", "K7M2QX4P", "ada", soon)),
        "nonsense".into(),
    ] {
        shown(&mut till, &mut shop, &lib, "moon-golf", 4, Some("ada"), Some(&public), &bad);
        assert!(!shop.owns("moon-golf", 4, "moon"), "{bad}");
    }
    // nor can a note be a way into a server
    assert!(crate::hosting::Pass::open(&signed(&key, note("theword", "K7M2QX4P", "ada", soon)), &public, "").is_err());
    shown(&mut till, &mut shop, &lib, "moon-golf", 4, Some("ada"), Some(&public), &signed(&key, note("theword", "K7M2QX4P", "ada", soon)));
    assert!(shop.owns("moon-golf", 4, "moon") && !shop.owns("moon-golf", 4, "gone_since"));
    assert_eq!(shop.news("moon-golf", |_| true), vec![(4, "moon".to_string())]);
    // a reload hears it again, and a guest can't say it's practice in a shared game
    shop.want("moon-golf");
    assert_eq!(shop.news("moon-golf", |_| true).len(), 1);
    practiced(&mut till, &mut shop, &lib, "moon-golf", 5, "Bo", false, "moon");
    assert!(!shop.owns("moon-golf", 5, "moon"));
    // nobody's asked over and over
    assert!(shop.offer("moon-golf", 5, "moon", 1.0) && !shop.offer("moon-golf", 5, "moon", 5.0) && shop.offer("moon-golf", 5, "moon", 12.0));
    assert!(!shop.offer("moon-golf", 4, "moon", 50.0), "they have it");
}

#[test]
fn the_offer_is_in_potlucks_words_and_waits_for_a_parent() {
    let mut focus = Focus::default();
    focus.offered = Some(sample());
    let mut settings = Settings::default();
    let has = |f: &Focus, s: &Settings, t: &str| page(f, s).1.iter().any(|i| i.label.contains(t));
    assert!(has(&focus, &settings, "Free") && has(&focus, &settings, "Get it") && has(&focus, &settings, "by Kestrel"));
    settings.young = true;
    assert!(has(&focus, &settings, "Ask a parent") && !has(&focus, &settings, "Get it"));
    focus.offered.as_mut().unwrap().info.as_mut().unwrap().stopped = true;
    assert!(!has(&focus, &settings, "Ask a parent") && has(&focus, &settings, "just now"));
}
