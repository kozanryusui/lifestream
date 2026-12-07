//! Magic focus and elapsed-time selection state live here.

use crate::party::presentation;
use crate::widgets::{RowScroll, ScrollList};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_state::{ActivePartySlot, FF7Memory};

/// Identifies the current input recipient within Magic.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum MagicFocus {
    /// Selects an ability category or another party member.
    Categories,
    /// Inspects cells in the selected ability grid.
    List,
    /// Selects recipients and permits repeated casts.
    Targets,
}

/// Retains selection until the parent party transition replaces Magic.
#[derive(Debug)]
pub(crate) struct MagicMenuState {
    /// Display snapshots in active-party order, refreshed after character transactions.
    pub(super) characters: [Option<CharacterState>; 3],
    /// Active-party slot whose abilities are inspected.
    pub(super) party_slot: ActivePartySlot,
    /// Category index: 0 Magic, 1 Summon, 2 Enemy Skill.
    pub(super) category: usize,
    /// Current input recipient.
    pub(super) focus: MagicFocus,
    /// Selected row-major cell, including blank cells, and first visible row of each category.
    pub(super) lists: [ScrollList; 3],
    /// Target selector row in the active party, including empty slots.
    pub(super) target: usize,
    /// Whether the current cast targets every occupied party slot.
    pub(super) all: bool,
    /// Elapsed real seconds used by target cursor animation.
    pub(super) elapsed: f32,
    /// Four-frame row transition; input waits until it ends.
    pub(super) scroll: RowScroll,
    /// Elapsed transient feedback seconds, absent when no message is visible.
    pub(super) message_seconds: Option<f32>,
}

impl MagicMenuState {
    /// Allows scripted navigation when scrolling and feedback no longer consume input.
    pub(crate) fn accepts_scripted_input(&self) -> bool {
        !self.scroll.running() && self.message_seconds.is_none()
    }

    /// Opens category selection for an occupied party slot.
    pub(crate) fn new(
        party_slot: ActivePartySlot,
        memory: &FF7Memory,
        catalog: &ItemCatalog,
    ) -> Self {
        Self {
            characters: presentation::characters(memory, catalog),
            party_slot,
            category: 0,
            focus: MagicFocus::Categories,
            lists: [ScrollList::default(); 3],
            target: 0,
            all: false,
            elapsed: 0.0,
            scroll: RowScroll::default(),
            message_seconds: None,
        }
    }
}
