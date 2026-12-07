//! Hands the field over to a minigame scene.
//!
//! Field scripts start a minigame with a return field and a return placement.
//! The field stores the destination as [`MinigameReturn`], requests
//! [`Scene::Minigame`] and leaves through [`FieldPhase::Exit`](crate::FieldPhase::Exit). The minigame
//! later writes a
//! [`FieldEntry`](lifestream_app::scene::FieldEntry), so the return field
//! loads from the start and runs its init scripts.

use super::{
    jump::{
        FieldDeparture, FieldHandoff, FieldMapJumpMessage, FieldMapJumpPlacement, FieldMapJumpSpawn,
    },
    FieldMapList,
};
use lifestream_app::scene::{FieldSpawn, Minigame, MinigameReturn, Scene, SceneRequest};

use bevy::prelude::*;
use lifestream_vm_field::FieldRotation;
use log::{error, info};

/// Requests a minigame scene from the field.
///
/// The VM host writes it during script command application; development
/// startup can write it while the field is ready. The map module consumes it
/// in the next [`crate::FieldApply`] pass.
#[derive(Message, Debug, Clone)]
pub struct FieldMinigameMessage {
    /// Minigame scene to start.
    pub game: Minigame,
    /// Raw `maplist` id of the return field.
    pub map_id: u16,
    /// Player placement in the return field.
    pub spawn: FieldSpawn,
}

/// Stores the return destination and requests the minigame scene.
///
/// A return field that is missing from the map list falls back to a map jump,
/// so the field script continues in the return field without the minigame.
/// The handoff replaces a pending map or world jump departure, as the
/// minigame scene replaces the field.
pub(crate) fn field_minigame_apply_messages(
    mut messages: MessageReader<FieldMinigameMessage>,
    departure: Option<Res<FieldDeparture>>,
    map_list: Res<FieldMapList>,
    mut commands: Commands,
    mut scenes: MessageWriter<SceneRequest>,
    mut jumps: MessageWriter<FieldMapJumpMessage>,
) {
    // A script loop can repeat the request before the field frame stops.
    if departure.is_some_and(|departure| {
        matches!(
            *departure,
            FieldDeparture::HandedOff(FieldHandoff::Minigame)
        )
    }) {
        messages.clear();
        return;
    }
    let Some(message) = messages.read().next() else {
        return;
    };
    match map_list.field_name_for_map_id(message.map_id) {
        Ok(field) => {
            info!("Starting {:?} minigame; return to {field}", message.game);
            commands.insert_resource(MinigameReturn {
                field,
                spawn: message.spawn,
            });
            commands.insert_resource(FieldDeparture::HandedOff(FieldHandoff::Minigame));
            scenes.write(SceneRequest::Goto(Scene::Minigame(message.game)));
        }
        Err(cause) => {
            error!("Minigame return map id {} fails: {cause}", message.map_id);
            jumps.write(FieldMapJumpMessage {
                field: message.map_id,
                spawn: Some(FieldMapJumpSpawn {
                    x: message.spawn.x,
                    y: message.spawn.y,
                    walkmesh: message.spawn.walkmesh,
                    direction: FieldRotation::from_raw(message.spawn.direction),
                    placement: FieldMapJumpPlacement::GatedByMovementControl,
                }),
            });
        }
    }
    messages.clear();
}
