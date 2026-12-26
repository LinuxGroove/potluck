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
    Went { ok: true, count: 5, why: None }
}

fn text(world: &Path) -> String {
    days(&world.join(FOLDER)).iter().map(|(_, p)| read_day(p).unwrap()).collect()
}

fn look(log: &CommandLog, f: Find) -> Vec<String> {
    log.look(f.look(Some(Vec3::ZERO)).unwrap()).recv().unwrap().into_iter().map(|(a, b)| format!("{a}: {b}")).collect()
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
    log.whole(&Sent { command: None, ..sent("Kaden", "/my secret", false, &[]) }, Went { ok: false, count: 0, why: Some("There's no /my".into()) }).unwrap();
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
