//! Prepares selected command mechanics from actor, kernel and scene definitions.
//!
//! Fixed preparation runs after item ownership is consumed. It latches mechanics
//! and recipients once; cancellation clears the invocation with its command.
//! Magic preparation checks live status and debits MP before recipient selection.
//!
//! # Phases
//!
//! - The Slots summon roll latches in the command.
//! - The Limit command empties the gauge and counts a use.
//! - The command loads its definition; `commands` holds the commands with their
//!   own cost and definition rules.
//! - Frog blocks every command except Attack, Item and the spell Toad.
//! - Linked support, Darkness, Frog, party merge checks, Choco/Mog, Toy Box and
//!   dice adjust the definition and the power.
//! - Recipient normalization selects the targets.

mod commands;

use super::{
    death,
    lucky::LUCKY_HP,
    manipulate, poison,
    target::{normalize, TargetActor, TargetRelations, TargetingPolicy},
    ActionInvocation, DiceFace, PreparationFailure, Support,
};
use crate::{
    actor::placement::FormationArrangement,
    ai::{catalog::SceneActions, runtime::AiFault},
    combatant::{
        limit::LimitGauge,
        party::PartyMember,
        state::{ActorFlags, AiActor, CombatStats, LiveVitals, TargetProperties, Vitals},
        status::StatusState,
        support::SpellSupport,
        ActorId, ActorIdentity, ActorSource,
    },
    mode::BattleMode,
    random::BattleRandom,
    turn::{
        atb::AtbState,
        clock::TimerHolds,
        command::{slot_attack, ActiveCommand, BattleCommand, CommandPhase, QueuedCommand},
    },
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{CommandMechanics, ItemCatalog, MateriaSupportEffect};

use bevy::ecs::query::QueryData;
use bevy::prelude::*;
use lifestream_formats::battle::action::{
    ActionDefinition, AdditionalEffect, Formula, Modifier, StatusDefinition, TargetDefinition,
    TargetScope,
};
use lifestream_formats::{Command, Element, MateriaAbility, StatusEffect};
use rand::RngExt;

/// Lists the actor components that preparation reads and changes.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct ActorData {
    identity: &'static ActorIdentity,
    ai: &'static AiActor,
    flags: &'static ActorFlags,
    status: &'static mut StatusState,
    properties: &'static TargetProperties,
    relations: &'static TargetRelations,
    member: Option<&'static PartyMember>,
    vitals: &'static mut LiveVitals,
    spells: Option<&'static mut SpellSupport>,
    limit: Option<&'static mut LimitGauge>,
    atb: Option<&'static mut AtbState>,
}

/// Holds the command, the scene inputs and the casting updates that preparation shares.
struct Preparation<'a> {
    /// Command to prepare.
    command: &'a QueuedCommand,
    /// Item, kernel and command definitions; absent before resources load.
    catalog: Option<&'a ItemCatalog>,
    /// Scene attacks of the formation's enemies.
    scene_actions: Option<&'a SceneActions>,
    /// Targeting policy of the scene.
    policy: &'a TargetingPolicy,
    /// Whether the formation allows escape.
    escapable: bool,
    /// Whether the battle is the final duel.
    duel: bool,
    /// Number of party members that remain in the battle.
    present_party: usize,
    /// Whether the first cast of a Quadra Magic spent its use.
    quadra_start: bool,
}

impl Preparation<'_> {
    /// Reports whether an escape effect (additional effect `0x05`) fails before
    /// costs because the formation does not allow escape.
    fn escape_forbidden(&self, definition: &ActionDefinition) -> bool {
        definition
            .additional
            .as_ref()
            .is_some_and(|additional| matches!(additional, AdditionalEffect::Escape))
            && !self.escapable
    }
}

/// Holds the acting actor's components that command preparation reads and changes.
struct Caster<'a> {
    /// Actor flags of the caster.
    flags: &'a ActorFlags,
    /// Statuses that the casting gate reads and changes.
    statuses: &'a mut StatusState,
    /// Party record; absent for enemies.
    member: Option<&'a PartyMember>,
    /// Resources that the casting gate debits.
    vitals: &'a mut Vitals,
    /// Quadra Magic, All and summon uses; absent for enemies.
    support: Option<&'a mut SpellSupport>,
}

