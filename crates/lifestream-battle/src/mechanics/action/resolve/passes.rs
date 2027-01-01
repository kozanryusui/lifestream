//! Runs the primary hit pass and the reflected passes of an action.
//!
//! Each pass holds the groups that its senders start. A sender strikes its
//! recipients in order, once per repeat; cover can move a hit to an
//! interceptor. A Reflect bounce keeps the hit's draws, commits only the bounce
//! count and adds the destination to the reflector's group of the next pass.
//! Drains of a pass follow all of its groups in sender lane order.

use super::{land, Action, ActorData, ResolveParams, Scene};
use super::{ActorDataItem, ActorDataReadOnlyItem};
use crate::{
    action::{
        additional::HitContext,
        cover::{self, CoverCandidate, CoverInput},
        direction,
        drain::Drain,
        formula::PersistentAmounts,
        hit::{self, HitActor, HitInput, HitSelection},
        presentation::{self, HurtStreams},
        result::{
            ActorReaction, ActorSnapshot, DefenseShield, HitOutcome, HitPresentation, HitResult,
            ResolutionFailure, ResultId, ResultMessage, VisualGroup, VisualGroupKind,
        },
        sense::{self, SenseTarget},
    },
    combatant::{ActorId, ActorSource},
    turn::{atb, command::BattleCommand},
};

use bevy::prelude::*;
use lifestream_formats::{EquipmentSpecialEffect, StatusEffect};
use rand::RngExt;
use std::{num::NonZeroUsize, slice};

/// Maximum hit passes of an action, including the primary pass and reflected passes.
///
/// Bounce counts and permanent-Reflect latches end every chain sooner; the bound
/// guards resolution against inconsistent status data.
const MAX_REFLECT_PASSES: usize = 64;

/// Lists a reflector's lane, entity and destination lanes and entities for the next pass.
type Reflection = (usize, Entity, Vec<(usize, Entity)>);

/// Holds the hit pass state of an action.
pub(super) struct HitState {
    /// Visual groups of the action in order.
    pub groups: Vec<VisualGroup>,
    /// Result texts that show from the start of the action's playback; see [`ActionResult::leading`].
    pub leading: Vec<ResultMessage>,
    /// Whether a Manipulate hit took control of a recipient.
    pub manipulated: bool,
    /// Party members that a removal or a merge takes out of the battle.
    pub removed_party: Vec<ActorId>,
    /// Permanent reflectors that already bounced; they bounce once per action.
    pub bounced: Vec<Entity>,
    /// Same-side bounce destinations latched per reflector entity.
    pub destinations: Vec<(Entity, Entity)>,
    /// Targetable actors on each side as lane and entity, in lane order; party lanes are zero through three.
    pub sides: [Vec<(usize, Entity)>; 2],
    /// Additional-effect inputs that earlier hits can change.
    pub additional_context: HitContext,
    /// Whether the action uses physical accuracy, which turns and back-hits recipients.
    pub physical: bool,
    /// Number of ordinary repeats; zero strikes once.
    pub repeats: u8,
    /// Whether each scan strikes a random recipient.
    pub random_pick: bool,
    /// Whether Reflect bounces the action.
    pub reflectable: bool,
    /// Acting actor's HP in points at action start, read by HP-based formulas.
    pub source_hp: u32,
}

/// Holds the actor that sends a group of hits.
struct Sender {
    /// Entity of the sender.
    entity: Entity,
    /// Lane of the sender; party lanes are zero through three.
    lane: usize,
    /// Number of recipients of the group.
    recipients: NonZeroUsize,
}

/// Collects the hits of a visual group.
pub(super) struct GroupHits {
    /// Index of the group in the action's groups.
    pub group: usize,
    /// Hits of the group in order.
    pub hits: Vec<HitResult>,
    /// Sense records of the group's recipients.
    pub senses: Vec<SenseTarget>,
    /// HP and MP that the group returns to its sender.
    pub drain: Drain,
}

