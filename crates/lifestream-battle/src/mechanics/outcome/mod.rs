//! Owns the boundary between combat and battle result preparation.
//!
//! The fixed controller waits for required action work, settles pending ordinary
//! commands and invokes end scripts once. It retains the result on the scene;
//! reward presentation and source restoration own subsequent state changes.

pub(crate) mod growth;
pub(crate) mod persist;
pub(crate) mod presentation;
pub(crate) mod reward;
pub(crate) mod state;

use self::{
    reward::{RewardProgress, RewardScope},
    state::BattleOutcome,
};
use crate::checks::BattleWon;
use crate::state::BattleSession;
use crate::{
    action::reaction::ReactionQueue,
    ai::spawn::AiFormation,
    ai::{end, output::AiOutputs, runtime::AiFault},
    chain,
    combatant::{enemy::EnemyMember, party::PartyMember},
    menu,
    message::ActiveMessage,
    mode::BattleMode,
    party_switch::{self, PartySwitch, PartySwitchBattle, SwitchAccepted},
    presentation::action::{ActivePlayback, PlaybackFault},
    square::{self, SquareRound},
    turn::{
        clock::TimerHolds,
        command::{ActiveCommand, PendingCommands},
        finish,
    },
    wave::{self, WaveTransition},
};

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_state::BattleResult;
use log::{error, warn};

/// Installs combat ending state in [`Last`] after party, enemy and turn construction.
///
/// Model previews and scenes without party or enemy actors omit outcome handling.
pub(crate) fn spawn(
    mut commands: Commands,
    roots: Query<Entity, (With<PendingCommands>, Without<BattleOutcome>)>,
    party: Query<(), With<PartyMember>>,
    enemies: Query<(), With<EnemyMember>>,
) {
    if party.is_empty() || enemies.is_empty() {
        return;
    }
    for root in &roots {
        commands
            .entity(root)
            .insert((BattleOutcome::default(), RewardProgress::default()));
    }
}

