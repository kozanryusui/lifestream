//! Defines finite sprite particle births and world-space motion inputs.
//!
//! Effect authors select sprite assets, burst size, position and velocity distributions and
//! acceleration. Operation start checks numeric inputs and expanded work.
//! Runtime samples distributions from invocation-owned visual randomness at birth.
//! Mesh distributions read asset-local source vertices; optional facing derives
//! a world up direction from birth displacement for camera-dependent presentation.

mod facing;

/// Supplies particle sprite tilt definitions.
pub use facing::ParticleFacing;

mod check;

use super::{ContinuityKey, EffectAnchor, FieldSlot, MeshAssetId, SpriteRecipe};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::{f32::consts::PI, sync::Arc};

/// Maximum particle births accepted in an authored burst.
pub(super) const MAX_BURST_PARTICLES: u16 = 256;

/// Selects a vector in the coordinate space and units declared by its recipe field.
#[derive(Clone, Debug)]
pub enum VectorSpread {
    /// Rotates a sampled axis magnitude around fixed X, Y and Z axes in that order.
    TiltedAxis {
        /// Definition-owned unit direction in the recipe field's Bevy world coordinate space.
        axis: Dir3,
        /// Definition-owned nonnegative lower and upper magnitudes in the recipe field's units.
        magnitude: Vec2,
        /// Definition-owned XYZ angular half-widths in radians, each between zero and half a turn.
        spread: Vec3,
    },
    /// Samples a horizontal ring whose radius changes with the enclosing emitter's body index.
    HorizontalRing {
        /// Definition-owned initial nonnegative radius in the recipe field's units.
        radius: f32,
        /// Definition-owned signed radius change per emitter body in the recipe field's units.
        ///
        /// The radius must stay finite and nonnegative at every birth. Roots use index zero.
        step: f32,
        /// Definition-owned world Y value in the recipe field's units, positive upward.
        height: f32,
    },
    /// Uses the authored vector without random draws.
    Fixed {
        /// Definition-owned finite vector in the recipe field's space and units.
        value: Vec3,
    },
    /// Samples each world axis independently from its authored interval.
    BoxRange {
        /// Definition-owned finite lower bounds in the recipe field's space and units.
        min: Vec3,
        /// Definition-owned finite upper bounds in the recipe field's units, component-wise at least `min`.
        max: Vec3,
    },
}

impl VectorSpread {
    /// Checks finite bounds and angular ranges before effect publication.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        match self {
            Self::TiltedAxis {
                magnitude, spread, ..
            } => ensure!(
                magnitude.is_finite()
                    && magnitude.x >= 0.0
                    && magnitude.x <= magnitude.y
                    && spread.is_finite()
                    && spread.cmpge(Vec3::ZERO).all()
                    && spread.cmple(Vec3::splat(PI)).all(),
                "effect vector tilted-axis parameters are invalid"
            ),
            Self::HorizontalRing {
                radius,
                step,
                height,
            } => ensure!(
                radius.is_finite() && *radius >= 0.0 && step.is_finite() && height.is_finite(),
                "effect vector ring parameters are invalid"
            ),
            Self::Fixed { value } => ensure!(value.is_finite(), "effect vector is non-finite"),
            Self::BoxRange { min, max } => ensure!(
                min.is_finite() && max.is_finite() && min.cmple(*max).all(),
                "effect vector bounds are invalid"
            ),
        }
        Ok(())
    }
}

/// Defines a finite burst whose particles use their sprite display lifetime.
///
/// [`super::SpritePlayback`] can supply a held or cycling frame lifetime.
#[derive(Clone, Debug)]
pub struct ParticleRecipe {
    /// Definition-owned sprite assets and placement sampled independently at each birth.
    pub sprite: SpriteRecipe,
    /// Definition-owned birth count in `0..=256`; zero consumes no visual draws.
    pub count: u16,
    /// Definition-owned anchor-axis birth positions and velocities, unaffected by sprite scale.
    pub distribution: ParticleDistribution,
    /// Definition-owned finite anchor-axis acceleration in Bevy world units per second squared.
    pub acceleration: Vec3,
    /// Definition-owned nonnegative world-XYZ velocity multipliers per battle frame, applied after position integration.
    pub velocity_scale: Vec3,
    /// Definition-owned contact behavior applied after each fixed motion step.
    pub response: ParticleResponse,
    /// Definition-owned field slot resolved at birth; absence applies only local motion inputs.
    pub field: Option<FieldSlot>,
    /// Definition-owned ordering of acceleration, displacement and velocity scaling.
    pub integrator: ParticleIntegrator,
    /// Definition-owned RGB fade duration after the upward-to-downward turn, in battle frames.
    ///
    /// Values are in `1..=4096`. Sprite display lifetime caps particles that never turn.
    /// Nonascending births begin fading on their first motion update.
    pub apex_fade: Option<u16>,
    /// Definition-owned birth orientation; absence uses the camera-facing sprite basis.
    pub facing: Option<ParticleFacing>,
    /// Definition-owned positive world length in Bevy units that truncates each
    /// world-axis birth velocity component per battle frame toward zero.
    ///
    /// The original's whole-unit velocity words use `0.01` (one native unit per
    /// frame). Absence keeps the sampled velocity.
    pub velocity_step: Option<f32>,
    /// Definition-owned link to the previous frame's draw of the same object; absence starts at rest.
    pub continuity: Option<ContinuityKey>,
}

impl ParticleRecipe {
    /// Supplies a stationary white particle with analytic motion and a bank-owned lifetime.
    pub const DEFAULT: Self = Self {
        sprite: SpriteRecipe::DEFAULT,
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        acceleration: Vec3::ZERO,
        velocity_scale: Vec3::ONE,
        response: ParticleResponse::Free,
        field: None,
        integrator: ParticleIntegrator::Analytic,
        apex_fade: None,
        facing: None,
        velocity_step: None,
        continuity: None,
    };
}

