//! Executes scheduled requests for actor script kinds.
//!
//! Selected commands retain their target identities while actor hooks run.
//! Dispatch then visits live recipients in lane order, executes their kind with
//! class zero and completes formation dispatch before retiring the command.

use super::{
    formation,
    runtime::{self, AiFault, AiRuntime},
};
use crate::{
    combatant::{state::AiActor, ActorIdentity},
    turn::{
        clock::TimerHolds,
        command::{ActiveCommand, BattleCommand, CommandPhase, SchedulingClass},
    },
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Runs targeted scripts in [`FixedUpdate`] after hooks and before mechanics.
///
/// Earlier writes and outputs remain accepted when a later target faults.
/// Completion consumes the selected command after formation dispatch succeeds.
/// Gauge ownership remains with turn completion.
pub(crate) fn dispatch(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots = world.query_filtered::<Entity, (With<AiRuntime>, Without<AiFault>)>();
        let Ok(root) = roots.single(world) else {
            return Ok(());
        };
        if world
            .get::<TimerHolds>(root)
            .is_some_and(|holds| holds.paused)
        {
            return Ok(());
        }
        let Some(execution) = world
            .get::<ActiveCommand>(root)
            .and_then(|active| active.current.as_ref())
        else {
            return Ok(());
        };
        if !matches!(execution.phase, CommandPhase::Selected) {
            return Ok(());
        }
        let BattleCommand::ActorScripts { kind, targets } = &execution.queued.command else {
            return Ok(());
        };
        let kind = usize::from(kind);
        let targets = targets.clone();
        let mut actors = world.query::<(Entity, &ActorIdentity, &AiActor)>();
        let mut lanes: Vec<_> = actors
            .iter(world)
            .filter_map(|(_, identity, ai)| targets.contains(&identity.id).then_some(ai.slot))
            .collect();
        lanes.sort_by_key(|lane| usize::from(lane));
        for lane in lanes {
            runtime::invoke(world, root, &lane, kind, SchedulingClass::try_from(0)?)?;
        }
        formation::flush(world, root)?;
        world
            .get_mut::<ActiveCommand>(root)
            .context("AI active command disappeared")?
            .current
            .take();
        Ok(())
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Dispatch);
    }
}
