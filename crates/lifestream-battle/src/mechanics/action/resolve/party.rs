//! Applies the party-wide changes of an action after its hit passes.
//!
//! | Change | Effect |
//! | --- | --- |
//! | Party revival and Limit fill | Changes every party member and adds an after-action group |
//! | Combine | Merges the present party members into the acting member |
//! | Transform | Gives the acting member a form with automatic control |
//! | Added Cut | Queues a weapon attack on the selected recipients |
//! | Follow-up | Selects the follow-up attack and its recipients |

use super::{self_change, Action, ActorData, ResolveParams, Scene};
use super::{ActorDataItem, ActorDataReadOnlyItem};
use crate::{
    action::{
        additional::HitEffect,
        finish,
        result::{
            ActorReaction, ActorSnapshot, FollowUp, HitOutcome, HitPresentation, HitResult,
            ResolutionFailure, ResultId, VisualGroup, VisualGroupKind,
        },
    },
    combatant::{
        state::{ActorFlags, CombatStats, Vitals},
        status::StatusSet,
        transform::{Transformation, FORMS},
        ActorId, ActorSource,
    },
    presentation::resources::MaximaDue,
    status::transitions,
    turn::command::{BattleCommand, QueuedCommand, QueuedWork, SchedulingClass},
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_vm_battle::memory::MemoryAccess;
use log::error;

/// Applies a party revival or Limit fill to every party member in lane order.
///
/// Members that the change leaves unchanged get no hit; the group joins only
/// when it holds a hit.
pub(super) fn restore(
    actors: &mut Query<ActorData>,
    params: &mut ResolveParams,
    action: &Action,
    effect: &HitEffect,
    groups: &mut Vec<VisualGroup>,
) -> Result<(), ResolutionFailure> {
    let Action {
        id, source_entity, ..
    } = *action;
    let limits = &mut params.limits;
    let mut recipients: Vec<_> = actors
        .iter()
        .filter(|ActorDataReadOnlyItem { identity, .. }| {
            matches!(identity.source, ActorSource::Party { .. })
        })
        .map(
            |ActorDataReadOnlyItem {
                 entity,
                 identity,
                 ai,
                 ..
             }| (usize::from(&ai.slot), entity, identity.id),
        )
        .collect();
    recipients.sort_by_key(|(lane, ..)| *lane);
    let group = groups.len();
    let mut hits = Vec::new();
    for (_, entity, target) in recipients {
        let ActorDataItem {
            ai,
            mut vitals,
            status: mut statuses,
            mut flags,
            ..
        } = actors
            .get_mut(entity)
            .map_err(|_| ResolutionFailure::MissingActor)?;
        let mut gauge = limits
            .get_mut(entity)
            .map_err(|_| ResolutionFailure::MissingActor)?;
        let before = ActorSnapshot {
            vitals: vitals.0,
            statuses: statuses.current,
            limit: Some(gauge.amount),
        };
        let after = match finish::apply(effect, &before, entity == source_entity) {
            Ok(Some(after)) => after,
            Ok(None) => continue,
            Err(failure) => {
                error!(
                    "Battle completion change aborted for actor {}: {failure}",
                    target.value
                );
                continue;
            }
        };
        vitals.0 = after.vitals;
        if statuses.current.contains(&StatusEffect::Death)
            && !after.statuses.contains(&StatusEffect::Death)
        {
            transitions::revive(&mut params.commands, entity, &mut flags, &ai.slot);
        } else if !statuses.current.contains(&StatusEffect::Death)
            && after.statuses.contains(&StatusEffect::Death)
        {
            transitions::die(&mut params.commands, entity);
        }
        statuses.current = after.statuses;
        if let Some(amount) = after.limit {
            gauge.amount = amount;
        }
        hits.push(HitResult {
            id: ResultId {
                action: *id,
                group,
                hit: hits.len(),
            },
            target,
            outcome: HitOutcome::NoNumber,
            presentation: HitPresentation {
                reaction: if before.statuses.contains(&StatusEffect::Death)
                    && !after.statuses.contains(&StatusEffect::Death)
                {
                    ActorReaction::Idle
                } else {
                    ActorReaction::KeepPose
                },
                sound: None,
                impact: None,
                shield: None,
            },
            secondary_reaction: false,
            messages: Vec::new(),
            before,
            after,
            final_death: false,
        });
    }
    if !hits.is_empty() {
        groups.push(VisualGroup {
            kind: VisualGroupKind::AfterAction,
            hits,
        });
    }
    Ok(())
}

/// Merges the present party members into the acting member.
///
/// The merge sums the present members' HP and MP (capped at 9999 and 999) and
/// averages their stats with the percentages +100 attack, +20 magic, +20
/// defense, +20 magical defense, -20 evasion, -50 magical evasion, -50
/// dexterity and 0 luck, capped at 255. The other members leave the battle.
pub(super) fn combine(
    actors: &mut Query<ActorData>,
    params: &mut ResolveParams,
    action: &Action,
    groups: &mut Vec<VisualGroup>,
    removed_party: &mut Vec<ActorId>,
) -> Result<(), ResolutionFailure> {
    let Action {
        id, source_entity, ..
    } = *action;
    let limits = &params.limits;
    let members: Vec<_> = actors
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
        .map(
            |ActorDataReadOnlyItem {
                 entity,
                 identity,
                 stats,
                 vitals,
                 ..
             }| { (entity, identity.id, stats.clone(), vitals.clone()) },
        )
        .collect();
    let count = u32::try_from(members.len()).unwrap_or(1).max(1);
    let average = |field: fn(&CombatStats) -> u16, percent: i32| {
        let sum: u32 = members
            .iter()
            .map(|(_, _, stats, _)| u32::from(field(stats)))
            .sum();
        let base = (sum / count) as i32;
        (base + base * percent / 100).clamp(0, 255) as u16
    };
    let merged = (
        average(|stats| stats.attack, 100),
        average(|stats| stats.magic, 20),
        average(|stats| stats.defense, 20),
        average(|stats| stats.magic_defense, 20),
        average(|stats| stats.evasion, -20),
        average(|stats| stats.magic_evasion, -50),
        average(|stats| stats.dexterity, -50),
        average(|stats| stats.luck, 0),
    );
    let total = |field: fn(&Vitals) -> u32, cap: u32| {
        members
            .iter()
            .map(|(_, _, _, vitals)| field(&vitals.0))
            .fold(0u32, u32::saturating_add)
            .min(cap)
    };
    let hp = total(|vitals| vitals.hp, 9999);
    let hp_max = total(|vitals| vitals.hp_max, 9999);
    let mp = total(|vitals| u32::from(vitals.mp), 999);
    let mp_max = total(|vitals| u32::from(vitals.mp_max), 999);
    for (entity, member, ..) in &members {
        let ActorDataItem {
            mut stats,
            mut relations,
            mut vitals,
            status: mut statuses,
            mut flags,
            ..
        } = actors
            .get_mut(*entity)
            .map_err(|_| ResolutionFailure::MissingActor)?;
        if *entity == source_entity {
            let before = ActorSnapshot {
                vitals: vitals.0,
                statuses: statuses.current,
                limit: limits.get(source_entity).ok().map(|gauge| gauge.amount),
            };
            (
                stats.attack,
                stats.magic,
                stats.defense,
                stats.magic_defense,
                stats.evasion,
                stats.magic_evasion,
                stats.dexterity,
                stats.luck,
            ) = merged;
            vitals.0.hp = hp;
            vitals.0.hp_max = hp_max;
            vitals.0.mp = mp as u16;
            vitals.0.mp_max = mp_max as u16;
            // The merged HP and MP show after the action; the maxima at its end.
            params.commands.entity(source_entity).insert(MaximaDue);
            let after = ActorSnapshot {
                vitals: vitals.0,
                statuses: statuses.current,
                limit: before.limit,
            };
            groups.push(self_change(id, groups.len(), member, before, after));
        } else {
            relations.excluded = true;
            statuses.current = StatusSet::default();
            *flags = ActorFlags::default();
            removed_party.push(*member);
        }
    }
    Ok(())
}

/// Transforms the acting member into `form`.
///
/// The form gives automatic control, the form's stat percentages and a raised
/// maximum HP (capped at 9999), and fills the HP. The member's Limit gauge
/// stops gaining until Death ends the form. The form byte at AI global
/// `0x2038` selects the form's automatic attacks.
pub(super) fn transform(
    actors: &mut Query<ActorData>,
    params: &mut ResolveParams,
    scene: &mut Scene,
    action: &Action,
    form: &u8,
    groups: &mut Vec<VisualGroup>,
) -> Result<(), ResolutionFailure> {
    let Action {
        id,
        queued,
        source_entity,
        ..
    } = *action;
    let ResolveParams {
        ref mut commands,
        ref mut limits,
        ref mut modifiers,
        ..
    } = *params;
    let globals = &mut scene.globals;
    let (changes, (numerator, denominator)) = FORMS
        .get(usize::from(*form))
        .ok_or(ResolutionFailure::Additional(0x03))?;
    let ActorDataItem {
        mut affinities,
        mut vitals,
        status: mut statuses,
        mut flags,
        ..
    } = actors
        .get_mut(source_entity)
        .map_err(|_| ResolutionFailure::MissingActor)?;
    let before = ActorSnapshot {
        vitals: vitals.0,
        statuses: statuses.current,
        limit: limits.get(source_entity).ok().map(|gauge| gauge.amount),
    };
    flags.ai_controlled = true;
    statuses.current.remove_all(&StatusSet::TRANSFORM_BLOCKED);
    let protection = StatusSet::TRANSFORM_BLOCKED.difference(&affinities.protection);
    affinities.protection.insert_all(&protection);
    let hp_max = vitals.0.hp_max;
    vitals.0.hp_max =
        (u64::from(hp_max) * u64::from(*numerator) / u64::from(*denominator)).min(9999) as u32;
    vitals.0.hp = vitals.0.hp_max;
    // The raised maximum HP shows after the action.
    let after = ActorSnapshot {
        vitals: vitals.0,
        statuses: statuses.current,
        limit: before.limit,
    };
    groups.push(self_change(id, groups.len(), &queued.actor, before, after));
    // The transformed form gains no Limit until Death ends the transformation.
    if let Ok(mut gauge) = limits.get_mut(source_entity) {
        gauge.blocked = true;
    }
    if let Ok(mut modifiers) = modifiers.get_mut(source_entity) {
        for (lanes, delta) in *changes {
            modifiers.add_lanes(*lanes, *delta);
        }
    }
    // The raised maximum shows at the end of the action.
    commands
        .entity(source_entity)
        .insert((Transformation { hp_max, protection }, MaximaDue));
    if let Some(globals) = globals.as_mut() {
        // AI addresses count bits: global bit address 0x2038 is global byte 0x38 / 8 = 7.
        let byte = MemoryAccess::Byte { byte: 0x38 / 8 };
        if let Err(failure) = byte.write(&mut globals.bytes, u32::from(*form)) {
            error!("Battle transformation could not publish its form: {failure:#}");
        }
    }
    Ok(())
}

/// Queues the Added Cut weapon attack on the originally selected recipients.
pub(super) fn added_cut(scene: &mut Scene, queued: &QueuedCommand) {
    let pending = &mut scene.pending;
    let targets = match &queued.command {
        BattleCommand::Magic { targets, .. }
        | BattleCommand::Summon { targets, .. }
        | BattleCommand::Item { targets, .. }
        | BattleCommand::Steal { targets }
        | BattleCommand::Sense { targets }
        | BattleCommand::Morph { targets }
        | BattleCommand::Deathblow { targets }
        | BattleCommand::Manipulate { targets }
        | BattleCommand::Mug { targets }
        | BattleCommand::EnemySkill { targets, .. }
        | BattleCommand::Coin { targets, .. }
        | BattleCommand::Throw { targets, .. }
        | BattleCommand::Slash { targets, .. } => targets.clone(),
        _ => Vec::new(),
    };
    if !targets.is_empty() {
        pending.lanes[3].push_back(QueuedWork::Command(QueuedCommand {
            actor: queued.actor,
            command: BattleCommand::Attack { targets },
            class: SchedulingClass::STATUS.clone(),
            reservation: None,
            mimed: false,
            controller: None,
            follow: false,
            quadra: None,
        }));
    }
}

/// Selects the follow-up attack of the action's additional effect.
///
/// `groups` holds the action's groups after every hit pass.
pub(super) fn follow_up(
    actors: &Query<ActorData>,
    action: &Action,
    groups: &[VisualGroup],
) -> Option<FollowUp> {
    let Action {
        invocation,
        additional,
        ..
    } = *action;
    match additional {
        // A follow-up strikes the living actors of the recipients' side that the
        // action did not select.
        Some(HitEffect::FollowUp { attack }) => {
            let party_side = actors
                .iter()
                .any(|ActorDataReadOnlyItem { identity, ai, .. }| {
                    invocation.targets.contains(&identity.id) && usize::from(&ai.slot) < 4
                });
            let mut remaining: Vec<_> = actors
                .iter()
                .filter(
                    |ActorDataReadOnlyItem {
                         identity,
                         ai,
                         relations,
                         status: statuses,
                         flags,
                         ..
                     }| {
                        (usize::from(&ai.slot) < 4) == party_side
                            && flags.targetable
                            && !statuses.current.contains(&StatusEffect::Death)
                            && !relations.excluded
                            && !invocation.targets.contains(&identity.id)
                    },
                )
                .map(|ActorDataReadOnlyItem { identity, ai, .. }| {
                    (usize::from(&ai.slot), identity.id)
                })
                .collect();
            remaining.sort_by_key(|(lane, _)| *lane);
            Some(FollowUp {
                attack: u16::from(*attack),
                targets: remaining.into_iter().map(|(_, id)| id).collect(),
                quiet: false,
                summon: false,
                replaces: false,
            })
        }
        // A pursuit strikes the action's recipients again; preparation drops the dead.
        Some(HitEffect::Pursuit { attack }) => Some(FollowUp {
            attack: u16::from(*attack),
            targets: invocation.targets.clone(),
            quiet: true,
            summon: false,
            replaces: false,
        }),
        // Odin casts Gunge Lance in place of the sword when no recipient succumbed.
        Some(HitEffect::Odin) => {
            let killed = groups.iter().flat_map(|group| &group.hits).any(|hit| {
                !hit.before.statuses.contains(&StatusEffect::Death)
                    && hit.after.statuses.contains(&StatusEffect::Death)
            });
            (!killed).then(|| FollowUp {
                attack: 0x61,
                targets: invocation.targets.clone(),
                quiet: false,
                summon: true,
                replaces: true,
            })
        }
        _ => None,
    }
}
