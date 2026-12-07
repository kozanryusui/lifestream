//! Defines pools of constant-size screen points that move under particle motion.
//!
//! Behaviors sample every point's birth offset, velocity and per-frame color
//! and start the points of a battle frame as a single pool. The point
//! controller integrates their motion on the battle frame clock, optionally
//! under a particle field, and retires them by lifetime, by a box around the
//! anchor or when they leave the battle viewport. Presentation projects each
//! point and draws a fixed logical-pixel square or corner triangle at its
//! projected position and view depth, flat or textured from a captured image
//! or a standalone effect texture.
//!
//! # Shapes
//!
//! | [`PointShape`] | Original packet | Covered pixels from the projected point |
//! | --- | --- | --- |
//! | [`PointShape::Square`] | Rectangles `0x60`/`0x62` with a width and height | X right and Y down by the size. |
//! | [`PointShape::Corner`] | Dots `0x68`/`0x6a` | A right triangle with legs of the size along X right and Y down. |
//! | [`PointShape::Centered`] | Screen quads around a projected point | Half the size in each direction. |
//!
//! The original's packet coordinates are 640 x 480 window pixels, so a size of
//! `n` window pixels is `n / 2` logical viewport pixels.

use super::{
    CaptureSlot, EffectAnchor, FieldSlot, ParticleIntegrator, PolygonBlend, TextureAssetId,
};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Maximum points in a point operation.
const MAX_POINTS: usize = 2048;

/// Selects the screen shape of a point pool.
#[derive(Clone, Copy, Debug)]
pub enum PointShape {
    /// Draws a square whose top-left corner is the projected point.
    Square(
        /// Definition-owned edge length in logical viewport pixels, in `0.25..=128`.
        f32,
    ),
    /// Draws a right triangle whose right angle is the projected point.
    Corner(
        /// Definition-owned leg length in logical viewport pixels, in `0.25..=16`.
        f32,
    ),
    /// Draws a square whose center is the projected point.
    Centered(
        /// Definition-owned edge length in logical viewport pixels, in `0.25..=128`.
        f32,
    ),
}

/// Supplies a point's birth state and its color for each drawn battle frame.
#[derive(Clone, Debug)]
pub struct PointParticle {
    /// Behavior-owned offset from the anchor in the anchor's axes, in Bevy world units.
    pub position: Vec3,
    /// Behavior-owned velocity in the anchor's axes, in Bevy world units per second.
    ///
    /// A battle frame spans 1/30 second of particle motion, so native units per
    /// battle frame convert by `0.01 * 30`.
    pub velocity: Vec3,
    /// Behavior-owned normalized RGB for each drawn battle frame, 1..=4096 entries.
    ///
    /// The length is the point's lifetime; raw packet bytes divide by 255.
    pub colors: Arc<[Vec3]>,
}

/// Defines the motion of every point in a pool.
#[derive(Clone, Debug)]
pub struct PointMotion {
    /// Definition-owned update order; [`ParticleIntegrator::Path`] and [`ParticleIntegrator::AnchorPath`] are rejected.
    pub integrator: ParticleIntegrator,
    /// Definition-owned constant acceleration in the anchor's axes, in Bevy world units per second squared.
    pub acceleration: Vec3,
    /// Definition-owned nonnegative XYZ velocity multipliers per battle frame.
    pub velocity_scale: Vec3,
    /// Definition-owned field slot resolved at birth; absence applies only local motion inputs.
    ///
    /// The field's expiry removes its points.
    pub field: Option<FieldSlot>,
    /// Definition-owned number of battle frames after birth that move the points.
    ///
    /// Later frames hold the last position. Use [`u16::MAX`] for points that move throughout.
    pub moves: u16,
}

impl PointMotion {
    /// Supplies points that keep their birth velocity throughout their lifetime.
    pub const DEFAULT: Self = Self {
        integrator: ParticleIntegrator::Analytic,
        acceleration: Vec3::ZERO,
        velocity_scale: Vec3::ONE,
        field: None,
        moves: u16::MAX,
    };
}

/// Retires points that leave a box around the anchor.
#[derive(Clone, Debug)]
pub struct PointBounds {
    /// Definition-owned lower corner in the anchor's axes, in Bevy world units from the anchor.
    pub min: Vec3,
    /// Definition-owned upper corner in the anchor's axes, component-wise at least `min`.
    ///
    /// [`f32::MAX`] leaves an axis open.
    pub max: Vec3,
}

