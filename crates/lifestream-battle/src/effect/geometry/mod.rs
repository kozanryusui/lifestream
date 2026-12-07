//! Deforms effect-owned mesh instances from immutable shape inputs.
//!
//! Asset loading owns source positions, displacement vectors and vertex maps.
//! Mesh births clone geometry for each instance. Presentation interpolates fixed
//! shape weights and writes positions and face normals without changing templates.
//! Clip shapes also write texture coordinates; frame shapes and depth shades
//! also write vertex colors, and frame shapes with per-vertex coordinates also
//! write texture coordinates.

pub(crate) mod clip;
pub(crate) mod shade;
pub mod wave;

use clip::ClipGeometry;
use shade::DepthShade;
use wave::{RadialWave, StripWave};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Maps render vertices to source positions and displacement vectors.
pub(crate) struct ShapeGeometry {
    /// Asset-owned mesh-local positions in Bevy world units or logical pixels, selected by placement.
    pub positions: Arc<[Vec3]>,
    /// Asset-owned displacement or procedural transform selected by shape weight.
    pub deformation: ShapeDeformation,
    /// Asset-owned source indices for expanded render vertices in triangle order.
    pub mapping: Arc<[usize]>,
    /// Asset-owned face darkening recomputed from every deformed shape; clip shapes ignore it.
    pub shade: Option<DepthShade>,
}

/// Selects the position transform driven by a dimensionless shape parameter and a phase.
pub(crate) enum ShapeDeformation {
    /// Adds source-local displacements multiplied by shape weight.
    Linear(
        /// Asset-owned offsets in the units of [`ShapeGeometry::positions`], matching its count.
        Arc<[Vec3]>,
    ),
    /// Blends between consecutive positions of a shape cycle.
    ///
    /// Weight `w` blends shape `floor(w)` toward the next shape by `fract(w)`,
    /// with both indices modulo the shape count.
    Cycle(
        /// Asset-owned shapes in the units of [`ShapeGeometry::positions`], each matching its count.
        Arc<[Arc<[Vec3]>]>,
    ),
    /// Expands mesh-local XY positions around a wave center.
    RadialWave(
        /// Asset-owned wave coefficients in mesh-local XY coordinates.
        RadialWave,
    ),
    /// Clips source faces against the weight as a limit in mesh-local units.
    Clip(
        /// Asset-owned faces, corner map and reveal rule.
        Arc<ClipGeometry>,
    ),
    /// Blends between consecutive frames of source positions and vertex colors.
    ///
    /// Weight `w` blends frame `floor(w)` toward the next frame by `fract(w)`.
    /// Weights below zero select the first frame and weights at or beyond the
    /// last frame hold the last frame.
    Frames(
        /// Asset-owned frames, each matching the source vertex count, with 1..=4096 frames.
        Arc<[ShapeFrame]>,
    ),
    /// Shifts the row boundaries of a tessellated quad along mesh-local X.
    StripWave {
        /// Asset-owned wave coefficients in mesh-local X units.
        wave: StripWave,
        /// Asset-owned positive source vertex count per row boundary; source vertex `i` lies on boundary `i / stride`.
        stride: usize,
    },
}

/// Holds the source positions and vertex colors of a shape frame.
pub(crate) struct ShapeFrame {
    /// Asset-owned positions in the units of [`ShapeGeometry::positions`], matching its count.
    pub positions: Arc<[Vec3]>,
    /// Asset-owned normalized display RGBA per source vertex, matching the position count.
    pub colors: Arc<[Vec4]>,
    /// Asset-owned normalized texture coordinates per source vertex, matching the position count.
    ///
    /// Absence keeps the render geometry's coordinates.
    pub uvs: Option<Arc<[Vec2]>>,
}

/// Owns the geometry handle mutated by a mesh clip's presentation.
///
/// Mesh births create this component beside their visual. The parent controller
/// supplies fixed shape weights; cancellation drops the instance's asset handle.
#[derive(Component)]
pub(crate) struct MeshInstance {
    /// Birth-owned geometry handle, distinct from the asset template and other births.
    pub mesh: Handle<Mesh>,
    /// Asset-owned shape data retained through this visual's lifetime.
    pub shape: Arc<ShapeGeometry>,
    /// Shape weight and phase of the last geometry write; [`None`] before the first write.
    pub written: Option<(f32, f32)>,
}

