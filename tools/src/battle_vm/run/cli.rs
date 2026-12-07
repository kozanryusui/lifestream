//! Defines battle AI console arguments and numeric parsing.
//!
//! Callers select installation data, invocation order and fixture overrides.
//! Numeric fixture arguments accept decimal values or a 0x hexadecimal prefix.

use anyhow::Result;
use clap::{Args, ValueEnum};

/// Selects the source owner of an AI arena.
#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Arena {
    /// Selects kernel party AI groups.
    Party,
    /// Selects the collection's three enemy AI groups.
    Enemy,
    /// Selects the collection's four formation AI groups.
    Formation,
}

/// Selects scripts and deterministic fixture values for the console run.
#[derive(Args)]
pub struct Options {
    /// Source arena family.
    #[arg(long, value_enum, default_value = "enemy")]
    pub(super) arena: Arena,
    /// Collection index used by enemy or formation scripts.
    #[arg(long, default_value_t = 0)]
    pub(super) collection: usize,
    /// Source group index within the selected arena.
    #[arg(long, default_value_t = 0)]
    pub(super) group: usize,
    /// Raw script kinds executed in the supplied order.
    #[arg(long, num_args = 1.., default_values_t = [0u8, 1u8])]
    pub(super) kind: Vec<u8>,
    /// AI lane; defaults to party zero, enemy four or formation three.
    #[arg(long)]
    pub(super) actor: Option<usize>,
    /// Number of passes through the script-kind sequence.
    #[arg(long, default_value_t = 1)]
    pub(super) repeat: u32,
    /// Maximum instructions accepted per invocation.
    #[arg(long, default_value_t = 10000)]
    pub(super) limit: u32,
    /// Nonzero xorshift seed, independent of the game's random stream.
    #[arg(long, default_value_t = 1)]
    pub(super) seed: u32,
    /// Global writes applied before each invocation as bit address, width code and value.
    #[arg(long, num_args = 3, value_parser = number)]
    pub(super) global: Vec<u32>,
    /// Status fixture writes as actor lane, absolute bit address, width code and value.
    #[arg(long, num_args = 4, value_parser = number)]
    pub(super) status: Vec<u32>,
}

/// Parses decimal or hexadecimal command-line numbers.
fn number(text: &str) -> Result<u32, String> {
    let parsed = match text.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => text.parse(),
    };
    parsed.map_err(|error| error.to_string())
}
