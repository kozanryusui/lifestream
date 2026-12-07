//! Writes and reads `background/palettes.toml`, the palette rows of field
//! section 3 and the transparency flags of section 8.
//!
//! | Key | Value |
//! | --- | --- |
//! | `transparent_rows` | Rows whose source index 0 draws transparent, 0 to 19 |
//! | `colors_per_row` | Colors in each row, at most 256; written only when not 256 |
//! | `origin` | Unused palette area origin; written only when not `[0, 480]` |
//! | `size_bias` | Difference of the stored size word from the computed size, in bytes; written only when not 0 (field `onna_4`: -512) |
//! | `row[].colors` | Raw 16-bit RGB555 colors with bit 15 |
//!
//! The game stores 20 transparency flags, also for rows that do not exist.

use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use lifestream_formats::fld::{PaletteSection, Transparency};
use std::fmt::Write;

/// Number of transparency flags.
const FLAGS: usize = 20;

/// Row length of every stock palette.
const DEFAULT_ROW: u16 = 256;

/// Palette area origin of every stock palette.
const DEFAULT_ORIGIN: [u16; 2] = [0, 480];

/// Colors per line of a color list.
const COLORS_PER_LINE: usize = 16;

/// Returns the text of `palettes.toml`.
pub fn render(palettes: &PaletteSection, flags: &[Transparency]) -> String {
    let mut out = String::from("schema_version = 1\n");
    let rows: Vec<String> = flags
        .iter()
        .enumerate()
        .filter(|(_, flag)| matches!(flag, Transparency::Enabled))
        .map(|(row, _)| row.to_string())
        .collect();
    let _ = writeln!(out, "transparent_rows = [{}]", rows.join(", "));
    if palettes.colors_per_row != DEFAULT_ROW {
        let _ = writeln!(out, "colors_per_row = {}", palettes.colors_per_row);
    }
    if [palettes.origin_x, palettes.origin_y] != DEFAULT_ORIGIN {
        let _ = writeln!(
            out,
            "origin = [{}, {}]",
            palettes.origin_x, palettes.origin_y
        );
    }
    if palettes.size_bias != 0 {
        let _ = writeln!(out, "size_bias = {}", palettes.size_bias);
    }
    for row in &palettes.rows {
        let _ = writeln!(out, "\n[[row]]\ncolors = [");
        for line in row.chunks(COLORS_PER_LINE) {
            let words: Vec<String> = line.iter().map(|word| format!("0x{word:04x}")).collect();
            let _ = writeln!(out, "    {},", words.join(", "));
        }
        let _ = writeln!(out, "]");
    }
    out
}

/// Returns the palette section and the 20 transparency flags of `palettes.toml`.
pub fn read(source: &SourceFile) -> Result<(PaletteSection, Vec<Transparency>), CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(
        root,
        &[
            "schema_version",
            "transparent_rows",
            "colors_per_row",
            "origin",
            "size_bias",
            "row",
        ],
    );
    let mut flags = vec![Transparency::Disabled; FLAGS];
    for row in reader
        .optional_list(root, "transparent_rows", 0, FLAGS as i64 - 1)
        .unwrap_or_default()
    {
        if let Some(flag) = flags.get_mut(row as usize) {
            *flag = Transparency::Enabled;
        }
    }
    let colors_per_row =
        reader.optional_integer(root, "colors_per_row", 0, 256, i64::from(DEFAULT_ROW)) as u16;
    let [origin_x, origin_y] = match root.contains_key("origin") {
        true => reader
            .integers::<2>(root, "origin", 0, 0xffff)
            .map(|value| value as u16),
        false => DEFAULT_ORIGIN,
    };
    let size_bias = reader.optional_integer(root, "size_bias", -0xffff, 0xffff, 0);
    let mut rows = Vec::new();
    for table in reader.tables(root, "row") {
        reader.known_keys(table, &["colors"]);
        let colors: Vec<u16> = reader
            .optional_list(table, "colors", 0, 0xffff)
            .unwrap_or_default()
            .into_iter()
            .map(|word| word as u16)
            .collect();
        if colors.len() != usize::from(colors_per_row) {
            reader.error(
                table.get("colors"),
                table,
                format!("a row needs {colors_per_row} colors"),
            );
        }
        rows.push(colors);
    }
    match reader.finish(source) {
        None => Ok((
            PaletteSection {
                size_bias,
                origin_x,
                origin_y,
                colors_per_row,
                rows,
            },
            flags,
        )),
        Some(file) => Err(file),
    }
}
