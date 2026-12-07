//! Defines pools of untextured line segments with per-endpoint color.
//!
//! Behaviors compute the segments at birth and start them as a single
//! operation. The line controller ages the pool on the battle frame clock;
//! render presentation interpolates the endpoints and draws each segment at a
//! constant width in logical viewport pixels.
//!
//! # Endpoint spaces
//!
//! | [`LineSpace`] | Endpoint position |
//! | --- | --- |
//! | [`LineSpace::Anchor`] | Offset in Bevy world units from the anchor, in the anchor's axes. |
//! | [`LineSpace::Facing`] | Offset in Bevy world units from the anchor, in the rendered camera's axes: X right, Y up, Z toward the camera. |
//! | [`LineSpace::Span`] | Y is the fraction from `from` to `to`; X is Bevy world units along the camera-plane axis perpendicular to the span; Z is ignored. |
//!
//! # Segment paths
//!
//! | [`LinePath`] | Motion |
//! | --- | --- |
//! | [`LinePath::Samples`] | Follows behavior-computed endpoint pairs, one per battle frame. |
//! | [`LinePath::Seek`] | Moves toward the pool's followed anchor; the direction is recomputed on every battle frame. |

use super::EffectAnchor;
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Maximum segments in a line operation.
const MAX_LINE_SEGMENTS: usize = 2048;

/// Line width of the original renderer in logical viewport pixels.
///
/// The original rasterizes lines one window pixel wide at the 640 x 480
/// window, which is half a pixel of the 320 x 240 logical viewport.
pub(crate) const PIXEL_LINE_WIDTH: f32 = 0.5;

/// Selects the space of a line operation's endpoints.
#[derive(Clone, Debug)]
pub enum LineSpace {
    /// Offsets endpoints from an anchor.
    ///
    /// Offsets use a captured frame's axes for frame anchors and world axes
    /// for other anchors.
    Anchor {
        /// Definition-owned origin, sampled at birth.
        anchor: EffectAnchor,
        /// Definition-owned choice to resample live actor or model points on every battle frame.
        ///
        /// Fixed captures, frames and the invocation position keep their birth sample.
        /// [`LinePath::Seek`] segments require a followed anchor.
        follow: bool,
    },
    /// Offsets endpoints from an anchor in the rendered camera's axes.
    ///
    /// The segments lie in the camera plane through the anchor on every render.
    /// Seeking segments require [`LineSpace::Anchor`].
    Facing {
        /// Definition-owned origin, sampled at birth.
        anchor: EffectAnchor,
        /// Definition-owned choice to resample live actor or model points on every battle frame.
        follow: bool,
    },
    /// Places endpoints along a span between two anchors sampled at birth.
    ///
    /// The cross-span axis lies in the camera plane on each render, so the
    /// span keeps its screen-parallel width at any camera angle.
    Span {
        /// Definition-owned span start at endpoint Y zero.
        from: EffectAnchor,
        /// Definition-owned span end at endpoint Y one.
        to: EffectAnchor,
    },
}

/// Selects the blend equation of a line operation.
#[derive(Clone, Copy, Debug)]
pub enum LineBlend {
    /// Adds the endpoint colors to the target.
    Additive,
    /// Replaces the target with the endpoint colors.
    Opaque,
}

/// Supplies an endpoint position and color for a battle frame.
#[derive(Clone, Debug)]
pub struct LineVertex {
    /// Behavior-owned position in the operation's [`LineSpace`] units.
    pub position: Vec3,
    /// Behavior-owned normalized RGB, each lane in `0..=1`; raw packet bytes divide by 255.
    pub color: Vec3,
}

/// Supplies a seeking segment's length, travel and colors for a battle frame.
#[derive(Clone, Debug)]
pub struct LineStep {
    /// Behavior-owned signed length in Bevy world units from the head away from the target.
    ///
    /// Negative lengths point the tail toward the target.
    pub length: f32,
    /// Behavior-owned distance in Bevy world units that the head moves toward the target after the draw.
    pub speed: f32,
    /// Behavior-owned normalized head and tail RGB, each lane in `0..=1`.
    pub colors: [Vec3; 2],
}

/// Defines a segment that moves toward the pool's followed anchor.
#[derive(Clone, Debug)]
pub struct LineSeek {
    /// Behavior-owned head offset in Bevy world units from the anchor at the segment's first draw.
    ///
    /// The head keeps its world position between moves.
    pub start: Vec3,
    /// Behavior-owned steps for each drawn battle frame, with 1..=4096 entries.
    pub steps: Arc<[LineStep]>,
    /// Behavior-owned head distance in Bevy world units below which the segment retires after a draw.
    ///
    /// The segment also retires when the distance grows between draws.
    pub stop: f32,
}

