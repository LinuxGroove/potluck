//! Games' own cameras, colors, music, uniforms and moves.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use bevy::audio::Decodable;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;

use super::view::{place, shoot, shown, Blend};
use super::Camera;
use super::*;
use crate::blocks;
use crate::creations::{Creation, Manifest, Origin};
use crate::input::Controls;
use crate::player::{turned, Me};
use crate::world::Voxels;

const TOML: &str = r##"
name = "Rooftops"
by = "Ada"
kind = "game"
main = "main.luau"

[tunes.chase]
tempo = 120
step = 0.5

[tunes.chase.parts.bass]
wave = "saw"
notes = "E2 . E2 G2 | A2 . G2 -"
gain = 0.6
lowpass = 600

[tunes.chase.parts.drums]
wave = "noise"
notes = "x . x x"
decay = 0.06
highpass = 3000
"##;

const MAIN: &str = r##"
local stage = require("@potluck/stage@0.1")
local world = require("@potluck/world")
world.on("player_joined", function(player)
	stage.camera(player, { view = "side", distance = 14, lane = true })
	stage.world(player, { sky = "#2b1055", reach = 90, time = 0.75 })
	stage.dress(player, { top = "#c62f3b" })
	stage.moves(player, { jumps = 2, speed = 99 })
	stage.music(player, "chase", { parts = { "drums" } })
	stage.title(player, "Round 1", { line = "Go" })
	stage.push(player, { x = 0, y = 12, z = 0 })
end)
for _, wrong in {
	function() stage.camera(nil, { view = "drone" }) end,
	function() stage.camera(nil, { view = "fixed" }) end,
	function() stage.world(nil, { fogg = "#ffffff" }) end,
	function() stage.music(nil, "calm") end,
	function() stage.music(nil, "chase", { parts = { "flute" } }) end,
	function() stage.dress(nil, { look = "nobody" }) end,
} do
	local ok = pcall(wrong)
	assert(not ok, "a mistake is said")
end
"##;

const TEST: &str = r##"
local test = require("@potluck/test@0.18")
local stage = require("@potluck/stage")
test.case("a stage of its own", function()
	local p = test.player()
	test.wait(0.2)
	local s = test.stage(p)
	test.same(s.camera.view, "side")
	test.check(s.camera.lane)
	test.same(s.moves.jumps, 2)
	test.same(s.moves.speed, 3, "no quicker than three times")
	test.same(s.dress.top, "#c62f3b")
	test.same(s.music.tune, "test/chase")
	test.same(s.title.title, "Round 1")
	stage.camera(p)
	stage.music(p, "")
	test.wait(0.1)
	test.check(test.stage(p).camera == nil, "given back")
	test.same(test.stage(p).music.tune, "")
end)
"##;

fn rooftops() -> Creation {
    let files = BTreeMap::from([("potluck.toml".to_string(), TOML.to_string()), ("main.luau".into(), MAIN.into()), ("test.luau".into(), TEST.into())]);
    let manifest: Manifest = toml::from_str(TOML).unwrap();
    Creation { id: "test".into(), manifest, files, dir: None, origin: Origin::Mine, stamp: 0, knobs: BTreeMap::new(), code: None, all_ages: false }
}

/// A floor of stone at y = 0 to walk on.
fn floor() -> Voxels {
    let mut v = crate::tests::world();
    let stone = blocks::by_name("Stone").unwrap();
    for x in 80..112 {
        for z in 80..112 {
            for y in 100..112 {
                v.set(IVec3::new(x, y, z), if y == 100 { stone } else { blocks::AIR });
            }
        }
    }
    v
}

const FEET: Vec3 = Vec3::new(96.5, 101.0, 96.5);

#[test]
fn a_games_stage_reaches_its_players_and_goes_when_it_says() {
    let r = crate::testing::run(&rooftops(), &floor());
    assert!(r.passed(), "{}", r.text());
}

