//! Potluck: a block sandbox where everything is made by someone you know.
//! The game (`potluck`) and the dedicated server (`potluck-server`) share
//! everything here; only the game draws.


pub mod ai;
pub mod boot;
pub mod ai_talk;
pub mod anim;
pub mod arena;
pub mod arrange;
pub mod behaviours;
pub mod blocks;
pub mod bridge;
pub mod chat;
pub mod cli;
pub mod clipboard;
pub mod cube_icon;
pub mod editor;
pub mod chatlog;
pub mod cmdlog;
pub mod commands;
pub mod breath;
pub mod hitfx;
pub mod check;
pub mod crashlog;
pub mod creations;
pub mod creatures;
pub mod autoplay;
pub mod demo;
pub mod filmtest;
pub mod game;
pub mod discover;
pub mod door;
pub mod games;
pub mod gear;
pub mod green;
pub mod guide;
pub mod halves;
pub mod hud;
pub mod held;
pub mod loot;
pub mod trunk;
pub mod holders;
pub mod holo;
pub mod holo_text;
pub mod hosting;
pub mod input;
pub mod items;
pub mod keyboard;
pub mod logpage;
pub mod keymap;
pub mod made;
pub mod map;
pub mod memory;
pub mod mesh;
pub mod model;
pub mod net;
pub mod noise;
pub mod p2p;
pub mod arcade;
pub mod numbers;
pub mod shop;
pub mod crew;
pub mod film;
pub mod record;
pub mod pals;
pub mod party;
pub mod video;
pub mod portals;
pub mod travel;
pub mod uses;
pub mod supervisor;
pub mod names;
pub mod fleet;
pub mod goals;
pub mod recipes;
pub mod photos;
pub mod player;
pub mod render;
pub mod script;
pub mod seats;
pub mod settings;
pub mod share;
pub mod shapes;
pub mod story;
pub mod shots;
pub mod painter;
pub mod pieces;
pub mod signart;
pub mod signview;
pub mod skins;
pub mod music;
pub mod sky;
pub mod sound;
pub mod splash;
pub mod saves;
pub mod stage;
pub mod tagpass;
pub mod skytag;
pub mod streamer;
pub mod tags;
pub mod testing;
pub mod textures;
pub mod time;
pub mod touch;
pub mod transport;
pub mod ui;
pub mod underground;
pub mod vitals;
pub mod waypoints;
pub mod webmap;
pub mod world;
pub mod worlds;
pub mod worldcfg;
pub mod worn;

use bevy::prelude::*;

/// Knob changes from Tweak this frame: (creation, knob, value).
#[derive(Resource, Default)]
pub struct KnobEdits(pub Vec<(String, String, script::KnobValue)>);

/// The world's seed when nobody says otherwise.
pub const SEED: u32 = 26;

/// Everything a world needs whether or not anyone draws it: the blocks,
/// creations and their creatures, and friends coming and going.
pub fn sim(app: &mut App, seed: u32) {
    let lib = boot::library();
    app.insert_resource(boot::world(seed))
        .insert_resource(lib)
        .insert_resource(game::HerdRng(noise::Rng::new(seed)))
        .init_resource::<creatures::Herd>()
        .init_resource::<script::Scripts>()
        .init_resource::<net::Net>()
        .init_resource::<game::Actions>()
        .init_resource::<game::Beds>()
        .init_resource::<ui::Toasts>()
        .init_resource::<ui::Focus>()
        .init_resource::<ui::Acts>()
        .init_resource::<ui::WorldInfo>()
        .init_resource::<KnobEdits>()
        .init_resource::<render::Clock>()
        .init_resource::<share::ShareJobs>()
        .init_resource::<worlds::Current>()
        .init_resource::<green::Green>()
        .init_resource::<hosting::TickTimes>()
        .init_resource::<sound::Heard>()
        .init_resource::<halves::Halves>()
        .init_resource::<hud::Screens>()
        .init_resource::<hud::draw::Pictures>()
        .init_resource::<chat::Chat>()
        .init_resource::<cmdlog::CommandLog>()
        .init_resource::<photos::Photos>()
        .init_resource::<check::Hints>()
        .init_resource::<world::stream::Stream>()
        .init_resource::<shots::Shots>()
        .add_systems(First, hosting::tick_begins)
        .add_systems(Last, hosting::tick_ends)
        .add_systems(Startup, start.run_if(not_late))
        .add_systems(Update, start.run_if(late_start).before(Sim))
        .add_systems(Update, (world::stream::stream, halves::run, player::report_pockets, skins::keep).before(Sim))
        .add_systems(
            Update,
            (game::share_hold, game::host_step, game::chest_lids, net::host_net, game::reloads, game::fetch_uses, game::share_results, game::share_heartbeat).chain().in_set(Sim),
        )
        .add_systems(Update, (cmdlog::follow, door::follow, pals::tick, chat::run, commands::functions::run).chain().after(Sim))
        .add_plugins((sky::SkyPlugin, saves::add, shop::add));
    // sounds, where there's a speaker: the game, not the server
    if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
        sound::add(app);
    }
    // the dev bridge, for coding helpers: where there's a screen and a player
    if app.is_plugin_added::<bevy::window::WindowPlugin>() {
        bridge::add(app);
        // and type checking the player's own creations as they're made
        app.add_systems(Update, check::keep_checking);
        // and arrows, stones and spears in the air
        app.add_systems(Update, (shots::draw, loot::draw, trunk::draw).after(Sim));
        // and the light of creatures that give it (world 0.27)
        app.add_systems(Update, creatures::lights.after(Sim));
        // and the worlds the player keeps, saved as they play
        app.init_resource::<worlds::Current>()
            .add_systems(Update, (worlds::acts.after(chat::acts).before(game::do_acts), worlds::autosave.after(Sim)));
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Sim;

/// Whether the world's creations start in the first frame. The game's own
/// window holds that back until the splash is up (`boot::LateStart`): they
/// start while it's showing, so the splash doesn't wait for them.
fn not_late(late: Option<Res<boot::LateStart>>) -> bool {
    late.is_none()
}

fn late_start(late: Option<Res<boot::LateStart>>, splash: Query<&splash::Splash>, mut done: Local<bool>) -> bool {
    if *done || late.is_none() {
        return false;
    }
    // once the splash is on the screen, or has already gone
    if splash.single().map_or(true, |s| s.seen()) {
        *done = true;
        return true;
    }
    false
}

fn start(
    mut lib: ResMut<creations::Library>,
    mut scripts: ResMut<script::Scripts>,
    mut herd: ResMut<creatures::Herd>,
    mut net: ResMut<net::Net>,
    mut toasts: ResMut<ui::Toasts>,
    only: Option<Res<game::OnlyBase>>,
    knobs: Option<Res<game::StartKnobs>>,
) {
    if let Some(knobs) = knobs {
        for (id, ks) in &knobs.0 {
            if let Some(c) = lib.list.get_mut(id) {
                c.knobs.extend(ks.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
    }
    let off: Vec<String> = match &only {
        Some(only) => lib.list.values().filter(|c| c.origin == creations::Origin::Base && !only.0.contains(&c.id)).map(|c| c.id.clone()).collect(),
        None => vec![],
    };
    let wanted = only.map(|o| o.0.clone()).unwrap_or_default();
    game::start_world_without(&mut lib, &mut scripts, &mut herd, &mut net, &mut toasts, &off, &wanted);
    boot::mark("creations started");
}

#[cfg(test)]
mod site;
#[cfg(test)]
mod tests;
