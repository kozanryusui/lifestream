//! Parses decompressed terrain meshes without renderer transformations.
//!
//! Meshes own local geometry and triangle metadata. References are checked during
//! parsing and encoding; callers that edit public geometry must preserve those
//! relationships.

use super::attributes::TerrainAttributes;

use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinWrite, VecArgs};
use std::io::Cursor;

/// Stores a mesh-local position in native world units.
#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainPosition {
    /// Native X coordinate relative to the mesh origin, in world units.
    pub x: i16,
    /// Native Y height relative to the mesh origin, in world units.
    pub y: i16,
    /// Native Z coordinate relative to the mesh origin, in world units.
    pub z: i16,
    /// Fourth component from the resource; its meaning is unknown.
    pub unknown: u16,
}

/// Stores a vertex normal in native axes with 4096 representing unit magnitude.
#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainNormal {
    /// Native X normal component in Q12 units.
    pub x: i16,
    /// Native Y normal component in Q12 units.
    pub y: i16,
    /// Native Z normal component in Q12 units.
    pub z: i16,
    /// Fourth component from the resource; its meaning is unknown.
    pub unknown: u16,
}

/// Stores raw texture coordinates before catalog-origin subtraction.
#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainUv {
    /// Horizontal coordinate in source texture-page texels.
    pub u: u8,
    /// Vertical coordinate in source texture-page texels.
    pub v: u8,
}

/// Associates a terrain face with its texture and gameplay attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainTriangle {
    /// Three vertex indices validated against the owning mesh during parsing.
    pub vertices: [u8; 3],
    /// Raw texture coordinates corresponding to the three vertices.
    pub uv: [TerrainUv; 3],
    /// Nine-bit texture index within the map family's catalog, in 0..=511.
    pub texture: u16,
    /// Gameplay attributes supplied by the face.
    pub attributes: TerrainAttributes,
}

/// Owns terrain triangles, positions, and corresponding vertex normals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainMesh {
    /// Faces whose vertex references are valid at parse completion.
    pub triangles: Vec<TerrainTriangle>,
    /// Positions in mesh-local native world units.
    pub positions: Vec<TerrainPosition>,
    /// Q12 normals corresponding to positions in the same order.
    pub normals: Vec<TerrainNormal>,
}

impl TerrainMesh {
    /// Validates the decompressed extent and resolves packed triangle fields.
    pub(super) fn decode(bytes: &[u8]) -> Result<Self> {
        let mut reader = Cursor::new(bytes);
        let triangles = usize::from(u16::read_le(&mut reader)?);
        let vertices = usize::from(u16::read_le(&mut reader)?);
        // Both counts are u16, so this expression fits usize on supported targets.
        ensure!(
            bytes.len() == 4 + 12 * triangles + 16 * vertices,
            "terrain mesh length disagrees with triangle/vertex counts"
        );
        let mut faces = Vec::with_capacity(triangles);
        for face in 0..triangles {
            let indices = <[u8; 3]>::read_le(&mut reader)?;
            ensure!(
                indices.iter().all(|index| usize::from(*index) < vertices),
                "terrain triangle {face} references a missing vertex"
            );
            let attributes = u8::read_le(&mut reader)?;
            let uv = <[TerrainUv; 3]>::read_le(&mut reader)?;
            let packed = u16::read_le(&mut reader)?;
            faces.push(TerrainTriangle {
                vertices: indices,
                uv,
                texture: packed & 0x1ff,
                attributes: TerrainAttributes::decode(attributes, packed),
            });
        }
        let positions = Vec::<TerrainPosition>::read_le_args(
            &mut reader,
            VecArgs {
                count: vertices,
                inner: (),
            },
        )?;
        let normals = Vec::<TerrainNormal>::read_le_args(
            &mut reader,
            VecArgs {
                count: vertices,
                inner: (),
            },
        )?;
        Ok(Self {
            triangles: faces,
            positions,
            normals,
        })
    }

    /// Returns the decompressed mesh bytes.
    ///
    /// Fails when the counts exceed `u16`, when the normal and position counts
    /// differ, or when a triangle references a missing vertex or uses a texture
    /// ID above 511.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let triangles =
            u16::try_from(self.triangles.len()).context("too many terrain triangles")?;
        let vertices = u16::try_from(self.positions.len()).context("too many terrain vertices")?;
        ensure!(
            self.normals.len() == self.positions.len(),
            "terrain mesh needs a normal for each position"
        );
        let mut writer = Cursor::new(Vec::with_capacity(
            4 + 12 * self.triangles.len() + 16 * self.positions.len(),
        ));
        triangles.write_le(&mut writer)?;
        vertices.write_le(&mut writer)?;
        for (face, triangle) in self.triangles.iter().enumerate() {
            ensure!(
                triangle
                    .vertices
                    .iter()
                    .all(|index| u16::from(*index) < vertices),
                "terrain triangle {face} references a missing vertex"
            );
            ensure!(
                triangle.texture <= 0x1ff,
                "terrain triangle {face} texture ID is above 511"
            );
            let (low, high) = triangle.attributes.encode();
            triangle.vertices.write_le(&mut writer)?;
            low.write_le(&mut writer)?;
            triangle.uv.write_le(&mut writer)?;
            (high | triangle.texture).write_le(&mut writer)?;
        }
        self.positions.write_le(&mut writer)?;
        self.normals.write_le(&mut writer)?;
        Ok(writer.into_inner())
    }
}
