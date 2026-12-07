//! Accepts world load requests and starts resource initialization.
//!
//! Last installs a script session from persistent memory. Entering the
//! initializing state lets each module replace its scene resources before
//! scripts run. Request producers install saved or boundary memory first.

use super::WorldResources;
use crate::{
    catalog::selection, vm::WorldRuntime, WorldArrival, WorldConfiguration, WorldEarlyMainTheme,
    WorldLeader, WorldMapKind, WorldPhase,
};
use lifestream_app::game::GameMemory;
use lifestream_app::scene::{Scene, SceneReentry, SceneRequest, SceneStack};

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use log::{error, info};
/// Installs a requested world in Last after source gameplay reaches the handoff boundary.
///
/// Producers install saved or boundary memory before inserting [`WorldArrival`].
/// Resource owners rebuild scene state when [`WorldPhase::Load`] begins. A
/// world that replaces another scene requests [`Scene::World`] here, so the
/// world becomes the active scene at the handoff.
pub(crate) fn accept(
    request: Res<WorldArrival>,
    mut commands: Commands,
    game_memory: Res<GameMemory>,
    resources: Res<WorldResources>,
    early_main_theme: Res<WorldEarlyMainTheme>,
    stack: Res<State<SceneStack>>,
    mut world_state: ResMut<NextState<WorldPhase>>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    let request = request.as_ref().clone();
    commands.remove_resource::<WorldArrival>();
    let arrival = request;
    let memory = &game_memory.memory;
    let party = memory.party_members();
    let leader = if party.contains(&CharacterId::Cloud) {
        WorldLeader::Cloud
    } else if party.contains(&CharacterId::Tifa) {
        WorldLeader::Tifa
    } else if party.contains(&CharacterId::Cid) {
        WorldLeader::Cid
    } else {
        WorldLeader::Cloud
    };
    let saved = match memory.world_snapshot() {
        Ok(saved) => saved,
        Err(error) => {
            error!("World snapshot is unreadable: {error:#}");
            return;
        }
    };
    let story = memory.world_story();
    let selection = selection::select(&arrival, &story, *early_main_theme);
    let family = match &selection.family {
        WorldMapKind::Surface => &resources.surface,
        WorldMapKind::Underwater => &resources.underwater,
        WorldMapKind::Glacier => &resources.glacier,
    };
    let runtime = WorldRuntime::new(
        family.program.clone(),
        WorldConfiguration {
            selection,
            leader,
            arrival,
            progress: story.progress,
        },
        saved,
        resources.destinations.clone(),
    );
    let replacing_world = stack.activity(&Scene::World).is_some();
    commands.insert_resource(runtime);
    // A world on the stack replaces itself; otherwise the world scene starts
    // in its load phase.
    if replacing_world {
        // The new world cameras replace the old ones, which re-entry kept off.
        commands.remove_resource::<SceneReentry>();
        world_state.set(WorldPhase::Reset);
    } else {
        scenes.write(SceneRequest::Goto(Scene::World));
    }
    info!("Started world scene initialization");
}
