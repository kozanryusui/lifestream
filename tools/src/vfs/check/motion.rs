//! Checks battle motion framing and bounded pose decoding against installation data.
//!
//! The compatibility scan reports short records separately. Complete records
//! must decode their declared frame counts within their payload boundaries.
//! Every bank must write back byte for byte.

use super::compare;
use super::report::CheckOutcome;

use anyhow::{Context, Result};
use lifestream_formats::battle::{MotionBank, MotionPayload};
use lifestream_formats::Parsable;
use lifestream_vfs::{VFSPath, VFS};

/// Recognizes motion bank members for the battle scan.
pub(super) fn matches_name(filename: &str) -> bool {
    MotionBank::is_supported_file_name(filename)
}

/// Recognizes named motion banks by extension.
pub(super) fn matches_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("a00")
}

/// Reports record framing and complete-payload decoding failures.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    if !path.as_str().starts_with("ff7/data/battle/") {
        return CheckOutcome::Skipped;
    }
    match inspect(vfs, path) {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Decodes complete records, counts short records requiring compatibility poses, and checks the bank writer.
fn inspect(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let stock = vfs.get(path)?;
    let bank = MotionBank::from_bytes(&stock)?;
    compare(&stock, &bank.to_bytes()?)?;
    let mut short_count = 0;
    let mut frame_count = 0;
    for (index, record) in bank.records.iter().enumerate() {
        match record.payload {
            MotionPayload::Short { .. } => short_count += 1,
            MotionPayload::Packed { .. } => {
                let frames = record.decode().with_context(|| format!("motion {index}"))?;
                frame_count += frames.len();
            }
        }
    }
    println!(
        "{}: {} records, {frame_count} decoded frames, {short_count} short records",
        path.filename(),
        bank.records.len()
    );
    Ok(())
}
