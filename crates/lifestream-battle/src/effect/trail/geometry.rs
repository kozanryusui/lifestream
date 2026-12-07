//! Builds world-space triangles within an interpolated trail history window.
//!
//! Trail presentation supplies age and the current camera. The history bounds
//! storage; this module clips its head and tail and applies width and color
//! profiles. Mesh data remains on the CPU for subsequent render-time writes.

use super::{Trail, TrailInput};

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Replaces mesh attributes with the trail's visible triangles and reports visibility.
pub(super) fn write(
    mesh: &mut Mesh,
    trail: &Trail,
    age: f32,
    camera: &GlobalTransform,
) -> Result<bool> {
    let head = age.min(f32::from(trail.recipe.ticks - 1));
    let tail = (age - f32::from(trail.recipe.history - 1)).max(0.0);
    if tail >= head {
        return Ok(false);
    }
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut uvs = Vec::new();
    for (from, to) in trail.sections.iter().zip(trail.sections.iter().skip(1)) {
        let begin = tail.max(from.age);
        let end = head.min(to.age);
        if begin >= end {
            continue;
        }
        let mut edges = [[Vec3::ZERO; 2]; 2];
        let mut amounts = [0.0; 2];
        for (index, section_age) in [begin, end].into_iter().enumerate() {
            let fraction = (section_age - from.age) / (to.age - from.age);
            let mut left = from.edges[0].lerp(to.edges[0], fraction);
            let mut right = from.edges[1].lerp(to.edges[1], fraction);
            let center = left * 0.5 + right * 0.5;
            let amount = (section_age - tail) / (head - tail);
            let width = trail.recipe.profile.width.x * (1.0 - amount)
                + trail.recipe.profile.width.y * amount;
            if let TrailInput::Center {
                width: source_width,
                ..
            } = &trail.input
            {
                let tangent = to.edges[0] - from.edges[0];
                let side = match tangent.cross(camera.translation() - center).try_normalize() {
                    Some(side) => side,
                    None => camera.right().as_vec3(),
                };
                left = center - side * (*source_width * 0.5);
                right = center + side * (*source_width * 0.5);
            }
            let half = (right - left) * (0.5 * width);
            edges[index] = [center - half, center + half];
            amounts[index] = amount;
        }
        for (section, edge) in [(0, 0), (0, 1), (1, 1), (0, 0), (1, 1), (1, 0)] {
            let position = edges[section][edge];
            ensure!(position.is_finite(), "effect trail geometry is non-finite");
            positions.push(position.to_array());
            colors.push(
                trail
                    .recipe
                    .profile
                    .tail
                    .lerp(trail.recipe.profile.head, amounts[section])
                    .to_array(),
            );
            uvs.push([amounts[section], edge as f32]);
        }
    }
    let visible = !positions.is_empty();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    Ok(visible)
}
