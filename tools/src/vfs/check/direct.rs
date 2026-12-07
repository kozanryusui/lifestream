//! Checks that direct battle packages write back byte for byte.
//!
//! The scan reads `ENEMYnnn.DAT` and `STAGEnn.DAT` packages through the
//! lossless layer: the section table, the enemy joint table with its meshes,
//! the stage meshes, and the embedded TIM texture.

use super::compare;
use super::report::CheckOutcome;

use anyhow::{Context, Result};
use lifestream_formats::battle::{DirectFile, DirectJoints, LmdMesh};
use lifestream_formats::{Parsable, TimFile};
use lifestream_vfs::{VFSPath, VFS};

/// Recognizes direct package names.
pub(super) fn matches_name(filename: &str) -> bool {
    DirectFile::is_supported_file_name(filename)
}

/// Reports roundtrip failures to the compatibility summary.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    match inspect(vfs, path) {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Writes the package and its typed sections back and compares them with the stock bytes.
fn inspect(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let stock = vfs.get(path)?;
    let file = DirectFile::from_bytes(&stock)?;
    compare(&stock, &file.to_bytes()?)?;
    let last = file.sections.len().saturating_sub(1);
    let texture = file
        .sections
        .last()
        .context("direct package has no sections")?;
    compare(texture, &TimFile::from_section(texture)?.to_bytes()?).context("texture")?;
    let stage = path.filename().to_ascii_lowercase().starts_with("stage");
    for (index, section) in file.sections.iter().enumerate().take(last) {
        match (stage, index) {
            (false, 0) => compare(section, &DirectJoints::from_section(section)?.to_section()?)
                .context("joint table")?,
            (true, 1..) => compare(section, &LmdMesh::from_bytes(section)?.to_bytes()?)
                .with_context(|| format!("mesh section {index}"))?,
            _ => {}
        }
    }
    println!("{}: {} sections", path.as_str(), file.sections.len());
    Ok(())
}
