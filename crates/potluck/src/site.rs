//! What the website's catalogue is made of. With `POTLUCK_SITE_DATA=<dir>`,
//! `cargo test -p potluck site::` starts every base creation in a world, as
//! a game does, and writes what the game and its creations hold to
//! `<dir>/catalog.json`: the blocks and items (the game's and those
//! creations make), what breaks with what, every kind of creature and its
//! body, every chat command, every creation with its knobs and actions, and each creation's
//! tables of constants (its recipes, foods, ores...) as its own code built
//! them. Pictures go beside it: every tile in `tiles/`, the blocks and items
//! creations make in `made/`. `tools/website.py` turns it into the website.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use crate::blocks::{self, Shape, FIRST_MADE};
use crate::creations::{knob_to_json, Creation, Library, Origin};
use crate::creatures::Herd;
use crate::items::{self, FIRST_ITEM, FIRST_MADE_ITEM, ITEMS};
use crate::made::Picture;
use crate::script::{Scripts, MODULES};
use crate::tests::{home, run, world};

/// The store key a creation's constants are kept under while the
/// catalogue is made (`__site_NAME` for each one when they don't fit as one).
const KEPT: &str = "__site";

/// Its top-level constants: the `local NAME` lines in capitals at the start
/// of a line, which are in scope at the end of the file.
fn constants(code: &str) -> Vec<String> {
    let mut names: Vec<String> = code
        .lines()
        .filter_map(|l| l.strip_prefix("local "))
        .map(|l| l.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>())
        .filter(|n| n.len() > 1 && n.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') && n.starts_with(|c: char| c.is_ascii_uppercase()))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The creation with a few lines at the end of its main file that keep its
/// constants in its store, where the catalogue reads them (functions and
/// anything else the store can't keep are left out).
fn keeping_constants(c: &Creation) -> Creation {
    let mut c = c.clone();
    let main = c.manifest.main.clone();
    if let Some(code) = c.files.get(&main).cloned() {
        let names = constants(&code);
        if !names.is_empty() {
            let fields: Vec<String> = names.iter().map(|n| format!("{n} = {n}")).collect();
            let keep = format!(
                "\ndo\n\tlocal __store = require(\"@potluck/store\")\n\tlocal __all = {{ {} }}\n\tif not pcall(__store.set, \"{KEPT}\", __all) then\n\t\tfor __k, __v in __all do\n\t\t\tif not pcall(__store.set, \"{KEPT}_\" .. __k, __v) and type(__v) == \"table\" then\n\t\t\t\tfor __s, __w in __v do\n\t\t\t\t\tpcall(__store.set, \"{KEPT}_\" .. __k .. \"__\" .. tostring(__s), __w)\n\t\t\t\tend\n\t\t\tend\n\t\tend\n\tend\nend\n",
                fields.join(", ")
            );
            c.files.insert(main, code + &keep);
        }
    }
    c
}

fn hex(c: [f32; 3]) -> String {
    let b = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{:02x}{:02x}{:02x}", b[0], b[1], b[2])
}

fn png(path: &Path, size: usize, rgba: &[[u8; 4]]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bytes: Vec<u8> = rgba.iter().flatten().copied().collect();
    image::RgbaImage::from_raw(size as u32, size as u32, bytes).expect("a square picture").save(path).unwrap();
}

fn picture(path: &Path, p: &Picture) {
    png(path, p.size, &p.rgba);
}

fn shape(s: Shape) -> &'static str {
    match s {
        Shape::Air => "air",
        Shape::Solid => "solid",
        Shape::Cutout => "cutout",
        Shape::Cross => "plant",
        Shape::Water => "water",
        Shape::Model => "model",
    }
}

#[test]
fn write_the_website_catalogue_when_asked() {
    let Some(dir) = std::env::var_os("POTLUCK_SITE_DATA") else { return };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    home();
    let mut lib = Library::load();
    // the Gnome Diggings dig when a player wanders far from the Green: not here
    if let Some(d) = lib.list.get_mut("diggings") {
        d.knobs.insert("away".into(), crate::script::KnobValue::Number(300.0));
    }
    let base: Vec<Creation> = lib.list.values().filter(|c| c.origin == Origin::Base).cloned().collect();
    let mut voxels = world();
    let mut herd = Herd::default();
    let mut scripts = Scripts::default();
    // a creation's constants (the Workbench's recipes) are more than its store holds
    crate::script::raise_store_quota(64 << 20);
    for c in &base {
        scripts.start(&keeping_constants(c), &mut herd).unwrap_or_else(|e| panic!("{} doesn't start: {e}", c.manifest.name));
    }
    crate::script::raise_store_quota(crate::script::STORE_QUOTA);
    run(&mut scripts, &mut voxels, &mut herd, 2.0);

    let shared = scripts.shared.lock().unwrap();
    let made_blocks = crate::made::table();
    let made_items = crate::made::items::table();

    // what breaks what: (block) -> the last word on it, as the game takes it
    let mut drops: BTreeMap<blocks::BlockId, (u64, String, items::Drop)> = BTreeMap::new();
    for ((b, creation), (said, d)) in &shared.drops {
        if drops.get(b).is_none_or(|(s, _, _)| said > s) {
            drops.insert(*b, (*said, creation.clone(), *d));
        }
    }

    let mut out_blocks = vec![];
    for id in blocks::game_ids().skip(1).chain(FIRST_MADE..blocks::MAX_BLOCKS as blocks::BlockId) {
        if blocks::is_made(id) && blocks::made(id).is_none() {
            continue;
        }
        let b = blocks::block(id);
        if b.name.is_empty() || blocks::base(id) != id {
            continue;
        }
        let made = made_blocks.iter().find(|e| e.id == id);
        let drop = drops.get(&id).map(|(_, by, d)| {
            json!({ "gives": items::name(d.gives), "least": d.least, "most": d.most, "level": d.level, "by": by })
        });
        out_blocks.push(json!({
            "id": id,
            "name": b.name,
            "faces": b.faces,
            "shape": shape(b.shape),
            "light": b.light,
            "hardness": b.hardness,
            "solid": blocks::is_solid(id),
            "turns": b.turn_of != 0,
            "dig": crate::sound::material(id).name(),
            "drop": drop,
            "made_by": made.map(|e| e.creation.clone()),
            "key": made.map(|e| e.key.clone()),
            "table": made.map(|e| e.spec.clone()),
        }));
    }

    let mut out_items = vec![];
    let things = (FIRST_ITEM..FIRST_ITEM + ITEMS.len() as u16).chain(made_items.iter().map(|e| e.id));
    for t in things {
        let Some(i) = items::item(t) else { continue };
        let made = made_items.iter().find(|e| e.id == t);
        out_items.push(json!({
            "id": t,
            "name": i.name,
            "icon": i.icon,
            "stack": i.stack,
            "made_by": made.map(|e| e.creation.clone()),
            "key": made.map(|e| e.key.clone()),
            "table": made.map(|e| e.spec.clone()),
        }));
    }

    let mut digging = vec![];
    for ((t, creation), d) in &shared.digging {
        let speeds: serde_json::Map<String, Value> = crate::sound::DIG_KINDS.iter().zip(d.speeds).map(|(k, s)| (k.to_string(), json!(s))).collect();
        digging.push(json!({ "thing": items::name(*t), "by": creation, "level": d.level, "speeds": speeds }));
    }

    let mut creatures = vec![];
    let mut creations = vec![];
    for c in &base {
        let Some(vm) = scripts.vms.get(&c.id) else { continue };
        for k in &vm.kinds {
            let parts: Vec<Value> = k
                .parts
                .iter()
                .map(|p| {
                    json!({
                        "name": p.name, "size": p.size.to_array(), "at": p.at.to_array(), "color": hex(p.color),
                        "leg": p.leg, "head": p.head, "glow": p.glow, "light": p.light, "painted": p.paint.is_some(),
                    })
                })
                .collect();
            let b = k.behaviours.as_ref().map(|b| {
                json!({
                    "wander": b.wander,
                    "follow_food": b.follow_food.iter().map(|&t| items::name(t)).collect::<Vec<_>>(),
                    "follow_when_used": b.follow_when_used,
                    "flee_when_hit": b.flee_when_hit,
                    "hop_when_hit": b.hop_when_hit,
                    "chatter": b.chatter,
                    "sound": b.sound.as_ref().map(|s| s.0.clone()),
                })
            });
            creatures.push(json!({
                "name": k.name, "creation": c.id, "speed": k.speed, "count": k.count, "flies": k.flies, "swims": k.swims,
                "rideable": k.rideable, "steer": k.steer, "doors": k.doors, "home_here": k.home_here, "home": k.home.to_array(),
                "half": k.half.to_array(), "behaviors": b, "parts": parts,
            }));
        }
        let knobs: Vec<Value> = vm
            .knobs
            .iter()
            .map(|k| json!({ "key": k.key, "label": k.label, "value": knob_to_json(&k.value), "min": k.min, "max": k.max, "order": k.order }))
            .collect();
        let mut kept = serde_json::Map::new();
        if let Some(Value::Object(all)) = shared.store.get(&c.id, KEPT) {
            kept = all.clone();
        } else {
            for name in c.files.get(&c.manifest.main).map(|code| constants(code)).unwrap_or_default() {
                if let Some(v) = shared.store.get(&c.id, &format!("{KEPT}_{name}")) {
                    kept.insert(name, v.clone());
                } else if let Some(mine) = shared.store.data.get(&c.id) {
                    // too big for one key: kept a part at a time
                    let part = format!("{KEPT}_{name}__");
                    let parts: serde_json::Map<String, Value> = mine.iter().filter_map(|(k, v)| k.strip_prefix(&part).map(|k| (k.to_string(), v.clone()))).collect();
                    if !parts.is_empty() {
                        kept.insert(name, Value::Object(parts));
                    }
                }
            }
        }
        let files: Vec<Value> = c.files.iter().map(|(name, text)| json!({ "name": name, "lines": text.lines().count() })).collect();
        let m = &c.manifest;
        creations.push(json!({
            "id": c.id, "name": m.name, "by": m.by, "kind": m.kind, "about": m.about, "version": m.version,
            "license": m.license, "needs": m.needs, "main": m.main, "client": m.client,
            "actions": m.actions, "sounds": m.sounds.keys().collect::<Vec<_>>(),
            "blocks": m.blocks.keys().collect::<Vec<_>>(), "items": m.items.keys().collect::<Vec<_>>(),
            "files": files, "knobs": knobs, "constants": kept, "error": vm.error, "load_ms": vm.load_ms,
        }));
    }

    let modules: Vec<Value> = MODULES.iter().map(|(m, major, minor)| json!({ "name": m, "version": format!("{major}.{minor}") })).collect();
    let catalogue = json!({
        "modules": modules,
        "blocks": out_blocks,
        "items": out_items,
        "digging": digging,
        "creatures": creatures,
        "creations": creations,
        "goals": crate::goals::all()
            .into_iter()
            .map(|l| {
                let after = crate::goals::after_key(&l);
                json!({ "key": l.key, "title": l.goal.title, "text": l.goal.text, "group": l.goal.group, "after": if l.goal.after.is_empty() { String::new() } else { after }, "xp": l.goal.xp })
            })
            .collect::<Vec<_>>(),
        "commands": crate::commands::list()
            .into_iter()
            .map(|c| {
                let lines: Vec<Value> = c.lines.iter().map(|l| json!({ "how": l.how, "what": l.what, "ops": l.gated })).collect();
                json!({ "name": c.name, "also": c.also, "ops": c.gated, "staff": c.staff, "cheat": c.cheat, "lines": lines })
            })
            .collect::<Vec<_>>(),
        "dig_kinds": crate::sound::DIG_KINDS,
        "pockets": { "hotbar": items::HOTBAR, "all": items::POCKETS, "stack": items::BLOCK_STACK, "max_level": items::MAX_LEVEL },
        "first": { "made_block": FIRST_MADE, "item": FIRST_ITEM, "made_item": FIRST_MADE_ITEM },
        "world": { "sea": crate::world::SEA, "bottom": -crate::world::WY, "top": crate::world::WY },
        "ores": crate::underground::ore_heights().into_iter().map(|(b, from, to)| json!({ "block": blocks::block(b).name, "from": from, "to": to })).collect::<Vec<_>>(),
    });
    std::fs::write(dir.join("catalog.json"), serde_json::to_string_pretty(&catalogue).unwrap()).unwrap();

    // every tile as the game shows it, and the pictures creations drew
    for (name, size, rgba) in crate::textures::colour_tiles() {
        png(&dir.join("tiles").join(format!("{name}.png")), size, &rgba);
    }
    for c in &base {
        for (key, def) in crate::made::read_all(&c.manifest.blocks).unwrap() {
            for (face, p) in ["top", "side", "bottom"].iter().zip(&def.faces) {
                picture(&dir.join("made").join(&c.id).join(format!("{key}-{face}.png")), p);
            }
        }
        for (key, def) in crate::made::items::read_all(&c.manifest.items).unwrap() {
            picture(&dir.join("made").join(&c.id).join(format!("{key}-item.png")), &def.picture);
        }
    }
    assert!(!creatures.is_empty() && !creations.is_empty(), "the catalog has creatures and creations");
}

/// The Parent's Guide lists every switch in Family by its name in the game,
/// with how it starts for a player under 13, so a new or changed one can't
/// be left out of it.
#[test]
fn the_parents_guide_has_every_family_setting() {
    use crate::settings::Settings;
    use crate::ui::{menu_items, Focus, Kind, Screen, WorldInfo};
    home();
    let guide = include_str!("../../../site/pages/docs/parents.html");
    // as `Act::SetAge` leaves it
    let settings = Settings { young: true, through_relay: true, ..Default::default() };
    let mut focus = Focus::default();
    focus.go(Screen::Parents);
    focus.parents_open = true;
    let (_, items) = menu_items(&focus, &Library::load(), &Scripts::default(), &settings, &WorldInfo::default());
    let mut switches = 0;
    for i in &items {
        let Kind::Toggle { key, value } = &i.kind else { continue };
        let starts = if key == "young" { "By birthday" } else if *value { "On" } else { "Off" };
        let row = format!("<tr><td>{}</td><td>{starts}</td>", i.label);
        assert!(guide.contains(&row), "site/pages/docs/parents.html needs a row for this Family setting: {row}");
        switches += 1;
    }
    assert_eq!(switches, guide.split("<h2 id=\"controls\">").nth(1).unwrap().split("</table>").next().unwrap().matches("<tr><td>").count(), "the guide lists a Family setting the game hasn't got");
}
