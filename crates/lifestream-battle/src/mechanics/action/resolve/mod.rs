//! Executes prepared actions and publishes their ordered result snapshots.
//!
//! The fixed pass reads live actor state for each hit, commits status/resources,
//! and retains results on the scene root. Reflected hits start later passes whose
//! groups the reflecting recipients send. Command ownership then waits for playback
//! completion. Unsupported mechanics fail before actor state or hit randomness changes.
//!
//! # Phases
//!
//! | Module | Phase |
//! | --- | --- |
//! | this module | Mime record, preparation failures, target setup and the action result |
//! | `passes` | Hit passes: cover, hit calculation, Reflect bounces, drains and reflected passes |
//! | `land` | Consequences of a hit that lands on its recipient |
//! | `party` | Party-wide completion changes, Combine, Transform, Added Cut and follow-ups |
//! | `reactions` | Kill credit, reaction requests and party materia triggers |

mod land;
mod party;
mod passes;
mod reactions;

use self::passes::HitState;
use super::{
    additional::{HitContext, HitEffect},
    death,
    lucky::{self, LuckyQueued, LuckySevens},
    manipulate::Manipulation,
    mime::MimicHistory,
    presentation,
    reaction::ReactionQueue,
    result::{
        ActionId, ActionResult, ActorReaction, ActorSnapshot, FailurePresentation, HitOutcome,
        HitPresentation, HitResult, ResolutionFailure, ResolvedAction, ResolvedActions, ResultId,
        ResultMessage, VisualGroup, VisualGroupKind,
    },
    target::{TargetRelations, TargetingPolicy},
    ActionInvocation, PreparationFailure,
};
use crate::{
    actor::{appearance::ModelAppearance, placement::FormationArrangement, pose::HurtAction},
    ai::{globals::AiGlobals, runtime::AiFault, status::ScriptScratch},
    checks::{CommandRules, ExtraDrops},
    combatant::{
        affinities::Affinities,
        cover::CoverChance,
        enemy::EnemyMember,
        limit::LimitGauge,
        modifiers::StatModifiers,
        party::PartyMember,
        state::{ActorFlags, AiActor, CombatStats, LiveVitals, TargetProperties},
        status::StatusState,
        support::{EnemySkills, SupportTriggers},
        ActorId, ActorIdentity, ActorSource,
    },
    inventory::BattleInventory,
    outcome::{reward::EnemyRewards, state::EndFlags},
    random::BattleRandom,
    turn::{
        clock::{TimerHolds, TimerPolicy},
        command::{
            ActiveCommand, BattleCommand, CommandPhase, PendingCommands, QueuedCommand, QueuedWork,
            Slash,
        },
    },
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;

use bevy::{
    ecs::{query::QueryData, system::SystemParam},
    prelude::*,
};
use lifestream_formats::battle::action::{
    Accuracy, Formula, Modifier, StatusDefinition, TargetDefinition, TargetScope, TargetSelection,
};
use lifestream_formats::StatusEffect;
use log::{debug, error};
use std::collections::BTreeMap;
use std::mem::replace;

/// Lists the actor components that resolution reads and changes.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct ActorData {
    /// Actor entity.
    pub(crate) entity: Entity,
    /// Actor identity and formation source.
    pub(crate) identity: &'static ActorIdentity,
    /// Checked AI lane.
    pub(crate) ai: &'static AiActor,
    /// Combat statistics.
    pub(crate) stats: &'static mut CombatStats,
    /// Element and status affinities.
    pub(crate) affinities: &'static mut Affinities,
    /// Relations that targeting and result eligibility read.
    pub(crate) relations: &'static mut TargetRelations,
    /// Formation selection metadata and directional damage strength.
    pub(crate) properties: &'static TargetProperties,
    /// Current HP and MP.
    pub(crate) vitals: &'static mut LiveVitals,
    /// Status effects.
    pub(crate) status: &'static mut StatusState,
    /// Script-visible combat flags.
    pub(crate) flags: &'static mut ActorFlags,
    /// Default hurt response.
    pub(crate) hurt: &'static HurtAction,
    /// Script scratch values; absent when the actor has none.
    pub(crate) scratch: Option<&'static ScriptScratch>,
}

