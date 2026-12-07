//! Expands line segments into world-space quads of constant pixel width.
//!
//! Line presentation supplies the render fraction and the battle camera. Each
//! segment projects both endpoints, offsets them perpendicular to the projected
//! line by half the width and converts the offsets back to world units at each
//! endpoint's view depth. Segments with an endpoint at or behind the near plane
//! are not drawn.

use super::{LineOrigin, LinePool};
use crate::effect::recipe::{LinePath, HISTORY_SIZE};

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

/// Replaces mesh attributes with the pool's visible quads and reports visibility.
///
/// `fraction` runs from 0 at the previous battle frame to 1 at the current one.
pub(super) fn write(mesh: &mut Mesh, pool: &LinePool, fraction: f32, view: &View) -> Result<bool> {
    let Projection::Perspective(perspective) = view.projection else {
        bail!("line pool requires a perspective battle camera");
    };
    let Some(size) = view.camera.physical_viewport_size() else {
        return Ok(false);
    };
    let size = size.as_vec2();
    ensure!(size.min_element() > 0.0, "line viewport is empty");
    let clip_from_view = view.camera.clip_from_view();
    let view_from_world = view.transform.affine().inverse();
    // Logical pixels scale with the viewport height of 240 logical pixels; a
    // rasterized line keeps at least one physical pixel.
    let half = (pool.recipe.width * size.y / HISTORY_SIZE.y as f32).max(1.0) * 0.5;
    // Span endpoints cross the span along the camera-plane axis perpendicular to it.
    let place = |position: Vec3| -> Vec3 {
        match &pool.origin {
            LineOrigin::Anchor {
                previous,
                current,
                rotation,
                facing,
                ..
            } => {
                let axes = if *facing {
                    view.transform.rotation()
                } else {
                    *rotation
                };
                previous.lerp(*current, fraction) + axes * position
            }
            LineOrigin::Span { from, to } => {
                let axis = *to - *from;
                let side = axis
                    .cross(view.transform.forward().as_vec3())
                    .normalize_or_zero();
                *from + axis * position.y + side * position.x
            }
        }
    };
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    for (segment, state) in pool.recipe.segments.iter().zip(pool.seeks.iter()) {
        let Some(index) = pool.age.checked_sub(segment.delay).map(usize::from) else {
            continue;
        };
        let ends = match &segment.path {
            LinePath::Samples(frames) => {
                let (Some(current), Some(previous)) =
                    (frames.get(index), frames.get(index.saturating_sub(1)))
                else {
                    continue;
                };
                [0, 1].map(|end| {
                    (
                        place(previous[end].position.lerp(current[end].position, fraction)),
                        previous[end].color.lerp(current[end].color, fraction),
                    )
                })
            }
            LinePath::Seek(_) => {
                let Some(state) = state.as_ref().filter(|state| !state.retired) else {
                    continue;
                };
                [0, 1].map(|end| {
                    (
                        state.previous[end].0.lerp(state.current[end].0, fraction),
                        state.previous[end].1.lerp(state.current[end].1, fraction),
                    )
                })
            }
        };
        let local = ends.map(|(world, _)| view_from_world.transform_point3(world));
        // View space looks down negative Z.
        if local.iter().any(|point| -point.z <= perspective.near) {
            continue;
        }
        let screen = local.map(|point| {
            let clip = clip_from_view * point.extend(1.0);
            clip.truncate().truncate() / clip.w * size * 0.5
        });
        let delta = screen[1] - screen[0];
        // Coincident endpoints draw a square point; other segments end at their endpoints.
        let (direction, cap) = match delta.try_normalize() {
            Some(direction) => (direction, 0.0),
            None => (Vec2::X, half),
        };
        let normal = Vec2::new(-direction.y, direction.x) * half;
        let along = direction * cap;
        // A pixel offset at view depth z spans z * 2 / (size * projection scale) view units.
        let offset = |point: Vec3, pixels: Vec2| -> Vec3 {
            let depth = -point.z;
            Vec3::new(
                pixels.x * 2.0 * depth / (size.x * clip_from_view.x_axis.x),
                pixels.y * 2.0 * depth / (size.y * clip_from_view.y_axis.y),
                0.0,
            )
        };
        let corners = [
            local[0] + offset(local[0], -normal - along),
            local[0] + offset(local[0], normal - along),
            local[1] + offset(local[1], normal + along),
            local[1] + offset(local[1], -normal + along),
        ];
        let corner_colors = [&ends[0].1, &ends[0].1, &ends[1].1, &ends[1].1];
        for corner in [0, 1, 2, 0, 2, 3] {
            let position = view.transform.transform_point(corners[corner]);
            ensure!(position.is_finite(), "effect line geometry is non-finite");
            positions.push(position.to_array());
            colors.push(corner_colors[corner].extend(1.0).to_array());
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
