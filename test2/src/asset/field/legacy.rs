//! Writes and reads `background/legacy.tiles`, the legacy tile tables of field section 5.
//!
//! The PC game loads these tables but draws section 8 instead. They do not
//! follow from the other background files, so the file keeps them as word
//! records. The first line is `legacy_tiles 1`; `#` starts a comment.
//!
//! | Record | Value |
//! | --- | --- |
//! | `list n` | Starts run list `n`, 0 to 3, in order |
//! | `run key index count` | Run of the current list; key `0x7ffe` marks a depth boundary |
//! | `base w w w w` | Base tile record |
//! | `depth w` | Depth-boundary word |
//! | `overlay w w w w w w w` | Overlay tile record |
//! | `parallax w w w w w` | Parallax tile record of lists 2 and 3 |
//! | `raw hex` | Section bytes that do not form these tables; the only record of the file |
//!
//! Words are unsigned 16-bit values; keys are written in hexadecimal.

use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use lifestream_formats::fld::{LegacyTileSection, LegacyTiles, TileRun};
use std::fmt::Write;

/// Header line of the file.
const HEADER: &str = "legacy_tiles 1";

/// Key that ends a run list in the native data and cannot be a run key.
const LIST_END: u16 = 0x7FFF;

/// Returns the text of `legacy.tiles`.
pub fn render(tiles: &LegacyTiles) -> String {
    let mut out = format!("{HEADER}\n");
    let section = match tiles {
        LegacyTiles::Tables(section) => section,
        LegacyTiles::Raw(bytes) => {
            out.push_str("raw ");
            for byte in bytes {
                let _ = write!(out, "{byte:02x}");
            }
            out.push('\n');
            return out;
        }
    };
    let words = |record: &[u16]| {
        record
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    for (index, list) in section.run_lists.iter().enumerate() {
        let _ = writeln!(out, "list {index}");
        for run in list {
            let _ = writeln!(out, "run {:#06x} {} {}", run.key, run.index, run.count);
        }
    }
    for record in &section.base_tiles {
        let _ = writeln!(out, "base {}", words(record));
    }
    for word in &section.depth_words {
        let _ = writeln!(out, "depth {word}");
    }
    for record in &section.overlay_tiles {
        let _ = writeln!(out, "overlay {}", words(record));
    }
    for record in &section.parallax_tiles {
        let _ = writeln!(out, "parallax {}", words(record));
    }
    out
}

/// Returns the words of a record, or `None` when a token is no 16-bit word.
fn words(tokens: &[&str]) -> Option<Vec<u16>> {
    tokens
        .iter()
        .map(|token| match token.strip_prefix("0x") {
            Some(hex) => u16::from_str_radix(hex, 16).ok(),
            None => token.parse().ok(),
        })
        .collect()
}

/// Returns the bytes of a hexadecimal token, or `None` when it holds no whole bytes.
fn hex_bytes(token: &str) -> Option<Vec<u8>> {
    if !token.len().is_multiple_of(2) {
        return None;
    }
    (0..token.len())
        .step_by(2)
        .map(|start| {
            token
                .get(start..start + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect()
}

/// Returns the legacy tile section of `legacy.tiles`.
pub fn read(source: &SourceFile) -> Result<LegacyTiles, CheckedFile> {
    let mut diagnostics = Vec::new();
    let mut section = LegacyTileSection {
        run_lists: Default::default(),
        base_tiles: Vec::new(),
        depth_words: Vec::new(),
        overlay_tiles: Vec::new(),
        parallax_tiles: Vec::new(),
    };
    let mut raw = None;
    let mut list: Option<usize> = None;
    let mut header = false;
    let mut offset = 0;
    for line in source.text.split_inclusive('\n') {
        let span = offset..offset + line.trim_end().len();
        offset += line.len();
        let tokens: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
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
        if *kind == "raw" {
            raw = hex_bytes(rest.first().copied().unwrap_or(""));
            if raw.is_none() {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    span,
                    "a `raw` record needs an even number of hexadecimal digits",
                ));
            }
            continue;
        }
        let values = words(rest);
        let fits = match (*kind, values.as_deref()) {
            ("list", Some([number])) => {
                let expected = list.map_or(0, |list| list + 1);
                let fits = usize::from(*number) == expected && expected < 4;
                list = Some(expected);
                fits
            }
            ("run", Some([key, index, count])) if *key != LIST_END => {
                match list.and_then(|list| section.run_lists.get_mut(list)) {
                    Some(runs) => {
                        runs.push(TileRun {
                            key: *key,
                            index: *index,
                            count: *count,
                        });
                        true
                    }
                    None => false,
                }
            }
            ("base", Some(record)) => match <[u16; 4]>::try_from(record) {
                Ok(record) => {
                    section.base_tiles.push(record);
                    true
                }
                Err(_) => false,
            },
            ("depth", Some([word])) => {
                section.depth_words.push(*word);
                true
            }
            ("overlay", Some(record)) => match <[u16; 7]>::try_from(record) {
                Ok(record) => {
                    section.overlay_tiles.push(record);
                    true
                }
                Err(_) => false,
            },
            ("parallax", Some(record)) => match <[u16; 5]>::try_from(record) {
                Ok(record) => {
                    section.parallax_tiles.push(record);
                    true
                }
                Err(_) => false,
            },
            _ => false,
        };
        if !fits {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                "a record needs `list n` (in order), `run key index count`, or a `base`, `depth`, `overlay`, or `parallax` record with 4, 1, 7, or 5 words",
            ));
        }
    }
    if raw.is_none() && list != Some(3) {
        diagnostics.push(Diagnostic::error(
            Code::Syntax,
            0..0,
            "the file needs the run lists 0 to 3",
        ));
    }
    match diagnostics.is_empty() {
        true => Ok(match raw {
            Some(bytes) => LegacyTiles::Raw(bytes),
            None => LegacyTiles::Tables(section),
        }),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}
