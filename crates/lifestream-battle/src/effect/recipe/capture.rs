//! Defines image slots and finite geometry or stage-history snapshot requests.
//!
//! Effect timelines select source geometry and image dimensions. Capture playback
//! freezes source geometry and the fixed camera pose at birth. Receivers bind a
//! slot after a fixed-tick boundary; rendering never holds timeline execution.
//! History requests copy logical viewport pixels from the last composed stage,
//! either at a fixed origin or centered on a projected [`ScreenPoint`].

use super::EffectAnchor;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::f32::consts::PI;

/// Width and height of the composed stage image in logical battle viewport pixels.
pub const HISTORY_SIZE: UVec2 = UVec2::new(320, 240);

/// Identifies an image within an invocation's recipient branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CaptureSlot(
    /// Definition-owned zero-based image slot.
    pub usize,
);

/// Requests a frozen source image with a finite rendering lifetime.
#[derive(Clone, Debug)]
pub struct CaptureRecipe {
    /// Definition-owned source view frozen at birth; history requires [`CaptureView::Scene`].
    pub view: CaptureView,
    /// Definition-owned image slot replaced by this birth.
    pub slot: CaptureSlot,
    /// Definition-owned geometry or last rendered image selected at birth.
    pub subject: CaptureSubject,
    /// Whether the image keys out its cleared background.
    ///
    /// The original's capture request flag sets the texture's color key, so
    /// pixels that the subject does not cover stay transparent. Actor
    /// subjects always key. Kujata's arena capture sets the flag.
    pub key: bool,
    /// Definition-owned width and height in pixels, each in `1..=1024`.
    pub size: UVec2,
    /// Definition-owned rendering cap in eligible battle frames, in `1..=4096`.
    ///
    /// The owner must drain its visuals by the battle frame that reaches the
    /// cap; a later frame ends the capture and force-completes the effect with
    /// a warning.
    pub ticks: u16,
}

/// Selects the geometry or stage image frozen by a capture request.
#[derive(Clone, Debug)]
pub enum CaptureSubject {
    /// Selects a scene arena member in its asset-space pose.
    Arena(
        /// Definition-owned zero-based arena member index.
        usize,
    ),
    /// Selects a live actor's fixed body and weapon pose through a model point.
    ///
    /// The image is color-keyed: pixels that the actor does not cover stay transparent.
    Actor(
        /// Definition-owned actor-point anchor; runtime requires a live actor binding.
        EffectAnchor,
    ),
    /// Copies a region of the last composed stage image before receiver rendering.
    History {
        /// Definition-owned placement of the copied region.
        origin: HistoryOrigin,
    },
}

/// Places a history capture region in the logical viewport.
#[derive(Clone, Debug)]
pub enum HistoryOrigin {
    /// Uses a fixed top-left origin.
    Fixed(
        /// Definition-owned top-left origin in logical viewport pixels, within [`HISTORY_SIZE`].
        UVec2,
    ),
    /// Centers the region on a projected point at birth.
    ///
    /// The top-left origin is `floor(point) - size / 2` with integer halving,
    /// limited so that the region stays inside [`HISTORY_SIZE`].
    Point(
        /// Definition-owned projected point and its clamp range.
        ScreenPoint,
    ),
}

/// Projects a world point to the logical viewport and clamps the result.
///
/// The point uses the camera view that the screen shows. Capture births project
/// it once; screen meshes project it again on every rendered frame, so camera
/// motion moves them while the world point stays fixed.
#[derive(Clone, Debug)]
pub struct ScreenPoint {
    /// Definition-owned world point, sampled at birth.
    pub anchor: EffectAnchor,
    /// Definition-owned inclusive clamp range in logical viewport pixels, X right and Y down.
    ///
    /// `min` must not exceed `max`; both lie within [`HISTORY_SIZE`].
    pub bounds: Rect,
}

impl ScreenPoint {
    /// Checks the anchor and the clamp range.
    pub(super) fn check(&self) -> Result<()> {
        self.anchor.check()?;
        ensure!(
            self.bounds.min.is_finite()
                && self.bounds.max.is_finite()
                && self.bounds.min.cmple(self.bounds.max).all()
                && self.bounds.min.cmpge(Vec2::ZERO).all()
                && self.bounds.max.cmple(HISTORY_SIZE.as_vec2()).all(),
            "effect screen point bounds are invalid"
        );
        Ok(())
    }
}

