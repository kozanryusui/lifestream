//! Shared trigger-line evaluation.
//!
//! Field map exits, field background triggers, and VM-authored entity line
//! triggers all evaluate the current player-controlled entity against a
//! finite line segment. This component owns the shared geometry, trigger
//! enable state, evaluation mode, cached edge history, and the latest
//! player-relative trigger conditions for consumer systems.
//!
//! # Coordinate Space
//!
//! Endpoints use field world units. The X/Y plane is used for line-side and
//! facing tests. The 3D point-to-line distance also includes Z, matching
//! `field_line_distance_sq_to_segment` at `0x00637879`.

use crate::{
    body::FieldBody,
    entity::FieldEntity,
    input::FieldInputStatus,
    model::FieldModel,
    movement::{jump::FieldJumpController, ladder::FieldLadderController},
    quirks,
    vm::FieldVmResource,
};

use bevy::prelude::*;
use lifestream_formats::common::geometry::VectorI16;

use super::{
    line_entity::FieldLineEntity,
    line_math::{
        cross_value_2d, crosses_line_side, is_aligned_with_closest_point,
        point_to_segment_sq_and_closest,
    },
    player::{current_player_snapshot, FieldTriggerPlayerSnapshot},
};

/// Per-trigger player gating rule for shared evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum FieldTriggerEvaluationMode {
    /// Evaluate even when the player is in a special movement mode.
    Always,
    /// Skip evaluation while the player uses jump or ladder movement.
    SkipWhileJumpOrLadder,
}

/// Finite trigger segment in field world units.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FieldTriggerLine {
    /// First endpoint in field world units.
    pub(crate) start: Vec3,
    /// Second endpoint in field world units.
    pub(crate) end: Vec3,
}

/// Latest player-relative state for a trigger line.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct FieldTriggerState {
    /// Whether the player collision radius overlaps the finite segment.
    pub(super) inside_radius: bool,
    /// Whether the player moved since the previous evaluation or a wall or
    /// entity blocked a movement attempt this frame.
    ///
    /// A blocked attempt counts because contact and background triggers test
    /// the attempt before collision decides whether the step happens. Field
    /// `bonevil2`, entities `ladu` and `ladd`: the player stands against the
    /// walkmesh edge at the ladder foot and climbs from the contact script.
    pub(super) movement_attempted: bool,
    /// Whether the player is on the line projection or facing the nearest point.
    pub(super) aligned: bool,
    /// Whether the player is on the non-positive side used by FF7 behavior modes `4` and `5`.
    pub(super) negative_side: bool,
    /// Whether the player entered the trigger radius this frame.
    pub(super) entered_radius: bool,
    /// Whether the player left the trigger radius this frame.
    pub(super) left_radius: bool,
    /// Whether the player crossed the line side this frame.
    ///
    /// Set when the previous position is inside the trigger radius and lies on
    /// another side than the movement target. The target is the position the
    /// blocked movement tried to reach, so the crossing does not need the
    /// player to move.
    pub(super) crossed_line_side: bool,
}

/// Shared trigger component used by every trigger family.
#[derive(Component, Debug, Clone, PartialEq)]
pub(crate) struct FieldTrigger {
    /// Trigger segment in field world units.
    pub(crate) line: FieldTriggerLine,
    /// Whether evaluation is currently enabled.
    pub(crate) enabled: bool,
    /// Player gating rule for evaluation.
    pub(super) evaluation_mode: FieldTriggerEvaluationMode,
    /// Latest player-relative evaluation result.
    pub(super) state: FieldTriggerState,
    /// Current player-controlled field model root entity used by the cached edges.
    previous_player_entity: Option<Entity>,
    /// Previous player root position in field world units.
    previous_player_position: Option<Vec3>,
    /// Whether the player was inside the trigger radius on the previous evaluation.
    previous_inside_radius: bool,
}

impl FieldTrigger {
    /// Creates an always-enabled FLD trigger from section line endpoints.
    pub(super) fn from_veci16(v1: &VectorI16, v2: &VectorI16) -> Self {
        Self::from_points(
            vector_i16_to_vec3(v1),
            vector_i16_to_vec3(v2),
            FieldTriggerEvaluationMode::Always,
        )
    }

    /// Creates an always-enabled trigger from world-space endpoints.
    pub(super) fn from_points(
        start: Vec3,
        end: Vec3,
        evaluation_mode: FieldTriggerEvaluationMode,
    ) -> Self {
        Self {
            line: FieldTriggerLine { start, end },
            enabled: true,
            evaluation_mode,
            state: FieldTriggerState::default(),
            previous_player_entity: None,
            previous_player_position: None,
            previous_inside_radius: false,
        }
    }

    /// Replaces the trigger geometry and clears cached edge history.
    pub(super) fn replace_line(&mut self, start: Vec3, end: Vec3) {
        self.line.start = start;
        self.line.end = end;
        self.reset_runtime();
        self.enabled = true;
    }

