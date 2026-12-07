//! Reports gauge progress and retained readiness for offscreen inspection.
//!
//! The inspector runs production timer systems before this report. Readiness
//! checks require unique identities and full gauges; traces remain independent
//! of the captured interpolation fraction.

use crate::{
    action::target::TargetingPolicy,
    combatant::{
        state::{AiActor, CombatStats},
        status::StatusState,
        ActorIdentity,
    },
    turn::{
        atb::{self, AtbGauge, AtbState},
        clock::{TimerHolds, TimerPolicy},
        prompt::CommandPrompt,
        ready::ReadyActors,
    },
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::collections::BTreeSet;

/// Reports timer policy, gauge fills and retained player/automatic queues.
pub(super) fn report(world: &mut World) -> Result<()> {
    let mut scenes = world.query::<(
        &TimerPolicy,
        &TargetingPolicy,
        &TimerHolds,
        &ReadyActors,
        &CommandPrompt,
    )>();
    let mut actors = world.query::<(
        &ActorIdentity,
        &AiActor,
        &CombatStats,
        &StatusState,
        &AtbState,
    )>();
    let Ok((policy, targeting, holds, ready, prompt)) = scenes.single(world) else {
        return Ok(());
    };
    println!(
        "timer policy: mode={:?} base={} denominator={} held={}",
        policy.mode,
        policy.base,
        policy.dexterity_denominator,
        holds.active(policy)
    );
    println!("command prompt: {prompt:?}");
    let player: Vec<_> = ready.player.iter().map(|id| id.value).collect();
    let automatic: Vec<_> = ready.automatic.iter().map(|id| id.value).collect();
    println!("ready player={player:?} automatic={automatic:?}");
    let queued: Vec<_> = ready
        .player
        .iter()
        .chain(&ready.automatic)
        .cloned()
        .collect();
    let mut unique = BTreeSet::new();
    for actor in &queued {
        ensure!(
            unique.insert(*actor),
            "duplicate readiness actor {}",
            actor.value
        );
    }
    let mut gauges: Vec<_> = actors
        .iter(world)
        .map(|(identity, ai, stats, statuses, gauge)| {
            (
                usize::from(&ai.slot),
                identity.id,
                gauge.gauge.fill(),
                gauge.gauge == AtbGauge::Committed,
                gauge.limit_boost,
                atb::increment(
                    policy,
                    usize::from(&ai.slot),
                    stats,
                    &statuses.settled,
                    targeting.captivity_mode,
                ),
            )
        })
        .collect();
    gauges.sort_by_key(|(lane, ..)| *lane);
    for (lane, id, fill, held, boost, rate) in &gauges {
        println!(
            "ATB lane {lane}: actor={} fill={fill} increment={rate} held={held} boost={boost}",
            id.value
        );
    }
    for actor in queued {
        let gauge = gauges
            .iter()
            .find(|(_, id, ..)| *id == actor)
            .context("readiness references an absent actor")?;
        ensure!(
            gauge.2 == u16::MAX,
            "readiness actor {} has an incomplete gauge",
            actor.value
        );
    }
    Ok(())
}
