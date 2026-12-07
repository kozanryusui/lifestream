//! Darkens deformed mesh faces toward black by their depth below the mesh origin.
//!
//! Asset loading records each face's render vertices and base colors. Every
//! shape write recomputes the face colors from the deformed positions, so the
//! shading follows the deformation without changing the asset template.

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Mixes each face's base color toward black by the depth of its highest corner.
///
/// The face weight is `depth / span`, at most 1, where `depth` is the distance
/// below mesh-local Y zero of the highest of the face's first three render
/// vertices. Faces above Y zero get a negative weight and brighten; the
/// result clamps to `0..=1`. Alpha keeps its base value.
pub(crate) struct DepthShade {
    /// Asset-owned render-vertex count of each face in drawing order; every count is a positive multiple of three.
    pub faces: Arc<[usize]>,
    /// Asset-owned normalized base RGBA of every render vertex, matching the faces' total vertex count.
    pub colors: Arc<[[f32; 4]]>,
    /// Asset-owned positive depth in mesh-local units at which a face turns black.
    pub span: f32,
}

impl DepthShade {
    /// Writes the vertex colors that match `positions`, the deformed render vertices.
    pub(crate) fn write(&self, mesh: &mut Mesh, positions: &[[f32; 3]]) -> Result<()> {
        ensure!(
            self.span.is_finite() && self.span > 0.0,
            "mesh depth shade span is invalid"
        );
        ensure!(
            positions.len() == self.colors.len(),
            "mesh depth shade colors differ from the vertex count"
        );
        let mut colors = Vec::with_capacity(self.colors.len());
        let mut start = 0;
        for count in self.faces.iter() {
            ensure!(
                *count > 0 && count % 3 == 0,
                "mesh depth shade face is incomplete"
            );
            let end = start + count;
            let corners = positions
                .get(start..start + 3)
                .context("mesh depth shade face is absent")?;
            let top = corners
                .iter()
                .map(|position| position[1])
                .fold(f32::NEG_INFINITY, f32::max);
            let weight = (-top / self.span).min(1.0);
            for color in self
                .colors
                .get(start..end)
                .context("mesh depth shade colors are absent")?
            {
                let [r, g, b, a] = *color;
                let shade = |channel: f32| (channel * (1.0 - weight)).clamp(0.0, 1.0);
                colors.push([shade(r), shade(g), shade(b), a]);
            }
            start = end;
        }
        ensure!(
            start == positions.len(),
            "mesh depth shade faces differ from the vertex count"
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        Ok(())
    }
}
