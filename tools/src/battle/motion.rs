//! Inspects motion-bank framing and selected decoded battle poses.
//!
//! The tool reads an arbitrary motion member through the VFS and the format
//! parser. Header listings distinguish body and weapon tracks; selected slots
//! expose native root displacement and Q12 joint angles without engine execution.

use crate::data::DataPath;

use anyhow::{Context, Result};
use clap::Args;
use lifestream_formats::battle::MotionBank;
use lifestream_vfs::VFSPath;

/// Selects a motion bank and an optional pose decode.
#[derive(Args)]
pub struct Options {
    /// Virtual motion-bank path, including the ff7/data prefix.
    bank: String,
    /// Zero-based motion slot whose first and last native poses are printed.
    #[arg(long)]
    slot: Option<usize>,
}

/// Lists motion headers and decodes the caller-selected slot.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let bank: MotionBank = vfs.get_parsed(VFSPath::from(args.bank.as_str()))?;
    for (index, motion) in bank.records.iter().enumerate() {
        println!(
            "slot {index}: {} joints, {} frames",
            motion.joint_count, motion.frame_count
        );
    }
    if let Some(slot) = args.slot {
        let frames = bank
            .records
            .get(slot)
            .context("missing selected motion")?
            .decode()?;
        println!("decoded {} frames", frames.len());
        if let Some(first) = frames.first() {
            println!("first: {first:?}");
        }
        if let Some(last) = frames.last() {
            println!("last: {last:?}");
        }
    }
    Ok(())
}
