//! Read-only character Status pages live here.
//!
//! The party session retains the selected slot and page. Input runs after
//! parent transitions; every refresh resolves an owned character state.

mod affinities;
mod header;
mod input;
mod overview;
mod render;

pub(crate) use render::{spawn, StatusMenuUi};

use super::{ActivePartyScreen, PartyMenuSession, PartyMenuSystems, PartyMenuUpdate};
use crate::GameMenuState;

use bevy::prelude::*;
use lifestream_state::ActivePartySlot;

/// Retains Status selection until the party transition replaces the screen.
#[derive(Debug)]
pub(crate) struct StatusMenuState {
    /// Occupied active-party slot inspected by the screen.
    pub(super) party_slot: ActivePartySlot,
    /// Inspection page retained across character changes.
    pub(super) page: StatusPage,
}

impl StatusMenuState {
    /// Opens the statistics page for a selected party slot.
    pub(crate) fn new(party_slot: ActivePartySlot) -> Self {
        Self {
            party_slot,
            page: StatusPage::Statistics,
        }
    }
}

/// Selects the character information displayed below the common header.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum StatusPage {
    /// Shows statistics, commands, and equipment.
    Statistics,
    /// Shows attack and defensive elements.
    Elements,
    /// Shows inflicted statuses and status immunities.
    Statuses,
}

/// Registers Status input after party transitions during uncapped updates.
pub(super) fn register(app: &mut App) {
    app.add_systems(
        PartyMenuUpdate,
        input::handle
            .in_set(PartyMenuSystems::Update)
            .after(super::transition::party_advance_screen_transition)
            .run_if(resource_exists::<PartyMenuSession>)
            .run_if(resource_exists::<ActivePartyScreen>)
            .run_if(in_state(GameMenuState::Party)),
    );
}
