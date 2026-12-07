//! Opens the party menu from an accepted world scene and returns from it.
//!
//! The scene remains authoritative while fixed gameplay is paused. The world
//! owns the menu fades: [`follow`] requests the menu when the fade covers the
//! scene, restores the leader and fades in when the menu scene pops, and
//! resumes gameplay when the fade is transparent again.
//!
//! | Phase | Ends when |
//! | --- | --- |
//! | [`WorldMenuPhase::Covering`] | the fade reaches 255; writes [`WorldMenuRequest`] |
//! | [`WorldMenuPhase::Requested`] | the menu scene suspends the world |
//! | [`WorldMenuPhase::Open`] | the menu scene pops; restores the leader and starts the return fade |
//! | [`WorldMenuPhase::Uncovering`] | the fade reaches zero; gameplay resumes |

use crate::schedule::WorldFixedUpdate;
use crate::vehicles::SavedControl;
use crate::{encounter, is_bridge, WorldModel};
use crate::{
    WorldAudio, WorldDialog, WorldFade, WorldFrameSystems, WorldLeader, WorldPhase, WorldRuntime,
    WorldSimulation,
};
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{FixedPlayerInput, InputButton};
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_app::state::AppState;
use lifestream_media::audio::StopSound;
use lifestream_types::{SoundChannel, WindowId};
use lifestream_ui::dialog::{DialogHost, DialogPhase};
use log::{error, info};

/// Pauses eligible world gameplay before the next authoritative snapshot when Menu is accepted.
fn open(
    input: Res<FixedPlayerInput>,
    stack: Res<State<SceneStack>>,
    mut simulation: ResMut<WorldSimulation>,
    mut runtime: ResMut<WorldRuntime>,
    dialog: Res<WorldDialog>,
    dialogs: Res<DialogHost>,
    mut fade: ResMut<WorldFade>,
    mut audio: ResMut<WorldAudio>,
    mut memory: ResMut<GameMemory>,
    mut stops: MessageWriter<StopSound>,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    if stack.active != Scene::World {
        return;
    }
    if !input.was_pressed(InputButton::Menu) {
        return;
    }
    if !simulation.running()
        || !runtime.state.control
        || dialogs.slot(&WindowId::FIRST).phase() != DialogPhase::Idle
    {
        return;
    }
    let Some(actor) = simulation
        .controlled
        .as_ref()
        .and_then(|identity| simulation.actors.get(identity))
    else {
        return;
    };
    if actor.model.as_ref() == Some(&WorldModel::Highwind) {
        if let Err(error) = runtime.vm.request_system(6) {
            error!("Could not request Highwind menu event: {error:#}");
            simulation.fail(&mut next);
        }
        return;
    }
    let Some(terrain) = actor.terrain.as_ref() else {
        return;
    };
    // The input mask 0x47 admits foot models and Buggy; terrain 0x0e blocks Menu.
    if !matches!(
        actor.model.as_ref(),
        Some(WorldModel::Cloud | WorldModel::Tifa | WorldModel::Cid | WorldModel::Buggy)
    ) || is_bridge(&terrain.attributes.terrain)
    {
        return;
    }
    let area = usize::from(terrain.attributes.encounter_area);
    if let Some(name) = dialog.messages.get(area) {
        memory.memory.capture_world_area_name(name);
    }
    if let Some(stop) = audio.release_vehicle() {
        stops.write(stop);
    }
    fade.request(16, true);
    simulation.menu = WorldMenuPhase::Covering;
    info!("Started world party-menu fade-out");
}

/// Names the step of the world party-menu round trip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WorldMenuPhase {
    /// No party menu is open.
    #[default]
    Closed,
    /// The fade covers the scene before the menu request.
    Covering,
    /// The menu request waits for the menu scene.
    Requested,
    /// The menu scene suspends the world.
    Open,
    /// The return fade uncovers the scene while gameplay stays paused.
    Uncovering,
}

/// Advances the world party-menu round trip in the fixed frame.
///
/// Runs after [`open`]. The menu scene push and pop arrive through
/// [`WorldSimulation::suspended`].
fn follow(
    mut requests: MessageWriter<WorldMenuRequest>,
    mut stops: MessageWriter<StopSound>,
    mut simulation: ResMut<WorldSimulation>,
    mut runtime: ResMut<WorldRuntime>,
    mut fade: ResMut<WorldFade>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
) {
    match simulation.menu {
        WorldMenuPhase::Covering if fade.intensity == 255 => {
            // A movement loop started in the same rendered frame as the menu's
            // stop restarts after it, so the loop stops again before the menu.
            stops.write(StopSound {
                channel: SoundChannel::Channel4,
            });
            requests.write(WorldMenuRequest);
            simulation.menu = WorldMenuPhase::Requested;
        }
        WorldMenuPhase::Requested if simulation.suspended => {
            simulation.menu = WorldMenuPhase::Open;
        }
        WorldMenuPhase::Open if !simulation.suspended => {
            return_from_menu(&memory, &mut simulation, &mut runtime, &mut fade);
            encounter::publish_underwater(&mut memory, &catalog);
            simulation.menu = WorldMenuPhase::Uncovering;
        }
        WorldMenuPhase::Uncovering if fade.intensity == 0 => {
            simulation.menu = WorldMenuPhase::Closed;
            info!("Completed world party-menu transition");
        }
        _ => {}
    }
}

/// Orders menu acceptance before world snapshot, movement, and script execution.
/// The running-state gate ensures required game memory exists before area capture.
pub(crate) fn register(app: &mut App) {
    app.add_message::<WorldMenuRequest>().add_systems(
        WorldFixedUpdate,
        (open, follow)
            .chain()
            .in_set(WorldMenuSystems)
            .before(WorldFrameSystems::Snapshot)
            .run_if(in_state(AppState::Running))
            .run_if(in_state(WorldPhase::Ready)),
    );
}

/// Reports party entry after the world fade covers the scene.
#[derive(Message)]
pub struct WorldMenuRequest;

/// Restores the playable leader from party memory and starts the menu return fade.
fn return_from_menu(
    memory: &GameMemory,
    simulation: &mut WorldSimulation,
    runtime: &mut WorldRuntime,
    fade: &mut WorldFade,
) {
    let party = memory.memory.party_members();
    let leader = if party.iter().any(|id| id.to_raw() == 0) {
        WorldLeader::Cloud
    } else if party.iter().any(|id| id.to_raw() == 2) {
        WorldLeader::Tifa
    } else if party.iter().any(|id| id.to_raw() == 8) {
        WorldLeader::Cid
    } else {
        WorldLeader::Cloud
    };
    let leader_model = match leader {
        WorldLeader::Cloud => WorldModel::Cloud,
        WorldLeader::Tifa => WorldModel::Tifa,
        WorldLeader::Cid => WorldModel::Cid,
    };
    let controlled = simulation.controlled;
    let playable = simulation.playable_leader().cloned();
    if let Some(actor) = playable
        .as_ref()
        .and_then(|identity| simulation.actors.get_mut(identity))
    {
        actor.model = Some(leader_model);
        if playable == controlled {
            runtime.state.saved.controlled_model = SavedControl::Actor(leader_model).to_saved();
        }
        runtime.state.configuration.leader = leader;
    }
    fade.request(16, false);
}

/// Accepts world party-menu input before actor snapshots and application forwarding.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldMenuSystems;
