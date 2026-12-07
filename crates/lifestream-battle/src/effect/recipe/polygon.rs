//! Defines pools of untextured triangles and quads with per-vertex color.
//!
//! Behaviors compute each polygon's corners for every battle frame at birth
//! and start a pool as a single operation. The polygon controller ages the pool
//! on the battle frame clock; render presentation interpolates the corners and
//! writes Gouraud-shaded geometry. Flat polygons give every corner the same
//! color.
//!
//! # Corner placement
//!
//! A corner is a point in the pool's [`PolygonSpace`] plus a screen offset in
//! logical viewport pixels that applies after projection, at the point's view
//! depth. The offset lets a corner sit beside a projected point and keep that
//! point's depth. [`PolygonRecipe::distance`] can then move every corner along
//! its view ray to a fixed view distance, which keeps the screen shape and
//! changes only the depth test.
//!
//! | [`PolygonSpace`] | Corner point |
//! | --- | --- |
//! | [`PolygonSpace::Anchor`] | Offset in Bevy world units from the anchor, in the anchor's axes. |
//! | [`PolygonSpace::Facing`] | Offset in Bevy world units from the anchor, in the rendered camera's axes: X right, Y up, Z toward the camera. |
//! | [`PolygonSpace::View`] | Camera-local point in Bevy world units of the rendered camera: X right, Y up, Z toward the camera. |
//!
//! # Corner order
//!
//! Triangles use corners `0, 1, 2`. Quads use strip order: triangles
//! `0, 1, 2` and `1, 3, 2`, so corners 0 and 3 lie diagonally opposite.

use super::EffectAnchor;
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Maximum polygons in a polygon operation.
const MAX_POLYGONS: usize = 2048;

/// Selects the space of a polygon operation's corner points.
#[derive(Clone, Debug)]
pub enum PolygonSpace {
    /// Offsets corner points from an anchor.
    ///
    /// Offsets use a captured frame's axes for frame anchors and world axes
    /// for other anchors.
    Anchor {
        /// Definition-owned origin, sampled at birth.
        anchor: EffectAnchor,
        /// Definition-owned choice to resample live actor or model points on every battle frame.
        ///
        /// Fixed captures, frames and the invocation position keep their birth sample.
        follow: bool,
    },
    /// Offsets corner points from an anchor in the rendered camera's axes.
    ///
    /// The polygons face the camera at the anchor's view depth on every render.
    Facing {
        /// Definition-owned origin, sampled at birth.
        anchor: EffectAnchor,
        /// Definition-owned choice to resample live actor or model points on every battle frame.
        follow: bool,
    },
    /// Places corner points in the rendered camera's local space on every render.
    ///
    /// The polygons keep their screen positions while the camera moves, which
    /// suits screen-coordinate packets: a point on the view axis plus screen
    /// offsets from the viewport center places a corner at a logical pixel.
    View,
}

/// Selects the blend equation of a polygon operation.
#[derive(Clone, Copy, Debug)]
pub enum PolygonBlend {
    /// Adds the corner colors to the target.
    Additive,
    /// Replaces the target with the corner colors.
    Opaque,
}

/// Supplies a corner position and color for a battle frame.
#[derive(Clone, Debug)]
pub struct PolygonVertex {
    /// Behavior-owned point in the operation's [`PolygonSpace`] units.
    pub position: Vec3,
    /// Behavior-owned screen offset in logical viewport pixels, X right and Y down.
    ///
    /// The offset applies after projection at the point's view depth, so the
    /// corner keeps the depth of `position`.
    pub offset: Vec2,
    /// Behavior-owned normalized RGB, each lane in `0..=1`; raw packet bytes divide by 255.
    pub color: Vec3,
}

/// Supplies a polygon's corners for a battle frame.
#[derive(Clone, Debug)]
pub enum PolygonShape {
    /// Draws a triangle from corners `0, 1, 2`.
    Triangle([PolygonVertex; 3]),
    /// Draws a quad in strip order from triangles `0, 1, 2` and `1, 3, 2`.
    Quad([PolygonVertex; 4]),
}

impl PolygonShape {
    /// Returns the corners in submission order.
    pub(crate) fn corners(&self) -> &[PolygonVertex] {
        match self {
            Self::Triangle(corners) => corners,
            Self::Quad(corners) => corners,
        }
    }
}

/// Defines a polygon's delayed birth and its corners for each drawn battle frame.
#[derive(Clone, Debug)]
pub struct Polygon {
    /// Behavior-owned battle frames after the operation's birth before the first draw, in `0..=4096`.
    pub delay: u16,
    /// Behavior-owned shapes, with 1..=4096 entries, one per drawn battle frame.
    ///
    /// Consecutive frames interpolate when they have the same shape kind.
    pub frames: Arc<[PolygonShape]>,
}

/// Starts a finite pool of untextured polygons.
#[derive(Clone, Debug)]
pub struct PolygonRecipe {
    /// Definition-owned corner space.
    pub space: PolygonSpace,
    /// Behavior-owned polygons, with 1..=2048 entries.
    pub polygons: Arc<[Polygon]>,
    /// Definition-owned blend equation applied throughout the pool's lifetime.
    pub blend: PolygonBlend,
    /// Definition-owned depth policy applied throughout the pool's lifetime.
    pub depth: ModelDepth,
    /// Definition-owned view distance in Bevy world units, in `0.01..=1000`, for every corner.
    ///
    /// Corners move along their view rays after screen offsets apply, so the
    /// screen shape stays the same. Absent distances keep each corner's own depth.
    pub distance: Option<f32>,
}

impl PolygonRecipe {
    /// Defines additive polygons from an anchor that keeps its birth sample.
    pub fn new(anchor: EffectAnchor, polygons: Arc<[Polygon]>) -> Self {
        Self {
            space: PolygonSpace::Anchor {
                anchor,
                follow: false,
            },
            polygons,
            blend: PolygonBlend::Additive,
            depth: ModelDepth::Automatic,
            distance: None,
        }
    }

    /// Returns the battle frames from birth until the last polygon retires.
    pub(crate) fn ticks(&self) -> u16 {
        self.polygons
            .iter()
            .map(|polygon| {
                polygon
                    .delay
                    .saturating_add(u16::try_from(polygon.frames.len()).unwrap_or(u16::MAX))
            })
            .max()
            .unwrap_or(0)
    }

    /// Checks bounds, finite corners and color ranges.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=MAX_POLYGONS).contains(&self.polygons.len()),
            "effect polygon pool requires 1..={MAX_POLYGONS} polygons"
        );
        if let PolygonSpace::Anchor { anchor, .. } | PolygonSpace::Facing { anchor, .. } =
            &self.space
        {
            anchor.check()?;
        }
        ensure!(
            self.distance
                .is_none_or(|distance| distance.is_finite() && (0.01..=1000.0).contains(&distance)),
            "effect polygon distance is invalid"
        );
        for polygon in self.polygons.iter() {
            ensure!(
                polygon.delay <= 4096 && (1..=4096).contains(&polygon.frames.len()),
                "effect polygon timing is invalid"
            );
            for vertex in polygon.frames.iter().flat_map(PolygonShape::corners) {
                ensure!(
                    vertex.position.is_finite()
                        && vertex.offset.is_finite()
                        && vertex.color.is_finite()
                        && vertex.color.cmpge(Vec3::ZERO).all()
                        && vertex.color.cmple(Vec3::ONE).all(),
                    "effect polygon corner is invalid"
                );
            }
        }
        Ok(())
    }
}
