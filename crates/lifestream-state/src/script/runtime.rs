//! Field-host runtime state lives here.
//!
//! This module owns disc selection, field-transition resets, previous-map
//! identity, and battle outcome outside the persistent savemap model.

use crate::{menu::policy, party::field, FF7Memory};

use serde::{Deserialize, Serialize};

/// Selects the field bank containing the current disc.
const DISK_FIELD_BANK_INDEX: usize = 3;
/// Selects the current disc byte within its field bank.
const DISK_FIELD_BANK_OFFSET: usize = 0;
/// Disc selector used for default memory.
const INITIAL_DISK: u8 = 1;

/// Outcome of the most recent battle encounter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BattleResult {
    /// Party won the battle.
    Victory,
    /// Party escaped, or the battle ended with every enemy fled or removed.
    Escape,
    /// Party was defeated.
    Defeat,
    /// The countdown of a timed battle reached zero before the battle ended.
    Timeout,
}

/// Applies runtime-owned defaults to persistent field banks.
pub(crate) fn initialize_field_banks(field_banks: &mut [[u8; 256]; 5]) {
    field_banks[DISK_FIELD_BANK_INDEX][DISK_FIELD_BANK_OFFSET] = INITIAL_DISK;
}

impl FF7Memory {
    /// Sets the previously active field map id from `maplist`.
    pub fn set_last_field_id(&mut self, field_id: u16) {
        self.last_field_id = field_id;
    }

    /// Returns the previously active field map id from `maplist`.
    pub fn last_field_id(&self) -> u16 {
        self.last_field_id
    }

    /// Returns the current disc selector.
    pub fn get_disk(&self) -> u8 {
        self.field_banks[DISK_FIELD_BANK_INDEX][DISK_FIELD_BANK_OFFSET]
    }

    /// Stores the current disc selector.
    pub fn set_disk(&mut self, disk: u8) {
        self.field_banks[DISK_FIELD_BANK_INDEX][DISK_FIELD_BANK_OFFSET] = disk;
    }

    /// Sets the result of the most recent battle.
    pub fn set_last_battle_result(&mut self, result: BattleResult) {
        self.last_battle_result = result;
    }

    /// Returns the result of the most recent battle.
    pub fn last_battle_result(&self) -> &BattleResult {
        &self.last_battle_result
    }

    /// Zeros the temporary field bank for a field transition.
    pub fn reset_field_temp(&mut self) {
        self.field_temp.fill(0);
    }

    /// Clears persistent banks and restores menu visibility and field party defaults.
    pub fn reset_field_banks(&mut self) {
        for bank in &mut self.field_banks {
            bank.fill(0);
        }
        policy::initialize_field_banks(&mut self.field_banks);
        field::initialize_field_banks(&mut self.field_banks);
    }
}
