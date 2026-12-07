//! Converts descriptor shape indices into immutable morph inputs.
//!
//! Mesh declarations supply a target transform in Bevy mesh-local units,
//! authored target positions, a cycle of authored shapes or a function that
//! computes the shapes from the source positions. Loading combines
//! split source positions by shape index and maps expanded triangles back to
//! those positions. Mesh presentation owns subsequent instance changes.

use crate::catalog::BATTLE_SCALE;
use crate::effect::geometry::{ShapeDeformation, ShapeGeometry};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::P;
use std::sync::Arc;

/// Defines the weight-one target of a descriptor mesh's shape animation.
#[derive(Debug)]
pub enum MeshMorph {
    /// Scales and moves every source position.
    Affine {
        /// Definition-owned dimensionless XYZ multipliers in Bevy mesh-local axes.
        scale: Vec3,
        /// Definition-owned target displacement in Bevy mesh-local world units.
        translation: Vec3,
    },
    /// Moves every shape index to an authored position.
    Positions(
        /// Definition-owned native positions after the descriptor multiplier, indexed by shape index.
        ///
        /// Native `(x, y, z)` converts to Bevy `(x, -y, -z)` at the battle scale.
        &'static [[i16; 3]],
    ),
    /// Cycles through authored shapes, one per integer shape weight.
    ///
    /// Weight `w` blends shape `floor(w)` toward the next shape by `fract(w)`;
    /// both indices wrap modulo the shape count, so the last shape blends into the first.
    Cycle(
        /// Definition-owned shapes, each with native positions after the descriptor multiplier, indexed by shape index.
        ///
        /// Native `(x, y, z)` converts to Bevy `(x, -y, -z)` at the battle scale.
        &'static [&'static [[i16; 3]]],
    ),
    /// Cycles through shapes that a definition function computes from the source positions at load.
    ///
    /// The original recomputes some shapes from the mesh's earlier mutable
    /// positions on every update; the function replays that recurrence from
    /// the archive positions once. Weights select shapes as for [`MeshMorph::Cycle`].
    Computed(
        /// Definition-owned function that receives the source positions in Bevy
        /// mesh-local units, one per shape index (zero for indices no source
        /// position uses), and returns 1..=4096 shapes of the same length.
        ShapeBuilder,
    ),
}

/// Computes morph shapes from source positions in Bevy mesh-local units, one per shape index.
pub(crate) type ShapeBuilder = fn(&[Vec3]) -> Result<Vec<Vec<Vec3>>>;

