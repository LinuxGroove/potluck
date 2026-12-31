//! The Potluck game.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use bevy::light::atmosphere::ScatteringMedium;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowResolution};

use potluck::*;

/// How frames reach the screen in play: waiting for the screen (vsync),
/// except where the game draws on another graphics card than the desktop's
/// (laptops that hand each frame to another chip for the screen, like the
/// p16g3). There plain vsync missed many refreshes, 35 to 46 fps where
/// mailbox holds 60, so `pick_present` switches to mailbox once the card is
/// known: the screen shows the newest finished frame at each refresh and the
/// game never waits. Mailbox draws as many frames as it can, so on the
/// desktop's own card it takes all of it and the desktop can't keep up (on
/// amd-halo the window stopped updating until it lost focus).
fn smooth_present() -> PresentMode {
    if cfg!(target_os = "linux") { PresentMode::Fifo } else { PresentMode::AutoVsync }
}

/// Play's window, which `pick_present` and `full_screen` look after (the
/// tools draw at their own size and pace).
#[derive(Resource)]
struct PlayWindow {
    /// The present mode is still to be chosen.
    pick: bool,
}

/// Switches play to mailbox once the graphics card is known, if no screen is
/// plugged into it (`smooth_present`).
fn pick_present(
    mut play: ResMut<PlayWindow>,
    info: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let (Some(info), Ok(mut window)) = (info, windows.single_mut()) else { return };
    play.pick = false;
    if drawn_off_screen(&info) {
        info!("{} has no screen of its own, so frames go to the screen by mailbox", info.name);
        window.present_mode = PresentMode::Mailbox;
    }
}

/// Puts the usual present mode back once the splash is on the screen (or has
/// gone), and has `pick_present` look at the card then.
fn back_to_vsync(splash: Query<&splash::Splash>, mut play: ResMut<PlayWindow>, mut windows: Query<&mut Window, With<PrimaryWindow>>, mut done: Local<bool>) {
    if *done || !splash.single().map_or(true, |s| s.seen()) {
        return;
    }
    *done = true;
    play.pick = true;
    if let Ok(mut window) = windows.single_mut() {
        window.present_mode = smooth_present();
    }
}

/// Whether the game draws on a graphics card with no screen plugged in while
/// another card has one, from the connectors in /sys/class/drm.
#[cfg(target_os = "linux")]
fn drawn_off_screen(info: &bevy::render::renderer::RenderAdapterInfo) -> bool {
    use std::path::Path;
    // software renderers (lavapipe) have no PCI vendor id
    if info.vendor > 0xffff {
        return false;
    }
    let drm = Path::new("/sys/class/drm");
    let id = |p: &Path| std::fs::read_to_string(p).ok().and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok());
    let mut showing = Vec::new();
    for e in std::fs::read_dir(drm).into_iter().flatten().flatten() {
        // connectors are card1-HDMI-A-1 and the like
        let name = e.file_name().to_string_lossy().into_owned();
        let Some((card, _)) = name.split_once('-') else { continue };
        if std::fs::read_to_string(e.path().join("status")).is_ok_and(|s| s.trim() == "connected") {
            let dev = drm.join(card).join("device");
            if let (Some(v), Some(d)) = (id(&dev.join("vendor")), id(&dev.join("device"))) {
                showing.push((v, d));
            }
        }
    }
    !showing.is_empty() && !showing.contains(&(info.vendor, info.device))
}

#[cfg(not(target_os = "linux"))]
fn drawn_off_screen(_: &bevy::render::renderer::RenderAdapterInfo) -> bool {
    false
}

/// Fills the screen or plays in a window, as the setting says; F11 switches.
fn full_screen(
    keys: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<settings::Settings>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut was: Local<Option<bool>>,
) {
    if keys.just_pressed(KeyCode::F11) {
        settings.fullscreen = !settings.fullscreen;
        settings.save();
    }
    let now = settings.fullscreen;
    // the window starts as main() opened it (--windowed keeps it a window
    // until the player switches)
    if was.replace(now).is_some_and(|w| w != now)
        && let Ok(mut window) = windows.single_mut()
    {
        window.mode = if now { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed };
    }
}

// MUSIC: every Ogg file in assets/music, by name (build.rs)
include!(concat!(env!("OUT_DIR"), "/music_files.rs"));

/// The music in assets/music, built into the game (not the server) by
/// build.rs, with music.toml's credits.
fn music_tracks() -> music::Tracks {
    music::Tracks::read(include_str!("../../../assets/music/music.toml"), MUSIC).unwrap_or_else(|e| {
        warn!("{e}");
        music::Tracks::default()
    })
}

/// What the game was started with: the command line, or on Android, which has
/// none, what mobile/android read from `args.txt` (POTLUCK_ARGS).
fn launch_args() -> impl Iterator<Item = String> {
    let more = std::env::var("POTLUCK_ARGS").unwrap_or_default();
    std::env::args().chain(more.split_whitespace().map(str::to_string).collect::<Vec<_>>())
}

