//! Compiles the texture sources of an archive whose loaders draw fixed regions.
//!
//! The menu and credits archives hold TEX members that the game loads by
//! name and draws with fixed UVs and palette rows. A texture with other
//! dimensions or palette rows than the stock texture loads, but shows other
//! pixels, so [`compile`] warns about it. A source whose stem no loader
//! requests is an error.

use crate::asset::model::texture;
use crate::asset::reader::load;
use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::Result;
use lifestream_formats::{Parsable, TextureFile};
use lifestream_vfs::VFS;
use std::fs;
use std::path::Path;

/// Stock layout of an archive texture.
pub struct Layout {
    /// Width in texture pixels.
    pub width: u32,
    /// Height in texture pixels.
    pub height: u32,
    /// Palette rows.
    pub rows: u32,
    /// Colors per palette row.
    pub colors: u32,
}

/// Returns the sorted names of the members of `archive` below the VFS folder `folder`.
///
/// Several archives can share a VFS folder, as `cr_us.lgp` and
/// `disc_us.lgp` share `cd/`, so the archive file name selects the members.
pub fn members(vfs: &VFS, folder: &str, archive: &str) -> Vec<String> {
    let mut names: Vec<String> = vfs
        .file_list()
        .filter(|path| {
            vfs.archive_of(path.as_str())
                .and_then(Path::file_name)
                .is_some_and(|name| name.eq_ignore_ascii_case(archive))
        })
        .filter_map(|path| path.as_str().strip_prefix(folder))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

/// Returns a checked file of `path` with the given diagnostics.
pub fn checked(path: &Path, diagnostics: Vec<Diagnostic>) -> CheckedFile {
    CheckedFile {
        source: SourceFile::new(path.to_path_buf(), String::new()),
        diagnostics,
    }
}

/// Compiles the texture source `path` of `folder`; returns the member name and bytes, or `None` when the source has errors.
///
/// `stock_layout` returns the stock layout of a stem, or `None` when no
/// loader requests the member; `family` names the loaders in that error.
/// `extra` returns a further warning for a stem and its palette row count.
/// Diagnostics go to `checked_files`.
pub fn compile(
    folder: &Path,
    path: &Path,
    family: &str,
    stock_layout: fn(&str) -> Option<Layout>,
    extra: fn(&str, u32) -> Option<String>,
    checked_files: &mut Vec<CheckedFile>,
) -> Result<Option<(String, Vec<u8>)>> {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_default();
    let Some(stock) = stock_layout(&stem) else {
        checked_files.push(checked(
            path,
            vec![Diagnostic::error(
                Code::Name,
                0..0,
                format!("no {family} loader requests `{stem}.tex`"),
            )],
        ));
        return Ok(None);
    };
    let png_path = folder.join(format!("{stem}.png"));
    let png = match fs::read(&png_path) {
        Ok(png) => png,
        Err(error) => {
            checked_files.push(checked(
                path,
                vec![Diagnostic::error(
                    Code::Header,
                    0..0,
                    format!("cannot read {}: {error}", png_path.display()),
                )],
            ));
            return Ok(None);
        }
    };
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let bytes = match load(folder, &file).and_then(|source| texture::read(&source, &png)) {
        Ok(bytes) => bytes,
        Err(file) => {
            checked_files.push(file);
            return Ok(None);
        }
    };
    let texture = TextureFile::from_bytes(&bytes)?;
    let rows = texture
        .stored_colors
        .div_ceil(texture.colors_per_row.max(1));
    let mut warnings = Vec::new();
    if (texture.width, texture.height) != (stock.width, stock.height) {
        warnings.push(format!(
            "the texture is {} by {} instead of {} by {}; the game draws fixed regions, so it shows other pixels",
            texture.width, texture.height, stock.width, stock.height
        ));
    }
    if (rows, texture.colors_per_row) != (stock.rows, stock.colors) {
        warnings.push(format!(
            "the palette has {rows} rows of {} colors instead of {} rows of {}; a missing row draws with row 0",
            texture.colors_per_row, stock.rows, stock.colors
        ));
    }
    warnings.extend(extra(&stem, rows));
    if !warnings.is_empty() {
        checked_files.push(checked(
            path,
            warnings
                .into_iter()
                .map(|message| Diagnostic::warning(Code::Behavior, 0..0, message))
                .collect(),
        ));
    }
    Ok(Some((format!("{stem}.tex"), bytes)))
}
