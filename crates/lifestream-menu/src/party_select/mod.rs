//! PHS and scripted party selection share this screen implementation.
//!
//! The party session owns ordinary PHS. Scripted selection uses resources and
//! the parent menu lifecycle, which owns fades, field pause, and completion.

mod actions;
mod cursor;
mod inspection;
pub(crate) mod layout;
mod navigation;
mod render;
mod scripted;
mod state;
mod windows;

pub(crate) use actions::{handle, SelectionOutcome};
pub(crate) use render::refresh;
pub(crate) use state::PartySelectState;
pub(crate) use windows::{spawn, PartySelectUi};

use super::GameMenuState;

use bevy::prelude::*;

/// Registers scripted input and cleanup while ordinary PHS is hosted by the party session.
pub(super) fn register(app: &mut App) {
    app.add_systems(
        Update,
        scripted::handle_input.run_if(in_state(GameMenuState::PartySelect)),
    )
    .add_systems(OnExit(GameMenuState::PartySelect), scripted::cleanup);
}
