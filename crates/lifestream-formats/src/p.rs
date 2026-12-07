//! Parser for FF7 model geometry files (`.p`).
//!
//! `.p` files store the polygon mesh data for a single part of an FF7 field
//! model (typically one joint's visual geometry). The binary layout is:
//!
//! 1. A header with counts for vertices, normals, UVs, materials, meshes, etc.
//! 2. Vertex positions and normals as `VectorF32` arrays
//! 3. UV coordinates as `Coordinate` (f32 pairs)
//! 4. Per-polygon and per-vertex `Color` values (BGRA order)
//! 5. `Polygon` triangle definitions referencing vertex/normal indices
//! 6. `Material` entries with blend modes and texture references
//! 7. `Mesh` ranges that group polygons into draw calls
//!
//! File extensions are `.p` or `.pNN` (e.g. `.p00`, `.p01`).
//!
//! [`MeshFile`] is the lossless layer: it keeps every header word, record
//! word, and array and writes the file back byte for byte. [`P`] is the
//! consumer view built from it.

use crate::common::geometry::{Coordinate, VectorF32};
use crate::common::image::Color;
use crate::Parsable;
use anyhow::{bail, Result};
use binrw::{binrw, BinRead, BinWrite};
use log::trace;
use std::io::Cursor;

/// A FF7 model (.p) containing geometry and material information.
#[derive(Debug)]
pub struct P {
    /// Vertex positions in model space.
    pub vertices: Vec<VectorF32>,
    /// Vertex normals in model space.
    pub normals: Vec<VectorF32>,
    /// Source vertex IDs that the exporter appends, one per vertex.
    pub normal_indices: Vec<u32>,
    /// Mesh draw ranges into polygon and vertex buffers.
    pub meshes: Vec<Mesh>,
    /// Polygon definitions referencing vertices and normals.
    pub polygons: Vec<Polygon>,
    /// Per-polygon colors.
    pub polygon_colors: Vec<Color>,
    /// Per-vertex colors.
    pub vertex_colors: Vec<Color>,
    /// UV coordinates for textured polygons.
    pub uv_coordinates: Vec<Coordinate>,
    /// Material definitions for mesh rendering.
    pub materials: Vec<Material>,
}

