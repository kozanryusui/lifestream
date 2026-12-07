//! Defines birth-captured coordinate frames for effect placement.
//!
//! Definitions project an anchor onto selected world axes and choose a
//! heading. Runtime retains the resulting rigid transform in an
//! invocation slot. Visual births capture its position and orientation while
//! result targeting remains action-owned.
//!
//! # Heading modes
//!
//! | [`FrameHeading`] | Frame forward (local +Z) |
//! | --- | --- |
//! | `Axis` | Either direction of a fixed world axis, toward another anchor. |
//! | `Toward` | The horizontal direction from the origin toward another anchor. |
//! | `Line` | The direction from the origin toward another anchor, including height; local X stays horizontal. |
//! | `Direction` | A fixed horizontal world direction. |
//! | `Facing` | The facing of the actor that the origin samples. |
//! | `Point` | The full rotation of the actor point that the origin samples; the frame can tilt. |

use super::EffectAnchor;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Identifies a coordinate frame captured within an invocation's recipient branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrameSlot(
    /// Definition-owned slot written before frame anchors sample it.
    pub usize,
);

/// Selects the heading of a captured frame.
#[derive(Clone, Debug)]
pub enum FrameHeading {
    /// Faces along the direction of a horizontal axis whose projection toward an anchor is nonnegative.
    Axis {
        /// Definition-owned anchor sampled at frame birth.
        toward: EffectAnchor,
        /// Definition-owned horizontal unit axis in Bevy world space.
        axis: Vec3,
    },
    /// Faces along the horizontal direction from the origin toward an anchor.
    ///
    /// The anchor must differ from the origin in world X or Z.
    Toward(
        /// Definition-owned anchor sampled at frame birth.
        EffectAnchor,
    ),
    /// Faces along the direction from the origin toward an anchor, including its height difference.
    ///
    /// Local X stays horizontal and local Y is perpendicular to the direction.
    /// The anchor must differ from the origin in world X or Z.
    Line(
        /// Definition-owned anchor sampled at frame birth.
        EffectAnchor,
    ),
    /// Faces along a fixed horizontal unit direction in Bevy world axes.
    Direction(
        /// Definition-owned unit vector with zero world Y.
        Vec3,
    ),
    /// Faces along the current facing of the actor that the origin anchor samples.
    ///
    /// The origin must sample an actor or model point.
    Facing,
    /// Faces along the current facing of the actor that another anchor samples.
    ///
    /// The anchor must sample an actor or model point.
    FacingOf(
        /// Definition-owned anchor sampled at frame birth.
        EffectAnchor,
    ),
    /// Uses the full rotation of the actor point that the origin samples, including pitch and roll.
    ///
    /// The origin must sample an actor point. Frame-local axes match the point's axes.
    Point,
}

/// Displaces a frame forward by the origin actor's extent plus padding, up to a limit.
#[derive(Clone, Copy, Debug)]
pub struct FrameReach {
    /// Definition-owned distance added to the actor's unscaled extent, in Bevy world units.
    pub padding: f32,
    /// Definition-owned maximum displacement in Bevy world units.
    pub limit: f32,
}

/// Requests a rigid frame with a selected heading.
#[derive(Clone, Debug)]
pub struct FrameRecipe {
    /// Definition-owned destination slot in the current recipient branch.
    pub slot: FrameSlot,
    /// Definition-owned world position sampled at frame birth.
    pub origin: EffectAnchor,
    /// Definition-owned world-axis mask; each component is zero or one.
    pub axes: Vec3,
    /// Definition-owned heading selected before origin projection.
    pub heading: FrameHeading,
    /// Definition-owned displacement in frame-local world units after heading selection.
    pub offset: Vec3,
    /// Definition-owned forward displacement from the origin actor's extent, added to `offset`.
    ///
    /// The origin must sample an actor point whose model has extent metadata.
    pub reach: Option<FrameReach>,
    /// Definition-owned choice to raise a frame below the ground to world Y zero.
    pub floor: bool,
}

impl FrameRecipe {
    /// Captures a frame at `origin`'s world Z coordinate, heading along world Z toward `toward`.
    ///
    /// `distance` displaces the frame origin along that heading in world units.
    pub const fn along_z(
        slot: usize,
        origin: EffectAnchor,
        toward: EffectAnchor,
        distance: f32,
    ) -> Self {
        Self {
            slot: FrameSlot(slot),
            origin,
            axes: Vec3::Z,
            heading: FrameHeading::Axis {
                toward,
                axis: Vec3::Z,
            },
            offset: Vec3::new(0.0, 0.0, distance),
            reach: None,
            floor: false,
        }
    }

    /// Checks anchor inputs, axis projection and finite local displacement.
    pub(super) fn check(&self) -> Result<()> {
        self.origin.check()?;
        match &self.heading {
            FrameHeading::Axis { toward, axis } => {
                toward.check()?;
                ensure!(
                    axis.is_finite()
                        && axis.y == 0.0
                        && (axis.length_squared() - 1.0).abs() < 0.001,
                    "effect frame axis is invalid"
                );
            }
            FrameHeading::Toward(toward)
            | FrameHeading::FacingOf(toward)
            | FrameHeading::Line(toward) => toward.check()?,
            FrameHeading::Direction(direction) => ensure!(
                direction.is_finite()
                    && direction.y == 0.0
                    && (direction.length_squared() - 1.0).abs() < 0.001,
                "effect frame direction is invalid"
            ),
            FrameHeading::Facing | FrameHeading::Point => {}
        }
        ensure!(
            self.axes
                .to_array()
                .iter()
                .all(|value| *value == 0.0 || *value == 1.0),
            "effect frame projection mask is invalid"
        );
        ensure!(self.offset.is_finite(), "effect frame offset is invalid");
        if let Some(reach) = &self.reach {
            ensure!(
                reach.padding.is_finite() && reach.limit.is_finite() && reach.limit >= 0.0,
                "effect frame reach is invalid"
            );
        }
        Ok(())
    }
}
