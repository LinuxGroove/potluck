use super::*;

struct Town {
    op: bool,
    cheats: bool,
    all: bool,
    names: Vec<&'static str>,
}

impl Env for Town {
    fn may(&self, gate: Gate) -> bool {
        gate == Gate::Everyone || self.op
    }
    fn cheats(&self) -> bool {
        self.cheats
    }
    fn players(&self) -> Vec<String> {
        self.names.iter().map(|n| n.to_string()).collect()
    }
    fn knows_everyone(&self) -> bool {
        self.all
    }
    fn is_block(&self, name: &str) -> bool {
        self.is_item(name) && name != "iron pickaxe"
    }
    fn is_item(&self, name: &str) -> bool {
        ["stone", "stone bricks", "iron pickaxe"].contains(&name.to_lowercase().as_str())
    }
    fn items(&self, typed: &str) -> Vec<String> {
        ["Stone", "Stone bricks", "Iron pickaxe"].iter().filter(|i| i.to_lowercase().starts_with(&typed.to_lowercase())).map(|i| i.to_string()).collect()
    }
}

fn town(op: bool) -> Town {
    Town { op, cheats: true, all: true, names: vec!["Ken", "Ken V", "Ken Stone", "Bo", "bo"] }
}

const COUNT: Kind = Kind::Whole { min: 1, max: 999, offer: &["1", "64"] };
const ON: Kind = Kind::Choice(&[("on", &["true"]), ("off", &["false"])]);

fn tree() -> Tree<&'static str> {
    Tree::new([
        word("msg").or(&["w"]).about("only they see them").then(arg("NAME", Kind::Player).then(arg("words", Kind::Text).runs("msg"))).alone(),
        word("give").needs(Gate::World).cheat().about("gives things").then(arg("NAME", Kind::Players).then(arg("ITEM", Kind::Item).runs("give").then(arg("N", COUNT).runs("give")))),
        word("tp").then(arg("X Y Z", Kind::Spot).runs("spot")).then(arg("X Z", Kind::Column).runs("column")).then(arg("NAME", Kind::Player).runs("to").then(arg("OTHER", Kind::Player).needs(Gate::World).runs("send"))),
        word("fly").about("fly, or land").runs("fly").then(arg("on|off", ON).runs("fly")).then(arg("NAME", Kind::Player).shown_to(Gate::World).runs("let").then(arg("on|off", ON).runs("let"))),
        word("do")
            .needs(Gate::World)
            .about("step by step")
            .typed("/do as NAME run COMMAND")
            .then(word("as").then(arg("NAME", Kind::Players).steps("as").then(arg("on|off", ON).steps("as"))))
            .then(word("at").then(arg("X Y Z", Kind::Spot).steps("at")))
            .then(word("if").then(arg("X Y Z", Kind::Spot).then(arg("BLOCK", Kind::Block).steps("if").runs("if"))))
            .then(word("run").before_any()),
    ])
}

fn fails(line: &str, env: &Town) -> Failure {
    tree().read(line, env).unwrap().unwrap_err()
}

#[test]
fn a_line_is_read_word_by_word_with_names_of_many_words() {
    let (t, e) = (tree(), town(true));
    let ok = |l: &str| t.read(l, &e).unwrap().unwrap();
    assert!(t.read("hello / there", &e).is_none());
    let r = ok("/give ken v stone bricks 5");
    assert_eq!((r.run, r.args.text("NAME"), r.args.text("ITEM"), r.args.whole("N"), r.gated), ("give", "Ken V".into(), "stone bricks".into(), Some(5), true));
    // the longest name is Ken Stone, but then there'd be nothing to give
    assert_eq!(ok("/give Ken Stone").args.text("NAME"), "Ken");
    assert_eq!(ok("/give \"Ken Stone\" iron_pickaxe").args.text("ITEM"), "iron pickaxe");
    assert_eq!(ok("/W Ken  hi  there ").args.text("words"), "hi  there");
    assert_eq!(ok("/w Ken hi").name, "msg");
    assert_eq!(ok("/tp ~ ~2 -3").args.spot("X Y Z"), Some((Coord::On(0.0), Some(Coord::On(2.0)), Coord::At(-3.0))));
    assert_eq!(ok("/tp 1 2").run, "column");
    assert_eq!(ok("/tp Ken V Ken").run, "send");
    assert_eq!(ok("/fly ON").args.choice("on|off"), Some("on"));
    assert_eq!(ok("/fly ken false").args.choice("on|off"), Some("off"));
}

