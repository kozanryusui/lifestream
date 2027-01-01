//! Commits the consequences of a hit that lands on its recipient.
//!
//! A landed hit commits its resources and statuses in this order:
//!
//! - Steal and Mug take an item; Manipulate takes control of the recipient.
//! - A Morph kill replaces the enemy's drops; Morph and Flash kills select the
//!   disappearance.
//! - Removal takes the recipient out of the battle.
//! - A party member learns an enemy's Enemy Skill.
//! - Row changes, stat modifiers and enemy thefts of items and gil commit.
//! - A thief that dies returns its stolen goods.
//! - Enemy damage fills the recipient's Limit gauge.
//! - Turn, death and revival flags, resources and statuses commit.
//! - The hit result and the Sense record join the group; the drain collects the hit.

use super::{passes::GroupHits, passes::HitState, Action, ResolveParams, Scene};
use crate::combatant::{affinities::ElementSet, status::StatusSet};
use crate::{
    action::{
        additional::{HitEffect, RemovalScope, StatRecipient},
        direction::DirectionalHit,
        hit::HitApplication,
        manipulate::Manipulation,
        presentation::{self, HurtStreams},
        result::{
            ActorReaction, ActorSnapshot, HitOutcome, HitResult, ResolutionFailure, ResourceKind,
            ResultId, ResultMessage,
        },
        sense::SenseTarget,
        steal::{self, Theft},
        target::TargetRelations,
    },
    actor::appearance::DisappearanceMode,
    checks::ExtItemCredited,
    combatant::{
        affinities::Affinities,
        enemy::EnemyMember,
        state::{ActorFlags, AiActor, CombatStats, LiveVitals},
        status::StatusState,
        ActorId, ActorIdentity, ActorSource,
    },
    outcome::reward::RewardItem,
    status::transitions,
    turn::command::{BattleCommand, Slash},
};

use bevy::prelude::*;
use lifestream_formats::{EquipmentSpecialEffect, StatusEffect};
use log::error;
use rand::RngExt;

/// Holds a recipient and the calculated hit that lands on it.
pub(super) struct Landing<'a> {
    /// Recipient actor, after cover.
    pub target: ActorId,
    /// Recipient entity, after cover.
    pub entity: Entity,
    /// Reaction streams of the recipient.
    pub ordinary_hurt: HurtStreams,
    /// Actor that the recipient covers, if cover moved the hit.
    pub protected: Option<ActorId>,
    /// Calculated outcome and recipient values after the hit.
    pub application: HitApplication,
    /// Recipient values before the hit.
    pub before: ActorSnapshot,
    /// Back-hit and turn result of a physical hit.
    pub directional: Option<DirectionalHit>,
    /// Whether an enemy acts.
    pub acting_enemy: bool,
    /// Effective stats of the acting actor.
    pub source_stats: CombatStats,
    /// Effective stats of the recipient.
    pub target_stats: CombatStats,
    /// Identity of the recipient.
    pub identity: &'a ActorIdentity,
    /// AI slot of the recipient.
    pub ai: &'a AiActor,
    /// Affinities of the recipient.
    pub affinities: Mut<'a, Affinities>,
    /// Target relations of the recipient.
    pub relations: Mut<'a, TargetRelations>,
    /// Resources of the recipient.
    pub vitals: Mut<'a, LiveVitals>,
    /// Statuses of the recipient.
    pub statuses: Mut<'a, StatusState>,
    /// Actor flags of the recipient.
    pub flags: Mut<'a, ActorFlags>,
}

