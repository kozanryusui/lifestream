//! Captures formation stage geometry through the battle viewer's renderer.
//!
//! The example uses the production catalog and effect definitions and writes an offscreen PNG selected
//! by the caller at a selected simulation tick and interpolation fraction.

use lifestream_battle::inspect::{run, Options};
use lifestream_battle_visuals::BattleVisualsPlugin;

use anyhow::Result;
use clap::Parser;

/// Runs the stage inspector with formation and output selection.
fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .try_init()?;
    run(Options::parse(), BattleVisualsPlugin)
}
