//! Checks that `co.bin` writes its handicap table back and reads the packed file back.

use super::report::CheckOutcome;

use anyhow::{ensure, Result};
use lifestream_formats::{Parsable, CO};
use lifestream_vfs::{VFSPath, VFS};
use std::io::Cursor;

/// Recognizes `co.bin`.
pub(super) fn matches_name(name: &str) -> bool {
    CO::is_supported_file_name(name)
}

/// Parses `co.bin`, packs it, and compares the handicap table that the packed file holds.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    let result = (|| -> Result<()> {
        let file = CO::from_reader(&mut Cursor::new(vfs.get(path)?))?;
        let packed = CO::from_reader(&mut Cursor::new(file.to_bytes()?))?;
        ensure!(
            packed.handicaps == file.handicaps,
            "the packed co.bin does not read back to the stock handicap table"
        );
        Ok(())
    })();
    match result {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}