/// Latches selected mechanics in [`FixedUpdate`] after item preparation and before resolution.
///
/// The first pass of [`BattleCommand::Reels`] latches the recipients of every strike.
/// A retained [`AiFault`] holds the selected command before preparation.
pub(crate) fn prepare(
    mut scenes: Query<
        (
            &mut ActiveCommand,
            &mut BattleRandom,
            &TargetingPolicy,
            &TimerHolds,
            Option<&SceneActions>,
            Option<&FormationArrangement>,
            Option<&BattleMode>,
        ),
        Without<AiFault>,
    >,
    catalog: Option<Res<ItemCatalog>>,
    mut memory: Option<ResMut<GameMemory>>,
    mut actors: Query<ActorData>,
    levels: Query<(&ActorIdentity, &CombatStats)>,
) {
    let Ok((mut active, mut random, policy, holds, scene_actions, arrangement, mode)) =
        scenes.single_mut()
    else {
        return;
    };
    let duel = mode.is_some_and(|mode| mode.duel().is_some());
    if holds.paused {
        return;
    }
    let Some(execution) = &mut active.current else {
        return;
    };
    if !matches!(execution.phase, CommandPhase::Selected) {
        return;
    }
    // The summon row of the Slots calls a summon from 4 + four draws below 10 and
    // level / 21: index (total + level / 21) / 2 - 4, clamped to 0 through 15. The roll
    // latches in the command so that presentation selects the summon's effect.
    if let BattleCommand::Slots {
        symbols: [1, 1, 1],
        summon: summon @ None,
        ..
    } = &mut execution.queued.command
    {
        let level = actors
            .iter()
            .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == execution.queued.actor)
            .and_then(|ActorDataReadOnlyItem { member, .. }| member)
            .map_or(0, |member| i32::from(member.initial.level));
        let total: i32 = 4
            + (0..4)
                .map(|_| i32::from(random.rng.random::<u8>()) * 10 / 256)
                .sum::<i32>();
        *summon = Some(((total + level / 21) / 2 - 4).clamp(0, 15) as u8);
    }
    // The reel combo chooses every strike's recipients when it starts. The target masks
    // stay unchanged until the command ends, so later strikes can hit enemies that
    // earlier strikes kill.
    if let BattleCommand::Reels { strikes, pass: 0 } = &execution.queued.command {
        let long_range = actors
            .iter()
            .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == execution.queued.actor)
            .and_then(|ActorDataReadOnlyItem { member, .. }| member)
            .is_some_and(|member| member.initial.long_range);
        let latched: Vec<Vec<ActorId>> = strikes
            .iter()
            .map(|strike| {
                catalog
                    .as_deref()
                    .and_then(|catalog| catalog.kernel_action(strike.attack))
                    .and_then(|definition| {
                        let (mut targets, _) = recipients(
                            &actors,
                            &execution.queued,
                            &[],
                            definition,
                            policy,
                            long_range,
                            &mut random,
                        )
                        .ok()?;
                        // A random-recipient strike picks its recipient now with the
                        // draw that hit resolution uses: random byte * count / 256.
                        if matches!(&definition.targets,
                            TargetDefinition::Selection(selection) if selection.random)
                        {
                            let ordinal =
                                usize::from(random.rng.random::<u8>()) * targets.len() / 256;
                            targets = targets.get(ordinal).cloned().into_iter().collect();
                        }
                        Some(targets)
                    })
                    .unwrap_or_default()
            })
            .collect();
        if let BattleCommand::Reels { strikes, .. } = &mut execution.queued.command {
            for (strike, targets) in strikes.iter_mut().zip(latched) {
                strike.targets = targets;
            }
        }
    }
    let command = &execution.queued;
    if matches!(
        command.command,
        BattleCommand::Defend
            | BattleCommand::Mime
            | BattleCommand::AiTurn
            | BattleCommand::ActorScripts { .. }
    ) {
        return;
    }
    // A party merge (additional effect 0x10) needs a second present party member.
    let present_party = actors
        .iter()
        .filter(
            |ActorDataReadOnlyItem {
                 identity,
                 relations,
                 ..
             }| {
                matches!(identity.source, ActorSource::Party { .. }) && !relations.excluded
            },
        )
        .count();
    let mut preparation = Preparation {
        command,
        catalog: catalog.as_deref(),
        scene_actions,
        policy,
        escapable: arrangement.is_some_and(|arrangement| arrangement.escapable),
        duel,
        present_party,
        quadra_start: false,
    };
    let prepared = prepare_command(
        &mut actors,
        &levels,
        &mut preparation,
        memory.as_deref_mut(),
        &mut random,
    );
    let quadra_start = preparation.quadra_start;
    if quadra_start && prepared.is_ok() {
        // The first Quadra cast leaves three more.
        execution.queued.quadra = Some(3);
    }
    execution.phase = CommandPhase::Prepared(prepared);
}

