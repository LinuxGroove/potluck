//! The look of the world: block materials, the sky, the sun and moon going
//! round, fog, and lantern light near the player.

use std::f32::consts::{PI, TAU};

use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::Exposure;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{
    light_consts::lux, Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfigBuilder, DirectionalLightShadowMap, FogVolume,
    ShadowFilteringMethod, SunDisk, VolumetricFog, VolumetricLight,
};
use bevy::pbr::{AtmosphereSettings, DistanceFog, FogFalloff,ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

pub mod aurora;
pub mod clouds;
pub mod dome;
pub mod fall;
pub mod far;
pub mod holo;
pub mod timings;
pub mod motes;
pub mod murk;
pub mod rainbow;
pub mod stars;

use crate::mesh::BlockMaterials;
use crate::player::{MainCamera, Me};
use crate::settings::Settings;
use crate::textures::BlockAtlas;
use crate::world::Voxels;

/// Minutes for a whole day and night.
const DAY_MINUTES: f32 = 20.0;

/// The colour the sky and fog turn towards at sunset.
const SUNSET: Vec3 = Vec3::new(0.9, 0.58, 0.42);

/// How wide and how tall the haze round the camera is, in blocks.
const HAZE: Vec2 = Vec2::new(200.0, 90.0);

#[derive(Resource)]
pub struct Clock {
    /// 0 is midnight, 0.25 sunrise, 0.5 noon, 0.75 sunset.
    pub time: f32,
    pub running: bool,
    /// The time of day this game's own sky shows where it isn't the
    /// world's: in the Long Dusk the sun stands still, as high as where
    /// the player is says (`world::dusk::sky_time`). Set by `sky`.
    pub here: Option<f32>,
}

impl Default for Clock {
    fn default() -> Self {
        Self { time: 0.34, running: true, here: None }
    }
}

impl Clock {
    /// A clock at a time of day.
    pub fn at(time: f32) -> Clock {
        Clock { time, running: true, here: None }
    }

    /// The time of day the sky over this game's player shows.
    pub fn shown(&self) -> f32 {
        self.here.unwrap_or(self.time)
    }

    /// How much daylight there is, 0 at night to 1 in the day.
    pub fn daylight(&self) -> f32 {
        let e = (TAU * (self.shown() - 0.25)).sin();
        crate::noise::smooth(-0.12, 0.25, e)
    }
}

/// How much the lighting asks of the graphics card. Low suits integrated
/// graphics and the Steam Deck; High and Ultra are for a desktop card.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tier {
    /// Two shadow cascades, flat sky, bright ambient light.
    Low,
    /// The atmosphere lights the world, bloom, four cascades.
    Medium,
    /// Temporal antialiasing, ambient occlusion, light shafts through haze,
    /// sharper and longer shadows.
    High,
    /// High seeing further, with longer shadows.
    Ultra,
}

impl Tier {
    pub const NAMES: [&'static str; 4] = ["low", "medium", "high", "ultra"];

    pub fn of(name: &str) -> Tier {
        match name {
            "low" => Tier::Low,
            // a phone goes no further than Medium
            _ if crate::touch::on() => Tier::Medium,
            "high" => Tier::High,
            "ultra" => Tier::Ultra,
            _ => Tier::Medium,
        }
    }

    /// The tier whose sky, light and passes are drawn. On phones that's Low's
    /// whatever the setting: Medium's sky is worked out by compute shaders
    /// and it stopped the game on a Pixel 11, so there Medium is Low's light
    /// seeing further, with longer shadows and fuller grass.
    pub fn drawn(name: &str) -> Tier {
        if crate::touch::on() { Tier::Low } else { Self::of(name) }
    }

    /// The setting after this one, round to the start.
    pub fn next(name: &str) -> &'static str {
        let most = if crate::touch::on() { 2 } else { Self::NAMES.len() };
        Self::NAMES[(Self::of(name) as usize + 1) % most]
    }
}

/// On a phone, puts the lighting back on Low when the last game stopped by
/// itself before it had run well on what's chosen: otherwise it would stop
/// the same way at every start, with no way to Settings. The app round the
/// game leaves `stopped` in `home` when that happened (mobile/android's
/// StartActivity), and the game `lighting-ok` once a tier has run a while.
/// Gives back the tier that's let go.
pub fn recover(home: &std::path::Path, settings: &mut Settings) -> Option<String> {
    let ok = home.join("lighting-ok");
    std::fs::remove_file(home.join("stopped")).ok()?;
    let ran = std::fs::read_to_string(&ok).unwrap_or_default();
    // a second stop in a row lets it go too
    let _ = std::fs::remove_file(&ok);
    if settings.lighting == "low" || ran.trim() == settings.lighting {
        return None;
    }
    let was = std::mem::replace(&mut settings.lighting, "low".into());
    settings.save();
    Some(was)
}

/// The lighting that `recover` let go of at the start, to tell the player.
#[derive(Resource)]
pub struct LetGo(pub String);

/// Whether a PCI device's sysfs path is on the chipset's own bus (00), where
/// integrated graphics sit; a graphics card in a slot is on another.
pub(crate) fn on_chipset_bus(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|dev| dev.starts_with("0000:00:"))
}

/// Whether this computer's only graphics is Intel's integrated kind (Alder
/// Lake and the like), which can't take Medium's atmosphere: its first
/// frames hang the card until the kernel resets it. Looked up before the
/// window opens, from the connectors' cards in /sys/class/drm; false where
/// that can't be told.
#[cfg(target_os = "linux")]
pub fn intel_integrated_only() -> bool {
    let mut any = false;
    for e in std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // cardN, not cardN-HDMI-A-1 or renderD128
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = e.path().join("device");
        let vendor = std::fs::read_to_string(dev.join("vendor")).unwrap_or_default();
        let path = std::fs::canonicalize(&dev).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        if vendor.trim() != "0x8086" || !on_chipset_bus(&path) {
            return false;
        }
        any = true;
    }
    any
}

#[cfg(not(target_os = "linux"))]
pub fn intel_integrated_only() -> bool {
    false
}

/// Whether this computer is a handheld (the Steam Deck, the ROG Ally, the
/// Legion Go and the like), which the game starts on Low lighting, as the
/// Steam Deck's frame budget is Low's. Read from the firmware's own words in
/// /sys/class/dmi/id; false where that can't be told.
#[cfg(target_os = "linux")]
pub fn handheld() -> bool {
    let read = |f: &str| std::fs::read_to_string(format!("/sys/class/dmi/id/{f}")).unwrap_or_default();
    is_handheld(&read("product_name"), &read("chassis_type"))
}

#[cfg(not(target_os = "linux"))]
pub fn handheld() -> bool {
    // phones and tablets
    cfg!(target_os = "android")
}

/// Whether a product name or chassis type is a handheld's: chassis types 30
/// (tablet), 31 (convertible) and 32 (detachable) are counted only with a
/// known handheld's name, since laptops that fold say so too; 11 is
/// "hand held" itself.
pub(crate) fn is_handheld(product: &str, chassis: &str) -> bool {
    const NAMES: &[&str] = &["Jupiter", "Galileo", "RC71L", "RC72L", "83E1", "83L3", "83N6", "Claw", "AYANEO", "GPD WIN", "OneXPlayer", "ONEXPLAYER"];
    let product = product.trim();
    chassis.trim() == "11" || NAMES.iter().any(|n| product.starts_with(n) || product.contains(n))
}

/// Whether the world is ray traced: Ultra, on a graphics card that can,
/// in a build with the `raytracing` feature.
#[derive(Resource, Default, Clone, Copy)]
pub struct Raytraced(pub bool);

impl Raytraced {
    /// Works it out from the setting and what the graphics card can do.
    pub fn new(settings: &Settings, device: Option<&bevy::render::renderer::RenderDevice>) -> Self {
        #[cfg(feature = "raytracing")]
        if Tier::of(&settings.lighting) == Tier::Ultra {
            let need = bevy::solari::SolariPlugins::required_wgpu_features();
            let can = device.is_some_and(|d| d.features().contains(need));
            if can {
                info!("Ultra lighting ray traced");
            } else {
                info!("Ultra lighting without ray tracing: this graphics card can't ray trace");
            }
            return Raytraced(can);
        }
        let _ = (settings, device);
        Raytraced(false)
    }
}

/// Meshes ray tracing leaves out (water).
#[derive(Component)]
pub struct NotRaytraced;

