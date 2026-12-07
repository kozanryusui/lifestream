//! Defines screen layers: textured or flat quads in logical viewport pixels behind the stage and every model.
//!
//! Behaviors compute each layer's quads for every battle frame at birth and
//! start the layer as a single operation. The screen layer controller ages the
//! layer on the battle frame clock and draws the current frame's quads in the
//! battle background pass, so stage geometry, actors and effects draw over
//! them. A battle frame's quads show unchanged until the next battle frame.
//!
//! # Coordinate space
//!
//! Corner positions are logical viewport pixels of the 320 by 240 view, X
//! right and Y down from the top-left corner. Texture coordinates are texels of
//! the layer's texture, U right and V down.
//!
//! # Placement
//!
//! | [`ScreenPlacement`] | Corner position |
//! | --- | --- |
//! | [`ScreenPlacement::Fixed`] | The quad's corners as given. |
//! | [`ScreenPlacement::ViewAngles`] | The corners plus the quad's [`ScreenScroll`] offset, computed from the yaw and pitch of the anchor's axes in the rendered view. |
//! | [`ScreenPlacement::UprightRows`] | Corners with a row index take the projected Y of that row's point on each render; X stays as given. |
//!
//! # Order
//!
//! Layers with a larger [`ScreenLayerRecipe::depth`] draw first. Quads of a
//! layer draw in list order, so later quads cover earlier ones. Quads use strip
//! order: triangles `0, 1, 2` and `1, 3, 2`, so corners 0 and 3 lie
//! diagonally opposite.

use super::{EffectAnchor, PolygonBlend, TextureAssetId};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Maximum quads in a battle frame of a screen layer.
const MAX_QUADS: usize = 256;

/// Maximum row points of an upright-rows placement.
const MAX_ROWS: usize = 16;

/// Starts a finite layer of screen quads behind the stage and every model.
#[derive(Clone, Debug)]
pub struct ScreenLayerRecipe {
    /// Definition-owned standalone texture declared by the script; `None` draws the corner colors.
    pub texture: Option<TextureAssetId>,
    /// Definition-owned blend equation applied throughout the layer's lifetime.
    pub blend: PolygonBlend,
    /// Definition-owned raw screen depth in `0..1`; a larger depth draws behind a smaller one.
    pub depth: f32,
    /// Behavior-owned quads, one list per battle frame from birth, with 1..=4096 frames.
    ///
    /// Each list holds at most 256 quads; an empty list draws nothing on that frame.
    pub frames: Arc<[Vec<ScreenQuad>]>,
    /// Definition-owned placement rule applied on each render.
    pub placement: ScreenPlacement,
}

/// Supplies the corners and the scroll rule of a screen quad.
#[derive(Clone, Debug)]
pub struct ScreenQuad {
    /// Behavior-owned corners in strip order: top-left, top-right, bottom-left, bottom-right.
    pub corners: [ScreenCorner; 4],
    /// Definition-owned view-angle scroll; it must be present exactly when the placement is [`ScreenPlacement::ViewAngles`].
    pub scroll: Option<ScreenScroll>,
}

/// Supplies a screen quad corner for a battle frame.
#[derive(Clone, Debug)]
pub struct ScreenCorner {
    /// Behavior-owned position in logical viewport pixels, X right and Y down.
    pub position: Vec2,
    /// Behavior-owned texture coordinate in texels, U right and V down; flat layers ignore it.
    pub texel: Vec2,
    /// Behavior-owned display RGB multiplier, each lane in `0..=1`.
    ///
    /// Flat layers draw this color. Textured layers multiply the texel color by it.
    pub color: Vec3,
    /// Behavior-owned row point index of an [`ScreenPlacement::UprightRows`] placement; the projected Y of that point replaces the corner's Y.
    ///
    /// It must be `None` for other placements.
    pub row: Option<usize>,
}

