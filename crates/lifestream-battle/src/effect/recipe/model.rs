//! Defines named model births and invocation-local point sources.
//!
//! Static definitions select an asset, stream, placement, finite lifetime,
//! per-tick poses and shading, hidden age windows and closing fade.
//! The auxiliary actor pipeline owns skeleton playback and point publication.

use super::{AnchorRadial, AnchorSource, EffectAnchor, MotionPath};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::{borrow::Cow, ops::Range};

/// Identifies a named model package in an effect's asset declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModelAssetId(
    /// Definition-owned package identity resolved before invocation.
    pub usize,
);

/// Identifies an auxiliary instance within its invocation's recipient branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModelSlot(
    /// Definition-owned identity replaced by a later birth using the same slot.
    pub usize,
);

/// Defines a named model's placement and finite actor stream playback.
#[derive(Clone, Debug)]
pub struct ModelRecipe {
    /// Definition-owned named package identity, bound before invocation.
    pub asset: ModelAssetId,
    /// Definition-owned destination for subsequent model-point anchors.
    pub slot: ModelSlot,
    /// Definition-owned auxiliary stream selector, in the package's eight-slot table.
    ///
    /// A package without an actor program ignores it and plays its initial
    /// body motion once.
    pub stream: u8,
    /// Definition-owned maximum eligible battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned world origin sampled when the model is created.
    pub anchor: EffectAnchor,
    /// Definition-owned anchor-axis offset and rotation, with model-axis scale applied at birth.
    pub transform: Transform,
    /// Definition-owned birth-captured path whose final pose holds through lifetime expiry.
    pub motion: Option<MotionPath>,
    /// Definition-owned rotation change from a path tick onward; absence keeps the birth rotation.
    ///
    /// The turn requires `motion` and must start within the path duration.
    pub turn: Option<ModelTurn>,
    /// Definition-owned disappear-fade duration in battle frames, ending with the lifetime.
    ///
    /// The fade starts `vanish` updates before expiry and suppresses the mesh on
    /// its last update. Zero keeps the model visible until expiry.
    pub vanish: u8,
    /// Definition-owned anchor-axis poses indexed by model age in battle frames.
    ///
    /// Each pose replaces `transform` at its age and the final pose holds until
    /// expiry. Empty keeps `transform`. A non-empty list excludes `motion`, and
    /// its count is in `1..=ticks`.
    pub poses: Cow<'static, [Transform]>,
    /// Definition-owned shading indexed by model age in battle frames.
    ///
    /// Each sample replaces stream and closing-fade shading at its age and the
    /// final sample holds until expiry, except while the closing fade of
    /// `vanish` runs. Empty leaves shading to the stream and `vanish`. The
    /// count is in `1..=ticks`.
    pub shades: Cow<'static, [ModelShade]>,
    /// Definition-owned model-age windows that hide the whole body or selected polygon groups.
    ///
    /// Hidden groups keep their pose, so model points continue to publish.
    /// Windows compose by union; an age outside every window shows every group.
    pub hidden: Cow<'static, [ModelHide]>,
    /// Definition-owned model-age windows, start inclusive and end exclusive, that hold the motion frame.
    ///
    /// The motion does not advance on these ages; the pose and placement still change.
    pub frozen: Cow<'static, [Range<u16>]>,
    /// Definition-owned choice to place `poses` in camera axes at the camera position on every battle frame.
    ///
    /// Pose translations are camera-local offsets in Bevy world units: X right,
    /// Y up and negative Z forward. The model follows the fixed camera view of
    /// the preceding battle frame, so model points publish in world space. The
    /// anchor is ignored. A camera view requires `poses` and excludes `motion`.
    pub view: bool,
}

/// Hides polygon groups of a model over a window of model ages.
#[derive(Clone, Debug)]
pub struct ModelHide {
    /// Definition-owned model ages in battle frames, start inclusive and end exclusive, within `0..=ticks`.
    pub ages: Range<u16>,
    /// Definition-owned groups hidden over the window.
    pub groups: ModelGroups,
}

