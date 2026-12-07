//! Limit selection and learned-attack inspection live here.
//!
//! The party session owns this screen while the field is paused. Uncapped
//! input updates selectors and commits confirmed level selections to memory.

mod actions;
mod confirmation;
mod cursor;
mod header;
mod input;
mod layout;
mod message;
mod render;
mod state;

pub(crate) use render::{spawn, LimitMenuUi};
pub(crate) use state::LimitMenuState;

use super::{ActivePartyScreen, PartyMenuSession, PartyMenuSystems, PartyMenuUpdate};
use crate::GameMenuState;

use bevy::prelude::*;

/// Registers Limit input after party transition handling during [`Update`].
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
