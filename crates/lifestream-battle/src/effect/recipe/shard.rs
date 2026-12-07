//! Defines shard pools: an actor's posed joint meshes split into faces that a definition moves.
//!
//! A shard pool poses each face of a jointed geometry asset with an actor's
//! model points: once when the operation binds ([`ShardPose::Birth`]) or
//! again before every draw ([`ShardPose::Live`]). A [`ShardPath`] then
//! changes the faces in native integer units before each battle frame's draw.
//! The pool draws every face on each of its battle frames, so faces that a
//! path collapses to a point stay degenerate instead of retiring.

use super::TextureAssetId;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::fmt::Debug;

/// Identifies jointed geometry in an effect's asset declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct JointAssetId(
    /// Definition-owned jointed geometry identity resolved before invocation.
    pub usize,
);

/// Holds a face of a shard pool in native battle coordinates (Y down).
#[derive(Clone, Debug)]
pub struct Shard {
    /// Pool-owned centroid in native battle units.
    pub centroid: IVec3,
    /// Pool-owned corners relative to [`Shard::centroid`] in native units, in source corner order.
    ///
    /// Triangles use the first three corners; the fourth stays zero.
    pub corners: [IVec3; 4],
    /// Pool-owned Q12 weight toward [`ShardRecipe::mix`]; zero keeps the source colors and
    /// `0x1000` or more draws the mix color.
    pub mix: i32,
    /// Path-owned values, zero at birth.
    pub values: [i32; 2],
}

/// Selects when a shard pool poses its faces with the actor's model points.
#[derive(Clone, Copy, Debug)]
pub enum ShardPose {
    /// Poses the faces once at binding; the path owns them afterward.
    Birth,
    /// Poses the faces again before each draw, so they follow the actor's skeleton.
    ///
    /// Each draw resets the centroids and corners from the actor's latest
    /// published model points before the path update; [`Shard::mix`] and
    /// [`Shard::values`] keep their path-owned values. The pool retires when
    /// the actor or its published points disappear.
    Live,
}

/// Moves the faces of a shard pool on each battle frame.
///
/// Faces arrive in joint order; within a joint in the order textured
/// triangles, textured quads, colored triangles, colored quads.
pub trait ShardPath: Debug + Send + Sync {
    /// Initializes the faces once after the snapshot and before the first update.
    fn start(&self, shards: &mut [Shard], random: &mut SmallRng) -> Result<()>;

    /// Changes the faces before draw `age` and returns that draw's native root offset.
    ///
    /// Draw zero is the binding frame. Paused battle frames repeat the last
    /// draw without an update.
    fn update(&self, shards: &mut [Shard], age: u16) -> Result<IVec3>;
}

/// Starts a shard pool from an actor's posed joint meshes.
#[derive(Clone, Debug)]
pub struct ShardRecipe {
    /// Definition-owned jointed geometry; joint `j` follows model point `j + 1`.
    ///
    /// Joints past the actor's model points take no part.
    pub geometry: JointAssetId,
    /// Definition-owned image of the textured faces; required when the geometry has textured faces.
    pub texture: Option<TextureAssetId>,
    /// Definition-owned original actor index whose model points pose the joints:
    /// party slots 0..=2, enemy formation slots `4 + slot`.
    pub actor: u16,
    /// Definition-owned draw count in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned choice to pose the faces once or before every draw.
    pub pose: ShardPose,
    /// Definition-owned normalized RGB that [`Shard::mix`] mixes toward, in `0..=1`.
    ///
    /// The mix applies to the packet colors: texture modulation doubles the
    /// mixed color of textured faces, as for unmixed faces.
    pub mix: Vec3,
    /// Definition-owned per-frame face motion.
    pub path: &'static dyn ShardPath,
}

impl ShardRecipe {
    /// Checks the draw count and the mix color.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.ticks),
            "shard pool draw count is invalid"
        );
        ensure!(
            self.mix.is_finite()
                && self.mix.cmpge(Vec3::ZERO).all()
                && self.mix.cmple(Vec3::ONE).all(),
            "shard pool mix color is invalid"
        );
        ensure!(self.actor <= 9, "shard pool actor index is invalid");
        Ok(())
    }
}
