//! Captures formation stages through production asset preparation and rendering.
//!
//! The inspector owns an offscreen app and uses the formation's idle camera.
//! It registers the same stage entities as the interactive viewer and writes a
//! PNG after the render pipeline is ready.
//!
//! The app installs [`BattlePlugin`] and the caller's effect definition plugin,
//! and steps its [`FixedUpdate`] schedule
//! once per requested tick. Virtual time stays paused, so render frames during
//! readback run no fixed ticks. Inspection hooks join [`FixedUpdate`] at the
//! points where caller inputs enter the pass: button presses before the pass,
//! commands before admission, and effect or interruption requests before the
//! systems that consume them.

mod ai;
mod animation;
mod camera;
mod combat;
mod commands;
mod diagnostics;
mod effect_result;
mod indexed_effect;
mod menu;
mod message;
mod options;
mod outcome;
mod prepare;
mod presentation_state;
mod results;
mod scenario;
mod timeline;
mod timers;
mod turn;

pub use options::Options;

use crate::art::battle_art_load;
use crate::effect::capture::{history::StageHistory, CaptureDriver, CaptureSource};
use crate::{
    action, actor, ai as ai_state, arena, camera as battle_camera,
    combatant::{enemy as enemy_state, party as party_state},
    effect, lifecycle, menu as battle_menu, message as battle_message, mode as battle_mode,
    party_switch, presentation, result as battle_result, shadow, square,
    state::{BattleDuration, BattleSceneRoot, BattleSession, BattleSessionId},
    turn as turn_state, BattlePlugin,
};
use lifestream_app::game::GameRandom;
use lifestream_app::player_input::{FixedPlayerInput, PlayerInput};
use lifestream_app::scene::Scene as GameScene;
use lifestream_app::vfs::VFS;
use lifestream_media::audio::{
    advance_sound_voices, start_sound_voices, PauseAudio, PlaySound, SfxClip, SoundChannels,
    SoundEffectCache, SoundSequence,
};
use lifestream_render::model::ModelMaterialPlugin;
use lifestream_ui::{
    animation::{ui_advance_window_rect_animations, UiAnimationCompleted},
    atlas::UiGlyphMaterialPlugin,
    camera as ui_camera,
    color::UiColorMaterialPlugin,
    gauge::{ui_update_gauge_fills, UiGaugeMaterialPlugin},
    gradient::UiGradientMaterialPlugin,
    resources,
    text::{effects::ui_update_rainbow_glyphs, mutable::ui_update_mutable_text},
};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    audio::AudioPlugin,
    camera::{CameraUpdateSystems, RenderTarget},
    ecs::system::RunSystemOnce,
    gilrs::GilrsPlugin,
    prelude::*,
    render::{
        render_resource::{Extent3d, PollType, TextureDimension, TextureFormat, TextureUsages},
        renderer::RenderDevice,
        RenderPlugin,
    },
    transform::TransformSystems,
    window::ExitCondition,
    winit::WinitPlugin,
};
use lifestream_app::game::encounter::EncounterMode;
use lifestream_formats::Scene;
use lifestream_localization::Localization;
use lifestream_render::capture;
use lifestream_vfs::{STEAM, VFS as GameVfs};
use std::{
    collections::BTreeMap,
    thread,
    time::{Duration, Instant},
};

/// Holds caller options, the current fixed tick and the first inspection hook failure.
///
/// The tick loop owns this resource while it steps [`FixedUpdate`]; hooks read
/// the options and record failures that the loop reports after the tick.
#[derive(Resource)]
struct Inspection {
    /// Caller-selected inspection inputs.
    options: Options,
    /// One-based 30 Hz update that the fixed pass is executing.
    tick: u32,
    /// First hook failure; later hooks do nothing once it is set.
    fault: Option<anyhow::Error>,
}

/// Runs an inspection hook with the caller options and keeps its first failure.
fn inspect(world: &mut World, hook: impl FnOnce(&mut World, &Options, u32) -> Result<()>) {
    world.try_resource_scope(|world, mut inspection: Mut<Inspection>| {
        if inspection.fault.is_some() {
            return;
        }
        if let Err(fault) = hook(world, &inspection.options, inspection.tick) {
            inspection.fault = Some(fault);
        }
    });
}

