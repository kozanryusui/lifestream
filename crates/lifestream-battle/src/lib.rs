//! Runs battle mechanics and fixed-clock actor and effect programs.
//!
//! The crate owns the battle swirl, battle entry, fixed execution and return to
//! the suspended source scene. Battle owns combat state, presentation entities
//! and development inspection. The scene stack suspends and resumes the source
//! scene; application adapters submit requests, and the lifecycle accepts them
//! at the frame boundary.
//! Battle frames run at 15 Hz, on every second 30 Hz fixed tick; menus, results
//! and timers run on every fixed tick. Presentation interpolates between fixed
//! samples. [`frame`] lists the order of the fixed tick.
//!
//! Effect definitions live in the `lifestream-battle-visuals` crate. They build
//! scripts from the [`authoring`] API, and that crate's plugin installs the
//! [`authoring::EffectDefinitions`] lookup that indexed effect dispatch reads.

mod actor;
mod arena;
mod art;
pub mod authoring;
mod camera;
pub mod checks;
mod clock;
pub mod color;
mod effect;
mod encounter;
mod entry;
mod frame;
mod inventory;
mod lifecycle;
mod mechanics;
mod menu;
mod message;
mod mode;
mod party_switch;
pub use party_switch::PartySwitchBattle;
mod presentation;
mod quirks;
mod random;
mod result;
pub mod rotation;
mod shadow;
mod state;
pub mod swirl;
pub mod view;
#[cfg(feature = "dev-tools")]
mod viewer;

pub use state::{
    BattleDuration, BattleRequest, BattleReturn, BattleSession, BattleSessionId, BattleSessions,
    EncounterFailed, EncounterRequest,
};
#[cfg(feature = "dev-tools")]
pub use state::{BattleHandoffPreview, BattleViewerReady};
#[cfg(feature = "dev-tools")]
pub use viewer::BattleViewer;

// The combat rule modules keep their crate paths, such as `crate::action`.
use lifestream_app::game::BattleFramePhase;
use lifestream_app::language::{log_reload_failure, LanguageReload};
use lifestream_app::scene::{run_scene_schedule, Scene, SceneRequest};
use lifestream_ui::{gauge::ui_update_gauge_fills, text::mutable::ui_update_mutable_text};
#[cfg(feature = "dev-tools")]
pub use mechanics::inspect;
pub use mechanics::win::{BattleDefeatRequest, BattleWinRequest};
use mechanics::{action, ai, catalog, chain, combatant, outcome, square, status, turn, wave};

use lifestream_app::state::{AppLoadSystems, AppState};

use bevy::{
    camera::{visibility::VisibilitySystems, CameraUpdateSystems},
    ecs::schedule::ScheduleLabel,
    prelude::*,
    transform::TransformSystems,
};

/// Registers battle lifecycle, development entry and fixed execution.
///
/// The application registers source handoff adapters. Requests are accepted in
/// [`Last`]. While a [`BattleSession`] exists, gate systems run the battle
/// schedules:
///
/// | Schedule | Gate position | Content |
/// | --- | --- | --- |
/// | [`BattleFixedUpdate`] | [`FixedUpdate`] | 15 Hz battle frames; menu, result and timer clocks on every fixed tick |
/// | [`BattleUpdate`] | [`Update`], before mutable text and gauge fills | Menu and result navigation, interpolation of fixed poses, HUD presentation |
/// | [`BattleCameraFit`] | [`PostUpdate`], before camera update and transform propagation | Battle camera frame fitting |
/// | [`BattlePostUpdate`] | [`PostUpdate`], after transform propagation and frustum update, before visibility propagation | Pose publication, culling, effect, label and sound projection |
///
/// Startup registers actor motion assets and invocation release messages. The
/// menu, result and presentation modules add their systems to the
/// [`BattleSystems`] sets of these schedules.
pub struct BattlePlugin;

/// Runs the fixed-tick battle systems; the [`FixedUpdate`] gate runs it while a session exists.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BattleFixedUpdate;

/// Runs the per-frame battle systems; the [`Update`] gate runs it while a session exists.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BattleUpdate;

/// Fits the battle cameras to the window before camera update in [`PostUpdate`].
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BattleCameraFit;

/// Runs the battle systems that read propagated transforms in [`PostUpdate`].
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BattlePostUpdate;

/// Holds the [`Update`] gate of [`BattleUpdate`], so systems outside the battle
/// schedules can order themselves after battle menu input.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BattleUpdateSystems;