/// Advances ending in [`FixedUpdate`] before timers and after required playback completion.
///
/// Pause and faults retain progress. End scripts latch before invocation, so later
/// ticks cannot repeat their side effects. Priority-zero outputs execute while
/// ordinary selection is held. Cosmetic action children retain their own clocks.
pub(crate) fn advance(world: &mut World) {
    let mut roots = world.query_filtered::<Entity, (
        With<BattleOutcome>,
        Without<AiFault>,
        Without<PlaybackFault>,
        Without<WaveTransition>,
        Without<SquareRound>,
        Without<PartySwitch>,
    )>();
    let Ok(root) = roots.single(world) else {
        return;
    };
    // Each action boundary of an undecided battle samples the end condition, so
    // only class-0 work runs once the last enemy or party member falls.
    let boundary = world
        .get::<TimerHolds>(root)
        .is_some_and(|holds| !holds.paused)
        && world
            .get::<ActiveCommand>(root)
            .is_some_and(|active| active.current.is_none())
        && world.get::<ActivePlayback>(root).is_none()
        && world
            .get::<BattleOutcome>(root)
            .is_some_and(|outcome| matches!(outcome, BattleOutcome::Combat));
    if boundary {
        let decided = match state::candidate(world, root) {
            Ok(candidate) => candidate.is_some(),
            Err(failure) => {
                error!("Battle end sampling failed: {failure:#}");
                false
            }
        };
        if let Some(mut holds) = world.get_mut::<TimerHolds>(root) {
            if holds.decided != decided {
                holds.decided = decided;
            }
        }
    }
    if world
        .get::<TimerHolds>(root)
        .is_some_and(|holds| holds.paused)
        || world
            .get::<ActiveCommand>(root)
            .is_some_and(|active| active.current.is_some())
        || world.get::<ActivePlayback>(root).is_some()
        // Shown and queued texts keep playing over the ending; only script work holds it.
        || world
            .get::<ActiveMessage>(root)
            .is_some_and(|active| active.selected.is_some() || active.waiting.is_some())
        || world
            .get::<ReactionQueue>(root)
            .is_some_and(|reactions| !reactions.pending.is_empty())
        || world
            .get::<AiOutputs>(root)
            .is_some_and(|outputs| !outputs.pending.is_empty())
        || world
            .get::<PendingCommands>(root)
            .and_then(|pending| pending.lanes.first())
            .is_some_and(|lane| !lane.is_empty())
    {
        return;
    }
    let outcome = (|| -> Result<()> {
        let state = world
            .get::<BattleOutcome>(root)
            .context("battle outcome state is absent")?;
        match state {
            BattleOutcome::Combat => {
                // An accepted party switch ends the battle with the current end
                // flags. Otherwise a lost enemy lane opens the switch prompt before
                // the end condition is sampled.
                let flags = match world.entity_mut(root).take::<SwitchAccepted>() {
                    Some(accepted) => {
                        world.insert_resource(PartySwitchBattle);
                        accepted.flags
                    }
                    None => {
                        if party_switch::check(world, root)? {
                            return Ok(());
                        }
                        let Some(flags) = state::candidate(world, root)? else {
                            return Ok(());
                        };
                        flags
                    }
                };
                // A Battle Square victory continues with a handicap draw; an ordinary
                // victory over a formation with a follower continues with the follower.
                if world
                    .get::<BattleMode>(root)
                    .is_some_and(|mode| mode.square().is_some())
                {
                    if square::start(world, root, &flags)? {
                        return Ok(());
                    }
                } else if wave::start(world, root, &flags)? {
                    return Ok(());
                }
                *world
                    .get_mut::<BattleOutcome>(root)
                    .context("battle outcome state disappeared")? = BattleOutcome::Ending { flags };
                world
                    .get_mut::<TimerHolds>(root)
                    .context("battle timer holds are absent")?
                    .phase
                    .ending = true;
                finish::settle(world, root)?;
                menu::close(world, root);
                end::run(world, root)?;
            }
            BattleOutcome::Ending { flags } => {
                let flags = *flags;
                chain::save(world);
                let normalized = state::normalize(world, root, flags)?;
                if let BattleOutcome::Ready {
                    result,
                    rewards,
                    removal,
                } = &normalized
                {
                    persist::apply(world, root, result, *rewards)?;
                    report_victory(world, root, result);
                    let victory = matches!(result, BattleResult::Victory);
                    // Battles without rewards still show the extra drops of a
                    // victory, such as randomizer checks, with nothing else.
                    let scope = match rewards {
                        true => RewardScope::All,
                        false => RewardScope::ExtraDrops,
                    };
                    let proposal = reward::assemble(world, root, scope, victory)?;
                    let extra_only = !*rewards && !proposal.drops.is_empty();
                    world
                        .entity_mut(root)
                        .insert(RewardProgress::Prepared(proposal));
                    if extra_only {
                        // The result screen reads the growth of every party
                        // member; without rewards nobody grows.
                        growth::apply(world, root, 0, 0)?;
                    }
                    if *rewards {
                        let (experience, ap) = match world.get::<RewardProgress>(root) {
                            Some(RewardProgress::Prepared(proposal)) => {
                                (proposal.experience, proposal.ap)
                            }
                            _ => bail!("battle reward proposal disappeared before growth"),
                        };
                        growth::apply(world, root, experience, ap)?;
                    }
                    presentation::start(world, root, result, *removal)?;
                }
                *world
                    .get_mut::<BattleOutcome>(root)
                    .context("battle outcome state disappeared")? = normalized;
            }
            BattleOutcome::Ready { .. } | BattleOutcome::Fault { .. } => {}
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        let description = format!("{error:#}");
        warn!("Battle ending stopped: {description}");
        if let Some(mut state) = world.get_mut::<BattleOutcome>(root) {
            *state = BattleOutcome::Fault { description };
        }
        if let Some(mut holds) = world.get_mut::<TimerHolds>(root) {
            holds.phase.ending = true;
        }
    }
}

/// Writes [`BattleWon`] for a victory of a game battle.
///
/// Development battles without a session report nothing.
fn report_victory(world: &mut World, root: Entity, result: &BattleResult) {
    if !matches!(result, BattleResult::Victory) {
        return;
    }
    let formation = world
        .get::<AiFormation>(root)
        .map(|formation| formation.id.value);
    let source = world
        .get_resource::<BattleSession>()
        .map(|session| session.source.clone());
    if let (Some(formation), Some(source)) = (formation, source) {
        world.write_message(BattleWon { formation, source });
    }
}