/// Applies timed status writes, cancellations, timers and button presses before the fixed battle pass.
fn begin_tick(world: &mut World) {
    inspect(world, |world, options, tick| {
        for write in options.ai_status_write_at.chunks_exact(5) {
            if let [at, arguments @ ..] = write {
                if *at == tick {
                    ai::apply(world, arguments)?;
                }
            }
        }
        timers::install(world, &options.timers, tick);
        menu::press(world, &options.menu, tick);
        scenario::advance(world, &options.scenario, tick);
        Ok(())
    });
}

/// Installs timers, messages and commands after menu input and before command admission.
fn select_commands(world: &mut World) {
    inspect(world, |world, options, tick| {
        if !options.actors {
            return Ok(());
        }
        timers::install(world, &options.timers, tick);
        message::queue(world, &options.message, tick)?;
        commands::apply(world, &options.commands, tick)
    });
}

/// Waits within the tick until requested indexed effect assets and strike visuals finish loading.
///
/// Waiting here keeps worker scheduling from shifting captures between ticks.
fn wait_assets(world: &mut World) {
    inspect(world, |world, _, _| {
        let asset_wait = Instant::now();
        while (world
            .query::<&effect::control::EffectControl>()
            .iter(world)
            .any(|control| !control.requests.is_empty())
            || world
                .query::<&effect::dispatch::visual::VisualModeRequest>()
                .iter(world)
                .next()
                .is_some())
            && world
                .query::<&effect::dispatch::IndexedCatalog>()
                .iter(world)
                .any(|catalog| {
                    catalog.entries.values().any(|state| {
                        matches!(state, effect::dispatch::assets::AssetState::Loading { .. })
                    })
                })
        {
            // The extra second lets startup consume its 30-second loading deadline.
            ensure!(
                asset_wait.elapsed() < Duration::from_secs(31),
                "effect asset inspection wait exceeded 31 seconds"
            );
            thread::yield_now();
            world
                .run_system_once(effect::dispatch::poll)
                .map_err(|error| anyhow!("indexed effect asset polling: {error:?}"))?;
            world
                .run_system_once(effect::dispatch::advance)
                .map_err(|error| anyhow!("indexed effect asset loading: {error:?}"))?;
        }
        Ok(())
    });
}

/// Presents the stage until the stage history holds an image.
///
/// Inspection calls this before the first fixed tick, or after each tick while a
/// history copy waits for its battle frame boundary. Rendering prepares GPU assets while
/// inspector logic remains frozen, so the history keeps the presented image
/// during the fixed ticks that follow.
fn warm_history(app: &mut App) -> Result<()> {
    for _ in 0..30 {
        app.update();
        app.world()
            .get_resource::<RenderDevice>()
            .context("render device unavailable")?
            .wgpu_device()
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .context("stage-history warmup failed")?;
    }
    Ok(())
}

/// Sets the fixed-clock overstep to `fraction` of a timestep for a capture.
///
/// Paused virtual time keeps this overstep while readback pumps render frames,
/// so interpolation presents the selected fraction. A full timestep would run
/// another fixed tick; one nanosecond less still rounds to fraction 1.0 in f32.
fn set_capture_fraction(app: &mut App, fraction: f32) -> Result<()> {
    let mut time = app
        .world_mut()
        .get_resource_mut::<Time<Fixed>>()
        .context("fixed clock is absent")?;
    let overstep = Duration::try_from_secs_f64(time.timestep().as_secs_f64() * f64::from(fraction))
        .context("capture fraction does not fit the fixed timestep")?
        .min(time.timestep().saturating_sub(Duration::from_nanos(1)));
    let current = time.overstep();
    time.discard_overstep(current);
    time.accumulate_overstep(overstep);
    Ok(())
}