impl Plugin for BattlePlugin {
    /// Registers request handling and session teardown before gameplay begins.
    fn build(&self, app: &mut App) {
        app.init_asset::<actor::ActorMotion>()
            // The swirl pops the battle scene after a failed encounter.
            .add_message::<SceneRequest>()
            .add_message::<mechanics::win::BattleWinRequest>()
            .add_message::<mechanics::win::BattleDefeatRequest>()
            .add_systems(
                Update,
                (
                    mechanics::win::apply_win_requests,
                    mechanics::win::apply_defeat_requests,
                ),
            )
            .add_plugins(effect::capture::history::StageHistoryPlugin)
            .init_resource::<effect::capture::CaptureLayers>()
            .init_resource::<state::BattleSessions>()
            .init_resource::<chain::EnemyHpGroups>()
            .init_resource::<clock::BattleClock>()
            .init_resource::<BattleFramePhase>()
            .init_resource::<actor::program::ProgramPhase>()
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                (
                    catalog::battle_catalog_load,
                    art::battle_art_load,
                    menu::hud::pointer::load,
                )
                    .in_set(AppLoadSystems::DerivedResources),
            )
            .add_systems(
                LanguageReload,
                (
                    catalog::battle_catalog_load.pipe(log_reload_failure),
                    art::battle_art_load.pipe(log_reload_failure),
                )
                    .in_set(AppLoadSystems::DerivedResources),
            )
            .configure_sets(
                Last,
                (
                    BattleLifecycleSystems::Request,
                    BattleLifecycleSystems::Prepare,
                    BattleLifecycleSystems::Accept,
                    BattleLifecycleSystems::Spawn,
                    BattleLifecycleSystems::Finish,
                    BattleLifecycleSystems::Cleanup,
                )
                    .chain()
                    .run_if(in_state(AppState::Running)),
            )
            .add_systems(
                Last,
                encounter::prepare.in_set(BattleLifecycleSystems::Prepare),
            )
            .add_systems(
                Last,
                lifecycle::cleanup.in_set(BattleLifecycleSystems::Cleanup),
            )
            .add_systems(Last, swirl::finish.in_set(BattleLifecycleSystems::Finish))
            .add_systems(FixedUpdate, swirl::advance)
            .add_systems(Update, swirl::present)
            .add_message::<state::BattleRequest>()
            .add_message::<state::BattleReturn>()
            .add_message::<state::EncounterRequest>()
            .add_message::<state::EncounterFailed>()
            .add_message::<checks::ExtItemCredited>()
            .add_message::<checks::BattleWon>()
            .add_message::<checks::BattleStatusRequest>()
            .init_resource::<mechanics::external::PendingStatusRequests>()
            .add_systems(
                Update,
                mechanics::external::queue.run_if(in_state(Scene::Battle)),
            )
            .add_systems(OnExit(Scene::Battle), mechanics::external::clear)
            .init_resource::<checks::ExtraDrops>()
            .init_resource::<checks::EnemySteals>()
            .init_resource::<checks::EnemyItemRemovals>()
            .init_resource::<checks::GrowthParameters>()
            .init_resource::<checks::EnemyStatParameters>()
            .init_resource::<checks::FormationSwaps>()
            .init_resource::<checks::LimitLearning>()
            .init_resource::<checks::CommandRules>()
            .add_message::<actor::program::ActorReleased>()
            .add_systems(
                Last,
                (
                    entry::spawn,
                    // Shadows read only the actor registration output, so they follow
                    // all builders. Actors of later formations reach them here too.
                    shadow::spawn,
                    // The setup scripts of the AI initialization select special modes
                    // such as the final duel, which replace the requested mode.
                    mode::spawn,
                    ai::runtime::initialize,
                    action::trigger::sneak,
                    action::lucky::opening,
                    outcome::spawn,
                    mechanics::settle::initialize,
                    menu::hud::sample::initialize,
                    menu::hud::spawn,
                    menu::hud::countdown::spawn,
                    menu::hud::pointer::spawn,
                    menu::hud::panel::spawn,
                    menu::hud::detail::spawn,
                    result::hud::spawn,
                    // The first frame renders the constructed models from their points.
                    actor::publish_fixed::<()>,
                )
                    .chain()
                    .in_set(BattleLifecycleSystems::Spawn),
            )
            .init_schedule(BattleFixedUpdate)
            .init_schedule(BattleUpdate)
            .init_schedule(BattleCameraFit)
            .init_schedule(BattlePostUpdate)
            .add_systems(
                FixedUpdate,
                run_scene_schedule(BattleFixedUpdate)
                    .run_if(resource_exists::<state::BattleSession>),
            )
            .add_systems(
                Update,
                run_scene_schedule(BattleUpdate)
                    .run_if(resource_exists::<state::BattleSession>)
                    .in_set(BattleUpdateSystems)
                    .before(ui_update_mutable_text)
                    .before(ui_update_gauge_fills),
            )
            .add_systems(
                PostUpdate,
                (
                    run_scene_schedule(BattleCameraFit)
                        .before(CameraUpdateSystems)
                        .before(TransformSystems::Propagate),
                    run_scene_schedule(BattlePostUpdate)
                        .after(TransformSystems::Propagate)
                        .after(CameraUpdateSystems)
                        .after(VisibilitySystems::UpdateFrusta)
                        .before(VisibilitySystems::VisibilityPropagate),
                )
                    .run_if(resource_exists::<state::BattleSession>),
            )
            .configure_sets(
                BattleUpdate,
                (menu::MenuInputSystems, BattleSystems::Present).chain(),
            )
            .configure_sets(BattleFixedUpdate, BattleSystems::Frame.run_if(clock::due))
            .add_systems(BattleUpdate, effect::dispatch::poll)
            .add_systems(Update, menu::publish_clock_hold.after(BattleUpdateSystems))
            .add_systems(
                BattleUpdate,
                (
                    menu::pause,
                    menu::advance.pipe(menu::step),
                    result::input,
                    square::input,
                    party_switch::input,
                )
                    .chain()
                    .in_set(menu::MenuInputSystems),
            )
            .add_systems(
                BattleUpdate,
                (
                    // Staged poses replace the interpolated placement, and carrier
                    // tracks compose with that final placement.
                    (actor::staging::pose::present, arena::carry::present)
                        .chain()
                        .after(presentation::interpolate),
                    camera::present::advance,
                    actor::appearance::present,
                    arena::fade::present,
                    arena::wipe::present,
                    shadow::present,
                    message::hud::present,
                )
                    .in_set(BattleSystems::Present),
            )
            .add_systems(BattleCameraFit, camera::frame::fit)
            .add_systems(
                BattlePostUpdate,
                (
                    camera::frame::cull,
                    actor::publish_presented,
                    (
                        effect::sprite::present,
                        effect::sprite::present_color,
                        effect::mesh::present,
                        effect::mesh::fragment::blend,
                        effect::trail::present,
                        effect::line::present,
                        effect::polygon::present,
                        effect::screen_layer::present,
                        effect::point::present,
                        effect::lightning::present,
                    ),
                    effect::marker::present.after(actor::publish_presented),
                    effect::screen::present,
                )
                    .in_set(BattleSystems::Post),
            );
        frame::configure(app);
        menu::configure(app);
        result::configure(app);
        presentation::configure(app);
        #[cfg(feature = "dev-tools")]
        app.init_resource::<state::BattleViewerReady>()
            .add_systems(
                Last,
                viewer::prepare.in_set(BattleLifecycleSystems::Prepare),
            )
            .add_systems(Update, viewer::exit.run_if(in_state(AppState::Running)));
    }
}

