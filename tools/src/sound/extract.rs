//! Extracts all sound effects from the FF7 VFS as WAV files.
//!
//! Parses `audio.fmt` to build a [`SoundAtlas`], then writes each populated
//! entry as a standalone `.wav` file into the output directory.

use crate::data::DataPath;

use std::io::Cursor;
use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use lifestream_formats::{Parsable, SoundAtlas};
use lifestream_vfs::VFSPath;

/// Options of the sound extraction.
#[derive(Args)]
pub struct Options {
    /// Output directory for the extracted WAV files.
    #[arg(short, long, default_value = "debug/sounds")]
    output: PathBuf,
}

/// Writes every populated sound atlas entry as a WAV file.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;

    // Load audio.fmt via the VFS.
    let fmt_path = VFSPath::from("ff7/data/sound/audio.fmt".to_string());
    let fmt_data = vfs.get(&fmt_path)?;
    let atlas = SoundAtlas::from_bytes(&fmt_data)?;

    // Load audio.dat into memory so we can seek into it.
    let dat_path = VFSPath::from("ff7/data/sound/audio.dat".to_string());
    let dat_data = vfs.get(&dat_path)?;

    std::fs::create_dir_all(&args.output)?;

    let mut count = 0u32;
    for id in 1..=750u16 {
        let entry = match atlas.get(id) {
            Some(e) => e,
            None => continue,
        };
        if entry.data_length == 0 {
            continue;
        }

        let mut cursor = Cursor::new(&dat_data);
        let wav = atlas.read_wav(id, &mut cursor)?;

        let filename = args.output.join(format!("{:04}.wav", id));
        std::fs::write(&filename, &wav)?;
        count += 1;

        println!(
            "{}: {}Hz {}ch, {} bytes{}",
            filename.display(),
            entry.sample_rate,
            entry.channels,
            entry.data_length,
            if entry.loops { " (loop)" } else { "" }
        );
    }

    println!("\nExtracted {} sound effects.", count);
    Ok(())
}