/// Prepares the definition, power, support and recipients of the command.
fn prepare_command(
    actors: &mut Query<ActorData>,
    levels: &Query<(&ActorIdentity, &CombatStats)>,
    preparation: &mut Preparation,
    memory: Option<&mut GameMemory>,
    random: &mut BattleRandom,
) -> Result<ActionInvocation, PreparationFailure> {
    let command = preparation.command;
    let catalog = preparation.catalog;
    let mut power = None;
    let mut thrown = 0;
    let mut label = None;
    let ActorDataItem {
        flags,
        status: mut statuses,
        member,
        mut vitals,
        spells: mut support,
        limit: mut gauge,
        atb,
        ..
    } = actors
        .iter_mut()
        .find(|ActorDataItem { identity, .. }| identity.id == command.actor)
        .ok_or(PreparationFailure::MissingDefinition)?;
    let long_range = member.is_some_and(|member| member.initial.long_range);
    // The Limit command empties the gauge and counts a use at the selected level;
    // a mimed Limit does neither.
    if !command.mimed
        && matches!(
            &command.command,
            BattleCommand::Limit { .. }
                | BattleCommand::Reels { pass: 0, .. }
                | BattleCommand::Slots { .. }
        )
    {
        if let Some(gauge) = gauge.as_mut() {
            gauge.amount = 0;
            gauge.target = 0;
            gauge.spent = true;
            // A gauge that filled while the turn waited leaves no boost for the next turn.
            if let Some(mut atb) = atb {
                atb.limit_boost = false;
            }
            gauge.uses = gauge.uses.saturating_add(1);
        }
    }
    let mut caster = Caster {
        flags,
        statuses: &mut statuses,
        member,
        vitals: &mut vitals.0,
        support: support.as_deref_mut(),
    };
    let (mut definition, critical_bonus, requested): (_, _, &[_]) = match &command.command {
        BattleCommand::DeathResponse => (death::definition(), 0, &[][..]),
        BattleCommand::PoisonTick => (poison::definition(), 0, &[][..]),
        // A self result without numbers or changes that shows the attack's effect.
        BattleCommand::SelfEffect { attack } => {
            let mut definition = death::definition();
            definition.presentation.effect = catalog
                .as_ref()
                .and_then(|catalog| catalog.kernel_action(*attack))
                .ok_or(PreparationFailure::MissingDefinition)?
                .presentation
                .effect;
            (definition, 0, &[][..])
        }
        BattleCommand::DeathSentence => (
            commands::death_sentence(preparation, &mut caster)?,
            0,
            &[][..],
        ),
        BattleCommand::Attack { targets }
        | BattleCommand::Steal { targets }
        | BattleCommand::Sense { targets }
        | BattleCommand::Morph { targets }
        | BattleCommand::Deathblow { targets }
        | BattleCommand::Slash { targets, .. }
        | BattleCommand::Mug { targets } => {
            let (mut definition, critical_bonus) =
                commands::weapon(catalog, member, &command.command)?;
            if targets.len() > 1 {
                commands::group_command(&mut definition, caster.support.as_deref_mut(), command);
            }
            (definition, critical_bonus, targets)
        }
        BattleCommand::Manipulate { targets } => {
            let mut definition = command_attack(
                &manipulate::definition(),
                catalog
                    .as_ref()
                    .and_then(|catalog| catalog.command_mechanics(0x0b)),
            );
            if targets.len() > 1 {
                commands::group_command(&mut definition, caster.support.as_deref_mut(), command);
            }
            (definition, 0, targets)
        }
        BattleCommand::Throw { item, targets } => {
            let (definition, attack) = commands::throw(catalog, member, item)?;
            thrown = attack;
            (definition, 0, targets)
        }
        BattleCommand::Coin { amount, targets } => {
            let (definition, coin_power) = commands::coin(memory, catalog, command.mimed, amount)?;
            power = Some(coin_power);
            (definition, 0, targets)
        }
        BattleCommand::Magic {
            ability,
            scope,
            targets,
        } => (
            commands::magic(preparation, &mut caster, ability, scope, targets)?,
            0,
            targets,
        ),
        BattleCommand::Summon { summon, targets } => (
            commands::summon(preparation, &mut caster, summon)?,
            0,
            targets,
        ),
        BattleCommand::SceneAttack { attack, targets } => (
            commands::scene_attack(preparation, &mut caster, attack)?,
            0,
            targets,
        ),
        BattleCommand::FollowUp { attack, .. } => (
            catalog
                .as_ref()
                .and_then(|catalog| catalog.kernel_action(*attack))
                .ok_or(PreparationFailure::MissingDefinition)?
                .clone(),
            0,
            &[][..],
        ),
        BattleCommand::Limit { attack, targets } => {
            let mut definition = catalog
                .as_ref()
                .and_then(|catalog| catalog.limit_action(*attack))
                .ok_or(PreparationFailure::MissingDefinition)?
                .clone();
            // Limits use one camera word for both slots: the single-target word,
            // or the multi-target word in the final duel.
            let [single, multi] = definition.presentation.cameras;
            let camera = if preparation.duel { multi } else { single };
            definition.presentation.cameras = [camera, camera];
            (definition, 0, targets)
        }
        BattleCommand::RestoreModel => return Err(PreparationFailure::Restoring),
        BattleCommand::Change => return Err(PreparationFailure::RowChange),
        BattleCommand::Transformed { attack, targets } => (
            catalog
                .as_ref()
                .and_then(|catalog| catalog.kernel_action(*attack))
                .ok_or(PreparationFailure::MissingDefinition)?
                .clone(),
            0,
            &targets[..],
        ),
        // The selected attack costs no MP and keeps the Limit's actor stream.
        BattleCommand::Slots {
            symbols, summon, ..
        } => {
            let mut definition = catalog
                .as_ref()
                .and_then(|catalog| catalog.kernel_action(slot_attack(symbols, *summon)))
                .ok_or(PreparationFailure::MissingDefinition)?
                .clone();
            definition.mp_cost = 0;
            (definition, 0, &[][..])
        }
        BattleCommand::Reels { strikes, pass } => {
            let strike = strikes.get(*pass).ok_or(PreparationFailure::ReelsSpent)?;
            let mut definition = catalog
                .as_ref()
                .and_then(|catalog| catalog.kernel_action(strike.attack))
                .ok_or(PreparationFailure::MissingDefinition)?
                .clone();
            if strike.critical {
                definition
                    .damage
                    .modifiers
                    .push(Modifier::AlwaysCriticalHit);
            }
            (definition, 0, &[][..])
        }
        BattleCommand::EnemySkill { skill, targets } => (
            commands::enemy_skill(preparation, &mut caster, skill)?,
            0,
            targets,
        ),
        BattleCommand::Item { item, targets, .. } => {
            let definition = catalog
                .as_ref()
                .and_then(|catalog| catalog.item(item))
                .and_then(|item| item.battle_action.as_ref())
                .ok_or(PreparationFailure::MissingDefinition)?;
            if preparation.escape_forbidden(definition) {
                return Err(PreparationFailure::Inescapable);
            }
            (definition.clone(), 0, targets)
        }
        BattleCommand::Defend
        | BattleCommand::Mime
        | BattleCommand::AiTurn
        | BattleCommand::ActorScripts { .. } => return Err(PreparationFailure::MissingDefinition),
    };
    if statuses.current.contains(&StatusEffect::Frog)
        && !flags.free_actions
        && command.command.kernel_command().is_some_and(frog_blocks)
    {
        return Err(PreparationFailure::Frog);
    }
    let support = linked_support(&command.command, member);
    if matches!(
        command.command,
        BattleCommand::Attack { .. }
            | BattleCommand::Mug { .. }
            | BattleCommand::Morph { .. }
            | BattleCommand::Deathblow { .. }
            | BattleCommand::Slash { .. }
    ) {
        if statuses.current.contains(&StatusEffect::Darkness) {
            definition.damage.accuracy /= 2;
        }
        if statuses.current.contains(&StatusEffect::Frog) {
            definition.presentation.sounds = [Some(0x16b), Some(0x16c), Some(5)];
            definition.presentation.impact = Some(0);
        }
        // At 7777 HP a physical attack loses its elements and added statuses. The HP
        // snapshot that the original reads equals combat HP when an action starts.
        if vitals.0.hp == LUCKY_HP {
            definition.damage.elements.clear();
            definition.statuses = StatusDefinition::None;
        }
    }
    if preparation.present_party < 2
        && definition
            .additional
            .as_ref()
            .is_some_and(|additional| matches!(additional, AdditionalEffect::Combine))
    {
        return Err(PreparationFailure::NoPartner);
    }
    // Choco/Mog (additional effect 0x02) becomes Fat Chocobo, kernel attack 0x60,
    // when a random byte falls below its parameter.
    if let Some(AdditionalEffect::FatChocobo { chance }) = definition.additional {
        if random.rng.random::<u8>() < chance {
            definition = catalog
                .as_ref()
                .and_then(|catalog| catalog.kernel_action(0x60))
                .ok_or(PreparationFailure::MissingDefinition)?
                .clone();
            label = Some(0x60);
        }
    }
    // Toy Box (additional effect 0x08) draws a variant r below 7: the effect advances
    // by r and the power becomes (r + 4) * 8.
    if definition
        .additional
        .as_ref()
        .is_some_and(|additional| matches!(additional, AdditionalEffect::ToyBox))
    {
        let variant = (u16::from(random.rng.random::<u8>()) * 7 / 256) as u8;
        definition.presentation.effect = definition
            .presentation
            .effect
            .map(|effect| effect.wrapping_add(variant));
        power = Some((u32::from(variant) + 4) * 8);
    }
    // Dice roll once per action, so every recipient takes the same amount.
    let dice = if matches!(definition.damage.calculation.formula, Formula::Dice) {
        let (dice, dice_power) = roll_dice(levels, &command.actor, random)?;
        power = Some(dice_power);
        dice
    } else {
        Vec::new()
    };
    let (mut targets, ranged) = recipients(
        actors,
        command,
        requested,
        &definition,
        preparation.policy,
        long_range,
        random,
    )?;
    // A reel strike hits the recipient that the first pass latched for it.
    if let BattleCommand::Reels { strikes, pass } = &command.command {
        if let Some(latched) = strikes
            .get(*pass)
            .map(|strike| &strike.targets)
            .filter(|latched| !latched.is_empty())
        {
            targets = latched.clone();
        }
    }
    if targets.is_empty() {
        return Err(PreparationFailure::NoTargets);
    }
    Ok(ActionInvocation {
        dice,
        support,
        power: power.unwrap_or_else(|| u32::from(definition.damage.power)),
        thrown,
        definition,
        targets,
        ranged,
        critical_bonus,
        label,
    })
}