/// In a browser there's no command line: the page's address stands in for it,
/// `?play&lighting=low` working as `--play --lighting=low`.
pub fn main() {
    // `--test=` and `--typecheck=` check a creation in the terminal and stop,
    // with no window, so anyone with only the game can run them
    for a in launch_args() {
        if let Some(what) = a.strip_prefix("--test=") {
            std::process::exit(potluck::cli::test("potluck", what, potluck::SEED));
        }
        if let Some(what) = a.strip_prefix("--typecheck=") {
            std::process::exit(potluck::cli::typecheck("potluck", what));
        }
    }
    // a log file and a crash report in the data folder, before anything can go wrong
    boot::begin();
    crashlog::start();
    // everything that needs no window or card starts now, on threads of its own
    boot::warm(SEED);
    // NVIDIA's driver on Wayland can lose the window a few seconds in with
    // explicit sync ("Timeline acquire sync point set, but no buffer
    // committed"), so it's off unless set otherwise
    #[cfg(target_os = "linux")]
    if std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none() {
        // SAFETY: nothing else is running yet to read the environment
        unsafe { std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1") };
    }
    // Xbox Wireless Controller over Bluetooth on kernels that report it as
    // version 0x0523 (the ubuntu-core gamepad kernel). SDL's database stops at
    // 0x0522, so gilrs has no mapping, reads the right stick (ABS_Z/ABS_RZ) as
    // two "Z" axes and the game turns those into triggers. Same layout as the
    // 0x0522 entry, under the unknown version.
    #[cfg(target_os = "linux")]
    {
        const XBOX_BT_0523: &str = "050000005e040000130b000023050000,Xbox Wireless Controller,a:b0,b:b1,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,leftshoulder:b6,leftstick:b13,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b14,righttrigger:a4,rightx:a2,righty:a3,start:b11,x:b3,y:b4,platform:Linux,";
        let mut cfg = std::env::var("SDL_GAMECONTROLLERCONFIG").unwrap_or_default();
        if !cfg.is_empty() && !cfg.ends_with('\n') {
            cfg.push('\n');
        }
        cfg.push_str(XBOX_BT_0523);
        // SAFETY: nothing else is running yet to read the environment
        unsafe { std::env::set_var("SDL_GAMECONTROLLERCONFIG", cfg) };
    }
    let mut settings = settings::Settings::load();
    share::launch_ping(&settings.server);
    let args: Vec<String> = launch_args().collect();
    // what made the last game stop isn't tried again
    let let_go = if cfg!(target_os = "android") { render::recover(&settings::data_dir(), &mut settings) } else { None };
    let opt = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("--{k}=")).map(|s| s.to_string()));
    // try a lighting tier without changing the setting: --lighting=high
    if let Some(l) = opt("lighting") {
        settings.lighting = render::Tier::NAMES[render::Tier::of(&l) as usize].into();
    } else if !settings.lighting_chosen && render::intel_integrated_only() {
        // Medium's atmosphere hangs Intel's integrated graphics; the player
        // can still pick another tier in Settings
        info!("Intel integrated graphics: starting on Low lighting until you pick one in Settings");
        settings.lighting = "low".into();
    } else if !settings.lighting_chosen && render::handheld() {
        info!("A handheld: starting on Low lighting until you pick one in Settings");
        settings.lighting = "low".into();
    }
    settings.lighting_running = settings.lighting.clone();
    // a film has no waypoint names floating in the world
    if args.iter().any(|a| a.starts_with("--film=")) {
        settings.waypoint_labels = false;
    }
    // a player who never chose a look chooses one first (not in shots,
    // recordings or straight into play)
    let first_look = settings.skin.is_none() && !args.iter().any(|a| a == "--play" || a.starts_with("--shot") || a.starts_with("--demo") || a.starts_with("--look") || a.starts_with("--autoplay"));
    // and a look: --look=gardener
    if let Some(l) = opt("look").and_then(|k| skins::by_key(&k)) {
        settings.skin = Some(l.skin());
    }
    let size = opt("size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some(UVec2::new(w.parse().ok()?, h.parse().ok()?)))).unwrap_or(UVec2::new(1600, 900));
    // screenshots and recordings draw offscreen at exactly --size, in a window
    // that fits the screen; --onscreen draws a shot straight to a window of
    // that size, as play does, to measure frame rates the way players get them
    let onscreen = args.iter().any(|a| a == "--onscreen");
    let offscreen = (opt("shot").is_some() && !onscreen) || opt("demo").is_some();
    let window = if offscreen { (size.as_vec2() * (1600.0 / size.x as f32).min(900.0 / size.y as f32).min(1.0)).as_uvec2() } else { size };
    let mut resolution = WindowResolution::new(window.x, window.y);
    if onscreen {
        resolution = resolution.with_scale_factor_override(1.0);
    }
    // play fills the screen unless the setting says otherwise; --windowed or
    // --size opens a window this once
    let play = !offscreen && !onscreen;
    let windowed = args.iter().any(|a| a == "--windowed") || opt("size").is_some();
    let mode = if play && settings.fullscreen && !windowed { WindowMode::BorderlessFullscreen(MonitorSelection::Primary) } else { WindowMode::Windowed };
    let present_asked = opt("present").is_some() || args.iter().any(|a| a == "--no-vsync");
    // the splash comes up on a window that doesn't wait for the screen: with
    // vsync the first slow frames (pipelines compiling) took 0.5 to 1 s each on
    // amd-halo, 1.6 s of the wait for the splash. `back_to_vsync` puts the
    // usual mode back once it's seen
    let splash_first = play && !present_asked && !args.iter().any(|a| a == "--play" || a == "--nosplash" || a.starts_with("--look"));
    let mut app = App::new();
    // wgpu cuts graphics memory from blocks of 128 to 256 MB by default, and
    // half-used ones are memory the card gives the game that nothing uses
    // (`memory`), so ask for blocks of 8 to 64 MB; POTLUCK_GPU_BLOCKS=big
    // goes back to the big ones for measuring
    let big_blocks = std::env::var("POTLUCK_GPU_BLOCKS").is_ok_and(|v| v == "big");
    let wgpu = bevy::render::settings::WgpuSettings {
        memory_hints: if big_blocks { bevy::render::settings::MemoryHints::Performance } else { bevy::render::settings::MemoryHints::MemoryUsage },
        // the Pixel 11's PowerVR driver aborts the game while it builds the
        // shaders for culling on the graphics chip (bevyengine/bevy#25788;
        // Bevy leaves them out on the Pixel 10 by its exact name). Without
        // this feature Bevy never makes them, on any phone.
        disabled_features: cfg!(target_os = "android").then_some(bevy::render::settings::WgpuFeatures::INDIRECT_FIRST_INSTANCE),
        ..default()
    };
    app.add_plugins(DefaultPlugins.set(bevy::render::RenderPlugin { render_creation: wgpu.into(), ..default() }).set(bevy::log::LogPlugin { custom_layer: crashlog::layer, ..default() }).set(WindowPlugin {
        primary_window: Some(Window {
            title: "Potluck".into(),
            resolution,
            // the web page's own canvas, as big as its box
            mode,
            // --latency=N lets N frames queue for the screen (2 unless asked)
            desired_maximum_frame_latency: opt("latency").and_then(|n| n.parse().ok()).and_then(std::num::NonZero::new),
            // --no-vsync to see how fast a card really draws; the tools draw
            // offscreen at their own pace, so they never wait for the screen;
            // --present=immediate|mailbox|fifo|relaxed asks for one mode
            present_mode: match opt("present").as_deref() {
                Some("immediate") => PresentMode::Immediate,
                Some("mailbox") => PresentMode::Mailbox,
                Some("fifo") => PresentMode::Fifo,
                Some("relaxed") => PresentMode::FifoRelaxed,
                _ if offscreen || splash_first || args.iter().any(|a| a == "--no-vsync") => PresentMode::AutoNoVsync,
                _ => smooth_present(),
            },
            ..default()
        }),
        ..default()
    }));
    sim(&mut app, SEED);
    boot::mark("window and card");
    app.add_plugins((MaterialPlugin::<render::WaterMaterial>::default(), made::MadePlugin));
    render::add_menu_blur(&mut app);
    render::murk::add(&mut app);
    render::fall::add(&mut app);
    render::holo::add(&mut app);
    render::add_rim(&mut app);
    render::add_leaves(&mut app);
    if offscreen {
        app.insert_resource(OffscreenSize(size));
    }
    if play {
        // (until the splash is seen, the present mode is the splash's own)
        app.insert_resource(PlayWindow { pick: !present_asked && !splash_first })
            .add_systems(Update, (pick_present.run_if(|p: Res<PlayWindow>| p.pick), full_screen, back_to_vsync.run_if(move || splash_first)));
    }
    #[cfg(feature = "raytracing")]
    if render::Tier::of(&settings.lighting) == render::Tier::Ultra {
        // checks the graphics card itself, and stays idle on one that can't ray trace
        app.add_plugins(bevy::solari::SolariPlugins).add_systems(PostUpdate, (render::raytrace_meshes, render::untrace_hidden).chain());
        // the ray tracer binds each vertex slab whole, and some cards bind at most 128 MiB
        use bevy::render::{mesh::allocator::MeshAllocatorSettings, slab_allocator::SlabAllocatorSettings};
        let slabs = SlabAllocatorSettings { max_slab_size: 64 << 20, large_threshold: 32 << 20, ..default() };
        app.sub_app_mut(bevy::render::RenderApp).insert_resource(MeshAllocatorSettings { slab_allocator_settings: slabs, ..default() });
    }
    let skin_sync = settings.skin_sync;
    app.insert_resource(music_tracks())
        .insert_resource(settings.clone())
        .init_resource::<discover::Covers>()
        .init_resource::<input::Controls>()
        .init_resource::<player::Me>()
        .init_resource::<hitfx::HitBoxes>()
        .init_resource::<hitfx::Hurt>()
        .init_resource::<hitfx::Reds>()
        .init_resource::<hitfx::HurtPeople>()
        .init_resource::<hitfx::RedRims>()
        .init_resource::<mesh::ChunkEntities>()
        .init_resource::<mesh::cull::Culling>()
        .init_resource::<render::Eye>()
        .init_resource::<render::Zoom>()
        .init_resource::<mesh::MeshFocus>()
        .init_resource::<mesh::Cover>()
        .init_resource::<mesh::View>()
        .init_resource::<creatures::PartMaterials>()
        .init_resource::<creatures::Bounce>()
        .init_resource::<held::HeldLooks>()
        .init_resource::<worn::WornLooks>()
        .init_resource::<skins::Mirror>()
        .init_resource::<render::Wet>()
        .init_resource::<ui::Labels>()
        .insert_resource(waypoints::Waypoints::load())
        .init_resource::<waypoints::Travel>()
        .init_resource::<map::MapView>()
        .init_resource::<map::ScreenSize>()
        .init_resource::<map::MapImage>()
        .add_systems(Startup, ((ui::fonts, setup, ui::spawn_hud, ui::spawn_effects, vitals::spawn, map::spawn_hud, map::spawn_map, chat::spawn_feed, waypoints::spawn_fade, hitfx::spawn_vignette).chain(), render::motes::setup, render::fall::setup))
        .add_systems(PreUpdate, input::triggers_from_axes.before(bevy::input::InputSystems))
        .add_systems(PreUpdate, input::touch_moves_cursor.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus))
        .add_systems(PostStartup, map::palette)
        .add_systems(Update, ui::drop_outside.after(ui::menu_input).before(game::do_acts))
        .add_plugins((stage::view::add, stage::tune::add))
        .init_resource::<party::Line>()
        .add_systems(Update, (party::tick.after(chat::acts).before(worlds::acts), (video::keep, video::acts, arcade::acts, arcade::wait, numbers::acts, film::acts, shop::acts).chain().after(party::tick).before(worlds::acts), party::acts.after(worlds::acts).before(game::do_acts), party::corner))
        .add_systems(Update, input::trace_pointer)
        .init_resource::<film::Film>()
        .init_resource::<crew::Crew>()
        .init_resource::<record::Record>()
        .add_systems(Update, (crew::step.after(film::fly).before(player::place_camera),
            crew::thin.after(crew::step), film::sync.after(crew::step), record::capture, record::finished))
        .add_systems(Update, (film::fly.after(input::read).before(ui::menu_input).before(player::place_camera), film::says))
        .add_systems(PostUpdate, film::hide.before(bevy::ui::UiSystems::Prepare))
        // whose screen it is, before any of Potluck's parts draw (which are `after(Sim)`)
        .add_systems(Update, (arrange::carry.before(ui::menu_input), arrange::keep.after(game::do_acts)).before(hud::decide))
        .add_systems(Update, hud::decide.after(Sim).before(ui::update_hud).before(ui::next_goal).before(ui::update_effects).before(vitals::update).before(held::mine).before(map::draw_hud))
        .add_systems(Update, (hud::draw::standing, hud::draw::own_screen, hud::draw::update).chain().after(hud::decide).after(map::refresh))
        .add_systems(
            Update,
            (
                (
                    input::read,
                    keyboard::input,
                    ui::menu_input,
                    ui::draw::picker::input,
                    map::screen_size,
                    map::map_input,
                    ui::menu_owns,
                    map::map_acts,
                    chat::acts,
                    (photos::cover, game::do_acts).chain(),
                    map::fill,
                    chat::fill,
                    ui::draw_menu,
                    ui::draw::cursor_stack,
                    ui::draw::picker::draw,
                    (photos::take, discover::ask, discover::covers, streamer::keep).chain(),
                    skins::mirror,
                    painter::paint,
                    painter::mark_box,
                )
                    .chain(),
                (player::look, player::walk, game::title_view, game::interact, player::build, player::settle_plants, player::settle_torches, map::keys, chat::keys, waypoints::follow_world, waypoints::travel).chain(),
            )
                .chain()
                .before(Sim),
        )
        .add_systems(
            Update,
            (
                (net::client_net, net::lan_list, game::riding, creatures::ride, player::place_camera).chain(),
                (focus_mesh, view_distance, mesh::show, mesh::seasons, mesh::remesh, mesh::cull::cull, render::far::follow).chain(),
                ((render::sky, skins::mirror_lens, render::zoom, render::cave_air, render::murk::follow, render::wet).chain(), render::clouds::drift, render::dome::follow, render::stars::turn, (render::rainbow::follow, render::aurora::glow), (render::lanterns, held::hand_light, skins::mirror_light, render::flicker).chain(), render::motes::motes, (creatures::draw, breath::draw, creatures::draw_ropes).chain(), creatures::hide_for_mirror, (net::draw_players, net::draw_me, creatures::people, held::mine, held::hands, worn::wear).chain(), (holders::draw, holders::lids, signview::held_board), game::labels, (ui::update_hud, ui::next_goal), ui::update_effects, vitals::update, (ui::cursor, ui::pause_on_blur, hitfx::tint_hurt, hitfx::tint_people, hitfx::cracks, hitfx::vignette), ui::outline, hitfx::toggle_boxes, hitfx::draw_boxes, hitfx::flashes),
                (map::refresh, map::draw_hud, map::make_room, map::draw_map, chat::draw_feed, keyboard::draw, tagpass::draw_walls, story::draw),
            )
                .chain()
                .after(Sim),
        );
    // what it holds in memory, logged on quitting (and every so often with
    // --memory[=seconds] or POTLUCK_MEMORY=seconds)
    memory::add(&mut app, &args);
    // playing by touch: phones and tablets, or --touch to try it with a mouse
    touch::add(&mut app, &args);
    if let Some(was) = let_go {
        info!("The last game stopped on {was} lighting: back to Low");
        app.insert_resource(render::LetGo(was));
    }
    // where a frame's time goes, logged with a shot: --timings
    if args.iter().any(|a| a == "--timings") {
        app.add_plugins((bevy::diagnostic::FrameTimeDiagnosticsPlugin::default(), bevy::render::diagnostic::RenderDiagnosticsPlugin));
        render::timings::add(&mut app);
    }
    // tags' pictures, lit with the block atlas's ambient curve
    app.add_systems(Startup, tags::setup.after(setup));
    // the giant Potluck tag over the Lobby plaza (skytag.rs)
    app.add_systems(Update, skytag::show.after(Sim));
    // the LinuxGroove splash, over everything while the game starts: not for
    // shots, recordings, straight into play or --nosplash
    if play && !args.iter().any(|a| a == "--play" || a == "--nosplash" || a.starts_with("--look")) {
        splash::add(&mut app);
    }
    if let Some(game) = opt("autoplay") {
        // a window that plays a mini game by itself: --autoplay=bedwars --name=Ada --join=ws://host:port
        let opts = autoplay::Options {
            goals: opt("goals"),
            control: opt("control"),
            groups: opt("groups").map(|g| g.split(',').map(str::to_string).collect()).unwrap_or_default(),
            world: opt("world"),
            fps: opt("fps").and_then(|f| f.parse().ok()),
        };
        autoplay::add(&mut app, &game, opt("name").unwrap_or_else(|| "Player".into()), opt("record"), opts);
        // --clean: just the world, for filming (no HUD, minimap, toasts, chat or held item)
        if args.iter().any(|a| a == "--clean") {
            app.add_systems(PostUpdate, (|mut q: Query<&mut Visibility, Or<(With<ui::Hud>, With<map::Minimap>, With<held::InView>, With<ui::ToastBox>, With<chat::Feed>)>>| {
                for mut v in &mut q {
                    v.set_if_neq(Visibility::Hidden);
                }
            })
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
            app.add_systems(Startup, |mut gizmos: ResMut<GizmoConfigStore>| gizmos.config_mut::<DefaultGizmoConfigGroup>().0.enabled = false);
        }
    }
    // --code=N8GT-3WFA, or a potluck://c/CODE or potluck://join/ADDRESS link (the website's Open in Potluck buttons)
    if opt("join").is_none() && !args.iter().any(|a| a == "--play") {
        if let Some(act) = share::link_act(&args) {
            // a link goes straight in, so the world's creations start with the first frame
            app.world_mut().remove_resource::<boot::LateStart>();
            app.add_systems(PostStartup, move |mut acts: ResMut<ui::Acts>| acts.0.push(act.clone()));
        }
    }
    if let Some(addr) = opt("join") {
        // --join=ws://host:port goes straight into a friend's world
        app.world_mut().remove_resource::<boot::LateStart>();
        app.add_systems(PostStartup, move |mut acts: ResMut<ui::Acts>| acts.0.push(ui::Act::JoinAddress(addr.clone())));
    } else if args.iter().any(|a| a == "--play") {
        app.add_systems(PostStartup, |mut acts: ResMut<ui::Acts>| acts.0.push(ui::Act::PlayAlone));
    } else if skin_sync && !first_look {
        // a device that keeps its look with the account asks which it wears now
        app.add_systems(PostStartup, |mut acts: ResMut<ui::Acts>| acts.0.push(ui::Act::SyncSkin));
    } else if first_look {
        // the first time the game starts, birthday, linking and a look come before anything else
        app.add_systems(PostStartup, |mut acts: ResMut<ui::Acts>| acts.0.push(ui::Act::FirstRun));
    }
    // for trying the camera crew and recorder: --play --filmtest=SECONDS [--filmquality=1080x60] [--filmnorecord]
    if let Some(secs) = opt("filmtest").and_then(|s| s.parse::<f32>().ok()) {
        filmtest::add(&mut app, secs, opt("filmquality"), !args.iter().any(|a| a == "--filmnorecord"), args.iter().any(|a| a == "--filmforest"), !args.iter().any(|a| a == "--filmnocrew"));
    }
    // a scripted play-through, recorded: --demo=DIR [--size=1280x720]
    if let Some(dir) = opt("demo") {
        let film = opt("film").and_then(|f| f.split_once(':').map(|(n, p)| (n.to_string(), p.to_string())));
        let rate = opt("fps").and_then(|v| v.parse().ok()).unwrap_or(30);
        demo::add(&mut app, dir.into(), size, args.iter().any(|a| a == "--walkcast"), film, rate);
        // --hud leaves the screen's furniture on in a film; otherwise just the world
        if args.iter().any(|a| a.starts_with("--film=")) && !args.iter().any(|a| a == "--hud") {
            let hand = args.iter().any(|a| a == "--hand");
            app.add_systems(PostUpdate, (move |mut q: Query<(&mut Visibility, Has<held::InView>), Or<(With<ui::Hud>, With<map::Minimap>, With<held::InView>, With<ui::ToastBox>, With<chat::Feed>)>>| {
                for (mut v, in_hand) in &mut q {
                    if !(in_hand && hand) {
                        v.set_if_neq(Visibility::Hidden);
                    }
                }
            })
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
            app.add_systems(Startup, |mut gizmos: ResMut<GizmoConfigStore>| gizmos.config_mut::<DefaultGizmoConfigGroup>().0.enabled = false);
        }
        // --weather=rain:0.8 and --season=winter:0.5 hold the sky that way in a film too
        if opt("weather").is_some() || opt("season").is_some() || opt("rainbow").is_some() || opt("lights").is_some() {
            // high summer unless said, so only the weather shows
            let mut held = sky::Sky { season: sky::Season::Summer, progress: 0.5, ..default() };
            if let Some(w) = opt("weather") {
                let mut it = w.split(':');
                held.kind = it.next().and_then(sky::Kind::named).unwrap_or_default();
                held.strength = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.8);
                if let Some(wind) = it.next() {
                    let v: Vec<f32> = wind.split(',').filter_map(|n| n.parse().ok()).collect();
                    held.wind = [v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)];
                }
            }
            if let Some(s) = opt("season") {
                let mut it = s.split(':');
                held.season = it.next().and_then(sky::Season::named).unwrap_or_default();
                held.progress = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.5);
            }
            // --lights brings out the northern lights
            if opt("lights").is_some() {
                held.lights = 1.0;
            }
            // --rainbow=x,y,z,heading puts a rainbow's foot there
            if let Some(b) = opt("rainbow") {
                let v: Vec<f32> = b.split(',').filter_map(|n| n.parse().ok()).collect();
                if v.len() >= 3 {
                    held.bow = [v[0], v[1], v[2], v.get(3).copied().unwrap_or(0.0), 1.0];
                }
            }
            let held = held.tidy();
            app.add_systems(Update, (move |mut w: ResMut<sky::Weather>| {
                if w.sky != held {
                    w.sky = held;
                    w.settle();
                }
            }).after(Sim));
        }
    }
    // a screenshot: --shot=out.png [--after=8] [--at=x,y,z,yaw,pitch] [--time=0.5] [--screen=inside]
    // (a y of 0 or less is that far above the ground: --at=186,-1.5,286,0,-5,
    // unless --exact takes it as it is, for caves; --put=x,y,z,Block puts one down;
    // --at=creature looks a creature in the face, --at=creature:2 the third,
    // --at=creature:hens the hen least hidden, from whichever side is clearest;
    // --person[=look] stands a player in view, in one of the four looks;
    // --clean hides the HUD and the hand)
    if let Some(path) = opt("shot") {
        let after: f32 = opt("after").and_then(|v| v.parse().ok()).unwrap_or(8.0);
        let at: Option<Vec<f32>> = opt("at").map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect());
        let tod: Option<f32> = opt("time").and_then(|v| v.parse().ok());
        let screen = opt("screen");
        let creature = opt("at").and_then(|a| a.strip_prefix("creature").map(|n| n.trim_start_matches(':').to_string()));
        // --person[=look] stands a player a few blocks ahead, facing you
        // (in a look by its key or number, or the Rambler); several, side by
        // side, with --person=rambler,gardener or --person=all
        let person: Vec<skins::Look> = args.iter().find(|a| a.starts_with("--person")).map(|a| {
            let k = a.strip_prefix("--person=").unwrap_or("");
            if k == "all" {
                return skins::LOOKS.to_vec();
            }
            let one = |k: &str| skins::by_key(k).or_else(|| k.parse::<usize>().ok().and_then(|n| skins::LOOKS.get(n)).cloned()).unwrap_or_else(|| skins::LOOKS[0].clone());
            k.split(',').map(one).collect()
        }).unwrap_or_default();
        // --lines puts a few lines of chat on the screen, as friends might say
        let lines = args.iter().any(|a| a == "--lines");
        let exact = args.iter().any(|a| a == "--exact");
        // --face=90 turns the --person that many degrees from facing you
        let face: f32 = opt("face").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        // --dist=5 stands the --person that many blocks off (2.4 unless asked)
        let dist: f32 = opt("dist").and_then(|v| v.parse().ok()).unwrap_or(2.4);
        // --clean leaves out the HUD, the map and what's in hand (a picture
        // of the world alone); --hand keeps what's in hand, and its light
        let clean = args.iter().any(|a| a == "--clean");
        let hand = args.iter().any(|a| a == "--hand");
        // --hold=Torch puts a thing in hand (and the --person's); --hold=
        // empties the hand
        let hold = opt("hold").map(|n| items::by_name(&n).unwrap_or(0));
        // --swing=strike:0.3 (or use:0.5) holds what's in hand that far
        // through a swing, in the view and on bodies
        if let Some(sw) = opt("swing") {
            let (kind, p) = sw.split_once(':').unwrap_or(("strike", sw.as_str()));
            let kind = if kind == "use" { held::Swing::Use } else { held::Swing::Strike };
            app.insert_resource(held::StillSwing(kind, p.parse::<f32>().unwrap_or(0.3).clamp(0.0, 1.0)));
        }
        // --pump=0.25 holds the view's arms that far through a sprint's pump
        if let Some(p) = opt("pump") {
            app.insert_resource(held::StillPump(p.parse::<f32>().unwrap_or(0.25).clamp(0.0, 1.0)));
        }
        // --clip=run:0.4 holds every person that far through a clip
        if let Some(c) = opt("clip") {
            let (name, at) = c.split_once(':').unwrap_or((c.as_str(), "0"));
            app.insert_resource(potluck::anim::StillClip(name.to_string(), at.parse().unwrap_or(0.0)));
        }
        // --wear="Iron helmet,Iron coat,Iron leggings,Iron boots,Shield" dresses the --person
        let wear = opt("wear").map(|list| {
            let mut w = [0; 5];
            for (i, n) in list.split(',').enumerate().take(5) {
                w[i] = items::by_name(n.trim()).unwrap_or(0);
            }
            w
        });
        // --put=x,y,z,Torch;x,y,z,Glowcap puts blocks down first (lights in a cave)
        if let Some(list) = opt("put") {
            let puts: Vec<(IVec3, blocks::BlockId)> = list
                .split(';')
                .filter_map(|p| {
                    let v: Vec<&str> = p.split(',').collect();
                    let n = |i: usize| v.get(i)?.trim().parse::<i32>().ok();
                    Some((IVec3::new(n(0)?, n(1)?, n(2)?), blocks::by_name(v.get(3)?.trim())?))
                })
                .collect();
            app.insert_resource(Puts(puts));
            app.add_systems(Update, put_blocks.before(Sim));
        }
        // --weather=rain[:0.8[:wind_x,wind_z]] holds the sky that way, settled,
        // and --season=autumn[:0.5] the season and how far through it
        if opt("weather").is_some() || opt("season").is_some() || opt("rainbow").is_some() || opt("lights").is_some() {
            // high summer unless said, so only the weather shows
            let mut held = sky::Sky { season: sky::Season::Summer, progress: 0.5, ..default() };
            if let Some(w) = opt("weather") {
                let mut it = w.split(':');
                held.kind = it.next().and_then(sky::Kind::named).unwrap_or_default();
                held.strength = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.8);
                if let Some(wind) = it.next() {
                    let v: Vec<f32> = wind.split(',').filter_map(|n| n.parse().ok()).collect();
                    held.wind = [v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)];
                }
            }
            if let Some(s) = opt("season") {
                let mut it = s.split(':');
                held.season = it.next().and_then(sky::Season::named).unwrap_or_default();
                held.progress = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.5);
            }
            // --lights brings out the northern lights
            if opt("lights").is_some() {
                held.lights = 1.0;
            }
            // --rainbow=x,y,z,heading puts a rainbow's foot there
            if let Some(b) = opt("rainbow") {
                let v: Vec<f32> = b.split(',').filter_map(|n| n.parse().ok()).collect();
                if v.len() >= 3 {
                    held.bow = [v[0], v[1], v[2], v.get(3).copied().unwrap_or(0.0), 1.0];
                }
            }
            let held = held.tidy();
            app.add_systems(Update, (move |mut w: ResMut<sky::Weather>| {
                if w.sky != held {
                    w.sky = held;
                    w.settle();
                }
            }).after(Sim));
        }
        // --view=back or --view=front puts the camera round the player (F5's views)
        let eyes = match opt("view").as_deref() {
            Some("back") => player::View::Back,
            Some("front") => player::View::Front,
            _ => player::View::First,
        };
        app.insert_resource(Shot { eyes, path, after, at, exact, face, dist, tod, screen, creature, person, hold, wear, lines, view: None, stepped: false, done: false, frames: 0 });
        app.add_systems(Update, shot.after(Sim));
        if std::env::var("POTLUCK_SHOT_STAGE").is_ok() {
            app.add_systems(Update, shot_stage.after(Sim));
        }
        if clean {
            // a panel (the Green's welcome) would cover the picture
            app.add_systems(Update, (|mut me: ResMut<player::Me>, mut focus: ResMut<ui::Focus>| {
                if me.panel.take().is_some() && focus.screen == ui::Screen::Panel {
                    focus.go(ui::Screen::Playing);
                }
            })
            .after(Sim));
            app.add_systems(PostUpdate, (move |mut q: Query<(&mut Visibility, Has<held::InView>), Or<(With<ui::Hud>, With<map::Minimap>, With<held::InView>)>>| {
                for (mut v, in_hand) in &mut q {
                    if !(in_hand && hand) {
                        v.set_if_neq(Visibility::Hidden);
                    }
                }
            })
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
        }
        // no outline round the block in the crosshair
        app.add_systems(Startup, |mut gizmos: ResMut<GizmoConfigStore>| gizmos.config_mut::<DefaultGizmoConfigGroup>().0.enabled = false);
    }
    app.run();
}