/// Puts a mesh in the ray traced scene only, as a child of `e`: the tracer
/// sees it and nothing draws it.
pub fn trace_only(e: &mut EntityCommands, mesh: Handle<Mesh>, material: Handle<StandardMaterial>) {
    #[cfg(feature = "raytracing")]
    e.with_child((bevy::solari::prelude::RaytracingMesh3d(mesh), MeshMaterial3d(material), Transform::IDENTITY));
    #[cfg(not(feature = "raytracing"))]
    let _ = (e, mesh, material);
}

/// Every mesh drawn joins the ray traced scene, when there is one.
#[cfg(feature = "raytracing")]
pub fn raytrace_meshes(rt: Res<Raytraced>, added: Query<(Entity, &Mesh3d), (Added<Mesh3d>, Without<NotRaytraced>)>, mut commands: Commands) {
    if rt.0 {
        for (e, m) in &added {
            commands.entity(e).insert(bevy::solari::prelude::RaytracingMesh3d(m.0.clone()));
        }
    }
}

/// Your own body leaves the ray traced scene while it's hidden (in first
/// person), since the tracer doesn't look at what's hidden: it would stand
/// round the eye in the dark, putting what's in hand in its shade and
/// keeping the torch in hand's light in.
#[cfg(feature = "raytracing")]
pub fn untrace_hidden(
    rt: Res<Raytraced>,
    me: Query<(Entity, &Visibility), With<crate::net::MyView>>,
    kids: Query<&Children>,
    meshes: Query<(&Mesh3d, Has<bevy::solari::prelude::RaytracingMesh3d>), Without<NotRaytraced>>,
    mut commands: Commands,
) {
    use bevy::solari::prelude::RaytracingMesh3d;
    if !rt.0 {
        return;
    }
    for (e, vis) in &me {
        let hidden = *vis == Visibility::Hidden;
        for c in kids.iter_descendants(e) {
            match meshes.get(c) {
                Ok((_, true)) if hidden => {
                    commands.entity(c).remove::<RaytracingMesh3d>();
                }
                Ok((m, false)) if !hidden => {
                    commands.entity(c).insert(RaytracingMesh3d(m.0.clone()));
                }
                _ => {}
            }
        }
    }
}

#[derive(Component)]
pub struct Sun;

/// The haze light shafts show in, kept round the camera.
#[derive(Component)]
pub struct Haze;

/// The water round the eye when it's under the surface: a ball the fog
/// colours whole, so the sky and the far land don't show through the
/// murk (`sky` shows it, and closes the fog in).
#[derive(Component)]
pub struct UnderSea;

/// How far you see under water: the fog is whole by here, and the ball
/// round the eye a little further out.
const UNDER_SEA: f32 = 26.0;

/// A real light for a lantern, candle or brazier near the player: its
/// steady brightness, how much its flame flickers, and a number that keeps
/// neighbouring flames out of step.
#[derive(Component, Default)]
pub struct LanternLight {
    pub base: f32,
    pub flicker: f32,
    pub phase: f32,
}

/// Water: the block material, except that it keeps its own bumpy normals
/// where the camera has a normal prepass (High, for SSAO). Bevy otherwise
/// lights see-through things with the prepass's normals, which are those of
/// the sea floor under them, and the near sea went flat and pale.
pub type WaterMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, OwnNormals>;

#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct OwnNormals {}

impl bevy::pbr::MaterialExtension for OwnNormals {
    fn specialize(
        _pipeline: &bevy::pbr::MaterialExtensionPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialExtensionKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        if let Some(f) = descriptor.fragment.as_mut() {
            f.shader_defs.retain(|d| *d != bevy::shader::ShaderDefVal::from("LOAD_PREPASS_NORMALS"));
        }
        Ok(())
    }
}

/// People's parts: the standard material with a soft rim of light round
/// their edges (`rim.wesl`), so a body stands off the world behind it. Ray
/// traced, they keep the plain material, which the tracer reads.
pub type RimMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, Rim>;

const RIM: Handle<Shader> = bevy::asset::uuid_handle!("3b7e9a14-c2d5-4f86-9a31-5d0e8c7f2b49");

/// Bindless like the standard material it extends: Bevy batches an extended
/// material bindlessly only when both halves are, and without it every part
/// of every person got its own batch (2.5 ms a person). Its own index table
/// sits at binding 100, clear of the standard material's at 0.
#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone, Default)]
#[bindless(index_table(range(50..51), binding(100)))]
pub struct Rim {}

impl bevy::pbr::MaterialExtension for Rim {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        RIM.into()
    }
}

/// Grass, plants and leaves: the standard material, brighter and yellower
/// the more nearly the sun is behind them (`leaves.wesl`), as light comes
/// through a leaf. Bindless as `Rim` is. How much comes through is the
/// material's `diffuse_transmission`. The wind is here too, in the vertex
/// shader. Ray traced, blocks are drawn deferred, so only the wind applies.
pub type LeafMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, LeafLight>;

const LEAF_LIGHT: Handle<Shader> = bevy::asset::uuid_handle!("7d1c52b8-0f3e-4a6d-8b27-94c1e6a5f013");

#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone, Default)]
#[bindless(index_table(range(50..51), binding(100)))]
pub struct LeafLight {}

impl bevy::pbr::MaterialExtension for LeafLight {
    fn vertex_shader() -> bevy::shader::ShaderRef {
        LEAF_LIGHT.into()
    }

    fn fragment_shader() -> bevy::shader::ShaderRef {
        LEAF_LIGHT.into()
    }

    // shadows and depth sway with the picture
    fn prepass_vertex_shader() -> bevy::shader::ShaderRef {
        LEAF_LIGHT.into()
    }

    fn deferred_vertex_shader() -> bevy::shader::ShaderRef {
        LEAF_LIGHT.into()
    }
}

/// The leaves' shader and material, for the game (not the server).
pub fn add_leaves(app: &mut App) {
    bevy::asset::load_internal_asset!(app, LEAF_LIGHT, "render/leaves.wesl", Shader::from_wesl);
    app.add_plugins(MaterialPlugin::<LeafMaterial>::default());
}

/// The rim's shader and material, for the game (not the server).
pub fn add_rim(app: &mut App) {
    bevy::asset::load_internal_asset!(app, RIM, "render/rim.wesl", Shader::from_wesl);
    app.add_plugins(MaterialPlugin::<RimMaterial>::default());
}

