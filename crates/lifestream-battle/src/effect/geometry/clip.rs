//! Reveals source faces against a limit that the shape weight selects.
//!
//! Asset loading keeps every face's source corners and texture coordinates.
//! Presentation clips the faces for the interpolated limit and writes
//! positions and texture coordinates into the mesh instance. Hidden faces
//! collapse to a point, so they have no area.
//!
//! | Rule | Triangles | Quads |
//! | --- | --- | --- |
//! | [`ClipRule::Fan`] | Edges from the third corner to the first two shorten to the limit when the first edge is longer. | Unchanged. |
//! | [`ClipRule::Height`] | Shown while the first corner is above the limit. | Shown while corner 0 or corner 2 is above the limit; the pair `0, 1` or `2, 3` below it moves to the limit and its V coordinates follow the side edges. |

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Selects how faces reveal against the limit.
#[derive(Clone, Copy, Debug)]
pub enum ClipRule {
    /// Shortens triangle fans around their third corner to a mesh-local XZ length.
    ///
    /// The limit is the edge length in mesh-local units. Corner Y and quads stay unchanged.
    Fan,
    /// Shows geometry above a mesh-local Y height, Y up.
    ///
    /// The limit is the height in mesh-local units.
    Height {
        /// Asset-owned distance of moved quad corners below the limit, in mesh-local units.
        margin: f32,
    },
}

/// Holds a source face's corners for clipping.
pub(crate) struct ClipFace {
    /// Asset-owned corner positions in mesh-local units, in source corner order.
    pub positions: Vec<Vec3>,
    /// Asset-owned corner texture coordinates in normalized units; empty for untextured faces.
    pub uvs: Vec<Vec2>,
}

/// Maps render vertices to source face corners and clips the faces.
pub(crate) struct ClipGeometry {
    /// Asset-owned faces with three or four corners.
    pub faces: Vec<ClipFace>,
    /// Asset-owned face index and corner index of each render vertex in triangle order.
    pub corners: Vec<(usize, usize)>,
    /// Asset-owned reveal rule.
    pub rule: ClipRule,
}

impl ClipGeometry {
    /// Returns render positions and texture coordinates for a finite limit.
    ///
    /// Texture coordinates are absent when the faces carry none.
    pub(crate) fn clip(&self, limit: f32) -> Result<(Vec<[f32; 3]>, Option<Vec<[f32; 2]>>)> {
        ensure!(limit.is_finite(), "mesh clip limit is non-finite");
        let clipped = self
            .faces
            .iter()
            .map(|face| self.face(face, limit))
            .collect::<Result<Vec<_>>>()?;
        let textured = self.faces.iter().all(|face| !face.uvs.is_empty());
        let mut positions = Vec::with_capacity(self.corners.len());
        let mut uvs = textured.then(|| Vec::with_capacity(self.corners.len()));
        for (face, corner) in &self.corners {
            let (face_positions, face_uvs) =
                clipped.get(*face).context("mesh clip face is absent")?;
            let position = face_positions
                .get(*corner)
                .context("mesh clip corner is absent")?;
            ensure!(position.is_finite(), "mesh clip position is non-finite");
            positions.push(position.to_array());
            if let Some(uvs) = &mut uvs {
                let uv = face_uvs
                    .get(*corner)
                    .context("mesh clip texture coordinate is absent")?;
                ensure!(uv.is_finite(), "mesh clip texture coordinate is non-finite");
                uvs.push(uv.to_array());
            }
        }
        Ok((positions, uvs))
    }

    /// Clips a face's corners and texture coordinates for a limit.
    fn face(&self, face: &ClipFace, limit: f32) -> Result<(Vec<Vec3>, Vec<Vec2>)> {
        let mut positions = face.positions.clone();
        let mut uvs = face.uvs.clone();
        let height = |positions: &[Vec3], index: usize| positions.get(index).map(|corner| corner.y);
        match (&self.rule, positions.len()) {
            (ClipRule::Fan, 3) => {
                let apex = positions
                    .get(2)
                    .cloned()
                    .context("mesh clip apex is absent")?;
                let edges = [0, 1].map(|index| {
                    positions
                        .get(index)
                        .map(|corner| Vec2::new(corner.x - apex.x, corner.z - apex.z))
                        .unwrap_or_default()
                });
                let lengths = edges.map(|edge| edge.length());
                // Only the first edge decides; both edges then shorten to the limit.
                if limit < lengths[0] && lengths[1] > 0.0 {
                    let apex_uv = uvs.get(2).cloned();
                    for index in [0, 1] {
                        let fraction = limit / lengths[index];
                        if let Some(corner) = positions.get_mut(index) {
                            corner.x = apex.x + edges[index].x * fraction;
                            corner.z = apex.z + edges[index].y * fraction;
                        }
                        if let (Some(apex_uv), Some(uv)) = (apex_uv, uvs.get_mut(index)) {
                            *uv = apex_uv + (*uv - apex_uv) * fraction;
                        }
                    }
                }
            }
            (ClipRule::Fan, 4) => {}
            (ClipRule::Height { .. }, 3) => {
                if height(&positions, 0).is_some_and(|first| first <= limit) {
                    let point = positions.first().cloned().unwrap_or_default();
                    positions.fill(point);
                }
            }
            (ClipRule::Height { margin }, 4) => {
                let (Some(first), Some(third)) = (height(&positions, 0), height(&positions, 2))
                else {
                    bail!("mesh clip quad corner is absent");
                };
                let (near, far) = (first <= limit, third <= limit);
                if near && far {
                    let point = positions.first().cloned().unwrap_or_default();
                    positions.fill(point);
                } else if near != far {
                    // The hidden pair moves to the limit; its V follows the side edges.
                    let (moved, kept, moved_y, kept_y) = if near {
                        ([0, 1], [2, 3], first, third)
                    } else {
                        ([2, 3], [0, 1], third, first)
                    };
                    let fraction = (limit - kept_y) / (moved_y - kept_y);
                    for (moved, kept) in moved.into_iter().zip(kept) {
                        if let Some(corner) = positions.get_mut(moved) {
                            corner.y = limit - margin;
                        }
                        let kept_v = uvs.get(kept).map(|uv| uv.y);
                        if let (Some(kept_v), Some(uv)) = (kept_v, uvs.get_mut(moved)) {
                            uv.y = kept_v + (uv.y - kept_v) * fraction;
                        }
                    }
                }
            }
            _ => bail!("mesh clip face has an unsupported corner count"),
        }
        Ok((positions, uvs))
    }
}
