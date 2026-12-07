//! Writes and reads field meshes: a `<part>.mesh` text table per P file.
//!
//! ```text
//! mesh 1
//! v 1.25 -3.5 0.0 0xff808080 12
//! n 0.0 1.0 0.0
//! uv 0.5 0.25
//! e 0 1
//! group vertex_color 0 12 0 10 0 0 opaque
//! f 0 1 2 0 1 2 0 1 2 0xff808080
//! ```
//!
//! | Record | Value |
//! | --- | --- |
//! | `mesh 1` | Header |
//! | `vertex_type n` | Vertex layout; default 1 (colored vertices) |
//! | `bounds none` | The file has no bounding box; by default it has one, derived from the vertices |
//! | `source_vertices none` | The file has no source vertex IDs; by default each vertex has one |
//! | `retention n` | Vertex-buffer retention selector; default 0 |
//! | `triangle_trailing n` | Trailing word of every triangle; default 0 |
//! | `v x y z color [source]` | Vertex position (model units), vertex color, source vertex ID |
//! | `n x y z` | Normal |
//! | `uv u v` | Texture coordinate |
//! | `e a b` | Edge between two source vertices |
//! | `group kind vstart vcount pstart pcount uvstart texture blend [w0 w1 w2]` | Group: color kind, vertex and triangle ranges, first texture coordinate, texture slot of the part, blend mode, and the three source texture words of its render state when they are not 0 |
//! | `f v0 v1 v2 n0 n1 n2 e0 e1 e2 color` | Triangle: group-local vertices, normals, edge words, polygon color |
//!
//! Colors are `0xAARRGGBB`. Color kinds ([`COLOR_KIND`]): `flat_color`,
//! `vertex_color`, `texture`, `texture_flat_color`, `texture_vertex_color`.
//! Blend modes ([`BLEND`]): `half`, `add_half`, `add_quarter`, `opaque`. Battle meshes
//! store source texture words that no traced reader uses: 1, a texture page
//! word, and a palette position word. In the eight
//! field meshes without edges, the edge words of a triangle are leftovers
//! that the exporter wrote; they are kept as stored.
//!
//! The compiler derives the counts, the bounding box, each group's edge start
//! and texture flag, and the render-state record of each group from the
//! color kind, the texture slot, and the blend mode. The memory addresses
//! that the exporter saved compile to 0; the game replaces them at load.

use crate::asset::model::animation::{float_text, parse_float};
use crate::asset::named::Selector;
use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::common::geometry::{Coordinate, VectorF32};
use lifestream_formats::common::image::Color;
use lifestream_formats::{GroupRecord, MaterialRecord, MeshFile, TriangleRecord};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::str::FromStr;

/// Header line of the file.
const HEADER: &str = "mesh 1";

/// Byte offset of the pointer block in the header.
const POINTER_BLOCK: usize = 0x40;

/// Index of the vertex-buffer retention selector in the pointer block.
const RETENTION: usize = 14;

/// Indexes of the pointer block words that hold saved addresses.
const ADDRESS_WORDS: [usize; 12] = [0, 1, 3, 4, 5, 6, 7, 10, 11, 12, 13, 15];

/// Returns the byte offsets of the saved addresses in the header.
pub fn address_offsets() -> Vec<usize> {
    ADDRESS_WORDS
        .iter()
        .map(|word| POINTER_BLOCK + 4 * word)
        .collect()
}

/// Returns the text of a BGRA color as `0xAARRGGBB`.
fn color_text(color: &Color) -> String {
    format!(
        "0x{:02x}{:02x}{:02x}{:02x}",
        color.a, color.r, color.g, color.b
    )
}

/// Returns the BGRA color of a `0xAARRGGBB` text.
fn parse_color(text: &str) -> Option<Color> {
    let value = u32::from_str_radix(text.strip_prefix("0x")?, 16).ok()?;
    let [b, g, r, a] = value.to_le_bytes();
    Some(Color { b, g, r, a })
}

/// Returns whether a color kind draws a texture.
fn textured(kind: u32) -> bool {
    matches!(kind, 2..=4)
}

/// Color kinds of a group.
const COLOR_KIND: Selector = Selector {
    names: &[
        (0, "flat_color"),
        (1, "vertex_color"),
        (2, "texture"),
        (3, "texture_flat_color"),
        (4, "texture_vertex_color"),
    ],
    max: u32::MAX,
};

