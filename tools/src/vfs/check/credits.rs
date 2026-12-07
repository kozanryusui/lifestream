//! Checks that `people.bin` writes back byte for byte.

use super::report::CheckOutcome;

use anyhow::{ensure, Result};
use lifestream_formats::credits::CreditLines;
use lifestream_formats::Parsable;
use lifestream_vfs::{VFSPath, VFS};
use std::io::Cursor;

/// Recognizes `people.bin`.
pub(super) fn matches_name(name: &str) -> bool {
    CreditLines::is_supported_file_name(name)
}

/// Parses `people.bin`, writes it, and compares the bytes with the stock file.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    let result = (|| -> Result<()> {
        let data = vfs.get(path)?;
        let lines = CreditLines::from_reader(&mut Cursor::new(&data))?;
        ensure!(
            lines.to_bytes()? == data,
            "the written people.bin differs from the stock file"
        );
        Ok(())
    })();
    match result {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}
