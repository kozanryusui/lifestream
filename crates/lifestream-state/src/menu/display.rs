//! Savemap-backed menu display values live here.
//!
//! Menu systems read location, time, gil, and window colors.
//! Character statistics are resolved by the engine from memory snapshots.

use crate::FF7Memory;
use lifestream_formats::{common::text::Character, WindowCornerColors};

/// Maximum encoded location-name payload before its `0xFF` terminator.
const LOCATION_NAME_PAYLOAD_BYTES: usize = 31;

/// Selects the party-menu Limit gauge palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitGaugeCondition {
    /// Gauge is not full and neither Sadness nor Fury is active.
    Normal,
    /// Sadness is active and takes precedence over Fury.
    Sadness,
    /// Fury is active without Sadness.
    Fury,
    /// Gauge value is `0xFF` and uses the cycling full palette.
    Full,
}

/// Reports whether a location name fit the savemap preview buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationNameWriteResult {
    /// Every encoded character fit before the `0xFF` terminator.
    Stored,
    /// Text was truncated at a character boundary before the terminator.
    Truncated,
}

impl FF7Memory {
    /// Returns the party gil amount.
    pub fn gil(&self) -> u32 {
        self.savemap.gil
    }

    /// Sets the party gil amount.
    pub fn set_gil(&mut self, amount: u32) {
        self.savemap.gil = amount;
    }

    /// Adds gil and saturates 32-bit overflow to `0xFFFFFFFF`.
    pub fn add_gil(&mut self, amount: u32) {
        self.savemap.gil = self.savemap.gil.saturating_add(amount);
    }

    /// Removes gil with saturation at zero and returns the removed amount.
    pub fn remove_gil(&mut self, amount: u32) -> u32 {
        let removed = self.savemap.gil.min(amount);
        self.savemap.gil -= removed;
        removed
    }

    /// Returns total play time in seconds.
    pub fn total_seconds_played(&self) -> u32 {
        self.savemap.total_seconds_played
    }

    /// Returns the `0xFF`-terminated location text used by menu screens.
    pub fn current_location_name(&self) -> &[u8; 32] {
        &self.savemap.preview.location_text
    }

    /// Returns savemap window-gradient corner colors.
    pub fn window_corner_colors(&self) -> &WindowCornerColors {
        &self.savemap.window_corner_colors
    }

    /// Borrows editable window colors without exposing other persistent state.
    pub fn window_corner_colors_mut(&mut self) -> &mut WindowCornerColors {
        &mut self.savemap.window_corner_colors
    }

    /// Stores resolved location text in the 32-byte savemap preview field.
    pub fn set_current_location_name(&mut self, text: &[Character]) -> LocationNameWriteResult {
        let mut location = [u8::MAX; 32];
        let mut offset = 0usize;
        let mut result = LocationNameWriteResult::Stored;
        for character in text {
            let mut encoded = Vec::new();
            character.write_raw_bytes(&mut encoded);
            let Some(end) = offset.checked_add(encoded.len()) else {
                result = LocationNameWriteResult::Truncated;
                break;
            };
            if end > LOCATION_NAME_PAYLOAD_BYTES {
                result = LocationNameWriteResult::Truncated;
                break;
            }
            let Some(destination) = location.get_mut(offset..end) else {
                result = LocationNameWriteResult::Truncated;
                break;
            };
            destination.copy_from_slice(&encoded);
            offset = end;
        }
        self.savemap.preview.location_text = location;
        result
    }
}