/// Lists the scene root components that resolution reads and changes.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct SceneData {
    /// Item stock and reservations.
    pub(crate) inventory: &'static mut BattleInventory,
    /// Selected command mechanics until resolution and presentation release them.
    pub(crate) command: &'static mut ActiveCommand,
    /// Playback work of the resolved actions.
    pub(crate) resolved: &'static mut ResolvedActions,
    /// Gameplay random stream.
    pub(crate) random: &'static mut BattleRandom,
    /// Reaction requests in action and AI-lane order.
    pub(crate) reactions: &'static mut ReactionQueue,
    /// Timer holds.
    pub(crate) holds: &'static TimerHolds,
    /// Formation arrangement.
    pub(crate) arrangement: &'static FormationArrangement,
    /// Commands that Mime repeats.
    pub(crate) mimic: &'static mut MimicHistory,
    /// Timer rate policy.
    pub(crate) timer_policy: &'static TimerPolicy,
    /// Accepted commands until priority selection.
    pub(crate) pending: &'static mut PendingCommands,
    /// Script-visible globals; absent when the battle has none.
    pub(crate) globals: Option<&'static mut AiGlobals>,
    /// Captivity rule and formation masks for recipient eligibility; absent when the battle has none.
    pub(crate) targeting: Option<&'static mut TargetingPolicy>,
    /// Lucky Sevens announcement state.
    pub(crate) lucky: &'static mut LuckySevens,
}

/// Supplies the resources and the actor-side components of action resolution.
#[derive(SystemParam)]
pub(crate) struct ResolveParams<'w, 's> {
    /// Determines Sense eligibility and how Enemy Skills are learned.
    rules: Res<'w, CommandRules>,
    /// Identifies enemy attacks that add a reward on first contact with the party.
    drops: Res<'w, ExtraDrops>,
    /// Inserts manipulation links and transformation records.
    commands: Commands<'w, 's>,
    /// Supplies gil, escape counts and play time; steals change the gil.
    memory: ResMut<'w, GameMemory>,
    /// Supplies item definitions for additional effects, Limit gains and triggers.
    catalog: Option<Res<'w, ItemCatalog>>,
    /// Supplies party members' equipment and records.
    party: Query<'w, 's, &'static PartyMember>,
    /// Supplies cover chances of possible interceptors.
    chances: Query<'w, 's, &'static CoverChance>,
    /// Supplies and changes Limit gauges.
    limits: Query<'w, 's, &'static mut LimitGauge>,
    /// Supplies and changes stat modifiers.
    modifiers: Query<'w, 's, &'static mut StatModifiers>,
    /// Supplies and changes enemy rewards and stolen goods.
    rewards: Query<'w, 's, &'static mut EnemyRewards>,
    /// Supplies enemy identities for letters and Sense.
    enemies: Query<'w, 's, &'static EnemyMember>,
    /// Changes disappearance modes of killed enemies.
    appearances: Query<'w, 's, &'static mut ModelAppearance>,
    /// Supplies current manipulation links.
    controllers: Query<'w, 's, (Entity, &'static Manipulation)>,
    /// Supplies and changes party materia triggers.
    triggers: Query<'w, 's, &'static mut SupportTriggers>,
    /// Records learned Enemy Skills.
    learnable: Query<'w, 's, &'static mut EnemySkills>,
    /// Supplies the party members whose Lucky attack waits in the command lanes.
    lucky: Query<'w, 's, (), With<LuckyQueued>>,
}

/// Holds the scene root components that the resolution phases read and change.
struct Scene<'a> {
    /// Battle item stock.
    inventory: Mut<'a, BattleInventory>,
    /// Battle random stream.
    random: Mut<'a, BattleRandom>,
    /// Formation layout of the battle.
    arrangement: &'a FormationArrangement,
    /// ATB timer policy.
    timer: &'a TimerPolicy,
    /// Queued command lanes.
    pending: Mut<'a, PendingCommands>,
    /// AI global memory, absent before AI initialization.
    globals: Option<Mut<'a, AiGlobals>>,
    /// Targeting policy, absent before scene construction finishes.
    targeting: Option<Mut<'a, TargetingPolicy>>,
}

/// Holds the action values that every resolution phase reads.
struct Action<'a> {
    /// Identity of the resolved action.
    id: &'a ActionId,
    /// Command that started the action.
    queued: &'a QueuedCommand,
    /// Prepared definition, recipients and supports.
    invocation: &'a ActionInvocation,
    /// Additional effect of the definition, checked before any hit commits.
    additional: &'a Option<HitEffect>,
    /// Entity of the acting actor.
    source_entity: Entity,
}

