//! Defines trails whose quads a definition builder rebuilds on every battle frame.
//!
//! A [`QuadTrailRecipe`] names the anchors that the controller samples once per
//! battle frame and a [`QuadTrailBuilder`] that turns the sample history into
//! quads. The builder owns every shape rule: the visible window, the section
//! geometry, per-vertex colors and texel coordinates. The controller owns the
//! samples, the clock, the mesh and the material. Geometry changes once per
//! battle frame and does not interpolate between frames.
//!
//! # Quad layout
//!
//! A [`TrailQuad`] lists its corners in the order `v0, v1, v2, v3` and draws the
//! triangles `(v0, v1, v2)` and `(v1, v3, v2)`. [`TrailQuad::strip`] connects two
//! sections of equal vertex count; consecutive sections form ribbons, tubes or
//! multi-edge sheets.

use super::{EffectAnchor, TextureAssetId};
use crate::color;
use crate::effect::asset::blend::EffectBlend;
use lifestream_fixed::Q12;
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::{fmt::Debug, sync::Arc};

/// Maximum anchors that a quad trail samples on each battle frame.
const MAX_ANCHORS: usize = 8;

/// Maximum quads that a builder can return for a battle frame.
pub const MAX_TRAIL_QUADS: usize = 4096;

/// Stores a sampled anchor pose in Bevy world space.
#[derive(Clone, Debug)]
pub struct TrailPoint {
    /// Controller-sampled position in Bevy world units.
    pub position: Vec3,
    /// Controller-sampled rotation in Bevy world axes.
    ///
    /// Actor and model points supply their live rotation; captured frames
    /// supply their birth rotation; other anchors supply the identity.
    pub rotation: Quat,
}

/// Supplies a builder with the trail's clock and its sample history.
pub struct QuadTrailFrame<'a> {
    /// Controller-owned trail age in battle frames, zero on the birth frame.
    pub age: u16,
    /// Controller-owned samples in recording order.
    ///
    /// Entry `i` holds the anchor poses of trail age `i`, in recipe anchor order.
    /// Sampling stops after [`QuadTrailRecipe::samples`] entries.
    pub samples: &'a [Vec<TrailPoint>],
    /// Camera-owned fixed-clock camera pose in Bevy world units, local -Z forward.
    ///
    /// Absent on the birth frame and without a scene camera; builders that
    /// reject quads behind the camera then keep every quad.
    pub view: Option<Transform>,
}

/// Stores a quad corner's position, color and texel coordinate.
#[derive(Clone, Debug)]
pub struct TrailVertex {
    /// Builder-owned position in Bevy world units.
    pub position: Vec3,
    /// Builder-owned normalized display RGBA, each lane in `0..=1`.
    ///
    /// Textured trails multiply the texel by this color.
    pub color: Vec4,
    /// Builder-owned texel coordinate in pixels of the trail texture; untextured trails ignore it.
    pub texel: Vec2,
}

impl TrailVertex {
    /// Builds an untextured vertex from a raw RGB byte triple with full alpha.
    pub fn raw(position: Vec3, rgb: [u8; 3]) -> Self {
        Self {
            position,
            color: color::flat_rgb(IVec3::new(
                i32::from(rgb[0]),
                i32::from(rgb[1]),
                i32::from(rgb[2]),
            ))
            .extend(1.0),
            texel: Vec2::ZERO,
        }
    }
}

/// Stores the four corners of a drawn quad.
#[derive(Clone, Debug)]
pub struct TrailQuad(
    /// Builder-owned corners `v0, v1, v2, v3`.
    pub [TrailVertex; 4],
);

