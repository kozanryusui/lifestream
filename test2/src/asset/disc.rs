//! Decompiles and compiles the textures of `cd/disc_us.lgp`: the disc change and game over screens.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `disc/<stem>.toml`, `disc/<stem>.png` | Member `<stem>.tex` of `cd/disc_us.lgp`; see the texture schema |
//!
//! The disc change and game over loaders draw fixed regions of each texture,
//! so [`archive_texture::compile`] warns about texture layouts other than stock.

use crate::asset::archive_texture::{self, Layout};
use crate::asset::model::{compare, texture};
use crate::diagnostic::Severity;
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{Outcome, Report};

use anyhow::{Context, Result};
use lifestream_vfs::{VFSPath, VFS};
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};

/// Archive of the disc change and game over textures.
const ARCHIVE: &str = "cd/disc_us.lgp";

/// File name of the archive.
const ARCHIVE_NAME: &str = "disc_us.lgp";

/// VFS folder of the archive members.
const MEMBER_FOLDER: &str = "ff7/data/cd/";

/// Catalog folder of the sources.
const FOLDER: &str = "disc";

/// Character image stems: each has the parts `_a` to `_d` and `_x`.
const CHARACTERS: [&str; 9] = [
    "aeris", "barr", "cid", "cloud", "kets", "red", "tifa", "vinc", "yuff",
];

/// Returns the stock layout of a member stem, or `None` when no loader requests the member.
fn stock_layout(stem: &str) -> Option<Layout> {
    let layout = |width, height| {
        Some(Layout {
            width,
            height,
            rows: 1,
            colors: 256,
        })
    };
    if let Some((character, part)) = stem.rsplit_once('_') {
        if CHARACTERS.contains(&character) {
            return match part {
                "a" | "b" | "x" => layout(256, 256),
                "c" | "d" => layout(256, 64),
                _ => None,
            };
        }
    }
    match stem {
        "disk1_a" | "disk1_b" | "disk2_a" | "disk2_b" | "disk3_a" | "disk3_b" => layout(256, 256),
        "disk1_x" | "disk2_x" | "disk3_x" => layout(256, 128),
        "e_over_a" | "e_over_b" | "e_over_d" | "e_over_e" | "e_over_la" => layout(256, 256),
        "e_over_c" | "e_over_f" => layout(64, 256),
        "e_over_lb" => layout(32, 256),
        _ => None,
    }
}

/// Decompiles the textures into `catalog/disc/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    let folder = catalog.join(FOLDER);
    fs::create_dir_all(&folder)?;
    for name in archive_texture::members(vfs, MEMBER_FOLDER, ARCHIVE_NAME) {
        let stem = name.strip_suffix(".tex").unwrap_or(&name);
        let data = vfs.get(VFSPath::from(format!("{MEMBER_FOLDER}{name}").as_str()))?;
        let (settings, png) = texture::render(&data).with_context(|| name.clone())?;
        fs::write(folder.join(format!("{stem}.toml")), settings)?;
        fs::write(folder.join(format!("{stem}.png")), png)?;
    }
    Ok(())
}

/// Returns no further texture warning; these textures have no extra palette rule.
fn no_warning(_stem: &str, _rows: u32) -> Option<String> {
    None
}

/// Compiles `catalog/disc/` into members of `cd/disc_us.lgp`.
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
            "disc change or game over",
            stock_layout,
            no_warning,
            &mut checked_files,
        )? {
            output.write(Path::new(ARCHIVE).join(name), bytes)?;
        }
    }
    Ok(checked_files)
}

/// Decompiles the textures into a scratch catalog, compiles it, and compares every member with the stock archive.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-disc-{}", process::id()));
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
    for name in archive_texture::members(vfs, MEMBER_FOLDER, ARCHIVE_NAME) {
        let stock = vfs.get(VFSPath::from(format!("{MEMBER_FOLDER}{name}").as_str()))?;
        let outcome = match compiled.remove(&name) {
            None => Outcome::Failed("the catalog does not produce this member".to_string()),
            Some(rebuilt) => compare(&stock, &rebuilt, &addresses),
        };
        report
            .units
            .push((format!("{ARCHIVE_NAME}/{name}"), outcome));
    }
    for name in compiled.keys() {
        report.units.push((
            format!("{ARCHIVE_NAME}/{name}"),
            Outcome::Failed("the stock archive has no such member".to_string()),
        ));
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}
