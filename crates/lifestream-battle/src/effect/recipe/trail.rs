//! Defines finite histories of moving edges and camera-facing centerlines.
//!
//! Scripts select position sources, emission duration and a bounded history.
//! The trail controller records world positions after actor publication. Render
//! presentation interpolates the history's head and tail and builds its geometry.

use super::EffectAnchor;
use crate::effect::asset::blend::EffectBlend;
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Selects the world positions recorded by a trail on each fixed update.
#[derive(Clone, Debug)]
pub enum TrailSource {
    /// Records the two edges of a moving ribbon.
    Edges {
        /// Definition-owned left position source, followed throughout emission.
        left: EffectAnchor,
        /// Definition-owned right position source, followed throughout emission.
        right: EffectAnchor,
    },
    /// Records a centerline expanded toward the current camera at render time.
    Center {
        /// Definition-owned center position source, followed throughout emission.
        anchor: EffectAnchor,
        /// Definition-owned positive ribbon width in Bevy world units.
        width: f32,
    },
    /// Records a horizontal radial span that points from a fixed center toward a moving source.
    ///
    /// Subdivisions follow the arc around the center. Older sections move outward
    /// along their own direction on every fixed update.
    Radial {
        /// Definition-owned center captured at trail birth.
        center: EffectAnchor,
        /// Definition-owned source whose horizontal direction from the center orients each section.
        toward: EffectAnchor,
        /// Definition-owned inner and outer radii in Bevy world units, inner at most outer.
        radii: Vec2,
        /// Definition-owned world-Y offset from the center in Bevy units, positive upward.
        height: f32,
        /// Definition-owned nonnegative inner and outer outward movement per battle frame, in Bevy world units.
        growth: Vec2,
    },
}

/// Defines width and color progression from the oldest section to the head.
#[derive(Clone, Debug)]
pub struct TrailProfile {
    /// Definition-owned nonnegative tail and head width multipliers, dimensionless.
    pub width: Vec2,
    /// Definition-owned normalized RGBA at the history's oldest section.
    pub tail: Vec4,
    /// Definition-owned normalized RGBA at the history's newest section.
    pub head: Vec4,
}

/// Starts a finite trail that drains its history after emission stops.
#[derive(Clone, Debug)]
pub struct TrailRecipe {
    /// Definition-owned sources resolved at birth; saved anchors remain fixed.
    pub source: TrailSource,
    /// Definition-owned emission duration in battle frames, in `2..=4096`.
    pub ticks: u16,
    /// Definition-owned visible history length in battle frames, in `2..=64`.
    pub history: u16,
    /// Definition-owned linear sections per fixed interval, in `1..=8`.
    pub subdivision: u8,
    /// Definition-owned width multipliers and normalized display colors.
    pub profile: TrailProfile,
    /// Definition-owned blend of the original element.
    pub blend: EffectBlend,
    /// Definition-owned depth policy applied throughout the trail's lifetime.
    pub depth: ModelDepth,
}

impl TrailRecipe {
    /// Defines a trail with one section per fixed interval, a tapered transparent tail,
    /// additive blending and automatic depth.
    pub const fn new(ticks: u16, history: u16, source: TrailSource) -> Self {
        Self {
            source,
            ticks,
            history,
            subdivision: 1,
            profile: TrailProfile {
                width: Vec2::new(0.0, 1.0),
                tail: Vec4::new(1.0, 1.0, 1.0, 0.0),
                head: Vec4::ONE,
            },
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }
    }

    /// Checks finite geometry inputs and bounds the controller's time and storage.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (2..=4096).contains(&self.ticks)
                && (2..=64).contains(&self.history)
                && (1..=8).contains(&self.subdivision),
            "effect trail duration, history or subdivision is invalid"
        );
        for anchor in self.anchors() {
            anchor.check()?;
        }
        if let TrailSource::Center { width, .. } = &self.source {
            ensure!(
                width.is_finite() && *width > 0.0,
                "effect trail width is invalid"
            );
        }
        if let TrailSource::Radial {
            radii,
            height,
            growth,
            ..
        } = &self.source
        {
            ensure!(
                radii.is_finite()
                    && radii.x >= 0.0
                    && radii.x <= radii.y
                    && height.is_finite()
                    && growth.is_finite()
                    && growth.cmpge(Vec2::ZERO).all(),
                "effect radial trail geometry is invalid"
            );
        }
        ensure!(
            self.profile.width.is_finite() && self.profile.width.cmpge(Vec2::ZERO).all(),
            "effect trail width profile is invalid"
        );
        for color in [&self.profile.tail, &self.profile.head] {
            ensure!(
                color.is_finite() && color.cmpge(Vec4::ZERO).all() && color.cmple(Vec4::ONE).all(),
                "effect trail color is invalid"
            );
        }
        Ok(())
    }

    /// Visits the position sources required throughout trail emission.
    pub(super) fn anchors(&self) -> impl Iterator<Item = &EffectAnchor> {
        let anchors = match &self.source {
            TrailSource::Edges { left, right } => [Some(left), Some(right)],
            TrailSource::Center { anchor, .. } => [Some(anchor), None],
            TrailSource::Radial { center, toward, .. } => [Some(center), Some(toward)],
        };
        anchors.into_iter().flatten()
    }
}
