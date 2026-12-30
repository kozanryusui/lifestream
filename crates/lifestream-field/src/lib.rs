//! Loads field scenes and runs field scripts and exploration.
//!
//! Field owns scene entities, movement, VM hosting and dialog completion.
//! Application and menu adapters consume its requests. Fixed simulation runs at
//! 30 Hz; model, camera and UI presentation use render-time interpolation.
//!
//! The crate assembles the field loader, VM integration, background,
//! camera, model, trigger, movement, animation, debug, and compatibility-quirk
//! subsystems. Runtime ownership is split into submodules so each field
//! domain consumes FLD data and emits Bevy components or messages
//! for its part of the frame.

use crate::map::jump::{FieldMapJumpPlacement, FieldMapJumpSpawn};
use lifestream_app::scene::{
    run_scene_schedule, FieldEntry, FieldScene, Scene, SceneFailed, SceneRequest, SceneStack,
};
use lifestream_app::{game::GameMemory, state::AppState, vfs::VFS};
use lifestream_media::audio::AudioUpdateSystems;
use lifestream_ui::fade::FadeSystems;

use anyhow::Result as AnyResult;
use bevy::{
    asset::AssetEventSystems,
    ecs::{message::MessageReader, schedule::ScheduleLabel, system::SystemParam},
    prelude::*,
    transform::TransformSystems,
};
use lifestream_formats::FLD;
use lifestream_state::FF7Memory;
use lifestream_vm_field::{FieldRotation, FieldVM};
use log::info;

pub mod animation;
pub mod background;
mod body;
pub mod camera;
mod companion;
pub mod data;
#[cfg(feature = "dev-tools")]
pub mod debug;
pub mod encounter;
pub mod entity;
pub(crate) mod helpers;
pub mod input;
pub mod map;
pub mod model;
pub mod movement;
pub mod movie;
pub mod placement;
pub mod quirks;
pub mod save;
pub mod simulation;
pub mod triggers;
pub mod vm;
pub mod world_exit;

use animation::FieldAnimationPlugin;
use background::FieldBackgroundPlugin;
use camera::FieldCameraPlugin;
use entity::FieldEntityPlugin;
use helpers::FieldHelperPlugin;
use input::FieldInputPlugin;
use map::{jump::FieldDeparture, walkmesh::FieldWalkmeshPlugin, FieldMapPlugin};
use model::FieldModelPlugin;
use movement::FieldMovementPlugin;
use movie::FieldMoviePlugin;
use quirks::FieldQuirksPlugin;
use triggers::FieldTriggerPlugin;
use vm::{FieldVmInitialized, FieldVmPlugin, PendingFieldVm};

/// Marks an entity as owned by the active field scene.
///
/// Bevy removes entities with this bundle when [`FieldPhase::Exit`] starts or
/// when the field leaves the scene stack. Child entities are removed through Bevy's linked [`Children`] relationship,
/// so field roots can own hierarchy cleanup without each subsystem tracking
/// every descendant.
#[derive(Bundle)]
pub(crate) struct FieldSceneEntity {
    /// State-scoped cleanup marker consumed by Bevy when [`FieldPhase::Exit`] is entered.
    despawn_on_enter: DespawnOnEnter<FieldPhase>,
    /// Cleanup marker consumed when the field leaves the scene stack.
    despawn_on_exit: DespawnOnExit<FieldScene>,
}

impl FieldSceneEntity {
    /// Builds the field-scene ownership marker.
    pub fn new() -> Self {
        Self {
            despawn_on_enter: DespawnOnEnter(FieldPhase::Exit),
            despawn_on_exit: DespawnOnExit(FieldScene),
        }
    }
}

/// Stores accepted field data until the content pass consumes model buffers.
#[derive(Resource)]
pub struct Field {
    /// Field archive data loaded from `ff7/data/field`, after the
    /// [`data::FieldDataTransforms`]; other plugins read its name.
    pub fld: FLD,
    /// Validated model payloads consumed by the content-load pass.
    pub(crate) models: Vec<model::FieldModelPayload>,
    /// Characters that replace those of the field models.
    pub(crate) cast: model::FieldCast,
}

