//! Reads the saved memory names of a catalog folder.
//!
//! The names themselves live in [`lifestream_lang::memory`]; this module adds
//! the catalog file `definitions.def`.

use crate::project::CheckedFile;

use anyhow::{Context, Result};
use lifestream_lang::diagnostic::{Code, Diagnostic};
pub use lifestream_lang::memory::*;
use lifestream_lang::source::SourceFile;
use lifestream_lang::syntax::declaration;
use lifestream_lang::syntax::{self, Node};
use std::fs;
use std::path::Path;

/// Reads `definitions.def` of a catalog folder.
///
/// A catalog without the file has no saved names. Returns the names and,
/// when the file has diagnostics, the checked file.
pub fn read_catalog(catalog: &Path) -> Result<(SavedNames, Option<CheckedFile>)> {
    let path = catalog.join("definitions.def");
    let mut names = SavedNames::default();
    if !path.is_file() {
        return Ok((names, None));
    }
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let (file, mut diagnostics) = syntax::parse(&text);
    if let Some(header) = &file.header {
        if header.language != "definitions" {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                header.span.clone(),
                "the catalog definitions use the `definitions` language",
            ));
        }
    }
    for node in &file.nodes {
        let Node::Declaration(line) = node else {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                node.span(),
                "the catalog definitions contain declarations only",
            ));
            continue;
        };
        match declaration::parse(&file, &text, line).and_then(|declaration| {
            match names.add(&declaration, &path, None)? {
                true => Ok(()),
                false => Err(Diagnostic::error(
                    Code::Memory,
                    declaration.span.clone(),
                    "the catalog declares `.var` and `.flag` of `bank1` to `bank5` only",
                )),
            }
        }) {
            Ok(()) => {}
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    let checked = (!diagnostics.is_empty()).then(|| CheckedFile {
        source: SourceFile::new(path, text),
        diagnostics,
    });
    Ok((names, checked))
}
