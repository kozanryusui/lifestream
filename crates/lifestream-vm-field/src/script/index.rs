//! Typed script index values.

use lifestream_formats::fld::ENTITY_SCRIPT_COUNT;
use log::warn;

const MAX_SCRIPT_INDEX: usize = ENTITY_SCRIPT_COUNT - 1;

/// Typesafe script slot index (`0..ENTITY_SCRIPT_COUNT-1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptIndex(usize);

impl ScriptIndex {
    /// Builds a [`ScriptIndex`] from a raw script-slot byte.
    ///
    /// Values outside `0..ENTITY_SCRIPT_COUNT` are clamped to
    /// `ENTITY_SCRIPT_COUNT - 1`.
    pub fn from_u8(script_index: u8) -> Self {
        let index = usize::from(script_index);
        if index < ENTITY_SCRIPT_COUNT {
            return Self(index);
        }

        warn!(
            "ScriptIndex::from_u8 received invalid script index {}; clamping to {}",
            script_index, MAX_SCRIPT_INDEX
        );
        Self(MAX_SCRIPT_INDEX)
    }

    /// Returns this script index as an entrypoint-array index.
    pub const fn as_index(self) -> usize {
        self.0
    }

    /// Returns this script index as a raw integer value.
    pub const fn as_u8(self) -> u8 {
        self.0 as u8
    }
}