/// Checks definition mechanics before any ordered hit commits actor changes.
fn check_definition(invocation: &ActionInvocation) -> Result<Option<HitEffect>, ResolutionFailure> {
    let definition = &invocation.definition;
    let additional = HitEffect::load(definition)?;

    if definition.damage.power != 0
        && !matches!(
            definition.damage.calculation.formula,
            Formula::NoNumber
                | Formula::Physical
                | Formula::Throw
                | Formula::Magical
                | Formula::Recovery
                | Formula::Item
                | Formula::CurrentResource
                | Formula::MaximumResource
                | Formula::DeathOrRestoration
                | Formula::DefenseScaled
                | Formula::DividedPower
                | Formula::ActingHp
                | Formula::MissingHp
                | Formula::HpMinusOne
                | Formula::PlayTime
                | Formula::Escapes
                | Formula::KillCount
                | Formula::MateriaCount
                | Formula::Dice
                | Formula::Empty { .. }
                | Formula::Absent { .. }
        )
    {
        return Err(ResolutionFailure::Formula(
            definition.damage.calculation.formula,
        ));
    }
    Ok(additional)
}

/// Resolves selected work in [`FixedUpdate`] after definition/target preparation.
///
/// A retained [`AiFault`] holds the command before further mechanics commit.
pub(crate) fn resolve(
    mut scenes: Query<SceneData, Without<AiFault>>,
    mut actors: Query<ActorData>,
    mut params: ResolveParams,
) {
    let Ok(SceneDataItem {
        inventory,
        command: mut active,
        resolved: mut results,
        random,
        mut reactions,
        holds,
        arrangement,
        mimic: mut history,
        timer_policy: timer,
        pending,
        globals,
        targeting,
        mut lucky,
    }) = scenes.single_mut()
    else {
        return;
    };
    if holds.paused {
        return;
    }
    let Some(execution) = &mut active.current else {
        return;
    };
    if !matches!(execution.phase, CommandPhase::Prepared(_)) {
        return;
    }
    let Some(next_sequence) = results.next_sequence.checked_add(1) else {
        error!("Battle action identity domain exhausted");
        return;
    };
    let id = ActionId {
        sequence: results.next_sequence,
    };
    results.next_sequence = next_sequence;
    let CommandPhase::Prepared(prepared) =
        replace(&mut execution.phase, CommandPhase::Resolved(id))
    else {
        return;
    };
    // Party actions resolve into Mime's record, including failed ones; class 3 work is excluded.
    let party_source = actors.iter().any(|ActorDataReadOnlyItem { identity, .. }| {
        identity.id == execution.queued.actor
            && matches!(identity.source, ActorSource::Party { .. })
    });
    if party_source && usize::from(&execution.queued.class) != 3 {
        let record = match &execution.queued.command {
            BattleCommand::Slash { slash, targets, .. } => Some(BattleCommand::Slash {
                slash: *slash,
                targets: targets.clone(),
                pass: 0,
            }),
            command @ (BattleCommand::Attack { .. }
            | BattleCommand::Magic { .. }
            | BattleCommand::Summon { .. }
            | BattleCommand::Item { .. }
            | BattleCommand::Steal { .. }
            | BattleCommand::Sense { .. }
            | BattleCommand::Morph { .. }
            | BattleCommand::Deathblow { .. }
            | BattleCommand::Coin { .. }
            | BattleCommand::Throw { .. }
            | BattleCommand::Manipulate { .. }
            | BattleCommand::Mug { .. }
            | BattleCommand::EnemySkill { .. }
            | BattleCommand::Limit { .. }
            | BattleCommand::Slots { .. }) => Some(command.clone()),
            // The reel results persist, so a mimed reel Limit strikes with them again.
            BattleCommand::Reels { strikes, pass: 0 } => Some(BattleCommand::Reels {
                strikes: strikes.clone(),
                pass: 0,
            }),
            _ => None,
        };
        if let Some(record) = record {
            // A double command's second action joins its first; any other action starts a record.
            if !execution.queued.follow {
                history.last.clear();
            }
            history.last.push(record);
        }
    }
    let mut scene = Scene {
        inventory,
        random,
        arrangement,
        timer,
        pending,
        globals,
        targeting,
    };
    let queued = &execution.queued;
    // A 2x-Cut or 4x-Cut computes every pass before the first one shows, so
    // later passes reuse the prepared invocation.
    let passes = match &queued.command {
        BattleCommand::Slash { slash, pass: 0, .. } => slash.passes(),
        _ => 1,
    };
    let repeat = (passes > 1)
        .then(|| prepared.as_ref().ok().cloned())
        .flatten();
    // Later Quadra Magic casts of a spell choose among the recipients of this cast.
    let recipients = prepared
        .as_ref()
        .ok()
        .filter(|_| queued.quadra.is_some_and(|remaining| remaining > 0))
        .map(|invocation| invocation.targets.clone());
    let outcome = execute(&mut actors, &mut params, &mut scene, &id, queued, prepared);
    // A replacing follow-up drops this action before presentation and reactions.
    if let Some(follow_up) = outcome
        .as_ref()
        .ok()
        .and_then(|result| result.follow_up.as_ref())
        .filter(|follow_up| follow_up.replaces)
    {
        execution.queued.command = BattleCommand::FollowUp {
            attack: follow_up.attack,
            targets: follow_up.targets.clone(),
            summon: follow_up.summon,
        };
        execution.phase = CommandPhase::Selected;
        return;
    }
    // Quadra Magic ends early when no recipient is left for the next cast: none
    // of the selected actors for a spell, nobody on the struck side for a Summon.
    if let Some(recipients) = recipients {
        let summon = matches!(queued.command, BattleCommand::Summon { .. });
        let struck = outcome
            .as_ref()
            .ok()
            .and_then(|result| result.groups.iter().flat_map(|group| &group.hits).next())
            .and_then(|hit| {
                actors
                    .iter()
                    .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == hit.target)
                    .map(|ActorDataReadOnlyItem { ai, .. }| usize::from(&ai.slot) >= 4)
            });
        let living = actors.iter().any(
            |ActorDataReadOnlyItem {
                 identity,
                 ai,
                 status: statuses,
                 flags,
                 ..
             }| {
                let next = if summon {
                    struck == Some(usize::from(&ai.slot) >= 4)
                } else {
                    recipients.contains(&identity.id)
                };
                next && flags.targetable && !statuses.current.contains(&StatusEffect::Death)
            },
        );
        if !living {
            execution.queued.quadra = if queued.quadra_repeat() {
                Some(0)
            } else {
                None
            };
        }
    }
    let queued = &execution.queued;
    let mut outcomes = vec![(id, outcome)];
    if let Some(mut invocation) = repeat {
        for _ in 1..passes {
            let Some((_, Ok(previous))) = outcomes.last() else {
                break;
            };
            // 2x-Cut aims its second pass at the first pass's recipient. 4x-Cut
            // keeps the recipients, so a pass can strike an enemy that an
            // earlier pass killed.
            if matches!(
                queued.command,
                BattleCommand::Slash {
                    slash: Slash::Double,
                    ..
                }
            ) {
                if let Some(target) = previous.groups.first().and_then(|group| group.hits.first()) {
                    invocation.targets = vec![target.target];
                }
            }
            let Some(next_sequence) = results.next_sequence.checked_add(1) else {
                error!("Battle action identity domain exhausted");
                break;
            };
            let pass_id = ActionId {
                sequence: results.next_sequence,
            };
            results.next_sequence = next_sequence;
            let outcome = execute(
                &mut actors,
                &mut params,
                &mut scene,
                &pass_id,
                queued,
                Ok(invocation.clone()),
            );
            outcomes.push((pass_id, outcome));
        }
    }
    for (pass_id, outcome) in &outcomes {
        match outcome {
            Ok(result) => {
                debug!(
                    target: "battle_timeline",
                    "action {} resolved: actor {} class {} {:?}",
                    pass_id.sequence,
                    queued.actor.value,
                    usize::from(&queued.class),
                    queued.command
                );
                for hit in result.groups.iter().flat_map(|group| &group.hits) {
                    debug!(
                        target: "battle_timeline",
                        "action {} hit {}.{}: target {} {:?}, HP {} -> {}, MP {} -> {}",
                        pass_id.sequence,
                        hit.id.group,
                        hit.id.hit,
                        hit.target.value,
                        hit.outcome,
                        hit.before.vitals.hp,
                        hit.after.vitals.hp,
                        hit.before.vitals.mp,
                        hit.after.vitals.mp
                    );
                }
            }
            Err(failure) => debug!(
                target: "battle_timeline",
                "action {} failed: actor {} {:?}: {failure}",
                pass_id.sequence,
                queued.actor.value,
                queued.command
            ),
        }
    }
    // The last hit against each recipient that is dead after it starts the
    // disappearance, across every pass that resolved here; earlier hits only
    // react and show their numbers.
    let mut last: BTreeMap<ActorId, &mut HitResult> = BTreeMap::new();
    for hit in outcomes
        .iter_mut()
        .filter_map(|(_, outcome)| outcome.as_mut().ok())
        .flat_map(|result| result.groups.iter_mut().flat_map(|group| &mut group.hits))
    {
        if hit.after.statuses.contains(&StatusEffect::Death) {
            last.insert(hit.target, hit);
        }
    }
    for hit in last.into_values() {
        hit.final_death = true;
    }
    // A reel strike keeps the model of an enemy that a later strike hits again
    // until that strike. A later Quadra Magic cast excludes dead recipients, so
    // its killing cast presents the death.
    if let (BattleCommand::Reels { strikes, pass }, Some((_, Ok(result)))) =
        (&queued.command, outcomes.first_mut())
    {
        let later: Vec<ActorId> = strikes
            .iter()
            .skip(pass + 1)
            .flat_map(|strike| strike.targets.iter().cloned())
            .collect();
        for hit in result.groups.iter_mut().flat_map(|group| &mut group.hits) {
            if later.contains(&hit.target) {
                hit.final_death = false;
            }
        }
    }
    // Every pass reacts under the first pass's identity, so the death entries
    // run once after the last pass and before the first pass shows.
    let count = outcomes.len();
    for (index, (_, outcome)) in outcomes.iter().enumerate() {
        let Ok(result) = outcome else {
            continue;
        };
        let more_passes = if count > 1 {
            index + 1 < count
        } else {
            queued.continues(result)
        };
        reactions::dispatch(
            &mut actors,
            &mut params,
            &mut scene,
            &mut reactions,
            &id,
            queued,
            result,
            more_passes,
        );
    }
    // Every action ends by checking the party for Lucky 7s, after its reactions.
    let lucky_attacks = lucky::queue(
        actors.iter().filter_map(
            |ActorDataReadOnlyItem {
                 entity,
                 identity,
                 ai,
                 vitals,
                 ..
             }| {
                matches!(identity.source, ActorSource::Party { .. }).then(|| {
                    (
                        usize::from(&ai.slot),
                        &identity.id,
                        entity,
                        vitals.0.hp,
                        params.lucky.contains(entity),
                    )
                })
            },
        ),
        &mut lucky,
    );
    for (entity, command) in lucky_attacks {
        params.commands.entity(entity).insert(LuckyQueued);
        scene.pending.lanes[1].push_back(QueuedWork::Command(command));
    }
    for (pass_id, mut outcome) in outcomes {
        if let Ok(result) = &mut outcome {
            // Resolution has applied every removal of the action, so the flags are final here.
            let recipients: Vec<_> = result
                .groups
                .iter()
                .flat_map(|group| &group.hits)
                .map(|hit| hit.target)
                .collect();
            result.removed = actors
                .iter()
                .filter(
                    |ActorDataReadOnlyItem {
                         identity,
                         relations,
                         ..
                     }| {
                        relations.excluded && recipients.contains(&identity.id)
                    },
                )
                .map(|ActorDataReadOnlyItem { identity, .. }| identity.id)
                .collect();
        }
        results.pending.push_back(ResolvedAction {
            id: pass_id,
            actor: queued.actor,
            outcome,
        });
    }
}