#[test]
fn a_failure_says_where_and_what_was_expected() {
    let e = town(true);
    let f = fails("/give Ken iron_pickaxe lots", &e);
    assert_eq!((f.at.clone(), f.why.clone(), f.node.clone()), (23..27, Why::Wrong, vec!["give", "NAME", "ITEM"]));
    assert_eq!(f.to_string(), "N: expected a whole number from 1 to 999, got \"lots\". /give NAME ITEM [N]");
    assert!(f.marked("/give Ken iron_pickaxe lots").contains("\n                       ^^^^ N: expected"));
    assert_eq!(fails("/give Kenny stone", &e).to_string(), "Nobody called Kenny is here.");
    assert_eq!(fails("/give Bo stone", &e).why, Why::Several(2, "Bo".into()));
    assert_eq!(fails("/give Ken gold", &e).to_string(), "There's no gold to give.");
    assert_eq!(fails("/give Ken", &e).why, Why::Short);
    assert_eq!(fails("/tp 1 2 3 4", &e).why, Why::TooMuch);
    assert_eq!(fails("/nope", &e).to_string(), "There's no /nope. /help lists the commands.");
    assert!(fails("/", &e).to_string().contains("after the slash"));
}

#[test]
fn what_isnt_yours_is_neither_run_nor_offered() {
    let (t, e) = (tree(), town(false));
    assert_eq!(fails("/give Ken stone", &e).why, Why::NotAllowed(Gate::World));
    assert_eq!(fails("/tp Ken Ken", &e).why, Why::NotAllowed(Gate::World));
    // nor does it say who isn't here
    assert_eq!(fails("/tp Ken Nobody", &e).why, Why::NotAllowed(Gate::World));
    assert_eq!(candidates(&t, "/", &e).1, ["/fly", "/msg", "/tp"]);
    assert!(candidates(&t, "/give ", &e).1.is_empty());
    assert_eq!(candidates(&t, "/fly ", &e).1, ["on", "off"]);
    assert_eq!(t.help(&e).iter().map(|h| h.how.as_str()).collect::<Vec<_>>(), ["/msg NAME words", "/fly [on|off]"]);
    let no = Town { cheats: false, ..town(true) };
    assert_eq!(fails("/give Ken stone", &no).why, Why::NoCheats);
}

#[test]
fn a_guests_game_takes_names_it_doesnt_know() {
    let (t, e) = (tree(), Town { all: false, ..town(false) });
    let ok = |l: &str| t.read(l, &e).unwrap().unwrap();
    assert_eq!(ok("/tp Mary Jane").args.text("NAME"), "Mary Jane");
    assert_eq!(ok("/tp 7").args.text("NAME"), "7");
    assert_eq!(ok("/msg Zed hi").args.text("words"), "hi");
    assert_eq!(fails("/tp 1 2 3 4", &e).why, Why::TooMuch);
}

#[test]
fn tab_finishes_offers_or_says_nothing() {
    let (t, e) = (tree(), town(true));
    assert_eq!(tab(&t, "/gi", &e), Tab::Text("/give ".into()));
    assert_eq!(tab(&t, "/give ", &e), Tab::Pick);
    assert_eq!(tab(&t, "/give Ken i", &e), Tab::Text("/give Ken Iron pickaxe ".into()));
    assert_eq!(candidates(&t, "/give Ken stone br", &e), (10, vec!["Stone bricks".into()]));
    assert_eq!(candidates(&t, "/give Ken V stone ", &e), (18, vec!["1".into(), "64".into()]));
    assert_eq!(candidates(&t, "/msg Ken V ", &e).1, Vec::<String>::new());
    assert_eq!(picked(&t, "/give k", &e, "Ken V"), "/give Ken V ");
}

