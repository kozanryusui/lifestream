//! Writes and reads LMD meshes: a `<name>.lmesh` text table per LMD resource.
//!
//! ```text
//! lmesh 1
//! texture_page 13 2 4
//! v 120 -40 0
//! tq 0 1 2 3 0 0 63 0 0 63 63 63 0x7808 128 0
//! t 4 5 6 0x80808030 0x80808000 0x80808000
//! ```
//!
//! | Record | Value |
//! | --- | --- |
//! | `lmesh 1` | Header |
//! | `texture_page x y depth [flag...]` | Group flags of the textured faces: texture page X in units of 64 frame buffer words (0 to 15), Y in units of 256 lines (0 to 3), bits per pixel (`4`, `8`, `16`, or `reserved` for depth mode 3), and the names `unknown_6`, `unknown_9` to `unknown_15` of the other set bits |
//! | `storage text_words` | The native file is the brace-delimited word array text; default binary |
//! | `v x y z` | Vertex in native model units |
//! | `tt v0 v1 v2 u0 v0 u1 v1 u2 v2 clut intensity mode` | Textured triangle: vertex indexes, texture coordinates in page pixels, packed palette location, intensity, mode |
//! | `tq v0 v1 v2 v3 u0 v0 u1 v1 u2 v2 u3 v3 clut intensity mode` | Textured quad |
//! | `t v0 v1 v2 c0 c1 c2` | Colored triangle; colors are `0xRRGGBBCC` with the control byte last |
//! | `q v0 v1 v2 v3 c0 c1 c2 c3` | Colored quad |
//!
//! The file writes each primitive kind in this order; the order of records
//! of the same kind is kept. Counts derive from the records.

use crate::asset::named::Bits;
use crate::asset::reader::{parse_number, records};
use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::Result;
use lifestream_formats::battle::{LmdColor, LmdFace, LmdMesh, LmdTexturedFace};
use std::fmt::Write;

/// Header line of the file.
const HEADER: &str = "lmesh 1";

/// Group flag bits of the texture page X.
const PAGE_X: u16 = 0x000F;
/// Shift of the texture page Y, two bits.
const PAGE_Y_SHIFT: u16 = 4;
/// Shift of the depth mode, two bits.
const DEPTH_SHIFT: u16 = 7;
/// Depth tokens by depth mode: bits per pixel, and mode 3 without a known depth.
const DEPTHS: [&str; 4] = ["4", "8", "16", "reserved"];
/// Group flag bits outside the texture page fields; they have no known effect.
const OTHER_FLAGS: u16 = 0xFE40;
/// Names of the group flag bits; [`OTHER_FLAGS`] selects the bits that the names cover.
const GROUP_FLAGS: Bits = Bits {
    names: &[],
    width: 16,
};

/// Returns the text of the `texture_page` record of the group flags.
fn texture_page_text(flags: u16) -> String {
    let mut out = format!(
        "texture_page {} {} {}",
        flags & PAGE_X,
        flags >> PAGE_Y_SHIFT & 3,
        DEPTHS[usize::from(flags >> DEPTH_SHIFT & 3)]
    );
    for name in GROUP_FLAGS.set_names(u32::from(flags & OTHER_FLAGS)) {
        let _ = write!(out, " {name}");
    }
    out
}

/// Returns the group flags of the tokens after `texture_page`.
fn parse_texture_page(tokens: &[&str]) -> Option<u16> {
    let [x, y, depth, names @ ..] = tokens else {
        return None;
    };
    let x = parse_number::<u16>(x).filter(|x| *x <= PAGE_X)?;
    let y = parse_number::<u16>(y).filter(|y| *y <= 3)?;
    let depth = DEPTHS.iter().position(|name| name == depth)? as u16;
    let other = names.iter().try_fold(0, |value, name| {
        let bit = GROUP_FLAGS.bit(name)?;
        (OTHER_FLAGS & 1 << bit != 0).then_some(value | 1 << bit)
    })?;
    Some(x | y << PAGE_Y_SHIFT | depth << DEPTH_SHIFT | other)
}

/// Returns the text of a color and its control byte.
fn color_text(color: &LmdColor) -> String {
    let [r, g, b] = color.rgb;
    format!("0x{r:02x}{g:02x}{b:02x}{:02x}", color.control)
}

/// Returns the color of a `0xRRGGBBCC` text.
fn parse_color(text: &str) -> Option<LmdColor> {
    let value = u32::from_str_radix(text.strip_prefix("0x")?, 16).ok()?;
    let [control, b, g, r] = value.to_le_bytes();
    Some(LmdColor {
        rgb: [r, g, b],
        control,
    })
}

