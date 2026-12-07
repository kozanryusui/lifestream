//! Applies the animation commands of field scripts.
//!
//! Speed changes become [`FieldAnimationSetSpeedMessage`], which movement also
//! writes. The other commands go to their consumers as [`FieldScript`].

use crate::animation::FieldAnimationSetSpeedMessage;
use crate::vm::FieldScript;

use bevy::ecs::message::MessageWriter;
use lifestream_vm_field::AnimationCommand;

/// Applies an animation command of a field script.
pub(super) fn apply(
    command: AnimationCommand,
    speeds: &mut MessageWriter<FieldAnimationSetSpeedMessage>,
    scripts: &mut MessageWriter<FieldScript<AnimationCommand>>,
) {
    match command {
        AnimationCommand::SetAnimationSpeed { entity, factor } => {
            speeds.write(FieldAnimationSetSpeedMessage {
                entity_index: entity,
                speed: factor,
            });
        }
        command => {
            scripts.write(FieldScript(command));
        }
    }
}
