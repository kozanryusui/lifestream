//! Cloud demonstration operations retain temporary loadout state here.
//!
//! Field menu requests capture or restore memory through these operations.
//! The game owns the pending snapshot until restoration or memory replacement;
//! each operation commits catalog-derived vitals before the field resumes.

use crate::game::GameMemory;
use crate::resource::ItemCatalog;
use lifestream_formats::CharacterId;
use lifestream_state::rules::derived;

/// Captures Cloud's loadout and prepares the demonstration's equipment and stock.
/// A repeated capture replaces the pending snapshot with the current values.
pub fn store(memory: &mut GameMemory, catalog: &ItemCatalog) {
    memory.cloud_loadout = Some(memory.memory.capture_cloud_loadout());
    derived::rebuild_character(&mut memory.memory, catalog, &CharacterId::Cloud);
}

/// Restores the pending loadout and commits Cloud's derived HP/MP maxima.
/// Returns `false` without mutation when no capture is pending.
pub fn restore(memory: &mut GameMemory, catalog: &ItemCatalog) -> bool {
    let Some(snapshot) = memory.cloud_loadout.take() else {
        return false;
    };
    memory.memory.restore_cloud_loadout(snapshot);
    derived::rebuild_character(&mut memory.memory, catalog, &CharacterId::Cloud);
    true
}
