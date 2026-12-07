//! Starts talk scripts when the player presses OK near a field entity.
//!
//! An entity can be talked to when all of these are true:
//!
//! | Test | Condition |
//! | --- | --- |
//! | Height | The height difference is below 256 field units |
//! | Distance | The x/y distance is below the talk radius of the entity plus the collision radius of the player |
//! | Facing | The angle between the player's facing and the bearing to the entity is below 90 degrees |
//!
//! Of the entities that pass, the one with the smallest angle gets the talk
//! trigger.

use super::{FieldEntity, TalkRadius};
use crate::{body::FieldBody, input::FieldInputStatus, simulation::FieldSimulation};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use bevy::prelude::*;
use lifestream_vm_field::{EntityIndex, ModelEntityTrigger, TriggerRequest};

use std::f32::consts::PI;

/// Maximum angle in radians between the player's facing direction and the
/// bearing toward a candidate entity for a talk trigger to fire; the angle
/// must be below it (90 degrees).
const TALK_FACING_THRESHOLD: f32 = PI / 2.0;

/// Height difference in field units at and above which the player cannot
/// talk to an entity. Without it, items on a ledge or a floor above or below
/// count when they are near on the x/y plane.
const TALK_Z_THRESHOLD: f32 = 256.0;

/// Checks whether the player pressed the interact key while facing a
/// nearby interactive entity and requests the target talk script.
///
/// The candidate with the smallest angular difference between the player's
/// facing direction and the bearing toward the candidate is selected, matching
/// the original game's single-talk-per-frame rule.
///
/// Runs after fixed movement, so it reads the positions of this tick; the VM
/// starts the talk script at the next tick, as in the original.
pub(super) fn field_entity_check_talk_interaction(
    input: Res<FixedPlayerInput>,
    input_status: Res<FieldInputStatus>,
    field_entities: Query<(&FieldEntity, &FieldBody, Option<&TalkRadius>)>,
    mut simulation: ResMut<FieldSimulation>,
) {
    if !input_status.player_movement_allowed() || !input.was_pressed(InputButton::Ok) {
        return;
    }

    // Find the player-controlled entity.
    let Some((player_entity, player_body, _)) = field_entities
        .iter()
        .find(|(fe, _, _)| fe.player_controlled)
    else {
        return;
    };

    let player_pos = player_body.position;
    let (_, _, player_facing_angle) = player_body.facing.to_euler(EulerRot::XYZ);

    let mut best_candidate: Option<(EntityIndex, f32)> = None;

    for (candidate, candidate_body, talk_radius) in field_entities.iter() {
        // Skip the player entity and non-interactive entities.
        if candidate.player_controlled || !candidate.interactive {
            continue;
        }

        let Some(talk_radius) = talk_radius else {
            continue;
        };

        let candidate_pos = candidate_body.position;
        let delta = candidate_pos - player_pos;
        // The talk check only tests entities near the player's height and
        // skips entities at the player's own x/y position.
        if delta.z.abs() >= TALK_Z_THRESHOLD || delta.truncate() == Vec2::ZERO {
            continue;
        }
        let distance = delta.truncate().length();

        // Check proximity: the distance must be below talk radius + player
        // collision radius.
        let threshold = talk_radius.radius + player_entity.collision_radius;
        if distance >= threshold {
            continue;
        }

        // Compute the bearing from the player to the candidate.
        let bearing = delta.y.atan2(delta.x);

        // Compute the smallest angular difference between the player's
        // facing direction and the bearing toward the candidate.
        let angle_diff = (player_facing_angle - bearing).rem_euclid(std::f32::consts::TAU);
        let angle_diff = if angle_diff > PI {
            std::f32::consts::TAU - angle_diff
        } else {
            angle_diff
        };

        if angle_diff >= TALK_FACING_THRESHOLD {
            continue;
        }

        // Keep the candidate with the smallest angular difference.
        let dominated = best_candidate
            .as_ref()
            .is_some_and(|(_, best_diff)| *best_diff <= angle_diff);
        if !dominated {
            best_candidate = Some((candidate.entity_index.clone(), angle_diff));
        }
    }

    if let Some((entity_index, _)) = best_candidate {
        simulation.trigger(TriggerRequest::Model {
            entity: entity_index,
            trigger: ModelEntityTrigger::Talk,
        });
    }
}
