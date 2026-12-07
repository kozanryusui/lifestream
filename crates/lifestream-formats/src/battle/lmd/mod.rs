//! Parses loose battle meshes and checks their vertex references.
//!
//! Resource loaders select layout-zero LMD geometry for effects, shadows and
//! selection markers. Binary resources and hexadecimal word arrays use the same
//! face parser. Coordinates, texture controls and colors stay in source units.
//!
//! [`LmdMesh::to_bytes`] writes binary geometry and [`LmdMesh::to_text`] the
//! word array form. Both write the vertex slots and triangle padding as zero,
//! which every stock file stores.

mod displacement;
mod text;

pub use displacement::LmdDisplacement;

use crate::Parsable;

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek, SeekFrom};

/// Supplies native geometry from a layout-zero LMD resource.
#[derive(Debug)]
pub struct LmdMesh {
    /// Source positions in native model units and native XYZ axes.
    pub vertices: Vec<[i16; 3]>,
    /// Source textured triangles with zero-based vertex indices.
    pub textured_triangles: Vec<LmdTexturedFace<3>>,
    /// Source textured quads with zero-based vertex indices.
    pub textured_quads: Vec<LmdTexturedFace<4>>,
    /// Source triangle faces with checked zero-based vertex indices.
    pub triangles: Vec<LmdFace<3>>,
    /// Source quad faces with checked zero-based vertex indices.
    pub quads: Vec<LmdFace<4>>,
    /// Source group flags used by material selection.
    pub flags: u16,
}

/// Supplies a face's vertex references and source color controls.
///
/// `VERTICES` is three for triangles and four for quads.
#[derive(Debug)]
pub struct LmdFace<const VERTICES: usize> {
    /// Zero-based indices into the owning [`LmdMesh::vertices`] list.
    pub vertices: [usize; VERTICES],
    /// Source vertex RGB and control bytes in matching vertex order.
    pub colors: [LmdColor; VERTICES],
}

/// Supplies a textured face's references and texture controls.
///
/// `VERTICES` is three for triangles and four for quads. Material consumers
/// interpret the intensity and mode according to the resource's render role.
#[derive(Debug)]
pub struct LmdTexturedFace<const VERTICES: usize> {
    /// Zero-based indices into the owning [`LmdMesh::vertices`] list.
    pub vertices: [usize; VERTICES],
    /// Source U/V pairs in texture-page pixels, in vertex order.
    pub uv: [[u8; 2]; VERTICES],
    /// Source packed palette coordinate, with X in bits 0..5 and Y in bits 6..15.
    pub clut: u16,
    /// Source intensity byte interpreted by the material consumer.
    pub intensity: u8,
    /// Source texture or polygon mode byte interpreted by the material consumer.
    pub mode: u8,
}

/// Reads a layout-zero textured triangle.
#[derive(BinRead)]
#[br(little)]
struct TexturedTriangle {
    /// Source vertex byte offsets, divided by eight during conversion.
    vertices: [u16; 3],
    /// Source intensity byte.
    intensity: u8,
    /// Source texture or polygon mode byte.
    mode: u8,
    /// First vertex U/V in texture-page pixels.
    first_uv: [u8; 2],
    /// Source packed palette coordinate.
    clut: u16,
    /// Remaining vertex U/V pairs in texture-page pixels.
    remaining_uv: [[u8; 2]; 2],
}

/// Reads a layout-zero textured quad.
#[derive(BinRead)]
#[br(little)]
struct TexturedQuad {
    /// Source vertex byte offsets, divided by eight during conversion.
    vertices: [u16; 4],
    /// First vertex U/V in texture-page pixels.
    first_uv: [u8; 2],
    /// Source packed palette coordinate.
    clut: u16,
    /// Remaining vertex U/V pairs in texture-page pixels.
    remaining_uv: [[u8; 2]; 3],
    /// Source intensity byte.
    intensity: u8,
    /// Source texture or polygon mode byte.
    mode: u8,
}

/// Supplies a source vertex color and polygon control byte.
#[derive(BinRead, Debug)]
#[br(little)]
pub struct LmdColor {
    /// Source red, green and blue channels, each from zero through 255.
    pub rgb: [u8; 3],
    /// Source mode byte; bit `0x02` enables the group blend selection.
    pub control: u8,
}

