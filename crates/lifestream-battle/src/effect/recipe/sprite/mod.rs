//! Defines sprite births, quad orientation and finite property tracks.
//!
//! Definitions own immutable recipes and samples. Preparation checks numeric
//! inputs and limits; asset bindings check sample count against sprite lifetime.
//! Birth captures placement and chooses path and quad orientation. Presentation
//! evaluates camera-dependent orientation and radial displacement against the
//! current rendered view.

mod choice;
mod color;
mod orientation;
mod playback;
mod rotation;

/// Supplies sprite asset and palette selection at birth.
pub use choice::SpriteChoice;
/// Supplies sprite display colors and opacity.
pub use color::SpriteColor;
/// Supplies quad bases and Euler motion to effect births.
pub use orientation::{BasisFrame, SpriteBasis, SpriteOrientation};
/// Supplies sprite display schedules to effect births.
pub use playback::SpritePlayback;
/// Supplies birth angle choices and angular motion.
pub use rotation::{SpriteAngle, SpriteRotation};

use super::{AnchorRadial, AnchorSource, EffectAnchor, SpriteAssetId};
use lifestream_fixed::Q12;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Selects dimensionless quad-local X/Y scale and birth reflections.
#[derive(Clone, Debug)]
pub enum SpriteScale {
    /// Uses the authored scale without random draws.
    Fixed {
        /// Definition-owned finite X/Y multiplier; negative values reflect the corresponding axis.
        scale: Vec2,
    },
    /// Reflects each axis independently with equal probability at birth.
    RandomReflection {
        /// Definition-owned finite X/Y multiplier applied before sampled axis reflections.
        scale: Vec2,
    },
    /// Samples a uniform multiplier applied equally to X and Y at birth.
    UniformRange {
        /// Definition-owned finite lower dimensionless scale bound.
        min: f32,
        /// Definition-owned finite upper dimensionless scale bound, at least `min`.
        max: f32,
    },
    /// Samples a uniform multiplier at birth and applies it to fixed per-axis factors.
    StretchedRange {
        /// Definition-owned finite lower dimensionless multiplier bound.
        min: f32,
        /// Definition-owned finite upper dimensionless multiplier bound, at least `min`.
        max: f32,
        /// Definition-owned finite dimensionless X/Y factors applied with the sampled multiplier.
        stretch: Vec2,
    },
}

impl SpriteScale {
    /// Samples the original's Q12 scale `base + (rand & mask)` for both axes.
    ///
    /// The bounds are `base / 4096` and `(base + mask) / 4096`.
    pub const fn q12_masked(base: i32, mask: i32) -> Self {
        Self::UniformRange {
            min: Q12(base).to_f32(),
            max: Q12(base + mask).to_f32(),
        }
    }

    /// Uses `scale` for both quad-local axes without random draws.
    pub const fn uniform(scale: f32) -> Self {
        Self::Fixed {
            scale: Vec2::splat(scale),
        }
    }
}

/// Defines a sprite birth using an entry's sprite assets.
#[derive(Clone, Debug)]
pub struct SpriteRecipe {
    /// Definition-owned bank choices selected at birth; 1..=256 entries, with repetition supplying random weights.
    pub assets: SpriteChoice<SpriteAssetId>,
    /// Definition-owned palette-row choices selected independently at birth; 1..=256 entries.
    ///
    /// Every bank must bind every palette. A list with one entry consumes no random draw.
    pub palettes: SpriteChoice<u8>,
    /// Definition-owned frame progression and finite lifetime, checked against every bank choice.
    pub playback: SpritePlayback,
    /// Definition-owned normalized display color and opacity over the selected display lifetime.
    pub color: SpriteColor,
    /// Definition-owned position source sampled on this operation's fixed update.
    pub anchor: EffectAnchor,
    /// Definition-owned camera-plane offset in Bevy world units, positive Y upward.
    pub offset: Vec2,
    /// Definition-owned dimensionless X/Y multiplier sampled separately for each birth.
    pub scale: SpriteScale,
    /// Definition-owned quad-local Z phase and angular motion, applied after `orientation`.
    pub rotation: SpriteRotation,
    /// Definition-owned basis and Euler motion of the quad.
    pub orientation: SpriteOrientation,
    /// Definition-owned property track whose sample count matches the selected display lifetime.
    pub track: Option<Arc<SpriteTrack>>,
}

