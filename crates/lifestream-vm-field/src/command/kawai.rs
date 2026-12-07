//! KAWAI-domain commands.

use crate::entity::EntityIndex;
pub use crate::opcode::{
    EyeTextureSelector, KawaiEyeTextureCommand, KawaiLightColorMatrix, KawaiLightCommand,
    KawaiLightDirectionMatrix, KawaiLightMatrix, KawaiLightMatrixCommand, KawaiRgbOffset,
    KawaiShineCommand, KawaiSubObjectMaskPair, KawaiWaterSplashCommand,
};

/// A KAWAI command for the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KawaiCommand {
    /// Toggle half-transparency on an entity.
    SetEntityHalfTransparency { entity: EntityIndex, enabled: bool },
    /// Apply a `KAWAI/02` AMBNT RGB offset to an entity.
    ApplyEntityAmbientColorOffset {
        /// Entity that owns the target field model.
        entity: EntityIndex,
        /// Additive RGB channel offset in signed 8-bit color-channel units.
        offset: KawaiRgbOffset,
    },
    /// Apply a `KAWAI/06` LIGHT command to an entity.
    ApplyEntityLight {
        /// Entity that owns the target field model.
        entity: EntityIndex,
        /// Script-facing LIGHT command.
        command: KawaiLightCommand,
    },
    /// Apply a `KAWAI/03` LTMAT or `KAWAI/07` LTMATP custom lighting command to an entity.
    ApplyEntityLightMatrix {
        /// Entity that owns the target field model.
        entity: EntityIndex,
        /// Script-facing custom lighting command.
        command: KawaiLightMatrixCommand,
    },
    /// Apply a texture-changing `KAWAI/00` EYETX command to an entity.
    ApplyEntityEyeTexture {
        /// Entity that owns the target field model.
        entity: EntityIndex,
        /// Texture-changing EYETX command.
        command: KawaiEyeTextureCommand,
    },
    /// Apply a `KAWAI/0D` SHINE command to an entity.
    ApplyEntityShine {
        /// Entity that owns the target field model.
        entity: EntityIndex,
        /// Script-facing SHINE command.
        command: KawaiShineCommand,
    },
    /// Apply a `KAWAI/08` or `KAWAI/09` shallow-water splash command to an entity.
    ApplyEntityWaterSplash {
        /// Entity that owns the target field model.
        entity: EntityIndex,
        /// Script-facing shallow-water splash command.
        command: KawaiWaterSplashCommand,
    },
    /// Apply a `KAWAI/0A` sub-object visibility mask to an entity.
    ApplyEntitySubObjectMask {
        /// Entity that owns the target field model.
        entity: EntityIndex,
        /// Script-facing sub-object visibility assignments.
        pairs: Vec<KawaiSubObjectMaskPair>,
    },
    /// Reset KAWAI-owned visual effects on an entity.
    ResetEntityKawaiEffects {
        /// Entity that owns the target field model.
        entity: EntityIndex,
    },
}