/// Blocks a shot puts down (`--put`).
#[derive(Resource)]
struct Puts(Vec<(IVec3, blocks::BlockId)>);

fn put_blocks(puts: Res<Puts>, mut voxels: ResMut<world::Voxels>) {
    for &(p, b) in &puts.0 {
        if voxels.has(world::key_of(p.x, p.z)) && voxels.at(p) != b {
            voxels.set(p, b);
        }
    }
}

/// The size the tools draw at, offscreen.
#[derive(Resource)]
struct OffscreenSize(UVec2);

#[derive(Resource)]
struct Shot {
    /// The camera's view of the player.
    eyes: player::View,
    path: String,
    after: f32,
    at: Option<Vec<f32>>,
    /// `at`'s height as it is, even at 0 or below (caves).
    exact: bool,
    face: f32,
    /// How far off a --person stands.
    dist: f32,
    tod: Option<f32>,
    screen: Option<String>,
    /// Which creature to look in the face, counting by id, or the first of a creation's.
    creature: Option<String>,
    /// Players to stand in view, side by side in their looks, until they're placed.
    person: Vec<skins::Look>,
    hold: Option<items::Thing>,
    /// What the person wears: head, body, legs, feet and arm.
    wear: Option<[items::Thing; 5]>,
    /// Lines of chat to show.
    lines: bool,
    /// The creature looked at and which of `SHOT_VIEWS` it's seen from.
    view: Option<(u64, usize)>,
    /// Whether creatures on the same spot as it have stepped aside.
    stepped: bool,
    done: bool,
    /// Frames drawn in the last three seconds before the picture, for the frame rate.
    frames: u32,
}