/// Resolves the prepared action into its ordered result groups.
///
/// An error keeps the changes of earlier hits; the caller records the failure.
fn execute(
    actors: &mut Query<ActorData>,
    params: &mut ResolveParams,
    scene: &mut Scene,
    id: &ActionId,
    queued: &QueuedCommand,
    prepared: Result<ActionInvocation, PreparationFailure>,
) -> Result<ActionResult, ResolutionFailure> {
    let mut invocation = match prepared {
        Ok(invocation) => invocation,
        Err(PreparationFailure::RowChange) => {
            return change_row(actors, params, scene.arrangement, id, queued)
        }
        Err(failure) => return failed(actors, params, id, queued, failure),
    };
    let additional = check_definition(&invocation)?;
    // A Quadra Magic cast skips recipients that an earlier cast of the command killed.
    if queued.quadra.is_some() {
        invocation.targets.retain(|target| {
            actors.iter().any(
                |ActorDataReadOnlyItem {
                     identity,
                     status: statuses,
                     ..
                 }| {
                    identity.id == *target && !statuses.current.contains(&StatusEffect::Death)
                },
            )
        });
    }
    if invocation.targets.is_empty() {
        return Err(ResolutionFailure::MissingActor);
    }
    // A captivity record selects the battle-wide captivity mode as it loads.
    if let (StatusDefinition::Captivity { mode, .. }, Some(targeting)) =
        (&invocation.definition.statuses, scene.targeting.as_mut())
    {
        targeting.captivity_mode = *mode;
    }
    // Party members that a removal takes out of the battle.
    let removed_party = Vec::new();
    // A follow-up whose recipients all died plays on the actor alone and changes nothing.
    if let BattleCommand::FollowUp { targets, .. } = &queued.command {
        let actor = &queued.actor;
        if !targets.contains(actor) && invocation.targets.iter().all(|id| id == actor) {
            let ActorDataReadOnlyItem {
                entity,
                identity,
                vitals,
                status: statuses,
                ..
            } = actors
                .iter()
                .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == *actor)
                .ok_or(ResolutionFailure::MissingActor)?;
            let snapshot = ActorSnapshot {
                vitals: vitals.0,
                statuses: statuses.current,
                limit: params.limits.get(entity).ok().map(|gauge| gauge.amount),
            };
            return Ok(ActionResult {
                definition: invocation.definition,
                label: invocation.label,
                dice: invocation.dice,
                groups: vec![VisualGroup {
                    kind: VisualGroupKind::Primary,
                    hits: vec![idle_hit(id, &identity.id, snapshot, None)],
                }],
                leading: Vec::new(),
                failure: None,
                ranged: false,
                follow_up: None,
                removed: Vec::new(),
            });
        }
    }
    let source_entity = actors
        .iter()
        .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == queued.actor)
        .map(|ActorDataReadOnlyItem { entity, .. }| entity)
        .ok_or(ResolutionFailure::MissingActor)?;
    // Hits read the actor's HP from before the action, so a heal on the actor
    // earlier in the target order does not raise the amount for later targets.
    let source_hp = actors
        .get(source_entity)
        .map_err(|_| ResolutionFailure::MissingActor)?
        .vitals
        .0
        .hp;
    let mut additional_context = match &additional {
        Some(effect) => effect.context(
            params.party.get(source_entity).ok(),
            params.catalog.as_deref(),
        )?,
        None => HitContext::default(),
    };
    let mut enemy_levels = 0u32;
    let mut enemy_count = 0u32;
    for ActorDataReadOnlyItem {
        identity, stats, ..
    } in actors.iter()
    {
        if matches!(identity.source, ActorSource::Enemy { .. })
            && invocation.targets.contains(&identity.id)
        {
            // The accepted roster contains at most six enemy actors with byte-sized levels.
            enemy_levels += u32::from(stats.level);
            enemy_count += 1;
        }
    }
    additional_context.enemy_level = enemy_levels
        .checked_div(enemy_count)
        .map_or(0, |level| level as u8);
    let mut targets = Vec::new();
    for target in &invocation.targets {
        let ActorDataReadOnlyItem {
            entity,
            identity,
            hurt,
            scratch,
            ..
        } = actors
            .iter()
            .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == *target)
            .ok_or(ResolutionFailure::MissingActor)?;
        let hurt =
            presentation::prepare(&identity.source, &invocation.definition, (hurt, scratch))?;
        targets.push((*target, entity, hurt));
    }
    let physical = matches!(
        invocation.definition.damage.calculation.accuracy,
        Accuracy::Physical | Accuracy::PhysicalWithoutCritical
    );
    let repeats = match &additional {
        Some(HitEffect::Repeat { count }) => *count,
        _ => 0,
    };
    let summon = matches!(
        queued.command,
        BattleCommand::Summon { .. }
            | BattleCommand::SceneAttack {
                attack: 0x38..=0x47,
                ..
            }
    );
    // Repeats and random targeting strike a random recipient per scan; Summon visits every recipient.
    // Quadra Magic casts also strike a random recipient of the selected group, except for
    // spells that can only target a whole group, such as Ultima, which hit the group each time.
    let group_only = matches!(&invocation.definition.targets,
        TargetDefinition::Selection(selection)
            if matches!(selection.scope, TargetScope::Group) && !selection.toggle_scope);
    let random_pick = (repeats != 0
        || (queued.quadra.is_some() && !group_only)
        || matches!(
            &invocation.definition.targets,
            TargetDefinition::Selection(TargetSelection { random: true, .. })
                | TargetDefinition::AllLiving { random: true }
        ))
        && !summon;
    let reflectable = invocation
        .definition
        .damage
        .modifiers
        .contains(&Modifier::Reflectable);
    // Targetable actors on each side, in lane order; party lanes are zero through three.
    let mut sides: [Vec<(usize, Entity)>; 2] = [Vec::new(), Vec::new()];
    for ActorDataReadOnlyItem {
        entity, ai, flags, ..
    } in actors.iter()
    {
        let lane = usize::from(&ai.slot);
        if flags.targetable {
            sides[usize::from(lane >= 4)].push((lane, entity));
        }
    }
    for side in &mut sides {
        side.sort_by_key(|(lane, _)| *lane);
    }
    let action = Action {
        id,
        queued,
        invocation: &invocation,
        additional: &additional,
        source_entity,
    };
    let mut state = HitState {
        groups: Vec::new(),
        leading: Vec::new(),
        manipulated: false,
        removed_party,
        bounced: Vec::new(),
        destinations: Vec::new(),
        sides,
        additional_context,
        physical,
        repeats,
        random_pick,
        reflectable,
        source_hp,
    };
    passes::run(actors, params, scene, &action, &mut state, targets)?;
    let HitState {
        mut groups,
        leading,
        manipulated,
        mut removed_party,
        ..
    } = state;
    // A Manipulate that controls no recipient announces its failure once.
    if matches!(queued.command, BattleCommand::Manipulate { .. }) && !manipulated {
        if let Some(hit) = groups
            .first_mut()
            .and_then(|group: &mut VisualGroup| group.hits.last_mut())
        {
            hit.messages.push(ResultMessage {
                entry: 0x59,
                parameters: Vec::new(),
                duration: None,
                delay: 0,
                sound: false,
            });
        }
    }
    if let Some(effect @ (HitEffect::ReviveParty | HitEffect::FillPartyLimit)) = &additional {
        party::restore(actors, params, &action, effect, &mut groups)?;
    }
    // A removed party member's queued commands are cancelled.
    for lane in &mut scene.pending.lanes {
        lane.retain(|work| {
            !matches!(work, QueuedWork::Command(command) if removed_party.contains(&command.actor))
        });
    }
    if let Some(HitEffect::Combine) = &additional {
        party::combine(actors, params, &action, &mut groups, &mut removed_party)?;
    }
    if let Some(HitEffect::Transform { form }) = &additional {
        party::transform(actors, params, scene, &action, form, &mut groups)?;
    }
    if let (Some(HitEffect::Escape), Some(globals)) = (&additional, scene.globals.as_mut()) {
        // The removal end flag records the escape; the outcome check samples
        // it after the action.
        let escaped = EndFlags::read_globals(globals).and_then(|mut flags| {
            flags.removal = true;
            flags.write_globals(globals)
        });
        if let Err(failure) = escaped {
            error!("Battle escape could not set its end flag: {failure:#}");
        }
    }
    if invocation.support.added_cut {
        party::added_cut(scene, queued);
    }
    let follow_up = party::follow_up(actors, &action, &groups);
    Ok(ActionResult {
        definition: invocation.definition,
        label: invocation.label,
        dice: invocation.dice,
        groups,
        leading,
        failure: None,
        ranged: invocation.ranged,
        follow_up,
        removed: Vec::new(),
    })
}