pub fn make_materials(atlas: &BlockAtlas, images: &mut Assets<Image>, mats: &mut Assets<StandardMaterial>, waters: &mut Assets<WaterMaterial>, leaves: &mut Assets<LeafMaterial>, rt: Raytraced, tier: Tier) -> BlockMaterials {
    let solid = StandardMaterial {
        base_color_texture: Some(atlas.color.clone()),
        normal_map_texture: Some(atlas.normal.clone()),
        metallic_roughness_texture: Some(atlas.rough.clone()),
        // the texture says how rough each block is
        perceptual_roughness: 1.0,
        metallic: 0.0,
        reflectance: 0.3,
        // rooms under a roof see less of the sky (`mesh::Sky`); ray tracing
        // finds that out for itself
        occlusion_texture: if rt.0 { None } else { Some(atlas.sky.clone()) },
        occlusion_channel: bevy::mesh::UvChannel::Uv1,
        ..default()
    };
    // only glowing blocks get a glowing material (see `mesh::ChunkMesh`).
    // Drawn normally, glow skips the eye's exposure; ray traced, it's real
    // light that goes through it like everything else, and it's all the
    // light lanterns give there, so it's brighter. Low has no bloom to spread
    // a bright flame's colour round it, so there a flame stays dim enough to
    // keep its colour rather than burning out to white
    let glow = StandardMaterial {
        emissive_texture: Some(atlas.glow.clone()),
        emissive: LinearRgba::rgb(12.0, 9.0, 5.0) * if rt.0 { 2400.0 } else if tier == Tier::Low { 0.22 } else { 320.0 },
        // a flame's box shows only the flame
        alpha_mode: AlphaMode::Mask(0.5),
        ..solid.clone()
    };
    // creations' lights (`mesh::LAMP`): their own colors, bright enough to
    // read as lit and bloom a little, and no brighter, so a red tube stays
    // red. Low's flames are dim enough already, and ray traced the glow is
    // the light itself, so both draw them as flames
    let made = if rt.0 || tier == Tier::Low {
        glow.clone()
    } else {
        StandardMaterial { emissive: LinearRgba::rgb(LAMP_GLOW, LAMP_GLOW, LAMP_GLOW), ..glow.clone() }
    };
    // ores and glowcaps that glow a little (`mesh::FAINT`), in their own
    // colours, bright enough to find in the dark but lighting nothing.
    // Drawn normally that's what the screen shows whatever the eye's
    // exposure; ray traced, the eye's exposure takes it down by day
    let faint = StandardMaterial {
        emissive_texture: Some(atlas.glow.clone()),
        emissive: LinearRgba::rgb(1.0, 1.0, 1.0) * if rt.0 { 800.0 } else { 0.8 },
        alpha_mode: AlphaMode::Mask(0.5),
        ..solid.clone()
    };
    // seen from both sides but lit the same from either (`double_sided` would
    // flip the normal): grass and plants are lit as the ground is, and flipped
    // ones went nearly black beside pale neighbors. Ray traced, each blade's
    // normal is its own face's (`MeshData::face_normals`), so there it has to
    // flip, or half of them face into the ground and go black
    let cutout = StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), double_sided: rt.0, cull_mode: None, ..solid.clone() };
    // Low and Medium smooth edges with MSAA, which only sees the edges of
    // shapes: this has it smooth the leaves cut out of a picture too, or a
    // wood far off sparkles as you walk (High's TAA does it already)
    let edges = if tier <= Tier::Medium && !rt.0 { AlphaMode::AlphaToCoverage } else { AlphaMode::Mask(0.5) };
    let lit = [0.0, 0.25].map(|through| leaves.add(LeafMaterial { base: StandardMaterial { diffuse_transmission: through, alpha_mode: edges, ..cutout.clone() }, extension: LeafLight {} }));
    // water reflects about 2% straight on (reflectance 0.35); its colour and
    // how see-through it is come from its depth (`mesh::water_tint`), and the
    // water tile's bumps ripple the reflections
    let water = StandardMaterial {
        base_color: Color::WHITE,
        normal_map_texture: Some(atlas.normal.clone()),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.07,
        reflectance: 0.35,
        double_sided: true,
        cull_mode: None,
        ..default()
    };
    // under water, the corners of drawn blocks darken with depth (`mesh::UNDERWATER`);
    // ray traced meshes carry no colours, so there the material takes the
    // colour of a block or two of water instead of showing bare sand
    let under = if rt.0 { StandardMaterial { base_color: LinearRgba::rgb(0.4, 0.76, 0.8).into(), ..solid.clone() } } else { solid.clone() };
    let own = waters.add(WaterMaterial { base: water.clone(), extension: OwnNormals {} });
    let canopy = mats.add(StandardMaterial { base_color: Color::srgb(0.22, 0.4, 0.15), perceptual_roughness: 0.9, ..default() });
    // a flame's stand-in for the tracer gives off a lantern's light at night
    // (`lanterns`), spread over the box, in the lamp's colour; a brighter
    // lamp's box is as much bigger (`mesh::stand_in`). Nothing sees the box
    // itself but the tracer, so it reflects nothing
    let lamps = mats.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive_texture: Some(images.add(lamp_colours())),
        emissive: LinearRgba::WHITE * (LAMP_LUMENS / (PI * 6.0 * STAND_IN * STAND_IN)),
        perceptual_roughness: 1.0,
        ..default()
    });
    // stained glass: its tile's color laid over what's behind, with a
    // glassy shine
    let tinted = StandardMaterial { alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, perceptual_roughness: 0.15, reflectance: 0.5, ..solid.clone() };
    BlockMaterials { layers: [mats.add(solid), mats.add(cutout), mats.add(water), mats.add(glow), mats.add(under), mats.add(faint), mats.add(tinted), mats.add(made)], lit, canopy, water: own, lamps }
}

/// How strongly a creation's light glows in its picture's colors on Medium
/// and up. Judged on a graphics card: past about 6 colors wash toward white,
/// and under 1.5 a white lamp looks unlit.
const LAMP_GLOW: f32 = 2.5;

/// How wide a lantern's stand-in for the ray tracer is (`mesh::stand_in`):
/// wide enough that its light is spread over a box that can't be missed,
/// which keeps the tracer's speckle down, and still inside its block.
pub const STAND_IN: f32 = 0.4;

/// How much light a lantern gives at night, or deep underground.
const LAMP_LUMENS: f32 = 450_000.0;

/// How many blocks a row of the lamp colours' texture holds.
pub const LAMP_ROW: usize = crate::blocks::GAME_BLOCKS;

/// Each block's lamp colour (`lamp`), by id along rows `LAMP_ROW` wide (a row
/// is as wide as the game's own blocks, so a card with small textures holds
/// it): what the flames' stand-ins glow in.
fn lamp_colours() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let n = crate::blocks::MAX_BLOCKS;
    let rows = n / LAMP_ROW;
    let mut data = Vec::with_capacity(n * 4);
    for id in 0..n {
        let c = lamp(id as crate::blocks::BlockId).2.to_srgba().to_u8_array();
        data.extend_from_slice(&c);
    }
    let mut image = Image::new(Extent3d { width: LAMP_ROW as u32, height: rows as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::RENDER_WORLD);
    image.sampler = bevy::image::ImageSampler::nearest();
    image
}

/// Where the tools (`--shot`, `--demo`) draw: an image of exactly the size asked
/// for, whatever size the screen lets the window be, shown scaled in the window.
#[derive(Resource, Clone)]
pub struct Offscreen {
    pub image: Handle<Image>,
    pub size: UVec2,
}

impl Offscreen {
    pub fn new(images: &mut Assets<Image>, size: UVec2) -> Self {
        use bevy::render::render_resource::{TextureFormat, TextureUsages};
        let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        // screenshots copy out of it
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        image.texture_descriptor.label = Some("offscreen shot");
        Self { image: images.add(image), size }
    }

    /// The window shows the image, scaled to fit.
    fn show(&self, commands: &mut Commands) {
        use bevy::camera::ScalingMode;
        commands.spawn((
            Camera2d,
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::AutoMin { min_width: self.size.x as f32, min_height: self.size.y as f32 },
                ..OrthographicProjection::default_2d()
            }),
        ));
        commands.spawn(Sprite::from_image(self.image.clone()));
    }
}

/// The world behind a menu, softened and a little darker (`ui::draw::blurs`),
/// eased in over a moment. Low skips it: the menu's shade is enough there.
#[derive(Component, bevy::render::extract_component::ExtractComponent, Clone, Copy, bevy::render::render_resource::ShaderType, Default)]
#[extract_app(bevy::render::RenderApp)]
pub struct MenuBlur {
    pub amount: f32,
    _a: f32,
    _b: f32,
    _c: f32,
}

const MENU_BLUR: Handle<Shader> = bevy::asset::uuid_handle!("6f1d3c2a-8e47-4b9a-a5d2-3c7e91b04f68");

impl bevy::core_pipeline::fullscreen_material::FullscreenMaterial for MenuBlur {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        MENU_BLUR.into()
    }

    /// After the bloom, always: with neither said to come first, the two
    /// swapped places from frame to frame and the picture flickered.
    fn schedule_configs(system: bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::BoxedSystem>) -> bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::BoxedSystem> {
        use bevy::core_pipeline::{Core3dSystems, tonemapping::tonemapping};
        system.in_set(Core3dSystems::PostProcess).after(bevy::post_process::bloom::bloom).before(tonemapping)
    }
}

/// The menu blur's shader and pass, for the game (not the server).
pub fn add_menu_blur(app: &mut App) {
    bevy::asset::load_internal_asset!(app, MENU_BLUR, "render/menu_blur.wgsl", Shader::from_wgsl);
    app.add_plugins(bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin::<MenuBlur>::default());
    app.add_systems(Update, menu_blur);
}

