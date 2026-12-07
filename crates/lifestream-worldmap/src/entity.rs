//! Defines physical records consumed by world simulation and script calls.
//!
//! The engine owns positions and heading. The VM owns logical identity and script
//! contexts. Render interpolation requires separate snapshots and never edits these.

use crate::{
    angle,
    model::{animation::ModelAnimation, WorldModel},
    terrain::TerrainHit,
};
use lifestream_fixed::Angle;

use bevy::prelude::*;
use lifestream_vm_world::entity::EntityRef;
use std::f32::consts::TAU;

/// Facing snap threshold in radians, derived from four native heading units.
const TURN_SNAP_THRESHOLD: f32 = Angle::radians_from_units(4.0);

/// Holds physical state for a logical world entity.
#[derive(Debug, Clone, Default)]
pub struct WorldPhysicalEntity {
    /// Current X/Y/Z position in world units, owned by simulation.
    pub position: Vec3,
    /// Previous simulation position in world units, retained for movement queries.
    pub previous_position: Vec3,
    /// Facing yaw in radians, normalized to 0..TAU by simulation.
    pub heading: f32,
    /// Movement yaw in radians, independent of display facing.
    pub(crate) movement_heading: f32,
    /// Previous display yaw in radians, retained for interpolation.
    pub(crate) previous_heading: f32,
    /// Model pitch, yaw offset, and roll in radians, outside collision.
    pub(crate) display_angles: Vec3,
    /// Previous display angles in radians for render interpolation.
    pub(crate) previous_display_angles: Vec3,
    /// Requested yaw in radians, independent of camera yaw.
    pub(crate) target_heading: f32,
    /// Logical world model; absence represents a physical context without a model.
    pub model: Option<WorldModel>,
    /// Whether this actor bypasses grounded entity-footprint checks.
    pub(crate) airborne: bool,
    /// Whether presentation is hidden; collision and animation remain authoritative.
    ///
    /// A hidden actor also keeps its previous saved placement slot at module exit.
    pub hidden: bool,
    /// Last resolved floor and terrain metadata, retained until terrain resolution.
    pub terrain: Option<TerrainHit>,
    /// Contact identity retained until the next collision query or actor removal.
    pub(crate) contact: Option<EntityRef>,
    /// Clip intent and phase advanced independently of model visibility.
    pub(crate) animation: ModelAnimation,
    /// Phase of the rear propeller that the original Highwind model draws as a
    /// separate model; it advances one pose per tick only while the Highwind moves.
    pub(crate) propeller: ModelAnimation,
    /// Corrected ground offset in world Y units, excluding floor height.
    pub(crate) ground_offset: f32,
    /// Ridden model 19's shallow-water sink in world Y units, owned by terrain resolution.
    pub(crate) chocobo_sink: f32,
    /// Input destination retained when immediate entity collision rolls position back.
    /// Terrain resolution consumes this value so slide candidates still see intent.
    pub(crate) pending_position: Option<Vec3>,
    /// Script displacement magnitude in world units per movement step.
    pub speed: f32,
    /// Signed presentation offset in world Y units, independent of terrain height.
    pub(crate) render_offset: f32,
    /// Signed decrease of presentation offset in world units per scripted step.
    pub(crate) offset_step: f32,
    /// Signed increase of world height in world units per scripted step.
    pub(crate) altitude_step: f32,
    /// Whether attachment retains this actor outside active collision and rendering.
    pub retained: bool,
}

impl WorldPhysicalEntity {
    /// Advances display facing once after this actor's script turn at 30 Hz.
    pub fn turn(&mut self) {
        let delta = angle::delta(self.heading, self.target_heading);
        self.heading = if delta.abs() < TURN_SNAP_THRESHOLD {
            self.target_heading
        } else {
            (self.heading + delta / 4.0).rem_euclid(TAU)
        };
    }
}
