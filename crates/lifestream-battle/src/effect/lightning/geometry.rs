//! Presents the lightning pool's ribbon quads as world-space triangles.
//!
//! Quads lie flat along the effect frame's X axis, as the original draws them.
//! Corners interpolate between the last two passes at the render fraction.
//! Mesh vertices use world space; the renderer owns an identity transform and
//! skips stale frustum bounds.

use super::{graph::Quad, Lightning};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::array;

/// Writes the quads of the last pass and reports whether the graph emits triangles.
pub(super) fn write(mesh: &mut Mesh, graph: &Lightning, fraction: f32) -> Result<bool> {
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    for quad in &graph.pool.quads {
        let previous = graph
            .previous
            .iter()
            .find(|previous| previous.record == quad.record)
            .unwrap_or(quad);
        let frame = graph
            .uv
            .get(quad.pattern)
            .context("lightning UV pattern is absent")?;
        let corners = corner_positions(graph, previous, quad, fraction);
        // Start left, start right, end right; start left, end right, end left.
        for corner in [0, 1, 3, 0, 3, 2] {
            let position = *corners.get(corner).context("lightning corner is absent")?;
            ensure!(
                position.is_finite(),
                "lightning ribbon position is non-finite"
            );
            positions.push(position.to_array());
            uvs.push(
                frame
                    .get(corner)
                    .context("lightning UV corner is absent")?
                    .to_array(),
            );
        }
    }
    let visible = !positions.is_empty();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; positions.len()]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    Ok(visible)
}

/// Returns a quad's world corners between its previous and current pass.
fn corner_positions(
    graph: &Lightning,
    previous: &Quad,
    current: &Quad,
    fraction: f32,
) -> [Vec3; 4] {
    array::from_fn(|corner| {
        let before = previous.corners.get(corner).copied().unwrap_or_default();
        let after = current.corners.get(corner).copied().unwrap_or_default();
        graph.world(before).lerp(graph.world(after), fraction)
    })
}
