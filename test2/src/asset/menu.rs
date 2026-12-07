//! Decompiles and compiles the menu textures of `menu_us.lgp` and the glyph width table of `window.bin`.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `menu/<stem>.toml`, `menu/<stem>.png` | Member `<stem>.tex` of `menu/menu_us.lgp`; see the texture schema |
//! | `menu/glyph_widths.txt` | Section 2 of `lang-en/kernel/WINDOW.BIN` |
//!
//! ```text
//! glyph_widths 1
//! 33 0 7 # 21 'A'
//! 231 0 12 # FA 00
//! ```
//!
//! A glyph width line holds the glyph index, the pre-advance (0 to 7), and
//! the cursor advance (0 to 31), in logical screen pixels. The comment names
//! the text page (none for the base page, or `FA` to `FE`), the byte after
//! the page prefix, and the character of a base page glyph. The table has
//! the stock 1302 lines in index order: the game stores no length and does
//! not check the index.
//!
//! The game discards the two TIM sections of `WINDOW.BIN`, so the catalog
//! does not hold them and the compiler writes them empty. The menu loaders
//! use fixed cells and palette rows of each texture; a texture with other
//! dimensions or palette rows than the stock texture loads, but shows other
//! pixels, so the compiler warns about it.

use crate::asset::archive_texture::{self, Layout};
use crate::asset::model::{compare, texture};
use crate::asset::reader::{load, parse_number, records};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{Outcome, Report};
use crate::source::SourceFile;

use anyhow::{Context, Result};
use lifestream_formats::common::text::{glyph, Glyph};
use lifestream_formats::WindowBin;
use lifestream_vfs::{VFSPath, VFS};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};

/// Archive of the menu textures.
const ARCHIVE: &str = "menu/menu_us.lgp";

/// VFS folder of the menu textures.
const MEMBER_FOLDER: &str = "ff7/data/menu/";

/// Native path of `window.bin`.
const WINDOW_BIN: &str = "lang-en/kernel/WINDOW.BIN";

/// Catalog folder of the menu sources.
const FOLDER: &str = "menu";

/// Catalog file of the glyph width table.
const GLYPH_WIDTHS: &str = "glyph_widths.txt";

/// Header line of the glyph width table.
const HEADER: &str = "glyph_widths 1";

/// Entries of the stock glyph width table: the `0xFE` page starts at 1092 and has 210 glyphs.
const GLYPH_COUNT: usize = 1092 + 210;

/// Text pages of the glyph width table: page prefix byte and first index.
const PAGES: [(Option<u8>, usize); 6] = [
    (None, 0),
    (Some(0xfa), 231),
    (Some(0xfb), 441),
    (Some(0xfc), 672),
    (Some(0xfd), 882),
    (Some(0xfe), 1092),
];

/// Palette rows that the clock digits of the `btl_win` atlases need: they use row `0x0c`.
const CLOCK_ROWS: u32 = 0x0c + 1;

/// Portrait members: the mode 2 portrait is `<stem>.tex`, the other modes use `<stem>_l.tex`.
const PORTRAITS: [&str; 12] = [
    "cloud", "barre", "tifa", "earith", "red", "yufi", "ketc", "bins", "cido", "pcloud", "pcefi",
    "choco",
];

/// Font and window atlas members.
const ATLASES: [&str; 16] = [
    "usfont_h",
    "usfont_l",
    "usfont_a_h",
    "usfont_a_l",
    "usfont_b_h",
    "usfont_b_l",
    "btl_win_h",
    "btl_win_l",
    "btl_win_a_h",
    "btl_win_a_l",
    "btl_win_b_h",
    "btl_win_b_l",
    "btl_win_c_h",
    "btl_win_c_l",
    "btl_win_d_h",
    "btl_win_d_l",
];

