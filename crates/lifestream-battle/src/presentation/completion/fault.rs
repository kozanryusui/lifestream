//! Releases command ownership when required action presentation fails.
//!
//! Presentation producers attach a scene fault. Fixed recovery logs and consumes
//! it, retires its outbox entry and releases command ownership and the actor's
//! turn as completion does. The following
//! cancellation pass restores bound actors and removes the action hierarchy.
//! Combat values remain authoritative and publish to displayed snapshots here.

use super::super::{action::PlaybackFault, resources::DisplayedActor};
use crate::mechanics::settle;
use crate::{
    action::result::ResolvedActions,
    combatant::{state::LiveVitals, status::StatusState},
    inventory::BattleInventory,
    turn::command::{ActiveCommand, CommandPhase},
};

use bevy::prelude::*;
use log::error;

/// Consumes playback failures before normal completion in [`FixedUpdate`].
///
/// Matching commands release their remaining reservation and readiness hold
/// and drop the actor's stored 2x-Cut and 4x-Cut passes.
/// Resolved combat changes stay committed; displayed snapshots synchronize to
/// those values. Cancellation runs before the next action preparation and
/// removes the failed action's leases, camera gates and visual children.
/// The actor's turn ends on the selector's next pass, so a failed action does
/// not leave its gauge held.
pub(crate) fn abort(
    mut commands: Commands,
    mut scenes: Query<(
        Entity,
        &PlaybackFault,
        &mut ActiveCommand,
        &mut ResolvedActions,
        &mut BattleInventory,
    )>,
    mut displays: Query<(&LiveVitals, &StatusState, &mut DisplayedActor)>,
) {
    for (root, fault, mut active, mut actions, mut inventory) in &mut scenes {
        error!("Battle action presentation aborted: {}", fault.description);
        actions.pending.retain(|action| action.id != fault.action);
        let matches = active.current.as_ref().is_some_and(|execution| {
            matches!(&execution.phase, CommandPhase::Resolved(id) if *id == fault.action)
        });
        if matches {
            if let Some(execution) = active.current.take() {
                // Stored 2x-Cut and 4x-Cut passes end with their command.
                actions
                    .pending
                    .retain(|action| action.actor != execution.queued.actor);
                if let Some(reservation) = execution.queued.reservation {
                    inventory.release(reservation);
                }
            }
        }
        for (vitals, statuses, mut display) in &mut displays {
            display.snapshot = settle::live_snapshot(vitals, statuses);
        }
        commands.entity(root).remove::<PlaybackFault>();
    }
}