/// Blend modes of a group.
const BLEND: Selector = Selector {
    names: &[
        (0, "half"),
        (1, "add_half"),
        (3, "add_quarter"),
        (4, "opaque"),
    ],
    max: u32::MAX,
};

/// Returns the numbers of a group line from its color kind and the fields after it, with the
/// blend mode name in the seventh field after the kind, or `None` when a field does not parse.
fn group_numbers(kind: &str, fields: &[&str]) -> Option<Vec<u32>> {
    // Fields after the kind: vstart vcount pstart pcount uvstart texture blend [w0 w1 w2].
    let mut out = vec![COLOR_KIND.parse(kind)?];
    for (index, field) in fields.iter().enumerate() {
        out.push(match index {
            6 => BLEND.parse(field)?,
            _ => field.parse().ok()?,
        });
    }
    Some(out)
}

/// Returns the render-state record of a group, or `None` for kinds and modes without a rule.
fn material(kind: u32, texture: u32, blend: u32, source: [u32; 3]) -> Option<MaterialRecord> {
    let has_texture = textured(kind);
    let shading = match kind {
        0 | 2 | 3 => 1,
        1 | 4 => 2,
        _ => return None,
    };
    // Source and destination blend factors and the replacement alpha of each mode.
    let (factors, alpha) = match blend {
        0 => ([5, 6], 128),
        1 => ([5, 2], 128),
        3 => ([5, 2], 64),
        4 => ([2, 1], 255),
        _ => return None,
    };
    let blended = blend != 4;
    Some(MaterialRecord {
        constructor_word: 1,
        emit: 1,
        state_values: 0x38200
            | if has_texture { 0x0E } else { 0 }
            | if blended { 0x400 } else { 0 },
        state_updates: 0x20002 | if blended { 0x400 } else { 0 },
        texture_index: texture,
        texture_address: 0,
        source_texture: source,
        shading_mode: shading,
        ambient_state: 0xFFFF_FFFF,
        unused_0x2c: 0,
        light_material_address: 0,
        blend_factors: factors,
        constructor_word_2: 2,
        alpha_reference: 0,
        blend_mode: blend,
        cpu_sort: 0,
        cpu_vertex_buffer: 0,
        unused_0x50: [0; 3],
        vertex_alpha: alpha,
        unused_0x60: 0,
    })
}

/// Returns the edge start of each group: the number of distinct edges of the preceding groups.
fn edge_starts(groups: &[GroupRecord], triangles: &[TriangleRecord], has_edges: bool) -> Vec<u32> {
    let mut starts = Vec::with_capacity(groups.len());
    let mut total = 0u32;
    for group in groups {
        starts.push(if has_edges { total } else { 0 });
        let start = group.polygon_start as usize;
        let end = start + group.polygon_count as usize;
        let edges: BTreeSet<u16> = triangles
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .flat_map(|triangle| triangle.edges)
            .collect();
        total += edges.len() as u32;
    }
    starts
}

/// Returns the bounding box of the vertices: a zero word, the maximum, and the minimum.
fn bounds(vertices: &[VectorF32]) -> (u32, VectorF32, VectorF32) {
    let mut max = VectorF32 {
        x: f32::MIN,
        y: f32::MIN,
        z: f32::MIN,
    };
    let mut min = VectorF32 {
        x: f32::MAX,
        y: f32::MAX,
        z: f32::MAX,
    };
    for v in vertices {
        max.x = max.x.max(v.x);
        max.y = max.y.max(v.y);
        max.z = max.z.max(v.z);
        min.x = min.x.min(v.x);
        min.y = min.y.min(v.y);
        min.z = min.z.min(v.z);
    }
    (0, max, min)
}