/// Runs the hit passes from the primary recipients `targets` until no reflection remains.
///
/// Returns [`ResolutionFailure::Reflect`] when reflections continue past
/// [`MAX_REFLECT_PASSES`] passes.
pub(super) fn run(
    actors: &mut Query<ActorData>,
    params: &mut ResolveParams,
    scene: &mut Scene,
    action: &Action,
    state: &mut HitState,
    targets: Vec<(ActorId, Entity, HurtStreams)>,
) -> Result<(), ResolutionFailure> {
    let Action { id, invocation, .. } = *action;
    let mut pass = vec![(action.source_entity, action.queued.actor, targets)];
    for _ in 0..MAX_REFLECT_PASSES {
        if pass.is_empty() {
            break;
        }
        let mut reflections: Vec<Reflection> = Vec::new();
        let mut drains = Vec::new();
        for (sender, sender_actor, targets) in std::mem::take(&mut pass) {
            let recipients =
                NonZeroUsize::new(targets.len()).ok_or(ResolutionFailure::MissingActor)?;
            let sender_lane = actors
                .get(sender)
                .map(|ActorDataReadOnlyItem { ai, .. }| usize::from(&ai.slot))
                .map_err(|_| ResolutionFailure::MissingActor)?;
            let mut group = GroupHits {
                group: state.groups.len(),
                hits: Vec::new(),
                senses: Vec::new(),
                drain: Drain::default(),
            };
            let source = Sender {
                entity: sender,
                lane: sender_lane,
                recipients,
            };
            for _ in 0..state.repeats.max(1) {
                // Each ordinary repeat draws immediately before its hit's accuracy and amount draws.
                let selected = if state.random_pick {
                    let ordinal =
                        usize::from(scene.random.rng.random::<u8>()) * targets.len() / 256;
                    targets
                        .get(ordinal)
                        .map(slice::from_ref)
                        .ok_or(ResolutionFailure::MissingActor)?
                } else {
                    targets.as_slice()
                };
                for target in selected.iter().cloned() {
                    strike(
                        actors,
                        params,
                        scene,
                        action,
                        state,
                        &source,
                        &mut group,
                        &mut reflections,
                        target,
                    )?;
                }
            }
            let GroupHits {
                group,
                hits,
                senses,
                drain,
            } = group;
            // Sense messages share a duration derived from every recipient. The
            // original queues them before the action's visual, so they show while
            // it plays instead of after it.
            state.leading.extend(
                sense::messages(&senses, params.rules.unrestricted_sense)
                    .into_iter()
                    .flatten(),
            );
            state.groups.push(VisualGroup {
                kind: if group == 0 {
                    VisualGroupKind::Primary
                } else {
                    VisualGroupKind::Reflected {
                        source: sender_actor,
                    }
                },
                hits,
            });
            drains.push((sender_lane, sender, sender_actor, drain));
        }
        // Transfers of a pass follow all of its groups, in sender lane order.
        drains.sort_by_key(|(lane, ..)| *lane);
        for (_, sender, sender_actor, drain) in drains {
            let ActorDataItem {
                mut vitals,
                status: mut statuses,
                flags,
                ..
            } = actors
                .get_mut(sender)
                .map_err(|_| ResolutionFailure::MissingActor)?;
            let mut source = ActorSnapshot {
                vitals: vitals.0,
                statuses: statuses.current,
                limit: params.limits.get(sender).ok().map(|gauge| gauge.amount),
            };
            drain.finish(
                id,
                &sender_actor,
                &invocation.definition,
                &flags,
                &mut source,
                &mut state.groups,
            );
            vitals.0 = source.vitals;
            statuses.current = source.statuses;
        }
        reflections.sort_by_key(|(lane, ..)| *lane);
        for (_, reflector, mut destinations) in reflections {
            destinations.sort_by_key(|(lane, _)| *lane);
            let ActorDataReadOnlyItem {
                identity: reflector_identity,
                ..
            } = actors
                .get(reflector)
                .map_err(|_| ResolutionFailure::MissingActor)?;
            let reflector_actor = reflector_identity.id;
            let mut targets = Vec::new();
            for (_, destination) in destinations {
                let ActorDataReadOnlyItem {
                    identity,
                    hurt,
                    scratch,
                    ..
                } = actors
                    .get(destination)
                    .map_err(|_| ResolutionFailure::MissingActor)?;
                let hurt = presentation::prepare(
                    &identity.source,
                    &invocation.definition,
                    (hurt, scratch),
                )?;
                targets.push((identity.id, destination, hurt));
            }
            pass.push((reflector, reflector_actor, targets));
        }
    }
    if !pass.is_empty() {
        return Err(ResolutionFailure::Reflect);
    }
    Ok(())
}

