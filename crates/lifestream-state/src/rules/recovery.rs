//! Recovery of HP, MP and status by field scripts and by walking.
//!
//! Field recovery commands rebuild the derived HP and MP maxima of the
//! affected characters from equipment and materia before they change the
//! current values, so a recovery never exceeds the current maxima.
//!
//! | Script request | Characters | Change |
//! | --- | --- | --- |
//! | Party restore | Active party | HP and MP `+10000`, clamped to the maxima |
//! | Full restore | Cloud through Cid, and the playable Sephiroth | HP and MP `+10000`, status cleared |
//! | HP or MP change | An active party member | Signed amount, clamped to `0..=maximum` |
//!
//! The Cat's Bell heals its wearer while the party walks; see [`walk_step`].

use super::derived::rebuild_character;
use crate::{catalog::ItemCatalog, FF7Memory};

use crate::ActivePartySlot;
use lifestream_formats::{CharacterId, Equipped};

/// HP and MP amount that fills any maximum: HP maxima are at most `9999`.
const FULL_RESTORE_AMOUNT: i32 = 10000;

/// Raw accessory id of the Cat's Bell.
const CATS_BELL: u8 = 0x1b;

/// HP that the Cat's Bell adds per step.
const CATS_BELL_HP: i32 = 3;

/// Selects the vital that a member change targets.
pub enum Vital {
    /// Current HP in hit points.
    Hp,
    /// Current MP in magic points.
    Mp,
}

/// Restores the HP and MP of every active party member to their maxima.
///
/// Status effects stay unchanged.
pub fn restore_party(memory: &mut FF7Memory, catalog: &ItemCatalog) {
    for slot in [
        ActivePartySlot::First,
        ActivePartySlot::Second,
        ActivePartySlot::Third,
    ] {
        let Some(character) = memory
            .active_party_character(&slot)
            .map(|record| record.character_id)
        else {
            continue;
        };
        rebuild_character(memory, catalog, &character);
        memory.adjust_character_vitals(&character, FULL_RESTORE_AMOUNT, FULL_RESTORE_AMOUNT);
    }
}

/// Restores HP and MP to their maxima and clears status for Cloud through Cid
/// and the playable Sephiroth.
///
/// The characters need not be in the party.
pub fn restore_all(memory: &mut FF7Memory, catalog: &ItemCatalog) {
    let sephiroth = memory
        .has_playable_sephiroth()
        .then_some(CharacterId::Sephiroth);
    let characters = (0..=CharacterId::Cid.to_raw()).filter_map(CharacterId::from_raw);
    for character in characters.chain(sephiroth).collect::<Vec<_>>() {
        rebuild_character(memory, catalog, &character);
        memory.adjust_character_vitals(&character, FULL_RESTORE_AMOUNT, FULL_RESTORE_AMOUNT);
        memory.clear_character_status(&character);
    }
}

/// Adds a signed amount to the HP or MP of an active party member.
///
/// An empty slot changes nothing.
pub fn change_member(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    slot: &ActivePartySlot,
    vital: &Vital,
    amount: i32,
) {
    let Some(character) = memory
        .active_party_character(slot)
        .map(|record| record.character_id)
    else {
        return;
    };
    rebuild_character(memory, catalog, &character);
    let (hp, mp) = match vital {
        Vital::Hp => (amount, 0),
        Vital::Mp => (0, amount),
    };
    memory.adjust_character_vitals(&character, hp, mp);
}

/// Heals every active party member that wears the Cat's Bell by one step.
///
/// The bell adds [`CATS_BELL_HP`] up to the maximum. HP that stays below the
/// maximum rounds down to an even value, so an even value rises by 2. The bell
/// also raises a fallen wearer, but no other party member. The caller decides
/// how much movement makes a step.
pub fn walk_step(memory: &mut FF7Memory, catalog: &ItemCatalog) {
    for slot in [
        ActivePartySlot::First,
        ActivePartySlot::Second,
        ActivePartySlot::Third,
    ] {
        let Some(character) = memory
            .active_party_character(&slot)
            .filter(|record| {
                matches!(&record.accessory, Some(Equipped::Kernel(id)) if id.raw() == CATS_BELL)
            })
            .map(|record| record.character_id)
        else {
            continue;
        };
        rebuild_character(memory, catalog, &character);
        memory.adjust_character_vitals(&character, CATS_BELL_HP, 0);
        if let Some(record) = memory.character_record_mut(&character) {
            if record.hp_current < record.hp_max {
                record.hp_current &= !1;
            }
        }
    }
}
