//! Loads the definitions of the commands whose preparation has its own rules.
//!
//! | Command | Rules |
//! | --- | --- |
//! | Weapon commands | Command targeting and cameras, attack elements and statuses, per-command changes |
//! | Throw | Thrown weapon's impact and attack statistic |
//! | Coin | Gil cost and formula power |
//! | Death Sentence, Magic, Summon, scene attacks, Enemy Skill | Casting gate, MP and use costs |

use super::{command_attack, Caster, Preparation};
use crate::{
    action::{
        casting::{self, CastingKind},
        coin, throw, PreparationFailure,
    },
    combatant::{party::PartyMember, support::SpellSupport, ActorId},
    turn::command::{BattleCommand, QueuedCommand, Slash},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::battle::action::{
    Accuracy, ActionDefinition, Calculation, Modifier, StatusDefinition, StatusOperation,
    TargetDefinition, TargetScope,
};
use lifestream_formats::{Command, ItemId, MagicId, MateriaAbility, StatusEffect, SummonId};
use lifestream_state::character_state::UNLIMITED_USES;

/// Loads the weapon attack of the Attack, Steal, Sense, Morph, Deathblow, Slash and Mug commands.
///
/// Returns the definition and the weapon's critical bonus.
pub(super) fn weapon(
    catalog: Option<&ItemCatalog>,
    member: Option<&PartyMember>,
    command: &BattleCommand,
) -> Result<(ActionDefinition, u8), PreparationFailure> {
    let member = member.ok_or(PreparationFailure::MissingDefinition)?;
    let weapon = member
        .initial
        .weapon
        .weapon_attack
        .as_ref()
        .ok_or(PreparationFailure::MissingDefinition)?;
    let command_id = match command {
        BattleCommand::Steal { .. } => 0x05,
        BattleCommand::Sense { .. } => 0x06,
        BattleCommand::Morph { .. } => 0x09,
        BattleCommand::Deathblow { .. } => 0x0a,
        BattleCommand::Mug { .. } => 0x11,
        BattleCommand::Slash { slash, .. } => slash.command(),
        _ => 0x01,
    };
    let mut definition = command_attack(
        &weapon.action,
        catalog
            .as_ref()
            .and_then(|catalog| catalog.command_mechanics(command_id)),
    );
    for element in &member.initial.effects.attack_elements {
        if !definition.damage.elements.contains(element) {
            definition.damage.elements.push(*element);
        }
    }
    definition
        .damage
        .elements
        .sort_by_key(|element| *element as u8);
    definition.statuses = StatusDefinition::Change {
        operation: StatusOperation::Add,
        effects: member.initial.effects.inflicted_statuses.clone(),
        threshold: 20,
    };
    if matches!(
        command,
        BattleCommand::Steal { .. } | BattleCommand::Sense { .. }
    ) {
        // Steal and Sense load only the weapon's targeting and deal no damage.
        definition.damage.power = 0;
        definition.damage.calculation.accuracy = Accuracy::Unconditional;
        definition.damage.elements.clear();
        definition.statuses = StatusDefinition::None;
        definition.presentation.effect = None;
        definition.presentation.impact = None;
        definition.presentation.sounds = [None, None, None];
    }
    if matches!(command, BattleCommand::Morph { .. }) {
        // Morph sets formula power 2 instead of the weapon's 16, so 2 / 16 = 1/8 damage.
        definition.damage.power = 2;
    }
    if matches!(command, BattleCommand::Deathblow { .. }) {
        definition.damage.accuracy /= 3;
        if !definition
            .damage
            .modifiers
            .contains(&Modifier::AlwaysCriticalHit)
        {
            definition
                .damage
                .modifiers
                .push(Modifier::AlwaysCriticalHit);
        }
    }
    if matches!(
        command,
        BattleCommand::Slash {
            slash: Slash::Flash,
            ..
        }
    ) {
        // Flash halves accuracy, keeps no amount or critical roll (calculation
        // 0xb0) and adds Death to the weapon's statuses at an unrolled threshold.
        definition.damage.accuracy /= 2;
        definition.damage.calculation = Calculation::from_raw(0xb0);
        let mut effects = member.initial.effects.inflicted_statuses.clone();
        if !effects.contains(&StatusEffect::Death) {
            effects.insert(0, StatusEffect::Death);
        }
        definition.statuses = StatusDefinition::Change {
            operation: StatusOperation::Add,
            effects,
            threshold: 0xff,
        };
    }
    Ok((definition, weapon.critical_bonus))
}

/// Loads the Throw attack of `item` and returns it with the attack statistic.
///
/// The attack statistic adds the thrown weapon's attack to the thrower's Strength.
pub(super) fn throw(
    catalog: Option<&ItemCatalog>,
    member: Option<&PartyMember>,
    item: &ItemId,
) -> Result<(ActionDefinition, u32), PreparationFailure> {
    let member = member.ok_or(PreparationFailure::MissingDefinition)?;
    let catalog = catalog
        .as_ref()
        .ok_or(PreparationFailure::MissingDefinition)?;
    let weapon = catalog
        .equipment_for_item(item)
        .ok_or(PreparationFailure::MissingDefinition)?;
    let effect = item
        .raw()
        .checked_sub(0x80)
        .and_then(|index| u8::try_from(index).ok())
        .ok_or(PreparationFailure::MissingDefinition)?;
    let thrown = u32::from(weapon.comparison.attack) + u32::from(member.initial.stats.strength);
    let impact = weapon
        .weapon_attack
        .as_ref()
        .and_then(|attack| attack.action.presentation.impact);
    Ok((
        command_attack(
            &throw::definition(effect, impact),
            catalog.command_mechanics(0x08),
        ),
        thrown,
    ))
}

/// Loads the Coin attack for `amount` gil and spends the gil unless `mimed` is set.
///
/// Returns the definition and the formula power, a tenth of the spent gil.
pub(super) fn coin(
    memory: Option<&mut GameMemory>,
    catalog: Option<&ItemCatalog>,
    mimed: bool,
    amount: &u32,
) -> Result<(ActionDefinition, u32), PreparationFailure> {
    // The command charges ten gil per power unit, capped at 600000 gil.
    let mut spent = (amount / 10 * 10).min(coin::MAXIMUM_GIL);
    // A Mime replay throws the recorded amount without spending gil.
    if !mimed {
        let memory = memory.ok_or(PreparationFailure::MissingDefinition)?;
        let party = memory.memory.gil();
        spent = spent.min(party);
        memory.memory.set_gil(party - spent);
    }
    let mut definition = command_attack(
        &coin::definition(),
        catalog
            .as_ref()
            .and_then(|catalog| catalog.command_mechanics(0x07)),
    );
    // The byte power only marks a nonzero amount; the formula uses the exact power.
    definition.damage.power = u8::try_from(spent / 10).unwrap_or(u8::MAX);
    Ok((definition, spent / 10))
}

/// Loads Death Sentence, kernel attack `0x36`, through the casting gate.
pub(super) fn death_sentence(
    preparation: &mut Preparation,
    caster: &mut Caster,
) -> Result<ActionDefinition, PreparationFailure> {
    let catalog = preparation.catalog;
    let Caster {
        flags,
        ref mut statuses,
        ref mut vitals,
        ..
    } = *caster;
    let definition = catalog
        .as_ref()
        .and_then(|catalog| catalog.kernel_action(0x36))
        .ok_or(PreparationFailure::MissingDefinition)?
        .clone();
    casting::admit(
        CastingKind::Magic { attack: 0x36 },
        definition.mp_cost,
        flags,
        statuses,
        vitals,
    )?;
    Ok(definition)
}

/// Loads a spell, selects its scope and spends MP, Quadra Magic and All uses.
///
/// A trigger without recipients casts on the group while Quadra Magic or All
/// uses remain. Mime replays and later Quadra casts cost nothing.
pub(super) fn magic(
    preparation: &mut Preparation,
    caster: &mut Caster,
    ability: &MagicId,
    scope: &TargetScope,
    targets: &[ActorId],
) -> Result<ActionDefinition, PreparationFailure> {
    let command = preparation.command;
    let catalog = preparation.catalog;
    let Caster {
        flags,
        ref mut statuses,
        member,
        ref mut vitals,
        ref mut support,
    } = *caster;
    let mut definition = catalog
        .as_ref()
        .and_then(|catalog| catalog.kernel_action(u16::from(ability.raw())))
        .ok_or(PreparationFailure::MissingDefinition)?
        .clone();
    // An unlearned spell, cast by Mime or a Master Magic trigger, costs its kernel MP.
    if let Some(learned) = member.and_then(|member| {
        member
            .initial
            .abilities
            .iter()
            .find(|entry| entry.id == MateriaAbility::Magic(*ability))
    }) {
        definition.mp_cost = learned.mp_cost;
    }
    if preparation.escape_forbidden(&definition) {
        return Err(PreparationFailure::Inescapable);
    }
    // Mime replays and later Quadra casts cost nothing.
    let free = command.mimed || command.quadra.is_some();
    let quadra = !free
        && support
            .as_ref()
            .and_then(|support| {
                support
                    .spells
                    .iter()
                    .find(|spell| spell.ability == *ability)
            })
            .is_some_and(|spell| spell.quadra > 0);
    let mut group_cast = false;
    let remaining = support
        .as_ref()
        .and_then(|support| {
            support
                .spells
                .iter()
                .find(|spell| spell.ability == *ability)
        })
        .map_or(0, |spell| spell.all);
    // A trigger without recipients casts on the group while Quadra Magic or All uses remain.
    let group =
        matches!(scope, TargetScope::Group) || (targets.is_empty() && (quadra || remaining > 0));
    if let TargetDefinition::Selection(selection) = &mut definition.targets {
        if selection.toggle_scope {
            // Quadra Magic selects the group without spending All.
            if group && (quadra || command.quadra.is_some()) {
                selection.scope = TargetScope::Group;
            } else if group {
                // A group selected while All uses remain spends one. Without uses left, as
                // for the second W-Magic cast after the first spent the last use, the cast
                // still strikes the selected group.
                selection.scope = TargetScope::Group;
                group_cast = remaining > 0;
            } else {
                selection.scope = TargetScope::Individual;
                selection.toggle_scope = false;
            }
        }
    }
    casting::admit(
        CastingKind::Magic {
            attack: u16::from(ability.raw()),
        },
        if free { 0 } else { definition.mp_cost },
        flags,
        statuses,
        vitals,
    )?;
    if quadra {
        // A successful casting gate spends a Quadra use; the cast then repeats.
        if let Some(spell) = support.as_mut().and_then(|support| {
            support
                .spells
                .iter_mut()
                .find(|spell| spell.ability == *ability)
        }) {
            spell.quadra -= 1;
            preparation.quadra_start = true;
        }
    }
    if group_cast && !free {
        // A successful casting gate spends All before recipient normalization, like its MP debit.
        let spell = support
            .as_mut()
            .and_then(|support| {
                support
                    .spells
                    .iter_mut()
                    .find(|spell| spell.ability == *ability)
            })
            .ok_or(PreparationFailure::MissingDefinition)?;
        spell.all = spell.all.saturating_sub(1);
    }
    Ok(definition)
}

/// Loads a summon and spends MP and a summon or Quadra Magic use.
///
/// Mime replays and later Quadra calls cost nothing.
pub(super) fn summon(
    preparation: &mut Preparation,
    caster: &mut Caster,
    summon: &SummonId,
) -> Result<ActionDefinition, PreparationFailure> {
    let command = preparation.command;
    let catalog = preparation.catalog;
    let Caster {
        flags,
        ref mut statuses,
        member,
        ref mut vitals,
        ref mut support,
    } = *caster;
    let attack = 0x38 + u16::from(summon.raw());
    let mut definition = catalog
        .as_ref()
        .and_then(|catalog| catalog.kernel_action(attack))
        .ok_or(PreparationFailure::MissingDefinition)?
        .clone();
    // An unlearned summon, called by Mime, costs its kernel MP.
    if let Some(learned) = member.and_then(|member| {
        member
            .initial
            .abilities
            .iter()
            .find(|entry| entry.id == MateriaAbility::Summon(*summon))
    }) {
        definition.mp_cost = learned.mp_cost;
    }
    // Mime replays and later Quadra calls cost nothing.
    let free = command.mimed || command.quadra.is_some();
    let uses = support
        .as_ref()
        .and_then(|support| support.summons.iter().find(|uses| uses.summon == *summon));
    let quadra = !free && uses.is_some_and(|uses| uses.quadra > 0);
    let remaining = uses.map_or(0, |uses| uses.remaining);
    if remaining == 0 && !free && !quadra {
        return Err(PreparationFailure::SummonExhausted);
    }
    casting::admit(
        CastingKind::SceneAttack { attack },
        if free { 0 } else { definition.mp_cost },
        flags,
        statuses,
        vitals,
    )?;
    // A successful casting gate spends a use before recipient normalization, like its MP
    // debit; Quadra Magic spends its own use instead of the summon's.
    if quadra {
        if let Some(uses) = support.as_mut().and_then(|support| {
            support
                .summons
                .iter_mut()
                .find(|uses| uses.summon == *summon)
        }) {
            uses.quadra -= 1;
            preparation.quadra_start = true;
        }
    } else if !free {
        let uses = support
            .as_mut()
            .and_then(|support| {
                support
                    .summons
                    .iter_mut()
                    .find(|uses| uses.summon == *summon)
            })
            .ok_or(PreparationFailure::MissingDefinition)?;
        if uses.remaining != UNLIMITED_USES {
            uses.remaining -= 1;
        }
    }
    Ok(definition)
}

/// Loads a kernel or scene attack through the casting gate.
///
/// Darkness halves the accuracy of attacks that it affects.
pub(super) fn scene_attack(
    preparation: &mut Preparation,
    caster: &mut Caster,
    attack: &u16,
) -> Result<ActionDefinition, PreparationFailure> {
    let scene_actions = preparation.scene_actions;
    let catalog = preparation.catalog;
    let Caster {
        flags,
        ref mut statuses,
        ref mut vitals,
        ..
    } = *caster;
    let mut definition = if *attack < 0x100 {
        catalog
            .as_ref()
            .and_then(|catalog| catalog.kernel_action(*attack))
    } else {
        scene_actions.and_then(|actions| {
            actions
                .attacks
                .iter()
                .find(|entry| entry.id == *attack)
                .map(|entry| &entry.definition)
        })
    }
    .ok_or(PreparationFailure::MissingDefinition)?
    .clone();
    casting::admit(
        CastingKind::SceneAttack { attack: *attack },
        definition.mp_cost,
        flags,
        statuses,
        vitals,
    )?;
    if statuses.current.contains(&StatusEffect::Darkness)
        && definition
            .damage
            .modifiers
            .contains(&Modifier::AffectedByDarkness)
    {
        definition.damage.accuracy /= 2;
    }
    Ok(definition)
}

/// Loads an Enemy Skill on a single recipient and spends MP unless mimed.
pub(super) fn enemy_skill(
    preparation: &mut Preparation,
    caster: &mut Caster,
    skill: &u8,
) -> Result<ActionDefinition, PreparationFailure> {
    let command = preparation.command;
    let catalog = preparation.catalog;
    let Caster {
        flags,
        ref mut statuses,
        ref mut vitals,
        ..
    } = *caster;
    let attack = 0x48 + u16::from(*skill);
    let mut definition = catalog
        .as_ref()
        .and_then(|catalog| catalog.kernel_action(attack))
        .ok_or(PreparationFailure::MissingDefinition)?
        .clone();
    // Enemy Skills have no All uses, so a toggle starts on a single recipient.
    if let TargetDefinition::Selection(selection) = &mut definition.targets {
        if selection.toggle_scope {
            selection.scope = TargetScope::Individual;
            selection.toggle_scope = false;
        }
    }
    let cost = if command.mimed { 0 } else { definition.mp_cost };
    casting::admit(CastingKind::Magic { attack }, cost, flags, statuses, vitals)?;
    Ok(definition)
}

/// Targets the group of a Mega All command and spends one of its group uses.
///
/// Steal, Sense, Morph, D.Blow, Manipulate and Mug reach a group only through
/// Mega All. A Mime replay spends no use.
pub(super) fn group_command(
    definition: &mut ActionDefinition,
    support: Option<&mut SpellSupport>,
    command: &QueuedCommand,
) {
    let selected = match &command.command {
        BattleCommand::Steal { .. } => Command::Steal,
        BattleCommand::Sense { .. } => Command::Sense,
        BattleCommand::Morph { .. } => Command::Morph,
        BattleCommand::Deathblow { .. } => Command::Deathblow,
        BattleCommand::Manipulate { .. } => Command::Manipulate,
        BattleCommand::Mug { .. } => Command::Mug,
        _ => return,
    };
    if let TargetDefinition::Selection(selection) = &mut definition.targets {
        selection.scope = TargetScope::Group;
    }
    if command.mimed {
        return;
    }
    if let Some(uses) = support.and_then(|support| {
        support
            .commands
            .iter_mut()
            .find(|uses| uses.command == selected)
    }) {
        uses.all = uses.all.saturating_sub(1);
    }
}