/// Whatever is typed, reading it neither stops the game nor runs long, a
/// failure points inside the line, and each thing offered can be typed.
#[test]
fn any_line_at_all_is_safe_to_read() {
    let t = tree();
    let bits = ["/", "give", "do", "as", "at", "if", "run", "^", "^1", "@a", "tp", "fly", "msg", "Ken", "Ken V", "Bo", "stone", "\"", "\"Ken V\"", "é", "~", "~1", "-3", "1e9", "on", " ", "  ", "\u{3000}", "🙂", "999", "NaN"];
    let mut n = 7u64;
    for i in 0..20_000 {
        let e = Town { all: i % 3 != 0, cheats: i % 7 != 0, ..town(i % 2 == 0) };
        let mut line = String::from("/");
        for _ in 0..(i % 8) {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            line.push_str(bits[(n >> 33) as usize % bits.len()]);
            if n >> 40 & 1 == 0 {
                line.push(' ');
            }
        }
        if let Some(Err(f)) = t.read(&line, &e) {
            assert!(f.at.end <= line.len() && !f.to_string().is_empty() && !f.marked(&line).is_empty(), "{line:?}");
        }
        let (start, offers) = candidates(&t, &line, &e);
        assert!(line.is_char_boundary(start), "{line:?}");
        for o in offers {
            let l = picked(&t, &line, &e, &o);
            if let Some(Err(f)) = t.read(&l, &e) {
                // what was offered is never itself the part that's wrong
                assert!(f.at.start >= start + o.len() || matches!(f.why, Why::Several(..) | Why::NoCheats) || f.at.start < start, "{l:?}: {f}");
            }
        }
    }
}

#[test]
fn filters_come_in_any_order_and_tab_offers_the_ones_left() {
    let t = Tree::new([word("log").runs("all").then(arg("FILTERS", Kind::Filters(&[("by", true), ("since", true), ("failed", false)])).runs("some"))]);
    let e = town(true);
    let read = |l: &str| t.read(l, &e).unwrap();
    let r = read("/log since=2h failed by=\"Ken Stone\"").unwrap();
    assert_eq!((r.args.filter("FILTERS", "by"), r.args.filter("FILTERS", "since"), r.args.filter("FILTERS", "failed")), (Some("Ken Stone"), Some("2h"), Some("")));
    assert_eq!(read("/log").unwrap().run, "all");
    for wrong in ["/log by=", "/log by", "/log failed=yes", "/log by=Ken by=Bo", "/log who=Ken"] {
        assert_eq!(read(wrong).unwrap_err().why, Why::Wrong, "{wrong}");
    }
    assert_eq!(candidates(&t, "/log ", &e).1, ["by=", "since=", "failed"]);
    assert_eq!(tab(&t, "/log by=Ken s", &e), Tab::Text("/log by=Ken since=".into()));
    assert_eq!(candidates(&t, "/log failed ", &e).1, ["by=", "since="]);
}

#[test]
fn a_failure_says_which_command_and_whether_it_was_for_everyone() {
    let gated = |l: &str, op: bool| {
        let f = fails(l, &town(op));
        (f.name, f.gated)
    };
    assert_eq!(gated("/give Ken stone 5000", true), (Some("give"), true));
    assert_eq!(gated("/give Ken stone", false), (Some("give"), true), "refused");
    assert_eq!(gated("/tp Ken Bob", false).0, Some("tp"));
    assert_eq!(gated("/fly sideways", true), (Some("fly"), true));
    assert_eq!(gated("/msg Nobody hi", true), (Some("msg"), false));
    assert_eq!(gated("/nonsense", true), (None, false));
}

#[test]
fn the_list_has_every_command_whoever_its_for() {
    let list = tree().list();
    assert_eq!(list.iter().map(|l| l.name).collect::<Vec<_>>(), ["msg", "give", "tp", "fly", "do"]);
    assert_eq!((list[0].also, list[0].gated, list[0].cheat), (&["w"][..], false, false));
    assert!(list[1].gated && list[1].cheat && list[1].lines[0].how == "/give NAME ITEM [N]");
    // with nothing said about it, it's still there with how to type it
    assert!(list[2].lines[0].how.contains("/tp X Z") && list[2].lines[0].what.is_empty(), "{:?}", list[2]);
}