/// Returns the stock layout of a member stem, or `None` when no loader requests the member.
fn stock_layout(stem: &str) -> Option<Layout> {
    let layout = |width, height, rows, colors| {
        Some(Layout {
            width,
            height,
            rows,
            colors,
        })
    };
    if PORTRAITS.contains(&stem) {
        return layout(128, 128, 1, 256);
    }
    if stem
        .strip_suffix("_l")
        .is_some_and(|portrait| PORTRAITS.contains(&portrait))
    {
        return layout(64, 64, 1, 256);
    }
    if ATLASES.contains(&stem) {
        return layout(256, 256, 16, 16);
    }
    match stem {
        "buster" => layout(256, 256, 1, 256),
        "colo" | "coloa" => layout(256, 256, 16, 16),
        "colob" => layout(64, 256, 16, 16),
        "coloc" => layout(256, 64, 16, 16),
        "ketcy2" => layout(128, 256, 3, 16),
        "ketcy2a" => layout(256, 256, 3, 16),
        "ketcy2b" => layout(256, 32, 3, 16),
        "zeni" => layout(64, 32, 1, 16),
        "zeni_h" => layout(128, 64, 1, 16),
        _ => None,
    }
}

/// Returns the comment of a glyph width line: the page, the byte, and the character of a base page glyph.
fn glyph_comment(index: usize) -> String {
    let (prefix, start) = PAGES
        .iter()
        .rev()
        .find(|(_, start)| *start <= index)
        .copied()
        .unwrap_or((None, 0));
    let byte = index - start;
    match prefix {
        Some(prefix) => format!("{prefix:02X} {byte:02X}"),
        None => match u8::try_from(byte).ok().and_then(glyph) {
            Some(Glyph::Character(character)) => format!("{byte:02X} '{character}'"),
            _ => format!("{byte:02X}"),
        },
    }
}

/// Returns the text of a glyph width table.
fn render_widths(widths: &[u8]) -> String {
    let mut out = format!("{HEADER}\n");
    for (index, raw) in widths.iter().enumerate() {
        let _ = writeln!(
            out,
            "{index} {} {} # {}",
            raw >> 5,
            raw & 0x1f,
            glyph_comment(index)
        );
    }
    out
}

/// Returns the glyph width table of a `glyph_widths.txt` file.
fn read_widths(source: &SourceFile) -> Result<Vec<u8>, CheckedFile> {
    let (lines, mut diagnostics) = records(source, HEADER);
    let mut widths = Vec::with_capacity(GLYPH_COUNT);
    let mut last_span = 0..0;
    for (span, tokens) in lines {
        last_span = span.clone();
        let fields = match tokens.as_slice() {
            [index, pre, advance] => parse_number::<usize>(index)
                .zip(parse_number::<u8>(pre))
                .zip(parse_number::<u8>(advance))
                .map(|((index, pre), advance)| (index, pre, advance)),
            _ => None,
        };
        let Some((index, pre, advance)) = fields else {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!("`{}` is not a glyph width line", tokens.join(" ")),
            ));
            continue;
        };
        if index != widths.len() {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                span.clone(),
                format!(
                    "glyph {index} is out of order; the next glyph is {}",
                    widths.len()
                ),
            ));
        }
        if pre > 7 || advance > 31 {
            diagnostics.push(Diagnostic::error(
                Code::Range,
                span,
                format!(
                    "glyph {index} needs a pre-advance from 0 to 7 and an advance from 0 to 31"
                ),
            ));
        }
        widths.push((pre << 5) | (advance & 0x1f));
    }
    if widths.len() != GLYPH_COUNT {
        diagnostics.push(Diagnostic::error(
            Code::Length,
            last_span,
            format!(
                "the table has {} glyphs instead of {GLYPH_COUNT}; the text pages index the stock table",
                widths.len()
            ),
        ));
    }
    match diagnostics.is_empty() {
        true => Ok(widths),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}

