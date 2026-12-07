//! Maps flat movement directions onto walkmesh triangles and back.
//!
//! A step scales the flat direction per axis with the surface scales of the
//! current triangle, so movement on a slope covers less horizontal distance and
//! keeps the axis ratio that the original step gives.

use crate::{
    body::FieldBody,
    map::walkmesh::{FieldWalkmesh, WalkmeshID, WalkmeshTriangle},
};

use bevy::prelude::*;
use log::error;

/// Minimum length used when normalizing movement projection vectors.
const MOVEMENT_PROGRESS_EPSILON: f32 = 0.01;

/// Projects a requested movement direction onto the given walkmesh plane.
///
/// The result is the movement per field unit of requested distance. Its X and
/// Y are the flat unit direction scaled by the triangle's surface scales (see
/// [`surface_scales`]), and its Z keeps it in the triangle plane. It is not
/// normalized: on a slope the horizontal step is shorter than the requested
/// distance.
pub(super) fn project_direction_to_walkmesh(
    direction: &Vec3,
    triangle: &Triangle3d,
) -> Option<Vec3> {
    let flat_direction = Vec2::new(direction.x, direction.y).try_normalize()?;
    let normal = upward_triangle_normal(triangle)?;
    let scaled = flat_direction * surface_scales(&normal)?;
    if scaled.length() <= MOVEMENT_PROGRESS_EPSILON {
        return None;
    }

    // The upward normal has a positive Z, so the plane gives Z from X and Y.
    let z = -(normal.x * scaled.x + normal.y * scaled.y) / normal.z;
    Some(Vec3::new(scaled.x, scaled.y, z))
}

/// Maps a walkmesh-space direction back into flat-ground space.
///
/// It reverses the per-axis scaling of [`project_direction_to_walkmesh`].
pub(super) fn flatten_direction_from_walkmesh(
    direction: &Vec3,
    triangle: &Triangle3d,
) -> Option<Vec3> {
    let normal = upward_triangle_normal(triangle)?;
    let flat = Vec2::new(direction.x, direction.y) / surface_scales(&normal)?;
    flat.try_normalize().map(|flat| flat.extend(0.0))
}

/// Maps a walkmesh-space movement direction back into flat-ground space for yaw.
pub(super) fn flatten_facing_direction(
    direction: &Vec3,
    current_triangle: &WalkmeshTriangle,
) -> Vec3 {
    if let Some(flattened_direction) =
        flatten_direction_from_walkmesh(direction, &current_triangle.triangle)
    {
        return flattened_direction;
    }

    let flat_direction = Vec3::new(direction.x, direction.y, 0.0);
    if let Some(flat_direction) = flat_direction.try_normalize() {
        flat_direction
    } else {
        *direction
    }
}

/// Returns an upward-oriented triangle normal independent of winding.
pub(super) fn upward_triangle_normal(triangle: &Triangle3d) -> Option<Vec3> {
    let Ok(normal) = triangle.normal() else {
        error!("Invalid walkmesh triangle");
        return None;
    };

    let mut triangle_normal = normal.as_vec3();
    if triangle_normal.z < 0.0 {
        triangle_normal = -triangle_normal;
    }

    Some(triangle_normal)
}

/// Returns the currently assigned walkmesh triangle.
pub(super) fn current_walkmesh_triangle<'a>(
    body: &FieldBody,
    walkmeshes: &'a FieldWalkmesh,
) -> Option<&'a WalkmeshTriangle> {
    let walkmesh_id = body.walkmesh.as_ref()?;
    walkmeshes.triangle(walkmesh_id)
}

/// Returns the walkmesh triangle with the given identifier.
pub(super) fn walkmesh_triangle_by_id<'a>(
    walkmesh_id: &WalkmeshID,
    walkmeshes: &'a FieldWalkmesh,
) -> Option<&'a WalkmeshTriangle> {
    walkmeshes.triangle(walkmesh_id)
}

/// Returns the X and Y surface scales of a triangle with the upward `normal`.
///
/// The scales are `|nz| / sqrt(nx^2 + nz^2)` and `|nz| / sqrt(ny^2 + nz^2)`,
/// at most 1. They are the cosines of the slope along X and along Y. A step
/// multiplies each flat direction axis by its scale, so a slope shortens the
/// step along that axis only. On a diagonal step this gives another heading
/// than a rotation into the plane, which decides whether an entity enters a
/// narrow passage at a corner (field `datiao_1`, Reno's move to `(200, -8)`
/// into the staircase). Returns `None` for a vertical triangle.
fn surface_scales(normal: &Vec3) -> Option<Vec2> {
    let x = normal.z.abs() / Vec2::new(normal.x, normal.z).length();
    let y = normal.z.abs() / Vec2::new(normal.y, normal.z).length();
    let scales = Vec2::new(x, y).min(Vec2::ONE);
    (scales.is_finite() && scales.min_element() > 0.0).then_some(scales)
}