pub fn menu_blur(mut commands: Commands, focus: Res<crate::ui::Focus>, info: Res<crate::ui::WorldInfo>, settings: Res<Settings>, time: Res<Time>, mut cam: Query<(Entity, Option<&mut MenuBlur>), With<MainCamera>>, mut amount: Local<f32>) {
    let want = info.in_world && crate::ui::draw::blurs(&focus.screen) && Tier::drawn(&settings.lighting) != Tier::Low;
    let goal = if want { 1.0 } else { 0.0 };
    *amount += (goal - *amount).clamp(-1.0, 1.0) * (time.delta_secs() * 7.0).min(1.0);
    if (goal - *amount).abs() < 0.01 {
        *amount = goal;
    }
    let Ok((e, blur)) = cam.single_mut() else { return };
    match blur {
        Some(mut b) if *amount > 0.0 => {
            if b.amount != *amount {
                b.amount = *amount;
            }
        }
        Some(_) => {
            commands.entity(e).remove::<MenuBlur>();
        }
        None if *amount > 0.0 => {
            commands.entity(e).insert(MenuBlur { amount: *amount, ..default() });
        }
        None => {}
    }
}

/// A screenshot of what the game draws: the offscreen image when there is one.
pub fn screenshot(off: Option<&Offscreen>) -> bevy::render::view::screenshot::Screenshot {
    use bevy::render::view::screenshot::Screenshot;
    match off {
        Some(o) => Screenshot::image(o.image.clone()),
        None => Screenshot::primary_window(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_sky(commands: &mut Commands, settings: &Settings, media: &mut Assets<ScatteringMedium>, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, rt: Raytraced, off: Option<&Offscreen>) {
    let tier = Tier::of(&settings.lighting);
    let drawn = Tier::drawn(&settings.lighting);
    let medium = drawn >= Tier::Medium;
    // ray tracing does the shadows, corners and bounced light itself
    let high = tier >= Tier::High && !rt.0;
    let cam = commands.spawn((
        Camera3d::default(),
        MainCamera,
        Projection::Perspective(PerspectiveProjection { fov: settings.fov.clamp(70.0, 110.0).to_radians() * 0.75, near: 0.05, far: 900.0, ..default() }),
        Transform::from_xyz(0.0, 60.0, 0.0),
        Exposure { ev100: 13.7 },
        // set through the day (`sky`)
        bevy::render::view::ColorGrading::default(),
        // keeps colours rich where AgX washed the island out to pastels
        Tonemapping::TonyMcMapface,
        DistanceFog {
            color: Color::srgba(0.62, 0.74, 0.88, 1.0),
            directional_light_color: Color::srgba(1.0, 0.93, 0.8, 0.4),
            directional_light_exponent: 24.0,
            // with the sky's own haze on Medium and up, fog only softens the far hills
            falloff: if medium { FogFalloff::Linear { start: 160.0, end: 520.0 } } else { FogFalloff::Linear { start: 140.0, end: 330.0 } },
        },
    )).id();
    let murk = mats.add(StandardMaterial { base_color: Color::BLACK, unlit: true, cull_mode: None, ..default() });
    let ball = commands
        .spawn((
            Mesh3d(meshes.add(Sphere::new(UNDER_SEA + 4.0).mesh().ico(2).unwrap())),
            MeshMaterial3d(murk),
            Transform::IDENTITY,
            Visibility::Hidden,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
            bevy::camera::visibility::NoFrustumCulling,
            NotRaytraced,
            UnderSea,
        ))
        .id();
    commands.entity(cam).add_child(ball);
    if let Some(off) = off {
        commands.entity(cam).insert((bevy::camera::RenderTarget::Image(off.image.clone().into()), IsDefaultUiCamera));
        off.show(commands);
    }
    if medium {
        // for finding which of Medium's passes a graphics card chokes on (an
        // Alder Lake iGPU hung on the job that draws them): POTLUCK_OFF=envmap,
        // bloom leaves them out, POTLUCK_ATMOS=small draws the sky's tables
        // at a quarter of the size and POTLUCK_MEDIUM=n makes the air's
        // table n by n (256 is the game's)
        let off = std::env::var("POTLUCK_OFF").unwrap_or_default();
        let off = |what: &str| off.split(',').any(|o| o.trim() == what);
        let mut atmosphere = AtmosphereSettings::default();
        if std::env::var("POTLUCK_ATMOS").is_ok_and(|v| v == "small") {
            atmosphere.transmittance_lut_size /= 2;
            atmosphere.sky_view_lut_size /= 2;
            atmosphere.aerial_view_lut_size = UVec3::new(16, 16, 16);
            atmosphere.multiscattering_lut_dirs /= 2;
            atmosphere.sky_max_samples /= 2;
        }
        commands.entity(cam).insert(atmosphere);
        if !off("envmap") {
            commands.entity(cam).insert(AtmosphereEnvironmentMapLight::default());
        }
        if !off("bloom") {
            commands.entity(cam).insert(Bloom::NATURAL);
        }
        let table = std::env::var("POTLUCK_MEDIUM").ok().and_then(|n| n.parse::<u32>().ok()).unwrap_or(256).clamp(16, 256);
        // past the island is sea, not the beige ground under Earth's sky
        let mut earth = ScatteringMedium::earth(table, table);
        // a cleaner blue overhead than Earth's, going to pale at the horizon
        earth.terms[0].scattering *= Vec3::new(0.85, 0.82, 1.15);
        earth.terms[1].scattering *= 3.0;
        earth.terms[2].absorption *= 0.9;
        let mut air = Atmosphere::earth(media.add(earth));
        air.ground_albedo = Vec3::new(0.02, 0.07, 0.11);
        commands.spawn(air);
    }
    if cfg!(target_os = "android") {
        // with 4x MSAA the Pixel 11's PowerVR chip loses most of what's drawn
        // on the screen from frame to frame, menus first, and far less
        // without it (AceVik's measurements in bevyengine/bevy#14710)
        commands.entity(cam).insert(Msaa::Off);
    }
    // for measuring what High costs: POTLUCK_HIGH_OFF=ssao,haze,taa,shadowmap
    let high_off = std::env::var("POTLUCK_HIGH_OFF").unwrap_or_default();
    let on = |what: &str| !high_off.split(',').any(|o| o.trim() == what);
    if high {
        // TAA in place of MSAA: SSAO needs it, and it smooths the shadow
        // filter and the haze's ray marching too
        if on("taa") {
            commands.entity(cam).insert((Msaa::Off, TemporalAntiAliasing::default(), ShadowFilteringMethod::Temporal));
        } else {
            // SSAO won't run with MSAA
            commands.entity(cam).insert(Msaa::Off);
        }
        // Ultra's ambient occlusion is High's, and neither has contact
        // shadows: Ultra's finer occlusion and its contact shadows cost it
        // 6 to 11 frames a second at 1440p on the p16g3. Without them the
        // grass is a little lighter by day, as High's is; nights look the same
        if on("ssao") {
            commands.entity(cam).insert(ScreenSpaceAmbientOcclusion { quality_level: ScreenSpaceAmbientOcclusionQualityLevel::High, ..default() });
        }
        if on("haze") {
            // TAA blends the jittered steps, so 8 look as good as 16 for half
            // the cost (POTLUCK_HAZE_STEPS=n tries others, for measuring)
            let steps = std::env::var("POTLUCK_HAZE_STEPS").ok().and_then(|n| n.parse().ok()).unwrap_or(8);
            commands.entity(cam).insert(VolumetricFog { ambient_color: Color::srgb(0.62, 0.74, 0.88), ambient_intensity: 0.0, jitter: 0.6, step_count: steps });
            commands.spawn((
                FogVolume { fog_color: Color::srgb(0.9, 0.93, 1.0), density_factor: 0.01, absorption: 0.25, scattering: 0.35, ..default() },
                Transform::from_scale(Vec3::new(HAZE.x, HAZE.y, HAZE.x)),
                Haze,
            ));
        }
        // ground cover casts shadows only near the player (`mesh::Detail`), and
        // the first cascade covers 10 blocks, so 2048 keeps shadows crisp,
        // Ultra's too: with High's 8 haze steps that's about 57 frames a
        // second by day at 1440p on the p16g3, where 4096 and 16 steps gave 49
        // (sizes must be powers of two: Bevy rounds anything else up)
        commands.insert_resource(DirectionalLightShadowMap { size: if !on("shadowmap") { 1024 } else { 2048 } });
    }
    if drawn == Tier::Low {
        // a forest's shadows are most of Low's frame on integrated graphics,
        // and over Low's 80 blocks of shadow 1024 still shows each leaf block
        commands.insert_resource(DirectionalLightShadowMap { size: 1024 });
    }
    let cascades = CascadeShadowConfigBuilder {
        num_cascades: if tier >= Tier::Medium { 4 } else { 2 },
        first_cascade_far_bound: if high { 10.0 } else { 12.0 },
        maximum_distance: match tier {
            Tier::Low => 80.0,
            Tier::Medium => 160.0,
            Tier::High => 220.0,
            Tier::Ultra => 320.0,
        },
        ..default()
    }
    .build();
    #[cfg(feature = "raytracing")]
    if rt.0 {
        use bevy::render::render_resource::TextureUsages;
        commands.entity(cam).insert((
            Msaa::Off,
            bevy::camera::CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
            bevy::solari::prelude::SolariLighting::default(),
            TemporalAntiAliasing::default(),
        ));
        // rain and snow drawn after the main camera's TAA, over its depth: the
        // tracer's noisy picture widens TAA's history clip so far that falling
        // flakes left grainy trails down the ground behind them
        let mut overlay = commands.spawn((
            Camera3d { depth_load_op: bevy::camera::Camera3dDepthLoadOp::Load, ..default() },
            Camera { order: 1, clear_color: ClearColorConfig::None, ..default() },
            bevy::camera::Hdr,
            Msaa::Off,
            bevy::camera::CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
            // the main camera has already tonemapped what's under it
            Tonemapping::None,
            Projection::Perspective(PerspectiveProjection { fov: settings.fov.clamp(70.0, 110.0).to_radians() * 0.75, near: 0.05, far: 900.0, ..default() }),
            Transform::IDENTITY,
            bevy::camera::visibility::RenderLayers::layer(fall::LAYER),
            fall::Overlay,
            ChildOf(cam),
        ));
        if let Some(off) = off {
            overlay.insert((bevy::camera::RenderTarget::Image(off.image.clone().into()), IsDefaultUiCamera));
            commands.entity(cam).remove::<IsDefaultUiCamera>();
        }
    }
    let mut sun = commands.spawn((
        DirectionalLight { shadow_maps_enabled: !rt.0, illuminance: lux::RAW_SUNLIGHT, ..default() },
        cascades,
        // bigger than life, as a storybook's is
        SunDisk { angular_size: SunDisk::EARTH.angular_size * 4.0, intensity: SUN_DISK },
        Transform::default(),
        Sun,
        // hidden chunks that still shade what's seen (`mesh::cull`)
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::mesh::cull::SHADOW_ONLY]),
    ));
    if high && on("haze") {
        sun.insert(VolumetricLight);
    }
    // no point light casts a shadow (lanterns are many and near), but Bevy
    // keeps a cube of shadow map for them anyway: 24 MB at its 1024
    if std::env::var("POTLUCK_OFF").unwrap_or_default().split(',').all(|o| o.trim() != "cube") {
        commands.insert_resource(bevy::light::PointLightShadowMap { size: 16 });
    }
    commands.insert_resource(ClearColor(Color::srgb(0.5, 0.68, 0.9)));
    commands.insert_resource(GlobalAmbientLight { color: Color::srgb(0.75, 0.82, 1.0), brightness: if medium { 1200.0 } else { 6000.0 }, ..default() });
}

/// How thick the morning mist is in deep woods, as the weather's fog is
/// (`Gloom::fog`).
const MIST: f32 = 0.6;

/// How thick the mist is (0 to `MIST`) at time of day `time` in woods of
/// `woods` (0 to 1): gathered before the sun is high, gone by midmorning.
pub(crate) fn mist_in(time: f32, woods: f32) -> f32 {
    use crate::noise::smooth;
    MIST * woods * smooth(0.17, 0.25, time) * (1.0 - smooth(0.42, 0.56, time))
}

/// How wooded the place round `p` is, 0 to 1: the share of a spread of
/// points within a dozen blocks, up to treetop height, that are leaves.
pub(crate) fn wooded(w: &crate::world::Voxels, p: Vec3) -> f32 {
    let at = p.floor().as_ivec3();
    let (mut n, mut leaves) = (0, 0);
    for dy in [0, 4, 8, 12] {
        for dx in (-12..=12).step_by(4) {
            for dz in (-12..=12).step_by(4) {
                n += 1;
                let b = w.get(at.x + dx, at.y + dy, at.z + dz);
                leaves += crate::blocks::is_leaves(b) as i32;
            }
        }
    }
    crate::noise::smooth(0.03, 0.2, leaves as f32 / n as f32)
}

/// The fog's colour (sRGB), which the far hills fade into, at daylight `day`
/// with the sun `low` (1 at sunset); Low's sky meets it at the horizon.
pub(crate) fn fog_colour(day: f32, low: f32) -> Vec3 {
    let day_fog = Vec3::new(0.62, 0.74, 0.88);
    let night_fog = Vec3::new(0.03, 0.045, 0.09);
    night_fog.lerp(day_fog, day).lerp(SUNSET, 0.45 * low * day)
}

/// What the weather (`sky::Weather`) does to the light: how much of the sky
/// is grey cloud, how much of the sun gets through it, how thick the fog
/// is, and lightning's glow. The sky, the clouds, Low's dome, the fog and
/// the falling rain all read the same numbers, so they agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gloom {
    /// How much of the sky is grey, 0 (clear) to 1 (overcast).
    pub cover: f32,
    /// The share of the sun's light that gets through, 1 in a clear sky.
    pub sun: f32,
    /// How thick the fog is, 0 to 1.
    pub fog: f32,
    /// How dark a storm's cloud is, 0 to 1.
    pub storm: f32,
    /// Lightning's soft glow now, 0 to 0.5 (none with Reduce flashing on).
    pub glow: f32,
}