/// The sides a creature is looked at from, in degrees round from its face.
const SHOT_TURNS: [f32; 10] = [0.0, 35.0, -35.0, 70.0, -70.0, 110.0, -110.0, 150.0, -150.0, 180.0];
/// How far off and how much higher than usual: as usual, closer, and from above.
const SHOT_STANDS: [(f32, f32); 3] = [(1.0, 0.0), (0.65, 0.0), (1.0, 1.6)];
/// Every view a creature shot tries: each stand from each side.
const SHOT_VIEWS: usize = SHOT_TURNS.len() * SHOT_STANDS.len();

/// Where to stand to look at a creature from one of `SHOT_VIEWS`: the eye,
/// the yaw and pitch, and how much of it is hidden (0 to 1) from there, by
/// blocks or other creatures, by rays to five points on it. Small creatures
/// are looked down on from at least a block up, so grass doesn't hide them.
fn shot_view(herd: &creatures::Herd, voxels: &world::Voxels, id: u64, view: usize) -> Option<(Vec3, f32, f32, f32)> {
    let b = herd.bodies.get(&id)?;
    let (turn, (far_by, lift)) = (SHOT_TURNS[view % SHOT_TURNS.len()], SHOT_STANDS[view / SHOT_TURNS.len()]);
    let (lo, hi) = b.bounds();
    let middle = b.pos + Quat::from_rotation_y(b.yaw) * ((lo + hi) / 2.0);
    // creatures face -z, turned by their yaw; stand a few blocks off, a little above
    let dir = Quat::from_rotation_y(b.yaw + turn.to_radians()) * Vec3::NEG_Z;
    let reach = (1.5 + b.reach() * 1.8) * far_by;
    let eye = b.pos + dir * reach + Vec3::Y * ((b.half.y * 1.1).max(1.0) + lift);
    let to = middle - eye;
    let yaw = dir.x.atan2(dir.z);
    let pitch = to.y.atan2(to.xz().length());
    let walls = |p: Vec3| matches!(blocks::shape(voxels.get(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)), blocks::Shape::Solid | blocks::Shape::Cutout | blocks::Shape::Model);
    if walls(eye) {
        return Some((eye, yaw, pitch, 1.0));
    }
    let size = (hi - lo) * 0.3;
    let side = Vec3::new(-dir.z, 0.0, dir.x);
    let points = [middle, middle + Vec3::Y * size.y, middle - Vec3::Y * size.y, middle + side * size.x.max(size.z), middle - side * size.x.max(size.z)];
    let hidden = points
        .iter()
        .filter(|&&p| {
            let ray = (p - eye).normalize_or_zero();
            let far = b.ray(eye, ray).unwrap_or((p - eye).length());
            (0..(far / 0.1) as usize).any(|i| walls(eye + ray * (i as f32 * 0.1)))
                || herd.bodies.iter().any(|(&other, o)| other != id && o.ray(eye, ray).is_some_and(|t| t < far))
        })
        .count();
    Some((eye, yaw, pitch, hidden as f32 / points.len() as f32))
}