/// Selects the camera frozen for source image rendering.
#[derive(Clone, Debug)]
pub enum CaptureView {
    /// Freezes the scene's fixed camera pose and projection.
    Scene,
    /// Crops the presented scene view around a birth-bound point in logical viewport pixels.
    ///
    /// The crop uses the camera view that the screen shows at birth: the word
    /// camera's view when one owns the scene, otherwise the scene camera.
    Viewport {
        /// Definition-owned world point projected to the output image's center at birth.
        anchor: EffectAnchor,
    },
    /// Looks between birth-bound offsets using an explicit perspective field of view.
    LookAt {
        /// Definition-owned world position sampled at birth.
        anchor: EffectAnchor,
        /// Definition-owned eye offset in Bevy world units from the bound anchor.
        eye: Vec3,
        /// Definition-owned focus offset in Bevy world units from the bound anchor.
        focus: Vec3,
        /// Definition-owned world up direction, finite and independent of the viewing axis.
        up: Vec3,
        /// Definition-owned vertical field of view in radians, strictly between zero and pi.
        fov: f32,
    },
    /// Renders through a native view transform whose axes can scale differently.
    ///
    /// The transform maps native anchor-local positions to native view
    /// positions (X right, Y down, Z forward) with column vectors:
    /// `view = matrix * local + translation`. Rows of different lengths scale
    /// the image anisotropically; the rows must be mutually orthogonal. The
    /// perspective projection uses `fov` across the image height.
    Native {
        /// Definition-owned frame anchor whose birth position and axes define anchor-local space.
        anchor: EffectAnchor,
        /// Definition-owned dimensionless matrix in native axes with mutually orthogonal, nonzero rows.
        matrix: Mat3,
        /// Definition-owned view translation in native units.
        translation: Vec3,
        /// Definition-owned vertical field of view in radians, strictly between zero and pi.
        fov: f32,
    },
}

impl CaptureRecipe {
    /// Checks image allocation and fixed lifetime limits before execution.
    pub(super) fn check(&self) -> Result<()> {
        if let CaptureSubject::Actor(anchor) = &self.subject {
            anchor.check()?;
        }
        if let CaptureView::Viewport { anchor } = &self.view {
            anchor.check()?;
        }
        if let CaptureView::LookAt {
            anchor,
            eye,
            focus,
            up,
            fov,
        } = &self.view
        {
            anchor.check()?;
            ensure!(
                eye.is_finite()
                    && focus.is_finite()
                    && up.is_finite()
                    && (focus - eye)
                        .try_normalize()
                        .zip(up.try_normalize())
                        .is_some_and(|(axis, up)| axis.cross(up).try_normalize().is_some()),
                "effect capture view axes are invalid"
            );
            ensure!(
                fov.is_finite() && *fov > 0.0 && *fov < PI,
                "effect capture field of view is invalid"
            );
        }
        if let CaptureView::Native {
            anchor,
            matrix,
            translation,
            fov,
        } = &self.view
        {
            anchor.check()?;
            let rows = [matrix.row(0), matrix.row(1), matrix.row(2)];
            ensure!(
                matrix.is_finite()
                    && translation.is_finite()
                    && rows.iter().all(|row| row.length_squared() > 0.0)
                    && [(0, 1), (0, 2), (1, 2)].into_iter().all(|(first, second)| {
                        rows[first].dot(rows[second]).abs()
                            <= 0.001 * rows[first].length() * rows[second].length()
                    }),
                "effect capture native view is not a scaled rotation"
            );
            ensure!(
                fov.is_finite() && *fov > 0.0 && *fov < PI,
                "effect capture field of view is invalid"
            );
        }
        ensure!(
            (1..=1024).contains(&self.size.x) && (1..=1024).contains(&self.size.y),
            "effect capture image dimensions are invalid"
        );
        if let CaptureSubject::History { origin } = &self.subject {
            ensure!(
                matches!(self.view, CaptureView::Scene),
                "history capture does not select a camera view"
            );
            ensure!(
                self.size.cmple(HISTORY_SIZE).all(),
                "history capture region exceeds the logical viewport"
            );
            match origin {
                HistoryOrigin::Fixed(origin) => ensure!(
                    origin.cmple(HISTORY_SIZE - self.size).all(),
                    "history capture region exceeds the logical viewport"
                ),
                HistoryOrigin::Point(point) => point.check()?,
            }
        }
        ensure!(
            (1..=4096).contains(&self.ticks),
            "effect capture duration is invalid"
        );
        Ok(())
    }
}
