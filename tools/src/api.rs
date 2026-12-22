//! Exports the description of the stream API.
//!
//! The message types of `lifestream-api-protocol` are the source of both
//! files; nobody edits the files by hand. A release contains them.
//!
//! | File | Content |
//! | --- | --- |
//! | `api/asyncapi.json` | AsyncAPI 3.0 document of the connection and its messages |
//! | `api/schema.json` | JSON Schema of the messages for class generators |

use lifestream_api_protocol::describe;

use anyhow::{ensure, Context, Result};
use clap::Subcommand;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Commands of the `api` group.
#[derive(Subcommand)]
pub enum Command {
    /// Writes the AsyncAPI document and the JSON Schema of the messages.
    Export {
        /// Output folder.
        #[arg(long, default_value = "api")]
        output: PathBuf,
        /// Compares the files with the message types and writes nothing.
        #[arg(long)]
        check: bool,
    },
}

impl Command {
    /// Runs the command.
    pub fn run(self) -> Result<()> {
        let Self::Export { output, check } = self;
        for (name, document) in [
            ("asyncapi.json", describe::async_api()?),
            ("schema.json", describe::json_schema()?),
        ] {
            write(&output.join(name), &document, check)?;
        }
        Ok(())
    }
}

/// Writes a document, or fails when `check` finds other content in the file.
fn write(path: &Path, document: &Value, check: bool) -> Result<()> {
    let text = format!("{}\n", serde_json::to_string_pretty(document)?);
    if check {
        let current = fs::read_to_string(path)
            .with_context(|| format!("{} cannot be read", path.display()))?;
        // A Windows checkout can hold other line ends.
        ensure!(
            current.replace("\r\n", "\n") == text,
            "{} is out of date; run `cargo run -p tools -- api export`",
            path.display()
        );
        println!("{} is up to date", path.display());
    } else {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)
                .with_context(|| format!("{} cannot be created", folder.display()))?;
        }
        fs::write(path, text).with_context(|| format!("{} cannot be written", path.display()))?;
        println!("{} written", path.display());
    }
    Ok(())
}