#[test]
fn the_latest_word_counts_and_a_creation_stopping_gives_everything_back() {
    let mut s = Stages::default();
    let cam = |view| Some(Camera { view, distance: 5.0, blend: 1.0, ..default() });
    s.set("a", 1, |s| s.camera = cam(View::Top));
    s.set("b", 1, |s| s.camera = cam(View::Side));
    s.set("a", 2, |s| s.air = Some(Air { reach: Some(f32::NAN), ..default() }));
    assert_eq!(s.of(1).camera.unwrap().view, View::Side);
    assert_eq!(s.of(2).air.unwrap().reach, Some(520.0), "nonsense is tidied");
    s.changes();
    // saying the same again sends nothing
    s.set("b", 1, |s| s.camera = cam(View::Side));
    assert!(s.changes().is_empty());
    s.forget_creation("b");
    assert_eq!(s.changes().len(), 1);
    assert_eq!(s.of(1).camera.unwrap().view, View::Top);
    s.clear();
    assert_eq!(s.of(1), Stage::default());
}

#[test]
fn a_uniform_goes_over_the_players_own_look() {
    let row = FIELDS.iter().position(|f| f.label == "Top color").unwrap();
    assert!(CLOTHES.iter().all(|c| FIELDS.iter().any(|f| f.label == c.1)), "every row is one of the maker's");
    let own = SkinId::builtin("tinker");
    let d = Dress { look: String::new(), colors: BTreeMap::from([(row, [200, 10, 20])]) };
    let worn = Made::parse(&d.over(&own).id).unwrap();
    let before = crate::skins::LOOKS.iter().find(|l| l.key == "tinker").unwrap().made;
    assert_eq!(worn.1[row], [200, 10, 20]);
    assert_eq!(worn.0[2], before.0[2], "their hair is still theirs");
    let mut set = crate::settings::Settings { skin: Some(own.clone()), dress: Some(d), ..default() };
    assert_eq!(set.skin_id(), own, "what they chose is kept");
    set.dress = None;
    assert_eq!(set.look(), set.own_look());
}

#[test]
fn cameras_stay_level_out_of_walls_and_glide_between_views() {
    let mut v = floor();
    let eye = FEET + Vec3::Y * 1.62;
    let cam = |view| Camera { view, distance: 8.0, height: 1.6, tilt: 1.2, blend: 1.0, ..default() };
    for view in [View::First, View::Behind, View::Shoulder, View::Top, View::Side] {
        let (at, rot) = place(&cam(view), &v, FEET, eye, 0.7, -0.2);
        assert!((rot * Vec3::X).y.abs() < 1e-4, "{view:?} is level");
        assert!(at.is_finite() && at.distance(FEET) < 11.0);
    }
    let (top, rot) = place(&cam(View::Top), &v, FEET, eye, 0.0, 0.0);
    assert!(top.y > FEET.y + 7.0 && (rot * Vec3::NEG_Z).y < -0.9);
    // a wall behind the player
    let stone = blocks::by_name("Stone").unwrap();
    for x in 90..104 {
        for y in 101..110 {
            v.set(IVec3::new(x, y, 99), stone);
        }
    }
    let (behind, _) = place(&cam(View::Behind), &v, FEET, eye, 0.0, 0.0);
    assert!(behind.z < 99.0, "{behind}");
    // a fixed one far away is kept near the player, whose land is here
    let far = Camera { at: Some([9000.0, 120.0, 96.0]), ..cam(View::Fixed) };
    assert!(place(&far, &v, FEET, eye, 0.0, 0.0).0.distance(FEET) < 97.0);
    // the way from one to another: no jump, level all along
    let mut b = Blend::default();
    let start = (eye, Quat::IDENTITY);
    let c = cam(View::Top);
    let goal = place(&c, &v, FEET, eye, 0.0, 0.0);
    let (mut now, mut most) = (shoot(&mut b, None, start, start, 0.016), 0.0f32);
    for _ in 0..80 {
        let next = shoot(&mut b, Some(&c), goal, now, 0.016);
        most = most.max(next.0.distance(now.0));
        assert!((next.1 * Vec3::X).y.abs() < 1e-3);
        now = next;
    }
    assert!(now.0.distance(goal.0) < 1e-3 && most < 0.5, "{most}");
}

/// Plays `secs` of walking with these controls held, `press` on the first
/// frame only.
fn play(app: &mut App, secs: f32, mut c: impl FnMut(&mut Controls, usize)) {
    for i in 0..(secs * 60.0) as usize {
        let mut now = Controls::default();
        c(&mut now, i);
        app.insert_resource(now);
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
        app.world_mut().run_system_once(crate::player::walk).unwrap();
    }
}