#[test]
fn a_selector_is_read_with_its_filters_and_only_for_ops() {
    let (t, e) = (tree(), town(true));
    let read = |l: &str| t.read(l, &e).unwrap();
    let s = |l: &str| read(l).unwrap().args.selector().unwrap().1.clone();
    assert_eq!(s("/give @a stone").base, Base::All);
    let near = s("/give @a[distance=..10, name=!\"Ken, V]\",gamemode=Survival,level=3..,limit=2,sort=nearest,x=5,dy=4] stone bricks 5");
    assert_eq!((near.distance, near.level, near.limit, near.sort), (Some(Range { from: f32::NEG_INFINITY, to: 10.0 }), Some(Range { from: 3.0, to: f32::INFINITY }), Some(2), Sort::Nearest));
    assert_eq!((near.name[0].not, near.name[0].what.as_str(), near.mode[0].what.as_str(), near.at[0], near.size[1]), (true, "Ken, V]", "survival", Some(5.0), Some(4.0)));
    assert!(near.needs_place() && !s("/give @a stone").needs_place() && s("/give @p stone").needs_place() && !s("/give @p[x=1,y=2,z=3] stone").needs_place());
    // one player where one is wanted
    assert!(read("/tp @p").is_ok() && read("/tp @a[limit=1]").is_ok() && read("/tp @s Ken").is_ok());
    assert!(read("/tp @a").unwrap_err().to_string().contains("one player"));
    for wrong in ["@", "@x", "@a[", "@a[distance]", "@a[distance=10..5]", "@a[distance=..-1]", "@a[limit=0]", "@a[what=1]", "@a[x=1,x=2]", "@a[,]", "@a[level=x]", "@a]", "@a[]x", "@a[name=]", "@a[sort=up]", "@a[gamemode=god]", "@a[x=nan]"] {
        assert!(matches!(read(&format!("/give {wrong} stone")).unwrap_err().why, Why::Selector(_)), "{wrong}");
    }
    // anyone else hears that it's for ops, in commands of their own too
    assert_eq!(t.read("/msg @p hi", &town(false)).unwrap().unwrap_err().why, Why::NotAllowed(Gate::World));
    assert!(read("/msg @p hi").unwrap().gated && !read("/msg Ken hi").unwrap().gated);
    // Tab
    let offers = |l: &str, op: bool| candidates(&t, l, &town(op)).1;
    assert_eq!(offers("/give @", true), ["@a", "@p", "@r", "@s"]);
    assert!(offers("/give @", false).is_empty() && offers("/msg @", false).is_empty());
    assert_eq!(tab(&t, "/give @a[di", &e), Tab::Text("/give @a[distance=".into()));
    assert_eq!(tab(&t, "/give @a[gamemode=su", &e), Tab::Text("/give @a[gamemode=survival".into()));
    assert_eq!(offers("/give @a[distance=..5,s", true), ["@a[distance=..5,scores=", "@a[distance=..5,sort="]);
    assert_eq!(offers("/give @a[gamemode=c", true), ["@a[gamemode=creative"]);
}

