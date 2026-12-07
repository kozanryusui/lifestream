//! Parses enemy, formation, and output selections.

use anyhow::{bail, Context, Result};
use clap::Args;

/// Command-line arguments for the battle enemy package inspector.
#[derive(Args)]
pub struct Options {
    /// Raw enemy id in decimal or 0x-prefixed hexadecimal.
    #[arg(value_name = "ENEMY_ID", conflicts_with_all = ["enemy", "formation"])]
    pub(super) enemy_id: Option<String>,

    /// Raw enemy id in decimal or 0x-prefixed hexadecimal.
    #[arg(long, value_name = "ENEMY_ID", conflicts_with = "formation")]
    pub(super) enemy: Option<String>,

    /// Formation id in decimal or 0x-prefixed hexadecimal.
    #[arg(long, value_name = "FORMATION_ID", conflicts_with = "enemy")]
    pub(super) formation: Option<String>,

    /// Print actor animation bytecode streams and target-result cue candidates.
    #[arg(long)]
    pub(super) animations: bool,

    /// Print attack records for formation actions.
    #[arg(long)]
    pub(super) attack_data: bool,

    /// Print kernel attack records whose skill name contains this text.
    #[arg(long, value_name = "NAME")]
    pub(super) kernel_skill: Vec<String>,
}

/// Input selector for package inspection.
pub(super) enum InspectionInput {
    /// Inspect the package for a raw enemy id.
    Enemy {
        /// Raw enemy id from `scene.bin`.
        enemy_id: u16,
    },
    /// Resolve enemy ids from a formation id.
    Formation {
        /// Global battle formation id.
        formation_id: usize,
    },
}
/// Resolves the command-line input mode.
pub(super) fn resolve_inspection_input(args: &Options) -> Result<InspectionInput> {
    if let Some(formation) = args.formation.as_deref() {
        return Ok(InspectionInput::Formation {
            formation_id: parse_formation_id(formation)?,
        });
    }

    if let Some(enemy) = args.enemy.as_deref().or(args.enemy_id.as_deref()) {
        return Ok(InspectionInput::Enemy {
            enemy_id: parse_enemy_id(enemy)?,
        });
    }

    bail!("provide an enemy id, --enemy <id>, or --formation <id>")
}
/// Parses an enemy id written as decimal or 0x-prefixed hexadecimal.
fn parse_enemy_id(value: &str) -> Result<u16> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bail!("enemy id must not be empty");
    }

    let parsed = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u16::from_str_radix(hex, 16).with_context(|| format!("invalid hex enemy id {value:?}"))?
    } else {
        trimmed
            .parse::<u16>()
            .with_context(|| format!("invalid decimal enemy id {value:?}"))?
    };

    Ok(parsed)
}

/// Parses a formation id written as decimal or 0x-prefixed hexadecimal.
fn parse_formation_id(value: &str) -> Result<usize> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bail!("formation id must not be empty");
    }

    let parsed = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        usize::from_str_radix(hex, 16)
            .with_context(|| format!("invalid hex formation id {value:?}"))?
    } else {
        trimmed
            .parse::<usize>()
            .with_context(|| format!("invalid decimal formation id {value:?}"))?
    };

    Ok(parsed)
}
