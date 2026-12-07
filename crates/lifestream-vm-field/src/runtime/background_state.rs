//! Background-state byte storage.

use crate::vm::BACKGROUND_STATE_COUNT;

/// Stores FF7 background-state bytes used for tile visibility masks.
#[derive(Debug)]
pub struct BackgroundState {
    bytes: [u8; BACKGROUND_STATE_COUNT],
}

impl BackgroundState {
    /// Builds a zero-initialized background-state store.
    pub fn new() -> Self {
        Self {
            bytes: [0; BACKGROUND_STATE_COUNT],
        }
    }

    /// Returns a background-state byte.
    pub fn read(&self, id: u8) -> u8 {
        self.bytes[usize::from(id)]
    }

    /// Overwrites a background-state byte and returns the stored value.
    pub fn write(&mut self, id: u8, value: u8) -> u8 {
        self.bytes[usize::from(id)] = value;
        value
    }
}
