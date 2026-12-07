//! Writes and reads terrain meshes: a `mesh_<nn>.terrain` text table per mesh of a terrain block.
//!
//! ```text
//! terrain 1
//! vertex 0 -4096 -310 0 normal 0 -4096 0
//! triangle 0 1 2 uv 0 0 32 0 0 32 texture 17 type sea area 2 # jun_gro.tex
//! ```
//!
//! | Record | Value |
//! | --- | --- |
//! | `terrain 1` | Header |
//! | `vertex i x y z normal nx ny nz` | Vertex `i` in order from 0: position in mesh-local world units (native X and Z on the ground plane, Y the height), normal in Q12 units (4096 is 1.0) |
//! | `triangle a b c ...` | Triangle with three vertex indexes and the keys below |
//!
//! | Triangle key | Value |
//! | --- | --- |
//! | `uv u0 v0 u1 v1 u2 v2` | Texture coordinates of the three corners in texels, 0 to 255, before the runtime UV adjustment |
//! | `texture n` | Terrain texture ID, 0 to 511; the map family's registry must define it |
//! | `type name` | Terrain type: a name of [`TERRAIN_TYPE`], or 0 to 31 |
//! | `special name` | Encounter and mesh-event class: a name of [`SPECIAL`]; default `encounters` |
//! | `area n` | Encounter area, 0 to 31; default 0 |
//! | `chocobo` | Chocobo encounters are possible |
//! | `flag14` | Attribute bit 14, whose meaning is unknown |
//!
//! The counts derive from the records. The fourth position and normal words
//! are always 0.

use crate::asset::named::Selector;
use crate::asset::reader::{parse_number, records};
use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::world::terrain::attributes::{
    TerrainAttributes, TerrainType, TriangleSpecial,
};
use lifestream_formats::world::terrain::mesh::{
    TerrainMesh, TerrainNormal, TerrainPosition, TerrainTriangle, TerrainUv,
};
use std::fmt::Write;

/// Terrain types.
const TERRAIN_TYPE: Selector = Selector {
    names: &[
        (0, "grass"),
        (1, "forest"),
        (2, "mountain"),
        (3, "sea"),
        (4, "river_crossing"),
        (5, "river"),
        (6, "water"),
        (7, "swamp"),
        (8, "desert"),
        (9, "wasteland"),
        (10, "snow"),
        (11, "riverside"),
        (12, "cliff"),
        (13, "corel_bridge"),
        (14, "wutai_bridge"),
        (15, "underwater_tunnel"),
        (16, "hillside"),
        (17, "beach"),
        (18, "submarine_pen"),
        (19, "canyon"),
        (20, "mountain_pass"),
        (22, "waterfall"),
        (24, "gold_saucer_desert"),
        (25, "jungle"),
        (26, "sea2"),
        (27, "northern_cave"),
        (28, "gold_saucer_desert_border"),
        (29, "bridgehead"),
        (30, "back_entrance"),
    ],
    max: 31,
};

/// Triangle specials: encounter suppression and mesh events.
const SPECIAL: Selector = Selector {
    names: &[
        (0, "encounters"),
        (1, "no_encounters"),
        (2, "no_encounters_2"),
        (3, "event0"),
        (4, "event1"),
        (5, "event2"),
        (6, "event3"),
        (7, "event4"),
    ],
    max: 7,
};

/// Header line of the file.
const HEADER: &str = "terrain 1";

/// Returns the text of a terrain mesh; `texture_name` gives the comment name of a texture ID.
///
/// Fails when a fourth position or normal word is not 0.
pub fn render(mesh: &TerrainMesh, texture_name: &dyn Fn(u16) -> Option<String>) -> Result<String> {
    let mut out = format!("{HEADER}\n");
    for (index, (position, normal)) in mesh.positions.iter().zip(&mesh.normals).enumerate() {
        ensure!(
            position.unknown == 0 && normal.unknown == 0,
            "vertex {index} has a fourth word that is not 0"
        );
        let _ = writeln!(
            out,
            "vertex {index} {} {} {} normal {} {} {}",
            position.x, position.y, position.z, normal.x, normal.y, normal.z
        );
    }
    for triangle in &mesh.triangles {
        let [a, b, c] = &triangle.vertices;
        let [uv0, uv1, uv2] = &triangle.uv;
        let attributes = &triangle.attributes;
        let _ = write!(
            out,
            "triangle {a} {b} {c} uv {} {} {} {} {} {} texture {} type {}",
            uv0.u,
            uv0.v,
            uv1.u,
            uv1.v,
            uv2.u,
            uv2.v,
            triangle.texture,
            TERRAIN_TYPE.token(u32::from(attributes.terrain as u8))
        );
        let special = u8::from(&attributes.special);
        if special != 0 {
            let _ = write!(out, " special {}", SPECIAL.token(u32::from(special)));
        }
        if attributes.encounter_area != 0 {
            let _ = write!(out, " area {}", attributes.encounter_area);
        }
        if attributes.chocobo {
            out.push_str(" chocobo");
        }
        if attributes.unknown_bit_14 {
            out.push_str(" flag14");
        }
        let texture = texture_name(triangle.texture).unwrap_or_else(|| "undefined".to_string());
        let _ = writeln!(out, " # {texture}");
    }
    Ok(out)
}

