//! Defines the actor-local motion that staging adds to the hinge path.
//!
//! Each phase can turn and scale the staged actors about their own axes, add
//! heights that depend on each actor's model points, select the actor point
//! that the path carries, the shadow rule and the yaw source, and use the live
//! follow offset. The recipe selects the follow point and the coincident-actor
//! rule. Runtime staging evaluates these values; definitions own them.
//!
//! | Item | Scope | Values |
//! | --- | --- | --- |
//! | [`StageSpin`] | Phase | Pitch, yaw and roll curves in radians |
//! | [`StageCenter`] | Phase | Root or an attachment point |
//! | [`StageLevel`] | Phase | Weights of the center, highest, lowest and placement heights |
//! | [`StageShadow`] | Phase | Shadow below the pose, hidden, or below the path |
//! | [`StageYaw`] | Phase | Facing, parallel motion or latched parallel yaw |
//! | [`FollowPhase`] | Phase | Hold, track or release the follow offset |
//! | [`StageFollow`] | Recipe | Live point or blend of two live points |
//! | [`StageCoincident`] | Recipe | Coincident enemy expansion |
//!
//! # Coordinate space
//!
//! Turns use Bevy actor-local axes and compose as `facing * Ry(yaw) * Rx(pitch) * Rz(roll)`.
//! Native actor rotation words compose as `Ry(yaw) * Rx(pitch) * Rz(roll)` at
//! `0x1000` per turn; the native-to-Bevy axis change `(x, -y, -z)` keeps pitch and
//! negates yaw and roll.

use crate::effect::recipe::{EffectAnchor, ScalarCurve};

/// Supplies actor-local turn curves for a staging phase.
#[derive(Clone, Debug)]
pub struct StageSpin {
    /// Definition-owned turn about the actor's local X axis in radians, evaluated from phase-local age.
    pub pitch: ScalarCurve,
    /// Definition-owned turn about the actor's local Y axis in radians, evaluated from phase-local age.
    pub yaw: ScalarCurve,
    /// Definition-owned turn about the actor's local Z axis in radians, evaluated from phase-local age.
    pub roll: ScalarCurve,
}

impl StageSpin {
    /// Supplies zero turns about every axis.
    pub const NONE: Self = Self {
        pitch: ScalarCurve::ZERO,
        yaw: ScalarCurve::ZERO,
        roll: ScalarCurve::ZERO,
    };
}

/// Selects the actor point that the hinge path carries.
///
/// The path moves the selected point; the actor root follows so that the point
/// keeps its birth offset after the actor turns. Turns therefore happen about
/// this point.
#[derive(Clone, Copy, Debug)]
pub enum StageCenter {
    /// Carries the actor placement root.
    Root,
    /// Carries the point named by an actor attachment selector, sampled at birth.
    Attachment(
        /// Definition-owned zero-based selector index in `0..16`; zero selects the first attachment.
        usize,
    ),
}

/// Samples a height profile at each actor's horizontal distance from the staging anchor.
///
/// The distance `d` is the actor's native horizontal birth distance from the
/// sampled anchor, truncated to whole units; `a` is the phase age. Native Y
/// points down, so the phase adds `-height * 0.01` Bevy world units to its
/// rise.
#[derive(Clone, Debug)]
pub enum StageRelief {
    /// Blends the heights of rings at a fixed spacing.
    ///
    /// The actor reads rings `k = d / spacing` and `k + 1` and blends them by
    /// `f = (d % spacing) * 0x1000 / spacing`:
    /// `(h(a, k) * (0x1000 - f) + h(a, k + 1) * f) >> 12`. Distances past the
    /// last ring read the last ring.
    Rings {
        /// Definition-owned positive native distance between rings.
        spacing: i32,
        /// Definition-owned ring count, at least 2.
        rings: usize,
        /// Definition-owned native ring height at a phase age and ring, negative upward.
        height: fn(u16, usize) -> i32,
    },
    /// Takes the native height, negative upward, that a definition function returns for `(a, d)`.
    ///
    /// Use it for profiles whose ring spacing or sampling changes with age.
    Distance(fn(u16, i32) -> i32),
}

/// Weights actor-dependent heights that a phase adds to its rise.
///
/// Heights are birth measurements of each actor's published model points
/// relative to its placement, in Bevy world units. The phase adds
/// `center * c + top * t + bottom * b + placement * p`, where `c` is the phase
/// center's height above the root, `t` the highest and `b` the lowest model
/// point's height and `p` the birth placement's height above world zero. The
/// weights are dimensionless curves of the phase-local age. An optional relief
/// adds a ring height sampled at the actor's distance from the anchor.
#[derive(Clone, Debug)]
pub struct StageLevel {
    /// Definition-owned weight of the center point's height above the root.
    pub center: ScalarCurve,
    /// Definition-owned weight of the highest model point's height.
    pub top: ScalarCurve,
    /// Definition-owned weight of the lowest model point's height.
    pub bottom: ScalarCurve,
    /// Definition-owned weight of the birth placement's height above world zero.
    pub placement: ScalarCurve,
    /// Definition-owned ring height profile; absence adds no relief height.
    pub relief: Option<StageRelief>,
}