impl Default for Gloom {
    /// A clear sky.
    fn default() -> Self {
        Gloom { cover: 0.0, sun: 1.0, fog: 0.0, storm: 0.0, glow: 0.0 }
    }
}

impl Gloom {
    pub fn of(w: &crate::sky::Weather, reduce_flashing: bool) -> Gloom {
        use crate::noise::smooth;
        let fog = w.fog.clamp(0.0, 1.0);
        Gloom {
            cover: smooth(0.2, 0.9, w.cloud).max(smooth(0.05, 0.6, fog)),
            sun: (1.0 - 0.82 * smooth(0.2, 1.0, w.cloud)) * (1.0 - 0.6 * fog),
            fog,
            storm: w.storm.clamp(0.0, 1.0),
            glow: w.glow(reduce_flashing),
        }
    }

    /// The cloud's grey (sRGB): pale by day, slate in a storm, nearly black
    /// at night, warmed a little by a low sun; and lit up by lightning.
    pub fn grey(&self, day: f32, low: f32) -> Vec3 {
        let pale = Vec3::new(0.64, 0.67, 0.71).lerp(Vec3::new(0.3, 0.32, 0.36), self.storm);
        let night = Vec3::new(0.022, 0.027, 0.04);
        night.lerp(pale, day).lerp(SUNSET * 0.7, 0.25 * low * day) + Vec3::new(0.5, 0.52, 0.6) * self.glow
    }

    /// The fog's colour under this weather (sRGB): the clear day's, going
    /// grey as the cloud comes over.
    pub fn fog_colour(&self, day: f32, low: f32) -> Vec3 {
        fog_colour(day, low).lerp(self.grey(day, low), self.cover)
    }

    /// Where the fog starts and where it's whole: as far as the clear day's
    /// on Medium and up (or Low's), closing in as the fog thickens.
    pub fn reach(&self, medium: bool) -> (f32, f32) {
        let (start, clear) = if medium { (160.0, 520.0) } else { (140.0, 330.0) };
        let end = clear + (48.0 - clear) * self.fog.powf(0.6);
        (start * (end / clear) * (1.0 - self.fog.sqrt()), end)
    }

    /// How many stops the eye opens by day as the cloud takes the sun away
    /// (less than it lost: an overcast day is duller than a sunny one).
    pub fn opens(&self) -> f32 {
        (-self.sun.max(0.05).log2() * 0.55).min(1.6)
    }
}

/// The colour of the water round the eye (sRGB) at daylight `day`, `deep`
/// blocks under the surface: green-blue near the top by day, bluer and
/// darker going down, and nearly black at night.
pub(crate) fn under_water_colour(day: f32, deep: f32) -> Vec3 {
    let top = Vec3::new(0.12, 0.43, 0.44);
    let down = Vec3::new(0.02, 0.1, 0.16);
    top.lerp(down, 1.0 - (-deep / 14.0).exp()) * (0.06 + 0.94 * day)
}