impl TrailQuad {
    /// Appends the quads between two sections of equal vertex count.
    ///
    /// Quad `j` uses `to[j], to[j + 1], from[j], from[j + 1]`. A closed strip
    /// also connects the last vertex to the first, which draws a tube.
    pub fn strip(
        from: &[TrailVertex],
        to: &[TrailVertex],
        closed: bool,
        quads: &mut Vec<TrailQuad>,
    ) {
        let count = from.len().min(to.len());
        let edges = if closed && count > 2 {
            count
        } else {
            count.saturating_sub(1)
        };
        for edge in 0..edges {
            let next = (edge + 1) % count;
            quads.push(TrailQuad([
                to[edge].clone(),
                to[next].clone(),
                from[edge].clone(),
                from[next].clone(),
            ]));
        }
    }
}

/// Builds the quads of a quad trail for a battle frame.
///
/// Definitions implement this trait for the original's trail rules. The
/// controller calls [`QuadTrailBuilder::build`] on the birth frame and after
/// each unpaused battle frame's sample. Implementations must be deterministic:
/// the result depends only on the builder's birth state and the frame.
pub trait QuadTrailBuilder: Debug + Send + Sync {
    /// Appends the quads drawn on `frame.age` and reports whether the trail continues.
    ///
    /// Returning `false` removes the trail after this frame; its quads do not draw.
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool>;
}

/// Starts a trail whose quads a definition builder rebuilds on every battle frame.
#[derive(Clone, Debug)]
pub struct QuadTrailRecipe {
    /// Definition-owned anchors sampled in this order, with `1..=8` entries.
    ///
    /// Live actor, model and visual sources follow their source; fixed captures keep their birth sample.
    pub anchors: Vec<EffectAnchor>,
    /// Definition-owned number of battle frames that record samples, in `1..=frames`.
    pub samples: u16,
    /// Definition-owned maximum lifetime in battle frames, in `1..=4096`.
    pub frames: u16,
    /// Definition-owned standalone texture; absence draws untextured quads.
    pub texture: Option<TextureAssetId>,
    /// Definition-owned blend of the original element.
    pub blend: EffectBlend,
    /// Definition-owned depth policy applied throughout the trail's lifetime.
    pub depth: ModelDepth,
    /// Definition-owned shape rules, cloned with the recipe.
    pub builder: Arc<dyn QuadTrailBuilder>,
}

impl QuadTrailRecipe {
    /// Defines an additive untextured trail with automatic depth.
    pub fn new(
        anchors: Vec<EffectAnchor>,
        samples: u16,
        frames: u16,
        builder: Arc<dyn QuadTrailBuilder>,
    ) -> Self {
        Self {
            anchors,
            samples,
            frames,
            texture: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            builder,
        }
    }

    /// Checks anchor count, anchor inputs and lifetime bounds.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=MAX_ANCHORS).contains(&self.anchors.len()),
            "effect quad trail requires 1..={MAX_ANCHORS} anchors"
        );
        ensure!(
            (1..=4096).contains(&self.frames) && (1..=self.frames).contains(&self.samples),
            "effect quad trail lifetime or sample count is invalid"
        );
        for anchor in &self.anchors {
            anchor.check()?;
        }
        Ok(())
    }
}

/// Returns the fraction `min(trunc(0x1000 / count) * index, 0x1000) / 0x1000` of a stepped ramp.
///
/// Original trails step colors along a window of `count` intervals this way.
/// A zero `count` returns zero.
pub fn ramp_step(index: usize, count: usize) -> f32 {
    let Some(step) = 4096_usize.checked_div(count) else {
        return 0.0;
    };
    Q12(((step.saturating_mul(index)).min(4096)) as i32).to_f32()
}

/// Mixes two raw RGB byte triples by `fraction` and rounds each lane.
///
/// `fraction` zero returns `from`; one returns `to`.
pub fn mix_raw(from: [u8; 3], to: [u8; 3], fraction: f32) -> [u8; 3] {
    let fraction = fraction.clamp(0.0, 1.0);
    let lane = |from: u8, to: u8| {
        (f32::from(from) * (1.0 - fraction) + f32::from(to) * fraction)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        lane(from[0], to[0]),
        lane(from[1], to[1]),
        lane(from[2], to[2]),
    ]
}