/// Returns the mesh file that the records describe, with the derived words.
fn build(mesh: Records) -> Result<MeshFile> {
    let has_edges = !mesh.edges.is_empty();
    let starts = edge_starts(&mesh.groups, &mesh.triangles, has_edges);
    let mut groups = mesh.groups;
    let mut materials = Vec::with_capacity(groups.len());
    for ((group, start), (texture, blend, source)) in
        groups.iter_mut().zip(starts).zip(&mesh.states)
    {
        group.edge_start = start;
        group.has_texture = u32::from(textured(group.color_kind));
        group.texture_index = *texture;
        materials.push(
            material(group.color_kind, *texture, *blend, *source)
                .context("the group has a color kind or blend mode without a render-state rule")?,
        );
    }
    let mut pointer_block = [0u32; 16];
    pointer_block[RETENTION] = mesh.retention;
    let boxes = match mesh.has_bounds {
        true => vec![bounds(&mesh.vertices)],
        false => Vec::new(),
    };
    Ok(MeshFile {
        version: 1,
        constructor_word: 1,
        vertex_type: mesh.vertex_type,
        pointer_block,
        vertices: mesh.vertices,
        normals: mesh.normals,
        unknown_12: Vec::new(),
        uv_coordinates: mesh.uvs,
        vertex_colors: mesh.vertex_colors,
        polygon_colors: mesh.polygon_colors,
        edges: mesh.edges,
        triangles: mesh.triangles,
        unknown_24: Vec::new(),
        unknown_3: Vec::new(),
        materials,
        groups,
        boxes,
        source_vertices: mesh.source_vertices,
    })
}

/// Records of a `.mesh` file.
struct Records {
    /// Vertex layout.
    vertex_type: u32,
    /// Vertex-buffer retention selector.
    retention: u32,
    /// Whether the file has a bounding box.
    has_bounds: bool,
    /// Vertex positions.
    vertices: Vec<VectorF32>,
    vertex_colors: Vec<Color>,
    /// Source vertex IDs.
    source_vertices: Option<Vec<u32>>,
    normals: Vec<VectorF32>,
    /// Texture coordinates.
    uvs: Vec<Coordinate>,
    edges: Vec<[u16; 2]>,
    /// Groups without their derived words.
    groups: Vec<GroupRecord>,
    /// Texture slot, blend mode, and source texture words of each group.
    states: Vec<(u32, u32, [u32; 3])>,
    triangles: Vec<TriangleRecord>,
    polygon_colors: Vec<Color>,
}

/// Returns the text of a mesh.
///
/// Fails when the mesh does not follow the field rules, because the source
/// files could not rebuild it.
pub fn render(file: &MeshFile) -> Result<String> {
    ensure!(
        file.version == 1 && file.constructor_word == 1,
        "the mesh header is not version 1"
    );
    ensure!(
        file.unknown_12.is_empty() && file.unknown_24.is_empty() && file.unknown_3.is_empty(),
        "the mesh has records of unknown meaning"
    );
    ensure!(
        file.vertex_colors.len() == file.vertices.len(),
        "the mesh does not have one vertex color per vertex"
    );
    ensure!(
        file.materials.len() == file.groups.len(),
        "the mesh does not have one material per group"
    );
    ensure!(
        file.boxes.len() <= 1,
        "the mesh has more than one bounding box"
    );
    let trailing = file
        .triangles
        .first()
        .map_or(0, |triangle| triangle.trailing);
    ensure!(
        file.triangles
            .iter()
            .all(|triangle| triangle.trailing == trailing && triangle.leading == 0),
        "the mesh triangles do not share one trailing word"
    );

    let mut out = format!("{HEADER}\n");
    if file.vertex_type != 1 {
        let _ = writeln!(out, "vertex_type {}", file.vertex_type);
    }
    if file.boxes.is_empty() {
        let _ = writeln!(out, "bounds none");
    }
    if file.source_vertices.is_none() {
        let _ = writeln!(out, "source_vertices none");
    }
    let retention = file.pointer_block[RETENTION];
    if retention != 0 {
        let _ = writeln!(out, "retention {retention}");
    }
    if trailing != 0 {
        let _ = writeln!(out, "triangle_trailing {trailing}");
    }
    let vector = |v: &VectorF32| {
        format!(
            "{} {} {}",
            float_text(v.x),
            float_text(v.y),
            float_text(v.z)
        )
    };
    for (index, (v, color)) in file.vertices.iter().zip(&file.vertex_colors).enumerate() {
        let source = file
            .source_vertices
            .as_ref()
            .and_then(|ids| ids.get(index))
            .map_or(String::new(), |id| format!(" {id}"));
        let _ = writeln!(out, "v {} {}{source}", vector(v), color_text(color));
    }
    for n in &file.normals {
        let _ = writeln!(out, "n {}", vector(n));
    }
    for uv in &file.uv_coordinates {
        let _ = writeln!(out, "uv {} {}", float_text(uv.x), float_text(uv.y));
    }
    for [a, b] in &file.edges {
        let _ = writeln!(out, "e {a} {b}");
    }
    let mut states = Vec::new();
    for (group, material) in file.groups.iter().zip(&file.materials) {
        let source = match material.source_texture {
            [0, 0, 0] => String::new(),
            [a, b, c] => format!(" {a} {b} {c}"),
        };
        let _ = writeln!(
            out,
            "group {} {} {} {} {} {} {} {}{source}",
            COLOR_KIND.token(group.color_kind),
            group.vertex_start,
            group.vertex_count,
            group.polygon_start,
            group.polygon_count,
            group.uv_start,
            material.texture_index,
            BLEND.token(material.blend_mode)
        );
        states.push((
            material.texture_index,
            material.blend_mode,
            material.source_texture,
        ));
    }
    for (triangle, color) in file.triangles.iter().zip(&file.polygon_colors) {
        let [v0, v1, v2] = triangle.vertices;
        let [n0, n1, n2] = triangle.normals;
        let [e0, e1, e2] = triangle.edges;
        let _ = writeln!(
            out,
            "f {v0} {v1} {v2} {n0} {n1} {n2} {e0} {e1} {e2} {}",
            color_text(color)
        );
    }

    // The source keeps only what the compiler cannot derive; check that the derivation matches.
    let records = Records {
        vertex_type: file.vertex_type,
        retention,
        has_bounds: !file.boxes.is_empty(),
        vertices: file.vertices.clone(),
        vertex_colors: file.vertex_colors.clone(),
        source_vertices: file.source_vertices.clone(),
        normals: file.normals.clone(),
        uvs: file.uv_coordinates.clone(),
        edges: file.edges.clone(),
        groups: file.groups.clone(),
        states,
        triangles: file.triangles.clone(),
        polygon_colors: file.polygon_colors.clone(),
    };
    let mut derived = build(records)?.to_bytes()?;
    let mut stock = file.to_bytes()?;
    for offset in address_offsets() {
        for bytes in [&mut stock, &mut derived] {
            if let Some(word) = bytes.get_mut(offset..offset + 4) {
                word.fill(0);
            }
        }
    }
    if let Some(offset) = stock.iter().zip(&derived).position(|(a, b)| a != b) {
        bail!("the mesh does not follow the derivation rules from byte {offset:#x}");
    }
    ensure!(
        stock.len() == derived.len(),
        "the derived mesh has another length"
    );
    Ok(out)
}