/// Tracks field loading, gameplay, map jump pauses and scene cleanup.
///
/// It exists while the field is on the scene stack and starts at
/// [`FieldPhase::Load`] when the field scene starts, so the staged field
/// loads. A map jump moves it through [`FieldPhase::Exit`] back to
/// [`FieldPhase::Load`]. It ends when the field leaves the stack.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, SubStates)]
#[source(FieldScene = FieldScene)]
pub enum FieldPhase {
    /// Indicates that field data is available for content setup.
    #[default]
    Load,
    /// Stops field setup after required destination initialization fails.
    Failed,
    /// Indicates that regular field gameplay systems can run.
    Ready,
    /// Indicates that a map jump has stopped regular field gameplay.
    Paused,
    /// Indicates that the old field scene is removed: before the next field
    /// load, or while the field waits for the world map or a minigame to replace it.
    Exit,
}

/// Ordered `OnEnter(FieldPhase::Load)` sets used during field setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub enum FieldDataLoadedSystems {
    /// Clears transient messages left by the previous field before setup starts.
    ClearTransient,
    /// Initializes shared field VM state before field content consumes it.
    VmInit,
    /// Loads field content after field VM state is available.
    ContentLoad,
    /// Adds components and field-model dependent entities after model load.
    ModelSetup,
    /// Replays init script calls into subsystem messages.
    VmDispatch,
    /// Runs [`FieldApply`] on the replayed calls, then load-only follow-ups.
    VmApply,
    /// Applies initialization animation requests after concrete entity state exists.
    Presentation,
    /// Clears initialization messages that systems outside [`FieldApply`]
    /// would otherwise read again in the first fixed tick.
    Cleanup,
    /// Requests [`FieldPhase::Ready`] after init script calls have applied.
    Finalize,
}

/// Ordered flush sets used where later systems must query deferred commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub enum FieldFlushSystems {
    /// Flushes content-load commands before field-model dependent setup runs.
    ContentLoad,
    /// Flushes subsystem apply commands before later systems query applied entities.
    VmApply,
    /// Flushes presentation commands before startup messages are cleared.
    Presentation,
}

/// Ordered field-VM sets used by the authoritative field frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub enum FieldVmSystems {
    /// Runs the field VM tick after authoritative field state update.
    VmTick,
    /// Runs [`FieldApply`] on the commands of the tick; adapters outside the
    /// field crate add their own apply systems here.
    VmApply,
}

/// Applies the subsystem messages of script commands to field entities.
///
/// The fixed tick runs this schedule after the VM tick and the field load runs
/// it after the init call replay. Both use the same system instances, so each
/// message is read once. Its sets run in [`FieldApplySystems`] order with a
/// flush after each set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ScheduleLabel)]
pub struct FieldApply;

/// Ordered sets of the [`FieldApply`] schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub enum FieldApplySystems {
    /// Spawns and assigns entities from model and line definitions.
    DefineEntities,
    /// Binds assigned entities to party, talk, and other entity metadata, after
    /// the inserted [`FieldEntity`](entity::FieldEntity) components are queryable.
    BindEntities,
    /// Applies the remaining script commands to concrete subsystems.
    Apply,
}

/// Runs the per-frame field systems while a field is loaded.
///
/// The [`Update`] gate runs it after audio updates while the field is on the
/// scene stack, also while a battle or a menu suspends the field.
/// Its systems keep their own run conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ScheduleLabel)]
pub struct FieldUpdate;

/// Contains the [`Update`] gate that runs [`FieldUpdate`].
///
/// Systems that read movie or fade state written by field systems in the same
/// frame order themselves after this set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub struct FieldUpdateSystems;

/// Runs field model presentation that reads propagated transforms while a field is loaded.
///
/// The [`PostUpdate`] gate runs it after transform propagation and before asset
/// events, so material changes reach this frame's render extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ScheduleLabel)]
pub struct FieldPostUpdate;

/// Ordered `FixedUpdate` sets used by the authoritative 30 Hz field frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub enum FieldFrameSystems {
    /// Arbitrates field-owned player input before any gameplay consumer runs.
    InputArbitration,
    /// Finalizes engine state and writes VM-visible values before VM ticking.
    StateUpdate,
    /// Advances input-driven movement after script command application.
    Simulation,
}

/// Registers field loading, VM hosting, exploration and scene-owned UI adapters.
pub struct FieldPlugin;

