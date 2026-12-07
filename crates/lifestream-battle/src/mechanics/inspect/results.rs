//! Checks ordered action results and prints their authoritative snapshots.
//!
//! Command inspection borrows results from the scene outbox and active playback
//! after fixed execution. Checks cover occurrence identities, resource bounds and
//! amount application. Reports preserve the results' current owner.

use crate::{
    action::result::{ActorReaction, HitOutcome, ResolvedActions, ResourceKind},
    presentation::action::ActionPlayback,
    turn::command::{ActiveCommand, CommandPhase},
};

use anyhow::{ensure, Result};
use lifestream_formats::battle::action::Formula;

/// Checks retained result identities and resource changes after fixed action resolution.
pub(super) fn report(
    results: &ResolvedActions,
    active: &ActiveCommand,
    playback: Option<&ActionPlayback>,
) -> Result<()> {
    if let Some(CommandPhase::Resolved(id)) =
        active.current.as_ref().map(|execution| &execution.phase)
    {
        ensure!(
            results.pending.iter().any(|action| action.id == *id)
                || playback.is_some_and(|playback| playback.resolved.id == *id),
            "active result identity is absent from playback and the outbox"
        );
    }
    if let Some(playback) = playback {
        println!(
            "playback source {:?}: stream={} family={:?} effect={:?} camera={:?}",
            playback.source,
            playback.plan.stream,
            playback.plan.family,
            playback.plan.effect,
            playback.plan.camera
        );
    }
    for action in results
        .pending
        .iter()
        .chain(playback.map(|playback| &playback.resolved))
    {
        println!(
            "result action {}: actor={}",
            action.id.sequence, action.actor.value
        );
        let result = match &action.outcome {
            Ok(result) => result,
            Err(error) => {
                println!("result failure: {error}");
                continue;
            }
        };
        println!("result definition: {:?}", result.definition);
        if !result.dice.is_empty() {
            ensure!(
                matches!(result.definition.damage.calculation.formula, Formula::Dice),
                "Dice faces belong to another formula"
            );
            ensure!(
                (2..=6).contains(&result.dice.len()),
                "Dice count is outside two through six"
            );
            let faces: Vec<_> = result.dice.iter().map(|face| *face as u8).collect();
            let sum: u32 = faces.iter().map(|face| u32::from(*face)).sum();
            let most = (1..=6)
                .map(|face| faces.iter().filter(|value| **value == face).count())
                .max()
                .unwrap_or(0);
            println!(
                "result dice: faces={faces:?} amount={}",
                100 * sum * most as u32
            );
        }
        if let Some(follow_up) = &result.follow_up {
            println!(
                "result follow-up: attack={:#x} targets={:?}",
                follow_up.attack,
                follow_up
                    .targets
                    .iter()
                    .map(|target| target.value)
                    .collect::<Vec<_>>()
            );
        }
        for (group_index, group) in result.groups.iter().enumerate() {
            for (hit_index, hit) in group.hits.iter().enumerate() {
                ensure!(
                    hit.id.action == action.id
                        && hit.id.group == group_index
                        && hit.id.hit == hit_index,
                    "result identity differs from its ordered position"
                );
                ensure!(
                    hit.after.vitals.hp <= hit.after.vitals.hp_max
                        && hit.after.vitals.mp <= hit.after.vitals.mp_max,
                    "result resources exceed maxima"
                );
                if let HitOutcome::Amount {
                    points,
                    resource,
                    healing,
                    critical,
                } = &hit.outcome
                {
                    let (before, after, maximum) = match resource {
                        ResourceKind::Hp => (
                            hit.before.vitals.hp,
                            hit.after.vitals.hp,
                            hit.after.vitals.hp_max,
                        ),
                        ResourceKind::Mp => (
                            u32::from(hit.before.vitals.mp),
                            u32::from(hit.after.vitals.mp),
                            u32::from(hit.after.vitals.mp_max),
                        ),
                    };
                    let expected = if *healing {
                        before.saturating_add(*points).min(maximum)
                    } else {
                        before.saturating_sub(*points)
                    };
                    ensure!(
                        after == expected,
                        "result resource change differs from its amount"
                    );
                    println!("result amount: points={points} resource={resource:?} healing={healing} critical={critical}");
                }
                let reaction = match &hit.presentation.reaction {
                    ActorReaction::KeepPose => "keep pose".to_owned(),
                    ActorReaction::Cover { protected } => {
                        format!("cover actor {}", protected.value)
                    }
                    ActorReaction::Idle => "idle".to_owned(),
                    ActorReaction::Transfer => "resource transfer".to_owned(),
                    ActorReaction::Split => "split".to_owned(),
                    ActorReaction::Stream { selector } => format!("stream {selector:#04x}"),
                };
                println!(
                    "result presentation: reaction={reaction} sound={:?} impact={:?}",
                    hit.presentation.sound, hit.presentation.impact
                );
                println!("result group {group_index} hit {hit_index}: target={} outcome={:?} before={:?} after={:?}", hit.target.value, hit.outcome, hit.before, hit.after);
            }
        }
    }
    Ok(())
}
