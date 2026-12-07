//! Config edits saved game settings and application preferences.
//!
//! The party session owns navigation and color previews. Memory and preferences
//! remain authoritative for independent input, audio, and UI consumers.
//! Assist on the root rows opens the graphics Options screen above Config.

mod bindings;
mod choices;
mod editors;
mod input;
pub(crate) mod layout;
mod navigation;
mod refresh;
mod render;
mod root;
mod selection;
mod state;

pub(crate) use render::{spawn, ConfigMenuUi};
pub(crate) use state::ConfigMenuState;

use super::{ActivePartyScreen, PartyMenuSession, PartyMenuSystems, PartyMenuUpdate};
use crate::options::OptionsMenu;
use crate::GameMenuState;
use bevy::prelude::*;

/// Registers Config input after party transitions while the field is paused.
///
/// Config input pauses while the Options screen that Assist opens exists.
pub(super) fn register(app: &mut App) {
    app.add_systems(
        PartyMenuUpdate,
        input::handle
            .in_set(PartyMenuSystems::Update)
            .after(super::transition::party_advance_screen_transition)
            .run_if(resource_exists::<PartyMenuSession>)
            .run_if(resource_exists::<ActivePartyScreen>)
            .run_if(not(resource_exists::<OptionsMenu>))
            .run_if(in_state(GameMenuState::Party)),
    );
}
