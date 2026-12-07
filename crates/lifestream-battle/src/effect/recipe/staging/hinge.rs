//! Defines finite actor staging around a moving hinge plane.
//!
//! Effect definitions select actors and a world-space frame. The staging adapter
//! captures actor poses at birth and evaluates the phase curves into fixed poses.
//! Position changes affect every selected actor or, with
//! [`StageReach::BehindPlane`], only actors behind the hinge plane; facing
//! follows the selected rotation rule for every selected actor. Each phase
//! adds a rise, model-point heights, a shift, actor-local turns and a scale and selects
//! its center point, shadow and yaw source; a live follow point can carry the
//! origin (see [`super::motion`]).
//!
//! # Pose evaluation
//!
//! For a phase age, with `c` the birth offset from the root to the phase's
//! [`StageCenter`] point and `q0` the birth facing:
//!
//! | Step | Value |
//! | --- | --- |
//! | Center path | `P = origin + frame * (pivot + R(a) * (start - pivot + slide_axis * s)) + frame * (Y * (rise + level) + shift) + follow`, where `start` moves toward the birth start by `home` |
//! | Facing | `Q = facing_rule(base) * Ry(yaw) * Rx(pitch) * Rz(roll)`; a parallel yaw source replaces `facing_rule(base) * Ry(yaw)` |
//! | Root | `P - Q * q0^-1 * c` |
//! | Scale | `birth_scale * scale` |

use super::{
    FollowPhase, StageCenter, StageCoincident, StageFollow, StageLevel, StageRelief,
    StageSelection, StageShadow, StageSpin, StageYaw,
};
use crate::effect::recipe::{EffectAnchor, ScalarCurve};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Selects the actor facing during staging.
#[derive(Clone, Copy, Debug)]
pub enum StageFacing {
    /// Applies hinge rotation to birth-facing rotation.
    Follow,
    /// Applies inverse hinge rotation to birth-facing rotation.
    Counter,
    /// Replaces every selected actor's rotation with a world rotation.
    Fixed(
        /// Definition-owned unit quaternion in Bevy world axes.
        Quat,
    ),
}

/// Selects the pose that hinge evaluation starts from.
#[derive(Clone, Copy, Debug)]
pub enum StageOrigin {
    /// Starts from each selected actor's birth placement and facing.
    Birth,
    /// Starts every selected actor at the sampled anchor, facing along the staging frame.
    ///
    /// The frame is the anchor orientation composed with [`StageRecipe::rotation`];
    /// an actor with identity facing looks along the frame's local +Z axis.
    Anchor,
    /// Starts every selected actor's center point at the sampled anchor and keeps its birth facing.
    Moved,
}

/// Selects the selected actors that receive the hinge position change.
#[derive(Clone, Copy, Debug)]
pub enum StageReach {
    /// Slides and rotates every selected actor about the pivot.
    All,
    /// Slides and rotates only actors behind the hinge plane; other actors keep their last position.
    ///
    /// An actor is behind the plane at a phase age when its start point minus
    /// the pivot, plus the slide displacement, projects negatively onto the
    /// slide axis. The test runs again at every age, so a slide can move an
    /// actor across the plane. An actor that leaves the reach stays at its last
    /// hinged position; an actor that was never reached stays at its start.
    BehindPlane,
}

/// Defines the hinge and its reach in the staging frame.
///
/// The position at slide `s` and angle `a` is `pivot + R(a) * (start - pivot + slide_axis * s)`
/// in frame-local axes, where `R(a)` turns about [`StageHinge::axis`].
#[derive(Clone, Debug)]
pub struct StageHinge {
    /// Definition-owned pivot in frame-local Bevy world units.
    pub pivot: Vec3,
    /// Definition-owned unit rotation axis in frame-local Bevy axes.
    pub axis: Vec3,
    /// Definition-owned unit slide direction and plane normal, perpendicular to the rotation axis.
    pub slide_axis: Vec3,
    /// Definition-owned rule applied to every selected actor's birth rotation.
    pub facing: StageFacing,
    /// Definition-owned rule that selects the actors whose position changes.
    pub reach: StageReach,
}

impl StageHinge {
    /// Supplies an X-axis hinge at the frame-local origin with slide along negative Z, following actor facing and reaching every actor.
    pub const DEFAULT: Self = Self {
        pivot: Vec3::ZERO,
        axis: Vec3::X,
        slide_axis: Vec3::NEG_Z,
        facing: StageFacing::Follow,
        reach: StageReach::All,
    };
}

/// Supplies hinge, rise, height, turn, scale, follow and shadow rules for a finite staging phase.
#[derive(Clone, Debug)]
pub struct StagePhase {
    /// Definition-owned phase duration in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned hinge angle in radians, evaluated from phase-local age.
    pub angle: ScalarCurve,
    /// Definition-owned slide distance in Bevy world units, evaluated from phase-local age.
    pub slide: ScalarCurve,
    /// Definition-owned offset along the frame's local +Y axis in Bevy world units, added after the hinge.
    pub rise: ScalarCurve,
    /// Definition-owned actor-dependent height added to the rise.
    pub level: StageLevel,
    /// Definition-owned displacement of the carried point in frame-local Bevy world units, added after the hinge and the rise.
    ///
    /// Behaviors that compute an actor's path per tick give each tick its
    /// own one-tick phase with the tick's displacement.
    pub shift: Vec3,
    /// Definition-owned weight in `0..=1` that moves the origin's start toward the birth start, evaluated from phase-local age.
    ///
    /// Birth origins start at the birth start already, so the weight has no effect for them.
    pub home: ScalarCurve,
    /// Definition-owned yaw source.
    pub yaw: StageYaw,
    /// Definition-owned actor point that the path carries and the turns keep in place.
    pub center: StageCenter,
    /// Definition-owned actor-local turns applied after the facing rule.
    pub spin: StageSpin,
    /// Definition-owned multiplier of the birth scale, evaluated from phase-local age; must stay positive.
    pub scale: ScalarCurve,
    /// Definition-owned use of the live follow offset.
    pub follow: FollowPhase,
    /// Definition-owned ground shadow rule during the phase.
    pub shadow: StageShadow,
    /// Definition-owned hard cut: the phase's first pose shows at once.
    ///
    /// Presentation does not interpolate from the preceding tick's pose, so a
    /// jump between phases does not sweep the actor through the space between.
    pub cut: bool,
}

