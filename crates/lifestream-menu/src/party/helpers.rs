//! Party-menu selector helpers live here.

use super::state::party_slot_at;
use lifestream_state::{ActivePartySlot, FF7Memory};

/// Wraps an index after a signed selector movement.
pub(super) fn wrap_index(index: usize, direction: isize, length: usize) -> usize {
    if length == 0 {
        return 0;
    }
    if direction < 0 {
        index.checked_sub(1).unwrap_or(length.saturating_sub(1))
    } else {
        index.saturating_add(1) % length
    }
}

/// Selects the next occupied slot, wrapping in the signed direction.
///
/// Returns false when the party has no occupied slot. A sole member selects itself.
pub(super) fn cycle_party_slot(
    slot: &mut ActivePartySlot,
    memory: &FF7Memory,
    direction: isize,
) -> bool {
    let mut index = slot.index() as isize;
    for _ in 0..3 {
        index = (index + direction).rem_euclid(3);
        let candidate = party_slot_at(index as usize);
        if memory.active_party_character(&candidate).is_some() {
            *slot = candidate;
            return true;
        }
    }
    false
}
