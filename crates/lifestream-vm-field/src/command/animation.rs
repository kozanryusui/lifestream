//! Animation-domain commands.

use crate::command::entity::AnimationPlaybackMode;
use crate::entity::EntityIndex;
use crate::opcode::CharacterActionSlot;

/// A animation command for the host.
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationCommand {
    /// Play a model animation.
    PlayAnimation {
        entity: EntityIndex,
        animation: u8,
        /// Playback rate multiplier. `1.0` is normal speed (one animation
        /// frame per game frame). Derived from the opcode speed operand,
        /// the entity's base animation speed, and the per-animation speed
        /// factor from the FLD model section.
        speed: f32,
        mode: AnimationPlaybackMode,
    },
    /// Set entity animation speed.
    SetAnimationSpeed { entity: EntityIndex, factor: f32 },
    /// Set character animation mapping.
    SetCharacterAnimationMap {
        entity: EntityIndex,
        animation: u8,
        factor: f32,
        action_id: CharacterActionSlot,
    },
    /// Holds the entity on its current animation frame; `ANIMB` sends it.
    StopEntityAnimation { entity: EntityIndex },
}
