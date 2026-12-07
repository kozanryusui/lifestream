//! High-resolution Materia submenu ownership lives here.
//!
//! The parent party session mounts this screen during internal transitions.
//! Input runs during uncapped [`Update`] while the field stays paused.

mod abilities;
mod input;
pub(super) mod layout;
mod navigation;
mod render;
mod state;

pub(crate) use render::{spawn, MateriaMenuUi};
pub(crate) use state::MateriaMenuState;

use super::{ActivePartyScreen, PartyMenuSession, PartyMenuSystems, PartyMenuUpdate};
use crate::GameMenuState;

use bevy::prelude::*;

/// Registers uncapped Materia selector input and the Enemy Skill name scroll.
pub(super) fn register(app: &mut App) {
    app.add_systems(
        PartyMenuUpdate,
        (input::handle, render::scroll_enemy_skills)
            .chain()
            .in_set(PartyMenuSystems::Update)
            .after(super::transition::party_advance_screen_transition)
            .run_if(resource_exists::<PartyMenuSession>)
            .run_if(resource_exists::<ActivePartyScreen>)
            .run_if(in_state(GameMenuState::Party)),
    );
}