/// Mesh file with every header word and record word, as stored.
///
/// The counts of the header derive from the arrays. The pointer block keeps
/// the words that the loader replaces, so the file writes back byte for byte.
#[binrw]
#[derive(Debug)]
pub struct MeshFile {
    /// Format version; the PC loader accepts only 1.
    pub version: u32,
    /// Constructor word, 1 in every field file.
    pub constructor_word: u32,
    /// Vertex layout: 0 normal vertices, 1 colored vertices, 2 transformed colored vertices.
    pub vertex_type: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(vertices.len()))]
    vertex_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(normals.len()))]
    normal_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(unknown_12.len()))]
    unknown_12_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(uv_coordinates.len()))]
    uv_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(vertex_colors.len()))]
    vertex_color_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(edges.len()))]
    edge_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(triangles.len()))]
    triangle_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(unknown_24.len()))]
    unknown_24_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(unknown_3.len()))]
    unknown_3_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(materials.len()))]
    material_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(groups.len()))]
    group_count: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(boxes.len()))]
    box_count: u32,
    #[br(temp)]
    #[bw(calc = u32::from(source_vertices.is_some()))]
    has_source_vertices: u32,
    /// Header words `+40` to `+7F`. They hold array addresses that the
    /// exporter saved and the loader replaces, except word 14 (`+78`), the
    /// vertex-buffer retention selector (0 in every field file).
    pub pointer_block: [u32; 16],
    /// Vertex positions in native model units.
    #[br(count = vertex_count)]
    pub vertices: Vec<VectorF32>,
    /// Normal vectors.
    #[br(count = normal_count)]
    pub normals: Vec<VectorF32>,
    /// Records of 12 bytes with unknown meaning; empty in every field file.
    #[br(count = unknown_12_count)]
    pub unknown_12: Vec<[u8; 12]>,
    /// Texture coordinates.
    #[br(count = uv_count)]
    pub uv_coordinates: Vec<Coordinate>,
    /// Vertex colors in BGRA order.
    #[br(count = vertex_color_count)]
    pub vertex_colors: Vec<Color>,
    /// Polygon colors in BGRA order, one per triangle.
    #[br(count = triangle_count)]
    #[bw(assert(polygon_colors.len() == triangles.len(), "a mesh needs one polygon color per triangle"))]
    pub polygon_colors: Vec<Color>,
    /// Edges as pairs of source vertex indexes.
    #[br(count = edge_count)]
    pub edges: Vec<[u16; 2]>,
    /// Triangle records.
    #[br(count = triangle_count)]
    pub triangles: Vec<TriangleRecord>,
    /// Records of 24 bytes with unknown meaning; empty in every field file.
    #[br(count = unknown_24_count)]
    pub unknown_24: Vec<[u8; 24]>,
    /// Records of 3 bytes with unknown meaning; empty in every field file.
    #[br(count = unknown_3_count)]
    pub unknown_3: Vec<[u8; 3]>,
    /// Render-state records; group `i` uses material `i`.
    #[br(count = material_count)]
    pub materials: Vec<MaterialRecord>,
    /// Group records.
    #[br(count = group_count)]
    pub groups: Vec<GroupRecord>,
    /// Bounding boxes: a leading word, the maximum corner, and the minimum corner.
    #[br(count = box_count)]
    pub boxes: Vec<(u32, VectorF32, VectorF32)>,
    /// Source vertex IDs that the exporter appends, one per vertex.
    #[br(if(has_source_vertices != 0), count = vertex_count)]
    #[bw(assert(source_vertices.as_ref().is_none_or(|ids| ids.len() == vertices.len()), "a mesh needs one source vertex ID per vertex"))]
    pub source_vertices: Option<Vec<u32>>,
}

/// Triangle record of a mesh file.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct TriangleRecord {
    /// Leading word; 0 in every field file.
    pub leading: u16,
    /// Vertex indexes, local to the vertex range of the triangle's group.
    pub vertices: [u16; 3],
    /// Normal indexes.
    pub normals: [u16; 3],
    /// Edge indexes in files with edges; leftover words in the eight field files without edges.
    pub edges: [u16; 3],
    /// Trailing word that the exporter leaves; its readers are under research.
    pub trailing: u32,
}

/// Render-state record of a mesh file, 25 words.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct MaterialRecord {
    /// Constructor word, 1 in every field file.
    pub constructor_word: u32,
    /// Direct3D instruction-emission gate.
    pub emit: u32,
    /// State values; bit `0x2` enables texturing.
    pub state_values: u32,
    /// State update mask.
    pub state_updates: u32,
    /// Index into the texture list of the owning RSD.
    pub texture_index: u32,
    /// Bound texture address; binding replaces it.
    pub texture_address: u32,
    /// Source texture metadata that the converter copies; zero in field files.
    pub source_texture: [u32; 3],
    /// Shading selector: 1 flat, 2 smooth.
    pub shading_mode: u32,
    /// Packed ambient-light state.
    pub ambient_state: u32,
    /// Unused word, 0 in field files.
    pub unused_0x2c: u32,
    /// Direct3D light-material address; the loader replaces it.
    pub light_material_address: u32,
    /// Source and destination blend factors.
    pub blend_factors: [u32; 2],
    /// Constructor word, 2 in every field file.
    pub constructor_word_2: u32,
    /// Alpha-test reference.
    pub alpha_reference: u32,
    /// Blend mode; see [`MaterialBlendMode`].
    pub blend_mode: u32,
    /// CPU triangle-emission and depth-sort selector.
    pub cpu_sort: u32,
    /// Per-vertex CPU buffer request.
    pub cpu_vertex_buffer: u32,
    /// Unused words, 0 in field files.
    pub unused_0x50: [u32; 3],
    /// Replacement alpha for texels with source alpha `0xFE`; the low byte applies.
    pub vertex_alpha: u32,
    /// Unused word, 0 in field files.
    pub unused_0x60: u32,
}

