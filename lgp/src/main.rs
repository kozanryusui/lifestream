//! Extracts and creates LGP archives.
//!
//! The command line has the shape `lgp <command> <arguments>`. `extract`
//! writes the members of an archive into a folder, and `create` builds an
//! archive from a folder. A folder from `extract` gives an archive with the
//! same member paths and contents.
//!
//! Log output goes to stdout and follows `RUST_LOG`.

mod create;
mod extract;

use anyhow::Result;
use clap::{Parser, Subcommand};
use env_logger::{Builder, Target};

/// Command line of the program.
#[derive(Parser)]
#[command(about = "Extracts and creates LGP archives")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Commands of the program.
#[derive(Subcommand)]
enum Command {
    /// Extracts every member of an LGP archive into a new folder named after the archive.
    Extract(extract::Options),
    /// Creates an LGP archive from the files of a folder, such as a folder from `extract`.
    Create(create::Options),
}

/// Parses the command line and runs the selected command.
fn main() -> Result<()> {
    Builder::new()
        .parse_default_env()
        .target(Target::Stdout)
        .init();
    match Cli::parse().command {
        Command::Extract(options) => extract::run(options),
        Command::Create(options) => create::run(options),
    }
}