/// Builds the result of a failed preparation.
///
/// Party casting failures, party commands without eligible recipients and party
/// actions out of reach play a failure stream and announce their reason, if any; other failures end resolution
/// with [`ResolutionFailure::Preparation`].
fn failed(
    actors: &Query<ActorData>,
    params: &ResolveParams,
    id: &ActionId,
    queued: &QueuedCommand,
    failure: PreparationFailure,
) -> Result<ActionResult, ResolutionFailure> {
    let message = match &failure {
        // A command left without recipients, such as after the last enemy dies while
        // its death script still runs, plays the failure stream without a message.
        PreparationFailure::Silence | PreparationFailure::Frog | PreparationFailure::NoTargets => {
            None
        }
        PreparationFailure::OutOfReach => Some(0x77),
        PreparationFailure::InsufficientMp { .. } => Some(0x5b),
        PreparationFailure::SummonExhausted => Some(0x79),
        PreparationFailure::Inescapable => Some(0x36),
        PreparationFailure::ReelsSpent | PreparationFailure::Restoring => None,
        PreparationFailure::NoPartner => Some(0x50),
        _ => return Err(ResolutionFailure::Preparation(failure)),
    };
    let ActorDataReadOnlyItem {
        entity,
        identity,
        ai,
        vitals,
        status: statuses,
        ..
    } = actors
        .iter()
        .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == queued.actor)
        .ok_or(ResolutionFailure::MissingActor)?;
    let snapshot = ActorSnapshot {
        vitals: vitals.0,
        statuses: statuses.current,
        limit: params.limits.get(entity).ok().map(|gauge| gauge.amount),
    };
    if !matches!(identity.source, ActorSource::Party { .. }) {
        // A failed enemy action plays nothing; only missing MP names the enemy in text 0x5c.
        let message = match &failure {
            PreparationFailure::InsufficientMp { .. } => {
                let lane = usize::from(&ai.slot) as u16;
                Some(ResultMessage {
                    entry: 0x5c,
                    parameters: vec![
                        u32::from(lane),
                        u32::from(land::enemy_letter(&params.enemies, entity)),
                    ],
                    duration: None,
                    delay: 0,
                    sound: false,
                })
            }
            PreparationFailure::Silence
            | PreparationFailure::Frog
            | PreparationFailure::NoTargets => None,
            _ => return Err(ResolutionFailure::Preparation(failure)),
        };
        let mut hit = idle_hit(id, &identity.id, snapshot, None);
        hit.messages.extend(message);
        return Ok(ActionResult {
            definition: death::definition(),
            label: None,
            dice: Vec::new(),
            groups: vec![VisualGroup {
                kind: VisualGroupKind::AfterAction,
                hits: vec![hit],
            }],
            leading: Vec::new(),
            failure: Some(FailurePresentation::Silent),
            ranged: false,
            follow_up: None,
            removed: Vec::new(),
        });
    }
    Ok(ActionResult {
        definition: death::definition(),
        label: None,
        dice: Vec::new(),
        groups: vec![VisualGroup {
            kind: VisualGroupKind::AfterAction,
            hits: vec![idle_hit(id, &identity.id, snapshot, message)],
        }],
        leading: Vec::new(),
        failure: Some(FailurePresentation::Stream(match &queued.command {
            BattleCommand::Magic { .. } => 0x38,
            BattleCommand::Summon { .. } => 0x36,
            BattleCommand::EnemySkill { .. } => 0x37,
            BattleCommand::Limit { .. } | BattleCommand::Slots { .. } => 0x35,
            // Tifa's reel command closes with stream 0x47; Frog blocks it as a Limit.
            BattleCommand::Reels { .. } if matches!(failure, PreparationFailure::Frog) => 0x35,
            BattleCommand::Reels { .. } => 0x47,
            // A transformed member's stream 3 returns it to its own model.
            BattleCommand::RestoreModel => 3,
            _ => 3,
        })),
        ranged: false,
        follow_up: None,
        removed: Vec::new(),
    })
}