/// Offsets a quad by wrapped view angles.
///
/// For each axis, the offset in logical viewport pixels is
/// `scale * (rem_euclid(origin + rate * angle, period) + bias)`, where X uses
/// the yaw and Y the pitch of [`ScreenPlacement::ViewAngles`].
#[derive(Clone, Debug)]
pub struct ScreenScroll {
    /// Definition-owned angle origin in half Q12 turns, `0x800` per turn.
    pub origin: IVec2,
    /// Definition-owned signed angle multiplier.
    pub rate: IVec2,
    /// Definition-owned positive wrap period in half Q12 turns.
    pub period: IVec2,
    /// Definition-owned offset added after wrapping, in half Q12 turns.
    pub bias: IVec2,
    /// Definition-owned logical viewport pixels per half Q12 turn.
    pub scale: IVec2,
}

/// Selects how a screen layer places its quads on each render.
#[derive(Clone, Debug)]
pub enum ScreenPlacement {
    /// Draws the corners as given.
    Fixed,
    /// Scrolls each quad by the yaw and pitch of the anchor's axes in the rendered camera's view.
    ///
    /// With `x` and `z` the anchor's native X and Z axes (X right, Y down, Z
    /// forward) in native view axes, the yaw is `atan2(x.x, -x.z)` and the
    /// pitch is `atan2(z.y, length(z.x, z.z))`. Both truncate to Q12 turns,
    /// then halve toward negative infinity.
    ViewAngles {
        /// Definition-owned frame or actor anchor supplying the axes, sampled at birth.
        anchor: EffectAnchor,
    },
    /// Replaces corner Y with projected rows in a camera-upright basis at the anchor.
    ///
    /// With `d` the anchor's native Y axis (down) in native view axes, the
    /// basis has the axes `x = normalize(d.y, -d.x, 0)`, `y = d` and
    /// `z = normalize(x cross y)` at the anchor origin `t` in native view
    /// space. A point `p` lies at view `v = t + p.x * x + p.y * y + p.z * z`
    /// and projects to `120 + focal * v.y / v.z` logical pixels. Rows behind
    /// the camera hide the layer for that render.
    UprightRows {
        /// Definition-owned frame or actor anchor supplying the origin and axes, sampled at birth.
        anchor: EffectAnchor,
        /// Definition-owned points in native units (X right, Y down, Z forward), with 1..=16 entries.
        points: Arc<[Vec3]>,
    },
}

impl ScreenLayerRecipe {
    /// Returns the battle frames from birth until the layer retires.
    pub(crate) fn ticks(&self) -> u16 {
        u16::try_from(self.frames.len()).unwrap_or(u16::MAX)
    }

    /// Checks bounds, finite corners, color ranges and placement inputs.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.frames.len()),
            "screen layer requires 1..=4096 frames"
        );
        ensure!(
            self.depth.is_finite() && (0.0..1.0).contains(&self.depth),
            "screen layer depth is invalid"
        );
        let rows = match &self.placement {
            ScreenPlacement::Fixed => 0,
            ScreenPlacement::ViewAngles { anchor } => {
                anchor.check()?;
                0
            }
            ScreenPlacement::UprightRows { anchor, points } => {
                anchor.check()?;
                ensure!(
                    (1..=MAX_ROWS).contains(&points.len())
                        && points.iter().all(|point| point.is_finite()),
                    "screen layer rows are invalid"
                );
                points.len()
            }
        };
        let scrolls = matches!(self.placement, ScreenPlacement::ViewAngles { .. });
        for quads in self.frames.iter() {
            ensure!(
                quads.len() <= MAX_QUADS,
                "screen layer frame holds more than {MAX_QUADS} quads"
            );
            for quad in quads {
                ensure!(
                    quad.scroll.is_some() == scrolls,
                    "screen layer scroll does not match its placement"
                );
                if let Some(scroll) = &quad.scroll {
                    ensure!(
                        scroll.period.cmpgt(IVec2::ZERO).all(),
                        "screen layer scroll period is invalid"
                    );
                }
                for corner in &quad.corners {
                    ensure!(
                        corner.position.is_finite()
                            && corner.texel.is_finite()
                            && corner.color.is_finite()
                            && corner.color.cmpge(Vec3::ZERO).all()
                            && corner.color.cmple(Vec3::ONE).all()
                            && corner.row.is_none_or(|row| row < rows),
                        "screen layer corner is invalid"
                    );
                }
            }
        }
        Ok(())
    }
}
