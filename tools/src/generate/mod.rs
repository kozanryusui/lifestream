//! Groups the commands that generate source data from the game executable.

mod chocobo_tables;
mod condor_tables;
mod effect_tables;
mod image;
mod shop_data;
mod snowboard_objects;
mod snowboard_tables;
mod submarine_hud;
mod submarine_tables;
mod ui_text;
mod x86;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Writes the chocobo race tables that only the executable holds.
    ChocoboTables(chocobo_tables::Options),
    /// Writes the Fort Condor tables that only the executable holds.
    CondorTables(condor_tables::Options),
    /// Writes a typed Rust table for effect data that only the executable holds.
    EffectTables(effect_tables::Options),
    /// Extracts shop definitions and prices from the executable into the runtime JSON resources.
    ShopData(shop_data::Options),
    /// Writes the snowboard tables that only the executable holds.
    SnowboardTables(snowboard_tables::Options),
    /// Writes the submarine tables that only the executable holds.
    SubmarineTables(submarine_tables::Options),
    /// Writes the text that the game executable holds as a typed Rust static.
    UiText(ui_text::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self) -> Result<()> {
        match self {
            Self::ChocoboTables(options) => chocobo_tables::run(options),
            Self::CondorTables(options) => condor_tables::run(options),
            Self::EffectTables(options) => effect_tables::run(options),
            Self::ShopData(options) => shop_data::run(options),
            Self::SnowboardTables(options) => snowboard_tables::run(options),
            Self::SubmarineTables(options) => submarine_tables::run(options),
            Self::UiText(options) => ui_text::run(options),
        }
    }
}