impl Plugin for FieldPlugin {
    fn build(&self, app: &mut App) {
        simulation::configure(app);
        ui::configure(app);
        let field_loaded = in_state(FieldScene);
        app.init_schedule(FieldUpdate)
            .init_schedule(FieldPostUpdate)
            .add_systems(
                Update,
                run_scene_schedule(FieldUpdate)
                    .in_set(FieldUpdateSystems)
                    .after(AudioUpdateSystems)
                    .run_if(field_loaded.clone()),
            )
            .add_systems(
                PostUpdate,
                run_scene_schedule(FieldPostUpdate)
                    .after(TransformSystems::Propagate)
                    .before(AssetEventSystems)
                    .run_if(field_loaded),
            )
            .add_plugins(FieldLoaderPlugin)
            .add_plugins(FieldInputPlugin)
            .add_plugins(FieldHelperPlugin)
            .add_plugins(encounter::FieldEncounterPlugin)
            .configure_sets(
                OnEnter(FieldPhase::Load),
                (
                    FieldDataLoadedSystems::ClearTransient,
                    FieldDataLoadedSystems::VmInit,
                    FieldDataLoadedSystems::ContentLoad,
                    FieldFlushSystems::ContentLoad,
                    FieldDataLoadedSystems::ModelSetup,
                    FieldDataLoadedSystems::VmDispatch,
                    FieldDataLoadedSystems::VmApply,
                    FieldFlushSystems::VmApply,
                    FieldDataLoadedSystems::Presentation,
                    FieldFlushSystems::Presentation,
                    FieldDataLoadedSystems::Cleanup,
                    FieldDataLoadedSystems::Finalize,
                )
                    .chain(),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                (
                    ApplyDeferred.in_set(FieldFlushSystems::ContentLoad),
                    ApplyDeferred.in_set(FieldFlushSystems::VmApply),
                    ApplyDeferred.in_set(FieldFlushSystems::Presentation),
                ),
            )
            .configure_sets(
                FixedUpdate,
                (
                    FieldFrameSystems::InputArbitration,
                    FieldFrameSystems::StateUpdate,
                    FieldVmSystems::VmTick,
                    FieldVmSystems::VmApply,
                    FieldFlushSystems::VmApply,
                    FieldFrameSystems::Simulation,
                )
                    .chain()
                    .run_if(field_frame_active),
            )
            .add_systems(
                FixedUpdate,
                ApplyDeferred.in_set(FieldFlushSystems::VmApply),
            )
            .init_schedule(FieldApply)
            .configure_sets(
                FieldApply,
                (
                    FieldApplySystems::DefineEntities,
                    FieldApplySystems::BindEntities,
                    FieldApplySystems::Apply,
                )
                    .chain(),
            )
            .add_systems(
                FieldApply,
                (
                    ApplyDeferred
                        .after(FieldApplySystems::DefineEntities)
                        .before(FieldApplySystems::BindEntities),
                    ApplyDeferred
                        .after(FieldApplySystems::BindEntities)
                        .before(FieldApplySystems::Apply),
                    ApplyDeferred.after(FieldApplySystems::Apply),
                ),
            )
            .add_systems(
                FixedUpdate,
                // Map jumps inside the schedule read the fade state of this tick.
                field_run_apply
                    .in_set(FieldVmSystems::VmApply)
                    .after(FadeSystems::ApplyRequests)
                    .run_if(field_running),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                field_run_apply.in_set(FieldDataLoadedSystems::VmApply),
            )
            .add_systems(
                FixedUpdate,
                body::field_body_begin_tick
                    .before(FieldFrameSystems::StateUpdate)
                    .run_if(field_running),
            )
            .init_resource::<FieldExitFrame>()
            .add_systems(
                FixedUpdate,
                field_frame_reset_exit
                    .before(FieldFrameSystems::InputArbitration)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                body::field_body_present
                    .before(camera::position::camera_positioning_update_camera_window)
                    .run_if(field_running),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                body::field_body_present.in_set(FieldDataLoadedSystems::Presentation),
            )
            .add_plugins(FieldVmPlugin)
            .configure_sets(
                OnEnter(FieldPhase::Load),
                (
                    FieldDataLoadedSystems::ContentLoad,
                    FieldDataLoadedSystems::ModelSetup,
                    FieldDataLoadedSystems::VmDispatch,
                    FieldDataLoadedSystems::VmApply,
                    FieldDataLoadedSystems::Presentation,
                    FieldDataLoadedSystems::Finalize,
                )
                    .run_if(resource_exists::<FieldVmInitialized>),
            )
            .add_plugins(FieldMapPlugin)
            .add_plugins(FieldBackgroundPlugin)
            .add_plugins(FieldCameraPlugin)
            .add_plugins(FieldWalkmeshPlugin)
            .add_plugins(FieldTriggerPlugin)
            .add_plugins(FieldModelPlugin)
            .add_plugins(FieldMoviePlugin)
            .add_plugins(FieldAnimationPlugin)
            .add_plugins(FieldEntityPlugin)
            .add_plugins(FieldMovementPlugin)
            .add_plugins(FieldQuirksPlugin)
            .add_systems(
                OnEnter(FieldPhase::Load),
                field_finalize_load.in_set(FieldDataLoadedSystems::Finalize),
            )
            .add_systems(OnEnter(FieldPhase::Failed), field_report_failure);
    }
}