/// Strikes a recipient with a hit of the sender's group.
///
/// Cover can move the hit to an interceptor. A reflected hit adds its
/// destination to `reflections`; any other hit lands through [`land::land`].
fn strike(
    actors: &mut Query<ActorData>,
    params: &mut ResolveParams,
    scene: &mut Scene,
    action: &Action,
    state: &mut HitState,
    sender: &Sender,
    group: &mut GroupHits,
    reflections: &mut Vec<Reflection>,
    (target, entity, ordinary_hurt): (ActorId, Entity, HurtStreams),
) -> Result<(), ResolutionFailure> {
    let Action {
        id,
        queued,
        invocation,
        additional,
        source_entity,
    } = *action;
    let Sender {
        entity: sender_entity,
        lane: sender_lane,
        recipients,
    } = *sender;
    let HitState {
        physical,
        random_pick,
        reflectable,
        source_hp,
        ref mut additional_context,
        ref mut bounced,
        ref mut destinations,
        ref sides,
        ..
    } = *state;
    let ResolveParams {
        ref chances,
        ref limits,
        ref modifiers,
        ref party,
        ref memory,
        ref controllers,
        ..
    } = *params;
    let Scene {
        ref mut random,
        timer,
        ref targeting,
        ..
    } = *scene;
    let GroupHits {
        group: group_index,
        ref mut hits,
        ..
    } = *group;
    let interceptor = {
        let ActorDataReadOnlyItem {
            identity,
            relations,
            ..
        } = actors
            .get(entity)
            .map_err(|_| ResolutionFailure::MissingActor)?;
        let candidates = actors
            .iter()
            .filter_map(
                |ActorDataReadOnlyItem {
                     entity,
                     identity,
                     ai,
                     relations,
                     status: statuses,
                     flags,
                     ..
                 }| {
                    let chance = chances.get(entity).ok()?;
                    Some(CoverCandidate {
                        lane: usize::from(&ai.slot),
                        entity,
                        actor: &identity.id,
                        group: &relations.group,
                        statuses: &statuses.current,
                        percent: chance.percent,
                        unavailable: relations.excluded
                            || !flags.targetable
                            || limits.get(entity).is_ok_and(|gauge| gauge.blocked),
                    })
                },
            )
            .collect();
        cover::select(
            &CoverInput {
                definition: &invocation.definition,
                source: &queued.actor,
                target: &target,
                group: &relations.group,
                recipients: recipients.get(),
                scene_attack: matches!(queued.command, BattleCommand::SceneAttack { .. }),
                party: matches!(identity.source, ActorSource::Party { .. }),
            },
            candidates,
            &mut random.rng,
        )
        .map(|(entity, actor)| (entity, *actor))
    };
    let protected = interceptor.as_ref().map(|_| target);
    let (entity, target, ordinary_hurt) = if let Some((entity, target)) = interceptor {
        let ActorDataReadOnlyItem {
            identity,
            hurt,
            scratch,
            ..
        } = actors
            .get(entity)
            .map_err(|_| ResolutionFailure::MissingActor)?;
        (
            entity,
            target,
            presentation::prepare(&identity.source, &invocation.definition, (hurt, scratch))?,
        )
    } else {
        (entity, target, ordinary_hurt)
    };
    // Earlier hits can kill party members before this hit's weapon multiplier runs.
    additional_context.dead_party = actors
        .iter()
        .filter(
            |ActorDataReadOnlyItem {
                 identity,
                 status: statuses,
                 ..
             }| {
                matches!(identity.source, ActorSource::Party { .. })
                    && statuses.current.contains(&StatusEffect::Death)
            },
        )
        .count() as u8;
    let ActorDataReadOnlyItem {
        relations, flags, ..
    } = actors
        .get(entity)
        .map_err(|_| ResolutionFailure::MissingActor)?;
    let target_group = relations.group;
    let target_flags = flags.clone();
    let ActorDataItem {
        identity: source_identity,
        ai: source_ai,
        stats: source_stats,
        relations,
        vitals,
        status: statuses,
        mut flags,
        ..
    } = actors
        .get_mut(source_entity)
        .map_err(|_| ResolutionFailure::MissingActor)?;
    let directional = if physical {
        Some(direction::prepare(
            &mut flags,
            &relations.group,
            &target_flags,
            &target_group,
        ))
    } else {
        None
    };
    let acting_enemy = matches!(source_identity.source, ActorSource::Enemy { .. });
    let source_stats = modifiers
        .get(source_entity)
        .map_err(|_| ResolutionFailure::MissingActor)?
        .effective(&source_stats);
    let mut source_vitals = vitals.0;
    source_vitals.hp = source_hp;
    let source_statuses = statuses.current;
    let source_flags = flags.clone();
    let source_lane = usize::from(&source_ai.slot);
    let source_limit = limits.get(source_entity).ok().map(|gauge| gauge.amount);
    additional_context.limit_factor = limits.get(source_entity).ok().map_or(0, |gauge| {
        u16::from(gauge.amount) * (gauge.level.index() as u16 + 1)
    });
    let ActorDataItem {
        identity,
        ai,
        stats,
        affinities,
        relations,
        properties,
        vitals,
        status: mut statuses,
        flags,
        ..
    } = actors
        .get_mut(entity)
        .map_err(|_| ResolutionFailure::MissingActor)?;
    let before = ActorSnapshot {
        vitals: vitals.0,
        statuses: statuses.current,
        limit: limits.get(entity).ok().map(|gauge| gauge.amount),
    };
    let recipient_party = party.get(entity).ok().map(|member| &member.initial);
    let target_stats = modifiers
        .get(entity)
        .map_err(|_| ResolutionFailure::MissingActor)?
        .effective(&stats);
    let application = hit::calculate(
        &HitInput {
            definition: &invocation.definition,
            power: invocation.power,
            thrown: invocation.thrown,
            bonus: invocation.support.bonus,
            additional: additional.as_ref(),
            additional_context,
            persistent: PersistentAmounts {
                escapes: memory.memory.battle_escape_count(),
                elapsed_seconds: memory.memory.savemap().total_seconds_played,
                recipient_kills: recipient_party.map_or(0, |member| member.kill_count),
                // Each equipment array has eight positions, so the count fits the16-slot contract.
                recipient_materia: recipient_party.map_or(0, |member| {
                    member
                        .materia_weapon
                        .iter()
                        .chain(&member.materia_armor)
                        .filter(|slot| slot.is_some())
                        .count() as u8
                }),
            },
            source: HitActor {
                limit: source_limit,
                stats: &source_stats,
                vitals: &source_vitals,
                statuses: &source_statuses,
                flags: &source_flags,
                lane: source_lane,
            },
            target: HitActor {
                limit: before.limit,
                stats: &target_stats,
                vitals: &vitals.0,
                statuses: &statuses.current,
                flags: &flags,
                lane: usize::from(&ai.slot),
            },
            selection: HitSelection {
                recipients: if random_pick {
                    NonZeroUsize::MIN
                } else {
                    recipients
                },
                // Every cast of a Quadra Magic, the first included, is a group repeat.
                repeat: queued.quadra.is_some(),
                critical_bonus: invocation.critical_bonus,
                back_hit: directional
                    .as_ref()
                    .is_some_and(|direction| direction.back_hit),
                covered: protected.is_some(),
                back_multiplier: properties.back_multiplier,
                excluded: relations.excluded,
                item: matches!(queued.command, BattleCommand::Item { .. }),
                // Manipulate needs an uncontrolled, unprotected enemy whose ATB can
                // advance and a party actor that controls no enemy yet.
                control: matches!(queued.command, BattleCommand::Manipulate { .. })
                    && controllers.iter().all(|(controller, link)| {
                        controller != source_entity && link.target != identity.id
                    })
                    && atb::increment(
                        timer,
                        usize::from(&ai.slot),
                        &stats,
                        &statuses.settled,
                        targeting.as_ref().map_or(0, |policy| policy.captivity_mode),
                    ) != 0
                    && !affinities.protection.contains(&StatusEffect::Manipulate),
                control_boosted: party.get(source_entity).is_ok_and(|member| {
                    member
                        .initial
                        .effects
                        .special_effects
                        .contains(&EquipmentSpecialEffect::ManipulationRateIncrease)
                }),
            },
        },
        &affinities,
        &mut random.rng,
    )?;
    // A reflected hit keeps its draws but commits only the Reflect bounce count.
    if reflectable
        && before.statuses.contains(&StatusEffect::Reflect)
        && !bounced.contains(&entity)
        && !matches!(application.outcome, HitOutcome::Miss)
    {
        let lane = usize::from(&ai.slot);
        let destination = if (sender_lane < 4) != (lane < 4) {
            Some(sender_entity)
        } else if let Some((_, destination)) = destinations
            .iter()
            .find(|(reflector, _)| *reflector == entity)
        {
            Some(*destination)
        } else {
            let side = &sides[usize::from(lane < 4)];
            if side.is_empty() {
                None
            } else {
                // The game selects `random_byte % count` among targetable lanes.
                let ordinal = usize::from(random.rng.random::<u8>()) % side.len();
                let destination = side.get(ordinal).map(|(_, entity)| *entity);
                if let Some(destination) = destination {
                    destinations.push((entity, destination));
                }
                destination
            }
        };
        let mut after = before.clone();
        if affinities.protection.contains(&StatusEffect::Reflect) {
            bounced.push(entity);
        } else if statuses.reflections == 0 {
            after.statuses.remove(&StatusEffect::Reflect);
        } else {
            statuses.reflections -= 1;
        }
        statuses.current = after.statuses;
        if let Some(destination) = destination {
            let index = match reflections
                .iter()
                .position(|(_, reflector, _)| *reflector == entity)
            {
                Some(index) => index,
                None => {
                    reflections.push((lane, entity, Vec::new()));
                    reflections.len() - 1
                }
            };
            let destination_lane = sides
                .iter()
                .flatten()
                .find(|(_, candidate)| *candidate == destination)
                .map_or(sender_lane, |(lane, _)| *lane);
            if let Some((_, _, targets)) = reflections.get_mut(index) {
                if !targets.iter().any(|(_, entity)| *entity == destination) {
                    targets.push((destination_lane, destination));
                }
            }
        }
        let reaction = if matches!(identity.source, ActorSource::Party { .. }) {
            ActorReaction::Stream { selector: 0x0a }
        } else if invocation.definition.damage.power == 0 {
            ActorReaction::KeepPose
        } else {
            ActorReaction::Stream { selector: 0x02 }
        };
        hits.push(HitResult {
            id: ResultId {
                action: *id,
                group: group_index,
                hit: hits.len(),
            },
            target,
            outcome: HitOutcome::Reflected,
            presentation: HitPresentation {
                reaction,
                sound: invocation.definition.presentation.sounds[0],
                impact: None,
                shield: Some(DefenseShield::Reflect),
            },
            secondary_reaction: false,
            messages: Vec::new(),
            before,
            after,
            final_death: false,
        });
        return Ok(());
    }
    land::land(
        params,
        scene,
        action,
        state,
        group,
        land::Landing {
            target,
            entity,
            ordinary_hurt,
            protected,
            application,
            before,
            directional,
            acting_enemy,
            source_stats,
            target_stats,
            identity,
            ai,
            affinities,
            relations,
            vitals,
            statuses,
            flags,
        },
    )
}
