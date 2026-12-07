//! Settles unexecuted ordinary command ownership when battle ending begins.
//!
//! The outcome controller calls settlement after required active work finishes.
//! Priority-zero work remains eligible. Inventory receives each unconsumed
//! reservation; readiness and player intent queues release their selection state.

use super::{
    command::{CommandIntents, PendingCommands, QueuedWork},
    ready::ReadyActors,
};
use crate::inventory::BattleInventory;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::mem::take;

/// Releases ordinary queued reservations after the outcome controller latches ending.
pub(crate) fn settle(world: &mut World, root: Entity) -> Result<()> {
    let cancelled = {
        let mut pending = world
            .get_mut::<PendingCommands>(root)
            .context("battle command queue is absent")?;
        let mut cancelled = take(&mut pending.deferred);
        for lane in pending.lanes.iter_mut().skip(1) {
            cancelled.extend(lane.drain(..).filter_map(|work| match work {
                QueuedWork::Command(command) => Some(command),
                QueuedWork::Message(_) | QueuedWork::WaitMessages(_) => None,
            }));
        }
        cancelled
    };
    let mut inventory = world
        .get_mut::<BattleInventory>(root)
        .context("battle inventory is absent")?;
    for mut command in cancelled {
        if let Some(reservation) = command.reservation.take() {
            inventory.release(reservation);
        }
    }
    if let Some(mut ready) = world.get_mut::<ReadyActors>(root) {
        ready.player.clear();
        ready.automatic.clear();
    }
    if let Some(mut intents) = world.get_mut::<CommandIntents>(root) {
        intents.queue.clear();
    }
    Ok(())
}