impl StageLevel {
    /// Adds no height.
    pub const NONE: Self = Self {
        center: ScalarCurve::ZERO,
        top: ScalarCurve::ZERO,
        bottom: ScalarCurve::ZERO,
        placement: ScalarCurve::ZERO,
        relief: None,
    };

    /// Lowers the center point to the root's height.
    pub const ROOT: Self = Self {
        center: ScalarCurve {
            start: -1.0,
            linear: 0.0,
            quadratic: 0.0,
        },
        ..Self::NONE
    };

    /// Raises the root by the highest model point's height, which grounds that point after a half turn.
    pub const TOP: Self = Self {
        top: ScalarCurve {
            start: 1.0,
            linear: 0.0,
            quadratic: 0.0,
        },
        ..Self::NONE
    };
}

/// Selects the yaw source of a phase.
#[derive(Clone, Copy, Debug)]
pub enum StageYaw {
    /// Uses the facing rule and the phase's yaw turn.
    Facing,
    /// Replaces the yaw with the followed actor's parallel Limit motion angle on every fixed update.
    ///
    /// The followed actor's selected Limit body record `n` pairs with the
    /// one-joint record `n + 8` of its bank. The root Z angle of that record's
    /// current frame, in whole degrees, becomes the native yaw in `0x1000` units
    /// per turn without conversion. Pitch and roll turns still apply;
    /// the phase must carry the root.
    Parallel,
    /// Starts from the latest parallel yaw and adds the phase's yaw turn.
    Latched,
}

/// Selects the ground shadow of a staged actor.
#[derive(Clone, Copy, Debug)]
pub enum StageShadow {
    /// Projects the staged pose onto the ground.
    Follow,
    /// Hides the ground shadow while the track is active.
    Hidden,
    /// Hides the ground shadow and the selection pointer while the track is active.
    ///
    /// Target carries that take hold of an actor (display bits `0x11` in the
    /// original) use it; the pointer stays hidden while the actor's command
    /// window or Manipulate list is open.
    HiddenWithPointer,
    /// Projects the staged pose onto a plane at the staged root's height.
    ///
    /// The shadow keeps the package shadow shape and offset, as [`Self::Follow`]
    /// does, but lies at the root's world height plus the stage shadow height,
    /// as the effect shadow that the original draws under an actor standing on
    /// a raised or sunken effect surface.
    Surface,
    /// Places the shadow below the staged root before center compensation.
    ///
    /// The shadow lies at world height zero (native Y zero), as the effect
    /// shadow that the original draws below a flying actor. It keeps world axes
    /// and scales with the staged scale; actor turns and the package's forward
    /// shadow offset do not move it.
    Path,
}

/// Selects how coincident enemies join a staging selection.
#[derive(Clone, Copy, Debug)]
pub enum StageCoincident {
    /// Stages only the selected actors.
    Exclude,
    /// Adds enemies at a selected enemy's birth X/Z; each one stages from its own birth pose.
    Own,
    /// Adds enemies at a selected enemy's birth X/Z; each one receives the poses of the enemy it matched.
    Seed,
}

/// Selects a live actor point that carries the staging origin.
#[derive(Clone, Debug)]
pub enum StageFollow {
    /// Keeps the origin sampled at birth.
    Off,
    /// Carries the origin with a live actor point.
    Point(
        /// Definition-owned anchor that must sample an actor or model point.
        EffectAnchor,
    ),
    /// Carries the origin with a point between two live actor points.
    Blend {
        /// Definition-owned anchor that must sample an actor or model point.
        from: EffectAnchor,
        /// Definition-owned anchor that must sample an actor or model point.
        to: EffectAnchor,
        /// Definition-owned weight of `to` in `0..=1`.
        weight: f32,
    },
}

/// Selects how a phase uses the live follow offset.
///
/// The offset is the followed point's displacement from its birth position.
/// Tracks start with a zero offset.
#[derive(Clone, Copy, Debug)]
pub enum FollowPhase {
    /// Keeps the latest offset.
    Hold,
    /// Samples the followed point on every fixed update of the phase.
    Track,
    /// Moves the latest offset linearly to zero by the phase's last tick.
    Release,
}