/// Returns the triangle of the tokens after `triangle`, or `None` when they do not fit.
fn triangle(tokens: &[&str]) -> Option<TerrainTriangle> {
    let (indexes, mut rest) = tokens.split_at_checked(3)?;
    let vertices = [
        parse_number(indexes.first()?)?,
        parse_number(indexes.get(1)?)?,
        parse_number(indexes.get(2)?)?,
    ];
    let mut uv = None;
    let mut texture = None;
    let mut terrain = None;
    let mut special = 0u8;
    let mut area = 0u8;
    let mut chocobo = false;
    let mut flag14 = false;
    while let Some((key, tail)) = rest.split_first() {
        rest = match *key {
            "uv" => {
                let (values, tail) = tail.split_at_checked(6)?;
                let mut corners = values.chunks_exact(2).map(|pair| {
                    Some(TerrainUv {
                        u: parse_number(pair.first()?)?,
                        v: parse_number(pair.get(1)?)?,
                    })
                });
                uv = Some([corners.next()??, corners.next()??, corners.next()??]);
                tail
            }
            "texture" | "type" | "special" | "area" => {
                let (value, tail) = tail.split_first()?;
                match *key {
                    "texture" => {
                        texture = Some(parse_number::<u16>(value).filter(|id| *id <= 0x1ff)?)
                    }
                    "type" => terrain = Some(TERRAIN_TYPE.parse(value)? as u8),
                    "special" => special = SPECIAL.parse(value)? as u8,
                    _ => area = parse_number::<u8>(value).filter(|id| *id <= 31)?,
                }
                tail
            }
            "chocobo" => {
                chocobo = true;
                tail
            }
            "flag14" => {
                flag14 = true;
                tail
            }
            _ => return None,
        };
    }
    Some(TerrainTriangle {
        vertices,
        uv: uv?,
        texture: texture?,
        attributes: TerrainAttributes {
            terrain: TerrainType::from_packed(terrain?),
            special: TriangleSpecial::from_bits(special),
            encounter_area: area,
            chocobo,
            unknown_bit_14: flag14,
        },
    })
}

/// Returns the terrain mesh of a `.terrain` file.
///
/// Fails when a record does not fit, when vertex indexes are out of order,
/// or when a triangle references a missing vertex.
pub fn read(source: &SourceFile) -> Result<TerrainMesh, CheckedFile> {
    let (lines, mut diagnostics) = records(source, HEADER);
    let mut mesh = TerrainMesh {
        triangles: Vec::new(),
        positions: Vec::new(),
        normals: Vec::new(),
    };
    let mut triangle_spans = Vec::new();
    for (span, tokens) in lines {
        match tokens.split_first() {
            Some((&"vertex", rest)) => {
                let vertex = match rest {
                    [index, x, y, z, "normal", nx, ny, nz] => (|| {
                        Some((
                            parse_number::<usize>(index)?,
                            TerrainPosition {
                                x: parse_number(x)?,
                                y: parse_number(y)?,
                                z: parse_number(z)?,
                                unknown: 0,
                            },
                            TerrainNormal {
                                x: parse_number(nx)?,
                                y: parse_number(ny)?,
                                z: parse_number(nz)?,
                                unknown: 0,
                            },
                        ))
                    })(),
                    _ => None,
                };
                match vertex {
                    Some((index, position, normal)) if index == mesh.positions.len() => {
                        mesh.positions.push(position);
                        mesh.normals.push(normal);
                    }
                    Some((index, ..)) => diagnostics.push(Diagnostic::error(
                        Code::Argument,
                        span,
                        format!(
                            "vertex {index} is out of order; the next vertex is {}",
                            mesh.positions.len()
                        ),
                    )),
                    None => diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        span,
                        format!("`{}` is not a valid vertex record", tokens.join(" ")),
                    )),
                }
            }
            Some((&"triangle", rest)) => match triangle(rest) {
                Some(face) => {
                    mesh.triangles.push(face);
                    triangle_spans.push(span);
                }
                None => diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    span,
                    format!("`{}` is not a valid triangle record", tokens.join(" ")),
                )),
            },
            _ => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!("`{}` is not a terrain record", tokens.join(" ")),
            )),
        }
    }
    for (face, span) in mesh.triangles.iter().zip(triangle_spans) {
        if face
            .vertices
            .iter()
            .any(|index| usize::from(*index) >= mesh.positions.len())
        {
            diagnostics.push(Diagnostic::error(
                Code::Name,
                span,
                "the triangle references a vertex that the mesh does not define".to_string(),
            ));
        }
    }
    match diagnostics.is_empty() {
        true => Ok(mesh),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}
