//! Owns party AI group substitutions for a battle session.
//!
//! Opcode 0x75 updates the group selected for the current invocation. Later
//! party lookups apply a substitution once. Enemy and formation invocations
//! leave these aliases unchanged.

use anyhow::{ensure, Context, Result};
use std::array;

/// Identifies a party AI group within the twelve-entry kernel table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyGroup {
    /// Checked source group index within zero through eleven.
    pub(crate) index: usize,
}

impl TryFrom<usize> for PartyGroup {
    /// Reports a group outside the kernel table domain.
    type Error = anyhow::Error;

    /// Checks a numeric party AI group.
    fn try_from(index: usize) -> Result<Self> {
        ensure!(index < 12, "party AI group {index} exceeds kernel table");
        Ok(Self { index })
    }
}

impl From<&PartyGroup> for usize {
    /// Converts a checked party group to its source table index.
    fn from(group: &PartyGroup) -> Self {
        group.index
    }
}

/// Retains party script substitutions until the battle session ends.
pub(crate) struct PartyAliases {
    /// Source-group entries; absence selects the original group.
    entries: [Option<PartyGroup>; 12],
}

impl Default for PartyAliases {
    /// Initializes every party group without a substitution.
    fn default() -> Self {
        Self {
            entries: array::from_fn(|_| None),
        }
    }
}

impl PartyAliases {
    /// Applies the selected group's substitution without following alias chains.
    pub(crate) fn resolve(&self, group: &PartyGroup) -> Result<PartyGroup> {
        match self
            .entries
            .get(group.index)
            .context("party alias group is absent")?
        {
            Some(alias) => Ok(*alias),
            None => Ok(*group),
        }
    }

    /// Updates the selected group's alias, with 0xff clearing its substitution.
    pub(crate) fn set(&mut self, group: &PartyGroup, value: u8) -> Result<()> {
        let alias = if value == 0xff {
            None
        } else {
            Some(PartyGroup::try_from(usize::from(value))?)
        };
        *self
            .entries
            .get_mut(group.index)
            .context("party alias group is absent")? = alias;
        Ok(())
    }
}
