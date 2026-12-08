//! Packs the Archipelago world into a `.apworld` file.
//!
//! The archive holds the folder `lifestream/` with the Python files of
//! `apworld/lifestream/`, the definition JSON as `data/lifestream.json` and an
//! `archipelago.json` manifest. Run `tools randomizer build` first, so the
//! JSON matches the definition. It reads no game data.

use anyhow::{Context, Result};
use clap::Args;
use serde_json::json;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Version of the world, the workspace version; Archipelago shows it next to
/// the game name.
const WORLD_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Oldest Archipelago version with the Rule Builder that the world uses.
const MINIMUM_AP_VERSION: &str = "0.6.8";
/// Container format of `.apworld` archives that Archipelago 0.6.8 writes and
/// reads; it refuses archives without it.
const CONTAINER_VERSION: u32 = 7;

/// Apworld command line arguments.
#[derive(Args)]
pub struct Options {
    /// Folder of the world source.
    #[arg(long, default_value = "apworld/lifestream")]
    source: PathBuf,
    /// Definition JSON that `tools randomizer build` writes.
    #[arg(long, default_value = "randomizer/generated/lifestream.json")]
    definition: PathBuf,
    /// Archive to write.
    #[arg(long, default_value = "randomizer/generated/lifestream.apworld")]
    output: PathBuf,
}

/// Writes the archive.
pub fn run(args: Options) -> Result<()> {
    let file =
        File::create(&args.output).with_context(|| format!("create {}", args.output.display()))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    let mut sources: Vec<PathBuf> = fs::read_dir(&args.source)
        .with_context(|| format!("read {}", args.source.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "py"))
        .collect();
    sources.sort();
    for path in &sources {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .context("file name")?;
        zip.start_file(format!("lifestream/{name}"), options)?;
        zip.write_all(&fs::read(path).with_context(|| format!("read {}", path.display()))?)?;
    }
    zip.start_file("lifestream/data/lifestream.json", options)?;
    zip.write_all(
        &fs::read(&args.definition)
            .with_context(|| format!("read {}", args.definition.display()))?,
    )?;
    let manifest = json!({
        "game": "Lifestream",
        "version": CONTAINER_VERSION,
        "compatible_version": CONTAINER_VERSION,
        "world_version": WORLD_VERSION,
        "minimum_ap_version": MINIMUM_AP_VERSION,
        "authors": ["Lifestream"],
    });
    zip.start_file("lifestream/archipelago.json", options)?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
    zip.finish()?;
    println!(
        "wrote {} with {} source files",
        args.output.display(),
        sources.len()
    );
    Ok(())
}