/// Reports whether Frog blocks a kernel command byte.
///
/// A frog can attack and use items. Magic, Summon and Enemy Skill check their
/// attack in `casting`. A command chosen before the actor became a frog, such as a
/// Limit, reaches this check.
fn frog_blocks(command: u8) -> bool {
    !matches!(command, 0x01..=0x04 | 0x0d)
}

/// Returns the support that the materia granting the spell, summon or command links.
fn linked_support(command: &BattleCommand, member: Option<&PartyMember>) -> Support {
    let ability = match command {
        BattleCommand::Magic { ability, .. } => Some(MateriaAbility::Magic(*ability)),
        BattleCommand::Summon { summon, .. } => Some(MateriaAbility::Summon(*summon)),
        other => other
            .kernel_command()
            .and_then(Command::from_raw)
            .map(MateriaAbility::Command),
    };
    let linked = ability.and_then(|ability| {
        member.and_then(|member| {
            member
                .initial
                .abilities
                .iter()
                .find(|entry| entry.id == ability)
        })
    });
    // Support paired with Master Command reaches every command other than Magic,
    // Summon and limits; whether it also reaches spells and summons is not
    // known. A ready limit replaces the Attack row with a row that carries no
    // support, so limits never steal, absorb or add a cut.
    let command_support = member
        .filter(|_| {
            !matches!(
                command,
                BattleCommand::Magic { .. }
                    | BattleCommand::Summon { .. }
                    | BattleCommand::Limit { .. }
                    | BattleCommand::Slots { .. }
                    | BattleCommand::Reels { .. }
            )
        })
        .map_or(&[][..], |member| member.initial.command_support.as_slice());
    let has = |wanted: fn(&MateriaSupportEffect) -> bool| {
        linked.is_some_and(|linked| linked.support.iter().any(wanted))
            || command_support.iter().any(wanted)
    };

    Support {
        hp_absorb: has(|effect| matches!(effect, MateriaSupportEffect::HpAbsorb)),
        mp_absorb: has(|effect| matches!(effect, MateriaSupportEffect::MpAbsorb)),
        steal: has(|effect| matches!(effect, MateriaSupportEffect::StealAsWell)),
        added_cut: has(|effect| matches!(effect, MateriaSupportEffect::AddedCut)),
        bonus: linked.map_or(0, |linked| u32::from(linked.turbo_level) * 10),
    }
}

