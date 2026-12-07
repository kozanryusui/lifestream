//! Dispatches formation scripts at battle command boundaries.
//!
//! Actor invocations latch script kinds on the scene. Dispatch consumes kinds
//! zero through seven in order and retains actor-relative globals. The reserved
//! actor lane owns formation scratch until scene teardown.

use super::{
    catalog::AiPrograms,
    globals::AiGlobals,
    runtime::{self, AiFault, AiRuntime},
};
use crate::turn::{
    clock::TimerHolds,
    command::{ActiveCommand, SchedulingClass},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_battle::{actor::ActorSlot, memory::MemoryAccess, Invocation};

/// Retains actor-invoked kinds until their formation dispatch boundary.
#[derive(Component, Default)]
pub(crate) struct PendingFormationScripts {
    /// Scene-owned kind bits; dispatch consumes bits zero through seven.
    pub(crate) mask: u16,
}

/// Consumes pending formation kinds using the live group selector for each kind.
pub(super) fn flush(world: &mut World, root: Entity) -> Result<()> {
    let program = world
        .get::<AiPrograms>(root)
        .context("AI formation program is absent")?
        .formation
        .clone();
    for kind in 0..8 {
        let bit = 1u16 << kind;
        let mut pending = world
            .get_mut::<PendingFormationScripts>(root)
            .context("AI formation dispatch state is absent")?;
        if pending.mask & bit == 0 {
            continue;
        }
        pending.mask &= !bit;
        let globals = world
            .get::<AiGlobals>(root)
            .context("AI globals are absent")?;
        let group = (MemoryAccess::Word { byte: 0x28 }.read(&globals.bytes)? & 3) as usize;
        let Some(script) = program.script(group, kind) else {
            continue;
        };
        runtime::execute(
            world,
            root,
            &Invocation {
                script,
                actor: ActorSlot::try_from(3)?,
                party_group: None,
            },
            SchedulingClass::try_from(0)?,
            runtime::ScriptKey::Formation { group, kind },
        )
        .with_context(|| format!("Formation AI group {group} kind {kind}"))?;
    }
    Ok(())
}

/// Flushes formation kinds in [`FixedUpdate`] after commands finish without hits.
pub(crate) fn advance(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots = world.query_filtered::<Entity, (With<AiRuntime>, Without<AiFault>)>();
        let Ok(root) = roots.single(world) else {
            return Ok(());
        };
        if world
            .get::<TimerHolds>(root)
            .is_some_and(|holds| holds.paused)
            || world
                .get::<ActiveCommand>(root)
                .is_some_and(|active| active.current.is_some())
        {
            return Ok(());
        }
        flush(world, root)
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Dispatch);
    }
}
