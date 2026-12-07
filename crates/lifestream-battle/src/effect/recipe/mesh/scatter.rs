//! Defines sampled mesh birth placement, scale and angular ranges.
//!
//! Definitions select anchor placement or source vertices and pose distributions. Invocation
//! execution samples them once and applies the resulting pose to finite clips.

use crate::effect::recipe::{MeshAssetId, VectorSpread};

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Selects the source-local position sampled by a mesh birth.
#[derive(Clone, Debug)]
pub enum MeshBirthPosition {
    /// Preserves the recipe's birth anchor.
    Anchor,
    /// Samples another mesh's undeformed source vertices.
    Vertices {
        /// Definition-owned source asset supplying mesh-local world positions.
        source: MeshAssetId,
        /// Definition-owned turn applied to the sampled vertex before the offset.
        rotation: Quat,
        /// Definition-owned source-local translation in Bevy world units.
        offset: Vec3,
    },
}

/// Defines sampled mesh placement, scale, rotation and spin.
#[derive(Clone, Debug)]
pub struct MeshScatter {
    /// Definition-owned birth position sampled before coordinate-frame conversion.
    pub position: MeshBirthPosition,
    /// Definition-owned positive lower and upper dimensionless uniform scale.
    pub scale: Vec2,
    /// Definition-owned XYZ Euler angles in radians around mesh-local axes.
    pub rotation: VectorSpread,
    /// Definition-owned local angular velocity in radians per second.
    pub spin: VectorSpread,
}

impl MeshScatter {
    /// Supplies anchor placement, identity scale and stationary rotation.
    pub const DEFAULT: Self = Self {
        position: MeshBirthPosition::Anchor,
        scale: Vec2::ONE,
        rotation: VectorSpread::Fixed { value: Vec3::ZERO },
        spin: VectorSpread::Fixed { value: Vec3::ZERO },
    };

    /// Checks numeric ranges before mesh birth sampling.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        ensure!(
            self.scale.is_finite() && self.scale.x > 0.0 && self.scale.x <= self.scale.y,
            "effect mesh scatter placement or scale is invalid"
        );
        if let MeshBirthPosition::Vertices {
            offset, rotation, ..
        } = &self.position
        {
            ensure!(
                offset.is_finite() && rotation.is_normalized(),
                "effect mesh scatter offset is non-finite"
            );
        }
        self.rotation.check()?;
        self.spin.check()
    }
}
