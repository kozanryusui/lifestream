//! Field entity assignment and entity-domain script commands live here.
//!
//! This module owns the [`FieldEntity`] component and the systems that bind VM
//! entity indices to loaded field models. The data-loaded startup pass assigns
//! models, binds player and talk metadata, and applies entity state before
//! regular fixed field frames take over.

mod assignment;
mod facing;
pub(crate) mod interaction;
mod interactive;
mod player;
mod talk;

use crate::{
    field_running, movement::collision::DEFAULT_FIELD_ENTITY_SOLID_STATE, FieldFrameSystems,
};
use crate::{FieldApply, FieldApplySystems};

use bevy::prelude::*;
use lifestream_vm_field::EntityIndex;

pub use player::PlayerCharacter;
pub use talk::TalkRadius;

/// Component that stores the field VM entity token and assigned-entity runtime state.
#[derive(Component, Debug, Clone)]
pub struct FieldEntity {
    /// The FF7 field VM entity index used for later host interactions.
    pub entity_index: EntityIndex,
    /// Field-local model index assigned by the loaded field model list.
    ///
    /// This is the runtime model slot that `SetEntityModel` binds in ascending
    /// [`crate::model::FieldModel`] order. Compatibility behavior can
    /// depend on this slot when script entity indices are not the runtime ids
    /// used by the field movement loop.
    pub field_model_id: usize,
    /// Radius in field world units used for movement collision.
    pub collision_radius: f32,
    /// Whether this field model blocks movement for other entities.
    pub solid: bool,
    /// Whether this entity is the current player-controlled character.
    /// Set when a script gives the entity player control.
    pub player_controlled: bool,
    /// Movement speed in field units per second. Set by scripts or from
    /// per-field defaults derived from `field_scale`. Used by scripted
    /// movement controllers.
    pub movement_speed: f32,
    /// Default run speed in field units per second, derived from
    /// `field_scale * 8 * (30 / 256)`. Used by the player input system
    /// for normal walking.
    pub default_run_speed: f32,
    /// Speed threshold above which the run animation is selected instead
    /// of walk; a speed equal to it walks. Derived from `field_scale * 3 * (30 / 256)`.
    pub run_speed_threshold: f32,
    /// Stores the base animation speed factor that scripts set.
    ///
    /// Script-authored animation requests can inherit this value. Movement-owned
    /// idle, walk, and run requests use raw step `0x10` through an explicit
    /// playback rate instead.
    pub animation_speed: f32,
    /// Whether this model entity accepts talk interactions.
    pub interactive: bool,
    /// Persistent script-set facing lock. While set, the engine suppresses
    /// facing-direction updates from player input and collision sliding.
    /// Position still moves; only the facing write is skipped. Scripted turns
    /// still rotate the entity.
    pub script_facing_locked: bool,
    /// Transient facing lock owned by the active movement controller.
    /// Set on attach when CMOVE/FMOVE pass `facing_locked = true` and
    /// cleared on controller completion. Independent of the script-set
    /// lock so the two cannot stomp on each other.
    pub controller_facing_locked: bool,
}

impl FieldEntity {
    /// Builds a field-entity component with per-field defaults.
    pub fn new(
        entity_index: EntityIndex,
        field_model_id: usize,
        collision_radius: f32,
        movement_speed: f32,
        default_run_speed: f32,
        run_speed_threshold: f32,
    ) -> Self {
        Self {
            entity_index,
            field_model_id,
            collision_radius,
            solid: DEFAULT_FIELD_ENTITY_SOLID_STATE,
            player_controlled: false,
            movement_speed,
            default_run_speed,
            run_speed_threshold,
            animation_speed: 1.0,
            interactive: true,
            script_facing_locked: false,
            controller_facing_locked: false,
        }
    }
}

/// Plugin that applies FF7 field entity commands to spawned Bevy entities.
pub struct FieldEntityPlugin;

impl Plugin for FieldEntityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FieldApply,
            assignment::field_entity_apply_model_messages.in_set(FieldApplySystems::DefineEntities),
        )
        .add_systems(
            FieldApply,
            (
                player::field_entity_apply_player_messages,
                talk::field_entity_apply_talk_messages,
            )
                .chain()
                .in_set(FieldApplySystems::BindEntities),
        )
        .add_systems(
            FieldApply,
            (
                interactive::field_entity_apply_interactive,
                facing::field_entity_apply_facing_locked,
            )
                .in_set(FieldApplySystems::Apply),
        )
        .add_systems(
            FixedUpdate,
            interaction::field_entity_check_talk_interaction
                .after(FieldFrameSystems::Simulation)
                .run_if(field_running),
        );
    }
}
