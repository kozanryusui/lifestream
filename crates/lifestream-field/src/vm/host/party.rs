//! Applies the party commands of field scripts.
//!
//! The VM commits party membership itself and choreographs SPLIT and JOIN
//! through movement, animation and entity commands. Recovery commands change
//! HP, MP and status in game memory, which needs the item catalog for the
//! derived maxima, so the host queues them and
//! [`field_vm_apply_party_recoveries`] applies them after the VM tick.

use crate::simulation::FieldSimulation;
use lifestream_app::{game::GameMemory, resource::ItemCatalog};
use lifestream_state::rules::recovery::{self, Vital};

use bevy::prelude::*;
use lifestream_state::ActivePartySlot;
use lifestream_vm_field::{PartyCommand, PartySlot};
use log::trace;
use std::mem;

/// Applies a party command of a field script.
pub(super) fn apply(command: &PartyCommand, simulation: &mut FieldSimulation) {
    match command {
        PartyCommand::PartyChanged => {
            trace!("Field party membership change committed by the VM");
        }
        PartyCommand::SetHpMaxParty
        | PartyCommand::FullHealAll
        | PartyCommand::IncreaseMp { .. }
        | PartyCommand::DecreaseMp { .. }
        | PartyCommand::IncreaseHp { .. }
        | PartyCommand::DecreaseHp { .. } => simulation.party_recoveries.push(command.clone()),
    }
}

/// Applies the queued recoveries to game memory after the VM tick.
///
/// Runs in the fixed tick and the field load after the tick or the init
/// replay that queued them, so scripts read the changed values from the next
/// tick.
pub(crate) fn field_vm_apply_party_recoveries(
    mut simulation: ResMut<FieldSimulation>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
) {
    for command in mem::take(&mut simulation.party_recoveries) {
        // The script operand is a signed 16-bit amount.
        let (slot, vital, amount) = match &command {
            PartyCommand::SetHpMaxParty => {
                recovery::restore_party(&mut memory.memory, &catalog);
                continue;
            }
            PartyCommand::FullHealAll => {
                recovery::restore_all(&mut memory.memory, &catalog);
                continue;
            }
            PartyCommand::PartyChanged => continue,
            PartyCommand::IncreaseHp { party, value } => {
                (party, Vital::Hp, i32::from(*value as i16))
            }
            PartyCommand::DecreaseHp { party, value } => {
                (party, Vital::Hp, -i32::from(*value as i16))
            }
            PartyCommand::IncreaseMp { party, value } => {
                (party, Vital::Mp, i32::from(*value as i16))
            }
            PartyCommand::DecreaseMp { party, value } => {
                (party, Vital::Mp, -i32::from(*value as i16))
            }
        };
        let slot = match slot {
            PartySlot::First => ActivePartySlot::First,
            PartySlot::Second => ActivePartySlot::Second,
            PartySlot::Third => ActivePartySlot::Third,
        };
        recovery::change_member(&mut memory.memory, &catalog, &slot, &vital, amount);
    }
}