/// Groups battle systems inside the battle schedules.
///
/// | Set | Schedule | Runs when | Order |
/// | --- | --- | --- | --- |
/// | [`BattleSystems::Present`] | [`BattleUpdate`] | Every run | After menu input |
/// | [`BattleSystems::Post`] | [`BattlePostUpdate`] | Every run | Systems order themselves after pose publication where they read actor points |
/// | [`BattleSystems::Fixed`] | [`BattleFixedUpdate`] | Every run | [`frame::FramePhase`] orders its systems in phases |
/// | [`BattleSystems::Frame`] | [`BattleFixedUpdate`] | The battle clock marks the tick due | Its systems also belong to a [`frame::FramePhase`] |
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BattleSystems {
    /// Interpolates fixed samples and updates HUD presentation each frame.
    Present,
    /// Projects presented poses into effects, labels, cameras and sound.
    Post,
    /// Runs menu, result, timer and display clocks on every fixed tick.
    Fixed,
    /// Runs 15 Hz battle frames on every second fixed tick.
    Frame,
}

/// Orders source handoff adapters around battle scene construction in Last.
///
/// Request publishes source readiness. Prepare loads viewer assets. Accept
/// suspends the source and inserts the session before Spawn consumes it. Finish
/// restores the source and removes the session before Cleanup removes scene roots.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BattleLifecycleSystems {
    /// Publishes source readiness and development handoff requests.
    Request,
    /// Loads viewer assets before accepting scene ownership.
    Prepare,
    /// Suspends the source and installs the accepted session.
    Accept,
    /// Constructs the accepted scene and initializes battle state.
    Spawn,
    /// Restores the source and removes a returned session.
    Finish,
    /// Removes scene roots after session retirement.
    Cleanup,
}