/// Selects the polygon groups of a model.
#[derive(Clone, Debug)]
pub enum ModelGroups {
    /// Selects every body polygon group.
    All,
    /// Selects textured polygon groups by their zero-based ordinal among the textured groups.
    ///
    /// Ordinals count textured groups in ascending part order and then group
    /// order within each part. Untextured groups do not take an ordinal.
    /// Ordinals beyond the package's textured groups select nothing.
    Textured(
        /// Definition-owned textured-group ordinals.
        &'static [usize],
    ),
}

/// Defines a model's color mix and blend for a model age.
#[derive(Clone, Debug)]
pub struct ModelShade {
    /// Definition-owned normalized target RGB and mix weight, each in `0..=1`.
    ///
    /// Presentation mixes source vertex RGB toward the target by the weight before
    /// texture modulation. Black at weight `1 - a` scales the source RGB by `a`.
    pub tint: Vec4,
    /// Draws the body additively when set, so the scene behind shows through.
    pub additive: bool,
}

impl ModelRecipe {
    /// Supplies stream zero, identity placement and a one-tick model lifetime.
    pub const DEFAULT: Self = Self {
        asset: ModelAssetId(0),
        slot: ModelSlot(0),
        stream: 0,
        ticks: 1,
        anchor: EffectAnchor {
            source: AnchorSource::Invocation,
            ground: false,
            radial: AnchorRadial::Source,
        },
        transform: Transform::IDENTITY,
        motion: None,
        turn: None,
        vanish: 0,
        poses: Cow::Borrowed(&[]),
        shades: Cow::Borrowed(&[]),
        hidden: Cow::Borrowed(&[]),
        frozen: Cow::Borrowed(&[]),
        view: false,
    };

    /// Checks lifetime, world placement, unit rotations, poses, shading and hidden windows before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.ticks),
            "effect model lifetime is invalid"
        );
        ensure!(
            u16::from(self.vanish) < self.ticks,
            "effect model fade exceeds its lifetime"
        );
        ensure!(
            self.stream < 8,
            "effect model stream exceeds its eight-slot table"
        );
        ensure!(
            self.transform.translation.is_finite()
                && self.transform.scale.is_finite()
                && self.transform.rotation.is_finite()
                && (self.transform.rotation.length_squared() - 1.0).abs() < 0.001,
            "effect model transform is invalid"
        );
        self.anchor.check()?;
        let duration = match &self.motion {
            Some(path) => path.check()?,
            None => 0,
        };
        ensure!(
            duration <= usize::from(self.ticks),
            "effect model path exceeds its lifetime"
        );
        ensure!(
            self.poses.len() <= usize::from(self.ticks)
                && (self.poses.is_empty() || self.motion.is_none())
                && self.poses.iter().all(|pose| {
                    pose.translation.is_finite()
                        && pose.scale.is_finite()
                        && pose.rotation.is_finite()
                        && (pose.rotation.length_squared() - 1.0).abs() < 0.001
                }),
            "effect model poses are invalid"
        );
        ensure!(
            self.shades.len() <= usize::from(self.ticks)
                && self.shades.iter().all(|shade| {
                    shade.tint.is_finite()
                        && shade.tint.cmpge(Vec4::ZERO).all()
                        && shade.tint.cmple(Vec4::ONE).all()
                }),
            "effect model shading is invalid"
        );
        ensure!(
            self.hidden
                .iter()
                .all(|hide| hide.ages.start < hide.ages.end && hide.ages.end <= self.ticks),
            "effect model hidden window is invalid"
        );
        ensure!(
            self.frozen
                .iter()
                .all(|ages| ages.start < ages.end && ages.end <= self.ticks),
            "effect model frozen window is invalid"
        );
        ensure!(
            !self.view || (!self.poses.is_empty() && self.motion.is_none()),
            "effect model camera view requires poses"
        );
        if let Some(turn) = &self.turn {
            ensure!(
                usize::from(turn.tick) < duration,
                "effect model turn starts outside its path"
            );
            ensure!(
                turn.rotation.is_finite() && (turn.rotation.length_squared() - 1.0).abs() < 0.001,
                "effect model turn rotation is invalid"
            );
        }
        Ok(())
    }
}

/// Defines a rotation that a model path applies from a fixed tick onward.
#[derive(Clone, Debug)]
pub struct ModelTurn {
    /// Definition-owned path tick in battle frames at which the turn first shows.
    pub tick: u16,
    /// Definition-owned unit quaternion in Bevy world axes, applied before the birth rotation.
    pub rotation: Quat,
}
