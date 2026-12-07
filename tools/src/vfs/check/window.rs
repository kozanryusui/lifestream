//! Checks that `window.bin` writes its glyph width table back and reads the packed file back.

use super::report::CheckOutcome;

use anyhow::{ensure, Result};
use lifestream_formats::WindowBin;
use lifestream_vfs::{VFSPath, VFS};

/// Recognizes `window.bin`.
pub(super) fn matches_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("window.bin")
}

/// Parses `window.bin`, packs it, and compares the glyph width table that the packed file holds.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    let result = (|| -> Result<()> {
        let file = WindowBin::from_packed(&vfs.get(path)?)?;
        let packed = WindowBin::from_packed(&file.to_bytes()?)?;
        ensure!(
            packed.glyph_widths == file.glyph_widths,
            "the packed window.bin does not read back to the stock glyph width table"
        );
        Ok(())
    })();
    match result {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}