/// Prepares a formation stage and captures its idle camera without source gameplay.
///
/// `definitions` installs [`EffectDefinitions`](crate::authoring::EffectDefinitions);
/// effects without a definition play the placeholder.
pub fn run(mut options: Options, definitions: impl Plugin) -> Result<()> {
    scenario::expand(&mut options);
    ensure!(
        options.ai_status_write_at.len().is_multiple_of(5),
        "timed AI status writes require groups of tick, actor, bit address, width and value"
    );
    ensure!(
        options.fraction.is_finite() && (0.0..=1.0).contains(&options.fraction),
        "capture fraction must be finite and between zero and one"
    );
    let vfs = VFS {
        vfs: GameVfs::localized(&options.data_path, &STEAM, options.language)?.into(),
    };
    if options.list_stages {
        let scene: Scene = vfs.get_parsed("ff7/data/lang/battle/scene.bin")?;
        let mut stages = BTreeMap::new();
        for (collection, data) in scene.battle_collections.iter().enumerate() {
            for (slot, config) in data.battle_configs.iter().enumerate() {
                if let Some(location) = config.location_id {
                    stages.entry(location).or_insert(collection * 4 + slot);
                }
            }
        }
        for (stage, formation) in stages {
            println!("stage {stage}: formation {formation}");
        }
        return Ok(());
    }
    let prepare::SceneAssets {
        memory,
        catalog,
        text,
        growth,
        stage,
        actors,
        party,
        enemies,
        turns,
        ai,
        effects,
        battle,
    } = prepare::load(&vfs, &options)?;
    let output = options
        .output
        .take()
        .context("capture requires an output path")?;
    let mut sounds = SoundEffectCache::default();
    sounds.initialize(&vfs)?;
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<AudioPlugin>()
            .disable::<GilrsPlugin>(),
    )
    .add_plugins((
        ModelMaterialPlugin,
        BattlePlugin,
        definitions,
        UiGlyphMaterialPlugin,
        UiColorMaterialPlugin,
        UiGradientMaterialPlugin,
        UiGaugeMaterialPlugin,
    ))
    .init_asset::<SfxClip>()
    .insert_resource(Localization::new(&options.language))
    .init_resource::<ui_camera::GameArea>()
    .init_resource::<SoundChannels>()
    .init_resource::<SoundSequence>()
    .init_resource::<FixedPlayerInput>()
    .init_resource::<PlayerInput>()
    .add_message::<PlaySound>()
    .add_message::<PauseAudio>()
    .add_message::<UiAnimationCompleted>()
    .add_systems(
        Update,
        (
            ui_update_mutable_text,
            ui_update_gauge_fills,
            ui_advance_window_rect_animations,
            ui_update_rainbow_glyphs,
        ),
    )
    .add_systems(
        PostUpdate,
        ui_camera::fit_frame_cameras
            .before(CameraUpdateSystems)
            .before(TransformSystems::Propagate),
    )
    // Hooks sit between production systems at the points where the caller's
    // inputs enter the fixed battle pass.
    .add_systems(
        FixedUpdate,
        (
            begin_tick.before(lifecycle::advance),
            // Inspection applies menu presses on fixed ticks; the game reads them per frame.
            (
                battle_menu::advance_fixed.pipe(battle_menu::step),
                battle_result::input_fixed,
                square::input_fixed,
                party_switch::input_fixed,
            )
                .chain()
                .after(battle_menu::spin)
                .before(battle_menu::refresh_holds),
            select_commands
                .after(battle_menu::refresh_holds)
                .before(ai_state::turn::advance),
            (|world: &mut World| {
                inspect(world, |world, options, tick| {
                    effect_result::advance(world, &options.effect_result, tick)?;
                    indexed_effect::interrupt(world, &options.indexed_effect, tick);
                    indexed_effect::stall(world, &options.indexed_effect, tick);
                    indexed_effect::trace(world, tick);
                    indexed_effect::apply(world, &options.indexed_effect);
                    Ok(())
                })
            })
            .after(effect::mesh::span::advance)
            .before(effect::common::appearance::advance),
            wait_assets
                .after(effect::dispatch::advance)
                .after(effect::dispatch::visual::advance)
                .before(battle_message::action::advance),
            (|world: &mut World| {
                inspect(world, |world, options, _| {
                    camera::apply(world, &options.camera);
                    // A caller view replaces every camera program for the whole run.
                    if !options.camera_view.is_empty() {
                        let mut owners = world
                            .query_filtered::<Entity, With<battle_camera::CameraContinuation>>();
                        let owners: Vec<_> = owners.iter(world).collect();
                        for owner in owners {
                            world
                                .entity_mut(owner)
                                .insert(battle_camera::CameraContinuation::KeepCurrent)
                                .remove::<battle_camera::runtime::CameraRuntime>();
                        }
                    }
                    Ok(())
                })
            })
            .after(battle_message::action::advance)
            .before(battle_camera::runtime::advance),
        ),
    );
    app.finish();
    app.cleanup();
    // Paused virtual time accumulates no fixed overstep, so readback frames
    // never run fixed ticks; the loop below steps them explicitly.
    app.world_mut()
        .get_resource_mut::<Time<Virtual>>()
        .context("virtual clock is absent")?
        .pause();
    app.world_mut().insert_resource(memory);
    app.world_mut().init_resource::<GameRandom>();
    app.world_mut().insert_resource(sounds);
    app.world_mut().insert_resource(vfs);
    app.world_mut().insert_resource(battle);
    app.world_mut()
        .run_system_once::<_, (), _>(resources::ui_load_gui_resources)
        .map_err(|error| anyhow!("UI resource registration: {error:?}"))?;
    app.world_mut()
        .run_system_once::<_, (), _>(battle_art_load)
        .map_err(|error| anyhow!("battle art registration: {error:?}"))?;
    app.world_mut()
        .run_system_once::<_, (), _>(battle_menu::hud::pointer::load)
        .map_err(|error| anyhow!("selection pointer registration: {error:?}"))?;
    app.world_mut()
        .run_system_once(ui_camera::ui_spawn_cameras)
        .map_err(|error| anyhow!("UI camera registration: {error:?}"))?;
    if let Some(catalog) = catalog {
        app.world_mut().insert_resource(catalog);
    }
    if let Some(text) = text {
        app.world_mut().insert_resource(text);
    }
    if let Some(growth) = growth {
        app.world_mut().insert_resource(growth);
    }
    app.world_mut().insert_resource(BattleSession {
        id: BattleSessionId { value: 1 },
        source: GameScene::Field,
        duration: BattleDuration::UntilExit,
    });
    let root = app
        .world_mut()
        .run_system_once_with(arena::spawn, stage)
        .map_err(|error| anyhow!("stage registration: {error:?}"))?;
    if options.battle_square {
        app.world_mut()
            .entity_mut(root)
            .insert(battle_mode::RequestedMode(EncounterMode::BattleSquare));
    }
    // A caller view stays in place instead of running the opening preset camera.
    if !options.camera_view.is_empty() {
        app.world_mut()
            .entity_mut(root)
            .insert(battle_camera::CameraContinuation::KeepCurrent);
    }
    if let Some(effects) = effects {
        app.world_mut()
            .run_system_once_with(effect::common::register, (root, effects.sprites))
            .map_err(|error| anyhow!("common sprite registration: {error:?}"))?;
        app.world_mut()
            .run_system_once_with(effect::common::defense::register, (root, effects.defense))
            .map_err(|error| anyhow!("defense registration: {error:?}"))?;
        app.world_mut()
            .run_system_once_with(effect::common::gunfire::register, (root, effects.gunfire))
            .map_err(|error| anyhow!("gun-fire registration: {error:?}"))?;
        app.world_mut()
            .run_system_once_with(
                effect::common::appearance::register,
                (root, effects.appearance),
            )
            .map_err(|error| anyhow!("common appearance registration: {error:?}"))?;
        app.world_mut()
            .run_system_once(effect::dispatch::register)
            .map_err(|error| anyhow!("indexed effect registration: {error:?}"))?;
    }
    if let Some(actors) = actors {
        app.world_mut()
            .run_system_once_with(actor::spawn, (root, actors))
            .map_err(|error| anyhow!("actor registration: {error:?}"))?;
    }
    app.world_mut()
        .run_system_once(shadow::spawn)
        .map_err(|error| anyhow!("shadow registration: {error:?}"))?;
    if let Some(party) = party {
        app.world_mut()
            .run_system_once_with(party_state::spawn, party)
            .map_err(|error| anyhow!("party registration: {error:?}"))?;
    }
    if let Some(enemies) = enemies {
        app.world_mut()
            .run_system_once_with(enemy_state::spawn, (root, enemies))
            .map_err(|error| anyhow!("enemy registration: {error:?}"))?;
    }
    if let Some(turns) = turns {
        let turns = (root, turns);
        app.world_mut()
            .run_system_once_with(action::spawn::spawn, &turns)
            .map_err(|error| anyhow!("target group registration: {error:?}"))?;
        app.world_mut()
            .run_system_once_with(turn_state::spawn::spawn, turns)
            .map_err(|error| anyhow!("timer registration: {error:?}"))?;
        app.world_mut()
            .run_system_once(battle_message::spawn)
            .map_err(|error| anyhow!("message registration: {error:?}"))?;
        app.world_mut()
            .run_system_once(battle_menu::spawn)
            .map_err(|error| anyhow!("menu registration: {error:?}"))?;
    }
    if let Some(ai) = ai {
        app.world_mut()
            .run_system_once_with(ai_state::spawn::spawn, (root, ai))
            .map_err(|error| anyhow!("AI registration: {error:?}"))?;
        ai_state::runtime::initialize(app.world_mut());
    }
    action::trigger::sneak(app.world_mut());
    app.world_mut()
        .run_system_once(actor::publish_fixed::<()>)
        .map_err(|error| anyhow!("initial model points: {error:?}"))?;
    if let Some(stream) = options.actor_stream {
        let world = app.world_mut();
        let mut actors = world.query_filtered::<Entity, With<actor::program::AnimationBinding>>();
        let actor = actors.single(world).context("preview actor is absent")?;
        actor::program::start(world, actor, stream)?;
    }
    if options.motion_once {
        let world = app.world_mut();
        let mut players = world.query::<&mut actor::MotionPlayback>();
        for mut player in players.iter_mut(world) {
            player.clock = actor::motion::MotionClock::Once {
                next_frame: 0,
                finished: false,
            };
        }
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: options.image_size.first().copied().unwrap_or(640),
            height: options.image_size.get(1).copied().unwrap_or(480),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
    let target = app
        .world_mut()
        .get_resource_mut::<Assets<Image>>()
        .context("missing image assets")?
        .add(image);
    {
        let world = app.world_mut();
        let mut cameras = world
            .query_filtered::<Entity, (With<Camera>, Without<effect::capture::CaptureCamera>)>();
        let entities: Vec<_> = cameras.iter(world).collect();
        for entity in entities {
            world
                .entity_mut(entity)
                .insert(RenderTarget::Image(target.clone().into()));
        }
    }
    timers::install(app.world_mut(), &options.timers, 0);
    ai::apply(app.world_mut(), &options.ai_status_write)?;
    ai::queue(app.world_mut(), &options.ai_action)?;
    outcome::install(app.world_mut(), &options.outcome)?;
    battle_mode::spawn(app.world_mut());
    scenario::install(app.world_mut(), &options.scenario);
    app.world_mut()
        .run_system_once(crate::mechanics::settle::initialize)
        .map_err(|error| anyhow!("displayed snapshot initialization: {error:?}"))?;
    if !options.party.is_empty() {
        app.world_mut()
            .run_system_once(battle_menu::hud::sample::initialize)
            .map_err(|error| anyhow!("battle UI sample initialization: {error:?}"))?;
        app.world_mut()
            .run_system_once(battle_menu::hud::spawn)
            .map_err(|error| anyhow!("battle UI construction: {error:?}"))?;
        app.world_mut()
            .run_system_once(battle_menu::hud::panel::spawn)
            .map_err(|error| anyhow!("battle status panel construction: {error:?}"))?;
        app.world_mut()
            .run_system_once(battle_menu::hud::detail::spawn)
            .map_err(|error| anyhow!("target-detail window construction: {error:?}"))?;
        app.world_mut()
            .run_system_once(battle_menu::hud::countdown::spawn)
            .map_err(|error| anyhow!("battle countdown construction: {error:?}"))?;
        app.world_mut()
            .run_system_once(battle_menu::hud::pointer::spawn)
            .map_err(|error| anyhow!("selection pointer construction: {error:?}"))?;
    }
    if options.history_warmup {
        warm_history(&mut app)?;
    }
    let ticks = options.tick;
    let fraction = options.fraction;
    let capture_ticks = options.capture_ticks.clone();
    let phases = options.outcome.outcome;
    let mut phase = String::new();
    app.world_mut().insert_resource(Inspection {
        options,
        tick: 0,
        fault: None,
    });
    let sound_log = app
        .world_mut()
        .register_system(presentation_state::log_sound_requests);
    // Registered once, so the voice clock keeps its pause state across ticks.
    let voice_clock = app.world_mut().register_system(advance_sound_voices);
    // Each inspection tick stands for a tick of the game's 30 Hz fixed clock.
    let tick_duration = Duration::from_secs(1) / 30;
    for tick in 1..=ticks {
        app.world_mut()
            .get_resource_mut::<Inspection>()
            .context("inspection state is absent")?
            .tick = tick;
        app.world_mut()
            .try_run_schedule(FixedUpdate)
            .map_err(|error| anyhow!("fixed battle pass: {error:?}"))?;
        // Ticks render no frames, so the stage presents while a history copy
        // waits for the next battle frame boundary. The copy reads the last of
        // these renders, which follows the second tick of the birth battle frame.
        let history_pending = app
            .world_mut()
            .query::<&CaptureSource>()
            .iter(app.world())
            .any(|source| {
                matches!(
                    source.driver,
                    CaptureDriver::History {
                        pending: Some(_),
                        ..
                    }
                )
            });
        if history_pending {
            // Production renders the last frame before a battle frame boundary
            // close to interpolation fraction 1. Overstep one nanosecond below
            // the timestep gives that fraction without a fixed tick, because
            // paused virtual time accumulates no overstep during the warmup.
            let mut time = app
                .world_mut()
                .get_resource_mut::<Time<Fixed>>()
                .context("fixed clock is absent")?;
            let overstep = time.timestep().saturating_sub(Duration::from_nanos(1));
            let current = time.overstep();
            time.discard_overstep(current);
            time.accumulate_overstep(overstep);
            warm_history(&mut app)?;
            // Later fixed passes and readback set their own overstep from zero.
            let mut time = app
                .world_mut()
                .get_resource_mut::<Time<Fixed>>()
                .context("fixed clock is absent")?;
            let current = time.overstep();
            time.discard_overstep(current);
        }
        app.world_mut()
            .run_system_with(sound_log, tick)
            .map_err(|error| anyhow!("sound request log: {error:?}"))?;
        // Audio stays disabled, but voices follow the production frame order so
        // that they end on their decoded duration and effect owners drain: the
        // voice clock consumes one tick, pending voices start, then requests submit.
        app.world_mut()
            .run_system_with(voice_clock, tick_duration)
            .map_err(|error| anyhow!("sound voice clock: {error:?}"))?;
        app.world_mut()
            .run_system_once(start_sound_voices)
            .map_err(|error| anyhow!("sound voice start: {error:?}"))?;
        app.world_mut()
            .run_system_once(presentation::sound::submit)
            .map_err(|error| anyhow!("sound request submission: {error:?}"))?;
        if let Some(fault) = app
            .world_mut()
            .get_resource_mut::<Inspection>()
            .context("inspection state is absent")?
            .fault
            .take()
        {
            return Err(fault.context(format!("inspection tick {tick}")));
        }
        if phases {
            let current = scenario::phase(app.world_mut());
            if current != phase {
                println!("phase tick {tick}: {current}");
                phase = current;
            }
        }
        // Production updates messages once per frame; inspection steps one tick per frame.
        app.world_mut()
            .get_resource_mut::<Messages<actor::program::ActorReleased>>()
            .context("actor release messages are absent")?
            .update();
        if capture_ticks.contains(&tick) {
            set_capture_fraction(&mut app, fraction)?;
            let stem = output
                .file_stem()
                .and_then(|stem| stem.to_str())
                .context("capture output has no file name")?;
            let path = output.with_file_name(format!("{stem}_{tick}.png"));
            capture::save(
                &mut app,
                capture::CaptureTarget::Camera(target.clone()),
                &path,
            )?;
            // The next fixed pass starts its own overstep from zero.
            set_capture_fraction(&mut app, 0.0)?;
        }
    }
    let Inspection { options, .. } = app
        .world_mut()
        .remove_resource::<Inspection>()
        .context("inspection state is absent")?;
    set_capture_fraction(&mut app, options.fraction)?;
    if options.actors {
        app.world_mut()
            .run_system_once(battle_result::hud::spawn)
            .map_err(|error| anyhow!("result UI construction: {error:?}"))?;
    }
    let source = if options.history_image {
        capture::CaptureTarget::Texture(
            app.world_mut()
                .query_filtered::<&StageHistory, With<BattleSceneRoot>>()
                .single(app.world())
                .context("stage history image is absent")?
                .image
                .clone(),
        )
    } else {
        capture::CaptureTarget::Camera(target.clone())
    };
    capture::save(&mut app, source, &output)?;
    if options.history_image {
        let history = app
            .world_mut()
            .query_filtered::<&StageHistory, With<BattleSceneRoot>>()
            .single(app.world())
            .context("stage history owner is absent")?;
        ensure!(history.ready(), "stage history image was not recorded");
        println!(
            "stage history: ready=true size={:?}",
            effect::capture::history::HISTORY_SIZE
        );
    }
    camera::report(app.world_mut());
    // Readback frames submit requests; this audio update starts them for the reports.
    app.world_mut()
        .run_system_once(start_sound_voices)
        .map_err(|error| anyhow!("sound voice preparation: {error:?}"))?;
    if options.points {
        diagnostics::report_poses(app.world_mut());
        menu::report(app.world_mut());
        outcome::report(app.world_mut());
        message::report(app.world_mut());
        commands::report(app.world_mut())?;
        presentation_state::report(app.world_mut())?;
        diagnostics::report(app.world_mut())?;
        ai::report(app.world_mut())?;
        combat::report(app.world_mut(), options.tick == 0)?;
        turn::report(app.world_mut())?;
    }
    Ok(())
}
