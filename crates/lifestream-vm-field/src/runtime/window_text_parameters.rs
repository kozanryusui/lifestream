//! Per-window text parameter storage for field dialog substitution.
//!
//! FF7 field windows expose eight parameter slots per window. `MPARA` stores
//! an 8-bit value and `MPRA2` stores a 16-bit value. Dialog text is
//! expected to consume these slots in increasing index order as subsequent
//! variable substitutions are encountered.

use crate::host::{WindowTextParameterIndex, WindowTextParameterValue};
use lifestream_types::WindowId;

/// Per-window text parameter storage for field dialog substitution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTextParameters {
    values: [[Option<WindowTextParameterValue>; WindowTextParameterIndex::COUNT]; WindowId::COUNT],
}

impl WindowTextParameters {
    /// Builds empty per-window text parameter storage.
    pub fn new() -> Self {
        Self {
            values: std::array::from_fn(|_| std::array::from_fn(|_| None)),
        }
    }

    /// Stores a text parameter value for a window and slot index.
    pub fn set(
        &mut self,
        window: &WindowId,
        index: WindowTextParameterIndex,
        value: WindowTextParameterValue,
    ) {
        self.values[window.as_index()][index.as_index()] = Some(value);
    }

    /// Returns a stored text parameter value for a window and slot index.
    pub fn get(
        &self,
        window: &WindowId,
        index: WindowTextParameterIndex,
    ) -> Option<&WindowTextParameterValue> {
        self.values[window.as_index()][index.as_index()].as_ref()
    }
}