/// Returns the text of a mesh; `text_words` says whether the native file is word array text.
pub fn render(mesh: &LmdMesh, text_words: bool) -> String {
    let mut out = format!("{HEADER}\n{}\n", texture_page_text(mesh.flags));
    if text_words {
        out.push_str("storage text_words\n");
    }
    for [x, y, z] in &mesh.vertices {
        let _ = writeln!(out, "v {x} {y} {z}");
    }
    let indexes = |vertices: &[usize]| {
        vertices
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let uvs = |uv: &[[u8; 2]]| {
        uv.iter()
            .map(|[u, v]| format!("{u} {v}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    for face in &mesh.textured_triangles {
        let _ = writeln!(
            out,
            "tt {} {} {:#06x} {} {}",
            indexes(&face.vertices),
            uvs(&face.uv),
            face.clut,
            face.intensity,
            face.mode
        );
    }
    for face in &mesh.textured_quads {
        let _ = writeln!(
            out,
            "tq {} {} {:#06x} {} {}",
            indexes(&face.vertices),
            uvs(&face.uv),
            face.clut,
            face.intensity,
            face.mode
        );
    }
    for face in &mesh.triangles {
        let colors: Vec<String> = face.colors.iter().map(color_text).collect();
        let _ = writeln!(out, "t {} {}", indexes(&face.vertices), colors.join(" "));
    }
    for face in &mesh.quads {
        let colors: Vec<String> = face.colors.iter().map(color_text).collect();
        let _ = writeln!(out, "q {} {}", indexes(&face.vertices), colors.join(" "));
    }
    out
}

/// Returns `N` vertex indexes of tokens.
fn vertex_list<const N: usize>(tokens: &[&str]) -> Option<[usize; N]> {
    let values: Vec<usize> = tokens
        .iter()
        .map(|token| token.parse().ok())
        .collect::<Option<_>>()?;
    <[usize; N]>::try_from(values).ok()
}

/// Returns `N` texture coordinates of `2 * N` tokens.
fn uv_list<const N: usize>(tokens: &[&str]) -> Option<[[u8; 2]; N]> {
    let values: Vec<[u8; 2]> = tokens
        .chunks_exact(2)
        .map(|pair| Some([pair.first()?.parse().ok()?, pair.get(1)?.parse().ok()?]))
        .collect::<Option<_>>()?;
    <[[u8; 2]; N]>::try_from(values).ok()
}

/// Returns `N` colors of tokens.
fn color_list<const N: usize>(tokens: &[&str]) -> Option<[LmdColor; N]> {
    let values: Vec<LmdColor> = tokens
        .iter()
        .map(|token| parse_color(token))
        .collect::<Option<_>>()?;
    <[LmdColor; N]>::try_from(values).ok()
}

/// Returns a textured face of the tokens after the record name: `N` vertexes, `N` texture coordinates, palette, intensity, and mode.
fn textured<const N: usize>(tokens: &[&str]) -> Option<LmdTexturedFace<N>> {
    match tokens.len() == 3 * N + 3 {
        true => Some(LmdTexturedFace {
            vertices: vertex_list(tokens.get(..N)?)?,
            uv: uv_list(tokens.get(N..3 * N)?)?,
            clut: parse_number(tokens.get(3 * N)?)?,
            intensity: parse_number(tokens.get(3 * N + 1)?)?,
            mode: parse_number(tokens.get(3 * N + 2)?)?,
        }),
        false => None,
    }
}

/// Returns a colored face of the tokens after the record name: `N` vertexes and `N` colors.
fn colored<const N: usize>(tokens: &[&str]) -> Option<LmdFace<N>> {
    match tokens.len() == 2 * N {
        true => Some(LmdFace {
            vertices: vertex_list(tokens.get(..N)?)?,
            colors: color_list(tokens.get(N..)?)?,
        }),
        false => None,
    }
}

/// Returns the mesh of a `.lmesh` file and whether the native file is word array text.
pub fn read(source: &SourceFile) -> Result<(LmdMesh, bool), CheckedFile> {
    let (lines, mut diagnostics) = records(source, HEADER);
    let mut mesh = LmdMesh {
        vertices: Vec::new(),
        textured_triangles: Vec::new(),
        textured_quads: Vec::new(),
        triangles: Vec::new(),
        quads: Vec::new(),
        flags: 0,
    };
    let mut text_words = false;
    for (span, tokens) in lines {
        let fits = match tokens.split_first() {
            Some((&"texture_page", rest)) => parse_texture_page(rest)
                .map(|flags| mesh.flags = flags)
                .is_some(),
            Some((&"storage", ["text_words"])) => {
                text_words = true;
                true
            }
            Some((&"v", [x, y, z])) => match (parse_number(x), parse_number(y), parse_number(z)) {
                (Some(x), Some(y), Some(z)) => {
                    mesh.vertices.push([x, y, z]);
                    true
                }
                _ => false,
            },
            Some((&"tt", rest)) => textured::<3>(rest)
                .map(|face| mesh.textured_triangles.push(face))
                .is_some(),
            Some((&"tq", rest)) => textured::<4>(rest)
                .map(|face| mesh.textured_quads.push(face))
                .is_some(),
            Some((&"t", rest)) => colored::<3>(rest)
                .map(|face| mesh.triangles.push(face))
                .is_some(),
            Some((&"q", rest)) => colored::<4>(rest)
                .map(|face| mesh.quads.push(face))
                .is_some(),
            _ => false,
        };
        if !fits {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!("`{}` is not a valid LMD mesh record", tokens.join(" ")),
            ));
        }
    }
    let count = mesh.vertices.len();
    let out_of_range = mesh
        .textured_triangles
        .iter()
        .flat_map(|face| face.vertices)
        .chain(mesh.textured_quads.iter().flat_map(|face| face.vertices))
        .chain(mesh.triangles.iter().flat_map(|face| face.vertices))
        .chain(mesh.quads.iter().flat_map(|face| face.vertices))
        .any(|index| index >= count);
    if out_of_range {
        diagnostics.push(Diagnostic::error(
            Code::Range,
            0..0,
            "a face uses a vertex that the mesh does not have",
        ));
    }
    // Faces address vertices by 16-bit byte offsets of eight bytes per vertex.
    if count > 8192 {
        diagnostics.push(Diagnostic::error(
            Code::Capacity,
            0..0,
            format!("the mesh has {count} vertices; faces address at most 8192"),
        ));
    }
    match diagnostics.is_empty() {
        true => Ok((mesh, text_words)),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}
