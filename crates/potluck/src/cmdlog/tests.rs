use super::*;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("potluck-log-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn sent<'a>(who: &str, line: &'a str, gated: bool, to: &[&str]) -> Sent<'a> {
    let name = line.trim_start_matches('/').split(' ').next();
    Sent { by: Person::new(who, None), via: "chat", command: name, gated, line, pos: Some(Vec3::new(10.0, 20.0, 30.0)), to: to.iter().map(|n| Person::new(n, None)).collect() }
}

fn ok() -> Went {
    Went { ok: true, count: 5, why: None, ran: None }
}

fn text(world: &Path) -> String {
    days(&world.join(FOLDER)).iter().map(|(_, p)| read_day(p).unwrap()).collect()
}

fn look(log: &CommandLog, f: Find) -> Vec<String> {
    log.look(f.look(Some(Vec3::ZERO)).unwrap()).recv().unwrap().lines().into_iter().map(|(a, b)| format!("{a}: {b}")).collect()
}

#[test]
fn a_gated_command_keeps_everything_and_a_public_one_no_line_or_place() {
    let w = folder("kept");
    let log = CommandLog::server(w.clone());
    let id = log.start(&sent("Drew", "/give Kaden Stone 5 #1", true, &["Kaden"])).unwrap();
    // written before it runs
    assert!(text(&w).contains("\"started\"") && !text(&w).contains("\"done\""));
    assert!(look(&log, Find::default())[0].contains("never finished"));
    log.finish(id, ok());
    log.whole(&sent("Kaden", "/msg Drew the treasure is by the lake", false, &["Drew"]), ok()).unwrap();
    log.whole(&Sent { command: None, ..sent("Kaden", "/my secret", false, &[]) }, Went { ok: false, count: 0, why: Some("There's no /my".into()), ran: None }).unwrap();
    let t = text(&w);
    // names are numbers, and what's private isn't there
    for never in ["Drew", "Kaden", "treasure", "secret", "/my"] {
        assert!(!t.contains(never), "{never} in {t}");
    }
    let public = t.lines().find(|l| l.contains("\"msg\"")).unwrap();
    assert!(!public.contains("pos") && !public.contains("line") && public.contains("\"to\":["), "{public}");
    let all = look(&log, Find::default());
    assert_eq!(all.len(), 3);
    assert!(all[0].starts_with("#1 Drew: /give Kaden Stone 5 #1"), "{all:?}");
    assert!(all[1].contains("/msg Drew") && all[2].contains("not a command"), "{all:?}");
    // looking for some of them
    let find = |f: Find| look(&log, f);
    assert_eq!(find(Find { by: Some("drew".into()), ..Default::default() }).len(), 1);
    assert!(find(Find { failed: true, ..Default::default() })[0].contains("not a command"));
    assert!(find(Find { command: Some("/msg".into()), since: Some("2h".into()), ..Default::default() })[0].contains("/msg"));
    assert_eq!(find(Find { near: Some("50".into()), ..Default::default() }).len(), 1, "only gated ones say where");
    assert!(find(Find { near: Some("5".into()), ..Default::default() })[0].contains("Nothing"));
    let one = find(Find { id: Some("#1".into()), ..Default::default() });
    assert!(one[1].contains("Drew") && one[2].contains("10, 20, 30") && one[3].contains('5'), "{one:?}");
    assert!(Find { since: Some("noon".into()), ..Default::default() }.look(None).is_err());
    assert!(Find { near: Some("5".into()), ..Default::default() }.look(None).is_err(), "the console is nowhere");
    assert_eq!(verify(&w), Ok(t.lines().count()));
    fs::remove_dir_all(w).unwrap();
}

#[test]
fn a_changed_or_missing_line_breaks_the_chain() {
    let w = folder("chain");
    {
        let log = CommandLog::server(w.clone());
        for i in 0..5 {
            let id = log.start(&sent("Drew", &format!("/time set {i}"), true, &[])).unwrap();
            log.finish(id, ok());
        }
    }
    let (_, file) = days(&w.join(FOLDER)).pop().unwrap();
    let good = fs::read_to_string(&file).unwrap();
    assert!(verify(&w).is_ok());
    fs::write(&file, good.replacen("/time set 2", "/time set 9", 1)).unwrap();
    assert!(verify(&w).unwrap_err().contains("doesn't follow"));
    let without: Vec<&str> = good.lines().enumerate().filter(|(i, _)| *i != 4).map(|(_, l)| l).collect();
    fs::write(&file, without.join("\n") + "\n").unwrap();
    assert!(verify(&w).is_err());
    assert_eq!(cli(&w, &[]), 1, "and the terminal says so");
    fs::write(&file, good).unwrap();
    assert_eq!(cli(&w, &["--by=Drew".into()]), 0);
    fs::remove_dir_all(w).unwrap();
}

