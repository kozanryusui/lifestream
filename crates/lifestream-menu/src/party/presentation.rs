//! Screen-local character snapshots supply paused-menu presentation.
//!
//! Item and Magic retain these values from entry until a successful character
//! transaction refreshes them. They never authorize a transaction: game actions
//! resolve current memory again before committing effects and resource costs.

use super::state::party_slot_at;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_state::FF7Memory;
use log::warn;
use std::array;

/// Resolves occupied active-party slots for display and selection.
/// Missing or invalid character definitions leave the corresponding slot empty.
pub(super) fn characters(memory: &FF7Memory, catalog: &ItemCatalog) -> [Option<CharacterState>; 3] {
    array::from_fn(|index| {
        let slot = party_slot_at(index);
        memory.active_party_character(&slot)?;
        match CharacterState::party(memory, catalog, &slot) {
            Ok(character) => Some(character),
            Err(error) => {
                warn!("Cannot resolve menu character in party slot {index}: {error:#}");
                None
            }
        }
    })
}