/// Registers field load requests and field lifecycle state.
pub struct FieldLoaderPlugin;

impl Plugin for FieldLoaderPlugin {
    fn build(&self, app: &mut App) {
        app.add_sub_state::<FieldPhase>()
            .init_resource::<data::FieldDataTransforms>()
            .add_systems(
                Update,
                field_load_request_listener.run_if(in_state(AppState::Running)),
            )
            .add_systems(OnExit(FieldScene), field_release_data);
    }
}

/// Drops the field archive of a field that is no longer loaded.
///
/// A field under a battle or a menu stays loaded; the field leaves memory
/// when the world map, the title or a failure ends the field scene.
fn field_release_data(mut commands: Commands) {
    commands.remove_resource::<Field>();
}

/// Loads a [`FieldEntry`] field by archive name without a transition effect.
///
/// Consumes the first unread request during each update. Later requests remain
/// unread until a following update, subject to message retention. A requested
/// spawn applies like a map-jump spawn: only when the init scripts enable
/// movement control.
fn field_load_request_listener(
    mut commands: Commands,
    mut events: MessageReader<FieldEntry>,
    map_list: Res<map::FieldMapList>,
    vfs_res: Res<VFS>,
    transforms: Res<data::FieldDataTransforms>,
    memory: Res<GameMemory>,
    mut start: FieldStart,
) -> Result {
    if let Some(event) = events.read().next() {
        let field = data::load_field(&vfs_res, &event.name, &memory.memory, &transforms)?;
        let map_id = map_list.map_id_for_field_name(&event.name)?;

        field_insert_loaded_data(&mut commands, &vfs_res, field, map_id, None)?;
        // The insert follows the pending-spawn removal of the data insert above.
        if let Some(spawn) = &event.spawn {
            commands.insert_resource(FieldMapJumpSpawn {
                x: spawn.x,
                y: spawn.y,
                walkmesh: spawn.walkmesh,
                direction: FieldRotation::from_raw(spawn.direction),
                placement: FieldMapJumpPlacement::GatedByMovementControl,
            });
        }
        start.enter_load();
    }
    Ok(())
}

/// Validates destination scripts before storing field data for activation.
///
/// The caller must enter [`FieldPhase::Load`] after any required
/// transition effect has completed so field-content setup uses this data.
/// Optional replacement memory remains staged until destination initialization succeeds.
pub fn field_insert_loaded_data(
    commands: &mut Commands,
    vfs: &VFS,
    field: data::LoadedField,
    map_id: u16,
    memory: Option<FF7Memory>,
) -> AnyResult<()> {
    let data::LoadedField { fld, cast } = field;
    let vm = FieldVM::from_field(&fld, map_id)?;
    let models = model::prepare_field_models(vfs, &fld, &cast)?;
    map::jump::field_map_jump_clear_pending(commands);
    commands.remove_resource::<FieldVmInitialized>();
    commands.insert_resource(PendingFieldVm {
        vm: Some(vm),
        memory,
    });
    commands.insert_resource(Field { fld, models, cast });
    Ok(())
}

/// Starts the load of the staged [`Field`].
///
/// A field on the scene stack moves to [`FieldPhase::Load`]. Otherwise the
/// field scene is requested; it starts in [`FieldPhase::Load`]. New games,
/// Continue, startup loads, minigame returns and the world-to-field handoff
/// enter the field this way.
#[derive(SystemParam)]
pub struct FieldStart<'w> {
    /// Field phase while the field is on the scene stack.
    phase: Option<Res<'w, State<FieldPhase>>>,
    /// Field phase request.
    next: ResMut<'w, NextState<FieldPhase>>,
    /// Scene request writer.
    scenes: MessageWriter<'w, SceneRequest>,
}

impl FieldStart<'_> {
    /// Loads the staged field data, or requests the field scene that loads it.
    pub fn enter_load(&mut self) {
        if self.phase.is_some() {
            self.next.set(FieldPhase::Load);
        } else {
            self.scenes.write(SceneRequest::Goto(Scene::Field));
        }
    }
}

