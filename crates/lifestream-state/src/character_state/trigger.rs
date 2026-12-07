//! Resolves materia-driven automatic actions: counters, Final Attack and Sneak Attack.
//!
//! A character holds at most [`MAX_TRIGGERS`] entries. Independent Counter Attack
//! materia come first in equipment scan order, then each linked support materia
//! in weapon and armor socket order, with every other materia of its linked
//! group that is not support materia. The linked partner selects the action:
//!
//! | Support | Partner actions |
//! | --- | --- |
//! | Command Counter | Command, Master Command |
//! | Magic Counter | Magic, Master Magic, Summon, Master Summon |
//! | Sneak Attack, Final Attack | Command, Master Command, Magic, Master Magic, Summon, Master Summon |
//!
//! A Magic partner contributes its highest learned spell. A command partner
//! contributes its latest learned command when the character's command list
//! holds it and the command is one of Steal, Sense, Coin, Throw, Morph,
//! Deathblow, Manipulate, Mime or Mug. Master materia select a random action
//! each time the trigger fires.

use super::EquippedMateria;
use crate::catalog::{CharacterMateriaEffect, MateriaLevelEffect, MateriaSupportEffect};

use lifestream_formats::{Command, MagicId, MateriaAbility, SummonId};

/// Maximum trigger entries a character holds; later entries are dropped.
pub const MAX_TRIGGERS: usize = 8;

/// Selects the event that fires a support trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerOccasion {
    /// Fires after an enemy action damages the character or changes its statuses.
    Counter,
    /// Fires when an enemy action kills the character.
    FinalAttack,
    /// Fires once at battle start.
    SneakAttack,
}

/// Selects the action a support trigger performs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerAction {
    /// Performs a weapon attack.
    Attack,
    /// Performs the contained command.
    Command(Command),
    /// Performs Steal, Sense, Throw, Morph, Deathblow, Manipulate or Mime at random.
    RandomCommand,
    /// Casts the contained spell.
    Magic(MagicId),
    /// Casts a random spell from kernel index `0x00` through `0x35`.
    RandomMagic,
    /// Calls the contained summon.
    Summon(SummonId),
    /// Calls a random summon from index 0 through 15.
    RandomSummon,
}

/// Holds an automatic action granted by equipped materia.
#[derive(Debug, Clone)]
pub struct SupportTrigger {
    /// Event that fires the trigger.
    pub occasion: TriggerOccasion,
    /// Action performed when the trigger fires.
    pub action: TriggerAction,
    /// Activation chance in percent, or the remaining battle uses for [`TriggerOccasion::FinalAttack`].
    pub value: u8,
}

/// Converts a materia activation ratio into whole percent.
fn percent(ratio: f64) -> u8 {
    // The ratio stores the raw percent byte divided by 100.
    (ratio * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Lists the actions a partner materia contributes to a support materia.
fn partner_actions(
    support: &MateriaSupportEffect,
    partner: &EquippedMateria,
    commands: &[Option<Command>],
) -> Vec<TriggerAction> {
    let (command, magic) = match support {
        MateriaSupportEffect::CommandCounter(_) => (true, false),
        MateriaSupportEffect::MagicCounter(_) => (false, true),
        MateriaSupportEffect::SneakAttack(_) | MateriaSupportEffect::FinalAttack(_) => (true, true),
        _ => return Vec::new(),
    };
    let mut actions = Vec::new();
    let mut latest_command = None;
    let mut highest_spell = None;
    for effect in &partner.effects {
        match effect {
            MateriaLevelEffect::Ability(MateriaAbility::Command(id)) => latest_command = Some(*id),
            MateriaLevelEffect::Ability(MateriaAbility::Magic(id)) => highest_spell = Some(*id),
            MateriaLevelEffect::Ability(MateriaAbility::Summon(id)) if magic => {
                actions.push(TriggerAction::Summon(*id))
            }
            MateriaLevelEffect::Character(CharacterMateriaEffect::MasterCommand) if command => {
                actions.push(TriggerAction::RandomCommand)
            }
            MateriaLevelEffect::Character(CharacterMateriaEffect::MasterMagic) if magic => {
                actions.push(TriggerAction::RandomMagic)
            }
            MateriaLevelEffect::Character(CharacterMateriaEffect::MasterSummon) if magic => {
                actions.push(TriggerAction::RandomSummon)
            }
            _ => {}
        }
    }
    if let Some(id) = highest_spell.filter(|_| magic) {
        actions.push(TriggerAction::Magic(id));
    }
    if let Some(id) = latest_command.filter(|id| {
        command
            && matches!(
                id,
                Command::Steal
                    | Command::Sense
                    | Command::Coin
                    | Command::Throw
                    | Command::Morph
                    | Command::Deathblow
                    | Command::Manipulate
                    | Command::Mime
                    | Command::Mug
            )
            && commands.contains(&Some(*id))
    }) {
        actions.push(TriggerAction::Command(id));
    }
    actions
}

/// Resolves the character's support triggers from both equipment rows.
pub(super) fn resolve(
    rows: [&[Option<EquippedMateria>; 8]; 2],
    commands: &[Option<Command>],
) -> Vec<SupportTrigger> {
    let mut triggers = Vec::new();
    for materia in rows.iter().flat_map(|row| row.iter().flatten()) {
        if let Some(ratio) = materia
            .effects
            .iter()
            .rev()
            .find_map(|effect| match effect {
                MateriaLevelEffect::Character(CharacterMateriaEffect::CounterAttack(ratio)) => {
                    Some(*ratio)
                }
                _ => None,
            })
        {
            triggers.push(SupportTrigger {
                occasion: TriggerOccasion::Counter,
                action: TriggerAction::Attack,
                value: percent(ratio),
            });
        }
    }
    let support = |materia: &EquippedMateria| {
        materia
            .effects
            .iter()
            .rev()
            .find_map(|effect| match effect {
                MateriaLevelEffect::Support(effect) => Some(effect.clone()),
                _ => None,
            })
    };
    for row in rows {
        for materia in row.iter().flatten() {
            let Some(effect) = support(materia) else {
                continue;
            };
            let (occasion, value) = match &effect {
                MateriaSupportEffect::CommandCounter(ratio)
                | MateriaSupportEffect::MagicCounter(ratio) => {
                    (TriggerOccasion::Counter, percent(*ratio))
                }
                MateriaSupportEffect::SneakAttack(ratio) => {
                    (TriggerOccasion::SneakAttack, percent(*ratio))
                }
                MateriaSupportEffect::FinalAttack(uses) => (TriggerOccasion::FinalAttack, *uses),
                _ => continue,
            };
            // The support applies to every other materia of its group that is
            // not support materia itself.
            let partners = materia
                .linked_sockets
                .iter()
                .filter_map(|slot| row.get(slot.index()))
                .flatten()
                .filter(|partner| support(partner).is_none());
            for partner in partners {
                for action in partner_actions(&effect, partner, commands) {
                    triggers.push(SupportTrigger {
                        occasion,
                        action,
                        value,
                    });
                }
            }
        }
    }
    triggers.truncate(MAX_TRIGGERS);
    triggers
}
