//! Decompiles and compiles `cd/cr_us.lgp`: the ending credits lines, their fonts, and the attract artwork.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `credits/<stem>.toml`, `credits/<stem>.png` | Member `<stem>.tex` of `cd/cr_us.lgp`; see the texture schema |
//! | `credits/people.txt` | Member `people.bin` of `cd/cr_us.lgp` |
//!
//! ```text
//! people 1
//! font_ub 1 80 "PRODUCER"
//! small_top_left 0 40 "MASATERU SUZUKI |KENJI KADONISHI"
//! ```
//!
//! A line holds the style, the CLUT row of the style's font, the distance to
//! the next line in hi-res pixels, and the text. The text uses the characters
//! of the font cells ([`CHARACTERS`]); `|` moves the pen to the view centre,
//! which starts the second column of a two-column line. The file has the
//! stock 539 lines: the game reads exactly 539 records.
//!
//! The game replaces the x start of every record when it loads the file, so
//! the source does not hold it and the compiler writes 0. The bytes after the
//! line terminator are not in the source either; the writer rebuilds the
//! stock bytes. The credits and attract loaders draw fixed regions of each
//! texture, so [`archive_texture::compile`] warns about texture layouts other
//! than stock.

use crate::asset::archive_texture::{self, Layout};
use crate::asset::model::{compare, texture};
use crate::asset::reader::{load, parse_number, records};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{Outcome, Report};
use crate::source::{SourceFile, Span};

use anyhow::{Context, Result};
use lifestream_formats::credits::{CreditGlyph, CreditLine, CreditLineStyle, CreditLines};
use lifestream_formats::Parsable;
use lifestream_vfs::{VFSPath, VFS};
use std::fmt::Write;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::{env, process};

/// Archive of the credits resources.
const ARCHIVE: &str = "cd/cr_us.lgp";

/// VFS folder of the archive members.
const MEMBER_FOLDER: &str = "ff7/data/cd/";

/// Member name of the credit lines.
const PEOPLE_BIN: &str = "people.bin";

/// Catalog folder of the credits sources.
const FOLDER: &str = "credits";

/// Catalog file of the credit lines.
const PEOPLE: &str = "people.txt";

/// Header line of the credit lines.
const HEADER: &str = "people 1";

/// Records that the game reads: `0x21b`.
const RECORD_COUNT: usize = 0x21b;

/// Drawing steps of a line: the 48 glyph bytes keep a byte for the terminator.
const MAX_GLYPHS: usize = 47;

/// Palette rows of the stock fonts; the renderers draw a higher row with row 0.
const FONT_ROWS: u8 = 4;

/// Width of the credit view in hi-res pixels.
const VIEW_WIDTH: u32 = 640;

/// Characters of the font cells `0x00` to `0x2f`; every font region has the same cells.
const CHARACTERS: [char; 0x30] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S',
    'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '1', '2', ':', ',', '.', '&', '(', ')', '\'', '“', '”', '-',
    '3', 'Å', 'Á', 'Ä', 'Ó', 'Ö', 'É', 'È', 'Ü', ' ',
];

/// Character that stands for the centre control `0x30`.
const CENTER: char = '|';

/// Advances of the font cells in hi-res pixels for the large styles; the small styles use half.
const ADVANCES: [u32; 0x30] = [
    30, 26, 27, 28, 25, 24, 29, 27, 11, 17, 28, 22, 32, 27, 32, 28, 32, 27, 26, 26, 28, 29, 32, 30,
    29, 28, 16, 21, 10, 10, 10, 30, 14, 15, 10, 19, 20, 18, 22, 32, 30, 30, 32, 32, 25, 25, 26, 32,
];

/// Source names of the line styles.
const STYLES: [(&str, CreditLineStyle); 6] = [
    ("font", CreditLineStyle::Font),
    ("font_ub", CreditLineStyle::FontUb),
    ("font_ua", CreditLineStyle::FontUa),
    ("small_top_left", CreditLineStyle::SmallTopLeft),
    ("small_bottom_left", CreditLineStyle::SmallBottomLeft),
    ("small_top_right", CreditLineStyle::SmallTopRight),
];

