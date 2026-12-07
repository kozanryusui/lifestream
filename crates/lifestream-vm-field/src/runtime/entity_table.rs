//! Entity-slot storage for a field VM instance.

use crate::entity::{EntityIndex, EntitySlot};

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Generation of the next entity table; each field VM gets its own.
static NEXT_GENERATION: AtomicU32 = AtomicU32::new(0);

/// Stores entity slots and the trailing dummy slot index.
#[derive(Debug)]
pub struct EntityTable {
    /// Entity slots, including the trailing dummy slot.
    slots: Vec<EntitySlot>,
    /// Slot index of the dummy entity.
    dummy_index: usize,
    /// Generation that every [`EntityIndex`] of this table carries.
    generation: u32,
}

impl EntityTable {
    /// Builds an entity table with a new generation.
    pub fn new(slots: Vec<EntitySlot>, dummy_index: usize) -> Self {
        Self {
            slots,
            dummy_index,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Returns the number of regular entities, excluding the dummy slot.
    pub fn regular_count(&self) -> usize {
        self.dummy_index
    }

    /// Returns whether the given entity index refers to the dummy slot.
    pub fn is_dummy(&self, entity: &EntityIndex) -> bool {
        entity.as_usize() >= self.dummy_index
    }

    /// Returns a validated entity slot reference.
    ///
    /// Indices beyond the regular range resolve to the dummy slot.
    pub fn slot(&self, entity: &EntityIndex) -> &EntitySlot {
        let slot_index = entity.as_usize().min(self.dummy_index);
        &self.slots[slot_index]
    }

    /// Returns a validated mutable entity slot reference.
    ///
    /// Indices beyond the regular range resolve to the dummy slot.
    pub fn slot_mut(&mut self, entity: &EntityIndex) -> &mut EntitySlot {
        let slot_index = entity.as_usize().min(self.dummy_index);
        &mut self.slots[slot_index]
    }

    /// Returns an iterator over regular entity indices.
    pub fn regular_indices(&self) -> impl Iterator<Item = EntityIndex> + '_ {
        (0..self.regular_count()).map(|index| self.index(index))
    }

    /// Builds the [`EntityIndex`] of a slot in this table.
    ///
    /// `slot_index` must be at most the dummy slot index.
    pub(crate) fn index(&self, slot_index: usize) -> EntityIndex {
        EntityIndex::new(
            slot_index,
            Arc::clone(self.slots[slot_index].name()),
            self.generation,
        )
    }
}
