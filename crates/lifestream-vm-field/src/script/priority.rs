//! Typed script priority values.

use log::warn;

/// Number of script priorities available per entity.
pub const ENTITY_PRIORITY_COUNT: usize = 8;
/// Raw main-script priority value (`7`).
pub const MAIN_SCRIPT_PRIORITY: u8 = (ENTITY_PRIORITY_COUNT as u8) - 1;
const MAX_PRIORITY_INDEX: usize = ENTITY_PRIORITY_COUNT - 1;

/// Typesafe script priority index (`0..=7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptPriority(usize);

impl ScriptPriority {
    /// Builds a [`ScriptPriority`] from a raw priority byte.
    ///
    /// Values outside `0..ENTITY_PRIORITY_COUNT` are clamped to
    /// `ENTITY_PRIORITY_COUNT - 1` to keep indexing safe.
    pub fn from_u8(priority: u8) -> Self {
        let index = usize::from(priority);
        if index < ENTITY_PRIORITY_COUNT {
            return Self(index);
        }

        warn!(
            "ScriptPriority::from_u8 received invalid priority {}; clamping to {}",
            priority, MAX_PRIORITY_INDEX
        );
        Self(MAX_PRIORITY_INDEX)
    }

    /// Returns this priority as an index into per-priority arrays.
    pub const fn as_index(self) -> usize {
        self.0
    }

    /// Returns this priority as a raw integer value.
    pub const fn as_u8(self) -> u8 {
        self.0 as u8
    }
}