/// Toward the sun (unit length; below the horizon at night), the daylight,
/// and how low the sun is (1 at sunset), as `sky` works them out.
pub(crate) fn sun_now(clock: &Clock) -> (Vec3, f32, f32) {
    let a = TAU * (clock.shown() - 0.25);
    let up = a.sin();
    (Vec3::new(a.cos(), up, -0.35).normalize(), clock.daylight(), 1.0 - crate::noise::smooth(0.02, 0.4, up))
}

/// How far into the night it is for the eye, 0 by day and 1 at night.
fn night_eye(day: f32) -> f32 {
    (1.0 - day).powf(0.7)
}

/// What the eye has got used to: how much of the sky it sees, and how far
/// underground it is (0 in the open, 1 deep in a cave where no sky
/// reaches), each followed slowly as eyes adjust. Deep underground it's as
/// dark by day as by night: the eye opens up as it does at night, the
/// sky's fill and reflections stay outside, and flames burn as bright as
/// they do at night.
#[derive(Resource)]
pub struct Eye {
    since: f32,
    open: f32,
    pub below: f32,
    /// How much night sight (`world.perk`) the eye has taken up, followed
    /// as slowly as the rest so a tonic never flashes the screen.
    sight: f32,
    /// How wooded the place is, 0 (open) to 1 (deep forest): the share of
    /// the air round the eye that's leaves, followed as slowly. Mist
    /// gathers in woods.
    woods: f32,
}

impl Default for Eye {
    fn default() -> Self {
        Self { since: 1.0, open: 1.0, below: 0.0, sight: 0.0, woods: 0.0 }
    }
}

/// How many stops (of exposure) a level of night sight opens the eye by in
/// the dark.
const NIGHT_SIGHT_STOPS: f32 = 2.2;

/// The atmosphere lays the haze of sunlit air over everything a little way
/// off (its aerial view). In a cave, with the eye opened wide, that haze
/// showed as a blue veil by day; so the deeper the player is, the further
/// the haze is spread, until none of it falls this side of the rock.
pub fn cave_air(eye: Res<Eye>, mut air: Query<&mut AtmosphereSettings, With<MainCamera>>) {
    let far = AtmosphereSettings::default().aerial_view_lut_max_distance * 1000f32.powf(eye.below);
    for mut s in &mut air {
        if (s.aerial_view_lut_max_distance / far - 1.0).abs() > 0.01 {
            s.aerial_view_lut_max_distance = far;
        }
    }
}

/// How far underground a point is for the eye: 0 within a few blocks of
/// the ground over it (rooms, overhangs, the shade of trees), 1 well down.
pub fn underground(voxels: &Voxels, p: Vec3) -> f32 {
    let (x, z) = (p.x.floor() as i32, p.z.floor() as i32);
    let top = voxels.top(x, z);
    // the highest rock over it, not a tree's trunk
    let roof = (p.y.floor() as i32 + 1..=top).rev().find(|&y| {
        let b = voxels.get(x, y, z);
        crate::blocks::is_opaque(b) && !crate::blocks::is_log(b)
    });
    roof.map_or(0.0, |r| crate::noise::smooth(5.0, 15.0, r as f32 - p.y))
}

/// How narrow the view gets while Zoom is held: the field of view times this.
pub const ZOOM: f32 = 0.3;

/// How far into a zoom the view is, 0 to 1.
#[derive(Resource, Default)]
pub struct Zoom(pub f32);

/// Holding Zoom narrows the view to see far, easing in and out quickly; it
/// only changes the field of view, and never in a menu or the mirror.
pub fn zoom(time: Res<Time>, controls: Res<crate::input::Controls>, focus: Res<crate::ui::Focus>, mut z: ResMut<Zoom>, mut cam: Query<&mut Projection, With<MainCamera>>) {
    let on = controls.zoom && focus.playing() && !focus.screen.mirror();
    z.0 += (if on { 1.0 } else { 0.0 } - z.0) * (time.delta_secs() * 14.0).min(1.0);
    if z.0 < 0.001 {
        z.0 = 0.0;
        return;
    }
    if let Ok(mut proj) = cam.single_mut() {
        if let Projection::Perspective(p) = &mut *proj {
            p.fov *= zoomed(z.0);
        }
    }
}

/// What the field of view is multiplied by, `z` (0 to 1) of the way into a zoom.
pub fn zoomed(z: f32) -> f32 {
    1.0 + (ZOOM - 1.0) * z.clamp(0.0, 1.0)
}

