use super::*;
use serde_json::json;

fn ada(pid: u32) -> Who {
    Who { pid, name: "Ada".into(), handle: Some("ada".into()), own: false }
}

fn wanted() -> Saves {
    Saves { wants: ["coins".to_string()].into(), ..default() }
}

fn game(_: &str) -> Option<(String, i64)> {
    Some(("code:ABCDEFGH".into(), 3))
}

fn official() -> Keeper {
    Keeper { way: Way::Supervisor(Default::default()), place: "arena-1".into(), ..default() }
}

fn said(a: &Ask, state: &str, rev: i64, data: Option<Json>) -> Answer {
    Answer { place: a.place.clone(), tag: a.tag, state: state.into(), rev, data, away: None }
}

#[test]
fn progress_is_opened_kept_as_it_changes_and_given_back() {
    let (mut k, mut s) = (official(), wanted());
    assert!(k.turn(&mut s, &[ada(7)], 0.0, vec![], game).is_empty());
    let open = k.out.remove(0);
    assert_eq!((open.act.as_str(), open.handle.as_str(), open.version, open.take), ("open", "ada", 3, false));
    assert!(s.sheet("coins", 7).is_err(), "not before it's here");
    assert!(s.settled("coins").is_empty());

    k.turn(&mut s, &[ada(7)], 0.2, vec![said(&open, "ok", 4, Some(json!({ "n": 5 })))], game);
    assert!(s.sheet("coins", 7).is_err(), "not before it hears");
    assert_eq!(s.settled("coins"), vec![(7, true)]);
    let sheet = s.sheet("coins", 7).unwrap();
    assert_eq!((sheet.at, sheet.get("n")), (At::Official, Some(&json!(5))));
    sheet.set("n", Some(json!(6))).unwrap();
    k.turn(&mut s, &[ada(7)], 5.0, vec![], game);
    assert!(k.out.is_empty(), "not at every change");
    k.turn(&mut s, &[ada(7)], 11.0, vec![], game);
    assert_eq!((k.out[0].act.as_str(), k.out[0].rev, k.out[0].data.clone()), ("keep", 4, Some(json!({ "n": 6 }))));
    k.out.clear();
    // nothing new: it only says it's still played
    k.turn(&mut s, &[ada(7)], 40.0, vec![], game);
    assert_eq!((k.out[0].act.as_str(), k.out[0].data.clone()), ("keep", None));
    k.out.clear();
    s.sheet("coins", 7).unwrap().set("n", Some(json!(7))).unwrap();
    k.turn(&mut s, &[], 41.0, vec![], game);
    assert_eq!((k.out[0].act.as_str(), k.out[0].data.clone()), ("close", Some(json!({ "n": 7 }))));
    assert!(s.sheets.is_empty());
}

#[test]
fn how_long_a_player_was_away_comes_from_the_market_or_the_file() {
    let (mut k, mut s) = (official(), wanted());
    k.turn(&mut s, &[ada(7)], 0.0, vec![], game);
    let open = k.out.remove(0);
    let mut ok = said(&open, "ok", 4, Some(json!({ "n": 5 })));
    ok.away = Some(3600);
    k.turn(&mut s, &[ada(7)], 0.2, vec![ok], game);
    s.settled("coins");
    assert_eq!(s.sheet("coins", 7).unwrap().away(), Some(3600));
    // a new player has none, and the market sending none is fine
    let (mut k, mut s) = (official(), wanted());
    k.turn(&mut s, &[ada(8)], 0.0, vec![], game);
    let open = k.out.remove(0);
    k.turn(&mut s, &[ada(8)], 0.2, vec![said(&open, "ok", 1, None)], game);
    s.settled("coins");
    assert_eq!(s.sheet("coins", 8).unwrap().away(), None);
    // a host's file says how long ago it was written, by its own clock
    let game = |id: &str| Some((format!("mine:{id}-away-{}", std::process::id()), 1));
    let (mut k, mut s) = (Keeper::default(), wanted());
    let bo = Who { pid: 3, name: "Bo".into(), handle: None, own: false };
    for round in 0..2 {
        k.turn(&mut s, std::slice::from_ref(&bo), 0.0, vec![], game);
        s.settled("coins");
        let sheet = s.sheet("coins", 3).unwrap();
        match round {
            0 => assert_eq!(sheet.away(), None, "nothing kept before"),
            _ => assert!(sheet.away().is_some_and(|a| a < 60), "{:?}", sheet.away()),
        }
        sheet.set("n", Some(json!(round))).unwrap();
        k.turn(&mut s, &[], 1.0, vec![], game);
    }
    let _ = std::fs::remove_dir_all(folder(&game("coins").unwrap().0));
}