/// Starts a finite pool of constant-size screen points.
#[derive(Clone, Debug)]
pub struct PointRecipe {
    /// Definition-owned origin and axes, sampled at birth.
    pub anchor: EffectAnchor,
    /// Behavior-owned points, with 1..=2048 entries.
    pub points: Arc<[PointParticle]>,
    /// Definition-owned screen shape and size.
    pub shape: PointShape,
    /// Definition-owned blend equation; semitransparent original packets draw additively.
    pub blend: PolygonBlend,
    /// Definition-owned motion inputs.
    pub motion: PointMotion,
    /// Definition-owned box retirement checked before each motion step; absence keeps every point.
    pub bounds: Option<PointBounds>,
    /// Definition-owned choice to retire a point when its projection leaves the
    /// battle viewport, logical pixels `0..320` by `0..166`.
    ///
    /// The check runs on every render, also while the scene pauses.
    pub viewport: bool,
    /// Definition-owned image region drawn across every point's shape; absence draws flat colors.
    pub texture: Option<PointTexture>,
    /// Definition-owned choice to move the anchor origin with the camera.
    ///
    /// When true, every render replaces the birth anchor position with the
    /// current camera position, so the points keep their offsets from the eye
    /// in the birth-captured anchor axes. This is the original's view
    /// composition with a zero translation: the points rotate with the view
    /// but do not move closer when the eye moves.
    pub eye: bool,
}

/// Maps an image region across each point's screen shape.
///
/// The region's minimum corner lies at the top-left corner of the shape's
/// square and its maximum corner at the bottom-right corner, so a corner
/// triangle draws half the region. The point colors modulate the image, as
/// vertex colors modulate textured geometry: a color of one draws the image
/// unchanged.
#[derive(Clone, Debug)]
pub struct PointTexture {
    /// Definition-owned image source.
    pub image: PointImage,
    /// Definition-owned normalized texture rectangle, U right and V down.
    pub uv: Rect,
}

/// Selects the image that a textured point pool samples.
#[derive(Clone, Debug)]
pub enum PointImage {
    /// Samples a capture slot written on an earlier battle frame.
    Capture(
        /// Definition-owned capture slot.
        CaptureSlot,
    ),
    /// Samples a standalone texture of the effect's asset declarations.
    Texture(
        /// Definition-owned texture identity, loaded before invocation startup.
        TextureAssetId,
    ),
}

impl PointRecipe {
    /// Defines additive two-pixel squares without motion inputs or retirement bounds.
    pub fn new(anchor: EffectAnchor, points: Arc<[PointParticle]>) -> Self {
        Self {
            anchor,
            points,
            shape: PointShape::Square(1.0),
            blend: PolygonBlend::Additive,
            motion: PointMotion::DEFAULT,
            bounds: None,
            viewport: false,
            texture: None,
            eye: false,
        }
    }

    /// Returns the battle frames from birth until the last point retires.
    pub(crate) fn ticks(&self) -> u16 {
        self.points
            .iter()
            .map(|point| u16::try_from(point.colors.len()).unwrap_or(u16::MAX))
            .max()
            .unwrap_or(0)
    }

    /// Checks bounds, finite motion inputs and color ranges.
    pub(super) fn check(&self) -> Result<()> {
        self.anchor.check()?;
        ensure!(
            (1..=MAX_POINTS).contains(&self.points.len()),
            "effect point pool requires 1..={MAX_POINTS} points"
        );
        let (limit, size) = match &self.shape {
            PointShape::Square(size) | PointShape::Centered(size) => (128.0, size),
            PointShape::Corner(size) => (16.0, size),
        };
        ensure!(
            size.is_finite() && (0.25..=limit).contains(size),
            "effect point size is invalid"
        );
        let motion = &self.motion;
        ensure!(
            !matches!(
                &motion.integrator,
                ParticleIntegrator::Path(_) | ParticleIntegrator::AnchorPath(_)
            ) && motion.acceleration.is_finite()
                && motion.velocity_scale.is_finite()
                && motion.velocity_scale.cmpge(Vec3::ZERO).all(),
            "effect point motion is invalid"
        );
        ensure!(
            self.bounds
                .as_ref()
                .is_none_or(|bounds| !bounds.min.is_nan()
                    && !bounds.max.is_nan()
                    && bounds.min.cmple(bounds.max).all()),
            "effect point bounds are invalid"
        );
        ensure!(
            self.texture
                .as_ref()
                .is_none_or(|texture| texture.uv.min.is_finite() && texture.uv.max.is_finite()),
            "effect point texture region is non-finite"
        );
        for point in self.points.iter() {
            ensure!(
                point.position.is_finite()
                    && point.velocity.is_finite()
                    && (1..=4096).contains(&point.colors.len())
                    && point.colors.iter().all(|color| color.is_finite()
                        && color.cmpge(Vec3::ZERO).all()
                        && color.cmple(Vec3::ONE).all()),
                "effect point is invalid"
            );
        }
        Ok(())
    }
}
