//! Captures encoded action names from kernel and formation catalogs.
//!
//! Label startup supplies the retained command. Resolution uses its ability or
//! item identity and scene attack names. Missing names report a cosmetic failure;
//! battle mechanics and command ownership stay with their existing owners.

use crate::{
    ai::catalog::SceneActions,
    turn::command::{slot_attack, BattleCommand},
};
use lifestream_app::resource::{ItemCatalog, KernelText};

use anyhow::{ensure, Context, Result};
use lifestream_formats::common::text::Character;

/// Captures a command's encoded name for finite label display.
///
/// `label` is the kernel attack that preparation chose to name the action, such
/// as `0x60` when Choco/Mog becomes Fat Chocobo; it takes priority over the
/// command's own name. A summon otherwise shows its attack name from kernel2
/// section 17, such as "Diamond Dust" for Shiva.
pub(super) fn resolve(
    command: &BattleCommand,
    label: Option<u16>,
    catalog: &ItemCatalog,
    kernel: &KernelText,
    scene: Option<&SceneActions>,
) -> Result<Vec<Character>> {
    let text = match label {
        Some(attack) => kernel
            .sections
            .get(9)
            .and_then(|names| names.get(usize::from(attack)))
            .map(Vec::as_slice),
        None => match command {
            BattleCommand::Magic { ability, .. } => catalog.magic_name(usize::from(ability.raw())),
            BattleCommand::Summon { summon, .. } => kernel
                .sections
                .get(17)
                .and_then(|names| names.get(usize::from(summon.raw())))
                .map(Vec::as_slice),
            BattleCommand::Item { item, .. } => catalog.item(item).map(|item| item.name.as_slice()),
            BattleCommand::EnemySkill { skill, .. } => {
                catalog.magic_name(0x48 + usize::from(*skill))
            }
            BattleCommand::Limit { attack, .. }
            | BattleCommand::FollowUp { attack, .. }
            | BattleCommand::Transformed { attack, .. } => kernel
                .sections
                .get(9)
                .and_then(|names| names.get(usize::from(*attack)))
                .map(Vec::as_slice),
            // Slots name the attack or summon that the symbols select.
            BattleCommand::Slots {
                symbols, summon, ..
            } => kernel
                .sections
                .get(9)
                .and_then(|names| names.get(usize::from(slot_attack(symbols, *summon))))
                .map(Vec::as_slice),
            // The closing pass after the last strike has no name.
            BattleCommand::Reels { strikes, pass } => strikes.get(*pass).and_then(|strike| {
                kernel
                    .sections
                    .get(9)
                    .and_then(|names| names.get(usize::from(strike.attack)))
                    .map(Vec::as_slice)
            }),
            BattleCommand::SceneAttack { attack, .. } => scene
                .and_then(|scene| scene.attacks.iter().find(|entry| entry.id == *attack))
                .map(|attack| attack.name.as_slice())
                .or_else(|| {
                    kernel
                        .sections
                        .get(9)
                        .and_then(|names| names.get(usize::from(*attack)))
                        .map(Vec::as_slice)
                }),
            BattleCommand::Attack { .. } => catalog.command_name(0x01),
            BattleCommand::Steal { .. } => catalog.command_name(0x05),
            BattleCommand::Mug { .. } => catalog.command_name(0x11),
            BattleCommand::Sense { .. } => catalog.command_name(0x06),
            BattleCommand::Morph { .. } => catalog.command_name(0x09),
            BattleCommand::Deathblow { .. } => catalog.command_name(0x0a),
            // Only the first pass names the command.
            BattleCommand::Slash { slash, pass, .. } if *pass == 0 => {
                catalog.command_name(slash.command())
            }
            BattleCommand::Slash { .. } => None,
            BattleCommand::Defend => catalog.command_name(0x14),
            BattleCommand::Mime => catalog.command_name(0x0c),
            BattleCommand::Coin { .. } => catalog.command_name(0x07),
            BattleCommand::Throw { .. } => catalog.command_name(0x08),
            BattleCommand::Manipulate { .. } => catalog.command_name(0x0b),
            BattleCommand::AiTurn
            | BattleCommand::RestoreModel
            | BattleCommand::Change
            | BattleCommand::ActorScripts { .. }
            | BattleCommand::DeathResponse => None,
            BattleCommand::PoisonTick => None,
            BattleCommand::DeathSentence | BattleCommand::SelfEffect { .. } => None,
        },
    }
    .context("action message name is absent")?;
    ensure!(
        text.len() <= 4096,
        "action message name exceeds the character budget"
    );
    Ok(text.to_vec())
}