/// A dev aid for pictures of bodies that only a fight brings out:
/// `POTLUCK_SHOT_STAGE="gloam:The Hollow Warden@x,z,yaw[,lift];..."` stands each
/// creature of that creation's kinds there, once the world is up, outside
/// the creation's own code (no handlers, so it only stands and plays its
/// clip). Its clip is `POTLUCK_SHOT_CLIP`'s name if one is set.
fn shot_stage(time: Res<Time>, scripts: Res<script::Scripts>, mut herd: ResMut<creatures::Herd>, voxels: Res<world::Voxels>, mut done: Local<bool>) {
    if *done || time.elapsed_secs() < 2.0 {
        return;
    }
    *done = true;
    let Ok(list) = std::env::var("POTLUCK_SHOT_STAGE") else { return };
    for item in list.split(';').filter(|i| !i.is_empty()) {
        let Some((creation, rest)) = item.split_once(':') else { continue };
        let Some((kind, place)) = rest.split_once('@') else { continue };
        let n: Vec<f32> = place.split(',').filter_map(|v| v.parse().ok()).collect();
        let Some(def) = scripts.vms.get(creation).and_then(|vm| vm.kinds.iter().find(|k| k.name == kind)) else {
            eprintln!("no kind {kind} in {creation}");
            continue;
        };
        if n.len() < 2 {
            continue;
        }
        // a fourth number lifts it that far off the ground, for a flyer
        let y = voxels.top(n[0].floor() as i32, n[1].floor() as i32) as f32 + 1.0 + n.get(3).copied().unwrap_or(0.0);
        let id = herd.spawn(creation, def, Vec3::new(n[0], y, n[1]));
        if let Some(b) = herd.bodies.get_mut(&id) {
            // a kind the creation has no handlers for: it stands, and its pictures are the creation's
            b.kind = format!("{kind} (on show)");
            b.yaw = n.get(2).copied().unwrap_or(0.0).to_radians();
            b.parts = def.parts.clone();
            b.clip = std::env::var("POTLUCK_SHOT_CLIP").ok().filter(|c| !c.is_empty()).or(def.clip.clone());
            // POTLUCK_SHOT_STATIC leaves the body as built, with no clips
            if std::env::var("POTLUCK_SHOT_STATIC").is_ok() {
                b.speed = 0.0;
            }
            b.rev += 1;
        }
    }
}