/// Returns the stock layout of a member stem, or `None` when no loader requests the member.
fn stock_layout(stem: &str) -> Option<Layout> {
    let layout = |width, height, colors| {
        Some(Layout {
            width,
            height,
            rows: 1,
            colors,
        })
    };
    let card = stem
        .strip_prefix("name")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|digit| ('1'..='8').contains(&digit));
    match stem {
        "font" | "font_ua" | "font_ub" | "font_s" => Some(Layout {
            width: 256,
            height: 256,
            rows: u32::from(FONT_ROWS),
            colors: 16,
        }),
        "after_1" => layout(256, 128, 16),
        "ff7logo" | "ff7logo_a" | "ff7logo_b" | "ff7logo_c" | "ff7logo_d" => layout(256, 256, 256),
        "opback1" | "opback_a" | "opback_b" | "opback_d" | "opback_e" => layout(256, 256, 256),
        "opback_c" | "opback_f" => layout(128, 256, 256),
        "opback2" => layout(64, 256, 256),
        _ if card && stem.len() == 5 => layout(128, 256, 16),
        _ if card && stem.len() == 7 && (stem.ends_with("_a") || stem.ends_with("_b")) => {
            layout(256, 256, 16)
        }
        _ => None,
    }
}

/// Returns the source name of a line style.
fn style_name(style: &CreditLineStyle) -> &'static str {
    STYLES
        .iter()
        .find(|(_, candidate)| candidate == style)
        .map_or("font", |(name, _)| name)
}

/// Returns the text of the credit lines.
fn render_lines(lines: &CreditLines) -> String {
    let mut out = format!("{HEADER}\n");
    for line in &lines.lines {
        let text: String = line
            .glyphs
            .iter()
            .map(|glyph| match glyph {
                CreditGlyph::Cell(cell) => {
                    CHARACTERS.get(usize::from(*cell)).copied().unwrap_or(' ')
                }
                CreditGlyph::Center => CENTER,
            })
            .collect();
        let _ = writeln!(
            out,
            "{} {} {} \"{text}\"",
            style_name(&line.style),
            line.clut,
            line.advance
        );
    }
    out
}

/// Returns the width in hi-res pixels that a line covers from the view's left edge.
///
/// A line without the centre control starts so that it is centred; a line
/// with it starts at 0 and draws its second column from the view centre.
fn line_extent(style: &CreditLineStyle, glyphs: &[CreditGlyph]) -> u32 {
    let small = matches!(
        style,
        CreditLineStyle::SmallTopLeft
            | CreditLineStyle::SmallBottomLeft
            | CreditLineStyle::SmallTopRight
    );
    let advance = |glyph: &CreditGlyph| match glyph {
        CreditGlyph::Cell(cell) => {
            let full = ADVANCES.get(usize::from(*cell)).copied().unwrap_or(0);
            if small {
                full >> 1
            } else {
                full
            }
        }
        CreditGlyph::Center => 0,
    };
    match glyphs
        .iter()
        .position(|glyph| *glyph == CreditGlyph::Center)
    {
        None => glyphs.iter().map(advance).sum(),
        Some(center) => {
            let first: u32 = glyphs.iter().take(center).map(advance).sum();
            let second: u32 = glyphs.iter().skip(center + 1).map(advance).sum();
            first.max(VIEW_WIDTH / 2 + second)
        }
    }
}