/// Builds a group's render mapping and linear displacements from its shape table.
///
/// Source positions sharing a shape index must coincide. `scale` converts native
/// coordinates to world units before axes become `(x,-y,-z)`. Shape indices are
/// bounded to 65535; the target transform must remain finite. Authored
/// positions and every cycle shape must cover every shape index; entries past the highest
/// shape index stay unused. Shape indices that no source position uses get
/// zero source positions, since no render vertex reads them. A cycle needs
/// 1..=4096 shapes.
pub(super) fn load(
    source: &P,
    group: usize,
    scale: f32,
    morph: &MeshMorph,
) -> Result<ShapeGeometry> {
    if let MeshMorph::Affine { scale, translation } = morph {
        ensure!(
            scale.is_finite() && translation.is_finite(),
            "mesh morph target is non-finite"
        );
    }
    ensure!(
        source.normal_indices.len() == source.vertices.len(),
        "mesh shape table length differs from its positions"
    );
    let indices = source
        .normal_indices
        .iter()
        .map(|index| usize::try_from(*index))
        .collect::<Result<Vec<_>, _>>()?;
    let count = indices
        .iter()
        .max()
        .context("mesh shape table is empty")?
        .checked_add(1)
        .context("mesh shape count overflow")?;
    ensure!(count <= 65536, "mesh shape table exceeds capacity");
    let mut positions = vec![None; count];
    for (position, index) in source.vertices.iter().zip(&indices) {
        let position = Vec3::new(position.x, -position.y, -position.z) * scale;
        ensure!(position.is_finite(), "mesh shape position is non-finite");
        let slot = positions
            .get_mut(*index)
            .context("mesh shape index is absent")?;
        ensure!(
            slot.is_none_or(|previous| previous == position),
            "split mesh positions disagree at a shape index"
        );
        *slot = Some(position);
    }
    // No render vertex reads an unused shape index, so its position stays zero.
    let positions = positions
        .into_iter()
        .map(|position| position.unwrap_or(Vec3::ZERO))
        .collect::<Vec<_>>();
    // Authored positions already include the descriptor multiplier.
    let authored = |targets: &[[i16; 3]]| -> Result<Vec<Vec3>> {
        // Entries past the highest shape index are never read.
        ensure!(
            targets.len() >= positions.len(),
            "mesh morph has {} positions for {} shape indices",
            targets.len(),
            positions.len()
        );
        Ok(targets
            .iter()
            .take(positions.len())
            .map(|[x, y, z]| {
                Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * BATTLE_SCALE
            })
            .collect())
    };
    if let MeshMorph::Computed(build) = morph {
        let shapes = build(&positions)?;
        ensure!(
            (1..=4096).contains(&shapes.len())
                && shapes.iter().all(|shape| {
                    shape.len() == positions.len()
                        && shape.iter().all(|position| position.is_finite())
                }),
            "computed mesh morph shapes are invalid"
        );
        return Ok(ShapeGeometry {
            positions: positions.into(),
            deformation: ShapeDeformation::Cycle(
                shapes
                    .into_iter()
                    .map(Arc::<[Vec3]>::from)
                    .collect::<Vec<_>>()
                    .into(),
            ),
            mapping: mapping(source, group, &indices)?.into(),
            shade: None,
        });
    }
    if let MeshMorph::Cycle(shapes) = morph {
        ensure!(
            (1..=4096).contains(&shapes.len()),
            "mesh morph cycle requires 1..=4096 shapes"
        );
        let shapes = shapes
            .iter()
            .map(|shape| authored(shape).map(Arc::<[Vec3]>::from))
            .collect::<Result<Vec<_>>>()?;
        return Ok(ShapeGeometry {
            positions: positions.into(),
            deformation: ShapeDeformation::Cycle(shapes.into()),
            mapping: mapping(source, group, &indices)?.into(),
            shade: None,
        });
    }
    let displacements = match morph {
        MeshMorph::Affine {
            scale: target,
            translation,
        } => positions
            .iter()
            .map(|position| *position * (*target - Vec3::ONE) + *translation)
            .collect::<Vec<_>>(),
        MeshMorph::Positions(targets) => authored(targets)?
            .into_iter()
            .zip(positions.iter())
            .map(|(target, position)| target - *position)
            .collect::<Vec<_>>(),
        MeshMorph::Cycle(_) | MeshMorph::Computed(_) => {
            bail!("mesh morph cycle has no linear displacement")
        }
    };
    ensure!(
        displacements.iter().all(|position| position.is_finite()),
        "mesh morph displacement is non-finite"
    );
    Ok(ShapeGeometry {
        positions: positions.into(),
        deformation: ShapeDeformation::Linear(displacements.into()),
        mapping: mapping(source, group, &indices)?.into(),
        shade: None,
    })
}

/// Maps a group's expanded triangle vertices to their shape indices in render order.
fn mapping(source: &P, group: usize, indices: &[usize]) -> Result<Vec<usize>> {
    let group = source
        .meshes
        .get(group)
        .context("mesh shape group is absent")?;
    let start = group.polygon_start_index as usize;
    let end = start
        .checked_add(group.polygon_count as usize)
        .context("mesh shape polygon range overflow")?;
    let polygons = source
        .polygons
        .get(start..end)
        .context("mesh shape polygon range is absent")?;
    let mut mapping = Vec::with_capacity(polygons.len() * 3);
    for polygon in polygons {
        for local in polygon.vertex_indices.iter().rev() {
            let index = (group.vertex_start_index as usize)
                .checked_add(usize::from(*local))
                .context("mesh shape vertex index overflow")?;
            mapping.push(*indices.get(index).context("mesh shape vertex is absent")?);
        }
    }
    Ok(mapping)
}
