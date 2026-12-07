//! Protects field bank bytes from bank writes.
//!
//! A [`ScriptWriteGuard`] in the save extension lists bytes of the five persistent field banks that
//! the bank writers of [`FF7Memory`] and the world map writer leave
//! unchanged. Field and world scripts write through these writers, so a
//! protected byte keeps its value whatever a script does. Engine code that
//! must change a protected value uses a dedicated setter such as
//! [`FF7Memory::set_game_moment`]. The vanilla game protects nothing.

use crate::FF7Memory;

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Lists the protected field bank bytes as bank index (0 for bank 1 to 4 for
/// bank 5) and byte address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptWriteGuard(BTreeSet<(usize, usize)>);

impl ScriptWriteGuard {
    /// Returns the guard that keeps the game moment (bank 1 bytes 0 and 1) unchanged.
    pub fn game_moment() -> Self {
        Self(BTreeSet::from([(0, 0), (0, 1)]))
    }

    /// Returns whether the guard protects nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns whether the byte at `address` of field bank `bank` (0 to 4) is protected.
    pub(crate) fn protects(&self, bank: usize, address: usize) -> bool {
        self.0.contains(&(bank, address))
    }
}

impl FF7Memory {
    /// Sets the game moment, also while a guard protects it.
    pub fn set_game_moment(&mut self, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.field_banks[0][0] = low;
        self.field_banks[0][1] = high;
    }
}