/// Group record of a mesh file, 14 words.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct GroupRecord {
    /// Source color kind: 0 constant, 1 vertex colors, 2 texture, 3 constant and texture, 4 vertex colors and texture.
    pub color_kind: u32,
    /// First triangle of the group.
    pub polygon_start: u32,
    /// Number of triangles.
    pub polygon_count: u32,
    /// First vertex of the group; triangle vertex indexes are relative to it.
    pub vertex_start: u32,
    /// Number of vertices.
    pub vertex_count: u32,
    /// Edge start word that the exporter writes; its readers are under research.
    pub edge_start: u32,
    /// Unused words, 0 in field files.
    pub unused_0x18: [u32; 5],
    /// First texture coordinate of the group.
    pub uv_start: u32,
    /// Texture presence flag.
    pub has_texture: u32,
    /// Copy of the material's texture-list index.
    pub texture_index: u32,
}

impl MeshFile {
    /// Returns the bytes of the mesh file.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        self.write_le(&mut cursor)?;
        Ok(cursor.into_inner())
    }
}

impl Parsable for MeshFile {
    fn is_supported_file_extension(ext: &str) -> bool {
        P::is_supported_file_extension(ext)
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        Ok(Self::read_le(reader)?)
    }
}

/// A single triangle polygon with vertex and normal indices.
#[derive(Debug)]
pub struct Polygon {
    /// Indices into the `vertices` array.
    pub vertex_indices: [u16; 3],
    /// Indices into the `normals` array.
    pub normal_indices: [u16; 3],
}

/// Material parameters referenced by meshes.
#[derive(Debug)]
pub struct Material {
    /// Index into the owning texture list when the material is textured.
    pub texture: Option<u32>,
    /// Render states that the material sets when it draws; the others keep the state of the pass.
    pub updates: MaterialUpdates,
    /// Shading of the material's triangles.
    pub shading: MaterialShading,
    /// Blending operation selected by the material.
    pub blend_mode: MaterialBlendMode,
    /// Alpha that replaces texels with decoded alpha `0xfe` when the material uploads its texture.
    ///
    /// `None` keeps those texels. Battle materials store `0x80` with
    /// [`MaterialBlendMode::AlphaHalf`] and `0xff` with [`MaterialBlendMode::Disabled`].
    pub texel_alpha: Option<u8>,
}

/// Lists the render states that a material sets when it draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialUpdates {
    /// Sets the texture.
    pub texture: bool,
    /// Sets the blend from [`Material::blend_mode`].
    pub blend: bool,
    /// Sets the depth test.
    pub depth_test: bool,
    /// Sets depth writes.
    pub depth_write: bool,
    /// Sets the shading.
    pub shading: bool,
}

/// Selects how a material shades its triangles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialShading {
    /// Raw `1`: each triangle takes the color of its first corner.
    Flat,
    /// Raw `2`: corner colors interpolate across the triangle.
    Smooth,
    /// Another raw selector, whose shading is not known.
    Other(u32),
}

/// Blend modes used by `.p` materials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialBlendMode {
    /// Raw `0`: standard alpha blending with constant alpha `0x80`.
    AlphaHalf = 0,
    /// Raw `1`: additive blending with constant alpha `0x80`.
    AddHalf = 1,
    /// Raw `2`: inverse-source additive blending with constant alpha `0xff`.
    InverseSourceAdd = 2,
    /// Raw `3`: additive blending with constant alpha `0x40`.
    AddQuarter = 3,
    /// Raw `4`: blending disabled with constant alpha `0xff`.
    Disabled = 4,
}

