//! Accepts player command intents on the battle logic clock.
//!
//! Acceptance checks roster ownership, readiness, queue capacity and item use.
//! Successful admission transfers readiness and item ownership to the queue;
//! rejected intents preserve combat values and available stock.

use super::{
    atb::{AtbGauge, AtbState},
    clock::TimerHolds,
    command::{
        BattleCommand, CommandIntents, LimitReel, PendingCommands, QueuedCommand, QueuedWork,
        SchedulingClass, PENDING_CAPACITY,
    },
    ready::ReadyActors,
};
use crate::{
    action::manipulate::Manipulation,
    actor::placement::FormationArrangement,
    ai::catalog::SceneActions,
    combatant::{
        enemy::EnemyMember,
        limit::LimitGauge,
        party::PartyMember,
        state::{ActorFlags, ControlOwner},
        status::StatusState,
        support::{EnemySkills, SpellSupport},
        ActorId, ActorIdentity,
    },
    inventory::BattleInventory,
    presentation::resources::DisplayedActor,
};
use lifestream_app::resource::ItemCatalog;

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::action::{TargetDefinition, TargetScope};
use lifestream_formats::{MateriaAbility, StatusEffect};
use lifestream_state::catalog::is_magic_spell;
use log::warn;
use std::collections::VecDeque;

