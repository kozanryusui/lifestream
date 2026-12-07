//! High-resolution Equip submenu ownership lives here.
//!
//! The parent party session spawns this screen during internal transitions.
//! Equip input runs during uncapped [`Update`] while the field stays paused.

mod candidate_input;
pub(super) mod candidates;
mod category;
mod input;
pub(super) mod layout;
mod lifecycle;
mod navigation;
mod outcome;
mod render;
mod state;

pub(crate) use render::{spawn as spawn_equip_menu, EquipMenuUi};
pub(crate) use state::EquipMenuState;

use super::{ActivePartyScreen, PartyMenuSession, PartyMenuSystems, PartyMenuUpdate};
use crate::GameMenuState;

use bevy::prelude::*;

/// Registers uncapped Equip selector input and animation completion handling.
pub(super) fn register(app: &mut App) {
    app.add_systems(
        PartyMenuUpdate,
        (
            lifecycle::equip_handle_animation_completion,
            input::equip_handle_input,
        )
            .chain()
            .in_set(PartyMenuSystems::Update)
            .after(super::transition::party_advance_screen_transition)
            .run_if(resource_exists::<PartyMenuSession>)
            .run_if(resource_exists::<ActivePartyScreen>)
            .run_if(in_state(GameMenuState::Party)),
    );
}
