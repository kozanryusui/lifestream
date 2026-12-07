//! Defines model shadows and their terrain visibility rule.
//!
//! The renderer selects a definition by logical model identity. Atlas
//! rectangles use source texture pixels; scales multiply native half-extents.

use crate::{
    model::WorldModel,
    terrain::{TerrainAccess, TerrainType},
};

/// Selects which terrain samples permit a shadow.
pub(super) enum ShadowSurfaceRule {
    /// Any current terrain sample permits the shadow.
    Any,
    /// The sampled terrain must permit a character shadow.
    CharacterGround,
}

/// Defines a model shadow's size, atlas region, and terrain gate.
pub(super) struct ShadowDefinition {
    /// Multiplier for native X/Z half-extents; products round down like the
    /// native integer `3 * base >> 1`.
    pub scale: [f32; 2],
    /// Native X/Z offset of the quad center from the model, turned with the shadow yaw.
    pub center: [f32; 2],
    /// U0/V0/U1/V1 source atlas coordinates in pixels.
    pub uv: [f32; 4],
    /// Terrain permission required for visible presentation.
    pub surface: ShadowSurfaceRule,
}

/// Playable character shadow.
const CHARACTER: ShadowDefinition = ShadowDefinition {
    scale: [1.0, 1.0],
    center: [0.0, 0.0],
    uv: [24.0, 0.0, 39.0, 15.0],
    surface: ShadowSurfaceRule::CharacterGround,
};
/// Chocobo shadow.
const CHOCOBO: ShadowDefinition = ShadowDefinition {
    scale: [1.5, 1.5],
    center: [0.0, 0.0],
    uv: [24.0, 0.0, 39.0, 15.0],
    surface: ShadowSurfaceRule::CharacterGround,
};
/// Highwind shadow.
const HIGHWIND: ShadowDefinition = ShadowDefinition {
    scale: [2.0, 6.0],
    center: [-10.0, 80.0],
    uv: [24.0, 16.0, 38.0, 47.0],
    surface: ShadowSurfaceRule::Any,
};
/// Ultima Weapon shadow.
const ULTIMA_WEAPON: ShadowDefinition = ShadowDefinition {
    scale: [6.0, 12.0],
    center: [0.0, -360.0],
    uv: [0.0, 0.0, 23.0, 47.0],
    surface: ShadowSurfaceRule::Any,
};

impl ShadowDefinition {
    /// Selects a shadow definition for a logical world model.
    pub(super) fn for_model(model: &WorldModel) -> Option<&'static Self> {
        match model {
            WorldModel::Cloud | WorldModel::Tifa | WorldModel::Cid => Some(&CHARACTER),
            WorldModel::Chocobo
            | WorldModel::RiddenChocobo
            | WorldModel::ChocoboVariantA
            | WorldModel::ChocoboVariantB => Some(&CHOCOBO),
            WorldModel::Highwind => Some(&HIGHWIND),
            WorldModel::UltimaWeapon => Some(&ULTIMA_WEAPON),
            _ => None,
        }
    }

    /// Checks whether a sampled terrain permits this shadow.
    pub(super) fn accepts(&self, terrain: &TerrainType) -> bool {
        match self.surface {
            ShadowSurfaceRule::Any => true,
            ShadowSurfaceRule::CharacterGround => TerrainAccess::Shadow.allows(terrain),
        }
    }
}
