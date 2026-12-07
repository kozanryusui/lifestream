//! Item use, inventory arrangement, and key-item inspection live here.
//!
//! The party session owns selectors and animations. Game transactions own
//! effects and resource charges; memory owns inventory and script flags.

mod actions;
mod animation;
mod confirm;
mod feedback;
mod handles;
mod input;
pub(crate) mod layout;
mod list;
mod navigation;
mod panels;
mod quantity;
mod refresh;
mod render;
mod state;

pub(crate) use handles::ItemMenuUi;
pub(crate) use render::spawn;
pub(crate) use state::ItemMenuState;

use super::{ActivePartyScreen, PartyMenuSession, PartyMenuSystems, PartyMenuUpdate};
use crate::GameMenuState;
use bevy::prelude::*;

/// Registers Item input after internal party transitions during uncapped updates.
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
