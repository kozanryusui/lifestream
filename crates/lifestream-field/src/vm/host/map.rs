//! Applies the map commands of field scripts.
//!
//! Map jumps and minigame starts become [`FieldMapJumpMessage`] and
//! [`FieldMinigameMessage`], which other systems also write. Exit trigger and
//! map display commands go to their consumers as [`FieldScript`].

use crate::map::{
    jump::{FieldMapJumpMessage, FieldMapJumpPlacement, FieldMapJumpSpawn},
    minigame::FieldMinigameMessage,
};
use crate::vm::FieldScript;
use lifestream_app::scene::{FieldSpawn, Minigame};

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_vm_field::{MapCommand, MinigameType};

/// Groups the writers of the map jump and minigame messages.
#[derive(SystemParam)]
pub(super) struct FieldMapCommandWriters<'w> {
    /// Writer for map jumps.
    map_jump_writer: MessageWriter<'w, FieldMapJumpMessage>,
    /// Writer for minigame starts.
    minigame_writer: MessageWriter<'w, FieldMinigameMessage>,
}

/// Applies a map command of a field script.
pub(super) fn apply(
    command: MapCommand,
    writers: &mut FieldMapCommandWriters,
    scripts: &mut MessageWriter<FieldScript<MapCommand>>,
) {
    match command {
        MapCommand::MapJump { field, spawn } => {
            writers.map_jump_writer.write(FieldMapJumpMessage {
                field,
                spawn: spawn.map(|spawn| FieldMapJumpSpawn {
                    x: spawn.x,
                    y: spawn.y,
                    walkmesh: spawn.walkmesh,
                    direction: spawn.direction,
                    placement: FieldMapJumpPlacement::GatedByMovementControl,
                }),
            });
        }
        MapCommand::StartMinigame {
            map_id,
            x,
            y,
            walkmesh,
            game_value,
            game_type,
        } => {
            let game = match game_type {
                MinigameType::Bike => Minigame::Bike,
                MinigameType::ChocoboRace => Minigame::ChocoboRace,
                MinigameType::SpeedSquare => Minigame::SpeedSquare,
                MinigameType::SnowboardIcicle => Minigame::SnowboardIcicle,
                MinigameType::SnowboardGoldSaucer => Minigame::SnowboardGoldSaucer,
                MinigameType::Submarine => Minigame::Submarine,
                MinigameType::FortCondor => Minigame::FortCondor,
            };
            writers.minigame_writer.write(FieldMinigameMessage {
                game,
                map_id,
                spawn: FieldSpawn {
                    x,
                    y,
                    walkmesh,
                    direction: game_value.raw(),
                },
            });
        }
        command => {
            scripts.write(FieldScript(command));
        }
    }
}
