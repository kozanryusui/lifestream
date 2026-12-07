//! Writes and reads `walkmesh.walk`, the walkmesh of field section 4.
//!
//! The file is a text table. The first line is `walkmesh 1`; `#` starts a
//! comment. Each further line is a triangle in native order:
//!
//! ```text
//! 0 = -1282 -1043 0, -1279 -973 0, -1100 -1000 0 : 1 - 5
//! ```
//!
//! The index before `=` must equal the line's triangle number. Three
//! vertices follow, in field units. After `:` come the neighbor triangles
//! across the three edges in native slot order, `-` for a wall. The unused
//! word of each vertex is a copy of the Z of the triangle's first vertex.
//!
//! A walkmesh has at most [`MAX_TRIANGLES`] triangles, and every neighbor
//! must be a triangle of the walkmesh.

use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, Result};
use lifestream_formats::common::geometry::{TriangleI16, VectorI16Aligned};
use lifestream_formats::fld::WalkmeshSection;
use std::fmt::Write;

/// Header line of the file.
const HEADER: &str = "walkmesh 1";

/// Neighbor value of a wall.
const WALL: u16 = 0xFFFF;

/// Most triangles that the game's triangle lock table covers: 64 bytes of 8 bits.
pub const MAX_TRIANGLES: usize = 64 * 8;

/// Returns the text of `walkmesh.walk`.
///
/// Fails when the unused word of a vertex is not a copy of the Z of the triangle's first vertex.
pub fn render(section: &WalkmeshSection) -> Result<String> {
    let mut out = format!(
        "{HEADER}\n# index = vertex, vertex, vertex : neighbors (field units; `-` is a wall)\n"
    );
    for (index, (triangle, access)) in section.triangles.iter().zip(&section.access).enumerate() {
        let copy = first_z(triangle);
        if triangle.vertices.iter().any(|v| v.unused != copy) {
            bail!("triangle {index} has an unused vertex word that is not the first vertex Z");
        }
        let vertices: Vec<String> = triangle
            .vertices
            .iter()
            .map(|v| format!("{} {} {}", v.x, v.y, v.z))
            .collect();
        let neighbors: Vec<String> = access
            .iter()
            .map(|neighbor| match *neighbor {
                WALL => "-".to_string(),
                other => other.to_string(),
            })
            .collect();
        let _ = writeln!(
            out,
            "{index} = {} : {}",
            vertices.join(", "),
            neighbors.join(" ")
        );
    }
    Ok(out)
}

/// Returns the Z word of the first vertex of a triangle, as stored in the unused vertex words.
fn first_z(triangle: &TriangleI16) -> u16 {
    triangle.vertices[0].z as u16
}

/// Returns the vertex of a `x y z` text; the caller sets the unused word.
fn vertex(text: &str) -> Option<VectorI16Aligned> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.len() != 3 {
        return None;
    }
    Some(VectorI16Aligned {
        x: tokens.first()?.parse().ok()?,
        y: tokens.get(1)?.parse().ok()?,
        z: tokens.get(2)?.parse().ok()?,
        unused: 0,
    })
}

/// Returns the triangle and neighbors of a line after the index.
fn triangle(text: &str) -> Option<(TriangleI16, [u16; 3])> {
    let (vertices, neighbors) = text.split_once(':')?;
    let vertices: Vec<VectorI16Aligned> = vertices
        .split(',')
        .map(vertex)
        .collect::<Option<Vec<_>>>()?;
    let neighbors: Vec<u16> = neighbors
        .split_whitespace()
        .map(|token| match token {
            "-" => Some(WALL),
            other => other.parse().ok().filter(|value| *value != WALL),
        })
        .collect::<Option<Vec<_>>>()?;
    let mut triangle = TriangleI16 {
        vertices: vertices.try_into().ok()?,
    };
    let copy = first_z(&triangle);
    for vertex in &mut triangle.vertices {
        vertex.unused = copy;
    }
    Some((triangle, neighbors.try_into().ok()?))
}

/// Returns the walkmesh section of `walkmesh.walk`.
pub fn read(source: &SourceFile) -> Result<WalkmeshSection, CheckedFile> {
    let mut diagnostics = Vec::new();
    let mut triangles = Vec::new();
    let mut access = Vec::new();
    let mut spans = Vec::new();
    let mut offset = 0;
    let mut header = false;
    let mut lines = 0;
    for line in source.text.split_inclusive('\n') {
        let span = offset..offset + line.trim_end().len();
        offset += line.len();
        let text = line.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        if !header {
            header = true;
            if text != HEADER {
                diagnostics.push(Diagnostic::error(
                    Code::Header,
                    span,
                    format!("the file needs the header `{HEADER}`"),
                ));
            }
            continue;
        }
        let parsed = text.split_once('=').and_then(|(index, rest)| {
            let index: usize = index.trim().parse().ok()?;
            Some((index, triangle(rest)?))
        });
        // Counts every triangle line, so that one bad line does not shift the later indexes.
        let expected = lines;
        lines += 1;
        match parsed {
            Some((index, _)) if index != expected => diagnostics.push(Diagnostic::error(
                Code::Name,
                span,
                format!("triangle {index} needs the index {expected}"),
            )),
            Some((_, (triangle, neighbors))) => {
                triangles.push(triangle);
                access.push(neighbors);
                spans.push(span);
            }
            None => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                "a triangle needs `index = x y z, x y z, x y z : n n n`",
            )),
        }
    }
    if !header {
        diagnostics.push(Diagnostic::error(
            Code::Header,
            0..0,
            format!("the file needs the header `{HEADER}`"),
        ));
    }
    if let Some(span) = spans.get(MAX_TRIANGLES) {
        diagnostics.push(Diagnostic::error(
            Code::Capacity,
            span.clone(),
            format!(
                "the walkmesh has {} triangles; the game supports at most {MAX_TRIANGLES}",
                triangles.len()
            ),
        ));
    }
    for (neighbors, span) in access.iter().zip(&spans) {
        for neighbor in neighbors {
            if *neighbor != WALL && usize::from(*neighbor) >= triangles.len() {
                diagnostics.push(Diagnostic::error(
                    Code::Range,
                    span.clone(),
                    format!("neighbor {neighbor} is no triangle of this walkmesh"),
                ));
            }
        }
    }
    match diagnostics.is_empty() {
        true => Ok(WalkmeshSection { triangles, access }),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}