/// Finalizes field loading after the data-loaded startup pass has run.
///
/// The requested [`FieldPhase::Ready`]
/// transition is applied by Bevy's next state-transition pass.
fn field_finalize_load(field: Option<Res<Field>>, mut next_state: ResMut<NextState<FieldPhase>>) {
    if matches!(
        *next_state,
        NextState::Pending(FieldPhase::Ready | FieldPhase::Failed)
            | NextState::PendingIfDifferent(FieldPhase::Ready | FieldPhase::Failed)
    ) {
        return;
    }

    info!(
        "Field loaded: {}",
        field
            .as_ref()
            .map_or("unknown", |field| field.fld.name.as_str())
    );
    next_state.set(FieldPhase::Ready);
}

/// Runs the [`FieldApply`] schedule.
///
/// Registered in the fixed tick after the VM tick and in the field load after
/// the init call replay.
pub(crate) fn field_run_apply(world: &mut World) {
    world.run_schedule(FieldApply);
}

/// Returns whether the field frame sets run.
///
/// The world map, battles, menus and minigames own the frame while they are
/// active, so the field frame stops for them, as the original stops calling
/// the field module while the menu module runs. It runs while the title or
/// the game over screen loads a field. It also stops when
/// the field handed the window to the world map, a minigame or a battle: fixed
/// catch-up ticks can run before the application applies the request in
/// [`Last`], and the field must not change memory or request another battle
/// after the handoff.
fn field_frame_active(
    stack: Res<State<SceneStack>>,
    departure: Option<Res<FieldDeparture>>,
    exit: Res<FieldExitFrame>,
) -> bool {
    !exit.battle
        && !departure.is_some_and(|departure| matches!(*departure, FieldDeparture::HandedOff(_)))
        && !matches!(
            stack.active,
            Scene::World | Scene::Battle | Scene::Menu | Scene::Minigame(_)
        )
}

/// Records whether the field starts a battle or a map jump in the current fixed frame.
///
/// A scripted battle request in the script tick or an accepted map jump in
/// [`FieldApply`] sets it; [`field_frame_reset_exit`] clears it before the
/// next frame's state update. While it is set, entity processing skips the
/// frame: movement, turns, ladders, jumps, display offsets, animation steps and
/// script visibility updates. The frame that starts the battle swirl or the map
/// fade therefore shows the entities as the preceding frame left them. Field
/// `blin70_3` hides Rufus in the frame of its battle request, so he stays
/// visible in the swirl.
#[derive(Resource, Debug, Default)]
pub(crate) struct FieldExitFrame {
    /// Whether a battle or a map jump started in this fixed frame.
    pub(crate) requested: bool,
    /// Whether a scripted or random battle was requested in this rendered
    /// frame. It stops the field until [`PreUpdate`] of the next frame clears
    /// it, so a frame never requests two battles.
    pub(crate) battle: bool,
}

/// Clears [`FieldExitFrame`] at the start of a running field frame.
fn field_frame_reset_exit(mut exit: ResMut<FieldExitFrame>) {
    exit.requested = false;
}

/// Returns whether entity processing runs in this fixed frame; see [`FieldExitFrame`].
pub(crate) fn field_entities_advance(exit: Res<FieldExitFrame>) -> bool {
    !exit.requested
}

/// Registers messages whose instances belong to the field that sent them.
///
/// Each registered message type is cleared in
/// [`FieldDataLoadedSystems::ClearTransient`], so a new field never reads a
/// message that the previous field left behind.
pub(crate) trait AddFieldMessage {
    /// Registers message type `T` and its clear at field load.
    fn add_field_message<T: Message>(&mut self) -> &mut Self;
}

impl AddFieldMessage for App {
    fn add_field_message<T: Message>(&mut self) -> &mut Self {
        self.add_message::<T>().add_systems(
            OnEnter(FieldPhase::Load),
            clear_field_messages::<T>.in_set(FieldDataLoadedSystems::ClearTransient),
        )
    }
}

/// Drops the queued messages of type `T`.
pub(crate) fn clear_field_messages<T: Message>(mut messages: ResMut<Messages<T>>) {
    messages.clear();
}

/// Returns whether field gameplay runs: the field is ready and owns the scene.
///
/// A field on the scene stack under a battle or a menu does not run.
pub fn field_running(phase: Option<Res<State<FieldPhase>>>, scene: Res<State<Scene>>) -> bool {
    phase
        .as_ref()
        .is_some_and(|phase| *phase.get() == FieldPhase::Ready)
        && *scene.get() == Scene::Field
}

/// Reports a failed field load to the scene director when [`FieldPhase::Failed`] starts.
fn field_report_failure(mut failed: MessageWriter<SceneFailed>) {
    failed.write(SceneFailed(Scene::Field));
}

pub mod ui;
