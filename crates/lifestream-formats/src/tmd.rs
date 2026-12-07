//! Parses PSX TMD model files (`.tmd`).
//!
//! A TMD file holds a list of objects. Each object has a vertex list, a
//! normal list and a primitive list; the object table stores their offsets
//! relative to the end of the file header unless the header flags set bit
//! 0 (absolute offsets). Primitive packets start with a header of output
//! length, input length (in words), flags and mode.
//!
//! The parser reads the primitive kinds that the snowboard models use and
//! fails on other modes:
//!
//! | Mode | Flags | Primitive |
//! | --- | --- | --- |
//! | `0x31` | `1` | Gouraud-shaded triangle without texture or lighting |
//! | `0x25` | `1` | Flat-colored textured triangle without lighting |
//!
//! # Coordinate space
//!
//! Vertices and normals stay in PSX model units with Y pointing down.

use crate::Parsable;

use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinReaderExt};
use std::io::{Cursor, Read, Seek};

/// File identifier of TMD files.
const TMD_ID: u32 = 0x41;
/// Header bytes before the object table.
const HEADER_SIZE: usize = 12;
/// Bytes per object table entry.
const OBJECT_ENTRY_SIZE: usize = 28;
/// Mode of the Gouraud-shaded untextured triangle.
const MODE_GOURAUD_TRIANGLE: u8 = 0x31;
/// Mode of the flat-colored textured triangle.
const MODE_FLAT_TEXTURED_TRIANGLE: u8 = 0x25;

/// Holds the objects of a TMD file.
#[derive(Debug, Clone)]
pub struct TMD {
    /// Objects in file order.
    pub objects: Vec<TmdObject>,
}

/// Holds a TMD object.
#[derive(Debug, Clone)]
pub struct TmdObject {
    /// Vertex positions.
    pub vertices: Vec<[i16; 3]>,
    /// Normals in Q12.
    pub normals: Vec<[i16; 3]>,
    /// Primitives in file order; their vertex indices point into [`Self::vertices`].
    pub primitives: Vec<TmdPrimitive>,
    /// Scale exponent of the object; unused by the PSX library.
    pub scale: i32,
}

/// Names a TMD primitive.
#[derive(Debug, Clone)]
pub enum TmdPrimitive {
    /// Gouraud-shaded triangle without texture.
    GouraudTriangle {
        /// Vertex indices.
        vertices: [u16; 3],
        /// Vertex colors: red, green and blue.
        colors: [[u8; 3]; 3],
    },
    /// Flat-colored textured triangle.
    FlatTexturedTriangle {
        /// Vertex indices.
        vertices: [u16; 3],
        /// Texture coordinates in texels of the texture page.
        uvs: [[u8; 2]; 3],
        /// Palette position word (CBA).
        clut: u16,
        /// Texture page of the texture coordinates.
        page: TexturePage,
        /// Color that modulates the texture: red, green and blue.
        color: [u8; 3],
    },
}

/// PlayStation texture page selected by a texture page word (TSB).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexturePage {
    /// Page column in 64-word VRAM steps; word bits 0 to 3.
    pub x: u8,
    /// Page row in 256-line VRAM steps; word bit 4.
    pub y: u8,
    /// Blend of semitransparent texels; word bits 5 and 6.
    pub blend: PageBlend,
    /// Texel color depth; word bits 7 and 8.
    pub depth: TextureDepth,
}

impl TexturePage {
    /// Decodes a texture page word.
    pub fn from_word(word: u16) -> Self {
        Self {
            x: (word & 0xf) as u8,
            y: ((word >> 4) & 1) as u8,
            blend: match (word >> 5) & 3 {
                0 => PageBlend::Half,
                1 => PageBlend::Additive,
                2 => PageBlend::Subtractive,
                _ => PageBlend::QuarterAdditive,
            },
            depth: match (word >> 7) & 3 {
                0 => TextureDepth::Indexed4,
                1 => TextureDepth::Indexed8,
                2 => TextureDepth::Direct15,
                _ => TextureDepth::Reserved,
            },
        }
    }
}

/// Blend of a texture page's semitransparent texels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageBlend {
    /// Averages the texel and the scene.
    Half,
    /// Adds the texel to the scene.
    Additive,
    /// Subtracts the texel from the scene.
    Subtractive,
    /// Adds a quarter of the texel to the scene.
    QuarterAdditive,
}

/// Texel color depth of a texture page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureDepth {
    /// Four-bit palette indices.
    Indexed4,
    /// Eight-bit palette indices.
    Indexed8,
    /// Fifteen-bit direct colors.
    Direct15,
    /// The reserved fourth selector.
    Reserved,
}