/// Consumes intents in [`FixedUpdate`] after ATB and before command selection.
///
/// Explicit pause and phase holds retain intents without changing readiness or
/// stock. The battle lock does not retain them: the menu refuses recipient
/// confirmation while it is set, so an intent confirmed before the lock enters
/// the queue as usual.
pub(crate) fn accept(
    mut scenes: Query<(
        &mut CommandIntents,
        &mut PendingCommands,
        &mut ReadyActors,
        &mut BattleInventory,
        &TimerHolds,
        &FormationArrangement,
    )>,
    mut actors: Query<(
        &ActorIdentity,
        &ControlOwner,
        &StatusState,
        &mut ActorFlags,
        &mut AtbState,
        &DisplayedActor,
        Option<&PartyMember>,
        Option<&SpellSupport>,
        Option<&EnemySkills>,
        Option<&LimitGauge>,
        Option<&Manipulation>,
        Option<&EnemyMember>,
    )>,
    catalog: Res<ItemCatalog>,
    scene: Query<&SceneActions>,
) {
    let Ok((mut intents, mut pending, mut ready, mut inventory, holds, arrangement)) =
        scenes.single_mut()
    else {
        return;
    };
    if holds.paused || holds.phase.any() {
        return;
    }
    // Actors whose intent was rejected; a following double-command intent is rejected too.
    let mut rejected: Vec<ActorId> = Vec::new();
    while let Some(intent) = intents.queue.pop_front() {
        let outcome = (|| -> Result<()> {
            ensure!(
                !(intent.follow && rejected.contains(&intent.actor)),
                "the first command of the double command was rejected"
            );
            ensure!(
                !matches!(
                    intent.command,
                    BattleCommand::AiTurn
                        | BattleCommand::DeathResponse
                        | BattleCommand::PoisonTick
                        | BattleCommand::DeathSentence
                        | BattleCommand::SelfEffect { .. }
                        | BattleCommand::ActorScripts { .. }
                ),
                "player intents cannot select automatic battle work"
            );
            // A manipulator's turn selects one of the controlled enemy's Manipulate attacks.
            let link = actors
                .iter()
                .find(|(identity, ..)| identity.id == intent.actor)
                .and_then(|(.., link, _)| link.cloned());
            if let BattleCommand::SceneAttack { attack, .. } = &intent.command {
                let link = link
                    .as_ref()
                    .context("only a manipulator selects enemy attacks")?;
                let group = actors
                    .iter()
                    .find(|(identity, ..)| identity.id == link.target)
                    .and_then(|(.., member)| member)
                    .context("manipulated enemy is absent")?
                    .group;
                ensure!(
                    scene
                        .single()
                        .ok()
                        .and_then(|actions| actions.turn_policies.get(usize::from(group)))
                        .is_some_and(|policy| policy.manipulated.contains(attack)),
                    "attack is not available through Manipulate"
                );
            } else {
                ensure!(link.is_none(), "a manipulator selects enemy attacks only");
            }
            ensure!(
                !matches!(intent.command, BattleCommand::Change)
                    || arrangement.layout.allows_row_change(),
                "this battle layout keeps the party rows"
            );
            if let BattleCommand::Attack { targets }
            | BattleCommand::Steal { targets }
            | BattleCommand::Sense { targets }
            | BattleCommand::Morph { targets }
            | BattleCommand::Deathblow { targets }
            | BattleCommand::Coin { targets, .. }
            | BattleCommand::Throw { targets, .. }
            | BattleCommand::Manipulate { targets }
            | BattleCommand::Slash { targets, .. }
            | BattleCommand::Mug { targets }
            | BattleCommand::Magic { targets, .. }
            | BattleCommand::Summon { targets, .. }
            | BattleCommand::EnemySkill { targets, .. }
            | BattleCommand::Limit { targets, .. }
            | BattleCommand::Item { targets, .. }
            | BattleCommand::SceneAttack { targets, .. } = &intent.command
            {
                ensure!(!targets.is_empty(), "command has no selected recipients");
                ensure!(
                    targets
                        .iter()
                        .all(|target| actors.iter().any(|(identity, ..)| identity.id == *target)),
                    "selected recipient is absent"
                );
            }
            let (
                _,
                control,
                statuses,
                mut flags,
                mut gauge,
                displayed,
                member,
                support,
                skills,
                limit,
                ..,
            ) = actors
                .iter_mut()
                .find(|(identity, ..)| identity.id == intent.actor)
                .context("selecting actor is absent")?;
            ensure!(
                matches!(control, ControlOwner::Player),
                "actor is AI controlled"
            );
            // A following intent uses the readiness its first intent consumed.
            ensure!(
                intent.follow
                    || (ready.player.contains(&intent.actor) && gauge.gauge == AtbGauge::Ready),
                "actor is not awaiting player selection"
            );
            ensure!(
                !statuses.settled.contains(&StatusEffect::Death),
                "actor is dead"
            );
            ensure!(
                !statuses.settled.contains(&StatusEffect::Confusion)
                    && !statuses.settled.contains(&StatusEffect::Berserk),
                "actor is under forced status control"
            );
            ensure!(
                pending.lanes.iter().map(VecDeque::len).sum::<usize>() + pending.deferred.len()
                    < PENDING_CAPACITY,
                "pending command capacity is exhausted"
            );
            if let BattleCommand::Magic { ability, scope, .. } = &intent.command {
                ensure!(
                    is_magic_spell(ability),
                    "Magic identity is outside the spell table"
                );
                let learned = member
                    .and_then(|member| {
                        member
                            .initial
                            .abilities
                            .iter()
                            .find(|entry| entry.id == MateriaAbility::Magic(*ability))
                    })
                    .context("actor has not learned this Magic ability")?;
                let definition = catalog
                    .kernel_action(u16::from(ability.raw()))
                    .context("Magic definition is absent")?;
                if matches!(scope, TargetScope::Group)
                    && matches!(&definition.targets,
                    TargetDefinition::Selection(selection) if selection.toggle_scope)
                {
                    ensure!(
                        support
                            .and_then(|support| support
                                .spells
                                .iter()
                                .find(|spell| spell.ability == *ability))
                            .is_some_and(|spell| spell.all > 0 || spell.quadra > 0),
                        "selected spell has no All or Quadra Magic uses remaining"
                    );
                }
                // Selection admits what the list shows; execution checks live MP and status.
                ensure!(
                    displayed.settled.castable(
                        &statuses.settled,
                        learned.mp_cost,
                        u16::from(ability.raw())
                    ),
                    "the Magic list shows this spell as disabled"
                );
            }
            if let BattleCommand::Limit { attack, .. } = &intent.command {
                let limit = limit.context("actor has no Limit gauge")?;
                // The menu offers the Limit at a full displayed gauge; the
                // final duel fills only the displayed gauge.
                ensure!(limit.displayed == u8::MAX, "the Limit gauge is not full");
                let member = member.context("only party members use Limit commands")?;
                ensure!(
                    catalog
                        .learned_limit_attacks(&member.initial, &limit.level)
                        .any(|(_, learned)| learned.id == *attack),
                    "actor has not learned this Limit at its selected level"
                );
            }
            if let BattleCommand::Slots {
                attack,
                symbols,
                summon,
            } = &intent.command
            {
                let limit = limit.context("actor has no Limit gauge")?;
                // The menu offers the Limit at a full displayed gauge; the
                // final duel fills only the displayed gauge.
                ensure!(limit.displayed == u8::MAX, "the Limit gauge is not full");
                let member = member.context("only party members use Limit commands")?;
                ensure!(
                    catalog
                        .learned_limit_attacks(&member.initial, &limit.level)
                        .any(|(_, learned)| learned.id == *attack),
                    "actor has not learned this Limit at its selected level"
                );
                ensure!(
                    symbols.iter().all(|symbol| *symbol < 6) && summon.is_none(),
                    "slot symbols lie outside 0 through 5"
                );
            }
            if let BattleCommand::Reels { strikes, pass } = &intent.command {
                let limit = limit.context("actor has no Limit gauge")?;
                // The menu offers the Limit at a full displayed gauge; the
                // final duel fills only the displayed gauge.
                ensure!(limit.displayed == u8::MAX, "the Limit gauge is not full");
                let member = member.context("only party members use Limit commands")?;
                ensure!(
                    *pass == 0 && strikes.len() <= 7,
                    "reel commands start with at most seven strikes"
                );
                let reels = LimitReel::list(&catalog, &member.initial, &limit.level);
                ensure!(
                    strikes.len() <= reels.len()
                        && strikes.iter().all(|strike| reels
                            .iter()
                            .any(|reel| reel.attack == Some(strike.attack))),
                    "a reel strike is not a learned reel at the selected level"
                );
            }
            if let BattleCommand::EnemySkill { skill, .. } = &intent.command {
                ensure!(
                    *skill < 24 && skills.is_some_and(|skills| skills.listed & (1 << skill) != 0),
                    "actor has not learned this Enemy Skill"
                );
                let definition = catalog
                    .kernel_action(0x48 + u16::from(*skill))
                    .context("Enemy Skill definition is absent")?;
                ensure!(
                    displayed.settled.castable(
                        &statuses.settled,
                        definition.mp_cost,
                        0x48 + u16::from(*skill)
                    ),
                    "the Enemy Skill list shows this skill as disabled"
                );
            }
            if let BattleCommand::Summon { summon, .. } = &intent.command {
                let learned = member
                    .and_then(|member| {
                        member
                            .initial
                            .abilities
                            .iter()
                            .find(|entry| entry.id == MateriaAbility::Summon(*summon))
                    })
                    .context("actor has not learned this summon")?;
                ensure!(
                    support
                        .and_then(|support| support
                            .summons
                            .iter()
                            .find(|uses| uses.summon == *summon))
                        .is_some_and(|uses| uses.remaining > 0),
                    "selected summon has no uses remaining"
                );
                ensure!(
                    displayed.settled.castable(
                        &statuses.settled,
                        learned.mp_cost,
                        0x38 + u16::from(summon.raw())
                    ),
                    "the Summon list shows this summon as disabled"
                );
            }
            let reservation = match &intent.command {
                BattleCommand::Item { item, taken, .. } => {
                    ensure!(
                        catalog
                            .item(item)
                            .is_some_and(|definition| definition.usable_battle),
                        "kernel disallows this item in battle"
                    );
                    Some(if *taken {
                        BattleInventory::taken(item)
                    } else {
                        inventory
                            .reserve(item)
                            .map_err(|failure| anyhow!("cannot reserve item: {failure:?}"))?
                    })
                }
                BattleCommand::Throw { item, .. } => {
                    // Weapons start at 0x80; their index selects the Throw effect.
                    ensure!(
                        item.raw() >= 0x80
                            && catalog
                                .item(item)
                                .is_some_and(|definition| definition.throwable),
                        "kernel disallows throwing this item"
                    );
                    Some(
                        inventory
                            .reserve(item)
                            .map_err(|failure| anyhow!("cannot reserve item: {failure:?}"))?,
                    )
                }
                _ => None,
            };
            // Defend becomes effective at admission, before selected work starts.
            flags.defending = matches!(intent.command, BattleCommand::Defend);
            gauge.gauge = AtbGauge::Committed;
            ready.player.retain(|actor| *actor != intent.actor);
            // The controlled enemy performs a manipulator's attack.
            let (actor, controller) = match link {
                Some(link) => (link.target, Some(intent.actor)),
                None => (intent.actor, None),
            };
            // Limit commands run in class 5, ahead of ordinary player commands.
            let class = if matches!(
                intent.command,
                BattleCommand::Limit { .. }
                    | BattleCommand::Reels { .. }
                    | BattleCommand::Slots { .. }
            ) {
                SchedulingClass::LIMIT.clone()
            } else {
                SchedulingClass::ORDINARY.clone()
            };
            let lane = pending
                .lanes
                .get_mut(usize::from(&class))
                .context("Limit scheduling lane is absent")?;
            lane.push_back(QueuedWork::Command(QueuedCommand {
                actor,
                command: intent.command,
                class,
                reservation,
                mimed: false,
                controller,
                follow: intent.follow,
                quadra: None,
            }));
            Ok(())
        })();
        if let Err(error) = outcome {
            rejected.push(intent.actor);
            warn!(
                "Battle command rejected for actor {}: {error:#}",
                intent.actor.value
            );
        }
    }
}
