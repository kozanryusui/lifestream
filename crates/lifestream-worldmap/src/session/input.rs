//! Stages fixed player input and accepted vehicle control changes.
//!
//! Stock scripts receive the foot interaction edge. The physical scene handles
//! vehicle exits and flight input before VM execution on the same world tick.

use super::WorldSimulation;
use crate::model::WorldModel;
use crate::{
    audio::{self, AudioCommand, WorldAudio},
    camera::WorldCameraMode,
    glacier::{GlacierScene, GlacierSnow},
    input::WorldIntent,
    navigation::NavigationMode,
    terrain::WorldTerrain,
    vehicles::submarine::SubmarineTravel,
    vm::WorldRuntime,
    WorldMapKind, WorldPhase,
};
use bevy::prelude::*;
use lifestream_app::game::encounter::EncounterToggle;
use lifestream_app::game::GameRandom;
use lifestream_app::player_input::{FixedPlayerInput, InputButton};
use lifestream_formats::world::terrain::attributes::TerrainType;
use lifestream_types::WindowId;
use lifestream_ui::dialog::{DialogHost, DialogPhase};
use log::error;

/// Stages semantic input only for activated, unpaused world scenes.
///
/// A rider that cannot take control after a ground dismount fails the world.
pub(super) fn input(
    input: Option<Res<FixedPlayerInput>>,
    mut scene: ResMut<WorldSimulation>,
    mut runtime: ResMut<WorldRuntime>,
    terrain: Res<WorldTerrain>,
    dialogs: Res<DialogHost>,
    mut audio: ResMut<WorldAudio>,
    mut glacier: Option<ResMut<GlacierScene>>,
    mut snow: Option<ResMut<GlacierSnow>>,
    mut submarine: ResMut<SubmarineTravel>,
    mut random: ResMut<GameRandom>,
    navigation: Option<ResMut<NavigationMode>>,
    encounters: Res<EncounterToggle>,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    let Some(input) = input else {
        return;
    };
    runtime.state.interaction = false;
    runtime.state.confirm_held = false;
    if !scene.running()
        || !runtime.state.control
        || dialogs.slot(&WindowId::FIRST).phase() != DialogPhase::Idle
    {
        return;
    }
    runtime.state.confirm_held = input.is_held(InputButton::Ok);
    let controlled_model = scene
        .controlled
        .as_ref()
        .and_then(|id| scene.actors.get(id))
        .and_then(|actor| actor.model);
    // The map button cycles compact, expanded and hidden on the surface map, and
    // switches between compact and hidden on the other maps.
    if input.was_pressed(InputButton::Assist) {
        if let Some(mut navigation) = navigation {
            let raw = navigation.to_raw();
            let next = if terrain.family == WorldMapKind::Surface {
                (raw + 1) % 3
            } else if raw == 0 {
                2
            } else {
                0
            };
            match NavigationMode::from_raw(next) {
                Ok(mode) => *navigation = mode,
                Err(error) => error!("World map mode toggle failed: {error:#}"),
            }
        }
    }
    if let Some(flight) = scene.flight.as_mut() {
        // The exit starts when Cancel is released after a hold of 1 to 14
        // ticks; a longer hold does nothing. Over the Northern Cave it also
        // requests system event 9, whose script handles the crater.
        let released = if input.is_held(InputButton::Cancel) {
            flight.exit_hold = flight.exit_hold.saturating_add(1);
            false
        } else {
            let released = (1..=14).contains(&flight.exit_hold);
            flight.exit_hold = 0;
            released
        };
        if released {
            let over_cave = scene
                .controlled
                .as_ref()
                .and_then(|id| scene.actors.get(id))
                .and_then(|actor| actor.terrain.as_ref())
                .is_some_and(|hit| hit.attributes.terrain == TerrainType::NorthernCave);
            if over_cave {
                if let Err(error) = runtime.vm.request_system(9) {
                    error!("Could not request the Northern Cave event: {error:#}");
                }
            }
            scene.request_landing(&terrain, true);
        }
        let intent = WorldIntent::read(&input, &encounters);
        scene.apply_input(&intent, false);
        audio.drive(controlled_model.as_ref(), &intent);
        return;
    }
    if controlled_model
        .as_ref()
        .is_some_and(WorldModel::is_boardable)
    {
        if input.was_pressed(InputButton::Cancel) {
            if controlled_model.as_ref() == Some(&WorldModel::Submarine)
                && (terrain.family == WorldMapKind::Underwater
                    || scene
                        .controlled
                        .as_ref()
                        .and_then(|id| scene.actors.get(id))
                        .and_then(|actor| actor.terrain.as_ref())
                        .is_some_and(|hit| hit.attributes.terrain == TerrainType::Sea))
            {
                submarine.input_requested = true;
                return;
            }
            if let Some(rider) = scene.dismount_vehicle(&terrain) {
                if let Err(error) = runtime.vm.select_player(&rider) {
                    error!("Could not restore world rider: {error:#}");
                    scene.fail(&mut next);
                } else {
                    if let Some(vehicle) = controlled_model.as_ref() {
                        let restored = scene
                            .actors
                            .get(&rider)
                            .and_then(|actor| actor.model.as_ref());
                        runtime.commands.audio.push(AudioCommand::VehicleMusic(
                            audio::dismount_music(vehicle, restored),
                        ));
                    }
                    runtime.state.pending_vehicle_dismount = controlled_model;
                }
            }
            return;
        }
        if input.was_pressed(InputButton::Ok)
            && (controlled_model.as_ref() == Some(&WorldModel::Highwind)
                || (controlled_model.as_ref() == Some(&WorldModel::TinyBronco)
                    && runtime.state.tiny_bronco_flight))
        {
            scene.start_takeoff(&terrain);
            return;
        }
    } else {
        // Interacting with a chocobo runs its script, which plays the mount and boards it.
        runtime.state.interaction = input.was_pressed(InputButton::Ok);
    }
    if !controlled_model
        .as_ref()
        .is_some_and(|model| model.is_leader() || model.is_boardable())
    {
        return;
    }
    let mut intent = WorldIntent::read(&input, &encounters);
    if controlled_model.as_ref() == Some(&WorldModel::Submarine) {
        if terrain.family == WorldMapKind::Underwater {
            scene.apply_submarine_input(&input);
            audio.drive(controlled_model.as_ref(), &intent);
            return;
        }
        // On the surface, Ok drives the submarine forward like Up while the
        // rotating camera is active. A held shoulder selects that camera first.
        let rotating = scene.camera.mode == WorldCameraMode::Rotating
            || input.is_held(InputButton::PagePrevious)
            || input.is_held(InputButton::PageNext);
        if rotating && intent.thrust {
            intent.direction.y = -1;
            // Thrust replaces the stick so the submarine moves like with held Up.
            intent.stick = None;
        }
    }
    let on_glacier = glacier.is_some();
    let compensated = match (glacier.as_mut(), snow.as_mut()) {
        (Some(glacier), Some(snow)) => {
            let state = &mut runtime.state;
            glacier.advance(
                &mut scene,
                &terrain,
                snow,
                &mut random.rng,
                &mut state.saved,
                &intent,
                input.was_pressed(InputButton::Ok),
            )
        }
        _ => None,
    };
    scene.apply_input(&intent, on_glacier);
    // The storm heading turns a standing player with the camera; a moving
    // player faces the direction that the input sets, as the original
    // submits the movement after the storm heading.
    let moving = intent.direction != IVec2::ZERO || intent.stick.is_some();
    if let Some(heading) = compensated.filter(|_| !moving) {
        let controlled = scene.controlled;
        if let Some(actor) = controlled.and_then(|id| scene.actors.get_mut(&id)) {
            actor.target_heading = heading;
        }
    }
    audio.drive(controlled_model.as_ref(), &intent);
}