#[test]
fn a_line_goes_step_by_step_to_a_whole_command() {
    let (t, e) = (tree(), town(true));
    let read = |l: &str| t.read(l, &e).unwrap();
    let steps = |r: &Read<&'static str>| r.steps.iter().map(|(s, _)| *s).collect::<Vec<_>>();
    let r = read("/do as Ken Stone at 1 2 3 as @a if ~ ~-1 ~ stone bricks run /give Bob stone 5");
    assert_eq!(r.unwrap_err().to_string(), "Nobody called Bob is here.");
    let r = read("/do as Ken Stone at 1 2 3 as @a if ~ ~-1 ~ stone bricks run give @a stone 5").unwrap();
    assert_eq!((steps(&r), r.run, r.name, r.gated), (vec!["as", "at", "as", "if"], "give", "do", true));
    // each step has its own arguments, and so has the command
    assert_eq!((r.steps[0].1.text("NAME"), r.steps[3].1.text("BLOCK"), r.args.whole("N")), ("Ken Stone".into(), "stone bricks".into(), Some(5)));
    assert!(matches!(r.steps[2].1.who("NAME"), Some(Value::Select(_))) && r.args.text("BLOCK").is_empty());
    // a step may say more of itself before the next one
    let r = read("/do as Ken off at 1 2 3 run fly").unwrap();
    assert_eq!((steps(&r), r.steps[0].1.choice("on|off"), r.steps[0].1.text("NAME")), (vec!["as", "at"], Some("off"), "Ken".into()));
    let how = t.list().pop().unwrap().lines;
    assert!(how[0].how == "/do as NAME run COMMAND", "{how:?}");
    // a test may end it, and one inside another is the same again
    let r = read("/do as Ken if 1 2 3 stone").unwrap();
    assert_eq!((steps(&r), r.run), (vec!["as"], "if"));
    assert_eq!(steps(&read("/do as Ken run do at 1 2 3 run fly").unwrap()), ["as", "at"]);
    // what's wrong says where, and how that command is typed
    let why = |l: &str| read(l).unwrap_err();
    assert_eq!(why("/do as Ken").why, Why::Short);
    assert!(why("/do as Ken").to_string().contains("expected on, off, as, at, if or run"), "{}", why("/do as Ken"));
    assert_eq!(why("/do as Ken run").to_string(), "COMMAND: expected a command. /do as NAME run COMMAND");
    assert_eq!(why("/do as Ken run nope").to_string(), "There's no /nope. /help lists the commands.");
    assert!(why("/do as Ken run give Ken V stone lots").to_string().ends_with("/give NAME ITEM [N]"));
    assert_eq!(why("/do if 1 2 3 gold run fly").to_string(), "There's no block called gold.");
    let f = why("/do as Ken run msg Bo a secret");
    assert_eq!((f.why.clone(), f.at.start), (Why::Alone("msg"), 15));
    // it lends nobody anything
    assert_eq!(t.read("/do run fly", &town(false)).unwrap().unwrap_err().why, Why::NotAllowed(Gate::World));
    assert_eq!(t.read("/do run give Ken stone", &Town { cheats: false, ..town(true) }).unwrap().unwrap_err().why, Why::NoCheats);
    // ^ is three together
    assert!(read("/tp ^ ^1 ^-5").is_ok());
    assert!(read("/tp ^ ~ ~").is_err() && read("/tp ^ ^").is_err());
    // Tab
    let offers = |l: &str| candidates(&t, l, &e).1;
    assert_eq!(offers("/do as Ken "), ["on", "off", "as", "at", "if", "run"]);
    assert_eq!(offers("/do as Ken run "), ["give", "tp", "fly", "do"]);
    assert_eq!(offers("/do as Ken run give Ken i"), ["Iron pickaxe"]);
    assert_eq!(t.help(&e).last().unwrap().how, "/do as NAME run COMMAND");
}

#[test]
fn creatures_are_found_only_where_they_may_be() {
    struct Farm;
    impl Env for Farm {
        fn may(&self, _: Gate) -> bool {
            true
        }
        fn players(&self) -> Vec<String> {
            vec!["Ken".into()]
        }
        fn is_item(&self, _: &str) -> bool {
            false
        }
        fn items(&self, _: &str) -> Vec<String> {
            vec![]
        }
        fn is_creature(&self, name: &str) -> bool {
            ["woolly", "bramble boar"].contains(&name)
        }
        fn creatures(&self) -> Vec<String> {
            vec!["bramble_boar".into(), "woolly".into()]
        }
    }
    let t = Tree::new([
        word::<u8>("kill").then(arg("WHO", Kind::Entities).runs(1)),
        word("heal").then(arg("WHO", Kind::Players).runs(2)),
        word("summon").then(arg("WHAT", Kind::Creature).runs(3).then(arg("X Y Z", Kind::Spot).runs(4))),
    ]);
    let read = |l: &str| t.read(l, &Farm).unwrap().map(|r| (r.run, r.args)).map_err(|f| f.to_string());
    let s = read("/kill @e[type=Bramble_Boar,type=!player]").unwrap().1.selector().unwrap().1.clone();
    assert_eq!(s.kind, [Is { not: false, what: "bramble boar".into() }, Is { not: true, what: PLAYER.into() }]);
    assert!(read("/kill @n").unwrap().1.selector().unwrap().1.one());
    assert!(read("/kill Ken").is_ok() && read("/heal @e[type=player]").is_ok());
    for l in ["/heal @e", "/heal @n", "/heal @e[type=!player]", "/heal @e[type=woolly]", "/heal @e[type=player,type=woolly]"] {
        assert!(read(l).unwrap_err().contains("finds creatures too"), "{l}");
    }
    for (l, run) in [("/summon bramble_boar", 3), ("/summon Bramble boar", 3), ("/summon \"Bramble boar\" 1 2 3", 4), ("/summon bramble boar ~ ~ ~", 4)] {
        let (r, a) = read(l).unwrap();
        assert_eq!((r, a.text("WHAT").as_str()), (run, "bramble boar"), "{l}");
    }
    assert!(read("/summon dragon").unwrap_err().contains("no creature called dragon"));
    let offers = |l: &str| candidates(&t, l, &Farm).1;
    assert_eq!(offers("/summon Bramble b"), ["bramble_boar"]);
    assert_eq!(offers("/kill @"), ["@a", "@p", "@r", "@s", "@e", "@n"]);
    assert_eq!(offers("/heal @"), ["@a", "@p", "@r", "@s"]);
    assert_eq!(offers("/kill @e[type=w"), ["@e[type=woolly"]);
}