fn shot(
    mut commands: Commands,
    time: Res<Time>,
    mut s: ResMut<Shot>,
    mut me: ResMut<player::Me>,
    mut clock: ResMut<render::Clock>,
    mut focus: ResMut<ui::Focus>,
    mut info: ResMut<ui::WorldInfo>,
    mut herd: ResMut<creatures::Herd>,
    mut voxels: ResMut<world::Voxels>,
    off: Option<Res<render::Offscreen>>,
    diagnostics: Option<Res<bevy::diagnostic::DiagnosticsStore>>,
    frames: Option<Res<render::timings::Shared>>,
    mut exit: MessageWriter<AppExit>,
    mut chat: ResMut<chat::Chat>,
    mut sharing: ResMut<net::Net>,
    mut settings: ResMut<settings::Settings>,
) {
    use bevy::render::view::screenshot::save_to_disk;
    if let Some(t) = s.tod {
        clock.time = t;
        clock.running = false;
    }
    if let Some(at) = &s.at {
        if at.len() >= 5 {
            // a height of 0 or less is above the ground there: -1.5 stands 1.5 up,
            // moved to the nearest spot clear of trunks and leaves (forests)
            let (mut x, mut z) = (at[0], at[2]);
            let y = if at[1] <= 0.0 && !s.exact {
                let up = (-at[1]).ceil() as i32 + 1;
                // the ground itself: down through leaves, trunks and plants
                let ground = |x: i32, z: i32| {
                    let mut t = voxels.top(x, z);
                    while t > -100 && {
                        let b = voxels.get(x, t, z);
                        blocks::is_log(b) || blocks::is_leaves(b) || blocks::shape(b) == blocks::Shape::Cross
                    } {
                        t -= 1;
                    }
                    t
                };
                // open air round the eye too: leaf fins reach past their blocks
                let clear = |x: i32, z: i32| {
                    (-2..=2).all(|dx| {
                        (-2..=2).all(|dz| {
                            let t = ground(x + dx, z + dz);
                            (1..=up + 1).all(|d| {
                                let b = voxels.get(x + dx, t + d, z + dz);
                                b == blocks::AIR || blocks::shape(b) == blocks::Shape::Cross
                            })
                        })
                    })
                };
                let (cx, cz) = (x.floor() as i32, z.floor() as i32);
                if let Some((dx, dz)) = (0..=14i32)
                    .flat_map(|r| (-r..=r).flat_map(move |dx| (-r..=r).map(move |dz| (dx, dz))).filter(move |&(dx, dz)| dx.abs().max(dz.abs()) == r))
                    .find(|&(dx, dz)| clear(cx + dx, cz + dz))
                {
                    x += dx as f32;
                    z += dz as f32;
                }
                ground(x.floor() as i32, z.floor() as i32) as f32 + 1.0 - at[1]
            } else {
                at[1]
            };
            me.pos = Vec3::new(x, y, z);
            me.vel = Vec3::ZERO;
            me.yaw = at[3].to_radians();
            me.pitch = at[4].to_radians();
            me.flying = true;
            me.view = s.eyes;
        }
    }
    if let Some(n) = s.creature.clone() {
        let mut ids: Vec<_> = herd.bodies.iter().filter(|(_, b)| n.parse::<usize>().is_ok() || n.is_empty() || b.creation == n).map(|(id, _)| *id).collect();
        ids.sort();
        // a number is the nth of them all; a name is any of that creation's
        let ids = match n.parse::<usize>() {
            Ok(i) => ids.get(i).copied().into_iter().collect(),
            Err(_) => ids,
        };
        // the Green's helpers all start on one spot, and stand still while
        // a player's near: the others there step aside, once
        if let Some(at) = ids.first().and_then(|id| herd.bodies.get(id)).map(|b| b.pos).filter(|_| !s.stepped && time.elapsed_secs() > 2.0) {
            s.stepped = true;
            let crowd: Vec<u64> = herd.bodies.iter().filter(|(o, b)| !ids.contains(o) && b.pos.xz().distance(at.xz()) < 1.2).map(|(o, _)| *o).collect();
            for (i, o) in crowd.into_iter().enumerate() {
                let a = 1.0 + i as f32 * 2.4;
                let to = at + Vec3::new(a.cos(), 0.0, a.sin()) * 2.5;
                if let Some(b) = herd.bodies.get_mut(&o) {
                    b.pos = Vec3::new(to.x, voxels.top(to.x.floor() as i32, to.z.floor() as i32) as f32 + 1.0, to.z);
                }
            }
        }
        let herd = &*herd;
        // the least hidden of every view of each of them, keeping the one
        // found while nothing hides it more, so the camera doesn't hop from
        // side to side while the picture settles
        let hidden = |id: u64, v: usize| shot_view(&herd, &voxels, id, v).map(|x| x.3).unwrap_or(1.0);
        let best = ids.iter().flat_map(|&id| (0..SHOT_VIEWS).map(move |v| (id, v))).min_by(|a, b| hidden(a.0, a.1).total_cmp(&hidden(b.0, b.1)));
        let found = match (s.view.filter(|&(id, _)| ids.contains(&id)), best) {
            (Some(kept), Some(best)) if hidden(kept.0, kept.1) <= hidden(best.0, best.1) => Some(kept),
            (_, best) => best,
        };
        s.view = found;
        if let Some((eye, yaw, pitch, _)) = found.and_then(|(id, v)| shot_view(&herd, &voxels, id, v)) {
            me.pos = eye - Vec3::Y * player::EYE;
            me.vel = Vec3::ZERO;
            me.yaw = yaw;
            me.pitch = pitch;
            me.flying = true;
        }
    }
    if let Some(h) = s.hold {
        me.slot = 0;
        me.pockets.0[0] = items::Slot { thing: h, count: 1 };
    }
    let people = std::mem::take(&mut s.person);
    let n = people.len() as f32;
    for (i, look) in people.into_iter().enumerate() {
        let fwd = Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos());
        let right = Vec3::new(me.yaw.cos(), 0.0, -me.yaw.sin());
        let mut at = me.pos + fwd * (s.dist + 0.8 * (n - 1.0)) + right * (i as f32 - (n - 1.0) / 2.0);
        at.y = voxels.top(at.x.floor() as i32, at.z.floor() as i32) as f32 + 1.0;
        commands.spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_y(me.yaw + std::f32::consts::PI + s.face.to_radians())), Visibility::default(), creatures::Person::new(&look), held::Holds(s.hold.unwrap_or(0)), worn::Wears(s.wear.unwrap_or_default())));
    }
    let t = time.elapsed_secs();
    if t > 1.0 && focus.screen == ui::Screen::Title {
        if let Some(sc) = s.screen.clone() {
            info.in_world = true;
            let id = s.creature.clone().filter(|c| !c.is_empty() && c.parse::<usize>().is_err()).or_else(|| herd.bodies.values().next().map(|b| b.creation.clone())).unwrap_or("mossback".into());
            // a page of Settings or a shelf of Creations: settings:2
            let (sc, page) = sc.split_once(':').map(|(a, b)| (a.to_string(), b.parse().unwrap_or(0))).unwrap_or((sc, 0));
            let to = match sc.as_str() {
                "inside" => ui::Screen::Inside(id.clone()),
                "tweak" => ui::Screen::Tweak(id.clone()),
                "title" => ui::Screen::Title,
                "pause" => ui::Screen::Pause,
                "map" => ui::Screen::Map,
                "chat" | "keyboard" => ui::Screen::Chat,
                "settings" => ui::Screen::Settings,
                "creations" => ui::Screen::Library,
                "blocks" => ui::Screen::Blocks,
                "market" => ui::Screen::Link,
                "question" | "board" => ui::Screen::Panel,
                "sign" | "signedit" => ui::Screen::Sign([0, 0, 0]),
                "share" => ui::Screen::ShareWorld,
                "friends" => ui::Screen::Friends,
                "friendsmade" => ui::Screen::FriendsMade,
                "worlds" => ui::Screen::Worlds(false),
                "games" | "discover" => ui::Screen::Discover(false),
                "collect" => ui::Screen::Discover(true),
                "thisworld" => ui::Screen::ThisWorld,
                "game" => ui::Screen::GamePage("bedwars".into()),
                "backpack" | "workbench" => ui::Screen::Backpack,
                "chest" => ui::Screen::Chest,
                "find" => ui::Screen::Find,
                "goals" => ui::Screen::Goals,
                "log" => ui::Screen::CommandLog,
                "logentry" => ui::Screen::LogEntry(4125),
                "logundo" => ui::Screen::LogUndo,
                "guide" => {
                    // on what makes planks, with a table beside you
                    // (POTLUCK_GUIDE=<thing>: on what makes that instead)
                    let thing = std::env::var("POTLUCK_GUIDE").unwrap_or_else(|_| "Planks".into());
                    focus.guide = items::by_name(&thing).map(|t| (t, false));
                    focus.near_table = true;
                    ui::Screen::Guide
                }
                "look" | "first" => ui::Screen::Look,
                "birthday" => ui::Screen::Age(Box::new(ui::Act::Resume)),
                "maker" | "painter" => ui::Screen::Maker,
                _ => ui::Screen::Playing,
            };
            focus.go(to);
            // POTLUCK_VITALS=health,absorb,food,saturation[,style] shows survival's bars that way
            if let Ok(v) = std::env::var("POTLUCK_VITALS") {
                let n: Vec<&str> = v.split(',').collect();
                let num = |i: usize, d: f32| n.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(d);
                settings.survival = true;
                me.health = num(0, 20.0);
                me.absorb = num(1, 0.0);
                me.absorb_left = 100.0;
                me.hurt = 9.0;
                if let Some(style) = n.get(4) {
                    settings.vitals = style.to_string();
                }
                let piece = potluck::script::Piece { text: String::new(), at: potluck::script::FOOD.into(), meter: None, icon: None, food: Some((num(2, 20.0), num(3, 0.0))) };
                me.pieces.insert(("a-shot".into(), "food".into()), piece);
            }
            focus.settings_page = page;
            focus.shelf = page;
            focus.blocks_page = page;
            if sc.starts_with("log") {
                focus.log = potluck::logpage::sample();
            }
            if sc == "look" || sc == "first" {
                // the cursor on what you wear, as Settings opens it (after the note)
                focus.sel = 1 + skins::LOOKS.iter().position(|l| l.key == settings.look().key).unwrap_or(0);
                // the first time the game starts: on the title's island
                if sc == "first" {
                    focus.first_look = true;
                    info.in_world = false;
                }
            }
            if sc == "maker" {
                // making a look from what you wear, on the page asked for: maker:1
                focus.maker = settings.look().made;
                focus.maker_page = page;
                // POTLUCK_PICK=<row>: that row on Custom, with the color picker open
                if let Some(f) = std::env::var("POTLUCK_PICK").ok().and_then(|v| v.parse::<usize>().ok()) {
                    focus.maker.set_custom(f, [200, 120, 80]);
                    focus.start_picking(f);
                }
            }
            if sc == "painter" {
                // painting a piece (POTLUCK_PIECE=hair|hat|glasses|back|neck): a few pixels laid on it
                let slot = std::env::var("POTLUCK_PIECE").ok().and_then(|k| potluck::pieces::Slot::of(&k)).unwrap_or(potluck::pieces::Slot::Hat);
                focus.maker = settings.look().made;
                focus.maker_page = 2;
                let mut d = potluck::pieces::Piece::blank(slot, "Sample", [200, 40, 60]);
                let stripe = d.letter_for([250, 220, 60]);
                if let Some(l) = stripe {
                    for face in 0..6 {
                        let (w, h) = potluck::pieces::face_pixels(d.boxes[0].size)[face];
                        for y in 0..h {
                            for x in 0..w {
                                if (x / 2 + y / 2) % 3 == 0 {
                                    d.paint(potluck::pieces::Hit { boxed: 0, face, over: false, x, y }, l);
                                }
                            }
                        }
                    }
                }
                focus.draft = Some(d);
            }
            if sc == "market" {
                // what the market would send: a sign-in link for the phone
                focus.link = Some(("https://market.potluck.linuxgroove.com/in/7QK2-M9XD-PL4F-W2HZ".into(), "Make and collect".into()));
            }
            if sc == "backpack" || sc == "workbench" || sc == "chest" {
                // a survival player's pockets, partly full, the second slot in hand
                use potluck::items::{self, Slots};
                let mut p = Slots::default();
                for (name, n) in [("Planks", 64), ("Stone pickaxe", 1), ("Cobblestone", 99), ("Oak log", 23), ("Lantern", 4), ("Wooden axe", 1), ("Coal", 17), ("Raw iron", 6), ("Raw copper", 11), ("Wheat", 12), ("Carrots", 7), ("Crystal", 3), ("Raw gold", 2), ("Raw moonsilver", 1), ("Dirt", 40), ("Stone sword", 1), ("Iron ore", 4), ("Glowcap", 5), ("Old chest", 1), ("Candle", 6), ("Glass", 16)] {
                    if let Some(t) = items::by_name(name) {
                        p.give(t, n);
                    }
                }
                me.pockets = p;
                me.slot = 1;
                focus.pockets = p;
                // on the slot in hand: the backpack's 27 come first
                focus.sel = items::POCKETS - items::HOTBAR + 1;
            }
            if sc == "backpack" || sc == "workbench" {
                // survival's grid, the backpack's 2x2 or a table's 3x3,
                // with something laid out on it
                use potluck::items;
                settings.survival = true;
                focus.craft_size = if sc == "backpack" { 2 } else { 3 };
                let laid: &[(usize, &str)] = if sc == "backpack" { &[(0, "Planks"), (1, "Planks"), (3, "Planks"), (4, "Planks")] } else { &[(0, "Stone"), (1, "Stone"), (2, "Stone"), (4, "Stick"), (7, "Stick")] };
                for (name, n) in [("Stick", 8), ("Stone", 12)] {
                    if let Some(t) = items::by_name(name) {
                        me.pockets.give(t, n);
                    }
                }
                focus.pockets = me.pockets;
                for &(cell, name) in laid {
                    if let Some(t) = items::by_name(name) {
                        focus.cells[cell] = (t, 1);
                    }
                }
                // on the result
                focus.sel = (focus.craft_size * focus.craft_size) as usize;
            }
            if sc == "worlds" {
                // the worlds kept in POTLUCK_HOME
                focus.worlds = potluck::worlds::list();
            }
            if sc == "find" {
                // the search of the chests nearby: what's in them, and where
                let list = [("Planks", 120, 3), ("Stone", 64, 5), ("Lantern", 4, 5), ("Coal", 17, 9), ("Wheat", 12, 14), ("Oak log", 40, 3)];
                let things = list.iter().map(|(n, c, _)| (n.to_string(), *c)).collect();
                let places = list.iter().map(|(_, _, d)| format!("Chest, {d} blocks east, 1 up")).collect();
                let choices = ["Planks", "Stone", "Lantern", "Coal"].iter().map(|c| c.to_string()).collect();
                me.panel = Some(potluck::script::Panel { creation: "storage".into(), ask: 4, title: "Find".into(), text: String::new(), choices, things, slots: 0, find: true, places, readable: false });
                focus.panel = me.panel.clone();
                focus.sel = 0;
            }
            if sc == "chest" {
                let things = [("Planks", 120), ("Stone", 37), ("Lantern", 4), ("Coal", 17), ("Wheat", 12)].iter().map(|(n, c)| (n.to_string(), *c)).collect();
                me.panel = Some(potluck::script::Panel { creation: id.clone(), ask: 1, title: "Chest".into(), text: String::new(), choices: vec!["Planks".into(), "Coal".into()], things, slots: 12, find: false, places: vec![], readable: false });
                focus.panel = me.panel.clone();
                focus.sel = 3;
            }
            if sc == "question" {
                // as a creation asks: through Me, which keeps it open
                me.panel = Some(potluck::script::Panel { creation: id.clone(), ask: 1, title: "Ride me?".into(), text: "I'll take you up the hill, but you'll have to hold on.".into(), choices: vec!["Climb on".into(), "Not now".into()], things: vec![], slots: 0, find: false, places: vec![], readable: false });
                focus.panel = me.panel.clone();
            }
            if sc == "board" {
                me.panel = Some(potluck::script::Panel { creation: id.clone(), ask: 7, title: "The Posted Board".into(), text: "The guild's errands, in chalk. Pay on delivery; coins in the meter.".into(), choices: vec!["Herb needs a hatchet".into(), "Tansy's inkcaps".into(), "Soup night".into(), "Stone for the oven".into(), "Wool for winter".into(), "Never mind".into()], things: vec![], slots: 0, find: false, places: vec![], readable: true });
                focus.panel = me.panel.clone();
            }
            if sc == "sign" || sc == "signedit" {
                // a real sign on the ground in front of the player, facing them
                let fwd = Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos());
                let spot = me.pos + fwd * 3.0;
                let (x, z) = (spot.x.floor() as i32, spot.z.floor() as i32);
                let at = IVec3::new(x, voxels.top(x, z) + 1, z);
                let q = ((-me.yaw / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as blocks::BlockId;
                voxels.set(at, blocks::SIGN + q);
                voxels.set_note(at, holders::Note { lines: vec!["Ken's farm".into(), "Eggs for sale".into()], things: vec![] });
                focus.screen = ui::Screen::Sign(at.to_array());
                if sc == "signedit" {
                    focus.sel = 0;
                    focus.fields.insert("sign_edit".into(), "1".into());
                }
                focus.fields.insert("sign1".into(), "Ken's farm".into());
                focus.fields.insert("sign2".into(), "Eggs for sale".into());
            }
            if sc == "share" {
                // shared for real, with no relay and no market, so it stays shared
                let _ = sharing.share_from_home("Robin", "K7FQ2M", p2p::new_key(), None, false, Default::default());
                let sent_addrs = sharing.shared().map(|(_, _, a)| a).unwrap_or_default();
                focus.shared = Some(ui::SharedWorld {
                    code: "K7FQ2M".into(),
                    url: "https://market.potluck.linuxgroove.com/w/K7FQ2M".into(),
                    who: "friends".into(),
                    name: "Robin's world".into(),
                    sent_addrs,
                    // no heartbeat to the market, which a build without the
                    // game server's key can't sign in to
                    since_beat: -1.0e9,
                    ..Default::default()
                });
            }
            if sc == "friends" {
                let friend = |handle: &str, name: &str| share::Friend { handle: handle.into(), name: name.into() };
                focus.friends = Some(share::Friends {
                    code: "N8GT3WFA".into(),
                    friends: vec![friend("drew", "Drew"), friend("kaden", "Kaden")],
                    asking: vec![share::Asking { id: 1, handle: "cy".into(), name: "Cy".into(), young: false, more: false }],
                    asked: vec![friend("bo", "Bo")],
                    blocked: vec![],
                });
                focus.open_worlds = vec![share::OpenWorld { code: "K7FQ2M".into(), name: "Kaden's world".into(), by: "Kaden".into(), handle: "kaden".into(), players: 3, max_players: 9, invited: true }];
            }
            if sc == "friendsmade" {
                let made = |n: usize, name: &str, kind: &str, by: &str| share::FriendMade { code: format!("ABCD{n:04}"), name: name.into(), kind: kind.into(), by: by.into(), handle: by.to_lowercase(), version: 2 + n as u32 % 3, ..Default::default() };
                focus.friends_made = Some(vec![made(1, "Moss Mole", "creature", "Drew"), made(2, "Lantern block", "block", "Kaden"), made(3, "Berry pie", "food", "Drew"), made(4, "Rope swing", "item", "Kaden"), made(5, "Hot air balloon", "creature", "Drew"), made(6, "Zone Rush remix", "game", "Kaden")]);
                focus.made_more = true;
            }
            if sc == "keyboard" {
                // a pad typing a line
                focus.fields.insert("say".into(), "see you at the c".into());
                keyboard::open(&mut focus, "say", "Say something");
                if let Some(k) = focus.keyboard.as_mut() {
                    (k.row, k.col) = (3, 6);
                }
            }
            if s.lines {
                let now = time.elapsed_secs_f64();
                let p = me.pos.floor().as_ivec3();
                let say = [
                    (2, "Kaden", "found a cave under the hill!", None),
                    (2, "Kaden", "", Some(chat::Place { name: "Kaden's cave".into(), at: [p.x + 40, p.y - 6, p.z - 30] })),
                    (3, "Drew", "on my way", None),
                    (4, "Cy", "Nice build!", None),
                ];
                for (i, (id, name, text, place)) in say.into_iter().enumerate() {
                    let line = chat::Line { id: i as u64 + 1, name: name.into(), from: chat::Source::Player(id), text: text.into(), place, young: id == 4, to: None, plain: None, at: hosting::now() };
                    chat.keep(line, now);
                }
            }
        }
    }
    if t > s.after - 3.0 && !s.done {
        s.frames += 1;
    }
    if t > s.after && !s.done {
        s.done = true;
        info!("Shot: {:.0} frames a second over the last 3 s", s.frames as f32 / 3.0);
        if let Some((id, v, b)) = s.view.and_then(|(id, v)| Some((id, v, herd.bodies.get(&id)?))) {
            let hidden = shot_view(&herd, &voxels, id, v).map_or(1.0, |x| x.3);
            let near: Vec<String> = herd.bodies.values().filter(|o| o.pos.distance(b.pos) < 2.0).map(|o| format!("{} {:.1}", o.creation, o.pos.distance(b.pos))).collect();
            info!("Shot: {} {id} at {:.1}, view {v}, {:.0}% hidden; near it: {}", b.creation, b.pos, hidden * 100.0, near.join(", "));
        }
        if let Some(f) = frames {
            f.report(3.0);
        }
        if let Some(d) = diagnostics {
            // each pass's CPU and GPU time, the dearest first
            let mut all: Vec<(String, f64)> = d
                .iter()
                .filter(|x| x.path().as_str().ends_with("elapsed_gpu") || x.path().as_str().ends_with("elapsed_cpu"))
                .filter_map(|x| Some((x.path().to_string(), x.smoothed()?)))
                .collect();
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (path, v) in all {
                info!("Timing: {path} {v:.3}");
            }
        }
        let path = s.path.clone();
        commands.spawn(render::screenshot(off.as_deref())).observe(save_to_disk(path));
    }
    if t > s.after + 2.0 {
        exit.write(AppExit::Success);
    }
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    (mut waters, mut leaves): (ResMut<Assets<render::WaterMaterial>>, ResMut<Assets<render::LeafMaterial>>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    settings: Res<settings::Settings>,
    voxels: Res<world::Voxels>,
    mut me: ResMut<player::Me>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    offscreen: Option<Res<OffscreenSize>>,
) {
    let atlas = boot::atlas().add(&mut images);
    let rt = render::Raytraced::new(&settings, device.as_deref());
    commands.insert_resource(render::make_materials(&atlas, &mut images, &mut mats, &mut waters, &mut leaves, rt, render::Tier::drawn(&settings.lighting)));
    commands.insert_resource(atlas);
    commands.insert_resource(rt);
    commands.insert_resource(mesh::Cover::of(render::Tier::of(&settings.lighting)));
    let off = offscreen.map(|o| render::Offscreen::new(&mut images, o.0));
    render::spawn_sky(&mut commands, &settings, &mut media, &mut meshes, &mut mats, rt, off.as_ref());
    render::far::spawn(&mut commands, &mut mats, &mut waters);
    render::clouds::spawn(&mut commands, &mut meshes, &mut mats, &mut images);
    render::stars::spawn(&mut commands, &mut meshes, &mut mats, &mut images, render::Tier::drawn(&settings.lighting));
    render::aurora::spawn(&mut commands, &mut meshes, &mut mats, &mut images, render::Tier::drawn(&settings.lighting));
    render::rainbow::spawn(&mut commands, &mut meshes, &mut mats);
    if render::Tier::drawn(&settings.lighting) == render::Tier::Low {
        render::dome::spawn(&mut commands, &mut meshes, &mut mats);
    }
    if let Some(off) = off {
        commands.insert_resource(off);
    }
    me.respawn(&voxels, None);
    boot::mark("first frame setup");
}

fn focus_mesh(me: Res<player::Me>, mut focus: ResMut<mesh::MeshFocus>) {
    focus.0 = me.eye();
}

/// How far the world is drawn, and made round the player (a column more,
/// so the edges of what's drawn have their neighbours), from the lighting
/// tier.
fn view_distance(settings: Res<settings::Settings>, mut view: ResMut<mesh::View>, mut stream: ResMut<world::stream::Stream>) {
    if settings.is_changed() {
        let v = mesh::View::of(render::Tier::of(&settings.lighting));
        if *view != v {
            *view = v;
        }
        stream.around_me = v.0 + 1;
    }
}