#[test]
fn another_copy_gets_its_chance_and_a_player_isnt_kept_waiting() {
    let (mut k, mut s) = (official(), wanted());
    let mut t = 0.0;
    k.turn(&mut s, &[ada(7)], t, vec![], game);
    let mut took_at = None;
    while t < 15.0 && took_at.is_none() {
        let asked = std::mem::take(&mut k.out);
        t += 0.5;
        if asked.iter().any(|a| a.take) {
            took_at = Some(t);
        }
        let waits = asked.iter().map(|a| said(a, "wait", 0, None)).collect();
        k.turn(&mut s, &[ada(7)], t, waits, game);
    }
    assert!(took_at.is_some_and(|t| t > PATIENCE), "{took_at:?}");

    // no market at all: the round doesn't count, and says so once
    let (mut k, mut s) = (official(), wanted());
    let mut say = vec![];
    for i in 0..60 {
        say.extend(k.turn(&mut s, &[ada(7)], i as f64 * 0.5, vec![], game));
    }
    assert_eq!(say.len(), 1);
    assert_eq!(s.settled("coins"), vec![(7, false)]);
    s.sheet("coins", 7).unwrap().set("n", Some(json!(1))).unwrap();
    // it turns up after all, and goes straight back untouched
    let open = k.opened.back().unwrap().clone();
    k.out.clear();
    k.turn(&mut s, &[ada(7)], 31.0, vec![said(&open, "ok", 9, Some(json!({})))], game);
    assert_eq!((k.out[0].act.as_str(), k.out[0].rev, k.out[0].data.clone()), ("close", 9, None));
}

#[test]
fn nobody_overwrites_what_moved_on_and_signed_out_players_know() {
    let (mut k, mut s) = (official(), wanted());
    k.turn(&mut s, &[ada(7)], 0.0, vec![], game);
    let open = k.out.remove(0);
    k.turn(&mut s, &[ada(7)], 0.1, vec![said(&open, "ok", 1, Some(json!({})))], game);
    s.settled("coins");
    let say = k.turn(&mut s, &[ada(7)], 0.2, vec![said(&open, "lost", 1, None)], game);
    assert_eq!((say.len(), s.sheet("coins", 7).unwrap().at), (1, At::Nowhere));
    s.sheet("coins", 7).unwrap().set("n", Some(json!(1))).unwrap();
    k.turn(&mut s, &[ada(7)], 60.0, vec![], game);
    k.turn(&mut s, &[], 61.0, vec![], game);
    assert!(k.out.is_empty(), "{:?}", k.out);

    let guest = Who { handle: None, ..ada(9) };
    let say = k.turn(&mut s, std::slice::from_ref(&guest), 62.0, vec![], game);
    assert!(say.len() == 1 && k.out.is_empty());
    assert_eq!(s.settled("coins"), vec![(9, false)]);

    // back before their first connection is gone: one of them at a time
    let (mut k, mut s) = (official(), wanted());
    k.turn(&mut s, &[ada(7), ada(8)], 0.0, vec![], game);
    assert_eq!(k.out.len(), 1);
    let first = k.out.remove(0);
    let left = if s.sheets.len() == 2 && k.books.iter().any(|(key, b)| key.1 == 7 && b.tag == first.tag) { 8 } else { 7 };
    k.turn(&mut s, &[ada(left)], 1.0, vec![], game);
    assert_eq!(k.out.iter().filter(|a| a.act == "open").count(), 1);
}

