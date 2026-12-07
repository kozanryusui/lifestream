//! Extracts executable-owned shop definitions and prices into runtime JSON.
//!
//! This development utility parses the supported English PE executable and
//! writes deterministic shop-only and catalog-price resources. Lifestream
//! embeds the generated files and does not run this extractor at build time.

/// Executable parsing owned by this extraction binary.
#[path = "executable.rs"]
mod executable;
/// Runtime-oriented output mapping.
#[path = "output.rs"]
mod output;
/// Serialized resource schema.
#[path = "schema.rs"]
mod schema;

use executable::ShopExecutableData;

use anyhow::{Context, Result};
use clap::Args;
use std::{fs, fs::File, path::PathBuf};

/// Command-line arguments for shop extraction.
#[derive(Args)]
pub struct Options {
    /// Path to the supported English game executable.
    executable: PathBuf,
    /// Destination for shop definitions and renderer text.
    shop_data: PathBuf,
    /// Destination for normal-item and materia prices.
    item_prices: PathBuf,
}

/// Extracts and writes both JSON resources.
pub fn run(arguments: Options) -> Result<()> {
    let mut executable = File::open(&arguments.executable).with_context(|| {
        format!(
            "failed to open executable {}",
            arguments.executable.display()
        )
    })?;
    let extracted = ShopExecutableData::parse(&mut executable)?;
    let (shop_data, prices) = output::build_resources(extracted)?;

    let shop_bytes = serde_json::to_vec_pretty(&shop_data)?;
    let price_bytes = serde_json::to_vec_pretty(&prices)?;
    serde_json::from_slice::<serde_json::Value>(&shop_bytes)?;
    serde_json::from_slice::<serde_json::Value>(&price_bytes)?;
    write_json(&arguments.shop_data, &shop_bytes)?;
    write_json(&arguments.item_prices, &price_bytes)?;
    Ok(())
}

/// Writes JSON bytes with a trailing newline to `path`.
fn write_json(path: &PathBuf, bytes: &[u8]) -> Result<()> {
    let mut output = Vec::with_capacity(bytes.len() + 1);
    output.extend_from_slice(bytes);
    output.push(b'\n');
    fs::write(path, output).with_context(|| format!("failed to write {}", path.display()))
}
