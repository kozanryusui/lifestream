//! Field trigger plugin assembly.
//!
//! FLD map exits and background triggers share player-line evaluation through
//! [`trigger::FieldTrigger`]. Entity-owned line triggers stay separate because
//! scripts create them and they route script trigger messages.

pub mod background;
pub mod exit;
pub mod line_entity;
mod line_math;
mod player;
mod trigger;

use bevy::prelude::*;

use super::vm::field_vm_ticked;
use super::{field_running, FieldFrameSystems};

#[cfg(feature = "dev-tools")]
pub(crate) use trigger::FieldTrigger;

/// Plugin that registers field trigger families and shared line evaluation.
pub struct FieldTriggerPlugin;

impl Plugin for FieldTriggerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(background::FieldBackgroundTriggerPlugin)
            .add_plugins(line_entity::FieldLineEntityPlugin)
            .add_plugins(exit::FieldExitPlugin)
            .add_systems(
                FixedUpdate,
                (
                    trigger::field_trigger_evaluate,
                    background::change_background_trigger,
                    exit::field_exit_detect_crossings,
                    line_entity::field_line_entity_detect_triggers,
                )
                    .chain()
                    .in_set(FieldFrameSystems::StateUpdate)
                    .run_if(field_running)
                    .run_if(field_vm_ticked),
            );
    }
}
