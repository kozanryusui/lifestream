//! Owns actor home placement and applies immediate facing and position requests.
//!
//! Scene construction establishes home coordinates and base facing. Fixed
//! execution snapshots placement before requests change its current pose.
//! Presentation interpolates those samples; home changes remain authoritative
//! until another request or actor teardown.

use crate::{
    action::target::TargetRelations, actor::ModelPoints, catalog::BATTLE_SCALE,
    presentation::TransformSamples,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{ecs::query::QueryData, prelude::*};
use lifestream_formats::{battle::ActorMovement, BattleLayout};
use std::f32::consts::PI;

pub(crate) mod cover;
pub(crate) mod link;
pub(super) mod target;

/// Lists the placement components that movement and presentation instructions read and change.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct PlacementData {
    /// Actor entity.
    pub(crate) entity: Entity,
    /// Side rules for formation facing and weapon motion tracks.
    pub(crate) role: &'static ActorRole,
    /// Formation home placement.
    pub(crate) home: &'static mut ActorHome,
    /// Approach heading for target movement and reactions.
    pub(crate) facing: &'static mut ApproachFacing,
    /// Fixed transform samples of the actor root.
    pub(crate) samples: &'static mut TransformSamples,
    /// Relations that targeting reads; absent for actors without them.
    pub(crate) relations: Option<&'static TargetRelations>,
}

/// Supplies the model-selected distance for approach and radial visual placement.
///
/// Model construction converts the package distance to Bevy battle world units.
/// The distance stays authoritative until model replacement or actor teardown.
#[derive(Component, Clone, Copy)]
pub(crate) struct ActorExtent {
    /// Package-owned signed distance in Bevy battle world units.
    pub distance: f32,
}

impl ActorExtent {
    /// Projects the model distance through the published fixed root scale.
    ///
    /// The signed result uses Bevy battle world units and includes placement and
    /// Small scaling. Model points must have published during the current logic tick.
    pub(crate) fn world_distance(&self, points: &ModelPoints) -> Result<f32> {
        let root = points
            .fixed
            .as_ref()
            .and_then(|points| points.first())
            .context("actor extent requires a published model root")?;
        // The root basis length includes model-local and placement scale without matrix decomposition.
        let distance = self.distance * root.affine().matrix3.x_axis.length();
        ensure!(distance.is_finite(), "actor world extent is non-finite");
        Ok(distance)
    }
}

/// Supplies the model-selected heights of the selection pointer and the status markers.
///
/// Model construction converts the package words from native Y (down) to Bevy
/// battle Y (up): `y = -native * BATTLE_SCALE`. Both heights are absolute Y
/// values in the frame of the stage track that carries the actor; they do not
/// follow the actor's own Y. They stay authoritative until model replacement or
/// actor teardown.
#[derive(Component, Clone, Copy)]
pub(crate) struct MarkerHeights {
    /// Package-owned Y of the selection pointer origin in Bevy battle world units.
    pub pointer: f32,
    /// Package-owned Y of the status markers of a party actor in Bevy battle world units.
    pub party_status: f32,
}

impl MarkerHeights {
    /// Returns the status marker Y of an actor with `role` in Bevy battle world units.
    ///
    /// Enemy actors ignore the package status word and place their markers 900
    /// native units above the pointer origin: native `pointer - 900` is Bevy
    /// `pointer + 900 * BATTLE_SCALE`.
    pub(crate) fn status(&self, role: &ActorRole) -> f32 {
        match role {
            ActorRole::Party => self.party_status,
            ActorRole::Enemy => self.pointer + 900.0 * BATTLE_SCALE,
        }
    }
}

/// Retains an individual approach heading for target movement and reactions.
///
/// Scene construction sets zero yaw. Individual facing updates it until another
/// request replaces the heading or actor teardown removes it.
#[derive(Component, Default)]
pub(crate) struct ApproachFacing {
    /// Target-owned rotation around Bevy Y, latched by an individual facing request.
    pub rotation: Quat,
}

/// Marks an actor whose model keeps its displayed facing when hit.
///
/// Scene construction inserts it from the model metadata. Result delivery reads
/// it and skips the turn toward the approach heading. It stays until teardown.
#[derive(Component)]
pub(crate) struct KeepsFacing;

/// Retains formation placement and base facing throughout the actor's lifetime.
#[derive(Component)]
pub(crate) struct ActorHome {
    /// Actor-owned home position in Bevy battle world units, initialized by the formation.
    pub position: Vec3,
    /// Actor-owned base facing around Bevy Y, distinct from displayed facing.
    pub facing: Quat,
}