#[test]
fn scores_tags_and_teams_are_read() {
    let t = Tree::new([
        word::<u8>("hold").then(arg("WHO", Kind::Holders).runs(1)),
        word("get").then(arg("WHO", Kind::Holder).then(arg("WHAT", Kind::Label("an objective")).runs(2).then(arg("RANGE", Kind::Range).runs(3)))),
    ]);
    let e = town(true);
    let read = |l: &str| t.read(l, &e).unwrap().map(|r| r.args).map_err(|f| f.to_string());
    assert_eq!(read("/hold #round").unwrap().text("WHO"), "#round");
    assert!(read("/hold Ken").is_ok() && read("/hold @e").is_ok() && read("/get @s kills").is_ok());
    assert!(read("/hold #").is_err() && read("/hold #a,b").is_err());
    assert!(read("/get @a kills").unwrap_err().contains("only one"));
    assert!(read("/get Ken kills!").unwrap_err().contains("the name of an objective"));
    assert!(read(&format!("/get Ken {}", "k".repeat(33))).is_err());
    for (l, from, to) in [("5", 5, 5), ("..-3", i64::MIN, -3), ("3..", 3, i64::MAX), ("-1..5", -1, 5)] {
        assert_eq!(read(&format!("/get Ken kills {l}")).unwrap().range("RANGE"), Some(Whole { from, to }), "{l}");
    }
    assert!(read("/get Ken kills 5..1").is_err() && read("/get Ken kills ..").is_err());
    let s = read("/hold @a[scores={kills=5..,deaths=..2},tag=it,tag=!out,team=!,limit=2]").unwrap().selector().unwrap().1.clone();
    assert_eq!(s.scores, [("kills".to_string(), Whole { from: 5, to: i64::MAX }), ("deaths".to_string(), Whole { from: i64::MIN, to: 2 })]);
    assert_eq!((s.tag.len(), s.tag[1].not, s.team[0].what.as_str(), s.limit), (2, true, "", Some(2)));
    for l in ["scores=5", "scores={kills}", "scores={}", "scores={kills=x}", "scores={kills=1", "tag=a b"] {
        assert!(read(&format!("/hold @a[{l}]")).is_err(), "{l}");
    }
}

#[test]
fn paths_into_data_are_read_and_written() {
    use crate::path::{Into, is_storage, read, write};
    let k = |s: &str| Into::Key(s.into());
    assert_eq!(read("team.red[0][-1].name"), Some(vec![k("team"), k("red"), Into::At(0), Into::At(-1), k("name")]));
    for p in ["a", "a.b", "a[0].b", "a[-2][3]", ""] {
        assert_eq!(write(&read(p).unwrap()), p);
    }
    for p in [".", "a.", ".a", "a..b", "[0]", "a[", "a[x]", "a[0]b", "a b", "a/b", &"a.".repeat(17)[..33]] {
        assert_eq!(read(p), None, "{p}");
    }
    assert!(is_storage("quest") && is_storage("my-quest:doors") && !is_storage(":a") && !is_storage("a:b:c") && !is_storage(""));
}