/// Switches the acting party member between the front and back row.
///
/// Toggles [`ActorFlags::back_row`] and plays stream 4 into the back row or stream 3
/// into the front row, with an unchanged self result after the stream. Layouts
/// that keep rows end resolution with [`ResolutionFailure::Preparation`]; the
/// menu does not submit the command there.
fn change_row(
    actors: &mut Query<ActorData>,
    params: &ResolveParams,
    arrangement: &FormationArrangement,
    id: &ActionId,
    queued: &QueuedCommand,
) -> Result<ActionResult, ResolutionFailure> {
    let ActorDataItem {
        entity,
        identity,
        vitals,
        status: statuses,
        mut flags,
        ..
    } = actors
        .iter_mut()
        .find(|ActorDataItem { identity, .. }| identity.id == queued.actor)
        .ok_or(ResolutionFailure::MissingActor)?;
    if !matches!(identity.source, ActorSource::Party { .. })
        || !arrangement.layout.allows_row_change()
    {
        return Err(ResolutionFailure::Preparation(
            PreparationFailure::RowChange,
        ));
    }
    let stream = if flags.back_row { 3 } else { 4 };
    flags.back_row = !flags.back_row;
    let snapshot = ActorSnapshot {
        vitals: vitals.0,
        statuses: statuses.current,
        limit: params.limits.get(entity).ok().map(|gauge| gauge.amount),
    };
    Ok(ActionResult {
        definition: death::definition(),
        label: None,
        dice: Vec::new(),
        groups: vec![VisualGroup {
            kind: VisualGroupKind::AfterAction,
            hits: vec![idle_hit(id, &identity.id, snapshot, None)],
        }],
        leading: Vec::new(),
        failure: Some(FailurePresentation::Stream(stream)),
        ranged: false,
        follow_up: None,
        removed: Vec::new(),
    })
}