    /// Clears cached edge history and the public trigger state.
    pub(super) fn reset_runtime(&mut self) {
        self.state = FieldTriggerState::default();
        self.previous_player_entity = None;
        self.previous_player_position = None;
        self.previous_inside_radius = false;
    }
}

/// Converts a FLD 16-bit integer vector to Bevy's field-world vector.
fn vector_i16_to_vec3(vector: &VectorI16) -> Vec3 {
    Vec3::new(
        f32::from(vector.x),
        f32::from(vector.y),
        f32::from(vector.z),
    )
}

/// Returns the player snapshot required by the trigger evaluation mode.
fn snapshot_for_mode<'a>(
    evaluation_mode: &FieldTriggerEvaluationMode,
    always_snapshot: &'a Option<FieldTriggerPlayerSnapshot>,
    movement_snapshot: &'a Option<FieldTriggerPlayerSnapshot>,
) -> Option<&'a FieldTriggerPlayerSnapshot> {
    match evaluation_mode {
        FieldTriggerEvaluationMode::Always => always_snapshot.as_ref(),
        FieldTriggerEvaluationMode::SkipWhileJumpOrLadder => movement_snapshot.as_ref(),
    }
}

/// Evaluates all trigger lines against the current player-controlled entity.
///
/// Runs after movement has produced the current frame's player body. Every
/// trigger owns its own edge caches so the specialized consumers only need the
/// current [`FieldTriggerState`].
pub(super) fn field_trigger_evaluate(
    field_vm: Res<FieldVmResource>,
    input_status: Res<FieldInputStatus>,
    field_entities: Query<(Entity, &FieldEntity, &FieldBody), With<FieldModel>>,
    movement_entities: Query<
        (Entity, &FieldEntity, &FieldBody),
        (
            With<FieldModel>,
            Without<FieldJumpController>,
            Without<FieldLadderController>,
        ),
    >,
    mut triggers: Query<(&mut FieldTrigger, Option<&FieldLineEntity>)>,
) {
    let always_snapshot = current_player_snapshot(field_entities.iter());
    let movement_snapshot = current_player_snapshot(movement_entities.iter());

    let suppress_stationary_lines = quirks::line::suppresses_stationary_updates(
        field_vm.field_name(),
        input_status.movement_control_enabled(),
    );

    for (mut trigger, line_entity) in &mut triggers {
        if !trigger.enabled {
            trigger.reset_runtime();
            continue;
        }

        let Some(player) = snapshot_for_mode(
            &trigger.evaluation_mode,
            &always_snapshot,
            &movement_snapshot,
        ) else {
            trigger.reset_runtime();
            continue;
        };

        if line_entity.is_some() && suppress_stationary_lines {
            trigger.previous_player_entity = Some(player.entity);
            trigger.previous_player_position = Some(player.position);
            continue;
        }

        let same_player = trigger.previous_player_entity == Some(player.entity);
        let previous_position = if same_player {
            trigger.previous_player_position
        } else {
            None
        };
        let movement_attempted = player.blocked_attempt
            || previous_position.is_some_and(|previous_position| {
                (player.position - previous_position).length_squared() > f32::EPSILON
            });
        let previous_inside_radius = if same_player {
            trigger.previous_inside_radius
        } else {
            false
        };
        let projection =
            point_to_segment_sq_and_closest(trigger.line.start, trigger.line.end, player.position);
        let current_cross = cross_value_2d(trigger.line.start, trigger.line.end, player.position);
        let negative_side = current_cross < 1.0;
        // The crossing needs the player near the line before the move and tests
        // the side against the movement target. A wall that stops the player
        // right before the line does not stop the crossing.
        let crossed_line_side = previous_inside_radius
            && previous_position.is_some_and(|previous_position| {
                crosses_line_side(
                    cross_value_2d(trigger.line.start, trigger.line.end, previous_position),
                    cross_value_2d(trigger.line.start, trigger.line.end, player.movement_target),
                )
            });

        let next_state = match projection {
            Some((distance_sq, closest_point)) if distance_sq < player.radius_sq => {
                let inside_radius = true;
                FieldTriggerState {
                    inside_radius,
                    movement_attempted,
                    aligned: is_aligned_with_closest_point(
                        player.position,
                        closest_point,
                        player.facing_angle,
                    ),
                    negative_side,
                    entered_radius: !previous_inside_radius,
                    left_radius: false,
                    crossed_line_side,
                }
            }
            _ => FieldTriggerState {
                movement_attempted,
                negative_side,
                left_radius: previous_inside_radius,
                crossed_line_side,
                ..FieldTriggerState::default()
            },
        };

        trigger.state = next_state;
        trigger.previous_player_entity = Some(player.entity);
        trigger.previous_player_position = Some(player.position);
        trigger.previous_inside_radius = trigger.state.inside_radius;
    }
}
