//! Runs actor command hooks before selected mechanics prepare.
//!
//! Selection publishes command bytes before visiting actors in lane order.
//! Hooks observe the preceding loaded action attributes and may change live
//! combat state before casting and recipient selection.

use super::{
    context,
    globals::AiGlobals,
    runtime::{self, AiFault, AiRuntime},
};
use crate::{
    combatant::state::AiActor,
    turn::{
        clock::TimerHolds,
        command::{ActiveCommand, BattleCommand, CommandPhase, SchedulingClass},
    },
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_battle::memory::MemoryAccess;

/// Runs kind 7 in [`FixedUpdate`] after turn selection and before preparation.
///
/// The command advances beyond [`CommandPhase::Selected`] or retires during the
/// same tick, preventing repeated hooks while playback retains resolved work.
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
        if !matches!(execution.phase, CommandPhase::Selected)
            || matches!(execution.queued.command, BattleCommand::AiTurn)
        {
            return Ok(());
        }
        let run_hooks = usize::from(&execution.queued.class) != 0;
        context::selected(world, root)?;
        if run_hooks {
            visit(world, root)?;
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Dispatch);
    }
}

/// Publishes selected message context and invokes command hooks before text expansion.
///
/// Message start calls this once in [`FixedUpdate`]. Priority-zero messages publish
/// command bytes without invoking hooks; other priorities visit actors in lane order.
pub(crate) fn message(
    world: &mut World,
    root: Entity,
    class: &SchedulingClass,
    command: u8,
    argument: u8,
) -> Result<()> {
    let mut globals = world
        .get_mut::<AiGlobals>(root)
        .context("message AI globals are absent")?;
    MemoryAccess::Byte { byte: 0 }.write(&mut globals.bytes, u32::from(command))?;
    MemoryAccess::Byte { byte: 1 }.write(&mut globals.bytes, u32::from(argument))?;
    if usize::from(class) != 0 {
        visit(world, root)?;
    }
    Ok(())
}

/// Publishes empty action attributes after a message or barrier command completes.
pub(crate) fn finish_message(
    world: &mut World,
    root: Entity,
    command: u8,
    argument: u8,
) -> Result<()> {
    let mut globals = world
        .get_mut::<AiGlobals>(root)
        .context("message AI globals are absent")?;
    MemoryAccess::Byte { byte: 0 }.write(&mut globals.bytes, u32::from(command))?;
    MemoryAccess::Byte { byte: 1 }.write(&mut globals.bytes, u32::from(argument))?;
    MemoryAccess::Word { byte: 0x24 }.write(&mut globals.bytes, 0)?;
    MemoryAccess::Word { byte: 0x2a }.write(&mut globals.bytes, 0)?;
    MemoryAccess::Word { byte: 0x2e }.write(&mut globals.bytes, 0xffff)?;
    Ok(())
}

/// Invokes kind 7 for combat actors in lane order while preserving earlier accepted outputs.
fn visit(world: &mut World, root: Entity) -> Result<()> {
    let mut actors = world.query::<&AiActor>();
    let mut lanes: Vec<_> = actors.iter(world).map(|actor| actor.slot).collect();
    lanes.sort_by_key(|lane| usize::from(lane));
    for lane in lanes {
        runtime::invoke(world, root, &lane, 7, SchedulingClass::try_from(0)?)?;
    }
    Ok(())
}