/// Selects radial displacement added to captured billboard placement.
#[derive(Clone, Debug)]
pub enum RadialSample {
    /// Adds a fixed distance along the camera-to-anchor ray.
    Offset {
        /// Definition-owned signed distance in Bevy world units; negative moves toward the camera.
        distance: f32,
    },
    /// Adds a fraction of the difference between authored depth and current anchor view depth.
    CameraDepth {
        /// Definition-owned nonnegative forward view depth in Bevy world units.
        depth: f32,
        /// Definition-owned dimensionless multiplier in `0..=1` for `(depth - anchor_view_depth)`.
        factor: f32,
    },
    /// Moves along the camera's forward axis by a distance times the forward share of the unit camera-to-anchor ray.
    ///
    /// The camera-plane position stays, so the projected point moves away from
    /// the view center as the anchor comes closer.
    Forward {
        /// Definition-owned signed distance in Bevy world units; negative moves toward the camera.
        distance: f32,
    },
    /// Moves along the camera's forward axis by a distance.
    ///
    /// Together with the track offset, this places the sprite at a camera-local
    /// offset from the anchor's view position.
    Depth {
        /// Definition-owned signed distance in Bevy world units; negative moves toward the camera.
        distance: f32,
    },
    /// Moves along the camera's forward axis until the sprite sits at an authored view depth.
    ///
    /// The camera-plane position of the anchor stays, so the projected point
    /// moves toward or away from the view center as the depth changes.
    ViewDepth {
        /// Definition-owned positive forward view depth in Bevy world units.
        depth: f32,
    },
    /// Scales the sprite's view-depth offset from its birth position along the camera's forward axis.
    ///
    /// A particle whose current position lies `d` world units deeper than its
    /// birth position along the camera's forward axis draws at `d * factor`.
    /// The sprite does not draw while its resulting view depth is not positive
    /// or reaches `far`.
    Stretch {
        /// Definition-owned finite dimensionless depth multiplier.
        factor: f32,
        /// Definition-owned positive view depth in Bevy world units at which the sprite stops drawing.
        far: f32,
    },
}

/// Supplies sprite properties at a fixed age.
#[derive(Clone, Debug)]
pub struct SpriteSample {
    /// Definition-owned additive displacement in the track plane in Bevy world units, positive Y upward before birth orientation.
    pub offset: Vec2,
    /// Definition-owned dimensionless X/Y multiplier of the birth scale.
    pub scale: Vec2,
    /// Definition-owned additive quad-local Z rotation in radians; phases can span multiple turns.
    pub roll: f32,
    /// Definition-owned additive radial displacement resolved against the rendered view.
    pub radial: RadialSample,
}

/// Retains finite sprite properties in 15 Hz display order.
#[derive(Clone, Debug)]
pub struct SpriteTrack {
    /// Definition-owned samples bounded to `1..=4096`, matching the sprite's display duration.
    pub samples: Arc<[SpriteSample]>,
    /// Definition-owned offset-path orientation sampled independently for each birth.
    pub orientation: SpriteAngle,
    /// Definition-owned plane that sample offsets lie in.
    pub plane: TrackPlane,
}

/// Selects the plane of a track's offset path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackPlane {
    /// Uses camera-local X and Y.
    Camera,
    /// Uses the horizontal direction perpendicular to the anchor-to-camera direction as X and world up as Y.
    ///
    /// The plane turns only with camera position around the anchor; camera pitch and roll do not tilt it.
    Upright,
}