pub fn sky(
    time: Res<Time>,
    mut clock: ResMut<Clock>,
    settings: Res<Settings>,
    mut commands: Commands,
    mut sun: Query<(Entity, &mut Transform, &mut DirectionalLight, Has<VolumetricLight>, Option<&mut SunDisk>), With<Sun>>,
    mut cam: Query<(&mut Exposure, &mut DistanceFog, &mut Projection, &mut bevy::render::view::ColorGrading, Option<&mut bevy::light::EnvironmentMapLight>), With<MainCamera>>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut haze: Query<(&mut Transform, &mut FogVolume), (With<Haze>, Without<Sun>, Without<MainCamera>)>,
    me: Res<Me>,
    rt: Res<Raytraced>,
    voxels: Res<crate::world::Voxels>,
    mut under: Query<(&mut Visibility, &MeshMaterial3d<StandardMaterial>), With<UnderSea>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut eye: ResMut<Eye>,
    weather: Res<crate::sky::Weather>,
) {
    let gloom = Gloom::of(&weather, settings.reduce_flashing);
    // how open the sky over the player is, and how far underground they
    // are, looked at a few times a second and followed slowly, as eyes adjust
    eye.since += time.delta_secs();
    if eye.since > 0.25 {
        let now = crate::mesh::sky_seen(&voxels, me.eye());
        let below = underground(&voxels, me.eye()) * (1.0 - now).clamp(0.0, 1.0);
        let k = (eye.since / 1.5).min(1.0);
        eye.open += (now - eye.open) * k;
        eye.below += (below - eye.below) * k;
        eye.sight += (me.perks[crate::player::NIGHT_SIGHT].clamp(0.0, 2.0) - eye.sight) * k;
        eye.woods += (wooded(&voxels, me.eye()) - eye.woods) * (eye.since / 3.0).min(1.0);
        eye.since = 0.0;
    }
    let shade = 1.0 - eye.open.clamp(0.0, 1.0);
    let below = eye.below.clamp(0.0, 1.0);
    if clock.running {
        clock.time = (clock.time + time.delta_secs() / (DAY_MINUTES * 60.0)) % 1.0;
    }
    // in the Long Dusk the sun stands where it always does over that spot
    let here = (crate::world::Place::at(me.pos) == crate::world::Place::Dusk).then(|| crate::world::dusk::sky_time(me.pos.x));
    // or where the game being played keeps it
    let here = me.air_now.as_ref().and_then(|a| a.time).or(here);
    if clock.here != here {
        clock.here = here;
    }
    let a = TAU * (clock.shown() - 0.25);
    let day = clock.daylight();
    // the sun crosses from east to south to west; at night the moon takes over
    let up = a.sin();
    // the light stays a touch over the horizon to the sunset (from lower
    // its shadows run on for ever), then follows the sun down, so once it
    // has set nothing on the ground or the water catches it, though the sky
    // keeps its glow
    let lit_from = if up >= 0.0 { up.max(0.02) } else { 0.02 + up * 1.4 };
    let (dir, strength) = if up > -0.05 {
        (Vec3::new(a.cos(), lit_from, -0.35).normalize(), day)
    } else {
        (Vec3::new(-a.cos(), -up, 0.35).normalize(), 0.0)
    };
    let medium = Tier::drawn(&settings.lighting) >= Tier::Medium;
    // how near the horizon the sun is, 1 at sunset
    let low = 1.0 - crate::noise::smooth(0.02, 0.4, up);
    // the haze only shows in sunlight, so it thins away as the moon takes
    // over and isn't drawn at all in the dead of night (on High that's a
    // sixth of the frame)
    // and none under grey cloud, where no shafts come through
    let haze_lit = crate::noise::smooth(-0.3, -0.12, up) * (1.0 - crate::noise::smooth(0.3, 0.85, gloom.cover));
    if let Ok((e, mut t, mut l, shafts, disk)) = sun.single_mut() {
        // the atmosphere draws the sun's disc where the light comes from,
        // which stays a touch over the horizon at sunset, so the disc fades
        // out as the sun reaches the horizon, leaving its glow; at night the
        // light is the moon's, which `stars` draws itself
        if let Some(mut disk) = disk {
            let on = SUN_DISK * crate::noise::smooth(0.0, 0.02, up);
            if (disk.intensity - on).abs() > 0.002 || (on == 0.0) != (disk.intensity == 0.0) {
                disk.intensity = on;
            }
        }
        if !haze.is_empty() && shafts != (haze_lit > 0.0) {
            if shafts {
                commands.entity(e).remove::<VolumetricLight>();
            } else {
                commands.entity(e).insert(VolumetricLight);
            }
        }
        *t = Transform::from_translation(Vec3::ZERO).looking_to(-dir, Vec3::Y);
        if up > -0.05 {
            // the sun fades out just before the moon takes over, so neither jumps
            l.illuminance = lux::RAW_SUNLIGHT * strength.max(0.002) * crate::noise::smooth(-0.05, 0.06, up);
            l.color = Color::srgb(1.0, 0.86 + 0.14 * day, 0.7 + 0.3 * day);
            if rt.0 || !medium {
                // the atmosphere reddens and dims a low sun for the other tiers;
                // ray tracing and Low's flat sky need telling
                l.color = Color::srgb(1.0, 0.86 + 0.14 * day - 0.36 * low, 0.7 + 0.3 * day - 0.52 * low);
            }
            if !medium {
                l.illuminance *= 1.0 - 0.75 * low;
            } else if !rt.0 {
                // a warm sun, against shade that takes the sky's blue
                let c = l.color.to_linear();
                l.color = Color::linear_rgb(c.red * 1.1, c.green * (1.0 - 0.05 * low), c.blue * (0.88 + 0.06 * low));
            }
        } else {
            // moonlight: cool, and dim enough to look like night, coming in
            // soon after the sun's last glow so the sky between isn't darker
            // than the night
            l.illuminance = 400.0 * (1.0 - crate::noise::smooth(-0.1, -0.05, up));
            l.color = Color::srgb(0.66, 0.76, 1.0);
        }
        // cloud takes the sun (and the moon) away, and its shadows with it
        l.illuminance *= gloom.sun;
    }
    if let Ok((mut t, mut v)) = haze.single_mut() {
        // the haze sits on the ground round the player, thickest at dawn and dusk
        t.translation = Vec3::new(me.pos.x, (me.pos.y - 20.0).max(0.0) + HAZE.y * 0.5, me.pos.z);
        let low_sun = 1.0 - (up.abs() * 2.5).min(1.0);
        v.density_factor = if me.under_water { 0.0 } else { (0.0043 + 0.006 * low_sun) * haze_lit };
    }
    if let Ok((mut ex, mut fog, mut proj, mut grade, env)) = cam.single_mut() {
        // the day's grade: golden and a little richer as the sun goes down,
        // cool and quieter at night, plain at noon
        let golden = low * day;
        let night = 1.0 - day;
        // by day bright and clean, with the shadows opened a little, so the
        // world reads cheerful and painted, not murky; a little rose in the
        // evening, but only in the light, never over everything
        grade.global.temperature = 0.05 * golden - 0.03 * night;
        grade.global.tint = 0.012 * (day - golden) + 0.008 * golden;
        grade.global.post_saturation = 1.0 + 0.04 * day + 0.16 * golden - 0.16 * night;
        grade.midtones.contrast = 1.0 + 0.06 * day;
        grade.shadows.lift = 0.005 * (day - golden) - 0.008 * golden;
        grade.shadows.saturation = 1.0 + 0.1 * day;
        grade.highlights.gain = 1.0 + 0.06 * day;
        // an overcast day is a little greyer and cooler
        grade.global.post_saturation *= 1.0 - 0.22 * gloom.cover;
        grade.global.temperature -= 0.025 * gloom.cover * day;
        // eyes adjust to the dark, gently; ray traced shade has no made-up
        // fill from everywhere, so there the eye opens up a little more
        let night_open = |n: f32| n * 4.4 + if rt.0 { 0.4 + 1.0 * n } else { 0.0 };
        // under trees or a roof by day the eye opens up: a little where the
        // sky's fill still reaches in, more where ray tracing finds the
        // shade truly dark; deep underground, as far as it does at night
        let open = night_open(night_eye(day)) + day * shade.powf(1.3) * if rt.0 { 3.5 } else { 1.5 } + day * gloom.opens();
        // night sight opens it further wherever it's dark: at night, deep
        // underground, and a little under the trees by day
        let dark = night_eye(day).max(below).max(0.5 * day * shade);
        ex.ev100 = 13.7 - open.max(night_open(below)) - eye.sight * NIGHT_SIGHT_STOPS * dark;
        // the sky's reflections and fill don't reach down into caves either
        // (the sky's share each face sees only dims some of it): deep
        // underground there's a little of the night sky's, never the day's,
        // so a cave is as dark at noon as at midnight
        if let Some(mut env) = env {
            env.intensity = 1.0 - below * (1.0 - 0.03 * (1.0 - day));
        }
        // the fog greys under cloud and closes in as it thickens; past the
        // clear day's haze it hides the land whole, so the far hills go
        let f = gloom.fog_colour(day, low);
        let whole = crate::noise::smooth(0.0, 0.5, gloom.fog).max(0.5 * gloom.cover);
        fog.color = Color::srgba(f.x, f.y, f.z, if medium { 0.65 + 0.35 * whole } else { 1.0 });
        fog.directional_light_color = Color::srgba(1.0, 0.93, 0.8, 0.4 * gloom.sun);
        fog.directional_light_exponent = 24.0;
        // morning mist hangs in the woods: the fog closes in to a few
        // hundred blocks, pale and lit from the sun's side, thinning as the
        // sun climbs (weather's own fog, if thicker, wins)
        let mist = mist_in(clock.shown(), eye.woods);
        let (start, end) = Gloom { fog: gloom.fog.max(mist), ..gloom }.reach(medium);
        if mist > 0.0 {
            let m = Vec3::new(f.x, f.y, f.z).lerp(Vec3::new(0.86, 0.88, 0.86).lerp(SUNSET, 0.25 * low), (mist / MIST).min(1.0) * 0.7);
            fog.color = Color::srgba(m.x, m.y, m.z, if medium { 0.65 + 0.35 * whole.max(mist / MIST) } else { 1.0 });
            fog.directional_light_color = Color::srgba(1.0, 0.93, 0.8, (0.4 * gloom.sun).max(0.6 * mist / MIST));
        }
        fog.falloff = FogFalloff::Linear { start, end };
        if me.under_water {
            // under water the murk closes in, darker the deeper you go and
            // brighter toward the sun; the grade turns cool and quiet. It
            // only changes as the eye goes under, never sways
            let deep = (crate::player::surface(&voxels, me.eye()) - me.eye().y).max(0.0);
            let w = under_water_colour(day, deep);
            fog.color = Color::srgb(w.x, w.y, w.z);
            fog.directional_light_color = Color::srgba(0.45, 0.75, 0.72, 0.5 * day * (-deep / 16.0).exp());
            fog.directional_light_exponent = 6.0;
            fog.falloff = FogFalloff::Linear { start: 1.0, end: UNDER_SEA };
            grade.global.temperature -= 0.1;
            grade.global.post_saturation *= 0.85;
        }
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = settings.fov.clamp(70.0, 110.0).to_radians() * 0.75;
        }
    }
    for (mut v, m) in &mut under {
        v.set_if_neq(if me.under_water { Visibility::Inherited } else { Visibility::Hidden });
        // the fog colours it whole; and where nothing's fogged (ray traced),
        // it's the fog's colour itself
        if me.under_water {
            let c = cam.single().map(|(_, f, _, _, _)| f.color).unwrap_or(Color::BLACK);
            if let Some(mut mat) = mats.get_mut(&m.0) {
                mat.base_color = c.with_alpha(1.0);
            }
        }
    }
    // Low's sky, under its dome (`dome`)
    let s = Vec3::new(0.02, 0.03, 0.07).lerp(Vec3::new(0.5, 0.68, 0.9), day).lerp(SUNSET, 0.4 * low * day).lerp(gloom.grey(day, low), gloom.cover);
    clear.0 = Color::srgb(s.x, s.y, s.z);
    // deep underground the sky's fill is the night's, day or night. Under
    // cloud the sky's light is grey and comes from everywhere, so more of
    // it is fill; lightning lights everything for a moment
    let grey_fill = gloom.cover * (1.0 - gloom.sun);
    ambient.brightness = if medium { 52.0 + 1298.0 * day * (1.0 - below) * (1.0 + 1.2 * grey_fill) } else { 160.0 + 5940.0 * day * (1.0 - below) * (1.0 + 0.9 * grey_fill) };
    ambient.brightness += gloom.glow * (1.0 - below) * if medium { 2600.0 } else { 9000.0 };
    // the shade takes the sky's blue, and a breath of its rose as the sun
    // goes down
    let blue = if medium { Vec3::new(0.86, 0.9, 1.0) } else { Vec3::new(0.94, 0.95, 1.0) };
    let c = blue.lerp(Vec3::new(1.0, 0.8, 0.88), 0.8 * low * day);
    let c = c.lerp(Vec3::splat(0.9), gloom.cover);
    ambient.color = Color::srgb(c.x, c.y, c.z);
    ambient.brightness *= 1.0 + (1.0 - below) * if medium { 0.6 + day * (0.1 + 0.2 * low) } else { 0.15 * day };
}