#[test]
fn stopping_half_way_shows_what_the_world_lost() {
    let w = folder("lost");
    {
        let log = CommandLog::server(w.clone());
        let id = log.start(&sent("Drew", "/time set 1", true, &[])).unwrap();
        log.finish(id, ok());
        saved(&w);
        let id = log.start(&sent("Drew", "/time set 2", true, &[])).unwrap();
        log.finish(id, ok());
        log.start(&sent("Drew", "/time set 3", true, &[])).unwrap();
    }
    // cut off in the middle of a line
    let (_, file) = days(&w.join(FOLDER)).pop().unwrap();
    let mut f = File::options().append(true).open(&file).unwrap();
    f.write_all(b"{\"id\":4,\"at\":17").unwrap();
    let log = CommandLog::server(w.clone());
    log.whole(&sent("Drew", "/help", false, &[]), ok()).unwrap();
    let all = look(&log, Find::default());
    assert!(!all[0].contains("lost") && all[1].contains("lost") && all[2].contains("lost") && all[2].contains("never finished"), "{all:?}");
    assert!(all[3].starts_with("#4 "), "numbers go on: {all:?}");
    assert!(verify(&w).is_ok(), "a line cut short isn't a changed one: {:?}", verify(&w));
    // saving with nothing new writes nothing, and opening again after a save loses nothing
    saved(&w);
    let n = text(&w).lines().count();
    saved(&w);
    assert_eq!(text(&w).lines().count(), n);
    drop(log);
    let log = CommandLog::server(w.clone());
    log.whole(&sent("Drew", "/help", false, &[]), ok()).unwrap();
    assert_eq!(text(&w).matches("\"lost\"").count(), 1);
    fs::remove_dir_all(w).unwrap();
}

#[test]
fn older_days_are_packed_and_the_oldest_let_go() {
    let w = folder("days");
    let d = w.join(FOLDER);
    fs::create_dir(&d).unwrap();
    let today = crate::hosting::now() / 86400;
    let mut prev = String::new();
    for (i, day) in [today - KEEP_DAYS - 1, today - 3, today - 1].into_iter().enumerate() {
        let line = serde_json::to_string(&Entry { id: i as u64 + 1, at: day * 86400, state: "done".into(), by: Some(1), command: Some("home".into()), ok: Some(true), prev: prev.clone(), ..Default::default() }).unwrap();
        fs::write(d.join(format!("{}.jsonl", date(day))), format!("{line}\n")).unwrap();
        prev = hash(&line);
    }
    let log = CommandLog::server(w.clone());
    log.whole(&sent("Drew", "/home", false, &[]), ok()).unwrap();
    let t = std::time::Instant::now();
    while (days(&d).len() != 3 || days(&d).iter().filter(|(_, p)| p.extension().is_some_and(|e| e == "gz")).count() != 2 || fs::read_dir(&d).unwrap().count() != 4) && t.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let left: Vec<String> = days(&d).into_iter().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(left, [format!("{}.jsonl.gz", date(today - 3)), format!("{}.jsonl.gz", date(today - 1)), format!("{}.jsonl", date(today))]);
    assert!(verify(&w).is_ok(), "{:?}", verify(&w));
    assert_eq!(look(&log, Find::default()).len(), 3, "packed days are still looked through");
    for day in [0, 59, 11016, 20812, -1] {
        assert_eq!(day_of(&date(day)), Some(day));
    }
    assert_eq!(date(0), "1970-01-01");
    fs::remove_dir_all(w).unwrap();
}

#[test]
fn a_clock_that_goes_back_never_writes_over_a_packed_day() {
    let w = folder("clock");
    let d = w.join(FOLDER);
    let log = CommandLog::server(w.clone());
    log.whole(&sent("Drew", "/home", false, &[]), ok()).unwrap();
    // the day the clock says has been packed already
    let (_, today) = days(&d).pop().unwrap();
    pack(&today).unwrap();
    let before = text(&w);
    drop(log);
    let log = CommandLog::server(w.clone());
    log.whole(&sent("Drew", "/home", false, &[]), ok()).unwrap();
    assert!(text(&w).starts_with(&before) && text(&w).len() > before.len());
    assert!(!today.exists() && days(&d).len() == 2);
    assert!(verify(&w).is_ok(), "{:?}", verify(&w));
    assert_eq!(look(&log, Find::default()).len(), 2);
    fs::remove_dir_all(w).unwrap();
}

