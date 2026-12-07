//! Prints decoded kernel2 battle text entries for inspection.
//!
//! Command-line input selects the data root and an entry range of the battle
//! text section (kernel2 section 16). Each entry prints its decoded characters,
//! including control and substitution codes, in `Debug` form.

use crate::data::DataPath;

use lifestream_formats::Kernel2;

use anyhow::Result;
use clap::Args;

/// Selects the data root and battle text entries to print.
#[derive(Args)]
pub struct Options {
    /// Caller-selected first zero-based entry.
    #[arg(long, default_value_t = 0)]
    first: usize,
    /// Caller-selected number of entries to print.
    #[arg(long, default_value_t = 16)]
    count: usize,
}

/// Loads kernel2 text and prints the selected battle text entries.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let kernel: Kernel2 = vfs.get_parsed("ff7/data/lang-en/kernel/kernel2.bin")?;
    for (index, text) in kernel
        .battle_texts
        .iter()
        .enumerate()
        .skip(args.first)
        .take(args.count)
    {
        println!("{index:#04x}: {:?}", text.text);
    }
    Ok(())
}