/// Reads a native vertex before discarding its unused source slot.
#[derive(BinRead)]
#[br(little)]
struct Vertex {
    /// Source XYZ position in native model units.
    position: [i16; 3],
    /// Source slot ignored by the mesh decoder.
    _slot: u16,
}

/// Reads source byte-offset indices and face colors.
///
/// `VERTICES` supplies the source polygon's vertex count.
#[derive(BinRead)]
#[br(little)]
struct Face<const VERTICES: usize> {
    /// Source vertex byte offsets, divided by eight during conversion.
    vertices: [u16; VERTICES],
    /// Source triangle padding; quads have no padding at this position.
    #[br(if(VERTICES == 3))]
    _padding: u16,
    /// Source color controls in vertex order.
    colors: [LmdColor; VERTICES],
}

impl Parsable for LmdMesh {
    /// Recognizes loose mesh names whose resource role selects LMD framing.
    fn is_supported_file_name(filename: &str) -> bool {
        let name = filename.to_ascii_lowercase();
        name.ends_with(".lmd") || matches!(name.as_str(), "kage.dat" | "mark.dat")
    }

    /// Reads binary geometry or a hexadecimal word array with bounded face groups.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{') {
            bytes = text::decode(&bytes)?;
        }
        read_mesh(&mut Cursor::new(bytes))
    }
}

