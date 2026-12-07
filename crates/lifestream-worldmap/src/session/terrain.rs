//! Resolves actor movement against current terrain and advances bridge sway.
//!
//! Player input reaches terrain before scripts inspect contact. Scripted motion
//! and bridge drift resolve afterward so animation observes accepted positions.

use super::WorldSimulation;
use crate::{
    audio::WorldAudio,
    movement,
    terrain::{is_bridge, BridgeActor, WorldTerrain},
    vm::WorldRuntime,
};

use bevy::prelude::*;
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

/// Accepts controlled input movement before scripts inspect terrain contact.
pub(super) fn input_terrain(
    mut scene: ResMut<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    runtime: Res<WorldRuntime>,
) {
    if scene.running() {
        scene.resolve_input(&terrain, runtime.state.chocobo_color.as_ref());
    }
}

/// Accepts scripted movement and bridge drift after the script phase.
pub(super) fn terrain(
    mut scene: ResMut<WorldSimulation>,
    mut terrain: ResMut<WorldTerrain>,
    runtime: Res<WorldRuntime>,
    mut audio: ResMut<WorldAudio>,
    input: Option<Res<FixedPlayerInput>>,
) {
    if !scene.running() || runtime.state.pending_transition.is_some() {
        return;
    }
    let controlled = scene
        .controlled
        .as_ref()
        .and_then(|id| scene.actors.get(id));
    let before = controlled.map(|actor| actor.previous_position);
    let bridge_actor = controlled.and_then(|actor| {
        actor.terrain.as_ref().map(|hit| {
            let intended = actor.pending_position.unwrap_or(actor.position);
            BridgeActor {
                position: actor.previous_position,
                terrain: hit.attributes.terrain,
                moving: intended != actor.previous_position,
            }
        })
    });
    let rejected_bridge_step = bridge_actor
        .as_ref()
        .is_some_and(|actor| is_bridge(&actor.terrain) && actor.moving);
    // A held direction on rope bridge terrain requests the bridge sound, also
    // when the step is rejected or the bridge drift alone moves the leader.
    let creaking = bridge_actor
        .as_ref()
        .is_some_and(|actor| is_bridge(&actor.terrain))
        && input.as_deref().is_some_and(|input| {
            [
                InputButton::Up,
                InputButton::Down,
                InputButton::Left,
                InputButton::Right,
            ]
            .into_iter()
            .any(|button| input.is_held(button))
        });
    let step = terrain.advance_bridges(bridge_actor);
    audio.bridge(creaking, step.settled);
    let drift = step.drift;
    if drift != Vec2::ZERO {
        if let Some(id) = scene.controlled {
            movement::stage(&id, drift, &mut scene.actors);
        }
    }
    scene.resolve(&terrain, runtime.state.chocobo_color.as_ref());
    if let (Some(before), Some(actor)) = (
        before,
        scene
            .controlled
            .as_ref()
            .and_then(|id| scene.actors.get(id)),
    ) {
        if actor.position == before && rejected_bridge_step {
            terrain.bridge_recovery();
        }
    }
}