/// How bright the sun's disc is, to the real one's: it's drawn four times as
/// wide, and would flood the picture at full strength.
const SUN_DISK: f32 = 0.12;

/// How wet the world is after rain, 0 to 1: it soaks in over half a minute
/// of rain and dries over a few minutes after.
#[derive(Resource, Default)]
pub struct Wet(pub f32);

/// What the wet does to the blocks' surfaces: darker, and glossier, so the
/// sky shines off them. (base colour, roughness, reflectance)
pub fn wet_look(wet: f32) -> (f32, f32, f32) {
    let w = wet.clamp(0.0, 1.0);
    (1.0 - 0.22 * w, 1.0 - 0.5 * w, 0.3 + 0.2 * w)
}

/// Blocks darken and shine as the rain soaks them, and dry slowly after;
/// not where the player is deep underground, where it never rains.
#[allow(clippy::too_many_arguments)]
pub fn wet(
    time: Res<Time>,
    weather: Res<crate::sky::Weather>,
    eye: Res<Eye>,
    mut wet: ResMut<Wet>,
    blocks: Option<Res<BlockMaterials>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut shown: Local<f32>,
    mut last: Local<f32>,
) {
    let dt = time.delta_secs().min(0.5);
    let to = weather.rain.clamp(0.0, 1.0);
    // rain that came all at once (a world starting in it, or joining one)
    // has soaked everything already
    if (to - *last).abs() > 0.1 {
        wet.0 = to;
    }
    *last = to;
    let rate = if to > wet.0 { dt / 30.0 } else { dt / 200.0 };
    wet.0 += (to - wet.0).clamp(-rate, rate);
    let now = wet.0 * (1.0 - eye.below);
    if (now - *shown).abs() < 0.01 {
        return;
    }
    *shown = now;
    let Some(blocks) = blocks else { return };
    let (dark, rough, reflect) = wet_look(now);
    for h in [&blocks.layers[0], &blocks.layers[1]] {
        if let Some(mut m) = mats.get_mut(h) {
            m.base_color = Color::linear_rgb(dark, dark, dark);
            m.perceptual_roughness = rough;
            m.reflectance = reflect;
        }
    }
}

/// How far a lamp's flame sits from the middle of its block: a wall
/// torch's is nearer its wall.
pub fn lamp_shift(id: crate::blocks::BlockId) -> Vec3 {
    crate::blocks::wall_torch_turn(id).map_or(Vec3::ZERO, |q| crate::blocks::wall_torch_lean(q).as_vec3() * -0.12)
}

/// How bright a glowing block's light is (a lantern's is 1), how high in the
/// block it sits, its colour and how much its flame flickers (open flames
/// more than one behind glass).
pub fn lamp(id: crate::blocks::BlockId) -> (f32, f32, Color, f32) {
    use crate::blocks::*;
    match id {
        _ if is_candle(id) => (0.32, 0.6, Color::srgb(1.0, 0.74, 0.42), 0.16),
        BRAZIER => (1.6, 0.9, Color::srgb(1.0, 0.6, 0.28), 0.22),
        // a small open flame: a wall beside it would burn out to white at
        // a lantern's brightness
        TORCH => (0.6, 0.62, Color::srgb(1.0, 0.72, 0.4), 0.12),
        // a torch on a wall: its flame is higher and out from the wall
        _ if wall_torch_turn(id).is_some() => (0.6, 0.78, Color::srgb(1.0, 0.72, 0.4), 0.12),
        _ => match crate::made::lamp_of(id) {
            Some((k, tone, high)) => (k, high, tone.map_or(Color::srgb(1.0, 0.78, 0.48), |c| Color::srgb_u8(c[0], c[1], c[2])), 0.07),
            None => (1.0, 0.5, Color::srgb(1.0, 0.78, 0.48), 0.07),
        },
    }
}

/// Flames flicker: each lamp's light wavers round its steady brightness,
/// out of step with its neighbours. Slow and soft, never a strobe.
pub fn flicker(time: Res<Time>, mut lights: Query<(&LanternLight, &mut PointLight)>) {
    let t = time.elapsed_secs();
    for (l, mut p) in &mut lights {
        let a = t * 7.3 + l.phase;
        let b = t * 13.1 + l.phase * 1.7;
        let c = t * 2.1 + l.phase * 0.6;
        let wave = 0.5 * a.sin() + 0.3 * b.sin() + 0.2 * c.sin();
        p.intensity = l.base * (1.0 + l.flicker * wave);
    }
}

/// How bright a lantern's flame is now. Flames show brighter in the dark
/// (the eye's open wider); deep underground it's as dark by day as by night.
pub fn flame_lumens(clock: &Clock, eye: &Eye) -> f32 {
    let night = (1.0 - clock.daylight()).max(eye.below);
    40_000.0 + (LAMP_LUMENS - 40_000.0) * night
}

/// Real lights for the lanterns, candles and braziers nearest the player;
/// the rest just glow.
pub fn lanterns(
    mut commands: Commands,
    settings: Res<Settings>,
    voxels: Res<Voxels>,
    me: Res<Me>,
    clock: Res<Clock>,
    eye: Res<Eye>,
    mut lights: Query<(Entity, &mut Transform, &mut PointLight, &mut LanternLight), Without<crate::held::HandLight>>,
    mut every: Local<f32>,
    time: Res<Time>,
) {
    *every -= time.delta_secs();
    if *every > 0.0 {
        return;
    }
    *every = 0.3;
    let mut near: Vec<IVec3> = voxels.lanterns.iter().copied().filter(|p| p.as_vec3().distance(me.pos) < 48.0).collect();
    near.sort_by(|a, b| a.as_vec3().distance(me.pos).total_cmp(&b.as_vec3().distance(me.pos)));
    // on Low each light costs integrated graphics dearly, and the furthest
    // still glow without lighting the ground round them
    near.truncate(if Tier::of(&settings.lighting) == Tier::Low { 8 } else { 20 });
    let lumens = flame_lumens(&clock, &eye);
    let mut have: Vec<_> = lights.iter_mut().collect();
    for (i, p) in near.iter().enumerate() {
        let (k, high, color, flicker) = lamp(voxels.at(*p));
        let at = p.as_vec3() + Vec3::new(0.5, high, 0.5) + lamp_shift(voxels.at(*p));
        let phase = crate::noise::hash2(p.x * 7 + p.y, p.z * 13 - p.y, 401) * 100.0;
        let me = LanternLight { base: lumens * k, flicker, phase };
        if let Some((_, t, l, lamp)) = have.get_mut(i) {
            t.translation = at;
            l.color = color;
            l.range = 14.0 * k.sqrt().max(0.5);
            **lamp = me;
        } else {
            commands.spawn((
                PointLight { intensity: lumens * k, range: 14.0 * k.sqrt().max(0.5), color, shadow_maps_enabled: false, ..default() },
                Transform::from_translation(at),
                me,
            ));
        }
    }
    for (e, _, _, _) in have.into_iter().skip(near.len()) {
        commands.entity(e).despawn();
    }
}
