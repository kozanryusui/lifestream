//! Defines executable-selected overrides for initial game memory.
//!
//! Required-resource loading applies the disc selection before retaining the
//! New Game template. Save activation applies the same selection to loaded memory.

use bevy::prelude::*;

/// Command-line startup disc override.
///
/// Inserted by the executable when `--disc <ID>` is present. The value is
/// accepted only when startup requests a save or field, so normal boot uses
/// memory defaults.
#[derive(Resource, Debug, Clone, Copy)]
pub struct StartupDiscOverride {
    /// Current disc selector stored in [`lifestream_state::FF7Memory`].
    pub disc: u8,
}
