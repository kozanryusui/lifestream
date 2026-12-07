//! Captures field model poses through their production loader and lighting.

use lifestream_field::model::inspect::{run, Options};

use anyhow::Result;
use clap::Parser;

/// Runs the field-model inspector with explicit pose and output selection.
fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .try_init()?;
    run(Options::parse())
}