fn walker(stage: Stage) -> App {
    let mut app = App::new();
    let v = floor();
    let mut me = Me::default();
    (me.pos, me.vel, me.yaw, me.can_fly, me.flying) = (FEET, Vec3::ZERO, 0.0, false, false);
    me.shot = stage.camera.clone();
    me.stage = stage;
    let mut focus = crate::ui::Focus::default();
    focus.screen = crate::ui::Screen::Playing;
    app.insert_resource(v).insert_resource(me).insert_resource(focus).insert_resource(crate::settings::Settings::default()).insert_resource(Time::<()>::default()).init_resource::<crate::ui::Toasts>().init_resource::<crate::sound::Heard>();
    app
}

#[test]
fn walking_goes_the_way_the_picture_faces() {
    // a side view looking east: right on the stick is south
    let mut app = walker(Stage { camera: Some(Camera { view: View::Side, facing: -std::f32::consts::FRAC_PI_2, distance: 12.0, lane: true, ..default() }), ..default() });
    play(&mut app, 1.0, |c, _| c.mv = Vec2::new(1.0, 1.0));
    let me = app.world().resource::<Me>();
    let went = me.pos - FEET;
    assert!(went.z > 2.0 && went.x.abs() < 0.05, "along the picture only: {went}");
    // facing south, the way they walk
    assert!((turned(me.yaw, std::f32::consts::PI, 1.0) - me.yaw).abs() < 0.1, "{}", me.yaw);
}

#[test]
fn moves_change_speed_and_jumps() {
    let height = |stage: Stage, twice: bool| {
        let mut app = walker(stage);
        play(&mut app, 0.1, |_, _| {});
        let mut top = 0.0f32;
        for i in 0..60 {
            play(&mut app, 1.0 / 59.0, |c, _| (c.jump, c.jump_pressed) = (i < 4 || twice && i == 15, i == 0 || twice && i == 15));
            top = top.max(app.world().resource::<Me>().pos.y - FEET.y);
        }
        top
    };
    let with = |m: Moves| Stage { moves: Some(m), ..default() };
    let usual = height(default(), false);
    assert!((1.0..1.5).contains(&usual), "{usual}");
    assert!(height(default(), true) < usual + 0.05, "one jump, usually");
    assert!(height(with(Moves { jumps: 2, ..default() }), true) > usual * 1.5);
    assert!(height(with(Moves { gravity: 0.5, ..default() }), false) > usual * 1.7);
    let far = |stage| {
        let mut app = walker(stage);
        play(&mut app, 1.0, |c, _| c.mv = Vec2::Y);
        (app.world().resource::<Me>().pos - FEET).length()
    };
    assert!(far(with(Moves { speed: 2.0, ..default() })) > far(default()) * 1.8);
}

#[test]
fn a_tunes_parts_come_in_without_losing_their_place() {
    let manifest: Manifest = toml::from_str(TOML).unwrap();
    let t = potluck_hud::tunes::read(&manifest.tunes).unwrap().remove("chase").unwrap();
    let round = tune::Round::of("test/chase", &t);
    assert_eq!(*round.names, ["bass", "drums"]);
    let quiet: Vec<f32> = round.decoder().take(2000).collect();
    assert!(quiet.iter().all(|s| *s == 0.0), "nothing's asked for yet");
    round.want(Some(&["bass".to_string()]));
    let rate = crate::sound::RATE as usize;
    let one = (t.seconds() * rate as f32).round() as usize;
    // two goes round, the second the same as the first once it's faded in
    let s: Vec<f32> = round.decoder().take(one * 3).collect();
    assert!(s.iter().all(|n| n.is_finite() && n.abs() < 1.0));
    assert!(s[one..].iter().any(|n| n.abs() > 0.1), "it can be heard");
    assert!((0..one).step_by(97).all(|i| (s[one + i] - s[one * 2 + i]).abs() < 1e-3), "it comes round in time");
    // no click where it joins
    let step = s[one..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let join = (s[one * 2] - s[one * 2 - 1]).abs();
    assert!(join <= step, "{join} against {step}");
    round.want(None);
    assert!(round.gains.iter().all(|g| f32::from_bits(g.load(Ordering::Relaxed)) == 1.0));
}

#[test]
fn a_title_fades_in_and_out() {
    assert_eq!(shown(0.0, 3.0), 0.0);
    assert_eq!(shown(1.5, 3.0), 1.0);
    assert_eq!(shown(3.0, 3.0), 0.0);
}