#[test]
fn nothing_gated_starts_while_the_log_cant_be_written() {
    let w = folder("full");
    // a file where the folder goes
    fs::write(w.join(FOLDER), "in the way").unwrap();
    let log = CommandLog::server(w.clone());
    assert!(log.start(&sent("Drew", "/time set 1", true, &[])).is_err());
    fs::remove_file(w.join(FOLDER)).unwrap();
    let id = log.start(&sent("Drew", "/time set 1", true, &[])).expect("and it starts again by itself");
    log.finish(id, ok());
    assert!(look(&log, Find::default())[0].starts_with("#1 Drew"), "{:?}", look(&log, Find::default()));
    fs::remove_dir_all(w).unwrap();
}

/// What a command costs the tick, printed with `--nocapture`.
#[test]
fn writing_a_command_costs_little() {
    let w = folder("cost");
    let log = CommandLog::server(w.clone());
    let t = std::time::Instant::now();
    for _ in 0..1000 {
        let id = log.start(&sent("Drew", "/give Kaden Stone 5", true, &["Kaden"])).unwrap();
        log.finish(id, ok());
    }
    let each = t.elapsed().as_secs_f64() * 1e6 / 1000.0;
    println!("{each:.0} us a gated command, {} bytes", text(&w).len() / 1000);
    assert!(each < 20_000.0, "{each:.0} us");
    fs::remove_dir_all(w).unwrap();
}

/// What commands changed is kept with the log: there when it's opened again,
/// gone for the ones the world lost, and let go after a month.
#[test]
fn what_commands_changed_is_kept_a_month() {
    use crate::commands::undo::Undo;
    let w = folder("undos");
    let ken = Person::new("Ken", None);
    let run = |log: &CommandLog, undid: Vec<u64>| {
        let id = log.start(&sent("Ken", "/fill", true, &[])).unwrap();
        log.keep_undo(id, &ken, &Undo::new(Default::default(), undid.clone(), &Default::default())).unwrap();
        log.finish_undo(id, ok(), undid);
        id
    };
    let log = CommandLog::server(w.clone());
    assert_eq!((run(&log, vec![]), run(&log, vec![]), run(&log, vec![1])), (1, 2, 3));
    let state = |log: &CommandLog| log.undos().iter().map(|u| (u.id, u.is_undo, u.undone)).collect::<Vec<_>>();
    assert_eq!(state(&log), [(3, true, false), (2, false, false), (1, false, true)]);
    assert!(look(&log, Find { id: Some("1".into()), ..Default::default() })[0].contains("undone by #3"));
    saved(&w);
    assert_eq!(run(&log, vec![3]), 4);
    assert_eq!(state(&log), [(4, true, false), (3, true, true), (2, false, false), (1, false, false)]);
    let all = look(&log, Find::default());
    assert!(all.iter().any(|l| l.contains("undid #1") && l.contains("undone by #4")), "{all:?}");
    assert!(look(&log, Find { id: Some("1".into()), ..Default::default() }).iter().all(|l| !l.contains("undone")));
    assert_eq!(text(&w).matches("\"undo\":true").count(), 4, "and the log says /undo can reach them");
    drop(log);
    // stopped before it was saved: the last one's gone with what it did
    let log = CommandLog::server(w.clone());
    run(&log, vec![]);
    assert_eq!(log.undos().iter().map(|u| u.id).collect::<Vec<_>>(), [5, 3, 2, 1]);
    assert_eq!(log.undos()[1..].iter().map(|u| u.undone).collect::<Vec<_>>(), [false, false, true], "3 stands again, so 1 is undone");
    // an old one goes when the log's tidied
    let dir = w.join(FOLDER);
    let old = Undoes { id: 9, by: 1, at: crate::hosting::now() - (KEEP_UNDO_DAYS + 2) * 86400, is_undo: false, undone: false };
    std::fs::write(dir.join(UNDO).join(old.file()), b"").unwrap();
    tidy(dir, crate::hosting::now().div_euclid(86400));
    let t = std::time::Instant::now();
    while log.undos().iter().any(|u| u.id == 9) && t.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(log.undos().iter().all(|u| u.id != 9));
}