/// Rolls the dice of a dice formula for the acting actor's level.
///
/// The acting level / 10 dice (2 through 6) score 100 * face sum * largest
/// equal-face count. Returns the faces and the formula power.
fn roll_dice(
    levels: &Query<(&ActorIdentity, &CombatStats)>,
    actor: &ActorId,
    random: &mut BattleRandom,
) -> Result<(Vec<DiceFace>, u32), PreparationFailure> {
    let mut dice = Vec::new();
    let level = levels
        .iter()
        .find(|(identity, _)| identity.id == *actor)
        .map(|(_, stats)| stats.level)
        .ok_or(PreparationFailure::MissingDefinition)?;
    let mut counts = [0u32; 6];
    for _ in 0..(level / 10).clamp(2, 6) {
        let face = usize::from(random.rng.random::<u8>()) * 6 / 256;
        dice.push(match face {
            0 => DiceFace::One,
            1 => DiceFace::Two,
            2 => DiceFace::Three,
            3 => DiceFace::Four,
            4 => DiceFace::Five,
            // A byte times 6 divided by 256 stays in 0..=5.
            _ => DiceFace::Six,
        });
        if let Some(count) = counts.get_mut(face) {
            *count += 1;
        }
    }
    let sum: u32 = (1..=6).zip(&counts).map(|(face, count)| face * count).sum();
    let most = counts.iter().max().cloned().unwrap_or(0);
    Ok((dice, 100 * sum * most))
}

