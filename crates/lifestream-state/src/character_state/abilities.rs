//! Learned abilities and battle command placement live here.
//!
//! Mega All replaces Attack, 2x-Cut and 4x-Cut with Slash-All after the
//! command materia apply; Flash stays.

use crate::catalog::{CharacterMateriaEffect, ItemCatalog, MateriaLevelEffect};
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, Command, MagicId, MateriaAbility, MateriaInstance,
    SummonId,
};

/// Resolves learned abilities and command cells from the equipped materia.
pub(super) fn resolve(
    record: &CharacterRecord,
    catalog: &ItemCatalog,
) -> (Vec<MateriaAbility>, Vec<Option<Command>>) {
    let mut abilities = Vec::new();
    let mut commands = vec![Command::Attack, Command::Item];
    let mut mega_all = false;
    for instance in record
        .materia_weapon
        .iter()
        .chain(&record.materia_armor)
        .flatten()
    {
        let Some(definition) = catalog.materia(instance.id()) else {
            continue;
        };
        if let MateriaInstance::EnemySkill { learned, .. } = instance {
            commands.push(Command::EnemySkill);
            for index in 0..24 {
                if learned.is_learned(index) {
                    if let Some(id) = MagicId::new(0x48 + index) {
                        abilities.push(MateriaAbility::Magic(id));
                    }
                }
            }
        }
        let mut latest_command = None;
        for effect in definition.learned_effects(instance) {
            match effect {
                MateriaLevelEffect::Ability(MateriaAbility::Command(command)) => {
                    latest_command = Some(*command)
                }
                MateriaLevelEffect::Ability(ability) => {
                    commands.push(match ability {
                        MateriaAbility::Magic(_) => Command::Magic,
                        _ => Command::Summon,
                    });
                    abilities.push(ability.clone());
                }
                MateriaLevelEffect::Character(CharacterMateriaEffect::MasterMagic) => {
                    abilities.extend(
                        (0..0x38)
                            .filter_map(MagicId::new)
                            .map(MateriaAbility::Magic),
                    );
                    commands.push(Command::Magic);
                }
                MateriaLevelEffect::Character(CharacterMateriaEffect::MasterSummon) => {
                    abilities.extend(
                        (0..16)
                            .filter_map(SummonId::new)
                            .map(MateriaAbility::Summon),
                    );
                    commands.push(Command::Summon);
                }
                MateriaLevelEffect::Character(CharacterMateriaEffect::MegaAll(_)) => {
                    mega_all = true;
                }
                MateriaLevelEffect::Character(CharacterMateriaEffect::MasterCommand) => commands
                    .extend([
                        Command::Steal,
                        Command::Sense,
                        Command::Coin,
                        Command::Morph,
                        Command::Deathblow,
                        Command::Manipulate,
                        Command::Mime,
                    ]),
                _ => {}
            }
        }
        if let Some(command) = latest_command {
            if matches!(
                command,
                Command::X2Cut | Command::X4Cut | Command::SlashAll | Command::Flash
            ) {
                if let Some(attack) = commands.first_mut() {
                    *attack = command;
                }
            } else {
                commands.push(command);
            }
        }
    }
    // Mega All turns the first command into Slash-All unless it is Flash.
    if mega_all {
        if let Some(first) = commands
            .first_mut()
            .filter(|first| **first != Command::Flash)
        {
            *first = Command::SlashAll;
        }
    }
    if commands.contains(&Command::Mug) {
        commands.retain(|command| command != &Command::Steal);
    }
    for (normal, double) in [
        (Command::Magic, Command::DoubleMagic),
        (Command::Summon, Command::DoubleSummon),
        (Command::Item, Command::DoubleItem),
    ] {
        if commands.contains(&double) {
            for command in &mut commands {
                if *command == normal {
                    *command = double;
                }
            }
        }
    }
    let mut unique = Vec::new();
    for ability in abilities {
        if !unique.contains(&ability) {
            unique.push(ability);
        }
    }
    let mut unique_commands = Vec::new();
    for command in commands {
        if !unique_commands.contains(&command) {
            unique_commands.push(command);
        }
    }
    unique.extend(
        unique_commands
            .iter()
            .filter(|command| {
                !matches!(
                    command,
                    Command::Attack | Command::Item | Command::Magic | Command::Summon
                )
            })
            .cloned()
            .map(MateriaAbility::Command),
    );
    let magic = unique_commands
        .iter()
        .any(|command| matches!(command, Command::Magic | Command::DoubleMagic));
    let summon = unique_commands
        .iter()
        .any(|command| matches!(command, Command::Summon | Command::DoubleSummon));
    let mut cells = vec![None; 16];
    for command in unique_commands {
        let destination = match command {
            Command::Attack
            | Command::X2Cut
            | Command::X4Cut
            | Command::SlashAll
            | Command::Flash => Some(0),
            Command::Magic | Command::DoubleMagic => Some(1),
            Command::Summon | Command::DoubleSummon => Some(2),
            Command::Item | Command::DoubleItem => Some(3),
            _ => cells
                .iter()
                .enumerate()
                .find(|(index, cell)| {
                    cell.is_none()
                        && ((!magic && *index == 1) || (!summon && *index == 2) || *index >= 4)
                })
                .map(|(index, _)| index),
        };
        if let Some(cell) = destination.and_then(|index| cells.get_mut(index)) {
            *cell = Some(command);
        }
    }
    let count = cells
        .iter()
        .rposition(Option::is_some)
        .map_or(4, |index| (index / 4 + 1) * 4);
    cells.truncate(count);
    (unique, cells)
}
