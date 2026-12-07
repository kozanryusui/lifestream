//! Defines mesh placement between world-space endpoints.
//!
//! Scripts choose a destination, mesh length axis and reference length. Runtime
//! binds both endpoints at birth. Mesh presentation uses their interpolated
//! positions and the current camera to stretch and orient the clip. An
//! [`AimRecipe`] orients the clip the same way and keeps its scale.

use super::EffectAnchor;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Selects a signed mesh-local principal axis.
#[derive(Clone, Copy, Debug)]
pub enum SpanAxis {
    /// Selects positive local X.
    X,
    /// Selects negative local X.
    NegativeX,
    /// Selects positive local Y.
    Y,
    /// Selects negative local Y.
    NegativeY,
    /// Selects positive local Z.
    Z,
    /// Selects negative local Z.
    NegativeZ,
}

impl SpanAxis {
    /// Supplies the unit direction of the mesh-local axis.
    pub(crate) fn direction(&self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::NegativeX => Vec3::NEG_X,
            Self::Y => Vec3::Y,
            Self::NegativeY => Vec3::NEG_Y,
            Self::Z => Vec3::Z,
            Self::NegativeZ => Vec3::NEG_Z,
        }
    }
}

/// Selects rotation around a span's world-space length axis.
#[derive(Clone, Debug)]
pub enum SpanRoll {
    /// Preserves the shortest rotation from the local axis to the span.
    Fixed,
    /// Turns a mesh-local normal toward the current camera.
    Camera {
        /// Definition-owned normal perpendicular to the length axis.
        normal: SpanAxis,
    },
    /// Aligns the length axis in two turns and rolls it by the angle between world up and the eye.
    ///
    /// The length axis, local X or negative X, first turns about world Y onto
    /// the horizontal span direction `h`, then about `h x u` onto the span
    /// direction `u`. In native axes the mesh then turns about local X by the
    /// angle between native `(0, -1, 0)`, world up, and `v`, the unit direction
    /// from `p` to the camera eye `e`; the angle is negated when the native
    /// `u x v` has a positive Y component. `p = s + u * (d . (e - s)) /
    /// 0x1000` uses the unnormalized native span `d = t - s` in native units.
    Eye,
}

/// Stretches a mesh from its anchor to a destination throughout clip playback.
#[derive(Clone, Debug)]
pub struct SpanRecipe {
    /// Definition-owned destination followed during the clip; saved anchors remain fixed.
    pub target: EffectAnchor,
    /// Definition-owned local length axis aligned from source to destination.
    pub axis: SpanAxis,
    /// Definition-owned positive mesh-local reference length in Bevy world units.
    pub length: f32,
    /// Definition-owned world-axis displacement added to the destination, in Bevy world units.
    pub offset: Vec3,
    /// Definition-owned rotation policy applied before the clip's local pose.
    pub roll: SpanRoll,
}

impl SpanRecipe {
    /// Checks reference geometry before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        self.target.check()?;
        ensure!(
            self.length.is_finite() && self.length > 0.0,
            "effect span length is invalid"
        );
        ensure!(
            self.offset.is_finite(),
            "effect span destination offset is non-finite"
        );
        if let SpanRoll::Camera { normal } = &self.roll {
            ensure!(
                normal.direction().dot(self.axis.direction()) == 0.0,
                "effect span camera normal is parallel to its length axis"
            );
        }
        if let SpanRoll::Eye = &self.roll {
            ensure!(
                matches!(self.axis, SpanAxis::X | SpanAxis::NegativeX),
                "effect span eye roll requires a local X length axis"
            );
        }
        Ok(())
    }
}

/// Turns a mesh's local axis from its followed anchor toward a destination without stretching it.
///
/// The placement is the anchor plus [`AimRecipe::offset`], with the shortest
/// rotation from the local axis onto the direction from the anchor to the
/// destination. The offset does not change that direction. A clip whose anchor
/// and destination coincide does not present on that frame.
#[derive(Clone, Debug)]
pub struct AimRecipe {
    /// Definition-owned destination followed during the clip; saved anchors remain fixed.
    pub target: EffectAnchor,
    /// Definition-owned local axis turned toward the destination.
    pub axis: SpanAxis,
    /// Definition-owned world-axis displacement of the placement in Bevy world units.
    pub offset: Vec3,
}

impl AimRecipe {
    /// Checks the destination and offset before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        self.target.check()?;
        ensure!(self.offset.is_finite(), "effect aim offset is non-finite");
        Ok(())
    }
}