/// Selects the recipients of the command from the live actors.
///
/// A follow-up keeps its resolved recipients that still live; none selects the
/// actor. Other commands normalize the `requested` recipients.
///
/// A party actor's Cut, Hit or Punch action and its Steal cannot reach enemies in
/// rows past 15. Without `long_range` they leave the recipients, and an action
/// left without recipients fails with [`PreparationFailure::OutOfReach`]. With
/// `long_range` they stay, and the returned flag reports that the actor attacks
/// from its position.
fn recipients(
    actors: &Query<ActorData>,
    command: &QueuedCommand,
    requested: &[ActorId],
    definition: &ActionDefinition,
    policy: &TargetingPolicy,
    long_range: bool,
    random: &mut BattleRandom,
) -> Result<(Vec<ActorId>, bool), PreparationFailure> {
    let mut recipients: Vec<_> = actors
        .iter()
        .map(
            |ActorDataReadOnlyItem {
                 identity,
                 ai,
                 status: statuses,
                 relations,
                 ..
             }| TargetActor {
                id: &identity.id,
                lane: usize::from(&ai.slot),
                confused: statuses.current.contains(&StatusEffect::Confusion),
                manipulated: statuses.current.contains(&StatusEffect::Manipulate),
                relations,
            },
        )
        .collect();
    recipients.sort_by_key(|actor| actor.lane);
    let owner = recipients
        .iter()
        .find(|actor| *actor.id == command.actor)
        .ok_or(PreparationFailure::MissingDefinition)?;
    if let BattleCommand::FollowUp { targets, .. } = &command.command {
        let living: Vec<_> = targets
            .iter()
            .filter(|id| {
                actors.iter().any(
                    |ActorDataReadOnlyItem {
                         identity,
                         status: statuses,
                         ..
                     }| {
                        identity.id == **id && !statuses.current.contains(&StatusEffect::Death)
                    },
                )
            })
            .cloned()
            .collect();
        return Ok((
            if living.is_empty() {
                vec![command.actor]
            } else {
                living
            },
            false,
        ));
    }
    let mut targets = normalize(
        owner,
        requested,
        definition,
        &recipients,
        policy,
        &mut random.rng,
    );
    // Sense never checks reach.
    let physical = definition
        .damage
        .elements
        .iter()
        .any(|element| matches!(element, Element::Cut | Element::Hit | Element::Punch))
        && !matches!(command.command, BattleCommand::Sense { .. });
    if owner.lane >= 3 || !(physical || matches!(command.command, BattleCommand::Steal { .. })) {
        return Ok((targets, false));
    }
    let reachable = |id: &ActorId| {
        actors
            .iter()
            .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == *id)
            .is_none_or(|ActorDataReadOnlyItem { ai, properties, .. }| {
                usize::from(&ai.slot) < 4 || properties.row <= 15
            })
    };
    if targets.iter().all(reachable) {
        return Ok((targets, false));
    }
    if long_range {
        return Ok((targets, true));
    }
    targets.retain(reachable);
    if targets.is_empty() {
        return Err(PreparationFailure::OutOfReach);
    }
    Ok((targets, false))
}

/// Applies a command's targeting and camera overrides to its weapon attack.
///
/// Command targeting that permits a single/group toggle starts as a single
/// recipient on its preferred side: commands carry no All count, so the menu
/// clears the default-group and toggle bits `0x0c`.
pub(crate) fn command_attack(
    weapon: &ActionDefinition,
    mechanics: Option<&CommandMechanics>,
) -> ActionDefinition {
    let mut definition = weapon.clone();
    let Some(mechanics) = mechanics else {
        return definition;
    };
    if let Some(targets) = &mechanics.targets {
        definition.targets = targets.clone();
        if let TargetDefinition::Selection(selection) = &mut definition.targets {
            if selection.toggle_scope {
                selection.scope = TargetScope::Individual;
                selection.toggle_scope = false;
            }
        }
    }
    for (camera, command) in definition
        .presentation
        .cameras
        .iter_mut()
        .zip(&mechanics.cameras)
    {
        if command.is_some() {
            *camera = *command;
        }
    }
    definition
}