/// Returns the catalog files of the menu resources by path relative to the catalog.
fn sources(vfs: &VFS) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let folder = Path::new(FOLDER);
    let mut files = Vec::new();
    for name in members(vfs) {
        let stem = name.strip_suffix(".tex").unwrap_or(&name);
        let path = VFSPath::from(format!("{MEMBER_FOLDER}{name}").as_str());
        let (settings, png) = texture::render(&vfs.get(&path)?).with_context(|| name.clone())?;
        files.push((folder.join(format!("{stem}.toml")), settings.into_bytes()));
        files.push((folder.join(format!("{stem}.png")), png));
    }
    let window: WindowBin = vfs.get_parsed(VFSPath::from(
        format!("ff7/data/{}", WINDOW_BIN.to_ascii_lowercase()).as_str(),
    ))?;
    files.push((
        folder.join(GLYPH_WIDTHS),
        render_widths(&window.glyph_widths).into_bytes(),
    ));
    Ok(files)
}

/// Returns the sorted member names of `menu_us.lgp`.
fn members(vfs: &VFS) -> Vec<String> {
    let mut names: Vec<String> = vfs
        .file_list()
        .filter_map(|path| path.as_str().strip_prefix(MEMBER_FOLDER))
        .filter(|name| !name.contains('/'))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

/// Decompiles the menu textures and the glyph width table into `catalog/menu/`.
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

/// Returns the clock warning of a `btl_win` atlas with fewer than [`CLOCK_ROWS`] palette rows.
fn clock_warning(stem: &str, rows: u32) -> Option<String> {
    (stem.starts_with("btl_win") && rows < CLOCK_ROWS).then(|| {
        format!(
            "the palette has {rows} rows; the clock digits draw with row 0x0c, so they draw with row 0"
        )
    })
}

/// Compiles `catalog/menu/` into members of `menu/menu_us.lgp` and `lang-en/kernel/WINDOW.BIN`.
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
            "menu",
            stock_layout,
            clock_warning,
            &mut checked_files,
        )? {
            output.write(Path::new(ARCHIVE).join(name), bytes)?;
        }
    }
    if folder.join(GLYPH_WIDTHS).is_file() {
        match load(&folder, GLYPH_WIDTHS).and_then(|source| read_widths(&source)) {
            Ok(glyph_widths) => output.write(WINDOW_BIN, WindowBin { glyph_widths }.to_bytes()?)?,
            Err(file) => checked_files.push(file),
        }
    }
    Ok(checked_files)
}

/// Decompiles the menu resources into a scratch catalog, compiles it, and compares every member and the glyph width table with the stock data.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-menu-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let catalog = scratch.join("catalog");
    let built = scratch.join("output");
    decompile_all(vfs, &catalog)?;
    let mut output = Output::new(Some(&built));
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
    for name in members(vfs) {
        let stock = vfs.get(VFSPath::from(format!("{MEMBER_FOLDER}{name}").as_str()))?;
        let outcome = match compiled.remove(&name) {
            None => Outcome::Failed("the catalog does not produce this member".to_string()),
            Some(rebuilt) => compare(&stock, &rebuilt, &addresses),
        };
        report.units.push((format!("menu_us.lgp/{name}"), outcome));
    }
    for name in compiled.keys() {
        report.units.push((
            format!("menu_us.lgp/{name}"),
            Outcome::Failed("the stock archive has no such member".to_string()),
        ));
    }
    let stock: WindowBin = vfs.get_parsed(VFSPath::from(
        format!("ff7/data/{}", WINDOW_BIN.to_ascii_lowercase()).as_str(),
    ))?;
    let outcome = match fs::read(built.join(WINDOW_BIN)) {
        Ok(rebuilt) => match WindowBin::from_packed(&rebuilt) {
            Ok(rebuilt) if rebuilt.glyph_widths == stock.glyph_widths => {
                Outcome::Normalized("the TIM sections that the game discards are empty".to_string())
            }
            Ok(_) => Outcome::Failed("the glyph width table differs".to_string()),
            Err(error) => Outcome::Failed(format!("the rebuilt file does not read: {error}")),
        },
        Err(_) => Outcome::Failed("the compiler wrote no file".to_string()),
    };
    report.units.push((WINDOW_BIN.to_string(), outcome));
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}
