//! Exports the menu font textures as PNG files.
//!
//! The command decodes every menu font texture that the VFS holds with its
//! default palette, prints dimensions, pixel format and palette count, and
//! writes `<texture name>.png` into the output directory. Missing textures are
//! reported and skipped, because installations hold different font sets.

use crate::data::DataPath;

use anyhow::{Context, Result};
use clap::Args;
use image::{save_buffer, ColorType};
use lifestream_formats::TEX;
use lifestream_vfs::VFSPath;
use std::{fs, path::PathBuf};

/// Menu font texture names below `ff7/data/menu/`.
const FONT_TEXTURES: [&str; 6] = [
    "usfont_h",
    "usfont_l",
    "usfont_a_h",
    "usfont_b_h",
    "usfont_a_l",
    "usfont_b_l",
];

/// Options of the font export.
#[derive(Args)]
pub struct Options {
    /// Directory for the PNG files.
    #[arg(long, default_value = "debug/fonts")]
    output: PathBuf,
}

/// Decodes and writes every menu font texture that the VFS holds.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    fs::create_dir_all(&args.output)
        .with_context(|| format!("cannot create {}", args.output.display()))?;
    for name in FONT_TEXTURES {
        let path = VFSPath::from(format!("ff7/data/menu/{name}.tex"));
        if !vfs.file_exists(&path) {
            println!("{name}: not found");
            continue;
        }
        let tex: TEX = vfs.get_parsed(&path)?;
        println!(
            "{name}: {}x{}, {:?}, {} palettes",
            tex.width,
            tex.height,
            tex.pixel_format,
            tex.palettes().len()
        );
        let target = args.output.join(format!("{name}.png"));
        save_buffer(
            &target,
            tex.rgba_data(),
            u32::try_from(tex.width)?,
            u32::try_from(tex.height)?,
            ColorType::Rgba8,
        )
        .with_context(|| format!("cannot write {}", target.display()))?;
        println!("    exported to {}", target.display());
    }
    Ok(())
}