/// Reads a source line `<style> <clut> <advance> "<text>"`; records its problems in `diagnostics`.
fn read_line(text: &str, span: &Span, diagnostics: &mut Vec<Diagnostic>) -> Option<CreditLine> {
    let mut error = |code, message: String| {
        diagnostics.push(Diagnostic::error(code, span.clone(), message));
    };
    let (head, quoted) = match text.split_once('"') {
        Some(parts) => parts,
        None => {
            error(Code::Syntax, "the line needs a quoted text".to_string());
            return None;
        }
    };
    let Some((body, tail)) = quoted.rsplit_once('"') else {
        error(Code::Syntax, "the text has no closing `\"`".to_string());
        return None;
    };
    let tail = tail.trim();
    if !tail.is_empty() && !tail.starts_with('#') {
        error(Code::Syntax, format!("`{tail}` follows the text"));
        return None;
    }
    let [style, clut, advance] = head.split_whitespace().collect::<Vec<_>>()[..] else {
        error(
            Code::Syntax,
            "the line needs a style, a CLUT row, and an advance before the text".to_string(),
        );
        return None;
    };
    let style = STYLES
        .iter()
        .find(|(name, _)| *name == style)
        .map(|(_, style)| *style);
    if style.is_none() {
        let names: Vec<String> = STYLES.iter().map(|(name, _)| format!("`{name}`")).collect();
        error(
            Code::Kind,
            format!("the style needs one of {}", names.join(", ")),
        );
    }
    let clut = parse_number::<u8>(clut);
    if clut.is_none() {
        error(
            Code::Range,
            "the CLUT row needs a number from 0 to 255".to_string(),
        );
    }
    let advance = parse_number::<u16>(advance);
    if advance.is_none() {
        error(
            Code::Range,
            "the advance needs a number from 0 to 65535".to_string(),
        );
    }
    let mut glyphs = Vec::new();
    let mut unknown = String::new();
    for character in body.chars() {
        match (character, CHARACTERS.iter().position(|c| *c == character)) {
            (CENTER, _) => glyphs.push(CreditGlyph::Center),
            (_, Some(cell)) => glyphs.push(CreditGlyph::Cell(u8::try_from(cell).unwrap_or(0))),
            (_, None) if !unknown.contains(character) => unknown.push(character),
            (_, None) => {}
        }
    }
    if !unknown.is_empty() {
        error(
            Code::Text,
            format!("`{unknown}` have no font cells; `|` is the centre control"),
        );
    }
    if glyphs.len() > MAX_GLYPHS {
        error(
            Code::Capacity,
            format!(
                "the text has {} characters; a line holds {MAX_GLYPHS} before its terminator",
                glyphs.len()
            ),
        );
    }
    Some(CreditLine {
        style: style?,
        clut: clut?,
        x: 0,
        glyphs,
        advance: advance?,
    })
}

/// Returns the warnings of a credit line that compiles but draws other than intended.
fn line_warnings(line: &CreditLine, span: &Span) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    let mut warn = |message: String| {
        warnings.push(Diagnostic::warning(Code::Behavior, span.clone(), message));
    };
    if line.clut >= FONT_ROWS {
        warn(format!(
            "the stock fonts have {FONT_ROWS} palette rows; row {} draws with row 0",
            line.clut
        ));
    }
    if line.advance % 2 == 1 {
        warn(format!(
            "the advance {} is odd; the scroll moves 2 pixels per step and lo-res halves the advance",
            line.advance
        ));
    }
    let extent = line_extent(&line.style, &line.glyphs);
    if extent > VIEW_WIDTH {
        warn(format!(
            "the line covers {extent} pixels; the {VIEW_WIDTH}-pixel view clips it"
        ));
    }
    warnings
}

/// Returns the credit lines of a `people.txt` file, or `None` when it has errors, and its diagnostics.
fn read_lines(source: &SourceFile) -> (Option<CreditLines>, Vec<Diagnostic>) {
    let (rows, mut diagnostics) = records(source, HEADER);
    let mut lines = Vec::with_capacity(RECORD_COUNT);
    let mut last_span = 0..0;
    for (span, _) in rows {
        last_span = span.clone();
        let text = source.text.get(span.clone()).unwrap_or_default();
        if let Some(line) = read_line(text, &span, &mut diagnostics) {
            diagnostics.extend(line_warnings(&line, &span));
            lines.push(line);
        }
    }
    let line_errors = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error);
    // A line with errors is missing from the count, so the count check waits for clean lines.
    if lines.len() != RECORD_COUNT && !line_errors {
        diagnostics.push(Diagnostic::error(
            Code::Length,
            last_span,
            format!(
                "the file has {} lines instead of {RECORD_COUNT}; the game reads exactly {RECORD_COUNT} records",
                lines.len()
            ),
        ));
    }
    let failed = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error);
    ((!failed).then_some(CreditLines { lines }), diagnostics)
}

