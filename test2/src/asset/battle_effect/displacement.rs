//! Writes and reads displacement arrays: a `<name>.ply.displacement` text table per PLY file.
//!
//! ```text
//! displacement 1
//! d -949 0 120
//! ```
//!
//! | Record | Value |
//! | --- | --- |
//! | `displacement 1` | Header |
//! | `d x y z` | Displacement of the next vertex of the owning LMD mesh, in native model units |
//!
//! The owning mesh supplies the vertex count; the array has a vector per vertex.

use crate::asset::reader::{parse_number, records};
use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use lifestream_formats::battle::LmdDisplacement;
use std::fmt::Write;

/// Header line of the file.
const HEADER: &str = "displacement 1";

/// Returns the text of a displacement array.
pub fn render(array: &LmdDisplacement) -> String {
    let mut out = format!("{HEADER}\n");
    for [x, y, z] in &array.vertices {
        let _ = writeln!(out, "d {x} {y} {z}");
    }
    out
}

/// Returns the displacement array of a `.displacement` file.
pub fn read(source: &SourceFile) -> Result<LmdDisplacement, CheckedFile> {
    let (lines, mut diagnostics) = records(source, HEADER);
    let mut array = LmdDisplacement {
        vertices: Vec::new(),
    };
    for (span, tokens) in lines {
        let vector = match tokens.as_slice() {
            ["d", x, y, z] => parse_number(x)
                .zip(parse_number(y))
                .zip(parse_number(z))
                .map(|((x, y), z)| [x, y, z]),
            _ => None,
        };
        match vector {
            Some(vector) => array.vertices.push(vector),
            None => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!("`{}` is not a valid displacement record", tokens.join(" ")),
            )),
        }
    }
    match diagnostics.is_empty() {
        true => Ok(array),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}
