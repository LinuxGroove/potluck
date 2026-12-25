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
        word("msg").or(&["w"]).about("only they see them").then(arg("NAME", Kind::Player).then(arg("words", Kind::Text).runs("msg"))),
        word("give").needs(Gate::World).cheat().about("gives things").then(arg("NAME", Kind::Players).then(arg("ITEM", Kind::Item).runs("give").then(arg("N", COUNT).runs("give")))),
        word("tp").then(arg("X Y Z", Kind::Spot).runs("spot")).then(arg("X Z", Kind::Column).runs("column")).then(arg("NAME", Kind::Player).runs("to").then(arg("OTHER", Kind::Player).needs(Gate::World).runs("send"))),
        word("fly").about("fly, or land").runs("fly").then(arg("on|off", ON).runs("fly")).then(arg("NAME", Kind::Player).shown_to(Gate::World).runs("let").then(arg("on|off", ON).runs("let"))),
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
    let bits = ["/", "give", "tp", "fly", "msg", "Ken", "Ken V", "Bo", "stone", "\"", "\"Ken V\"", "é", "~", "~1", "-3", "1e9", "on", " ", "  ", "\u{3000}", "🙂", "999", "NaN"];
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
    assert_eq!(list.iter().map(|l| l.name).collect::<Vec<_>>(), ["msg", "give", "tp", "fly"]);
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
    assert_eq!(offers("/give @a[distance=..5,s", true), ["@a[distance=..5,sort="]);
    assert_eq!(offers("/give @a[gamemode=c", true), ["@a[gamemode=creative"]);
}
