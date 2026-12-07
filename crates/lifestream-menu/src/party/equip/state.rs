//! Equip interaction state lives here.
//!
//! The active Equip screen retains selector positions and stable candidate
//! identities. Character records, inventory quantities, names, and comparison
//! values remain authoritative in memory and the runtime catalog.

use lifestream_state::{ActivePartySlot, EquipmentCategory, EquipmentId};

/// Stores the active Equip interaction focus.
#[derive(Debug)]
pub(crate) enum EquipMenuFocus {
    /// The three equipment categories accept input.
    Category,
    /// The filtered inventory candidate list accepts input.
    Candidates(EquipmentCandidateState),
}

/// Stores stable candidate identities and selector positions.
#[derive(Debug)]
pub(crate) struct EquipmentCandidateState {
    /// Equipment identities in stable savemap inventory order.
    pub entries: Vec<EquipmentId>,
    /// Selected zero-based candidate row.
    pub selected: usize,
    /// First stable visible zero-based candidate row.
    pub(crate) first_visible: usize,
    /// Active row transition that blocks input until its completion message.
    pub(crate) row_animation: Option<CandidateRowAnimation>,
}

/// Identifies how a candidate row root reaches its next stable scroll origin.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CandidateRowAnimation {
    /// Existing rows move upward before `first_visible` advances.
    Forward,
    /// Rows spawned at the new origin move downward into place.
    Backward,
}

/// Stores the selected party member and Equip selector state.
#[derive(Debug)]
pub(crate) struct EquipMenuState {
    /// Active-party slot whose record is displayed and mutated.
    pub(crate) party_slot: ActivePartySlot,
    /// Selected equipment family.
    pub(crate) category: EquipmentCategory,
    /// Selector depth that owns input.
    pub(crate) focus: EquipMenuFocus,
    /// Whether a weapon or armor changed during this Equip entry.
    pub(crate) materia_handoff: bool,
    /// Whether Materia was visible when this Equip entry started.
    pub(crate) materia_available: bool,
}

impl EquipMenuState {
    /// Allows scripted selection when the candidate rows have settled.
    pub(crate) fn accepts_scripted_input(&self) -> bool {
        match &self.focus {
            EquipMenuFocus::Category => true,
            EquipMenuFocus::Candidates(candidates) => candidates.row_animation.is_none(),
        }
    }

    /// Creates category focus for the party slot selected on the top menu.
    pub fn new(party_slot: ActivePartySlot, memory: &lifestream_state::FF7Memory) -> Self {
        Self {
            party_slot,
            category: EquipmentCategory::Weapon,
            focus: EquipMenuFocus::Category,
            materia_handoff: false,
            materia_available: memory.menu_status(&lifestream_state::PartyMenuCommand::Materia)
                != lifestream_state::PartyMenuStatus::Hidden,
        }
    }
}

/// Returns the zero-based row for an equipment category.
pub(super) fn category_index(category: &EquipmentCategory) -> usize {
    match category {
        EquipmentCategory::Weapon => 0,
        EquipmentCategory::Armor => 1,
        EquipmentCategory::Accessory => 2,
    }
}

/// Returns the equipment category at a wrapped zero-based row.
pub(super) fn category_at(index: usize) -> EquipmentCategory {
    match index % 3 {
        0 => EquipmentCategory::Weapon,
        1 => EquipmentCategory::Armor,
        _ => EquipmentCategory::Accessory,
    }
}