/// Selects a segment's endpoint motion.
#[derive(Clone, Debug)]
pub enum LinePath {
    /// Draws behavior-computed endpoint pairs, with 1..=4096 entries, one per battle frame.
    Samples(Arc<[[LineVertex; 2]]>),
    /// Moves toward the followed anchor on each battle frame.
    Seek(LineSeek),
}

impl LinePath {
    /// Returns the maximum number of battle frames that the path draws.
    pub(crate) fn frames(&self) -> usize {
        match self {
            Self::Samples(frames) => frames.len(),
            Self::Seek(seek) => seek.steps.len(),
        }
    }
}

/// Defines a segment's delayed birth and its endpoint motion.
#[derive(Clone, Debug)]
pub struct LineSegment {
    /// Behavior-owned battle frames after the operation's birth before the first draw, in `0..=4096`.
    pub delay: u16,
    /// Behavior-owned endpoint motion.
    pub path: LinePath,
}

/// Starts a finite pool of line segments.
#[derive(Clone, Debug)]
pub struct LineRecipe {
    /// Definition-owned endpoint space.
    pub space: LineSpace,
    /// Behavior-owned segments, with 1..=2048 entries.
    pub segments: Arc<[LineSegment]>,
    /// Definition-owned width in logical viewport pixels, in `0.25..=16`.
    ///
    /// Rendering keeps at least one physical pixel. Segments with coincident
    /// endpoints draw as square points of this width.
    pub width: f32,
    /// Definition-owned blend equation applied throughout the pool's lifetime.
    pub blend: LineBlend,
    /// Definition-owned depth policy applied throughout the pool's lifetime.
    pub depth: ModelDepth,
}

impl LineRecipe {
    /// Defines additive pixel-width lines from an anchor that keeps its birth sample.
    pub fn new(anchor: EffectAnchor, segments: Arc<[LineSegment]>) -> Self {
        Self {
            space: LineSpace::Anchor {
                anchor,
                follow: false,
            },
            segments,
            width: PIXEL_LINE_WIDTH,
            blend: LineBlend::Additive,
            depth: ModelDepth::Automatic,
        }
    }

    /// Returns the battle frames from birth until the last segment retires at the latest.
    pub(crate) fn ticks(&self) -> u16 {
        self.segments
            .iter()
            .map(|segment| {
                segment
                    .delay
                    .saturating_add(u16::try_from(segment.path.frames()).unwrap_or(u16::MAX))
            })
            .max()
            .unwrap_or(0)
    }

    /// Checks bounds, finite samples, color ranges and seek requirements.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=MAX_LINE_SEGMENTS).contains(&self.segments.len()),
            "effect line pool requires 1..={MAX_LINE_SEGMENTS} segments"
        );
        ensure!(
            self.width.is_finite() && (0.25..=16.0).contains(&self.width),
            "effect line width is invalid"
        );
        let follow = match &self.space {
            LineSpace::Anchor { anchor, follow } => {
                anchor.check()?;
                *follow
            }
            LineSpace::Facing { anchor, .. } => {
                anchor.check()?;
                false
            }
            LineSpace::Span { from, to } => {
                from.check()?;
                to.check()?;
                false
            }
        };
        let color = |color: &Vec3| {
            color.is_finite() && color.cmpge(Vec3::ZERO).all() && color.cmple(Vec3::ONE).all()
        };
        for segment in self.segments.iter() {
            ensure!(
                segment.delay <= 4096 && (1..=4096).contains(&segment.path.frames()),
                "effect line segment timing is invalid"
            );
            match &segment.path {
                LinePath::Samples(frames) => {
                    for vertex in frames.iter().flatten() {
                        ensure!(
                            vertex.position.is_finite() && color(&vertex.color),
                            "effect line vertex is invalid"
                        );
                    }
                }
                LinePath::Seek(seek) => {
                    ensure!(follow, "effect seeking line requires a followed anchor");
                    ensure!(
                        seek.start.is_finite() && seek.stop.is_finite() && seek.stop >= 0.0,
                        "effect seeking line start is invalid"
                    );
                    for step in seek.steps.iter() {
                        ensure!(
                            step.length.is_finite()
                                && step.speed.is_finite()
                                && step.colors.iter().all(color),
                            "effect seeking line step is invalid"
                        );
                    }
                }
            }
        }
        Ok(())
    }
}