/// Selects actor-side rules for formation facing and weapon motion tracks.
#[derive(Component, Clone, Copy)]
pub(crate) enum ActorRole {
    /// Applies party-side facing rules.
    Party,
    /// Applies enemy-side facing rules.
    Enemy,
}

impl ActorRole {
    /// Returns the motion slot distance from a body motion to its weapon track.
    ///
    /// Party weapon tracks follow `0x34` body slots; enemy weapon tracks follow
    /// `0x10` body slots.
    pub(crate) fn weapon_track_offset(&self) -> usize {
        match self {
            Self::Party => 0x34,
            Self::Enemy => 0x10,
        }
    }
}

/// Retains the formation arrangement and escape rule throughout the scene.
#[derive(Component)]
pub(crate) struct FormationArrangement {
    /// Formation-selected layout consumed by facing and target-relative placement.
    pub layout: BattleLayout,
    /// Formation flag `0x04`: escape effects can end this battle.
    pub escapable: bool,
    /// Formation flag `0x08`: a victory plays the party poses, fanfare and result camera.
    pub victory_pose: bool,
}

/// Snapshots placement at the start of each fixed battle update.
///
/// Requests write current poses afterward. Sampling held actors also clears their
/// preceding movement delta so presentation can retain a stationary pose.
pub(crate) fn begin_tick(mut poses: Query<&mut TransformSamples, With<ActorHome>>) {
    for mut pose in &mut poses {
        pose.previous = pose.current;
    }
}

/// Applies a position or facing request to the executing actor's fixed pose.
///
/// Native XYZ maps to Bevy (x, -y, -z) through the battle scale. Facing is a
/// rotation around Bevy Y. Target-dependent requests require action bindings.
pub(crate) fn apply(
    operation: &ActorMovement,
    arrangement: &BattleLayout,
    role: &ActorRole,
    home: &mut ActorHome,
    pose: &mut TransformSamples,
) -> Result<()> {
    match operation {
        ActorMovement::RestorePosition => pose.current.translation = home.position,
        ActorMovement::SetPosition { x, y, z } => {
            pose.current.translation =
                Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * BATTLE_SCALE;
        }
        ActorMovement::RestoreFacing => pose.current.rotation = home.facing,
        ActorMovement::RestoreFacingWithArrangement => {
            pose.current.rotation = if matches!(role, ActorRole::Party)
                && matches!(arrangement, BattleLayout::BackAttack)
            {
                Quat::from_rotation_y(-PI)
            } else {
                home.facing
            };
        }
        ActorMovement::RestoreFormationFacing | ActorMovement::OffsetFacing { .. } => {
            // Formation adjustment overwrites the preceding signed facing addition.
            match arrangement {
                BattleLayout::BackAttack => home.facing = Quat::from_rotation_y(-PI),
                BattleLayout::PincerAttack => home.facing = Quat::IDENTITY,
                _ => {}
            }
            pose.current.rotation = home.facing;
        }
        ActorMovement::FaceArrangement => {
            match (arrangement, role) {
                (BattleLayout::Preemptive, ActorRole::Enemy)
                | (BattleLayout::BackAttack, ActorRole::Party) => {
                    home.facing = Quat::from_rotation_y(-PI)
                }
                (
                    BattleLayout::SideAttack
                    | BattleLayout::PincerAttack2
                    | BattleLayout::SideAttack2,
                    ActorRole::Enemy,
                )
                | (BattleLayout::PincerAttack, ActorRole::Party) => {
                    bail!("formation-facing request requires action actor bindings")
                }
                _ => {}
            }
            pose.current.rotation = home.facing;
        }
        ActorMovement::StepForward
        | ActorMovement::StepBack
        | ActorMovement::StepForwardDouble
        | ActorMovement::StepBackDouble => {
            // Native steps are 0x102 or 0x204 units along facing; the basis maps forward to Bevy +Z.
            let distance = match operation {
                ActorMovement::StepForwardDouble | ActorMovement::StepBackDouble => 0x204,
                _ => 0x102,
            };
            let sign = if matches!(
                operation,
                ActorMovement::StepBack | ActorMovement::StepBackDouble
            ) {
                -1.0
            } else {
                1.0
            };
            pose.current.translation +=
                pose.current.rotation * Vec3::Z * (distance as f32 * BATTLE_SCALE * sign);
        }
        operation => bail!("actor placement {operation:?} requires its runtime owner"),
    }
    Ok(())
}