/// Selects the order of a particle's 15 Hz motion update.
#[derive(Clone, Debug)]
pub enum ParticleIntegrator {
    /// Integrates position analytically, then scales velocity and applies acceleration.
    Analytic,
    /// Applies acceleration to velocity, displaces position, then scales velocity.
    ForceFirst,
    /// Displaces position before applying acceleration and velocity scaling.
    PositionFirst,
    /// Follows authored displacements and ignores velocity, acceleration and fields.
    ///
    /// Sequence frame `n` places the particle at its birth position plus
    /// `path[n] - path[0]`, in Bevy world units. The path must cover every frame
    /// of the sprite's display lifetime; contact response still applies.
    Path(
        /// Definition-owned world-space positions in 15 Hz display order, 1..=4096 entries.
        Arc<[Vec3]>,
    ),
    /// Follows authored displacements in the sprite anchor's axes.
    ///
    /// Birth turns the path by the anchor's orientation (a captured frame's
    /// rotation, identity for other anchors) and then follows it as
    /// [`ParticleIntegrator::Path`] does. Point pools reject it.
    AnchorPath(
        /// Definition-owned anchor-axis positions in Bevy units and 15 Hz display order, 1..=4096 entries.
        Arc<[Vec3]>,
    ),
}

/// Selects particle birth geometry and launch velocity.
#[derive(Clone, Debug)]
pub enum ParticleDistribution {
    /// Samples mesh source vertices and independent launch velocities.
    MeshVertices {
        /// Definition-owned mesh identity resolved from the effect's asset bindings.
        asset: MeshAssetId,
        /// Definition-owned translation in mesh-local Bevy units before anchor rotation.
        offset: Vec3,
        /// Definition-owned nonnegative XYZ random half-widths in mesh-local Bevy units.
        jitter: Vec3,
        /// Definition-owned initial velocity in anchor axes, in Bevy units per second.
        velocity: VectorSpread,
    },
    /// Samples world displacement and velocity independently.
    Independent {
        /// Definition-owned displacement from the sampled anchor in Bevy world units.
        position: VectorSpread,
        /// Definition-owned initial velocity in Bevy world units per second.
        velocity: VectorSpread,
    },
    /// Samples a cylinder and launches each particle along its sampled radial direction.
    Radial(
        /// Definition-owned radial geometry and velocity intervals.
        RadialBurst,
    ),
    /// Launches each particle from its birth anchor along the line from another anchor.
    Line(
        /// Definition-owned source anchor, speed rule and direction spread.
        LineLaunch,
    ),
}

/// Launches a particle along the line from a source anchor through its birth position.
///
/// The particle starts at its sprite anchor without displacement. The unit
/// direction runs from `from` toward the birth position in world axes and
/// turns by sampled angles around fixed X, Y and Z axes in that order.
#[derive(Clone, Debug)]
pub struct LineLaunch {
    /// Definition-owned source sampled at each birth.
    pub from: EffectAnchor,
    /// Definition-owned speed rule along the direction.
    pub speed: LineSpeed,
    /// Definition-owned XYZ angular half-widths in radians, each between zero and half a turn.
    pub spread: Vec3,
}

/// Selects the launch speed of a [`LineLaunch`].
#[derive(Clone, Copy, Debug)]
pub enum LineSpeed {
    /// Uses a fixed speed in Bevy world units per second; a negative speed moves toward the source.
    ///
    /// The birth position must differ from the source.
    Fixed(
        /// Definition-owned finite speed.
        f32,
    ),
    /// Uses a fraction of the source-to-birth distance per second; a negative fraction moves toward the source.
    Distance(
        /// Definition-owned finite fraction per second.
        f32,
    ),
}

/// Defines a horizontal cylinder whose position and launch velocity use the same angle.
#[derive(Clone, Debug)]
pub struct RadialBurst {
    /// Definition-owned nonnegative lower and upper radii in Bevy world units, before actor extent.
    pub radius: Vec2,
    /// Definition-owned lower and upper world-Y offsets in Bevy units, positive upward.
    pub height: Vec2,
    /// Definition-owned nonnegative fraction of the anchor actor's scaled extent added to radius.
    ///
    /// A positive fraction requires actor point metadata on the anchor, including saved captures.
    pub extent: f32,
    /// Definition-owned ordered horizontal velocities in world units per second; negative values converge toward the anchor.
    pub speed: Vec2,
    /// Definition-owned lower and upper world-Y velocities in Bevy units per second.
    pub vertical: Vec2,
}

/// Selects contact response in the motion controller's coordinate space.
#[derive(Clone, Copy, Debug)]
pub enum ParticleResponse {
    /// Integrates motion without a contact plane.
    Free,
    /// Clamps position to the plane and reflects downward vertical velocity.
    Plane {
        /// Definition-owned finite Y-plane height in world units, positive upward.
        ///
        /// Sprite motion uses world axes. Ballistic mesh clips use anchor axes
        /// and measure height relative to their birth anchor.
        height: f32,
        /// Definition-owned vertical speed fraction retained after contact, in 0..=1.
        ///
        /// Zero stops vertical descent; one reflects it without loss. Horizontal motion continues.
        restitution: f32,
    },
    /// Retires the particle on the frame whose motion takes it below the plane.
    ///
    /// The retired particle does not draw that frame. Sprite particles only;
    /// ballistic mesh clips reject it.
    Retire {
        /// Definition-owned finite world-Y plane height in Bevy world units, positive upward.
        height: f32,
    },
}