#[test]
fn a_player_keeps_at_most_so_much() {
    let mut s = Sheet::new();
    s.at = At::Here;
    s.set("a", Some(json!("x".repeat(60_000)))).unwrap();
    assert!(s.set("b", Some(json!("x".repeat(10_000)))).is_err());
    assert_eq!(s.used(), s.json().to_string().len() + 1);
    s.set("a", None).unwrap();
    s.set("b", Some(json!("x".repeat(10_000)))).unwrap();
    assert!(s.json().to_string().len() <= s.used());
}

#[test]
fn the_desk_sends_in_order_until_the_market_answers() {
    let file = std::env::temp_dir().join(format!("potluck-desk-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let up = Arc::new(Mutex::new((false, Vec::<Ask>::new())));
    let post = {
        let up = up.clone();
        move |asks: &[Ask]| {
            let mut u = up.lock().unwrap();
            if !u.0 {
                return Err(Refused::Later("no market".into()));
            }
            if asks.iter().any(|a| a.game == "bad") {
                return Err(Refused::No("no".into()));
            }
            u.1.extend(asks.iter().cloned());
            Ok(asks.iter().map(|a| said(a, "ok", a.rev, None)).collect())
        }
    };
    let ask = |act: &str, tag: u64, n: i64| Ask { act: act.into(), game: "code:A".into(), handle: "ada".into(), place: "w".into(), tag, rev: 1, data: (n > 0).then(|| json!({ "n": n })), ..default() };
    let desk = Desk::new(file.clone(), post.clone());
    desk.send(vec![ask("keep", 1, 1)]);
    desk.send(vec![ask("keep", 1, 2), ask("close", 1, 0), Ask { game: "bad".into(), ..ask("close", 5, 3) }]);
    desk.drain(Duration::from_millis(300));
    let waiting: Vec<Ask> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let one: Vec<&Ask> = waiting.iter().filter(|a| a.tag == 1).collect();
    assert!(one.len() == 1 && one[0].act == "close" && one[0].data == Some(json!({ "n": 2 })), "the last word on it: {waiting:?}");
    drop(desk);
    // the server starts again, and the market's back
    up.lock().unwrap().0 = true;
    let desk = Desk::new(file.clone(), post);
    desk.drain(Duration::from_secs(20));
    let sent = up.lock().unwrap().1.clone();
    assert!(sent.iter().any(|a| a.tag == 1 && a.act == "close" && a.data == Some(json!({ "n": 2 }))), "{sent:?}");
    assert!(desk.answers().iter().any(|a| a.tag == 5 && a.state == "lost"), "one refused doesn't hold up the rest");
    assert!(!file.exists(), "nothing waits");
}

#[test]
fn a_games_own_tests_can_leave_and_come_back_with_their_progress() {
    const TOML: &str = "name = \"Coins\"\nby = \"Ada\"\nkind = \"game\"\nmain = \"main.luau\"\n";
    const MAIN: &str = r##"
local saves = require("@potluck/saves@0.2")
local world = require("@potluck/world")
local early = 0
world.on("player_joined", function(player)
	assert(not pcall(saves.get, player, "coins"), "not before it's ready")
	assert(saves.kind(player) == nil)
	early += 1
end)
saves.ready(function(player, kept)
	assert(early > 0)
	saves.set(player, "coins", (saves.get(player, "coins") or 0) + 1)
	saves.set(player, "kept", kept)
end)
world.on("player_left", function(player)
	saves.set(player, "left", true)
end)
"##;
    const TEST: &str = r##"
local test = require("@potluck/test@0.19")
local saves = require("@potluck/saves")
test.case("progress follows a player", function()
	local p = test.player("Ada", { saved = { coins = 5 } })
	test.wait(0.3)
	test.same(saves.get(p, "coins"), 6)
	test.same(saves.kind(p), "here")
	test.same(saves.away(p), nil)
	test.leave(p)
	test.wait(0.3)
	test.same(test.saved(p).left, true)
	local again = test.player("Ada", { away = 5400 })
	test.check(again.id ~= p.id)
	test.wait(0.3)
	test.same(test.saved(again).coins, 7)
	test.same(saves.away(again), 5400)
	test.check(saves.used(again) > 10 and #saves.keys(again) == 3)
end)
test.case("and one nothing's kept for still plays", function()
	local p = test.player("Bo", { saved = false })
	test.wait(0.3)
	test.same(saves.get(p, "coins"), 1)
	test.same(saves.get(p, "kept"), false)
	test.same(saves.kind(p), "nowhere")
	test.same(test.saved(p).coins, nil)
end)
"##;
    use crate::creations::{Creation, Origin};
    let files = [("potluck.toml", TOML), ("main.luau", MAIN), ("test.luau", TEST)].map(|(n, t)| (n.to_string(), t.to_string())).into();
    let c = Creation { id: "coins".into(), manifest: toml::from_str(TOML).unwrap(), files, dir: None, origin: Origin::Mine, stamp: 0, knobs: BTreeMap::new(), code: None, all_ages: false };
    let r = crate::testing::run(&c, &crate::tests::world());
    assert!(r.passed(), "{}", r.text());
}

#[test]
fn a_host_keeps_files_of_its_own() {
    let game = |id: &str| Some((format!("mine:{id}-{}", std::process::id()), 1));
    let (mut k, mut s) = (Keeper::default(), wanted());
    let bo = Who { pid: 3, name: "Bo/..".into(), handle: None, own: false };
    for coins in [1, 2] {
        k.turn(&mut s, std::slice::from_ref(&bo), 0.0, vec![], game);
        s.settled("coins");
        let sheet = s.sheet("coins", 3).unwrap();
        assert_eq!((sheet.at, sheet.get("n").cloned()), (At::Here, (coins > 1).then(|| json!(1))));
        sheet.set("n", Some(json!(coins))).unwrap();
        k.turn(&mut s, &[], 1.0, vec![], game);
    }
    let dir = folder(&game("coins").unwrap().0);
    assert!(dir.join("~~bo___.json").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_makers_helper_starts_a_player_over_only_on_this_computer() {
    let mut s = wanted();
    let names = [(7, "Ada".to_string()), (8, "Bo".to_string())].into();
    let mut open = |s: &mut Saves, pid, at| {
        let mut sheet = Sheet::new();
        sheet.fill(json!({ "coins": 3 }), at);
        sheet.told = true;
        s.sheets.insert(("coins".into(), pid), sheet);
    };
    open(&mut s, 7, At::Here);
    open(&mut s, 8, At::Official);
    assert_eq!(s.look("coins", &names, None, false).unwrap().len(), 2);
    assert!(s.look("other", &names, None, false).is_err() && s.look("coins", &names, Some("Cy"), false).is_err());
    assert_eq!(s.look("coins", &names, Some("ada"), true).unwrap(), vec![("Ada".into(), 2, json!({}))]);
    assert_eq!(s.settled("coins"), vec![(7, true)], "and the creation hears of them as new");
    assert!(s.look("coins", &names, Some("Bo"), true).is_err(), "never what's with an account");
    assert_eq!(s.sheets[&("coins".into(), 8)].used(), 12);
}

#[test]
fn what_a_creation_keeps_as_a_player_leaves_still_counts() {
    let (mut k, mut s) = (official(), wanted());
    k.turn(&mut s, &[ada(7)], 0.0, vec![], game);
    let open = k.out.remove(0);
    k.turn(&mut s, &[ada(7)], 0.1, vec![said(&open, "ok", 1, Some(json!({})))], game);
    s.settled("coins");
    // gone, but the creation's tick hasn't come round to say so
    k.leaving = [7].into();
    k.turn(&mut s, &[], 0.2, vec![], game);
    s.sheet("coins", 7).unwrap().set("last", Some(json!(true))).unwrap();
    k.leaving.clear();
    k.turn(&mut s, &[], 0.3, vec![], game);
    assert!(k.out.iter().any(|a| a.act == "close" && a.data == Some(json!({ "last": true }))), "{:?}", k.out);
}
