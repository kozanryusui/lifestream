//! Defines the basis a sprite quad lies in and its Euler motion over age.
//!
//! Definitions select camera-facing quads or Euler-turned quads in a basis.
//! Birth samples the Euler phase and rates from the invocation's visual stream,
//! or takes a behavior-computed angle per display frame. Presentation resolves
//! the angles for the interpolated display age and composes the result with
//! the rendered camera every frame.
//!
//! # Bases
//!
//! | [`SpriteBasis`] | Quad rotation |
//! | --- | --- |
//! | `View` | Camera rotation, then the Euler turn in camera axes. Zero angles give a camera-facing quad. |
//! | `Frame` | Frame rotation, then the Euler turn. The quad is a world sheet. |
//! | `Velocity` | Minimal turn from world +Y to the particle's birth velocity, then the Euler turn. |
//! | `Axis` | The quad keeps the frame and Euler image of local +Y as its up axis and turns about it toward the camera. |
//!
//! Euler angles use Bevy axes and compose as `Ry * Rx * Rz`, so `Rz` turns the
//! quad first. Native angles in units of `0x1000` per turn convert with
//! `(x, -y, -z) * TAU / 4096`, because native Y and Z point opposite to Bevy Y and Z.

use super::super::{FrameSlot, VectorSpread};

use anyhow::{ensure, Result};
use bevy::prelude::Vec3;
use std::sync::Arc;

/// Selects the coordinate basis that Euler angles turn a sprite quad in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpriteBasis {
    /// Turns the quad in camera axes; the quad follows camera rotation.
    View,
    /// Turns the quad in a frame's axes; the quad is a world sheet.
    Frame(
        /// Definition-owned frame whose birth rotation supplies the axes.
        BasisFrame,
    ),
    /// Turns the quad in a basis whose +Y follows the particle's birth velocity; particles only.
    Velocity,
    /// Faces the camera around the Euler-turned frame +Y axis, which stays the quad's up axis.
    Axis(
        /// Definition-owned frame whose birth rotation supplies the axes.
        BasisFrame,
    ),
}

/// Selects the frame whose rotation a sprite basis uses at birth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BasisFrame {
    /// Uses the anchor's frame, or world axes for anchors without a frame.
    Anchor,
    /// Uses a frame captured earlier in the recipient branch, independent of the anchor.
    Slot(
        /// Definition-owned slot; recipient-local frames take precedence over global frames.
        FrameSlot,
    ),
}

/// Selects how a sprite quad faces the camera or the world.
#[derive(Clone, Debug)]
pub enum SpriteOrientation {
    /// Faces the camera and rolls around camera-local Z.
    Camera,
    /// Turns the quad by sampled Euler angles that change linearly with display age.
    Euler {
        /// Definition-owned basis that the Euler turn applies in.
        basis: SpriteBasis,
        /// Definition-owned birth angles in radians around Bevy X, Y and Z, composed `Ry * Rx * Rz`.
        angles: VectorSpread,
        /// Definition-owned angle change in radians per 15 Hz display frame around Bevy X, Y and Z.
        rates: VectorSpread,
    },
    /// Turns the quad by behavior-computed Euler angles for each 15 Hz display frame.
    ///
    /// Behaviors build it at birth when the original changes a sprite's angles
    /// by rules that a linear rate cannot express. Presentation interpolates
    /// between adjacent frames and holds the last angles afterward.
    Track {
        /// Definition-owned basis that the Euler turn applies in.
        basis: SpriteBasis,
        /// Behavior-owned angles in radians around Bevy X, Y and Z, composed `Ry * Rx * Rz`, with 1..=4096 entries.
        angles: Arc<[Vec3]>,
    },
}

impl SpriteOrientation {
    /// Checks finite Euler phase, rate and track bounds before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        match self {
            Self::Camera => {}
            Self::Euler { angles, rates, .. } => {
                angles.check()?;
                rates.check()?;
            }
            Self::Track { angles, .. } => ensure!(
                (1..=4096).contains(&angles.len()) && angles.iter().all(|angle| angle.is_finite()),
                "sprite orientation track requires 1..=4096 finite angles"
            ),
        }
        Ok(())
    }
}
