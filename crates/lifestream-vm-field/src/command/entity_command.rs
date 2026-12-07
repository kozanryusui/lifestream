//! Entity-domain commands.
//!
//! This module defines payloads for model assignment, model
//! presentation, model interaction, and entity-owned line-trigger state.

use crate::entity::EntityIndex;
use crate::opcode::CharacterId;

/// Per-field default values for a newly assigned entity model.
///
/// These defaults are derived from the field coordinate scale and are
/// passed to the host so each entity starts with the correct per-field
/// collision, talk, and movement parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityModelDefaults {
    /// Default collision radius in field units: `30 * (field_scale / 512)`.
    pub collision_radius: f32,
    /// Default talk radius in field units: `80 * (field_scale / 512)`.
    pub talk_radius: f32,
    /// Default movement speed in field units per second:
    /// `field_scale * 2 * (30 / 256)`.
    pub movement_speed: f32,
    /// Default run speed in field units per second:
    /// `field_scale * 8 * (30 / 256)`. The original game recalculates
    /// this every frame for the player entity during normal walking.
    pub default_run_speed: f32,
    /// Walk/run animation threshold in field units per second:
    /// `field_scale * 3 * (30 / 256)`.
    pub run_speed_threshold: f32,
}

/// A entity command for the host.
#[derive(Debug, Clone, PartialEq)]
pub enum EntityCommand {
    /// Assign a field object model to an entity.
    SetEntityModel {
        entity: EntityIndex,
        model_id: u8,
        /// Per-field defaults derived from `field_scale`.
        defaults: EntityModelDefaults,
    },
    /// Bind a playable character to an entity.
    SetEntityPC {
        entity: EntityIndex,
        character: CharacterId,
        /// Whether this entity is the current party leader.
        ///
        /// The host uses this flag to assign player control input and camera focus.
        is_party_leader: bool,
    },
    /// Set interaction radius in field units.
    SetTalkRadius { entity: EntityIndex, radius: f32 },
    /// Toggle entity visibility.
    SetEntityVisibility { entity: EntityIndex, visible: bool },
    /// Toggle model talk interactability.
    SetModelInteractive {
        /// Field VM entity whose assigned model receives the talk state.
        entity: EntityIndex,
        /// Whether model talk checks can target the entity.
        interactive: bool,
    },
    /// Toggle an entity-owned line trigger.
    SetLineTriggerEnabled {
        /// Field VM entity that owns the line trigger.
        entity: EntityIndex,
        /// Whether shared trigger evaluation can emit line-trigger requests.
        enabled: bool,
    },
    /// Set an entity-owned line trigger's endpoints.
    SetLineTrigger {
        entity: EntityIndex,
        /// How the endpoints change the trigger.
        update: LineTriggerUpdate,
        x1: i16,
        y1: i16,
        z1: i16,
        x2: i16,
        y2: i16,
        z2: i16,
    },
}

/// Selects how a line-trigger geometry command changes the trigger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineTriggerUpdate {
    /// `LINE`: replaces the endpoints, clears the edge state and enables the trigger.
    Define,
    /// `SLINE`: moves the endpoints only.
    ///
    /// The enabled state and the edge state stay, so a player on the line
    /// does not enter it again. Field `kuro_3`, entity `border1` moves its line
    /// with a rolling rock on every frame.
    Move,
}