impl SpriteRecipe {
    /// Supplies palette-zero camera-facing invocation placement with unit scale and zero offsets or roll.
    ///
    /// Definitions override the bank and selected birth properties. The default
    /// owns no property track; its bank index is zero until overridden.
    pub const DEFAULT: Self = Self {
        assets: SpriteChoice::Fixed(SpriteAssetId(0)),
        palettes: SpriteChoice::Fixed(0),
        playback: SpritePlayback::Bank,
        color: SpriteColor::Fixed { color: Vec4::ONE },
        anchor: EffectAnchor {
            source: AnchorSource::Invocation,
            ground: false,
            radial: AnchorRadial::Source,
        },
        offset: Vec2::ZERO,
        scale: SpriteScale::Fixed { scale: Vec2::ONE },
        rotation: SpriteRotation::DEFAULT,
        orientation: SpriteOrientation::Camera,
        track: None,
    };

    /// Checks birth properties and every authored sample before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=256).contains(&self.assets.values().len())
                && (1..=256).contains(&self.palettes.values().len()),
            "sprite birth requires 1..=256 asset and palette choices"
        );
        self.anchor.check()?;
        self.color.check()?;
        match &self.playback {
            SpritePlayback::Bank => {}
            SpritePlayback::Hold { frame, ticks } => {
                ensure!(
                    (1..=256).contains(&frame.values().len()),
                    "sprite hold requires 1..=256 frame choices"
                );
                ensure!(
                    (1..=4096).contains(ticks),
                    "sprite hold requires 1..=4096 ticks"
                );
            }
            SpritePlayback::Cycle { ticks } => ensure!(
                (1..=4096).contains(ticks),
                "sprite cycle requires 1..=4096 ticks"
            ),
        }
        match &self.scale {
            SpriteScale::Fixed { scale } | SpriteScale::RandomReflection { scale } => {
                ensure!(scale.is_finite(), "sprite birth scale is non-finite")
            }
            SpriteScale::UniformRange { min, max } => ensure!(
                min.is_finite() && max.is_finite() && min <= max,
                "sprite scale bounds are invalid"
            ),
            SpriteScale::StretchedRange { min, max, stretch } => ensure!(
                min.is_finite() && max.is_finite() && min <= max && stretch.is_finite(),
                "sprite stretched scale bounds are invalid"
            ),
        }
        ensure!(
            self.offset.is_finite() && self.rotation.speed.is_finite(),
            "sprite birth properties are non-finite"
        );
        self.rotation.phase.check()?;
        self.orientation.check()?;
        let Some(track) = &self.track else {
            return Ok(());
        };
        ensure!(
            !track.samples.is_empty() && track.samples.len() <= 4096,
            "sprite track requires 1..=4096 samples"
        );
        track.orientation.check()?;
        for sample in track.samples.iter() {
            ensure!(
                sample.offset.is_finite() && sample.scale.is_finite() && sample.roll.is_finite(),
                "sprite track properties are non-finite"
            );
            match &sample.radial {
                RadialSample::Offset { distance }
                | RadialSample::Forward { distance }
                | RadialSample::Depth { distance } => {
                    ensure!(distance.is_finite(), "sprite radial distance is non-finite")
                }
                RadialSample::CameraDepth { depth, factor } => ensure!(
                    depth.is_finite()
                        && *depth >= 0.0
                        && factor.is_finite()
                        && (0.0..=1.0).contains(factor),
                    "sprite camera-depth inputs are invalid"
                ),
                RadialSample::ViewDepth { depth } => ensure!(
                    depth.is_finite() && *depth > 0.0,
                    "sprite view depth is invalid"
                ),
                RadialSample::Stretch { factor, far } => ensure!(
                    factor.is_finite() && far.is_finite() && *far > 0.0,
                    "sprite depth stretch inputs are invalid"
                ),
            }
        }
        Ok(())
    }
}
