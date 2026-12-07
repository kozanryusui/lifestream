//! Expands polygon corners into world-space triangles.
//!
//! Polygon presentation supplies the render fraction and the battle camera.
//! Each corner resolves its point to camera-local Bevy units (view pools give
//! camera-local points), moves by its
//! screen offset at the point's view depth, optionally scales along its view
//! ray to the pool's fixed distance and converts back to world units. Polygons with a corner point at or behind the near plane are not
//! drawn.

use super::PolygonPool;
use crate::effect::recipe::{PolygonShape, PolygonSpace, PolygonVertex, HISTORY_SIZE};

use anyhow::{bail, ensure, Result};
use bevy::prelude::*;

/// Borrows the rendered battle camera's state.
pub(super) struct View<'a> {
    /// Active battle camera supplying the viewport size and projection matrix.
    pub camera: &'a Camera,
    /// Rendered camera pose in Bevy world units.
    pub transform: &'a GlobalTransform,
    /// Rendered camera projection supplying the near plane.
    pub projection: &'a Projection,
}

/// Replaces mesh attributes with the pool's visible triangles and reports visibility.
///
/// `fraction` runs from 0 at the previous battle frame to 1 at the current one.
pub(super) fn write(
    mesh: &mut Mesh,
    pool: &PolygonPool,
    fraction: f32,
    view: &View,
) -> Result<bool> {
    let Projection::Perspective(perspective) = view.projection else {
        bail!("polygon pool requires a perspective battle camera");
    };
    let Some(size) = view.camera.physical_viewport_size() else {
        return Ok(false);
    };
    let size = size.as_vec2();
    ensure!(size.min_element() > 0.0, "polygon viewport is empty");
    let clip_from_view = view.camera.clip_from_view();
    let view_from_world = view.transform.affine().inverse();
    // Logical viewport pixels (320 x 240, Y down) scale per axis to physical
    // pixels from the viewport center (Y up).
    let pixels = Vec2::new(size.x, -size.y) / HISTORY_SIZE.as_vec2();
    // Corner points resolve to camera-local positions.
    let local = |position: Vec3| -> Vec3 {
        if matches!(pool.recipe.space, PolygonSpace::View) {
            return position;
        }
        let origin = &pool.origin;
        let anchor = origin.previous.lerp(origin.current, fraction);
        match &origin.rotation {
            Some(rotation) => view_from_world.transform_point3(anchor + *rotation * position),
            None => view_from_world.transform_point3(anchor) + position,
        }
    };
    // A physical pixel offset at view depth z spans z * 2 / (size * projection scale) view units.
    let offset = |point: Vec3, offset: Vec2| -> Vec3 {
        let depth = -point.z;
        let physical = offset * pixels;
        Vec3::new(
            physical.x * 2.0 * depth / (size.x * clip_from_view.x_axis.x),
            physical.y * 2.0 * depth / (size.y * clip_from_view.y_axis.y),
            0.0,
        )
    };
    let blend = |previous: &PolygonVertex, current: &PolygonVertex| {
        (
            previous.position.lerp(current.position, fraction),
            previous.offset.lerp(current.offset, fraction),
            previous.color.lerp(current.color, fraction),
        )
    };
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    for polygon in pool.recipe.polygons.iter() {
        let Some(index) = pool.age.checked_sub(polygon.delay).map(usize::from) else {
            continue;
        };
        let (Some(current), Some(previous)) = (
            polygon.frames.get(index),
            polygon.frames.get(index.saturating_sub(1)),
        ) else {
            continue;
        };
        // Frames of a different shape kind do not interpolate.
        let previous = match (previous, current) {
            (PolygonShape::Triangle(_), PolygonShape::Triangle(_))
            | (PolygonShape::Quad(_), PolygonShape::Quad(_)) => previous,
            _ => current,
        };
        let corners = previous
            .corners()
            .iter()
            .zip(current.corners())
            .map(|(previous, current)| blend(previous, current))
            .map(|(position, pixels, color)| (local(position), pixels, color))
            .collect::<Vec<_>>();
        // View space looks down negative Z.
        if corners
            .iter()
            .any(|(point, _, _)| -point.z <= perspective.near)
        {
            continue;
        }
        let order: &[usize] = match current {
            PolygonShape::Triangle(_) => &[0, 1, 2],
            PolygonShape::Quad(_) => &[0, 1, 2, 1, 3, 2],
        };
        for corner in order {
            let Some((point, pixels, color)) = corners.get(*corner) else {
                continue;
            };
            let mut moved = *point + offset(*point, *pixels);
            // A fixed distance scales the corner along its view ray.
            if let Some(distance) = pool.recipe.distance {
                moved *= distance / -moved.z;
            }
            let position = view.transform.transform_point(moved);
            ensure!(
                position.is_finite(),
                "effect polygon geometry is non-finite"
            );
            positions.push(position.to_array());
            colors.push(color.extend(1.0).to_array());
        }
    }
    let visible = !positions.is_empty();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; positions.len()]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    Ok(visible)
}
