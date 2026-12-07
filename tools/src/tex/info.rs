//! Exports a texture's selected palette as a PNG for asset inspection.
//!
//! Command-line input selects the source file, palette row and destination.
//! The format parser owns pixel decoding; the utility writes the resulting image.

use lifestream_formats::{Parsable, TEX};

use anyhow::{Context, Result};
use clap::Args;
use image::{save_buffer, ColorType};
use std::path::PathBuf;

/// Selects the texture and image output for inspection.
#[derive(Args)]
pub struct Options {
    /// Caller-selected source texture filesystem path.
    #[arg()]
    path: PathBuf,
    /// Caller-selected zero-based palette row; absence uses the texture's default decoding.
    #[arg(long)]
    palette: Option<usize>,
    /// Caller-selected destination PNG filesystem path.
    #[arg(long, default_value = "debug.png")]
    output: PathBuf,
}

/// Decodes the selected texture and writes its PNG, reporting invalid palette rows.
pub fn run(args: Options) -> Result<()> {
    let tex = TEX::from_path(&args.path)?;

    let data = match args.palette {
        Some(palette) => tex
            .to_rgba_with_palette(palette)
            .with_context(|| format!("texture has no palette row {palette}"))?,
        None => tex.to_rgba(),
    };
    save_buffer(
        &args.output,
        &data,
        tex.width.try_into()?,
        tex.height.try_into()?,
        ColorType::Rgba8,
    )?;

    Ok(())
}