impl LmdMesh {
    /// Returns the binary bytes of the mesh in layout zero.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let offset = |index: usize| -> Result<[u8; 2]> {
            Ok(
                u16::try_from(index.checked_mul(8).context("LMD vertex offset overflow")?)?
                    .to_le_bytes(),
            )
        };
        out.extend_from_slice(&u32::try_from(8 * self.vertices.len())?.to_le_bytes());
        for [x, y, z] in &self.vertices {
            for value in [*x, *y, *z, 0] {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        out.extend_from_slice(&u16::try_from(self.textured_triangles.len())?.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        for face in &self.textured_triangles {
            for index in face.vertices {
                out.extend_from_slice(&offset(index)?);
            }
            let [first, second, third] = face.uv;
            out.extend_from_slice(&[face.intensity, face.mode]);
            out.extend_from_slice(&first);
            out.extend_from_slice(&face.clut.to_le_bytes());
            out.extend_from_slice(&second);
            out.extend_from_slice(&third);
        }
        out.extend_from_slice(&u32::try_from(self.textured_quads.len())?.to_le_bytes());
        for face in &self.textured_quads {
            for index in face.vertices {
                out.extend_from_slice(&offset(index)?);
            }
            let [first, second, third, fourth] = face.uv;
            out.extend_from_slice(&first);
            out.extend_from_slice(&face.clut.to_le_bytes());
            out.extend_from_slice(&second);
            out.extend_from_slice(&third);
            out.extend_from_slice(&fourth);
            out.extend_from_slice(&[face.intensity, face.mode]);
        }
        out.extend_from_slice(&u32::try_from(self.triangles.len())?.to_le_bytes());
        for face in &self.triangles {
            for index in face.vertices {
                out.extend_from_slice(&offset(index)?);
            }
            out.extend_from_slice(&[0, 0]);
            for color in &face.colors {
                out.extend_from_slice(&color.rgb);
                out.push(color.control);
            }
        }
        out.extend_from_slice(&u32::try_from(self.quads.len())?.to_le_bytes());
        for face in &self.quads {
            for index in face.vertices {
                out.extend_from_slice(&offset(index)?);
            }
            for color in &face.colors {
                out.extend_from_slice(&color.rgb);
                out.push(color.control);
            }
        }
        Ok(out)
    }

    /// Returns the word array text of the mesh: CRLF lines of five `0x%08x` words in braces.
    pub fn to_text(&self) -> Result<String> {
        let bytes = self.to_bytes()?;
        ensure!(bytes.len() % 4 == 0, "LMD bytes do not fill whole words");
        let words: Vec<String> = bytes
            .chunks_exact(4)
            .filter_map(|word| <[u8; 4]>::try_from(word).ok())
            .map(|word| format!("0x{:08x}", u32::from_le_bytes(word)))
            .collect();
        let mut out = String::from("{\r\n\t");
        for (index, word) in words.iter().enumerate() {
            out.push_str(word);
            if index + 1 < words.len() {
                out.push_str(match (index + 1) % 5 {
                    0 => ", \r\n\t",
                    _ => ", ",
                });
            }
        }
        out.push_str("\r\n};\r\n");
        Ok(out)
    }
}

/// Reads layout-zero face groups and requires the resource to end after geometry.
///
/// `R` is a reader positioned at the resource's vertex-byte count.
pub(super) fn read_mesh<R: Read + Seek>(reader: &mut R) -> Result<LmdMesh> {
    let start = reader.stream_position()?;
    let end = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(start))?;
    let vertex_bytes = u32::read_le(reader)?;
    ensure!(vertex_bytes % 8 == 0, "LMD vertex bytes are not aligned");
    let vertices = read_records::<Vertex, _>(reader, vertex_bytes / 8, 8, end)?
        .into_iter()
        .map(|vertex| vertex.position)
        .collect::<Vec<_>>();
    let triangle_count = u16::read_le(reader)?;
    let flags = u16::read_le(reader)?;
    let textured_triangles =
        read_records::<TexturedTriangle, _>(reader, u32::from(triangle_count), 16, end)?
            .into_iter()
            .map(|face| {
                let [second, third] = face.remaining_uv;
                Ok(LmdTexturedFace {
                    vertices: vertex_indices(face.vertices, vertices.len())?,
                    uv: [face.first_uv, second, third],
                    clut: face.clut,
                    intensity: face.intensity,
                    mode: face.mode,
                })
            })
            .collect::<Result<Vec<_>>>()?;
    let quad_count = u32::read_le(reader)?;
    let textured_quads = read_records::<TexturedQuad, _>(reader, quad_count, 20, end)?
        .into_iter()
        .map(|face| {
            let [second, third, fourth] = face.remaining_uv;
            Ok(LmdTexturedFace {
                vertices: vertex_indices(face.vertices, vertices.len())?,
                uv: [face.first_uv, second, third, fourth],
                clut: face.clut,
                intensity: face.intensity,
                mode: face.mode,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let triangle_count = u32::read_le(reader)?;
    let triangles = read_records::<Face<3>, _>(reader, triangle_count, 20, end)?
        .into_iter()
        .map(|face| {
            Ok(LmdFace {
                vertices: vertex_indices(face.vertices, vertices.len())?,
                colors: face.colors,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let quad_count = u32::read_le(reader)?;
    let quads = read_records::<Face<4>, _>(reader, quad_count, 24, end)?
        .into_iter()
        .map(|face| {
            Ok(LmdFace {
                vertices: vertex_indices(face.vertices, vertices.len())?,
                colors: face.colors,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(reader.stream_position()? == end, "LMD has trailing bytes");
    Ok(LmdMesh {
        vertices,
        textured_triangles,
        textured_quads,
        triangles,
        quads,
        flags,
    })
}

/// Reads a record group whose source byte size fits within the resource.
///
/// `T` is a binary record with no read arguments. `R` is the resource reader,
/// whose record group must end within the supplied byte boundary.
fn read_records<T: for<'a> BinRead<Args<'a> = ()>, R: Read + Seek>(
    reader: &mut R,
    count: u32,
    stride: u64,
    end: u64,
) -> Result<Vec<T>> {
    let bytes = u64::from(count)
        .checked_mul(stride)
        .context("LMD group size overflow")?;
    let remaining = end
        .checked_sub(reader.stream_position()?)
        .context("LMD cursor exceeds resource")?;
    ensure!(bytes <= remaining, "LMD record group exceeds resource");
    let count = usize::try_from(count)?;
    let mut records = Vec::new();
    records.try_reserve_exact(count)?;
    for _ in 0..count {
        records.push(T::read_le(reader)?);
    }
    Ok(records)
}

/// Converts aligned source byte offsets to indices within the owning vertex list.
///
/// `VERTICES` supplies the source polygon's vertex count.
fn vertex_indices<const VERTICES: usize>(
    source: [u16; VERTICES],
    count: usize,
) -> Result<[usize; VERTICES]> {
    let mut indices = [0; VERTICES];
    for (target, offset) in indices.iter_mut().zip(source) {
        ensure!(offset % 8 == 0, "LMD vertex offset is not aligned");
        let index = usize::from(offset / 8);
        ensure!(index < count, "LMD face references a missing vertex");
        *target = index;
    }
    Ok(indices)
}
