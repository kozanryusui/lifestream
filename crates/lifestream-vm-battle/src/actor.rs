//! Defines AI actor lanes and masks independently of scene entity identities.
//!
//! Hosts bind these slots to their combatants for a battle session. Party slots
//! occupy zero through two, formation execution uses three, and enemy slots
//! occupy four through nine. Masks retain only those ten lanes.

use anyhow::{ensure, Result};

/// Identifies an AI lane whose index is within zero through nine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorSlot {
    /// Zero-based lane index, checked when constructed.
    pub(crate) index: usize,
}

impl TryFrom<usize> for ActorSlot {
    /// Reports a numeric lane outside the session domain.
    type Error = anyhow::Error;

    /// Converts an in-domain numeric AI lane to its session identity.
    fn try_from(index: usize) -> Result<Self> {
        ensure!(
            index < 10,
            "AI actor slot {index} exceeds the ten-lane domain"
        );
        Ok(Self { index })
    }
}

impl From<&ActorSlot> for usize {
    /// Converts an AI identity to its zero-based source lane.
    fn from(actor: &ActorSlot) -> Self {
        actor.index
    }
}

/// Selects AI lanes in the ten-actor session domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorMask {
    /// Selected source lane bits, bounded by mask 0x03ff.
    pub(crate) bits: u16,
}

impl From<u16> for ActorMask {
    /// Retains the low ten lane bits from a source actor mask.
    fn from(bits: u16) -> Self {
        Self {
            bits: bits & 0x03ff,
        }
    }
}

impl From<&ActorMask> for u16 {
    /// Converts selected AI lanes to their source bitset representation.
    fn from(mask: &ActorMask) -> Self {
        mask.bits
    }
}

impl ActorMask {
    /// Iterates selected lane identities in ascending source order.
    pub fn actors(&self) -> impl Iterator<Item = ActorSlot> + '_ {
        (0..10)
            .filter(|index| self.bits & (1 << index) != 0)
            .map(|index| ActorSlot { index })
    }
}
