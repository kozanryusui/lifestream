//! Magic selection, inspection, and field recovery live here.
//!
//! The party session owns selection and transitions. Input requests validated
//! game transactions; rendering reads character states without writing memory.

mod actions;
mod animation;
mod details;
mod handles;
mod input;
pub(crate) mod layout;
mod list;
mod navigation;
mod refresh;
mod render;
mod state;
mod targets;

pub(crate) use handles::MagicMenuUi;
pub(crate) use render::spawn;
pub(crate) use state::MagicMenuState;

use super::{ActivePartyScreen, PartyMenuSession, PartyMenuSystems, PartyMenuUpdate};
use crate::GameMenuState;

use bevy::prelude::*;

/// Registers Magic input after party transitions during uncapped updates.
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