/// Object table entry.
#[derive(BinRead)]
#[br(little)]
struct ObjectEntry {
    /// Vertex list offset.
    vertex_top: u32,
    vertex_count: u32,
    /// Normal list offset.
    normal_top: u32,
    normal_count: u32,
    /// Primitive list offset.
    primitive_top: u32,
    primitive_count: u32,
    /// Scale exponent.
    scale: i32,
}

/// Gouraud triangle packet.
#[derive(BinRead)]
#[br(little)]
struct GouraudPacket {
    /// Colors with the mode or a padding byte.
    colors: [[u8; 4]; 3],
    /// Vertex indices and a padding word.
    vertices: [u16; 4],
}

/// Flat textured triangle packet.
#[derive(BinRead)]
#[br(little)]
struct FlatTexturedPacket {
    /// First texture coordinate.
    uv0: [u8; 2],
    /// Palette position.
    clut: u16,
    /// Second texture coordinate.
    uv1: [u8; 2],
    /// Texture page.
    tpage: u16,
    /// Third texture coordinate.
    uv2: [u8; 2],
    /// Padding.
    _pad: u16,
    /// Color and a padding byte.
    color: [u8; 4],
    /// Vertex indices and a padding word.
    vertices: [u16; 4],
}

impl Parsable for TMD {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("tmd")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        let mut cursor = Cursor::new(bytes.as_slice());
        let id: u32 = cursor.read_le()?;
        ensure!(id == TMD_ID, "TMD identifier {id:#x}");
        let flags: u32 = cursor.read_le()?;
        let count: u32 = cursor.read_le()?;
        // Offsets count from the object table unless bit 0 makes them absolute.
        let base = if flags & 1 == 0 { HEADER_SIZE } else { 0 };
        let objects = (0..count as usize)
            .map(|index| {
                cursor.set_position((HEADER_SIZE + index * OBJECT_ENTRY_SIZE) as u64);
                let entry: ObjectEntry = cursor.read_le()?;
                read_object(&bytes, base, &entry).with_context(|| format!("TMD object {index}"))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { objects })
    }
}

/// Reads an object's vertices, normals and primitives.
fn read_object(bytes: &[u8], base: usize, entry: &ObjectEntry) -> Result<TmdObject> {
    let points = |top: u32, count: u32| -> Result<Vec<[i16; 3]>> {
        let start = base + top as usize;
        let mut cursor = Cursor::new(
            bytes
                .get(start..start + count as usize * 8)
                .context("point list out of range")?,
        );
        (0..count)
            .map(|_| {
                let [x, y, z, _]: [i16; 4] = cursor.read_le()?;
                Ok([x, y, z])
            })
            .collect()
    };
    let vertices = points(entry.vertex_top, entry.vertex_count)?;
    let normals = points(entry.normal_top, entry.normal_count)?;
    let mut offset = base + entry.primitive_top as usize;
    let mut primitives = Vec::with_capacity(entry.primitive_count as usize);
    for _ in 0..entry.primitive_count {
        let header = bytes
            .get(offset..offset + 4)
            .context("primitive out of range")?;
        let input_words = usize::from(header[1]);
        let flags = header[2];
        let mode = header[3];
        let packet = bytes
            .get(offset + 4..offset + 4 + input_words * 4)
            .context("primitive packet out of range")?;
        let mut cursor = Cursor::new(packet);
        let primitive = match (mode, flags) {
            (MODE_GOURAUD_TRIANGLE, 1) => {
                let packet: GouraudPacket = cursor.read_le()?;
                TmdPrimitive::GouraudTriangle {
                    vertices: [packet.vertices[0], packet.vertices[1], packet.vertices[2]],
                    colors: packet.colors.map(|[r, g, b, _]| [r, g, b]),
                }
            }
            (MODE_FLAT_TEXTURED_TRIANGLE, 1) => {
                let packet: FlatTexturedPacket = cursor.read_le()?;
                TmdPrimitive::FlatTexturedTriangle {
                    vertices: [packet.vertices[0], packet.vertices[1], packet.vertices[2]],
                    uvs: [packet.uv0, packet.uv1, packet.uv2],
                    clut: packet.clut,
                    page: TexturePage::from_word(packet.tpage),
                    color: [packet.color[0], packet.color[1], packet.color[2]],
                }
            }
            _ => bail!("TMD primitive mode {mode:#x} with flags {flags:#x}"),
        };
        for index in match &primitive {
            TmdPrimitive::GouraudTriangle { vertices, .. }
            | TmdPrimitive::FlatTexturedTriangle { vertices, .. } => vertices,
        } {
            ensure!(
                usize::from(*index) < vertices.len(),
                "primitive vertex {index} out of range"
            );
        }
        primitives.push(primitive);
        offset += 4 + input_words * 4;
    }
    Ok(TmdObject {
        vertices,
        normals,
        primitives,
        scale: entry.scale,
    })
}
