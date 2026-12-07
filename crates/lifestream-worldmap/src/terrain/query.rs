//! Selects surfaces from active terrain geometry and explicit physical inputs.
//!
//! Sampling has no history. Movement eligibility is evaluated by the caller
//! after selecting the physical layer, so blocked terrain cannot expose another floor.

use super::{TerrainHit, WorldTerrain};
use crate::coordinates;

use bevy::prelude::*;

impl WorldTerrain {
    /// Samples unbent terrain at a world position, wrapping X/Z before lookup.
    ///
    /// Selects the surface closest to `previous_height` in world units.
    /// Equal scores select the first source face. A missing hit means no containing
    /// nondegenerate floor face; camera state and render availability never affect selection.
    pub(crate) fn sample(&self, position: &Vec3, previous_height: f32) -> Option<TerrainHit> {
        let location = coordinates::locate(position);
        let (_, mesh) = self.mesh(location.mesh);
        let mut best: Option<(f32, TerrainHit)> = None;
        for (triangle, face) in mesh.faces.iter().enumerate() {
            let Some((height, normal)) = mesh.sample_face(triangle, location.local) else {
                continue;
            };
            let score = (height - previous_height).abs();
            if best.as_ref().is_some_and(|(prior, _)| *prior <= score) {
                continue;
            }
            best = Some((
                score,
                TerrainHit {
                    height,
                    normal,
                    attributes: face.attributes.clone(),
                    mesh: location.mesh,
                    triangle,
                },
            ));
        }
        best.map(|(_, hit)| hit)
    }
}