impl StagePhase {
    /// Supplies a one-tick phase that keeps the start pose, birth scale, follow offset and shadow.
    pub const HOLD: Self = Self {
        ticks: 1,
        angle: ScalarCurve::ZERO,
        slide: ScalarCurve::ZERO,
        rise: ScalarCurve::ZERO,
        level: StageLevel::NONE,
        shift: Vec3::ZERO,
        home: ScalarCurve::ZERO,
        yaw: StageYaw::Facing,
        center: StageCenter::Root,
        spin: StageSpin::NONE,
        scale: ScalarCurve {
            start: 1.0,
            linear: 0.0,
            quadratic: 0.0,
        },
        follow: FollowPhase::Hold,
        shadow: StageShadow::Follow,
        cut: false,
    };
}

/// Requests effect-owned actor poses derived from captured birth placement.
#[derive(Clone, Debug)]
pub struct StageRecipe {
    /// Definition-owned actor selection captured when the operation executes.
    pub selection: StageSelection,
    /// Definition-owned expansion to enemies with exactly matching birth-world X/Z positions.
    pub coincident: StageCoincident,
    /// Definition-owned origin sampled at birth in Bevy world units.
    pub anchor: EffectAnchor,
    /// Definition-owned start pose: birth placement or the sampled anchor.
    pub origin: StageOrigin,
    /// Definition-owned unit rotation from staging-local axes to anchor axes.
    pub rotation: Quat,
    /// Definition-owned rotation pivot, slide direction and facing policy.
    pub hinge: StageHinge,
    /// Definition-owned live point that carries the origin; its birth position replaces the anchor position.
    pub follow: StageFollow,
    /// Definition-owned phases in execution order, totaling `1..=4096` ticks.
    pub phases: Cow<'static, [StagePhase]>,
}

impl StageRecipe {
    /// Checks frame axes, finite curves and the total staging lifetime.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        self.anchor.check()?;
        if let StageSelection::Actors(slots) = &self.selection {
            ensure!(
                !slots.is_empty() && slots.len() <= 4096,
                "actor staging slot count is invalid"
            );
        }
        ensure!(
            self.rotation.is_finite() && (self.rotation.length_squared() - 1.0).abs() < 0.001,
            "actor staging rotation is not a unit quaternion"
        );
        ensure!(
            self.hinge.pivot.is_finite()
                && self.hinge.axis.is_finite()
                && self.hinge.slide_axis.is_finite()
                && (self.hinge.axis.length_squared() - 1.0).abs() < 0.001
                && (self.hinge.slide_axis.length_squared() - 1.0).abs() < 0.001
                && self.hinge.axis.dot(self.hinge.slide_axis).abs() < 0.001,
            "actor staging hinge axes are invalid"
        );
        if let StageFacing::Fixed(rotation) = &self.hinge.facing {
            ensure!(
                rotation.is_finite() && (rotation.length_squared() - 1.0).abs() < 0.001,
                "actor staging facing is not a unit quaternion"
            );
        }
        ensure!(
            !self.phases.is_empty() && self.phases.len() <= 4096,
            "actor staging phase count is invalid"
        );
        let mut ticks = 0_usize;
        for phase in self.phases.iter() {
            ensure!(
                (1..=4096).contains(&phase.ticks),
                "actor staging phase duration is invalid"
            );
            for curve in [
                &phase.angle,
                &phase.slide,
                &phase.rise,
                &phase.spin.pitch,
                &phase.spin.yaw,
                &phase.spin.roll,
                &phase.scale,
                &phase.home,
                &phase.level.center,
                &phase.level.top,
                &phase.level.bottom,
                &phase.level.placement,
            ] {
                ensure!(
                    curve.start.is_finite()
                        && curve.linear.is_finite()
                        && curve.quadratic.is_finite(),
                    "actor staging curve is non-finite"
                );
            }
            ensure!(phase.shift.is_finite(), "actor staging shift is non-finite");
            if let Some(StageRelief::Rings { spacing, rings, .. }) = &phase.level.relief {
                ensure!(
                    *spacing > 0 && *rings >= 2,
                    "actor staging relief rings are invalid"
                );
            }
            if let StageCenter::Attachment(selector) = &phase.center {
                ensure!(*selector < 16, "actor staging center selector is invalid");
            }
            ensure!(
                matches!(phase.yaw, StageYaw::Facing)
                    || (matches!(phase.center, StageCenter::Root)
                        && !matches!(self.follow, StageFollow::Off)),
                "parallel staging yaw requires a root center and a followed actor"
            );
            ticks += usize::from(phase.ticks);
        }
        match &self.follow {
            StageFollow::Off => {}
            StageFollow::Point(anchor) => anchor.check()?,
            StageFollow::Blend { from, to, weight } => {
                from.check()?;
                to.check()?;
                ensure!(
                    (0.0..=1.0).contains(weight),
                    "actor staging follow weight is invalid"
                );
            }
        }
        ensure!(ticks <= 4096, "actor staging exceeds 4096 ticks");
        Ok(())
    }
}