/// Returns the catalog files of the credits resources by path relative to the catalog.
fn sources(vfs: &VFS) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let folder = Path::new(FOLDER);
    let mut files = Vec::new();
    for name in archive_texture::members(vfs, MEMBER_FOLDER, "cr_us.lgp") {
        let data = vfs.get(VFSPath::from(format!("{MEMBER_FOLDER}{name}").as_str()))?;
        match name.strip_suffix(".tex") {
            Some(stem) => {
                let (settings, png) = texture::render(&data).with_context(|| name.clone())?;
                files.push((folder.join(format!("{stem}.toml")), settings.into_bytes()));
                files.push((folder.join(format!("{stem}.png")), png));
            }
            None => {
                let lines = CreditLines::from_reader(&mut Cursor::new(&data))?;
                files.push((folder.join(PEOPLE), render_lines(&lines).into_bytes()));
            }
        }
    }
    Ok(files)
}

/// Decompiles the credits resources into `catalog/credits/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    for (path, bytes) in sources(vfs)? {
        let target = catalog.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))?;
    }
    Ok(())
}

/// Returns no further texture warning; the credits textures have no extra palette rule.
fn no_warning(_stem: &str, _rows: u32) -> Option<String> {
    None
}

/// Compiles `catalog/credits/` into members of `cd/cr_us.lgp`.
///
/// Returns the diagnostics of every file that has any. Members without a
/// source come from the stock archive when the output packs it.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join(FOLDER);
    let mut checked_files = Vec::new();
    let mut paths: Vec<PathBuf> = match fs::read_dir(&folder) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "toml")
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    paths.sort();
    for path in &paths {
        if let Some((name, bytes)) = archive_texture::compile(
            &folder,
            path,
            "credits",
            stock_layout,
            no_warning,
            &mut checked_files,
        )? {
            output.write(Path::new(ARCHIVE).join(name), bytes)?;
        }
    }
    if folder.join(PEOPLE).is_file() {
        match load(&folder, PEOPLE) {
            Ok(source) => {
                let (lines, diagnostics) = read_lines(&source);
                if let Some(lines) = lines {
                    output.write(Path::new(ARCHIVE).join(PEOPLE_BIN), lines.to_bytes()?)?;
                }
                if !diagnostics.is_empty() {
                    checked_files.push(CheckedFile {
                        source,
                        diagnostics,
                    });
                }
            }
            Err(file) => checked_files.push(file),
        }
    }
    Ok(checked_files)
}

/// Decompiles the credits resources into a scratch catalog, compiles it, and compares every member with the stock archive.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-credits-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let catalog = scratch.join("catalog");
    decompile_all(vfs, &catalog)?;
    let mut output = Output::new(None);
    let checked_files = compile_all(&catalog, &mut output)?;
    let mut report = Report::default();
    for file in &checked_files {
        let message = file
            .diagnostics
            .first()
            .map_or(String::new(), |diagnostic| diagnostic.message.clone());
        let severity = match file
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
        {
            true => "does not compile",
            false => "compiles with warnings",
        };
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!("the source {severity}: {message}")),
        ));
    }
    let mut compiled = output
        .archives
        .remove(Path::new(ARCHIVE))
        .unwrap_or_default();
    let addresses = [texture::PALETTE_ADDRESS, texture::PIXEL_ADDRESS];
    for name in archive_texture::members(vfs, MEMBER_FOLDER, "cr_us.lgp") {
        let stock = vfs.get(VFSPath::from(format!("{MEMBER_FOLDER}{name}").as_str()))?;
        let outcome = match compiled.remove(&name) {
            None => Outcome::Failed("the catalog does not produce this member".to_string()),
            Some(rebuilt) if name == PEOPLE_BIN => match rebuilt == stock {
                true => Outcome::Identical,
                false => Outcome::Failed("the rebuilt bytes differ".to_string()),
            },
            Some(rebuilt) => compare(&stock, &rebuilt, &addresses),
        };
        report.units.push((format!("cr_us.lgp/{name}"), outcome));
    }
    for name in compiled.keys() {
        report.units.push((
            format!("cr_us.lgp/{name}"),
            Outcome::Failed("the stock archive has no such member".to_string()),
        ));
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}