/// Commits a landed hit to its recipient and adds its result to the group.
pub(super) fn land(
    params: &mut ResolveParams,
    scene: &mut Scene,
    action: &Action,
    state: &mut HitState,
    group: &mut GroupHits,
    landing: Landing,
) -> Result<(), ResolutionFailure> {
    let Action {
        id,
        queued,
        invocation,
        additional,
        source_entity,
    } = *action;
    let HitState {
        ref mut manipulated,
        ref mut removed_party,
        ..
    } = *state;
    let ResolveParams {
        ref mut commands,
        ref mut memory,
        ref catalog,
        ref party,
        ref mut limits,
        ref mut modifiers,
        ref mut rewards,
        ref enemies,
        ref mut appearances,
        ref mut learnable,
        ..
    } = *params;
    let Scene {
        ref mut inventory,
        ref mut random,
        arrangement,
        ..
    } = *scene;
    let GroupHits {
        group: group_index,
        ref mut hits,
        ref mut senses,
        ref mut drain,
    } = *group;
    let Landing {
        target,
        entity,
        ordinary_hurt,
        protected,
        mut application,
        before,
        directional,
        acting_enemy,
        source_stats,
        target_stats,
        identity,
        ai,
        affinities,
        mut relations,
        mut vitals,
        mut statuses,
        mut flags,
    } = landing;
    let recipient_party = party.get(entity).ok().map(|member| &member.initial);
    let mut messages = if (matches!(
        queued.command,
        BattleCommand::Steal { .. } | BattleCommand::Mug { .. }
    ) || invocation.support.steal)
        && !matches!(application.outcome, HitOutcome::Miss)
    {
        let boosted = party.get(source_entity).is_ok_and(|member| {
            member
                .initial
                .effects
                .special_effects
                .contains(&EquipmentSpecialEffect::StealingRateIncrease)
        });
        let mut enemy = rewards.get_mut(entity).ok();
        let theft = steal::attempt(
            source_stats.level,
            target_stats.level,
            boosted,
            enemy.as_deref_mut(),
            &inventory.credited_checks,
            &mut random.rng,
        );
        let (entry, parameters) = match &theft {
            Theft::Stolen(RewardItem::Item(item)) => {
                if !inventory.add(item) {
                    error!("Battle steal could not store item {}", item.raw());
                }
                (0x2f, vec![u32::from(item.raw())])
            }
            Theft::Stolen(RewardItem::Materia(materia)) => {
                error!("Battle steal of materia {materia:?} has no stock owner");
                (0x2f, Vec::new())
            }
            Theft::Stolen(RewardItem::Extension(item)) => {
                // Theft survives escape, so send credit before victory rewards.
                inventory.credited_checks.push(*item);
                commands.write_message(ExtItemCredited { item: *item });
                (ResultMessage::STOLEN_CHECK, vec![item.0])
            }
            Theft::Failed => (0x30, Vec::new()),
            Theft::Nothing => (0x31, Vec::new()),
        };
        vec![ResultMessage {
            entry,
            parameters,
            duration: None,
            delay: 0,
            sound: false,
        }]
    } else {
        Vec::new()
    };
    if matches!(queued.command, BattleCommand::Manipulate { .. })
        && !matches!(application.outcome, HitOutcome::Miss)
    {
        // The acting party actor now selects this enemy's turns.
        commands
            .entity(source_entity)
            .insert(Manipulation { target });
        *manipulated = true;
        messages.push(ResultMessage {
            entry: 0x5a,
            parameters: vec![
                usize::from(&ai.slot) as u32,
                u32::from(enemy_letter(enemies, entity)),
            ],
            duration: None,
            delay: 0,
            sound: false,
        });
    }
    let morphed = matches!(queued.command, BattleCommand::Morph { .. })
        && before.vitals.hp != 0
        && application.after.vitals.hp == 0;
    // A Morph kill takes the enemy's reward once and replaces its drops.
    if let Some(mut enemy) = rewards.get_mut(entity).ok().filter(|_| morphed) {
        let check = enemy
            .morph_check
            .take()
            .filter(|id| !inventory.credited_checks.contains(id));
        let morph = enemy.morph.take();
        let transformed = check.is_some() || morph.is_some();
        enemy.drops_suppressed |= transformed;
        if let Some(item) = check {
            inventory.credited_checks.push(item);
            commands.write_message(ExtItemCredited { item });
            messages.push(ResultMessage {
                entry: ResultMessage::MORPH_CHECK,
                parameters: vec![item.0],
                duration: None,
                delay: 0,
                sound: false,
            });
        }
        if let Some(item) = morph {
            let parameters = match &item {
                RewardItem::Item(item) => {
                    if !inventory.add(item) {
                        error!("Battle Morph could not store item {}", item.raw());
                    }
                    vec![u32::from(item.raw())]
                }
                RewardItem::Materia(materia) => {
                    error!("Battle Morph into materia {materia:?} has no stock owner");
                    Vec::new()
                }
                // Morph rewards come from scene data, which holds no extension items.
                RewardItem::Extension(item) => {
                    error!("Battle Morph into extension item {item:?} has no owner");
                    Vec::new()
                }
            };
            messages.push(ResultMessage {
                entry: 0x56,
                parameters,
                duration: None,
                delay: 0,
                sound: false,
            });
        }
        // Long fades and modes from 17 keep their disappearance.
        if let Some(mut appearance) = appearances.get_mut(entity).ok().filter(|_| transformed) {
            if !matches!(
                appearance.disappearance,
                DisappearanceMode::LongFade | DisappearanceMode::Inactive { value: 17.. }
            ) {
                appearance.disappearance = DisappearanceMode::Flatten;
            }
        }
    }
    // A Flash kill switches the recipient to the rising disappearance (mode 8).
    if matches!(
        queued.command,
        BattleCommand::Slash {
            slash: Slash::Flash,
            ..
        }
    ) && application.after.statuses.contains(&StatusEffect::Death)
    {
        if let Ok(mut appearance) = appearances.get_mut(entity) {
            if !matches!(
                appearance.disappearance,
                DisappearanceMode::LongFade | DisappearanceMode::Inactive { value: 17.. }
            ) {
                appearance.disappearance = DisappearanceMode::Rise;
            }
        }
    }
    // A removed actor leaves the battle: an enemy grants no rewards and
    // takes no reactions; a party member loses its statuses and turns.
    if let (Some(HitEffect::Remove { scope }), false) =
        (&additional, matches!(application.outcome, HitOutcome::Miss))
    {
        let enemy = matches!(identity.source, ActorSource::Enemy { .. });
        let removed = match scope {
            RemovalScope::Party => !enemy,
            RemovalScope::Any => true,
            RemovalScope::Enemies => enemy,
            RemovalScope::Exit => enemy && !affinities.protection.contains(&StatusEffect::Death),
        };
        if removed {
            relations.excluded = true;
            relations.escaped = matches!(scope, RemovalScope::Any | RemovalScope::Enemies);
            if !enemy {
                statuses.current = StatusSet::default();
                *flags = ActorFlags::default();
                removed_party.push(target);
            }
        }
    }
    // The check follows the learning rule for misses and immunity. A group
    // attack or a repeat cast announces the reward only on first contact.
    if let BattleCommand::SceneAttack { attack, .. } = &queued.command {
        if acting_enemy
            && matches!(identity.source, ActorSource::Party { .. })
            && params.drops.skills.contains_key(attack)
            && !inventory.skill_checks.contains(attack)
        {
            inventory.skill_checks.push(*attack);
            messages.push(ResultMessage {
                entry: ResultMessage::SKILL_CHECK,
                parameters: vec![u32::from(*attack)],
                duration: None,
                delay: 0,
                sound: true,
            });
        }
    }
    // A party member with Enemy Skill materia learns an enemy's Enemy Skill
    // whether or not it lands, and reacts with the learning pose.
    let learned_skill = match &queued.command {
        BattleCommand::SceneAttack { attack, .. }
            if acting_enemy && !params.rules.skills_from_items && (0x48..0x60).contains(attack) =>
        {
            Some(*attack)
        }
        _ => None,
    }
    .filter(|attack| {
        let bit = 1u32 << (attack - 0x48);
        learnable.get_mut(entity).is_ok_and(|mut skills| {
            let new = skills.learned & bit == 0;
            skills.learned |= bit;
            new
        })
    });
    if let Some(attack) = learned_skill {
        messages.push(ResultMessage {
            entry: 0x73,
            parameters: vec![u32::from(attack)],
            duration: None,
            delay: 0,
            sound: false,
        });
    }
    let row_reaction = if matches!(additional, Some(HitEffect::Row))
        && !matches!(application.outcome, HitOutcome::Miss)
        && matches!(identity.source, ActorSource::Party { .. })
        && arrangement.layout.allows_row_change()
    {
        let selector = if flags.back_row { 0x32 } else { 0x31 };
        flags.back_row = !flags.back_row;
        Some(selector)
    } else {
        None
    };
    if !matches!(application.outcome, HitOutcome::Miss) {
        if let Some(HitEffect::Stats {
            recipient,
            change,
            delta,
        }) = &additional
        {
            let recipient = match recipient {
                StatRecipient::Source => source_entity,
                StatRecipient::Target => entity,
            };
            modifiers
                .get_mut(recipient)
                .map_err(|_| ResolutionFailure::MissingActor)?
                .add(change, *delta);
        }
    }
    if !matches!(application.outcome, HitOutcome::Miss) && acting_enemy && recipient_party.is_some()
    {
        match &additional {
            Some(HitEffect::StealItem) => {
                if let Ok(mut thief) = rewards.get_mut(source_entity) {
                    // A thief holds one item; the pick ignores stack quantities.
                    // Kept items, such as progression items of a randomizer
                    // game, are never stolen.
                    if thief.stolen_item.is_none() {
                        let stacks: Vec<_> = inventory
                            .slots
                            .iter()
                            .filter(|slot| slot.available > 0)
                            .filter_map(|slot| slot.item.clone())
                            .filter(|item| {
                                !catalog
                                    .as_deref()
                                    .and_then(|catalog| catalog.item(item))
                                    .is_some_and(|definition| definition.kept)
                            })
                            .collect();
                        let pick = if stacks.is_empty() {
                            None
                        } else {
                            stacks.get(usize::from(random.rng.random::<u16>()) % stacks.len())
                        };
                        if let Some(item) = pick {
                            if let Ok(reservation) = inventory.reserve(item) {
                                inventory.consume(reservation);
                                messages.push(ResultMessage {
                                    entry: 0x53,
                                    parameters: vec![u32::from(item.raw())],
                                    duration: None,
                                    delay: 0,
                                    sound: false,
                                });
                                thief.stolen_item = Some(item.clone());
                            }
                        }
                    }
                }
            }
            Some(HitEffect::StealGil) => {
                if let Ok(mut thief) = rewards.get_mut(source_entity) {
                    let party_gil = memory.memory.gil();
                    // The thief takes 20 gil per level, limited by party gil.
                    let amount = (u32::from(source_stats.level) * 20).min(party_gil);
                    // The held total stays below the 16-bit limit.
                    if amount != 0 && thief.stolen_gil + amount < 0xffff {
                        thief.stolen_gil += amount;
                        memory.memory.set_gil(party_gil - amount);
                        messages.push(ResultMessage {
                            entry: 0x55,
                            parameters: vec![amount as u32],
                            duration: None,
                            delay: 0,
                            sound: false,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    // A thief that dies, rather than leaving the battle, returns its stolen goods.
    if !relations.excluded
        && !before.statuses.contains(&StatusEffect::Death)
        && application.after.statuses.contains(&StatusEffect::Death)
    {
        if let Ok(mut thief) = rewards.get_mut(entity) {
            if thief.stolen_gil != 0 {
                let gil = memory.memory.gil();
                memory.memory.set_gil(gil.saturating_add(thief.stolen_gil));
                messages.push(ResultMessage {
                    entry: 0x54,
                    parameters: vec![thief.stolen_gil as u32],
                    duration: None,
                    delay: 0,
                    sound: false,
                });
                thief.stolen_gil = 0;
            }
            if let Some(item) = thief.stolen_item.take() {
                if !inventory.add(&item) {
                    error!("Battle could not return stolen item {}", item.raw());
                }
                messages.push(ResultMessage {
                    entry: 0x52,
                    parameters: vec![u32::from(item.raw())],
                    duration: None,
                    delay: 0,
                    sound: false,
                });
            }
        }
    }
    if acting_enemy {
        if let (
            Ok(mut gauge),
            Some(member),
            HitOutcome::Amount {
                points,
                resource: ResourceKind::Hp,
                healing: false,
                ..
            },
        ) = (
            limits.get_mut(entity),
            recipient_party,
            &application.outcome,
        ) {
            if let Err(failure) = gauge.gain(
                &member.character_id,
                catalog.as_deref(),
                *points,
                application.after.vitals.hp_max,
                &application.after.statuses,
            ) {
                error!(
                    "Battle Limit gain aborted for actor {}: {failure:#}",
                    target.value
                );
            }
            application.after.limit = Some(gauge.amount);
        }
    }
    if application.physical_hit && directional.is_some_and(|direction| direction.turn_target) {
        flags.facing = !flags.facing;
    }
    if statuses.current.contains(&StatusEffect::Death)
        && !application.after.statuses.contains(&StatusEffect::Death)
    {
        transitions::revive(commands, entity, &mut flags, &ai.slot);
    } else if !statuses.current.contains(&StatusEffect::Death)
        && application.after.statuses.contains(&StatusEffect::Death)
    {
        transitions::die(commands, entity);
    }
    vitals.0 = application.after.vitals;
    statuses.current = application.after.statuses;
    let mut presentation = presentation::select(
        &identity.source,
        &invocation.definition,
        &ordinary_hurt,
        acting_enemy,
        &before,
        &application,
    );
    if let Some(selector) = row_reaction {
        presentation.reaction = ActorReaction::Stream { selector };
    }
    if learned_skill.is_some() {
        presentation.reaction = ActorReaction::Stream { selector: 0x0a };
    }
    if let Some(protected) = protected {
        presentation.reaction = ActorReaction::Cover { protected };
    }
    if matches!(queued.command, BattleCommand::Sense { .. }) {
        let member = enemies.get(entity).ok();
        // A letter shows only when the formation holds several of the enemy.
        let letter = member
            .filter(|member| {
                enemies
                    .iter()
                    .filter(|other| other.enemy == member.enemy)
                    .count()
                    > 1
            })
            .map(|member| member.ordinal);
        senses.push(SenseTarget {
            lane: usize::from(&ai.slot) as u16,
            letter,
            level: target_stats.level,
            hp: application.after.vitals.hp,
            hp_max: application.after.vitals.hp_max,
            mp: application.after.vitals.mp,
            mp_max: application.after.vitals.mp_max,
            kind: member.map(|member| member.enemy),
            // The Death, sure-hit and double categories list as weaknesses.
            weak: affinities
                .elements
                .iter()
                .take(3)
                .fold(ElementSet::default(), |weak, elements| weak.union(elements)),
        });
    }
    hits.push(HitResult {
        id: ResultId {
            action: *id,
            group: group_index,
            hit: hits.len(),
        },
        target,
        outcome: application.outcome,
        presentation,
        secondary_reaction: application.secondary_reaction,
        messages,
        before,
        after: application.after,
        final_death: false,
    });
    if let Some(hit) = hits.last() {
        drain.collect(&invocation.definition, &invocation.support, hit);
    }
    Ok(())
}

/// Returns the name letter parameter of an enemy for battle text, `0xffff` for none.
///
/// A letter shows only when the formation holds several of the same enemy; the
/// value is the enemy's ordinal among them.
pub(super) fn enemy_letter(enemies: &Query<&EnemyMember>, entity: Entity) -> u16 {
    enemies
        .get(entity)
        .ok()
        .filter(|member| {
            enemies
                .iter()
                .filter(|other| other.enemy == member.enemy)
                .count()
                > 1
        })
        .map_or(0xffff, |member| u16::from(member.ordinal))
}