impl MaterialBlendMode {
    /// Returns the blend mode of a raw word, or `None` for unknown words.
    pub fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::AlphaHalf),
            1 => Some(Self::AddHalf),
            2 => Some(Self::InverseSourceAdd),
            3 => Some(Self::AddQuarter),
            4 => Some(Self::Disabled),
            _ => None,
        }
    }
}

/// Mesh ranges into shared vertex and polygon buffers.
#[derive(Debug, Clone)]
pub struct Mesh {
    /// Starting index into the polygon array.
    pub polygon_start_index: u32,
    /// Number of polygons in this mesh.
    pub polygon_count: u32,
    /// Starting index into the vertex array.
    pub vertex_start_index: u32,
    /// Number of vertices in this mesh.
    pub vertex_count: u32,
    /// Starting index into the UV coordinate array.
    pub uv_coordinate_start_index: u32,
    /// Index into the material texture list when the mesh is textured.
    pub texture: Option<u32>,
}

impl Parsable for P {
    fn is_supported_file_extension(ext: &str) -> bool {
        match ext.as_bytes() {
            [b'p'] => true,
            [b'p', d1, d2] => d1.is_ascii_digit() && d2.is_ascii_digit(),
            _ => false,
        }
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let file = MeshFile::read_le(reader)?;
        trace!("{:?}", file.version);
        if file.version != 1 {
            bail!("mesh version {} is not 1", file.version);
        }
        let vertex_count = file.vertices.len();
        let mut polygons = Vec::with_capacity(file.triangles.len());
        for triangle in &file.triangles {
            if let Some(index) = triangle
                .vertices
                .iter()
                .find(|index| usize::from(**index) >= vertex_count)
            {
                bail!("Invalid vertex index in polygon: {index} >= {vertex_count}");
            }
            polygons.push(Polygon {
                vertex_indices: triangle.vertices,
                normal_indices: triangle.normals,
            });
        }
        let mut materials = Vec::with_capacity(file.materials.len());
        for material in &file.materials {
            let Some(blend_mode) = MaterialBlendMode::from_raw(material.blend_mode) else {
                bail!("unknown material blend mode {}", material.blend_mode);
            };
            let updates = material.state_updates;
            materials.push(Material {
                texture: (material.state_values & 0x2 != 0).then_some(material.texture_index),
                updates: MaterialUpdates {
                    texture: updates & 0x2 != 0,
                    blend: updates & 0x400 != 0,
                    depth_test: updates & 0x8000 != 0,
                    depth_write: updates & 0x10000 != 0,
                    shading: updates & 0x20000 != 0,
                },
                shading: match material.shading_mode {
                    1 => MaterialShading::Flat,
                    2 => MaterialShading::Smooth,
                    other => MaterialShading::Other(other),
                },
                blend_mode,
                // A negative word keeps the texels; otherwise its low byte applies.
                texel_alpha: (material.vertex_alpha as i32 >= 0)
                    .then(|| material.vertex_alpha.to_le_bytes()[0]),
            });
        }
        let meshes = file
            .groups
            .iter()
            .map(|group| Mesh {
                polygon_start_index: group.polygon_start,
                polygon_count: group.polygon_count,
                vertex_start_index: group.vertex_start,
                vertex_count: group.vertex_count,
                uv_coordinate_start_index: group.uv_start,
                texture: (group.has_texture > 0).then_some(group.texture_index),
            })
            .collect();
        Ok(Self {
            vertices: file.vertices,
            normals: file.normals,
            normal_indices: file.source_vertices.unwrap_or_default(),
            meshes,
            polygons,
            polygon_colors: file.polygon_colors,
            vertex_colors: file.vertex_colors,
            uv_coordinates: file.uv_coordinates,
            materials,
        })
    }
}