/// Whoever a command banned is a number in what `/undo` keeps, handle and
/// all, and can't be told once they're off the list of people.
#[test]
fn who_was_banned_is_kept_by_number() {
    use crate::commands::undo::{Beside, Undo};
    use crate::door::{Banned, Stand, Turned};
    let w = folder("banned");
    let log = CommandLog::server(w.clone());
    let ken = Person::new("Ken", None);
    let id = log.start(&Sent { to: vec![Person::new("Ada", Some("ada_b"))], ..sent("Ken", "/ban Ada Ada broke it", true, &[]) }).unwrap();
    let ban = Banned { handle: Some("ada_b".into()), name: "Ada".into(), by: "Ken".into(), why: "Ada broke #1".into(), at: 5 };
    let doors = vec![
        Turned { key: "@ada_b".into(), was: Stand { ban: None, listed: true }, now: Stand { ban: Some(ban), listed: false } },
        // one nobody here has met, and one who never signed in
        Turned { key: "@bo".into(), was: Stand::default(), now: Stand { ban: None, listed: true } },
        Turned { key: "name:cy".into(), was: Stand { ban: Some(Banned { name: "Cy".into(), at: 3, ..Default::default() }), listed: false }, now: Stand::default() },
    ];
    log.keep_undo(id, &ken, &Undo::new(Default::default(), vec![], &Beside { doors: doors.clone(), ..Default::default() })).unwrap();
    assert_eq!(log.undo(id).unwrap().doors, doors);
    let file = undo_files(&w.join(FOLDER)).remove(0).1;
    let mut kept = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(fs::File::open(file).unwrap()), &mut kept).unwrap();
    for never in ["ada", "Ada", "Ken", "bo", "Cy", "cy"] {
        assert!(!kept.contains(never), "{never} in {kept}");
    }
    // off the list of people, there's nobody to put back
    fs::write(w.join(FOLDER).join(PEOPLE), "{\"people\":[]}").unwrap();
    assert!(CommandLog::server(w.clone()).undo(id).unwrap().doors.is_empty());
    let _ = fs::remove_dir_all(&w);
}

#[test]
fn the_markets_copy_carries_on_where_it_left_off() {
    let w = folder("copy");
    assert_eq!(copy::after(&w, None, 1000).unwrap(), (vec![], copy::Place::default()));
    let log = CommandLog::server(w.clone());
    let run = |n: usize| {
        for i in 0..n {
            let id = log.start(&sent("Drew", &format!("/time set {i}"), true, &["Kaden"])).unwrap();
            log.finish(id, ok());
        }
    };
    run(5);
    // a few at a time, all of it in the end, each after the one before it
    let (mut all, mut place) = (vec![], None);
    loop {
        let (lines, next) = copy::after(&w, place.as_ref(), 400).unwrap();
        if lines.is_empty() {
            break;
        }
        assert!(lines.len() < 5, "{}", lines.len());
        all.extend(lines);
        place = Some(next);
    }
    assert_eq!(all.join("\n") + "\n", text(&w));
    let place = place.unwrap();
    assert_eq!(place.last, hash(all.last().unwrap()));
    // the market knows logs the world had elsewhere too
    assert_eq!(copy::find(&w, &["nowhere".into(), place.last.clone(), hash(&all[2])]).unwrap(), Some(place.clone()));
    assert_eq!(copy::find(&w, &["nowhere".into()]).unwrap(), None);
    // a line that's still being written waits
    let (_, file) = days(&w.join(FOLDER)).pop().unwrap();
    let whole = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{whole}{{\"id\":9")).unwrap();
    assert!(copy::after(&w, Some(&place), 1000).unwrap().0.is_empty());
    // the day's packed, and a new one begins
    let (day, _) = days(&w.join(FOLDER)).pop().unwrap();
    let old = w.join(FOLDER).join(format!("{}.jsonl", date(day - 1)));
    // put there whole, as the log's own tidying may pack it at any moment
    fs::write(w.join("old"), &whole).unwrap();
    fs::rename(w.join("old"), &old).unwrap();
    fs::write(&file, "{\"id\":9}\n").unwrap();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| pack(&old).unwrap());
        }
    });
    let back = copy::find(&w, &[place.last.clone()]).unwrap().unwrap();
    assert_eq!(copy::after(&w, Some(&back), 1000).unwrap().0, ["{\"id\":9}"]);
    assert!(copy::after(&w, Some(&place), 1000).is_err(), "the file it was in is another now");
    assert!(copy::people(&w).iter().any(|(_, key, name)| name == "Drew" && !key.is_empty()));
    log.keep_text(&hash("say hi"), "say hi");
    assert_eq!(copy::text(&w, &hash("say hi")).as_deref(), Some("say hi"));
    assert_eq!(copy::text(&w, "../people"), None);
    fs::remove_dir_all(w).unwrap();
}