/// Builds an after-action group that shows a member's changed values without a number.
///
/// `group` is the group's index in the action's groups.
fn self_change(
    action: &ActionId,
    group: usize,
    target: &ActorId,
    before: ActorSnapshot,
    after: ActorSnapshot,
) -> VisualGroup {
    VisualGroup {
        kind: VisualGroupKind::AfterAction,
        hits: vec![HitResult {
            id: ResultId {
                action: *action,
                group,
                hit: 0,
            },
            target: *target,
            outcome: HitOutcome::NoNumber,
            presentation: HitPresentation {
                reaction: ActorReaction::KeepPose,
                sound: None,
                impact: None,
                shield: None,
            },
            secondary_reaction: false,
            messages: Vec::new(),
            before,
            after,
            final_death: false,
        }],
    }
}

/// Builds a self result that shows no number and changes no state.
///
/// `message` names the battle text entry that the result announces, if any.
fn idle_hit(
    action: &ActionId,
    target: &ActorId,
    snapshot: ActorSnapshot,
    message: Option<usize>,
) -> HitResult {
    HitResult {
        id: ResultId {
            action: *action,
            group: 0,
            hit: 0,
        },
        target: *target,
        outcome: HitOutcome::NoNumber,
        presentation: HitPresentation {
            reaction: ActorReaction::KeepPose,
            sound: None,
            impact: None,
            shield: None,
        },
        secondary_reaction: false,
        messages: message
            .map(|entry| ResultMessage {
                entry,
                parameters: Vec::new(),
                duration: None,
                delay: 0,
                sound: false,
            })
            .into_iter()
            .collect(),
        before: snapshot.clone(),
        after: snapshot,
        final_death: false,
    }
}