impl ShapeGeometry {
    /// Writes interpolated vertices and generated face normals into instance geometry.
    ///
    /// The weight is dimensionless and finite. Source and displacement counts
    /// match for linear deformation, every cycle shape matches the source count,
    /// and the vertex map contains complete triangles with in-range indices.
    /// Radial waves interpret weight as their shape parameter. Strip waves
    /// multiply their amplitude by the weight and read `phase` in radians; the
    /// other deformations ignore it. Clips interpret the weight as their limit
    /// and also write texture coordinates. Frames interpret the weight as a frame
    /// position and also write vertex colors. A [`DepthShade`] writes the vertex
    /// colors of the deformed positions.
    pub(crate) fn write(&self, mesh: &mut Mesh, weight: f32, phase: f32) -> Result<()> {
        ensure!(
            weight.is_finite() && phase.is_finite(),
            "mesh shape weight or phase is non-finite"
        );
        if let ShapeDeformation::Clip(clip) = &self.deformation {
            let (positions, uvs) = clip.clip(weight)?;
            if let Some(uvs) = uvs {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
            }
            return write_positions(mesh, positions);
        }
        ensure!(
            self.mapping.len().is_multiple_of(3),
            "mesh shape mapping is inconsistent"
        );
        if let ShapeDeformation::Frames(frames) = &self.deformation {
            return self.write_frames(mesh, frames, weight);
        }
        if let ShapeDeformation::Linear(displacement) = &self.deformation {
            ensure!(
                self.positions.len() == displacement.len(),
                "mesh shape displacement count differs from its positions"
            );
        }
        // A cycle weight selects the blended shape pair and the blend fraction.
        let cycle = match &self.deformation {
            ShapeDeformation::Cycle(shapes) => {
                ensure!(
                    !shapes.is_empty()
                        && shapes
                            .iter()
                            .all(|shape| shape.len() == self.positions.len()),
                    "mesh shape cycle count differs from its positions"
                );
                let wrapped = weight.rem_euclid(shapes.len() as f32);
                let first = (wrapped.floor() as usize).min(shapes.len() - 1);
                Some((
                    shapes.get(first).context("mesh shape cycle is absent")?,
                    shapes
                        .get((first + 1) % shapes.len())
                        .context("mesh shape cycle is absent")?,
                    wrapped - wrapped.floor(),
                ))
            }
            _ => None,
        };
        let mut positions = Vec::with_capacity(self.mapping.len());
        for index in self.mapping.iter() {
            let position = self
                .positions
                .get(*index)
                .context("mesh shape references a missing source vertex")?;
            let vertex = match &self.deformation {
                ShapeDeformation::Linear(displacement) => {
                    *position
                        + displacement
                            .get(*index)
                            .context("mesh shape displacement is absent")?
                            * weight
                }
                ShapeDeformation::Cycle(_) => {
                    let (first, second, fraction) =
                        cycle.as_ref().context("mesh shape cycle is absent")?;
                    let from = first
                        .get(*index)
                        .context("mesh shape cycle position is absent")?;
                    let to = second
                        .get(*index)
                        .context("mesh shape cycle position is absent")?;
                    from.lerp(*to, *fraction)
                }
                ShapeDeformation::RadialWave(wave) => wave.position(*position, weight),
                ShapeDeformation::Clip(_) | ShapeDeformation::Frames(_) => *position,
                ShapeDeformation::StripWave { wave, stride } => {
                    ensure!(*stride > 0, "mesh strip-wave stride is zero");
                    *position + Vec3::X * wave.shift(*index / *stride, weight, phase)
                }
            };
            ensure!(vertex.is_finite(), "mesh shape position is non-finite");
            positions.push(vertex.to_array());
        }
        if let Some(shade) = &self.shade {
            shade.write(mesh, &positions)?;
        }
        write_positions(mesh, positions)
    }
}

impl ShapeGeometry {
    /// Writes the blended frame positions, face normals, vertex colors and texture coordinates at a frame position.
    ///
    /// Texture coordinates change only when both blended frames supply them.
    fn write_frames(&self, mesh: &mut Mesh, frames: &[ShapeFrame], weight: f32) -> Result<()> {
        ensure!(
            !frames.is_empty()
                && frames.iter().all(|frame| {
                    frame.positions.len() == self.positions.len()
                        && frame.colors.len() == self.positions.len()
                }),
            "mesh shape frames differ from the source vertex count"
        );
        let last = frames.len() - 1;
        let clamped = weight.clamp(0.0, last as f32);
        let first = (clamped.floor() as usize).min(last);
        let fraction = clamped - first as f32;
        let from = frames.get(first).context("mesh shape frame is absent")?;
        let to = frames
            .get((first + 1).min(last))
            .context("mesh shape frame is absent")?;
        let mut positions = Vec::with_capacity(self.mapping.len());
        let mut colors = Vec::with_capacity(self.mapping.len());
        let coordinates = from.uvs.as_ref().zip(to.uvs.as_ref());
        let mut uvs = Vec::with_capacity(if coordinates.is_some() {
            self.mapping.len()
        } else {
            0
        });
        for index in self.mapping.iter() {
            if let Some((first, second)) = coordinates {
                let (Some(a), Some(b)) = (first.get(*index), second.get(*index)) else {
                    bail!("mesh shape frame references a missing texture coordinate");
                };
                let uv = a.lerp(*b, fraction);
                ensure!(uv.is_finite(), "mesh shape frame value is non-finite");
                uvs.push(uv.to_array());
            }
            let (Some(a), Some(b), Some(c), Some(d)) = (
                from.positions.get(*index),
                to.positions.get(*index),
                from.colors.get(*index),
                to.colors.get(*index),
            ) else {
                bail!("mesh shape frame references a missing source vertex");
            };
            let position = a.lerp(*b, fraction);
            let color = c.lerp(*d, fraction);
            ensure!(
                position.is_finite() && color.is_finite(),
                "mesh shape frame value is non-finite"
            );
            positions.push(position.to_array());
            colors.push(color.to_array());
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        if coordinates.is_some() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        }
        write_positions(mesh, positions)
    }
}

/// Writes positions and generated face normals into instance geometry.
fn write_positions(mesh: &mut Mesh, positions: Vec<[f32; 3]>) -> Result<()> {
    let mut normals = Vec::with_capacity(positions.len());
    for triangle in positions.chunks_exact(3) {
        let [a, b, c] = triangle else {
            bail!("mesh shape triangle is incomplete");
        };
        let normal = (Vec3::from_array(*b) - Vec3::from_array(*a))
            .cross(Vec3::from_array(*c) - Vec3::from_array(*a))
            .normalize_or_zero();
        ensure!(normal.is_finite(), "mesh shape normal is non-finite");
        normals.extend([normal.to_array(); 3]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    Ok(())
}
