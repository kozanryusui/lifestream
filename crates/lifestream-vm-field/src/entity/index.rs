//! Typed entity index values.

use crate::vm::ReadyVm;

use log::warn;
use std::cmp::Ordering;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Typesafe field-entity slot index.
///
/// Equality, ordering, and hashing use the slot and the generation of the VM
/// that created the index, so an index of a replaced VM never equals an index
/// of the current one. Names remain available for diagnostics without
/// allocating when tokens are cloned.
#[derive(Debug, Clone)]
pub struct EntityIndex {
    /// Slot in the owning field's entity table, including its dummy slot.
    index: usize,
    /// Diagnostic name shared with the owning entity definition.
    name: Arc<str>,
    /// Generation of the entity table that created the index.
    generation: u32,
}

impl EntityIndex {
    /// Creates a new [`EntityIndex`] from a raw slot index.
    pub(crate) fn new(index: usize, name: Arc<str>, generation: u32) -> Self {
        Self {
            index,
            name,
            generation,
        }
    }

    /// Returns this entity index as a slot index into the VM entity table.
    pub(crate) const fn as_usize(&self) -> usize {
        self.index
    }

    /// Returns the field-script name of this entity.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Display for EntityIndex {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "{} ({})", self.index, self.name)
    }
}

impl PartialEq for EntityIndex {
    /// Compares slots and generations.
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}

impl Eq for EntityIndex {}

impl PartialOrd for EntityIndex {
    /// Orders slots within the owning VM.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EntityIndex {
    /// Orders by generation, then by slot.
    fn cmp(&self, other: &Self) -> Ordering {
        self.generation
            .cmp(&other.generation)
            .then(self.index.cmp(&other.index))
    }
}

impl Hash for EntityIndex {
    /// Hashes the slot and the generation.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.generation.hash(state);
    }
}

impl<'a> ReadyVm<'a> {
    /// Converts a raw entity index to a validated [`EntityIndex`].
    ///
    /// If `raw_index` is outside the regular entity slot range for this field,
    /// the value is redirected to the trailing dummy entity slot.
    pub(crate) fn to_entity_index(&self, raw_index: usize) -> EntityIndex {
        let regular_entity_count = self.runtime.entities().regular_count();
        let entities = self.runtime.entities();
        if raw_index < regular_entity_count {
            return entities.index(raw_index);
        }

        let dummy_entity_index = regular_entity_count;
        warn!(
            "FieldVM::to_entity_index received out-of-range entity index for field={}; raw_index={}; regular_entity_count={}; using dummy entity slot {}",
            self.field_name(),
            raw_index,
            regular_entity_count,
            dummy_entity_index
        );
        entities.index(dummy_entity_index)
    }
}