/// Returns the values of numeric tokens.
fn numbers<T: FromStr>(tokens: &[&str]) -> Option<Vec<T>> {
    tokens.iter().map(|token| token.parse().ok()).collect()
}

/// Returns the floats of tokens.
fn float_list(tokens: &[&str]) -> Option<Vec<f32>> {
    tokens.iter().map(|token| parse_float(token)).collect()
}

/// Returns the mesh of a `.mesh` file.
pub fn read(source: &SourceFile) -> Result<MeshFile, CheckedFile> {
    let mut diagnostics = Vec::new();
    let mut mesh = Records {
        vertex_type: 1,
        retention: 0,
        has_bounds: true,
        vertices: Vec::new(),
        vertex_colors: Vec::new(),
        source_vertices: Some(Vec::new()),
        normals: Vec::new(),
        uvs: Vec::new(),
        edges: Vec::new(),
        groups: Vec::new(),
        states: Vec::new(),
        triangles: Vec::new(),
        polygon_colors: Vec::new(),
    };
    let mut trailing = 0u32;
    let mut header = false;
    let mut offset = 0;
    for line in source.text.split_inclusive('\n') {
        let span = offset..offset + line.trim_end().len();
        offset += line.len();
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some((kind, rest)) = tokens.split_first() else {
            continue;
        };
        if !header {
            header = true;
            if tokens.join(" ") != HEADER {
                diagnostics.push(Diagnostic::error(
                    Code::Header,
                    span,
                    format!("the file needs the header `{HEADER}`"),
                ));
            }
            continue;
        }
        let fits = match (*kind, rest) {
            ("vertex_type", [value]) => value.parse().map(|value| mesh.vertex_type = value).is_ok(),
            ("retention", [value]) => value.parse().map(|value| mesh.retention = value).is_ok(),
            ("triangle_trailing", [value]) => value.parse().map(|value| trailing = value).is_ok(),
            ("bounds", ["none"]) => {
                mesh.has_bounds = false;
                true
            }
            ("source_vertices", ["none"]) => {
                mesh.source_vertices = None;
                true
            }
            ("v", [x, y, z, color, source @ ..]) => {
                match (
                    float_list(&[x, y, z]),
                    parse_color(color),
                    numbers::<u32>(source),
                ) {
                    (Some(position), Some(color), Some(ids)) => {
                        match (&mut mesh.source_vertices, ids.as_slice()) {
                            (Some(list), [id]) => list.push(*id),
                            (None, []) => {}
                            _ => {}
                        }
                        let fits = ids.len() == usize::from(mesh.source_vertices.is_some());
                        mesh.vertices.push(VectorF32 {
                            x: position[0],
                            y: position[1],
                            z: position[2],
                        });
                        mesh.vertex_colors.push(color);
                        fits
                    }
                    _ => false,
                }
            }
            ("n", values) => match float_list(values).as_deref() {
                Some([x, y, z]) => {
                    mesh.normals.push(VectorF32 {
                        x: *x,
                        y: *y,
                        z: *z,
                    });
                    true
                }
                _ => false,
            },
            ("uv", values) => match float_list(values).as_deref() {
                Some([x, y]) => {
                    mesh.uvs.push(Coordinate { x: *x, y: *y });
                    true
                }
                _ => false,
            },
            ("e", values) => match numbers::<u16>(values).as_deref() {
                Some([a, b]) => {
                    mesh.edges.push([*a, *b]);
                    true
                }
                _ => false,
            },
            ("group", [kind, rest @ ..]) => match group_numbers(kind, rest).as_deref() {
                Some(
                    [kind, vstart, vcount, pstart, pcount, uvstart, texture, blend, source @ ..],
                ) if matches!(source.len(), 0 | 3) => {
                    let source = <[u32; 3]>::try_from(source).unwrap_or([0; 3]);
                    mesh.groups.push(GroupRecord {
                        color_kind: *kind,
                        polygon_start: *pstart,
                        polygon_count: *pcount,
                        vertex_start: *vstart,
                        vertex_count: *vcount,
                        edge_start: 0,
                        unused_0x18: [0; 5],
                        uv_start: *uvstart,
                        has_texture: 0,
                        texture_index: *texture,
                    });
                    mesh.states.push((*texture, *blend, source));
                    material(*kind, *texture, *blend, source).is_some()
                }
                _ => false,
            },
            ("f", [indexes @ .., color]) => {
                match (numbers::<u16>(indexes).as_deref(), parse_color(color)) {
                    (Some([v0, v1, v2, n0, n1, n2, e0, e1, e2]), Some(color)) => {
                        mesh.triangles.push(TriangleRecord {
                            leading: 0,
                            vertices: [*v0, *v1, *v2],
                            normals: [*n0, *n1, *n2],
                            edges: [*e0, *e1, *e2],
                            trailing: 0,
                        });
                        mesh.polygon_colors.push(color);
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !fits {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!("`{}` is not a valid mesh record", line.trim_end()),
            ));
        }
    }
    for triangle in &mut mesh.triangles {
        triangle.trailing = trailing;
    }
    let vertex_count = mesh.vertices.len() as u64;
    let triangle_count = mesh.triangles.len() as u64;
    for (index, group) in mesh.groups.iter().enumerate() {
        let vertices = u64::from(group.vertex_start) + u64::from(group.vertex_count);
        let triangles = u64::from(group.polygon_start) + u64::from(group.polygon_count);
        if vertices > vertex_count || triangles > triangle_count {
            diagnostics.push(Diagnostic::error(
                Code::Range,
                0..0,
                format!("group {index} covers vertices or triangles that the mesh does not have"),
            ));
            continue;
        }
        let start = group.polygon_start as usize;
        let end = start + group.polygon_count as usize;
        for triangle in mesh.triangles.get(start..end).unwrap_or_default() {
            if triangle
                .vertices
                .iter()
                .any(|v| u32::from(*v) >= group.vertex_count)
            {
                diagnostics.push(Diagnostic::error(
                    Code::Range,
                    0..0,
                    format!("a triangle of group {index} uses a vertex outside the group"),
                ));
                break;
            }
        }
    }
    if !diagnostics.is_empty() {
        return Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        });
    }
    build(mesh).map_err(|error| CheckedFile {
        source: SourceFile::new(source.path.clone(), source.text.clone()),
        diagnostics: vec![Diagnostic::error(
            Code::Represent,
            0..0,
            format!("{error:#}"),
        )],
    })
}
