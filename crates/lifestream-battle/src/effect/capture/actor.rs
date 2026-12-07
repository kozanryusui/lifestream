//! Freezes actor body and weapon geometry at the published fixed pose.
//!
//! Capture births select an actor placement. Point bindings identify visible
//! mesh groups and their world transforms; materials are cloned at birth.
//! The isolated source retains these snapshots after the actor moves or disappears.

use super::CapturePart;
use crate::actor::{ModelPoints, PointBindings};
use lifestream_render::model::ModelMaterial;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Captures fixed body and weapon poses with their current visible material values.
///
/// Run after model-point publication. Hidden actor presentation still supplies
/// geometry. Source transforms must have finite, nonsingular matrices; uniform
/// actor scale and joint rotation preserve their decomposition into [`Transform`].
pub(super) fn sample(
    entity: Entity,
    actors: &Query<(&PointBindings, &ModelPoints)>,
    groups: &Query<(
        &Mesh3d,
        &MeshMaterial3d<ModelMaterial>,
        &ChildOf,
        &Transform,
    )>,
    meshes: &Assets<Mesh>,
    materials: &Assets<ModelMaterial>,
) -> Result<Vec<CapturePart>> {
    let (bindings, points) = actors.get(entity).context("capture actor is absent")?;
    let fixed = points
        .fixed
        .as_ref()
        .context("capture actor fixed pose is absent")?;
    let mut parts = Vec::new();
    for (mesh, material, parent, local) in groups.iter() {
        let pose = if bindings.weapon == Some(parent.parent()) {
            Some(
                points
                    .weapon_fixed
                    .as_ref()
                    .context("capture weapon fixed pose is absent")?,
            )
        } else if let Some(index) = bindings
            .joints
            .iter()
            .position(|joint| joint.entity == parent.parent())
        {
            Some(fixed.get(index).context("capture actor point is absent")?)
        } else {
            None
        };
        let Some(pose) = pose else {
            continue;
        };
        ensure!(
            meshes.get(&mesh.0).is_some(),
            "capture actor mesh is absent"
        );
        let pose = pose.mul_transform(*local);
        let matrix = pose.to_matrix();
        let basis = pose.affine().matrix3;
        let determinant = basis.determinant();
        let lengths = Vec3::new(
            basis.x_axis.length(),
            basis.y_axis.length(),
            basis.z_axis.length(),
        );
        ensure!(
            matrix.is_finite()
                && determinant.is_finite()
                && determinant != 0.0
                && lengths.is_finite()
                && lengths.cmpgt(Vec3::ZERO).all()
                && lengths.recip().is_finite(),
            "capture actor pose is singular or non-finite"
        );
        // Decomposition requires normalized columns even when scale magnitudes underflow or overflow.
        let inverse = lengths.recip();
        let axes: [Vec3; 3] = [
            (basis.x_axis * inverse.x).into(),
            (basis.y_axis * inverse.y).into(),
            (basis.z_axis * inverse.z).into(),
        ];
        ensure!(
            axes.iter().all(|axis| axis.is_normalized()),
            "capture actor pose cannot be decomposed"
        );
        let pose = pose.compute_transform();
        ensure!(
            pose.rotation.is_normalized(),
            "capture actor pose contains unsupported shear"
        );
        parts.push(CapturePart {
            mesh: mesh.0.clone(),
            material: materials
                .get(&material.0)
                .context("capture actor material is absent")?
                .clone(),
            pose,
        });
    }
    ensure!(
        !parts.is_empty(),
        "capture actor has no visible geometry bindings"
    );
    Ok(parts)
}
